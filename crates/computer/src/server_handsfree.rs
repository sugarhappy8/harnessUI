//! Fast, guarded desktop capture & direct action API for Hands Free (v0.8.5).
//!
//! Lives as a child module of `server` so it reuses [`ComputerServer`]'s exact
//! [`InputGuard`], [`SelfProcess`], `capture_lock`, `op_lock`, [`target_always_ask_reason`],
//! [`system_shortcut`], [`deletes_selected_files`], and [`run_plan`] enforcement without
//! duplicating any safety check.

use super::*;

/// Sentinel chat id passed to [`StepAside::minimise`] during Hands Free runs so it never
/// collides with real SQLite chat ids (`> 0`).
pub const HANDSFREE_ASIDE_CHAT_ID: i64 = -1;

/// Result of a fast lossless screenshot capture for Hands Free.
#[derive(Debug, Clone)]
pub struct FastCapture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub geometry: ScreenshotGeometry,
    pub fingerprint: u64,
    pub monitor: MonitorInfo,
    pub cursor: Option<GlobalPoint>,
    pub self_excluded: bool,
}

/// One direct action requested by Hands Free (parsed from any local or remote vision model).
#[derive(Debug, Clone, PartialEq)]
pub enum HandsFreeAction {
    Click {
        coord: Vec<f64>,
        button: MouseButton,
        clicks: u32,
        modifiers: Vec<String>,
    },
    Move {
        coord: Vec<f64>,
    },
    Drag {
        from: Vec<f64>,
        to: Vec<f64>,
        button: MouseButton,
        duration_ms: u64,
    },
    Scroll {
        coord: Vec<f64>,
        dx: i32,
        dy: i32,
    },
    Type {
        text: String,
    },
    Key {
        combo: String,
        repeat: u32,
    },
}

/// A validated, safety-checked Hands Free action ready to display on the overlay and run.
#[derive(Debug, Clone)]
pub struct PlannedHandsFreeAction {
    pub action_kind: String,
    pub target_app: String,
    pub always_ask_reason: Option<String>,
    pub summary: String,
    /// Normalized point `(0.0..=1.0, 0.0..=1.0)` on the captured monitor for overlay animation.
    pub overlay_norm: Option<(f64, f64)>,
    plan: InputPlan,
}

/// Computes the target capture size respecting `profile.resize` while capping the longest edge
/// to `max_longest_edge` (keeping patch alignment for `SmartResize` models without double-rounding
/// aspect skew).
fn capped_target_size(
    rule: crate::profile::ResizeRule,
    captured: (u32, u32),
    max_longest_edge: u32,
) -> (u32, u32) {
    let base = rule.target_size(captured.0, captured.1);
    let max_edge = max_longest_edge.max(64);
    if base.0.max(base.1) <= max_edge {
        return (base.0.max(1), base.1.max(1));
    }
    let cap_longest = captured.0.max(captured.1).max(1);
    let scale = f64::from(max_edge) / f64::from(cap_longest);
    let align = match rule {
        crate::profile::ResizeRule::Smart(s) => s.align.max(1),
        _ => 2,
    };
    let max_aligned = (max_edge / align).saturating_mul(align).max(align);
    let round_align = |v: f64| -> u32 {
        let rounded = ((v / f64::from(align)).round() as u32).saturating_mul(align);
        rounded.clamp(align, max_aligned)
    };
    let (mut w, mut h) = (
        round_align(f64::from(captured.0) * scale),
        round_align(f64::from(captured.1) * scale),
    );
    if let crate::profile::ResizeRule::Smart(s) = rule
        && s.max_pixels > 0
        && u64::from(w) * u64::from(h) > u64::from(s.max_pixels)
    {
        (w, h) = s.target_size(w, h);
    }
    (w.max(1), h.max(1))
}

fn norm_on_monitor(point: GlobalPoint, monitor: &MonitorInfo) -> Option<(f64, f64)> {
    let b = monitor.bounds;
    if b.width <= 0.0 || b.height <= 0.0 {
        return None;
    }
    let nx = ((point.x - b.x) / b.width).clamp(0.0, 1.0);
    let ny = ((point.y - b.y) / b.height).clamp(0.0, 1.0);
    Some((nx, ny))
}

