//! Rebuild and sanitize a backup's database file into a fresh database built from this app's
//! own schema migrations (0.6.5 C2.5f).
//!
//! A backup's `app.db` is untrusted input: we never open it as the live database and never
//! execute its schema text, views, triggers, virtual tables, or shadow tables. Both the
//! read-only inspection connection and the destination connection while the backup is attached
//! run with `PRAGMA trusted_schema = OFF` and `SQLITE_DBCONFIG_DEFENSIVE = true`. Table kinds
//! are determined via `PRAGMA table_list` (never by parsing `sqlite_master.sql`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};

use crate::schema::MIGRATIONS;

/// Places on this computer used to sanitize file paths inside a restored database.
#[derive(Debug, Clone)]
pub struct RestorePlaces {
    /// `<data>/attachments` on this computer.
    pub attachments_dir: PathBuf,
    /// Studio gallery folders on this computer: current gallery first, followed by earlier ones.
    pub gallery_dirs: Vec<PathBuf>,
    /// The backup's original gallery root when the backup included Studio's gallery.
    pub backup_gallery_root: Option<String>,
    /// Current wall-clock time in Unix milliseconds (used to clamp future `created_at`).
    pub now_ms: i64,
}

/// Summary returned by [`rebuild_from_backup`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebuildReport {
    /// Schema `user_version` of the backup before upgrading to the latest version.
    pub schema_from: u32,
    /// Number of attachment or Studio output rows whose path was repointed to a missing marker.
    pub paths_cleared: u32,
}

/// Errors returned by [`rebuild_from_backup`].
#[derive(Debug, thiserror::Error)]
pub enum RebuildError {
    /// Backup failed structural, schema, integrity, or identifier checks (`backup_broken`).
    #[error("backup database is invalid: {0}")]
    Broken(String),
    /// Unexpected SQLite error.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Filesystem I/O error.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

const ALLOWED_ATTACHMENT_EXTS: &[&str] = &["png", "jpg", "gif", "webp", "pdf", "txt"];
const SQLITE_HEADER_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Harden a SQLite connection against untrusted schema tricks.
fn harden_untrusted(conn: &Connection) -> Result<(), RebuildError> {
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    conn.pragma_update(None, "trusted_schema", "OFF")?;
    Ok(())
}

fn open_backup_readonly(path: &Path) -> Result<Connection, RebuildError> {
    use std::io::Read;
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() < 100 {
        return Err(RebuildError::Broken(
            "backup database file is truncated".into(),
        ));
    }
    let mut magic = [0u8; 16];
    std::fs::File::open(path)?.read_exact(&mut magic)?;
    if &magic != SQLITE_HEADER_MAGIC {
        return Err(RebuildError::Broken(
            "backup file is not a SQLite database".into(),
        ));
    }
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_secs(5))?;
    harden_untrusted(&conn)?;
    Ok(conn)
}

fn check_quick(conn: &Connection) -> Result<(), RebuildError> {
    let mut stmt = conn.prepare("PRAGMA quick_check")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(map_sqlite_corrupt)?
        .collect::<Result<_, _>>()
        .map_err(map_sqlite_corrupt)?;
    if rows.len() != 1 || rows[0] != "ok" {
        return Err(RebuildError::Broken(format!(
            "quick_check failed: {}",
            rows.join("; ")
        )));
    }
    Ok(())
}

fn map_sqlite_corrupt(err: rusqlite::Error) -> RebuildError {
    if crate::error::StoreError::sqlite_err_is_damaged(&err) {
        RebuildError::Broken(err.to_string())
    } else {
        RebuildError::Sqlite(err)
    }
}

/// Reads `PRAGMA table_list` returning `name -> type` (`"table"`, `"view"`, `"virtual"`, `"shadow"`),
/// excluding SQLite internal `sqlite_*` tables.
fn read_table_kinds(conn: &Connection) -> Result<BTreeMap<String, String>, RebuildError> {
    let mut stmt = conn.prepare("PRAGMA table_list")?;
    let mut out = BTreeMap::new();
    let rows = stmt.query_map([], |r| {
        let schema: String = r.get(0)?;
        let name: String = r.get(1)?;
        let kind: String = r.get(2)?;
        Ok((schema, name, kind))
    })?;
    for row in rows {
        let (schema, name, kind) = row.map_err(map_sqlite_corrupt)?;
        if schema != "main" || name.starts_with("sqlite_") {
            continue;
        }
        out.insert(name, kind);
    }
    Ok(out)
}

/// Reads `(type, name, tbl_name)` from `sqlite_master`, excluding `sqlite_*` objects.
fn read_master_objects(
    conn: &Connection,
) -> Result<BTreeSet<(String, String, String)>, RebuildError> {
    let mut stmt = conn.prepare(
        "SELECT type, name, tbl_name FROM sqlite_master
         WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
           AND tbl_name NOT LIKE 'sqlite\\_%' ESCAPE '\\'",
    )?;
    let mut out = BTreeSet::new();
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        out.insert(row.map_err(map_sqlite_corrupt)?);
    }
    Ok(out)
}

/// Reads column names via `PRAGMA table_xinfo`; fails with `Broken` if any column is hidden or generated.
fn read_table_columns(conn: &Connection, table: &str) -> Result<Vec<String>, RebuildError> {
    let sql = format!("PRAGMA table_xinfo(\"{}\")", table.replace('"', "\"\""));
    let mut stmt = conn.prepare(&sql)?;
    let mut cols = Vec::new();
    let rows = stmt.query_map([], |r| {
        let name: String = r.get(1)?;
        let hidden: i64 = r.get(6)?;
        Ok((name, hidden))
    })?;
    for row in rows {
        let (name, hidden) = row.map_err(map_sqlite_corrupt)?;
        if hidden != 0 {
            return Err(RebuildError::Broken(format!(
                "table {table} has hidden or generated column {name}"
            )));
        }
        cols.push(name);
    }
    Ok(cols)
}

