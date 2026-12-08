# harnessUI 0.4.1 - design: the speech model link, and Talk mode

Owner's words (2026-12-08): "please i wanna talk back and forth with in chat if i download a voice
model. fix in v0.4.1" and "the screenshot is a bug i found. basically i went and downloaded the
chatterbox turbo and another one but when i went back to chat it didnt work at all".
Approved plan: the message of 2026-12-08 (Talk button, voice screen with a moving circle, sends
when you stop talking, reads the reply aloud, listens again, interrupt by tapping or talking,
messages stay in the chat, approvals never by voice). This is roadmap item B2 step 2.

## 1. The bug

The chat line "To type with your voice, get the free speech model (1.0 GB) in Voice" offers *Get
the speech model*, which opens Voice -> Get models. That page starts with *Suggested* voice models
(Chatterbox Turbo, ...), which make the app speak; the speech model card ("Speak instead of
typing") comes after them. The owner downloaded two voice models and the mic still said the same.

Fix:
- *Get the speech model* downloads the speech model there and then (`dictate_download` with the
  offer's catalog id), and the line follows the download: "Getting the speech model... 34%", then
  "The speech model is ready. Press the mic to speak." A failure is said in the line with *Try
  again*. Nothing opens.
- Voice -> Get models: the speech model card moves above *Suggested*, and *Suggested* gets one line
  saying these voices are for the app to speak, and the speech model is for it to hear you.
- The words name the two kinds plainly everywhere: a **voice** lets the app talk; the **speech
  model** lets it hear you.

## 2. Talk mode

### What the person sees
- A **Talk** button (an audio-lines icon) beside the mic in the chat box, tooltip "Talk with the
  model". It is off while a reply is being written by a send that is not Talk's, and in Compare.
- Pressing it swaps the chat box for the **talk panel** (the messages stay above, so what was said
  and answered is visible as normal messages). The panel has a circle that grows with the sound of
  your voice (and with the reply's, while it speaks), one line saying what is happening, and **End**
  (Esc also ends). Tapping the circle interrupts the reply, or, while paused, listens again.
- What it is doing, one at a time: *Listening* -> *Hearing you* -> *Turning your speech into
  text* -> *Thinking* -> *Speaking* (the reply read aloud as it is written) -> *Listening* again.
- Approvals: while the reply waits on an approval card, the panel says "Waiting for you to answer
  on screen" and does not listen. The cards are only buttons; nothing heard can answer them.
- Before it starts, it checks what Talk needs: the speech model, a voice model and a chat model.
  If something is missing the panel lists what (with sizes) and gets each with one button, the
  speech model and a suggested voice model downloading in place; a missing chat model opens the
  model picker. It starts once they are there.
- After 60 seconds with nothing said it pauses and lets the microphone go: "Paused. Tap the circle
  to talk again."

### How it works
- `src/lib/talk/vad.ts` (pure, tested): voice-end detection on 16 kHz samples in 20 ms frames.
  The noise floor follows the quiet frames; a frame is speech when its level is over
  max(3 x floor, 0.01). Speech starts after 150 ms of speech frames, and ends after 900 ms below it
  once at least 300 ms was heard. 300 ms before the start is kept so the first word is not cut.
  An utterance stops at 60 s. While the reply plays, the bar to start is higher (6 x floor, 300 ms)
  so its own sound coming back does not interrupt it (with the browser's echo cancellation on).
- `src/lib/talk/listener.ts`: one microphone stream for the whole Talk session (the same
  worklet, downsampling and constraints as the 0.4.0 recorder, shared, not copied), handing each
  heard utterance (Int16Array) and each frame's level to the store. Let go when Talk ends or
  pauses. Nothing is written; utterances are dropped after transcription.
- `src/store/talk.ts`: the state machine. An utterance -> `dictate_transcribe` -> if the words are
  not empty, `useApp.send(words)` in the open chat -> the reply is read aloud through the 0.4.0
  read-aloud code, as if *Read replies aloud* were on (a new `readAloud` hook, `talkFollow`), with
  Settings -> Voice's voice and speed -> when the reading ends, *Listening* again. Interrupt (tap or
  voice over the bar): the reading stops and the reply is stopped, and it listens. Leaving the
  chat, switching chats, opening Compare, End or Esc ends Talk (stops reading, lets go of the mic;
  a reply on its way finishes on screen). Only one of the mic button and Talk at a time.
- Errors keep the 0.4.0 words: microphone denied / missing / busy, transcription failures, voice
  failures; each ends in *Paused* with the line saying why.

### Rules kept
Works offline; nothing leaves the computer; the audio is never kept or logged; approvals are
never given by voice; no new commands in the backend (Talk uses `dictate_*`, `voice_speak*`, and
the chat's send/stop).

## 3. Not in 0.4.1
Words appearing while you speak (ws /v1/realtime), a wake word, a talk-mode setting for
auto-approve, a global shortcut, Talk in Voice's composer.

## 4. Honest limits
Nobody can speak into the microphone from the build machine: voice-end detection is tested with
synthetic sound, and the owner tries Talk on Windows and the Mac before the release. Expect a
second or two before it answers on the graphics card, more on the processor. Speakers can echo
into the mic; headphones are best at first.
