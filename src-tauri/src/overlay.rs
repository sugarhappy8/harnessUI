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

#[cfg(target_os = "macos")]
fn sync_macos_overlay_behavior(app: &AppHandle, w: &tauri::WebviewWindow, label: &str) {
    let Ok(ptr) = w.ns_window() else { return };
    let addr = ptr as usize;
    // SAFETY: `pthread_main_np` is a thread-local query with no preconditions.
    if unsafe { libc::pthread_main_np() } == 1 {
        // SAFETY: we are on the main thread and `w` is one of this app's live NSWindows.
        if let Err(e) =
            unsafe { computer::set_overlay_window_behavior(addr as *mut std::ffi::c_void) }
        {
            tracing::warn!("{label} overlay window behaviour: {e}");
        }
        return;
    }
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if app
        .run_on_main_thread(move || {
            // SAFETY: the window is one of this app's live NSWindows.
            let res =
                unsafe { computer::set_overlay_window_behavior(addr as *mut std::ffi::c_void) };
            let _ = tx.send(res);
        })
        .is_ok()
    {
        match rx.recv_timeout(std::time::Duration::from_secs(1)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!("{label} overlay window behaviour: {e}"),
            Err(_) => tracing::warn!("{label} overlay window behaviour timed out"),
        }
    }
}

/// Shows a full-screen overlay window ensuring click-through is enabled before it becomes
/// visible where the platform supports it (on Linux, GTK creates the native window on `show()`).
fn show_click_through(border: &tauri::WebviewWindow) -> bool {
    #[cfg(not(target_os = "linux"))]
    {
        if border.set_ignore_cursor_events(true).is_err() {
            return false;
        }
        if border.show().is_err() {
            return false;
        }
        true
    }
    #[cfg(target_os = "linux")]
    {
        if border.show().is_err() {
            return false;
        }
        if border.set_ignore_cursor_events(true).is_err() {
            let _ = border.hide();
            return false;
        }
        true
    }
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
        sync_macos_overlay_behavior(app, w, "indicator");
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
        && show_click_through(&border);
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
/// Returns `false` if click-through could not be guaranteed or the overlay could not be shown.
pub fn show_handsfree(
    app: &AppHandle,
    monitor: Option<tauri::Monitor>,
    mode: crate::handsfree::HandsFreeMode,
) -> bool {
    let Some(border) = app.get_webview_window(crate::OVERLAY_WINDOW) else {
        return false;
    };
    #[cfg(target_os = "macos")]
    sync_macos_overlay_behavior(app, &border, "handsfree");
    let Some(monitor) = monitor.or_else(|| border.primary_monitor().ok().flatten()) else {
        return false;
    };
    let pos = *monitor.position();
    let size = *monitor.size();
    let ok = border
        .set_position(PhysicalPosition::new(pos.x, pos.y))
        .is_ok()
        && border
            .set_size(PhysicalSize::new(size.width, size.height))
            .is_ok()
        && show_click_through(&border);
    if !ok {
        let _ = border.hide();
        tracing::warn!("handsfree overlay could not be shown as click-through");
        return false;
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
    true
}

/// Finds the `tauri::Monitor` whose bounds best match a captured `computer::MonitorInfo`
/// (falling back to the primary monitor) and positions the Hands Free overlay on it.
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
pub fn show_handsfree_for_bounds(
    app: &AppHandle,
    bounds: computer::Rect,
    mode: crate::handsfree::HandsFreeMode,
) -> bool {
    let matched = app
        .get_webview_window(crate::OVERLAY_WINDOW)
        .and_then(|w| w.available_monitors().ok())
        .and_then(|list| {
            list.into_iter().find(|m| {
                let scale = m.scale_factor().max(0.5);
                let pos = *m.position();
                let size = *m.size();
                let px_match = (f64::from(pos.x) - bounds.x).abs() < 8.0
                    && (f64::from(pos.y) - bounds.y).abs() < 8.0
                    && (f64::from(size.width) - bounds.width).abs() < 16.0
                    && (f64::from(size.height) - bounds.height).abs() < 16.0;
                let pt_match = (f64::from(pos.x) / scale - bounds.x).abs() < 8.0
                    && (f64::from(pos.y) / scale - bounds.y).abs() < 8.0
                    && (f64::from(size.width) / scale - bounds.width).abs() < 16.0
                    && (f64::from(size.height) / scale - bounds.height).abs() < 16.0;
                px_match || pt_match
            })
        });
    show_handsfree(app, matched, mode)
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

#[cfg(test)]
mod tests {
    #[test]
    fn click_through_is_enabled_before_show_on_non_linux_and_checked_in_show_handsfree() {
        let src = include_str!("overlay.rs");
        let helper = src
            .split("fn show_click_through(")
            .nth(1)
            .and_then(|s| s.split("pub fn show(").next())
            .expect("show_click_through helper exists");
        let non_linux = helper
            .split("#[cfg(target_os = \"linux\")]")
            .next()
            .expect("non-linux branch");
        let ignore_pos = non_linux
            .find("border.set_ignore_cursor_events(true)")
            .expect("set_ignore_cursor_events before show");
        let show_pos = non_linux.find("border.show()").expect("show call");
        assert!(ignore_pos < show_pos);

        let hf = src
            .split("pub fn show_handsfree(")
            .nth(1)
            .and_then(|s| s.split("pub fn emit_annotations(").next())
            .expect("show_handsfree exists");
        assert!(hf.contains("show_click_through(&border)"));
        assert!(hf.contains("let _ = border.hide();"));
        assert!(hf.contains("return false;"));
    }
}
