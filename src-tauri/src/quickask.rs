//! Quick ask floating window lifecycle (0.7.0 C15.2a): lazy creation through
//! [`crate::windows::build_webview_window`], show/focus, hide, and global-shortcut toggle.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::error::AppResult;
use crate::state::AppState;

/// Window label declared in `tauri.conf.json` and `capabilities/quickask.json`.
pub const QUICKASK_WINDOW: &str = "quickask";

/// Emitted to `quickask` every time the floating box opens.
pub const QUICKASK_OPENED_EVENT: &str = "quickask-opened";

/// Emitted to `main` when the user clicks "Continue in chat" inside Quick ask.
pub const OPEN_CHAT_EVENT: &str = "open-chat";

/// Settings key for the Quick ask global shortcut (absent = off by default).
pub const QUICKASK_HOTKEY_SETTING: &str = "quickAskHotkey";

/// Settings key for the "Include what I copied" default (false by default).
pub const QUICKASK_INCLUDE_COPIED_SETTING: &str = "quickAskIncludeCopied";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAskOpenedPayload {
    pub include_copied: bool,
    pub model_ready: bool,
    pub model_name: Option<String>,
}

fn ensure_window(app: &AppHandle) -> AppResult<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(QUICKASK_WINDOW) {
        return Ok(existing);
    }
    crate::windows::build_lazy_window(app, QUICKASK_WINDOW)
}

/// Shows, centers, and focuses the Quick ask floating box, sending its current defaults.
pub async fn show(app: &AppHandle) -> AppResult<()> {
    let win = ensure_window(app)?;
    let _ = win.center();
    let _ = win.show();
    let _ = win.set_focus();

    let (include_copied, model_ready, model_name) = if let Some(state) = app.try_state::<AppState>()
    {
        let include = state
            .store
            .get_setting::<bool>(QUICKASK_INCLUDE_COPIED_SETTING)
            .await
            .ok()
            .flatten()
            .unwrap_or(false);
        let status = state.runtime.status();
        let ready = matches!(status.state, crate::dto::RuntimeStateDto::Ready);
        let name = status.model_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        });
        (include, ready, name)
    } else {
        (false, false, None)
    };

    let _ = app.emit_to(
        QUICKASK_WINDOW,
        QUICKASK_OPENED_EVENT,
        QuickAskOpenedPayload {
            include_copied,
            model_ready,
            model_name,
        },
    );
    Ok(())
}

/// Hides the Quick ask window if it exists.
pub fn hide(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(QUICKASK_WINDOW) {
        let _ = win.hide();
    }
}

/// Hides the box if it is currently visible and focused; otherwise shows and focuses it.
pub async fn toggle(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(QUICKASK_WINDOW) {
        let visible = win.is_visible().unwrap_or(false);
        let focused = win.is_focused().unwrap_or(false);
        if visible && focused {
            let _ = win.hide();
            return;
        }
    }
    if let Err(err) = show(app).await {
        tracing::warn!("quick ask could not open: {err:?}");
    }
}
