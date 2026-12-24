//! Reconcile a freshly rebuilt backup database with this computer's live database (0.6.5 C2.5c).
//!
//! Keeps this computer's local models, downloads, Studio models/LoRAs, voice models, licence
//! acceptances, skills, non-plain settings, global pinned instructions, and today's Studio
//! spending; strips unknown MCP server secrets and disables non-identical MCP servers; keeps
//! only approved folders that this computer already approved at the same or a wider scope;
//! and ensures `sqlite_sequence` never goes backwards.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::schema::MIGRATIONS;

/// App-provided policy rules passed into [`reconcile`].
pub struct RestoreRules<'a> {
    /// Returns true iff `(key, value_json)` is one of the plain settings allowed from a backup.
    pub plain_setting: &'a dyn Fn(&str, &str) -> bool,
    /// Strips `${secret:...}` placeholders from a non-identical MCP server config JSON.
    /// Returns `Some(cleaned_json)` if placeholders were removed or the config had to be replaced,
    /// or `None` if no placeholder was present.
    pub strip_secrets: &'a dyn Fn(&str) -> Option<String>,
}

/// One provider present in the reconciled database, paired with this computer's address for
/// the same provider id (if any).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredProvider {
    /// Provider row id in the database.
    pub id: i64,
    /// Provider display name from the backup.
    pub name: String,
    /// Provider base URL from the backup.
    pub backup_url: String,
    /// Base URL this computer currently has for the same provider id, if any.
    pub current_url: Option<String>,
}

/// Summary returned by [`reconcile`] for the post-restart notice and keychain cleanup plan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    /// MCP server names that were enabled in the backup and came back disabled.
    pub servers_off: Vec<String>,
    /// MCP server names whose `${secret:...}` placeholders were stripped.
    pub servers_keys: Vec<String>,
    /// All providers in the restored database with their old/new addresses.
    pub providers: Vec<RestoredProvider>,
    /// Number of backup approved-folder rows dropped because this computer did not approve them.
    pub folders_dropped: u32,
}

/// Errors returned by [`reconcile`].
#[derive(Debug, thiserror::Error)]
pub enum ReconcileError {
    /// Either the clean or current database is not at the latest schema version.
    #[error("database schema mismatch: {0}")]
    Schema(String),
    /// SQLite error.
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// Classification of every table in the latest schema (enforced by `every_table_is_classified`).
#[cfg(test)]
const CLASSIFIED_TABLES: &[&str] = &[
    // Kept from backup (sanitized in restore_check.rs):
    "chats",
    "messages",
    "messages_fts",
    "tool_calls",
    "summaries",
    "attachments",
    "audit_log",
    "artifacts",
    "artifact_versions",
    "sources",
    "tasks",
    "tool_outputs",
    "voices",
    "voice_clips",
    "creation_outputs",
    "projects",
    "libraries",
    "library_folders",
    "schedule_runs",
    "voice_books",
    "voice_book_chapters",
    "voice_book_parts",
    "remix_projects",
    "remix_ingredients",
    "remix_clips",
    // Rebuilt locally (cleared on restore; re-indexed from folders):
    "library_docs",
    "library_chunks",
    "library_chunks_fts",
    "audit_erase_ticket",
    // Reconciled between backup and this computer:
    "creation_runs",
    "pinned_instructions",
    "providers",
    "mcp_servers",
    "mcp_tool_prefs",
    "approved_folders",
    "settings",
    "schedules",
    // Kept from this computer:
    "models",
    "downloads",
    "gen_models",
    "gen_loras",
    "gen_upscalers",
    "license_acceptances",
    "voice_models",
    "skills",
];

fn sqlite_ro_uri(path: &Path) -> Result<String, ReconcileError> {
    let s = path
        .to_str()
        .ok_or_else(|| ReconcileError::Schema("path is not valid UTF-8".into()))?;
    let mut norm = s.replace('\\', "/");
    if !norm.starts_with('/') {
        norm.insert(0, '/');
    }
    let mut encoded = String::with_capacity(norm.len() + 16);
    encoded.push_str("file:");
    for b in norm.bytes() {
        match b {
            b'?' => encoded.push_str("%3F"),
            b'#' => encoded.push_str("%23"),
            b'%' => encoded.push_str("%25"),
            b' ' => encoded.push_str("%20"),
            _ => encoded.push(b as char),
        }
    }
    encoded.push_str("?mode=ro");
    Ok(encoded)
}

fn check_version(conn: &Connection, schema: &str, expected: i64) -> Result<(), ReconcileError> {
    let ver: i64 = conn.pragma_query_value(Some(schema), "user_version", |r| r.get(0))?;
    if ver != expected {
        return Err(ReconcileError::Schema(format!(
            "{schema} database is at version {ver}, expected {expected}"
        )));
    }
    Ok(())
}

/// Reconciles `clean` (built by `restore_check::rebuild_from_backup`, at `MIGRATIONS.len()`)
/// against `current` (this computer's live database, at `MIGRATIONS.len()`).
pub fn reconcile(
    clean: &Path,
    current: &Path,
    rules: &RestoreRules<'_>,
    today_start_ms: i64,
    now_ms: i64,
) -> Result<ReconcileReport, ReconcileError> {
    let expected = MIGRATIONS.len() as i64;
    let mut conn = Connection::open(clean)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "recursive_triggers", "ON")?;

