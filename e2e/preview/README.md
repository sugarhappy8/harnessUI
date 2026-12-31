# Studio preview harness

Renders the **real** harnessUI app (`src/App.tsx`, with the sidebar, Studio, Settings, the
Models dialog) in a plain browser, with Tauri's IPC mocked by `@tauri-apps/api/mocks`
(`mockWindows` + `mockIPC` with `shouldMockEvents`), and takes screenshots of every Studio
screen with Playwright in the light and dark themes. It exists so that each change to Studio's
look can be shown as a before/after pair (design 10.5).

Nothing in `src/` is changed or mocked at module level: `src/lib/ipc.ts` and
`src/components/studio/api.ts` call `invoke()` as in the app, and `mock/ipc.ts` answers.

The harness is not part of the app: `tsconfig.json` (`include: ["src", "vite.config.ts"]`), the
app's `index.html` and `vite build` never reach it, and vitest finds no tests in it. PNGs are
never committed: they go to `.cache/preview/` (ignored).

## Files

| File | What it is |
| --- | --- |
| `vite.config.ts` | Vite with the app's plugins (React, Tailwind 4), **root = the repo**, port 5199 (`PREVIEW_PORT`). |
| `index.html`, `main.tsx` | The page `/e2e/preview/index.html`: the app's own `main.tsx` with the mocks installed first. `?view=studio` opens Studio. Voice has no such flag: open it with the sidebar's Voice button or Ctrl+J. |
| `mock/ipc.ts` | The mocked backend: one `case` per Tauri command. Unknown commands answer `null`, are logged once (`[preview] unhandled command ...`) and collected in `window.__preview.unhandled`. |
| `mock/data.ts` | The records, built from `src/components/studio/fixtures/models.ts`: its cloud models, installed models (a generic SDXL model, an untested one, one that needs set-up) and a LoRA; plus an SDXL inpainting model, a second and a third LoRA (one of an unknown model type), Hugging Face hits and repositories (a supported one, an OpenRAIL one, a Lumina 2 one that cannot run, a Wan 2.2 A14B one with 15 quantisations, a LoRA one), set-up plans, finished runs, one local run in progress, chats and a loaded chat model. |
| `mock/pictures.ts` | Sample pictures, drawn on a canvas per output id (PNG full size, JPEG thumbnails). |
| `mock/chats.ts` | The chats, one per state of the chat screen (0.3.0), and the reply that is written piece by piece when a message is sent. |
| `mock/modelSettings.ts` | The facts of Settings for this model (0.5.0 D1.1), answered with `?modelsettings=1`: one model file's choices, what they come to at launch, the fit marks and the picture of where it goes; Save keeps the choices and Reset to defaults forgets them. |
| `shoot.mjs` | The Playwright script: each screen from a fresh page, driven by clicks and typing; measures each screen. |
| `pairs.mjs` | One HTML page with each screen's before and after, side by side, in both themes: first the five pairs design 10.5 names for the owner (main view `a`, model sheet `b`, Get models `c`, a result's detail panel `d2`, grid `g`), then every screen. |

