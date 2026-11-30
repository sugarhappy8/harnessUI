### Task V9: Search Hugging Face and bring your own files

**Spec:** design 6.3 ("Search and detail", "Bring your own"). Maps: code map 6.2 (`HfClient`, `classify`, `fetch_head`), 6.6 (`@imported`), 4.4.

**Files:**
- Create: `src-tauri/src/voice/{search.rs, import.rs}`. Modify: `crates/models/src/hf.rs` (a text-to-speech GGUF search beside the Studio searches), `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs, models.rs}`, `src-tauri/src/lib.rs`, `src-tauri/commands.list`, `src-tauri/capabilities/main.json`.

Commands: `voice_search`, `voice_repo`, `voice_download_repo`, `voice_inspect_files`, `voice_add_files`.

**Required behaviour:**
1. `voice_search` asks Hugging Face for GGUF repositories with the text-to-speech and text-to-audio tags (and the plain text search when a query is typed), merges them without duplicates, and reads each result's verdict from its smallest mmproj's first 64 KiB with `fetch_head` and `gguf::read_prefix`, at most 4 reads at a time, at most 30 results, cached by repository, revision and file. A result whose read failed has `verdict: null` or `cantRun{notRead}`; a repository with no mmproj is `noSpeechPart`.
2. `voice_repo` lists every backbone and mmproj pair (`classify`, with each mmproj judged by its own header), the fit of each against the computer (the same sizes rule as the engine's placement, against total memory), the chosen pair (the smallest backbone that is comfortable, with the first speech mmproj), the licence, and whether it is installed. A full repository id typed into search opens it this way.
3. `voice_download_repo` downloads the chosen pair as Task V6's group does, with the revision pinned.
4. `voice_inspect_files` takes one or two paths: with one, it looks beside it for the other half (an mmproj beside a backbone, a backbone beside an mmproj) and judges by headers. `voice_add_files` registers the pair where it is, or copies both into `@imported/<sha16>/`, as Studio's import does, with the delete rule that never removes a person's own file.

- [ ] **Step 1: failing tests** (a fake `HfClient` transport as the hub tests use; scratch folders for the files).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

