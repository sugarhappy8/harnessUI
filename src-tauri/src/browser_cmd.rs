//! The browser tool in the app (ARCHITECTURE.md 9.3 "Browser", 13.3, D8): settings, the
//! approval cards for held navigations, start-up registration and shutdown, and the
//! one-click download of the agent's own browser on a Mac that has none.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use async_trait::async_trait;
use runtime::packs::PackError;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Setting key for [`BrowserSettings`].
const SETTINGS: &str = "browserSettings";

/// The user's browser settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSettings {
    /// A browser executable chosen in Settings, tried first.
    #[serde(default)]
    pub path: Option<String>,
    /// Use a loopback debugging port instead of a pipe (for sites that refuse automated
    /// browsers; leaves an unauthenticated local port open while the browser runs).
    #[serde(default)]
    pub loopback_port: bool,
    /// Let pages load from private networks (routers, NAS, intranet).
    #[serde(default)]
    pub allow_private_networks: bool,
    /// Sites in strict mode: background data sends are held like form submissions.
    #[serde(default)]
    pub strict_sites: Vec<String>,
}

/// The browser server, kept to reconfigure and shut it down.
pub struct BrowserHandle(pub Arc<browser::BrowserServer>);

/// The same server, for code that has no window state at hand (the chat's tool list).
static SERVER: OnceLock<Arc<browser::BrowserServer>> = OnceLock::new();

/// The download of the agent's own browser that is running, if one is (one at a time).
static DOWNLOAD: Mutex<Option<CancellationToken>> = Mutex::new(None);

/// Event: progress of the agent browser download ([`AgentBrowserProgress`]).
const PROGRESS_EVENT: &str = "agent-browser-progress";

/// Why the browser tools cannot work right now (no browser was found), if they cannot.
/// The tool list marks them unavailable with this reason.
pub fn unavailable_reason() -> Option<String> {
    SERVER.get()?.availability().err().map(|e| e.message)
}

/// The agent browser's profile folder (never the user's own profile).
pub fn profile_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("browser-profile"))
}

/// Where the agent's own browser is downloaded to: beside its profile, in the app's
/// local data folder (which no tool can reach, 13.4).
pub fn own_browser_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("agent-browser"))
}

fn config_from(app: &AppHandle, s: &BrowserSettings) -> browser::BrowserConfig {
    let mut c = browser::BrowserConfig::new(
        profile_dir(app).unwrap_or_else(|| PathBuf::from("browser-profile")),
    );
    c.browser_path = s.path.as_ref().map(PathBuf::from);
    c.own_browser_dir = own_browser_dir(app);
    c.connection = if s.loopback_port {
        browser::ConnectionMode::LoopbackPort
    } else {
        browser::ConnectionMode::Pipe
    };
    c.allow_private_networks = s.allow_private_networks;
    c.strict_sites = s.strict_sites.clone();
    c
}

/// Held navigations become always-ask cards in the chat (13.3, "Approvals raised during a
/// call"); Deny, Stop and the timeout fail the request.
struct AppNavigationApprover {
    app: AppHandle,
}

#[async_trait]
impl browser::NavigationApprover for AppNavigationApprover {
    async fn approve(
        &self,
        chat_id: i64,
        request: browser::HeldNavigation,
        cancel: CancellationToken,
    ) -> bool {
        // [0.0.4 allow all] In Allow all a page moving its tab to another site during a
        // call is let through while nothing untrusted has entered the turn. Every other
        // held request, a submission above all, still gets its card (`approvals.rs`).
        if crate::approvals::release_held_navigation(&self.app, chat_id, &request).await {
            return true;
        }
        let tool = request
            .during_tool
            .clone()
            .unwrap_or_else(|| "browser_navigate".into());
        crate::turns::ask_during_call(
            &self.app,
            crate::turns::DuringCall {
                chat_id,
                server: "browser".into(),
                tool,
                summary: request.summary.clone(),
                preview: request.preview.clone(),
            },
            cancel,
            // The browser's own approval timeout fires `cancel` first.
            std::time::Duration::from_secs(3600),
        )
        .await
    }
}

