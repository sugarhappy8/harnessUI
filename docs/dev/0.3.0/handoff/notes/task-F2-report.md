# Task F2 report: a chat whose model is not loaded must not look ready

**Status:** DONE_WITH_CONCERNS (the work is complete and green; the concerns are choices and
small leftovers for the controller to accept or reverse, listed at the end).

Worktree `/home/user/hu-w1`, branch `wt/w1`, base `fb3936e`.

## Commits

| SHA | Subject |
| --- | --- |
| `3c34c06` | Give a new chat the loaded model when the open chat's local model is not the one loaded, so its first message is not refused. |
| `80f57d3` | Disable the tool switches and hide the token cost in the Tools panel of a model that can't use tools, so the panel offers nothing it cannot do. |
| `2c33177` | Show a chat's local model as ready, loading or failed only when the loaded model is that chat's own, so a chat on another model says Not loaded with Load and turns its message box off instead of looking ready. |

Each commit holds one part with its tests and is green on its own (the three touch separate
files). Nothing was amended, rebased or pushed. No Rust was needed and cargo was not run.

## What I implemented

The rule everywhere is the backend's own (`chat.rs` `target_for`: the loaded path must equal
the chat's path, compared as strings), which `isLoadedNow` already mirrors.

### 1. The header and the message box (`ChatView.tsx`, `RuntimeIndicator.tsx`)

