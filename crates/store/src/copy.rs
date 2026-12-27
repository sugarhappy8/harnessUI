//! Database snapshot, inspection, discovery, and safe move-aside helpers (0.6.5 A1 step 2, C2).
//!
//! All copy operations write via SQLite `VACUUM INTO` to a `.partial` file, verify
//! `PRAGMA quick_check`, sync to disk, and atomically rename into place.

use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use rusqlite::{Connection, OpenFlags};

use crate::error::StoreError;

/// Summary of a verified SQLite database copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CopyInfo {
    /// Schema `user_version` stored in the copy.
    pub user_version: u32,
    /// File size on disk in bytes.
    pub bytes: u64,
}

/// Errors returned while making or inspecting a database copy.
#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    /// SQLite reported corruption, failed `quick_check`, or invalid schema version.
    #[error("database copy is damaged: {0}")]
    Damaged(String),
    /// Filesystem I/O failed.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    /// Another SQLite error (e.g. locked, disk full).
    #[error("database error: {0}")]
    Sqlite(rusqlite::Error),
}

impl From<rusqlite::Error> for CopyError {
    fn from(err: rusqlite::Error) -> Self {
        if StoreError::sqlite_err_is_damaged(&err) {
            Self::Damaged(err.to_string())
        } else {
            Self::Sqlite(err)
        }
    }
}

/// Which safety mechanism produced a database copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyKind {
    /// Daily rolling copy in `backups/app-YYYY-MM-DD.db`.
    Daily,
    /// Copy made automatically before a schema upgrade (`app.db.before-<version>`).
    BeforeUpgrade,
    /// Copy kept right before applying a backup restore (`app.db.before-restore-<stamp>`).
    BeforeRestore,
}

/// A candidate database copy found in the data folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyCandidate {
    /// Full path to the copy file.
    pub path: PathBuf,
    /// Timestamp when the copy was made (or date-derived for daily copies).
    pub made: Timestamp,
    /// How this copy was created.
    pub kind: CopyKind,
}

/// Starts the label of the database kept before a restore: `app.db.before-restore-<stamp>`.
pub(crate) const RESTORE_LABEL: &str = "restore-";

/// Total size in bytes of `db` plus its `-wal` file (if present).
pub fn database_bytes(db: &Path) -> u64 {
    let main = std::fs::metadata(db).map(|m| m.len()).unwrap_or(0);
    let wal = std::fs::metadata(with_suffix(db, "-wal"))
        .map(|m| m.len())
        .unwrap_or(0);
    main.saturating_add(wal)
}

/// Appends `suffix` directly to a path's filename (e.g. `app.db` -> `app.db-wal`).
pub(crate) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn partial_path(dest: &Path) -> PathBuf {
    with_suffix(dest, ".partial")
}

fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn open_readonly(path: &Path) -> Result<Connection, CopyError> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_secs(5))?;
    Ok(conn)
}

fn check_quick(conn: &Connection) -> Result<u32, CopyError> {
    let mut stmt = conn.prepare("PRAGMA quick_check")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<Result<_, _>>()?;
    if rows.len() != 1 || rows[0] != "ok" {
        return Err(CopyError::Damaged(rows.join("; ")));
    }
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    u32::try_from(version)
        .map_err(|_| CopyError::Damaged(format!("negative user_version {version}")))
}

const SQLITE_HEADER_MAGIC: &[u8; 16] = b"SQLite format 3\0";
const SQLITE_MIN_BYTES: u64 = 100;

fn check_sqlite_header(path: &Path) -> Result<u64, CopyError> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() {
        return Err(CopyError::Damaged("not a regular file".into()));
    }
    if meta.len() < SQLITE_MIN_BYTES {
        return Err(CopyError::Damaged(
            "file is too short to be a SQLite database".into(),
        ));
    }
    let mut header = [0u8; 16];
    let mut file = std::fs::File::open(path)?;
    file.read_exact(&mut header)?;
    if &header != SQLITE_HEADER_MAGIC {
        return Err(CopyError::Damaged(
            "file does not have a SQLite header".into(),
        ));
    }
    Ok(meta.len())
}