/// Creates the browser server from the saved settings (it starts a browser on first use).
pub async fn build(app: &AppHandle, store: &store::Store) -> Arc<browser::BrowserServer> {
    if let Ok(data_dir) = app.path().app_local_data_dir() {
        let _ = tauri::async_runtime::spawn_blocking(move || cleanup_clearing_profiles(&data_dir))
            .await;
    }
    let settings: BrowserSettings = store
        .get_setting(SETTINGS)
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let server = Arc::new(browser::BrowserServer::new(
        config_from(app, &settings),
        Arc::new(AppNavigationApprover { app: app.clone() }),
    ));
    let _ = SERVER.set(server.clone());
    server
}

/// The agent's own browser, for Settings → Browser.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OwnBrowserStatus {
    /// True where the download is offered (macOS with a pinned build for this processor).
    /// The page shows the download only when this is true; it never looks at the OS.
    pub offered: bool,
    /// "notInstalled", "partial", "downloading" or "installed".
    pub state: String,
    /// The installed version, when installed.
    pub version: Option<String>,
    /// The version a download would install.
    pub pinned_version: String,
    /// Size of the download in bytes (0 when none is offered).
    pub download_bytes: u64,
    /// Bytes already on disk from a stopped download.
    pub bytes_done: u64,
    /// True when the browser in use is this one.
    pub in_use: bool,
}

/// Pure: the status from what is on disk and what is running.
fn own_status(
    offered: Option<&browser::own::BrowserBuild>,
    pinned_version: &str,
    on_disk: &browser::own::OwnState,
    downloading: bool,
    in_use: bool,
) -> OwnBrowserStatus {
    use browser::own::OwnState;
    let (state, version, bytes_done) = match on_disk {
        OwnState::Installed(b) => ("installed", Some(b.version.clone()), 0),
        _ if downloading => ("downloading", None, 0),
        OwnState::Partial { bytes } => ("partial", None, *bytes),
        OwnState::NotInstalled => ("notInstalled", None, 0),
    };
    OwnBrowserStatus {
        offered: offered.is_some(),
        state: state.to_string(),
        version,
        pinned_version: pinned_version.to_string(),
        download_bytes: offered.map(|b| b.file.size).unwrap_or(0),
        bytes_done,
        in_use,
    }
}

fn downloading() -> bool {
    DOWNLOAD.lock().map(|d| d.is_some()).unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserStatus {
    pub settings: BrowserSettings,
    /// The browser that would be used, if any.
    pub found: Option<String>,
    /// Its name ("Google Chrome", "Brave", "The agent's own browser (Chrome for Testing)").
    pub kind: Option<String>,
    /// Why there is none (message and next step).
    pub unavailable: Option<String>,
    pub running: bool,
    /// The browser the app can download for the agent.
    pub own: OwnBrowserStatus,
}

#[tauri::command]
pub async fn browser_status(
    app: AppHandle,
    state: State<'_, AppState>,
    handle: State<'_, BrowserHandle>,
) -> AppResult<BrowserStatus> {
    let settings: BrowserSettings = state.store.get_setting(SETTINGS).await?.unwrap_or_default();
    let availability = handle.0.availability();
    let in_use = availability
        .as_ref()
        .is_ok_and(|f| f.kind == browser::BrowserKind::Own);
    let (found, kind, unavailable) = match availability {
        Ok(f) => (
            Some(f.path.display().to_string()),
            Some(f.kind.label().to_string()),
            None,
        ),
        Err(e) => (None, None, Some(format!("{} {}", e.message, e.next_step))),
    };
    let offered = browser::own::offered_build();
    let on_disk = match own_browser_dir(&app) {
        Some(root) => {
            tauri::async_runtime::spawn_blocking(move || browser::own::state(&root, offered))
                .await
                .map_err(AppError::internal)?
        }
        None => browser::own::OwnState::NotInstalled,
    };
    Ok(BrowserStatus {
        settings,
        found,
        kind,
        unavailable,
        running: handle.0.is_running().await,
        own: own_status(
            offered,
            &browser::own::embedded().chrome_for_testing.version,
            &on_disk,
            downloading(),
            in_use,
        ),
    })
}

/// Progress of the agent browser download, sent to the main window.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentBrowserProgress {
    pub done: u64,
    pub total: u64,
    /// True once the download is verified and is being unpacked.
    pub unpacking: bool,
    pub finished: bool,
    pub error: Option<AppError>,
}

