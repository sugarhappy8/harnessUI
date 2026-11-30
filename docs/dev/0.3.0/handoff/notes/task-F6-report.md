# Task F6 report: Small things that fail quietly

**Status: DONE_WITH_CONCERNS.** Six commits on `wt/w2` in `/home/user/hu-w2`, on top of `f12e892`. No Rust change, no cargo run.

The main concern, first: a failed rename, delete or search goes to the app's error notice, and the chat view draws that notice. While Studio is shown the chat pane is hidden, so the notice is not seen until the user goes back to the chat. See "Concerns" 1.

## Commits

| SHA | Subject |
| --- | --- |
| `4fbcfad` | Keep a chat's Rename and Delete in the tab order and show them while focus is in their row, because buttons hidden with display none could not be reached from the keyboard or a touch screen. |
| `f67331b` | Show the error notice when renaming or deleting a chat fails, instead of dropping the failure without a word. |
| `8fed26e` | Show the error notice when the chat list's search fails, instead of dropping the failure without a word. |
| `6a1648d` | Report a model that cannot be opened from Studio's empty state to Studio's error notice, instead of dropping the failure. |
| `0eb42f9` | Keep the Updates section when its status cannot be read, with the error and Try again, instead of letting the section vanish. |
| `7108c6e` | Reword Welcome's footer so it no longer says every action needs approval beside text about Allow all. |

## What I implemented

### 1. Sidebar: Rename and Delete reachable by keyboard (m5)

`src/components/Sidebar.tsx`. The two buttons are no longer `hidden … group-hover:block focus:block`. They sit in one box at the end of the row with `opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 [@media(hover:none)]:opacity-100`. They are always drawn, so they stay in the tab order.

- **Shown while focus is anywhere in the row**, not only on the button itself. Tab onto a chat and both icons appear, then Tab reaches Rename, then Delete, then the next chat. This is the pattern Studio's tiles already use (`results.tsx`, pinned in `Grid.test.tsx`).
- **Touch with nothing that hovers**: `[@media(hover:none)]` shows them always. Tailwind 4 puts `group-hover` inside `@media (hover: hover)`, so without this they would be see-through but still tappable.
- **Titles keep their width.** My first version kept the buttons in the row's flow, which the bug hunt suggested. A real browser showed every title then loses 46 px for good ("Refactor the download …" with blank space after it). So the box is `absolute` over the row's end, and the chat's own button gets `pr-14` only while the icons show. At rest a title has the whole row, and on hover it ends where it did in 0.2.2 (0.2.2 by arithmetic: 247 − 46 − 10 = 191 px; measured now: 191 px).
- No fade: a transition made the icons overlap the title for 150 ms on mouse-out.
- The pinned classes are untouched: `before:bg-accent`, `btn-primary`, and the chat button's parent is still the row. The ten existing tests in `Sidebar.test.tsx` are unchanged.

### 2. Failures that said nothing (m6)

- **Rename and delete of a chat** (`Sidebar.tsx`): `renameChat(…).catch(fail)` and `deleteChat(…).catch(fail)`, where `fail` is `showError(toErrorInfo(e))`. This is the store's error, which `ChatView` draws with `ErrorBanner`. A failed rename leaves the old title; a failed delete leaves the chat in the list.
- **Chat search** (`src/store/app.ts`, `setSearch` only, 4 lines): `refreshChats().catch((err) => set({ error: toErrorInfo(err) }))`. I checked `/home/user/hu-w1` first (read only): Task F3 had not touched `setSearch`. I did not touch `renameChat`, `deleteChat`, `send` or `stop` in the store.
- **Studio's empty state** (`EmptyStates.tsx`): `openEntry` now takes `onError` and calls `openDetail(…).catch(onError)`. `EmptyStateCard` gets `onError` from `Notices`. That is StudioView's own banner, which is also drawn above Get models, where the click lands.
- **Updates** (`SettingsDialog.tsx`): a failed status read sets the section's own `error` (its existing `ErrorBanner`). If no status was read before, the section stays with its heading, "Couldn't check for updates." and a *Try again* button. Try again clears the notice and reads again. While the first read is still running the section shows nothing, as before. A failed re-read after a good one keeps the status on screen and adds the notice.

### 3. Welcome's footer (m7)

`Welcome.tsx`: the first footer item now reads "It asks before it changes anything, unless you choose Allow all or Full access." I added `shrink-0` to its icon so the longer line cannot squash it when it wraps.

