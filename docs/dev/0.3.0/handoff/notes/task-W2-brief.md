### Task W2: Making clips: the composer, the pickers, the clips

**Spec:** design 6.1, 6.4 ("Built-in voices"), 6.5. Maps: code map 2.4 to 2.7.

**Files:**
- Create: `src/components/voice/{Composer.tsx, VoicePicker.tsx, ModelChip.tsx, ModelSheet.tsx, ClipCard.tsx, Player.tsx, Clips.tsx, useClipUrl.ts}` and tests. Modify: `src/components/voice/VoiceView.tsx`, `src/store/voice.ts`, `src/lib/words.ts`.

**Required behaviour:**
1. The composer mirrors Studio's: the text box (15 px, grows to 10 lines), a character count, the voice picker and model chip as composer chips, and Create (`btn-primary h-9 rounded-full px-5`). Create is off with a stated reason when there is no text, no model, or an own voice is chosen with a model that does not clone. Ctrl+Enter creates. The hint about "Name:" lines shows once the person has two or more voices and the model clones; with a model that does not clone and a text that has such lines, the hint says they will be read as plain text.
2. The voice picker lists the person's voices first, then the model's built-in voices under the model's name; with a model that does not clone the person's voices are greyed with "This model can't use your voices. Pick a model that clones."; with a model whose voices are not known yet it shows "Getting this model's voices…" and calls `voice_model_prepare`. It has *Make a voice from your audio* (opens W3's dialog; until W3 lands, a disabled item with no dead click is not acceptable: leave the entry out behind a prop W3 turns on).
3. The model sheet lists installed models with what each does and its size, a Delete on each (through `confirmBox`), and *Get more models*.
4. A clip card shows the first line, the voice, the model, the length, and by state: working ("Speaking 3 of 12…", a progress bar, Cancel), done (the player, *Save as…*, *Copy text*, *Make again*, *Delete*), stopped and failed (what was made, playable, with the label or the error and *Make again*). Notes such as "No voice called 'Bob'" show on the card.
5. The player is a plain `<audio>` on a blob URL fetched by clip id (`useClipUrl`, like Studio's `useOutputUrl`), with play and pause, a seek bar, the time, and a speed choice of 0.75×, 1×, 1.25×, 1.5×. Only one clip plays at a time. The blob URL is revoked when the card unmounts.
6. Clips page 30 at a time with *Show older*.

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot, look, adjust.**
- [ ] **Step 4: checks and commit.**

