# Hand checks before a release

Use this list by hand before every release, on the release build: the disk image or the installer from the draft release, never a development build. The automated tests cannot see a real window, speak into a microphone or watch a model move a real pointer, so these lines cover that.

Tick a line when it passes. If it fails, leave it unticked and write what you saw in the release pull request. The bracket at the end of a line names its source. An M-number is that milestone's manual test in `docs/MILESTONES.md`. A task id (E2.4, for example) names the change the line checks: if that change did not make this release, strike the line in the release pull request and say why. A line marked **after the release is published** waits until the release is public, because the updater reads the published release and a draft does not answer it. Its result goes into the next release pull request.

The result goes into the release pull request: the date, the version, each line that did not pass with what you saw, and how long the Mac part took. Do not paste recordings, keys or anything you said.

## 1. The Mac window

Done on the MacBook. A line marked **both** is also done on the Windows PC, and part 4 does not repeat it.

- [ ] Install from the disk image: drag harnessUI to Applications, then open it with right-click → Open, or with System Settings → Privacy & Security → Open Anyway. The build is ad-hoc signed. (M0)
- [ ] The window has a sidebar and an empty chat at first launch. Cmd+, (Ctrl+, on Windows) opens Settings. Light, Dark and System each change the whole window, and a second launch brings the open window forward. (M0, **both**)
- [ ] With a model loaded, open Settings → Diagnostics and press Run backend check. It lists the graphics backend (Metal on the Mac, Vulkan on Windows) and the CPU, each with a timed answer. An Intel Mac lists the CPU first. Write the speeds in the release pull request; on Windows they decide the Auto order. (M1, **both**)
- [ ] In a chat, press Stop mid-reply: it shows Stopped. Regenerate gives the "2 / 2" arrows, and editing a message and resending keeps the earlier branch. (M1, **both**)
- [ ] Optional: with LM Studio or Ollama installed, add it under Settings → Endpoints and use its model from a new chat. (M1, **both**)
- [ ] While a model is loaded, the app should run one `llama-server`. Check the count in Activity Monitor (Mac) or Task Manager (Windows). Force-quit the app (Cmd+Option+Esc on the Mac, then Force Quit): the `llama-server` process should be gone within a few seconds. On Windows, end the app's process tree in Task Manager, and the `llama-server.exe` process goes with it. (M1, **both**)
- [ ] Note whether saving an endpoint key brings up a keychain dialog, and how many times. (M1, known limit)
- [ ] On a new user account (so your own data folder is not touched) the first run offers a model that fits the machine: on a 16 GB Mac about an 8B model at about 16k context, and on an Intel Mac a size based on free memory, since models run on the processor there. On Windows it fits RAM and graphics memory. Skip for now also works. (M2, **both**)
- [ ] Models → Browse, search "qwen3". Start a download, quit partway and reopen: it resumes, and the finished model loads from Installed. Send a picture to a vision model (it describes it) and a PDF (the model quotes it). (M2, **both**)
- [ ] Approve a test folder under Settings → Permissions. In a new chat, a read asks: press Allow once. For the next read press Allow this tool in this chat; a read after that runs with no card. (M3, **both**)
- [ ] Deny a write and add a note: no file changes, the model reacts to the note, and Settings → Audit log lists the calls. (M3, **both**)
- [ ] With an approval card open and another app in front, press the stop hotkey (Control+Option+Delete on the Mac, Ctrl+Alt+Backspace on Windows): the card goes and the call reads Cancelled. (M3, **both**)
- [ ] Switch on Terminal in the Tools panel and ask what a folder holds. zsh (Mac) or PowerShell (Windows) runs the listing, and `rm` or `Remove-Item` always asks first. (M3, **both**)
- [ ] Add an MCP server whose config holds a key. Its tools start off. Switch one on and ask for it: its card shows the server, the tool and the arguments. The server row never shows the key; the key sits in Keychain Access (Mac) or Windows Credential Manager (Windows). (M3, **both**)
- [ ] With Git switched on in a chat: `git status` runs in an approved repository, a commit shows a card, and a push asks first and shows its address. (M4, **both**)
- [ ] Make a skill named `magic-number` whose text says the magic number is 4242. In a new chat the model loads it with no card and answers 4242. Turn it off and it leaves new chats. (M5, **both**)
- [ ] In a new chat with a browser installed and a model whose context is 8,192 tokens or more, the Browser group in the Tools panel is on and lists its eleven tools. Ask for example.com's heading: a browser window opens (a separate profile, not yours) and the model reads it. Asking for 127.0.0.1 is refused with no card. (M6, **both**)
- [ ] On a site that has a search field, typing asks permission for that site. Pressing Enter there brings a submission card; Deny leaves the page unchanged. Stop with a card open closes it. (M6, **both**)
- [ ] Mac with none of Chrome, Edge, Brave, Vivaldi or Chromium installed (move them away for the test): Tools → Browser shows the Set up the browser button. In Settings → Browser, download the agent's browser and watch the progress until it reads as installed. Leave it installed for the next line, and press Remove only after that. (M6, Mac)
- [ ] Copy the data folder somewhere safe first. Then, in the real data folder (the one named in the chat database line below), rename the version folder inside `agent-browser` (for example `157.0.8103.50`) to an older number such as `150.0.0.0`. Settings → Browser shows an out-of-date line and a button. The button downloads the new browser and removes the old folder; afterwards a chat can still run a browser task. (E8.3, Mac)
- [ ] Settings → General → Updates: on a CI build it says the build cannot update itself; on a release build, Check now says it is up to date. (M8, **both**)
- [ ] Cmd+/ (Ctrl+/ on Windows) opens the shortcut sheet, and the sheet lists your stop hotkey. Cmd+B (Ctrl+B) shows and hides the chat list. (M8, **both**)
- [ ] Wi-Fi off, app started: a downloaded model loads and answers, and apart from Hugging Face search nothing reports a network problem. (M8, **both**)
- [ ] After the release is published, update from the previous release inside the app. A box titled "Update ready" comes up, the What's new entry lists the changes, and Later hides the box only until the next start. Restart and update reopens harnessUI on the new version. (M8, after the release)
- [ ] After the release is published, run harnessUI from the mounted disk image (a copy that is not in Applications) and choose Restart and update: it should first tell you to move the app to Applications. (M8, Mac, after the release)
- [ ] After the release is published, on the update that follows the first release signed with the certificate (or on a second build of the same version, as the F4.3 check does), the Mac does not ask for microphone access again. The first update from the ad-hoc build may ask once. (F4.4, after the release)
- [ ] In a chat, switch Subagents on in the Tools panel. Then ask for a helper to read `notes.txt` and return only its first line. The card begins "Subagent:", the answer comes back to the chat, and Stop during a helper ends everything at once. (M9, **both**)
- [ ] Intel Mac, if you have one: the disk image should install as usual, the backend check should list the CPU first, and a model should answer, though slowly. (M9)
- [ ] Quit harnessUI. Save a copy of the data folder first, somewhere else. Its path is `%LOCALAPPDATA%\io.github.sugarhappy8.harnessui` on Windows and `~/Library/Application Support/io.github.sugarhappy8.harnessui` on the Mac. In that real folder, move `app.db` aside as `app.db.keep` and put an empty folder called `app.db` in its place. Start harnessUI: a box titled "harnessUI can't open your chats" offers Try again, Open logs folder and Quit. Open logs folder opens the logs, and the box comes back. Quit leaves no harnessUI process. If harnessUI is still open, quit it. Then delete the empty folder, move `app.db.keep` back to `app.db`, and either press Try again in the box or start harnessUI again: the chats return. (A1.2, **both**)
- [ ] In a chat, have the model write a file that contains a made-up word such as `tanglewort`, approve the write, then delete that chat. Settings → Audit log lists the rows removed with the chat. Quit harnessUI, then search the database files in the data folder named in the chat database line above: on the Mac, in Terminal, `grep -c tanglewort app.db*` (every count must be 0); on Windows, in PowerShell, `Select-String -Path app.db* -Pattern tanglewort -SimpleMatch` (it must print nothing). (E2.2, E2.4, E2.5, **both**)
- [ ] At about 720 x 480 the header stays one slim row, with the approval mode (Allow all or Full access), the Whole computer mark and the Cloud mark in sight; try half of the screen too. Open Models there: you should see its title and its close button, and the list should scroll. (B1.1, A4, **both**)
- [ ] Cmd plus and Cmd minus (Ctrl on Windows) change the text size, and Cmd 0 brings it back to normal. At Settings → General → Text size, 150%: a long chat in a 720 x 480 window stays readable. In the dark theme, scroll a long chat: can you see the card borders without them being loud? (E1.1, E1.2, E1.3, **both**)
- [ ] Export a chat that holds pictures, code and a web search, once as Markdown, once as a web page and once as a PDF. Use Export chat… in the chat header or its More menu. Open the .md as plain text and in a Markdown preview (VS Code's or Preview); open the web page with the network off (it shows the text and runs no script); open the PDF in a viewer. On the Mac, say whether the print dialog came from inside the app or from the browser fallback. Then open the same three files on the other computer. (C2.2, **both**)
- [ ] Have the model answer with `<img src=x onerror=alert(1)>` and `<script>alert(1)</script>`, typed out as plain text, and send the same two strings yourself. Save that chat as a web page, then open the file: the text shows, and no alert appears. (C2.1, **both**)
- [ ] Settings → General → Export all chats…: the export writes into a fresh folder on the Desktop, and that folder holds the chats. (C2.2, **both**)
- [ ] While a long answer is still being written, quit `llama-server` in Activity Monitor (Mac) or Task Manager (Windows). Whatever was written stays on screen. The notice reads "The reply was cut off: the model engine stopped." Continue is offered. Once the engine has restarted, press Continue to complete the answer. (A3.1, A3.2, **both**)
- [ ] Screen reader on (VoiceOver on the Mac, where Cmd+F5 turns it on; NVDA on Windows): switching to a chat with many messages reads none of them. When a reply completes, the reader announces "Reply finished." once. Jump between messages with the headings keys (VO+Cmd+H on the Mac, H in NVDA's browse mode). (A5, **both**)
- [ ] Preview network, after the preview proxy ships (E5.4): with a release build, make an artifact that tries a web connection and allow its scripts. Run `lsof -i -n -P | grep -i -E 'webkit|harness'`: every address it prints is 127.0.0.1. Strike it if E5 is not in this release. (E5.4, Mac)

## 2. Talk with a real microphone

Done on both computers, first with speakers and then with headphones.

- [ ] Make a copy of the 0.4.1 try sheet (`docs/dev/0.4.1/owner-tryout.md`) for this release. On both computers, fill the microphone rows M1 to M10 and the Talk grid into the copy. (try sheet, M1 to M10)
- [ ] The first Talk start on the Mac asks for microphone access: allow it, and the panel shows that it is listening. (F4.1, F4.3, Mac)
- [ ] Say only "Okay" to Talk: for a moment it says it did not catch that. (A8.1)
- [ ] With the pause set to Long, a one-second stop mid-sentence does not send; set to Short, Talk sends sooner. (A8.2)
- [ ] Set a chat to Full access, then start Talk: a red warning with its button should appear, and the screen reader should read it once (NVDA on Windows, VoiceOver on the Mac). Use the warning's Ask first button for this chat: the header then reads Ask first and the warning disappears. Repeat in Allow all. (A10, **both**)
- [ ] With an approval card open, let Talk hear "yes": the card stays unapproved. (Talk never answers a card, **both**)
- [ ] Unload the chat's model while Talk runs, then speak: Talk reports a pause, since the chat's model is no longer loaded, and offers to load it. (B5.1, **both**)
- [ ] After several Talk turns, the data folder holds no audio file. Only the text you sent is kept. (app rule: sound is not kept, **both**)

## 3. Computer use with real clicks

Requires a vision model that the app can read click positions from, such as a UI-TARS-1.5 model, and Computer switched on in the chat's Tools. Use TextEdit on the Mac and Notepad on Windows.

- [ ] Ask the model to capture the screen, click inside the window and type hello. The screenshot, pointer and keyboard cards should each ask once, and then the word must be on screen. (M7, **both**)
- [ ] During the run, the red outline and the Stop bar stay visible. The stop hotkey (Ctrl+Alt+Backspace on Windows, Control+Option+Delete on the Mac) ends everything, and no key stays held down. (M7, **both**)
- [ ] Ask it to click inside harnessUI's own window: it refuses. (M7, **both**)
- [ ] Windows only: ask it to type into an administrator Command Prompt: it refuses. (M7, Windows)
- [ ] Mac: with a run going, make the TextEdit window full screen. The outline around the screen and the Stop bar should stay visible there. (M7, Mac)
- [ ] Mac: while Screen Recording and Accessibility are not allowed, Settings → Computer use should say so. Allow harnessUI in System Settings, return to the app and press Check again. (M7, Mac)
- [ ] Settings → Computer use → Test the clicks, with each model that reads pictures: write down the hits out of five. On Windows, run it at the monitor's usual scale and once at 150%. (E9.3, E9.5, **both**)
- [ ] Mac with a Retina screen: have a model try ten clicks on the close control of a TextEdit window, and count how many land. Run it first on the installed previous release, then on this build, and write both counts in the release pull request. (E9.1, Mac)

## 4. Windows-only checks

Done on the Windows PC with the installer from the draft release. Lines marked **both** in part 1 are not repeated here.

- [ ] Run the installer. SmartScreen warns: choose More info → Run anyway. The app then opens with a full window (the sidebar and an empty chat), not a blank colour, and Settings opens. (M0)
- [ ] Quit harnessUI. In a terminal, change into the `llama\main` directory inside the installation, run `llama-server.exe -m <any .gguf>` there, and leave that window open. Then run the installer: it ought to shut that server down by itself, and no "Error opening file for writing" box should appear. (M8)
- [ ] Load a model. Watch the indicator: it should show progress while it loads, then read ready. The header names the backend and the context in use. Send, Stop, Regenerate and edit-and-resend work as on the Mac. (M1)
- [ ] In Models → Browse, search for "qwen3": every file carries a fit badge, and an 8B Q4 file on a 16 GB card shows green. (M2)
- [ ] Settings → Local models → Backend downloads: ROCm should be offered only on a recent Windows build with an RX 9000 card, and CUDA only with an NVIDIA card. Where one is offered, fetch it, agree to its licence and load a model on it. (M2)
- [ ] Without Git on the PC, the Git page of Settings names the built-in library as the one in use. A token for github.com lets a private repository clone into an approved folder, and Stop ends a big clone within a second. (M4)
- [ ] Ctrl with the mouse wheel changes the text size too. Choose 150% under Settings → General → Text size, quit, and check that the first frame opens at 150%. Note whether the Ctrl zoom is kept after a restart (it need not be). (E1.1, E1.2)
- [ ] Crash-report switches: the WebView2 processes that harnessUI.exe starts should carry `--disable-breakpad` and `--disable-crash-reporter`, which `WEBVIEW2_ARGS` in `src-tauri/src/lib.rs` sets. Check the command lines in PowerShell or Task Manager and write down which WebView2 processes carry them. The automated driver can replace these switches, so only this check proves them. (WEBVIEW2_ARGS, Windows)
- [ ] Preview network, after the preview proxy ships: with a release build, make an artifact that tries a web connection and allow its scripts. The app's WebView2 processes connect only to 127.0.0.1 (PowerShell: `Get-NetTCPConnection`), and the window and a chat still work. Strike it if E5 is not in this release. (E5.2, Windows)

## Afterwards

- [ ] Put the date, the version, each line that did not pass (with what you saw) and the time this pass took on the MacBook into the release pull request. (the intro above)
