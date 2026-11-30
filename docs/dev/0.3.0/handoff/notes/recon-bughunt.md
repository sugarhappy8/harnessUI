# harnessUI v0.2.2 read-only bug hunt

Method: code reading only (no build, no run). All paths relative to /home/user/harnessUI.
Counts: blocker 1 (one root cause, 5 call sites), major 5, minor 9.

---------------------------------------------------------------------
## B1. BLOCKER: every `window.confirm` "Are you sure?" is skipped in the real app (deletes happen anyway)

Root cause
- `tauri-plugin-dialog` 2.8.4 is registered (src-tauri/src/lib.rs:106) and injects an init script into every webview
  (~/.cargo/registry/src/*/tauri-plugin-dialog-2.8.4/src/lib.rs:210, src/init-iife.js). That script replaces
  `window.confirm` with an **async** function: `window.confirm = async function(e){return "Ok" === await invoke("plugin:dialog|message", {message, buttons:"OkCancel"})}`.
  It returns a **Promise**, which is always truthy. `dialog:allow-message` is granted (src-tauri/capabilities/main.json:13), so a native box does appear, but the code below never waits for it.
- The app calls it as if it were synchronous in 5 places (none overrides it; the tests mock it with `vi.spyOn(window,"confirm").mockReturnValue(true/false)`, which is why they pass):
  1. src/components/models/Installed.tsx:171  `if (!window.confirm(question)) return;` then unloads the model and `ipc.deleteModel(m.id, true)` (multi-GB file on disk).
  2. src/components/SkillsSettings.tsx:231  "Delete the skill X and its folder?" -> `ipc.deleteSkill` (deletes the folder).
  3. src/components/McpSettings.tsx:140  "Remove X? Its saved secrets are deleted from the keychain." -> `removeMcpServer`.
  4. src/components/BrowserSettings.tsx:72  `removeAgentBrowser()`.
  5. src/components/BackendDownloads.tsx:68  `removePack` (packs_cmd.rs:312 also unloads a running model on that backend without asking).
  (Minor 6th: src/store/modelChange.ts:58 fallback when no QuestionHost is mounted: `window.confirm(..) && last ? last.value : null` always takes the "yes" choice.)
User steps: Models -> Installed -> click the trash icon on any model. Expected: "Delete X? This removes 4.2 GB" and nothing happens on Cancel.
Actual: the click deletes immediately (unloading the loaded model first), and a native "Delete X?" box pops up afterwards/at the same time, whose answer is ignored. Same for deleting a skill + folder, removing an MCP server + keychain secrets.
Fix: replace with an awaited dialog. Smallest: `if (!(await window.confirm(q))) return;` at all five sites (works with the plugin's override; also make the test mocks `mockResolvedValue`). Better: use the app's own Radix AlertDialog (already used in Sidebar.tsx:316) or `ask()` from `@tauri-apps/plugin-dialog`. Add a lint rule banning bare `window.confirm`.

---------------------------------------------------------------------
## M1. MAJOR: a chat whose model is not the one loaded looks "ready", Send is enabled, then the send is refused and the typed message is lost

Trace
- Runtime state is global. ChatView.tsx:269-279 builds `disabledReason`: for a `local:` chat it only checks `runtime.state` (starting / stopped / not ready). It never compares `runtime.modelPath` with the chat's `modelRef` (compare `isLoadedNow`, src/store/modelChange.ts:229, which the picker uses but ChatView does not).
- Header: ModelPicker.tsx:68 shows the chat's own model name (Y); RuntimeIndicator.tsx:~150 (`ready = isLocal && runtime?.state==="ready"`) draws the ready line, "Remembers about N words", the Model menu (Reload/Unload) of the **loaded** model X. ChatView.tsx:294 takes `nCtx` from `runtime.nCtx` of X for chat Y, and :425 `unsupported` (Tools (unavailable)) from X's template.
- Send: Composer.submit (Composer.tsx:251-275) clears the box immediately, store.send (app.ts:489) -> backend send_message -> `resolve_target` (src-tauri/src/chat.rs:774-781) returns `model_not_loaded` "A different model is loaded right now. Pick this chat's model again..." before anything is stored.
- Also reachable via New chat: app.ts:468 `lastUsed = detail.chat.modelRef ?? loaded ...` gives the new chat the open chat's model even when another is loaded.
User steps: have two chats on two different local models; load model A; click the chat that used model B in the sidebar; type; press Enter.
Sees: green ready line (of A) under B's name, enabled box; after Enter a red banner "A different model is loaded right now", and the box is empty (text gone).
Fix: in ChatView compute `const loadedHere = localPath !== null && isLoadedNow(runtime, localPath)`; if local and not loadedHere, `disabledReason = "Model B is not loaded. Choose Load at the top."`; in RuntimeIndicator `Status`, treat `ready/starting/failed` as applying only when `runtime.modelPath === chatPath`, else show the "Not loaded · Load" branch; same guard for `nCtx`, `unsupported`, `used` meter. Also see M2.

## M2. MAJOR: the message box is emptied before the send is accepted, so any refusal loses text and attachments

- Composer.tsx:274-280: `props.onSend(...)` is fire-and-forget, then `setText("")`, `setAttached(empty)`, `setDocuments([])`, `setChips([])`.
- Refusals that happen before the message is stored (src-tauri/src/chat.rs:600-680): `no_vision` (:635) "This model was loaded without an image file, so it can't read images", `model_not_loaded` (M1), a document too big for the context (save_documents), unreadable mention, "reply already running" (app.ts:495 returns silently, so the text just vanishes), remote endpoint down (resolve_target). store.send (app.ts:512-519) only sets `error`; nothing puts the draft back.
- Vision: Composer never learns whether the model reads images (no `runtime.vision` use in Composer.tsx), so Attach -> image thumbnail looks fine on a text-only model; the refusal comes after Send with the image already discarded.
- Edit and resend has the same shape: MessageItem.tsx:172 `setEditing(false)` right after `onEditResend` (void), so a refused edit is gone.
User steps: model without image file loaded -> paste a screenshot, write 3 paragraphs -> Enter. Sees red error, empty box.
Fix: make `onSend` return a Promise<boolean> (store.send returns true only when `ipc.sendMessage` was accepted - i.e. on `started`), and in Composer clear the draft only on success; on failure restore text/images/docs/chips. For vision, disable/flag the attach of images (and show "This model can't read images" under the thumbnails) when `runtime.state==="ready" && !runtime.vision` for a local chat (backend already exposes `status.vision`, chat.rs:635).

## M3. MAJOR: "Settings -> Models" does not exist (the tab is "Hugging Face"); gated-model errors send the user to a dead end

- Wrong text: src-tauri/src/downloads.rs:975, :1039, :4431; src-tauri/src/hub.rs:40 (hf_error `NeedsToken` nextStep); src-tauri/src/studio/errors.rs:1555, :2711. Settings tabs are General, Local models, Reverse engineering, Other apps, Endpoints, Studio, Hugging Face, MCP servers, ... (SettingsDialog.tsx:683-698). The correct words already exist in src/lib/words.ts:2468 ("Settings -> Hugging Face"), used by Studio only.
- Shown verbatim: Models -> Downloads row (models/Downloads.tsx:114-117, no button) and the Browse/RepoDetail ErrorBanner (Browse.tsx:~123, RepoDetail.tsx:~96). Studio's GateLine (ModelCard.tsx:~330) has a working "open Settings" button; chat Models has none.
User steps: Models -> Browse -> open a gated repo (e.g. meta-llama/...) with no token -> Download or just open it. Sees "This model is gated. Add a Hugging Face token in Settings -> Models." There is no such page; no button.
Fix: change the 7 Rust strings to "Settings -> Hugging Face", and give ErrorBanner callers an `action` ("Open Settings") for code `hf_needs_token` that dispatches `app:open-settings` with detail "huggingface" (as ModelCard.tsx does).

## M4. MAJOR: model downloads (chat and Studio, 4-40 GB) never check free disk space first

- src-tauri/src/downloads.rs:1704 `start` -> `record_locked` -> `spawn_group`: no free-space check. `rg` finds the only preflight in crates/reverse/src/diskspace.rs (Ghidra install). The only handling is after the fact: crates/models/src/download.rs:50-55 maps ENOSPC to `DiskFull`, shown as "The disk is full. Free some space ..., then resume" (downloads.rs:1014).
- RepoDetail/Studio ModelDetail show a memory-fit badge ("Fits") next to Download, with nothing about disk, so the screen offers a download that cannot finish (the "offers then cannot" class); the user waits for most of the transfer, then a failed row.
User steps: <40 GB free, Models -> Browse -> a 50 GB quant -> Download.
Fix: before `insert_group`, sum remaining bytes (size minus partial) and compare with `fs` available space of the destination volume (+ margin); return `disk_full` with "needs X GB, Y GB free" up front. Show the same line next to Download.

## M5. MAJOR (suspected-tight): `window.confirm` replacement dialog text and native dialog come up after the destructive action - see B1 (not separate). 
(Not counted twice.)

## M6. MAJOR: Browse treats any `a/b`-shaped search as a repository id, so "author/partial-name" can never be searched
- models/Browse.tsx:~63 `if (/^[\w.-]+\/[\w.-]+$/.test(q.trim())) { setSelected(q.trim()); return; }` -> RepoDetail -> `hubRepo` -> `hf_not_found` banner "That repository was not found, or it is private. Check the name." (hub.rs:46-49) with only "Back to results".
User steps: Browse, type "bartowski/Llama-3.2" (an author and a name fragment, which HF search supports). Sees the repository page with a red not-found box; the list below never loads.
Fix: on `hf_not_found` from the direct open, fall back to `ipc.hubSearch(q)` (and show results), or only auto-open on Enter / when the repo exists.

---------------------------------------------------------------------
## Minor findings

m1. Drop/paste of more than 8 documents silently keeps 8: Composer.tsx:209 `.slice(0, MAX_IMAGES)` (image constant reused), no notice (images get `attached.cut` warning at :86/:190; documents do not). Also one bad image rejects the whole `Promise.all` (:202) so the valid documents in the same drop are dropped too. Fix: own limit + "cut" notice; use `allSettled`.

m2. Composer text, chips and attachments are one state for the whole app (Composer.tsx:98-110, not keyed by chat in ChatView.tsx:645): a half-typed message and its `@` chips follow you into another chat. Chips are checked with the new chat id (:261) so a stale chip gives "cannot be read" there. Fix: key `<Composer key={chatId}>` and keep drafts per chat.

m3. Welcome/no-chat state contradicts itself while a model loads: ChatView.tsx:272 `disabledReason = runtime.state==="ready" ? null : "Choose a model to start chatting"`, but Welcome.tsx:76-96 shows "<model> Loading..." with the model already chosen. Fix: say "The model is still loading..." for `starting`.

m4. Out-of-order search results: store refreshChats (app.ts:446-450) and Browse.run (Browse.tsx:~60-75) have no sequence guard (modelOptions has one, app.ts:576). Typing quickly with a slow answer shows the list of the older text. Also Browse flashes "No matching models." before the first search starts (Browse.tsx:150: `!busy` is true on the first render).

m5. Sidebar rename/delete icons are `hidden ... group-hover:block ... focus:block` (Sidebar.tsx:300, :311): `display:none` elements cannot take focus, so keyboard and touch users cannot reach Rename/Delete at all. Fix: `opacity-0 group-hover:opacity-100 focus:opacity-100` (keep them in the tab order).

m6. Swallowed rejections that leave no feedback: Stop (ChatView.tsx:650 `void stop(...)`, store app.ts:548), BackendDownloads Cancel (BackendDownloads.tsx:136 `void ipc.cancelPackDownload`), Sidebar rename/delete (`void renameChat`, `void deleteChat`, Sidebar.tsx:~193, ~345), `setSearch -> void refreshChats()` (app.ts:442), Studio EmptyStates `void s.openDetail` (EmptyStates.tsx:~53), Settings Updates section disappears silently if `updateStatus()` fails (SettingsDialog.tsx:339 `if (!status) return null`, :318 catch). Fix: route to `showError(toErrorInfo(e))`.

m7. Welcome's footer claims "Every action needs your approval" (Welcome.tsx:~170) directly under text that says Allow all / Full access switch that off. Reword to "Asks before it changes anything by default".

m8. `ToolsPanel` says "Tools (unavailable)" but the panel still lets the user switch tools on and shows token cost (ToolsPanel.tsx:345-380); only a warning line says the model cannot call them. Fix: disable the switches (or hide the cost) when `unsupported`, and base `unsupported` on the chat's own model (see M1).

m9. Trusted Types audit result (no bug found today): of the Radix parts the app imports (AlertDialog, Dialog, DropdownMenu, Checkbox, Popover, RadioGroup, Select, Slider, Switch, Tabs, ToggleGroup, Tooltip) only Select writes an HTML string (node_modules/@radix-ui/react-select/dist/index.mjs:768, exactly RADIX_SELECT_VIEWPORT_STYLE, installed 2.4.1). react-remove-scroll/style-singleton use `createTextNode` (not a sink). Latent trap: @radix-ui/react-scroll-area (index.mjs:184) writes a different `<style>` string via dangerouslySetInnerHTML; it is NOT in ALLOWED_HTML (src/lib/trustedTypes.ts:19). Nothing imports ScrollArea today; the day someone does, the window goes blank again on WebView2. Add that string to the allow-list now (or ban the import in eslint). mermaid runs inside the sandbox frame, not the main page. SelectField.tsx:27 and main.tsx:15 both install the policy; overlay.html/indicator.html use no Select.

---------------------------------------------------------------------
## Looked at and found sound (no finding)
Update install while replying/Studio job (updates.rs:688-721 stops Studio first, restores on failure, UpdateBox warns); delete chat during a stream (chat.rs:466-486 cancels first); stream error / Stop / chat switch (app.ts onStreamEvent, "elsewhere" line); empty Studio states; backend packs availability on machines without a card (packs_cmd.rs availability() + disabled button with reason); gated Studio models (GateLine); download errors mapped to plain words (except M3).

## Not traced (suspected, needs a run)
- Resume-after-restart of a paused download: at_start/Resume logic (downloads.rs:1816) looks right but the 5k-line file was not read in full.
- Studio LoRA/reference-image mismatches (InputZones, LorasSection) were skimmed only; the Composer's inputProblems/settingsProblems path looks complete.
