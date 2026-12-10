# Nothing lost: the rest of the database recovery, back up and restore, and undo file changes

Added to release 0.5.0. Written by critical-builder (T4) as design notes and a task plan; no
product code. Items:

| Item | Kit sub-tasks | Kit release | Built here |
|---|---|---|---|
| A1 step 2 | A1.4-A1.7 | 0.8.0 | yes, as A1.5a, A1.5b, A1.5c, A1.6, A1.7, A1.8 |
| C2 step 2 | C2.4-C2.7 | 0.8.0 | yes, as C2.5a-C2.5g, C2.6, C2.7 |
| B8 | B8.1-B8.3, B8.4 | 0.8.0; the kit lists B8.4 under "Later" | yes, as B8.1-B8.5 |

This page is the one design page the kit asks A1.4 (copy and check) and C2.4 (restore) to write
together; the kit calls it `docs/dev/<version>/a1-backup-design.md`. There is no separate A1.4 or
C2.4 task: this page is their output. Step 1 of both items is in docs/dev/0.5.0/design.md,
"Part 1 - fixes", section "A1. The app never opens when the chat database can't be opened
(step 1)" (A1.1 copy before an upgrade, A1.2 start-up box), and "Part 3 - export and small safe
items", section "C2 step 1. Export a chat". Its owner decisions are in design.md, "Owner
decisions" (OD-5).

Line numbers below are from branch claude/0.5.0 at commit 18d896e.

---

## 0. Rules for every task on this page

- **Throwaway folders only.** Tests use `tempfile::TempDir`. Never the installed app's data folder
  (on this Mac `~/Library/Application Support/io.github.sugarhappy8.harnessui`, on the PC
  `%LOCALAPPDATA%\io.github.sugarhappy8.harnessui`) and never `~/harnessUI`. The dev app uses the
  same identifier (src-tauri/tauri.conf.json:5) and so the same data folder, so on this Mac no task
  starts the app. Every check in the real app is the owner's and is listed per item.
- **No schema step.** New state goes into the key-value settings table
  (crates/store/src/schema.rs:250-254), into files in the data folder, or into Undo's list as an
  optional field (its VERSION stays 1). C2.5f changes one attribute in schema.rs (A1.1's test
  helper `Migrations::first` stops being test-only); it adds no step and edits no step. If a
  builder finds a step is needed after all, stop and ask the main session; it would take the next
  free number at the end of MIGRATIONS at build time and be T4.
- **New commands** go in every place: the handler with `crate::commands::only_main_window` as its
  first line, src-tauri/commands.list, src-tauri/capabilities/main.json (`allow-<name-with-dashes>`),
  `generate_handler!` in src-tauri/src/lib.rs, src/lib/ipc.ts, src/lib/types.ts, a case in
  src/lib/ipc.test.ts, a case in e2e/preview/mock/ipc.ts. None of them belongs to the voice or
  connect areas, so no contract.json changes. Each gets a test shaped like
  `checkpoints::tests::undo_reply_changes_is_for_the_main_window_only`
  (src-tauri/src/checkpoints.rs:94-115), and `commands::tests::commands_list_matches_capabilities`
  (src-tauri/src/commands.rs:141-181) keeps passing.
- **Words** for the window go in src/lib/words.ts in a block named `[0.5.0 <task id>]`, never
  "Ctrl+". The start-up box has no window, so its words are Rust constants in
  src-tauri/src/startup_failure.rs, as A1.2's are. Rust error sentences stay in Rust; the window
  turns stable error codes into its own words.
- **Events** go to the main window only.
- **Logs** never hold a key, a chat's text, a file's content or a path that holds the home
  folder's name, except where existing log lines already do. The panic line is scrubbed (3.7).
- **Files a person picks** come from a system dialog opened in Rust and are checked with
  `artifacts::export_target` (src-tauri/src/artifacts.rs:630-665). No path to read, write or
  replace ever comes from the webview.
- **No child program** is started by anything here.
- **A backup is untrusted input.** Everything read from a backup is treated as written by
  someone else: its names, its manifest, its database file (schema and rows) and the paths and
  ids in its rows. Section 4.7 says what is checked and what is rebuilt.

---

## 1. Threats and failures

None of these features listens on the network or connects anywhere, so an attacker on the same
network gains nothing new. The attacker that matters is a **crafted file**: a "backup" someone
sends, a zip changed on purpose, or a file the model writes. The failures that matter are a
**crash halfway** and an **older app** meeting the new files.

