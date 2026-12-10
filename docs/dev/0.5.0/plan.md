# harnessUI 0.5.0 - plan

Spec: docs/dev/0.5.0/design.md. Branch: `claude/0.5.0` from main (e32dcd6, release 0.4.1).
Theme: nothing lost, easier to read.

## Global constraints
- One release branch, `claude/0.5.0`; every commit starts with its task id ("A4: ..."). One draft
  PR "Release 0.5.0: Nothing lost, easier to read" against main. Separate draft PRs only for:
  the website (its own repository, a branch from `claude/eager-cerf-crdr4e`, never pushed to that
  branch), workflow files (a `claude/0.5.0-ci-<what>` branch from main) and signing changes (F4).
- Tests first for every change: write the named tests, see them fail for the expected reason,
  then write the code.
- Every word a person reads goes in src/lib/words.ts, in a block whose comment names 0.5.0 and the
  item; never a literal "Ctrl+" (use `shortcut()` from B20.3). Exceptions: A1.2's start-up box
  (Rust constants, no webview yet) and Rust error messages (their errors.rs files).
- A new Tauri command goes in all seven places (handler with `only_main_window`, commands.list,
  capabilities/main.json, `generate_handler!`, ipc.ts wrapper and an ipc.test.ts case, a preview
  mock case, contract.json where the area has one). New commands this release: `count_chats` (A6),
  `tools_refused_models` and `tools_refusal_forget` (A7.1), `export_chat`, `export_chat_html`,
  `export_all_chats`, `open_export_in_browser` (C2.1).
- No schema step in 0.5.0. A1.1 merges early, so that any later schema step finds it.
- The first task that writes to CHANGELOG.md creates the "## 0.5.0" heading (B20.3 in this order).
  One entry per item, in the 0.4.1 style; honest Known limits about what was tried on which machine.
- Checks before every push (Mac forms: python3, bash): `cargo fmt --all --check`,
  `cargo clippy --workspace --all-targets -- -D warnings` (rustup stable, as CI), `cargo test
  --workspace --no-fail-fast`, `npm run lint`, `npm run typecheck`, `npx tsc --noEmit`, `npm test`,
  `bash scripts/check-spawn.sh`, the Python script tests, `python3 -I scripts/docs_test.py`,
  `python3 scripts/notices.py --check`; after a new dependency, `cargo deny check` and
  `python3 scripts/notices.py`; `npm run build` before the PR leaves draft.
- Screenshots for every visible change, before (a worktree of main) and after, at 1200x800,
  1024x768 and 720x480, light and dark, with `--strict`; never committed.
- Never run the dev app against ~/Library/Application Support/io.github.sugarhappy8.harnessui (the
  installed app's live data), and never use ~/harnessUI (the owner's models) as a test path. Real-
  window checks that would need it are the owner's.
- The local planning notes, .claude/ and CLAUDE.local.md are never committed. Never merge, tag,
  release, push to main or start a workflow run.

Agents by tier: T1 small-task (haiku/sonnet), T2 builder (sonnet), T3 heavy-builder or designer
(opus), T4 critical-builder (opus); every task gets a T2 review. With the second review off, the
"T4 read" of A1.1, A2.2, F3.3, F4.1, F4.2a, F4.4 and F5.1 is done by the reviewer with the same
checklist.

## Review focus
1. A1: a failed or partial copy never stops the upgrade; the start-up box never leaves a process
   running after Quit; nothing reachable from the run handler panics on missing state.
2. A2.1: SECURITY.md claims no more than the policy code does; ARCHITECTURE.md agrees.
3. Every header change (B1.1, B2.1): Allow all, Full access, Whole computer and the Cloud mark are
   always visible, checked against the 720x480 screenshots.
4. C2.1: the exported web page runs no script (CSP, escaped raw HTML, http/https links only) and no
   export holds a key, a keychain secret or the data folder's path.
5. A10, B5: Talk never answers an approval and never hides the chat's approval mode.
6. F3.3: the minAppVersion guard runs after the signature check and fails closed.
7. Nothing visible changes in A5; nothing behaves differently in E2.1 and E6.6 (words only).

## Build order

Streams can run two at a time where the order allows. "Depends" lists what must be merged first.
**WAITS ON OWNER** marks a task that cannot start (or cannot finish) without the owner.

### Part 0 - first

**A9.1 Website: the 0.4.0 Voice wording, the 0.0.x lines, the dates** - T1, small-task, S.
Depends: none. Website repository, branch `claude/a9-voice-talk-privacy`.
Done when: privacy.html and terms.html carry the 0.4.0 Voice text; the three 0.0.x lines are
replaced without claiming signed apps; line 44's date updated in both; `grep -n "0\.0\.x"` on
index.html and terms.html prints nothing. **WAITS ON OWNER** for publishing only (OD-40; draft PR).