fn download_error(e: &PackError) -> AppError {
    match e {
        PackError::ChecksumMismatch { .. } | PackError::SizeMismatch { .. } => AppError::new(
            "checksum_mismatch",
            "The downloaded browser does not match its pinned checksum, so it was not installed.",
            "Try again. If it keeps failing, install Google Chrome or Microsoft Edge instead.",
            e.to_string(),
        ),
        PackError::Network { .. } => AppError::new(
            "network",
            "The browser download was interrupted.",
            "Check your connection and try again; it continues where it stopped.",
            e.to_string(),
        ),
        PackError::DiskFull => AppError::new(
            "disk_full",
            "The disk is full.",
            "Free about 600 MB and try again.",
            e.to_string(),
        ),
        PackError::BlockedHost(_) => AppError::new(
            "blocked_host",
            "The download was redirected to a host the app does not trust.",
            "Install Google Chrome or Microsoft Edge instead, and report this.",
            e.to_string(),
        ),
        _ => AppError::new(
            "agent_browser_failed",
            "The browser could not be installed.",
            "Try again, or install Google Chrome or Microsoft Edge instead.",
            e.to_string(),
        ),
    }
}

/// Tells the main window that what the browser tools can do has changed (the Tools panel
/// re-reads its list on this event).
fn tools_changed(app: &AppHandle) {
    let _ = app.emit_to(crate::MAIN_WINDOW, "mcp-changed", "browser");
}

/// After a download has installed `keep`: removes the older builds of the agent's browser that
/// it replaces, unless a browser is running now (`browser::own::remove_older` does nothing
/// then, and leaves them for the next update or *Remove*). Best effort: a build that cannot be
/// removed never fails the download.
async fn remove_older_builds(app: &AppHandle, root: &Path, keep: &str) {
    let running = match app.try_state::<BrowserHandle>() {
        Some(handle) => handle.0.is_running().await,
        None => false,
    };
    let (root, keep) = (root.to_path_buf(), keep.to_string());
    let removed = tauri::async_runtime::spawn_blocking(move || {
        browser::own::remove_older(&root, &keep, running)
    })
    .await
    .unwrap_or(0);
    if removed > 0 {
        tracing::info!(removed, "older builds of the agent's browser were removed");
    }
}