### Choices I made

- **Updates shows both the line and the error notice.** The brief asks for both. I also considered one notice carrying the sentence and the button, but that means overwriting the real error's message. In a browser it reads: "Couldn't check for updates. [Try again]", then the red box "Something went wrong. Try again. If it keeps happening, copy the details into a bug report. Copy details".
- **Words stay inline**, beside their neighbours ("Check now", "Restart and update"). `words.ts` has `updateLine` but no block for this section's labels, nor for Sidebar or Welcome.
- **The search test is a new file**, `src/store/app.search.test.ts`, because Task F3 is editing `app.test.ts`.
- **Rename/delete errors are caught in the Sidebar**, its only caller, so the store change stays at `setSearch`.
- In `EmptyStates.test.tsx` I lifted the OpenRouter endpoint out of one test into a shared constant so the new test can use it.

## TDD evidence

Tests were written first. The failing output below is the final tests run against the unchanged sources (`git show HEAD:<file>` put in place for the run, then the new code put back and compared byte for byte).

**Before the code**

```
npx vitest run src/components/Sidebar.test.tsx src/components/Welcome.test.tsx \
  src/components/SettingsDialog.updates.test.tsx src/components/studio/EmptyStates.test.tsx \
  src/store/app.search.test.ts

FAIL Sidebar > a chat's Rename and Delete > stay in the tab order, after their chat, and show while focus is in its row
  AssertionError: display: none: expected true to be false
FAIL Sidebar > … > a rename that fails shows the error and leaves the old title
  AssertionError: expected null to deeply equal { code: 'storage', …(3) }
FAIL Sidebar > … > a delete that fails shows the error and keeps the chat in the list
  AssertionError: expected null to deeply equal { code: 'storage', …(3) }
FAIL Updates > says so, with the error and Try again, when the status cannot be read
  Unable to find an accessible element with the role "region" and name "Updates"
FAIL Updates > stays, and says the error again, when Try again does not work either
  Unable to find an accessible element with the role "alert"
FAIL Updates > keeps the section and shows the error when a later read of the status fails
  Unable to find an accessible element with the role "alert"
FAIL Welcome > its foot says when the model asks, as the paragraph above it does
  Unable to find an element with the text: It asks before it changes anything, unless you choose Allow all or Full access.
FAIL app.search > shows the error when the search fails, and keeps the list it had
  AssertionError: expected null to deeply equal { code: 'storage', …(3) }
FAIL EmptyStates > a model that cannot be opened from the first-use card or the suggestion is reported, not dropped
  AssertionError: expected "vi.fn()" to be called 1 times, but got 0 times
Unhandled Rejection: The chats could not be read.   (the dropped search failure itself)

 Test Files  5 failed (5)
      Tests  9 failed | 33 passed (42)
     Errors  1 error
```

The tenth new test ("asks for the chats that match what was typed") passes before and after: it pins what `setSearch` already did.

**After the code** (same command, `--reporter=verbose`)

```
 Test Files  5 passed (5)
      Tests  42 passed (42)
```

All ten new tests are in that list, with no stderr, no warnings and no unhandled errors.

Full outputs: `task-F6-red.txt`, `task-F6-green.txt` and `task-F6-full.txt` in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/`.

## Final checks (on the committed tree)

| Check | Result |
| --- | --- |
| `npm run lint` | exit 0, no findings |
| `npm run typecheck` | exit 0 |
| `npx vitest run` | 127 files passed, 1800 tests passed, 0 unhandled errors |
| `python3 -I scripts/docs_test.py` | 84 tests, OK (run because a sentence people read changed) |

The full run was made before I split the work into commits. Afterwards I compared every source file with the tested copy (identical) and re-ran lint and the seven nearest test files (75 passed).

## Checked in a real browser

jsdom applies no Tailwind CSS, so the Sidebar test can only pin classes. To check the behaviour itself I ran the repo's preview harness (the real `App` with Tauri's IPC mocked) from this worktree on its own port and cache, and drove it with Playwright's Chromium. The server is stopped and the scratch files are removed. Results:

- **At rest**: the box has opacity 0 and is drawn; titles are not cut (title ends at 237 px of a 247 px row).
- **Tab from the search box**: first chat, then "Rename …", then "Delete …", then the next chat. While focus is in the row the box has opacity 1 and the title ends at 191 px, left of the box at 201 px, so nothing is covered. The focused icon has the app's focus ring.
- **Enter on Rename** starts the rename (focus lands in "Chat title").
- **Mouse hover**: same as focus.
- **Touch context** (`hover: none` matches): shown always, nothing covered.
- **Updates with `update_status` rejecting**: the section reads "Updates | Couldn't check for updates. | Try again | Something went wrong. | Try again. If it keeps happening, copy the details into a bug report. | Copy details". Try again that fails again keeps it. Try again that works gives the whole section, and focus stays inside the dialog. The harness runs in StrictMode, so the effect's double run is covered.
- **Welcome footer** at 1280 and 760 px wide: two centred lines, no sideways scroll.

Screenshots and the two scripts: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/task-F6-shots/`.

