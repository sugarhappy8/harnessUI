//! The dictation engine (0.4.0, speaking instead of typing): a third managed `llama-server`
//! beside the chat model's and Voice's, running the speech-to-text model. It is started
//! through `runtime::start` like the others, so the spawn helper, the loopback address
//! (`127.0.0.1`), the random port, the per-launch key, the health wait and the process group
//! or Job Object apply unchanged; its process has a slot of its own in the crash registry
//! (`children::track_dictate`).
//!
//! It is Voice's engine made small (`voice/engine.rs`), with the same rules:
//!
//! - **Where it runs.** On the graphics card only when three times its two files, plus
//!   512 MiB, fit beside the chat model (`voice::engine::place`, Automatic: dictation has no
//!   setting of its own); otherwise, and while Studio works, on the processor with Voice's
//!   thread count. A start on the card that fails is tried once more on the processor.
//! - **Giving way** ([`DictateEngine::stop_if_on_card`]): a chat model's load and a Studio job
//!   stop an engine on the card. A piece being heard is asked again of the engine started
//!   afresh.
//! - **One request at a time**, in the order they came.
//! - **Idle stop** after [`KEEP_LOADED`] unused, checked every [`IDLE_CHECK_EVERY`]; it stops
//!   on quit and before an update too.
//! - **A crash.** While idle, the next use starts it again. During a request it is started
//!   again once and the piece asked again; a second end fails the request with the engine's
//!   own last lines, the model's files named by file name only.
//! - **Privacy.** Nothing here logs or returns the audio or what was heard. Log lines name the
//!   model by its catalog id.

use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use runtime::llama::asr::AsrError;
use runtime::{RunningServer, StartSpec};
use tauri::{AppHandle, Manager};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use super::errors;
use super::transcribe::piece_timeout;
use crate::error::AppResult;
use crate::state::AppState;
use crate::voice::engine::{
    AppCard, Card, Clock, Placement, Server, app_clock, last_lines, launch_config, load_timeout,
    physical_cores, place, voice_candidate, voice_threads,
};
use crate::voice::prefs::RunOn;

/// How long the engine stays loaded after its last use.
pub const KEEP_LOADED: Duration = Duration::from_secs(5 * 60);

/// How often a running engine is checked against its last use.
pub const IDLE_CHECK_EVERY: Duration = Duration::from_secs(10);

/// The context the dictation server is asked for (`-c`). A 30-second piece is a few hundred
/// audio tokens with Qwen3-ASR, and its text fewer.
pub const DICTATE_CTX: u32 = 4096;

/// The most a stop is waited for. Past it the caller goes on.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// After an answer broke off: how long the engine's end is waited for before the failure
/// counts as the request's own.
const DEATH_WAIT: Duration = Duration::from_secs(5);

/// How many times one piece is asked again after the engine gave way to a chat model or Studio.
const GIVE_WAY_RETRIES: u32 = 3;

/// A speech-to-text model's two files on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelFiles {
    /// The model's catalog id, for log lines.
    pub key: String,
    pub backbone: PathBuf,
    pub mmproj: PathBuf,
    /// Both files' sizes added up.
    pub bytes: u64,
}

/// What to start: a model's files, and where.
#[derive(Debug, Clone)]
pub struct Launch {
    pub model: ModelFiles,
    /// On the graphics card (else on the processor).
    pub on_card: bool,
}

/// One piece of audio to hear: a WAV file and how long it is.
#[derive(Clone)]
pub struct Piece {
    pub wav: Vec<u8>,
    pub seconds: f64,
}

impl std::fmt::Debug for Piece {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Piece(<{} bytes>, {:.1} s)",
            self.wav.len(),
            self.seconds
        )
    }
}

/// Starting a server and talking to it (the app's: `llama-server` and `runtime::llama::asr`).
#[async_trait]
pub trait DictateServers: Send + Sync {
    /// Starts `launch` and waits until the server answers. Dropping the future ends the process.
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>>;
    /// What is said in `wav`, as the server gives it.
    async fn transcribe(
        &self,
        base_url: &str,
        api_key: &str,
        wav: &[u8],
        timeout: Duration,
    ) -> Result<String, AsrError>;
}

/// What the engine needs from the app, as traits so tests use fakes.
pub struct EngineDeps {
    pub servers: Arc<dyn DictateServers>,
    pub card: Arc<dyn Card>,
    pub clock: Arc<dyn Clock>,
}