/// Inspects an existing database file read-only without modifying it.
pub fn inspect_copy(path: &Path) -> Result<CopyInfo, CopyError> {
    let bytes = check_sqlite_header(path)?;
    let conn = open_readonly(path)?;
    let user_version = check_quick(&conn)?;
    Ok(CopyInfo {
        user_version,
        bytes,
    })
}

/// Writes a consistent, verified copy from an already-open SQLite `conn` to `dest` via
/// `VACUUM INTO` + `PRAGMA quick_check` + `sync_all` + atomic rename.
///
/// Using the live [`crate::Store`]'s own connection avoids opening and closing a second file
/// descriptor on `app.db` in the same process, which on POSIX cancels SQLite's `fcntl` locks
/// and causes other connections to unlink `-wal`/`-shm` out from under the running store.
pub fn copy_from_connection(conn: &Connection, dest: &Path) -> Result<CopyInfo, CopyError> {
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let partial = partial_path(dest);
    remove_if_exists(&partial)?;

    let result = (|| -> Result<CopyInfo, CopyError> {
        let partial_str = partial.to_str().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "destination path is not valid UTF-8",
            )
        })?;
        conn.execute("VACUUM INTO ?1", [partial_str])?;
        finalize_partial_copy(&partial, dest)
    })();

    if result.is_err() {
        let _ = remove_if_exists(&partial);
    }
    result
}

/// Validates `partial` with `PRAGMA quick_check`, flushes it to disk, and atomically renames it
/// to `dest`.
fn finalize_partial_copy(partial: &Path, dest: &Path) -> Result<CopyInfo, CopyError> {
    let info = inspect_copy(partial)?;
    // Flush to disk before rename; Windows requires write access for sync_all.
    std::fs::OpenOptions::new()
        .write(true)
        .open(partial)?
        .sync_all()?;
    std::fs::rename(partial, dest)?;
    #[cfg(unix)]
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty())
        && let Ok(dir) = std::fs::File::open(parent)
    {
        let _ = dir.sync_all();
    }
    Ok(info)
}

/// Writes a consistent, verified copy of a closed database file `src` to `dest` via
/// `VACUUM INTO` + atomic rename. For an open [`crate::Store`], prefer [`crate::Store::copy_to`]
/// so no second file descriptor is opened on the live database file.
pub fn copy_database(src: &Path, dest: &Path) -> Result<CopyInfo, CopyError> {
    let _ = check_sqlite_header(src)?;
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let partial = partial_path(dest);
    remove_if_exists(&partial)?;

    let result = (|| -> Result<CopyInfo, CopyError> {
        let partial_str = partial.to_str().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "destination path is not valid UTF-8",
            )
        })?;
        // Open read-only first; if SQLite refuses VACUUM INTO on a read-only handle (e.g.
        // needing recovery on a freshly opened file), fall back to RW. Not with query_only,
        // which refuses VACUUM INTO; it does not change `src`.
        let ro_res = open_readonly(src).and_then(|conn| {
            conn.execute("VACUUM INTO ?1", [partial_str])?;
            Ok(())
        });
        if let Err(err) = ro_res {
            if matches!(err, CopyError::Damaged(_)) {
                return Err(err);
            }
            let _ = remove_if_exists(&partial);
            let conn = Connection::open_with_flags(
                src,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            conn.busy_timeout(Duration::from_secs(5))?;
            conn.execute("VACUUM INTO ?1", [partial_str])?;
        }

        finalize_partial_copy(&partial, dest)
    })();

    if result.is_err() {
        let _ = remove_if_exists(&partial);
    }
    result
}

/// One attachment row read from a backup snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupAttachment {
    /// Expected lowercase hex SHA-256 of the attachment file.
    pub sha256: String,
    /// Stored path to the attachment bytes on disk.
    pub bytes_path: String,
}

/// Metadata and file references extracted from a prepared backup database snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSnapshot {
    /// Database `user_version` recorded in the snapshot.
    pub schema: u32,
    /// Total chats counted in the snapshot.
    pub chats: u32,
    /// Total custom voices counted in the snapshot.
    pub voices: u32,
    /// Voice row ids whose reference recordings should be included.
    pub voice_ids: Vec<String>,
    /// Relative paths of finished (`done`) voice clips.
    pub done_clip_files: Vec<String>,
    /// Attachment rows referenced by chats in the snapshot.
    pub attachments: Vec<BackupAttachment>,
}

