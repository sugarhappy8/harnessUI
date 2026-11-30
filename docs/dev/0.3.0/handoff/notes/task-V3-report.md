# Task V3 report: Voice tables in the database

**Status: DONE_WITH_CONCERNS** (the work is complete and every check passes; five things in "Concerns" need the controller's eye).

- Worktree: `/home/user/hu-r3`, branch `wt/r3`
- BASE: `8cd02e75da840bdccd558f300f09fcdea3d91fc0`
- HEAD: `a3e33e2c5cf5815fe25b2d8abcf340eacc3ff168` (was `2d301f3f5831bda8b5fa8fd2c5e6923cc509240d` before "Fix round 0", at the end of this report)
- Nothing pushed, amended or rebased. The working tree is clean.

## Commits (BASE..HEAD, oldest first)

| Commit | What |
|---|---|
| `c9846cf` | Schema version 5 (`V5` appended to `MIGRATIONS`) and its tests; the tests that pinned "latest is 4" now say 5 |
| `7dfa38d` | `crates/store/src/voice.rs`: voice models. `lib.rs`: `mod voice`, re-exports |
| `2388855` | `voice.rs`: voices |
| `5e49404` | `voice.rs`: clips; `schema.rs`: the test that opens a 0.2.x database file |
| `a43e239` | `schema.rs`: V5's doc says "Not shipped until 0.3.0 is released" (as V2 to V4 say of theirs); test helpers renamed |
| `d32d6c5` | `ARCHITECTURE.md` section 12: one paragraph, "0.3.0 adds schema version 5" (its own commit, so it can be dropped alone) |
| `2d301f3` | `schema.rs`: the SQL-level test now covers every CHECK of the three tables (tests only) |
| `a3e33e2` | Fix round 0: `update_voice_clip` gains `rate`; the row types' docs say how their times are written |

Files changed: `crates/store/src/voice.rs` (new, 1860 lines, 973 of them tests), `crates/store/src/schema.rs`, `crates/store/src/lib.rs`, `ARCHITECTURE.md`. V1 to V4 are byte for byte as they were.

## The V5 SQL, as written (`crates/store/src/schema.rs`)

```rust
/// Version 5 (app 0.3.0): Voice. The voice models installed for the voice engine, the
/// voices a person made from their own audio, and the clips of speech made in Voice.
///
/// It only adds tables and indexes, so a 0.2.x database upgrades by this one step and
/// keeps every row it has; an older one takes version 4 first. Not shipped until 0.3.0 is
/// released.
///
/// Times here are text, not Unix milliseconds: RFC 3339 in UTC with milliseconds
/// (`2026-11-30T09:15:02.123Z`), the form the audit export writes. Every time has the same
/// width, so their order as text is their order in time.
const V5: &str = r#"
-- Voice models installed for the voice engine: a backbone and the mmproj it speaks
-- through. Never in `models`, which feeds the chat picker, or in `gen_models`.
CREATE TABLE voice_models (
    -- "catalog:<id>", "repo:<sha16>" or "local:<sha16>"
    id               TEXT    NOT NULL PRIMARY KEY,
    catalog_id       TEXT,
    name             TEXT    NOT NULL,
    -- the mmproj's projector type, for example 'kokoro'
    family           TEXT    NOT NULL,
    clones           INTEGER NOT NULL CHECK (clones IN (0, 1)),
    -- 1: a family this app's tests have run
    tried            INTEGER NOT NULL CHECK (tried IN (0, 1)),
    -- the names of its built-in voices, a JSON array; NULL until it has been loaded once
    voices_json      TEXT    CHECK (voices_json IS NULL OR json_valid(voices_json)),
    default_voice    TEXT,
    -- language codes, a JSON array; empty when unknown
    languages_json   TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(languages_json)),
    size_bytes       INTEGER NOT NULL CHECK (size_bytes >= 0),
    source           TEXT    NOT NULL CHECK (source IN ('catalog', 'search', 'import')),
    repo             TEXT,
    revision         TEXT,
    -- Each file's path is relative to the models folder. With local = 1 it is absolute: a
    -- file the person brought, used where it is.
    backbone_path    TEXT    NOT NULL,
    backbone_size    INTEGER NOT NULL CHECK (backbone_size >= 0),
    backbone_sha256  TEXT    NOT NULL,
    backbone_local   INTEGER NOT NULL CHECK (backbone_local IN (0, 1)),
    mmproj_path      TEXT    NOT NULL,
    mmproj_size      INTEGER NOT NULL CHECK (mmproj_size >= 0),
    mmproj_sha256    TEXT    NOT NULL,
    mmproj_local     INTEGER NOT NULL CHECK (mmproj_local IN (0, 1)),
    licence_json     TEXT    CHECK (licence_json IS NULL OR json_valid(licence_json)),
    added_at         TEXT    NOT NULL
);

-- Voices a person made from their own audio. The reference recording is a file under the
-- Voice folder's voices/<id>/; no path or file name of the audio it came from is kept.
CREATE TABLE voices (
    id                TEXT    NOT NULL PRIMARY KEY,
    name              TEXT    NOT NULL,
    -- The name lower-cased by the app, which knows every alphabet (SQLite's lower() changes
    -- A to Z only). Unique: a "Name:" line means one voice, however it is typed.
    name_key          TEXT    NOT NULL,
    language          TEXT,
    -- what the reference says, when the person wrote it down
    transcript        TEXT,
    kind              TEXT    NOT NULL CHECK (kind IN ('reference')),
    reference_sha256  TEXT    NOT NULL,
    seconds           REAL    NOT NULL CHECK (seconds >= 0),
    -- the audio files it was made from: the SHA-256 and length of each
    sources_json      TEXT    NOT NULL CHECK (json_valid(sources_json)),
    -- the consent statement the person ticked: its version, its words and when
    consent_version   INTEGER NOT NULL CHECK (consent_version >= 1),
    consent_text      TEXT    NOT NULL,
    consent_at        TEXT    NOT NULL,
    created_at        TEXT    NOT NULL
);
CREATE UNIQUE INDEX voices_name ON voices(name_key);

-- Clips of speech made in Voice: one WAV each, under the Voice folder. A clip outlives
-- its model (model_id becomes NULL, model_name stays) and the voices it was spoken in
-- (voice_label and voice_ids_json are a record, not links).
CREATE TABLE voice_clips (
    id              TEXT    NOT NULL PRIMARY KEY,
    model_id        TEXT    REFERENCES voice_models(id) ON DELETE SET NULL,
    model_name      TEXT    NOT NULL,
    -- the voice as shown ('Mira', 'af_heart', 'Mira, Tom') and the ids of the person's own
    -- voices it used, a JSON array
    voice_label     TEXT    NOT NULL,
    voice_ids_json  TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(voice_ids_json)),
    seed            INTEGER NOT NULL,
    -- samples a second; 0 until the first piece has been spoken
    rate            INTEGER NOT NULL CHECK (rate >= 0),
    seconds         REAL    NOT NULL CHECK (seconds >= 0),
    state           TEXT    NOT NULL CHECK (state IN ('working', 'done', 'stopped', 'failed')),
    pieces_done     INTEGER NOT NULL CHECK (pieces_done >= 0),
    pieces_total    INTEGER NOT NULL CHECK (pieces_total >= 0),
    error_json      TEXT    CHECK (error_json IS NULL OR json_valid(error_json)),
    -- what the card notes ("No voice called 'Bob'"), a JSON array
    notes_json      TEXT    NOT NULL DEFAULT '[]' CHECK (json_valid(notes_json)),
    -- relative to the Voice folder; NULL while no file is kept
    file            TEXT,
    created_at      TEXT    NOT NULL,
    -- What was spoken, of any length. Last, so that reading the columns before it never
    -- walks a long text.
    text            TEXT    NOT NULL
);
CREATE INDEX voice_clips_created ON voice_clips(created_at DESC, id DESC);
CREATE INDEX voice_clips_model ON voice_clips(model_id);
CREATE INDEX voice_clips_working ON voice_clips(state) WHERE state = 'working';
"#;
```

`MIGRATIONS` is now `[V1, V2, V3, V4, V5]`.

## The types, as written (`crates/store/src/voice.rs`, re-exported from `store`)

`pub use voice::{ClipState, VoiceClipRow, VoiceFile, VoiceModelRow, VoiceRow, VoiceSource};`

```rust
// sql_enum!: Serialize/Deserialize, Display, FromStr, ToSql/FromSql, ::ALL, .as_str()
pub enum VoiceSource { Catalog /* "catalog" */, Search /* "search" */, Import /* "import" */ }
pub enum ClipState { Working /* "working" */, Done /* "done" */, Stopped /* "stopped" */, Failed /* "failed" */ }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceFile { pub path: String, pub size: u64, pub sha256: String, pub local: bool }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceModelRow { pub id: String, pub catalog_id: Option<String>, pub name: String, pub family: String,
    pub clones: bool, pub tried: bool, pub voices: Option<Vec<String>>, pub default_voice: Option<String>,
    pub languages: Vec<String>, pub size_bytes: u64, pub source: VoiceSource, pub repo: Option<String>,
    pub revision: Option<String>, pub backbone: VoiceFile, pub mmproj: VoiceFile,
    pub licence_json: Option<String>, pub added_at: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceRow { pub id: String, pub name: String, pub language: Option<String>, pub transcript: Option<String>,
    pub kind: String /* "reference" */, pub reference_sha256: String, pub seconds: f64, pub sources_json: String,
    pub consent_version: u32, pub consent_text: String, pub consent_at: String, pub created_at: String }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VoiceClipRow { pub id: String, pub text: String, pub model_id: Option<String>, pub model_name: String,
    pub voice_label: String, pub voice_ids_json: String, pub seed: i64, pub rate: u32, pub seconds: f64,
    pub state: ClipState, pub pieces_done: u32, pub pieces_total: u32, pub error_json: Option<String>,
    pub notes_json: String, pub file: Option<String>, pub created_at: String }
```

Field names and types are the brief's, verbatim. Nothing was added to a row type and nothing left out.

## The methods, as written (`impl Store`, all `async`)

```rust
pub async fn insert_voice_model(&self, row: VoiceModelRow) -> Result<(), StoreError>;
pub async fn voice_models(&self) -> Result<Vec<VoiceModelRow>, StoreError>;
pub async fn voice_model(&self, id: &str) -> Result<Option<VoiceModelRow>, StoreError>;
pub async fn set_voice_model_voices(&self, id: &str, voices: Vec<String>, default_voice: Option<String>) -> Result<Option<VoiceModelRow>, StoreError>;
pub async fn delete_voice_model(&self, id: &str) -> Result<Option<VoiceModelRow>, StoreError>;
pub async fn voice_model_files(&self) -> Result<Vec<VoiceFile>, StoreError>;
pub async fn insert_voice(&self, row: VoiceRow) -> Result<(), StoreError>;
pub async fn voices(&self) -> Result<Vec<VoiceRow>, StoreError>;
pub async fn voice(&self, id: &str) -> Result<Option<VoiceRow>, StoreError>;
pub async fn voice_by_name(&self, name: &str) -> Result<Option<VoiceRow>, StoreError>;
pub async fn rename_voice(&self, id: &str, name: &str) -> Result<Option<VoiceRow>, StoreError>;
pub async fn delete_voice(&self, id: &str) -> Result<Option<VoiceRow>, StoreError>;
pub async fn insert_voice_clip(&self, row: VoiceClipRow) -> Result<(), StoreError>;
pub async fn update_voice_clip(&self, id: &str, state: ClipState, pieces_done: u32, rate: u32, seconds: f64, file: Option<String>, error_json: Option<String>, notes_json: String) -> Result<Option<VoiceClipRow>, StoreError>;   // `rate` added in Fix round 0
pub async fn voice_clip(&self, id: &str) -> Result<Option<VoiceClipRow>, StoreError>;
pub async fn voice_clips(&self, before: Option<(String, String)>, limit: u32) -> Result<Vec<VoiceClipRow>, StoreError>;
pub async fn delete_voice_clip(&self, id: &str) -> Result<Option<VoiceClipRow>, StoreError>;
pub async fn working_voice_clips(&self) -> Result<Vec<VoiceClipRow>, StoreError>;
```

What each does, where the brief left it open:

| Method | Behaviour |
|---|---|
| `insert_voice_model` | An upsert by id (`ON CONFLICT(id) DO UPDATE`): a model added again replaces its row, and its clips keep their link. Not `INSERT OR REPLACE`, which deletes the row first and would set those clips' `model_id` to NULL. `InvalidInput`: empty id, a file with an empty path, `licence_json` that is not JSON, a size over `i64::MAX`, a time in the wrong form |
| `voice_models` | Newest first (`added_at DESC, rowid DESC`) |
| `set_voice_model_voices` | Sets `voices` (to `Some(list)`, which may be empty) and `default_voice`. Returns the model as it now is; `Ok(None)` when it is not installed |
| `delete_voice_model` | Returns the row as it was (`None` when there was none). The clips made with it stay: `model_id` becomes NULL, `model_name` stays |
| `voice_model_files` | Both files of every model, backbone then mmproj, newest model first. A file two models share is listed once for each. The paths are as stored (relative to the models folder, absolute when `local`): the caller resolves them |
| `insert_voice` | `Conflict` when another voice has the name however it is typed, or the id is taken; nothing changes. `InvalidInput`: empty id, empty or blank name, a kind other than `reference`, `seconds` not finite or negative, `sources_json` not JSON, `consent_version` 0 or empty `consent_text`, a time in the wrong form |
| `voices` | Newest first (`created_at DESC, rowid DESC`) |
| `voice_by_name` | Compares the names lower-cased (Rust `str::to_lowercase`, so every alphabet); no trimming |
| `rename_voice` | Returns the voice as it now is; `Ok(None)` when there is no such voice; `Conflict` when another voice has the name; `InvalidInput` for an empty or blank name. A voice can take its own name typed another way |
| `delete_voice` | Returns the row as it was. No clip is touched |
| `insert_voice_clip` | `Conflict` when the id is taken. `InvalidInput`: empty id, a `model_id` that is not installed (the message names the id), `seconds` not finite or negative, `voice_ids_json`, `notes_json` or `error_json` not JSON, a time in the wrong form |
| `update_voice_clip` | Replaces exactly the seven fields given, `rate` among them since Fix round 0 (`None` clears `file` or `error_json`). Returns the clip as it now is; `Ok(None)` when there is no such clip. `InvalidInput` (and no change) for bad `seconds` or JSON |
| `voice_clips` | Newest first by `(created_at, id)`, both descending. `before` is the previous page's last `(created_at, id)`; the page holds the clips strictly after it (`WHERE (created_at, id) < (?, ?)`). `limit` 0 means no limit, as `sql_limit` means it elsewhere in the store |
| `delete_voice_clip` | Returns the row as it was, with its `file` for the caller to remove |
| `working_voice_clips` | `state = 'working'`, oldest first (`created_at, id`) |

The store never touches a file on disk.

## Decisions the task left to me

1. **Foreign keys are on in this store** (`crates/store/src/actor.rs`, `configure`: `PRAGMA foreign_keys = ON` on every connection, file or memory, before the migrations run). So `voice_clips.model_id` is `REFERENCES voice_models(id) ON DELETE SET NULL`, and the delete method does nothing extra. Tested at the SQL level (`version_5_keeps_the_clips_of_a_deleted_model`) and through the store (`a_clip_outlives_its_model_and_its_voices`).
2. **Deleting a voice deletes no clip.** `voice_label` and `voice_ids_json` are plain columns with no foreign key.
3. **Timestamps: see Concern 1.**
4. **The unique name: see Concern 2.**
5. **Privacy.** No error this module makes carries a voice's name, a clip's text or a path. A taken name is refused with "another voice already has that name". Three tests assert that a refusal does not repeat the name or the text. Ids do appear in messages.
6. **`text` is the last column of `voice_clips`**, so reading the other columns of a row never walks a long text. It has no length CHECK; a test stores 80,000 characters through SQL and 54,000 through the store.
7. **Three indexes**: `voice_clips_created (created_at DESC, id DESC)` for paging, `voice_clips_model (model_id)` for the foreign key's own lookup when a model is deleted, and a partial `voice_clips_working` for the start-up check. A test reads `EXPLAIN QUERY PLAN` and asserts the page query uses its index without a sort and the working query uses its index.
8. **Updates return `Option<Row>`** rather than failing with `InvalidInput` for a missing row (as `update_creation_run` does), so a caller can tell "no such voice" from "the name is taken".

## Tests

Test first, in four rounds. Each round the tests were written and run before the code; in the store rounds the methods existed only as stubs that returned `InvalidInput("not written yet")`, so the tests compiled and failed at run time.

**Red, schema** (`cargo test -p store --lib schema::`, before `V5` existed; the lines are the run's own, shortened, with my notes in brackets):
```
assertion `left == right` failed: one step from version 4      (MIGRATIONS.len())
  left: 4
 right: 5
thread 'schema::tests::version_5_checks_what_the_voice_tables_hold' panicked at crates/store/src/schema.rs:1205:9:
  left: 4          (user_version after to_latest)
 right: 5
    schema::tests::a_database_newer_than_v5_is_refused
    schema::tests::a_version_3_database_upgrades_through_v4_then_v5
    schema::tests::v4_keeps_the_rest_of_01x_studio_and_the_order_of_the_list
    schema::tests::v4_maps_each_01x_family_to_its_recipe_and_keeps_every_row
    schema::tests::v5_adds_the_voice_tables_to_a_version_4_database
    schema::tests::version_5_checks_what_the_voice_tables_hold
    schema::tests::version_5_keeps_the_clips_of_a_deleted_model
test result: FAILED. 9 passed; 7 failed; 0 ignored; 0 measured; 139 filtered out
```
The two `v4_` tests failed because their shared helper pins the latest version; that is the pin the brief said to update.

**Red, voice models / voices / clips** (`cargo test -p store --lib voice::`):
```
thread 'voice::tests::a_voice_model_reads_back_as_written' panicked: insert: InvalidInput("not written yet")
test result: FAILED. 0 passed; 5 failed; ...            (models)
thread 'voice::tests::a_voice_name_is_unique_without_regard_to_case' panicked: Mira: InvalidInput("not written yet")
test result: FAILED. 5 passed; 5 failed; ...            (voices)
thread 'voice::tests::clips_page_newest_first_across_clips_of_the_same_time' panicked: insert: InvalidInput("not written yet")
test result: FAILED. 10 passed; 7 failed; ...           (clips)
```

**Green** (`cargo test -p store`, at HEAD):
```
test result: ok. 175 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out     (unit: 151 before, 24 new)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out       (tests/store_api.rs)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out       (doc-tests)
```

The new tests:

- `schema.rs` (5 new, 1 renamed, 1 helper changed):
  - `v5_adds_the_voice_tables_to_a_version_4_database`: a version 4 database with a row in **every** table (the search index's own tables and `sqlite_sequence` included; the test fails if any table is empty); one step to 5; every table compared row for row before and after; the three new tables exist and are empty; running again changes nothing.
  - `a_version_3_database_upgrades_through_v4_then_v5`: built with the file's `at_v3_with_rows`; after one `to_latest` the models have their recipes and `gen_loras` exists (V4's work), the Voice tables exist (V5's work), every other table is as it was, and the result (rows and `sqlite_master`) equals the same database upgraded to 4 first and then to 5.
  - `an_02x_database_file_opens_with_what_it_held_and_voice_empty`: a version 4 file opened with `Store::open`; old data reads; Voice is empty; a model, a voice and a clip are written, and read back after the file is opened again.
  - `version_5_checks_what_the_voice_tables_hold`: every CHECK of the three tables (the three enum columns, the seven JSON columns, the four yes-or-no columns, every size, length and count, the consent version), the unique name key, the three primary keys, the foreign key on insert, a long text.
  - `version_5_keeps_the_clips_of_a_deleted_model`.
  - `a_database_newer_than_v5_is_refused` (was `..._v4_...`: `found: 6, known: 5`); `migrate_to_latest` now asserts 5.
- `voice.rs` (19): round-trips of each row type; a model added again; what each insert refuses; a model's voices; deletes of each kind and what they return; `voice_model_files`; the unique name in ASCII and beyond (`Zoë Šťastná` / `ZOË ŠŤASTNÁ`), `voice_by_name`, rename; update of a clip; paging 7 clips, three sharing one time and two another, in pages of 1, 2, 3, 4, 7 and 30, with each clip seen once and in order; `working_voice_clips`; a clip outliving its model, its voice, and its model being added again; the time format; the query plans.

**Do the tests bite?** Deliberate breakages, each run and then undone: `INSERT OR REPLACE` in place of the upsert (1 test failed), `id ASC` in the page order (2 failed), `to_ascii_lowercase` for the name key (1 failed), no `ON DELETE SET NULL` (2 failed), and V5 without the consent CHECK, without `CHECK (rate >= 0)` and without `CHECK (tried IN (0, 1))` (1 failed each time). The CHECK assertions added in `2d301f3` were written after V5, so these last runs are what shows they test something.

## Checks (all at HEAD `2d301f3`, `CARGO_TARGET_DIR=/home/user/hu-r2/target`)

| Command | Result |
|---|---|
| `cargo fmt --all --check` | exit 0, no output |
| `cargo clippy -p store --all-targets -- -D warnings` | exit 0, `Finished dev profile` with no warning |
| `cargo test -p store` | exit 0: 175 + 4 + 0 passed, 0 failed |
| `python3 -I scripts/docs_test.py` | exit 0: `Ran 84 tests ... OK` |

The `app` crate was not built, and no cargo command ran without `-p store` (except `cargo fmt`, which builds nothing). `cargo doc -p store` shows one warning, in `config.rs:529`, which was there before.

## Schema-version pins found

Searched the whole repository (`git grep`) for `MIGRATIONS`, `user_version`, `TooNew`, `MigrationError`, `schema.rs`, `sqlite_master`, and "schema"/"version" near 4.

**Inside `crates/store` (fixed):**
- `schema.rs` test helper `migrate_to_latest`: doc and assert said 4, now 5.
- `schema.rs` test `a_database_newer_than_v4_is_refused`: with V5, version 5 is no longer "too new"; renamed and now checks `found: 6, known: 5`.
- `actor.rs:225` asserts only `version >= 1`; `migrations_set_user_version` compares with `MIGRATIONS.len()`. Both left alone.
- `lib.rs` crate doc listed what the database holds; Voice added.

**In `src-tauri` (listed, not edited): no pin of "the latest is 4" exists.** What mentions the schema:
- `src-tauri/src/downloads.rs:263` and `:4670`: comments saying "schema 4 maps it by family alone" / "schema 4's recipe by family". They describe what version 4 did and are still true.
- `src-tauri/src/pinned/tests.rs:104-142`: a test that reads every `.rs` file under `crates/store` (except `schema.rs` and `pinned.rs`) and fails if one contains the text `pinned_instructions` or a pin-writing call. `voice.rs` contains neither. I could not run it (it is in the `app` crate).
- Nothing in `src-tauri` reads `user_version`, `MIGRATIONS`, `MigrationError::TooNew` or a schema number.

**Elsewhere (not edited):**
- `crates/models/src/gen_catalog.rs:78` and `:1486`: "schema 4 gives every model 0.1.x installed..." History, still true.
- `ARCHITECTURE.md:553`, `:1076`, `:1529`: "schema version 4 gives each of its rows its recipe", "0.2.0 adds schema version 4 ... an older app cannot read a database at version 4", "schema version 4 keeps every row of a version 3 database". History, still true.
- `docs/dev/0.2.0/plan.md:1640-1641` holds the old test (`TooNew { found: 5, known: 4 }`) as a code sample of the 0.2.0 plan. A record of that release; left alone.
- `e2e/*.py` write rows into the app's own database after the app has migrated it; none sets or reads a version.
- `scripts/docs_test.py` pins nothing about the schema.

## Files changed outside the brief's list, and why

- **`ARCHITECTURE.md`** (commit `d32d6c5`, 2 lines added in section 12). No sentence there said "the latest is 4", but section 12 lists the schema version by version ("0.1.0 adds schema version 3", "0.2.0 adds schema version 4"), so after this task the list would have ended one version short. I added one paragraph, "0.3.0 adds schema version 5", in the same form as the 0.2.0 one. Task V10 owns the Voice section of the docs; its file list does not name section 12. If the controller would rather V10 wrote this, drop this one commit; nothing else depends on it. `docs_test.py` passes with and without it.
- No other file. `docs/dev/0.3.0/voice-design.md` was not touched.

## Concerns

1. **Timestamps are text, not the store's usual Unix milliseconds.** The dispatch said to follow "the format the store's other tables use". Every other table holds `INTEGER` Unix ms (`now_ms()`), with `i64` fields in Rust. The brief's rows say `added_at: String`, `created_at: String`, `consent_at: String`, a cursor of `(String, String)`, and the contract says `createdAt: string`. Those cannot both hold, and the dispatch said to keep to the brief, so the columns are `TEXT`. The form is the one string form of a time the store already writes (`audit.rs`, `rfc3339`): RFC 3339 in UTC with exactly three decimals, `2026-11-30T09:15:02.123Z`, which is `format!("{:.3}", jiff::Timestamp::now())`. **The inserts refuse any other form** (`InvalidInput`), because paging orders by the text and only a fixed width keeps text order equal to time order (`.5Z` would sort after `.50001Z`). Later tasks must write times with that one-liner; `jiff::Timestamp::now().to_string()` alone is refused. If Unix ms was meant, the row types have to change (`i64`), which is the controller's call; V5 is not shipped, so it can still change.
2. **The unique name uses a stored key column, not an index on `lower(name)`.** The brief says "a unique index on the lower-cased name". SQLite's `lower()` changes A to Z only, so with `lower(name)` the voices `Zoë` and `ZOË` could both exist, and a `zoë:` line would then mean two voices. So `voices` has one column the row type does not show, `name_key` (the name lower-cased by Rust's `str::to_lowercase`), under the unique index `voices_name`, and `voice_by_name` compares the same way. Names are not Unicode-normalised: the same letters spelt as one code point and as letter plus combining mark are two names (the store has no normalisation crate).
3. **(Resolved in Fix round 0: `update_voice_clip` now takes `rate`; `pieces_total` stays insert-only by the coordinator's ruling.)** `rate` and `pieces_total` can only be set at insert. `update_voice_clip`'s signature, kept verbatim, has no parameter for either. Plan V7 inserts the `working` row and then splits the text and speaks in a background task. So V7 must split before it inserts (to know `pieces_total`), and `rate` (the model's sample rate, known only once the first WAV comes back) stays whatever the insert said; 0 is accepted and documented as "not known yet". Nothing in the contract's `VoiceClip` shows `rate`, so nothing the webview shows is wrong, but the stored value will be 0 or a guess unless the signature gains a `rate`.
4. **Design 6.4 says the reference WAV's path is stored; the brief's `VoiceRow` has no field for it.** I kept to the brief. Nothing is lost while the path stays the fixed `<Voice folder>/voices/<id>/reference.wav` of plan V8 (whose test also wants "the stored row carries no path"). The design sentence and the plan disagree; one of them should be corrected.
5. **One rule beyond the brief: a voice cannot be stored without its consent.** `voices.consent_version` has `CHECK (consent_version >= 1)`, and `insert_voice` refuses version 0 or empty `consent_text`. Design 6.9 requires consent for every voice made from audio, and `reference` is the only kind, so this is a backstop for V8's own check. Say so if the store should not judge this, and I will take both out (V5 is not shipped).

Smaller notes for the tasks that follow, none of them a defect here:
- **"voice deleted" has to be worked out when a clip is read.** No method rewrites a clip's `voice_label`, and deleting a voice touches no clip, so the label the contract wants for a deleted voice comes from comparing `voice_ids_json` with `voices()`.
- **A clip's model must be installed when the clip is inserted** (`InvalidInput` otherwise, from a check in the method backed by the foreign key). A model deleted between the app's own check and the insert gives that error.
- **The dispatch and the plan disagree on the start-up repair**: the dispatch says clips left `Working` become `Stopped`, plan V7 item 3 says `failed` with a sentence. The store takes either through `update_voice_clip`.
- `insert_voice_model` on an id that exists overwrites `voices` and `default_voice` with the row given, `None` included.
- A `Conflict` from `insert_voice` is almost always the name (the message says which); `rename_voice`'s `Conflict` is always the name.

---

## Fix round 0 (brief defect)

**Status: DONE.** Commit `a3e33e2c5cf5815fe25b2d8abcf340eacc3ff168` on `wt/r3` (range for the whole task: `8cd02e75da840bdccd558f300f09fcdea3d91fc0..a3e33e2c5cf5815fe25b2d8abcf340eacc3ff168`, 8 commits). Working tree clean.

**The ruling.** A clip is inserted as `Working` before any sound exists, and its sample rate is only known when the engine returns the first piece. So `update_voice_clip` gains `rate: u32`, right after `pieces_done`. A clip is inserted with rate 0, "not known yet". Nothing stops a later update from writing 0 again (the ruling: keep it simple). `pieces_total` stays insert-only: the text is split before the insert.

**The new signature, as written:**
```rust
#[allow(clippy::too_many_arguments)]
pub async fn update_voice_clip(
    &self,
    id: &str,
    state: ClipState,
    pieces_done: u32,
    rate: u32,
    seconds: f64,
    file: Option<String>,
    error_json: Option<String>,
    notes_json: String,
) -> Result<Option<VoiceClipRow>, StoreError>;
```
The statement is now `UPDATE voice_clips SET state = ?2, pieces_done = ?3, rate = ?4, seconds = ?5, file = ?6, error_json = ?7, notes_json = ?8 WHERE id = ?1`. Return value and refusals are as before (`Ok(None)` for no such clip; `InvalidInput`, and no change, for `seconds` that is not a number of seconds or JSON that is not JSON).

**What else changed in the commit:**
- `voice.rs`: the doc comment of each row type (`VoiceModelRow`, `VoiceRow`, `VoiceClipRow`) now says its times are text, RFC 3339 in UTC with milliseconds (`2026-11-30T09:15:02.123Z`), written with `format!("{:.3}", jiff::Timestamp::now())`, and that the insert refuses any other form. `VoiceRow`'s says the row holds no path and the reference is found from the id. `VoiceClipRow.rate`'s says 0 means "not known yet" and the rate comes with the first piece.
- `schema.rs`: one SQL **comment** inside V5 (not shipped): `-- samples a second` became `-- samples a second; 0 until the first piece has been spoken`. No column, CHECK or index changed. V1 to V4 untouched. The SQL block earlier in this report is updated to match.
- No file outside `crates/store/src/voice.rs` and `crates/store/src/schema.rs`.

**Test first.** The parameter was first added to the signature and ignored, so everything compiled and the new test failed at run time.

New test: `voice::tests::a_clips_rate_is_recorded_with_its_first_piece`. A clip is inserted with rate 0 (with a model, a voice label, voice ids and a seed that differ from the defaults, and a second clip beside it); it reads back with rate 0; an update with the first piece (`Working`, 1 piece, 32000, 2.5 s) returns and reads back a row equal to the recorded one except `rate`, `pieces_done` and `seconds`; a last update (`Done`, 3 pieces, 32000, 7.25 s, a file) keeps 32000; the other clip is as it was.

Tests changed for the new signature (each call now passes a rate): `voice::tests::a_clip_is_updated_as_its_pieces_are_spoken`, `voice::tests::the_clips_left_working_are_listed_oldest_first`.

Red (`RUST_BACKTRACE=0 cargo test -p store --lib voice::`, the parameter ignored):
```
thread 'voice::tests::a_clips_rate_is_recorded_with_its_first_piece' panicked at crates/store/src/voice.rs:1655:9:
assertion `left == right` failed: the other columns are untouched
  left: Some(VoiceClipRow { id: "c1", ..., seed: -7, rate: 0, seconds: 2.5, state: Working, pieces_done: 1, pieces_total: 3, ... })
 right: Some(VoiceClipRow { id: "c1", ..., seed: -7, rate: 32000, seconds: 2.5, state: Working, pieces_done: 1, pieces_total: 3, ... })
    voice::tests::a_clips_rate_is_recorded_with_its_first_piece
test result: FAILED. 19 passed; 1 failed; 0 ignored; 0 measured; 156 filtered out
```
The two rows differ only in `rate` (the `...` stand for fields that were equal in the run's output).

Green and the checks, all at `a3e33e2`, with `CARGO_TARGET_DIR=/home/user/hu-r2/target`:

| Command | Result |
|---|---|
| `cargo fmt --all --check` | exit 0, no output |
| `cargo clippy -p store --all-targets -- -D warnings` | exit 0, `Finished dev profile`, no warning |
| `cargo test -p store` | exit 0: `test result: ok. 176 passed; 0 failed` (unit, one more than before), `ok. 4 passed` (`tests/store_api.rs`), `ok. 0 passed` (doc-tests) |
| `python3 -I scripts/docs_test.py` | exit 0: `Ran 84 tests ... OK` (no doc changed this round) |

```
test voice::tests::a_clips_rate_is_recorded_with_its_first_piece ... ok
test voice::tests::a_clip_is_updated_as_its_pieces_are_spoken ... ok
test voice::tests::the_clips_left_working_are_listed_oldest_first ... ok
```

**Concerns after this round:** none new. Concern 3 is closed. Concerns 1, 2, 4 and 5 were accepted by the coordinator as done. One thing for V7 to know: every `update_voice_clip` call writes the rate it is given, so a caller that passes 0 after a rate was set puts 0 back.
