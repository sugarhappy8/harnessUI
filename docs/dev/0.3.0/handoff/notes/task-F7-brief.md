### Task F7: The chat's Models screens must agree with what a click then does

**Fixes:** known items D1, D2, D3, D4, D5, D6, D7, and "early layout hidden in a file that is not the smallest". Runs in the main checkout after Task F5.

**Files:**
- Modify: `src-tauri/src/hub.rs`, `src-tauri/src/hub/compare.rs`, `src-tauri/src/models_cmd.rs`, `src-tauri/src/runtime_manager.rs` (only to carry the load-failure code to the status), `src-tauri/src/dto.rs`, `crates/models/src/arch.rs` if the rule lives there, `src/components/models/*`, `src/components/ModelPicker.tsx`, `src/components/RuntimeIndicator.tsx` or wherever *Try again* is offered, `src/lib/words.ts`, their tests, and `ARCHITECTURE.md` where it lists these as not done (run `scripts/docs_test.py`).

**Required behaviour** (each item's evidence and suggested fix are in the known-items report):
1. D3: a repository whose kind could not be read from anything shows "Download" only if the click will be allowed. When nothing can be read, the row says "Not checked yet" and the click reads the file's header first, as it does today, and then either starts or refuses with its words. No green promise before the check.
2. D2: after a load is refused because the runner cannot open the model (unknown kind, not for chat, early layout), the chat header does not offer *Try again*. It shows the reason and *Choose another model*.
3. D4: Compare judges a repository the way its page does (`page_architecture`), so a good repository is not "Not checked" because its smallest file is a helper.
4. D6: an installed speech, picture or early-layout file says so on its Installed row, with the same words its page uses.
5. D1: a model file opened from disk, or an installed row saved without a kind, is dimmed in the picker when the runner cannot open it. Read the file's header when it is opened or listed, not at load.
6. D5: the "tools" badge shows when the listing says the template has tools, even when the header read stopped before the template.
7. D7: the box says "an" before a kind that starts with a vowel sound.
8. When any file of a repository is in an early layout, its row says so before the click.

- [ ] **Step 1: failing tests** for each.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit**, one commit per item where they are separable.

