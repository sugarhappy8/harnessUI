//! The computer-use indicator (ARCHITECTURE.md 9.3, "Indicator"): a click-through red
//! border over the monitor being controlled, and a small always-on-top window with the
//! text "AI is controlling this computer. Press <hotkey> to stop" and a Stop button.
//!
//! Both windows belong to this app, so the input injector refuses to send events to
//! them, and screenshots leave them out.

use std::sync::Mutex;

use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, PhysicalPosition, PhysicalSize,
    Position, Size,
};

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

/// The monitor the border and the Stop window were last put on by [`ensure_shown`].
static SHOWN_ON: Mutex<Option<computer::Rect>> = Mutex::new(None);

fn set_shown_on(monitor: Option<computer::Rect>) {
    *SHOWN_ON.lock().unwrap_or_else(|e| e.into_inner()) = monitor;
}

/// Where to put a window that fills `(x, y, width, height)`, given in pixels as Tauri reports
/// a monitor of this `scale`. macOS places windows in points and converts pixels with the scale
/// of the monitor the window is on now, not of the one it goes to, so it is given points.
fn placement(px: (i32, i32, u32, u32), scale: f64, mac: bool) -> (Position, Size) {
    let pos = PhysicalPosition::new(px.0, px.1);
    let size = PhysicalSize::new(px.2, px.3);
    if mac {
        let pos: LogicalPosition<f64> = pos.to_logical(scale);
        let size: LogicalSize<f64> = size.to_logical(scale);
        (pos.into(), size.into())
    } else {
        (pos.into(), size.into())
    }
}

/// The pixels the Stop window takes: top centre of the monitor at `pos` of `size`.
fn indicator_px(
    pos: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
) -> (i32, i32, u32, u32) {
    let w = (460.0 * scale) as u32;
    let h = (52.0 * scale) as u32;
    let x = pos.x + (size.width.saturating_sub(w) / 2) as i32;
    let y = pos.y + (16.0 * scale) as i32;
    (x, y, w, h)
}

/// A window that can be put somewhere (a trait so that a test can stand in for Windows).
trait Placed {
    fn move_to(&self, at: Position) -> bool;
    fn resize(&self, size: Size) -> bool;
}

impl Placed for tauri::WebviewWindow {
    fn move_to(&self, at: Position) -> bool {
        self.set_position(at).is_ok()
    }

    fn resize(&self, size: Size) -> bool {
        self.set_size(size).is_ok()
    }
}

/// Puts `window` at `at` with `size`. The size comes after the move: Windows scales a window
/// that moves to a monitor of another scale, and may shift it, so it is moved once more.
fn put(window: &impl Placed, (at, size): (Position, Size)) -> bool {
    window.move_to(at) && window.resize(size) && window.move_to(at)
}

/// Puts the border over the whole of `monitor`.
fn cover_monitor(border: &tauri::WebviewWindow, monitor: &tauri::Monitor) -> bool {
    let (pos, size) = (*monitor.position(), *monitor.size());
    let place = placement(
        (pos.x, pos.y, size.width, size.height),
        monitor.scale_factor(),
        cfg!(target_os = "macos"),
    );
    put(border, place)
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
    set_shown_on(None);
    let monitor = monitor.or_else(|| border.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        hide(app);
        return false;
    };
    let scale = monitor.scale_factor();
    let stop_place = placement(
        indicator_px(*monitor.position(), *monitor.size(), scale),
        scale,
        cfg!(target_os = "macos"),
    );
    let ok = cover_monitor(&border, &monitor)
        && show_click_through(&border)
        && put(&indicator, stop_place)
        && indicator.show().is_ok();
    if !ok {
        // Half of it on screen would look like an indicator that works.
        hide(app);
        return false;
    }
    let hotkey = app
        .state::<Hotkey>()
        .accelerator()
        .unwrap_or_else(|| "the stop hotkey".into());
    let _ = app.emit_to(INDICATOR_WINDOW, "indicator-hotkey", hotkey);
    draw(app, "computer");
    true
}

