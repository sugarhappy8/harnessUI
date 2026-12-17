//! 0.6.5 A1.5a: rolling daily copies of `app.db` kept in `<data>/backups/app-YYYY-MM-DD.db`.
//!
//! At most one copy per UTC calendar day is written, keeping the newest 3 daily copies.
//! Copies are skipped (not treated as damage) when free disk space is less than twice the
//! database + WAL size. If SQLite reports corruption while copying, older copies are left
//! untouched and the main window is notified via [`crate::start_notice::report_db_problem`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use store::copy::{CopyError, copy_database, database_bytes, parse_daily_filename};
use tauri::{AppHandle, Manager};

/// How many daily copies are kept in `<data>/backups/`.
pub const KEEP_DAILY_COPIES: usize = 3;
const BACKUPS_DIR: &str = "backups";
const INITIAL_DELAY: Duration = Duration::from_secs(30);
const RECHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Outcome of one daily-copy check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DailyCopyOutcome {
    /// Today's copy already exists.
    AlreadyToday,
    /// Wrote and verified today's copy at this path.
    Copied(PathBuf),
    /// Skipped because the database is empty or free space is under twice its size.
    SkippedSpace,
    /// SQLite reported corruption while copying; older copies were kept.
    Damaged(String),
    /// Non-corruption failure (I/O, locked, disk full).
    Failed(String),
}

/// Formats Unix milliseconds as a UTC `YYYY-MM-DD` date string.
pub fn utc_date(now_ms: i64) -> String {
    let ts = jiff::Timestamp::from_millisecond(now_ms).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    ts.strftime("%Y-%m-%d").to_string()
}

fn daily_filename(date: &str) -> String {
    format!("app-{date}.db")
}

/// Runs one daily-copy check through the live [`store::Store`]'s own connection so no second
/// file descriptor is opened on `app.db` (which on POSIX would cancel SQLite's `fcntl` locks).
pub async fn take_daily_copy_from_store(
    store: &store::Store,
    data_dir: &Path,
    db_path: &Path,
    today: &str,
    free_bytes: &(dyn Fn(&Path) -> Option<u64> + Sync),
) -> DailyCopyOutcome {
    let backups_dir = data_dir.join(BACKUPS_DIR);
    let dest = backups_dir.join(daily_filename(today));
    if dest.exists() {
        return DailyCopyOutcome::AlreadyToday;
    }

    let db_size = database_bytes(db_path);
    if db_size == 0 {
        return DailyCopyOutcome::SkippedSpace;
    }
    let Some(free) = free_bytes(data_dir) else {
        return DailyCopyOutcome::SkippedSpace;
    };
    let Some(needed) = db_size.checked_mul(2) else {
        return DailyCopyOutcome::SkippedSpace;
    };
    if free < needed {
        return DailyCopyOutcome::SkippedSpace;
    }

    match store.copy_to(&dest).await {
        Ok(_) => {
            prune_old_daily_copies(&backups_dir, KEEP_DAILY_COPIES);
            DailyCopyOutcome::Copied(dest)
        }
        Err(CopyError::Damaged(msg)) => DailyCopyOutcome::Damaged(msg),
        Err(err) => DailyCopyOutcome::Failed(err.to_string()),
    }
}

/// Runs one daily-copy check synchronously on a closed database file (used by tests and offline
/// callers). Live code must use [`take_daily_copy_from_store`].
#[cfg_attr(not(test), allow(dead_code))]
pub fn take_daily_copy_if_needed(
    data_dir: &Path,
    db_path: &Path,
    today: &str,
    free_bytes: &dyn Fn(&Path) -> Option<u64>,
) -> DailyCopyOutcome {
    let backups_dir = data_dir.join(BACKUPS_DIR);
    let dest = backups_dir.join(daily_filename(today));
    if dest.exists() {
        return DailyCopyOutcome::AlreadyToday;
    }

    let db_size = database_bytes(db_path);
    if db_size == 0 {
        return DailyCopyOutcome::SkippedSpace;
    }
    let Some(free) = free_bytes(data_dir) else {
        return DailyCopyOutcome::SkippedSpace;
    };
    let Some(needed) = db_size.checked_mul(2) else {
        return DailyCopyOutcome::SkippedSpace;
    };
    if free < needed {
        return DailyCopyOutcome::SkippedSpace;
    }

    match copy_database(db_path, &dest) {
        Ok(_) => {
            prune_old_daily_copies(&backups_dir, KEEP_DAILY_COPIES);
            DailyCopyOutcome::Copied(dest)
        }
        Err(CopyError::Damaged(msg)) => DailyCopyOutcome::Damaged(msg),
        Err(err) => DailyCopyOutcome::Failed(err.to_string()),
    }
}

/// Keeps the newest `keep` `app-YYYY-MM-DD.db` files in `backups_dir` and deletes older ones.
fn prune_old_daily_copies(backups_dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(backups_dir) else {
        return;
    };
    let mut dated: Vec<(jiff::civil::Date, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|ft| ft.is_file()) {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if let Some(date) = parse_daily_filename(&name) {
            dated.push((date, entry.path()));
        }
    }
    dated.sort_by_key(|a| std::cmp::Reverse(a.0));
    for (_, old_path) in dated.into_iter().skip(keep) {
        let _ = std::fs::remove_file(old_path);
    }
}

