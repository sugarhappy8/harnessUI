//! Ultra-fast async vision-action loop for Hands Free (v0.8.5).
//!
//! Designed so both **Act ("Do it")** and **Guide ("Guide me")** modes run with minimal
//! latency against any local vision model (`mmproj` / `llama-server`) or remote OpenAI/Anthropic
//! compatible vision endpoint, while enforcing:
//! - hard self-window refusal & elevated-window refusal via `computer::ComputerServer`
//! - automatic pause when the user moves the mouse (> 48px)
//! - blocking confirmation gate before sensitive apps or model-flagged risky actions
//! - live mid-task steering (`handsfree_steer`)
//! - instant cancellation via Stop button, Double-Esc, or global Stop hotkey

use std::sync::Arc;
use std::time::{Duration, Instant};

use agent::stream::StreamEvent;
use computer::{ComputerServer, HandsFreeAction, ModelProfile, MouseButton, ScreenshotGeometry};
use futures_util::StreamExt;
use tauri::{AppHandle, Manager};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::parser::{ParsedAction, normalize_coord_for_convention, parse_response};
use super::prompt::{FrameRecord, PromptInput, build_request};
use super::{
    BeginRunParams, ConfirmDecision, HandsFreeConfirmDto, HandsFreeManager, HandsFreeMode,
    HandsFreePhase, HandsFreeSettingsDto, HandsFreeSpeed, emit_state,
};
use crate::overlay::{OverlayAnnotationDto, OverlayStatePayload};

/// Minimum manual cursor movement (in global units) that triggers mouse-takeover auto-pause.
pub const MOUSE_TAKEOVER_DISTANCE: f64 = 48.0;

/// Dependencies injected into the core loop so it is 100% unit-testable on Linux using
/// `computer::platform::fake` and a loopback mock HTTP vision server.
pub struct LoopDeps {
    pub client: agent::OpenAiClient,
    pub model_id: String,
    pub profile: ModelProfile,
    pub computer: Option<Arc<ComputerServer>>,
    pub manager: HandsFreeManager,
    pub settings: HandsFreeSettingsDto,
    pub on_state: Arc<dyn Fn(&super::HandsFreeStatusDto) + Send + Sync>,
    pub on_overlay: Arc<dyn Fn(OverlayStatePayload) + Send + Sync>,
    pub on_hide_overlay: Arc<dyn Fn() + Send + Sync>,
    pub on_show_overlay: Arc<dyn Fn(Option<computer::Rect>, HandsFreeMode) + Send + Sync>,
    pub on_request_permission: Option<Arc<dyn Fn(&'static str) -> bool + Send + Sync>>,
}

const MAX_CONSECUTIVE_PARSE_ERRORS: u32 = 3;
const MAX_CONSECUTIVE_ACTION_ERRORS: u32 = 3;

fn is_screen_permission_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("screen recording")
        || lower.contains("permission")
        || lower.contains("not permitted")
        || lower.contains("tcc")
}

fn is_accessibility_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("accessibility permission")
        || lower.contains("nopermission")
        || lower.contains("axistrusted")
}

fn is_fatal_action_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    lower.contains("hands free cannot act right now")
        || lower.contains("stop_hotkey_unavailable")
        || lower.contains("overlay is not visible")
        || lower.contains("input is unavailable")
}

fn is_pointer_action(act: &ParsedAction) -> bool {
    matches!(
        act,
        ParsedAction::Click { .. }
            | ParsedAction::Move { .. }
            | ParsedAction::Drag { .. }
            | ParsedAction::Scroll { .. }
    )
}

fn coord_to_norm(
    geo: &ScreenshotGeometry,
    raw_coord: &[f64],
) -> Option<(f64, f64, Option<f64>, Option<f64>)> {
    let b = geo.monitor.bounds;
    if b.width <= 0.0 || b.height <= 0.0 {
        return None;
    }
    let coord = normalize_coord_for_convention(raw_coord, geo.convention);
    if coord.len() == 4 {
        let p1 = geo.to_global(&[coord[0], coord[1]]).ok()?;
        let p2 = geo.to_global(&[coord[2], coord[3]]).ok()?;
        let x1 = ((p1.x.min(p2.x) - b.x) / b.width).clamp(0.0, 1.0);
        let y1 = ((p1.y.min(p2.y) - b.y) / b.height).clamp(0.0, 1.0);
        let x2 = ((p1.x.max(p2.x) - b.x) / b.width).clamp(0.0, 1.0);
        let y2 = ((p1.y.max(p2.y) - b.y) / b.height).clamp(0.0, 1.0);
        return Some((x1, y1, Some((x2 - x1).max(0.02)), Some((y2 - y1).max(0.02))));
    }
    let p = geo.to_global(&coord).ok()?;
    let nx = ((p.x - b.x) / b.width).clamp(0.0, 1.0);
    let ny = ((p.y - b.y) / b.height).clamp(0.0, 1.0);
    Some((nx, ny, None, None))
}

