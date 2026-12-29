//! The library engine (0.6.5 C1.4c, C1.10): one reusable managed `llama-server` wrapper
//! instantiated twice in [`LibraryEngines`] — once for embedding ([`LibraryRole::Embed`])
//! and once for optional reranking ([`LibraryRole::Rerank`]).
//!
//! Mirrors the dictation engine (`dictate/engine.rs`):
//! - Loopback (`127.0.0.1`), random free port, fresh per-launch API key.
//! - Placement via `voice::engine::place` (GPU only if 3× file + 512 MiB fits beside the
//!   chat model, else CPU with Voice's thread count; falls back to CPU once on GPU start failure).
//! - Gives way to chat loads and Studio jobs via [`LibraryEngines::stop_if_on_card`].
//! - Idle shutdown after 5 minutes unused; stops on quit and before updates.
//! - One request at a time; crash-registry slot per role (`children::track_library`).
//! - Privacy: never logs passages, queries, file paths, or the API key.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use async_trait::async_trait;
use runtime::llama::embed::{
    DEFAULT_TIMEOUT, EmbedError, embed as http_embed, rerank as http_rerank,
};
use runtime::{
    BackendKind, EmbedPooling, FineLaunch, GpuUse, LaunchConfig, RunningServer, ServerRole,
    StartSpec,
};
use tauri::{AppHandle, Manager};
use tokio::sync::{Mutex as AsyncMutex, watch};
use tokio_util::sync::CancellationToken;

use super::index::{EmbedCallError, EmbedModelInfo, Embedder, Reranker};
use super::models::{self, InstalledEmbedModel, InstalledRerankerModel};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::voice::engine::{
    AppCard, Card, Clock, Placement, Server, app_clock, last_lines, load_timeout, physical_cores,
    place, voice_candidate, voice_threads,
};
use crate::voice::prefs::RunOn;

/// How long a library server stays loaded after its last request.
pub const KEEP_LOADED: Duration = Duration::from_secs(5 * 60);
/// How often an idle server is checked.
pub const IDLE_CHECK_EVERY: Duration = Duration::from_secs(10);
/// Maximum context passed to an embedding or reranking server.
pub const MAX_LIBRARY_CTX: u32 = 8192;
const STOP_WAIT: Duration = Duration::from_secs(10);
/// How often one request may lose its place on the card before it runs on the processor.
const GIVE_WAY_RETRIES: u32 = 3;
const GAVE_WAY: &str = "the library engine gave way to the chat model";

/// Which role a [`LibraryEngine`] instance serves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LibraryRole {
    Embed,
    Rerank,
}

/// Parameters needed to launch one library server.
#[derive(Debug, Clone)]
pub struct LibraryLaunch {
    pub role: LibraryRole,
    pub key: String,
    pub file: PathBuf,
    pub bytes: u64,
    pub ctx: u32,
    pub pooling: Option<EmbedPooling>,
    pub on_card: bool,
}

/// Pure launch-config builder for a library model (no audio projector, no thinking budget,
/// role flags + batch sizes from [`ServerRole`]).
pub fn library_launch_config(
    candidate: &runtime::Candidate,
    launch: &LibraryLaunch,
    port: u16,
    api_key: String,
    threads: u16,
) -> LaunchConfig {
    let gpu = if candidate.backend.kind == BackendKind::Cpu {
        GpuUse::Off
    } else {
        GpuUse::All
    };
    let role = match launch.role {
        LibraryRole::Embed => ServerRole::Embed {
            pooling: launch.pooling,
        },
        LibraryRole::Rerank => ServerRole::Rerank,
    };
    LaunchConfig {
        mmproj: None,
        device: candidate.device.clone(),
        gpu,
        hip_visible_devices: candidate.hip_visible_devices.clone(),
        cache_ram_mib: 0,
        reasoning_budget: None,
        fine: FineLaunch {
            threads: Some(threads),
            ..FineLaunch::default()
        },
        role,
        ..LaunchConfig::new(
            launch.file.clone(),
            launch.ctx.clamp(64, MAX_LIBRARY_CTX),
            port,
            api_key,
        )
    }
}