Query flags: `?view=studio` (open Studio), `?empty=1` (first use: nothing installed, no
endpoint, no runs), `&fits=0` with it (nothing in the catalog fits this computer either),
`&pictures=1` with it (the picture models stay installed; no video model is installed or fits),
`?cantopen=1` also shows Browse's Recommended for this computer, estimated sizes and fit on search rows, and a catalog name for the first chat model. It opens Models (`window.dispatchEvent(new CustomEvent("app:open-models", { detail: "browse" }))`, or `installed`, `compare`) on the owner's Inkling 2 repository with its real file list and a made-up kind this version does not know (`mock/chatModels.ts`): a search card with the hint, the repository's page, an Installed row and a Compare column for a model that cannot open yet, beside one that opens, `&checks=slow|mixed|limited` with it (how the checks of a repository page's files answer once the page shows: never, so the rows say "Checking…"; with one file in an early layout and one not read in time; or with no verdict, as under a Hugging Face rate limit; left out, at once, every file opens), `?notice=0` (the local-model notice never accepted, so the first download shows it),
`?firstrun=voice` (the chat's first run, whose *Use a model file from this computer* picks a voice model's file,
which the backend refuses), `?firstrun=models` (the first run with three untested suggestions: a long
"good for" list with a publisher's quote, one already downloaded, one that does not fit).
`?names=1` puts a repository whose files share their names first among the picture results
(`someone/Z-Image-Turbo-two-versions`: two main files and two decoders, each pair with one
name, in folders of their own), to show in its detail panel what tells them apart; it also
installs two files of one repository, which get one model name, and downloads two more, to show
what tells them apart on Get models' cards, in the model sheet and in the downloads lists; and
(Task M1) two files of one name added from this computer from two folders, one of them fetching
its extra files, which say their folders.
`?cut=1` puts a repository whose four files' names differ in two places far apart first among
the picture results (`someone/flux-dev-long-names`), so a tile too narrow to show both shows each
name whole, clipped at its edge with an ellipsis; (Task M1) it also installs four files of one
repository whose long names differ only at their end (two of them run last, on the model sheet's
Recent tiles, the others its rows), and downloads two more, so the model sheet and both downloads
lists show them cut in their middle.
`?wait=line` makes the loaded model's restart wait for a reply, so the chat header shows the
waiting line with its Cancel (under the ready line, or under "Not loaded · Load" in a chat on
another model); `?wait=studio` makes a load wait for a local Studio job, so the header says
Studio is using the graphics card.
`?load=arch` makes the loaded model's load fail as a file of a kind this version's runner has not
learned fails (the header offers another model, no Try again); `?load=memory` makes it fail for
want of memory (Try again can work). Both carry the backend's own words.
`?toolname=long` gives the first tool of *Vulkan or ROCm on a 7600?* a long name of one word, as an
MCP server's tool has (`github__list_pull_requests_for_repository`).
`?dropped=1` says rea is installed and the chat's Reverse engineering group is off: a program
file dropped on the window (`window.__preview.emit("tauri://drag-drop", { paths, position })`)
goes into the message box with a note to turn the group on, and a second one gets a note with
*Add a folder…*.
`?approval=fullAccess` (or `allowAll`) starts every chat in that approval mode, so the chat header
shows *Whole computer* and *Full access* in words, its widest buttons. `?cloud=1` (0.5.0) makes
every chat go to a server on the internet, so the header shows the Cloud mark beside the model's
name: the two together are the widest header there is.
`?modelsettings=1` (0.5.0 D1.1) gives Settings for this model its facts (`mock/modelSettings.ts`): the
chat's *Model for this chat* menu then opens the panel, from the settings button of a model, with its
*Faster replies* row right under *Keep the model in memory*; Save and Reset to defaults keep and
forget the choices, and a change the loaded model has to restart for turns *Apply and restart* on.
Left out, the mock answers nothing for the panel, as it always did, so no other screen changes.
`shoot.mjs --only 'd11-*'` shoots it at the three sizes: as it opens, and with Faster replies On.
`?speedup=offered|on|unreadable` (0.6.0 D1.5) enables Settings for this model with a speed-up file
offered (and shows the Installed row availability line), downloaded and on (with before/after
measured speeds), or remembered as unreadable (with the warning and *Use the speed-up file again*).
`?speedtest=running|done` (0.6.0 D5.3b) exposes both Vulkan and ROCm in Settings → Local models so
the *Measure each engine* block appears and either holds in progress with Stop (`running`) or
returns a finished Vulkan vs ROCm report (`done`), with multi-engine measured speeds shown in the
model picker and Installed rows.
`?talklive=1` (0.6.0 D7.3) opens Talk in the `hearing` phase with live partial words shown muted
under the circle (`Words heard so far`).
`?compare=reasoning` (1.1.0 V7) gives Compare answers a first column with its reasoning and its words,
and a second with only its reasoning so far (`mock/compare.ts`). `shoot.mjs --only 'v7-*'` shoots the sheet
at the three sizes; at 720 x 480 it scrolls to the second column.
`?connect=sharing|paired|unreachable|busy|blocked|window|pair-request` (0.6.0 CN1) exercises
Settings → My computers, the model menu's *My computers* group (including remote model load),
the chat header computer chip, the host *Using* bar + *Used by* status indicator, the blocked
Local Network callout, an open pairing QR/code window, and the host pairing approval dialog.
`?real=1` answers Get models with real backend answers captured from Hugging Face
(`src/components/studio/fixtures/real/`: the search for "qwen image uncensored" and the
repositories saved there), and `&crash=detail` with it takes the parts out of their plans, so a
model's page throws while it is drawn and shows its error notice. `?crash=root` draws a part that
throws at once, to show the whole window's error notice (0.2.1). The page installs the app's
Trusted Types policy as `main.tsx` does; serve the built page with the CSP of
`src-tauri/tauri.conf.json` as a header to check a screen under the app's real rules (the dev
server sends none). `window.__preview` exposes `useStudio`, `useApp`, `state` (the mock's
data) and `emit(event, payload)` to send a backend event such as `studio-progress`.

## The chat's states

Each chat in the sidebar holds one state of the chat screen (`mock/chats.ts`): *Refactor the
download queue* a short exchange · *Lisbon in March* several turns, a long reply with headings,
lists, a wide table and a small one with a column set to the right, a quote, a link, inline code
and code blocks with and without a language, a reply by a model the list no longer holds and one
stored without its model · *Vulkan or ROCm on a 7600?* tool calls (done and failed), a reply's
thinking, a reply that no longer fitted (a notice with its choices, 0.5.0 B3.3) and then a reply cut
off part-way (Continue, 0.5.0 A3.2) ·
*Regex for nginx access logs* what must not break the column
(a 128-character word, a wide table, a long line of code, right-to-left and mixed text) ·
*Summarise the release notes* messages with a picture, a document and a mention, and one with two
versions · *Sourdough schedule* no message yet. With no chat opened the page shows the welcome
screen.

Sending a message (or *Regenerate*) stores it and writes a reply back in small pieces, about 40
a second, as a local model does; *Stop* ends it. With `?hold=1` the reply stops part of the way
and stays "being written", so the state can be shot. With `?unstored=1` the reply is written to its
end and nothing is stored for it (read aloud, what was queued is still read, Task FW1).

