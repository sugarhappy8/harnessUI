# harnessUI 0.5.0 - design: nothing lost, easier to read

After 0.4.0 the owner asked for a list of what to improve; 0.4.0 and 0.4.1 built its first part.
0.5.0 builds the next part under one theme, **nothing lost, easier to read**:

- nothing a person has is lost: not the chats (a copy before an upgrade, a plain message instead of
  an app that never opens), not a reply that broke half-way (kept, with *Continue*), not the chats
  past the 500th, and a chat can be taken out of the app (export);
- SECURITY.md says exactly what Allow all covers after the model has read outside content;
- the chat screen is calm and readable at every window size (one slim header in a small window,
  one clear next step when something is wrong, labelled buttons in the message box, a reading
  width, bigger text when wanted);
- Talk says what it did with a sound, and warns in a chat that runs commands without asking.

The plan, in build order, with tiers and who waits on whom: docs/dev/0.5.0/plan.md.
Branch: `claude/0.5.0` from main (e32dcd6, release 0.4.1). The website change, workflow files and
signing changes are separate draft pull requests (plan, "Global constraints").

## 0. How to read this

Each item has: **Problem** (what a person sees), **Today** (the code now, file:line, checked on
e32dcd6), **Design** (what changes for the person and in the code), **Words** (new sentences for
src/lib/words.ts, or Rust constants where the webview does not exist yet), **Screens** (preview
screens to add to e2e/preview/shoot.mjs), **Tests** (to write first) and **Owner decision** (the
OD id and the safe default that is built). Every visible change is shot at 1200x800, 1024x768 and
720x480, light and dark; the per-item Screens line only names the screens.

The app's rules hold for every item and are not repeated: works offline, no account, no telemetry,
data stays on the computer, secrets in the keychain, recordings are thrown away. No 0.5.0 item
adds a network call. Items that add a Tauri command register it in all seven places of the
project rules (handler with `only_main_window`, commands.list, capabilities/main.json,
`generate_handler!`, ipc.ts wrapper with an ipc.test.ts case, a preview mock case, and a
contract.json where the area has one).

Larger items get their own design block before code: B1-B5 in docs/dev/0.5.0/chat-design.md
(one file, written one block after another), C2 step 1 in docs/dev/0.5.0/c2-export-design.md,
D1's engine answers and measurement in docs/dev/0.5.0/d1-faster-replies.md, and A8.4 in
docs/dev/0.5.0/a8-talk-tuning.md once the owner's notes exist. This page fixes their scope and
their key choices; those blocks add the detail.

---

## Part 0 - first

### A9. The website's privacy policy and terms skip Voice, the microphone and Talk

**Problem.** The website's privacy policy and terms were last updated on November 19, 2026. They
say nothing about Voice (0.3.0), the microphone (0.4.0) or Talk (0.4.1), and three lines still
call the app an early "0.0.x" test build.

**Today.**
- The website repository (a sibling checkout named harnessUI-website) is on
  `claude/eager-cerf-crdr4e` (668118e, same as origin). A push to that branch deploys the site.
- `public/privacy.html:44` and `public/terms.html:44` carry the date (datetime attribute and text).
- The 0.0.x lines: `public/index.html:23` (FAQ), `public/index.html:26` (download dialog),
  `public/terms.html:80` (terms list). index.html is built (minified) HTML.
- Neither privacy.html nor terms.html mentions Voice, the microphone or Talk.
- The Voice text approved for the website in 0.4.0 is docs/dev/0.4.0/a1-website-wording.md (privacy
  "Voice" section, terms "Cloning a voice" clause, FAQ and download dialog lines). It was never
  pasted into the site.
- What the app does today, which the new text must match: SECURITY.md:800-827 (speaking instead of
  typing: sound in memory only, the speech model from Hugging Face, pinned) and :829-859 (Talk:
  the words are sent without a check, :852-855).

**Design.**
- A9.1: on a new website branch `claude/a9-voice-talk-privacy` from `claude/eager-cerf-crdr4e`,
  paste the 0.4.0 Voice wording where that file says, replace the three 0.0.x lines with a plain
  sentence that the app is before 1.0 and may change (never claiming the apps are signed), and
  update the date on line 44 of both files. Text inside existing elements only; attributes and
  classes kept; exact string replacement in index.html.
- A9.2 (app repo, `claude/0.5.0`): docs/dev/0.5.0/a9-website-wording.md (new file) holds the 0.5.0
  text: a privacy section "The microphone and Talk", a list item for the speech-model download in
  "Only when you use them", a Talk line for the terms ("you're in charge" list), new FAQ and
  download-dialog lines, and one home-page line each for undo, the microphone and Talk. A docs test
  pins its claims to SECURITY.md.
- A9.2 (website): paste that text into privacy.html (after "What stays on your computer", :130, and
  in "Only when you use them", :161), terms.html (under "You're in charge", :88) and the home page's
  Chat and Voice panels. Push the website branch only; open a draft PR against
  `claude/eager-cerf-crdr4e` with before/after pictures at desktop and phone width.
- Nothing is merged or published by Claude. "Last updated" is set to the publishing day when the
  owner approves (OD-40).

**Words.** The website text lives in docs/dev/0.5.0/a9-website-wording.md (A9.2). It must say:
sound is held in memory only and dropped once turned into text; the speech model is a one-time
download from Hugging Face; Talk sends what it heard without letting you check it first, and with
a cloud chat model those words go to that company like typed words; approvals are never given by
voice. The 0.0.x replacement: "harnessUI is before version 1.0, so things may still change. Keep
backups of anything important."

**Screens.** Website only: privacy, terms and home page (with the download dialog open), desktop
and phone width, before and after, in the draft PR. Checked with `python3 -m http.server 4173`
from `public/`.

**Tests.** `scripts/docs_test.py`: `test_the_0_5_website_wording_matches_the_app` (memory only,
pinned to SECURITY.md:800-827; Hugging Face download, :819-821; sent without a check, :852-855).
Website greps: no `0.0.x` in index.html and terms.html; "Talk" at least once in privacy.html and
terms.html.

**Owner decision.** OD-40: the owner signs off the text (the lines written with EU AI Act Art. 50(2)
and California SB 942 in mind among it) and picks the publishing day. Safe default: nothing
published; the PR stays a draft.

### B20.3. One `isMac`, ⌘ in every tooltip, and a grouped shortcut sheet

**Problem.** On a Mac, the sidebar's tooltips, *Show chats* and the search box say "Ctrl+K",
"Ctrl+B", "Ctrl+G"; the shortcut sheet is one flat list of 12 rows that leaves out Enter in Studio,
Ctrl/⌘+Enter in Voice and Esc in Talk.

**Today.**
- Mac detection is copied five times: src/components/MicButton.tsx:13,
  src/components/ShortcutsDialog.tsx:7, src/components/ComputerSettings.tsx:34,
  src/store/dictate.ts:110 and `isAppleComputer()` in src/lib/words.ts:572-574.
- ShortcutsDialog.tsx:10-23 holds `ROWS` (12 rows), plus a stop-hotkey row drawn separately.
- Literals with "Ctrl": `CHAT_WORDS.showChats` (words.ts:1986, used at ChatView.tsx:629 and :633),
  the search placeholder (Sidebar.tsx:312), the sidebar's New chat / Models / Settings tooltips.
- words.test.ts:2028-2035 pins "Show chats (Ctrl+B)", "Studio (Ctrl+G)" and "Voice (Ctrl+J)".
- e2e/scripted_agent.py:6926 looks for the aria-label "Show chats (Ctrl+B)" (it runs on Linux,
  where the text stays the same).

**Design.**
- src/lib/shortcut.ts (new): `isMac`, `shortcutKeys(spec, mac = isMac)` returning the key names
  (`["Ctrl", "Enter"]` or `["⌘", "Enter"]`), and `shortcut(spec, mac = isMac)` returning one string:
  on a Mac the symbols run together ("⌘⇧Space", "⌘B"), elsewhere they are joined with "+"
  ("Ctrl+Shift+Space"). Specs are written as "Mod+Shift+Space". It imports nothing from words.ts,
  so words.ts can use it.
- All five copies import the one `isMac`.
- Words that hold a key become functions of `mac`: `STUDIO_NAV.titleFor(mac)`,
  `VOICE_NAV.titleFor(mac)`, `CHAT_WORDS.showChatsFor(mac)`, and a new `SIDEBAR_WORDS` block with
  `newChat(mac)`, `models(mac)`, `settings(mac)` and a temporary `searchFor(mac)` (A6 replaces it
  with `search(total, mac)`).