/// Abstraction over starting and calling a library `llama-server` (for unit testing).
#[async_trait]
pub trait LibraryServers: Send + Sync {
    async fn start(&self, launch: &LibraryLaunch) -> AppResult<Box<dyn Server>>;
    async fn embed(
        &self,
        base_url: &str,
        api_key: &str,
        texts: &[String],
        timeout: Duration,
    ) -> Result<Vec<Vec<f32>>, EmbedError>;
    async fn rerank(
        &self,
        base_url: &str,
        api_key: &str,
        query: &str,
        docs: &[String],
        timeout: Duration,
    ) -> Result<Vec<(usize, f32)>, EmbedError>;
}

struct Slot {
    seq: u64,
    model_key: String,
    on_card: bool,
    stop: CancellationToken,
    ended: watch::Receiver<bool>,
    /// Its address and key, once it answers. A slot is taken before its server starts, so a
    /// stop finds one that is still starting.
    running: Option<(String, String)>,
}

#[derive(Default)]
struct State {
    seq: u64,
    busy: u32,
    last_use_ms: i64,
    slot: Option<Slot>,
    /// How many [`StartsHeld`] live: while any does, nothing new starts.
    starts_held: u32,
    /// How often the engine was stopped ([`LibraryEngine::stop`]): a request that came before
    /// a stop starts nothing after it.
    stops: u64,
    /// How often the engine was asked to leave the card, on it or not: a start that read the
    /// card before the last time reads it again.
    gave_way: u64,
}

impl State {
    /// Whether a request that came when `stops` was `stops_seen` may no longer start a server.
    fn refuses(&self, stops_seen: u64) -> bool {
        self.stops != stops_seen || self.starts_held > 0
    }
}

struct Shared {
    role: LibraryRole,
    state: StdMutex<State>,
    clock: Arc<dyn Clock>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stop_if_idle(&self, seq: u64) -> bool {
        let now = self.clock.now_ms();
        let st = self.state();
        let Some(slot) = st.slot.as_ref().filter(|s| s.seq == seq) else {
            return true;
        };
        let idle = now.saturating_sub(st.last_use_ms);
        if st.busy == 0 && idle >= KEEP_LOADED.as_millis() as i64 {
            slot.stop.cancel();
            tracing::info!(
                role = ?self.role,
                model = %slot.model_key,
                "library engine stopped after idle period"
            );
            return true;
        }
        false
    }

    fn ended(&self, seq: u64) {
        let mut st = self.state();
        if st.slot.as_ref().is_some_and(|s| s.seq == seq) {
            st.slot = None;
        }
    }
}

/// While it lives, the engine starts nothing new ([`LibraryEngine::hold_starts`]).
#[must_use = "new starts are refused only while this lives"]
pub struct StartsHeld(Arc<Shared>);

impl Drop for StartsHeld {
    fn drop(&mut self) {
        let mut st = self.0.state();
        st.starts_held = st.starts_held.saturating_sub(1);
    }
}

/// A running server as one request uses it.
struct Live {
    base_url: String,
    api_key: String,
    stop: CancellationToken,
}

/// Why a request got no server.
enum NoServer {
    /// The engine was stopped, or its starts are held.
    Stopped,
    /// It left the card for a chat model or a Studio job: placed afresh, it may start again.
    GaveWay,
    Failed(AppError),
}

/// One managed library engine (either embed or rerank).
pub struct LibraryEngine {
    role: LibraryRole,
    servers: Arc<dyn LibraryServers>,
    card: Arc<dyn Card>,
    shared: Arc<Shared>,
    /// Serializes requests one at a time in arrival order.
    gate: AsyncMutex<()>,
}