fn verify_schema_matches(
    bak: &Connection,
    reference: &Connection,
) -> Result<Vec<(String, Vec<String>)>, RebuildError> {
    let ref_kinds = read_table_kinds(reference)?;
    let bak_kinds = read_table_kinds(bak)?;
    if bak_kinds != ref_kinds {
        return Err(RebuildError::Broken(
            "backup tables or table kinds do not match app schema".into(),
        ));
    }

    let ref_objs = read_master_objects(reference)?;
    let bak_objs = read_master_objects(bak)?;
    if bak_objs != ref_objs {
        return Err(RebuildError::Broken(
            "backup schema objects (tables, indexes, triggers, views) do not match app schema"
                .into(),
        ));
    }

    let mut regular_tables = Vec::new();
    for (table, kind) in &ref_kinds {
        if kind != "table" {
            continue;
        }
        let ref_cols = read_table_columns(reference, table)?;
        let bak_cols = read_table_columns(bak, table)?;
        if bak_cols != ref_cols {
            return Err(RebuildError::Broken(format!(
                "table {table} columns do not match app schema"
            )));
        }
        regular_tables.push((table.clone(), ref_cols));
    }
    Ok(regular_tables)
}

/// Tables whose INSERT triggers write into an FTS5 virtual table (cannot fire under
/// `trusted_schema = OFF`). We stream their rows from the hardened read-only backup handle
/// into memory and insert them into `dest` ONLY after `bak` is detached.
fn has_fts_insert_trigger(table: &str) -> bool {
    matches!(table, "messages" | "library_chunks")
}

/// Returns true iff `s` is a 36-character lowercase hyphenated UUID (`8-4-4-4-12`).
pub(crate) fn is_lowercase_uuid(s: &str) -> bool {
    if s.len() != 36 {
        return false;
    }
    let bytes = s.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(i, 8 | 13 | 18 | 23) {
            if b != b'-' {
                return false;
            }
        } else if !matches!(b, b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
    }
    true
}

fn is_64_lower_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn last_segment_any_sep(raw: &str) -> Option<&str> {
    raw.rsplit(['/', '\\']).next().filter(|s| !s.is_empty())
}

fn sanitize_attachment_path(raw: &str, sha256: &str, row_id: i64, dir: &Path) -> (String, bool) {
    if is_64_lower_hex(sha256)
        && let Some(last) = last_segment_any_sep(raw)
        && let Some((stem, ext)) = last.split_once('.')
        && stem == sha256
        && ALLOWED_ATTACHMENT_EXTS.contains(&ext)
    {
        return (dir.join(last).to_string_lossy().into_owned(), false);
    }
    (
        dir.join(format!("missing-{row_id}"))
            .to_string_lossy()
            .into_owned(),
        true,
    )
}

/// Splits a path string on both `/` and `\`, returning `None` if any segment is `.` or `..`
/// or if the path is empty.
fn split_clean_parts(raw: &str) -> Option<(String, Vec<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return None;
    }
    let norm = trimmed.replace('\\', "/");
    let (prefix, rest) = if let Some(after) = norm.strip_prefix("//") {
        // UNC-like prefix `//server/share`
        ("//".to_string(), after)
    } else if norm.len() >= 2
        && norm.as_bytes()[0].is_ascii_alphabetic()
        && norm.as_bytes()[1] == b':'
    {
        let drive = norm[..2].to_ascii_lowercase();
        let after = norm[2..].strip_prefix('/').unwrap_or(&norm[2..]);
        (drive, after)
    } else {
        let after = norm.strip_prefix('/')?;
        ("/".to_string(), after)
    };
    let mut parts = Vec::new();
    for seg in rest.split('/') {
        if seg.is_empty() {
            continue;
        }
        if seg == "." || seg == ".." {
            return None;
        }
        parts.push(seg.to_string());
    }
    Some((prefix, parts))
}

/// If `raw` lies strictly inside `root` (matching prefix and every root part, case-insensitively
/// when the prefix is a Windows drive), returns the relative segments beneath `root`. A segment
/// with a `:` is refused: on Windows, joining `D:` to a folder leaves the folder, and
/// `name:stream` names a hidden stream. The app never puts one in a gallery file's name.
fn relative_under(raw: &str, root: &str) -> Option<Vec<String>> {
    let (rp, rparts) = split_clean_parts(raw)?;
    let (bp, bparts) = split_clean_parts(root)?;
    if rp != bp || rparts.len() <= bparts.len() {
        return None;
    }
    let ci = bp.len() == 2 && bp.ends_with(':');
    for (a, b) in rparts.iter().zip(bparts.iter()) {
        let eq = if ci {
            a.eq_ignore_ascii_case(b)
        } else {
            a == b
        };
        if !eq {
            return None;
        }
    }
    let rel = &rparts[bparts.len()..];
    if rel.iter().any(|seg| seg.contains(':')) {
        return None;
    }
    Some(rel.to_vec())
}

fn join_rel(base: &Path, rel: &[String]) -> String {
    let mut out = base.to_path_buf();
    for seg in rel {
        out.push(seg);
    }
    out.to_string_lossy().into_owned()
}

fn sanitize_gallery_path(raw: &str, places: &RestorePlaces) -> Option<String> {
    let current = places.gallery_dirs.first()?;
    if let Some(bak_root) = places.backup_gallery_root.as_deref()
        && let Some(rel) = relative_under(raw, bak_root)
    {
        return Some(join_rel(current, &rel));
    }
    for dir in &places.gallery_dirs {
        let dir_str = dir.to_string_lossy();
        if let Some(rel) = relative_under(raw, &dir_str) {
            return Some(join_rel(dir, &rel));
        }
    }
    None
}