The message box's states: `@` in the box finds a few files and a function of a project folder.
`?gap=1`: the app never answers whether a message's mentions can be read, so a message with a
mention stays on its way (Send waits). `?refuse=1`: the app refuses every message, as it does when
it cannot take one: the box keeps it and the line above says why. `?agent=run`: a reply first
runs a command, whose output comes line by line (with `hold=1` it keeps running). `?agent=ask`: a
reply first asks to write a file, with an approval card, and goes on once the card is answered.
The local model of the mock reads no pictures, so a picture in the box shows why Send is off.

The chat list (0.5.0, A6): `?chats=734` makes the mock hold that many chats, the ones above first and
then older made-up ones (at most 5000). The sidebar asks for its first 500 and says "Search 734
chats" in the search box; because the list came back full, it ends with *Show older chats*, which
adds 200 a press. The mock's `list_chats` slices to the `limit` the page sends (500 when none) and
`count_chats` answers how many it holds. Archiving a chat (1.1.0) lasts until the page is loaded again:
both leave archived chats out, or answer with those alone when the page asks. A full page gets no row when the total says that it holds every
chat: `?chats=500` has none, and `?chats=700` loses its row at the first press. `shoot.mjs --only
'a6-*'` shoots it: the end of the list as Windows and as a Mac, and the list after two presses,
when the row is gone.

A search in the chats (1.1.0), from the list's box or the command palette (Ctrl+P), looks in the
titles and in the messages of the chats named above. `?chatsearch=slow` answers it after three
seconds and `?chatsearch=fail` with an error. `shoot.mjs --only 'v4-*'` shoots the palette at the
three sizes: the open chat's actions, what a search finds, the search under way and failed, the
personas (`?personas=1`) and the dialogs it opens.

Studio's engine (1.1.0): `?engine=missing|partial|downloading|unpacking` draws the Windows engine
pack in that state (30 MB to download), which a Mac never has; Cancel in the preview ends the
download with no error.

Reading aloud (0.3.0): a finished reply's *Read aloud* speaks it a piece at a time; the flags
are under Voice's states below (`&speak=`, `&readaloud=1`, `&voiceengine=processor`).

## Voice's states (0.3.0)

Voice opens from the Voice tab in the sidebar or with Ctrl+J; there is no `?view=voice`. Its
records are the fixtures of `src/components/voice/testing/fixtures.ts`, in the shapes of the
Voice contract (`src/components/voice/types.ts`), and the Voice block of `mock/ipc.ts` answers
its commands. `__preview.voice` (on `window`) holds the mock's records.

What is installed and made:

- No flag: a model of each kind, as the real engine has them (Kokoro with many named voices,
  Chatterbox Turbo with one voice and cloning, Qwen3-TTS with none of its own and cloning,
  never loaded yet, Soprano with one voice and no cloning), two voices the person made, and a
  clip in every state (working, done, stopped, failed).
- `?voice=none`: a new user's Voice, with no voice model installed; Read aloud in a chat is
  refused as the backend refuses it, and its button opens Voice. `?voice=model`: Kokoro alone,
  no voice of the person's, nothing made yet. `?voice=clones`: the same with Chatterbox Turbo,
  which clones.
- `&voices=0`: none of the person's voices. `&model=qwen3-tts-1.7b-base`: that suggested model
  is the default in the preferences, so Voice opens on it without it ever having been loaded.
  `&kokoro=54`: Kokoro has its real 54 voices, for the voice picker with a long list.
  `&kokoro=unloaded`: Kokoro was never loaded, so its voices are not known yet.

Making clips:

- `&clips=12`: that many finished clips in place of the four; with `&page=5` they come five a
  page, so *Show older* shows (the backend's page is 30, the default here too).
- `&voicedownload=full`: the first Download of a suggested voice model is refused for want of
  disk space, in the backend's words; the next one starts.
- `&prepare=hold`: a model picked or opened in the voice picker stays at "Getting this model's
  voices…" until the page calls `__preview.releaseVoicePrepare()`.
- A clip made with *Create* is spoken piece by piece by itself, once no older clip is being made
  (one clip at a time, first in first out, as the backend makes them); the fixture's working clip
  moves only when told: `__preview.stepVoiceClip(id)` speaks its next piece and
  `__preview.failVoiceClip(id)` fails it, so a clip made beside it waits until then.
  `__preview.failVoiceBytes(id)` makes a clip's sound unreadable, and `failVoiceBytes(null)`
  clears that.

Making a voice:

- *Choose files* in *Make a voice* answers two recordings, one of which cannot be read
  ("voice-memo.ogg"); `__preview.dropFiles(paths)` drops files on the window instead. Reading
  them finds 74 seconds of speech; `&speech=7` finds that many (under 10 the hint shows, under
  5 Next stays off). A name the person already has is refused, as the backend refuses it.
- `&sample=fail`: the sample after Save cannot be spoken.
- `&voicedelete=stuck`: deleting a voice deletes it, but its recording cannot be removed, as the
  backend says it.

Get models:

- Any search answers the fixture's results (those whose name holds the words, else all): one
  that clones, one with built-in voices, one with one voice, one not tried yet, one that makes
  songs, a gated one and one whose files were not read yet (its page takes a few seconds).
- `&search=limited`: Hugging Face limits requests. `&search=offline`: it cannot be reached.
  `&search=empty`: it finds nothing. `&search=slow`: the answer takes four seconds.
  `&unread=1`: the page of the one whose files were not read yet comes back with them still
  not read, as when Hugging Face limits file reads.
- The gated repository's page is refused for want of a token unless `&hftoken=1` (a token is
  saved). `&hftoken=wait`: whether a token is saved is never told.
