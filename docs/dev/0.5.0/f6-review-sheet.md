# F6 review sheet: three texts for the owner to approve (0.5.0)

Read each section. Under "Your answer", write approved, or list the changes you want. Under
"Date", write the day you answered. Nothing in this file is published or merged. Until a text is
approved it stays a draft: the website pull request stays a draft (OD-40), the licence line uses
the draft wording in section 2 (OD-41), and the release pull request (claude/0.5.0 into main) stays
a draft until you approve the new Allow all wording in section 3 (OD-42).

## 1. Website: privacy policy, terms and home page

### Where it is

- Draft wording: `docs/dev/0.5.0/a9-website-wording.md` in this repository. Its block quotes are the
  text for each page.
- The 0.4.0 Voice wording: `docs/dev/0.4.0/a1-website-wording.md` in this repository (the privacy
  section "Voice" and the terms item "Cloning a voice"). The A9 draft says it goes on the same pages
  and falls under the same legal review (`docs/dev/0.5.0/a9-website-wording.md` lines 6-7 and 14-16).
- Both texts are pasted onto a local branch of the harnessUI-website repository,
  `claude/a9-voice-talk-privacy` (four commits, 0354938 to 910e9c0; local only). The 0.4.0 Voice text
  is in its oldest commit, 0354938. The pages carry a provisional "Last updated December 10, 2026",
  which the day of publishing replaces.
- Production text today, on branch `claude/eager-cerf-crdr4e` of the harnessUI-website repository:
  - "Last updated November 19, 2026": `public/privacy.html` line 44 and `public/terms.html` line 44.
  - The three "0.0.x" early test build lines that the draft replaces: `public/index.html` line 23
    (the FAQ answer "Is harnessUI ready for everyday use?"), `public/index.html` line 26 (the small
    print in the download dialog) and `public/terms.html` line 80 (the list under "Provided as is").
- Pull request: none yet. The website's draft pull request, in the website repository, gets its
  link here once it exists.
- `scripts/docs_test.py`, test `test_the_0_5_website_wording_matches_the_app` (line 1672), pins the
  draft's speech-model sentence (line 1735). A9 changes that pin together with the sentence. The
  SECURITY.md sentence the test also checks (line 1741) does not change.

### What to check