/// Why a server was told to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    /// Stopped (quit, update, remove, idle): requests end as cancelled.
    Stop,
    /// Gave way to a chat model or Studio: the piece is asked again.
    GaveWay,
}

/// The server that starts or runs.
struct Slot {
    seq: u64,
    model_key: String,
    on_card: bool,
    stop: CancellationToken,
    why: Arc<StdMutex<Why>>,
    died: CancellationToken,
    last_words: Arc<StdMutex<String>>,
    ended: watch::Receiver<bool>,
    /// `None` while it starts.
    running: Option<(String, String)>,
}

impl Slot {
    fn fire(&self, why: Why) {
        if !self.stop.is_cancelled() {
            *self.why.lock().unwrap_or_else(PoisonError::into_inner) = why;
            self.stop.cancel();
        }
    }
}

#[derive(Default)]
struct State {
    seq: u64,
    /// How often the engine was stopped ([`DictateEngine::stop`]): a request that waited
    /// meanwhile ends as cancelled and starts nothing.
    stops: u64,
    starts_held: u32,
    busy: u32,
    last_use_ms: i64,
    slot: Option<Slot>,
}

/// What a watcher reads: the state and the clock.
struct Shared {
    state: StdMutex<State>,
    clock: Arc<dyn Clock>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops server `seq` when nothing used it for [`KEEP_LOADED`]; whether it did.
    fn stop_if_idle(&self, seq: u64) -> bool {
        let now = self.clock.now_ms();
        let state = self.state();
        let Some(slot) = state.slot.as_ref().filter(|s| s.seq == seq) else {
            return true;
        };
        let idle = now.saturating_sub(state.last_use_ms);
        if state.busy == 0 && idle >= KEEP_LOADED.as_millis() as i64 {
            slot.fire(Why::Stop);
            tracing::info!(model = %slot.model_key, "the dictation engine stopped after a while unused");
            return true;
        }
        false
    }

    /// Forgets server `seq` once its process is gone.
    fn ended(&self, seq: u64) {
        let mut state = self.state();
        if state.slot.as_ref().is_some_and(|s| s.seq == seq) {
            state.slot = None;
        }
    }
}

/// Forgets server `seq` when it is dropped with it: a server that starts has no watcher yet to do
/// that.
struct Unwatched<'a> {
    shared: &'a Shared,
    seq: Option<u64>,
}

impl Drop for Unwatched<'_> {
    fn drop(&mut self) {
        if let Some(seq) = self.seq {
            self.shared.ended(seq);
        }
    }
}

/// A running server as one request uses it.
struct Live {
    base_url: String,
    api_key: String,
    stop: CancellationToken,
    why: Arc<StdMutex<Why>>,
    died: CancellationToken,
    last_words: Arc<StdMutex<String>>,
}

/// While it lives, the engine starts nothing new ([`DictateEngine::hold_starts`]).
#[must_use = "new starts are refused only while this lives"]
pub struct StartsHeld(Arc<Shared>);

impl Drop for StartsHeld {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.starts_held = state.starts_held.saturating_sub(1);
    }
}

/// A request in flight: the idle stop waits, and its end counts as the last use.
struct Busy(Arc<Shared>);

impl Busy {
    fn new(shared: &Arc<Shared>) -> Self {
        shared.state().busy += 1;
        Self(Arc::clone(shared))
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        let now = self.0.clock.now_ms();
        let mut state = self.0.state();
        state.busy = state.busy.saturating_sub(1);
        state.last_use_ms = now;
    }
}

/// The dictation engine. Managed as `Arc<DictateEngine>`.
pub struct DictateEngine {
    servers: Arc<dyn DictateServers>,
    card: Arc<dyn Card>,
    shared: Arc<Shared>,
    /// One request at a time.
    turn: tokio::sync::Mutex<()>,
    /// One start at a time: a request, a live session and a warm-up that come while the engine
    /// loads all use what is loading, none starts it over.
    starting: tokio::sync::Mutex<()>,
}

/// How one ask of a piece ended.
enum Asked {
    Heard(String),
    Failed(AsrError),
    Died,
    GaveWay,
    Stopped,
}

/// Keeps the dictation engine awake while a live transcription WebSocket session is open.
pub struct LiveLease {
    pub base_url: String,
    pub api_key: String,
    _busy: Busy,
}

