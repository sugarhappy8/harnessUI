# 0.5.0: the items added from the rest of the build kit

The build kit spread its items over 0.5.0, 0.6.0, 0.7.0, 0.8.0, 0.9.0, 1.0 and a Later list. The
owner chose to ship all of it as one release, 0.5.0, built on the Mac (Apple M5, 16 GB, macOS 26.6)
by many helpers working side by side, each in its own git worktree. The kit's own 0.5.0 part is
planned in [../plan.md](../plan.md) and [../design.md](../design.md) and is being built now. This
folder plans everything else. Every item here is part of 0.5.0; a release name in the tables below
only says where the kit had put the item.

- 14 areas, 69 items, **439 tasks** (81 T1, 157 T2, 105 T3, 96 T4).
- **299 tasks are built now**: 836.5 helper-hours. The other 140 wait for an owner decision, a
  measurement only the owner can make, or are not built under a safe default.
- Every task's full entry (scope, tests first, done when, files, hand checks) is in the area's
  JSON file in `.cache/added/` (not committed); the design behind it is in the area's notes.

| Area | Notes | Tasks | Built now | Helper-hours (built now) |
|---|---|---|---|---|
| Ask my folder | [ask-my-folder.md](ask-my-folder.md) | 23 | 22 | 70 (68.5) |
| Automation: helpers, tools, schedules, quick ask, MCP sign-in | [automation.md](automation.md) | 37 | 30 | 108 (79.5) |
| Backup and undo | [backup-undo.md](backup-undo.md) | 20 | 20 | 77.5 (77.5) |
| Chat screens | [chat-ui.md](chat-ui.md) | 19 | 15 | 35.5 (25) |
| Confinement | [confinement.md](confinement.md) | 24 | 22 | 81.5 (73.5) |
| Connect, part 1 | [connect-p1.md](connect-p1.md) | 27 | 0 | 80.5 (0) |
| Connect, parts 2 to 4 | [connect-later.md](connect-later.md) | 36 | 0 | 116 (0) |
| Engine | [engine.md](engine.md) | 55 | 28 | 153 (78) |
| Languages and CI | [languages-ci.md](languages-ci.md) | 48 | 25 | 98.5 (40.5) |
| Make and Voice | [make-and-voice.md](make-and-voice.md) | 38 | 33 | 117.5 (95.5) |
| Network safety | [network-safety.md](network-safety.md) | 20 | 18 | 82.5 (74) |
| Projects and prompts | [projects-prompts.md](projects-prompts.md) | 35 | 33 | 100 (92.5) |
| Screens | [screens.md](screens.md) | 30 | 29 | 56.5 (53.5) |
| Studio | [studio.md](studio.md) | 27 | 24 | 83 (78.5) |

## 1. The 24-hour rule

The owner's rule: skip any single item whose build would take our helpers more than 24 hours of
wall-clock time. It is per item, not for the whole release.

How every area measured it, the same way:

- **Item time = the longest chain of dependent tasks inside the item, times 1.2.** Tasks of one
  item that do not depend on each other run side by side, so only the longest chain counts. The
  1.2 covers reviews, fixes and merging.
- Task sizes are the same anchors in every area: T1 S 1 hour; T2 S 1.5, M 2.5; T3 S 2, M 3, L 5;
  T4 S 3, M 4.5, L 7. A design-only task is 2.5 hours, and C7.3 (measuring two Studio models on
  this Mac) is 4. Nothing was shaved to fit.
- The chain counts tasks that wait for an owner's yes or are asked about first (they would be built
  inside the item). It leaves out tasks that are not built under a safe default.
- Waiting for another item's task is not item time: it is scheduling (section 5).
- A skipped item is still designed in its area's notes, so it can be picked up another time.

Items close to the line: Ask my folder (C1), C3 and C19 at 23.4 hours; C6, C11, C21 and D9 at 22.2;
B16, C14 and the C22 preparation at 21.6. A builder who finds a task bigger than planned says so in the report, and the
main session plans the item again rather than squeezing it.

