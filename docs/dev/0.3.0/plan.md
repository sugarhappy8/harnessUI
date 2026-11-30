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

Tasks V1 onward are added below once the engine check and the code map are in.

# Part 3: the chat's look and a startup animation

Tasks C1 onward are added below.
