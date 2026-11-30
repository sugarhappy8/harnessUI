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

