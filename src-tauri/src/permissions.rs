//! Approved folders and the audit log (ARCHITECTURE.md 9.3 Files, 13.4, 13.5, 13.7).
//!
//! Folders are added through a native folder picker opened from Rust, so a path is
//! never taken from the webview; approving a home folder or a drive root asks again.
//! The audit log is read-only here; it is exported through a native save dialog.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderDto {
    pub id: i64,
    pub path: String,
    /// `None` = approved for every chat (or for a project when `project_id` is set).
    pub chat_id: Option<i64>,
    /// [0.6.5 C3.3a] Set when this folder is approved for a project.
    pub project_id: Option<i64>,
    /// [0.6.5 C3.3a] Project display name for Settings → Permissions.
    pub project_name: Option<String>,
}

#[tauri::command]
pub async fn list_approved_folders(
    state: State<'_, AppState>,
    chat_id: Option<i64>,
) -> AppResult<Vec<FolderDto>> {
    let project_names: std::collections::HashMap<i64, String> = state
        .store
        .list_projects()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.id.0, p.name))
        .collect();
    let rows = match chat_id {
        Some(id) => {
            state
                .store
                .approved_folders_for_chat(store::ChatId(id))
                .await?
        }
        None => {
            // Settings → Permissions lists every-chat rows and project rows, never chat rows.
            state
                .store
                .list_approved_folders()
                .await?
                .into_iter()
                .filter(|f| f.chat_id.is_none())
                .collect()
        }
    };
    Ok(rows
        .into_iter()
        .map(|f| {
            let pid = f.project_id.map(|p| p.0);
            let pname = pid.and_then(|id| project_names.get(&id).cloned());
            FolderDto {
                id: f.id.0,
                path: f.path,
                chat_id: f.chat_id.map(|c| c.0),
                project_id: pid,
                project_name: pname,
            }
        })
        .collect())
}

/// Whether `path` is a home folder or a drive / volume root.
pub(crate) fn is_broad(app: &AppHandle, path: &Path) -> bool {
    let home = app
        .path()
        .home_dir()
        .ok()
        .and_then(|h| dunce::canonicalize(h).ok());
    let p = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let is_root = p.parent().is_none()
        || p.parent()
            .is_some_and(|parent| parent.as_os_str().is_empty());
    let is_users_dir = p.file_name().is_some_and(|n| {
        let n = n.to_string_lossy().to_ascii_lowercase();
        n == "users" || n == "home"
    }) && p.parent().is_some_and(|pp| pp.parent().is_none());
    is_root
        || is_users_dir
        || home.as_deref() == Some(p.as_path())
        || is_mounted_drive(&p, home.as_deref())
}

/// Whether `path` (canonical) is the root of a drive that is mounted inside the one file
/// tree of macOS and Linux (`/Volumes/Backup`, `/media/me/Backup`): it is on another
/// device than its parent. A folder inside the home folder is no drive, whatever holds it.
#[cfg(unix)]
fn is_mounted_drive(path: &Path, home: Option<&Path>) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(parent) = path.parent() else {
        return false;
    };
    // macOS keeps /Applications, /Users and the like on another volume than /.
    if home.is_some_and(|h| path.starts_with(h))
        || (cfg!(target_os = "macos") && parent.parent().is_none())
    {
        return false;
    }
    match (std::fs::metadata(path), std::fs::metadata(parent)) {
        (Ok(own), Ok(above)) => own.dev() != above.dev(),
        _ => false,
    }
}

/// A drive on Windows is its own root (`E:\`).
#[cfg(not(unix))]
fn is_mounted_drive(_path: &Path, _home: Option<&Path>) -> bool {
    false
}

/// The app's own folders, as Tauri resolves them on this OS.
struct AppDirs {
    local_data: Option<PathBuf>,
    data: Option<PathBuf>,
    /// Logs, diagnostics reports and MCP server logs. On macOS this is
    /// ~/Library/Logs/<id>, outside the data folders; elsewhere it is inside local data.
    logs: Option<PathBuf>,
    install: Option<PathBuf>,
    /// Where the system keeps saved keys (0.0.5): the app's keys are in the system
    /// keychain, and its files are never reached by a tool, in Full access neither.
    key_stores: Vec<PathBuf>,
}

impl AppDirs {
    fn forbidden(self) -> Vec<PathBuf> {
        // On macOS the program sits in `<name>.app/Contents/MacOS`: the whole bundle is the
        // install folder (its resources and signature are part of the program).
        let install = self.install.map(|i| app_bundle(&i).unwrap_or(i));
        [self.local_data, self.data, self.logs, install]
            .into_iter()
            .flatten()
            .chain(self.key_stores)
            .collect()
    }
}

