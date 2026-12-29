//! Owns the local llama-server: picking a backend, loading a model, reporting
//! progress to the webview, restarting after a crash and stepping down to the next
//! backend when one fails (ARCHITECTURE.md 7.2–7.4). The restart and step-down
//! policy itself lives in `runtime::Supervisor`; this file connects it to the app.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use runtime::llama::server::{Candidate, Supervisor, SupervisorExit};
use runtime::{
    Backend, BackendKind, Device, GpuUse, LaunchConfig, LoadFailure, LoadStage, MemoryReport,
    ProbeResult, RuntimeLayout, ServerEvent, ServerState, StartSpec,
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{Mutex, OwnedMutexGuard, oneshot};
use tokio_util::sync::CancellationToken;

use crate::dto::{
    BackendDto, DeviceDto, RuntimeStateDto, RuntimeStatusDto, SplitFallbackReasonDto,
    SplitStateDto, SplitStatusDto,
};
use crate::error::{AppError, AppResult};
use crate::load_settings::{Footprint, Freed, ResolvedLoad};
use crate::load_tracker::{ChangeGate, LoadTicket, LoadTracker};
use crate::state::{AppState, BusyCounter, BusyGuard, BusyKind};

/// stderr lines kept for error details.
const TAIL_LINES: usize = 80;

/// How long a model may take to load before the attempt is abandoned:
/// 60 s plus 30 s per GB, capped at 15 minutes.
fn load_timeout(model: &Path) -> Duration {
    let size = std::fs::metadata(model).map(|m| m.len()).unwrap_or(0);
    let secs = 60 + (size / 1_000_000_000) * 30;
    Duration::from_secs(secs.min(900))
}

/// What chat needs to talk to the loaded model.
#[derive(Debug, Clone)]
pub struct Endpoint {
    pub base_url: String,
    pub api_key: String,
    pub model: PathBuf,
    pub n_ctx: u32,
}

struct Session {
    /// The load this server belongs to (see [`LoadTracker`]).
    seq: u64,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<SupervisorExit>,
}

/// The model being loaded or loaded, as it was resolved (0.0.6 D2b): what the "already
/// loaded" check and the "older settings" flag compare, and what Automatic counts as free
/// when a load replaces it.
#[derive(Clone, Debug)]
struct Loaded {
    path: PathBuf,
    resolved: ResolvedLoad,
    footprint: Footprint,
    /// The computer's available memory when its server last became ready, before any
    /// saved copy of a chat (0.0.7 review M1, `Freed::copies_held`).
    ready_ram: Option<u64>,
    /// The model file's own default temperature from `/props` (0.6.0 C17).
    default_temp: Option<f32>,
}

/// How long "Stop and restart" waits for a stopped reply or model check to wind down
/// before the server stops anyway.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// 0.1.0 Studio: the graphics card's other tenant, a local Studio job (`gpu_lease`), as the
/// load path sees it.
#[async_trait::async_trait]
pub trait StudioGate: Send + Sync {
    /// A Studio job holds the card: only from its grant to the drop of its hold, never
    /// while a job still waits for the card.
    fn holds_card(&self) -> bool;
    /// Returns once no Studio job holds the card (at once when none does).
    async fn wait_until_free(&self);
    /// True once after a Studio job freed the card.
    fn take_reprobe(&self) -> bool;
    /// A chat load passes the gate: when no Studio job holds the card, counts the load as
    /// in flight and returns true; false (nothing counted) while one does. Checked and
    /// counted at once, so no grant lands between the two. A job's grant waits while a
    /// load is in flight, and reads the card again after one passed. A load calls it only
    /// while it holds its setup lock, so none passes during
    /// [`RuntimeManager::between_loads`].
    fn begin_load(&self) -> bool;
    /// The load counted by [`Self::begin_load`] has started its server (the status and the
    /// running session name it), or gave up before that.
    fn end_load(&self);
}

/// A chat load the Studio gate let through: in flight for the gate until it is dropped
/// ([`StudioGate::end_load`]), on every way out of the load.
struct StudioPass(Option<Arc<dyn StudioGate>>);

impl Drop for StudioPass {
    fn drop(&mut self) {
        if let Some(gate) = &self.0 {
            gate.end_load();
        }
    }
}

/// Says that a chat load waits at the Studio gate while it lives (`set(true)`), and stops
/// saying it when dropped (`set(false)`): when the load passes, and when the load is dropped
/// mid-wait (one under a timeout), so the status never says Studio holds back a load that
/// no longer waits.
struct WaitingForStudio<F: Fn(bool)>(F);

impl<F: Fn(bool)> WaitingForStudio<F> {
    fn new(set: F) -> Self {
        set(true);
        Self(set)
    }
}

impl<F: Fn(bool)> Drop for WaitingForStudio<F> {
    fn drop(&mut self) {
        (self.0)(false);
    }
}

/// Passes the Studio gate ([`StudioGate::begin_load`]): at once when no Studio job holds the
/// card; else waits until a job frees it, with `waiting(true)` meanwhile and `waiting(false)`
/// once it passes, or once this future is dropped mid-wait.
async fn pass_studio_gate(gate: Arc<dyn StudioGate>, waiting: impl Fn(bool) + Send) -> StudioPass {
    // The check that no job holds the card and the count of this load are one step.
    if !gate.begin_load() {
        let _waiting = WaitingForStudio::new(waiting);
        // Another job may take the card as this one frees it: then that one goes first.
        loop {
            while gate.holds_card() {
                gate.wait_until_free().await;
            }
            if gate.begin_load() {
                break;
            }
        }
    }
    StudioPass(Some(gate))
}

pub struct RuntimeManager {
    app: AppHandle,
    layout: RuntimeLayout,
    status: StdMutex<RuntimeStatusDto>,
    endpoint: StdMutex<Option<Endpoint>>,
    probes: Mutex<Option<Vec<(Backend, ProbeResult)>>>,
    session: Mutex<Option<Session>>,
    tail: StdMutex<VecDeque<String>>,
    loads: LoadTracker,
    /// Held while a load replaces the previous server and starts its own, so that two
    /// loads never do that at the same time. Not held while the model loads. 0.1.0: a load
    /// passes the Studio gate only while it holds this, and a Studio job's unload stops the
    /// server only while it holds this too ([`Self::between_loads`]).
    load_setup: Arc<Mutex<()>>,
    /// The model being loaded or loaded, as resolved.
    current: StdMutex<Option<Loaded>>,
    /// The model on a graphics device while the backends were last probed: (backend,
    /// device, estimated bytes). Its memory was not free then, but is for the next load.
    probed_with: StdMutex<Option<(String, String, u64)>>,
    /// The change that waits for the model to be free, and the users "Stop and restart"
    /// stops (D3).
    gate: Arc<ChangeGate>,
    /// 0.0.6 item 6: the ready line's memory report of the server running now (cleared by
    /// each load, retry and unload), for "Where the model went" and for what a load that
    /// replaces it frees.
    report: StdMutex<Option<MemoryReport>>,
    /// 0.1.0: the lease that lets a local Studio job hold the graphics card; a load waits
    /// while it does ([`Self::set_studio_gate`]).
    studio_gate: StdMutex<Option<Arc<dyn StudioGate>>>,
    /// [0.6.5 D3.2] Idle-unload timer for the local chat model.
    idle: StdMutex<crate::idle::IdleTimer>,
    /// Held while [`Self::stop_server`] runs, so that one stop never resets the status that a
    /// load set after another stop. It holds the server that was told to stop until it has
    /// ended: a stop dropped while it waits (a load given up) leaves the wait to the next one.
    stopping: Mutex<Option<tokio::task::JoinHandle<SupervisorExit>>>,
    /// How many times [`Self::stop_server`] ran, counted while the session is taken: a load
    /// whose number is no longer the newest was unloaded before it had a session to stop.
    stops: AtomicU64,
}

impl RuntimeManager {
    pub fn new(app: AppHandle, layout: RuntimeLayout) -> Self {
        Self {
            app,
            layout,
            status: StdMutex::new(RuntimeStatusDto::default()),
            endpoint: StdMutex::new(None),
            probes: Mutex::new(None),
            session: Mutex::new(None),
            tail: StdMutex::new(VecDeque::new()),
            loads: LoadTracker::default(),
            load_setup: Arc::new(Mutex::new(())),
            current: StdMutex::new(None),
            probed_with: StdMutex::new(None),
            gate: Arc::new(ChangeGate::default()),
            report: StdMutex::new(None),
            studio_gate: StdMutex::new(None),
            idle: StdMutex::new(crate::idle::IdleTimer::new(0, crate::idle::system_now_ms())),
            stopping: Mutex::new(None),
            stops: AtomicU64::new(0),
        }
    }

    /// [0.6.5 D3.2] Updates the idle-unload threshold in minutes (`0` = Never).
    pub fn set_idle_minutes(&self, minutes: u32) {
        if let Ok(mut timer) = self.idle.lock() {
            timer.set_minutes(minutes, crate::idle::system_now_ms());
        }
    }

    /// [0.6.5 D3.2] Records activity so the idle-unload countdown restarts from now.
    pub fn keep_awake(&self) {
        if let Ok(mut timer) = self.idle.lock() {
            timer.touch(crate::idle::system_now_ms());
        }
    }

    /// The app this runtime reports to.
    pub fn app(&self) -> &AppHandle {
        &self.app
    }

    /// 0.1.0: the Studio lease a load asks first (set once at startup).
    pub fn set_studio_gate(&self, gate: Arc<dyn StudioGate>) {
        if let Ok(mut slot) = self.studio_gate.lock() {
            *slot = Some(gate);
        }
    }

    /// Whether a local Studio job holds the graphics card now: a load would wait for it.
    pub fn studio_holds_card(&self) -> bool {
        let gate = self.studio_gate.lock().ok().and_then(|g| g.clone());
        gate.is_some_and(|g| g.holds_card())
    }

    /// How many loads have started. The same number later means that no load has replaced what
    /// was loaded meanwhile: one that still waits for its turn has not.
    pub fn loads_started(&self) -> u64 {
        self.loads.newest()
    }

    /// 0.1.0: the loaded (or loading) model's bytes on a graphics device, when it runs on
    /// one: what unloading it gives a Studio job.
    pub fn device_bytes(&self) -> Option<u64> {
        self.loaded_on_device().map(|(_, _, bytes)| bytes)
    }

    /// 0.1.0 Studio: the free memory now on the graphics device that the last probe found
    /// `probed_free` bytes free on (of `total`, when known). The probe is cached and runs
    /// again only before a chat load, so the model loaded or unloaded since would otherwise
    /// go uncounted ([`free_now`]). The model is counted, at the probe and now, only when it
    /// was or is on that device: `on_device` says whether a (backend, device name) is it
    /// ([`free_on_device`]).
    pub fn device_free_now(
        &self,
        probed_free: u64,
        total: Option<u64>,
        on_device: &dyn Fn(&str, &str) -> bool,
    ) -> u64 {
        let at_probe = self.probed_with.lock().ok().and_then(|p| p.clone());
        let now = self.loaded_on_device();
        free_on_device(
            probed_free,
            total,
            at_probe.as_ref(),
            now.as_ref(),
            on_device,
        )
    }

    /// 0.1.0: the loaded (or loading) model was started with "Keep in memory".
    pub fn keeps_in_memory(&self) -> bool {
        let running = matches!(
            self.status().state,
            RuntimeStateDto::Ready | RuntimeStateDto::Starting
        );
        running
            && self
                .current
                .lock()
                .is_ok_and(|c| c.as_ref().is_some_and(|l| l.resolved.keep_in_memory))
    }

    pub fn status(&self) -> RuntimeStatusDto {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Records whether the loaded model's template can think.
    pub fn set_thinking(&self, thinking: bool) {
        self.update(|s| s.thinking = thinking);
    }

    fn update(&self, f: impl FnOnce(&mut RuntimeStatusDto)) {
        let snapshot = {
            let Ok(mut s) = self.status.lock() else {
                return;
            };
            f(&mut s);
            s.clone()
        };
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, "runtime-status", snapshot);
    }

    /// The running server's address and key, if a model is loaded and ready, for something
    /// that uses the model: the idle-unload countdown starts again. A look at what is loaded
    /// takes [`Self::peek_endpoint`].
    pub async fn endpoint(&self) -> Option<(String, String, PathBuf, u32)> {
        let ep = self.peek_endpoint();
        if ep.is_some() {
            self.keep_awake();
        }
        ep
    }

    /// [`Self::endpoint`] for a status that only shows the model (the header asks every few
    /// seconds): it is no use of the model, so the idle-unload countdown goes on.
    pub fn peek_endpoint(&self) -> Option<(String, String, PathBuf, u32)> {
        self.endpoint
            .lock()
            .ok()
            .and_then(|e| e.clone())
            .map(|e| (e.base_url, e.api_key, e.model, e.n_ctx))
    }

    /// [0.6.0 D5.2a] Measures reply generation speed ("Say hello.", 24 tokens) and prompt-reading
    /// speed (~1,000-token fixed prompt, max_tokens 1) against `client` within a single timeout.
    pub(crate) async fn measure_reply_and_prompt_with(
        client: &agent::OpenAiClient,
        cancel: CancellationToken,
    ) -> Option<(f64, Option<f64>)> {
        use futures_util::StreamExt;
        let mut reply_req = agent::ChatRequest::new(
            "local".to_string(),
            vec![agent::ChatMessage::user("Say hello.")],
        );
        reply_req.stream = true;
        reply_req.max_tokens = Some(SPEED_TEST_TOKENS);
        reply_req
            .extra
            .insert("cache_prompt".into(), serde_json::json!(false));
        reply_req.extra.insert(
            "chat_template_kwargs".into(),
            serde_json::json!({"enable_thinking": false}),
        );
        let mut reply_tps = None;
        if let Ok(stream) = client.stream_chat(&reply_req, cancel.clone()).await {
            futures_util::pin_mut!(stream);
            while let Some(item) = stream.next().await {
                match item {
                    Ok(agent::StreamEvent::Timings(t)) => {
                        reply_tps = t.predicted_per_second.or(reply_tps);
                    }
                    Ok(agent::StreamEvent::Done) | Err(_) => break,
                    _ => {}
                }
            }
        }
        let reply_tps = reply_tps?;

        let mut prompt_req = agent::ChatRequest::new(
            "local".to_string(),
            vec![agent::ChatMessage::user(crate::model_speed::SPEED_PROMPT)],
        );
        prompt_req.stream = true;
        prompt_req.max_tokens = Some(1);
        prompt_req
            .extra
            .insert("cache_prompt".into(), serde_json::json!(false));
        prompt_req.extra.insert(
            "chat_template_kwargs".into(),
            serde_json::json!({"enable_thinking": false}),
        );
        let mut prompt_tps = None;
        if !cancel.is_cancelled()
            && let Ok(stream) = client.stream_chat(&prompt_req, cancel.clone()).await
        {
            futures_util::pin_mut!(stream);
            while let Some(item) = stream.next().await {
                match item {
                    Ok(agent::StreamEvent::Timings(t)) => {
                        prompt_tps = t.prompt_per_second.or(prompt_tps);
                    }
                    Ok(agent::StreamEvent::Done) | Err(_) => break,
                    _ => {}
                }
            }
        }
        Some((reply_tps, prompt_tps))
    }

    /// [0.6.0 D5.2a/D5.3a] Measures reply and prompt-reading speed against the running local
    /// model inside one 60-second limit.
    pub async fn measure_reply_and_prompt(&self) -> Option<(f64, Option<f64>)> {
        let (base_url, key, _, _) = self.endpoint().await?;
        let client = local_client(base_url, key).ok()?;
        let cancel = CancellationToken::new();
        let timer = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(60)).await;
            timer.cancel();
        });
        let result = Self::measure_reply_and_prompt_with(&client, cancel.clone()).await;
        cancel.cancel();
        result
    }

    /// Times a short generation and ~1,000-token prompt read after a load (7.4, D5.2a).
    /// A GPU backend that generates very slowly has probably spilled into system memory
    /// (NVIDIA drivers do this instead of failing); that is reported as "loaded but slow".
    /// Also saves the per-backend measurement in `modelSpeed:*`.
    pub async fn speed_check(&self) {
        let Some((reply_tps, prompt_tps)) = self.measure_reply_and_prompt().await else {
            return;
        };
        tracing::info!(
            tokens_per_second = reply_tps,
            prompt_tokens_per_second = ?prompt_tps,
            "speed check after load"
        );
        self.update(|s| {
            let gpu = s.backend.as_deref().is_some_and(|b| b != "cpu");
            s.speed_tps = Some(reply_tps);
            s.slow = gpu && reply_tps < SLOW_GPU_TPS;
        });
        self.record_measured_speed(reply_tps, prompt_tps).await;
    }

    async fn record_measured_speed(&self, reply_tps: f64, prompt_tps: Option<f64>) {
        use tauri::Manager;
        let Some(state) = self.app.try_state::<AppState>() else {
            return;
        };
        let status = self.status();
        let Some(backend) = status.backend else {
            return;
        };
        let Some(loaded) = self.current.lock().ok().and_then(|c| c.clone()) else {
            return;
        };
        let Some((file_name, size_bytes)) = crate::load_settings::file_identity(&loaded.path)
        else {
            return;
        };
        let build = self
            .probed_backends()
            .and_then(|list| {
                list.into_iter()
                    .find(|(b, _)| b.kind.as_str() == backend)
                    .map(|(b, _)| b.build)
            })
            .unwrap_or_else(|| crate::model_speed::pinned_build().to_owned());
        let eff_gpu = if backend == "cpu" {
            GpuUse::Off
        } else {
            loaded.resolved.gpu
        };
        let eff_dev = if backend == "cpu" {
            None
        } else {
            loaded.resolved.device.as_deref()
        };
        let hash = crate::model_speed::settings_hash(
            &backend,
            eff_dev,
            eff_gpu,
            loaded.resolved.save_memory,
            &loaded.resolved.speculation,
        );
        let faster = !matches!(loaded.resolved.speculation, runtime::Speculation::None);
        if let Err(e) = crate::model_speed::save_measurement(
            &state.store,
            &file_name,
            size_bytes,
            &backend,
            reply_tps,
            prompt_tps,
            &build,
            &hash,
            faster,
        )
        .await
        {
            tracing::warn!("could not save measured model speed: {e}");
        }
    }

    /// The backend probes made so far, without waiting for one: `None` before the first, or
    /// while one runs. For lists that must not wait for a probe (Task RW2).
    pub fn probed_backends(&self) -> Option<Vec<(Backend, ProbeResult)>> {
        self.probes.try_lock().ok().and_then(|cache| cache.clone())
    }

    /// Probes every backend found on disk (cached unless `reprobe`).
    pub async fn backends(&self, reprobe: bool) -> Vec<(Backend, ProbeResult)> {
        let mut cache = self.probes.lock().await;
        if !reprobe && let Some(found) = cache.as_ref() {
            return found.clone();
        }
        // The model that is loaded now takes memory the probe will not report as free.
        let loaded_on = self.loaded_on_device();
        let mut out = Vec::new();
        for backend in runtime::discover(&self.layout) {
            // 45 s: the first start of a new binary on macOS waits for the system's
            // malware scan, which took longer than 15 s on CI.
            let probe = runtime::probe(&backend, Duration::from_secs(45)).await;
            if let Some(e) = &probe.error {
                tracing::warn!(backend = %backend.kind, "backend probe failed: {e}");
                for line in probe.output.iter().take(40) {
                    tracing::warn!(backend = %backend.kind, "  llama-server: {line}");
                }
            }
            out.push((backend, probe));
        }
        *cache = Some(out.clone());
        if let Ok(mut p) = self.probed_with.lock() {
            *p = loaded_on;
        }
        out
    }

    /// The loaded (or loading) model's graphics device and estimated size, when it runs on
    /// one.
    fn loaded_on_device(&self) -> Option<(String, String, u64)> {
        let status = self.status();
        if !matches!(
            status.state,
            RuntimeStateDto::Ready | RuntimeStateDto::Starting
        ) {
            return None;
        }
        let backend = status.backend.filter(|b| b != "cpu")?;
        let device = status.device?;
        // Item 6: once the ready report is known, what llama.cpp allocated on the device,
        // not the estimate (plus the projector and the speed-up file, which the report
        // leaves out).
        let current = self.current.lock().ok()?;
        let loaded = current.as_ref()?;
        let needed = match self.report.lock().ok().and_then(|r| r.clone()) {
            Some(report) => crate::offload::report_device_bytes(&report)
                .saturating_add(loaded.footprint.projector_bytes)
                .saturating_add(loaded.footprint.speedup_bytes),
            None => loaded.footprint.needed,
        };
        Some((backend, device, needed))
    }

    /// Memory a load would free by replacing the loaded model (D2b), for Automatic, with
    /// the computer's available memory now (`available_now`, `None` when the system does
    /// not say).
    pub fn freed_memory(&self, available_now: Option<u64>) -> Freed {
        let gpu = self.probed_with.lock().ok().and_then(|p| p.clone());
        let status = self.status();
        let running = matches!(
            status.state,
            RuntimeStateDto::Ready | RuntimeStateDto::Starting
        );
        let on_cpu = status.backend.as_deref() == Some("cpu") && running;
        let loaded = self.current.lock().ok().and_then(|c| c.clone());
        let mut ram_bytes = if on_cpu {
            // Item 6: from the ready report once it is known (the conversation memory, the
            // working space and the repacked weights, which are not mapped from the file).
            match self.report.lock().ok().and_then(|r| r.clone()) {
                Some(report) => crate::offload::report_freed_ram(&report),
                None => loaded.as_ref().map_or(0, |l| l.footprint.anon),
            }
        } else {
            0
        };
        // 0.0.7 review M1: the saved copies of the chat it holds, wherever it runs, so a
        // Reload after a long chat does not count them as taken and needed at once. Only
        // a ready server holds any (round 2: one still starting has none yet).
        if status.state == RuntimeStateDto::Ready
            && let Some(l) = &loaded
        {
            ram_bytes = ram_bytes.saturating_add(Freed::copies_held(
                l.footprint.copies,
                l.ready_ram,
                available_now,
            ));
        }
        Freed { gpu, ram_bytes }
    }

    /// The backends as last probed, without probing (`None` before the first probe, or
    /// while one runs): for the usage line, which never starts a process.
    pub fn cached_backends(&self) -> Option<Vec<(Backend, ProbeResult)>> {
        self.probes.try_lock().ok().and_then(|cache| cache.clone())
    }

    /// What the loaded copy of `path` was started with, when `path` is the loaded model.
    pub fn loaded_choices(&self, path: &str) -> Option<ResolvedLoad> {
        let status = self.status();
        if status.state != RuntimeStateDto::Ready || status.model_path.as_deref() != Some(path) {
            return None;
        }
        let current = self.current.lock().ok()?;
        current
            .as_ref()
            .filter(|l| l.path.display().to_string() == path)
            .map(|l| l.resolved.clone())
    }

    /// [0.6.0 C17] The model file's own default temperature from `/props`, while `path` is loaded.
    pub fn loaded_default_temperature(&self, path: &str) -> Option<f32> {
        let status = self.status();
        if status.state != RuntimeStateDto::Ready || status.model_path.as_deref() != Some(path) {
            return None;
        }
        let current = self.current.lock().ok()?;
        current
            .as_ref()
            .filter(|l| l.path.display().to_string() == path)
            .and_then(|l| l.default_temp)
    }

    /// "Settings changed. Restart the model to use them." (D3).
    pub fn set_settings_changed(&self, changed: bool) {
        if self.status().settings_changed != changed {
            self.update(|s| s.settings_changed = changed);
        }
    }

    /// Before a load, unload or reload (D3): cancels the change that waits; then with
    /// `when_idle` waits until nothing uses the model (`reload_waiting` on meanwhile;
    /// `Ok(true)`), else stops the chat turns and model checks that use it first
    /// (`Ok(false)`). A wait that a newer change or Cancel ends is `load_replaced`.
    pub async fn before_change(&self, busy: &BusyCounter, when_idle: bool) -> AppResult<bool> {
        self.gate
            .before_change(busy, when_idle, STOP_WAIT, |waiting| {
                self.update(|s| s.reload_waiting = waiting);
            })
            .await
            .map_err(|_| wait_cancelled_error())
    }

    /// Cancels the change that waits for the model to be free, if one does.
    pub fn cancel_waiting(&self) {
        if self.gate.cancel_waiting() {
            self.update(|s| s.reload_waiting = false);
        }
    }

    /// The backend check, right before its first test load: waits until nothing else uses
    /// the model, with "Restarts when the reply ends · Cancel" meanwhile (D3). `Err` when
    /// Cancel or a newer change ended the wait: the check then replaces nothing.
    pub async fn wait_for_others(
        &self,
        busy: &BusyCounter,
        stop: &CancellationToken,
    ) -> Result<(), crate::load_tracker::Replaced> {
        self.gate
            .wait_for_others(busy, stop, |waiting| {
                self.update(|s| s.reload_waiting = waiting);
            })
            .await
    }

    /// Counts one user of the local model (D3) until the returned guard is dropped;
    /// "Stop and restart" stops it with `stop`.
    pub fn hold(
        &self,
        busy: &Arc<BusyCounter>,
        kind: BusyKind,
        stop: CancellationToken,
    ) -> ModelUse {
        let id = self.gate.add_user(stop);
        ModelUse {
            _busy: busy.hold(kind),
            gate: Arc::clone(&self.gate),
            id,
        }
    }

    /// 0.1.0 Studio: waits until no load is replacing the server and starting its own, then
    /// keeps the next one from doing so, and from passing the Studio gate, until the guard
    /// is dropped. A local job's unload stops the server under it: between two loads, never
    /// in the middle of one, where the stop would reset the status of a server that then
    /// starts unseen by the lease. Waiting for it changes nothing, so a job stopped
    /// meanwhile leaves nothing behind. Never awaited while a model use is waited for (a
    /// Model check's load would wait behind it).
    pub async fn between_loads(&self) -> OwnedMutexGuard<()> {
        Arc::clone(&self.load_setup).lock_owned().await
    }

    /// "Unload to free memory": unloads, and remembers which model it was for
    /// "Unloaded to free memory · Load". Called after [`Self::before_change`].
    pub async fn unload_by_user(&self) {
        let path = self.status().model_path;
        self.stop_server().await;
        if let Some(path) = path {
            self.update(|s| {
                s.unloaded_path = Some(path);
                s.unload_reason = Some(crate::dto::UnloadReasonDto::User);
            });
        }
    }

    /// [0.6.5 D3.2] Unloads the local model after quiet minutes, going through
    /// [`Self::before_change`] and recording `UnloadReasonDto::Idle { minutes }`.
    pub async fn unload_when_idle(&self, busy: &BusyCounter, minutes: u32) -> bool {
        if self.status().state != RuntimeStateDto::Ready || !busy.snapshot().is_idle() {
            return false;
        }
        // Never interrupt a load currently setting up.
        let Ok(setup) = self.load_setup.try_lock() else {
            return false;
        };
        drop(setup);
        if self.before_change(busy, true).await.is_err() {
            return false;
        }
        // Re-check after waiting: a load or another turn may have run meanwhile.
        let Ok(_setup) = self.load_setup.try_lock() else {
            return false;
        };
        if self.status().state != RuntimeStateDto::Ready || !busy.snapshot().is_idle() {
            return false;
        }
        let still_due = self
            .idle
            .lock()
            .ok()
            .and_then(|t| t.due(crate::idle::system_now_ms()));
        let Some(due_minutes) = still_due else {
            return false;
        };
        let path = self.status().model_path;
        self.stop_server().await;
        if let Some(path) = path {
            let reason_minutes = if due_minutes > 0 {
                due_minutes
            } else {
                minutes
            };
            self.update(|s| {
                apply_idle_unload_status(s, path, reason_minutes);
            });
            tracing::info!(
                minutes = reason_minutes,
                "unloaded local chat model after idle timeout"
            );
            return true;
        }
        false
    }

    /// [0.6.5 D3.2] Called once a minute by the app's background ticker: touches the idle
    /// timer while anything uses the model, and triggers [`Self::unload_when_idle`] when due.
    pub async fn tick_idle(&self, busy: &BusyCounter) {
        let now = crate::idle::system_now_ms();
        let status = self.status();
        let is_busy = !busy.snapshot().is_idle();
        let action = {
            let Ok(mut timer) = self.idle.lock() else {
                return;
            };
            idle_tick_step(&mut timer, &status, is_busy, now)
        };
        if let IdleTickAction::Unload { minutes } = action {
            let _ = self.unload_when_idle(busy, minutes).await;
        }
    }

    /// Puts "Unloaded to free memory · Load" back as it was (the backend check, when
    /// nothing was loaded before it).
    pub fn set_unloaded_path(&self, path: Option<String>) {
        self.update(|s| {
            s.unloaded_path = path.clone();
            if path.is_none() {
                s.unload_reason = None;
            }
        });
    }

    /// The model at `path` was removed from Installed: "Unloaded to free memory · Load"
    /// no longer offers it.
    pub fn forget_unloaded(&self, path: &str) {
        if self.status().unloaded_path.as_deref() == Some(path) {
            self.update(|s| {
                s.unloaded_path = None;
                s.unload_reason = None;
            });
        }
    }

    pub async fn backend_dtos(&self, reprobe: bool) -> Vec<BackendDto> {
        let adapters = crate::gpu::adapters();
        self.backends(reprobe)
            .await
            .into_iter()
            .map(|(b, p)| BackendDto {
                kind: kind_name(b.kind).to_string(),
                source: match &b.source {
                    runtime::BackendSource::Installed => "installed".to_string(),
                    runtime::BackendSource::Pack { id } => format!("download ({id})"),
                    runtime::BackendSource::DevOverride => "development".to_string(),
                },
                build: b.build.clone(),
                available: p.is_usable(),
                devices: p
                    .devices
                    .iter()
                    .map(|d| DeviceDto {
                        name: d.name.clone(),
                        description: d.description.clone(),
                        total_mib: d.total_mib,
                        free_mib: d.free_mib,
                    })
                    .collect(),
                // A Vulkan backend that lists no device says nothing about why (7.2): tell
                // the user which cards Windows sees and what to do, not "no device found".
                error: if b.kind == runtime::BackendKind::Vulkan && p.devices.is_empty() {
                    match &p.error {
                        Some(e) if !matches!(e, runtime::ProbeError::NoMatchingDevice { .. }) => {
                            Some(e.to_string())
                        }
                        _ => Some(crate::gpu::vulkan_no_device_message(
                            vulkan_loader_present()
                                || b.dir
                                    .join(runtime::VULKAN_FALLBACK_DIR)
                                    .join(runtime::VULKAN_RUNTIME_FILE)
                                    .is_file(),
                            &adapters,
                        )),
                    }
                } else {
                    p.error.as_ref().map(|e| e.to_string())
                },
            })
            .collect()
    }

    /// Backends that passed their probe, each with the device to use, in the order Metal,
    /// Vulkan, CUDA, ROCm, CPU. An explicit backend choice is looked up in this list, and
    /// the supervisor steps down through it after a failed start. Auto picks only Metal,
    /// Vulkan or CPU from it (D3, [`auto_choice`]): CUDA and ROCm are manual choices, and
    /// so is Metal on a Mac with an Intel processor ([`auto_prefers_cpu_on`]).
    ///
    /// ROCm is launched with only the chosen card visible to the HIP runtime
    /// (`HIP_VISIBLE_DEVICES`), which then numbers it `ROCm0`: with the integrated GPU still
    /// visible ROCm can crash even when the card is passed by name (7.2).
    fn candidates(found: &[(Backend, ProbeResult)], wanted_device: Option<&str>) -> Vec<Candidate> {
        let order = [
            BackendKind::Metal,
            BackendKind::Vulkan,
            BackendKind::Cuda,
            BackendKind::Rocm,
            BackendKind::Cpu,
        ];
        let mut out = Vec::new();
        for kind in order {
            for (b, p) in found
                .iter()
                .filter(|(b, p)| b.kind == kind && p.is_usable())
            {
                let device: Option<&Device> = if kind == BackendKind::Cpu {
                    None
                } else {
                    wanted_device
                        .and_then(|name| p.devices.iter().find(|d| d.name == name))
                        .or_else(|| runtime::pick_device(&p.devices))
                };
                if kind != BackendKind::Cpu && device.is_none() {
                    continue;
                }
                let (device, hip_visible_devices) = match device {
                    Some(d) => {
                        let (name, hip) = launch_device(kind, d);
                        (Some(name), hip)
                    }
                    None => (None, None),
                };
                out.push(Candidate {
                    backend: b.clone(),
                    device,
                    hip_visible_devices,
                });
            }
        }
        out
    }

    /// The first candidate: the user's backend choice, or Auto.
    async fn choose(&self, settings: &ResolvedLoad) -> AppResult<(Candidate, Vec<Candidate>)> {
        let found = self.backends(false).await;
        if found.is_empty() {
            return Err(AppError::new(
                "no_runtime",
                "This build does not contain the llama.cpp runtime.",
                "Reinstall the app. On a development build, set APP_DEV_LLAMA_DIR to a folder with llama-server.",
                format!("{:?}", self.layout),
            ));
        }
        first_candidate(&found, settings).map_err(|e| {
            older_build_error(
                e,
                settings.backend.as_deref(),
                runtime::llama::lock::embedded(),
                runtime::llama::lock::current_platform(),
                &self.layout.packs_dir,
            )
        })
    }

    /// 0.1.0 Studio, before a load picks its backend: while a local Studio job holds the
    /// graphics card, waits for it to end ("Studio is using the graphics card. The chat
    /// model loads when it finishes", `waiting_for_studio`); after a job freed the card,
    /// probes the backends again, since Vulkan drivers can free memory late. The pass it
    /// returns keeps the load in flight for the gate (no Studio grant meanwhile) until the
    /// load drops it, once its server runs.
    async fn wait_for_studio(&self) -> StudioPass {
        let Some(gate) = self.studio_gate.lock().ok().and_then(|g| g.clone()) else {
            crate::voice::stop_if_on_card(&self.app).await;
            // 0.4.0: so does the dictation engine.
            crate::dictate::stop_if_on_card(&self.app).await;
            // 0.6.5 C1: and the library engines.
            crate::library::stop_if_on_card(&self.app).await;
            return StudioPass(None);
        };
        let pass = pass_studio_gate(Arc::clone(&gate), |waiting| {
            self.update(|s| s.waiting_for_studio = waiting);
        })
        .await;
        // 0.3.0 Voice: a voice engine on the graphics card gives way before this load reads
        // the card (it starts again at its next use, placed afresh). After the gate: from
        // there the engine waits for this load before it reads the card itself.
        // Task FW1, a known limit: the plan this load was given was made before here
        // (`load_settings`), from the kept probe. A probe taken while a voice engine was on
        // the card counts its memory as used, so that plan puts less of the model on the card
        // than would fit, until the next probe (safe, never more). Planning from a fresh
        // reading would mean giving way before the gate or planning again here; see
        // `docs/dev/0.3.0/voice-design.md` 6.2. The reprobe below already comes after.
        crate::voice::stop_if_on_card(&self.app).await;
        // 0.4.0: the dictation engine gives way the same way.
        crate::dictate::stop_if_on_card(&self.app).await;
        // 0.6.5 C1: and the library engines too.
        crate::library::stop_if_on_card(&self.app).await;
        if gate.take_reprobe() {
            self.backends(true).await;
        }
        pass
    }

    /// 0.0.7 (P6b review m6): whether a load with `settings` could start: the backend it
    /// would pick can run on this computer ([`Self::choose`]). A load checks this before it
    /// stops a reply or a model check (`models_cmd::after_backend_check`).
    pub async fn check_backend(&self, settings: &ResolvedLoad) -> AppResult<()> {
        self.choose(settings).await.map(|_| ())
    }

    fn tail_text(&self) -> String {
        self.tail
            .lock()
            .map(|t| t.iter().cloned().collect::<Vec<_>>().join("\n"))
            .unwrap_or_default()
    }

    /// Loads `model` (and its projector) as `settings` resolved it, replacing any model
    /// already loaded. Returns when the model is ready or has failed on every backend it
    /// may step down to. `footprint` is what it will take, for the next Automatic.
    ///
    /// 0.0.7 (P2): `image_file_left_out` says that the plan left out an image file that
    /// could not be read before (`hub::image_file`); the load lists
    /// [`LoadStage::RetryingWithoutImageFile`] among its adjustments from the start, so the
    /// header says why the model cannot see images. When the image file fails during this
    /// load, the supervisor loads the model again without it: the file is remembered as
    /// unreadable before this returns, and the loaded copy counts as loaded without one.
    /// When it is left out because there was not enough memory for it (`memory`), the file
    /// is fine: it is not remembered, and the load still counts as the one asked for, so
    /// "Settings changed" stays off and picking the model again does not reload it.
    pub async fn load(
        self: Arc<Self>,
        model: PathBuf,
        settings: ResolvedLoad,
        footprint: Footprint,
        image_file_left_out: bool,
    ) -> AppResult<()> {
        if !model.is_file() {
            return Err(AppError::new(
                "model_missing",
                "The model file could not be found.",
                "Pick the file again; it may have been moved or deleted.",
                model.display().to_string(),
            ));
        }
        let setup = self.load_setup.lock().await;
        // The same model picked again while it loads: wait for that load, do not restart
        // it.
        if let Some(seq) = self.loads.same_in_progress(&model, &settings) {
            drop(setup);
            return self.wait_for_load(seq, &model).await;
        }
        // 0.1.0: never on top of a local Studio job, and with the memory as it is after one.
        // Waiting here, with the setup lock held, keeps the loads asked for meanwhile in
        // their order. From here until its server runs, no Studio job gets the card.
        let studio_pass = self.wait_for_studio().await;
        // 0.0.7 (P6): the backend is picked before anything changes. One that cannot run
        // here (`backend_unavailable`) leaves the loaded model as it is, and its error goes
        // back to the caller; before, the loaded model was stopped first and the status
        // showed no error.
        let (first, candidates) = self.choose(&settings).await?;
        // From here this is the current load. A newer one replaces it; the ticket marks
        // it as over on every way out of this function.
        let ticket = LoadTicket::begin(&self.loads, &model, &settings);
        let seq = ticket.seq;
        let stops = self.stop_server().await;
        if let Ok(mut c) = self.current.lock() {
            *c = Some(Loaded {
                path: model.clone(),
                resolved: settings.clone(),
                footprint,
                ready_ram: None,
                default_temp: None,
            });
        }
        self.forget_report();
        let model_name = model
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Ok(mut t) = self.tail.lock() {
            t.clear();
        }
        self.keep_awake();
        self.update(|s| {
            *s = RuntimeStatusDto {
                state: RuntimeStateDto::Starting,
                backend: Some(kind_name(first.backend.kind).to_string()),
                device: shown_device(
                    first.device.as_deref(),
                    first.hip_visible_devices.as_deref(),
                ),
                model_path: Some(model.display().to_string()),
                model_name: Some(model_name.clone()),
                load_stage: Some(LoadStage::Starting),
                ctx_source: Some(settings.ctx_source),
                adjustments: if image_file_left_out {
                    vec![LoadStage::RetryingWithoutImageFile { memory: false }]
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
        });

        let port = match runtime::free_loopback_port() {
            Ok(port) => port,
            Err(e) => {
                // The status says Starting by now: it must say how this load ended.
                let err = AppError::internal(format!("no free port: {e}"));
                self.update(|s| mark_failed(s, err.clone(), None));
                return Err(err);
            }
        };
        let mmproj = settings
            .mmproj
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_file());
        let speedup_file = match &settings.speculation {
            runtime::Speculation::Mtp { file: Some(path) } => Some(path.clone()),
            _ => None,
        };
        let mut launch = launch_config(
            &settings,
            &first,
            model.clone(),
            mmproj.clone(),
            port,
            runtime::random_api_key(),
        );
        if let Some(st) = self.app.try_state::<crate::state::AppState>() {
            launch.slot_save_path =
                crate::chat_memory::slot_dir_if_enabled(&self.app, &st.store).await;
        }
        // CN4: a paired computer with "Use its memory too" on lends its graphics memory over
        // the home network; weights are auto-balanced from free memory on both computers and
        // any failure loads locally with a clear fallback status.
        if launch.role == runtime::ServerRole::Chat
            && launch.uses_device()
            && let Some(connect) = self
                .app
                .try_state::<Arc<crate::connect::ConnectState>>()
                .map(|c| Arc::clone(&c))
            && let Some(target_name) = connect.borrow_target_name()
        {
            self.update(|s| {
                s.split = Some(SplitStatusDto {
                    state: SplitStateDto::Connecting,
                    peer_name: target_name.clone(),
                    local_percent: None,
                    remote_percent: None,
                    local_free_bytes: None,
                    remote_free_bytes: None,
                    fallback_reason: None,
                });
            });
            let found = self.backends(false).await;
            let local_free = local_free_bytes_for_candidate(&found, &first);
            match connect.borrow_memory().await {
                crate::connect::memory::BorrowOutcome::Connected(borrowed) => {
                    let alloc = crate::connect::memory::compute_even_split(
                        local_free,
                        borrowed.remote_free_bytes,
                    );
                    launch.rpc = Some(runtime::RpcSplit {
                        port: borrowed.port,
                        weights: vec![alloc.local_weight, alloc.remote_weight],
                    });
                    self.update(|s| {
                        s.split = Some(active_split(&launch, &borrowed.peer_name, &alloc));
                    });
                }
                crate::connect::memory::BorrowOutcome::Fallback { peer_name, reason } => {
                    let dto_reason = match reason {
                        crate::connect::memory::SplitFallbackReason::Unreachable => {
                            SplitFallbackReasonDto::Unreachable
                        }
                        crate::connect::memory::SplitFallbackReason::ModelLoaded => {
                            SplitFallbackReasonDto::ModelLoaded
                        }
                        crate::connect::memory::SplitFallbackReason::NotAllowed => {
                            SplitFallbackReasonDto::NotAllowed
                        }
                        crate::connect::memory::SplitFallbackReason::NotSharing => {
                            SplitFallbackReasonDto::NotSharing
                        }
                        crate::connect::memory::SplitFallbackReason::EngineMismatch => {
                            SplitFallbackReasonDto::EngineMismatch
                        }
                        crate::connect::memory::SplitFallbackReason::Busy => {
                            SplitFallbackReasonDto::Busy
                        }
                        crate::connect::memory::SplitFallbackReason::Failed => {
                            SplitFallbackReasonDto::Failed
                        }
                    };
                    self.update(|s| {
                        s.split = Some(SplitStatusDto {
                            state: SplitStateDto::Fallback,
                            peer_name: peer_name.clone(),
                            local_percent: None,
                            remote_percent: None,
                            local_free_bytes: local_free,
                            remote_free_bytes: None,
                            fallback_reason: Some(dto_reason),
                        });
                    });
                }
                crate::connect::memory::BorrowOutcome::Disabled => {
                    self.update(|s| s.split = None);
                }
            }
        }
        let spec = StartSpec {
            backend: first.backend.clone(),
            launch,
            load_timeout: load_timeout(&model),
        };

        // An unload since this load stopped the old server (the wait for a paired computer
        // takes up to half a minute) found no session to stop: it ends this load here. From
        // here until the session is stored it waits for the lock, and then stops that.
        let mut slot = self.session.lock().await;
        if self.stops.load(Ordering::Relaxed) != stops {
            drop(slot);
            self.give_back_borrowed_memory().await;
            if let Ok(mut c) = self.current.lock() {
                *c = None;
            }
            self.update(unloaded_before_it_started);
            return Err(cancelled_error());
        }

        // Events: progress and state for the UI; stderr kept in a small ring for details.
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<ServerEvent>();
        // 0.0.7 (P2): told once the events up to the first ready server are handled, so an
        // image file that could not be read is remembered before the load reports ready.
        let (handled_tx, handled_rx) = oneshot::channel::<()>();
        let me = Arc::clone(&self);
        let events_model = model.clone();
        tokio::spawn(async move {
            let mut handled_tx = Some(handled_tx);
            while let Some(event) = rx.recv().await {
                // An older load's server is being stopped: where it went is not news.
                if matches!(event, ServerEvent::Memory(_)) && !me.loads.is_current(seq) {
                    continue;
                }
                // The image file could not be read, so the model is loading again without
                // it: remembered (on its Installed row) before anything after it is handled,
                // and what runs (what "Settings changed" compares) has none. Left out for
                // memory, the file is fine and the load is still the one asked for.
                if matches!(
                    event,
                    ServerEvent::Stage(LoadStage::RetryingWithoutImageFile { memory: false })
                ) && let Some(image) = &mmproj
                {
                    me.remember_unreadable_image_file(&events_model, image)
                        .await;
                    if me.loads.is_current(seq)
                        && let Ok(mut current) = me.current.lock()
                        && let Some(loaded) = current.as_mut()
                    {
                        loaded.resolved.mmproj = None;
                    }
                }
                // [0.6.0 D1.4c] The speed-up file could not be read, so the supervisor is
                // retrying once with n-gram speculation: remember it as unreadable before
                // ready so later loads leave it out until it changes or the user forgets it.
                // Left out for memory, the file is fine and the load is still the one asked for.
                if matches!(
                    event,
                    ServerEvent::Stage(LoadStage::RetryingWithoutSpeedUp { memory: false })
                ) && let Some(speedup) = &speedup_file
                {
                    me.remember_unreadable_speedup_file(&events_model, speedup)
                        .await;
                    if me.loads.is_current(seq)
                        && let Ok(mut current) = me.current.lock()
                        && let Some(loaded) = current.as_mut()
                    {
                        loaded.resolved.speculation = runtime::Speculation::Ngram;
                    }
                }
                let ready = matches!(event, ServerEvent::State(ServerState::Ready));
                me.on_event(event);
                if ready && let Some(tx) = handled_tx.take() {
                    let _ = tx.send(());
                }
            }
        });

        let cancel = CancellationToken::new();
        let (ready_tx, ready_rx) = oneshot::channel::<Result<(), ()>>();
        let ready_tx = StdMutex::new(Some(ready_tx));
        let me = Arc::clone(&self);
        let supervisor = Supervisor::local(candidates, tx);
        let token = cancel.clone();
        let task = tokio::spawn(async move {
            let me2 = Arc::clone(&me);
            let exit = supervisor
                .run(spec, token, move |server, running| {
                    // A newer load is about to stop this server; its state is not news.
                    if !me2.loads.is_current(seq) {
                        return;
                    }
                    let props = server.props().clone();
                    if let Some(pid) = server.pid() {
                        crate::children::track(&me2.app, pid, &running.backend.server);
                    }
                    // 0.0.7 review M1: the computer's memory before any saved copy of a
                    // chat, to tell later how many the server holds.
                    if let Ok(mut current) = me2.current.lock()
                        && let Some(loaded) = current.as_mut()
                    {
                        loaded.ready_ram =
                            models::hardware::system_memory().map(|m| m.available_bytes);
                        loaded.default_temp = props.default_temperature();
                    }
                    if let Ok(mut e) = me2.endpoint.lock() {
                        *e = Some(Endpoint {
                            base_url: server.base_url(),
                            api_key: server.api_key().to_string(),
                            model: running.launch.model.clone(),
                            n_ctx: props.n_ctx,
                        });
                    }
                    if let Some(mem) = me2.app.try_state::<crate::chat_memory::ChatMemoryState>() {
                        let model_name = running
                            .launch
                            .model
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let model_size_bytes = std::fs::metadata(&running.launch.model)
                            .map(|m| m.len())
                            .unwrap_or(0);
                        let speculation = match &running.launch.speculation {
                            runtime::Speculation::None => "none".to_string(),
                            runtime::Speculation::Ngram => "ngram".to_string(),
                            runtime::Speculation::Mtp { file } => format!(
                                "mtp:{}",
                                file.as_ref()
                                    .and_then(|p| p.file_name())
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            ),
                        };
                        mem.on_model_loaded(crate::chat_memory::SnapshotKey {
                            model_name,
                            model_size_bytes,
                            engine_build: running.backend.build.clone(),
                            ctx: props.n_ctx,
                            save_memory: running.launch.save_memory,
                            device_kind: kind_name(running.backend.kind).to_string(),
                            speculation,
                        });
                    }
                    me2.keep_awake();
                    me2.update(|s| {
                        s.state = RuntimeStateDto::Ready;
                        s.progress = Some(1.0);
                        s.backend = Some(kind_name(running.backend.kind).to_string());
                        s.device = shown_device(
                            running.launch.device.as_deref(),
                            running.launch.hip_visible_devices.as_deref(),
                        );
                        s.n_ctx = Some(props.n_ctx);
                        s.supports_tools = props.chat_template_caps.supports_tool_calls;
                        s.preserve_reasoning = props.chat_template_caps.supports_preserve_reasoning;
                        s.vision = props.modalities.vision;
                        s.error = None;
                        s.load_failure = None;
                        s.load_stage = None;
                    });
                    if running.launch.rpc_split().is_none() {
                        me2.update(split_lost);
                        // It fell back to this computer alone, or was never split.
                        let me3 = Arc::clone(&me2);
                        tokio::spawn(async move {
                            if me3.loads.is_current(seq) {
                                me3.give_back_borrowed_memory().await;
                            }
                        });
                    }
                    // Item 6: the report may have come before the device was final.
                    me2.refresh_placement();
                    if let Ok(mut slot) = ready_tx.lock()
                        && let Some(tx) = slot.take()
                    {
                        let _ = tx.send(Ok(()));
                    }
                })
                .await;
            // A newer load publishes its own server; do not wipe that.
            if me.loads.is_current(seq) {
                if let Ok(mut e) = me.endpoint.lock() {
                    *e = None;
                }
                crate::children::untrack(&me.app);
                me.give_back_borrowed_memory().await;
            }
            exit
        });
        *slot = Some(Session { seq, cancel, task });
        drop(slot);
        // The status and the session show this load now: a Studio job sees it (and an
        // unload for one stops it).
        drop(studio_pass);
        drop(setup);

        // Wait for the first ready server, or for the supervisor to give up.
        let outcome = ready_rx.await;
        if matches!(outcome, Ok(Ok(()))) {
            // Its events handled first (an image file that could not be read is remembered
            // then), so what the caller reads next agrees with it. A moment at most.
            let _ = tokio::time::timeout(Duration::from_secs(10), handled_rx).await;
            tracing::info!(model = %model_name, "model ready");
            return Ok(());
        }
        // This load's own session only: by now the slot may hold a newer load's server,
        // which must be left alone. `None`: an unload or a newer load took this one and
        // stopped it.
        let mine = {
            let mut slot = self.session.lock().await;
            if slot.as_ref().is_some_and(|s| s.seq == seq) {
                slot.take()
            } else {
                None
            }
        };
        let exit = match mine {
            Some(s) => s.task.await.map_err(|e| e.to_string()),
            None => Ok(SupervisorExit::Stopped),
        };
        if !ticket.is_current() {
            // Another model was picked meanwhile. That load owns the status now, and the
            // user must not be told that this one "was cancelled".
            return Err(replaced_error());
        }
        let (err, failure) = match exit {
            Ok(SupervisorExit::Failed(failure)) => (
                load_error(&failure, self.tail_text(), self.ended_on()),
                Some(failure),
            ),
            // Stopped by an unload (the model or its backend was removed). The unload has
            // reset the status; there is nothing to mark as failed.
            Ok(SupervisorExit::Stopped) => return Err(cancelled_error()),
            // The task that runs the server ended by itself, which only a bug does. It
            // used to be reported as "Loading was cancelled".
            Err(why) => (loader_stopped_error(why, self.tail_text()), None),
        };
        self.update(|s| mark_failed(s, err.clone(), failure));
        Err(err)
    }

    /// When `model` is already being loaded with the same choices: waits for that load
    /// and returns how it ended. `None` when no such load is in progress.
    pub async fn join_load(&self, model: &Path, settings: &ResolvedLoad) -> Option<AppResult<()>> {
        let seq = self.loads.same_in_progress(model, settings)?;
        Some(self.wait_for_load(seq, model).await)
    }

    /// Waits until load `seq` (of `model`) is over and returns how it ended.
    async fn wait_for_load(&self, seq: u64, model: &Path) -> AppResult<()> {
        self.loads.finished(seq).await;
        let now = self.status();
        let wanted = model.display().to_string();
        if now.model_path.as_deref() != Some(wanted.as_str()) {
            return Err(replaced_error());
        }
        if now.state == RuntimeStateDto::Ready {
            Ok(())
        } else {
            Err(now.error.unwrap_or_else(cancelled_error))
        }
    }

    fn on_event(&self, event: ServerEvent) {
        match event {
            ServerEvent::Progress { stage, value } => self.update(|s| {
                if let Some(name) = &stage {
                    s.load_stage = Some(LoadStage::from_llama_stage(name));
                }
                if stage.is_some() {
                    s.stage = stage;
                }
                s.progress = value;
            }),
            ServerEvent::Offloaded { layers, total } => self.update(|s| {
                s.offloaded_layers = Some(layers);
                s.total_layers = Some(total);
            }),
            ServerEvent::Log(line) => {
                if let Ok(mut t) = self.tail.lock() {
                    if t.len() >= TAIL_LINES {
                        t.pop_front();
                    }
                    t.push_back(line);
                }
            }
            ServerEvent::Restarting { attempt, max } => {
                tracing::warn!(
                    attempt,
                    max,
                    "llama-server stopped unexpectedly; restarting"
                );
                self.forget_report();
                self.update(|s| {
                    s.state = RuntimeStateDto::Starting;
                    s.stage = Some(format!("Restarting after a crash ({attempt} of {max})"));
                    s.load_stage = Some(LoadStage::Restarting { attempt, max });
                    s.progress = None;
                    s.placement = None;
                    // The restart is always on this computer alone.
                    split_lost(s);
                });
            }
            ServerEvent::SteppedDown { from, to, reason } => {
                tracing::warn!(%from, %to, ?reason, "stepping down to another backend");
                let stage = LoadStage::SteppingDown {
                    from,
                    to,
                    reason: reason.clone(),
                };
                self.forget_report();
                self.update(|s| {
                    s.state = RuntimeStateDto::Starting;
                    s.placement = None;
                    s.backend = Some(kind_name(to).to_string());
                    s.stage = Some(format!(
                        "{} failed ({}); trying {}",
                        kind_name(from),
                        reason.user_message(),
                        kind_name(to)
                    ));
                    s.adjustments.push(stage.clone());
                    s.load_stage = Some(stage);
                });
            }
            // A typed transition with no event of its own (WP1a's retries): shown as the
            // current stage, and kept as an adjustment of this load.
            ServerEvent::Stage(stage) => {
                // A retry starts another server: the last one's report no longer applies.
                if stage.is_adjustment() {
                    self.forget_report();
                }
                self.update(|s| {
                    if stage.is_adjustment() {
                        s.adjustments.push(stage.clone());
                        s.placement = None;
                    }
                    s.load_stage = Some(stage);
                });
            }
            ServerEvent::State(ServerState::Failed(failure)) => {
                let err = load_error(&failure, self.tail_text(), self.ended_on());
                self.update(|s| mark_failed(s, err, Some(failure)));
            }
            ServerEvent::State(_) | ServerEvent::Exited { .. } => {}
            ServerEvent::Memory(report) => self.on_memory(report),
        }
    }

    /// The ready line's memory report (item 6, I6-7): kept for what a load that replaces
    /// this model frees, and turned into "Where the model went" (`placement`, with the
    /// offloaded layer counts) for the launch this attempt made. That launch is the
    /// resolved one, except after a retry with As much as fits (custom placement cleared)
    /// and on the processor after a step-down, which the status's adjustments and backend
    /// say; both are updated from the same event stream, before this report.
    fn on_memory(&self, report: MemoryReport) {
        if let Ok(mut r) = self.report.lock() {
            *r = Some(report);
        }
        self.refresh_placement();
    }

    /// "Where the model went" from the kept memory report, if there is one. Called when the
    /// report arrives and again when the server is ready (the two may come in either order,
    /// and the ready line's device name is final only then).
    fn refresh_placement(&self) {
        let Some(report) = self.report.lock().ok().and_then(|r| r.clone()) else {
            return;
        };
        let Some(loaded) = self.current.lock().ok().and_then(|c| c.clone()) else {
            return;
        };
        let status = self.status();
        let (kind, gpu, fine) = attempt_launch(&loaded.resolved, &status);
        let device_description = kind.zip(status.device.as_deref()).and_then(|(kind, name)| {
            self.cached_backends()?.iter().find_map(|(b, p)| {
                (b.kind == kind)
                    .then(|| p.devices.iter().find(|d| d.name == name))
                    .flatten()
                    .map(|d| usage::escape_text(&d.description, 80))
            })
        });
        let placement = crate::offload::placement_from_report(
            &report,
            &crate::offload::LaunchFacts {
                sizes: loaded.footprint.layers.as_deref(),
                graphics: gpu != GpuUse::Off && status.device.is_some(),
                gpu,
                fine: &fine,
                device_description,
                apple: kind == Some(BackendKind::Metal),
                projector_bytes: loaded.footprint.projector_bytes,
                speedup_bytes: loaded.footprint.speedup_bytes,
            },
        );
        self.update(|s| {
            if let (Some(on), Some(units)) = (placement.layers_on_graphics, placement.units) {
                s.offloaded_layers = Some(on);
                s.total_layers = Some(units);
            }
            s.placement = Some(placement);
        });
    }

    /// Forgets the running server's memory report (a load, a retry or an unload starts).
    fn forget_report(&self) {
        if let Ok(mut r) = self.report.lock() {
            *r = None;
        }
    }

    /// 0.0.7 (P2): the image file `image` could not be read with `model`; remembered on the
    /// model's Installed row, so later loads leave it out until it changes.
    async fn remember_unreadable_image_file(&self, model: &Path, image: &Path) {
        use tauri::Manager;
        if let Some(state) = self.app.try_state::<AppState>() {
            crate::hub::image_file::mark_unreadable(&state.store, model, image).await;
        }
    }

    /// [0.6.0 D1.4c] The speed-up file `speedup` could not be read with `model`; remembered on
    /// the model's Installed row, so later loads fall back to n-gram speculation until it changes
    /// or the user chooses *Use the speed-up file again*.
    async fn remember_unreadable_speedup_file(&self, model: &Path, speedup: &Path) {
        use tauri::Manager;
        if let Some(state) = self.app.try_state::<AppState>() {
            crate::hub::speedup_file::mark_unreadable(&state.store, model, speedup).await;
        }
    }

    /// The backend the current load ended on (after any step-down), for the advice of its
    /// failure ([`LoadFailure::next_step_on`]).
    fn ended_on(&self) -> Option<BackendKind> {
        self.status().backend.as_deref().and_then(backend_kind)
    }

    /// Unloads the model outside the D3 rules: removing the model or its backend. Like any
    /// newer unload, it cancels the change that waits for the model to be free first, so
    /// that change cannot load the model again once this has stopped it.
    pub async fn unload(&self) {
        self.cancel_waiting();
        self.stop_server().await;
    }

    /// Stops the server and resets the status, as part of a change that already went
    /// through [`Self::before_change`] (a load, "Unload to free memory", the backend check):
    /// the change that waits, if one does, is newer and stays. Returns this stop's number
    /// (`stops`), which a load keeps to see a later one.
    pub async fn stop_server(&self) -> u64 {
        let mut stopping = self.stopping.lock().await;
        if let Some(st) = self.app.try_state::<crate::state::AppState>() {
            crate::chat_memory::save_active_before_unload(&self.app, &st).await;
        }
        let (taken, stop) = {
            let mut slot = self.session.lock().await;
            (slot.take(), self.stops.fetch_add(1, Ordering::Relaxed) + 1)
        };
        if let Some(session) = taken {
            self.update(|s| s.state = RuntimeStateDto::Stopping);
            session.cancel.cancel();
            // No wait between taking the session and this: a dropped stop loses no server.
            *stopping = Some(session.task);
        }
        if wait_for_end(&mut stopping, Duration::from_secs(15)).await {
            tracing::info!("model unloaded");
        }
        self.give_back_borrowed_memory().await;
        if let Ok(mut e) = self.endpoint.lock() {
            *e = None;
        }
        if let Ok(mut c) = self.current.lock() {
            *c = None;
        }
        if let Some(mem) = self.app.try_state::<crate::chat_memory::ChatMemoryState>() {
            mem.on_model_unloaded();
        }
        self.forget_report();
        self.update(|s| *s = RuntimeStatusDto::default());
        stop
    }

    /// CN4: closes the tunnel to a paired computer whose memory a split model used, once its
    /// llama-server has ended, so that computer can stop its helper and lend to others again.
    async fn give_back_borrowed_memory(&self) {
        let connect = self
            .app
            .try_state::<Arc<crate::connect::ConnectState>>()
            .map(|c| Arc::clone(&c));
        if let Some(connect) = connect {
            connect.stop_borrowing(None).await;
        }
    }

    /// Stops the server on app exit.
    pub async fn shutdown(&self) {
        if let Some(st) = self.app.try_state::<crate::state::AppState>() {
            crate::chat_memory::save_active_before_unload(&self.app, &st).await;
        }
        let taken = self.session.lock().await.take();
        if let Some(session) = taken {
            session.cancel.cancel();
            let _ = tokio::time::timeout(Duration::from_secs(5), session.task).await;
        }
        if let Some(mem) = self.app.try_state::<crate::chat_memory::ChatMemoryState>() {
            mem.on_model_unloaded();
        }
    }
}

