# Added to 0.5.0: engine speed

Faster replies with a model's own speed-up file, engine updates on purpose, long chats that
reopen and stream without stalls, the graphics card freed when the chat is idle, Studio's model
kept loaded between pictures, the fastest engine measured, live words in Talk, voice speed, and
the Studio models that still cannot run.

- Task: PLAN-engine | T4 | critical-builder | opus | mode: DESIGN ONLY
- Written: 2026-12-10, on `claude/0.5.0-plan` at `18d896e` (the same commit as `claude/0.5.0`).
  Every "today" line below cites that commit, except where a line names `claude/0.5.0` at
  `3df1512`: the review round, the same day, read the release branch after A11 and F3.3 landed.
- Items: D1 step 2 (D1.3-D1.6), D2, D3 (D3.1-D3.5; D3.1 also closes E10.3), D4, D5.2-D5.3, D6,
  D7, D8, D9, and F8's measurement preparation for D1, D2 and D8. The owner wants the whole kit
  shipped as one release, so everything planned here is part of 0.5.0. The kit filed these under
  other releases; this plan replaces their lines in
  [design.md, Not in 0.5.0](../design.md#not-in-050). D1 step 1 and D5.1 are already in 0.5.0
  ([design.md, D1 step 1](../design.md#d1-step-1-faster-replies-with-n-gram-speculation-optional),
  [design.md, D5.1](../design.md#d51-one-line-about-vulkan-and-rocm)).
- Tasks: `.cache/added/engine.json` (55 entries, orders 1000-1054; 28 are built now).
- Kit text: `build-kit/sections/D-engine-speed.md`; `build-kit/sections/F-owner.md` (F8 and the
  decision rows OD-13a, OD-13b, OD-33, OD-35, OD-36, OD-37, OD-43, OD-44).
- No task in this plan adds a schema step. Everything new that is stored is a field with
  `#[serde(default)]` on JSON the app already keeps, a settings row, or a file the app makes.

## 1. Summary and shared rules

### 1.1 What is planned

| Item | Tasks | Longest chain inside the item | Item time (chain x 1.2) | Gate | Built now |
|---|---|---|---|---|---|
| D1 step 2: Faster replies with the speed-up file | 6 | D1.3 (or D1.4a) 3 h, D1.4b 5 h, D1.4c 3 h, D1.5 2.5 h = 13.5 h | 16.2 h | safe default (OD-35 off; OD-33 no engine update) | 6 of 6 |
| D2: update both engines | 4 | D2.1 2.5 h, D2.2 5 h, D2.3 5 h, D2.4 1 h = 13.5 h | 16.2 h | D2.1 safe default; D2.2-D2.4 owner yes (OD-33) | 1 of 4 |
| D3: reopen long chats fast, free the card when idle | 6 | D3.1 3 h, D3.3 2.5 h, D3.4 7 h, D3.5 2.5 h = 15 h | 18.0 h | D3.1 none; D3.2 safe default (OD-13a, OD-44); D3.3-D3.5 ask before starting (OD-13b) | 3 of 6 |
| D4: keep Studio's model loaded | 8 | D4.1 3 h, D4.2 2.5 h, D4.3a 4.5 h, D4.4 5 h, D4.5 2.5 h = 17.5 h | 21.0 h | owner yes (OD-33); OD-43 safe default Off | 0 of 8 |
| D5.2-D5.3: which engine is fastest | 4 | D5.2a 2.5 h, D5.3a 3 h, D5.3b 2.5 h = 8 h | 9.6 h | none | 4 of 4 |
| D6: long chats stop reloading | 3 | D6.1 2.5 h, D6.2 5 h, D6.3 2.5 h = 10 h | 12.0 h | none | 3 of 3 |
| D7: live words in Talk | 3 | D7.1 2.5 h, D7.2 5 h, D7.3 2.5 h = 10 h | 12.0 h | none (D7.2-D7.3 end at once if the spike says drop) | 3 of 3 |
| D8: voice speed, one Voice folder per install | 7 | D8.3a 5 h, D8.2b 2.5 h, D8.2c 2.5 h = 10 h | 12.0 h | D8.3 safe default (OD-36); D8.2a and D8.2c wait for the owner's numbers | 5 of 7 |
| D9: Studio models that still cannot run | 12 | D9.1a 2.5 h, D9.4-D9.9 6 x 2.5 h, D9.3 1 h = 18.5 h (D9.1b and D9.1c run beside it) | 22.2 h | D9.2 safe default (OD-37); the rest owner yes (OD-33) | 2 of 12 |
| F8: measurement preparation for D1, D2, D8 | 2 | F8.4 1 h, F8.5 1.5 h = 2.5 h | 3.0 h | F8.4 none; F8.5 owner yes (OD-35) and his numbers | 1 of 2 |

No item is over 24 hours, so nothing is skipped for time. The closest are D9 (22.2 h, 1.5 chain
hours to spare, section 10.6) and D4 (21.0 h, 2.5 chain hours, section 5.8). The tasks that wait
are planned in full. Built-now tasks add up to 78 helper hours; the waiting ones to 75 (153 in all).

### 1.2 What the owner's answers unlock

- **OD-33, the engine update** (safe default: no update, nothing is bumped before he says go).
  D2.1 writes the plan he reads. His go unlocks D2.2-D2.4, then all of D4 (the pinned
  `sd-server` has no key, section 5.2), the D9 table (D9.1a-D9.1c), the per-family tasks
  D9.4-D9.9 and D9.3; D9.8 and D9.9 also need his runs of the sheet D9.1c writes. D1 step 2 does
  not wait: the pinned llama.cpp already has what it needs (section 2.2).
- **OD-13b, saved working memory on disk**: D3.3-D3.5. Asked once idle unload (D3.2) has been
  built and the owner has tried it.
- **OD-35, Faster replies on by default**: F8.5, after his D1.6 numbers. Until then it stays off
  and the speed-up file is downloaded only when a person switches it on.
- **Measurements, not decisions**: D1.6 (MTP on both computers), D2.5 (only if D2 is built),
  D8.1's voice numbers (they unlock D8.2a and decide whether D8.2c is built), M-F (Talk's wait).
- OD-13a, OD-44, OD-36, OD-37 and OD-43 have safe defaults that are built as they stand; he can
  change any of them with his answer. See section 14 and
  [design.md, Owner decisions](../design.md#owner-decisions).

### 1.3 Rules for every task here

- One branch per lane, cut from `claude/0.5.0`; the main session merges. Commits start with the
  task id. Only D4.7 touches `.github/workflows/`: its own branch from `main` and its own draft PR.
- Never run the dev app against `~/Library/Application Support/io.github.sugarhappy8.harnessui`
  (the installed app's live data) and never use `~/harnessUI` (the owner's models) as a test path.
  Test models live in `.cache/models`.
- No schema step. If a builder finds one is needed after all, stop: schema steps are T4 and go at
  the end of `MIGRATIONS` with the next free number at build time.
- New Tauri commands go in every place: the handler with `crate::commands::only_main_window`,
  `src-tauri/commands.list`, `src-tauri/capabilities/main.json` (`allow-<name-with-dashes>`),
  `generate_handler!` in `src-tauri/src/lib.rs`, `src/lib/ipc.ts` (or the area's api.ts),
  `src/lib/types.ts`, a case in `src/lib/ipc.test.ts`, a case in `e2e/preview/mock/ipc.ts`, and
  the area's `contract.json` where one exists (Voice: `src/components/voice/contract.json`).
  Dictation has its own `src/lib/dictate/api.ts` with a wire test and no contract file.
- Words people read go in `src/lib/words.ts`, in a block commented with `0.5.0` and the task id.
  Never "Ctrl+". The words below are this plan's own; a builder may tighten them, never copy kit
  text.
- Child programs only through the spawn helper (`bash scripts/check-spawn.sh`); file access through
  the shared path checks.
- Visible changes get screenshots from before and after the change, at the three sizes (1200x800,
  1024x768, 720x480) in light and in dark, taken with `--strict`; each one is looked at and none is
  committed.
- Any new request goes through the app's network door (`crates/net`, a reason on every request,
  from the network-safety plan's E6.1, E6.2a, E6.2b) if it has landed when the task starts;
  otherwise through the client that code already uses, so the network-safety move picks it up.
- Never skip, delete or loosen a test.

### 1.4 Pieces several items share

- **`src-tauri/src/idle.rs`** (new, D3.2a): `IdleTimer { minutes, last_use_ms }` with `touch()`
  and `due(now_ms)`, and a `Clock` trait with a fake for tests, modelled on the voice engine's
  `deps.clock` (`stop_if_idle`, `src-tauri/src/voice/engine.rs:1339-1354`). D4.4 reuses it for
  Studio. Voice's own timer is not moved.
- **The chat engine's help fixture** `crates/runtime/tests/fixtures/llama_server_help.txt`,
  `LLAMA_FLAGS` and `llama::launch::tests::every_flag_is_in_the_help_text` come from 0.5.0 D1.0;
  the `Speculation` enum (`None`, `Ngram`, `Mtp { file: Option<PathBuf> }`) from D1.1;
  `crates/runtime/tests/spec_speed.rs` and `docs/dev/0.5.0/d1-faster-replies.md` from D1.2. None is
  on the branch yet; D1.3, D2.2 and D3.4 depend on them.
- **Busy work**: `BusyCounter` (`src-tauri/src/state.rs:56`) with `BusyKind` `ChatTurn`,
  `ModelCheck` and `OtherApp` (:44-51); holds are taken through `runtime_manager.rs:497` and
  `gpu_lease.rs:681`. `before_change` (`runtime_manager.rs:456`) makes a model change wait for a
  running load or a waiting Studio job.
- **Settings rows the webview must never write** (`modelSpeed:*`, `voiceInstallId`) stay off the
  set-setting allow-list (`src-tauri/src/models_cmd.rs:654`). That list is also the only set of
  settings a restore takes from a backup (the backup-undo plan's C2.5c keeps every other key as on
  this computer), so a restore never carries them either.
- **The measurements sheet** `docs/dev/0.5.0/measurements.md` (0.5.0 F8.1) gets the after-tables
  (F8.4).

### 1.5 Threats and failures for the whole section

- **Someone on the same Wi-Fi.** Nothing here listens on a network address. Both engines bind
  127.0.0.1 (`--host 127.0.0.1` in `build_args`, `crates/runtime/src/llama/launch.rs:433`);
  live words (D7) talk to the local speech engine on loopback with its per-launch key; Studio's
  server (D4, waiting) would bind 127.0.0.1 with a key. The speed-up file comes from Hugging Face
  over HTTPS through the existing download code, checked for size and SHA-256 before it is used.
- **A crash halfway.** Every file the app writes here is written under a temporary name first and
  then renamed into place (speed-up file, Studio key file) or linked into place so that an
  existing file is never overwritten (the Voice owner mark, section 9.3), or lives only in memory
  (idle timer, Talk timings, live words). Per-item answers are in each section.
- **An older version (0.4.1) reading the new data.** New JSON fields carry `#[serde(default)]` and
  the structs they join have no `deny_unknown_fields` (`LocalModelSettings`, `src-tauri/src/dto.rs:344`;
  the catalog `Entry`, `crates/models/src/catalog.rs:172`; `StoredSummary` with its lenient reader,
  `src-tauri/src/hub.rs:835`). A stored `appNote` part is skipped by 0.4.1's readers
  (`src-tauri/src/turns.rs:176`, `src-tauri/src/chat.rs:20-31`). New settings rows are unknown
  keys to 0.4.1 and never read. The Voice owner mark is a file at the top of the Voice folder that
  0.4.1's sweeps never touch (they only remove named files in `clips/` and `.partial/`,
  `src-tauri/src/voice/clips.rs:1462-1500`, :1570-1590).

## 2. D1 step 2: Faster replies with the model's speed-up file

### 2.1 What you get

Many model repositories ship a small extra file, named `mtp-...gguf`, that lets the model guess
several words ahead and check them in one pass. When a model has one, switching *Faster replies*
on (0.5.0 D1.1's switch) downloads it, and from then on every reply can come faster, not only
replies that repeat text from the chat. Without such a file, Faster replies works as in step 1.
It stays off by default. The Installed row says when a speed-up file is available, the setting's
help says how big it is, and after the first reply with it the dialog shows the speed with and
without it.

### 2.2 Today

- Step 1 (0.5.0 D1.0-D1.2) brings the help fixture, `LLAMA_FLAGS`, `Speculation` with an `Mtp`
  case that already appends `--spec-type draft-mtp [-md <path>]`, the n-gram switch and the
  measurement test ([design.md, D1 step 1](../design.md#d1-step-1-faster-replies-with-n-gram-speculation-optional)).
- **The pinned engine can already do this.** In the pinned source (b12774) the server's README
  lists `draft-mtp` and `--spec-draft-model/-md` (`tools/server/README.md:281-282`);
  `server-context.cpp:1227` and :1238-1253 add a `spec_model` load stage, and :1355-1384 builds an
  MTP context from the main model when no draft file is given. So step 2 is built on the pinned
  engine; the kit's "after D2" is not needed (OD-33's safe default holds).
- The app hides these files: `SIDECAR_PREFIXES` (`crates/models/src/files.rs:75`) and `is_helper`
  (:89-92) skip `mtp-`, `dflash-`, `eagle3-` and `dspark-` files when `classify` (:194) groups a
  repository; image files get their own list (:202-203).
- The memory figure counts weights, context and an image file (`FitInput`,
  `crates/models/src/fit.rs:137`; `needed_at`, :159-164), not a speed-up file.
- The catalog `Entry` (`crates/models/src/catalog.rs:172`) has `mmproj` (:180), checked in
  `validate` (:382-422). No entry names an `mtp-` file. The 27B entry's file is
  `Qwen3.8-27B-UD-Q4_K_M.gguf` (`catalog/models.json:427`).
- `LoadStage` (`crates/runtime/src/llama/stage.rs:23-24`, tagged by `kind`, camelCase) maps
  `text_model` and `mmproj_model`; every other stage shows as plain loading (:111-117).
- The image file is the pattern to follow: `src-tauri/src/hub/image_file.rs` (`prepare_for_load`
  :546, `save_repo_image_files` :612, `attach` :631), called from `models_cmd.rs:80`; a file that
  broke a load is remembered (`remember_unreadable_image_file`, `runtime_manager.rs:1141-1146`) and
  has its own failure (`ImageFileInvalid`, `crates/runtime/src/llama/failure.rs:35-38`).

### 2.3 D1.3: the speed-up file on the pinned engine

A spike and a design section, with one small code change only if D1.1 left a gap.

- If D1.1's `args_are_exact_for_every_speculation` lacks either `Mtp` case, extend it: with a file,
  exactly `--spec-type draft-mtp -md <path>`; without, exactly `--spec-type draft-mtp`.
- `spec_speed.rs` gets a third mode, `SPEC_MODE=mtp` with an optional `SPEC_MTP_FILE`, printing the
  same table as the n-gram modes.
- One small catalog model with an `mtp-` file (start with `qwen3.5-4b-q4km`) and that file go into
  `.cache/models`; a smoke run on this Mac (Metal) proves the flags start. Its numbers are not the
  measurement.
- The new "Step 2" section of `docs/dev/0.5.0/d1-faster-replies.md` answers:
  1. which repositories of the five Qwen catalog entries ship an `mtp-` file, with names and sizes
     (four repositories: `qwen3.8-27b-udq4km` and `qwen3.8-27b-udq6k` share
     `unsloth/Qwen3.8-27B-GGUF` at one revision);
  2. the rule that matches a speed-up file to a model file (name stem and quant; one file may serve
     several quants);
  3. whether `-md` is needed for each (D1.0b's answer checked against a real file): if the main
     GGUF carries the MTP layers, `Mtp { file: None }`;
  4. how much memory the file adds (the fit numbers from `llama-fit-params` with and without it);
  5. what happens with Save memory, with Fine control's layer count, and with the ROCm pack
     (lemonade b1390 carries the same server code, ARCHITECTURE.md 7.1);
  6. the download choice (OD-35: only when switched on);
  7. the owner's exact commands for D1.6 on both computers;
  8. last, the list of catalog entry ids that get a speed-up file and the file each gets. D1.4d's
     test is pinned to this list.
- Who builds it: `heavy-builder` at the kit's tier (T3). The overview lists "D1.3 (MTP design)"
  under `designer` (`build-kit/00-OVERVIEW.md:73`), but this task also changes code (the `Mtp`
  argument test if D1.1 left a gap, the `mtp` mode of `spec_speed.rs`) and starts the engine for
  a smoke run, which the designer agent does not do.

### 2.4 D1.4a: files, the memory figure, the catalog and the load stage

- `classify` keeps `mtp-` files out of the variants (`is_helper` stays as it is for variants) and
  returns them in a new `speedups` list beside the image files. `dflash-`, `eagle3-` and `dspark-`
  files stay hidden: a separate helper model can slow replies down.
- `FitInput` gets `speedup_bytes` (default 0), counted with the weights on the device.
- `Entry.speedup: Option<RepoFile>` with `#[serde(default)]`, checked like `mmproj` (`.gguf`, a
  lowercase 64-hex SHA-256, size above zero) plus: its path starts with `mtp-` and has no folder
  separator (`RepoFile` is `{ path, size, sha256 }`, `crates/models/src/files.rs:19-25`).
  `scripts/catalog_test.py` accepts it. Older parsers ignore the field.
- `LoadStage::ReadingSpeedUp` for the server's `spec_model` stage; `types.ts` adds
  `{ kind: "readingSpeedUp" }`; `loadStageWords` names it and `adjustmentWords` returns null for it
  (it changes nothing about the load).

### 2.5 D1.4b: the file in the app

Data, all optional and read with defaults:

| Where | What | Why |
|---|---|---|
| `StoredSummary.speedup: Vec<RepoFile>` (Installed row JSON) | the repository's `mtp-` files, saved at download time where the image-file listing is saved | to offer the file later without going online |
| beside the image-file stamps on the Installed row | the unreadable stamp (path, size, change time) | so a file that broke a load is not tried again by itself |
| catalog `Entry.speedup` | name, size, SHA-256 | the offer for catalog models with no saved listing |

Which mode a load uses (the resolution in `load_settings.rs`, after D1.1's switch):

| Faster replies | Speed-up file | Launch |
|---|---|---|
| off | any | `Speculation::None` |
| on | beside the model, not remembered as unreadable | `Speculation::Mtp { file }` (`Some(path)`, or `None` when D1.3 found the layers in the main file) |
| on | missing, or remembered as unreadable | `Speculation::Ngram` (step 1) |

- `fit_input` (`src-tauri/src/load_settings.rs:1029`) sets `speedup_bytes` when Mtp is chosen, so
  the fit badge and the automatic fit include the file.
- `runtime_manager.rs` copies the path into the `LaunchConfig` (built at :1231-1250).
- **New command `download_speedup_file { modelId } -> ()`**, in every place of section 1.3. The
  webview sends only the model id. The Rust side looks up the offered file (saved listing, else the
  catalog), checks that its name is a plain `mtp-*.gguf` (no separator, no `..`, ends `.gguf`),
  downloads it into the model's own folder through `downloads.rs` (temporary name, then rename;
  size and SHA-256 checked before the rename), shows progress on the existing download events, and
  refuses anything else. The download starts only from this command, which the UI calls when a
  person switches Faster replies on for a model with an offered file that is not on disk (OD-35).
- When the download finishes and that model is loaded with Faster replies on, the app reloads it
  the way a settings change does (`before_change` waits for a running reply). A model that is not
  loaded uses the file at its next load.
- No settings key is added to the set-setting allow-list.

### 2.6 D1.4c: a speed-up file that fails

- A stderr fixture is recorded from the real pinned server with the app's flags and a damaged copy
  of an `mtp-` file (made in a temporary folder), the way `crates/runtime/tests/llama_capture.rs`
  records the image-file fixtures: `crates/runtime/tests/fixtures/stderr_speedup_file_bad.txt`.
  Read it before keeping it.
- `LoadFailure::SpeedUpFileInvalid` (JSON code `speedup_file_invalid`) when the load ends during the
  `spec_model` stage with the server's draft-model or MTP-context error (`server-context.cpp:1371`,
  :1376).
- On that failure the runtime remembers the file as unreadable and tries once more with
  `Speculation::Ngram`, shown as the new stage `retryingWithoutSpeedUp`; `adjustmentWords` keeps a
  sentence after the load. Later loads leave the remembered file out.
- **New command `forget_unreadable_speedup_file { modelId } -> ()`**, in every place, for the
  notice's button.

### 2.7 D1.4d: catalog values

- **Test first**: `catalog::tests::speedup_files_are_on_exactly_the_entries_d1_3_lists` holds
  the entry ids from the end of D1.3's section (candidates: `qwen3.5-4b-q4km`,
  `qwen3.5-9b-q4km`, `qwen3.8-27b-udq4km`, `qwen3.6-35b-a3b-q4km`, `qwen3.8-27b-udq6k`;
  `catalog/models.json:49`, :193, :427, :569, :611). It fails until each listed entry carries a
  `speedup` whose path starts with `mtp-`, ends `.gguf` and has no folder (these entries' own
  files sit at the repository root), whose SHA-256 is lowercase hex and differs from the entry's
  model and image files, and whose size is above zero; the two 27B entries, which share one
  repository and revision, carry what D1.3's matching rule gives each. It also fails while any
  entry that is not on the list carries one. If D1.3's list is empty, the test only checks that
  no entry has a `speedup`, and no value is added.
- **The values**: copied from the Hugging Face file listing of each entry's own repository at its
  pinned revision (LFS SHA-256 and size), the way its other files were pinned; the PR lists the
  listing addresses. Needs network to huggingface.co.
- **The sequence and the signing.** 0.5.0 F3.4 raises the catalog's sequence to 6, and the
  release job signs the catalog file with the updater key when 0.5.0 is made
  (`ARCHITECTURE.md:1073`). D1.4d never touches the sequence. If F3.4 has already landed when
  D1.4d starts, nothing more is needed: sequence 6 is first published with 0.5.0 itself (Refresh
  only offers the latest published release's catalog, `ARCHITECTURE.md:1071`), the bundled
  catalog is compiled in, and a refreshed copy is used only when its sequence is newer
  (`current_catalog`, `src-tauri/src/hub.rs:1932-1940`, which F3.3 turns into `pick_catalog`).
  Only if a catalog with sequence 6 had already gone out in a published release would D1.4d raise
  it to 7 and change F3.4's renamed sequence test. The simple order is still D1.4d first: the
  integrator adds D1.4d to F3.4's `depends_on` (section 12).

### 2.8 D1.5: what people see

- **Installed** (`src/components/models/Installed.tsx`): a short line under a row whose model has a
  speed-up file offered and not downloaded. It wraps under the row; no new column, so 720x480 is
  unchanged in width.
- **Settings for this model** (`src/components/ModelSettings.tsx`): the Faster replies help adds the
  download size when the file would be downloaded; for a model whose launch would use the file,
  the step 1 help's "almost no extra memory" is replaced by the file's memory; after the first
  reply with the file, one line with the speed with and without it, from D5.2's stored speeds
  (same engine, the measurement with Faster replies off against the one with it on); when the file
  was remembered as unreadable, a notice with a button that forgets the stamp and reloads.
- **The loading line** names the speed-up stage and the retry.
- Mock flags `?speedup=offered`, `?speedup=on`, `?speedup=unreadable` in `e2e/preview/mock/ipc.ts`,
  listed in `e2e/preview/README.md`. Screens: Installed, Settings for this model, the loading line.
- CHANGELOG.md 0.5.0 *Added*: off by default, the file size; numbers only after D1.6 (F8.5).
  ARCHITECTURE.md 7.3: only `mtp-` files are used; the optional flags.

### 2.9 D1 words

| Where | Text |
|---|---|
| `loadStageWords`, `readingSpeedUp` | Reading the speed-up file |
| `loadStageWords`, `retryingWithoutSpeedUp` | Trying again without the speed-up file |
| `adjustmentWords`, `retryingWithoutSpeedUp` | The model loaded without its speed-up file, which could not be read. |
| Installed row line | This model has a speed-up file for Faster replies |
| Faster replies help, file to download (`size` from the app's byte formatter) | This model has a {size} speed-up file; it is downloaded when you switch this on. |
| Faster replies help, file in use | The speed-up file adds about {size} to the memory this model needs. |
| Faster replies help for a model with a speed-up file (replaces the step 1 sentence there) | Lets the model draft several words at once with its speed-up file and keep the ones it agrees with, so every reply can come sooner. Changing it reloads the model. |
| Speed with and without (`wordsPerSecond`, capitalised) | {Speed with} with Faster replies, {speed without} without it. |
| Unreadable notice | The speed-up file did not work last time, so this model now loads without it. |
| Notice button | Use the speed-up file again |
| Refusal from `download_speedup_file` (Rust) | That file is not this model's speed-up file. |

### 2.10 App rules, threats and decisions

- Offline: nothing new is contacted unless a person switches Faster replies on for a model with a
  file to download; the model then works offline as before. No account, no telemetry; the file
  stays in the model's folder.
- Threats: a repository could ship a hostile `mtp-` file. It is loaded by the same engine, from the
  same repository, with the same checks as the main model file (pinned SHA-256 for catalog models;
  the listing's SHA-256 for others); the command never takes a path or a URL from the webview; the
  path check (`mtp-` prefix, no folder separator) keeps the file in the model's folder. A crash
  during the download leaves a temporary
  file that `downloads.rs` already resumes or sweeps. A crash after a failed load and before the
  stamp is written means one more failed load and the retry, nothing worse.
- Old versions: 0.4.1 ignores `speedup` in the catalog and on the Installed row; it hides the
  downloaded `mtp-` file as before (`is_helper`).
- **OD-35** (built: its safe default). Faster replies stays off by default for every model; the
  speed-up file is downloaded only when switched on. A mode is switched on by default only with his
  answer (F8.5), and only when his numbers show it gains 15% or more on each computer (the PC's
  RX 9070 XT on Vulkan, the M5 on Metal) while no plain prompt gets slower.
- **OD-33** (built: its safe default). No engine update: step 2 runs on b12774. If he says go,
  D2.2 re-runs the D1 checks on the new build.
- If D1.1 is left out of 0.5.0 because the n-gram numbers show no gain, step 2 is not built either:
  it needs that switch. Say so in the release notes then.

### 2.11 Tests

- Unit: `files::tests::mtp_files_are_offered_but_never_a_variant`,
  `fit::tests::the_speedup_file_counts_like_weights`,
  `catalog::tests::a_speedup_file_is_checked_like_the_image_file`,
  `stage::tests::spec_model_is_the_speedup_stage`,
  `load_settings::tests::faster_replies_uses_mtp_only_with_a_usable_file`,
  `load_settings::tests::the_speedup_file_is_counted_in_the_fit`,
  `hub::speedup_file::tests::the_offer_comes_from_the_saved_listing_or_the_catalog`,
  `hub::speedup_file::tests::a_name_that_is_not_a_plain_mtp_file_is_refused`,
  `hub::tests::old_stored_summary_reads_with_no_speedup`,
  `failure::tests::a_bad_speedup_file_is_its_own_failure` (recorded fixture),
  `runtime_manager::tests::a_bad_speedup_file_is_remembered_and_the_model_loads_without_it`,
  `hub::speedup_file::tests::forgetting_lets_the_file_be_used_again`,
  `catalog::tests::speedup_files_are_on_exactly_the_entries_d1_3_lists`.
- Front end: `words.test.ts` for both stages; `ipc.test.ts` for both commands; Installed and
  ModelSettings tests (section 2.8).
- Engine: `spec_speed.rs` mode `mtp` (ignored; smoke run here, real run by the owner).
- Preview: the three mock flags, three sizes, light and dark.

### 2.12 What this Mac cannot check, and owner steps

This Mac proves the flags start and the file handling works on Metal with a small model; it cannot
give the measurement, Vulkan or ROCm behaviour, or a Windows download. Owner steps (D1.6):

1. On the PC: `cargo test -p runtime --test spec_speed -- --ignored --nocapture` with
   `SPEC_DEVICE=Vulkan0`, `SPEC_MODE=mtp` and Qwen 3.8 27B, then Qwen 3.6 35B-A3B; paste the table
   into `docs/dev/0.5.0/d1-faster-replies.md` and `measurements.md`.
2. On the M5: the same with `SPEC_DEVICE=MTL0`.
3. On both: switch Faster replies on for a catalog model with a speed-up file while it is loaded;
   the file downloads, the model reloads, and the loading line names the speed-up file.
4. Answer OD-35 from the numbers.

### 2.13 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside the item) | Built now |
|---|---|---|---|---|---|
| D1.3 spike and design section, Mtp mode in the test | T3 heavy-builder | M | 3 | - (D1.0, D1.0b, D1.1, D1.2 outside) | yes |
| D1.4a files, fit, catalog field, load stage | T3 heavy-builder | M | 3 | - (F3.3, B20.3, D1.1 outside) | yes |
| D1.4b the file in the app, `download_speedup_file` | T3 heavy-builder | L | 5 | D1.3, D1.4a (D5.2a, D3.2a outside: same files) | yes |
| D1.4c the failure, the retry, `forget_unreadable_speedup_file` | T3 heavy-builder | M | 3 | D1.4b | yes |
| D1.4d catalog values | T1 small-task | S | 1 | D1.3, D1.4a (and base F3.4 waits on it, section 12) | yes |
| D1.5 what people see | T2 builder | M | 2.5 | D1.4c (D5.2b, D8.3b outside) | yes |

Longest chain: D1.3 (or D1.4a) 3 h, D1.4b 5 h, D1.4c 3 h, D1.5 2.5 h = 13.5 h; item time 16.2 h.
Not skipped. D1.6 is the owner's and is not a task. D1.3 goes to `heavy-builder`, not
`designer`, for the reason in section 2.3.

## 3. D2: updating both engines on purpose (waits for OD-33)

### 3.1 What you get

Both engines move to newer upstream builds in one planned step, with a short list of hand checks
on the owner's two computers, instead of drifting. People get the fixes upstream made (Stop while
a large model is still loading, Mac picture speed), and Studio gets the `sd-server` that D4 needs.

### 3.2 Today

- llama.cpp is pinned at v1.1.0, build b12774, commit 171527522610 (`llama.lock.json:5-7`), with
  the ROCm download at lemonade b1390 (:164-178). stable-diffusion.cpp is pinned at
  `master-1106-532d2c1` (`sd.lock.json:5-8`); its Windows zip keeps `sd-cli.exe` and its DLLs only
  (`keep_files`, :15-24).
- ARCHITECTURE.md 7.1 has the twelve-step llama.cpp bump procedure ("How to bump the llama.cpp
  pin", :365) and a paragraph for the Studio engine (the pin, fixtures, contract tests).
- Only Studio has a help fixture and flag test today (`crates/runtime/src/sd/args.rs:1957`); the
  chat engine's arrives with 0.5.0 D1.0.
- The kit saw llama.cpp b13099 and stable-diffusion.cpp master-1206 as the newest; D2.1 checks what
  is newest when it runs.

### 3.3 The plan (D2.1, built now)

`docs/dev/0.5.0/d2-engine-update.md` (new), design only, written so the owner can say go or no:

- **The builds.** The newest stable llama.cpp v1.x build tag with every release file of 7.1 step 2
  (checked with `git ls-remote` and a HEAD request per file), and the newest stable-diffusion.cpp
  `master-12xx` with the Windows Vulkan zip: master-1205 or later, and master-1206 or later so D4
  can follow (the first `sd-server` with `--api-key-file`, `--cors-origins` and `--no-media-view`).
- **What changed.** Both ranges read from release notes and source unpacked under `.cache` (data,
  never run): for llama.cpp the server, `common/arg.cpp`, `ggml-vulkan`, `ggml-metal` and
  `src/llama-graph.cpp`; for stable-diffusion.cpp the whole small range and the README.
- **The security list**, each with a decision: every flag `build_args` passes (`--host 127.0.0.1`,
  `--no-webui`, `--no-slots`, `--offline`, `--cors-origins none`, `--video-ffmpeg-dir no-ffmpeg`,
  `-np 1` and the rest, `launch.rs:433-510`); the server's Host check; the managed-child protocol;
  the `LLAMA_ARG_*` variables the app scrubs; any new route or feature that is on by default; any
  build option that fetches something (7.1 step 6); for Studio, every `sd-cli` flag in `FLAGS`
  (`sd/args.rs:554`), the files of the Windows zip and their imports.
- **What the app reads that may move**: stage lines, failure signatures (`failure.rs`), `/props`
  (`props.rs`), timings, the estimator ports (`crates/models/src/kv.rs`, `layers.rs`,
  `crates/computer/src/profile.rs`, `crates/mcp-host/src/schema.rs`), `sd-cli` progress bars and
  failure lines.
- The fixtures to re-record, the files that name the old pin
  (`git grep -n -E 'b12774|17152752'`), the ROCm decision of step 8 (the Inkling 2 kernel note),
  and the owner's D2.5 sheet.
- Shape of designer.md, plus Threats and failures, Owner decisions (OD-33), and Steps with tiers
  matching D2.2-D2.4. Needs network to github.com.

### 3.4 The bumps (D2.2-D2.4, only after his go)

- **D2.2, llama.cpp** (T3 with a T4 read): the twelve steps in order, one commit per step;
  `llama_server_help.txt` re-recorded (line 1 names the build) with a new test
  `llama::lock::tests::the_help_fixture_names_the_locked_build`; `LLAMA_FLAGS` fixed if a flag
  moved; the contract run with no skipped test; the image-file fixtures re-recorded by
  `llama_capture.rs`; the estimator ports re-diffed; `spec_speed.rs` (both modes) and D1's checks
  re-run. If 0.5.0 has not yet listed `llama_server_help.txt` in 7.1 step 11, this task adds it.
  Before the commits leave the lane, the T4 read covers the security list and `launch.rs`'s
  arguments against the new help text.
- **D2.3, stable-diffusion.cpp**: `sd.lock.json` (tag, build, commits, the zip by size and SHA-256
  from the bytes, imports re-read), `scripts/fetch_sd.py macos` on this Mac, `sd_help.txt` and the
  other `sd_*.txt` fixtures re-recorded and read, `sd_fixtures_build.txt`, the vendored recipes,
  the contract run, notices.
- **D2.4**: the version strings in ARCHITECTURE.md 7.1 and 7.9 and the pin expectations in
  `scripts/docs_test.py`, the notices check, CHANGELOG.md (*Changed*, with the owner's numbers if
  he has given them; *Known limits*: what no machine here checked).

### 3.5 App rules, threats and decisions

- A new upstream default that opens something (a route, a web page, a download at build time) is
  the main risk; the security list and the T4 read exist for it. A flag that changed meaning is
  caught by the help-fixture tests and the contract run.
- A crash halfway through a bump only leaves an uncommitted lane; each step is its own commit.
- An older app never sees the new engine: the engine folder name carries the build number.
- **OD-33** (safe default built: no update). D2.1 is the only task built now.

### 3.6 Tests

`llama::lock::tests::the_help_fixture_names_the_locked_build` (new);
`llama::launch::tests::every_flag_is_in_the_help_text` and
`sd::args::tests::every_flag_is_in_the_help_text` on the new fixtures; the contract runs of 7.1
step 10 and of `sd_cli`/`sd_contract` with nothing skipped; `fetch_sd_test.py`,
`vendor_sd_recipes_test.py`, `docs_test.py` with the new pins.

### 3.7 What this Mac cannot check, and owner steps

This Mac builds both engines for Metal and runs the contract tests; it cannot run the Windows
Vulkan or CUDA packs, the ROCm pack, or the owner's models at full size. Owner steps (D2.5, only
if D2 is built):

1. M5: time one FLUX.3 Klein picture from pressing Make until it shows, on the old engine and
   then on the new one, keeping the prompt, seed and size the same.
2. PC with Vulkan: note the speed shown after Qwen 3.8 27B loads, and time one long answer, first
   on the old engine, then on the new.
3. PC: start loading a big model and press Stop before it finishes; the load should end within a
   few seconds.
4. PC: load Inkling 2 fully on the graphics card with a long context. It should load and answer,
   and the memory badge's guess should be off by no more than the app's automatic step-down after
   an out-of-memory error can make up.
5. PC: make one Studio picture with the Vulkan pack. Mac: get one chat answer, make one Voice clip
   and do one speech-to-text recording.

### 3.8 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D2.1 the plan | T3 designer, DESIGN ONLY | M | 2.5 | - | yes |
| D2.2 llama.cpp bump | T3 heavy-builder, T4 read | L | 5 | D2.1 (D1.3, D1.4c, D7.2, D8.2b outside: same files) | no, OD-33 |
| D2.3 stable-diffusion.cpp bump | T3 heavy-builder | L | 5 | D2.2 | no, OD-33 |
| D2.4 docs and strings | T1 small-task | S | 1 | D2.3 | no, OD-33 |

Longest chain 13.5 h; item time 16.2 h. Not skipped; D2.2-D2.4 wait for OD-33. D2.3 waits on
D2.2, not only on D2.1, because both edit `THIRD-PARTY-NOTICES.md` and the bump text of
ARCHITECTURE.md 7.1 and both re-run the shared contract suite; side by side the item would be about
10.2 h.

## 4. D3: reopening long chats fast, and freeing the card when idle

### 4.1 What you get

- **D3.1**: in a chat with a task, the engine reuses its memory past the first message, because
  the app's task note is stored with the message instead of being added fresh in front of each
  request. Long task chats answer sooner from the second turn on.
- **D3.2**: a setting, *Unload when not in use* (Never by default), that gives the graphics card
  back to Studio, Voice and games after 5 to 60 quiet minutes. The header says why the model was
  unloaded, and typing and sending loads it again first.
- **D3.3-D3.5** (only if the owner says yes): a copy of a long chat's working memory kept on disk,
  so reopening it after a restart does not read it all again.

### 4.2 Today

- The task note is passed per request in `input.app_notes` (`task::begin_turn`,
  `src-tauri/src/task.rs:278`, called from `src-tauri/src/turns.rs:1879-1886`) and rendered as
  `[App note] ...` text in `crates/agent/src/turn/runner.rs:587-600`, cleaned with the sanitizer.
  The note moves the request's start, so the engine cannot reuse its cache past the first message;
  `src-tauri/src/task/when.rs:71` has a TODO about it.
- Stored content becomes history in `history_of` (`src-tauri/src/turns.rs:94-192`), which ignores
  unknown part types (:176). `text_of` (`src-tauri/src/chat.rs:20-31`) reads only text parts.
- The inspector takes the note from `input.app_notes` (`src-tauri/src/context_cmd.rs:201-203`).
- The model stays loaded until a person unloads it (`unload_by_user`, `runtime_manager.rs:516-523`);
  the header then says "Unloaded to free memory" (`src/components/RuntimeIndicator.tsx:594`).
- `RuntimeManager::endpoint()` (`runtime_manager.rs:272`) is called for real use only: chat turns
  and the inspector (`chat.rs:836`), the speed check (:285), Diagnostics, evals, and the sharing
  proxy (`share/mod.rs:202`).
- The backend does not know whether Talk or the model settings dialog is open.

### 4.3 D3.1: the task note stored with its message

- `Store::append_part(message_id, part)` (new, `crates/store/src/chats.rs`) changes `content` only,
  never the search text.
- `begin_turn` writes a due note into the turn's stored user message as
  `{"type":"appNote","text":"..."}` before the request is built, and returns nothing for
  `input.app_notes`. A message that already has a note gets no second one (a regenerate, or a turn
  retried after a crash between the write and the request). Helper turns still clear `app_notes`
  (`turns.rs:2039`, `subagent.rs:622`, `carry_over.rs:194`) and `runner.rs` keeps rendering what is
  left, unchanged.
- `history_of` turns an `appNote` part into the same `[App note] <text>` text `runner.rs` builds
  today, after the attachments, cleaned the same way, so the request bytes do not change.
- Every reader of stored content skips `appNote`: `text_of`, `message_dto` (`chat.rs:282`), the
  edit box text, and the export (`src-tauri/src/chat_export.rs`, made by 0.5.0 C2.1). No path that
  writes a history message back to the store (callers of `content_of`, `turns.rs:43`, and
  `search_text_of`, :63; carry-over) turns the rendered note into a visible text part. One test lists
  every reader and every write-back path.
- Regenerate keeps the note (it belongs to the user message it answers). Editing a message makes a
  new message that carries no note, so the turn after it chooses again.
- The inspector shows the stored note when there is one. The TODO at `when.rs:71` goes and the
  module comment (:1-17) says what happens now.
- No schema step: `content` is already a JSON array of parts.

### 4.4 D3.2: idle unload

**Backend (D3.2a).**

- `LocalModelSettings.unload_after_minutes: u32`, `#[serde(default)]`, 0 meaning Never; allowed
  0, 5, 15, 30 and 60. `set_local_model_settings` (`models_cmd.rs:512`) refuses anything else.
- `IdleTimer` in `idle.rs` (section 1.4). The runtime touches it inside `endpoint()` (so every chat
  request, the inspector, the speed check, evals and requests from other apps count), on every
  load, and when the new command `keep_chat_model_awake` arrives.
- A task started at app start ticks once a minute. While `BusyCounter` is not idle it touches the
  timer, so a long agent run, a Studio job waiting for the card, or another app's request never
  ends in an unload, and the count starts again when the work ends. The connect plan's
  `BusyKind::PairedComputer` (CONNECT 4.11) is covered with no change once it exists.
- When due, with a model loaded and no load running, `unload_when_idle()` goes through
  `before_change` and does what `unload_by_user` does, but sets `unload_reason: Idle { minutes }`
  on the status (`User` for the manual unload), next to `unloaded_path` (`dto.rs:278`).
- **New command `keep_chat_model_awake () -> ()`**, in every place. Talk and the model settings
  dialog call it when they open and every 60 seconds while open.

**Front end (D3.2b).**

- *Settings, Local models* (`src/components/settings/LocalModels.tsx`): a select after the backend
  rows: Never, then after 5, 15, 30 or 60 minutes.
- The header after an idle unload names the minutes and keeps its Load button; at 720x480 it
  shortens to the minutes and Load. The manual unload keeps today's words.
- After an idle unload the message box stays usable: Send loads the chat's model with the existing
  load, waits on the same hold the composer uses while a model starts (`STILL_LOADING`,
  `src/components/ChatView.tsx:459-485`), then sends. One muted line under the box says that Send
  loads the model first, so the few seconds' wait is expected. After a manual unload the box stays
  disabled as today.
- `src/store/talk.ts` and `src/components/ModelSettings.tsx` call `keepChatModelAwake`.
- Mock flags `?unloaded=idle` and `?unloaded=user`; screens: the header, the message box, Settings,
  Local models.

Why an app timer and not the engine's own sleep: the engine's sleep keeps the process and port,
does not report itself in a way the app's status could follow, and is not woken by the status
routes, so the app's status would show a dozing engine as if it were ready.

### 4.5 D3 words

| Where | Text |
|---|---|
| Setting label | Unload when not in use |
| Options | Never; After 5 minutes; After 15 minutes; After 30 minutes; After 60 minutes |
| Setting help | Hands the graphics card back to Studio, Voice and games when you have not chatted for a while. When you next send a message, the model loads before it answers, a wait of a few seconds. An open Talk or settings window for this model counts as use. |
| Refusal (Rust) | Unload when not in use takes Never, 5, 15, 30 or 60 minutes. |
| Header after an idle unload | Unloaded: not used for {n} minutes |
| Header at 720x480 | Unloaded · {n} min |
| Line under the message box after an idle unload | Send loads the model again before it answers, which takes a few seconds. |
| D3.5 switch (only if built) | Keep long chats ready after a restart |
| D3.5 help | For your longest chats, stores what the model has already read, so after a restart such a chat opens without the model reading it all again. These copies contain your chats' words, live in this app's folder, go when the chat is deleted, and never take more than 4 GB. |
| D3.5 disk line | {size} used |
| D3.5 button and confirm | Remove all saved copies; Remove every saved copy? No chat is deleted, but a long chat takes longer to open the next time. |

### 4.6 D3.3-D3.5: saved working memory (asks the owner first)

Not built until the owner answers OD-13b yes; D3.3 is asked about before it starts. The design
(D3.3, T4, `docs/dev/0.5.0/d3-reopen-fast-design.md`) answers:

- **Flags**: `--slot-save-path <local data>/chat-memory/` (inside the app's local data, which the
  agent's path sandbox forbids in every mode) and `--cache-reuse 256`, added only when the setting
  is on. `--no-slots` stays.
- **Files** named only by the app: `c<chat id>-<16 hex>.bin`. The hex is a SHA-256 of everything
  that decides whether a saved copy still fits: the model file's name and size, the engine build,
  and each launch setting that changes how the memory is laid out (context, Save memory, device
  kind, speculation). The app never passes a name it read from disk.
- **Record**: a settings row `chatMemory:<chat id>` with file, bytes, SHA-256, tokens and time;
  size and SHA-256 are checked before every restore, so a file someone placed in the folder is
  never restored.
- **When**: save after a reply in a chat over 4,096 prompt tokens, at most once a minute per chat,
  on quit and on unload; after a load or after switching chats, restore a single time, before that
  chat's first request.
  Saving and restoring hold `BusyKind::ModelCheck`.
- **Cap**: 4 GB, oldest first; deleting a chat deletes its copy; one button removes all copies.
- **Reach**: the slot routes need the per-launch key; the sharing proxy forwards exact paths only
  (`src-tauri/src/share/proxy.rs:1-40`), and a test says `/slots` is never forwarded.
- **Security review**: what a malformed file can do to the engine's state reader (the SHA-256
  check is the defence), who can write the folder on each system, a full disk mid-save (temporary
  name and rename), backups and exports leave the folder out, and the exact SECURITY.md paragraph
  for "Secrets and privacy" (`SECURITY.md:490`), which D3.5 pastes unchanged.

### 4.7 App rules, threats and decisions

- D3.1 changes what is stored, not where; nothing leaves the computer. Old versions ignore the
  `appNote` part (section 1.5). A crash after the note is written and before the request leaves a
  stored note that the next turn sends; it never adds a second one.
- D3.2 keeps nothing on disk but the setting. A crash mid-unload is the manual unload's crash.
  Nobody on the network can reach the timer.
- D3.3-D3.5 would put chat text on disk in a second form, which is why the owner decides.
- **OD-13a** (built: safe default). The setting exists with Never as the default, and the header
  always says when the model was unloaded for being idle.
- **OD-44** (built: safe default). Idle unload ships switched off (Never) until the owner has used
  it.
- **OD-13b** (not built; ask before starting D3.3).

### 4.8 Tests

- D3.1: `task::tests::the_note_is_stored_with_its_message`,
  `task::tests::a_later_request_sends_the_stored_note_unchanged`,
  `task::tests::a_message_never_gets_a_second_note`, the existing
  `task::tests::the_inspector_and_the_turn_get_the_same_note` (`src-tauri/src/task/tests.rs:746`),
  `turns::tests::an_app_note_part_becomes_the_app_note_text`,
  `chat::tests::app_notes_never_reach_the_screen_search_export_or_edit`, and the contract test
  `crates/agent/tests/llama_agent.rs` `a_stored_task_note_keeps_the_cache` (the second request's
  `timings.cache_n` is larger than the first user message's tokens).
- D3.2: `idle::tests` (never at zero, due after the minutes, a touch restarts),
  `runtime_manager::tests::idle_unload_sets_the_reason_and_the_path`,
  `idle_unload_waits_while_busy_and_counts_again_after`, `idle_unload_never_interrupts_a_load`,
  the settings read and refusal test, `ipc.test.ts`; LocalModels, RuntimeIndicator,
  `ChatView.unloaded.test.tsx` (Send loads after an idle unload and the line under the box says
  so; disabled after a manual one), and `talk.test.ts` (Talk keeps it awake).
- Preview: `?unloaded=idle` and `?unloaded=user` at three sizes, light and dark.

### 4.9 What this Mac cannot check, and owner steps

The timer is tested with a fake clock and runs here on Metal; the reason to have it (a card shared
with Studio and games) is the PC's. Owner steps:

1. PC: choose 5 minutes, chat, then leave the app open and untouched for 6 minutes. The header
   should say the model was unloaded; type a message and Send, and the model loads and answers.
2. PC: keep Talk open for 6 minutes; the model stays loaded. With the chat model unloaded after
   its quiet minutes, a Studio picture gets the graphics card.
3. M5: the same checks.
4. PC or Mac: in a chat with a task, send two messages in a row; the second answer starts sooner.

### 4.10 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D3.1 the stored note (closes E10.3) | T3 heavy-builder | M | 3 | - (C2.1, A6, A7.1, A3.1, E10.5 outside) | yes |
| D3.2a the timer and `keep_chat_model_awake` | T3 heavy-builder | M | 3 | - (D5.2a outside: same files) | yes |
| D3.2b what people see | T2 builder | M | 2.5 | D3.2a (D6.2, D1.5, D8.1b and the 0.5.0 UI tasks outside) | yes |
| D3.3 saved working memory: design | T4 critical-builder, DESIGN ONLY | M | 2.5 | D3.1, D3.2a | no, OD-13b |
| D3.4 saved working memory: build | T4 critical-builder | L | 7 | D3.3, D3.1, D3.2a | no, OD-13b |
| D3.5 saved working memory: visible part | T2 builder | M | 2.5 | D3.4, D3.2b | no, OD-13b |

Longest chain D3.1 3 h, D3.3 2.5 h, D3.4 7 h, D3.5 2.5 h = 15 h; item time 18 h. Not skipped.
D3.4's dependencies on D2.2 and F8.5, and D3.5's on D4.6, exist only because they edit the same
files; drop each if that task is not built.

## 5. D4: keeping Studio's model loaded between pictures (waits for OD-33)

### 5.1 What you get

With *Keep the picture model loaded* switched on, a second picture with the same model starts in
seconds instead of loading the model again. Studio lets go of the card whenever a chat needs it,
and after the chosen minutes. Off by default.

### 5.2 Today

- Studio starts `sd-cli` for every job (ARCHITECTURE.md 7.9, :536-540), and SECURITY.md says
  there is no engine server listening on any port (`SECURITY.md:665-676`).
- The pinned `sd-server` (master-1106) has no API key and no CORS flags: its options are the listen
  address and port, an HTML path, job limits and model folders, and its `protect` wrapper only
  guards model loading (`examples/server/routes_models.cpp:11-28` in the pinned source). The key
  flags arrive with master-1206, so D4 needs D2.3 to pin master-1206 or later.
- The Windows zip keeps `sd-cli.exe` and its DLLs (`sd.lock.json:15-24`); the Mac bundle's
  `externalBin` is `llama-server`, `llama-fit-params` and `sd-cli`
  (`src-tauri/tauri.macos.conf.json`); `release.yml` builds the Mac engine with
  `python3 scripts/fetch_sd.py macos` (:155-157). The source builds name only `sd-cli` as a target
  (both Mac slices and the Linux dev build, `sd.lock.json:321-323`, :350-352, :382-384), and
  `scripts/fetch_llama.py check-macos-app` (:422-430) reads those targets to decide what a built
  bundle must contain.
- On `claude/0.5.0` at `3df1512`, A11 (which carries F4.1's tests; F4.1 itself is marked "done
  inside A11") added Mac checks that name the engines: `MacEntitlements.SIDECARS`
  (`scripts/docs_test.py:1997`) lists the three, checked one by one in
  `test_the_mac_config_points_at_it` (:2008); `test_security_says_the_engines_beside_the_mac_app_carry_it_too`
  (:2056) reads `externalBin` and needs SECURITY.md's "Speaking instead of typing" section to name
  each engine, and that section says "the three engines beside the app" (`SECURITY.md:815`).
- `StudioPrefs` (`src-tauri/src/studio/prefs.rs:111`) has no keep-ready field.

### 5.3 Design (section D4)

- **Spike (D4.1)** on the D2.3 build, notes in `docs/dev/0.5.0/d4-keep-ready.md`: the help text;
  `curl` checks that no key gives 401 on `/`, the capabilities route and the picture route; the
  key gives 200; an `Origin` header is refused; what a foreign `Host` gets; whether a Unix socket
  works on macOS; one picture through the server and through `sd-cli` with the same seed.
- **Launch**: `sd-server` on 127.0.0.1 and a free port (or a socket if the spike says so), the key
  through `--api-key-file`, `--no-media-view`, an empty HTML page, output and scratch folders inside
  the run's own folder, the model arguments `sd-cli` gets today; never `--autodl`, never a download
  folder, `--cors-origins` unset.
- **The key**: 32 random bytes, URL-safe, in `<local data>/engines/sd-server.key` with owner-only
  permissions, deleted when the server stops; never in argv, Debug output or logs.
- **A gatekeeper if needed**: if the server does not check `Host`, a small loopback proxy modelled
  on `src-tauri/src/share/proxy.rs` (Host check, no Origin, constant-time key, exact paths, size
  limits, timeouts, a refusal rate limit, a connection cap) stands in front of it.
- **One argument source (D4.3b)**: `crates/runtime/src/sd/args.rs` gets `model_args(&Setup)` and
  `job_body(&Job)`; `build_args` becomes model arguments plus job flags with exactly today's lists;
  the server's help is a fixture and `FLAGS` is checked against it.
- **Packaging (D4.3a)**: the Windows pack keeps `sd-server.exe` (its imports recorded); the Mac and
  Linux dev builds build it (the three `targets` lists gain `sd-server`, so `check-macos-app`
  then requires it in a built bundle and checks its linkage); the Mac bundle adds it as a fourth
  `externalBin`, signed like `sd-cli`. In the same commit `MacEntitlements.SIDECARS` goes from
  three entries to four, `SECURITY.md:815` names the four engines, the 0.5.0 Known limit in
  `CHANGELOG.md` ('The engines beside the Mac app declare the microphone too') adds `sd-server`
  (`MacEntitlements.test_the_0_5_0_changelog_says_the_engines_carry_it_too`, `docs_test.py:2066` on
  `claude/0.5.0`, loops over `externalBin`), and `ARCHITECTURE.md` 7.12 says four engines, or the
  docs test fails. A
  Mac bundle is built from the branch, as A11 did, and checked with `check-macos-app`. After this
  lands every lane re-runs `python3 scripts/fetch_sd.py macos`, or its `tauri build` misses the
  binary.
- **Studio's path (D4.4)**: a run whose model arguments equal the running server's uses it (start
  a job, poll it into the existing progress events, cancel on Stop, read files from the run's
  folder); any other run stops an idle server and starts a new one, or uses `sd-cli` as today; runs
  the server cannot do always use `sd-cli`. The server holds the card through `gpu_lease` like a
  job and stops between jobs when the chat needs the card. It stops on quit
  (`src-tauri/src/studio/quit.rs`) and on engine removal (`engine_cmd.rs`). A key file left by a
  crash is removed at start, and D4.2 decides how a server left by a crash is found and stopped
  (process id plus start time plus executable path, or a parent-watch the server already has).
- **The setting**: `keep_ready_minutes` with `#[serde(default)]` 0 (Off); allowed 0, 1, 5, 15, 30
  and 60; the timer is `idle.rs`.
- **Words and screens (D4.5)**, docs and notices (D4.6), and the CI line (D4.7: the Linux
  contract job builds `sd-server` and sets `SD_SERVER_BIN`).

### 5.4 D4 words

| Where | Text |
|---|---|
| Studio settings row | Keep the picture model loaded |
| Options | Off; 1 minute; 5 minutes; 15 minutes; 30 minutes; 60 minutes |
| Help | Keeps the model in memory between pictures, so the next one starts sooner. Studio lets it go whenever a chat needs the graphics card. |
| Engine line | Model in memory; Model loading…; Model freed for the chat |

### 5.5 App rules, threats and decisions

- A local server is a new way in. Another program or user on the same computer can reach a
  loopback port: the key on every route, a key file only the owner can read, and deletion on stop
  answer it. A web page in a browser could aim at the port (DNS rebinding): refusing `Origin` and
  checking `Host` (in the server or the gatekeeper) answers it. Nobody on the Wi-Fi can reach
  127.0.0.1.
- No downloads by the server, output only in the run's folder, nothing logged that holds the key.
- An older app ignores `keep_ready_minutes` and never starts the server; the server file in a new
  pack folder is unused by it.
- **OD-33** (safe default built: no update), so D4 is planned and not built.
- **OD-43** (safe default built: Off). The setting ships with Off, Studio starts `sd-cli` for every
  job exactly as today, and no server runs unless a person switches it on. No answer is needed to
  start once OD-33 is go; the owner reads D4.2's SECURITY.md paragraph in review. The kit's default
  of 5 minutes is left for the owner to choose. The kit disagrees with itself here: the D section
  asks the owner before D4.3, while F-owner.md's OD-43 row and the overview say no decision is
  needed to start. This plan follows F-owner.md and the overview; because nothing in D4 is built
  before OD-33's go, the main session can still ask him at that point if he prefers.

### 5.6 Tests

`packs::tests` (`crates/runtime/src/packs.rs:938`, changed: `sd-server.exe` kept, the start
scripts not), `fetch_sd_test.py`, `MacEntitlements.test_the_mac_config_points_at_it` (four
sidecars) and `test_security_says_the_engines_beside_the_mac_app_carry_it_too`,
`check-macos-app` on a built bundle, `sd::args::tests::cli_args_are_model_args_then_job_flags`,
`every_server_flag_is_in_the_server_help`, `sd::server::tests::the_key_is_never_in_argv_or_debug_output`,
`args_never_turn_on_downloads_or_cors`, contract tests `sd_server_refuses_without_the_key`,
`sd_server_refuses_an_origin`, `sd_server_makes_the_same_picture_as_sd_cli`, the Studio path tests
of D4.4, `studio::prefs::tests::keep_ready_reads_from_old_prefs_as_off`, StudioSettings and
EngineLine tests, the notices check; preview `?sdready=1` and `?sdready=loading`.

### 5.7 What this Mac cannot check, and owner steps

This Mac can run the server on Metal, the contract tests and the Mac bundle; it cannot run the
Windows pack. Owner steps (only once D4 is built):

1. PC: make a FLUX.3 Klein picture, change only the seed and make a second; it should start
   within seconds. Then send a chat message that needs the graphics card; Studio lets go of it.
   Six minutes later Task Manager lists no `sd-server.exe`.
2. PC: from another program, send a request to the server's port without the key; it is refused.
3. M5: the same checks; after the chosen minutes Activity Monitor lists no `sd-server`.
4. Merge D4.7's workflow draft PR after the release branch lands, and look at the first run.

### 5.8 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D4.1 spike | T3 heavy-builder | M | 3 | - (D2.3 outside) | no, OD-33 |
| D4.2 design and security, SECURITY.md paragraph | T4 critical-builder, DESIGN ONLY | M | 2.5 | D4.1 | no, OD-33 |
| D4.3a packaging | T4 critical-builder | M | 4.5 | D4.2 (D2.3, A11, F4.1, D8.3a outside) | no, OD-33 |
| D4.3b runtime crate: args split, server, key | T4 critical-builder | M | 4.5 | D4.2 (D2.3 outside) | no, OD-33 |
| D4.4 Studio's path and the timer | T3 heavy-builder | L | 5 | D4.3a, D4.3b (D3.2a outside) | no, OD-33 |
| D4.5 settings row, engine line | T2 builder | M | 2.5 | D4.4 | no, OD-33 |
| D4.6 notices, docs, SECURITY.md | T1 small-task | S | 1 | D4.4 | no, OD-33 |
| D4.7 CI line (own draft PR from main) | T2 builder | S | 1.5 | D4.3a, D4.3b | no, OD-33 |

Longest chain D4.1 3 h, D4.2 2.5 h, D4.3a 4.5 h, D4.4 5 h, D4.5 2.5 h = 17.5 h; item time 21 h. Not
skipped; all eight wait for OD-33. The margin is 2.5 chain hours: one task on the longest chain
growing one size still fits (D4.3a to L gives exactly 24.0 h), a second resize on the same chain
does not. D4.3a depends on F4.1 and A11
because it changes their Mac checks (F4.1 is folded into A11 and counts as done once A11 has
landed), and on D8.3a because both edit SECURITY.md.

## 6. D5.2-D5.3: knowing which engine is fastest

### 6.1 What you get

- **D5.2**: the model picker and the Installed row show how fast a model answered on this computer
  before you load it, per engine when more than one was used.
- **D5.3**: on a PC with two or more graphics engines (Vulkan and ROCm, say), *Settings, Local
  models* can measure the model on each and say which answered faster, with a button to switch.
  Nothing switches by itself. On the Mac the button never shows (Metal is the only graphics
  engine).
- D5.1 (the line about Vulkan and ROCm) is already in 0.5.0
  ([design.md, D5.1](../design.md#d51-one-line-about-vulkan-and-rocm)).

### 6.2 Today

- After each load `speed_check` (`runtime_manager.rs:283-329`) sends "Say hello." with
  `SPEED_TEST_TOKENS` = 24 (:1642) and keeps the reply speed for the loaded model only
  (`speed_tps`, `dto.rs:241`). Reading speed is never measured, and nothing is kept per model.
- `wordsPerSecond` (`src/lib/words.ts:503`) and `capitalise` already exist.

### 6.3 D5.2: each model's measured speed

- `src-tauri/src/model_speed.rs` (new) writes and reads a settings row `modelSpeed:<16 hex>` (the
  same hash as `load_settings::settings_key`, `src-tauri/src/load_settings.rs:50`) holding, per
  engine, the reply speed, the prompt-reading speed, the engine build, a 16-hex hash of the
  speed-relevant launch settings (engine, device, card use, Save memory, speculation kind) and the
  time.
- `speed_check` keeps "Say hello." for the reply speed and adds one request with a fixed text of
  about 1,000 tokens (`src-tauri/src/speed_prompt.txt`, new, built into the app) and `max_tokens` 1
  for the reading speed, inside the existing 60-second limit. The slow state is computed as before.
- `measured_speed` on `ModelOptionDto` (`dto.rs:449`) and `InstalledModelDto` (`hub.rs:1122`),
  marked stale when the build or the settings hash differ; `types.ts` gets the field. The row is
  never on the set-setting allow-list. No new command.
- D5.2b shows it: one line in the picker and on the Installed row.

### 6.4 D5.3: measuring each engine

- `src-tauri/src/engine_speed.rs` (new). **New commands `test_engine_speeds { path }` and
  `stop_engine_speed_test ()`** and the event `engine-speed-progress { backend, step }`, in every
  place. The result is a report: per engine the reply and reading speeds or the error, and the two
  verdicts (which engine is faster and by how much, or about the same under 10%), computed in Rust
  so it is tested once.
- It refuses while anything is busy (a reply, Talk, a Studio job), runs under `before_change`
  holding `BusyKind::ModelCheck`, loads the model with its own settings on each usable graphics
  engine (never the processor by itself), runs D5.2's measurement three times and keeps the median,
  records it, and when it ends puts back the model that was loaded before it started (or leaves
  nothing loaded if none was). Stop ends it and restores the same way. It never changes the engine
  setting, and a test checks that after every way a run can end: finished, stopped, or an engine
  that fails to load.
- D5.3b: the block under the Backend select with progress, Stop, the verdict, *Use* and *Keep*.

### 6.5 D5 words

| Where | Text |
|---|---|
| Picker and Installed line | {About 23 words a second} on this computer |
| With more than one engine measured | {About 23 words a second} with {Vulkan} |
| Stale measurement | Measured before a settings change |
| Button | Measure each engine |
| Help | Loads the model on each graphics engine in turn and times it. It takes a few minutes, and nothing changes unless you choose. |
| Progress | Measuring {engine} ({i} of {n})… |
| Verdict, replies | Replies: {engine} is {p}% faster. |
| Verdict, reading | Reading long prompts: {engine} is {p}% faster. |
| Verdict, close | {Replies}: about the same on both. |
| Buttons | Use {engine}; Keep {engine} |
| Busy | Finish the reply, Talk or the Studio picture first. |
| One engine failed | {engine} could not load this model. |

### 6.6 App rules, threats, tests and owner steps

- Everything stays on the computer; the speed rows are numbers about the user's own models. A
  crash mid-measurement leaves the engine setting untouched and nothing loaded at the next start.
  Old versions ignore the rows.
- Tests: `model_speed::tests::a_measurement_is_saved_per_backend`,
  `a_measurement_from_another_build_or_settings_is_marked_stale`,
  `runtime_manager::tests::the_speed_check_measures_reply_and_prompt_speed`,
  `engine_speed::tests::the_test_restores_the_model_that_was_loaded`, `refuses_during_a_turn`,
  `stop_ends_the_test_and_restores`, `under_ten_percent_is_about_the_same`,
  `the_engine_setting_is_unchanged_after_every_outcome` (a finished run, a Stop and a failed load
  each leave the saved backend setting exactly as it was); ModelPicker, Installed
  and LocalModels tests; preview with measured speeds in `e2e/preview/mock/chatModels.ts` and
  `?speedtest=running`, `?speedtest=done`.
- This Mac cannot show the comparison (one graphics engine). Owner steps: on the PC with both
  Vulkan and ROCm, load Qwen 3.8 27B once on each, and the Installed row shows a speed for each;
  run *Measure each engine* and compare its numbers with the speed gauge of a real reply on each
  engine; press Stop halfway and the model comes back as it was. On the Mac there is no such button
  (Metal is the only graphics engine), and the speed line appears after one load.

### 6.7 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D5.2a measured speed saved per engine | T2 builder | M | 2.5 | - (D1.1, F3.3 outside) | yes |
| D5.2b shown before loading | T2 builder | S | 1.5 | D5.2a (B3.2, B18.1, B18.2 outside) | yes |
| D5.3a measure each engine: backend | T3 heavy-builder | M | 3 | D5.2a (D1.4c outside: same files) | yes |
| D5.3b measure each engine: the block | T2 builder | M | 2.5 | D5.3a (D3.2b outside) | yes |

Longest chain 8 h; item time 9.6 h. Not skipped.

## 7. D6: long chats stop reloading the whole chat at every step

### 7.1 What you get

In a chat with hundreds of messages, an agent reply with many tool steps no longer makes the window
stutter: each saved step is added instead of reloading the whole chat, and streamed words are drawn
once per frame.

### 7.2 Today

- The store reloads the whole chat on `started` and on every `messageSaved`
  (`src/store/app.ts:277`, :338-339, :355-358).
- `get_chat` (`src-tauri/src/chat.rs:428-468`) builds every message with `message_dto` (:282-321),
  which asks for that message's siblings one query at a time (`siblings`,
  `crates/store/src/chats.rs:644`, :742), and finds each reply's parent with a search (:446-450).
- `ChatView` shows the last 80 messages (`RECENT_MESSAGES`, `src/components/ChatView.tsx:238`);
  `@tanstack/react-virtual` is already a dependency (`package.json:19`).

### 7.3 Design

- **D6.1, measure first**: an ignored store test `chats::tests::long_chat_timing` seeding 1,000
  messages (tool steps and 20 branches) and printing the time of today's work; a preview flag
  `?longchat=1000` in `e2e/preview/mock/chats.ts` that streams a reply with 300 saved steps;
  `e2e/preview/longchat.mjs` (new) recording long tasks and the time spent in the chat reload;
  `docs/dev/0.5.0/d6-long-chats.md` (new) with this Mac's first numbers (marked as taken while other
  builds ran) and empty rows for the owner.
- **D6.2, the fix**: `Store::siblings_on_path` answers all siblings with one query (grouped by
  parent; the existing `messages_chat` index serves it); `get_chat` builds messages with
  `message_dto_with(m, siblings)` and a map instead of the search. **New command
  `get_messages_after { chatId, afterId } -> { messages, parentSiblingIds }`**, or the error
  `pathChanged` when `afterId` is no longer on the current path, in every place. On `messageSaved`
  the store asks for the messages after the last one it holds and appends them (replacing a
  streaming placeholder of the same role), and reloads only on `pathChanged`. Streamed text goes
  into a per-chat buffer applied once per animation frame, flushed before a saved message is handled
  and at the end of the turn. The full reload stays at `started` and at the end of the turn.
- **D6.3, only if still needed**: if `longchat.mjs` shows scrolling a 1,000-message chat still drops
  frames after D6.2, `ChatView` renders through a virtual list with measured rows, keeping
  follow-the-bottom and jump-to-message; otherwise the task writes "not needed" with the numbers
  and changes nothing.

Nothing visible changes; screenshots of a long chat before and after must be identical.

### 7.4 App rules, threats, tests and owner steps

- The new command reads only the current chat's messages, by id, on the main window. A crash
  mid-stream loses only buffered text that was never saved, as today. No stored data changes.
- Tests: `chats::tests::siblings_on_path_matches_siblings_for_every_message`,
  `chat::tests::get_chat_gives_the_same_messages_as_before`,
  `chat::tests::messages_after_says_path_changed_when_the_id_is_not_on_the_path`; `app.test.ts`
  (adds a saved message without a reload, falls back on `pathChanged`, applies streamed text once
  per frame in order, flushes before a saved message); the existing ChatView turn tests unchanged;
  the virtual-list test only if D6.3 builds it.
- Owner steps: on the PC and on the M5, open a chat that already holds about 500 messages and run
  an agent task there that takes roughly 100 tool steps; while it runs, typing in another chat and
  scrolling up should stay smooth. Then start the preview server, run
  `node e2e/preview/longchat.mjs`, and put its numbers in `d6-long-chats.md`.

### 7.5 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D6.1 measure | T2 builder | M | 2.5 | - (D3.1, A6, B3.3 outside) | yes |
| D6.2 the fix, `get_messages_after` | T3 heavy-builder | L | 5 | D6.1 (A6, A7.2 outside) | yes |
| D6.3 virtual list if needed | T2 builder | M | 2.5 | D6.2 (D3.2b outside) | yes |

Longest chain 10 h; item time 12 h. Not skipped.

## 8. D7: live words in Talk (a one-day check)

### 8.1 What you get

If the check says it works well, Talk shows the words it hears while you speak, and the final text
is the same as today. If not, nothing changes and the notes say why.

### 8.2 Today

- Talk sends the whole utterance after the voice-end detector fires, to the speech engine's one-shot
  route (`RESPONSE_FORMAT` "json", `crates/runtime/src/llama/asr.rs:42`).
- The pinned engine registers a realtime websocket route (`server.cpp:195`); live transcription
  needs `?intent=transcription` (`server-context.cpp:6124-6160`), and the server's pre-routing
  handler checks the API key on every request (`server-http.cpp:424-479`).
- `tokio-tungstenite` is already in the workspace (`Cargo.toml:136`, used by `crates/browser`).

### 8.3 Design

- **D7.1, the spike**: two ignored tests in `crates/runtime/tests/llama_dictate.rs`.
  `live_transcription_spike` starts the speech engine with the app's flags, opens the realtime
  route with the per-launch key in the header, sends a fixed speech fixture as 16-bit audio in
  100 ms chunks at real-time pace, commits, and prints each event with its time.
  `live_transcription_needs_the_key` checks that a connection without the key is refused. Run here
  on Metal with the small speech model from `scripts/fetch_test_asr.py`. The notes
  (`docs/dev/0.5.0/d7-live-words.md`) give: session or error, key needed, audio format, time to
  first words, final text against the one-shot route, time per second of audio, and the decision:
  **drop** if the first words take more than about a second, the final text is worse, or the route
  works without the key; else **build**.
- **D7.2, the session (only if build)**: `crates/runtime/src/llama/asr_live.rs` (new) connects on
  127.0.0.1 with the key in the header (never logged); appends at most 64 KB per chunk and 60 s per
  session; times out the connection after 5 s and the session after 10 s without an event; on any
  error Talk falls back to today's one-shot route with the audio it already holds in memory.
  **New commands `dictate_live_start { id }`, `dictate_live_append { id, pcm }`,
  `dictate_live_commit { id }` (the final text) and `dictate_live_cancel { id }`, and the event
  `dictate-live-delta { id, text }`**, in every place of the dictation area (handlers in
  `src-tauri/src/dictate/commands.rs`, `src/lib/dictate/api.ts`, `types.ts`, `api.wire.test.ts`,
  plus the shared lists).
- **D7.3, Talk (only if build)**: the listener streams chunks while the app's own voice-end detector
  hears speech; the detector still decides the end and commits; the partial text lives in memory
  only and shows under the circle, muted, replaced by the final text.

### 8.4 D7 words

| Where | Text |
|---|---|
| Partial text's label for screen readers | Words heard so far |

No other words: the partial text is the transcript itself. If the spike says drop, none.

### 8.5 App rules, threats, tests and owner steps

- Recordings are still thrown away: audio chunks live in memory only and are never written. The
  session stays on loopback with the per-launch key; nothing goes off the computer.
- A hostile local program cannot use the session without the key; the size and time limits keep a
  stuck engine from holding Talk.
- Tests: the two ignored spike tests; `asr_live::tests::the_key_goes_in_the_header_and_never_in_logs`,
  `a_chunk_over_the_limit_is_refused`, `no_event_for_ten_seconds_ends_the_session`; the fallback
  test; the dictation wire test; listener, talk store and TalkPanel tests; preview `?talklive=1`.
- This Mac runs the spike with a fixture; it cannot judge it with a real microphone, speakers or
  headphones. Owner steps: run the spike on the PC and the M5 and add the times; then, if built,
  speak in Talk with a real microphone and see words appear with the reply unchanged.

### 8.6 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D7.1 spike and decision | T2 builder | M | 2.5 | - (C2.1 outside) | yes |
| D7.2 the session and commands (or the drop line) | T3 heavy-builder, T4 read | L | 5 | D7.1 | yes |
| D7.3 Talk shows live words (or the drop line) | T2 builder | M | 2.5 | D7.2 (D3.2b, D8.2b, D5.3b and the Talk tasks outside) | yes |

Longest chain 10 h; item time 12 h. Not skipped. D7.2 is sized L: a websocket client with limits
and timeouts, a fake server for its tests, four commands and an event in every place of the
dictation area, the fallback and the T4 read are more than an M.

## 9. D8: voice speed on both computers, and one Voice folder per install

### 9.1 What you get

- Voice uses the processor thread count that measured best on the owner's computers, and the
  suggested voices show which is quickest for Talk.
- Settings, Diagnostics shows the last Talk turn's waits, so a slow turn can be explained.
- If a suggested voice is slower than speech on this computer, its card says so (only if the
  numbers show that happens).
- Two installs pointed at one Voice folder no longer clean up each other's clips and voices: the
  second sees a warning and the folder is left alone until a person chooses.

### 9.2 Today

- `voice_threads` (`src-tauri/src/voice/engine.rs:150`) gives the server half the cores up to
  `MAX_VOICE_THREADS` = 4 (:141), with tests at `engine_tests.rs:467` and :476.
- The clip and voice sweeps run at start (`src-tauri/src/lib.rs:541-544`); they already wait a quiet
  period before removing a file, but a second install can still remove the first one's work.
  CHANGELOG.md lists both limits (:124, :125).
- Diagnostics is a function in `src/components/SettingsDialog.tsx:605`.
- Catalog voices are raw JSON in the catalog (`crates/models/src/catalog.rs:70-75`) and are parsed
  into `VoiceEntry` by `voice_catalog` (`crates/models/src/voice.rs:280`, :378).

### 9.3 Design

- **D8.1a**: `crates/runtime/tests/voice_speed.rs` (new, ignored): starts the voice server as
  `llama_voice.rs` does, with a device and a list of thread counts, sends the same two sentences
  five times (the first is a warm-up), prints the median time to make, the seconds of speech and
  the ratio. `docs/dev/0.5.0/d8-voice-speed.md` (new) has the owner's commands and empty tables.
- **D8.1b**: Talk records, per turn, the end of speech, the transcript back, the first reply text
  and the first audio playing (`performance.now()`), keeps only the last turn in memory, and the
  Diagnostics page shows it in one line.
- **D8.2b**: `VoiceEntry.talk: bool` with `#[serde(default)]`; `voice_catalog` keeps the mark on the
  first marked entry in rank order only, and `catalog_test.py` fails the bundled file if two carry
  it. The voice DTO, `types.ts`, `contract.json`, the contract tests and fixtures get the field;
  *Suggested models* and Talk's voice row show a small mark. No bundled voice is marked yet.
- **D8.2a (after the numbers)**: the thread rule and the mark follow the owner's tables, quoted in
  the doc comment and CHANGELOG. The mark goes in `catalog/models.json` without touching the
  sequence, by the same rule as D1.4d (section 2.7 and the merge notes in section 12).
- **D8.2c (only if a suggested voice is slower than real time)**: after each clip the ratio of
  making time to speech time is kept per voice model and device kind in the voice preferences (last
  five), and the card shows a note when the median is above 1.
- **D8.3a, the owner mark**: a file `.harnessui-voice-owner.json` at the top of the Voice folder with
  `{ install, app, since }`. `install` is 16 random bytes in hex, made once and kept in the settings
  key `voiceInstallId` (set only by the app, never on the set-setting allow-list); no computer or
  user name. `check` gives Ours, NoMark or Other; a mark that cannot be read counts as Other.
  - **Claiming never overwrites.** The mark's bytes go to a temporary file in the same folder,
    which is synced; then the mark is made from it with an operation that fails when the mark
    already exists: a hard link (`std::fs::hard_link`, atomic and refusing an existing target on
    APFS, ext4 and NTFS). Where the file system has no hard links (exFAT, FAT32, some network or
    sync folders: the link fails with an error other than "already exists"), the mark is created
    with `create_new` (exclusive create), written once and synced. The temporary file is removed
    in every case.
  - **Read back.** After creating it, the app reads the mark again: this install's id means Ours,
    another id means Other (another install won the race; its mark is left as it is), unreadable
    means Unclaimed. "Already exists" at either step means: read the existing mark, Ours if it
    names this install, else Other.
  - **A folder that cannot be written** (read-only, refused, a full disk) stays Unclaimed: no sweep
    of any kind runs in it this session, no warning shows (nothing needs a choice), everything
    else works, and the next start or folder change tries again.
  - **Taking over.** `use_voice_folder_here` replaces the mark on purpose (temporary file, then
    rename over it) and reads it back.
  - At start, before the sweeps, and after a folder change: NoMark is claimed; Ours runs the sweeps
    as today; Other and Unclaimed run no sweep of any kind in that folder. All file calls go
    through a small seam so tests can use a fake file system. The backup-undo plan's A1.5c gives
    the same sweeps a mode (delete as today, or set files aside after a restore); the ownership
    check stands in front of both modes, and once A1.5c has landed the no-sweep tests run per mode.
  - **New commands `voice_folder_owner () -> { state: ours | other | unclaimed, since? }` and
    `use_voice_folder_here () -> ()`**, in every place of the Voice area including
    `src/components/voice/contract.json`. SECURITY.md's Voice section (:741) says the mark holds a
    random id only.
- **D8.3b**: the warning on the Voice page and in *Settings, Voice* when the state is `other`, with
  a button to take the folder over (after a confirm) and one to pick another folder. `unclaimed`
  shows nothing.

### 9.4 D8 words

| Where | Text |
|---|---|
| Diagnostics, last Talk turn | Last Talk turn: heard in {1.2 s}, reply started after {0.8 s}, first spoken word after {0.6 s}. |
| Diagnostics, none yet | Talk has not been used since the app started. |
| Mark on a voice | Quickest for Talk |
| Slow note (D8.2c) | Slower than speech on this computer |
| Folder warning title | This Voice folder belongs to another copy of {APP_NAME} |
| Folder warning text | To keep that copy's clips and voices safe, nothing in this folder is cleaned up here. Take the folder over only if that copy is gone, or pick another folder. |
| Buttons | Use this folder here; Pick another folder |
| Confirm | Make this the Voice folder of this copy? The other copy will then see this warning instead. |

### 9.5 App rules, threats and decisions

- Talk timings are kept in memory for the last turn only, never saved and never sent: no telemetry.
- The mark holds a random id, the app's name and a date; nothing that names the person or the
  computer.
- Two installs starting together cannot both claim the folder: the mark is made with an operation
  that refuses an existing file, and each reads it back. On one computer exactly one wins; the
  other sees Other and the warning.
- A crash while claiming leaves a stray temporary file (removed at the next claim) or no mark, and
  the next start claims again. A crash halfway through the `create_new` fallback can leave an empty
  mark; it reads as damaged, so the folder counts as Other and the person chooses. Nothing is swept
  meanwhile.
- Old versions ignore the mark and never delete it (section 1.5). An old install sharing the folder
  still sweeps as before; the CHANGELOG keeps that limit for old versions.
- A restore never carries another computer's id: the backup-undo plan's restore (C2.5c) takes from
  a backup only the settings on the set-setting allow-list and keeps every other key as on this
  computer (absent when absent here), and `voiceInstallId` is never on that list (D8.3a has a test
  for it). After a restore onto a new computer, that computer makes its own id, so a Voice folder
  copied over with the old mark shows the warning until the person takes it over; nothing in it is
  cleaned up meanwhile. Only a data folder copied by hand to a second computer shares the id; the
  two then treat a shared Voice folder as one install, as every version did before.
- Two computers sharing a synced folder cannot use an exclusive create across the network; the
  sync program decides which mark survives, and each install's read-back at its next start finds
  out. Until then, the sweeps' quiet period protects recent files (`ORPHAN_QUIET`, ten minutes,
  `src-tauri/src/voice/voices.rs:101`, also used for clips at `clips.rs:1484-1490`).
- **OD-36** (built: safe default *Warn*). A folder marked by another install shows the warning and
  every clean-up of it is skipped until a person chooses to use the folder here.

### 9.6 Tests

`voice_speed::measure_suggested_voices` (ignored); `talk.test.ts` (the four times, only the last
turn kept); `Diagnostics.test.tsx` (the exact line); `voice::tests::at_most_one_voice_is_best_for_talk`;
the voice wire test with the new fields; the TalkPanel mark; the thread-rule table (renamed) and the
bundled-catalog check in D8.2a; `voice::prefs::tests::the_last_five_ratios_are_kept_per_device` and
the ModelCard note in D8.2c; `voice::owner::tests`:
`no_mark_is_claimed_by_an_exclusive_create`, `two_claims_at_once_leave_exactly_one_owner` (two
threads, two ids, one folder), `a_claim_that_finds_another_mark_reads_other_and_leaves_it`,
`without_hard_links_the_claim_uses_create_new` (fake file system),
`a_folder_that_cannot_be_written_stays_unclaimed` (fake file system; on Unix also a read-only
temporary folder), `our_mark_is_ours`, `another_mark_is_other`, `a_damaged_mark_is_other`, and
`the_install_id_is_never_a_plain_setting` (reads the allow-list from `models_cmd.rs` as
`src-tauri/src/approvals.rs:765-776` does); `clips_tests::no_sweep_runs_in_a_folder_another_install_owns`,
`no_sweep_runs_in_an_unclaimed_folder` and their twins for voices; VoiceSettings and VoiceView
warning tests (no warning for `unclaimed`); preview `?voicefolder=other`.

### 9.7 What this Mac cannot check, and owner steps

This Mac runs the voice test on the processor with a small model and the owner mark with two temp
folders; it cannot give the PC's numbers or two real installs on a synced folder. Owner steps:

1. PC: `cargo test -p runtime --test voice_speed -- --ignored --nocapture` with `VOICE_DEVICE=Vulkan0`,
   then `none` with `VOICE_THREADS=4,6,8,12`, for Kokoro, Soprano, Qwen3-TTS and Chatterbox Turbo;
   numbers into `d8-voice-speed.md`.
2. M5: the same with `VOICE_DEVICE=MTL0`, then `none` with `VOICE_THREADS=2,4,6`.
3. PC and M5: read Talk's wait from the Diagnostics line with Qwen 3.5 9B and Qwen 3.8 27B as the
   chat model.
4. Set two user accounts on one computer (or the PC and the Mac through a synced folder) to use
   the same Voice folder. The install that comes second must show the warning, and after both
   restart, every clip the first one made must still be there.

### 9.8 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D8.1a voice speed test and page | T2 builder | S | 1.5 | - | yes |
| D8.1b Talk timings in Diagnostics | T2 builder | M | 2.5 | - (Talk and Settings tasks outside) | yes |
| D8.2b the Talk mark field | T2 builder | M | 2.5 | D8.3a (F3.3, D1.4a and the Talk tasks outside) | yes |
| D8.3a the owner mark and two commands | T3 heavy-builder | L | 5 | - (A8.2 outside) | yes |
| D8.3b the warning | T2 builder | M | 2.5 | D8.3a (D9.2b outside: README) | yes |
| D8.2a apply the owner's numbers | T1 small-task | S | 1 | D8.1a, D8.2b (D1.4d, D2.2 outside) | no, his numbers |
| D8.2c slow note, only if needed | T2 builder | M | 2.5 | D8.1a, D8.2b, D8.3a | no, his numbers |

Longest chain D8.3a 5 h, D8.2b 2.5 h, D8.2c 2.5 h = 10 h; item time 12 h. Not skipped. D8.3a is
sized L: the exclusive claim with its fallback and read-back, the unclaimed state, the fake file
system, both sweeps gated, and two commands in every place of the Voice area. D8.2a's dependency
on D2.2 exists only because both edit the voice engine file; drop it if D2 is not built.

## 10. D9: Studio models that still cannot be finished or run

### 10.1 What you get

- **D9.2, now**: an Ideogram 4 download offers its second model file from the same repository, or
  lets you choose one on this computer, and checks that a chosen file really is that file.
- **D9.1a-D9.1c, D9.4-D9.9 and D9.3, after the engine update**: each family the updated engine runs
  without a new kind of input (Lumina 2; SD 1.x, SD 2.x and SDXS files without a text encoder;
  LTX-Video 0.9; Stable Video Diffusion; HunyuanVideo 1; HiDream-I1) stops saying it cannot run.

### 10.2 Today

- The second-model slot is `--uncond-diffusion-model` (`crates/models/src/sd/recipes.rs:17`, :64),
  recognised by the tensor prefix `model.diffusion_model.uncond.` (`detect.rs:217`); a slot nothing
  fills makes the plan unable to run (`setup.rs:2673`).
- The can't-run reasons (`CannotRunReason`, `crates/models/src/sd/mod.rs:30`) are mapped in
  `crates/models/src/sd/inspect.rs:360-369`; the messages are in `src-tauri/src/studio/errors.rs:1344-1347`
  and the badge words in `CANT_RUN_SHORT` (`src/lib/words.ts:3001`).
- CHANGELOG.md lists both limits (:158 Ideogram 4, :209 the families).

### 10.3 Design

- **D9.2a**: a missing model slot can carry an offer, filled from the repository listing: any file
  of the repository (it keeps the two files in one folder or in folders beside each other, as in
  `diffusion/cond/` and `diffusion/uncond/`), of the same file type as the main file, that reads as
  an Ideogram 4 transformer (its header is read remotely through `crates/models/src/sd/remote.rs`,
  as Studio already reads headers, with its size limits) and is named as the second file: its
  tensors start with `model.diffusion_model.uncond.`, or `uncond` is in its folder or file name.
  The engine adds that prefix itself when it loads the second file and the conversion it documents
  keeps the names (`layers.N...`), so a real second file very probably names its tensors bare, as
  the main file does, and no header tells the two apart: the folder and the file name decide. The
  folder nearest the main file's wins, then the precision closest to the main file. There is no
  offer where the main file is itself named as the second one or the person replaced it, and none
  for an installed model: its plan reads no repository listing, so its slot carries no offer. The
  offer is on the plan of a searched file (the model's page in Get models), before it is
  installed; D9.2b draws its Download row from the slot's offer (`PlanParts`, which both pages
  share), so the row shows there, and an installed model's files section keeps only the file
  chooser. The existing download path takes the offer. A chosen local file must read as an Ideogram
  4 transformer in either naming and must not be the model's own file, else a refusal; a bare file
  whose name does not say `uncond` is taken on the person's word, as a header cannot say.
- **D9.2b**: the Download row is drawn in `src/components/studio/PlanParts.tsx` from the missing
  slot's `offer`, so it shows on the plan `ModelDetail.tsx` asks for a searched file; the slot
  keeps *Choose a file* beside it. An installed model's files section (`ModelFilesSection.tsx`)
  gets no offer and keeps only the file chooser. The slot also arrives with `why`, the catalog's
  "can't pick it for you yet" sentence: the row hides `why` while `offer` is set (that catalog
  text is signed and is the owner's to change). The help line says how to tell the two files
  apart (the second file's name usually says `uncond`), as a bare file is taken on the person's
  word. Preview `?ideogram=1` with a mock repository holding a main and an `uncond` file. Its
  CHANGELOG line says the second file is offered when a model is opened from a search whose
  repository holds a file named `uncond`; the Ideogram 4 limit stays in Known limits, reworded:
  an installed model without its second file, or a repository with no such file, still needs
  *Choose a file*.
- **The D9 table, in three tasks** (all on the D2.3 build, all writing documents only). Checking a
  family by hand means finding its smallest usable file, downloading it into `.cache/models`
  (never `~/harnessUI`, never the live app data folder), running `sd-cli` with the recipe's
  arguments at a small size, and writing down the verdict (runs, still cannot, not recognised, or
  needs a new kind of input) with the file, the machine and the picture or the error. That is
  about an hour per family, so one task cannot hold all six:
  - **D9.1a** writes `docs/dev/0.5.0/d9-studio-models.md` with a row for every family and for
    split (sharded) GGUF files, and checks on this Mac the picture families that fit in 16 GB
    beside the running builds: Lumina 2, and SD 1.x, SD 2.x and SDXS files without a text
    encoder. Split files are recorded, not built (F-owner.md's OD-37 row).
  - **D9.1b** checks the two video families that may fit on this Mac at the smallest size and
    frame count, LTX-Video 0.9 and Stable Video Diffusion, and fills their rows; when the files do
    not fit, the row gives the owner the exact `sd-cli` command for the PC.
  - **D9.1c** writes `docs/dev/0.5.0/d9-owner-runs.md` for the two families that cannot fit on
    this Mac, HunyuanVideo 1 and HiDream-I1: the smallest files with their sizes (read from the
    listing, not downloaded), the sum that shows why they do not fit, the exact command, what a
    pass looks like and a result row for the owner to fill.
- **D9.4-D9.9**: one task per family, in the order the table gets its verdicts: D9.4 Lumina 2,
  D9.5 SD 1.x, 2.x and SDXS without a text encoder, D9.6 LTX-Video 0.9, D9.7 Stable Video
  Diffusion, D9.8 HunyuanVideo 1, D9.9 HiDream-I1 (D9.8 and D9.9 also wait for the owner's runs).
  If the family runs, its arm leaves the can't-run mapping (a `CannotRunReason` variant stays while
  another file uses it, and its serde name stays so rows older versions stored still read), its
  recipe and companions are added, tests show it sets up and runs, and one CHANGELOG line moves
  from Known limits to Added. HiDream-I1 is not recognised today (only `HidreamO1`,
  `crates/models/src/sd/detect.rs:85`), so D9.9 recognises it first. If the table says a family
  still cannot run, the main session closes its task without a build. None of these tasks edits
  the D9 documents.
- **D9.3**: ARCHITECTURE.md 7.1 gets the step "re-check the can't-run list" in the Studio bump
  paragraph, the owner's results are copied into the table, and the 0.5.0 CHANGELOG list matches
  what now runs.

### 10.4 D9 words

| Where | Text |
|---|---|
| Row title | Ideogram 4's second file |
| Help | Ideogram 4 makes pictures from two model files. The second one comes from the same place as the first. |
| Download button | Download {name} ({size}) |
| Pick | Pick the file on this computer |
| Pick hint | The second file's name usually says uncond. |
| Refusal (`errors.rs`) | That file is not the second file Ideogram 4 needs. |

### 10.5 App rules, threats, decisions, tests and owner steps

- The offer reads only headers from the same repository, through the existing reader and its
  limits; the chosen local file goes through the shared path checks and the tensor check.
- **OD-37** (built: safe default): Ideogram 4's second file now, plus every family the updated
  engine runs with no new kind of input; adapters, audio-driven video and pickle files stay out,
  and split files are recorded in the table but not built (F-owner.md's OD-37 row).
- **OD-33** (safe default: no update): D9.1a-D9.1c, D9.4-D9.9 and D9.3 wait.
- Downloads for the hand checks go into `.cache/models` on this Mac; nothing is downloaded into the
  app's data folder, and the large files of D9.1c are never downloaded here.
- Tests: `sd::setup::tests::a_missing_uncond_slot_is_offered_from_the_same_repository`,
  `the_offer_prefers_the_precision_closest_to_the_main_file`,
  `the_offer_follows_the_layout_of_a_public_repository`,
  `the_offer_prefers_the_nearest_folder_then_the_nearest_precision`,
  `studio::import::tests::a_chosen_second_file_must_have_the_uncond_tensors`, the existing
  `a_slot_nothing_can_fill_is_missing_and_the_plan_cannot_run`; a PlanParts test (an offered slot
  shows Download and *Choose a file* and not `why`) and a ModelDetail test (a searched Ideogram 4
  file's plan shows the row); per-family
  "no longer refused" and "the plan can run" tests; the docs test for the bump step.
- Owner steps: on the PC, download an Ideogram 4 GGUF in Studio, accept the second file it offers
  and make one picture. After D9.1c, follow `d9-owner-runs.md` on the PC for HunyuanVideo 1 and
  HiDream-I1 and fill its result rows (and any row D9.1b handed over); D9.8 and D9.9 wait for them.

### 10.6 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| D9.2a the offer and the import check | T2 builder | M | 2.5 | - | yes |
| D9.2b the row | T2 builder | M | 2.5 | D9.2a (D6.1, B13.1 outside) | yes |
| D9.1a the table; picture families on this Mac; split files | T2 builder | M | 2.5 | - (D2.3 outside) | no, OD-33 |
| D9.1c the owner's run sheet (HunyuanVideo 1, HiDream-I1) | T2 builder | S | 1.5 | - (D2.3 outside) | no, OD-33 |
| D9.1b video families on this Mac (LTX-Video 0.9, SVD) | T2 builder | M | 2.5 | D9.1a | no, OD-33 |
| D9.4 Lumina 2 | T2 builder | M | 2.5 | D9.1a, D9.2a | no, OD-33 |
| D9.5 SD 1.x, 2.x, SDXS without a text encoder | T2 builder | M | 2.5 | D9.4 | no, OD-33 |
| D9.6 LTX-Video 0.9 | T2 builder | M | 2.5 | D9.5, D9.1b | no, OD-33 |
| D9.7 Stable Video Diffusion | T2 builder | M | 2.5 | D9.6 | no, OD-33 |
| D9.8 HunyuanVideo 1 | T2 builder | M | 2.5 | D9.7, D9.1c | no, OD-33 and his runs |
| D9.9 HiDream-I1 | T2 builder | M | 2.5 | D9.8 | no, OD-33 and his runs |
| D9.3 the bump step, the owner's results, CHANGELOG | T1 small-task | S | 1 | D9.9 | no, OD-33 |

The family tasks are chained because they edit the same files; D9.1a, D9.1b and D9.3 are chained
because they edit the table. Longest chain D9.1a 2.5 h, six families 15 h, D9.3 1 h = 18.5 h;
item time 22.2 h, under 24 hours, so not skipped. D9.1b (2.5 h after D9.1a) and D9.1c (1.5 h) run
beside the first family tasks and are not on the longest chain. Margin: 1.5 chain hours. One
family task growing from M to L would give 21 chain hours, 25.2 h, over the rule. So the main
session re-checks the item time before each family task, and a family task that finds it needs
more than one M stops without changing anything; D9.3 records that family in the table as running
but not turned on, with the reason, instead of pushing D9 past 24 hours. A family whose row says it still cannot run costs a few minutes, which
gives the margin back.

## 11. F8: measurement preparation for D1, D2 and D8

0.5.0 F8.1 writes the sheet with the baseline tables (M-A to M-F) and F8.2 applies the baseline
numbers ([design.md, Owner support](../design.md#owner-support-section-f)). This plan adds:

- **F8.4 (built now)**: three after-blocks in `docs/dev/0.5.0/measurements.md`, with a docs test
  `MeasurementsSheet.test_the_sheet_has_the_after_tables`: (1) D1 step 2: M-A and M-C with Faster
  replies on and the speed-up file, plus the `spec_speed.rs` mtp commands; (2) D2: M-A on the PC
  with Vulkan and M-D on the M5, old build then new, and the four D2.5 checks as rows, with how to
  keep a copy of the old build; (3) D8: M-E from `voice_speed.rs` per device and thread count, and
  M-F from the Diagnostics Talk line. Same "How to measure" rules as the sheet.
- **F8.5 (waits)**: when the owner's rows exist and he has answered OD-35, switch a Faster replies
  mode on by default only if the rule of section 2.10 holds (test first:
  `load_settings::tests::the_faster_replies_default_follows_the_measured_mode`), and write the
  measured numbers with machine, model and engine into CHANGELOG.md for D1 step 2 and, if built,
  D2. A number that contradicts the kit's hope is said plainly.

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| F8.4 the after-tables | T1 small-task | S | 1 | - (F8.1, D1.3, D8.1a, D8.1b, D2.1 outside) | yes |
| F8.5 apply the after-numbers | T2 builder | S | 1.5 | F8.4 (D1.5, D5.3a outside) | no, OD-35 and his numbers |

Longest chain 2.5 h; item time 3 h. Not skipped. The measuring itself is the owner's (F8.3 and the
steps in each section) and is never a task.

## 12. Order of work, the file chains, and merge notes

Built now, in order: 1000 D2.1, 1001 D1.3, 1002 D1.4a, 1003 D9.2a, 1004 D7.1, 1005 D8.1a,
1006 D8.3a, 1007 D5.2a, 1008 D3.1, 1009 D3.2a, 1010 D1.4d, 1011 D1.4b, 1012 D1.4c, 1013 D5.3a,
1014 D6.1, 1015 D6.2, 1016 D5.2b, 1017 D8.2b, 1018 D8.1b, 1019 D7.2, 1020 D9.2b, 1021 D8.3b,
1022 D1.5, 1023 D3.2b, 1024 D5.3b, 1025 D6.3, 1026 D7.3, 1027 F8.4.

Waiting, in the order they would run: 1028-1030 D2.2-D2.4, 1031-1038 D4.1-D4.7 (D4.3a and D4.3b
are two tasks), 1039 D9.1a, 1040 D9.1c, 1041 D9.1b, 1042-1047 D9.4-D9.9, 1048 D9.3, 1049 D8.2a,
1050 D8.2c, 1051 F8.5, 1052-1054 D3.3-D3.5.

Files that two of these tasks edit, chained by `depends_on` (shared files such as `words.ts`,
`ipc.ts`, `types.ts`, the command lists, `lib.rs`, `shoot.mjs`, CHANGELOG.md and ARCHITECTURE.md
need no chain):

| Files | Chain |
|---|---|
| `runtime_manager.rs`, `dto.rs`, `hub.rs`, `models_cmd.rs`, `load_settings.rs` | D5.2a, D3.2a, D1.4b, D1.4c, D5.3a, then F8.5 and D3.4 |
| `stage.rs`, `words.test.ts` | D1.4a, D1.4c |
| `catalog.rs`; `scripts/catalog_test.py` | D1.4a, D1.4d; D1.4a, D8.2b |
| `catalog/models.json` | D1.4d, D8.2a |
| `crates/store/src/chats.rs`; `chat.rs`; `turns.rs` | D3.1, D6.1, D6.2; D3.1, D6.2, D3.4; D3.1, D3.4 |
| `src/store/app.ts`; `ChatView.tsx` | D6.2, D3.2b; D3.2b, D6.3 |
| `ModelSettings.tsx`; `Installed.tsx` | D1.5, D3.2b; D5.2b, D1.5 |
| `LocalModels.tsx` | D3.2b, D5.3b, D3.5 |
| `src/store/talk.ts`; `TalkPanel.tsx` | D8.1b, D3.2b, D7.3; D8.2b, D7.3 |
| Voice DTO, contract, types, fixtures; voice prefs and clips | D8.3a, D8.2b, D8.2c; D8.3a, D8.2c |
| `crates/models/src/voice.rs`; voice `engine.rs` | D8.2b, D2.2; D2.2, D8.2a |
| `launch.rs`; `failure.rs` | D1.3, D2.2, D3.4; D1.4c, D2.2 |
| `THIRD-PARTY-NOTICES.md`, `Cargo.lock`; `crates/runtime/Cargo.toml` | D7.1, D7.2, D2.2, D2.3, D2.4, D4.6; D7.1, D7.2 |
| `sd.lock.json`, `fetch_sd.py`; `sd/args.rs` | D2.3, D4.3a; D2.3, D4.3b |
| `studio/errors.rs`, `sd/setup.rs` | D9.2a, D9.4 to D9.9 |
| `sd/inspect.rs`, `sd/detect.rs`, `sd/mod.rs`, `candidates.rs`, `companions.rs`; `sd/recipes.rs` | D9.4 to D9.9; D2.3, D9.4 to D9.9 |
| `d9-studio-models.md` | D9.1a, D9.1b, D9.3 |
| `e2e/preview/README.md` | D6.1, D9.2b, D8.3b, D1.5, D3.2b, D5.3b, D7.3, D4.5 |
| `SECURITY.md` | D8.3a, D4.3a, D4.6, D3.5 |
| `src-tauri/src/idle.rs` | D3.2a, D4.4 |
| `measurements.md` | F8.4, F8.5 |

A script over `.cache/added/engine.json` checked that every file outside the shared list that two
tasks edit is chained, directly or through other tasks.

Merge notes. The general rule for a file another plan also edits: the task that waits for the
owner, or else the one later in the build order, rebases on the one that landed.

- **Catalog sequence and signing (D1.4d, D8.2a, base F3.4).** F3.4 raises `catalog/models.json`
  to sequence 6; the release job signs the catalog file with the updater key when 0.5.0 is made
  (`ARCHITECTURE.md:1073`). Neither D1.4d nor D8.2a touches the sequence. The integrator adds
  D1.4d to F3.4's `depends_on`, so the values are in before the raise. If F3.4 lands first anyway,
  nothing more is needed while 0.5.0 is unpublished, since sequence 6 first goes out with 0.5.0
  itself (section 2.7). Only if a catalog with sequence 6 had already been published would D1.4d or
  D8.2a raise it to 7 and change F3.4's renamed sequence test.
- **Other writers of `catalog/models.json`**: Studio C7.2 and automation C17.2 (built now), and
  F3.4, C7.4, F3.8, E9.6 and C1.11 (waiting). They change different entries; whichever lands later
  rebases, and the sequence stays F3.4's alone.
- D3.1 edits `chat_export.rs`, so it follows 0.5.0 C2.1.
- **`src-tauri/src/turns.rs`**: base A2.2 (waits for OD-3) edits it, as do D3.1 (built now) and
  D3.4 (waits for OD-13b). A2.2 and D3.4 rebase on D3.1; between A2.2 and D3.4, the one that lands
  second rebases.
- **`src/store/talk.ts`**: base A8.4 (waits for its design) and the chat-ui plan's A8.4.1 edit it,
  as do D8.1b, D3.2b and D7.3 (built now). A8.4 rebases on whatever has landed; between A8.4.1 and
  the D tasks, the later one in the merged build order rebases. The D tasks keep their changes
  there small (one field or one call each).
- **D4.3a, the Mac sidecars (when built).** It adds `sd-server` as the fourth Mac `externalBin`,
  changes A11's `MacEntitlements.SIDECARS` (`scripts/docs_test.py:1997` on `claude/0.5.0` at
  `3df1512`) to four entries, and makes `SECURITY.md:815`, the `CHANGELOG.md` 0.5.0 Known limit
  on the engines beside the Mac app and `ARCHITECTURE.md` 7.12 name the four engines, all in one
  commit; F4.1 is folded into A11 and counts as done once A11 has landed. Every lane then re-runs
  `python3 scripts/fetch_sd.py macos`, or its `tauri build` misses the binary. The network-safety
  plan's E6.2a also edits `crates/runtime/src/packs.rs`; D4.3a (waiting) rebases on it.
- **`ci.yml`**: D4.7 is a workflow change on its own branch from `main`, in its own draft PR. Base
  F5.1 (built now, its own CI draft PR) and the network-safety plan's E6.7 (waits for OD-45) also
  edit it; the connect plan's CN1.17-ci and the languages plan's F7.1c edit it too but are not
  built (a skipped item and OD-11a; OD-34). D4.7 rebases on whichever of them is merged first, and
  the owner merges the CI PRs one after another.
- **`docs/dev/0.5.0/measurements.md`**: base F8.1 creates it (built), F8.2 (waits for the owner's
  baseline numbers) and the owner's F8.3 fill it. F8.4 only adds its after-blocks below the
  baseline tables and depends on F8.1; F8.2 rebases on F8.4 if F8.4 lands first, and F8.5 follows
  F8.4.
- **Studio's files.** The Studio plan already says D9.2a lands first and C9.4, C9.4i, C9.1, C9.4b
  and C13.3 rebase on it. Those Studio tasks also edit `sd/inspect.rs`, `sd/detect.rs`,
  `studio/import.rs`, `studio/errors.rs`, `sd/args.rs`, `studio/local.rs`, `prefs.rs` and
  SECURITY.md; the waiting D9.4-D9.9, D2.3, D4.3b and D4.4 rebase on whatever Studio tasks have
  landed. The Studio plan's references to "D9.4-D9.9" still mean the family tasks after this
  round's renumbering.
- **The Voice sweeps (backup-undo A1.5c).** A1.5c (built now) gives the clip and voice sweeps a
  mode and edits `voice/clips.rs`, `voice/voices.rs`, their tests and the start-up sweep calls, as
  D8.3a does. Whichever lands second rebases and keeps both: A1.5c's modes, behind D8.3a's
  ownership check, so a folder that is Other or Unclaimed is neither swept nor set aside.
- **Restore and the Voice install id (backup-undo C2.5c).** C2.5c takes from a backup only the
  settings on `models_cmd::ALLOWED` and keeps every other key as on this computer, so
  `voiceInstallId` stays each computer's own. It must stay off that list: D8.3a's
  `the_install_id_is_never_a_plain_setting` fails if anyone adds it. That test finds the list by
  the text `const ALLOWED: &[&str] = &[`, which is still there after C2.5d makes the list
  `pub(crate)`. C2.5d (built now) edits `models_cmd.rs`, as do D5.2a, D3.2a and D1.4b; the later one
  rebases.

## 13. Where the kit and today's code differ

The code wins in each case; the tasks follow the code.

- The pinned llama.cpp already supports MTP (`draft-mtp`, `-md`, the `spec_model` stage), so D1
  step 2 does not need D2.
- The pinned `sd-server` has no key or CORS flags, so D4 does need D2.
- The stored-to-history projection is `history_of` in `src-tauri/src/turns.rs:94-192`, not
  `crates/agent/src/history.rs` (which holds the `Part` enum and `normalize`).
- The app note is rendered in `crates/agent/src/turn/runner.rs:592-600` and cleaned with the
  sanitizer, not `defang_app_notes`; D3.1 keeps today's cleaning so the bytes do not change.
- The can't-run mapping is in `crates/models/src/sd/inspect.rs:360-369`, not `detect.rs`;
  `CannotRunReason` is at `sd/mod.rs:30`; `CANT_RUN_SHORT` at `words.ts:3001`.
- CHANGELOG.md's limits moved: :124 and :125 (voice), :158 (Ideogram 4), :209 (families).
- The helper is `capitalise`, not `capitalize`.
- The catalog's 27B file is `Qwen3.8-27B-UD-Q4_K_M.gguf`, not UD-Q4_K_XL.
- Catalog voices are parsed in `crates/models/src/voice.rs` (`VoiceEntry`), so the Talk mark goes
  there, not in `catalog.rs`.
- `src/lib/talk/vad.ts` does not exist yet (0.5.0 A8.2 creates it); `listener.ts` and
  `envelope.ts` do.
- The backend does not know whether Talk or the model dialog is open, so idle unload needs the new
  `keep_chat_model_awake` command.
- The kit's idle test unloads one minute after a hold drops; this plan counts the minutes again
  after the work ends, so a long agent run is not followed by an instant unload.
- The kit's engine comparison returns a bare list; this plan returns a report with the verdicts
  computed in Rust.
- Dictation's webview API is `src/lib/dictate/api.ts` with its own wire test; there is no
  dictation contract file.
- The kit's keep-ready default is 5 minutes; OD-43's safe default is Off, so it ships at 0.
- The kit's D section asks the owner before D4.3; its OD-43 row and the overview say no decision
  is needed to start. This plan follows the OD-43 row (section 5.5).
- `sd-server`'s key flags arrive with master-1206, not master-1205; D2.3 pins master-1206 or later
  if D4 is to follow.
- The kit's documents go under `docs/dev/0.6.0/` and `docs/dev/0.7.0/`; here all are under
  `docs/dev/0.5.0/`.
- `docs/SPEC.md` is the owner's spec, word for word (its first line says so), with no settings or
  speed list; the kit's "SPEC.md" doc lines are not done, and CHANGELOG.md and ARCHITECTURE.md
  carry the changes.
- Line numbers that moved and are cited above at their current place: `RECENT_MESSAGES`
  (`ChatView.tsx:238`), `RESPONSE_FORMAT` (`asr.rs:42`), `validate` (`catalog.rs:382-422`),
  `STILL_LOADING` (`ChatView.tsx:459-485`).
- The kit does not know that A11 has landed (`claude/0.5.0` at `3df1512`, carrying F4.1's tests;
  F4.1 itself is marked done inside A11): `MacEntitlements.SIDECARS` (`scripts/docs_test.py:1997`)
  and `SECURITY.md:815` name three engines, so adding `sd-server` (D4.3a) changes both, and
  `check-macos-app` (`scripts/fetch_llama.py:422-430`) reads the source build's targets, so
  `sd.lock.json` must name `sd-server` there too.
- The catalog's file record is `RepoFile { path, size, sha256 }` (`crates/models/src/files.rs:19-25`),
  so the speed-up file is checked by its path; the five Qwen entries live in four repositories.
- The kit's D8.3 does not say what a restore does with the install id. The backup-undo plan's
  restore (C2.5c) keeps every setting that is not on the set-setting allow-list as on this
  computer, so a restore never copies `voiceInstallId`.
- The kit's D section table says split GGUF files go in "only if the new engine reads them";
  F-owner.md's OD-37 row leaves them out. This plan follows the F-owner.md row: D9.1a records
  whether the new engine reads them, and nothing is built.
- The overview lists "D1.3 (MTP design)" under `designer` (`build-kit/00-OVERVIEW.md:73`) while
  the D1 table gives it T3; this plan gives it to `heavy-builder` because it changes code and runs
  the engine (section 2.3).
- The idle-unload header words and the line under the message box are this plan's own wording
  (section 4.5), not the kit's.

## 14. Owner decisions and questions

| Decision | Safe default built | Tasks it touches |
|---|---|---|
| OD-33 engine update | no update; D2.1's plan is ready to read; D1 step 2 does not wait for it | D2.2-D2.4, D4, D9.1a-D9.1c, D9.4-D9.9, D9.3 |
| OD-35 Faster replies default | off; the speed-up file only when switched on | D1.3-D1.5, F8.5 |
| OD-13a idle unload setting | the setting exists, Never by default, the header note always shows | D3.2 |
| OD-44 experimental features | idle unload ships off (Never) | D3.2 |
| OD-13b saved working memory | not built; ask before D3.3 | D3.3-D3.5 |
| OD-43 local Studio server | keep-ready Off by default; he reads D4.2's SECURITY.md paragraph | D4 |
| OD-36 shared Voice folder | warn, and skip every clean-up until a person chooses to use the folder here | D8.3 |
| OD-37 Studio families | Ideogram 4's second file plus families with no new kind of input; split files recorded, not built | D9 |

Questions for him:

1. OD-33: go for the engine update once he has read `d2-engine-update.md`? It unlocks D2, D4 and
   most of D9. D1 step 2 does not wait for this yes; it runs on the current engine.
2. OD-13b: should long chats' working memory be kept on disk (in the app's folder, up to 4 GB,
   deleted with the chat)? Asked once idle unload (D3.2) has been built and he has tried it.
3. OD-35: after his D1.6 numbers, should Faster replies with the speed-up file be on by default
   for the modes that pass the 15% rule on both computers?
4. OD-43: when D4 is built, does the SECURITY.md paragraph read right to him, and would he rather
   be asked before D4.3 as the kit's D section says? (Keep-ready stays Off until he chooses another
   default.)
5. The measurements: D1.6 on both computers, D8.1's voice tables, the Talk wait, and D2.5 if D2 is
   built.
6. After the engine update: run `d9-owner-runs.md` on the PC (HunyuanVideo 1 and HiDream-I1, and
   any video row D9.1b hands over) and fill its result rows; D9.8 and D9.9 wait for them.

## 15. Honest limits

- Every speed claim waits for the owner's numbers; timings from this Mac are taken while other
  builds run and are marked as such.
- This Mac has no Vulkan, ROCm or CUDA, no Windows packs, no second install on a synced folder and
  no real microphone check; those are the owner's steps above.
- D7 may end as a one-line "drop" after the spike, and D6.3 as "not needed"; both are the planned
  outcome when the numbers say so.
- Some D9 families may still not run after the update; their tasks are then closed and the table
  says why.
- D9 has 1.5 chain hours to spare and D4 has 2.5: one family task in D9 needing more than an M, or
  two D4 tasks growing a size, would cross 24 hours. The answer is in sections 10.6 and 5.8.
- D4, most of D9 and D2's bumps are planned in full but not built until OD-33 is answered.
- The Voice owner mark cannot protect a folder from an older install that still sweeps. A data
  folder copied by hand to a second computer shares its install id (a restore does not, C2.5c).
  On a folder synced between two computers the exclusive create only works on each computer; the
  sync program decides which mark survives and the read-back at the next start finds out.
- D1 step 2 needs 0.5.0 D1.1's switch; if D1.1 is left out for lack of gain, step 2 is left out too.
