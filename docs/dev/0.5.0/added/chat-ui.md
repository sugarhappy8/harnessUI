# Added to 0.5.0: the chat - what the model is doing while you wait, many tool calls, the approval card, the welcome page, the model menu, and the Talk and message-box leftovers

These are the design notes and the task plan for eight kit items that now ship in 0.5.0 with the
rest of the kit. A T3 helper (designer) wrote them in DESIGN ONLY mode, reading the code on
`claude/0.5.0` at commit a47c737 and checking the fix round's citations again at 3df1512. Nothing here is code; each task below is built tests first by
the helper its tier names.

| Kit item | What the person gets | The kit's own release (for tracing only; all of it ships in 0.5.0) | Built now? | Section |
|---|---|---|---|---|
| A8.4 | Talk's "made-up words" rules in one tested place, "I didn't catch that" only for made-up words, and a test for every row of the owner's try-out sheet that sound can stand for | 0.5.0, after F1 | yes, with the safe settings (OD-8) | [1](#1-a84-talk-tuning-with-the-safe-settings) |
| B6 | One short line beside the dots saying what the model is doing; the load's progress in the card you pressed *Load it* in | 0.6.0 | yes | [2](#2-b6-say-what-the-model-is-doing-while-you-wait) |
| B7 | Tool calls in a row fold under one line, "Used 5 tools"; lighter tool cards with coloured status words | 0.8.0 | yes | [3](#3-b7-many-tool-calls-under-one-line) |
| B9 | A question shows once: the tool card hides while its approval card is open; the approval card gets an amber edge | 0.6.0 | yes (OD-9 as today) | [4](#4-b9-the-approval-card-shows-the-action-once) |
| B10 | One welcome for "no chat" and "empty chat": greeting, box in the middle, starters as chips under it; folder starters open the folder picker | 1.0 | yes | [5](#5-b10-one-welcome-page) |
| B11 | The model menu: three plain groups, size, quantisation and a fit dot per local model, one fixed width | 0.6.0 | yes | [6](#6-b11-the-model-menu) |
| B1.4 | In Studio and Voice, the side list shows that section's recent items | Later | planned; waits for the owner's yes on this design (the kit asks for it before code) | [7](#7-b14-studio-and-voice-recent-items-in-the-side-list) |
| B4.4 | The model chip and Thinking move into the message box | Later | planned (two tasks); waits for the owner's yes on this design (the kit asks for it before code) | [8](#8-b44-the-model-chip-and-thinking-in-the-message-box) |

The tasks are in `.cache/added/chat-ui.json`: 19 entries, orders 1000 to 1018. 15 are built now.
4 (B1.4.1, B1.4.2, B4.4.1, B4.4.2) are planned in full and wait for the owner's yes on sections 7
and 8. No item is over the owner's 24-hour rule; the longest are B11 and B4.4 at 7.2 hours
(section 9).

---

## 0. How to read this

**Where these notes connect.** They build on the 0.5.0 chat work in
[design.md, Part 2](../design.md#part-2---the-chat-screen) (B1 to B5) and on the detailed blocks of
`docs/dev/0.5.0/chat-design.md`, which B1.0-design, B2.0-design, B3.0-design, B4.0-design and
B5.0-design are writing now. Every builder of a task here reads that file first: these items edit
the components B1 to B5 reshape (the header, ModelGate, the message box, the Talk store). A8.4
connects to [design.md, A8](../design.md#a8-talk-drops-a-sound-without-a-sign-the-pause-before-sending-is-fixed).

**Kit design pages this page replaces.** The kit puts B6 to B11's design blocks in
`docs/dev/0.6.0/chat-design.md`, B1.4's in `docs/dev/<release>/sidebar-sections.md`, B4.4's in
the release's `chat-design.md` and A8.4's safe part in `docs/dev/<version>/a8-talk-tuning.md`.
This page is all of them for 0.5.0, so no helper writes them again. The tuning that needs the
owner's notes (every number, and any word added to or removed from the drop list) stays with
tasks-all's `A8.4-design` and `A8.4`, which still wait on F1.4.

**Rules for every task** (from [plan.md](../plan.md), "Global constraints"):
- One release branch, `claude/0.5.0`; each commit starts with its task id ("B7.1: ...").
- **Tests first.** Write the named tests, see them fail for the reason you expect, then write the
  code. Never skip, delete or loosen a test.
- **Words** go in `src/lib/words.ts`, in a block commented `[0.5.0 <id>]`. No new word says
  "Ctrl+" (use `shortcut()` from B20.3 when a key is named). The words below are ready to paste.
- **No new Tauri command** in any item here. B11.2 adds three fields to an existing command's
  answer; nothing else crosses into Rust.
- **No schema step** in any item here.
- **Screenshots**: before (a worktree of main) and after, at 1200x800, 1024x768 and 720x480, light
  and dark, with `--strict` (BUILD-ENV.md section 4); look at every one; never commit them. New chat
  screens follow the Talk pattern in `e2e/preview/shoot.mjs` (a list of states pushed once per size
  in `TALK_SIZES`, `shoot.mjs:651-709`; ids end in the size tag; chat-only ids go in `NOT_STUDIO`
  as `shoot.mjs:711` does for `t-`).
- **The header safety rule** (B1-chat-design.md rule 8) holds for every task here: Allow all and
  Full access (the approval chip in its colour), Whole computer and the Cloud mark are always in
  sight, never in a menu, and never inside something Talk hides.
- **Data folders.** Never run the dev app against
  `~/Library/Application Support/io.github.sugarhappy8.harnessui`; never use `~/harnessUI` as a
  test path.
- **Files shared by everyone** (`words.ts`, `ipc.ts`, `types.ts`, `ipc.test.ts`,
  `e2e/preview/mock/ipc.ts`, `shoot.mjs`, `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`) are
  appended to by any task. `e2e/preview/README.md` and `docs/MILESTONES.md` are written only by the
  last docs task, B11.4, so the lanes do not fight over them.

**The app's rules.** No item here adds a network request, an account, telemetry, a stored secret or
a kept recording. Everything shown comes from what the app already holds on this computer. Each
section says how.

---

## 1. A8.4: Talk tuning with the safe settings

### What the person gets
"I didn't catch that" (A8.1) shows only when Talk dropped words it thinks the speech engine made
up, not when it dropped the app's own voice coming back (the reply's echo) or silence. Nothing is
dropped that was sent before, and nothing is sent that was dropped before. Behind that, the rules
that decide what Talk throws away live in one small, tested module, and the owner's try-out sheet
has a matching test for each row that sound can stand for, so the tuning after the owner's
real-microphone try-out (F1) is a change of expected values, not a hunt through the store.

### Why "safe settings"
The kit tied A8.4 to the owner's written notes from F1, which do not exist yet. Without them,
nothing is tuned: what Talk sends and what it drops stay exactly as they are.
- **No word is added to or removed from the drop list.** Adding one would stop some short sounds
  reaching the model, which is a tuning choice for the notes. Four candidates are written down
  below for tasks-all's `A8.4-design` to weigh against the notes.
- A word a person really says as a whole answer stays on the list (`okay`, `thanks`, `thank you`,
  `bye`, `you`). Dropping an invented "Okay." is the safe side: in Allow all or Full access an
  invented "okay" can read to the model as "go ahead". A8.1 now shows "I didn't catch that" when
  this happens, so a real "Okay" is no longer lost without a sign.
- `SHORT_UTTERANCE_MS` (1500), `SHORT_BARGE_IN_MS` (800) and every VAD number stay as they are,
  including the drone limit (`minWindowMs` 1600, `stuckMs` 3000).
- No recording is kept or used (OD-8, safe default (a)). The tests are synthetic sound.

### Today
- `HALLUCINATIONS` is `src/store/talk.ts:174-186` and already holds `okay` (`:181`);
  `SHORT_UTTERANCE_MS` is `:188`, `SHORT_BARGE_IN_MS` `:191`, `normaliseWords` `:196`,
  `dropWords` `:202-208` (three reasons in one boolean: no words; a listed phrase in a sound under
  1500 ms, `:205`; with `strictStart`, a sound under 800 ms of fewer than two words, `:206`),
  `cleanWords` `:214-218` (punctuation alone already counts as no words).
- So today a one-word "Stop." of under 800 ms that began under the higher bar (while the reply
  played) is dropped as the reply's echo (`talk.ts:206`). That stays.
- The drop branch is `talk.ts:598-603`; `ms` there is the whole utterance's audio (`:598`), which
  includes the 300 ms pre-roll and up to 200 ms trail (`vad.ts` header), so 1500 ms is about one
  second of speech.
- The drone limit is `minWindowMs: 1600` and `stuckMs: 3000` (`src/lib/talk/vad.ts:153-154`); its
  known limit (a held note over about 4.5 s is cancelled) is written at `vad.ts:62-66`. The same
  rule decides what happens when a fan switches on mid-sentence: the steady sound is a "start that
  is a noise", so the utterance is **cancelled**, not ended (the `vad.ts` header, `cancel`), and
  the fan is learned. `src/lib/talk/vad.test.ts:541` pins a fan alone. A reviewer fed `createVad`
  2.4 s of speech-like sound followed by a steady 0.12 (or 0.03) noise and got start, cancel: the
  speech said just before the fan came on is lost.
- The owner's try-out sheet lists the sounds to try, in "Words and sounds"
  (`docs/dev/0.4.1/owner-tryout.md:57-72`), and has a "Short words Talk dropped" list (`:76-78`).
- The synthetic-sound helpers live inside `src/lib/talk/vad.test.ts` (bursts, speech-like sound,
  ticks, fans), not in a shared file.
- tasks-all's `A8.1` adds the "I didn't catch that" notice; its own note leaves open whether an
  echo drop shows it (design.md, A8, says: only for the word-list drop).

### How it works
- **New pure module `src/lib/talk/drops.ts`.** `HALLUCINATIONS`, `SHORT_UTTERANCE_MS`,
  `SHORT_BARGE_IN_MS`, `normaliseWords`, `cleanWords` and `dropWords` move here from the store,
  unchanged. `src/store/talk.ts` re-exports them, so every import and test keeps working.
- **One new function**: `dropReason(text: string, ms: number, strictStart: boolean): "noWords" |
  "madeUp" | "echo" | null`, checked in that order, each exactly today's condition (`:203-206`).
  `dropWords` becomes `dropReason(...) !== null`, so it answers the same for every input. The
  store's drop branch shows A8.1's notice only for `"madeUp"` (an echo drop is the app hearing
  itself; no words is silence). If A8.1 already landed with another condition, it is switched to
  `dropReason === "madeUp"` and A8.1's tests stay green.
- **Candidate phrases (not added here).** Whisper-style speech engines are known to invent
  `thank you for watching`, `please subscribe`, `like and subscribe` and
  `subtitles by the amara org community` from noise. They go to tasks-all's `A8.4-design` as
  candidates to add once the owner's notes show what the engine invents in the owner's rooms.
- **Shared sound helpers**: the generators in `vad.test.ts` move to
  `src/lib/talk/testing/sound.ts` (imported only by tests), so the try-out tests and `vad.test.ts`
  use the same sounds.
- **Try-out tests**, `src/lib/talk/tryout.test.ts` (new), one `it` per row of the sheet that sound
  can stand for. Each feeds `createVad` with synthetic sound, then feeds `dropReason` the words a
  speech engine would plausibly return, and pins what Talk does today:

  | Sheet row | Synthetic sound | Words fed | Pinned result |
  |---|---|---|---|
  | One-word answer: Okay | a 400 ms speech-like burst in a quiet room | "Okay." | start, end (one utterance); dropped as `madeUp` (shown as "I didn't catch that") |
  | One-word answer: Thanks | the same | "Thanks." | dropped as `madeUp` |
  | One-word answer: Yes | the same | "Yes." | sent |
  | Cough | a 200 ms broadband burst | "" and "Thank you." | start, end; `noWords`; `madeUp` |
  | Keyboard typing nearby | 20 ms ticks every 150 ms at 0.03 | none | no utterance starts |
  | TV on in the room | steady speech-like sound at the room's level, then a voice at 4x | the voice's words | the room is learned; the voice is one utterance |
  | Fan switches on mid-sentence | 2.4 s of speech-like sound, then a steady 0.12 noise for 10 s | none (nothing reaches the engine) | start, then cancel: the speech before the fan is lost, the fan is learned, no 60 s run (today's known limit) |
  | A sentence of about 20 seconds | 20 s of speech-like sound with natural dips | a long sentence | one utterance, not cut by the 60 s limit |
  | Silence for 60 seconds | 60 s at the floor | none | levels only, no utterance |
  | Speak over the reply | strict mode, a voice over 0.02 for 600 ms | "Stop." | starts; the utterance is 800 ms or more, so "Stop." is sent; a 250 ms echo burst does not start |

  The tap and approval-card rows are Talk store behaviour, already covered by `talk.test.ts`.
- **Drone limit and the fan (designed, not built).** A way to let a long sung note through, and to
  keep the speech said before a fan switches on, would be to hold `stuckMs` off while the
  utterance's first second held real speech (its running minimum fell under the continue bar),
  and on a cancel after real speech hand over the part before the steady sound. Both need
  real-room data to set safely, so they go to tasks-all's `A8.4-design` with the owner's notes.
  The known limits stay in the CHANGELOG.

### After A8.4.1 (for tasks-all's `A8.4-design` and `A8.4`)
tasks-all's entries cite `src/store/talk.ts:174-186` and list `talk.ts`. Once A8.4.1 lands, the
list and the two time constants live in `src/lib/talk/drops.ts` (`talk.ts` only re-exports them),
and the sound helpers live in `src/lib/talk/testing/sound.ts`. The integrator adds `A8.4.1` to
`A8.4-design`'s depends_on, so the later builder edits `drops.ts` and changes the expected values
in `tryout.test.ts`. The notes for `A8.4-design` carry: the four candidate phrases above, the
drone-limit idea, and "speech said just before a fan switches on is lost".

### App rules
No audio is kept, written or sent; the tests make their own sound. The list is code. OD-8 is kept.

### Decision
- **OD-8** (may test recordings be kept?): safe default (a), keep none, built. No tuning without
  the owner's notes: the drop list and every number stay as they are.

### Words
None new. ("I didn't catch that" is A8.1's `TALK.notCaught`.)

### Tests (first)
- `src/lib/talk/drops.test.ts` (new):
  `it("gives the reason a sound's words are dropped: none, made up, or the reply's echo")`;
  `it("answers like dropWords did for every listed phrase, length and start")` (a table over the
  list, 1499 and 1500 ms, 799 and 800 ms, strict and not);
  `it("never drops yes, no or stop when the sound began under the normal bar, at any length")`
  (`strictStart` false, 300 ms to 5 s);
  `it("never drops yes, no or stop of 800 ms or more that began under the higher bar")`
  (`strictStart` true, 800 ms and 1200 ms);
  `it("drops a one-word Stop. under 800 ms that began under the higher bar as the reply's echo")`
  (`strictStart` true, 600 ms: `"echo"`; pins today's `talk.ts:206`).
- `src/lib/talk/tryout.test.ts` (new): one `it` per table row, named after the sheet row, for
  example `it("try-out: one-word answer Okay is one utterance, dropped as made up")` and
  `it("try-out: a fan switching on mid-sentence cancels the utterance and is learned")`.
- `src/store/talk.test.ts`: `it("shows I didn't catch that only for made-up words, not for the reply's echo")`.
- `vad.test.ts` keeps every test, now importing the shared sounds; "the defaults are the plan's
  values" (`vad.test.ts:130`) proves no number moved.

### CHANGELOG (0.5.0, Known limits)
"Talk: words said just before a fan or another steady sound switches on are lost; the fan is
learned and Talk listens again. Tuning from real microphones waits for the owner's try-out."

### What this Mac cannot check
Which phrases the speech engine invents in the owner's rooms, and how often a fan or a heater
switching on cuts a sentence. That is F1.

### Owner-only
F1 (the real microphone on both computers) and its written notes feed tasks-all's `A8.4-design`.

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1000 | A8.4.1 | `drops.ts` with `dropReason`, shared sounds, try-out tests, notice only for made-up words | T2 | M | 2.5 | A8.1, A8.2, B5.1 |

Chain: A8.4.1 = 2.5 h; item time 2.5 x 1.2 = **3.0 h**. Not skipped.

---

## 2. B6: Say what the model is doing while you wait

### What the person gets
While a reply has not written its first word, a short grey line beside the three dots says what
is going on: "Reading your message", "Reading what the tool found", "Reading the results of 3
tools" or "Thinking". A message sent while the model loads still says "Your message will send when
the model is ready." under the box, and once the load's pace is steady a quiet "About 20 seconds
left" shows on the line under it. After *Load it* in the not-loaded card, the card stays with a progress bar, the
stage and the percent until the model is ready.

### Today
- The live dots: `<div className="typing-dots enter-fade" role="status" aria-label="The model is
  working">` at `src/components/ChatView.tsx:860`; the dots of a reply this window did not start
  are at `:883` with the fixed sentence at `:888`.
- The dots show only when no text has come, no tool runs and no approval waits (`:857-859`).
- A message sent while a local model loads **starts no turn**: the box holds it
  (`src/components/Composer.tsx:426-430`, `setQueued`) and shows `COMPOSER_WORDS.queued`, "Your
  message will send when the model is ready." (`src/lib/words.ts:1951`), as a status line
  (`Composer.tsx:588-592`, `<span role="status" data-queued>`). After Send the person's text stays
  in the box, read-only (`Composer.tsx:634`), so the placeholder (ChatView's `STILL_LOADING`, "The
  model is still loading…", `ChatView.tsx:459`) is not visible then, and the queued line is the
  only place that says the message goes out by itself. So no dots show during a load: the time
  left belongs under the box, next to the queued line, not beside the dots.
- Three tests pin the queued line and the placeholder: `src/components/Composer.queue.test.tsx:20`
  (the literal "The model is still loading…") and `:51` (`[data-queued]`'s text is exactly
  `COMPOSER_WORDS.queued`), `src/components/ChatView.queue.test.tsx:137` (the same) and
  `src/lib/words.test.ts:2140` (the queued words are plain).
- `runtime.progress` (0 to 1) and `runtime.loadStage` are in `RuntimeStatus`
  (`src/lib/types.ts:215-245`); the header draws them with a `brand-gradient` bar
  (`src/components/RuntimeIndicator.tsx:310-345`).
- `live.tools` loses each tool once its result is stored (`src/store/app.ts:355-364`), so counting
  finished tools from `live.tools` alone would fall to 0 mid-turn.
- ModelGate hides as soon as the app holds the chat's model, loading or not
  (`src/components/ModelGate.tsx:28-36`). B3.1 restyles it as one notice card with *Load it* and a
  shared `gateShows(...)`.

### How it works
- **`src/lib/waitWords.ts` (new), pure:**
  ```ts
  export interface WaitState { loading: boolean; secondsLeft: number | null; reasoning: boolean; toolsDone: number }
  /** The line beside the dots, or under the box while a message waits for a load. */
  export function waitLine(s: WaitState): string
  /** Seconds left from samples [ms, progress 0..1]; null until progress >= 0.10 and 2 s since the
   *  first sample at or over 0.01; null when the new value is 1.5x the last one shown or more. */
  export function secondsLeft(samples: readonly [number, number][], lastShown: number | null): number | null
  /** Tool results the reply is reading now: the stored results of this turn's newest assistant
   *  step, plus its live tools that finished but are not stored yet. */
  export function toolsJustRun(messages: readonly MessageDto[], since: number | null, live: readonly LiveTool[]): number
  ```
  `waitLine` order: loading first ("Loading the model"), then reasoning ("Thinking"), then
  `toolsDone` (1: "Reading what the tool found"; more: "Reading the results of N tools"), else
  "Reading your message". (The loading answer is for completeness and the hook's tests; while a
  load runs no dots show.) `secondsLeft` uses the average rate since the first sample at or over
  1%, and rounds to 5 s under a minute and to whole minutes from 60 s on (60 to 89 s is "about 1
  minute left").
- **`src/lib/useLoadEta.ts` (new)**: a hook that keeps `[Date.now(), progress]` samples while
  `runtime.state === "starting"`, clears them when the state changes, and returns
  `secondsLeft(samples, lastShown)`, keeping `lastShown` in a ref.
- **ChatView**: beside the live dots, `<span data-wait-line className="text-meta">{line}</span>`,
  and the dots' `aria-label` becomes the same line. `role="status"` re-announces only when the
  text changes, which is what we want. The detached dots (`:883`) keep their sentence.
- **Composer**: the queued status line keeps its meaning and its words: `<span role="status"
  data-queued>` still holds exactly `COMPOSER_WORDS.queued`, so the screen reader hears it once,
  when the message is held, and the three tests above stay green unchanged. When the hook has an
  estimate, a `<p data-load-left className="px-1 text-xs text-fg-muted">` shows
  `CHAT_WORDS.wait.left(s)` on its own line. It is drawn as a sibling right after the
  `<div data-composer-notices aria-live="polite">` (`Composer.tsx:578`), not inside it: every
  child of that div is inside a polite live region, so a span beside the status would be read out
  again at each 5-second change. Outside it, a screen reader still finds the line when reading
  the box. No estimate yet: the sentence alone. The placeholder `STILL_LOADING` stays as it is (it shows before Send). Nothing
  is removed from `words.ts`.
- **ModelGate loading form**: a component state `pressed` (declared with the other hooks, above
  the early returns at `ModelGate.tsx:23`) is set when the person presses *Load it* in this card.
  Between the press and the runtime's `starting`, ChatView passes `switching` true and today's
  card returns `null` (`:23`); with `pressed` set it stays instead (the early return becomes
  `props.switching && !pressed`), so the card does not blink. While `pressed` and the runtime is
  `starting` for this chat's model, the card stays and shows a 6 px `brand-gradient` bar at `runtime.progress` (indeterminate when null), the
  stage in `loadStageWords(...)` and the percent. When the model is ready (or the load fails, or
  another chat is opened) `pressed` clears and the card goes, as B3 decides for those states. A
  load started elsewhere never brings the card back, because `pressed` lives in this card only.
  The header's own progress stays: two places show one load for a few seconds, which the kit
  accepts because this one sits by the button just pressed.

UI sketch (live reply, after one tool):
```
•••  Reading what the tool found
```
Under the box while a message waits:
```
[ ... the message ... ]                                 [ Don't send ]
Your message will send when the model is ready.
About 20 seconds left
```

### Screens at 720x480
The line is one `text-meta` line; at 720 px it truncates with an ellipsis (`min-w-0 truncate`) and
never wraps the dots. Under the box the time left is its own line under the notices; the queued
sentence itself is never cut. The card's bar is full width under its sentence.

### App rules
Only state the app already has (the runtime status, the chat's messages) is read; no estimate is
stored or sent.

### Decisions
None.

### Words (`CHAT_WORDS`, block `[0.5.0 B6]`)
```ts
  wait: {
    loading: "Loading the model",
    left: (s: number) => {
      if (s < 60) return `About ${s} seconds left`;
      const m = Math.round(s / 60);
      return m === 1 ? "About 1 minute left" : `About ${m} minutes left`;
    },
    reading: "Reading your message",
    toolOne: "Reading what the tool found",
    toolMany: (n: number) => `Reading the results of ${n} tools`,
    thinking: "Thinking",
  },
```
`CHAT_WORDS.modelGate` gains `loadingTitle: (name: string) => \`Loading ${name}\`` and
`loadingPct: (pct: number) => \`${pct}%\``.

### Tests (first)
- `src/lib/waitWords.test.ts` (new): `it("says Reading your message before any tool, and Reading what the tool found after one")`;
  `it("says Reading the results of 3 tools after three")`; `it("says Thinking while thinking is written")`;
  `it("gives no estimate before 10 % and 2 s, then a rounded one")`; `it("hides an estimate that jumps up by half or more")`;
  `it("says about 1 minute left from 60 to 89 seconds, and minutes after")`;
  `it("counts this turn's stored results and finished live tools, not earlier turns'")`.
- `src/components/ChatView.test.tsx`: `it("B6: the dots carry the wait line as their name and show it beside them")`.
- `src/components/Composer.queue.test.tsx`: `it("B6: a held message keeps its sentence as the status and shows the time left under it, outside the live region")`
  (the `role="status"` text stays exactly `COMPOSER_WORDS.queued`; `[data-load-left]` shows
  "About 20 seconds left" once the hook has an estimate, has no ancestor with `aria-live`, and a
  change of the time left leaves the status node's text untouched). The existing cases there, in
  `ChatView.queue.test.tsx` and in `words.test.ts` stay as they are, never skipped or loosened.
- `src/components/ModelGate.test.tsx`: `it("B6: after Load it, the card shows the load's stage and percent until the model is ready")`;
  `it("B6: a load started elsewhere does not bring the card back")`.

Preview (the Talk pattern; ids end in the size tag, files are `<id>-<theme>.png`):
- `b6-wait`: `?agent=many&hold=tools` (B7.1's mock: the three tools finish, then the reply waits
  before its first word, so the dots show with "Reading the results of 3 tools").
- `b6-queued`: `?load=progress` (B6.2's mock: the chat's model is not loaded, and a load started
  from anywhere stops at 45% with a stage and stays there). Open the chat, press the header's
  Load (a load started elsewhere, so the card stays hidden), type a message and press Send; the
  shot shows the held message and the queued line. (The time
  left needs samples over seconds, so the shot may show the sentence alone; the unit test proves
  the estimate.)
- `b6-loading`: `?load=progress`, open the chat and press *Load it* in the card: the card's
  loading form at 45% (B6.2).
All at the three sizes. The "before" is the same steps on a worktree of main where its mock
allows (main has neither stop, so `b6-wait`'s before is `?agent=run`, the closest state).

### What this Mac cannot check
How steady the estimate is on the Windows PC's slower disk.

### Owner-only
None. (Hand check: unload, send, press *Load it*, watch the card and the line.)

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1006 | B6.2 | ModelGate's loading form after *Load it*; `?load=progress` mock | T2 | S | 1.5 | B3.1, B3.2 (ModelGate), B13.1 (`mock/data.ts`) |
| 1007 | B6.1 | `waitWords.ts`, `useLoadEta.ts`, the line beside the dots, the time left beside the queued line | T2 | M | 2.5 | B6.2 (its `?load=progress`), B7.1 (same ChatView, its `hold=tools`), B3.1, B4.1, B4.2, B4.3 (Composer) |

Chain: B6.2 then B6.1 = 1.5 + 2.5 = 4.0 h; item time 4.0 x 1.2 = **4.8 h**. Not skipped.

---

## 3. B7: Many tool calls under one line

### What the person gets
A reply that runs five tools in a row shows one row, "Used 5 tools", which opens to the five
cards. While it works the row says "Using 5 tools…" and is open; when the reply ends it folds,
unless the person opened or closed it. Failures and questions are counted on the row ("· 1 failed"
in red, "· 1 waiting for you" in amber). The cards themselves are lighter (a hairline border, no
shadow, a bare icon) and their status word takes its icon's colour.

### Today
- Each card is `rounded-2xl border border-border bg-surface text-sm shadow-soft`
  (`src/components/ToolCallCard.tsx:250`) with an icon tile `size-7 rounded-lg bg-accent/10
  text-accent` (`:262-264`). The helper and failure lines under the name are indented to sit past
  the tile, `pl-[4.875rem]` (`:278`, `:284`): removing the tile must change that inset.
- `StatusIcon` (`:60-76`) colours ok green, waiting amber and the default (error) red; denied,
  cancelled, refused and stopped are grey. The status word is always `text-meta` (`:274`);
  `STATUS_TEXT` is `:78-87`.
- ChatView draws one card per stored call (`ChatView.tsx:795-811`) and per live call not stored
  yet (`:831-841`). A step's MessageItem is drawn only when it has text, thinking, an error, or is
  not tool-only (`:779-784`); `MessageDto` has `text`, not `content` (`src/lib/types.ts:46`).
- The success colour is `#1c7c3c` on white and `#5fd38a` on `#191b21` (`src/styles.css:34`,
  `:59`, `:84`); by the WCAG formula both are over 4.5:1 on the card, so `--success-text` is
  probably not needed (the test decides).
- The preview's `?agent=run` runs one command (`e2e/preview/mock/chats.ts:29`), so it cannot show
  a group of two or more.

### How it works
- **`src/lib/toolGroups.ts` (new), pure:**
  ```ts
  export interface ToolRun { firstMessageId: number; callIds: string[] }
  /** Whether ChatView draws a step's MessageItem (text, thinking, error, a user message ...): the
   *  same test as ChatView.tsx:779-784, moved here and used there. */
  export function drawsMessage(m: MessageDto): boolean
  /** Runs of 2 or more tool calls with no drawn message between them, over the steps shown. A run
   *  ends at a user message, at a step that draws a message, or at the end. Live calls not stored
   *  yet join the last run when it reaches the end (or form one with it). */
  export function toolRuns(steps: readonly MessageDto[], liveCallIds: readonly string[]): ToolRun[]
  /** For one step: its own cards, the group (at the run's first step), or nothing (inside a run). */
  export function stepPart(runs: readonly ToolRun[], messageId: number): { kind: "own" } | { kind: "start"; run: ToolRun } | { kind: "inRun" }
  ```
- **`src/components/ToolGroup.tsx` (new)**: props `{ calls: ToolCallView[]; running: boolean;
  waitingIds: ReadonlySet<string> }`. A button row (chevron, a wrench icon, the words, the counts)
  with `aria-expanded`, named "Used 5 tools, 1 failed". State `open: boolean | null` (`null`
  follows `running`), kept in a module-level `Map` keyed by the run's first call id so a redraw
  or a new step does not reset it. Open, it draws the cards it is given, leaving out calls in
  `waitingIds` (B9.1: their approval card is the one place they show) while still counting them
  as "waiting for you".
- **ChatView**: both loops compute `toolRuns` once per render and ask `stepPart` per step: "own"
  draws today's cards, "start" draws a `ToolGroup` with the run's `ToolCallView`s (built the same
  way as today, with B9.1's waiting rule), "inRun" draws nothing for that step's calls. A single
  call is drawn as today.
- **Lighter card** (B7.2): `rounded-xl border border-border/70 bg-surface text-sm`, no
  `shadow-soft`; the icon becomes `<Icon size={15} className="shrink-0 text-fg-muted" aria-hidden />`
  with no tile; the under-name inset becomes the new left edge of the name (chevron 14 + gap +
  icon 15 + gap + padding), measured in the test by class, not pixels; the header's corners follow.
- **Coloured status word** (B7.3): `STATUS_TONE: Record<string, string>` next to `STATUS_TEXT`:
  `ok` `text-success`, `waiting` `text-warning`, `running`, `denied`, `cancelled`, `refused`,
  `stopped` `text-fg-muted`, and the default (error) `text-danger`, matching `StatusIcon`. A
  `--success-text` token is added to `src/styles.css` only if the contrast test fails.
- **Preview mock**: `?agent=many` in `e2e/preview/mock/chats.ts` runs three tools in a row (read,
  search, command). Two stops, read next to today's `hold` (`chats.ts:346`, which is true only for
  `hold=1`): `hold=1` keeps the last tool running (as `?agent=run&hold=1` does, `chats.ts:489`),
  and `hold=tools` lets all three finish, then waits before the reply's first word (no text, no
  running tool, no approval, so the dots show; B6.1's `b6-wait` uses it). The header comment at
  `chats.ts:20-29` names both.

UI sketch:
```
▸ 🔧 Used 5 tools · 1 failed
▾ 🔧 Using 3 tools…
    ▸ 📄 Read a file   src/lib/layout.ts            ✓ Done
    ▸ 🔎 Search files  "useWide"                    ✓ Done
    ▸ ⌨ Run a command  npm test                     ⟳ Running
```

### Screens at 720x480
The row is one line: the words truncate before the counts, and the counts never wrap under the
chevron. `b7-running-720-dark.png` shows one row where main's `?agent=run&hold=1` shot of the
same chat shows a card per call.

### App rules
Only the drawing changes; the same calls, results and approvals are read.

### Decisions
None.

### Words (block `[0.5.0 B7]`)
```ts
export const TOOL_GROUP = {
  used: (n: number) => `Used ${n} tools`,
  using: (n: number) => `Using ${n} tools…`,
  failed: (n: number) => `${n} failed`,
  waiting: (n: number) => `${n} waiting for you`,
  /** The row's accessible name: "Used 5 tools, 1 failed, 1 waiting for you". */
  name: (head: string, parts: string[]) => [head, ...parts].join(", "),
} as const;
```

### Tests (first)
- `src/lib/toolGroups.test.ts` (new): `it("groups two or more calls with no text between them, across steps")`;
  `it("ends a run at reply text, at thinking and at a user message")`; `it("leaves a single call alone")`;
  `it("adds live calls to the run that reaches the end")`.
- `src/components/ToolGroup.test.tsx` (new): `it("says Using 3 tools… while one runs and is open")`;
  `it("folds when the turn ends and says Used 3 tools · 1 failed")`;
  `it("keeps the person's open or closed choice when the turn ends")`;
  `it("is a button with aria-expanded named with its counts")`.
- `src/components/ChatView.turns.test.tsx`: `it("B7: a reply with five tool calls in a row shows one group row")`;
  `it("B7: inside a group, a call waiting for an answer shows only its approval card (B9.1)")`.
- `src/components/ToolCallCard.test.tsx`: `it("B7: the card has a hairline border and no shadow, and its icon has no tile")`;
  `it("B7: the status word has its icon's colour")`.
- `src/styles.test.ts`: `it("B7: sets success, warning and danger status words on the card's surface at 4.5:1 or more")`.

Preview: `b7-group` (the "Vulkan or ROCm on a 7600?" chat, finished, with `?agent=many`) and
`b7-running` (`?agent=many&hold=1`), at the three sizes (files `b7-group-1200-light.png` and so
on). The "before" for both is main's same chat with `?agent=run` and `?agent=run&hold=1` (main
has no `?agent=many`).

### What this Mac cannot check
Nothing beyond the usual: a real agent run on the Windows PC is a hand check.

### Owner-only
None.

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1003 | B7.2 | Lighter card (border, no shadow, bare icon, inset) | T2 | S | 1.5 | none |
| 1004 | B7.3 | Status word in its icon's colour, contrast test | T1 | S | 1.0 | B7.2 (same file), E1.3, E1.2 (`styles.css`, `styles.test.ts`) |
| 1005 | B7.1 | `toolGroups.ts`, `ToolGroup.tsx`, both ChatView loops, `?agent=many` with `hold=1` and `hold=tools` | T3 | M | 3.0 | B9.1 (same ChatView; keeps its hiding) |

Chains: B7.1 = 3.0 h; B7.2 then B7.3 = 2.5 h, side by side. Item time 3.0 x 1.2 = **3.6 h**. Not
skipped.

---

## 4. B9: The approval card shows the action once

### What the person gets
While the app asks before an action, only the question shows it; the tool card waits out of
sight and comes back with its real status once the person answers. The question has an amber left
edge, so it is easy to find in a long reply. The answers do not change.

### Today
- A running call with an open approval is drawn as `status: "waiting"`: stored calls at
  `src/components/ChatView.tsx:809`, live calls at `:836-838`. So the action shows twice.
- The approval card is `role="alertdialog"` with `enter rounded-2xl border border-border bg-surface
  p-4 text-sm shadow-soft` (`src/components/ApprovalCard.tsx:111`); its answers are alike on purpose
  (`ANSWER`, `:41-42`) and Enter never approves (`:112-115`).
- The screen-reader line `data-approval-status` (`ChatView.tsx:921-923`) is separate and stays.

### How it works
- **B9.1**: in both places, when the call is running and an approval is open for it, draw nothing
  (`null`) instead of a "waiting" card. When it is answered the call's status moves on (ok,
  denied ...) and the card comes back. B7.1's group keeps the same rule and still counts the call.
- **B9.2**: `ApprovalCard.tsx:111` gains `border-l-4 border-l-warning`. Nothing else changes: not
  the order of the answers, not their look, not the focus rule.
- **Not built (OD-9)**: making "Allow once" the main button with the "for this chat" answers in an
  "Always allow…" menu. The safe default keeps every answer alike, as `docs/SPEC.md:95` lists them.

### Screens at 720x480
`border-l-4` replaces the 1 px left border, so the content box is 3 px narrower and the padding is
unchanged; check in the 720 px shot that the answers still wrap as today.

### App rules
No approval behaviour changes; the card is still the only way to approve.

### Decisions
- **OD-9**: safe default (a), all answers stay alike; nothing is built for the variant.

### Words
None.

### Tests (first)
- `src/components/ChatView.test.tsx`: `it("B9: a call waiting for an answer shows only its approval card, not its tool card")`;
  `it("B9: once answered, the tool card shows again with its status")`.
- `src/components/ApprovalCard.test.tsx`: `it("B9: the card has a warning left edge and its answers are unchanged")`
  (asserts `border-l-warning` and the same answer names in the same order).

Preview: `b9-approval` (`?agent=ask`), at the three sizes (`b9-approval-1200-light.png` and so
on); the "before" is main's same chat with `?agent=ask`.

### What this Mac cannot check
Nothing.

### Owner-only
OD-9 can be answered any time; the default needs nothing.

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1001 | B9.1 | Hide the waiting call's tool card while its approval card is open | T1 | S | 1.0 | B2.1, B3.4, B12, B21.1, A3.2, A5, A7.2, C2.2 (the 0.5.0 ChatView edits) |
| 1002 | B9.2 | Amber left edge on the approval card | T1 | S | 1.0 | none |

Side by side. Item time 1.0 x 1.2 = **1.2 h**. Not skipped.

**Merge order on `ApprovalCard.tsx`.** Other areas edit the card too: confinement's E3.9,
automation's C14.3b, ask-my-folder's C1.7b, make-and-voice's C6.4b, languages-ci's C22.2b8 (moves
its literal words to `words.ts`), and tasks-all's A2.3 (built only on OD-3 yes, so B9.2 cannot
wait for it). B9.2 is one class on the card's root (`ApprovalCard.tsx:111`): whichever of these
lands after it keeps `border-l-4 border-l-warning` on the root and the B9 test green; B9.2
landing after them adds the class to whatever root they leave. The integrator orders them; no
`depends_on` across areas.

---

## 5. B10: One welcome page

### What the person gets
Whether no chat is open or an empty chat is, the page looks the same: a short greeting, the
message box right under it in the middle of the page, and the four starters as small chips under
the box. "Understand a project" and "Run and fix" say "Needs a folder"; choosing one in a chat
without a folder starts a chat if needed, opens the folder picker for that chat only, and fills
the box once a folder is approved (cancelling fills nothing). The model card shows only while no
model is ready or loading. When the page is taller than the window, a quiet "More below" with a
chevron sits at the bottom edge until the person scrolls.

### Today
- No chat open: `Welcome` (`src/components/Welcome.tsx:173-205`), with the heading, a model card
  (`ModelCard`, `:90-165`), four cards (`IDEAS`, `:25-46`) and two promise lines (`:195-204`).
  An empty chat: `EmptyChat` (`:208-221`), "Send a message to start." and the same cards.
- ChatView picks one: `{!detail && <Welcome />}` and `{detail && messages.length === 0 && !live &&
  <EmptyChat />}` (`src/components/ChatView.tsx:755-756`); the Composer is drawn at `:981`.
- A starter fills the box without sending: `compose(text)` dispatches `app:compose`
  (`Welcome.tsx:59-61`); the box listens at `src/components/Composer.tsx:411`.
- Welcome's sentences are literals in `Welcome.tsx` (`:185-189`, `:198-204`, `:213-214`), not in
  `words.ts`.
- **"Has a folder" is not `detail.chat.workingFolder`.** A null working folder means "the first
  approved folder" (`src-tauri/src/permissions.rs:231-233`), so a chat with an approved folder can
  have `workingFolder === null`. The chat's folders come from `ipc.listApprovedFolders(chatId)`,
  read through `useChatFolders` (`src/components/FolderChip.tsx:131-141`).
- `ipc.approveFolder(chatId)` (`src/lib/ipc.ts:337`) opens the picker and approves the folder for
  that chat; with `null` it approves for every chat (`permissions.rs:170-228`). `newChat` is
  `src/store/app.ts:572`.
- B12 (0.5.0) replaces `max-w-4xl` with `CHAT_COLUMN` in ChatView, Composer and Welcome; B4.1 makes
  the box a size container (`@container/box`).

### How it works
- **Composer** gets `below?: ReactNode`, drawn inside the box's container under the hint line
  (after B4.2's first-use tip and B4.3's one-line hint, which sit in the same place).
- **`src/components/EmptyState.tsx` (new)** replaces `Welcome` and `EmptyChat`: the brand mark and
  `EMPTY.greeting`, the model card (moved here from Welcome.tsx unchanged, shown only when
  `runtime?.state` is neither `"ready"` nor `"starting"`), and the two promise lines (moved into
  `words.ts` as `EMPTY.promiseAsks` and `EMPTY.promiseOffline`, same sentences).
  `src/components/Starters.tsx` (new) holds `IDEAS` and draws them as chips (`COMPOSER_CHIP`-sized
  buttons with the icon and the title; the full text as the tooltip).
- **ChatView**: `empty = !detail || (messages.length === 0 && !live)`. When empty it draws
  `EmptyState` in the scroller and passes `below={<Starters />}` to the Composer, and the main
  column becomes `flex min-h-full flex-col justify-center`, so the greeting and the box sit
  together in the middle. `Welcome.tsx` keeps `Welcome` and `EmptyChat` as thin wrappers around
  `EmptyState` for this release so no import breaks, and its test file's still-valid cases move to
  `EmptyState.test.tsx`. If B14.4 (projects-prompts) has added its two links to `EmptyChat`, they
  move into `EmptyState` unchanged.
- **"Needs a folder"** (B10.2): `IDEAS` gains `needsFolder: boolean` (true for the first two). A
  tag "Needs a folder" shows on those chips. The click:
  ```ts
  async function start(idea: Idea) {
    if (!idea.needsFolder) return compose(idea.text);
    let s = useApp.getState();
    if (s.activeChatId === null) { await s.newChat(); s = useApp.getState(); }
    const id = s.activeChatId;
    if (id === null) return;
    const folders = await ipc.listApprovedFolders(id);
    if (folders.length > 0 || s.detail?.chat.workingFolder) return compose(idea.text);
    const folder = await ipc.approveFolder(id); // the chat's id: never null, which means every chat
    if (!folder) return;                        // cancelled: nothing in the box
    await useChatFolders.getState().load(id);
    await s.openChat(id);
    compose(idea.text);
  }
  ```
  Errors go to `showError(toErrorInfo(e))` as FolderChip does. The picker, its title, the
  broad-folder question and the refusal of the app's own folders are the existing ones; nothing
  new is granted.
- **More below** (B10.3): a sentinel at the end of the scroller watched by an
  `IntersectionObserver`; while it is out of view, a `pointer-events-none` gradient at the bottom
  edge with a chevron and `EMPTY.moreBelow`, `aria-hidden` (scrolling is not an action). It goes
  as soon as the end is seen. jsdom has no IntersectionObserver: the test stubs it.

UI sketch, 720x480:
```
          ✦ What should harnessUI work on?
┌──────────────────────────────────────────────┐
│ Ask anything…                                │
│ [📎] [🎙] [◉]                        [ Send ]│
└──────────────────────────────────────────────┘
 Enter to send · Shift+Enter for a new line · Ask first
 [Understand a project · Needs a folder] [Run and fix · Needs a folder]
 [Research on the web] [Summarise a document]
                ⌄ More below
```

### Screens at 720x480
The chips wrap to two rows under the box; with the model card shown, "More below" appears.

### App rules
The folder picker is the existing one and approves for one chat only; nothing new is read or sent.

### Decisions
None.

### Words (block `[0.5.0 B10]`)
```ts
export const EMPTY = {
  greeting: "What should harnessUI work on?",
  lead: "Start a new chat or pick one from the list. The model runs on this computer.",
  needsFolder: "Needs a folder",
  moreBelow: "More below",
  promiseAsks: "It asks before it changes anything, unless you choose Allow all or Full access.",
  promiseOffline: "Works offline, no account",
} as const;
```
The greeting keeps the app's name in its brand colour (drawn from `APP_NAME`, as today). The
starters' titles and texts move into `words.ts` unchanged as `STARTERS`.

### Tests (first)
- `src/components/EmptyState.test.tsx` (new): `it("B10: no chat and an empty chat show the same greeting, the box and the starters under it")`;
  `it("B10: the folder starters say Needs a folder")`;
  `it("B10: a folder starter with no folder starts a chat, opens the picker for that chat, then fills the box")` (asserts `approveFolder` got the new chat's id, not `null`);
  `it("B10: cancelling the picker leaves the box empty")`;
  `it("B10: a folder starter in a chat with an approved folder fills the box at once, even with no working folder set")`;
  `it("B10: the model card is hidden once a model is ready or loading")`;
  `it("B10: shows More below until the end of the page is in view")`.
- `src/components/Composer.test.tsx`: `it("B10: draws what is passed as below under the hint")`.
- `src/components/ChatView.test.tsx`: `it("B10: the empty state centres the box and passes the starters under it")`.

Preview: `b10-welcome` (no chat), `b10-empty` (the "Sourdough schedule" chat, empty) and
`b10-welcome-nomodel` (`?empty=1`), at the three sizes; `b10-welcome-720-dark.png` shows every chip
or "More below". The "before" is main's no-chat page and empty chat with the same queries.

### What this Mac cannot check
The native folder picker's look on Windows.

### Owner-only
None.

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1011 | B10.1 | `EmptyState`, `Starters`, Composer's `below` slot, ChatView switch | T2 | M | 2.5 | B4.1, B4.2, B4.3, B12, B6.1 (same ChatView and Composer) |
| 1012 | B10.2 | "Needs a folder" and the picker for that chat | T2 | S | 1.5 | B10.1 |
| 1013 | B10.3 | Model card only when no model is ready or loading; "More below" | T1 | S | 1.0 | B10.2 (same file) |

Chain: 2.5 + 1.5 + 1.0 = 5.0 h; item time 5.0 x 1.2 = **6.0 h**. Not skipped.

---

## 6. B11: The model menu

### What the person gets
The model menu has up to three groups with their own icons: "On this computer" (local files), "On
your network" (servers on this computer or the home network) and "Online models (need the
internet)". Each local model has a small second line, "Q4_K_M · 5.2 GB · Fits", with a coloured
dot once the fit is known. The menu keeps one width (360 px, never wider than the window less 16
px), and long names are cut in the middle with the whole name as the tooltip.

### Today
- Local models sit under "On this computer" (`src/components/ModelPicker.tsx:162`), endpoint
  models under "Endpoints" (`:224`) with a Globe icon (`:232`).
- The menu is `min-w-64` with no cap (`:153`), so one long name widens it.
- A folder hint shows on the **same** line after the name, `· hint` capped at half the width
  (`:186-191`); the kit's "stays on the second line" describes the new layout, not today's.
- `ModelOption`/`ModelOptionEntry` carry no size, quantisation or place
  (`src-tauri/src/model_options.rs:111-146`); `store::ModelRecord` has `size_bytes` and
  `gguf_summary` (`crates/store/src/models.rs:76-80`). `apply_catalog_names` (`model_options.rs:152`)
  matches entries to rows with `row_for` (`:446`); tests start at `:578`, next to
  `the_wire_key_is_friendly_name` (`:663`).
- `list_model_options` is `src-tauri/src/models_cmd.rs:537-574`; its comment (`:528-535`) still
  says "Endpoints" and that it makes no network request. Endpoint models are read from each
  provider's cached list (`:561-571`), so a place per provider is enough.
- `agent::endpoint_place` (`crates/agent/src/cloud.rs:99`) gives `EndpointPlace::{ThisComputer,
  LocalNetwork, Internet}` (`:37-46`); `providers::marks_for` uses it for the Cloud mark. Only
  `localhost` and IP addresses count as near (`domain_place`, `cloud.rs:113-123`): any other
  name, `.local` and one-word names included, is `Internet`, because a name server decides where
  it leads. So an endpoint added as `http://mac-mini.local:11434` is listed under "Online models
  (need the internet)", the same answer the Cloud mark gives it.
- The fit comes from `ipc.modelLoadInfo(path)` (`src/lib/ipc.ts:218`), whose answer has `fit` and
  `tooLarge` (`src/lib/types.ts:1071-1090`); Models → Installed reads it the same way
  (`src/components/models/Installed.tsx:86-101`, verdict at `:283`).
- `src/components/FitBadge.tsx` exports `FitDot` (no `FitBadge`), with its colours in `COLORS`
  (`:4-8`); `FIT_WORDS` is `src/lib/words.ts:103-107`.
- The preview's list is `MODEL_OPTIONS` in `e2e/preview/mock/data.ts:1127` (served by
  `mock/ipc.ts:1216-1218`).
- `docs/SPEC.md` never names "Endpoints" for the picker, and `README.md:15` names the Settings page
  "Settings → Endpoints", which does not change, so the kit's SPEC and README edits are not needed.
- B3.2 (0.5.0) puts the middle cut (`useCutNames`, `CutName`, `src/components/studio/CutName.tsx`)
  into the header chip in ModelPicker.

### How it works
- **Groups (B11.1)**: `remote` splits by `o.place`: `thisComputer` and `localNetwork` under "On
  your network" (Network icon), `internet` under "Online models (need the internet)" (Cloud icon).
  An entry with no `place` (before B11.2, or an older answer) goes under the online group, the
  safe side. The local label moves to `MODEL_MENU.local`. CONNECT's CN1.12 (if the owner says
  yes to OD-11a) adds `MODEL_MENU.myComputers` as the second group; nothing here blocks it.
- **Facts (B11.2), Rust** in `model_options.rs`: `ModelOptionEntry` gains
  ```rust
  #[serde(rename = "sizeBytes", skip_serializing_if = "Option::is_none")]
  pub size_bytes: Option<u64>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub quant: Option<String>,
  /// For an endpoint's model: "thisComputer", "localNetwork" or "internet".
  #[serde(skip_serializing_if = "Option::is_none")]
  pub place: Option<&'static str>,
  ```
  `plain()` sets all three to `None`, and so does the struct literal in the local list
  (`model_options.rs:346`), which does not go through `plain()`. `pub fn apply_model_facts(entries: &mut [ModelOptionEntry],
  rows: &[store::ModelRecord])` matches like `apply_catalog_names` and fills `size_bytes` and
  `quant` (from `gguf_summary["quantization"]` when it is a string, through `visible`).
  `pub fn place_word(base_url: &str) -> &'static str` maps `agent::endpoint_place`. In
  `list_model_options`, call `apply_model_facts` after `apply_catalog_names`, and set
  `place = Some(place_word(&p.base_url))` on each provider's entries. The command's comment says
  the three group names. Still no network request: everything is from the store and the cached
  lists.
- **Facts, TypeScript**: `ModelOption` (`src/lib/types.ts`) gains `sizeBytes?: number; quant?:
  string; place?: "thisComputer" | "localNetwork" | "internet"`. The second line is
  `MODEL_MENU.facts([quant, formatBytes(sizeBytes), FIT_WORDS[verdict]])` with unknown parts left
  out; the folder hint joins this line after the facts. `FitBadge.tsx` exports `FIT_COLORS` (today's
  `COLORS`) and a new `FitPip({ verdict })`: a 6 px dot with an sr-only `FIT_WORDS[verdict]`.
- **Fits**: on `onOpenChange(true)` ModelPicker reads `ipc.modelLoadInfo` for every local entry that
  is not `cantOpen`, all at once (`Promise.all`, each failure ignored), into `fits: Record<path,
  Verdict | null>` (`tooLarge` counts as red). A module-level cache keeps each answer with its time
  for 60 seconds, so reopening the menu within a minute reads nothing. No dot shows until known.
- **Width (B11.3)**: the content gets `w-[22.5rem] max-w-[calc(100vw-1rem)]` in place of `min-w-64`;
  names go through `useCutNames(contentRef, "picker", names, 34)` and `<CutName>`, the full name as
  the `title`.
- **Preview**: `MODEL_OPTIONS` gains `sizeBytes`, `quant` and `place` (one network endpoint, one
  internet endpoint, one long file name).

UI sketch:
```
On this computer
 🖴 Qwen3-8B                                         ⚙
    Q4_K_M · 5.2 GB · ● Fits
 🖴 Qwen3-Coder-Next-32B…Q5_K_M.gguf                 ⚙
    Q5_K_M · 22.1 GB · ● Too large
On your network
 ⌂ llama3.1:8b
Online models (need the internet)
 ☁ claude-sonnet
───────────────
 Open a GGUF file…
 Find and manage models…
```

### Screens at 720x480
360 px fits; the menu stops at the window's edge and scrolls (as today, `:151-153`).

### App rules
Reading the list stays offline (store and cached lists only). The place word is computed from the
endpoint address the person entered; nothing is resolved over the network. That is also why a
name like `mac-mini.local` counts as online: the safe side, the same rule as the Cloud mark, and
no code change.

### CHANGELOG (0.5.0, Known limits, written by B11.2)
"The model menu lists an endpoint added by a name (for example mac-mini.local) under Online
models, even when it is on your network; add it by its IP address to see it under On your
network."

### Decisions
None.

### Words (block `[0.5.0 B11]`)
```ts
export const MODEL_MENU = {
  local: "On this computer",
  network: "On your network",
  online: "Online models (need the internet)",
  facts: (parts: string[]) => parts.join(" · "),
} as const;
```
The fit words reuse `FIT_WORDS`.

### Tests (first)
- Rust, `src-tauri/src/model_options.rs` tests: `size_and_quantisation_come_from_the_installed_row`;
  `a_row_without_quantisation_leaves_it_out`; `the_wire_keys_are_size_bytes_quant_and_place`;
  `place_word_says_where_an_endpoint_is` (`http://127.0.0.1:8080` thisComputer,
  `http://192.168.1.20:11434` localNetwork, `https://api.anthropic.com` internet).
- `src/components/ModelPicker.list.test.tsx`: `it("B11: groups endpoints under On your network and Online models (need the internet), with their icons")`;
  `it("B11: an endpoint with no place is listed as online")`.
- Rust, `place_word_says_where_an_endpoint_is` also pins `http://mac-mini.local:11434` as
  `internet` (the name rule above).
- `src/components/ModelPicker.test.tsx`: `it("B11: a local row's second line says Q4_K_M · 5.2 GB and the fit once read")`;
  `it("B11: fits are read once when the menu opens and kept for 60 seconds")`;
  `it("B11: no fit is read for a file this version can't open")`;
  `it("B11: the menu is 22.5rem wide and a long name is cut in its middle with the full name as its title")`.

Preview: `x2-chat-model-menu-for-comparison` and `b11-menu`, at the three sizes.

### What this Mac cannot check
An endpoint on another computer on the WiFi. Owner's hand check: add the same server once by its
IP address (listed under "On your network") and once by its name, such as `mac-mini.local`
(listed under "Online models (need the internet)", as the Known limit says).

### Owner-only
None.

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1008 | B11.1 | Group names and icons, `MODEL_MENU` | T1 | S | 1.0 | B3.2 |
| 1009 | B11.2 | Size, quantisation, place from Rust; second line, `FitPip`, fits read on open | T2 | M | 2.5 | B11.1, B13.1, B6.2, B6.1 (all may edit `e2e/preview/mock/data.ts`) |
| 1010 | B11.3 | Fixed width and middle-cut names | T2 | S | 1.5 | B11.2 |
| 1014 | B11.4 | Docs for every built item here: `e2e/preview/README.md` screens, `docs/MILESTONES.md` hand checks | T1 | S | 1.0 | every built task above; tasks-all's B1.2, C2.3, E8.3, E10.5 (they write `docs/MILESTONES.md` too) |

Chain: 1.0 + 2.5 + 1.5 + 1.0 = 6.0 h; item time 6.0 x 1.2 = **7.2 h**. Not skipped. (B11.4 is
placed in B11, the item that finishes last, because it lists everyone's screens.)

---

## 7. B1.4: Studio and Voice recent items in the side list

**This design is for the owner to approve.** The kit asks for the owner's yes before any B1.4
code. B1.4.1 and B1.4.2 are planned in full and are not started until the owner says yes here.

### What the person gets
In Chat, the side list is the chats, as today. In Studio, it lists the newest pictures and videos
(their prompts); in Voice, the newest clips (their first lines). A click goes to that item. The
search box searches the section's list.

### Today
- The side list is one `<aside>` that always shows chats (`src/components/Sidebar.tsx:208-211`,
  `w-64`), with the section tabs (`:241-290`), New chat (`:291-305`) and the chat search
  (`:306-317`, `app:focus-search` at `:201-205`). It already knows the section
  (`useStudio((s) => s.view)`, `:163-167`).
- Studio already keeps its newest runs whatever the gallery's filter: `recentRuns`
  (`src/store/studio.ts:207-210`, at most `RECENT_RUNS` = 50, `:416`), read when Studio opens and
  kept up by `applyProgress`. A run card is `[data-run-card=id]` (`RunCard.tsx:448`); StudioView
  scrolls to one with `showCard(id)` (`StudioView.tsx:71-75`); `openViewer(outputId)` opens a
  result (`studio.ts:173-176`).
- Voice keeps its clips newest first in `clips` (`src/store/voice.ts:75-76`), read when Voice first
  shows; a clip card is `[data-voice-clip=id]` (`src/components/voice/ClipCard.tsx:289`). A
  `VoiceClip` has `firstLine`, `voiceLabel`, `state` and `seconds`
  (`src/components/voice/types.ts:76-93`).
- B1.2 (0.5.0) folds the list below 800 px; B13.4 and C3.4a (projects-prompts) add pins and
  projects to the chat list; E2.5 (network-safety) touches it too.

### How it works
- **Sidebar** keeps its frame (brand row, tabs, New chat, search box) and swaps the list by
  section: `ChatList` (today's list, moved into its own component in the same file), `StudioRecent`
  (new `src/components/StudioRecent.tsx`) or `VoiceRecent` (new `src/components/VoiceRecent.tsx`).
  Each list has its own `<nav aria-label>`; the `<aside>` keeps `aria-label="Chats"` so nothing
  that finds it breaks.
- **Search**: the box's placeholder and sr-only label follow the section. In Chat it searches chats
  as today (the app store's `search`). In Studio and Voice it filters that list locally,
  case-insensitively, by prompt or first line; the text is kept per section in Sidebar state, so
  going back to Chat finds the chat search as it was. `app:focus-search` focuses the box in every
  section.
- **StudioRecent**: rows from `recentRuns`, newest first: the kind's icon (picture or video), the
  prompt's first line (or "Made with <model>" for an empty prompt), and a status word only when the
  run is not done (Working, Failed, Stopped). A click calls `showStudio(run.kind)`, then on the
  next frame scrolls to `[data-run-card=id]`; when that card is not in the stream (outside the
  pages read or the grid is on) and the run has an output, it opens `openViewer(outputs[0].id)`;
  otherwise only the tab changes. The current-page mark follows the viewer's run.
- **VoiceRecent**: rows from `clips` that are not forgotten, at most 50: the first line, the voice
  label and the length, and a status word when the clip is not done: Working, Stopped or Failed
  (`VoiceClip.state` is `"working" | "done" | "stopped" | "failed"`, `voice/types.ts:89`), as
  StudioRecent shows them. A click scrolls to
  `[data-voice-clip=id]` and moves the focus to its heading. It never starts playback (no sound by
  surprise).
- **Empty**: "Nothing made yet." / "No clips yet."; with a search, "Nothing matches.".
- **New chat** stays in every section, quiet in Studio and Voice as today.

### Screens at 720x480
The list is folded by B1.2; shown, rows are one line, truncated, with the status word kept.

### App rules
No new reads: both lists come from what the stores already hold. Nothing is sent.

### Decisions
None. The owner's yes on this design is the kit's own gate (not an OD).

### Words (block `[0.5.0 B1.4]`)
```ts
export const SIDE_LIST = {
  studioList: "Recent pictures and videos",
  voiceList: "Recent clips",
  studioSearch: "Search recent pictures and videos",
  voiceSearch: "Search recent clips",
  studioEmpty: "Nothing made yet.",
  voiceEmpty: "No clips yet.",
  noMatch: "Nothing matches.",
  madeWith: (model: string) => `Made with ${model}`,
  working: "Working",
  failed: "Failed",
  stopped: "Stopped",
} as const;
```

### Tests (first)
- `src/components/Sidebar.test.tsx`: `it("B1.4: in Studio the list shows the newest runs, in Voice the newest clips, in Chat the chats")`;
  `it("B1.4: the search box filters the section's own list and keeps the chat search")`.
- `src/components/StudioRecent.test.tsx` (new): `it("B1.4: a click shows the run's tab and scrolls to its card")`;
  `it("B1.4: a run outside the stream opens its first result in the viewer")`;
  `it("B1.4: says Nothing made yet. with no runs")`.
- `src/components/VoiceRecent.test.tsx` (new): `it("B1.4: a click scrolls to the clip and focuses its heading without playing it")`;
  `it("B1.4: shows Working, Stopped and Failed only for clips that are not done")`.

Preview: `b1r-studio` and `b1r-voice` (the list shown) at the three sizes. Classify them in
`NOT_STUDIO` the way the existing Studio and Voice screens are (Studio screens are not in it).

### What this Mac cannot check
Nothing beyond the usual.

### Owner-only
The owner's yes on this section (the kit's rule), in the release PR or by message.

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1015 | B1.4.1 | Sidebar by section, `ChatList`, `StudioRecent`, section search | T3 | M | 3.0 | B1.2, A6, E1.2, E2.1, B20.3 |
| 1016 | B1.4.2 | `VoiceRecent` (one list modelled on `StudioRecent`, and its Sidebar branch) | T2 | S | 1.5 | B1.4.1 (same Sidebar) |

Chain: 3.0 + 1.5 = 4.5 h; item time 4.5 x 1.2 = **5.4 h**. Not skipped by the time rule; not
started until the owner's yes (gate "ask before starting").

---

## 8. B4.4: The model chip and Thinking in the message box

**This design is for the owner to approve.** The kit asks for the owner's yes before any B4.4
code, because it changes the header B1 and B2 build. B4.4.1 and B4.4.2 are planned in full and
are not started until the owner says yes here.

### What the person gets
The model's name and the Thinking switch sit where the message is written, at the bottom-left of
the box beside Attach, Dictate and Talk, as Studio's composer does. The header gets shorter: the
model's status, the Cloud mark, the approval chip, Whole computer (in Full access) and More.

### Today
- The header's model line holds ModelPicker, CloudMark and RuntimeIndicator
  (`src/components/ChatView.tsx:646-652`); Thinking is a header toggle (`:676-698`), offered by
  `thinkingSwitch` (`:522`), its words literals in ChatView, not in `words.ts`. After B1.1 and B2.1,
  Thinking sits in More (compact) or on the right (wide).
- Studio's "PromptDock" no longer exists: Studio's composer (0.2.0) has a toolbar with its model
  chip (`src/components/studio/Composer.tsx:29-37`, `:351-356`, `ModelChip`). That is the pattern.
- **While Talk is on, the Talk panel takes the box's place** (`src/components/Composer.tsx:274-276`).
  Anything moved into the box is hidden during Talk, so the Cloud mark must not move there.

### How it works
- **Composer** gets a `chips?: ReactNode` slot drawn at the start of its bottom row (before Attach,
  Dictate, Talk, and B14.2's "+" if that landed), inside B4.1's container, with Studio's toolbar
  rules (arrow keys move along it; `role="toolbar"`, named "Model and thinking").
- **ChatView** passes `<ModelPicker place="box" />` and, when `thinkingSwitch`, a `ThinkingChip`
  (the toggle moved out of the header into `src/components/ThinkingChip.tsx`, same behaviour and
  titles, words moved to `words.ts`). Below 44rem of box width the model chip shows its middle-cut
  name and Thinking shows only its icon with its words as the name.
- **The header** drops ModelPicker and Thinking in both layouts and More drops its Thinking item.
  It keeps the status chip (compact) or the model status line (wide), and **keeps the Cloud mark**
  (rule 8, and Talk). The status popover names the model, so the name is never out of reach.
- **During Talk**, the box is hidden, and so are the chips; the header still shows the status, the
  Cloud mark and the approval chip. Talk's own panel already names what it needs.
- **ModelPicker** gains `place?: "header" | "box"` for its trigger's look only; the menu is the same
  (B11's groups and width).
- `e2e/scripted_agent.py` `p_header_layout` (Linux) stops looking for the model chip in the header
  and checks it in the box; the compact 50 px and wide 80 px limits stay.
- **Tests that find Thinking in the header today** and move with it:
  `src/components/ChatView.cloud.test.tsx:79`, `:83`, `:95-98` (its `textContent` is "Thinking
  low"), `:109`, and `src/components/ChatView.unloaded.test.tsx:314`, besides
  `ChatView.test.tsx`. They keep their assertions (the same names, titles, `aria-pressed` and
  words, the words as the chip's text or its accessible name below 44rem), now found in the box's
  toolbar; none is skipped or loosened.
- **Two reviewable changes.** B4.4.1 (the box half) adds the parts without moving anything:
  Composer's `chips` slot and toolbar, `ThinkingChip` with its words and tests, and ModelPicker's
  `place` prop. Nothing on screen changes until B4.4.2 (the header half) wires them: ChatView
  passes the chips to the box and drops ModelPicker and Thinking from the header and More, the
  header tests above move, `p_header_layout` changes, and the previews are shot. So the release
  branch never shows the chip in two places.

UI sketch, 1200 px:
```
┌───────────────────────────────────────────────────────────────────────┐
│ Ask anything…                                                         │
│ [Qwen3-8B ▾] [💡 Thinking off] [📎 Attach] [🎙 Dictate] [◉ Talk] [Send]│
└───────────────────────────────────────────────────────────────────────┘
```

### Screens at 720x480
The box's bottom row holds the model chip (cut), the Thinking icon and the three icons; the header
is one row with more room for the approval words.

### App rules
No change in what is sent or where; the Cloud mark stays in the header.

### Decisions
None. The owner's yes on this design is the kit's own gate (not an OD).

### Words (block `[0.5.0 B4.4]`)
```ts
export const BOX_CHIPS = {
  toolbar: "Model and thinking",
  thinkingOn: "Thinking on",
  thinkingOff: "Thinking off",
  thinkingLow: "Thinking low",
  thinkingOnTitle: "Thinking is on: slower, often better answers",
  thinkingOffTitle: "Thinking is off: faster answers",
  thinkingLowTitle: "Thinking is low: this model always thinks a little; faster answers",
} as const;
```

### Tests (first)
- B4.4.1: `src/components/Composer.test.tsx`: `it("B4.4: draws the chips slot at the start of the bottom row, as a toolbar")`;
  `src/components/ThinkingChip.test.tsx` (new): `it("B4.4: toggles thinking for the chat with the same titles as before")`;
  `src/components/ModelPicker.test.tsx`: `it("B4.4: the box trigger opens the same menu as the header one")`.
- B4.4.2: `src/components/ChatView.header.test.tsx`: `it("B4.4: the header has no model chip or Thinking, and keeps the status, the Cloud mark and the approval chip")`;
  `src/components/ChatView.test.tsx`: `it("B4.4: during Talk the Cloud mark stays in sight")`;
  the moved cases in `ChatView.cloud.test.tsx` and `ChatView.unloaded.test.tsx`;
  `p_header_layout` (Linux), updated.

Preview: `b44-box`, `b44-box-thinking` (a thinking model) and `b44-header` (Full access with an
endpoint), at the three sizes.

### What this Mac cannot check
`p_header_layout` runs on Linux only.

### Owner-only
The owner's yes on this section (the kit's rule).

### Tasks

| Order | Id | What | Tier | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| 1017 | B4.4.1 | The box half: Composer's `chips` slot and toolbar, `ThinkingChip`, ModelPicker `place` (not wired yet) | T3 | M | 3.0 | B10.1 (Composer), B11.3 (ModelPicker), B4.1, B4.2, B4.3 |
| 1018 | B4.4.2 | The header half: ChatView wires the chips into the box, header and More drop the model chip and Thinking, moved header tests, `p_header_layout`, previews | T3 | M | 3.0 | B4.4.1, B10.1 (ChatView), B1.1, B2.1 |

Chain: 3.0 + 3.0 = 6.0 h; item time 6.0 x 1.2 = **7.2 h**. Not skipped by the time rule; not started until the owner's yes.

---

## 9. The whole plan

### Build order and the chains between my tasks
- ChatView: B9.1 → B7.1 → B6.1 → B10.1 → (B4.4.2, waiting). Composer: (B4.1, B4.2, B4.3, B12) →
  B6.1 → B10.1 → (B4.4.1 → B4.4.2, waiting).
- ToolCallCard: B7.2 → B7.3; `styles.css`/`styles.test.ts`: (E1.3, E1.2) → B7.3.
  ModelPicker: B11.1 → B11.2 → B11.3 → (B4.4.1).
- `e2e/preview/mock/data.ts`: B13.1 → B6.2 → B6.1 → B11.2. `e2e/preview/mock/chats.ts`: B7.1 →
  B6.1 (B6.1 only reads B7.1's stops unless one needs a fix).
- ModelGate: (B3.1, B3.2) → B6.2.
- EmptyState: B10.1 → B10.2 → B10.3. Sidebar: B1.4.1 → B1.4.2 (waiting).
- Docs: B11.4 after every built task, and after tasks-all's B1.2, C2.3, E8.3 and E10.5 (`docs/MILESTONES.md`).

### Time per item (the owner's 24-hour rule)

| Item | Longest chain inside the item | Hours | x 1.2 | Skipped? |
|---|---|---|---|---|
| A8.4 | A8.4.1 | 2.5 | 3.0 | no |
| B6 | B6.2 → B6.1 | 4.0 | 4.8 | no |
| B7 | B7.1 (B7.2 → B7.3 beside it) | 3.0 | 3.6 | no |
| B9 | B9.1 or B9.2 | 1.0 | 1.2 | no |
| B10 | B10.1 → B10.2 → B10.3 | 5.0 | 6.0 | no |
| B11 | B11.1 → B11.2 → B11.3 → B11.4 | 6.0 | 7.2 | no |
| B1.4 | B1.4.1 → B1.4.2 | 4.5 | 5.4 | no (waits for the owner's yes) |
| B4.4 | B4.4.1 → B4.4.2 | 6.0 | 7.2 | no (waits for the owner's yes) |

### Other areas this plan touches (no chaining across areas; the integrator orders them)
- `ApprovalCard.tsx`: E3.9 (confinement), C14.3b (automation), C1.7b (ask-my-folder), C6.4b
  (make-and-voice), C22.2b8 (languages-ci) and A2.3 (tasks-all, only on OD-3 yes). B9.2 adds one
  class to the root; the merge order is in section 4.
- `ModelPicker.tsx`: D5.2b (engine, measured speed), C22.2b5 (languages-ci), B16.6b (screens), and
  CN1.12, CN1.13, CN1.18 (Connect, on OD-11a yes); CN1.12 depends on B11.1's `MODEL_MENU`.
- `Sidebar.tsx`: B13.4, C3.4a (projects-prompts), E2.5 (network-safety), C15.4 (automation),
  C22.2b8 (languages-ci), B16.6a and B20.5 (screens); B1.4 keeps their rows inside `ChatList`.
- `Welcome.tsx`: B14.4 (projects-prompts) adds two links, and C22.2b8 (languages-ci) moves its
  literal words to `words.ts`. B10.1 moves the same sentences into `EMPTY` and carries the links
  into `EmptyState`: whichever lands second takes the other's words as they are (one key per
  sentence, never two).
- `Composer.tsx`: B14.2, B14.3, C5.3b, C5.3c (projects-prompts), C22.2b7 (languages-ci) and B16.6b
  (screens); the `below` and `chips` slots sit beside the "+" menu.
- `ChatView.tsx`: D3.2b, D6.3 (engine), B14.2, C3.4d (projects-prompts), C1.7b (ask-my-folder),
  C10.3b, C18.1b (automation), C22.2b7, C22.3 (languages-ci), B16.5, B16.6a (screens). C22.2b7
  moves ChatView's literal words, including Thinking's titles, into `words.ts`; B4.4.1 moves the
  same titles into `BOX_CHIPS`: whichever lands second reuses the first one's keys.
- `ToolCallCard.tsx`: B8.1 (backup-undo) takes B7.2's lighter look; C22.2b7 and C22.3
  (languages-ci) edit its words.
- `e2e/preview/mock/chats.ts` and `mock/data.ts`: many areas add their own queries; B7.1's
  `?agent=many` and B6.2's `?load=progress` are new names that clash with none listed today.
- tasks-all's `A8.4-design` and `A8.4` still wait on F1.4 for any change of number or list based on
  the owner's notes; A8.4.1 is the part that needs no notes. The integrator adds `A8.4.1` to
  `A8.4-design`'s depends_on (section 1, "After A8.4.1").

### Where the kit is wrong about today's code (and the fix used here)
1. B6: a message written while a local model loads starts no turn (Composer.tsx:426-430,
   :588-592), so no dots show during a load; the loading line goes in the box's queued status line.
2. B6: `live.tools` drops each tool once its result is stored (app.ts:355-364); the tool count comes
   from this turn's stored results plus finished live tools (`toolsJustRun`).
3. B6: `?wait=line` (e2e/preview/mock/data.ts:1063) mocks a restart waiting for a reply, not a load;
   `b6-loading` gets a new `?load=progress` (not loaded; any load stops at 45% and stays).
4. B6, B7, B9, B10: line numbers moved: the dots are ChatView.tsx:860 and :883, the tool loops
   :795-811 and :831-841, the waiting views :809 and :836-838, Welcome/EmptyChat :755-756, Composer
   :981, `STILL_LOADING` :459.
5. B6: the queued sentence already exists as `COMPOSER_WORDS.queued` (words.ts:1951); B6 replaces it.
6. B7: `MessageDto` has `text`, not `content` (types.ts:46); "a step with text" is ChatView's own
   MessageItem test (ChatView.tsx:779-784), moved into `drawsMessage`.
7. B7: the under-name lines are indented past the icon tile (`pl-[4.875rem]`,
   ToolCallCard.tsx:278, :284); removing the tile changes that inset.
8. B7: `refused` and `stopped` are statuses too (ToolCallCard.tsx:66-70, :85-86); grey tone.
9. B7: `?agent=run` runs one tool (mock/chats.ts:29); groups need a new `?agent=many`.
10. B10: "has a folder" is not `chat.workingFolder` (null means the first approved folder,
    permissions.rs:231-233); the folder list from `listApprovedFolders` decides.
11. B10: Welcome's sentences are literals (Welcome.tsx:185-189, :198-204, :213-214); they move to
    `words.ts`.
12. B11: FitBadge.tsx exports `FitDot`, not `FitBadge`; its colours are `COLORS` at :4-8.
13. B11: the folder hint is on the same line today (ModelPicker.tsx:186-191).
14. B11: SPEC.md does not name "Endpoints" in the picker and README.md:15 means the Settings page;
    no edit there. The preview list is in mock/data.ts:1127, not mock/ipc.ts.
15. B4.4: Studio's PromptDock is gone; the pattern is Studio's composer toolbar
    (studio/Composer.tsx:351-356).
16. B4.4: Talk hides the box (Composer.tsx:274-276), so the Cloud mark stays in the header.
17. B1.4: no new store reads are needed: `recentRuns` (studio.ts:207-210) and `clips`
    (voice.ts:75-76) exist.
18. A8.4: `okay` is already on the list (talk.ts:181) and punctuation alone is already no words
    (talk.ts:214-218).
19. A8.4: a fan switching on mid-sentence cancels the utterance (the `vad.ts` header, `cancel`;
    vad.test.ts:541 for a fan alone), so the speech before it is lost; the try-out test pins that
    and the CHANGELOG says it.
20. A8.4: tasks-all's `A8.4-design` and `A8.4` cite `talk.ts:174-186`; after A8.4.1 the list is in
    `src/lib/talk/drops.ts`.
21. B6: the queued status line is the only visible "it sends by itself" after Send (the box is
    read-only with the text in it, Composer.tsx:634); it keeps its sentence, and the time left sits
    on its own line under the notices, outside the live region (Composer.tsx:578).
22. B6: ModelGate returns `null` while `switching` (ModelGate.tsx:23); the loading form keeps the
    card through that interval.
23. B11: a name such as `mac-mini.local` counts as the internet (cloud.rs:113-123); the menu lists
    such an endpoint as online.
24. B11: `ModelOptionEntry` is also built as a literal at model_options.rs:346, not only by
    `plain()`.

### Questions for the owner
1. **B1.4**: yes or no to section 7 (Studio and Voice recent items in the side list, the search box
   searching that section's list). Until then B1.4.1 and B1.4.2 are not started.
2. **B4.4**: yes or no to section 8 (the model chip and Thinking in the box, the Cloud mark staying in
   the header). Until then B4.4.1 and B4.4.2 are not started.
3. OD-8 and OD-9 need no answer for this plan: their safe defaults are built. (Adding the four
   candidate phrases to Talk's drop list is left to tasks-all's `A8.4-design`, after the
   try-out notes.)

### Honest limits
- A8.4.1 adds no phrase; the four candidates are known inventions of Whisper-style speech engines
  in general, not measured in the owner's rooms.
- Talk loses the words said just before a fan or another steady sound switches on (today's
  behaviour, pinned and written in the CHANGELOG).
- The model menu lists an endpoint added by a name (`mac-mini.local`) as online, even when it is on
  the home network (the safe side; B11.2's CHANGELOG says so).
- The time-left estimate is a rough guess from the load's pace so far and is hidden when it jumps.
- Nothing here was run: these are notes, and each builder checks the code again before coding.