/// Waits, at most `limit`, for the task in `ending`, if there is one, then lets go of it; says
/// whether there was one. Dropped while it waits, it leaves the task there for the next call.
async fn wait_for_end<T>(ending: &mut Option<tokio::task::JoinHandle<T>>, limit: Duration) -> bool {
    let Some(task) = ending.as_mut() else {
        return false;
    };
    let _ = tokio::time::timeout(limit, task).await;
    *ending = None;
    true
}

/// One user of the local model (a chat turn, a model check): counted in the busy counter
/// while it lives, and stopped by "Stop and restart" (D3).
pub struct ModelUse {
    _busy: BusyGuard,
    gate: Arc<ChangeGate>,
    id: u64,
}

impl Drop for ModelUse {
    fn drop(&mut self) {
        self.gate.remove_user(self.id);
    }
}

/// For the one line where a chat turn or a model check starts (D3): while it uses the
/// local model (`model_ref` starts with `local:`) it is counted as busy, and "Stop and
/// restart" stops it with `stop`. `None` for a model of an endpoint.
pub fn use_local_model(
    state: &AppState,
    model_ref: &str,
    kind: BusyKind,
    stop: &CancellationToken,
) -> Option<ModelUse> {
    model_ref
        .starts_with("local:")
        .then(|| state.runtime.hold(&state.model_busy, kind, stop.clone()))
}