/// The `.app` bundle a program folder is part of, if any.
fn app_bundle(install: &Path) -> Option<PathBuf> {
    install
        .ancestors()
        .find(|a| a.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
        .map(Path::to_path_buf)
}

/// The folders where the system keeps saved keys and what unlocks them.
fn key_stores(app: &AppHandle) -> Vec<PathBuf> {
    let home = app.path().home_dir().ok();
    if cfg!(target_os = "macos") {
        home.map(|h| vec![h.join("Library").join("Keychains")])
            .unwrap_or_default()
    } else if cfg!(windows) {
        let mut out = Vec::new();
        for base in [app.path().data_dir().ok(), app.path().local_data_dir().ok()]
            .into_iter()
            .flatten()
        {
            for name in ["Credentials", "Vault", "Protect"] {
                out.push(base.join("Microsoft").join(name));
            }
        }
        out
    } else {
        home.map(|h| vec![h.join(".local").join("share").join("keyrings")])
            .unwrap_or_default()
    }
}

fn forbidden_folders(app: &AppHandle) -> Vec<PathBuf> {
    AppDirs {
        local_data: app.path().app_local_data_dir().ok(),
        data: app.path().app_data_dir().ok(),
        logs: app.path().app_log_dir().ok(),
        install: std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf)),
        key_stores: key_stores(app),
    }
    .forbidden()
    .into_iter()
    // Debug builds only: the HARNESS_REVERSE_ROOT folder of a fake rea pack (item5 WP9a).
    .chain(reverse::layout::extra_forbidden())
    // Linux: rea's temporary folder for Ghidra under XDG_RUNTIME_DIR (outside local data).
    .chain(
        app.path()
            .app_local_data_dir()
            .ok()
            .and_then(|d| reverse::layout::run_tmp_forbidden(&d)),
    )
    // [0.6.5 E3.3] Benchmark verification parent under the system temporary folder.
    .chain(std::iter::once(
        crate::evals::workspace::private_parent_dir(),
    ))
    .collect()
}

/// Whether approving `path` would let tools reach `forbidden`: it is inside it, or holds it.
pub(crate) fn overlaps(path: &Path, forbidden: &Path) -> bool {
    path.starts_with(forbidden) || forbidden.starts_with(path)
}

/// The folders tools may never reach (13.4 step 1): app data, logs, install folder, browser
/// profile.
pub fn forbidden_for_tools(app: &AppHandle) -> Vec<String> {
    forbidden_folders(app)
        .into_iter()
        .map(|p| p.display().to_string())
        .collect()
}

/// `\\nas\team` for `\\?\UNC\nas\team`, the form in which Windows reports a resolved folder on a
/// share: what is stored and shown is the address the user knows. The path sandbox reads both
/// as the same place. Any other path stays as it is.
fn plain_share(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\UNC\")) {
        Some(rest) => PathBuf::from(format!(r"\\{rest}")),
        None => path,
    }
}

/// [0.6.5 C3.3a] Shared native folder picker + forbidden/broad checks used by both
/// `approve_folder` and `projects::approve_project_folder`.
pub(crate) async fn pick_approvable_folder(app: &AppHandle) -> AppResult<Option<PathBuf>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Approve a folder")
        .pick_folder(move |p| {
            let _ = tx.send(p);
        });
    let Some(picked) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let path = dunce::canonicalize(&path).unwrap_or(path);
    // The app's own folders can never be approved.
    for f in forbidden_folders(app) {
        let f = dunce::canonicalize(&f).unwrap_or(f);
        if overlaps(&path, &f) {
            return Err(AppError::bad_request(
                "That folder contains the app's own data or program files, which tools can never reach. Pick a different folder.",
            ));
        }
    }
    let broad = is_broad(app, &path);
    let path = plain_share(path);
    if broad {
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog()
            .message(format!(
                "{} is your whole home folder or a drive. Tools will be able to read, and with your approval change, everything in it.\n\nApprove it anyway?",
                path.display()
            ))
            .title("Approve a broad folder?")
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom("Approve".into(), "Cancel".into()))
            .show(move |ok| {
                let _ = tx.send(ok);
            });
        if !rx.await.unwrap_or(false) {
            return Ok(None);
        }
    }
    Ok(Some(path))
}

