# harnessUI 0.4.0 - roadmap for the next release

Source: "harnessUI - recommended features and improvements (after 0.3.1)", written 2026-12-07.
This file keeps the part being built in this release, plus the decisions taken for it.

## Scope of this release

1. The six small fixes: A1-A6.
2. B1 - undo what the agent changed.
3. B2 step 1 - the microphone button (speak instead of typing).
4. B5 - getting a chat model as easy as in Studio.

Left with the owner (not code work here): A7 code signing; the hardware test runs for A4
(scripts/catalog_test.py on the RX 9070 XT / Vulkan PC and the M5 / Metal MacBook) and the
catalog re-signing; the legal review of the A1 wording.

## Decisions taken

- A3: "Continue with <loaded model>" sticks to the chat (the chat's model changes from then on).
- B2: the first speech-to-text model is Qwen3-ASR 0.6B, through llama-server's
  /v1/audio/transcriptions endpoint (test the endpoint first; fall back cleanly if absent).
- A5: notifications are in scope (this reverses the 0.1.0 Studio plan): generic text by default,
  a setting to turn them off, only when the window isn't in front.

## Items

### A1. Website: privacy policy and terms that cover Voice; FAQ that says 0.3  [S]
Today: privacy.html and terms.html never mention Voice, recordings, cloned voices or clips. The
FAQ and the download dialog still say "Versions 0.0.x are early test builds".
- Privacy policy: add a Voice section. What's kept (recordings are not kept; only the short voice
  reference, voices and clips), where (only on the computer), and the AI label in each WAV file
  ("harnessUI", "Made with an AI voice"; it never holds your text).
- Terms: add a voice-cloning consent clause matching the app's tick box (your own voice or the
  speaker's permission; no impersonation; no public figures without consent).
- Update "Last updated", and replace the 0.0.x wording in public/index.html (FAQ and download dialog).
- The owner reviews the legal wording (EU AI Act Art. 50(2), California SB 942).

### A2. Tool cards and approval buttons in plain words  [S]
Today: cards show raw names like read_file and run_command in code font, all with the same wrench
icon. A failed card says only "Failed" until opened. "40.6 tokens/s" sits under every reply. The
approval card has "Allow for this chat" next to "Allow all in this chat" with nothing explaining the
difference. (ToolCallCard.tsx:246-252, MessageItem.tsx:454-456, ApprovalCard.tsx:156-181)
- Give each built-in tool a plain name ("Read a file", "Ran a command", "Searched the web") in the
  words file, with one icon per kind; keep the raw name as a detail. About 100 tools.
- MCP tools use the server's own tool title, falling back to the raw name.
- Show the failure reason in one line on the closed card.
- Move tokens/s into a tooltip.
- Reword the approvals: "Allow this tool in this chat" and "Allow everything in this chat (turns on
  Allow all)", each with a short line under it.
- Tests for the names, the closed-card reason and the new button words.

### A3. No dead ends in chat  [S, maybe M]
Today: when a chat's model isn't loaded, the box turns off and says "<file> is not loaded. Choose
Load at the top" (ChatView.tsx:454-457), even with another model loaded and idle. Memory errors
offer only Model settings. The Regenerate button has no visible label. (Long chats already
summarise themselves; that part stays.)
- Unloaded model: two clear buttons, "Load <model>" and "Continue with <loaded model>" (sticks to the chat).
- Let the person type while a model loads, and send once it's ready.
- When even the summary no longer fits: "Summarise and continue in a new chat", carrying the
  summary, pinned instructions and task over (reuse the summarising stage in crates/agent/src/turn/runner.rs).
- Give Regenerate a visible label. Memory errors offer more than Model settings.
- Tests for each path.

### A4. A first run that actually recommends a model  [S, code part only]
Today: all 17 catalog entries have "tested": null, so first run never preselects a model (pick()
needs fits && tested). Rows start with jargon like "MXFP4 · apache-2.0 · (vulkan)", and the
catalog's plain summary and goodAt fields are never sent to the screen.
- Carry summary and goodAt in the CatalogSuggestion DTO.
- Rows lead with the summary and size ("Good for coding · 12 GB"); quantisation, backend and
  licence move to a details line.
