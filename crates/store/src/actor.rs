//! The database thread: one OS thread owns the only `rusqlite::Connection`, and every
//! [`Store`] handle sends it closures over a channel and awaits the answer on a oneshot.
//!
//! Why a hand-rolled actor rather than `tokio-rusqlite`: it is the same amount of code and
//! removes one crate that lags rusqlite releases (docs/research/platform-crates.recheck.md).
//! All writes are therefore serialised, which is what SQLite wants anyway, and no async
//! task ever blocks on disk.

use std::fmt;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, SystemTime};

use rusqlite::Connection;
use tokio::sync::oneshot;

use crate::error::StoreError;
use crate::schema::MIGRATIONS;

/// Work sent to the database thread.
type Job = Box<dyn FnOnce(&mut Connection) + Send + 'static>;

/// Callback returning available free bytes on the filesystem containing `path`.
pub type FreeBytesFn = Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

/// How long SQLite waits on a lock held by another connection before giving up.
const BUSY_TIMEOUT: Duration = Duration::from_millis(5000);

/// Handle to the app database. Cheap to clone; every clone talks to the same thread.
///
/// The thread stops, and the connection is closed, when the last clone is dropped.
#[derive(Clone)]
pub struct Store {
    tx: mpsc::Sender<Job>,
    db_path: Option<PathBuf>,
    free_bytes: Option<FreeBytesFn>,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

/// How [`Store::open_with`] opens the database file. The default asks for nothing more than
/// [`Store::open`] does.
#[derive(Clone, Default)]
pub struct OpenOptions {
    /// 0.5.0 A1.1: write a copy of the file before its schema is upgraded. `None` makes no
    /// copy.
    pub copy_before_upgrade: Option<UpgradeCopy>,
    /// 0.6.5 E2.4: reports available free bytes on disk so the one-time compaction after
    /// deleting a chat runs only when there is enough room. `None` skips the one-time
    /// `VACUUM` while still running incremental vacuum and WAL truncation.
    pub free_bytes: Option<FreeBytesFn>,
}

impl fmt::Debug for OpenOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpenOptions")
            .field("copy_before_upgrade", &self.copy_before_upgrade)
            .field("free_bytes", &self.free_bytes.as_ref().map(|_| ".."))
            .finish()
    }
}

/// A copy of the database file written just before its schema is upgraded (0.5.0 A1.1).
///
/// The copy is `<file name>.before-<label>` in the database's folder (`app.db.before-0.5.0`),
/// never `<file name>-<anything>`, which SQLite uses for its own files. It is written with
/// `VACUUM INTO`, a consistent and compacted snapshot that leaves the database alone, to a
/// `.partial` file that gets the copy's name only once it is complete and on disk.
///
/// It is made only for an existing database that the upgrade will change: never for a new
/// one, one that is up to date, or one from a newer app. A copy that already exists for this
/// label is kept as it is, because it is the copy from an earlier try at the same upgrade and
/// so holds the older data. Any failure is logged as a warning and the upgrade goes ahead
/// without a copy: each upgrade step is its own transaction already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeCopy {
    /// Names the copy; normally the version of the app doing the upgrade. It may hold only
    /// ASCII letters, digits, dots and dashes, at most 64 of them; anything else makes no
    /// copy, so a path is never built from unchecked text.
    pub label: String,
    /// How many of these copies stay once a new one is written, the new one included (at
    /// least 1). The others are deleted, the least recently modified first.
    pub keep: usize,
}

impl Store {
    /// Opens (creating if needed) the database file at `path`, sets the connection pragmas
    /// and applies pending migrations, all on the dedicated database thread.
    ///
    /// The parent folder is created if it does not exist. The path must be on a local disk:
    /// SQLite's WAL mode does not work over a network share (ARCHITECTURE.md section 12).
    ///
    /// No copy is made before an upgrade; [`Store::open_with`] can ask for one.
    pub async fn open(path: &Path) -> Result<Store, StoreError> {
        Self::open_with(path, OpenOptions::default()).await
    }

    /// [`Store::open`] with [`OpenOptions`]: 0.5.0 A1.1, a copy of the file before its schema
    /// is upgraded ([`UpgradeCopy`]), and 0.6.5 E2.4 disk-space callback for compaction.
    pub async fn open_with(path: &Path, options: OpenOptions) -> Result<Store, StoreError> {
        let path: PathBuf = path.to_path_buf();
        let db_path = Some(path.clone());
        let free_bytes = options.free_bytes.clone();
        let (init_tx, init_rx) = oneshot::channel();
        let store = spawn(
            db_path,
            free_bytes,
            move || open_file(&path, &options),
            move |result| {
                // The receiver only disappears if the caller's future was dropped.
                let _ = init_tx.send(result);
            },
        )?;
        init_rx.await.map_err(|_| StoreError::Closed)??;
        Ok(store)
    }

    /// Opens a fresh in-memory database with the full schema. For tests and previews.
    ///
    /// This waits (briefly, synchronously) for the database thread to finish setting up.
    pub fn open_in_memory() -> Result<Store, StoreError> {
        let (init_tx, init_rx) = mpsc::sync_channel(1);
        let store = spawn(
            None,
            None,
            || {
                let mut conn = Connection::open_in_memory()?;
                configure(&mut conn, None)?;
                Ok(conn)
            },
            move |result| {
                let _ = init_tx.send(result);
            },
        )?;
        init_rx.recv().map_err(|_| StoreError::Closed)??;
        Ok(store)
    }

    /// Runs `f` on the database thread and returns its result.
    ///
    /// A panic inside `f` is caught and reported as [`StoreError::Panicked`]; the thread
    /// keeps serving other calls. If the thread has stopped, the result is
    /// [`StoreError::Closed`].
    pub(crate) async fn call<T, F>(&self, f: F) -> Result<T, StoreError>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T, StoreError> + Send + 'static,
    {
        let (tx, rx) = oneshot::channel();
        let job: Job = Box::new(move |conn: &mut Connection| {
            let result = match std::panic::catch_unwind(AssertUnwindSafe(|| f(conn))) {
                Ok(result) => result,
                Err(_) => {
                    roll_back_after_panic(conn);
                    Err(StoreError::Panicked)
                }
            };
            // The caller may have stopped waiting; the work is done either way.
            let _ = tx.send(result);
        });
        self.tx.send(job).map_err(|_| StoreError::Closed)?;
        rx.await.map_err(|_| StoreError::Closed)?
    }