impl DictateEngine {
    pub fn new(deps: EngineDeps) -> Self {
        Self {
            servers: deps.servers,
            card: deps.card,
            shared: Arc::new(Shared {
                state: StdMutex::new(State::default()),
                clock: deps.clock,
            }),
            turn: tokio::sync::Mutex::new(()),
            starting: tokio::sync::Mutex::new(()),
        }
    }

    /// [0.6.0 D7.2] Ensures the speech engine is running for `model` and returns its loopback
    /// base URL and per-launch key while keeping the idle timer paused until the lease drops.
    pub async fn acquire_live(&self, model: &ModelFiles) -> AppResult<LiveLease> {
        let stops_seen = self.stops();
        let busy = Busy::new(&self.shared);
        let live = self.ensure(model, stops_seen).await?;
        Ok(LiveLease {
            base_url: live.base_url,
            api_key: live.api_key,
            _busy: busy,
        })
    }

    /// Warms and loads `model` into the managed dictation server so voice input starts instantly.
    pub async fn warm(&self, model: &ModelFiles) -> AppResult<()> {
        let stops_seen = self.stops();
        let _busy = Busy::new(&self.shared);
        let _ = self.ensure(model, stops_seen).await?;
        Ok(())
    }

    /// Whether a server runs (or starts), and on the card: for the tests and the log.
    #[cfg(test)]
    pub(crate) fn running_on_card(&self) -> Option<bool> {
        self.shared.state().slot.as_ref().map(|s| s.on_card)
    }