impl ComputerServer {
    /// Returns the current global cursor position (used by Hands Free for mouse-takeover pause).
    pub fn cursor_position(&self) -> Option<GlobalPoint> {
        self.capture.cursor_position()
    }

    /// Hands OS keyboard focus back to the frontmost non-self window when this app holds focus
    /// (for example right after the user submits a task in the Hands Free pill).
    pub async fn yield_self_focus(&self) -> bool {
        let me = self.guard.self_process().clone();
        let Ok(current) = self.keyboard_target().await else {
            return false;
        };
        if !me.owns_any(&current.pids) {
            return false;
        }
        let Ok(Some(behind)) = self.keyboard_target_behind().await else {
            return false;
        };
        if me.owns_any(&behind.pids) {
            return false;
        }
        let Some(focus) = WindowRef::of(&behind) else {
            return false;
        };
        let inj = self.guard.injector().clone();
        let gate = self.guard.gate();
        Self::blocking(move || inj.bring_to_front(&focus, &me, &gate).unwrap_or(false))
            .await
            .unwrap_or(false)
    }

    /// Captures the foreground (or primary) monitor using fast resize and fast lossless PNG
    /// encoding, computing a strided fingerprint for unchanged-frame skipping.
    pub async fn capture_fast(
        &self,
        profile: ModelProfile,
        max_longest_edge: u32,
        fast_resize: bool,
    ) -> Result<FastCapture, String> {
        let ms = self.monitors().await?;
        let cap_fg = self.capture.clone();
        let fg = Self::blocking(move || cap_fg.foreground_window_rect())
            .await
            .ok()
            .flatten();
        let index = monitor_for_window(&ms, fg).unwrap_or(0);
        let monitor = ms[index].clone();

        let cap = self.capture.clone();
        let m2 = monitor.clone();
        let capture_lock = self.capture_lock.clone();
        let (shot, cursor) = Self::blocking(move || {
            let _one_at_a_time = capture_lock.lock().unwrap_or_else(|e| e.into_inner());
            let shot = cap.capture(&m2)?;
            let cursor = cap.cursor_position();
            Ok::<_, CaptureError>((shot, cursor))
        })
        .await?
        .map_err(|e| e.to_string())?;

        let captured_size = (shot.width, shot.height);
        let image_size = capped_target_size(profile.resize, captured_size, max_longest_edge);
        let id = {
            let mut st = self.state();
            st.next_id += 1;
            st.next_id
        };
        let geo = ScreenshotGeometry {
            id,
            monitor: monitor.clone(),
            captured: captured_size,
            image: image_size,
            convention: profile.convention,
        };
        let marker = cursor.and_then(|c| geo.global_to_image(c));
        let (png, fingerprint) = Self::blocking(move || -> Result<(Vec<u8>, u64), String> {
            let mut img =
                image_ops::resize_with_filter(shot.rgba, captured_size, image_size, fast_resize)?;
            let fp = image_ops::frame_fingerprint(&img);
            if let Some((x, y)) = marker {
                let scale = (f64::from(image_size.0) / 1600.0).max(1.0);
                image_ops::draw_cursor(&mut img, x, y, scale);
            }
            let png = image_ops::encode_png_fast(&img)?;
            Ok((png, fp))
        })
        .await??;

        Ok(FastCapture {
            png,
            width: image_size.0,
            height: image_size.1,
            geometry: geo,
            fingerprint,
            monitor,
            cursor,
            self_excluded: shot.self_excluded,
        })
    }

