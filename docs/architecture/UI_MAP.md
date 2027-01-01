# Frontend UI & State Ownership Map

Maps HarnessUI's React 19 UI tree, dialogs, shared primitives, animations, and Zustand state stores (`src/`).

## 1. Top-Level Application Shell

- **Entry points:** `src/main.tsx` → `src/App.tsx` (main window, wrapped in `src/components/ErrorBoundary.tsx`), `src/quickask/main.tsx` → `src/quickask/QuickAsk.tsx` (`quickask.html` floating Quick Ask window), `src/handsfree/main.tsx` → `src/handsfree/HandsFreePill.tsx` (`handsfree.html` floating Hands Free pill), and `src/overlay/main.tsx` → `src/overlay/OverlayStage.tsx` (`overlay.html` click-through visual overlay).
- **The look:** [DESIGN.md](DESIGN.md) says which token, surface and part to take. Surfaces, movement and drawings are in `src/styles/{light,motion,graphics}.css`, their components in `src/components/light/`.
- **Global styling & motion:** `src/styles.css` (Light & Dark CSS tokens, `--ease-out`, `--ease-spring`, `.enter`, `.tab-enter`, `.workbench-enter`, `.menu-up-in`, `.skeleton`, `[data-slide-over]`, Radix popover/select/tooltip animations, reduced-motion overrides).
- **Primary Sections** (switched in `src/components/Sidebar.tsx`):
  1. **Chat:** `src/components/Welcome.tsx` / `src/components/EmptyState.tsx` / `src/components/Starters.tsx` (no active chat) or `src/components/ChatView.tsx` + `src/components/chat/ChatParts.tsx` + `src/components/Composer.tsx` + `src/components/composer/attachments.ts` + `src/components/chat/keyOf.ts` (steady keys for attachments without an id) + `src/components/MessageItem.tsx` + `src/components/CompareAnswers.tsx` + `src/components/MediaRunCard.tsx` + `src/components/Workbench.tsx`.
  2. **Studio:** `src/components/studio/StudioView.tsx` (`StudioComposer`, `MaskPainter`, `StudioGallery`, `StudioViewer` in `ViewerFrame.tsx`, `GetModels`, `ModelDetail`, `ModelSheet`, plus `src/components/studio/remix/{RemixView,IngredientsBin,ScenePlayer,SceneTimeline,RemixComposer,GalleryPickerDialog,RenameBox,BibleQuestion}.tsx`).
  3. **Voice:** `src/components/voice/VoiceView.tsx` (`VoiceComposer`, `VoiceGallery`, `VoicePicker`, `VoiceGetModels`, `ReadDocument`, `Transcribe`, `VoiceFolderWarning`, `QuitWithTranscript`).

## 2. Primary Dialogs & Slide-Overs

