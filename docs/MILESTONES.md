# Milestone summaries

One section per milestone of ARCHITECTURE.md section 19: what works, how to test it by
hand on your Windows PC and your Mac, known issues, open TODOs and the dependencies the
milestone added. The CHANGELOG has the full list of changes.

Builds come from the latest green **CI** run on the branch (*Actions → CI → Artifacts*:
`windows-installer`, `macos-dmg`). See the README for opening unsigned builds.

Linux is used for development and automated end-to-end runs only (`e2e/`). Everything
that depends on a real GPU, the keychain, window behaviour or an installer has to be
checked on your machines with the steps below.

---

## M0 — Scaffold

**Works:** Cargo workspace; Tauri 2 shell with navigation locked to the app's origin,
two capability files (main, overlay), every command explicitly granted; strict CSP; CI
on Linux, Windows (NSIS installer) and macOS (dmg); release workflow with signing
placeholders; cargo-deny.

**Builds:** Windows 10 and 11, x64: one NSIS installer (it downloads WebView2 on a PC that
does not have it). macOS 13.3 or later: Apple silicon disk image (M1 or newer; Intel Macs were
dropped in 0.6.0, with 0.5.2 as the last version for Intel Macs). CI checks every program in the
bundle targets arm64 and links only system libraries.

**Manual test (both machines):**
1. Install the build. Windows: SmartScreen → *More info → Run anyway*. Mac: right-click → *Open*.
2. The window opens with the sidebar and an empty chat. *Settings* (gear, or Ctrl+, / Cmd+,) opens; switch Light / Dark / System and check the whole UI follows.
3. Close and reopen: a second launch focuses the first window instead of opening another.

**Known issues:** builds are unsigned (SmartScreen, Gatekeeper). Intel Macs are no longer built
from 0.6.0 onward (last version: 0.5.2).

**Dependencies:** the workspace set of ARCHITECTURE.md section 18 (Tauri 2.12 and its
plugins: dialog, opener, clipboard-manager, global-shortcut, single-instance).

---

## M1 — Runtime and chat

**Works:** llama-server as a managed child (Job Object on Windows, process group plus a
reaper on macOS) with load progress, restart and backend step-down; streaming chat with
stop, regenerate (version arrows), edit-and-resend, search, rename, delete, per-chat
model and system prompt, tokens/s; OpenAI-compatible endpoints with keys in the
keychain; *Settings → Diagnostics → Run backend check*.