/// Copies a closed database file `src` to `dest`, clears rebuildable library index tables if
/// present, vacuums the snapshot, ensures no companion `-wal`/`-shm` files remain, and reads the
/// snapshot's counts and referenced files for backup creation (0.6.5 C2.5b).
///
/// For an open [`crate::Store`], use [`crate::Store::prepare_backup_snapshot`] instead.
pub fn prepare_backup_snapshot(src: &Path, dest: &Path) -> Result<BackupSnapshot, CopyError> {
    let info = copy_database(src, dest)?;
    finalize_backup_snapshot(info, dest)
}

/// Scrubs rebuildable library index tables out of an already-copied snapshot at `dest`, switches
/// it to `DELETE` journal mode with no companion `-wal`/`-shm` files, and reads its manifest
/// metadata (0.6.5 C2.5b).
pub fn finalize_backup_snapshot(info: CopyInfo, dest: &Path) -> Result<BackupSnapshot, CopyError> {
    let res = (|| -> Result<BackupSnapshot, CopyError> {
        let conn = Connection::open_with_flags(
            dest,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let has_table = |name: &str| -> bool {
            conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [name],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
                != 0
        };

        let mut cleared_library = false;
        if has_table("library_chunks") {
            conn.execute("DELETE FROM library_chunks", [])?;
            cleared_library = true;
        }
        if has_table("library_docs") {
            conn.execute("DELETE FROM library_docs", [])?;
            cleared_library = true;
        }
        if cleared_library {
            conn.execute("VACUUM", [])?;
        }
        conn.pragma_update(None, "journal_mode", "DELETE")?;

        let chats: i64 = conn.query_row("SELECT COUNT(*) FROM chats", [], |r| r.get(0))?;
        let voices: i64 = if has_table("voices") {
            conn.query_row("SELECT COUNT(*) FROM voices", [], |r| r.get(0))?
        } else {
            0
        };
        let voice_ids: Vec<String> = if has_table("voices") {
            let mut stmt = conn.prepare("SELECT id FROM voices ORDER BY id")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        } else {
            Vec::new()
        };
        let done_clip_files: Vec<String> = if has_table("voice_clips") {
            let mut stmt = conn.prepare(
                "SELECT file FROM voice_clips WHERE state = 'done' AND file IS NOT NULL ORDER BY id",
            )?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<Result<_, _>>()?
        } else {
            Vec::new()
        };
        let attachments: Vec<BackupAttachment> = {
            let mut stmt =
                conn.prepare("SELECT sha256, bytes_path FROM attachments ORDER BY id")?;
            let rows = stmt.query_map([], |r| {
                Ok(BackupAttachment {
                    sha256: r.get(0)?,
                    bytes_path: r.get(1)?,
                })
            })?;
            rows.collect::<Result<_, _>>()?
        };
        drop(conn);
        let _ = remove_if_exists(&with_suffix(dest, "-wal"));
        let _ = remove_if_exists(&with_suffix(dest, "-shm"));
        Ok(BackupSnapshot {
            schema: info.user_version,
            chats: u32::try_from(chats).unwrap_or(u32::MAX),
            voices: u32::try_from(voices).unwrap_or(u32::MAX),
            voice_ids,
            done_clip_files,
            attachments,
        })
    })();
    if res.is_err() {
        let _ = remove_if_exists(dest);
        let _ = remove_if_exists(&with_suffix(dest, "-wal"));
        let _ = remove_if_exists(&with_suffix(dest, "-shm"));
    }
    res
}

/// Renames `db` and any companion `-wal` and `-shm` files to `new_name` (in the same folder).
///
/// Idempotent for crash recovery: if a target already exists, that file is left untouched.
pub fn move_db_aside(db: &Path, new_name: &str) -> std::io::Result<()> {
    let target_base = db.with_file_name(new_name);
    for suffix in ["", "-wal", "-shm"] {
        let from = with_suffix(db, suffix);
        let to = with_suffix(&target_base, suffix);
        if std::fs::symlink_metadata(&from).is_ok() && std::fs::symlink_metadata(&to).is_err() {
            std::fs::rename(&from, &to)?;
        }
    }
    Ok(())
}

/// Finds daily, before-upgrade, and before-restore copies in `data_dir`, newest first.
///
/// Skips `.partial`, `*.damaged-*`, `-wal`, `-shm`, symlinks, and directories.
pub fn find_copies(data_dir: &Path, db_name: &str) -> Vec<CopyCandidate> {
    let mut out = Vec::new();

    // 1. Daily copies in `<data_dir>/backups/app-YYYY-MM-DD.db`.
    let backups_dir = data_dir.join("backups");
    if let Ok(entries) = std::fs::read_dir(&backups_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_file() {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if let Some(date) = parse_daily_filename(&name) {
                let path = entry.path();
                let made = file_timestamp(&path).unwrap_or_else(|| {
                    date.to_zoned(jiff::tz::TimeZone::UTC)
                        .map(|z| z.timestamp())
                        .unwrap_or(Timestamp::UNIX_EPOCH)
                });
                out.push(CopyCandidate {
                    path,
                    made,
                    kind: CopyKind::Daily,
                });
            }
        }
    }

    // 2. `<data_dir>/<db_name>.before-*` (upgrade and before-restore copies).
    let before_prefix = format!("{db_name}.before-");
    let before_restore_prefix = format!("{before_prefix}{RESTORE_LABEL}");
    if let Ok(entries) = std::fs::read_dir(data_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if !ft.is_file() {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".partial")
                || lower.ends_with("-wal")
                || lower.ends_with("-shm")
                || lower.ends_with("-journal")
                || lower.contains(".damaged-")
            {
                continue;
            }
            let kind = if name.starts_with(&before_restore_prefix) {
                CopyKind::BeforeRestore
            } else if let Some(label) = name.strip_prefix(&before_prefix) {
                if !label.is_empty()
                    && label.len() <= 64
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                    && !label.ends_with('.')
                {
                    CopyKind::BeforeUpgrade
                } else {
                    continue;
                }
            } else {
                continue;
            };
            let path = entry.path();
            let made = file_timestamp(&path).unwrap_or(Timestamp::UNIX_EPOCH);
            out.push(CopyCandidate { path, made, kind });
        }
    }

    out.sort_by(|a, b| b.made.cmp(&a.made).then_with(|| b.path.cmp(&a.path)));
    out
}

