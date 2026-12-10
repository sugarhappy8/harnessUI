# F6 review sheet: three texts for the owner to approve (0.5.0)

Read each section. Under "Your answer", write approved, or list the changes you want. Under
"Date", write the day you answered. Nothing in this file is published or merged. Until a text is
approved it stays a draft: the website pull request stays a draft (OD-40), the licence line uses
the draft wording in section 2 (OD-41), and the SECURITY.md pull request stays a draft (OD-42).

## 1. Website: privacy policy, terms and home page

### Where it is

- Production text today, in the harnessUI-website repository on branch `claude/eager-cerf-crdr4e`:
  - `public/privacy.html` line 44 and `public/terms.html` line 44 say "Last updated November 19,
    2026".
  - `public/index.html` lines 23 and 26, and `public/terms.html` line 80, carry the three "0.0.x"
    early test build lines.
- Draft wording: `docs/dev/0.5.0/a9-website-wording.md`.
- Pull request: none yet. Its link goes here once the website's draft pull request exists.

### What to check

- **The microphone and Talk** (privacy page, a new paragraph under "What stays on your computer").
  The draft says the microphone is open only while you record with the microphone button or its
  keyboard shortcut, or while Talk is on. SECURITY.md line 806 names the same two ways: pressing
  the button or holding the keys. Check that the paragraph also says the sound becomes text on
  this computer and is thrown away, that only the resulting message is kept, and that with a cloud
  chat model that message goes to the model, as typing would.
- **The speech model download** (the "when the app goes online" list on the privacy page). The
  draft says the model is "downloaded once from Hugging Face the first time you use the microphone
  or Talk". The app does not work that way. The download starts only when you choose it
  (ARCHITECTURE.md line 1370: the user clicks Download on the speech model in Voice → Get models).
  A microphone press with no model on the computer only says where to get one
  (`src/store/dictate.ts`, header comment). SECURITY.md lines 819-821 describe the same one-time
  download in Voice → Get models. Check that the sentence says the download starts when you choose
  it, and names Hugging Face. This sentence needs correcting before you approve it.
- **Talk sends without a check** (terms page, a new item under "You're in charge of what it does").
  SECURITY.md lines 852-855 say Talk sends what it heard without a check, and that what is said
  near the computer can reach the chat's model, which is a cloud company if the chat uses one. The
  draft also says Talk sends "as soon as you stop speaking". No document or source file in the
  repository says that, so check the timing against the app before you approve it. SECURITY.md
  line 859 says Talk has not yet been tried with a real microphone. The page must not imply that
  it has.
- **The three early-release lines** (`index.html` line 23, the FAQ answer; `index.html` line 26, the
  download dialog; `terms.html` line 80, "Provided as is"). Check that each new line says early
  releases and says nothing about code signing. The "not code-signed yet" sentences
  (`index.html` line 26 and `terms.html` line 81) are not part of this change. They stay true only
  while the installers are unsigned, so changing them is for you to decide.
- **AI labels on voice clips** (the 0.4.0 Voice text, `docs/dev/0.4.0/a1-website-wording.md` line
  18: each clip is a WAV file that says inside itself that it was made by AI). Check that this
  matches EU AI Act Article 50(2) and California SB 942 as you understand them. This is not legal
  advice, and Claude cannot give it: a lawyer may be wanted before you approve (OD-40).
- **"Last updated"** stays November 19, 2026 until the text is published. Then it is the day of
  publishing, in both files.

**Your answer (approved / changes):**

**Date:**

## 2. Speech model licence

### Where it is

- The line "Speech model: Qwen3-ASR 0.6B, Apache License 2.0" does not exist in the repository yet.
- The licence facts: `catalog/models.json` lines 3116-3119 (licence `apache-2.0`, with the upstream
  model card at a pinned revision as its link) and `docs/dev/0.4.0/owner-notes.md` lines 16-17 (the
  owner's note on the licence).
- The Apache 2.0 text: `THIRD-PARTY-NOTICES.md` from line 459 (the LLVM entry). Apache 2.0 also
  appears in the Vulkan entry (line 818) and the OpenSSL entry (line 2420).
- `README.md` line 71 says the model is "free for any use, including commercial".
- Pull request: none yet.

### What to check

- The line reads "Speech model: Qwen3-ASR 0.6B, Apache License 2.0" and links to the upstream model
  card at its pinned revision. The link to use is the one in `catalog/models.json` line 3119.
- The line names the licence and makes no other claim. `README.md` line 71 says "free for any use,
  including commercial". Decide whether that sentence stays. This sheet does not change README.md.
- Run `python3 scripts/notices.py --check`; it must pass. It checks that `THIRD-PARTY-NOTICES.md`
  matches its sources. It does not judge the wording. The model is downloaded, not bundled, so the
  notices file does not list it; the upstream link is what gives the model's own licence.

**Your answer (approved / changes):**

**Date:**

## 3. SECURITY.md: Allow all

### Where it is

- Today: `SECURITY.md` lines 105-109, the Allow all bullet in "Allow all and Full access" (line 99).
- The detail documents that describe the limits: `ARCHITECTURE.md` line 1248 ("Limits to state
  plainly", section 13.3) and `CHANGELOG.md` lines 433-434 (the 0.0.6 known limits).
- Pull request: none yet. A2 rewrites this text; its link goes here once it exists.

### What to check

- The text names what still asks: deleting, throwing work away, system commands, sensitive places,
  paying and publishing, sending data out after the model has read outside content in the same
  turn, and starting Claude Code, Codex or a similar coding assistant. Check the list against the
  policy code. A2.1 has to make the two agree.
- The text says what does not ask. Overwriting a file with other content, moving and renaming do
  not ask, and in Allow all a terminal command is not shown before it runs (ARCHITECTURE.md line
  1248). The current bullet says neither.
- The text keeps the words "a guard built on the command parser, not a sandbox".
- A reader would not take a script the model wrote as checked. ARCHITECTURE.md line 1248 says Allow
  all cannot see what a script file or a program does once it runs.
- The list shown in the app before you switch on Allow all does not yet name coding assistants
  (`CHANGELOG.md` line 434). The text must not say that list is complete.

**Your answer (approved / changes):**

**Date:**