**A9.2-app The 0.5.0 website wording file and its docs test** - T2, builder, S. Depends: none.
Done when: docs/dev/0.5.0/a9-website-wording.md holds the new text;
`test_the_0_5_website_wording_matches_the_app` checks it against SECURITY.md and passes.

**A9.2-website Microphone and Talk paragraphs, speech model, Talk terms line, home page; draft PR**
- T2, builder, S. Depends: A9.1, A9.2-app.
Done when: privacy.html has "The microphone and Talk" and the speech model in "Only when you use
them"; terms.html says Talk sends what it heard without a check; the home page mentions undo, the
microphone and Talk; the greps pass; a draft PR against `claude/eager-cerf-crdr4e` with desktop and
phone pictures. **WAITS ON OWNER** for merge and publishing (OD-40, legal review; "Last updated" set
then).

**B20.3 `shortcut()`, one `isMac`, ⌘ in every tooltip, grouped shortcut sheet** - T2, builder, S.
Depends: none. Creates the CHANGELOG 0.5.0 heading.
Done when: one `isMac` in the app (all five copies replaced); every tooltip and the sheet show ⌘ on
a Mac; the sheet's rows sit under Anywhere, Chat, Studio, Voice and Talk, In Studio's viewer, with
key caps joined by "+"; Enter in Studio, Ctrl/⌘+Enter in Voice and Esc in Talk listed;
`y20-shortcuts` shot as Windows and Mac at 1200x800 and 720x480.

### Owner support - preparation (no decisions needed; run alongside Parts 1-3)

**F1.1 The try-out notes file and its structure test** - T1, small-task, S. Depends: none.
Done when: docs/dev/0.4.1/owner-tryout.md has Machines, Microphone checks (M1-M10), Talk (the four
speakers/headphones cells, words and sounds, dropped words) and Verdict; the docs test passes with
empty cells.

**F1.2 scripts/owner_facts.py** - T1, small-task, S. Depends: none.
Done when: it prints OS, CPU, RAM, GPU, app version, llama.cpp build and Studio engine build in a
code block on the Mac; its three tests pass; no host name, user name or home path appears.

**F2.1 scripts/owner_pass.py and the generated pass file** - T1, small-task, S. Depends: none.
Done when: docs/dev/0.5.0/owner-pass.md lists every numbered item and checkbox of the three
checklists with unique ids (the two "Local" sections of 0.1.0 get distinct ids); a second run on an
answered file exits 2 and changes nothing.

**F2.2 The "How to answer" header** - T2, builder, S. Depends: F2.1.
Done when: the generated file starts with the How-to-answer block and the group order; the never-
overwrite rule still holds.

**F3.1 scripts/catalog_apply_tested.py** - T2, builder, S. Depends: none.
Done when: its seven tests pass (an empty or unparsable result counts as a fail); a dry run on the
real catalog leaves valid JSON with every other byte unchanged.

**F3.2 The owner's catalog run sheet** - T2, builder, S. Depends: none.
Done when: docs/dev/0.5.0/f3-run-sheet.md has copy-ready commands for the PC and the Mac (never
`~/harnessUI` as the models folder), which entries run where, disk needs, and the results table.

**F3.3 `tested` on voice and speech entries; the minAppVersion guard on Refresh catalog** - T4,
critical-builder, M. Depends: none.
Done when: voice and speech entries accept `tested` and old catalogs still parse; a downloaded
catalog needing a newer app is refused with `catalog_needs_newer_app`, an unreadable minAppVersion
is refused, and the signature is checked before the version is read; the error mapping is a small
tested function; the first-run tests stay green.

**F4.1 Mac entitlements file (microphone only)** - T1, small-task, S. Depends: none. Signing draft
PR; T4 read of the config diff.
Done when: src-tauri/entitlements.plist holds only the audio-input key; tauri.macos.conf.json points
at it and still lists the three sidecars; a Mac build succeeds with it (`codesign -d
--entitlements -` shows only that key).

**F4.2-prep Guard test: README names every Apple secret the workflow reads** - T2, builder, S.
Depends: none. Signing draft PR.
Done when: the guard test passes against today's release.yml and README.

**F4.3 The owner's signing checklist** - T1, small-task, S. Depends: none.
Done when: docs/dev/0.5.0/f4-signing-checklist.md lists every step and ends with PASS / FAIL.

**F5.1 CI runs the speech-model contract test** - T1, small-task, S. Depends: none. Own CI draft PR
from main, with its four docs tests in the same PR (and, if wanted, the new script tests of F1.2,
F2.1, F3.1 added to ci.yml). T4 read.
Done when: CI fetches and caches the speech model in the Linux contract job and the per-target job;
llama_dictate.rs logs the server's text instead of skipping; ARCHITECTURE.md:1602 and the 0.4.0
owner notes updated; cache stays under 10 GB. **WAITS ON OWNER** to merge (workflow files are his).