/// Opens a folder picker and approves the chosen folder, globally or for one chat.
#[tauri::command]
pub async fn approve_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: Option<i64>,
) -> AppResult<Option<FolderDto>> {
    let Some(path) = pick_approvable_folder(&app).await? else {
        return Ok(None);
    };
    let id = state
        .store
        .add_approved_folder(path.display().to_string(), chat_id.map(store::ChatId))
        .await?;
    tracing::info!(
        folder_id = id.0,
        global = chat_id.is_none(),
        "folder approved"
    );
    Ok(Some(FolderDto {
        id: id.0,
        path: path.display().to_string(),
        chat_id,
        project_id: None,
        project_name: None,
    }))
}

/// Sets the chat's working folder, which relative paths resolve against (ARCHITECTURE.md
/// 9.3). `None` goes back to the default, the first approved folder. Only a folder
/// approved for this chat, globally or for the chat itself, can be chosen.
#[tauri::command]
pub async fn set_chat_working_folder(
    state: State<'_, AppState>,
    chat_id: i64,
    path: Option<String>,
) -> AppResult<()> {
    set_working_folder(&state.store, store::ChatId(chat_id), path).await
}

async fn set_working_folder(
    store: &store::Store,
    chat: store::ChatId,
    path: Option<String>,
) -> AppResult<()> {
    if let Some(p) = &path {
        let approved = store.approved_folders_for_chat(chat).await?;
        if !approved.iter().any(|f| &f.path == p) {
            return Err(AppError::bad_request(
                "Only a folder approved for this chat can be its working folder.",
            ));
        }
    }
    store
        .update_chat(
            chat,
            store::ChatPatch {
                working_folder: Some(path),
                ..Default::default()
            },
        )
        .await?;
    Ok(())
}

#[tauri::command]
pub async fn remove_approved_folder(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    remove_approved_folder_inner(&state.store, store::FolderId(id)).await
}

pub(crate) async fn remove_approved_folder_inner(
    store: &store::Store,
    id: store::FolderId,
) -> AppResult<()> {
    // [0.6.5 C3.3a] A project's folder must be removed through `remove_project_folder` so
    // `projects.folder` and chat working folders stay consistent.
    if let Some(row) = store
        .list_approved_folders()
        .await?
        .into_iter()
        .find(|f| f.id == id)
        && row.project_id.is_some()
    {
        return Err(AppError::bad_request(
            "This folder belongs to a project. Remove it from the project's settings instead.",
        ));
    }
    store.remove_approved_folder(id).await?;
    Ok(())
}

// ---- Audit log ------------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFilter {
    pub chat_id: Option<i64>,
    pub tool: Option<String>,
    pub decision: Option<String>,
    pub since: Option<i64>,
    pub limit: Option<u32>,
}

fn query(f: &AuditFilter) -> AppResult<store::AuditQuery> {
    let decision = match f.decision.as_deref().filter(|d| !d.is_empty()) {
        Some(d) => Some(
            d.parse::<store::AuditDecision>()
                .map_err(|_| AppError::bad_request("Unknown decision filter."))?,
        ),
        None => None,
    };
    Ok(store::AuditQuery {
        chat_id: f.chat_id.map(store::ChatId),
        server: None,
        tool: f.tool.clone().filter(|t| !t.is_empty()),
        decision,
        since: f.since,
        until: None,
        limit: f.limit.unwrap_or(500).min(10_000),
    })
}

/// The query of an export: every row the filter matches, however many.
fn export_query(f: &AuditFilter) -> AppResult<store::AuditQuery> {
    // 0 means no limit.
    Ok(store::AuditQuery {
        limit: 0,
        ..query(f)?
    })
}

#[tauri::command]
pub async fn list_audit(
    state: State<'_, AppState>,
    filter: AuditFilter,
) -> AppResult<Vec<store::AuditRow>> {
    Ok(state.store.list_audit(query(&filter)?).await?)
}

