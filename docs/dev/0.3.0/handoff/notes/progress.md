# SDD ledger — plan: docs/dev/0.3.0/plan.md

BASE main fb3936e (v0.2.2). Branch claude/beautiful-fermi-ewwvks. Lanes: R = /home/user/harnessUI (main branch), W1 = /home/user/hu-w1 (wt/w1), W2 = /home/user/hu-w2 (wt/w2). Builders: Fable; reviewers: Sonnet.

F1 dispatched (W2, builder running) BASE 1d92b09? no: worktrees are at fb3936e; BASE for F1 = fb3936e
F2 dispatched (W1) BASE fb3936e
F4 dispatched (R) BASE 1d92b09
Docs: wt/docs 8cd02e7 (design + full plan). Lane R2 = /home/user/hu-r2 (wt/r2, own target dir) for crates-only Voice tasks V1-V4.
V1 dispatched (R2) BASE 8cd02e7
F1 built: wt/w2 fb3936e..f12e892 (3 commits); review dispatched
F6 dispatched (W2) BASE f12e892
Task F1: complete (commits fb3936e..f12e892 on wt/w2, review clean; minor parked: no double-click guard on Delete while the box is open)
Task C1: built by the controller on wt/c1 (8cd02e7..688f359); needs Sonnet review and the Rust index.html test at integration
Task C1: complete (wt/c1 8cd02e7..dfcaee6, review clean; minors fixed: glow start, comments; still to do at integration: cargo test -p app --lib for the index.html test, and a look at the built page)
F2 built: wt/w1 fb3936e..2c33177 (DONE_WITH_CONCERNS: unload reachable only from loaded chat; brief Not loaded flash after picking); review dispatched
F2 review: approved, 1 Important (flicker after a pick) + minors. Fix round 1 sent to builder a50c22c: switch target in useWaiting, box sentence while a switch waits, Unload <A> item in the not-loaded menu (ruling: keep a way to free memory), shared holdsModel helper.
F6 built: wt/w2 f12e892..7108c6e (DONE_WITH_CONCERNS: store error notice not drawn while Studio shows; Welcome sentence doubled; openChat/newChat drop failures); review dispatched
F6 review: needs fixes (Important: store error hidden while Studio shows). Fix round 1 sent to builder a1160a6: app-level error notice when chat is not shown (App.tsx allowed), Welcome dup sentence, Updates retry on re-read, openChat/newChat failures, focus after keyboard rename/delete.
V1 built: wt/r2 8cd02e7..c4186b1 (DONE_WITH_CONCERNS: brief example vs rule on mid-line names; abbreviations split sentences); review dispatched
V1 review: needs fixes. Fix round 1 sent to builder a9ce580: (A) Name: only at line start [Ruling: brief example was wrong; costs a rewrite of two tests], (B) abbreviations and initials do not end a sentence [Ruling: not in brief; without it Dr. Smith gets a pause and a broken intonation], (C) quadratic unknown-name scan -> HashSet + cap 50 + skip when no names, (D) wav first_chunk checked_add, silence clamp.
Task V1: minor (deferred): data size larger than file (not 0xFFFFFFFF) stays Truncated; EXTENSIBLE WAV refused; short sentences not merged; README/ARCHITECTURE crate lists go to V10.
F4 built: main checkout 1d92b09..19d50a9 (DONE_WITH_CONCERNS: page re-read after Settings closes; mcp_cmd.rs comments; Compare/Installed show gated sentence with no button; flaky studio::manager_tests::quit_and_stop_stops_every_local_run_and_starts_none 1 in 4); review dispatched
Lanes changed: Rust lane moves to /home/user/hu-r1 (wt/r1, from 19d50a9) with CARGO_TARGET_DIR=/home/user/harnessUI/target; main checkout is now the integration checkout and stays clean. W3 = /home/user/hu-w3 (wt/w3 from wt/docs) for Voice web tasks.
W1 dispatched (W3) BASE 8cd02e7
Task F2: fix round 1 built (2c33177..db68ada); scoped re-review dispatched
Task F4: complete (commits 1d92b09..19d50a9 on the work branch, review clean)
Task F4: minor (deferred): focus falls to body after Settings closes on an unread repo page; gated repo read twice; Rust pin test accepts Studio panel names anywhere and scans only .rs; Compare.tsx and Installed.tsx show the gated sentence with no Open Settings button (-> carry into F7's dispatch).
Integration: main checkout b1d1bdc = F4 + merge wt/docs + merge wt/c1 (not pushed yet).
Task F2: fix round 1/5 (4 addressed, 0 open; commits 2c33177..db68ada)
Task F2: complete (commits fb3936e..db68ada on wt/w1, review clean after round 1)
Task F2: minor (deferred): unload menu button is a 16 px dot in the narrowest header (-> carry into C4); a cancelled switch can flash the not-loaded line; second model_busy poll beside the header's.
F3 dispatched (W1) BASE db68ada
Lanes: R3 = /home/user/hu-r3 (wt/r3) for V3, R4 = /home/user/hu-r4 (wt/r4, .cache symlinked) for V2; both from wt/docs 8cd02e7, CARGO_TARGET_DIR=/home/user/hu-r2/target (crate lanes share it; the app lane uses the main target).
V2 dispatched (R4) BASE 8cd02e7
V3 dispatched (R3) BASE 8cd02e7
F6 fix round 1 built (7108c6e..7bbd909); addendum sent to builder a1160a6 before the re-review: Esc in the rename box must not stop the reply (found by the builder). Merge note: App.tsx panes now wrapped in a column -> expect a textual conflict with W1's Voice pane.
Pushed b1d1bdc (F4 + docs + C1) to origin/claude/beautiful-fermi-ewwvks; PR 13 CI running.
V1 fix round 1 built (c4186b1..ab484af); addendum sent to builder a9ce580 before the re-review: dotted-letter abbreviations (U.S., a.m., J.K.) do not end a sentence [Ruling: bias to not splitting; a long piece costs nothing audible, a cut costs a pause].
Lane R5 = /home/user/hu-r5 (wt/r5 from wt/r2 ab484af) for V4, CARGO_TARGET_DIR=/home/user/hu-r2/target.
V4 dispatched (R5) BASE ab484af
V1 fix round 1 + addendum built (c4186b1..34e1528); scoped re-review dispatched
F6 fix round 1 + addendum built (7108c6e..a64fc34); scoped re-review dispatched
Task V1: fix round 1/5 (4 addressed, 0 open; commits c4186b1..34e1528)
Task V1: complete (commits 8cd02e7..34e1528 on wt/r2, review clean after round 1)
Task F6: fix round 1/5 (6 addressed, 0 open; commits 7108c6e..a64fc34)
Task F6: complete (commits f12e892..a64fc34 on wt/w2, review clean after round 1)
Task F6: minor (deferred): a failed delete leaves focus on the neighbour row; double-click rename leaves focus alone; Updates never-loaded Try again can be clicked twice (second read wins).
Integration: main checkout 1c290fc = b1d1bdc + merge a64fc34 (F1, F6) + merge db68ada (F2; conflict in modelChange.test.ts resolved by keeping both describe blocks). Full vitest running before push.
C4 dispatched (W2, ff to 1c290fc) BASE 1c290fc [Ruling: C4 before C2/C3 so the lane is not idle; costs a possible small conflict in ChatView.tsx and a restyle of the Voice sidebar button at integration]
Lane R6 = /home/user/hu-r6 (wt/r6 from 1c290fc), CARGO_TARGET_DIR=/home/user/harnessUI/target, for F8.
F8 dispatched (R6) BASE 1c290fc
Pushed 1c290fc (F1, F2, F4, F6, C1, docs) to origin; local full vitest on the merge still running at push time (lint, typecheck green).
Integration 1c290fc: full vitest 132 files / 1905 passed (local).
V2 built: wt/r4 8cd02e7..8f0a49e (DONE_WITH_CONCERNS: MIT text in Voice's own list; mit.txt is the SPDX template; gguf::read_file on Kokoro backbone takes 18 s -> later tasks use read_prefix; Chatterbox Multilingual judged like Turbo; extra order field); review dispatched
Task V2: complete (commits 8cd02e7..8f0a49e on wt/r4, review clean; controller verified all 8 catalog pins against the real files with sha256, sequence 5)
Task V2: minor (deferred): MIT text lives in Voice's own list until Studio's mit companion row is re-signed; mit.txt is the SPDX template -> any screen that shows it must say "MIT licence text", not the publisher's file (-> W1/W5); Kokoro backbone takes 18 s with gguf::read_file -> V6/V9 must use read_prefix on backbones; Chatterbox Multilingual judged like Turbo -> a pair-level backbone check (llama.classifier_free_guidance) if the clone check says Multilingual fails (-> V6/V9); maintainers must run the local real-file test when the catalog changes (-> V10 docs).
V3 built: wt/r3 8cd02e7..2d301f3 (DONE_WITH_CONCERNS). Ruling: update_voice_clip gains rate (brief defect: rate is only known after the first piece) — sent to builder a7408d7 before review. Accepted: RFC 3339 text timestamps, name_key column, no stored reference path, consent CHECK, ARCHITECTURE paragraph.
V3 with rate fix: wt/r3 8cd02e7..a3e33e2; review dispatched
Task V3: complete (commits 8cd02e7..a3e33e2 on wt/r3, review clean)
Task V3: minor (deferred): store accepts pieces_done > pieces_total and Done without a file (-> V7 guards); row types derive Debug with text/name/consent (-> V5-V8: never log a row); voice_clips limit 0 = all rows; insert_voice_model upsert overwrites voices/default_voice (-> V9 re-add carries them); command layer must format timestamps with {:.3} and trim names; "voice deleted" is computed by comparing voice_ids_json with voices(); src-tauri pinned/tests.rs scan to be confirmed when app builds.
Integration: main checkout 6fb0e40 = 1c290fc + merges of V1 (34e1528), V2 (8f0a49e), V3 (a3e33e2); Rust checks running, not pushed yet.
Ruling: V8 is split so the crate lane is not idle: V8a = crates/voice decode.rs + reference.rs + deps + notices (hu-r2, now); V8b = src-tauri voices.rs + the eight commands (app lane, after V5).
V8a dispatched (R2, wt/r2 ff to 6fb0e40) BASE 6fb0e40
Pushed 6fb0e40 (adds V1, V2, V3) to origin; local Rust check on the merge still running at push time (docs_test OK).
CI on 1c290fc: one Linux run failed in cargo-deny's advisory fetch (HTTP 403 from GitHub, not ours); commented on PR 13.
CI on 6fb0e40: Linux clippy (Rust 1.100.0; local is 1.97.0) failed on crates/voice/src/wav.rs:236,240 (clippy::chunks_exact_to_as_chunks). Controller fixed the two lines in the main checkout (uncommitted until CI's clippy passes locally). Installed toolchain 1.100.0 (minimal + clippy) side by side; running `cargo +1.100.0 clippy -p voice -p models -p store --all-targets` with CARGO_TARGET_DIR=/home/user/clippy-target. RULE from now on: every Rust builder's dispatch names `cargo +1.100.0 clippy` as the lint check (with CARGO_TARGET_DIR=/home/user/clippy-target for crate lanes).
W1 built: wt/w3 8cd02e7..1d3de9a (DONE_WITH_CONCERNS: DownloadGroup lacks voiceModelId; callers must .catch(fail); Use it also saves the default; first run shows while modelId is null; shortcuts dialog got max-h + scroll); review dispatched
Task W1: complete (commits 8cd02e7..1d3de9a on wt/w3, review clean)
Task W1: minor (deferred): text box shown with no model and no Create (-> W2 must fix: owner's rule); reread() silently chooses a model installed while away (-> W2 decide); DownloadGroup lacks voiceModelId in src/lib/types.ts (-> V6/W2 fold in); e2e/preview/README.md lacks the ?voice flags (-> V10); the Voice sidebar button should adopt C4's section-button constant at merge.
Integration: main = d2362ef (as_chunks lint fix) + merge 1d3de9a (W1). Conflicts resolved: App.tsx (Voice pane added inside F6's column), Sidebar.test.tsx (both describe blocks kept), App.notice.test.tsx adapted (VoiceView mocked; real Voice draws its own notice). CI's clippy 1.100 clean on voice, models, store. Local merged Rust tests: models 520, store 176+4, voice 56 passed.
F5 built: wt/r1 19d50a9..ff62bfc (DONE_WITH_CONCERNS: only running downloads reserve space; Studio has its own second check and wording; Y is free minus reservations; no line beside Download; start-up resumes unchecked); review dispatched
W2 dispatched (W3, ff to 7ce0308) BASE 7ce0308
Task F5: complete (commit 19d50a9..ff62bfc on wt/r1, review clean)
Task F5: minor (deferred): Studio's own disk check (studio_disk_too_small) asks for less than the manager's (no 1 GiB margin) and uses another sentence -> follow-up F9 unify; start-up auto-resume is not checked; no line beside Download before the click; pooled volumes (btrfs/APFS) counted apart.
Integration: main merges ff62bfc (F5). hu-r1 fast-forwarded to main for F7.
F7 dispatched (R1) BASE = main head after the F5 merge
Pushed c2ed5fa (lint fix d2362ef, W1 merge, F5 merge) to origin; full vitest on the merge and CI-clippy on the whole workspace still running locally.
Integration c2ed5fa (pre-F5 merge tree for web): full vitest 136 files / 2013 passed (local). Merged Rust: models 520, store 176+4, voice 56, app pinned 13 passed; docs_test 84 OK; fmt clean.
V4 built: wt/r5 ab484af..a8c0520 (DONE_WITH_CONCERNS: default threads made one sentence take 92-415 s on this busy machine vs 0.5-2.2 s with -t 1 -> V5 must choose threads; server::start accepts a speech server unchanged; Windows/macOS unrun; fixed seed in test; CI cache keys change once); review dispatched
Task V4: complete (commits ab484af..a8c0520 on wt/r5, review clean)
Task V4: minor (deferred): fetch script prints CRLF on Windows into GITHUB_ENV (PowerShell does the same; accepted); voice fetch fails the CI step where the old TEST_GGUF fetch skips softly; README names only the old variables (-> V10); V5 must set a thread count for the voice engine (default threads were 100x slower on a saturated machine).
Integration: main merges a8c0520 (V4).
Lanes: removed finished worktrees hu-r3, hu-r4, hu-c1, hu-docs (branches kept). hu-r5 (wt/r5) fast-forwarded to main 5696e42 and becomes the Voice app lane (CARGO_TARGET_DIR=/home/user/harnessUI/target). V5 dispatched (R5) BASE 5696e42
Pushed 5696e42 (adds V4) to origin.
F3 built: wt/w1 db68ada..e357b60 (DONE_WITH_CONCERNS: TaskTab Resume stays active on refusal; backend stores the message before assembling so a late failure reads as refusal and a resend duplicates; box empties when the message appears, not on Enter; new store/drafts.ts); review dispatched
CI's clippy (Rust 1.100.0) on the whole workspace at main c2ed5fa..5696e42: clean (only cargo's unused-dependency warnings, which do not fail CI). Disk 5.3 GB free: watch it; delete hu-r2/target when V8a is done and Chatterbox Multilingual files when the clone check is done.
F3 review: needs fixes. Fix round 1 sent to builder a2503ec: (1) a failure after store_user_message (assemble before `started`) duplicated the message -> webview reload-and-compare by message id [Ruling: webview-only now; a Rust `stored` flag would be cleaner, deferred], (2) TaskTab Resume back to paused on false [file added to the list], (3) empty drafts removed.
Task F3: minor (deferred): no "Sending…" word in the gap (-> C3 may add); `sending` is Composer-wide; pictures line not in a live region; orphan attachment files after a refusal in save_images/save_documents (Rust).
FINDING (build folders): cargo names artifacts the same for every worktree (path hashes are relative to the workspace root) and judges freshness by mtime only, so lanes sharing a target dir can run each other's binary when they have not edited since the other's build. RULE: before every cargo run whose result matters, `touch src-tauri/src/lib.rs src-tauri/build.rs crates/*/src/lib.rs` in that worktree. Sent to F7 (a069ed3), F8 (a568d9f), V5 (aeaed95). The controller's integration runs do the same. The earlier integration check of app `pinned` tests may have run another lane's binary: re-run with touch (CI is the backstop).
Integration 5696e42 with forced rebuild (touch rule): cargo test -p app --lib 1525 passed, 0 failed, 1 ignored; llama_voice (real server, Soprano) 2 passed.
HANDOFF (owner: usage about to run out): docs/dev/0.3.0/handoff/ committed to the work branch: HANDOFF.md, notes/ (this ledger, briefs, reports, recon, contract), lanes/*.patch (each lane's committed + uncommitted work at ~03:05 UTC). Delete the folder before merge.
STOP 03:15 UTC: weekly usage limit hit; all eight agents (F3 fix a2503ec, F7 a069ed3, F8 a568d9f, C4 ab5ab12, W2 a194c24, V5 aeaed95, V8a a7bf483, clone check ad7a4e1) failed mid-task with HTTP 429. Limit reset 05:00 UTC. CI on 6999a83: no failed or running check suite (GitHub event 04:38 UTC).
05:25 UTC: lane patches refreshed and HANDOFF.md updated with where each builder stopped. No builder resumed: the owner's "use all of my usage" covered only the window before the reset; asked the owner how much of the new allowance to spend.
06:10 UTC: owner said "Pick up where u left off" (the usage question was closed unanswered). The machine had restarted (worktrees, scratch notes, models, build folders and saved agent conversations all intact; no leftover processes). All eight agents resumed by message: F3 fix (a2503ec), F8 (a568d9f), F7 (a069ed3), V5 (aeaed95), V8a (a7bf483), W2 (a194c24), C4 (ab5ab12), clone check (ad7a4e1). Re-subscribed to PR 13.
F3 fix round 1 built (e357b60..b6e5771); scoped re-review dispatched
Task F3: fix round 1/5 (3 addressed, 0 open; commits e357b60..b6e5771)
Task F3: complete (commits db68ada..b6e5771 on wt/w1, review clean after round 1; the Rust `regenerate` was read by the reviewer: given the stored user message's id it answers that message without storing a copy)
Task F3: minor (deferred): the "saved without a reply" notice is memory-only (after a window reload only Edit and resend is offered, which stores a sibling version); a failed Regenerate now puts the notice back; needs one check in the real app (X1).
Integration: main merges b6e5771 (F3); conflict in words.test.ts resolved by keeping both describe blocks; lint, typecheck clean.
CLONE CHECK DONE (recon-clone.md, partly): cloning works with Chatterbox Turbo, Qwen3-TTS and Chatterbox Multilingual at b12774 with the app's flags and -np 1. Facts for later tasks:
 - FAMILIES: chatterbox and qwen3tts_gen become tried=true (-> V7 flips them).
 - Reference: at least 5 s (Turbo runs away to the frame limit with 1-3 s); cost of a request grows with the reference's length (about 0.5 s per second on the loaded machine) -> Ruling: MAX_REFERENCE_SECONDS 15 (was 20), new MIN_REFERENCE_SECONDS 5 (-> V8a/V8b).
 - Long text is cut silently at 512 frames by default (Chatterbox 25 Hz = 20.48 s, Qwen 12.5 Hz = 40.96 s); n_predict raises it (1500 accepted) -> Ruling: V7 passes n_predict sized from the piece's length and the family's frame rate, and notes a piece that ends at the cap.
 - speaker_ref_text does nothing with the catalog's Qwen mmproj (no reference encoder) -> do not send it; W3 shows no transcript box in 0.3.0.
 - lang: Qwen accepts only zh en de it pt es ja ko fr ru (anything else is HTTP 500); Chatterbox Turbo ignores it; Multilingual takes codes -> send lang only when the model's own `languages` lists the voice's language.
 - Built-in voices: Chatterbox has ["default"]; Qwen has none and picks a random voice per seed without a reference -> W2/V7: a model with no voices of its own needs one of the person's voices (or an honest "the model picks a voice" choice).
 - Memory: Qwen3-TTS (1.48 GB of files) used 4.3-4.8 GB after requests; Turbo (1.04 GB) 2.3 GB -> Ruling: placement estimate = files x 3 + 512 MiB (design said x 1.25) (-> V5, design 6.2).
 - Cancel = close the connection (slot frees in about a second; during the reference's encoding only when that ends). Two requests queue. Same seed gives the same bytes.
 - Speed on the loaded 4-core machine: about 5 times slower than real time when cloning (Turbo, Qwen), Multilingual slower. Not measured on a quiet machine.
Deleted the Chatterbox Multilingual pair from .cache (1.15 GB) to free disk.