**Manual test — Windows PC:**
1. Model picker → *Open a GGUF file…* → pick any GGUF. The indicator goes from loading (with progress) to ready; the header shows backend and context.
2. With that model loaded, *Settings → Diagnostics → Run backend check*. Expect Vulkan listing your RX 9070 XT and CPU, each with a timed generation; note both tokens/s numbers (this decides D3's Auto order). Without a loaded model the report lists devices only. *Open logs folder* shows the saved report.
3. Send a message; tokens stream, tokens/s appears. Press Stop mid-reply: "Stopped". Regenerate: "2 / 2" arrows switch versions. Edit your message and resend: the old branch stays reachable.
4. Task Manager: one `llama-server.exe` under the app. End the app's process tree from Task Manager → `llama-server.exe` disappears too.
5. *Settings → Endpoints*: add LM Studio or Ollama if you have one; pick its model in a new chat. If the server does not report its context size, *Context size when a server does not report one* on the same page sets what the app plans with (default 4,096 tokens).

**Manual test — Mac:**
1. Step 1 as above.
2. With the model loaded, backend check: Metal (Apple M5) and CPU, each with a timed generation.
   On an Intel Mac the check lists CPU first, then Metal, each with a timed generation; a model loaded with Backend on Auto shows `cpu` in the header, and picking Metal in *Settings → Local models* and loading again shows `metal`.
3. Steps 3 and 5 as above.
4. Activity Monitor: one `llama-server`. Force-quit the app → `llama-server` exits within a few seconds (the reaper).
5. Keychain: adding an endpoint key may raise a keychain prompt on this unsigned build (see Known issues).

**Known issues:** WebView2 crash reporting is disabled by command-line switches only (wry
does not expose the documented setting; unverified on real Windows). (Since M8: the
header warns "Loaded but slow" or "N of M layers on the GPU" after a load.) Unsigned macOS builds can trigger repeated keychain prompts.
Upstream llama.cpp build attestations are not verified; downloads are checked against the
SHA-256 pins in `llama.lock.json`.

**Dependencies:** from section 18 only: `reqwest` (native TLS, the OS proxy and
certificate store), `rusqlite` (bundled SQLite), `keyring-core` with the platform stores,
`process-wrap`, `tracing-appender`.

---

## M2 — Model manager and first run

**Works:** Hugging Face search (GGUF chat models) with every quantization and a
green/yellow/red fit verdict for your hardware; downloads with pause/resume, resume after
restart, SHA-256 verification; installed models with badges from the GGUF header;
import; delete; models folder setting; first-run screen suggesting a catalog model;
image attachments for vision models (with their projector); PDF and text attachments;
ROCm and CUDA backend packs downloaded on demand and verified by SHA-256.

**Manual test — Windows PC:**
1. Fresh install: the first-run screen suggests a model for your RAM/VRAM. *Skip for now* also works.
2. *Models* (Ctrl+M) → *Browse* → search "qwen3". Open a repo: each file has a fit badge; your 16 GB card should show 8B Q4 as green.
3. Download a small model; pause, resume, quit the app mid-download, restart: it resumes. When done it appears under *Installed* and loads.
4. *Settings → Local models → Backend downloads*: ROCm is offered only on a new enough Windows build and RX 9000 series; CUDA only with an NVIDIA GPU. If offered, download ROCm, accept the license, and load a model with backend ROCm.
5. Attach an image to a chat with a vision model (e.g. SmolVLM, Qwen2.5-VL): the model describes it. Attach a PDF: the model can quote it.

**Manual test — Mac:**
1. First run: the suggestion should fit 16 GB (about an 8B-class model at ~16k context). On an Intel Mac the suggestion is sized for free system memory, because models run on the CPU there.
2. Steps 2, 3 and 5 as above (no backend packs on macOS).

**Known issues:**
- The catalog's entries are not yet marked tested on your machines, so first run never preselects one (run `scripts/catalog_test.py`, see below).
- *Refresh catalog* (*Settings → General → Model catalog*) is disabled until the updater key exists. With the key, each release attaches the signed catalog.
- Template shapes for every catalog chat model are checked in CI (`catalog.yml`, `scripts/catalog_test.py --shapes-only`, reading only GGUF headers) and a nightly sweep (`engine-coverage.yml`) tracks Hugging Face GGUF architectures against llama.cpp; full tool-call round-trip runs of `scripts/catalog_test.py` remain manual.
- The bundled `llama-fit-params` is not run yet, so the fit verdict stays the estimate from the GGUF header even once the file is local.
- The ROCm and CUDA license texts are not shown in the app before download or saved beside the pack; the dialog names the license and links to it.

**TODO for you:** on each machine run `python3 scripts/catalog_test.py --entry <id> --server <path to llama-server> [--device Vulkan0]` (`--list` shows the ids). When it passes, copy the printed `tested` object into that entry's `"tested"` field in `catalog/models.json`.

**Dependencies:** from section 18 only: `minisign-verify` (signed catalog), `pdf-extract`
(PDF attachments, in a worker process), `sha2`.

---

## M3 — Agent loop, MCP host, approvals, audit, files tool

**Works:**
- Every reply is an agent turn: the model can call the tools switched on for the chat. Tool calls show as cards (arguments, live output, result, duration); the header shows context used.
- Approval cards in the chat: *Allow once*, *Allow for this chat*, *Deny* (with a note the model sees). Input is ignored for 700 ms after a card appears, Enter never approves. Stop (button, Esc or the global hotkey) closes an open card and cancels the call.
- One audit row per tool call (*Settings → Audit log*, filter and export).
- Per-chat *Tools* panel with per-tool token estimates; files and skills are on in a new chat.
- *Settings → MCP servers*: paste a Claude Desktop / Cursor / VS Code config; secrets move to the keychain; a new server's tools start off; per-tool "allow any arguments" and "always ask"; status, restart, log tail.
- Built-in servers: files, terminal, git, skills (terminal and git off by default).

Automated: `e2e/m3_agent.py` passes against the real llama-server with Qwen3 0.6B
(Allow once, Allow for this chat then a call under the grant, Deny, Stop with a card
open, audit rows).

**Manual test — both machines** (use a tool-capable model, e.g. Qwen3 8B):
1. *Settings → Permissions → Approve a folder* → pick a test folder with a text file in it. Approving your home folder shows a warning; the app's own folders are refused. In a chat, *Tools → Folders for this chat* lists it; *Approve a folder for this chat…* adds one for that chat only, and the selected folder is where relative paths start.
2. New chat: "Read notes.txt in my folder and summarise it." A `read_file` card appears with the full path. Click *Allow once*: the result card shows the file, the model answers.
3. Ask again with *Allow for this chat*; a third read in the same chat runs without a card. Check *Settings → Audit log*: allow_once, allow_for_chat, allowed_by_grant.
4. "Create hello.txt containing hi." The card shows a diff. *Deny* with a note: nothing is written, the model mentions your note.
5. Ask for a write, and while the card is up press the global stop hotkey (Windows Ctrl+Alt+Backspace, Mac Ctrl+Option+Delete) with another app in front: the card closes, the call shows Cancelled.
6. *Tools* panel: switch on Terminal; ask "what is in this folder? use run_command". Windows runs PowerShell 5.1, Mac runs zsh. `dir`/`ls` can be granted; `rm`/`Remove-Item` always asks.
7. MCP: *Settings → MCP servers → Add servers*, paste e.g. `{"mcpServers":{"everything":{"command":"npx","args":["-y","@modelcontextprotocol/server-everything"]}}}` (needs Node.js). Confirm the warning. The server goes Running; open it, switch on `echo`; in a chat ask the model to echo something: card shows server, tool and arguments.
8. Paste a config with `"env": {"API_KEY": "abc"}`: the preview reads *Saved in the system keychain: API_KEY*. After adding, the server row does not show the value. Windows Credential Manager (*Windows Credentials → Generic Credentials*) has `mcp-secret:<server name>.env.API_KEY.io.github.sugarhappy8.harnessui`; macOS Keychain Access has an item for `io.github.sugarhappy8.harnessui` with account `mcp-secret:<server name>.env.API_KEY`. Either holds `abc`. (The app's database keeps only `${secret:<server name>.env.API_KEY}`.)

Also: a per-chat *Thinking on/off* switch in the header for local thinking models.

**Known issues:**
- MCP servers that need OAuth sign-in are not supported yet.
- When a remote endpoint rejects a request that carries tools, the app retries once with built-in tools only (0.4.0); it does not remember the rejection or switch tools off for that model.

**TODOs:** verify Ollama's thinking-off field on a real Ollama (0.5.0 checked it against
Ollama's documentation only: `reasoning_effort: "none"`, pinned by a test); replace the
bounded echo look-back in the text-call parser with a linear scan.

Done in 0.5.0: pictures in the results of MCP tools count against the per-result cap, for a
model that can see them (1,024 tokens each, left out with a note when they do not fit);
Mistral's tool-call ids were checked against the chat template of the catalog's Mistral
model, which has none, so nothing changed (an older template such as Mistral Nemo's wants
exactly 9 characters, and the ids the app makes have 37).

**Dependencies:** none new in the workspace (rmcp, jsonschema, process-wrap, async-trait,
sha2 were already listed in section 18 and are now used by `mcp-host` and `agent`).

---

## M4 — Terminal and git

**Works:** terminal (`run_command`): PowerShell 5.1 via `-EncodedCommand` on Windows, `zsh
-lc` with the login environment captured at start on macOS; secret-looking variables
removed; 1 MiB output cap; timeout and Stop kill the process tree; the fail-closed
command classifier decides what a grant can cover. Git tools on system git with hooks,
fsmonitor, external diff, pager and repository credential helpers off; repositories
whose own config defines filter/merge/diff drivers are refused; push always asks and
re-checks its URL.

When Git is not installed (most Windows PCs), the same seven git tools run through a
built-in libgit2: no hooks, no LFS, https only; clone, pull and push run in a worker
process that Stop kills; private repositories use a token per host from Settings → Git
(kept in the keychain). Settings → Git also sets the name and email for commits.

**Manual test — Windows PC:**
1. Switch on Git in a chat; ask for `git status` in a repository folder you approved, then a commit (card), then a push (always asks; the card shows the push URL).
2. If Git is not installed: Settings → Git says the built-in library is in use. Add a token for github.com, then ask the model to clone a private repository of yours into an approved folder.
3. Start a large clone and press Stop: it ends within a second.

**Manual test — Mac:** step 1 (macOS ships git with the developer tools; without them
the app uses the built-in library like on Windows).

**Known issues:** the built-in library cannot use Git's credential helpers (tokens per
host instead) and has no SSH remotes.

**Dependencies:** `git2` 0.21 with vendored libgit2 (the fallback when Git is missing;
https through WinHTTP / SecureTransport, no ssh); on macOS `vendored-openssl`, because
libgit2-sys calls OpenSSL's init on every Unix even when it does not use it for TLS (the
macOS app links nothing outside the system, checked in CI). Tree-sitter grammars for the
command classifier were already in section 18.

