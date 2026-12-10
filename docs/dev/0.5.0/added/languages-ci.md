# Added to 0.5.0: the app in other languages, tests of the real window, catalog and engine checks in CI, and the owner's remaining CI and signing steps

- Task: PLAN-languages-ci | T3 | designer | opus | mode: DESIGN ONLY (revised after the first review)
- Written: 2026-12-10, on `claude/0.5.0-plan` at `18d896e` (the same commit as `claude/0.5.0`).
  Every "today" line below cites that commit and was checked by reading the file.
- Items: C22 (split into its preparation and its languages), E7.1-E7.3, E8.1-E8.2, F5's E7 and
  E8 job drafts, F7 (nothing built), and the owner's steps before the release (F2's second pass,
  F4's Developer ID and Windows signing). E7.4 and E8.3 are already in 0.5.0
  ([design.md, E7.4](../design.md#e74-the-checklist-kept-by-hand),
  [design.md, E8.3](../design.md#e83-the-old-browser-line-in-settings--browser)).
- The owner wants the whole kit shipped as one release, so everything planned here is part of
  0.5.0. These notes replace the E7.1-E7.3, E8.1-E8.2, F4.5, F5.4 and "F7's drop" entries of
  [design.md, Not in 0.5.0](../design.md#not-in-050).
- Tasks: `.cache/added/languages-ci.json` (48 entries, orders 1000-1600).
- Kit text: `build-kit/sections/C2-more-features.md` (C22), `build-kit/sections/E-reliability-safety.md`
  (E7, E8), `build-kit/sections/F-owner.md` (F2, F4, F5, F7 and rows OD-1, OD-2, OD-29, OD-34,
  OD-45).

## 1. Summary and shared rules

### 1.1 What is planned

| Item | Tasks | Longest chain inside the item | Item time (x 1.2) | Gate | Built now |
|---|---|---|---|---|---|
| C22 preparation (C22.1-C22.3, C22.6) | 19 | C22.2a 2.5 h (beside C22.3 2.5 h), C22.2b1-b14 14 x 1 h, C22.6b 1.5 h = 18 h | 21.6 h | safe default (OD-29: preparation only) | 19 of 19 |
| C22 languages (C22.4, C22.5, C22.7) | 7 | C22.4a 5 h, C22.5a 5 h, C22.5b 5 h, C22.7 2.5 h = 17.5 h | 21.0 h | ask before starting (OD-29) | 0 of 7 |
| E7.1-E7.3 (the real window in CI) | 6 | E7.1a 2.5 h, E7.2 3 h, E7.2-ci 3 h, E7.3-ci 2 h, E7.5 1 h = 11.5 h (when every job gets a yes) | 13.8 h | app parts: none; workflow parts: owner yes (OD-45) | 2 of 6 |
| E8.1-E8.2 (catalog shapes and engine coverage) | 6 | E8.1a 2.5 h, E8.2 3 h, E8.2-ci 3 h, E8.4 1 h = 9.5 h | 11.4 h | app parts: none; workflow parts: owner yes (OD-45) | 3 of 6 |
| F5's E7 and E8 job drafts | (the five `-ci` tasks above) | - | - | owner yes (OD-45) | - |
| F7 (Intel Macs) | 4, none built | F7.1a or F7.1c 3 h, F7.1b 1.5 h = 4.5 h | 5.4 h | not built (OD-34 = keep) | 0 of 4 |
| F2 second pass | 3 | F2.5a 1 h, F2.5b 2.5 h, F2.6 1.5 h = 5 h | 6.0 h | F2.5b runs after the last lane; F2.6 waits for the owner's answers | 1 of 3 |
| F4 rest (Developer ID, Windows signing) | 3 | F4.5b 4.5 h, F4.5c 1 h = 5.5 h | 6.6 h | owner yes (OD-1) | 0 of 3 |

No item is over 24 hours, so nothing is skipped for time. The C22 preparation is the closest
(21.6 h); its estimate follows the counted strays (section 2.2), not a guess. C22 is split in two
items because the kit itself separates them (overview part (c), "Later": the preparation "can start
any time, needs no decision"; the languages wait on OD-29), and a decision gate stands between them.
Taken as one item, C22's chain (18 h of preparation and 17.5 h of languages, with C22.4a after the
last batch) would be 35.5 h x 1.2 = 42.6 h; split, each half is under 24 hours. If the main session
prefers to count C22 as one item, the languages half is the part to skip for time (it is gated
anyway), and the preparation is still built.

Estimates use the brief's anchors: T1 S 1 h; T2 S 1.5 h; T2 M 2.5 h; T3 M 3 h; T3 L 5 h; T4 S 3 h;
T4 M 4.5 h. One task (E7.3-ci) is "T3 S", for which there is no anchor; it is counted at 2 h,
between T2 S and T3 M.

### 1.2 Rules for every task here

- App tasks go on lanes cut from `claude/0.5.0`; the main session folds them in. Commits start
  with the task id. Tasks marked `where: ci` go on their own branch from `main`
  (`claude/0.5.0-ci-e2e`, `claude/0.5.0-ci-catalog`, `claude/0.5.0-ci-engine-coverage`,
  `claude/0.5.0-ci-winsign`, and `claude/0.5.0-ci-apple-silicon` if F7's drop is ever chosen),
  each with its own draft PR, and never on the release branch.
- Nothing here starts a workflow run, merges, tags or pushes to main. A workflow file is never
  written to a branch before the owner says yes to that job (OD-45), because a draft pull request
  that adds a `pull_request` workflow runs it at once. The merge order is in section 8.3.
- Words go in `src/lib/words.ts` in a block commented with the release and item. The C22
  preparation moves existing English into words.ts unchanged; it adds no new sentence. Only one
  moved string holds "Ctrl+" today: `src/components/PermissionsSettings.tsx:120`, a note on the
  format of a Windows key setting, which is not a shortcut; it is written "Control+Alt", as the
  sentence before it already does (C22.2b2). The other two "Ctrl+" hits (`MicButton.tsx:10`,
  `voice/Composer.tsx:33`) are comments.
- Nothing here adds a network call to the app, a listener, an account or telemetry. The two new
  scripts that reach the internet (`catalog_test.py --shapes-only` and `engine_coverage.py`) are
  developer scripts run by hand or on GitHub's machines; they are never part of the app.
- New Python tests run locally in the Python block of the checks. CI runs only the script tests
  that `ci.yml` names (`.github/workflows/ci.yml:83-102`), so the new ones join CI only through the
  owner's workflow PRs (sections 4.6 and 5.6).
- Never run the dev app against the installed app's data folder; nothing here starts the app on
  this Mac.

## 2. C22 preparation: one place for words, dates and numbers, and a test language

### 2.1 What the person gets

Nothing new to look at, by design. In English the app reads the same as before. What changes:
dates and numbers are written by one rule on every screen (today half the screens use the
computer's region and half force American English), and the screens are checked in a fake
"long-word" language so that a real translation later will not cut words off at 720x480.

### 2.2 Today

- Words: `src/lib/words.ts` is 4,136 lines with 201 exports: 88 word objects (87 of them closed
  with `} as const`, so their members have string-literal types), 87 top-level functions and four
  top-level string constants (`TOO_LARGE_QUESTION` :707, `CUSTOM_PLACEMENT_HELP` :882,
  `REGIONAL_USE` :2487, `DOWNLOAD_VOICE_KIND` :3235). Some functions return values that are not
  words: `stepDownAction` (:137) returns `"reload" | "settings" | null`, `aboutWords` returns a
  number, `article` (:306) returns `"a" | "an"`. About 124 non-test files import it.
- Words still written inside components. **How the count was made:** a small Node script with the
  TypeScript compiler API, run over the 162 non-test `.tsx` files under `src/components/` (the
  `studio/fixtures/` folder skipped), applying exactly C22.2a's rule (2.3): JSX text holding a
  letter after trimming, plus string literals and template-literal text parts given to `title`,
  `aria-label`, `aria-description`, `placeholder`, `alt` and `label`, minus C22.2a's allow list. It
  finds **880 strays on 840 lines in 63 files**. Per file: SettingsDialog 59, models/Compare 39,
  workbench/ArtifactsTab 39, McpSettings 35, settings/OtherApps 34, workbench/TaskTab 33,
  ToolsPanel 32, evals/Benchmarks 32, PermissionsSettings 31, settings/Reverse 31,
  settings/Endpoints 28, SkillsSettings 27, ChatView 22, context/ContextInspector 22,
  BrowserSettings 21, context/PinnedList 21, models/Installed 21, MessageItem 20, SearchSettings 20,
  RuntimeIndicator 18, Sidebar 17, ModelSettings 16, models/RepoDetail 16, workbench/SourcesTab 16,
  ToolCallCard 15, ComputerSettings 14, GitSettings 14, settings/LocalModels 14, Composer 13,
  FolderChip 13, evals/ModelCheck 13, BackendDownloads 11, models/Browse 11, Welcome 10, and 29
  files with 1 to 7 each (listed in the batch table in 2.3). The folders `studio/`, `voice/` and
  `talk/` have none. C22.2a's baseline script repeats the count on the release branch tip; the
  batches are sized from these numbers.
  Examples the kit names are still there: the Thinking button's titles at
  `src/components/ChatView.tsx:677-683` and "Save as new version" / "Discard changes" at
  `src/components/workbench/ArtifactsTab.tsx:585` and `:593`. Template strings inside attributes
  also hold words (`aria-label={\`Thinking ${...}\`}`, ChatView.tsx:677).
- People-facing English outside components, which a test over `src/components` does not see:
  `src/store/app.ts:162-172` (the four compaction notes), `:195-196` (the "Something went wrong."
  fallback), `:213` (`CONTINUE_MESSAGE`), `:449-450` (the step-limit next steps);
  `src/store/compare.ts:18`; `src/store/modelChange.ts:125-128`, `:141-142` (button labels);
  `src/lib/abilities.ts:63`, `:288-296` (license names), `:333`; `src/lib/format.ts:16-38`
  ("params", "min left", the day-group headings); `src/lib/modelName.ts:50`. The full list, with
  what is not shown, is under C22.2b14 below.
- Numbers and dates, two rules side by side:
  - forced American English: `src/lib/abilities.ts:259`, `src/lib/words.ts:167`, `:3386`, `:3390`,
    `ChatView.tsx:145`, `UsageLine.tsx:95`, `settings/OtherApps.tsx:621`, `settings/Reverse.tsx:80`,
    `context/ContextInspector.tsx:13`, `context/PinnedList.tsx:14`, `models/Compare.tsx:229`;
  - the computer's region (no locale given): `PermissionsSettings.tsx:352`, `ToolsPanel.tsx:376`,
    `ToolCallCard.tsx:163`, `:323`, `ChatView.tsx:164`, `settings/Endpoints.tsx:202`, `:327`, `:334`,
    `:425`, `artifacts/when.ts:11`, `evals/Benchmarks.tsx:20`, `:68`, `:80`, `evals/ModelCheck.tsx:129`,
    `workbench/SourcesTab.tsx:10`, `task/TaskParts.tsx:60`;
  - language names in English: `abilities.ts:315`, `voice/ModelSheet.tsx:36`, `voice/VoicesList.tsx:27`.
  - `studio/middleCut.ts:26` uses `Intl.Segmenter`, which only splits text; it is not formatting.
  - Durations are words, not formats: `formatEta` (`src/lib/format.ts:23-29`) writes "3 min left".
- Screenshots come from the preview harness: `e2e/preview/vite.config.ts` serves the real `src/`
  with a mocked backend; `e2e/preview/shoot.mjs` shoots named screens at 1200x800, 1024x768 and
  720x480 (`:653-654`). The harness never reaches the app's build (vite.config.ts comment, :1-5).
- Vitest reads only `src/**/*.test.{ts,tsx}` (`vite.config.ts:41`).

### 2.3 Design

**C22.1, the languages design (T4, design only).** Written now, so the gated languages half has a
decided plan the day the owner answers OD-29. File: `docs/dev/0.5.0/c22-languages.md` (new). It
decides, with measurements:
1. How words.ts is split into words and logic. The 87 functions are sorted into "words" (return
   text a person reads) and "logic" (return codes, numbers or articles used in code); logic moves
   to `src/lib/wordsLogic.ts` (new) in C22.4a so a language file holds words only.
2. How components read the chosen language: (a) a `useWords()` zustand selector, which touches
   about 124 importing files, or (b) the named imports kept, with a module that re-exports the
   chosen language's objects and a reload when the language changes. Measure both: `npm run build`
   with one copied language added, the main chunk's size, a lazy chunk per language through
   `import()`, and the number of files each would touch. Pick one, write why, and give C22.4a's
   estimate from that count (5 h assumes (b); (a) may need a second task).
3. The plural helper `plural(n, { one, other, few?, many? })` over `Intl.PluralRules`.
4. Rust messages, fixed here so the languages half can be enforced by the compiler (section 3.2
   has the detail): `AppError` already has a category `code` (`src-tauri/src/error.rs:9-14`),
   shared by many messages (`"bad_request"`), so it cannot key a translation. Every
   message-bearing constructor gets a **required** message key (`&'static str`, for example
   `studio.mask_needs_picture`) and `params` (a JSON map) next to the English `message` and
   `next_step`; the old `AppError::new`, `bad_request` and `not_found` are marked deprecated, so
   `cargo clippy -D warnings` rejects any construction without a key. `not_found` takes a thing
   from a small enum instead of an English noun. `internal()` keeps one fixed key. The webview
   shows the language's words for the key, or the English text when it has none. Errors already
   stored in chats carry no key and stay English. The design writes the full count of
   constructors (outside studio, voice and dictate on `18d896e`: `new` 111, `bad_request` 87,
   `not_found` 39, `internal` 55, a few struct literals).
5. How Rust learns the language for system notices (`src-tauri/src/attention.rs:20-27`): the
   `language` setting read when a notice is sent (no restart). For "Same as this computer" Rust
   needs the system language: either the webview writes the resolved code it reads from
   `navigator.languages`, or a small crate reads it. A new dependency needs `cargo deny check` and
   `notices.py`; the design picks and says why.
6. It confirms the two stray-word allow lists (C22.2a for components, C22.2b14 for `src/store`
   and `src/lib`) and decides whether durations need a `formatDuration` over
   `Intl.DurationFormat` or stay as language-file functions (`formatEta`, `src/lib/format.ts:23-29`).
7. The e2e scenarios wait for English text (`e2e/m1_chat.py` `wait_text("Welcome to")`): they must
   pin the language to English when they start.
It must not change what sections 2.3 (C22.2a, C22.2b14, C22.3, C22.6) decides below; it builds
on them.

**C22.2a, the stray-words test (T2).** `src/lib/noStrayWords.test.ts` (new) reads every
`src/components/**/*.tsx` that is not a test or fixture (`src/components/studio/fixtures/` is
skipped) with the TypeScript compiler API (`typescript` is already a dev dependency,
package.json:52) and collects:
- JSX text with at least one letter, after trimming;
- string literals, and the text parts of template literals, given to `title`, `aria-label`,
  `aria-description`, `placeholder`, `alt` and `label` props.
It skips the allow list in the test: brand and product names (harnessUI, Hugging Face, llama.cpp,
GGUF, MCP, OpenRouter, ROCm, Vulkan, CUDA, Metal, WebP, PNG, JPEG), key names and symbols (Enter,
Esc, Shift, Tab, ⌘, arrows), units alone (GB, MB, KB, ms) and text with no letter. The baseline
`src/lib/noStrayWords.baseline.json` (new) maps each file to its count of strays. The test fails
when a file not in the baseline has a stray, and when a file's count is above its baseline; the
message names the file and the text and says to put the words in `src/lib/words.ts`. A count
**below** the baseline does not fail: many other lanes edit these components (2.7 lists how many),
and a lane that happens to remove some English must not have to edit the baseline file, which
would make every such lane conflict. Each batch proves its own work by removing its files from
the baseline (the test then needs them at zero). The baseline is made by a helper
`node scripts/stray_words_baseline.mjs` (new), which also prints the totals; it is rerun on the
release branch tip just before the fold-in and the totals go in the PR. ARCHITECTURE.md 14 gets
one sentence on the rule. C22.2a has no dependency and is folded in early, so lanes rebased after
it already meet the test; a lane that adds English to a component fails it and moves the words,
as the project rules already ask.

**C22.2b1-b13, moving the words out of components (T1, thirteen batches).** Each batch moves the
strays of its files into words.ts, in a block commented `// 0.5.0 (C22.2b<n>): <screen>` (or into
the existing block of that screen), with the English unchanged, and removes its files from the
baseline. Before and after screenshots of each touched screen must show no change (apart from the
one "Control+Alt" line in b2). Batches hold 75 strays or fewer, so one small-task run can do one:

| Batch | Files (strays on 18d896e) | Strays | Screens shot |
|---|---|---|---|
| b1 | SettingsDialog 59, settings/SameCallLimit 3, UpdateBox 6 | 68 | Settings → General, the update box |
| b2 | PermissionsSettings 31, BrowserSettings 21, ComputerSettings 14 | 66 | Settings → Permissions, Browser, Computer use |
| b3 | McpSettings 35, GitSettings 14, SearchSettings 20 | 69 | Settings → MCP, Git, Search |
| b4 | SkillsSettings 27, settings/Endpoints 28, settings/LocalModels 14 | 69 | Settings → Skills, Endpoints, Local models |
| b5 | settings/OtherApps 34, settings/Reverse 31, AppNotices 2, CloudMark 1 | 68 | Settings → Other apps, Reverse; a notice; a cloud model's mark |
| b6 | ModelSettings 16, BackendDownloads 11, RuntimeIndicator 18, FineControl 3, ModelPicker 7, ModelsDialog 7, OffloadPicture 1 | 63 | Settings → Model, runtime indicator, model picker, Models dialog, Fine control |
| b7 | evals/Benchmarks 32, evals/ModelCheck 13, evals/shared 4, context/ContextInspector 22 | 71 | Benchmarks, Model check, context inspector |
| b8 | context/PinnedList 21, models/Compare 39, models/ImageFile 1, models/Downloads 4 | 65 | pinned list, Models → Compare, Downloads |
| b9 | models/Installed 21, models/Browse 11, models/RepoDetail 16, Welcome 10, FirstRun 7 | 65 | Installed, Browse, a repository, Welcome, first run |
| b10 | workbench/ArtifactsTab 39, workbench/SourcesTab 16, Workbench 4, sources/SearchHits 2, artifacts/ArtifactCardExtra 2, artifacts/ProblemList 2 | 65 | Workbench → Artifacts, Sources |
| b11 | workbench/TaskTab 33, task/TaskFacts 6, task/TaskEditors 7, task/ClearTaskDialog 4, task/TaskParts 2, Sidebar 17 | 69 | Workbench → Task, clear-task dialog, sidebar |
| b12 | ChatView 22, MessageItem 20, Composer 13, ToolCallCard 15 | 70 | chat, composer, a tool call card |
| b13 | every component file still in the baseline; on 18d896e: ToolsPanel 32, FolderChip 13, Markdown 7, SystemPromptDialog 6, ShortcutsDialog 4, ApprovalCard 4, UsageLine 2, ErrorBanner 1, MemoryErrorActions 1, MentionPicker 1, AllowAllButton 1 | 72 | tools panel, folder chip, dialogs, approval card, usage line, error banner |

Totals: 880 strays in 63 files, all in a batch. All batches edit the baseline file, so they run
one after another. Each batch also depends on every **built** task in the other plans and in
`tasks-all.json` that lists one of its files (b1: 17 tasks, such as E1.2, C2.2, C2.6, D8.1b,
B16.1-B16.3, E6.4; b12: 38 chat-screen tasks, such as B2.1, B3.4, B4.3, B12, B21.1, B7.1-B7.3;
the JSON lists each set), so a batch runs after the work on its files and does not fight it.
Gated tasks on the same files (for example CN1.10, E2.6, E3.5) are not in `depends_on`; if the
owner approves one later, it rebases on the batch. After b13 no component file is in the
baseline.

**C22.2b14, the English outside components (T1).** The stray test gains a second check,
`it("no store or lib file holds user-facing text outside words.ts")`, over `src/store/*.ts` and
`src/lib/**/*.ts` (not tests, not words.ts, i18n.ts, pseudo.ts or `src/lib/testing/`): string
literals and template text that start with an upper-case letter and hold a space, and the returns
of `dayGroup`, except arguments of `console.*` and of `new Error`, `TypeError` and `DOMException`,
and a named allow list. Every string, and whether a person sees it:

| Where | String | Shown? | What happens |
|---|---|---|---|
| `src/store/app.ts:162-172` | the four compaction notes ("Older tool results were shortened to make room." ...) | yes, as chat notes | moved |
| `src/store/app.ts:177-179` | `SUMMARISING_NOTE`, `SUMMARY_FAILED_NOTE` | yes, but they are copies of the Rust loop's notes (`agent::turn`), matched by text | allow-listed; translated with the Rust side in C22.5 |
| `src/store/app.ts:195-196` | "Something went wrong." and its next step | yes, in the error banner | moved |
| `src/store/app.ts:213` | `CONTINUE_MESSAGE` | yes, as the person's own message (and sent to the model) | moved |
| `src/store/app.ts:449-450` | the step-limit next steps | yes | moved |
| `src/store/compare.ts:18` | `COMPARE_FULL` | yes | moved |
| `src/store/modelChange.ts:125-128`, `:141-142` | Cancel, Restart when it ends, Stop and restart, Load anyway | yes, as buttons | moved |
| `src/lib/abilities.ts:63`, `:288-296`, `:333` | "Good at ...", license names, "Many languages" | yes | moved |
| `src/lib/format.ts:16-29` | "params", "s left", "min left", "h left" | yes | moved (the functions become word functions) |
| `src/lib/format.ts:32-38` | Today, Yesterday, This week, Earlier | yes, as sidebar headings | codes kept for grouping; words mapped where shown |
| `src/lib/modelName.ts:50` | "Local model" | yes | moved |
| `src/lib/crash.ts:68` | "Unknown error" | no, bug-report details | allow-listed |
| `src/lib/dictate/recorder.ts:147` | the abort reason | no | skipped (DOMException) |
| `src/lib/trustedTypes.ts:34`, `src/lib/testing/` | thrown developer errors | no | skipped |
| `src/store/studio.ts` and others | `console.warn` texts | no | skipped |

`src/lib/replyChanges.ts` holds English only in comments; nothing moves. Once b14 is merged the
baseline is empty: the file is deleted and the test is plain. Shots: a compaction note, the
step-limit notice, the sidebar's day groups, Compare when full, the model-change question and a
download with its time left, before and after.

**C22.3, one rule for dates and numbers (T2).** `src/lib/i18n.ts` (new):
- `formatLocale()`: the locale every format uses. Until a language is chosen (C22.4) the app is in
  English, so it is `navigator.languages[0]` when that is an English variant (`en-GB` keeps day
  first), else `en-US`. C22.4 later returns the chosen language's locale.
- `formatNumber(n, options?)`, `formatDate(value, style)` with style `"date" | "dateTime" |
  "time"`, and `languageName(code)` (from `Intl.DisplayNames` in `formatLocale()`; `null` when
  unknown, as `abilities.ts:310-320` does today).
- A test-only `setFormatLocaleForTests(locale | null)`.
Every call site in 2.2 uses them (`abilities.ts:259`, `:315` included), with the same options they
pass today (`dateStyle: "medium", timeStyle: "short"` in SourcesTab and TaskParts; `year, month:
"short", day` in artifacts/when.ts). A guard test fails when any file in `src/` other than i18n.ts
calls `toLocaleString`, `toLocaleDateString`, `toLocaleTimeString`, or makes an `Intl.NumberFormat`,
`Intl.DateTimeFormat`, `Intl.DisplayNames` or `Intl.RelativeTimeFormat` (Intl.Segmenter is allowed).
For a person on an American-English computer nothing changes. On a computer set to another region,
the dates that followed that region now read in English, like the rest of the app; the CHANGELOG
says so. No `formatDuration` is built (section 9, point 15). C22.3 edits about 20 component files
that 45 other built tasks also edit (ChatView alone: B20.3, A3.2, A5, B2.1, B3.4, B12, B21.1,
B7.1, ...), so it depends on all 45 and runs late; the batches come after it.

**C22.6a, the test language (T2).** `src/lib/pseudo.ts` (new): `pseudoText(s)` swaps each Latin
letter for an accented look-alike (a to á, e to é, ...), makes the text 35% longer with "~" and
wraps it in "⟦ ⟧", so a cut-off end shows at once; numbers, spaces and emoji stay. `pseudoWords(value)`
applies it through a word object, and wraps word functions so their result is changed. The preview
harness gets a Vite plugin in `e2e/preview/vite.config.ts`: with `PREVIEW_LANG=xx` set when the
server starts, every import of `src/lib/words` (from any file except the generated module) resolves
to a virtual module that re-exports each words.ts export, the words through `pseudoWords` and the
rest unchanged.

Which exports are words is decided by `e2e/preview/pseudoExports.ts` (new) with the TypeScript
checker, **by kind of export**, because "type exactly `string`" alone would select almost nothing
(the word objects are `as const`, so their members have string-literal types) and "any string-like
type" would also take logic:
- an exported `as const` object: its members whose type is `string` or a string literal (walked
  into nested objects), and its function members whose return type is exactly `string`;
- a top-level function: a word only when its return type is exactly `string`, not a literal type
  and not a union, so `stepDownAction` (words.ts:137, `"reload" | "settings" | null`) and `article`
  (words.ts:306, `"a" | "an"`) pass unchanged, and so do number functions such as `aboutWords`;
- a top-level string constant: only the four named in a short list in the module
  (`TOO_LARGE_QUESTION`, `CUSTOM_PLACEMENT_HELP`, `REGIONAL_USE`, `DOWNLOAD_VOICE_KIND`); a test
  checks the list against words.ts so a fifth one is noticed.
The list is cached by words.ts's hash. A vitest test (`src/lib/pseudoExports.test.ts`, which imports
the module from `e2e/preview/`, since vitest reads tests only under `src/`) runs the detection over a
fixture module `src/lib/testing/pseudoFixture.ts` holding one of each kind, plus copies of
`stepDownAction` and `article`, so a wrong rule fails in the unit test, not in the screenshots.

Nothing of this reaches the app's own build or the release: the switch lives in the preview
harness, not in a debug build of the app (a change from the kit's wording, section 9 point 13).
`shoot.mjs` gains `--lang xx`, which checks that the page reports the test language (the page sets
`document.documentElement.lang = "xx"`) and writes to `.cache/preview/xx/`. New screens: `ps-chat`,
`ps-studio`, `ps-voice`, `ps-settings` at the three sizes, light and dark. `e2e/preview/README.md`
documents the flag. Rust messages (errors) stay English in this mode; that is expected. No other
plan edits `e2e/preview/vite.config.ts`; the README is a shared document where each task adds its
own lines.

**C22.6b, fixing what overflows (T2).** Shoot the four screens in the test language at 720x480
(and the other two sizes), list every cut-off or overlapping text, and fix each with layout only
(wrapping, `min-width: 0`, truncation with a title where a name may be long), one commit per fix,
with before and after shots in English and in the test language. Runs after b14 (it may touch the
same components).

### 2.4 Words, screens, rules

- Words: none new. Moved words keep their English (apart from the one "Control+Alt" line).
- Screens: no visible change in English at 1200x800, 1024x768 or 720x480, light or dark (each
  batch proves it with before and after shots). New preview screens `ps-chat`, `ps-studio`,
  `ps-voice`, `ps-settings` (test language only).
- App rules: nothing is sent anywhere; no setting, no storage, no network.
- Decision: OD-29, safe default "preparation only; no translation". Built now.

### 2.5 Tests (written first)

- `src/lib/noStrayWords.test.ts`: `it("no component holds user-facing text outside words.ts")`,
  `it("a file's strays never go above its baseline")`; from b14,
  `it("no store or lib file holds user-facing text outside words.ts")`.
- `src/lib/i18n.test.ts`: `it("formats numbers and dates in the chosen language")` (de-DE set for
  the test: `1.234`), `it("English is the default")`, `it("keeps an English region such as en-GB")`,
  `it("no file formats numbers or dates outside i18n.ts")`.
- `src/lib/pseudo.test.ts`: `it("makes every word longer and accented")`, `it("keeps numbers")`,
  `it("leaves logic functions alone")`.
- `src/lib/pseudoExports.test.ts`: `it("detects words by kind")` over the fixture module.
- Each batch: the stray test turns green for its files; before and after shots show no change.

### 2.6 What this Mac cannot check

Nothing essential: all of it runs in vitest and the preview harness. A real computer set to German
regional formats is the owner's hand check (the app stays English, with English dates).

### 2.7 Tasks

| Id | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|
| C22.1 languages design | T4 (design only) | S | 3 | - |
| C22.2a stray-words test and baseline | T2 | M | 2.5 | - |
| C22.3 i18n.ts and every format call | T2 | M | 2.5 | 45 built tasks that edit its files (listed in the JSON) |
| C22.6a test language in the preview | T2 | M | 2.5 | - |
| C22.2b1 to C22.2b13 | T1 | S each | 1 each | the previous batch (b1: C22.2a and C22.3), plus the built tasks that edit the batch's files |
| C22.2b14 English in src/store and src/lib | T1 | S | 1 | C22.2b13, plus the built tasks that edit its files (A6, A7.2, B13.1, B13.3, B13.4, D3.2b, D6.2, C14.5) |
| C22.6b overflow fixes | T2 | S | 1.5 | C22.6a, C22.2b14 |

Chain: C22.2a (or C22.3) 2.5 + b1-b14 14 + C22.6b 1.5 = 18 h; x 1.2 = 21.6 h. Not skipped. The
batches wait on many tasks outside the item; by the brief's rule those waits do not count.

## 3. C22 languages (wait for OD-29)

### 3.1 What the person gets

Settings → Language lists English and the languages the owner chooses, with "Same as this
computer" first and chosen by default. Every screen, error and system notice then reads in that
language; a word not translated yet shows in English, never as a key name.

### 3.2 Design (from C22.1's decisions; outline here)

- **C22.4a (T3).** Words and logic split (`src/lib/wordsLogic.ts`); `src/lib/words/<code>.ts` per
  language typed from English so a missing word is a type error; the reading mechanism C22.1 chose;
  `plural()` in i18n.ts; `formatLocale()` follows the language; `src/lib/words/parity.test.ts`.
  It also keeps the test language working: `e2e/preview/vite.config.ts` and
  `e2e/preview/pseudoExports.ts` intercept `src/lib/words` and read its exports by kind, so the
  split must update them (it depends on C22.6a, and `shoot.mjs --lang xx` must still show the test
  language). Its 5 h assume C22.1 picks the re-export mechanism; it is re-estimated from C22.1's
  measured file count before it starts.
- **C22.4b (T2).** `src/components/settings/LanguageSettings.tsx` (new) in Settings; the `language`
  setting (`"system"` or a code) through the existing `set_setting` (validated next to the other
  keys, `src-tauri/src/models_cmd.rs:678-693`); no new Tauri command. The e2e scenarios set
  `language` to `en` at start.
- **C22.5a (T3, L).** In `src-tauri/src/error.rs`: `AppError` gains `key` (`&'static str`) and
  `params` (`serde_json::Map`); keyed constructors take the key as a required first argument
  (`AppError::keyed(key, code, message, next_step, details)`, `AppError::bad_request_keyed(key,
  message)`, `AppError::not_found_of(Thing)`, where a small `Thing` enum gives the key and the
  English noun, so "chat" is no longer free English); `internal()` keeps its signature and gets the
  fixed key `error.internal`. The old `new`, `bad_request` and `not_found` are marked
  `#[deprecated(note = "give a message key")]`, and `#[allow(deprecated)]` is put only on
  `mod studio;`, `mod voice;` and `mod dictate;` in `src-tauri/src/lib.rs` (:58, :68, :19). From
  then on `cargo clippy --workspace --all-targets -- -D warnings`, already in the checks, rejects
  any unkeyed construction outside those three modules: the compiler, not a test, finds a missing
  key. `ErrorInfo` (`src/lib/types.ts`) gains optional `key` and `params`, so stored errors still
  read. The webview's error words per area (`src/lib/errors/<area>.ts`, new) hold the English for
  each key (the language files copy it); the error banner shows the language's words for the key,
  else the Rust message. C22.5a keys every site outside studio, voice and dictate: about 111
  `AppError::new`, 87 `bad_request`, 39 `not_found` and the struct literals in `pinned.rs`,
  `reverse_cmd.rs` and `chat.rs`, about 240 message-bearing sites in 30 files. That is a T3 L job
  (5 h), not the 3 h first planned for the `new` calls alone.
- **C22.5b (T3).** Studio: removes the `#[allow(deprecated)]` on `mod studio;` and keys every site
  (`studio/errors.rs`, 3,321 lines: 96 `AppError::new`, its constant strings and about 12 struct
  literals; 3 `bad_request` and 20 `not_found` elsewhere in `studio/`).
- **C22.5c (T3).** Voice and dictation: removes the allow on `mod voice;` and `mod dictate;`; keys
  `voice/` (60 `AppError::new`, 52 in `errors.rs`; 4 `not_found`) and `dictate/` (11, 9 in
  `errors.rs`; 1 `bad_request`; 1 `not_found`). Whichever of C22.5b and C22.5c is folded in second
  deletes the deprecated constructors.
- **C22.5d (T2).** Notices per language in `attention.rs`, read from the setting when sent. The
  two agent-loop notes (`crates/agent/src/turn/mod.rs:117` and the failed-summary note), which
  `src/store/app.ts:177-179` matches by their English text, keep their Rust text; the webview shows
  the language's words for them, and they leave the stray test's allow list (C22.2b14).
- **C22.7 (T2, once per language).** A glossary `docs/i18n/glossary-<code>.md` (new), the language
  file, its error words and notices, drafted by the model; a native speaker the owner chooses
  checks it in the app; the review checks placeholders and length (the test language's 35% helps).
- Offline: every language ships inside the app; nothing is downloaded; no telemetry.

### 3.3 Words (ready for words.ts, in the C22.4b block)

```ts
// 0.5.0 (C22.4b): Settings → Language.
export const LANGUAGE = {
  title: "Language",
  system: "Same as this computer",
  english: "English",
  missing: "Anything not translated yet is shown in English.",
} as const;
```
Each language's own name is written in that language (Deutsch, Español, ...), from
`languageName(code)` in that code. No restart line: notices read the setting when they are sent
(section 9, point 16).

### 3.4 Screens

New preview screen `lang-set`: Settings → Language at 1200x800, 1024x768 and 720x480, light and
dark; and the main screens once per shipped language at 720x480.

### 3.5 Tests

`src/lib/words/parity.test.ts`: `it("every language has every English word, with the same
parameters")`; `src/lib/i18n.test.ts`: `it("plural picks few and many where the language has them")`
(Polish); `error::tests::keyed_errors_carry_key_and_params` (the kit's
`every_error_has_a_code_and_english_words` cannot list call sites at run time; the deprecation
covers that part); `src/lib/errors/keys.test.ts`: `it("every key the Rust code uses has English
words with the same params")` (it scans the Rust sources for the keys of the keyed constructors),
`it("an unknown key shows the English message")`; `attention::tests::notices_exist_in_every_language`;
`LanguageSettings.test.tsx`: `it("lists the languages with Same as this computer first")`,
`it("a missing word falls back to English")`.

### 3.6 Tasks

| Id | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|
| C22.4a words per language, parity, plural | T3 | L | 5 | C22.1, C22.2b14, C22.3, C22.6a |
| C22.4b Settings → Language and the setting | T2 | M | 2.5 | C22.4a |
| C22.5a required error keys, webview fallback, general modules | T3 | L | 5 | C22.4a |
| C22.5b Studio error keys | T3 | L | 5 | C22.5a |
| C22.5c Voice and dictation error keys | T3 | M | 3 | C22.5a |
| C22.5d notices per language | T2 | S | 1.5 | C22.4b |
| C22.7 one language (repeat per language) | T2 | M | 2.5 | C22.4b, C22.5b, C22.5c, C22.5d |

Chain: C22.4a 5 + C22.5a 5 + C22.5b 5 + C22.7 2.5 = 17.5 h (dependencies on the preparation do not
count); x 1.2 = 21.0 h. Not skipped. All seven wait: OD-29 says ask before translating. If C22.1
picks `useWords()` and C22.4a grows to two tasks, the chain grows by up to 5 h (27.0 h): the main
session then re-checks the 24-hour rule before starting.
Owner-only: choose the languages and who checks each one; each checker's walk through the app.

## 4. E7.1-E7.3: the real window tested by machines

### 4.1 What the person gets

Fewer releases with a broken window: the blank-window bug of 0.2.1 (CHANGELOG.md:153-158) is the
kind of failure a Windows smoke test catches. Nothing changes inside the app.

### 4.2 Today

- The scenarios run by hand on Linux only (`e2e/README.md`, "Setup (Linux)" and "Run"). No workflow
  runs them (`.github/workflows/` has `ci.yml`, `release.yml`, `reverse.yml`, none with xvfb or
  tauri-driver).
- `e2e/webdriver.py` is only the WebDriver client (`Session`, `invoke`, `click_button`,
  `settings_tab`). Starting tauri-driver with WebKitWebDriver and the app path are written into
  each scenario: `e2e/m1_chat.py:29` (`APP_BIN`, default `target/debug/app`), `:118-120`;
  `m8_offline.py:427`; `m0_close.py:90`; `m6_browser.py:44`; `m10_model_settings.py:589`;
  `m11_fine_control.py:160`.
- Each scenario isolates its data with `HOME` and `XDG_*` (m1_chat.py:104-115). On Windows the app
  finds its data folder through the system's known-folder call (`app_local_data_dir`,
  `src-tauri/src/lib.rs:446`), which ignores those variables: a smoke run on the owner's PC would
  use the installed app's data folder (`io.github.sugarhappy8.harnessui`).
- A debug build loads its screens from the dev server (`src-tauri/tauri.conf.json:7-10`,
  `devUrl http://localhost:1420`), not from `dist`.
- The app passes its own WebView2 switches (`WEBVIEW2_ARGS`, `src-tauri/src/lib.rs:93`, set at
  `:852`); the Edge driver passes its own through an environment variable, which may replace them.
- `e2e/` holds helpers that are not scenarios: `webdriver.py`, `fake_rea.py`, and E6.5 adds
  `dns_recorder.py`.

### 4.3 Design

**E7.1a, one script for the pull-request set (T2).** `e2e/run_set.py` (new, standard library):
`python3 -I e2e/run_set.py pr` starts `npm run dev`, waits for port 1420, runs `scripted_agent.py`,
`m1_chat.py` and `m8_offline.py` one after another under the current display with `APP_BIN`,
`TEST_GGUF`, `APP_DEV_LLAMA_DIR` and `E2E_OUT` passed through, stops the dev server, prints one line
per scenario and exits non-zero if any failed. The CI job (E7.1-ci) and a person in WSL run the same
command. `scripts/docs_test.py` gains `test_e2e_readme_names_every_scenario`: every `e2e/*.py` that
is a scenario (`m*.py`, `scripted_agent.py`, `smoke_*.py`, `run_set.py` excluded with the helpers
`webdriver.py`, `fake_rea.py`, `dns_recorder.py`) is named in `e2e/README.md`. README: a "Run the
pull-request set" part.

**E7.2, Windows smoke (T3).** `e2e/webdriver.py` gains the launch helpers the scenarios repeat:
`app_path()` (`APP_BIN`, else `target/debug/app` or `app.exe` on Windows), `native_driver()`
(WebKitWebDriver on Linux; on Windows `MSEDGEDRIVER`, else `msedgedriver.exe` on `PATH`, else the
folder in `EDGEWEBDRIVER` that GitHub's Windows images set) and `start_driver(port, env, log)`.
The existing scenarios are left as they are. `e2e/smoke_windows.py` (new):
1. Refuses to start (exit 2, a plain line) when `%LOCALAPPDATA%\io.github.sugarhappy8.harnessui`
   exists, unless `--i-have-a-backup` is given: on the owner's PC this is the installed app's data.
   On a fresh CI runner the folder does not exist.
2. Starts tauri-driver with the Edge driver and a session with `{"tauri:options": {"application":
   app_path()}}`.
3. Waits for the window; takes a screenshot; fails with "blank window" if every pixel has one
   colour (a small PNG reader with zlib, handling the five row filters) or `#root` has no children.
4. Skips the first run, loads `TEST_GGUF` on the processor as m1_chat.py does
   (`set_local_model_settings`, `load_local_model`, :136-141), starts a new chat, sends "Say hi",
   waits for a non-empty answer.
5. Opens Settings and closes it (`settings_tab`, `close_settings`).
`e2e/smoke_windows_test.py` (new) covers the parts that run anywhere. README: a Windows section
(the Edge driver must match the installed WebView2 version, shown in Windows Settings → Apps).

**E7.1-ci, the Linux job (T3, waits for OD-45).** `.github/workflows/e2e.yml` (new) on
`claude/0.5.0-ci-e2e`: the checks job's apt packages plus `webkit2gtk-driver xvfb xdotool`; Rust
and Node as in ci.yml, with its pinned action hashes copied (`uses:` lines with commit hashes, no new
tags); `cargo install tauri-driver --locked` (cached); `fetch_llama.py linux` and
`fetch_test_model.py` (cached by the lock file's hash); `npm ci`; `cargo build -p app`;
`xvfb-run -a python3 -I e2e/run_set.py pr`; `E2E_OUT` uploaded on failure; 30 minutes at most.
`run_set.py` exists only on the release branch, so the job's first step checks for it and skips
the rest with a notice until the release reaches main; that guard is what lets the file merge
before the release PR (8.3). The PR text gives the cost in runner minutes, says no secrets are
used, and states the merge order. Starts from F5.2's `docs/dev/0.5.0/ci-proposals/e2e-linux.yml.txt`.

**E7.2-ci, the Windows job (T3, waits for OD-45 and the owner's three hand runs).** A
`windows-smoke` job in the same file: `fetch_llama.py windows`, the test model, `cargo build -p
app`, the dev server, `python -I e2e/smoke_windows.py`. Guarded the same way. OD-45's recommended
answer for this job is "later".

**E7.3-ci, offline in a namespace (T3, waits for OD-45 and E6.5).** One step in the Linux job:
`sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0`, then E6.5's command
(`xvfb-run -a unshare -rnm python3 -I e2e/m8_offline.py --namespace`); it fails loudly if a namespace
cannot be made. It depends on E7.1-ci (the job it joins) and E6.5, not on the Windows job, so a
"later" for Windows does not hold it up; if E7.2-ci is also built, the second of the two rebases on
the first (both edit e2e.yml).

**E7.5, the docs once a job is in place (T1, waits).** ARCHITECTURE.md:1593 ("Release gate,
planned") says the offline check runs in CI (only if E7.3-ci is merged); `docs/MILESTONES.md` moves
the merged items to done; the CHANGELOG line is worded by the jobs actually merged: "The real window
is tested automatically on Linux" for E7.1-ci, "on Linux and Windows" only if E7.2-ci is merged,
"and the offline check runs in CI" only if E7.3-ci is merged, with the Known limit that the Mac
window and Talk are still checked by hand. It depends on E7.1-ci and starts after whichever of
E7.2-ci and E7.3-ci were merged. It needs the workflow on the release branch, because
`scripts/docs_test.py` holds the docs to what the workflows do (8.3).

### 4.4 Words, screens, rules

No words, no screens. The app is not changed. The CI jobs run on GitHub's machines with no secret;
the offline check proves the app needs no network.

### 4.5 Tests

`scripts/docs_test.py` `test_e2e_readme_names_every_scenario`; `e2e/run_set_test.py`
(`test_pr_set_names_three_scenarios`, `test_unknown_set_is_refused`, `test_a_failed_scenario_fails_the_set`
with fake scenario files); `e2e/smoke_windows_test.py` (`test_one_colour_png_is_blank`,
`test_two_colour_png_is_not_blank`, `test_capabilities_name_the_app`,
`test_refuses_existing_data_without_the_flag`); the real runs are `e2e/smoke_windows.py` on Windows
and the three scenarios under xvfb.

### 4.6 What this Mac cannot check

tauri-driver does not run on macOS, and this Mac has no Linux container. The xvfb runs, the
namespace run and the Windows run are proven by the owner's PC (WSL and Windows) or by the CI jobs
after the owner's yes. On this Mac: the unit tests above and reading the YAML.

### 4.7 Owner-only

Answer OD-45 per job; on the PC: install the matching Edge driver and tauri-driver, back up the data
folder, run `python -I e2e\smoke_windows.py --i-have-a-backup` three times, then once with the dev
server stopped (it must fail with "blank window"; renaming `dist` does nothing to a debug build);
merge each workflow PR in the order of 8.3.

### 4.8 Tasks

| Id | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|
| E7.1a run_set.py, README, docs test | T2 | M | 2.5 | E7.4 |
| E7.2 Windows launch helpers and smoke_windows.py | T3 | M | 3 | E7.1a |
| E7.1-ci e2e.yml Linux job | T3 | M | 3 | E7.1a, F5.2, F5.3 |
| E7.2-ci windows-smoke job | T3 | M | 3 | E7.1-ci, E7.2 |
| E7.3-ci namespace step | T3 | S | 2 | E7.1-ci, E6.5 (rebases on E7.2-ci if both are built) |
| E7.5 docs | T1 | S | 1 | E7.1-ci, and whichever of E7.2-ci, E7.3-ci were merged |

Chain: when every job gets a yes, E7.3-ci follows E7.2-ci on the same file and E7.5 follows both:
E7.1a 2.5 + E7.2 3 + E7.2-ci 3 + E7.3-ci 2 + E7.5 1 = 11.5 h; x 1.2 = 13.8 h. With the Windows job
"later" the chain is E7.1a 2.5 + E7.1-ci 3 + E7.3-ci 2 + E7.5 1 = 8.5 h. Not skipped. E7.1a's tier
is T2, not the kit's T3: its share of E7.1 is a script and a docs test; the T3 part (the workflow)
is E7.1-ci.

## 5. E8.1-E8.2: catalog shapes and engine coverage

### 5.1 What the person gets

A catalog change that would break a model's chat format is caught before it ships, and the owner
learns when a newer engine would open models people use. Nothing changes inside the app.

### 5.2 Today

- `scripts/catalog_test.py` downloads an entry's whole files (`download`, :42-71), starts
  llama-server and checks the template shapes (`SHAPES`, :102; `/apply-template`, :163-166) and a
  tool round trip (:168-181). The catalog holds 14 chat models (`catalog/models.json`, `models`),
  each with `"tested": null`. CI does not run it (`docs/MILESTONES.md:103`).
- `scripts/update_llama_archs.py` has `parse_names` (:33-40) and writes
  `catalog/llama-architectures.txt` (184 lines, build b12774, the same as `llama.lock.json:5`).
- No GGUF header reader exists in Python.
- Two other 0.5.0 tasks also edit catalog_test.py: D1.4a and D8.2b (engine area).
- F5.2's `docs/dev/0.5.0/ci-proposals/catalog-nightly.yml.txt` (on `claude/0.5.0`) holds two
  workflows in one text file: part 1, the catalog test; part 2, the nightly sweep, whose job
  already asks for `contents: read`, `issues: write` and `actions: read` (lines 166-169).

### 5.3 Design

**E8.1a, a GGUF header reader (T2).** `scripts/gguf_header.py` (new, standard library): reads the
key-value header of a GGUF file from bytes (version 2 and 3, little-endian; strings, arrays and
numbers) and returns the keys it was asked for (`general.architecture`,
`tokenizer.chat_template`). When the bytes end before the header does, it raises `NeedMore(n)` with
the size to fetch next (a tokenizer's word list often comes before the chat template and can be
several megabytes). `read_remote(url, keys)` fetches with Range requests, starting at 8 MB and
growing to what `NeedMore` asks, at most 64 MB.

**E8.1b, `--shapes-only` (T2).** In `scripts/catalog_test.py`: `--shapes-only` (no `--entry` needed;
every chat model, or the ones named), `--cache DIR` (default `.cache/catalog-templates/`), and the
existing `--server`. For each entry: read the template from the first file at its pinned revision,
save it as `<id>.jinja`, start llama-server with the tiny test model (`TEST_GGUF`) and
`--jinja --chat-template-file <file>`, run `SHAPES` through `/apply-template` with the same
assertions as today, and print one line per entry and a summary; exit 1 if any failed. No tool
round trip: the tiny model's answers mean nothing. README "Build from source" names the flag;
`docs/MILESTONES.md:103` says the shape check exists and is run by hand.

**E8.2, engine coverage (T3).** `scripts/engine_coverage.py` (new): (1) the pinned names from
`catalog/llama-architectures.txt`; (2) llama.cpp master's names from `src/llama-arch.cpp` through
`update_llama_archs.parse_names`; (3) Hugging Face's text-generation repositories with GGUF files,
sorted by downloads, up to `--limit` (default 2,000). For each repository the architecture comes
from the listing's GGUF metadata when the listing gives it (check whether the models API's
`expand` gives `gguf.architecture`; if so, this saves thousands of requests), else from the
smallest `.gguf` file through `gguf_header.read_remote` (four at a time, honouring `Retry-After`).
Output: JSON with `unknown_to_llama_cpp`, `known_to_master_not_pinned` (the useful number: a newer
engine would open them) and `unreadable`, each with repository names. `--compare OLD.json` exits 3
when either of the first two numbers grew. Run once on this Mac with `--limit 200` and write the
numbers in the PR next to the kit's 27 November count (about 41 of about 1,800).

**E8.1-ci (T2, waits for OD-45).** `.github/workflows/catalog.yml` (new) on
`claude/0.5.0-ci-catalog`, from part 1 of F5.2's text: on pull requests that touch `catalog/**`; a
first step that skips the rest with a notice when `scripts/gguf_header.py` does not exist (main has
it only after the release PR), so the file can merge before the release PR; fetch llama-server for
Linux and the test model (cached as in ci.yml); `actions/cache` for `.cache/catalog-templates`,
keyed by `catalog/models.json`'s hash; runs `python3 -I scripts/gguf_header_test.py`,
`scripts/catalog_test_test.py` and `catalog_test.py --shapes-only`. A PR that adds only this file
touches no `catalog/` path, so it does not run itself.

**E8.2-ci (T3, waits for OD-45).** `.github/workflows/engine-coverage.yml` (new) on
`claude/0.5.0-ci-engine-coverage`, from part 2 of F5.2's text: nightly and by hand (`schedule`,
`workflow_dispatch`, which run only from the default branch, so the draft PR runs nothing). The
workflow's permissions are `contents: read`; the job's are `contents: read`, `issues: write` and
`actions: read`. `actions: read` is needed to list earlier runs and download their artifact, and a
permissions block turns every permission it does not list into none. Steps: a guard that skips with
a notice when `scripts/engine_coverage.py` does not exist; restore the last summary from the
previous successful run's artifact (none on the first run: then nothing is compared, only
uploaded); `engine_coverage_test.py`; `engine_coverage.py --compare last.json > now.json` with its
exit code captured (`set +e`, `code=$?`, `set -e`, the code written to `$GITHUB_OUTPUT`), because a
plain exit 3 would end the job before the next steps; upload `now.json` always; when the code is 3,
open or edit one issue titled "Engine coverage" with `gh api` and the workflow's own token (search
by title first, never a second issue); fail the job on any code other than 0 and 3. No secret
beyond that token.

**E8.4, the docs once a job is in place (T1, waits).** `docs/MILESTONES.md:103` and the CHANGELOG
"for developers" line, for exactly what was merged: the shape check runs on every catalog change
(E8.1-ci); the nightly count exists (E8.2-ci). Known limit: the shape check proves a template
renders, not that a model answers well. Either job alone is enough to start it, so its
`depends_on` is empty and the main session starts it when the first one is merged and on the
release branch (8.3).

### 5.4 Words, screens, rules

No words, no screens. The scripts read public files from Hugging Face and GitHub on a developer's
machine or GitHub's; the app is not involved and no app rule is touched.

### 5.5 Tests

`scripts/gguf_header_test.py`: `test_reads_the_chat_template_and_architecture`,
`test_refuses_a_file_that_is_not_gguf`, `test_asks_for_more_bytes_when_the_header_is_longer` (a
hand-built header). `scripts/catalog_test_test.py`: `test_shapes_only_needs_no_models_dir`,
`test_shapes_only_reads_the_cached_template` (no network). `scripts/engine_coverage_test.py`:
`test_counts_unknown_and_not_pinned_kinds`, `test_a_repository_with_no_readable_file_is_counted_apart`,
`test_compare_exits_3_when_a_number_grows` (fake listings and headers).

### 5.6 What this Mac can and cannot check

It can run all of E8.1 and E8.2 (`--shapes-only` with the macOS llama-server from
`.cache/test-env.sh`, about 14 Range reads; `engine_coverage.py --limit 200`). It cannot run the
workflows; their proof is the first run after the owner merges.

### 5.7 Tasks

| Id | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|
| E8.1a gguf_header.py | T2 | M | 2.5 | - |
| E8.1b catalog_test.py --shapes-only | T2 | M | 2.5 | E8.1a |
| E8.2 engine_coverage.py | T3 | M | 3 | E8.1a |
| E8.1-ci catalog.yml | T2 | S | 1.5 | E8.1b, F5.2, F5.3 |
| E8.2-ci engine-coverage.yml | T3 | M | 3 | E8.2, F5.2, F5.3 |
| E8.4 docs | T1 | S | 1 | at least one of E8.1-ci, E8.2-ci merged (empty `depends_on`) |

Chain: E8.1a 2.5 + E8.2 3 + E8.2-ci 3 + E8.4 1 = 9.5 h; x 1.2 = 11.4 h. Not skipped. E8.1b and the
engine area's D1.4a and D8.2b all edit catalog_test.py: the main session folds them one at a time.

## 6. F5's E7 and E8 job drafts

F5.2 (already in 0.5.0) writes the proposal texts in `docs/dev/0.5.0/ci-proposals/`. F5.4 is "for
each yes, build the job": here that is E7.1-ci, E7.2-ci, E7.3-ci, E8.1-ci and E8.2-ci. They wait
for the owner's answer per job (F5.3, OD-45), get a T4 read of the workflow before the PR leaves
draft (done by the reviewer with the second review off), and each says in its PR what it costs and
its merge order (8.3). Each starts from its part of F5.2's text. The network-check job is the
network-safety area's E6.7.

## 7. F7: Intel Macs (nothing built)

OD-34 is unanswered, so the Intel build stays: F7.3 (already in 0.5.0) writes the Known limit.
The drop is planned briefly so it can be picked up if the owner chooses it: F7.1a (T3, scripts:
`fetch_llama.py macos`, `fetch_sd.py macos`, sidecar names in `tauri.macos.conf.json`, removing
`scripts/intel-mac-smoke.sh`), F7.1c (T3, `where: ci`: `ci.yml:183-186`, `:322-347`;
`release.yml:107-110`, `:310-311`, `:340`, `:371`), F7.1b (T2, README :14, :88, :101, :131,
ARCHITECTURE.md :351, MILESTONES, CHANGELOG "Removed" with the sentence for Intel users),
F7.2 (T1, the website's two lines, its own PR). Chain 4.5 h, x 1.2 = 5.4 h. Not built
(`not_built`, OD-34).

## 8. The owner's steps before the release

### 8.1 F2's second pass

The kit asks for a second dated pass before the final label. With everything in 0.5.0, that is a
pass just before the release, after all lanes are folded in. `scripts/owner_pass.py` on
`claude/0.5.0` (F2.1-F2.2) reads a fixed `CHECKLISTS` tuple (:40) and takes only `--out`; its group
notes (`ORDER_OF_THE_PASS`, :76) name rows by id prefix, and
`test_the_notes_name_only_real_rows_and_leave_no_row_out` checks that every row is in a group.
- **F2.5a (T1, built now).** A repeatable `--checklist PATH` (default: the three old checklists, as
  today); rows from a file named `HAND-CHECKS.md` get ids prefixed `hand-`; a fourth group note for
  the `hand-` rows, so the every-row-in-a-group test holds; that test also runs with
  `e2e/HAND-CHECKS.md` among the checklists. Tests: `test_extra_checklists_are_read`,
  `test_hand_checks_rows_get_the_hand_prefix`, `test_a_second_pass_never_overwrites_the_first`.
- **F2.5b (T2, after the last lane).** Brings `e2e/HAND-CHECKS.md` up to date: one plain-words
  checkbox per hand check of every task actually built and folded in (from the `hand_checks` of
  `tasks-all.json` and `added/*.json`; the plans hold about 400 such lines over about 480 tasks,
  many owner-only or repeated), leaving out decisions, payments and secrets, merging duplicates,
  grouped by area and naming the computer. Then it writes `docs/dev/0.5.0/owner-pass-2.md` with
  the new `--checklist` flags and commits it empty. Test: `test_every_hand_checks_line_is_a_row`.
  It is `build_now: false` and ordered last, because a pass file written early would miss every
  later item; the main session starts it once the last lane is in. If the list is too long for one
  run, it is split in two batches by area.
- **F2.6 (T2, waits).** After the owner answers, one bug entry per FAIL in
  `docs/dev/0.5.0/bugs-from-pass-2.md`, with a proposed tier, and the CHANGELOG's "not tried" limits
  brought up to date.
- Owner-only: the pass on both computers (allow 3 to 6 hours over several days), then "triage F2
  second pass".
- Chain: F2.5a 1 + F2.5b 2.5 + F2.6 1.5 = 5 h; x 1.2 = 6.0 h.

### 8.2 F4: Apple Developer ID and Windows signing (OD-1)

Safe default: stay unsigned apart from the free Mac stopgap (OD-2, F4.2-F4.4 in 0.5.0), with honest
Known limits. Nothing below starts without the owner's yes.
- **F4.5a (T1, after an Apple yes).** README "Signing", CHANGELOG and ARCHITECTURE.md:1572 say the
  Mac app is signed and notarized. It depends on A11, F4.2b and F4.4, which write the stopgap's
  sentences in the same places: F4.5a replaces those sentences instead of adding new ones, and
  creates `SigningDocs.test_the_signing_section_says_what_is_signed` if it is absent (F4.2b
  creates it; `SigningDocs` itself comes from F4.2-prep, `scripts/docs_test.py:1951` on
  `claude/0.5.0`). If the owner drops the stopgap, the main session takes F4.2b and F4.4 out of
  its `depends_on`. `release.yml:162-184` already exports the six Apple secrets, so no workflow
  change.
- **F4.5b (T4, `where: ci`, after a Windows yes and the route).** On `claude/0.5.0-ci-winsign` from
  main: `src-tauri/tauri.winsign.conf.json` (new; only `bundle.windows.signCommand`) and a step in
  release.yml's Windows build that passes `--config src-tauri/tauri.winsign.conf.json` only when
  the route's secrets are non-empty (mirroring the "Export signing secrets that exist" step,
  :162-184). The command depends on the route (Azure Trusted Signing's tool, or a certificate
  authority's cloud signing). No docs and no docs test here, since `SigningDocs` exists only on the
  release branch. It comes after F4.2a, which may also add a step to release.yml. T4 read: no secret
  echoed, no `set -x`, nothing runs when the secrets are unset.
- **F4.5c (T1, release branch).** After F4.5b is merged by the owner and main is brought into
  `claude/0.5.0`, and after F4.2-prep, F4.2b and F4.4: `SigningDocs` gains
  `test_readme_names_every_windows_signing_secret` (every secret name release.yml's Windows step
  reads is in README's Signing table) and the Windows case of
  `test_the_signing_section_says_what_is_signed`; README's Signing table names the secrets;
  README :107 and :228, CHANGELOG and ARCHITECTURE.md:1573 say how the Windows installer is
  signed, replacing the unsigned-Windows sentences, once the owner's check passes.
- Owner-only, in order: decide OD-1; for Apple, enroll (99 USD a year), make a "Developer ID
  Application" certificate, export it as .p12, make an app-specific password, set the six secrets,
  run the release workflow on a branch and check on the M5 that the first open needs no right-click
  and the microphone prompt shows; for Windows, check the current Azure Trusted Signing rules for
  individuals in the owner's country before paying, else choose a certificate authority's cloud
  signing (the key cannot be a plain file since 2023), set its secrets, run the workflow on a
  branch, and check the installer's Digital Signatures tab and SmartScreen's publisher line on the
  PC. Keep every certificate and password in the password manager, never in the repo.
- Chain: F4.5b 4.5 h + F4.5c 1 h = 5.5 h; x 1.2 = 6.6 h.

### 8.3 Also before the release: the merge order (no task)

Answer OD-45 per job (F5.3), OD-29 (languages and checkers), OD-34 (keep is the default); run the
Windows smoke test three times; read the CI PRs' cost lines.

The merge order is decided here, so the docs tasks can be part of 0.5.0:
1. Every workflow file planned here (e2e.yml, catalog.yml, engine-coverage.yml) has a first step
   that skips the job with a notice when its script is missing on main. So the owner can merge
   each workflow PR to main **before** the release PR; until the release reaches main the jobs
   stay idle.
2. After merging one, the owner brings main into `claude/0.5.0` (helpers never merge), so the
   workflow file and the docs that describe it are on the same branch, as `scripts/docs_test.py`
   requires.
3. Then E7.5, E8.4 and F4.5c run on the release branch and describe exactly the jobs that were
   merged; the 0.5.0 CHANGELOG names only those.
4. If the owner prefers to merge the workflows after the release PR, E7.5, E8.4 and F4.5c go in the
   first change after the release, and the 0.5.0 CHANGELOG says nothing about those jobs. F4.5b
   (release.yml) has no guard to need: its step does nothing without the secrets.

## 9. Where the kit is wrong about today's code, and what this plan changes from the kit

1. C22, "dates and numbers are fixed to English": only half are. About 16 call sites follow the
   computer's region (list in 2.2), about 11 force en-US; two more `Intl.DisplayNames(["en"])` in
   `voice/ModelSheet.tsx:36` and `voice/VoicesList.tsx:27`. C22.3 covers all of them.
2. C22, "about 64 lines in 35 components": C22.2a's rule finds 880 strays on 840 lines in 63 of
   162 component files (method in 2.2). Thirteen component batches instead of four.
3. C22, the stray test covers only components; people-facing English also sits in `src/store` and
   `src/lib` (2.2). C22.2b14 moves it and extends the test.
4. C22, words.ts is 4,136 lines (kit: 4,108) and mixes logic with words (87 functions, some
   returning codes or numbers). A language file cannot be a typed copy of it as it stands; C22.1
   and C22.4a split logic out.
5. C22.5, "AppError gains `code`": it already has `code: String` (`error.rs:9-14`), a shared
   category. The translation needs a new message `key` plus `params`.
6. C22.5 scale: English reaches people through `AppError::new` (277 in all; 111 outside studio,
   voice and dictate), `bad_request` (91; 87 outside), `not_found` (64; 39 outside, with an English
   noun as its argument), `internal` (86, one fixed message) and about 20 struct literals; split
   in three tasks, C22.5a sized T3 L.
7. C22.5's test `error::tests::every_error_has_a_code_and_english_words` cannot list call sites
   at run time. A required key enforced by deprecation and clippy, plus a source scan in
   `src/lib/errors/keys.test.ts`, replace it.
8. E7.2, "`e2e/webdriver.py` learns Windows": the driver start and app path are in each scenario,
   not in webdriver.py (m1_chat.py:29, :118-120 and five more). E7.2 adds launch helpers there.
9. E7.2: scenarios isolate data with HOME and XDG, which Windows ignores (`app_local_data_dir`,
   lib.rs:446); `smoke_windows.py` guards the owner's data folder.
10. E7.2 hand check, "rename the built dist folder": a debug build loads from the dev server
    (tauri.conf.json:7-10). The hand check stops the dev server instead.
11. E7.1, "every `e2e/*.py` scenario file is named in the README": `e2e/` also holds helpers
    (`webdriver.py`, `fake_rea.py`, E6.5's `dns_recorder.py`); the test skips them by name.
12. New Python tests do not run in CI unless ci.yml names them (`ci.yml:83-102`); they join CI
    only through the owner's workflow PRs.
13. Changed from the kit: the test language "can be switched on in a debug build" (kit, C22 done
    when). Here it lives only in the preview harness (`PREVIEW_LANG=xx`), which is where the
    screenshots are taken, and never reaches the app's build. If the owner wants it in a debug
    build of the app too, that is one more T2 task (a development-only alias in the app's own
    `vite.config.ts` reusing `pseudoExports.ts`).
14. Changed from the kit: the kit's C22.6 makes a generated `src/lib/words/xx.ts`; that cannot
    swap words.ts's top-level functions before the C22.4a split, so a Vite plugin does it, and it
    picks words by kind of export (2.3), since the `as const` objects have literal types.
15. Changed from the kit: the kit's C22.3 lists `formatDuration(ms)`. Durations are words today
    (`formatEta`, `src/lib/format.ts:23-29`, "3 min left"); C22.2b14 moves them into words.ts,
    where each language writes its own. C22.1 decides whether a `formatDuration` over
    `Intl.DurationFormat` should replace them; none is built in the preparation.
16. Changed from the kit: the kit's word `restartHint` ("Some words change after you restart
    harnessUI.") is dropped, because notices read the setting when they are sent and the screens
    switch without a restart. C22.1 brings it back if its chosen reading mechanism needs one.
17. Changed from the kit: the kit leaves the regional-format question to C22.1; C22.3 decides it
    now (English formats; an English region such as en-GB keeps its own order), because the
    preparation needs one rule. It is owner question 3.
18. F4, "there is no entitlements file": still true on this commit; A11 (0.5.0) creates it, so F4.1
    is done inside A11 and F4.5a depends on A11.
19. F5.2 writes both E8 workflows into one text file (`catalog-nightly.yml.txt`, part 1 and part
    2); the kit's E8 builds them as two workflow files. E8.1-ci starts from part 1, E8.2-ci from
    part 2.

## 10. Owner decisions

| OD | Question | Safe default used here | Tasks |
|---|---|---|---|
| OD-29 | Which languages, and who checks each | Preparation only; no translation. C22.1-C22.3 and C22.6 are built; C22.4, C22.5, C22.7 ask first | C22.* |
| OD-45 | The optional CI jobs | Not added; only F5.1's speech test. The `-ci` tasks and their docs follow-ups (E7.5, E8.4) wait | E7.1-ci, E7.2-ci, E7.3-ci, E7.5, E8.1-ci, E8.2-ci, E8.4 |
| OD-34 | Intel Macs | Keep, untested; F7.3's Known limit. Nothing here is built | F7.1a, F7.1b, F7.1c, F7.2 |
| OD-1 | Developer ID and Windows signing | Unsigned apart from the Mac stopgap | F4.5a, F4.5b, F4.5c |
| OD-2 | The free Mac certificate | Try it; ship on PASS (F4.2-F4.4, already planned) | (F4.5a and F4.5c follow it) |

## 11. Risks and open questions

- Integration with the other lanes. 202 planned tasks edit files under `src/components/`. Three
  measures keep the C22 preparation from fighting them: (1) C22.2a fails only when strays go up, so
  no other lane ever has to edit the baseline; (2) C22.3 depends on the 45 built tasks that edit
  its files, and each batch on the built tasks that edit its own files (the JSON lists them), so
  they run after that work; (3) the batches are chained among themselves, since all edit the
  baseline. The cost: the preparation finishes late in the release. A lane that adds English to a
  component after C22.2a is folded in fails the test at fold-in; the fix is the project rule (move
  it to words.ts), or one line in the allow list for a new brand name.
- If an approved gated task (CN1.10, E2.6, E3.5, ...) lands on a batch's file after the batch,
  it must keep the file at zero strays; the test tells it.
- The test language's Vite plugin uses the TypeScript checker at server start; if that is slow on
  this Mac (words.ts is large), the export list is cached keyed by words.ts's hash.
- C22.3 changes dates for people on non-English regions (they become English). Honest CHANGELOG
  line; the owner may prefer "formats follow the computer" (open question below).
- C22.5a's deprecation route needs `#[allow(deprecated)]` on three module declarations for a
  while; if C22.5b or C22.5c is never built, the allow stays and those modules stay unkeyed (their
  errors then show in English, which the fallback already handles).
- The Edge driver's WebView2 switches may replace `WEBVIEW2_ARGS`, so the smoke test cannot prove
  the crash-report switches; that stays in `e2e/HAND-CHECKS.md` (E7.4).
- On GitHub's Windows images the preinstalled Edge driver matches Edge, not necessarily the
  WebView2 runtime; E7.2-ci must check both versions in its log.
- Hugging Face's anonymous rate limit may stretch `engine_coverage.py`; the listing's GGUF metadata
  (if the API gives it) avoids most per-file reads. Not yet verified: E8.2's first step checks.
- `e2e/run_set.py` is new design beyond the kit (one command for the CI job and for WSL); the kit's
  workflow inlines the same steps. Reject it in review if the main session prefers the kit's shape.

Questions for the owner:
1. OD-29: which languages, and who checks each?
2. OD-45: per job, yes, no or later (Linux click-through, Windows smoke, offline check, catalog
   shape check, nightly engine sweep).
3. For people on a non-English region, should dates and numbers follow the computer (as about 16
   places do today) or the app's language (English, the kit's rule and this plan's default)?
4. Merge order (8.3): merge the guarded workflow PRs before the release PR and bring main into
   `claude/0.5.0` (so their docs ship in 0.5.0), or after it (their docs follow the release)?
5. Should the test language also be available in a debug build of the app (one more T2 task), or
   is the preview harness enough?

## 12. All tasks, in build order

| Order | Id | Tier | Agent | Hours | Depends on | Gate |
|---|---|---|---|---|---|---|
| 1000 | C22.1 | T4 | critical-builder (design only) | 3 | - | safe default OD-29 |
| 1010 | C22.2a | T2 | builder | 2.5 | - | safe default OD-29 |
| 1020 | C22.3 | T2 | builder | 2.5 | 45 built tasks on its files | safe default OD-29 |
| 1030 | C22.6a | T2 | builder | 2.5 | - | safe default OD-29 |
| 1040 | E8.1a | T2 | builder | 2.5 | - | none |
| 1050 | E7.1a | T2 | builder | 2.5 | E7.4 | none |
| 1060 | E8.1b | T2 | builder | 2.5 | E8.1a | none |
| 1070 | E8.2 | T3 | heavy-builder | 3 | E8.1a | none |
| 1080 | E7.2 | T3 | heavy-builder | 3 | E7.1a | none |
| 1100-1160 | C22.2b1-C22.2b13 | T1 | small-task | 1 each | chained, plus the built tasks on each batch's files | safe default OD-29 |
| 1170 | C22.2b14 | T1 | small-task | 1 | C22.2b13, plus the built tasks on its files | safe default OD-29 |
| 1180 | C22.6b | T2 | builder | 1.5 | C22.6a, C22.2b14 | safe default OD-29 |
| 1195 | F2.5a | T1 | small-task | 1 | F2.2, E7.4 | none |
| 1200 | E7.1-ci | T3 | heavy-builder | 3 | E7.1a, F5.2, F5.3 | owner yes OD-45 |
| 1210 | E7.2-ci | T3 | heavy-builder | 3 | E7.1-ci, E7.2 | owner yes OD-45 |
| 1220 | E7.3-ci | T3 | heavy-builder | 2 | E7.1-ci, E6.5 | owner yes OD-45 |
| 1230 | E7.5 | T1 | small-task | 1 | E7.1-ci (and whichever of E7.2-ci, E7.3-ci merged) | owner yes OD-45 |
| 1240 | E8.1-ci | T2 | builder | 1.5 | E8.1b, F5.2, F5.3 | owner yes OD-45 |
| 1250 | E8.2-ci | T3 | heavy-builder | 3 | E8.2, F5.2, F5.3 | owner yes OD-45 |
| 1260 | E8.4 | T1 | small-task | 1 | - (at least one of E8.1-ci, E8.2-ci merged) | owner yes OD-45 |
| 1300 | C22.4a | T3 | heavy-builder | 5 | C22.1, C22.2b14, C22.3, C22.6a | ask first OD-29 |
| 1310 | C22.4b | T2 | builder | 2.5 | C22.4a | ask first OD-29 |
| 1320 | C22.5a | T3 | heavy-builder | 5 | C22.4a | ask first OD-29 |
| 1330 | C22.5b | T3 | heavy-builder | 5 | C22.5a | ask first OD-29 |
| 1340 | C22.5c | T3 | heavy-builder | 3 | C22.5a | ask first OD-29 |
| 1350 | C22.5d | T2 | builder | 1.5 | C22.4b | ask first OD-29 |
| 1360 | C22.7 | T2 | builder | 2.5 per language | C22.4b, C22.5b, C22.5c, C22.5d | ask first OD-29 |
| 1410 | F4.5a | T1 | small-task | 1 | A11, F4.2b, F4.4 | owner yes OD-1 |
| 1420 | F4.5b | T4 | critical-builder | 4.5 | F4.2a | owner yes OD-1 |
| 1430 | F4.5c | T1 | small-task | 1 | F4.5b, F4.2-prep, F4.2b, F4.4 | owner yes OD-1 |
| 1500 | F7.1a | T3 | heavy-builder | 3 | - | not built OD-34 |
| 1510 | F7.1c | T3 | heavy-builder | 3 | - | not built OD-34 |
| 1520 | F7.1b | T2 | builder | 1.5 | F7.1a, F7.1c | not built OD-34 |
| 1530 | F7.2 | T1 | small-task | 1 | - | not built OD-34 |
| 1590 | F2.5b | T2 | builder | 2.5 | F2.5a, E7.4; after the last lane | runs last |
| 1600 | F2.6 | T2 | builder | 1.5 | F2.5b | waits for the owner's pass |

Other areas' tasks these depend on: E6.5 (network-safety; the kit names it: "E7.3 needs E6.5").
From 0.5.0's own list: E7.4, F2.2, F5.2, F5.3, A11, F4.2-prep, F4.2a, F4.2b, F4.4. The C22.3 and
batch entries also wait on the built tasks of other plans that edit the same component, store and
lib files (chat-ui, screens, automation, projects-prompts, ask-my-folder, engine, network-safety,
confinement and the kit's own 0.5.0 tasks); those are file-order waits, listed per task in the JSON,
not design dependencies.