**F5.2 Five optional CI job proposals as text** - T2, builder, S. Depends: none.
Done when: five .yml.txt files in docs/dev/0.5.0/ci-proposals/, each with what it checks, its cost
in minutes and what it needs, and pinned action hashes copied from ci.yml.

**F6.1 The owner's review sheet** - T1, small-task, S. Depends: none.
Done when: docs/dev/0.5.0/f6-review-sheet.md has the Website, Speech model licence and Allow all
sections, each with where it is, what to check, an answer field and a date field.

**F7.3 Intel Macs are not tested** - T1, small-task, S. Depends: none (OD-34 unanswered = keep).
Done when: README's macOS line says Intel Macs are not tested on real hardware; the CHANGELOG
Known limit is there; the docs test passes.

**F8.1 The measurements sheet** - T1, small-task, S. Depends: F1.2.
Done when: docs/dev/0.5.0/measurements.md has How to measure and tables M-A to M-F (Run 1-3,
Median, Lowest, Highest; speed read from the gauge's tooltip in tokens per second); its docs test
passes.

### Part 1 - fixes

**A1.1 A copy of app.db before each schema upgrade** - T4, critical-builder, S. Depends: none.
T4 read.
Done when: before an existing database is upgraded, `app.db.before-<version>` is written next to it
(VACUUM INTO a .partial, then renamed); only the 2 newest are kept; no copy for a new database, one
that needs nothing, one from a newer version, or with free space under twice the file's size; a
failed copy warns, removes the .partial and the upgrade runs; `Store::open` unchanged for its
callers; the eight store tests pass.

**A1.2 The start-up box when the chat database can't be opened** - T3, heavy-builder, S.
Depends: A1.1.
Done when: a failed open shows a system box (cannot open: Try again / Open logs folder / Quit; too
new: Open logs folder / Quit); Try again restarts, Open logs folder opens it and shows the box again,
Quit or closing exits with code 1; a second start keeps the box; nothing reachable from the run
handler can panic on missing state; the four tests pass. Checked on the Mac with a throwaway data
folder; **WAITS ON OWNER** for the Windows half of the hand check.

**A1.3 Docs for A1 step 1** - T1, small-task, S. Depends: A1.1, A1.2.
Done when: CHANGELOG 0.5.0 Fixed, Added and Known limits; ARCHITECTURE.md §12 and §15; the SECURITY.md
copies paragraph under "Secrets and privacy"; docs_test.py passes.

**A2.1 Honest Allow all words** - T3, heavy-builder, S. Depends: none.
Done when: SECURITY.md's Allow all bullet and ARCHITECTURE.md:1248 say exactly what asks after
outside content and what does not; `test_allow_all_states_its_limits` pins the key sentence; the
gap is a CHANGELOG Known limit. **WAITS ON OWNER** for approval of the wording before the release PR
leaves draft (OD-42); building does not wait.

**A3.1 A reply broken after some text gets code `cut_off`** - T2, builder, S. Depends: none.
Done when: a broken stream with text is stored as `cut_off` with its own words and a next step
naming Continue, the original message in details; a failure with no text unchanged; the two Rust
tests pass; the e2e probe "dropped" updated (Linux only, not run here).

**A3.2 Continue and Regenerate under the newest cut-off reply** - T1, small-task, S. Depends: A3.1.
Done when: the newest cut-off reply, with no reply running, shows Continue (the existing
`continueTurn`) and Regenerate; other errors keep the plain box; the three tests pass; screenshots.

**A4 The Models dialog fits a small window** - T1, small-task, S. Depends: none.
Done when: at 720x480 the title and Close models are on screen and the list scrolls; the larger
sizes look the same; the vitest and the `x4-models-dialog-720` screen pass under `--strict`.

**A5 Screen readers: no live chat list, one status line, author headings** - T2, builder, S.
Depends: A3.1, A3.2.
Done when: none of the message list, the reply being written or the "…" marker is announced as
it changes; `[data-chat-status]` speaks once at the end of this chat's reply; moving to another
chat is silent; the approval status line behaves as before; every message author is an h2-level
heading; checked with VoiceOver on the Mac. **WAITS ON OWNER** for the NVDA check on the PC.

**A6 Older chats past the 500th, and the total in the search box** - T2, builder, S. Depends: B20.3.
Done when: with the search empty and a full page returned, the list ends with Show older chats and
each press adds 200; the placeholder shows the total with ⌘K or Ctrl+K; search unchanged; the seven
tests pass; `count_chats` in all seven places.

**A7.1 Remember a server's tools refusal for the session** - T2, builder, S. Depends: none.
Done when: after a refusal, later replies with that server and model start with built-in tools only,
with no failing first request and no repeated note; saving or deleting the server forgets it;
quitting forgets everything; the two commands in all seven places; the tests pass.

**A7.2 The "tools are off for this model" line with Try tools again** - T2, builder, S. Depends:
A7.1.
Done when: the line shows above the box for that model and Try tools again forgets the refusal; the
preview answers both commands; CHANGELOG Fixed, the 0.4.0 Known limit dropped from the new list,
ARCHITECTURE.md's retry paragraph updated.

**A8.1 Talk shows "I didn't catch that"** - T1, small-task, S. Depends: none.
Done when: a word-list drop with words shows the notice for 2.5 s in place of the line, not spoken;
a sound with no words shows nothing new; the choice about echo drops is stated in the PR; the three
tests pass; the `t-notcaught` screen shot.

**A8.2 "How long a pause ends my turn"** - T2, builder, S. Depends: none.
Done when: Settings → Voice has Short / Normal (default) / Long; Talk uses it the next time it starts
listening; an older prefs file reads as Normal; the `Debug` impl and the preview fixture have the
field; contract tests pass; SECURITY.md's Talk section has its line.

**A8.3 First-time headphones tip** - T1, small-task, S. Depends: none.
Done when: the tip shows on the first Talk start on this computer only, clears on the first sound or
after 8 s, and a storage failure shows it without throwing.

**A10 Talk warns in Allow all or Full access** - T2, builder, S. Depends: none.
Done when: in Allow all or Full access the panel shows the warning with Ask first for this chat,
which switches the chat and removes the line; the warning is announced once with the first
Listening; no line in Ask first; the mode fallback matches `ApprovalHint`'s; screens
`t-listening-fullaccess` and `t-listening-allowall`. **WAITS ON OWNER** for the NVDA check on the PC.

### Part 2 - the chat screen

Design blocks first, one after another (they share docs/dev/0.5.0/chat-design.md):

**B1.0-design B1 block (creates chat-design.md)** - T3, designer, S. Depends: none.
Done when: B1's block (compact header, list fold, Studio bar, words, screens, tests, steps, rule 8)
is in chat-design.md with Today checked and the mismatches under Risks; committed "B1: design".

**B3.0-design B3 block** - T3, designer, S. Depends: B1.0-design (the file).
Done when: B3's block is in, including where B3.3's main button is wired (ChatView renders
MemoryErrorActions) and whether ChatView.tsx:491/:494 change; committed "B3: design".

**B2.0-design B2 block** - T3, designer, S. Depends: B1.0-design.
Done when: B2's block records OD-10 and its default, Thinking's move out of the model group, and the
agreement with B3.1 on the not-loaded branch; committed "B2: design".

**B4.0-design B4 block** - T2, builder, S. Depends: B1.0-design.
Done when: B4's block (container, chips, names, tip, one-line hint) is in; committed "B4: design".

**B5.0-design B5 block** - T2, builder, S. Depends: B1.0-design.
Done when: B5's block (the `pauseFix` store change, the paused column, End, short windows) is in;
committed "B5: design".

Then the builds, in this order:

**B1.1 Compact chat header** - T3, heavy-builder, M. Depends: B1.0-design.
Done when: under 56rem the header is one row at most 50 px high (720x480 list folded, 1024 list
shown, any width with the Panel open); the row order and More's items as designed; every wide action
reachable by mouse and keyboard; `openToolsPanel` opens Tools in both layouts and the popover still
refreshes on open; the status chip's popover has all model actions; the wide header unchanged and
existing tests green; `p_header_layout` updated (not runnable here, said in the notes); `b1-compact*`
screens; rule 8 checked by the reviewer.

**B1.2 Fold the chat list below 800 px** - T2, builder, S. Depends: B1.0-design.
Done when: the list starts folded and folds on resize under 800 px in Chat, Studio and Voice; a
width-folded list returns at 800 px; a list the person showed stays; the Panel never reopens a
width-folded list; the four tests pass; 720x480 first screens show no list.

**B1.3 Studio's top bar on one row at 720 px** - T2, builder, S. Depends: B1.0-design, B1.1.
Done when: under 48rem Starred and Grid are checkbox items in Studio's menu (outside the local view
only) and act as the buttons did; the bar looks as today at 48rem and wider; `studio-main-720` shot.