---

## M5 — Skills

**Works:** *Settings → Skills*: import a folder or a zip (picked in a native dialog;
absolute paths, `..`, symlinks, more than 512 files or 16 MiB are refused), create and
edit SKILL.md with the strict validator, enable/disable, delete, open the folder, and
optionally read `~/.agents/skills`. Enabled skills appear in the prompt's skills index;
`load_skill` and `read_skill_file` never ask (D11) and are audited as "allowed without
prompt".

Automated: `e2e/m5_skills.py` (create in the editor, the model loads it, audit row,
disable, delete).

How to write a skill: [skills-guide.md](skills-guide.md).

**Manual test — both machines:**
1. *Settings → Skills → New skill*, name `magic-number`, body "The magic number is 4242". *Validate* → no problems → *Save*.
2. New chat: "What is the magic number? Load the skill." The `load_skill` card runs without asking; the model answers 4242.
3. *Import zip…* with a skill zip from another agent app; it appears turned off. Turn it on: new chats can load it. Turn it off again: it disappears from new chats' prompts.

**Dependencies:** none new.

---

## M6 — Browser tool

**Works:** the `browser` tools (navigate, snapshot, find, read text, click, type, fill a
form, press a key, screenshot, back) drive a browser window of the agent's own (Chrome,
Edge, Brave, Vivaldi or Chromium; on a Mac with none, one downloaded from Settings →
Browser) with a separate profile in the app's data folder, over a pipe (no listening port) or, as a
setting, a loopback port. Every document request on every tab and frame is checked in
the browser itself: `http`/`https` only, and this computer's own addresses (including the
local model server) and, unless allowed, private networks are blocked, including after
redirects. Form submissions and anything that sends data with a navigation are held until
you approve them; leaving a site asks; file choosers and downloads are refused. Settings →
Browser chooses the browser, the port mode, private networks and strict sites.

