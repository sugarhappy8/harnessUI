//! 0.5.0 A1.2 & 0.6.5 A1.5b: the system box shown when the chat database can't be opened
//! at start-up, plus journaled recovery from a daily/upgrade copy or starting fresh when
//! the database file is damaged.
//!
//! The box appears before any window or webview exists, so its words are Rust constants
//! and helpers here rather than in `src/lib/words.ts`. Everything that decides what the
//! box says, what a button does, and how recovery finishes across a crash is pure and
//! tested; [`show`] is the thin Tauri glue.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use store::copy::{CopyCandidate, find_copies, inspect_copy, move_db_aside};
use store::{MIGRATIONS, MigrationError, StoreError};
use tauri::AppHandle;
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

use crate::set_aside::{ReplacedWhy, set_aside_checkpoints, stamp_utc, write_replaced};
use crate::start_notice::{StartNotice, add_notice};

pub const TITLE: &str = "harnessUI can't open your chats";
pub const BODY_CANNOT_OPEN: &str = "harnessUI could not open the file that holds your chats, so \
    it can't start. Your chats have not been deleted. Try again, or open the logs folder to see \
    what went wrong. If it keeps happening, open an issue on GitHub and attach the newest log \
    file.";
pub const BODY_TOO_NEW: &str = "Your chats were saved by a newer version of harnessUI, and this \
    version can't read them. Nothing was changed. Install the newest version from harnessui.site \
    to open them.";
pub const DAMAGED_NO_COPY: &str = "The file that holds your chats is damaged and there is no \
    copy to start from. harnessUI can start fresh, with no chats or settings. The damaged file \
    is kept in the app's data folder.";
pub const TRY_AGAIN: &str = "Try again";
pub const OPEN_LOGS: &str = "Open logs folder";
pub const START_FRESH: &str = "Start fresh";
pub const QUIT: &str = "Quit";

const RECOVERY_JOURNAL_FILE: &str = "recovery.json";
const MAX_COPIES_TO_TRY: usize = 5;

/// Why the database could not be opened, as far as the box is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A newer version of the app wrote the database; this one can't read it.
    TooNew,
    /// The file is corrupt or not a database (recovery from a copy or fresh start offered).
    Damaged,
    /// Anything else: locked, missing permissions, or an upgrade failed on a healthy file.
    CannotOpen,
}

/// What the person chose in the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    TryAgain,
    OpenLogs,
    UseCopy,
    StartFresh,
    Quit,
}

/// Managed while the box is open, in place of the app's state: no window and no other
/// state exists, and the single-instance callback leaves the box alone (lib.rs).
pub struct StartupFailed;

/// Recovery journal persisted in `<data>/recovery.json` so a crash halfway finishes at the
/// next start (0.6.5 A1.5b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryJournal {
    choice: RecoveryKind,
    copy: Option<PathBuf>,
    copy_date: Option<String>,
    stamp: String,
    started_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum RecoveryKind {
    Copy,
    Fresh,
}

/// Classifies an open/migration error into `TooNew`, `Damaged`, or `CannotOpen`.
pub fn classify(err: &StoreError) -> Kind {
    match err {
        StoreError::Migration(e) if matches!(**e, MigrationError::TooNew { .. }) => Kind::TooNew,
        e if e.is_damaged() => Kind::Damaged,
        _ => Kind::CannotOpen,
    }
}

/// Formats a timestamp as e.g. `"8 December 2026"` for the start-up dialog.
pub fn format_box_date(ts: jiff::Timestamp) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let z = ts.to_zoned(jiff::tz::TimeZone::UTC);
    let month = MONTHS[usize::try_from(z.month() - 1).unwrap_or(0).min(11)];
    format!("{} {} {}", z.day(), month, z.year())
}

/// Formats a timestamp as `YYYY-MM-DD` for `StartNotice::FromCopy`.
fn iso_date(ts: jiff::Timestamp) -> String {
    ts.strftime("%Y-%m-%d").to_string()
}

pub fn damaged_with_copy_body(date: &str) -> String {
    format!(
        "The file that holds your chats is damaged. harnessUI can start from the copy it made on \
         {date}; chats from after that day are not in it. Or it can start fresh, with no chats or \
         settings. Either way the damaged file is kept in the app's data folder."
    )
}

pub fn use_copy_button(date: &str) -> String {
    format!("Use the copy from {date}")
}

/// The text of the box for non-damaged failures.
pub fn body(kind: Kind) -> &'static str {
    match kind {
        Kind::TooNew => BODY_TOO_NEW,
        Kind::Damaged => DAMAGED_NO_COPY,
        Kind::CannotOpen => BODY_CANNOT_OPEN,
    }
}

