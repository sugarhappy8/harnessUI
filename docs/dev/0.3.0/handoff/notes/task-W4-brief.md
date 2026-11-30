### Task W4: Read aloud in chat, and Settings → Voice

**Spec:** design 6.6 and 6.7. Maps: code map 8 and 9.

**Files:**
- Create: `src/lib/speech.ts` and its test (markdown to speech text; sentence cutting for a growing text), `src/store/readAloud.ts` and its test, `src/components/ReadAloudButton.tsx`, `src/components/settings/VoiceSettings.tsx` and tests. Modify: `src/components/MessageItem.tsx` (the button after Copy), `src/components/ChatView.tsx` only if the auto-read hook must mount there, `src/components/SettingsDialog.tsx`, `src/components/SettingsDialog.test.tsx`, `e2e/m8_offline.py` (`SETTINGS_PAGES`), `src/lib/words.ts`.

**Required behaviour:**
1. `speechText(markdown)` gives the plain text of design 6.6 using the markdown parser already in the bundle (no new dependency in `package.json`): code blocks become "Code block.", tables "Table.", links their text, images their alt text, no markdown marks, no HTML.
2. `readAloud` store: `play(messageId, text)`, `stop()`, `state` per message (`idle`, `loading`, `playing`, `error`), one message at a time. It cuts the text into sentences, asks `voice_speak` for the next piece while the current one plays, plays each WAV through one `Audio` element at the prefs' speed, and cancels with `voice_speak_cancel` on stop. Blob URLs are revoked.
3. The speaker button shows on a finished reply with text. States: idle (speaker icon, "Read aloud"), loading (spinner, "Getting the voice ready…"), playing (stop icon, "Stop reading"). With no voice model it opens Voice and shows "Get a voice model to read replies aloud." An error shows under the reply with the engine's words.
4. With *Read replies aloud* on, a streaming reply in the open chat is read as whole sentences arrive (subscribe to the growing text; never read a half sentence until the reply ends); a new send, Stop, or a chat switch stops it.
5. Settings → Voice, after Studio, holds design 6.7's controls, one change one patch, with the processor note and *Manage voices* (the list from W3 when it exists). `SettingsDialog.test.tsx`'s section list and `e2e/m8_offline.py`'s `SETTINGS_PAGES` gain "Voice" in the same place.

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