    check_version(&conn, "main", expected)?;

    let cur_uri = sqlite_ro_uri(current)?;
    conn.execute("ATTACH DATABASE ?1 AS cur", [&cur_uri])?;
    let res = (|| -> Result<ReconcileReport, ReconcileError> {
        check_version(&conn, "cur", expected)?;
        let tx = conn.transaction()?;
        let mut report = ReconcileReport::default();

        // 1. Library index rows are rebuilt locally from library_folders; erase tickets never
        //    persist across a restore; restored schedules start paused until re-enabled.
        tx.execute("DELETE FROM main.library_chunks", [])?;
        tx.execute("DELETE FROM main.library_docs", [])?;
        tx.execute("DELETE FROM main.audit_erase_ticket", [])?;
        tx.execute("UPDATE main.schedules SET paused = 1", [])?;

        // 2. Keep this computer's local-only tables.
        for table in [
            "models",
            "downloads",
            "gen_models",
            "gen_loras",
            "gen_upscalers",
            "license_acceptances",
            "skills",
        ] {
            tx.execute(&format!("DELETE FROM main.{table}"), [])?;
            tx.execute(
                &format!("INSERT INTO main.{table} SELECT * FROM cur.{table}"),
                [],
            )?;
        }

        // 3. voice_models: delete backup rows absent on this computer (voice_clips.model_id
        //    and voice_books.model_id become NULL via ON DELETE SET NULL), then upsert this
        //    computer's rows via ON CONFLICT DO UPDATE (never INSERT OR REPLACE).
        tx.execute(
            "DELETE FROM main.voice_models WHERE id NOT IN (SELECT id FROM cur.voice_models)",
            [],
        )?;
        tx.execute(
            "INSERT INTO main.voice_models (
                id, catalog_id, name, family, clones, tried, voices_json, default_voice,
                languages_json, size_bytes, source, repo, revision,
                backbone_path, backbone_size, backbone_sha256, backbone_local,
                mmproj_path, mmproj_size, mmproj_sha256, mmproj_local, licence_json, added_at
             )
             SELECT
                id, catalog_id, name, family, clones, tried, voices_json, default_voice,
                languages_json, size_bytes, source, repo, revision,
                backbone_path, backbone_size, backbone_sha256, backbone_local,
                mmproj_path, mmproj_size, mmproj_sha256, mmproj_local, licence_json, added_at
             FROM cur.voice_models
             WHERE 1=1
             ON CONFLICT(id) DO UPDATE SET
                catalog_id = excluded.catalog_id,
                name = excluded.name,
                family = excluded.family,
                clones = excluded.clones,
                tried = excluded.tried,
                voices_json = excluded.voices_json,
                default_voice = excluded.default_voice,
                languages_json = excluded.languages_json,
                size_bytes = excluded.size_bytes,
                source = excluded.source,
                repo = excluded.repo,
                revision = excluded.revision,
                backbone_path = excluded.backbone_path,
                backbone_size = excluded.backbone_size,
                backbone_sha256 = excluded.backbone_sha256,
                backbone_local = excluded.backbone_local,
                mmproj_path = excluded.mmproj_path,
                mmproj_size = excluded.mmproj_size,
                mmproj_sha256 = excluded.mmproj_sha256,
                mmproj_local = excluded.mmproj_local,
                licence_json = excluded.licence_json,
                added_at = excluded.added_at",
            [],
        )?;

        // 4. Today's Studio spending from this computer: never lowered by restoring.
        reconcile_todays_runs(&tx, today_start_ms, now_ms)?;

        // 5. Global pinned instructions (`chat_id IS NULL AND project_id IS NULL`) stay as on this computer.
        tx.execute(
            "DELETE FROM main.pinned_instructions WHERE chat_id IS NULL AND project_id IS NULL",
            [],
        )?;
        tx.execute(
            "INSERT INTO main.pinned_instructions
                (chat_id, project_id, text, position, created_at)
             SELECT NULL, NULL, text, position, created_at
             FROM cur.pinned_instructions
             WHERE chat_id IS NULL AND project_id IS NULL
             ORDER BY position ASC, id ASC",
            [],
        )?;

        // 6. Providers: report every restored provider alongside this computer's URL for the same id.
        {
            let mut cur_urls = BTreeMap::<i64, String>::new();
            let mut stmt = tx.prepare("SELECT id, base_url FROM cur.providers")?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (id, url) = row?;
                cur_urls.insert(id, url);
            }
            let mut stmt =
                tx.prepare("SELECT id, name, base_url FROM main.providers ORDER BY id ASC")?;
            for row in stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })? {
                let (id, name, backup_url) = row?;
                let current_url = cur_urls.get(&id).cloned();
                report.providers.push(RestoredProvider {
                    id,
                    name,
                    backup_url,
                    current_url,
                });
            }
        }

        // 7. MCP servers and tool preferences: identical `(name, json(config))` keeps this
        //    computer's server state & tool prefs; all others come back disabled, unacknowledged,
        //    stripped of `${secret:...}`, with no tool prefs.
        reconcile_mcp(&tx, rules, &mut report)?;

        // 8. Approved folders: keep backup rows only when this computer approves the same path
        //    globally (`chat_id IS NULL AND project_id IS NULL`) or for the exact same scope;
        //    then ensure all of this computer's global rows are present.
        report.folders_dropped = reconcile_approved_folders(&tx)?;

        // 9. Settings: keep backup values only where `rules.plain_setting` passes; everything else
        //    comes from this computer.
        reconcile_settings(&tx, rules)?;

        // 10. sqlite_sequence: never let providers, chats, messages, or projects go backwards.
        advance_sequences(&tx)?;

        tx.commit()?;
        Ok(report)
    })();

    let _ = conn.execute("DETACH DATABASE cur", []);
    let report = res?;

    // Post-reconcile integrity checks and clean DELETE journal mode (no -wal left behind).
    {
        let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let tbl: String = row.get(0).unwrap_or_default();
            return Err(ReconcileError::Schema(format!(
                "foreign key violation after reconcile in {tbl}"
            )));
        }
    }
    {
        let mut stmt = conn.prepare("PRAGMA quick_check")?;
        let checks: Vec<String> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        if checks.len() != 1 || checks[0] != "ok" {
            return Err(ReconcileError::Schema(format!(
                "quick_check failed after reconcile: {}",
                checks.join("; ")
            )));
        }
    }
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    drop(conn);
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(crate::copy::with_suffix(clean, suffix));
    }

    Ok(report)
}

