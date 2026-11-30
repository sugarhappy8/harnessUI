# Task F3 report: a refused send must not lose the message

Status: DONE_WITH_CONCERNS

- Worktree: /home/user/hu-w1 (branch wt/w1)
- BASE: db68ada72806b7a325f6153cf260c4b67c6fd341
- HEAD: e357b60a67eba221c244c6b1f5ce671d5cc208e2
- Nine commits, db68ada..e357b60. Nothing amended, rebased or pushed.

```
9d15d27 Make the store's send answer whether the app took the message, put a refused chat's Continue notice back, and show the error of a Stop the app could not do, ...
44c4ff5 Keep a message in the message box, and an edit in its edit box, until the app has taken it, ...
7ce53ff Say when more than 8 files were dropped on the message box, as for pictures, and attach the files that can be read when one of a drop cannot, ...
b7ef0c5 Say under an attached picture that the chat's loaded model can't read pictures and turn Send off, ...
5ac25b0 Add a place that keeps what is written in the message box for each chat, and for the new chat that has no id yet, ...
258a9b1 Give what was written on the first screen to the chat made from it and forget a deleted chat's draft, ...
3edb802 Keep the message box's text, pictures, files and mentions for each chat, ...
1657c7f Leave a message unsent in its own box when another chat is opened while its mentions are checked, and name the pictures line as the reason Send is off, ...
e357b60 Answer false and show the reason when the chat for a first message could not be made, ...
```

## What was built, by required behaviour

### 1. `send` answers true or false; the box clears only on true

`src/store/app.ts`, `send`: returns `Promise<boolean>` and never rejects.

- `true` once the app has stored the message and started the reply: on the turn's `started`
  event. The call to the app (`ipc.sendMessage`) only ends when the whole reply is written,
  so waiting for the call would have kept the text in the box for the whole reply. If the
  call ends without a `started` event, that also counts as `true`.
- `false` when the call is rejected before `started` (the refusal goes to `error`, the
  existing banner, exactly as before), when a reply is already running (nothing is called,
  as before), and when the chat for a first message could not be made (the error is shown).
- A rejection that comes after `started` still shows its error and clears the reply's view.
- The chat's notice about its last turn (the one with Continue) used to be cleared by any
  send. A send that is refused now puts it back.

`src/components/Composer.tsx`: `onSend` returns `Promise<boolean>`. The box keeps everything
until the answer is `true`. On `true` it removes what was sent and keeps what was typed or
attached after Enter (the app can take up to a second or two to answer when pictures or files
are attached). While an answer is awaited, a second Enter or Send does nothing.

### 2. Edit and resend keeps its box open

`src/components/MessageItem.tsx`: `onEditResend` returns `Promise<boolean>`; the edit box
closes only on `true`. `ChatView.tsx` passes the store's answer through.

### 3. "This model can't read pictures"

- Word: `COMPOSER_WORDS.cantReadPictures` in `src/lib/words.ts`, exactly the brief's text.
- `ChatView.tsx` decides: the runtime is ready, has no vision, and the loaded model is this
  chat's own (F2's `loadedHere`, from `isLoadedNow`). With no chat open it also applies,
  because the new chat would use the loaded model. It passes `picturesReason` to the Composer.
- `Composer.tsx` shows the line in the attachments group, on its own row under the pictures,
  only while a picture is attached and `disabledReason` is null. So one reason shows at a
  time, and not loaded, loading and "reply in the other chat" all come first. Only Send is
  off; typing and removing pictures still work. Files that are not pictures are unaffected.
  Send points at the line with `aria-describedby`.

### 4. Drafts per chat

- New module `src/store/drafts.ts`: a small zustand store of its own, keyed by chat id, with
  the key `new` for the chat that has no id yet. It is separate from `useApp` so that typing
  redraws only the message box (ChatView, Sidebar and ModelPicker read the whole `useApp`).
- A draft holds text, pictures, the pictures notice, files, the files notice, mention chips
  and the "could not be read" line. In memory only.
