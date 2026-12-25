//! The computer-use indicator (ARCHITECTURE.md 9.3, "Indicator"): a click-through red
//! border over the monitor being controlled, and a small always-on-top window with the
//! text "AI is controlling this computer. Press <hotkey> to stop" and a Stop button.
//!
//! Both windows belong to this app, so the input injector refuses to send events to
//! them, and screenshots leave them out.

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

use crate::hotkey::Hotkey;

/// Label of the Stop-button window (its capability grants only `overlay_stop`).
pub const INDICATOR_WINDOW: &str = "indicator";

/// The indicator's Stop button.
#[tauri::command]
pub fn overlay_stop(app: AppHandle) {
    crate::hotkey::stop_now(&app);
    hide(&app);
}

/// Shows the border on `monitor` (or the primary monitor) and the Stop window at the top
/// centre of it. Returns false when the indicator could not be shown; the computer tool
/// then refuses to act (9.3).
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
pub fn show(app: &AppHandle, monitor: Option<tauri::Monitor>) -> bool {
    let (Some(border), Some(indicator)) = (
        app.get_webview_window(crate::OVERLAY_WINDOW),
        app.get_webview_window(INDICATOR_WINDOW),
    ) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    for w in [&border, &indicator] {
        // Over full-screen Spaces too (9.3). AppKit calls must run on the main thread.
        if let Ok(ptr) = w.ns_window() {
            let addr = ptr as usize;
            let _ = app.run_on_main_thread(move || {
                // SAFETY: the window is one of this app's live NSWindows.
                if let Err(e) =
                    unsafe { computer::set_overlay_window_behavior(addr as *mut std::ffi::c_void) }
                {
                    tracing::warn!("overlay window behaviour: {e}");
                }
            });
        }
    }
    let monitor = monitor.or_else(|| border.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else { return false };
    let pos = *monitor.position();
    let size = *monitor.size();
    let ok = border
        .set_position(PhysicalPosition::new(pos.x, pos.y))
        .is_ok()
        && border
            .set_size(PhysicalSize::new(size.width, size.height))
            .is_ok()
        && border.show().is_ok()
        && border.set_ignore_cursor_events(true).is_ok();
    let scale = monitor.scale_factor();
    let w = (460.0 * scale) as u32;
    let h = (52.0 * scale) as u32;
    let x = pos.x + (size.width.saturating_sub(w) / 2) as i32;
    let y = pos.y + (16.0 * scale) as i32;
    let ok = ok
        && indicator.set_size(PhysicalSize::new(w, h)).is_ok()
        && indicator.set_position(PhysicalPosition::new(x, y)).is_ok()
        && indicator.show().is_ok();
    let hotkey = app
        .state::<Hotkey>()
        .accelerator()
        .unwrap_or_else(|| "the stop hotkey".into());
    let _ = app.emit_to(INDICATOR_WINDOW, "indicator-hotkey", hotkey);
    ok
}

/// Minimises the main window so computer use can reach what is behind it (9.3): the
/// button a tool card shows when the window was in the way. With the chat of a running turn
/// the window comes back with that chat's next card, the end of its turn or Stop, as when
/// it steps aside by itself.
#[tauri::command]
pub fn minimize_main_window(app: AppHandle, chat_id: Option<i64>) {
    crate::computer_cmd::minimise_on_request(&app, chat_id);
}

/// Emitted to `overlay` to render Hands Free target rings, ripples, highlights, and callouts.
pub const OVERLAY_ANNOTATIONS_EVENT: &str = "overlay-annotations";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayAnnotationDto {
    pub id: String,
    pub kind: String,
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayStatePayload {
    pub mode: String,
    pub annotations: Vec<OverlayAnnotationDto>,
}

/// Shows the click-through overlay window in Hands Free mode (subtle glow + annotations,
/// leaving the classic computer-use `indicator` window hidden so the Hands Free pill owns Stop).
pub fn show_handsfree(
    app: &AppHandle,
    monitor: Option<tauri::Monitor>,
    mode: crate::handsfree::HandsFreeMode,
) {
    let Some(border) = app.get_webview_window(crate::OVERLAY_WINDOW) else {
        return;
    };
    #[cfg(target_os = "macos")]
    if let Ok(ptr) = border.ns_window() {
        let addr = ptr as usize;
        let _ = app.run_on_main_thread(move || {
            // SAFETY: the window is one of this app's live NSWindows.
            if let Err(e) =
                unsafe { computer::set_overlay_window_behavior(addr as *mut std::ffi::c_void) }
            {
                tracing::warn!("handsfree overlay window behaviour: {e}");
            }
        });
    }
    if let Some(monitor) = monitor.or_else(|| border.primary_monitor().ok().flatten()) {
        let pos = *monitor.position();
        let size = *monitor.size();
        let _ = border.set_position(PhysicalPosition::new(pos.x, pos.y));
        let _ = border.set_size(PhysicalSize::new(size.width, size.height));
        let _ = border.show();
        let _ = border.set_ignore_cursor_events(true);
    }
    let ov_mode = match mode {
        crate::handsfree::HandsFreeMode::Act => "handsfree-act",
        crate::handsfree::HandsFreeMode::Guide => "handsfree-guide",
    };
    emit_annotations(
        app,
        OverlayStatePayload {
            mode: ov_mode.into(),
            annotations: vec![],
        },
    );
}

/// Emits visual annotation updates to the click-through `overlay` window.
pub fn emit_annotations(app: &AppHandle, payload: OverlayStatePayload) {
    let _ = app.emit_to(crate::OVERLAY_WINDOW, OVERLAY_ANNOTATIONS_EVENT, payload);
}

/// Clears Hands Free visual annotations and hides the click-through overlay.
pub fn hide_handsfree(app: &AppHandle) {
    emit_annotations(
        app,
        OverlayStatePayload {
            mode: "idle".into(),
            annotations: vec![],
        },
    );
    if let Some(w) = app.get_webview_window(crate::OVERLAY_WINDOW) {
        let _ = w.hide();
    }
}

/// Hides both indicator windows.
pub fn hide(app: &AppHandle) {
    for label in [crate::OVERLAY_WINDOW, INDICATOR_WINDOW] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.hide();
        }
    }
}