fn to_computer_action(
    act: &ParsedAction,
    convention: computer::Convention,
) -> Option<HandsFreeAction> {
    match act {
        ParsedAction::Click {
            coord,
            double,
            right,
            modifiers,
        } => Some(HandsFreeAction::Click {
            coord: normalize_coord_for_convention(coord, convention),
            button: if *right {
                MouseButton::Right
            } else {
                MouseButton::Left
            },
            clicks: if *double { 2 } else { 1 },
            modifiers: modifiers.clone(),
        }),
        ParsedAction::Move { coord } => Some(HandsFreeAction::Move {
            coord: normalize_coord_for_convention(coord, convention),
        }),
        ParsedAction::Drag { from, to } => Some(HandsFreeAction::Drag {
            from: normalize_coord_for_convention(from, convention),
            to: normalize_coord_for_convention(to, convention),
            button: MouseButton::Left,
            duration_ms: 350,
        }),
        ParsedAction::Scroll {
            coord,
            direction,
            amount,
        } => {
            let (dx, dy) = match direction.as_str() {
                "up" => (0, -*amount),
                "left" => (-*amount, 0),
                "right" => (*amount, 0),
                _ => (0, *amount),
            };
            Some(HandsFreeAction::Scroll {
                coord: normalize_coord_for_convention(coord, convention),
                dx,
                dy,
            })
        }
        ParsedAction::Type { text } => Some(HandsFreeAction::Type { text: text.clone() }),
        ParsedAction::Key { keys, repeat } => Some(HandsFreeAction::Key {
            combo: keys.clone(),
            repeat: *repeat,
        }),
        ParsedAction::Wait { .. }
        | ParsedAction::Annotate { .. }
        | ParsedAction::Done { .. }
        | ParsedAction::AskUser { .. } => None,
    }
}

async fn call_vision_model(
    client: &agent::OpenAiClient,
    req: &agent::types::ChatRequest,
    cancel: CancellationToken,
) -> Result<(String, u64), String> {
    let started = Instant::now();
    let mut stream = client
        .stream_chat(req, cancel.clone())
        .await
        .map_err(|e| e.to_string())?;
    let mut out = String::new();
    loop {
        tokio::select! {
            _ = cancel.cancelled() => return Err("Stopped by the user.".into()),
            next = stream.next() => match next {
                Some(Ok(StreamEvent::Content(delta))) => out.push_str(&delta),
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(e.to_string()),
                None => break,
            }
        }
    }
    let elapsed_ms = started.elapsed().as_millis().min(u64::MAX as u128) as u64;
    Ok((out, elapsed_ms))
}

/// Waits until run `run_id` may go on and returns how many pauses there have been by then
/// ([`HandsFreeManager::go_ahead`]), or `None` when it was stopped.
async fn wait_while_paused(
    manager: &HandsFreeManager,
    run_id: u64,
    resume_notify: &Arc<Notify>,
    cancel: &CancellationToken,
) -> Option<u64> {
    let pauses = loop {
        let notified = resume_notify.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if let Some(pauses) = manager.go_ahead(run_id) {
            break pauses;
        }
        tokio::select! {
            _ = cancel.cancelled() => return None,
            _ = &mut notified => {}
        }
    };
    (!cancel.is_cancelled()).then_some(pauses)
}

struct OverlayGuard {
    manager: HandsFreeManager,
    run_id: u64,
    on_hide_overlay: Arc<dyn Fn() + Send + Sync>,
    hidden: bool,
}

impl OverlayGuard {
    fn hide_now(&mut self) {
        if !self.hidden {
            self.hidden = true;
            if self.manager.may_hide_overlay(self.run_id) {
                (self.on_hide_overlay)();
            }
        }
    }
}

impl Drop for OverlayGuard {
    fn drop(&mut self) {
        self.hide_now();
    }
}

/// Per-run control and goal configuration passed to [`run_loop`].
pub struct RunSpec {
    pub run_id: u64,
    pub goal: String,
    pub mode: HandsFreeMode,
    pub speed: HandsFreeSpeed,
    pub cancel: CancellationToken,
    pub resume_notify: Arc<Notify>,
    pub guide_next_notify: Arc<Notify>,
}