| # | What could go wrong | Answer | Test (task) |
|---|---|---|---|
| T1 | A backup's names leave the folder: `..`, absolute, drive letter, backslash, NUL, Windows reserved names (CON, NUL...), the same name twice or twice ignoring letter case, link or folder entries | The whole file is refused before anything is written (4.3) | `inspect_refuses_paths_that_leave_the_folder`, `duplicate_and_case_twin_names_are_refused`, `link_and_folder_entries_are_refused`, `windows_reserved_names_are_refused` (C2.5a) |
| T2 | A zip bomb or a lying size | Declared sizes are summed against free space first; each entry is counted while written and stops one byte past its declared size; at most 100,000 entries, 4 GiB each, manifest 1 MiB | `an_entry_longer_than_declared_is_refused`, `too_many_entries_are_refused` (C2.5a, C2.5d), `stage_refuses_when_space_is_short` (C2.5d) |
| T3 | A damaged backup | SHA-256 of every file checked while unpacking; any difference and nothing changes. Honest limit: hashes catch damage, not a forgery; there is no signature (nothing to sign with, offline and without an account). T4-T8 and T32-T39 are the answer to a forgery | `stage_refuses_a_file_whose_hash_differs` (C2.5d) |
| T4 | A backup that runs a program at the next start: every enabled MCP server is started at start whatever `acknowledged_at` says (src-tauri/src/toolset.rs:424-457, called at src-tauri/src/lib.rs:673) | A restored server that is not identical (same name and `json(config)`) to one on this computer comes back off and unacknowledged; an identical one is this computer's own row, as it is here | `restored_servers_not_identical_come_back_off`, `an_identical_server_keeps_this_computers_state` (C2.5c) |
| T5 | A backup that lets the model do more: the default approval mode (src-tauri/src/approvals.rs:39-46), terminal pass-through (src-tauri/src/toolset.rs:191), approved folders (crates/store/src/schema.rs:240-248), "allow any arguments" and the other tool preferences (schema.rs:222-230) | Settings come from the backup only for the three restore keys, each value checked (4.7c); approved folders only where this computer approves the same path at the same or a wider scope; tool preferences only from this computer, and only for identical servers | `settings_take_only_plain_preferences_from_the_backup`, `approved_folders_keep_only_paths_approved_here`, `restored_tool_prefs_never_widen_an_identical_servers_powers` (C2.5c), `only_the_restore_keys_with_good_values_pass` (C2.5g) |
| T6 | A backup that sends data off the computer: Hugging Face address `hfEndpoint` (src-tauri/src/hub.rs:39), hosts given the git token `gitTokenHosts` (src-tauri/src/git_cmd.rs:14), sharing with other apps (src-tauri/src/lib.rs:656), download rows whose url and destination are resumed at start (src-tauri/src/downloads.rs:2264-2292) | All settings outside the restore keys, and the download, model and skill tables, stay as on this computer | `restored_downloads_and_model_lists_are_this_computers` (C2.5c) |
| T7 | A saved key sent to another host: keys are stored by provider id (src-tauri/src/providers.rs:28-30) and read by id (providers.rs:291-303) | A key stays only where the provider keeps its id and address after the restore; the others are removed when the restore is applied; the provider id counter never goes back | `key_plan_keeps_a_key_only_for_the_same_id_and_address` (C2.5d), `sequences_never_go_back` (C2.5c), `apply_clears_only_the_planned_keys` (C2.5e) |
| T8 | A restored cloud Studio run resumes and spends money: Studio resumes live runs at start (src-tauri/src/studio/manager.rs:893-919) | Live runs in the backup become `interrupted` | `restored_live_runs_are_interrupted` (C2.5f) |
| T9 | A crash or power cut halfway through a restore | Staging fills `restore-pending.partial-<time>`, writes `READY` last and renames the folder; an unfinished staging folder is removed at start; applying keeps a journal (`APPLYING`) rewritten whole after each step; each planned file's state is read from the disk; a copy across disks goes through a `.partial-<stamp>` name | `pending_restore_without_ready_is_deleted_not_applied`, `apply_after_a_crash_halfway_finishes`, `a_cut_cross_disk_copy_is_redone` (C2.5e), `stage_writes_ready_last_and_renames_the_folder` (C2.5d) |
| T10 | The old database's log replayed into the new one: app.db runs in WAL mode (crates/store/src/actor.rs:159-175), so `app.db-wal` and `app.db-shm` sit beside it | Every move of a database aside moves its `-wal` and `-shm` with it, before anything takes its place | `move_aside_moves_the_wal_and_shm_files` (A1.5a), `recovery_moves_the_wal_files_aside` (A1.5b), `apply_keeps_the_old_db_as_before_restore` (C2.5e) |
| T11 | Files deleted after the database is replaced: start-up sweeps remove clip files no row names (src-tauri/src/voice/clips.rs:1462), voice folders no row owns (src-tauri/src/voice/voices.rs:1101), Studio's added pictures no run uses (src-tauri/src/studio/manager.rs:1160-1191) | After any replacement the sweeps move such files into `set-aside-<time>` folders instead (3.5) | `unowned_clip_files_are_moved_aside_after_a_replacement` and the others of A1.5c |
| T12 | Undo acting on another chat's list: Undo copies live in folders named by chat id and are found by message id (crates/tools/src/checkpoint.rs:517-527); a replaced database counts ids again from its own numbers | `checkpoints/` is set aside on every replacement; chat, message and provider counters never go back after a restore | `apply_sets_aside_checkpoints_and_writes_the_marker` (C2.5e), `recovery_sets_aside_checkpoints_and_writes_the_marker_first` (A1.5b), `sequences_never_go_back` (C2.5c) |
| T13 | Starting from a copy loses the file it replaces | `app.db` becomes `app.db.damaged-<time>` first; the copy is copied, never moved; a journal finishes the steps after a crash | `use_copy_keeps_the_damaged_file_and_the_copy`, `a_crash_halfway_through_a_recovery_finishes_at_the_next_start` (A1.5b) |
| T14 | A restore loses the current data | The current database is kept as `app.db.before-restore-<YYYYMMDD-HHMMSS>` and never removed by the app; files already in the Voice, attachments and gallery folders are never overwritten; once the database is swapped the pending folder is never deleted while it holds a file not placed | `apply_keeps_the_old_db_as_before_restore`, `apply_never_overwrites_a_file_already_there`, `files_that_cannot_be_placed_are_kept_in_a_leftover_folder` (C2.5e) |
| T15 | The keychain cannot be reached while applying | Stop before the database is swapped; the current one stays; a notice says so | `a_keychain_failure_stops_the_apply_and_keeps_the_current_db` (C2.5e) |
| T16 | An older app meets the new files | Daily copies are plain SQLite files of the same schema; a restored database is at the newest schema, which an older app refuses with A1.2's "too new" box; older apps ignore `backups/`, `restore-pending/`, `replaced.json`, `start-notices.json`, `last-crash` (a pending restore applies when the new app starts again); Undo's list gains an optional field that older apps ignore (Entry derives Deserialize without `deny_unknown_fields`, checkpoint.rs:58-67) and drop when they rewrite the list | `a_list_saved_without_redo_copies_still_loads_and_undoes`, `an_unknown_field_in_a_list_is_ignored` (B8.2) |
| T17 | A panic message puts private text in the logs | Scrubbed like the webview's crash summary (src/lib/crash.ts:17-30), cut to 300 characters; never in the marker | `scrub_removes_paths_addresses_keys_and_long_quotes`, `the_marker_never_holds_the_message` (A1.6) |
| T18 | A false "quit unexpectedly": panics that are caught (the store's actor, crates/store/src/actor.rs:85-106, and tokio tasks) also run the hook; worker processes of the same program could too | The marker is removed at a clean exit; the hook is installed only in setup | `a_caught_panic_leaves_no_marker_after_a_clean_exit`, `the_hook_is_installed_only_in_setup` (A1.6) |
| T19 | The webview chooses which file is read, written or restored | System dialogs open in Rust, as `export_audit` does (src-tauri/src/permissions.rs:316-320); restore takes a token from inspect, one at a time, valid 10 minutes | `backup_restore_refuses_an_unknown_or_old_token` (C2.5d); each command main-window only |
| T20 | Work in progress is lost by a restore | Refused while a reply is written (as Undo refuses, src-tauri/src/checkpoints.rs:68-72), Studio has live runs, a clip is being made, a download runs, or another backup or restore runs | `stage_refuses_while_work_runs` (C2.5d) |
| T21 | Redo writes over the person's newer edit | Only where the file is exactly as Undo left it; a link at the file's place is refused | `redo_leaves_a_file_changed_after_the_undo`, `redo_refuses_a_link_where_the_file_was` (B8.2) |
| T22 | A changed redo copy is written back | Its SHA-256 must equal the record's and the reply's own hash; the turn folder is inside the app's data folder, which tools cannot reach (src-tauri/src/permissions.rs:130-152) | `a_redo_copy_with_a_wrong_hash_is_not_written` (B8.2) |
| T23 | Redo races a running reply | Refused while a reply runs; the checkpoint lock (checkpoint.rs:290-292) keeps Undo and Redo one at a time | `a_reply_that_is_still_running_cannot_be_redone`, `redo_is_refused_while_a_reply_is_written` (B8.2) |
| T24 | View changes reads a file the webview names | Only a path in that reply's own list | `diff_refuses_a_path_the_reply_did_not_change` (B8.4) |
| T25 | A crash halfway through an Undo that keeps redo copies | The redo copy is written before the person's file changes; if the list is not saved, the next Undo or Redo finds the file not as recorded and leaves it, as today. No new test: this is today's behaviour, unchanged | by design |
| T26 | The daily copy slows the app or blocks writes | A second, read-only connection on a blocking thread (a WAL reader does not block the writer), once a day, skipped under the free-space rule | `the_db_copy_is_consistent_while_writes_happen` (A1.5a) |
| T27 | A full disk reported as damage | Only SQLite's "corrupt" and "not a database" codes and a failed quick check count as damage; anything else is one log line | `a_full_disk_is_not_reported_as_damage`, `is_damaged_only_for_corruption` (A1.5a) |
| T28 | A backup holding keys | Keys stay in the keychain and are never read for a backup | `backup_leaves_out_models_secrets_and_the_library_index` (C2.5b) |
| T29 | A half-written backup with the real name | Written as `<name>.partial-<pid>` beside the target, then renamed | `a_failed_backup_leaves_no_file` (C2.5b) |
| T30 | A backup from Windows restored on a Mac, or back | Attachment and gallery paths are split on both `/` and `\` when they are moved to this computer's folders | `attachments_from_a_windows_backup_are_repointed`, `gallery_paths_from_a_windows_backup_are_repointed` (C2.5f) |
| T31 | Redo follows a folder in the path that was swapped for a link | Not a new power: whoever can swap a folder in the person's own folders for a link can already write the file there; Undo has the same property today. Written reason, no test | by design |
| T32 | A forged database inside the backup: extra or changed triggers, views, tables, indexes or columns; a table swapped for a view or a virtual table; the audit trigger removed. A trigger would run on the person's own writes after the restore, and a view or virtual table runs code from the file when it is read | The restored file is never the backup's file: a clean database is built from this app's own schema steps up to the backup's version; the backup's list of objects must match it exactly or the backup is refused as broken; only rows are copied, with explicit column lists, from regular tables; the backup's schema text, views, virtual tables and their shadow tables are never read or run (`trusted_schema` off, defensive mode) (4.7a) | `a_backup_with_an_extra_trigger_is_refused`, `a_backup_with_an_extra_view_is_refused`, `a_backup_with_an_extra_table_is_refused`, `an_extra_index_is_refused`, `an_extra_column_is_refused`, `a_table_swapped_for_a_view_or_virtual_table_is_refused`, `a_backup_whose_audit_trigger_was_removed_is_refused`, `a_changed_trigger_body_never_reaches_the_restored_file`, `the_restored_files_schema_is_exactly_a_fresh_databases` (C2.5f) |
| T33 | A restored attachment row points at any file on this computer: `load_bytes` reads `bytes_path` with no folder check (src-tauri/src/attachments.rs:1546-1561) and pictures go to the model through `load_base64` (:1529) | Every restored row's `bytes_path` is rewritten: to this computer's attachments folder plus the app's own file name when the old path ends in that name (64 hex of the row's SHA-256 and a known type), else to a name inside that folder that cannot exist, so today's "no longer on disk" shows | `a_forged_attachment_path_is_pointed_into_the_attachments_folder`, `an_attachment_whose_file_is_not_in_the_backup_is_still_repointed`, `attachments_from_a_windows_backup_are_repointed` (C2.5f) |
| T34 | A restored Studio result points at any file, or its id walks out of the gallery: results are read and shown (src-tauri/src/studio/commands.rs:525-549), sent to a chat or a prompt (src-tauri/src/studio/actions.rs:267-299), and deleted with their thumbnail and the run's record file, paths built from the ids (src-tauri/src/studio/gallery.rs:588-604, :439-446) | Run and result ids must be UUIDs or the backup is refused; a result or thumbnail path not under this computer's gallery folders (or the backup's gallery when it is restored) becomes `<gallery>/.missing/<result id>` with no thumbnail | `a_run_or_output_id_that_is_not_a_uuid_is_refused`, `restored_output_paths_never_point_outside_the_gallery`, `gallery_paths_from_a_windows_backup_are_repointed` (C2.5f) |
| T35 | A file in the backup named by another file's hash: attachments and Studio's added pictures keep a file already under a hash name (`write_new` keeps a file of the same length, src-tauri/src/attachments.rs:873-875, :907-909; `add_ref`, src-tauri/src/studio/gallery.rs:531-547), so a forged file under the hash of a common picture would stand in for the person's next identical attachment | An attachment's or added picture's name must equal its SHA-256: against the manifest when the backup is read, against the bytes while unpacking; the backup writer leaves out a file that does not match, so a person's own backup is never refused for it | `an_attachment_whose_name_is_not_its_hash_is_refused`, `an_added_picture_whose_name_is_not_its_hash_is_refused` (C2.5a), `unpacking_refuses_an_attachment_whose_bytes_are_not_its_name` (C2.5d), `a_file_whose_content_does_not_match_its_name_is_left_out` (C2.5b) |
| T36 | A restored tool server reads another server's saved secret: a `${secret:NAME}` placeholder is filled from the keychain when a server starts (crates/mcp-host/src/secrets.rs:72-104, used by crates/mcp-host/src/stdio.rs:117-121 and http.rs:72-89); a pasted config may not hold one for this reason (src-tauri/src/mcp_cmd.rs:396-413) | A restored server that is not identical to one here loses every placeholder: it comes back without saved secrets and is listed, so the person adds it again with its keys; identical servers are this computer's own rows | `restored_server_configs_go_through_the_secret_rule` (C2.5c), `strip_secrets_leaves_no_placeholder_anywhere` (C2.5g), `restored_server_cannot_read_another_servers_secret` (C2.5d) |
| T37 | The person's messages go to an address the backup chose: a restored chat's cloud model is reached through the provider row with that id (src-tauri/src/chat.rs:861-868, src-tauri/src/providers.rs:291-303), and no request is refused for the provider's `enabled` flag | Every restored provider whose id is new here or whose address differs is listed after the restart by name and address (scheme, host and port), and its key is removed (T7) | `a_new_provider_address_is_reported` (C2.5c), `the_plan_holds_every_report_list` (C2.5d), `apply_writes_the_restored_notice` (C2.5e), `it("shows the restored notice with its details")` (A1.7) |
| T38 | A backup steers every chat, the person's new ones too: the default instructions (`defaultSystemPrompt`), the step limits (`stepsPerTurn`, `sameCallLimit`) and instructions pinned for every chat (`pinned_instructions.chat_id` NULL, schema.rs:321-327) | They stay as on this computer; only the three restore keys come back (T5) | `only_the_restore_keys_with_good_values_pass`, `restore_keys_are_on_the_plain_list` (C2.5g), `every_chat_pinned_instructions_stay_as_here` (C2.5c) |
| T39 | A restored page runs its scripts: an HTML or Markdown artifact runs scripts unless its version carries the outside mark (src-tauri/src/artifacts/protocol.rs:279-293, schema.rs:280-283) | Every restored version gets the mark, so its scripts wait until the person allows them | `restored_pages_run_no_script_until_allowed` (C2.5f) |
| T40 | A restore lowers today's Studio spending or jams the daily limit: spending sums the runs made since the day started (src-tauri/src/studio/spend.rs:162-193), and deleting a run never lowers it (crates/store/src/creations.rs:10-19) | This computer's runs from today stay as spending stubs, and a run in both files keeps the larger amounts; a restored run dated after now gets now, and a negative or non-finite amount becomes unknown | `todays_runs_on_this_computer_stay_as_spending_stubs` (C2.5c), `restored_runs_never_lower_or_jam_todays_spending` (C2.5f) |
| T41 | Damage reported as something else, or the reverse: corruption can surface while the schema steps run | `StoreError::is_damaged` counts SQLite's corrupt and not-a-database codes wherever they surface, also inside a schema step; a newer file or a failing step on a healthy file keeps A1.2's boxes | `is_damaged_only_for_corruption` (A1.5a), `corruption_found_during_a_schema_step_is_damaged`, `a_locked_or_too_new_file_is_not_damaged` (A1.5b) |
| T42 | Another window opens the logs folder: `open_logs_folder` has no main-window check (src-tauri/src/logging.rs:66-77), and A1.7's notices add callers | A1.6 adds the check | `open_logs_folder_is_for_the_main_window_only` (A1.6) |

---

## 2. Owner decisions

| OD | Question | Options | Safe default built | Tasks |
|---|---|---|---|---|
| OD-5 | How many copies of the chat database | the defaults, or other numbers | 2 newest copies before an upgrade (A1.1, already planned); 3 newest daily copies; no copy when free space is under twice app.db's size; copies made by a recovery or a restore (`app.db.damaged-*`, `app.db.before-restore-*`) are never removed by the app | A1.5a, A1.5b, C2.5e, A1.8 |
| OD-32 | The backup's note; Studio's gallery in backups | the default wording or the owner's; gallery left out or included by default | the default note wording written in the kit's C2 table (Owner decision (1), build-kit/sections/C1-big-features.md), and the gallery left out unless the person ticks the box, which starts off every time | C2.5b, C2.6, C2.7 |

New questions this design raises. They are not in build-kit/sections/F-owner.md, which numbers
new questions when they are acted on, so they carry local labels here. None bends an app rule;
each default is the safer choice and is what gets built.

| Label | Question | Options | Safe default built | Tasks |
|---|---|---|---|---|
| BU-1 | What a restore brings back | (a) everything as it was in the backup; (b) chats with their files and pages, voices and clips, Studio history, providers, and two plain preferences (the cloud context size and the notifications switch), with tool servers back off and without saved secrets unless identical to one here, approved folders only where approved here at the same or a wider scope, restored pages waiting until their scripts are allowed, and instructions for every chat, every other setting, the model lists, downloads and skills as on this computer | (b) | C2.5c, C2.5f, C2.5g, C2.5d, C2.6, C2.7 |
| BU-2 | Files the replaced database no longer names (voices, clips, pictures added to Studio prompts, Undo copies) | (a) delete them as the sweeps do today; (b) move them to `set-aside-<time>` folders | (b); set-aside Undo copies are removed after 30 days, voice and picture folders never | A1.5c, A1.8 |
| BU-3 | Attached files in backups (the kit left them out) | (a) leave out; (b) include | (b), or a restored chat loses its pictures and documents | C2.5b, C2.7 |
| BU-4 | Saved keys that would follow a restored entry to a different place: a provider's key when that provider's address in the backup differs, and a tool server's saved secrets when that server in the backup differs from this computer's | (a) keep them; (b) remove the provider's key and leave the server without its secrets; the person adds them again | (b) | C2.5c, C2.5g, C2.5d, C2.5e, C2.7 |

---

## 3. A1 step 2: daily copies, starting from a copy, the panic hook and the crash notice

### 3.1 What the person gets

- Once a day harnessUI quietly copies the file that holds the chats, checks the copy, and keeps the
  newest three.
- When that file is damaged at start, a box offers to start from the newest good copy, or with no
  chats, and keeps the damaged file either way.
- If the app quit because of an error in its own code, a bar at the next start says so and opens the
  logs folder.
- After a recovery or a restore, nothing the database stops naming is deleted: voices, clips,
  pictures and Undo copies are moved aside.

### 3.2 Today

- The store opens in setup with `?` (src-tauri/src/lib.rs:446-453); the keychain handle is made
  just after (:454-455). A1.2 (planned in 0.5.0, unmerged) turns a failed open into a system box
  with Try again, Open logs folder and Quit.
- `configure` sets WAL mode and runs the migrations (crates/store/src/actor.rs:159-175, migrations
  at :173). A1.1 (planned, unmerged) copies the file before an upgrade on the store's own
  connection. Nothing copies the database while the app runs, and nothing runs a quick check.
- A SQLite error reaches the caller as `StoreError::Sqlite` or inside `StoreError::Migration`
  (crates/store/src/error.rs:8-15, :69-72), where `MigrationError::Sqlite` holds it directly and
  `MigrationError::Step` keeps it as `source` (crates/store/src/schema.rs:666-680). Nothing tells
  corruption apart from other errors today.
- Start-up sweeps remove what no row names: clip files (src-tauri/src/voice/clips.rs:1462, started
  at src-tauri/src/lib.rs:541), voice folders (src-tauri/src/voice/voices.rs:1101, lib.rs:544),
  Studio's added pictures (src-tauri/src/studio/manager.rs:1160-1191, from `resume_interrupted`
  at :893-901, started at lib.rs:713) and Undo copies of chats that are gone
  (crates/tools/src/checkpoint.rs:592-613, started at lib.rs:584-606).
- `logging::init` (src-tauri/src/logging.rs:20-62) sets up daily log files; there is no panic hook
  anywhere in src-tauri or crates. `open_logs_folder` (logging.rs:66-77) has no
  `only_main_window` check; the window calls it from Settings (src/components/SettingsDialog.tsx:659)
  through `ipc.openLogsFolder` (src/lib/ipc.ts:214).
- The store's actor catches panics (crates/store/src/actor.rs:85-106).
- The window's app-wide notices are in src/components/AppNotices.tsx:13-62 (the stop-hotkey bar)
  with tests in src/components/AppNotices.test.tsx.
- The run handler's clean exit is `RunEvent::Exit` (src-tauri/src/lib.rs:761-805). Tauri's
  `restart()` from a thread other than the main one goes through that exit
  (tauri-2.12.5/src/app.rs:606-630).
- Free disk space: `reverse::diskspace::free_bytes` (crates/reverse/src/diskspace.rs:19).

### 3.3 The copy routine, damage, and daily copies (A1.5a)

One routine copies a live database for every purpose that needs it (daily copies, backups):
`crates/store/src/copy.rs` (new), exported from crates/store/src/lib.rs.

```rust
pub struct CopyInfo { pub user_version: u32, pub bytes: u64 }
pub enum CopyError { Damaged(String), Io(std::io::Error), Sqlite(rusqlite::Error) }
pub fn copy_database(src: &Path, dest: &Path) -> Result<CopyInfo, CopyError>;
pub fn inspect_copy(path: &Path) -> Result<CopyInfo, CopyError>;
pub fn move_db_aside(db: &Path, new_name: &str) -> std::io::Result<()>;
pub enum CopyKind { Daily, BeforeUpgrade, BeforeRestore }
pub struct CopyCandidate { pub path: PathBuf, pub made: jiff::Timestamp, pub kind: CopyKind }
pub fn find_copies(data_dir: &Path, db_name: &str) -> Vec<CopyCandidate>;
```

- `copy_database` opens `src` read-only (`OpenFlags::SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_URI |
  SQLITE_OPEN_NO_MUTEX`, busy timeout 5 s) on the calling thread, removes a stale
  `<dest>.partial`, runs `VACUUM INTO` the partial, opens the partial read-only, requires
  `PRAGMA quick_check` to answer exactly `ok`, reads `user_version`, syncs the file, renames it to
  `dest` and syncs the folder where the platform allows. Any failure removes the partial. SQLite's
  `DatabaseCorrupt` and `NotADatabase` codes and a failed quick check are `Damaged`; everything
  else is `Io` or `Sqlite`. If the bundled SQLite refuses `VACUUM INTO` on a read-only
  connection, the builder opens it read-write with `PRAGMA query_only = ON` and says so.
- `inspect_copy` opens read-only, runs the quick check and reads `user_version`.
- `move_db_aside` renames `db`, `db-wal` and `db-shm` to `new_name`, `new_name-wal`,
  `new_name-shm`, in that order, each only when present and its target absent (so a second call
  finishes a first one cut short).
- `find_copies` lists `backups/app-YYYY-MM-DD.db` (Daily, date from the name),
  `app.db.before-restore-*` (BeforeRestore) and other `app.db.before-*` (BeforeUpgrade, A1.1's),
  by modified time; never `.partial` files or `app.db.damaged-*`; newest first.
- A1.1's copy before an upgrade may call the same partial-then-rename helper; A1.1's tests stay as
  they are.

Damage, in crates/store/src/error.rs: `StoreError::is_damaged(&self) -> bool` is true when the
SQLite code is `NotADatabase` or `DatabaseCorrupt`, whether the error is `StoreError::Sqlite` or a
`StoreError::Migration` holding `MigrationError::Sqlite` or `MigrationError::Step { source, .. }`.
It is false for `TooNew`, `ForeignKeys`, a step that fails for any other reason, I/O and a full
disk. `copy.rs` uses the same code test, and A1.5b's start-up box uses `is_damaged`.

A1.5a also creates crates/store/src/restore.rs and crates/store/src/restore_check.rs holding only a
module comment, declared in crates/store/src/lib.rs, so C2.5c and C2.5f fill them side by side and
neither edits lib.rs.

Daily copies: `src-tauri/src/daily_copy.rs` (new).
- `daily_copy_now(db, backups_dir, today, free) -> DailyOutcome { Made, AlreadyToday, LowSpace,
  Damaged, Failed }`. The name is `app-YYYY-MM-DD.db` in the local date (jiff). No copy when free
  space on the data folder's disk is unknown or under twice app.db's size (OD-5). After a good copy
  only the newest 3 `app-*.db` stay (by the date in the name). `Damaged` keeps every older copy and
  calls `start_notice::report_db_problem`. Other failures write one warning without the path.
- `start(app)` runs it on a blocking thread about 60 seconds after setup, then checks once an hour
  whether today's copy exists.

### 3.4 Start notices (A1.5a writes the module, A1.7 shows them)

`src-tauri/src/start_notice.rs` (new). Notices that must survive a restart live in
`<data>/start-notices.json`, a JSON array:

```rust
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StartNotice {
    FromCopy { copy_date: String, damaged_name: String },
    Fresh { damaged_name: String },
    FromBackup {
        backup_date: String,
        new_services: Vec<ServiceLine>, new_services_more: u32, // providers new here or at a new address
        servers_off: Shortlist,   // tool servers on in the backup that came back off
        servers_keys: Shortlist,  // tool servers that came back without their saved secrets
        keys_cleared: Shortlist,  // services whose saved key was removed
        folders_dropped: u32, paths_cleared: u32, kept_existing: u32, not_placed: u32,
    },
    RestoreFailed { why: RestoreFailedWhy },   // Keychain | Incomplete | Unreadable | Partial
}
pub struct Shortlist { pub names: Vec<String>, pub more: u32 }    // at most 3 names
pub struct ServiceLine { pub name: String, pub address: String }  // scheme://host[:port]
pub fn add_notice(data_dir: &Path, notice: StartNotice) -> std::io::Result<()>; // read, push, write atomically
pub fn take_notices(data_dir: &Path) -> Vec<StartNotice>;  // read once, remove the file
pub struct DbProblem(AtomicBool);
pub fn report_db_problem(app: &AppHandle);  // sets the flag, emits "db-problem" to the main window
```

Dates are `YYYY-MM-DD` strings; the window words them. `add_notice` does nothing when an equal
notice is already in the file, so a restore that is finished after a crash never shows its notice
twice. A file that does not parse is removed and logged, and shows nothing. Names in a notice come
from a backup, so whoever fills one (C2.5e) cuts each to 60 characters and removes control
characters; the window shows them as plain text.

### 3.5 Set aside, never swept away (A1.5c)

Whenever the database file is replaced (start from a copy, start with no chats, restore), the
code that replaces it first writes `<data>/replaced.json` (`{ at, why: copy | fresh | restore }`).
At the next start the sweeps run in **set-aside mode**: what they would delete is moved instead.

`src-tauri/src/set_aside.rs` (new):
- `write_replaced`, `read_replaced`, `clear_replaced`.
- `enum SweepMode { Delete, SetAside(String) }`, the name being `set-aside-YYYYMMDD-HHMMSS` from
  the marker's time.
- `move_aside(path, root, name)`: renames a file or folder to `<root>/<name>/<same relative path>`,
  never overwriting (adds `-1`, `-2`...).
- `set_aside_checkpoints(data_dir, stamp)`: renames `<data>/checkpoints` to
  `<data>/checkpoints.set-aside-<stamp>` when it exists. The copy sits beside `checkpoints/`,
  never inside it: Undo's prune removes every folder in `checkpoints/` whose name is not a chat
  id (crates/tools/src/checkpoint.rs:604-611).
- `remove_old_checkpoint_copies(data_dir, now)`: removes `checkpoints.set-aside-*` folders older
  than `tools::checkpoint::KEEP_MS` (30 days), from the stamp in the name.

Changes in the sweeps (Delete mode behaves exactly as today):
- `voice::clips::sweep` (clips.rs:1462) takes a mode: clip files no row names are moved to
  `<Voice folder>/set-aside-…/clips/<YYYY-MM>/` in set-aside mode. Leftovers in `.partial/` are
  still removed: they are unfinished writes, not kept files.
- `voice::voices::sweep_orphans` (voices.rs:1101): voice folders no row owns go to
  `<Voice folder>/set-aside-…/voices/<id>/`.
- Studio: `resume_interrupted` (manager.rs:893) passes the mode to `sweep_refs`
  (manager.rs:1160-1191), which passes it to each gallery's `remove_unused_refs`
  (called at manager.rs:1172, in src-tauri/src/studio/gallery.rs); unused pictures in `refs/` go
  to `<gallery>/set-aside-…/refs/`, in every gallery folder it sweeps today. An earlier gallery
  folder whose pictures were all set aside drops off Studio's list of earlier folders, as an
  emptied one does today (manager.rs:1174-1186); its files stay on the disk.
- Setup (src-tauri/src/lib.rs:532-546, :713) reads the marker before spawning the sweeps, passes
  the mode, and clears the marker when both the Voice sweeps and Studio's resume have finished (a
  shared counter). If the app quits first the marker stays and the next start sets aside again,
  which is harmless. Setup also spawns `remove_old_checkpoint_copies`.
- The sweeps only look in `clips/`, `.partial/`, `voices/` and `refs/`, so set-aside folders are
  never swept. Set-aside Voice and gallery folders are never removed by the app (BU-2).

### 3.6 Starting from a copy when app.db is damaged (A1.5b)

Builds on A1.2's src-tauri/src/startup_failure.rs.
- A third kind, **Damaged**: `StoreError::is_damaged` (A1.5a) is true for the open error, so
  corruption found while the schema steps run counts too. A newer file (`TooNew`), a step that
  fails on a healthy file and a locked file keep A1.2's kinds.
- The copy offered: `store::copy::find_copies` newest first, at most 5 tried, the first whose
  `inspect_copy` passes and whose `user_version` is at most `MIGRATIONS.len()`.
- The box (tauri-plugin-dialog `show_with_result`, as A1.2, at most 3 buttons):
  - with a copy: body `damaged_with_copy_body(date)`; buttons **Use the copy from {date}**,
    **Start fresh**, **Quit**;
  - without: body `DAMAGED_NO_COPY`; buttons **Start fresh**, **Open logs folder**, **Quit**
    (Open logs folder opens it and shows the box again, as A1.2 does).
  The kit's notes for A1.4 call the middle button "Start with a fresh database"; this page settles
  it as **Start fresh**, with the body saying it starts with no chats or settings. Words holding a
  date are built by functions (`damaged_with_copy_body(date)`, `use_copy_button(date)`), never
  constants holding `{date}`: A1.2's `words_are_plain_and_complete` refuses `{` in its constants.
- A recovery is a journal, so a crash halfway finishes at the next start. The kit asks for the
  rename of app.db "before anything else"; here the journal and the markers come first because
  they are what makes a crash halfway safe, and the rename is still the first change to app.db:
  1. write `<data>/recovery.json` `{ choice, copy, stamp }`;
  2. `set_aside::write_replaced(copy | fresh)` (before anything moves, so no sweep can delete);
  3. `set_aside::set_aside_checkpoints`;
  4. `store::copy::move_db_aside(app.db -> app.db.damaged-<stamp>)` (with `-wal` and `-shm`);
  5. for a copy: copy it (never move) to `app.db.partial`, then rename to `app.db`;
  6. `start_notice::add_notice(FromCopy | Fresh)`;
  7. remove `recovery.json`, then `app.restart()`.
  `finish_recovery(data_dir)` runs in setup before the store opens and before C2.5e's apply; each
  step skips what is already done. A failure before step 4 leaves everything as it was and shows
  A1.2's general box. Quit keeps A1.2's exit code 1.
- Dates in the box are worded like "8 December 2026".

### 3.7 The panic hook, the last-crash marker and the logs folder (A1.6)

In src-tauri/src/logging.rs:
- `take_previous_crash(data_dir) -> Option<CrashMarker>` reads and removes `<data>/last-crash`
  (`{ at, version }`) at start; setup keeps it in managed state `PreviousCrash` for A1.7.
- `install_panic_hook(log_dir, data_dir, version)` keeps the previous hook (`take_hook`) and calls
  it after its own work, which never panics (no unwrap, every result ignored):
  1. the message from the payload (`&str` or `String`, else a fixed phrase), scrubbed by
     `scrub_panic_text`, a Rust port of the patterns in src/lib/crash.ts:17-30 (web and app
     addresses; Windows, UNC, POSIX and home paths; key-shaped words; quoted runs of 40 or more
     characters), cut to 300 characters;
  2. the location's file shortened: a path inside a cargo registry keeps only the crate folder
     onward, any other absolute path its last three parts;
  3. `tracing::error!(target: "panic", …)` with the message, location and thread name;
  4. the same line with the time appended synchronously to `<log dir>/crash.log` (emptied first
     when over 1 MiB), because the non-blocking log writer may not flush before the process ends;
  5. `<data>/last-crash` written (temporary file, then rename) with `{ at, version }`, never the
     message.
- Installed in setup right after `logging::init` and once the data folder is known, before the
  store opens; never in main.rs's worker entry points (the PDF and other workers run the same
  program).
- `RunEvent::Exit` (src-tauri/src/lib.rs:761) removes `<data>/last-crash`, so a panic that was
  caught and did not end the app leaves no notice. Known limit: a restart started on the main thread
  after a caught panic skips that event (rare).
- Debug builds only (`#[cfg(debug_assertions)]`): `HARNESS_TEST_CRASH=1` makes setup panic on the
  main thread after the windows are made, for the owner's hand check.
- The release profile is kept as it is (Cargo.toml:177, no `panic = "abort"`).
- `open_logs_folder` gains a `window: tauri::WebviewWindow` argument and
  `crate::commands::only_main_window(window.label())?` as its first line (logging.rs:66-77 has none
  today). The window's call does not change: Tauri fills the window argument. A1.2 moves the
  folder-opening body into a helper the start-up box calls; the check goes on the command only.

### 3.8 The notices in the window (A1.7)

- Command `take_start_notices() -> StartNoticesDto { crashed: Option<{ at }>, notices:
  StartNotice[], dbProblem: boolean }` in start_notice.rs: main window only; takes
  `PreviousCrash` once, `take_notices` once, reads the `DbProblem` flag. Event `db-problem`
  (A1.5a) can arrive while the app runs.
- src/components/AppNotices.tsx calls it once when the window opens and shows each notice as a bar
  like the hotkey bar (AppNotices.tsx:42-57): `role="alert"` for the crash, damage found and
  restore failed, `role="status"` for the others; each has **Dismiss**; crash, damage and restore
  failed also have **Open logs folder** (`ipc.openLogsFolder`). The restored notice shows each
  detail line that applies, in this order: new services, servers off, servers without their keys,
  keys to add again, folders not kept, results or files missing, files left as they were, files
  not placed. A list shows at most three names and "and N more". At 720x480 the bar wraps and its
  detail list scrolls inside when taller than a third of the window; nothing is cut off. The kit
  puts the crash test in src/App.test.tsx; it goes in src/components/AppNotices.test.tsx here,
  beside the component that shows the notice (App.tsx is edited by B1.2 and B21.1), with the kit's
  test name.
- Preview flag `?startnotice=crash|fromCopy|fresh|restored|restoreFailed|dbProblem` makes the
  mock answer with that notice (`restored` with every detail line and a list of five names); the
  default is none. Not `?notice=`: that flag already means the local-model notice
  (e2e/preview/mock/data.ts:56). The flag is read inside the mock's `take_start_notices` case in
  e2e/preview/mock/ipc.ts, not in data.ts (B13.1 edits data.ts).

### 3.9 Words

Rust words in startup_failure.rs (A1.5b; the title stays A1.2's):
- `damaged_with_copy_body(date)`: "The file that holds your chats is damaged. harnessUI can start
  from the copy it made on <date>; chats from after that day are not in it. Or it can start
  fresh, with no chats or settings. Either way the damaged file is kept in the app's data folder."
- `DAMAGED_NO_COPY`: "The file that holds your chats is damaged and there is no copy to start
  from. harnessUI can start fresh, with no chats or settings. The damaged file is kept in the
  app's data folder."
- Buttons: `use_copy_button(date)` "Use the copy from <date>", `START_FRESH` "Start fresh", and
  A1.2's `OPEN_LOGS` and `QUIT`.

The crash notice uses the kit's `CRASH_NOTICE` block word for word (build-kit/sections/A-fixes.md,
A1, Words: title, body, openLogs), added under `[0.5.0 A1.7]`. The kit has no words for the other
notices, so A1.7 adds a second block, `START_NOTICE`, under the same comment:
- `dismiss`: "Dismiss"
- `fromCopy(date)`: "The file that held your chats was damaged, so harnessUI started from the copy
  made on {date}. The damaged file is kept in the app's data folder."
- `fresh`: "The file that held your chats was damaged, so harnessUI started fresh, with no chats
  or settings. The damaged file is kept in the app's data folder."
- `setAside`: "Files the chats no longer use were moved to set-aside folders, not deleted."
- `dbProblem`: "harnessUI found damage in the file that holds your chats while copying it today.
  Your earlier copies were kept."
- `restored(date)`: "Your data was restored from the backup made on {date}. What you had before is
  kept in the app's data folder."
- `newServices(list)`: "Check these services before you use them. Their address is new on this
  computer: {list}." (each item "Name (address)")
- `serversOff(list)`: "These tool servers came back turned off: {list}. Turn them on in Settings
  if you trust them."
- `serversKeys(list)`: "These tool servers came back without their saved keys: {list}. Add them
  again with their keys in Settings."
- `keysCleared(list)`: "Add the saved key again for {list}: the address in the backup is
  different."
- `foldersDropped(n)`: "{n} approved folder(s) from the backup were not kept. Approve them again
  if the model still needs them."
- `pathsCleared(n)`: "{n} Studio result(s) or attached file(s) are not on this computer and show
  as missing."
- `keptExisting(n)`: "{n} file(s) were already here and were left as they are."
- `notPlaced(n)`: "{n} file(s) could not be put back. They are in the app's data folder, in a
  folder named restore-leftover."
- `andMore(n)`: "and {n} more"
- `restoreFailed`: "The restore could not finish, so nothing was changed."
- `restoreFailedKeychain`: "harnessUI could not reach your system's keychain. Some saved keys may
  need to be added again."
- `restorePartial`: "The restore was cut short. Your chats were restored, but some files may not
  have been put back. They are in the app's data folder, in a folder named restore-leftover."

Lists are joined with ", " and end with `andMore(n)` when there are more. Plural forms follow the
words.ts helpers already used for counts.

### 3.10 Screens

- System box (A1.5b): no preview; the owner's hand check.
- `a1-crash` and `a1-restored` (A1.7) at 1200x800, 1024x768 and 720x480, light and dark, added
  to e2e/preview/shoot.mjs with ids ending in the size tag and the prefix in `NOT_STUDIO`;
  `--strict`; every picture looked at.

### 3.11 Tests

- A1.5a, crates/store/src/copy.rs: `the_db_copy_is_consistent_while_writes_happen` (the kit's C2
  test, here because backups use this routine: a writer thread commits transactions during the
  copy; the copy holds whole transactions only and passes `PRAGMA integrity_check`),
  `a_damaged_file_is_reported_as_damaged` (a text file; a file with a page overwritten),
  `a_failed_copy_leaves_no_partial_file`, `move_aside_moves_the_wal_and_shm_files`,
  `find_copies_lists_newest_first_and_skips_partial_and_damaged`,
  `inspect_copy_reads_the_schema_version`. crates/store/src/error.rs:
  `is_damaged_only_for_corruption` (a text file, a page-flipped file and corruption surfacing
  inside a schema step are damaged; `TooNew`, a constraint failing inside a step and a full disk
  are not). src-tauri/src/daily_copy.rs: `one_copy_a_day`,
  `only_the_newest_three_daily_copies_are_kept`, `no_copy_when_free_space_is_under_twice_the_file`,
  `a_damaged_copy_keeps_the_older_copies_and_reports_a_problem`,
  `a_full_disk_is_not_reported_as_damage`. src-tauri/src/start_notice.rs:
  `notices_are_read_once`, `two_notices_are_both_kept`, `an_equal_notice_is_kept_once`,
  `a_broken_notice_file_is_removed_without_a_notice`,
  `the_restored_notice_round_trips_with_every_field`.
- A1.5c: set_aside.rs `move_aside_never_overwrites`, `the_marker_round_trips_and_clears`,
  `set_aside_checkpoints_renames_the_folder`, `old_set_aside_checkpoints_go_after_30_days`,
  `set_aside_folders_are_never_swept`; src-tauri/src/voice/clips_tests.rs
  `unowned_clip_files_are_moved_aside_after_a_replacement`,
  `unowned_clip_files_are_still_removed_without_a_replacement`; the voices tests
  `unowned_voice_folders_are_moved_aside_after_a_replacement`; src-tauri/src/studio/gallery.rs
  `unused_added_pictures_are_moved_aside_after_a_replacement`; src-tauri/src/studio/manager_tests.rs
  `resume_interrupted_passes_the_sweep_mode_to_every_gallery`.
- A1.5b, startup_failure.rs: `a_file_that_is_not_a_database_is_damaged`,
  `a_corrupted_page_is_damaged`, `corruption_found_during_a_schema_step_is_damaged`,
  `a_locked_or_too_new_file_is_not_damaged` (also a step failing on a healthy file),
  `the_newest_good_copy_is_offered`, `a_damaged_copy_is_skipped`,
  `damaged_buttons_map_to_choices_with_and_without_a_copy`,
  `use_copy_keeps_the_damaged_file_and_the_copy`, `start_fresh_keeps_the_damaged_file`,
  `recovery_moves_the_wal_files_aside`, `recovery_sets_aside_checkpoints_and_writes_the_marker_first`,
  `a_crash_halfway_through_a_recovery_finishes_at_the_next_start`,
  `a_failed_recovery_changes_nothing`, `damaged_words_are_plain_and_complete` (A1.2's
  `words_are_plain_and_complete` keeps passing).
- A1.6, logging.rs: `scrub_removes_paths_addresses_keys_and_long_quotes`,
  `a_panic_writes_the_marker_and_one_scrubbed_line`, `the_marker_never_holds_the_message`,
  `a_caught_panic_leaves_no_marker_after_a_clean_exit`, `the_previous_crash_is_taken_once`,
  `a_registry_path_keeps_only_the_crate_part`, `the_hook_is_installed_only_in_setup` (reads lib.rs
  and main.rs), `the_test_crash_switch_is_debug_only` (reads lib.rs),
  `the_release_profile_still_unwinds` (reads the workspace Cargo.toml),
  `open_logs_folder_is_for_the_main_window_only`. The hook tests install the hook, panic in a
  spawned thread, check the files in a temporary folder and put the previous hook back, one at a
  time behind a static mutex.
- A1.7: src/components/AppNotices.test.tsx `it("shows the last-crash notice once with Open logs
  folder")`, `it("opens the logs folder from the notice")`, `it("hides a notice when it is
  dismissed")`, `it("shows the restored notice with its details")` (every line, the new services
  with their addresses first), `it("lists at most three names and how many more")`, `it("shows the
  damage notice when the event arrives")`, `it("asks for the notices once per start")`;
  src-tauri/src/start_notice.rs `take_start_notices_is_for_the_main_window_only`; ipc.test.ts case.

### 3.12 How the app rules hold

- Offline, no account, no telemetry: copies, checks, the box and the notices are local; the crash
  notice sends nothing; attaching a log to an issue is the person's own act.
- Data stays on the computer: copies stay in the app's own data folder; crash.log is scrubbed.
- Secrets in the keychain: untouched by A1.
- Recordings thrown away unless kept: set-aside keeps only kept files (voices the person made,
  finished clips, pictures added to prompts); unfinished `.partial` writes are still removed.

### 3.13 What this Mac cannot check, and the owner's steps

This Mac cannot run the app (it would use the live data folder), cannot see the start-up box on
Windows, and cannot see Windows file locking on a rename. Owner's steps, on the Windows PC and on
the Mac:
1. Quit harnessUI. Copy the whole data folder somewhere safe (Mac:
   `~/Library/Application Support/io.github.sugarhappy8.harnessui`; Windows:
   `%LOCALAPPDATA%\io.github.sugarhappy8.harnessui`).
2. Start the new build and use it for a few minutes; check that `backups/app-<today>.db` appears in
   the data folder.
3. Quit. Overwrite `app.db` with a text file of the same name. Start: the box says the file is
   damaged and offers "Use the copy from <date>". Choose it: the chats are as on that day, a bar
   says so, and `app.db.damaged-<time>` is in the data folder.
4. Repeat step 3 and choose "Start fresh": the app opens empty; the voices are in the
   Voice folder's `set-aside-<time>` folder, not deleted.
5. With a dev build: start it once with `HARNESS_TEST_CRASH=1`; it closes. Start it again without:
   the bar says it quit unexpectedly and Open logs folder works; `crash.log` holds one line with no
   folder names. Settings' own Open logs folder button still works.
6. Put the copied data folder from step 1 back.

### 3.14 Steps and item time

| Task | What | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| A1.4 | design | T3 | - | - | - | written: this page |
| A1.5a | copy routine, `is_damaged`, daily copies, start-notice file, empty restore files in the store | T4 | critical-builder | M | 4.5 | A1.1 |
| A1.5c | set aside instead of delete | T4 | critical-builder | M | 4.5 | - |
| A1.5b | damaged file: box, recovery journal | T4 | critical-builder | M | 4.5 | A1.2, A1.5a, A1.5c |
| A1.6 | panic hook, crash marker, main-window check on open_logs_folder | T3 | heavy-builder | M | 3 | A1.2 |
| A1.7 | notices in the window, take_start_notices | T2 | builder | M | 2.5 | A1.5a, A1.6 |
| A1.8 | docs | T1 | small-task | S | 1 | A1.5b, A1.7, and the 0.5.0 tasks that edit the same docs (section 6) |

Longest chain inside the item: A1.5a (or A1.5c) 4.5 + A1.5b 4.5 + A1.8 1 = 10 h; item time
10 x 1.2 = **12.0 h**. Under 24 h: built.

A1.8's docs: CHANGELOG.md (0.5.0 Added: daily copies, starting from a copy, the crash notice;
Known limits: copies live in the data folder; a restart from the main thread after a caught panic
can skip the clean-exit step), ARCHITECTURE.md (Storage: daily copies, names, how many, the
free-space rule, the replaced marker and set-aside folders, start-notices.json; Errors: the
Damaged kind and `is_damaged`, the recovery journal, the panic hook, crash.log and last-crash),
SECURITY.md (copies never leave the computer and go with the data folder; the damaged file is
kept; crash.log is scrubbed; set-aside folders hold real voices and may be deleted by the person),
docs/MILESTONES.md (a manual test block "0.5.0 Copies and recovery" with the steps of 3.13),
e2e/preview/README.md (`?startnotice=` and the a1 screens).

---

## 4. C2 step 2: back up and restore

### 4.1 What the person gets

- Settings → General, in the "Your chats and data" block C2.2 adds: **Back up my data…** saves
  one .zip with the chats, the files attached to them, the voices and finished clips, and on
  request Studio's pictures and videos. A note says what is left out (downloaded models, saved
  keys, imported skills) and asks the person to keep the file private.