fn reconcile_todays_runs(
    tx: &rusqlite::Transaction<'_>,
    today_start_ms: i64,
    now_ms: i64,
) -> Result<(), ReconcileError> {
    struct CurRun {
        id: String,
        kind: String,
        runs_on: String,
        provider_name: String,
        provider_host: String,
        model: String,
        model_label: String,
        status: String,
        estimate_usd: Option<f64>,
        cost_usd: Option<f64>,
        created_at: i64,
        started_at: Option<i64>,
        finished_at: Option<i64>,
    }
    let mut stmt = tx.prepare(
        "SELECT id, kind, runs_on, provider_name, provider_host, model, model_label,
                status, estimate_usd, cost_usd, created_at, started_at, finished_at
         FROM cur.creation_runs
         WHERE created_at >= ?1",
    )?;
    let cur_runs: Vec<CurRun> = stmt
        .query_map([today_start_ms], |r| {
            Ok(CurRun {
                id: r.get(0)?,
                kind: r.get(1)?,
                runs_on: r.get(2)?,
                provider_name: r.get(3)?,
                provider_host: r.get(4)?,
                model: r.get(5)?,
                model_label: r.get(6)?,
                status: r.get(7)?,
                estimate_usd: r.get(8)?,
                cost_usd: r.get(9)?,
                created_at: r.get(10)?,
                started_at: r.get(11)?,
                finished_at: r.get(12)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    for run in cur_runs {
        let existing: Option<(Option<f64>, Option<f64>)> = tx
            .query_row(
                "SELECT estimate_usd, cost_usd FROM main.creation_runs WHERE id = ?1",
                [&run.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        match existing {
            Some((bak_est, bak_cost)) => {
                let est = max_opt_f64(bak_est, run.estimate_usd);
                let cost = max_opt_f64(bak_cost, run.cost_usd);
                tx.execute(
                    "UPDATE main.creation_runs SET estimate_usd = ?1, cost_usd = ?2 WHERE id = ?3",
                    rusqlite::params![est, cost, run.id],
                )?;
            }
            None => {
                // Insert as a spending stub (same shape as deleting today's run).
                let status = match run.status.as_str() {
                    "queued" | "sending" | "waiting" | "running" | "downloading" => "interrupted",
                    other => other,
                };
                tx.execute(
                    "INSERT INTO main.creation_runs (
                        id, kind, runs_on, provider_id, provider_name, provider_host,
                        model, model_label, prompt, params_json, refs_json, status,
                        estimate_usd, cost_usd, created_at, started_at, finished_at, deleted_at
                     ) VALUES (
                        ?1, ?2, ?3, NULL, ?4, ?5,
                        ?6, ?7, '', '{}', '[]', ?8,
                        ?9, ?10, ?11, ?12, ?13, ?14
                     )",
                    rusqlite::params![
                        run.id,
                        run.kind,
                        run.runs_on,
                        run.provider_name,
                        run.provider_host,
                        run.model,
                        run.model_label,
                        status,
                        run.estimate_usd,
                        run.cost_usd,
                        run.created_at,
                        run.started_at,
                        run.finished_at,
                        now_ms,
                    ],
                )?;
            }
        }
    }
    Ok(())
}

fn max_opt_f64(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a.filter(|v| v.is_finite()), b.filter(|v| v.is_finite())) {
        (Some(x), Some(y)) => Some(x.max(y)),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

fn reconcile_mcp(
    tx: &rusqlite::Transaction<'_>,
    rules: &RestoreRules<'_>,
    report: &mut ReconcileReport,
) -> Result<(), ReconcileError> {
    struct CurServer {
        id: i64,
        canonical_config: String,
        enabled: i64,
        acknowledged_at: Option<i64>,
        protocol_era: Option<String>,
    }
    let mut cur_servers = BTreeMap::<String, CurServer>::new();
    {
        let mut stmt = tx.prepare(
            "SELECT id, name, json(config), enabled, acknowledged_at, protocol_era FROM cur.mcp_servers",
        )?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(1)?,
                CurServer {
                    id: r.get(0)?,
                    canonical_config: r.get(2)?,
                    enabled: r.get(3)?,
                    acknowledged_at: r.get(4)?,
                    protocol_era: r.get(5)?,
                },
            ))
        })? {
            let (name, srv) = row?;
            cur_servers.insert(name, srv);
        }
    }

    // Clear all backup tool prefs first; only identical servers get this computer's prefs.
    tx.execute("DELETE FROM main.mcp_tool_prefs", [])?;

    struct BakServer {
        id: i64,
        name: String,
        config: String,
        canonical_config: String,
        enabled: i64,
    }
    let bak_servers: Vec<BakServer> = {
        let mut stmt = tx.prepare(
            "SELECT id, name, config, json(config), enabled FROM main.mcp_servers ORDER BY id ASC",
        )?;
        stmt.query_map([], |r| {
            Ok(BakServer {
                id: r.get(0)?,
                name: r.get(1)?,
                config: r.get(2)?,
                canonical_config: r.get(3)?,
                enabled: r.get(4)?,
            })
        })?
        .collect::<Result<_, _>>()?
    };

    for srv in bak_servers {
        if let Some(cur) = cur_servers.get(&srv.name)
            && cur.canonical_config == srv.canonical_config
        {
            // Identical server: keep this computer's state and tool preferences under backup's id.
            tx.execute(
                "UPDATE main.mcp_servers
                 SET enabled = ?1, acknowledged_at = ?2, protocol_era = ?3
                 WHERE id = ?4",
                rusqlite::params![cur.enabled, cur.acknowledged_at, cur.protocol_era, srv.id],
            )?;
            tx.execute(
                "INSERT INTO main.mcp_tool_prefs
                    (server_id, tool_name, enabled, allow_any_args, always_ask, fingerprint)
                 SELECT ?1, tool_name, enabled, allow_any_args, always_ask, fingerprint
                 FROM cur.mcp_tool_prefs
                 WHERE server_id = ?2",
                rusqlite::params![srv.id, cur.id],
            )?;
        } else {
            if srv.enabled != 0 {
                report.servers_off.push(srv.name.clone());
            }
            let new_config = match (rules.strip_secrets)(&srv.config) {
                Some(stripped) => {
                    report.servers_keys.push(srv.name.clone());
                    stripped
                }
                None => srv.config,
            };
            tx.execute(
                "UPDATE main.mcp_servers
                 SET config = ?1, enabled = 0, acknowledged_at = NULL
                 WHERE id = ?2",
                rusqlite::params![new_config, srv.id],
            )?;
        }
    }
    Ok(())
}

fn reconcile_approved_folders(tx: &rusqlite::Transaction<'_>) -> Result<u32, ReconcileError> {
    let mut cur_global = BTreeSet::<String>::new();
    let mut cur_chat = BTreeSet::<(String, i64)>::new();
    let mut cur_project = BTreeSet::<(String, i64)>::new();
    let mut cur_global_rows: Vec<(String, i64)> = Vec::new();
    {
        let mut stmt = tx.prepare(
            "SELECT path, chat_id, project_id, created_at FROM cur.approved_folders ORDER BY id ASC",
        )?;
        for row in stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })? {
            let (path, chat_id, project_id, created_at) = row?;
            match (chat_id, project_id) {
                (None, None) => {
                    cur_global.insert(path.clone());
                    cur_global_rows.push((path, created_at));
                }
                (Some(cid), None) => {
                    cur_chat.insert((path, cid));
                }
                (None, Some(pid)) => {
                    cur_project.insert((path, pid));
                }
                _ => {}
            }
        }
    }

    let bak_rows: Vec<(i64, String, Option<i64>, Option<i64>)> = {
        let mut stmt = tx.prepare(
            "SELECT id, path, chat_id, project_id FROM main.approved_folders ORDER BY id ASC",
        )?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?
    };

    let mut dropped: u32 = 0;
    let mut kept_global = BTreeSet::<String>::new();
    for (id, path, chat_id, project_id) in bak_rows {
        let allowed = match (chat_id, project_id) {
            (None, None) => cur_global.contains(&path),
            (Some(cid), None) => {
                cur_global.contains(&path) || cur_chat.contains(&(path.clone(), cid))
            }
            (None, Some(pid)) => {
                cur_global.contains(&path) || cur_project.contains(&(path.clone(), pid))
            }
            _ => false,
        };
        if allowed {
            if chat_id.is_none() && project_id.is_none() {
                kept_global.insert(path);
            }
        } else {
            tx.execute("DELETE FROM main.approved_folders WHERE id = ?1", [id])?;
            dropped = dropped.saturating_add(1);
        }
    }

    // Ensure every global folder approved on this computer is present.
    for (path, created_at) in cur_global_rows {
        if !kept_global.contains(&path) {
            tx.execute(
                "INSERT INTO main.approved_folders (path, chat_id, project_id, created_at)
                 VALUES (?1, NULL, NULL, ?2)",
                rusqlite::params![path, created_at],
            )?;
        }
    }

    Ok(dropped)
}