impl LibraryEngine {
    pub fn new(
        role: LibraryRole,
        servers: Arc<dyn LibraryServers>,
        card: Arc<dyn Card>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            role,
            servers,
            card,
            shared: Arc::new(Shared {
                role,
                state: StdMutex::new(State::default()),
                clock,
            }),
            gate: AsyncMutex::new(()),
        }
    }

    pub fn for_app(app: AppHandle, role: LibraryRole) -> Self {
        Self::new(
            role,
            Arc::new(AppLibraryServers(app.clone())),
            Arc::new(AppCard(app)),
            Arc::new(app_clock()),
        )
    }

    /// Stops the server if it is running, or starting, on the graphics card.
    pub async fn stop_if_on_card(&self) {
        let ended = {
            let mut st = self.shared.state();
            st.gave_way = st.gave_way.wrapping_add(1);
            st.slot.as_ref().filter(|s| s.on_card).map(|s| {
                s.stop.cancel();
                s.ended.clone()
            })
        };
        wait_ended(ended).await;
    }

    /// Stops the server unconditionally. A request on its way ends as stopped; the engine
    /// starts again at its next use.
    pub async fn stop(&self) {
        let ended = {
            let mut st = self.shared.state();
            st.stops = st.stops.wrapping_add(1);
            st.slot.as_ref().map(|s| {
                s.stop.cancel();
                s.ended.clone()
            })
        };
        wait_ended(ended).await;
    }

    /// Refuses new starts while the returned guard lives (an update, a restore, or a model
    /// being removed). It stops nothing itself.
    pub fn hold_starts(&self) -> StartsHeld {
        self.shared.state().starts_held += 1;
        StartsHeld(Arc::clone(&self.shared))
    }

    /// Refuses new starts from now on (the app quits).
    pub fn hold_starts_for_good(&self) {
        self.shared.state().starts_held += 1;
    }

    /// The server for `launch`: the one that runs, or a new one. One that gave way while it
    /// started is placed afresh, in the end on the processor (`give_ways` counts them).
    async fn ensure_running(
        &self,
        launch: &LibraryLaunch,
        stops_seen: u64,
        give_ways: &mut u32,
    ) -> Result<Live, NoServer> {
        loop {
            let may_use_card = *give_ways < GIVE_WAY_RETRIES;
            match self.find_or_start(launch, stops_seen, may_use_card).await {
                Err(NoServer::GaveWay) if may_use_card => *give_ways += 1,
                other => return other,
            }
        }
    }

    async fn find_or_start(
        &self,
        launch: &LibraryLaunch,
        stops_seen: u64,
        may_use_card: bool,
    ) -> Result<Live, NoServer> {
        let old_ended = {
            let mut st = self.shared.state();
            if st.refuses(stops_seen) {
                return Err(NoServer::Stopped);
            }
            // Reuse if already running with the same model key.
            let live = st
                .slot
                .as_ref()
                .filter(|slot| slot.model_key == launch.key && !slot.stop.is_cancelled())
                .and_then(|slot| {
                    let (base_url, api_key) = slot.running.clone()?;
                    Some(Live {
                        base_url,
                        api_key,
                        stop: slot.stop.clone(),
                    })
                });
            if let Some(live) = live {
                st.last_use_ms = self.shared.clock.now_ms();
                return Ok(live);
            }
            // Different model or dead slot: stop old server first.
            st.slot.as_ref().map(|slot| {
                slot.stop.cancel();
                slot.ended.clone()
            })
        };
        wait_ended(old_ended).await;

        let gave_way_seen = self.shared.state().gave_way;
        let on_card = may_use_card && {
            let card_info = self.card.now().await;
            matches!(
                place(&card_info, launch.bytes, RunOn::Auto),
                Placement::Card
            )
        };
        match self.start(launch, on_card, stops_seen, gave_way_seen).await {
            // Retry once on CPU if GPU launch failed.
            Err(NoServer::Failed(_)) if on_card => {
                self.start(launch, false, stops_seen, gave_way_seen).await
            }
            other => other,
        }
    }

    /// Starts `launch` in a new slot, with its watcher.
    async fn start(
        &self,
        launch: &LibraryLaunch,
        on_card: bool,
        stops_seen: u64,
        gave_way_seen: u64,
    ) -> Result<Live, NoServer> {
        let stop = CancellationToken::new();
        let (ended_tx, ended_rx) = watch::channel(false);
        let seq = {
            let mut st = self.shared.state();
            if st.refuses(stops_seen) {
                return Err(NoServer::Stopped);
            }
            if on_card && st.gave_way != gave_way_seen {
                return Err(NoServer::GaveWay);
            }
            st.seq += 1;
            st.slot = Some(Slot {
                seq: st.seq,
                model_key: launch.key.clone(),
                on_card,
                stop: stop.clone(),
                ended: ended_rx,
                running: None,
            });
            st.seq
        };

        let launch = LibraryLaunch {
            on_card,
            ..launch.clone()
        };
        let started = tokio::select! {
            biased;
            () = stop.cancelled() => None,
            started = self.servers.start(&launch) => Some(started),
        };
        let server = match started {
            Some(Ok(server)) => server,
            not_started => {
                self.shared.ended(seq);
                let _ = ended_tx.send(true);
                return Err(match not_started {
                    Some(Err(e)) => NoServer::Failed(e),
                    _ if self.shared.state().refuses(stops_seen) => NoServer::Stopped,
                    _ => NoServer::GaveWay,
                });
            }
        };

        let live = Live {
            base_url: server.base_url(),
            api_key: server.api_key(),
            stop: stop.clone(),
        };
        {
            let mut st = self.shared.state();
            st.last_use_ms = self.shared.clock.now_ms();
            if let Some(slot) = st.slot.as_mut().filter(|s| s.seq == seq) {
                slot.running = Some((live.base_url.clone(), live.api_key.clone()));
            }
        }
        // It stops the server at once if it was told to stop meanwhile.
        tokio::spawn(watch_server(
            Arc::downgrade(&self.shared),
            server,
            seq,
            stop,
            ended_tx,
        ));
        Ok(live)
    }

    /// Runs one embeddings batch against `model`. Retries once if the server crashed mid-call,
    /// and again when it gave way to a chat model or a Studio job, but not after a stop.
    pub async fn embed_batch(
        &self,
        model: &InstalledEmbedModel,
        texts: &[String],
    ) -> Result<Vec<Vec<f32>>, EmbedCallError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let stops_seen = self.shared.state().stops;
        let _guard = self.gate.lock().await;
        let launch = LibraryLaunch {
            role: self.role,
            key: model.catalog_id.clone(),
            file: PathBuf::from(&model.path),
            bytes: model.size,
            ctx: model.max_tokens.min(MAX_LIBRARY_CTX),
            pooling: model.pooling_enum(),
            on_card: false,
        };
        let _busy = BusyMark::enter(&self.shared);
        let mut give_ways = 0;
        let mut restarted = false;
        loop {
            let live = self
                .ensure_running(&launch, stops_seen, &mut give_ways)
                .await
                .map_err(|e| match e {
                    NoServer::Stopped => EmbedCallError::Stopped,
                    NoServer::GaveWay => EmbedCallError::CannotStart(GAVE_WAY.into()),
                    NoServer::Failed(e) => EmbedCallError::CannotStart(e.message),
                })?;
            let asked = tokio::select! {
                biased;
                () = live.stop.cancelled() => None,
                asked = self.servers.embed(
                    &live.base_url,
                    &live.api_key,
                    texts,
                    DEFAULT_TIMEOUT,
                ) => Some(asked),
            };
            match asked {
                Some(Ok(vecs)) => {
                    self.shared.state().last_use_ms = self.shared.clock.now_ms();
                    return Ok(vecs);
                }
                Some(Err(EmbedError::InputTooLong)) => return Err(EmbedCallError::InputTooLong),
                // Told to stop: `ensure_running` tells a stop from giving way.
                None => give_ways += 1,
                Some(Err(EmbedError::Transport(_))) if !restarted => {
                    // Server may have exited; restart once.
                    live.stop.cancel();
                    restarted = true;
                }
                Some(Err(e)) => return Err(EmbedCallError::Failed(e.to_string())),
            }
        }
    }

    /// Scores `docs` against `query` using `model`.
    pub async fn rerank_docs(
        &self,
        model: &InstalledRerankerModel,
        query: &str,
        docs: &[String],
    ) -> Result<Vec<(usize, f32)>, String> {
        if docs.is_empty() {
            return Ok(Vec::new());
        }
        let stops_seen = self.shared.state().stops;
        let _guard = self.gate.lock().await;
        let launch = LibraryLaunch {
            role: self.role,
            key: model.catalog_id.clone(),
            file: PathBuf::from(&model.path),
            bytes: model.size,
            ctx: model.max_tokens.min(MAX_LIBRARY_CTX),
            pooling: None,
            on_card: false,
        };
        let _busy = BusyMark::enter(&self.shared);
        let live = self
            .ensure_running(&launch, stops_seen, &mut 0)
            .await
            .map_err(|e| match e {
                NoServer::Stopped => "the library engine was stopped".to_owned(),
                NoServer::GaveWay => GAVE_WAY.to_owned(),
                NoServer::Failed(e) => e.message,
            })?;
        let res = self
            .servers
            .rerank(&live.base_url, &live.api_key, query, docs, DEFAULT_TIMEOUT)
            .await
            .map_err(|e| e.to_string())?;
        self.shared.state().last_use_ms = self.shared.clock.now_ms();
        Ok(res)
    }
}

