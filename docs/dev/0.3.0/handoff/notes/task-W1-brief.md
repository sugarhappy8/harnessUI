### Task W1: The Voice section's shell and first run

**Spec:** design 6.1 and 6.3 (suggested models). Maps: code map 1 (the shell and its tests), 2 (Studio's structure, to copy), 3.5, 8.

**Files:**
- Create: `src/components/voice/{api.ts, types.ts, VoiceView.tsx, VoiceBoundary.tsx, TopBar.tsx, EmptyStates.tsx, SuggestedModels.tsx}` and tests, `src/store/voice.ts` and its test. Modify: `src/store/studio.ts` (`view` gains `"voice"`, with `showVoice()`), `src/App.tsx`, `src/components/Sidebar.tsx`, `src/components/ShortcutsDialog.tsx`, `src/components/CrashNotice.tsx`, `src/lib/words.ts` (a `VOICE` block, `VOICE_NAV`, `CRASH.where.voice`), their tests (`App.test.tsx`, `App.boundaries.test.tsx`, `Sidebar.test.tsx`, `words.test.ts`), `e2e/preview/mock/ipc.ts`.

**Required behaviour:**
1. `types.ts` and `api.ts` hold the whole contract above: every type, one typed function per command, and the three events. Only `api.ts` calls `invoke` and `listen`.
2. A Voice button sits in the sidebar between Studio and Settings (`aria-label="Voice"`, `title="Voice (Ctrl+J)"`, `aria-current="page"` while shown). Ctrl+J opens Voice and focuses its text box; the shortcut is listed in the shortcuts dialog. The event `app:open-voice` opens it (detail `"models"` opens *Get models*). Chat stays mounted and hidden, as it is for Studio. Esc does not stop a clip.
3. The store reads `voice_models`, `voice_voices`, `voice_prefs`, `voice_engine_status` and the first page of clips when Voice is first shown, follows the three events and `download-progress`, and exposes actions for every command. Errors go to a banner in the section, never nowhere.
4. With no model installed the section shows "Get a voice model" and the suggested models as cards (name, what it is for, voices, languages, size, licence badge, Download). A download shows progress with Pause and Cancel, then *Use it*. With a model installed the section shows the layout of 6.1 with placeholders this task leaves for W2 (the composer and the clips list are separate components that W2 fills; render a plain "Nothing made yet." card for now).
5. A processor note from the engine status shows as one line under the top bar, with the words of design 6.2.
6. The preview harness's mock answers the Voice commands with believable data (no model; one model with voices; clips in every state).

- [ ] **Step 1: failing tests** (the shell tests the code map lists in 1.6; the store; the empty state and a download's states).
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot the section** in the preview harness, light and dark, 1200×800 and 720×480; look; adjust.
- [ ] **Step 4: checks and commit.**

