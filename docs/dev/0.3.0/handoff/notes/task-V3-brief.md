### Task V3: Voice tables in the database

**Spec:** design 6.4 ("What is stored"), 6.5, 6.8. Map: code map 7.1.

**Files:**
- Create: `crates/store/src/voice.rs`. Modify: `crates/store/src/schema.rs` (append `V5`; never edit V1 to V4; update the tests that pin the latest version), `crates/store/src/lib.rs`.

**Interfaces (produces), all `impl Store` methods `async`, in the style of `gen_loras.rs`:**
```rust
pub struct VoiceModelRow { pub id: String, pub catalog_id: Option<String>, pub name: String, pub family: String, pub clones: bool, pub tried: bool,
    pub voices: Option<Vec<String>>, pub default_voice: Option<String>, pub languages: Vec<String>, pub size_bytes: u64,
    pub source: VoiceSource /* Catalog | Search | Import */, pub repo: Option<String>, pub revision: Option<String>,
    pub backbone: VoiceFile, pub mmproj: VoiceFile, pub licence_json: Option<String>, pub added_at: String }
pub struct VoiceFile { pub path: String /* relative to the models folder, or absolute when `local` */, pub size: u64, pub sha256: String, pub local: bool }
pub struct VoiceRow { pub id: String, pub name: String, pub language: Option<String>, pub transcript: Option<String>, pub kind: String /* "reference" */,
    pub reference_sha256: String, pub seconds: f64, pub sources_json: String, pub consent_version: u32, pub consent_text: String, pub consent_at: String, pub created_at: String }
pub struct VoiceClipRow { pub id: String, pub text: String, pub model_id: Option<String>, pub model_name: String, pub voice_label: String, pub voice_ids_json: String,
    pub seed: i64, pub rate: u32, pub seconds: f64, pub state: ClipState /* Working | Done | Stopped | Failed */, pub pieces_done: u32, pub pieces_total: u32,
    pub error_json: Option<String>, pub notes_json: String, pub file: Option<String> /* relative to the Voice folder */, pub created_at: String }
insert_voice_model(row) / voice_models() / voice_model(id) / set_voice_model_voices(id, voices, default_voice) / delete_voice_model(id) / voice_model_files() -> Vec<VoiceFile>
insert_voice(row) / voices() / voice(id) / voice_by_name(name) /* case-insensitive */ / rename_voice(id, name) / delete_voice(id)
insert_voice_clip(row) / update_voice_clip(id, state, pieces_done, seconds, file, error_json, notes_json) / voice_clip(id) / voice_clips(before: Option<(String /*created_at*/, String /*id*/)>, limit: u32) / delete_voice_clip(id) / working_voice_clips()
```

**Required behaviour:** a voice name is unique without regard to case (a unique index on the lower-cased name); `voice_clips` pages newest first by `(created_at, id)`; ids are text primary keys; JSON columns have `CHECK (json_valid(...))`; a version 4 database upgrades in one step and keeps every row of every other table; a version 3 database upgrades through V4 then V5.

- [ ] **Step 1: failing tests:** the two upgrade tests (use the file's existing `at_v3_with_rows` helpers), round-trips of each row type, the unique name, paging across a page boundary with equal timestamps, deletes.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (`cargo test -p store`).