struct BusyMark<'a>(&'a Shared);

impl<'a> BusyMark<'a> {
    fn enter(shared: &'a Shared) -> Self {
        let mut st = shared.state();
        st.busy += 1;
        st.last_use_ms = shared.clock.now_ms();
        Self(shared)
    }
}

impl Drop for BusyMark<'_> {
    fn drop(&mut self) {
        let mut st = self.0.state();
        st.busy = st.busy.saturating_sub(1);
        st.last_use_ms = self.0.clock.now_ms();
    }
}

/// Waits for a server's end, at most [`STOP_WAIT`]. An error is the sender gone: its process
/// is gone too.
async fn wait_ended(ended: Option<watch::Receiver<bool>>) {
    if let Some(mut ended) = ended {
        let _ = tokio::time::timeout(STOP_WAIT, ended.wait_for(|done| *done)).await;
    }
}

async fn watch_server(
    shared: Weak<Shared>,
    mut server: Box<dyn Server>,
    seq: u64,
    stop: CancellationToken,
    ended: watch::Sender<bool>,
) {
    let ended_by_itself = loop {
        tokio::select! {
            biased;
            () = stop.cancelled() => break false,
            () = server.wait_exit() => break true,
            () = tokio::time::sleep(IDLE_CHECK_EVERY) => {
                if shared.upgrade().is_none_or(|s| s.stop_if_idle(seq)) {
                    break false;
                }
            }
        }
    };
    if !ended_by_itself {
        server.stop().await;
    } else {
        drop(server);
    }
    if let Some(s) = shared.upgrade() {
        s.ended(seq);
    }
    let _ = ended.send(true);
}