- A suggested model's download moves by itself; `__preview.finishVoiceDownload("kokoro-82m")`
  finishes it (the fixture's catalog ids: `kokoro-82m`, `soprano-1.1-80m`,
  `qwen3-tts-1.7b-base`, `chatterbox-turbo`). A repository's download moves by itself too, and
  `__preview.finishVoiceRepoDownload(repo)` finishes it.
- `__preview.refuseVoiceRepo(how)` refuses every page read from then on, for want of a
  connection (`"offline"`), a token (`"token"`) or the model's terms (`"terms"`); `null` reads
  again. `__preview.deleteVoiceModel(id)` deletes an installed model, as the backend says it.
- *Add a model file* answers a voice model's two files. `&addfiles=one`: the model file alone,
  its speech part found beside it. `&addfiles=cant`: a file with no speech part.
  `&addfiles=inside`: two files already in the models folder. `&addfiles=many`: three files.
  `&addfiles=cancel`: the chooser is closed after a moment, with no file.

Reading aloud and the engine:

- `&speak=hold`: each piece of a reply read aloud stays at "Getting the voice ready…" until the
  page calls `__preview.releaseVoiceSpeak()`, or *Stop reading* cancels it, as the backend does.
  `&speak=fail`: the voice engine stops while it speaks, in the backend's words.
- `&readaloud=1`: *Read replies aloud* is on, so a sent message's reply is read as it is written
  (with `hold=1` it stays being written).
- `&voiceengine=processor`: the voice engine runs on the processor while Studio is working, so
  its note shows.

## Speaking instead of typing (0.4.0)

The microphone button sits in the chat box and in Voice's box; the mock answers the dictation
commands (`dictate_*` in `mock/ipc.ts`). The recorder itself is the browser's: the page asks for
the real microphone when the button is pressed.

- No flag: the speech model is installed, and every recording or attached audio file turns into
  the same sentence after a moment.
- `?dictate=none`: the speech model is not on this computer yet; a press says where to get it,
  and Voice → Get models offers it. Its download moves by itself, and
  `__preview.finishDictateDownload()` finishes it.
- `?dictate=quiet`: every recording is heard as silence, in the backend's words.
- `?dictate=nooffer`: the catalog offers no speech model, so Get models shows no card for it.

## Talk (0.4.1)

The Talk button sits beside the microphone in the chat box; pressing it puts the talk panel in
the box's place. The page has no microphone, so only "needs" is driven through the UI:
`?dictate=none&voice=none` and the Talk button list the speech model and a voice model, each with
Download. The phases after it are set in the store as Talk would set them, with nothing listening:
`__preview.showTalk(phase)` (`listening`, `hearing`, `turning`, `thinking`, `speaking`,
`waiting`, `paused`, `failed` for a pause with a reason, `checking`, or `notCaught` for listening
with "I didn't catch that" in place of the line, 0.5.0 A8.1); End ends it.
`__preview.showTalk(phase, mode)` with a second argument (`ask`, `allowAll` or `fullAccess`, 0.5.0
A10) first puts the open chat in that approval mode, as the header's menu does (the mock keeps it),
so the panel's warning line, its *Ask first for this chat* button and the header agree; without it
the chat keeps the mode it has (`?approval=fullAccess` or `?approval=allowAll` starts every chat
in one).
`__preview.useTalk` is the store. The `t-*` screens of `shoot.mjs` take the button and each phase
at 1200x800, 1024x768 and 720x480, with motion on (the circle at its size for the level), and
`t-hearing-still-*` with reduced motion (colour only): `--only 't-*'`. `t-listening-fullaccess-*`
and `t-listening-allowall-*` take listening in a chat set to Full access and to Allow all;
`t-listening-nochat-fullaccess-*` and `t-listening-nochat-allowall-*` take Talk on the first
screen, with no chat open, and the mode every chat starts in set by `?approval=` (the line shows
it, with no button).

## The shortcut sheet (0.5.0)

`Ctrl+/` (`⌘/` on a Mac) opens the sheet: five groups, each a heading and a table, keys drawn as key caps. It is
taller than a small window, so it scrolls inside its dialog; the screens show its top. The mock's
stop hotkey is the app's own default (`Control+Alt+Backspace`), the longest row the sheet draws.

