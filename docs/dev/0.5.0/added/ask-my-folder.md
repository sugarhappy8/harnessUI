# Ask my folder: answers from your own documents (C1)

Design notes for the 0.5.0 build, written in DESIGN ONLY mode: no product code. The kit item is
`build-kit/sections/C1-big-features.md`, C1.1-C1.10. The kit's overview placed it in 0.7.0 (its
section file said 0.6.0 for C1.1-C1.9 and 0.7.0 for the reranker). The owner ships the whole kit as
one release, so every step here is part of 0.5.0.

These notes are the design page the kit asked C1.2 to write. Task C1.2 adds the owner's model short
list (section 3.1) and the first numbers (section 13). Task C1.9 fills the rest of section 13.

Where this meets the rest of the release design (`docs/dev/0.5.0/design.md`):
- [A1 step 1](../design.md#a1-the-app-never-opens-when-the-chat-database-cant-be-opened-step-1):
  A1.1 (a copy of `app.db` before each upgrade) must be merged before C1.3's database step.
- [A2](../design.md#a2-allow-all-after-the-model-has-read-outside-content): a library passage is
  outside content. Whatever A2 builds for Allow all after outside content applies to it unchanged.
- [C2 step 1](../design.md#c2-step-1-export-a-chat): an exported chat shows a library source as
  its file name and folder (section 12).
- [E6.6](../design.md#e66-architecturemd-136-claims-one-network-module): C1 contacts nothing new,
  so it adds no row to ARCHITECTURE.md 13.6.
- [E1](../design.md#e1-make-text-bigger): the Library page must stay usable at the largest text
  size.
- [Owner decisions](../design.md#owner-decisions): OD-17 joins that table with the safe default of
  section 3.

---

## 1. What you get

- Settings gets a **Library** page. You choose folders of your own documents. The app reads the
  PDFs (with text), Word files (`.docx`), Markdown and plain text files inside them, on this
  computer, and keeps an index of short passages.
- In a chat, you switch on the **Library** group in Tools. The model can then look up passages
  that answer your question by what they mean, not only by the words you used, and it cites them
  as `[n]`, numbered together with any web sources of that chat.
- Under the tool card you see the passages found as chips. A chip opens the source beside the
  chat: file name, folder, page when known, the passage, and **Open file** and **Show in folder**.
- Reading happens in the background, steps aside while a reply is being written, and can be
  paused. Files that cannot be read are listed with the reason, never dropped silently. A file
  kept online only (OneDrive, iCloud Drive) is listed and read once it is on this computer.
- **Delete the index** removes every passage from the index. Your files are never changed. What a
  chat already quoted stays in that chat until the chat is deleted (section 4.2).
- With projects (another area of this release), a project can use a library of its own; the
  commands it needs to make one are built here.
- Without a library model the page says so. Under OD-17's safe default no model is offered in this
  release, so a normal install shows that line until the owner picks a model (section 3.1).

---

## 2. Today (checked in the code at 18d896e, the plan worktree of `claude/0.5.0`)

- No part of the app searches by meaning. `build_args` has no embedding or reranking flag
  (`crates/runtime/src/llama/launch.rs:433`), and `LaunchConfig` has no role field
  (`crates/runtime/src/llama/launch.rs:214-259`).
- The pinned engine is llama.cpp b12774 (`llama.lock.json`). `llama-server --help` of the pinned
  Mac build (`.cache/llama-mac/llama-server`) lists `--embedding`/`--embeddings`,
  `--pooling {none,mean,cls,last,rank}`, `--rerank`/`--reranking`, `-b/--batch-size` (default
  2048), `-ub/--ubatch-size` (default 512) and `--embd-normalize` (default 2). So the flags exist;
  C1.1 still has to prove they work together with every flag the app always passes.
- The pattern for one more managed `llama-server` is the dictation engine
  (`src-tauri/src/dictate/engine.rs:1-24`). It places itself with `voice::engine::place`
  (`src-tauri/src/voice/engine.rs:198`). Voice's `launch_config`
  (`src-tauri/src/voice/engine.rs:1478-1503`) always takes an audio part (`mmproj`), so the library
  engine needs its own small launch function.
- Crash registry slots: `track_dictate` and `untrack_dictate` (`src-tauri/src/children.rs:151`,
  `:159`); the test that keeps each function on its own slot is at `:247-268`.
- The places that stop the dictation engine: `src-tauri/src/lib.rs:567-568` (managed state),
  `:767` (no new starts while quitting), `:800` (stop on quit); `src-tauri/src/updates.rs:705-706`
  (before an update); `src-tauri/src/runtime_manager.rs:665-685` (chat model load);
  `src-tauri/src/gpu_lease.rs:218-220` (Studio jobs).
- Model files in use are listed by `hub::app_model_files` (`src-tauri/src/hub.rs:1719-1728`) and
  `files_in_use` (`src-tauri/src/voice/models.rs:706`). The speech model's download and remove
  commands are `src-tauri/src/dictate/commands.rs:41` and `:66`.
- *Show in folder* already exists for Studio: `studio_show_in_folder`
  (`src-tauri/src/studio/commands.rs:293-309`) checks the file is there and calls the opener
  plugin's `reveal_item_in_dir`; `open_path` is used at `src-tauri/src/logging.rs:75`.
- The catalog reads each key it knows as a raw map and ignores the rest
  (`crates/models/src/catalog.rs`); a downloaded catalog must pass a minisign check
  (`crates/models/src/catalog.rs:5`, `:497-511`). `catalog/models.json` has no `embedding` key.
- Web search stores numbered sources per chat: table `sources`
  (`crates/store/src/schema.rs:288-306`, one number per address through `sources_chat_url`);
  `record_sources` numbers hits in order, keeps an address's number, and leaves out hits past
  `MAX_SOURCES_PER_CHAT` (`crates/store/src/sources.rs:355-365`). The window gets `SourceDto`
  (`src-tauri/src/search_cmd.rs:354-391`) with no kind and no page.
- `search_cmd::CITE_HINT` is public (`src-tauri/src/search_cmd.rs:60`). Web search's action is
  read-only, not outbound and not network (`src-tauri/src/search_cmd.rs:858-882`), with its own
  scope `Scope::WebSearch`. The server is registered at `src-tauri/src/toolset.rs:75`.
- The chips read only the first line of a result, which the app writes
  (`src/components/sources/SearchHits.tsx:13-18`); `readNumber` reads `[n]` at the start of a
  `read_source` result (`:21-24`). The `Source` type has no kind or page
  (`src/components/sources/types.ts:5-25`). The Sources tab shows the address (`:94`) and **Open in
  browser** (`:136` of `src/components/workbench/SourcesTab.tsx`).
- Policy: `Scope` is at `crates/policy/src/engine.rs:22-116` (`WebSearch` at `:85`). A read-only
  action gets no shortcut in Ask first: it asks unless a grant covers it (`:349-382`). In Allow all,
  after outside content, only a `network` action asks again (`:341-344`, reason
  `UntrustedContentThenOutbound`).
- Grants live in memory only (`src-tauri/src/turns.rs:220-245`). The audit table has no scope
  column (`audit_log_v2`, `crates/store/src/schema.rs:350-368`).
- Every executed tool marks the rest of the turn as holding outside content
  (`crates/agent/src/turn/runner.rs:2015`), and tool output reaches the model inside the
  tool-output markers (`crates/agent/src/prompt.rs:961`, `:1003`).
- The tool catalog has entries and groups (`GROUPS` at `src-tauri/src/tool_catalog.rs:230`, the
  search group at `:534-557`, `web_search` at `:1073`, `group()` and `label()` at `:1445-1455`). Its
  test host, `builtin_host` (`:1734`), builds every built-in server that needs no running app, in
  the order `src-tauri/src/toolset.rs:54-96` registers them, and
  `every_registered_built_in_tool_has_an_entry_with_valid_examples` (`:1861`) checks their examples
  against the real schemas. Entries of servers that need the database are checked against
  hand-written shapes instead (`agreed_shapes`, `:1778`; `:1926`).
- New chats turn on only the groups in `DEFAULT_ON_BUILTIN` (`src-tauri/src/mcp_cmd.rs:106-111`);
  the test lists the groups that stay off (`:1966-1993`).
- Tool names and kinds: `ToolKind` (`src/lib/words.ts:2035-2051`), `TOOL_NAMES` (`:2056`), kept in
  step with the catalog by `src/lib/toolNames.test.ts:5-26`; one icon per kind in
  `src/components/toolIcons.ts:23-40`.
- The PDF reader runs in a worker process: flag `--internal-pdf-worker`, 64 MB file limit, 4 MB
  text limit, 1 GB memory cap, `limit_own_memory`, `extract_text`
  (`crates/tools/src/pdf.rs:10-16`, `:37`, `:115`); the app dispatches worker flags in
  `src-tauri/src/main.rs:7-28`. The worker exits 0 with the text on stdout and 2 for every failure;
  the app turns any other ending into `Unreadable` (`crates/tools/src/pdf.rs:78-100`, `:148-149`).
  Its real-process test doubles as the worker (`crates/tools/tests/pdf_worker.rs`, registered with
  `harness = false` at `crates/tools/Cargo.toml:65-69`). Attachments give it 30 seconds
  (`src-tauri/src/attachments.rs:1378`).
- The workspace has `zip` (`Cargo.toml:120`). `quick-xml` 0.42 is already a direct dependency of
  `crates/browser` (`crates/browser/Cargo.toml:49`, default features off), which parses saved SVG
  pictures with it (`crates/browser/src/capture/assets.rs:512-578`); `plist` uses it too. It is in
  `THIRD-PARTY-NOTICES.md:2889` (MIT) and has no `[workspace.dependencies]` entry.
- Tests can capture the log: `the_keys_never_reach_the_log` (`src-tauri/src/share/tests.rs:1610`)
  sets a `tracing_subscriber` writer into a buffer at TRACE as the default on a current-thread
  runtime, and `crates/models/src/catalog.rs:1030-1058` has a small capturing subscriber. The store
  runs every query on its own `store-db` thread with the only connection
  (`crates/store/src/actor.rs:1-7`, `:119-126`), so a thread-local capture does not see its events.
- A command module can test its own wiring: `every_command_is_for_the_main_window_only`
  (`src-tauri/src/reverse_cmd.rs:1039`) checks that each of its commands calls `only_main_window`
  first, is in `commands.list`, is granted in `capabilities/main.json` and is in
  `generate_handler!`. `commands_list_matches_capabilities` (`src-tauri/src/commands.rs:141`) checks
  that every listed command is granted to the main window only.
- Paths: `PathSandbox::new` and `check` (`crates/policy/src/path.rs:401`, `:476`). Folder rules:
  `is_broad` (drive root, the Users or home parent, the home folder itself;
  `src-tauri/src/permissions.rs:56-71`, private today), the app's own and key folders (`:130-150`),
  the overlap rule (`overlaps`, `:154-156`, private today), `forbidden_for_tools` (`:161`), and
  `approve_folder` (`:170`), which opens the folder picker from Rust.
- The model-in-use counter: `BusyKind` (chat turn, model check, other app;
  `src-tauri/src/state.rs:44-51`) and `BusyCounter` (`:56`).
- The `@` mention index walks folders without following links, with a list of folders it skips
  and a file limit (`crates/tools/src/symbols/index.rs:49`, `:290-345`, links at `:308-309`).
- Settings shows 17 rows (`src/components/SettingsDialog.tsx:730-746`, row class at `:42-43`,
  dialog `h-[41rem]` at `:719`). Its test says 17 rows of 32 px fill 600 of the 607 px
  (`src/components/SettingsDialog.test.tsx:79-95`); `e2e/scripted_agent.py:485` asserts 17 labels,
  and `e2e/m8_offline.py:61-79` lists the 17 pages.
- The approval card takes only the request and the answer callback
  (`src/components/ApprovalCard.tsx:67-70`). The chat's cloud host is on the chat
  (`src/lib/types.ts:30-32`) and shown in the header (`src/components/ChatView.tsx:651`).
  `ChatContext` (given to built-in servers) has no cloud flag
  (`crates/mcp-host/src/builtin.rs:111-135`).
- Preview harness: `NOT_STUDIO` (`e2e/preview/shoot.mjs:46`), `SCREENS` (`:118`), `TALK_SIZES`
  (`:651`), the `t-` prefix added at `:711`.
- CI fetches only the chat and voice test models, and its cache key names those fetch scripts
  (`.github/workflows/ci.yml:104-125`), so a new embedding contract test skips there.
- No environment variable moves the data folder (`build-kit/sections/BUILD-ENV.md:185`, section
  2.4), and the dev app must never run against the installed app's live data
  (`docs/dev/0.5.0/plan.md:33`). Real-window checks are the owner's.
- `docs/dev/0.5.0/plan.md:21` says 0.5.0 has no schema step (A1.1 first).
- Docs: `CHANGELOG.md:5` already has the `## 0.5.0 (unreleased)` heading with Changed, Fixed and
  Known limits. `docs/SPEC.md` has no Settings section (its feature list is `docs/SPEC.md:49-92`);
  it calls itself the owner's spec (`:1`) and has been changed with italic notes (`:7`, `:116`,
  `:121`). This release's docs tasks add lines to it (C2.3 in `docs/dev/0.5.0/plan.md:408-411`;
  B15.4 in the screens area plans a Settings list there). `ARCHITECTURE.md` has the dictation
  engine at 7.12 and Talk at 7.13, attachments at 8.6 (`:798`), the built-in servers table at 9.3
  (`:878`), storage at 12 (`:1096`), the policy engine at 13.3 (`:1188`), the path sandbox at 13.4
  (`:1307`), untrusted content at 13.5 (`:1330`) and network use at 13.6 (`:1352`).
- CI runs `cargo test --workspace` on Windows and macOS in its installer job
  (`.github/workflows/ci.yml:269-272`), so `cfg(windows)` tests run there.

---

## 3. Decisions

### 3.1 OD-17 (1): which embedding model, and the reranker

- Options: the short list task C1.2 writes into this section (three embedding models and two
  rerankers, each with licence checked on its own page on the day, file size, vector width,
  languages and the Mac time).
- Safe default built: **the small test model only, and no catalog entry.** The bundled catalog is
  signed by the owner (F3), so nothing is added to `catalog/models.json`. In a normal install the
  Library page says that no library model is offered yet; folders can be added and their files are
  listed, but nothing is read into passages.
- How builders and the owner try it anyway: in debug builds only, the variables
  `APP_DEV_LIBRARY_GGUF` and `APP_DEV_LIBRARY_RERANKER_GGUF` name a model file on disk (the test
  models from `scripts/fetch_test_embed.py` and `scripts/fetch_test_rerank.py`). Release builds
  never read them (section 4.4).
- The reranker model choice is treated as part of OD-17, with the same safe default.
- After the owner answers: task C1.11 adds the chosen entries; the owner signs the catalog.

<!-- C1.2 writes the short list here. -->

### 3.2 OD-17 (2): where the index lives

- Safe default built (also the kit's recommendation): inside `app.db` in the local data folder,
  with a line on the Library page that says so and a **Delete the index** button. The index is
  rebuilt from the files, so backups leave it out (C2 step 2, other area).

### 3.3 Choices made in these notes (not owner decisions)

- **Broad and private folders are refused**, not only warned about: a drive root, the Users or home
  parent, the home folder itself (`is_broad`), any folder that holds or sits inside the app's own
  folders or a key store (`forbidden_for_tools` with the overlap rule), and a folder that holds or
  sits inside one already in the same library. Reason: the library reads everything in the
  background and may hand passages to a cloud model.
- **Deleting is real inside the library**: library deletes run with SQLite's secure delete, the
  full-text index is cleaned and the WAL is checkpointed, so removed passages are gone from the
  library's own tables, its full-text index and the WAL. Two places are not reached, and the docs
  say so: a passage a chat already quoted stays in that chat until the chat is deleted, and A1.1's
  copy taken before the next schema upgrade holds what the database held then (section 4.2).
- **A source keeps its page**: the database step also adds `sources.page`.
- **Commands return codes, not sentences**: a refused folder comes back as a code and the window
  shows the words from `words.ts`.
- **A search can fall back to words**: when passages exist but meaning search cannot run (the model
  was removed, the engine fails, or the vectors are another model's), the full-text half still
  answers, and the result says so. Without any library model nothing is read, so there is nothing
  to search: passages are stored only with their vectors.
- **A scaffold first** (task C1.0): `src-tauri/src/library/` is created with every module file, so
  parallel lanes each own one file and never edit a shared module list.
- **Settings after B15**: C1.7 waits for B15.3 (screens area), as every other new Settings page of
  this release does (E6.4, C5.3a, CN1.10), and adds one row to B15's page list. No tighter rows:
  B15.1 decided the list scrolls (section 4.10).
- **Files kept online only are listed, not read** (beyond the kit): OneDrive and iCloud Drive
  placeholders would start a download, or hang offline, if read (section 4.5).
- **The Word worker answers with exit codes** (0 text, 2 unreadable, 3 locked), so a
  password-protected Word file shows its own reason (section 4.5).
- **Library logs are tested**: a log capture with marker strings, and no log line at all in the
  store's library code (section 6, T27).

### 3.4 A question for the owner (not an OD row)

- Should removing a folder, deleting a library or deleting the index also blank the passages that
  old chats quoted? This design keeps them: they are part of what that chat showed and answered
  with, and they go when the chat is deleted. Blanking `sources.excerpt` of library sources whose
  document is gone would be a design change (the chat's stored tool result would still hold the
  text, so it would only half do the job). Not built unless the owner asks.

---

## 4. How it works

### 4.1 The pieces and who builds them

| File | What | Task |
|---|---|---|
| `src-tauri/src/library/mod.rs` and its module files | the module list, created once | C1.0 |
| `scripts/fetch_test_embed.py`, `crates/runtime/tests/llama_embed.rs` | test model, engine contract | C1.1 |
| `crates/store/src/library.rs`, `schema.rs`, `sources.rs` | database step and store functions | C1.3 |
| `crates/runtime/src/llama/launch.rs`, `embed.rs` | engine role flags, embeddings client | C1.4 |
| `crates/models/src/embed.rs`, `src-tauri/src/library/models.rs` | catalog keys, installed models | C1.4b |
| `src-tauri/src/library/engine.rs` | the library engine | C1.4c |
| `src-tauri/src/library/read.rs` | folder rules, scan, readers | C1.5 |
| `crates/tools/src/docx.rs`, `crates/tools/tests/docx_worker.rs` | the Word worker and its real-process test | C1.5b |
| `src-tauri/src/library/index.rs` | passages, 8-bit vectors, merging | C1.5c |
| `src-tauri/src/library/queue.rs` | reading queue and rescans | C1.5d |
| `src-tauri/src/library/search.rs` | search | C1.5e |
| `src-tauri/src/library/server.rs`, `crates/policy/src/engine.rs` | the tools and their scope | C1.6 |
| `src-tauri/src/library/commands.rs` | wiring, status, event | C1.6b |
| `src-tauri/src/library/folders.rs` | folder and index commands | C1.6c |
| `src-tauri/src/library/libraries.rs` | making and deleting a project's library | C1.6e |
| `src-tauri/src/library/open.rs` | open, show, model download and remove | C1.6d |
| `src/components/settings/LibrarySettings.tsx`, its row in `sections.ts` | the Library page and its place in Settings | C1.7 |
| chips, Sources tab, Tools panel, approval card | the chat side | C1.7b |
| reranking | second engine and search step | C1.10 |
| `CHANGELOG.md`, `SECURITY.md`, `ARCHITECTURE.md`, `README.md`, `docs/SPEC.md`, `docs/MILESTONES.md`, `e2e/preview/README.md`, `scripts/docs_test.py` | docs (section 4.12) | C1.8 |

### 4.2 The database step and the store (C1.3)

One step, appended at the end of `MIGRATIONS` with the next free number at build time (other areas
add steps in this release too: B13.2, C3.2a, C3.9, E2.2 and others). Never edit a shipped step.
A1.1 first.

```sql
-- [library] Ask my folder (0.5.0 C1). Folders the person chose, the files found in them, and the
-- passages read from those files with their vectors. Everything here can be rebuilt from the files.
CREATE TABLE libraries (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
    model_id    TEXT,                       -- the model its vectors were made with
    dims        INTEGER CHECK (dims IS NULL OR dims BETWEEN 32 AND 4096),
    created_at  INTEGER NOT NULL
);
-- The library every chat uses unless its project has its own (C3.9): always id 1.
INSERT INTO libraries (id, name, created_at)
    VALUES (1, 'Your library', CAST(strftime('%s', 'now') AS INTEGER) * 1000);
CREATE TABLE library_folders (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    library_id  INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
    path        TEXT    NOT NULL,           -- canonical
    added_at    INTEGER NOT NULL,
    scanned_at  INTEGER,
    UNIQUE (library_id, path)
);
CREATE TABLE library_docs (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,  -- never reused: a stored source can't point at another file
    folder_id   INTEGER NOT NULL REFERENCES library_folders(id) ON DELETE CASCADE,
    rel_path    TEXT    NOT NULL,
    kind        TEXT    NOT NULL CHECK (kind IN ('pdf', 'docx', 'md', 'txt')),
    size_bytes  INTEGER NOT NULL CHECK (size_bytes >= 0),
    mtime_ms    INTEGER NOT NULL,
    state       TEXT    NOT NULL CHECK (state IN ('pending', 'ready', 'skipped', 'failed')),
    reason      TEXT    CHECK (reason IS NULL OR reason IN ('scanned', 'too_big', 'locked', 'unreadable', 'full', 'online_only')),
    tries       INTEGER NOT NULL DEFAULT 0 CHECK (tries >= 0),
    indexed_at  INTEGER,
    UNIQUE (folder_id, rel_path)
);
CREATE INDEX library_docs_pending ON library_docs(id) WHERE state = 'pending';
CREATE TABLE library_chunks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    doc_id      INTEGER NOT NULL REFERENCES library_docs(id) ON DELETE CASCADE,
    ordinal     INTEGER NOT NULL CHECK (ordinal >= 0),
    page        INTEGER CHECK (page IS NULL OR page >= 1),
    text        TEXT    NOT NULL,
    vector      BLOB    NOT NULL,           -- dims signed bytes, then the scale (f32, little-endian)
    UNIQUE (doc_id, ordinal)
);
CREATE VIRTUAL TABLE library_chunks_fts USING fts5(
    text, content = 'library_chunks', content_rowid = 'id',
    tokenize = 'unicode61 remove_diacritics 2'
);
-- insert, delete and update-of-text triggers, written like messages_fts's (schema.rs:70-81)
ALTER TABLE sources ADD COLUMN kind TEXT NOT NULL DEFAULT 'web' CHECK (kind IN ('web', 'library'));
ALTER TABLE sources ADD COLUMN chunk_id INTEGER;   -- no foreign key: a source keeps its text after a re-index or a delete
ALTER TABLE sources ADD COLUMN page INTEGER CHECK (page IS NULL OR page >= 1);
```

There is more than one library only because projects can have their own (C3.9 and C3.10, another
area). The Library page in Settings always shows library 1. The reading pause is one app setting
(`library.paused`), not a column: reading is one activity for the person.

Store functions (`crates/store/src/library.rs`, methods on `Store` as in `sources.rs`, exported
from `lib.rs`):
- libraries: `DEFAULT_LIBRARY_ID` (1), `create_library(name) -> id`, `list_libraries`,
  `delete_library(id)` (refuses library 1; deletes its passages first, then the library with its
  folders and documents), `set_library_model(library, model_id, dims)`;
- folders: `add_library_folder(library, path)`, `list_library_folders(library)`,
  `all_library_folders()` (the scan's roots), `remove_library_folder(folder)` (passages first, then
  the folder with its documents), `mark_folder_scanned(folder)`;
- documents: `upsert_doc(folder, rel_path, kind, size, mtime, online_only) -> (doc_id,
  needs_reading)` (a file seen online only is stored as skipped with reason `online_only` and
  never needs reading; otherwise a new document, a changed size or time, or a document stored as
  `online_only` means pending with tries back to 0), `mark_doc(doc, state, reason)`,
  `bump_tries(doc)`, `pending_docs(limit)` (every library, oldest first, each with its library),
  `delete_missing_docs(folder, under: &[dir], seen: &[rel_path])` (only below directories that were
  listed), `doc_location(doc) -> (folder path, rel_path, kind)`;
- passages: `replace_chunks(doc, chunks, size, mtime)` (one transaction: old passages out, new
  passages in, the document marked ready), `clear_library_passages(library)` (a model change),
  `chunk_vectors(library) -> Vec<(chunk_id, bytes)>`, `fts_hits(library, terms, limit)`,
  `chunk(id)` (text, page, ordinal, file and folder names), `neighbours(chunk, before, after,
  max_chars)`;
- the page: `library_counts(library)` (per folder: ready, skipped, failed, pending; and the passage
  total), `list_library_files(library, filter, offset, limit <= 200)`;
- `delete_index()` (every library: all passages out, folders kept, documents back to pending,
  `model_id` cleared) and `optimize_library_text_index()`.

`NewSource` and `Source` get `kind` (default web), `chunk_id` and `page`; `search_cmd.rs` sets the
web kind in its one constructor, and `SourceDto` gains `kind` and `page`.

Rules for deleting (privacy, section 6):
- Passages are deleted with their own statement before any cascade, so the full-text delete trigger
  runs for each one.
- Every function that deletes passages reads the current `PRAGMA secure_delete`, sets it on for its
  statements, and puts back the value it read (E2.4, another area, may turn it on for every
  connection; putting back what was read keeps that). Freed pages are then overwritten with zeros.
- `delete_index` empties the full-text index with its `delete-all` command. `remove_library_folder`
  and `delete_library` run the full-text `optimize` command, which rewrites the index without the
  deleted entries. After a rescan or a model change that deleted or replaced passages, the queue
  runs `optimize_library_text_index` once, when it has nothing left to read. Each of these then
  checkpoints the WAL (`TRUNCATE`).
- The file does not shrink (a known limit; E2.4's compaction, when merged, can run after
  **Delete the index** too).
- `crates/store/src/library.rs` writes no log line: its errors are returned, and the callers log
  counts and ids. Its test reads its own source, as `reverse_cmd.rs:1039` does, because store code
  runs on the database thread, where a test's log capture does not reach (section 2).

What deleting reaches, and what it does not:
- Reached: the library's own tables, the full-text index, the freed pages of `app.db` (zeroed by
  secure delete) and the WAL (checkpointed). The app has one connection on one thread, so the
  checkpoint is not held back by another reader of its own.
- Not reached: a passage a chat already quoted. It is that chat's record: `sources.excerpt`
  (`chunk_id` has no foreign key on purpose) and the tool result the chat keeps, in its messages and,
  if it was ever shortened, in `tool_outputs`. It goes when the chat is deleted (E2.4 makes that
  delete secure too).
- Not reached: A1.1's copy of `app.db` taken before each following schema upgrade
  (`app.db.before-<version>`, the newest two kept) holds whatever the library held at that upgrade.
- Both are written as limits in SECURITY.md and in the CHANGELOG's Known limits (C1.8). Blanking
  the excerpts of removed documents is the owner's question in section 3.4; nothing does it now.

Trying the step on real data (C1.3), never on the live folder
(`~/Library/Application Support/io.github.sugarhappy8.harnessui`, which the installed app uses):
- if the installed app is not running (check the process list; never close it), copy `app.db` with
  its `-wal` and `-shm` files into the scratchpad and upgrade the copy with the test build of the
  store, then check that the row counts of the old tables are unchanged, and delete the copy (it
  holds the owner's chats);
- if it is running, the copy could be torn, so build a database at `MIGRATIONS.len() - 1` holding
  chats, messages, a web source and a few hundred rows, upgrade that, write "not tried on real data"
  in the report, and leave the real-data run to the owner (section 9 step 5.1).

### 4.3 The library engine (C1.4, C1.4c)

`ServerRole` on `LaunchConfig` (`#[serde(default)]`): `Chat` (the default: no new flag, every
current launch unchanged), `Embed { pooling: Option<EmbedPooling> }` and `Rerank`.
`EmbedPooling` is `Mean`, `Cls` or `Last`. After the model arguments, `Embed` adds `--embedding`,
then `--pooling <word>` when set, then `--batch-size 2048 --ubatch-size 2048`; `Rerank` adds
`--reranking` and the same two batch flags. A struct literal that lists every field gets
`role: ServerRole::Chat`.

The embeddings client (`crates/runtime/src/llama/embed.rs`): `embed(server, texts)` posts
`{"input": [...]}` to `/v1/embeddings`, at most 16 inputs, and returns one vector per input, each
normalised to length 1 in Rust; `rerank(server, query, docs)` posts to the rerank path C1.1
records and returns `(index, score)` pairs. It uses the runtime's own loopback client (as `asr.rs`
does), never a new HTTP client. Limits: answer at most 8 MB, error text at most 64 KB, a timeout per
request (120 s, the processor case), a 401 as its own error, and an "input too large" answer as its
own error so the queue can shorten that input. An error carries the engine's answer, never the
request it sent (which holds passages or the query).

The library engine (`src-tauri/src/library/engine.rs`) is one type used twice (embedding, and
reranking in C1.10), built from the dictation engine:
- started through `runtime::start` on the loopback address, a free port, a fresh key each launch;
  health wait and load timeout as Voice's;
- placed by `voice::engine::place`: on the card when three times the file plus 512 MiB fits beside
  the chat model, otherwise on the processor with Voice's thread count;
- its own launch function: no audio part, the role's flags, context = the model's `maxTokens`
  (at most 8192), no thinking budget; any fixed argument C1.1 found refused in embedding mode is
  left out for the embed and rerank roles only;
- one request at a time; idle stop after 5 minutes; stops on quit, before an update, and on a chat
  model load or a Studio job when it is on the card (the dictation engine's hooks);
- one crash-registry slot per role: `children::track_library(role)` and `untrack_library(role)`,
  next to `track_dictate`, and the test at `children.rs:247-268` extended;
- both instances (embed, and rerank for C1.10) are managed as one state next to the dictation
  engine;
- never started with a verbose flag; its event channel is drained without logging, as the dictation
  engine does (`src-tauri/src/dictate/engine.rs:649-650`), and the engine's own lines appear only in
  a failure's details, the model's paths cut to file names (`last_lines`,
  `src-tauri/src/voice/engine.rs:1506`). C1.1's contract test checks that the engine at its
  default log level never prints the text it was given.

### 4.4 The library model (C1.4b)

- Catalog keys `embedding` and `reranker`, read raw (older apps ignore them) by
  `crates/models/src/embed.rs` into an entry with: id, order, name, repo, 40-character revision,
  file (path, size, SHA-256), licence (the existing licence block), and for embedding models
  `dims` (32-4096), `pooling` (`mean`, `cls`, `last` or absent), `queryPrefix`, `passagePrefix`
  (at most 200 characters each) and `maxTokens` (64-32768). An entry that breaks a rule is hidden
  with a reason, as `crates/models/src/dictate.rs` does.
- Installed models are the settings `library.model` and `library.reranker`. Each records what the
  engine needs (catalog id, name, file path, size and SHA-256, dims, pooling, prefixes, max tokens,
  licence id), so the library keeps working with the model its vectors were made with even if a
  newer catalog changes. A setting that cannot be read, or whose file is missing, outside the models
  folder or of another size, counts as no model; nothing crashes.
- The debug-only test model: when the app is a debug build and `APP_DEV_LIBRARY_GGUF` names an
  existing `.gguf` file, that file is the library model: id `dev:<file name>`, the file name as its
  name with `dev: true` (the page then shows "Test library model (development build)" from
  `words.ts`), no pooling flag, no prefixes, 512 max tokens, width learned from the first answer.
  Same for `APP_DEV_LIBRARY_RERANKER_GGUF`. The reading function takes the value and a debug flag,
  so release behaviour is testable; release builds never read the variables. Remove is refused for
  a dev model.
- Download and remove copy dictation's (`src-tauri/src/dictate/commands.rs:41`, `:66`): the
  free-space check first, the existing download manager, files counted in use by
  `hub::app_model_files` and `files_in_use` while installed or downloading; remove stops the
  engine first.

### 4.5 Reading files (C1.5, C1.5b)

Adding a folder (`read.rs` holds the rule; C1.6c calls it):
- refused with code `broad`: `is_broad` is true (C1.5 makes `is_broad` and `overlaps` in
  `permissions.rs` visible to the crate, unchanged);
- refused with code `own`: it holds or sits inside any folder of `forbidden_for_tools`;
- refused with code `overlap`: it holds or sits inside a folder already in the same library (a
  project's library may use a folder inside one of library 1's: its files are then read twice);
- the path is stored canonical (`dunce::canonicalize`).

The scan (breadth first, like the mention index):
- never follows a link or junction; every file is opened through `PathSandbox` with the library
  folders as roots and `forbidden_for_tools` as forbidden, so a file reached any other way is
  refused;
- skips names starting with `.`, `node_modules`, `target`, `$RECYCLE.BIN`,
  `System Volume Information`, and on Windows anything with the hidden or system attribute;
- lists files kept online only without opening them (beyond the kit): on Windows a file with the
  offline, recall-on-open or recall-on-data-access attribute (OneDrive and other cloud folders keep
  such placeholders, and often hold Documents), on macOS a file with the dataless flag in
  `st_flags` (iCloud Drive with Optimise Mac Storage). Reading one would start a download, and
  offline the read can hang; reading the attributes does neither. Such a file is reported with
  reason `online_only` and is read at the first scan that finds it on the computer (section 4.6).
  The check is one pure function of the attribute bits, tested on every system;
- at most 32 levels deep and 100,000 files per library (past that, the folder row says the library
  is full);
- kinds by extension, any case: `.pdf`, `.docx`, `.md` and `.markdown`, `.txt`;
- a PDF or Word file over 64 MB, or a text file over 16 MB, is listed as `too_big` without reading;
- a missing or unreadable folder root keeps every document of that folder (shown as "not found
  right now"); files are deleted from the index only below directories that were listed.

Readers:
- PDF: `tools::pdf::extract_text`, unchanged, with the 30 seconds attachments give it. A form feed
  starts the next page and passages get page numbers; with no form feed, no page. Fewer than 20
  letters per page on average means `scanned`. A worker timeout or failure means `unreadable`. The
  PDF worker has one failure code, so a password-protected PDF is `unreadable` too (a Known limit).
- Markdown and text: UTF-8, bad bytes replaced.
- Word (`crates/tools/src/docx.rs`, run in a worker started only through the spawn helper, flag
  `--internal-docx-worker` dispatched in `src-tauri/src/main.rs` next to the PDF one):
  - the file at most 64 MB, checked before the worker starts (`too_big`); opened with `zip`; only
    `word/document.xml` is ever read;
  - that entry is inflated through a counter that stops at 64 MB or at 100 times its compressed
    size, whatever the zip header claims (the zip-bomb rule);
  - an `EncryptedPackage` entry, or no `word/document.xml`, means locked;
  - `quick-xml` reads it as a stream: text from `w:t`, a line break at the end of each `w:p` and at
    `w:br` and `w:cr`, a tab at `w:tab`; a document type declaration, an entity beyond XML's five,
    broken XML or text that is not UTF-8 (Word writes UTF-8) means unreadable;
  - the text stops at 4 MB (the PDF limit); the worker caps its own memory at 1 GB
    (`limit_own_memory`), and the app stops it after 30 seconds, as attachments do for a PDF;
  - exit codes, written in `worker_main`'s doc comment as the PDF worker's are: **0**, the text on
    stdout; **2**, unreadable (every failure above that is not locked, the counter's limit and a
    document type declaration included); **3**, locked. `docx::extract_text` turns 0 into the
    text, 3 into `Locked`, a timeout into `Timeout` and any other ending (2, a crash, the memory
    cap) into `Unreadable`; a file over 64 MB is `TooLarge` before anything starts. `read.rs` maps
    them to `locked`, `unreadable` (for `Unreadable` and `Timeout`) and `too_big`;
  - a real-process test, `crates/tools/tests/docx_worker.rs`, registered in
    `crates/tools/Cargo.toml` as `[[test]]` with `harness = false` like `pdf_worker`, the test
    binary being the worker: a small real `.docx` gives its text, an encrypted package gives
    `Locked`, a zip whose header lies about the document's size ends as `Unreadable` well inside the
    time limit, and a document type declaration gives `Unreadable`. The app's unit-test binary is
    not a worker, so `read.rs` only maps results, with a fake;
  - `quick-xml` is already a direct dependency of `crates/browser`, at the same version: the Word
    worker now reads it too. `crates/tools/Cargo.toml` gets the line `crates/browser` has
    (`version = "0.42", default-features = false`), with the reason "reads the text inside Word
    files; the version crates/browser already uses". `cargo deny check` and
    `python3 scripts/notices.py` are run; neither is expected to change anything (quick-xml 0.42.0
    is at `THIRD-PARTY-NOTICES.md:2889`).

### 4.6 Passages, vectors and the queue (C1.5c, C1.5d)

Passages (`index.rs`):
- aim for about 1,200 characters; cut at the last paragraph end between 800 and 1,600, else at a
  sentence end, else at 1,600 (never inside a character); carry the last 200 characters into the
  next passage; a Markdown heading always starts a new passage with no carry; a passage's page is
  the page it starts on; empty passages are dropped;
- what is sent to the model: `passagePrefix + file name + "\n\n" + passage`; a query is
  `queryPrefix + query`.

Vectors (`index.rs`): normalised floats become signed bytes with one scale per vector
(scale = largest magnitude / 127), stored as the bytes then the scale. A vector set held in memory
answers "the 50 nearest" by cosine. `index.rs` also holds `Generations`: one change counter per
library, raised by everything that adds or deletes passages, so search knows when to reload
without the writers knowing about search; and the `Embedder` trait (the installed model's id and
width, and `embed(texts)`, which never waits), which the queue and search use and C1.6b implements
over the engine. The `Reader` trait (scan and read) is in `read.rs`.

The queue (`queue.rs`, one task for the app, for every library). Its handle `queue::Queue` is what
the commands use: `wake()`, `rescan_now()`, `rescan_if_older(age)` and `progress()`. It is built
with a progress callback; C1.6b creates it at start, manages it as Tauri state and turns the
callback into the event.

1. idle while paused (the setting `library.paused` persists), while no model is installed, or
   while the engine cannot start (state `needsModel`);
2. a library whose `model_id` is set and differs from the installed model's id has its passages
   cleared (`clear_library_passages`) and is read again; a library's `model_id` and width are
   stored with its first passages;
3. take the oldest pending document of any library; read it (a skip reason marks it skipped);
4. cut it into passages; embed them 16 at a time. Before each request, wait while `BusyCounter`
   says the model is in use (state `waitingForReply`) or while paused. If the engine says an input
   is too large, send its first half instead, at most three times, then leave that passage out. If
   the engine fails, add one to `tries`; at two tries the document is `failed` (it is tried again at
   the next "check for changes");
5. if its library would pass 100,000 passages, mark the document skipped as `full`;
6. `replace_chunks` writes the passages and marks the document ready in one transaction;
7. report progress (at most four events a second);
8. with nothing left to read, run the full-text `optimize` once if passages were deleted or
   replaced since the last time (section 4.2).

Rescans: at app start (30 seconds after the window opens), when the Library page asks for status
and the last check is older than one minute, before a search when the last check is older than 10
minutes (the search does not wait for it), every 30 minutes, and on **Check for changes now**. Only
files whose size or modified time changed are read again. A file the scan reports as online only
goes to `upsert_doc` with `online_only` set: it is stored as skipped with that reason and never read;
once a scan finds it on the computer, it is pending again whatever its size and time.

### 4.7 Search (C1.5e)

`search(library, query, max)`:
- the query is one line, 1-500 characters;
- a library's vectors are loaded from `chunk_vectors` on its first search, dropped after 10 minutes
  unused, and loaded again at the next search after its counter in `Generations` moved (at most
  once every 30 seconds while reading goes on, so a search may miss the newest passages);
- the query's vector comes from the engine **without** waiting for the busy counter (the reply that
  asked for the search holds it; waiting would never end);
- the 50 nearest by vector, and the 50 best by words: the query split into words, each quoted,
  joined with OR, at most 32 words (so no character in the query can act as full-text syntax);
- merged by reciprocal rank (k = 60), at most 2 passages per file, the best `max` (default 6, at most
  10);
- when meaning search cannot run (no model, the engine will not start, or the vectors were made by
  another model), the word half answers alone and the hits say so;
- a hit carries the chunk id, document id, ordinal, page, passage, file name and folder name;
- a store error from `fts_hits` is logged by its kind only, never its text (SQLite's full-text
  errors can quote the query).

### 4.8 Tools and approval (C1.6)

`LibraryServer` (`server.rs`), a built-in server named `library`, built over a small trait for the
search and passage lookups so it can be tested with a fake; C1.6b plugs in the real search and
registers it in `toolset.rs`. On every call the server asks one function which library the chat
uses (`library_for_chat`, which answers library 1 here); C3.9 (projects, another area) makes it
answer the project's library, so the server never keeps that answer between calls.

- `search_library { query: string (1-500), max_results?: 1-10 }`. The hits go through
  `record_sources` with kind library, address `library:<doc id>#<ordinal>`, title = file name,
  site = folder name, excerpt = passage, `chunk_id`, `page`. The result:
  ```
  Sources [3] [4] for: <the query, one line>
  [3] contract-2025.pdf (Work, page 4)
  <passage>
  [4] offer.docx (Work)
  <passage>
  <one line when only words were used>
  <search_cmd::CITE_HINT>
  ```
  Only hits that got a number are listed. With no hit: one line saying nothing matched, and no
  `Sources` line. With hits but a chat already holding the most sources it can: one line saying so.
  The result fits the chat's result cap by dropping the lowest-ranked hits first.
- `read_passage { n: 1-1000, direction?: "before" | "after" }`: more of the same file around library
  source `n` of this chat, from the index only, at most 8,000 characters, first line
  `[n] <file name>`. A web source's number is refused; a passage no longer in the index says to
  search again.
- `describe`: the call is refused before any card (`Described::Invalid`, a sentence for the model)
  when the arguments are out of range, when the chat's library has no passages, or when `n` is not a
  library source of this chat. Otherwise the action is: scope `Scope::Library` (new), risk Normal,
  read-only, not outbound, not network, no keep-asking, summary
  `Search your library for: <query, one line, at most 120 characters>` or
  `Read more around source [n]: <file name>`.
- `Scope::Library` (`crates/policy/src/engine.rs`) needs no change to `evaluate`: Ask first asks
  once and **Allow for this chat** covers both tools; Allow all runs it by mode (not network, so
  outside content earlier in the turn does not make it ask); Full access runs it.
- After a library result the turn holds outside content (runner.rs:2015), so a network action
  after it in Allow all asks (engine.rs:341-344).
- Catalog: two entries in group `library` with examples that pass the schemas (`{"query": "notice
  period in my contract"}`, `{"n": 2, "direction": "after"}`), and one `GROUPS` row: label
  "Library", strong phrases (my documents, my files, my notes, my folder, my library, my pdfs, my
  papers), weak words (document, notes, pdf, contract, report, paper, folder). The server is built
  over its trait, so the catalog's test host (`builtin_host`, `tool_catalog.rs:1734`) adds it with
  a fake index, right before `ToolFinderServer` (its place after `SearchServer` in
  `toolset.rs:75`). `every_registered_built_in_tool_has_an_entry_with_valid_examples` then checks
  both examples against the real input schemas; no hand-written `agreed_shapes` row is needed.
- `TOOL_NAMES`: `search_library` "Search your library", `read_passage` "Read more of a passage", kind
  `library`; `ToolKind` gains `library` (the comment's count of catalog groups goes to 15);
  `TOOL_ICONS.library` is lucide's `Library` icon.
- The group stays off for a new chat (not in `DEFAULT_ON_BUILTIN`); the default-on test lists it
  with the groups that stay off.

### 4.9 Commands and event (C1.6b, C1.6c, C1.6d, C1.6e)

All main-window only (`only_main_window`), each in every place: the handler, `commands.list`,
`capabilities/main.json`, `generate_handler!`, `src/lib/ipc.ts`, `src/lib/types.ts`, a case in
`src/lib/ipc.test.ts`, an answer in `e2e/preview/mock/ipc.ts`. There is no contract.json for this
area. Each command module (`commands.rs`, `folders.rs`, `open.rs`, `libraries.rs`) has its own
wiring test in the pattern of `reverse_cmd.rs:1039`: each of its commands calls `only_main_window`
first, is in `commands.list`, is granted in `main.json` and is in `generate_handler!`. C1.6b also
writes `src/lib/library.wire.test.ts`: the `library_` commands of `commands.list` and the `library_`
wrappers in `ipc.ts` are the same set (no count, so the tasks that add commands after it don't
edit it).

**Shared files, parallel lanes.** C1.4c, C1.6b, C1.6c, C1.6d, C1.6e, C1.7 and C1.7b run side by
side, and each edits some of the release's shared list files: `src-tauri/commands.list`,
`src-tauri/capabilities/main.json`, `src-tauri/src/lib.rs` (`generate_handler!`, managed state),
`src/lib/ipc.ts`, `src/lib/types.ts`, `src/lib/ipc.test.ts`, `e2e/preview/mock/ipc.ts`,
`src/lib/words.ts` and `e2e/preview/shoot.mjs` (C1.0, C1.6 and C1.8 touch some of them too).
Chaining them would push the item well past 24 hours, so they stay parallel under one rule:
- a task adds its own lines only, kept together where the file's order puts them; it never
  reorders, renames, re-wraps or reformats lines it did not add;
- the release lead merges these tasks one at a time, never two in one go, in the order of section
  10 when more than one is ready, and after each merge runs
  `cargo test -p app commands_list_matches_capabilities`, `cargo test -p app library::` (the
  modules' wiring tests), `npm run typecheck` and `npm test` (`src/lib/ipc.test.ts`, and
  `src/lib/library.wire.test.ts` once C1.6b is in). A lost line in `commands.list` or `main.json`
  then fails at that merge, not at the end.

| Command | Arguments | Answer | Task |
|---|---|---|---|
| `library_status` | `libraryId?` (library 1 when absent) | `LibraryStatus` | C1.6b |
| `library_rescan` | none (every library) | `LibraryStatus` of library 1 | C1.6b |
| `library_set_paused` | `paused` (all reading) | `LibraryStatus` of library 1 | C1.6b |
| `library_add_folder` | `libraryId?`; Rust opens the picker, as `approve_folder` does | `{ added: boolean, refused: "broad" \| "own" \| "overlap" \| null }`, or null when cancelled | C1.6c |
| `library_remove_folder` | `folderId` | nothing | C1.6c |
| `library_files` | `libraryId?`, `filter: "skipped" \| "failed"`, `offset`, `limit` (at most 200) | `LibraryFile[]` | C1.6c |
| `library_delete_index` | none (every library) | nothing | C1.6c |
| `library_create` | `name` (1-80 characters) | `{ id }` | C1.6e |
| `library_delete` | `libraryId` (never 1) | nothing | C1.6e |
| `library_open_file` | `chatId`, `n` | nothing | C1.6d |
| `library_show_in_folder` | `chatId`, `n` | nothing | C1.6d |
| `library_model_download` | `which: "embed" \| "rerank"` | the download group | C1.6d |
| `library_model_remove` | `which` | nothing | C1.6d |

`library_create` and `library_delete` are for projects (C3.10, another area: a project with its own
folders); the Library page does not use them. `library_delete` keeps its work in
`pub(crate) async fn delete_library(state, id)`, which C3.9 also calls when a project, or its own
library, goes. A library id that does not exist is refused. No
command takes a path from the window: folders come from the picker in Rust, files from the index.

Shapes (camelCase, as the app's other DTOs):
- `LibraryStatus { libraryId, model: LibraryModel, reranker: LibraryModel, folders: FolderRow[],
  state: "idle" | "reading" | "waitingForReply" | "paused" | "needsModel", done, total, passages,
  lastCheckedAt: number | null }` (folders and passages of that library; state and progress for all
  reading);
- `LibraryModel`: `{ state: "notOffered" }` | `{ state: "offered", name, size }` |
  `{ state: "downloading", pct }` | `{ state: "ready", name, size, dev }`;
- `FolderRow { id, name, path, ready, skipped, failed, missing }`;
- `LibraryFile { docId, folderName, relPath, kind, state: "skipped" | "failed", reason }`.

The event `library-changed` carries `{ state, done, total }` only, to the main window. The folder
and library commands (C1.6c, C1.6e) raise `Generations` and wake `queue::Queue`; the queue's
progress callback, wired by C1.6b, sends the event. Each command is a thin Tauri wrapper over a
function that takes the store, the queue and the folder lists, so it is tested without a window.

`library_open_file` and `library_show_in_folder` take a chat and a source number, never a path: the
path comes from the index (`doc_location`) and must still be a file inside a current library
folder, through `PathSandbox`, with one of the four kinds; then the opener plugin opens it
(`open_path`) or reveals it (`reveal_item_in_dir`, as `studio_show_in_folder` does). These are
buttons for the person; no tool can call them.

The wiring (C1.6b) creates at start: the engine as the embedder, the reader with the app's own
executable for the workers, `Generations`, the queue (managed as state) with its rescan timer, and
the search; it implements the server's trait over the search and registers the server.

### 4.10 Screens and words (C1.7, C1.7b)

The Library page, at 1200x800:

```
 Library
 Choose folders of your own documents. The model can then find the passages that
 answer your question by what they mean.
 Your files are read on this computer. A chat that uses a cloud model sends it the
 passages it finds.
 Reads PDFs with text, Word files (.docx), Markdown and plain text.

 [Add a folder…]
  Work    ~/Documents/Work                 812 files ready          [Remove]
  Notes   ~/Notes                           95 files ready          [Remove]
 Reading your files: 120 of 900                                      [Pause]
 14 files skipped · Show which
 907 files ready · checked 2 minutes ago                [Check for changes now]

 The index lives in the app's database on this computer and holds passages from
 your files. Deleting it never changes your files.               [Delete the index]
```

States: no model offered (one line, folders still addable); model offered (the get button with its
size); downloading (percentage); reading; waiting for a reply; paused (Resume); up to date; a folder
not found right now. **Show which** opens a list of the skipped and failed files with their reasons,
200 at a time. **Remove** and **Delete the index** each ask first. A refused folder shows its
sentence under the button. The reranker line shows only when a reranker is offered, downloading or
installed.

At 720x480 (after B15.3 the dialog nearly fills the window and a drop-down picks the page, so the
page has about 340 px of height and the dialog's whole width) the page scrolls inside its pane;
each folder row stacks into two lines (name and count, then the path cut in the middle with the
whole path as its tooltip, Remove at the right); every button stays at least 28 px tall; the
progress line wraps before its Pause button. At the largest text size (E1) the same rules hold.

The folder list (rows with **Add a folder…** and **Remove**, for a given `libraryId`) is its own
component, exported from `LibrarySettings.tsx`, so the projects dialog (C3.10, another area) can
reuse it without editing the file.

Where the page goes in Settings: right after Search. C1.7 waits for B15.3 (screens area), like the
other pages added in this release (E6.4, C5.3a, CN1.10). The screens design asks this of every new
page and names C1.7 among them (`docs/dev/0.5.0/added/screens.md`, its list "Other areas"):
- one row in `SETTINGS_SECTIONS` (`src/components/settings/sections.ts`, made by B15.1): value
  `library`, label `LIBRARY_WORDS.navName`, group `agent` right after Search, keywords documents,
  files, folder, pdf, word, notes, index, library; `SettingsSection` gains `library`;
- the page's content entry in `src/components/SettingsDialog.tsx`, where B15 leaves the page switch;
- B15's count tests (`sections.test.ts`, `SettingsDialog.test.tsx`) go up by one from their value
  when C1.7 starts, and a case checks that `matchSections('pdf')` finds Library;
- Library joins `e2e/scripted_agent.py`'s settings check and `p_settings`, and `SETTINGS_PAGES` in
  `e2e/m8_offline.py` (`:61-79`), in the dialog's order (Linux-only scripts: changed, not run here).
- No tighter rows: B15.1 decided the list scrolls, and the 17-row fit check is B15.1's to replace;
- if B16.2 (screens area: the `SettingsPage` wrapper and its test that every page starts with its
  title and one sentence) has merged when C1.7 starts, the page is wrapped in `SettingsPage` and
  gets the lead `SETTINGS_PLAIN_WORDS.leads.library`, "Let the model find passages in folders of
  your own documents." (one sentence, under 90 characters); if not, B16.2 wraps it with every other
  page. The kit names only B15 for C1.7, so B16.2 is not a dependency.

The chat side (C1.7b):
- chips under a `search_library` card: `[3] contract-2025.pdf · p. 4   Work` with a file icon
  (lucide `FileText`); a `read_passage` card shows its one chip; both registered in
  `src/components/toolcards.tsx` like `web_search` and `read_source`;
- the Sources tab shows a library source with its file name, folder, page, the passage, and
  **Open file** and **Show in folder**; no address and no **Open in browser**;
- the Tools panel row "Library" with a one-line note, and, when the chat's model is in the cloud
  (`cloudHost` set), the cloud line under it, because in Allow all and Full access there is no card
  to carry it;
- the approval card: when the request's server is `library` and the chat has a cloud host, the
  cloud line (ChatView passes the chat's `cloudHost` to the card).

Words (`src/lib/words.ts`, blocks commented `[0.5.0 C1]`). The page's words are
`LIBRARY_WORDS` (C1.7); the chat side's are `LIBRARY_SOURCE_WORDS` (C1.7b), so the two lanes
don't edit one block:

| Key | Words |
|---|---|
| navName | Library |
| intro | Choose folders of your own documents. The model can then find the passages that answer your question by what they mean. |
| lead (`SETTINGS_PLAIN_WORDS.leads.library`, only if B16.2 is in) | Let the model find passages in folders of your own documents. |
| privacy | Your files are read on this computer. A chat that uses a cloud model sends it the passages it finds. |
| kinds | Reads PDFs with text, Word files (.docx), Markdown and plain text. |
| where | The index lives in the app's database on this computer and holds passages from your files. Deleting it never changes your files. |
| addFolder | Add a folder… |
| remove / removeAsk(name) | Remove / Stop using {name} in the library? Its passages leave the index; the files stay where they are. |
| ready(n) | 1 file ready / {n} files ready |
| folderMissing | Not found right now. Its passages are kept until it is back. |
| noOffer | Searching by meaning needs a library model, and none is offered yet. |
| needsModel / getModel(size) / gettingModel(pct) | Searching by meaning needs the library model. / Get the library model ({size}) / Getting the library model… {pct}% |
| devModel | Test library model (development build) |
| reading(done, total) | Reading your files: {done} of {total} |
| waitingForReply / paused / pause / resume | Paused while a reply is being written / Paused / Pause / Resume |
| upToDate(n, when) / rescan | {n} files ready · checked {when} / Check for changes now |
| skipped(n) / showWhich | 1 file skipped / {n} files skipped / Show which |
| reason.scanned / too_big / locked / unreadable / full / online_only / failed | No text found: it may be a scan / Too large to read / Protected by a password / Could not be read / The library is full (100,000 passages) / Kept online only. It is read once it is downloaded to this computer. / The library model could not read it; it is tried again at the next check |
| deleteIndex / deleteIndexAsk | Delete the index / Delete the whole index? Your folders stay listed and are read again. Your files are not touched. |
| refused.broad / own / overlap | Choose a folder inside your home folder, not a whole drive or the home folder itself. / That folder holds the app's own files or saved keys. Choose another one. / That folder overlaps one already in the library. |
| rerankOffer(size) / rerankReady | Rank the passages found with a second small model ({size}) / Passages found are ranked by the second model. |
| (chat side) openFile / showInFolder / page(n) | Open file / Show in folder / p. {n} |
| (chat side) found(n) | No passage in your library matches / Found 1 passage / Found {n} passages |
| (chat side) cloudLine | This chat uses a cloud model, so the passages found are sent to it. |
| (chat side) toolsNote | Finds passages in the folders you chose in Settings → Library. |

The texts the model reads (the `Sources` line, the hit lines, the words-only line, the refusals)
are Rust constants next to the server, as web search's are.

Preview: answers for every `library_` command in `e2e/preview/mock/ipc.ts` (two folders, 14 skipped
files, reading 120 of 900); a chat in `e2e/preview/mock/chats.ts` with a `search_library` card,
three library chips and their sources. Screens, one per size as Talk's, ids ending in the size:
`c1-library-reading`, `c1-library-idle`, `c1-library-nomodel` (C1.7), `c1-chips` and `c1-source`
(C1.7b), at 1200x800, 1024x768 and 720x480, light and dark, `--strict`; the `c1-` prefix goes into
`NOT_STUDIO`.

### 4.11 Reranking (C1.10)

- A test reranker model through `scripts/fetch_test_rerank.py` (pinned like C1.1's, licence checked
  on its page) and the contract test `reranking_sorts_the_right_passage_first` in `llama_embed.rs`
  reading `TEST_RERANK_GGUF`.
- With a reranker installed (catalog key `reranker` or the debug variable), `search` takes the 30
  best merged passages, asks the second engine (role `Rerank`, started only while a search runs,
  idle stop after 5 minutes) and keeps the best `max`. With none, nothing changes. A reranker
  failure falls back to the merged order.
- The Settings line and its download come from C1.7 and C1.6d; C1.10 does the engine instance in
  the wiring and the step in `search.rs`.

### 4.12 Docs (C1.8)

Other areas edit the same docs in this release, so C1.8 follows the add-only rule of section 4.9:
its own lines only, nothing of others' reordered or re-worded.

- `CHANGELOG.md`, under the `## 0.5.0 (unreleased)` heading that is already there
  (`CHANGELOG.md:5`; `docs/dev/0.5.0/plan.md:22-23`): a `### Added` heading above `### Changed` if
  no task has added it yet, with one entry for the item (bold first sentence, the 0.4.1 style), and
  these bullets under `### Known limits`, each starting with a bold sentence:
  - scanned PDFs are skipped (no text to read);
  - a password-protected PDF shows "Could not be read" (the PDF reader has one failure code); a
    password-protected Word file shows its own reason;
  - changes are noticed within 30 minutes, when the Library page opens, before a search when the
    last check is older than 10 minutes, and on **Check for changes now**;
  - at most 100,000 passages per library;
  - files kept online only (OneDrive, iCloud Drive) are listed and read once they are on the
    computer;
  - passages a chat quoted stay in that chat until it is deleted, and the copy taken before the
    next schema upgrade holds what the database held then;
  - reranking works only with a reranker installed, and none is offered yet;
  - "not measured on the PC; Mac numbers are in the notes, section 13" for the speed and the 16 GB
    card memory table; the junction, hidden-file and online-only rules are tested in the Windows CI
    job, not on the owner's PC.
  C1.9 makes no CHANGELOG edit.
- `SECURITY.md`: what the library reads and refuses, where the index lives, the cloud line, the Word
  worker's limits, and what deleting reaches. Four sentences are pinned by `scripts/docs_test.py`:
  - "The library refuses a whole drive, the folder that holds the users' home folders, the home
    folder itself, and any folder that holds or sits inside the app's own folders or a key store."
  - "Word files are read in a separate process that opens at most 64 MB, stops inflating at 64 MB or
    100 times the compressed size, refuses document type declarations, keeps at most 4 MB of text,
    uses at most 1 GB of memory and is stopped after 30 seconds."
  - "Passages from your library leave this computer only when the chat that asked uses a cloud
    model; the Tools panel and the approval card say so."
  - "Removing a folder, deleting a library or deleting the index removes those passages from the
    library's tables, its full-text index and the write-ahead log, with freed space overwritten;
    passages a chat already quoted stay in that chat until it is deleted, and the copy taken before
    the next schema upgrade keeps what the database held then."
- `ARCHITECTURE.md`:
  - a new section 7 subsection at the next free 7.x number at build time, "The library engine
    (0.5.0)", beside the dictation engine (7.12): loopback, free port, per-launch key, placement,
    idle stop, crash-registry slots, and one line on reranking (a second instance with the `Rerank`
    role, started only while a search runs and only when a reranker is installed; none is offered);
  - 8.6: the Word worker, its limits and its exit codes;
  - 9.3: a row in the built-in servers table: `library`, "Library", `search_library` and
    `read_passage`, off in a new chat;
  - 12: the library tables, the full-text index, `sources.kind`, `chunk_id` and `page`, secure
    delete with the WAL checkpoint, and backups leaving the index out;
  - 13.3: `Scope::Library`; 13.4: library folders as sandbox roots for the scan and for **Open
    file** and **Show in folder**, and the refused folders; 13.5: passages are outside content.
    No 13.6 row: nothing new uses the network.
- `README.md`: one line naming *Settings → Library* in the feature list.
- `docs/SPEC.md`: Library after Search in the Settings list if B15.4 has written one; otherwise one
  italic note at the end of the first feature, in the style of `docs/SPEC.md:7`:
  "*(Added in 0.5.0: Settings → Library lets the model search folders of your own documents; see
  [docs/dev/0.5.0/added/ask-my-folder.md](dev/0.5.0/added/ask-my-folder.md).)*".
- `docs/MILESTONES.md`: a "0.5.0 Ask my folder" manual-test block in the file's shape, with section
  9 step 5 as its steps.
- `e2e/preview/README.md`: the `c1-` screens and what each shows.

---

## 5. How the app rules hold

- **Works offline**: reading, embedding, searching and reranking all run on this computer. Only a
  model download contacts the internet, through the existing model download path, and under OD-17's
  safe default nothing is offered to download.
- **No account**: none.
- **No telemetry**: nothing is sent anywhere; logs hold counts and ids, never passages, queries,
  file names, paths or keys, and a log-capture test checks it (T27).
- **Data stays on the computer**: the index is in `app.db` in the local data folder. Passages leave
  the computer only when the person's own chat uses a cloud model; the Tools panel says so always,
  and the approval card says so when it asks.
- **Secrets in the keychain**: no new secret. The engine's per-launch key stays in memory, is never
  logged (`LaunchConfig`'s Debug hides it) and never reaches the window.
- **Recordings thrown away unless kept**: nothing is recorded. Asking by voice goes through Talk,
  which is unchanged.

---

## 6. Threats and failures

| # | Threat or failure | Answer | Test or reason |
|---|---|---|---|
| T1 | Someone on the same network reaches the library engine | It listens on 127.0.0.1 only, on a free port, with a fresh key per launch; no listener is added anywhere | `a_wrong_key_is_refused` (contract); the existing `args_are_exact` and `every_choice_keeps_the_fixed_arguments` (`launch.rs:688`, `:924`) keep `--host 127.0.0.1`; `embed_role_adds_embedding_pooling_and_batches` checks the same fixed arguments for the new roles |
| T2 | Another program on this computer uses the engine | It needs the per-launch key, which is only in the app's memory | Debug redaction is tested today (`launch.rs`); `the_status_never_carries_the_engine_key` (C1.6b) |
| T3 | A link or junction in a library folder leads elsewhere | Links are never followed; every open goes through `PathSandbox` | `a_link_leaving_the_folder_is_not_read` (symlink; junction under `cfg(windows)`, run by the Windows CI job) |
| T4 | A broad or private folder is added (drive, home, app data, key store) | Refused with a code | `a_drive_root_and_the_apps_folders_are_refused`, `the_home_folder_itself_is_refused`, `a_folder_inside_or_around_a_library_folder_is_refused` |
| T5 | Open file opens something outside the library | The path comes from the index, is checked again, must be one of the four kinds; no tool can call it | `library_open_file_refuses_a_path_no_longer_in_a_library_folder`, `open_file_refuses_another_kind_of_file` |
| T6 | A Word zip bomb or a lying zip header | Inflate through a counter: 64 MB and 100 times the compressed size; the worker ends with code 2 (unreadable) | `refuses_a_zip_bomb`, `a_header_that_lies_about_its_size_is_stopped_by_the_counter` (`docx.rs`); the real worker process ends a lying header as `Unreadable` well inside the time limit (`crates/tools/tests/docx_worker.rs`) |
| T7 | Hostile XML (entities, huge text, deep nesting) | Streaming reader, no DTD, no entity beyond XML's five, 4 MB text cap, 1 GB memory cap, 30 seconds, separate process | `a_document_type_declaration_is_unreadable`, `text_past_the_cap_is_cut`, `ignores_every_entry_but_the_document` (`docx.rs`); a document type declaration gives `Unreadable` through the real worker (`docx_worker.rs`) |
| T8 | A hostile PDF | The existing PDF worker with its caps and 30 seconds; a timeout or any failure means unreadable (a password-protected PDF too: a Known limit) | `a_worker_failure_marks_the_file_unreadable` (fake extractor); the worker itself is tested today (`crates/tools/tests/pdf_worker.rs`) |
| T9 | A passage tells the model to do something | Passages are outside content: inside the tool-output markers, and the turn is marked; a network action after it asks in Allow all | `library_result_marks_the_turn_untrusted` (scripted turn loop) |
| T10 | A query or file name forges a `Sources` line | The query is made one line; chips read only the first line, which the app writes | `the_query_is_one_line_in_the_result`, `search_result_first_line_is_the_sources_line` |
| T11 | A query carries full-text syntax | Words are quoted and joined with OR; at most 32 | `fts_query_with_quotes_and_operators_is_safe` |
| T12 | Passages go to a cloud model unnoticed | Cloud line on the card and in the Tools panel | `ApprovalCard` and `ToolsPanel` cases (C1.7b) |
| T13 | Deleted passages stay readable inside `app.db` | Secure delete for library deletes, full-text cleanup, WAL checkpoint: gone from the library's tables, its full-text index and the WAL. Not reached, and written as limits (SECURITY.md, Known limits): a passage a chat already quoted (its sources row and stored tool result) until the chat is deleted, and A1.1's copy before the next schema upgrade | `deleted_passages_do_not_linger_in_the_file` (remove a folder, delete a library, delete the index, and a rescan that drops a file followed by the idle optimize; the marker word is held only by library rows, no chat quotes it); the limits are by design, and C1.8's docs test pins the SECURITY.md sentence |
| T14 | A crash during the database step | Each step runs in its own transaction with a foreign-key check (existing); A1.1's copy before | `library_step_keeps_every_row_of_the_previous_version` (upgrades a database holding data) |
| T15 | A crash in the middle of a document | Passages and the ready mark are written in one transaction; the document stays pending and is read again | `replace_chunks_marks_the_doc_ready_in_the_same_transaction` |
| T16 | A crash leaves the engine running | Its crash-registry slot; reaped at the next start | the extended `children.rs` slot test |
| T17 | The engine fails on a file again and again | Two tries, then failed; tried again at the next check | `an_engine_failure_marks_the_file_failed_after_two_tries` |
| T18 | An input longer than the model takes | Halved up to three times, then left out | `an_overlong_passage_is_embedded_by_its_first_part` |
| T19 | Searching during a reply waits for itself | The query vector never waits for the busy counter | `a_search_during_a_reply_does_not_wait_for_the_busy_counter` |
| T20 | A new model mixes vectors of two models | A model change deletes the index and reads again; search refuses vectors of another model | `a_different_model_rebuilds_the_index`, `vectors_of_another_model_are_not_used` |
| T21 | An unplugged drive or an unreadable subfolder empties the index | Its documents are kept until it is back | `a_missing_folder_keeps_its_passages`, `an_unreadable_subfolder_keeps_its_passages` |
| T22 | An old app opens the new database | The existing too-new refusal (A1.2's box); A1.1's copy lets the person go back | by design: no change to `to_latest`; covered by A1's tests |
| T23 | An old app reads a catalog with the new keys | Unknown keys are ignored | `a_catalog_without_the_keys_offers_nothing` and `an_entry_with_unknown_fields_still_reads` (C1.4b); older apps are fixed code |
| T24 | A broken installed-model setting | Means no model, never a crash | `an_unreadable_installed_setting_means_no_model` |
| T25 | The debug test model in a release build | The variable is read only when the debug flag is set | `the_dev_model_is_ignored_in_release` |
| T26 | Too much memory or time | 100,000 passages and files, 10-minute vector cache, 16 per request, size caps, timeouts, `library_files` at most 200 | `past_the_limit_files_are_skipped_as_full`, `the_scan_stops_at_the_file_limit`, `a_search_of_100k_passages_takes_under_a_second` (ignored; by hand) |
| T27 | Logs leak private text | Logs carry counts and ids only; the store's library code logs nothing; a full-text error is logged by kind; the engine runs without verbose flags and its own lines reach only a failure's details | `library_logs_hold_no_passage_query_file_name_path_or_key` (C1.6b: a TRACE log capture as in `share/tests.rs:1610`, with marker strings through a scan, an embed, a search and an engine failure); `the_library_store_writes_no_log_line` (C1.3: store code runs on the database thread, out of a capture's reach); `the_engine_never_prints_the_input_text` (C1.1 contract); the reviewers still read every `tracing` call in `src-tauri/src/library/` |
| T28 | A source points at a different file after a delete | Document ids are never reused (`AUTOINCREMENT`); a re-read passage is found by its chunk id or reported gone | `read_passage_after_a_reindex_says_search_again`, `doc_ids_are_never_reused` |
| T29 | A project's library is deleted while chats use it, or library 1 is deleted | `library_delete` refuses library 1; a chat whose library is gone falls back to library 1 (C3.9's `ON DELETE SET NULL`) | `the_default_library_cannot_be_deleted`, `deleting_a_library_removes_its_folders_and_passages` |
| T30 | One chat searches another library than its own | The server asks which library the chat uses on every call and keeps nothing between calls | `the_library_is_asked_for_on_every_call` (a fake that answers two libraries in turn) |
| T31 | A file kept online only (OneDrive, iCloud Drive) is read, which downloads it or hangs while offline | Its attributes are read without opening it; it is listed as `online_only` and read once it is on the computer | `online_only_attributes_are_recognised` (pure, every system), `online_only_files_are_listed_not_read_on_windows` (`cfg(windows)`: a file created with the offline attribute through std's `OpenOptionsExt::attributes`; Windows CI job), `an_online_only_doc_is_read_once_it_is_local` (C1.3), `an_online_only_file_is_stored_as_skipped_and_never_read` (C1.5d); the macOS dataless flag cannot be set by a test: section 9 step 5.10 |
| T32 | The Word worker's ending is misread (a crash taken for text, a locked file shown as unreadable) | Exit codes 0, 2 and 3; only 0 gives text; anything else is unreadable | `docx_worker.rs`: a real small `.docx` gives its text, an encrypted package gives `Locked`; `word_results_become_reasons` (`read.rs`, fake extractor) |
| T33 | Parallel lanes lose a line in a shared list file (a command not granted, not registered, or not wrapped) | Add-only edits; merged one at a time; each command module tests its own wiring | `commands_list_matches_capabilities`, the four modules' wiring tests and `library.wire.test.ts`, run by the release lead after each merge (section 4.9) |

---

## 7. Tests

Unit and contract tests, by task and file (each task writes its tests first and sees them fail):
- C1.0:
  - `src-tauri/src/library/mod.rs`: every_file_in_the_folder_is_a_declared_module.
- C1.1:
  - `crates/runtime/tests/llama_embed.rs`: embeddings_have_the_models_width;
    similar_texts_are_nearer; a_wrong_key_is_refused; an_overlong_input_is_refused_with_a_message;
    the_engine_never_prints_the_input_text (a marker string embedded, then the server's own lines
    searched for it); prints_the_time_for_16_passages_on_card_and_processor.
  - `scripts/fetch_test_embed_test.py`: the pin has a 40-character revision, a size and a SHA-256; a
    wrong SHA-256 is refused.
- C1.3:
  - `crates/store/src/schema.rs`: library_step_keeps_every_row_of_the_previous_version (found by
    position; user_version == MIGRATIONS.len()); the_default_library_exists_after_the_step.
  - `crates/store/src/library.rs`: replace_chunks_swaps_old_passages_in_one_transaction;
    replace_chunks_marks_the_doc_ready_in_the_same_transaction;
    removing_a_folder_removes_its_docs_chunks_and_fts_rows;
    fts_finds_a_word_with_and_without_accents; fts_query_with_quotes_and_operators_is_safe;
    fts_hits_stay_inside_one_library; delete_missing_docs_keeps_the_seen_ones_and_unlisted_dirs;
    delete_index_keeps_folders_and_marks_docs_pending; deleted_passages_do_not_linger_in_the_file
    (file-backed store; a marker word; after remove folder, delete library, delete index and
    optimize, then a checkpoint, neither app.db nor app.db-wal holds it);
    secure_delete_is_put_back_as_it_was; doc_ids_are_never_reused;
    the_default_library_cannot_be_deleted; deleting_a_library_removes_its_folders_and_passages;
    an_online_only_doc_is_read_once_it_is_local; the_library_store_writes_no_log_line (reads
    `library.rs` up to its `#[cfg(test)]` and finds no `tracing::`, `log::`, `println!` or
    `eprintln!`).
  - `crates/store/src/sources.rs`: a_library_source_keeps_its_kind_chunk_and_page.
- C1.4:
  - `crates/runtime/src/llama/launch.rs`: chat_role_adds_no_flag;
    embed_role_adds_embedding_pooling_and_batches; rerank_role_adds_reranking.
  - `crates/runtime/src/llama/embed.rs`: vectors_come_back_normalised;
    a_too_large_answer_is_its_own_error; an_answer_over_the_limit_is_refused;
    a_401_is_its_own_error; at_most_16_inputs_per_request.
- C1.4b:
  - `crates/models/src/embed.rs`: a_catalog_without_the_keys_offers_nothing;
    an_entry_with_unknown_fields_still_reads; a_broken_entry_is_hidden_with_its_reason.
  - `src-tauri/src/library/models.rs`: an_unreadable_installed_setting_means_no_model;
    a_missing_or_resized_file_means_no_model; the_dev_model_is_ignored_in_release;
    the_dev_model_is_used_in_a_debug_build; installed_library_files_count_as_in_use.
- C1.4c:
  - `src-tauri/src/library/engine.rs`: starts_on_the_card_only_when_it_fits;
    stops_after_five_idle_minutes; gives_way_to_a_chat_model_load_on_the_card;
    one_request_at_a_time; a_crash_during_a_request_is_retried_once.
  - `src-tauri/src/children.rs`: the slot test covers track_library and untrack_library.
- C1.5:
  - `src-tauri/src/library/read.rs`: skips_hidden_and_build_folders;
    a_link_leaving_the_folder_is_not_read; a_drive_root_and_the_apps_folders_are_refused;
    the_home_folder_itself_is_refused; a_folder_inside_or_around_a_library_folder_is_refused;
    a_pdf_with_no_text_is_skipped_as_scanned; form_feeds_give_page_numbers;
    big_files_are_listed_as_too_big_unread; the_scan_stops_at_the_file_limit;
    a_worker_failure_marks_the_file_unreadable; an_unreadable_subfolder_is_reported_not_emptied;
    online_only_attributes_are_recognised; hidden_files_are_skipped_on_windows (cfg(windows));
    online_only_files_are_listed_not_read_on_windows (cfg(windows)).
- C1.5b:
  - `crates/tools/src/docx.rs`: reads_paragraphs_breaks_and_tabs; refuses_a_zip_bomb;
    a_header_that_lies_about_its_size_is_stopped_by_the_counter; refuses_an_encrypted_package;
    ignores_every_entry_but_the_document; a_document_type_declaration_is_unreadable;
    text_past_the_cap_is_cut; a_file_over_64_mb_is_not_opened; text_that_is_not_utf8_is_unreadable.
  - `crates/tools/tests/docx_worker.rs` (`harness = false`; the test binary is the worker): a real
    small `.docx` gives its text; an encrypted package gives `Locked`; a zip whose header lies about
    the document's size ends as `Unreadable` well inside the time limit (not `Timeout`); a document
    type declaration gives `Unreadable`.
  - `src-tauri/src/library/read.rs`: word_results_become_reasons (a fake extractor: `Locked`,
    `Unreadable`, `Timeout` and `TooLarge` become their reasons).
- C1.5c:
  - `src-tauri/src/library/index.rs`: passages_are_cut_at_paragraphs_with_overlap;
    a_markdown_heading_starts_a_new_passage; a_passage_keeps_the_page_it_starts_on;
    no_cut_inside_a_character; vectors_round_trip_through_eight_bits;
    nearest_returns_the_best_50_by_cosine; merging_keeps_two_per_file_and_the_best_first;
    generations_move_per_library.
- C1.5d:
  - `src-tauri/src/library/queue.rs`: the_queue_waits_while_a_reply_is_written;
    the_queue_waits_while_paused; pause_is_kept_in_the_setting;
    past_the_limit_files_are_skipped_as_full; an_overlong_passage_is_embedded_by_its_first_part;
    an_engine_failure_marks_the_file_failed_after_two_tries; a_different_model_rebuilds_the_index;
    a_rescan_reads_only_changed_files; a_missing_folder_keeps_its_passages;
    an_unreadable_subfolder_keeps_its_passages; every_library_is_read;
    the_text_index_is_optimized_once_when_idle; progress_is_reported_at_most_four_times_a_second;
    an_online_only_file_is_stored_as_skipped_and_never_read.
- C1.5e:
  - `src-tauri/src/library/search.rs`: search_merges_vector_and_word_hits_and_keeps_two_per_file;
    a_search_during_a_reply_does_not_wait_for_the_busy_counter;
    without_the_model_words_still_answer; vectors_of_another_model_are_not_used;
    the_vector_cache_reloads_after_a_change; the_cache_is_dropped_after_ten_idle_minutes;
    a_query_is_made_one_line_and_cut_at_500_characters; a_full_text_error_is_logged_without_its_text;
    a_search_of_100k_passages_takes_under_a_second (#[ignore], run by hand).
- C1.6:
  - `crates/policy/src/engine.rs`: library_asks_once_then_the_grant_covers_it;
    library_runs_by_mode_in_allow_all; library_is_not_outbound_or_network.
  - `src-tauri/src/library/server.rs`: search_result_first_line_is_the_sources_line;
    library_sources_share_the_chats_numbering_with_web_sources; the_query_is_one_line_in_the_result;
    read_passage_refuses_a_web_source_number; read_passage_after_a_reindex_says_search_again;
    an_empty_library_is_refused_before_a_card; results_fit_the_chats_result_cap;
    a_chat_with_full_sources_gets_a_plain_answer; the_library_is_asked_for_on_every_call.
  - `crates/agent/tests/turn_loop.rs`: library_result_marks_the_turn_untrusted.
  - `src-tauri/src/tool_catalog.rs`: `builtin_host` adds `LibraryServer` over a fake index, so
    every_registered_built_in_tool_has_an_entry_with_valid_examples checks the two entries'
    examples against the real schemas; the group's row is checked as the others are.
  - `src-tauri/src/mcp_cmd.rs`: the default-on test lists library among the groups that stay off.
- C1.6b:
  - `src-tauri/src/library/commands.rs`: the_library_commands_are_for_the_main_window_only (in the
    pattern of `reverse_cmd.rs:1039`: `only_main_window` first, in `commands.list`, granted in
    `main.json`, in `generate_handler!`); status_reports_counts_and_state;
    the_status_never_carries_the_engine_key; pause_survives_a_restart;
    a_search_asks_for_a_rescan_when_the_last_check_is_old;
    library_logs_hold_no_passage_query_file_name_path_or_key (a TRACE capture as in
    `share/tests.rs:1610`; a scan, an embed, a search and an engine failure with marker strings in
    the file names, folder path, passages, query and engine key; the reader's scan and read are also
    called on the test's own thread, because a capture set for one thread does not see the blocking
    pool).
  - `src/lib/library.wire.test.ts`: the library_ commands of commands.list and ipc.ts are the same
    set.
  - `src/lib/ipc.test.ts`: libraryStatus, libraryRescan, librarySetPaused.
- C1.6c:
  - `src-tauri/src/library/folders.rs`: the_folder_commands_are_wired_for_the_main_window_only;
    adding_a_refused_folder_answers_its_code;
    a_folder_may_be_in_two_libraries; a_library_that_does_not_exist_is_refused;
    removing_a_folder_never_touches_its_files; files_are_listed_200_at_a_time;
    deleting_the_index_starts_reading_again.
  - `src/lib/ipc.test.ts`: libraryAddFolder, libraryRemoveFolder, libraryFiles, libraryDeleteIndex.
- C1.6d:
  - `src-tauri/src/library/open.rs`: the_open_and_model_commands_are_wired_for_the_main_window_only;
    library_open_file_refuses_a_path_no_longer_in_a_library_folder;
    open_file_refuses_another_kind_of_file; open_file_refuses_a_web_source;
    a_link_put_in_place_of_the_file_is_refused; download_is_refused_when_nothing_is_offered;
    remove_stops_the_engine_first; a_dev_model_cannot_be_removed.
  - `src/lib/ipc.test.ts`: libraryOpenFile, libraryShowInFolder, libraryModelDownload,
    libraryModelRemove.
- C1.6e:
  - `src-tauri/src/library/libraries.rs`: the_library_making_commands_are_wired_for_the_main_window_only;
    a_new_library_starts_empty_and_is_listed;
    a_name_past_80_characters_is_refused; library_delete_refuses_library_1;
    deleting_a_library_stops_its_reading_and_drops_its_cache;
    a_library_that_does_not_exist_is_refused.
  - `src/lib/ipc.test.ts`: libraryCreate, libraryDelete.
- C1.7:
  - `src/components/settings/LibrarySettings.test.tsx`: shows the folders with their counts; says no
    model is offered; offers the library model with its size; shows the progress and pauses; lists
    skipped files with their reasons; asks before deleting the index; shows a refused folder's
    sentence; shows the reranker line only when offered; shows an online-only file's reason; the
    exported folder list works for another `libraryId`.
  - `src/components/settings/sections.test.ts` (B15.1's): the page count goes up by one; Library is
    in the agent group right after Search; `matchSections('pdf')` finds Library.
  - `src/components/SettingsDialog.test.tsx`: Library comes right after Search; its count goes up by
    one.
- C1.7b:
  - `src/components/sources/SearchHits.test.tsx`: shows library chips with a file icon and the page.
  - `src/components/workbench/SourcesTab.test.tsx`: shows Open file and Show in folder for a library
    source, and no address.
  - `src/components/ApprovalCard.test.tsx`: adds the cloud line to a library card in a cloud chat;
    no cloud line on this computer.
  - `src/components/ToolsPanel.test.tsx`: names the Library group and adds the cloud line for a
    cloud chat.
- C1.8:
  - `scripts/docs_test.py`: the four SECURITY.md sentences of section 4.12: the refused folders,
    the Word worker's limits, the cloud sentence, and what deleting reaches.
- C1.10:
  - `crates/runtime/tests/llama_embed.rs`: reranking_sorts_the_right_passage_first.
  - `src-tauri/src/library/search.rs`: a_reranker_reorders_the_best_30;
    without_a_reranker_nothing_changes; a_reranker_failure_keeps_the_merged_order.
  - `scripts/fetch_test_rerank_test.py`: the pin is complete; a wrong SHA-256 is refused.
- C1.11:
  - `crates/models/src/embed.rs`: the_bundled_catalog_offers_the_chosen_models.

End to end: `e2e/scripted_agent.py` and `e2e/m8_offline.py` see one Settings page more, Library
right after Search (C1.7). They are Linux-only and not run in CI; the release lead runs them where
they can run.

Preview screens: section 4.10 (C1.7 and C1.7b), looked at one by one.

---

## 8. What this Mac cannot check

- Anything in the real app window: the dev app would share the installed app's live data folder, so
  real-window checks are the owner's (section 9).
- The Windows PC: Vulkan placement and timing, the 16 GB card memory table, the 100,000-passage time
  on the PC, the junction and hidden-attribute tests (they run in the Windows CI job instead).
- The real library model: under OD-17 only the test models exist.
- macOS privacy prompts for Documents or Desktop in a real install.
- Talk with a real microphone ("ask my notes by voice").
- Files kept online only: the macOS dataless flag needs a real iCloud Drive with Optimise Mac
  Storage, which a test cannot set and a builder must not touch; the Windows offline attribute is
  tested in the Windows CI job (section 9 step 5.10).
- The upgrade of the installed app's real data while that app is running: C1.3 then upgrades a
  database it built and says so, and the owner's first start of the new build is the real-data run
  (section 9 step 5.1).
- `e2e/scripted_agent.py` and `e2e/m8_offline.py` run on Linux only: C1.7 changes them, nobody runs
  them here.

---

## 9. Owner-only steps

1. Answer OD-17: which embedding model and which reranker (from C1.2's short list), and confirm the
   index stays in `app.db`. Until then a normal install lists the chosen folders but cannot search
   them.
2. After C1.11 adds the entries, sign the catalog (F3).
3. Windows PC, contract test (PowerShell, repo root, after `python scripts\fetch_llama.py windows`):
   1. `python scripts\fetch_test_embed.py .cache\models\embed` prints one line
      `TEST_EMBED_GGUF=<path>`.
   2. `$env:TEST_EMBED_GGUF = "<that path>"`, and `$env:LLAMA_SERVER_BIN` as BUILD-ENV 2.3 says.
   3. `cargo test -p runtime --test llama_embed -- --nocapture`: every test passes; copy the two
      printed times into section 13.
4. Windows PC, speed: `cargo test -p app -- --ignored a_search_of_100k_passages_takes_under_a_second`;
   write the time in section 13.
5. Windows PC and Mac, real app. The new build upgrades the database of the installed app (C1.3's
   step), so first quit the installed app and copy its data folder (BUILD-ENV 2.4); afterwards keep
   the new build, or put the copy back before you open the older installed app again. Until OD-17 is
   answered and the catalog entry is signed, use a debug build started with `APP_DEV_LIBRARY_GGUF`
   set to the test model's path; after that, the 0.5.0 installer and **Get the library model**.
   1. First start of the new build: your chats, their messages and the web sources under earlier
      answers are all there (C1.3's step upgraded the database; A1.1's copy
      `app.db.before-<version>` sits next to it). If anything is missing, quit and put your copy
      back before anything else.
   2. Settings → Library → **Add a folder…** with 50-200 of your own PDFs and Word files, one scanned
      PDF and one password-protected Word file among them. Watch the progress line; send a chat
      message while it reads and check it says it is paused while a reply is written.
   3. **Show which**: each skipped file has its reason (the scan, "Protected by a password").
   4. In a chat with Library on, ask something only one file answers. Check the card, the chips, the
      `[n]` in the answer, **Open file** and **Show in folder** (Finder on the Mac).
   5. Edit one file, press **Check for changes now**, ask again: the new text is found.
   6. **Delete the index**: passages go, folders stay, reading starts again; your files are
      unchanged. The chat from step 4 still shows its quoted passages (a written limit).
   7. Memory: load your usual chat model, start Talk once, then run a library search. PC: Task
      Manager → Performance → GPU, dedicated memory before and after each step. Mac: Activity
      Monitor → Memory used and the pressure colour. Write them in section 13.
   8. Talk: say "what does my contract say about the notice period?". Talk waits for the card and
      does not take a spoken yes.
   9. Mac: if macOS asks for access to Documents or Desktop the first time, note it.
   10. Optional, if you use OneDrive (PC) or iCloud Drive with Optimise Mac Storage (Mac): add a
       folder that holds a file kept online only. It is listed as kept online only and nothing is
       downloaded; after you download it (Always keep on this device, or Download Now), **Check for
       changes now** reads it.

---

## 10. Steps, estimates and the time rule

The kit's sub-tasks, split where a part is its own reviewable change or can run in parallel. Kit
mapping: C1.4 → C1.4, C1.4b, C1.4c; C1.5 → C1.5, C1.5b (the Word worker, T4), C1.5c, C1.5d, C1.5e;
C1.6 → C1.6 plus the commands the kit left unassigned (C1.6b, C1.6c, C1.6d); C1.7 → C1.7, C1.7b.
C1.0, C1.6e (for projects) and C1.11 are new.

Rows are in build order (the `order` field, 1000-1022). When two tasks that edit the shared list
files are ready together, the release lead merges them one at a time in this order (section 4.9).

| Id | Tier, agent | Effort | Hours | Depends on | What |
|---|---|---|---|---|---|
| C1.0 | T1 small-task | S | 1 | - | The `library` module folder with every module file |
| C1.1 | T2 builder | S | 1.5 | - | Test embedding model and the engine contract test |
| C1.3 | T4 critical-builder | M | 4.5 | A1.1 (other) | Database step and store functions |
| C1.4b | T3 heavy-builder | M | 3 | C1.0 | Catalog keys and installed library models |
| C1.5 | T3 heavy-builder, T4 read | M | 3 | C1.0 | Folder rules, scan (online-only files too) and readers |
| C1.5c | T3 heavy-builder | M | 3 | C1.0 | Passages, 8-bit vectors, merging |
| C1.2 | T3 designer (DESIGN ONLY) | S | 2.5 | C1.1 | OD-17 short list and the measurement tables |
| C1.4 | T3 heavy-builder | M | 3 | C1.1 | Engine role flags and the embeddings client |
| C1.6 | T4 critical-builder | M | 4.5 | C1.0, C1.3 | Tool server and `Scope::Library` |
| C1.5e | T3 heavy-builder | M | 3 | C1.0, C1.3, C1.5c | Search |
| C1.5d | T3 heavy-builder | L | 5 | C1.0, C1.3, C1.5, C1.5c | The reading queue and rescans |
| C1.4c | T3 heavy-builder | M | 3 | C1.0, C1.4, C1.4b | The library engine |
| C1.5b | T4 critical-builder | M | 4.5 | C1.5 | The Word worker, its exit codes and its real-process test |
| C1.6d | T4 critical-builder | M | 4.5 | C1.0, C1.3, C1.4b, C1.4c | Open, show, model download and remove |
| C1.6c | T4 critical-builder | M | 4.5 | C1.0, C1.3, C1.5, C1.5d | Folder and index commands |
| C1.6e | T4 critical-builder | S | 3 | C1.0, C1.3, C1.5d | `library_create` and `library_delete` for projects |
| C1.6b | T4 critical-builder | M | 4.5 | C1.3, C1.4b, C1.4c, C1.5d, C1.5e, C1.6 | Wiring, status, pause, event, registration, the log test |
| C1.7b | T2 builder | M | 2.5 | C1.3, C1.6, C1.6d | Chips, Sources tab, Tools panel, approval card |
| C1.7 | T2 builder | M | 2.5 | C1.6b, C1.6c, C1.6d, B15.3 (other) | The Library page and its row in B15's Settings list |
| C1.10 | T3 heavy-builder | M | 3 | C1.4, C1.4c, C1.5e, C1.6b | Reranking |
| C1.8 | T1 small-task | S | 1 | C1.5b, C1.6e, C1.7, C1.7b, C1.10 | Docs |
| C1.9 | T2 builder | S | 1.5 | C1.2, C1.8 | Whole-item review and the Mac measurements |
| C1.11 | T2 builder | S | 1.5 | C1.2, C1.4b | Catalog entries after OD-17 (not built now) |

Longest chain inside the item: C1.3 (4.5) → C1.5d (5) → C1.6b (4.5) → C1.10 (3) → C1.8 (1) →
C1.9 (1.5) = **19.5 hours**. The next one is C1.3 → C1.5d → C1.6c → C1.7 → C1.8 → C1.9 = 19 hours.
A1.1 and B15.3 are outside the item and do not count.

Item time: 19.5 × 1.2 = **23.4 hours**, under 24. 23 tasks, 70 helper-hours in all (68.5 built
now). **Decision: build C1 in 0.5.0.** All tasks are built now except C1.11, which waits on the
owner's OD-17 answer. The margin is small: if C1.5d or C1.6b grows past its estimate, the release
lead sees it on the chain, and nothing in this plan is cut to stay under the line. The tasks that
share list files are not chained to each other (that would add about 9 hours to the chain); the
add-only rule and one-at-a-time merges of section 4.9 take the place of a chain. C1.5 writes
folder-safety code (the refusals and the scan), so a T4 reviewer reads it (T4 read) without the
task moving to T4.

---

## 11. Where the kit is wrong about today's code, and changes from the kit

- The kit adds the scope "to the audit row's scope name": the audit table has no scope column
  (`crates/store/src/schema.rs:350-368`); the row already records server and tool.
- The kit adds the scope "to the grant serialisation": grants are in memory only
  (`src-tauri/src/turns.rs:220-245`); `Scope` already derives Serialize, so the new variant needs
  nothing more.
- The kit's scripted test expects `web_search` after a library result to ask with
  `StillAsksInAllowAll`. Web search is neither outbound nor network
  (`src-tauri/src/search_cmd.rs:858-882`), so it runs by mode; the rule that asks is for network
  actions (`crates/policy/src/engine.rs:341-344`, `UntrustedContentThenOutbound`). The test uses a
  network action.
- The kit says the library engine reuses Voice's launch rules (`voice/engine.rs:1478-1503`): that
  function needs an audio part, so the library engine has its own launch function.
- The kit lists eleven commands but no sub-task builds their Rust side (C1.7 only adds the
  wrappers): C1.6b, C1.6c and C1.6d do. C1.6e adds `library_create` and `library_delete`, because
  the projects plan (C3.10) makes a project's own library through C1's commands.
- The kit names only `ENTRIES` for the catalog; the label and the tool finder also need a `GROUPS`
  row (`src-tauri/src/tool_catalog.rs:230`, `:1445-1455`).
- `TOOL_NAMES` is at `src/lib/words.ts:2056`, not `:2041`.
- B15's "test that expects 17 values" does not exist yet; today the 17 rows are pinned by
  `SettingsDialog.test.tsx:79-95`, `e2e/scripted_agent.py:485` and `e2e/m8_offline.py:61-79`, and an
  18th row of 32 px does not fit the dialog at 1200x800. B15.1 makes the list and its tests and
  decides that the list scrolls; C1.7 waits for B15.3 and adds one row
  (the screens design's list "Other areas" asks the same of every page added in this release).
- The kit says the workspace has no XML reader (`build-kit/sections/C1-big-features.md:82`):
  `quick-xml` 0.42 is already a direct dependency of `crates/browser`
  (`crates/browser/Cargo.toml:49`), with its own line and no workspace entry. The kit's step 2 adds
  it to the workspace `Cargo.toml` too; instead the Word worker uses the same line in
  `crates/tools/Cargo.toml` and `crates/browser` is left alone. One version, so no new crate enters
  the lock file or the notices.
- The kit puts a Library line in SPEC.md's Settings section, which does not exist
  (`docs/SPEC.md:49-92` is a feature list). C1.8 adds Library to the Settings list if B15.4 has
  written one, and otherwise one italic note after the first feature, in the style of
  `docs/SPEC.md:7`.
- The kit's encrypted Word file is "locked", but a worker with one failure code cannot say so (the
  PDF worker exits 2 for everything, `crates/tools/src/pdf.rs:78-100`): the Word worker exits 3 for
  locked.
- `ChatContext` has no cloud flag (`crates/mcp-host/src/builtin.rs:111-135`): the cloud line comes
  from the window, which knows the chat's `cloudHost`.
- Adding `role` to `LaunchConfig` touches every struct literal that lists all fields: 15 files hold
  `LaunchConfig {` today (`launch.rs`, `server.rs`, `server/supervisor.rs`, five files in
  `crates/runtime/tests/`, `crates/agent/tests/llama_memory.rs`, `load_settings.rs` and its
  `fine_tests.rs`, `mentions.rs`, `runtime_manager.rs`, `voice/clips_tests.rs`, `voice/engine.rs`).
- `docs/dev/0.5.0/plan.md:21` says 0.5.0 has no schema step; folding C1 into 0.5.0 needs that line
  lifted by the main session (A1.1 first).
- Changes from the kit, with reasons: `sources.page` added (a source keeps its page after a
  re-index); `library_docs.tries` added (two tries, then failed); commands answer codes and nothing
  instead of a full status (words stay in `words.ts`; one place builds the status); the home folder
  and folders overlapping the app's folders are refused; library deletes are secure; the step creates
  library 1 so every chat has a library to fall back to; the pause is one setting for all reading;
  files kept online only are listed and not read (a new reason, `online_only`); the store's library
  code logs nothing and a log-capture test checks the rest; CHANGELOG under 0.5.0 and this page
  instead of `docs/dev/0.6.0/library-design.md`.

---

## 12. Cross-area links and risks

- A1.1 (in the shared list) before C1.3. A1.1's copy before each following upgrade
  (`app.db.before-<version>`, the newest two kept) holds the library as it was at that upgrade:
  written as a limit in SECURITY.md and the Known limits (C1.8).
- Other schema steps in this release (B13.2, C3.2a, C3.9, E2.2 and others): the step number is
  taken at build time; whoever merges second moves to the end. Tests use `MIGRATIONS.len()`.
- E2.4 (network-safety) turns secure delete on for every connection and compacts after a chat
  delete; C1.3 puts back what it read, so the two agree, and E2.4's compaction can also run after
  "Delete the index".
- E6.1-E6.3 (network-safety): the embeddings client uses the runtime's loopback client; if E6.2 moves
  loopback clients into `crates/net`, `embed.rs` uses that one. C1 adds no ARCHITECTURE.md 13.6 row
  and no `Reason`.
- B15 (screens): C1.7 waits for B15.3 and adds its row to `SETTINGS_SECTIONS`, as E6.4, C5.3a and
  CN1.10 do (the screens design, B15.1's page list and its list "Other areas"). `sections.ts`, `SettingsDialog.tsx`
  and B15's count tests are edited by all four: each adds its own row and raises the counts by one,
  and whoever merges second keeps the other rows and adds one to the count it finds (the add-only
  rule of section 4.9; no chain across areas). B15.4's SPEC.md Settings list gets Library if C1.8
  runs after it (section 11).
- C2.2 also edits `SettingsDialog.tsx` (Export all chats).
- C2.1 (export): a library source's address is not a link; the export shows its title (the file
  name) and site (the folder name), never a path.
- C2 step 2 (backup-undo): backups leave `library_chunks` and `library_docs` out; after a restore the
  documents are read again.
- C3.9 (projects-prompts) waits for C1.3, C1.6, C1.6b and C1.6e. It replaces the body of
  `library_for_chat` in `server.rs` with its store reading, refers to library 1 as
  `store::DEFAULT_LIBRARY_ID`, and takes `delete_library(state, id)` out of C1.6e's
  `library_delete` (in `libraries.rs`) so that deleting a project, or giving up its own library,
  deletes that library's passages too (secure, as section 4.2 says).
- C3.10 waits for C1.7: it makes a project's library with `library_create` (C1.6e) and shows its
  folders with the folder-list component C1.7 exports from `LibrarySettings.tsx`, never editing
  that file.
- D1.1 (in the shared list) and D1.4b (engine) also add `LaunchConfig` fields: the same struct
  literals change; expect merge conflicts, no ordering needed. D1.0's test checks that every flag
  `build_args` emits is in the recorded `--help`; b12774 lists the new ones.
- D2 (engine update, if it runs): `llama_embed.rs` is part of the contract tests a bump must pass.
- C6 also adds a built-in server in `toolset.rs` and `tool_catalog.rs`.
- F3: C1.11's catalog entries are signed by the owner.

Risks:
- The item time is 23.4 hours against a 24-hour line.
- The embedding flags are proven on the Mac build only until the owner runs the PC check.
- A model whose passages often pass its token limit loses the end of those passages (the halving
  rule); the short list should prefer models with at least 512 tokens.
- The word half of search uses a word tokenizer, so languages written without spaces match poorly
  by words; meaning search still works for them if the model knows the language.

---

## 13. Measurements (filled by C1.2, which copies C1.1's numbers, by C1.9 and by the owner)

| What | Mac M5 16 GB (Metal) | Mac (processor) | PC 16 GB card (Vulkan) | PC (processor) |
|---|---|---|---|---|
| Vector width of the test model | | | | |
| 16 passages of 1,200 characters | | | | |
| Over-long input: the engine's answer | | | | |
| Search of 100,000 passages | | | | |
| First search (vectors loaded) | | | | |

| Loaded together | Mac memory used, pressure | PC dedicated GPU memory |
|---|---|---|
| Chat model alone | | |
| + speech model | | |
| + voice model | | |
| + library model (test model) | | |
| + library model (owner's choice, after OD-17) | | |
| What the app does when it does not fit | | |