- `ChatView`: `loadedHere = localPath !== null && isLoadedNow(runtime, localPath)`.
  - The context meter's size (`nCtx`), the Tools panel's `nCtx` and `unsupported` flag, and
    the Thinking switch now read the runtime only when `loadedHere`. The meter still shows
    the chat's own used tokens, without a size ("60 tokens used"), when its model is not loaded.
  - New reason, verbatim from the brief: `<model name> is not loaded. Choose Load at the top.`
    It is used when another model holds the runtime (`ready`, `starting` or `failed` with a
    different `modelPath`), which is exactly when the header shows "Not loaded · Load".
    The name is the model's file name through `visiblePath` (hidden and right-to-left
    characters as codes), which is what the picker beside it shows (the backend's label for a
    local model is its file name; `ModelPicker`'s fallback is the same).
  - With no chat open, `starting` now reads "The model is still loading…" (m3). `ready` is
    still on, anything else still "Choose a model to start chatting".
- `RuntimeIndicator`: `mine = runtime.modelPath === chatPath`. The loading line, the ready line
  (with "Remembers about N words", its menu, notes and "Used by another app") and the failed
  line render only when `mine`. Otherwise the existing not-loaded line is shown ("Not loaded ·
  Load", same element, same classes, same `title`), and Load loads the chat's own model as before.
  - The D3 waiting line ("Changes the model when the reply ends · Cancel") is kept in sight
    under "Not loaded · Load". Without this the fix would have removed Cancel from the most
    common way into this state: picking model B in a chat while a reply is being written with
    A and choosing "Restart when it ends" (the chat is given B at once, A stays loaded until
    the reply ends). I moved the line's markup into a small `WaitingLine` component used by
    both places; its classes and words are unchanged.
  - "Studio is using the graphics card…" now stands alone unless this chat's own model is
    ready (before: unless any model was ready), so it never sits under another model's ready line.
  - The sharing poll (`shareStatus`) runs only for the chat's own ready model, since its
    result is only shown there.

### 2. "The model is still loading…" (m3)

Covered above: the chat's own loading model, and the no-chat first screen.

### 3. New chat (`src/store/app.ts`, `newChat` only)

When the open chat is on a local model and a different local model is loaded or loading,
the new chat takes the loaded one. Unchanged: open chat on the loaded model, on an endpoint
model (kept whatever is loaded), on a local model while nothing is loaded, a chat with no
model, and no chat open.

### 4. Tools panel (`ToolsPanel.tsx`, m8)

With `unsupported`: every switch is `disabled` (see choice 3) and the token cost is hidden.
The warning line and the header button ("Tools (unavailable)" / "No tools") are untouched.
What is switched on for the chat still shows as checked, so it counts again with a model
that can use tools.

## Choices I made (the brief left them open)

1. **Where the new reason applies.** Only while another model holds the runtime. The two
   existing texts for a stopped runtime stay, because `ChatView.unloaded.test.tsx` pins them
   ("The model was unloaded to free memory. Choose Load at the top to load it again." and
   "The model is not loaded. Pick it again from the list above."). `stopping` also keeps its
   old text, because the header says "Unloading…" there and has no Load to point at.
2. **Thinking switch.** Not named in the brief, but it is the same defect (the switch showed
   because model A can think, in a chat on B). It now follows `loadedHere`, which matches what
   already happens when nothing is loaded (the switch is hidden).
3. **Which switches are disabled.** Every checkbox in the tools part, five kinds: the group
   boxes, each tool, "Coding apps (experimental)" and its programs, and also "Choose tools for
   each task automatically". That last one is a setting for every chat; I disabled it too
   because the brief says "the switches" and it is one of the two real `role="switch"`
   controls, and because an enabled switch that does nothing for this chat sits badly under
   "it can't request tools". It can still be changed from any chat whose model uses tools.
   Folders, loaded skills and "Forget everything I allowed" stay usable.
4. **What "token cost" covers.** The total in the panel's header, the per-tool `~N` figures,
   and the "take a large part of the context. Switch off…" warning (it tells the user to use
   switches that are now disabled). I also hid the "shown"/"on request" marks and the "Always
   included with the tools above" line: their words say what every request carries, and with
   such a model no request carries a tool (checked in `crates/agent/src/turn/runner.rs`:
   `caps.tools` false gives an empty tool list). This goes one step past the letter of the
   brief, under the global rule that two parts of one screen must not contradict each other.
   It is five one-line guards; easy to drop if unwanted.
5. **Words.** The new sentence is inline in `ChatView.tsx` next to the message box's other
   reasons; none of them has a block in `words.ts`, so I did not start one.
6. **Three commits** rather than one, per "small commits".

## TDD evidence

Tests were written first and run before any production code. Raw outputs are saved in
`/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/f2/`
(`red-chatview.txt`, `red-indicator.txt`, `red-tools.txt`, `red-store.txt`, `green-focused.txt`,
`full-2.txt`).

### Red

`npx vitest run src/components/ChatView.unloaded.test.tsx` → 8 failed | 6 passed (14)

```
× names the chat's model and points at Load while another model is ready
  AssertionError: expected 'ready' to be 'b.gguf is not loaded. Choose Load at …'
× ... while another model is starting
  AssertionError: expected 'The model is still loading…' to be 'b.gguf is not loaded. Choose Load at …'
× ... while another model is failed
  AssertionError: expected 'The model is not loaded. Pick it agai…' to be 'b.gguf is not loaded. Choose Load at …'
× names the model by its file name, with hidden characters as codes
  AssertionError: expected 'ready' to be 'b.gguf is not loaded. Choose Load at …'
× says the model is still loading while one loads            (no chat open, m3)
  AssertionError: expected 'Choose a model to start chatting' to be 'The model is still loading…'
× measures the chat against its own model's memory, never the loaded model's
  AssertionError: expected 'How much it can remember: 60 of 4,096…' to be 'How much it can remember: 60 tokens u…'
× says tools are unavailable only for the chat's own loaded model
  AssertionError: expected 'true' to be 'false'
× offers Thinking only when the chat's own loaded model can think
  AssertionError: expected <button type="button" …> to be null
```

`npx vitest run src/components/RuntimeIndicator.test.tsx` → 4 failed | 31 passed (35)

```
× says Not loaded while another model is ready, and Load loads the chat's own
× keeps the waiting line and its Cancel while a change waits for the loaded model
× says a load waits for Studio without the other model's ready line
  AssertionError: expected <div data-ready-line="true" …> to be null
× does not show another model's load, or why it failed
  AssertionError: expected <div …> to be null            ([data-loading-line])
```

`npx vitest run src/components/ToolsPanel.test.tsx` → 2 failed | 51 passed (53)

```
× lets nothing be switched, and keeps saying why
  AssertionError: expected false to be true      (for (const s of switches()) expect(s.disabled).toBe(true))
× shows no token cost: the tools take none of this model's context
  AssertionError: expected <span …></span> to be null
```

`npx vitest run src/store/app.test.ts` → 1 failed | 16 passed (17)

```
× is the loaded model when the open chat's local model is not the one loaded
  AssertionError: expected [ 'local:/models/b.gguf' ] to deeply equal [ 'local:/models/a.gguf' ]
```

The tests that passed while red are guards for behaviour that must not change (the chat's own
model, endpoint chats, a chat with no model, no chat with a ready model, a panel whose model
can use tools, the other `newChat` cases).

### Green

`npx vitest run src/components/ChatView.unloaded.test.tsx src/components/ChatView.test.tsx src/components/RuntimeIndicator.test.tsx src/components/ToolsPanel.test.tsx src/store/app.test.ts`

```
 Test Files  5 passed (5)
      Tests  133 passed (133)
```

## Final checks (on the tree that was committed)

| Check | Result |
| --- | --- |
| `npm run lint` | exit 0, no output |
| `npm run typecheck` | exit 0, no output |
| `npx vitest run` | 125 files passed, 1795 tests passed (24 of them new), no stderr or warnings |
| `python3 -I scripts/docs_test.py` | 84 tests OK (run for safety; no docs or pinned strings changed) |

Not run: cargo (not allowed here, not needed) and the `e2e/` scripts (they need the real app).
I read the e2e header and model-settings probes: they load a model and put the chat on the
same path string, so they stay in the "chat's own model" case.

## Files changed

- `src/components/ChatView.tsx`
- `src/components/RuntimeIndicator.tsx`
- `src/components/ToolsPanel.tsx`
- `src/store/app.ts` (`newChat` only)
- `src/components/ChatView.unloaded.test.tsx` (12 new tests)
- `src/components/RuntimeIndicator.test.tsx` (5 new tests, 1 fixture corrected)
- `src/components/ToolsPanel.test.tsx` (3 new tests)
- `src/store/app.test.ts` (4 new tests)
- `src/components/ChatView.test.tsx` (fixture only, see below)

Nothing outside the brief's list was edited.

## Existing tests I had to touch (assertions unchanged)

Three existing fixtures described the bug state itself and passed only because of it. I made
them describe "the chat's own model is loaded"; no assertion, class token or `title` changed.

- `ChatView.test.tsx`, "the header (header-layout)": the ready runtime was
  `{ state: "ready", nCtx, thinking, supportsTools }` with **no `modelPath`**, for a chat on
  `local:/models/a.gguf`. It is now one shared `READY` constant with
  `modelPath: "/models/a.gguf"`. Without it the three tests fail on "Thinking on" (choice 2),
  and the meter would quietly have lost its size.
- `RuntimeIndicator.test.tsx`, "shows the model file name and path with hidden … characters as
  codes": the runtime held `/models/X-…gguf` while the chat was on `/models/a.gguf`. The chat
  is now on the same path.
- `ChatView.unloaded.test.tsx`: the `ToolsPanel` mock now shows the props it gets, and the
  `FolderChip` mock keeps the real `visiblePath` (the first screen and the new reason use it).
  Its two existing tests are unchanged and pass.

`UsageLine.test.tsx` and `ModelPicker*.test.tsx` were not touched and pass.

## Self-review findings (fixed before committing)

- A test clicked every disabled checkbox and expected nothing to be saved. jsdom's
  `fireEvent.click` toggles a disabled checkbox and React's `onChange` fires, which a real
  browser never does, so that part tested jsdom and not the app. I removed it; the test asserts
  the `disabled` property, as the file's other tests do. The saved red output for that test
  predates the removal; the failing line it shows is the assertion that remains.
- Dropped a local alias (`off`) in `ToolsPanel` in favour of the prop's own name, which the
  two existing uses already read.
- Simplified a doubled null check in `ChatView` (TypeScript narrows through the constant).

Edge cases checked, each with a test: endpoint chat while a local model is ready, loading,
failed or absent (unchanged); chat with no model (unchanged); the loading model is this
chat's; it is another chat's; another model failed; Windows path and hidden characters in the
name; a waiting change; a Studio wait; new chat from each kind of open chat.

## Concerns

1. **A short "Not loaded · Load" right after a pick.** Picking model B in a chat gives the
   chat B first and then asks the backend to load it; until the backend starts to unload A
   (it plans the load first; I did not time this) the header says "Not loaded · Load" and
   the box names B as not loaded. Before, that same moment showed A's ready line under B's
   name with Send enabled, which is the bug. The new text is true but can look like a
   flicker. Saying "Loading…" there needs the store to expose which model a running switch
   loads, which is outside `newChat` and so outside this task.
2. **The message box during a waiting switch** reads "b.gguf is not loaded. Choose Load at the
   top." while the header also says "Changes the model when the reply ends · Cancel". Both are
   true, and Load there asks the usual "Stop it and restart?" question, but a dedicated
   sentence might read better. Not in the brief.
3. **Choices 3 and 4** (the automatic-choice switch is disabled too; the marks and the
   companions line are hidden too) go slightly past the brief's letter. Say so if you want
   either narrowed.
4. **Left alone, noticed:** (a) after "Unload to free memory" of model A, a chat on model B
   still says "Unloaded to free memory · Load" (pre-existing; Load loads B, so it works, but
   the words are about A). (b) `UsageLine`'s menu shows "the model: N GB" and "Where the model
   went" for the loaded model in any local chat; that file is not in my list, and the line is
   about this computer.
5. **"Unload to free memory" and Reload are now reachable only from a chat on the loaded
   model.** They live in the ready line's menu and nowhere else (`Installed.tsx` unloads only
   as part of Delete). A chat on B no longer shows A's ready line, so it no longer shows that
   menu; this follows from the brief and is how endpoint chats and the first screen already
   were, but a person in chat B who wants to free A's memory now has to open a chat on A (or
   load B, which replaces A). A place to unload that does not depend on the open chat would
   need a file outside this task.