/// Executes a Hands Free session loop until completion, error, max steps, or cancellation.
pub async fn run_loop(deps: LoopDeps, spec: RunSpec) {
    let RunSpec {
        run_id,
        goal,
        mode,
        speed,
        cancel,
        resume_notify,
        guide_next_notify,
    } = spec;
    let Some(computer) = deps.computer.clone() else {
        if let Some(st) = deps.manager.finish(
            run_id,
            HandsFreePhase::Error,
            "Screen control isn't available on this OS.".into(),
            Some("Hands Free screen control requires macOS or Windows.".into()),
            Some("unsupported_os".into()),
        ) {
            (deps.on_state)(&st);
        }
        return;
    };

    let mut history: Vec<String> = Vec::new();
    let mut frames: Vec<FrameRecord> = Vec::new();
    let mut last_fingerprint: Option<u64> = None;
    let mut mutated_last_step = false;
    let mut last_injected_cursor: Option<computer::GlobalPoint> = None;
    // The pauses there had been when this step looked at the screen: with one more, what the
    // step planned is no longer done.
    let mut pauses: u64 = 0;
    let mut consecutive_parse_errors: u32 = 0;
    let mut consecutive_action_errors: u32 = 0;
    let mut requested_screen_perm = false;
    let mut overlay_monitor: Option<computer::Rect> = None;
    let max_steps = super::DEFAULT_MAX_STEPS;

    // Immediately yield focus away from the Hands Free pill so keyboard actions hit the user's app.
    if mode == HandsFreeMode::Act {
        let _ = computer.yield_self_focus().await;
    }

    (deps.on_show_overlay)(None, mode);
    let mut overlay_guard = OverlayGuard {
        manager: deps.manager.clone(),
        run_id,
        on_hide_overlay: deps.on_hide_overlay.clone(),
        hidden: false,
    };

    for step in 1..=max_steps {
        if cancel.is_cancelled() {
            overlay_guard.hide_now();
            return;
        }
        let Some(now) = wait_while_paused(&deps.manager, run_id, &resume_notify, &cancel).await
        else {
            overlay_guard.hide_now();
            return;
        };
        if now != pauses {
            // The user had the mouse while it was paused: that movement asks for no new pause.
            pauses = now;
            last_injected_cursor = None;
        }

        // Drain any live mid-task steering instructions from the user.
        for msg in deps.manager.drain_steering(run_id) {
            history.push(format!("user steering: {msg}"));
        }

        // Automatic pause on manual user mouse movement (Act mode only).
        if mode == HandsFreeMode::Act
            && deps.settings.pause_on_mouse_move
            && let (Some(prev), Some(now)) = (last_injected_cursor, computer.cursor_position())
        {
            let dx = now.x - prev.x;
            let dy = now.y - prev.y;
            if (dx * dx + dy * dy).sqrt() > MOUSE_TAKEOVER_DISTANCE {
                if let Some(st) = deps.manager.request_pause(Some(
                    "You moved the mouse — paused so you stay in control.".into(),
                )) {
                    (deps.on_state)(&st);
                }
                let Some(now) =
                    wait_while_paused(&deps.manager, run_id, &resume_notify, &cancel).await
                else {
                    overlay_guard.hide_now();
                    return;
                };
                pauses = now;
                last_injected_cursor = None;
            }
        }

        if step > 1 && mode == HandsFreeMode::Act {
            (deps.on_overlay)(OverlayStatePayload {
                mode: "handsfree-act".into(),
                annotations: vec![],
            });
        }

        if let Some(st) = deps.manager.update(run_id, |s| {
            s.phase = HandsFreePhase::Thinking;
            s.step_index = step;
            s.caption = if step == 1 {
                "Looking at your screen…".into()
            } else {
                format!("Step {step}: checking screen…")
            };
        }) {
            (deps.on_state)(&st);
        } else {
            overlay_guard.hide_now();
            return;
        }

        // Capture screen fast; retry once on screen permission prompt or unchanged post-action frame.
        let mut shot = match computer
            .capture_fast(deps.profile, speed.max_longest_edge(), speed.fast_resize())
            .await
        {
            Ok(c) => c,
            Err(err) => {
                if !requested_screen_perm
                    && is_screen_permission_error(&err)
                    && let Some(req_perm) = &deps.on_request_permission
                {
                    requested_screen_perm = true;
                    let _ = req_perm("screen");
                    match computer
                        .capture_fast(deps.profile, speed.max_longest_edge(), speed.fast_resize())
                        .await
                    {
                        Ok(c) => c,
                        Err(err2) => {
                            overlay_guard.hide_now();
                            if let Some(st) = deps.manager.finish(
                                run_id,
                                HandsFreePhase::Error,
                                "Screen Recording permission is needed to see your screen.".into(),
                                Some(err2),
                                Some("permissions_required".into()),
                            ) {
                                (deps.on_state)(&st);
                            }
                            return;
                        }
                    }
                } else {
                    overlay_guard.hide_now();
                    let code = if is_screen_permission_error(&err) {
                        "permissions_required"
                    } else {
                        "capture_failed"
                    };
                    if let Some(st) = deps.manager.finish(
                        run_id,
                        HandsFreePhase::Error,
                        "Could not capture the screen".into(),
                        Some(err),
                        Some(code.into()),
                    ) {
                        (deps.on_state)(&st);
                    }
                    return;
                }
            }
        };

        // Stop hid the overlay while the picture was taken: it must not come back.
        if cancel.is_cancelled() {
            overlay_guard.hide_now();
            return;
        }
        if overlay_monitor != Some(shot.monitor.bounds) {
            overlay_monitor = Some(shot.monitor.bounds);
            (deps.on_show_overlay)(Some(shot.monitor.bounds), mode);
        }

        let prev_mutated = std::mem::replace(&mut mutated_last_step, false);
        if prev_mutated && last_fingerprint == Some(shot.fingerprint) && mode == HandsFreeMode::Act
        {
            tokio::select! {
                _ = cancel.cancelled() => {
                    overlay_guard.hide_now();
                    return;
                }
                _ = tokio::time::sleep(Duration::from_millis(220)) => {}
            }
            if let Ok(retry) = computer
                .capture_fast(deps.profile, speed.max_longest_edge(), speed.fast_resize())
                .await
            {
                shot = retry;
            }
        }
        let screen_unchanged =
            should_report_screen_unchanged(prev_mutated, last_fingerprint, shot.fingerprint, mode);
        last_fingerprint = Some(shot.fingerprint);
        let cursor_model_coord = shot.cursor.and_then(|c| shot.geometry.global_to_model(c));

        frames.push(FrameRecord {
            png: shot.png,
            width: shot.width,
            height: shot.height,
        });
        let keep = speed.keep_frames().max(1);
        if frames.len() > keep {
            let drop_n = frames.len() - keep;
            frames.drain(0..drop_n);
        }

        let req = build_request(PromptInput {
            model: &deps.model_id,
            mode,
            speed,
            convention: deps.profile.convention,
            goal: &goal,
            history: &history,
            frames: &frames,
            custom_instructions: &deps.settings.custom_instructions,
            confirm_sensitive: deps.settings.confirm_sensitive,
            cursor_model_coord,
            screen_unchanged,
        });

        let (raw_reply, latency_ms) =
            match call_vision_model(&deps.client, &req, cancel.clone()).await {
                Ok(v) => v,
                Err(err) => {
                    overlay_guard.hide_now();
                    if cancel.is_cancelled() {
                        return;
                    }
                    if let Some(st) = deps.manager.finish(
                        run_id,
                        HandsFreePhase::Error,
                        "Model error".into(),
                        Some(err),
                        Some("model_error".into()),
                    ) {
                        (deps.on_state)(&st);
                    }
                    return;
                }
            };

        if let Some(st) = deps.manager.update(run_id, |s| {
            s.last_latency_ms = Some(latency_ms);
        }) {
            (deps.on_state)(&st);
        }

        // Paused while the model was thinking: its answer is about an older screen, so nothing
        // of it is done, now or after Resume.
        match wait_while_paused(&deps.manager, run_id, &resume_notify, &cancel).await {
            None => {
                overlay_guard.hide_now();
                return;
            }
            Some(now) if now != pauses => {
                pauses = now;
                last_injected_cursor = None;
                continue;
            }
            Some(_) => {}
        }

        let parsed = match parse_response(&raw_reply) {
            Ok(p) => {
                consecutive_parse_errors = 0;
                p
            }
            Err(err) => {
                let preview: String = raw_reply.chars().take(180).collect();
                tracing::warn!(step, %err, preview, "handsfree failed to parse model response");
                consecutive_parse_errors += 1;
                if consecutive_parse_errors >= MAX_CONSECUTIVE_PARSE_ERRORS {
                    overlay_guard.hide_now();
                    if let Some(st) = deps.manager.finish(
                        run_id,
                        HandsFreePhase::Error,
                        "The model returned an unreadable response.".into(),
                        Some(format!(
                            "Try another vision model or switch speed to Balanced ({err})."
                        )),
                        Some("model_parse_failed".into()),
                    ) {
                        (deps.on_state)(&st);
                    }
                    return;
                }
                if let Some(st) = deps.manager.update(run_id, |s| {
                    s.caption = "Retrying model response…".into();
                }) {
                    (deps.on_state)(&st);
                }
                history.push(format!(
                    "step {step}: invalid response ({err}); reply with compact JSON only"
                ));
                continue;
            }
        };

        if let Some(cap) = &parsed.caption
            && let Some(st) = deps.manager.update(run_id, |s| {
                s.caption = cap.clone();
            })
        {
            (deps.on_state)(&st);
        }

        // Handle Guide mode or terminal actions first.
        let mut did_pointer_action = false;
        let mut step_did_mutate = false;
        let mut emitted_acting_for_step = false;
        for (act_idx, act) in parsed.actions.iter().enumerate() {
            // Stop or Pause also ends the actions this step still had to do.
            if cancel.is_cancelled() || deps.manager.go_ahead(run_id) != Some(pauses) {
                break;
            }
            match act {
                ParsedAction::Done { message } => {
                    (deps.on_overlay)(OverlayStatePayload {
                        mode: "idle".into(),
                        annotations: vec![],
                    });
                    if let Some(st) = deps.manager.finish(
                        run_id,
                        HandsFreePhase::Done,
                        message.clone(),
                        None,
                        None,
                    ) {
                        (deps.on_state)(&st);
                    }
                    tokio::select! {
                        _ = cancel.cancelled() => {}
                        _ = tokio::time::sleep(Duration::from_millis(600)) => {}
                    }
                    overlay_guard.hide_now();
                    return;
                }
                ParsedAction::AskUser { question } => {
                    history.push(format!("step {step}: asked user — {question}"));
                    if let Some(st) = deps.manager.request_pause(Some(question.clone())) {
                        (deps.on_state)(&st);
                    }
                    if wait_while_paused(&deps.manager, run_id, &resume_notify, &cancel)
                        .await
                        .is_none()
                    {
                        overlay_guard.hide_now();
                        return;
                    }
                    // Break so the next step takes a fresh screenshot and incorporates the reply.
                    break;
                }
                ParsedAction::Annotate {
                    coord,
                    label,
                    style,
                } => {
                    if mode == HandsFreeMode::Act {
                        history.push(format!(
                            "step {step}: noted — {label} (ignored annotate in act mode)"
                        ));
                        continue;
                    }
                    consecutive_action_errors = 0;
                    let norm = coord_to_norm(&shot.geometry, coord);
                    let annotations = norm
                        .map(|(x, y, w, h)| {
                            vec![OverlayAnnotationDto {
                                id: format!("guide-{step}"),
                                kind: style.clone(),
                                x,
                                y,
                                width: w,
                                height: h,
                                label: Some(label.clone()),
                                step: Some(step),
                            }]
                        })
                        .unwrap_or_default();
                    (deps.on_overlay)(OverlayStatePayload {
                        mode: "handsfree-guide".into(),
                        annotations,
                    });
                    if let Some(st) = deps.manager.enter_guiding(run_id, label.clone()) {
                        (deps.on_state)(&st);
                    } else {
                        overlay_guard.hide_now();
                        return;
                    }
                    history.push(format!("step {step}: guided user — {label}"));
                    // Wait for user to click "Next step", steer, or Stop.
                    loop {
                        let notified = guide_next_notify.notified();
                        tokio::pin!(notified);
                        notified.as_mut().enable();
                        if deps.manager.take_guide_next(run_id) {
                            break;
                        }
                        if !deps.manager.is_current_run(run_id) {
                            overlay_guard.hide_now();
                            return;
                        }
                        tokio::select! {
                            _ = cancel.cancelled() => {
                                overlay_guard.hide_now();
                                return;
                            }
                            _ = &mut notified => {}
                        }
                    }
                    continue;
                }
                ParsedAction::Wait { ms } => {
                    tokio::select! {
                        _ = cancel.cancelled() => {
                            overlay_guard.hide_now();
                            return;
                        }
                        _ = tokio::time::sleep(Duration::from_millis(*ms)) => {}
                    }
                }
                _ => {
                    if mode == HandsFreeMode::Guide {
                        // Never inject mouse/keyboard events in Guide mode.
                        history.push(format!(
                            "step {step}: ignored non-annotate action in guide mode"
                        ));
                        continue;
                    }
                    if is_pointer_action(act) && did_pointer_action {
                        history.push(format!(
                            "step {step}: deferred extra pointer action until fresh screenshot"
                        ));
                        break;
                    }
                    let Some(hf_action) = to_computer_action(act, shot.geometry.convention) else {
                        continue;
                    };
                    let planned = match computer
                        .plan_handsfree_action(&shot.geometry, &hf_action)
                        .await
                    {
                        Ok(p) => p,
                        Err(refusal) => {
                            consecutive_action_errors += 1;
                            let hint = if refusal.to_ascii_lowercase().contains("keyboard focus") {
                                " Hint: click the target window first before typing or pressing keys."
                            } else {
                                ""
                            };
                            history.push(format!("step {step}: refused — {refusal}{hint}"));
                            if consecutive_action_errors >= MAX_CONSECUTIVE_ACTION_ERRORS {
                                overlay_guard.hide_now();
                                if let Some(st) = deps.manager.finish(
                                    run_id,
                                    HandsFreePhase::Error,
                                    "Could not complete that action".into(),
                                    Some(refusal),
                                    Some("action_refused".into()),
                                ) {
                                    (deps.on_state)(&st);
                                }
                                return;
                            }
                            if let Some(st) = deps.manager.update(run_id, |s| {
                                s.caption = refusal.clone();
                            }) {
                                (deps.on_state)(&st);
                            }
                            // What follows was planned for after this action: typing would go
                            // to whatever has the keyboard now.
                            break;
                        }
                    };

                    // Show visual ring / ripple on the click-through overlay before acting.
                    if let Some((nx, ny)) = planned.overlay_norm {
                        (deps.on_overlay)(OverlayStatePayload {
                            mode: "handsfree-act".into(),
                            annotations: vec![OverlayAnnotationDto {
                                id: format!("act-{step}"),
                                kind: if planned.action_kind == "click" {
                                    "ripple".into()
                                } else {
                                    "ring".into()
                                },
                                x: nx,
                                y: ny,
                                width: None,
                                height: None,
                                label: parsed
                                    .caption
                                    .clone()
                                    .or_else(|| Some(planned.summary.clone())),
                                step: Some(step),
                            }],
                        });
                    }

                    // When confirm_sensitive is off (default), execute seamlessly without nagging;
                    // when turned on in Settings, pause on always-ask / model-flagged actions.
                    let needs_confirm = deps.settings.confirm_sensitive
                        && (planned.always_ask_reason.is_some() || parsed.confirm);
                    let mut approved_always = !deps.settings.confirm_sensitive;
                    if needs_confirm {
                        let reason = planned
                            .always_ask_reason
                            .clone()
                            .or_else(|| parsed.confirm_reason.clone())
                            .unwrap_or_else(|| "This action may make an important change.".into());
                        let dto = HandsFreeConfirmDto {
                            id: format!(
                                "confirm-{run_id}-{step}-{}",
                                uuid::Uuid::new_v4().simple()
                            ),
                            summary: planned.summary.clone(),
                            reason,
                            target_app: planned.target_app.clone(),
                            action_kind: planned.action_kind.clone(),
                        };
                        let Some((rx, st)) = deps.manager.set_pending_confirm(run_id, dto) else {
                            overlay_guard.hide_now();
                            return;
                        };
                        (deps.on_state)(&st);
                        let decision = tokio::select! {
                            _ = cancel.cancelled() => ConfirmDecision::Stop,
                            res = rx => res.unwrap_or(ConfirmDecision::Stop),
                        };
                        // The user moved the mouse to answer.
                        last_injected_cursor = None;
                        match decision {
                            ConfirmDecision::Allow => approved_always = true,
                            ConfirmDecision::Skip => {
                                history
                                    .push(format!("step {step}: user skipped {}", planned.summary));
                                // The rest of the step was planned for after this action.
                                break;
                            }
                            ConfirmDecision::Stop => {
                                overlay_guard.hide_now();
                                return;
                            }
                        }
                    } else if !emitted_acting_for_step {
                        emitted_acting_for_step = true;
                        if let Some(st) = deps.manager.update(run_id, |s| {
                            s.phase = HandsFreePhase::Acting;
                            s.caption = parsed
                                .caption
                                .clone()
                                .unwrap_or_else(|| planned.summary.clone());
                        }) {
                            (deps.on_state)(&st);
                        }
                    }

                    let Some(input) = deps.manager.begin_input(run_id, pauses) else {
                        break;
                    };
                    match computer
                        .run_handsfree_action(&planned, approved_always, &input)
                        .await
                    {
                        Ok(result_msg) => {
                            consecutive_action_errors = 0;
                            step_did_mutate = true;
                            if is_pointer_action(act) {
                                did_pointer_action = true;
                            }
                            last_injected_cursor = computer.cursor_position();
                            history.push(format!("step {step}: {result_msg}"));

                            let next_will_run =
                                parsed.actions.get(act_idx + 1).is_some_and(|next| {
                                    !(is_pointer_action(next) && did_pointer_action)
                                        && !matches!(
                                            next,
                                            ParsedAction::Done { .. }
                                                | ParsedAction::AskUser { .. }
                                                | ParsedAction::Annotate { .. }
                                                | ParsedAction::Wait { .. }
                                        )
                                });
                            if next_will_run {
                                tokio::select! {
                                    _ = cancel.cancelled() => {
                                        overlay_guard.hide_now();
                                        return;
                                    }
                                    _ = tokio::time::sleep(Duration::from_millis(speed.inter_action_ms())) => {}
                                }
                            }
                        }
                        Err(err) => {
                            if cancel.is_cancelled() {
                                overlay_guard.hide_now();
                                return;
                            }
                            if input.is_cancelled() {
                                step_did_mutate = true;
                                history.push(format!(
                                    "step {step}: the user paused during {}, it may be half done",
                                    planned.summary
                                ));
                                break;
                            }
                            if is_accessibility_error(&err) {
                                if let Some(req_perm) = &deps.on_request_permission {
                                    let _ = req_perm("accessibility");
                                }
                                overlay_guard.hide_now();
                                if let Some(st) = deps.manager.finish(
                                    run_id,
                                    HandsFreePhase::Error,
                                    "Accessibility permission is needed to control apps.".into(),
                                    Some(err),
                                    Some("permissions_required".into()),
                                ) {
                                    (deps.on_state)(&st);
                                }
                                return;
                            }
                            if is_fatal_action_error(&err) {
                                overlay_guard.hide_now();
                                if let Some(st) = deps.manager.finish(
                                    run_id,
                                    HandsFreePhase::Error,
                                    "Hands Free couldn't act right now.".into(),
                                    Some(err),
                                    Some("action_unavailable".into()),
                                ) {
                                    (deps.on_state)(&st);
                                }
                                return;
                            }
                            consecutive_action_errors += 1;
                            tracing::warn!(step, %err, "handsfree action failed");
                            if consecutive_action_errors >= MAX_CONSECUTIVE_ACTION_ERRORS {
                                overlay_guard.hide_now();
                                if let Some(st) = deps.manager.finish(
                                    run_id,
                                    HandsFreePhase::Error,
                                    "Action failed repeatedly".into(),
                                    Some(err),
                                    Some("action_failed".into()),
                                ) {
                                    (deps.on_state)(&st);
                                }
                                return;
                            }
                            if let Some(st) = deps.manager.update(run_id, |s| {
                                s.caption = err.clone();
                            }) {
                                (deps.on_state)(&st);
                            }
                            history.push(format!("step {step}: failed — {err}"));
                            break;
                        }
                    }
                }
            }
        }

        mutated_last_step = step_did_mutate;
        if mode == HandsFreeMode::Act && step_did_mutate {
            tokio::select! {
                _ = cancel.cancelled() => {
                    overlay_guard.hide_now();
                    return;
                }
                _ = tokio::time::sleep(Duration::from_millis(speed.settle_ms())) => {}
            }
        }
    }

    overlay_guard.hide_now();
    if let Some(st) = deps.manager.finish(
        run_id,
        HandsFreePhase::Done,
        "Reached the step limit — ask me to continue if needed.".into(),
        None,
        None,
    ) {
        (deps.on_state)(&st);
    }
}