    /// Hears `pieces` with `model`, one after the other, and answers each one's text, unless
    /// `cancel` fires first (or the engine is stopped): then `dictate_cancelled`.
    pub async fn transcribe(
        &self,
        model: &ModelFiles,
        pieces: &[Piece],
        cancel: &CancellationToken,
    ) -> AppResult<Vec<String>> {
        let stops_seen = self.stops();
        let _turn = tokio::select! {
            turn = self.turn.lock() => turn,
            () = cancel.cancelled() => return Err(errors::cancelled()),
        };
        let _busy = Busy::new(&self.shared);
        let mut texts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let mut restarted = false;
            let mut gave_way = 0;
            loop {
                let live = tokio::select! {
                    live = self.ensure(model, stops_seen) => live,
                    () = cancel.cancelled() => return Err(errors::cancelled()),
                };
                let live = match live {
                    Ok(live) => live,
                    // It gave way while it started: started afresh, placed afresh.
                    Err(e) if e.code == "dictate_gave_way" && gave_way < GIVE_WAY_RETRIES => {
                        gave_way += 1;
                        continue;
                    }
                    Err(e) if e.code == "dictate_gave_way" => return Err(errors::cancelled()),
                    Err(e) => return Err(e),
                };
                match self.ask(&live, piece, cancel).await {
                    Asked::Heard(text) => {
                        texts.push(text);
                        break;
                    }
                    Asked::Stopped => return Err(errors::cancelled()),
                    Asked::GaveWay if gave_way < GIVE_WAY_RETRIES => gave_way += 1,
                    Asked::GaveWay => return Err(errors::cancelled()),
                    Asked::Died if !restarted => restarted = true,
                    Asked::Died => {
                        let words = live
                            .last_words
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .clone();
                        return Err(errors::engine_failed(format!(
                            "the engine ended twice while it listened\n\n{words}"
                        )));
                    }
                    Asked::Failed(e) => return Err(asr_error(e)),
                }
            }
        }
        Ok(texts)
    }

    /// Asks `live` for one piece.
    async fn ask(&self, live: &Live, piece: &Piece, cancel: &CancellationToken) -> Asked {
        let asked = tokio::select! {
            biased;
            () = cancel.cancelled() => return Asked::Stopped,
            () = live.stop.cancelled() => return stopped(live),
            () = live.died.cancelled() => return Asked::Died,
            asked = self.servers.transcribe(
                &live.base_url,
                &live.api_key,
                &piece.wav,
                piece_timeout(piece.seconds),
            ) => asked,
        };
        match asked {
            Ok(text) => Asked::Heard(text),
            Err(e @ (AsrError::Transport(_) | AsrError::Timeout | AsrError::Server { .. })) => {
                // An answer that broke off: the engine may be ending. Its end, when it comes,
                // is what happened.
                tokio::select! {
                    () = live.died.cancelled() => Asked::Died,
                    () = live.stop.cancelled() => stopped(live),
                    () = tokio::time::sleep(DEATH_WAIT) => Asked::Failed(e),
                }
            }
            Err(e) => Asked::Failed(e),
        }
    }

    /// True when the dictation server is currently running or starting.
    pub fn is_loaded(&self) -> bool {
        let state = self.shared.state();
        state
            .slot
            .as_ref()
            .is_some_and(|s| !s.stop.is_cancelled() && !s.died.is_cancelled())
    }

    /// The server for `model` when one runs.
    fn running(&self, model: &ModelFiles) -> Option<Live> {
        let state = self.shared.state();
        let slot = state.slot.as_ref().filter(|slot| {
            slot.model_key == model.key && !slot.stop.is_cancelled() && !slot.died.is_cancelled()
        })?;
        let (base_url, api_key) = slot.running.as_ref()?;
        Some(Live {
            base_url: base_url.clone(),
            api_key: api_key.clone(),
            stop: slot.stop.clone(),
            why: Arc::clone(&slot.why),
            died: slot.died.clone(),
            last_words: Arc::clone(&slot.last_words),
        })
    }

    /// How often the engine was stopped: a request reads it before it waits for anything.
    fn stops(&self) -> u64 {
        self.shared.state().stops
    }

    /// The server for `model`: the one that runs, or a new one. While one starts, it is waited
    /// for. Cancelled when the engine was stopped since `stops_seen` was read.
    async fn ensure(&self, model: &ModelFiles, stops_seen: u64) -> AppResult<Live> {
        if let Some(live) = self.running(model) {
            return Ok(live);
        }
        let _starting = self.starting.lock().await;
        if let Some(live) = self.running(model) {
            return Ok(live);
        }
        let old_ended = {
            let mut state = self.shared.state();
            if state.starts_held > 0 || state.stops != stops_seen {
                return Err(errors::cancelled());
            }
            // Another model, one that died or one told to stop: it goes first.
            state.slot.take().map(|slot| {
                slot.fire(Why::Stop);
                slot.ended
            })
        };
        if let Some(ended) = old_ended {
            wait_ended(ended).await;
        }
        let card = self.card.now().await;
        let on_card = matches!(place(&card, model.bytes, RunOn::Auto), Placement::Card);
        match self.start(model, on_card, stops_seen).await {
            Err(e) if on_card && e.code == "dictate_engine_failed" => {
                tracing::info!(model = %model.key, "the dictation engine did not start on the graphics card; trying the processor");
                self.start(model, false, stops_seen).await
            }
            other => other,
        }
    }

    /// Starts `model` (on the card or the processor) in a new slot, and its watcher.
    async fn start(&self, model: &ModelFiles, on_card: bool, stops_seen: u64) -> AppResult<Live> {
        let (ended_tx, ended_rx) = watch::channel(false);
        let (seq, stop, why, died, last_words) = {
            let mut state = self.shared.state();
            if state.starts_held > 0 || state.stops != stops_seen {
                return Err(errors::cancelled());
            }
            state.seq += 1;
            let slot = Slot {
                seq: state.seq,
                model_key: model.key.clone(),
                on_card,
                stop: CancellationToken::new(),
                why: Arc::new(StdMutex::new(Why::Stop)),
                died: CancellationToken::new(),
                last_words: Arc::new(StdMutex::new(String::new())),
                ended: ended_rx,
                running: None,
            };
            let parts = (
                slot.seq,
                slot.stop.clone(),
                Arc::clone(&slot.why),
                slot.died.clone(),
                Arc::clone(&slot.last_words),
            );
            state.slot = Some(slot);
            parts
        };
        // A start given up halfway (its request was cancelled) leaves no slot behind.
        let mut unwatched = Unwatched {
            shared: &self.shared,
            seq: Some(seq),
        };
        let launch = Launch {
            model: model.clone(),
            on_card,
        };
        let started = tokio::select! {
            started = self.servers.start(&launch) => started,
            () = stop.cancelled() => Err(stop_error(&why)),
        };
        let server = match started {
            Ok(server) if !stop.is_cancelled() => server,
            Ok(server) => {
                drop(server);
                self.shared.ended(seq);
                let _ = ended_tx.send(true);
                return Err(stop_error(&why));
            }
            Err(e) => {
                self.shared.ended(seq);
                let _ = ended_tx.send(true);
                return Err(e);
            }
        };
        let (base_url, api_key) = (server.base_url(), server.api_key());
        {
            let mut state = self.shared.state();
            if let Some(slot) = state.slot.as_mut().filter(|s| s.seq == seq) {
                slot.running = Some((base_url.clone(), api_key.clone()));
            }
        }
        tokio::spawn(watch_server(
            Arc::downgrade(&self.shared),
            server,
            seq,
            stop.clone(),
            died.clone(),
            Arc::clone(&last_words),
            ended_tx,
        ));
        unwatched.seq = None;
        tracing::info!(model = %model.key, on_card, "the dictation engine started");
        Ok(Live {
            base_url,
            api_key,
            stop,
            why,
            died,
            last_words,
        })
    }

    /// Stops the engine (quit, update, the model's removal). A request on its way ends as
    /// cancelled, one that waits for its turn or for a start too. It starts again at its next
    /// use.
    pub async fn stop(&self) {
        {
            let mut state = self.shared.state();
            state.stops = state.stops.wrapping_add(1);
        }
        self.stop_where(|_| true, Why::Stop).await;
    }

    /// Gives way to a chat model's load or a Studio job: an engine on the card is stopped (it
    /// starts again at its next use, placed afresh); one on the processor is left running.
    pub async fn stop_if_on_card(&self) {
        self.stop_where(|slot| slot.on_card, Why::GaveWay).await;
    }

    async fn stop_where(&self, which: impl Fn(&Slot) -> bool, why: Why) {
        let ended = {
            let state = self.shared.state();
            match state.slot.as_ref().filter(|s| which(s)) {
                Some(slot) => {
                    slot.fire(why);
                    Some(slot.ended.clone())
                }
                None => None,
            }
        };
        if let Some(ended) = ended {
            wait_ended(ended).await;
        }
    }

    /// Refuses new starts while the returned guard lives (an update being installed).
    pub fn hold_starts(&self) -> StartsHeld {
        self.shared.state().starts_held += 1;
        StartsHeld(Arc::clone(&self.shared))
    }

    /// Refuses new starts from now on (the app quits).
    pub fn hold_starts_for_good(&self) {
        self.shared.state().starts_held += 1;
    }
}

