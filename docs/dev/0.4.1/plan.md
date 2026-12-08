# harnessUI 0.4.1 - plan

Spec: docs/dev/0.4.1/design.md. Branch: claude/beautiful-fermi-ewwvks from main (fbb80e1).

## Global constraints
- Tests first for every change (vitest next to the file, `*.test.ts(x)`).
- Every person-facing word lives in src/lib/words.ts (new blocks `TALK`, additions to `DICTATE`).
- No new backend commands. Talk uses `dictate_status/transcribe/cancel/download`, `voice_speak*`
  through the read-aloud store, and `useApp.send` / `useApp.stop`.
- Nothing writes, logs or keeps audio or transcripts outside the chat messages.
- Approvals are never answered by anything Talk hears.
- Checks before every push: `cargo fmt --all --check`, `npm run lint`, `npx tsc --noEmit`,
  `npx vitest run`, `python3 scripts/docs_test.py` (or the repo's docs test command), and
  `cargo test --workspace` when Rust changes.
- Screenshots in the preview harness (e2e/preview) at 1200x800, 1024x768, 720x480, light and dark.

## Review focus
1. Talk ended while a transcription or a reading is on its way: nothing is sent and nothing plays.
2. The reply's own sound coming back through speakers must not send itself as a message.
3. An approval card appears mid-reply: listening stops until it is answered by click.
4. The person switches chat or leaves the chat view during Talk: the mic is let go.
5. A send fails (no chat model, engine error): Talk pauses with the reason, it does not loop.

## Tasks

### T1. The speech model link downloads in place (bug)  [Sonnet build, Opus review]
Files: src/components/MicButton.tsx, src/store/dictate.ts, src/components/voice/GetModels.tsx,
src/components/voice/SuggestedModels.tsx (or GetModels), src/lib/words.ts, tests beside each.
- `useDictate.getModel(where)`: `dictate_download(status.offer.catalogId)`; notice becomes kind
  `"downloading"` with the download's percent from `useDownloads` (group id returned by
  `dictate_download`, or the group of `offer.repo`), then `"info"` `DICTATE.ready` when the
  status says installed; failure -> `"error"` with *Try again* (kind `"needModel"` again).
- The line's *Get the speech model* calls `getModel` instead of opening Voice.
- `needModel` words: "To speak instead of typing, the app needs its speech model (1.0 GB, free,
  one time). Voices in Voice let the app talk; this lets it hear you. After that it works with no
  internet, and your voice stays on this computer." (exact copy in words.ts, size from the offer).
- Get models: `<DictateSection />` above *Suggested*; *Suggested* gets the hint line
  `VOICE.getModels.suggestedHint` = "Voices let the app speak. To speak to it, get the speech
  model above."
- Tests: getModel happy path, percent shown, ready line, failure + retry; GetModels order and hint.

### T2. Voice-end detection  [Opus]
Files: src/lib/talk/vad.ts + vad.test.ts.
- `createVad(opts?: Partial<VadOptions>): Vad`; `Vad.push(samples: Int16Array): VadEvent[]`
  with events `{type:"level", level:number}` per 20 ms frame (0..1 for the circle),
  `{type:"start"}`, `{type:"end", audio:Int16Array}` (pre-roll + speech + trailing silence trimmed
  to 200 ms), `{type:"limit", audio}` at 60 s. `Vad.setStrict(on)` for while the reply plays.
  `Vad.reset()`.
- Values: frame 320 samples; threshold max(3*floor, 0.01) (strict 6*floor, 0.02); start after
  150 ms (strict 300 ms); end after 900 ms quiet once >= 300 ms heard; pre-roll 300 ms; limit 60 s;
  floor = slow average of non-speech frame levels, initial 0.003.
- Tests with synthetic Int16 (silence, noise, tone bursts): no event on silence/noise; start/end
  on a 1 s burst with audio length matching; short click (<150 ms) ignored; strict mode ignores a
  burst at 3.5x floor that normal mode takes; limit at 60 s; pre-roll included.

### T3. The listener  [Opus]
Files: src/lib/talk/listener.ts + test; src/lib/dictate/recorder.ts (export the shared mic
opening: `openMicrophone(onChunk)` returning `{close()}`, used by both; recorder tests stay green).
- `createListener(onEvent: (e: VadEvent) => void): Promise<Listener>`; `Listener.setStrict`,
  `Listener.pauseHearing(on)` (levels still flow, no start/end), `Listener.close()`.
  `ListenerFactory` type and a setter for tests, as `setRecorderFactory` does.
