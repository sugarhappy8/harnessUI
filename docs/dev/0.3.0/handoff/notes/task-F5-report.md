# Task F5 report: check free disk space before a download starts

Status: DONE_WITH_CONCERNS

- Worktree: /home/user/hu-r1 (branch wt/r1)
- BASE: 19d50a9127fc784c7522c21f4ad008f6745a2a2d
- HEAD: ff62bfce2226b502d0ebe005c3793827f0fe1fdf
- Commits: one, `19d50a9..ff62bfc` ("Check the free disk space before a download is recorded or resumed, counting only the bytes still to fetch, 1 GiB to spare and the downloads already going on that volume, so a model no longer fills the disk and fails near its end.")
- Files changed: `src-tauri/src/downloads.rs` only (code and its tests). No webview file, no DTO, no other Rust file.

## What the evidence said, checked against the code

- M4's code path is right for chat models: `DownloadManager::start` -> `record_locked` -> `insert_group` -> `spawn_group` had no check; `crates/models/src/download.rs` maps ENOSPC to `DiskFull` only after the fact.
- M4 is wrong on one point: Studio was not unchecked. `studio::local_models::plan_download` (a model's parts), `studio::loras` (a LoRA) and `studio::local_models::download_weight_file` (a weights file) each refuse with `studio_disk_too_small` ("There is not enough free space for this model. It needs X GB; free up space or choose another models folder.") when what they fetch is more than the free space. None of them keeps a margin or counts the other downloads, and the model plan does not subtract a partial file. I left them as they are (not in the brief's files); see Concerns 1.
- The free-space reader did not have to move: the app crate already calls `reverse::diskspace::free_bytes` (studio/local_models.rs, studio/local_cmd.rs). The manager uses the same function.
- The code `disk_full` already exists in `downloads.rs` (a disk that fills during a download), `packs_cmd.rs`, `browser_cmd.rs`, `reverse_cmd.rs`. The webview has no words of its own for it: it shows the backend's message and next step. So the new refusal reuses the code and needs no webview words.

## What I built, per required behaviour

All of it is in `src-tauri/src/downloads.rs`, section "0.3.0 (F5): room on the disk before a download starts".

**1. Refused before the group is recorded.** `record_locked` is the one place every `start` passes (chat model, image file, Studio model, LoRA, weights file, import, set-up change, and a later Voice kind). After `plan_start` has decided and before anything is written, it calls `check_room_for`:
- `Start::New` and `Start::Replace` (a failed download started afresh): checked with the new files; refused, nothing is recorded and the failed group is not forgotten.
- `Start::Resume` (Download asked again for a paused download): checked with the bytes that group has left.
- `Start::Join` (it already runs): nothing to check.

What is compared (`check_room`), per volume the files go to:
`bytes still to fetch + 1 GiB  >  free space - what the downloads that are going still fetch there` -> refused.
- Margin: `const SPACE_MARGIN_BYTES: u64 = 1 << 30` (asserted `== 1_073_741_824` in a test).
- Bytes still to fetch (`bytes_to_fetch`): 0 for a file already there whole with a published SHA-256 (the task checks it and does not fetch it); otherwise size minus the partial file the fetch goes on from (`models::download::resumable_bytes`, so a partial file of another revision counts for nothing, as the downloader discards it). A whole file with no published checksum counts in full, because the downloader fetches it again. For a recorded group's rows, a row the group is done with (`file_done`) counts 0.
- A missing size is 0 in `FileSpec` (`crates/models/src/hf.rs` reads it with `unwrap_or(0)`), so it adds nothing: the check is made with the sum of the known sizes. If even that known sum does not fit, the download is refused (that is a lower bound, not a guess).
- A download with nothing left to fetch is never refused, however full the disk.

