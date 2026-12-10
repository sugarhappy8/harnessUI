# Owner pass for 0.5.0

How to answer: write PASS, FAIL, or SKIP:<reason> in the Windows and Mac columns.

- `PASS`: it did what the row says.
- `FAIL`: it did not, or something else went wrong. Write one sentence in the Note column about what happened. Do not fix it yourself.
- `SKIP:<reason>`: you did not try it, for example `SKIP:no NVIDIA card`.
- A row that is about one computer only: write `n/a` in the other computer's column.
- Date: the day you tried the row.
- Write every answer inside the table. The script only reads the table, so an answer written anywhere else is not kept safe if the script is run again. An item that has no row gets a new row at the end of the table (copy the last row). Use the id given below, or one of your own.
- Words only. Never put a recording, a key or a password in this file.

The order of the pass. A name such as `006-windows-` stands for every row whose id starts with it. When a group is finished, tell local Claude Code "triage F2".

- Group 1, the first week: every item gets an answer.
  - Voice, on both computers (no row: add `g1-voice`). Get a suggested voice model, read a short text aloud, make a voice from a recording of about 10 seconds (only a model that clones voices can do this) and save a clip.
  - The update from 0.4.0 to 0.4.1, made inside the app, on both computers (no row: add `g1-update`). It includes Settings > General > Model catalog > Refresh catalog. On the Mac the app must be in the Applications folder.
  - Studio on the Windows PC with the RX 9070 XT: make a picture and a 2-second video. Its rows are the `010-local-real-` rows; answer them in the Windows column.
  - Computer use, the clicks and the typing. Its rows are the `007-computer-` rows. On the Mac, the same steps with TextEdit go in the Mac column.
  - The NVIDIA graphics card (CUDA) and AMD graphics card (ROCm) downloads (no rows: add `g1-cuda` and `g1-rocm`). This PC has no NVIDIA card, so write `SKIP:no NVIDIA card` for CUDA.
  - Dropping a picture into the app on Windows (no row: add `g1-drop`). It is the item "The Windows picture drop is untried on real machines" under "Before release" in `docs/dev/0.1.0/follow-ups.md`.
- Group 2, the 0.0.6 checklist: the `006-windows-` rows on the Windows PC, then the `006-mac-` rows on the Mac. The `006-either-` rows can be tried on either computer, or on both.
- Group 3, the 0.0.7 checklist, then the 0.1.0 checklist: the `007-` rows, then the `010-` rows. The cloud rows (`007-cloud-` and `010-cloud-`) need your own API keys. With none, write `SKIP:no API key`. Never paste a key into this file.

By the end of the pass no row is empty: a row you did not try says `SKIP:<reason>`.

One row for every numbered item and checkbox of the owner checklists for 0.0.6, 0.0.7 and 0.1.0. `scripts/owner_pass.py` wrote this table, and it refuses to write over a table that has an answer in its Windows, Mac, Date or Note cell.