- Throws `RecorderError` kinds as the recorder does.

### T4. The talk store  [Opus]
Files: src/store/talk.ts + talk.test.ts; src/store/readAloud.ts (+ tests): `talkFollow(on)`
makes `turnStarted` follow the reply even with *Read replies aloud* off, and an exported
`onReadingEnded(cb)`/subscription so Talk knows when the reading of the live reply finished
(including when nothing was read).
- State: `phase: "off"|"checking"|"needs"|"listening"|"hearing"|"turning"|"thinking"|"speaking"|
  "waiting"|"paused"`, `level`, `line` (words), `needs: TalkNeed[]` (`"speech"|"voice"|"chat"`),
  `chatId`.
- Actions: `start()` (checks needs: `useDictate.refresh()` installed, `useVoice` models installed
  > 0, a chat model chosen for the open chat as the composer decides), `end()`, `tap()`
  (speaking -> interrupt; paused -> listen), `getNeed(need)`.
- Flow per design section 2. Only acts on events for its own session (a counter like dictate's
  `press`). Interrupt = `useReadAloud.stop()` + `useApp.stop(chatId)` if a generation of that chat
  runs, then listening. Approvals: subscribe to `useApp.approvals`; any for the talk chat ->
  `waiting` with `pauseHearing(true)`; cleared -> back to the phase before.
- Ends on: activeChatId change, studio view leaving chat, Compare opening, `end()`.
- 60 s with no speech while listening -> `paused`, listener closed.
- Mic button and Talk exclude each other (`useDictate.phase !== "idle"` blocks start; dictate's
  `start` does nothing while Talk is on).
- Empty transcription -> back to listening, nothing sent.
- Tests with fake listener, fake dictate api, fake send: the whole loop; interrupt; approval
  pause; end during turning/speaking sends/plays nothing; send failure -> paused with reason; 60 s
  pause; chat switch ends; empty words.

### T5. The Talk button and panel  [Opus build, Sonnet screenshots]
Files: src/components/talk/TalkButton.tsx, TalkPanel.tsx, TalkCircle.tsx (+ tests),
src/components/Composer.tsx, src/lib/words.ts (`TALK`), e2e/preview fixture states.
- Button beside the mic (AudioLines icon, `TALK.button`, disabled per design).
- While `phase !== "off"` the composer's box is replaced by `<TalkPanel/>`: circle (scale from
  `level`, reduced motion -> no scaling, a ring colour per phase), the line, End (Esc too), needs
  list with Get buttons (speech: `useDictate.getModel`; voice: download the first suggested voice
  model, as SuggestedModels does; chat: open the model picker).
- aria-live polite on the line; the circle is a button with an aria-label per phase.
- Screenshots of: needs, listening, hearing, thinking, speaking, waiting, paused - at the three
  sizes, light and dark.

### T6. Release notes and docs  [Opus]
CHANGELOG 0.4.1 (honest Known limits: Talk not tried with a real mic by the builder), version
0.4.1 everywhere (Cargo.toml, Cargo.lock, package.json, package-lock.json, tauri.conf.json,
commands.rs test), README / ARCHITECTURE / SECURITY lines for Talk. Final whole-branch review at
max effort. Draft PR, CI green. Release only after the owner has tried Talk and said so.

## Rulings during the build
- T2: `cancel` event added (start that never reached the minimum, or steady noise for 3 s).
- T2: 400 ms start calibration on the 20th percentile, capped at 0.01; floor kept under 1.5x the running minimum while waiting.
- T2: start bar 3x floor / 0.01; continue bar max(2x floor, 0.006, room 95th percentile); end = 900 ms under the bar within the last 1000 ms; strict start = 300 ms of speech within 400 ms; minimum speech 160 ms.
- T2: steady noise = running min over the continue bar and over 0.35x the running max for 3 s -> cancel.
- T2 (vad round cap reached): known limits kept for the owner's hardware test - a held note or drone over ~4.5 s is cancelled as noise; a room louder than 0.15 flashes Hearing; a room hovering at the bar can run to the 60 s limit; a fan switching on mid-sentence loses that sentence.
- T3: listener `signal` (abort while opening), `onLost` (mic lost mid-session), resumes a suspended AudioContext; `pauseHearing(true)` mid-utterance emits one `cancel`, synchronously.
- T4: strict on until 300 ms after the reading ends; hallucination guard (short utterances whose words are only "thank you", "you", ...); barge-in guard (barge-in under 0.8 s with under 2 words is dropped).