The error: code `disk_full`, message `Not enough disk space: this needs <X> and <Y> is free on <place>.`, next step `Free some space, then try again.` (the brief's sentence, split at the message / next step boundary the way every AppError is). Details (behind "Copy details"): the four byte counts.
- `<X>` is the bytes still to fetch plus the 1 GiB margin; `<Y>` is the volume's free space less what the downloads that are going still fetch there. With both defined this way X is always greater than Y when the sentence shows, so it never reads as if it fitted.
- Sizes use the existing Rust formatter `models::fit::gb` (decimal GB, one decimal, "the unit download sizes are shown in"; the webview's `formatBytes` shows the same unit). No new formatter: X is rounded up and Y rounded down to the tenth shown before it is formatted, so the two numbers can never be equal or reversed (test `the_refusal_never_reads_as_if_it_fitted`).
- `<place>`: on Windows the drive (`C:`; a shared folder shows as `\\server\share`). Elsewhere the folder as it is, because the app shortens no path anywhere (the webview's `visiblePath` only makes invisible characters visible): the models folder for a file inside it, else the file's own folder (an image file next to a model added from another disk).

**2. Resume makes the same check.** `ready_to_resume_locked` (behind `download_resume`, for a paused or a failed download, chat or Studio) calls the same `check_room_for` with the bytes the group has left, after the existing refusals and before `requeue`. Refused, the rows stay exactly as they were.

**3. Unreadable free space: starts as today.** `free` returning `None` skips the check for that volume. So does a volume that cannot be identified. Nothing is refused on a guess.

**4. Where it shows.** No webview change was needed: the refusal comes back from the same commands as `already_downloading`, so it shows in the red banner on the repository page (start), in the banner of Models -> Downloads (resume), and wherever Studio shows a start or resume error today. The optional line beside *Download* before the click is left out; see "Left out".

### The fake free-space reader

`downloads.rs` gives its dependencies as arguments to the `_locked` / `_core` functions (`cancel_core(store, models_dir, .., wait, emit)`, `register_gen_model(.., in_use)`). The same here: `record_locked` and `ready_to_resume_locked` take `disk: &Disk<'_>`, a small struct of two readers and the models folder:
- `free: &dyn Fn(&Path) -> Option<u64>` (real: `reverse::diskspace::free_bytes`),
- `volume: &dyn Fn(&Path) -> Option<String>` (real: `volume_of`: on Windows the drive from the path's text, elsewhere the device number of the nearest folder that exists),
- `models_dir` (for the place's name).
`start` and `resume` pass `Disk::system(&models_dir)`. The existing test helpers `record`, `record_group` and `ready_to_resume` pass `Disk::unread()` (nothing readable), so no existing test, here or in Studio's test files, depends on how full the test machine's disk is; the new tests use `record_on` / `ready_to_resume_on` with a fake.

### How several downloads at once are counted

Simple rule: at each check, the bytes still to fetch of every other download **whose task is running** (`self.is_running(group)`) and whose files are on the same volume are taken off the free space. Start and resume both hold the `starting` lock until the new task is in `running`, so two starts one after the other cannot both pass a check only one fits (test `a_download_that_is_going_counts_against_its_volume`).

This is narrower than "recorded and not finished": a paused or failed download counts for nothing until it is resumed, and it is checked itself then. I chose this on purpose; see Concerns 2.

## Tests (test first)

Nine new tests in `downloads::tests`. First run, with the check stubbed (`check_room` returned `Ok(())`, the helpers returned nothing): 6 failed for the stated reasons, 2 passed (behaviour 3 "starts as today" is true of the stub too, and the real volume reader was already in). The ninth test was added after the code.

Failing output (short):
```
test downloads::tests::only_the_bytes_still_to_fetch_must_fit ... FAILED
test downloads::tests::a_download_that_is_going_counts_against_its_volume ... FAILED
test downloads::tests::the_computers_own_disk_is_read ... ok
test downloads::tests::resuming_a_download_checks_the_bytes_it_has_left ... FAILED
test downloads::tests::the_refusal_never_reads_as_if_it_fitted ... FAILED
test downloads::tests::a_disk_that_cannot_be_read_refuses_nothing ... ok
test downloads::tests::the_place_is_named_as_a_person_knows_it ... FAILED
test downloads::tests::a_download_that_will_not_fit_is_refused_before_it_is_recorded ... FAILED
  only_the_bytes...: assertion `left == right` failed: a partial file  left: 3000 right: 2000
  a_download_that_is_going...: called `Result::unwrap_err()` on an `Ok` value: New("dcd77edd-...")
  resuming_a_download...: called `Result::unwrap_err()` on an `Ok` value: ()
  the_refusal_never...: left: "" right: "Not enough disk space: this needs 6.0 GB and 5.9 GB is free on C:."
  the_place_is_named...: left: None right: Some("C:")
  a_download_that_will_not_fit...: called `Result::unwrap_err()` on an `Ok` value: New("88188b5b-...")
test result: FAILED. 2 passed; 6 failed; 0 ignored; 0 measured; 1517 filtered out
```

Passing output (final code):
```
test downloads::tests::each_volume_a_download_writes_to_is_checked_on_its_own ... ok
test downloads::tests::only_the_bytes_still_to_fetch_must_fit ... ok
test downloads::tests::a_download_that_is_going_counts_against_its_volume ... ok
test downloads::tests::a_download_that_will_not_fit_is_refused_before_it_is_recorded ... ok
test downloads::tests::the_computers_own_disk_is_read ... ok
test downloads::tests::the_place_is_named_as_a_person_knows_it ... ok
test downloads::tests::the_refusal_never_reads_as_if_it_fitted ... ok
test downloads::tests::a_disk_that_cannot_be_read_refuses_nothing ... ok
test downloads::tests::resuming_a_download_checks_the_bytes_it_has_left ... ok
test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 1517 filtered out; finished in 0.09s
```

What each test holds:
- `a_download_that_will_not_fit_is_refused_before_it_is_recorded`: 41 GB to fetch, one byte short of 41 GB + 1 GiB -> `disk_full`, the exact message and next step, no row recorded; exactly enough -> recorded.
- `only_the_bytes_still_to_fetch_must_fit`: a whole file, a partial file, a partial file of another revision, a missing size, a whole file with no checksum; a group of three refused one byte short of 2500 bytes + 1 GiB and recorded at exactly that; a download with nothing to fetch on a disk with 0 free is recorded.
- `resuming_a_download_checks_the_bytes_it_has_left`: Resume, Download again on a paused download, Download again on a failed one: all refused with the rows unchanged; Resume passes at exactly the bytes left + 1 GiB.
- `a_disk_that_cannot_be_read_refuses_nothing`: free space unknown, or volume unknown: start and resume as before.
- `a_download_that_is_going_counts_against_its_volume`: the second download is refused and the message shows what the first leaves ("needs 9.1 GB and 9.0 GB is free"); a download to another volume is not held up; paused, the first holds nothing; resumed beside the second, it is refused; once the second has stopped, it goes on.
- `each_volume_a_download_writes_to_is_checked_on_its_own`, `the_place_is_named_as_a_person_knows_it`, `the_refusal_never_reads_as_if_it_fitted`, `the_computers_own_disk_is_read`.

## Checks (all in /home/user/hu-r1, `CARGO_TARGET_DIR=/home/user/harnessUI/target`)

Run on the final code, before the commit:

| Command | Summary line |
|---|---|
| `cargo fmt --all --check` | no output, exit 0 |
| `cargo clippy -p app --all-targets -- -D warnings` | `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 3m 34s`, no warning |
| `cargo test -p app --lib` | `test result: ok. 1525 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 181.24s` |
| `cargo test -p app --lib -- downloads::` (while iterating) | `test result: ok. 55 passed; 0 failed; 0 ignored; 0 measured; 1471 filtered out` |
| `python3 -I scripts/docs_test.py` | `Ran 84 tests in 0.399s` / `OK` |

The full suite was also green on two earlier runs of the same change (1524 and 1525 passed, 0 failed). The one ignored test is `share::proxy::tests::constant_time_compare_does_not_stop_at_the_first_difference` ("timing measurement, run by hand"), ignored before this task too.

The known flaky test did not fail in any run. Webview checks (`npm run lint`, `typecheck`, vitest) were not run: no webview file changed, and no vitest file reads `downloads.rs`.

## Files changed outside the brief's list

None.

## Left out

1. **The line beside *Download* before the click (behaviour 4's optional part): not done, on the chat page or in Studio.** No new IPC command would be needed, but an honest line costs more than a field or two. To agree with the click it needs, for every quant on the page, the bytes still to fetch (each file's destination through `download_destination` with the installed-files list, the partial files, the image file with and without the checkbox) and what the running downloads leave; that is a new block in `hub.rs`'s page builder plus per-quant fields, and the same again for Studio. The cheap version (one "free bytes" field, the webview adding up listed sizes) would contradict the click whenever a file or part of one is already on disk (a common case: the image file left by another quant of the same repository), would go stale while the page stays open, and would round differently from the backend's sentence. Two parts of one screen would then disagree, which the global rules forbid.
2. **Downloads the app resumes by itself at start-up** (`resume_interrupted`) are not checked: they passed the check when they started, and a refusal there has no place to show. If the disk filled meanwhile, they fail as before with "The disk is full."
3. **Docs**: no ARCHITECTURE.md text about the check (not in the brief's files).

## Concerns

1. **Studio has two refusals for one thing now.** Studio's own earlier check (`studio_disk_too_small`, its own words) still runs first; the manager's check then catches what it misses (margin, other downloads, and for a model's plan the partial files) with the new `disk_full` words. Both are true, but they are two wordings. Making Studio's planners defer to the manager's check, or share its words, means touching `studio/local_models.rs`, `studio/loras.rs`, `studio/errors.rs` and tests that pin `studio_disk_too_small`; say if you want it.
2. **"Recorded and not finished" is read as "running".** A paused or failed download does not reserve room. If it did, a download that failed last week would block new ones and the refusal would say "0.0 GB is free" on a disk with 30 GB free, with nothing on screen to explain it; that is also refusing on a guess (it may never be resumed). The invariant asked for still holds, because resume is checked against what is running. If you want paused and failed ones counted too, it is the one condition in `check_room_for` plus one test step.
3. **`<Y> is free` is what is left for this download, not always what the computer shows.** While another download is going, Y is the free space less what that download still fetches (so the sentence stays true to the refusal). The exact figures are in the error's details. If you would rather show the raw free space, the sentence needs a few more words for that case, and the brief's words are fixed.
4. **`<X>` includes the 1 GiB margin**, so it reads up to 1.1 GB above the size the page lists (a 4.9 GB file "needs 6.0 GB"). Without it the sentence could say "needs 4.9 GB and 5.2 GB is free".
5. The test helper `partial` writes the downloader's partial-file format by hand (`<dest>.part` and `<dest>.part.json`), because `models::download` has no test helper for it; a change of that private format would fail `only_the_bytes_still_to_fetch_must_fit` and `resuming_a_download_checks_the_bytes_it_has_left` rather than pass silently.
6. Volumes are told apart by device number (drive letter on Windows). Two volumes that share one pool of space (btrfs subvolumes, APFS volumes in one container) or a volume mounted in a folder on Windows are not seen as one; the free space itself is always read for the right place.