| Id | Item | Windows | Mac | Date | Note |
|---|---|---|---|---|---|
| 006-windows-1 | Use the graphics card: try All of it, As much as fits, Don't use it, each with | | | | |
| 006-windows-2 | More options → Which graphics card → the card is named "AMD Radeon RX 9070 XT · 16 GB", | | | | |
| 006-windows-3 | A model of about 8 billion parameters (Q4) on Automatic → the panel says "Automatic: | | | | |
| 006-windows-4 | Save memory on, Apply and restart → it loads; if the card refuses it, the header says | | | | |
| 006-windows-5 | Keep the model in memory on → it loads, and nothing else on the PC misbehaves. | | | | |
| 006-windows-6 | A model bigger than the card with All of it → the loading line says it is trying again | | | | |
| 006-windows-7 | Don't use it with a memory size far too large → one plain out-of-memory message, no | | | | |
| 006-windows-8 | While a reply is being written, press Reload → "A reply is being written. Stop it and | | | | |
| 006-windows-9 | Settings → Diagnostics → Run backend check with a model loaded, and pick another model | | | | |
| 006-windows-10 | With a thinking model, How long it may think: Short → it starts answering sooner | | | | |
| 006-windows-11 | At your usual window size, in a chat with messages → the header shows part of the model | | | | |
| 006-windows-12 | Optional: choose the graphics card, then disable it in Device Manager and load → "…the | | | | |
| 006-windows-13 | Attach a long table of numbers or code → the reply comes, with a note that only the first | | | | |
| 006-windows-14 | Chat until the line "Above this line, the model sees a summary…" appears; close and reopen | | | | |
| 006-windows-15 | With the memory size at 32,768, chat until it summarises, then set 8,192 and Apply and | | | | |
| 006-windows-16 | After a "too long" error (also with pinned instructions that do not fit) → the | | | | |
| 006-windows-17 | With a model that reads pictures, attach a WebP picture → the model describes it; Task | | | | |
| 006-windows-18 | No model loaded → under the model name: "Graphics card N% · x of 16 GB · Processor N% · | | | | |
| 006-windows-19 | While a reply is written, compare with Task Manager → graphics card within about 10 points | | | | |
| 006-windows-20 | A chat open and nothing else running → harnessUI under 2% of the processor in Task Manager... | | | | |
| 006-windows-21 | Make the window narrow → the usage line shortens to icons with numbers; nothing overlaps. | | | | |
| 006-windows-22 | Open Settings for this model → "Where the model goes" appears at once; open Fine | | | | |
| 006-windows-23 | Load that model with the same settings → note the picture's "Working space" on the | | | | |
| 006-windows-24 | Layers on the graphics card = 20 of N, Load → the menu says "20 of N layers on the | | | | |
| 006-windows-25 | All of it, Load, then set Layers on the graphics card to its maximum and Save → the | | | | |
| 006-windows-26 | Only if the PC has 32 GB of memory or more: a model built from expert parts and bigger | | | | |
| 006-windows-27 | Conversation memory on the graphics card = No → dedicated memory drops by about the | | | | |
| 006-windows-28 | Processor threads = 4 with Don't use it → lower processor use than with Automatic. | | | | |
| 006-windows-29 | Fast attention On, then Off → both load (if On fails, the note says it was turned off | | | | |
| 006-windows-30 | Leave free on the graphics card = 4 GB with As much as fits → fewer layers than with | | | | |
| 006-windows-31 | Too many layers for the card → a warning; Load anyway → it loads, or says "The N layers | | | | |
| 006-windows-32 | After a load with As much as fits → the menu's "About N of M layers" is within a layer | | | | |
| 006-windows-33 | With the AMD graphics card (ROCm) download → the picture says "Rough estimate from the | | | | |
| 006-windows-34 | Models → Compare a model set to As much as fits, at a size that spills over → "Needs | | | | |
| 006-windows-35 | If llama-server ever crashes → note whether a Windows Error Reporting window appears. | | | | |
| 006-windows-36 | Switch it on, Show key, Copy → the setup card opens on the Windows tab; Copy works. | | | | |
| 006-windows-37 | Choose a port another program uses → "Port N is used by another program. Choose another | | | | |
| 006-windows-38 | Claude Code, For this window only (PowerShell), then For every window → Claude Code | | | | |
| 006-windows-39 | Codex, Only when you ask for it (`codex --profile harnessui`), then Every time with the | | | | |
| 006-windows-40 | The Claude app's setting (marked "Not tried yet") with the `http://` address → note | | | | |
| 006-windows-41 | Make a new key → apps set up with the old key stop working until you copy the setup | | | | |
| 006-windows-42 | A model that remembers less than 32,768 tokens → the page says so and offers the size. | | | | |
| 006-windows-43 | Turn on Coding apps (experimental) → the panel shows where it found each program (the | | | | |
| 006-windows-44 | Ask the model to hand a small task to Claude Code → a card with Allow once / Deny | | | | |
| 006-windows-45 | The same with Codex → the card also says Codex's sandbox has not been tried on Windows. | | | | |
| 006-windows-46 | In Full access → it runs without a card. | | | | |
| 006-windows-47 | Claude Code set up for harnessUI (step 38) with sharing off → refused in plain words | | | | |
| 006-windows-48 | In Allow all, ask the model to run `claude -p hi` in the terminal → it asks (Allow once | | | | |
| 006-windows-49 | Wi-Fi off, Download rea → "Can't reach …". Wi-Fi on again. | | | | |
| 006-windows-50 | Download rea (about 80 MB) → progress, then "Installed" with versions and sizes; Kuna is | | | | |
| 006-windows-51 | With rea only, in a chat whose folder holds the test files, ask "Which functions from othe... | | | | |
| 006-windows-52 | Download Ghidra and Java (about 775 MB); Cancel partway, then Resume → it continues | | | | |
| 006-windows-53 | Copy `C:\Windows\System32\notepad.exe` into the approved folder; ask "Open notepad.exe and | | | | |
| 006-windows-54 | Drop `notepad.exe` from that folder on the message box → its path appears in quotes; drop | | | | |
| 006-windows-55 | Ask about a file outside the chat's folders → refused, no card. | | | | |
| 006-windows-56 | Wait more than 15 minutes, ask about another function → no card; it says rea is opening | | | | |
| 006-windows-57 | Press Stop while rea opens a file → within about 10 seconds Task Manager shows no | | | | |
| 006-windows-58 | Wi-Fi off, restart harnessUI, repeat step 53 → it works. | | | | |
| 006-windows-59 | If Windows or your antivirus blocks part of rea or Ghidra → note the message, then | | | | |
| 006-windows-60 | Open a file in one chat, then another file in a second chat; ask the first chat about its | | | | |
| 006-windows-61 | After any rea failure, Show details → no path of harnessUI's own folders in it. | | | | |
| 006-windows-62 | Full access: a file on the Desktop → opens without a card (note whether a OneDrive Desktop | | | | |
| 006-windows-63 | With the lead: while Ghidra works, Resource Monitor → Network → Listening Ports shows | | | | |
| 006-windows-64 | Before setup the Tools panel offers "Set up reverse engineering"; with only rea | | | | |
| 006-windows-65 | Download a model in Models → Browse and, without loading it, open the header's model | | | | |
| 006-windows-66 | The file from your screenshot → listed once if it is one file, or twice with the end of | | | | |
| 006-windows-67 | Open a GGUF file… from a mapped network drive, then pick it from the menu in another | | | | |
| 006-mac-1 | The setting reads Use Apple graphics; its help lines and notes say "Apple graphics", | | | | |
| 006-mac-2 | A model of about 8 billion parameters (Q4) on Automatic → about 7,000 tokens; with Save | | | | |
| 006-mac-3 | Save memory on → it loads (or the header says it was turned off for this load). | | | | |
| 006-mac-4 | Keep the model in memory on → it loads (the help says it is not recommended with 16 GB). | | | | |
| 006-mac-5 | Steps 10, 13 to 17 of the PC list (thinking time, long chats, a WebP picture). | | | | |
| 006-mac-6 | Under the model name → "Apple graphics N% · Processor N% · Memory x of 16 GB"; no password | | | | |
| 006-mac-7 | Settings for this model → one memory bar with "Apple graphics can use up to … GB"; Fine | | | | |
| 006-mac-8 | Layers on Apple graphics = half → it loads, the menu says so, replies are slower. | | | | |
| 006-mac-9 | Settings → Other apps → the card opens on the Mac tab; Show key (the keychain may ask | | | | |
| 006-mac-10 | Claude Code (For this window only in Terminal, and For every window), Codex (both | | | | |
| 006-mac-11 | Coding apps with Claude Code and Codex installed the usual way (npm or Homebrew) → both | | | | |
| 006-mac-12 | In Allow all, ask the model to run `/usr/local/bin/(x\|claude) -p hi` in the terminal (zsh) | | | | |
| 006-mac-13 | If Apple's command line tools are "Not installed": the rea row says "Can't be used until | | | | |
| 006-mac-14 | Install beside Apple's command line tools, follow Apple's window → the tab says | | | | |
| 006-mac-15 | The Ghidra row is greyed with "Not available on Mac in this version." | | | | |
| 006-mac-16 | Ask the model to open `hello-macos-arm64` and show `main` → a card, Allow once, code; | | | | |
| 006-mac-17 | Ask it to open `hello-macos-universal` (built for both chips) → the reply says Kuna can't | | | | |
| 006-mac-18 | Wait more than 15 minutes, ask about another function → no card, code comes back. | | | | |
| 006-mac-19 | Press Stop during an open → within about 10 seconds Activity Monitor shows no `kuna` or | | | | |
| 006-mac-20 | Drop `hello-macos-arm64` and an `.app` from an approved folder on the message box → their | | | | |
| 006-mac-21 | After a rea failure, Show details → no path of harnessUI's own folders (no | | | | |
| 006-mac-22 | With the lead: record harnessUI's connections and name lookups during step 16 → nothing | | | | |
| 006-mac-23 | Remove everything → the space is freed. | | | | |
| 006-mac-24 | Download a model without loading it → it is in the header's model menu; with many models | | | | |
| 006-either-1 | Publisher quotes (before release). Read the lead's table: for each catalog model, the | | | | |
| 006-either-2 | Models → Compare: a suggested model next to an installed one → for the same file and | | | | |
| 006-either-3 | With the internet, add a catalog model that is not downloaded → its column fills within a | | | | |
| 006-either-4 | Download a model from Browse, and one from Suggested models or first run, without | | | | |
| 006-either-5 | Add a Browse result → a file is picked for you; Change picks another; Show model card | | | | |
| 006-either-6 | The folder chip in the chat header → shows the chat's folder ("No folder · Choose" when | | | | |
| 006-either-7 | With the home folder approved and `~/.local/bin` a link to a folder outside it → turning o... | | | | |
| 006-either-8 | The system keychain (Windows: Credential Manager; Mac: Keychain Access) holds harnessUI's | | | | |
| 006-either-9 | On a computer with 16 GB of memory or less, the Ghidra row says "With a large model loaded... | | | | |
| 007-start-1 | Computer use: load Qwen 3.8 27B with its image file (or any model that can see), switch | | | | |
| 007-start-2 | The model knows its tools: in a new chat ask "what tools do you have?" — it names them, | | | | |
| 007-start-3 | Memory estimates: Models → Browse, `gemma-4-12B-coder…heretic` at 65,536 tokens: no | | | | |
| 007-start-4 | Broken image file: load Ministral 3 14B Reasoning Uncensored with its image file: it | | | | |
| 007-start-5 | Cloud keys (if you have one): Settings → Endpoints → Anthropic, paste the key, chat | | | | |
| 007-memory-1 | Browse at 65,536 tokens: Q8_0 says it fits (or offers a little less memory if less than | | | | |
| 007-memory-2 | Settings for this model: Automatic reaches 32,768 tokens (green); 65,536 is yellow for | | | | |
| 007-memory-3 | Load Q6_K at 65,536 tokens and look at the log: the conversation memory on the graphics | | | | |
| 007-memory-4 | Settings for this model: the computer's bar shows "Saved copies of long chats (up to | | | | |
| 007-memory-5 | During a long chat (15 or more turns or tool calls), llama-server's memory in Task | | | | |
| 007-memory-6 | After that long chat, Reload: the model comes back with the same memory size (the | | | | |
| 007-memory-7 | If you can get the computer to about 3.2 GB free (open other programs), Settings for | | | | |
| 007-memory-8 | With Fast attention off, the estimate rises to about 3 GB of conversation memory at | | | | |
| 007-computer-1 | Load a model that can see (for example Qwen 3.8 27B with its image file), switch on | | | | |
| 007-computer-2 | With harnessUI focused and Notepad behind it, ask the model to type without clicking | | | | |
| 007-computer-3 | Press the stop hotkey (Ctrl+Alt+Backspace) or the Stop button while harnessUI is | | | | |
| 007-computer-4 | Bring harnessUI back by hand during a turn: it stays up until the next input it is in | | | | |
| 007-computer-5 | After Stop, Notepad's menu bar is not left highlighted (only Stop focuses harnessUI, and | | | | |
| 007-computer-6 | Typing into Start's search box always asks, and answering that card moves the focus to | | | | |
| 007-computer-7 | Choose Allow for this chat for clicks in Notepad. That click itself steps aside as | | | | |
| 007-computer-8 | Open the Allow all or Full access confirmation (header menu or Settings → Permissions) | | | | |
| 007-computer-9 | After a card, click Notepad: harnessUI goes behind it (it is not left always on top), | | | | |
| 007-computer-10 | While the agent has minimised harnessUI, close the app the model used (so Windows hands | | | | |
| 007-computer-11 | Press Stop several times during the minimise animation: harnessUI always comes back, | | | | |
| 007-computer-12 | Answer a card and touch nothing until the next card or the end of the turn, and once | | | | |
| 007-computer-13 | With the red border on screen, cards still take clicks after the short delay. | | | | |
| 007-computer-14 | Let a task run into the step limit while harnessUI is minimised by the agent: when it | | | | |
| 007-image-1 | Ministral 3 14B Reasoning Uncensored (mradermacher), with its broken image file: | | | | |
| 007-image-2 | Qwen 3.8 27B Uncensored (HauhauCS), downloaded without its image file: | | | | |
| 007-image-3 | A model with no image file: put an `mmproj…gguf` next to it by hand and load it: it | | | | |
| 007-image-4 | Offline (network cable out or Wi-Fi off): Models → Installed opens at once and says | | | | |
| 007-image-5 | If a vision model runs out of memory while its image file loads (a large one with How | | | | |
| 007-image-6 | A vision model whose image file is of another kind (for example openbmb's MiniCPM-V | | | | |
| 007-cloud-1 | Anthropic (Claude): Settings → Endpoints → Anthropic, paste the key. Test lists the | | | | |
| 007-cloud-2 | Claude Opus 5.5: the header's switch says On/Low; with Low a short question is | | | | |
| 007-cloud-3 | OpenAI: only chat models are listed (no -pro, Codex or deep research models). A tool | | | | |
| 007-cloud-4 | OpenRouter: models listed with names and sizes; a tool turn on a Claude model through | | | | |
| 007-cloud-5 | abliteration.ai: Test, then a chat that uses tools. | | | | |
| 007-cloud-6 | All: an `http://` internet address with a key is refused; Ollama at your network's IP | | | | |
| 007-downloads-1 | Download a vision model (model + image file). Pause it while the image file downloads: | | | | |
| 007-downloads-2 | Press Download twice quickly on Browse: only one download starts. Start the same model | | | | |
| 007-downloads-3 | Cancel a download after its first file finished: the row says "cancelling…" for a moment, | | | | |
| 007-downloads-4 | Copy a model file you have into the models folder at the place its download would use | | | | |
| 007-downloads-5 | Delete a model's folder in Explorer, then remove it from Installed: the row goes away. | | | | |
| 007-downloads-6 | Delete a vision model you downloaded: the question counts the model and its image file | | | | |
| 007-downloads-7 | With a reply waiting for your approval, reload the window (Ctrl+R): the card comes back | | | | |
| 007-website-1 | In a new chat open the Tools panel and check browser_capture_site is on. If you had | | | | |
| 007-website-2 | Ask: "Capture https://gsap.com into my projects folder, then rebuild its hero with my own | | | | |
| 007-website-3 | Open the saved `index.html` from disk: it looks like the site and runs no scripts; | | | | |
| 007-website-4 | Ask "make a site that looks like stripe.com": the capture tool is offered. | | | | |
| 007-website-5 | On Windows: a long folder path, and opening the copy in Edge. | | | | |
| 007-tools-1 | Ask "run `cd client && npm install`" (any folder): the failed result ends with one line | | | | |
| 007-tools-2 | Context tab: the system message has a `<tool_list>` of every tool that is on and a | | | | |
| 007-tools-3 | With Computer use on, ask "open Notepad and type hello" (or "open Google Chrome", "open | | | | |
| 007-tools-4 | Settings → General → Same call in a row: set 3, then ask a model to read the same file | | | | |
| 007-tools-5 | With Subagents on, ask for a helper: the helper's first request is quick to start (the | | | | |
| 010-before-1 | The benchmark is applied. The Results table below is filled in (rows 1–8), and | | | | |
| 010-before-2 | The real runs are done. The Local real runs on the MacBook Air and the Windows | | | | |
| 010-before-3 | Legal review of the AI labels. Whether harnessUI counts as a "provider", and the | | | | |
| 010-before-4 | The website goes with it. The website's privacy and terms pull request (the | | | | |
| 010-before-5 | The CHANGELOG's 0.1.0 heading carries the release day. | | | | |
| 010-before-6 | The updater key is in the repository's secrets, as for every release since 0.0.8. | | | | |
| 010-local-1 | Mac (the MacBook Air M5; write down its memory size). Metal from the universal build: | | | | |
| 010-local-2 | The fast Wan 2.2 version. The provisional entry (Task L7) is FastVideo's | | | | |
| 010-local-3 | Windows. Vulkan speed on the owner's graphics card for every starter (as in item 1; | | | | |
| 010-local-4 | Memory and speed. For each starter entry's `memory[]` and `speed[]`: the peak memory of | | | | |
| 010-local-5 | Playback. Open a WebM (VP8) clip from item 1 in harnessUI's viewer on the Mac (WKWebView) | | | | |
| 010-local-6 | Sharing. Run FLUX.2 klein 4B while harnessUI has a 4B chat model loaded, then a 9B one | | | | |
| 010-local-7 | One shared encoder. Does one Qwen3-4B GGUF serve both FLUX.2 klein and Z-Image? Run | | | | |
| 010-local-8 | Fixtures. Record these as raw bytes (the redirections above keep `\r` and `ESC[K`, with | | | | |
| 010-local-real-1 | Get local models shows the right hardware line (the graphics card or the Mac, its memory | | | | |
| 010-local-real-2 | Download FLUX.2 klein 4B. On Windows the Studio engine downloads with it, and | | | | |
| 010-local-real-3 | A picture with a chat model loaded. When it does not fit beside the chat model, the chat | | | | |
| 010-local-real-4 | Stop a 2 s video halfway. The card says nothing was charged, and the computer goes quiet | | | | |
| 010-local-real-5 | Hugging Face search. One search that finds a recognised quantization (its parts, the | | | | |
| 010-local-real-6 | Quit while a video is being made, once by closing the window and, on the Mac, once with | | | | |
| 010-local-real-7 | Windows without the Visual C++ redistributable (a PC or a fresh virtual machine where it | | | | |
| 010-local-real-8 | The AI label. `sd-cli -M metadata --image <result>` on a picture Studio made shows the AI | | | | |
| 010-cloud-1 | OpenAI: a low-quality GPT Image 2.6 Flare picture. | | | | |
| 010-cloud-2 | OpenRouter: a picture, and a 4 s 480p Grok Imagine Video 1.5 Lite video (about $0.08 | | | | |
| 010-cloud-3 | One safety refusal on each company: the card explains it in plain words, with the | | | | |
| 010-cloud-4 | The costs: compare each cost Studio shows with the company's activity page. | | | | |
| 010-cloud-5 | Playback: play an OpenRouter video in the viewer on Windows and on the Mac (it plays from | | | | |
| 010-cloud-6 | How long OpenRouter keeps a finished video: open its content address again later (an | | | | |
