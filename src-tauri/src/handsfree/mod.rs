//! Hands Free (v0.8.5): HarnessUI's fast, local-first desktop autopilot and visual screen guide.
//!
//! Works with any vision-capable local (`mmproj` / `llama-server`) or remote model using
//! [`computer::auto_profile_with`] for automatic coordinate mapping. All safety rules,
//! self-window refusal, sensitive-app confirmations, mouse-takeover auto-pause, and input
//! injection stay strictly inside trusted Rust.

pub mod commands;
pub mod loop_runner;
pub mod parser;
pub mod prompt;
pub mod voice;
pub mod window;

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Notify, oneshot};
use tokio_util::sync::CancellationToken;

/// Window label declared in `tauri.conf.json` and `capabilities/handsfree.json`.
pub const HANDSFREE_WINDOW: &str = "handsfree";

/// Emitted to `handsfree` and `main` whenever Hands Free session state changes.
pub const HANDSFREE_STATE_EVENT: &str = "handsfree-state";

/// Emitted to `handsfree` when the floating pill opens.
pub const HANDSFREE_OPENED_EVENT: &str = "handsfree-opened";

/// Emitted to `handsfree` when the floating pill hides so it releases the microphone.
pub const HANDSFREE_CLOSED_EVENT: &str = "handsfree-closed";

/// Emitted to `main` when the pill asks the main window to open Models, Voice, or Settings.
pub const HANDSFREE_OPEN_MAIN_EVENT: &str = "handsfree-open-main";

/// Settings key for the Hands Free global shortcut (absent = off by default).
pub const HANDSFREE_HOTKEY_SETTING: &str = "handsFreeHotkey";

/// Settings key for the JSON-serialized [`HandsFreeSettingsDto`].
pub const HANDSFREE_SETTINGS_SETTING: &str = "handsFreeSettings";

