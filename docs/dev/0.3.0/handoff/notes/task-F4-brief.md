### Task F4: Gated-model errors must point to a page that exists, and search must not dead-end

**Fixes:** bug hunt M3, M6, m4. Runs in the main checkout (it changes Rust and the webview).

**Files:**
- Modify: `src-tauri/src/downloads.rs`, `src-tauri/src/hub.rs`, `src-tauri/src/studio/errors.rs` (the seven "Settings → Models" strings and the tests that pin them), `src/components/models/Browse.tsx`, `src/components/models/RepoDetail.tsx`, `src/components/models/Downloads.tsx`, `src/components/ErrorBanner.tsx` if it needs an action prop, their tests.

**Required behaviour:**
1. Every message that named "Settings → Models" names "Settings → Hugging Face". Grep the whole repository for other mentions of a Settings page by a name the Settings dialog does not have, and fix those too. Add a Rust test that fails if any error text names a Settings page that is not in the dialog's list (read the list from `src/components/SettingsDialog.tsx` with `include_str!`, or pin the list in one place both sides use).
2. Where a `hf_needs_token` error is shown in the chat's Models screens (Browse, the repository page, a Downloads row), an *Open Settings* button opens Settings on the Hugging Face page, the way Studio's gate line does.
3. Typing `author/partial-name` in Browse searches. Only when the repository exists does its page open. A not-found repository id falls back to a search for the same text, with the results shown.
4. Search results never show the list for older text than what is in the box (a sequence guard, as `modelOptions` has), and "No matching models." does not flash before the first search has run.

- [ ] **Step 1: failing tests** (Rust for 1; vitest for 2 to 4).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (both the webview and the Rust checks; Rust crate is `app`).