/// What a stop told a request.
fn stopped(live: &Live) -> Asked {
    match *live.why.lock().unwrap_or_else(PoisonError::into_inner) {
        Why::GaveWay => Asked::GaveWay,
        Why::Stop => Asked::Stopped,
    }
}

/// The error a start gets when it was told to stop.
fn stop_error(why: &StdMutex<Why>) -> crate::error::AppError {
    match *why.lock().unwrap_or_else(PoisonError::into_inner) {
        Why::GaveWay => crate::error::AppError::new(
            "dictate_gave_way",
            "The speech model gave way to the chat model.",
            String::new(),
            String::new(),
        ),
        Why::Stop => errors::cancelled(),
    }
}

/// The error for an engine's answer.
fn asr_error(e: AsrError) -> crate::error::AppError {
    match e {
        AsrError::NoAudioInput | AsrError::NotFound => errors::cant_hear(e.to_string()),
        AsrError::BadAudio => errors::bad_audio(),
        other => errors::failed(other.to_string()),
    }
}

/// Waits for a server's end, at most [`STOP_WAIT`].
async fn wait_ended(mut ended: watch::Receiver<bool>) {
    let _ = tokio::time::timeout(STOP_WAIT, ended.wait_for(|ended| *ended)).await;
}

/// Watches a running server until it is told to stop, is idle too long or ends by itself.
async fn watch_server(
    shared: Weak<Shared>,
    mut server: Box<dyn Server>,
    seq: u64,
    stop: CancellationToken,
    died: CancellationToken,
    last_words: Arc<StdMutex<String>>,
    ended: watch::Sender<bool>,
) {
    let ended_by_itself = loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => break false,
            () = server.wait_exit() => break true,
            () = tokio::time::sleep(IDLE_CHECK_EVERY) => {
                if shared.upgrade().is_none_or(|shared| shared.stop_if_idle(seq)) {
                    break false;
                }
            }
        }
    };
    if ended_by_itself {
        *last_words.lock().unwrap_or_else(PoisonError::into_inner) = server.last_lines();
        drop(server);
        died.cancel();
    } else {
        server.stop().await;
    }
    if let Some(shared) = shared.upgrade() {
        shared.ended(seq);
    }
    let _ = ended.send(true);
}