/// Starts the download of the agent's own browser (macOS only). Returns at once; progress
/// arrives as `agent-browser-progress` events. A second call while one runs does nothing. It
/// also downloads the build this app comes with when an older one is installed (Settings →
/// Browser, *Download the new version*); once that build is installed, the older ones are
/// removed unless a browser is running.
#[tauri::command]
pub async fn download_agent_browser(app: AppHandle) -> AppResult<()> {
    let Some(build) = browser::own::offered_build() else {
        return Err(AppError::bad_request(
            "A browser download is not offered on this computer. Install Google Chrome or Microsoft Edge instead.",
        ));
    };
    let root = own_browser_dir(&app)
        .ok_or_else(|| AppError::internal("the app's data folder could not be found"))?;
    let token = CancellationToken::new();
    {
        let mut slot = DOWNLOAD.lock().map_err(AppError::internal)?;
        if slot.is_some() {
            return Ok(());
        }
        *slot = Some(token.clone());
    }
    tauri::async_runtime::spawn(async move {
        let emit = |p: AgentBrowserProgress| {
            let _ = app.emit_to(crate::MAIN_WINDOW, PROGRESS_EVENT, p);
        };
        let last = Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
        let progress = |p: browser::own::OwnProgress| {
            let Ok(mut t) = last.lock() else { return };
            if t.elapsed() < std::time::Duration::from_millis(300) && !p.unpacking {
                return;
            }
            *t = std::time::Instant::now();
            emit(AgentBrowserProgress {
                done: p.done,
                total: p.total,
                unpacking: p.unpacking,
                finished: false,
                error: None,
            });
        };
        let result =
            browser::own::install(browser::own::embedded(), build, &root, &token, &progress).await;
        // The slot stays taken while the older builds go, so Remove cannot run beside it.
        if let Ok(found) = &result {
            remove_older_builds(&app, &root, &found.version).await;
        }
        if let Ok(mut slot) = DOWNLOAD.lock() {
            *slot = None;
        }
        let error = match &result {
            Ok(_) | Err(PackError::Cancelled) => None,
            Err(e) => {
                tracing::warn!("the agent browser download failed: {e}");
                Some(download_error(e))
            }
        };
        if result.is_ok() {
            tools_changed(&app);
        }
        emit(AgentBrowserProgress {
            done: 0,
            total: build.file.size,
            unpacking: false,
            finished: true,
            error,
        });
    });
    Ok(())
}

/// Stops the download; what is already downloaded is kept for the next attempt.
#[tauri::command]
pub async fn cancel_agent_browser_download() -> AppResult<()> {
    if let Ok(slot) = DOWNLOAD.lock()
        && let Some(token) = slot.as_ref()
    {
        token.cancel();
    }
    Ok(())
}

/// Deletes the agent's own browser and any partial download. Its profile (cookies and
/// logins of the agent's browser) is kept.
#[tauri::command]
pub async fn remove_agent_browser(
    app: AppHandle,
    handle: State<'_, BrowserHandle>,
) -> AppResult<()> {
    if downloading() {
        return Err(AppError::bad_request(
            "The browser is still downloading. Stop the download first.",
        ));
    }
    let Some(root) = own_browser_dir(&app) else {
        return Ok(());
    };
    // Close the browser first if it is the one being deleted.
    if handle
        .0
        .availability()
        .is_ok_and(|f| f.kind == browser::BrowserKind::Own)
    {
        handle.0.shutdown().await;
    }
    browser::own::remove(&root)
        .await
        .map_err(|e| download_error(&e))?;
    tools_changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn set_browser_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    handle: State<'_, BrowserHandle>,
    mut settings: BrowserSettings,
) -> AppResult<()> {
    settings.strict_sites = strict_sites(&settings.strict_sites)?;
    // The path is only ever set through the native picker below.
    let saved: BrowserSettings = state.store.get_setting(SETTINGS).await?.unwrap_or_default();
    settings.path = saved.path;
    state.store.set_setting(SETTINGS, &settings).await?;
    handle.0.reconfigure(config_from(&app, &settings)).await;
    Ok(())
}

/// The sites the user typed, as the origins the browser compares with. One without a scheme
/// (`bank.example`) means https. One that cannot be read is an error: a site the user wants
/// guarded is never left out without a word.
fn strict_sites(typed: &[String]) -> AppResult<Vec<String>> {
    typed
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|site| {
            let full = if site.contains("://") {
                site.to_owned()
            } else {
                format!("https://{site}")
            };
            url::Url::parse(&full)
                .ok()
                .filter(|u| matches!(u.scheme(), "http" | "https"))
                .and_then(|u| policy::sanitize::origin(&u))
                .ok_or_else(|| {
                    AppError::bad_request(format!(
                        "\"{}\" is not a website address. Write it like https://bank.example.",
                        policy::sanitize::visible(site)
                    ))
                })
        })
        .collect()
}

