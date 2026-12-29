//! Ask my folder (0.6.5 C1.3): local document libraries, watched folders, scanned files,
//! and indexed passages (text + 8-bit vectors + FTS5 index).
//!
//! Privacy invariant: this module writes **no log lines** (no tracing or log macros, and
//! no stdout/stderr printing). Errors are returned to callers, which log only counts and
//! ids. Deletions always run under `PRAGMA secure_delete = ON` (restoring the previous value
//! afterward), explicitly delete `library_chunks` before any cascading delete so FTS5 delete
//! triggers run, optimize/clear the FTS5 index, and checkpoint the WAL with `TRUNCATE`.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::{now_ms, sql_enum, sql_limit};

/// The default library ("Your library") created by the `LIBRARY` migration. Cannot be deleted.
pub const DEFAULT_LIBRARY_ID: i64 = 1;

/// Maximum rows returned by [`Store::list_library_files`].
pub const MAX_LIBRARY_FILES_PAGE: u32 = 200;

/// How many times an unchanged document that could not be read is read, before scans leave it
/// alone until it changes or [`Store::retry_unreadable_library_docs`] is called.
const MAX_UNREADABLE_READS: u32 = 3;

sql_enum!(
    /// Supported document kinds in a local library.
    LibraryDocKind, "library document kind" {
        /// PDF document.
        Pdf => "pdf",
        /// Word (.docx) document.
        Docx => "docx",
        /// Markdown text document.
        Md => "md",
        /// Plain text document.
        Txt => "txt",
    }
);

sql_enum!(
    /// Indexing state of one library document.
    LibraryDocState, "library document state" {
        /// Queued to be read and embedded.
        Pending => "pending",
        /// Indexed and searchable.
        Ready => "ready",
        /// Skipped (see [`LibrarySkipReason`]).
        Skipped => "skipped",
        /// Reading or embedding failed.
        Failed => "failed",
    }
);

sql_enum!(
    /// Why a library document was skipped or failed.
    LibrarySkipReason, "library skip reason" {
        /// Scanned PDF with no extractable text layer.
        Scanned => "scanned",
        /// File exceeds the size limit.
        TooBig => "too_big",
        /// Password-protected or locked file.
        Locked => "locked",
        /// Unreadable or corrupt file.
        Unreadable => "unreadable",
        /// Library passage cap reached.
        Full => "full",
        /// Cloud placeholder file (OneDrive / iCloud Drive) not present locally.
        OnlineOnly => "online_only",
    }
);

/// A row of `libraries`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    /// Row id (`1` is the default library).
    pub id: i64,
    /// Display name.
    pub name: String,
    /// Embedding model id that produced the stored vectors, if any.
    pub model_id: Option<String>,
    /// Vector dimensions (32..=4096) for `model_id`.
    pub dims: Option<u32>,
    /// Unix ms when created.
    pub created_at: i64,
}

/// A row of `library_folders`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryFolder {
    /// Row id.
    pub id: i64,
    /// Owning library id.
    pub library_id: i64,
    /// Canonical folder path.
    pub path: String,
    /// Unix ms when added.
    pub added_at: i64,
    /// Unix ms of the last scan, if any.
    pub scanned_at: Option<i64>,
}

/// One pending document queued for reading and embedding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingLibraryDoc {
    /// Document row id.
    pub doc_id: i64,
    /// Library id that owns this document's folder.
    pub library_id: i64,
    /// Folder row id.
    pub folder_id: i64,
    /// Canonical folder root path.
    pub folder_path: String,
    /// Path relative to `folder_path` (with `/` separators).
    pub rel_path: String,
    /// Document kind.
    pub kind: LibraryDocKind,
    /// File size in bytes when last scanned.
    pub size_bytes: u64,
    /// Modification time in Unix ms when last scanned.
    pub mtime_ms: i64,
    /// Number of failed attempts so far, those to read the file included.
    pub tries: u32,
}

/// Where a document lives on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocLocation {
    /// Owning library id.
    pub library_id: i64,
    /// Folder row id.
    pub folder_id: i64,
    /// Canonical folder path.
    pub folder_path: String,
    /// Path relative to `folder_path`.
    pub rel_path: String,
    /// Document kind.
    pub kind: LibraryDocKind,
}

/// Input passage for [`Store::replace_library_chunks`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewLibraryChunk {
    /// 0-based order within the document.
    pub ordinal: u32,
    /// 1-based page number (e.g. for PDFs), if known.
    pub page: Option<u32>,
    /// Cleaned passage text.
    pub text: String,
    /// Quantised 8-bit vector bytes followed by little-endian f32 scale.
    pub vector: Vec<u8>,
}

/// One stored passage with its document and folder context.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryChunkDetail {
    /// Chunk row id.
    pub id: i64,
    /// Library id.
    pub library_id: i64,
    /// Document row id.
    pub doc_id: i64,
    /// Folder row id.
    pub folder_id: i64,
    /// Canonical folder path.
    pub folder_path: String,
    /// Relative file path inside `folder_path`.
    pub rel_path: String,
    /// Document kind.
    pub kind: LibraryDocKind,
    /// 0-based passage index within the document.
    pub ordinal: u32,
    /// 1-based page number, if known.
    pub page: Option<u32>,
    /// Passage text.
    pub text: String,
}

/// One FTS5 match returned by [`Store::library_fts_hits`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryFtsHit {
    /// Matching chunk id.
    pub chunk_id: i64,
    /// BM25 score (more negative is stronger in SQLite FTS5).
    pub bm25: f64,
}

/// Document state counts for one library folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderCounts {
    /// Folder row id.
    pub folder_id: i64,
    /// Ready documents.
    pub ready: u64,
    /// Skipped documents.
    pub skipped: u64,
    /// Failed documents.
    pub failed: u64,
    /// Pending documents.
    pub pending: u64,
}

/// Summary counts for a library.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryCounts {
    /// Per-folder document counts.
    pub folders: Vec<FolderCounts>,
    /// Total indexed passages in this library.
    pub passages: u64,
}

/// Filter for [`Store::list_library_files`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryFileFilter {
    /// Optional folder id filter.
    pub folder_id: Option<i64>,
    /// Optional state filter.
    pub state: Option<LibraryDocState>,
}

/// One row returned by [`Store::list_library_files`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryFileRow {
    /// Document row id.
    pub doc_id: i64,
    /// Folder row id.
    pub folder_id: i64,
    /// Canonical folder path.
    pub folder_path: String,
    /// Path relative to `folder_path`.
    pub rel_path: String,
    /// Document kind.
    pub kind: LibraryDocKind,
    /// File size in bytes.
    pub size_bytes: u64,
    /// Indexing state.
    pub state: LibraryDocState,
    /// Optional skip/failure reason.
    pub reason: Option<LibrarySkipReason>,
    /// Last indexed timestamp in Unix ms, if ready.
    pub indexed_at: Option<i64>,
}

/// Runs `f` with `PRAGMA secure_delete = ON`, then restores the prior setting even on error.
fn with_secure_delete<T, F>(conn: &mut Connection, f: F) -> Result<T, StoreError>
where
    F: FnOnce(&mut Connection) -> Result<T, StoreError>,
{
    let prev: i64 = conn.pragma_query_value(None, "secure_delete", |r| r.get(0))?;
    conn.pragma_update(None, "secure_delete", "ON")?;
    let outcome = f(conn);
    let restore = match prev {
        0 => "OFF",
        2 => "FAST",
        _ => "ON",
    };
    let _ = conn.pragma_update(None, "secure_delete", restore);
    outcome
}