    /// Maps model coordinates through `geometry`, resolves the real target application, enforces
    /// hard limits (self-process, indicator, elevated windows), and flags always-ask targets.
    pub async fn plan_handsfree_action(
        &self,
        geometry: &ScreenshotGeometry,
        action: &HandsFreeAction,
    ) -> Result<PlannedHandsFreeAction, String> {
        let mac = self.mac();
        match action {
            HandsFreeAction::Click {
                coord: c,
                button,
                clicks,
                modifiers,
            } => {
                let p = geometry.to_global(c).map_err(|e| e.to_string())?;
                let t = self
                    .pointer_target(p, TOOL_CLICK)
                    .await
                    .map_err(|d| match d {
                        Described::Invalid(e) => e,
                        Described::Action(a) => a.hard_limit.unwrap_or(a.summary),
                    })?;
                let app_name = policy::sanitize::one_line(&t.app.name, 60);
                let mut always = target_always_ask_reason(&t, false).map(str::to_string);
                let mut parsed_mods = Vec::new();
                for name in modifiers {
                    match parse_combo(name) {
                        Ok(KeyCombo {
                            modifiers: ms,
                            key: None,
                        }) if ms.len() == 1 => {
                            if !parsed_mods.contains(&ms[0]) {
                                parsed_mods.push(ms[0]);
                            }
                        }
                        _ => {
                            return Err(format!(
                                "modifiers may only contain shift, ctrl, alt and cmd, not {}",
                                policy::sanitize::one_line(name, 20)
                            ));
                        }
                    }
                }
                let mut focus = None;
                if !parsed_mods.is_empty() {
                    match self.keyboard_plan().await {
                        Ok((k, f))
                            if refuse_target(self.guard.self_process(), &k, true).is_none()
                                && k.app.id == t.app.id =>
                        {
                            focus = f;
                            if always.is_none()
                                && let Some(why) = target_always_ask_reason(&k, false)
                            {
                                always = Some(why.to_string());
                            }
                        }
                        _ => {
                            return Err(format!(
                                "{app_name} is not in front, so click it once without modifier keys first."
                            ));
                        }
                    }
                    let held = KeyCombo {
                        modifiers: parsed_mods.clone(),
                        key: None,
                    };
                    if let Some(why) = system_shortcut(&held, mac) {
                        always.get_or_insert_with(|| {
                            format!("{} {why}, outside the application", held.label(mac))
                        });
                    }
                }
                let clicks = (*clicks).clamp(1, 3);
                let verb = match clicks {
                    2 => "Double-click",
                    3 => "Triple-click",
                    _ if *button == MouseButton::Right => "Right-click",
                    _ => "Click",
                };
                let summary = format!("{verb} in {app_name}");
                let plan = InputPlan {
                    apps: vec![t.app.id.clone()],
                    monitor: Some(geometry.monitor.clone()),
                    shown: fmt_coord(c),
                    step: Step::Click {
                        at: p,
                        button: *button,
                        clicks,
                        modifiers: parsed_mods,
                    },
                    focus,
                };
                Ok(PlannedHandsFreeAction {
                    action_kind: "click".into(),
                    target_app: app_name,
                    always_ask_reason: always,
                    summary,
                    overlay_norm: norm_on_monitor(p, &geometry.monitor),
                    plan,
                })
            }
            HandsFreeAction::Move { coord: c } => {
                let p = geometry.to_global(c).map_err(|e| e.to_string())?;
                let t = self
                    .pointer_target(p, TOOL_MOVE)
                    .await
                    .map_err(|d| match d {
                        Described::Invalid(e) => e,
                        Described::Action(a) => a.hard_limit.unwrap_or(a.summary),
                    })?;
                let app_name = policy::sanitize::one_line(&t.app.name, 60);
                let always = target_always_ask_reason(&t, false).map(str::to_string);
                Ok(PlannedHandsFreeAction {
                    action_kind: "move".into(),
                    target_app: app_name.clone(),
                    always_ask_reason: always,
                    summary: format!("Move pointer over {app_name}"),
                    overlay_norm: norm_on_monitor(p, &geometry.monitor),
                    plan: InputPlan {
                        apps: vec![t.app.id.clone()],
                        monitor: Some(geometry.monitor.clone()),
                        shown: fmt_coord(c),
                        step: Step::Move { at: p },
                        focus: None,
                    },
                })
            }
            HandsFreeAction::Drag {
                from: cf,
                to: ct,
                button,
                duration_ms,
            } => {
                let from = geometry.to_global(cf).map_err(|e| e.to_string())?;
                let to = geometry.to_global(ct).map_err(|e| e.to_string())?;
                let err_of = |d: Described| match d {
                    Described::Invalid(e) => e,
                    Described::Action(a) => a.hard_limit.unwrap_or(a.summary),
                };
                let start = self.pointer_target(from, TOOL_DRAG).await.map_err(err_of)?;
                let end = self.pointer_target(to, TOOL_DRAG).await.map_err(err_of)?;
                for i in 1..DRAG_CHECKS {
                    let q = lerp(from, to, i as f64 / DRAG_CHECKS as f64);
                    self.pointer_target(q, TOOL_DRAG).await.map_err(err_of)?;
                }
                let mut apps = vec![start.app.id.clone()];
                let mut always = target_always_ask_reason(&start, false)
                    .or_else(|| target_always_ask_reason(&end, false))
                    .map(str::to_string);
                if end.app.id != start.app.id {
                    apps.push(end.app.id.clone());
                    always.get_or_insert_with(|| {
                        format!(
                            "drag crosses from {} to {}",
                            policy::sanitize::one_line(&start.app.name, 60),
                            policy::sanitize::one_line(&end.app.name, 60)
                        )
                    });
                }
                let app_name = policy::sanitize::one_line(&start.app.name, 60);
                Ok(PlannedHandsFreeAction {
                    action_kind: "drag".into(),
                    target_app: app_name.clone(),
                    always_ask_reason: always,
                    summary: format!("Drag in {app_name}"),
                    overlay_norm: norm_on_monitor(to, &geometry.monitor),
                    plan: InputPlan {
                        apps,
                        monitor: Some(geometry.monitor.clone()),
                        shown: format!("{} to {}", fmt_coord(cf), fmt_coord(ct)),
                        step: Step::Drag {
                            from,
                            to,
                            button: *button,
                            duration_ms: (*duration_ms).clamp(100, MAX_HOLD_MS),
                        },
                        focus: None,
                    },
                })
            }
            HandsFreeAction::Scroll { coord: c, dx, dy } => {
                let p = geometry.to_global(c).map_err(|e| e.to_string())?;
                let t = self
                    .pointer_target(p, TOOL_SCROLL)
                    .await
                    .map_err(|d| match d {
                        Described::Invalid(e) => e,
                        Described::Action(a) => a.hard_limit.unwrap_or(a.summary),
                    })?;
                let app_name = policy::sanitize::one_line(&t.app.name, 60);
                let always = target_always_ask_reason(&t, false).map(str::to_string);
                let dx = (*dx).clamp(-20, 20);
                let dy = (*dy).clamp(-20, 20);
                let dir = if dy > 0 {
                    "down"
                } else if dy < 0 {
                    "up"
                } else if dx > 0 {
                    "right"
                } else {
                    "left"
                };
                Ok(PlannedHandsFreeAction {
                    action_kind: "scroll".into(),
                    target_app: app_name.clone(),
                    always_ask_reason: always,
                    summary: format!("Scroll {dir} in {app_name}"),
                    overlay_norm: norm_on_monitor(p, &geometry.monitor),
                    plan: InputPlan {
                        apps: vec![t.app.id.clone()],
                        monitor: Some(geometry.monitor.clone()),
                        shown: fmt_coord(c),
                        step: Step::Scroll { at: p, dx, dy },
                        focus: None,
                    },
                })
            }
            HandsFreeAction::Type { text } => {
                if text.is_empty() {
                    return Err("text is empty".into());
                }
                if text.chars().count() > MAX_TYPE_CHARS {
                    return Err(format!("text is longer than {MAX_TYPE_CHARS} characters"));
                }
                text_events(text, TYPE_CHUNK)?;
                let (t, focus) = self.keyboard_plan().await?;
                if let Some(r) = refuse_target(self.guard.self_process(), &t, true) {
                    return Err(r.to_string());
                }
                let always = target_always_ask_reason(&t, true).map(str::to_string);
                let app_name = policy::sanitize::one_line(&t.app.name, 60);
                let snippet = policy::sanitize::one_line(text, 60);
                Ok(PlannedHandsFreeAction {
                    action_kind: "type".into(),
                    target_app: app_name.clone(),
                    always_ask_reason: always,
                    summary: format!("Type \"{snippet}\" in {app_name}"),
                    overlay_norm: None,
                    plan: InputPlan {
                        apps: vec![t.app.id.clone()],
                        monitor: None,
                        shown: String::new(),
                        step: Step::Type { text: text.clone() },
                        focus,
                    },
                })
            }
            HandsFreeAction::Key { combo, repeat } => {
                let parsed = parse_combo(combo)?;
                let repeat = (*repeat).clamp(1, 20);
                let label = parsed.label(mac);
                let (t, focus) = self.keyboard_plan().await?;
                if let Some(r) = refuse_target(self.guard.self_process(), &t, true) {
                    return Err(r.to_string());
                }
                let mut always = system_shortcut(&parsed, mac)
                    .map(|why| format!("{label} {why}, outside the application in front"));
                let typing = parsed.key.is_some();
                if let Some(why) = target_always_ask_reason(&t, typing) {
                    always.get_or_insert_with(|| why.to_string());
                }
                if deletes_selected_files(&parsed, mac) && crate::apps::is_file_manager(&t.app) {
                    always.get_or_insert_with(|| {
                        "in a file manager this key deletes the selected files".to_string()
                    });
                }
                let app_name = policy::sanitize::one_line(&t.app.name, 60);
                let summary = if repeat > 1 {
                    format!("Press {label} ({repeat}x) in {app_name}")
                } else {
                    format!("Press {label} in {app_name}")
                };
                Ok(PlannedHandsFreeAction {
                    action_kind: "key".into(),
                    target_app: app_name,
                    always_ask_reason: always,
                    summary,
                    overlay_norm: None,
                    plan: InputPlan {
                        apps: vec![t.app.id.clone()],
                        monitor: None,
                        shown: String::new(),
                        step: Step::Key {
                            combo: parsed,
                            repeat,
                        },
                        focus,
                    },
                })
            }
        }
    }