**B3.1 The not-loaded card** - T2, builder, S. Depends: B3.0-design, B1.1.
Done when: one card "This chat uses <name>." with Load it (and Use <other> instead when another
model is loaded); the header shows only the quiet dot and keeps the Model menu; the placeholder says
"Load a model to continue."; old words removed; `b3-notloaded` and `b3-other` shot;
`p_header_layout`'s not-loaded check updated.

**B3.2 Middle-cut model names** - T2, builder, S. Depends: B3.1.
Done when: long names are cut in the middle in the card and the header chip, whole in the tooltip
and as the accessible name.

**B3.3 Too-long chat as an amber notice with Summarise as the main step** - T2, builder, S.
Depends: B3.0-design.
Done when: the notice tone, Summarise as the main button on the newest message, Start a new chat and
Model settings as links, Regenerate unchanged; `b3-toolong` shot.

**B3.4 One main button in the chat column** - T1, small-task, S. Depends: B3.1, B3.3.
Done when: never more than one `.btn-primary` in the chat column (Send excluded); the card wins.

**B2.1 Wide header layout through More** - T2, builder, M. Depends: B1.1, B2.0-design, B3.1.
Done when: the wide layout as designed; More holds System prompt and Panel; Tools stays a chip;
Allow all, Full access and Whole computer visible; at 1200 px at most two rows and 72 px;
`p_header_layout` wide limit 80 px; `b2-wide*` shot; OD-10's question in the PR.