fn checkpoint_wal_truncate(conn: &Connection) -> Result<(), StoreError> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    Ok(())
}

fn ensure_library(conn: &Connection, id: i64) -> Result<(), StoreError> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM libraries WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(StoreError::not_found("library", id))
    }
}

fn library_from_row(r: &Row<'_>) -> rusqlite::Result<Library> {
    Ok(Library {
        id: r.get(0)?,
        name: r.get(1)?,
        model_id: r.get(2)?,
        dims: r.get(3)?,
        created_at: r.get(4)?,
    })
}

fn folder_from_row(r: &Row<'_>) -> rusqlite::Result<LibraryFolder> {
    Ok(LibraryFolder {
        id: r.get(0)?,
        library_id: r.get(1)?,
        path: r.get(2)?,
        added_at: r.get(3)?,
        scanned_at: r.get(4)?,
    })
}

fn create_library(conn: &Connection, name: &str) -> Result<i64, StoreError> {
    let trimmed = name.trim();
    let chars = trimmed.chars().count();
    if chars == 0 || chars > 80 {
        return Err(StoreError::InvalidInput(
            "Library name must be 1 to 80 characters.".into(),
        ));
    }
    conn.execute(
        "INSERT INTO libraries (name, created_at) VALUES (?1, ?2)",
        params![trimmed, now_ms()],
    )?;
    Ok(conn.last_insert_rowid())
}

fn list_libraries(conn: &Connection) -> Result<Vec<Library>, StoreError> {
    let mut stmt = conn
        .prepare_cached("SELECT id, name, model_id, dims, created_at FROM libraries ORDER BY id")?;
    let rows = stmt.query_map([], library_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn get_library(conn: &Connection, id: i64) -> Result<Option<Library>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT id, name, model_id, dims, created_at FROM libraries WHERE id = ?1",
            [id],
            library_from_row,
        )
        .optional()?)
}

fn delete_library(conn: &mut Connection, id: i64) -> Result<(), StoreError> {
    if id == DEFAULT_LIBRARY_ID {
        return Err(StoreError::InvalidInput(
            "The default library cannot be deleted.".into(),
        ));
    }
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        ensure_library(&tx, id)?;
        // Delete passages explicitly before cascading so FTS5 delete triggers run for every row.
        tx.execute(
            "DELETE FROM library_chunks WHERE doc_id IN ( \
                SELECT d.id FROM library_docs d \
                JOIN library_folders f ON f.id = d.folder_id \
                WHERE f.library_id = ?1 \
            )",
            [id],
        )?;
        tx.execute("DELETE FROM libraries WHERE id = ?1", [id])?;
        tx.execute(
            "INSERT INTO library_chunks_fts(library_chunks_fts) VALUES('optimize')",
            [],
        )?;
        tx.commit()?;
        checkpoint_wal_truncate(conn)?;
        Ok(())
    })
}

fn set_library_model(
    conn: &Connection,
    library_id: i64,
    model_id: Option<String>,
    dims: Option<u32>,
) -> Result<(), StoreError> {
    ensure_library(conn, library_id)?;
    if let Some(d) = dims
        && !(32..=4096).contains(&d)
    {
        return Err(StoreError::InvalidInput(
            "Library vector dims must be between 32 and 4096.".into(),
        ));
    }
    conn.execute(
        "UPDATE libraries SET model_id = ?1, dims = ?2 WHERE id = ?3",
        params![model_id, dims, library_id],
    )?;
    Ok(())
}

fn add_library_folder(
    conn: &Connection,
    library_id: i64,
    path: String,
) -> Result<LibraryFolder, StoreError> {
    if path.is_empty() {
        return Err(StoreError::InvalidInput("folder path is empty".into()));
    }
    ensure_library(conn, library_id)?;
    let existing: Option<LibraryFolder> = conn
        .query_row(
            "SELECT id, library_id, path, added_at, scanned_at FROM library_folders \
             WHERE library_id = ?1 AND path = ?2",
            params![library_id, path],
            folder_from_row,
        )
        .optional()?;
    if let Some(folder) = existing {
        return Ok(folder);
    }
    let now = now_ms();
    conn.execute(
        "INSERT INTO library_folders (library_id, path, added_at) VALUES (?1, ?2, ?3)",
        params![library_id, path, now],
    )?;
    let id = conn.last_insert_rowid();
    Ok(LibraryFolder {
        id,
        library_id,
        path,
        added_at: now,
        scanned_at: None,
    })
}

fn list_library_folders(
    conn: &Connection,
    library_id: i64,
) -> Result<Vec<LibraryFolder>, StoreError> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, library_id, path, added_at, scanned_at FROM library_folders \
         WHERE library_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([library_id], folder_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn all_library_folders(conn: &Connection) -> Result<Vec<LibraryFolder>, StoreError> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, library_id, path, added_at, scanned_at FROM library_folders ORDER BY id",
    )?;
    let rows = stmt.query_map([], folder_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn remove_library_folder(conn: &mut Connection, folder_id: i64) -> Result<bool, StoreError> {
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM library_folders WHERE id = ?1)",
            [folder_id],
            |r| r.get(0),
        )?;
        if !exists {
            return Ok(false);
        }
        let freed = tx.execute(
            "DELETE FROM library_chunks WHERE doc_id IN ( \
                SELECT id FROM library_docs WHERE folder_id = ?1 \
            )",
            [folder_id],
        )?;
        if freed > 0 {
            retry_full_docs(&tx, folder_id)?;
        }
        tx.execute("DELETE FROM library_folders WHERE id = ?1", [folder_id])?;
        tx.execute(
            "INSERT INTO library_chunks_fts(library_chunks_fts) VALUES('optimize')",
            [],
        )?;
        tx.commit()?;
        checkpoint_wal_truncate(conn)?;
        Ok(true)
    })
}

/// Queues again the documents that did not fit in the library that `folder_id` is in, after
/// passages were deleted from it.
fn retry_full_docs(conn: &Connection, folder_id: i64) -> Result<(), StoreError> {
    conn.execute(
        "UPDATE library_docs SET state = 'pending', reason = NULL, tries = 0 \
         WHERE state = 'skipped' AND reason = 'full' AND folder_id IN ( \
             SELECT id FROM library_folders WHERE library_id = \
                 (SELECT library_id FROM library_folders WHERE id = ?1))",
        [folder_id],
    )?;
    Ok(())
}

fn mark_folder_scanned(conn: &Connection, folder_id: i64, at_ms: i64) -> Result<(), StoreError> {
    let n = conn.execute(
        "UPDATE library_folders SET scanned_at = ?1 WHERE id = ?2",
        params![at_ms, folder_id],
    )?;
    if n == 0 {
        Err(StoreError::not_found("library folder", folder_id))
    } else {
        Ok(())
    }
}