    /// Runs a planned Hands Free action through [`InputGuard`] under `op_lock`, enforcing
    /// the ready check (Stop hotkey / macOS active Space), stepping aside if this app's
    /// window or keyboard focus is in the way, respecting cancellation, and checking whether
    /// the user approved an always-ask target.
    pub async fn run_handsfree_action(
        &self,
        planned: &PlannedHandsFreeAction,
        approved_always_ask: bool,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<String, String> {
        if cancel.is_cancelled() {
            return Err("Stopped by the user.".into());
        }
        if planned.always_ask_reason.is_some() && !approved_always_ask {
            return Err(planned
                .always_ask_reason
                .clone()
                .unwrap_or_else(|| "This action requires your approval.".into()));
        }
        if let Some(check) = self
            .config
            .handsfree_ready_check
            .as_ref()
            .or(self.config.ready_check.as_ref())
            .cloned()
        {
            let monitor = planned.plan.monitor.clone();
            let r = tokio::select! {
                r = Self::blocking(move || check(monitor.as_ref())) => r,
                _ = cancel.cancelled() => return Err("Stopped by the user.".into()),
            };
            match r {
                Ok(Ok(())) => {}
                Ok(Err(why)) | Err(why) => {
                    return Err(format!("Hands Free cannot act right now: {why}"));
                }
            }
        }
        let lock = tokio::select! {
            l = self.op_lock.clone().lock_owned() => l,
            _ = cancel.cancelled() => return Err("Stopped by the user.".into()),
        };
        let lock = match self.config.step_aside.clone() {
            Some(aside) => {
                let guard = self.guard.clone();
                let gate = self.guard.gate();
                let plan = planned.plan.clone();
                let cancel_aside = cancel.clone();
                let step = Self::blocking(move || {
                    let r = step_aside(
                        &guard,
                        &aside,
                        HANDSFREE_ASIDE_CHAT_ID,
                        &plan,
                        true,
                        &gate,
                        &cancel_aside,
                    );
                    (lock, r)
                });
                tokio::select! {
                    r = step => match r {
                        Ok((lock, Ok(()))) => lock,
                        Ok((_, Err(refusal))) => {
                            return Err(OpError::Refused(refusal).to_string());
                        }
                        Err(e) => return Err(e),
                    },
                    _ = cancel.cancelled() => return Err("Stopped by the user.".into()),
                }
            }
            None => lock,
        };
        let guard = self.guard.clone();
        let plan = planned.plan.clone();
        let cancel_clone = cancel.clone();
        let task = tokio::task::spawn_blocking(move || {
            let _lock = lock;
            run_plan(&guard, &plan, cancel_clone, approved_always_ask)
        });
        let result = tokio::select! {
            r = task => match r {
                Ok(r) => r,
                Err(e) if e.is_panic() => Err(OpError::Input(InputError::Platform(
                    "the input step failed unexpectedly; every key and button was released".into(),
                ))),
                Err(e) => Err(OpError::Input(InputError::Platform(e.to_string()))),
            },
            _ = cancel.cancelled() => {
                let stop = self.guard.stop_handle();
                let _ = Self::blocking(move || stop.release_all_and_wait()).await;
                Err(OpError::Stopped)
            }
        };
        result.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;
    use crate::platform::fake::{FakeDesktop, FakeWindow};
    use crate::profile::SmartResize;

    fn make_server() -> (Arc<ComputerServer>, FakeDesktop) {
        let monitor = MonitorInfo {
            id: 1,
            name: "Main".into(),
            primary: true,
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            pixels_per_unit: 1.0,
            ui_scale: 1.0,
        };
        let desktop = FakeDesktop::new(vec![monitor]);
        let mine = FakeWindow::new(
            3,
            Rect::new(0.0, 700.0, 400.0, 300.0),
            999,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\harnessUI.exe"),
        );
        let mut term = FakeWindow::new(
            2,
            Rect::new(900.0, 0.0, 800.0, 600.0),
            200,
            crate::apps::AppInfo::from_windows_path(r"C:\Windows\System32\cmd.exe"),
        );
        term.console = true;
        let notes = FakeWindow::new(
            1,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            100,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\Notes.exe"),
        );
        desktop.push_front(mine);
        desktop.push_front(term);
        desktop.push_front(notes);
        let me = SelfProcess::new(999, Vec::new);
        let server = Arc::new(ComputerServer::new(
            desktop.capture(),
            desktop.injector(),
            me,
            ComputerConfig::default(),
        ));
        (server, desktop)
    }

    #[tokio::test]
    async fn capture_fast_caps_longest_edge_and_computes_fingerprint() {
        let (server, _) = make_server();
        let profile = ModelProfile {
            convention: crate::profile::Convention::Grid1000,
            resize: crate::profile::ResizeRule::Smart(SmartResize::qwen3_vl(8, 4096)),
        };
        let cap = server.capture_fast(profile, 960, true).await.unwrap();
        assert!(cap.width <= 960 && cap.height <= 960);
        assert_eq!(&cap.png[..8], b"\x89PNG\r\n\x1a\n");
        assert_ne!(cap.fingerprint, 0);
    }

    #[test]
    fn capped_target_size_preserves_aspect_on_4k_and_retina() {
        let rule = crate::profile::ResizeRule::Smart(SmartResize::qwen3_vl(8, 4096));
        for (cw, ch) in [(3840_u32, 2160_u32), (2880_u32, 1800_u32)] {
            let (w, h) = capped_target_size(rule, (cw, ch), 1408);
            assert!(w <= 1408 && h <= 1408, "exceeded max edge: {w}x{h}");
            assert_eq!(w % 32, 0, "width not aligned to 32: {w}");
            assert_eq!(h % 32, 0, "height not aligned to 32: {h}");
            let orig_aspect = f64::from(cw) / f64::from(ch);
            let out_aspect = f64::from(w) / f64::from(h);
            let rel_err = (out_aspect - orig_aspect).abs() / orig_aspect;
            assert!(
                rel_err < 0.02,
                "aspect skew too large for {cw}x{ch} -> {w}x{h}: {rel_err}"
            );
        }
        // Small SmartResize caps also stay respected.
        let tiny = crate::profile::ResizeRule::Smart(SmartResize::qwen3_vl(8, 512));
        let (w, h) = capped_target_size(tiny, (3840, 2160), 1408);
        assert!(u64::from(w) * u64::from(h) <= 512_u64 * 32 * 32);
    }

    #[tokio::test]
    async fn plan_refuses_self_app_and_flags_terminal_as_always_ask() {
        let (server, _) = make_server();
        let profile = ModelProfile {
            convention: crate::profile::Convention::Grid1000,
            resize: crate::profile::ResizeRule::Original,
        };
        let cap = server.capture_fast(profile, 1280, true).await.unwrap();

        // Point inside harnessUI (0..400, 700..1000) -> ~[100, 800] on 0..1000 grid.
        let self_err = server
            .plan_handsfree_action(
                &cap.geometry,
                &HandsFreeAction::Click {
                    coord: vec![100.0, 800.0],
                    button: MouseButton::Left,
                    clicks: 1,
                    modifiers: vec![],
                },
            )
            .await;
        assert!(self_err.is_err(), "must refuse clicking own app window");

        // Point inside Terminal (900..1700, 0..600) -> ~[650, 250] on 0..1000 grid.
        let term = server
            .plan_handsfree_action(
                &cap.geometry,
                &HandsFreeAction::Click {
                    coord: vec![650.0, 250.0],
                    button: MouseButton::Left,
                    clicks: 1,
                    modifiers: vec![],
                },
            )
            .await
            .unwrap();
        assert!(term.always_ask_reason.is_some());
        assert!(term.overlay_norm.is_some());

        // Refuses running always-ask without approval.
        let cancel = tokio_util::sync::CancellationToken::new();
        assert!(
            server
                .run_handsfree_action(&term, false, &cancel)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn plan_and_run_click_and_type_on_notes() {
        let (server, desktop) = make_server();
        let profile = ModelProfile {
            convention: crate::profile::Convention::Grid1000,
            resize: crate::profile::ResizeRule::Original,
        };
        let cap = server.capture_fast(profile, 1280, true).await.unwrap();
        let click = server
            .plan_handsfree_action(
                &cap.geometry,
                &HandsFreeAction::Click {
                    coord: vec![200.0, 250.0],
                    button: MouseButton::Left,
                    clicks: 1,
                    modifiers: vec![],
                },
            )
            .await
            .unwrap();
        assert_eq!(click.target_app, "notes");
        assert!(click.always_ask_reason.is_none());
        let cancel = tokio_util::sync::CancellationToken::new();
        let out = server
            .run_handsfree_action(&click, false, &cancel)
            .await
            .unwrap();
        assert!(out.contains("Clicked"));

        let typed = server
            .plan_handsfree_action(
                &cap.geometry,
                &HandsFreeAction::Type {
                    text: "hello world".into(),
                },
            )
            .await
            .unwrap();
        let out = server
            .run_handsfree_action(&typed, false, &cancel)
            .await
            .unwrap();
        assert!(out.contains("Typed 11"));
        assert!(!desktop.events().is_empty());
    }

    #[tokio::test]
    async fn run_handsfree_action_enforces_ready_check() {
        let monitor = MonitorInfo {
            id: 1,
            name: "Main".into(),
            primary: true,
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            pixels_per_unit: 1.0,
            ui_scale: 1.0,
        };
        let desktop = FakeDesktop::new(vec![monitor]);
        desktop.push_front(FakeWindow::new(
            1,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            100,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\Notes.exe"),
        ));
        let server = ComputerServer::new(
            desktop.capture(),
            desktop.injector(),
            SelfProcess::new(999, Vec::new),
            ComputerConfig {
                ready_check: Some(Arc::new(|_| Err("stop_hotkey_unavailable".into()))),
                ..Default::default()
            },
        );
        let profile = ModelProfile {
            convention: crate::profile::Convention::Grid1000,
            resize: crate::profile::ResizeRule::Original,
        };
        let cap = server.capture_fast(profile, 1280, true).await.unwrap();
        let click = server
            .plan_handsfree_action(
                &cap.geometry,
                &HandsFreeAction::Click {
                    coord: vec![200.0, 250.0],
                    button: MouseButton::Left,
                    clicks: 1,
                    modifiers: vec![],
                },
            )
            .await
            .unwrap();
        desktop.clear_events();
        let cancel = tokio_util::sync::CancellationToken::new();
        let err = server
            .run_handsfree_action(&click, false, &cancel)
            .await
            .unwrap_err();
        assert!(err.contains("stop_hotkey_unavailable"), "got: {err}");
        assert!(desktop.events().is_empty());

        // Dedicated handsfree_ready_check takes precedence over classic ready_check.
        let hf_server = ComputerServer::new(
            desktop.capture(),
            desktop.injector(),
            SelfProcess::new(999, Vec::new),
            ComputerConfig {
                ready_check: Some(Arc::new(|_| Err("classic_indicator_check".into()))),
                handsfree_ready_check: Some(Arc::new(|_| Ok(()))),
                ..Default::default()
            },
        );
        let out = hf_server
            .run_handsfree_action(&click, false, &cancel)
            .await
            .unwrap();
        assert!(out.contains("Clicked"));
    }

    #[tokio::test]
    async fn run_handsfree_action_steps_aside_when_configured() {
        let monitor = MonitorInfo {
            id: 1,
            name: "Main".into(),
            primary: true,
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            pixels_per_unit: 1.0,
            ui_scale: 1.0,
        };
        let desktop = FakeDesktop::new(vec![monitor]);
        let notes = FakeWindow::new(
            1,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            100,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\Notes.exe"),
        );
        let mine = FakeWindow::new(
            2,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            999,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\harnessUI.exe"),
        );
        // Notes behind harnessUI, which also holds keyboard focus.
        desktop.push_front(notes);
        desktop.push_front(mine);
        let seen_chat = Arc::new(Mutex::new(Vec::<i64>::new()));
        let seen_clone = seen_chat.clone();
        let desk_min = desktop.clone();
        let server = ComputerServer::new(
            desktop.capture(),
            desktop.injector(),
            SelfProcess::new(999, Vec::new),
            ComputerConfig {
                step_aside: Some(StepAside {
                    app_name: "harnessUI".into(),
                    minimise: Arc::new(move |chat, _| {
                        seen_clone.lock().unwrap().push(chat);
                        desk_min.minimise(2);
                    }),
                    approved_on_card: Arc::new(|_| false),
                }),
                ..Default::default()
            },
        );
        let profile = ModelProfile {
            convention: crate::profile::Convention::Grid1000,
            resize: crate::profile::ResizeRule::Original,
        };
        let cap = server.capture_fast(profile, 1280, true).await.unwrap();
        let click = server
            .plan_handsfree_action(
                &cap.geometry,
                &HandsFreeAction::Click {
                    coord: vec![200.0, 250.0],
                    button: MouseButton::Left,
                    clicks: 1,
                    modifiers: vec![],
                },
            )
            .await
            .unwrap();
        assert_eq!(click.target_app, "notes");
        let cancel = tokio_util::sync::CancellationToken::new();
        let out = server
            .run_handsfree_action(&click, false, &cancel)
            .await
            .unwrap();
        assert!(out.contains("Clicked"), "got: {out}");
        assert_eq!(*seen_chat.lock().unwrap(), vec![HANDSFREE_ASIDE_CHAT_ID]);
    }

    #[tokio::test]
    async fn yield_self_focus_transfers_focus_to_window_behind() {
        let monitor = MonitorInfo {
            id: 1,
            name: "Main".into(),
            primary: true,
            bounds: Rect::new(0.0, 0.0, 1920.0, 1080.0),
            pixels_per_unit: 1.0,
            ui_scale: 1.0,
        };
        let desktop = FakeDesktop::new(vec![monitor]);
        let notes = FakeWindow::new(
            1,
            Rect::new(0.0, 0.0, 800.0, 600.0),
            100,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\Notes.exe"),
        );
        let mine = FakeWindow::new(
            2,
            Rect::new(0.0, 0.0, 400.0, 100.0),
            999,
            crate::apps::AppInfo::from_windows_path(r"C:\Apps\harnessUI.exe"),
        );
        desktop.push_front(notes);
        desktop.push_front(mine);
        let server = ComputerServer::new(
            desktop.capture(),
            desktop.injector(),
            SelfProcess::new(999, Vec::new),
            ComputerConfig::default(),
        );
        assert_eq!(desktop.state().foreground, Some(2));
        assert!(server.yield_self_focus().await);
        assert_eq!(desktop.state().foreground, Some(1));
        // Second call when another app already has focus is a no-op returning false.
        assert!(!server.yield_self_focus().await);
    }
}