/// The launch of `model` on candidate `first` as `settings` resolved it: the context,
/// "Use the graphics card" (always off on the processor), Save memory, Keep in memory and
/// Faster replies.
/// The old `gpu_layers` field is left at its default: the arguments read `gpu` only.
fn launch_config(
    settings: &ResolvedLoad,
    first: &Candidate,
    model: PathBuf,
    mmproj: Option<PathBuf>,
    port: u16,
    api_key: String,
) -> LaunchConfig {
    let gpu = if first.backend.kind == BackendKind::Cpu {
        GpuUse::Off
    } else {
        settings.gpu
    };
    LaunchConfig {
        mmproj,
        device: first.device.clone(),
        gpu,
        save_memory: settings.save_memory,
        keep_in_memory: settings.keep_in_memory,
        hip_visible_devices: first.hip_visible_devices.clone(),
        // Item 6: only what reaches the command line; without a device the placement
        // words are left out by `build_args` (threads and fast attention stay).
        fine: settings.fine.clone(),
        // 0.0.7 review M2: sized for this computer when the load was resolved.
        ctx_checkpoints: settings.ctx_checkpoints,
        // 0.5.0 D1: Faster replies, on the processor as on a graphics card.
        speculation: settings.speculation.clone(),
        // 0.6.5 C23: optional built-in --chat-template override.
        chat_template: settings.chat_template.clone(),
        ..LaunchConfig::new(model, settings.ctx, port, api_key)
    }
}

