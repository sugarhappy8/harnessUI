### Task V7: Clips and reading aloud

**Spec:** design 6.5 and 6.6 (the backend half), 5.1. Maps: code map 2.7 (`studio_output_bytes` as the pattern for bytes), 4.4 (folders).

**Files:**
- Create: `src-tauri/src/voice/{clips.rs, speak.rs}`. Modify: `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs, mod.rs}`, `src-tauri/src/lib.rs`, `src-tauri/commands.list`, `src-tauri/capabilities/main.json`, `docs/dev/0.3.0/voice-design.md` section 5.1 (record what `recon-clone.md` found, in the design's plain style).

Commands: `voice_clip_start`, `voice_clip_cancel`, `voice_clips`, `voice_clip_delete`, `voice_clip_bytes`, `voice_clip_save_as`, `voice_speak`, `voice_speak_cancel`.

**Required behaviour:**
1. `voice_clip_start` validates (text not empty, a model installed, an own voice only with a model that clones), inserts a `working` row, returns it, and works in a background task: split with `voice::text::split` (names only for a cloning model), one `engine.speak` per piece with the clip's seed, the reference WAV and transcript for an own voice, the voice name for a built-in one, `lang` from the voice's language when the model takes one; parse each WAV; after each piece update the row and emit `voice-clip` with a higher `seq`; at the end join, write `<Voice folder>/clips/YYYY-MM/<id>.wav` through `.partial/`, mark `done`.
2. Cancel stops after the current request is dropped, keeps the pieces made as a `stopped` clip (or deletes the row when none was made). A failure keeps the pieces as `failed` with the error. One clip works at a time; a second waits its turn in order.
3. At start-up, clips left `working` by a crash become `failed` with "The app closed while this was being made."
4. `voice_clip_bytes` returns the file's bytes by id. `voice_clip_save_as` copies the file to the chosen path. `voice_clip_delete` removes the row and the file the app made.
5. `voice_speak` speaks one piece of at most 2,000 characters (longer is split and joined) with the prefs' defaults when `modelId` or `voice` is null, and returns the WAV; nothing is stored. `voice_speak_cancel` drops matching requests, which then fail with `voice_cancelled`.
6. Use what the cloning check found: the longest reference, whether to send `speaker_ref_text`, the `lang` values, and an `n_predict` when a piece could otherwise be cut short. If `recon-clone.md` does not exist yet, build to the design and say so in your report.

- [ ] **Step 1: failing tests** with a fake engine (a trait over `VoiceEngine::speak`): the order of pieces and their voices, the join, progress events and `seq`, cancel at piece 2 of 5, a failure at piece 3, the queue of two clips, the start-up repair, save-as, delete, speak with defaults, speak cancel, every validation error.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