/// The buttons of the box for non-damaged failures.
pub fn buttons(kind: Kind) -> MessageDialogButtons {
    match kind {
        Kind::TooNew => MessageDialogButtons::OkCancelCustom(OPEN_LOGS.into(), QUIT.into()),
        Kind::Damaged => MessageDialogButtons::YesNoCancelCustom(
            START_FRESH.into(),
            OPEN_LOGS.into(),
            QUIT.into(),
        ),
        Kind::CannotOpen => {
            MessageDialogButtons::YesNoCancelCustom(TRY_AGAIN.into(), OPEN_LOGS.into(), QUIT.into())
        }
    }
}

/// Finds the newest verified copy in `data_dir` whose schema version this app can open
/// (checking at most 5 candidates).
pub fn find_good_copy(data_dir: &Path, db_name: &str) -> Option<CopyCandidate> {
    let max_version = u32::try_from(MIGRATIONS.len()).unwrap_or(u32::MAX);
    for candidate in find_copies(data_dir, db_name)
        .into_iter()
        .take(MAX_COPIES_TO_TRY)
    {
        if let Ok(info) = inspect_copy(&candidate.path)
            && info.user_version <= max_version
        {
            return Some(candidate);
        }
    }
    None
}

/// Maps a dialog result to a [`Choice`]. `copy_label` is `Some(use_copy_button(date))` when
/// a copy button was offered.
pub fn choice_for(result: &MessageDialogResult, copy_label: Option<&str>) -> Choice {
    match result {
        MessageDialogResult::Custom(label) if copy_label.is_some_and(|c| c == label) => {
            Choice::UseCopy
        }
        MessageDialogResult::Custom(label) if label == START_FRESH => Choice::StartFresh,
        MessageDialogResult::Custom(label) if label == TRY_AGAIN => Choice::TryAgain,
        MessageDialogResult::Custom(label) if label == OPEN_LOGS => Choice::OpenLogs,
        _ => Choice::Quit,
    }
}

/// Maps a dialog result for non-damaged boxes.
pub fn choice(result: &MessageDialogResult) -> Choice {
    choice_for(result, None)
}

fn journal_path(data_dir: &Path) -> PathBuf {
    data_dir.join(RECOVERY_JOURNAL_FILE)
}

fn write_journal(data_dir: &Path, journal: &RecoveryJournal) -> std::io::Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let bytes = serde_json::to_vec(journal).map_err(std::io::Error::other)?;
    let path = journal_path(data_dir);
    let tmp = path.with_extension(format!("json.tmp.{}", uuid::Uuid::new_v4()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        use std::io::Write as _;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Copies `src` to `<db_path>.partial`, syncs to disk, and renames to `db_path`. Never moves
/// or deletes `src`.
fn copy_file_atomic(src: &Path, dest: &Path) -> std::io::Result<()> {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".partial");
    let partial = PathBuf::from(os);
    let _ = std::fs::remove_file(&partial);
    let res = (|| -> std::io::Result<()> {
        std::fs::copy(src, &partial)?;
        std::fs::OpenOptions::new()
            .write(true)
            .open(&partial)?
            .sync_all()?;
        std::fs::rename(&partial, dest)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    res
}

/// Executes every remaining step of `journal` idempotently.
fn apply_journal(data_dir: &Path, db_name: &str, journal: &RecoveryJournal) -> std::io::Result<()> {
    let why = match journal.choice {
        RecoveryKind::Copy => ReplacedWhy::Copy,
        RecoveryKind::Fresh => ReplacedWhy::Fresh,
    };
    // Step 2: write replaced.json before touching app.db so sweeps enter set-aside mode.
    write_replaced(data_dir, why, journal.started_at_ms)?;
    // Step 3: set aside undo checkpoints.
    set_aside_checkpoints(data_dir, &journal.stamp)?;
    // Step 4: move damaged app.db (+ -wal and -shm) aside (idempotent if already moved).
    let db_path = data_dir.join(db_name);
    let damaged_name = format!("{db_name}.damaged-{}", journal.stamp);
    move_db_aside(&db_path, &damaged_name)?;
    // Step 5: for Copy, copy the chosen snapshot into place (never moving the copy).
    if journal.choice == RecoveryKind::Copy
        && !db_path.exists()
        && let Some(ref copy_path) = journal.copy
    {
        copy_file_atomic(copy_path, &db_path)?;
    }
    // Step 6: persist start notice (deduped by add_notice).
    let notice = match journal.choice {
        RecoveryKind::Copy => StartNotice::FromCopy {
            copy_date: journal.copy_date.clone().unwrap_or_default(),
            damaged_name,
        },
        RecoveryKind::Fresh => StartNotice::Fresh { damaged_name },
    };
    add_notice(data_dir, notice)?;
    // Step 7: remove the recovery journal.
    let _ = std::fs::remove_file(journal_path(data_dir));
    Ok(())
}

/// Runs a full journaled recovery for either `Some(copy)` or starting fresh (`None`).
pub fn run_recovery(
    data_dir: &Path,
    db_name: &str,
    copy: Option<&CopyCandidate>,
    now_ms: i64,
) -> std::io::Result<()> {
    // Verify copy exists before writing the journal so a missing copy changes nothing.
    if let Some(c) = copy
        && !c.path.is_file()
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "chosen database copy no longer exists",
        ));
    }
    let journal = RecoveryJournal {
        choice: if copy.is_some() {
            RecoveryKind::Copy
        } else {
            RecoveryKind::Fresh
        },
        copy: copy.map(|c| c.path.clone()),
        copy_date: copy.map(|c| iso_date(c.made)),
        stamp: stamp_utc(now_ms),
        started_at_ms: now_ms,
    };
    write_journal(data_dir, &journal)?;
    apply_journal(data_dir, db_name, &journal)
}

