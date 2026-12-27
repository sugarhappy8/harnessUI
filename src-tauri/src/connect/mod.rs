//! Connect Part 1 (`src-tauri/src/connect/`): LAN pairing and encrypted model sharing between
//! the user's own computers (0.6.0, OD-11a).
//!
//! Startup & lifecycle rules (connect-p1.md 3.10):
//! - `ConnectState` is always managed in Tauri state next to `share::Sharing`.
//! - On startup: runs crash recovery & provider repair (`provider::repair_on_startup`), starts
//!   loopback-only tunnels for devices with `i_use_theirs = true`, and starts the QUIC endpoint
//!   ONLY if saved `sharing == true`. With sharing off and nothing in use, nothing listens on the
//!   network and the device key is never read from the keychain.
//! - On quit (`RunEvent::Exit`): says `Bye`, withdraws announcements, stops tunnels and closes the
//!   QUIC node within 2 seconds before runtime shutdown.

pub mod audit;
pub mod awake;
pub mod bridge;
pub mod commands;
pub mod dto;
pub mod media_host;
pub mod memory;
pub mod platform;
pub mod provider;
pub mod scan;
pub mod settings;
pub mod tunnel;
pub mod words;

#[cfg(test)]
mod contract_tests;
#[cfg(test)]
mod secrets_tests;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use connect::ConnectNode;
use connect::code::PairCode;
use connect::discovery::{Announcer, MdnsAnnouncer, browse_pairing_windows};
use connect::endpoint::BindMode;
use connect::identity::{
    DeviceId, PairKey, StoredConnectSettings, StoredDevice, sanitize_user_name,
};
use connect::limits::{LINK_IDLE_CLOSE_SECS, LinkTimes, MAX_PAIRED_DEVICES, PairLimits};
use connect::link::{BoxFuture, LinkError, LinkSnapshot, LinkStateKind, PeerSession};
use connect::pairing::{
    HostPairDecider, HostPairPrompt, PairOutcome, PairRefusal, validate_qr_before_dial,
};
use connect::relay::{
    RelayChoice, RelayFailure, RelayRuntimeState, RelayStateSnapshot, relay_urls_match,
    validate_advertised_relay_url,
};
use tauri::{Emitter, Manager};
use tokio::sync::{Mutex, oneshot};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

use self::awake::AwakeController;
use self::bridge::{HostBridge, HostRuntimeSnapshot, LocalChatModelCandidate, RemoteModelLoader};
use self::dto::{
    ConnectLinkStateDto, ConnectOptionsPatch, ConnectPairReasonDto, ConnectRelayDto,
    ConnectStatusDto, DeviceDto, DeviceLinkDto, EVENT_PAIR_REQUEST, EVENT_PAIR_RESULT,
    EVENT_STATUS, LoadOnResultDto, NearbyPairComputerDto, PairRequestEventDto, PairResultDto,
    PairWindowDto, QrMatrixDto,
};
use self::platform::{PlatformHealth, local_lan_addrs};
use self::provider::{
    PairRole, computer_model_ref, ensure_guest_provider, remove_device_safely, repair_on_startup,
    save_pairing_safely,
};
use self::scan::ScanGate;
use self::settings::{
    first_notice_seen, load_devices, load_or_create_device_key, load_pair_key, load_settings,
    mark_first_notice_seen, mark_relay_notice_seen, pick_port, relay_notice_seen, save_devices,
    save_settings,
};
use self::tunnel::{CutOffCause, DeviceTunnel, TunnelDialer, request_remote_load};
use crate::dto::{ChatComputerMarkDto, ModelOptionDto};
use crate::error::{AppError, AppResult};
use crate::model_options::ModelOptionEntry;
use crate::share::proxy::PeerShared;
use crate::state::BusyCounter;

/// How Connect binds its QUIC UDP socket: real LAN interfaces in the app, loopback-only in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindPolicy {
    /// Production app: `0.0.0.0:<port>` + `[::]:<port>`.
    AllInterfaces,
    /// Unit & integration tests: `127.0.0.1:<port>` only (never triggers macOS Local Network prompt).
    LoopbackOnly,
}

/// Sink for UI events, notices, and host runtime snapshots (swappable in tests).
pub trait ConnectSink: Send + Sync + std::fmt::Debug + 'static {
    fn emit_status(&self, status: ConnectStatusDto);
    fn emit_pair_request(&self, req: PairRequestEventDto);
    fn emit_pair_result(&self, res: PairResultDto);
    fn notify_user(&self, message: String);
    fn local_free_memory_bytes(&self) -> Option<u64> {
        None
    }
    fn host_runtime_snapshot(&self, addrs: Vec<String>) -> BoxFuture<'_, HostRuntimeSnapshot>;
}

/// No-op sink used by unit tests that inspect state directly.
#[cfg(test)]
#[derive(Debug, Default)]
pub struct NoopSink {
    pub notices: StdMutex<Vec<String>>,
    pub pair_requests: StdMutex<Vec<PairRequestEventDto>>,
    pub pair_results: StdMutex<Vec<PairResultDto>>,
}

#[cfg(test)]
impl ConnectSink for NoopSink {
    fn emit_status(&self, _status: ConnectStatusDto) {}
    fn emit_pair_request(&self, req: PairRequestEventDto) {
        self.pair_requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(req);
    }
    fn emit_pair_result(&self, res: PairResultDto) {
        self.pair_results
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(res);
    }
    fn notify_user(&self, message: String) {
        self.notices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(message);
    }
    fn host_runtime_snapshot(&self, addrs: Vec<String>) -> BoxFuture<'_, HostRuntimeSnapshot> {
        Box::pin(async move {
            HostRuntimeSnapshot {
                advertisable_addrs: addrs,
                ..Default::default()
            }
        })
    }
}

/// Real Tauri app sink forwarding events to the main window and reading `AppState`.
#[derive(Debug)]
pub struct AppConnectSink {
    app: tauri::AppHandle,
}

impl AppConnectSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl ConnectSink for AppConnectSink {
    fn emit_status(&self, status: ConnectStatusDto) {
        let _ = self.app.emit_to(crate::MAIN_WINDOW, EVENT_STATUS, &status);
    }

    fn emit_pair_request(&self, req: PairRequestEventDto) {
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, EVENT_PAIR_REQUEST, &req);
    }

    fn emit_pair_result(&self, res: PairResultDto) {
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, EVENT_PAIR_RESULT, &res);
    }

    fn notify_user(&self, message: String) {
        tracing::info!(target: "connect", "{message}");
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, "connect:notice", &message);
    }

    fn local_free_memory_bytes(&self) -> Option<u64> {
        let probed = self
            .app
            .try_state::<crate::state::AppState>()
            .and_then(|s| s.runtime.probed_backends());
        memory::estimate_local_free_bytes_from_probes(probed.as_deref())
    }

    fn host_runtime_snapshot(&self, addrs: Vec<String>) -> BoxFuture<'_, HostRuntimeSnapshot> {
        let app = self.app.clone();
        Box::pin(async move {
            let Some(state) = app.try_state::<crate::state::AppState>() else {
                return HostRuntimeSnapshot {
                    advertisable_addrs: addrs,
                    ..Default::default()
                };
            };
            let rt = state.runtime.status();
            let loading = matches!(rt.state, crate::dto::RuntimeStateDto::Starting);
            let loaded_ctx = rt.n_ctx.unwrap_or(0);
            let rows = state.store.list_models().await.unwrap_or_default();
            let catalog = crate::hub::current_catalog(&app).await;

            let loaded_name = if matches!(rt.state, crate::dto::RuntimeStateDto::Ready) {
                rt.model_path.as_deref().map(|path| {
                    rows.iter()
                        .find(|r| r.path == path)
                        .and_then(|r| {
                            let inst = crate::hub::Installed::from_record(r);
                            crate::hub::catalog_name_of(&catalog, &inst).map(str::to_owned)
                        })
                        .unwrap_or_else(|| {
                            std::path::Path::new(path)
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "Model".to_owned())
                        })
                })
            } else {
                None
            };

            // Build installed chat model candidates (display name only, never leak paths on wire).
            let mut loadable_models = Vec::new();
            for row in &rows {
                let lower = row.file_name.to_ascii_lowercase();
                if !lower.ends_with(".gguf")
                    || lower.starts_with("mmproj")
                    || lower.starts_with("mtp")
                {
                    continue;
                }
                if row
                    .gguf_summary
                    .get("cant_open")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
                {
                    continue;
                }
                let path = std::path::Path::new(&row.path);
                if !path.is_file() {
                    continue;
                }
                let inst = crate::hub::Installed::from_record(row);
                let display_name = crate::hub::catalog_name_of(&catalog, &inst)
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        path.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| row.file_name.clone())
                    });
                let size_bytes = std::fs::metadata(path)
                    .map(|m| m.len())
                    .unwrap_or(row.size_bytes);
                loadable_models.push(LocalChatModelCandidate {
                    path: row.path.clone(),
                    display_name,
                    size_bytes,
                });
            }

            let free_memory_bytes = memory::estimate_local_free_bytes_from_probes(
                state.runtime.probed_backends().as_deref(),
            );

            HostRuntimeSnapshot {
                loaded_name,
                loaded_ctx,
                loading,
                advertisable_addrs: addrs,
                relay: None,
                free_memory_bytes,
                loadable_models,
            }
        })
    }
}

/// Real remote model loader calling `models_cmd::load_local_model_from_connect` (`when_idle = true`).
#[derive(Debug)]
struct AppRemoteLoader {
    app: tauri::AppHandle,
}

impl RemoteModelLoader for AppRemoteLoader {
    fn load_model(&self, path: String) -> BoxFuture<'_, Result<(), String>> {
        let app = self.app.clone();
        Box::pin(async move {
            crate::models_cmd::load_local_model_for_connect(&app, path)
                .await
                .map_err(|e| e.message)
        })
    }
}

/// Host pair decider forwarding incoming pairing prompts to `ConnectState`'s pending prompt slot
/// and emitting `connect:pair-request` to the main window.
struct StatePairDecider {
    pending: Arc<StdMutex<Option<oneshot::Sender<bool>>>>,
    sink: Arc<dyn ConnectSink>,
}

impl HostPairDecider for StatePairDecider {
    fn ask(&self, prompt: HostPairPrompt) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        {
            let mut slot = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            *slot = Some(tx);
        }
        self.sink.emit_pair_request(PairRequestEventDto {
            name: prompt.guest_name,
            check: prompt.check_code.formatted(),
        });
        rx
    }
}

