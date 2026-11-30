# Task V2 report: the verdict and the catalog's voices

Status: **DONE_WITH_CONCERNS**

- Worktree: `/home/user/hu-r4` (branch `wt/r4`), clean after the last commit.
- BASE: `8cd02e75da840bdccd558f300f09fcdea3d91fc0`
- HEAD: `8f0a49edee4b19313659bb2a75de396ab989ed0b`

| Commit | What |
|---|---|
| `21f1987` | Count `qwen3tts` and `pockettts` as speech kinds (`arch.rs`). |
| `2721076` | Add the Voice verdict and the families table (`voice.rs`, `lib.rs`). |
| `7ae1600` | Read the catalog's `voices` section, hiding bad entries with a reason (`catalog.rs`, `voice.rs`, the fixture, `mit.txt`). |
| `8f0a49e` | Add the four suggested voice models to the bundled catalog; `sequence` stays 5 (`catalog/models.json` and the tests that pin them). |

Every check was run on each commit's own tree before that commit (the other files were set aside), not only on the final tree.

## 1. What was built, per required behaviour

### Behaviour 1: `judge_mmproj`

`crates/models/src/voice.rs`, public names exactly as the brief gives them: `CantRun`, `VoiceVerdict`, `Family`, `FamilyKind`, `FAMILIES`, `judge_mmproj`, `is_speech_mmproj`. One helper was added: `pub fn family(projector) -> Option<&'static Family>` (exact match, as the engine compares).

- `is_speech_mmproj`: `general.type == "mmproj"` and `clip.has_gen_audio_encoder` true. A flag is read with `Value::as_bool` (GGUF bool or integer); a missing key or another type is false.
- Not a speech mmproj gives `CantRun { NoSpeechPart, projector: null }`.
- A projector in `FAMILIES` with `Speech` gives `Works { family, familyName, clones, tried }`. `clones` is true only when `clip.has_audio_encoder` is true **and** `clip.audio.projector_type` ends in `_spkenc`.
- `Songs` and `LiveOnly` families give `CantRun` with that reason and the projector.
- A projector not in `FAMILIES` gives `CantRun { NewerEngine, projector }`.
- Serde: `tag = "kind"`, camelCase variants and fields. Tested key for key against the contract: `{"kind":"works","family":"kokoro","familyName":"Kokoro","clones":false,"tried":true}` and `{"kind":"cantRun","reason":"noSpeechPart","projector":null}`; the six reason words are `noSpeechPart`, `newerEngine`, `songs`, `liveOnly`, `noBackbone`, `notRead`.

Three decisions inside this behaviour that the brief does not spell out:

1. **The projector is read as the engine reads it.** `tools/mtmd/mtmd-model.cpp:136-146` reads `clip.projector_type` first and the speech part's own `clip.gen.audio.projector_type` only when that is empty. The verdict does the same, so a file the engine would load is not refused, and the reverse. None of the six real files has `clip.projector_type`.
2. **A speech part that names no projector at all** (or an empty one) is `NewerEngine` with `projector: null`. It is not in `FAMILIES`, so the brief's rule applies literally; the engine refuses such a file too.
3. **`projector` in a `CantRun` is passed on only when it is a short plain word** (at most 64 bytes of ASCII letters, digits, `_`, `-`, `.`). It comes from a file off the internet and is shown. Anything else is `null`. Every engine projector type passes.

`NoBackbone` and `NotRead` exist in the enum for the callers that pair files and read repositories; `judge_mmproj` never returns them.

### Behaviour 2: the catalog's `voices`

- `Catalog` has a raw `voices: BTreeMap<String, serde_json::Value>` field, read with `object_or_empty` like `generators`, not written back when empty.
- `voice_catalog(&Catalog) -> VoiceCatalog { entries: Vec<VoiceEntry>, hidden: Vec<Hidden> }`. `Hidden` and the licence type (`GenLicence`) are Studio's own from `gen_catalog`; no parallel type.
- `VoiceEntry`, `VoicePart`, `VoiceCatalog` have the brief's fields verbatim. `family_name` is not in the JSON: it comes from `FAMILIES`. Added: `VoiceEntry::total_bytes()` (what `sizeBytes` needs).
- Hide reasons (all tested, each hides only that entry):