    /// Writes a consistent, verified copy of this database to `dest` via `VACUUM INTO` on the
    /// store's own database thread (0.6.5 A1.5a).
    ///
    /// Running the snapshot through the single live connection avoids opening and closing a second
    /// file descriptor on `app.db` in the same process, which on POSIX cancels SQLite's `fcntl`
    /// locks and lets other connections unlink `-wal`/`-shm` out from under the running store.
    pub async fn copy_to(
        &self,
        dest: &Path,
    ) -> Result<crate::copy::CopyInfo, crate::copy::CopyError> {
        let dest = dest.to_path_buf();
        let (tx, rx) = oneshot::channel();
        let job: Job = Box::new(move |conn: &mut Connection| {
            let result = match std::panic::catch_unwind(AssertUnwindSafe(|| {
                crate::copy::copy_from_connection(conn, &dest)
            })) {
                Ok(res) => res,
                Err(_) => {
                    roll_back_after_panic(conn);
                    Err(crate::copy::CopyError::Io(std::io::Error::other(
                        "database thread panicked",
                    )))
                }
            };
            let _ = tx.send(result);
        });
        self.tx.send(job).map_err(|_| {
            crate::copy::CopyError::Io(std::io::Error::other("database thread is closed"))
        })?;
        rx.await.map_err(|_| {
            crate::copy::CopyError::Io(std::io::Error::other("database thread is closed"))
        })?
    }

    /// Reclaims deleted space and truncates the WAL on file-backed databases after a chat
    /// deletion (0.6.5 E2.4). Best-effort: logs warnings without paths and never fails the
    /// caller's delete.
    pub(crate) async fn compact_after_delete(&self) {
        let Some(db_path) = self.db_path.clone() else {
            return;
        };
        let free_bytes = self.free_bytes.clone();
        let _ = self
            .call(move |conn| {
                compact_after_delete_conn(conn, &db_path, free_bytes.as_ref());
                Ok(())
            })
            .await;
    }
}

/// Switches an older file database to `auto_vacuum = INCREMENTAL` once (when free disk space
/// permits), runs `incremental_vacuum`, and truncates the WAL (0.6.5 E2.4).
fn compact_after_delete_conn(conn: &Connection, db_path: &Path, free_bytes: Option<&FreeBytesFn>) {
    let auto_vacuum: i64 = conn
        .pragma_query_value(None, "auto_vacuum", |r| r.get(0))
        .unwrap_or(0);
    if auto_vacuum != 2 {
        let db_total = crate::copy::database_bytes(db_path);
        let data_dir = db_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let tmp_dir = std::env::temp_dir();
        let has_room = free_bytes.is_some_and(|probe| {
            let data_free = probe(data_dir);
            let tmp_free = probe(&tmp_dir);
            match (data_free, tmp_free) {
                (Some(df), Some(tf)) => df >= db_total.saturating_mul(2) && tf >= db_total,
                _ => false,
            }
        });
        if has_room {
            if let Err(err) = conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;") {
                tracing::warn!(error = %err, "one-time database compaction failed");
            }
        } else {
            tracing::warn!("skipping one-time database compaction: insufficient free space");
        }
    } else if let Err(err) = conn.pragma_query(None, "incremental_vacuum", |_| Ok(())) {
        // Stepped to its end: the pragma frees one page per step, and `execute_batch` would
        // take only the first.
        tracing::warn!(error = %err, "incremental database vacuum failed");
    }
    if let Err(err) = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);") {
        tracing::warn!(error = %err, "WAL truncation after delete failed");
    }
}

/// After a job panicked: a `rusqlite::Transaction` rolls back when it is dropped during
/// unwinding, but a transaction opened with plain SQL would stay open, and every later
/// write would then sit uncommitted until the connection closed (and be lost).
fn roll_back_after_panic(conn: &Connection) {
    if !conn.is_autocommit()
        && let Err(err) = conn.execute_batch("ROLLBACK")
    {
        tracing::warn!(error = %err, "rolling back after a panicked query failed");
    }
}

/// Starts the database thread. `open` runs on the thread; its outcome goes to `report`.
fn spawn<O, R>(
    db_path: Option<PathBuf>,
    free_bytes: Option<FreeBytesFn>,
    open: O,
    report: R,
) -> Result<Store, StoreError>
where
    O: FnOnce() -> Result<Connection, StoreError> + Send + 'static,
    R: FnOnce(Result<(), StoreError>) + Send + 'static,
{
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("store-db".into())
        .spawn(move || {
            let mut conn = match open() {
                Ok(conn) => {
                    report(Ok(()));
                    conn
                }
                Err(err) => {
                    report(Err(err));
                    return;
                }
            };
            while let Ok(job) = rx.recv() {
                job(&mut conn);
            }
            if let Err((_, err)) = conn.close() {
                tracing::warn!(error = %err, "closing the database failed");
            }
        })?;
    Ok(Store {
        tx,
        db_path,
        free_bytes,
    })
}

/// Opens the database file and prepares it.
fn open_file(path: &Path, options: &OpenOptions) -> Result<Connection, StoreError> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(path)?;
    configure(&mut conn, Some(DbFile { path, options }))?;
    Ok(conn)
}

/// The file behind a connection, for [`configure`]. The in-memory store has none.
struct DbFile<'a> {
    path: &'a Path,
    options: &'a OpenOptions,
}

/// Sets the connection pragmas and applies migrations, for a file after the copy its options
/// ask for.
fn configure(conn: &mut Connection, file: Option<DbFile<'_>>) -> Result<(), StoreError> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    // 0.6.5 E2.4: brand-new file databases start in INCREMENTAL auto-vacuum mode before WAL
    // and tables are created so deletes never need a full-file VACUUM later.
    if file.is_some() {
        let user_version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        let objects: i64 =
            conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        if user_version == 0 && objects == 0 {
            conn.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
        }
    }
    let mode: String =
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))?;
    if file.is_some() && !mode.eq_ignore_ascii_case("wal") {
        // Happens on file systems without shared-memory support (network shares).
        tracing::warn!(journal_mode = %mode, "SQLite refused WAL mode; continuing without it");
    }
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "secure_delete", "ON")?;
    // Makes the row deletions done by `INSERT OR REPLACE` fire DELETE triggers, so a
    // REPLACE cannot get round audit_log's append-only trigger. None of this schema's
    // triggers writes to a table that has triggers, so nothing recurses.
    conn.pragma_update(None, "recursive_triggers", "ON")?;
    crate::ids::add_contains_ci(conn)?;
    crate::ids::add_contains_words_ci(conn)?;
    // 0.5.0 A1.1. No transaction is open here, which VACUUM INTO needs.
    if let Some(DbFile { path, options }) = file
        && let Some(copy) = &options.copy_before_upgrade
        && needs_upgrade(conn)
    {
        copy_before_upgrade(conn, path, copy);
    }
    MIGRATIONS.to_latest(conn)?;
    Ok(())
}