- **The microphone and Talk** (privacy page, the new paragraph "The microphone and Talk", after
  "What stays on your computer"). Check that it says:
  - the microphone is open only while you record with the microphone button or its keyboard
    shortcut, or while Talk is on (SECURITY.md, "Speaking instead of typing (0.4.0)", "The
    microphone", line 806; "Talk (0.4.1)", "The microphone", line 837);
  - the sound becomes text on this computer and is thrown away, and only the resulting message is
    kept (SECURITY.md lines 811-813 for the microphone button; lines 842-844 for Talk);
  - with a cloud chat model, that message goes to the model, as typing would (SECURITY.md lines
    813 and 852-854).
- **The speech model download** (privacy page, a new item under the heading "Only when you use
  them", which on the production branch is a set of cards at `public/privacy.html` line 161).
  Check that the final sentence:
  - says the download starts only when you choose it: the Download button in Voice → Get models
    (SECURITY.md, "Speaking instead of typing (0.4.0)", "Getting the model", lines 819-821;
    ARCHITECTURE.md line 1370, section 13.6), the *Get the speech model* button on the microphone's
    notice, or the download button in Talk's panel (README.md, "Talk: a spoken conversation",
    line 78);
  - does not say the download starts the first time you use the microphone or Talk. A microphone
    press with no speech model on the computer starts no recording; it shows a notice with a
    *Get the speech model* button (`src/store/dictate.ts`, header lines 5-6; `src/lib/words.ts`,
    `needModel` and `getModel`);
  - names Hugging Face, and the mirror too if you set one up.
- **Talk sends without a check** (terms page, a new item "Talk sends what it heard", under "You're in
  charge of what it does"). SECURITY.md, "Talk (0.4.1)", "Words are sent without a check", lines
  852-855, says Talk sends what it heard without a check, and that what is said near the computer
  while Talk listens can reach the chat's model, which is a cloud company if the chat uses one.
  Check that the final text:
  - gives the timing in SECURITY.md's own words. SECURITY.md, "Talk (0.4.1)", line 832, says Talk
    sends what you said "when you stop talking" (README.md, "Talk: a spoken conversation", line 76,
    and CHANGELOG.md, 0.4.1 "Added", line 22, say the same). The app waits for a pause of 900
    milliseconds (about 0.9 seconds) first (`src/lib/talk/vad.ts` lines 19-20), and the 0.5.0 plan
    adds a Voice setting for that pause, Short, Normal or Long (`docs/dev/0.5.0/design.md`, A8.2,
    line 442). So the text must not say "as soon as you stop speaking": it promises more speed than
    the app has;
  - does not imply that Talk has been tried with a real microphone. SECURITY.md, "Talk (0.4.1)",
    "The reply's own sound", line 859, says it has not been.
- **The three early-release lines**: `public/index.html` line 23 (the FAQ answer), `public/index.html`
  line 26 (the download dialog) and `public/terms.html` line 80 (under "Provided as is"). Check that
  each new line says these are early releases and says nothing about code signing.
- **The "not code-signed yet" sentences** are not part of this change: `public/index.html` line 23
  (in the same FAQ answer), `public/index.html` line 26 (the download dialog) and
  `public/terms.html` line 81 (under "Provided as is"). They stay true only while the installers are
  unsigned, so changing them is for you to decide.
- **The Voice text** (privacy page, the section "Voice", `public/privacy.html` lines 147-152 on the
  branch; terms page, the item "Cloning a voice", `public/terms.html` line 97 on the branch). This is
  the 0.4.0 wording, and the A9 draft says the same legal review covers it (see "Where it is"). Check
  each claim against the app:
  - the text, recordings, voices and clips never leave the computer, and the app contacts Hugging
    Face only to search for, open or download a voice model (SECURITY.md, "Voice (0.3.0)", lines
    744-749);
  - the Voice folder is `harnessUI/voice` in your home folder by default (SECURITY.md lines 790-791);
  - recordings are not kept, except a reference of 5 to 15 seconds and the SHA-256 and length of
    each recording. The privacy text's "fingerprint" is that SHA-256 (SECURITY.md lines 774-776);
  - deleting a voice removes its reference file (ARCHITECTURE.md line 582). Deleting a clip removes
    its sound file, but ARCHITECTURE.md line 1146 says a clip made in an earlier Voice folder keeps
    its file there until the app starts with that folder again. The sentence needs that exception
    or a change;
  - every clip says in its own file that it was made by AI, and never holds the text (SECURITY.md
    lines 757-760);
  - the statement the clause quotes is word for word the one *Make a voice* shows, and the app keeps
    its version, its words and the time with the voice (SECURITY.md lines 751-756; ARCHITECTURE.md
    line 582). The two sentences that begin "Do not use" and "You are responsible" are terms, not
    facts about the app, so they are for the legal review.
- **AI labels on voice clips** (the 0.4.0 Voice text, `docs/dev/0.4.0/a1-website-wording.md` line 18:
  each clip is a WAV file that says inside itself that it was made by AI). Check that this matches
  EU AI Act Article 50(2) and California SB 942 as you understand them. This is not legal advice, and
  Claude cannot give it: a lawyer may be wanted before you approve (OD-40).
- **"Last updated"** stays November 19, 2026 until the text is published. Then it is the day of
  publishing, in both files (`public/privacy.html` and `public/terms.html`, line 44).
- **Publish now or with 0.5.0** (the second half of OD-40). Recommended: now. The live policy does
  not yet mention the microphone, Talk or Voice.

**Your answer (approved / changes):**

**Publish now or with 0.5.0 (OD-40):**

**Date:**

## 2. Speech model licence

### Where it is

- The line "Speech model: Qwen3-ASR 0.6B, Apache License 2.0" does not exist in the repository yet.
  The release plan and the design (`docs/dev/0.5.0/plan.md`, `docs/dev/0.5.0/design.md`) do not say
  where it goes.
- The licence facts: `catalog/models.json` lines 3116-3127, the speech model's `licence` block
  (`apache-2.0`, "Apache License 2.0", plain words "Free for any use, including commercial."). Its
  `url`, at line 3119, is the upstream model card at a pinned revision:
  https://huggingface.co/Qwen/Qwen3-ASR-0.6B/blob/5eb144179a02acc5e5ba31e748d22b0cf3e303b0/README.md
- The owner's note on the licence: `docs/dev/0.4.0/owner-notes.md` lines 16-18.
- The Apache 2.0 text: `THIRD-PARTY-NOTICES.md` from line 459 (in the LLVM entry, which starts at
  line 452). Apache 2.0 also appears in the Vulkan entry (line 818) and the OpenSSL entry (line 2420).
- The app already shows the licence on the speech model's card in Voice:
  `src/components/voice/DictateCard.tsx` line 99, a licence badge built from the catalog's licence
  block.
- `README.md` line 71 (the speech model bullet under "Speaking instead of typing") says the model is
  "free for any use, including commercial".
- Pull request: none. A change in this repository is part of the release pull request (claude/0.5.0
  into main), which stays a draft until OD-42 is answered. A line on the website is part of the
  website's draft pull request instead.

### What to check

- **Where the line goes.** Choose one: next to the speech model sentence in `README.md` (line 71), on
  the website, in `THIRD-PARTY-NOTICES.md`, or nowhere new, since the card in Voice already shows the
  licence. The notices file lists bundled software. The model is downloaded, not bundled, so the
  file does not list it today; a line there would be new. That file is generated by
  `scripts/notices.py` ("do not edit it by hand", `THIRD-PARTY-NOTICES.md` line 4), so a line added
  by hand fails `python3 scripts/notices.py --check`; that choice means changing the script too.
- **The wording.** "Speech model: Qwen3-ASR 0.6B, Apache License 2.0", linked to the upstream model
  card at its pinned revision (the link above, from `catalog/models.json` line 3119). The line names
  the licence and makes no other claim.
- **The licence itself.** Check that the upstream card at that revision says Apache 2.0. This sheet
  was written without a network check.
- **The "free" sentence.** `README.md` line 71 (under "Speaking instead of typing") says "free for
  any use, including commercial". Decide whether that sentence stays. This sheet does not change
  `README.md`.
- **The check.** Run `python3 scripts/notices.py --check`; it must pass. It checks that
  `THIRD-PARTY-NOTICES.md` matches its sources. It does not judge the wording.

**Your answer (approved / changes):**

**Where the line goes (README, website, notices file, or nowhere new):**

**Date:**

## 3. SECURITY.md: Allow all

### Where it is

- Today: `SECURITY.md` lines 105-109, the "Allow all" bullet under "## Allow all and Full access"
  (line 99).
- The planned wording: `docs/dev/0.5.0/design.md` lines 250-253 (the A2.1 sentence, under "### A2.
  Allow all after the model has read outside content"). Task A2.1 (`docs/dev/0.5.0/plan.md` lines
  181-185) rewrites the rest of the bullet and makes `ARCHITECTURE.md` line 1248 match it on the key
  sentence (design.md lines 236-238).
- The limits in the detail documents:
  - `ARCHITECTURE.md` lines 1234-1244, section 13.3 ("Policy engine"): the full list of what asks.
  - `ARCHITECTURE.md` line 1248, "Limits to state plainly" in section 13.3: Allow all cannot see what
    a script file or a program does once it runs.
  - `CHANGELOG.md` line 513, 0.0.4 "Known limits": Allow all and the benchmark's rule "do not see what
    a script file or a program does once it runs, including a script the model wrote a minute earlier".
  - `CHANGELOG.md` lines 434-435, 0.0.6 "Known limits": the command-line reading of the coding-assistant
    rule, and the list shown before Allow all, which does not name coding assistants.
- Pull request: none yet. The release pull request (claude/0.5.0 into main) stays a draft until you
  approve this wording (OD-42). Its link goes here once it is opened.

### What to check

- **What still asks.** The bullet names: deleting, throwing work away, system commands, sensitive
  places, paying and publishing, sending data out after the model has read outside content in the
  same turn, and starting Claude Code, Codex or a similar coding assistant. Check the list against
  the policy code. A2.1 changes only the words, so they must match the code.
- **The outside-content clause.** "Sending data out after the model has read outside content in the
  same turn" is the clause A2 narrows. As written it is broader than the app: a script the model
  wrote, `npm install`, `make` or `cargo test` can still send data out with no card
  (`docs/dev/0.5.0/design.md` lines 222-224, under "### A2"). `ARCHITECTURE.md` line 1244 (section
  13.3) lists what still asks after outside content, among other things: commands that name a
  network program, an address or a Windows share, or that can hide what they run. The same line also
  names browser navigation to another site, browser typing and submissions, external tool calls,
  `git_pull`, `git_clone` and small web servers. Check that the final text says the narrower thing,
  as the A2.1 sentence (design.md lines 250-253) does.
- **Missing from the bullet.** `ARCHITECTURE.md` line 1241 (section 13.3) also names protected
  applications, tools marked destructive or always-ask, and commands that hide what they run. Check
  that the final text names them, or says where the full list is.
- **What does not ask.** Check that the text says overwriting a file with other content, moving and
  renaming do not ask, and that in Allow all a terminal command is not shown before it runs
  (`ARCHITECTURE.md` line 1248, "Limits to state plainly").
- **The guard wording.** The text keeps the words "a guard built on the command parser, not a
  sandbox" (SECURITY.md, "Allow all and Full access", line 109).
- **Scripts.** A reader would not take a script the model wrote as checked. `ARCHITECTURE.md` line
  1248 ("Limits to state plainly") and `CHANGELOG.md` line 513 (0.0.4 "Known limits") say Allow all
  cannot see what a script file or a program does once it runs. Check that the final text says so in
  plain words.
- **The list in the app.** The list shown before you switch on Allow all does not yet name coding
  assistants (`CHANGELOG.md`, 0.0.6 "Known limits", line 435). Check that the text does not say that
  list is complete.

**Your answer (approved / changes):**

**Date:**