/// Estimates free memory bytes on the local device chosen by `first`, for balancing a split
/// model load with a paired computer.
fn local_free_bytes_for_candidate(
    found: &[(Backend, ProbeResult)],
    first: &Candidate,
) -> Option<u64> {
    let probe = found
        .iter()
        .find(|(b, _)| b.kind == first.backend.kind)
        .map(|(_, p)| p);
    let device = probe.and_then(|p| {
        if first.device.is_some() {
            // The launch may name it otherwise than the probe does ([`launch_device`]).
            p.devices.iter().find(|d| {
                let (name, hip) = launch_device(first.backend.kind, d);
                first.device == Some(name) && first.hip_visible_devices == hip
            })
        } else {
            runtime::pick_device(&p.devices)
        }
    });
    crate::connect::memory::estimate_device_free_bytes(first.backend.kind, device)
}

/// The candidate a load with `settings` would start on (the settings panel's measurement
/// uses its backend, device and ROCm mask), or `None` when it could not start.
pub(crate) fn planned_candidate(
    found: &[(Backend, ProbeResult)],
    settings: &ResolvedLoad,
) -> Option<Candidate> {
    first_candidate(found, settings)
        .ok()
        .map(|(first, _)| first)
}

/// 0.3.0 Voice: where the voice engine's own server may start, from the probes a chat load
/// reads: on a graphics device when Auto would pick one for a chat model (Metal or Vulkan,
/// never CUDA or ROCm, [`auto_choice`]), and on the processor.
pub(crate) fn voice_candidates(
    found: &[(Backend, ProbeResult)],
) -> (Option<Candidate>, Option<Candidate>) {
    let candidates = RuntimeManager::candidates(found, None);
    let card = auto_choice(&candidates)
        .filter(|c| c.backend.kind != BackendKind::Cpu)
        .cloned();
    let processor = explicit_choice(&candidates, kind_name(BackendKind::Cpu)).cloned();
    (card, processor)
}

/// What the attempt now running launched with, for its memory report: the backend in the
/// status (after a step-down, the one stepped down to; on the processor nothing goes to a
/// graphics device), and the resolved "Use the graphics card" and Fine control, except
/// after the retry with As much as fits (the custom placement cleared, item 6 3.3).
fn attempt_launch(
    resolved: &ResolvedLoad,
    status: &RuntimeStatusDto,
) -> (Option<BackendKind>, GpuUse, runtime::FineLaunch) {
    let kind = status.backend.as_deref().and_then(backend_kind);
    let less_gpu = status
        .adjustments
        .iter()
        .any(|a| matches!(a, LoadStage::RetryingWithLessGpu { .. }));
    let gpu = match kind {
        Some(BackendKind::Cpu) | None => GpuUse::Off,
        Some(_) if less_gpu => GpuUse::Fit,
        Some(_) => resolved.gpu,
    };
    let mut fine = resolved.fine.clone();
    if less_gpu {
        fine.gpu_layers = None;
        fine.experts_on_cpu = runtime::ExpertsOnCpu::None;
    }
    (kind, gpu, fine)
}

/// The backend named `name` in the status (`kind_name`).
fn backend_kind(name: &str) -> Option<BackendKind> {
    [
        BackendKind::Cpu,
        BackendKind::Vulkan,
        BackendKind::Cuda,
        BackendKind::Rocm,
        BackendKind::Metal,
    ]
    .into_iter()
    .find(|k| kind_name(*k) == name)
}

/// The candidate a load starts on and the list it may step down through: the backend the
/// user chose, or Auto's pick (D3), from the probes. Only the settings decide it, never
/// the backend the last load ended up on, so Reload after a step-down tries the chosen
/// backend (and the whole graphics card) again.
fn first_candidate(
    found: &[(Backend, ProbeResult)],
    settings: &ResolvedLoad,
) -> AppResult<(Candidate, Vec<Candidate>)> {
    let candidates = RuntimeManager::candidates(found, settings.device.as_deref());
    let first = match settings.backend.as_deref() {
        Some(choice) => match explicit_choice(&candidates, choice) {
            Some(c) => c.clone(),
            None => {
                let why = found
                    .iter()
                    .find(|(b, _)| kind_name(b.kind) == choice)
                    .and_then(|(_, p)| p.error.as_ref().map(|e| e.to_string()))
                    .unwrap_or_else(|| "not installed".to_string());
                return Err(AppError::new(
                    "backend_unavailable",
                    format!("The {choice} backend is not usable on this computer."),
                    "Pick Auto in Settings → Local models, or run the backend check in Settings → Diagnostics.",
                    why,
                ));
            }
        },
        None => auto_choice(&candidates).cloned().ok_or_else(|| {
            AppError::new(
                "no_usable_backend",
                "No llama.cpp backend could start on this computer.",
                if candidates.is_empty() {
                    "Run the backend check in Settings → Diagnostics and copy the report into a bug report."
                } else {
                    // Only CUDA or ROCm work here; Auto never picks them (D3).
                    "Pick CUDA or ROCm in Settings → Local models, or run the backend check in Settings → Diagnostics."
                },
                found
                    .iter()
                    .map(|(b, p)| format!("{}: {:?}", b.kind, p.error))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })?,
    };
    Ok((first, candidates))
}

/// A backend chosen in Settings that is not usable, when the reason is that the app moved to
/// a newer build since it was downloaded. A pack's folder carries the build, so after an update
/// the lock names a folder that is not there yet while the old one sits unused beside it; the
/// error then says so, and what to do, instead of blaming the computer. It stays an error, never
/// a quiet switch to another backend, and nothing is downloaded without a click: the download is
/// hundreds of megabytes. Any other error comes back as it was.
fn older_build_error(
    err: AppError,
    choice: Option<&str>,
    lock: &runtime::llama::lock::LlamaLock,
    platform: &str,
    packs_dir: &Path,
) -> AppError {
    if err.code != "backend_unavailable" {
        return err;
    }
    let Some(pack) = choice.and_then(|c| {
        lock.packs
            .iter()
            .find(|p| p.platform == platform && kind_name(p.backend) == c)
    }) else {
        return err;
    };
    if runtime::packs::state(pack, packs_dir) == runtime::packs::PackState::Installed
        || !runtime::packs::older_builds(pack, packs_dir)
            .iter()
            .any(|o| o.complete)
    {
        return err;
    }
    let size = pack.download_size();
    let size = if size >= 1_000_000_000 {
        format!("{:.1} GB", size as f64 / 1e9)
    } else {
        format!("{} MB", (size as f64 / 1e6).round())
    };
    AppError::new(
        "backend_unavailable",
        format!(
            "The {} download on this computer is from an older version of the app, so it can't be used.",
            pack.title
        ),
        format!(
            "Download it again in Settings → Local models → Backend downloads ({size}), or pick Auto."
        ),
        format!("{} is not installed; {}", pack.dir, err.details),
    )
}

/// The backend a load would start on: the user's choice (`backend`), or Auto's pick.
/// `None` when it cannot start anywhere.
pub(crate) fn planned_backend(
    found: &[(Backend, ProbeResult)],
    backend: Option<&str>,
    device: Option<&str>,
) -> Option<BackendKind> {
    let candidates = RuntimeManager::candidates(found, device);
    match backend {
        Some(choice) => explicit_choice(&candidates, choice),
        None => auto_choice(&candidates),
    }
    .map(|c| c.backend.kind)
}

/// Marks the status as a failed load. The stage is cleared, as on Ready; the adjustments
/// stay, since they explain the failure. `failure` is why it failed, when the runner said so
/// (0.3.0 F7): the header offers no second try for one that cannot pass.
fn mark_failed(s: &mut RuntimeStatusDto, err: AppError, failure: Option<LoadFailure>) {
    s.state = RuntimeStateDto::Failed;
    s.progress = None;
    s.load_stage = None;
    s.error = Some(err);
    s.load_failure = failure;
}

/// The status after a load that an unload ended before its server started: as the unload left
/// it, without what the load may have written since.
fn unloaded_before_it_started(s: &mut RuntimeStatusDto) {
    if s.state == RuntimeStateDto::Starting {
        *s = RuntimeStatusDto::default();
    }
    s.split = None;
}

/// The status of a model that loads split with `peer_name` (CN4). With As much as fits
/// llama.cpp works out the split itself and is not told `alloc`'s weights, so no shares are
/// shown: they would be a guess.
fn active_split(
    launch: &runtime::LaunchConfig,
    peer_name: &str,
    alloc: &crate::connect::memory::SplitAllocation,
) -> SplitStatusDto {
    let told = !crate::offload::is_fit(launch.gpu, &launch.fine);
    SplitStatusDto {
        state: SplitStateDto::Active,
        peer_name: peer_name.to_owned(),
        local_percent: told.then_some(alloc.local_percent),
        remote_percent: told.then_some(alloc.remote_percent),
        local_free_bytes: alloc.local_free_bytes,
        remote_free_bytes: alloc.remote_free_bytes,
        fallback_reason: None,
    }
}

/// A model that was split with a paired computer runs on this computer alone now: the status
/// no longer says that the other one shares it (CN4).
fn split_lost(s: &mut RuntimeStatusDto) {
    if let Some(split) = s.split.as_mut()
        && split.state == SplitStateDto::Active
    {
        split.state = SplitStateDto::Fallback;
        split.local_percent = None;
        split.remote_percent = None;
        split.remote_free_bytes = None;
        split.fallback_reason = Some(SplitFallbackReasonDto::Failed);
    }
}

/// The code of the error a load ends with when a newer load replaced it. The UI shows
/// nothing for it.
pub const LOAD_REPLACED: &str = "load_replaced";

fn replaced_error() -> AppError {
    AppError::new(
        LOAD_REPLACED,
        "Another model was picked while this one was loading.",
        "Nothing to do: the model picked last is the one being loaded.",
        String::new(),
    )
}

/// A change that waited for the model to be free was cancelled (a newer change, or
/// Cancel). Same code as a replaced load: the UI shows nothing for it.
fn wait_cancelled_error() -> AppError {
    AppError::new(
        LOAD_REPLACED,
        "The change was cancelled before the model was free.",
        "Nothing to do.",
        String::new(),
    )
}

fn cancelled_error() -> AppError {
    AppError::new(
        "load_cancelled",
        "Loading was stopped.",
        "Pick the model again to load it.",
        String::new(),
    )
}

fn loader_stopped_error(why: String, tail: String) -> AppError {
    AppError::new(
        "load_crashed",
        "The model could not be loaded: the loader stopped unexpectedly.",
        "Try again. If it keeps happening, run the backend check in Settings → Diagnostics and send the report.",
        format!("{why}\n{tail}"),
    )
}

pub fn kind_name(kind: BackendKind) -> &'static str {
    kind.as_str()
}

