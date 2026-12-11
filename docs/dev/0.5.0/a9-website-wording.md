# A9: wording for the website (harnessUI-website repo), 0.5.0

The website is a separate repository, so it changes in its own draft pull request. This file holds
the text its privacy policy, terms and home page still need for what 0.4.0 and 0.4.1 added (undo,
speaking instead of typing, Talk, and the speech model they need), and plain replacements for the
three lines that call the app a "0.0.x" test build. The 0.4.0 Voice wording
(`docs/dev/0.4.0/a1-website-wording.md`) goes on the same pages and is not repeated here.

- Only the block quotes (the paragraphs that start with a `>`) are text for the website. Everything
  else is instructions.
- The website writes ’ and “ ” where this file has ' and "; use the website's own.
- Paste on a branch made from the website's production branch, and never push to that branch: a
  push there deploys the site.
- Nothing is published until the owner has read every word (OD-40: the legal review, which the 0.4.0
  Voice text on the same pages also needs, with the EU AI Act Art. 50(2) and California SB 942 lines
  among it) and named the day. Then "Last updated" in `privacy.html` and `terms.html`, the
  `datetime` attribute and the visible date, is set to that day in both files.

Every fact below was read from this repository at 0.4.1. `scripts/docs_test.py`
(`test_the_0_5_website_wording_matches_the_app`) checks the block quotes against what SECURITY.md
says in "Speaking instead of typing (0.4.0)" and "Talk (0.4.1)", and against the names the app uses,
so when the app changes it fails here first. "Where each claim comes from", at the end, says which
sentence backs which.

## Privacy policy (public/privacy.html)

### The microphone and Talk

A new paragraph, under a new heading "The microphone and Talk", in "The harnessUI app", right after
"What stays on your computer" (its list and the paragraphs that follow the list):

> The microphone is open only while you are recording with the microphone button or its keyboard shortcut, or while Talk is on. What you say is turned into text on your computer, and the sound is thrown away; it is never saved or sent anywhere. Only the message that results is kept, in the chat, like a message you typed. If the chat uses a cloud model, that message goes to it, as typing would.

### The speech model

A new item in "Only when you use them". That section is a set of cards today, not a bullet list: add
it the way the section's other items are written (a card, or a line inside the card that names
Hugging Face and the mirror you can set up), and keep the words:

> The speech model: downloaded once from Hugging Face the first time you use the microphone or Talk, then used offline.

## Terms (public/terms.html)

### Talk sends what it heard

A new item in the list under "You're in charge of what it does", for example after "Approvals". The
other items begin with a bold word or two: bold "Talk" at the start of this one, as "Computer use" is
bold in its item.

> Talk sends what it heard as soon as you stop speaking, without showing it to you first. Check what was sent, especially in a chat set to Allow all or Full access. When the app asks you to approve something, only a click answers it; nothing Talk hears can.

### Versions before 1.0

In "Provided as is", replace the list item "Versions 0.0.x are early test builds, so expect rough
edges and keep backups of anything important." with:

> Versions before 1.0 are early releases, so expect rough edges and keep backups of anything important.

## Home page (public/index.html)

The home page is built HTML. Change only the text inside the existing elements, keep their
attributes and classes, and replace each old sentence by an exact match.

### FAQ: early releases

In the answer to "Is harnessUI ready for everyday use?", replace "Versions 0.0.x are early test
builds, so expect rough edges." with:

> harnessUI is in early releases (versions before 1.0), so expect rough edges.

### Download dialog: early releases

In the small print of the download dialog, replace "0.0.x releases are early test builds." with:

> Early releases: expect rough edges.

None of these three lines says anything about code signing, on purpose: the website's own line about
it is the owner's to change once it stops being true.

### Undo, the microphone and Talk

One new line each, in the lists of the Chat and Voice panels under "Three sections, one app.". The
words stay; where they go is a suggestion. Keep Talk out of the Voice panel: what Talk hears goes to
the chat's model, and that panel says its text, recordings and clips stay on this computer.

Chat panel:

> Undo a reply's file changes.

> Talk back and forth with the model.

Voice panel (its own box has a microphone button):

> Speak instead of typing.

## Where each claim comes from

For the owner's review. The quoted words are SECURITY.md's, from its two sections "Speaking instead
of typing (0.4.0)" and "Talk (0.4.1)"; the docs test fails if one of them goes or changes.

- **Open only while recording, or in Talk.** "The microphone is asked for only when you press the
  button or hold the keys, and let go as soon as the recording ends" (Speaking instead of typing, The
  microphone) and "The microphone is open only while Talk is on and not paused" (Talk, The
  microphone). The button starts on one click and stops on the next; the keys are the ones held.
- **The sound is thrown away.** "Nothing is written to disk. The sound is held in memory from the
  press until the words come back, then dropped." (Speaking instead of typing) and "The sound is
  never written to disk or sent anywhere." (Talk).
- **Only the message is kept, and a cloud model gets it as typing would.** "The words are sent as a
  chat message and kept like anything you type; no transcript is kept anywhere else." (Talk, The
  sound is never written to disk or sent anywhere) and "which is a cloud company if the chat uses
  one" (Talk, Words are sent without a check).
- **The speech model.** "... is a one-time download in Voice → Get models" and "Recording and turning
  speech into text send nothing." (Speaking instead of typing, Getting the model). ARCHITECTURE.md
  13.6 says the download is from `huggingface.co`, on a click.
- **Talk sends without a check.** "Words are sent without a check. Unlike the mic button, which puts
  the words in the box for you to check, Talk sends what it heard." (Talk).
- **Only a click answers an approval.** "Approvals are never answered by voice." (Talk).

## After pasting

From the website's `public/` folder:

- `grep -n "0\.0\.x" index.html terms.html` prints nothing.
- `grep -n "early test" index.html terms.html privacy.html` prints nothing.
- `grep -c "Talk" privacy.html terms.html` is at least 1 for each file.
- Serve it (`python3 -m http.server 4173`), read each new text on its page, open the download
  dialog, and look at a narrow window.