/// Managed Connect state (shared by Tauri commands, model picker, chat header marks, turns.rs,
/// and permission handler).
pub struct ConnectState {
    store: store::Store,
    secrets: Arc<dyn store::SecretStore>,
    app_version: String,
    bind_policy: BindPolicy,
    announcer_override: Option<Arc<dyn Announcer>>,
    pair_limits: PairLimits,
    link_times: LinkTimes,
    sink: Arc<dyn ConnectSink>,
    bridge: Arc<HostBridge>,
    awake: Arc<AwakeController>,
    platform: Arc<PlatformHealth>,
    scan: Arc<ScanGate>,
    pending_prompt: Arc<StdMutex<Option<oneshot::Sender<bool>>>>,
    inner: Arc<Mutex<ConnectInner>>,
    /// Weak-free self-reference channel for background hooks (peer activity / host pair outcomes).
    last_peer_activity: Arc<StdMutex<Instant>>,
    last_node_activity: Arc<StdMutex<Instant>>,
    snapshots_fast: Arc<StdMutex<HashMap<DeviceId, LinkSnapshot>>>,
    devices_fast: Arc<StdMutex<Vec<StoredDevice>>>,
    bg_cancel: CancellationToken,
    /// CN4 lending and borrowing, and the door hosts handed to each node (CN3, CN4).
    memory: memory::MemoryState,
}

struct ConnectInner {
    settings: StoredConnectSettings,
    devices: Vec<StoredDevice>,
    first_notice_seen: bool,
    relay_notice_seen: bool,
    device_id: Option<DeviceId>,
    node: Option<Arc<ConnectNode>>,
    relay_watch_cancel: Option<CancellationToken>,
    relay_last_error: Option<RelayFailure>,
    mdns_announcer: Option<Arc<MdnsAnnouncer>>,
    tunnels: HashMap<DeviceId, DeviceTunnel>,
    sessions: HashMap<DeviceId, Arc<PeerSession>>,
    active_window: Option<PairWindowDto>,
    nearby_cache: HashMap<DeviceId, Vec<SocketAddr>>,
    mdns_browse_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
}

/// Outside-contact note seam for Connect relay starts (CN2.12).
/// Separated so unit tests can record calls without starting an iroh endpoint.
pub(crate) fn note_relay_contact_with(choice: &RelayChoice, mut note: impl FnMut(&str)) {
    if let Some(url) = choice.canonical_url() {
        note(&url);
    }
}

fn note_relay_contact(choice: &RelayChoice) {
    note_relay_contact_with(choice, |raw| {
        if let Ok(url) = url::Url::parse(raw) {
            net::note_outside(net::Reason::MyComputersRelay, &url);
        }
    });
}

impl std::fmt::Debug for ConnectState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectState")
            .field("bind_policy", &self.bind_policy)
            .finish_non_exhaustive()
    }
}

/// Dialer adapter handed to each `DeviceTunnel` so tunnels lazily dial or reuse the `PeerSession`
/// managed by `ConnectState`.
#[derive(Debug)]
struct StateTunnelDialer {
    state: std::sync::Weak<ConnectState>,
}

impl TunnelDialer for StateTunnelDialer {
    fn dial_or_get(&self, peer: DeviceId) -> BoxFuture<'_, Result<Arc<PeerSession>, LinkError>> {
        let state = self.state.upgrade();
        Box::pin(async move {
            let Some(state) = state else {
                return Err(LinkError::Unreachable);
            };
            state.dial_or_get_session(peer).await
        })
    }

    fn cached_snapshot(&self, peer: DeviceId) -> LinkSnapshot {
        self.state
            .upgrade()
            .and_then(|s| {
                s.snapshots_fast
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&peer)
                    .cloned()
            })
            .unwrap_or_default()
    }

    fn record_link_error(&self, peer: DeviceId, err: &LinkError) {
        if let Some(s) = self.state.upgrade() {
            s.record_guest_link_error(peer, err);
        }
    }
}

impl ConnectState {
    /// Builds `ConnectState` for the real Tauri app.
    pub fn for_app(
        app: tauri::AppHandle,
        store: store::Store,
        secrets: Arc<dyn store::SecretStore>,
        peer_shared: PeerShared,
        busy: Arc<BusyCounter>,
    ) -> Arc<Self> {
        let app_version = app.package_info().version.to_string();
        let sink: Arc<dyn ConnectSink> = Arc::new(AppConnectSink::new(app.clone()));
        let state = Self::new_with(
            store,
            secrets,
            peer_shared,
            busy,
            app_version,
            BindPolicy::AllInterfaces,
            None,
            PairLimits::default(),
            LinkTimes::default(),
            sink,
            AwakeController::system(),
        );
        state
            .bridge
            .set_loader(Arc::new(AppRemoteLoader { app: app.clone() }));
        *state.memory.hosts.lock().unwrap_or_else(|e| e.into_inner()) = memory::DoorHosts {
            rpc: Some(Arc::new(memory::AppRpcHost::new(
                app.clone(),
                Arc::downgrade(&state),
            ))),
            media: Some(Arc::new(media_host::AppMediaHost::new(
                app,
                Arc::downgrade(&state),
            ))),
        };
        state
    }

    /// General constructor used by both `for_app` and unit tests (with fake announcer, loopback
    /// bind policy, and fake keep-awake controller).
    #[allow(clippy::too_many_arguments)]
    pub fn new_with(
        store: store::Store,
        secrets: Arc<dyn store::SecretStore>,
        peer_shared: PeerShared,
        busy: Arc<BusyCounter>,
        app_version: String,
        bind_policy: BindPolicy,
        announcer_override: Option<Arc<dyn Announcer>>,
        pair_limits: PairLimits,
        link_times: LinkTimes,
        sink: Arc<dyn ConnectSink>,
        awake: AwakeController,
    ) -> Arc<Self> {
        let default_settings = StoredConnectSettings::from_json_clamped(
            None,
            &settings::default_host_name(),
            pick_port(),
        );
        let bridge = Arc::new(HostBridge::new(
            default_settings.name.clone(),
            peer_shared,
            store.clone(),
            Arc::clone(&busy),
        ));
        let awake = Arc::new(awake);
        let platform = Arc::new(PlatformHealth::new());
        let scan = Arc::new(ScanGate::new());
        let now = Instant::now();

        let state = Arc::new(Self {
            store,
            secrets,
            app_version,
            bind_policy,
            announcer_override,
            pair_limits,
            link_times,
            sink,
            bridge,
            awake,
            platform,
            scan,
            pending_prompt: Arc::new(StdMutex::new(None)),
            inner: Arc::new(Mutex::new(ConnectInner {
                settings: default_settings,
                devices: Vec::new(),
                first_notice_seen: false,
                relay_notice_seen: false,
                device_id: None,
                node: None,
                relay_watch_cancel: None,
                relay_last_error: None,
                mdns_announcer: None,
                tunnels: HashMap::new(),
                sessions: HashMap::new(),
                active_window: None,
                nearby_cache: HashMap::new(),
                mdns_browse_stop: None,
            })),
            last_peer_activity: Arc::new(StdMutex::new(now)),
            last_node_activity: Arc::new(StdMutex::new(now)),
            snapshots_fast: Arc::new(StdMutex::new(HashMap::new())),
            devices_fast: Arc::new(StdMutex::new(Vec::new())),
            bg_cancel: CancellationToken::new(),
            memory: memory::MemoryState::default(),
        });

        // Wire host bridge callbacks back into ConnectState.
        let weak_act = Arc::downgrade(&state);
        let weak_reach = Arc::downgrade(&state);
        let sink_notice = Arc::clone(&state.sink);
        let weak_using = Arc::downgrade(&state);
        state.bridge.set_hooks(
            Arc::new(move || {
                if let Some(s) = weak_act.upgrade() {
                    let now = Instant::now();
                    *s.last_peer_activity
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = now;
                    *s.last_node_activity
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = now;
                    s.awake.set_active_requests(s.bridge.active_stream_count());
                }
            }),
            Arc::new(move || {
                if let Some(s) = weak_reach.upgrade() {
                    s.platform.record_peer_reached();
                }
            }),
            Arc::new(move |msg| sink_notice.notify_user(msg)),
            Arc::new(move || {
                if let Some(s) = weak_using.upgrade() {
                    s.awake.set_active_requests(s.bridge.active_stream_count());
                    tokio::spawn(async move {
                        let st = s.status_dto().await;
                        s.sink.emit_status(st);
                    });
                }
            }),
        );

        state
    }

    /// Access to the camera scan gate (wired into `mic_permission::answer`).
    pub fn scan_gate(&self) -> &Arc<ScanGate> {
        &self.scan
    }

    /// True if the QUIC endpoint is currently bound and listening.
    #[cfg(test)]
    pub async fn has_running_node(&self) -> bool {
        self.inner.lock().await.node.is_some()
    }