// ---- the app's own ----------------------------------------------------------------------------

/// The app's: `llama-server` through `runtime::start`, the card as a chat load reads it, and a
/// monotonic clock.
pub fn app_deps(app: AppHandle) -> EngineDeps {
    EngineDeps {
        servers: Arc::new(AppServers(app.clone())),
        card: Arc::new(AppCard(app)),
        clock: Arc::new(app_clock()),
    }
}

/// The app's servers: the pinned `llama-server`.
struct AppServers(AppHandle);

#[async_trait]
impl DictateServers for AppServers {
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>> {
        let Some(state) = self.0.try_state::<AppState>() else {
            return Err(errors::engine_failed("the app is still starting"));
        };
        let files = [launch.model.backbone.clone(), launch.model.mmproj.clone()];
        if !files.iter().all(|f| f.is_file()) {
            return Err(errors::no_model());
        }
        let candidate = voice_candidate(launch.on_card, |reprobe| {
            let runtime = state.runtime.clone();
            async move { runtime.backends(reprobe).await }
        })
        .await
        .map_err(|e| errors::engine_failed(e.details))?;
        let port = runtime::free_loopback_port()
            .map_err(|e| errors::engine_failed(format!("no free port: {e}")))?;
        let threads = voice_threads(physical_cores(
            usage::logical_processors(),
            cfg!(target_arch = "x86_64"),
        ));
        let mut config = launch_config(
            &candidate,
            files[0].clone(),
            files[1].clone(),
            port,
            runtime::random_api_key(),
            threads,
        );
        config.ctx = DICTATE_CTX;
        let spec = StartSpec {
            backend: candidate.backend.clone(),
            launch: config,
            load_timeout: load_timeout(launch.model.bytes),
        };
        let (events, mut heard) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move { while heard.recv().await.is_some() {} });
        let server = runtime::start(spec, events).await.map_err(|error| {
            let lines = last_lines(error.stderr_tail(), &files);
            errors::engine_failed(format!("{:?}\n\n{lines}", error.failure()))
        })?;
        let pid = server.pid();
        if let Some(pid) = pid {
            crate::children::track_dictate(&self.0, pid, &candidate.backend.server);
        }
        tracing::info!(
            model = %launch.model.key,
            backend = %candidate.backend.kind,
            threads,
            "the dictation engine's server started"
        );
        Ok(Box::new(AppServer {
            app: self.0.clone(),
            server: Some(server),
            pid,
            files,
        }))
    }

    async fn transcribe(
        &self,
        base_url: &str,
        api_key: &str,
        wav: &[u8],
        timeout: Duration,
    ) -> Result<String, AsrError> {
        runtime::llama::asr::transcribe(base_url, api_key, wav, timeout).await
    }
}

/// The dictation engine's `llama-server`. Dropping it ends the process and forgets it in the
/// crash registry.
struct AppServer {
    app: AppHandle,
    server: Option<RunningServer>,
    pid: Option<u32>,
    files: [PathBuf; 2],
}

#[async_trait]
impl Server for AppServer {
    fn base_url(&self) -> String {
        self.server
            .as_ref()
            .map(RunningServer::base_url)
            .unwrap_or_default()
    }

    fn api_key(&self) -> String {
        self.server
            .as_ref()
            .map(|server| server.api_key().to_owned())
            .unwrap_or_default()
    }

    async fn wait_exit(&mut self) {
        if let Some(server) = self.server.as_mut() {
            server.wait_exit().await;
        }
    }

    fn last_lines(&self) -> String {
        self.server
            .as_ref()
            .map(|server| last_lines(&server.stderr_tail(), &self.files))
            .unwrap_or_default()
    }

    async fn stop(mut self: Box<Self>) {
        if let Some(server) = self.server.take() {
            server.stop().await;
        }
    }
}

impl Drop for AppServer {
    fn drop(&mut self) {
        drop(self.server.take());
        if let Some(pid) = self.pid {
            crate::children::untrack_dictate(&self.app, pid);
        }
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
pub(crate) mod tests;