I also compiled the new classes with Tailwind 4.3.5 to read the CSS: `group-hover` is inside `@media (hover: hover)`, `[@media(hover:none)]` compiles to `@media (hover:none)`, and the `pr-14` variants come after `px-2.5`, so they win.

## Files changed

- `src/components/Sidebar.tsx`, `src/components/Sidebar.test.tsx`
- `src/components/SettingsDialog.tsx`, `src/components/SettingsDialog.updates.test.tsx`
- `src/components/studio/EmptyStates.tsx`, `src/components/studio/EmptyStates.test.tsx`
- `src/components/Welcome.tsx`, `src/components/Welcome.test.tsx`
- `src/store/app.ts` (`setSearch` only), `src/store/app.search.test.ts` (new)

Nothing else. Not touched: ChatView, Composer, MessageItem, RuntimeIndicator, ToolsPanel, `words.ts`, any Rust.

## Self-review findings (fixed)

- The in-flow version cost every title 46 px. Replaced with the box over the row's end (above).
- The fade made the icons overlap the title on mouse-out. Removed.
- My first keyboard test, after the layout change, failed on old code with a TypeError about a missing wrapper rather than for the real reason. Reordered so it fails on `display: none`. The marker attribute it had needed is gone from the component.
- A comment said "faded out" where nothing fades. Reworded.

## Concerns

1. **The notice is hidden while Studio is shown.** The store's `error` is drawn only by `ChatView`, and `App.tsx` hides the chat pane while Studio is up. A rename, delete or search that fails from the sidebar while in Studio shows nothing until the user returns to the chat, where the banner is waiting. This is how every `showError` already behaves (model picks, start-up errors). The proper fix is to draw the store's error where both views see it (`App.tsx`, `AppNotices` or `StudioView`), which is outside this task's files. A one-line stopgap in the Sidebar would be to call `showChat()` on failure; I did not, because it pulls the user out of Studio and would not cover search. Your call.
2. **Welcome now says nearly the same sentence twice.** The paragraph under the heading still ends "It asks before it changes anything, unless you switch a chat to Allow all or Full access." and the footer now says the brief's sentence. They agree, but it reads as a repeat. I left the paragraph alone because the brief names only the footer. Dropping the paragraph's last sentence would fix it.
3. **Two more dropped failures in the Sidebar, not in the brief**: `void openChat(c.id)` on a chat click and `void newChat()` on New chat. Same class as m6, but neither m6 nor the brief lists them, so I left them.
4. **Focus after a keyboard rename or delete falls to the page** (the edit box or the deleted row is gone). The buttons can now be reached, as the brief asks, but the next Tab starts from the top of the sidebar. Putting focus back on the row is a small follow-up.
5. **A mouse click on a chat leaves focus in its row** in Chromium (the Windows webview), so that row keeps showing its Rename and Delete (and its shortened title) until focus moves. Studio's tiles do the same. I chose `group-focus-within` over `:has(:focus-visible)` because `:has()` is missing on older macOS WebKit.
6. **On a touch laptop that also has a mouse** (`hover: hover` matches), a tap on the last 46 px of a row that is not hovered lands on a see-through Rename or Delete. Rename opens the edit box and Delete opens its confirm box, so nothing is lost, but in 0.2.2 that tap opened the chat.
7. **Updates, a narrow case**: if the first status read works and the re-read after a missed change fails, the older status stays on screen with the error notice and no Try again. The original code also kept the older status there, silently. Reopening Settings reads it again.
8. **macOS, not checked here**: as far as I know WKWebView's Tab skips buttons unless the system's "Keyboard navigation" is on. If so, that is the OS's rule and this change cannot alter it. I had only Chromium to test with.

---

# Fix round 1

