//! Floating top-center Hands Free pill window lifecycle.
//!
//! Lazily created through [`crate::windows::build_lazy_window`] so it receives the exact
//! same navigation confinement, pop-up denial, WebView2 arguments, and proxy routing as every
//! other window in the app.

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent,
};

use super::{
    HANDSFREE_OPENED_EVENT, HANDSFREE_WINDOW, HandsFreeManager, HandsFreeMode, HandsFreeStatusDto,
};
use crate::error::AppResult;
use crate::state::AppState;

pub const PILL_WIDTH: f64 = 620.0;
pub const PILL_COMPACT_HEIGHT: f64 = 96.0;
pub const PILL_EXPANDED_HEIGHT: f64 = 260.0;
pub const PILL_MAX_HEIGHT: f64 = 420.0;
const BOTTOM_MARGIN: f64 = 64.0;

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
    // Closed by the system (Alt+F4) rather than hidden: Stop is gone just the same.
    let closed = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            hide(&closed);
        }
    });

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
    let clamped_h = height.clamp(PILL_COMPACT_HEIGHT, PILL_MAX_HEIGHT);
    let w = (PILL_WIDTH * scale).round().max(1.0) as u32;
    let h = (clamped_h * scale).round().max(1.0) as u32;
    Some((w.min(monitor.0), h.min(monitor.1)))
}

/// The height of a window in the units [`pill_size_px`] takes.
fn logical_height(height_px: u32, scale: f64) -> Option<f64> {
    (height_px > 0 && scale.is_finite() && scale > 0.0).then(|| f64::from(height_px) / scale)
}

fn position_bottom_center(win: &WebviewWindow, height: f64) {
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
        let bottom_pad = (BOTTOM_MARGIN * scale).round() as u32;
        let y = pos.y + size.height.saturating_sub(h + bottom_pad) as i32;
        let _ = win.set_size(PhysicalSize::new(w, h));
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }
}

/// Resizes the pill window height smoothly, growing upward from its bottom edge so it never
/// jumps off screen or shifts under the user's cursor.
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
        let mpos = *m.position();
        let msize = *m.size();
        let Some((w, h)) = pill_size_px(height, scale, (msize.width, msize.height)) else {
            return;
        };
        if let (Ok(cur_pos), Ok(cur_size)) = (win.outer_position(), win.outer_size()) {
            let bottom_y = cur_pos.y + cur_size.height as i32;
            let min_y = mpos.y + (12.0 * scale).round() as i32;
            let next_y = (bottom_y - h as i32).max(min_y);
            let _ = win.set_size(PhysicalSize::new(w, h));
            let _ = win.set_position(PhysicalPosition::new(cur_pos.x, next_y));
        } else {
            let _ = win.set_size(PhysicalSize::new(w, h));
        }
    }
}