**B2.2 "Tools" without "(0)"** - T1, small-task, S. Depends: B1.1, B2.0-design.
Done when: "Tools" with none on, "Tools (3)" with three, unsupported labels unchanged.

**B2.3 Load as a bordered button** - T1, small-task, S. Depends: B1.1, B2.0-design, B3.1.
Done when: Load has role button, a border and the header control's height; words and
`data-header-state` unchanged.

**B2.4 Usage line at 12 px** - T1, small-task, S. Depends: B1.1, B2.0-design.
Done when: the usage line is `text-xs`, always visible, never cut (the e2e cut check still holds).

**B4.1 Labelled message-box chips** - T2, builder, S. Depends: B4.0-design.
Done when: at 44rem or wider the chips read Attach, Dictate, Talk; icons only below; accessible
names contain the word; existing Talk screens still find Talk by name; `b4-box` shot.

**B4.2 First-use tip for Dictate and Talk** - T1, small-task, S. Depends: B4.1.
Done when: the tip shows once per computer, closes with Got it or Esc; never during Talk, in
`?empty=1` screens or when storage throws; `b4-tip` shot.

**B4.3 Hint on one line** - T1, small-task, S. Depends: B4.0-design.
Done when: at 720x480 the hint is one line, a cut Enter part is whole in its tooltip, the approval
part is never cut, the Talk branch still works.

**B5.1 Talk pause: heading, calm sentence, fix button** - T2, builder, S. Depends: B5.0-design.
Done when: Paused heading and the sentence in the normal colour; Load model / Choose a model / Try
again by the fix; no "top of the chat" step when a button is offered; heard once by a screen reader;
`t-failed-load` shot; existing "Paused." matches updated.

**B5.2 End at the bottom centre** - T1, small-task, S. Depends: B5.1.
Done when: End is centred under the line in every phase, beside the line in the needs list.

**B5.3 Talk in short windows** - T2, builder, S. Depends: B5.0-design.
Done when: under 600 px high the circle is 64 px and a two-line caption shows; `t-speaking-720` shot.

**E1.3 Stronger dark borders** - T1, small-task, S. Depends: none.
Done when: dark `--border` and `--border-strong` meet 1.5:1 and 2:1 on every ground, `--fg-muted`
4.5:1 light and dark, both dark blocks equal; dark before/after attached.

**E1.1 Zoom keys and the 150% layout check** - T2, builder, S. Depends: B20.3.
Done when: zoom keys on the main window only and the core zoom permission, pinned by two Rust tests;
three rows in the grouped sheet; zoom150 screenshots show every screen usable at 720x480 (fixes made
where cut); docs updated. **WAITS ON OWNER** for the real-window zoom check on both computers (and
whether the zoom survives a restart on Windows, for the Known limit).

**E1.2 Text size 90-150%, applied before first paint, rem font sizes** - T2, builder, S.
Depends: B2.4.
Done when: Settings → General → Text size keeps the choice and theme-boot.js applies it before the
first frame (the freeze line still first); no px font size left (pinned by a test); nothing under
0.75rem; screenshots at 100% and 150%. **WAITS ON OWNER** for the start-at-150% check on the PC.

**B18.1 Installed rows: friendly name, capability badges, Details** - T2, builder, S. Depends: none.
Done when: titles from `localModelName`; only size and capabilities beside it; the Details fold holds
the file facts; `y18-installed` shot.

**B18.2 Add picture reading; Add a model file…** - T1, small-task, S. Depends: B18.1.
Done when: the new words and the lookWhy line; m8_offline.py edited to wait for them (not run here).

**B18.3 First run: file button, quantization under Details, one line, Skip as a button** - T2,
builder, S. Depends: none.
Done when: the new file button words; quantization only in the chosen row's Details; one after-line;
Skip for now a normal button with unchanged words; preselection unchanged; ARCHITECTURE.md:333,
docs/SPEC.md:108 and e2e/preview/README.md:33 updated; first-run screens shot.