/// Both library engines managed together as one Tauri state (embed + optional reranker).
pub struct LibraryEngines {
    pub embed: Arc<LibraryEngine>,
    pub rerank: Arc<LibraryEngine>,
}

impl LibraryEngines {
    pub fn for_app(app: AppHandle) -> Self {
        Self {
            embed: Arc::new(LibraryEngine::for_app(app.clone(), LibraryRole::Embed)),
            rerank: Arc::new(LibraryEngine::for_app(app, LibraryRole::Rerank)),
        }
    }

    pub async fn stop_if_on_card(&self) {
        self.embed.stop_if_on_card().await;
        self.rerank.stop_if_on_card().await;
    }

    pub fn hold_starts(&self) -> [StartsHeld; 2] {
        [self.embed.hold_starts(), self.rerank.hold_starts()]
    }

    pub fn hold_starts_for_good(&self) {
        self.embed.hold_starts_for_good();
        self.rerank.hold_starts_for_good();
    }

    pub async fn stop_all(&self) {
        self.embed.stop().await;
        self.rerank.stop().await;
    }
}

/// Bridges the app's `LibraryEngines` + `Store` into [`Embedder`] and [`Reranker`] for `queue`
/// and `search`.
pub struct AppEmbedder {
    app: AppHandle,
    store: store::Store,
    engines: Arc<LibraryEngines>,
}

impl AppEmbedder {
    pub fn new(app: AppHandle, store: store::Store, engines: Arc<LibraryEngines>) -> Self {
        Self {
            app,
            store,
            engines,
        }
    }
}

#[async_trait]
impl Embedder for AppEmbedder {
    async fn model_info(&self) -> Option<EmbedModelInfo> {
        let models_dir = crate::hub::models_dir(&self.app).await;
        let m = models::installed_embed(&self.store, &models_dir).await?;
        Some(EmbedModelInfo {
            id: m.catalog_id,
            dims: m.dims,
            query_prefix: m.query_prefix,
            passage_prefix: m.passage_prefix,
            max_tokens: m.max_tokens,
        })
    }

    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError> {
        let models_dir = crate::hub::models_dir(&self.app).await;
        let Some(model) = models::installed_embed(&self.store, &models_dir).await else {
            return Err(EmbedCallError::NoModel);
        };
        self.engines.embed.embed_batch(&model, texts).await
    }
}

#[async_trait]
impl Reranker for AppEmbedder {
    async fn is_available(&self) -> bool {
        let models_dir = crate::hub::models_dir(&self.app).await;
        models::installed_reranker(&self.store, &models_dir)
            .await
            .is_some()
    }

    async fn rerank(&self, query: &str, documents: &[String]) -> Result<Vec<(usize, f32)>, String> {
        let models_dir = crate::hub::models_dir(&self.app).await;
        let Some(model) = models::installed_reranker(&self.store, &models_dir).await else {
            return Err("no reranker installed".into());
        };
        self.engines
            .rerank
            .rerank_docs(&model, query, documents)
            .await
    }
}

// ---- Production llama-server bridge -----------------------------------------------------------