fn upsert_doc(
    conn: &mut Connection,
    folder_id: i64,
    rel_path: String,
    kind: LibraryDocKind,
    size_bytes: u64,
    mtime_ms: i64,
    online_only: bool,
) -> Result<(i64, bool), StoreError> {
    let size_i64 = i64::try_from(size_bytes)
        .map_err(|_| StoreError::InvalidInput("file size out of range".into()))?;
    let tx = conn.transaction()?;
    type Existing = (
        i64,
        i64,
        i64,
        LibraryDocState,
        Option<LibrarySkipReason>,
        u32,
    );
    let existing: Option<Existing> = tx
        .query_row(
            "SELECT id, size_bytes, mtime_ms, state, reason, tries FROM library_docs \
             WHERE folder_id = ?1 AND rel_path = ?2",
            params![folder_id, rel_path],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()?;

    let result = match existing {
        None => {
            let (state, reason, needs_reading) = if online_only {
                (
                    LibraryDocState::Skipped,
                    Some(LibrarySkipReason::OnlineOnly),
                    false,
                )
            } else {
                (LibraryDocState::Pending, None, true)
            };
            tx.execute(
                "INSERT INTO library_docs (folder_id, rel_path, kind, size_bytes, mtime_ms, state, reason) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![folder_id, rel_path, kind, size_i64, mtime_ms, state, reason],
            )?;
            (tx.last_insert_rowid(), needs_reading)
        }
        Some((doc_id, old_size, old_mtime, old_state, old_reason, old_tries)) => {
            if online_only {
                if old_state != LibraryDocState::Skipped
                    || old_reason != Some(LibrarySkipReason::OnlineOnly)
                    || old_size != size_i64
                    || old_mtime != mtime_ms
                {
                    tx.execute(
                        "UPDATE library_docs SET kind = ?1, size_bytes = ?2, mtime_ms = ?3, \
                         state = 'skipped', reason = 'online_only' WHERE id = ?4",
                        params![kind, size_i64, mtime_ms, doc_id],
                    )?;
                }
                (doc_id, false)
            } else {
                // A document the engine failed on is tried again at each scan.
                let changed = old_size != size_i64
                    || old_mtime != mtime_ms
                    || old_state == LibraryDocState::Failed
                    || old_reason == Some(LibrarySkipReason::OnlineOnly);
                // So is one that could not be read, a few times: that may have passed (the file
                // was in use, the reader ran out of time), and its passages are gone until it is
                // read. A damaged file would keep the reader busy at every scan for good.
                let read_again = old_reason == Some(LibrarySkipReason::Unreadable)
                    && old_tries < MAX_UNREADABLE_READS;
                if changed || read_again {
                    let tries = if changed { 0 } else { old_tries };
                    tx.execute(
                        "UPDATE library_docs SET kind = ?1, size_bytes = ?2, mtime_ms = ?3, \
                         state = 'pending', reason = NULL, tries = ?5 WHERE id = ?4",
                        params![kind, size_i64, mtime_ms, doc_id, tries],
                    )?;
                    (doc_id, true)
                } else {
                    (doc_id, old_state == LibraryDocState::Pending)
                }
            }
        }
    };
    tx.commit()?;
    Ok(result)
}

fn mark_doc(
    conn: &mut Connection,
    doc_id: i64,
    state: LibraryDocState,
    reason: Option<LibrarySkipReason>,
) -> Result<(), StoreError> {
    // The file as it is now can't be read, so passages from an earlier version of it must not
    // be found or cited. A file that is only online has not changed.
    let outdated = match state {
        LibraryDocState::Failed => true,
        LibraryDocState::Skipped => reason != Some(LibrarySkipReason::OnlineOnly),
        LibraryDocState::Pending | LibraryDocState::Ready => false,
    };
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        let folder_id: Option<i64> = tx
            .query_row(
                "UPDATE library_docs SET state = ?1, reason = ?2, \
                 indexed_at = CASE WHEN ?3 THEN NULL ELSE indexed_at END, \
                 tries = tries + ?5 \
                 WHERE id = ?4 RETURNING folder_id",
                params![
                    state,
                    reason,
                    outdated,
                    doc_id,
                    u32::from(reason == Some(LibrarySkipReason::Unreadable))
                ],
                |r| r.get(0),
            )
            .optional()?;
        let Some(folder_id) = folder_id else {
            return Err(StoreError::not_found("library document", doc_id));
        };
        if outdated {
            let freed = tx.execute("DELETE FROM library_chunks WHERE doc_id = ?1", [doc_id])?;
            if freed > 0 {
                // This document too, if it was `Full`: its own old passages took up the room.
                retry_full_docs(&tx, folder_id)?;
            }
        }
        tx.commit()?;
        Ok(())
    })
}

fn retry_unreadable_docs(conn: &Connection) -> Result<usize, StoreError> {
    Ok(conn.execute(
        "UPDATE library_docs SET tries = 0 WHERE state = 'skipped' AND reason = 'unreadable'",
        [],
    )?)
}

fn bump_tries(conn: &Connection, doc_id: i64) -> Result<u32, StoreError> {
    let n = conn.execute(
        "UPDATE library_docs SET tries = tries + 1 WHERE id = ?1",
        [doc_id],
    )?;
    if n == 0 {
        return Err(StoreError::not_found("library document", doc_id));
    }
    let tries: i64 = conn.query_row(
        "SELECT tries FROM library_docs WHERE id = ?1",
        [doc_id],
        |r| r.get(0),
    )?;
    Ok(u32::try_from(tries).unwrap_or(u32::MAX))
}

fn pending_docs(conn: &Connection, limit: u32) -> Result<Vec<PendingLibraryDoc>, StoreError> {
    let limit = sql_limit(limit);
    let mut stmt = conn.prepare_cached(
        "SELECT d.id, f.library_id, d.folder_id, f.path, d.rel_path, d.kind, \
                d.size_bytes, d.mtime_ms, d.tries \
         FROM library_docs d \
         JOIN library_folders f ON f.id = d.folder_id \
         WHERE d.state = 'pending' \
         ORDER BY d.id ASC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        Ok(PendingLibraryDoc {
            doc_id: r.get(0)?,
            library_id: r.get(1)?,
            folder_id: r.get(2)?,
            folder_path: r.get(3)?,
            rel_path: r.get(4)?,
            kind: r.get(5)?,
            size_bytes: r.get(6)?,
            mtime_ms: r.get(7)?,
            tries: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn path_is_under(rel_path: &str, dir: &str) -> bool {
    if dir.is_empty() {
        return true;
    }
    let prefix = dir.trim_end_matches('/');
    rel_path
        .strip_prefix(prefix)
        .is_some_and(|rest| rest.starts_with('/'))
}

fn delete_missing_docs(
    conn: &mut Connection,
    folder_id: i64,
    under: &[String],
    unlisted: &[String],
    seen: &[String],
) -> Result<usize, StoreError> {
    if under.is_empty() {
        return Ok(0);
    }
    let seen_set: HashSet<&str> = seen.iter().map(String::as_str).collect();
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        let existing: Vec<(i64, String)> = {
            let mut stmt =
                tx.prepare("SELECT id, rel_path FROM library_docs WHERE folder_id = ?1")?;
            let rows = stmt.query_map([folder_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        let to_delete: Vec<i64> = existing
            .into_iter()
            .filter(|(_, rel)| {
                under.iter().any(|dir| path_is_under(rel, dir))
                    && !unlisted.iter().any(|dir| path_is_under(rel, dir))
                    && !seen_set.contains(rel.as_str())
            })
            .map(|(id, _)| id)
            .collect();
        let mut freed = 0;
        for doc_id in &to_delete {
            freed += tx.execute("DELETE FROM library_chunks WHERE doc_id = ?1", [doc_id])?;
            tx.execute("DELETE FROM library_docs WHERE id = ?1", [doc_id])?;
        }
        if freed > 0 {
            retry_full_docs(&tx, folder_id)?;
        }
        tx.commit()?;
        Ok(to_delete.len())
    })
}

fn doc_location(conn: &Connection, doc_id: i64) -> Result<Option<DocLocation>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT f.library_id, d.folder_id, f.path, d.rel_path, d.kind \
             FROM library_docs d \
             JOIN library_folders f ON f.id = d.folder_id \
             WHERE d.id = ?1",
            [doc_id],
            |r| {
                Ok(DocLocation {
                    library_id: r.get(0)?,
                    folder_id: r.get(1)?,
                    folder_path: r.get(2)?,
                    rel_path: r.get(3)?,
                    kind: r.get(4)?,
                })
            },
        )
        .optional()?)
}