/// Has the overlay page draw what `mode` stands for, with no annotations: the red border
/// (`computer`), or nothing at all (`idle`).
fn draw(app: &AppHandle, mode: &str) {
    emit_annotations(
        app,
        OverlayStatePayload {
            mode: mode.into(),
            annotations: vec![],
        },
    );
}

/// Whether the indicator has to be put on screen before an action on `wanted` (`None`: the
/// action names no monitor, as a key press does).
fn needs_showing(
    visible: bool,
    shown_on: Option<computer::Rect>,
    wanted: Option<computer::Rect>,
) -> bool {
    !visible || wanted.is_some_and(|w| shown_on != Some(w))
}

/// Has the border and the Stop window on screen, both of them, on the monitor with `bounds`
/// when an action names one. Returns false when they could not be shown.
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
pub fn ensure_shown(app: &AppHandle, bounds: Option<computer::Rect>) -> bool {
    let visible = [crate::OVERLAY_WINDOW, INDICATOR_WINDOW]
        .into_iter()
        .all(|label| {
            app.get_webview_window(label)
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false)
        });
    let shown_on = *SHOWN_ON.lock().unwrap_or_else(|e| e.into_inner());
    if !needs_showing(visible, shown_on, bounds) {
        // Hands Free may have drawn on the same window since.
        draw(app, "computer");
        return true;
    }
    if !show(app, bounds.and_then(|b| monitor_at(app, b))) {
        return false;
    }
    set_shown_on(bounds);
    true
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
    set_shown_on(None);
    let ok = cover_monitor(&border, &monitor) && show_click_through(&border);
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

/// The `tauri::Monitor` whose bounds match a captured `computer::MonitorInfo`.
fn monitor_at(app: &AppHandle, bounds: computer::Rect) -> Option<tauri::Monitor> {
    app.get_webview_window(crate::OVERLAY_WINDOW)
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
        })
}

/// Positions the Hands Free overlay on the monitor with `bounds` (the primary monitor when
/// none matches).
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
pub fn show_handsfree_for_bounds(
    app: &AppHandle,
    bounds: computer::Rect,
    mode: crate::handsfree::HandsFreeMode,
) -> bool {
    show_handsfree(app, monitor_at(app, bounds), mode)
}

/// Emits visual annotation updates to the click-through `overlay` window.
pub fn emit_annotations(app: &AppHandle, payload: OverlayStatePayload) {
    let _ = app.emit_to(crate::OVERLAY_WINDOW, OVERLAY_ANNOTATIONS_EVENT, payload);
}

/// Clears Hands Free visual annotations and hides the click-through overlay.
pub fn hide_handsfree(app: &AppHandle) {
    draw(app, "idle");
    if let Some(w) = app.get_webview_window(crate::OVERLAY_WINDOW) {
        let _ = w.hide();
    }
}

