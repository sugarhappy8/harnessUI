# Handoff: harnessUI 0.3.0, work in progress

Written 2026-11-30 about 03:05 UTC by the agent that was running this work, updated 05:25 UTC. The owner's usage was
about to run out, so this file is for whoever picks the work up next. **Delete this whole folder
(`docs/dev/0.3.0/handoff/`) before the pull request is merged.** It is working material, not
documentation.

## Update, 05:25 UTC: where each builder stopped

The owner's weekly usage ran out at about 03:15 UTC and every builder was cut off in the middle of
its task. The limit reset at 05:00 UTC. Nothing was lost: the worktrees are intact and the patches
in `lanes/` were saved again after the stop. No builder was resumed, because the owner had allowed
"all of my usage" only up to the reset.

| Lane | Task | Where it stopped |
| --- | --- | --- |
| w1 | F3 fix round 1 | Items 1 and 2 committed (the late-failure duplicate; Resume back to paused), tree clean. Left: item 3 (drop empty drafts), the full test run, the report's "Fix round 1" section, then the re-review |
| r6 | F8 | Six commits, tree clean: summary in plain words, same-name files told apart, a preview page. Left: the two flaky tests (not started), the loops, the report, then the review |
| w3 | W2 | Two commits (words; the first-run rule) and 16 uncommitted files: the pickers, model sheet and composer were being written. No report yet |
| r1 | F7 | Nothing committed, 26 files changed. It was on item 5 of 8. No report yet |
| r2 | V8a | `decode_file` committed (MP3, WAV, FLAC, Ogg Vorbis, M4A through Symphonia, to one channel at 24 kHz). `reference.rs` in progress, uncommitted. No report yet |
| r5 | V5 | Early: failing tests and stubs only, uncommitted |
| w2 | C4 | Early: "before" pictures taken, tests being written, uncommitted |
| (none) | Cloning check | It had loaded a model and was testing; `notes/recon-clone.md` was never written. Run it again |

Each builder's saved conversation can be continued by the same session that started it (the
controller's `SendMessage` to the builder). From any other session, give a new builder the brief,
the lane's worktree or patch, and the row above.

## What the owner asked for

In their words:

- "Implement the voice and fix any bugs. Try to do checks only with Sonnet agents."
- "Fix up any and all features that need to be worked on for a bit btw"
- Earlier, still in force: "I like the way you made the studio look and would like if u could design
  and make the main chat look better, also a startup animation for the app." and "I care about
  appearance". Also: "everyday I find a new problem where things aren't supported".

How that was read: three parts on one branch and one draft pull request.

1. Fixes for verified defects (plan tasks F1 to F8).
2. The Voice section, text to speech with llama.cpp (plan tasks V1 to V10, W1 to W5, X1).
3. The chat restyled in Studio's design language, with a startup animation (C1 to C4).

Rules the owner set, or that follow from their words:

- **Do not merge, release, bump the version or edit `CHANGELOG.md` until the owner says so.** A
  0.3.0 changelog text may be drafted, but not committed to `CHANGELOG.md`.
- Builders may be the strongest model. **Reviews and checks are done by Sonnet agents.**
- A screen must never offer something it then cannot do, and two parts of a screen must never
  contradict each other.
- Words a person reads are plain and short.

## Where everything is

| What | Where |
| --- | --- |
| Branch | `claude/beautiful-fermi-ewwvks` (the only branch to push to) |
| Pull request | https://github.com/sugarhappy8/harnessUI/pull/13 (draft; its description still describes an early state and must be rewritten at the end) |
| Plan | `docs/dev/0.3.0/plan.md` |
| Voice design | `docs/dev/0.3.0/voice-design.md` (section 5.1 waits for the cloning check) |
| Ledger: every task, review, ruling and deferred item, in order | `notes/progress.md` |
| Rules every builder gets | `notes/global.md` |
| The Voice contract (types, 29 commands, 3 events, error codes) | `notes/voice-contract.md` |
| Rules for the chat's look | `notes/chat-rules.md` |
| What was measured on the real engine | `notes/recon-engine.md` |
| Map of the code for Voice | `notes/recon-codemap.md` |
| Defects known before this work, and the bug hunt | `notes/recon-known.md`, `notes/recon-bughunt.md` |
| Map of the chat's look | `notes/recon-chat.md` |
| Each task's brief and each builder's report | `notes/task-<ID>-brief.md`, `notes/task-<ID>-report.md` |
| Unfinished work of each lane, as a patch | `lanes/<lane>.patch` (see "Unfinished work") |

## State of every task

Done means: built, reviewed by a Sonnet agent, fix rounds finished, merged into the branch and pushed.