/// Finishes any interrupted recovery journal found in `data_dir` at startup before the
/// database opens (0.6.5 A1.5b). Returns `Ok(true)` if a journal was present and completed.
pub fn finish_recovery(data_dir: &Path, db_name: &str) -> std::io::Result<bool> {
    let path = journal_path(data_dir);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let journal: RecoveryJournal = match serde_json::from_slice(&bytes) {
        Ok(j) => j,
        Err(e) => {
            tracing::warn!("ignoring unreadable recovery.json: {e}");
            let _ = std::fs::remove_file(&path);
            return Ok(false);
        }
    };
    apply_journal(data_dir, db_name, &journal)?;
    Ok(true)
}

/// Shows the start-up box and acts on the choice. Returns at once: setup runs on the main
/// thread, where the dialog plugin's `blocking_show` must not be used.
pub fn show(app: &AppHandle, kind: Kind, data_dir: PathBuf, db_name: &'static str) {
    let handle = app.clone();
    if kind == Kind::Damaged {
        let candidate = find_good_copy(&data_dir, db_name);
        let (msg, btns, copy_label) = match &candidate {
            Some(c) => {
                let date = format_box_date(c.made);
                let use_btn = use_copy_button(&date);
                (
                    damaged_with_copy_body(&date),
                    MessageDialogButtons::YesNoCancelCustom(
                        use_btn.clone(),
                        START_FRESH.into(),
                        QUIT.into(),
                    ),
                    Some(use_btn),
                )
            }
            None => (DAMAGED_NO_COPY.to_owned(), buttons(Kind::Damaged), None),
        };
        app.dialog()
            .message(msg)
            .title(TITLE)
            .kind(MessageDialogKind::Error)
            .buttons(btns)
            .show_with_result(move |result| {
                let picked = choice_for(&result, copy_label.as_deref());
                tracing::info!(?kind, choice = ?picked, "start-up box answered");
                match picked {
                    Choice::UseCopy => {
                        let now_ms = jiff::Timestamp::now().as_millisecond();
                        if let Err(e) = run_recovery(&data_dir, db_name, candidate.as_ref(), now_ms)
                        {
                            tracing::error!("database recovery from copy failed: {e}");
                            show(&handle, Kind::CannotOpen, data_dir, db_name);
                        } else {
                            handle.restart();
                        }
                    }
                    Choice::StartFresh => {
                        let now_ms = jiff::Timestamp::now().as_millisecond();
                        if let Err(e) = run_recovery(&data_dir, db_name, None, now_ms) {
                            tracing::error!("fresh database recovery failed: {e}");
                            show(&handle, Kind::CannotOpen, data_dir, db_name);
                        } else {
                            handle.restart();
                        }
                    }
                    Choice::OpenLogs => {
                        if let Err(e) = crate::logging::open_logs_dir(&handle) {
                            tracing::warn!("could not open the logs folder: {e}");
                        }
                        show(&handle, Kind::Damaged, data_dir, db_name);
                    }
                    Choice::TryAgain => handle.restart(),
                    Choice::Quit => handle.exit(1),
                }
            });
        return;
    }

    app.dialog()
        .message(body(kind))
        .title(TITLE)
        .kind(MessageDialogKind::Error)
        .buttons(buttons(kind))
        .show_with_result(move |result| {
            let picked = choice(&result);
            tracing::info!(?kind, choice = ?picked, "start-up box answered");
            match picked {
                Choice::TryAgain => handle.restart(),
                Choice::OpenLogs => {
                    if let Err(e) = crate::logging::open_logs_dir(&handle) {
                        tracing::warn!("could not open the logs folder: {e}");
                    }
                    show(&handle, kind, data_dir, db_name);
                }
                Choice::UseCopy | Choice::StartFresh | Choice::Quit => handle.exit(1),
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use store::copy::CopyKind;
    use store::{NewChat, Store};
    use tempfile::TempDir;

    fn all_words() -> [&'static str; 8] {
        [
            TITLE,
            BODY_CANNOT_OPEN,
            BODY_TOO_NEW,
            DAMAGED_NO_COPY,
            TRY_AGAIN,
            OPEN_LOGS,
            START_FRESH,
            QUIT,
        ]
    }

    #[test]
    fn too_new_gets_its_own_words() {
        let err = StoreError::Migration(Box::new(MigrationError::TooNew {
            found: 99,
            known: 11,
        }));
        assert_eq!(classify(&err), Kind::TooNew);
        assert!(body(Kind::TooNew).contains("newer version"));
        assert!(matches!(
            buttons(Kind::TooNew),
            MessageDialogButtons::OkCancelCustom(ref open, ref quit)
                if open == OPEN_LOGS && quit == QUIT
        ));
        assert_ne!(body(Kind::TooNew), body(Kind::CannotOpen));
    }

    #[test]
    fn other_failures_get_the_general_words() {
        let failures = [
            StoreError::Io(std::io::Error::other("is a directory")),
            StoreError::Corrupt("file is not a database".into()),
        ];
        for err in &failures {
            assert_eq!(classify(err), Kind::CannotOpen, "{err}");
        }
        assert_eq!(body(Kind::CannotOpen), BODY_CANNOT_OPEN);
        assert_eq!(body(Kind::TooNew), BODY_TOO_NEW);
        assert!(matches!(
            buttons(Kind::CannotOpen),
            MessageDialogButtons::YesNoCancelCustom(ref again, ref open, ref quit)
                if again == TRY_AGAIN && open == OPEN_LOGS && quit == QUIT
        ));
    }

    #[test]
    fn buttons_map_to_choices() {
        let custom = |s: &str| MessageDialogResult::Custom(s.to_string());
        assert_eq!(choice(&custom("Try again")), Choice::TryAgain);
        assert_eq!(choice(&custom("Open logs folder")), Choice::OpenLogs);
        assert_eq!(choice(&custom(TRY_AGAIN)), Choice::TryAgain);
        assert_eq!(choice(&custom(OPEN_LOGS)), Choice::OpenLogs);
        assert_eq!(choice(&custom("Quit")), Choice::Quit);
        assert_eq!(choice(&MessageDialogResult::Cancel), Choice::Quit);
        assert_eq!(choice(&MessageDialogResult::No), Choice::Quit);
        assert_eq!(choice(&custom("x")), Choice::Quit);
    }

    #[test]
    fn words_are_plain_and_complete() {
        for word in all_words() {
            assert!(!word.trim().is_empty(), "a word is empty");
            assert!(!word.contains("  "), "{word:?} has a double space");
            for banned in ["SQLite", "schema", "migration", "{", "Ctrl+"] {
                assert!(
                    !word.to_lowercase().contains(&banned.to_lowercase()),
                    "{word:?} contains {banned:?}"
                );
            }
        }
        for body in [BODY_CANNOT_OPEN, BODY_TOO_NEW, DAMAGED_NO_COPY] {
            assert!(
                body.ends_with('.'),
                "{body:?} does not end with a full stop"
            );
        }
        assert_ne!(TRY_AGAIN, OPEN_LOGS);
        assert_ne!(OPEN_LOGS, QUIT);
        assert_ne!(TRY_AGAIN, QUIT);
        assert_ne!(START_FRESH, OPEN_LOGS);
    }

    #[test]
    fn damaged_words_are_plain_and_complete() {
        let body = damaged_with_copy_body("8 December 2026");
        let btn = use_copy_button("8 December 2026");
        assert!(body.contains("8 December 2026"));
        assert!(body.ends_with('.'));
        assert_eq!(btn, "Use the copy from 8 December 2026");
        for banned in ["SQLite", "schema", "migration", "{", "Ctrl+"] {
            assert!(!body.to_lowercase().contains(&banned.to_lowercase()));
            assert!(!btn.to_lowercase().contains(&banned.to_lowercase()));
        }
    }

    #[tokio::test]
    async fn a_file_that_is_not_a_database_is_damaged() {
        let dir = TempDir::new().expect("dir");
        let path = dir.path().join("app.db");
        std::fs::write(&path, b"not a sqlite file at all").unwrap();
        let err = Store::open(&path).await.expect_err("damaged");
        assert_eq!(classify(&err), Kind::Damaged);
    }

    #[test]
    fn damaged_buttons_map_to_choices_with_and_without_a_copy() {
        let custom = |s: &str| MessageDialogResult::Custom(s.to_string());
        let btn = use_copy_button("8 December 2026");
        assert_eq!(choice_for(&custom(&btn), Some(&btn)), Choice::UseCopy);
        assert_eq!(
            choice_for(&custom(START_FRESH), Some(&btn)),
            Choice::StartFresh
        );
        assert_eq!(choice_for(&custom(QUIT), Some(&btn)), Choice::Quit);
        assert_eq!(choice_for(&custom(START_FRESH), None), Choice::StartFresh);
        assert_eq!(choice_for(&custom(OPEN_LOGS), None), Choice::OpenLogs);
    }

    #[tokio::test]
    async fn the_newest_good_copy_is_offered_and_damaged_copy_skipped() {
        let dir = TempDir::new().expect("dir");
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();

        let good_db = backups.join("app-2026-12-14.db");
        let s = Store::open(&good_db).await.expect("open");
        drop(s);

        let bad_db = backups.join("app-2026-12-15.db");
        std::fs::write(&bad_db, b"corrupt daily copy").unwrap();

        let found = find_good_copy(dir.path(), "app.db").expect("good copy");
        assert_eq!(found.path, good_db);
        assert_eq!(found.kind, CopyKind::Daily);
    }

    #[tokio::test]
    async fn use_copy_and_crash_resume_work_cleanly() {
        let dir = TempDir::new().expect("dir");
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();

        let seed_path = dir.path().join("seed.db");
        let copy_path = backups.join("app-2026-12-15.db");
        {
            let s = Store::open(&seed_path).await.expect("open seed");
            s.create_chat(NewChat {
                title: "Restored chat".into(),
                ..Default::default()
            })
            .await
            .unwrap();
            store::copy::copy_database(&seed_path, &copy_path).expect("copy seed");
        }
        let _ = std::fs::remove_file(&seed_path);
        let _ = std::fs::remove_file(dir.path().join("seed.db-wal"));
        let _ = std::fs::remove_file(dir.path().join("seed.db-shm"));
        let db = dir.path().join("app.db");
        std::fs::write(&db, b"damaged bytes").unwrap();
        std::fs::write(dir.path().join("app.db-wal"), b"wal bytes").unwrap();
        std::fs::create_dir_all(dir.path().join("checkpoints").join("1")).unwrap();

        let candidate = find_good_copy(dir.path(), "app.db").expect("copy");
        run_recovery(dir.path(), "app.db", Some(&candidate), 1_765_886_400_000).expect("recover");

        // Copy itself is still untouched; damaged db + wal moved aside; checkpoints set aside;
        // replaced marker + start notice written.
        assert!(copy_path.exists());
        assert!(dir.path().join("app.db.damaged-20251216-120000").exists());
        assert!(
            dir.path()
                .join("app.db.damaged-20251216-120000-wal")
                .exists()
        );
        assert!(!dir.path().join("checkpoints").exists());
        assert!(crate::set_aside::read_replaced(dir.path()).is_some());
        let notices = crate::start_notice::take_notices(dir.path());
        assert_eq!(notices.len(), 1);
        assert!(matches!(notices[0], StartNotice::FromCopy { .. }));

        // Recovered app.db opens and has the copy's chat.
        let opened = Store::open(&db).await.expect("open recovered");
        let chats = opened
            .list_chats(store::ListChats::default())
            .await
            .unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].title, "Restored chat");

        // Interrupted journal finishes idempotently on restart.
        let j = RecoveryJournal {
            choice: RecoveryKind::Fresh,
            copy: None,
            copy_date: None,
            stamp: "20261216-120001".into(),
            started_at_ms: 1_765_886_401_000,
        };
        drop(opened);
        write_journal(dir.path(), &j).unwrap();
        assert!(finish_recovery(dir.path(), "app.db").expect("finish"));
        assert!(!db.exists());
        assert!(!journal_path(dir.path()).exists());
    }
}