    /// Startup hook called once next to `share::start_saved`:
    /// repairs crashed pairings/removals and missing/edited computer rows, starts loopback
    /// tunnels for `i_use_theirs` devices, and starts the QUIC node ONLY when saved `sharing` is on.
    pub async fn start_saved(self: &Arc<Self>) {
        let repaired = repair_on_startup(&self.store, Arc::clone(&self.secrets)).await;
        let saved_settings = load_settings(&self.store).await;
        let seen = first_notice_seen(&self.store).await;
        let relay_seen = relay_notice_seen(&self.store).await;

        {
            let mut inner = self.inner.lock().await;
            inner.settings = saved_settings.clone();
            inner.devices = repaired.clone();
            inner.first_notice_seen = seen;
            inner.relay_notice_seen = relay_seen;
        }
        *self.devices_fast.lock().unwrap_or_else(|e| e.into_inner()) = repaired.clone();
        self.bridge.set_host_name(saved_settings.name.clone());
        self.bridge
            .set_allow_remote_load(saved_settings.allow_remote_load);
        self.bridge.sync_devices(&repaired);
        self.bridge.set_sharing(saved_settings.sharing);
        self.platform
            .on_sharing_changed(saved_settings.sharing, Instant::now());
        self.awake
            .set_sharing(saved_settings.sharing, saved_settings.keep_awake);

        // Start loopback-only tunnels for paired devices with i_use_theirs = true.
        for dev in &repaired {
            if dev.i_use_theirs {
                let _ = self.ensure_tunnel_for(dev).await;
            }
        }

        // Only open the QUIC network endpoint if sharing was explicitly left on.
        if saved_settings.sharing {
            let _ = self.ensure_node().await;
            self.sync_node_state().await;
        }

        // Spawn periodic background housekeeping (status refresh, auto-stop, idle endpoint close,
        // Windows firewall 2-min check).
        let weak = Arc::downgrade(self);
        let cancel = self.bg_cancel.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(15));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    () = cancel.cancelled() => break,
                    _ = interval.tick() => {
                        let Some(state) = weak.upgrade() else { break };
                        state.housekeep_tick(Instant::now()).await;
                    }
                }
            }
        });
    }

    /// Runs one housekeeping tick (auto-stop check, idle node stop, Windows firewall check,
    /// status broadcast). Extracted so tests can drive exact elapsed instants without sleeping.
    pub async fn housekeep_tick(self: &Arc<Self>, now: Instant) {
        let (sharing, auto_stop_minutes, has_allowed, has_window, active_sessions) = {
            let inner = self.inner.lock().await;
            let has_allowed = inner.devices.iter().any(|d| d.can_use_mine);
            let active_sessions = inner.sessions.values().any(|s| s.is_alive());
            (
                inner.settings.sharing,
                inner.settings.auto_stop_minutes,
                has_allowed,
                inner.active_window.is_some(),
                active_sessions,
            )
        };

        // 1. Auto-stop idle host sharing (0 means never).
        let lending_active = self.lending_count().await > 0;
        let active_memory = self.has_active_memory().await;
        if sharing
            && auto_stop_minutes > 0
            && self.bridge.active_stream_count() == 0
            && !lending_active
        {
            let last = *self
                .last_peer_activity
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let limit = Duration::from_secs(u64::from(auto_stop_minutes) * 60);
            if now.saturating_duration_since(last) >= limit {
                self.auto_stop_sharing(auto_stop_minutes).await;
                return;
            }
        }

        // 2. Refresh Windows network profile & evaluate 2-minute firewall check.
        if sharing {
            self.platform.refresh_profile();
        }
        self.platform
            .check_firewall_hint(cfg!(windows), sharing && has_allowed, now);

        // 3. Refresh host status (if sharing).
        if sharing {
            self.refresh_host_status().await;
        }

        // 4. Close idle QUIC endpoint after 5 minutes when sharing is off, no window open, no
        //    active guest sessions, and no active split-model borrow/lend tunnel.
        if should_close_idle_node(sharing, has_window, active_sessions, active_memory) {
            let last_node = *self
                .last_node_activity
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if now.saturating_duration_since(last_node) >= Duration::from_secs(LINK_IDLE_CLOSE_SECS)
            {
                self.stop_node_if_running().await;
            }
        }
    }

    async fn auto_stop_sharing(self: &Arc<Self>, minutes: u32) {
        {
            let mut inner = self.inner.lock().await;
            if !inner.settings.sharing {
                return;
            }
            inner.settings.sharing = false;
            let _ = save_settings(&self.store, &inner.settings).await;
        }
        self.bridge.stop_all_peers();
        self.stop_all_lending().await;
        self.platform.on_sharing_changed(false, Instant::now());
        self.awake.set_sharing(false, false);
        self.sync_node_state().await;
        audit::record_auto_stop(&self.store, minutes).await;
        self.sink.notify_user(words::AUTO_STOPPED_NOTICE.to_owned());
        let st = self.status_dto().await;
        self.sink.emit_status(st);
    }

    /// Clean shutdown on app exit (must complete within 2 seconds — connect-p1.md 3.10).
    pub async fn shutdown(self: &Arc<Self>) {
        self.bg_cancel.cancel();
        self.scan.end();
        self.awake.release();
        let _ = tokio::time::timeout(Duration::from_millis(1800), async {
            self.stop_borrowing(None).await;
            self.stop_all_lending().await;
            let (tunnels, sessions, node, mdns, browse_stop, relay_cancel) = {
                let mut inner = self.inner.lock().await;
                inner.active_window = None;
                let tunnels: Vec<_> = inner.tunnels.drain().map(|(_, t)| t).collect();
                let sessions: Vec<_> = inner.sessions.drain().map(|(_, s)| s).collect();
                let node = inner.node.take();
                let mdns = inner.mdns_announcer.take();
                let browse = inner.mdns_browse_stop.take();
                let relay_cancel = inner.relay_watch_cancel.take();
                (tunnels, sessions, node, mdns, browse, relay_cancel)
            };
            if let Some(cancel) = relay_cancel {
                cancel.cancel();
            }
            if let Some(stop) = browse_stop {
                stop.store(true, Ordering::Relaxed);
            }
            for s in sessions {
                s.close_gracefully().await;
            }
            for t in tunnels {
                t.stop().await;
            }
            if let Some(n) = node {
                match Arc::try_unwrap(n) {
                    Ok(owned) => owned.shutdown().await,
                    Err(shared) => {
                        shared.cancel_pair_window();
                        shared
                            .gatekeeper()
                            .close_all_links(connect::limits::CLOSE_CODE_OK, b"shutdown");
                    }
                }
            }
            if let Some(m) = mdns {
                m.shutdown();
            }
        })
        .await;
    }

    /// Lazily starts the QUIC `ConnectNode` (reading or creating `connect.device-key` from the
    /// keychain ONLY when Connect is actually needed). Notes the configured relay via
    /// `net::note_outside` before binding whenever a relay is enabled (CN2.12).
    async fn ensure_node(self: &Arc<Self>) -> AppResult<Arc<ConnectNode>> {
        if let Some(existing) = self.inner.lock().await.node.clone() {
            *self
                .last_node_activity
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Instant::now();
            return Ok(existing);
        }

        let device_key = load_or_create_device_key(Arc::clone(&self.secrets))
            .await
            .map_err(|e| {
                AppError::new(
                    "keychain",
                    "Could not read this computer's Connect key from the system keychain.",
                    "Unlock the keychain and try again.",
                    e.to_string(),
                )
            })?;
        let device_id = device_key.device_id();

        let (saved_port, relay_choice) = {
            let mut inner = self.inner.lock().await;
            inner.device_id = Some(device_id);
            (inner.settings.port, inner.settings.relay.clone())
        };
        let (announcer, mdns_holder): (Option<Arc<dyn Announcer>>, Option<Arc<MdnsAnnouncer>>) =
            if let Some(ref ov) = self.announcer_override {
                (Some(Arc::clone(ov)), None)
            } else if self.bind_policy == BindPolicy::AllInterfaces {
                match MdnsAnnouncer::new(false) {
                    Ok(m) => {
                        let m = Arc::new(m);
                        (Some(Arc::clone(&m) as Arc<dyn Announcer>), Some(m))
                    }
                    Err(e) => {
                        tracing::warn!(
                            "mDNS announcer unavailable; falling back to remembered addresses: {e}"
                        );
                        (None, None)
                    }
                }
            } else {
                (None, None)
            };

        let decider: Arc<dyn HostPairDecider> = Arc::new(StatePairDecider {
            pending: Arc::clone(&self.pending_prompt),
            sink: Arc::clone(&self.sink),
        });
        let weak_outcome = Arc::downgrade(self);
        let on_pair_outcome: connect::PairOutcomeHook = Arc::new(move |res| {
            if let Some(s) = weak_outcome.upgrade() {
                tokio::spawn(async move {
                    s.on_host_pair_finished(res).await;
                });
            }
        });

        let bind_primary = match self.bind_policy {
            BindPolicy::AllInterfaces => BindMode::Any(saved_port),
            BindPolicy::LoopbackOnly => BindMode::Loopback(0),
        };

        // Note each start or rebuild with a relay just before binding (CN2.12).
        note_relay_contact(&relay_choice);

        let node = match ConnectNode::start_with_relay(
            &device_key,
            bind_primary,
            relay_choice.clone(),
            Arc::clone(&self.bridge) as Arc<dyn connect::link::HostLinkCallbacks>,
            Arc::clone(&decider),
            Arc::clone(&on_pair_outcome),
            announcer.clone(),
            self.pair_limits,
            self.link_times,
        )
        .await
        {
            Ok(n) => n,
            Err(_) if self.bind_policy == BindPolicy::AllInterfaces => {
                // Saved port was taken: pick another from PORT_RANGE and save it (section 3.10).
                let fallback_port = pick_port();
                let n = ConnectNode::start_with_relay(
                    &device_key,
                    BindMode::Any(fallback_port),
                    relay_choice.clone(),
                    Arc::clone(&self.bridge) as Arc<dyn connect::link::HostLinkCallbacks>,
                    decider,
                    on_pair_outcome,
                    announcer,
                    self.pair_limits,
                    self.link_times,
                )
                .await
                .map_err(|e| {
                    AppError::new(
                        "connect_bind",
                        "Could not start listening for paired computers.",
                        "Check your firewall settings and try again.",
                        e.to_string(),
                    )
                })?;
                let actual = n.local_port();
                let mut inner = self.inner.lock().await;
                inner.settings.port = actual;
                let _ = save_settings(&self.store, &inner.settings).await;
                n
            }
            Err(e) => {
                return Err(AppError::new(
                    "connect_bind",
                    "Could not start Connect endpoint.",
                    "Try again.",
                    e.to_string(),
                ));
            }
        };

        let node = Arc::new(node);
        {
            let hosts = self
                .memory
                .hosts
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            node.rpc_door().set_host(hosts.rpc);
            node.media_door().set_host(hosts.media);
        }
        let browse_stop = mdns_holder.as_ref().map(|m| {
            let stop = Arc::new(AtomicBool::new(false));
            connect::discovery::spawn_blinded_mdns_browser(
                Arc::clone(m),
                node.blinded_lookup().clone(),
                Arc::clone(&stop),
            );
            stop
        });

        let relay_watch_cancel = if relay_choice.is_enabled() {
            let cancel = CancellationToken::new();
            let cancel_clone = cancel.clone();
            let weak = Arc::downgrade(self);
            let handle = node.spawn_home_relay_watcher(Arc::new(move |_snap| {
                if let Some(s) = weak.upgrade() {
                    tokio::spawn(async move {
                        let st = s.status_dto().await;
                        s.sink.emit_status(st);
                    });
                }
            }));
            tokio::spawn(async move {
                cancel_clone.cancelled().await;
                handle.abort();
            });
            Some(cancel)
        } else {
            None
        };

        {
            let mut inner = self.inner.lock().await;
            if let Some(old_cancel) =
                std::mem::replace(&mut inner.relay_watch_cancel, relay_watch_cancel)
            {
                old_cancel.cancel();
            }
            inner.relay_last_error = None;
            inner.node = Some(Arc::clone(&node));
            inner.mdns_announcer = mdns_holder;
            inner.mdns_browse_stop = browse_stop;
        }
        *self
            .last_node_activity
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Instant::now();

        self.sync_node_state().await;
        Ok(node)
    }

    async fn stop_node_if_running(&self) {
        let (node, mdns, browse, relay_cancel) = {
            let mut inner = self.inner.lock().await;
            (
                inner.node.take(),
                inner.mdns_announcer.take(),
                inner.mdns_browse_stop.take(),
                inner.relay_watch_cancel.take(),
            )
        };
        if let Some(cancel) = relay_cancel {
            cancel.cancel();
        }
        if let Some(stop) = browse {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(n) = node
            && let Ok(owned) = Arc::try_unwrap(n)
        {
            owned.shutdown().await;
        }
        if let Some(m) = mdns {
            m.shutdown();
        }
    }

    /// Loads stored pair keys from the keychain into `Zeroizing` memory and pushes them to the
    /// gatekeeper, `BlindedLookup`, `MemoryLookup`, and blinded mDNS announcer (section 3.6).
    pub async fn sync_node_state(&self) {
        let (node, sharing, devices) = {
            let inner = self.inner.lock().await;
            (
                inner.node.clone(),
                inner.settings.sharing,
                inner.devices.clone(),
            )
        };
        let Some(node) = node else {
            return;
        };

        let mut allowed_ids = Vec::new();
        let mut allowed_pair_keys: Vec<(DeviceId, PairKey)> = Vec::new();
        let mut lookup_pair_keys: Vec<(DeviceId, PairKey)> = Vec::new();

        for dev in &devices {
            let Ok(id) = DeviceId::from_hex(&dev.id) else {
                continue;
            };
            let parsed = dev.parsed_addrs();
            if !parsed.is_empty() {
                node.remember_peer_addrs(id, &parsed);
            }
            if dev.can_use_mine {
                allowed_ids.push(id);
            }
            if (dev.can_use_mine || dev.i_use_theirs)
                && let Ok(Some(pk)) = load_pair_key(Arc::clone(&self.secrets), id).await
            {
                if dev.can_use_mine {
                    allowed_pair_keys.push((id, pk.clone()));
                }
                if dev.i_use_theirs {
                    lookup_pair_keys.push((id, pk));
                }
            }
        }

        node.gatekeeper().set_allowed_peers(allowed_ids);
        node.blinded_lookup().set_peers(lookup_pair_keys);

        let addrs = self.advertisable_addrs(&node);
        node.sync_blinded_announcements(sharing, &allowed_pair_keys, &addrs)
            .await;
    }

    fn advertisable_addrs(&self, node: &ConnectNode) -> Vec<SocketAddr> {
        match self.bind_policy {
            BindPolicy::LoopbackOnly => node.bound_sockets(),
            BindPolicy::AllInterfaces => {
                let port = node.local_port();
                let mut addrs = local_lan_addrs(port);
                if addrs.is_empty() {
                    addrs = node
                        .bound_sockets()
                        .into_iter()
                        .filter(|a| !a.ip().is_unspecified())
                        .collect();
                }
                addrs
            }
        }
    }

    async fn refresh_host_status(&self) {
        let (addrs, relay) = {
            let inner = self.inner.lock().await;
            let addrs: Vec<String> = inner
                .node
                .as_ref()
                .map(|n| {
                    self.advertisable_addrs(n)
                        .into_iter()
                        .map(|a| a.to_string())
                        .collect()
                })
                .unwrap_or_default();
            (addrs, inner.settings.relay.canonical_url())
        };
        let mut snap = self.sink.host_runtime_snapshot(addrs).await;
        snap.relay = relay;
        self.bridge.refresh_status(&snap);
    }

    async fn ensure_tunnel_for(self: &Arc<Self>, dev: &StoredDevice) -> Option<()> {
        let peer = DeviceId::from_hex(&dev.id).ok()?;
        let pid = dev.provider_id?;
        let port = dev.tunnel_port?;

        {
            let inner = self.inner.lock().await;
            if let Some(existing) = inner.tunnels.get(&peer) {
                existing.set_name(dev.name.clone());
                return Some(());
            }
        }

        let secret_name = crate::providers::secret_key(store::ProviderId(pid));
        let secrets = Arc::clone(&self.secrets);
        let key = tokio::task::spawn_blocking(move || secrets.get(&secret_name))
            .await
            .ok()?
            .ok()??;
        let dialer: Arc<dyn TunnelDialer> = Arc::new(StateTunnelDialer {
            state: Arc::downgrade(self),
        });
        let tunnel = DeviceTunnel::start(
            peer,
            pid,
            dev.name.clone(),
            port,
            Zeroizing::new(key),
            dialer,
        )
        .await
        .ok()?;
        self.inner.lock().await.tunnels.insert(peer, tunnel);
        Some(())
    }

    /// Lazily dials (or returns an existing live) `PeerSession` to paired host `peer`.
    async fn dial_or_get_session(
        self: &Arc<Self>,
        peer: DeviceId,
    ) -> Result<Arc<PeerSession>, LinkError> {
        let (existing, dev) = {
            let inner = self.inner.lock().await;
            let existing = inner.sessions.get(&peer).filter(|s| s.is_alive()).cloned();
            let dev = inner
                .devices
                .iter()
                .find(|d| d.id == peer.to_hex() && d.i_use_theirs)
                .cloned();
            (existing, dev)
        };
        if let Some(s) = existing {
            *self
                .last_node_activity
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Instant::now();
            return Ok(s);
        }
        let Some(dev) = dev else {
            return Err(LinkError::Removed);
        };

        let node = self
            .ensure_node()
            .await
            .map_err(|_| LinkError::Unreachable)?;
        let mut addrs = dev.parsed_addrs();
        let discovered = node.blinded_lookup().resolved_addrs(&peer);
        for a in discovered {
            if !addrs.contains(&a) {
                addrs.insert(0, a);
            }
        }

        self.set_link_state(peer, LinkStateKind::Connecting);
        let session = node
            .connect_peer_with_relay(
                peer,
                &addrs,
                dev.relay.as_deref(),
                &self.app_version,
                Duration::from_secs(connect::limits::TUNNEL_OPEN_STREAM_TIMEOUT_SECS),
            )
            .await?;

        self.platform.record_peer_reached();
        let session = Arc::new(session);
        let snap = session.snapshot();
        self.snapshots_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(peer, snap.clone());
        self.remember_peer_status(peer, &snap.status.addrs, snap.status.relay.as_deref())
            .await;

        {
            let mut inner = self.inner.lock().await;
            inner.sessions.insert(peer, Arc::clone(&session));
        }

        // Watch session updates so UI & model picker stay live.
        let weak = Arc::downgrade(self);
        let mut rx = session.subscribe();
        tokio::spawn(async move {
            while rx.changed().await.is_ok() {
                let Some(state) = weak.upgrade() else { break };
                let latest = rx.borrow().clone();
                state
                    .snapshots_fast
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(peer, latest.clone());
                state
                    .remember_peer_status(
                        peer,
                        &latest.status.addrs,
                        latest.status.relay.as_deref(),
                    )
                    .await;
                let st = state.status_dto().await;
                state.sink.emit_status(st);
            }
        });

        let st = self.status_dto().await;
        self.sink.emit_status(st);
        Ok(session)
    }

    fn set_link_state(&self, peer: DeviceId, state: LinkStateKind) {
        let mut map = self
            .snapshots_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let entry = map.entry(peer).or_default();
        entry.state = state;
    }

    fn record_guest_link_error(&self, peer: DeviceId, err: &LinkError) {
        self.platform.record_link_error(err);
        let state = match err {
            LinkError::NotSharing => LinkStateKind::NotSharing,
            LinkError::NotAllowed => LinkStateKind::NotAllowed,
            LinkError::Removed => LinkStateKind::Removed,
            LinkError::NewerApp => LinkStateKind::Newer,
            LinkError::OlderApp => LinkStateKind::Older,
            LinkError::Unreachable
            | LinkError::LocalNetworkDenied
            | LinkError::StreamTimeout
            | LinkError::Closed(_) => LinkStateKind::Unreachable,
        };
        self.set_link_state(peer, state);
    }

    /// Remembers a paired host's advertised addresses and relay URL (never adopting its relay
    /// into our own settings — only remembered so My computers can offer to match it; CN2.1).
    async fn remember_peer_status(
        &self,
        peer: DeviceId,
        addrs: &[String],
        peer_relay: Option<&str>,
    ) {
        let parsed: Vec<SocketAddr> = addrs.iter().filter_map(|s| s.parse().ok()).collect();
        let validated_relay = peer_relay.and_then(|raw| validate_advertised_relay_url(raw).ok());
        let mut inner = self.inner.lock().await;
        let hex = peer.to_hex();
        if let Some(dev) = inner.devices.iter_mut().find(|d| d.id == hex) {
            let mut changed = false;
            if !parsed.is_empty() {
                let before = dev.last_addrs.clone();
                dev.remember_addrs(&parsed);
                if dev.last_addrs != before {
                    changed = true;
                }
            }
            if dev.relay != validated_relay {
                dev.relay = validated_relay;
                changed = true;
            }
            if changed {
                let _ = save_devices(&self.store, &inner.devices).await;
                *self.devices_fast.lock().unwrap_or_else(|e| e.into_inner()) =
                    inner.devices.clone();
            }
        }
    }

    /// Triggered in the background when a host-side pairing handshake completes or is refused.
    async fn on_host_pair_finished(self: &Arc<Self>, outcome: Result<PairOutcome, PairRefusal>) {
        {
            let mut inner = self.inner.lock().await;
            inner.active_window = None;
        }
        let result_dto = match outcome {
            Ok(out) => {
                match save_pairing_safely(
                    &self.store,
                    Arc::clone(&self.secrets),
                    out.peer,
                    &out.name,
                    out.pair_key,
                    PairRole::Host,
                    &[],
                )
                .await
                {
                    Ok(saved) => {
                        let devices = load_devices(&self.store).await;
                        {
                            let mut inner = self.inner.lock().await;
                            inner.devices = devices.clone();
                        }
                        *self.devices_fast.lock().unwrap_or_else(|e| e.into_inner()) =
                            devices.clone();
                        self.bridge.sync_devices(&devices);
                        self.sync_node_state().await;
                        audit::record_paired(&self.store, out.peer, &saved.name, "host").await;
                        PairResultDto {
                            ok: true,
                            name: Some(saved.name),
                            check: None,
                            reason: None,
                            relay: None,
                        }
                    }
                    Err(reason) => PairResultDto {
                        ok: false,
                        name: None,
                        check: None,
                        reason: Some(reason),
                        relay: None,
                    },
                }
            }
            Err(refusal) => PairResultDto {
                ok: false,
                name: None,
                check: None,
                reason: Some(ConnectPairReasonDto::from(&refusal)),
                relay: match refusal {
                    PairRefusal::RelayNeeded(url) => Some(url),
                    _ => None,
                },
            },
        };
        self.sink.emit_pair_result(result_dto);
        let st = self.status_dto().await;
        self.sink.emit_status(st);
    }

    // ---- Command & integration APIs ------------------------------------------------------------

    /// Refreshes the Windows network profile on a blocking thread so COM initialization never
    /// runs on an async worker or UI thread.
    pub async fn refresh_platform_profile(&self) {
        if let Ok(public) =
            tauri::async_runtime::spawn_blocking(platform::is_windows_public_network).await
        {
            self.platform.refresh_profile_with(public);
        }
    }

    /// Builds the full `ConnectStatusDto` sent to the webview.
    pub async fn status_dto(&self) -> ConnectStatusDto {
        let inner = self.inner.lock().await;
        let snaps = self
            .snapshots_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (mut state, mut blocked_reason) = self.platform.status(inner.settings.sharing);
        let relay_snap = if !inner.settings.relay.is_enabled() {
            RelayStateSnapshot {
                state: RelayRuntimeState::Off,
                failure: None,
            }
        } else if let Some(ref node) = inner.node {
            node.home_relay_status()
        } else if let Some(failure) = inner.relay_last_error {
            RelayStateSnapshot {
                state: RelayRuntimeState::Failed,
                failure: Some(failure),
            }
        } else {
            RelayStateSnapshot {
                state: RelayRuntimeState::Off,
                failure: None,
            }
        };
        let devices: Vec<DeviceDto> = inner
            .devices
            .iter()
            .map(|d| {
                let link = DeviceId::from_hex(&d.id)
                    .ok()
                    .and_then(|id| snaps.get(&id))
                    .map(DeviceLinkDto::from)
                    .unwrap_or_else(|| DeviceLinkDto {
                        state: ConnectLinkStateDto::Off,
                        ..Default::default()
                    });
                DeviceDto {
                    id: d.id.clone(),
                    name: d.name.clone(),
                    paired_at: d.paired_at.clone(),
                    can_use_mine: d.can_use_mine,
                    i_use_theirs: d.i_use_theirs,
                    lend_memory: d.lend_memory,
                    borrow_memory: d.borrow_memory,
                    relay: d.relay.clone(),
                    link,
                }
            })
            .collect();
        let any_connected = devices
            .iter()
            .any(|d| d.link.state == ConnectLinkStateDto::Connected);
        let relay_ready = relay_snap.state == RelayRuntimeState::Ready;
        if blocked_reason == Some(dto::ConnectBlockedReasonDto::PublicProfile)
            && (any_connected || relay_ready)
        {
            state = dto::ConnectStateKindDto::Ready;
            blocked_reason = None;
        }
        ConnectStatusDto {
            sharing: inner.settings.sharing,
            name: inner.settings.name.clone(),
            allow_remote_load: inner.settings.allow_remote_load,
            auto_stop_minutes: inner.settings.auto_stop_minutes,
            keep_awake: inner.settings.keep_awake,
            state,
            blocked_reason,
            relay: ConnectRelayDto::from_choice_and_snapshot(&inner.settings.relay, relay_snap),
            this_id: inner.device_id.map(|id| id.to_hex()),
            local_free_memory_bytes: self.sink.local_free_memory_bytes(),
            devices,
            window: inner.active_window.clone(),
            using_now: self.bridge.using_now(),
            first_notice_seen: inner.first_notice_seen,
            relay_notice_seen: inner.relay_notice_seen,
        }
    }

    pub async fn set_sharing(self: &Arc<Self>, on: bool) -> AppResult<ConnectStatusDto> {
        {
            let mut inner = self.inner.lock().await;
            inner.settings.sharing = on;
            inner.first_notice_seen = true;
            save_settings(&self.store, &inner.settings).await?;
        }
        mark_first_notice_seen(&self.store).await;
        *self
            .last_peer_activity
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Instant::now();
        let keep_awake = self.inner.lock().await.settings.keep_awake;
        self.bridge.set_sharing(on);
        self.platform.on_sharing_changed(on, Instant::now());
        self.awake.set_sharing(on, keep_awake);

        if on {
            self.ensure_node().await?;
            self.refresh_host_status().await;
            self.sync_node_state().await;
        } else {
            self.stop_all_lending().await;
            self.sync_node_state().await;
        }

        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    pub async fn stop_now(self: &Arc<Self>) -> AppResult<ConnectStatusDto> {
        {
            let mut inner = self.inner.lock().await;
            inner.settings.sharing = false;
            save_settings(&self.store, &inner.settings).await?;
        }
        self.bridge.stop_all_peers();
        self.stop_all_lending().await;
        self.platform.on_sharing_changed(false, Instant::now());
        self.awake.set_sharing(false, false);
        self.sync_node_state().await;
        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    pub async fn set_name(self: &Arc<Self>, raw: &str) -> AppResult<ConnectStatusDto> {
        let Some(clean) = sanitize_user_name(raw) else {
            return Err(AppError::bad_request("Give this computer a name."));
        };
        {
            let mut inner = self.inner.lock().await;
            inner.settings.name = clean.clone();
            save_settings(&self.store, &inner.settings).await?;
        }
        self.bridge.set_host_name(clean);
        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    pub async fn set_options(
        self: &Arc<Self>,
        patch: ConnectOptionsPatch,
    ) -> AppResult<ConnectStatusDto> {
        if let Some(m) = patch.auto_stop_minutes
            && !connect::identity::ALLOWED_AUTO_STOP_MINUTES.contains(&m)
        {
            return Err(AppError::bad_request(
                "Auto-stop time must be 60, 1440, or 0 (never).",
            ));
        }
        let (sharing, keep_awake, allow_remote_load) = {
            let mut inner = self.inner.lock().await;
            if let Some(v) = patch.allow_remote_load {
                inner.settings.allow_remote_load = v;
            }
            if let Some(v) = patch.auto_stop_minutes {
                inner.settings.auto_stop_minutes = v;
            }
            if let Some(v) = patch.keep_awake {
                inner.settings.keep_awake = v;
            }
            save_settings(&self.store, &inner.settings).await?;
            (
                inner.settings.sharing,
                inner.settings.keep_awake,
                inner.settings.allow_remote_load,
            )
        };
        self.bridge.set_allow_remote_load(allow_remote_load);
        self.awake.set_sharing(sharing, keep_awake);
        if sharing {
            self.refresh_host_status().await;
        }
        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    /// Validates, persists, and applies a new relay choice (`off`, `n0` + one region, or `own` +
    /// `https://` DNS hostname). Rebuilds the QUIC endpoint when running; if rebuilding fails,
    /// keeps the saved choice and reports the failure so the user can switch it off (CN2.1).
    pub async fn set_relay(
        self: &Arc<Self>,
        kind: &str,
        region: Option<&str>,
        url: Option<&str>,
    ) -> AppResult<ConnectStatusDto> {
        let choice = RelayChoice::from_parts(kind, region, url)
            .map_err(|e| AppError::new("relay_bad_address", e.to_string(), "", String::new()))?;

        if choice.is_enabled() {
            mark_relay_notice_seen(&self.store).await;
            // Ensure this computer has a device id to display for own-relay allowlists.
            if self.inner.lock().await.device_id.is_none()
                && let Ok(key) = load_or_create_device_key(Arc::clone(&self.secrets)).await
            {
                self.inner.lock().await.device_id = Some(key.device_id());
            }
        }

        let (had_node, sharing, sessions) = {
            let mut inner = self.inner.lock().await;
            inner.settings.relay = choice.clone();
            if choice.is_enabled() {
                inner.relay_notice_seen = true;
            }
            inner.relay_last_error = None;
            save_settings(&self.store, &inner.settings).await?;
            let had_node = inner.node.is_some();
            let sharing = inner.settings.sharing;
            let sessions: Vec<_> = if had_node {
                inner.sessions.drain().map(|(_, s)| s).collect()
            } else {
                Vec::new()
            };
            (had_node, sharing, sessions)
        };

        if had_node || sharing {
            for s in sessions {
                s.close_gracefully().await;
            }
            self.stop_node_if_running().await;
            if let Err(err) = self.ensure_node().await {
                {
                    let mut inner = self.inner.lock().await;
                    inner.relay_last_error = Some(RelayFailure::RelayUnreachable);
                }
                let st = self.status_dto().await;
                self.sink.emit_status(st);
                return Err(err);
            }
            self.refresh_host_status().await;
            self.sync_node_state().await;
        }

        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    pub async fn open_pair_window(self: &Arc<Self>) -> AppResult<PairWindowDto> {
        let device_count = self.inner.lock().await.devices.len();
        if device_count >= MAX_PAIRED_DEVICES {
            return Err(AppError::new(
                "tooManyComputers",
                "You've paired 16 computers, the most harnessUI keeps. Remove one before pairing another.",
                "",
                String::new(),
            ));
        }
        mark_first_notice_seen(&self.store).await;
        self.inner.lock().await.first_notice_seen = true;

        let node = self.ensure_node().await?;
        let host_name = self.inner.lock().await.settings.name.clone();
        let addrs = self.advertisable_addrs(&node);
        let opened = node.open_pair_window(&host_name, addrs).map_err(|r| {
            let code = match ConnectPairReasonDto::from(r) {
                ConnectPairReasonDto::Expired => "expired",
                ConnectPairReasonDto::Wrong => "wrong",
                ConnectPairReasonDto::Used => "used",
                ConnectPairReasonDto::Declined => "declined",
                ConnectPairReasonDto::TimedOut => "timedOut",
                ConnectPairReasonDto::TooManyTries => "tooManyTries",
                ConnectPairReasonDto::TooManyCodes => "tooManyCodes",
                ConnectPairReasonDto::NotGenuine => "notGenuine",
                ConnectPairReasonDto::Unreachable => "unreachable",
                ConnectPairReasonDto::NewerCode => "newerCode",
                ConnectPairReasonDto::TooManyComputers => "tooManyComputers",
                ConnectPairReasonDto::Keychain => "keychain",
                ConnectPairReasonDto::RelayNeeded => "relay_needed",
            };
            AppError::new(
                code,
                "Could not open a pairing code right now.",
                "",
                String::new(),
            )
        })?;
        let dto = PairWindowDto {
            qr: QrMatrixDto::from(opened.qr),
            text: opened.qr_text,
            code: opened.code.formatted(),
            expires_at: opened.expires_at,
        };
        {
            let mut inner = self.inner.lock().await;
            inner.active_window = Some(dto.clone());
        }
        let st = self.status_dto().await;
        self.sink.emit_status(st);
        Ok(dto)
    }

    pub async fn cancel_pair_window(self: &Arc<Self>) {
        if let Some(tx) = self
            .pending_prompt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = tx.send(false);
        }
        let node = {
            let mut inner = self.inner.lock().await;
            inner.active_window = None;
            inner.node.clone()
        };
        if let Some(n) = node {
            n.cancel_pair_window();
        }
        let st = self.status_dto().await;
        self.sink.emit_status(st);
    }

    pub fn answer_pair_request(&self, accept: bool) {
        if let Some(tx) = self
            .pending_prompt
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = tx.send(accept);
        }
    }

    pub async fn list_nearby(self: &Arc<Self>) -> AppResult<Vec<NearbyPairComputerDto>> {
        mark_first_notice_seen(&self.store).await;
        self.inner.lock().await.first_notice_seen = true;
        if self.bind_policy == BindPolicy::LoopbackOnly {
            return Ok(Vec::new());
        }
        let found = browse_pairing_windows(Duration::from_secs(5), false)
            .await
            .unwrap_or_default();
        let mut inner = self.inner.lock().await;
        let mut out = Vec::with_capacity(found.len());
        for host in found {
            inner.nearby_cache.insert(host.id, host.addrs);
            out.push(NearbyPairComputerDto {
                id: host.id.to_hex(),
                name: host.name,
            });
        }
        Ok(out)
    }

    pub async fn pair_with_qr(self: &Arc<Self>, text: &str) -> AppResult<PairResultDto> {
        if text.len() > connect::limits::QR_TEXT_MAX {
            return Err(AppError::bad_request("The pairing code is too long."));
        }
        let (device_count, our_relay) = {
            let inner = self.inner.lock().await;
            (inner.devices.len(), inner.settings.relay.canonical_url())
        };
        if device_count >= MAX_PAIRED_DEVICES {
            return Ok(PairResultDto {
                ok: false,
                name: None,
                check: None,
                reason: Some(ConnectPairReasonDto::TooManyComputers),
                relay: None,
            });
        }

        // Validate and check relay match BEFORE starting an endpoint or dialling (CN2.2).
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let payload = match validate_qr_before_dial(
            text,
            now_unix,
            self.pair_limits.qr_max_clock_skew_secs,
        ) {
            Ok(p) => p,
            Err(refusal) => {
                return Ok(PairResultDto {
                    ok: false,
                    name: None,
                    check: None,
                    reason: Some(ConnectPairReasonDto::from(&refusal)),
                    relay: None,
                });
            }
        };
        if let Some(code_relay) = payload.relay.as_deref() {
            let matches = our_relay
                .as_deref()
                .is_some_and(|ours| relay_urls_match(ours, code_relay));
            if !matches {
                return Ok(PairResultDto {
                    ok: false,
                    name: None,
                    check: None,
                    reason: Some(ConnectPairReasonDto::RelayNeeded),
                    relay: Some(code_relay.to_owned()),
                });
            }
        }
        let qr_addrs = payload.addrs;
        let qr_relay = payload.relay;

        let node = self.ensure_node().await?;
        let guest_name = self.inner.lock().await.settings.name.clone();
        let sink = Arc::clone(&self.sink);
        let check_holder = Arc::new(StdMutex::new(None::<String>));
        let check_cb = Arc::clone(&check_holder);
        let res = node
            .pair_with_qr(&guest_name, &self.app_version, text, move |check| {
                let s = check.formatted();
                *check_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
                sink.emit_pair_result(PairResultDto {
                    ok: false,
                    name: None,
                    check: Some(s),
                    reason: None,
                    relay: None,
                });
            })
            .await;

        let check = check_holder
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        self.finish_guest_pairing(res, check, &qr_addrs, qr_relay.as_deref())
            .await
    }

    pub async fn pair_with_code(
        self: &Arc<Self>,
        id_hex: &str,
        code_str: &str,
    ) -> AppResult<PairResultDto> {
        let host_id = DeviceId::from_hex(id_hex)
            .map_err(|_| AppError::bad_request("Unknown computer id."))?;
        if code_str.len() > 16
            || !code_str
                .chars()
                .all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
        {
            return Err(AppError::bad_request("Enter the six-digit pairing code."));
        }
        let Ok(code) = PairCode::parse(code_str) else {
            return Err(AppError::bad_request("Enter the six-digit pairing code."));
        };

        let (device_count, addrs) = {
            let inner = self.inner.lock().await;
            (
                inner.devices.len(),
                inner
                    .nearby_cache
                    .get(&host_id)
                    .cloned()
                    .unwrap_or_default(),
            )
        };
        if device_count >= MAX_PAIRED_DEVICES {
            return Ok(PairResultDto {
                ok: false,
                name: None,
                check: None,
                reason: Some(ConnectPairReasonDto::TooManyComputers),
                relay: None,
            });
        }

        let node = self.ensure_node().await?;
        let guest_name = self.inner.lock().await.settings.name.clone();
        let sink = Arc::clone(&self.sink);
        let check_holder = Arc::new(StdMutex::new(None::<String>));
        let check_cb = Arc::clone(&check_holder);
        let res = node
            .pair_with_code(
                &guest_name,
                &self.app_version,
                host_id,
                &addrs,
                &code,
                move |check| {
                    let s = check.formatted();
                    *check_cb.lock().unwrap_or_else(|e| e.into_inner()) = Some(s.clone());
                    sink.emit_pair_result(PairResultDto {
                        ok: false,
                        name: None,
                        check: Some(s),
                        reason: None,
                        relay: None,
                    });
                },
            )
            .await;

        let check = check_holder
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        self.finish_guest_pairing(res, check, &addrs, None).await
    }

    async fn finish_guest_pairing(
        self: &Arc<Self>,
        outcome: Result<PairOutcome, PairRefusal>,
        check: Option<String>,
        addrs: &[SocketAddr],
        peer_relay: Option<&str>,
    ) -> AppResult<PairResultDto> {
        let dto = match outcome {
            Ok(out) => {
                match save_pairing_safely(
                    &self.store,
                    Arc::clone(&self.secrets),
                    out.peer,
                    &out.name,
                    out.pair_key,
                    PairRole::Guest,
                    addrs,
                )
                .await
                {
                    Ok(saved) => {
                        let mut devices = load_devices(&self.store).await;
                        if let Some(clean_relay) =
                            peer_relay.and_then(|r| validate_advertised_relay_url(r).ok())
                            && let Some(d) = devices.iter_mut().find(|d| d.id == saved.id)
                        {
                            d.relay = Some(clean_relay);
                            let _ = save_devices(&self.store, &devices).await;
                        }
                        {
                            let mut inner = self.inner.lock().await;
                            inner.devices = devices.clone();
                        }
                        *self.devices_fast.lock().unwrap_or_else(|e| e.into_inner()) =
                            devices.clone();
                        self.bridge.sync_devices(&devices);
                        let _ = self.ensure_tunnel_for(&saved).await;
                        self.sync_node_state().await;
                        audit::record_paired(&self.store, out.peer, &saved.name, "guest").await;
                        PairResultDto {
                            ok: true,
                            name: Some(saved.name),
                            check,
                            reason: None,
                            relay: None,
                        }
                    }
                    Err(reason) => PairResultDto {
                        ok: false,
                        name: None,
                        check,
                        reason: Some(reason),
                        relay: None,
                    },
                }
            }
            Err(refusal) => PairResultDto {
                ok: false,
                name: None,
                check,
                reason: Some(ConnectPairReasonDto::from(&refusal)),
                relay: match refusal {
                    PairRefusal::RelayNeeded(url) => Some(url),
                    _ => None,
                },
            },
        };
        self.sink.emit_pair_result(dto.clone());
        let st = self.status_dto().await;
        self.sink.emit_status(st);
        Ok(dto)
    }

    pub async fn remove_device(self: &Arc<Self>, id_hex: &str) -> AppResult<ConnectStatusDto> {
        let peer = DeviceId::from_hex(id_hex)
            .map_err(|_| AppError::bad_request("Unknown computer id."))?;
        let canonical = peer.to_hex();

        let (tunnel, session, node) = {
            let mut inner = self.inner.lock().await;
            if !inner.devices.iter().any(|d| d.id == canonical) {
                return Err(AppError::not_found("paired computer"));
            }
            (
                inner.tunnels.remove(&peer),
                inner.sessions.remove(&peer),
                inner.node.clone(),
            )
        };

        if let Some(n) = node {
            n.gatekeeper().revoke_peer(&peer, true);
            n.blinded_lookup().remove_peer(&peer);
        }
        if let Some(s) = session {
            s.close_gracefully().await;
        }
        if let Some(t) = tunnel {
            t.stop().await;
        }
        self.stop_lending(&peer).await;
        self.stop_borrowing(Some(&peer)).await;
        self.snapshots_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&peer);

        let removed =
            remove_device_safely(&self.store, Arc::clone(&self.secrets), &canonical).await;
        let devices = load_devices(&self.store).await;
        {
            let mut inner = self.inner.lock().await;
            inner.devices = devices.clone();
        }
        *self.devices_fast.lock().unwrap_or_else(|e| e.into_inner()) = devices.clone();
        self.bridge.sync_devices(&devices);
        self.sync_node_state().await;

        if let Some(r) = removed {
            audit::record_removed(&self.store, &peer.short_hex(), &r.name).await;
        }

        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    pub async fn set_device_allowed(
        self: &Arc<Self>,
        id_hex: &str,
        can_use_mine: Option<bool>,
        i_use_theirs: Option<bool>,
        lend_memory: Option<bool>,
        borrow_memory: Option<bool>,
    ) -> AppResult<ConnectStatusDto> {
        let peer = DeviceId::from_hex(id_hex)
            .map_err(|_| AppError::bad_request("Unknown computer id."))?;
        let canonical = peer.to_hex();

        let (updated_dev, stop_tunnel, stop_session, revoke_host) = {
            let mut inner = self.inner.lock().await;
            let Some(dev) = inner.devices.iter_mut().find(|d| d.id == canonical) else {
                return Err(AppError::not_found("paired computer"));
            };
            let mut revoke_host = false;
            if let Some(v) = can_use_mine {
                if dev.can_use_mine && !v {
                    revoke_host = true;
                }
                dev.can_use_mine = v;
            }
            if let Some(v) = lend_memory {
                dev.lend_memory = v;
            }
            if let Some(v) = borrow_memory {
                dev.borrow_memory = v;
            }
            let mut stop_tunnel_flag = false;
            if let Some(v) = i_use_theirs {
                if dev.i_use_theirs && !v {
                    stop_tunnel_flag = true;
                }
                dev.i_use_theirs = v;
                if v {
                    ensure_guest_provider(&self.store, Arc::clone(&self.secrets), dev)
                        .await
                        .map_err(|_| {
                            AppError::new(
                                "keychain",
                                "Could not save tunnel key in the system keychain.",
                                "Unlock the keychain and try again.",
                                String::new(),
                            )
                        })?;
                }
            }
            let snapshot = dev.clone();
            save_devices(&self.store, &inner.devices).await?;
            *self.devices_fast.lock().unwrap_or_else(|e| e.into_inner()) = inner.devices.clone();
            let tunnel = if stop_tunnel_flag {
                inner.tunnels.remove(&peer)
            } else {
                None
            };
            let session = if stop_tunnel_flag {
                inner.sessions.remove(&peer)
            } else {
                None
            };
            (snapshot, tunnel, session, revoke_host)
        };

        if revoke_host && let Some(n) = self.inner.lock().await.node.clone() {
            n.gatekeeper().revoke_peer(&peer, false);
        }
        // CN4: a switch turned off ends that computer's memory session at once.
        if !(updated_dev.can_use_mine && updated_dev.lend_memory) {
            self.stop_lending(&peer).await;
        }
        if !updated_dev.borrow_memory {
            self.stop_borrowing(Some(&peer)).await;
        }
        if let Some(s) = stop_session {
            s.close_gracefully().await;
        }
        if let Some(t) = stop_tunnel {
            t.stop().await;
        }
        if updated_dev.i_use_theirs {
            let _ = self.ensure_tunnel_for(&updated_dev).await;
        }
        self.sync_node_state().await;

        let st = self.status_dto().await;
        self.sink.emit_status(st.clone());
        Ok(st)
    }

    pub async fn load_on_computer(
        self: &Arc<Self>,
        id_hex: &str,
        key: String,
    ) -> AppResult<LoadOnResultDto> {
        let peer = DeviceId::from_hex(id_hex)
            .map_err(|_| AppError::bad_request("Unknown computer id."))?;
        let canonical = peer.to_hex();
        let dev_name = {
            let inner = self.inner.lock().await;
            inner
                .devices
                .iter()
                .find(|d| d.id == canonical && d.i_use_theirs)
                .map(|d| d.name.clone())
        };
        let Some(name) = dev_name else {
            return Err(AppError::not_found("paired computer"));
        };
        let dialer = StateTunnelDialer {
            state: Arc::downgrade(self),
        };
        Ok(request_remote_load(&dialer, peer, &name, key).await)
    }

    /// Live model picker entries for all paired computers with `i_use_theirs = true` (CN1.8b).
    /// Triggers a non-blocking dial when the user opens the model menu if a paired computer is
    /// not yet connected.
    pub fn model_options(self: &Arc<Self>) -> Vec<ModelOptionEntry> {
        let devices = self
            .devices_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let snaps = self
            .snapshots_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();

        let mut out = Vec::new();
        for dev in devices {
            if !dev.i_use_theirs {
                continue;
            }
            let Some(pid) = dev.provider_id else {
                continue;
            };
            let Ok(peer) = DeviceId::from_hex(&dev.id) else {
                continue;
            };
            let snap = snaps.get(&peer).cloned().unwrap_or_default();

            // Opportunistically wake the link when the picker opens if idle/off.
            if matches!(snap.state, LinkStateKind::Off | LinkStateKind::Unreachable) {
                let state = Arc::clone(self);
                tokio::spawn(async move {
                    let _ = state.dial_or_get_session(peer).await;
                });
            }

            let (label, context_length, disabled_reason) = match snap.state {
                LinkStateKind::Connected => match snap.status.model {
                    Some(m) => (
                        words::model_on_computer(&m.name, &dev.name),
                        Some(m.ctx),
                        None,
                    ),
                    None => (
                        dev.name.clone(),
                        None,
                        Some(words::NO_MODEL_SHORT.to_owned()),
                    ),
                },
                LinkStateKind::Connecting | LinkStateKind::Off => (
                    dev.name.clone(),
                    None,
                    Some(words::CONNECTING_SHORT.to_owned()),
                ),
                LinkStateKind::Unreachable => (
                    dev.name.clone(),
                    None,
                    Some(words::UNREACHABLE_SHORT.to_owned()),
                ),
                LinkStateKind::NotSharing => (
                    dev.name.clone(),
                    None,
                    Some(words::NOT_SHARING_SHORT.to_owned()),
                ),
                LinkStateKind::NotAllowed => (
                    dev.name.clone(),
                    None,
                    Some(words::NOT_ALLOWED_SHORT.to_owned()),
                ),
                LinkStateKind::Removed => (
                    dev.name.clone(),
                    None,
                    Some(words::REMOVED_SHORT.to_owned()),
                ),
                LinkStateKind::Newer => {
                    (dev.name.clone(), None, Some(words::NEWER_SHORT.to_owned()))
                }
                LinkStateKind::Older => {
                    (dev.name.clone(), None, Some(words::OLDER_SHORT.to_owned()))
                }
            };

            let mut entry = ModelOptionEntry::plain(ModelOptionDto {
                reference: computer_model_ref(pid),
                label,
                source: "computer".into(),
                context_length,
            });
            entry.device_id = Some(dev.id.clone());
            entry.computer_name = Some(dev.name.clone());
            entry.disabled_reason = disabled_reason;
            out.push(entry);
        }
        out
    }

    /// Returns `{ name, route }` for the chat header chip when `provider_id` belongs to a paired
    /// computer (CN1.8b).
    pub fn chat_computer_mark(&self, provider_id: i64) -> Option<ChatComputerMarkDto> {
        let devices = self.devices_fast.lock().unwrap_or_else(|e| e.into_inner());
        let dev = devices
            .iter()
            .find(|d| d.provider_id == Some(provider_id))?;
        let route = DeviceId::from_hex(&dev.id)
            .ok()
            .and_then(|id| {
                self.snapshots_fast
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&id)
                    .and_then(|s| s.route)
            })
            .unwrap_or(connect::route::Route::Lan);
        Some(ChatComputerMarkDto {
            name: dev.name.clone(),
            route: route.as_str().to_owned(),
        })
    }

    /// Queries and clears any host-side cut-off cause (`ModelChanged` or `StoppedThere`) recorded
    /// by the tunnel for `provider_id` during the turn that just ended (CN1.8c).
    pub async fn take_cutoff_cause(&self, provider_id: i64) -> Option<(String, CutOffCause)> {
        let inner = self.inner.lock().await;
        let dev = inner
            .devices
            .iter()
            .find(|d| d.provider_id == Some(provider_id))?;
        let peer = DeviceId::from_hex(&dev.id).ok()?;
        let cause = inner.tunnels.get(&peer)?.take_cutoff_cause()?;
        Some((dev.name.clone(), cause))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::share::proxy::{Counters, Deps, ModelSource, Upstream};
    use connect::discovery::{FakeAnnouncer, blinded_instance_name, epoch_for};
    use connect::identity::DeviceKey;
    use store::SecretStore as _;

    struct IdleModel;

    #[async_trait::async_trait]
    impl ModelSource for IdleModel {
        async fn current(&self) -> Upstream {
            Upstream::NotLoaded
        }
    }

    #[derive(Debug, Default)]
    struct TestAwake;

    impl awake::AwakeBackend for TestAwake {
        fn set_awake(&self, _awake: bool) {}
    }

    fn make_test_state(
        store: store::Store,
        secrets: Arc<dyn store::SecretStore>,
        announcer: Option<Arc<dyn Announcer>>,
    ) -> (Arc<ConnectState>, Arc<NoopSink>) {
        let busy = Arc::new(BusyCounter::default());
        let peer_shared = PeerShared::new(Deps {
            model: Arc::new(IdleModel),
            store: store.clone(),
            busy: Arc::clone(&busy),
            counters: Arc::new(Counters::default()),
            pictures: crate::attachments::tests::test_worker("convert"),
        })
        .unwrap();
        let sink = Arc::new(NoopSink::default());
        let state = ConnectState::new_with(
            store,
            secrets,
            peer_shared,
            busy,
            "0.6.0".into(),
            BindPolicy::LoopbackOnly,
            announcer,
            PairLimits::default(),
            LinkTimes::default(),
            Arc::clone(&sink) as Arc<dyn ConnectSink>,
            AwakeController::new(Box::new(TestAwake)),
        );
        (state, sink)
    }

    #[tokio::test]
    async fn with_sharing_off_nothing_listens_on_the_network() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets = Arc::new(store::MemorySecretStore::new());
        let (state, _) = make_test_state(store, Arc::clone(&secrets) as _, None);
        state.start_saved().await;

        assert!(!state.has_running_node().await);
        // Device key was never even created or read from keychain while Connect stayed idle.
        assert!(secrets.get(settings::DEVICE_KEY_SECRET).unwrap().is_none());
        state.shutdown().await;
    }

    #[tokio::test]
    async fn the_stored_pair_keys_reach_the_announcer_and_the_lookup() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let fake = Arc::new(FakeAnnouncer::new());
        let (state, _) = make_test_state(
            store.clone(),
            Arc::clone(&secrets),
            Some(Arc::clone(&fake) as Arc<dyn Announcer>),
        );

        let peer = DeviceKey::generate().device_id();
        let pair_key = PairKey::from_bytes([0xAB; 32]);
        let mut dev = save_pairing_safely(
            &store,
            Arc::clone(&secrets),
            peer,
            "MacBook Air",
            pair_key.clone(),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap();
        // Allow both directions so the device is both announced and looked up.
        dev.can_use_mine = true;
        save_devices(&store, &[dev]).await.unwrap();

        state.start_saved().await;
        let _ = state.set_sharing(true).await.unwrap();

        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let expected_name = blinded_instance_name(&pair_key, epoch_for(now_unix));
        assert!(
            fake.is_active(&expected_name),
            "expected blinded announcement {expected_name}, got {:?}",
            fake.active_records()
        );
        {
            let inner = state.inner.lock().await;
            let node = inner.node.as_ref().unwrap();
            assert!(node.blinded_lookup().tracked_peers().contains(&peer));
        }

        // Removing the device unregisters its announcement and removes it from BlindedLookup.
        let _ = state.remove_device(&peer.to_hex()).await.unwrap();
        assert!(!fake.is_active(&expected_name));
        {
            let inner = state.inner.lock().await;
            let node = inner.node.as_ref().unwrap();
            assert!(!node.blinded_lookup().tracked_peers().contains(&peer));
        }

        state.shutdown().await;
    }

    #[tokio::test]
    async fn sharing_stops_after_the_auto_stop_time_and_is_audited() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let (state, sink) = make_test_state(store.clone(), secrets, None);
        state.start_saved().await;

        let _ = state
            .set_options(ConnectOptionsPatch {
                allow_remote_load: None,
                auto_stop_minutes: Some(60),
                keep_awake: None,
            })
            .await
            .unwrap();
        let _ = state.set_sharing(true).await.unwrap();
        let started = *state.last_peer_activity.lock().unwrap();

        // At 59 minutes, sharing is still on.
        state
            .housekeep_tick(started + Duration::from_secs(59 * 60))
            .await;
        assert!(state.status_dto().await.sharing);

        // At 60 minutes, sharing switches off, writes an audit row, and emits a notice.
        state
            .housekeep_tick(started + Duration::from_secs(60 * 60))
            .await;
        assert!(!state.status_dto().await.sharing);
        assert!(
            sink.notices
                .lock()
                .unwrap()
                .iter()
                .any(|m| m == words::AUTO_STOPPED_NOTICE)
        );
        let rows = store
            .list_audit(store::AuditQuery {
                server: Some(crate::share::proxy::AUDIT_SERVER_PEERS.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert!(rows.iter().any(|r| r.tool == "auto_stop"));

        state.shutdown().await;
    }

    #[tokio::test]
    async fn auto_stop_never_means_never() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let (state, _) = make_test_state(store, secrets, None);
        state.start_saved().await;

        let _ = state
            .set_options(ConnectOptionsPatch {
                allow_remote_load: None,
                auto_stop_minutes: Some(0),
                keep_awake: None,
            })
            .await
            .unwrap();
        let _ = state.set_sharing(true).await.unwrap();
        let started = *state.last_peer_activity.lock().unwrap();

        state
            .housekeep_tick(started + Duration::from_secs(365 * 24 * 60 * 60))
            .await;
        assert!(state.status_dto().await.sharing);
        state.shutdown().await;
    }

    #[tokio::test]
    async fn connect_stops_at_quit_within_two_seconds() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let fake = Arc::new(FakeAnnouncer::new());
        let (state, _) = make_test_state(
            store,
            secrets,
            Some(Arc::clone(&fake) as Arc<dyn Announcer>),
        );
        state.start_saved().await;
        let _ = state.set_sharing(true).await.unwrap();
        let _ = state.open_pair_window().await.unwrap();
        assert!(!fake.active_records().is_empty());

        let t0 = Instant::now();
        state.shutdown().await;
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "shutdown took {:?}",
            t0.elapsed()
        );
        assert!(fake.active_records().is_empty());
        assert!(!state.has_running_node().await);
    }

    #[test]
    fn a_relay_start_is_noted_once_and_relay_off_notes_nothing() {
        let mut recorded = Vec::new();
        note_relay_contact_with(&RelayChoice::off(), |url| recorded.push(url.to_owned()));
        assert!(recorded.is_empty(), "relay off must note nothing");

        let n0 = RelayChoice::n0(connect::relay::N0Region::Euc1);
        note_relay_contact_with(&n0, |url| recorded.push(url.to_owned()));
        assert_eq!(recorded, vec!["https://euc1-1.relay.n0.iroh.link"]);

        let own = RelayChoice::own("https://relay.example.com:8443/").unwrap();
        recorded.clear();
        note_relay_contact_with(&own, |url| recorded.push(url.to_owned()));
        assert_eq!(recorded, vec!["https://relay.example.com:8443"]);
    }

    #[test]
    fn the_n0_region_hosts_match_architecture_13_6() {
        let arch =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../ARCHITECTURE.md"))
                .expect("ARCHITECTURE.md");
        let row = arch
            .lines()
            .find(|line| line.starts_with("| My computers relay"))
            .expect("ARCHITECTURE.md 13.6 must have a 'My computers relay' row");
        for &region in connect::relay::N0Region::ALL {
            assert!(
                row.contains(region.hostname()),
                "ARCHITECTURE.md 13.6 My computers relay row must name {}",
                region.hostname()
            );
        }
    }

    #[tokio::test]
    async fn a_peer_relay_is_offered_never_adopted_silently() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let (state, _) = make_test_state(store.clone(), Arc::clone(&secrets), None);

        let peer = DeviceKey::generate().device_id();
        let _ = save_pairing_safely(
            &store,
            Arc::clone(&secrets),
            peer,
            "Gaming PC",
            PairKey::from_bytes([0x11; 32]),
            PairRole::Guest,
            &[],
        )
        .await
        .unwrap();
        state.start_saved().await;

        // Peer advertises its n0 EU relay in Status; we remember it on the device row,
        // NEVER adopting it into our own settings.relay (which stays Off).
        state
            .remember_peer_status(peer, &[], Some("https://euc1-1.relay.n0.iroh.link"))
            .await;

        let st = state.status_dto().await;
        assert_eq!(st.relay.kind, dto::ConnectRelayKindDto::Off);
        assert_eq!(st.devices.len(), 1);
        assert_eq!(
            st.devices[0].relay.as_deref(),
            Some("https://euc1-1.relay.n0.iroh.link")
        );

        // An invalid peer relay (plain http) is ignored cleanly.
        state
            .remember_peer_status(peer, &[], Some("http://evil.example.com"))
            .await;
        let st2 = state.status_dto().await;
        assert_eq!(st2.devices[0].relay, None);

        state.shutdown().await;
    }

    #[tokio::test]
    async fn arguments_over_their_limits_are_refused_and_relay_needed_never_starts_node() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let (state, _) = make_test_state(store, secrets, None);
        state.start_saved().await;

        // 312 characters (> QR_TEXT_MAX = 311) is refused as bad_request.
        let over = "A".repeat(connect::limits::QR_TEXT_MAX + 1);
        assert!(state.pair_with_qr(&over).await.is_err());

        // A valid QR with a relay while our relay is Off returns RelayNeeded WITHOUT starting a node!
        let host_id = DeviceKey::generate().device_id();
        let qr = connect::payload::QrPayload::new_with_relay(
            host_id,
            [3u8; 16],
            u32::MAX - 1000,
            vec![],
            Some("https://euc1-1.relay.n0.iroh.link".into()),
        )
        .encode();
        assert!(qr.len() <= connect::limits::QR_TEXT_MAX);
        let res = state.pair_with_qr(&qr).await.unwrap();
        assert!(!res.ok);
        assert_eq!(res.reason, Some(ConnectPairReasonDto::RelayNeeded));
        assert_eq!(
            res.relay.as_deref(),
            Some("https://euc1-1.relay.n0.iroh.link")
        );
        assert!(
            !state.has_running_node().await,
            "returning relay_needed must not start a QUIC endpoint"
        );

        // set_relay rejects http://, missing n0 region, and accepts valid own/n0/off while keeping choice saved.
        assert!(
            state
                .set_relay("own", None, Some("http://bad.example.com"))
                .await
                .is_err()
        );
        assert!(state.set_relay("n0", None, None).await.is_err());
        let st_n0 = state.set_relay("n0", Some("euc1"), None).await.unwrap();
        assert_eq!(st_n0.relay.kind, dto::ConnectRelayKindDto::N0);
        assert_eq!(st_n0.relay.region, Some(dto::ConnectRelayRegionDto::Euc1));
        assert!(st_n0.relay_notice_seen);
        assert_eq!(st_n0.this_id.as_deref().map(str::len), Some(64));
        // Still no running node while sharing is off!
        assert!(!state.has_running_node().await);

        let st_off = state.set_relay("off", None, None).await.unwrap();
        assert_eq!(st_off.relay.kind, dto::ConnectRelayKindDto::Off);
        state.shutdown().await;
    }

    #[tokio::test]
    async fn status_dto_clears_public_profile_when_peer_connected() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let (state, _sink) = make_test_state(store.clone(), secrets, None);
        let peer_id = DeviceKey::generate().device_id();
        let dev = StoredDevice {
            id: peer_id.to_hex(),
            name: "MacBook Air".into(),
            paired_at: "2026-12-24T00:00:00Z".into(),
            can_use_mine: true,
            i_use_theirs: true,
            lend_memory: false,
            borrow_memory: false,
            last_addrs: Vec::new(),
            tunnel_port: None,
            provider_id: None,
            relay: None,
        };
        save_devices(&store, std::slice::from_ref(&dev))
            .await
            .unwrap();
        {
            let mut inner = state.inner.lock().await;
            inner.settings.sharing = true;
            inner.devices = vec![dev];
        }
        state
            .platform
            .on_sharing_changed_with_profile(true, Instant::now(), true);
        let blocked = state.status_dto().await;
        assert_eq!(blocked.state, dto::ConnectStateKindDto::Blocked);
        assert_eq!(
            blocked.blocked_reason,
            Some(dto::ConnectBlockedReasonDto::PublicProfile)
        );

        {
            let mut snaps = state.snapshots_fast.lock().unwrap();
            snaps.insert(
                peer_id,
                connect::link::LinkSnapshot {
                    state: connect::link::LinkStateKind::Connected,
                    route: Some(connect::route::Route::Lan),
                    ..Default::default()
                },
            );
        }
        let ready = state.status_dto().await;
        assert_eq!(ready.state, dto::ConnectStateKindDto::Ready);
        assert_eq!(ready.blocked_reason, None);
        state.shutdown().await;
    }

    #[tokio::test]
    async fn active_split_model_memory_prevents_idle_node_close_and_cleans_up() {
        assert!(!should_close_idle_node(false, false, false, true));
        assert!(!should_close_idle_node(true, false, false, false));
        assert!(!should_close_idle_node(false, true, false, false));
        assert!(!should_close_idle_node(false, false, true, false));
        assert!(should_close_idle_node(false, false, false, false));

        let store = store::Store::open_in_memory().unwrap();
        let secrets: Arc<dyn store::SecretStore> = Arc::new(store::MemorySecretStore::new());
        let (state, _) = make_test_state(store, secrets, None);
        state.start_saved().await;
        assert!(!state.has_active_memory().await);
        state.stop_all_lending().await;
        state.stop_borrowing(None).await;
        state.shutdown().await;
    }
}

fn should_close_idle_node(
    sharing: bool,
    has_window: bool,
    active_sessions: bool,
    active_memory: bool,
) -> bool {
    !sharing && !has_window && !active_sessions && !active_memory
}