- Every draft has an `id` that stays the same when it moves. Late changes (a file still being
  read, the app's answer to a send) find their draft by id. So a picture still being read
  when another chat is opened lands in the chat it was dropped on.
- `app.ts`: the chat made while no chat is open takes the `new` draft. That covers the first
  Send, New chat from the first screen, a model picked on the first screen, and Studio's Send
  to chat. A new chat made while another chat is open starts empty. `deleteChat` drops the
  chat's draft.
- The Composer holds pictures and files as base64 text, not object URLs, so there is nothing
  to revoke.
- The mention picker closes when another chat is opened.
- A message whose mentions are still being checked when another chat is opened is not sent
  (the store sends to the open chat); it stays in its own chat's box.

### 5. File limit notice and `Promise.allSettled`

- `COMPOSER_WORDS.tooManyFiles(8)`: "8 files at most in one message. The rest were not
  added." It follows the pictures notice word for word. The Composer has its own
  `MAX_DOCUMENTS = 8`, the backend's limit. Removing a file takes the notice away.
- Files are read with `Promise.allSettled`: readable ones are attached, and each unreadable
  one says why (the sentences are joined).

### 6. A failed Stop shows the error

`app.ts`, `stop`: catches the rejection and puts it in `error` (the existing banner). No new
surface. This also covers Esc in `App.tsx` and Pause in the Task tab, which call the same
`stop`.

## Every caller of `send`, and what it does on `false`

| Caller | On `false` |
|---|---|
| Composer, through `ChatView` `onSend` | Text, pictures, files and chips stay; the banner shows why. |
| Edit and resend, `MessageItem` through `ChatView` `editResend` | The edit box stays open with the edited text and what is left attached. |
| `continueTurn` in the store (Continue after the step limit) | The notice with Continue is put back, so Continue can be pressed again. |
| `TaskTab.tsx` `resume` (Resume sends `RESUME_MESSAGE`) | Not changed, the file is outside my list. See concerns. |
| `regenerate` | Not a `send` caller; no typed input. Unchanged. |
| Studio's Send to chat (`studioResults.ts`) | Does not call `send`. It makes a chat if none is open and puts the picture in the box; the picture now goes into that chat's draft. |
| Welcome suggestions and the artifact "fix" request (`app:compose`) | Do not call `send`. They write into the shown chat's draft. |

## Tests: failing first, then passing

Each step's tests were written and run before the code.

Store, `src/store/app.send.test.ts` (new), before the code: 7 failed, 1 passed.

```
AssertionError: expected undefined to be false        (send answered nothing)
AssertionError: expected undefined to be true
AssertionError: promise rejected "{ code: 'unexpected', ... }" instead of resolving   (stop)
```

Message box and edit box, before the code: 7 failed.

```
ChatView.send > stays in the box, with the reason in the error line
  AssertionError: expected '' to be 'A long question that took a while to ...'
ChatView.send > keeps an edit in its edit box
  Unable to find an accessible element with the role "textbox" and name "Edit message"
Composer > keeps the text, the picture, the file and the mention
  AssertionError: expected '' to be 'explain @calc.py#add and this picture'
Composer > leaves in the box what was typed and attached after Enter
  AssertionError: expected 'First questionAnd a second one' to be 'And a second one'
MessageItem > keeps the edit box open with the edited text and what is attached
  AssertionError: expected undefined to be 'What is wrong in this picture?'
```

Files, before the code: 5 failed.

```
Unable to find an element with the text: 8 files at most in one message. The rest were not added.
one file that cannot be read ... > Unable to find an accessible element with the role "img"
TypeError: COMPOSER_WORDS.tooManyFiles is not a function
```

Pictures reason, before the code: 4 failed (the line was not found; the word was undefined).

Drafts module: failed on the missing module, then 5 passed.

Drafts in the store, before the code: 4 failed.

```
AssertionError: expected '' to be 'My first question'
AssertionError: expected 'Never sent' to be ''
```

Drafts in the message box, before the code: 8 Composer tests and 2 ChatView tests failed.

```
is not shown in another chat > expected 'explain @calc.py#add and this picture' to be ''
a picture still being read ... > expected <div role="group" ...> to be null
a note about a file ... > expected <span class="text-xs text-danger"> to be null
the list of files to mention closes ... > expected <ul role="listbox" ...> to be null
```

Last two steps: 2 failed (Send's reason link; a send after a chat switch during the mention
check), then 1 failed (`send` rejected when the chat could not be made).

After the code, all of the above pass.

Tests that passed on their first run, and why:

- ChatView "a Stop the app could not do" and "a Continue the app refuses": the store fix had
  landed in the first commit. Their failing run is the store test.
- ChatView "first screen" tests for a refused first message and for New chat: with one shared
  box the text stayed anyway. I checked they can fail: with the `adoptNewChatDraft` call in
  `newChat` taken out, all three first-screen tests fail. The call was put back.
- A few tests that assert a line is absent (a vision model, an endpoint chat, a model not
  loaded) are guards.

## Checks

| Command | Result |
|---|---|
| `npm run lint` | clean, before every commit and at HEAD |
| `npm run typecheck` | clean, before every commit and at HEAD |
| `npx vitest run` at BASE | Test Files 125 passed (125), Tests 1823 passed (1823) |
| `npx vitest run` at HEAD | Test Files 128 passed (128), Tests 1877 passed (1877) |
| `python3 -I scripts/docs_test.py` | Ran 84 tests, OK |

An earlier full run, before the last commit, had one failure:
`src/components/studio/StudioBoundary.test.tsx` "Back to Studio ..." timed out at 5000 ms.
The machine's load average was 16 to 23 at the time, the test passes when run alone, and it
is in a file I did not touch. The final run at HEAD was clean.

## Files changed outside the brief's list

| File | Why |
|---|---|
| `src/store/drafts.ts`, `src/store/drafts.test.ts` (new) | The small module the store owns for per-chat drafts. |
| `src/lib/words.ts`, `src/lib/words.test.ts` | The two new sentences. |
| `src/store/app.send.test.ts`, `src/components/ChatView.send.test.tsx` (new) | Tests for the named files. |
| `src/components/workbench/TaskTab.test.tsx` | One line: its stub of the store's `send` returned `undefined`, which no longer typechecks. |
| `src/components/FolderChip.test.tsx` | Two lines: `onSend={() => undefined}` no longer typechecks. |
| `src/components/useDroppedPrograms.test.tsx` | The same stub fix, plus emptying the drafts between tests. This file renders the real Composer for the same chat in every test, and drafts now outlive the box. |

No production file outside the brief's list was changed except `words.ts` and the new
`drafts.ts`.

## Concerns

1. Task tab Resume (`src/components/workbench/TaskTab.tsx`, not in my list): it sets the
   task active and then sends. If that send is refused, the task stays active with nothing
   running and the banner shows why. The person has to press Pause and then Resume to try
   again. `send` now returns `false` there, so the fix is small: set the task back to paused
   on `false`.
2. A refusal that comes after the message was stored. In the backend, `send_message` stores
   the user message and only then assembles the turn; `assemble` can fail (for example pinned
   text that does not fit) before `started`. The webview sees a refusal, so the box keeps the
   text, but the message is already in the chat's database. Sending it again makes a second
   version of that message. Nothing is lost. The order is in Rust, which this task does not
   touch.
3. The box now empties when the message appears in the chat, not when Enter is pressed. With
   a remote endpoint that is slow to answer, or with pictures and files to store, that is a
   visible moment. During it Stop is shown and the typing dots run. Text typed in that moment
   is kept.
4. `useDroppedPrograms.ts` (not in my list): "Add a folder…" inserts a path after a wait,
   using the box's current text. If another chat were opened during that wait, the other
   chat's text would be written into the first chat's draft. The folder picker is a native
   modal dialog, so I do not think this can happen in the app.
5. Drafts with pictures hold their bytes in memory until they are sent, removed, their chat
   is deleted, or the app restarts.
6. The end-to-end scripts in `e2e/` were not run (they need the built app). I read
   `m1_chat.py` and `m3_agent.py`: they type, press Enter and wait for the reply, which still
   works.
