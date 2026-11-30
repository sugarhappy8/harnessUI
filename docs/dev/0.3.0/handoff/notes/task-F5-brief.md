### Task F5: Check free disk space before a download starts

**Fixes:** bug hunt M4. Runs in the main checkout after Task F4.

**Files:**
- Modify: `src-tauri/src/downloads.rs` (and a small shared helper if the free-space code in `crates/reverse/src/diskspace.rs` should move so both can use it), the DTO that carries a download plan to the webview if the page should show the line, `src/components/models/RepoDetail.tsx` and Studio's model detail for the line beside *Download*, their tests.

**Required behaviour:**
1. Before a chat or Studio download group is recorded, the app compares the bytes still to fetch (sizes minus what is already on disk) with the free space of the volume that holds the destination, plus a margin of 1 GiB. When it will not fit, nothing starts and the error says: "Not enough disk space: this needs <X> and <Y> is free on <drive or folder>. Free some space, then try again." with the code `disk_full`.
2. Resuming a paused download makes the same check for the remaining bytes.
3. When the free space cannot be read, the download starts as today.
4. The error shows where download errors already show. If it is cheap, the model's page also shows the line next to *Download* before the click; if that needs a new IPC field, add it only for the chat's repository page and say what you left out.

- [ ] **Step 1: failing tests** with a fake free-space reader (inject it the way `downloads.rs` injects its other dependencies).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit.**