/// Parses `app-YYYY-MM-DD.db` into a calendar date.
pub fn parse_daily_filename(name: &str) -> Option<jiff::civil::Date> {
    let stem = name.strip_prefix("app-")?.strip_suffix(".db")?;
    if stem.len() != 10 {
        return None;
    }
    stem.parse().ok()
}

fn file_timestamp(path: &Path) -> Option<Timestamp> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    Timestamp::try_from(modified).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NewChat, Store};

    #[tokio::test]
    async fn the_db_copy_is_consistent_while_writes_happen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("app.db");
        let store = Store::open(&db).await.expect("open");
        for i in 0..10 {
            store
                .create_chat(NewChat {
                    title: format!("chat {i}"),
                    ..NewChat::default()
                })
                .await
                .expect("create");
        }
        let dest = dir.path().join("backups").join("app-2026-12-16.db");
        let info = copy_database(&db, &dest).expect("copy");
        assert_eq!(
            usize::try_from(info.user_version).expect("u32"),
            crate::MIGRATIONS.len()
        );
        assert!(info.bytes > 0);
        assert!(!partial_path(&dest).exists());
        let copied = Store::open(&dest).await.expect("open copy");
        assert_eq!(copied.count_chats(true).await.expect("count"), 10);
    }

    #[test]
    fn a_damaged_file_is_reported_as_damaged() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bad = dir.path().join("bad.db");
        std::fs::write(&bad, b"this is not a sqlite database at all").expect("write");
        let err = inspect_copy(&bad).expect_err("damaged");
        assert!(matches!(err, CopyError::Damaged(_)));
        let dest = dir.path().join("out.db");
        let err2 = copy_database(&bad, &dest).expect_err("damaged copy");
        assert!(matches!(err2, CopyError::Damaged(_)));
        assert!(!dest.exists());
        assert!(!partial_path(&dest).exists());
    }

    #[test]
    fn a_failed_copy_leaves_no_partial_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("nope.db");
        let dest = dir.path().join("out.db");
        assert!(copy_database(&missing, &dest).is_err());
        assert!(!dest.exists());
        assert!(!partial_path(&dest).exists());
    }

    #[test]
    fn move_aside_moves_the_wal_and_shm_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("app.db");
        std::fs::write(&db, b"main").expect("main");
        std::fs::write(with_suffix(&db, "-wal"), b"wal").expect("wal");
        std::fs::write(with_suffix(&db, "-shm"), b"shm").expect("shm");

        move_db_aside(&db, "app.db.damaged-20261216-120000").expect("move");
        assert!(!db.exists());
        assert!(!with_suffix(&db, "-wal").exists());
        assert!(!with_suffix(&db, "-shm").exists());
        let moved = dir.path().join("app.db.damaged-20261216-120000");
        assert!(moved.exists());
        assert!(with_suffix(&moved, "-wal").exists());
        assert!(with_suffix(&moved, "-shm").exists());

        // Second call is idempotent.
        move_db_aside(&db, "app.db.damaged-20261216-120000").expect("idempotent");
    }

    #[tokio::test]
    async fn find_copies_lists_newest_first_and_skips_partial_and_damaged() {
        let dir = tempfile::tempdir().expect("tempdir");
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).expect("mkdir");
        std::fs::write(backups.join("app-2026-12-10.db"), b"a").expect("daily");
        std::fs::write(backups.join("app-2026-12-10.db.partial"), b"p").expect("partial");
        std::fs::write(dir.path().join("app.db.before-0.6.0"), b"u").expect("upgrade");
        std::fs::write(dir.path().join("app.db.before-0.6.0.partial"), b"up").expect("up");
        std::fs::write(dir.path().join("app.db.before-0.6.0-wal"), b"w").expect("wal");
        std::fs::write(dir.path().join("app.db.damaged-20261216"), b"d").expect("damaged");
        std::fs::write(dir.path().join("app.db.before-restore-20261216"), b"r").expect("rest");

        let found = find_copies(dir.path(), "app.db");
        assert_eq!(found.len(), 3);
        let kinds: Vec<CopyKind> = found.iter().map(|c| c.kind).collect();
        assert!(kinds.contains(&CopyKind::Daily));
        assert!(kinds.contains(&CopyKind::BeforeUpgrade));
        assert!(kinds.contains(&CopyKind::BeforeRestore));
    }

    #[tokio::test]
    async fn inspect_copy_reads_the_schema_version() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = dir.path().join("app.db");
        let _store = Store::open(&db).await.expect("open");
        let info = inspect_copy(&db).expect("inspect");
        assert_eq!(
            usize::try_from(info.user_version).expect("u32"),
            crate::MIGRATIONS.len()
        );
    }

    /// A journal left by a crash can't be rolled back read-only, so the copy needs the
    /// read-write attempt.
    #[test]
    fn a_database_left_mid_write_is_copied_as_it_was_before() {
        let dir = tempfile::tempdir().expect("tempdir");
        let live = dir.path().join("live.db");
        let conn = Connection::open(&live).expect("open");
        conn.execute_batch(
            "PRAGMA journal_mode = DELETE; PRAGMA cache_size = 1; PRAGMA cache_spill = 1; \
             CREATE TABLE t (v TEXT); \
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 500) \
             INSERT INTO t SELECT 'old' || hex(zeroblob(200)) FROM n; \
             BEGIN; UPDATE t SET v = 'new' || hex(zeroblob(200));",
        )
        .expect("half a write");
        let src = dir.path().join("app.db");
        std::fs::copy(&live, &src).expect("copy db");
        std::fs::copy(
            with_suffix(&live, "-journal"),
            with_suffix(&src, "-journal"),
        )
        .expect("copy journal");
        assert!(
            open_readonly(&src)
                .and_then(
                    |c| Ok(c.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0))?)
                )
                .is_err(),
            "the read-only attempt must fail for this test to mean anything"
        );

        let dest = dir.path().join("out.db");
        copy_database(&src, &dest).expect("copy");
        let old: i64 = Connection::open(&dest)
            .expect("open copy")
            .query_row("SELECT count(*) FROM t WHERE v LIKE 'old%'", [], |r| {
                r.get(0)
            })
            .expect("count");
        assert_eq!(old, 500);
    }
}
