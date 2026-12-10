# Hand checks before a release

Work through this list by hand before every release. Use the release build (the disk image or the installer from the draft release), not a development build. The automated tests cannot see a real window, speak into a microphone or watch a model move a real pointer, so these lines cover that.

Tick a line when it passes. If it fails, leave it unticked and write what you saw in the release pull request. A line marked **both** is done on the MacBook and on the Windows PC. A line about a feature that is not in the release yet stays unticked until that feature ships. A line with an M-number (M0 to M9) comes from that milestone's manual test in `docs/MILESTONES.md`. The other lines are checks for the release being shipped.

The result goes into the release pull request: the date, the version, each line that did not pass with what you saw, and how long the Mac part took. Do not paste recordings, keys or anything you said into it.

## 1. The Mac window

Done on the MacBook. Lines marked **both** are also done on the Windows PC, and part 4 does not repeat them.

- [ ] Install from the disk image: drag the app to Applications, then right-click it and choose Open, because the build is not signed. (M0)
- [ ] The window opens with the sidebar and an empty chat. Cmd+, opens Settings, and Light, Dark and System each change the whole window. A second launch brings the open window forward. (M0, **both**)
- [ ] With a model loaded, Settings → Diagnostics → Run backend check lists Metal and the CPU, each with a timed answer. On an Intel Mac the CPU is listed first. (M1)
- [ ] In a chat: Stop shows "Stopped", Regenerate shows the "2 / 2" arrows, and editing and resending keeps the old branch. (M1, **both**)
- [ ] If you have LM Studio or Ollama, add it in Settings → Endpoints and pick its model in a new chat. (M1, **both**, optional)
- [ ] Activity Monitor shows one `llama-server` under the app. Force-quitting the app makes it exit within a few seconds. (M1)
- [ ] Adding an endpoint key may raise a keychain prompt. Write down whether it asked, and how often. (M1, a known limit)
- [ ] First run suggests a model that fits 16 GB: about an 8B model at about 16k context. On an Intel Mac the suggestion is sized for free memory. (M2)
- [ ] Models → Browse, search "qwen3". Quit during a download and reopen: it resumes, then the model loads from Installed. A picture goes to a vision model and gets described, and a PDF gets quoted. (M2, **both**)
- [ ] Approve a test folder in Settings → Permissions. In a new chat, Allow once for a read; then Allow for this chat, and a third read runs with no card. Deny a write with a note: nothing is written. Settings → Audit log shows the rows. (M3, **both**)
- [ ] With an approval card open and another app in front, press Control+Option+Delete (the stop hotkey): the card closes and the call shows Cancelled. (M3)
- [ ] Turn on Terminal in the Tools panel and ask what is in a folder: zsh runs it, and `rm` always asks. (M3)
- [ ] Add an MCP server whose config holds a key. Its tools start off; a switched-on tool shows its server, name and arguments on a card. The server row never shows the key, and Keychain Access holds it under the app's name. (M3)
- [ ] With Git installed and switched on in a chat: git status works in an approved repository, a commit shows a card, and a push asks first and shows its address. (M4)
- [ ] Create the skill "magic-number" with the body "The magic number is 4242". In a new chat the model loads it with no card and answers 4242. Turned off, it leaves new chats. (M5, **both**)
- [ ] In a new chat the Tools button counts ten Browser tools. A Chrome window opens for example.com (not your own profile) and the model reads its heading. Asking for 127.0.0.1 is refused with no card. (M6, **both**)
- [ ] On a site with a search box, typing asks for permission for that site. Enter in the search field shows a submission card, and Deny leaves the page as it was. Stop with a card open closes it. (M6, **both**)
- [ ] With no Chrome or Edge (move them away for the test): Tools → Browser says no browser was found. Settings → Browser downloads one with progress, and Remove deletes it. Not yet run on a real Mac. (M6)
- [ ] Settings → General → Updates: a CI build says it cannot update itself, and a release build's Check now says it is up to date. (M8, **both**)
- [ ] Cmd+/ opens the shortcut sheet, which lists the stop hotkey. Cmd+B shows and hides the chat list. (M8, **both**)
- [ ] Turn Wi-Fi off: a downloaded model loads and answers, and only Hugging Face search reports a network error. (M8, **both**)
- [ ] Update from the previous release inside the app. The "Update ready" box appears, What's new shows the changes, Later hides the box until the next start, and Restart and update installs and reopens. A copy opened from the disk image asks you to move itself to Applications. (M8)
- [ ] After that update the microphone permission survives: the app does not ask for the microphone again.
- [ ] Tools → Subagents on, then ask for a helper to read `notes.txt` and give only its first line. The card starts with "Subagent:", the answer comes back, and Stop during a helper ends everything at once. (M9, **both**)
- [ ] On an Intel Mac, if Intel Macs are still supported: the same disk image installs, the backend check lists the CPU first, and a model answers, slowly. (M9)
- [ ] A chat database that cannot open (copy the data folder first): rename `app.db`, put a folder of that name in its place, and start the app. A box shows the folder's path and its buttons, not silence. Quit leaves no harnessUI process. Put the file back and press Try again: the chats are there. (**both**)
- [ ] Delete a chat that wrote a file containing a made-up word. The audit log says the rows were removed with the chat, and a search of the app's database files in the data folder finds nothing. (**both**)
- [ ] At about 720 x 480 the header stays one slim row. The approval mode (Allow all or Full access), the folder mark that says Whole computer, and the Cloud mark are all still in sight. Try half of the screen too. (**both**)
- [ ] Cmd+ and Cmd- change the text size, and at Settings → Text size 150% a long chat stays readable in a small window. (The Windows version is in part 4.)
- [ ] Export a single chat in each of its three formats (Markdown, a web page, a PDF). Open each file on the Windows PC, then run the export of all chats.

