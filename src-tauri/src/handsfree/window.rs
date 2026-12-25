//! Floating top-center Hands Free pill window lifecycle.
//!
//! Lazily created through [`crate::windows::build_lazy_window`] so it receives the exact
//! same navigation confinement, pop-up denial, WebView2 arguments, and proxy routing as every
//! other window in the app.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use super::{
    HANDSFREE_OPENED_EVENT, HANDSFREE_WINDOW, HandsFreeManager, HandsFreeMode, HandsFreeStatusDto,
};
use crate::error::AppResult;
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
    let win = crate::windows::build_lazy_window(app, HANDSFREE_WINDOW)?;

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

/// Computes clamped physical `(width, height)` for the pill window, rejecting non-finite
/// or non-positive height/scale values and clamping to monitor dimensions.
pub fn pill_size_px(height: f64, scale: f64, monitor: (u32, u32)) -> Option<(u32, u32)> {
    if !height.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    if monitor.0 == 0 || monitor.1 == 0 {
        return None;
    }
    let clamped_h = height.clamp(PILL_COMPACT_HEIGHT, 320.0);
    let w = (PILL_WIDTH * scale).round().max(1.0) as u32;
    let h = (clamped_h * scale).round().max(1.0) as u32;
    Some((w.min(monitor.0), h.min(monitor.1)))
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
        let Some((w, h)) = pill_size_px(height, scale, (size.width, size.height)) else {
            return;
        };
        let x = pos.x + (size.width.saturating_sub(w) / 2) as i32;
        let y = pos.y + (TOP_MARGIN * scale).round() as i32;
        let _ = win.set_size(PhysicalSize::new(w, h));
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

/// Resizes the pill window height smoothly without drifting away from top-center.
pub fn resize_height(app: &AppHandle, height: f64) {
    if !height.is_finite() {
        return;
    }
    let Some(win) = app.get_webview_window(HANDSFREE_WINDOW) else {
        return;
    };
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());
    if let Some(m) = monitor {
        let scale = m.scale_factor();
        let size = *m.size();
        let Some((w, h)) = pill_size_px(height, scale, (size.width, size.height)) else {
            return;
        };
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

    let (screen_recording_granted, accessibility_granted) = super::current_macos_permissions();

    let status = if let Some(mgr) = app.try_state::<HandsFreeManager>() {
        let mut s = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.status.model_name = model_name;
        s.status.supports_vision = supports_vision;
        s.status.computer_available = computer_available;
        s.status.screen_recording_granted = screen_recording_granted;
        s.status.accessibility_granted = accessibility_granted;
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
        HandsFreeStatusDto {
            screen_recording_granted,
            accessibility_granted,
            ..HandsFreeStatusDto::default()
        }
    };

    let missing_perms = !status.screen_recording_granted
        || (status.mode == HandsFreeMode::Act && !status.accessibility_granted);
    let initial_h = if missing_perms {
        272.0
    } else if !status.supports_vision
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_size_px_rejects_non_finite_and_clamps_to_monitor() {
        assert_eq!(pill_size_px(f64::NAN, 1.0, (1920, 1080)), None);
        assert_eq!(pill_size_px(f64::INFINITY, 1.0, (1920, 1080)), None);
        assert_eq!(pill_size_px(f64::NEG_INFINITY, 1.0, (1920, 1080)), None);
        assert_eq!(pill_size_px(120.0, f64::NAN, (1920, 1080)), None);
        assert_eq!(pill_size_px(120.0, 0.0, (1920, 1080)), None);
        assert_eq!(pill_size_px(120.0, -2.0, (1920, 1080)), None);
        assert_eq!(pill_size_px(120.0, 1.0, (0, 1080)), None);

        // Narrow high-DPI monitor clamps width to monitor width.
        assert_eq!(pill_size_px(120.0, 2.5, (1280, 720)), Some((1280, 300)));
        // Height clamps to [PILL_COMPACT_HEIGHT, 320.0].
        assert_eq!(pill_size_px(10.0, 1.0, (1920, 1080)), Some((660, 84)));
        assert_eq!(pill_size_px(999.0, 1.0, (1920, 1080)), Some((660, 320)));
    }
}
