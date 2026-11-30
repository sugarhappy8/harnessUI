# Task F4 report: gated-model errors point to a page that exists, and search does not dead-end

**Status:** DONE_WITH_CONCERNS (the concerns are small and listed at the end)

Checkout: `/home/user/harnessUI`, branch `claude/beautiful-fermi-ewwvks`. Nothing pushed, nothing amended.

## Commits

| SHA | Subject |
| --- | --- |
| `6525b44` | Name Settings → Hugging Face in gated-model errors, because Settings has no Models page, and test that every Settings page the app's text names is one the Settings dialog has. |
| `f670e64` | Add Open Settings to a gated model's error in Browse, on a repository's page and in a Downloads row, so the Hugging Face page the error names is one click away, and read the page again once Settings closes |
| `678ecb3` | Search for owner/name text in Browse and open a repository's page only when it is there, keep the list from ever answering older text than the box holds, and say "No matching models." only after a search found nothing |
| `19d50a9` | Rename the Settings page test to say what it checks: a page the text names must exist, in the Settings dialog or in Studio's own Settings panel |

## What I implemented

### 1. The words (Rust)

- The six strings that said "Settings → Models" now say "Settings → Hugging Face": `downloads.rs` (a model's download, a LoRA's download), `hub.rs` (`hf_error`), `studio/errors.rs` (`lora_hub_error`), and the two tests that pinned them. The seventh mention was a comment in `studio/errors.rs`; it is reworded. The two tests no longer need to strip "settings → models" before checking that a LoRA's text never says "model", so that line is gone.
- New test `hub::tests::every_settings_page_the_text_names_exists`. It reads the Settings dialog's tabs from `src/components/SettingsDialog.tsx` with `include_str!` (Studio's label comes from `STUDIO_NAV.name` in `words.ts`), walks every `.rs` file under `src-tauri/src` and `crates/`, and fails with file and line for any "Settings → X" (or "Settings -> X") where X is not a page. It checks that it read every tab and that it found the sources (more than 50 mentions; there are about 176).
- New test `hub::tests::a_gated_model_sends_the_user_to_the_hugging_face_page`, and one more assertion in the downloads test for a model's own download (only the LoRA's was pinned before).
- The grep of the whole repository found one more wrong name in Rust: four comments in `src-tauri/src/mcp_cmd.rs` said "Settings → MCP"; the page is "MCP servers". Fixed (comments only). This file is not in the brief's list; I changed it under the brief's "grep the whole repository ... and fix those too", and the new test holds comments to the same list.

### 2. Open Settings (webview)

