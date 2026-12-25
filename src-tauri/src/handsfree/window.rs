//! Floating top-center Hands Free pill window lifecycle.
//!
//! Lazily created through [`crate::windows::build_webview_window`] so it receives the exact
//! same navigation confinement, pop-up denial, WebView2 arguments, and proxy routing as every
//! other window in the app.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use super::{
    HANDSFREE_OPENED_EVENT, HANDSFREE_WINDOW, HandsFreeManager, HandsFreeMode, HandsFreeStatusDto,
};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const PILL_WIDTH: f64 = 660.0;
pub const PILL_COMPACT_HEIGHT: f64 = 84.0;
pub const PILL_EXPANDED_HEIGHT: f64 = 240.0;
const TOP_MARGIN: f64 = 18.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandsFreeOpenedPayload {
    pub status: HandsFreeStatusDto,
}

fn ensure_window(app: &AppHandle) -> AppResult<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(HANDSFREE_WINDOW) {
        return Ok(existing);
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == HANDSFREE_WINDOW)
        .cloned()
        .ok_or_else(|| AppError::internal("handsfree window missing from tauri.conf.json"))?;
    let product_name = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| "harnessUI".to_string());
    let proxy_port = app
        .try_state::<crate::webview_net::WebviewNet>()
        .and_then(|n| n.port());
    #[cfg(windows)]
    let win_args = {
        #[cfg(debug_assertions)]
        let smoke_port = std::env::var(crate::WINDOWS_SMOKE_CDP_PORT_ENV).ok();
        #[cfg(not(debug_assertions))]
        let smoke_port: Option<String> = None;
        crate::webview2_args_with_smoke_port(
            proxy_port,
            smoke_port.as_deref(),
            cfg!(debug_assertions),
        )
    };
    let win = crate::windows::build_webview_window(
        app,
        &config,
        &product_name,
        proxy_port,
        #[cfg(windows)]
        &win_args,
    )
    .map_err(|e| AppError::internal(format!("could not create hands free window: {e}")))?;

    #[cfg(target_os = "macos")]
    if let Ok(ptr) = win.ns_window() {
        let addr = ptr as usize;
        let _ = app.run_on_main_thread(move || {
            // SAFETY: the window is one of this app's live NSWindows.
            if let Err(e) =
                unsafe { computer::set_overlay_window_behavior(addr as *mut std::ffi::c_void) }
            {
                tracing::warn!("handsfree window behaviour: {e}");
            }
        });
    }

    Ok(win)
}

fn position_top_center(win: &WebviewWindow, height: f64) {
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let pos = *m.position();
        let size = *m.size();
        let w = (PILL_WIDTH * scale).round() as u32;
        let h = (height * scale).round() as u32;
        let x = pos.x + (size.width.saturating_sub(w) / 2) as i32;
        let y = pos.y + (TOP_MARGIN * scale).round() as i32;
        let _ = win.set_size(PhysicalSize::new(w, h));
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

/// Resizes the pill window height smoothly without drifting away from top-center.
pub fn resize_height(app: &AppHandle, height: f64) {
    let Some(win) = app.get_webview_window(HANDSFREE_WINDOW) else {
        return;
    };
    let clamped = height.clamp(PILL_COMPACT_HEIGHT, 320.0);
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let w = (PILL_WIDTH * scale).round() as u32;
        let h = (clamped * scale).round() as u32;
        let _ = win.set_size(PhysicalSize::new(w, h));
    }
}

/// Opens, positions at top-center, and focuses the Hands Free floating pill.
pub async fn show(
    app: &AppHandle,
    mode_override: Option<HandsFreeMode>,
) -> AppResult<HandsFreeStatusDto> {
    let win = ensure_window(app)?;
    let (model_name, supports_vision) = current_vision_readiness(app);
    let computer_available = app
        .try_state::<crate::computer_cmd::ComputerHandle>()
        .is_some_and(|c| c.0.is_some());

    let saved_settings = if let Some(state) = app.try_state::<AppState>() {
        state
            .store
            .get_setting::<super::HandsFreeSettingsDto>(super::HANDSFREE_SETTINGS_SETTING)
            .await
            .ok()
            .flatten()
    } else {
        None
    };

    let status = if let Some(mgr) = app.try_state::<HandsFreeManager>() {
        let mut s = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.status.model_name = model_name;
        s.status.supports_vision = supports_vision;
        s.status.computer_available = computer_available;
        if let Some(m) = mode_override {
            s.status.mode = m;
        }
        if let Some(saved) = saved_settings {
            if mode_override.is_none()
                && !matches!(
                    s.status.phase,
                    super::HandsFreePhase::Thinking
                        | super::HandsFreePhase::Acting
                        | super::HandsFreePhase::Guiding
                        | super::HandsFreePhase::Confirming
                        | super::HandsFreePhase::Paused
                )
            {
                s.status.mode = saved.default_mode;
                s.status.speed = saved.speed;
            }
            s.status.speak_status = saved.speak_status;
        }
        s.status.clone()
    } else {
        HandsFreeStatusDto::default()
    };

    let initial_h = if !status.supports_vision
        || status.pending_confirmation.is_some()
        || status.error.is_some()
    {
        PILL_EXPANDED_HEIGHT
    } else {
        PILL_COMPACT_HEIGHT + 36.0
    };
    position_top_center(&win, initial_h);
    let _ = win.show();
    let _ = win.set_focus();

    let _ = app.emit_to(
        HANDSFREE_WINDOW,
        HANDSFREE_OPENED_EVENT,
        HandsFreeOpenedPayload {
            status: status.clone(),
        },
    );
    super::emit_state(app, &status);
    Ok(status)
}

/// Hides the Hands Free floating pill.
pub fn hide(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(HANDSFREE_WINDOW) {
        let _ = win.hide();
    }
}

/// Toggles the Hands Free floating pill from the global shortcut.
pub async fn toggle(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(HANDSFREE_WINDOW) {
        let visible = win.is_visible().unwrap_or(false);
        let focused = win.is_focused().unwrap_or(false);
        if visible && focused {
            hide(app);
            return;
        }
    }
    if let Err(err) = show(app, None).await {
        tracing::warn!("hands free could not open: {err:?}");
    }
}

/// Reads the currently loaded local model's name and vision flag.
pub fn current_vision_readiness(app: &AppHandle) -> (Option<String>, bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return (None, false);
    };
    let rt = state.runtime.status();
    if !matches!(rt.state, crate::dto::RuntimeStateDto::Ready) {
        return (None, false);
    }
    let name = rt.model_name.or_else(|| {
        rt.model_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
    });
    (name, rt.vision)
}
