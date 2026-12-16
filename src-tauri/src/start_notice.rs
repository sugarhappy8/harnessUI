//! 0.6.5 A1.5a / A1.7: notices that survive a restart (database recovery from a copy,
//! starting fresh, backup restore report, restore failure) plus runtime database-problem
//! reporting.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::error::AppResult;
use crate::logging::{CrashMarker, PreviousCrash};

const NOTICES_FILE: &str = "start-notices.json";
const MAX_SHORTLIST_NAMES: usize = 3;
const MAX_NAME_CHARS: usize = 60;

/// Up to three cleaned names and the count of any remaining ones.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Shortlist {
    pub names: Vec<String>,
    pub more: u32,
}

impl Shortlist {
    /// Builds a shortlist from arbitrary names, stripping control characters, cutting each
    /// to 60 characters, keeping at most 3, and counting the rest.
    pub fn from_names<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut kept = Vec::new();
        let mut more = 0u32;
        for raw in names {
            let cleaned = clean_notice_name(raw.as_ref());
            if cleaned.is_empty() {
                continue;
            }
            if kept.len() < MAX_SHORTLIST_NAMES {
                kept.push(cleaned);
            } else {
                more = more.saturating_add(1);
            }
        }
        Self { names: kept, more }
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.more == 0
    }
}

/// One remote provider whose address is new on this computer after a restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceLine {
    pub name: String,
    pub address: String,
}

/// Why a pending restore could not finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RestoreFailedWhy {
    Keychain,
    Incomplete,
    Unreadable,
    Partial,
}

/// One notice persisted across a restart in `<data>/start-notices.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StartNotice {
    #[serde(rename_all = "camelCase")]
    FromCopy {
        copy_date: String,
        damaged_name: String,
    },
    #[serde(rename_all = "camelCase")]
    Fresh { damaged_name: String },
    #[serde(rename_all = "camelCase")]
    FromBackup {
        backup_date: String,
        new_services: Vec<ServiceLine>,
        new_services_more: u32,
        servers_off: Shortlist,
        servers_keys: Shortlist,
        keys_cleared: Shortlist,
        folders_dropped: u32,
        paths_cleared: u32,
        kept_existing: u32,
        not_placed: u32,
    },
    #[serde(rename_all = "camelCase")]
    RestoreFailed { why: RestoreFailedWhy },
}

/// Managed flag set when a daily copy discovers damage in `app.db` while the app is running.
#[derive(Default)]
pub struct DbProblem(AtomicBool);

impl DbProblem {
    pub fn mark(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Strips control characters and cuts to 60 characters for display in a notice.
pub fn clean_notice_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_NAME_CHARS)
        .collect()
}

fn notices_path(data_dir: &Path) -> PathBuf {
    data_dir.join(NOTICES_FILE)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", uuid::Uuid::new_v4()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        use std::io::Write as _;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Appends `notice` to `<data>/start-notices.json` atomically unless an equal notice is
/// already present.
pub fn add_notice(data_dir: &Path, notice: StartNotice) -> std::io::Result<()> {
    let path = notices_path(data_dir);
    let mut list = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<Vec<StartNotice>>(&bytes).unwrap_or_default(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    if !list.contains(&notice) {
        list.push(notice);
    }
    let json = serde_json::to_vec(&list).map_err(std::io::Error::other)?;
    write_atomic(&path, &json)
}

/// Reads and removes `<data>/start-notices.json`. A corrupt file is removed and logged
/// without showing any notice.
pub fn take_notices(data_dir: &Path) -> Vec<StartNotice> {
    let path = notices_path(data_dir);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            tracing::warn!(error = %e, "could not read start-notices.json");
            let _ = std::fs::remove_file(&path);
            return Vec::new();
        }
    };
    let _ = std::fs::remove_file(&path);
    match serde_json::from_slice::<Vec<StartNotice>>(&bytes) {
        Ok(list) => list,
        Err(e) => {
            tracing::warn!(error = %e, "start-notices.json could not be parsed; ignoring");
            Vec::new()
        }
    }
}