The `y20-shortcuts-*` screens of `shoot.mjs` take it as a Windows computer
(`y20-shortcuts-1200`, `-1024`, `-720`) and as a Mac (`y20-shortcuts-mac-1200`, `-1024`, `-720`),
at 1200x800, 1024x768 and 720x480: `--only 'y20-shortcuts-*'`, or `'y20-shortcuts-mac-*'` for the
Mac's. The app asks the computer once, when the page loads, whether it is a Mac
(`src/lib/shortcut.ts` reads `navigator.platform`), so a screen with a `platform` sets it with an
init script (`context.addInitScript`, which runs before the page's own scripts) to `"Win32"` or
`"MacIntel"`. Both are set, never left to the machine the shots are taken on: Playwright's
Chromium on a Mac says `MacIntel` by itself. No other screen sets it. The init script changes
only what the page reads; the fonts and the window are the host's, so a Mac shot shows the Mac's
words and keys, not how a real Mac draws them.

## Refresh catalog refused (0.5.0)

`?catalog=newer-app`: *Settings → General → Model catalog → Refresh catalog* finds a release whose
catalog is made for a newer harnessUI, and the notice under the button says so, as the backend
refuses it. Left out, Refresh catalog answers that the catalog is up to date. The
`f3-catalog-newer-app-*` screens of `shoot.mjs` take the notice at 1200x800, 1024x768 and
720x480: `--only 'f3-catalog-*'`.

## The app at 150% (0.5.0)

Ctrl or ⌘ with + and - zoom the main window (`zoomHotkeysEnabled` in `tauri.conf.json`), and a
zoomed page is a smaller window for its layout: at 150% the smallest window, 720x480, is 480x320
for the page, and `innerWidth`, the media queries, `vw` and `vh` follow that. `shoot.mjs
--zoom 1.5` shoots any screen so: the page is laid out in a window 1.5 times smaller and drawn 1.5
times larger (`deviceScaleFactor` is the scale times the zoom), so a picture has the size of the
window it stands for. A `zoom` style on the root element does not do it: Chromium scales `vw` and
`vh` with it, so a box of `92vh` is taller than the window and every dialog looks cut off, and the
media queries see the unzoomed width. Pictures shot with the option get `-zoom150` at the end of
their name; `--zoom` takes any factor from 0.25 to 5.

The `e1-zoom150-*` screens set their own zoom and take the app at 150% in the three sizes of the
plan, as a Windows computer: `chat` (the widest header: *Whole computer*, *Full access* and the
Cloud mark, with `?approval=fullAccess&cloud=1`), `gate` (a chat on another model than the loaded
one: Load and Continue above the message box), `tools` (the same with a long model name, and the
tool cards), `toolsrefused` (a chat on a model whose server turned the tools down,
`?toolsrefused=1`: the line above the message box, which is one row with *Try tools again* in a
short window), `panel`, `welcome`, `list` (the chat list shown with *Show chats*, where a window
too narrow for it has folded it), `studio`, `studiogrid`, `voice`, `models`, `settings`,
`shortcuts` (with its three zoom rows), `sysprompt` (the chat's System prompt), `undo` (the
question before *Undo file changes* over a reply that changed twelve files, `?changes=12`),
`confirmrun` (Studio's *Make this video?*), `reverse` (Settings → Reverse engineering → Download, `reverse_status` in the mock: nothing
installed), `slideover` (Studio's settings panel with Advanced open) and `firstrun`
(`?firstrun=models`): `--only 'e1-*'`, or `'e1-zoom150-chat-*'`.
Each run notes what a person needs and cannot reach, and the table fails for it under `--strict`
while the picture is still taken: the close button of every dialog (which is then pressed, and the
dialog opened again for the picture), the chat header's three marks, the message box and its
Send, the gate's Load and Continue and the tools line's *Try tools again* (each with a line of
room, 32 px, for the messages above it; for the tools line also the message box with its hint
under it, wholly in the window), Get models and Create in Studio and Voice, the Panel's Close,
the first run's heading and its last button.
The four dialogs of `sysprompt`, `undo`, `confirmrun` and `reverse` are taller than a small
zoomed window, so each also notes that its title and its buttons are on screen; at the end of
every state each open dialog is wholly inside the window, whichever it is, and none scrolls with
nothing in it to scroll to (a dialog that is a scroll container whose children all end inside its
box, yet has room to scroll: what the `sr-only` labels in the settings panel's body did to the
base-layer rule before it left the columns alone; `slideover` is where it shows). Where the Panel
covers the chat (a page under 680 px wide, `panel` at 720x480) the run notes that the keyboard is
not on one of its tabs as it opens, that the chat under it is not `inert`, a stop of Tab or
Shift+Tab in that chat, and, after Enter on *Close the panel*, that the keyboard is not back on
the *Panel* button (the harness runs with Reduce motion on, where a transition held it back once).
`studio` notes that Studio's pictures have under 160 px of the window's height in what scrolls
them, and that its newest card shows under 120 px of itself when scrolled to; `studiogrid` (the
grid in Select mode) notes the same room, a tile's box that cannot be clicked, and a Selection
bar that cannot be scrolled into the window; `voice` notes that its clips have under 64 px.
A window under 616 px for the page starts without the chat list (Show chats shows it), so the
helpers of `shoot.mjs` show it themselves where a screen picks a chat from it (`showList`), and
open Settings and Models by their keys where there is no list to press.

`?changes=12` gives the reply of *Vulkan or ROCm on a 7600?* that many changed files (two without
it), so *Undo file changes* asks its question over a long list.

## The Panel's Artifacts tab (0.5.0)

`?artifacts=1`: the Panel's Artifacts tab holds documents (`mock/artifacts.ts`): "Refactor the download
queue" has three, with versions to step through, and "Lisbon in March" has two. Left out, the tab
says nothing has been made yet, as it always did. The `b21-artifacts-*` screens of `shoot.mjs` open
the Panel, open the second artifact, go to the Task tab and back to Artifacts, and take the tab at
1200x800, 1024x768 and 720x480: `--only 'b21-*'`. The tab remembers what was open, so the second
artifact is still open (before 0.5.0 it came back on the first).

## Talk's pause setting (0.5.0)

*Settings → Voice → Talk → How long a pause ends my turn* (Short, Normal, Long; Normal until it is
chosen) is saved through `voice_set_prefs`, which the mock answers by merging the change into the
prefs, so a click on Long shows Long chosen. The prefs start from `PREFS` in
`src/components/voice/testing/fixtures.ts`. The `a8-pause-*` screens of `shoot.mjs` take the page
scrolled so that the Talk section is at the top, as it opens (`a8-pause-1200`, `-1024`, `-720`)
and after a click on Long (`a8-pause-long-1200`, `-1024`, `-720`), at 1200x800, 1024x768 and
720x480: `--only 'a8-pause-*'`. A build without the Talk section (a "before" run) is scrolled to
its Voice engine section instead, which the Talk section sits above.

## A chat that has grown too long (0.5.0)

*Vulkan or ROCm on a 7600?* holds a reply that no longer fitted (`context_full`). Its notice is
amber: *Summarise and continue in a new chat* is its one main button, *Start a new chat* and
*Model settings* are links beside it, and *Regenerate* stays quiet under it. Summarise is offered
under the newest reply only, and in the chat as it stands the reply cut off part-way (A3.2) comes
after the one that no longer fitted, so two flags make the screen. `?toolong=1` ends the chat at the
reply that no longer fitted, so that is the newest. `?loaded=long` answers `runtime_status` with the
model that chat is on (the one with the long file name) as the loaded one, so no card asks to load
it; left out, the loaded model is Qwen3-8B, as before. The `b3-toolong-*` screens of `shoot.mjs`
open the chat with both flags and take it as it opens, at its bottom, at 1200x800, 1024x768 and
720x480: `--only 'b3-*'`. With `--strict` a `b3-toolong` screen fails when the reply has no notice
holding its buttons, the notice is cut off at a side, the one main button of the chat is not
Summarise, the links are not Start a new chat and Model settings, or a red alert is drawn in the
chat. Without `--strict` it is shot as it is, so the same screen can be taken from a build that
has none of this (a "before" run). While the chat list is still shown at every size (before 0.5.0
B1.2 folds it), the notice at 720x480 wraps and its first line is under the header.

## A model server that turned the tools down (0.5.0)

`?toolsrefused=1` puts *Refactor the download queue* on `llama3.2`, a model of an endpoint on this
computer's network (`remote:3:llama3.2`), and makes the app remember that this model's server
turned the tools of connected servers down: `tools_refused_models` answers that model, so the chat
shows a line above its message box, "This model's server turned down the tools from your connected
servers, so they are off for this model until you quit or try again.", with *Try tools again*.
`tools_refusal_forget` forgets the model and sends `tools-refusal-changed` with the list as it is
then, as the app does, so pressing the button in the preview makes the line go and puts the keyboard
in the message box. Left out, no server has refused and `tools_refused_models` answers an empty
list. The `a7-toolsoff-*` screens of `shoot.mjs` take the chat with the line, and the `a7-toolsagain-*`
screens press *Try tools again* and take the chat after it, at 1200x800, 1024x768 and 720x480:
`--only 'a7-*'`. With `--strict` an `a7-toolsoff` screen fails when the chat has no line, the line is
in the header, cut off at a side or not above the message box, is set under 14 px, or its one button
is not *Try tools again*; an `a7-toolsagain` screen fails when the line stays after the button or the
keyboard is not in the message box. Without `--strict` they are shot as they are, so the same screens
can be taken from a build that has none of this (a "before" run: the chat is on the local model there,
with its own header, and no line). The line is meant to stand until *Try tools again*, so it must
not take the window from the messages: in a short window (under 28rem high for the page: the
smallest window at 150%, 480x320) its sentence is cut with an ellipsis and shares one row with the
button, as the gate's buttons do, and the `toolsrefused` state of the `e1-zoom150-*` screens above
fails when the messages are left under 32 px or the message box is cut off at the window's edge.

## Models → Installed rows (0.5.0)

Each row of *Models → Installed* is titled by its model's name (B18.1): a catalog model by its
catalog name, any other by its file name. Beside the size sit only what the model can do (*tools*,
*thinking*, *vision*, *remembers about N words*). The file name, repository, quantization, exact
token count, *uses part of itself at a time* and *imported* are under a *Details* fold on the row,
shut until it is pressed. `?cantopen=1` gives the first model its catalog name (*Qwen3 8B*) and
adds a third row with a 75-letter file name; the second row keeps its file name as its title. The
`y18-installed-*` screens of `shoot.mjs` open Models on Installed and press the first row's
*Details* (`y18-installed-1200`, `-1024`, `-720`); the `y18-installed-long-*` screens press the
third row's, whose file name must fit or wrap inside the row (`y18-installed-long-1200`, `-1024`,
`-720`). At 1200x800, 1024x768 and 720x480: `--only 'y18-*'`. With `--strict` a screen fails when the
first row is not titled *Qwen3 8B*, a quantization or file name sits beside a size, the pressed
*Details* is not open (or another one is), it lacks the file name or the token count, or it is cut
off at a side of the dialog. Without `--strict` a screen is shot as it is, so the same screens can be
taken from a build from before the change (a "before" run, where no row has a *Details*).

## The browser downloaded for the agent (0.5.0)

*Settings → Browser → A browser for the agent*, on a Mac. `?browser=old` (the default) has a build
older than the app's installed (150.0.0.0 against 157.0.8103.50), so the card says "The agent's
browser is out of date (...)" and has *Download the new version*. `?browser=current` has the pinned
build installed and the card says nothing about it. `?browser=none` has nothing downloaded and no
browser found, which is the first download's offer. A press on the button moves a pretend download
by itself in about a second, then installs the pinned build and the card says "The new browser is
ready."; `&browserdownload=hold` stops it at 40% until `window.__preview.finishBrowserDownload()`
is called (or Stop is pressed). `browser_status`, `download_agent_browser`,
`cancel_agent_browser_download`, `remove_agent_browser`, `set_browser_settings` and
`choose_browser_path` are answered by `mock/ipc.ts`. The `e83-browser-*` screens of `shoot.mjs` take
the card at the top of the page, as it opens (`e83-browser-old-1200`, `-1024`, `-720`), with the
download held (`e83-browser-downloading-*`), once it is done (`e83-browser-done-*`) and with the
current build (`e83-browser-current-*`), at 1200x800, 1024x768 and 720x480: `--only 'e83-*'`. A
build without the button (a "before" run) shows its own paragraph about the newer build instead.

## Usage and speed (1.1.0)

*Settings → Diagnostics → Usage and speed* counts what the models have written. The mock answers more
models the further back it looks: three in the last 30 days, five for all time (one that recorded no
numbers, and the replies that name no model). `?usage=many` adds eighteen deleted models, more than
the table's box holds, `?usage=none` has nothing recorded, `?usage=slow` counts for four seconds each
time and `?usage=fail` cannot count. The `v3-*` screens of `shoot.mjs` take the card at 1200x800,
1024x768 and 720x480 (`--only 'v3-*'`): as it opens (`v3-usage`), all time (`v3-all`), and with each flag
(`v3-many`, `v3-none`, `v3-slow`, `v3-fail`). With `--strict` a screen fails when the page scrolls
sideways, the table is wider than its card or higher than the page, or many models do not scroll in
their box.

## Archive in the chat list (1.1.0)

A chat row's actions and the header's More menu archive a chat, and the chat list's **Archived** switch
shows the archived ones. The `v2-*` screens of `shoot.mjs` take these at 1200x800, 1024x768 and
720x480 (`--only 'v2-*'`): a row's actions with Archive (`v2-row`; `v2-project-row` with `?projects=1`,
where a row has five buttons), the More menu (`v2-more`, and `v2-archived-more` for an archived chat,
with Unarchive), the switch once a chat is archived (`v2-switch`), the list with every chat
archived (`v2-all-archived`), and the archived view: the list (`v2-archived`), a row's Unarchive
(`v2-archived-row`), a search (`v2-archived-search`) and none left (`v2-archived-empty`). Each screen
archives through the page's own buttons. With `--strict` a screen fails when the switch or a row's
actions are cut off, a row's actions cover its title, the search box's hint is cut off, the list with
every chat archived does not say so, or, after a row went, the focus is not where it should be.