/// Exports the filtered audit log as JSON Lines or CSV through a native save dialog.
#[tauri::command]
pub async fn export_audit(
    app: AppHandle,
    state: State<'_, AppState>,
    filter: AuditFilter,
    format: String,
) -> AppResult<Option<String>> {
    let q = export_query(&filter)?;
    let (body, ext) = match format.as_str() {
        "csv" => (state.store.export_audit_csv(q).await?, "csv"),
        _ => (state.store.export_audit_jsonl(q).await?, "jsonl"),
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Export the audit log")
        .set_file_name(format!("audit-log.{ext}"))
        .add_filter(ext.to_uppercase(), &[ext])
        .save_file(move |p| {
            let _ = tx.send(p);
        });
    let Some(dest) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let dest = dest
        .into_path()
        .map_err(|e| AppError::internal(e.to_string()))?;
    tokio::fs::write(&dest, body).await.map_err(|e| {
        AppError::new(
            "export_failed",
            "The audit log could not be saved.",
            "Pick another folder.",
            e.to_string(),
        )
    })?;
    Ok(Some(dest.display().to_string()))
}

/// Settings key for audit log retention in days (`None` = keep forever; 30, 90, or 365).
pub const AUDIT_KEEP_DAYS: &str = "auditKeepDays";

const ALLOWED_AUDIT_KEEP_DAYS: &[u32] = &[30, 90, 365];
const MS_PER_DAY: i64 = 86_400_000;

/// Validates the user's audit retention choice (`None` = forever, or 30/90/365 days).
pub(crate) fn validate_audit_keep_days(days: Option<u32>) -> AppResult<Option<u32>> {
    match days {
        None => Ok(None),
        Some(d) if ALLOWED_AUDIT_KEEP_DAYS.contains(&d) => Ok(Some(d)),
        Some(_) => Err(AppError::bad_request(
            "Audit log retention must be forever, 30, 90, or 365 days.",
        )),
    }
}

/// Prunes audit rows older than the configured retention period, if any.
pub(crate) async fn prune_audit_by_setting(store: &store::Store) -> AppResult<u64> {
    let keep: Option<u32> = store.get_setting(AUDIT_KEEP_DAYS).await?.flatten();
    let Some(days) = keep.filter(|d| ALLOWED_AUDIT_KEEP_DAYS.contains(d)) else {
        return Ok(0);
    };
    let cutoff = jiff::Timestamp::now()
        .as_millisecond()
        .saturating_sub(i64::from(days) * MS_PER_DAY);
    Ok(store.prune_audit_older_than(cutoff).await?)
}

/// Starts the background audit retention task: prunes at startup and once every 24 hours.
pub fn start_audit_retention_task(store: store::Store) {
    tauri::async_runtime::spawn(async move {
        if let Err(err) = prune_audit_by_setting(&store).await {
            tracing::warn!("audit retention prune failed: {err:?}");
        }
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(24 * 60 * 60));
        interval.tick().await;
        loop {
            interval.tick().await;
            if let Err(err) = prune_audit_by_setting(&store).await {
                tracing::warn!("daily audit retention prune failed: {err:?}");
            }
        }
    });
}