/// Hides both indicator windows.
pub fn hide(app: &AppHandle) {
    set_shown_on(None);
    // Or the window would show what it drew last the next time, until told anew.
    draw(app, "idle");
    for label in [crate::OVERLAY_WINDOW, INDICATOR_WINDOW] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.hide();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_goes_to_a_monitor_of_another_scale_in_that_monitors_points_on_macos() {
        // A second monitor at 200%, 1440 points to the right: 1920x1080 points.
        let px = (2880, 0, 3840, 2160);
        assert_eq!(
            placement(px, 2.0, true),
            (
                LogicalPosition::new(1440.0, 0.0).into(),
                LogicalSize::new(1920.0, 1080.0).into()
            )
        );
        assert_eq!(
            placement(px, 2.0, false),
            (
                PhysicalPosition::new(2880, 0).into(),
                PhysicalSize::new(3840, 2160).into()
            )
        );
        // The Stop window: centred at the top of that monitor.
        let stop = indicator_px(
            PhysicalPosition::new(2880, 0),
            PhysicalSize::new(3840, 2160),
            2.0,
        );
        assert_eq!(
            placement(stop, 2.0, true),
            (
                LogicalPosition::new(1440.0 + 730.0, 16.0).into(),
                LogicalSize::new(460.0, 52.0).into()
            )
        );
    }

    /// A window on Windows between a monitor at 200% (left of x = 2880) and one at 100%.
    struct OnWindows {
        at: std::cell::Cell<(i32, i32)>,
        size: std::cell::Cell<(u32, u32)>,
    }

    impl OnWindows {
        fn scale(x: i32) -> f64 {
            if x < 2880 { 2.0 } else { 1.0 }
        }
    }

    impl Placed for OnWindows {
        fn move_to(&self, at: Position) -> bool {
            let Position::Physical(at) = at else {
                return false;
            };
            let by = Self::scale(at.x) / Self::scale(self.at.get().0);
            let (w, h) = self.size.get();
            self.size
                .set(((f64::from(w) * by) as u32, (f64::from(h) * by) as u32));
            // The scaled window need not land exactly where it was sent.
            let shift = if by == 1.0 { 0 } else { 7 };
            self.at.set((at.x + shift, at.y));
            true
        }

        fn resize(&self, size: Size) -> bool {
            let Size::Physical(size) = size else {
                return false;
            };
            self.size.set((size.width, size.height));
            true
        }
    }

    #[test]
    fn the_stop_window_has_its_size_after_a_move_to_a_monitor_of_another_scale() {
        let window = OnWindows {
            at: (980, 32).into(),
            size: (920, 104).into(),
        };
        for (x, y, w, h) in [(3610, 16, 460, 52), (980, 32, 920, 104)] {
            assert!(put(&window, placement((x, y, w, h), 1.0, false)));
            assert_eq!((window.at.get(), window.size.get()), ((x, y), (w, h)));
        }
    }

    #[test]
    fn the_indicator_follows_the_monitor_an_action_is_on() {
        let first = computer::Rect::new(0.0, 0.0, 1920.0, 1080.0);
        let second = computer::Rect::new(1920.0, 0.0, 2560.0, 1440.0);
        assert!(needs_showing(false, Some(first), Some(first)));
        assert!(needs_showing(true, Some(first), Some(second)));
        assert!(needs_showing(true, None, Some(first)));
        assert!(!needs_showing(true, Some(second), Some(second)));
        // A key press names no monitor: the indicator stays where it is.
        assert!(!needs_showing(true, Some(second), None));
        assert!(needs_showing(false, None, None));
    }

    #[test]
    fn half_an_indicator_is_never_left_on_screen() {
        // A checkout on Windows ends its lines in "\r\n".
        let src = include_str!("overlay.rs").replace("\r\n", "\n");
        let show = src
            .split("pub fn show(")
            .nth(1)
            .and_then(|s| s.split("fn needs_showing(").next())
            .expect("show exists");
        assert_eq!(show.matches("hide(app);\n        return false;").count(), 2);
        let ensure = src
            .split("pub fn ensure_shown(")
            .nth(1)
            .expect("ensure_shown exists");
        assert!(ensure.contains("[crate::OVERLAY_WINDOW, INDICATOR_WINDOW]"));
    }

    /// The overlay page draws nothing until it is told a mode (src/overlay/OverlayStage.tsx).
    #[test]
    fn computer_use_has_its_red_border_drawn_and_taken_away() {
        // A checkout on Windows ends its lines in "\r\n".
        let src = include_str!("overlay.rs").replace("\r\n", "\n");
        let body = |name: &str| {
            src.split(&format!("pub fn {name}(app"))
                .nth(1)
                .and_then(|s| s.split("\n}\n").next())
                .unwrap_or_else(|| panic!("{name} exists"))
        };
        assert!(body("show").ends_with("draw(app, \"computer\");\n    true"));
        // Also when both windows are on screen already.
        let ensure = body("ensure_shown");
        let up = ensure.split("return true;").next().unwrap();
        assert!(up.contains("needs_showing(") && up.contains("draw(app, \"computer\");"));
        assert!(ensure.contains("!show(app, "));
        for name in ["hide", "hide_handsfree"] {
            let hide = body(name);
            let idle = hide.find("draw(app, \"idle\")").expect("it clears");
            assert!(idle < hide.find("w.hide()").expect("it hides"), "{name}");
        }
    }

    #[test]
    fn click_through_is_enabled_before_show_on_non_linux_and_checked_in_show_handsfree() {
        // A checkout on Windows ends its lines in "\r\n".
        let src = include_str!("overlay.rs").replace("\r\n", "\n");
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