**B12 Comfortable line length** - T1, small-task, S. Depends: none.
Done when: one `CHAT_COLUMN` (45rem) sets every chat-column width; `y12` logs 65-85 characters per
line at 1200x800; code at 13.5 px, blocks at 1.7; nothing scrolls sideways at 720x480; Studio's
composer unchanged.

**B13.1 Month groups; the mock's fake second line removed** - T1, small-task, S. Depends: A6.
Done when: older chats group as Earlier this month, then month, then month and year; the preview's
list has no snippet outside search; `y13` shows the groups.

**B21.1 Show chats says the Panel closes** - T1, small-task, S. Depends: B20.3.
Done when: the tip and `aria-description` mention the Panel only where showing the list closes it,
and follow the window as it is resized; ⌘B on a Mac.

**B21.2 The Artifacts tab remembers the open artifact per chat** - T2, builder, S. Depends: none.
Done when: the tab reopens on the same artifact and version after switching tab, chat or Studio and
back; a deleted one falls back to the first; an old focus request does not override it after a
remount; CHANGELOG Fixed and Known limit (memory only); ARCHITECTURE.md §14.

### Part 3 - export and small safe items

**C2.0-design Export design note** - T3, designer, S. Depends: none.
Done when: docs/dev/0.5.0/c2-export-design.md (Problem, Today, Design, Words, Screens, Tests, Steps,
Risks) decides the Rust source of tool names and the pre-B1.1 placement; a T2 review has read it.

**C2.1 chat_export.rs and its four commands** - T2, builder, M. Depends: C2.0-design, B1.1.
Done when: the 13 export tests and `commands_list_matches_capabilities` pass; Markdown and HTML as
designed (CSP, no script, escaped raw HTML, http/https only, data-URL pictures); Export all saves the
rest when one chat fails; pulldown-cmark passes cargo deny and is in THIRD-PARTY-NOTICES.md; the
four commands in all seven places.

**C2.2 Export chat item, dialog, print to PDF, Export all in Settings** - T2, builder, M.
Depends: C2.1, B1.1.
Note: should B1.1's More menu still be missing, Export chat… waits beside System prompt.
Done when: Export chat… opens the dialog with its formats and defaults; PDF prints, or the browser
opens with its line; Settings → General → Export all chats… with progress and a result naming
failures; `c2-export` and `c2-data` shot; the Mac print result written in the PR. **WAITS ON OWNER**
before the PR is marked ready: Print → Save as PDF on the Windows PC.

**C2.3 Export docs** - T1, small-task, S. Depends: C2.1, C2.2.
Done when: CHANGELOG Added and Known limits (as tried on each machine), ARCHITECTURE §12 and §13.6
(no new network row), SECURITY.md, README, docs/SPEC.md, docs/MILESTONES.md "0.5.0 Export" block,
e2e/preview/README.md; docs_test.py passes.

**C19.1 The mcp-remote stopgap in docs and the error words** - T1, small-task, S. Depends: none.
Done when: docs/mcp-guide.md has "Servers that need you to sign in" in today's UI names (Add servers,
JSON, Check, trust box, Add server), the .mcp-auth warning and the token-server note; the AuthRequired
words end with the bridge pointer; its test passes; CHANGELOG Changed.

**D5.1 One line about Vulkan and ROCm** - T1, small-task, S. Depends: none.
Done when: the line shows under the ROCm row in every state and not under CUDA; the `list_packs`
mock case added; screenshots; CHANGELOG Changed. **WAITS ON OWNER** for the PC check (ROCm is
Windows-only); F8.2 may change the words.

**E2.1 Honest words in the delete question** - T1, small-task, S. Depends: none.
Done when: the question says the audit log keeps the tool record; the words live in `DELETE_CHAT`;
the button stays "Delete"; existing tests pass; screenshot.

**E6.6 ARCHITECTURE.md 13.6 claims only what exists** - T1, small-task, S. Depends: none.
Done when: the first paragraph is honest; the docs test fails on the old claim and passes now.

**E7.4 e2e/HAND-CHECKS.md** - T1, small-task, S. Depends: none.
Done when: one page of checkboxes in four groups, written in new words; e2e/README.md points to it;
docs_test.py passes.

**E8.3 The old-browser line with one download button** - T2, builder, S. Depends: none.
Done when: an older install shows the line and Download the new version; older folders removed after
a successful download, never while the browser runs; no line for an equal or newer build; the four
tests pass. **WAITS ON OWNER** for the real browser-update check (live data folder).

**E10.1 Copy details in the crash box** - T1, small-task, S. Depends: none.
Done when: Copy details copies the panel name and the cleaned error, "Copied" for 1.5 s; ErrorBanner
uses the shared words; screenshots.

