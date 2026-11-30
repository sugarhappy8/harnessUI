# Task W1 report: the Voice section's shell and first run

Status: **DONE_WITH_CONCERNS** (the concerns are calls I had to make where the contract and the brief were silent, and two files outside my list that a later task must touch).

- Worktree: `/home/user/hu-w3`, branch `wt/w3`
- BASE: `8cd02e75da840bdccd558f300f09fcdea3d91fc0`
- HEAD: `1d3de9a63c85732a6196cc93412b589947662150`
- Commits (4), oldest first:
  - `62c9588` Add the Voice contract's types, one wrapper per command, Voice's store and its words
  - `63690f2` Add the Voice section's view with its first run, the suggested models' cards and their downloads, Get models, the processor note and the error banner
  - `8f1bbd0` Mount Voice beside the chat and Studio with a sidebar button, Ctrl+J and the app:open-voice event, list its shortcut, and let the shortcuts list scroll in a small window
  - `1d3de9a` Answer every Voice command in the preview harness's mock
- Each of the first three commits was checked on its own before it was made: the staged tree exported to a scratch folder (`git checkout-index`), then `tsc -b --noEmit` and that commit's tests there (and eslint for the second and third). They pass alone. The fourth is HEAD, checked in full below.

## What was built, by required behaviour

### 1. `types.ts` and `api.ts` hold the whole contract
- `src/components/voice/types.ts`: every type of the contract, field for field, in the contract's order. One addition the contract describes in prose: `VoiceDownloadGroup = DownloadGroup & { voiceModelId?: string | null }` (see concern 1).
- `src/components/voice/api.ts`: 29 wrappers, one per command, named as Studio names its own (`voice_clip_start` is `voiceClipStart`), and the three events (`onVoiceEngine`, `onVoiceClip`, `onVoiceModelsChanged`). Commands that answer bytes are typed `ArrayBuffer`, as Studio's are.
- `api.test.ts` (37 tests) sends every command and checks its name and exact arguments, checks the three event names and payloads, reads `api.ts` and fails if it sends a command that is not one of the 29 (or misses one), and reads every non-test file under `src/components/voice/` plus `src/store/voice.ts` and fails if any file but `api.ts` imports `@tauri-apps/api/core` or `/event`.
- I checked the command names in `api.ts` against the contract file itself with a shell diff: they are exactly the same 29.

