### Task W3: The Make a voice dialog

**Spec:** design 6.4. Map: code map 2.9 (dialogs), bug hunt B1 (use `confirmBox`).

**Files:**
- Create: `src/components/voice/{MakeVoice.tsx, Waveform.tsx, VoicesList.tsx}` and tests. Modify: `src/components/voice/{VoicePicker.tsx, EmptyStates.tsx, VoiceView.tsx}`, `src/store/voice.ts`, `src/lib/words.ts`.

**Required behaviour:**
1. Three steps in one Radix dialog, with Back and Next, and a step line ("1 Add audio · 2 Choose the clip · 3 Name and confirm").
2. **Add audio:** *Choose files* (the Tauri file dialog, filtered to mp3, wav, flac, ogg) and drop onto the dialog; the limits and the recommendation in words; each file listed with its length or its error; *Remove* on each; Next is off with the reason while the speech totals under 10 seconds.
3. **Choose the clip:** one canvas waveform per file drawn from `peaks`, the picked parts highlighted; drag a part's ends to resize, drag its middle to move, a button to remove it, click-drag on empty waveform to add one; the total length shown against the 20-second limit, Next off with the reason above it or at zero; *Play the reference* plays `voice_reference_preview`. Every pointer action has a keyboard way (parts are focusable; arrow keys move an end by 0.1 s, Delete removes).
4. **Name and confirm:** the name with its rules shown as the person types (taken, a colon, too long), the language (a select of the chosen model's languages plus "Not set"), "What the clip says (optional)", the consent text and warning from `voice_consent`, the tick. Save is off until the name is valid and the tick is on.
5. After Save the dialog says the voice was made and plays a sample through `voice_speak` with the installed cloning model; with no cloning model installed it offers the two suggested ones with Download. A failure of the sample does not undo the voice.
6. `VoicesList` (in the voice picker's "Manage voices" and in Settings later) lists the person's voices with *Play* (the reference), *Rename* and *Delete* (through `confirmBox`).
7. No `innerHTML`; the canvas is drawn with the 2D API; colours come from the CSS variables.

- [ ] **Step 1: failing tests** (the steps' gates, part editing by keyboard, the name rules, consent, the after-save states).
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot each step, look, adjust.**
- [ ] **Step 4: checks and commit.**