**Status: DONE_WITH_CONCERNS.** Five more commits on `wt/w2`, on top of `7108c6e`. All five review items are fixed, test first. The concerns left are small and listed at the end; the first one is a merge note for `src/App.tsx`.

Concerns 1, 2, 3, 4 and 7 of the first report are closed by this round.

## Commits

| SHA | Subject | Item |
| --- | --- | --- |
| `d7fb98b` | Draw the app's error notice above the section shown whenever the chat is hidden, because a failure from the chat list said nothing while Studio was up. | 1 |
| `859dd1f` | Show the error notice when a chat cannot be opened or a new chat cannot be started from the chat list, instead of dropping the failure. | 4 |
| `59c783c` | Put the focus back on a chat after its rename and on the next chat after a delete, so a keyboard user is not sent back to the top of the window. | 5 |
| `abb5de0` | Offer Try again in the Updates notice when a later read of the status fails, because the status on screen is then out of date with no way to read it again. | 3 |
| `7bbd909` | Drop the Welcome paragraph's sentence about asking, which the footer now says, so the screen says it once. | 2 |

## What changed

### 1. The error notice while the chat is hidden (`src/App.tsx`, new `src/App.notice.test.tsx`)

- `App` reads `chatShown = useStudio((s) => s.view === "chat")` and the store's `error`.
- The panes now sit in a column. Above them, when `error && !chatShown`, `App` draws `<ErrorBanner error={error} onDismiss={() => showError(null)} />`, the same call ChatView makes, in the same `max-w-3xl` width.
- The chat pane's `hidden` is now `!chatShown` (it was `studioShown`). So the banner above the panes is drawn exactly when the chat pane is hidden: a person sees one notice, never two and never none. Voice is covered with no further change, as long as it sets `view` to something other than `"chat"`.
- The column wrapper is always there, so the panes are not remounted when an error comes or goes.
- While the chat is hidden, ChatView's own banner is still in the page inside the hidden pane. It is not seen and not read out. With the chat shown there is exactly one in the whole document.

### 2. Welcome (`Welcome.tsx`)

The paragraph is now "Start a new chat or pick one from the list. The model runs on this computer." The footer keeps the brief's exact sentence.

### 3. Updates (`SettingsDialog.tsx`)

The section's error now carries whether a read of the status gave it (`{ info, read }`, the shape StudioView already uses). A notice from a failed read has a *Try again* button, through `ErrorBanner`'s own `action`. It reads the status again; the older status stays on screen meanwhile. When nothing was read at all, Try again stays beside "Couldn't check for updates." and is not repeated in the notice. Errors from Check now, the checkbox and Restart and update get no Try again.

### 4. Sidebar: open and New chat (`Sidebar.tsx`)

`openChat(c.id).catch(fail)` and `newChat().catch(fail)`, the same `fail` as rename and delete.

### 5. Sidebar: focus (`Sidebar.tsx`)

- **Rename**: started from the Rename button and ended with Enter (saved, or an empty title) or Esc, the focus goes to that chat's row button. Ended by a click elsewhere (blur), nothing is moved. Started by a double click on the title, nothing is moved: I read "keyboard-reachable controls" as the Rename button. If you want Enter after a double click to do the same, it is one line.
- **Delete**: the question had no trigger to hand the focus back to, so it fell to the page even after Cancel. Now `onCloseAutoFocus` sends it to the Delete button that asked (Cancel or Esc), or, after Delete, to the chat that followed the deleted one, else the one before it, else New chat.
- The row button has a `data-chat-row` attribute so it can be found; New chat and the list have refs.

## TDD evidence

All tests were written before the code.

**Before the code**