- **Restore from a backup…** shows what the backup holds first, refuses a newer or broken file
  plainly, asks once, then restarts. What was there before is kept. Nothing in the backup can
  start a program, read a saved key, reach a folder or file this computer has not given the app,
  run a page's scripts, or spend money by itself. After the restart a bar lists what needs the
  person's eye: services at an address new on this computer, tool servers that came back off or
  without their keys, and keys to add again.

### 4.2 Today

- No backup or restore exists (no such command in src-tauri/commands.list).
- The Voice folder is the setting's folder or `<home>/<app name>/voice`
  (src-tauri/src/voice/clips.rs:386-391, src-tauri/src/voice/prefs.rs:449-450): not in the data
  folder. It holds `clips/`, `voices/` and `.partial/` (clips.rs:97-101). `voice_clips.file` is
  relative to it (crates/store/src/schema.rs:633-634) and read through `within` checks
  (clips.rs:484); a clip's state is one of working, done, stopped, failed (schema.rs:627).
- Studio's gallery defaults to `<home>/<app name>/studio` (src-tauri/src/studio/gallery.rs:406-409);
  outputs store absolute paths (src-tauri/src/studio/manager.rs:1803). Results are read and shown
  by path (src-tauri/src/studio/commands.rs:525-549), sent to a chat or a prompt
  (src-tauri/src/studio/actions.rs:267-299), and deleted with their thumbnail and the run's record
  file, whose paths are built from the ids (gallery.rs:588-604, :439-446). Run and result ids are
  UUIDs (manager.rs:1383, :1751; src-tauri/src/studio/manager/lane.rs:741). Added pictures are
  `refs/<sha256>.<ext>`, ext png, jpg, webp or gif (gallery.rs:41-42, :531-547, :453-455). Studio's
  galleries are the current folder and the earlier ones (manager.rs:663, :1053, the
  `studioEarlierGalleries` setting at :137).