**E10.2 Preview fake data for four Settings pages** - T2, builder, S. Depends: none.
Done when: the four pages draw with believable data and no unhandled-command lines; the four `i3-i6`
screens shot; e2e/preview/README.md lists them.

**E10.5 MCP pictures against the cap; Mistral ids and Ollama thinking-off checked** - T2, builder, S.
Depends: none.
Done when: an MCP picture counts at `IMAGE_TOKENS_ESTIMATE` (check in runner.rs) and one over the cap
is left out with a note; Mistral's id format and Ollama's field each pinned by a test (fixed if
wrong); MILESTONES TODOs updated; CHANGELOG Fixed.

**D1.0 llama-server help fixture and the flag test** - T1, small-task, S. Depends: none.
Done when: the fixture holds the pinned build's help (first line names the build and the Mac
platform; built with `python3 scripts/fetch_llama.py macos`); `every_flag_is_in_the_help_text`
passes and would fail on a missing flag; `LLAMA_FLAGS` next to `build_args`.

**D1.0b The three speculation answers** - T2, builder, S. Depends: none.
Done when: whether a request field picks speculation, whether draft-mtp needs a separate file, and
the acceptance log line are written in d1-faster-replies.md with upstream file:line at 171527522.

**D1.1 Faster replies (n-gram) per model, default off** - T2, builder, S. Depends: D1.0.
Done when: the row in Settings for this model; On launches with `--spec-type ngram-mod` only and
reloads; `same_launch` compares it; 0.4.1 JSON still reads; the contract test passes with the engine
variables set; screenshots; kept in its own commits.

**D1.2 The measurement test and page** - T2, builder, S. Depends: D1.1, D1.0b.
Done when: the ignored spec_speed.rs and its 1,500-word fixture exist; `cargo test --workspace`
still passes; a smoke run on this Mac prints the table; d1-faster-replies.md has the commands for
both computers, the empty table and the decision rule.

### Waiting on the owner

**F1.3 Owner: the microphone and Talk on the PC and the Mac** - owner, S. Depends: F1.1, F1.2.
**WAITS ON OWNER**: the whole try, then "triage F1". Done when: owner-tryout.md is filled for both
computers, speakers and headphones.

**F1.4 Triage F1** - T2, builder, S. Depends: F1.1, F1.3.
**WAITS ON OWNER** (F1.3). Done when: every failure is a T-n entry at the top of
docs/dev/0.5.0/bugs-from-tryout.md, ranked ahead of B1-B5; "Input for A8.4" exists; the 0.5.0 Known
limits say what was tried.

**A8.4-design Talk tuning design from the owner's notes** - T3, designer, S. Depends: A8.1, F1.4.
**WAITS ON OWNER** (F1 notes). Done when: docs/dev/0.5.0/a8-talk-tuning.md covers the word list,
`SHORT_UTTERANCE_MS` and the drone limit, with synthetic test cases. Late 0.5.0, else first in 0.6.0.

**A8.4 Talk tuning build** - T2, builder, M. Depends: A8.4-design.
**WAITS ON OWNER** (through A8.4-design). Done when: the list and noise rules follow the design;
tests pass; the Known limit updated. No recording kept (OD-8).

**F2.3 Owner: the dated pass, group by group** - owner, M. Depends: F2.2, F1.3.
**WAITS ON OWNER**. Done when: Group 1 fully answered, the rest at least "not tried" with a reason.

**F2.4 Triage F2** - T2, builder, S. Depends: F2.3.
**WAITS ON OWNER** (each group). Done when: every FAIL is a bug entry with a proposed tier; the Known
limits reflect what was tried.

**F3.5 Owner: catalog tests on both computers** - owner, M. Depends: F3.2.
**WAITS ON OWNER**. Done when: a results folder of `<entry>.<computer>.json` files.

**F3.4 Apply the catalog results, sequence 6** - T1, small-task, S. Depends: F3.1, F3.3, F3.5.
**WAITS ON OWNER** (F3.5). Done when: every model that passed on every computer tried has a tested
object, others stay null and are listed in the PR; sequence 6; the sequence test renamed; CHANGELOG
and ARCHITECTURE §11; MILESTONES:101/:103 corrected. The owner re-signs (the release workflow signs).

**F3.6 Untested Top pick on first run** - T2, builder, S. Depends: F3.4.
**WAITS ON OWNER**: built only if OD-7 = yes (not built under the default).

**F4.4-owner Owner: the signing checklist on the M5** - owner, S. Depends: F4.1, F4.3.
**WAITS ON OWNER**: certificate, three GitHub secrets, two by-hand workflow runs on the branch,
PASS / FAIL.

**F4.2a release.yml: import the self-made certificate (only if needed)** - T4, critical-builder, S.
Depends: F4.1, F4.3. Own workflow + signing draft PR.
**WAITS ON OWNER**: the by-hand branch run shows whether the identity is found. Done when: either no
step is needed (said in the PR) or the step finds it, prints no secret, uses only a temporary
keychain and deletes it.

