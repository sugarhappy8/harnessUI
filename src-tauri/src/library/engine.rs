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
    base_url: String,
    api_key: String,
}

#[derive(Default)]
struct State {
    seq: u64,
    busy: u32,
    last_use_ms: i64,
    slot: Option<Slot>,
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

    /// Stops the server if it is currently running on the graphics card.
    pub async fn stop_if_on_card(&self) {
        let ended = {
            let st = self.shared.state();
            st.slot.as_ref().filter(|s| s.on_card).map(|s| {
                s.stop.cancel();
                s.ended.clone()
            })
        };
        if let Some(mut rx) = ended {
            let _ = tokio::time::timeout(STOP_WAIT, rx.wait_for(|done| *done)).await;
        }
    }

    /// Stops the server unconditionally.
    pub async fn stop(&self) {
        let ended = {
            let st = self.shared.state();
            st.slot.as_ref().map(|s| {
                s.stop.cancel();
                s.ended.clone()
            })
        };
        if let Some(mut rx) = ended {
            let _ = tokio::time::timeout(STOP_WAIT, rx.wait_for(|done| *done)).await;
        }
    }

    /// Ensures a server for `launch` is running and returns `(base_url, api_key)`.
    async fn ensure_running(&self, launch: &LibraryLaunch) -> AppResult<(String, String)> {
        // Reuse if already running with the same model key.
        {
            let mut st = self.shared.state();
            if let Some(res) = st
                .slot
                .as_ref()
                .filter(|slot| slot.model_key == launch.key && !slot.stop.is_cancelled())
                .map(|slot| (slot.base_url.clone(), slot.api_key.clone()))
            {
                st.last_use_ms = self.shared.clock.now_ms();
                return Ok(res);
            }
        }

        // Different model or dead slot: stop old server first.
        self.stop().await;

        let card_info = self.card.now().await;
        let on_card = matches!(
            place(&card_info, launch.bytes, RunOn::Auto),
            Placement::Card
        );

        let mut try_launch = launch.clone();
        try_launch.on_card = on_card;
        let server = match self.servers.start(&try_launch).await {
            Ok(s) => s,
            Err(_) if on_card => {
                // Retry once on CPU if GPU launch failed.
                try_launch.on_card = false;
                self.servers.start(&try_launch).await?
            }
            Err(e) => return Err(e),
        };

        let base_url = server.base_url();
        let api_key = server.api_key();
        let stop = CancellationToken::new();
        let (ended_tx, ended_rx) = watch::channel(false);
        let seq = {
            let mut st = self.shared.state();
            st.seq += 1;
            let seq = st.seq;
            st.last_use_ms = self.shared.clock.now_ms();
            st.slot = Some(Slot {
                seq,
                model_key: launch.key.clone(),
                on_card: try_launch.on_card,
                stop: stop.clone(),
                ended: ended_rx,
                base_url: base_url.clone(),
                api_key: api_key.clone(),
            });
            seq
        };

        tokio::spawn(watch_server(
            Arc::downgrade(&self.shared),
            server,
            seq,
            stop,
            ended_tx,
        ));
        Ok((base_url, api_key))
    }

    /// Runs one embeddings batch against `model`. Retries once if the server crashed mid-call.
    pub async fn embed_batch(
        &self,
        model: &InstalledEmbedModel,
        texts: &[String],
    ) -> Result<Vec<Vec<f32>>, EmbedCallError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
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
        for attempt in 0..2 {
            let (base_url, api_key) = self
                .ensure_running(&launch)
                .await
                .map_err(|e| EmbedCallError::Failed(e.message))?;
            match self
                .servers
                .embed(&base_url, &api_key, texts, DEFAULT_TIMEOUT)
                .await
            {
                Ok(vecs) => {
                    self.shared.state().last_use_ms = self.shared.clock.now_ms();
                    return Ok(vecs);
                }
                Err(EmbedError::InputTooLong) => return Err(EmbedCallError::InputTooLong),
                Err(EmbedError::Transport(_)) if attempt == 0 => {
                    // Server may have exited or given way; restart once.
                    self.stop().await;
                    continue;
                }
                Err(e) => return Err(EmbedCallError::Failed(e.to_string())),
            }
        }
        Err(EmbedCallError::Failed(
            "the library engine could not finish the request".into(),
        ))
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
        let (base_url, api_key) = self.ensure_running(&launch).await.map_err(|e| e.message)?;
        let res = self
            .servers
            .rerank(&base_url, &api_key, query, docs, DEFAULT_TIMEOUT)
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