/// Returns the saved audit retention limit in days (`None` means keep forever).
#[tauri::command]
pub async fn get_audit_keep_days(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Option<u32>> {
    crate::commands::only_main_window(window.label())?;
    let keep: Option<u32> = state.store.get_setting(AUDIT_KEEP_DAYS).await?.flatten();
    Ok(keep.filter(|d| ALLOWED_AUDIT_KEEP_DAYS.contains(d)))
}

/// Updates the audit retention limit (`None` = forever, or 30, 90, 365 days) and prunes immediately.
#[tauri::command]
pub async fn set_audit_keep_days(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    days: Option<u32>,
) -> AppResult<Option<u32>> {
    crate::commands::only_main_window(window.label())?;
    let valid = validate_audit_keep_days(days)?;
    state.store.set_setting(AUDIT_KEEP_DAYS, &valid).await?;
    let _ = prune_audit_by_setting(&state.store).await?;
    Ok(valid)
}

/// Permanently erases all rows from the audit log at the user's explicit request (0.7.0 E2.6).
#[tauri::command]
pub async fn erase_audit_history(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<u64> {
    crate::commands::only_main_window(window.label())?;
    Ok(state.store.erase_audit_history().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn working_folder(store: &store::Store, chat: store::ChatId) -> Option<String> {
        store.get_chat(chat).await.unwrap().unwrap().working_folder
    }

    /// ARCHITECTURE.md 9.3: a chat's working folder can only be a folder approved for
    /// that chat, globally or for the chat itself.
    #[tokio::test]
    async fn the_working_folder_must_be_approved_for_the_chat() {
        let store = store::Store::open_in_memory().unwrap();
        let new_chat = || store::NewChat {
            title: "t".into(),
            model_ref: None,
            system_prompt: None,
        };
        let a = store.create_chat(new_chat()).await.unwrap();
        let b = store.create_chat(new_chat()).await.unwrap();
        store
            .add_approved_folder("/work/global".into(), None)
            .await
            .unwrap();
        store
            .add_approved_folder("/work/a".into(), Some(a))
            .await
            .unwrap();
        store
            .add_approved_folder("/work/b".into(), Some(b))
            .await
            .unwrap();

        set_working_folder(&store, a, Some("/work/global".into()))
            .await
            .unwrap();
        assert_eq!(
            working_folder(&store, a).await.as_deref(),
            Some("/work/global")
        );
        set_working_folder(&store, a, Some("/work/a".into()))
            .await
            .unwrap();
        assert_eq!(working_folder(&store, a).await.as_deref(), Some("/work/a"));

        // Another chat's folder, an unapproved folder, one inside an approved folder and
        // an empty path are refused, and the stored folder stays as it was.
        for refused in ["/work/b", "/elsewhere", "/work/a/sub", "/work/a/../b", ""] {
            let err = set_working_folder(&store, a, Some(refused.into()))
                .await
                .expect_err(refused);
            assert_eq!(err.code, "bad_request", "{refused}");
            assert_eq!(
                working_folder(&store, a).await.as_deref(),
                Some("/work/a"),
                "{refused} changed the working folder"
            );
        }

        // None goes back to the default (the first approved folder).
        set_working_folder(&store, a, None).await.unwrap();
        assert_eq!(working_folder(&store, a).await, None);
        // A chat that does not exist is an error.
        assert!(
            set_working_folder(&store, store::ChatId(999), None)
                .await
                .is_err()
        );
    }

    #[test]
    fn a_folder_on_a_share_is_kept_by_its_usual_address() {
        for (canonical, kept) in [
            (r"\\?\UNC\nas\team", r"\\nas\team"),
            (r"\\?\UNC\nas\team\a b", r"\\nas\team\a b"),
            (r"\\nas\team", r"\\nas\team"),
            (r"\\?\C:\very\long", r"\\?\C:\very\long"),
            (r"C:\work", r"C:\work"),
            ("/home/me/work", "/home/me/work"),
        ] {
            assert_eq!(plain_share(PathBuf::from(canonical)), PathBuf::from(kept));
        }
    }

    /// The list in Settings is capped; an export has every row.
    #[test]
    fn an_export_has_no_row_limit() {
        let filter = AuditFilter {
            tool: Some("read_file".into()),
            limit: Some(1_000_000),
            ..AuditFilter::default()
        };
        assert_eq!(query(&filter).unwrap().limit, 10_000);
        let export = export_query(&filter).unwrap();
        assert_eq!(export.limit, 0);
        assert_eq!(export.tool.as_deref(), Some("read_file"));
        let wrong = AuditFilter {
            decision: Some("nonsense".into()),
            ..AuditFilter::default()
        };
        assert!(export_query(&wrong).is_err());
    }

    /// A drive mounted in the file tree is as broad as `E:\` on Windows; a folder on the
    /// same drive as its parent, and anything inside the home folder, is not.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_mounted_drive_is_a_drive_root() {
        assert!(is_mounted_drive(Path::new("/proc"), None));
        assert!(!is_mounted_drive(Path::new("/proc/self"), None));
        assert!(!is_mounted_drive(
            Path::new("/proc"),
            Some(Path::new("/proc"))
        ));
        assert!(!is_mounted_drive(Path::new("/"), None));
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        assert!(!is_mounted_drive(&sub, None));
        assert!(!is_mounted_drive(&dir.path().join("missing"), None));
    }

    /// macOS keeps logs in ~/Library/Logs/<id>, outside the data folders: tools never
    /// reach them, and ~/Library/Logs itself cannot be approved.
    #[test]
    fn the_log_folder_is_forbidden() {
        let home = Path::new("/Users/me");
        let logs = home.join("Library/Logs/app.harness");
        let forbidden = AppDirs {
            local_data: Some(home.join("Library/Application Support/app.harness")),
            data: Some(home.join("Library/Application Support/app.harness")),
            logs: Some(logs.clone()),
            install: Some(PathBuf::from("/Applications/harnessUI.app/Contents/MacOS")),
            key_stores: vec![home.join("Library/Keychains")],
        }
        .forbidden();
        assert!(forbidden.contains(&logs));
        let refused = |p: &Path| forbidden.iter().any(|f| overlaps(p, f));
        // The whole bundle, not only the folder the program is in (0.0.5).
        assert!(refused(&PathBuf::from(
            "/Applications/harnessUI.app/Contents/Resources"
        )));
        assert!(refused(&PathBuf::from(
            "/Applications/harnessUI.app/Contents/Info.plist"
        )));
        assert!(!refused(&PathBuf::from("/Applications/Other.app")));
        // The system's key stores.
        assert!(refused(&home.join("Library/Keychains/login.keychain-db")));
        assert!(refused(&home.join("Library/Logs")));
        assert!(refused(&logs.join("harness.2026-11-10.log")));
        assert!(refused(&home.join("Library")));
        assert!(!refused(&home.join("Library/Logs/OtherApp")));
        assert!(!refused(&home.join("Documents")));
    }
}