| Reason text | When |
|---|---|
| `a file is not pinned` | revision not 40 lowercase hex; a file's SHA-256 not 64 lowercase hex; a size of 0; a repository id or a path that fails `validate_repo_id` / `validate_repo_path` (`..`, a leading `/`, a drive letter) |
| `a file is not a .gguf file` | a path that does not end in `.gguf` (any case) |
| `unknown family` | `family` is not a projector in `FAMILIES` |
| `its family does not make speech` | the family is `Songs` or `LiveOnly` |
| `no licence` | `licence` absent, `null`, or with an empty id |
| `licence text does not match` | the licence id has a bundled text and its `sha256` is not that text's |
| `its licence is not pinned` | an id with no bundled text whose `sha256` is not 64 lowercase hex |
| `not a valid entry: <serde's message>` | the entry does not read at all |

- A licence id without a bundled text keeps its own pinned SHA-256, as in Studio.
- The bundled catalog's `voices` (four entries, nothing hidden, `sequence` 5, `generated` and `note` untouched; the diff of `catalog/models.json` is 159 added lines and 0 removed):

| id | name | family | clones | repo @ revision | backbone (bytes) | mmproj (bytes) | licence |
|---|---|---|---|---|---|---|---|
| `kokoro-82m-f32` | Kokoro 82M | `kokoro` | no | `ggml-org/Kokoro-82M-GGUF` @ `ed4a98ea…6666` | `Kokoro-82M-F32.gguf` (61774240) | `mmproj-Kokoro-82M-F16.gguf` (208456512) | apache-2.0 |
| `soprano-1.1-80m-q8` | Soprano 1.1 80M | `soprano` | no | `ggml-org/Soprano-1.1-80M-GGUF` @ `29f9f7b1…809a` | `Soprano-1.1-80M-Q8_0.gguf` (84921216) | `mmproj-Soprano-1.1-80M-F16.gguf` (60821216) | apache-2.0 |
| `qwen3-tts-1.7b-base-q4km` | Qwen3-TTS 1.7B Base | `qwen3tts_gen` | yes | `ggml-org/Qwen3-TTS-12Hz-1.7B-Base-GGUF` @ `ca27d74b…1a7c` | `Qwen3-TTS-12Hz-1.7B-Base-Q4_K_M.gguf` (1035965280) | `mmproj-Qwen3-TTS-12Hz-1.7B-Base-Q8_0.gguf` (446422912) | apache-2.0 |
| `chatterbox-turbo-q8` | Chatterbox Turbo | `chatterbox` | yes | `ggml-org/chatterbox-turbo-GGUF` @ `66f03935…0e12` | `chatterbox-turbo-Q8_0.gguf` (481791712) | `mmproj-chatterbox-turbo-F16.gguf` (555371392) | mit |

  Every size and SHA-256 is the one in engine facts 5.1 and 5.2; nothing was missing there, so nothing was invented.
- Words in the entries (data in the catalog JSON, not in the crate). `why` is the design's "For" column word for word:

| id | voicesNote | languagesNote | why |
|---|---|---|---|
| kokoro | 54 built-in voices | English | Reading aloud: 54 voices, fast on any computer |
| soprano | One voice | English | The smallest and fastest, one voice |
| qwen3-tts | No built-in voices: it uses voices you make from your own audio | Chinese, English, German, Italian, Portuguese, Spanish, Japanese, Korean, French, Russian | Cloning your own voices, 10 languages |
| chatterbox-turbo | One built-in voice, and voices you make from your own audio | English | Cloning in English, lighter than Qwen3-TTS |