**F4.2b README "free Mac signing" paragraph and its test** - T2, builder, S. Depends: F4.2-prep,
F4.4-owner. **WAITS ON OWNER** (PASS). Done when: README's Signing section says exactly what is
signed.

**F4.4 Ship the Mac stopgap** - T2, builder, S. Depends: F4.4-owner, F4.2b. T4 read.
**WAITS ON OWNER** (PASS and "ship the stopgap"). Done when: the signed build keeps its microphone
grant across an update; tauri.conf.json changed only if the workflow's identity does not override
it; CHANGELOG, ARCHITECTURE (:600, :1572) and MILESTONES say exactly what is signed.

**F5.3 Owner: OD-45 per proposal** - owner, S. Depends: F5.2. **WAITS ON OWNER**. Yes answers are
built with E6, E7 or E8 in 0.6.0.

**F6.3 Owner: read the three texts** - owner, S. Depends: F6.1. **WAITS ON OWNER** (OD-40, OD-41,
OD-42).

**F6.2 Apply the approved website text** - T1, small-task, S. Depends: F6.1, F6.3, A9.2-website.
**WAITS ON OWNER** (approval). Done when: the website draft PR carries exactly the approved text and
the publishing date; nothing published by Claude.

**F7-decide Owner: OD-34** - owner, S. Not blocking: the default (keep) is built in F7.3.

**F8.3 Owner: baseline numbers** - owner, S. Depends: F8.1, F1.3. **WAITS ON OWNER**.

**F8.2 Read the numbers into the defaults** - T2, builder, S. Depends: F8.1, F8.3.
**WAITS ON OWNER** (F8.3, and D1.2-owner for D1). Done when: each number-driven default (D1 on/off,
D5.1's sentence, the Talk wait) links the measurement row it used, and any contradiction is said.

**D1.2-owner Owner: measure n-gram on the RX 9070 XT and the M5** - owner, S. Depends: D1.2.
**WAITS ON OWNER**: both tables pasted into d1-faster-replies.md. Then (T2) D1.1 ships on by default
only at 15% or more on both machines and never slower on a plain prompt; otherwise off or left out,
with the measured numbers in the CHANGELOG.

**E10.5-live A real Ollama thinking-off check** - T2, builder, S. Depends: E10.5.
**WAITS ON OWNER**: an approved Ollama install on this Mac with a safe way to run the app, or the
owner runs the chat on the PC and reports.

**A2.2 New Allow all asks: script runners, programs by path, package installs** - T4,
critical-builder, S. Depends: A2.1. T4 read.
**WAITS ON OWNER**: built only if OD-3 = yes (option a; option c for the tighter fallback). Done
when: after outside content, those commands ask with their own reason; npm test / run, make, cargo
build / test stay allowed; Ask first and Full access unchanged; docs switched to the A2.2 wording and
a Changed entry replaces the Known limit.

**A2.3 Card words for the new reason** - T1, small-task, S. Depends: A2.2.
**WAITS ON OWNER** (OD-3 = yes). Done when: the card shows `APPROVAL_REASON_RUNS_CODE`; tsc and
vitest pass.

### Release steps (after every item above is done or explicitly waiting)

**R1 Version 0.5.0 everywhere** - T1, small-task (haiku), S. Cargo.toml and Cargo.lock,
package.json and package-lock.json, tauri.conf.json, `the_version_is_the_same_everywhere`.

**R2 CHANGELOG and docs** - T2, builder drafts and reviewer checks every claim, S. The 0.5.0 entry
with honest Known limits (what was tried on the Mac here, what the owner tried, which safe defaults
shipped); README, ARCHITECTURE.md and SECURITY.md where items changed them; docs_test.py passes.

**R3 Whole-release review** - T2, reviewer, M. Over `git diff main...claude/0.5.0`, against every
item's done-when, the docs, the CHANGELOG's honesty and the screenshots; fix, check, review again.

**R4 Report to the owner** - what works, how to try each thing (the release's hand checks), what was
tested here and what was not, the known issues, the decisions still waiting, and the choices made.
No merge, tag or release until the owner says so.

## Tally

106 tasks before the release steps: T1 38, T2 47, T3 8 (A1.2, A2.1, A8.4-design, B1.0-design,
B1.1, B2.0-design, B3.0-design, C2.0-design), T4 4 (A1.1, A2.2, F3.3, F4.2a), owner 9. Not built
under the safe defaults unless the owner answers: A2.2, A2.3 (OD-3), F3.6 (OD-7), F4.2a (only if the
branch run needs it). Waiting on the owner's results: F1.4, A8.4-design, A8.4, F2.4, F3.4, F4.2b,
F4.4, F6.2, F8.2, the D1.1 default, E10.5-live.