fn replace_chunks(
    conn: &mut Connection,
    doc_id: i64,
    chunks: Vec<NewLibraryChunk>,
    size_bytes: u64,
    mtime_ms: i64,
) -> Result<(), StoreError> {
    let size_i64 = i64::try_from(size_bytes)
        .map_err(|_| StoreError::InvalidInput("file size out of range".into()))?;
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM library_docs WHERE id = ?1)",
            [doc_id],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(StoreError::not_found("library document", doc_id));
        }
        let freed = tx.execute("DELETE FROM library_chunks WHERE doc_id = ?1", [doc_id])?;
        let made_room = chunks.len() < freed;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO library_chunks (doc_id, ordinal, page, text, vector) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for chunk in chunks {
                stmt.execute(params![
                    doc_id,
                    chunk.ordinal,
                    chunk.page,
                    chunk.text,
                    chunk.vector
                ])?;
            }
        }
        tx.execute(
            "UPDATE library_docs SET state = 'ready', reason = NULL, size_bytes = ?1, \
             mtime_ms = ?2, indexed_at = ?3 WHERE id = ?4",
            params![size_i64, mtime_ms, now_ms(), doc_id],
        )?;
        if made_room {
            let folder_id = tx.query_row(
                "SELECT folder_id FROM library_docs WHERE id = ?1",
                [doc_id],
                |r| r.get(0),
            )?;
            retry_full_docs(&tx, folder_id)?;
        }
        tx.commit()?;
        Ok(())
    })
}

fn clear_library_passages(conn: &mut Connection, library_id: i64) -> Result<(), StoreError> {
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        ensure_library(&tx, library_id)?;
        tx.execute(
            "DELETE FROM library_chunks WHERE doc_id IN ( \
                SELECT d.id FROM library_docs d \
                JOIN library_folders f ON f.id = d.folder_id \
                WHERE f.library_id = ?1 \
            )",
            [library_id],
        )?;
        tx.execute(
            "UPDATE library_docs SET state = 'pending', reason = NULL, tries = 0, indexed_at = NULL \
             WHERE folder_id IN (SELECT id FROM library_folders WHERE library_id = ?1) \
               AND NOT (state = 'skipped' AND reason = 'online_only')",
            [library_id],
        )?;
        tx.execute(
            "UPDATE libraries SET model_id = NULL, dims = NULL WHERE id = ?1",
            [library_id],
        )?;
        tx.commit()?;
        Ok(())
    })
}

fn chunk_vectors(conn: &Connection, library_id: i64) -> Result<Vec<(i64, Vec<u8>)>, StoreError> {
    let mut stmt = conn.prepare_cached(
        "SELECT c.id, c.vector \
         FROM library_chunks c \
         JOIN library_docs d ON d.id = c.doc_id \
         JOIN library_folders f ON f.id = d.folder_id \
         WHERE f.library_id = ?1 \
         ORDER BY c.id",
    )?;
    let rows = stmt.query_map([library_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The most words of a question that are searched for.
const MAX_FTS_WORDS: usize = 32;

fn fts_query_for_terms(terms: &str) -> Option<String> {
    let tokens: Vec<String> = terms
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .take(MAX_FTS_WORDS)
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" OR "))
    }
}