/// Maximum steps per Hands Free task before stopping automatically.
pub const DEFAULT_MAX_STEPS: u32 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HandsFreeMode {
    /// "Do it": clicks, types, drags, and scrolls directly with live visual feedback.
    #[default]
    Act,
    /// "Guide me": never touches mouse/keyboard; draws highlights and callouts on screen.
    Guide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HandsFreeSpeed {
    /// 1152px max edge, bicubic resize, 1 frame in context, snappy settle timing.
    Turbo,
    /// 1408px max edge, bicubic resize, 2 frames in context — balanced accuracy and speed.
    #[default]
    Balanced,
    /// 1664px max edge, bicubic resize, 2 frames in context — best for dense small UI text.
    Sharp,
}

impl HandsFreeSpeed {
    pub fn max_longest_edge(self) -> u32 {
        match self {
            Self::Turbo => 1152,
            Self::Balanced => 1408,
            Self::Sharp => 1664,
        }
    }

    pub fn fast_resize(self) -> bool {
        // Always use Catmull-Rom bicubic to match llama.cpp's Qwen-family preprocessor and keep
        // small UI buttons and text crisp across all speeds.
        false
    }

    pub fn settle_ms(self) -> u64 {
        match self {
            Self::Turbo => 260,
            Self::Balanced => 420,
            Self::Sharp => 550,
        }
    }

    pub fn inter_action_ms(self) -> u64 {
        match self {
            Self::Turbo => 140,
            Self::Balanced => 200,
            Self::Sharp => 250,
        }
    }

    pub fn max_tokens(self) -> u32 {
        match self {
            Self::Turbo => 448,
            Self::Balanced => 512,
            Self::Sharp => 640,
        }
    }

    pub fn keep_frames(self) -> usize {
        match self {
            Self::Turbo => 1,
            Self::Balanced | Self::Sharp => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum HandsFreePhase {
    #[default]
    Idle,
    Listening,
    Thinking,
    Acting,
    Guiding,
    Confirming,
    Paused,
    Done,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConfirmDecision {
    Allow,
    Skip,
    Stop,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandsFreeConfirmDto {
    pub id: String,
    pub summary: String,
    pub reason: String,
    pub target_app: String,
    pub action_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandsFreeSettingsDto {
    #[serde(default)]
    pub shortcut: Option<String>,
    /// Why the shortcut does nothing, when it could not be registered. Never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut_error: Option<String>,
    #[serde(default)]
    pub default_mode: HandsFreeMode,
    #[serde(default)]
    pub speed: HandsFreeSpeed,
    #[serde(default = "yes")]
    pub pause_on_mouse_move: bool,
    #[serde(default)]
    pub confirm_sensitive: bool,
    #[serde(default = "yes")]
    pub speak_status: bool,
    #[serde(default)]
    pub custom_instructions: String,
}

fn yes() -> bool {
    true
}

impl Default for HandsFreeSettingsDto {
    fn default() -> Self {
        Self {
            shortcut: None,
            shortcut_error: None,
            default_mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Balanced,
            pause_on_mouse_move: true,
            confirm_sensitive: false,
            speak_status: true,
            custom_instructions: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandsFreeStatusDto {
    pub phase: HandsFreePhase,
    pub mode: HandsFreeMode,
    pub speed: HandsFreeSpeed,
    pub goal: String,
    pub step_index: u32,
    pub max_steps: u32,
    pub caption: String,
    pub last_latency_ms: Option<u64>,
    pub model_name: Option<String>,
    pub supports_vision: bool,
    pub computer_available: bool,
    #[serde(default = "yes")]
    pub screen_recording_granted: bool,
    #[serde(default = "yes")]
    pub accessibility_granted: bool,
    pub pending_confirmation: Option<HandsFreeConfirmDto>,
    pub paused_reason: Option<String>,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub guide_message: Option<String>,
    pub speak_status: bool,
    #[serde(default)]
    pub speech_ready: bool,
    #[serde(default)]
    pub speech_model_name: Option<String>,
    #[serde(default)]
    pub speech_loaded: bool,
    #[serde(default)]
    pub speech_loading: bool,
    #[serde(default)]
    pub speech_downloading: bool,
    #[serde(default)]
    pub speech_offer_name: Option<String>,
    #[serde(default)]
    pub speech_offer_bytes: Option<u64>,
    #[serde(default)]
    pub voice_ready: bool,
    #[serde(default)]
    pub voice_model_name: Option<String>,
    #[serde(default)]
    pub voice_loaded: bool,
    #[serde(default)]
    pub voice_loading: bool,
    #[serde(default)]
    pub voice_downloading: bool,
    #[serde(default)]
    pub voice_offer_name: Option<String>,
    #[serde(default)]
    pub voice_offer_bytes: Option<u64>,
}

impl Default for HandsFreeStatusDto {
    fn default() -> Self {
        Self {
            phase: HandsFreePhase::Idle,
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Balanced,
            goal: String::new(),
            step_index: 0,
            max_steps: DEFAULT_MAX_STEPS,
            caption: String::new(),
            last_latency_ms: None,
            model_name: None,
            supports_vision: false,
            computer_available: cfg!(any(target_os = "windows", target_os = "macos")),
            screen_recording_granted: true,
            accessibility_granted: true,
            pending_confirmation: None,
            paused_reason: None,
            error: None,
            error_code: None,
            guide_message: None,
            speak_status: true,
            speech_ready: false,
            speech_model_name: None,
            speech_loaded: false,
            speech_loading: false,
            speech_downloading: false,
            speech_offer_name: None,
            speech_offer_bytes: None,
            voice_ready: false,
            voice_model_name: None,
            voice_loaded: false,
            voice_loading: false,
            voice_downloading: false,
            voice_offer_name: None,
            voice_offer_bytes: None,
        }
    }
}

/// Returns `(screen_recording_granted, accessibility_granted)` on macOS, or `(true, true)`
/// elsewhere (passive preflight check; shows no system prompt).
pub(crate) fn current_macos_permissions() -> (bool, bool) {
    #[cfg(target_os = "macos")]
    {
        (
            computer::screen_recording_granted(),
            computer::accessibility_granted(),
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        (true, true)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandsFreeVisionModelDto {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub loaded: bool,
}

pub(crate) struct PendingConfirm {
    pub id: String,
    pub tx: oneshot::Sender<ConfirmDecision>,
}

pub(crate) struct Inner {
    pub status: HandsFreeStatusDto,
    pub run_id: u64,
    pub cancel: Option<CancellationToken>,
    pub steering: VecDeque<String>,
    pub pending_confirm: Option<PendingConfirm>,
    pub pause_requested: bool,
    /// How many times the user (or the loop) asked for a pause. An answer or a plan made
    /// before a pause no longer counts after it.
    pub pauses: u64,
    /// Stops the action being sent to the computer right now; Pause cancels it.
    pub input_cancel: Option<CancellationToken>,
    /// A task was given and its model is still loading: there is no run to cancel yet, but
    /// Stop and Pause already count.
    pub starting: bool,
    pub guide_next_ready: bool,
    pub resume_notify: Arc<Notify>,
    pub guide_next_notify: Arc<Notify>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            status: HandsFreeStatusDto::default(),
            run_id: 0,
            cancel: None,
            steering: VecDeque::new(),
            pending_confirm: None,
            pause_requested: false,
            pauses: 0,
            input_cancel: None,
            starting: false,
            guide_next_ready: false,
            resume_notify: Arc::new(Notify::new()),
            guide_next_notify: Arc::new(Notify::new()),
        }
    }
}

fn reset_locked(g: &mut Inner) {
    g.run_id = g.run_id.wrapping_add(1);
    if let Some(c) = g.cancel.take() {
        c.cancel();
    }
    if let Some(pending) = g.pending_confirm.take() {
        let _ = pending.tx.send(ConfirmDecision::Stop);
    }
    g.steering.clear();
    g.pause_requested = false;
    g.input_cancel = None;
    g.starting = false;
    g.guide_next_ready = false;
    g.resume_notify.notify_waiters();
    g.guide_next_notify.notify_waiters();
    g.status.phase = HandsFreePhase::Idle;
    g.status.pending_confirmation = None;
    g.status.paused_reason = None;
    g.status.error = None;
    g.status.error_code = None;
    g.status.guide_message = None;
    g.status.caption = String::new();
}

/// A new run: its id, its cancellation, and what Resume and Next step wake.
pub type BegunRun = (u64, CancellationToken, Arc<Notify>, Arc<Notify>);

/// Parameters for starting a new Hands Free session run.
pub struct BeginRunParams {
    pub goal: String,
    pub mode: HandsFreeMode,
    pub speed: HandsFreeSpeed,
    pub model_name: Option<String>,
    pub supports_vision: bool,
    pub computer_available: bool,
    pub speak_status: bool,
}

/// Managed session controller for Hands Free.
#[derive(Clone, Default)]
pub struct HandsFreeManager {
    pub(crate) inner: Arc<Mutex<Inner>>,
}

impl HandsFreeManager {
    pub fn snapshot(&self) -> HandsFreeStatusDto {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status
            .clone()
    }

    pub fn apply_voice_snapshot(&self, snap: &voice::HandsFreeVoiceSnapshot) -> HandsFreeStatusDto {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.status.speech_ready = snap.speech_ready;
        g.status.speech_model_name = snap.speech_model_name.clone();
        g.status.speech_loaded = snap.speech_loaded;
        g.status.speech_loading = snap.speech_loading;
        g.status.speech_downloading = snap.speech_downloading;
        g.status.speech_offer_name = snap.speech_offer_name.clone();
        g.status.speech_offer_bytes = snap.speech_offer_bytes;
        g.status.voice_ready = snap.voice_ready;
        g.status.voice_model_name = snap.voice_model_name.clone();
        g.status.voice_loaded = snap.voice_loaded;
        g.status.voice_loading = snap.voice_loading;
        g.status.voice_downloading = snap.voice_downloading;
        g.status.voice_offer_name = snap.voice_offer_name.clone();
        g.status.voice_offer_bytes = snap.voice_offer_bytes;
        g.status.clone()
    }

    /// What [`Self::begin_run_since`] compares: it changes with every Stop, every new run and
    /// each time the pill is hidden.
    pub fn run_mark(&self) -> u64 {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).run_id
    }

    /// Shows `caption` while the model of a new task loads. `None` when the user pressed
    /// Stop since `mark`.
    pub fn begin_loading(&self, mark: u64, caption: String) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != mark {
            return None;
        }
        g.starting = true;
        if !g.pause_requested {
            g.status.phase = HandsFreePhase::Thinking;
            g.status.caption = caption;
            g.status.paused_reason = None;
        }
        Some(g.status.clone())
    }

    /// The task whose model was loading will not start. `None` when nothing was loading for
    /// it any more.
    pub fn end_loading(&self, mark: u64) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != mark || !g.starting {
            return None;
        }
        g.starting = false;
        g.pause_requested = false;
        g.status.phase = HandsFreePhase::Idle;
        g.status.caption.clear();
        g.status.paused_reason = None;
        Some(g.status.clone())
    }

    /// Begins a run, unless the user pressed Stop (or another run began) since `mark`.
    pub fn begin_run_since(&self, mark: u64, params: BeginRunParams) -> Option<BegunRun> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.run_id == mark).then(|| Self::begin_locked(&mut g, params))
    }

    #[cfg(test)]
    pub fn begin_run(&self, params: BeginRunParams) -> BegunRun {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Self::begin_locked(&mut g, params)
    }

    fn begin_locked(g: &mut Inner, params: BeginRunParams) -> BegunRun {
        // Pause pressed while the model loaded: the run begins paused.
        let paused = g.starting && g.pause_requested;
        g.starting = false;
        g.input_cancel = None;
        if let Some(old_cancel) = g.cancel.take() {
            old_cancel.cancel();
        }
        if let Some(pending) = g.pending_confirm.take() {
            let _ = pending.tx.send(ConfirmDecision::Stop);
        }
        g.run_id = g.run_id.wrapping_add(1);
        let run_id = g.run_id;
        let cancel = CancellationToken::new();
        g.cancel = Some(cancel.clone());
        g.steering.clear();
        g.pause_requested = paused;
        g.guide_next_ready = false;
        g.resume_notify = Arc::new(Notify::new());
        g.guide_next_notify = Arc::new(Notify::new());
        let prev = g.status.clone();
        g.status = HandsFreeStatusDto {
            phase: HandsFreePhase::Thinking,
            mode: params.mode,
            speed: params.speed,
            goal: params.goal,
            step_index: 0,
            max_steps: DEFAULT_MAX_STEPS,
            caption: "Looking at your screen…".into(),
            last_latency_ms: None,
            model_name: params.model_name,
            supports_vision: params.supports_vision,
            computer_available: params.computer_available,
            screen_recording_granted: prev.screen_recording_granted,
            accessibility_granted: prev.accessibility_granted,
            pending_confirmation: None,
            paused_reason: None,
            error: None,
            error_code: None,
            guide_message: None,
            speak_status: params.speak_status,
            speech_ready: prev.speech_ready,
            speech_model_name: prev.speech_model_name,
            speech_loaded: prev.speech_loaded,
            speech_loading: prev.speech_loading,
            speech_downloading: prev.speech_downloading,
            speech_offer_name: prev.speech_offer_name,
            speech_offer_bytes: prev.speech_offer_bytes,
            voice_ready: prev.voice_ready,
            voice_model_name: prev.voice_model_name,
            voice_loaded: prev.voice_loaded,
            voice_loading: prev.voice_loading,
            voice_downloading: prev.voice_downloading,
            voice_offer_name: prev.voice_offer_name,
            voice_offer_bytes: prev.voice_offer_bytes,
        };
        if paused {
            g.status.phase = HandsFreePhase::Paused;
            g.status.caption = "Paused".into();
            g.status.paused_reason = prev.paused_reason;
        }
        (
            run_id,
            cancel,
            g.resume_notify.clone(),
            g.guide_next_notify.clone(),
        )
    }

    /// Changes the shown status of run `run_id`. A pause the user asked for stays shown until
    /// it ends, or there would be no Resume to press.
    pub fn update<F: FnOnce(&mut HandsFreeStatusDto)>(
        &self,
        run_id: u64,
        f: F,
    ) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return None;
        }
        let paused = (g.pause_requested && g.status.phase == HandsFreePhase::Paused)
            .then(|| g.status.caption.clone());
        f(&mut g.status);
        if let Some(caption) = paused {
            g.status.phase = HandsFreePhase::Paused;
            g.status.caption = caption;
        }
        Some(g.status.clone())
    }

    pub fn is_current_run(&self, run_id: u64) -> bool {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.run_id == run_id
    }

    /// Whether run `run_id` may hide the overlay as it ends: not when a newer run shows it.
    pub fn may_hide_overlay(&self, run_id: u64) -> bool {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.run_id == run_id || g.cancel.is_none()
    }

    pub fn push_steer(&self, instruction: String) -> Option<HandsFreeStatusDto> {
        let trimmed = instruction.trim().to_string();
        if trimmed.is_empty() {
            return None;
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.cancel.as_ref()?;
        g.steering.push_back(trimmed);
        g.status.caption = "Got it — adjusting course…".into();
        g.guide_next_ready = true;
        g.guide_next_notify.notify_waiters();
        if g.pause_requested || g.status.phase == HandsFreePhase::Paused {
            g.pause_requested = false;
            g.status.paused_reason = None;
            if g.status.phase == HandsFreePhase::Paused {
                g.status.phase = HandsFreePhase::Thinking;
            }
            g.resume_notify.notify_waiters();
        }
        Some(g.status.clone())
    }

    pub fn drain_steering(&self, run_id: u64) -> Vec<String> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return Vec::new();
        }
        g.steering.drain(..).collect()
    }

    pub fn request_pause(&self, reason: Option<String>) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.cancel.is_none() && !g.starting {
            return None;
        }
        if g.status.phase == HandsFreePhase::Confirming {
            return None;
        }
        g.pause_requested = true;
        g.pauses = g.pauses.wrapping_add(1);
        if let Some(input) = g.input_cancel.take() {
            input.cancel();
        }
        g.status.phase = HandsFreePhase::Paused;
        g.status.paused_reason =
            Some(reason.unwrap_or_else(|| "Paused — press Resume whenever you're ready.".into()));
        g.status.caption = "Paused".into();
        Some(g.status.clone())
    }

    #[cfg(test)]
    pub fn take_pause_requested(&self, run_id: u64) -> bool {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return false;
        }
        g.pause_requested
    }

    /// `None` while run `run_id` is paused, else how many pauses there have been: a run that
    /// sees another number than before was paused in between.
    pub fn go_ahead(&self, run_id: u64) -> Option<u64> {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.run_id != run_id || !g.pause_requested).then_some(g.pauses)
    }

    /// The token an action must be sent with, which Pause and Stop both cancel. `None` when
    /// the run was stopped, or paused since it saw `pauses`: then nothing may be sent.
    pub fn begin_input(&self, run_id: u64, pauses: u64) -> Option<CancellationToken> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id || g.pause_requested || g.pauses != pauses {
            return None;
        }
        let input = g.cancel.as_ref()?.child_token();
        g.input_cancel = Some(input.clone());
        Some(input)
    }

    pub fn resume(&self) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::take(&mut g.pause_requested) {
            // A guide step that was on screen gives way to a fresh look too.
            g.guide_next_ready = true;
            g.guide_next_notify.notify_waiters();
        }
        g.status.paused_reason = None;
        if g.status.phase == HandsFreePhase::Paused {
            g.status.phase = HandsFreePhase::Thinking;
            g.status.caption = "Resuming…".into();
        }
        g.resume_notify.notify_waiters();
        Some(g.status.clone())
    }

    pub fn enter_guiding(&self, run_id: u64, label: String) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return None;
        }
        // Steering sent while this step was being worked out is not left waiting for Next step.
        g.guide_next_ready = !g.steering.is_empty();
        g.status.guide_message = Some(label.clone());
        if !g.pause_requested {
            g.status.phase = HandsFreePhase::Guiding;
            g.status.caption = label;
        }
        Some(g.status.clone())
    }

    pub fn take_guide_next(&self, run_id: u64) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return false;
        }
        std::mem::take(&mut g.guide_next_ready)
    }

    pub fn next_guide_step(&self) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.guide_next_ready = true;
        g.guide_next_notify.notify_waiters();
    }

    pub fn set_pending_confirm(
        &self,
        run_id: u64,
        dto: HandsFreeConfirmDto,
    ) -> Option<(oneshot::Receiver<ConfirmDecision>, HandsFreeStatusDto)> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return None;
        }
        if let Some(old) = g.pending_confirm.take() {
            let _ = old.tx.send(ConfirmDecision::Stop);
        }
        let (tx, rx) = oneshot::channel();
        g.pending_confirm = Some(PendingConfirm {
            id: dto.id.clone(),
            tx,
        });
        g.status.phase = HandsFreePhase::Confirming;
        g.status.caption = dto.summary.clone();
        g.status.pending_confirmation = Some(dto);
        Some((rx, g.status.clone()))
    }

    pub fn resolve_confirm(
        &self,
        id: &str,
        decision: ConfirmDecision,
    ) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let matches = g.pending_confirm.as_ref().is_some_and(|p| p.id == id);
        if !matches {
            return None;
        }
        if let Some(pending) = g.pending_confirm.take() {
            let _ = pending.tx.send(decision);
        }
        g.status.pending_confirmation = None;
        if decision == ConfirmDecision::Stop {
            reset_locked(&mut g);
            g.status.caption = "Stopped".into();
        } else if g.pause_requested {
            g.status.phase = HandsFreePhase::Paused;
        } else {
            g.status.phase = HandsFreePhase::Acting;
        }
        Some(g.status.clone())
    }

    /// The user loaded a model in the pill: the error of an earlier run is over.
    pub fn model_loaded(
        &self,
        model_name: Option<String>,
        supports_vision: bool,
    ) -> HandsFreeStatusDto {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.status.model_name = model_name;
        g.status.supports_vision = supports_vision;
        g.status.error = None;
        g.status.error_code = None;
        if g.status.phase == HandsFreePhase::Error {
            g.status.phase = HandsFreePhase::Idle;
            g.status.caption.clear();
        }
        g.status.clone()
    }

    pub fn stop(&self) -> HandsFreeStatusDto {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        reset_locked(&mut g);
        g.status.clone()
    }

    /// The pill goes off screen: a run, or a task whose model is still loading, must not go on
    /// without its Stop button, and a task given a moment ago does not begin. `None` when
    /// nothing was running, whose end stays shown.
    pub fn stop_hidden(&self) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.cancel.is_none() && !g.starting {
            g.run_id = g.run_id.wrapping_add(1);
            return None;
        }
        reset_locked(&mut g);
        Some(g.status.clone())
    }

    pub fn finish(
        &self,
        run_id: u64,
        phase: HandsFreePhase,
        caption: String,
        error: Option<String>,
        error_code: Option<String>,
    ) -> Option<HandsFreeStatusDto> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.run_id != run_id {
            return None;
        }
        g.cancel = None;
        g.pending_confirm = None;
        g.pause_requested = false;
        g.input_cancel = None;
        g.status.phase = phase;
        g.status.pending_confirmation = None;
        g.status.paused_reason = None;
        g.status.caption = caption;
        g.status.error = error;
        g.status.error_code = error_code;
        Some(g.status.clone())
    }
}

/// Emits the latest Hands Free status snapshot to both the floating pill and main window.
pub fn emit_state(app: &AppHandle, status: &HandsFreeStatusDto) {
    let _ = app.emit_to(HANDSFREE_WINDOW, HANDSFREE_STATE_EVENT, status);
    let _ = app.emit_to(crate::MAIN_WINDOW, HANDSFREE_STATE_EVENT, status);
}

/// Global Stop entry point (called from global Stop hotkey, Double-Esc, and indicator Stop).
pub fn stop_now(app: &AppHandle) {
    if let Some(mgr) = app.try_state::<HandsFreeManager>() {
        let status = mgr.stop();
        emit_state(app, &status);
    }
    crate::overlay::hide_handsfree(app);
}