- Attached files live in `<data>/attachments` (src-tauri/src/attachments.rs:767-775), named
  `<sha256>.<ext>`, ext png, jpg, gif, webp (:33, :42-49), pdf or txt (:1366-1372, :1460-1465),
  and the row's `sha256` is that name (:828-845); `bytes_path` is absolute and read with no folder
  check (:1546-1561); `write_new` keeps a file of the same length already under the name (:873-875, :907-909).
- Provider keys are keychain entries `provider-api-key:<id>` made by `secret_key`, already
  `pub(crate)` (src-tauri/src/providers.rs:28-30), read by id (providers.rs:291-303);
  `key_may_stay` compares two addresses (providers.rs:196). A chat's cloud model goes through the
  provider row of its id (src-tauri/src/chat.rs:861-868).
- MCP configs may hold `${secret:NAME}` placeholders, filled from the keychain when the server
  starts (crates/mcp-host/src/secrets.rs:72-104; stdio.rs:117-121, http.rs:72-89); a pasted
  config may not hold one (src-tauri/src/mcp_cmd.rs:396-413); `secret_names` walks every string
  of a config (mcp_cmd.rs:428-440). Tool preferences hold enabled, allow any arguments and always
  ask per tool (schema.rs:222-230).
- Rows acted on at start: enabled MCP servers are started (src-tauri/src/lib.rs:673,
  src-tauri/src/toolset.rs:424-457), downloads resume (lib.rs:692, src-tauri/src/downloads.rs:2264-2292),
  Studio resumes live runs (lib.rs:713, manager.rs:893-919), sharing starts (lib.rs:656), the
  default approval mode loads (lib.rs:665).
- The generic `set_setting` accepts seven keys, each checked (src-tauri/src/models_cmd.rs:654-705):
  `theme`, `defaultSystemPrompt`, `remoteContextLength` (`settings::parse_remote_context`,
  src-tauri/src/settings.rs:79), `stepsPerTurn`, `renamedServers`, `sameCallLimit` and
  `notifications` (a boolean, settings.rs:121). Every key with a policy meaning has its own
  command. The window keeps its colour theme in its own storage (src/lib/theme.ts:3-20). A test
  finds `set_setting`'s list by its text (src-tauri/src/approvals.rs:765-777), and another fixes
  its contents (models_cmd.rs:1428-1443).
- Instructions pinned with no chat apply to every chat (schema.rs:321-327).
- An artifact version with the outside mark runs no script until allowed, and the allowing is kept
  in memory only (src-tauri/src/artifacts/protocol.rs:279-293, schema.rs:280-283).
- Studio's daily limit sums the runs made since the day started (src-tauri/src/studio/spend.rs:162-193,
  manager.rs:1270-1282); a run deleted on its day stays as a spending stub
  (crates/store/src/creations.rs:10-19).
- A chat's working folder counts only when it is among the approved folders
  (src-tauri/src/turns.rs:1650-1655); without one the chat header shows "No folder · Choose"
  (src/components/FolderChip.tsx:22). A chat whose local model is not loaded says "The model for
  this chat is not loaded." or "A different model is loaded right now.", with the step to pick it
  from the list at the top of the chat (src-tauri/src/chat.rs:835-850), covered by
  src/components/ChatView.send.test.tsx:138-143.
- Foreign keys into the tables a restore keeps from this computer: `voice_clips.model_id` →
  `voice_models` (schema.rs:617) and `creation_runs.provider_id` → `providers` (schema.rs:416).
- The message search index is an external-content FTS5 table filled by triggers
  (schema.rs:55-81). SQLite is 3.54.1, bundled through rusqlite 0.41 (Cargo.toml:92; Cargo.lock,
  libsqlite3-sys 0.39.1).
- Native dialogs opened from Rust: `export_audit` (src-tauri/src/permissions.rs:316-320),
  `approve_folder` (permissions.rs:169-186). Chosen targets are checked by `export_target`
  (src-tauri/src/artifacts.rs:630-665).
- Stopping work before a restart: `install_update` (src-tauri/src/updates.rs:687-730).
- `zip` 9.5 with deflate is in the workspace (Cargo.toml:120) but not in src-tauri/Cargo.toml.
- Settings → General is `function General` (src/components/SettingsDialog.tsx:61-114); C2.2
  (planned, unmerged) adds "Your chats and data".

### 4.3 The backup file (C2.5a)

A zip:

```
manifest.json
app.db
voice/voices/<voice id>/reference.wav
voice/clips/<YYYY-MM>/<clip file>.wav
attachments/<sha256>.<ext>
gallery/<path under the gallery folder>          (only when chosen)
```

`manifest.json`:

```rust
pub struct BackupManifest {
    pub format: u32,                 // 1
    pub app_version: String,
    pub schema: u32,                 // user_version of the copy
    pub created_at: String,          // RFC 3339, UTC
    pub chats: u32, pub voices: u32, // for the summary
    pub includes_gallery: bool,
    pub gallery_root: Option<String>,// the gallery folder it came from, only with the gallery
    pub files: Vec<ManifestFile>,    // { name, size, sha256 } for every entry but the manifest
}
```

Entry rules (any break refuses the whole file):
- Only the shapes above; a voice id and a clip file name are letters, digits and dashes (1-64).
- An attachment name is 64 lowercase hex digits, a dot and one of png, jpg, gif, webp, pdf, txt,
  and its manifest `sha256` equals the hex. A gallery path has at most 8 parts of at most 255
  bytes, `.thumbs` is the only part allowed to start with a dot, and a path `refs/<name>` is 64
  lowercase hex digits, a dot and one of png, jpg, webp, gif, with its manifest `sha256` equal to
  the hex.
- `includes_gallery` true needs `gallery_root`; false allows no `gallery/` entry.
- Refused: an absolute name, `..`, `.`, an empty part, a backslash, a drive letter, NUL, a Windows
  reserved name (CON, PRN, AUX, NUL, COM1-9, LPT1-9, with or without an extension), a name twice,
  two names equal ignoring letter case, a link or folder entry, an encrypted entry, a compression
  other than stored or deflate.
- `manifest.json` at most 1 MiB; at most 100,000 entries; each at most 4 GiB; every entry in the
  manifest with the same size, and every manifest file in the zip.
- `format` above 1 or `schema` above `store::MIGRATIONS.len()` is **too new**; a missing or
  unparsable manifest is **broken**.

The pending-restore format is defined here too, so staging (C2.5d) and applying (C2.5e) can be
built side by side: folder `restore-pending.partial-<stamp>` while it fills, then
`restore-pending`; inside, the unpacked files, `plan.json`, `READY` (written last) and `APPLYING`
(the apply's journal, 4.8).

```rust
pub struct RestorePlan {
    pub backup_date: String,
    pub roots: Vec<PathBuf>,          // this computer's Voice, attachments and gallery folders
    pub files: Vec<PlannedFile>,      // { name in the folder, absolute target, size, sha256 }
    pub keys_to_remove: Vec<String>,  // keychain entry names
    pub report: RestoreReport,
}
pub struct RestoreReport {
    pub new_services: Vec<(String, String)>, // provider name, address as stored
    pub servers_off: Vec<String>, pub servers_keys: Vec<String>,
    pub keys_cleared: Vec<String>,           // provider names
    pub folders_dropped: u32, pub paths_cleared: u32,
}
```

The report holds whole lists; C2.5e shortens them for the notice.

src-tauri/src/backup/mod.rs declares `format`, `write`, `restore` and `apply`; C2.5a creates all
four files (the last three holding only a module comment) so the other tasks never edit mod.rs.
The kit names one file, src-tauri/src/backup.rs; a folder of modules lets several tasks work
without editing the same file. The kit's commands take a path from the window
(`backup_create(path, …)`, `backup_inspect(path)`, `backup_restore(path)`); here the dialogs open
in Rust and restore takes inspect's token instead (T19). The kit's cap of 4,096 entries is raised
to 100,000: a person with a few months of Voice clips and attached files passes 4,096.

### 4.4 Making a backup (C2.5b)

`backup/write.rs`:
1. Copy app.db with `store::copy::copy_database` into `<data>/backups/.backup-<time>.db`. If C1's
   library tables exist (C1.3 merged), delete the `library_chunks` and `library_docs` rows in that
   copy and vacuum it: the index can be rebuilt and the folder list stays. Count chats and voices.
2. Collect files only through rows, never by listing folders (except the gallery):
   - each `voices` row's `voices/<id>/reference.wav`, and each `voice_clips` row in state `done`
     with a file, inside this computer's Voice folder; each must be a regular file
     (`symlink_metadata`) whose real path stays inside the real Voice folder;
   - each `attachments` row's file, once per file, when `bytes_path` is a regular file directly
     inside `attachments::store_dir` named `<row sha256>.<ext>` with a type of 4.3;
   - with the gallery: every regular file under the gallery folder (`StudioManager::gallery`,
     manager.rs:663) except `.partial/`, `set-aside-*` folders and links.
   Attachments and `refs/` pictures are hashed before they are added; one whose content does not
   hash to its name is left out and counted as missing, so the person's own backup never breaks
   4.3's rule. A missing file is counted, not fatal.
3. Write the zip with deflate to `<target>.partial-<pid>` beside the target, hashing each file as
   it is copied in, `manifest.json` last, then rename over the target. Any failure removes the
   partial and the temporary copy.
4. `backup-progress { done, total }` to the main window, at most 10 a second.

Never in a backup: keys, models, imported skills, logs, Undo copies, the browser profile, engines,
benchmarks, set-aside folders.

### 4.5 Reading a backup before restoring (C2.5a)

`inspect_backup(path) -> BackupInfo { created_at, app_version, chats, voices, bytes,
includes_gallery, too_new }` reads only the zip's directory and the manifest. The command opens the
system open dialog in Rust and keeps the chosen path behind a token (4.9).

### 4.6 Getting a restore ready (C2.5d)

`backup_restore(token)`:
1. The token must be the one held and at most 10 minutes old. One backup or restore at a time.
2. Refused while a reply is written (`state.generation.running_chat()`), Studio has live runs
   (`StudioManager::live`, manager.rs:947), a clip is in state `working`, or a download runs. The
   Voice folder must be ready (`clips::ready_root`, clips.rs:393-410), and the gallery folder too
   when the backup has a gallery. An older `restore-pending` holding `APPLYING` (an apply cut
   short, finished at the next start) also refuses.
3. On a blocking thread: check the entries again with 4.3's rules; free space on the data folder's
   disk at least the declared total plus the backup's app.db size once more (the clean copy of
   4.7a) plus 256 MiB, and on the Voice and gallery disks at least what goes there.
4. Unpack into `<data>/restore-pending.partial-<stamp>/`, each entry through SHA-256 and a counter
   that stops one byte past its declared size; an attachment's or added picture's bytes must hash
   to the name it has.
5. `store::restore_check::rebuild_from_backup` builds `app.clean.db` from the unpacked app.db with
   this computer's places (4.7a); the unpacked app.db is then deleted.
6. `store::restore::reconcile` on `app.clean.db` against this computer's app.db, with C2.5g's rules
   (4.7b, 4.7c); then `app.clean.db` is renamed `app.db`.
7. The key plan: for each provider in the reconcile's report, its key stays only when this
   computer has a provider with the same id and `providers::key_may_stay(current, backup)` is true;
   otherwise `provider-api-key:<id>` is listed for removal. The same test makes the report's
   lists: `new_services` holds every provider whose id is new here or whose address differs, and
   `keys_cleared` the names of those with the same id here. Keys of this computer's providers that
   the backup lacks are left alone: no provider can reuse their ids (4.7b). After going back by
   hand to the kept database those keys still work, but keys this plan removed must be added
   again.
8. Write `plan.json` (roots, planned files with absolute targets under this computer's Voice,
   attachments and gallery folders, keys, the report), sync, write `READY` last, rename the folder
   to `restore-pending` (an older one without `APPLYING` is removed first). Any failure removes the
   partial folder; nothing else has changed.
9. `restore-progress { done, total }` to the main window. Then stop work as `install_update` does
   (updates.rs:695-706: Studio, Voice, dictation), cancel the reply generator and `app.restart()`.

### 4.7 What a restored database holds (C2.5f, C2.5c, C2.5g)

Three parts, three tasks, so each can be built and tested on its own.

#### 4.7a A clean database, never the backup's file (C2.5f)

`crates/store/src/restore_check.rs` (A1.5a creates it empty): `rebuild_from_backup(unpacked,
dest, schema, places) -> Result<RebuildReport, RebuildError>`, where `places` holds this
computer's attachments folder, its gallery folders (the current one first, then the earlier
ones), the backup's `gallery_root` when the gallery is restored, and the time now.

1. Open `unpacked` read-only with `trusted_schema = OFF` and defensive mode
   (`SQLITE_DBCONFIG_DEFENSIVE`). `PRAGMA quick_check` must answer `ok`; `user_version` must be at
   least 1, at most `MIGRATIONS.len()` and equal to the manifest's `schema`.
2. The reference: an in-memory database built by `Migrations::first(v)`, A1.1's test helper,
   whose `#[cfg(test)]` C2.5f removes (it stays `pub(crate)`; nothing else in schema.rs changes;
   if A1.1 named it otherwise, the builder uses that name and says so).
3. Compare the two lists of objects read from `sqlite_master`: each object's type, name and table,
   and whether a table is virtual (its `sql` begins `CREATE VIRTUAL TABLE`). Names beginning
   `sqlite_` are left out on both sides (`sqlite_sequence`, `sqlite_stat1` and `sqlite_stat4` from
   ANALYZE, automatic indexes). Any difference (an extra or missing trigger, view, index or table,
   or a table that is a view or a virtual table in the backup) is `backup_broken`. For each table
   to copy, the backup's `PRAGMA table_xinfo` must list the same column names as the reference,
   with no hidden or generated column. Nothing reads the backup's `sql` text, its views, its
   virtual tables or their shadow tables: FTS5 reads its shadow tables when queried, and SQLite's
   own advice for files from elsewhere is defensive mode, untrusted schema and leaving such
   tables alone.
4. Create `dest`, run `Migrations::first(v)` on it so its schema is the reference's, set
   `foreign_keys = OFF` while copying and `recursive_triggers = ON`, and ATTACH `unpacked`
   read-only (URI `mode=ro`) as `bak`.
5. For each table the reference's `PRAGMA table_list` reports as type `table` (never `virtual` or
   `shadow`, never `sqlite_*`): `INSERT INTO main.<t> (<columns>) SELECT <columns> FROM bak.<t>
   ORDER BY rowid`, with the reference's column list. The clean file's own triggers run: the
   message parent check and the search index (schema.rs:55-81), which refills `messages_fts`. A
   parent always has a smaller id than its message, so honest rows pass the parent check.
   `sqlite_sequence` takes the backup's value for a table when it is larger.
6. `PRAGMA foreign_key_check` must be empty, else `backup_broken`. DETACH. Then
   `MIGRATIONS.to_latest` on `dest`, the way the app upgrades an older file.
7. The clean pass, in one transaction on `dest`:

| What | Rule | Why |
|---|---|---|
| run and result ids | 36-character lowercase UUIDs, else `backup_broken` | paths are built from them (gallery.rs:439-446, :588-604) |
| `attachments.bytes_path`, every row | `<attachments folder>/<name>` when the old path's last part (split on `/` and `\`) is `<row sha256>.<png, jpg, gif, webp, pdf or txt>` with 64 lowercase hex; else `<attachments folder>/missing-<row id>` | readers trust the path (attachments.rs:1546-1561) (T33) |
| `creation_outputs.path` and `thumb_path` | with the gallery restored, a path under the backup's `gallery_root` moves under this computer's gallery folder; a path under this computer's gallery folder or an earlier one stays; any other path becomes `<gallery folder>/.missing/<result id>` and its thumbnail NULL. "Under" is decided part by part on both separators, refusing empty, `.` and `..` parts | readers and deletion trust the path (T34) |
| live runs (queued, sending, waiting, running, downloading) | `interrupted` | nothing spends money by itself (T8) |
| runs' `created_at`, `estimate_usd`, `cost_usd` | a time after now becomes now; a negative or non-finite amount becomes NULL (counted as unknown) | a forged run cannot lower today's spending or keep the daily limit closed (T40) |
| artifact versions | `after_outside = 1` | restored pages run no script until allowed (T39) |

Then `PRAGMA foreign_key_check` empty, quick check `ok`, `journal_mode = DELETE` so no `-wal`
stays. `RebuildReport { schema_from, paths_cleared }`, `paths_cleared` counting the rows pointed at
a missing name. `RebuildError { Broken(String), Sqlite(rusqlite::Error), Io(std::io::Error) }`:
`Broken` is every refusal above and becomes the window's `backup_broken`; the other two are plain
failures. Either way C2.5d removes the partial folder and nothing else has changed. Each of the
two store files has its own error type, so C2.5f and C2.5c never edit the same file.

#### 4.7b Reconciling with this computer (C2.5c)

`crates/store/src/restore.rs` (A1.5a creates it empty): `reconcile(clean, current, rules,
today_start_ms, now_ms) -> Result<ReconcileReport, ReconcileError>`. The current file must be at
`MIGRATIONS.len()`, as the clean one is. One connection on the clean file with
`foreign_keys = ON` and `recursive_triggers = ON` as the store sets them
(crates/store/src/actor.rs:168-172); this computer's file attached read-only (URI `mode=ro`) as
`cur`; then in one transaction:

