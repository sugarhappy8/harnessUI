### Task V6: Voice models: list, download, delete

**Spec:** design 6.3 (all but search and bring-your-own). Maps: code map 4.4 (the delete rule), 6.3 (`GroupMeta`, `register_model`), 6.4 and 6.5; bug hunt M4 is fixed by Task F5, so reuse its free-space check.

**Files:**
- Create: `src-tauri/src/voice/models.rs`. Modify: `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs}`, `src-tauri/src/downloads.rs` (a `voice: Option<VoiceGroup>` meta branch and `voice_model_id` on the DTO), the places that build "files in use by an installed model" sets (code map 4.4), `src-tauri/src/hub.rs`, `src-tauri/src/models_cmd.rs`, `src-tauri/src/studio/errors.rs`, `src/lib/words.ts` and the tests that pin "nothing in this app uses it" (code map section 11, item 7), `ARCHITECTURE.md` where it quotes that sentence.

Commands: `voice_models`, `voice_download_suggested`, `voice_model_prepare`, `voice_model_delete`.

**Required behaviour:**
1. `voice_models` lists installed rows and the catalog's entries, each suggestion carrying `installedId` or `downloadGroup` when they apply.
2. `voice_download_suggested` starts one download group of the two files into the models folder (`<models>/<owner>/<repo>/...` as chat downloads are placed), verified by size and SHA-256. When the group finishes, both headers are read from disk; the verdict must be `Works`; the row is inserted and `voice-models-changed` is emitted. A refused model removes only the files this group wrote and shows why. A voice download never registers a chat model or a Studio model.
3. `voice_model_prepare` loads the model in the engine, stores its `voices` and `defaultVoice` (the mmproj's `clip.gen.audio.default_voice`, else the first voice), and returns the row.
4. `voice_model_delete` stops the engine if it holds that model, deletes the row, then removes only files no chat, Studio or voice model uses and no download is writing, and never a `local` file. Chat and Studio deletes treat voice files as in use.
5. In the chat's Models screens a speech kind that is in `FAMILIES` as `Speech` reads "This is a voice model. Get it in Voice." with an *Open Voice* button (`app:open-voice` event); "nothing in this app uses it" stays only for kinds Voice cannot run.

- [ ] **Step 1: failing tests** (fake download completion in the style of the generator tests in `downloads.rs`; delete-rule tests with shared folders).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