/// Auto's pick (D3) on the computer this build runs on.
fn auto_choice(candidates: &[Candidate]) -> Option<&Candidate> {
    auto_choice_on(std::env::consts::OS, std::env::consts::ARCH, candidates)
}

/// Auto's pick (D3) for an operating system and processor (`std::env::consts` names):
/// the first of Metal, Vulkan or CPU. CUDA and ROCm are only used when the user picks
/// them, even when Vulkan does not work. Where [`auto_prefers_cpu_on`] holds, the CPU is
/// taken before Metal when both work.
fn auto_choice_on<'a>(os: &str, arch: &str, candidates: &'a [Candidate]) -> Option<&'a Candidate> {
    let auto = |skip_metal: bool| {
        candidates.iter().find(|c| match c.backend.kind {
            BackendKind::Cuda | BackendKind::Rocm => false,
            BackendKind::Metal => !skip_metal,
            BackendKind::Vulkan | BackendKind::Cpu => true,
        })
    };
    auto(auto_prefers_cpu_on(os, arch)).or_else(|| auto(false))
}

/// Whether Auto leaves Metal to an explicit choice: on a Mac with an Intel processor.
/// llama.cpp's Metal backend is unreliable on Intel integrated graphics, so such a Mac
/// runs models on the CPU unless the user picks Metal in Settings → Local models (worth
/// trying with a Radeon GPU). The universal app runs natively on both kinds of Mac, so
/// the processor this build was compiled for is the processor it runs on.
pub fn auto_prefers_cpu_on(os: &str, arch: &str) -> bool {
    os == "macos" && arch == "x86_64"
}

/// [`auto_prefers_cpu_on`] for the computer this build runs on.
pub fn auto_prefers_cpu() -> bool {
    auto_prefers_cpu_on(std::env::consts::OS, std::env::consts::ARCH)
}

/// The candidate for a backend the user picked in Settings, by its lower-case name.
fn explicit_choice<'a>(candidates: &'a [Candidate], choice: &str) -> Option<&'a Candidate> {
    candidates
        .iter()
        .find(|c| kind_name(c.backend.kind) == choice)
}

/// The `--device` name and `HIP_VISIBLE_DEVICES` for a probed device. The probe's
/// `ROCm<N>` comes from the unmasked HIP enumeration, the numbering `HIP_VISIBLE_DEVICES`
/// uses; with only that card visible, llama.cpp names it `ROCm0`.
pub(crate) fn launch_device(kind: BackendKind, device: &Device) -> (String, Option<String>) {
    if kind == BackendKind::Rocm
        && let Some(index) = device.name.strip_prefix("ROCm")
        && !index.is_empty()
        && index.bytes().all(|b| b.is_ascii_digit())
        && let Ok(index) = index.parse::<u32>()
    {
        return ("ROCm0".to_string(), Some(index.to_string()));
    }
    (device.name.clone(), None)
}

/// 0.1.0 Studio: the free memory on a graphics device now, from what its probe found:
/// `probed_free` bytes free (of `total`, when known) while a model took `at_probe` bytes on
/// it, and a model takes `now` bytes on it now. The model at the probe is counted back (its
/// memory was not free then), at most up to the device's total (a probe that never saw the
/// model, as on Metal, already counts that memory free), then the model now is taken away.
fn free_now(probed_free: u64, total: Option<u64>, at_probe: Option<u64>, now: Option<u64>) -> u64 {
    let free = probed_free.saturating_add(at_probe.unwrap_or(0));
    let free = total.map_or(free, |total| free.min(total.max(probed_free)));
    free.saturating_sub(now.unwrap_or(0))
}

/// 0.1.0 Studio: [`free_now`] for one graphics device, counting only a model that was, or
/// is, on that device: `at_probe` and `now` are the model's (backend, device name, bytes)
/// at the probe and now, and `on_device` says whether a (backend, device name) is the
/// device the free memory is for. A model on another card neither took its memory nor
/// takes it now.
pub(crate) fn free_on_device(
    probed_free: u64,
    total: Option<u64>,
    at_probe: Option<&(String, String, u64)>,
    now: Option<&(String, String, u64)>,
    on_device: &dyn Fn(&str, &str) -> bool,
) -> u64 {
    let bytes = |model: Option<&(String, String, u64)>| {
        model
            .filter(|(backend, device, _)| on_device(backend, device))
            .map(|(_, _, bytes)| *bytes)
    };
    free_now(probed_free, total, bytes(at_probe), bytes(now))
}

/// The device as the probe and Settings name it: a ROCm launch masked to one card passes
/// it as `ROCm0`, but the user picked it by its unmasked number.
fn shown_device(device: Option<&str>, hip_visible_devices: Option<&str>) -> Option<String> {
    match (device, hip_visible_devices) {
        (Some("ROCm0"), Some(index)) => Some(format!("ROCm{index}")),
        (device, _) => device.map(str::to_string),
    }
}

/// The error a failed load ends with. Its advice depends on where the load ended (0.0.7:
/// an unknown failure suggests Processor only only when the load never reached the
/// processor, [`LoadFailure::next_step_on`]).
fn load_error(failure: &LoadFailure, tail: String, ended_on: Option<BackendKind>) -> AppError {
    AppError::new(
        "load_failed",
        failure.user_message(),
        match ended_on {
            Some(backend) => failure.next_step_on(backend),
            None => failure.next_step(),
        },
        format!("{failure:?}\n\n{tail}"),
    )
}

/// Where backends live for this build (ARCHITECTURE.md 7.1).
pub fn layout(app: &AppHandle) -> RuntimeLayout {
    use tauri::Manager;
    let installed_dir = if cfg!(target_os = "macos") {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
    } else if cfg!(windows) {
        app.path()
            .resource_dir()
            .ok()
            .map(|d| d.join("llama").join("main"))
    } else {
        None
    };
    let packs_dir = app
        .path()
        .app_local_data_dir()
        .map(|d| d.join("backends"))
        .unwrap_or_else(|_| PathBuf::from("backends"));
    RuntimeLayout::with_env_override(installed_dir, packs_dir)
}

/// A client for the local llama-server: loopback (no proxy), the per-launch key,
/// and no overall request limit (prompt processing can take minutes).
/// Whether the Vulkan loader library is installed (the GPU driver ships it).
fn vulkan_loader_present() -> bool {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        root.join("System32").join("vulkan-1.dll").is_file()
    } else if cfg!(target_os = "macos") {
        true // Metal is used on macOS; the Vulkan backend is not shipped there.
    } else {
        [
            "/usr/lib/x86_64-linux-gnu/libvulkan.so.1",
            "/usr/lib64/libvulkan.so.1",
            "/usr/lib/libvulkan.so.1",
        ]
        .iter()
        .any(|p| std::path::Path::new(p).exists())
    }
}

/// Tokens generated by the speed check after a load.
const SPEED_TEST_TOKENS: u32 = 24;
/// Below this, a model on a GPU backend is reported as "loaded but slow". Even an 8B
/// model at Q4 on a modest GPU generates well above it; a spill into system memory
/// typically drops it to 1–3 tokens/s.
const SLOW_GPU_TPS: f64 = 5.0;

pub fn local_client(base_url: String, key: String) -> AppResult<agent::OpenAiClient> {
    let mut config = agent::ClientConfig::new(base_url, agent::ProviderKind::LlamaServer);
    config.api_key = Some(key);
    config.loopback = true;
    config.request_timeout = None;
    config.connect_timeout = Duration::from_secs(5);
    agent::OpenAiClient::new(config).map_err(AppError::from)
}

/// [0.6.5 D3.2] Outcome of one 1-minute idle tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IdleTickAction {
    /// Model is in use (or not loaded / still loading) or not yet quiet long enough.
    Keep,
    /// Model is ready, idle, and has exceeded its quiet threshold.
    Unload { minutes: u32 },
}

/// [0.6.5 D3.2] Pure decision for one 1-minute idle tick:
/// - While `is_busy` (any chat turn, model check, other app, or paired computer), touches the
///   timer so the quiet count starts fresh once the work finishes.
/// - While a load is in progress (`Starting`), touches the timer and never interrupts it.
/// - Only when `Ready` and not busy, returns [`IdleTickAction::Unload`] once `timer.due(now)`
///   fires.
pub(crate) fn idle_tick_step(
    timer: &mut crate::idle::IdleTimer,
    status: &RuntimeStatusDto,
    is_busy: bool,
    now_ms: u64,
) -> IdleTickAction {
    if is_busy || status.state == RuntimeStateDto::Starting {
        timer.touch(now_ms);
        return IdleTickAction::Keep;
    }
    if status.state != RuntimeStateDto::Ready {
        return IdleTickAction::Keep;
    }
    match timer.due(now_ms) {
        Some(minutes) => IdleTickAction::Unload { minutes },
        None => IdleTickAction::Keep,
    }
}