| Data | After the restore | Why |
|---|---|---|
| chats with their model and folder references, messages, search index, tool calls, summaries, artifacts and versions, sources, tasks, instructions pinned to a chat, tool outputs, audit logs | from the backup, as cleaned in 4.7a | what the person restores; a chat whose model or folder is not here says so as today (4.2); the audit log is the backup's, and this computer's own is in the before-restore copy |
| attachments, voices, voice clips, creation runs and outputs | from the backup, as cleaned in 4.7a; `voice_clips.model_id` kept when that voice model is here | files come with the backup (BU-3) |
| this computer's runs created today | not in the backup: added as spending stubs, as deleting does (`deleted_at` now; prompt, settings and added pictures cleared; no outputs; `provider_id` NULL); in the backup too: `estimate_usd` and `cost_usd` each take the larger of the two | a restore never lowers today's spending (T40) |
| instructions pinned for every chat (`chat_id` NULL) | as on this computer (the backup's removed, this computer's added with new ids) | they steer every chat (T38) |
| providers | from the backup; each one reported with its id, name, the backup's address and this computer's address for that id, if any | listed after the restart (T37); keys decided in 4.6 (T7) |
| MCP servers | a server identical (same name and `json(config)`) to one here is this computer's row (enabled, acknowledged, protocol era) under the backup's id; every other server gets `enabled = 0`, `acknowledged_at = NULL` and its config through `rules.strip_secrets`; reported: names that were on in the backup (`servers_off`) and names whose secrets were removed (`servers_keys`) | nothing runs or reads a secret by itself (T4, T36) |
| MCP tool preferences | identical servers: this computer's rows, matched by name to the backup's server id; every other server: none, as for a server just added | no tool gets wider powers (T5) |
| approved folders | a backup row is kept when this computer approves the same path for every chat, or, for a chat's row, for the same chat id; plus this computer's rows for every chat; the dropped count reported | no new reach (T5) |
| settings | backup values for keys where `rules.plain_setting(key, value)` is true; every other key as on this computer (absent when absent here) | no new power, address or instruction (T5, T6, T38) |
| models, downloads, Studio models, LoRAs, voice models, licence acceptances, skills | as on this computer (`voice_models`: delete backup rows whose id is not here, then upsert this computer's rows with `INSERT ... ON CONFLICT DO UPDATE`, never REPLACE, so clips keep their model) | those files are not in the backup and belong to this computer (T6) |
| `sqlite_sequence` for providers, chats, messages | the larger of the two | no id used here comes back (T7, T12) |

`RestoreRules { plain_setting: &dyn Fn(&str, &str) -> bool, strip_secrets: &dyn Fn(&str) ->
Option<String> }`: the store does not know the app's settings or placeholders, so the app passes
C2.5g's rules and the tests pass fakes. The reconcile never uses `INSERT OR REPLACE` and never
writes `audit_log` rows: that table has an append-only trigger, which is why the store turns
recursive triggers on.

Then commit; `PRAGMA foreign_key_check` must be empty; quick check again; DETACH; `PRAGMA
journal_mode = DELETE` so no `-wal` file stays. Clips left `working` are marked failed by
`voice::clips::repair` at start (src-tauri/src/lib.rs:532). `ReconcileReport { servers_off,
servers_keys, providers, folders_dropped }`; `ReconcileError { Schema, Sqlite(rusqlite::Error) }`,
which C2.5d treats as a plain failure that leaves nothing. A test lists every table and virtual table of the
newest schema and fails when one is not classified in this table or in 4.7a, so a table that a
newer schema step adds must be classified before it ships (BU-1).

#### 4.7c The app's rules (C2.5g)

`src-tauri/src/restore_rules.rs` (new; its `mod` line in src-tauri/src/lib.rs):
- `RESTORE_KEYS = ["theme", settings::REMOTE_CONTEXT_LENGTH, settings::NOTIFICATIONS]`, a part of
  `set_setting`'s list (models_cmd.rs:654-665). Left out on purpose: `defaultSystemPrompt`
  (instructions in every new chat), `stepsPerTurn` and `sameCallLimit` (how far the model may go
  in one reply) and `renamedServers` (only ever cleared).
- `plain_setting_ok(key, value_json) -> bool`: the theme one of "system", "light", "dark"; the
  context size through `settings::parse_remote_context` (settings.rs:79); notifications a boolean;
  any other key false. The window keeps its theme in its own storage (src/lib/theme.ts:3-20), so
  the visible theme stays as on this computer; the key comes back only because `set_setting`
  stores it.
- `strip_secrets(config_json) -> Option<String>`: walks every string of the config, as
  `secret_names` does (mcp_cmd.rs:428-440), and removes each `${secret:…}` run (an unclosed one to
  the end of its string), so `mcp_host::secrets::has_placeholder` is false everywhere and nothing
  is read from the keychain when the server starts; `None` when there was nothing to remove; a
  config that does not parse becomes `{}`.
- A test reads models_cmd.rs as approvals.rs:765-777 does and checks that the list there holds
  `"theme"`, `settings::REMOTE_CONTEXT_LENGTH` and `settings::NOTIFICATIONS`, and that none of the
  four left-out keys is a restore key. No task on this page edits models_cmd.rs or mcp_cmd.rs.

### 4.8 Finishing the restore at the next start (C2.5e)

`backup/apply.rs`: `apply_pending_restore(data_dir, secrets) -> Applied`, called in setup after
A1.5b's `finish_recovery` and before the store opens. The keychain handle line
(src-tauri/src/lib.rs:454-455) moves above the open; it does not touch the database.

First, leftovers: a `restore-pending.partial-*` folder (an unfinished staging) and a
`restore-done-*` folder (a finished apply cut short while removing its folder) are removed. Then,
when `restore-pending` exists:
1. **Check**, only when `APPLYING` is absent: `READY`, a readable `plan.json`, and every planned
   file present with its planned size. Otherwise remove the folder and add
   `RestoreFailed { Incomplete | Unreadable }`; start normally.
2. **Journal**: write `APPLYING` = `{ stamp, had_db, done: [] }` (stamp `YYYYMMDD-HHMMSS` now;
   `had_db` whether app.db exists), whole, through a temporary file and a rename. After each step
   it is rewritten the same way with that step added to `done`. A resume keeps the stamp and
   `had_db` and goes on after the last step done.
3. **keys**: `SecretStore::remove` for each planned key; an entry already missing counts as
   removed. Any other failure stops: the restore is dropped (the folder renamed
   `restore-done-<stamp>`, then removed), `RestoreFailed { Keychain }` added, and the app starts
   with the current database.
4. **marker**: `set_aside::write_replaced(restore)`; `set_aside::set_aside_checkpoints`.
5. **db**: when `had_db`, `store::copy::move_db_aside(app.db -> app.db.before-restore-<stamp>)`
   with `-wal` and `-shm` (each only when present and its target absent); then rename
   `restore-pending/app.db` to `app.db` when it is still there. Without `had_db` nothing is moved
   aside, so a resume never mistakes the restored file for an old one.
6. **files**: for each planned file, the target is checked again to be under the plan's roots
   (part by part) and a stale `<target>.partial-<stamp>` is removed; then the disk decides: the
   target holds the planned SHA-256 → placed (a pending copy left is removed); the target holds
   other content → kept, never overwritten; the target is absent and the pending copy present →
   rename on the same disk, else copy to `<target>.partial-<stamp>`, sync, check the target is
   still absent, rename, then remove the pending copy; both absent → not placed.
7. **notice**: the counts are read from the disk the same way; `add_notice(FromBackup)` from the
   plan's report, with addresses cut to scheme, host and port, names cut to 60 characters without
   control characters, and at most three names per list plus the count of the rest. An equal
   notice is kept once (3.4), so a resume never shows it twice.
8. **finish**: with files left over (kept or not placed), rename the folder to
   `restore-leftover-<stamp>` and remove `plan.json`, `READY` and `APPLYING` from it; else rename it
   to `restore-done-<stamp>` and remove that.

From step 5 on, the folder is never deleted while it holds a file not placed. If `plan.json`
cannot be read on a resume after the swap (`db` in `done`, or `restore-pending/app.db` gone), the
folder becomes `restore-leftover-<stamp>` and the notice is `RestoreFailed { Partial }`.
`APPLYING` is always a whole old or new state; if it cannot be read at all, the swap counts as
done when `restore-pending/app.db` is gone.

If the store then fails to open, A1.2's box (with A1.5b's Damaged kind) handles it; the
before-restore copy is a candidate. `app.db.before-restore-*` is never removed by the app.

Two places where this differs from the kit's notes on purpose:
- The kit shows A1's "can't open" box for any error while applying. Here a failure before the
  swap keeps the current database, drops the pending folder and starts normally with a notice;
  only a database that then cannot open reaches the box. Nothing is lost either way, and the
  person is not stopped at start for a restore that changed nothing.
- The kit places the voices in "the Voice folder named in the restored settings". The Voice
  folder setting stays as on this computer (BU-1): a backup's settings could name any folder on
  this computer, and the restore would then write files there.

### 4.9 Commands

| Command | Arguments | Result | Task |
|---|---|---|---|
| `backup_inspect` | none (system open dialog in Rust, .zip) | `{ token, info: BackupInfo } \| null` | C2.5a |
| `backup_overview` | none | `{ galleryBytes: number \| null, galleryFiles: number }` (gives up after 10 s) | C2.5b |
| `backup_create` | `includeGallery: boolean` (system save dialog in Rust, name "harnessUI backup YYYY-MM-DD.zip") | `{ path, bytes, files, missing } \| null` | C2.5b |
| `backup_restore` | `token: string` | nothing; the app restarts | C2.5d |

Events: `backup-progress`, `restore-progress` (`{ done, total }`), main window only. Error codes
the window words: `backup_broken`, `backup_too_new`, `backup_busy`, `backup_token`,
`restore_busy`, `restore_space`, and the existing Voice-folder-missing code.

### 4.10 Screens and words (C2.6)

`src/components/BackupRestore.tsx` (new), in "Your chats and data":
- **Back up my data…** opens a dialog: the hint, the leaves-out line, the OD-32 note, the gallery
  box (off each time it opens; hidden when there is no gallery), **Save backup…**; then the
  progress line; then the saved line, and the missing line when files were missing.
- **Restore from a backup…**: too new → its line and no Restore button; broken → its line;
  otherwise the summary, the ask and safety paragraphs and **Restore and restart**. While the
  restore gets ready the dialog shows progress and cannot be closed.
- At 720x480 the dialogs scroll inside and their buttons stack.

Words. The kit gives step 2's words inside its `EXPORT_WORDS` block
(build-kit/sections/C1-big-features.md, C2, Words), which C2.2 creates with step 1's keys only.
C2.6 adds the step 2 keys to that block under a `// [0.5.0 C2.6]` comment:
- Word for word from the kit, still true under this design: `backup`, `backupNote` (the OD-32
  default), `includeGallery`, `backingUp`, `backedUp`, `restore`, `restoreSummary`,
  `restoreButton`, `restoreTooNew`, `restoreBroken`.
- Changed, because this design changes the facts they state:
  - `backupHint`: "One file with your chats, the files attached to them and your voices." (the
    kit's line names settings, which a restore mostly keeps as on this computer, BU-1, and not
    the attached files, BU-3);
  - `backupLeavesOut`: "Downloaded models, imported skills and saved keys (in your system's
    keychain) are not in the backup. You may need to add keys again after restoring." (skills are
    left out too; a key whose service keeps its address stays, BU-4);
  - `restoreAsk`: "Restore this backup? Your chats, voices and Studio history are replaced by the
    ones in the backup, and the app restarts. Instructions for every chat and most settings stay
    as they are. A copy of what you have now is kept next to it." (BU-1);
  - `restoreBusy`: "Wait until the reply, Studio, Voice and downloads have finished, then
    restore." (a reply or a download also stops a restore).
- New keys:
  - `save`: "Save backup…"; `cancel`: "Cancel";
  - `missing(n)`: "{n} file(s) were missing and are not in the backup.";
  - `withGallery`: "Studio pictures and videos are included.";
  - `restoreSafety`: "For safety, tool servers that differ from yours come back turned off and
    without saved keys, pages made in chats wait until you allow their scripts, and the model
    only gets folders already approved on this computer. Only restore a backup you made
    yourself.";
  - `preparing(pct)`: "Getting the backup ready… {pct}%";
  - `backupBusy`: "A backup or restore is already running.";
  - `restoreSpace(size)`: "There isn't enough free space to restore this backup. It needs
    {size}.";
  - `chooseAgain`: "Choose the backup again.";
  - `voiceFolderMissing`: "The Voice folder's drive isn't connected. Connect it, then restore."

Preview: `c2-backup` (the backup dialog with the note) and `c2-restore` (summary and confirm) at
the three sizes, light and dark, `--strict`; mock flags `?backup=new` and `?backup=broken`, read
in e2e/preview/mock/ipc.ts.

### 4.11 Tests

- C2.5a, src-tauri/src/backup/format.rs: `inspect_reads_a_good_backup`,
  `inspect_refuses_a_newer_schema`, `inspect_refuses_a_newer_format`,
  `inspect_refuses_paths_that_leave_the_folder`, `duplicate_and_case_twin_names_are_refused`,
  `link_and_folder_entries_are_refused`, `entries_not_in_the_manifest_are_refused`,
  `a_manifest_file_missing_from_the_zip_is_refused`, `too_many_entries_are_refused`,
  `a_manifest_over_1_mib_is_refused`, `windows_reserved_names_are_refused`,
  `an_attachment_whose_name_is_not_its_hash_is_refused`,
  `an_added_picture_whose_name_is_not_its_hash_is_refused`,
  `an_attachment_of_an_unknown_type_is_refused`, `a_gallery_flag_without_its_folder_is_refused`,
  `the_restore_plan_round_trips`, `a_token_is_valid_for_ten_minutes_and_one_backup_at_a_time`,
  `backup_inspect_is_for_the_main_window_only`.
- C2.5b, write.rs: `backup_holds_manifest_db_and_voices` (kit name),
  `backup_holds_the_attached_files`, `backup_leaves_out_models_secrets_and_the_library_index`
  (kit name: a fake keychain filled with values, the whole zip searched for them; no model,
  log, Undo copy or library row in it), `only_finished_clips_are_in_the_backup`,
  `a_file_outside_the_voice_folder_is_left_out`, `a_link_in_the_voice_folder_is_left_out`,
  `a_file_whose_content_does_not_match_its_name_is_left_out`, `a_failed_backup_leaves_no_file`,
  `the_gallery_is_left_out_unless_asked`, `the_manifest_matches_every_entry`,
  `a_backup_reads_back_with_inspect`, `backup_create_is_for_the_main_window_only`.
