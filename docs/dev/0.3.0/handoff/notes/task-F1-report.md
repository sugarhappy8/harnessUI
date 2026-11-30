# Task F1 report: Confirm boxes must wait for the answer

**Status:** DONE
**Checkout:** `/home/user/hu-w2`, branch `wt/w2`, base `fb3936e` (Release 0.2.2)

## Commits

| SHA | Subject |
| --- | --- |
| `186f1da` | Make every "Are you sure?" box wait for the answer before it deletes, because in the app window.confirm returns a promise and each delete ran at once. |
| `4415b40` | Show an error when a backend download cannot be cancelled, instead of dropping the failure without a word. |
| `f12e892` | Ban window.confirm and window.alert in lint outside src/lib/confirm.ts, so a box that does not wait cannot come back. |

Each commit was made with explicit paths and ends with the two trailer lines. Nothing was amended, rebased or pushed.

## What I implemented

1. **`src/lib/confirm.ts`** (new): `export async function confirmBox(question: string): Promise<boolean>`.
   It calls `window.confirm(question)`, awaits the result and returns `true` only when that is exactly `true`.
   A rejected call (and a call that throws) returns `false`.
2. **The six callers** now `await confirmBox(...)` before the action. Each keeps its own error handling.
   - `src/components/models/Installed.tsx` `remove()`: `if (!(await confirmBox(question))) return;`
   - `src/components/BrowserSettings.tsx` `removeOwn()`: same shape.
   - `src/components/BackendDownloads.tsx` `remove()`: same shape.
   - `src/components/McpSettings.tsx`: the Remove handler was already `async` inside `act(...)`; the test is now `if (await confirmBox(...))`.
   - `src/components/SkillsSettings.tsx`: the inline `onClick` became a small `async function remove(name)` that awaits `confirmBox` and then calls the existing `act(() => ipc.deleteSkill(name))`, wired as `onClick={() => void remove(s.name)}`.
   - `src/store/modelChange.ts` `ask()`, the no-host fallback: `return confirmBox(question.text).then((yes) => (yes && last ? last.value : null));`
3. **m6, Cancel:** `BackendDownloads.tsx` Cancel is now
   `void ipc.cancelPackDownload(p.id).catch((err) => setError(toErrorInfo(err)))`, so a failure shows in the component's existing `ErrorBanner`.