/// Marks the runtime database-problem flag and notifies the main window.
pub fn report_db_problem(app: &AppHandle) {
    if let Some(flag) = app.try_state::<DbProblem>() {
        flag.mark();
    }
    let _ = app.emit_to(crate::MAIN_WINDOW, "db-problem", ());
}

/// Answer to `take_start_notices`, fetched once when the main window opens.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartNoticesDto {
    pub crashed: Option<CrashMarker>,
    pub notices: Vec<StartNotice>,
    pub db_problem: bool,
}

#[tauri::command]
pub async fn take_start_notices(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> AppResult<StartNoticesDto> {
    crate::commands::only_main_window(window.label())?;
    let crashed = app
        .try_state::<PreviousCrash>()
        .and_then(|c| c.take());
    let notices = match app.path().app_local_data_dir() {
        Ok(dir) => take_notices(&dir),
        Err(_) => Vec::new(),
    };
    let db_problem = app
        .try_state::<DbProblem>()
        .is_some_and(|flag| flag.is_set());
    Ok(StartNoticesDto {
        crashed,
        notices,
        db_problem,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn notices_are_read_once() {
        let dir = TempDir::new().expect("dir");
        let n = StartNotice::Fresh {
            damaged_name: "app.db.damaged-20261216-120000".into(),
        };
        add_notice(dir.path(), n.clone()).expect("add");
        assert_eq!(take_notices(dir.path()), vec![n]);
        assert!(take_notices(dir.path()).is_empty());
    }

    #[test]
    fn two_notices_are_both_kept() {
        let dir = TempDir::new().expect("dir");
        let a = StartNotice::FromCopy {
            copy_date: "2026-12-15".into(),
            damaged_name: "app.db.damaged-1".into(),
        };
        let b = StartNotice::RestoreFailed {
            why: RestoreFailedWhy::Incomplete,
        };
        add_notice(dir.path(), a.clone()).expect("a");
        add_notice(dir.path(), b.clone()).expect("b");
        assert_eq!(take_notices(dir.path()), vec![a, b]);
    }

    #[test]
    fn an_equal_notice_is_kept_once() {
        let dir = TempDir::new().expect("dir");
        let a = StartNotice::Fresh {
            damaged_name: "app.db.damaged-1".into(),
        };
        add_notice(dir.path(), a.clone()).expect("first");
        add_notice(dir.path(), a.clone()).expect("second");
        assert_eq!(take_notices(dir.path()), vec![a]);
    }

    #[test]
    fn a_broken_notice_file_is_removed_without_a_notice() {
        let dir = TempDir::new().expect("dir");
        let path = notices_path(dir.path());
        std::fs::write(&path, b"{not json").expect("write");
        assert!(take_notices(dir.path()).is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn the_restored_notice_round_trips_with_every_field() {
        let dir = TempDir::new().expect("dir");
        let notice = StartNotice::FromBackup {
            backup_date: "2026-12-10".into(),
            new_services: vec![ServiceLine {
                name: "OpenAI".into(),
                address: "https://api.openai.com".into(),
            }],
            new_services_more: 2,
            servers_off: Shortlist::from_names(["alpha", "beta", "gamma", "delta"]),
            servers_keys: Shortlist::from_names(["s1"]),
            keys_cleared: Shortlist::from_names(["p1", "p2"]),
            folders_dropped: 3,
            paths_cleared: 4,
            kept_existing: 5,
            not_placed: 1,
        };
        add_notice(dir.path(), notice.clone()).expect("add");
        let got = take_notices(dir.path());
        assert_eq!(got, vec![notice]);
    }

    #[test]
    fn take_start_notices_is_for_the_main_window_only() {
        assert!(crate::commands::only_main_window("overlay").is_err());
        assert!(crate::commands::only_main_window("indicator").is_err());
        assert!(crate::commands::only_main_window(crate::MAIN_WINDOW).is_ok());
    }
}