## Run it

From the repo, with `node_modules` installed:

```bash
npm run preview:serve &                       # http://127.0.0.1:5199/e2e/preview/index.html
npm run preview:shoot                         # -> .cache/preview/after/ (one PNG per screen and theme) and a table
npm run preview:pairs -- .cache/preview/before .cache/preview/after   # -> .cache/preview/pairs.html
pkill -f "e2e/preview/vite.config.ts"
```

`shoot.mjs [--only ids] [--themes light,dark] [--scale 2] [--zoom 1.5] [--out DIR] [--base URL] [--strict]`
(an id ending in `*` takes every screen whose id starts with what comes before it).
The default output is `.cache/preview/after`, at 1280x800 and scale 2.

After each screen the script records the **commands the mock did not answer**, whether the page
scrolls **sideways** (`document.scrollingElement.scrollWidth > innerWidth`), and the **body
share**: the share of visible text characters set at 14 px or more. It prints them as a table.
With `--strict` it exits 1 on an unanswered command, any sideways scroll, or a body share under
0.5 on a Studio screen (every screen but `i`, `i2` and `x1`-`x4`): design 10.4, "at least half
of each screen's text is at body size" and "the 900x650 narrow window must not scroll sideways".

Playwright is not a dependency: `shoot.mjs` loads a global install with its Chromium, or the
path in `PLAYWRIGHT_PATH`. No browser download is needed where Playwright's Chromium is
preinstalled.

