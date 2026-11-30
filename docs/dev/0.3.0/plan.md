# harnessUI 0.3.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Each task is built by one builder and checked by one reviewer.

**Goal:** Fix the defects found in 0.2.2, build the Voice section, and bring the chat's look in line with Studio, with a startup animation.

**Architecture:** Three parts on one branch. Part 1 (Tasks F1 to F8) fixes verified defects, each with a test that fails first. Part 2 (Tasks V…) builds Voice from `docs/dev/0.3.0/voice-design.md`. Part 3 (Tasks C…) restyles the chat and adds a splash. The branch must be releasable after every task.

**Tech Stack:** Tauri 2, Rust workspace (`crates/*`, `src-tauri`), React 19, TypeScript, Tailwind 4, vitest, llama.cpp `llama-server` v1.1.0 (b12774).

**Spec:** `docs/dev/0.3.0/voice-design.md` for Part 2. For Part 1 the spec is the evidence in the two reports named in each task. For Part 3 it is `docs/dev/0.2.0/design.md` section 10 (Studio's design language).

## Global Constraints

- **The owner's words:** "Implement the voice and fix any bugs", "Fix up any and all features that need to be worked on", "very not user friendly", "everyday I find a new problem where things aren't supported". A screen must never offer something it then cannot do, and two parts of one screen must never contradict each other.
- **Test first.** Write the test, run it, see it fail for the stated reason, then write the code. Record the failing and the passing output in your report.
- **Words.** Every sentence a person reads is plain and short, with no jargon. Words that have a block in `src/lib/words.ts` go there. Rust error text follows the style of its neighbours. Never rename a button, a label or an accessible name unless the task says so.
- **Do not touch:** version numbers, `CHANGELOG.md`, `llama.lock.json`, catalog signatures or keys, the CSP in `src-tauri/tauri.conf.json`, `.github/workflows/release.yml`.
- **Trusted Types.** No `innerHTML`, `outerHTML`, `insertAdjacentHTML` or `dangerouslySetInnerHTML`. A new Radix part needs the allow-list test in `src/lib/trustedTypes*.test.ts` to pass.
- **Checks before you commit.** For webview changes: `npm run lint`, `npm run typecheck`, the vitest files you touched while iterating, then `npx vitest run` once. For Rust changes: `cargo fmt --all --check`, `cargo clippy -p <crate> --all-targets -- -D warnings` for each crate you changed, `cargo test -p <crate>` for each. When docs or pinned strings change: `python3 -I scripts/docs_test.py`.
- **Commits.** Small commits, each one sentence that says what changed and why, in plain words, starting with a verb. End every commit message with these two lines:
  `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`
  `Claude-Session: https://claude.ai/code/session_01ECiukS9aFEtUgaPjQcKL9q`
  Add files by path. Never `git add -A`, never `git commit -a`, never amend, rebase or push.
- **Stay in your lane.** Other builders work at the same time in other checkouts. Change only the files your task names, plus their tests. If you need a file outside that list, say so in your report instead of editing it.

## Evidence files

- Bug hunt: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-bughunt.md` (B1, M1 to M6, m1 to m9).
- Known items: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-known.md` (D1 to D17 and extras).

Each task names the sections it fixes. Read those sections first: they give the code path line by line. Check each line reference against the code before you rely on it.

---

# Part 1: fixes

### Task F1: Confirm boxes must wait for the answer

**Fixes:** bug hunt B1, and the Cancel part of m6.

**Why:** `tauri-plugin-dialog` replaces `window.confirm` with an async function. It returns a Promise, which is always truthy, so every "Are you sure?" in the app is skipped and the delete happens at once.

**Files:**
- Create: `src/lib/confirm.ts`, `src/lib/confirm.test.ts`
- Modify: `src/components/models/Installed.tsx`, `src/components/SkillsSettings.tsx`, `src/components/McpSettings.tsx`, `src/components/BrowserSettings.tsx`, `src/components/BackendDownloads.tsx`, `src/store/modelChange.ts`, their test files, `eslint.config.js`

**Interfaces:**
- Produces: `export async function confirmBox(question: string): Promise<boolean>` in `src/lib/confirm.ts`. It returns `true` only when `await window.confirm(question)` is exactly `true`. A rejected call returns `false`.

- [ ] **Step 1: the failing tests.** In `confirm.test.ts`: `confirmBox` returns `false` when `window.confirm` returns a Promise of `false`, `true` for a Promise of `true`, `true` for a plain `true`, `false` for a plain `false`, `false` when the call rejects. In each of the six callers' test files add one test where `window.confirm` is mocked with `mockResolvedValue(false)` (what the real app does) and assert the destructive IPC call (`deleteModel`, `deleteSkill`, `removeMcpServer`, `removeAgentBrowser`, `removePack`, and the model-change fallback's "yes" value) is **not** made; and one with `mockResolvedValue(true)` asserting it is made once. Run them and see the "not made" tests fail.
- [ ] **Step 2: the code.** Add `confirmBox`. At each of the six sites, `await confirmBox(...)` before the action. Make the surrounding handler `async` and keep its existing error handling. `BackendDownloads.tsx`'s `void ipc.cancelPackDownload(...)` must show a failure with the component's existing error state instead of dropping it.
- [ ] **Step 3: the guard.** In `eslint.config.js` add a `no-restricted-properties` rule (and `no-restricted-globals` for bare `confirm` and `alert`) that bans `window.confirm` and `window.alert` everywhere except `src/lib/confirm.ts`, with the message "Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait." If any `window.alert` is in use, list it in your report and leave it.
- [ ] **Step 4: checks and commit.** Run the webview checks. Commit.

### Task F2: A chat whose model is not loaded must not look ready

**Fixes:** bug hunt M1, m3, m8.