### 2. The sidebar button, the shortcut, the event
- `useStudio.view` is now `"chat" | "studio" | "voice"`, with `showVoice()` (closes Studio's viewer, as `showChat` does). There is no second switch.
- Sidebar: a Voice button between Studio and Settings, `aria-label="Voice"`, `title="Voice (Ctrl+J)"`, `aria-current="page"` while shown. While Voice is shown the open chat is not "current" and *New chat* is the quiet button, as in Studio. A chat click or *New chat* leaves Voice.
- Ctrl+J (and Cmd+J: the existing `metaKey || ctrlKey` test) opens Voice and, a frame later, sends `app:focus-voice-text`, which the text box listens for. Nothing else in the app uses J (grep of `src`, `src-tauri`, `e2e`).
- `app:open-voice` opens Voice as it was left; detail `"models"` opens *Get models*. It also closes the Settings and Models dialogs, so whoever sends it lands on Voice (see concern 5).
- The chat column is hidden (not unmounted) while Voice is shown; Voice is mounted on first open and then kept, like Studio. Esc does nothing in Voice: the App's Esc now returns early unless the chat is shown, and nothing in Voice handles Esc.
- The shortcuts dialog lists `Ctrl J  Voice` after Studio's row.
- `CRASH.where.voice`, `CrashNotice`'s component name for it, and `VoiceBoundary` with *Back to Voice* (closes Get models), as Studio has *Back to Studio*.
- One more change in `studio.ts`: a video that finishes while **Voice** is shown now raises the "Your video is ready" notice too (`view !== "studio"` instead of `view === "chat"`). Without it the notice would be lost when the person was in Voice.

### 3. The store (`src/store/voice.ts`)
- `load()` reads `voice_models`, `voice_voices`, `voice_prefs`, `voice_engine_status` and `voice_clips(null)`. The view calls it when Voice is first shown; a later show, and Settings closing over Voice, call `reread()` (the same without the clips, which are followed by their event). A first read that fails leaves `loaded` false, so the next show reads again.
- `followVoice()` listens for `voice-engine`, `voice-clip` and `voice-models-changed`, and follows `download-progress` through the shared `followDownloads` of `src/store/downloads.ts` (the store and function Studio uses; no second listener stack). `VoiceView` starts it on mount.
- Guards against stale answers: a clip is replaced only by a copy with a higher `seq` (also when the first page arrives after an event); an engine status read never overwrites a newer event; only the newest models read asked is kept; two `load()` calls at once (React's development mode) share one read.
- One action per command (29). State it keeps: `models`, `voices`, `prefs`, `engine`, `clips` (newest first), `next`, `error`, `getModelsOpen`, `modelId`, `voice`, `text`, `doneDownloads`.
- Errors: see "Where a failure goes" under concerns (2). In short, an action rejects and the caller shows it; `fail(e)` puts it on the section's banner; everything the store starts by itself goes to the banner.

### 4. First run, downloads, and the layout with a model
- No model chosen: "Get a voice model", one line under it, and the suggested models as cards (2 by 2; one column when narrow). A card shows the name, where it comes from, what it is for (`why`), its voices (`voicesNote`), its languages (`languagesNote`), the licence badge (Studio's `LicenceBadge`), the size and one Download.
- Download calls `voice_download_suggested` with the catalog id. The card then shows Studio's own `DownloadState`: "81 MB of 270 MB · 21 s left", the bar, Pause or Resume and Cancel. Those three call the existing `download_pause`, `download_resume` and `download_cancel` through `src/lib/ipc.ts`, as the Downloads screen and Studio do.
- Done: "Ready" with *Use it*. The first run stays on screen until *Use it* is pressed; then the section shows the layout, with the cursor in the text box. A model already installed says "Installed" with *Use it*.
- With a model: the top bar, the clips area and the text box. The clips area and the composer are two components at the foot of `VoiceView.tsx` (`Clips`, `Composer`) for W2 to replace with its own files. `Clips` shows "Nothing made yet." when there are no clips; when clips exist it lists each by first line, voice and model, so the screen never says nothing was made when something was. `Composer` is the text box alone; it keeps what is typed in the store (`text`).
- *Get models* in the top bar opens a full view (no clips, no text box) with the suggested models; Back, or the button again, returns. W5 adds the search and the rest.

### 5. The processor note
- One line under the top bar (`role="status"`), with the three sentences of design 6.2 word for word. It shows only while the engine is `starting` or `ready` with a note, so it is never said when nothing runs.

### 6. The preview mock (`e2e/preview/mock/ipc.ts`)
- Answers all 29 Voice commands (checked with a shell diff against `api.ts`). State is picked the way Studio's is, by a query flag: `?voice=none` (no model), `?voice=model` (Kokoro with its voices, nothing made), no flag (Kokoro and Qwen3-TTS, two voices of the person's own, a clip in each of the four states).
- A started clip is "spoken" piece by piece with `voice-clip` events; clips, references and read-aloud answer a real short WAV; search, a repository's page, adding files and making a voice answer believable records.
- `window.__preview.finishVoiceDownload(catalogId)` finishes a suggested model's download (the group's `done` event, then `voice-models-changed`), for the "Ready" screenshot. `window.__preview.voice` is the mock's Voice state.
- The records are `src/components/voice/testing/fixtures.ts`, which the vitest files use too.

## Tests: failing first, then passing

**Red** (before any code; full output in `w1-shots/red-1.txt`):
```
FAIL src/App.test.tsx                      Failed to resolve import "./store/voice"
FAIL src/store/voice.test.ts               Failed to resolve import "../components/voice/api"
FAIL src/components/voice/VoiceBoundary.test.tsx   Failed to resolve import "../../store/voice"
FAIL src/components/voice/VoiceView.test.tsx       Failed to resolve import "./api"
FAIL src/components/voice/api.test.ts              Failed to resolve import "./api"
FAIL App.boundaries > Voice that fails to draw…    Unable to find role "alert" named "Voice couldn't be shown."
FAIL ShortcutsDialog > lists Voice's shortcut…     expected 'Ctrl BShow or hide the chat list' to be 'Ctrl JVoice'
FAIL Sidebar > the Studio button sits after Models, before Voice and Settings…
FAIL Sidebar > the Voice button > sits between Studio and Settings…   (+2 more)
FAIL words > Voice's words (0.3.0) > 3 tests       expected undefined to deeply equal { name: 'Voice', … }
FAIL studio store > shows Voice…                   showVoice is not a function   (+1 more)
Test Files 10 failed (10)   Tests 11 failed | 128 passed (139)
```
The five new files failed at import, so their tests did not run one by one in that run. To show they bite, after the code passed I broke four behaviours on purpose (the `seq` guard, one argument name in `api.ts`, the processor note, Esc in Voice) and ran them: 6 tests failed, each the one that names the behaviour; then I restored the files (byte-identical, checked with `diff`).

A later test, for two first reads asked at once, was also written first: `expected "vi.fn()" to be called 1 times, but got 2 times`, then green.

**Green** (the files I touched):
```
npx vitest run src/App.test.tsx src/App.boundaries.test.tsx src/components/Sidebar.test.tsx
  src/components/ShortcutsDialog.test.tsx src/lib/words.test.ts src/store/studio.test.ts
  src/store/voice.test.ts src/components/voice
Test Files 10 passed (10)   Tests 256 passed (256)
```

## Checks run (final, at HEAD)

All run in `/home/user/hu-w3` at `1d3de9a`, working tree clean.

| Command | Result |
|---|---|
| `npm run lint` | clean (no errors, no warnings) |
| `npm run typecheck` | clean (`tsc -b --noEmit`, no output) |
| `npx vitest run <the 10 test files I touched>` | `Test Files 10 passed (10)`, `Tests 256 passed (256)` (this run was before the last attribute renames; after them I ran `src/components/voice` and `src/store/voice.test.ts` alone, 89 passed, and then the whole suite, next row) |
| `npx vitest run` (whole suite, at HEAD) | `Test Files 129 passed (129)`, `Tests 1879 passed (1879)`, 355 s. Output: `w1-shots/full-final.txt` |
| `npx vitest run` (whole suite, one earlier run before three attribute renames) | `Test Files 129 passed (129)`, `Tests 1879 passed (1879)`, 186 s. Output: `w1-shots/full-1.txt` |
| `python3 -I scripts/docs_test.py` | `Ran 84 tests … OK` (run because word blocks changed; nothing it pins changed) |
| `tsc` over `e2e/preview` with a throwaway config (the app's `typecheck` does not reach that folder) | no error in `mock/ipc.ts`; six errors in `mock/data.ts`, a file I did not touch (a `recipe` field missing in its Studio records) |

No test failed or flaked in either full run. No cargo was run. No `npm install` or `npm ci` was run.

## Screenshots

Preview server: `PREVIEW_PORT=5233 npx vite --config e2e/preview/vite.config.ts` (its own port, so it could not clash with another builder's). Script: `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/w1-shots/shoot.cjs`. It opens Voice by the sidebar button (screen 12 by Ctrl+J). 12 screens × light and dark × 1200×800 and 720×480 = 48 PNGs, all in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/sdd/w1-shots/`, named `<screen>-<width>x<height>-<theme>.png`. For every one the script also recorded: no Voice command the mock did not answer, no sideways scroll, no console error.

What each screen shows, and what I changed after looking (file names below take the suffixes `-1200x800-light.png`, `-1200x800-dark.png`, `-720x480-light.png`, `-720x480-dark.png`):

| Screen | What I saw | What I changed |
|---|---|---|
| `01-first-run` (`?voice=none`) | "Get a voice model" over four cards, the text box at the foot. First shot: three cards and one orphan on a second row; the source line and the licence badge were cut off with "…". | A wider card column (20rem minimum) so the four sit two by two and one per row when narrow; the source line wraps instead of being cut. Nothing is cut off now, in either size. |
| `02-downloading` | Kokoro downloading ("81 MB of 270 MB · 21 s left", bar, Pause, Cancel) and Qwen3-TTS paused ("450 MB of 1.5 GB · Paused", grey bar, Resume, Cancel). Reads well in dark. | Nothing. |
| `03-ready` | Kokoro's card says "Ready" with *Use it*; the other three still offer Download; the first run is still shown. | Nothing. |
| `04-used` | After *Use it*: "Nothing made yet." in the middle, the cursor in the text box (its glow shows), typed text in it. | The text box had a narrower maximum width than Studio's composer; it now spans the column as Studio's does. |
| `05-with-model` (`?voice=model`) | Top bar, "Nothing made yet." card, text box. | Nothing. |
| `06-processor-note` | One muted line under the top bar with a processor icon; at 720 wide it wraps to two lines and stays readable. | Nothing. |
| `07-get-models` | Back, "Get models", its one line, "Suggested" and the cards; Kokoro says "Installed" with *Use it*; the top bar's button reads as pressed. No text box. | Same grid change as 01. |
| `08-clips` (no flag) | Four plain cards: first line, then "voice · model". This is the placeholder list W2 replaces. | Nothing. |
| `09-banner` | The red banner above the first run, with the message, the next step, *Copy details* and Dismiss. | Nothing. |
| `10-engine-failed` | The same banner with the engine's words, above "Nothing made yet.". | Nothing. |
| `11-shortcuts` | The shortcuts dialog with "Ctrl J  Voice" under Studio's row. **Found:** the dialog had no maximum height. At 720×480 its title, its Close button and its first rows were off the top of the window with no way to scroll, and at 1200×800 my new row made it touch both edges. I did not shoot BASE, but the dialog is close to 800 px tall even without my row, so the small window must have had this before. | `max-h-[92vh] overflow-y-auto` on the dialog's content: it now fits and scrolls inside. This is a layout fix in a file on my list, but wider than "add a row"; say if you want it taken out. |
| `12-ctrl-j` | Voice opened from the chat with Ctrl+J: the text box has the cursor. | Nothing. |

Contrast in dark: card text, the muted source line, the pills and the grey "Paused" bar are all readable; I changed nothing for it.

## Files changed outside the brief's list, and why

Changed:
- `src/store/studio.test.ts` and `src/components/ShortcutsDialog.test.tsx`: the tests of two files the brief lists (the brief names four test files; these two are "their tests").
- `src/components/voice/testing/fixtures.ts` and `src/components/voice/testing/voice.tsx` (new): test helpers, like Studio's `fixtures/` and `testing/local.tsx`. The preview mock imports `fixtures.ts` too.

Not changed, but a later task must:
- `src/lib/types.ts`: `DownloadGroup` needs `voiceModelId?: string | null` (the contract: "`DownloadGroupDto` gains `voiceModelId`"). Until then Voice uses the local type `VoiceDownloadGroup` in `voice/types.ts`. When the field is added there, that alias can go.
- `e2e/preview/README.md`: it lists the query flags; `?voice=none` and `?voice=model` are documented only in the comment in `mock/ipc.ts`.

One change inside the list that is wider than the task's words: `ShortcutsDialog.tsx` gained `max-h-[92vh] overflow-y-auto`. See the screenshots section.

## Concerns: what a later task must know

1. **`voiceModelId` on the download group.** I rely on it only as a bonus: a card finds its download by `SuggestedVoiceModel.downloadGroup` (running) or by `voiceModelId === installedId` (done). If the Rust side never sent `voiceModelId`, a finished download would show "Installed" with *Use it* instead of "Ready" with *Use it*; nothing breaks.
2. **Where a failure goes (a rule I chose).** Store actions reject, as Studio's do, and the caller shows the failure: `useVoice.getState().fail` puts it on the section's banner, and a dialog may show it inline instead. Reads the store starts by itself (after `voice-models-changed`, after a download ends, saving the default model) go to the banner. I did not make every action also write the banner, because W3's dialog and W4's read-aloud need to show their own failures in place and would then say them twice. W2 to W5: every call site needs `.catch(fail)` or its own handling.
3. **`pickModel` also saves the default model while there is none** (`voice_set_prefs({ defaultModelId })` when the prefs' default is null or no longer installed). The contract is silent. Without it, a person who downloads a model and presses *Use it* would have no default for read aloud until they visit Settings. If the Rust side fills the default itself, this call is harmless and can be removed.
4. **Which screen shows.** The first run shows while `modelId` (the model Voice speaks with) is null, not while nothing is installed. `load` and `reread` pick the default model, else the first installed one. A model that arrives by event while the first run is on screen is not picked for the person, so *Use it* stays visible, as the brief asks. W2's model chip should read and set `modelId` through `pickModel`.
5. **`app:open-voice` closes Settings and Models from App**, without sending `app:settings-closed`. Studio's way is that the dialog closes itself. Both work together; W4 may still add `app:open-voice` to SettingsDialog's own close listener.
6. **W1 alone is not a finished screen.** The text box has no Create and the clips have no player; both are W2's. I would not release between W1 and W2.
7. **The contract and the design did not disagree** on anything I built. Two places the contract was silent and I chose: the processor note is hidden when the engine is stopped or failed even if `note` is still set; and a failed engine's `error` is shown on the banner while the state is `failed`, and goes when the engine runs again.
8. **The catalog's words.** A card shows `voicesNote`, `languagesNote` and `why` as the backend sends them. My fixtures invent them ("54 voices", "Clones your own voices", "10 languages"). The voices pill is in the accent colour when `clones` is true; there is no separate "Clones voices" label, so the catalog's `voicesNote` should say it for cloning models.
9. **Ctrl+J on Windows.** In a browser Ctrl+J opens Downloads. The handler calls `preventDefault`, as Ctrl+G does for Studio, and nothing in the repo binds J, but I could not run the Windows webview here.
10. **Shared `node_modules`.** I ran no install. vitest and the preview's Vite server keep their caches under `node_modules/.vite` (the folder was there already, from 16 November); the preview server refreshed `node_modules/.vite/deps` at 01:55.
