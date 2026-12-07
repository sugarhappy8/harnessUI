# A1: wording for the website (harnessUI-website repo)

The website is a separate repository and was not available when this was written. Paste the
text below into `public/privacy.html`, `public/terms.html` and `public/index.html` there, set
"Last updated" to the release date, open the website PR, and merge it on release day with the
app release (docs/dev/0.1.0/owner-checklist.md). The owner reviews the legal wording first
(EU AI Act Art. 50(2), California SB 942). Every fact below was read from this repository's code;
`scripts/docs_test.py` checks that the quoted strings match the code.

## Privacy policy: new section "Voice"

Voice makes speech from text on your computer. The text you type, your recordings, the voices you make and the clips never leave your computer, and we never receive them.

Recordings you use to make a voice are not kept. harnessUI keeps a short reference of 5 to 15 seconds made from them, and a fingerprint and length of each recording, never its file name or location.

Voices and clips are kept in the Voice folder on your computer (`harnessUI/voice` in your home folder by default). Deleting a voice removes its reference file, and deleting a clip removes its sound file.

Every clip is a WAV file that says inside itself that it was made by AI: "harnessUI" and "Made with an AI voice". The label never holds your text.

The app contacts Hugging Face only when you search for, open or download a voice model.

## Terms: new clause "Cloning a voice"

Before harnessUI makes a voice from recordings you must confirm: "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people." Cloning a public figure, or anyone who has not agreed, is not allowed. Do not use a voice to impersonate anyone or to deceive people. You are responsible for what you make and share. harnessUI records what you agreed to, with the voice, on your computer; it cannot check whose voice a recording is.

## FAQ and download dialog (public/index.html)

Replace "Versions 0.0.x are early test builds" with:

harnessUI is in early releases (versions before 1.0). The installers are not signed yet, so your system asks for the usual confirmation the first time you open one; the README says what to click.

Owner: adjust this sentence once code signing (A7) is decided. Do not claim signing before it exists.

## After editing the website

Search the website repo again for "0.0.x", "early test" and "Voice" to be sure nothing old is left.