/// Opens, positions at bottom-center, focuses the Hands Free floating capsule, and warms
/// installed voice/speech models in the background.
pub async fn show(
    app: &AppHandle,
    mode_override: Option<HandsFreeMode>,
) -> AppResult<HandsFreeStatusDto> {
    // An open or hidden pill keeps the height its page last measured: the page only sends a
    // new one when its content changes.
    let kept_height = app
        .get_webview_window(HANDSFREE_WINDOW)
        .and_then(|w| logical_height(w.outer_size().ok()?.height, w.scale_factor().ok()?));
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
    let voice_snap = super::voice::snapshot(app).await;

    let status = if let Some(mgr) = app.try_state::<HandsFreeManager>() {
        let mut s = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        s.status.model_name = model_name;
        s.status.supports_vision = supports_vision;
        s.status.computer_available = computer_available;
        s.status.screen_recording_granted = screen_recording_granted;
        s.status.accessibility_granted = accessibility_granted;
        s.status.speech_ready = voice_snap.speech_ready;
        s.status.speech_model_name = voice_snap.speech_model_name;
        s.status.speech_loaded = voice_snap.speech_loaded;
        s.status.speech_loading = voice_snap.speech_loading;
        s.status.speech_downloading = voice_snap.speech_downloading;
        s.status.speech_offer_name = voice_snap.speech_offer_name;
        s.status.speech_offer_bytes = voice_snap.speech_offer_bytes;
        s.status.voice_ready = voice_snap.voice_ready;
        s.status.voice_model_name = voice_snap.voice_model_name;
        s.status.voice_loaded = voice_snap.voice_loaded;
        s.status.voice_loading = voice_snap.voice_loading;
        s.status.voice_downloading = voice_snap.voice_downloading;
        s.status.voice_offer_name = voice_snap.voice_offer_name;
        s.status.voice_offer_bytes = voice_snap.voice_offer_bytes;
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

    let initial_h = if let Some(kept) = kept_height {
        kept
    } else if !status.supports_vision
        || status.pending_confirmation.is_some()
        || status.error.is_some()
    {
        PILL_EXPANDED_HEIGHT
    } else {
        PILL_COMPACT_HEIGHT
    };
    position_bottom_center(&win, initial_h);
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

    // Preload installed voice (TTS) and speech (ASR) models automatically in the background.
    let warm_app = app.clone();
    tokio::spawn(super::voice::warm_models(warm_app));

    Ok(status)
}

/// Hides the Hands Free floating pill, and stops what it was doing: Stop goes away with it.
pub fn hide(app: &AppHandle) {
    if let Some(status) = app
        .try_state::<HandsFreeManager>()
        .and_then(|mgr| mgr.stop_hidden())
    {
        super::emit_state(app, &status);
        crate::overlay::hide_handsfree(app);
        crate::computer_cmd::release_all(app);
    }
    let _ = app.emit_to(HANDSFREE_WINDOW, super::HANDSFREE_CLOSED_EVENT, ());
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

    /// However the pill goes away (its X, the shortcut, Alt+F4), what it was doing stops first.
    #[test]
    fn hiding_the_pill_stops_what_it_was_doing() {
        let src = include_str!("window.rs");
        let hide = src
            .split("pub fn hide(")
            .nth(1)
            .and_then(|s| s.split("/// Toggles").next())
            .expect("hide exists");
        let stop = hide.find("stop_hidden()").expect("it stops");
        assert!(stop < hide.find("win.hide()").expect("it hides"));
        let toggle = src
            .split("pub async fn toggle(")
            .nth(1)
            .and_then(|s| s.split("/// Reads").next())
            .expect("toggle exists");
        assert!(toggle.contains("hide(app);") && !toggle.contains("win.hide()"));
        let made = src
            .split("fn ensure_window(")
            .nth(1)
            .and_then(|s| s.split("\n}\n").next())
            .expect("ensure_window exists");
        let closed = made.split("WindowEvent::Destroyed").nth(1);
        assert!(closed.is_some_and(|s| s.contains("hide(&closed);")));
    }

    #[test]
    fn a_reopened_pill_keeps_the_height_it_had() {
        // The tray was open (400 high) on a display at 150%: the size it had, not 96.
        let (_, tall) = pill_size_px(400.0, 1.5, (2880, 1620)).unwrap();
        let kept = logical_height(tall, 1.5).unwrap();
        assert_eq!(pill_size_px(kept, 1.5, (2880, 1620)).unwrap().1, tall);
        // The same content on a display at 100%.
        assert_eq!(pill_size_px(kept, 1.0, (1920, 1080)).unwrap().1, 400);
        assert_eq!(logical_height(0, 1.0), None);
        assert_eq!(logical_height(96, 0.0), None);
    }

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
        // Height clamps to [PILL_COMPACT_HEIGHT, PILL_MAX_HEIGHT].
        assert_eq!(pill_size_px(10.0, 1.0, (1920, 1080)), Some((620, 96)));
        assert_eq!(pill_size_px(999.0, 1.0, (1920, 1080)), Some((620, 420)));
    }
}