/// Picks a browser executable in a native dialog (or clears the choice).
#[tauri::command]
pub async fn choose_browser_path(
    app: AppHandle,
    state: State<'_, AppState>,
    handle: State<'_, BrowserHandle>,
    clear: bool,
) -> AppResult<Option<String>> {
    let picked = if clear {
        None
    } else {
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog()
            .file()
            .set_title("Choose Chrome, Edge, Brave, Vivaldi or Chromium")
            .pick_file(move |p| {
                let _ = tx.send(p);
            });
        let Some(picked) = rx.await.ok().flatten() else {
            let saved: Option<BrowserSettings> = state.store.get_setting(SETTINGS).await?;
            return Ok(saved.and_then(|s| s.path));
        };
        let path = picked
            .into_path()
            .map_err(|e| AppError::internal(e.to_string()))?;
        // What runs may be another path (the program inside a Mac app, the target of a
        // link): the pick is kept as it is and looked up again at each start.
        if browser::find_browser(Some(&path), None).is_err() {
            return Err(AppError::bad_request(
                "That file could not be used as a browser. Choose Chrome, Edge, Brave, Vivaldi or Chromium.",
            ));
        }
        Some(path.display().to_string())
    };
    // Read after the dialog: the other settings may have changed while it was open.
    let mut settings: BrowserSettings =
        state.store.get_setting(SETTINGS).await?.unwrap_or_default();
    settings.path = picked;
    state.store.set_setting(SETTINGS, &settings).await?;
    handle.0.reconfigure(config_from(&app, &settings)).await;
    tools_changed(&app);
    Ok(settings.path)
}

/// Name of the saved browser profile folder inside the app's local data directory.
const PROFILE_DIR_NAME: &str = "browser-profile";
/// Prefix of temporary renamed profile folders being cleared (cleaned up on startup too).
const CLEARING_PREFIX: &str = "browser-profile.clearing-";

/// [0.6.0 E4.2] Turns "Keep sign-ins for this chat" on or off, persisting the chat's
/// choice and updating the running browser server immediately for the next browser step.
#[tauri::command]
pub async fn set_chat_browser_keep_signins(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    handle: State<'_, BrowserHandle>,
    chat_id: store::ChatId,
    keep: bool,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    crate::mcp_cmd::change_chat_prefs(&state, chat_id, |prefs| {
        prefs.browser_keep_signins = keep;
    })
    .await?;
    handle.0.set_keep_signins(chat_id.0, keep);
    Ok(())
}

/// [0.6.0 E4.2] Stops the agent's browser if it is running, waits for the process to exit,
/// renames `browser-profile` to `browser-profile.clearing-<time>` inside the app's local
/// data folder, and removes it. Refuses symbolic links and anything outside the app's own
/// profile folder.
#[tauri::command]
pub async fn clear_browser_signins(
    window: tauri::WebviewWindow,
    app: AppHandle,
    handle: State<'_, BrowserHandle>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    // Stop the running browser first and wait for it to exit so Windows does not hold
    // open file locks inside the profile directory.
    handle.0.shutdown().await;
    let data_dir = app.path().app_local_data_dir().map_err(|e| {
        AppError::internal(format!("the app's data folder could not be found: {e}"))
    })?;
    tauri::async_runtime::spawn_blocking(move || clear_profile_folder(&data_dir))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::bad_request)?;
    Ok(())
}

/// Removes a directory tree without following symbolic links, retrying after clearing
/// read-only flags if needed (Windows).
fn remove_dir_tree(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => {
            make_tree_writable(path);
            match std::fs::remove_dir_all(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
    }
}

fn make_tree_writable(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            make_tree_writable(&path);
            continue;
        }
        #[cfg(windows)]
        if let Ok(meta) = entry.metadata() {
            let mut perms = meta.permissions();
            if perms.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perms.set_readonly(false);
                let _ = std::fs::set_permissions(&path, perms);
            }
        }
        #[cfg(not(windows))]
        let _ = path;
    }
}