## 2. Talk with a real microphone

Done on both computers, first with speakers and then with headphones.

- [ ] Fill in the microphone checks M1 to M10 and the Talk grid in `docs/dev/0.4.1/owner-tryout.md`, for both computers.
- [ ] The first time Talk starts on the Mac, macOS asks for microphone access. Allow it, and the panel shows that it is listening.
- [ ] Say only "Okay" to Talk: it says it did not catch that, for a moment.
- [ ] Set the pause to Long and stop for a second mid-sentence: Talk waits. Set it to Short: it sends sooner.
- [ ] In a chat set to Full access, start Talk: the red warning and the button show, and the screen reader reads the warning once (NVDA on Windows, VoiceOver on the Mac). Press the button: the header offers "Ask first for this chat" and the warning goes. Repeat in Allow all.
- [ ] While an approval card is open, let Talk hear "yes": the card is not approved.
- [ ] Unload the chat's model while Talk runs, then speak: Talk says it is paused because the model is not loaded, and offers to load it.
- [ ] After several Talk turns, the app's data folder holds no audio file. Only the text you sent is kept.

## 3. Computer use with real clicks

Needs a vision model whose click positions the app knows, for example a UI-TARS-1.5 model, with Computer switched on in the chat's Tools. Use TextEdit on the Mac and Notepad on Windows.

- [ ] Ask: "Take a screenshot, then click in the window and type hello." The screenshot, pointer and keyboard cards each ask once, and the word appears. (M7, **both**)
- [ ] While it works, the red border and the Stop bar stay on screen. The stop hotkey (Windows: Ctrl, Alt and Backspace together; Mac: Control, Option and Delete together) stops everything, and no key stays pressed. (M7, **both**)
- [ ] Ask it to click into harnessUI's own window: it is refused. (M7, **both**)
- [ ] Ask it to type into an administrator Command Prompt on Windows: it is refused. (M7, Windows)
- [ ] Mac: TextEdit in full screen. The red border and the Stop bar still show on that Space. (M7, Mac)
- [ ] Mac: Settings → Computer use shows Screen Recording and Accessibility as "not allowed". Open System Settings, allow harnessUI, come back and press Check again. (M7, Mac)
- [ ] Settings → Computer use → Test the clicks, with each model that reads pictures: note the hits out of five. (**both**)
- [ ] Mac with a Retina screen: a model clicks the close button of a TextEdit window ten times. Write the number of hits in the release pull request.
- [ ] Windows: run Test the clicks at the monitor's usual scale, then once at 150%.

## 4. Windows-only checks

Done on the Windows PC with the installer from the draft release. Lines marked **both** in part 1 are not repeated here.

- [ ] Run the installer. SmartScreen warns; choose More info → Run anyway. The app then starts with a full window (sidebar and an empty chat), not a blank colour, and Settings opens. (M0)
- [ ] Quit the app. Start `llama-server.exe -m <any .gguf>` from the install folder's `llama\main`, then run the installer again: it stops that server and installs without an "Error opening file for writing" prompt. (M8)
- [ ] With a model loaded, Settings → Diagnostics → Run backend check lists Vulkan with your graphics card and the CPU, each with a timed answer. Write both speeds in the release pull request; they decide the Auto order. (M1)
- [ ] Load a model: the indicator goes from loading, with progress, to ready, and the header shows the backend and the context. Send, stop, regenerate and edit-and-resend as on the Mac. (M1)
- [ ] Task Manager: with a model running there is one `llama-server.exe` under the app, and ending the app's process tree also ends `llama-server.exe`. (M1)
- [ ] While a long answer is being written, stop the `llama-server.exe` process from Task Manager. The text so far should remain, with a notice that the engine stopped and a Continue button. Once the engine restarts, Continue finishes the answer.
- [ ] Models → Browse, search "qwen3": each file has a fit badge, and an 8B Q4 file shows green on a 16 GB card. (M2)
- [ ] Settings → Local models → Backend downloads: ROCm is offered only on a new enough Windows build with an RX 9000 card, and CUDA only with an NVIDIA card. Where offered, download it, accept the licence, and load a model on it. (M2)
- [ ] With Git installed and switched on in a chat: git status works, a commit shows a card, and a push asks first. Without Git: Settings → Git says the built-in library is in use; a token for github.com lets it clone a private repository into an approved folder, and Stop ends a large clone within a second. (M4)
- [ ] With an approval card open and another app in front, press Ctrl, Alt and Backspace together: the card closes and the call shows Cancelled. (M3)
- [ ] Windows Credential Manager holds the MCP key under an item for the app, and the server row never shows it. (M3)
- [ ] Ctrl with plus, minus or zero, and Ctrl with the mouse wheel, change the text size. Settings → Text size at 150%: after a restart the first frame opens at 150%.
- [ ] Crash-report switches: the WebView2 process that harnessUI.exe starts should carry `--disable-breakpad` and `--disable-crash-reporter`, which `WEBVIEW2_ARGS` in `src-tauri/src/lib.rs` sets. Check the command line in PowerShell or Task Manager, and write down which WebView2 processes carry them. The automated driver can replace these switches, so only this check proves them.
- [ ] Preview network (applies once the preview proxy ships; leave unticked until then): with a release build, make an artifact that tries a web connection, and allow its scripts. The app's WebView2 processes connect only to 127.0.0.1 (PowerShell: `Get-NetTCPConnection`), and the window and a chat still work.

## Afterwards

- [ ] Put the date, the version, each line that did not pass (with what you saw) and the time this pass took on the MacBook into the release pull request.