| Task | What | State |
| --- | --- | --- |
| F1 | Confirm boxes wait for the answer | Done |
| F2 | A chat whose model is not loaded says so | Done |
| F3 | A refused send keeps the message; drafts per chat | Built. Review found two things; fix round 1 was running (lane `w1`) |
| F4 | Gated-model errors name a real Settings page, with Open Settings; Browse search | Done |
| F5 | Free disk space is checked before a download | Done |
| F6 | Quiet failures; the chat list by keyboard | Done |
| F7 | The chat's Models screens agree with what a click does | Being built (lane `r1`), nothing committed yet |
| F8 | Studio page summary and file names; two flaky tests | Being built (lane `r6`), three commits and more uncommitted |
| V1 | `crates/voice`: text splitting and WAV | Done |
| V2 | Verdict for voice models; the catalog's four suggested models | Done |
| V3 | Voice tables in the database (schema version 5) | Done |
| V4 | Speech client for the engine, tested against the real server | Done |
| V5 | The voice engine in the app, preferences, first four commands | Being built (lane `r5`), nothing committed yet |
| V6 | Voice models: list, download, delete | Not started (needs V5) |
| V7 | Clips and reading aloud | Not started (needs V5; also needs the cloning check) |
| V8 | Making a voice from audio | Split in two. V8a (decode and reference audio in `crates/voice`) being built (lane `r2`). V8b (the app's commands) not started, needs V5 |
| V9 | Search Hugging Face; bring your own files | Not started (needs V6) |
| V10 | Docs | Not started |
| W1 | Voice shell and first-run screen | Done |
| W2 | Composer, pickers, clips, player | Being built (lane `w3`), uncommitted |
| W3 | Make a voice dialog | Not started |
| W4 | Read aloud in the chat; Settings → Voice | Not started |
| W5 | Get models: search and add files | Not started |
| X1 | Wire check, a real run, the full suite | Not started |
| C1 | Startup animation | Done |
| C4 | Chat header, model chip, sidebar, workbench | Being built first (lane `w2`), uncommitted |
| C2 | Chat page, column, messages, markdown | Not started (after F3, lane `w1`) |
| C3 | Composer, cards, welcome | Not started (after C2) |
| Cloning check | Does voice cloning work on the pinned engine with Qwen3-TTS, Chatterbox Turbo, Chatterbox Multilingual | A Sonnet agent was running it. If `notes/recon-clone.md` is missing, it did not finish: run it again (brief below) |

The last commit that was fully checked: `5696e42`. On it, locally: the web suite passed (136
files, 2,013 tests, before the last two merges, which touched only Rust), the app's Rust tests
passed after a forced rebuild (1,525), the real-engine voice test passed (2), and GitHub's newer
linter (Rust 1.100) was clean on the whole workspace.

## Unfinished work

Seven builders were in the middle of tasks. Their work lives in git worktrees next to the main
checkout, on local branches that are **not pushed** (only the work branch may be pushed):

| Lane | Worktree | Branch | Task |
| --- | --- | --- | --- |
| w1 | `/home/user/hu-w1` | `wt/w1` | F3 fix round 1, then C2 and C3 |
| w2 | `/home/user/hu-w2` | `wt/w2` | C4 |
| w3 | `/home/user/hu-w3` | `wt/w3` | W2, then W3, W4, W5 |
| r1 | `/home/user/hu-r1` | `wt/r1` | F7 |
| r2 | `/home/user/hu-r2` | `wt/r2` | V8a |
| r5 | `/home/user/hu-r5` | `wt/r5` | V5, then V6, V7, V8b, V9 |
| r6 | `/home/user/hu-r6` | `wt/r6` | F8 |

**If the machine is the same one**, the worktrees are still there with everything in them. Look at
`git -C <worktree> status` and `git -C <worktree> log --oneline -5`, read the task's report in the
scratch folder if the builder wrote one, and either finish the task or hand the brief, the report
and the worktree to a new builder.

**If the machine is new**, the worktrees are gone. `lanes/<lane>.patch` holds each lane's work as
it was when this file was written (committed and uncommitted together). The first two lines of
each patch give the base commit and the command to restore it. The patches are snapshots of
unfinished work: expect failing tests and half-written files. Treat each as a head start for a new
builder, not as finished code.

## How the work is run

One controller, many builders, one reviewer per task. For each task:

1. Give a builder the brief (`notes/task-<ID>-brief.md`), the global rules, the contract or the
   chat rules where they apply, and the decisions the brief cannot know. The ledger records the
   decisions given for each task.
2. The builder works test first in its own worktree, commits, and writes a report.
3. A Sonnet agent reviews the diff against the brief (spec first, then quality).
4. Findings go back to the same builder. A Sonnet agent checks the fix. At most five rounds.
5. Merge into the main checkout, run the checks, push.

Commit messages are one plain sentence that starts with a verb and says why. Files are added by
path, never `git add -A`.

## Things learned the hard way

- **Shared build folder.** Cargo gives every worktree the same artifact names and decides "fresh"
  by file times only. Two worktrees that share `CARGO_TARGET_DIR` can silently run each other's
  compiled code. Before every cargo run whose result matters, run
  `touch src-tauri/src/lib.rs src-tauri/build.rs crates/*/src/lib.rs` in that worktree.
- **GitHub lints with a newer Rust.** CI uses Rust 1.100; this machine's default is 1.97. Toolchain
  1.100.0 is installed beside it. Before a push with Rust changes, run
  `CARGO_TARGET_DIR=/home/user/clippy-target cargo +1.100.0 clippy --workspace --all-targets -- -D warnings`.
  One lint it has that 1.97 lacks: `chunks_exact(N)` with a constant must be `as_chunks::<N>()`.
- **Disk is small.** About 5 GB was free. Only two build folders exist:
  `/home/user/harnessUI/target` (the app) and `/home/user/hu-r2/target` (crates only). Never
  `cargo clean`; never give a worktree its own app build folder. Web worktrees link `node_modules`
  from the main checkout and must never run `npm install`.
- **The voice engine and threads.** With llama-server's default thread count on a busy machine, one
  sentence took 92 to 415 seconds; with one thread, 0.5 to 2.2 seconds. V5 was told to start the
  voice server with `min(4, max(1, cores / 2))` threads. Measure on a quiet machine in X1.
- **A CI failure that is not ours.** The `cargo deny` step sometimes cannot download the advisory
  list (HTTP 403 from GitHub). A comment on the pull request explains it. A later push runs
  everything again.
- **One flaky test** exists before this work: `studio::manager_tests::quit_and_stop_stops_every_local_run_and_starts_none`.
  F8 is fixing it.

## What to do next, in order

1. Finish what was running: F3's fix round, F7, F8, C4, W2, V5, V8a. Review each with a Sonnet
   agent, run the fix loop, merge, check, push.
2. Read `notes/recon-clone.md` if it exists; otherwise run the cloning check again. Put what it
   found into `docs/dev/0.3.0/voice-design.md` section 5.1, and give it to the builder of V7. If
   Chatterbox Multilingual does not work, its verdict needs a check on the backbone
   (`llama.classifier_free_guidance`): the ledger has the note.
3. After V5: V6, V7 and V8b can run side by side in separate worktrees (they all append to the same
   lists in `lib.rs`, `commands.list` and `capabilities/main.json`; expect small conflicts). Then V9.
4. After W2: W3 (needs V8's shapes only), W4, W5.
5. After F3: C2, then C3. When C4 and W1 are both in, give the Voice sidebar button C4's shared
   section-button classes (the ledger has the note).
6. Small follow-ups the reviews left (all in the ledger under "minor (deferred)"). The ones worth
   doing: Studio's own disk-space message asks for less than the download manager's and uses other
   words; the Rust side of a send should say whether the message was stored.
7. X1: check every command name and shape between the webview and Rust, run Voice for real with
   Kokoro and one cloning model, run every suite.
8. V10: docs, including `README.md` lines the reports name as stale.
9. A whole-branch review by a Sonnet agent, one fix wave, all checks, then rewrite the pull
   request's description: what was verified and what was not. Delete this folder.
10. Report to the owner. Draft the 0.3.0 changelog text for them, but leave the version and
    `CHANGELOG.md` alone until they say to release.

## The cloning check, if it has to be run again

Ask a Sonnet agent to start `llama-server` (the binary under `.cache/llama-linux/`, with `-t 1`)
with each of these pairs from `.cache/models/voice/`: Chatterbox Turbo, Qwen3-TTS, Chatterbox
Multilingual. For each: does it load, does `/v1/models` report audio output, does `POST /tts` with
`speaker_ref` (a WAV made from another model's output, 5, 10, 20 and 30 seconds long) return
speech, does `speaker_ref_text` help or is it required, which `lang` values are accepted, is a
long sentence cut short without `n_predict`, and how long does a sentence take. Write the answers
to `notes/recon-clone.md`. The files are in `.cache/models/voice/` on the old machine; on a new
one they must be fetched again (the catalog's `voices` section has the pins).

## Decisions still with the owner

- An Apple Developer membership, for signed macOS builds.
- How new catalogs reach old versions of the app (a minimum-version guard).
- Whether to re-sign the catalog so one licence link changes.
- A policy on third-party re-uploads of models.