fn fts_hits(
    conn: &Connection,
    library_id: i64,
    terms: &str,
    limit: u32,
) -> Result<Vec<LibraryFtsHit>, StoreError> {
    let Some(match_expr) = fts_query_for_terms(terms) else {
        return Ok(Vec::new());
    };
    let limit = sql_limit(limit);
    let mut stmt = conn.prepare_cached(
        "SELECT c.id, bm25(library_chunks_fts) AS score \
         FROM library_chunks_fts \
         JOIN library_chunks c ON c.id = library_chunks_fts.rowid \
         JOIN library_docs d ON d.id = c.doc_id \
         JOIN library_folders f ON f.id = d.folder_id \
         WHERE library_chunks_fts MATCH ?1 AND f.library_id = ?2 \
         ORDER BY score ASC, c.id ASC LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![match_expr, library_id, limit], |r| {
        Ok(LibraryFtsHit {
            chunk_id: r.get(0)?,
            bm25: r.get(1)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn chunk_detail_from_row(r: &Row<'_>) -> rusqlite::Result<LibraryChunkDetail> {
    Ok(LibraryChunkDetail {
        id: r.get(0)?,
        library_id: r.get(1)?,
        doc_id: r.get(2)?,
        folder_id: r.get(3)?,
        folder_path: r.get(4)?,
        rel_path: r.get(5)?,
        kind: r.get(6)?,
        ordinal: r.get(7)?,
        page: r.get(8)?,
        text: r.get(9)?,
    })
}

const CHUNK_DETAIL_SQL: &str = "SELECT c.id, f.library_id, c.doc_id, d.folder_id, f.path, \
    d.rel_path, d.kind, c.ordinal, c.page, c.text \
    FROM library_chunks c \
    JOIN library_docs d ON d.id = c.doc_id \
    JOIN library_folders f ON f.id = d.folder_id";

fn get_chunk(conn: &Connection, chunk_id: i64) -> Result<Option<LibraryChunkDetail>, StoreError> {
    let sql = format!("{CHUNK_DETAIL_SQL} WHERE c.id = ?1");
    Ok(conn
        .query_row(&sql, [chunk_id], chunk_detail_from_row)
        .optional()?)
}

fn chunk_neighbours(
    conn: &Connection,
    chunk_id: i64,
    before: u32,
    after: u32,
    max_chars: usize,
) -> Result<Vec<LibraryChunkDetail>, StoreError> {
    let Some(center) = get_chunk(conn, chunk_id)? else {
        return Ok(Vec::new());
    };
    let start_ord = center.ordinal.saturating_sub(before);
    let end_ord = center.ordinal.saturating_add(after);
    let sql = format!(
        "{CHUNK_DETAIL_SQL} WHERE c.doc_id = ?1 AND c.ordinal BETWEEN ?2 AND ?3 \
         ORDER BY c.ordinal ASC"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(
        params![center.doc_id, start_ord, end_ord],
        chunk_detail_from_row,
    )?;
    let all: Vec<LibraryChunkDetail> = rows.collect::<Result<_, _>>()?;

    let mut total_chars = 0usize;
    let mut kept = Vec::new();
    for item in all {
        let len = item.text.chars().count();
        if !kept.is_empty() && total_chars.saturating_add(len) > max_chars {
            break;
        }
        total_chars = total_chars.saturating_add(len);
        kept.push(item);
    }
    Ok(kept)
}

fn library_counts(conn: &Connection, library_id: i64) -> Result<LibraryCounts, StoreError> {
    let folders: Vec<FolderCounts> = {
        let mut stmt = conn.prepare_cached(
            "SELECT f.id, \
                COALESCE(SUM(CASE WHEN d.state = 'ready' THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN d.state = 'skipped' THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN d.state = 'failed' THEN 1 ELSE 0 END), 0), \
                COALESCE(SUM(CASE WHEN d.state = 'pending' THEN 1 ELSE 0 END), 0) \
             FROM library_folders f \
             LEFT JOIN library_docs d ON d.folder_id = f.id \
             WHERE f.library_id = ?1 \
             GROUP BY f.id ORDER BY f.id",
        )?;
        let rows = stmt.query_map([library_id], |r| {
            Ok(FolderCounts {
                folder_id: r.get(0)?,
                ready: r.get(1)?,
                skipped: r.get(2)?,
                failed: r.get(3)?,
                pending: r.get(4)?,
            })
        })?;
        rows.collect::<Result<_, _>>()?
    };
    let passages: u64 = conn.query_row(
        "SELECT count(*) FROM library_chunks c \
         JOIN library_docs d ON d.id = c.doc_id \
         JOIN library_folders f ON f.id = d.folder_id \
         WHERE f.library_id = ?1",
        [library_id],
        |r| r.get(0),
    )?;
    Ok(LibraryCounts { folders, passages })
}

fn list_library_files(
    conn: &Connection,
    library_id: i64,
    filter: LibraryFileFilter,
    offset: u32,
    limit: u32,
) -> Result<(Vec<LibraryFileRow>, u64), StoreError> {
    let capped = if limit == 0 {
        MAX_LIBRARY_FILES_PAGE
    } else {
        limit.min(MAX_LIBRARY_FILES_PAGE)
    };
    let total: u64 = conn.query_row(
        "SELECT count(*) FROM library_docs d \
         JOIN library_folders f ON f.id = d.folder_id \
         WHERE f.library_id = ?1 \
           AND (?2 IS NULL OR d.folder_id = ?2) \
           AND (?3 IS NULL OR d.state = ?3)",
        params![library_id, filter.folder_id, filter.state],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare_cached(
        "SELECT d.id, d.folder_id, f.path, d.rel_path, d.kind, d.size_bytes, \
                d.state, d.reason, d.indexed_at \
         FROM library_docs d \
         JOIN library_folders f ON f.id = d.folder_id \
         WHERE f.library_id = ?1 \
           AND (?2 IS NULL OR d.folder_id = ?2) \
           AND (?3 IS NULL OR d.state = ?3) \
         ORDER BY f.id ASC, d.rel_path ASC LIMIT ?4 OFFSET ?5",
    )?;
    let rows = stmt.query_map(
        params![
            library_id,
            filter.folder_id,
            filter.state,
            i64::from(capped),
            i64::from(offset)
        ],
        |r| {
            Ok(LibraryFileRow {
                doc_id: r.get(0)?,
                folder_id: r.get(1)?,
                folder_path: r.get(2)?,
                rel_path: r.get(3)?,
                kind: r.get(4)?,
                size_bytes: r.get(5)?,
                state: r.get(6)?,
                reason: r.get(7)?,
                indexed_at: r.get(8)?,
            })
        },
    )?;
    Ok((rows.collect::<Result<_, _>>()?, total))
}

fn delete_index(conn: &mut Connection) -> Result<(), StoreError> {
    with_secure_delete(conn, |conn| {
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM library_chunks", [])?;
        tx.execute(
            "INSERT INTO library_chunks_fts(library_chunks_fts) VALUES('delete-all')",
            [],
        )?;
        tx.execute(
            "UPDATE library_docs SET state = 'pending', reason = NULL, tries = 0, indexed_at = NULL \
             WHERE NOT (state = 'skipped' AND reason = 'online_only')",
            [],
        )?;
        tx.execute("UPDATE libraries SET model_id = NULL, dims = NULL", [])?;
        tx.commit()?;
        checkpoint_wal_truncate(conn)?;
        Ok(())
    })
}

fn optimize_text_index(conn: &mut Connection) -> Result<(), StoreError> {
    with_secure_delete(conn, |conn| {
        conn.execute(
            "INSERT INTO library_chunks_fts(library_chunks_fts) VALUES('optimize')",
            [],
        )?;
        checkpoint_wal_truncate(conn)?;
        Ok(())
    })
}

impl Store {
    /// Creates a new local library and returns its id.
    pub async fn create_library(&self, name: String) -> Result<i64, StoreError> {
        self.call(move |c| create_library(c, &name)).await
    }

    /// Lists all local libraries in id order.
    pub async fn list_libraries(&self) -> Result<Vec<Library>, StoreError> {
        self.call(|c| list_libraries(c)).await
    }

    /// Returns one library by id, or `None`.
    pub async fn get_library(&self, id: i64) -> Result<Option<Library>, StoreError> {
        self.call(move |c| get_library(c, id)).await
    }

    /// Deletes a library (refusing [`DEFAULT_LIBRARY_ID`]) with secure delete, FTS5 optimize,
    /// and WAL truncation.
    pub async fn delete_library(&self, id: i64) -> Result<(), StoreError> {
        self.call(move |c| delete_library(c, id)).await?;
        self.compact_after_delete().await;
        Ok(())
    }

    /// Records which embedding model and vector dimensions produced `library_id`'s vectors.
    pub async fn set_library_model(
        &self,
        library_id: i64,
        model_id: Option<String>,
        dims: Option<u32>,
    ) -> Result<(), StoreError> {
        self.call(move |c| set_library_model(c, library_id, model_id, dims))
            .await
    }

    /// Adds a canonical folder path to `library_id` (idempotent).
    pub async fn add_library_folder(
        &self,
        library_id: i64,
        path: String,
    ) -> Result<LibraryFolder, StoreError> {
        self.call(move |c| add_library_folder(c, library_id, path))
            .await
    }

    /// Lists folders belonging to `library_id`.
    pub async fn list_library_folders(
        &self,
        library_id: i64,
    ) -> Result<Vec<LibraryFolder>, StoreError> {
        self.call(move |c| list_library_folders(c, library_id))
            .await
    }

    /// Lists every folder across all libraries (the background scanner's roots).
    pub async fn all_library_folders(&self) -> Result<Vec<LibraryFolder>, StoreError> {
        self.call(|c| all_library_folders(c)).await
    }

    /// Removes one folder and all its indexed passages using secure delete, FTS5 optimize,
    /// and WAL truncation.
    pub async fn remove_library_folder(&self, folder_id: i64) -> Result<bool, StoreError> {
        let removed = self
            .call(move |c| remove_library_folder(c, folder_id))
            .await?;
        if removed {
            self.compact_after_delete().await;
        }
        Ok(removed)
    }

    /// Records the last scan time (Unix ms) on a library folder.
    pub async fn mark_folder_scanned(&self, folder_id: i64, at_ms: i64) -> Result<(), StoreError> {
        self.call(move |c| mark_folder_scanned(c, folder_id, at_ms))
            .await
    }

    /// Inserts or updates a scanned file in `library_docs`, returning `(doc_id, needs_reading)`.
    pub async fn upsert_library_doc(
        &self,
        folder_id: i64,
        rel_path: String,
        kind: LibraryDocKind,
        size_bytes: u64,
        mtime_ms: i64,
        online_only: bool,
    ) -> Result<(i64, bool), StoreError> {
        self.call(move |c| {
            upsert_doc(
                c,
                folder_id,
                rel_path,
                kind,
                size_bytes,
                mtime_ms,
                online_only,
            )
        })
        .await
    }

    /// Updates a document's state and optional reason. A document that failed or is skipped
    /// (unless it is only online) loses its passages, which came from an earlier version of
    /// the file. When that makes room, the library's `Full` documents become pending again.
    pub async fn mark_library_doc(
        &self,
        doc_id: i64,
        state: LibraryDocState,
        reason: Option<LibrarySkipReason>,
    ) -> Result<(), StoreError> {
        self.call(move |c| mark_doc(c, doc_id, state, reason)).await
    }

    /// Increments a document's retry count and returns the new value.
    pub async fn bump_library_doc_tries(&self, doc_id: i64) -> Result<u32, StoreError> {
        self.call(move |c| bump_tries(c, doc_id)).await
    }

    /// Has the next scan read every document again that could not be read, however often it was
    /// tried before. Returns how many there are.
    pub async fn retry_unreadable_library_docs(&self) -> Result<usize, StoreError> {
        self.call(move |c| retry_unreadable_docs(c)).await
    }

    /// Returns up to `limit` pending documents across all libraries, oldest first.
    pub async fn pending_library_docs(
        &self,
        limit: u32,
    ) -> Result<Vec<PendingLibraryDoc>, StoreError> {
        self.call(move |c| pending_docs(c, limit)).await
    }

    /// Deletes documents under `under` directories inside `folder_id` that were not in `seen`.
    pub async fn delete_missing_library_docs(
        &self,
        folder_id: i64,
        under: Vec<String>,
        seen: Vec<String>,
    ) -> Result<usize, StoreError> {
        self.delete_missing_library_docs_except(folder_id, under, Vec::new(), seen)
            .await
    }

    /// [`Store::delete_missing_library_docs`], keeping every document below an `unlisted`
    /// directory: one that is there but could not be read, so its files are not known.
    pub async fn delete_missing_library_docs_except(
        &self,
        folder_id: i64,
        under: Vec<String>,
        unlisted: Vec<String>,
        seen: Vec<String>,
    ) -> Result<usize, StoreError> {
        self.call(move |c| delete_missing_docs(c, folder_id, &under, &unlisted, &seen))
            .await
    }

    /// Returns the disk location of `doc_id`, or `None` if removed.
    pub async fn library_doc_location(
        &self,
        doc_id: i64,
    ) -> Result<Option<DocLocation>, StoreError> {
        self.call(move |c| doc_location(c, doc_id)).await
    }

    /// Atomically replaces a document's indexed passages and marks it ready.
    pub async fn replace_library_chunks(
        &self,
        doc_id: i64,
        chunks: Vec<NewLibraryChunk>,
        size_bytes: u64,
        mtime_ms: i64,
    ) -> Result<(), StoreError> {
        self.call(move |c| replace_chunks(c, doc_id, chunks, size_bytes, mtime_ms))
            .await
    }

    /// Removes all passages for one library (e.g. after switching embedding model) and queues
    /// its local files for re-reading.
    pub async fn clear_library_passages(&self, library_id: i64) -> Result<(), StoreError> {
        self.call(move |c| clear_library_passages(c, library_id))
            .await
    }

    /// Loads `(chunk_id, vector_bytes)` for every passage in `library_id`.
    pub async fn library_chunk_vectors(
        &self,
        library_id: i64,
    ) -> Result<Vec<(i64, Vec<u8>)>, StoreError> {
        self.call(move |c| chunk_vectors(c, library_id)).await
    }

    /// Runs full-text search across passages in `library_id`.
    pub async fn library_fts_hits(
        &self,
        library_id: i64,
        terms: String,
        limit: u32,
    ) -> Result<Vec<LibraryFtsHit>, StoreError> {
        self.call(move |c| fts_hits(c, library_id, &terms, limit))
            .await
    }

    /// Fetches one passage with its file and folder context.
    pub async fn get_library_chunk(
        &self,
        chunk_id: i64,
    ) -> Result<Option<LibraryChunkDetail>, StoreError> {
        self.call(move |c| get_chunk(c, chunk_id)).await
    }

    /// Fetches `chunk_id` and its neighbouring passages in the same document, capped at
    /// `max_chars`.
    pub async fn library_chunk_neighbours(
        &self,
        chunk_id: i64,
        before: u32,
        after: u32,
        max_chars: usize,
    ) -> Result<Vec<LibraryChunkDetail>, StoreError> {
        self.call(move |c| chunk_neighbours(c, chunk_id, before, after, max_chars))
            .await
    }

    /// Returns per-folder document counts and total passage count for `library_id`.
    pub async fn library_counts(&self, library_id: i64) -> Result<LibraryCounts, StoreError> {
        self.call(move |c| library_counts(c, library_id)).await
    }

    /// How many passages `doc_id` has now, from the last time it was read.
    pub async fn library_doc_passages(&self, doc_id: i64) -> Result<u64, StoreError> {
        self.call(move |c| {
            Ok(c.query_row(
                "SELECT count(*) FROM library_chunks WHERE doc_id = ?1",
                [doc_id],
                |r| r.get(0),
            )?)
        })
        .await
    }

    /// Lists indexed/scanned files in `library_id` (capped at [`MAX_LIBRARY_FILES_PAGE`]).
    pub async fn list_library_files(
        &self,
        library_id: i64,
        filter: LibraryFileFilter,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<LibraryFileRow>, u64), StoreError> {
        self.call(move |c| list_library_files(c, library_id, filter, offset, limit))
            .await
    }

    /// Deletes every indexed passage across all libraries (keeping folders, resetting files
    /// to pending, clearing `model_id`), wipes the FTS5 index with `delete-all`, checkpoints
    /// the WAL, and compacts freed pages.
    pub async fn delete_library_index(&self) -> Result<(), StoreError> {
        self.call(delete_index).await?;
        self.compact_after_delete().await;
        Ok(())
    }

    /// Optimizes the library FTS5 index and truncates the WAL after deletions or rescans.
    pub async fn optimize_library_text_index(&self) -> Result<(), StoreError> {
        self.call(optimize_text_index).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn library_store_writes_no_log_lines() {
        let src = include_str!("library.rs");
        let code = src.split("#[cfg(test)]").next().expect("test split");
        for forbidden in ["tracing::", "log::", "println!", "eprintln!", "dbg!"] {
            assert!(
                !code.contains(forbidden),
                "library.rs must not contain {forbidden}"
            );
        }
    }

    #[tokio::test]
    async fn default_library_cannot_be_deleted() {
        let store = Store::open_in_memory().expect("open");
        let libs = store.list_libraries().await.expect("list");
        assert_eq!(libs.len(), 1);
        assert_eq!(libs[0].id, DEFAULT_LIBRARY_ID);
        assert_eq!(libs[0].name, "Your library");
        assert!(matches!(
            store.delete_library(DEFAULT_LIBRARY_ID).await,
            Err(StoreError::InvalidInput(_))
        ));
    }

    #[tokio::test]
    async fn upsert_replace_search_and_secure_delete_index() {
        let dir = TempDir::new().expect("dir");
        let db_path = dir.path().join("app.db");
        let store = Store::open(&db_path).await.expect("open");

        let folder = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/tmp/docs".into())
            .await
            .expect("folder");
        let (doc_id, needs) = store
            .upsert_library_doc(
                folder.id,
                "notes/secret.md".into(),
                LibraryDocKind::Md,
                128,
                1000,
                false,
            )
            .await
            .expect("upsert");
        assert!(needs);
        // Same size + mtime while pending still needs reading.
        let (_, needs_again) = store
            .upsert_library_doc(
                folder.id,
                "notes/secret.md".into(),
                LibraryDocKind::Md,
                128,
                1000,
                false,
            )
            .await
            .expect("upsert2");
        assert!(needs_again);

        let marker = "CANARY_LIBRARY_SECRET_987654321";
        store
            .replace_library_chunks(
                doc_id,
                vec![
                    NewLibraryChunk {
                        ordinal: 0,
                        page: Some(1),
                        text: format!("Opening paragraph with {marker} inside."),
                        vector: vec![1, 2, 3, 4, 0, 0, 128, 63],
                    },
                    NewLibraryChunk {
                        ordinal: 1,
                        page: Some(2),
                        text: "Second passage on page two.".into(),
                        vector: vec![5, 6, 7, 8, 0, 0, 128, 63],
                    },
                ],
                128,
                1000,
            )
            .await
            .expect("replace");

        let hits = store
            .library_fts_hits(DEFAULT_LIBRARY_ID, marker.into(), 10)
            .await
            .expect("fts");
        assert_eq!(hits.len(), 1);
        let detail = store
            .get_library_chunk(hits[0].chunk_id)
            .await
            .expect("chunk")
            .expect("exists");
        assert_eq!(detail.page, Some(1));
        let neighbours = store
            .library_chunk_neighbours(detail.id, 0, 1, 10_000)
            .await
            .expect("neighbours");
        assert_eq!(neighbours.len(), 2);

        // Delete the index and verify canary bytes are gone from app.db and WAL.
        store.delete_library_index().await.expect("delete index");
        assert!(
            store
                .library_fts_hits(DEFAULT_LIBRARY_ID, marker.into(), 10)
                .await
                .unwrap()
                .is_empty()
        );
        drop(store);

        let raw = std::fs::read(&db_path).expect("read db");
        assert!(
            !raw.windows(marker.len()).any(|w| w == marker.as_bytes()),
            "deleted passage marker leaked in app.db bytes"
        );
        let wal = db_path.with_file_name("app.db-wal");
        if wal.exists() {
            let wal_bytes = std::fs::read(&wal).expect("read wal");
            assert!(
                !wal_bytes
                    .windows(marker.len())
                    .any(|w| w == marker.as_bytes()),
                "deleted passage marker leaked in app.db-wal bytes"
            );
        }
    }

    #[tokio::test]
    async fn online_only_files_are_skipped_until_local() {
        let store = Store::open_in_memory().expect("open");
        let folder = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/tmp/cloud".into())
            .await
            .expect("folder");
        let (doc_id, needs) = store
            .upsert_library_doc(
                folder.id,
                "report.pdf".into(),
                LibraryDocKind::Pdf,
                2048,
                500,
                true,
            )
            .await
            .expect("online only");
        assert!(!needs);
        let (rows, total) = store
            .list_library_files(DEFAULT_LIBRARY_ID, LibraryFileFilter::default(), 0, 50)
            .await
            .expect("list");
        assert_eq!(total, 1);
        assert_eq!(rows[0].state, LibraryDocState::Skipped);
        assert_eq!(rows[0].reason, Some(LibrarySkipReason::OnlineOnly));

        let (doc_id2, needs2) = store
            .upsert_library_doc(
                folder.id,
                "report.pdf".into(),
                LibraryDocKind::Pdf,
                2048,
                500,
                false,
            )
            .await
            .expect("now local");
        assert_eq!(doc_id, doc_id2);
        assert!(needs2);
    }

    #[tokio::test]
    async fn delete_missing_only_touches_listed_subtrees() {
        let store = Store::open_in_memory().expect("open");
        let folder = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/tmp/docs".into())
            .await
            .expect("folder");
        store
            .upsert_library_doc(
                folder.id,
                "a/keep.md".into(),
                LibraryDocKind::Md,
                1,
                1,
                false,
            )
            .await
            .unwrap();
        store
            .upsert_library_doc(
                folder.id,
                "a/gone.md".into(),
                LibraryDocKind::Md,
                1,
                1,
                false,
            )
            .await
            .unwrap();
        store
            .upsert_library_doc(
                folder.id,
                "b/unlisted.md".into(),
                LibraryDocKind::Md,
                1,
                1,
                false,
            )
            .await
            .unwrap();

        let deleted = store
            .delete_missing_library_docs(folder.id, vec!["a".into()], vec!["a/keep.md".into()])
            .await
            .expect("delete missing");
        assert_eq!(deleted, 1);
        let (rows, total) = store
            .list_library_files(DEFAULT_LIBRARY_ID, LibraryFileFilter::default(), 0, 50)
            .await
            .unwrap();
        assert_eq!(total, 2);
        let paths: Vec<&str> = rows.iter().map(|r| r.rel_path.as_str()).collect();
        assert_eq!(paths, vec!["a/keep.md", "b/unlisted.md"]);
    }

    async fn folder(store: &Store, path: &str) -> i64 {
        store
            .add_library_folder(DEFAULT_LIBRARY_ID, path.into())
            .await
            .expect("folder")
            .id
    }

    /// Scans `rel` in `folder`, always with the same size and date.
    async fn scan(store: &Store, folder: i64, rel: &str) -> (i64, bool) {
        store
            .upsert_library_doc(folder, rel.into(), LibraryDocKind::Txt, 1, 1, false)
            .await
            .expect("upsert")
    }

    /// Scans and indexes `rel` with the one passage `text`.
    async fn index(store: &Store, folder: i64, rel: &str, text: &str) -> i64 {
        let (doc, _) = scan(store, folder, rel).await;
        let chunk = NewLibraryChunk {
            ordinal: 0,
            page: None,
            text: text.into(),
            vector: vec![1, 0, 0, 128, 63],
        };
        store
            .replace_library_chunks(doc, vec![chunk], 1, 1)
            .await
            .expect("index");
        doc
    }

    async fn state_of(
        store: &Store,
        doc: i64,
    ) -> (LibraryDocState, Option<LibrarySkipReason>, Option<i64>) {
        let (rows, _) = store
            .list_library_files(DEFAULT_LIBRARY_ID, LibraryFileFilter::default(), 0, 200)
            .await
            .expect("list");
        let row = rows.iter().find(|r| r.doc_id == doc).expect("the document");
        (row.state, row.reason, row.indexed_at)
    }

    #[tokio::test]
    async fn a_long_question_is_searched_for_up_to_32_of_its_words() {
        let store = Store::open_in_memory().expect("open");
        let f = folder(&store, "/tmp/docs").await;
        index(&store, f, "a.txt", "the rental contract").await;
        let question = |filler: usize| {
            let words: Vec<String> = (0..filler).map(|i| format!("w{i}")).collect();
            format!("{} contract", words.join(" "))
        };
        for (filler, hits) in [(31, 1), (32, 0)] {
            let found = store
                .library_fts_hits(DEFAULT_LIBRARY_ID, question(filler), 10)
                .await
                .expect("search");
            assert_eq!(found.len(), hits, "{filler} words before it");
        }
    }

    #[tokio::test]
    async fn a_failed_document_is_tried_again_at_the_next_scan() {
        let store = Store::open_in_memory().expect("open");
        let f = folder(&store, "/tmp/docs").await;
        let (doc, _) = scan(&store, f, "a.txt").await;
        store.bump_library_doc_tries(doc).await.expect("try");
        store
            .mark_library_doc(doc, LibraryDocState::Failed, None)
            .await
            .expect("mark");
        assert_eq!(scan(&store, f, "a.txt").await, (doc, true));
        let pending = store.pending_library_docs(10).await.expect("pending");
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].tries, 0);

        // One that could not be read just then is too.
        store
            .mark_library_doc(
                doc,
                LibraryDocState::Skipped,
                Some(LibrarySkipReason::Unreadable),
            )
            .await
            .expect("mark");
        assert_eq!(scan(&store, f, "a.txt").await, (doc, true));
        assert_eq!(
            state_of(&store, doc).await,
            (LibraryDocState::Pending, None, None)
        );

        // One that the file itself makes unreadable is not.
        store
            .mark_library_doc(
                doc,
                LibraryDocState::Skipped,
                Some(LibrarySkipReason::Locked),
            )
            .await
            .expect("mark");
        assert_eq!(scan(&store, f, "a.txt").await, (doc, false));
    }

    #[tokio::test]
    async fn an_unreadable_document_is_read_a_few_times_only() {
        let store = Store::open_in_memory().expect("open");
        let f = folder(&store, "/tmp/docs").await;
        // How often it is read, when each scan is followed by a reading that fails.
        let reads = async || {
            let mut reads = 0;
            for _ in 0..10 {
                let (doc, needs_reading) = scan(&store, f, "damaged.pdf").await;
                if needs_reading {
                    reads += 1;
                    store
                        .mark_library_doc(
                            doc,
                            LibraryDocState::Skipped,
                            Some(LibrarySkipReason::Unreadable),
                        )
                        .await
                        .expect("mark");
                }
            }
            reads
        };
        assert_eq!(reads().await, MAX_UNREADABLE_READS);
        assert_eq!(reads().await, 0);

        // Asked for by the person, it is tried again.
        assert_eq!(store.retry_unreadable_library_docs().await.unwrap(), 1);
        assert_eq!(reads().await, MAX_UNREADABLE_READS);

        // So it is once it has changed.
        let (_, needs_reading) = store
            .upsert_library_doc(f, "damaged.pdf".into(), LibraryDocKind::Txt, 9, 9, false)
            .await
            .expect("upsert");
        assert!(needs_reading);
        let pending = store.pending_library_docs(10).await.expect("pending");
        assert_eq!(pending[0].tries, 0);
    }

    #[tokio::test]
    async fn documents_that_did_not_fit_are_tried_again_once_there_is_room() {
        let store = Store::open_in_memory().expect("open");
        let big = folder(&store, "/tmp/big").await;
        let other = folder(&store, "/tmp/other").await;
        index(&store, big, "big.txt", "big").await;
        index(&store, other, "old.txt", "old").await;
        let (doc, _) = scan(&store, other, "new.txt").await;
        let mark_full = async |doc| {
            store
                .mark_library_doc(doc, LibraryDocState::Skipped, Some(LibrarySkipReason::Full))
                .await
                .expect("mark");
        };
        let full = (
            LibraryDocState::Skipped,
            Some(LibrarySkipReason::Full),
            None,
        );
        let pending = (LibraryDocState::Pending, None, None);

        mark_full(doc).await;
        // Nothing left the library, so a scan does not read it again.
        assert_eq!(scan(&store, other, "new.txt").await, (doc, false));
        assert_eq!(state_of(&store, doc).await, full);

        store.remove_library_folder(big).await.expect("remove");
        assert_eq!(state_of(&store, doc).await, pending);

        mark_full(doc).await;
        store
            .delete_missing_library_docs(other, vec![String::new()], vec!["new.txt".into()])
            .await
            .expect("delete missing");
        assert_eq!(state_of(&store, doc).await, pending);

        // A changed file that does not fit beside its own old passages: they go, and it is
        // tried once more without them.
        index(&store, other, "new.txt", "first version").await;
        mark_full(doc).await;
        assert_eq!(state_of(&store, doc).await, pending);
        mark_full(doc).await;
        assert_eq!(state_of(&store, doc).await, full);

        // Another file read again with fewer passages than before makes room too, but one with
        // as many does not.
        let (old, _) = scan(&store, other, "old.txt").await;
        let passages = |n: u32| {
            (0..n)
                .map(|ordinal| NewLibraryChunk {
                    ordinal,
                    page: None,
                    text: "old".into(),
                    vector: vec![1, 0, 0, 128, 63],
                })
                .collect::<Vec<_>>()
        };
        for (n, then) in [(2, full), (2, full), (1, pending)] {
            store
                .replace_library_chunks(old, passages(n), 1, 1)
                .await
                .expect("replace");
            assert_eq!(store.library_doc_passages(old).await.unwrap(), u64::from(n));
            assert_eq!(state_of(&store, doc).await, then);
        }
    }

    #[tokio::test]
    async fn a_document_that_can_no_longer_be_read_is_not_found_any_more() {
        let store = Store::open_in_memory().expect("open");
        let f = folder(&store, "/tmp/docs").await;
        let hits = async || {
            store
                .library_fts_hits(DEFAULT_LIBRARY_ID, "quartz".into(), 10)
                .await
                .expect("search")
                .len()
        };
        for (state, reason, found) in [
            (
                LibraryDocState::Skipped,
                Some(LibrarySkipReason::OnlineOnly),
                1,
            ),
            (LibraryDocState::Skipped, Some(LibrarySkipReason::Locked), 0),
            (LibraryDocState::Failed, None, 0),
        ] {
            let doc = index(&store, f, "a.txt", "old quartz text").await;
            assert_eq!(hits().await, 1);
            store
                .mark_library_doc(doc, state, reason)
                .await
                .expect("mark");
            assert_eq!(hits().await, found, "{state:?} {reason:?}");
            let (now, why, indexed_at) = state_of(&store, doc).await;
            assert_eq!((now, why), (state, reason));
            assert_eq!(indexed_at.is_some(), found == 1);
        }
        assert!(matches!(
            store
                .mark_library_doc(999, LibraryDocState::Failed, None)
                .await,
            Err(StoreError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn documents_below_a_folder_that_could_not_be_read_are_kept() {
        let store = Store::open_in_memory().expect("open");
        let f = folder(&store, "/tmp/docs").await;
        for rel in ["work/a.txt", "work/deep/b.txt", "gone/c.txt", "d.txt"] {
            scan(&store, f, rel).await;
        }
        let deleted = store
            .delete_missing_library_docs_except(
                f,
                vec![String::new()],
                vec!["work".into()],
                vec!["d.txt".into()],
            )
            .await
            .expect("delete missing");
        assert_eq!(deleted, 1);
        let (rows, _) = store
            .list_library_files(DEFAULT_LIBRARY_ID, LibraryFileFilter::default(), 0, 50)
            .await
            .expect("list");
        let paths: Vec<&str> = rows.iter().map(|r| r.rel_path.as_str()).collect();
        assert_eq!(paths, ["d.txt", "work/a.txt", "work/deep/b.txt"]);
    }
}