Automated: the browser crate's tests run against a real Chromium (blocking, held
submissions released or failed, pop-ups, Stop releasing held requests); `e2e/m6_browser.py`
checks the integration in the app.

**Manual test — both machines** (a vision model is not required):
1. In a new chat the Tools button should already count the ten Browser tools (context of 8,192 or more and a browser installed; otherwise switch on Browser in the Tools panel). Ask: "Open https://example.com and tell me the page's heading." A navigate card shows the host; allow it. A Chrome window opens (not your own profile: no bookmarks, not signed in); the model reads the heading.
2. Ask it to search something on a site with a search box: typing asks per site; pressing Enter in the search field shows a submission card (D8). Deny: the page does not change.
3. Ask it to open `http://127.0.0.1:8080` or your router's address: refused without a card (private networks are off by default).
4. Press Stop while a card is open: the card closes and the held request is cancelled.
5. Mac without Chrome or Edge (or with them moved away for the test): the Tools panel's Browser group says no browser was found and shows *Set up the browser*. In Settings → Browser, *Download a browser for the agent*: progress, then "Installed (version 157.0.8103.50)". Repeat step 1: a "Google Chrome for Testing" window opens. *Remove* deletes it again. (Not yet run on a real Mac.)

**Known issues:** see CHANGELOG (M6).

**Dependencies:** `tokio-tungstenite` 0.30 (WebSocket client for the optional
loopback-port mode only; no TLS, no default features); `windows` features for the
Windows pipe handles (already in the lock).

---