fn missing_gallery_path(output_id: &str, places: &RestorePlaces) -> String {
    let base = places
        .gallery_dirs
        .first()
        .map(PathBuf::as_path)
        .unwrap_or_else(|| Path::new(""));
    base.join(".missing")
        .join(output_id)
        .to_string_lossy()
        .into_owned()
}

/// The read-only `file:` URI that `ATTACH` opens `path` with.
pub(crate) fn sqlite_ro_uri(path: &Path) -> Result<String, RebuildError> {
    use std::fmt::Write as _;
    let s = path.to_str().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path is not valid UTF-8")
    })?;
    let mut norm = s.replace('\\', "/");
    if !norm.starts_with('/') {
        norm.insert(0, '/');
    }
    let mut encoded = String::with_capacity(norm.len() + 32);
    encoded.push_str("file:");
    for b in norm.bytes() {
        match b {
            b'?' | b'#' | b'%' | b' ' | 0x80..=0xFF => {
                let _ = write!(encoded, "%{b:02X}");
            }
            _ => encoded.push(b as char),
        }
    }
    // Keep WAL-mode backup compatibility by omitting `immutable=1`.
    encoded.push_str("?mode=ro");
    Ok(encoded)
}

/// Rebuilds a verified, sanitized database at `dest` from an untrusted `unpacked` backup DB.
pub fn rebuild_from_backup(
    unpacked: &Path,
    dest: &Path,
    expected_schema: u32,
    places: &RestorePlaces,
) -> Result<RebuildReport, RebuildError> {
    let latest = MIGRATIONS.len() as u32;
    if expected_schema == 0 || expected_schema > latest {
        return Err(RebuildError::Broken(format!(
            "unsupported backup schema version {expected_schema}"
        )));
    }

    let bak = open_backup_readonly(unpacked)?;
    check_quick(&bak)?;
    let bak_version: i64 = bak.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let bak_version = u32::try_from(bak_version)
        .map_err(|_| RebuildError::Broken(format!("invalid user_version {bak_version}")))?;
    if bak_version < 1 || bak_version > latest || bak_version != expected_schema {
        return Err(RebuildError::Broken(format!(
            "backup user_version {bak_version} does not match manifest schema {expected_schema}"
        )));
    }

    let mut reference = Connection::open_in_memory()?;
    let target_migrations = MIGRATIONS.first(bak_version as usize);
    target_migrations
        .to_latest(&mut reference)
        .map_err(|e| RebuildError::Broken(format!("reference schema failed: {e}")))?;

    let regular_tables = verify_schema_matches(&bak, &reference)?;

    // Defer FTS-triggered tables (`messages`, `library_chunks`) until `bak` is detached so we
    // can stream them in bounded batches from the hardened read-only `bak` handle without
    // loading entire tables into RAM (SEC-14).
    let deferred_tables: Vec<(String, Vec<String>)> = regular_tables
        .iter()
        .filter(|(table, _)| has_fts_insert_trigger(table))
        .cloned()
        .collect();

    // Read sqlite_sequence from the hardened read-only handle (if present).
    let has_seq: bool = bak
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    let mut bak_sequences: Vec<(String, i64)> = Vec::new();
    if has_seq {
        let mut stmt = bak.prepare("SELECT name, seq FROM sqlite_sequence")?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_sqlite_corrupt)?;
        bak_sequences = rows;
    }

    // Remove any stale dest file and companion WAL/SHM sidecars before opening fresh DB (LOW-19).
    for suffix in ["", "-wal", "-shm"] {
        let p = crate::copy::with_suffix(dest, suffix);
        match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    let mut conn = Connection::open(dest)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    target_migrations
        .to_latest(&mut conn)
        .map_err(|e| RebuildError::Broken(format!("clean schema failed: {e}")))?;

    // Harden `dest` before ATTACHing the untrusted backup read-only.
    harden_untrusted(&conn)?;
    conn.pragma_update(None, "foreign_keys", "OFF")?;
    conn.pragma_update(None, "recursive_triggers", "ON")?;

    let bak_uri = sqlite_ro_uri(unpacked)?;
    conn.execute("ATTACH DATABASE ?1 AS bak", [&bak_uri])?;

    let copy_res = (|| -> Result<(), RebuildError> {
        // Clear any default seed row (e.g. libraries id=1) so backup rows copy verbatim.
        if regular_tables.iter().any(|(t, _)| t == "libraries") {
            conn.execute("DELETE FROM main.libraries", [])?;
        }
        for (table, cols) in &regular_tables {
            if has_fts_insert_trigger(table) || table == "audit_erase_ticket" {
                continue;
            }
            let col_list = cols
                .iter()
                .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(", ");
            let qt = format!("\"{}\"", table.replace('"', "\"\""));
            let sql = format!(
                "INSERT INTO main.{qt} ({col_list}) SELECT {col_list} FROM bak.{qt} ORDER BY rowid"
            );
            conn.execute(&sql, []).map_err(map_sqlite_corrupt)?;
        }
        Ok(())
    })();
    let _ = conn.execute("DETACH DATABASE bak", []);
    copy_res?;

    // Now that `bak` is detached, re-enable trusted_schema ONLY for our own clean DB so FTS5
    // insert triggers (`messages_ai`, `library_chunks_ai`) refill the clean FTS indexes while
    // streaming rows in bounded batches from the hardened read-only `bak` connection.
    const DEFERRED_BATCH_SIZE: usize = 500;
    conn.pragma_update(None, "trusted_schema", "ON")?;
    for (table, cols) in deferred_tables {
        let col_list = cols
            .iter()
            .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(", ");
        let placeholders = vec!["?"; cols.len()].join(", ");
        let qt = format!("\"{}\"", table.replace('"', "\"\""));
        let select_sql = format!("SELECT {col_list} FROM {qt} ORDER BY rowid");
        let insert_sql = format!("INSERT INTO main.{qt} ({col_list}) VALUES ({placeholders})");
        let width = cols.len();
        let mut read_stmt = bak.prepare(&select_sql)?;
        let mut rows = read_stmt.query([]).map_err(map_sqlite_corrupt)?;
        let mut batch: Vec<Vec<Value>> = Vec::with_capacity(DEFERRED_BATCH_SIZE);
        while let Some(row) = rows.next().map_err(map_sqlite_corrupt)? {
            let mut vals = Vec::with_capacity(width);
            for i in 0..width {
                vals.push(row.get::<_, Value>(i).map_err(map_sqlite_corrupt)?);
            }
            batch.push(vals);
            if batch.len() >= DEFERRED_BATCH_SIZE {
                let tx = conn.transaction()?;
                {
                    let mut ins = tx.prepare(&insert_sql)?;
                    for vals in batch.drain(..) {
                        ins.execute(rusqlite::params_from_iter(vals.iter()))
                            .map_err(map_sqlite_corrupt)?;
                    }
                }
                tx.commit()?;
            }
        }
        if !batch.is_empty() {
            let tx = conn.transaction()?;
            {
                let mut ins = tx.prepare(&insert_sql)?;
                for vals in batch.drain(..) {
                    ins.execute(rusqlite::params_from_iter(vals.iter()))
                        .map_err(map_sqlite_corrupt)?;
                }
            }
            tx.commit()?;
        }
    }
    drop(bak);

    // Advance sqlite_sequence to at least the backup's values.
    let dest_has_seq: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if dest_has_seq {
        for (name, seq) in bak_sequences {
            let cur: Option<i64> = conn
                .query_row(
                    "SELECT seq FROM sqlite_sequence WHERE name = ?1",
                    [&name],
                    |r| r.get(0),
                )
                .ok();
            match cur {
                Some(existing) if seq > existing => {
                    conn.execute(
                        "UPDATE sqlite_sequence SET seq = ?1 WHERE name = ?2",
                        rusqlite::params![seq, name],
                    )?;
                }
                None => {
                    conn.execute(
                        "INSERT INTO sqlite_sequence (name, seq) VALUES (?1, ?2)",
                        rusqlite::params![name, seq],
                    )?;
                }
                _ => {}
            }
        }
    }

    // Check foreign keys at the backup's own schema version before migrating up.
    check_foreign_keys(&conn)?;

    // Upgrade the clean database to the latest app schema.
    MIGRATIONS
        .to_latest(&mut conn)
        .map_err(|e| RebuildError::Broken(format!("upgrading backup schema failed: {e}")))?;

    // Sanitize rows in one transaction.
    conn.pragma_update(None, "foreign_keys", "ON")?;
    let paths_cleared = sanitize_rows(&mut conn, places)?;

    check_foreign_keys(&conn)?;
    check_quick(&conn)?;
    let _: String = conn.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    drop(conn);

    // Ensure no stray WAL/SHM files remain beside `dest`.
    for suffix in ["-wal", "-shm"] {
        let p = crate::copy::with_suffix(dest, suffix);
        let _ = std::fs::remove_file(p);
    }

    Ok(RebuildReport {
        schema_from: bak_version,
        paths_cleared,
    })
}