- C2.5f, crates/store/src/restore_check.rs (every test starts from a backup database holding
  rows in every table, made with `Migrations::first(n)`): `a_backup_with_an_extra_trigger_is_refused`,
  `a_backup_with_an_extra_view_is_refused`, `a_backup_with_an_extra_table_is_refused`,
  `an_extra_index_is_refused`, `an_extra_column_is_refused`,
  `a_table_swapped_for_a_view_or_virtual_table_is_refused`,
  `a_backup_whose_audit_trigger_was_removed_is_refused`,
  `a_changed_trigger_body_never_reaches_the_restored_file`,
  `the_restored_files_schema_is_exactly_a_fresh_databases`,
  `a_backup_at_every_older_schema_passes` (each version from 1 to `MIGRATIONS.len()`),
  `sqlite_stat_tables_are_allowed`, `a_damaged_or_mismatched_backup_db_is_refused` (failed quick
  check; `user_version` above `MIGRATIONS.len()` or not the manifest's), `broken_foreign_keys_are_refused`,
  `search_finds_restored_messages`, `a_forged_attachment_path_is_pointed_into_the_attachments_folder`,
  `an_attachment_whose_file_is_not_in_the_backup_is_still_repointed`,
  `attachments_from_a_windows_backup_are_repointed`, `a_run_or_output_id_that_is_not_a_uuid_is_refused`,
  `restored_output_paths_never_point_outside_the_gallery` (with and without the gallery),
  `gallery_paths_from_a_windows_backup_are_repointed`, `restored_live_runs_are_interrupted`,
  `restored_runs_never_lower_or_jam_todays_spending`, `restored_pages_run_no_script_until_allowed`,
  `the_rebuilt_file_is_left_without_wal_files`.
- C2.5g, src-tauri/src/restore_rules.rs: `only_the_restore_keys_with_good_values_pass`,
  `restore_keys_are_on_the_plain_list`, `strip_secrets_leaves_no_placeholder_anywhere` (url,
  headers, arguments, environment, nested lists, an unclosed placeholder; a config without one
  gives `None`), `a_config_that_does_not_parse_becomes_empty`.
- C2.5c, crates/store/src/restore.rs (every test starts from two databases holding data, both at
  `MIGRATIONS.len()`): `a_current_file_at_another_schema_is_refused`,
  `restored_downloads_and_model_lists_are_this_computers`,
  `voice_clips_keep_their_model_when_it_is_here`, `restored_servers_not_identical_come_back_off`,
  `an_identical_server_keeps_this_computers_state`, `restored_server_configs_go_through_the_secret_rule`,
  `restored_tool_prefs_never_widen_an_identical_servers_powers` (identical servers get this
  computer's preferences, others none), `approved_folders_keep_only_paths_approved_here` (a path
  approved here for one chat never becomes approved for every chat),
  `settings_take_only_plain_preferences_from_the_backup` (a value the rule refuses keeps this
  computer's), `every_chat_pinned_instructions_stay_as_here`, `a_new_provider_address_is_reported`,
  `todays_runs_on_this_computer_stay_as_spending_stubs` (also a run in both files keeps the larger
  amounts), `sequences_never_go_back`,
  `a_restored_chat_keeps_its_model_and_folder_references`, `every_table_is_classified`,
  `the_reconciled_file_is_left_without_wal_files`, `foreign_keys_hold_after_the_reconcile`.
- C2.5d, src-tauri/src/backup/restore.rs: `stage_writes_ready_last_and_renames_the_folder`,
  `stage_refuses_a_file_whose_hash_differs` (kit name), `an_entry_longer_than_declared_is_refused`,
  `unpacking_refuses_an_attachment_whose_bytes_are_not_its_name`,
  `stage_refuses_when_space_is_short`, `a_failed_stage_leaves_nothing`,
  `a_backup_with_a_forged_schema_leaves_nothing`, `stage_refuses_while_work_runs`,
  `a_second_stage_replaces_the_first`, `key_plan_keeps_a_key_only_for_the_same_id_and_address`,
  `the_plan_holds_every_report_list`, `plan_targets_stay_inside_this_computers_folders`,
  `restored_server_cannot_read_another_servers_secret` (a backup server whose arguments,
  environment, address and headers name another server's secret; with C2.5g's real rule the
  staged config holds no placeholder), `backup_restore_refuses_an_unknown_or_old_token`,
  `a_newer_backup_is_refused_before_unpacking`, `backup_restore_is_for_the_main_window_only`.
- C2.5e, apply.rs: `pending_restore_without_ready_is_deleted_not_applied` (kit name; also an
  unfinished staging folder and a `restore-done-*` folder are removed),
  `apply_keeps_the_old_db_as_before_restore` (kit name; with `-wal` and `-shm`),
  `apply_sets_aside_checkpoints_and_writes_the_marker`, `apply_clears_only_the_planned_keys` (a
  missing entry counts as removed), `a_keychain_failure_stops_the_apply_and_keeps_the_current_db`,
  `apply_never_overwrites_a_file_already_there`, `apply_after_a_crash_halfway_finishes` (a
  test-only stop point; cases after steps 2, 3, 4 and 5, part-way through 6, before 7 and during
  8), `a_cut_cross_disk_copy_is_redone`, `files_that_cannot_be_placed_are_kept_in_a_leftover_folder`,
  `restore_on_a_fresh_data_folder_works` (kit name; also a crash just after the rename with no old
  database), `apply_writes_the_restored_notice` (addresses cut to scheme, host and port; three
  names and the count of the rest; long names cut), `an_unreadable_plan_after_the_swap_keeps_the_files`,
  `a_planned_target_outside_the_roots_is_refused`.
- C2.6: src/components/BackupRestore.test.tsx `it("shows the backup note before saving")`,
  `it("leaves the gallery box off each time")`, `it("shows what a backup holds before
  restoring")`, `it("refuses a backup from a newer version")`, `it("says when a file is not a
  backup")`, `it("keeps the dialog open while the restore gets ready")`;
  src/components/SettingsDialog.test.tsx `it("General has Back up my data and Restore from a
  backup")`.

### 4.12 How the app rules hold

- Offline, no account, no telemetry: everything is local files.
- Data stays on the computer: a backup goes only where the person saves it in a system dialog;
  restore never brings back a setting that names an address or a host (T6), and providers at a
  new address are listed before the person sends anything to them (T37).
- Secrets in the keychain: keys are never read for a backup; a restore only removes keys that
  would otherwise go to another address (BU-4), and a restored tool server never reads a saved
  secret (T36).
- Recordings thrown away unless kept: only kept voices (made with the person's consent) and
  finished clips go in; nothing from `.partial`; Talk and dictation keep no recordings, so none
  can be included.

### 4.13 What this Mac cannot check, and the owner's steps

Not checkable here: the real app (live data folder), Windows' Credential Manager and Recycle Bin,
renames on Windows, keychain prompts for entries an older build wrote, and a restore across the two
computers. Owner's steps:
1. On both computers, quit and copy the data folder somewhere safe (3.13 step 1).
2. Mac: Settings → General → Back up my data…, tick the Studio box, save to the Desktop. Open the
   zip in Finder: only manifest.json, app.db, voice/, attachments/ and gallery/.
3. Copy the zip to the PC. Restore from a backup…: the summary shows the date, version and counts.
   Restore and restart: chats, attached pictures, Studio results and voices are there; tool
   servers from the Mac are off; the bar lists services whose address is new on the PC, what came
   back off or without keys, and which keys to add again. A chat whose model is only on the Mac
   says "The model for this chat is not loaded." (or "A different model is loaded right now.")
   and points to the model list at the top of the chat, where another model can be chosen, as a
   chat does today when its model is missing; a chat whose folder is not approved on the PC shows
   "No folder · Choose" (src/components/FolderChip.tsx:22). The kit's check says such a chat
   says its model is "not on this computer"; today's words are kept, since this design changes no
   chat words. A page made in a chat waits until its scripts are allowed. The default
   instructions are the PC's own.
4. The same from the PC to the Mac. Note any keychain prompt on the Mac.
5. Restore a broken file (a .txt renamed to .zip, then a real backup with one byte changed in the
   middle): it says so and nothing changes.
6. Restore on the same computer: `app.db.before-restore-<time>` is in the data folder; Undo rows
   of replies from before the restore are gone (their copies are in `checkpoints.set-aside-<time>`).
7. Put the copied data folders back if anything looks wrong.

### 4.14 Steps and item time

| Task | What | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| C2.4 | design | T4 | - | - | - | written: this page |
| C2.5a | format, entry rules, inspect, backup_inspect | T4 | critical-builder | M | 4.5 | C2.1 (both edit src-tauri/Cargo.toml and Cargo.lock) |
| C2.5g | the app's restore rules: restore keys, secrets removed from tool servers | T4 | critical-builder | S | 3 | - |
| C2.5c | store reconcile with this computer | T4 | critical-builder | L | 7 | A1.5a |
| C2.5f | clean database rebuilt from the schema steps, rows copied, paths, ids and spending cleaned | T4 | critical-builder | L | 7 | A1.5a |
| C2.5b | writer, backup_create, backup_overview | T4 | critical-builder | L | 7 | C2.5a, A1.5a |
| C2.5d | staging, key plan, report, backup_restore | T4 | critical-builder | L | 7 | C2.5a, C2.5c, C2.5f, C2.5g |
| C2.5e | apply at start, journal | T4 | critical-builder | L | 7 | C2.5a, A1.5a, A1.5b, A1.5c |
| C2.6 | Settings UI | T2 | builder | M | 2.5 | C2.5a, C2.5b, C2.5d, C2.2, E1.1, E1.2 |
| C2.7 | docs | T1 | small-task | S | 1 | C2.6, C2.5e, A1.8, C2.3 |

C2.7's docs, all under 0.5.0 (the kit says 0.7.0): CHANGELOG.md (Added: back up and restore;
Known limits: models, skills and keys are not in a backup; Studio's pictures and videos only when
chosen, and results from another computer without them show as missing; a restore brings back
only two preferences, the cloud context size and the notifications switch, while the theme, the
default instructions, the step limits and every other setting stay as on this computer (BU-1);
tool servers that differ come back off and without saved keys; restored pages ask before running
scripts; going back by hand to the copy kept before a restore needs the keys of changed services
added again; hashes catch damage, not a forgery, and a forged backup's history, its audit log
included, cannot be told from a real one; a restore needs the Voice folder's drive),
ARCHITECTURE.md (12 Storage: the backup file, staging, the clean rebuild and the reconcile tables
of 4.7, the apply journal, before-restore copies; 13.6 Network use: none; 15 Errors:
`backup_broken`, `backup_too_new`, `backup_busy`, `backup_token`, `restore_busy`,
`restore_space`, and the `RestoreFailed` reasons Keychain, Incomplete, Unreadable and Partial),
SECURITY.md (what a backup holds and that it is private; a backup is untrusted input and what a
restore rebuilds and keeps, BU-1; keys never in a backup and removed when a service's address
changes, BU-4; where before-restore copies are), README.md (one line), docs/SPEC.md (the two
buttons in "Your chats and data", and under Safety one line: a restore never brings back what lets
the model do more), docs/MILESTONES.md (manual test block "0.5.0 Back up and restore" with the
steps of 4.13), e2e/preview/README.md (`?backup=` and the c2 screens).

The kit's C2.5 is one task; it is seven here because one would be far over T4 L. The kit's own
test names are kept where they exist (the_db_copy_is_consistent_while_writes_happen moves to
A1.5a's copy routine). Defining the pending-restore format in C2.5a lets staging and applying be
built side by side, and the store's two halves (C2.5c, C2.5f) and the app's rules (C2.5g) are
built side by side too. Longest chain inside the item: C2.5c (or C2.5f) 7 + C2.5d 7 + C2.6 2.5 +
C2.7 1 = 17.5 h; item time 17.5 x 1.2 = **21.0 h**. Under 24 h: built.

---

## 5. B8: the reply's file changes as a card, Redo, View changes

### 5.1 What the person gets

- Under a reply that changed files, a small card like the tool cards: a file icon, "2 files
  changed", the file names on one line, Undo on the right.
- After Undo, the card says "Undone" and offers Redo for 30 seconds. Redo puts back only files
  still exactly as Undo left them and says which it left alone.
- View changes shows what the reply changed in a text file, read-only.

### 5.2 Today

- `undo` (crates/tools/src/checkpoint.rs:517-580) checks each file with `still_as_left`
  (:665-674), which reads and hashes the whole file, then restores the before copy or moves a
  created file to the Trash. An entry keeps only the hash of what the reply wrote
  (checkpoint.rs:58-67). `MAX_FILE_BYTES` is 100 MB (:25). The list is `turn.json`, VERSION 1
  (:31-32, :254-263). Prune counts every file in a turn folder (:265-274, :592-660).
- `write_atomic` (crates/tools/src/files.rs:1352-1371); `unified_diff` is private (:280-296);
  `MAX_DIFF_CHARS` 200,000 (:66); `Disposal` (:99-110).
- `undo_reply_changes` (src-tauri/src/checkpoints.rs:60-86): main window first, refused while a
  reply runs, the message must belong to the chat.
- `ReplyChangesRow` (src/components/ReplyChanges.tsx:89-159) is a plain line and a button
  (:120-143); after Undo it calls `openChat` (:111-114). The tool card is rounded-2xl with a shadow
  and an icon tile (src/components/ToolCallCard.tsx:250, :262) until B7.2 lightens it.
- Words: `UNDO` (src/lib/words.ts:4017-4053). `ipc.undoReplyChanges` (src/lib/ipc.ts:138-139),
  mock case (e2e/preview/mock/ipc.ts:1189-1191).

### 5.3 Redo in the checkpoint store (B8.2)

- `struct RedoCopy { blob: String, sha256: String }`; `Entry` gains
  `#[serde(default, skip_serializing_if = "Option::is_none")] redo: Option<RedoCopy>`. VERSION
  stays 1; old lists load; older apps ignore the field.
- Undo reads each file **once**: `read_as_left(path, after)` returns `Absent`, `Bytes(content)`
  (a regular file of at most `max_file` bytes whose hash equals `after`), `TooLarge` (matches, but
  hashed while streaming and not kept), or "not as left". For `Bytes`, before the person's file is
  touched, the bytes go to `redo-<entry index>.bin` in the turn folder (`write_atomic`) and
  `redo` is set. A failed redo copy never stops the Undo. The kit reads the file a second time
  after `still_as_left`; reading once means the kept bytes are exactly the bytes that matched.
- `pub fn redo(&self, chat, first_message_id, disposal) -> UndoReport`: under the lock; nothing
  while that reply runs; entries in recorded order, only those undone. The guard is the kit's
  `still_as_undone(path, before)`, the mirror of `still_as_left`:
  - edited: the file must be a regular file equal to the before copy; created: the file must be
    absent; deleted by the reply: the file must be a regular file equal to the before copy;
    otherwise skipped with `SkipWhy::ChangedSince` (worded "it changed after the undo");
  - edited or created: no redo copy → `SkipWhy::NoCopy`; a blob that cannot be read or whose
    hash differs from `redo.sha256` or `after` → `SkipWhy::CopyMissing`; else written back
    (`restored`);
  - deleted by the reply: moved to the Trash again (`removed`);
  - after each success: `undone = false`, the blob removed, `redo = None`; `undone_at = None` when
    anything was redone; the list saved. The report reuses `UndoReport` and `SkipWhy` as they are
    (crates/tools/src/checkpoint.rs:160-183).
- `redo_reply_changes(window, state, chat_id, first_message_id) -> UndoReportDto`, written like
  `undo_reply_changes`, with `tools::Disposal::Trash`, in every place (no contract.json).

### 5.4 The card (B8.1) and Redo in it (B8.3)

- B8.1: the row becomes a card with B7.2's lighter tool-card look (if B7.2 has not merged, the
  tool card's classes as they are then, said in the report): FileText icon, `UNDO.changed`, the
  names in one `min-w-0 truncate` line with every full path in a `title` tooltip, Undo on the
  right (`ml-auto shrink-0`). A reply that only removed folders or moved files keeps
  `UNDO.othersOnly`. After Undo: `UNDO.undoneShort`. The kit cites the row as
  ReplyChanges.tsx:89-170; today it is :89-159.
- B8.3: after a successful Undo a deadline of now + 30,000 ms is kept in a module-level `Map` keyed
  `<chatId>:<firstMessageId>`. The kit keeps it in component state; the Undo handler calls
  `openChat` (ReplyChanges.tsx:110-114), and a map outside the component still holds the deadline
  if the row is drawn again, while nothing is stored on disk, as the kit wants. While the card
  says Undone and the deadline is ahead, a **Redo** button (`CARD_BUTTON`, Redo2 icon) calls
  `ipc.redoReplyChanges`, shows `UNDO.redoReport` in a `role="status"` line, clears the deadline
  and calls `openChat`. A timer hides Redo at the deadline. Disabled while a reply is written. A
  reply already undone when the row first appears (after a restart) shows Undone and no Redo.

### 5.5 View changes (B8.4)

- `unified_diff` becomes `pub(crate)`.
- `Checkpoints::diff(chat, first_message_id, path) -> Result<String, DiffError>` with `NotInReply,
  NoCopy, ChangedSince, NotText, TooLarge`: the entry with exactly that path; old text is the
  before copy (hash checked; empty for a created file); new text is the redo copy when the entry is
  undone, else the file itself while it is as the reply left it (empty for a deleted file); both
  UTF-8; cut at `MAX_DIFF_CHARS` with a last line saying so.
- `reply_change_diff(window, state, chat_id, first_message_id, path) -> String`, main window first,
  in every place.
- As the kit says, a **View changes** link in the card opens a `ListDialog` with one read-only
  `<pre>` per file of the reply (each asked for with `reply_change_diff`), or the line saying why
  that file's changes cannot be shown. The `<pre>` scrolls inside the dialog; at 720x480 the
  dialog scrolls and nothing is cut off.

### 5.6 Words

The kit gives B8's words as new keys of the 0.4.0 `UNDO` block (build-kit/sections/B1-chat-design.md,
B8, Words): `changed`, `undoneShort`, `redo`, `redoReport`, `changedSinceUndo`, `viewChanges`,
`notText`. They are added word for word under a `// [0.5.0 B8.1]` comment (B8.1: `changed`,
`undoneShort`; B8.3: `redo`, `redoReport`, `changedSinceUndo`; B8.4: `viewChanges`, `notText`).
`redoReport` already words `NoCopy` and `CopyMissing` through `UNDO.skipped`. B8.4 adds the keys
the kit lacks, under `// [0.5.0 B8.4]`:
- `diffTitle`: "Changes in this reply"; `close`: "Close"
- `diffChanged`: "This file changed after the reply, so its changes can't be shown."
- `diffNoCopy`: "No copy of this file was kept, so its changes can't be shown."
- `diffTooLarge`: "This file is too large to show its changes."
- `diffCut`: "Only the start of the changes is shown."

### 5.7 Tests

- B8.2, crates/tools/src/checkpoint.rs: `undo_keeps_a_copy_of_what_the_reply_wrote_for_redo`,
  `redo_puts_back_what_the_reply_wrote_after_an_undo`,
  `redo_moves_a_file_the_reply_deleted_to_the_trash_again`,
  `redo_leaves_a_file_changed_after_the_undo`, `redo_without_an_undo_does_nothing`,
  `a_file_over_the_limit_is_not_kept_for_redo`, `undo_after_redo_works_again`,
  `a_list_saved_without_redo_copies_still_loads_and_undoes`, `an_unknown_field_in_a_list_is_ignored`,
  `a_reply_that_is_still_running_cannot_be_redone`, `redo_refuses_a_link_where_the_file_was`,
  `a_redo_copy_with_a_wrong_hash_is_not_written`; src-tauri/src/checkpoints.rs
  `redo_reply_changes_is_for_the_main_window_only`, `redo_is_refused_while_a_reply_is_written`.
- B8.1, src/components/ReplyChanges.test.tsx: `it("B8: shows a card with 2 files changed, the
  names on one line, and Undo")` (kit name), `it("B8: a long list of names is cut short with
  every path in the tooltip")`, `it("B8: a reply that only removed folders keeps the plain
  line")`.
- B8.3 (fake timers): `it("B8: after Undo shows Undone and Redo for 30 seconds")` (kit name),
  `it("B8: Redo calls redoReplyChanges and shows its report")` (kit name), `it("B8: a file
  changed after the undo is named in the line")`, `it("B8: Redo is still offered when the chat
  is drawn again")`, `it("B8: a reply undone before the row appeared has no Redo")`.
- B8.4: checkpoint.rs `diff_shows_what_the_reply_changed_in_a_text_file`,
  `diff_of_a_binary_file_says_it_is_not_text`, `diff_refuses_a_path_the_reply_did_not_change`,
  `diff_after_an_undo_uses_the_redo_copy`, `diff_of_a_file_changed_since_says_so`; checkpoints.rs
  `reply_change_diff_is_for_the_main_window_only`; ReplyChanges.test.tsx `it("B8: View changes
  shows the diff read-only")`.
- Preview: `b8-card` (B8.1), `b8-undone` (B8.3), `b8-diff` (B8.4) at the three sizes, light and
  dark, `--strict`.

### 5.8 App rules, this Mac, the owner's steps

- Rules: all local; redo copies are copies of what the reply itself wrote, kept in the turn folder
  inside the app's data folder and pruned with it (they count towards the 2 GiB limit); nothing is
  logged about file content.
- Not checkable here: the real app, the Windows Recycle Bin. Owner's steps (PC and Mac):
  1. In a chat with an approved test folder, ask the model to edit one file, create one and delete
     one.
  2. Undo: the card says Undone and shows Redo. Within 30 seconds press Redo: the edit and the new
     file are back, and the deleted file is in the Trash or Recycle Bin again.
  3. Undo again, change one of the files by hand, press Redo: that file is left alone and the line
     says so.
  4. Undo and wait 30 seconds: Redo goes away. Restart: no Redo.
  5. View changes on an edited text file shows the diff; on a picture it says it is not text.
  6. At a 720x480 window, the card's names are cut short with every path in the tooltip.

### 5.9 Steps and item time

| Task | What | Tier | Agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|---|
| B8.1 | the card (kit effort S) | T2 | builder | S | 1.5 | B7.2, B3.3 |
| B8.2 | Redo in the store, redo_reply_changes | T4 | critical-builder | M | 4.5 | - |
| B8.3 | Redo in the card, 30 s (kit effort S) | T2 | builder | S | 1.5 | B8.1, B8.2 |
| B8.4 | View changes (the kit's "Later" list; built here) | T3 | heavy-builder | M | 3 | B8.2, B8.3 |
| B8.5 | docs | T1 | small-task | S | 1 | B8.3, B8.4, C2.7 |

B8.5's docs, all under 0.5.0 (the kit says 0.6.0): CHANGELOG.md (Added: the changes card, Redo
for 30 seconds, View changes; Known limits as the kit lists them), ARCHITECTURE.md
(`redo_reply_changes` and `reply_change_diff` beside `undo_reply_changes`; the redo copy in the
turn folder and the optional field), SECURITY.md (redo copies are what the reply wrote, kept with
the turn under the same 30-day and 2 GB limits, never leaving the computer), docs/SPEC.md (the kit
says "next to the Undo file changes entry", but SPEC.md has no such entry today, so B8.5 adds one
line for Undo, Redo and View changes), docs/MILESTONES.md (manual test block "0.5.0 Undo and
Redo" with the steps of 5.8), e2e/preview/README.md (the b8 screens).

Longest chain inside the item: B8.2 4.5 + B8.3 1.5 + B8.4 3 + B8.5 1 = 10 h; item time
10 x 1.2 = **12.0 h**. Under 24 h: built.

---

## 6. All tasks in build order

| Order | Task | Tier | Hours | Depends on |
|---|---|---|---|---|
| 1000 | A1.5a | T4 | 4.5 | A1.1 |
| 1001 | A1.5c | T4 | 4.5 | - |
| 1002 | A1.6 | T3 | 3 | A1.2 |
| 1003 | B8.2 | T4 | 4.5 | - |
| 1004 | C2.5a | T4 | 4.5 | C2.1 |
| 1005 | C2.5g | T4 | 3 | - |
| 1006 | C2.5c | T4 | 7 | A1.5a |
| 1007 | C2.5f | T4 | 7 | A1.5a |
| 1008 | A1.7 | T2 | 2.5 | A1.5a, A1.6 |
| 1009 | A1.5b | T4 | 4.5 | A1.2, A1.5a, A1.5c |
| 1010 | B8.1 | T2 | 1.5 | B7.2, B3.3 |
| 1011 | C2.5b | T4 | 7 | C2.5a, A1.5a |
| 1012 | C2.5d | T4 | 7 | C2.5a, C2.5c, C2.5f, C2.5g |
| 1013 | C2.5e | T4 | 7 | C2.5a, A1.5a, A1.5b, A1.5c |
| 1014 | B8.3 | T2 | 1.5 | B8.1, B8.2 |
| 1015 | A1.8 | T1 | 1 | A1.5b, A1.7, docs editors below |
| 1016 | C2.6 | T2 | 2.5 | C2.5a, C2.5b, C2.5d, C2.2, E1.1, E1.2 |
| 1017 | B8.4 | T3 | 3 | B8.2, B8.3 |
| 1018 | C2.7 | T1 | 1 | C2.6, C2.5e, A1.8, C2.3 |
| 1019 | B8.5 | T1 | 1 | B8.3, B8.4, C2.7 |

20 tasks, 77.5 helper hours. Files edited by more than one task and not on the shared list are
chained:
- crates/store/src/lib.rs (A1.1, then A1.5a, which declares copy, restore and restore_check;
  C2.5c and C2.5f fill the two empty files and do not edit lib.rs) and crates/store/src/actor.rs
  (A1.1, then A1.5a, only if A1.1's copy helper moves);
- crates/store/src/schema.rs (A1.1, then C2.5f, which waits for A1.5a and so for A1.1; C2.5f
  changes one attribute; other plans' schema steps in this file are ordered by the main session);
- src-tauri/Cargo.toml and Cargo.lock (C2.1, then C2.5a; `zip` is already in the lock through
  crates/tools, runtime, reverse and browser, so THIRD-PARTY-NOTICES.md should not change);
- src-tauri/src/start_notice.rs (A1.5a, then A1.7); src-tauri/src/logging.rs (A1.2, then A1.6);
  src-tauri/src/startup_failure.rs (A1.2, then A1.5b);
- src-tauri/src/backup/ (C2.5a creates the four files; then write.rs is C2.5b's, restore.rs
  C2.5d's, apply.rs C2.5e's, one task each);
- crates/tools/src/checkpoint.rs and src-tauri/src/checkpoints.rs (B8.2, then B8.4);
- src/components/ReplyChanges.tsx and its test (B8.1, B8.3, B8.4 in that order);
- src/components/SettingsDialog.tsx and its test (E1.1, E1.2, C2.2, then C2.6; the other added
  plans' tasks that edit it are ordered by the main session);
- the docs outside the shared list: SECURITY.md, docs/SPEC.md, docs/MILESTONES.md and
  e2e/preview/README.md. The three docs tasks are chained (A1.8, C2.7, B8.5), and A1.8 also
  waits for every 0.5.0 task in tasks-all that edits one of them and is built now: A1.3, A2.1,
  A4, A8.2, A10, B1.1, B1.2, B1.3, B2.1, B3.1, B4.1, B5.1, B12, B13.1, B18.1, B18.3, B20.3, C2.3,
  E1.1, E8.3, E10.2, E10.5. Docs tasks of other added plans that edit the same files are ordered
  by the main session.

One task each, so no chain inside this page: crates/store/src/error.rs (A1.5a),
src-tauri/src/restore_rules.rs (C2.5g), src-tauri/src/downloads.rs (C2.5d; the studio plan
orders it between its own tasks). No task on this page edits src-tauri/src/models_cmd.rs or
src-tauri/src/mcp_cmd.rs: C2.5g reads models_cmd.rs in a test only.

The UI tasks do not edit e2e/preview/README.md or e2e/preview/mock/data.ts: their flags are
read in e2e/preview/mock/ipc.ts and the docs tasks write the README. The B8 screens use the mock
chat that already has file changes (e2e/preview/mock/chats.ts:218, chat 5); the mock's
`undo_reply_changes` and `redo_reply_changes` cases keep which replies are undone in ipc.ts. If
B8.1 or B8.3 must still change chats.ts, that is why B8.1 waits for B3.3, the one 0.5.0 task that
edits it.

Second reviews (REVIEW ONLY by critical-builder) are worth it on A1.5a, A1.5b, A1.5c, every C2.5
task (C2.5a-C2.5g) and B8.2.

---

## 7. Risks and open questions

- **The size of C2.** Seven T4 tasks; 4.7a and 4.7b are where a mistake loses data or widens
  power. The object comparison of 4.7a and the `every_table_is_classified` test of 4.7b keep a
  newer table, trigger or column from slipping through unclassified.
- **SQLite reading a crafted file.** 4.7a follows SQLite's own advice for database files from
  elsewhere (defensive mode, untrusted schema, a quick check first, never querying virtual or
  shadow tables). A flaw in SQLite's page reading that a crafted file reaches during the quick
  check or a plain table read is outside what this design can answer; updating rusqlite brings
  SQLite's fixes (3.54.1 today).
- **Studio ids.** Runs and results are made with UUID v4 ids since the tables were added
  (manager.rs:1383, :1751, lane.rs:741). If the builder finds an older version that wrote another
  shape, an honest older backup would be refused: widen the check to that shape only and say so.
- **Second guards in the readers.** The clean pass is the guard for restored rows. A second
  guard in the readers themselves (attachments.rs:1546-1561 reading only inside
  `attachments::store_dir`; studio/commands.rs:525-549, actions.rs:267-299 and gallery.rs:588-604
  touching only paths under a gallery folder) would also cover any other way a bad path gets in.
  It is not planned on this page (other areas' files); the main session decides whether A1.5c,
  which already edits gallery.rs, adds the gallery's.
- **The sweeps change (A1.5c)** touches three areas' start-up code; Delete mode must stay exactly
  as today, and the existing sweep tests must pass unchanged.
- **Keychain prompts on macOS** when removing entries an older build wrote (src store comment at
  crates/store/src/secrets.rs:69-73): `remove` avoids reading, but the owner records any prompt.
- **`VACUUM INTO` on a read-only connection** with the bundled SQLite: the first copy test settles
  it; the fallback is written in 3.3.
- **B7.2** may not be planned or merged when B8.1 starts; the fallback is in 5.4.
- **C1's library tables** may not exist; C2.5b clears them only when present.
- **Other plans' tables.** The projects plan (C3.2a) adds a project to approved folders and pinned
  instructions; "for every chat" then means no chat and no project, and whichever of C2.5c and
  C3.2a merges second adds that condition and a test. The automation plan's `schedules` table is
  classified by whichever of C2.5c and its task merges second (restored paused). A key the engine
  plan adds to `set_setting`'s list is not restored unless it is added to `RESTORE_KEYS` with its
  check.
- **Restored pages ask each time the app starts**: allowing a page is kept in memory only
  (4.2), and every restored version carries the outside mark.
- **The dev app shares the live data folder**, so none of this is tried in the real app on this
  Mac. The owner's steps (3.13, 4.13, 5.8) are the only real-app checks.
- **`open_logs_folder`** had no `only_main_window` check (src-tauri/src/logging.rs:66-77); A1.6
  adds it, because A1.7's notices give the command more callers. Settings already calls it
  (src/components/SettingsDialog.tsx:659), and that call is unchanged.
- **Set-aside folders take disk space** and hold voices of real people; SECURITY.md (A1.8) says
  where they are and that the person may delete them.
- **Daily copies live in the data folder**, which an uninstall may remove
  (src-tauri/src/studio/gallery.rs:406-407 says so of app data); they guard against damage, the
  person's backup (C2) guards against loss.