## 2. Every item

"Hours" is the item time (section 1). "Waves" are the waves (section 5) in which the item's
built-now tasks fall. A gate in the form `E3-loopback` is a decision the kit raised that has no OD
number yet (section 4).

| Area | Item | The kit had it in | Tasks | Hours | Gate | Status | Waves |
|---|---|---|---|---|---|---|---|
| ask-my-folder | C1 Ask my folder | 0.7.0 | 23 | 23.4 | OD-17 | built now (22 of 23) | 1-7 |
| automation | C17 | 0.6.0 | 3 | 4.8 | OD-20 | built now | 1-2 |
| automation | C18 | 0.6.0 | 6 | 7.8 | none | built now | 1-4 |
| automation | C16 | 0.6.0 | 1 | 3.0 | none | built now | 5 |
| automation | C10 | 1.0, Later list | 6 | 15.6 | none | built now | 4-8 |
| automation | C14 Schedules | Later list | 8 | 21.6 | OD-25, OD-44 | built now (7 of 8) | 2-11 |
| automation | C15 Quick ask | Later list | 8 | 18.0 | OD-30, OD-44 | built now (7 of 8) | 1-14 |
| automation | C19 MCP sign-in | Later list | 5 | 23.4 | OD-12 | waits for the owner | - |
| backup-undo | A1 Database copies | 0.8.0 | 6 | 12.0 | OD-5 | built now | 1-3 |
| backup-undo | B8 Undo | 0.8.0, Later list | 5 | 12.0 | none | built now | 1-6 |
| backup-undo | C2 Backup and restore | 0.8.0 | 9 | 21.0 | OD-5, OD-32 | built now | 1-5 |
| chat-ui | A8.4 Talk's drop list (synthetic sound) | 0.5.0 after F1 | 1 | 3.0 | OD-8 | built now | 1 |
| chat-ui | B9 | 0.6.0 | 2 | 1.2 | OD-9 | built now | 1 |
| chat-ui | B7 | 0.8.0 | 3 | 3.6 | none | built now | 1-2 |
| chat-ui | B6 What the reply is doing | 0.6.0 | 2 | 4.8 | none | built now | 1-3 |
| chat-ui | B11 | 0.6.0 | 4 | 7.2 | none | built now | 1-7 |
| chat-ui | B10 | 1.0 | 3 | 6.0 | none | built now | 4-6 |
| chat-ui | B1.4 Side list by section | Later list | 2 | 5.4 | the owner's yes to the design | waits for the owner | - |
| chat-ui | B4.4 Chips in the box | Later list | 2 | 7.2 | the owner's yes to the design | waits for the owner | - |
| confinement | E3 Confined terminal commands | 0.8.0, Later list | 10 | 20.4 (28.8 with E3.5) | OD-14a, OD-14b, E3-caches, E3-loopback, E3-protected, E3-decision-3 | built now (9 of 10); E3.5 skipped | 1-5 |
| confinement | E5 | 0.8.0 | 7 | 15.6 | E5-macOS13, E5-webrtc | built now | 1-6 |
| confinement | E9 | 0.8.0 | 7 | 12.0 | E9-decision-2 | built now (6 of 7) | 1-4 |
| connect-p1 | CONNECT part 1 | 0.6.0 | 26 | 73.8 | OD-11a | **skipped: over 24 hours** | - |
| connect-p1 | CN1.17-ci (CI draft PR) | 0.6.0 | 1 | 1.8 | OD-11a | waits for the owner | - |
| connect-later | CONNECT part 2 (relay) | 0.7.0 | 14 | 18.6 | OD-11a, OD-11b, OD-11c, OD-11e | waits for the owner and part 1 | - |
| connect-later | CONNECT part 3 (media) | 1.0 | 12 | 20.4 (27.6 with CN3.3, CN3.11) | OD-11a, OD-11f | waits for the owner and part 1; CN3.3 and CN3.11 skipped | - |
| connect-later | C20 Chat sync | Later list | 10 | 29.4 | OD-11a, OD-11g | **skipped: over 24 hours** | - |
| engine | D1 Faster replies | 0.6.0 | 6 | 16.2 | OD-33, OD-35 | built now | 1-5 |
| engine | D2 Engine update | 0.6.0 | 4 | 16.2 | OD-33 | built now (1 of 4) | 1 |
| engine | D3 | 0.7.0, Later list | 6 | 18.0 | OD-13a, OD-13b, OD-44 | built now (3 of 6) | 1-6 |
| engine | D4 Keep the picture model loaded | 0.9.0 | 8 | 21.0 | OD-33 | waits for the owner | - |
| engine | D5 | 0.6.0, 1.0 | 4 | 9.6 | none | built now | 1-7 |
| engine | D6 | 0.7.0 | 3 | 12.0 | none | built now | 2-7 |
| engine | D7 | 0.6.0 | 3 | 12.0 | none | built now | 1-8 |
| engine | D8 Voice speed | 0.9.0 | 7 | 12.0 | OD-36 | built now (5 of 7) | 1-4 |
| engine | D9 New picture families | 1.0 | 12 | 22.2 | OD-33, OD-37 | built now (2 of 12) | 1-3 |
| engine | F8 The numbers | 0.6.0, 0.9.0 | 2 | 3.0 | OD-35 | built now (1 of 2) | 2 |
| languages-ci | C22 preparation | Later list | 19 | 21.6 | OD-29 | built now | 1-28 |
| languages-ci | C22 languages | Later list | 7 | 21.0 | OD-29 | waits for the owner | - |
| languages-ci | E7.1-E7.3 Click-through tests | 0.6.0 | 6 | 10.2 | OD-45 | built now (2 of 6) | 1-2 |
| languages-ci | E8.1-E8.2 Catalog checks | 0.6.0 | 6 | 10.2 | OD-45 | built now (3 of 6) | 1-2 |
| languages-ci | F2 second pass | 1.0 | 3 | 6.0 | none (the owner's pass) | built now (1 of 3) | 1 |
| languages-ci | F4 rest (Developer ID, Windows signing) | Later list | 3 | 6.6 | OD-1 | waits for the owner | - |
| languages-ci | F7 (drop Intel Macs) | 0.6.0 if dropped | 4 | 5.4 | OD-34 | not built | - |
| make-and-voice | C6 Pictures and clips from the chat | 0.9.0 | 9 | 22.2 | OD-26 | built now (8 of 9) | 1-6 |
| make-and-voice | C11 Voice memos, names, MP3 | 0.9.0 | 13 | 22.2 | OD-16a, OD-16b, OD-22 | built now (10 of 13) | 1-4 |
| make-and-voice | C12 Transcribe a recording | 0.9.0 | 5 | 16.2 | OD-24 | built now | 1-5 |
| make-and-voice | C21 Audiobooks | Later list | 11 | 22.2 | OD-16a, OD-16b | built now (10 of 11) | 1-9 |
| network-safety | E2.2-E2.5 Audit details of a deleted chat | 0.7.0 | 4 | 19.8 | OD-6, E2-FP | built now | 2-5 |
| network-safety | E2.6 Audit time limit | Later list | 1 | 8.4 | OD-6 | waits for the owner | - |
| network-safety | E4 | 0.6.0 | 5 | 18.0 | OD-31, E4-D2 | built now | 1-6 |
| network-safety | E6.1-E6.5 One network door | 0.6.0 | 9 | 19.2 | OD-45, E6-D2 | built now (8 of 9) | 1-5 |
| network-safety | E10.4 | Later list | 1 | 1.8 | OD-34 | built now | 1 |
| projects-prompts | B13 Pinned chats | 0.7.0 | 3 | 7.2 | none | built now | 1-3 |
| projects-prompts | B14 | 0.7.0 | 3 | 7.2 | OD-28 | built now | 1-3 |
| projects-prompts | C3 Projects | 0.7.0, Later list | 12 | 23.4 | OD-27, OD-44 | built now (11 of 12) | 2-7 |
| projects-prompts | C5 Saved prompts | 0.7.0 | 7 | 11.4 | OD-28 | built now | 1-5 |
| projects-prompts | C5b MCP prompts and bundles | 1.0, Later list | 8 | 21.0 | OD-23 | built now (7 of 8) | 1-8 |
| projects-prompts | C23 | 0.7.0 | 2 | 6.0 | none | built now | 1-2 |
| screens | B15 Settings sections | 0.6.0 | 4 | 7.8 | none | built now | 1-4 |
| screens | B16 One set of controls | 0.8.0 | 10 | 21.6 | none | built now | 1-11 |
| screens | B17 | 0.8.0, 1.0, Later list | 6 | 12.0 | the owner's yes to B17.5's design | built now (5 of 6) | 1-12 |
| screens | B19 Models and disk | 1.0 | 5 | 13.2 | none | built now | 1-13 |
| screens | B20 | 0.8.0 | 5 | 4.2 | none | built now | 1-2 |
| studio | C7 New Studio models | 0.9.0 | 4 | 7.8 | OD-19, OD-20, OD-21 | built now (3 of 4) | 1-6 |
| studio | C8 | 0.9.0, Later list | 4 | 9.0 | none | built now | 1-3 |
| studio | C9 Watching it form, Make bigger | 0.9.0 | 11 | 19.2 | OD-18 | built now | 1-6 |
| studio | C13 MP4 | 1.0 | 6 | 17.4 | OD-38 | built now (5 of 6) | 1-8 |
| studio | F3 Tested dates | 0.9.0 | 2 | 2.4 | OD-20 | built now (1 of 2) | 1 |

## 3. Skipped for the 24-hour rule

| What | Estimate | Why | What would bring it back |
|---|---|---|---|
| CONNECT part 1 (26 tasks) | 73.8 h (61.5 h chain) | Pairing, the link, the tunnel, the commands and the screens form one long chain of T4 work | The owner's yes on OD-11a **and** the owner lifting the 24-hour limit for it. Parts 2 and 3 and C20 need part 1, so nothing of Connect is built until then |
| C20 Chat sync (10 tasks) | 29.4 h | A sync design plus two schema steps and their sweep | OD-11a, OD-11g yes, part 1, and the limit lifted |
| CN3.3 and CN3.11, inside CONNECT part 3 | part 3 goes from 20.4 h to 27.6 h | Speech and voice samples sent to the other computer add a second chain after the media sweep | OD-11f yes and the limit lifted for part 3 |
| E3.5, inside E3 | E3 goes from 20.4 h to 28.8 h | A folder access entry per question needs its own chain after E3.7 | The owner's yes (E3-decision-3) and the limit lifted for E3 |

Two more items would cross 24 hours only if a task that is not built under a safe default were
turned on: C6 goes to 27.6 h with C6.9 (OD-26 yes), and C11 to 25.2 h with C11.8b (OD-22 yes). If
the owner says yes to either, the main session plans that item again first.

## 4. Owner decisions and what each one unlocks

Every task follows the safe default until the owner answers. "Ask first" means the helper stops and
asks before starting.

| Decision | The question, in short | Safe default used | A yes (or a different answer) unlocks |
|---|---|---|---|
| OD-1 | Apple Developer ID and Windows signing? | Stay unsigned apart from the free Mac certificate (OD-2) | F4.5a, F4.5b, F4.5c (the owner enrols and pays first) |
| OD-5 | How many database copies? | 3 daily, 2 before an upgrade, none when space is short; damaged and before-restore copies kept | Nothing waits: A1 and C2 are built with it |
| OD-6 | What to do with the audit log of a deleted chat | Details removed, 4 KB cap, secure delete; no time limit | E2.6 (time limit and Erase audit history), ask first |
| OD-8 | Keep test recordings to tune Talk? | Keep none; synthetic sound only | Nothing more is planned |
| OD-9 | Allow once as the main button? | All answers stay alike | Nothing more is planned |
| OD-11a | May Connect be built (listening on the home network, chats sent encrypted to the owner's own computer)? | Not built | All of CONNECT parts 1 to 3, C20 and CN1.17-ci, together with lifting the 24-hour limit for part 1 |
| OD-11b | Which relay? | No relay; n0's public relay or your own as choices in part 2 | CN2.7 (a relay on your Cloudflare account) |
| OD-11c | A relay password or an account service? | No account | CN2.9a, CN2.9, CN2.10 |
| OD-11d | May a paired computer ask to load a model? | Built and off | Nothing waits |
| OD-11e | Open a router port? | Off | CN2.6 |
| OD-11f | May recordings and voice samples go to your own other computer? | They stay on this computer | CN3.3, CN3.11 (and the limit lifted for part 3) |
| OD-11g | Chat sync? | No sync | C20 (and the limit lifted) |
| OD-11h | Wake a sleeping computer? | Not built; a Known limit | Nothing planned beyond the design |
| OD-11i | When does sharing stop by itself? | After 1 day without use | Nothing waits |
| OD-11j | Ship Connect ad-hoc signed? | Yes, with a Known limit | Nothing waits |
| OD-12 | The full MCP sign-in? | The stopgap note only | C19.2 to C19.5, ask first |
| OD-13a | Unload an idle model? | The setting exists, Never by default | Nothing waits |
| OD-13b | The second idle rule | Not built | D3.3, D3.4, D3.5, ask first |
| OD-14a | Does a saved Full access start mode apply at launch? | As today | Nothing waits |
| OD-14b | Confine terminal commands on the Mac? | Yes, on by default, with a switch | Nothing waits |
| OD-16a | Accept M4A voice memos? | M4A refused | C11.3-memos, and with OD-16b C21.6b |
| OD-16b | Smaller clip files (MP3 or the system's M4A)? | WAV only | C11.6, then C21.6b |
| OD-17 | Ask my folder's model and index | The small test model; no catalog entry | C1.11 (the catalog entry) |
| OD-18 | Make bigger's upscaler | One the person adds; no catalog entry | Nothing waits |
| OD-19 | The two new Studio catalog entries | Written in one commit the owner keeps or drops before tagging | Nothing waits; the owner decides before the tag |
| OD-20 | Raise the catalog sequence once per release | Yes: F3.4 raises it once for 0.5.0 | Nothing waits |
| OD-21 | Gated models | Original publisher only | Nothing waits |
| OD-22 | A voice sample before download (needs hosting) | No sample before download | C11.8b (and a fresh item-time check for C11) |
| OD-23 | Ship or download Node for bundles? | No; the app says Node.js is needed | C5b.7 |
| OD-24 | Transcribe a recording: what is kept | Nothing until Save; 3 hours at most | Nothing waits |
| OD-25 | What a scheduled run may do | Read-only in the chat's folders; asks for everything else; only while the app is open | C14.7 |
| OD-26 | May the chat spend cloud money on pictures and clips? | Local only | C6.9 (and a fresh item-time check for C6) |
| OD-27 | Projects: Things to remember | Not built | C3.7 |
| OD-28 | What the "+" menu holds | The kit's list; prompts only in "/" | Nothing waits |
| OD-29 | Translate the app? | Preparation only | C22.4, C22.5, C22.7, ask first |
| OD-30 | Quick ask and the clipboard | Off until chosen; clipboard only, shown before sending | C15.6 |
| OD-31 | Which page languages for E4 | English plus five | Nothing waits |
| OD-32 | Studio's pictures in a backup | Only when chosen | Nothing waits |
| OD-33 | Update the engines (llama.cpp, stable-diffusion.cpp)? | No update | D2.2 to D2.4, all of D4 (D4.1 to D4.7), and the waiting D9 tasks (D9.1a to D9.1c, D9.3 to D9.9) |
| OD-34 | Intel Macs | Keep the Intel build and its Known limit | F7.1a to F7.2 (the drop) |
| OD-35 | Faster replies by default? | Off | F8.5 (after the owner's numbers) |
| OD-36 | A Voice folder used by another install | Warn and skip clean-ups | Nothing waits |
| OD-37 | Which new picture families | Ideogram 4's second file and what needs no new input kind | Nothing waits |
| OD-38 | MP4 as Studio's default? | WebM default, MP4 offered | C13.5 |
| OD-43 | Keep the picture model loaded | Off (0 minutes) | Nothing waits (D4 itself waits for OD-33) |
| OD-44 | Experimental features | Off by default | C3.7 (together with OD-27); C14, C15 and D3 are built with the default |
| OD-45 | The optional CI jobs | Not added | E6.7, E7.1-ci, E7.2-ci, E7.3-ci, E7.5, E8.1-ci, E8.2-ci, E8.4 (each its own draft PR the owner merges) |
| E2-FP | Keep a fingerprint of removed audit details | Keep a SHA-256 | Nothing waits |
| E3-caches | Package caches writable for an allowed online command | Only the listed folders, only then | Nothing waits |
| E3-decision-3 | A folder access entry per question | Not built | E3.5, ask first (and the limit lifted for E3) |
| E3-loopback | Local ports for a confined command | Closed like the internet | Nothing waits |
| E3-protected | Never-write files for confined commands | Shell start-up files, ssh, gpg, git and coding-app settings, login items | Nothing waits |
| E4-D2 | Shared sign-ins in the saved profile | Kept, with Clear saved sign-ins | Nothing waits |
| E5-macOS13 | macOS 13 support | Keep 13.3 as the minimum, with a Known limit | Nothing waits |
| E5-webrtc | Turn off WebRTC through a private setting | Only where a run-time check finds it | Nothing waits |
| E6-D2 | The contact list | In memory only | Nothing waits |
| E9-decision-1, E9-decision-2 | Click checks on the owner's screens; the picture test | Listed; app-made pictures only | Nothing waits |
| B1.4, B4.4, B17.5 designs | The owner's yes to each design (a kit rule, no OD row) | Not built | B1.4.1, B1.4.2, B4.4.1, B4.4.2, B17.5 |

The decisions in the form `E3-loopback` get the next OD numbers (OD-46 onward) when the main
session adds them to the owner's list.

## 5. Build order, in waves

A task's wave is one more than the highest wave of the added tasks it depends on. The kit's own
0.5.0 tasks count as wave 0: a wave-1 task starts as soon as the 0.5.0 tasks it names have merged.
Inside a wave, tasks run side by side, each in its own lane, as long as their files do not clash
(each area's notes list the shared files and which task merges first).

| Wave | Tasks built now | What is in it |
|---|---|---|
| 1 | 77 | The first task of almost every item: the schema steps B13.2, C18.2, C1.3, C9.4a and C21.3, E6.1 (the network door), A1.5a, the words-only tasks, the design tasks |
| 2 | 60 | Second steps, among them E2.2, C14.2 and C3.2a (schema steps) |
| 3 | 41 | |
| 4 | 30 | |
| 5 | 24 | C3.9 (the last schema step built now) |
| 6 | 18 | |
| 7 | 12 | The end of C1, C3, B11, D5, D6 |
| 8 | 7 | The end of C5b, C13, D7, C10 |
| 9 to 14 | 14 | The ends of C14, C15, C21, B16, B17 and B19 (C14.4b, C21.7, B16.6a, B16.6b; C15.2c, B16.8, C14.5; B16.7, C14.6; C15.3, B17.6; B19.4, C15.4; C15.5) |
| 10 to 28 | 16 | The C22 preparation chain: C22.3 (wave 10), then the 14 batches that move the remaining English into `words.ts` (C22.2b1 in wave 14 to C22.2b14 in wave 27), one after another, then C22.6b. They wait for the items whose files they edit, so they run near the end of the release. The item's own chain is 18 hours; C22.1, C22.2a and C22.6a are in wave 1 |

The tasks that wait for the owner come after the owner's answer, in the order their area's notes
give.

## 6. Every schema step, in one order

The kit's 0.5.0 part adds no schema step; A1.1 (copy the database before any upgrade) merges first.
The added items add nine steps that are built now and up to three more that wait. Every one is T4.
Each takes the next free number at the end of `MIGRATIONS` in `crates/store/src/schema.rs` when it
merges, never edits a shipped step, and is tried on a copy of the installed app's database, never
the original. They merge **one at a time**; the next one rebases and runs its upgrade test again.

Order for the main session (a step may go ahead of the one before it if that one is not ready; its
dependencies still hold):

| # | Task | Area | Wave | Adds |
|---|---|---|---|---|
| 1 | B13.2 | projects-prompts | 1 | `chats.pinned_at` |
| 2 | C18.2 | automation | 1 | `messages.thinking_ms` |
| 3 | C1.3 | ask-my-folder | 1 | the library tables |
| 4 | C9.4a | studio | 1 | `gen_upscalers` |
| 5 | C21.3 | make-and-voice | 1 | the audiobook tables |
| 6 | C3.2a | projects-prompts | 2 (after B13.2) | projects, and `project_id` on chats, pinned instructions and approved folders |
| 7 | C14.2 | automation | 2 (after C18.2) | `schedules`, `schedule_runs` |
| 8 | E2.2 | network-safety | 2 (after E6.1) | the audit log's removed-details mark |
| 9 | C3.9 | projects-prompts | 5 (after C1.3, C3.2a) | `projects.library_id` |
| waits | E2.6 | network-safety | after OD-6 | the audit time limit |
| waits | C20.2, then C20.3 | connect-later | after OD-11a, OD-11g, part 1 | global ids, then the change log for sync |
| not built | C3.7 | projects-prompts | after OD-27 | Things to remember |

**The four tests pinned to version 5.** `migrate_to_latest`, `a_database_newer_than_v5_is_refused`,
`v5_adds_the_voice_tables_to_a_version_4_database` and
`a_version_3_database_upgrades_through_v4_then_v5` in `schema.rs` assert version 5 today. Whichever
step lands first converts them, as [projects-prompts.md](projects-prompts.md) section 2 describes:
`MIGRATIONS.len()` for the version, and `MIGRATIONS.first(5)` (A1.1's helper) for the two upgrade
tests, never loosened. Every schema task above says so; each later step's own upgrade test builds
the older database with `MIGRATIONS.first(MIGRATIONS.len() - 1)`.

The backup and restore tasks read the schema too: C2.5f rebuilds a restored database from the app's
own steps, so every step merged before the release is covered, and C2.5b handles C1's library
tables when they exist (C1.3 merged). [../plan.md](../plan.md) still says "No schema step in 0.5.0"; the main session
updates that line when the first step merges.

## 7. Owner-only steps

Nothing here is done by a helper. The helpers write the pages and the tests; the owner runs them.

- **Answer the decisions** in section 4. Nothing gated starts before the answer.
- **Measurements only the owner's computers can give** (the Windows PC is not reachable from this
  Mac): the click grids on the MacBook and the PC (E9.6), the voice speed tables (D8.1a's page,
  then D8.2a and D8.2c), the PC's Studio memory and speed points (C7.4), one run of each recommended
  Studio model on both computers (F3.8), the Faster replies numbers (F8.5 applies them), the families
  too big for this Mac (D9.1c, after OD-33), and the embedding check on the PC (ask-my-folder,
  section 9).
- **The second owner pass** (F2): answer `docs/dev/0.5.0/owner-pass-2.md`, then say "triage F2
  second pass" (F2.6). F2.5b runs after the last lane is folded in.
- **Hand checks**: 248 tasks list hand checks; 160 of them need the Windows PC or Windows. They are
  gathered into `e2e/HAND-CHECKS.md` (F2.5b). The Linux probe of E5.6 runs on WSL on the PC.
- **Draft PRs the owner merges** (workflow files are the owner's): CN1.17-ci, D4.7, E6.7, E7.1-ci,
  E7.2-ci, E7.3-ci, E8.1-ci, E8.2-ci, F4.5b. Each is its own draft PR from `main`.
- **Money and accounts**: Apple Developer ID and Windows signing (OD-1, F4.5a to F4.5c); a
  Cloudflare relay (OD-11b, not built); hosting voice samples (OD-22, not built).
- **Before tagging**: keep or drop the C7.2 catalog commit (OD-19).
- **Connect**: decide whether to lift the 24-hour limit for part 1 (73.8 h) together with OD-11a.

## 8. Fixed when the plans were put together

- `languages-ci`: C22.3, C22.2b2 and C22.2b13 depended on `C14.3`, which automation split into
  C14.3a and C14.3b. They now depend on C14.3b (the part that edits the approval card,
  PermissionsSettings and `words.ts`). Loose mentions of `C14.3` and `E3.8` in chat-ui, confinement,
  make-and-voice and screens name the right part.
- `screens`: B16.8 depended on A2.3 and F3.6, which are not built under OD-3's and OD-7's safe
  defaults, so B16.8, B16.7, B17.6 and B19.4 would never have started. The two are dropped from its
  dependencies; the guard covers their files if they merge first, otherwise the release review runs
  it once they land.
- `screens` B17.5 and `confinement`: decision entries put in the same shape as everywhere else.
- `network-safety` E2.5: `AppInfo` is in `src/lib/ipc.ts:65`, not `types.ts`; the file is added.
- `engine` D4.3a: the 0.5.0 CHANGELOG Known limit on the engines beside the Mac app and
  ARCHITECTURE 7.12 change in the same commit as `SIDECARS`, or
  `test_the_0_5_0_changelog_says_the_engines_carry_it_too` fails.
- `studio` C9.7: Add a model file now adds an upscaler (`ImportDialog.tsx`, one new line of words).
- `chat-ui` B6.1: the time left is drawn outside the composer's live region, on its own line.
- `connect-p1` CN1.7b: reads the pair keys back from the keychain at endpoint start, with a test.
- `connect-later` CN3.1 and CN3.7: the `paired` handle is late-bound; the two `lib.rs` edits are in
  different places, with a merge order.
- `projects-prompts` C5.4a: a new fake MCP server for prompts and resources is needed.
- `automation` C14.4b and C15.2c: the reply slot needs the chat's id, so the order is written down.
- Every schema step: who converts the four version-pinned tests (section 6).

## 9. Left from the reviews

These points from the area reviews are not settled here. The task that each one names should read
it before starting; the T4 ones need a critical-builder design pass.

- **Confinement (T4), E3.2a, E3.4, E3.5's profile:** a never-write path is protected only by a
  rule on the path, so renaming a parent folder between a write folder and the protected path lets a
  command change the protected file and rename the folder back (reproduced on this Mac). The design
  needs a rule on every parent too, and a test that renames the parent.
- **Backup and restore (T4), C2.5f:** decide "virtual table" with `PRAGMA table_list` instead of the
  sql text, and set `trusted_schema = OFF` and defensive mode on the connection that reads the
  attached backup.
- **Ask my folder, C1.3 and C1.8:** the audit log keeps the first 500 characters of a
  `search_library` result (`src-tauri/src/turns.rs:1278`), which deleting a folder or library does
  not reach. The notes, SECURITY.md and the CHANGELOG need to say so, or the result summary must
  leave the passage out.
- **Languages, C22.6a:** the census of `words.ts` misses 16 word maps that are not `as const`, 15
  word-returning functions and one string constant (`TOO_LARGE_LINE`).
- **Network safety, A2.2 (base):** the note to copy into A2.2 assumes MCP tools that run commands
  inherit the terminal's verdict; only the built-in terminal calls `classify`. A2.2 is not built
  under OD-3's safe default.
- The reviews' further points (connect-later's shared `words.ts` between CN3.8 and CN3.12, engine's
  D4.6 files, chat-ui's A8.4.1 try-out row, screens' count of plain titles, and the rest) are in each
  area's last review and are fixed by the task they name, at build time.