- Show the "not tested" notice only where it's true. Give the radio the brand colour.
- A closing card names Chat, Studio and Voice and points to the Models button.
- (Owner: run catalog_test.py on both machines, record tested marks, re-sign the catalog.)

### A5. Tell people when long jobs finish  [S]
- Local system notifications when the window isn't in front: "Your video is ready", "Download
  finished", "Waiting for your approval". Generic text by default so no chat content shows on a
  lock screen; a setting to turn them off. (tauri-plugin-notification; macOS asks once.)
- Progress on the taskbar or Dock icon with set_progress_bar (core Tauri), and a badge while an
  approval waits.
- Remember the window's size and position (tauri-plugin-window-state).
- (Tray icon: later, not this release.)

### A6. Stop one command, not the whole turn  [S-M]
Today: a running terminal card has no Kill button, so Stop ends the whole turn (SPEC.md:68). When
an endpoint rejects a request that carries tools, the reply just fails (MILESTONES.md:143). A
refused search says so in words but offers no one-click switch.
- A Kill button on a running terminal card. It ends only that process tree and returns "stopped by
  you" to the model. Needs a cancel for one call that doesn't cancel the turn.
- When an endpoint rejects tools: retry once with built-in tools only, and say so in the chat.
  Never re-run anything already approved.
- When the search service refuses: one-click buttons for the other services. Never switch on its own.

### B1. Undo what the agent changed  [M]
Today: the agent's file tools change files on disk directly. delete_file permanently removes files
(crates/tools/src/files.rs:1171, std::fs::remove_file). No checkpoint, no "undo this reply".
Regenerate and Edit-and-resend don't say what the old reply changed (MILESTONES.md:142).
- Before a reply's first change to a file, save a copy in a per-chat checkpoint folder in the app's
  data. files.rs:84 already records which files each chat wrote.
- Deletes go to the system Trash instead of being permanent (the trash crate).
- "Undo this reply's file changes" on the reply, listing the files first.
- Regenerate and Edit-and-resend list what the old reply changed and ask before running again.
- Clean old checkpoints by age and size; delete them with the chat.
- Terminal commands can't be undone this way. Say so plainly.

### B2 step 1. Microphone button (speak instead of typing)  [M-L]
Today: nothing listens; no microphone code. The pinned llama-server has /v1/audio/transcriptions
(untested in the app; test it first).
- A mic button and a push-to-talk shortcut in the chat box and the Voice composer.
- Record raw audio with an AudioWorklet (MediaRecorder gives WebM/Opus or MP4/AAC, which the app
  can't decode).
- Send the audio to Qwen3-ASR 0.6B through llama-server's transcription endpoint. One-time download
  in Voice > Get models, then offline.
- The text lands in the box to fix before sending. "Turn into text" for attached audio files.
- Permissions: NSMicrophoneUsageDescription on macOS; WebView2 permission handler on Windows.
  Recordings are thrown away unless the person keeps them.
- Memory plan: chat model + speech-to-text + voice model on 16 GB. Speech-to-text uses the graphics
  card only when it fits beside the chat model, like Voice does today.

### B5. Getting a chat model as easy as in Studio  [M]
- Reuse Studio's Get models design: "Recommended for this computer" from the catalog (summary,
  goodAt, size), a Top pick, and the licence in plain words.
- Search results show size and a fit verdict, look clickable, and label the download count.
- The model page marks one file "Best for this computer" and describes the others in plain words.
- Show the catalog's friendly name for installed catalog models (header, sidebar, reply byline),
  with the file name in a tooltip.
- The Thinking switch always reads "Thinking on/off". With no chat open the header shouldn't say
  "Choose a model" while a model is loaded.
- Voice's Get models: add a Top pick too (it says "Suggested" today).

## App rules every item keeps
Works offline, no account, no telemetry, data stays on the computer, secrets in the keychain.