**Files:**
- Modify: `src/components/ChatView.tsx`, `src/components/RuntimeIndicator.tsx`, `src/components/ToolsPanel.tsx`, `src/store/app.ts` (only `newChat`'s choice of model), their tests. Words in `src/lib/words.ts` if a block fits.

**Required behaviour:**
1. For a chat on a local model, "ready", "starting" and "failed" apply only when the loaded model is this chat's model (`isLoadedNow` in `src/store/modelChange.ts` already answers that). Otherwise the header shows the not-loaded state with its Load action, and the message box is off with the reason "<model name> is not loaded. Choose Load at the top." The context meter, "Remembers about N words" and the Tools "unavailable" flag must not use another model's data.
2. While the chat's own model is loading, the reason reads "The model is still loading…", never "Choose a model to start chatting".
3. A new chat takes the loaded model when the open chat's model is not the loaded one.
4. In `ToolsPanel`, when tools are unavailable for the chat's model the switches are disabled and the token cost is hidden. The existing warning line stays.

- [ ] **Step 1: failing tests** for 1 to 4 in the components' existing test files (two local models A and B, A loaded, chat on B).
- [ ] **Step 2: the code.** Keep every pinned class token and `title` that `ChatView.test.tsx`, `RuntimeIndicator.test.tsx` and `UsageLine.test.tsx` assert.
- [ ] **Step 3: checks and commit.**

### Task F3: A refused send must not lose the message

**Fixes:** bug hunt M2, m1, m2, and the Stop part of m6. Do this after Task F2, in the same checkout.

**Files:**
- Modify: `src/components/Composer.tsx`, `src/components/ChatView.tsx` (the Composer's props and the Stop call), `src/components/MessageItem.tsx` (edit and resend), `src/store/app.ts` (`send`, `stop`, per-chat drafts), their tests.

**Required behaviour:**
1. `send` in the store resolves to `true` only when the backend accepted the message, and `false` on any refusal or when a reply is already running. The Composer clears the text, pictures, documents and chips only on `true`. On `false` everything stays as typed and the existing error banner shows the reason.
2. Edit and resend keeps its box open with the edited text when the resend is refused.
3. A local chat whose loaded model has no vision (`runtime.vision === false` while ready) shows "This model can't read pictures" under attached pictures and Send is off with that reason. Attaching documents is unaffected.
4. Drafts are per chat: text, chips, pictures and documents typed in chat A are not shown in chat B, and come back when A is opened again. They do not need to survive a restart.
5. Dropping more than the document limit shows the same kind of "only the first N were added" notice pictures get. One unreadable file in a drop no longer discards the readable ones (`Promise.allSettled`).
6. A failed Stop shows the error instead of nothing.

- [ ] **Step 1: failing tests** for 1 to 6.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task F4: Gated-model errors must point to a page that exists, and search must not dead-end

**Fixes:** bug hunt M3, M6, m4. Runs in the main checkout (it changes Rust and the webview).

**Files:**
- Modify: `src-tauri/src/downloads.rs`, `src-tauri/src/hub.rs`, `src-tauri/src/studio/errors.rs` (the seven "Settings → Models" strings and the tests that pin them), `src/components/models/Browse.tsx`, `src/components/models/RepoDetail.tsx`, `src/components/models/Downloads.tsx`, `src/components/ErrorBanner.tsx` if it needs an action prop, their tests.

**Required behaviour:**
1. Every message that named "Settings → Models" names "Settings → Hugging Face". Grep the whole repository for other mentions of a Settings page by a name the Settings dialog does not have, and fix those too. Add a Rust test that fails if any error text names a Settings page that is not in the dialog's list (read the list from `src/components/SettingsDialog.tsx` with `include_str!`, or pin the list in one place both sides use).
2. Where a `hf_needs_token` error is shown in the chat's Models screens (Browse, the repository page, a Downloads row), an *Open Settings* button opens Settings on the Hugging Face page, the way Studio's gate line does.
3. Typing `author/partial-name` in Browse searches. Only when the repository exists does its page open. A not-found repository id falls back to a search for the same text, with the results shown.
4. Search results never show the list for older text than what is in the box (a sequence guard, as `modelOptions` has), and "No matching models." does not flash before the first search has run.

- [ ] **Step 1: failing tests** (Rust for 1; vitest for 2 to 4).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (both the webview and the Rust checks; Rust crate is `app`).

### Task F5: Check free disk space before a download starts

**Fixes:** bug hunt M4. Runs in the main checkout after Task F4.

**Files:**
- Modify: `src-tauri/src/downloads.rs` (and a small shared helper if the free-space code in `crates/reverse/src/diskspace.rs` should move so both can use it), the DTO that carries a download plan to the webview if the page should show the line, `src/components/models/RepoDetail.tsx` and Studio's model detail for the line beside *Download*, their tests.

**Required behaviour:**
1. Before a chat or Studio download group is recorded, the app compares the bytes still to fetch (sizes minus what is already on disk) with the free space of the volume that holds the destination, plus a margin of 1 GiB. When it will not fit, nothing starts and the error says: "Not enough disk space: this needs <X> and <Y> is free on <drive or folder>. Free some space, then try again." with the code `disk_full`.
2. Resuming a paused download makes the same check for the remaining bytes.
3. When the free space cannot be read, the download starts as today.
4. The error shows where download errors already show. If it is cheap, the model's page also shows the line next to *Download* before the click; if that needs a new IPC field, add it only for the chat's repository page and say what you left out.

- [ ] **Step 1: failing tests** with a fake free-space reader (inject it the way `downloads.rs` injects its other dependencies).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task F6: Small things that fail quietly

**Fixes:** bug hunt m5, m6 (the parts not in F1 and F3), m7. Do this after Task F1, in the same checkout.

**Files:**
- Modify: `src/components/Sidebar.tsx`, `src/components/SettingsDialog.tsx` (the Updates section), `src/components/studio/EmptyStates.tsx`, `src/components/Welcome.tsx`, `src/store/app.ts` only for `setSearch`'s dropped rejection if Task F3 has not already fixed it (check first), their tests.

**Required behaviour:**
1. A chat's Rename and Delete buttons in the sidebar can be reached with the keyboard: they stay in the tab order and become visible on focus (`opacity`, not `display: none`). Keep the classes `Sidebar.test.tsx` pins.
2. A failed rename or delete of a chat, a failed open from Studio's empty state, and a failed update-status read each show the app's error notice instead of nothing. The Updates section shows "Couldn't check for updates." with *Try again* instead of vanishing.
3. Welcome's footer no longer says "Every action needs your approval" beside text about *Allow all*. It says: "It asks before it changes anything, unless you choose Allow all or Full access."

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task F7: The chat's Models screens must agree with what a click then does

**Fixes:** known items D1, D2, D3, D4, D5, D6, D7, and "early layout hidden in a file that is not the smallest". Runs in the main checkout after Task F5.

**Files:**
- Modify: `src-tauri/src/hub.rs`, `src-tauri/src/hub/compare.rs`, `src-tauri/src/models_cmd.rs`, `src-tauri/src/runtime_manager.rs` (only to carry the load-failure code to the status), `src-tauri/src/dto.rs`, `crates/models/src/arch.rs` if the rule lives there, `src/components/models/*`, `src/components/ModelPicker.tsx`, `src/components/RuntimeIndicator.tsx` or wherever *Try again* is offered, `src/lib/words.ts`, their tests, and `ARCHITECTURE.md` where it lists these as not done (run `scripts/docs_test.py`).

**Required behaviour** (each item's evidence and suggested fix are in the known-items report):
1. D3: a repository whose kind could not be read from anything shows "Download" only if the click will be allowed. When nothing can be read, the row says "Not checked yet" and the click reads the file's header first, as it does today, and then either starts or refuses with its words. No green promise before the check.
2. D2: after a load is refused because the runner cannot open the model (unknown kind, not for chat, early layout), the chat header does not offer *Try again*. It shows the reason and *Choose another model*.
3. D4: Compare judges a repository the way its page does (`page_architecture`), so a good repository is not "Not checked" because its smallest file is a helper.
4. D6: an installed speech, picture or early-layout file says so on its Installed row, with the same words its page uses.
5. D1: a model file opened from disk, or an installed row saved without a kind, is dimmed in the picker when the runner cannot open it. Read the file's header when it is opened or listed, not at load.
6. D5: the "tools" badge shows when the listing says the template has tools, even when the header read stopped before the template.
7. D7: the box says "an" before a kind that starts with a vowel sound.
8. When any file of a repository is in an early layout, its row says so before the click.

- [ ] **Step 1: failing tests** for each.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit**, one commit per item where they are separable.

### Task F8: A Studio page's summary and file names, and the test that flaked

**Fixes:** known items D15 and D14. Runs in the main checkout after Task F7.

**Files:**
- Modify: the Studio model detail components and the Rust that builds their summary and choices (find them from D15's evidence), `src-tauri/src/studio/lane.rs` and its test for D14, their tests.

**Required behaviour:**
1. D15: a Studio model's summary never shows raw badge text, and two choices never show the same file name: a choice that shares a name with another says what tells them apart (its folder, its size or its format).
2. D14: `one_local_job_at_a_time_while_cloud_runs_go_on_beside_it` no longer reads the fake engine's counter before the start is counted. Fix the ordering in the code if the status really is set too early (the report says `lane.rs:943` against `:974`); otherwise fix the test. Run it 200 times in a loop and record the result.

- [ ] **Step 1: failing tests** for 1; a loop that shows the flake for 2 if it can be shown.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

---

# Part 2: Voice

**Spec:** `docs/dev/0.3.0/voice-design.md`. Read the sections each task names.

**Maps (read the sections each task names; check line references against the code):**
- Code map: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-codemap.md`
- Engine facts at b12774: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-engine.md`
- Cloning check (may still be running when early tasks start): `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-clone.md`
- Real model files for tests, git-ignored: `/home/user/harnessUI/.cache/models/voice/` (Soprano, Kokoro and Tiny Voca pairs).

**Two lanes.** Tasks V1 to V10 are Rust and run one after another in the main checkout. Tasks W1 to W5 are the webview and run in a side checkout against the contract below, with the IPC layer mocked. Task X1 joins them.

**Privacy rule for every Voice task:** no log line, error `details`, or event may carry a path, a file name, a voice's name or any text to be spoken. Name things by id.

## The Voice contract

The webview's types live in `src/components/voice/types.ts`; the Rust DTOs in `src-tauri/src/voice/dto.rs` serialise to exactly these shapes (`#[serde(rename_all = "camelCase")]`, a Rust `Option` is `null`). `ErrorInfo` and `Licence` are the existing types (`src/lib/types.ts`, `src/components/studio/types.ts`).

```ts
export type CantRunReason = "noSpeechPart" | "newerEngine" | "songs" | "liveOnly" | "noBackbone" | "notRead";
export type VoiceVerdict =
  | { kind: "works"; family: string; familyName: string; clones: boolean; tried: boolean }
  | { kind: "cantRun"; reason: CantRunReason; projector: string | null };

export interface VoiceModel {                 // an installed voice model
  id: string;                                 // "catalog:<id>", "repo:<sha16>" or "local:<sha16>"
  name: string;
  family: string;                             // the projector type, e.g. "kokoro"
  familyName: string;                         // "Kokoro"
  clones: boolean;
  tried: boolean;
  voices: string[] | null;                    // built-in voices; null until the model has been loaded once
  defaultVoice: string | null;
  languages: string[];                        // language codes; empty when unknown
  sizeBytes: number;
  source: "catalog" | "search" | "import";
}
export interface SuggestedVoiceModel {
  catalogId: string; name: string; familyName: string; repo: string;
  clones: boolean; voicesNote: string; languagesNote: string; why: string;
  sizeBytes: number; licence: Licence;
  installedId: string | null;                 // the VoiceModel id when it is installed
  downloadGroup: string | null;               // the download group while it downloads
}
export interface VoiceModels { installed: VoiceModel[]; suggested: SuggestedVoiceModel[] }

export interface Voice {                      // a voice the person made
  id: string; name: string; language: string | null; transcript: string | null;
  seconds: number; createdAt: string;
}
export type VoiceChoice = { kind: "own"; voiceId: string } | { kind: "builtIn"; name: string } | { kind: "default" };

export interface VoiceClip {
  id: string; seq: number;                    // keep only an update with a higher seq
  text: string; firstLine: string;
  modelId: string | null; modelName: string;
  voiceLabel: string;                         // "Mira", "af_heart", "Mira, Tom", or "voice deleted"
  state: "working" | "done" | "stopped" | "failed";
  piecesDone: number; piecesTotal: number;
  seconds: number; error: ErrorInfo | null; notes: string[]; createdAt: string;
}
export interface VoiceClipsPage { clips: VoiceClip[]; next: string | null }

export interface VoicePrefs {
  prefsVersion: number; defaultModelId: string | null; defaultVoice: VoiceChoice;
  readAloud: boolean; readSpeed: number;      // 0.75 to 1.5
  keepLoadedMinutes: number;                  // 0 to 60, 0 = until quit
  runOn: "auto" | "processor"; folder: string | null;
}
export type VoicePrefsPatch = Partial<Omit<VoicePrefs, "prefsVersion">>;

export type ProcessorNote = "chatFillsCard" | "studioWorking" | "cardFailed";
export interface VoiceEngineStatus {
  state: "stopped" | "starting" | "ready" | "failed";
  modelId: string | null; onProcessor: boolean; note: ProcessorNote | null; error: ErrorInfo | null;
}

export interface ReferenceFile { index: number; name: string; seconds: number; peaks: number[]; error: string | null } // peaks: at most 1000 values from 0 to 1
export interface ReferencePart { file: number; start: number; end: number }  // seconds within that file
export interface ReferenceAnalysis { files: ReferenceFile[]; picked: ReferencePart[]; speechSeconds: number; problem: string | null }
export interface NewVoice { name: string; language: string | null; transcript: string | null; paths: string[]; parts: ReferencePart[]; consentVersion: number }
export interface Consent { version: number; text: string; warning: string }

export interface VoiceSearchResult { repo: string; downloads: number; likes: number; updated: string | null; licence: string | null; gated: boolean; verdict: VoiceVerdict | null } // null = not read yet
export interface VoicePair { backbone: string; mmproj: string; sizeBytes: number; label: string; fit: "comfortable" | "tight" | "tooBig" | "unknown" }
export interface VoiceRepoDetail { repo: string; revision: string; verdict: VoiceVerdict; pairs: VoicePair[]; chosen: number | null; licence: Licence | null; gated: boolean; installedId: string | null }
export interface VoiceFilesInspection { backbone: string | null; mmproj: string | null; verdict: VoiceVerdict; name: string; sizeBytes: number; insideModels: boolean }
```

Commands (`invoke` name, arguments in the webview's camelCase, result). Every command's first statement is `only_main_window(window.label())?;`.

| Command | Arguments | Result |
|---|---|---|
| `voice_models` | | `VoiceModels` |
| `voice_download_suggested` | `catalogId` | `string` (the download group) |
| `voice_model_prepare` | `id` | `VoiceModel` (loads it once so its voices are known) |
| `voice_model_delete` | `id` | |
| `voice_engine_status` | | `VoiceEngineStatus` |
| `voice_engine_stop` | | |
| `voice_prefs` | | `VoicePrefs` |
| `voice_set_prefs` | `patch: VoicePrefsPatch` | `VoicePrefs` |
| `voice_consent` | | `Consent` |
| `voice_voices` | | `Voice[]` |
| `voice_reference_analyze` | `paths: string[]` | `ReferenceAnalysis` |
| `voice_reference_preview` | `paths: string[]`, `parts: ReferencePart[]` | bytes (a WAV) |
| `voice_create_voice` | `voice: NewVoice` | `Voice` |
| `voice_rename_voice` | `id`, `name` | `Voice` |
| `voice_delete_voice` | `id` | |
| `voice_voice_reference` | `id` | bytes (a WAV) |
| `voice_clip_start` | `text`, `modelId`, `voice: VoiceChoice` | `VoiceClip` |
| `voice_clip_cancel` | `id` | |
| `voice_clips` | `before: string \| null` | `VoiceClipsPage` (30 a page, newest first) |
| `voice_clip_delete` | `id` | |
| `voice_clip_bytes` | `id` | bytes (a WAV) |
| `voice_clip_save_as` | `id`, `path` | |
| `voice_speak` | `requestId`, `text`, `modelId: string \| null`, `voice: VoiceChoice \| null` | bytes (a WAV); `null` means the defaults in the prefs |
| `voice_speak_cancel` | `requestId: string \| null` | (`null` cancels every read-aloud request) |
| `voice_search` | `text` | `VoiceSearchResult[]` |
| `voice_repo` | `repo` | `VoiceRepoDetail` |
| `voice_download_repo` | `repo`, `revision`, `backbone`, `mmproj` | `string` (the download group) |
| `voice_inspect_files` | `paths: string[]` | `VoiceFilesInspection` |
| `voice_add_files` | `backbone`, `mmproj`, `mode: "copy" \| "inPlace"` | `VoiceModel` |

Events to the main window: `voice-engine` (`VoiceEngineStatus`), `voice-clip` (`VoiceClip`), `voice-models-changed` (no payload: re-read `voice_models`). Download progress is the existing `download-progress` event; `DownloadGroupDto` gains `voiceModelId: string | null`.

Error codes the webview may test: `voice_no_model` (nothing installed, or the default is gone), `voice_not_cloning` (an own voice asked of a model that does not clone), `voice_engine_failed`, `voice_cancelled`, `voice_text_empty`, `voice_name_taken`, `voice_name_invalid`, `voice_consent_missing`, `voice_audio_too_short`, `voice_audio_unreadable`, `voice_cant_run`.

Words. Every sentence the webview shows is in a `VOICE` block of `src/lib/words.ts` and pinned in `src/lib/words.test.ts` (map 2.10). Rust error sentences are in `src-tauri/src/voice/errors.rs`, one function a sentence, in the style of `studio/errors.rs`.

---

### Task V1: Voice text and WAV code

**Spec:** design 6.5 and 6.9. No I/O, no engine.

**Files:**
- Create: `crates/voice/Cargo.toml`, `crates/voice/src/lib.rs`, `crates/voice/src/text.rs`, `crates/voice/src/wav.rs`. Modify: the root `Cargo.toml` (workspace member, and `voice = { path = "crates/voice" }` in the workspace dependencies the way the other crates are listed), `Cargo.lock` (by cargo).

**Interfaces (produces):**
```rust
// text.rs
pub const MAX_PIECE_CHARS: usize = 300;
pub struct Piece { pub text: String, pub voice: Option<usize> /* index into `names` */, pub ends_paragraph: bool }
pub struct Split { pub pieces: Vec<Piece>, pub unknown_names: Vec<String> }
/// `names`: the person's voice names; empty when the model does not clone (then "Name:" lines are plain text).
pub fn split(text: &str, names: &[&str]) -> Split;
// wav.rs
pub const SOFTWARE: &str = "harnessUI";
pub const AI_COMMENT: &str = "Made with an AI voice";
pub struct Pcm { pub rate: u32, pub samples: Vec<i16> }           // mono
pub enum WavError { NotWav, Unsupported(&'static str), Truncated }
pub fn parse(bytes: &[u8]) -> Result<Pcm, WavError>;               // 16-bit PCM, 1 or 2 channels (2 are averaged); tolerates a data size of 0xFFFFFFFF
pub fn write(pcm: &Pcm) -> Vec<u8>;                                // RIFF/WAVE, fmt, LIST/INFO (ISFT = SOFTWARE, ICMT = AI_COMMENT), data
pub fn label(bytes: &[u8]) -> Option<(String, String)>;            // (ISFT, ICMT) of a WAV
pub fn silence(rate: u32, seconds: f32) -> Vec<i16>;
pub const SENTENCE_GAP: f32 = 0.25; pub const PARAGRAPH_GAP: f32 = 0.6;
pub fn join(pieces: &[(Pcm, bool /* ends a paragraph */)]) -> Result<Pcm, WavError>;  // all pieces must share one rate
```

**Rules for `split`:** sentences end at `.`, `!`, `?`, `…` followed by whitespace or the end, and at line breaks; an empty line ends a paragraph. A piece is at most `MAX_PIECE_CHARS` characters (count `char`s): a longer sentence is cut at the last comma or semicolon before the limit, else at the last space, else at the limit. Short neighbouring sentences are **not** merged. A line that, after trimming, starts with one of `names` (case-insensitive) followed by `:` is spoken in that voice without the name; the voice holds until the end of that line only. `unknown_names` lists, once each, the names of lines shaped like `Name: words` (a name of 1 to 40 characters with no colon, starting with a letter) that match no voice, and only when at least one other line did match a voice. Whitespace-only text gives no pieces.

- [ ] **Step 1: failing tests** in each module: every rule above with exact inputs and outputs (for example `split("Hi. Mira: Where were you?\nBob: Here.", &["Mira"])` gives three pieces, the second with `voice: Some(0)` and text `Where were you?`, the third with text `Bob: Here.`, and `unknown_names == ["Bob"]`); a 700-character sentence without commas; Unicode text; `write` then `parse` round-trips samples and rate; `label(write(..))` is `("harnessUI", "Made with an AI voice")`; chunk sizes are even-padded; `join` puts 0.25 s and 0.6 s of zeros between pieces and refuses mixed rates; `parse` of a real file: `/home/user/harnessUI/.cache/models/voice/` holds no WAV, so build fixtures in the test.
- [ ] **Step 2: the code.** No dependency.
- [ ] **Step 3: checks and commit** (`cargo test -p voice`, clippy, fmt).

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

### Task V4: Talking to the engine, and a test against the real one

**Spec:** design 5 and 6.2. Maps: code map 5.1 to 5.3, 5.5 items 6 and 7, 10.1 (the bump list test), 10.3 (CI); engine facts 1 and 4.

**Files:**
- Create: `crates/runtime/src/llama/tts.rs`, `crates/runtime/tests/llama_voice.rs`, `scripts/fetch_test_voice.py` and `scripts/fetch_test_voice_test.py`. Modify: `crates/runtime/src/llama/mod.rs`, `crates/runtime/src/lib.rs` (re-exports), `crates/runtime/src/llama/launch.rs` only if a speech launch needs a field, `.github/workflows/ci.yml` (fetch step, cache path and key, the env vars on Linux and in the Windows and macOS job), `ARCHITECTURE.md` 7.1 (the bump list names the new test), and whatever `scripts/docs_test.py` pins about that list.

**Interfaces (produces):**
```rust
pub struct SpeechInfo { pub speaks: bool, pub voices: Vec<String> }
pub async fn speech_info(base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError>;   // GET /v1/models (output_modalities has "audio") and GET /props (voices, absent = empty)
pub struct TtsRequest { pub input: String, pub lang: Option<String>, pub voice: Option<String>, pub speaker_ref_wav: Option<Vec<u8>>, pub speaker_ref_text: Option<String>, pub seed: Option<i64>, pub n_predict: Option<i32> }
pub enum TtsError { Http { status: u16, message: String }, NotSpeech /* 501 */, Io(String), Cancelled }
pub async fn speak(base_url: &str, api_key: &str, request: &TtsRequest, timeout: Duration) -> Result<Vec<u8>, TtsError>;   // POST /tts, response_format "wav"; a reference goes as a multipart file part; dropping the future closes the connection
```

**Required behaviour:**
1. Requests go through `loopback_client_builder()` with the bearer key. The server's JSON error message is carried in `Http.message` (it is the engine's text, not the person's).
2. `scripts/fetch_test_voice.py DIR` fetches the two Soprano files pinned by revision, size and SHA-256 (engine facts 5.1), in the style of `scripts/fetch_test_model.py`, and prints the two paths as `TEST_VOICE_GGUF=...` and `TEST_VOICE_MMPROJ=...` lines; a file already there with the right hash is not fetched again.
3. `llama_voice.rs` reads `LLAMA_SERVER_BIN`, `TEST_VOICE_GGUF`, `TEST_VOICE_MMPROJ` and skips with a note when one is unset, like `llama_server.rs`. It starts the server **through `runtime::llama::server::start`** with a `LaunchConfig` whose `mmproj` is set, on the processor, and asserts: the start succeeds (if `server::start` refuses a speech server, fix the cause in the runtime crate and say what it was); `speech_info` says it speaks and has no voices; `speak("Hello, this is a test.")` returns bytes that `voice::wav::parse` reads as 32000 Hz with between 0.5 and 10 seconds of sound and non-silent samples; an empty `input` is `Http{400}`; a wrong key is `Http{401}`; the same server started **without** the mmproj gives `speaks == false` and `speak` gives `NotSpeech`. Add `voice` as a dev-dependency of `runtime` for the parse.
4. CI sets the two variables wherever it sets `TEST_GGUF`, and caches the files.

- [ ] **Step 1: the failing test** (run it locally with `LLAMA_SERVER_BIN=/home/user/harnessUI/.cache/llama-linux/llama-server TEST_VOICE_GGUF=/home/user/harnessUI/.cache/models/voice/Soprano-1.1-80M-Q8_0.gguf TEST_VOICE_MMPROJ=/home/user/harnessUI/.cache/models/voice/mmproj-Soprano-1.1-80M-F16.gguf cargo test -p runtime --test llama_voice`).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (also `python3 -I scripts/fetch_test_voice_test.py` and `python3 -I scripts/docs_test.py`).

### Task V5: The voice engine in the app

**Spec:** design 6.2, 6.7, 6.9. Maps: code map 3 (commands), 4.2 and 4.3 (lease, quit, update), 5.4 and 5.5 (the chat slot, a second child), 7.2 (prefs).

**Files:**
- Create: `src-tauri/src/voice/{mod.rs, engine.rs, prefs.rs, errors.rs, dto.rs, commands.rs}`. Modify: `src-tauri/src/lib.rs` (module, state, handlers, the exit block), `src-tauri/commands.list`, `src-tauri/capabilities/main.json`, `src-tauri/src/children.rs` (a second slot), `src-tauri/src/runtime_manager.rs` and `src-tauri/src/gpu_lease.rs` (the two hooks below, as small as they can be), `src-tauri/src/updates.rs` (stop before install), `src-tauri/Cargo.toml` (`voice` dependency).

**Interfaces (produces):**
```rust
pub struct VoiceEngine { /* private */ }
impl VoiceEngine {
    pub fn new(deps: EngineDeps) -> Arc<Self>;                    // deps are traits so tests use fakes: start a server, read free memory, the clock, emit status
    pub async fn ensure(&self, model: &VoiceModelRow) -> AppResult<Running>;   // starts or reuses; switches model; placement per design 6.2; one retry on the processor after a failed start on the card
    pub async fn speak(&self, model: &VoiceModelRow, request: TtsRequest, cancel: CancellationToken) -> AppResult<Vec<u8>>;   // ensure + tts::speak, one request at a time, marks last use
    pub async fn stop(&self);                                     // idempotent
    pub async fn stop_if_on_card(&self);                          // called before a chat load and before a Studio job
    pub fn status(&self) -> VoiceEngineStatus;
}
pub struct Running { pub base_url: String, pub api_key: String, pub info: SpeechInfo, pub on_processor: bool }
// prefs.rs: VoicePrefs, VoicePrefsPatch, load(store), save(store, &prefs), PREFS_KEY = "voicePrefs", PREFS_VERSION = 1; voice_folder(app, &prefs) -> PathBuf (default <home>/<app name>/voice)
```
Commands in this task: `voice_engine_status`, `voice_engine_stop`, `voice_prefs`, `voice_set_prefs`.

**Required behaviour:**
1. Everything in design 6.2, including the idle stop (a timer checked against the last use; `keepLoadedMinutes` 0 never stops), one restart after a crash, the three processor notes, and the `voice-engine` event on every change of status.
2. After a start, `speech_info.speaks` must be true; otherwise the server is stopped and the error is `voice_engine_failed` with words that say the model's speech part did not load.
3. The engine's process has its own slot in `children.rs`: tracking it never unregisters the chat server, and the reverse.
4. A chat model load calls `stop_if_on_card` before it measures free memory, and so does a Studio job taking the card. A voice engine on the processor is left running. Neither hook may fail or delay the load by more than the stop itself.
5. The engine stops in the app's exit block and before an update install.
6. `voice_set_prefs` validates (`readSpeed` 0.75 to 1.5, `keepLoadedMinutes` 0 to 60, a `folder` that is writable) and refuses the rest with plain words.
7. A test like Studio's "listed, granted, registered" test covers every command in a `VOICE_COMMANDS` list, and asserts each command's first statement is the main-window check. Later tasks add their commands to that list.

- [ ] **Step 1: failing tests** with fake deps: placement (fits on the card, does not fit, no card, `runOn: processor`, Studio working), the retry on the processor, the idle stop with a fake clock, a model switch, `stop_if_on_card` on the card and on the processor, a crash and one restart, a server that does not speak, prefs validation and round-trip, the commands test.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (`cargo test -p app --lib voice`, then `cargo test -p app --lib` once, clippy for `app`, fmt, `bash scripts/check-spawn.sh`).

### Task V6: Voice models: list, download, delete

**Spec:** design 6.3 (all but search and bring-your-own). Maps: code map 4.4 (the delete rule), 6.3 (`GroupMeta`, `register_model`), 6.4 and 6.5; bug hunt M4 is fixed by Task F5, so reuse its free-space check.

**Files:**
- Create: `src-tauri/src/voice/models.rs`. Modify: `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs}`, `src-tauri/src/downloads.rs` (a `voice: Option<VoiceGroup>` meta branch and `voice_model_id` on the DTO), the places that build "files in use by an installed model" sets (code map 4.4), `src-tauri/src/hub.rs`, `src-tauri/src/models_cmd.rs`, `src-tauri/src/studio/errors.rs`, `src/lib/words.ts` and the tests that pin "nothing in this app uses it" (code map section 11, item 7), `ARCHITECTURE.md` where it quotes that sentence.

Commands: `voice_models`, `voice_download_suggested`, `voice_model_prepare`, `voice_model_delete`.

**Required behaviour:**
1. `voice_models` lists installed rows and the catalog's entries, each suggestion carrying `installedId` or `downloadGroup` when they apply.
2. `voice_download_suggested` starts one download group of the two files into the models folder (`<models>/<owner>/<repo>/...` as chat downloads are placed), verified by size and SHA-256. When the group finishes, both headers are read from disk; the verdict must be `Works`; the row is inserted and `voice-models-changed` is emitted. A refused model removes only the files this group wrote and shows why. A voice download never registers a chat model or a Studio model.
3. `voice_model_prepare` loads the model in the engine, stores its `voices` and `defaultVoice` (the mmproj's `clip.gen.audio.default_voice`, else the first voice), and returns the row.
4. `voice_model_delete` stops the engine if it holds that model, deletes the row, then removes only files no chat, Studio or voice model uses and no download is writing, and never a `local` file. Chat and Studio deletes treat voice files as in use.
5. In the chat's Models screens a speech kind that is in `FAMILIES` as `Speech` reads "This is a voice model. Get it in Voice." with an *Open Voice* button (`app:open-voice` event); "nothing in this app uses it" stays only for kinds Voice cannot run.

- [ ] **Step 1: failing tests** (fake download completion in the style of the generator tests in `downloads.rs`; delete-rule tests with shared folders).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task V7: Clips and reading aloud

**Spec:** design 6.5 and 6.6 (the backend half), 5.1. Maps: code map 2.7 (`studio_output_bytes` as the pattern for bytes), 4.4 (folders).

**Files:**
- Create: `src-tauri/src/voice/{clips.rs, speak.rs}`. Modify: `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs, mod.rs}`, `src-tauri/src/lib.rs`, `src-tauri/commands.list`, `src-tauri/capabilities/main.json`, `docs/dev/0.3.0/voice-design.md` section 5.1 (record what `recon-clone.md` found, in the design's plain style).

Commands: `voice_clip_start`, `voice_clip_cancel`, `voice_clips`, `voice_clip_delete`, `voice_clip_bytes`, `voice_clip_save_as`, `voice_speak`, `voice_speak_cancel`.

**Required behaviour:**
1. `voice_clip_start` validates (text not empty, a model installed, an own voice only with a model that clones), inserts a `working` row, returns it, and works in a background task: split with `voice::text::split` (names only for a cloning model), one `engine.speak` per piece with the clip's seed, the reference WAV and transcript for an own voice, the voice name for a built-in one, `lang` from the voice's language when the model takes one; parse each WAV; after each piece update the row and emit `voice-clip` with a higher `seq`; at the end join, write `<Voice folder>/clips/YYYY-MM/<id>.wav` through `.partial/`, mark `done`.
2. Cancel stops after the current request is dropped, keeps the pieces made as a `stopped` clip (or deletes the row when none was made). A failure keeps the pieces as `failed` with the error. One clip works at a time; a second waits its turn in order.
3. At start-up, clips left `working` by a crash become `failed` with "The app closed while this was being made."
4. `voice_clip_bytes` returns the file's bytes by id. `voice_clip_save_as` copies the file to the chosen path. `voice_clip_delete` removes the row and the file the app made.
5. `voice_speak` speaks one piece of at most 2,000 characters (longer is split and joined) with the prefs' defaults when `modelId` or `voice` is null, and returns the WAV; nothing is stored. `voice_speak_cancel` drops matching requests, which then fail with `voice_cancelled`.
6. Use what the cloning check found: the longest reference, whether to send `speaker_ref_text`, the `lang` values, and an `n_predict` when a piece could otherwise be cut short. If `recon-clone.md` does not exist yet, build to the design and say so in your report.

- [ ] **Step 1: failing tests** with a fake engine (a trait over `VoiceEngine::speak`): the order of pieces and their voices, the join, progress events and `seq`, cancel at piece 2 of 5, a failure at piece 3, the queue of two clips, the start-up repair, save-as, delete, speak with defaults, speak cancel, every validation error.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task V8: Making a voice from audio

**Spec:** design 6.4 and 6.9. Maps: code map 10.2 (deny, notices), 4.6 (the spawn rule).

**Files:**
- Create: `crates/voice/src/{decode.rs, reference.rs}`, `src-tauri/src/voice/voices.rs`. Modify: `crates/voice/Cargo.toml` (`symphonia` with only the mp3, wav, flac, ogg and vorbis features, `rubato`), `Cargo.lock`, `THIRD-PARTY-NOTICES.md` (by `python3 scripts/notices.py`), `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs}`, `src-tauri/src/lib.rs`, `src-tauri/commands.list`, `src-tauri/capabilities/main.json`.

**Interfaces (produces):**
```rust
// decode.rs
pub const REFERENCE_RATE: u32 = 24_000;
pub struct Decoded { pub samples: Vec<f32> /* mono, 24 kHz */, pub seconds: f64 }
pub enum DecodeError { Unreadable, TooShort, TooLong, TooBig }
pub fn decode_file(path: &Path) -> Result<Decoded, DecodeError>;   // at most 500 MB on disk, at most 30 minutes
// reference.rs
pub const MAX_REFERENCE_SECONDS: f64 = 20.0; pub const MIN_SPEECH_SECONDS: f64 = 10.0; pub const GAP_SECONDS: f64 = 0.2;
pub struct Part { pub file: usize, pub start: f64, pub end: f64 }
pub fn peaks(samples: &[f32], points: usize) -> Vec<f32>;
pub fn speech_seconds(samples: &[f32]) -> f64;
pub fn pick(files: &[&[f32]]) -> Vec<Part>;                         // the clearest stretches, at most MAX_REFERENCE_SECONDS in total
pub fn build(files: &[&[f32]], parts: &[Part]) -> Vec<i16>;         // joined with gaps, trimmed of silence at both ends, peak-normalised to -1 dBFS
pub const CONSENT_VERSION: u32 = 1;
pub const CONSENT_TEXT: &str = "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people.";
pub const CONSENT_WARNING: &str = "Cloning a public figure, or anyone who has not agreed, is not allowed.";
```
Commands: `voice_consent`, `voice_voices`, `voice_reference_analyze`, `voice_reference_preview`, `voice_create_voice`, `voice_rename_voice`, `voice_delete_voice`, `voice_voice_reference`.

**Required behaviour:**
1. `pick` scores 0.5-second windows by loudness, penalises silence and clipping (samples at or near full scale), and prefers long unbroken speech; it returns parts in time order, none shorter than 1 second. On a made-up signal (speech-like noise bursts between silences, one burst clipped) it picks the clean bursts and not the clipped one or the silence.
2. `voice_reference_analyze` decodes each path (off the async runtime's worker threads), returns a file's `error` in plain words when it cannot be read and goes on with the others, sets `problem` when the speech totals under 10 seconds, and returns `name` as the file's name only (never the folder).
3. `voice_create_voice` checks the name (1 to 40 characters, no colon, unique without regard to case), requires `consentVersion == CONSENT_VERSION`, builds the reference, writes `<Voice folder>/voices/<id>/reference.wav` (24 kHz mono 16-bit, with the AI label), and stores the row of design 6.4. The source files are hashed for the record; their paths and names are not stored.
4. Rename keeps the rules of the name. Delete removes the folder the app made and the row.
5. `cargo deny check` passes with the new crates, and the notices file is regenerated.

- [ ] **Step 1: failing tests:** decode a WAV, an MP3-free set built in the test (write a WAV and a FLAC-free fallback: test MP3, FLAC and OGG only if small fixtures can be made without a new dependency; otherwise test WAV fully and say so), resample 44.1 kHz stereo to 24 kHz mono within tolerance, the limits, `pick` and `build` on made-up audio, every name rule, consent missing, the stored row carries no path.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (also `python3 scripts/notices.py --check` and, if `cargo-deny` is installed, `cargo deny check licenses`).

### Task V9: Search Hugging Face and bring your own files

**Spec:** design 6.3 ("Search and detail", "Bring your own"). Maps: code map 6.2 (`HfClient`, `classify`, `fetch_head`), 6.6 (`@imported`), 4.4.

**Files:**
- Create: `src-tauri/src/voice/{search.rs, import.rs}`. Modify: `crates/models/src/hf.rs` (a text-to-speech GGUF search beside the Studio searches), `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs, models.rs}`, `src-tauri/src/lib.rs`, `src-tauri/commands.list`, `src-tauri/capabilities/main.json`.

Commands: `voice_search`, `voice_repo`, `voice_download_repo`, `voice_inspect_files`, `voice_add_files`.

**Required behaviour:**
1. `voice_search` asks Hugging Face for GGUF repositories with the text-to-speech and text-to-audio tags (and the plain text search when a query is typed), merges them without duplicates, and reads each result's verdict from its smallest mmproj's first 64 KiB with `fetch_head` and `gguf::read_prefix`, at most 4 reads at a time, at most 30 results, cached by repository, revision and file. A result whose read failed has `verdict: null` or `cantRun{notRead}`; a repository with no mmproj is `noSpeechPart`.
2. `voice_repo` lists every backbone and mmproj pair (`classify`, with each mmproj judged by its own header), the fit of each against the computer (the same sizes rule as the engine's placement, against total memory), the chosen pair (the smallest backbone that is comfortable, with the first speech mmproj), the licence, and whether it is installed. A full repository id typed into search opens it this way.
3. `voice_download_repo` downloads the chosen pair as Task V6's group does, with the revision pinned.
4. `voice_inspect_files` takes one or two paths: with one, it looks beside it for the other half (an mmproj beside a backbone, a backbone beside an mmproj) and judges by headers. `voice_add_files` registers the pair where it is, or copies both into `@imported/<sha16>/`, as Studio's import does, with the delete rule that never removes a person's own file.

- [ ] **Step 1: failing tests** (a fake `HfClient` transport as the hub tests use; scratch folders for the files).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task V10: Voice in the docs

**Spec:** design 6.10. Map: code map 10.1.

**Files:**
- Modify: `ARCHITECTURE.md` (a Voice section beside Studio's; the 13.6 table row; the Settings pages list), `SECURITY.md`, `README.md` (a Voice paragraph, separate from Studio's), `scripts/docs_test.py` (a `VoiceDocs` class).

**Required behaviour:** the docs say what the code does, in the project's plain style. `docs_test.py` reads `CONSENT_TEXT`, `AI_COMMENT` and the loopback rule from the code and fails when a doc quotes them differently; it checks that README, SECURITY and ARCHITECTURE each say nothing leaves the computer for Voice; and it checks the Voice section names the files that exist.

- [ ] **Step 1: the failing docs tests.**
- [ ] **Step 2: the docs.**
- [ ] **Step 3: checks and commit.**

---

### Task W1: The Voice section's shell and first run

**Spec:** design 6.1 and 6.3 (suggested models). Maps: code map 1 (the shell and its tests), 2 (Studio's structure, to copy), 3.5, 8.

**Files:**
- Create: `src/components/voice/{api.ts, types.ts, VoiceView.tsx, VoiceBoundary.tsx, TopBar.tsx, EmptyStates.tsx, SuggestedModels.tsx}` and tests, `src/store/voice.ts` and its test. Modify: `src/store/studio.ts` (`view` gains `"voice"`, with `showVoice()`), `src/App.tsx`, `src/components/Sidebar.tsx`, `src/components/ShortcutsDialog.tsx`, `src/components/CrashNotice.tsx`, `src/lib/words.ts` (a `VOICE` block, `VOICE_NAV`, `CRASH.where.voice`), their tests (`App.test.tsx`, `App.boundaries.test.tsx`, `Sidebar.test.tsx`, `words.test.ts`), `e2e/preview/mock/ipc.ts`.

**Required behaviour:**
1. `types.ts` and `api.ts` hold the whole contract above: every type, one typed function per command, and the three events. Only `api.ts` calls `invoke` and `listen`.
2. A Voice button sits in the sidebar between Studio and Settings (`aria-label="Voice"`, `title="Voice (Ctrl+J)"`, `aria-current="page"` while shown). Ctrl+J opens Voice and focuses its text box; the shortcut is listed in the shortcuts dialog. The event `app:open-voice` opens it (detail `"models"` opens *Get models*). Chat stays mounted and hidden, as it is for Studio. Esc does not stop a clip.
3. The store reads `voice_models`, `voice_voices`, `voice_prefs`, `voice_engine_status` and the first page of clips when Voice is first shown, follows the three events and `download-progress`, and exposes actions for every command. Errors go to a banner in the section, never nowhere.
4. With no model installed the section shows "Get a voice model" and the suggested models as cards (name, what it is for, voices, languages, size, licence badge, Download). A download shows progress with Pause and Cancel, then *Use it*. With a model installed the section shows the layout of 6.1 with placeholders this task leaves for W2 (the composer and the clips list are separate components that W2 fills; render a plain "Nothing made yet." card for now).
5. A processor note from the engine status shows as one line under the top bar, with the words of design 6.2.
6. The preview harness's mock answers the Voice commands with believable data (no model; one model with voices; clips in every state).

- [ ] **Step 1: failing tests** (the shell tests the code map lists in 1.6; the store; the empty state and a download's states).
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot the section** in the preview harness, light and dark, 1200×800 and 720×480; look; adjust.
- [ ] **Step 4: checks and commit.**

### Task W2: Making clips: the composer, the pickers, the clips

**Spec:** design 6.1, 6.4 ("Built-in voices"), 6.5. Maps: code map 2.4 to 2.7.

**Files:**
- Create: `src/components/voice/{Composer.tsx, VoicePicker.tsx, ModelChip.tsx, ModelSheet.tsx, ClipCard.tsx, Player.tsx, Clips.tsx, useClipUrl.ts}` and tests. Modify: `src/components/voice/VoiceView.tsx`, `src/store/voice.ts`, `src/lib/words.ts`.

**Required behaviour:**
1. The composer mirrors Studio's: the text box (15 px, grows to 10 lines), a character count, the voice picker and model chip as composer chips, and Create (`btn-primary h-9 rounded-full px-5`). Create is off with a stated reason when there is no text, no model, or an own voice is chosen with a model that does not clone. Ctrl+Enter creates. The hint about "Name:" lines shows once the person has two or more voices and the model clones; with a model that does not clone and a text that has such lines, the hint says they will be read as plain text.
2. The voice picker lists the person's voices first, then the model's built-in voices under the model's name; with a model that does not clone the person's voices are greyed with "This model can't use your voices. Pick a model that clones."; with a model whose voices are not known yet it shows "Getting this model's voices…" and calls `voice_model_prepare`. It has *Make a voice from your audio* (opens W3's dialog; until W3 lands, a disabled item with no dead click is not acceptable: leave the entry out behind a prop W3 turns on).
3. The model sheet lists installed models with what each does and its size, a Delete on each (through `confirmBox`), and *Get more models*.
4. A clip card shows the first line, the voice, the model, the length, and by state: working ("Speaking 3 of 12…", a progress bar, Cancel), done (the player, *Save as…*, *Copy text*, *Make again*, *Delete*), stopped and failed (what was made, playable, with the label or the error and *Make again*). Notes such as "No voice called 'Bob'" show on the card.
5. The player is a plain `<audio>` on a blob URL fetched by clip id (`useClipUrl`, like Studio's `useOutputUrl`), with play and pause, a seek bar, the time, and a speed choice of 0.75×, 1×, 1.25×, 1.5×. Only one clip plays at a time. The blob URL is revoked when the card unmounts.
6. Clips page 30 at a time with *Show older*.

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot, look, adjust.**
- [ ] **Step 4: checks and commit.**

### Task W3: The Make a voice dialog

**Spec:** design 6.4. Map: code map 2.9 (dialogs), bug hunt B1 (use `confirmBox`).

**Files:**
- Create: `src/components/voice/{MakeVoice.tsx, Waveform.tsx, VoicesList.tsx}` and tests. Modify: `src/components/voice/{VoicePicker.tsx, EmptyStates.tsx, VoiceView.tsx}`, `src/store/voice.ts`, `src/lib/words.ts`.

**Required behaviour:**
1. Three steps in one Radix dialog, with Back and Next, and a step line ("1 Add audio · 2 Choose the clip · 3 Name and confirm").
2. **Add audio:** *Choose files* (the Tauri file dialog, filtered to mp3, wav, flac, ogg) and drop onto the dialog; the limits and the recommendation in words; each file listed with its length or its error; *Remove* on each; Next is off with the reason while the speech totals under 10 seconds.
3. **Choose the clip:** one canvas waveform per file drawn from `peaks`, the picked parts highlighted; drag a part's ends to resize, drag its middle to move, a button to remove it, click-drag on empty waveform to add one; the total length shown against the 20-second limit, Next off with the reason above it or at zero; *Play the reference* plays `voice_reference_preview`. Every pointer action has a keyboard way (parts are focusable; arrow keys move an end by 0.1 s, Delete removes).
4. **Name and confirm:** the name with its rules shown as the person types (taken, a colon, too long), the language (a select of the chosen model's languages plus "Not set"), "What the clip says (optional)", the consent text and warning from `voice_consent`, the tick. Save is off until the name is valid and the tick is on.
5. After Save the dialog says the voice was made and plays a sample through `voice_speak` with the installed cloning model; with no cloning model installed it offers the two suggested ones with Download. A failure of the sample does not undo the voice.
6. `VoicesList` (in the voice picker's "Manage voices" and in Settings later) lists the person's voices with *Play* (the reference), *Rename* and *Delete* (through `confirmBox`).
7. No `innerHTML`; the canvas is drawn with the 2D API; colours come from the CSS variables.

- [ ] **Step 1: failing tests** (the steps' gates, part editing by keyboard, the name rules, consent, the after-save states).
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot each step, look, adjust.**
- [ ] **Step 4: checks and commit.**

### Task W4: Read aloud in chat, and Settings → Voice

**Spec:** design 6.6 and 6.7. Maps: code map 8 and 9.

**Files:**
- Create: `src/lib/speech.ts` and its test (markdown to speech text; sentence cutting for a growing text), `src/store/readAloud.ts` and its test, `src/components/ReadAloudButton.tsx`, `src/components/settings/VoiceSettings.tsx` and tests. Modify: `src/components/MessageItem.tsx` (the button after Copy), `src/components/ChatView.tsx` only if the auto-read hook must mount there, `src/components/SettingsDialog.tsx`, `src/components/SettingsDialog.test.tsx`, `e2e/m8_offline.py` (`SETTINGS_PAGES`), `src/lib/words.ts`.

**Required behaviour:**
1. `speechText(markdown)` gives the plain text of design 6.6 using the markdown parser already in the bundle (no new dependency in `package.json`): code blocks become "Code block.", tables "Table.", links their text, images their alt text, no markdown marks, no HTML.
2. `readAloud` store: `play(messageId, text)`, `stop()`, `state` per message (`idle`, `loading`, `playing`, `error`), one message at a time. It cuts the text into sentences, asks `voice_speak` for the next piece while the current one plays, plays each WAV through one `Audio` element at the prefs' speed, and cancels with `voice_speak_cancel` on stop. Blob URLs are revoked.
3. The speaker button shows on a finished reply with text. States: idle (speaker icon, "Read aloud"), loading (spinner, "Getting the voice ready…"), playing (stop icon, "Stop reading"). With no voice model it opens Voice and shows "Get a voice model to read replies aloud." An error shows under the reply with the engine's words.
4. With *Read replies aloud* on, a streaming reply in the open chat is read as whole sentences arrive (subscribe to the growing text; never read a half sentence until the reply ends); a new send, Stop, or a chat switch stops it.
5. Settings → Voice, after Studio, holds design 6.7's controls, one change one patch, with the processor note and *Manage voices* (the list from W3 when it exists). `SettingsDialog.test.tsx`'s section list and `e2e/m8_offline.py`'s `SETTINGS_PAGES` gain "Voice" in the same place.

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

### Task W5: Get models: search, detail, and adding files

**Spec:** design 6.3. Maps: code map 2.6 (Studio's Get models, verdict badges, detail panel).

**Files:**
- Create: `src/components/voice/{GetModels.tsx, ModelCard.tsx, ModelDetail.tsx, AddFiles.tsx}` and tests. Modify: `src/components/voice/{VoiceView.tsx, TopBar.tsx, ModelSheet.tsx}`, `src/store/voice.ts`, `src/lib/words.ts`.

**Required behaviour:**
1. *Get models* is a full view like Studio's: the suggested models first, a search box, results as cards with a verdict badge ("Works in Voice · Clones voices", "Works in Voice · Built-in voices", "Works in Voice · One voice", "Should work in Voice · not tried yet", "Can't run in Voice" with the reason, "Not checked yet" while reading), downloads, likes, licence. A sequence guard keeps results in step with the box.
2. The detail panel shows the pairs with sizes and fit, the chosen pair (changeable), the licence, and Download, which is offered only when the verdict is not "Can't run" (then the reason stands where Download would be). After download: *Use it*.
3. *Add a model file* picks one or two files, shows what was found and the verdict, asks "Copy into the models folder" or "Use it where it is" when the files are outside the models folder, and adds the model.
4. A gated repository shows the gate line with *Open Settings* on the Hugging Face page (Task F4's mechanism).

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot, look, adjust.**
- [ ] **Step 4: checks and commit.**

### Task X1: Join the two halves

Runs in the main checkout after every V and W task is merged.

**Files:**
- Create: `src/components/voice/api.wire.test.ts`. Modify: whatever the checks below show to be out of step.

**Required behaviour:**
1. A vitest reads `src/components/voice/api.ts` and `src-tauri/commands.list` and fails when a command the webview calls is not listed, or a listed `voice_` command has no wrapper.
2. A Rust test serialises one value of every Voice DTO and compares its JSON keys with the contract's field names (kept in one fixture file both sides read: `src/components/voice/contract.json`, written by this task from `types.ts`).
3. Run the real thing once: with the Soprano and Kokoro files installed through the app's own registration code in a scratch home (a Rust integration test behind the same env vars as `llama_voice.rs`), make a two-sentence clip with a built-in Kokoro voice and read its WAV label. If the cloning models are on disk (`.cache/models/voice/chatterbox-turbo-Q8_0.gguf`), also make a voice from a generated reference and a one-sentence clip with it. Record the timings.
4. The whole suite: `npm run lint`, `npm run typecheck`, `npx vitest run`, `npm run build`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast` with `LLAMA_SERVER_BIN`, `TEST_GGUF`, `SD_CLI_BIN` and the two voice variables set as CI sets them, every script test CI runs, `bash scripts/check-spawn.sh`, `python3 scripts/notices.py --check`.

- [ ] **Step 1: the tests.**
- [ ] **Step 2: fix what is out of step.**
- [ ] **Step 3: checks and commit.**

# Part 3: the chat's look and a startup animation

**The owner's words:** "I like the way you made the studio look and would like if u could design and make the main chat look better, also a startup animation for the app." and "I care about appearance".

**The rule for every task in this part:** look and layout only. Every control keeps its behaviour, its words, its accessible name, its `title`, its `data-*` attributes and its place in the tab order. Class tokens that a test pins stay (the map lists them). Reuse Studio's constants from `src/components/ui/styles.ts` and `src/components/studio/styles.ts`; do not invent new strings where one exists. New keyframes go in `src/styles.css` beside `rise-in`, so the one reduced-motion block covers them.

**The map:** `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/recon-chat.md`. Section 1 is Studio's design language with the class strings to reuse, section 2 the chat as it is, section 4 the tests that pin layout, section 5 startup, section 6 the ranked changes. Check each line reference against the code.

**Seeing it:** `e2e/preview/README.md` describes the preview harness (`npm run preview:serve`, `npm run preview:shoot`, `npm run preview:pairs`), which draws the real components over mock data in Chromium. For every task, shoot the chat before and after, in light and dark, at 1200×800 and at 720×480 (the smallest window), and look at the pictures yourself. Save them under `.cache/review-shots/0.3.0/<task>/` (git-ignored) and name them in your report. If the harness has no page for a state you changed (a tool call, an approval, an error, the welcome screen, a long reply with a table and code), add it to the harness's mock, not to the app.

### Task C1: A startup animation

**Files:**
- Modify: `index.html`. Optionally one line in `src/main.tsx` (its line 1, `import "./lib/freeze";`, must stay line 1). Tests: the Rust test that reads `index.html` (in `src-tauri/src/commands.rs`) allows exactly one `<script`; add a vitest or Rust test that pins what the splash promises.

**Required behaviour:**
1. From the first paint until the app has drawn, the window shows the brand mark (the gradient rounded square with the two overlapping rounded rectangles of `src/components/Brand.tsx`, drawn as static inline SVG in `index.html`), centred, about 56 px, on the page colour. The mark rises in and a soft glow breathes behind it (opacity and transform only, a slow breath of about 3 s in and out). The app's name is not written in the page: it lives in one place (`productName`), which static HTML cannot read.
2. It is a sibling of `#root` (`<div id="splash" aria-hidden="true">`), styled by an inline `<style>` in `<head>` that carries its own colours as fallbacks (`var(--bg, #fbfbfd)`, dark values under `@media (prefers-color-scheme: dark)`), because the stylesheet may not be loaded yet.
3. It goes away without script: `#root:not(:empty) ~ #splash` fades out over 200 ms and takes no clicks (`pointer-events: none`), then is not shown (`visibility: hidden` after the fade).
4. `@media (prefers-reduced-motion: reduce)`: the mark is shown still, and it disappears without a fade.
5. No second `<script>`, no change to the CSP, no remote font or picture, no `innerHTML`.

- [ ] **Step 1: the failing test.** A test reads `index.html` and asserts: one `<script`; a `#splash` element that is a sibling after `#root`; the inline style has the `#root:not(:empty) ~ #splash` rule, a `prefers-reduced-motion` block and a `prefers-color-scheme: dark` block; no `http` address in the file.
- [ ] **Step 2: the code.**
- [ ] **Step 3: see it.** Build the page (`npm run build`), open `dist/index.html` in Chromium with scripts blocked (Playwright `javaScriptEnabled: false`) to shoot the splash in light and dark, and with scripts on to confirm it is gone once the app draws. Look at the pictures.
- [ ] **Step 4: checks and commit.** Webview checks, and `cargo test -p app --lib index_html` only if you are in the main checkout (otherwise say in your report that the Rust test still has to run).

### Task C2: The chat's page, column and messages

**Files:**
- Modify: `src/styles.css` (`.app-backdrop`, any new utility), `src/components/ChatView.tsx` (widths and rhythm only), `src/components/MessageItem.tsx`, `src/components/Markdown.tsx`, their tests, the preview mock if a state is missing.

**Required look:**
1. **Page.** The chat's page is Studio's: grey (`--bg-subtle`) in light, `--bg` in dark, keeping the faint accent glow at the top. Cards and bubbles are `bg-surface` on it.
2. **Column.** The message list, the banners and the composer share one column of `max-w-4xl`. Turns are `space-y-5` apart.
3. **A reply.** Its text stays unframed at 15 px. Above it a small line: the brand mark at 18 px and, when the message knows which model wrote it, the model's name in `text-meta`. Below it the action buttons use `ICON_BUTTON`, show on hover and whenever focus is inside the message, and keep their labels.
4. **Your message.** A bubble at the right: `rounded-2xl rounded-br-md border border-accent/25 bg-accent/10 px-4 py-2.5 shadow-soft`, at most 80% of the column. Its edit form uses `BOX`, `PRIMARY_BUTTON` and `SECONDARY_BUTTON`.
5. **Markdown.** Headings use the named scale (`text-view-title`, `text-title`, `text-section`). A table sits in a `rounded-xl border border-border` frame with a `bg-bg-subtle` header row. A code block is `rounded-xl border border-border bg-bg-subtle` with its language in a small header line. A quote is `rounded-r-lg border-l-2 border-accent/40 bg-bg-subtle/60 px-3 py-1`. Keep `pre code` and the `hljs-*` classes.

- [ ] **Step 1: shoot "before".**
- [ ] **Step 2: failing tests** where behaviour is touched (the action row is reachable by keyboard: focusing a button inside a message makes the row visible; the model line shows the name when known and only the mark when not).
- [ ] **Step 3: the code.**
- [ ] **Step 4: shoot "after", look, adjust.** Check 720×480 for overflow.
- [ ] **Step 5: checks and commit.**

### Task C3: The composer, the cards and the welcome screen

Do this after Task C2, in the same checkout.

**Files:**
- Modify: `src/components/Composer.tsx`, `src/components/ToolCallCard.tsx`, `src/components/ApprovalCard.tsx`, `src/components/ErrorBanner.tsx`, `src/components/Welcome.tsx` (and the empty-chat state beside it), their tests, the preview mock if a state is missing.

**Required look:**
1. **Composer.** One `composer rounded-2xl p-2.5` card in the `max-w-4xl` column, in two rows like Studio's. Row 1: attached pictures, documents and chips (inside the card), then the text box at `text-[15px] leading-relaxed`. Row 2: at the left the attach button and the existing menus as `ICON_BUTTON` or `COMPOSER_CHIP`, in today's order; at the right Send as `btn-primary size-9 rounded-full` with its icon, and Stop in the same place and shape. The hint line sits under the card: `mt-1.5 truncate px-3 text-center text-meta`. Keep `data-composer` on the outer element, the text box as the first `textarea` in the page, and every role and label `Composer.test.tsx` and the e2e scripts use (map section 4).
2. **Tool calls, approvals, errors.** Each is a Studio card: `rounded-2xl border border-border bg-surface p-4 shadow-soft`, its header with `FOCUS_RING`, its `pre` blocks `rounded-lg border border-border bg-bg-subtle`, its buttons `PRIMARY_BUTTON`, `SECONDARY_BUTTON` or `CARD_BUTTON`. Keep the number and order of `pre` elements and the `aria-disabled` behaviour the tests check.
3. **Welcome and the empty chat.** Studio's empty-state look: cards `rounded-2xl p-4 shadow-soft`, an icon tile `grid size-10 place-items-center rounded-xl bg-accent/10 text-accent`, titles in `text-title`, the ideas in a `gap-3` grid.

- [ ] **Step 1: shoot "before".**
- [ ] **Step 2: the code** (tests change only where they pin a class that this task replaces on purpose; say which).
- [ ] **Step 3: shoot "after", look, adjust.**
- [ ] **Step 4: checks and commit.**

### Task C4: The chat's header, the model chip, the sidebar and the workbench

Do this after Task C3, in the same checkout.

**Files:**
- Modify: `src/components/ChatView.tsx` (the header), `src/components/ModelPicker.tsx`, `src/components/Sidebar.tsx`, `src/components/Workbench.tsx`, their tests.

**Required look:**
1. **Header buttons** (Thinking, System prompt, Panel and their neighbours) look like Studio's top-bar toggles: `h-8 rounded-lg border border-border bg-surface px-2.5 text-sm font-medium shadow-soft hover:border-border-strong hover:bg-bg-muted aria-pressed:border-accent/40 aria-pressed:bg-accent/10 aria-pressed:text-accent aria-pressed:shadow-none` with `FOCUS_RING`. Change colours, radius and padding only: the header's children keep their order and every class token `ChatView.test.tsx` pins, and every `title` stays.
2. **The model picker's trigger** looks like Studio's model chip: `rounded-full bg-bg-muted/70 hover:bg-bg-muted` at `h-8`, with a small dot (`size-2 rounded-full`, `bg-success` when the model is loaded, `bg-fg-muted/40` when not). Keep `min-w-[9.75rem]`, `data-model-name` and its `line-clamp-1 break-all`.
3. **Sidebar.** The current chat's row gets `bg-surface shadow-soft` in light (its accent bar stays), group labels use `text-meta`, icon buttons use `ICON_BUTTON`, the delete dialog's buttons use Studio's buttons. Keep what `Sidebar.test.tsx` pins.
4. **Workbench.** `bg-surface` with `border-l border-border`; its tabs are the segmented control (`flex gap-0.5 rounded-lg bg-bg-muted p-0.5 text-fg-muted`, active tab `rounded-md bg-surface font-medium shadow-soft`). Keep the roles and labels.

- [ ] **Step 1: shoot "before".**
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot "after", look, adjust.**
- [ ] **Step 4: checks and commit.**