/// Starts the background task that takes a daily copy after startup and rechecks every 6h.
pub fn start(app: AppHandle, store: store::Store, data_dir: PathBuf, db_path: PathBuf) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(INITIAL_DELAY).await;
        loop {
            let now_ms = jiff::Timestamp::now().as_millisecond();
            let today = utc_date(now_ms);
            let outcome = take_daily_copy_from_store(&store, &data_dir, &db_path, &today, &|p| {
                reverse::diskspace::free_bytes(p)
            })
            .await;
            match outcome {
                DailyCopyOutcome::Copied(_) => {
                    tracing::info!("daily database copy written");
                }
                DailyCopyOutcome::AlreadyToday | DailyCopyOutcome::SkippedSpace => {}
                DailyCopyOutcome::Damaged(msg) => {
                    tracing::error!("daily database copy found damage: {msg}");
                    crate::start_notice::report_db_problem(&app);
                }
                DailyCopyOutcome::Failed(msg) => {
                    tracing::warn!("daily database copy failed: {msg}");
                }
            }
            // Stop if the app is shutting down (no AppState means startup failed).
            if app.try_state::<crate::state::AppState>().is_none() {
                break;
            }
            tokio::time::sleep(RECHECK_INTERVAL).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use store::{NewChat, Store};
    use tempfile::TempDir;

    async fn seed_db(dir: &Path) -> PathBuf {
        let db = dir.join("app.db");
        let s = Store::open(&db).await.expect("open");
        s.create_chat(NewChat {
            title: "Hello".into(),
            ..Default::default()
        })
        .await
        .expect("chat");
        drop(s);
        db
    }

    #[tokio::test]
    async fn one_copy_a_day() {
        let dir = TempDir::new().expect("dir");
        let db = seed_db(dir.path()).await;
        let plenty = |_: &Path| Some(1024 * 1024 * 1024);

        let first = take_daily_copy_if_needed(dir.path(), &db, "2026-12-16", &plenty);
        assert!(matches!(first, DailyCopyOutcome::Copied(_)), "{first:?}");
        let second = take_daily_copy_if_needed(dir.path(), &db, "2026-12-16", &plenty);
        assert_eq!(second, DailyCopyOutcome::AlreadyToday);
    }

    #[tokio::test]
    async fn only_the_newest_three_daily_copies_are_kept() {
        let dir = TempDir::new().expect("dir");
        let db = seed_db(dir.path()).await;
        let plenty = |_: &Path| Some(1024 * 1024 * 1024);

        for day in ["2026-12-12", "2026-12-13", "2026-12-14", "2026-12-15"] {
            let out = take_daily_copy_if_needed(dir.path(), &db, day, &plenty);
            assert!(matches!(out, DailyCopyOutcome::Copied(_)), "{out:?}");
        }
        let backups = dir.path().join(BACKUPS_DIR);
        let mut names: Vec<String> = std::fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec![
                "app-2026-12-13.db",
                "app-2026-12-14.db",
                "app-2026-12-15.db"
            ]
        );
    }

    #[tokio::test]
    async fn no_copy_when_free_space_is_under_twice_the_file() {
        let dir = TempDir::new().expect("dir");
        let db = seed_db(dir.path()).await;
        let db_size = database_bytes(&db);
        let tight = |_: &Path| Some(db_size * 2 - 1);

        let out = take_daily_copy_if_needed(dir.path(), &db, "2026-12-16", &tight);
        assert_eq!(out, DailyCopyOutcome::SkippedSpace);
        assert!(
            !dir.path()
                .join(BACKUPS_DIR)
                .join("app-2026-12-16.db")
                .exists()
        );
    }

    #[tokio::test]
    async fn a_damaged_copy_keeps_the_older_copies_and_reports_a_problem() {
        let dir = TempDir::new().expect("dir");
        let db = seed_db(dir.path()).await;
        let plenty = |_: &Path| Some(1024 * 1024 * 1024);

        // Write one valid earlier copy.
        assert!(matches!(
            take_daily_copy_if_needed(dir.path(), &db, "2026-12-15", &plenty),
            DailyCopyOutcome::Copied(_)
        ));
        // Overwrite app.db with non-SQLite text.
        std::fs::write(&db, b"this is definitely not sqlite").expect("corrupt");

        let out = take_daily_copy_if_needed(dir.path(), &db, "2026-12-16", &plenty);
        assert!(matches!(out, DailyCopyOutcome::Damaged(_)), "{out:?}");
        assert!(
            dir.path()
                .join(BACKUPS_DIR)
                .join("app-2026-12-15.db")
                .exists(),
            "earlier daily copy must be preserved"
        );
        assert!(
            !dir.path()
                .join(BACKUPS_DIR)
                .join("app-2026-12-16.db")
                .exists()
        );
    }

    #[tokio::test]
    async fn a_full_disk_is_not_reported_as_damage() {
        let dir = TempDir::new().expect("dir");
        let db = seed_db(dir.path()).await;
        let zero = |_: &Path| Some(0);
        let out = take_daily_copy_if_needed(dir.path(), &db, "2026-12-16", &zero);
        assert_eq!(out, DailyCopyOutcome::SkippedSpace);
        assert!(!matches!(out, DailyCopyOutcome::Damaged(_)));
    }

    #[tokio::test]
    async fn live_store_daily_copy_writes_verified_copy() {
        let dir = TempDir::new().expect("dir");
        let db = dir.path().join("app.db");
        let s = Store::open(&db).await.expect("open");
        s.create_chat(NewChat {
            title: "Live".into(),
            ..Default::default()
        })
        .await
        .expect("chat");
        let plenty = |_: &Path| Some(1024 * 1024 * 1024);

        let first = take_daily_copy_from_store(&s, dir.path(), &db, "2026-12-17", &plenty).await;
        assert!(matches!(first, DailyCopyOutcome::Copied(_)), "{first:?}");
        let second = take_daily_copy_from_store(&s, dir.path(), &db, "2026-12-17", &plenty).await;
        assert_eq!(second, DailyCopyOutcome::AlreadyToday);
    }
}