- Order: each raw entry has an optional `order` number (1 to 4 in the bundled catalog). `entries` come in that order, then by id; an entry without one comes last. The raw map is sorted by id, which would have put Chatterbox Turbo first; the design's order is Kokoro, Soprano, Qwen3-TTS, Chatterbox Turbo.

**Pins verified.**

- `sha256sum` and size of all eight catalog files in `.cache/models/voice/`: all eight match what the catalog says. (Also matched, though not in the catalog: the tiny-voca pair and the Chatterbox Multilingual pair against engine facts 5.2 and 2.3.) No file was partial; none could not be verified.
- The same eight against Hugging Face's own listing at each pinned revision (`/api/models/<repo>/tree/<revision>`, size and `lfs.oid`), fetched 2026-11-30: all eight match, each pinned revision is still `main`, none is gated.

### Behaviour 3: a catalog without `voices`, or with a wrong one

- A catalog from before `voices` (the signed 0.0.5 fixture, the Studio fixture) parses, has an empty `voices`, and `voice_catalog` returns no entries and hides nothing.
- `voices` as a string, a list, a number, a boolean or `null` parses, logs one warning naming the key (`key="voices" found="a list"`), and gives no entries. The chat models still read.
- A catalog whose every voice entry is broken (`{"x": 5, "y": {"name": "Y"}, "z": null}` put into the bundled catalog) still has the bundled `models`, `tiers`, `generators`, `generatorFamilies` and `companions` unchanged, and `gen_catalog` of it equals `gen_catalog` of the bundled one.
- An older parser (the 0.0.5 structs in the test module) reads a catalog with `voices`, the fixture and the bundled one.
- Writing a catalog back keeps `voices` as it came and adds no `voices` key to a catalog without one.

### Also in the brief's file list: `arch.rs`

`SPEECH` gains `qwen3tts` and `pockettts`, as `catalog/llama-architectures.txt` spells them (lines 172-173). `qwen3-tts` with a dash stays: it is another engine's spelling. The real Qwen3-TTS backbone's `general.architecture` is exactly `qwen3tts` (read from the file in a test).

## 2. `FAMILIES` as written

`pub const FAMILIES: &[Family]`, 14 rows. Rows are `speech(projector, name, TRIED | NOT_TRIED)` or `not_for_voice(projector, name, kind)`. **To flip one family to tried: change `NOT_TRIED` to `TRIED` in its row, and `false` to `true` in its line of the test's `ROWS` table.** One word each.

| projector | name | kind | tried |
|---|---|---|---|
| `kokoro` | Kokoro | Speech | true |
| `soprano` | Soprano | Speech | true |
| `tiny_voca` | Tiny Voca | Speech | true |
| `qwen3tts_gen` | Qwen3-TTS | Speech | false |
| `chatterbox` | Chatterbox | Speech | false |
| `zonos3_gen` | ZONOS3 | Speech | false |
| `lfm3a_gen` | LFM3-Audio | Speech | false |
| `fish_s2_gen` | Fish Audio S2 Pro | Speech | false |
| `voxcpm2_gen` | VoxCPM2 | Speech | false |
| `drama3_gen` | Drama 3 | Speech | false |
| `pockettts_gen` | Pocket TTS | Speech | false |
| `yue2_gen` | YuE2 | Songs | false |
| `minimax_music3_gen` | MiniMax Music 3 | Songs | false |
| `moshi_gen` | Hibiki | LiveOnly | false |

Where each projector string came from. I read the pinned source checkout itself (`…/scratchpad/llama-up/lc`, `git rev-parse HEAD` = `171527522610996f5f0acf12334e185156ca8f44`, b12774), not only the recon:

- The strings: `PROJECTOR_TYPE_NAMES` in `tools/mtmd/mtmd-impl.h` (the map after the enum, about lines 640-745). All 14 are copied from there.
- Which of them are speech parts: `mtmd_gen_audio_get_info` in `tools/mtmd/mtmd.cpp:2826-2893` gives exactly 14 projector types a `MTMD_GEN_AUDIO_TYPE_*`, and `make_pipeline` in `tools/mtmd/mtmd-helper-gen.cpp:5597-5630` has one pipeline for each: QWEN3TTS, POCKETTTS, SOPRANO, KOKORO, TINY_VOCA, LFM3A, CHATTERBOX, DRAMA3, ZONOS3, YUE2, MINIMAX_MUSIC3, FISH_S2, MOSHI, VOXCPM2. That is the 14 rows; the `_spkenc` types and `moshi` (input) are not speech parts and are not rows.
- Six of the strings were also read from real files: `soprano`, `kokoro`, `tiny_voca`, `qwen3tts_gen`, `chatterbox` (twice) by this task's test from the files on disk; `zonos3_gen` from the recon's dump (engine facts 6).
- Kind: `docs/multimodal/tts.md:7-21` marks YuE2 and MiniMax Music 3 "(songs)" and Hibiki "(speech translation, `llama-server` realtime endpoint only)".
- Names: the design's families table and `tts.md`. "Tiny Voca" is the design's spelling (the engine's docs write "tiny-voca"). `moshi_gen` is named "Hibiki" as the design does.

## 3. The verdict each real mmproj file got

From `voice::tests::real_mmproj_files_get_their_verdicts_if_available` (`--nocapture`), files read whole from `.cache/models/voice/`:

```
mmproj-Soprano-1.1-80M-F16.gguf: Works { family: "soprano", family_name: "Soprano", clones: false, tried: true }
mmproj-Kokoro-82M-F16.gguf: Works { family: "kokoro", family_name: "Kokoro", clones: false, tried: true }
mmproj-tiny-voca-F32.gguf: Works { family: "tiny_voca", family_name: "Tiny Voca", clones: false, tried: true }
mmproj-Qwen3-TTS-12Hz-1.7B-Base-Q8_0.gguf: Works { family: "qwen3tts_gen", family_name: "Qwen3-TTS", clones: true, tried: false }
mmproj-chatterbox-turbo-F16.gguf: Works { family: "chatterbox", family_name: "Chatterbox", clones: true, tried: false }
mmproj-chatterbox-F16.gguf: Works { family: "chatterbox", family_name: "Chatterbox", clones: true, tried: false }
judged 6 of 6 real mmproj files
```

The six backbones (first 64 KiB of each): all `CantRun { NoSpeechPart }`, with `general.type = model` and `general.architecture` = `qwen3` (Soprano), `kokoro`, `tiny-voca`, `qwen3tts`, `gpt2` (Chatterbox Turbo), `llama` (Chatterbox Multilingual).

`the_bundled_entries_match_the_real_files_if_available`: for each of the four catalog entries, both files are on disk at the catalog's size and the mmproj's own verdict equals the entry's family and `clones`.

A file that is absent or of another size is skipped with a line on stderr (`skipped <name>: not in .cache/models/voice`, or `… N of M bytes are there (still downloading?)`). In CI all three tests skip everything and pass.

## 4. Failing, then passing

The tests were written against stubs first (`FAMILIES` empty, `judge_mmproj` returning `NotRead`, `voice_catalog` returning nothing, the `voices` field `#[serde(skip)]`, `SPEECH` unchanged), so that they failed on assertions and not on compilation.

Red (`cargo test -p models`):

```
test result: FAILED. 478 passed; 42 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.57s
```

42 failed: 1 in `arch`, 4 in `catalog`, 37 in `voice`. Representative messages:

```
arch::tests::a_speech_kind_is_not_for_chat_whether_or_not_the_engine_knows_it
  assertion `left == right` failed: qwen3tts
    left: (Some(true), None)   right: (Some(false), Some(Speech))
voice::tests::kokoro_works_with_its_own_voices
    left: CantRun { reason: NotRead, projector: None }
   right: Works { family: "kokoro", family_name: "Kokoro", clones: false, tried: true }
voice::tests::song_models_cant_run  (yue2_gen)
    left: CantRun { reason: NotRead, projector: None }
   right: CantRun { reason: Songs, projector: Some("yue2_gen") }
voice::tests::the_families_are_the_pinned_engines_speech_projectors
    left: []   right: [("kokoro", "Kokoro", Speech, true), ("soprano", "Soprano", Speech, true), …
voice::tests::a_revision_that_is_not_a_commit_hides_the_entry
    left: None   right: Some("a file is not pinned")
voice::tests::the_bundled_catalog_suggests_four_voice_models
    left: []   right: [("kokoro-82m-f32", "Kokoro 82M", "kokoro", false, "ggml-org/Kokoro-82M-GGUF", …
catalog::tests::voices_are_kept_raw_and_written_back
    left: []   right: ["sample-cloner", "sample-reader"]
catalog::tests::generators_of_the_wrong_shape_never_fail_the_catalog
    3 warning lines, 4 expected (none for `voices`)
catalog::tests::the_bundled_catalog_has_voices_at_sequence_5
    left: 0   right: 4
```

Five new tests passed against the stubs, and I say so plainly: `a_verdict_is_written_as_the_webview_reads_it` (the serde shape is the type's declaration, which the stub already had), `a_catalog_from_before_voices_has_none` and `an_older_parser_reads_a_catalog_with_voices` (guards on things that must stay true), `the_bundled_entries_match_the_real_files_if_available` (nothing to compare while the catalog had no entries), and a guard on the licence lists.

Green, final tree (`cargo test -p models`):

```
test result: ok. 520 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.47s
```

476 tests at BASE, 520 now: 41 new in `voice`, 3 new in `catalog`; two existing tests in `catalog` and one in `arch` were extended in place.

## 5. Checks

On the final tree (HEAD `8f0a49e`), with `CARGO_TARGET_DIR=/home/user/hu-r2/target`:

| Command | Summary line |
|---|---|
| `cargo fmt --all --check` | no output, exit 0 |
| `cargo clippy -p models --all-targets -- -D warnings` | `Finished dev profile … ` with no warning |
| `cargo test -p models` | `test result: ok. 520 passed; 0 failed; 0 ignored` |
| `python3 -I scripts/docs_test.py` | `Ran 84 tests … OK` |
| `python3 -I scripts/notices.py --check` | **fails in this worktree, not because of this task**: see below |

Per commit, on that commit's own tree: `21f1987` 476 passed; `2721076` 496 passed; `7ae1600` 516 passed; `8f0a49e` 520 passed; fmt, clippy and `docs_test.py` clean each time.

`scripts/notices.py` is the one script that reads `third_party/licenses`. `--check` prints "THIRD-PARTY-NOTICES.md is out of date". The cause is that this worktree has no `node_modules`, so the npm licence texts are missing from what the script renders: the diff between its output and the committed file is one hunk that removes lines 18,922 onwards (the npm texts); the first 18,921 lines are identical. The script reads named files of `third_party/licenses/` and never the `models/` folder, so `mit.txt` cannot change its output. It should be run once in a checkout that has `node_modules`.

`src-tauri` (`app`) was not built, as instructed. `Catalog` gained one public field; no code in the workspace builds a `models::catalog::Catalog` with a struct literal (grep), so nothing there needs a change.

## 6. Files changed

All inside the brief's list:

- Created: `crates/models/src/voice.rs`, `crates/models/tests/fixtures/catalog/voices.json`, `third_party/licenses/models/mit.txt`.
- Modified: `crates/models/src/lib.rs`, `crates/models/src/catalog.rs`, `crates/models/src/arch.rs`, `catalog/models.json`.
- **Not** modified: `crates/models/src/gen_catalog.rs` (see concern 1). No signature, key or hash file was touched. No test pins a hash or a signature of the bundled catalog file itself.

Files outside the brief's list: none.

## 7. Concerns

1. **MIT's text is in a list of Voice's own (`voice::VOICE_LICENCE_TEXTS`), not in Studio's `BUNDLED_LICENCE_TEXTS`.** The brief expected it in Studio's list. I tried that (then restored the file): of the tests named `companions`, `gen_search` or `gen_catalog`, 23 fail with `companion licences: licence text does not match`, because the signed catalog's `companions.licenses.mit` pins the SHA-256 of a publisher's page (`stabilityai/sd-vae-ft-ema` README, `814a88d1…`), not of a licence text. With MIT in Studio's list the whole companion table would be refused, and fixing it means changing a Studio row of the catalog, which this task may not do. It would also change the SHA-256 Studio gives a searched repository labelled `mit`. So Voice's check looks in Studio's list and then in its own; a test asserts no id has a text in both. If the owner wants one list, the `mit` companion row has to be re-pinned in the same change.
2. **Which MIT text.** `mit.txt` is SPDX's canonical text (`spdx/license-list-data` v3.27.0, `text/MIT.txt`, 1078 bytes, SHA-256 `b05785f9…92b5`), byte for byte. Its copyright line is the template's (`Copyright (c) <year> <copyright holders>`): MIT has no single text with a holder, and `ResembleAI/chatterbox-turbo` has no LICENSE file, only `license: mit` in its card.
3. **Licence links are facts I fetched, not from engine facts.** Each licence's `url` is the publisher's own card at a revision that was `main` on 2026-11-30: `hexgrad/Kokoro-82M` @ `f3ff3571…4987`, `ekwek/Soprano-1.1-80M` @ `27b5a5f5…cd01`, `Qwen/Qwen3-TTS-12Hz-1.7B-Base` @ `fd4b2543…64e3` (the GGUF repository has no README, as the recon says), `ResembleAI/chatterbox-turbo` @ `749d1c1a…37cd`. Each card's front matter states the licence the entry carries. Network use in this task: Hugging Face's public API and cards for those repositories, and SPDX's text from GitHub. Nothing about the project was sent.
4. **Things I chose that the brief does not name:** the `order` field; the catalog ids (with the quantisation, like the chat's); the hide-reason texts; the engine-order reading of `clip.projector_type`; the plain-word rule for `projector`; `NewerEngine` for a speech part with no projector; the extra rule that a licence without a bundled text must still carry a 64-hex SHA-256; the `voicesNote` and `languagesNote` words. "One built-in voice" for Chatterbox Turbo is from the engine's docs and the design's table, not from a run; the cloning check may correct it.
5. **Reading a whole backbone header is slow, and later tasks should not do it.** `gguf::read_file` on `Kokoro-82M-F32.gguf` took about 18 seconds here (16 of them in the kernel): its metadata holds a 38 MB pronunciation list, and the reader seeks once per element, which throws its 256 KiB buffer away each time. My test reads the first 64 KiB with `read_prefix` instead, which is what the design prescribes for a backbone and takes milliseconds. `gguf.rs` is not in this task's list, so it is unchanged. Registration ("both headers are read from disk") must use a prefix for the backbone, or `gguf.rs` needs a fix.
6. **Chatterbox Multilingual cannot be told from Chatterbox Turbo by its mmproj.** Both are `chatterbox` + `chatterbox_spkenc`, so `judge_mmproj` says `Works`, untried, for both. If the cloning check finds the server cannot run Multilingual, the rule has to look at the backbone (`llama.classifier_free_guidance`), which is a pair-level verdict outside `judge_mmproj`.
7. **Left for other tasks:** the catalog's `note` and `generated` were not touched (the note does not mention voices); ARCHITECTURE.md does not yet describe the `voices` key; with `qwen3tts` and `pockettts` now speech kinds, the chat's Models screens say "nothing in this app uses it" of them until the task that changes those words.
8. The wrong-shape test for `voices` extends the existing `generators_of_the_wrong_shape_never_fail_the_catalog` instead of being a test of its own, because that test's comment says it must be the only one that reaches the warning.
