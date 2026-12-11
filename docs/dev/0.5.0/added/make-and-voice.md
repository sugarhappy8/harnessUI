# Added to 0.5.0: the chat makes pictures, clips and speech; Voice memos, voice names, MP3 and highlighting; recordings into text; long documents read aloud

Design notes and task plan for four kit items that now ship in 0.5.0: **C6** (the chat makes pictures,
video clips and voice clips), **C11** (Voice: memos, voice names, smaller files, highlighting and more),
**C12** (turn a recording into text you can keep) and **C21** (long documents read aloud, like an
audiobook). The kit placed C6, C11 and C12 in its 0.9.0 and C21 in Later; all of it is built in this
release unless a decision below says it waits.

Written by critical-builder (T4, DESIGN ONLY). No product code. Every "today" claim names a file and line
of the code as it is on `claude/0.5.0`, checked again at 5d52d29 (the A1.1 and A4 merges after 2dd2cb8
moved lines in `src-tauri/src/lib.rs` and `CHANGELOG.md`; the lines cited here are the new ones). Lines in
SECURITY.md, CHANGELOG.md, README.md and ARCHITECTURE.md move as the release grows, so a builder looks for
the words named with the number, not the number alone.

## 1. How to read this

- Read [design.md, "0. How to read this"](../design.md#0-how-to-read-this) first: the release rules,
  the live-data folder rule and the checks list apply here unchanged.
- These notes are the design for every task below. The kit's own design sub-tasks (C6.1 and C21.1) are
  folded in here and are not separate tasks. The kit's C6.8 (a review with a T4 read of C6.2 and C6.3) is
  the release's own review: every task gets a fresh review, and C6.2 and C6.3 are T4 tasks marked for the
  optional second review. Where a builder needs more than the task's scope, the scope points to a section
  of this file.
- Task ids are the kit's where the kit has one. Splits use a letter (C6.4a, C21.5d) and gated or
  extra steps use a suffix (C11.3-memos) or the next free number (C6.9). No id clashes with
  `.cache/plan/tasks-all.json` or the other added plans.
- Gates: `safe_default` means built now with the safe answer named in the task; `owner_yes_needed` means
  planned in full and waiting for the owner's yes; `not_built` means the safe answer is not to build it.
- Schema numbers are never written here: C21.3 takes the next free step at the end of `MIGRATIONS` when it
  is built (`crates/store/src/schema.rs:656-662` holds five steps today; other added plans add more).

| Item | Tasks | Longest chain inside the item | Item time (x 1.2) | Gate | Built now |
|---|---|---|---|---|---|
| C6 | 9 | 18.5 h | 22.2 h | OD-26 safe default; cloud runs not built | 8 |
| C11 | 13 | 18.5 h (9.5 h built now) | 22.2 h | OD-16a, OD-16b wait; OD-22 safe default | 10 |
| C12 | 5 | 13.5 h | 16.2 h | OD-24 safe default | 5 |
| C21 | 11 | 18.5 h | 22.2 h | OD-16a/16b safe default (WAV per chapter) | 10 |

No item is over 24 hours, so none is skipped. Chains count owner-yes tasks (as other added plans do) and
leave out `not_built` tasks. The slack is thin: C6, C11 and C21 sit at 22.2 h, so one task found a size
bigger at build time would take its item past 24 h. The sizes are the anchors, neither shaved nor padded; a
builder who finds a task bigger says so in the report, and the main session re-plans it rather than
squeezing it.

Across items, the dependencies between them make a longer path for one builder working alone (outside tasks
taken as done): built now, C6.2 → C6.3 → C6.5 → C6.6b → C21.5a → C21.6 → C21.5d → C21.5c → C21.7 is 29 h
(34.8 h with the 1.2 factor); with the waiting tasks it runs on through C11.3-memos → C11.6 → C21.6b, 44 h
(52.8 h). The 24-hour rule is per item; these two figures are for scheduling only. Work off that path
(C11, C12, C21.2/C21.2p, C21.3/C21.4) can run beside it.

## 2. The app rules here

| Rule | How this area keeps it |
|---|---|
| Works offline | Pictures, clips, speech, transcription, chapters and export all run on this computer. Nothing new needs the network. The one network change (C11.9) reads more model headers from Hugging Face during a search the person started, through the same client, limits and rate rules as today. |
| No account | Nothing new signs in. |
| No telemetry | Nothing new reports anywhere. New log lines never hold prompts, texts, transcripts, voice names, file names or paths. |
| Data stays on the computer | The chat tools never send a request to a cloud media service (OD-26). Transcripts and book texts stay in this computer's memory or database. Samples are made on this computer (OD-22). |
| Secrets in the keychain | No new secret. |
| Recordings thrown away unless kept | Transcribe reads a file the person picked or dropped and never copies it; the transcript stays in memory until **Save**, and quitting with an unsaved transcript asks first (C12.2c). A memo for *Turn into text* is decoded in memory. Pieces of a clip being made are served from memory. Book parts are ordinary Voice clips the person can delete with the book. |

## 3. Decisions and what waits

The owner has answered none of these. They belong to the release's table in
[design.md, "Owner decisions"](../design.md#owner-decisions); each is built with its safe default.

| OD | Question | Safe default built now | Waits for a yes |
|---|---|---|---|
| OD-26 | May the chat spend cloud money on pictures and clips? Always ask? | Local only. Every call asks in Ask first and Allow all with a once-only card; Full access runs a local call without a card. The tool never builds a cloud request. The policy rule still asks for any non-local place in every mode, as a second wall. | C6.9 (cloud runs from the chat): not built |
| OD-16a | Read iPhone memos (M4A, AAC sound) with the decoder built into Windows and macOS? | M4A stays refused, as today. `crates/osmedia` is created without a decoder (C11.3) so Studio's MP4 writer can use it. | C11.3-memos, and the M4B half of C21.6b |
| OD-16b | Smaller clip files: MP3 (LAME as a separate LGPL library) or the system's `.m4a`, or WAV only? | WAV only. Book export writes one WAV per chapter; the export format list comes from Rust, so another format needs no page change. | C11.6 and C21.6b |
| OD-22 | A short sample of each suggested voice before download (needs hosting)? | No sample before download. After download, *Hear a sample* is made on this computer and kept nowhere. | C11.8b: not built |
| OD-24 | The keep rule and length limit of Transcribe | Nothing is written until **Save**; 3 hours of sound per file; quitting with an unsaved transcript asks first. | nothing |

## 4. Threats and failures

Each line has its answer: a test by name, or the design choice that removes it.

**Someone on the same network.** Nothing in this area listens on a port or accepts a connection. An
attacker on the Wi-Fi can do nothing new. (Design.)

**Through the model (prompt injection).**
1. A page or file the model read tells it to make pictures or voice clips. Every `make_*` call asks with a
   once-only card in Ask first and Allow all, and no grant covers it:
   `policy::engine::tests::make_media_asks_in_ask_first_and_allow_all`,
   `…::no_grant_covers_make_media`. In Full access a local call runs without a card, as every tool does
   there (the person's choice); at most three runs asked for from chats can be unfinished at once:
   `media_tools::tests::a_fourth_unfinished_run_is_refused`.
2. The chat spends money. The server never builds a request for an endpoint:
   `media_tools::tests::a_cloud_choice_in_studio_is_never_used`; the rule asks for a non-local place in
   every mode, Full access included: `policy::engine::tests::full_access_still_asks_for_a_cloud_make_media`.
3. A spoken "yes" approves the card. Talk never answers a card (SECURITY.md near :865, "Approvals are never
   answered by voice"); a test pins it for the new card: `talk.test.ts`
   `it("a make_picture card is not answered by a spoken yes")`.
4. The model speaks in a cloned voice. Only voices the person saved, by name; it cannot make one; the card
   shows the voice and the text; the WAV carries the AI label as every clip does
   (`crates/voice/src/wav.rs:16`): `media_tools::tests::only_saved_voices_by_name`.
5. The model learns the person's voice names. Only on a miss, names only, never a recording. (Design.)

**Through files the person opens (untrusted bytes).**
6. A hostile Opus file attacks the decoder: size checked before reading, sound capped by seconds, a Rust
   panic counts as a broken file, the shipped decoder is pure Rust with no C code (§6.6), checked against
   libopus's own decode, and a fuzz target: `voice::decode::tests::the_limits_hold_for_opus`,
   `…::opus_matches_libopus_within_one_per_cent`, `crates/voice/fuzz/fuzz_targets/opus_decode.rs`.
7. A hostile EPUB (zip bomb, deep paths, huge XHTML): entry count, entry size, total size and ratio are
   checked on the declared sizes and again while reading; nothing is written to disk; a path that climbs
   out of the book is ignored: `tools::chapters::tests::a_zip_bomb_is_refused`,
   `…::more_than_2000_entries_is_refused`, `…::an_entry_that_lies_about_its_size_is_cut_off`,
   `crates/tools/fuzz/fuzz_targets/epub_chapters.rs`.
8. A hostile PDF: it stays in the existing worker process with its memory cap and timeout
   (`crates/tools/src/pdf.rs:82`, `:115`); the new pages mode caps its output:
   `tools::pdf::tests::pages_mode_caps_its_output`.
9. A path from the webview points into the app's own folders (app.db, the Voice folder's own parts):
   refused for Transcribe, Save, book open and export through the shared checks:
   `dictate::file::tests::a_file_in_the_app_folders_is_refused`,
   `dictate::commands::tests::save_transcript_refuses_the_app_folders`,
   `voice::book_export::tests::export_refuses_the_app_folders`.

**Crashes and old versions.**
10. A crash half way through writing an exported or saved file leaves half a file: every write goes to a
    `.partial` beside it, then a rename: `voice::book_export::tests::a_failed_export_leaves_no_partial`,
    `dictate::commands::tests::save_transcript_leaves_no_partial`.
11. A crash half way through a book: it resumes at the next unfinished part after the clip repair that
    already runs at start-up (`src-tauri/src/voice/clips.rs:1427`, called at `src-tauri/src/lib.rs:589`):
    `voice::books_tests::a_quit_in_the_middle_resumes_at_the_right_part`.
12. A crash during the schema step: each step runs in its own transaction with a foreign-key check (today's
    `to_latest`, `crates/store/src/schema.rs:717`), and A1.1's copy of app.db is made before it (A1.1 is
    merged: `crates/store/src/actor.rs:222-225`, `:253`; C21.3 still names it in `depends_on`). (Design and
    A1.1's tests.)
13. An older app opens the newer database: it refuses with A1's start-up box (`MigrationError::TooNew`), and
    the person can go back with A1.1's copy. See [design.md A1](../design.md#a1-the-app-never-opens-when-the-chat-database-cant-be-opened-step-1).
    The new tables are additive: no shipped table changes. The new policy scope is never stored: grants
    live in memory and no `MakeMedia` grant is ever made, and the stored decision values stay today's
    (`crates/store/src/schema.rs:136`); an older app shows a stored `make_*` call as a plain tool call with
    its first line. (Design.)
14. Exports overwrite the person's files: book export never overwrites (a name that exists gets " (2)"):
    `voice::book_export::tests::export_never_overwrites`. Save dialogs ask the system's own overwrite
    question.
15. A full disk in the middle of a book: free space is checked before each part
    (`crates/reverse/src/diskspace.rs:19` `free_bytes`) and the book pauses with a sentence:
    `voice::books_tests::a_full_disk_pauses_the_book`.

**The app rules.**
16. A recording kept against the rule: Transcribe writes nothing: `dictate::file::tests::transcribing_writes_nothing`.
17. A notice leaks a book's title: constant words only: `attention::tests::the_audiobook_notice_has_constant_words`.
18. A fetch of remote samples: not built (OD-22). (Design.)

**Quitting, drops and repeated calls.** (Numbered on, so the item numbers the tasks cite stay.)

19. Quitting loses an unsaved transcript. Closing the window or quitting from the menu or the keyboard asks
    first while a transcript is unsaved or being made, decided in Rust beside Studio's question (C12.2c):
    `dictate::quit::tests::asks_only_while_held_and_without_an_exit_code`, `transcribe.test.ts`
    `it("holds quitting while a transcript is unsaved or being made")`. If the question cannot be sent,
    quitting goes ahead, as Studio's does (`src-tauri/src/studio/quit.rs:33-37`), so the app can always close.
20. A stale hold asks about a transcript that is gone (saved, cleared, or the page reloaded): the store lets
    go when the transcript is saved or cleared and once when it starts: `it("lets go once the transcript is
    saved or cleared")`, `it("lets go when the store starts")`. *Quit and throw it away* never skips
    Studio's own question: `dictate::quit::tests::quit_now_lets_go_of_the_hold` and the owner's check (§7.9).
21. A file dropped on the window is untrusted: a drop on Transcribe or Read a document goes to the same
    command, with the same path checks, as a chosen file (item 9), only while that view is open and Voice is
    shown, and only the first path: `Transcribe.test.tsx` `it("takes a recording dropped on the page")`,
    `ReadDocument.test.tsx` `it("opens a document dropped on the page")`.
22. Two calls that carry the same tool call id (ids repeat across replies, §5.2) are handed one run between
    them: each call makes its own random press token: `media_tools::tests::each_call_makes_its_own_run`.
23. **Send to chat** sends a picture somewhere: it only puts the picture in the open chat's message box,
    nothing leaves until the person presses Send, and Studio's own check refuses a video or a picture over
    20 MB (`src-tauri/src/studio/actions.rs:224-236`, `:259`): `MediaRunCard.test.tsx`
    `it("Send to chat puts the picture in the message box")`.
24. The Opus decoder cannot be built on the PC: the shipped decoder is pure Rust, so no CMake or C compiler
    is needed (the kit's build-environment notes, section 0: the PC has none); if no pure-Rust decoder passes the
    test against libopus, C11.4 stops and asks (§12, question 6). (Design.)

## 5. C6. The chat makes pictures, clips and speech

### 5.1 What the person gets

A chat's **Tools** panel gains a **Pictures and speech** group, off by default. With it on, the model can
ask to make a picture (`make_picture`), a short video clip (`make_clip`) or a voice clip in one of the
person's saved voices (`make_voice_clip`). Each ask shows a card saying what will be made, where, with
which model and about how long, with **Make it** and **Don't**. After **Make it** the tool answers at once
and the reply goes on; a card under the tool call follows the run and shows the picture, the video or a
player when it is ready. A click on the picture opens it in Studio's viewer, and **Send to chat** puts it in
the message box. The picture is in Studio's gallery and the clip in Voice's list like any other.

### 5.2 Today

- No agent tool makes media: `ENTRIES` (`src-tauri/src/tool_catalog.rs:605`) has none.
- The graphics card has one tenant at a time; a Studio job that does not fit waits for the reply, then
  unloads the chat model (`src-tauri/src/gpu_lease.rs:1-6`). A tool that waited for its picture would
  wait for its own reply: so the tool queues the run and returns.
- `StudioManager::start(req, confirmed)` (`src-tauri/src/studio/manager.rs:723`) hands a local run to
  `start_local` (`:725`; `src-tauri/src/studio/manager/lane.rs:462`), which looks the press token up before
  and again under the lock (`lane.rs:472`, `:504`) and remembers it (`:512`) in a plain list in memory, the
  last 64 (`manager.rs:122`, `:1114-1138`). A repeated token hands back the run it first started.
- Tool call ids are not unique across replies: the stream keeps a server's id when it is new within one
  response (`ChunkParser.used_ids`, `crates/agent/src/stream.rs:154`; `:385-389`). A local server may send
  `call_0` in every reply, so the call id used as the press token would hand back an earlier reply's run.
- Settings a request leaves out take the model's defaults in the local lane: `prepare_local`
  (`src-tauri/src/studio/manager/lane.rs:628`) checks only the settings given (`spec::validate`,
  `crates/agent/src/media/spec.rs:445`), and `run_shape` (`src-tauri/src/studio/local.rs:1505`; `size_of` at
  `:1618`) fills size, steps, count and frames from the model's entry. The shape setting is
  `key::SHAPE = "aspect_ratio"` (`local.rs:82`) with values such as `"1:1"` (`shape_name`, `:1725`; the
  shapes at `crates/models/src/gen_fit.rs:36`).
- The Tools panel heads a group from its own maps, `SERVER_LABEL` and `SERVER_NOTE`
  (`src/components/ToolsPanel.tsx:12-31`, used at `:432` and `:442-444`), so a new server shows its raw id
  until it is added there; it lists each tool by its exposed name (`:494-496`). The preview mock answers
  `list_chat_tools` with an empty list (`e2e/preview/mock/ipc.ts:1282-1284`).
- Studio's own cards open a picture with `showStudio(tab)` then `openViewer(id)`
  (`src/components/studio/StudioNotice.tsx:15-19`): `openViewer` alone only sets state
  (`src/store/studio.ts:176`, `:741`), and the viewer lives in Studio's view
  (`src/components/studio/StudioView.tsx:258`). **Send to chat** is `useStudio.getState().sendToChat(output)`
  (`src/store/studioResults.ts:256-263`): it puts the picture in the open chat's message box through
  `studio_output_for_chat` (`src-tauri/src/studio/commands.rs:379`), which refuses a video and a picture
  over 20 MB (`src-tauri/src/studio/actions.rs:224-236`, `:259`).
- A tool's `ToolOutput.ui` travels in the live `toolFinished` event (`src-tauri/src/turns.rs:1073-1081`) but
  is not stored: `tool_calls` has no column for it (`crates/store/src/schema.rs:83-98`) and
  `ToolCallView` has no field for it (`src/components/ToolCallCard.tsx:38-48`). Cards that must work after
  a restart read a fixed first line of the stored text instead (`src/components/artifacts/result.ts:13-28`,
  `src-tauri/src/outputs.rs:52-58`).
- `CallContext` carries the chat, the cancel token and progress only (`crates/mcp-host/src/builtin.rs:141-149`).
- The coding-app rule asks every time in Ask first and Allow all; Full access returns before it
  (`crates/policy/src/engine.rs:302-320`; the scope at `:85-94`).
- `RunDto.seq` is a freshness counter, not a run number (`src-tauri/src/dto.rs:898-901`).
- `voice_clip_start` takes the text, the model and a voice (`src-tauri/src/voice/commands.rs:95`);
  `VoiceChoice` is `Own`, `BuiltIn` or `Default` (`src-tauri/src/voice/dto.rs:94-108`).

### 5.3 The permission rule (C6.2, T4)

A new scope in `crates/policy/src/engine.rs`, beside `CodingApp`:

```rust
/// Making a picture, a video clip or a voice clip from the chat (0.5.0 C6). `kind` is
/// "picture", "clip" or "voice"; `place` is "local" or a cloud provider's id.
MakeMedia { kind: String, place: String },
```

`evaluate` order, with only the new lines shown:

1. Hard limits and refusals first, as today.
2. **Before** the Full access return (`:306`): a `MakeMedia` whose `place` is not `"local"` asks with
   `CardKind::OnceOnly` and `AskReason::AlwaysAsk`, in every mode. Nothing builds such an action under
   OD-26's default; this is the second wall, and it only makes Full access stricter.
3. Full access: a local `MakeMedia` is `AllowedByFullAccess`, like every tool there.
4. Beside the coding-app ask: a local `MakeMedia` asks with `OnceOnly`; the reason is
   `StillAsksInAllowAll` in Allow all and `AlwaysAsk` in Ask first.
5. `Grants::covers` (`:253-276`) never matches `MakeMedia`, so no stored grant can cover it.

Any exhaustive `match` on `Scope` the compiler names elsewhere (audit labels, card words) gets the new arm
in the same task. Tests are in §5.8.

### 5.4 The tools (C6.3, C6.5, C6.6)

A built-in server `media` in `src-tauri/src/media_tools.rs` (new), implementing `BuiltinServer`, registered
in `src-tauri/src/toolset.rs` next to `SearchServer` (`:75`) with the Studio manager, the Voice clips, the
store and the Voice preferences it needs. It is not in `DEFAULT_ON_BUILTIN` (`src-tauri/src/mcp_cmd.rs:66`):
the group is off until the person turns it on.

**`make_picture { prompt: 1-2,000 chars, shape?: "square" | "portrait" | "landscape" }`**

- *describe* (no side effects): reads Studio's preferences; the model is `last_model[Picture]` when its
  target is `ThisComputer` (`src-tauri/src/studio/prefs.rs:117`). Any other target, or none, is
  `Described::Invalid` with the sentence "No picture model is set up on this computer. The person can add
  one in Studio." (no card: nothing would happen). Otherwise it builds the `StartRequest` with a fresh
  random `client_token`, the prompt, the model, and `shape` as the `aspect_ratio` setting (square `"1:1"`,
  portrait `"3:4"`, landscape `"16:9"`) only when the model's settings offer it; every other setting is
  left out, and the local lane fills the model's defaults (§5.2). Then it calls `estimate` for the time. The
  `Action` is
  `Scope::MakeMedia { kind: "picture", place: "local" }`, `network: false`, `outbound: false`, summary
  "Make a picture on this computer", and a preview with the prompt, the model's name and the time. The
  request goes in `action.payload`.
- *call*: re-checks before any side effect: the model is still installed and still the local choice, the
  prompt is the one shown, and fewer than three runs this server started are unfinished (`live()`).
  Then `StudioManager::start(req, confirmed = true)` (the card was the confirmation; the daily limit is
  still checked inside `start`, and its refusal goes back to the model in Studio's own words). It returns
  at once. The first line of the result is fixed, so the card can find the run after a restart:
  `Started making a picture in Studio (run <run id>). It will show in this chat when it is ready, in about <time>. There is no need to wait for it.`
  `ui` carries `{ "runId", "kind" }` for the live card, but nothing relies on it (it is not stored).
- It never waits for the run: a test holds the lease busy and the call still returns within a second.
- The kit asked for `client_token` = the tool call's id so a retried call makes one run. That cannot work
  here (§5.2: Studio does match a repeated token for a local run, and tool call ids repeat across replies,
  so a reused id would hand back an earlier reply's run). Each call makes its own random token; a second
  call is a second card, and `each_call_makes_its_own_run` proves two calls with the same id make two runs.

**`make_clip { prompt, seconds?: 2-10 }`** (C6.5): the same path with `MediaKind::Video`,
`last_model[Video]`, summary "Make a video clip on this computer", the length and the time from the
estimate; seconds outside 2-10 are refused before any card. "No video model is set up on this computer.
The person can add one in Studio." when there is none.

**`make_voice_clip { text: 1-5,000 chars, voice: string }`** (C6.6): `voice` must match the name of one of
the person's saved voices, ignoring case; otherwise `Invalid` with "There is no saved voice called "<asked>".
Saved voices: <names>." (or "The person has no saved voices yet."). Built-in voice names are refused: the
model may use the person's voices only, never make one. The model is the read-aloud model
(`VoicePrefs.default_model_id`, `src-tauri/src/voice/prefs.rs:66-80`); none, or one that cannot clone,
is `Invalid` with a sentence naming *Settings → Voice*. Scope
`MakeMedia { kind: "voice", place: "local" }`, summary `Make a voice clip with "<name>"`, preview the text.
*call* re-checks the voice and model, then `Clips::start(text, model_id, &VoiceChoice::Own { voice_id })`
(`src-tauri/src/voice/clips.rs:756`), and returns
`Started making a voice clip in Voice (clip <clip id>). It will show in this chat when it is ready. There is no need to wait for it.`

**Catalog.** `tool_catalog.rs` gets a `Group` in `GROUPS` (`:230`) with server `media`, label "Pictures
and speech" and its keywords (picture, image, draw, illustration, photo; video, clip, animation; voice clip,
say it in a voice), and one entry per tool in `ENTRIES` (`:605`), each added by the task that adds the tool. `builtin_host` (`:1734`) cannot build the server, so its shapes join
`agreed_shapes` (`:1778`) and the test at `:1926` checks them. `TOOL_NAMES` (`src/lib/words.ts:2056`) gets
the three names with kind `"media"`; `ToolKind` (`:2035`) gets `"media"` among the group values (its comment
counts them; update the number); `src/components/toolIcons.ts` gets one icon (lucide `ImagePlus`). The Tools
panel does not read the catalog's label (§5.2), so C6.4b adds `media` to its own maps (§5.5).

### 5.5 The cards (C6.4a, C6.4b, C6.6b)

**The run card (C6.4a).** `src/components/MediaRunCard.tsx` (new), registered in `TOOL_CARD_EXTRAS`
(`src/components/toolcards.tsx:17`) for all three tool names. It parses the first line of the call's
stored text with anchored patterns (`^Started making a (picture|video clip) in Studio \(run ([A-Za-z0-9_-]{1,64})\)\.`
and the voice one), so it works live and after a restart. For a Studio run it reads the run once through a
new command `studio_run(run_id) -> Option<RunDto>` (store `get_creation_run`,
`crates/store/src/creations.rs:813`, and the manager's `run_dto`, `src-tauri/src/studio/manager.rs:961`),
then follows `studio-progress` for that id only, keeping the copy with the higher `seq`. One module listens
for all cards and hands each its own updates, so ten cards make one listener. It shows the waiting line
(and "Waits for the reply to finish, then starts" while the run is queued for the card), a bar when Studio
reports progress, then the picture's thumbnail (`studio_output_bytes`, thumb), and a failure in Studio's
own words. It offers what Studio's own cards offer: the thumbnail is a button, and it and **Open in
Studio** open Studio on the picture's tab with its viewer, as Studio's ready notice does (`showStudio(tab)`
then `openViewer(output id)`, §5.2); **Send to chat**, for a picture, calls
`useStudio.getState().sendToChat(output)` with the existing word `STUDIO_CHAT_LINK.sendToChat`
(`src/lib/words.ts:1927`), so the picture lands in this chat's message box and nothing is sent until the
person presses Send. C6.5 adds the video view: the first frame, the length and **Open in Studio** (the Video
tab and its viewer), as Studio's gallery shows a video; a video has no **Send to chat** (Studio refuses
one). A deleted run says so. The tool's own error card for "No picture model…" gets **Open Studio**.

**The approval words (C6.4b).** `src/components/ApprovalCard.tsx` writes "Allow once" (`:162`) and "Deny"
(`:205`) inline today. Both move to `words.ts`, and a request whose tool is `make_picture`, `make_clip` or
`make_voice_clip` shows **Make it** and **Don't**. The card is once-only (`request.card === "onceOnly"`,
`:90`), so no chat-wide choice shows; a test pins that (it passes today and must keep passing).

**The Tools panel (C6.4b).** `src/components/ToolsPanel.tsx` heads each group from `SERVER_LABEL` and puts
the line under it from `SERVER_NOTE` (§5.2). Both gain `media`, read from `MEDIA_TOOL_WORDS.group` and
`.groupHint`, so the group reads **Pictures and speech** with one line saying what it lets the model do and
that every request asks first except in Full access (the coding apps' note, `ToolsPanel.tsx:99-100`, is the
pattern). The rows show the tools' exposed names, as every group does. The preview gets a `&tools=media`
flag whose `list_chat_tools` answers the three tools (server `media`, built in, off in the chat), written up
in `e2e/preview/README.md`, so `c6-tools` can be shot.

**The voice card (C6.6b, T3 as the kit's C6.6 that holds it).** The voice branch of `MediaRunCard`: a new
command
`voice_clip(clip_id) -> Option<VoiceClip>` (store `voice_clip`, `crates/store/src/voice.rs:889`) for the
first read, then the `voice-clip` event for that id, and Voice's own `Player` once it can play.
**Open in Voice** opens Voice (`showVoice`, `src/store/studio.ts:709`).

### 5.6 Words

Rust words live in `media_tools.rs` (the action summaries and previews, the started lines, the no-model and
unknown-voice sentences, the busy sentence "Three pictures or clips asked for in chats are still being made.
Wait until one is ready, then ask again."). New webview words go in one block, which C6.4b creates with
`makeIt`, `dont`, `group` and `groupHint`, and C6.4a fills in; **Send to chat** reuses
`STUDIO_CHAT_LINK.sendToChat`:

```ts
// 0.5.0 (C6) The chat makes pictures, clips and speech
export const MEDIA_TOOL_WORDS = {
  makeIt: "Make it",
  dont: "Don't",
  group: "Pictures and speech",
  groupHint: "Lets the model make a picture, a video clip or a voice clip on this computer. Every request asks you first, except in Full access.",
  making: { picture: "Making a picture", clip: "Making a video clip", voice: "Making a voice clip" },
  waitsForReply: "Waits for the reply to finish, then starts",
  about: (time: string) => `about ${time}`,
  notMade: (reason: string) => `It wasn't made. ${reason}`,
  stopped: "It was stopped before it was ready.",
  deleted: { studio: "This was deleted in Studio.", voice: "This was deleted in Voice." },
  openStudio: "Open in Studio",
  openVoice: "Open in Voice",
  addInStudio: "Open Studio",
};
```

### 5.7 Screens

Preview screens `c6-tools` (C6.4b: a chat opened with `&tools=media`, the **Tools for this chat** button
pressed), `c6-approval` (C6.4b), `c6-making`, `c6-done`, `c6-failed` (C6.4a), `c6-video` (C6.5), `c6-voice`
(C6.6b) and, only if C6.9 is ever built, `c6-cloud`,
at 1200x800, 1024x768 and 720x480, light and dark, with `--strict`. At 720x480 the thumbnail is at most
160 px high, the buttons wrap under it, the approval card's two buttons stay on one row, and the Tools
panel scrolls. The approval screen uses a new `?agent=picture` reply in `e2e/preview/mock/chats.ts` (C6.4b
writes it up in `e2e/preview/README.md`); the other screens use a mock chat holding the three tools' calls,
which C6.4a, C6.5 and C6.6b fill in turn and C6.7 writes up. C6.3 and C6.6 change only the call card's name
and icon above the run card, so they shoot nothing themselves: C6.7 shoots `c6-done` and `c6-voice` again
with every C6 task in and checks the names "Make a picture" and "Make a voice clip".

### 5.8 Tests

- Policy (C6.2): `make_media_asks_in_ask_first_and_allow_all`, `no_grant_covers_make_media`,
  `full_access_runs_a_local_make_media_without_a_card`, `full_access_still_asks_for_a_cloud_make_media`
  (the second wall), `a_hard_limit_still_refuses_make_media`.
- Server (C6.3): `make_picture_returns_before_the_run_starts` (the fake lease holds the card for 60
  seconds; the call returns in under one), `each_call_makes_its_own_run` (in place of the kit's
  `the_same_call_id_makes_one_run`, see §9), `no_local_picture_model_gives_the_sentence_and_no_run`,
  `a_cloud_choice_in_studio_is_never_used`, `the_card_preview_names_the_model_place_and_time`,
  `a_refused_card_starts_nothing` (describe has no side effects), `call_rechecks_the_model_before_starting`,
  `a_fourth_unfinished_run_is_refused`, `the_started_line_names_the_run`; in `tool_catalog.rs`,
  `media_tools_are_in_the_catalog_and_off_for_a_new_chat` and the agreed shapes.
  `e2e/m13_chat_media.py` (new) drives `e2e/scripted_agent.py` and `e2e/fake_sd/sd-cli`: card, **Make it**,
  the tool answers, the card shows the picture. It runs only on Linux (tauri-driver); this Mac and CI do
  not run it ([design.md, "Other risks"](../design.md#other-risks)).
- C6.5: `make_clip_uses_the_video_model_and_its_estimate`, `make_clip_returns_at_once`,
  `seconds_outside_2_to_10_are_refused`, `no_local_video_model_gives_the_sentence_and_no_run`; in
  `MediaRunCard.test.tsx`, `it("shows the video's first frame, its length and Open in Studio")`.
- C6.6: `only_saved_voices_by_name`, `make_voice_clip_returns_at_once`, `an_unknown_voice_lists_the_names`,
  `a_built_in_voice_name_is_refused`, `no_cloning_read_aloud_model_gives_the_settings_sentence`,
  `the_voice_clip_line_names_the_clip`.
- Webview: `MediaRunCard.test.tsx` (C6.4a: `it("shows the waiting line, then the picture")`,
  `it("follows only its own run's progress")`, `it("shows Studio's reason when the run fails")`,
  `it("finds its run again from the stored result after a restart")`,
  `it("Open in Studio opens the viewer on the picture")`, `it("clicking the picture opens it in Studio's viewer")`,
  `it("Send to chat puts the picture in the message box")`; C6.6b: `it("plays a finished voice clip")`);
  `src/lib/toolNames.test.ts` passes with the three names (it needs a name for every catalog entry, so C6.3
  and C6.6 add theirs with their entries); C6.4b: `ApprovalCard.test.tsx`
  `it("a make_picture card says Make it and Don't")`, `ToolsPanel.test.tsx`
  `it("names the Pictures and speech group and explains it in one line")`, `talk.test.ts`
  `it("a make_picture card is not answered by a spoken yes")`, and `ApprovalCard.test.tsx`
  `it("offers no Allow for this chat for make_picture")`, a pin that passes today (once-only cards hide both
  chat-wide buttons) and must keep passing.

### 5.9 What this Mac cannot check, and the owner's steps

This Mac can run the unit tests, the preview screens and a small local picture model in a dev build pointed
at a throwaway data folder. It cannot show the real contention on the PC's 16 GB card with a 14B chat
model. Owner, on the PC: (1) turn on *Pictures and speech* in a chat with a 14B model and FLUX.2 Klein
installed; ask for a picture in Ask first, press **Make it**, check the reply goes on and the picture
appears, then the chat model loads again; (2) the same in Allow all (a card still shows) and in Full access
(no card); (3) with Talk on, say "yes" at the card and check nothing happens; (4) ask for a voice clip with
a saved voice and play it in the card; (5) on the Mac, steps 1 and 4.

### 5.10 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| C6.2 the MakeMedia rule | T4 critical-builder, T4 read | M | 4.5 | - | yes |
| C6.3 `make_picture` and the server | T4 critical-builder, T4 read | L | 7 | C6.2 (E7.4 outside) | yes |
| C6.4a the run card and `studio_run` | T2 builder | M | 2.5 | C6.4b (the preview chat mock) | yes |
| C6.4b Make it / Don't on the card, the Tools panel group | T2 builder | M | 2.5 | - (A8.1, A8.2, B5.1, B3.3, B2.2, E1.2 outside) | yes |
| C6.5 `make_clip` and the video view | T3 heavy-builder | M | 3 | C6.3, C6.4a | yes |
| C6.6 `make_voice_clip` | T3 heavy-builder | M | 3 | C6.5 | yes |
| C6.6b the voice card and `voice_clip` | T3 heavy-builder | M | 3 | C6.4a, C6.5 (C11.10 outside) | yes |
| C6.7 docs, and `c6-done` and `c6-voice` shot again | T1 small-task | S | 1 | C6.4a, C6.4b, C6.6, C6.6b (C12.2b outside: SECURITY.md; C12.2c outside: the preview README; B18.3, C2.3 outside: SPEC.md) | yes |
| C6.9 cloud runs from the chat | T4 critical-builder, T4 read | M | 4.5 | C6.6, C6.6b, C6.7 (C11.8b outside: SECURITY.md, left out if never built) | no, OD-26 (not built) |

Longest chain C6.2 4.5 h, C6.3 7 h, C6.5 3 h, C6.6 3 h, C6.7 1 h = 18.5 h; item time 22.2 h. Not skipped.
(C6.4b grew to M with the Tools panel group; C6.4b and C6.4a together are 5 h, under C6.2 and C6.3's
11.5 h, so the chain does not change.)

## 6. C11. Voice memos, voice names, MP3 and highlighting

### 6.1 What the person gets

Kokoro voices read as names ("Heart · American English, female"). A tip about voice names shows the first
time a model that clones is chosen. A WhatsApp voice note (Opus) works in *Make a voice* and in the chat's
*Turn into text*. A reply can be **saved as a clip** from where it is read aloud, and the sentence being read
is highlighted. Each suggested voice model can play a sample once downloaded. Search finds a speech part
whose file is not named "mmproj". A clip being made can be played from its first finished piece. With the
owner's yes: iPhone memos (M4A) and smaller clip files.

### 6.2 Today

- An M4A file is refused; Symphonia is built without AAC (`crates/voice/src/decode.rs:7-9`,
  `Cargo.toml:157-165`); the chat path decodes in memory (`decode_bytes`, `decode.rs:183`; used by
  `src-tauri/src/dictate/transcribe.rs:214-225`), not through a temporary file as the kit says.
- Opus is refused with its own words (`src-tauri/src/voice/errors.rs:223-227`, used at
  `src-tauri/src/voice/voices.rs:571`). The kinds offered are `src/components/voice/MakeVoice.tsx:69` and
  `src/components/AudioChip.tsx:14`.
- `voiceWords` renames only "default" (`src/components/voice/VoicePicker.tsx:46-48`).
- The name hint shows only with two or more voices (`src/components/voice/Composer.tsx:186-197`).
- Read aloud has one button, no menu (`src/components/ReadAloudButton.tsx`, used at
  `src/components/MessageItem.tsx:480`, its note at `:496`); there is no toast in the app. Its speed is a
  playback setting, never sent to the engine (`src-tauri/src/voice/prefs.rs:42`), and clips have no speed.
- A clip plays only once it is done, stopped or failed (`src/components/voice/ClipCard.tsx:274`); while it is
  made its pieces live in memory in the job (`src-tauri/src/voice/clips.rs:944-1024`).
- Search reads only files named "mmproj" (`src-tauri/src/voice/search.rs:4-8`, `:285`;
  `crates/models/src/hf.rs:1380`).
- Save as accepts only `.wav` (`src-tauri/src/voice/clips.rs:1359-1387`, through
  `src-tauri/src/artifacts.rs:630`).
- The objc2 crates in the workspace are `objc2`, `block2`, foundation, core-foundation, core-graphics,
  app-kit and screen-capture-kit (`Cargo.toml:149-155`); `objc2-av-foundation`, `objc2-core-audio-types`
  and `objc2-core-media` 0.3.2 are in the local cargo cache, `objc2-audio-toolbox` is not. The `windows`
  0.62 crate is a dependency of both `src-tauri/Cargo.toml:97` and `crates/tools/Cargo.toml:58`.
- There is no `--accent-soft` colour (`src/styles.css:22-24`, `:52-53`).

### 6.3 Voice names (C11.1)

`src/lib/voiceNames.ts` (new): `kokoroVoiceName(id)` reads `<language><sex>_<name>` with a strict pattern
(language letters a, b, e, f, h, i, j, p, z; sex f or m; name in lower-case letters) and gives
`<Name> · <language>, <sex>` from words; anything else is `null`. `voiceWords(name, family?)` calls it
when the model's family is `"kokoro"` and falls back to the id. No backend change. Clip cards keep the label
stored with each clip (a known limit).

### 6.4 The name tip (C11.2)

`voiceNamesHintClosed: bool` joins `VoicePrefs` (`#[serde(default)]`) and its patch; the hand-written
`Debug` (`src-tauri/src/voice/prefs.rs:101-115`) lists it (the same trap A8.2 meets, see
[design.md, "Where the planning notes are wrong"](../design.md#where-the-planning-notes-are-wrong-about-todays-code-and-the-fix-used-here)).
The Composer shows the tip when the model clones, fewer than two voice names exist (two or more already
get today's tip) and the flag is off; a close button saves the flag through `voice_set_prefs`. The
contract types, `contract_tests.rs` sample, `src/components/voice/types.ts` and the preview prefs
(`src/components/voice/testing/fixtures.ts:196`) follow.

### 6.5 `crates/osmedia` (C11.3) and phone memos (C11.3-memos)

**C11.3, built now.** A new workspace crate `crates/osmedia`, with no decoder and no platform code yet:

- `Pcm { rate: u32, channels: u16, samples: Vec<f32> }` (interleaved) and
  `OsMediaError { NotOnThisSystem, Unreadable, TooLong, TooBig, Failed }`, with plain words and no path or
  system message inside.
- `sniff::is_mp4_audio(head: &[u8]) -> bool`: an `ftyp` box at byte 4 with an audio brand
  (`M4A `, `M4B `, `mp42`, `isom`, `iso2`, `3gp4`…). Pure, tested on every system.
- A `fake` module behind `cfg(any(test, feature = "fake"))` for the app's tests.
- The crate documentation records the platform choice its users follow: on macOS, the AudioToolbox C
  functions through a small hand-written `extern "C"` block plus `objc2-core-audio-types` for its structs,
  and AVFoundation through `objc2-av-foundation` and `objc2-core-media` (the same objc2 family Tauri uses,
  all in the local cache); on Windows, Media Foundation through the `windows` 0.62 crate the app already
  uses (features `Win32_Media_MediaFoundation`, `Win32_System_Com`, `Win32_UI_Shell`). Each task after it adds
  only the platform dependency it uses, with `cargo deny check` and `python3 scripts/notices.py`.
- Studio's C13.2 builds its MP4 writer in this crate (cross-area, §11).

The kit made this sub-task T3 with a T4 read, and both halves keep that: the skeleton has no unsafe code
and no decoder, but it fixes the binding choice that C11.3-memos, C11.6 and Studio's C13.2 build on.

**C11.3-memos, after the owner's yes on OD-16a.**

- `osmedia::decode_mp4_audio(bytes: &[u8], max_seconds: f64) -> Result<Pcm, OsMediaError>`, in memory, so
  the chat path writes nothing to disk. macOS: `AudioFileOpenWithCallbacks` over the buffer,
  `ExtAudioFileWrapAudioFileID`, client format 32-bit float at the source rate, `ExtAudioFileRead` in
  blocks, stop at `max_seconds`, dispose and close on every path. Windows: `SHCreateMemStream`,
  `MFCreateMFByteStreamOnStream`, `MFCreateSourceReaderFromByteStream`, output `MFAudioFormat_Float`,
  `ReadSample` until `max_seconds`, COM set up on the decode thread. Other systems: `NotOnThisSystem`.
- `crates/voice` (behind a feature `os-decoders`, on in the app) routes by `sniff::is_mp4_audio`, never by
  the name, in `decode_file`, `decode_bytes` and C12.1's stream; size before reading, the seconds stop and
  "a panic is a broken file" hold for both paths; rubato still changes the rate.
- The fixture is made on this Mac with no voice in it: a 3-second tone written as WAV, turned into
  `crates/osmedia/tests/fixtures/tone.m4a` with `afconvert -f m4af -d aac`, committed. The owner's real
  iPhone memo is a hand check.
- The existing tests that pin the refusal (`decode.rs:1172` and `src-tauri/src/voice/voices_tests.rs:246`)
  are rewritten to the new behaviour, with a refusal test kept for a broken MP4 file.
- *Make a voice* shows the kinds of file it reads (`VOICE.make.kinds` and `notAudio`, `src/lib/words.ts:3534-3551`,
  rendered at `src/components/voice/MakeVoice.tsx:564` and `:570`); they name M4A, the pins in
  `src/lib/words.test.ts` change with them, and the screen `c11-memo` (an iPhone memo chosen in the first
  step) is shot at the three sizes, light and dark.
- The decoders run in the app's process, as every app that previews audio does. If the T4 read wants them
  in a worker process (the PDF worker pattern), that is one more task.

### 6.6 Opus voice notes (C11.4)

- Symphonia's Ogg reader (on today) yields the Opus packets and the `OpusHead`, with `pre_skip` as the
  track's delay (Symphonia 0.6's Ogg Opus mapping). The decoder the app ships is **pure Rust**, so nothing
  needs CMake or a C compiler: the kit's first choice, libopus through the `opus` crate over
  `audiopus_sys`, builds libopus's C source with CMake on Windows (its build script tries pkg-config on
  Unix only, then a `LIBOPUS_LIB_DIR` or `OPUS_LIB_DIR` the developer sets, then CMake), the owner's PC has
  no CMake (the kit's build-environment notes, section 0: nothing is compiled from C there), and no workflow
  installs it. Order of choice:
  1. `opus-decoder` (MIT OR Apache-2.0; its authors say it has no unsafe code and no C, decodes raw
     packets, and passes the RFC 8251 test vectors), with Symphonia keeping the container part;
  2. `ruopus` or `opus-rs` if the first fails a test here;
  3. none passes: C11.4 stops and reports BLOCKED, and Opus stays refused until the owner answers §12
     question 6 (libopus in C, with CMake on the PC and on CI's Windows image, which are the owner's steps).

  Those claims are the crates' own: the builder checks the licence with `cargo deny check` (a crate whose
  licence `deny.toml` does not already allow is not chosen; `deny.toml` does not change), that the crate's
  build script compiles no C, that it builds for the three CI targets, and that
  `opus_matches_libopus_within_one_per_cent` passes. The choice and the reason go in the `opus.rs` comment,
  and C11.11 names it in the CHANGELOG.
- The reference is libopus itself in its pure-Rust translation, `unsafe-libopus` (BSD-3-Clause, a
  translation of libopus 1.3.1), as a **dev-dependency** of `crates/voice` only: the tests encode a few
  seconds of tone with it, page them with a small test-only Ogg writer, decode them with both, and require
  the same length and energy within one per cent. It is never shipped; `scripts/notices.py` lists only
  normal dependencies (`scripts/notices.py:68-78`), so the notices gain the shipped decoder only. (This Mac's
  `afconvert` cannot write Ogg Opus, so no committed fixture is made with it.)
- 48 kHz output, `pre_skip` removed, output gain applied, channel mapping family 0 or 1 with at most two
  channels (more is "can't be read"), then the existing mono and resampling path and every existing limit.
- `crates/voice/src/opus.rs` (new); `decode.rs` routes the Opus codec type there; the words in
  `errors.rs:223-227` and the branch at `voices.rs:571` change (an Opus file is read; a damaged one gets
  the generic sentence); `.opus` joins `MakeVoice.tsx:69` and `AudioChip.tsx:14`. The test that pins the
  Opus refusal (`src-tauri/src/voice/voices_tests.rs:218`) changes with the behaviour this item adds: it
  now proves an Opus note is read, and a new test keeps the refusal for a damaged Ogg file.
- *Make a voice*'s words change with it, so this is a visible change: `VOICE.make.kinds`, `notAudio` and
  `notOpus` (`src/lib/words.ts:3534-3551`; `notOpus` is pinned at `src/lib/words.test.ts:1749` and shown
  from `src/components/voice/MakeVoice.tsx:115`) name Opus or go, and the pins change with the words. Screen
  `c11-opus` (a voice note chosen in the first step) at the three sizes, light and dark.
- Test files are made inside the tests (above). The owner's real WhatsApp note is a hand check.
- `crates/voice/fuzz/` (new cargo-fuzz crate with its own `[workspace]`) holds
  `fuzz_targets/opus_decode.rs`; it runs 10 minutes on this Mac if a nightly toolchain is installed,
  otherwise on the owner's PC before the PR leaves draft.
- New dependency: say why, `cargo deny check`, `python3 scripts/notices.py` (the decoder crate's own licence
  text goes into THIRD-PARTY-NOTICES.md; `third_party/licenses/` is for bundled C parts and does not
  change). The documents that describe this code change in the same task: SECURITY.md ("Your recordings
  are untrusted input" near :776 and "Attached audio files are untrusted input" near :838 name Opus and the
  decoder; the phrase `docs_test.py` checks, "MP3, WAV, FLAC or Ogg Vorbis", stays true with Opus beside
  it), ARCHITECTURE.md (7.11 near :582, which says Opus has no decoder here; 7.12 near :598; the 13.1 rows
  near :1171-1172; the `voice` crate row at :250, which names its dependencies), and `scripts/docs_test.py`,
  whose list of `crates/voice`'s dependencies (`:1203-1206`: rubato, symphonia, unicode-normalization)
  gains the decoder, with a check for the Opus words. That updates a pinned fact; nothing is loosened.
  CHANGELOG.md and README.md are C11.11's.

### 6.7 Save as clip (C11.5)

- A small **Save as clip** button beside the speaker on a finished reply (in `ReadAloudButton.tsx`, placed
  by `MessageItem.tsx` next to `ReadAloudButton`). The kit's "Read aloud menu" does not exist.
- It makes the same text Read aloud speaks (`sentenceList(speechText(markdown))`, joined) and calls
  `voice_clip_start` with the read-aloud model and voice from Voice's preferences. Over 20,000 characters it
  says so with the clip's own limit words. With no read-aloud model it says to choose one, with
  **Open Voice**.
- The answer shows in the note line under the reply (where Read aloud already speaks), not a toast:
  "Saved as a clip in Voice." with **Open Voice** (`openVoice`, `src/store/readAloud.ts:254`).
- Same voice, not the same speed: read-aloud speed is playback only and clips have none (§6.2).

### 6.8 Smaller clip files (C11.6, after OD-16b)

`crates/voice/src/encode.rs` (new) with `SaveFormat { Wav, M4a }` or `{ Wav, Mp3 }`, whichever the owner
chose. M4A through `osmedia::encode_aac` (macOS: `ExtAudioFileCreateWithURL` with AAC in an M4A file;
Windows: the Media Foundation sink writer with AAC), the label "Made with an AI voice" in the MP4 comment
tag. MP3 through LAME loaded as a separate library file next to the app (LGPL), the label in an ID3v2
comment frame; on the Mac that library must be signed with the app (an owner signing step).
`voice_clip_save_as` takes the extra extension (the shared check learns a list of extensions), the
refusal words list both, and ClipCard's save dialog offers both. Tests: the file carries the label; it
plays back through `decode_file` within 50 ms of the WAV's length.

### 6.9 Highlight the sentence being read (C11.7)

- `readAloud` gains `current: { key, index } | null`, set when a piece's sound starts and cleared on stop.
  The first piece is one sentence; later pieces may hold several (`src/store/readAloud.ts:61-63`), so the
  highlight covers the piece being spoken.
- `src/lib/speechHighlight.ts` (new): `findSentenceRange(root, text)` walks the rendered text nodes, matches
  after collapsing white space, and returns ranges or `null` (a table read as "Table." finds nothing).
- `MessageItem.tsx` sets `CSS.highlights.set("read-aloud", new Highlight(...ranges))` while its reply is the
  one being read; no API or no match means no highlight and no error.
- Style in `src/styles.css`: `::highlight(read-aloud)` with a background mixed from `--accent`
  (`color-mix(in srgb, var(--accent) 22%, transparent)`), checked for contrast in both themes.
- The preview's existing `&speak=hold` flag (`e2e/preview/mock/ipc.ts:201`) keeps a reply mid-reading, so the
  highlight can be shot with no new flag.

### 6.10 Samples (C11.8, C11.8b)

**Hear a sample** on each installed suggested model (`src/components/voice/SuggestedModels.tsx`): calls
`voice_speak` with a fixed sentence and `VoiceChoice::Default`, plays the WAV from memory, and keeps nothing;
**Stop** cancels (`voice_speak_cancel`). A model that needs the person's own voice shows no sample. While the
engine starts, the button says so. No backend change. C11.8b (a hosted sample before download) is not
built: OD-22's answer is no hosting.

### 6.11 Speech parts found by header (C11.9)

After listing a repository's files, `search.rs` also reads the first 64 KiB of each `.gguf` that is not a
chat backbone by its name and is under 4 GiB, at most four extra reads per repository, under the same
`READS_AT_ONCE` (`:47`) and rate-limit rules, and treats any whose header passes `voice::judge_mmproj` as a
speech part; a backbone header is skipped. The repository page pairs such a file like an mmproj.
ARCHITECTURE.md's bullet "Known limit: a speech part is found by its name on Hugging Face" (near :581) is
rewritten to say what search does now, with its check (`scripts/docs_test.py:1209-1214`). The README's known
limit (`README.md:61`) and the 0.5.0 CHANGELOG line are C11.11's (§6.18); the shipped 0.3.0 notes keep theirs
(`CHANGELOG.md:132`), as shipped notes do. The hosts, the client and the limits do not change, so
SECURITY.md does not either.

### 6.12 Play while making (C11.10)

- `voice_clip_piece_bytes(clip_id, index) -> bytes`: the WAV of one finished piece of a clip being made,
  with the AI label, served from memory: the job's pieces become shared (`Arc`) while it works, so nothing
  is copied or written. A piece not made yet, or a clip not being made, is refused with a new
  `voice_piece_not_ready` error.
- `ClipCard` shows the player while working once a piece is made; `Player.tsx` gains a live mode that
  decodes each piece with Web Audio and schedules them back to back (with the same pause the join puts
  between pieces), asking for the next when the clip's event says it is made. When the clip is done the
  queue plays to its end, then the card switches to the joined file as today.

### 6.13 Words

```ts
// 0.5.0 (C11.1) Kokoro voice names
export const VOICE_NAMES = {
  languages: { a: "American English", b: "British English", e: "Spanish", f: "French", h: "Hindi", i: "Italian", j: "Japanese", p: "Brazilian Portuguese", z: "Mandarin Chinese" },
  female: "female",
  male: "male",
  name: (voice: string, language: string, sex: string) => `${voice} · ${language}, ${sex}`,
};
// 0.5.0 (C11.2) The first-time name tip
export const VOICE_NAME_TIP = {
  text: "Tip: begin a line with a voice's name and a colon, as in \"Mira: Good morning.\", and that line is spoken in that voice.",
  close: "Close the tip",
};
// 0.5.0 (C11.5) Save a reply as a Voice clip
export const READ_ALOUD_CLIP = {
  save: "Save as clip",
  saved: "Saved as a clip in Voice.",
  openVoice: "Open Voice",
  noModel: "Choose a voice model in Voice first.",
};
// 0.5.0 (C11.8) Samples of installed voice models
export const VOICE_SAMPLE = {
  hear: "Hear a sample",
  stop: "Stop the sample",
  sentence: "Hello. This is how this voice sounds.",
};
```

Rust words: the Opus file words in `src-tauri/src/voice/errors.rs`, and `voice_piece_not_ready` ("That
part of the clip isn't made yet.").

### 6.14 Screens

`c11-names` (picker), `c11-tip` (Composer), `c11-saved` (the note under a reply), `c11-highlight`
(`&speak=hold`), `c11-sample` (a suggested model playing), `c11-live` (a working clip with its player),
`c11-opus` (C11.4: a voice note chosen in *Make a voice*) and, once their decisions allow them, `c11-memo`
(C11.3-memos), `c11-save` (C11.6) and `c11-sample-first` (C11.8b): 1200x800,
1024x768 and 720x480, light and dark, `--strict`. At 720x480 the long voice names wrap inside the picker row,
the tip's close button stays on its first line, and the two buttons under a reply stay on one row.

### 6.15 Tests

`voiceNames.test.ts` (`it("names every Kokoro voice in the fixture models")`, `it("af_heart is Heart · American English, female")`,
`it("an unknown id stays as it is")`); `Composer.test.tsx` (`it("shows the tip for a cloning model with no voices until it is closed")`);
the prefs round trip; `osmedia::sniff::tests::an_ftyp_audio_brand_is_mp4_audio`,
`…::an_mp3_with_an_ftyp_lookalike_name_is_not`; `voice::decode::tests::an_opus_note_is_read`,
`…::opus_matches_libopus_within_one_per_cent`, `…::the_limits_hold_for_opus`,
`…::a_damaged_ogg_says_it_cannot_be_read`, `…::more_than_two_channels_is_refused`,
`…::pre_skip_and_gain_are_applied`; in `docs_test.py`, `crates/voice`'s dependency list with the decoder
(C11.4) and the README's Opus and search words (C11.11); in `voices_tests.rs`,
`an_opus_note_makes_a_voice` (in place of the Opus refusal at `:218`) and `a_damaged_ogg_file_says_it_cannot_be_read`;
`ReadAloudButton.test.tsx` (`it("Save as clip starts a clip with the read-aloud voice")`,
`it("over 20,000 characters it says so and starts nothing")`); `speechHighlight.test.ts`
(`it("finds a sentence across bold and link nodes")`, `it("returns null for a table read as Table.")`);
`MessageItem.test.tsx` (`it("highlights the piece being read and clears it on stop")`);
`SuggestedModels` (`it("Hear a sample plays the default voice and keeps nothing")`);
`search_tests::a_speech_file_not_named_mmproj_gets_a_verdict`, `…::no_more_than_four_extra_reads`;
`clips_tests::a_piece_not_yet_made_is_refused`, `…::a_finished_piece_is_served_with_the_label`;
`ClipCard.test.tsx` (`it("shows the player while working once a piece is made")`); `Player.test.tsx`
(`it("queues pieces back to back")`). Gated: `osmedia::tests::decodes_the_tone_fixture` (macOS and Windows),
`voice::decode::tests::an_mp4_file_goes_to_the_system_decoder_by_its_bytes`,
`voice::encode::tests::the_smaller_file_carries_the_ai_label`.

### 6.16 What this Mac cannot check, and the owner's steps

This Mac runs everything but the Windows decoder paths and a real WhatsApp note. Owner: (1) PC and Mac:
send a WhatsApp voice note to yourself, drop it in *Make a voice*, then attach it in a chat and press
*Turn into text*; (2) read a long reply aloud and watch the highlight move, then press **Save as clip** and
open Voice; (3) start a 3,000-character clip and press Play after the first piece; (4) on the PC, run the
Opus fuzz target 10 minutes if this Mac could not; (5) after OD-16a: an iPhone memo in the same two places
on both computers; (6) after OD-16b: Save as in the smaller format and play it.

### 6.17 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| C11.1 voice names | T1 small-task | S | 1 | - | yes |
| C11.2 the name tip | T1 small-task | S | 1 | - (A8.2, B4.1 outside) | yes |
| C11.3 `crates/osmedia` skeleton | T3 heavy-builder, T4 read | M | 3 | - | yes |
| C11.4 Opus notes | T3 heavy-builder, T4 read | L | 5 | C11.3, C11.10 (C21.2, C12.1, E1.2 outside) | yes |
| C11.5 Save as clip | T2 builder | M | 2.5 | - (A3.2, A5, B3.3 outside) | yes |
| C11.7 highlight | T2 builder | M | 2.5 | C11.5 (E1.2, E1.3 outside) | yes |
| C11.8 Hear a sample | T2 builder | M | 2.5 | - | yes |
| C11.9 speech parts by header | T3 heavy-builder | M | 3 | - | yes |
| C11.10 play while making | T2 builder | M | 2.5 | C11.2 | yes |
| C11.11 docs: the C11 CHANGELOG entry and the README's Voice lines | T1 small-task | S | 1 | C11.1, C11.4, C11.7, C11.8, C11.9, C11.10 | yes |
| C11.3-memos M4A memos | T3 heavy-builder, T4 read | L | 5 | C11.3, C11.4 (C12.1, C21.7 outside) | no, OD-16a |
| C11.6 smaller clip files | T3 heavy-builder | L | 5 | C11.3, C11.10, C11.3-memos (left out if never built) (C21.4, C21.7 outside) | no, OD-16b |
| C11.8b sample before download | T2 builder | M | 2.5 | C11.8, C11.6 (SECURITY.md; left out if never built) | no, OD-22 (not built) |

Longest chain C11.2 1 h, C11.10 2.5 h, C11.4 5 h, C11.3-memos 5 h, C11.6 5 h = 18.5 h; item time 22.2 h.
Built now alone: C11.2, C11.10, C11.4, C11.11 = 9.5 h (11.4 h). Not skipped. C11.11 is not on the
waiting tasks' chain: C11.3-memos and C11.6 add their bullets to its entry when they are built, and
CHANGELOG.md and README.md are shared files that need no chaining.

C11.2 is T1 at the top of what T1 takes (a prefs field with a hand-written `Debug`, a contract sample and
the Composer tip, kept from the kit's T1). If the builder finds more, the task moves up one tier, as the
routing rules say. C11.2 is on the item's longest chain: as T2 S (1.5 h) the chain is 19 h (22.8 h), and
even as T2 M (2.5 h) it is 20 h, exactly 24.0 h, still not over the limit.

### 6.18 Docs (C11.11)

One CHANGELOG entry for C11 in the 0.5.0 part, in the 0.4.1 style, written once the built-now C11 tasks are
in: a bold title line per change under Added (Kokoro voice names; the voice-names tip; WhatsApp voice notes
in *Make a voice* and *Turn into text*, naming the decoder C11.4 chose; **Save as clip**; the highlight;
**Hear a sample**; speech parts found by their header; playing a clip while it is made), and honest Known
limits: names only for Kokoro voices; clip cards keep the voice label stored with each clip (§6.3); **Save
as clip** keeps the voice but not the speed (§6.7); the highlight covers the piece being read (§6.9);
iPhone memos stay refused until OD-16a; clips save as WAV only until OD-16b; no sample before download
(OD-22); what was tried on this Mac and what waits for the owner's PC. README.md: the Voice bullets (:61-63)
and the *Turn into text* paragraph (:69) name Opus, the voice names, **Save as clip**, the highlight and
**Hear a sample**, and the search bullet loses its "mmproj" known limit; the README check in
`scripts/docs_test.py` (`:1296-1297`, which asks for "Known limit" and "mmproj" today) is changed to the new
words, and a check that the *Make a voice* bullet names Opus is added (tests first). C11.4 and C11.9 write no
CHANGELOG or README line. When the owner says yes, C11.3-memos and C11.6 add their bullets to this entry
(if it does not exist yet, they write its heading as above).

## 7. C12. Turn a recording into text you can keep

### 7.1 What the person gets

Voice gets **Transcribe**: pick an audio file (MP3, WAV, FLAC, Ogg; Opus with C11.4; M4A with
C11.3-memos), watch the text arrive piece by piece with a bar and **Stop**, then **Save as text**, **Save
subtitles** (.srt or .vtt) or **Summarise this in a chat**. Up to 3 hours. Nothing is written until Save,
and the audio file is never copied.

### 7.2 Today

Limits are 10 minutes and 32 MiB, in pieces of at most 30 seconds cut at the quietest point
(`src-tauri/src/dictate/transcribe.rs:29-41`, `split` at `:129`); a file is read whole in memory
(`:214-225`); the engine answers plain text without times; the commands are `dictate_status`,
`dictate_download`, `dictate_remove`, `dictate_transcribe` and `dictate_cancel`
(`src-tauri/src/dictate/commands.rs`), with wrappers in `src/lib/dictate/api.ts` checked by
`src/lib/dictate/api.wire.test.ts`; dictation commands have no contract.json today. Voice is one view with
Get models as a full view from its top bar (`src/components/voice/VoiceView.tsx:124-160`,
`src/components/voice/TopBar.tsx:14-33`), not tabs, and the view stays mounted while the chat or Studio is
shown (VoiceView.tsx comment). Quitting asks first only for a running Studio job, decided in Rust: the run
handler (`src-tauri/src/lib.rs:788-803`) holds back the exit request and the main window's close when
`studio::quit::hold_back` says so (`src-tauri/src/studio/quit.rs:20-39`), and the page answers through
`QuitWhileMaking.tsx` and `studio_quit_now`, whose exit carries a code and is not asked again. Files dropped
on the window reach the page through `ipc.onDroppedPaths` (`src/lib/ipc.ts:558-563`), which *Make a voice*
uses only while its first step shows (`src/components/voice/MakeVoice.tsx:238-242`); Voice is shown when
`useStudio`'s view is `"voice"` (`src/components/voice/VoiceView.tsx:55`). A confirm dialog exists at
`src/components/studio/ConfirmDialog.tsx`.
The new-chat draft can be filled from outside the box (`editDraft(null, …)`, `src/store/drafts.ts:146`,
adopted by the new chat at `:194`).

### 7.3 Subtitles (C12.3)

`src-tauri/src/dictate/subtitles.rs` (new): `TimedText { start_ms, end_ms, text }`; `to_txt` (the texts,
one paragraph per piece), `to_srt` (cues numbered from 1, `HH:MM:SS,mmm`, lines wrapped at 42 characters on
word boundaries, at most two lines per cue; a piece that needs more is split into cues sharing its time
equally; a word over 42 characters is cut), `to_vtt` (`WEBVTT`, `HH:MM:SS.mmm`). Empty pieces make no cue.

### 7.4 Reading a file in pieces (C12.1)

- `voice::decode::decode_file_stream(path, max_bytes, max_seconds, on_block)`: the same checks as
  `decode_file` (a regular file opened once, its size before reading), handing mono blocks at
  `REFERENCE_RATE` to `on_block` instead of collecting them. `decode_file` and `decode_bytes` become
  collectors over the same loop, so their behaviour and tests do not change. Memory stays near one block.
- `src-tauri/src/dictate/file.rs` (new): keeps about 35 seconds of sound, runs `split` on it, sends the
  first piece to the engine (one piece per call, so each can be reported), drops its samples and goes on;
  at the end the rest is split. Silent pieces keep their time but make no text. Cue times are the real
  piece ranges (at most 30 seconds, cut at quiet points), not fixed 30-second steps.
- `dictate_transcribe_file(path, request_id, on_event: Channel<TranscribeEvent>) -> TranscriptDto`: the path
  must be absolute, a regular file, outside the app's folders (`permissions::forbidden_for_tools`), at
  most 2 GiB (read as a stream) and at most `MAX_FILE_SECONDS = 3 * 60 * 60` of sound. Events:
  `{ kind: "piece", index, about_total, start_ms, end_ms, text }` and `{ kind: "progress", done_ms, total_ms }`
  (`about_total` and `total_ms` only when the header gives a length). `dictate_cancel(request_id)` stops it
  and the text so far is returned. One file at a time; a second gets "A recording is already being
  transcribed." It does not hold Voice's decode turn for its whole length.
- `dictate_save_transcript(path, format: "txt" | "srt" | "vtt", pieces) -> ()`: the shared save check
  (`artifacts::export_target`, `src-tauri/src/artifacts.rs:630`, with the app's folders forbidden), written
  to a `.partial` beside the target, then renamed.
- Both commands in every place: `only_main_window`, `commands.list`, `capabilities/main.json`,
  `generate_handler!`, `src/lib/dictate/api.ts` and `types.ts` with `api.wire.test.ts`, the
  `DICTATE_COMMANDS` test list in `dictate/commands.rs`, a case in `src/lib/ipc.test.ts` and in
  `e2e/preview/mock/ipc.ts`. The wire test's count of `dictate_` commands
  (`src/lib/dictate/api.wire.test.ts:19`) goes from 5 to 7.
- **No contract.json, on purpose.** START-HERE's checklist puts "Voice and speech commands" in
  `src/components/voice/contract.json`, but that contract is Voice's alone: its test requires the contract's
  commands to equal `VOICE_COMMANDS` and reads only the voice command files
  (`src-tauri/src/voice/contract_tests.rs:972-1001`), and the five `dictate_` commands are in no contract
  today. Adding them there would break that test or mix two areas. Dictation keeps its own checks: the wire
  test, `DICTATE_COMMANDS`, and a new Rust test,
  `dictate::commands::tests::the_transcript_shapes_have_the_webview_keys`, that serialises `TranscriptDto` and
  both `TranscribeEvent` kinds and compares their camelCase keys with `src/lib/dictate/types.ts` (the part a
  contract would have checked). §9 records the exception.

### 7.5 The page (C12.2, C12.2b, C12.2c)

- **C12.2.** A **Transcribe** button in Voice's top bar opens a full view, as Get models does; the voice
  store gets `fullView: null | "transcribe"` (opening one closes Get models; C21.5b adds `"books"`, §8.8).
  The page
  (`src/components/voice/Transcribe.tsx`, new; state in `src/store/transcribe.ts`, new, memory only):
  **Choose a recording…** (the dialog plugin, filters from `AUDIO_EXTENSIONS`, `AudioChip.tsx:14`, so C11.4's
  `.opus` reaches it) with "Or drop a recording here." beside it: a file dropped on the window while this
  view is open and Voice is shown goes the same way, through `ipc.onDroppedPaths` as *Make a voice* takes
  drops (§7.2); only the first path is taken, and a file whose extension is not in `AUDIO_EXTENSIONS` gets
  `TRANSCRIBE.notAudio` (the command checks the path either way). Then the file name and length, "Piece 3 of
  about 41" with a bar and **Stop**, then the text in rows with a start time. The transcript lives in memory
  while the app runs, so leaving the page or Voice loses nothing; choosing another file or **Clear** with an
  unsaved transcript asks "Throw away this transcript?" (Studio's `ConfirmDialog`). Quitting is C12.2c. The
  preview gets a `&transcribe=hold` flag (in `e2e/preview/mock/ipc.ts`, written up in
  `e2e/preview/README.md`) that keeps a file half way for the working screen, and drops go through the
  preview's existing `__preview.dropFiles(paths)` (`e2e/preview/mock/ipc.ts:1402`). M4A recordings work here
  once C11.3-memos is built (OD-16a), with no change to this page.
- **C12.2b.** **Save as text** and **Save subtitles** (a menu: SubRip or WebVTT) open the save dialog next to
  the recording and call `dictate_save_transcript`; the page then marks the transcript saved.
  **Summarise this in a chat** opens a new chat with the transcript attached as `<recording> transcript.txt`
  and "Summarise this recording." in the box, not sent: through the new-chat draft (`editDraft(null, …)`),
  so nothing leaves until the person presses Send. SECURITY.md gains the Transcribe paragraph (what is read,
  that nothing is written until Save, the 3-hour and 2 GiB limits, the app folders refused).
- **C12.2c. Quitting asks first.** The kit's "quitting with an unsaved transcript asks first" is built, in
  Rust beside Studio's question, because the page cannot stop a quit by itself:
  - `src-tauri/src/dictate/quit.rs` (new): a `QuitHold` (an `AtomicBool`) in managed state, managed next to
    `dictate::transcribe::Cancels` (`src-tauri/src/lib.rs:627`); a pure
    `ask_before_quit(held, exit_code) -> bool` (true only when held and the exit has no code, as
    `studio::quit::ask_before_quit` is for Studio, `quit.rs:20-22`); and `hold_back(app, exit_code)`, which
    sends `transcribe-quit-requested` to the main window and returns true, or returns false if nothing
    could be sent (quitting then goes ahead).
  - The run handler asks it before Studio's, in both guards (`src-tauri/src/lib.rs:793` and `:800`):
    `dictate::quit::hold_back(handle, code) || studio::quit::hold_back(handle, code)`.
  - Commands, each with `only_main_window` and in every place (`commands.list`, `capabilities/main.json`,
    `generate_handler!`, `src/lib/dictate/api.ts`, the wire test, now 9 commands, `DICTATE_COMMANDS`,
    `src/lib/ipc.test.ts`, `e2e/preview/mock/ipc.ts`; no contract.json, as above): `dictate_hold_quit(hold)`
    and `dictate_quit_now()`. *Quit now* lets go of the hold, then quits as a fresh request would: if
    `studio::quit::hold_back(app, None)` asks because a local Studio job works, Studio's question comes next;
    otherwise `app.exit(0)`, whose code is never asked again. So the transcript question never comes twice
    and Studio's is never skipped.
  - The transcribe store calls `dictate_hold_quit(true)` while pieces are unsaved or a recording is being
    read, `false` when they are saved or cleared, and `false` once when the store starts, so a reloaded page
    leaves no stale hold.
  - `src/components/voice/QuitWithTranscript.tsx` (new), mounted in `VoiceView.tsx` (mounted once Voice was
    opened, and a transcript exists only after that), listens for the event and asks with **Keep it** and
    **Quit and throw it away**, with the working line while a recording is being read. Voice's view is
    hidden, not unmounted, while the chat or Studio is shown (`src/App.tsx:426-432`), so the question is an
    `AlertDialog` with a `Portal`, as Studio's `ConfirmDialog` is (`src/components/studio/ConfirmDialog.tsx:27-28`),
    and shows over whichever view is in front. The preview gets
    `__preview.requestQuit()` to raise the event, written up in `e2e/preview/README.md`.

### 7.6 Words

```ts
// 0.5.0 (C12) Transcribe a recording
export const TRANSCRIBE = {
  open: "Transcribe",
  title: "Transcribe a recording",
  empty: "Pick a recording to turn its speech into text. Nothing is saved until you press Save.",
  choose: "Choose a recording…",
  drop: "Or drop a recording here.",
  notAudio: "That file isn't a recording this page can read.",
  piece: (i: number, about: number | null) => (about ? `Piece ${i} of about ${about}` : `Piece ${i}`),
  stop: "Stop",
  stopped: "Stopped. The text so far is below.",
  timing: "Subtitle times follow the pieces the recording was read in, up to 30 seconds each.",
  saveText: "Save as text",
  saveSubtitles: "Save subtitles",
  srt: "SubRip (.srt)",
  vtt: "WebVTT (.vtt)",
  saved: (name: string) => `Saved as ${name}.`,
  summarise: "Summarise this in a chat",
  summarisePrompt: "Summarise this recording.",
  clear: "Clear",
  throwAway: { title: "Throw away this transcript?", body: "It isn't saved anywhere. Save it first to keep it.", confirm: "Throw it away", cancel: "Keep it" },
  // C12.2c
  quit: {
    title: "Quit and throw away the transcript?",
    body: "The transcript isn't saved anywhere. Save it first to keep it.",
    working: "A recording is being turned into text. Quitting stops it and throws away the text so far.",
    keep: "Keep it",
    quit: "Quit and throw it away",
  },
};
```

Rust words in `src-tauri/src/dictate/errors.rs`: longer than 3 hours, bigger than 2 GiB, a file in the app's
folders, already transcribing.

### 7.7 Screens

`c12-empty` (with the drop line), `c12-working`, `c12-done`, `c12-throw-away` (C12.2 and C12.2b) and
`c12-quit` (C12.2c: a transcript on the page, then `__preview.requestQuit()`): 1200x800, 1024x768, 720x480,
light and dark, `--strict`. At 720x480 the time column is five characters wide, the three action buttons
wrap, Stop stays beside the bar, and the quit question's two buttons stay on one row.

### 7.8 Tests

`dictate::subtitles::tests::srt_times_and_numbering`, `…::lines_wrap_at_42_and_two_per_cue`,
`…::a_long_piece_splits_into_equal_time_cues`, `…::vtt_has_its_header_and_dot_times`,
`…::empty_pieces_make_no_cue`; `voice::decode::tests::the_stream_gives_the_same_sound_as_decode_file`,
`…::the_stream_stops_at_its_seconds`; `dictate::file::tests::pieces_are_reported_in_order_with_their_times`,
`…::a_file_over_three_hours_is_refused`, `…::a_file_in_the_app_folders_is_refused`,
`…::transcribing_writes_nothing`, `…::cancel_returns_the_text_so_far`, `…::a_second_file_waits_its_turn`;
`dictate::commands::tests::save_transcript_refuses_the_app_folders`, `…::save_transcript_leaves_no_partial`,
`…::the_transcript_shapes_have_the_webview_keys`; `Transcribe.test.tsx`
(`it("shows pieces as they arrive and Stop ends it")`, `it("asks before throwing away an unsaved transcript")`,
`it("keeps the transcript when you leave Voice and come back")`, `it("takes a recording dropped on the page")`,
`it("Summarise fills the new chat box and sends nothing")`); `transcribe.test.ts`
(`it("keeps pieces in order as events arrive")`, `it("Stop keeps the pieces made so far")`, and for C12.2c
`it("holds quitting while a transcript is unsaved or being made")`,
`it("lets go once the transcript is saved or cleared")`, `it("lets go when the store starts")`);
`dictate::quit::tests::asks_only_while_held_and_without_an_exit_code`, `…::quit_now_lets_go_of_the_hold`;
`QuitWithTranscript.test.tsx` (`it("asks when the backend holds a quit back")`,
`it("Quit and throw it away lets go and quits")`, `it("Keep it closes the question and keeps the transcript")`,
`it("shows the question while Voice is hidden behind the chat")`).

### 7.9 What this Mac cannot check, and the owner's steps

This Mac can transcribe test files with the dictation model in a dev build pointed at a throwaway folder.
Owner, on the PC: (1) transcribe a 2-hour recording and note the time it took; (2) Stop half way and save
what was made as text; (3) save subtitles and open them in a video player next to the recording;
(4) Summarise this in a chat and check nothing was sent before Send; (5) with an unsaved transcript, quit
from the menu, with the keyboard and by closing the window: each asks, **Keep it** keeps the transcript,
**Quit and throw it away** quits; then start a picture in Studio as well and quit: the transcript question
comes first, then Studio's; (6) on the Mac, steps 1, 3 and 5 with a shorter file.

### 7.10 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| C12.3 subtitles | T1 small-task | S | 1 | - | yes |
| C12.1 reading a file in pieces | T3 heavy-builder | L | 5 | C12.3 | yes |
| C12.2 the Transcribe page | T2 builder | M | 2.5 | C12.1 (C6.4b outside: the preview README) | yes |
| C12.2b Save, Summarise, SECURITY.md | T2 builder | M | 2.5 | C12.2 (C11.4 outside) | yes |
| C12.2c quitting with an unsaved transcript asks first | T2 builder | M | 2.5 | C12.2b | yes |

Longest chain C12.3 1 h, C12.1 5 h, C12.2 2.5 h, C12.2b 2.5 h, C12.2c 2.5 h = 13.5 h; item time 16.2 h.
Not skipped. C12.2c is T2 because the kit gave the quit question to its T2 C12.2; the Rust part copies
Studio's existing pattern and changes no permission or data.

## 8. C21. Long documents read aloud

### 8.1 What the person gets

Voice gets **Read a document**: open a PDF, EPUB, `.txt` or `.md` file; see its chapters with their
length, the minutes of speech and, once measured, the time to make them on this computer; untick or rename
chapters; pick the model and voice; add **Say it this way** words; **Start**. Chapters are spoken in the
background, one part at a time, with progress; **Pause** and **Resume** work; quitting and reopening carries
on. When it is all done a system notice says "Your audiobook is ready". **Export** writes one WAV per chapter,
each with the AI label, into a new folder named after the document.

### 8.2 Today

A clip holds at most 20,000 characters (`MAX_CLIP_CHARS`, `src-tauri/src/voice/clips.rs:94`), so a long
chapter cannot be one clip as the kit suggests; clips have no speed (§6.2), so the kit's "pick the speed"
cannot be offered; `voice_clips` rows keep the text, the length in seconds and the file but no finish time
(`crates/store/src/schema.rs:615-642`), so the time to make a part is measured by the job itself. PDF
text runs in a worker with a memory cap and timeout (`crates/tools/src/pdf.rs:82`, `:115`; dispatch at
`src-tauri/src/main.rs:13-28`, which passes the PDF worker only the path); `pdf-extract` re-exports `lopdf`, so the
outline is reachable without a new dependency. `zip` is in `crates/tools` already; `quick-xml` 0.42 is in the
lock through `crates/browser/Cargo.toml:49`; `dom_query` is a workspace dependency (`Cargo.toml:122-126`).
Notices carry constant words only (`src-tauri/src/attention.rs:31-45`). C2.1 adds a folder check and a
file-name helper beside `export_target` (tasks-all C2.1).

### 8.3 Chapters (C21.2, C21.2p)

`crates/tools/src/chapters.rs` (new), pure and fuzzable: `Chapter { title, text }`; `ChapterError`, a plain
enum that names which limit or fault and its number, with no words a person reads (the project keeps Rust
error words in `errors.rs` files, so C21.5a gives each variant its sentence in
`src-tauri/src/voice/errors.rs`, §8.9); and the limits: 64 MiB per file, 2 million characters per document,
300 chapters.

- **EPUB (C21.2).** `zip` reads the archive in memory; refuse more than 2,000 entries, any entry over
  16 MiB, a total over 256 MiB, or a ratio over 100, on the declared sizes and again while reading (a
  `take` limit, because declared sizes can lie). `META-INF/container.xml`, the OPF spine and the nav or NCX
  table of contents are read with `quick-xml` (no DTDs, no external entities). Each spine document becomes
  text with `dom_query` (block elements become paragraphs; script, style, images and hidden elements are
  dropped). Paths are resolved inside the book; one that climbs out is ignored. Chapters follow the table
  of contents, or the spine when there is none.
- **Text and Markdown (C21.2).** Chapters start at `#` headings, or at lines starting with "Chapter"; no
  heading at all is one chapter (or 20,000-character chunks past the limit, named "Part 1"…).
- **PDF (C21.2p).** The worker takes a mode: `--internal-pdf-worker <path> pages` prints JSON with each
  page's text (`extract_text_from_mem_by_pages`) and the outline (`Document::get_toc`), under the same
  memory cap and a 12 MiB output cap. Chapters follow the outline; without one, lines that look like
  headings; without those, 20 pages per chapter. `main.rs` passes the mode on.
- A fuzz target `crates/tools/fuzz/fuzz_targets/epub_chapters.rs` (new crate with its own `[workspace]`),
  run 10 minutes on this Mac with a nightly toolchain if present, else on the owner's PC.

### 8.4 Storage (C21.3, T4)

The next free schema step at the end of `MIGRATIONS` at build time adds three tables and changes none:

```sql
CREATE TABLE voice_books (
    id            TEXT    NOT NULL PRIMARY KEY,
    title         TEXT    NOT NULL,
    source_name   TEXT    NOT NULL,            -- the file's name only, never its folder
    model_id      TEXT    NOT NULL,
    voice_json    TEXT    NOT NULL CHECK (json_valid(voice_json)),
    pronunciations_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(pronunciations_json)),
    state         TEXT    NOT NULL CHECK (state IN ('waiting', 'speaking', 'paused', 'done')),
    spoken_chars  INTEGER NOT NULL DEFAULT 0,  -- for the time estimate on this computer
    spent_ms      INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT    NOT NULL
);
CREATE TABLE voice_book_chapters (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id  TEXT    NOT NULL REFERENCES voice_books(id) ON DELETE CASCADE,
    idx      INTEGER NOT NULL,
    title    TEXT    NOT NULL,
    state    TEXT    NOT NULL CHECK (state IN ('waiting', 'speaking', 'done', 'failed', 'skipped')),
    error_json TEXT  CHECK (error_json IS NULL OR json_valid(error_json)),
    text     TEXT    NOT NULL,                 -- last, as in voice_clips
    UNIQUE (book_id, idx)
);
CREATE TABLE voice_book_parts (
    chapter_id INTEGER NOT NULL REFERENCES voice_book_chapters(id) ON DELETE CASCADE,
    part       INTEGER NOT NULL,
    clip_id    TEXT    REFERENCES voice_clips(id) ON DELETE SET NULL,
    text       TEXT    NOT NULL,
    PRIMARY KEY (chapter_id, part)
);
CREATE INDEX voice_book_parts_clip ON voice_book_parts(clip_id);
```

Store functions in `crates/store/src/books.rs` (new): insert a book with its chapters in one transaction,
list books with progress, read one, set a chapter's state, write a chapter's parts, attach a clip to a part,
update title, chapter titles, skips and pronunciations, add to the spent counters, and delete a book in one
transaction returning its clip ids. Voice's clips page (`crates/store/src/voice.rs`) leaves out clips a
book part names (`NOT EXISTS` over the index). Tests use `MIGRATIONS.len()`, upgrade a database that already
holds chats, clips and voices, and check nothing else changed; the step is tried on a copy of a throwaway
data folder, never the installed app's live folder.

### 8.5 The job (C21.4)

`src-tauri/src/voice/books.rs` (new), one `Books` service:

- One book speaks at a time; others wait in the order started. For the next chapter not done or skipped,
  the parts are made when the chapter starts: the text with the pronunciations applied (whole words,
  ignoring case, longest first, at most 500), cut at sentence ends into parts of at most 2,000 characters
  (a sentence longer than that is cut at a space), stored with `write parts`. Small parts keep Pause quick
  and a crash cheap: at most about two minutes of speech is made again.
- Each part is an ordinary clip: `Clips::start(part text, model, voice)`, its id stored on the part, then the
  job waits for that clip to end through a small broadcast `Clips::ended()` added in `clips.rs`. Done: next
  part. Failed: the chapter is failed with the clip's error, and the next chapter runs. The time each part
  took adds to `spent_ms` and `spoken_chars`.
- **Pause** cancels the part being made at once, deletes that partial clip and leaves the part waiting;
  **Resume** speaks it again. (The kit's "after the current piece" would need the clip engine to resume
  inside a clip.)
- Before each part, free space in the Voice folder must be at least twice the part's expected size plus
  1 GB; otherwise the book pauses with a sentence (`crates/reverse/src/diskspace.rs:19`).
- At start-up, after the clip repair (`clips.rs:1427`, called at `src-tauri/src/lib.rs:589`): a book left
  `speaking` deletes the clip the quit failed, sets that part back to waiting and carries on. Wired in
  `src-tauri/src/lib.rs` after the repair.
- When every chapter is done, failed or skipped: the book is `done`; `Notice::Audiobook` ("Your audiobook is
  ready", the usual "Open harnessUI to see it.") is shown when the main window is not in front.
- `Clips::file_of` becomes `pub(crate)` so the export can find part files through the existing path check.
- Changes reach the webview through a callback the commands task wires to an event (§8.6).

### 8.6 Commands (C21.5a, C21.5d)

In `src-tauri/src/voice/commands.rs`, every one with `only_main_window` and in every place
(`commands.list`, `capabilities/main.json`, `generate_handler!`, `src/components/voice/api.ts` with
`api.test.ts` and `api.wire.test.ts`, `src/components/voice/types.ts`, `src/components/voice/contract.json`
with its `contract_tests.rs` sample, a case per wrapper in `src/lib/ipc.test.ts`, `e2e/preview/mock/ipc.ts`).
The same goes for C6.6b's `voice_clip`, C11.10's `voice_clip_piece_bytes` and C21.6's `voice_book_export`.
`BookDto` carries the book's state, its chapters with their states, and `spokenChars` and `spentMs`, from
which the page works out the time to make what is left:

- **C21.5a:** `voice_book_open(path) -> BookDraftDto` (path absolute, a regular file, at most 64 MiB, outside
  the app's folders; parsed off the async threads through `tools::chapters::read_document`, whose PDF branch
  C21.2p adds; the draft, with its chapters' text, goes back to the page and nothing is kept in Rust),
  `voice_books() -> VoiceBooksDto` and `voice_book_update(id, patch) -> BookDto` (title, chapter titles,
  skips, pronunciations, with their limits; a speaking book picks the change up at its next chapter).
  Refusals are `bad_request` and `not_found`, no new error code: `ChapterError` has no words, so a function
  in `src-tauri/src/voice/errors.rs` gives each variant its sentence (§8.9), tested by
  `voice::errors::tests::chapter_refusals_name_the_limit`.
- **C21.5d:** `voice_book_start(draft) -> BookDto` (the kit's shape: title, source name, chapters with titles,
  text and skips, model, voice, pronunciations; every limit of section 8.3 is checked again, because the text
  comes back from the page), `voice_book_pause(id) -> BookDto`, `voice_book_resume(id) -> BookDto`,
  `voice_book_delete(id)` (the job stops the book, the store deletes it in one transaction and returns its
  clip ids, then the clips and their files go through `Clips`; a crash between leaves the clips visible in
  Voice, never lost), and the `voice-book` event carrying a `BookDto` when a book changes.

### 8.7 Export (C21.6, C21.6b)

- **C21.6:** `voice_book_export(id, folder, format) -> ExportReportDto`. The folder goes through C2.1's
  folder check (absolute, exists, outside the app's folders and the Voice folder's own parts). A new folder
  named after the book is made inside it (C2.1's file-name helper; " (2)" when taken). For each done
  chapter, its part files are joined, streaming, into `NN - <chapter title>.wav` with the AI label, written
  to a `.partial` and renamed; a chapter not done is listed as skipped. `format` is a string checked
  against a Rust list (`["wav"]` today) that `VoiceBooksDto.exportFormats` also carries, so the page shows
  whatever Rust offers. A new error `voice_book_not_exported` ("The audiobook could not be saved there.")
  in `src-tauri/src/voice/errors.rs`. The join helper goes in `crates/voice/src/wav.rs` beside `join`.
- **C21.6b (after OD-16b, and OD-16a for M4B):** the owner's choice joins the list: MP3 per chapter through
  C11.6's encoder, or one M4B with chapter marks (AAC from `osmedia`, chapter marks and the AI comment written
  by an MP4 tag library chosen then, for example `mp4ameta`, new dependency) that Apple Books and VLC show.
  No page code changes, but the export view then shows a format choice, so the preview mock answers the new
  list and `c21-export` is shot again.

### 8.8 The page (C21.5b, C21.5c)

- **C21.5b.** **Read a document** in Voice's top bar opens a full view (it adds `"books"` to the voice
  store's `fullView`, which C12.2 made). `src/components/voice/ReadDocument.tsx` (new) with
  `src/store/books.ts` (new): the list of books (title, "Chapter 3 of 12", state), **Open a document…** with
  "Or drop a PDF, EPUB, text or Markdown file here." beside it (a file dropped on the window while this view
  is open and Voice is shown goes to `voice_book_open` the same way, through `ipc.onDroppedPaths`, first path
  only; another kind gets `READ_DOCUMENT.notDocument`), and the draft: chapters with ticks, editable titles,
  length and minutes of speech, the space it needs (seconds times 48,000 bytes), model and voice pickers,
  and **Say it this way** (a two-column list, add and remove rows, up to 500, **Copy from another
  document**). The time to make is measured on the book itself (`spentMs` over `spokenChars`), so a draft
  has none: it says `READ_DOCUMENT.timeUnknown`, and C21.5c shows the time once a part of the book is made.
- **C21.5c.** **Start**, **Pause**, **Resume** and **Delete** (with a confirm), progress from the
  `voice-book` event, the time to make once measured ("About 3 h 10 min to make on this computer"), and
  **Export…** with a folder dialog and the format choice shown only when Rust offers more than one.
- At 720x480 the chapter table becomes a list (tick and title on one line, length and time under it), the
  pickers stack, and Start stays at the foot of the view.

### 8.9 Words

```ts
// 0.5.0 (C21) Long documents read aloud
export const READ_DOCUMENT = {
  open: "Read a document",
  choose: "Open a document…",
  drop: "Or drop a PDF, EPUB, text or Markdown file here.",
  notDocument: "That file isn't a PDF, EPUB, text or Markdown file.",
  kinds: "PDF, EPUB, text or Markdown files",
  chapters: (n: number) => `${n} ${n === 1 ? "chapter" : "chapters"}`,
  speech: (time: string) => `About ${time} of speech`,
  makeTime: (time: string) => `About ${time} to make on this computer`,
  timeUnknown: "The time to make it shows once the first part is done.",
  space: (size: string) => `Needs about ${size} of space`,
  start: "Start",
  pause: "Pause",
  resume: "Resume",
  progress: (i: number, n: number) => `Chapter ${i} of ${n}`,
  done: "Done",
  failed: (n: number) => `${n} ${n === 1 ? "chapter" : "chapters"} could not be made`,
  sayIt: { title: "Say it this way", word: "Word", how: "Say it as", add: "Add a word", remove: "Remove", copyFrom: "Copy from another document", limit: "Up to 500 words." },
  export: "Export…",
  formats: { wav: "One WAV file per chapter", mp3: "One MP3 file per chapter", m4b: "One audiobook file (M4B) with chapters" },
  exported: (n: number) => `${n} ${n === 1 ? "file" : "files"} saved.`,
  delete: "Delete",
  deleteConfirm: { title: "Delete this book?", body: "Its chapters' sound files are deleted too. Exported files stay.", confirm: "Delete", cancel: "Keep it" },
};
```

Rust: `NOTICE_TITLE_AUDIOBOOK = "Your audiobook is ready"` in `attention.rs`; in
`src-tauri/src/voice/errors.rs`, the sentence for each `ChapterError` (C21.5a: "This document is bigger than
64 MB.", "This document has more than 2 million characters.", "This document has more than 300 chapters.",
"This EPUB file is damaged or unsafe, so it can't be read.") and `voice_book_not_exported` (C21.6).

### 8.10 Screens

`c21-open`, `c21-draft`, `c21-speaking`, `c21-say`, `c21-export`: 1200x800, 1024x768, 720x480, light and dark,
`--strict` (reached by clicks from the mock's books list; no new preview flag).

### 8.11 Tests

`tools::chapters::tests::an_epub_gives_its_chapters_in_spine_order`, `…::the_nav_titles_name_the_chapters`,
`…::a_zip_bomb_is_refused`, `…::more_than_2000_entries_is_refused`, `…::an_entry_that_lies_about_its_size_is_cut_off`,
`…::scripts_and_styles_are_dropped`, `…::a_path_that_climbs_out_is_ignored`,
`…::markdown_headings_are_chapters`, `…::limits_are_enforced` (2 million characters, 300 chapters),
`…::a_pdf_outline_gives_chapters`, `…::without_an_outline_headings_are_used`,
`tools::pdf::tests::pages_mode_caps_its_output`; store `books_upgrade_keeps_existing_data` (with
`MIGRATIONS.len()`), `…::deleting_a_book_returns_its_clips_and_cascades`, `…::book_clips_are_not_in_the_clips_page`,
`…::the_newer_database_refuses_an_older_app`;
`voice::books_tests::chapters_run_in_order`, `…::pronunciations_apply_to_whole_words_only`,
`…::parts_are_cut_at_sentence_ends`, `…::pause_stops_now_and_resume_speaks_the_part_again`,
`…::a_quit_in_the_middle_resumes_at_the_right_part`, `…::a_failed_chapter_is_marked_and_the_next_runs`,
`…::a_full_disk_pauses_the_book`; `attention::tests::the_audiobook_notice_has_constant_words`;
`voice::book_export::tests::one_wav_per_done_chapter_with_the_label`, `…::export_never_overwrites`,
`…::a_failed_export_leaves_no_partial`, `…::export_refuses_the_app_folders`; commands
`open_refuses_a_file_over_64_mib`, `open_refuses_the_app_folders`, `start_checks_the_limits_again`,
`delete_stops_the_book_then_removes_its_clips`; `voice::errors::tests::chapter_refusals_name_the_limit`;
`src/lib/ipc.test.ts` cases for every new voice wrapper; `ReadDocument.test.tsx`
(`it("lists chapters with times and lets you untick one")`, `it("Say it this way rows can be added and removed")`,
`it("opens a document dropped on the page")`, `it("shows a format choice only when Rust offers more than one")`,
`it("shows the time to make once it is measured")`).

### 8.12 What this Mac cannot check, and the owner's steps

This Mac runs all of it with a small voice model in a dev build pointed at a throwaway folder. Owner:
(1) PC: a public-domain EPUB from Project Gutenberg; untick the licence chapter; add "Holmes" → "Homes";
Start; use a chat while it works; quit and reopen half way; check it carries on; export; play chapter 1 and
note how long the book took (the Kokoro speed on the RX 9070 XT); (2) Mac: a PDF with an outline; check the
chapters; export and play; (3) after OD-16a/16b: export in the smaller format (an M4B opens in Apple Books
with its chapters).

### 8.13 Tasks, chain and skip decision

| Task | Who | Size | Hours | Depends on (inside) | Built now |
|---|---|---|---|---|---|
| C21.2 chapters: text, Markdown, EPUB | T3 heavy-builder, T4 read | L | 5 | - (C11.3 outside: Cargo.lock) | yes |
| C21.2p chapters: PDF | T3 heavy-builder, T4 read | M | 3 | C21.2 | yes |
| C21.3 the schema step and store | T4 critical-builder, T4 read | M | 4.5 | - (A1.1 outside) | yes |
| C21.4 the job | T3 heavy-builder | L | 5 | C21.3 (C11.10 outside) | yes |
| C21.5a open, list, update | T2 builder | M | 2.5 | C21.2, C21.3 (C6.6b, C11.4 outside: the voice api files and `errors.rs`) | yes |
| C21.6 WAV export | T3 heavy-builder | M | 3 | C21.4, C21.5a (C11.4, C2.1 outside) | yes |
| C21.5d start, pause, resume, delete, event | T2 builder | M | 2.5 | C21.4, C21.6 | yes |
| C21.5b the page: books, drafts, Say it this way, drops | T2 builder | M | 2.5 | C21.5a (C12.2, C12.2c outside: `VoiceView.tsx`) | yes |
| C21.5c start, pause, delete, progress, export | T2 builder | M | 2.5 | C21.5b, C21.5d, C21.6 | yes |
| C21.7 docs | T1 small-task | S | 1 | C21.5c, C21.2p (C6.7 outside) | yes |
| C21.6b smaller export formats | T3 heavy-builder | L | 5 | C21.6 (C11.6 outside) | no, OD-16a/16b |

Longest chain C21.3 4.5 h, C21.4 5 h, C21.6 3 h, C21.5d 2.5 h, C21.5c 2.5 h, C21.7 1 h = 18.5 h; item time
22.2 h. C21.6b's chain (C21.3, C21.4, C21.6, C21.6b) is 17.5 h. Not skipped. The kit's C21.5 is T2, so its
four parts stay T2. C21.5a now also waits for C11.4 (both write `src-tauri/src/voice/errors.rs`) and C21.5b
for C12.2c (`VoiceView.tsx`); both are outside the item, so the item's chain does not change.

## 9. Where the kit is wrong about today's code

As in [design.md, "Where the planning notes are wrong"](../design.md#where-the-planning-notes-are-wrong-about-todays-code-and-the-fix-used-here),
each row gives what the code does today and the fix used here.

| Kit says | Today | Used here |
|---|---|---|
| `client_token` = the tool call's id makes a retried call one run (C6) | Studio does match a repeated token for a local run (`manager/lane.rs:472`, `:504`, `:512`), but tool call ids repeat across replies (`stream.rs:154`, `:385-389`), so the call id would hand back an earlier reply's run | A fresh random token per call (`each_call_makes_its_own_run`); the live-run cap stops floods |
| `shape` maps to the model's width and height settings (C6) | A local model takes its shape as the `aspect_ratio` setting with "W:H" values (`local.rs:82`, `:1725`), and settings left out take the model's defaults (`manager/lane.rs:628`, `local.rs:1505`) | `shape` becomes `aspect_ratio` "1:1", "3:4" or "16:9" when the model offers it; nothing else is filled in |
| The Tools panel shows the catalog's group, with the hint "It asks you every time" (C6) | The panel names groups from its own maps (`ToolsPanel.tsx:12-31`); Full access runs a local call without a card (§5.3) | C6.4b adds `media` to the panel's maps from words.ts, with "…Every request asks you first, except in Full access." (the coding apps' wording, `ToolsPanel.tsx:99-100`) |
| The card reads `ui.runId` from the stored result (C6) | `ui` is not stored (`schema.rs:83-98`, `ToolCallCard.tsx:38-48`) | The card parses the result's fixed first line |
| "Started making a picture (run <seq>)" (C6) | `seq` is a freshness counter (`dto.rs:898-901`) | The run id |
| Coding-app rule at `engine.rs:85-94`, `evaluate` at `:283-330` | `:91-94` and `:284-379`; Full access returns at `:306` before the coding-app ask | Cloud check before `:306`, local ask beside the coding app |
| The chat path writes the attachment to a temporary file (C11.3) | It decodes in memory (`decode.rs:183`, `transcribe.rs:214-225`) | The system decoders take bytes, in memory |
| `objc2-audio-toolbox` can be added (C11.3) | Not in the local cache | A hand-written `extern "C"` block |
| `windows` 0.62 is only in `src-tauri` | Also `crates/tools/Cargo.toml:58` | osmedia names it itself |
| Read aloud has a menu; a toast confirms (C11.5) | One button (`ReadAloudButton.tsx`), no toast in the app | A second button and the note line |
| Save as clip keeps the speed (C11.5) | Speed is playback only (`prefs.rs:42`); clips have none | Same voice, natural pace |
| `var(--accent-soft)` (C11.7) | No such colour (`styles.css:22-24`, `:52-53`) | A mix of `--accent` |
| Read aloud highlights a sentence | Later pieces hold several sentences (`readAloud.ts:61-63`) | The piece being spoken |
| Transcribe is a tab next to Clips (C12) | Voice has no tabs; Get models is a full view (`VoiceView.tsx:124-160`) | A full view from the top bar |
| Leaving or quitting asks before losing a transcript (C12) | The view stays mounted, so leaving loses nothing; quit asks only for Studio, decided in Rust (`lib.rs:788-803`, `studio/quit.rs:20-39`) | Ask before Clear or a new file; quitting asks through a Rust hold the page sets, checked before Studio's (C12.2c) |
| Voice and speech commands go in `src/components/voice/contract.json` (START-HERE's checklist) | That contract is Voice's alone: its test requires its commands to equal `VOICE_COMMANDS` (`contract_tests.rs:972-1001`); the dictation commands are in no contract | The new `dictate_` commands keep dictation's checks: the wire test, `DICTATE_COMMANDS`, and a test of the transcript shapes' keys (C12.1, C12.2c) |
| The Transcribe page and Read a document take dropped files (C12, C21) | Drops reach only *Make a voice*, while its first step shows (`MakeVoice.tsx:238-242`) | Both pages take a drop through the same `ipc.onDroppedPaths`, only while open and Voice is shown |
| Cues in exact 30-second steps (C12) | `split` cuts at the quietest point, up to 30 s (`transcribe.rs:129`) | Real piece times, said in one line |
| A long chapter is one clip (C21) | 20,000 characters per clip (`clips.rs:94`) | Parts of at most 2,000 characters |
| Pick the speed (C21) | No speed in clips | Not offered |
| Pause after the current piece (C21) | No way to resume inside a clip | Pause now; the part is spoken again |
| WAV export copies each chapter's clip (C21) | A chapter is several clips | A streaming join with the label |
| `crates/voice/src/document.rs` and fixtures in `crates/voice/tests/fixtures/` (C21) | PDF lives in `crates/tools`; voice has no zip or XML | `crates/tools/src/chapters.rs`; test books made in the tests |
| Chapter errors carry their words (C21) | Rust error messages live in their `errors.rs` files (`docs/dev/0.5.0/plan.md:13-15`) | `ChapterError` names the limit; `src-tauri/src/voice/errors.rs` has the sentences (C21.5a) |
| The Opus fixture is a note the owner records (C11.4) | Nothing on this Mac records one, and `afconvert` cannot write Ogg Opus | Notes made inside the tests with libopus's own encoder in its pure-Rust translation (a dev-dependency); the owner's note is a hand check |
| Opus through libopus: the `opus` crate over `audiopus_sys` (C11.4) | That builds libopus's C source with CMake on Windows, and the PC has none (`BUILD-ENV.md:22`) | A pure-Rust decoder checked against libopus; libopus in C only after the owner's yes (§12, question 6) |
| The known limit is at `CHANGELOG.md:111` (C11.9) | It is at `:132`, in the shipped 0.3.0 notes, and also in `README.md:61` and `ARCHITECTURE.md:581` | The shipped notes stay; C11.9 changes ARCHITECTURE.md with the code; C11.11 writes the 0.5.0 entry and the README line |
| Talk never answers a card (`SECURITY.md:849`) | Lines were added above it: the rule is near `:865` now ("Approvals are never answered by voice") | Cite the current lines with the rule's words |

## 10. File chains inside this plan

Tasks that edit the same non-shared file are chained, in this order. (The shared list files need no chain:
`words.ts`, `ipc.ts`, `types.ts`, `ipc.test.ts`, the preview mock `ipc.ts`, `commands.list`,
`capabilities/main.json`, `src-tauri/src/lib.rs`, `shoot.mjs`, CHANGELOG.md, README.md, ARCHITECTURE.md and
`scripts/docs_test.py`.)

- `src-tauri/src/voice/errors.rs`: C11.10 → C11.4 → C21.5a → C21.6, then the waiting C11.3-memos → C11.6.
- `src/components/voice/contract.json`, `api.ts`, `api.test.ts`, `api.wire.test.ts`, `types.ts`,
  `contract_tests.rs`: C11.2 → C11.10 → C6.6b → C21.5a → C21.6 → C21.5d, then the waiting C11.6.
- `src-tauri/src/voice/commands.rs` and `dto.rs`: C11.10 → C6.6b → C21.5a → C21.6 → C21.5d.
- `src-tauri/src/voice/clips.rs`: C11.10 → C21.4 → C11.6. `voice/mod.rs`: C21.4 → C21.6.
- `src/components/voice/ClipCard.tsx`: C11.10 → C11.6.
- `crates/voice/src/decode.rs`, `crates/voice/src/lib.rs`, `crates/voice/Cargo.toml`: C12.1 → C11.4, then
  the waiting C11.3-memos → C11.6. `src-tauri/src/voice/voices.rs`, `voices_tests.rs`, `MakeVoice.tsx`,
  `AudioChip.tsx`, `src/lib/words.test.ts`: C11.4 → C11.3-memos.
- `Cargo.lock` and the root `Cargo.toml`: C11.3 → C21.2 → C11.4, then the waiting C11.3-memos → C11.6 → C21.6b.
- `SECURITY.md`: C11.4 → C12.2b → C6.7 → C21.7, then the waiting C11.3-memos → C11.6 → C11.8b → C6.9 (a
  waiting task leaves out a predecessor that is never built).
- `VoiceView.tsx`: C12.2 → C12.2c → C21.5b. `TopBar.tsx`, `src/store/voice.ts`: C12.2 → C21.5b.
- `src/store/transcribe.ts` and its test: C12.2 → C12.2b → C12.2c. `src-tauri/src/dictate/mod.rs`: C12.3 →
  C12.1 → C12.2c. `src-tauri/src/dictate/commands.rs`, `src/lib/dictate/api.ts`, `api.wire.test.ts`: C12.1 →
  C12.2c.
- `src/components/ToolsPanel.tsx`, `ToolsPanel.test.tsx`, `src/components/ApprovalCard.tsx`,
  `src/store/talk.test.ts`: C6.4b only (other plans' tasks on these files are in §11).
- `MessageItem.tsx`, `ReadAloudButton.tsx`, `src/store/readAloud.ts`: C11.5 → C11.7. `MediaRunCard.tsx` and
  its test: C6.4a → C6.5 → C6.6b.
- `media_tools.rs`, `tool_catalog.rs`: C6.3 → C6.5 → C6.6 → C6.9. `crates/osmedia`: C11.3 → C11.3-memos → C11.6.
- `crates/tools/Cargo.toml`, `crates/tools/src/chapters.rs`: C21.2 → C21.2p. `book_export.rs`: C21.6 → C21.6b.
- `e2e/preview/mock/chats.ts` (the preview's chat replies and cards): C6.4b → C6.4a → C6.5 → C6.6b.
- `src/components/voice/testing/fixtures.ts`: C11.2 → C11.10 → C6.6b → C21.5a → C21.5b → C21.5c.
- `e2e/preview/README.md` (new preview flags and helpers, and the mock media chat): C6.4b → C12.2 → C12.2c →
  C6.7.
- `THIRD-PARTY-NOTICES.md`: C11.4, then the waiting C11.3-memos → C11.6 → C21.6b. `scripts/notices.py`: only
  the waiting C11.6 (a LAME library, if OD-16b chooses MP3); C11.4's decoder is a Rust crate, which
  `notices.py` already handles, so C11.4 no longer touches `notices.py` or `third_party/licenses/`.
- `docs/SPEC.md`: C6.7 only. `e2e/README.md` and `e2e/scripted_agent.py`: C6.3 only.

## 11. Cross-area notes and risks

[design.md, "Other risks"](../design.md#other-risks) holds here too: no task runs the dev app against the
installed app's live data folder, ~/harnessUI is never a test path, the e2e scripts run only on Linux, and
the Windows checks are the owner's. Merge-order notes for files other plans also change (not dependencies,
except the tasks-all ids, which are already being built and are named in `depends_on`):

- **Studio (C13).** Studio's C13.2 depends on C11.3 for `crates/osmedia` and adds its MP4 writer there
  (C13.2w the Windows one). C11.3 is first in this plan's order for that reason. The waiting C11.3-memos and
  C11.6 rebase on C13.2 and C13.2w if those merged first. C9.1, C9.4, C9.4b and C13.3 change
  `src-tauri/src/studio/commands.rs`, `src/components/studio/api.ts` and `types.ts`, as C6.4a does.
- **tasks-all.json (named in `depends_on`).** A1.1 before C21.3 (A1.1 is merged now: commit f6e7b52);
  A3.2, A5 and B3.3 before C11.5 (`MessageItem.tsx`); A8.2 and B4.1 before C11.2 (voice prefs, the voice
  Composer test); A8.1, A8.2, B5.1 and B3.3 before C6.4b (`talk.test.ts`, the preview chat mock), and B2.2
  and E1.2 before C6.4b (`ToolsPanel.tsx`; B2.2 itself follows B1.1); E1.2 before C11.4 (`MakeVoice.tsx`);
  E1.2 and E1.3 before C11.7 (`styles.css`); E7.4 before C6.3 (`e2e/README.md`); B18.3 and C2.3 before C6.7
  (`docs/SPEC.md`); C2.1 before C21.6 (its folder check and file-name helper).
- **tasks-all.json, waiting.** A2.2 (`crates/policy/src/engine.rs`, new fields on the `Action` literals) and
  A2.3 (`ApprovalCard.tsx` and its test) wait for OD-3. C6.2 also changes `engine.rs` and C6.4b
  `ApprovalCard.tsx`; whichever lands second adapts: C6.3's `Action` literals take A2.2's fields, and the
  card keeps both the make-tool words and A2.3's change.
- **ask-my-folder.** C1.6 changes `crates/policy/src/engine.rs`, `tool_catalog.rs`, `mcp_cmd.rs`,
  `toolIcons.ts` and `ToolKind` (a new group), as C6.2 and C6.3 do; C1.6b `toolset.rs`; C1.7b
  `toolcards.tsx`, `ApprovalCard.tsx`, `ToolsPanel.tsx` and the preview chat mock; C1.5b adds a worker flag
  in `src-tauri/src/main.rs`, as C21.2p does. The second to merge rebases; the `ToolKind` comment counts both
  new groups, and the Tools panel's maps keep both groups' lines.
- **The Tools panel.** Besides C1.7b and tasks-all's B1.1, B2.2 and E1.2, `ToolsPanel.tsx` is changed by
  languages-ci C22.3 and C22.2b13, network-safety E4.2, projects-prompts C3.4b and C3.4d, and screens B16.4b,
  B16.5 and B16.6a. C6.4b adds two map entries and a test; each rebase keeps every entry.
- **Schema steps.** A1.1 is merged and makes the copy before any upgrade. C1.3, C14.2, C18.2, E2.2, B13.2,
  C3.2a, C3.9 and C9.4a (and the waiting C20.2, C20.3, E2.6) add steps too. They merge one at a time, in the
  order they become ready: the later one rebases, takes the next free number at build time and runs its
  upgrade test again. The four tests in `crates/store/src/schema.rs` pinned to version 5
  (`migrate_to_latest`, `a_database_newer_than_v5_is_refused`,
  `v5_adds_the_voice_tables_to_a_version_4_database`, `a_version_3_database_upgrades_through_v4_then_v5`)
  are converted by whichever 0.5.0 schema step lands first, to `MIGRATIONS.len()` and
  `MIGRATIONS.first(5)` as `projects-prompts.md` describes. C21.3 does it when it is first and
  otherwise rebases onto it; its own upgrade test keeps using `MIGRATIONS.first(MIGRATIONS.len() - 1)`.
  The one order for every step is in `README.md` beside this file. `docs/dev/0.5.0/plan.md:21` ("No schema step in 0.5.0") no longer holds once the added
  plans ship; A1.1's copy is what makes these steps safe, and the main session updates that line.
- **automation.** C14.3a changes `engine.rs`, C14.3b `ApprovalCard.tsx` and SECURITY.md; C18.1a `mcp_cmd.rs`;
  C18.3, C18.4 and C10.3b `MessageItem.tsx`; C14.4b `attention.rs` (C21.4 adds a notice there).
- **confinement.** E3.8a changes `engine.rs` and E3.8b `turns.rs`; E3.9 adds a third button to `ApprovalCard.tsx`;
  E3.4 and E3.6 change `toolset.rs`.
- **chat-ui, screens, languages-ci.** B9.2 and C22.2b8 change `ApprovalCard.tsx`; B7.3 `styles.css`;
  B16.6b and C22.2b7 `MessageItem.tsx`; B19.2b `src/store/voice.ts`; B19.1 `crates/store/src/voice.rs`;
  the waiting C22.5c the voice and dictation `errors.rs`, and C22.5d and C22.7 `attention.rs`.
- **engine.** D8.3a changes voice `prefs.rs`, `clips.rs`, `commands.rs`, `voices.rs`, `api.ts`, `types.ts`,
  `contract.json` and the voice fixtures; D8.3b `VoiceView.tsx` (as C12.2, C12.2c and C21.5b do); D8.1b
  `readAloud.ts`; D7.2 the dictation commands and wrappers, and its wire-test count (C12.1 and C12.2c each
  add two); D8.2b `SuggestedModels.tsx` and the voice types; D3.1 `chat_export.rs`, whose helper C21.6 may
  make `pub(crate)`. The waiting D4.4 changes `src-tauri/src/studio/quit.rs` and the quit part of
  `src-tauri/src/lib.rs`'s run handler, where C12.2c adds the transcript hold before Studio's: whichever
  lands second keeps both checks, the transcript's first.
- **backup-undo.** A1.5c changes the clip sweep in `clips.rs` and `voices.rs`, and `studio/manager.rs`;
  book parts are ordinary clip rows, so the sweep keeps them.
- **network-safety.** E6.2b moves the Hugging Face client voice `search.rs` uses (C11.9 rebases on it).
- **connect.** The waiting CN3.2, CN3.3 and CN3.11 change the voice and dictation commands.
- **Many plans** change `e2e/preview/mock/chats.ts` (C1.7b, C18.4, C10.3b, C14.6, B8.1, B8.3, B7.1, D6.1)
  and SECURITY.md; each rebase keeps every block.

## 12. Questions for the owner

1. OD-16a: may the app read iPhone memos (M4A) with the decoder built into Windows and macOS? Until you say
   yes, M4A stays refused.
2. OD-16b: smaller clip and audiobook files as MP3 (LAME as a separate LGPL library, which the Mac release
   must sign) or the system's `.m4a` (nothing shipped; enables M4B audiobooks)? Until then, WAV only.
3. OD-22: host a short sample of each suggested voice model? Until then, samples are made after download.
4. OD-24: is 3 hours per recording and "nothing written until Save" right? Built that way now, with
   quitting asking first while a transcript is unsaved.
5. OD-26: may the chat ever use cloud models for pictures and clips? Until then, never.
6. Only if C11.4 reports that no pure-Rust Opus decoder passed its test against libopus: may the build use
   libopus's C code (the `opus` crate over `audiopus_sys`)? It needs CMake installed on your PC and on CI's
   Windows machine (a workflow change, which only you make), and BUILD-ENV.md and START-HERE.md updated.
   Until you say yes, WhatsApp voice notes stay refused and nothing else changes.