4. **The guard** in `eslint.config.js`:
   - `no-restricted-properties` bans `window.confirm` and `window.alert`;
   - `no-restricted-globals` bans bare `confirm` and `alert`;
   - both with the message `Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait.`;
   - an override for `src/lib/confirm.ts` lifts only the `window.confirm` ban.
   The three HTML-sink bans are unchanged; I moved them into a `htmlSinks` constant so the override can repeat them (a flat-config override replaces a rule's options, it does not merge them).

No button, label or accessible name changed. No new sentence a person reads was added.

## Choices I made

- **`confirmBox` typing.** `const answer: boolean | Promise<boolean> = window.confirm(question); return (await answer) === true;`. The DOM types say `boolean`; the annotation says what the app really returns, with no cast.
- **Skills: no refresh on Cancel.** I kept the old behaviour (nothing happens on Cancel) by awaiting first and calling `act` only on OK, instead of putting the question inside `act` (which would re-read the list on Cancel).
- **MCP: unchanged refresh.** The Remove handler still calls `props.onChange` after Cancel, as it did before. I did not change that.
- **Narrow lint exemption.** The brief says the ban holds "everywhere except `src/lib/confirm.ts`". I exempted only `window.confirm` there: `window.alert`, bare `confirm`, bare `alert` and the HTML sinks stay banned in that file too, since it needs none of them. Say so if you want `window.alert` lifted there as well.
- **Existing tests left as they were.** The older tests that mock `window.confirm` with `mockReturnValue(true/false)` still pass and still mean something (a plain boolean is what a browser returns), so I added tests and changed none.
- **One extra unit test:** "is false for an answer that is not exactly true", because the interface says "exactly `true`".
- **Three commits**, one per change, so each has one sentence.

## `window.alert` in use

None. A search of the repository outside `node_modules` finds no `window.alert` and no bare `alert(` call (only `onerror=alert(1)` inside test strings). There was nothing to leave.

## TDD evidence

### Red (tests written, code not yet)

Command:

```
npx vitest run src/lib/confirm.test.ts src/components/models/Installed.test.tsx \
  src/components/SkillsSettings.test.tsx src/components/McpSettings.test.tsx \
  src/components/BrowserSettings.test.tsx src/components/BackendDownloads.test.tsx \
  src/store/modelChange.test.ts
```

Output (trimmed):

```
 ❯ src/components/McpSettings.test.tsx (8 tests | 1 failed)
     × keeps the server when the app's confirm box is answered Cancel
 ❯ src/components/BrowserSettings.test.tsx (11 tests | 1 failed)
     × keeps the installed browser when the app's confirm box is answered Cancel
 ❯ src/components/models/Installed.test.tsx (29 tests | 1 failed)
     × deletes nothing when the app's confirm box is answered Cancel
 ❯ src/store/modelChange.test.ts (32 tests | 1 failed)
     × answers Cancel when the app's confirm box is answered Cancel
 ❯ src/components/BackendDownloads.test.tsx (7 tests | 2 failed)
     × keeps it when the app's confirm box is answered Cancel
     × says so when the download could not be cancelled
 ❯ src/lib/confirm.test.ts (0 test)
 ❯ src/components/SkillsSettings.test.tsx (4 tests | 1 failed)
     × keeps the skill when the app's confirm box is answered Cancel

 FAIL  src/lib/confirm.test.ts
Error: Failed to resolve import "./confirm" from "src/lib/confirm.test.ts". Does the file exist?

 FAIL  src/components/BackendDownloads.test.tsx > removing an installed backend > keeps it when the app's confirm box is answered Cancel
AssertionError: expected "vi.fn()" to not be called at all, but actually been called 1 times
  1st vi.fn() call: [ "cuda" ]

 FAIL  src/components/BackendDownloads.test.tsx > cancelling a download > says so when the download could not be cancelled
TestingLibraryElementError: Unable to find an accessible element with the role "alert"

 FAIL  src/store/modelChange.test.ts > a question with no host on screen > answers Cancel when the app's confirm box is answered Cancel
AssertionError: expected 'load' to be null

 FAIL  src/components/models/Installed.test.tsx > Models → Installed > deletes nothing when the app's confirm box is answered Cancel
AssertionError: expected "vi.fn()" to not be called at all, but actually been called 1 times
  1st vi.fn() call: [ true ]        (ipc.unloadModel: the loaded model was unloaded without waiting)

 Test Files  7 failed (7)
      Tests  7 failed | 84 passed (91)
```

The same "called 1 times" failure for `deleteSkill("tidy-notes")`, `removeMcpServer` and `removeAgentBrowser`.
These are the stated reason: with `mockResolvedValue(false)` (what the real app returns) the destructive call was still made.
The six "answered OK" tests passed before the fix, as expected: the old code always went on.

One correction during red: my first Mcp tests called `findByRole` inside `act`, so the list never drew and they failed for the wrong reason ("Unable to find ... Remove"). I moved the query outside `act`; the run above is after that.

The Cancel-failure test was also shown red on its own before commit `4415b40` (test in, code not yet): `1 failed | 6 passed (7)`, same "Unable to find ... alert", then `7 passed (7)` with the code.

### Green (after the code)

Same command, plus `src/components/models/Installed.modelList.test.tsx`:

```
 Test Files  8 passed (8)
      Tests  101 passed (101)
```

No warnings and no stderr in the output.

### The guard, checked by hand

Linting the text below through stdin (no file was created):

```ts
export function f(el: HTMLElement) {
  if (window.confirm("a")) window.alert("b");
  if (confirm("c")) alert("d");
  el.innerHTML = "x";
}
```

as `src/components/Probe.tsx`:

```
2:7   error  'window.confirm' is restricted from being used. Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait  no-restricted-properties
2:28  error  'window.alert' is restricted from being used. Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait    no-restricted-properties
3:7   error  Unexpected use of 'confirm'. Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait                     no-restricted-globals
3:21  error  Unexpected use of 'alert'. Use confirmBox from src/lib/confirm.ts: in the app window.confirm does not wait                       no-restricted-globals
4:3   error  'innerHTML' is restricted from being used. Never assign HTML strings; render React elements                                      no-restricted-properties
```

as `src/lib/confirm.ts`: the same list without the `window.confirm` line (4 errors).
A test that writes `const confirm = vi.spyOn(window, "confirm")` or `const alert = ...` lints clean (a local name is not the global).

## Final checks (on the committed tree, HEAD `f12e892`, clean working tree)

| Check | Result |
| --- | --- |
| `npm run lint` | exit 0, no problems |
| `npm run typecheck` | exit 0 |
| `npx vitest run` | 126 files passed, 1790 tests passed, 0 failed, no stderr |
| `python3 -I scripts/docs_test.py` (not required, run as a safety net) | 84 tests OK |

No cargo was run and `npm install` was not run.

## Files changed

Created:
- `src/lib/confirm.ts`
- `src/lib/confirm.test.ts` (6 tests)

Modified:
- `src/components/models/Installed.tsx`, `src/components/models/Installed.test.tsx` (+2 tests)
- `src/components/SkillsSettings.tsx`, `src/components/SkillsSettings.test.tsx` (+2 tests)
- `src/components/McpSettings.tsx`, `src/components/McpSettings.test.tsx` (+2 tests)
- `src/components/BrowserSettings.tsx`, `src/components/BrowserSettings.test.tsx` (+2 tests)
- `src/components/BackendDownloads.tsx`, `src/components/BackendDownloads.test.tsx` (+3 tests: Cancel answer, OK answer, cancel failure shown)
- `src/store/modelChange.ts`, `src/store/modelChange.test.ts` (+2 tests)
- `eslint.config.js`

Nothing outside the brief's list was touched.

## Self-review

- **Complete against the brief:** helper with the stated contract; six sites await it; handlers async with their old error handling; Cancel failure shown through the existing error state; both lint rules with the exact message; `window.alert` use listed (none). Yes.
- **Does `await window.confirm` give the right answer in the real app?** I read the plugin rather than assume: `tauri-plugin-dialog-2.8.4/src/init-iife.js` returns `"Ok" === await invoke("plugin:dialog|message", {message, buttons:"OkCancel"})`, the Rust command returns `MessageDialogResult` (serialised `"Ok"` / `"Cancel"`, `src/models.rs`), and `dialog:allow-message` is granted in `src-tauri/capabilities/main.json`. So the awaited value is a real `true` for OK and `false` for Cancel or a closed box.
- **Edge cases:** plain boolean (browser, jsdom, and the e2e stub `window.confirm = () => true` in `e2e/scripted_agent.py:5836`) still works; a rejection or throw counts as Cancel, so a box that cannot be shown never deletes; the call to `window.confirm` still happens synchronously on the click, so older tests that check the question text right after the click still hold. `Installed.remove` reads the runtime after the answer, so a long wait on the box does not use stale state.
- **Tests check behaviour:** each new caller test mocks only the two edges (the box and the IPC module) and asserts on the destructive IPC call. Output is clean.
- **No overbuilding:** no new dialog component, no new words, no change to the existing tests.
- **Found and fixed while reviewing:** the Mcp test's query inside `act` (above); a leftover `mockReset` + `mockResolvedValue` pair in the cancel test, replaced by `mockRejectedValueOnce`; the lint exemption, first written to lift both `window.confirm` and `window.alert` in `confirm.ts`, narrowed to `window.confirm`.

## Concerns (none blocking)

1. **Not run in the real app.** The fix is proven in jsdom with the box mocked the way the plugin behaves, and the plugin's return value was checked by reading its source. Nobody has clicked Delete then Cancel in a built app in this task; this checkout cannot build it. Worth one manual check before release.
2. **The lint guard has known holes**, as specified: it catches `window.confirm`, `window.alert`, bare `confirm` and bare `alert`, but not `globalThis.confirm` or `self.confirm`. None exist today. One more `no-restricted-properties` entry each would close it if wanted.
3. **`e2e/scripted_agent.py:5836` replaces `window.confirm` with `() => true`**, which is one reason the end-to-end run never saw this bug. It still works with `confirmBox`. It is outside my lane, so I left it; the end-to-end run still does not exercise the plugin's real box.
4. **The no-host fallback in `modelChange.ask`** now really waits, but it still does not take part in "a newer question cancels an open one" (it never did). It only applies before the first screen has drawn, so I left it as it was.
5. **The other m6 items** (Stop, Sidebar rename and delete, `setSearch`, Studio EmptyStates, the Updates section) are not part of F1 and are untouched.