To look at a screen by hand, open `http://127.0.0.1:5199/e2e/preview/index.html?view=studio`.

## The before set

The "before" screenshots are 0.1.2 itself: 52 PNGs (26 screens, both themes), captured on
2026-11-24 and described in `docs/dev/0.2.0/studio-critique.md`. They are not committed;
`pairs.mjs` reads them from `.cache/preview/before/`. They are regenerated by running the 0.1.2
harness, committed at `docs/dev/0.2.0/before-harness/` (its mock answers 0.1.2's commands, not
this folder's), in a worktree of `e7dc878` (0.1.2), as its README says, with
`--out .cache/preview/before`.

## Screens taken (`shoot.mjs`)

`a` main view with results and a typed prompt · `b` the model sheet open (the model picker
before 0.2.0) · `b2` after switching to a cloud model (with the "what changed" note) · `c0` the Studio menu · `c` Get
models, the full view (Get local models before 0.2.0; scrolled to its top) · `c2` Get models as
it opens (the same since Task U5: it opens at its top) · `l` Get models at 900x650 · `m` Get
models on its LoRAs chip · `d` Hugging Face results (cards with verdict badges) · `d2` a
supported result opened in its detail panel (Task U6) · `d3` an unsupported result opened ·
`e0` the local-model notice before a first download, over the panel · `e` the review before a
download (the download dialog before Task U6; now Z-Image Turbo's detail panel) · `e2` the card
while downloading (with Pause and Cancel since Task U7) · `p` the top bar's download indicator
open, listing a model downloading, a LoRA downloading and a model ready to use (Task U7) · `e3` the detail panel of a result with 15 quantisations (Wan 2.2 A14B) ·
`e4` the detail panel of an OpenRAIL model with two model types (SDXL) · `e5` a detail panel at
900x650 ·
`f` Advanced open (the side panel, from Settings) · `f2` the whole side panel, docked (tall
1440 px viewport) · `lr` (file `l-loras`) the side panel's LoRAs, opened from the composer's
LoRAs button with two LoRAs added to SDXL, one of them for another model type (Task U8) · `mf`
(file `m-model-files`) the side panel's Files for the untested model (flux-dev-copy, set up as
SDXL), with Z-Image picked as its type: the plan of what that downloads, before it starts · `g` gallery grid (top) · `g2` grid as it opens · `g3` the grid's Select mode with two tiles ticked and its bar of actions (Task U9) · `g4` a tile's actions and prompt, shown as the keyboard reaches it (Task U9) · `h` viewer · `i`, `i2`
Settings -> Studio · `i3` (`i3-settings-local-models`) Settings -> Local models, `i4` (`i4-settings-mcp`) Settings -> MCP servers, `i5` (`i5-settings-diagnostics`) Settings -> Diagnostics, `i6` (`i6-settings-computer`) Settings -> Computer use (0.5.0 E10.2) · `j` main view at 900x650 · `k` Video tab · `o` the SDXL inpainting model
chosen, with its Picture to change and Mask zones · `n` *Add a model file*, from the model
sheet's foot, with the file read · `q` the model sheet at 900x650 (a full-height sheet) ·
`z1`, `z2` first use (empty, the model sheet) · `z3` no model on this computer and none that fits
(`?empty=1&fits=0`): *Get models* (Task U9) · `z4` first use's button, which opens the model that fits in
its detail panel (Task U9) · `z5` the Video tab with picture models installed and no video model
(`?empty=1&pictures=1`): "No video models on this computer yet" (U9 fix round 1) · `x1` chat, `x2` chat model menu, `x3` Models dialog (for comparison) · `x4-720` (file `x4-models-dialog-720`), `x4-1200` and `x4-1024`: the Models dialog at each size, its title and Close models on screen (A4), run with `--only 'x4-*'` · `e1-zoom150-<state>-<size>`, the app at 150% in each of the three sizes (E1.1), the states above, run with `--only 'e1-*'`. `e10-crash-details-1200`, `-1024` and `-720`: a model's page that cannot be drawn (`?real=1&crash=detail`), with its Details open and Copy details under the text (E10.1), run with `--only 'e10-*'` · `c2-header-<size>`, `c2-export-<size>`, `c2-export-pdf-<size>` (Mac platform browser fallback line), `c2-data-<size>`, `c2-data-running-<size>` (`?export=slow`), `c2-data-done-<size>`: chat export in More, Export this chat, PDF browser line, and Settings → General → Your chats and data (C2.2), run with `--only 'c2-*'`.

## Updating it for a redesign

- New or renamed commands: add a `case` in `mock/ipc.ts`; the table's "unanswered commands"
  column names any command a screen called that the mock does not answer.
- New labels or layout: the selectors in `shoot.mjs` use roles and visible names
  (`getByRole("button", { name: "Studio menu" })`, `[data-model-chip] button`, `[data-studio-view] main`);
  change the step for a screen whose control moved, keep the file names so before/after pairs
  line up.
- Fonts: the app's stack names Segoe UI / SF; on Linux fontconfig resolves it to Inter.