/// Between the database's file name and a copy's label: `app.db.before-0.5.0`.
const COPY_INFIX: &str = ".before-";

/// Ends the name of a copy that is still being written.
const PARTIAL_SUFFIX: &str = ".partial";

/// The longest label a copy's name may carry.
const MAX_LABEL_LEN: usize = 64;

/// Whether the file holds an existing database that [`MIGRATIONS`] will change: not a new one
/// (version 0), not an up-to-date one, and not one from a newer app (which `to_latest`
/// refuses).
fn needs_upgrade(conn: &Connection) -> bool {
    let latest = i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX);
    // If the version can't be read, `to_latest` reads it again and reports why.
    conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
        .is_ok_and(|current| 0 < current && current < latest)
}

/// Writes the copy `copy` describes next to `db`, then deletes the older copies past
/// `copy.keep` (see [`UpgradeCopy`]). It never fails: on any error it logs a warning, removes
/// its unfinished `.partial` file and returns, and the upgrade goes ahead without a copy.
fn copy_before_upgrade(conn: &Connection, db: &Path, copy: &UpgradeCopy) {
    if !is_copy_label(&copy.label) {
        tracing::warn!(
            label = ?copy.label,
            "no copy of the database before its upgrade: the label may hold only letters, \
             digits, dots and dashes"
        );
        return;
    }
    let Some(db_name) = db.file_name().and_then(|n| n.to_str()) else {
        tracing::warn!("no copy of the database before its upgrade: its file name is not text");
        return;
    };
    let name = format!("{db_name}{COPY_INFIX}{}", copy.label);
    let target = db.with_file_name(&name);
    let partial = db.with_file_name(format!("{name}{PARTIAL_SUFFIX}"));
    // Whatever is there already (a copy, a folder, a link) is kept, and never written
    // through: `symlink_metadata` does not follow a link.
    match std::fs::symlink_metadata(&target) {
        Ok(_) => {
            tracing::info!(
                copy = %name,
                "the copy's name is taken, normally by the copy from an earlier try at this \
                 upgrade; keeping it"
            );
            return;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            tracing::warn!(
                copy = %name,
                error = %e,
                "no copy of the database before its upgrade: could not look for an earlier one"
            );
            return;
        }
    }
    // VACUUM INTO refuses a file that is not empty: an unfinished copy left by a crash goes.
    if let Err(e) = remove_partial(&partial) {
        tracing::warn!(
            copy = %name,
            error = %e,
            "no copy of the database before its upgrade: an unfinished one can't be removed"
        );
        return;
    }
    if let Err(e) = write_copy(conn, &partial, &target) {
        tracing::warn!(
            copy = %name,
            error = %e,
            "the copy of the database before its upgrade failed; upgrading without it"
        );
        if let Err(e) = remove_partial(&partial) {
            tracing::warn!(
                copy = %name,
                error = %e,
                "could not remove the unfinished copy of the database"
            );
        }
        return;
    }
    tracing::info!(copy = %name, "copied the database before upgrading it");
    prune_copies(db, db_name, &name, copy.keep);
}

/// Removes an unfinished copy; one that is not there is fine. Only a file is removed, never
/// a folder.
fn remove_partial(partial: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(partial) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// `VACUUM INTO` the `.partial` file, flushes it to disk, then gives it the copy's name.
fn write_copy(conn: &Connection, partial: &Path, target: &Path) -> Result<(), StoreError> {
    let partial_text = partial.to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "the database's path is not text",
        )
    })?;
    conn.execute("VACUUM INTO ?1", [partial_text])?;
    // On disk before it has the copy's name, so that a power cut can't leave a copy that
    // looks complete but is not. Windows flushes only a file opened for writing.
    std::fs::OpenOptions::new()
        .write(true)
        .open(partial)?
        .sync_all()?;
    std::fs::rename(partial, target)?;
    // The folder is not flushed after the rename, so on some file systems a power cut just
    // after it can lose the new name. The complete `.partial` then stays; the next start
    // replaces it only if the upgrade was lost too, as no copy is tried otherwise.
    Ok(())
}

/// Deletes the older copies of `db` so that `keep` copies stay (at least 1), `current`, the
/// copy just written, always among them; the others go least recently modified first. Only
/// plain files named like a copy this code writes count: never a folder, a link, an
/// unfinished `.partial`, SQLite's own files, the database kept before a restore
/// (`before-restore-<stamp>`, which the app never deletes) or anything else in the folder.
fn prune_copies(db: &Path, db_name: &str, current: &str, keep: usize) {
    let dir = match db.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) => {
            tracing::warn!(error = %e, "could not list the older copies of the database");
            return;
        }
    };
    let prefix = format!("{db_name}{COPY_INFIX}");
    let mut older: Vec<(SystemTime, String)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let label = name.strip_prefix(&prefix)?;
            // `file_type` does not follow a link.
            let plain_file = entry.file_type().ok()?.is_file();
            if name == current
                || label.starts_with(crate::copy::RESTORE_LABEL)
                || !is_copy_label(label)
                || !plain_file
            {
                return None;
            }
            // A copy whose age can't be read is kept.
            let modified = entry.metadata().ok()?.modified().ok()?;
            Some((modified, name))
        })
        .collect();
    // Newest first.
    older.sort_by(|a, b| b.cmp(a));
    for (_, name) in older.into_iter().skip(keep.max(1) - 1) {
        match std::fs::remove_file(dir.join(&name)) {
            Ok(()) => tracing::info!(copy = %name, "deleted an older copy of the database"),
            Err(e) => tracing::warn!(
                copy = %name,
                error = %e,
                "could not delete an older copy of the database"
            ),
        }
    }
}