| Dialog / Panel | Component | Trigger / Purpose |
| --- | --- | --- |
| **Model Picker (Chat Header)** | `src/components/ModelPicker.tsx` | Fast inline model filter (when `>= 4` options), active checkmark, empty-state Browse CTA, zero-match Hugging Face search handoff (`app:open-models` `{ tab: "browse", query }`), Enter in the filter picks the first model drawn that can be opened (or takes that handoff), and *Unload to free memory* under the loaded local model's row (`unloadModel`, which asks while the model is in use). |
| **Models Dialog** | `src/components/ModelsDialog.tsx` | 4-tab segmented pill modal: `Installed` (`models/Installed.tsx`), `Browse` (`models/Browse.tsx` + `RecommendedCard.tsx` + `RepoDetail.tsx`), `Compare` (`models/Compare.tsx`), `Downloads` (`models/Downloads.tsx`) with live active-downloads badge. |
| **Settings Dialog** | `src/components/SettingsDialog.tsx` | Searchable Settings dialog covering General, Models, Endpoints, Permissions, Tools, MCP (with OAuth sign-in), Skills, Studio, Voice (with *Read aloud on*), My computers (with CN4 memory switches & *Clear shared cache*), Quick Ask (`QuickAskSettings.tsx`), Scheduled tasks (`ScheduleSettings.tsx`), Storage (`DiskSettings.tsx`), Library, Saved Prompts, Browser, Computer, Search, Reverse, Share, Backup, Audit Log, Network Contacts, Diagnostics (backend check, *Usage and speed* (`UsageStats.tsx`), coding benchmarks), and Updates. |
| **Model Load Settings** | `src/components/ModelSettings.tsx` | Context length, GPU offload preview, fine placement controls, thinking limit, sampling ("How it answers"). |
| **Tools Panel & Approvals** | `src/components/ToolsPanel.tsx`, `src/components/ApprovalCard.tsx`, `src/components/AllowAllButton.tsx` | Per-chat tool toggles, approved folders, working folder, Allow-all mode, and live approval cards. |
| **Schedules, Projects & Library** | `src/components/RepeatDialog.tsx`, `src/components/ProjectDialog.tsx`, `src/components/settings/LibrarySettings.tsx` | Recurring task scheduling, project management, and Ask My Folder indexing/status. |
| **Quick Actions Command Palette** | `src/components/CommandPalette.tsx`, `src/components/useChatSearch.ts` | Universal `Mod+P` dialog for instant model switching, searching every chat, starting a persona, Settings navigation, split-load toggle, and live theme switching. From two characters on it asks `list_chats` for up to 20 chats, 200 ms after the last key; they take the place of the recent chats, with their snippet, and are not filtered again. When the answer has all 20 (the newest), a recent chat it leaves out whose title matches, such as a pinned older one, stays above it; a recent chat is matched by its title alone. It searches every project and leaves archived chats out, as the chat list does (those are found in the list's *Archived* view). While a chat is on screen (not in Studio or Voice) it offers Export and Repeat on a schedule (`app:export-chat`, `app:repeat-chat`, whose detail is the chat id: `ChatView` opens the dialogs of its More menu), Branch (`forkChat` from `newestBranchPoint` in `src/lib/branchFrom.ts`, the test of the button under a reply) and Archive or Unarchive (`setChatArchived`). A persona starts through `startPersona`, its blanks asked for first (`FillBlanks`). The selection is a row, not a place: rows that arrive above it do not move it. A held Enter runs nothing, and neither does a press while the closed palette fades out, its rows as they were. The keyboard goes back to where it was, or to the message box when that is gone with the chat that was left; so it does when Export or Repeat closes (`focusInputIfLost` in `src/lib/focusInput.ts`). |
| **Shortcuts & Diagnostics** | `src/components/ShortcutsDialog.tsx`, `src/components/AppNotices.tsx` | Keyboard shortcuts reference, crash recovery & startup notices. |

## 3. Shared UI Primitives (`src/components/ui/`)

Pure, accessible Radix UI + Tailwind primitives (must not import domain stores or `ipc.ts`):
- `Dialog.tsx`, `SlideOver.tsx` (`data-slide-over` spring slide-in/out + backdrop blur)
- `MenuButton.tsx`, `SelectField.tsx` (rotating chevron), `SwitchField.tsx` (spring thumb), `Tip.tsx` (`quietFocus.ts` gives the keyboard back without opening it), `heldKeys.ts` (a key still held presses nothing in what it opened), `cancelOnEscape.ts` (Esc leaves an edit, unless an input method used it)
- `styles.ts` (`PRIMARY_BUTTON`, `SECONDARY_BUTTON`, `FOCUS_RING`, shared form/surface tokens)

### The kit of the look (`src/components/light/`)

Also free of stores, but for `useLight.ts`, which reads how the model is: `RoomLight`, `MovingLight`, `ListMotion`, `Reveal`, `Changing`, `Progress`, `Marks` (`DoneMark`, `FailedMark`, `WorkingRing`, `SoundBars`), `Copied` (`CopyMark`, `useCopied`), `Skeleton`, `Scene` and `EmptyPanel`, `IconTile`, `Meter`, `DropVeil`.

### Parts of Settings pages (`src/components/settings/`)

`SettingsPage.tsx` (the page's head, `Fold`), `parts.tsx` (`StatusPill`, `PageNotice`), `styles.ts` (button shapes), `icons.ts` (one icon for each page), `sections.ts` (the list of pages).

`UsageStats.tsx` is a card of Diagnostics, between the checks and the benchmarks: what the models have written in 7 days, 30 days or ever (`chat_usage_stats`), in all and for each model. Its rows are named with `replyModelName` (`chat/ChatParts.tsx`), as the replies are signed in the chat. Rows that would have one name get the end of their folder, or the number of their endpoint or computer.

## 4. Zustand State Store Ownership (`src/store/`)

| Store | Owns |
| --- | --- |
| `src/store/app.ts` | Active chat, message list, streaming turn state, model list, runtime status, pending approvals, global error notices, settings cache. |
| `src/store/drafts.ts` | Per-chat unsent composer text, attached images/documents/audio/MCP items, and draft hold/release across chat switches. |
| `src/store/downloads.ts` | Live model/pack/Studio/Voice download groups, progress, pause/resume/cancel, and active-download counts. |
| `src/store/modelChange.ts` | Queued model reload/switch/unload states when a turn is busy. |
| `src/store/compare.ts`, `compareAnswers.ts` | Side-by-side model comparison runs/metrics and inline chat Compare answers state. |
| `src/store/header.ts` | Transient chat header popovers and Tools panel open requests. |
| `src/store/projects.ts` | Project list, active project filter, and project folder metadata. |
| `src/store/startPersona.ts` | Starting a persona (a saved prompt with its own model, instructions or tools): the new chat, its words in the message box and its model. It holds no state of the composer, so any control can call it. |
| `src/store/terminalConfinement.ts` | Terminal Seatbelt/confinement status and user override flag. |
| `src/store/studio.ts`, `studioLocal.ts`, `studioResults.ts`, `studioRun.ts`, `remix.ts` | Studio composer state, local model catalog/setup, gallery results, active generation jobs, and Studio Remix projects, ingredients, SceneBuilder clips, Flow mode, and Director controls. |
| `src/store/voice.ts`, `books.ts`, `transcribe.ts`, `dictate.ts`, `readAloud.ts`, `talk.ts` | Voice studio state, long-text audiobooks, long-recording transcription, microphone dictation/live transcript, chat Read Aloud queue, and Talk mode state machine. |
| `src/store/connect.ts` | My computers pairing code, discovered LAN peers, paired computers, CN4 memory switches/cache cleanup, and sharing status. |
| `src/store/handsfree.ts` | Hands Free pill status, active mode/speed, steering/confirmation state, and settings snapshot. |