struct AppLibraryServers(AppHandle);

fn engine_err(details: impl Into<String>) -> AppError {
    AppError::new(
        "library_engine_failed",
        "The library model could not start.",
        "Check Settings → Local models if the graphics card is busy, or try again.",
        details.into(),
    )
}

#[async_trait]
impl LibraryServers for AppLibraryServers {
    async fn start(&self, launch: &LibraryLaunch) -> AppResult<Box<dyn Server>> {
        let Some(state) = self.0.try_state::<AppState>() else {
            return Err(engine_err("app is still starting"));
        };
        if !launch.file.is_file() {
            return Err(engine_err("library model file is missing"));
        }
        let candidate = voice_candidate(launch.on_card, |reprobe| {
            let runtime = state.runtime.clone();
            async move { runtime.backends(reprobe).await }
        })
        .await
        .map_err(|e| engine_err(e.details))?;
        let port =
            runtime::free_loopback_port().map_err(|e| engine_err(format!("no free port: {e}")))?;
        let threads = voice_threads(physical_cores(
            usage::logical_processors(),
            cfg!(target_arch = "x86_64"),
        ));
        let config =
            library_launch_config(&candidate, launch, port, runtime::random_api_key(), threads);
        let spec = StartSpec {
            backend: candidate.backend.clone(),
            launch: config,
            load_timeout: load_timeout(launch.bytes),
        };
        // Drain server events without logging to ensure no passage or prompt text ever hits logs.
        let (events, mut heard) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move { while heard.recv().await.is_some() {} });
        let server = runtime::start(spec, events).await.map_err(|error| {
            let pair = [launch.file.clone(), PathBuf::new()];
            let lines = last_lines(error.stderr_tail(), &pair);
            engine_err(format!("{:?}\n\n{lines}", error.failure()))
        })?;
        let pid = server.pid();
        if let Some(pid) = pid {
            crate::children::track_library(&self.0, launch.role, pid, &candidate.backend.server);
        }
        tracing::info!(
            role = ?launch.role,
            model = %launch.key,
            backend = %candidate.backend.kind,
            threads,
            "the library engine server started"
        );
        Ok(Box::new(AppLibraryServer {
            app: self.0.clone(),
            role: launch.role,
            server: Some(server),
            pid,
            file: launch.file.clone(),
        }))
    }

    async fn embed(
        &self,
        base_url: &str,
        api_key: &str,
        texts: &[String],
        timeout: Duration,
    ) -> Result<Vec<Vec<f32>>, EmbedError> {
        http_embed(base_url, api_key, texts, timeout).await
    }

    async fn rerank(
        &self,
        base_url: &str,
        api_key: &str,
        query: &str,
        docs: &[String],
        timeout: Duration,
    ) -> Result<Vec<(usize, f32)>, EmbedError> {
        http_rerank(base_url, api_key, query, docs, timeout).await
    }
}

struct AppLibraryServer {
    app: AppHandle,
    role: LibraryRole,
    server: Option<RunningServer>,
    pid: Option<u32>,
    file: PathBuf,
}

#[async_trait]
impl Server for AppLibraryServer {
    fn base_url(&self) -> String {
        self.server
            .as_ref()
            .map(RunningServer::base_url)
            .unwrap_or_default()
    }

    fn api_key(&self) -> String {
        self.server
            .as_ref()
            .map(|s| s.api_key().to_owned())
            .unwrap_or_default()
    }

    async fn wait_exit(&mut self) {
        if let Some(s) = self.server.as_mut() {
            s.wait_exit().await;
        }
    }

    fn last_lines(&self) -> String {
        let pair = [self.file.clone(), PathBuf::new()];
        self.server
            .as_ref()
            .map(|s| last_lines(&s.stderr_tail(), &pair))
            .unwrap_or_default()
    }

    async fn stop(mut self: Box<Self>) {
        if let Some(s) = self.server.take() {
            s.stop().await;
        }
        if let Some(pid) = self.pid.take() {
            crate::children::untrack_library(&self.app, self.role, pid);
        }
    }
}

impl Drop for AppLibraryServer {
    fn drop(&mut self) {
        if let Some(pid) = self.pid.take() {
            crate::children::untrack_library(&self.app, self.role, pid);
        }
    }
}

/// Keeps helper visible for unit checks: confirms `file` has a display name without leaking
/// parent directory paths.
#[allow(dead_code)]
pub(crate) fn safe_file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "model.gguf".into())
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