fn should_report_screen_unchanged(
    prev_mutated: bool,
    last_fingerprint: Option<u64>,
    current_fingerprint: u64,
    mode: HandsFreeMode,
) -> bool {
    prev_mutated && last_fingerprint == Some(current_fingerprint) && mode == HandsFreeMode::Act
}

fn reset_loading_phase(app: &AppHandle, manager: &HandsFreeManager, mark: u64) {
    if let Some(reset) = manager.end_loading(mark) {
        emit_state(app, &reset);
    }
}

/// Resolves the loaded local vision model (auto-loading the first installed vision model when
/// no model is currently running) and builds [`LoopDeps`] from the live Tauri app. Nothing
/// starts when the user pressed Stop or hid the pill since `mark`
/// ([`HandsFreeManager::run_mark`]).
pub async fn spawn_for_app(
    app: AppHandle,
    mark: u64,
    goal: String,
    mode: HandsFreeMode,
    speed: HandsFreeSpeed,
    settings: HandsFreeSettingsDto,
) -> Result<super::HandsFreeStatusDto, crate::error::AppError> {
    let state = app.state::<crate::state::AppState>();
    let manager = app.state::<HandsFreeManager>().inner().clone();
    let mut rt = state.runtime.status();
    let mut set_loading_phase = false;

    // Auto-load an installed vision model if nothing is loaded yet.
    if matches!(rt.state, crate::dto::RuntimeStateDto::Stopped) {
        let rows = state.store.list_models().await.unwrap_or_default();
        let mut chosen_path: Option<(String, String)> = None;
        for row in rows {
            if crate::models_cmd::load_plan_has_mmproj(&state, &row.path).await {
                chosen_path = Some((row.path, row.file_name));
                break;
            }
        }
        if let Some((path, name)) = chosen_path {
            set_loading_phase = true;
            let Some(loading_status) = manager.begin_loading(mark, format!("Loading {name}…"))
            else {
                return Ok(manager.snapshot());
            };
            emit_state(&app, &loading_status);
            let loaded = crate::models_cmd::load_local_model_for_connect(&app, path).await;
            if manager.run_mark() != mark {
                // Stopped while it loaded: the task is over, whatever the load did.
                return Ok(manager.snapshot());
            }
            if let Err(err) = loaded {
                reset_loading_phase(&app, &manager, mark);
                return Err(err);
            }
            rt = state.runtime.status();
        }
    }

    if !matches!(rt.state, crate::dto::RuntimeStateDto::Ready) {
        if set_loading_phase {
            reset_loading_phase(&app, &manager, mark);
        }
        return Err(crate::error::AppError::new(
            "vision_required",
            "Load a vision model first to use Hands Free.",
            "Pick one of your installed vision models below or browse vision models.",
            String::new(),
        ));
    }
    if !rt.vision {
        if set_loading_phase {
            reset_loading_phase(&app, &manager, mark);
        }
        return Err(crate::error::AppError::new(
            "vision_required",
            "This model can't see the screen yet.",
            "Load a model with vision (mmproj) so Hands Free can see your screen.",
            String::new(),
        ));
    }

    let (base_url, api_key, model_path, _n_ctx) = match state.runtime.endpoint().await {
        Some(ep) => ep,
        None => {
            if set_loading_phase {
                reset_loading_phase(&app, &manager, mark);
            }
            return Err(crate::error::AppError::new(
                "vision_required",
                "No local vision server is running.",
                "Load a vision model first.",
                String::new(),
            ));
        }
    };
    let model_id = model_path.to_string_lossy().to_string();
    let client = match crate::runtime_manager::local_client(base_url, api_key) {
        Ok(c) => c,
        Err(err) => {
            if set_loading_phase {
                reset_loading_phase(&app, &manager, mark);
            }
            return Err(err);
        }
    };

    let model_ref = rt
        .model_path
        .as_deref()
        .map(|p| format!("local:{p}"))
        .unwrap_or_else(|| model_id.clone());
    let chosen_profile = crate::computer_cmd::profile_for(&state, &model_ref).await;
    let model_name = rt.model_name.or_else(|| {
        rt.model_path.as_deref().and_then(|p| {
            std::path::Path::new(p)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
        })
    });

    let computer = app
        .try_state::<crate::computer_cmd::ComputerHandle>()
        .and_then(|c| c.0.clone());
    let computer_available = computer.is_some();
    let (sr_ok, ax_ok) = super::current_macos_permissions();

    let begun = manager.begin_run_since(
        mark,
        BeginRunParams {
            goal: goal.clone(),
            mode,
            speed,
            model_name,
            supports_vision: true,
            computer_available,
            speak_status: settings.speak_status,
        },
    );
    let Some((run_id, cancel, resume_notify, guide_next_notify)) = begun else {
        return Ok(manager.snapshot());
    };
    let busy_guard = crate::runtime_manager::use_local_model(
        &state,
        &model_ref,
        crate::state::BusyKind::ChatTurn,
        &cancel,
    );
    {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.status.screen_recording_granted = sr_ok;
        g.status.accessibility_granted = ax_ok;
    }
    let initial = manager.snapshot();
    emit_state(&app, &initial);

    let app_state = app.clone();
    let app_ov = app.clone();
    let app_hide = app.clone();
    let app_show = app.clone();
    let app_perm = app.clone();
    let deps = LoopDeps {
        client,
        model_id,
        profile: chosen_profile.profile,
        computer,
        manager,
        settings,
        on_state: Arc::new(move |st| emit_state(&app_state, st)),
        on_overlay: Arc::new(move |payload| crate::overlay::emit_annotations(&app_ov, payload)),
        on_hide_overlay: Arc::new(move || crate::overlay::hide_handsfree(&app_hide)),
        on_show_overlay: Arc::new(move |bounds, m| {
            let shown = match bounds {
                Some(b) => crate::overlay::show_handsfree_for_bounds(&app_show, b, m),
                None => crate::overlay::show_handsfree(&app_show, None, m),
            };
            if !shown {
                tracing::warn!(mode = ?m, "handsfree overlay was not shown");
            }
        }),
        on_request_permission: Some(Arc::new(move |kind| {
            #[cfg(target_os = "macos")]
            {
                let (tx, rx) = std::sync::mpsc::sync_channel::<bool>(1);
                let kind_owned = kind.to_string();
                if app_perm
                    .run_on_main_thread(move || {
                        let granted = match kind_owned.as_str() {
                            "screen" => computer::request_screen_recording(),
                            "accessibility" => computer::request_accessibility(),
                            _ => false,
                        };
                        let _ = tx.send(granted);
                    })
                    .is_err()
                {
                    return false;
                }
                rx.recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap_or(false)
            }
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (&app_perm, kind);
                true
            }
        })),
    };

    let aside_app = app.clone();
    let aside_turn = crate::computer_cmd::handsfree_started();
    tokio::spawn(async move {
        struct AsideGuard {
            app: AppHandle,
            turn: u64,
        }
        impl Drop for AsideGuard {
            fn drop(&mut self) {
                crate::computer_cmd::handsfree_ended(&self.app, self.turn);
            }
        }
        let _busy = busy_guard;
        let _aside = AsideGuard {
            app: aside_app,
            turn: aside_turn,
        };
        run_loop(
            deps,
            RunSpec {
                run_id,
                goal,
                mode,
                speed,
                cancel,
                resume_notify,
                guide_next_notify,
            },
        )
        .await;
    });

    Ok(initial)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_unchanged_requires_prior_mutating_action_in_act_mode() {
        assert!(!should_report_screen_unchanged(
            false,
            Some(42),
            42,
            HandsFreeMode::Act
        ));
        assert!(should_report_screen_unchanged(
            true,
            Some(42),
            42,
            HandsFreeMode::Act
        ));
        assert!(!should_report_screen_unchanged(
            true,
            Some(42),
            99,
            HandsFreeMode::Act
        ));
        assert!(!should_report_screen_unchanged(
            true,
            Some(42),
            42,
            HandsFreeMode::Guide
        ));
        assert!(!should_report_screen_unchanged(
            true,
            None,
            42,
            HandsFreeMode::Act
        ));
    }
}
