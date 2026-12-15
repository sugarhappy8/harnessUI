# 0.4.1 and 0.4.0: the owner's try of the microphone and Talk

Written by the owner. Words only: do not paste or attach any recording.

## Machines

The app version is the one the installed app shows. At the 0.4.1 release, `src-tauri/tauri.conf.json` said 0.4.1.

| Item | Windows PC | MacBook |
|---|---|---|
| Date | | |
| App version | | |
| Microphone used | | |
| Speakers or headphones used | | |
| Output of the facts script (its command is in the text below) | The block below | The block below |

Run the facts script on each computer: `python scripts/owner_facts.py` on the Windows PC, and `python3 scripts/owner_facts.py` on the Mac (a stock Mac has no `python` command). The script prints a Markdown code block. Replace the line under that computer's heading with the script's whole output, as it is. If Python is not on the Mac, type the facts into that computer's block by hand. The script leaves out the computer's name, your user name and any folder path.

### Windows PC

_Replace this line with the script's whole output._

### MacBook

_Replace this line with the script's whole output._

## Microphone checks

Write pass, fail or not tried in each computer's column. Where a check is for one computer only, the other column says n/a. For a fail, write in Notes what the app said or did, and when, and the name (not the content) of the newest log file, from Settings > Diagnostics > Open logs folder.

| Id | What to do | What should happen | Windows pass/fail | Mac pass/fail | Notes |
|---|---|---|---|---|---|
| M1 | Press Dictate ("Dictate: speak instead of typing", the microphone button in the chat box) while no speech model is downloaded. If the speech model is already on this computer, first remove it: Voice, Get models, then Remove on the speech model's card. | A line says the app needs its speech model (its size, free, one time), with a "Get the speech model" button. No microphone permission is asked for. | | | |
| M2 | Download the speech model: the line's button, or the speech model's card under Voice, Get models. Then, with the cursor in the chat box (click in it first), press and hold Ctrl+Shift+Space (on the Mac, Cmd+Shift+Space), say a sentence, and let go. On the Mac, macOS may ask for the microphone on that first press: answer it, then press and hold again (M5 is about that prompt). | The words land in the box, under the line "Typed from your voice. Check it before you send." | | | |
| M3 | Windows only [the page's CSP and Trusted Types can refuse the AudioWorklet load, which is `addModule(WORKLET_URL)` in `src/lib/dictate/recorder.ts`]. With the cursor in the chat box, hold Ctrl+Shift+Space as in M2 and watch the line above the text box while you speak. | The line reads "Listening..." with a timer. If it says "The microphone didn't start. Try again.", that is a fail: copy that line into Notes. | | n/a | |
| M4 | Switch the app's microphone permission off: Windows, Settings > Privacy & security > Microphone; Mac, System Settings > Privacy & Security > Microphone. Press the button. Switch the permission back on afterwards. | A line says harnessUI can't use the microphone, and where to allow it. | | | |
| M5 | Mac only. macOS asks only while it has no answer for harnessUI yet. If no prompt shows, run `tccutil reset Microphone io.github.sugarhappy8.harnessui` in Terminal, start the app again, press the microphone button with the speech model downloaded, and read the system's prompt. | The prompt shows the app's own sentence from its Info.plist: "harnessUI listens only while you press the microphone button, to turn your speech into text on this computer. Nothing is recorded to a file or sent anywhere." | n/a | | |
| M6 | With the cursor in the chat box, hold Ctrl+Shift+Space (on the Mac, Cmd+Shift+Space) and start speaking, then press Esc before you let go. | Nothing lands in the box. The recording is thrown away. | | | |
| M7 | Attach an MP3 file in the chat box, then press "Turn into text". | "Turning into text..." shows, then the words land in the box. | | | |
| M8 | With no chat model loaded, use speech once, then leave the app unused for a little over 5 minutes. Look for a llama-server process in Task Manager (Windows) or Activity Monitor (Mac). | After a little over 5 minutes unused, with no chat model loaded, no llama-server holds the speech model in memory. | | | |
| M9 | Quit the app. Look for a llama-server process again. | No llama-server is left running. | | | |
| M10 | Mac only. Clear the answer first: run `tccutil reset Microphone io.github.sugarhappy8.harnessui` in Terminal. Then install the previous release, 0.4.0, press the microphone button ("Speak instead of typing") once, choose Allow, and quit it. Then install this build over it, and press Dictate ("Dictate: speak instead of typing") once. If you do not have 0.4.0, write "not tried" in the Mac column. | macOS should not ask for the microphone again. Write in Notes whether it asked, and what the prompt said. This is the check the app's signing work (F4) is for. | n/a | | |

## Talk

Talk needs a few things first; its panel lists each, with its size. Try it on each computer twice: once with speakers and once with headphones. Use a small chat model, so the wait you time is Talk's and not the model's, and time the wait with a stopwatch.

### What happened

| Computer and output | Cut me off in the middle (yes/no, when) | Lost the end of what I said (yes/no, how many words) | The reply interrupted itself (yes/no) | Needed a tap to start again (yes/no) | Longest wait from the end of my sentence to the first spoken word (seconds, by stopwatch) | Notes |
|---|---|---|---|---|---|---|
| Windows + speakers | | | | | | |
| Windows + headphones | | | | | | |
| Mac + speakers | | | | | | |
| Mac + headphones | | | | | | |

### Words and sounds

Write what you said or did, and what Talk did. If it was different on one computer, or with speakers or headphones, write which, such as `Mac + speakers: ...`. The last row is a check: Talk should wait, and its panel says "Waiting for you to answer on screen", because Talk never answers an approval by voice. For that last row, use a chat in Ask first (not Allow all or Full access) and ask for something that makes the model run a command or change a file, so that an approval card appears.

| What I said or did | What Talk did |
|---|---|
| One-word answer: Okay | |
| One-word answer: Thanks | |
| One-word answer: Yes | |
| Cough | |
| Keyboard typing nearby | |
| TV on in the room | |
| Fan or air conditioner switches on mid-sentence | |
| A sentence of about 20 seconds | |
| Silence for 60 seconds | |
| Speak over the reply to interrupt it | |
| Tap the circle to interrupt the reply | |
| An approval card appears mid-reply | |

### Short words Talk dropped

One word per line: each short word Talk dropped, or should not have dropped.

## Verdict

Write one of these two lines: "Safe to leave as it is", or "Needs fixes before 0.5.0 builds on it".

Then one line per failure: what happened, where it happened, and how often.
