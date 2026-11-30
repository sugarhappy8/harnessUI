### Task W5: Get models: search, detail, and adding files

**Spec:** design 6.3. Maps: code map 2.6 (Studio's Get models, verdict badges, detail panel).

**Files:**
- Create: `src/components/voice/{GetModels.tsx, ModelCard.tsx, ModelDetail.tsx, AddFiles.tsx}` and tests. Modify: `src/components/voice/{VoiceView.tsx, TopBar.tsx, ModelSheet.tsx}`, `src/store/voice.ts`, `src/lib/words.ts`.

**Required behaviour:**
1. *Get models* is a full view like Studio's: the suggested models first, a search box, results as cards with a verdict badge ("Works in Voice · Clones voices", "Works in Voice · Built-in voices", "Works in Voice · One voice", "Should work in Voice · not tried yet", "Can't run in Voice" with the reason, "Not checked yet" while reading), downloads, likes, licence. A sequence guard keeps results in step with the box.
2. The detail panel shows the pairs with sizes and fit, the chosen pair (changeable), the licence, and Download, which is offered only when the verdict is not "Can't run" (then the reason stands where Download would be). After download: *Use it*.
3. *Add a model file* picks one or two files, shows what was found and the verdict, asks "Copy into the models folder" or "Use it where it is" when the files are outside the models folder, and adds the model.
4. A gated repository shows the gate line with *Open Settings* on the Hugging Face page (Task F4's mechanism).

- [ ] **Step 1: failing tests.**
- [ ] **Step 2: the code.**
- [ ] **Step 3: shoot, look, adjust.**
- [ ] **Step 4: checks and commit.**