/// [0.6.5 D3.2] Applies the stopped + idle-unload status fields after the server stops.
pub(crate) fn apply_idle_unload_status(s: &mut RuntimeStatusDto, path: String, minutes: u32) {
    *s = RuntimeStatusDto {
        state: RuntimeStateDto::Stopped,
        unloaded_path: Some(path),
        unload_reason: Some(crate::dto::UnloadReasonDto::Idle { minutes }),
        ..Default::default()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backend(kind: BackendKind) -> Backend {
        Backend {
            kind,
            dir: PathBuf::from("/b"),
            server: PathBuf::from("/b/llama-server"),
            fit_params: None,
            build: "b1".into(),
            source: runtime::BackendSource::Installed,
        }
    }

    fn device(name: &str, description: &str, total_mib: u64) -> Device {
        Device {
            name: name.into(),
            description: description.into(),
            total_mib,
            free_mib: total_mib,
        }
    }

    fn usable(kind: BackendKind, devices: Vec<Device>) -> (Backend, ProbeResult) {
        (
            backend(kind),
            ProbeResult {
                backend_kind: kind,
                devices,
                error: None,
                output: Vec::new(),
            },
        )
    }

    fn broken(kind: BackendKind) -> (Backend, ProbeResult) {
        (
            backend(kind),
            ProbeResult {
                backend_kind: kind,
                devices: Vec::new(),
                error: Some(runtime::ProbeError::NoMatchingDevice { backend: kind }),
                output: Vec::new(),
            },
        )
    }

    /// L15 review fix: Studio judges a local job against the graphics memory free with the
    /// chat model loaded now, not the one loaded (or not) when the backends were probed.
    #[test]
    fn studio_sees_the_free_memory_of_the_chat_model_loaded_now() {
        const GB: u64 = 1_000_000_000;
        let card = Some(8 * GB);
        // Probed at startup with nothing loaded; a 5 GB chat model loaded since.
        assert_eq!(free_now(8 * GB, card, None, Some(5 * GB)), 3 * GB);
        // Probed with that chat model loaded; unloaded since (by a Studio grant).
        assert_eq!(free_now(3 * GB, card, Some(5 * GB), None), 8 * GB);
        // The same chat model then and now: as probed.
        assert_eq!(free_now(3 * GB, card, Some(5 * GB), Some(5 * GB)), 3 * GB);
        // Replaced by a 2 GB one.
        assert_eq!(free_now(3 * GB, card, Some(5 * GB), Some(2 * GB)), 6 * GB);
        // Nothing loaded then or now.
        assert_eq!(free_now(8 * GB, card, None, None), 8 * GB);
        // A probe that never saw the model (Metal's own process) is not counted past the
        // device's total.
        assert_eq!(
            free_now(16 * GB, Some(16 * GB), Some(5 * GB), Some(5 * GB)),
            11 * GB
        );
        // Without the total, counted back in full.
        assert_eq!(free_now(3 * GB, None, Some(5 * GB), None), 8 * GB);
        // Never below nothing.
        assert_eq!(free_now(GB, card, None, Some(5 * GB)), 0);
    }

    /// Ruling L15-chat-device: on a computer with two cards, the chat model counts only on
    /// the card it is on. Card A (`Vulkan0`) is the one Studio judges; the chat model runs on
    /// card B (`Vulkan1`), so card A's free memory is as probed.
    #[test]
    fn studio_counts_the_chat_model_only_on_its_own_card() {
        const GB: u64 = 1_000_000_000;
        let card_a = |backend: &str, device: &str| backend == "vulkan" && device == "Vulkan0";
        let on = |device: &str| ("vulkan".to_owned(), device.to_owned(), 5 * GB);
        let (a, b) = (on("Vulkan0"), on("Vulkan1"));
        // On card B since the probe, or at the probe and not now: card A is as probed.
        assert_eq!(
            free_on_device(8 * GB, Some(8 * GB), None, Some(&b), &card_a),
            8 * GB
        );
        assert_eq!(
            free_on_device(8 * GB, Some(8 * GB), Some(&b), None, &card_a),
            8 * GB
        );
        assert_eq!(
            free_on_device(8 * GB, Some(8 * GB), Some(&b), Some(&b), &card_a),
            8 * GB
        );
        // On card A: counted as before.
        assert_eq!(
            free_on_device(8 * GB, Some(8 * GB), None, Some(&a), &card_a),
            3 * GB
        );
        assert_eq!(
            free_on_device(3 * GB, Some(8 * GB), Some(&a), None, &card_a),
            8 * GB
        );
        // Moved from card B at the probe to card A now: taken from A, never given back to it.
        assert_eq!(
            free_on_device(8 * GB, Some(8 * GB), Some(&b), Some(&a), &card_a),
            3 * GB
        );
    }

    /// 7.2: ROCm sees only the chosen card (HIP_VISIBLE_DEVICES), which is then ROCm0.
    #[test]
    fn rocm_is_masked_to_the_chosen_card() {
        let found = vec![usable(
            BackendKind::Rocm,
            vec![
                device("ROCm0", "AMD Radeon(TM) Graphics", 50246),
                device("ROCm1", "AMD Radeon RX 9070 XT", 16304),
            ],
        )];
        let rocm = RuntimeManager::candidates(&found, None);
        assert_eq!(rocm.len(), 1);
        assert_eq!(rocm[0].device.as_deref(), Some("ROCm0"));
        assert_eq!(rocm[0].hip_visible_devices.as_deref(), Some("1"));
        assert_eq!(
            shown_device(
                rocm[0].device.as_deref(),
                rocm[0].hip_visible_devices.as_deref()
            )
            .as_deref(),
            Some("ROCm1"),
            "the status names the card as the user picked it"
        );
        // A card the user picked in Settings is masked the same way.
        let picked = RuntimeManager::candidates(&found, Some("ROCm0"));
        assert_eq!(picked[0].device.as_deref(), Some("ROCm0"));
        assert_eq!(picked[0].hip_visible_devices.as_deref(), Some("0"));
    }

    #[test]
    fn other_backends_pass_the_device_unmasked() {
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![
                    device("Vulkan0", "AMD Radeon(TM) Graphics", 512),
                    device("Vulkan1", "AMD Radeon RX 9070 XT", 16304),
                ],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let c = RuntimeManager::candidates(&found, None);
        assert_eq!(c[0].device.as_deref(), Some("Vulkan1"));
        assert_eq!(c[0].hip_visible_devices, None);
        assert_eq!(
            (c[1].device.as_deref(), c[1].hip_visible_devices.as_deref()),
            (None, None)
        );
        assert_eq!(
            launch_device(BackendKind::Rocm, &device("ROCm+1", "x", 1)),
            ("ROCm+1".to_string(), None),
            "an unexpected name is passed as it is"
        );
    }

    /// A split with a paired computer is balanced from the free memory of the card the model
    /// is launched on: on ROCm the launch calls it `ROCm0`, the probe's name for the
    /// integrated GPU listed first.
    #[test]
    fn a_split_is_balanced_from_the_card_the_model_runs_on() {
        const MIB: u64 = 1024 * 1024;
        for (kind, names) in [
            (BackendKind::Rocm, ["ROCm0", "ROCm1"]),
            (BackendKind::Vulkan, ["Vulkan0", "Vulkan1"]),
        ] {
            // The integrated GPU reports more memory, shared with the processor.
            let found = vec![usable(
                kind,
                vec![
                    device(names[0], "AMD Radeon(TM) Graphics", 32_000),
                    device(names[1], "AMD Radeon RX 9070 XT", 16_304),
                ],
            )];
            let free = |c: &Candidate| local_free_bytes_for_candidate(&found, c);
            let mut card = RuntimeManager::candidates(&found, None).remove(0);
            assert_eq!(free(&card), Some(16_304 * MIB), "{kind}");
            let chosen = RuntimeManager::candidates(&found, Some(names[0])).remove(0);
            assert_eq!(free(&chosen), Some(32_000 * MIB), "{kind}");
            // Without a name, the card a load would take.
            card.device = None;
            card.hip_visible_devices = None;
            assert_eq!(free(&card), Some(16_304 * MIB), "{kind}");
        }
    }

    /// A device name stored in the settings (a per-model "Which graphics card", possibly
    /// hand-edited) reaches `--device` only when the probe reported a device of exactly that
    /// name; anything else, such as text that looks like other arguments, is replaced by the
    /// device the probe recommends, never passed on.
    #[test]
    fn a_device_name_the_probe_did_not_report_is_never_launched() {
        let vulkan = vec![
            usable(
                BackendKind::Vulkan,
                vec![
                    device("Vulkan0", "AMD Radeon(TM) Graphics", 512),
                    device("Vulkan1", "AMD Radeon RX 9070 XT", 16304),
                ],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let rocm = vec![usable(
            BackendKind::Rocm,
            vec![
                device("ROCm0", "AMD Radeon(TM) Graphics", 50246),
                device("ROCm1", "AMD Radeon RX 9070 XT", 16304),
            ],
        )];
        for wanted in [
            "--rpc 10.0.0.1:50052",
            "Vulkan1 --rpc 10.0.0.1:50052",
            "vulkan1",
            "ROCm1",
            "",
        ] {
            let c = RuntimeManager::candidates(&vulkan, Some(wanted));
            assert_eq!(c[0].device.as_deref(), Some("Vulkan1"), "{wanted:?}");
            assert_eq!(c[0].hip_visible_devices, None, "{wanted:?}");
            assert_eq!(c[1].device, None, "the processor takes no device");
            let settings = ResolvedLoad {
                device: Some(wanted.to_string()),
                ..resolved(GpuUse::All, false, false)
            };
            let (first, _) = first_candidate(&vulkan, &settings).unwrap();
            let launch = launch_config(&settings, &first, "/m.gguf".into(), None, 1, "k".into());
            assert_eq!(launch.device.as_deref(), Some("Vulkan1"), "{wanted:?}");
            assert_eq!(launch.hip_visible_devices, None, "{wanted:?}");
        }
        for wanted in ["--rpc 10.0.0.1:50052", "ROCm9", "Vulkan1"] {
            let c = RuntimeManager::candidates(&rocm, Some(wanted));
            assert_eq!(c[0].device.as_deref(), Some("ROCm0"), "{wanted:?}");
            assert_eq!(
                c[0].hip_visible_devices.as_deref(),
                Some("1"),
                "{wanted:?}: the recommended card, masked"
            );
        }
    }

    /// D3: Auto takes Metal, Vulkan or CPU; CUDA and ROCm only when the user picks them.
    #[test]
    fn auto_never_picks_cuda_or_rocm() {
        let gpu = || vec![device("D0", "NVIDIA GeForce RTX 4070", 12000)];
        // Vulkan has no driver, but CUDA and ROCm packs pass their probe.
        let found = vec![
            broken(BackendKind::Vulkan),
            usable(BackendKind::Cuda, gpu()),
            usable(
                BackendKind::Rocm,
                vec![device("ROCm0", "AMD Radeon RX 9070 XT", 16304)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let candidates = RuntimeManager::candidates(&found, None);
        let kinds: Vec<BackendKind> = candidates.iter().map(|c| c.backend.kind).collect();
        assert_eq!(
            kinds,
            vec![BackendKind::Cuda, BackendKind::Rocm, BackendKind::Cpu],
            "the explicit-choice and step-down order is unchanged"
        );
        assert_eq!(
            auto_choice(&candidates).map(|c| c.backend.kind),
            Some(BackendKind::Cpu)
        );
        // Vulkan, when it works, comes first.
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "NVIDIA GeForce RTX 4070", 12000)],
            ),
            usable(BackendKind::Cuda, gpu()),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let candidates = RuntimeManager::candidates(&found, None);
        assert_eq!(
            auto_choice(&candidates).map(|c| c.backend.kind),
            Some(BackendKind::Vulkan)
        );
        // Only CUDA works: Auto finds nothing (the user can still pick CUDA).
        let found = vec![usable(BackendKind::Cuda, gpu())];
        let candidates = RuntimeManager::candidates(&found, None);
        assert!(auto_choice(&candidates).is_none());
        assert_eq!(candidates.len(), 1);
    }

    /// 0.3.0 Voice: the voice engine's server starts on the graphics device Auto would pick
    /// for a chat model, or on the processor; CUDA and ROCm are never its card.
    #[test]
    fn the_voice_engine_starts_on_autos_card_or_on_the_processor() {
        let cpu = || usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]);
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "NVIDIA GeForce RTX 4070", 12000)],
            ),
            usable(
                BackendKind::Cuda,
                vec![device("D0", "NVIDIA GeForce RTX 4070", 12000)],
            ),
            cpu(),
        ];
        let (card, processor) = voice_candidates(&found);
        let card = card.expect("a card");
        assert_eq!(card.backend.kind, BackendKind::Vulkan);
        assert_eq!(card.device.as_deref(), Some("Vulkan0"));
        let processor = processor.expect("the processor");
        assert_eq!(processor.backend.kind, BackendKind::Cpu);
        assert_eq!(processor.device, None);

        // Only CUDA works beside the processor: no card for Voice.
        let found = vec![
            broken(BackendKind::Vulkan),
            usable(
                BackendKind::Cuda,
                vec![device("D0", "NVIDIA GeForce RTX 4070", 12000)],
            ),
            cpu(),
        ];
        let (card, processor) = voice_candidates(&found);
        assert_eq!(card, None);
        assert_eq!(processor.map(|c| c.backend.kind), Some(BackendKind::Cpu));
        assert_eq!(voice_candidates(&[]), (None, None));
    }

    /// A Mac with an Intel processor runs models on the CPU unless the user picks Metal:
    /// Metal is unreliable on Intel integrated graphics. Every other computer keeps D3's
    /// order.
    #[test]
    fn auto_prefers_the_cpu_over_metal_only_on_an_intel_mac() {
        let mac = vec![
            usable(
                BackendKind::Metal,
                vec![device("MTL0", "Intel(R) Iris(TM) Plus Graphics 655", 1536)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let candidates = RuntimeManager::candidates(&mac, None);
        let kinds: Vec<BackendKind> = candidates.iter().map(|c| c.backend.kind).collect();
        assert_eq!(
            kinds,
            vec![BackendKind::Metal, BackendKind::Cpu],
            "the explicit-choice and step-down list is the same on every Mac"
        );
        for (os, arch, want) in [
            ("macos", "x86_64", BackendKind::Cpu),
            ("macos", "aarch64", BackendKind::Metal),
            ("windows", "x86_64", BackendKind::Metal),
            ("windows", "aarch64", BackendKind::Metal),
        ] {
            assert_eq!(
                auto_choice_on(os, arch, &candidates).map(|c| c.backend.kind),
                Some(want),
                "{os} {arch}"
            );
            assert_eq!(
                auto_prefers_cpu_on(os, arch),
                want == BackendKind::Cpu,
                "{os} {arch}"
            );
        }

        // Metal stays an explicit choice on an Intel Mac (it helps one with a Radeon GPU),
        // and CPU stays one on Apple silicon.
        let metal = explicit_choice(&candidates, "metal").expect("metal can be picked");
        assert_eq!(metal.backend.kind, BackendKind::Metal);
        assert_eq!(metal.device.as_deref(), Some("MTL0"));
        assert_eq!(
            explicit_choice(&candidates, "cpu").map(|c| c.backend.kind),
            Some(BackendKind::Cpu)
        );
        assert!(explicit_choice(&candidates, "vulkan").is_none());

        // With no CPU candidate, Auto on an Intel Mac still takes Metal over nothing.
        let metal_only = RuntimeManager::candidates(&mac[..1], None);
        assert_eq!(
            auto_choice_on("macos", "x86_64", &metal_only).map(|c| c.backend.kind),
            Some(BackendKind::Metal)
        );
    }

    /// The bundled runtime serves Metal and CPU on Apple silicon Macs; Intel Macs were
    /// dropped in 0.6.0 (F7).
    #[test]
    fn the_lock_file_offers_metal_and_cpu_on_apple_silicon() {
        let installer = &runtime::llama::lock::embedded().installer;
        assert!(installer.get("macos-x86_64").is_none());
        let arm = installer.get("macos-aarch64").expect("Apple silicon entry");
        assert_eq!(arm.backends, vec![BackendKind::Metal, BackendKind::Cpu]);
    }

    /// The Intel Mac rule is about Metal only: a Windows PC with the same processor
    /// family keeps Vulkan first, and CUDA and ROCm stay manual everywhere.
    #[test]
    fn the_intel_mac_rule_does_not_change_other_backends() {
        let pc = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "AMD Radeon RX 9070 XT", 16304)],
            ),
            usable(
                BackendKind::Cuda,
                vec![device("CUDA0", "NVIDIA GeForce RTX 4070", 12000)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let candidates = RuntimeManager::candidates(&pc, None);
        for (os, arch) in [
            ("windows", "x86_64"),
            ("windows", "aarch64"),
            ("macos", "aarch64"),
            ("linux", "x86_64"),
        ] {
            assert_eq!(
                auto_choice_on(os, arch, &candidates).map(|c| c.backend.kind),
                Some(BackendKind::Vulkan),
                "{os} {arch}"
            );
        }
        // Only CUDA works: Auto finds nothing, on an Intel Mac as anywhere.
        let cuda_only = RuntimeManager::candidates(&pc[1..2], None);
        for (os, arch) in [("macos", "x86_64"), ("windows", "x86_64")] {
            assert!(
                auto_choice_on(os, arch, &cuda_only).is_none(),
                "{os} {arch}"
            );
        }
    }

    fn resolved(gpu: GpuUse, save_memory: bool, keep_in_memory: bool) -> ResolvedLoad {
        ResolvedLoad {
            ctx: 24_576,
            ctx_choice: crate::load_settings::ContextSize::Auto,
            ctx_source: crate::load_settings::ContextSource::Automatic,
            ctx_checkpoints: models::kv::MAX_CTX_CHECKPOINTS,
            gpu,
            save_memory,
            keep_in_memory,
            thinking_limit: crate::load_settings::ThinkingLimit::Short,
            backend: None,
            device: None,
            mmproj: None,
            fine: Default::default(),
            speculation: Default::default(),
            chat_template: None,
        }
    }

    /// The resolved settings reach the launch: the context Automatic produced, the GPU
    /// choice (always off on the processor), Save memory and Keep in memory.
    #[test]
    fn the_launch_carries_the_resolved_settings() {
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "AMD Radeon RX 9070 XT", 16304)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let candidates = RuntimeManager::candidates(&found, None);
        let (vulkan, cpu) = (&candidates[0], &candidates[1]);
        let model = PathBuf::from("/m/model.gguf");
        let launch = |r: &ResolvedLoad, c: &Candidate| {
            launch_config(r, c, model.clone(), None, 4242, "key".into())
        };
        for gpu in [GpuUse::All, GpuUse::Fit, GpuUse::Off] {
            let l = launch(&resolved(gpu, true, true), vulkan);
            assert_eq!(l.gpu, gpu);
            assert_eq!(l.ctx, 24_576);
            assert!(l.save_memory && l.keep_in_memory);
            assert_eq!(l.device.as_deref(), Some("Vulkan0"));
            assert_eq!(l.alias, runtime::MODEL_ALIAS);
            assert_eq!((l.port, l.api_key.as_str()), (4242, "key"));
        }
        // The processor: never the graphics card, whatever the choice.
        let l = launch(&resolved(GpuUse::All, false, false), cpu);
        assert_eq!(l.gpu, GpuUse::Off);
        assert_eq!(l.device, None);
        assert!(!l.save_memory && !l.keep_in_memory);
        // 0.0.7 review M2: the saved copies sized for this computer reach the command line.
        for (copies, word) in [(1, "1"), (5, "5"), (8, "8")] {
            let r = ResolvedLoad {
                ctx_checkpoints: copies,
                ..resolved(GpuUse::All, false, false)
            };
            for c in [vulkan, cpu] {
                let args = runtime::build_args(&launch(&r, c));
                assert!(
                    args.windows(2).any(|w| w == ["--ctx-checkpoints", word]),
                    "{args:?}"
                );
            }
        }
    }

    /// 0.5.0 D1, Faster replies: what the load resolved to reaches the command line as the
    /// last words (`--spec-type ngram-mod`), on a graphics card and on the processor alike,
    /// and a load that resolved to none adds nothing.
    #[test]
    fn the_launch_carries_faster_replies() {
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "AMD Radeon RX 9070 XT", 16304)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let candidates = RuntimeManager::candidates(&found, None);
        let model = PathBuf::from("/m/model.gguf");
        for candidate in &candidates {
            for speculation in [
                runtime::Speculation::None,
                runtime::Speculation::Ngram,
                runtime::Speculation::Mtp { file: None },
            ] {
                let r = ResolvedLoad {
                    speculation: speculation.clone(),
                    ..resolved(GpuUse::All, false, false)
                };
                let l = launch_config(&r, candidate, model.clone(), None, 4242, "key".into());
                assert_eq!(l.speculation, speculation);
                let args = runtime::build_args(&l);
                match speculation {
                    runtime::Speculation::None => {
                        assert!(!args.iter().any(|a| a.starts_with("--spec")), "{args:?}");
                    }
                    runtime::Speculation::Ngram => {
                        let end = args.len();
                        assert_eq!(args[end - 2..], ["--spec-type", "ngram-mod"]);
                        assert_eq!(args[end - 4], "--cache-ram", "{args:?}");
                    }
                    runtime::Speculation::Mtp { .. } => {
                        assert_eq!(args[args.len() - 2..], ["--spec-type", "draft-mtp"]);
                    }
                }
            }
        }
    }

    /// Reload after a step-down (D2c, D3): the load starts again on the backend the
    /// settings choose, with the graphics card choice they hold, and may step down through
    /// the rest of the list. Nothing of the last load's outcome (the processor it ended
    /// on) is an input: `first_candidate` reads only the probes and the settings.
    #[test]
    fn a_reload_starts_on_the_chosen_backend_again() {
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "AMD Radeon RX 9070 XT", 16304)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        let auto = resolved(GpuUse::All, true, false);
        let (first, all) = first_candidate(&found, &auto).expect("a candidate");
        assert_eq!(first.backend.kind, BackendKind::Vulkan, "Auto's pick");
        assert_eq!(first.device.as_deref(), Some("Vulkan0"));
        let kinds: Vec<BackendKind> = all.iter().map(|c| c.backend.kind).collect();
        assert_eq!(
            kinds,
            [BackendKind::Vulkan, BackendKind::Cpu],
            "the step-down list"
        );
        let launch = launch_config(&auto, &first, "/m.gguf".into(), None, 1, "k".into());
        assert_eq!(launch.gpu, GpuUse::All, "the whole graphics card again");
        assert!(
            launch.save_memory,
            "Save memory as saved, even if a load turned it off"
        );
        let chosen = ResolvedLoad {
            backend: Some("vulkan".into()),
            ..auto.clone()
        };
        assert_eq!(
            first_candidate(&found, &chosen).unwrap().0.backend.kind,
            BackendKind::Vulkan
        );
        // A backend that is not usable is an error, never a quiet switch.
        let gone = ResolvedLoad {
            backend: Some("cuda".into()),
            ..auto
        };
        let e = first_candidate(&found, &gone).unwrap_err();
        assert_eq!(e.code, "backend_unavailable");
    }

    /// Where Automatic sizes for: the user's backend, else Auto's pick.
    #[test]
    fn the_planned_backend_is_the_choice_or_autos_pick() {
        let found = vec![
            usable(
                BackendKind::Vulkan,
                vec![device("Vulkan0", "AMD Radeon RX 9070 XT", 16304)],
            ),
            usable(
                BackendKind::Cuda,
                vec![device("CUDA0", "NVIDIA GeForce RTX 4070", 12000)],
            ),
            usable(BackendKind::Cpu, vec![device("CPU", "CPU", 0)]),
        ];
        assert_eq!(
            planned_backend(&found, None, None),
            Some(BackendKind::Vulkan)
        );
        assert_eq!(
            planned_backend(&found, Some("cuda"), None),
            Some(BackendKind::Cuda)
        );
        assert_eq!(
            planned_backend(&found, Some("cpu"), None),
            Some(BackendKind::Cpu)
        );
        assert_eq!(planned_backend(&found, Some("rocm"), None), None);
        assert_eq!(planned_backend(&[], None, None), None);
    }

    /// 0.0.7: the advice of a failed load follows where it ended. An unknown failure on the
    /// processor (the supervisor already stepped down there) names no other backend; one
    /// that ended on a graphics backend (the processor was not reached) still suggests
    /// Processor only. An image file that could not be read never suggests another backend.
    #[test]
    fn a_failed_load_suggests_the_processor_only_when_it_was_not_reached() {
        let on_cpu = load_error(&LoadFailure::Unknown, "tail".into(), Some(BackendKind::Cpu));
        assert_eq!(on_cpu.code, "load_failed");
        assert_eq!(
            on_cpu.message,
            "The model runner stopped while loading the model."
        );
        assert!(
            !on_cpu.next_step.contains("Processor only"),
            "{}",
            on_cpu.next_step
        );
        assert!(!on_cpu.next_step.contains("CPU"), "{}", on_cpu.next_step);
        let on_card = load_error(
            &LoadFailure::Unknown,
            String::new(),
            Some(BackendKind::Vulkan),
        );
        assert!(
            on_card.next_step.contains("Processor only"),
            "{}",
            on_card.next_step
        );
        let unknown_place = load_error(&LoadFailure::Unknown, String::new(), None);
        assert_eq!(unknown_place.next_step, LoadFailure::Unknown.next_step());
        let image = load_error(
            &LoadFailure::ImageFileInvalid,
            String::new(),
            Some(BackendKind::Vulkan),
        );
        assert_eq!(
            image.message,
            "The image file next to this model couldn't be read."
        );
        assert!(
            image.next_step.contains("Models → Installed"),
            "{}",
            image.next_step
        );
        assert!(on_cpu.details.starts_with("Unknown\n\ntail"));
    }

    /// A failed load shows no stage any more (a stale "Reading the model" would look like a
    /// load in progress); the adjustments stay, since they explain the failure.
    #[test]
    fn a_failed_load_clears_its_stage_and_keeps_its_adjustments() {
        let step = LoadStage::SteppingDown {
            from: BackendKind::Vulkan,
            to: BackendKind::Cpu,
            reason: LoadFailure::OutOfMemory,
        };
        let mut s = RuntimeStatusDto {
            state: RuntimeStateDto::Starting,
            progress: Some(0.4),
            load_stage: Some(LoadStage::ReadingModel),
            adjustments: vec![step.clone()],
            ..Default::default()
        };
        mark_failed(&mut s, AppError::internal("sample"), None);
        assert_eq!(s.state, RuntimeStateDto::Failed);
        assert_eq!(s.progress, None);
        assert_eq!(s.load_stage, None);
        assert_eq!(s.adjustments, vec![step]);
        assert!(s.error.is_some());
    }

    /// D2: the chat header offered "Try again" after every failed load, because the status
    /// carried the failure's words and one code for all of them (`load_failed`). It now says
    /// why in a typed way too, so the header can tell a failure a second try cannot pass (a
    /// file the runner could not read, a kind it does not know) from one it may.
    #[test]
    fn a_failed_load_says_why_in_a_typed_way() {
        for (failure, code) in [
            (LoadFailure::ModelFileInvalid, "model_file_invalid"),
            (LoadFailure::UnknownArchitecture, "unknown_architecture"),
            (LoadFailure::OutOfMemory, "out_of_memory"),
            (LoadFailure::Unknown, "unknown"),
        ] {
            let mut s = RuntimeStatusDto {
                state: RuntimeStateDto::Starting,
                ..Default::default()
            };
            let err = load_error(&failure, "tail".into(), None);
            mark_failed(&mut s, err, Some(failure.clone()));
            assert_eq!(s.load_failure, Some(failure));
            // The wire, as the webview's `LoadFailure` reads it; the words stay in `error`.
            let wire = serde_json::to_value(&s).unwrap();
            assert_eq!(wire["loadFailure"], serde_json::json!({ "code": code }));
            assert_eq!(wire["error"]["code"], "load_failed");
        }
        // A loader that stopped by itself has no reason of this kind: nothing says a second
        // try cannot work.
        let mut s = RuntimeStatusDto::default();
        mark_failed(&mut s, AppError::internal("sample"), None);
        assert_eq!(s.load_failure, None);
        // Nothing failed: null on the wire, and a new load starts without the last one's.
        let wire = serde_json::to_value(RuntimeStatusDto::default()).unwrap();
        assert!(wire["loadFailure"].is_null());
    }

    /// Item 6: the memory report is explained by what the attempt running now launched
    /// with: the resolved choices; As much as fits without the custom placement after that
    /// retry; nothing on a graphics device after a step-down to the processor.
    #[test]
    fn a_memory_report_belongs_to_the_attempt_running_now() {
        let chosen = ResolvedLoad {
            fine: runtime::FineLaunch {
                gpu_layers: Some(30),
                experts_on_cpu: runtime::ExpertsOnCpu::FirstLayers(4),
                kv_in_computer_memory: true,
                threads: Some(4),
                ..runtime::FineLaunch::default()
            },
            ..resolved(GpuUse::All, false, false)
        };
        let on_card = RuntimeStatusDto {
            state: RuntimeStateDto::Ready,
            backend: Some("vulkan".into()),
            device: Some("Vulkan1".into()),
            ..Default::default()
        };
        let (kind, gpu, fine) = attempt_launch(&chosen, &on_card);
        assert_eq!((kind, gpu), (Some(BackendKind::Vulkan), GpuUse::All));
        assert_eq!(fine, chosen.fine);
        let retried = RuntimeStatusDto {
            adjustments: vec![LoadStage::RetryingWithLessGpu {
                backend: BackendKind::Vulkan,
                custom: true,
                chosen_layers: Some(30),
            }],
            ..on_card.clone()
        };
        let (_, gpu, fine) = attempt_launch(&chosen, &retried);
        assert_eq!(gpu, GpuUse::Fit);
        assert_eq!(fine.gpu_layers, None);
        assert_eq!(fine.experts_on_cpu, runtime::ExpertsOnCpu::None);
        assert!(
            fine.kv_in_computer_memory,
            "the conversation memory place is kept"
        );
        assert_eq!(fine.threads, Some(4));
        let stepped = RuntimeStatusDto {
            backend: Some("cpu".into()),
            device: None,
            ..on_card.clone()
        };
        assert_eq!(attempt_launch(&chosen, &stepped).1, GpuUse::Off);
        assert_eq!(backend_kind("rocm"), Some(BackendKind::Rocm));
        assert_eq!(backend_kind("other"), None);
        // Each load starts without a placement.
        assert_eq!(RuntimeStatusDto::default().placement, None);
    }

    /// 0.0.7 (P6): the bug: a load stopped the loaded model before it picked a backend, so a
    /// backend that cannot run here (`backend_unavailable`) left no model loaded and the
    /// status showed no error. Now `load` picks the backend before it takes over as the
    /// current load or stops anything, and a refused pick changes nothing.
    #[test]
    fn a_load_picks_its_backend_before_it_stops_the_loaded_model() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let start = source.find("    pub async fn load(\n").expect("load");
        let body = &source[start..];
        let body = &body[..body.find("\n    }\n").expect("the end of load")];
        let choose = body
            .find("self.choose(&settings).await?;")
            .expect("load picks a backend");
        let ticket = body
            .find("LoadTicket::begin(")
            .expect("load takes a ticket");
        let stop = body
            .find("self.stop_server().await;")
            .expect("load stops the old server");
        assert!(
            choose < ticket && choose < stop,
            "the backend is picked first"
        );

        // The pick that is refused: a backend chosen in Settings that cannot run here.
        let found = vec![
            usable(BackendKind::Cpu, Vec::new()),
            broken(BackendKind::Vulkan),
        ];
        let settings = ResolvedLoad {
            backend: Some("vulkan".into()),
            ..resolved(GpuUse::All, false, false)
        };
        let err = first_candidate(&found, &settings).unwrap_err();
        assert_eq!(err.code, "backend_unavailable");
    }

    /// "Stop and restart" during the engine test drops a load that is stopping the server before
    /// it: the next load's stop still waits for that server.
    #[tokio::test]
    async fn a_dropped_stop_leaves_the_wait_to_the_next_one() {
        use futures_util::FutureExt;

        let long = Duration::from_secs(60);
        let (end, ended) = tokio::sync::oneshot::channel::<()>();
        let mut ending = Some(tokio::spawn(async move {
            let _ = ended.await;
        }));
        for _ in 0..2 {
            let dropped = wait_for_end(&mut ending, long).now_or_never();
            assert!(dropped.is_none(), "dropped while it waited");
        }
        end.send(()).unwrap();
        assert!(wait_for_end(&mut ending, long).await);
        assert!(ending.is_none());
        assert!(!wait_for_end(&mut ending, long).await);

        // The session's task is kept before anything is waited for.
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let stop = source
            .split("    pub async fn stop_server(&self) -> u64 {\n")
            .nth(1)
            .and_then(|s| s.split("\n    }\n").next())
            .expect("stop_server");
        let kept = stop
            .split("if let Some(session) = taken {")
            .nth(1)
            .and_then(|s| s.split("*stopping = Some(session.task);").next())
            .expect("the task is kept");
        assert!(!kept.contains(".await"));
    }

    /// Memory borrowed from a paired computer goes back once no llama-server here uses it: the
    /// model was unloaded or gave up, or it runs on this computer alone.
    #[test]
    fn borrowed_memory_goes_back_when_nothing_here_uses_it() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let part = |start: &str, end: &str| {
            let from = source.find(start).expect(start);
            let len = source[from..].find(end).expect(end);
            &source[from..from + len]
        };
        let stop = part(
            "    pub async fn stop_server(&self) -> u64 {\n",
            "\n    }\n",
        );
        let ended = stop
            .find("wait_for_end(&mut stopping, ")
            .expect("waits for the end");
        let back = stop
            .find("self.give_back_borrowed_memory().await;")
            .expect("an unload gives it back");
        assert!(ended < back, "not while llama-server still uses it");

        let load = part("    pub async fn load(\n", "\n    }\n");
        let alone = load
            .find("if running.launch.rpc_split().is_none() {")
            .expect("load looks at what runs");
        let exit = load.find("            exit\n").expect("load sees its end");
        assert!(load[alone..].contains("me3.give_back_borrowed_memory().await;"));
        assert!(load[..exit].contains("me.give_back_borrowed_memory().await;"));
    }

    /// The shares are shown only when llama-server is told them: As much as fits works out the
    /// split itself, unless Fine control places the layers.
    #[test]
    fn a_split_the_engine_works_out_shows_no_shares() {
        let alloc = crate::connect::memory::compute_even_split(Some(24 << 30), Some(12 << 30));
        let mut launch = runtime::LaunchConfig {
            device: Some("Vulkan0".into()),
            rpc: Some(runtime::RpcSplit {
                port: 50052,
                weights: vec![alloc.local_weight, alloc.remote_weight],
            }),
            ..Default::default()
        };
        for (gpu, layers, told) in [
            (runtime::GpuUse::All, None, true),
            (runtime::GpuUse::Fit, None, false),
            (runtime::GpuUse::Fit, Some(20), true),
        ] {
            launch.gpu = gpu;
            launch.fine.gpu_layers = layers;
            let split = active_split(&launch, "MacBook", &alloc);
            assert_eq!(split.state, SplitStateDto::Active);
            assert_eq!(split.peer_name, "MacBook");
            assert_eq!(
                (split.local_percent, split.remote_percent),
                if told {
                    (Some(alloc.local_percent), Some(alloc.remote_percent))
                } else {
                    (None, None)
                }
            );
            let args = runtime::build_args(&launch);
            assert_eq!(args.iter().any(|a| a == "--tensor-split"), told, "{args:?}");
        }
    }

    /// A model split with a paired computer restarts, or starts, on this computer alone when
    /// the other one goes away: the status stops naming it as sharing the model.
    #[test]
    fn a_split_that_is_lost_is_not_shown_as_active() {
        let mut s = RuntimeStatusDto {
            state: RuntimeStateDto::Ready,
            split: Some(SplitStatusDto {
                state: SplitStateDto::Active,
                peer_name: "MacBook".into(),
                local_percent: Some(60),
                remote_percent: Some(40),
                local_free_bytes: Some(12),
                remote_free_bytes: Some(8),
                fallback_reason: None,
            }),
            ..Default::default()
        };
        split_lost(&mut s);
        let split = s.split.clone().unwrap();
        assert_eq!(split.state, SplitStateDto::Fallback);
        assert_eq!(split.fallback_reason, Some(SplitFallbackReasonDto::Failed));
        assert_eq!((split.local_percent, split.remote_percent), (None, None));
        // Why a split never started stays as it was, and a model that never had one has none.
        let mut never = s.clone();
        never.split.as_mut().unwrap().fallback_reason = Some(SplitFallbackReasonDto::Busy);
        let before = never.split.clone();
        split_lost(&mut never);
        assert_eq!(never.split, before);
        never.split = None;
        split_lost(&mut never);
        assert_eq!(never.split, None);

        // Both places where the server that runs has no split any more say so.
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let product = &source[..source.find("\n#[cfg(test)]\nmod tests").expect("tests")];
        let ready = product
            .find("if running.launch.rpc_split().is_none() {")
            .unwrap();
        assert!(product[ready..ready + 120].contains("me2.update(split_lost);"));
        let restart = product
            .find("ServerEvent::Restarting { attempt, max } =>")
            .unwrap();
        let next = product.find("ServerEvent::SteppedDown { from").unwrap();
        assert!(product[restart..next].contains("split_lost(s);"));
    }

    /// An unload that comes while a load waits for a paired computer finds no session to stop:
    /// the load ends itself instead of starting a server nobody asked for any more, under the
    /// lock an unload takes the session with.
    #[test]
    fn an_unload_before_the_server_starts_ends_the_load() {
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let start = source.find("    pub async fn load(\n").expect("load");
        let body = &source[start..];
        let body = &body[..body.find("\n    }\n").expect("the end of load")];
        let steps = [
            "let stops = self.stop_server().await;",
            "connect.borrow_memory().await",
            "let mut slot = self.session.lock().await;",
            "if self.stops.load(Ordering::Relaxed) != stops {",
            "return Err(cancelled_error());",
            "Supervisor::local(",
            "*slot = Some(Session",
            "drop(slot);",
        ];
        let mut from = 0;
        for step in steps {
            let found = body[from..]
                .find(step)
                .unwrap_or_else(|| panic!("load, in order: {step}"));
            from += found + step.len();
        }

        // What the load wrote after the unload goes; what the unload says stays.
        let split = Some(SplitStatusDto {
            state: SplitStateDto::Active,
            peer_name: "MacBook".into(),
            local_percent: Some(60),
            remote_percent: Some(40),
            local_free_bytes: None,
            remote_free_bytes: None,
            fallback_reason: None,
        });
        let mut s = RuntimeStatusDto {
            unloaded_path: Some("/m/a.gguf".into()),
            split: split.clone(),
            ..Default::default()
        };
        unloaded_before_it_started(&mut s);
        assert_eq!(s.split, None);
        assert_eq!(s.unloaded_path.as_deref(), Some("/m/a.gguf"));
        let mut s = RuntimeStatusDto {
            state: RuntimeStateDto::Starting,
            model_path: Some("/m/a.gguf".into()),
            split,
            ..Default::default()
        };
        unloaded_before_it_started(&mut s);
        assert_eq!(s.state, RuntimeStateDto::Stopped);
        assert_eq!((s.model_path, s.split), (None, None));
    }

    /// Once the status says Starting, a load that cannot open a port says that it failed: the
    /// header would show it starting for good, and picking the model again would do nothing.
    #[test]
    fn a_load_without_a_free_port_is_shown_as_failed() {
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let start = source.find("    pub async fn load(\n").expect("load");
        let body = &source[start..];
        let starting = body.find("state: RuntimeStateDto::Starting,").unwrap();
        let port = body.find("match runtime::free_loopback_port() {").unwrap();
        let spec = body.find("let mmproj = settings").unwrap();
        assert!(starting < port && port < spec);
        assert!(body[port..spec].contains("mark_failed(s, err.clone(), None)"));
        assert!(
            !body[starting..spec].contains("?;"),
            "no way out in between"
        );
    }

    /// Only a use of the model starts the idle-unload countdown again: the header's sharing
    /// status, asked for every few seconds, looks without touching it.
    #[test]
    fn a_look_at_the_loaded_model_does_not_keep_it_awake() {
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let part = |start: &str| {
            let body = &source[source.find(start).expect(start)..];
            &body[..body.find("\n    }\n").expect("its end")]
        };
        assert!(part("    pub async fn endpoint(&self)").contains("self.keep_awake();"));
        assert!(!part("    pub fn peek_endpoint(&self)").contains("keep_awake"));
        let share = include_str!("share/mod.rs").replace("\r\n", "\n");
        assert!(share.contains("self.0.peek_endpoint()"));
        assert_eq!(share.matches("env.model.current()").count(), 0);
        assert_eq!(share.matches("env.model.peek()").count(), 2);
    }

    /// An app update moves the CUDA and ROCm builds, and their folders carry the build: a
    /// person who picked one in Settings has the old folder and no new one. The load says that
    /// in plain words and names the download, and stays an error (never a quiet switch).
    #[test]
    fn a_backend_whose_download_is_from_an_older_build_says_so() {
        let lock = runtime::llama::lock::embedded();
        let platform = "windows-x86_64";
        let cuda = lock.packs.iter().find(|p| p.id == "cuda").unwrap();
        let found = vec![usable(BackendKind::Cpu, Vec::new())];
        let chosen = ResolvedLoad {
            backend: Some("cuda".into()),
            ..resolved(GpuUse::All, false, false)
        };
        let plain = first_candidate(&found, &chosen).unwrap_err();
        assert_eq!(plain.code, "backend_unavailable");
        let ask = |dir: &Path| older_build_error(plain.clone(), Some("cuda"), lock, platform, dir);

        // Nothing on disk: the error as it was.
        let scratch = |name: &str| {
            let dir = std::env::temp_dir().join(format!("{name}-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&dir).unwrap();
            dir
        };
        let empty = scratch("packs-empty");
        assert_eq!(ask(&empty).message, plain.message);

        // The older build is there, complete: the words say what happened and what to do.
        let old = scratch("packs-old");
        let folder = old.join("cuda-b12110");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(".complete"), b"{}").unwrap();
        let err = ask(&old);
        assert_eq!(err.code, "backend_unavailable");
        assert!(err.message.contains(&cuda.title), "{}", err.message);
        assert!(err.message.contains("older version"), "{}", err.message);
        assert!(!err.message.contains("computer is not"), "{}", err.message);
        assert!(
            err.next_step.contains("Backend downloads"),
            "{}",
            err.next_step
        );
        assert!(err.next_step.contains("661 MB"), "{}", err.next_step);
        assert!(err.next_step.contains("pick Auto"), "{}", err.next_step);

        // An install that never ended is not "the download from before".
        std::fs::remove_file(folder.join(".complete")).unwrap();
        assert_eq!(ask(&old).message, plain.message);

        // The current build is installed and still unusable: another cause, as it was.
        std::fs::write(folder.join(".complete"), b"{}").unwrap();
        let current = old.join(&cuda.dir);
        std::fs::create_dir_all(&current).unwrap();
        std::fs::write(current.join(".complete"), b"{}").unwrap();
        assert_eq!(ask(&old).message, plain.message);

        // Another error, or another backend's choice, passes through.
        let other = AppError::new("no_runtime", "m", "n", "d");
        assert_eq!(
            older_build_error(other, Some("cuda"), lock, platform, &old).code,
            "no_runtime"
        );
        assert_eq!(
            older_build_error(plain.clone(), Some("vulkan"), lock, platform, &old).message,
            plain.message
        );
        assert_eq!(
            older_build_error(plain.clone(), None, lock, platform, &old).message,
            plain.message
        );
        let _ = std::fs::remove_dir_all(&old);
        let _ = std::fs::remove_dir_all(&empty);
    }

    /// 0.1.0 Studio: a chat load waits while a local Studio job holds the graphics card, and
    /// after a job freed it the backends are probed again before one is picked (Vulkan
    /// drivers can free memory late), so both come before the backend is chosen and before
    /// the loaded server stops.
    #[test]
    fn the_load_path_asks_the_studio_gate_first() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let start = source.find("    pub async fn load(\n").expect("load");
        let body = &source[start..];
        let body = &body[..body.find("\n    }\n").expect("the end of load")];
        let gate = body
            .find("self.wait_for_studio(")
            .expect("load asks the Studio gate");
        let choose = body
            .find("self.choose(&settings)")
            .expect("load picks a backend");
        let stop = body
            .find("self.stop_server().await")
            .expect("load stops the old server");
        assert!(gate < choose, "the gate comes before the backend is picked");
        assert!(gate < stop, "the gate comes before the loaded server stops");

        // Review fix L12-1: the load counts as in flight from the gate until its server
        // runs (the session an unload stops), so a Studio grant never lands in between.
        let pass = body
            .find("let studio_pass = self.wait_for_studio().await;")
            .expect("load keeps the gate's pass");
        let session = body
            .find("*slot = Some(Session")
            .expect("load installs its session");
        let done = body.find("drop(studio_pass);").expect("load ends its pass");
        assert!(
            pass < session && session < done,
            "the pass lasts until the session is installed"
        );
    }

    /// Review fix L12-3: a load passes the Studio gate, and stays in flight for it, only
    /// while it holds the setup lock. A Studio job's unload takes that lock
    /// (`between_loads`), so it never stops the server in the middle of a load (resetting
    /// the status of a server that then starts unseen by the lease), and no load passes the
    /// gate while the unload decides and stops.
    #[test]
    fn a_load_is_in_flight_for_the_studio_gate_only_inside_its_setup() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let product = &source[..source.find("\n#[cfg(test)]\nmod tests").expect("tests")];
        assert_eq!(
            product.matches("self.wait_for_studio(").count(),
            1,
            "only load passes the gate"
        );
        let start = product.find("    pub async fn load(\n").expect("load");
        let body = &product[start..];
        let body = &body[..body.find("\n    }\n").expect("the end of load")];
        let steps = [
            "let setup = self.load_setup.lock().await;",
            "let studio_pass = self.wait_for_studio().await;",
            "drop(studio_pass);",
            "drop(setup);",
        ];
        // Each step after the one before (the same-model join drops the lock earlier).
        let mut at = Vec::new();
        let mut from = 0;
        for step in steps {
            let found = body[from..]
                .find(step)
                .unwrap_or_else(|| panic!("load, in order: {step}"));
            at.push(from + found);
            from += found + step.len();
        }
        assert!(
            !body[at[1]..at[2]].contains("drop(setup)"),
            "the pass lies inside the setup lock"
        );

        let start = product
            .find("    pub async fn between_loads(")
            .expect("the Studio unload's hold on the loads");
        let body = &product[start..];
        let body = &body[..body.find("\n    }\n").expect("the end of between_loads")];
        assert!(
            body.contains("Arc::clone(&self.load_setup).lock_owned().await"),
            "between_loads takes the setup lock"
        );
    }

    /// A Studio gate a test drives: a job holds the card until [`HeldGate::free`].
    struct HeldGate(tokio::sync::watch::Sender<bool>);

    impl HeldGate {
        fn new(held: bool) -> Arc<Self> {
            Arc::new(Self(tokio::sync::watch::Sender::new(held)))
        }

        fn free(&self) {
            self.0.send_replace(false);
        }
    }

    #[async_trait::async_trait]
    impl StudioGate for HeldGate {
        fn holds_card(&self) -> bool {
            *self.0.borrow()
        }

        async fn wait_until_free(&self) {
            let _ = self.0.subscribe().wait_for(|held| !held).await;
        }

        fn take_reprobe(&self) -> bool {
            false
        }

        fn begin_load(&self) -> bool {
            !*self.0.borrow()
        }

        fn end_load(&self) {}
    }

    /// Review fix L12-wait-guard: "Studio is using the graphics card" (`waiting_for_studio`)
    /// is said only while a load waits at the Studio gate. It is cleared when the load
    /// passes, and also when the load is dropped mid-wait: the backend check's restore load
    /// runs under a 10-minute timeout, and a local job can hold the card longer.
    #[tokio::test]
    async fn waiting_for_studio_is_cleared_however_the_wait_ends() {
        let bound = Duration::from_secs(10);
        type Said = Arc<StdMutex<Vec<bool>>>;
        let said = || -> Said { Arc::new(StdMutex::new(Vec::new())) };
        let record = |said: &Said| {
            let said = Arc::clone(said);
            move |waiting: bool| said.lock().unwrap().push(waiting)
        };
        let seen = |said: &Said| said.lock().unwrap().clone();

        // No job holds the card: the load passes at once, and nothing is said.
        let flags = said();
        let pass = pass_studio_gate(HeldGate::new(false), record(&flags)).await;
        assert!(pass.0.is_some(), "the load passed the gate");
        assert!(seen(&flags).is_empty());

        // A job holds the card: said while the load waits, cleared when the job frees it.
        let flags = said();
        let gate = HeldGate::new(true);
        let gate_dyn: Arc<dyn StudioGate> = gate.clone();
        let load = tokio::spawn(pass_studio_gate(gate_dyn, record(&flags)));
        tokio::time::timeout(bound, async {
            while seen(&flags).is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the load waits");
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            !load.is_finished(),
            "the load passed while a job held the card"
        );
        assert_eq!(seen(&flags), [true]);
        gate.free();
        let pass = tokio::time::timeout(bound, load)
            .await
            .expect("the load passed in time")
            .unwrap();
        assert!(pass.0.is_some(), "the load passed the gate");
        assert_eq!(seen(&flags), [true, false]);

        // The load is dropped mid-wait (its timeout ends it): cleared all the same.
        let flags = said();
        let timed_out = tokio::time::timeout(
            Duration::from_millis(50),
            pass_studio_gate(HeldGate::new(true), record(&flags)),
        )
        .await;
        assert!(
            timed_out.is_err(),
            "the load passed while a job held the card"
        );
        assert_eq!(
            seen(&flags),
            [true, false],
            "a dropped load left \"Studio is using the graphics card\" behind"
        );

        // The load path says it only through this wait.
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let product = &source[..source.find("\n#[cfg(test)]\nmod tests").expect("tests")];
        let start = product
            .find("    async fn wait_for_studio(")
            .expect("wait_for_studio");
        let body = &product[start..];
        let body = &body[..body.find("\n    }\n").expect("the end of wait_for_studio")];
        assert!(
            body.contains("pass_studio_gate("),
            "the load waits through the guard"
        );
        assert_eq!(
            product.matches("waiting_for_studio = true").count(),
            0,
            "the flag is set only through the guard"
        );
    }

    /// [0.6.0 D1.4c] When a speed-up file causes `SpeedUpFileInvalid`, the supervisor retries
    /// once with `Speculation::Ngram` emitting `RetryingWithoutSpeedUp`, and marking the file
    /// unreadable makes later loads resolve without the broken file.
    #[tokio::test]
    async fn a_bad_speedup_file_is_remembered_and_the_model_loads_without_it() {
        let dir = std::env::temp_dir().join(format!("speedup-rm-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let model_path = dir.join("Qwen3.6-35B-A3B-Q4_K_M.gguf");
        let speedup_path = dir.join("mtp-Qwen3.6-35B-A3B-Q4_0.gguf");
        std::fs::write(&model_path, b"model").unwrap();
        std::fs::write(&speedup_path, b"not-a-gguf").unwrap();

        let store = store::Store::open_in_memory().expect("store");
        let model_str = model_path.display().to_string();
        let speedup_str = speedup_path.display().to_string();
        store
            .upsert_model(store::ModelInput {
                path: model_str.clone(),
                repo: Some("ggml-org/Qwen3.6-35B-A3B-GGUF".into()),
                file_name: "Qwen3.6-35B-A3B-Q4_K_M.gguf".into(),
                size_bytes: 5,
                sha256: None,
                gguf_summary: serde_json::json!({
                    "speedup": [{ "path": "mtp-Qwen3.6-35B-A3B-Q4_0.gguf", "size": 10 }]
                }),
                source: store::ModelSource::Download,
            })
            .await
            .expect("seed model");

        let catalog = models::catalog::Catalog::bundled();
        let before = crate::hub::speedup_file::choice_for(&store, &catalog, &model_str).await;
        assert_eq!(before.path.as_deref(), Some(speedup_str.as_str()));

        // Verify RuntimeManager::load handles RetryingWithoutSpeedUp by stamping the file and
        // downgrading the loaded speculation to Ngram.
        let source = include_str!("runtime_manager.rs").replace("\r\n", "\n");
        let product = &source[..source.find("\n#[cfg(test)]\nmod tests").expect("tests")];
        assert!(product.contains("LoadStage::RetryingWithoutSpeedUp"));
        assert!(product.contains("remember_unreadable_speedup_file"));
        assert!(product.contains("loaded.resolved.speculation = runtime::Speculation::Ngram"));

        // Simulating what the event handler performs on RetryingWithoutSpeedUp:
        crate::hub::speedup_file::mark_unreadable(&store, &model_path, &speedup_path).await;
        let after = crate::hub::speedup_file::choice_for(&store, &catalog, &model_str).await;
        assert_eq!(after.path, None);
        assert!(after.unreadable);
        let overrides = crate::load_settings::ModelLoadSettings {
            faster_replies: crate::load_settings::Toggle::On,
            ..Default::default()
        };
        let resolved = crate::load_settings::resolve_with_speedup(
            &overrides,
            &crate::dto::LocalModelSettings::default(),
            None,
            after.path,
            None,
            &crate::load_settings::Machine::default(),
        );
        assert_eq!(resolved.speculation, runtime::Speculation::Ngram);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [0.6.0 D5.2a] `measure_reply_and_prompt_with` sends the short reply probe first and the
    /// ~1,000-token prompt probe (`max_tokens: 1`) second, returning both tokens/s figures.
    #[tokio::test]
    async fn the_speed_check_measures_reply_and_prompt_speed() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr = listener.local_addr().unwrap();
        let seen_bodies = Arc::new(StdMutex::new(Vec::<String>::new()));
        let seen_clone = Arc::clone(&seen_bodies);

        let server = tokio::spawn(async move {
            for idx in 0..2 {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let mut buf = vec![0u8; 65_536];
                let mut total = 0usize;
                let mut content_len = None;
                let mut header_end = None;
                loop {
                    let n = sock.read(&mut buf[total..]).await.expect("read");
                    if n == 0 {
                        break;
                    }
                    total += n;
                    if header_end.is_none()
                        && let Some(pos) = buf[..total].windows(4).position(|w| w == b"\r\n\r\n")
                    {
                        header_end = Some(pos + 4);
                        let headers = String::from_utf8_lossy(&buf[..pos]);
                        for line in headers.lines() {
                            if let Some((k, v)) = line.split_once(':')
                                && k.eq_ignore_ascii_case("content-length")
                            {
                                content_len = v.trim().parse::<usize>().ok();
                            }
                        }
                    }
                    if let (Some(he), Some(cl)) = (header_end, content_len)
                        && total >= he + cl
                    {
                        break;
                    }
                }
                let body = match header_end {
                    Some(he) => String::from_utf8_lossy(&buf[he..total]).into_owned(),
                    None => String::new(),
                };
                seen_clone.lock().unwrap().push(body);
                let sse = if idx == 0 {
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n\
                     data: {\"choices\":[],\"timings\":{\"predicted_per_second\":48.5,\"prompt_per_second\":120.0}}\n\n\
                     data: [DONE]\n\n"
                } else {
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Ok\"}}]}\n\n\
                     data: {\"choices\":[],\"timings\":{\"predicted_per_second\":40.0,\"prompt_per_second\":612.25}}\n\n\
                     data: [DONE]\n\n"
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    sse.len(),
                    sse
                );
                sock.write_all(resp.as_bytes()).await.expect("write");
                let _ = sock.shutdown().await;
            }
        });

        let client = local_client(format!("http://{addr}"), "test-key".into()).expect("client");
        let (reply_tps, prompt_tps) =
            RuntimeManager::measure_reply_and_prompt_with(&client, CancellationToken::new())
                .await
                .expect("both speeds");
        server.await.expect("server");

        assert!((reply_tps - 48.5).abs() < 1e-6);
        assert!((prompt_tps.expect("prompt tps") - 612.25).abs() < 1e-6);

        let bodies = seen_bodies.lock().unwrap();
        assert_eq!(bodies.len(), 2);
        let req1: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
        let req2: serde_json::Value = serde_json::from_str(&bodies[1]).unwrap();
        assert_eq!(req1["max_tokens"], SPEED_TEST_TOKENS);
        assert_eq!(req1["messages"][0]["content"], "Say hello.");
        assert_eq!(req2["max_tokens"], 1);
        assert_eq!(
            req2["messages"][0]["content"],
            crate::model_speed::SPEED_PROMPT
        );
    }

    #[test]
    fn idle_unload_sets_the_reason_and_the_path() {
        let mut status = RuntimeStatusDto {
            state: RuntimeStateDto::Ready,
            model_path: Some("/models/qwen3.gguf".into()),
            ..Default::default()
        };
        let mut timer = crate::idle::IdleTimer::new(15, 0);
        assert_eq!(
            idle_tick_step(&mut timer, &status, false, 14 * 60_000),
            IdleTickAction::Keep
        );
        assert_eq!(
            idle_tick_step(&mut timer, &status, false, 15 * 60_000),
            IdleTickAction::Unload { minutes: 15 }
        );
        let path = status.model_path.clone().unwrap();
        apply_idle_unload_status(&mut status, path, 15);
        assert_eq!(status.state, RuntimeStateDto::Stopped);
        assert_eq!(status.unloaded_path.as_deref(), Some("/models/qwen3.gguf"));
        assert_eq!(
            status.unload_reason,
            Some(crate::dto::UnloadReasonDto::Idle { minutes: 15 })
        );
    }

    #[test]
    fn idle_unload_waits_while_busy_and_counts_again_after() {
        let status = RuntimeStatusDto {
            state: RuntimeStateDto::Ready,
            model_path: Some("/models/qwen3.gguf".into()),
            ..Default::default()
        };
        let mut timer = crate::idle::IdleTimer::new(5, 0);
        // Busy past the 5-minute threshold: never unloads and touches the timer.
        assert_eq!(
            idle_tick_step(&mut timer, &status, true, 10 * 60_000),
            IdleTickAction::Keep
        );
        // Immediately after work ends (4 minutes later): still within the fresh 5-minute window.
        assert_eq!(
            idle_tick_step(&mut timer, &status, false, 14 * 60_000),
            IdleTickAction::Keep
        );
        // Full 5 quiet minutes after work ended: now due.
        assert_eq!(
            idle_tick_step(&mut timer, &status, false, 15 * 60_000),
            IdleTickAction::Unload { minutes: 5 }
        );
    }

    #[test]
    fn idle_unload_never_interrupts_a_load() {
        let loading = RuntimeStatusDto {
            state: RuntimeStateDto::Starting,
            model_path: Some("/models/big.gguf".into()),
            ..Default::default()
        };
        let mut timer = crate::idle::IdleTimer::new(5, 0);
        // Even if loading takes longer than the idle threshold, it is never interrupted
        // and the idle countdown starts fresh once loading finishes.
        assert_eq!(
            idle_tick_step(&mut timer, &loading, false, 8 * 60_000),
            IdleTickAction::Keep
        );
        let ready = RuntimeStatusDto {
            state: RuntimeStateDto::Ready,
            model_path: Some("/models/big.gguf".into()),
            ..Default::default()
        };
        assert_eq!(
            idle_tick_step(&mut timer, &ready, false, 12 * 60_000),
            IdleTickAction::Keep
        );
        assert_eq!(
            idle_tick_step(&mut timer, &ready, false, 13 * 60_000),
            IdleTickAction::Unload { minutes: 5 }
        );
    }
}