- The sheet becomes groups with headings - *Anywhere*, *Chat*, *Studio*, *Voice and Talk*, *In
  Studio's viewer* - each an `h3` and a table labelled by it. Keys are drawn as `<kbd>` caps joined
  by "+". New rows: Enter (create, Studio's box, studio/Composer.tsx:252), Ctrl/⌘+Enter (make the
  clip, Voice's box, voice/Composer.tsx:233), Esc (end Talk, talk/TalkPanel.tsx:74). The stop-hotkey
  row moves under *Anywhere*.

**Words.** `SHORTCUT_WORDS`: group headings as above; `studioCreate` "Create a picture or video",
`voiceClip` "Make the clip", `talkEnd` "End Talk". No word holds a literal "Ctrl".

**Screens.** `y20-shortcuts` at 1200x800 and 720x480, as Windows and as a Mac (an init script sets
`navigator.platform` to "MacIntel" for this screen only), light and dark.

**Tests.** src/lib/shortcut.test.ts (new): "writes keys the Mac way", "writes keys the Windows
way". ShortcutsDialog.test.tsx: "groups the shortcuts under headings", "lists Studio's Enter,
Voice's Ctrl Enter and Talk's Esc", "draws each key as a key cap", "shows ⌘ on a Mac".
Sidebar.test.tsx: "shows ⌘ in the tooltips on a Mac". MicButton tests stay green. words.test.ts
:2028-2035 moves to `titleFor`/`showChatsFor`.

**Owner decision.** None.

---

## Part 1 - fixes

### A1. The app never opens when the chat database can't be opened (step 1)

**Problem.** If app.db can't be opened (damaged, locked, or written by a newer version), harnessUI
quits silently at start: no window, no message. And an upgrade changes the file in place with no
copy to go back to.

**Today.**
- src-tauri/src/lib.rs:449-453 opens the store inside `setup` with `?`; an error ends setup, and
  the app exits after a log line only. Before that, setup has already run `logging::init` (:437)
  and managed `children` (:442).
- crates/store/src/actor.rs:153-154 (`open_file`) and :68-69 (in memory) both call
  `configure(conn, file_backed)` (:159), which sets the pragmas and runs `MIGRATIONS.to_latest`
  (:173). No copy is made before a migration.
- src-tauri/src/logging.rs:67-77: the `open_logs_folder` command opens the logs folder.
- The run handler already uses `try_state` (src-tauri/src/lib.rs:769-778), and so do the helpers it
  calls; the two `state::<AppState>()` calls (:642, :701) are inside setup, after the open.

**Design.**
- A1.1 (copy before an upgrade): `Store::open_with(path, OpenOptions)`; `Store::open` stays and
  passes the default (no copy). When a copy is asked and the file's `user_version` is between 1 and
  the newest step minus one (an existing database that needs an upgrade), `configure` first writes
  `app.db.before-<app version>` next to app.db with `VACUUM INTO` a `.partial` file, then renames
  it. An existing copy for this version is kept; only the newest two `app.db.before-*` copies stay
  (by modified time). A label with anything but letters, digits, dots and dashes makes no copy.
  Any failure logs a warning, removes the `.partial`, and the upgrade still runs. No copy for a new
  database, one that needs nothing, or one from a newer version. The copy options sit beside
  `file_backed` (or replace it with a small struct; the in-memory store asks for no copy).
- src-tauri/src/lib.rs asks for the copy only when free disk space is at least twice app.db's size
  (`reverse::diskspace::free_bytes`), else warns and skips.
- A1.2 (the start-up box): when the open fails, the app shows a system message box instead of
  quitting. Two kinds: *cannot open* (Try again / Open logs folder / Quit) and *too new*, a file
  from a newer version (Open logs folder / Quit). Try again restarts the app; Open logs folder
  opens it and shows the box again; Quit or closing the box exits with code 1. It is a system box
  (tauri-plugin-dialog, `show_with_result`, never a blocking show) with Rust word constants,
  because no webview exists yet. A `StartupFailed` marker in managed state makes a second start
  (single-instance callback) do nothing while the box is open. src-tauri/src/startup_failure.rs
  (new) holds the words, `classify`, `buttons`, `choice` and `show`; `open_logs_folder`'s body
  moves into `logging::open_logs_dir` so both use it.
- A1.3: CHANGELOG (Fixed, Added, Known limits), ARCHITECTURE.md §12 Storage (:1096) and §15 Errors
  (:1531), and a SECURITY.md paragraph under "Secrets and privacy" (:490): each copy is a full
  second set of the chats in app.db, kept beside it on this computer only, so wiping the app's
  data means wiping these files as well.
- Daily copies, a quick check, restore from a copy, the panic hook and a last-crash notice are
  step 2 (0.8.0).

**Words** (Rust constants in startup_failure.rs, not words.ts).
- Title: "harnessUI can't open your chats"
- Cannot open: "harnessUI could not open the file that holds your chats, so it can't start. Your
  chats have not been deleted. Try again, or open the logs folder to see what went wrong."
- Too new: "Your chats were last opened by a newer version of harnessUI, and this version can't
  read them. Install the newer version again. Your chats have not been changed."
- Buttons: "Try again", "Open logs folder", "Quit".

**Screens.** None in the preview (a system box). Hand checks on a throwaway data folder only.

**Tests.** crates/store/src/actor.rs: `upgrade_copies_the_file_first`, `no_copy_for_a_new_database`,
`no_copy_when_nothing_to_upgrade`, `too_new_makes_no_copy`, `only_the_newest_two_copies_are_kept`,
`existing_copy_for_this_version_is_kept`, `failed_copy_still_opens`,
`label_with_path_characters_makes_no_copy` (with a test-only `Migrations::first(n)` in schema.rs).
src-tauri/src/startup_failure.rs: `too_new_gets_its_own_words`,
`other_failures_get_the_general_words`, `buttons_map_to_choices`, `words_are_plain_and_complete`.

**Owner decision.** OD-5. Built: keep the 2 newest copies made before an upgrade; no copy when free
space is under twice the file's size.

### A2. Allow all after the model has read outside content

**Problem.** SECURITY.md says that in Allow all, "sending data out after the model has read
outside content in the same turn" asks. That is broader than what the app does: a script the model
wrote, `npm install`, `make` or `cargo test` can still send data out with no card.

**Today.**
- SECURITY.md:104-108: the Allow all bullet with that sentence.
- ARCHITECTURE.md:1244 lists what asks after untrusted content; ARCHITECTURE.md:1248 ("Limits to
  state plainly") already says Allow all cannot see what a script or program does once it runs.
  SECURITY.md is the page that overclaims.
- crates/policy/src/allow_all/tests.rs:1215-1255: the rule 8 table rows that stay allowed after
  untrusted content, including `python3 -m pytest -q`, `npm run lint` and `npx eslint .`.
- The approval reason union: src/lib/types.ts:709.

**Design.**
- A2.1 (always): SECURITY.md's bullet keeps its first two sentences and then says exactly what
  asks after outside content and what does not; ARCHITECTURE.md:1248 is made to match word for
  word on the key sentence; CHANGELOG 0.5.0 Known limits states the gap. A docs test pins it.
- A2.2 (only if OD-3 = yes): two new command facts, `runs_code` (a script runner pointed at a file,
  a program named by a path) and `installs_packages` (npm/pnpm/yarn/bun install|add|ci, npx, dlx,
  bunx, pip install, uv add/pip install, uvx, pipx, cargo install, go install/get, gem install).
  In Allow all, after untrusted content in the turn and after the existing network check, either
  fact asks with a new reason `untrustedContentThenRunsCode`. `python -m`, `npm test`, `npm run`,
  `make`, `cargo build/test/run` stay allowed. Ask first and Full access do not change. Then the
  docs switch to the A2.2 wording, ARCHITECTURE.md:1244 gains the new asks, and the Known limit
  becomes a Changed entry.
- A2.3 (after A2.2): the card's reason sentence.

**Words.**
- SECURITY.md, A2.1 text (the key sentence is pinned by the docs test): "After the model has read
  outside content in the same turn, a command that names a network program, a web address or a
  network share also asks. It does not see what a script or a build does once it runs: a script the
  model wrote, `npm install`, `make` or `cargo test` can still send data out without a card."
- `APPROVAL_REASON_RUNS_CODE` (A2.3): "This runs code or installs packages after the model read
  something from outside this computer in this reply. Allow all asks first for that."

**Screens.** A2.3 only: the approval card with the new reason.

**Tests.** scripts/docs_test.py `test_allow_all_states_its_limits`. If A2.2: allow_all/tests.rs
`rule8_plain_local_commands_are_allowed_also_after_untrusted_content` (changed),
`rule8_runs_code_after_untrusted_content_asks`, `runs_code_is_allowed_before_untrusted_content`,
`runs_code_facts`; engine.rs `network_reason_wins_over_runs_code`,
`ask_first_and_full_access_unchanged_for_runs_code`; one end-to-end row in
crates/tools/tests/allow_all.rs. A2.3: ApprovalCard.test.tsx "explains a script asked for after
outside content in Allow all".

**Owner decisions.** OD-3: safe default ships A2.1 alone; A2.2-A2.3 only after a yes; no answer by
the release review keeps the gap as a Known limit. OD-42: the release PR stays a draft until the
owner approves the new Allow all wording.

### A3. A reply broken half-way: keep it, with Continue

**Problem.** When the engine stops or the connection drops in the middle of a reply, the text that
arrived is kept but shown under a plain red error, with no way to pick up where it stopped.

**Today.** src-tauri/src/turns.rs:2079-2090 builds the stored error with the provider's code, its
message, `failure_next_step(code, local)` (:2167) and empty details. `continueTurn` already exists
in the app store and is used by ChatView.tsx:942 with a literal "Continue". MessageItem.tsx:450-454
renders only `<ErrorBanner error={m.error} />`. The e2e probe "errors", label "dropped",
e2e/scripted_agent.py:917-918.

**Design.**
- A3.1: a pure `cut_off_error(code, partial_is_empty, local)` next to `ending()` (turns.rs:1165)
  says "cut off" only for a broken stream (`network` or `decode`) with some text already shown
  (blank text, only line breaks or spaces, is none). Then the stored error is code `cut_off`, its
  own words, a next step naming Continue, and the original message moved into `details`. A failure
  with no text is unchanged.
- A3.2: under the newest reply with code `cut_off`, while no reply runs, the error box uses the
  notice tone and offers *Continue* (the existing `continueTurn`) with *Regenerate* beside it.
  Older replies and other errors keep the plain box.

**Words.** Backend: "The reply was cut off: the model engine stopped." (local) and "The reply was
cut off: the connection to the server was lost." (remote). Next step: "Choose Continue to pick up
where it stopped, or regenerate to start again." (local), the same followed by "If it keeps
happening, check the server in Settings → Endpoints." (remote). Webview: `CHAT_WORDS.continue`
"Continue" (replacing the literal).

**Screens.** A cut-off reply (added to the preview's mock chat data if missing).

**Tests.** turns.rs `cut_off_needs_text_and_a_broken_stream`, `cut_off_next_step_names_continue`;
the e2e probe "dropped" asserts code `cut_off` and a next step with Continue (Linux only).
MessageItem.test.tsx: "offers Continue under the newest cut-off reply", "offers no Continue while
a reply is running or under an older reply", "keeps the plain error box for other errors".

**Owner decision.** None.

### A4. The Models dialog in a small window

**Problem.** At 720x480 the Models dialog is taller than the window: its title and close button
are off-screen.

**Today.** src/components/ModelsDialog.tsx:64: `h-[38rem]` with no maximum height.

**Design.** Add `max-h-[calc(100vh-9rem)]` beside `h-[38rem]`; the list inside already scrolls. A
preview screen at 720x480 fails the run if *Close models* is off-screen, and `--strict` reports it.

**Words.** None.

**Screens.** `x4-models-dialog-720` (720x480, runs x3's steps and throws when the close button is
outside the window); added to `NOT_STUDIO` (shoot.mjs:46) and e2e/preview/README.md.

**Tests.** src/components/ModelsDialog.test.tsx (new): "bounds the dialog to the window's height".

**Owner decision.** None.

### A5. Screen readers read the whole chat when you switch chats

**Problem.** The message list is a live region, so a screen reader may read a long chat aloud when
you open it, and parts of a reply twice while it is written.

**Today.** The scroller is `aria-live="polite"` with `aria-busy` (ChatView.tsx:751-752); the live
reply block (ChatView.tsx:828) and the "…" of a streaming message (MessageItem.tsx:445) are live
too. The user's "You" is sr-only text (MessageItem.tsx:331); ReplyAuthor's `data-reply-author` div
(ChatView.tsx:69) is not a heading. There is already a separate approval status line
(`data-approval-status`, tested in ChatView.send.test.tsx:716-770).

**Design.** Remove all three live regions. Add one polite, atomic, sr-only status line
`[data-chat-status]` beside the approval one. It speaks once when this chat's own reply ends
(finished, stopped, cut off, or the error's words) and is cleared on a chat change and when a new
reply starts; switching chats says nothing. Each author becomes a level-2 heading ("You" wrapped
in an sr-only `h2`, ReplyAuthor with `role="heading"` and `aria-level={2}`), so the screen reader's
heading keys move between messages. Nothing visible changes.

**Words.** `CHAT_WORDS.statusFinished` "Reply finished.", `statusStopped` "Reply stopped.",
`statusCutOff` "Reply cut off.", `statusError(message)` "Error: <message>".

**Screens.** One before/after pair as proof that nothing visible moved.

**Tests.** ChatView.test.tsx: "keeps the message list out of the live regions", "says nothing when
you switch to another chat", "says Reply finished once when this chat's reply ends", "says Reply
stopped / Reply cut off / the error", "makes each author a heading". MessageItem.test.tsx: "has no
live region in a message being written". The approval-status tests stay unchanged.

**Owner decision.** None. Needs A3 (the `cut_off` code).

### A6. The chat list stops at the 500 most recent chats

**Problem.** Chat 501 and older never show in the list, and nothing says so.

**Today.** src-tauri/src/chat.rs:391 asks the store for `limit: 500`; the store's `list_chats`
(crates/store/src/chats.rs:315) takes any limit. The search placeholder is the literal "Search
chats (Ctrl+K)" (Sidebar.tsx:312). The chat `<ul>` runs from Sidebar.tsx:329 to :466. The preview
mock answers `list_chats` at e2e/preview/mock/ipc.ts:1171.

**Design.**
- Store: `count_chats(include_archived)`. Command `list_chats(query, limit?)` (None means 500,
  clamped to 1..=100000) and a new command `count_chats() -> u64`, registered in all seven places.
- App store: `chatLimit` (500) and `chatTotal`; `refreshChats` passes the limit when not searching
  and fetches the count alongside; `loadOlderChats()` adds 200. Search still calls
  `listChats(query)` with one argument.
- Sidebar: after the list (after :466), when the search box is empty and exactly `chatLimit` chats
  came back, a *Show older chats* row. The placeholder shows the total and the right key.
- After B20.3, whose `SIDEBAR_WORDS.searchFor` this replaces.

**Words.** `SIDEBAR_WORDS.search(total, mac)`: "Search 734 chats (⌘K)" / "Search 734 chats
(Ctrl+K)", "Search chats (…)" while the total is unknown; `SIDEBAR_WORDS.showOlder` "Show older
chats".

**Screens.** The sidebar with a 500-chat mock list, the end of the list showing the row.

**Tests.** chats.rs `count_chats_counts_unarchived_by_default`; chat.rs
`list_limit_defaults_to_500_and_is_clamped`; commands.rs `commands_list_matches_capabilities`;
app.test.ts "loads 200 more chats when asked"; Sidebar.test.tsx "offers older chats when the list
is full", "offers no older chats while searching or when the list is short", "puts the number of
chats in the search box" (mocking `isMac`). app.search.test.ts still asserts `listChats("ferry")`.

**Owner decision.** None.

### A7. A model server that refuses tools is retried on every reply

**Problem.** When a connected model server turns down the tools of the person's MCP servers, every
single reply first fails, shows the note, and retries with the built-in tools only.

**Today.** crates/agent/src/turn/mod.rs:115 `TOOLS_REJECTED_NOTE`; the retry in
crates/agent/src/turn/runner.rs:1274; the integration test with `rejects_tools()` in
crates/agent/tests/turn_loop.rs:2008-2070. CHANGELOG.md:62 lists it as a 0.4.0 Known limit.

**Design.**
- A7.1: `TurnInput.start_without_external_tools` and `TurnOutcome.external_tools_rejected`. The
  runner drops external tools before the first request (without the note) when the flag is set,
  never for a local model, and reports when the retry ran. `AppState.tools_refused`, a set of model
  refs in memory only. turns.rs sets the flag for a ref in the set and adds a ref after a refusal,
  emitting `tools-refusal-changed`. Commands `tools_refused_models() -> Vec<String>` and
  `tools_refusal_forget(model_ref)`, in all seven places. Saving or deleting a server's settings
  forgets its refs. Quitting forgets everything.
- A7.2: a slim notice row `[data-tools-refused]` above the message box while the open chat's model
  is in the set, with *Try tools again*. Docs: CHANGELOG Fixed, the 0.4.0 Known limit left out of
  the new list, ARCHITECTURE.md's retry paragraph (:467).

**Words.** `TOOLS_REFUSED.line` "This model's server turned down the tools from your connected
servers, so they are off for this model until you quit or try again."; `TOOLS_REFUSED.again` "Try
tools again".

**Screens.** The notice row in a chat.

**Tests.** turn_loop.rs `starting_without_external_tools_skips_the_first_request`,
`outcome_reports_a_tools_refusal`, `local_model_never_starts_without_external_tools`;
providers.rs `saving_a_provider_forgets_its_refusals`; state.rs `refusals_are_memory_only` (if the
set is wrapped in a type). ChatView.test.tsx "says when tools from connected servers are off for
this model", "shows no tools line for another model".

**Owner decision.** None.

### A8. Talk drops a sound without a sign; the pause before sending is fixed

**Problem.** When Talk drops what it heard (a short "Okay", a "Thank you." the speech model
invented), nothing on screen says so. The wait after you stop talking is always 900 ms. Echo from
speakers is the most likely first-day problem, and nothing says headphones help.

**Today.**
- src/store/talk.ts:174-186 `HALLUCINATIONS`, :188 `SHORT_UTTERANCE_MS` 1500, :201-208 `dropWords`
  (also drops a short utterance that started under the higher bar during playback, :206); the drop
  branch :599-603 goes back to listening silently.
- src/lib/talk/vad.ts:139-140 `endMs` 900, `endWindowMs` 1000; :153-154 the drone limit
  (`minWindowMs` 1600, `stuckMs` 3000). The listener is made at talk.ts:517.
- VoicePrefs: src-tauri/src/voice/prefs.rs, with a hand-written `Debug` that lists every field
  (:101-115). The preview's prefs come from src/components/voice/testing/fixtures.ts:196.

**Design.**
- A8.1: when `dropWords` drops an utterance that had words, the panel shows "I didn't catch that"
  for 2.5 s in place of its line, not spoken; a sound with no words shows nothing new. Whether an
  echo drop (the barge-in rule, :206) also shows it is decided in the PR; the plan's default is to
  show it only for the word-list drop, since an echo drop is the app hearing itself.
- A8.2: a Voice setting *How long a pause ends my turn* (Short / Normal / Long). `talk_pause` in
  VoicePrefs (default Normal, an older file reads as Normal, the prefs version is not raised, the
  `Debug` impl gains the field), in the webview type and contract.json. A pure `talkPauseVad(p)`
  maps it: short 600 / 700 ms, normal unchanged, long 1400 / 1500 ms. Used the next time Talk
  starts listening. Stored with Voice's settings; no audio.
- A8.3: the first time Talk starts on this computer, one muted line under the panel's line gives
  the headphones tip, cleared when a sound is first heard or after 8 seconds. A localStorage flag
  `harnessui.talkTipSeen` read in try/catch as src/lib/theme.ts does; if storage fails, the tip
  shows and nothing throws.
- A8.4 (after the owner's F1 notes): a design page docs/dev/0.5.0/a8-talk-tuning.md from the
  written notes (word list, `SHORT_UTTERANCE_MS`, the drone limit, synthetic test cases), then the
  build. No recording is kept (OD-8).

**Words.** `TALK.notCaught` "I didn't catch that"; `VOICE_SETTINGS` pause: a section heading
"Talk", label "How long a pause ends my turn", choices "Short", "Normal", "Long", help "Short sends
sooner; Long waits for you to think."; `TALK.headphonesTip` "Headphones work best. With speakers,
speak up to interrupt."

**Screens.** Talk states `t-notcaught` and the tip in `TALK_STATES` (shoot.mjs:656, with a case in
`window.__preview.showTalk`, e2e/preview/main.tsx:53); Settings → Voice with the pause control.

**Tests.** talk.test.ts "shows I didn't catch that when words are dropped", "shows nothing new for
a sound with no words", "starts listening with the chosen pause"; TalkPanel.test.tsx "shows the
not-caught notice in place of the line, without speaking it", "shows the headphones tip only the
first time"; prefs.rs `talk_pause_defaults_to_normal_and_reads_old_files`; vad.test.ts "maps each
pause choice to its end timings"; VoiceSettings.test.tsx "saves the pause choice";
`cargo test -p app voice::` for the contract.

**Owner decision.** OD-8: keep no recordings; tune only from the owner's written notes.

### A10. Talk in a chat set to Allow all or Full access

**Problem.** In Full access, whatever Talk hears is sent, and the reply can run any command with no
question; in Allow all, most commands. The Talk panel does not say so.

**Today.** TalkPanel.tsx reads nothing about the approval mode. The composer's `ApprovalHint`
(src/components/AllowAllButton.tsx:55-72) falls back to the default mode
(`s.modes[chatId] ?? s.defaultMode`); `useChatMode` (src/lib/approvalMode.ts:61-62) falls back to
"ask". SECURITY.md:852-855 says Talk sends without a check.

**Design.** While Talk is on in a chat set to Allow all or Full access, the panel shows one line
`[data-talk-mode-warning]` (danger colour for Full access, the warning colour for Allow all, as the
header's mode chip has them: `MODE_LOOK`) and a small secondary button *Ask first for this chat*
that sets the chat to Ask first; the line goes away. The first time Talk enters Listening in this
session with one of those modes, the screen reader hears "Listening" followed by the warning, once.
The mode is read exactly as `ApprovalHint` reads it, with the default mode as the fallback (not
"ask") and as the mode while the Talk chat id is null, so the panel and the hint never disagree
(Risks). Talk started on the first screen has no chat id until its first send makes the chat, in
the mode every chat starts in; Talk's hint replaces `ApprovalHint` while Talk is on and the header's
chip needs an open chat, so the line shows that default mode there and nothing else would say it.
The button shows only with a chat id: there is no chat to switch yet, and the default is a setting
for every chat, not for this one. Talk still starts in Full access.

**Words.** `TALK.fullAccessWarning` "Full access is on: what Talk hears can run commands without
asking."; `TALK.allowAllWarning` "Allow all is on: what Talk hears can change files and run most
commands without asking."; `TALK.askFirstHere` "Ask first for this chat". Each opens with the
mode's name from `APPROVAL_MODES` and "is on:", as the line under the box does
(`APPROVAL_HINTS`); a test in `words.test.ts` pins that.

**Screens.** `t-listening-fullaccess`, `t-listening-allowall` (a mode parameter for
`window.__preview.showTalk`), and `t-listening-nochat-fullaccess`, `t-listening-nochat-allowall`
(Talk on the first screen, the mode every chat starts in set by `?approval=`).

**Tests.** TalkPanel.test.tsx: "warns in Full access and offers Ask first", "warns in Allow all
with its own words", "shows no warning in Ask first", "says the warning once with the first
Listening", and the first-screen cases (the line with no button while Talk has no chat id).
SECURITY.md's Talk paragraph (:852-855) gains one sentence.

**Owner decision.** OD-4: the warning line with *Ask first for this chat*; Talk still starts.

---

## Part 2 - the chat screen

The detailed blocks for B1-B5 go into docs/dev/0.5.0/chat-design.md before their code. Build order
matters here because several items edit the same places: B1.1 first, then B3.1, then B2 (all three
touch the not-loaded branch of RuntimeIndicator, src/components/RuntimeIndicator.tsx:595-651, and
the header layout probe in e2e/scripted_agent.py). Rule kept by every header change: Allow all,
Full access, Whole computer and the Cloud mark are always visible, never in a menu.

### B1. In a small window, the header takes a quarter of the screen

**Problem.** At 720x480 the chat header wraps to two or three rows (model, status, Tools, folder,
Thinking, approval, System prompt, Panel, the usage line): a quarter of the height before the first
message. The chat list also stays open at 720 px, leaving a narrow column.

**Today.**
- ChatView.tsx:660-742: the header's model group (with Thinking, the meter and speed in
  `data-model-status`) and its controls (Tools, folder, approval, System prompt, Panel).
- ToolsPanel.tsx:332-341: the Tools popover already has local open state, and opening it calls
  `refresh()` and `refreshChatState()`; :350-359 a short "No tools" label under `@max-md` for an
  unsupported model. Two `openToolsPanel` helpers: FolderChip.tsx:155, useDroppedPrograms.ts:55.
- studio/TopBar.tsx:28, :40-56: `useWide(ref)` reads the constant `WIDE_REM`; Starred and Grid
  (:90-114) shrink to icons below `@3xl` and show only when not in the local view.
- App.tsx:66 starts with the list shown; the Panel fold logic is App.tsx:105-160.

**Design.**
- B1.1, compact header under 56rem of header width: one row - *Show chats* (list folded), the model
  chip with the Cloud mark, a status chip (dot and one word, opening a popover with the full model
  line, its actions, the meter and the speed), the approval chip (Ask first shows just its icon,
  while Allow all and Full access keep their name and colour), the folder chip, shown only when Full
  access reaches the Whole computer, and *More*. More (new HeaderMoreMenu.tsx, Radix DropdownMenu)
  lists Tools, the folder, Thinking (thinking models only), System prompt…, Panel beside the chat
  (checkbox), then the usage line as text. The Tools popover's open state moves to a small zustand
  store, src/store/header.ts, keeping its refresh calls when it opens; both `openToolsPanel` helpers
  open it through the store. `useWide` moves to src/lib/useWide.ts as `useWide(ref, rem, unmeasured)`;
  Studio passes (ref, 48, false) and looks the same. At 56rem and wider the header stays as today.
- B1.2: the chat list starts folded in a window under 800 px and folds when the window is made
  narrower than that; a list the app folded for width comes back at 800 px or more; a list the
  person showed stays shown. `LIST_FOLD_WIDTH` and `listFitsWindow` in src/lib/layout.ts; the
  Panel's own fold logic is unchanged and does not reopen a width-folded list.
- B1.3: Studio's top bar is one row at 720 px: under 48rem, Starred and Grid move into Studio's "…"
  menu as checkbox items (only when not in the local view, like the buttons).
- B1.4 (Studio and Voice recent items in the sidebar) is not in 0.5.0.

**Words.** `HEADER`: `more` "More for this chat"; `tools(n)` "Tools" or "Tools (3)";
`toolsUnavailable` "Tools (unavailable)"; `systemPrompt` "System prompt…"; `panel` "Panel beside
the chat"; status words "Ready", "Loading", "Not loaded", "Didn't load"; `approvalAskFirst`
"Approval mode: Ask first" (the icon's name). The Thinking item keeps "Thinking on" / "Thinking
off". `STUDIO_BAR.starred` "Starred", `STUDIO_BAR.grid` "Grid".

**Screens.** `b1-compact`, `b1-compact-more`, `b1-compact-status` (`?load=arch`),
`b1-compact-full`; Chat, Studio and Voice first screens at 720x480 with the list folded;
`studio-main-720`.

**Tests.** src/lib/useWide.test.tsx (new); src/components/ChatView.header.test.tsx (new): the
compact row, the visible modes and marks, More's items, Tools from More and from `openToolsPanel`,
the status chip's actions, the wide header unchanged; MemoryErrorActions.test.tsx "Choose tools
opens the Tools panel through the header store"; layout.test.ts and App.test.tsx for the fold;
studio/TopBar.test.tsx (new) for the menu items. The Linux probe `p_header_layout` is updated
(height at most 50 px compact); it cannot run on this Mac.

**Owner decision.** None.

### B2. A calmer header: fewer controls that look the same

**Problem.** In a wide window the header has many buttons of one shape, "Tools (0)" for nothing,
a "Load" that looks like text, and an 11 px usage line.

**Today.** ChatView.tsx:709-742 the wide controls; Thinking sits in the model group (:660-704);
ToolsPanel.tsx:362 `Tools (${enabled.length})`; RuntimeIndicator.tsx:595-651 the Load link;
UsageLine.tsx:145 (waiting placeholder) and :157 (`text-[11px] leading-[15px]`, `h-[15px]`).

**Design.**
- B2.1: wide layout - model chip, Cloud and status on the left; folder chip, Thinking (moved out
  of the model group), approval chip, Tools and More on the right. More takes `items`; the wide
  header passes System prompt and Panel only. The Linux probe's wide limit becomes 80 px.
- B2.2: "Tools" with no count when none is on; the unsupported labels stay.
- B2.3: Load becomes a bordered header control; its words and `data-header-state` stay. B3.1's
  quiet state on the same branch is agreed first.
- B2.4: the usage line at 12 px (`text-xs leading-4`, `h-4`), always visible, never cut.

**Words.** Uses B1.1's `HEADER` words.

**Screens.** `b2-wide`, `b2-wide-more`, and `chat/empty-1200-dark` again.

**Tests.** ChatView.header.test.tsx "B2: a wide header has … on the right, and no System prompt or
Panel button", "B2: More in a wide header opens System prompt and toggles the Panel";
ToolsPanel.test.tsx "says Tools with no count…", "says Tools (3)…"; RuntimeIndicator.test.tsx
"Load … is a bordered button"; UsageLine.test.tsx "the usage line is 12 px or larger".

**Owner decision.** OD-10: safe default (a), built - the usage line stays always visible, only
larger; Tools stays a visible chip; the wide More holds System prompt and Panel only. The question
whether Tools should move into More goes in the PR description.

### B3. One clear next step when something is wrong

**Problem.** When a chat's model isn't loaded, the screen shows the same problem three times
(header "Not loaded · Load", a box in the column, and a placeholder that says "above"), with
several buttons of one weight. A too-long chat's error is red although nothing failed.

**Today.**
- src/components/ModelGate.tsx:23-65: two `PANEL_BUTTON`s, no main button.
- ChatView.tsx:480 and :484 set the not-loaded and unloaded placeholders; :491 (load failed) and
  :494 ("Pick it again from the list above.") also point "above".
- MemoryErrorActions is rendered by ChatView (ChatView.tsx:814-820), not by MessageItem; Model
  settings and Summarise are both its own `PANEL_BUTTON`s (MemoryErrorActions.tsx:47-59).
  ErrorBanner already supports `tone`, `action` and `also` (ErrorBanner.tsx:14-23).
- ChatView.unloaded.test.tsx:154-156 pins today's placeholder.

**Design.**
- B3.1: ModelGate becomes one notice card with an icon tile: "This chat uses <name>.", a main
  button *Load it*, and, when another model is loaded, an underlined *Use <other> instead*. A
  shared `gateShows(modelRef, runtime, cantOpen, switching)` tells RuntimeIndicator to go quiet (a
  grey dot named "Not loaded", keeping the Model menu that unloads another model). The not-loaded
  and unloaded placeholders say "Load a model to continue."; the block decides whether :491/:494
  change too. Old words are removed once unused.
- B3.2: long model names are cut in the middle in the card and in the header chip (the existing
  `useCutNames` and `CutName` from Studio); the full name is the tooltip and the accessible name.
- B3.3: a too-long chat's error uses the notice tone; *Summarise and continue in a new chat* is the
  main button on the newest message; Start a new chat and Model settings become links; Regenerate
  stays quiet. Because ChatView renders MemoryErrorActions, the wiring is done from ChatView (the
  design block decides how).
- B3.4: never more than one main button in the chat column (Send not counted); when the card
  shows, Summarise drops to a secondary button.

**Words.** `uses(name)` "This chat uses <name>."; `loadIt` "Load it"; `useInstead(name)` "Use
<name> instead"; `loadToContinue` "Load a model to continue."

**Screens.** `b3-notloaded`, `b3-other`, `b3-toolong`.

**Tests.** ModelGate.test.tsx (one Load it; Use X instead as a link; middle cut);
RuntimeIndicator.test.tsx (quiet dot keeps the Model menu); ChatView.unloaded.test.tsx (the new
placeholder); ModelPicker.test.tsx (middle-cut chip); MemoryErrorActions.test.tsx and
MessageItem.test.tsx (main button, notice tone); ChatView.test.tsx "the chat column never shows two
main buttons at once".

**Owner decision.** None.

### B4. Message box: three look-alike round buttons; Talk has no word

**Problem.** Attach, the microphone and Talk are three round icons; nothing says which is which
without hovering, and the hint under the box wraps to two lines in a small window.

**Today.** src/components/Composer.tsx:502 the box; Attach (:715-725), MicButton (:737), TalkButton
(:738). MicButton's label and title switch by phase (MicButton.tsx:86, :98-101). The hint
(Composer.tsx:794-802) is centred and wraps on purpose, and shows the Talk hint while talking.
`ApprovalHint` returns a bare fragment outside Full access (AllowAllButton.tsx:68-72).

**Design.**
- B4.1: the box is a size container; at 44rem or wider each chip shows its word next to the icon
  (Attach, Dictate, Talk); below that, icons with today's tooltips. Accessible names contain the
  visible word; only MicButton's idle name changes.
- B4.2: a first-use tip (Radix Popover anchored to the Dictate chip) saying what Dictate and Talk
  do, once per computer (`harnessui.composerTipSeen`, try/catch; if storage throws, never show);
  never during Talk or in `?empty=1` preview screens.
- B4.3: the hint is one line; the Enter part is cut with an ellipsis and whole in its tooltip; the
  approval part is never cut (wrapped in a span so it can be kept from shrinking). The Talk branch
  keeps working.
- B4.4 (model chip and Thinking in the box) is not in 0.5.0.

**Words.** `DICTATE.button.word` "Dictate", `DICTATE.button.name` "Dictate: speak instead of
typing"; `TALK.word` "Talk"; `attachWord` "Attach"; `COMPOSER_TIP.text` "Dictate types what you
say into the box. Talk is a spoken back-and-forth with the model."; `COMPOSER_TIP.ok` "Got it".

**Screens.** `b4-box`, `b4-tip`, and `chat/short-720` for the hint.

**Tests.** Composer.test.tsx (container and words; names contain the word; one-line hint);
ComposerTip.test.tsx (new: once only; not when storage throws; not during Talk); name queries
updated in voice/Composer.test.tsx, voice/DictateCard.tsx and TalkButton.test.tsx.

**Owner decision.** None.

### B5. The Talk panel: a failure points to "the top" instead of giving a button

**Problem.** When Talk pauses because of a failure, its red line tells the person to go to the top
of the chat to fix it (load the model, choose one). The panel offers no button, End sits in a
corner, and in a short window the circle crowds out what was said.

**Today.** talk.ts:417 `pause(line, by)`; `settle()` (:477-494) and the send path (:640-656)
build the line, the send path appending `TALK.wordsKept` (:655). TalkPanel.tsx:141-142 colours a
failed line red; End is `absolute top-0 right-0` (:147). The pause words start with "Paused. "
(words.ts:4059-4086). TalkCircle is `size-24` (TalkCircle.tsx:165).

**Design.**
- B5.1: the store keeps a `pauseFix` (`load`, `choose`, `retry` or none), set by `pause` and cleared
  by start and end; `fixFor(error)` maps model-not-loaded to load, no model to choose, anything
  else to retry. With a button offered, the line leaves out the "top of the chat" next step (the
  "words are in the chat box" sentence stays). The paused panel shows a heading *Paused*, the
  sentence in the normal text colour, and the fix button (reusing the needs list's actions); the
  screen reader hears "Paused." and the sentence once.
- B5.2: *End* leaves the top-right corner for its own centred row below the panel's line, whatever
  the phase; only the needs list keeps it next to its line.
- B5.3: when the window is shorter than 600 px the circle shrinks to 64 px, and two truncated lines
  show what Talk last heard and how the reply begins (pure `lastExchange()` in src/components/talk/
  caption.ts).

**Words.** `TALK.pausedTitle` "Paused"; `TALK.loadModel` "Load model"; `TALK.chooseModel` "Choose a
model"; `TALK.tryAgain` "Try again"; the pause sentences lose their leading "Paused. ".

**Screens.** `t-failed-load` (and existing `t-failed-*`), `t-speaking-720`.

**Tests.** talk.test.ts (fix load / choose / retry; start and end clear it); TalkPanel.test.tsx
(heading and colour; the three buttons, Try again restarts; heard once; End centred; the short-
window caption); caption.test.ts (new). Existing tests that match "Paused." are updated.

**Owner decision.** None. F1's findings may reorder or reshape B4 and B5 (Risks).

### B12. Lines of text are too long to read comfortably

**Problem.** In a maximised window chat lines run to well over 100 characters.

**Today.** `max-w-4xl` at src/components/ChatView.tsx:756, :927, :954, :960, Composer.tsx:502,
Welcome.tsx:181, :211 (Studio's composer, studio/Composer.tsx:232, too). Code is 13 px.

**Design.** One `CHAT_COLUMN = "max-w-[45rem]"` (a whole literal, so Tailwind finds it) in
src/components/chatStyles.ts sets the chat column, its notices, the message box and the welcome
and empty-chat cards; the column gets `data-chat-column`. Code blocks and inline code are 13.5 px,
code blocks with line height 1.7. A preview screen measures characters per line in a long chat at
1200x800 and fails over 85 (then 42rem, said in the commit). Studio's composer is unchanged.

**Words.** None.

**Screens.** `y12`, logging the measured characters per line.

**Tests.** chatStyles.test.ts (new), Markdown.test.tsx (new), and one case each in ChatView,
Composer and Welcome tests.

**Owner decision.** None.

### B13.1. Month groups in the chat list

**Problem.** Every chat older than a week falls under one heading, "Earlier". The preview's fake
list also shows a second line per chat that the real app never shows outside search.

**Today.** src/lib/format.ts:32-40 `dayGroup` returns Today / Yesterday / This week / Earlier. The
real app returns no snippet outside search (crates/store/src/chats.rs:325-341); the preview mock
(e2e/preview/mock/ipc.ts:1171-1172) always sends one.

**Design.** Past "This week": "Earlier this month", then the month's name this year, then month and
year. The return type widens to string (the sidebar only compares groups). The mock sends a snippet
only with a query; two older fake chats (40 and 400 days) are added. Pinning (B13.2-B13.4) is
0.7.0. Built after A6, which edits the same mock.

**Words.** `CHAT_GROUP_WORDS.earlierThisMonth` "Earlier this month"; `CHAT_GROUP_WORDS.month(name,
year)` "October" or "December 2025".

**Screens.** `y13` (the end of the list; fails if a row has a second line with the search empty).

**Tests.** format.test.ts "groups older chats by month", "keeps the first week as it was".

**Owner decision.** None.

### B18. Models > Installed and the first run still use file-format words

**Problem.** Installed rows are titled with file names and badges like "Q4_K_M"; the picture
button says "Look for an image file"; first run says "GGUF", leads each row with the quantization
and ends with a block of four lines and a "Skip for now" link.

**Today.** src/components/models/Installed.tsx:266 Row, :285-310 the rows, :290 the name's tooltip
(the full path), :221-223 the import button; `IMAGE_FILE_WORDS.look` / `looking` (words.ts:269-270);
FirstRun.tsx:52 preselection (`i.pick ?? null`), :180-187 the chosen row's quote, :212 the file
button, :222-233 "After this", :234-240 Skip for now; firstRunDetails (words.ts:3774-3790).

**Design.**
- B18.1: the row title is the catalog's friendly name (`localModelName`, falling back to the file
  name); next to it sit just the size and the abilities (tools, thinking, vision, "remembers about N
  words"); the technical facts (file name, repository, quantization, exact token count, the
  mixture-of-experts sentence) move into a *Details* fold. The name's path tooltip goes.
- B18.2: *Add picture reading* with one line under it saying what it does; *Add a model file…*.
- B18.3: first run's file button, no quantization in the details line (it moves into the chosen
  row's Details), one "after this" line under the buttons, *Skip for now* drawn as a normal second
  button with the same words (eleven e2e clicks depend on them). Preselection does not change.

**Words.** `INSTALLED_WORDS.addFile` "Add a model file…", `details` "Details", `remembers(n)`
"remembers about N words"; `IMAGE_FILE_WORDS.look` "Add picture reading", `looking` "Looking for
picture reading…", `lookWhy` "Gets the small extra file this model needs to read pictures you
attach."; `FIRST_RUN.fileButton` "Use a model file from this computer", `details` "Details",
`afterLine` "Next: chat in Chat, make pictures in Studio, make speech in Voice. Models are always
under the Models button."

**Screens.** `y18-installed` (one row's Details open), the first-run screen, `?firstrun=voice`,
`y18-firstrun`.

**Tests.** Installed.test.tsx (friendly name; Details holds the file facts; capability badges);
ImageFile.test.tsx and Installed.modelList.test.tsx (new words); FirstRun.test.tsx (details line,
Details, one line, Skip as a button, preselection kept). e2e/m8_offline.py waits for the new words
(Linux only, not run here).

**Owner decision.** OD-7: (a) keep "only a tested model is preselected"; F3.6 is not built.

### B21. The Show chats tooltip and the Panel's open artifact

**Problem.** Where the list and the Panel take turns, *Show chats* closes the Panel without saying
so. The Panel's Artifacts tab forgets which artifact was open when you switch tab or chat.

**Today.** The resize effect in App.tsx:139-160 returns early unless the Panel and the list are both
shown, so it does not run while the list is folded - exactly when *Show chats* exists. ChatView.tsx
:629 (Tip) and :633 (aria-label). ArtifactsTab.tsx:180 keeps the selection in local state; a focus
request is re-applied whenever its `seq` differs from a local `seenFocus` starting at 0
(:196-205), and the store never clears focus (artifacts/state.ts:36, :60-63).

**Design.**
- B21.1 (after B20.3): App keeps `listBeside` current with its own resize listener (the existing
  one is left as is) and passes `showingClosesPanel` to ChatView; the tip then adds "The Panel
  closes to make room." and the button gets that sentence as `aria-description`.
- B21.2: the artifacts store keeps `opened[chatId]` (`ArtifactSelection`, moved from ArtifactsTab)
  beside the drafts; the tab reads it, falls back to the first artifact when the remembered one is
  gone, and `seenFocus` is kept per chat in the store too, so an old focus request does not override
  the remembered choice after a remount. Memory only.

**Words.** `CHAT_WORDS.showChatsClosesPanel(mac)` "Show chats (⌘B). The Panel closes to make room."
/ "(Ctrl+B)"; `CHAT_WORDS.closesPanel` "The Panel closes to make room."

**Screens.** The folded-list-with-Panel screens at 720x480 and 1200x800 with the tip open; one pair
of Artifacts-tab screens.

**Tests.** ChatView.test.tsx (the two tips, Mac and not); App.test.tsx "tells the chat when showing
the list would close the Panel"; artifacts/state.test.ts (new); workbench/ArtifactsTab.test.tsx
(new: reopens after remount; per chat; falls back).

**Owner decision.** None.

### E1. Make text bigger

**Problem.** Text can't be made bigger: no zoom keys, no setting, and 22 places draw text at 10-11
px. Dark-theme borders are faint.

**Today.** src-tauri/tauri.conf.json:16, :26, :41 the three windows (main, overlay, indicator), all
built from config (src-tauri/src/lib.rs:822-835); no zoom setting. 39 `text-[10/11/13/15px]` in .tsx
files outside tests; styles.css:148 and `.chat-text` (:539) in px. public/theme-boot.js starts with
the prototype freeze (pinned by src-tauri/src/commands.rs:68). Dark tokens in styles.css:41-64 and
:66-86.

**Design.**
- E1.1 (after B20.3): `zoomHotkeysEnabled` on the main window only, the core
  `allow-set-webview-zoom` permission in capabilities/main.json (a core permission, not in
  commands.list), three rows in the grouped shortcut sheet, and a `zoom150` preview variant used to
  find and fix what is cut off at 150% (likely the Settings tab list, SettingsDialog.tsx:729, the
  Models dialog header and the chat header). The real-window check is the owner's (the dev app
  shares the installed app's data folder on this Mac).
- E1.2: Settings → General → *Text size* 90 / 100 / 110 / 125 / 150%, stored in localStorage
  ("textSize") and applied before first paint by theme-boot.js (a second try block after the
  theme; the freeze stays the first line). Fixed px font sizes become rem; nothing under 0.75rem;
  a test forbids px font sizes. B2's 12 px usage line rule stays (B2.4 lands first).
- E1.3: dark `--border` #373a47 and `--border-strong` #4b4e5e in both dark blocks, pinned by a
  contrast test (1.5:1 and 2:1 on every ground), with a 4.5:1 test for `--fg-muted`.

**Words.** `TEXT_SIZE.label` "Text size"; choices "90%", "100%", "110%", "125%", "150%";
`TEXT_SIZE.keys`: "Make text bigger", "Make text smaller", "Normal text size".

**Screens.** zoom150 variants at the three sizes; Settings → General at 100% and 150%; dark-only
before/after of the chat, Settings and a card list.

**Tests.** commands.rs `zoom_keys_are_on_for_the_main_window_only`,
`the_main_window_may_set_its_zoom`; ShortcutsDialog.test.tsx "lists bigger, smaller and normal text
size"; textSize.test.ts (new); styles.test.ts (no px fonts; border and grey-text contrast);
SettingsDialog.test.tsx "General → Text size keeps the choice and sets the root size".

**Owner decision.** OD-39: as listed - 90-150%, nothing under 12 px, the slightly stronger dark
border.

---

## Part 3 - export and small safe items

### C2 step 1. Export a chat

**Problem.** A chat can't be taken out of the app: no Markdown, no web page, no PDF, and no way to
save all chats at once.

**Today.** Artifacts already export with a save dialog (`export_target`,
src-tauri/src/artifacts.rs:630; the dialog call ArtifactsTab.tsx:511). A chat's shown branch comes
from `current_path` (crates/store/src/chats.rs:730). pulldown-cmark is not a dependency. No Rust
table of plain tool names exists (tool_catalog.rs:20-35 has none; `TOOL_NAMES` is only in
src/lib/words.ts:2041). B1.1's HeaderMoreMenu does not exist yet.

**Design** (detail in docs/dev/0.5.0/c2-export-design.md, C2.0).
- src-tauri/src/chat_export.rs (new): pure `to_markdown` and `to_html` over the shown branch.
  Markdown: title, date, model, then You / Assistant messages; attachments copied into a
  "<name> files" folder linked by relative path; thinking and one-line tool summaries only when
  chosen. HTML: one offline file with a fixed `Content-Security-Policy` meta (`default-src 'none';
  img-src data:; style-src 'unsafe-inline'`), a fixed style block, no script, raw HTML escaped,
  only http and https links kept, pictures as data URLs, citations linked to a numbered source
  list. No export holds a key, a keychain secret or the data folder's path.
- Commands `export_chat`, `export_chat_html`, `export_all_chats` (one chat at a time, an
  `export-progress {done, total}` event, failures collected and reported, the rest saved) and
  `open_export_in_browser` (a page under the app's cache, opened by the opener plugin), each in all
  seven places. The export folder must be absolute, exist, and not be inside the app's own folders.
- The dialog (ExportChatDialog.tsx): Markdown / Web page / PDF; attachments on, thinking off, tool
  details off; the system save dialog. PDF prints the page from a hidden sandboxed iframe
  (src/lib/printPage.ts); where the webview can't print, the browser opens the page instead.
- Settings → General gets "Your chats and data" with *Export all chats…* into a dated folder.
- Placement: *Export chat…* goes into B1.1's More menu. If C2.2 runs before B1.1 merges, it sits
  beside the System prompt button (ChatView.tsx:725) and B1.1 moves it.
- Tool names in the export: C2.0 picks the source; the default is the raw tool name with its MCP
  server's title when given, since the plain names live only in the webview.
- Backup and restore are step 2 (0.8.0).

**Words.** `EXPORT_WORDS`: `menu` "Export chat…", `title` "Export this chat", formats "Markdown",
"Web page", "PDF"; `attachments` "Include attached files", `thinking` "Include the model's
thinking", `tools` "Include tool details"; `export` "Export…"; `browserOpened` "The page opened in
your browser. Use its Print command and choose Save as PDF."; `section` "Your chats and data";
`all` "Export all chats…"; `progress(done, total)` "Exporting chat 3 of 40…"; `saved(n, folder)`
"Saved 40 chats to <folder>."; `failed(names)` "These chats could not be exported: <names>."

**Screens.** `c2-export`, `c2-data` (during and after Export all).

**Tests.** chat_export.rs: 13 tests (order and branch, attachments, opt-in thinking and tools,
escaping, CSP and links, data-URL pictures, citations, file names, refused folders, a failed chat
in Export all, no secrets); `commands_list_matches_capabilities`; ExportChatDialog.test.tsx,
printPage.test.ts, SettingsDialog.test.tsx cases.

**Owner decision.** None for step 1 (OD-32 is step 2). Print to PDF on the Windows PC is the
owner's try before the PR leaves draft.

### C19.1. Hosted MCP servers that need sign-in: the stopgap

**Problem.** A hosted MCP server that asks for a sign-in fails with "requires signing in (OAuth)…
use a URL with a static token", and the guide doesn't say that such servers work through the
mcp-remote bridge.

**Today.** crates/mcp-host/src/error.rs:118-122 the `AuthRequired` words; its test module is at
:136. The MCP guide's SSE row (docs/mcp-guide.md:101) and "What is not supported" (:105-108). The
real UI: Settings → *MCP servers* (SettingsDialog.tsx:738) → *Add servers* (McpSettings.tsx:397)
opens a JSON paste box, then *Check*, a trust checkbox and *Add server*.

**Design.** The error ends with "…or run it through the mcp-remote bridge (see the MCP guide)." The
guide gains "Servers that need you to sign in": paste a JSON configuration that starts `npx -y
mcp-remote <server address>`, Check, tick the trust box, Add server; mcp-remote keeps its sign-in in
a `.mcp-auth` folder in the home folder (not the keychain; delete it to sign out); servers that take
a token (such as GitHub's hosted server) need no bridge and keep the token in the keychain. The full
sign-in waits on OD-12 (later).

**Words.** The Rust error sentence above (it stays in error.rs).

**Tests.** `mcp_host::error::tests::auth_required_points_to_the_bridge`; docs_test.py.

**Owner decision.** OD-12 is not asked in 0.5.0; the stopgap needs no decision.

### D5.1. One line about Vulkan and ROCm

**Problem.** The ROCm download in Settings → Local models doesn't say that Vulkan is usually faster
for replies on the owner's card.

**Today.** BackendDownloads.tsx:106-110 the row's title, requirements and reason; `PACK_OLDER`
(words.ts:290). The preview mock has no `list_packs` case, so the downloads list is empty there.

**Design.** One meta line under the ROCm row, in every state, never under CUDA; a `list_packs` mock
case with the ROCm and CUDA packs. F8.2 keeps the sentence only if the owner's measurements agree.

**Words.** `PACKS.rocmVsVulkan` "Vulkan is usually faster for replies on this card; ROCm mostly
helps long prompts and Inkling 2."

**Screens.** Settings → Local models, the downloads list.

**Tests.** BackendDownloads.test.tsx "explains Vulkan and ROCm under the ROCm download".

**Owner decision.** None (F8.2 may change the words).

### E2.1. Honest words when deleting a chat

**Problem.** "Delete this chat?" says the messages are removed and nothing more; the audit log in
Settings keeps a record of every tool the chat used, with what the tool was given.

**Today.** Sidebar.tsx:491-511, inline words; the button says "Delete" and four tests find it by
that name (Sidebar.test.tsx:380, :469, :738, :744).

**Design.** The dialog's words move into a `DELETE_CHAT` block; the body says what the audit log
keeps. The button keeps "Delete" in 0.5.0 (no test churn). Data changes (redaction, caps, secure
delete) are 0.7.0.

**Words.** `DELETE_CHAT.title` "Delete this chat?"; `body` "Its messages are removed from this
computer. The audit log in Settings keeps a record of each tool this chat used and what the tool
was given. This cannot be undone."; `cancel` "Cancel"; `confirm` "Delete".

**Tests.** Sidebar.test.tsx "the delete question says the audit log keeps the tool record".

**Owner decision.** OD-6 does not stop it: words only, whatever OD-6 says.

### E6.6. ARCHITECTURE.md 13.6 claims one network module

**Problem.** ARCHITECTURE.md:1354 says all outbound HTTP goes through one module and a lint forbids
others; neither exists.

**Design.** The first paragraph says what is true: each crate builds its own client, the reasons
table below lists what the app contacts, and E6 (0.6.0) plans one module with a reason on every
request and a check against other clients. The table stays. A docs test fails if the paragraph
claims the module or the lint while `crates/net` is missing.

**Tests.** docs_test.py `test_network_section_claims_only_what_exists`.

### E7.4. The checklist kept by hand

**Problem.** The checks only a person can do (the real Mac window, Talk through a real microphone,
computer use clicking for real, switches that exist only on Windows) are scattered over fifteen
"Manual test" blocks in docs/MILESTONES.md (:30-:331).

**Design.** e2e/HAND-CHECKS.md (new): a single page of checkboxes in four groups - the Mac
window, Talk through a real microphone, computer use clicking for real, and Windows checks that
the WebDriver tests cannot cover (the crash-report switches in `WEBVIEW2_ARGS`,
src-tauri/src/lib.rs:93; a line for E5's proxy, marked "once E5 ships"). Written in new words
from MILESTONES and the release's hand checks; used before each release, its result going into
the release PR. e2e/README.md points to it.

### E8.3. The "old browser" line in Settings → Browser

**Problem.** When the agent's downloaded browser is older than the one this app pins, the line asks
the person to remove it and download again, and it also shows when the installed one is newer.

**Today.** BrowserSettings.tsx:157 shows the installed version; :177-182 shows the line whenever the
two version strings differ. `OwnBrowserStatus` (src/lib/types.ts:904-911;
src-tauri/src/browser_cmd.rs:148-166); `download_agent_browser` (:314); crates/browser/src/own.rs
orders versions as dotted numbers (`version_key`, :219-232).

**Design.** Compare as dotted numbers; only an older install shows the line, with one *Download the
new version* button (the existing download command, which must work while an older build is
installed), a downloading state and a done message. After a successful download, `own::remove_older`
deletes older browser folders, never while the browser runs. Offered on the Mac only, as today.

**Words.** `OLD_BROWSER.line(installed, pinned)` "The agent's browser is out of date (version
<installed>; this app comes with <pinned>)."; `download` "Download the new version"; `downloading`
"Downloading…"; `done` "The new browser is ready."

**Screens.** Settings → Browser with an older mock version.

**Tests.** own.rs `remove_older_keeps_the_pinned_version_only`,
`remove_older_does_nothing_while_the_browser_runs`; BrowserSettings.test.tsx "says the downloaded
browser is old and offers one download", "says nothing when the downloaded browser is the pinned
one".

### E10.1, E10.2, E10.5. Small code items

- **E10.1 Copy details in the crash box.** CrashNotice's Details (CrashNotice.tsx:19-34) gets a
  *Copy details* button copying the panel name and the cleaned `name: message` from `crashSummary`
  (src/lib/crash.ts), by the same clipboard path as ErrorBanner.tsx:27-37; "Copied" for 1.5 s.
  `COPY_DETAILS` {`label` "Copy details", `done` "Copied"} is shared with ErrorBanner (:74).
  Tests: CrashNotice.test.tsx, ErrorBanner.test.tsx. Screens: a panel crash with Details open.
- **E10.2 Preview fake data.** Settings → Local models, MCP servers, Diagnostics and Computer use
  answer in the preview (cases for `list_mcp_servers`, `preview_mcp_config`, `add_mcp_servers` and
  whatever else the console lists as unhandled, e2e/preview/mock/ipc.ts:1342-1346). New screens
  `i3-settings-local-models`, `i4-settings-mcp`, `i5-settings-diagnostics`,
  `i6-settings-computer`.
- **E10.5 MCP pictures and two provider checks.** A picture in an MCP tool result counts against
  the per-result token cap at `IMAGE_TOKENS_ESTIMATE` (crates/agent/src/context.rs:57); one that
  does not fit is left out with a note. The check goes in runner.rs (:2040-2048), because the agent
  crate depends on mcp-host (crates/agent/Cargo.toml:16), not the other way round. Mistral's
  tool-call id format is checked against its chat template and Ollama's thinking-off field against
  Ollama's API documentation, each pinned by a unit test and fixed if wrong. A live Ollama check
  (E10.5-live) waits for the owner.

### D1 step 1. Faster replies with n-gram speculation (optional)

**Problem.** Rewriting a long file repeats text already in the chat; llama.cpp can guess those
tokens (n-gram speculation) and may answer faster, but the app never asks for it.

**Today.** crates/runtime/src/llama/launch.rs:214 `LaunchConfig`, :433 `build_args`; Studio's
engine keeps a flag list and a help-text test (crates/runtime/src/sd/args.rs:554); the chat engine
has neither. src-tauri/src/load_settings.rs:188 `ModelLoadSettings`, :515 `ResolvedLoad`, :642
`same_launch`. When this plan was written no llama-server had been built on this Mac; the pinned
source is in .cache/llama/llama.cpp-171527522610 (git-ignored).

**Design.**
- D1.0: record the pinned build's `llama-server --help` as a fixture (first line names the build and
  the platform), and test that every flag `build_args` can emit is in it (`LLAMA_FLAGS`).
- D1.0b: read the pinned server source and write down in d1-faster-replies.md whether a request
  field picks speculation, whether draft-mtp needs a separate file, and the log line that reports
  acceptance (tools/server/server-context.cpp:818).
- D1.1: a per-model *Faster replies* switch (Same as all models / On / Off), default off; On adds
  `--spec-type ngram-mod` and nothing else; changing it reloads the model; `same_launch` compares
  it; older saved JSON reads with the default. Kept in its own commits so it can be left out.
- D1.2: an ignored measurement test (crates/runtime/tests/spec_speed.rs) and the page for the
  owner's numbers. The owner measures on the RX 9070 XT (Vulkan) and the M5 (Metal). D1.1 ships on
  by default only for a mode at least 15% faster on both and never slower on a plain prompt; else
  off, or left out, and the CHANGELOG says what was measured.

**Words.** Settings for this model: "Faster replies"; `HELP.fasterReplies` "Guesses the next words
from text already in the chat. It can speed up rewriting a file and uses almost no extra memory.
Changing it reloads the model."

**Screens.** Settings for this model with the row.

**Tests.** launch.rs `every_flag_is_in_the_help_text`, `args_are_exact_for_every_speculation`,
`old_json_reads_with_defaults` (extended); load_settings.rs `faster_replies_is_part_of_the_launch`;
ModelSettings.test.tsx; the contract test `the_server_starts_with_ngram_speculation`.

**Owner decision.** OD-35: off; nothing extra is downloaded in step 1.

---

## Owner support (section F)

These tasks prepare what only the owner can do, then act on the owner's results. Details per task
are in plan.md; the design points are:

- **F1** - the try-out notes file docs/dev/0.4.1/owner-tryout.md (machines, ten microphone checks,
  Talk on speakers and headphones on both computers, words and sounds, verdict; words only, no
  recording) with a structure test; scripts/owner_facts.py printing the machine's facts without a
  host name, user name or home path. After the owner's try: triage into
  docs/dev/0.5.0/bugs-from-tryout.md, ranked ahead of B1-B5, with "Input for A8.4".
- **F2** - scripts/owner_pass.py generates docs/dev/0.5.0/owner-pass.md from the three old
  checklists (docs/dev/0.0.6, 0.0.7, 0.1.0) with unique ids (0.1.0 has two sections that start with
  "Local", :30 and :170, so the id takes more than the first word), never overwriting an answered
  file. After the owner's pass: one bug entry per FAIL in bugs-from-pass.md.
- **F3** - scripts/catalog_apply_tested.py writes tested marks into catalog/models.json as text
  (only the target lines change; an empty result file counts as a fail, because
  scripts/catalog_test.py prints nothing when a check fails, :163-194); the owner's run sheet; the
  `tested` field for voice and speech entries and a `minAppVersion` guard on Refresh catalog,
  checked after the signature and failing closed (T4); then the owner's results at sequence 6.
- **F4** - a microphone-only entitlements file for the Mac, the owner's signing checklist, a guard
  test that README names every Apple secret the release workflow reads; after the owner's PASS, the
  README paragraph and the shipped stopgap. All in the separate signing draft PR.
- **F5** - CI runs the speech-model contract test (a separate CI draft PR, with its docs tests in
  the same PR); five optional CI jobs as text proposals in docs/dev/0.5.0/ci-proposals/.
- **F6** - one review sheet (website, speech-model licence line, Allow all wording); approved
  website text is applied to A9's draft PR, never published by Claude.
- **F7** - Intel Macs: unanswered means keep; README and CHANGELOG say Intel Macs are not tested on
  real hardware.
- **F8** - the measurements sheet (M-A to M-F, three runs each, read speed from the gauge's tooltip
  under a reply, tokens per second); defaults that depend on numbers link the row they used.

**Words.** F3.3 adds one Rust error a person reads: "This catalog needs a newer harnessUI." with
"Update harnessUI, then try Refresh catalog again."

---

## Owner decisions

| OD | Question | Safe default built in 0.5.0 | Waits on it |
|---|---|---|---|
| OD-1 | Apple Developer ID; Windows signing route | Unsigned apart from the free Mac stopgap; honest Known limits | F4.5 (later) |
| OD-2 | Try the free self-made Mac certificate | Try on a branch; ship only if the checklist passes | F4.2a, F4.4 |
| OD-3 | More Allow all cards after outside content | A2.1 wording only; gap stays a Known limit | A2.2, A2.3 |
| OD-4 | Talk in Full access: warning or refusal | The warning line; Talk still starts | A10 |
| OD-5 | How many database copies | 2 before an upgrade; none under 2x free space | A1.1 |
| OD-7 | First run: tested-only preselection | Keep it; F3 marks models tested | F3.6, B18 |
| OD-8 | Keep test recordings for Talk tuning | Keep none; written notes only | A8.4 |
| OD-10 | Fold the usage line; Tools into More | Usage line visible at 12 px; Tools stays a chip | B2 |
| OD-20 | Raise the catalog sequence; minAppVersion | Yes, by one; minAppVersion only when needed | F3.3, F3.4 |
| OD-34 | Intel Macs | Keep the build and the Known limit | F7 |
| OD-35 | Speculative decoding default | Off; nothing extra downloaded | D1.1 |
| OD-39 | Text size steps, dark border | 90-150%, nothing under 12 px, stronger dark border | E1 |
| OD-40 | Website wording and publishing | Nothing published; PR stays a draft | A9, F6.2 |
| OD-41 | Speech-model licence line | The draft wording | F6 |
| OD-42 | New Allow all wording | Release PR stays a draft until approved | A2.1, F6 |
| OD-45 | Optional CI jobs | Only the speech-model test | F5.3 |

None of them stops work. The release review lists which defaults shipped.

---

## Risks and open questions

### Where the planning notes are wrong about today's code (and the fix used here)

- A1.1: `configure` already takes `file_backed: bool` (actor.rs:159; in-memory call :69, file call
  :154). The copy options go beside it or replace it with a small struct.
- A1.2: setup has already managed `children` (src-tauri/src/lib.rs:442) before the open; the early
  return must leave a managed `Children` that exits cleanly on `app.exit(1)` and `app.restart()`.
- A2.2: the rule 8 rows to move also include `npx eslint .` (allow_all/tests.rs:1215-1255), which
  the npx rule makes ask. `npx vitest run` and `npx tsc` would become the most frequent new cards.
- A2.1: ARCHITECTURE.md:1248 already states the limit; only SECURITY.md:104-108 overclaims.
- A6: the *Show older chats* row goes after the list's end (Sidebar.tsx:466), not :329.
- A7.1: the refusal test is the integration test in crates/agent/tests/turn_loop.rs:2008-2070; the
  three new runner tests go there.
- A8.1: `dropWords` also drops barge-in echoes (talk.ts:206); the default shows the notice only for
  the word-list drop (said in the PR).
- A8.2: VoicePrefs' hand-written `Debug` (src-tauri/src/voice/prefs.rs:101-115) must list the new
  field; the preview's prefs come from src/components/voice/testing/fixtures.ts:196.
- A10: `ApprovalHint` falls back to the default mode (AllowAllButton.tsx:55-59), `useChatMode` to
  "ask" (approvalMode.ts:61-62). The panel uses the default-mode fallback so it never shows less
  than the hint does.
- B1.1: ToolsPanel's popover is already controlled (ToolsPanel.tsx:332-341); its refresh calls must
  survive the move to the header store. The unsupported "No tools" short label (:350-359) needs its
  own wording in More. `useWide`'s signature changes (studio/TopBar.tsx:40). The ResizeObserver
  stub in AllowAllButton.test.tsx:6-10 is a no-op; the new tests need one that calls back.
- B1.3: Starred and Grid show only outside the local view (studio/TopBar.tsx:90-114); the menu items
  follow the same rule.
- B2: Thinking sits in the model group (ChatView.tsx:660-704); the wide layout moves it.
- B3: MemoryErrorActions is rendered by ChatView (:814-820), so B3.3's main button is wired there;
  :491 and :494 also point "above" (the block decides).
- B4: MicButton's labels are per phase (MicButton.tsx:86, :98-101); only the idle name changes.
  "Talk with the model" is what TalkButton.test.tsx:39 and shoot.mjs:663,673 use.
- B5: the send-path pause appends `TALK.wordsKept` (talk.ts:655), kept; `micFailed` loses its
  "Paused. " prefix (words.ts:4086).
- B20.3: Mac detection is in five places, not two; the sheet has 12 rows in `ROWS`; words.test.ts
  :2028-2035 must move; the B20 CHANGELOG lines go under 0.5.0, not 0.6.0.
- B21.1: the existing resize effect (App.tsx:139-160) does not run while the list is folded; a
  separate listener is needed.
- B21.2: a stale focus request (ArtifactsTab.tsx:196-205) would override the remembered selection
  after a remount; `seenFocus` moves to the store per chat.
- C2: no Rust table of plain tool names exists; C2.0 decides. B1.1's More menu may not exist when
  C2.2 runs (fallback placement). C2 step 2 ships in 0.8.0, not 0.7.0.
- C19.1: the drafted guide text names controls that do not exist ("Program on this computer",
  Command/Arguments, Start); the guide uses the real Add servers JSON flow.
- D1.0: when this plan was written no llama-server was built on this Mac. Look in
  src-tauri/binaries/ (llama-server-*-apple-darwin) first; only if it is missing, run
  `python3 scripts/fetch_llama.py macos`, which builds it from source (20-45 minutes, about 3 GB).
  The fixture's first line says it is the Mac build.
- D1.0b: the pinned README lists more `--spec-type` values than the planning notes
  quote (.cache/llama/llama.cpp-171527522610/tools/server/README.md:282).
- D5.1: the preview mock has no `list_packs` case; D5.1 adds it. ROCm is Windows-only, so the line
  is seen on the Mac only in tests and the preview.
- E1.1: the Stop window is labelled `indicator` (tauri.conf.json:41); shoot.mjs has no variant
  mechanism (sizes :652-654, colour scheme :744-747), so `zoom150` is a new option.
- E1.2: UsageLine.tsx has a second fixed `h-[15px]` at :145.
- E2.1: the plan proposed renaming the button to "Delete chat"; it stays "Delete" (four tests find
  it so).
- E8.3: a line already exists (BrowserSettings.tsx:177-182) and is replaced, not added to; the DTO
  is in src/lib/types.ts:904-911, not ipc.ts.
- E10.5: the picture estimate lives in the agent crate; the check goes in runner.rs, with no
  reverse crate dependency. context.rs already counts pictures in the context budget (:650, :675).
- F2.1: the first-word id rule repeats ids on the real 0.1.0 checklist.
- F3.1: a failing catalog_test.py run writes an empty file, not a JSON with a false field.
- F3.3: hub.rs has no refresh_catalog tests and the function fetches over the network; the
  CatalogError-to-AppError mapping moves into a small testable function, and `verify_refresh`
  (crates/models/src/catalog.rs:499) gains an app-version parameter. F3's docs said "no words", but
  this adds one Rust error sentence. docs/MILESTONES.md:101/:103 go stale after F3.4.
- F5.1: its docs tests read ci.yml and ARCHITECTURE.md, so they ship in the CI PR, or docs_test.py
  fails on `claude/0.5.0` until the owner merges it. New script tests (owner_facts, owner_pass,
  catalog_apply_tested) do not run in CI unless ci.yml lists them; they are added to the same CI
  PR or flagged.
- F8.1: a reply's speed is a tooltip on the gauge (MessageItem.tsx:458-466), in tokens per second;
  the load-time speed test generates 24 tokens (runtime_manager.rs:293-296).
- CHANGELOG.md had no 0.5.0 heading when this was written (the newest was 0.4.1, at :5); the first
  task that writes one creates it.
- Several planning sections give other releases than the overview (C2 step 2, C19 full, D5.3, B20
  lines) and four or five places for a new command; the overview and the project rules win.

### Other risks

- **This Mac and the live data.** The dev app uses the installed app's identifier and data folder
  (~/Library/Application Support/io.github.sugarhappy8.harnessui), which must not be touched. So no
  item runs `npm run tauri dev` against it. A1's and A6's hand checks use a dev build pointed at a
  throwaway folder or are left to the owner; E1's real-window zoom, E8.3's browser update and the
  F3 "fresh first run" are the owner's. ~/harnessUI (the owner's models) is never a test path.
- **Windows-only checks.** A1.2's Explorer and Task Manager behaviour, A3 with llama-server.exe,
  ROCm, Print on Windows and NVDA are checked on the owner's PC.
- **Linux-only e2e.** The e2e scripts run only on Linux (tauri-driver, WebKitGTK; e2e/README.md:3-5)
  and CI does not run them. B1.1, B2.1, B3.1, B18 and A3 edit them without running them, and say so.
- **Shared files.** ShortcutsDialog (B20.3 then E1.1), the preview chat mock (A6 then B13.1),
  RuntimeIndicator's not-loaded branch (B1.1, B3.1, B2.3), UsageLine (B2.4 then E1.2), ChatView's
  header (B1.1, B2.1, C2.2) and chat-design.md (five blocks in turn). The plan orders them.
- **F1 may reorder Part 2.** Every failure in the owner's try-out goes to the top of the release; a
  Talk bug can reshape B4 and B5 and pulls A8.4 forward, or A8.4 slips to the start of 0.6.0.
- **Print to PDF in WKWebView** may not open a dialog from a sandboxed iframe; the browser fallback
  then carries PDF on the Mac.
- **A new dependency** (pulldown-cmark): cargo deny, notices and the escaping are the risky parts.
- **The CI cache** may near 10 GB with the 1.02 GB speech model in every key; the fallback is the
  Linux contract job only.
- **Secrets.** F4 needs the owner's certificate in GitHub secrets; Claude never sees the .p12 or its
  password, and any keychain step uses a temporary build keychain.

### Questions for the owner

The open ODs above, chiefly OD-3 (more Allow all cards), OD-40/41/42 (wording reviews), OD-35 after
the D1.2 numbers, and OD-10's second question (Tools into More).

## Not in 0.5.0

A1.4-A1.7 and C2 step 2 (backups, restore, panic hook; 0.8.0); A2.2-A2.3 unless OD-3 is yes; B1.4,
B4.4; B13.2-B13.4 (pinning, 0.7.0); B20.1, B20.2, B20.4, B20.5 (0.8.0); C19's full sign-in (later,
OD-12); D1.3-D1.6 (MTP, 0.6.0); D5.2 (0.6.0), D5.3 (1.0); E2.2-E2.6; E6.1-E6.5, E7.1-E7.3,
E8.1-E8.2 (0.6.0); E10.3, E10.4; F3's Studio entries (0.9.0); F4.5; F5.4; F7's drop (0.6.0 if
chosen).

## Honest limits

Nobody can speak into a microphone or press keys on a real window from the build machine: Talk,
the microphone, zoom and the start-up box are tested with unit tests, the preview harness and the
owner's hand checks. Windows behaviour is the owner's to try. D1 ships only on the owner's
measurements. The catalog's tested marks come only from the owner's runs on his two computers.