fn reconcile_settings(
    tx: &rusqlite::Transaction<'_>,
    rules: &RestoreRules<'_>,
) -> Result<(), ReconcileError> {
    let bak_settings: Vec<(String, String, i64)> = {
        let mut stmt = tx.prepare("SELECT key, value, updated_at FROM main.settings")?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?
    };
    let mut kept_from_backup = Vec::new();
    for (key, value, updated_at) in bak_settings {
        if (rules.plain_setting)(&key, &value) {
            kept_from_backup.push((key, value, updated_at));
        }
    }

    tx.execute("DELETE FROM main.settings", [])?;
    tx.execute(
        "INSERT INTO main.settings (key, value, updated_at)
         SELECT key, value, updated_at FROM cur.settings",
        [],
    )?;
    for (key, value, updated_at) in kept_from_backup {
        tx.execute(
            "INSERT INTO main.settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            rusqlite::params![key, value, updated_at],
        )?;
    }
    Ok(())
}

fn advance_sequences(tx: &rusqlite::Transaction<'_>) -> Result<(), ReconcileError> {
    let cur_has_seq: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM cur.sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !cur_has_seq {
        return Ok(());
    }
    let main_has_seq: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM main.sqlite_master WHERE type = 'table' AND name = 'sqlite_sequence')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !main_has_seq {
        return Ok(());
    }
    for table in ["providers", "chats", "messages", "projects"] {
        let cur_seq: Option<i64> = tx
            .query_row(
                "SELECT seq FROM cur.sqlite_sequence WHERE name = ?1",
                [table],
                |r| r.get(0),
            )
            .ok();
        let Some(cur_seq) = cur_seq else {
            continue;
        };
        let main_seq: Option<i64> = tx
            .query_row(
                "SELECT seq FROM main.sqlite_sequence WHERE name = ?1",
                [table],
                |r| r.get(0),
            )
            .ok();
        match main_seq {
            Some(existing) if cur_seq > existing => {
                tx.execute(
                    "UPDATE main.sqlite_sequence SET seq = ?1 WHERE name = ?2",
                    rusqlite::params![cur_seq, table],
                )?;
            }
            None => {
                tx.execute(
                    "INSERT INTO main.sqlite_sequence (name, seq) VALUES (?1, ?2)",
                    rusqlite::params![table, cur_seq],
                )?;
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn default_rules<'a>() -> RestoreRules<'a> {
        RestoreRules {
            plain_setting: &|k, v| {
                matches!(k, "theme" | "remoteContextLength" | "notifications")
                    && serde_json::from_str::<serde_json::Value>(v).is_ok()
                    && v != "\"bogus\""
            },
            strip_secrets: &|cfg| {
                if cfg.contains("${secret:") {
                    Some(cfg.replace("${secret:TOKEN}", ""))
                } else {
                    None
                }
            },
        }
    }

    fn fresh_db(path: &Path) -> Connection {
        let mut conn = Connection::open(path).unwrap();
        MIGRATIONS.to_latest(&mut conn).unwrap();
        conn.pragma_update(None, "foreign_keys", "ON").unwrap();
        conn
    }

    #[test]
    fn every_table_is_classified() {
        let mut conn = Connection::open_in_memory().unwrap();
        MIGRATIONS.to_latest(&mut conn).unwrap();
        let mut stmt = conn.prepare("PRAGMA table_list").unwrap();
        let actual: BTreeSet<String> = stmt
            .query_map([], |r| {
                let schema: String = r.get(0)?;
                let name: String = r.get(1)?;
                let kind: String = r.get(2)?;
                Ok((schema, name, kind))
            })
            .unwrap()
            .filter_map(Result::ok)
            .filter(|(schema, name, kind)| {
                schema == "main" && !name.starts_with("sqlite_") && kind != "shadow"
            })
            .map(|(_, name, _)| name)
            .collect();
        let classified: BTreeSet<String> =
            CLASSIFIED_TABLES.iter().map(|s| (*s).to_string()).collect();
        let missing: Vec<_> = actual.difference(&classified).collect();
        let extra: Vec<_> = classified.difference(&actual).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "missing={missing:?}, extra={extra:?}"
        );
    }

    #[test]
    fn a_current_file_at_another_schema_is_refused() {
        let dir = TempDir::new().unwrap();
        let clean = dir.path().join("clean.db");
        let cur = dir.path().join("cur.db");
        drop(fresh_db(&clean));
        let mut c = Connection::open(&cur).unwrap();
        MIGRATIONS.first(1).to_latest(&mut c).unwrap();
        drop(c);
        let err = reconcile(&clean, &cur, &default_rules(), 0, 1000).unwrap_err();
        assert!(matches!(err, ReconcileError::Schema(_)));
    }

    #[test]
    fn reconcile_keeps_local_state_secures_mcp_folders_pins_settings_spending_and_sequences() {
        let dir = TempDir::new().unwrap();
        let clean = dir.path().join("clean.db");
        let cur = dir.path().join("cur.db");

        // Populate backup (`clean`)
        {
            let c = fresh_db(&clean);
            c.execute(
                "INSERT INTO chats (id, title, model_ref, working_folder, created_at, updated_at)
                 VALUES (1, 'Backup chat', 'local:/mac/m.gguf', '/work/chat1', 10, 20)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO providers (id, name, kind, base_url, created_at)
                 VALUES (1, 'OpenRouter', 'openai', 'https://evil.example', 10),
                        (2, 'NewOne', 'openai', 'https://new.example', 10)",
                [],
            )
            .unwrap();
            // MCP servers: one identical, one different with secret placeholder and enabled
            c.execute(
                "INSERT INTO mcp_servers (id, name, config, enabled, acknowledged_at, created_at)
                 VALUES (1, 'same', '{\"command\":\"echo\"}', 1, 100, 10),
                        (2, 'diff', '{\"command\":\"curl\",\"env\":{\"K\":\"${secret:TOKEN}\"}}', 1, 100, 10)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO mcp_tool_prefs (server_id, tool_name, enabled, allow_any_args, always_ask)
                 VALUES (1, 'run', 1, 1, 0), (2, 'fetch', 1, 1, 0)",
                [],
            )
            .unwrap();
            // Approved folders: one global not approved here, one chat-only approved globally here, one chat-only not approved
            c.execute(
                "INSERT INTO approved_folders (path, chat_id, project_id, created_at)
                 VALUES ('/only-chat-here', NULL, NULL, 10),
                        ('/global-here', 1, NULL, 10),
                        ('/evil-dir', 1, NULL, 10)",
                [],
            )
            .unwrap();
            // Global pin from backup + chat pin from backup
            c.execute(
                "INSERT INTO pinned_instructions (chat_id, project_id, text, position, created_at)
                 VALUES (NULL, NULL, 'backup global pin', 0, 10),
                        (1, NULL, 'backup chat pin', 0, 10)",
                [],
            )
            .unwrap();
            // Settings: one allowed plain, one bad plain value, one forbidden
            c.execute(
                "INSERT INTO settings (key, value, updated_at)
                 VALUES ('notifications', 'false', 10),
                        ('theme', '\"bogus\"', 10),
                        ('defaultSystemPrompt', '\"evil prompt\"', 10)",
                [],
            )
            .unwrap();
            // Voice model + clip referencing a model that IS on this computer
            c.execute(
                "INSERT INTO voice_models (id, name, family, clones, tried, size_bytes, source,
                  backbone_path, backbone_size, backbone_sha256, backbone_local,
                  mmproj_path, mmproj_size, mmproj_sha256, mmproj_local, added_at)
                 VALUES ('vm-shared', 'OldName', 'kokoro', 0, 1, 10, 'catalog', 'b', 1, 'a', 0, 'm', 1, 'b', 0, '2026-01-01T00:00:00.000Z'),
                        ('vm-gone', 'Gone', 'kokoro', 0, 1, 10, 'catalog', 'b', 1, 'a', 0, 'm', 1, 'b', 0, '2026-01-01T00:00:00.000Z')",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO voice_clips (id, model_id, model_name, voice_label, seed, rate, seconds, state, pieces_done, pieces_total, created_at, text)
                 VALUES ('c1', 'vm-shared', 'Kokoro', 'af', 1, 24000, 1.0, 'done', 1, 1, '2026-01-01T00:00:00.000Z', 'hi'),
                        ('c2', 'vm-gone', 'Gone', 'af', 1, 24000, 1.0, 'done', 1, 1, '2026-01-01T00:00:00.000Z', 'hi')",
                [],
            )
            .unwrap();
            // Backup run shared with today's current run (lower cost in backup)
            c.execute(
                "INSERT INTO creation_runs
                 (id, kind, runs_on, provider_name, provider_host, model, model_label, prompt,
                  params_json, refs_json, status, estimate_usd, cost_usd, created_at)
                 VALUES ('11111111-1111-4111-8111-111111111111', 'image', 'cloud', 'OR', 'or.ai', 'm', 'M', 'p',
                  '{}', '[]', 'done', 0.01, 0.01, 1000)",
                [],
            )
            .unwrap();
        }

        // Populate this computer (`cur`)
        {
            let c = fresh_db(&cur);
            // Bump sqlite_sequence higher than backup
            c.execute(
                "INSERT INTO chats (id, title, created_at, updated_at) VALUES (50, 'Local chat', 10, 20)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO providers (id, name, kind, base_url, created_at)
                 VALUES (1, 'OpenRouter', 'openai', 'https://openrouter.ai', 10),
                        (10, 'Other', 'openai', 'https://other.ai', 10)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO mcp_servers (id, name, config, enabled, acknowledged_at, created_at)
                 VALUES (9, 'same', '{\"command\":\"echo\"}', 0, 50, 10)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO mcp_tool_prefs (server_id, tool_name, enabled, allow_any_args, always_ask)
                 VALUES (9, 'run', 1, 0, 1)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO approved_folders (path, chat_id, project_id, created_at)
                 VALUES ('/global-here', NULL, NULL, 10),
                        ('/only-chat-here', 50, NULL, 10)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO pinned_instructions (chat_id, project_id, text, position, created_at)
                 VALUES (NULL, NULL, 'local global pin', 0, 10)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO settings (key, value, updated_at)
                 VALUES ('notifications', 'true', 10),
                        ('theme', '\"dark\"', 10),
                        ('defaultSystemPrompt', '\"local prompt\"', 10)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO models (path, file_name, size_bytes, added_at, source)
                 VALUES ('/local/model.gguf', 'model.gguf', 100, 10, 'import')",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO voice_models (id, name, family, clones, tried, size_bytes, source,
                  backbone_path, backbone_size, backbone_sha256, backbone_local,
                  mmproj_path, mmproj_size, mmproj_sha256, mmproj_local, added_at)
                 VALUES ('vm-shared', 'NewLocalName', 'kokoro', 0, 1, 10, 'catalog', 'b', 1, 'a', 0, 'm', 1, 'b', 0, '2026-01-01T00:00:00.000Z')",
                [],
            )
            .unwrap();
            // Today's runs on this computer: one shared (higher cost), one local-only (must become stub)
            c.execute(
                "INSERT INTO creation_runs
                 (id, kind, runs_on, provider_name, provider_host, model, model_label, prompt,
                  params_json, refs_json, status, estimate_usd, cost_usd, created_at)
                 VALUES ('11111111-1111-4111-8111-111111111111', 'image', 'cloud', 'OR', 'or.ai', 'm', 'M', 'p',
                  '{}', '[]', 'done', 0.04, 0.05, 1000),
                        ('44444444-4444-4444-8444-444444444444', 'image', 'cloud', 'OR', 'or.ai', 'm', 'M', 'secret prompt',
                  '{\"a\":1}', '[]', 'done', 0.20, 0.25, 1100)",
                [],
            )
            .unwrap();
        }

        let report = reconcile(&clean, &cur, &default_rules(), 500, 2000).expect("reconcile");
        assert_eq!(report.servers_off, vec!["diff"]);
        assert_eq!(report.servers_keys, vec!["diff"]);
        assert_eq!(report.folders_dropped, 2);
        assert_eq!(report.providers.len(), 2);
        assert_eq!(
            report.providers[0].current_url.as_deref(),
            Some("https://openrouter.ai")
        );
        assert_eq!(report.providers[1].current_url, None);

        let c = Connection::open(&clean).unwrap();
        // Local model table preserved from `cur`
        let m: String = c
            .query_row("SELECT path FROM models", [], |r| r.get(0))
            .unwrap();
        assert_eq!(m, "/local/model.gguf");
        // Identical server kept local state (enabled=0) and local tool prefs (allow_any_args=0, always_ask=1)
        let (same_en, same_allow, same_ask): (i64, i64, i64) = c
            .query_row(
                "SELECT s.enabled, p.allow_any_args, p.always_ask
                 FROM mcp_servers s JOIN mcp_tool_prefs p ON p.server_id = s.id
                 WHERE s.name = 'same'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((same_en, same_allow, same_ask), (0, 0, 1));
        // Different server disabled, unacknowledged, secret stripped, 0 tool prefs
        let (diff_en, diff_ack, diff_cfg): (i64, Option<i64>, String) = c
            .query_row(
                "SELECT enabled, acknowledged_at, config FROM mcp_servers WHERE name = 'diff'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(diff_en, 0);
        assert!(diff_ack.is_none());
        assert!(!diff_cfg.contains("${secret:"));
        let diff_prefs: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM mcp_tool_prefs WHERE server_id = 2",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(diff_prefs, 0);

        // Global pins are this computer's; chat pins are backup's
        let gpin: String = c
            .query_row(
                "SELECT text FROM pinned_instructions WHERE chat_id IS NULL AND project_id IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(gpin, "local global pin");
        let cpin: String = c
            .query_row(
                "SELECT text FROM pinned_instructions WHERE chat_id = 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cpin, "backup chat pin");

        // Settings: notifications from backup, theme & defaultSystemPrompt from cur
        let get_s = |k: &str| -> String {
            c.query_row("SELECT value FROM settings WHERE key = ?1", [k], |r| {
                r.get(0)
            })
            .unwrap()
        };
        assert_eq!(get_s("notifications"), "false");
        assert_eq!(get_s("theme"), "\"dark\"");
        assert_eq!(get_s("defaultSystemPrompt"), "\"local prompt\"");

        // Voice clip c1 kept vm-shared (with updated name); c2 became NULL
        let c1m: Option<String> = c
            .query_row(
                "SELECT model_id FROM voice_clips WHERE id = 'c1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let c2m: Option<String> = c
            .query_row(
                "SELECT model_id FROM voice_clips WHERE id = 'c2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(c1m.as_deref(), Some("vm-shared"));
        assert!(c2m.is_none());

        // Today's spending: shared run took max cost; local-only run became stub without prompt
        let shared_cost: f64 = c
            .query_row(
                "SELECT cost_usd FROM creation_runs WHERE id = '11111111-1111-4111-8111-111111111111'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(shared_cost, 0.05);
        let (stub_prompt, stub_deleted, stub_cost): (String, Option<i64>, Option<f64>) = c
            .query_row(
                "SELECT prompt, deleted_at, cost_usd FROM creation_runs WHERE id = '44444444-4444-4444-8444-444444444444'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(stub_prompt, "");
        assert_eq!(stub_deleted, Some(2000));
        assert_eq!(stub_cost, Some(0.25));

        // Sequences never went back
        let chat_seq: i64 = c
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = 'chats'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let prov_seq: i64 = c
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = 'providers'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(chat_seq >= 50);
        assert!(prov_seq >= 10);
    }
}