- New `src/components/models/gated.ts`: `tokenAction(error)` gives the *Open Settings* button for code `hf_needs_token` and nothing for any other error. It dispatches `app:open-settings` with detail `"huggingface"`, the same event Studio's gate line sends, and uses Studio's words (`GET_MODELS.openSettings`). `words.ts` is not changed.
- Browse and the repository page pass it to `ErrorBanner` as `action`. `ErrorBanner.tsx` already had an `action` prop, so it is unchanged.
- A Downloads row with that error has the button after the sentence, in the row's link style. Resume stays.
- The repository page is read again once Settings closes, when it could not be read for want of a token (Studio's model page does the same). A download refused for want of a token just loses its banner; the person presses Download again.

### 3 and 4. Search (webview)

- `owner/name` in the box is looked up first while the search stays on screen. The page opens only when the repository is there. When it is not, the same text is searched for and the results show. Any other failure of the lookup also falls back to the search, and a search that fails says why.
- A gated repository (`hf_needs_token`, `hf_needs_terms`) is there, so its page opens and says what it needs, as in 0.2.2.
- The page is handed what the lookup read (`loaded` prop on `RepoDetail`), so Hugging Face is asked once, not twice.
- A sequence guard (`asked`, as `modelOptions` has) drops any answer that is not the newest search's: a late search, a late lookup, a late failure, and a late *Show more*.
- "No matching models." shows only when the list on screen answers exactly what the box, the order and the checkbox say, and it is empty. So it never shows before the first search, during the wait after typing, or after a failure.

## Choices I made

1. **The Rust test reads sources.** "Any error text" cannot be listed by calling functions, so the test scans the source. It therefore also holds comments to the list. A page name split across two lines in the middle of the name would be flagged; the author rewraps.
2. **"Settings → Files" is left alone.** `studio::errors::needs_set_up` says "Open Settings → Files to choose its type and files." That is Studio's own side panel, which is titled Settings and has a Files section (`STUDIO_PANEL` in `words.ts`). The test reads that block too and accepts its sections. "System Settings → …" (macOS) is skipped.
3. **Each typed name is looked up once.** After *Back to results*, a new sort order or the checkbox searches for the name instead of opening its page again. In 0.2.2 a new sort order with a name in the box threw the person back into the page.
4. **Back to results searches when the list is stale.** A page opened from the box took the place of its search, so on Back the box's text is searched for. Back from a page opened from the list asks nothing more.
5. **A page opened from the list is never replaced** by a lookup that answers late.
6. **Two webview commits needed an in-between state** of `Browse.tsx`, `RepoDetail.tsx` and `RepoDetail.test.tsx`. I built it, ran lint, typecheck and the models tests on it (139 passed), committed, then restored the final files.
7. **The Models dialog stays open under Settings.** I checked this in a real browser (below).

## TDD evidence

### Rust, before the code

`RUST_BACKTRACE=0 cargo test -p app --lib -- every_settings_page a_gated_model_sends a_lora_group_says_which_lora a_loras_refusals_never_name`

```
test studio::errors::tests::a_loras_refusals_never_name_a_model ... FAILED
test hub::tests::a_gated_model_sends_the_user_to_the_hugging_face_page ... FAILED
test downloads::tests::a_lora_group_says_which_lora_it_downloads ... FAILED
test hub::tests::every_settings_page_the_text_names_is_in_the_settings_dialog ... FAILED

---- hub::tests::a_gated_model_sends_the_user_to_the_hugging_face_page stdout ----
  left: ("hf_needs_token", "This model is gated.", "Add a Hugging Face token in Settings → Models.")
 right: ("hf_needs_token", "This model is gated.", "Add a Hugging Face token in Settings → Hugging Face.")

---- hub::tests::every_settings_page_the_text_names_is_in_the_settings_dialog stdout ----
Settings has no page of these names (its pages: General, Local models, Reverse engineering, Other apps, Endpoints, Studio, Hugging Face, MCP servers, Skills, Git, Browser, Computer use, Search, Permissions, Audit log, Diagnostics, My setups, Advanced, LoRAs, Files):
src/downloads.rs:975: Settings → Models, then resume the downlo
src/downloads.rs:1039: Settings → Models, then resume the downlo
src/hub.rs:40: Settings → Models.",
src/mcp_cmd.rs:443: Settings → MCP says so once, until the ow
src/mcp_cmd.rs:817: Settings → MCP.
src/mcp_cmd.rs:2753: Settings → MCP lists them; other servers
src/mcp_cmd.rs:3237: Settings → MCP reads; a note saved withou
src/studio/errors.rs:1555: Settings → Models.",

test result: FAILED. 0 passed; 4 failed; 0 ignored; 0 measured; 1513 filtered out
```

### Rust, after the code

```
test hub::tests::a_gated_model_sends_the_user_to_the_hugging_face_page ... ok
test studio::errors::tests::a_loras_refusals_never_name_a_model ... ok
test downloads::tests::a_lora_group_says_which_lora_it_downloads ... ok
test hub::tests::every_settings_page_the_text_names_is_in_the_settings_dialog ... ok
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 1513 filtered out
```

(The scan test was renamed afterwards in `19d50a9`; it passes under its new name.)

### Webview, before the code

`npx vitest run src/components/models/Browse.search.test.tsx src/components/models/RepoDetail.test.tsx src/components/models/Downloads.test.tsx`

```
 × [0.3.0 F4] a gated model's failed download has Open Settings, on the Hugging Face page
 × searches for an author and part of a name: no such repository is not a dead end
 × opens the page of a repository that is there, once it is known to be, and reads it once
 × Back to results lists what the box says, and a new sort does not open the page again
 × says why when the repository could not be looked up, and stays on the search
 × the list is never the answer to older text than the box holds
 × a late failure of an older search says nothing
 × a repository found after the text changed does not open its page
 × Show more of an older list is not added to the newer one
 × is not said before the first search has answered
 × is said for the text in the box only: not while new text waits for its answer
 × has Open Settings, which opens Settings on its Hugging Face page
 × that could not be read without a token has Open Settings, which opens the Hugging Face page
 × has it too when a download is refused for want of a token
 × is read again once Settings closes, as Studio's is: a token saved there shows the files
 × says the same again when Settings closes with no token saved
 × shows what was read, and asks Hugging Face nothing more
 Test Files  3 failed (3)
      Tests  17 failed | 39 passed (56)
```

Sample reasons: `expected last "vi.fn()" call to have been called with [ 'someone/alph', 'downloads', false ]` (no search was made), `Unable to find ... role "textbox" and name "Search Hugging Face"` (the page had replaced the search), `expected [ 'someone/alpha-GGUF' ] to deeply equal [ 'someone/beta-GGUF', … ]` (the older answer won), `Unable to find ... role "button" and name "Open Settings"`.

### Webview, after the code

```
 Test Files  3 passed (3)
      Tests  56 passed (56)
```

### Tests written after the code, checked by breaking the code

During self-review I changed one decision (a lookup that fails for another reason now searches, instead of showing the error) and added three tests. They were not red first, so I broke the code on purpose for each and saw exactly that test fail, then restored the file from git:

| Code broken | Test that failed |
| --- | --- |
| A failed lookup is thrown instead of searched | searches too when it could not be found out whether the repository is there |
| A found repository replaces a page already open | a repository found after another page was opened from the list does not take its place |
| Back always searches | Back from a page opened from the list asks Hugging Face nothing more |
| Show more keeps its answer whatever was asked since | Show more of an older list is not added to the newer one |

Each run: `Tests 1 failed | 21 passed (22)`.

## Final results of every check

| Check | Result |
| --- | --- |
| `npm run lint` | clean |
| `npm run typecheck` | clean |
| `npx vitest run` | 127 files, 1802 tests passed, no stderr noise |
| `cargo fmt --all --check` | exit 0 |
| `cargo clippy -p app --all-targets -- -D warnings` | exit 0 |
| `cargo test -p app --lib` | 1516 passed, 0 failed, 1 ignored (the ignore is not mine) |
| `python3 -I scripts/docs_test.py` | 84 tests OK |
| Real browser (Playwright on the preview harness, the real `App` with mocked IPC) | 24 of 24 |

The real-browser run checked what jsdom cannot: Settings opens on Hugging Face **above** the Models dialog, Esc closes Settings only, the Models dialog is still open afterwards, and the gated page is read again and shows its files. It also checked the search flows end to end. The script and screenshots are in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/f4/` (`check.mjs`, `shots/`). No file of the preview harness was changed.

## Files changed

- `src-tauri/src/hub.rs`, `src-tauri/src/downloads.rs`, `src-tauri/src/studio/errors.rs`
- `src-tauri/src/mcp_cmd.rs` (four comments; outside the brief's list, see above)
- `src/components/models/Browse.tsx`, `RepoDetail.tsx`, `Downloads.tsx`
- `src/components/models/gated.ts` (new)
- `src/components/models/Browse.search.test.tsx`, `Browse.gated.test.tsx` (new), `RepoDetail.test.tsx`, `Downloads.test.tsx`
- Not changed: `src/components/ErrorBanner.tsx` (it already had `action`), `src/lib/words.ts`.

## Self-review findings (fixed)

- A lookup that failed for a reason other than "not found" showed its error and searched for nothing. The backend refuses some names the box accepts (a part starting with a dot, or over 96 characters) with "Hugging Face returned an unexpected answer. Try again later.", which would have been a small dead end. Now any such failure searches.
- *Show more* in flight could add an older list's rows to a newer list. Guarded and tested.
- A lookup answering late could replace a page the person had opened from the list. Fixed and tested.
- The scan test's name said "in the Settings dialog" while it also accepts Studio's panel sections. Renamed.
- One rewrapped comment in `mcp_cmd.rs` left a one-word line. Rewrapped.

## Concerns

1. **One addition beyond the brief's letter:** the repository page is read again once Settings closes. I added it because without it *Open Settings* leads back to a page that still says the model is gated and offers only *Back to results*. It is about 12 lines and has three tests. Say so if you want it out.
2. **A flaky Rust test that is not mine:** `studio::manager_tests::quit_and_stop_stops_every_local_run_and_starts_none` failed once in four full runs (`manager_tests.rs:6110`, the `h.local.starts()` assertion). It passed five times out of five alone and in the other three full runs. I did not touch that file.
3. **Left alone on purpose:**
   - `CHANGELOG.md:282` says "Settings → MCP" (the page is "MCP servers"). The file is on the do-not-touch list.
   - `docs/dev/0.3.0/plan.md` still quotes "Settings → Models": it is this task's own text.
   - `docs/dev/0.2.0/voice-design.md` names "Settings → Voice", a page Part 2 is to add.
4. **Same sentence, no button, outside my files:** a gated column in Models → Compare (`Compare.tsx`, "Add one in Settings → Hugging Face.") and the Installed tab's banner (`Installed.tsx`, another builder's file) have no *Open Settings*. The brief names only Browse, the repository page and a Downloads row. `tokenAction` in `gated.ts` would serve both.
5. **A rare case I accepted:** if a lookup takes longer than the 400 ms wait and the person changes the sort order during it, the page does not open; the results for the name show instead. Nothing dead-ends.
6. **Style:** the first commit's subject ends with a full stop and the others do not. I did not amend it.
7. **Preview harness only:** its mock does not answer `hub_token_status`, so the Hugging Face page of Settings shows "Something went wrong." there. The app is not affected.