## M7 — Computer use

**Works (Windows and macOS only):** screenshots of one monitor with this app's windows
left out and a cursor marker drawn in, resized exactly as llama.cpp resizes them for the
model; clicks, moves, drags, scrolls, typing and key combinations through one injector
that refuses any input that would land on this app (including WebView2's processes),
re-checks the target app before every event, refuses elevated windows on Windows, and
releases every held key and button on Stop, a panic or exit. Grants are per kind of input
and per application (D7); terminals, system settings and password managers always ask.
While it acts, a red border and an "AI is controlling this computer" bar with a Stop
button stay on screen. There is no per-model setup: the way a model writes screen
positions is picked from its name, and Settings → Computer use can override it.

**Manual test — Windows PC** (needs a vision model with known coordinates, e.g. a
Qwen2.5-VL-based model such as UI-TARS-1.5-7B):
1. Load the model. Tools panel → switch on Computer (nothing to set up; Settings → Computer use shows "Automatic: pixels of the image the model saw" for a UI-TARS-1.5 model).
2. Open Notepad. Ask: "Take a screenshot, then click in the Notepad window and type hello." Approve the screenshot card, then the pointer card (it names notepad.exe) and the keyboard card.
3. While it works the red border and the Stop bar are visible; press Ctrl+Alt+Backspace: everything stops, no key stays pressed.
4. Ask it to click on harnessUI's own window: refused ("covered by this app's window").
5. Run an admin Command Prompt and ask it to type there: refused ("running as administrator").

**Manual test — Mac:**
1. Settings → Computer use: Screen Recording and Accessibility show "not allowed"; *Open System Settings*, allow harnessUI, come back, *Check again* (restart the app if macOS asks).
2. Steps 1–4 as above with TextEdit; the stop hotkey is Ctrl+Option+Delete.
3. Put TextEdit in full screen: the border and Stop bar still show on that Space.

**Known issues:** unsigned macOS builds lose the two permissions on every new build (a
Developer ID fixes that). The convention is picked from the model's name; for a model the
app does not know it is a guess (a 0–1000 grid), so if clicks land in the wrong place,
choose another one in Settings → Computer use. Whether clicks land correctly with real
models on real hardware has not been tested yet.

**Dependencies:** `image` 0.25 (bicubic resize identical to llama.cpp's, PNG; already in
the lock through Tauri); `xcap` 0.9 (Windows monitor capture, named in 9.3); `enigo` 0.6
(keyboard input, pointer input on macOS); the `objc2` family (ScreenCaptureKit,
CoreGraphics, AppKit; the same bindings Tauri uses, no Swift build step).

---

## M8 — Polish

**Works:** updater (only in builds with the updater key; since 0.0.8 it checks by itself
shortly after start and every 6 hours unless turned off, downloads and verifies a newer
version in the background, and shows an "Update ready" box with *Restart and update*,
*Later* and *What's new*); keyboard shortcut sheet (Ctrl+/ or Cmd+/) and
chat-list toggle (Ctrl+B or Cmd+B); the 8.1 message for models without tool support;
third-party notices generated and checked in CI; an offline gate (`e2e/m8_offline.py`:
no outbound request through any proxy during start, a local chat and all twelve settings
pages). The release workflow fetches the pinned llama.cpp runtime, signs and attaches the
catalog (since 0.0.8 every release needs the updater key), and fails if the draft release
is missing an installer, a platform in `latest.json` or the catalog. The Windows installer
stops a stray `llama-server.exe` running from the install folder before it copies files.

**Manual test — both machines:**
1. A CI build: *Settings → General → Updates* says this build cannot update itself. A release build (0.0.8 or later, made after you set up the key; README, "Signing"): *Check for updates automatically (contacts github.com)* is ticked, *Check now* works, and the line under it says it is up to date.
2. Press Ctrl+/ (Cmd+/): the shortcut list opens, including your stop hotkey. Ctrl+B hides and shows the chat list.
3. Offline: turn off Wi-Fi / unplug the network, start the app, load a downloaded model and chat; everything works and nothing reports a network error except Hugging Face search.
4. The first real update, once the version after 0.0.8 is released: install 0.0.8 (on a Mac, drag it into Applications and open it from there), then click *Check now* or wait for the automatic check. The "Update ready" box appears; *What's new* shows that version's changes as plain text; *Later* hides the box until the next start. Click *Restart and update*: harnessUI closes, installs the new version and opens again; *Check now* in *Settings → General → Updates* then says you have the latest version, with the new number. On a Mac, also open a copy from the disk image and check that *Restart and update* says to move it to Applications.
5. Windows: quit the app, start `llama-server.exe -m <any .gguf>` from the install folder's `llama\main` (by default `%LOCALAPPDATA%\harnessUI\llama\main`) in a terminal, then run the installer again: it stops that server and installs without an "Error opening file for writing" prompt.

**Known issues:** the default offline gate sees proxied traffic only, while the Linux
`--namespace` run (`e2e/m8_offline.py --namespace`) also records direct DNS lookups; long
chats show their latest 80 messages with a "Show earlier" button rather than a
virtualised list; Rust types
are mirrored by hand in `src/lib/types.ts` rather than generated.

**Dependencies:** `tauri-plugin-updater` (listed in section 18; registered only in builds
that carry the updater key).

---

## M9 — Works out of the box on more machines (2026-11-11)

Not in the original plan: added at the owner's request after the first test builds.

**Works:**
- **Browsing without setup.** See M6: Browser on in new chats when it fits, Brave and Vivaldi found, a downloadable browser for Macs without one.
- **Computer use without setup.** See M7: the convention is picked from the model's name.
- **Subagents.** *Tools → Subagents* in a chat (each chat separately, like Computer) lets the model hand a task to a helper with its own fresh context, the same tools and the same approvals (cards start with "Subagent:"). One helper at a time; a helper cannot start another; Stop ends it at once; nothing of the helper is stored in the chat except its answer.
- **One Mac download for Intel and Apple Silicon** (macOS 13.3 or later). Intel Macs run models on the processor by default; Metal can be chosen in Settings → Local models.

Automated: `e2e/scripted_agent.py` check `subagent` (fresh context, the helper's approval card, audit rows, nested call refused, Stop in 0.3 s); unit tests for the browser download's unpacking and checksum, the default-tools rule, the model-name table and the Intel Mac backend choice; a real download of the pinned Mac browser on Linux; CI builds the universal app and runs its Intel half on an Intel Mac runner.

**Manual test — both machines:**
1. New chat, a tool-capable model. *Tools* → switch on *Subagents*. Ask: "Use a helper to read notes.txt in my folder and tell me only its first line." A `run_subagent` card appears and shows the helper's steps; the read asks with a card that starts with "Subagent:"; the answer comes back into the main chat. *Settings → Audit log* shows both calls.
2. While a helper is working, press Stop: everything ends at once.
3. Browser and computer use: the M6 and M7 steps, with nothing set up beforehand.

**Manual test — Intel Mac:** install the same .dmg. *Settings → Diagnostics → Run backend check* lists the CPU first; a model loads and answers (slowly). First run says "Intel Mac: models run on the processor".

**Known issues:**
- Nothing in this milestone has run on a real Windows PC or Mac: computer use with real models, the browser download through the Mac UI, the Intel build's window, and Brave or Vivaldi being driven are all untested.
- The downloaded browser does not update itself; a newer one comes with a newer app version. Since 0.5.0, *Settings → Browser* says when the downloaded browser is older than the one the app comes with and has *Download the new version*, which downloads the newer build when it is pressed and then deletes the older ones (not while a browser is running). Installing Chrome or Edge avoids this.
- A helper uses the same model, one request at a time; on the local server its requests replace the cached prompt, so the main chat's next request is slower.
- An Intel Mac patched to run macOS 13 without AVX2 cannot run the bundled llama.cpp.

**Dependencies:** none new (`zip`, already used for skills, is now also used by the browser crate).

---

## 0.5.0 Export — Save and print chats

**Works:** *More → Export chat…* in any chat exports the current branch as Markdown (with a `<name> files` folder when attached files and artifacts are included), a self-contained offline `.html` web page (with embedded `data:` pictures, strict `default-src 'none'` CSP, and escaped HTML), or PDF (via a hidden sandboxed iframe and the `harnessui-export-print` Trusted Types policy on Windows/Linux, falling back to the system browser; opening the system browser directly on macOS). *Settings → General → Your chats and data → Export all chats…* exports every chat (including archived chats) into a dated folder with live progress and a summary of any chat that could not be saved.

Automated: 19 Rust unit tests in `src-tauri/src/chat_export_tests.rs`, `commands_list_matches_capabilities`, and Vitest suites for `ExportChatDialog`, `printPage`, `chatExport`, `trustedTypes` (`srcdoc`), `SettingsDialog`, `ChatView`, `ipc`, and `words`.

**Manual test — both machines:**
1. Open a chat with a picture attachment, a code block, a web citation `[1]`, thinking, and a tool call. Open *More → Export chat…*, save as **Markdown**, and confirm the `.md` file opens cleanly and its `<name> files` folder holds the attachment.
2. Export the same chat as **Web page** (`.html`), disconnect from the internet, and open it in a browser: verify the picture renders, code blocks show their language, `[1]` jumps to the source list, and light/dark mode follows the OS.
3. Choose **PDF**: on Windows, confirm the system print dialog opens and *Save as PDF* produces a clean document; on macOS, confirm the default browser opens the page from `~/Library/Caches/<identifier>/exports` and *File → Print → Save as PDF* works.
4. Open *Settings → General → Your chats and data → Export all chats…*, choose a folder, and confirm all chats are written into a `harnessUI chats YYYY-MM-DD` folder with progress shown while running.

**Dependencies:** `pulldown-cmark` 0.13 (`default-features = false, features = ["html"]`), pure Rust Markdown-to-HTML parser.

---

## 0.6.5 — Ask my folder, away-from-home relay, Projects, Backup, Confinement, and Polish

**Works:** combines planned 0.7.0 and 0.8.0 into one release: *Settings → Library* (Ask my folder with PDF, Word worker, Markdown, and text indexing, hybrid vector/FTS5 search, citations, and per-project libraries); *Settings → My computers → Use from anywhere* (off by default, n0 region picker or own `https://` relay with `docs/relay-guide.md`, away QR/paste pairing); Projects, pinned chats, saved prompts with blanks and personas, MCP prompts/resources, and `+`/`/` composer menus; per-model chat format override; full offline `.zip` backup and restore; macOS Seatbelt terminal & benchmark confinement with *Allow once with internet* and the *Run terminal commands unconfined* escape hatch; sealed artifact previews via a refusing loopback proxy; fractional Retina clicks and *Settings → Computer use → Test the clicks*; audit log redaction on chat delete and argument caps; idle model unload and stored task notes; calmer tool groups, compact *ReplyChanges* card with *View changes* and 30-second *Redo*, incremental long-chat rendering, Studio viewer polish, unified Models hardware strip, and unified Radix controls/Settings with keyboard-accessible `<Tip>` tooltips.

**Manual test — Ask my folder (both machines):**
1. Quit any installed app and copy its data folder before upgrading; on first launch confirm existing chats, messages, and web sources are intact and `app.db.before-0.6.5` sits beside `app.db`.
2. Open *Settings → Library → Add a folder…* with 50–200 of your own PDFs and Word files (including one scanned PDF and one password-protected Word file). Watch progress and send a chat message while indexing to confirm indexing pauses while a reply runs.
3. Click **Show which**: confirm each skipped file lists its reason (scanned PDF, "Protected by a password").
4. In a chat with Library switched on, ask something only one file answers; check the approval card, citations, `[n]` chips, **Open file**, and **Show in folder**.
5. Edit one file, press **Check for changes now**, and ask again to confirm the updated text is found.
6. Press **Delete the index**: confirm passages clear while folders stay and re-indexing starts, your files are unchanged, and the earlier chat keeps its quoted passages.
7. Optional (OneDrive / iCloud Drive): add a folder containing an online-only file; confirm it is listed as online-only without triggering a download until you download it locally and press **Check for changes now**.

**Manual test — My computers from anywhere, Confinement, Sealed previews, Retina clicks, Backup:**
1. *Relay (two machines on different networks, e.g. phone hotspot):* switch on **Use from anywhere** on both machines, confirm the one-time relay notice appears once, pick one n0 region (or your own `iroh-relay` per `docs/relay-guide.md`), verify away pairing via QR or **Copy code** / **Paste the code instead**, and confirm chat routes direct or through the relay.
2. *Terminal confinement (Mac):* in a chat with an approved folder, run `touch ~/Desktop/e3-test.txt` (refused with confinement note), `touch ./e3-test.txt` (succeeds), and `curl -I https://example.com` (shows **Allow once with internet** and **Allow once (no internet)**). Toggle *Settings → Permissions → Run terminal commands unconfined* and verify the red **Unconfined** header badge appears at wide and 720×480 widths, then turn it off again.
3. *Sealed previews (Windows & macOS 14+):* open an HTML artifact written after outside content and verify the *Run scripts* notice reflects sealed previews (and keeps the open wording on macOS 13).
4. *Retina clicks & Test the clicks (Mac & PC):* run **Test the clicks** in *Settings → Computer use* with a vision model and confirm 5 rounds complete and offer the best-hitting grid.
5. *Backup & restore:* create a `.zip` backup in *Settings → General → Your chats and data*, inspect it, and restore into a test profile.

---

## 0.7.0 — MCP OAuth, Quick Ask, Schedules, Studio Tools, Voice Books/Transcribe, and Connect Media/Pooled Memory

**Works:** hosted MCP OAuth 2.1 browser sign-in with PKCE and keychain token storage; floating Quick Ask window with global shortcut and scoped capability; recurring Scheduled tasks with run log and background notice; Compare answers side by side; optional chat KV cache persistence (`--slot-save-path`, `--cache-reuse 256`); disk usage overview and audit log retention/erasure; Studio Mask Painter, Live Preview, ESRGAN upscalers, Ideogram 4 cloud UI, and chat media tools (`MediaRunCard`); Voice long-text audiobooks with WAV export and completion notice; streaming long-recording audio transcription (up to 3 hours / 2 GiB, `.txt`/`.srt`/`.vtt` export via `artifacts::export_text_file`, unsaved-transcript quit guard); single-install Voice folder ownership guard (`voice_folder_owner`, `voice_use_folder_here`); friendly Kokoro voice names and read-aloud highlighting; My computers `ALPN_MEDIA` transport + host Read aloud (`connect_list_engines`, *Settings → Voice → Read aloud on*); and My computers `ALPN_RPC` LAN-only pooled graphics memory (bundled `ggml-rpc-server`, loopback-only scrubbed helper, 16 GiB symlink-safe cache, `--device <local>,RPC0 --rpc 127.0.0.1:<port>`, *Settings → My computers* memory switches and *Clear shared cache*).

**Not built in 0.7.0:** Studio-over-Connect (`studio` asks refused with `notOffered`); speech-to-text over Connect and own cloned voices over Connect (OD-11f, refused with `notOffered`).

**Manual test — Hardware-only checks (Windows RX 9070 XT + Apple Silicon Mac):**
1. *Pooled memory (CN4, two computers on Ethernet LAN):* install the same 0.7.0 build on both machines. On the helper (no model loaded), enable Sharing, *Can use this computer*, and *Let `<borrower>` use this computer's memory*. On the borrower, enable *Use `<helper>`'s memory too* and load a local chat model larger than the borrower's VRAM alone. Confirm `ggml-rpc-server` starts on `127.0.0.1` on the helper, the model loads across `<local>,RPC0`, chat generates replies, stopping or toggling the switch ends `ggml-rpc-server`, an audit row (`lend-memory`) records bytes and seconds only, and *Clear shared cache* frees cached tensors. Confirm that loading a model on the helper first causes lending to be refused (`modelLoaded`) and the borrower falls back cleanly to local load.
2. *Read aloud across computers (CN3):* with a voice model installed on the host and Sharing + *Can use this computer* enabled, pick the host under *Settings → Voice → Read aloud on* on the guest and click Read aloud on a chat reply; confirm WAV audio plays cleanly and a `my-computers` `speak` audit row records sizes/seconds only.
3. *Voice audiobooks, long-recording transcription, and Talk timings:* test real audio playback, live Talk turn-end pauses, audiobook WAV export, and long recording `.srt`/`.vtt` export on both platforms.
4. *macOS bundle check:* build on Apple Silicon macOS CI and verify `scripts/fetch_llama.py check-macos-app` confirms `ggml-rpc-server` is arm64, links only system libraries, and carries `src-tauri/entitlements.plist`.



