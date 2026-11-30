### Task V2: The verdict and the catalog's voices

**Spec:** design 5 ("How a voice model is recognised", the families table) and 6.3. Maps: code map 6.1, 6.4, 6.5; engine facts 3 and 6 (real header values) and 5 (the pins).

**Files:**
- Create: `crates/models/src/voice.rs` (and `voice/` submodules if it grows), `crates/models/tests/fixtures/` files as needed, `third_party/licenses/models/mit.txt`. Modify: `crates/models/src/lib.rs`, `crates/models/src/catalog.rs` (a raw `voices` field read like `generators`), `crates/models/src/gen_catalog.rs` only if `BUNDLED_LICENCE_TEXTS` lives there, `catalog/models.json` (the `voices` section; `sequence` stays 5), `crates/models/src/arch.rs` (the `SPEECH` list: `qwen3tts` and `pockettts` as the pinned list spells them).

**Interfaces (produces):**
```rust
pub enum CantRun { NoSpeechPart, NewerEngine, Songs, LiveOnly, NoBackbone, NotRead }
pub enum VoiceVerdict { Works { family: String, family_name: String, clones: bool, tried: bool }, CantRun { reason: CantRun, projector: Option<String> } }  // serde: tag "kind", camelCase, exactly the contract's shape
pub struct Family { pub projector: &'static str, pub name: &'static str, pub tried: bool, pub kind: FamilyKind }   // FamilyKind::{Speech, Songs, LiveOnly}
pub const FAMILIES: &[Family];            // every `*_gen`/speech projector the pinned engine has (design 5's table); tried = soprano, kokoro, tiny_voca
pub fn judge_mmproj(mmproj: &GgufHeader) -> VoiceVerdict;          // from the mmproj alone
pub fn is_speech_mmproj(header: &GgufHeader) -> bool;              // general.type == "mmproj" and clip.has_gen_audio_encoder
pub struct VoicePart { pub path: String, pub size: u64, pub sha256: String }
pub struct VoiceEntry { pub id: String, pub name: String, pub family: String, pub family_name: String, pub clones: bool, pub voices_note: String, pub languages_note: String, pub languages: Vec<String>, pub why: String, pub repo: String, pub revision: String, pub backbone: VoicePart, pub mmproj: VoicePart, pub licence: /* the catalog's licence type */ }
pub struct VoiceCatalog { pub entries: Vec<VoiceEntry>, pub hidden: Vec<Hidden> }   // reuse gen_catalog's Hidden
pub fn voice_catalog(catalog: &Catalog) -> VoiceCatalog;           // never fails: a bad entry is hidden with a reason
```

**Required behaviour:**
1. `judge_mmproj`: not a speech mmproj → `CantRun{NoSpeechPart}`. A projector type in `FAMILIES` with `Speech` → `Works`, `clones` true only when `clip.has_audio_encoder` is true **and** `clip.audio.projector_type` ends in `_spkenc`; a missing key is false. `Songs` and `LiveOnly` families → `CantRun` with that reason. A projector type not in `FAMILIES` → `CantRun{NewerEngine}`. Booleans may be GGUF bools or integers (`Value::as_bool`).
2. The catalog's `voices` section holds the four suggested models of design 6.3 with the pins of engine facts 5.1 and 5.2 (Kokoro, Soprano, Qwen3-TTS, Chatterbox Turbo), each with its licence. An entry is hidden, with a reason, when: its revision is not 40 hex, a SHA-256 is not 64 lowercase hex, a size is 0, a path is not `.gguf`, its family is not in `FAMILIES` or is not `Speech`, or its licence is missing. A licence id that has a bundled text must match that text's SHA-256 (add MIT's text; keep the rule Studio uses for ids without one).
3. A catalog without `voices`, or with `voices` that is not an object, parses and gives no entries. The chat and Studio parts of the catalog are untouched by a bad voices entry.

- [ ] **Step 1: failing tests:** one verdict test per row of design 5's table, built from header values in engine facts section 6 (write small GGUF headers with the crate's existing test writer); the two real mmproj files in `.cache/models/voice/` when present (skip with a note when absent); every hide reason; a catalog from before `voices`; the bundled catalog gives four entries and nothing hidden.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (`cargo test -p models`, clippy, fmt, `python3 -I scripts/docs_test.py`).