/// Whether `label` may name a copy: 1 to 64 ASCII letters, digits, dots and dashes, not
/// ending in a dot (Windows drops it from a file name) and not ending like the files kept
/// beside a database (SQLite's `-wal`, `-shm` and `-journal`, and `.partial`).
fn is_copy_label(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    (1..=MAX_LABEL_LEN).contains(&label.len())
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !label.ends_with('.')
        && !["-wal", "-shm", "-journal", PARTIAL_SUFFIX]
            .iter()
            .any(|end| lower.ends_with(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn file_database_uses_wal_and_foreign_keys() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested").join("app.sqlite3");
        let store = Store::open(&path).await.expect("open");
        let (mode, fk, sync, busy) = store
            .call(|conn| {
                let mode: String = conn.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
                let fk: i64 = conn.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
                let sync: i64 = conn.pragma_query_value(None, "synchronous", |r| r.get(0))?;
                let busy: i64 = conn.pragma_query_value(None, "busy_timeout", |r| r.get(0))?;
                Ok((mode, fk, sync, busy))
            })
            .await
            .expect("pragmas");
        assert_eq!(mode.to_ascii_lowercase(), "wal");
        assert_eq!(fk, 1);
        assert_eq!(sync, 1, "synchronous=NORMAL is 1");
        assert_eq!(busy, 5000);
        assert!(path.exists());
        let recursive: i64 = store
            .call(|conn| Ok(conn.pragma_query_value(None, "recursive_triggers", |r| r.get(0))?))
            .await
            .expect("recursive_triggers");
        assert_eq!(recursive, 1);
    }

    #[tokio::test]
    async fn reopening_keeps_data_and_schema_version() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.sqlite3");
        {
            let store = Store::open(&path).await.expect("open");
            store.set_setting("k", &42_u32).await.expect("set");
        }
        // The first thread exits once its last handle is gone; reopening must still work
        // even if it is closing concurrently (busy_timeout covers the overlap).
        let store = Store::open(&path).await.expect("reopen");
        let v: Option<u32> = store.get_setting("k").await.expect("get");
        assert_eq!(v, Some(42));
        let version: i64 = store
            .call(|conn| Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?))
            .await
            .expect("user_version");
        assert!(version >= 1, "migrations ran exactly once: {version}");
    }

    #[tokio::test]
    async fn panic_in_job_is_reported_and_thread_survives() {
        let store = Store::open_in_memory().expect("open");
        let err = store
            .call(|_conn| -> Result<(), StoreError> { panic!("boom") })
            .await
            .expect_err("panics are errors");
        assert!(matches!(err, StoreError::Panicked));
        store
            .set_setting("still", &true)
            .await
            .expect("thread alive");
    }

    #[tokio::test]
    async fn panic_inside_an_open_transaction_does_not_strand_later_writes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.sqlite3");
        {
            let store = Store::open(&path).await.expect("open");
            let err = store
                .call(|conn| -> Result<(), StoreError> {
                    conn.execute_batch("BEGIN")?;
                    conn.execute(
                        "INSERT INTO settings (key, value, updated_at) VALUES ('lost', '1', 0)",
                        [],
                    )?;
                    panic!("boom inside a transaction")
                })
                .await
                .expect_err("panics are errors");
            assert!(matches!(err, StoreError::Panicked));
            let autocommit = store
                .call(|conn| Ok(conn.is_autocommit()))
                .await
                .expect("autocommit");
            assert!(autocommit, "the half-done transaction was rolled back");
            store.set_setting("kept", &1_u8).await.expect("set");
        }
        // A fresh connection sees the later write (committed) and not the rolled-back one.
        let store = Store::open(&path).await.expect("reopen");
        assert_eq!(store.get_setting::<u8>("kept").await.expect("get"), Some(1));
        assert_eq!(store.get_setting::<u8>("lost").await.expect("get"), None);
    }

    #[tokio::test]
    async fn stopped_thread_is_an_error_not_a_panic() {
        // A handle whose thread is gone: the receiver is dropped.
        let (tx, rx) = mpsc::channel::<Job>();
        drop(rx);
        let store = Store {
            tx,
            db_path: None,
            free_bytes: None,
        };
        let err = store.get_setting::<u32>("k").await.expect_err("closed");
        assert!(matches!(err, StoreError::Closed));

        // A thread that drops the job without answering.
        let (tx, rx) = mpsc::channel::<Job>();
        let store = Store {
            tx,
            db_path: None,
            free_bytes: None,
        };
        let consumer = std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                drop(job);
            }
        });
        let err = store.get_setting::<u32>("k").await.expect_err("unanswered");
        assert!(matches!(err, StoreError::Closed));
        drop(store);
        consumer
            .join()
            .expect("consumer exits when the last handle is dropped");
    }

    #[tokio::test]
    async fn database_from_newer_app_is_refused() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.sqlite3");
        {
            let conn = Connection::open(&path).expect("open raw");
            conn.pragma_update(None, "user_version", 999).expect("bump");
        }
        let err = Store::open(&path).await.expect_err("too new");
        assert!(matches!(err, StoreError::Migration(_)), "{err:?}");
    }

    #[tokio::test]
    async fn open_fails_cleanly_on_a_directory() {
        let dir = tempfile::tempdir().expect("tempdir");
        let err = Store::open(dir.path())
            .await
            .expect_err("a folder is not a database");
        assert!(
            matches!(err, StoreError::Sqlite(_) | StoreError::Io(_)),
            "{err:?}"
        );
    }

    // 0.5.0 A1.1: the copy before a schema upgrade.

    use std::fs::File;
    use std::io::{Seek, SeekFrom, Write};

    use rusqlite::OpenFlags;

    use crate::schema::MigrationError;

    /// The version every upgrade ends at.
    fn latest() -> i64 {
        i64::try_from(MIGRATIONS.len()).expect("migration count")
    }

    /// Asks for a copy named `label`, keeping two, as the app does.
    fn copy_as(label: &str) -> OpenOptions {
        OpenOptions {
            copy_before_upgrade: Some(UpgradeCopy {
                label: label.to_owned(),
                keep: 2,
            }),
            free_bytes: None,
        }
    }

    /// Writes the database an older app left at `path`: version 4 (`MIGRATIONS.first(4)`),
    /// in WAL mode, holding a chat and a message that is in the search index.
    fn old_database(path: &Path) {
        let mut conn = Connection::open(path).expect("open raw");
        conn.pragma_update(None, "journal_mode", "WAL")
            .expect("wal");
        MIGRATIONS.first(4).to_latest(&mut conn).expect("version 4");
        conn.execute_batch(
            "INSERT INTO chats (title, created_at, updated_at) VALUES ('kept chat', 1, 2);
             INSERT INTO messages (chat_id, role, content, search_text, created_at) \
             VALUES (1, 'user', '[]', 'a lighthouse at dusk', 3);",
        )
        .expect("rows");
    }

    /// Every name in `dir`, sorted.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .expect("list")
            .map(|e| e.expect("entry").file_name().into_string().expect("utf-8"))
            .collect();
        names.sort();
        names
    }

    /// The names in `dir` that start like a copy of `app.db` (unfinished ones included).
    fn copies_in(dir: &Path) -> Vec<String> {
        names_in(dir)
            .into_iter()
            .filter(|n| n.starts_with("app.db.before-"))
            .collect()
    }

    /// Writes `name` in `dir` holding its own name, last modified at `when`.
    fn file_at(dir: &Path, name: &str, when: SystemTime) {
        let path = dir.join(name);
        std::fs::write(&path, name).expect("write");
        File::options()
            .write(true)
            .open(&path)
            .expect("open for the time")
            .set_modified(when)
            .expect("set modified");
    }

    async fn schema_version(store: &Store) -> i64 {
        store
            .call(|conn| Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?))
            .await
            .expect("user_version")
    }

    async fn chat_titles(store: &Store) -> Vec<String> {
        store
            .call(|conn| {
                let mut stmt = conn.prepare("SELECT title FROM chats ORDER BY id")?;
                let titles = stmt
                    .query_map([], |r| r.get(0))?
                    .collect::<Result<Vec<String>, _>>()?;
                Ok(titles)
            })
            .await
            .expect("titles")
    }

    /// Opens a copy read-only and returns its version, its chat titles and whether the
    /// search index finds the message.
    fn read_copy(path: &Path) -> (i64, Vec<String>, i64) {
        let conn =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).expect("open copy");
        let check: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .expect("integrity_check");
        assert_eq!(check, "ok");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("user_version");
        let mut stmt = conn
            .prepare("SELECT title FROM chats ORDER BY id")
            .expect("prepare");
        let titles = stmt
            .query_map([], |r| r.get(0))
            .expect("query")
            .collect::<Result<Vec<String>, _>>()
            .expect("titles");
        let hits: i64 = conn
            .query_row(
                "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH 'lighthouse'",
                [],
                |r| r.get(0),
            )
            .expect("search");
        (version, titles, hits)
    }

    /// Adds a table to the database at `path` and overwrites its only page with 0xFF bytes,
    /// so that reading it fails as "database disk image is malformed". No upgrade step reads
    /// this table (no step made it, it has no foreign keys and none point at it), but
    /// `VACUUM INTO` copies every table, so it fails part way, after it has started its
    /// file: checked here with a copy into another folder.
    fn damage_a_table_only_vacuum_reads(path: &Path) {
        let (page_size, root) = {
            let conn = Connection::open(path).expect("open raw");
            conn.execute_batch(
                "CREATE TABLE not_the_apps (note TEXT);
                 INSERT INTO not_the_apps (note) VALUES ('read only by VACUUM INTO');",
            )
            .expect("table");
            let page_size: i64 = conn
                .pragma_query_value(None, "page_size", |r| r.get(0))
                .expect("page_size");
            let root: i64 = conn
                .query_row(
                    "SELECT rootpage FROM sqlite_master WHERE name = 'not_the_apps'",
                    [],
                    |r| r.get(0),
                )
                .expect("rootpage");
            (
                u64::try_from(page_size).expect("page size"),
                u64::try_from(root).expect("root page"),
            )
        };
        // Closing the last connection folded the log into the file and removed it, so the
        // page is read from the file.
        let mut wal = path.as_os_str().to_owned();
        wal.push("-wal");
        assert!(!Path::new(&wal).exists(), "no log is left");
        let mut file = File::options().write(true).open(path).expect("open file");
        file.seek(SeekFrom::Start((root - 1) * page_size))
            .expect("seek");
        file.write_all(&vec![0xFF; usize::try_from(page_size).expect("page size")])
            .expect("damage");
        file.sync_all().expect("flush");
        drop(file);

        let elsewhere = tempfile::tempdir().expect("elsewhere");
        let out = elsewhere.path().join("out.db");
        let conn = Connection::open(path).expect("open raw");
        conn.execute("VACUUM INTO ?1", [out.to_str().expect("utf-8")])
            .expect_err("VACUUM INTO meets the damaged page");
        drop(conn);
        assert!(out.exists(), "VACUUM INTO had started its file");
    }

    #[tokio::test]
    async fn upgrade_copies_the_file_first() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        old_database(&path);

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(chat_titles(&store).await, ["kept chat"]);
        // Exactly the copy: no unfinished `.partial` is left, and the name is never
        // `app.db-<anything>`, which SQLite owns.
        assert_eq!(copies_in(dir.path()), ["app.db.before-0.5.0"]);
        let (version, titles, hits) = read_copy(&dir.path().join("app.db.before-0.5.0"));
        assert_eq!(version, 4, "the copy was written before the upgrade");
        assert_eq!(titles, ["kept chat"]);
        assert_eq!(hits, 1, "the search index came along");
    }

    #[tokio::test]
    async fn no_copy_for_a_new_database() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(copies_in(dir.path()), Vec::<String>::new());
    }

    #[tokio::test]
    async fn no_copy_when_nothing_to_upgrade() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        drop(Store::open(&path).await.expect("first open"));

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("second open");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(copies_in(dir.path()), Vec::<String>::new());
    }

    #[tokio::test]
    async fn too_new_makes_no_copy() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        {
            let conn = Connection::open(&path).expect("open raw");
            conn.pragma_update(None, "user_version", latest() + 1)
                .expect("newer");
        }

        let err = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect_err("too new");

        assert!(
            matches!(&err, StoreError::Migration(e) if matches!(**e, MigrationError::TooNew { .. })),
            "{err:?}"
        );
        assert_eq!(copies_in(dir.path()), Vec::<String>::new());
    }

    #[tokio::test]
    async fn only_the_newest_two_copies_are_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let now = SystemTime::now();
        let hours_ago = |h: u64| now - Duration::from_secs(h * 3600);
        file_at(dir.path(), "app.db.before-0.2.0", hours_ago(3));
        file_at(dir.path(), "app.db.before-0.3.0", hours_ago(2));
        file_at(dir.path(), "app.db.before-0.4.0", hours_ago(1));
        old_database(&path);

        let _store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(
            copies_in(dir.path()),
            ["app.db.before-0.4.0", "app.db.before-0.5.0"]
        );
    }

    #[tokio::test]
    async fn existing_copy_for_this_version_is_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let earlier = dir.path().join("app.db.before-0.5.0");
        std::fs::write(&earlier, b"the copy from an earlier try").expect("write");
        old_database(&path);

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(
            std::fs::read(&earlier).expect("read"),
            b"the copy from an earlier try"
        );
        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(copies_in(dir.path()), ["app.db.before-0.5.0"]);
    }

    #[tokio::test]
    async fn failed_copy_still_opens() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        // A folder where the unfinished copy goes: it can be neither removed nor written.
        let partial = dir.path().join("app.db.before-0.5.0.partial");
        std::fs::create_dir(&partial).expect("folder");
        std::fs::write(partial.join("inside.txt"), b"not the app's").expect("write");
        old_database(&path);

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("the upgrade still runs");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(chat_titles(&store).await, ["kept chat"]);
        assert!(!dir.path().join("app.db.before-0.5.0").exists());
        // A folder is never deleted, let alone with what is in it.
        assert_eq!(
            std::fs::read(partial.join("inside.txt")).expect("still there"),
            b"not the app's"
        );
    }

    /// The copy fails part way, after its file was started (here `VACUUM INTO` meets a
    /// damaged page; a full disk, a failed flush or a failed rename take the same way out):
    /// the unfinished file is removed, no older copy is deleted, and the upgrade still runs.
    #[tokio::test]
    async fn a_copy_that_fails_part_way_is_removed_and_older_ones_stay() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let long_ago = |h: u64| SystemTime::now() - Duration::from_secs(h * 3600);
        let older = [
            "app.db.before-0.2.0",
            "app.db.before-0.3.0",
            "app.db.before-0.4.0",
        ];
        for (h, name) in older.iter().enumerate() {
            file_at(dir.path(), name, long_ago(10 - h as u64));
        }
        old_database(&path);
        damage_a_table_only_vacuum_reads(&path);

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("the upgrade still runs");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(chat_titles(&store).await, ["kept chat"]);
        // Neither the copy nor its unfinished `.partial` file is there, and every older copy
        // is, untouched: they may be the only ones.
        assert_eq!(copies_in(dir.path()), older);
        for name in older {
            assert_eq!(
                std::fs::read_to_string(dir.path().join(name)).expect("read"),
                name
            );
        }
    }

    #[tokio::test]
    async fn label_with_path_characters_makes_no_copy() {
        let root = tempfile::tempdir().expect("tempdir");
        let data = root.path().join("data");
        std::fs::create_dir(&data).expect("data folder");
        // The folder a path built from `<file name>.before-../x` would put `x` in.
        std::fs::create_dir(data.join("app.db.before-..")).expect("bait folder");
        let before = copies_in(&data);
        let path = data.join("app.db");
        old_database(&path);

        let store = Store::open_with(&path, copy_as("../x"))
            .await
            .expect("open");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(copies_in(&data), before, "no copy in the data folder");
        for bait in &before {
            assert_eq!(names_in(&data.join(bait)), Vec::<String>::new(), "{bait}");
        }
        assert_eq!(names_in(root.path()), ["data"], "nothing next to it");
    }

    /// Store::open is unchanged for its callers: it upgrades and asks for no copy.
    #[tokio::test]
    async fn open_without_options_makes_no_copy() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        old_database(&path);

        let store = Store::open(&path).await.expect("open");

        assert_eq!(schema_version(&store).await, latest());
        assert_eq!(chat_titles(&store).await, ["kept chat"]);
        assert_eq!(copies_in(dir.path()), Vec::<String>::new());
    }

    /// The hand check's case: an upgrade step fails because its table exists. The copy is
    /// there already, and the failed step changed nothing.
    #[tokio::test]
    async fn copy_is_made_even_when_the_upgrade_then_fails() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        old_database(&path);
        {
            // Step 5 creates this table (a shipped step never changes), so it fails.
            let conn = Connection::open(&path).expect("open raw");
            conn.execute_batch("CREATE TABLE voice_models (id TEXT)")
                .expect("in the way");
        }

        let err = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect_err("step 5 fails");

        assert!(
            matches!(&err, StoreError::Migration(e)
                if matches!(**e, MigrationError::Step { step: 5, .. })),
            "{err:?}"
        );
        let (version, titles, hits) = read_copy(&dir.path().join("app.db.before-0.5.0"));
        assert_eq!(
            (version, titles, hits),
            (4, vec!["kept chat".to_owned()], 1)
        );
        let conn = Connection::open(&path).expect("open raw");
        let now: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .expect("user_version");
        assert_eq!(now, 4, "the failed step was rolled back");
    }

    /// A crash while writing leaves an unfinished copy; the next try replaces it.
    #[tokio::test]
    async fn a_stale_partial_is_replaced() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        std::fs::write(
            dir.path().join("app.db.before-0.5.0.partial"),
            b"half a copy",
        )
        .expect("write");
        old_database(&path);

        let _store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(copies_in(dir.path()), ["app.db.before-0.5.0"]);
        let (version, titles, _) = read_copy(&dir.path().join("app.db.before-0.5.0"));
        assert_eq!((version, titles), (4, vec!["kept chat".to_owned()]));
    }

    /// Older copies dated in the future (a clock that was wrong) never push out the copy
    /// just made.
    #[tokio::test]
    async fn the_new_copy_is_kept_when_older_ones_look_newer() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let later = |h: u64| SystemTime::now() + Duration::from_secs(h * 3600);
        file_at(dir.path(), "app.db.before-0.3.0", later(1));
        file_at(dir.path(), "app.db.before-0.4.0", later(2));
        old_database(&path);

        let _store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(
            copies_in(dir.path()),
            ["app.db.before-0.4.0", "app.db.before-0.5.0"]
        );
    }

    /// Pruning deletes only plain files named like a copy this code makes: never a folder,
    /// a link, an unfinished copy, SQLite's own files or anyone else's file.
    #[tokio::test]
    async fn pruning_leaves_other_files_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let long_ago = SystemTime::now() - Duration::from_secs(30 * 24 * 3600);
        let others = [
            "app.db.before-old notes",
            "app.db.before-0.1.0.partial",
            "app.db.before-0.1.0-wal",
            "app.db.before-0.1.0-journal",
            "app.db.before-",
            "other.db.before-0.1.0",
            "notes.txt",
        ];
        for name in others {
            file_at(dir.path(), name, long_ago);
        }
        std::fs::create_dir(dir.path().join("app.db.before-0.0.9")).expect("folder");
        for label in ["0.2.0", "0.3.0", "0.4.0"] {
            file_at(dir.path(), &format!("app.db.before-{label}"), long_ago);
        }
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().expect("outside");
            let target = outside.path().join("kept.txt");
            std::fs::write(&target, b"outside").expect("write");
            std::os::unix::fs::symlink(&target, dir.path().join("app.db.before-0.0.8"))
                .expect("link");
            old_database(&path);
            let _store = Store::open_with(&path, copy_as("0.5.0"))
                .await
                .expect("open");
            assert_eq!(std::fs::read(&target).expect("read"), b"outside");
            assert!(
                dir.path()
                    .join("app.db.before-0.0.8")
                    .symlink_metadata()
                    .expect("link kept")
                    .file_type()
                    .is_symlink()
            );
        }
        #[cfg(not(unix))]
        {
            old_database(&path);
            let _store = Store::open_with(&path, copy_as("0.5.0"))
                .await
                .expect("open");
        }

        let names = names_in(dir.path());
        for name in others {
            assert!(names.iter().any(|n| n == name), "{name} was deleted");
        }
        assert!(dir.path().join("app.db.before-0.0.9").is_dir());
        assert!(!names.iter().any(|n| n == "app.db.before-0.2.0"));
        assert!(!names.iter().any(|n| n == "app.db.before-0.3.0"));
        assert!(names.iter().any(|n| n == "app.db.before-0.4.0"));
        assert!(names.iter().any(|n| n == "app.db.before-0.5.0"));
    }

    /// When no new copy is written (it failed, or one for this upgrade exists), no older
    /// copy is deleted: they may be the only ones.
    #[tokio::test]
    async fn nothing_is_deleted_when_no_copy_is_made() {
        let long_ago = |h: u64| SystemTime::now() - Duration::from_secs(h * 3600);
        let older = [
            "app.db.before-0.2.0",
            "app.db.before-0.3.0",
            "app.db.before-0.4.0",
        ];

        // The copy can't start: a folder has its unfinished file's name. (A copy that fails
        // part way: a_copy_that_fails_part_way_is_removed_and_older_ones_stay.)
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        for (h, name) in older.iter().enumerate() {
            file_at(dir.path(), name, long_ago(10 - h as u64));
        }
        std::fs::create_dir(dir.path().join("app.db.before-0.5.0.partial")).expect("folder");
        old_database(&path);
        drop(
            Store::open_with(&path, copy_as("0.5.0"))
                .await
                .expect("open"),
        );
        for name in older {
            assert!(dir.path().join(name).is_file(), "{name} was deleted");
        }

        // A copy for this upgrade exists already.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        for (h, name) in older.iter().enumerate() {
            file_at(dir.path(), name, long_ago(10 - h as u64));
        }
        file_at(dir.path(), "app.db.before-0.5.0", long_ago(1));
        old_database(&path);
        drop(
            Store::open_with(&path, copy_as("0.5.0"))
                .await
                .expect("open"),
        );
        for name in older {
            assert!(dir.path().join(name).is_file(), "{name} was deleted");
        }
    }

    /// A link where the copy goes is kept, and nothing is written through it.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_at_the_copy_name_is_left_alone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let outside = tempfile::tempdir().expect("outside");
        let path = dir.path().join("app.db");
        let link = dir.path().join("app.db.before-0.5.0");
        let pointed_at = outside.path().join("written-through");
        std::os::unix::fs::symlink(&pointed_at, &link).expect("link");
        old_database(&path);

        let store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(schema_version(&store).await, latest());
        assert!(!pointed_at.exists(), "nothing was written through the link");
        assert!(
            link.symlink_metadata()
                .expect("kept")
                .file_type()
                .is_symlink()
        );
        assert_eq!(names_in(outside.path()), Vec::<String>::new());
    }

    #[test]
    fn copy_labels_are_checked() {
        for good in ["0.5.0", "0.5.0-beta.1", "1.0.0-rc.2", "A1", &"9".repeat(64)] {
            assert!(is_copy_label(good), "{good:?} is refused");
        }
        for bad in [
            "",
            "../x",
            "..\\x",
            "a/b",
            "/x",
            "C:x",
            "0.5.0+build.7",
            "0.5.0 beta",
            "0.5.0\n",
            "0.5.0é",
            "0.5.0.",
            "..",
            "0.5.0.partial",
            "0.5.0-wal",
            "0.5.0-SHM",
            "0.5.0-journal",
            &"9".repeat(65),
        ] {
            assert!(!is_copy_label(bad), "{bad:?} is accepted");
        }
        // The app labels its copies with its version, which must pass.
        assert!(is_copy_label(env!("CARGO_PKG_VERSION")));
    }

    #[tokio::test]
    async fn a_new_database_starts_with_incremental_compaction_and_wipes_deleted_text() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let opts = OpenOptions {
            copy_before_upgrade: None,
            free_bytes: Some(Arc::new(|_| Some(1024 * 1024 * 1024))),
        };
        let store = Store::open_with(&path, opts).await.expect("open");
        let (av, sd): (i64, i64) = store
            .call(|c| {
                Ok((
                    c.pragma_query_value(None, "auto_vacuum", |r| r.get(0))?,
                    c.pragma_query_value(None, "secure_delete", |r| r.get(0))?,
                ))
            })
            .await
            .expect("pragmas");
        assert_eq!(av, 2, "INCREMENTAL auto_vacuum");
        assert_eq!(sd, 1, "secure_delete ON");

        let marker = "DELETED_CHAT_CANARY_XYZZY_98765";
        let cid = store
            .create_chat(crate::chats::NewChat {
                title: "secret".into(),
                ..Default::default()
            })
            .await
            .expect("chat");
        store
            .insert_message(crate::chats::NewMessage {
                chat_id: cid,
                parent_id: None,
                role: crate::chats::Role::User,
                content: serde_json::json!([{ "type": "text", "text": marker }]),
                reasoning: None,
                status: crate::chats::MessageStatus::Complete,
                model_ref: None,
                search_text: marker.into(),
            })
            .await
            .expect("msg");
        store.delete_chat(cid).await.expect("delete");
        drop(store);

        let bytes = std::fs::read(&path).expect("read db");
        assert!(
            !bytes.windows(marker.len()).any(|w| w == marker.as_bytes()),
            "deleted message text lingered in app.db"
        );
        let wal = path.with_file_name("app.db-wal");
        if wal.exists() {
            let wal_bytes = std::fs::read(&wal).expect("read wal");
            assert!(
                !wal_bytes
                    .windows(marker.len())
                    .any(|w| w == marker.as_bytes()),
                "deleted message text lingered in app.db-wal"
            );
        }
    }

    #[tokio::test]
    async fn compaction_switches_older_db_when_space_allows_and_skips_when_tight() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("legacy.db");
        old_database(&path);

        // Tight free space -> skips one-time VACUUM (auto_vacuum stays 0).
        let tight = Store::open_with(
            &path,
            OpenOptions {
                copy_before_upgrade: None,
                free_bytes: Some(Arc::new(|_| Some(10))),
            },
        )
        .await
        .expect("open tight");
        let cid = tight
            .create_chat(crate::chats::NewChat {
                title: "x".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        tight.delete_chat(cid).await.unwrap();
        let av_tight: i64 = tight
            .call(|c| Ok(c.pragma_query_value(None, "auto_vacuum", |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(av_tight, 0);
        drop(tight);

        // Ample free space -> switches to INCREMENTAL (2) once.
        let roomy = Store::open_with(
            &path,
            OpenOptions {
                copy_before_upgrade: None,
                free_bytes: Some(Arc::new(|_| Some(1024 * 1024 * 1024))),
            },
        )
        .await
        .expect("open roomy");
        let cid2 = roomy
            .create_chat(crate::chats::NewChat {
                title: "y".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        roomy.delete_chat(cid2).await.unwrap();
        let av_roomy: i64 = roomy
            .call(|c| Ok(c.pragma_query_value(None, "auto_vacuum", |r| r.get(0))?))
            .await
            .unwrap();
        assert_eq!(av_roomy, 2);
    }

    #[tokio::test]
    async fn copy_to_preserves_wal_and_external_visibility() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let store = Store::open_with(
            &path,
            OpenOptions {
                copy_before_upgrade: None,
                free_bytes: Some(Arc::new(|_| Some(1024 * 1024 * 1024))),
            },
        )
        .await
        .expect("open");
        let c1 = store
            .create_chat(crate::chats::NewChat {
                title: "before-copy".into(),
                ..Default::default()
            })
            .await
            .expect("chat 1");

        let copy_path = dir.path().join("backups").join("app-2026-12-17.db");
        let info = store.copy_to(&copy_path).await.expect("copy_to");
        assert_eq!(info.user_version, crate::latest_schema_version());
        assert!(copy_path.exists());

        // WAL and SHM stay alive after copy_to, and an independent connection opening, writing,
        // and closing must not unlink them out from under the running Store.
        {
            let ext = Connection::open(&path).expect("ext 1");
            ext.execute(
                "INSERT INTO approved_folders (path, chat_id, created_at) VALUES (?1, ?2, 1)",
                rusqlite::params!["/ext-1", c1.0],
            )
            .expect("ext insert 1");
        }
        assert!(
            dir.path().join("app.db-wal").exists(),
            "app.db-wal must remain while Store is open"
        );
        let folders1 = store.approved_folders_for_chat(c1).await.expect("list 1");
        assert_eq!(folders1.len(), 1);
        assert_eq!(folders1[0].path, "/ext-1");

        // A second external write after a Store write and a chat delete must still be visible.
        let c2 = store
            .create_chat(crate::chats::NewChat {
                title: "to-delete".into(),
                ..Default::default()
            })
            .await
            .expect("chat 2");
        store.delete_chat(c2).await.expect("delete");

        let c3 = store
            .create_chat(crate::chats::NewChat {
                title: "after-delete".into(),
                ..Default::default()
            })
            .await
            .expect("chat 3");
        {
            let ext = Connection::open(&path).expect("ext 2");
            ext.execute(
                "INSERT INTO approved_folders (path, chat_id, created_at) VALUES (?1, ?2, 2)",
                rusqlite::params!["/ext-2", c3.0],
            )
            .expect("ext insert 2");
        }
        let folders3 = store.approved_folders_for_chat(c3).await.expect("list 3");
        assert_eq!(folders3.len(), 1);
        assert_eq!(folders3[0].path, "/ext-2");
    }

    /// The database kept before a restore is never deleted, and takes no upgrade copy's place.
    #[tokio::test]
    async fn copies_kept_before_a_restore_are_never_pruned() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        old_database(&path);
        for name in [
            "app.db.before-0.4.0",
            "app.db.before-restore-20261215-120000",
            "app.db.before-restore-20261216-120000",
        ] {
            std::fs::write(dir.path().join(name), name).expect("write");
        }

        let _store = Store::open_with(&path, copy_as("0.5.0"))
            .await
            .expect("open");

        assert_eq!(
            copies_in(dir.path()),
            [
                "app.db.before-0.4.0",
                "app.db.before-0.5.0",
                "app.db.before-restore-20261215-120000",
                "app.db.before-restore-20261216-120000",
            ]
        );
    }

    #[tokio::test]
    async fn deleting_a_large_chat_gives_every_freed_page_back() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("app.db");
        let store = Store::open(&path).await.expect("open");
        let chat = store
            .create_chat(crate::chats::NewChat::default())
            .await
            .expect("chat");
        store
            .insert_message(crate::chats::NewMessage {
                chat_id: chat,
                parent_id: None,
                role: crate::chats::Role::User,
                content: serde_json::json!("x".repeat(1024 * 1024)),
                reasoning: None,
                status: crate::chats::MessageStatus::Complete,
                model_ref: None,
                search_text: String::new(),
            })
            .await
            .expect("message");
        store.delete_chat(chat).await.expect("delete");
        let free: i64 = store
            .call(|c| Ok(c.pragma_query_value(None, "freelist_count", |r| r.get(0))?))
            .await
            .expect("freelist_count");
        assert_eq!(free, 0);
    }
}