/// Checks through the shared path sandbox (`policy::path::PathSandbox`) that `target` is a
/// real directory directly inside `data_dir` with expected name predicate `name_ok`, and is
/// not a symbolic link.
fn verify_own_subdir(
    data_dir: &Path,
    target: &Path,
    name_ok: impl Fn(&str) -> bool,
) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(target)
        .map_err(|e| format!("could not inspect the browser profile folder: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("The browser profile folder is a symbolic link, so it was not cleared.".into());
    }
    if !meta.is_dir() {
        return Err("The browser profile path is not a folder, so it was not cleared.".into());
    }
    let data_str = data_dir
        .to_str()
        .ok_or_else(|| "the app data path is not valid UTF-8".to_string())?;
    let target_str = target
        .to_str()
        .ok_or_else(|| "the browser profile path is not valid UTF-8".to_string())?;
    let (sandbox, _) = policy::path::PathSandbox::new(
        policy::path::Flavor::native(),
        &[data_str.to_string()],
        &[],
        &policy::path::RealFs,
        &policy::path::volume_case,
    );
    let checked = sandbox
        .check(target_str, None, &policy::path::RealFs)
        .map_err(|e| format!("the browser profile path failed safety checks: {e}"))?;
    if checked.was_symlink {
        return Err("The browser profile folder is a symbolic link, so it was not cleared.".into());
    }
    let Some(root) = sandbox.roots().get(checked.root) else {
        return Err("The path is not the app's own browser profile folder.".into());
    };
    let canon_parent = PathBuf::from(root.canonical.to_string());
    let canon_target = PathBuf::from(&checked.canonical);
    let ok_name = canon_target
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(name_ok);
    if !ok_name || canon_target.parent() != Some(canon_parent.as_path()) {
        return Err("The path is not the app's own browser profile folder.".into());
    }
    Ok(())
}

/// Renames `<data_dir>/browser-profile` to `<data_dir>/browser-profile.clearing-<time>` and
/// removes it. Leaves everything else in `data_dir` untouched, and never follows symlinks.
pub(crate) fn clear_profile_folder(data_dir: &Path) -> Result<(), String> {
    let profile = data_dir.join(PROFILE_DIR_NAME);
    match std::fs::symlink_metadata(&profile) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("could not inspect the browser profile folder: {e}")),
        Ok(_) => {}
    }
    verify_own_subdir(data_dir, &profile, |n| n == PROFILE_DIR_NAME)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let clearing = data_dir.join(format!("{CLEARING_PREFIX}{ts}-{}", std::process::id()));
    std::fs::rename(&profile, &clearing)
        .map_err(|e| format!("could not move the browser profile folder aside: {e}"))?;
    remove_dir_tree(&clearing)
        .map_err(|e| format!("could not remove the browser profile folder: {e}"))?;
    Ok(())
}