fn check_foreign_keys(conn: &Connection) -> Result<(), RebuildError> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let mut rows = stmt.query([])?;
    if let Some(row) = rows.next()? {
        let table: String = row.get(0).unwrap_or_default();
        return Err(RebuildError::Broken(format!(
            "foreign key violation in table {table}"
        )));
    }
    Ok(())
}

fn sanitize_rows(conn: &mut Connection, places: &RestorePlaces) -> Result<u32, RebuildError> {
    let tx = conn.transaction()?;
    let mut paths_cleared: u32 = 0;

    // 1. Validate creation_runs and creation_outputs UUIDs.
    {
        let mut stmt = tx.prepare("SELECT id FROM creation_runs")?;
        let ids: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for id in ids {
            if !is_lowercase_uuid(&id) {
                return Err(RebuildError::Broken(format!(
                    "creation_runs id is not a lowercase UUID: {id}"
                )));
            }
        }
    }
    {
        let mut stmt = tx.prepare("SELECT id FROM creation_outputs")?;
        let ids: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for id in ids {
            if !is_lowercase_uuid(&id) {
                return Err(RebuildError::Broken(format!(
                    "creation_outputs id is not a lowercase UUID: {id}"
                )));
            }
        }
    }

    // 2. Rewrite every attachment bytes_path into this computer's attachments folder.
    {
        let mut stmt = tx.prepare("SELECT id, sha256, bytes_path FROM attachments")?;
        let rows: Vec<(i64, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let mut upd = tx.prepare("UPDATE attachments SET bytes_path = ?1 WHERE id = ?2")?;
        for (id, sha256, raw) in rows {
            let (clean, cleared) =
                sanitize_attachment_path(&raw, &sha256, id, &places.attachments_dir);
            if cleared {
                paths_cleared = paths_cleared.saturating_add(1);
            }
            upd.execute(rusqlite::params![clean, id])?;
        }
    }

    // 3. Rewrite creation_outputs path and thumb_path under this computer's gallery folders.
    {
        let mut stmt = tx.prepare("SELECT id, path, thumb_path FROM creation_outputs")?;
        let rows: Vec<(String, String, Option<String>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let mut upd =
            tx.prepare("UPDATE creation_outputs SET path = ?1, thumb_path = ?2 WHERE id = ?3")?;
        for (id, path, thumb) in rows {
            match sanitize_gallery_path(&path, places) {
                Some(clean_path) => {
                    let clean_thumb = thumb
                        .as_deref()
                        .and_then(|t| sanitize_gallery_path(t, places));
                    upd.execute(rusqlite::params![clean_path, clean_thumb, id])?;
                }
                None => {
                    paths_cleared = paths_cleared.saturating_add(1);
                    let missing = missing_gallery_path(&id, places);
                    upd.execute(rusqlite::params![missing, Option::<String>::None, id])?;
                }
            }
        }
    }

    // 4. Live creation_runs become interrupted so nothing resumes and spends money.
    tx.execute(
        "UPDATE creation_runs SET status = 'interrupted'
         WHERE status IN ('queued', 'sending', 'waiting', 'running', 'downloading')",
        [],
    )?;

    // 5. Clamp future creation_runs.created_at and clear negative/non-finite USD amounts.
    {
        let mut stmt =
            tx.prepare("SELECT id, created_at, estimate_usd, cost_usd FROM creation_runs")?;
        let rows: Vec<(String, i64, Option<f64>, Option<f64>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        let mut upd = tx.prepare(
            "UPDATE creation_runs SET created_at = ?1, estimate_usd = ?2, cost_usd = ?3 WHERE id = ?4",
        )?;
        for (id, created_at, est, cost) in rows {
            let clamped_at = created_at.min(places.now_ms);
            let clean_est = est.filter(|v| v.is_finite() && *v >= 0.0);
            let clean_cost = cost.filter(|v| v.is_finite() && *v >= 0.0);
            if clamped_at != created_at || clean_est != est || clean_cost != cost {
                upd.execute(rusqlite::params![clamped_at, clean_est, clean_cost, id])?;
            }
        }
    }

    // 6. Mark every restored artifact version as after_outside = 1 so scripts wait for approval.
    tx.execute("UPDATE artifact_versions SET after_outside = 1", [])?;

    // 7. Validate remix_ingredients ref_sha256 hashes (64 lowercase hex chars, no path traversal).
    {
        let mut stmt = tx.prepare("SELECT ref_sha256 FROM remix_ingredients")?;
        let hashes: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for sha in hashes {
            if sha.len() != 64 || !sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                return Err(RebuildError::Broken(format!(
                    "remix_ingredients ref_sha256 is not a 64-char hex digest: {sha}"
                )));
            }
        }
    }

    // 8. Audiobooks: their ids name folders under `books/`, which deleting a book removes.
    for table in ["voice_books", "voice_book_chapters", "voice_book_parts"] {
        let mut stmt = tx.prepare(&format!("SELECT id FROM {table}"))?;
        let ids: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for id in ids {
            if !is_lowercase_uuid(&id) {
                return Err(RebuildError::Broken(format!(
                    "{table} id is not a lowercase UUID: {id}"
                )));
            }
        }
    }
    // A chapter and a part keep only the file the app itself would have given them; without it
    // they are made again, so a finished book with such a chapter comes back paused. A backup
    // holds no audiobook audio: whether a file is still on this computer is looked at after
    // the next start (`Books::drop_lost_chapters`), which knows the Voice folder.
    const OWN_CHAPTER_FILE: &str = "printf('books/%s/chapter-%03d.wav', book_id, idx + 1)";
    tx.execute(
        &format!(
            "UPDATE voice_books SET state = 'paused' WHERE state = 'working' OR (state = 'done' \
             AND EXISTS (SELECT 1 FROM voice_book_chapters c WHERE c.book_id = voice_books.id \
             AND c.state = 'done' AND c.skipped = 0 AND c.file IS NOT {OWN_CHAPTER_FILE}))"
        ),
        [],
    )?;
    tx.execute(
        &format!(
            "UPDATE voice_book_chapters SET file = NULL, \
             state = CASE WHEN state IN ('done', 'working') THEN 'pending' ELSE state END \
             WHERE state <> 'done' OR file IS NOT {OWN_CHAPTER_FILE}"
        ),
        [],
    )?;
    tx.execute(
        "UPDATE voice_book_parts SET file = NULL, state = 'pending' \
         WHERE file IS NOT NULL AND file IS NOT ( \
             SELECT printf('books/%s/parts/%s/%04d.wav', c.book_id, c.id, voice_book_parts.idx) \
             FROM voice_book_chapters c WHERE c.id = voice_book_parts.chapter_id)",
        [],
    )?;

    tx.commit()?;
    Ok(paths_cleared)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::MIGRATIONS;
    use tempfile::TempDir;

    fn sample_places(dir: &Path) -> RestorePlaces {
        RestorePlaces {
            attachments_dir: dir.join("attachments"),
            gallery_dirs: vec![dir.join("studio")],
            backup_gallery_root: Some("/old/studio".into()),
            now_ms: 1_765_886_400_000,
        }
    }

    fn seed_at_latest(path: &Path) {
        let mut conn = Connection::open(path).unwrap();
        MIGRATIONS.to_latest(&mut conn).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn.execute(
            "INSERT INTO chats (id, title, created_at, updated_at) VALUES (1, 'Restored', 100, 200)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO messages (id, chat_id, role, content, status, search_text, created_at)
             VALUES (1, 1, 'user', '[{\"type\":\"text\",\"text\":\"searchable quartz elephant\"}]', 'complete', 'searchable quartz elephant', 150)",
            [],
        )
        .unwrap();
        let sha = "a".repeat(64);
        conn.execute(
            "INSERT INTO attachments (id, chat_id, sha256, mime, file_name, size_bytes, bytes_path, created_at)
             VALUES (1, 1, ?1, 'image/png', 'pic.png', 10, ?2, 150)",
            rusqlite::params![sha, format!("C:\\Users\\bob\\attachments\\{sha}.png")],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artifacts (id, chat_id, title, kind, created_at, updated_at)
             VALUES (1, 1, 'Page', 'html', 100, 100)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artifact_versions (id, artifact_id, version, content, author, after_outside, created_at)
             VALUES (1, 1, 1, '<p>hi</p>', 'model', 0, 100)",
            [],
        )
        .unwrap();
        let run_id = "11111111-1111-4111-8111-111111111111";
        let out_id = "22222222-2222-4222-8222-222222222222";
        conn.execute(
            "INSERT INTO creation_runs
             (id, kind, runs_on, provider_name, provider_host, model, model_label, prompt,
              params_json, refs_json, status, estimate_usd, cost_usd, created_at)
             VALUES (?1, 'image', 'cloud', 'OpenRouter', 'openrouter.ai', 'm', 'M', 'cat',
              '{}', '[]', 'running', -5.0, 0.05, 9999999999999)",
            [run_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO creation_outputs
             (id, run_id, idx, path, thumb_path, mime, size_bytes, created_at)
             VALUES (?1, ?2, 0, '/old/studio/2026-12/pic.png', '/old/studio/.thumbs/t.jpg', 'image/png', 10, 100)",
            rusqlite::params![out_id, run_id],
        )
        .unwrap();
    }

    #[test]
    fn a_backup_with_an_extra_trigger_is_refused() {
        let dir = TempDir::new().unwrap();
        let bak = dir.path().join("bak.db");
        seed_at_latest(&bak);
        let conn = Connection::open(&bak).unwrap();
        conn.execute(
            "CREATE TRIGGER evil AFTER INSERT ON chats BEGIN SELECT 1; END;",
            [],
        )
        .unwrap();
        drop(conn);
        let err = rebuild_from_backup(
            &bak,
            &dir.path().join("dest.db"),
            MIGRATIONS.len() as u32,
            &sample_places(dir.path()),
        )
        .unwrap_err();
        assert!(matches!(err, RebuildError::Broken(_)), "{err:?}");
    }

    #[test]
    fn a_backup_with_an_extra_view_table_index_or_column_is_refused() {
        for sql in [
            "CREATE VIEW evil_v AS SELECT 1;",
            "CREATE TABLE evil_t (id INTEGER);",
            "CREATE INDEX evil_i ON chats(title);",
            "ALTER TABLE chats ADD COLUMN evil_col TEXT;",
        ] {
            let dir = TempDir::new().unwrap();
            let bak = dir.path().join("bak.db");
            seed_at_latest(&bak);
            let conn = Connection::open(&bak).unwrap();
            conn.execute(sql, []).unwrap();
            drop(conn);
            let err = rebuild_from_backup(
                &bak,
                &dir.path().join("dest.db"),
                MIGRATIONS.len() as u32,
                &sample_places(dir.path()),
            )
            .unwrap_err();
            assert!(matches!(err, RebuildError::Broken(_)), "{sql}: {err:?}");
        }
    }

    #[test]
    fn a_table_swapped_for_a_view_and_removed_audit_trigger_are_refused() {
        // Swapped table -> view
        {
            let dir = TempDir::new().unwrap();
            let bak = dir.path().join("bak.db");
            seed_at_latest(&bak);
            let conn = Connection::open(&bak).unwrap();
            conn.execute("DROP TABLE skills", []).unwrap();
            conn.execute("CREATE VIEW skills AS SELECT 1 AS id", [])
                .unwrap();
            drop(conn);
            let err = rebuild_from_backup(
                &bak,
                &dir.path().join("dest.db"),
                MIGRATIONS.len() as u32,
                &sample_places(dir.path()),
            )
            .unwrap_err();
            assert!(matches!(err, RebuildError::Broken(_)), "{err:?}");
        }
        // Removed audit trigger
        {
            let dir = TempDir::new().unwrap();
            let bak = dir.path().join("bak.db");
            seed_at_latest(&bak);
            let conn = Connection::open(&bak).unwrap();
            conn.execute("DROP TRIGGER audit_log_no_delete", [])
                .unwrap();
            drop(conn);
            let err = rebuild_from_backup(
                &bak,
                &dir.path().join("dest.db"),
                MIGRATIONS.len() as u32,
                &sample_places(dir.path()),
            )
            .unwrap_err();
            assert!(matches!(err, RebuildError::Broken(_)), "{err:?}");
        }
    }

    #[test]
    fn rebuild_sanitizes_paths_live_runs_spending_scripts_and_rebuilds_fts() {
        let dir = TempDir::new().unwrap();
        let bak = dir.path().join("bak.db");
        seed_at_latest(&bak);
        // Also insert an attachment with a forged path pointing at /etc/passwd
        {
            let conn = Connection::open(&bak).unwrap();
            conn.execute(
                "INSERT INTO attachments (id, chat_id, sha256, mime, file_name, size_bytes, bytes_path, created_at)
                 VALUES (2, 1, 'deadbeef', 'text/plain', 'p.txt', 10, '/etc/passwd', 150)",
                [],
            )
            .unwrap();
            // Add a run with an output pointing outside the gallery
            let out2 = "33333333-3333-4333-8333-333333333333";
            conn.execute(
                "INSERT INTO creation_outputs
                 (id, run_id, idx, path, thumb_path, mime, size_bytes, created_at)
                 VALUES (?1, '11111111-1111-4111-8111-111111111111', 1, '/etc/shadow', '/etc/shadow', 'image/png', 10, 100)",
                [out2],
            )
            .unwrap();
            // ANALYZE creates sqlite_stat1; must be allowed
            conn.execute("ANALYZE", []).unwrap();
        }

        let dest = dir.path().join("dest.db");
        let places = sample_places(dir.path());
        let report =
            rebuild_from_backup(&bak, &dest, MIGRATIONS.len() as u32, &places).expect("rebuild");
        assert_eq!(report.schema_from, MIGRATIONS.len() as u32);
        assert_eq!(report.paths_cleared, 2);
        assert!(!crate::copy::with_suffix(&dest, "-wal").exists());

        let conn = Connection::open(&dest).unwrap();
        // Attachment 1 from Windows path repointed cleanly into attachments_dir
        let a1: String = conn
            .query_row("SELECT bytes_path FROM attachments WHERE id = 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            PathBuf::from(&a1),
            places
                .attachments_dir
                .join(format!("{}.png", "a".repeat(64)))
        );
        // Forged attachment 2 pointed to missing-2
        let a2: String = conn
            .query_row("SELECT bytes_path FROM attachments WHERE id = 2", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(PathBuf::from(&a2), places.attachments_dir.join("missing-2"));

        // Gallery output 1 repointed from /old/studio into places.gallery_dirs[0]
        let (p1, t1): (String, Option<String>) = conn
            .query_row(
                "SELECT path, thumb_path FROM creation_outputs WHERE id = '22222222-2222-4222-8222-222222222222'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            PathBuf::from(p1),
            places.gallery_dirs[0].join("2026-12/pic.png")
        );
        assert_eq!(
            t1.map(PathBuf::from),
            Some(places.gallery_dirs[0].join(".thumbs/t.jpg"))
        );

        // Forged gallery output 2 pointed to .missing/<id> with NULL thumb
        let (p2, t2): (String, Option<String>) = conn
            .query_row(
                "SELECT path, thumb_path FROM creation_outputs WHERE id = '33333333-3333-4333-8333-333333333333'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            PathBuf::from(p2),
            places.gallery_dirs[0].join(".missing/33333333-3333-4333-8333-333333333333")
        );
        assert!(t2.is_none());

        // Live run -> interrupted; negative estimate -> NULL; future created_at -> clamped
        let (status, est, cost, created): (String, Option<f64>, Option<f64>, i64) = conn
            .query_row(
                "SELECT status, estimate_usd, cost_usd, created_at FROM creation_runs WHERE id = '11111111-1111-4111-8111-111111111111'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(status, "interrupted");
        assert!(est.is_none());
        assert_eq!(cost, Some(0.05));
        assert_eq!(created, places.now_ms);

        // Restored artifact version marked after_outside = 1
        let outside: i64 = conn
            .query_row(
                "SELECT after_outside FROM artifact_versions WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(outside, 1);

        // FTS5 search finds restored message
        let hits: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'quartz'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(hits, 1);
    }

    #[test]
    fn a_backup_at_every_older_schema_passes() {
        for v in 1..=MIGRATIONS.len() {
            let dir = TempDir::new().unwrap();
            let bak = dir.path().join("bak.db");
            let mut conn = Connection::open(&bak).unwrap();
            MIGRATIONS.first(v).to_latest(&mut conn).unwrap();
            conn.execute(
                "INSERT INTO chats (id, title, created_at, updated_at) VALUES (1, 'Older', 1, 2)",
                [],
            )
            .unwrap();
            drop(conn);
            let dest = dir.path().join("dest.db");
            let rep = rebuild_from_backup(&bak, &dest, v as u32, &sample_places(dir.path()))
                .unwrap_or_else(|e| panic!("v{v} failed: {e}"));
            assert_eq!(rep.schema_from, v as u32);
            let opened = Connection::open(&dest).unwrap();
            let ver: i64 = opened
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(ver as usize, MIGRATIONS.len());
        }
    }

    #[test]
    fn a_run_or_output_id_that_is_not_a_uuid_is_refused() {
        let dir = TempDir::new().unwrap();
        let bak = dir.path().join("bak.db");
        seed_at_latest(&bak);
        let conn = Connection::open(&bak).unwrap();
        conn.execute(
            "INSERT INTO creation_runs
             (id, kind, runs_on, provider_name, provider_host, model, model_label, prompt,
              params_json, refs_json, status, created_at)
             VALUES ('../escape', 'image', 'cloud', 'OpenRouter', 'openrouter.ai', 'm', 'M', 'cat',
              '{}', '[]', 'done', 100)",
            [],
        )
        .unwrap();
        drop(conn);
        let err = rebuild_from_backup(
            &bak,
            &dir.path().join("dest.db"),
            MIGRATIONS.len() as u32,
            &sample_places(dir.path()),
        )
        .unwrap_err();
        assert!(matches!(err, RebuildError::Broken(_)), "{err:?}");
    }

    #[test]
    fn sqlite_ro_uri_percent_encodes_utf8_bytes_without_mojibake() {
        let uri = sqlite_ro_uri(Path::new("/Users/José/bak #1?.db")).unwrap();
        assert_eq!(uri, "file:/Users/Jos%C3%A9/bak%20%231%3F.db?mode=ro");
        assert!(!uri.contains('Ã'));
    }

    #[test]
    fn rebuild_works_with_non_ascii_path_and_clears_stale_sidecars() {
        let dir = TempDir::new().unwrap();
        let sub = dir.path().join("José café");
        std::fs::create_dir_all(&sub).unwrap();
        let bak = sub.join("bak.db");
        seed_at_latest(&bak);
        let dest = dir.path().join("dest.db");
        std::fs::write(&dest, b"stale").unwrap();
        std::fs::write(crate::copy::with_suffix(&dest, "-wal"), b"stale-wal").unwrap();
        std::fs::write(crate::copy::with_suffix(&dest, "-shm"), b"stale-shm").unwrap();
        let rep = rebuild_from_backup(
            &bak,
            &dest,
            MIGRATIONS.len() as u32,
            &sample_places(dir.path()),
        )
        .unwrap();
        assert_eq!(rep.schema_from, MIGRATIONS.len() as u32);
        assert!(!crate::copy::with_suffix(&dest, "-wal").exists());
        assert!(!crate::copy::with_suffix(&dest, "-shm").exists());
    }

    const BOOK: &str = "33333333-3333-4333-8333-333333333333";
    const CHAPTER: &str = "44444444-4444-4444-8444-444444444444";
    const PART: &str = "55555555-5555-4555-8555-555555555555";

    /// Rebuilds a backup holding one finished audiobook, with one part per file in
    /// `part_files` (`PART` is the first one's id).
    fn restore_book(
        dir: &Path,
        ids: (&str, &str, &str),
        chapter_file: &str,
        part_files: &[&str],
    ) -> Result<Connection, RebuildError> {
        let bak = dir.join("bak.db");
        seed_at_latest(&bak);
        let conn = Connection::open(&bak).unwrap();
        let (book, chapter, part) = ids;
        conn.execute(
            "INSERT INTO voice_books (id, title, source_name, model_name, voice_label, state,
                                      created_at, updated_at)
             VALUES (?1, 'Book', 'book.epub', 'Kokoro', 'Heart', 'done', '2026', '2026')",
            [book],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO voice_book_chapters (id, book_id, idx, title, text, state, file)
             VALUES (?1, ?2, 0, 'One', 'Hello.', 'done', ?3)",
            [chapter, book, chapter_file],
        )
        .unwrap();
        for (i, file) in part_files.iter().enumerate() {
            let id = if i == 0 {
                part.to_owned()
            } else {
                format!("{i:08}{}", &PART[8..])
            };
            conn.execute(
                "INSERT INTO voice_book_parts (id, chapter_id, idx, text, state, file, seconds)
                 VALUES (?1, ?2, ?3, 'Hello.', 'done', ?4, 1.5)",
                rusqlite::params![id, chapter, i, file],
            )
            .unwrap();
        }
        drop(conn);
        let dest = dir.join("dest.db");
        rebuild_from_backup(&bak, &dest, MIGRATIONS.len() as u32, &sample_places(dir))?;
        Ok(Connection::open(&dest).unwrap())
    }

    #[test]
    fn an_audiobook_id_that_is_not_a_uuid_is_refused() {
        for bad in ["/home/me/Documents", "../../..", ""] {
            for ids in [
                (bad, CHAPTER, PART),
                (BOOK, bad, PART),
                (BOOK, CHAPTER, bad),
            ] {
                let dir = TempDir::new().unwrap();
                let err = restore_book(dir.path(), ids, "x.wav", &["x.wav"]).unwrap_err();
                assert!(matches!(err, RebuildError::Broken(_)), "{ids:?}: {err:?}");
            }
        }
    }

    #[test]
    fn a_restored_audiobook_can_be_resumed_and_names_only_its_own_files() {
        let dir = TempDir::new().unwrap();
        let own = format!("books/{BOOK}/parts/{CHAPTER}/0000.wav");
        let conn = restore_book(
            dir.path(),
            (BOOK, CHAPTER, PART),
            "/etc/passwd",
            &[&own, "/etc/passwd", &own],
        )
        .unwrap();
        let book: String = conn
            .query_row("SELECT state FROM voice_books", [], |r| r.get(0))
            .unwrap();
        assert_eq!(book, "paused");
        let chapter: (String, Option<String>) = conn
            .query_row("SELECT state, file FROM voice_book_chapters", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(chapter, ("pending".into(), None));
        let mut stmt = conn
            .prepare("SELECT state, file FROM voice_book_parts ORDER BY idx")
            .unwrap();
        let parts: Vec<(String, Option<String>)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            parts,
            [
                ("done".into(), Some(own)),
                ("pending".into(), None),
                // The first part's file, claimed by the third.
                ("pending".into(), None),
            ]
        );
    }

    /// Its audio may still be on this computer, and then it plays without being read again.
    #[test]
    fn a_restored_audiobook_keeps_the_chapter_files_the_app_gave_it() {
        let dir = TempDir::new().unwrap();
        let own = format!("books/{BOOK}/chapter-001.wav");
        let conn = restore_book(dir.path(), (BOOK, CHAPTER, PART), &own, &[]).unwrap();
        let row: (String, String, Option<String>) = conn
            .query_row(
                "SELECT b.state, c.state, c.file FROM voice_books b \
                 JOIN voice_book_chapters c ON c.book_id = b.id",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(row, ("done".into(), "done".into(), Some(own)));

        // Another chapter's file is not its own.
        let dir = TempDir::new().unwrap();
        let other = format!("books/{BOOK}/chapter-002.wav");
        let conn = restore_book(dir.path(), (BOOK, CHAPTER, PART), &other, &[]).unwrap();
        let file: Option<String> = conn
            .query_row("SELECT file FROM voice_book_chapters", [], |r| r.get(0))
            .unwrap();
        assert_eq!(file, None);
    }

    #[test]
    fn a_gallery_path_with_a_drive_or_stream_inside_it_is_refused() {
        let dir = TempDir::new().unwrap();
        let places = sample_places(dir.path());
        assert!(sanitize_gallery_path("/old/studio/2026-12/a.png", &places).is_some());
        for bad in [
            "/old/studio/D:/docs/taxes.pdf",
            "/old/studio/D:",
            "/old/studio/2026-12/a.png:hidden",
        ] {
            assert_eq!(sanitize_gallery_path(bad, &places), None, "{bad}");
        }
        // The folder itself may have one in its name (not on Windows).
        let places = RestorePlaces {
            backup_gallery_root: Some("/home/me/My: art".into()),
            ..places
        };
        assert!(sanitize_gallery_path("/home/me/My: art/2026-12/a.png", &places).is_some());
    }
}