6. **Task F3** will find `ChatView`'s `Composer` props and `send` exactly as they were; I did
   not touch draft handling or `send`'s return value.

---

# Fix round 1

**Status:** DONE_WITH_CONCERNS (all four findings are fixed and green; the concerns are small
leftovers and two places where I went a little past the ruling's letter, at the end).

Worked in `/home/user/hu-w1` on `wt/w1` as told. (The session's own working directory had
been moved to `/home/user/hu-c1`; I ran nothing there and changed nothing in it.)

## Commits

| SHA | Subject |
| --- | --- |
| `e4b684b` | Remember which model a running switch loads and keep the rules about the loaded model in one place, so the chat header and the message box can follow a switch and cannot drift apart. |
| `2fd0a39` | Say in the header that a chat's model loads from the moment it is picked, and keep a Model menu that unloads the other loaded model in the not-loaded line, so nobody clicks Load twice and memory can still be freed from any chat. |
| `db68ada` | Say in the message box that the model is still loading while a switch to the chat's model runs, and that the model changes when the reply ends while it waits, so the box agrees with the header. |

## What changed, finding by finding

### 1. The flicker after a pick (Important)

- `src/store/modelChange.ts`: `useWaiting` has a new field `path`, the model a switch loads
  while its call runs, null for a reload or an unload. `runChange` takes it as a fourth
  argument, sets it in the same synchronous `setState` as `kind`, and clears it in the same
  place `kind` is cleared (only when the change is still the newest one).
- Both ways to switch say which model they load: `switchModel` (same file) and `pickModel`.
  **`pickModel` is in `src/store/app.ts`, outside "only `newChat`"**: the ruling needs the
  path and only the caller has it, so I passed it there. That one argument is the whole change
  to `app.ts` in this round.
- `RuntimeIndicator`: when a switch to this chat's model is on its way and the runtime does
  not hold that model yet, the header draws the same loading line as for its own load, with
  no stage or percentage yet ("Loading model…", same element, attributes and classes). This
  holds while the other model is still ready, is being unloaded, has just been unloaded, or
  failed earlier, so the line no longer jumps through "Unloading…" either. Once the runtime
  holds the model, its own state takes over (stage and percentage, ready, failed).
- `ChatView`: in the same state the box says "The model is still loading…".
- A switch to another chat's model changes nothing in this chat (header and box, each tested).
- A load that waits for Studio still says so ("Studio is using the graphics card…"), not
  "Loading model…".

### 2. The box while a switch waits

While a switch to the chat's model waits (the header says "Changes the model when the reply
ends · Cancel") the box says "The model changes when the reply ends." The sentence is
`switchWaitingReason` in `src/lib/words.ts`, next to `waitingWords`, and both now take what is
waited for from one private function, so the two lines cannot name different things.

### 3. Freeing the other model's memory

In the not-loaded line, while another local model is loaded and ready, the state's words are
the button of a Model menu (`aria-label="Model menu"`, the same Radix menu, button classes,
list classes and item classes as the ready line's, now three shared constants). It has one
item, "Unload <name> to free memory", which runs the same function as "Unload to free memory"
(one `unload` shared by both items, so the busy question and the waiting line work the same).
No Reload and no Model settings… there. The name goes through `visiblePath` inside
`<bdi dir="ltr">`, exactly as the ready menu's label does. The ready line's own item still
reads exactly "Unload to free memory" (tested with the three items in order).

The menu is offered only while another model is ready: not while one loads, after one failed,
or when nothing is loaded. The line's shape for those states is unchanged (same element,
classes and `title`; the pinned tests are untouched and pass).

### 4. One shared rule

`src/store/modelChange.ts`, next to `isLoadedNow` (which is unchanged):

- `holdsModel(runtime, path)`: the runtime's model is this one, whatever its state. Used by
  `RuntimeIndicator` (`mine`) and `ChatView` (`mine`, and through it `otherModel`).
- `changeWaits(runtime, waiting)`: a change waits for the loaded model. It is the header's
  waiting-line condition, moved here unchanged, and the box now uses the same one.
- `switchingTo(runtime, path, switchPath)`: a switch to this model is on its way and the
  runtime does not hold it yet. Used by both for finding 1.

The ruling asked for one helper. I added the other two because findings 1 and 2 would
otherwise have put two new conditions in both files, which is the drift the finding is about.

## Tests, failing first

`npx vitest run src/store/modelChange.test.ts src/lib/words.test.ts src/components/RuntimeIndicator.test.tsx src/components/ChatView.unloaded.test.tsx`
before the code → **18 failed | 140 passed (158)** (saved as `f2/r1-red.txt`):

```
ChatView.unloaded  × says the model is still loading from the moment it is picked
                     expected 'b.gguf is not loaded. Choose Load at …' to be 'The model is still loading…'
                   × says the model changes when the reply ends while the switch waits for it
                     expected 'b.gguf is not loaded. Choose Load at …' to be 'The model changes when the reply ends.'
                   × names what the switch waits for as the header's line does
                   × says the model is still loading once the wait is over and the loaded model is being unloaded
                     expected 'The model is not loaded. Pick it agai…' to be 'The model is still loading…'
RuntimeIndicator   × says the model loads, in the words of its own load, while the other model
                     is still ready / is being unloaded / has just been unloaded / failed to load before
                     TypeError: Cannot read properties of null (reading 'title')      (no loading line)
                   × has a Model menu with one item, which names the loaded model and unloads it
                   × asks first when the loaded model is busy, as Unload to free memory does
                   × shows the loaded model's file name with hidden and right-to-left characters as codes
                   × keeps the not-loaded line as it was: the state, then Load, and only Load in the narrowest header
                     Unable to find an accessible element with the role "button" and name "Model menu"
words              × the message box of the chat a waiting switch loads says what the header's line says
                     TypeError: switchWaitingReason is not a function
modelChange        × holds a model whatever its state …             TypeError: change.holdsModel is not a function
                   × remembers which model a switch loads while its call runs, and forgets it when the call ends
                   × keeps the newer switch's model when an older switch ends     expected null to be '/m/c.gguf'
                   × says which model loads from both ways to switch …   expected [ null, null ] to deeply equal [ '/m/b.gguf', '/m/c.gguf' ]
                   × knows when a change waits for the loaded model …   TypeError: change.changeWaits is not a function
```

Two more were added and seen failing while I worked: `switchingTo` ("change.switchingTo is not
a function") and the narrow header's button box ("expected […] to include '@max-xl:size-4'").

Tests that passed while red are guards: a switch to another chat's model, a waiting change
that is not a switch to this chat's model, the menu only while another model is ready, the
own model's menu, a Studio wait.

One round-0 test changed: "says Not loaded while another model is ready…" asserted that there
is no Model menu; that line is gone, since the ruling adds one. Its other assertions stand.

A first version of the box tests failed for the wrong reason (my helper read the screen
inside `act`, before it had drawn); I fixed the helper and took the red run above after that.

After the code, the same four files: **4 files, 159 tests passed**.

## Final checks (on the tree that was committed)

| Check | Result |
| --- | --- |
| `npm run lint` | exit 0, no output |
| `npm run typecheck` | exit 0, no output |
| `npx vitest run` | 125 files passed, 1823 tests passed (28 new in this round), no stderr or warnings |

These ran once, on the final tree. I did not run them at each of the three commits; the first
only adds to the store and the other two use what it adds.

## Seen working in a browser

Not asked for, but the header's layout cannot be checked in jsdom, so I ran the repository's
preview harness (`e2e/preview`: the real app in Chromium, Tauri's IPC mocked) on its own port
with its own dependency cache, and removed both afterwards. Nothing of it is committed. What
follows was read on the committed tree (`db68ada`).

- **A real pick, frame by frame.** With the mocked backend taking two seconds over the load,
  I picked another model in the list and recorded the header and the box on every animation
  frame. Three states were seen, in this order, and "Not loaded · Load" was never among them:
  1. `Qwen3-8B-Q4_K_M.gguf  Remembers about 12,000 words (Automatic) · Change` / box on
  2. `gemma-4-12b-it-Q4_K_M.gguf  Loading model …` / `The model is still loading…`
  3. `gemma-4-12b-it-Q4_K_M.gguf  Remembers about 12,000 words (Automatic) · Change` / box on
- **The not-loaded line with its menu** at 1280, 900, 720 and 560 pixels: the header never
  runs over. From 900 pixels the button is "Not loaded" with its mark; at 720 and 560 only the
  mark and "Load" show. The mark alone measured 6 by 6 pixels, too small to hit, so in the
  narrowest header it now sits in a box that measures 16 by 16 pixels. The box also has a
  hover background; I did not look at the hover itself, its class is pinned in the test.
  The menu was opened at 1280 and at 560 pixels and read "Unload Qwen3 8B to free memory" (the preview's
  mocked backend gives the loaded model that name; the app gives the file name).
- **The waiting switch**: "Not loaded · Load" over "Changes the model when the reply ends ·
  Cancel", and the box reading "The model changes when the reply ends."

Screenshots: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/f2/shots/`
(18 PNGs); the two scripts are `shoot-f2.cjs` and `pick-f2.cjs` beside that folder.

## Files changed in this round

- `src/store/modelChange.ts`, `src/store/modelChange.test.ts` (7 new tests)
- `src/store/app.ts` (`pickModel`: one argument, see finding 1)
- `src/lib/words.ts`, `src/lib/words.test.ts` (1 new test)
- `src/components/RuntimeIndicator.tsx`, `src/components/RuntimeIndicator.test.tsx` (14 new tests)
- `src/components/ChatView.tsx`, `src/components/ChatView.unloaded.test.tsx` (6 new tests)

## Concerns

1. **The box names what the switch waits for**, as the header does: "…when the reply ends.",
   "…when the other app's request ends." or "…when the model check ends." The ruling gave only
   the first. With one fixed sentence the box would contradict the header whenever sharing or
   a model check is what holds the model. The cost is that `ChatView` asks `model_busy` every
   1.5 seconds while such a switch waits, as the header already does, so there are two polls
   for that time. A shared poll would need `src/lib/usePoll.ts` or a new store field.
2. **A cancelled switch can still flash the not-loaded line** for the few calls between the
   load call returning and the chat being put back on its old model (`pickModel` restores the
   chat after `runChange` ends). I did not time it. Closing it means reordering `pickModel`,
   which is beyond the one argument I was let into `app.ts` for.
3. **In the narrowest header the menu is a grey mark** in a 16 pixel box next to "Load". It
   can be hit and reached by keyboard, but it does not look much like a menu. The ready line's
   menu has the same weakness less sharply (its mark has words beside it at every width).
4. **The item uses the runtime's `modelName`**, which the app sets to the file name, through
   the same expression as the ready menu's label. If the name were ever missing it would read
   "Unload Local model to free memory", as that label would read "Local model".
5. **While a switch waits, the header still shows "Not loaded · Load"** above the waiting
   line, as approved in round 0, now with the menu. Load there asks the usual "Stop it and
   restart?" question.
6. Left alone as ruled: "Unloaded to free memory · Load" in a chat on B after A was unloaded.
