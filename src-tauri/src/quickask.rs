//! Quick ask floating window lifecycle (0.7.0 C15.2a): lazy creation through
//! [`crate::windows::build_lazy_window`], show/focus, hide, and global-shortcut toggle.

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

/// What the box starts with now: [`QUICKASK_OPENED_EVENT`] tells it each time it opens, and a
/// box that was still loading then asks for it (`quickask_opened_state`).
pub async fn opened_state(app: &AppHandle) -> QuickAskOpenedPayload {
    let Some(state) = app.try_state::<AppState>() else {
        return QuickAskOpenedPayload {
            include_copied: false,
            model_ready: false,
            model_name: None,
        };
    };
    let include_copied = state
        .store
        .get_setting::<bool>(QUICKASK_INCLUDE_COPIED_SETTING)
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
    let status = state.runtime.status();
    QuickAskOpenedPayload {
        include_copied,
        model_ready: matches!(status.state, crate::dto::RuntimeStateDto::Ready),
        model_name: status.model_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        }),
    }
}

/// Shows, centers, and focuses the Quick ask floating box, sending its current defaults.
pub async fn show(app: &AppHandle) -> AppResult<()> {
    let win = ensure_window(app)?;
    let _ = win.center();
    let _ = win.show();
    let _ = win.set_focus();

    let opened = opened_state(app).await;
    let _ = app.emit_to(QUICKASK_WINDOW, QUICKASK_OPENED_EVENT, opened);
    Ok(())
}

/// Hides the Quick ask window if it exists.
pub fn hide(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(QUICKASK_WINDOW) {
        let _ = win.hide();
    }
}

/// What the shortcut does to a box that is `visible` and `focused` now.
#[derive(Debug, PartialEq, Eq)]
enum Toggle {
    Hide,
    /// Only the keyboard moves to it: opening it anew would clear the answer in it.
    Focus,
    Open,
}

fn toggle_action(visible: bool, focused: bool) -> Toggle {
    match (visible, focused) {
        (true, true) => Toggle::Hide,
        (true, false) => Toggle::Focus,
        (false, _) => Toggle::Open,
    }
}

/// Hides the box if it is currently visible and focused, focuses it if it is only visible and
/// opens it otherwise.
pub async fn toggle(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(QUICKASK_WINDOW) {
        let visible = win.is_visible().unwrap_or(false);
        let focused = win.is_focused().unwrap_or(false);
        match toggle_action(visible, focused) {
            Toggle::Hide => {
                let _ = win.hide();
                return;
            }
            Toggle::Focus => {
                let _ = win.set_focus();
                return;
            }
            Toggle::Open => {}
        }
    }
    if let Err(err) = show(app).await {
        tracing::warn!("quick ask could not open: {err:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_only_focuses_a_box_that_is_open_behind_something() {
        assert_eq!(toggle_action(true, true), Toggle::Hide);
        assert_eq!(toggle_action(true, false), Toggle::Focus);
        assert_eq!(toggle_action(false, false), Toggle::Open);
        // A hidden window that still says it has the keyboard.
        assert_eq!(toggle_action(false, true), Toggle::Open);
    }

    /// "Copy code" and "Copy table" in an answer write the clipboard; the box itself still reads
    /// it only through `quickask_peek` and `quickask_ask`.
    #[test]
    fn the_box_may_write_the_clipboard_and_not_read_it() {
        let caps: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/quickask.json")).unwrap();
        let clipboard: Vec<&str> = caps["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().or(p["identifier"].as_str()).unwrap())
            .filter(|p| p.starts_with("clipboard-manager:"))
            .collect();
        assert_eq!(clipboard, ["clipboard-manager:allow-write-text"]);
    }

    /// "Open in browser" on a link in an answer needs the command and the addresses it may
    /// open: http(s), mailto and tel, and no file or folder.
    #[test]
    fn the_box_may_open_web_links_and_nothing_else() {
        let caps: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/quickask.json")).unwrap();
        let opener: Vec<&serde_json::Value> = caps["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p.to_string().contains("opener:"))
            .collect();
        assert_eq!(
            opener,
            ["opener:allow-open-url", "opener:allow-default-urls"]
        );
    }

    /// What src/quickask/QuickAsk.tsx reads from the event and from `quickask_opened_state`.
    #[test]
    fn the_opened_state_has_the_shape_the_box_reads() {
        let v = serde_json::to_value(QuickAskOpenedPayload {
            include_copied: true,
            model_ready: false,
            model_name: None,
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({ "includeCopied": true, "modelReady": false, "modelName": null })
        );
    }
}