```
npx vitest run src/App.notice.test.tsx src/components/Welcome.test.tsx \
  src/components/SettingsDialog.updates.test.tsx src/components/Sidebar.test.tsx

FAIL App.notice > a rename that fails while Studio is shown says so above Studio, until it is dismissed
  AssertionError: expected [] to have a length of 1 but got +0
FAIL App.notice > with the chat shown there is one notice, the chat's own, and one again wherever the person goes
  AssertionError: expected [] to have a length of 1 but got +0        (after going to Studio)
FAIL App.notice > any section shown in place of the chat has the notice above it
  AssertionError: expected <h1 …> to be null                           (the chat was not hidden for a third section)
FAIL Updates > keeps the section and shows the error when a later read of the status fails
  Unable to find an accessible element with the role "button" and name "Try again"
FAIL Sidebar > a chat that cannot be opened, and a new chat that cannot be started, show the error
  AssertionError: expected null to deeply equal { code: 'storage', …(3) }
FAIL Sidebar > where the focus goes … > after a rename is saved, it is back on that chat
FAIL Sidebar > where the focus goes … > after a rename is cancelled with Escape, it is back on that chat
FAIL Sidebar > where the focus goes … > after a delete, it is on the chat that followed
FAIL Sidebar > where the focus goes … > after the last chat of the list is deleted, it is on the one before it
FAIL Sidebar > where the focus goes … > after the only chat is deleted, it is on New chat
FAIL Sidebar > where the focus goes … > after Cancel in the question, it is back on the Delete button that asked
  each: AssertionError: expected <body …> to be <button …>             (the focus was on the page)
FAIL Welcome > its foot says when the model asks, and nothing else on the screen says it again
  AssertionError: expected [ <p …>, <li …> ] to have a length of 1 but got 2

 Test Files  4 failed (4)
      Tests  12 failed | 33 passed (45)
```

Three new tests pass before and after, on purpose. They pin what must not change: the focus stays where a click elsewhere put it; it is not moved after a double-click rename; Try again appears once and only for a failed read.

**After the code** (the six nearest files, `--reporter=verbose`)

```
 Test Files  6 passed (6)
      Tests  68 passed (68)
```

Full outputs: `task-F6-fix1-red.txt`, `task-F6-fix1-green.txt`, `task-F6-fix1-full.txt` in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/`.

`App.notice.test.tsx` draws the real `App` with the real Sidebar and the real ChatView (only ChatView's backend-facing parts are stubbed, as `ChatView.test.tsx` does). It counts notices with `queryAllByRole("alert")`, which leaves out anything in a hidden pane, so it counts what a person sees.

## Final checks

| Check | Result |
| --- | --- |
| `npm run lint` | exit 0 |
| `npm run typecheck` | exit 0 |
| `npx vitest run` | 128 files passed, 1813 tests passed, no stderr, no unhandled errors |
| `python3 -I scripts/docs_test.py` | 84 tests, OK |

The full run was made on the final code before the commits were split. After committing, the Sidebar files were compared with the tested copies (identical), `eslint src` was run again (clean) and the six nearest test files were run again (68 passed).

## Checked in a real browser

Same method as before: the preview harness from this worktree on its own port and cache, driven with Playwright's Chromium; stopped and removed afterwards.

- **Rename by keyboard**: Tab to Rename, Enter, type, Enter. The focus is on that chat's row, and the next Tab lands on its Rename. Esc gives the same.
- **Rename ended by a click in the search box**: the focus stays in the search box.
- **Rename by double click, then Enter**: the focus is on the page, as in 0.2.2.
- **Delete, then Esc in the question**: the focus is back on that chat's Delete button.
- **Delete chosen**: the row goes and the focus is on the chat that followed.
- **A failed rename with Studio shown**: the notice is drawn above Studio's top bar. Studio moves down 74 px and still ends at the window's foot; nothing scrolls. In the chat there is one notice; back in Studio one again; after Dismiss none, and Studio is back at the top.
- **Updates, the re-read failing**: the section shows the older status ("Checking for updates…") and the notice with Try again. One click reads again and the section says "You have the latest version".

Screenshots (`fix1-*.png`) and the scripts (`check3.mjs`, `check4.mjs`) are in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/task-F6-shots/`.

## Files changed in this round

- `src/App.tsx`, `src/App.notice.test.tsx` (new)
- `src/components/Sidebar.tsx`, `src/components/Sidebar.test.tsx`
- `src/components/SettingsDialog.tsx`, `src/components/SettingsDialog.updates.test.tsx`
- `src/components/Welcome.tsx`, `src/components/Welcome.test.tsx`

## Concerns after this round