/// Start-up sweep: removes any leftover `browser-profile.clearing-*` directories inside
/// `data_dir` (for example after a crash halfway through clearing). Never follows symlinks.
pub(crate) fn cleanup_clearing_profiles(data_dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !name_str.starts_with(CLEARING_PREFIX) {
            continue;
        }
        let path = entry.path();
        if verify_own_subdir(data_dir, &path, |n| n.starts_with(CLEARING_PREFIX)).is_ok()
            && remove_dir_tree(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use browser::own::{BrowserBuild, InstalledBrowser, OwnState};

    fn build() -> BrowserBuild {
        browser::own::embedded()
            .build_for("macos-aarch64")
            .expect("pinned build")
            .clone()
    }

    fn installed() -> OwnState {
        OwnState::Installed(InstalledBrowser {
            version: "1.2.3.4".into(),
            exe: PathBuf::from("/x/1.2.3.4/app"),
            dir: PathBuf::from("/x/1.2.3.4"),
        })
    }

    #[test]
    fn a_strict_site_may_be_typed_without_its_scheme() {
        let read = |sites: &[&str]| {
            strict_sites(&sites.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
        };
        assert_eq!(
            read(&[
                "bank.example",
                " ",
                "bank.example:8443/login",
                "localhost:3000",
                "http://intranet.example/x",
                "https://Mail.Example",
            ])
            .unwrap(),
            [
                "https://bank.example",
                "https://bank.example:8443",
                "https://localhost:3000",
                "http://intranet.example",
                "https://mail.example",
            ]
        );
        for bad in ["ftp://files.example", "https://", "bank example"] {
            let err = read(&["bank.example", bad]).unwrap_err();
            assert!(err.message.contains(bad), "{}", err.message);
        }
    }

    /// The picker takes whatever the browser can be started from, and changes the path in
    /// the settings as they are once the dialog has closed.
    #[test]
    fn a_picked_browser_is_checked_by_whether_it_can_be_started() {
        // A Windows checkout may have CRLF line ends.
        let source = include_str!("browser_cmd.rs").replace("\r\n", "\n");
        let body = source
            .split_once("pub async fn choose_browser_path(")
            .unwrap()
            .1;
        let body = body.split_once("\n}\n").unwrap().0;
        assert!(body.contains("browser::find_browser(Some(&path), None).is_err()"));
        let read = body.rfind("get_setting(SETTINGS)").unwrap();
        let asked = body.find("rx.await").unwrap();
        assert!(asked < read && read < body.find("settings.path = picked").unwrap());
    }

    #[test]
    fn own_browser_status_follows_disk_and_download() {
        let b = build();
        let s = own_status(Some(&b), "9.9", &OwnState::NotInstalled, false, false);
        assert!(s.offered);
        assert_eq!(s.state, "notInstalled");
        assert_eq!(s.download_bytes, b.file.size);
        assert_eq!(s.pinned_version, "9.9");
        assert_eq!(s.version, None);

        let s = own_status(
            Some(&b),
            "9.9",
            &OwnState::Partial { bytes: 7 },
            false,
            false,
        );
        assert_eq!((s.state.as_str(), s.bytes_done), ("partial", 7));
        let s = own_status(
            Some(&b),
            "9.9",
            &OwnState::Partial { bytes: 7 },
            true,
            false,
        );
        assert_eq!(s.state, "downloading");
        let s = own_status(Some(&b), "9.9", &OwnState::NotInstalled, true, false);
        assert_eq!(s.state, "downloading");

        let s = own_status(Some(&b), "9.9", &installed(), false, true);
        assert_eq!(s.state, "installed");
        assert_eq!(s.version.as_deref(), Some("1.2.3.4"));
        assert!(s.in_use);
    }

    /// Where no download is offered (Windows, Linux) the page gets `offered: false` and a
    /// zero size, and an installed build is still reported so it can be removed.
    #[test]
    fn no_offer_means_no_download_but_an_installed_build_still_shows() {
        let s = own_status(None, "9.9", &OwnState::NotInstalled, false, false);
        assert!(!s.offered);
        assert_eq!(s.download_bytes, 0);
        assert_eq!(s.state, "notInstalled");
        let s = own_status(None, "9.9", &installed(), false, false);
        assert_eq!(s.state, "installed");
        assert!(!s.offered);
    }

    #[test]
    fn the_status_is_camel_case_for_the_page() {
        let v = serde_json::to_value(own_status(
            Some(&build()),
            "9.9",
            &OwnState::NotInstalled,
            false,
            false,
        ))
        .unwrap();
        for key in [
            "offered",
            "state",
            "version",
            "pinnedVersion",
            "downloadBytes",
            "bytesDone",
            "inUse",
        ] {
            assert!(v.get(key).is_some(), "{key} missing from {v}");
        }
    }

    /// The page relies on this: while a newer build downloads over an older one, the status
    /// still says "installed" with the older version (the download's progress comes as events),
    /// so the line about the old browser stays up and its button turns into "Downloading…".
    #[test]
    fn an_older_build_stays_installed_while_the_new_one_downloads() {
        let b = build();
        let s = own_status(Some(&b), "157.0.8103.50", &installed(), true, true);
        assert_eq!(s.state, "installed");
        assert_eq!(s.version.as_deref(), Some("1.2.3.4"));
        assert_eq!(s.pinned_version, "157.0.8103.50");
        assert!(
            s.offered,
            "the download is still on offer for the page's button"
        );
    }

    #[test]
    fn download_errors_say_what_to_do() {
        let e = download_error(&PackError::ChecksumMismatch { file: "x".into() });
        assert_eq!(e.code, "checksum_mismatch");
        assert!(e.message.contains("was not installed"));
        let e = download_error(&PackError::BlockedHost("evil.example".into()));
        assert_eq!(e.code, "blocked_host");
        let e = download_error(&PackError::Archive {
            file: "x".into(),
            message: "the link \"a\" points outside the archive".into(),
        });
        assert_eq!(e.code, "agent_browser_failed");
    }

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "harnessui-browser-cmd-test-{}-{}-{n}",
                label,
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn clearing_removes_only_the_profile_folder() {
        let root = TempDir::new("clear");
        let profile = root.path().join(PROFILE_DIR_NAME);
        std::fs::create_dir_all(profile.join("Default")).unwrap();
        std::fs::write(profile.join("Default/Cookies"), b"secret").unwrap();
        // Sibling app files must stay untouched.
        std::fs::write(root.path().join("app.db"), b"keep-db").unwrap();
        let sibling_dir = root.path().join("agent-browser");
        std::fs::create_dir_all(&sibling_dir).unwrap();
        std::fs::write(sibling_dir.join("chrome"), b"keep-bin").unwrap();

        clear_profile_folder(root.path()).unwrap();

        assert!(!profile.exists(), "browser-profile must be gone");
        let leftovers: Vec<_> = std::fs::read_dir(root.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(CLEARING_PREFIX))
            .collect();
        assert!(leftovers.is_empty(), "clearing folder must be gone too");
        assert_eq!(
            std::fs::read(root.path().join("app.db")).unwrap(),
            b"keep-db"
        );
        assert_eq!(
            std::fs::read(sibling_dir.join("chrome")).unwrap(),
            b"keep-bin"
        );
        // Clearing when already absent is a no-op.
        clear_profile_folder(root.path()).unwrap();
    }

    #[test]
    fn a_leftover_clearing_folder_is_removed_at_start() {
        let root = TempDir::new("leftover");
        let leftover = root.path().join("browser-profile.clearing-1700000000");
        std::fs::create_dir_all(&leftover).unwrap();
        std::fs::write(leftover.join("Cookies"), b"old").unwrap();
        let live_profile = root.path().join(PROFILE_DIR_NAME);
        std::fs::create_dir_all(&live_profile).unwrap();
        std::fs::write(live_profile.join("Cookies"), b"live").unwrap();
        std::fs::write(root.path().join("keep.txt"), b"ok").unwrap();

        let removed = cleanup_clearing_profiles(root.path());
        assert_eq!(removed, 1);
        assert!(!leftover.exists());
        assert!(live_profile.join("Cookies").exists());
        assert!(root.path().join("keep.txt").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_profile_folder_is_not_followed() {
        let root = TempDir::new("symlink-root");
        let outside = TempDir::new("symlink-out");
        let precious = outside.path().join("important.txt");
        std::fs::write(&precious, b"do not delete").unwrap();

        let link = root.path().join(PROFILE_DIR_NAME);
        std::os::unix::fs::symlink(outside.path(), &link).unwrap();
        let err = clear_profile_folder(root.path()).unwrap_err();
        assert!(err.contains("symbolic link"), "{err}");
        assert!(precious.exists(), "symlink target must never be deleted");

        // Startup cleanup must also refuse a symlinked clearing folder.
        let clearing_link = root.path().join("browser-profile.clearing-999");
        std::os::unix::fs::symlink(outside.path(), &clearing_link).unwrap();
        assert_eq!(cleanup_clearing_profiles(root.path()), 0);
        assert!(
            precious.exists(),
            "clearing symlink target must never be deleted"
        );
    }
}