1. **Merge note for `src/App.tsx`.** Wrapping the panes in a column re-indents the chat pane and the Studio pane, which is where the Voice task will add its pane. Expect a textual conflict there. The resolution: Voice's pane goes inside the inner `flex min-h-0 flex-1` row, beside Studio's, and the chat pane keeps `hidden={!chatShown}`.
2. **Found, not fixed: Esc in the rename box also stops the open chat's reply.** The box's Esc handler does not call `preventDefault`, so `App`'s window-level Esc runs too and stops a reply being written in the open chat (read from the code in `App.tsx`, not run). This was already so in 0.2.2; the keyboard path makes it easier to hit. One line in `Sidebar.tsx` fixes it. It was not on this round's list, so I left it for your ruling.
3. **A delete that fails leaves the focus on the neighbouring chat**, not on the chat that is still there. The focus is handed on when the question closes, before the delete is known to have worked. The error notice shows as before.
4. **The focus rules do not tell a mouse from a keyboard.** A mouse click on the pencil, then Enter, also puts the focus on the row (with the focus ring, since Enter was the last input). A delete confirmed with the mouse also puts the focus on the next chat, which then shows its Rename and Delete until the focus moves. Both are the usual behaviour of a dialog or an inline edit, so I kept one rule.
5. Still open from the first report, unchanged: 5 (a clicked row keeps its icons while it has the focus), 6 (touch laptops) and 8 (macOS Tab rule, not checked).

---

# Fix round 1, addendum

**Status: DONE.** One commit on `wt/w2`, on top of `7bbd909`. It closes concern 2 of fix round 1.

| SHA | Subject |
| --- | --- |
| `a64fc34` | Keep Esc in a chat's rename box from also stopping the reply being written, because the key went on to the window where Esc stops the open chat's reply. |

## What changed

`src/components/Sidebar.tsx`, the rename box's `onKeyDown` only: on Esc it now calls `e.preventDefault()` before it ends the rename.

**Which way, and why.** `App.tsx`'s window-level handler starts with `if (event.defaultPrevented) return;`, and its comment says that is how a key "something on screen already took" is told apart (Radix dialogs mark their Esc the same way). The app's other inline editors do it this way: the pinned note's editor (`context/PinnedList.tsx`), the message box's `@` picker (`Composer.tsx`) and Studio's settings panel (`studio/StudioView.tsx`). One editor, the artifact's rename box (`workbench/ArtifactsTab.tsx`), uses `stopPropagation()` instead. I followed the first group, because it is the contract `App` itself states and it hides the key from no other listener. So the event still reaches the window; the handler there sees it was taken and does nothing.

**The delete question** in the sidebar is a Radix `AlertDialog`, not an inline box. It already marks its Esc as taken. The second test below pins that; it passed before the change and passes after.

## Tests

New file `src/App.esc.test.tsx`: the real `App` with the real chat list (the chat view and the dialogs are stubs), the open chat's reply running (`runningTurn: 1`), and the store's `stop` replaced by a spy.

1. *Esc in a chat's rename box only cancels the rename; with no box open it stops the reply as before.* Rename is opened from its button, a new name is typed, Esc is pressed in the box. The box is gone, the chat has its old name, `renameChat` was not called and `stop` was not called. Then Esc again with no box open: `stop` is called once, with the open chat's id.
2. *Esc in the question before a delete only closes the question.* The question closes; `deleteChat` and `stop` are not called.

**Before the code**

```
npx vitest run src/App.esc.test.tsx

 × Esc in a chat's rename box only cancels the rename; with no box open it stops the reply as before
   AssertionError: expected "vi.fn()" to not be called at all, but actually been called 1 times
   1st vi.fn() call: [ 1 ]
   ❯ src/App.esc.test.tsx:76:20   expect(stop).not.toHaveBeenCalled();

 Test Files  1 failed (1)
      Tests  1 failed | 1 passed (2)
```

That run also confirms the finding, which I had only read from the code: Esc in the box did stop the reply.

**After the code**

```
npx vitest run src/App.esc.test.tsx src/components/Sidebar.test.tsx src/App.test.tsx src/App.notice.test.tsx --reporter=verbose

 ✓ src/App.esc.test.tsx > Esc in a chat's rename box only cancels the rename; with no box open it stops the reply as before
 ✓ src/App.esc.test.tsx > Esc in the question before a delete only closes the question
 Test Files  4 passed (4)
      Tests  47 passed (47)
```

## Checks

| Check | Result |
| --- | --- |
| `npm run lint` | exit 0 |
| `npm run typecheck` | exit 0 |
| The touched files and their neighbours (above) | 4 files, 47 tests passed |
| `npx vitest run` (whole suite, run as well) | 129 files passed, 1815 tests passed, no stderr, no unhandled errors |

Outputs: `task-F6-fix1b-red.txt`, `task-F6-fix1b-green.txt`, `task-F6-fix1b-full.txt` in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/`.

## Concerns

None new. This one was not checked in a real browser, only in jsdom with the real `App` handler; the change is one `preventDefault()` call. Concerns 1, 3 and 4 of fix round 1 stand as written.
