//! Model split across two paired computers (CN4): lending this computer's spare graphics memory
//! to a paired computer, and borrowing a paired computer's memory for a big local model.
//!
//! - Lending ([`AppRpcHost`]): `crates/connect`'s RPC door asks [`AppRpcHost::admit`] for every
//!   borrower. It is refused unless Connect sharing is on, the borrower may use this computer
//!   (`canUseMine`) and lending is on for it (`lendMemory`), and no model is loaded here. The
//!   memory helper (`ggml-rpc-server`) only ever listens on `127.0.0.1`; the door carries its
//!   streams inside the paired, encrypted QUIC connection, on the home network only.
//! - Borrowing ([`ConnectState::borrow_memory`]): when a local chat model loads and a
//!   paired computer has `borrowMemory` on, the RPC tunnel is opened (LAN only, no relay) and
//!   `llama-server` gets `--rpc 127.0.0.1:<tunnel port>`. Any failure loads the model on this
//!   computer alone.
//!
//! Audit rows (`my-computers`, tool `lend-memory`) record seconds and bytes only.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::{Duration, Instant};

use connect::identity::{DeviceId, StoredDevice};
use connect::media::MediaHost;
use connect::rpc::{RpcError, RpcGrant, RpcHost, RpcReport, RpcTunnel, codes};
use futures_util::future::BoxFuture;
use tauri::Manager;

use super::ConnectState;

/// Disk budget for the helper's weight cache (OD-11l).
pub const RPC_CACHE_CAP_BYTES: u64 = connect::limits::RPC_DEFAULT_CACHE_BYTES;

/// The cache root under the app's local data folder (`<root>/rpc` holds the tensors).
pub const RPC_CACHE_ROOT_DIR: &str = "connect-rpc";

/// Headroom reserved on each computer when computing an auto-balanced split (1 GiB).
const SPLIT_HEADROOM_BYTES: u64 = 1024 * 1024 * 1024;

/// Even split weight allocation derived from free memory on both computers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitAllocation {
    pub local_weight: u32,
    pub remote_weight: u32,
    pub local_percent: u8,
    pub remote_percent: u8,
    pub local_free_bytes: Option<u64>,
    pub remote_free_bytes: Option<u64>,
}

/// Why borrowing a paired computer's memory fell back to loading locally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitFallbackReason {
    Unreachable,
    ModelLoaded,
    NotAllowed,
    NotSharing,
    EngineMismatch,
    Busy,
    Failed,
}

/// Active borrowed RPC tunnel details used to balance model layers.
#[derive(Debug, Clone)]
pub struct BorrowedMemory {
    pub port: u16,
    pub peer_name: String,
    pub remote_free_bytes: Option<u64>,
}

/// Outcome of attempting to borrow a paired computer's memory before a model load.
#[derive(Debug, Clone)]
pub enum BorrowOutcome {
    Disabled,
    Connected(BorrowedMemory),
    Fallback {
        peer_name: String,
        reason: SplitFallbackReason,
    },
}

fn usable_for_split(bytes: u64) -> u64 {
    if bytes > SPLIT_HEADROOM_BYTES + SPLIT_HEADROOM_BYTES / 2 {
        bytes - SPLIT_HEADROOM_BYTES
    } else {
        bytes * 3 / 4
    }
}

/// Computes an even, headroom-aware `--tensor-split` percentage pair from free memory on both
/// computers. Clamps to `15..=85` when both readings are known so neither side is starved, and
/// falls back to `50 / 50` when either side cannot report free memory.
pub fn compute_even_split(
    local_free_bytes: Option<u64>,
    remote_free_bytes: Option<u64>,
) -> SplitAllocation {
    let local_percent = match (local_free_bytes, remote_free_bytes) {
        (Some(l), Some(r)) => {
            let ul = usable_for_split(l);
            let ur = usable_for_split(r);
            if ul > 0 && ur > 0 {
                let total = u128::from(ul) + u128::from(ur);
                let raw = ((u128::from(ul) * 100 + total / 2) / total) as u8;
                raw.clamp(15, 85)
            } else {
                50
            }
        }
        _ => 50,
    };
    let remote_percent = 100 - local_percent;
    SplitAllocation {
        local_weight: u32::from(local_percent),
        remote_weight: u32::from(remote_percent),
        local_percent,
        remote_percent,
        local_free_bytes,
        remote_free_bytes,
    }
}

/// Estimates free memory bytes for a backend/device probe result, handling unified Metal memory
/// and drivers that report `free_mib == 0`.
pub(crate) fn estimate_device_free_bytes(
    kind: runtime::BackendKind,
    device: Option<&runtime::Device>,
) -> Option<u64> {
    if let Some(d) = device {
        if d.free_mib > 0 {
            return Some(d.free_mib.saturating_mul(1024 * 1024));
        }
        if kind == runtime::BackendKind::Metal
            && let Some(sys) = models::hardware::system_memory()
        {
            return Some(sys.available_bytes * 3 / 4);
        }
        if d.total_mib > 0 {
            return Some(d.total_mib.saturating_mul(1024 * 1024) * 3 / 4);
        }
    } else if kind == runtime::BackendKind::Metal
        && let Some(sys) = models::hardware::system_memory()
    {
        return Some(sys.available_bytes * 3 / 4);
    }
    models::hardware::system_memory().map(|m| m.available_bytes)
}

/// Non-blocking estimate of this computer's free memory from cached backend probes only.
/// Picks the device a model would run on (preferring GPU over CPU), falling back to available
/// system memory when no probes have run yet.
pub(crate) fn estimate_local_free_bytes_from_probes(
    probed: Option<&[(runtime::Backend, runtime::ProbeResult)]>,
) -> Option<u64> {
    if let Some(found) = probed {
        let mut usable: Vec<_> = found
            .iter()
            .filter(|(_, probe)| probe.is_usable())
            .collect();
        usable.sort_by_key(|(backend, _)| backend.kind == runtime::BackendKind::Cpu);
        if let Some((backend, probe)) = usable.into_iter().next() {
            return estimate_device_free_bytes(backend.kind, runtime::pick_device(&probe.devices));
        }
    }
    models::hardware::system_memory().map(|m| m.available_bytes)
}

fn fallback_reason_from_rpc_error(err: &RpcError) -> SplitFallbackReason {
    match err {
        RpcError::UpdateBoth => SplitFallbackReason::EngineMismatch,
        RpcError::NotOnHomeNetwork | RpcError::Lost | RpcError::Closed(_) => {
            SplitFallbackReason::Unreachable
        }
        RpcError::Refused(code) => match code.as_str() {
            codes::MODEL_LOADED => SplitFallbackReason::ModelLoaded,
            codes::NOT_ALLOWED => SplitFallbackReason::NotAllowed,
            codes::NOT_SHARING => SplitFallbackReason::NotSharing,
            codes::ENGINE_MISMATCH => SplitFallbackReason::EngineMismatch,
            codes::BUSY => SplitFallbackReason::Busy,
            codes::NOT_ON_HOME_NETWORK => SplitFallbackReason::Unreachable,
            _ => SplitFallbackReason::Failed,
        },
        RpcError::Listen(_) => SplitFallbackReason::Failed,
    }
}

/// The hosts handed to every Connect node this app starts (none in unit tests).
#[derive(Default, Clone)]
pub(crate) struct DoorHosts {
    pub rpc: Option<Arc<dyn RpcHost>>,
    pub media: Option<Arc<dyn MediaHost>>,
}

/// One running memory helper lent to a paired computer.
struct Lend {
    server: runtime::RpcServer,
    started: Instant,
    free_bytes: Option<u64>,
}

/// How often each paired computer asked for this computer's memory. A connection that ended takes
/// the helper down only when that computer has not asked again since.
#[derive(Default)]
struct Asks(StdMutex<HashMap<DeviceId, u64>>);

impl Asks {
    fn begin(&self, peer: DeviceId) -> u64 {
        let mut asks = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let count = asks.entry(peer).or_default();
        *count += 1;
        *count
    }

    fn latest(&self, peer: &DeviceId) -> u64 {
        let asks = self.0.lock().unwrap_or_else(|e| e.into_inner());
        asks.get(peer).copied().unwrap_or_default()
    }

    /// Takes what is lent to `peer` out of `lent`, unless `peer` asked again after `ask`.
    fn take_if_latest<T>(
        &self,
        lent: &mut HashMap<DeviceId, T>,
        peer: &DeviceId,
        ask: u64,
    ) -> Option<T> {
        (self.latest(peer) == ask)
            .then(|| lent.remove(peer))
            .flatten()
    }
}

/// The tunnel this computer borrows memory through.
struct Borrow {
    peer: DeviceId,
    tunnel: Arc<RpcTunnel>,
}

/// CN4 state kept on [`ConnectState`].
#[derive(Default)]
pub(crate) struct MemoryState {
    lending: tokio::sync::Mutex<HashMap<DeviceId, Lend>>,
    /// How many helpers `lending` holds, readable without waiting for it.
    lent: AtomicUsize,
    asks: Asks,
    borrowed: tokio::sync::Mutex<Option<Borrow>>,
    pub(crate) hosts: StdMutex<DoorHosts>,
}

impl std::fmt::Debug for MemoryState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryState").finish_non_exhaustive()
    }
}

/// Whether `device` may borrow this computer's memory right now. `Err` carries a
/// `connect::rpc::codes` value.
pub fn lend_decision(
    sharing: bool,
    device: Option<&StoredDevice>,
    model_loaded_here: bool,
) -> Result<(), &'static str> {
    if !sharing {
        return Err(codes::NOT_SHARING);
    }
    match device {
        Some(d) if d.can_use_mine && d.lend_memory => {}
        _ => return Err(codes::NOT_ALLOWED),
    }
    if model_loaded_here {
        return Err(codes::MODEL_LOADED);
    }
    Ok(())
}

/// The paired computer whose memory a load here may borrow: the first with `borrowMemory` on.
pub fn borrow_target(devices: &[StoredDevice]) -> Option<&StoredDevice> {
    devices.iter().find(|d| d.borrow_memory)
}

/// What this computer lends: one device, the helper that serves it and its free bytes.
#[derive(Debug)]
struct LendingBackend {
    lent: runtime::Candidate,
    helper: PathBuf,
    free_bytes: Option<u64>,
}

/// Picks the backend that lends best: usable, has the memory helper next to it, a graphics
/// backend before the CPU one. On a graphics backend it lends the device a model would run on
/// here, which is not always the one with the most free memory: an integrated GPU can report
/// more shared memory than the card has.
fn pick_lending_backend(
    found: &[(runtime::Backend, runtime::ProbeResult)],
) -> Option<LendingBackend> {
    let mut usable: Vec<_> = found
        .iter()
        .filter(|(_, probe)| probe.is_usable())
        .filter_map(|(backend, probe)| {
            runtime::rpc_server_path(backend).map(|path| (backend, path, probe))
        })
        .collect();
    usable.sort_by_key(|(backend, _, _)| backend.kind == runtime::BackendKind::Cpu);
    usable.into_iter().next().map(|(backend, helper, probe)| {
        let chosen = (backend.kind != runtime::BackendKind::Cpu)
            .then(|| runtime::pick_device(&probe.devices))
            .flatten();
        let (device, hip_visible_devices) = chosen
            .map(|d| crate::runtime_manager::launch_device(backend.kind, d))
            .map_or((None, None), |(name, hip)| (Some(name), hip));
        LendingBackend {
            lent: runtime::Candidate {
                backend: backend.clone(),
                device,
                hip_visible_devices,
            },
            helper,
            free_bytes: estimate_device_free_bytes(backend.kind, chosen),
        }
    })
}

fn model_loaded_here(app: &tauri::AppHandle) -> bool {
    app.try_state::<crate::state::AppState>().is_some_and(|st| {
        !matches!(
            st.runtime.status().state,
            crate::dto::RuntimeStateDto::Stopped | crate::dto::RuntimeStateDto::Failed
        )
    })
}

/// The helper's cache root inside the app's own folder.
pub fn rpc_cache_root(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join(RPC_CACHE_ROOT_DIR))
}

/// The app's side of the RPC door.
pub(crate) struct AppRpcHost {
    app: tauri::AppHandle,
    connect: Weak<ConnectState>,
    engine: String,
}

impl std::fmt::Debug for AppRpcHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppRpcHost")
            .field("engine", &self.engine)
            .finish_non_exhaustive()
    }
}

impl AppRpcHost {
    pub(crate) fn new(app: tauri::AppHandle, connect: Weak<ConnectState>) -> Self {
        Self {
            app,
            connect,
            engine: engine_tag().to_owned(),
        }
    }

    async fn admit_inner(&self, peer: DeviceId) -> Result<RpcGrant, String> {
        let connect = self
            .connect
            .upgrade()
            .ok_or_else(|| codes::FAILED.to_owned())?;
        // First, before anything waits: `ended` for this computer's last connection may still have
        // a task on its way that stops the helper.
        let ask = connect.memory.asks.begin(peer);
        let granted = self.lend_to(&connect, peer).await;
        match granted {
            Ok(_) => connect.note_peer_activity(),
            // That task leaves the helper to this ask, which lends nothing.
            Err(_) => connect.stop_lending_unless_asked_again(&peer, ask).await,
        }
        granted
    }

    async fn lend_to(&self, connect: &ConnectState, peer: DeviceId) -> Result<RpcGrant, String> {
        let mut lending = connect.memory.lending.lock().await;
        // Decided with the lock held: whoever switches sharing or lending off stops the helpers
        // afterwards, and waits here for one that is starting.
        let sharing = connect.inner.lock().await.settings.sharing;
        let device = connect.device_snapshot(&peer);
        lend_decision(sharing, device.as_ref(), model_loaded_here(&self.app))
            .map_err(str::to_owned)?;

        if let Some(lend) = lending.get_mut(&peer) {
            if lend.server.is_running() {
                return Ok(RpcGrant {
                    port: lend.server.port(),
                    free_bytes: lend.free_bytes,
                });
            }
            lending.remove(&peer);
            connect.lending_changed(lending.len());
        }
        // Only the helper's first device is lent, to one borrower at a time.
        if !lending.is_empty() {
            return Err(codes::BUSY.to_owned());
        }
        let st = self
            .app
            .try_state::<crate::state::AppState>()
            .ok_or_else(|| codes::FAILED.to_owned())?;
        let found = st.runtime.backends(false).await;
        let LendingBackend {
            lent,
            helper,
            free_bytes,
        } = pick_lending_backend(&found).ok_or_else(|| codes::FAILED.to_owned())?;
        let root = rpc_cache_root(&self.app).ok_or_else(|| codes::FAILED.to_owned())?;
        let _ = runtime::trim_rpc_cache(&runtime::rpc_cache_dir(&root), RPC_CACHE_CAP_BYTES);
        let port = runtime::free_loopback_port().map_err(|_| codes::FAILED.to_owned())?;
        let server =
            runtime::RpcServer::start_on(&lent, &helper, port, &root, runtime::RPC_READY_TIMEOUT)
                .await
                .map_err(|e| {
                    tracing::warn!("memory helper did not start: {e}");
                    codes::FAILED.to_owned()
                })?;
        lending.insert(
            peer,
            Lend {
                server,
                started: Instant::now(),
                free_bytes,
            },
        );
        connect.lending_changed(lending.len());
        Ok(RpcGrant { port, free_bytes })
    }
}

impl RpcHost for AppRpcHost {
    fn engine(&self) -> &str {
        &self.engine
    }

    fn admit(&self, peer: DeviceId) -> BoxFuture<'_, Result<RpcGrant, String>> {
        Box::pin(self.admit_inner(peer))
    }

    fn ended(&self, report: RpcReport) {
        let Some(connect) = self.connect.upgrade() else {
            return;
        };
        connect.note_peer_activity();
        // Read now: the door tells of an end before this computer's next ask.
        let ask = connect.memory.asks.latest(&report.peer);
        let root = rpc_cache_root(&self.app);
        tauri::async_runtime::spawn(async move {
            connect
                .stop_lending_unless_asked_again(&report.peer, ask)
                .await;
            if let Some(root) = root {
                let _ =
                    runtime::trim_rpc_cache(&runtime::rpc_cache_dir(&root), RPC_CACHE_CAP_BYTES);
            }
            let name = connect
                .device_snapshot(&report.peer)
                .map(|d| d.name)
                .unwrap_or_default();
            super::audit::record_lend_memory(&connect.store, &report, &name).await;
        });
    }
}

/// This build's pinned llama.cpp tag, which both computers must share.
pub fn engine_tag() -> &'static str {
    runtime::llama::lock::embedded().llama_cpp.tag.as_str()
}

impl ConnectState {
    /// Whether sharing is on, without waiting on the state lock (the bridge's copy).
    pub(crate) fn sharing_fast(&self) -> bool {
        use connect::link::HostLinkCallbacks as _;
        self.bridge.is_sharing()
    }

    /// The stored device `peer`, if paired.
    pub(crate) fn device_snapshot(&self, peer: &DeviceId) -> Option<StoredDevice> {
        let hex = peer.to_hex();
        self.devices_fast
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|d| d.id == hex)
            .cloned()
    }

    /// Records that `lent` memory helpers run now; lending counts as use of this computer.
    pub(super) fn lending_changed(&self, lent: usize) {
        self.memory.lent.store(lent, Ordering::SeqCst);
        self.refresh_awake();
    }

    /// Paired computers this computer's memory is lent to, without waiting for a helper that is
    /// starting or stopping.
    pub(crate) fn lent_now(&self) -> usize {
        self.memory.lent.load(Ordering::SeqCst)
    }

    async fn end_lend(&self, lend: Lend) {
        // The lending itself was use up to now.
        self.note_peer_activity();
        tracing::info!(
            seconds = lend.started.elapsed().as_secs(),
            "stopped lending memory"
        );
        lend.server.stop().await;
    }

    /// The running node, to close the connections memory was lent through. Never from
    /// [`AppRpcHost::ended`]: the door calls that with its own lock held.
    async fn lending_node(&self) -> Option<Arc<connect::ConnectNode>> {
        self.inner.lock().await.node.clone()
    }

    /// Stops the memory helper lent to `peer`, if one runs, and closes its connection, so that
    /// computer does not keep a tunnel that leads nowhere.
    pub(crate) async fn stop_lending(&self, peer: &DeviceId) {
        let lend = {
            let mut lending = self.memory.lending.lock().await;
            let lend = lending.remove(peer);
            self.lending_changed(lending.len());
            lend
        };
        if let Some(node) = self.lending_node().await {
            node.rpc_door().close_peer(peer);
        }
        if let Some(lend) = lend {
            self.end_lend(lend).await;
        }
    }

    /// Stops the helper of a connection that ended, unless `peer` asked for the memory again
    /// after `ask`.
    async fn stop_lending_unless_asked_again(&self, peer: &DeviceId, ask: u64) {
        let lend = {
            let mut lending = self.memory.lending.lock().await;
            let lend = self.memory.asks.take_if_latest(&mut lending, peer, ask);
            self.lending_changed(lending.len());
            lend
        };
        if let Some(lend) = lend {
            self.end_lend(lend).await;
        }
    }

    /// Stops every memory helper currently lent to paired computers and closes their connections.
    pub(crate) async fn stop_all_lending(&self) {
        let active: Vec<_> = {
            let mut lending = self.memory.lending.lock().await;
            let active = lending.drain().collect();
            self.lending_changed(0);
            active
        };
        if let Some(node) = self.lending_node().await {
            node.rpc_door().close_all_peers();
        }
        for (_peer, lend) in active {
            self.end_lend(lend).await;
        }
    }

    /// Closes the tunnel borrowed from `peer` (or any, for `None`).
    pub(crate) async fn stop_borrowing(&self, peer: Option<&DeviceId>) {
        let mut borrowed = self.memory.borrowed.lock().await;
        if borrowed
            .as_ref()
            .is_some_and(|b| peer.is_none_or(|p| *p == b.peer))
            && let Some(b) = borrowed.take()
        {
            b.tunnel.close();
        }
    }

    /// True when this computer is currently borrowing or lending GPU memory.
    pub(crate) async fn has_active_memory(&self) -> bool {
        self.memory.borrowed.lock().await.is_some() || !self.memory.lending.lock().await.is_empty()
    }

    /// Forgets `tunnel` once it closed, unless a newer one replaced it.
    async fn forget_tunnel(&self, tunnel: &Arc<RpcTunnel>) {
        let mut borrowed = self.memory.borrowed.lock().await;
        if borrowed
            .as_ref()
            .is_some_and(|b| Arc::ptr_eq(&b.tunnel, tunnel))
        {
            *borrowed = None;
        }
    }

    /// Whether this computer is lending its memory now (for status and tests).
    pub async fn lending_count(&self) -> usize {
        self.memory.lending.lock().await.len()
    }

    /// Name of the paired computer currently selected for memory borrowing, if any.
    pub fn borrow_target_name(&self) -> Option<String> {
        let devices = self.devices_fast.lock().unwrap_or_else(|e| e.into_inner());
        borrow_target(&devices).map(|d| d.name.clone())
    }

    /// For a local chat model about to load: opens (or reuses) an RPC tunnel to the paired
    /// computer whose memory may be borrowed, returning its loopback port and reported free
    /// memory, or a typed fallback reason so the UI can explain why it loaded locally.
    pub async fn borrow_memory(self: &Arc<Self>) -> BorrowOutcome {
        let Some(device) = ({
            let devices = self.devices_fast.lock().unwrap_or_else(|e| e.into_inner());
            borrow_target(&devices).cloned()
        }) else {
            return BorrowOutcome::Disabled;
        };
        let Ok(peer) = DeviceId::from_hex(&device.id) else {
            return BorrowOutcome::Fallback {
                peer_name: device.name,
                reason: SplitFallbackReason::Failed,
            };
        };
        {
            let borrowed = self.memory.borrowed.lock().await;
            if let Some(b) = borrowed.as_ref()
                && b.peer == peer
                && b.tunnel.is_open()
            {
                return BorrowOutcome::Connected(BorrowedMemory {
                    port: b.tunnel.local_addr().port(),
                    peer_name: device.name,
                    remote_free_bytes: b.tunnel.free_bytes(),
                });
            }
        }
        self.stop_borrowing(None).await;
        let Ok(node) = self.ensure_node().await else {
            return BorrowOutcome::Fallback {
                peer_name: device.name,
                reason: SplitFallbackReason::Failed,
            };
        };
        let mut addrs = device.parsed_addrs();
        for a in node.blinded_lookup().resolved_addrs(&peer) {
            if !addrs.contains(&a) {
                addrs.insert(0, a);
            }
        }
        let timeout = Duration::from_secs(connect::limits::RPC_HELLO_TIMEOUT_SECS);
        super::note_peer_contact(&addrs);
        // No relay: a split model runs on the home network only.
        let conn = match connect::link::dial(
            node.endpoint(),
            peer,
            &addrs,
            None,
            connect::limits::ALPN_RPC,
            timeout,
        )
        .await
        {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("could not reach {} to borrow memory: {e}", device.name);
                return BorrowOutcome::Fallback {
                    peer_name: device.name,
                    reason: SplitFallbackReason::Unreachable,
                };
            }
        };
        let tunnel = match RpcTunnel::open(conn, engine_tag(), timeout).await {
            Ok(t) => Arc::new(t),
            Err(e) => {
                tracing::warn!("{} did not lend its memory: {e}", device.name);
                return BorrowOutcome::Fallback {
                    peer_name: device.name,
                    reason: fallback_reason_from_rpc_error(&e),
                };
            }
        };
        let port = tunnel.local_addr().port();
        let remote_free_bytes = tunnel.free_bytes();
        *self.memory.borrowed.lock().await = Some(Borrow {
            peer,
            tunnel: Arc::clone(&tunnel),
        });
        // When the helper goes away, forget the tunnel so the next load starts fresh.
        let weak = Arc::downgrade(self);
        tauri::async_runtime::spawn(async move {
            tunnel.closed().await;
            if let Some(state) = weak.upgrade() {
                state.forget_tunnel(&tunnel).await;
            }
        });
        BorrowOutcome::Connected(BorrowedMemory {
            port,
            peer_name: device.name,
            remote_free_bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn device(can_use_mine: bool, lend: bool, borrow: bool) -> StoredDevice {
        StoredDevice {
            id: "a".repeat(64),
            name: "Desk PC".into(),
            paired_at: "2026-12-15T00:00:00Z".into(),
            can_use_mine,
            i_use_theirs: false,
            lend_memory: lend,
            borrow_memory: borrow,
            last_addrs: Vec::new(),
            tunnel_port: None,
            provider_id: None,
            relay: None,
        }
    }

    #[test]
    fn lending_needs_sharing_both_switches_and_no_model_here() {
        let ok = device(true, true, false);
        assert_eq!(lend_decision(true, Some(&ok), false), Ok(()));
        assert_eq!(
            lend_decision(false, Some(&ok), false),
            Err(codes::NOT_SHARING)
        );
        assert_eq!(
            lend_decision(true, Some(&device(false, true, false)), false),
            Err(codes::NOT_ALLOWED)
        );
        assert_eq!(
            lend_decision(true, Some(&device(true, false, false)), false),
            Err(codes::NOT_ALLOWED)
        );
        assert_eq!(lend_decision(true, None, false), Err(codes::NOT_ALLOWED));
        assert_eq!(
            lend_decision(true, Some(&ok), true),
            Err(codes::MODEL_LOADED)
        );
    }

    #[test]
    fn a_connection_that_ended_leaves_a_helper_lent_again_alone() {
        let peer = DeviceId::from_bytes([1; 32]);
        let other = DeviceId::from_bytes([2; 32]);
        let asks = Asks::default();
        let mut lent = HashMap::from([(peer, "helper")]);

        // The connection of the first ask ends, and the computer asks again before the task that
        // stops the helper runs.
        let first = asks.begin(peer);
        assert_eq!(asks.latest(&peer), first);
        let second = asks.begin(peer);
        assert_eq!(asks.take_if_latest(&mut lent, &peer, first), None);
        assert!(lent.contains_key(&peer));

        // Another computer's asks do not count.
        asks.begin(other);
        assert_eq!(
            asks.take_if_latest(&mut lent, &peer, second),
            Some("helper")
        );
        assert!(lent.is_empty());
    }

    #[test]
    fn borrowing_uses_the_first_computer_with_the_switch_on() {
        let mut second = device(false, false, true);
        second.id = "b".repeat(64);
        let devices = vec![device(true, true, false), second];
        assert_eq!(
            borrow_target(&devices).map(|d| d.id.clone()),
            Some("b".repeat(64))
        );
        assert!(borrow_target(&devices[..1]).is_none());
    }

    #[test]
    fn compute_even_split_balances_free_memory_and_clamps_extremes() {
        let equal = compute_even_split(Some(12 * GIB), Some(12 * GIB));
        assert_eq!((equal.local_percent, equal.remote_percent), (50, 50));
        assert_eq!((equal.local_weight, equal.remote_weight), (50, 50));

        // 16 GiB vs 8 GiB -> usable 15 vs 7 -> 15/22 = 68% / 32%.
        let asym = compute_even_split(Some(16 * GIB), Some(8 * GIB));
        assert_eq!((asym.local_percent, asym.remote_percent), (68, 32));
        assert_eq!(asym.local_percent + asym.remote_percent, 100);

        // Extreme asymmetry clamps to 85/15 so neither machine is starved.
        let extreme_high = compute_even_split(Some(64 * GIB), Some(2 * GIB));
        assert_eq!(
            (extreme_high.local_percent, extreme_high.remote_percent),
            (85, 15)
        );
        let extreme_low = compute_even_split(Some(2 * GIB), Some(64 * GIB));
        assert_eq!(
            (extreme_low.local_percent, extreme_low.remote_percent),
            (15, 85)
        );

        // Missing readings fall back cleanly to 50/50.
        assert_eq!(compute_even_split(None, Some(16 * GIB)).local_percent, 50);
        assert_eq!(compute_even_split(Some(16 * GIB), None).local_percent, 50);
        assert_eq!(compute_even_split(None, None).local_percent, 50);
    }

    #[test]
    fn estimate_local_free_bytes_prefers_gpu_over_cpu_and_handles_missing_probes() {
        let none_est = estimate_local_free_bytes_from_probes(None);
        assert!(none_est.is_some());

        let cpu_backend = runtime::Backend {
            kind: runtime::BackendKind::Cpu,
            dir: PathBuf::from("/tmp/cpu"),
            server: PathBuf::from("/tmp/cpu/llama-server"),
            fit_params: None,
            build: "b1".into(),
            source: runtime::BackendSource::Installed,
        };
        let gpu_backend = runtime::Backend {
            kind: runtime::BackendKind::Vulkan,
            dir: PathBuf::from("/tmp/vk"),
            server: PathBuf::from("/tmp/vk/llama-server"),
            fit_params: None,
            build: "b1".into(),
            source: runtime::BackendSource::Installed,
        };
        let cpu_probe = runtime::ProbeResult {
            backend_kind: runtime::BackendKind::Cpu,
            devices: vec![],
            error: None,
            output: vec![],
        };
        let gpu_probe = runtime::ProbeResult {
            backend_kind: runtime::BackendKind::Vulkan,
            devices: vec![runtime::Device {
                name: "Vulkan0".into(),
                description: "Test GPU".into(),
                total_mib: 16384,
                free_mib: 12288,
            }],
            error: None,
            output: vec![],
        };
        let found = vec![(cpu_backend, cpu_probe), (gpu_backend, gpu_probe)];
        assert_eq!(
            estimate_local_free_bytes_from_probes(Some(&found)),
            Some(12288 * 1024 * 1024)
        );
    }

    /// A backend of `kind` with a memory helper in `dir`, whose probe found `devices`
    /// (name, description, total and free MiB).
    fn probed(
        dir: &std::path::Path,
        kind: runtime::BackendKind,
        devices: &[(&str, &str, u64, u64)],
    ) -> (runtime::Backend, runtime::ProbeResult) {
        let dir = dir.join(format!("{kind:?}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(runtime::llama::rpc::rpc_server_file_name()), b"").unwrap();
        let backend = runtime::Backend {
            kind,
            server: dir.join("llama-server"),
            dir,
            fit_params: None,
            build: "b1".into(),
            source: runtime::BackendSource::Installed,
        };
        let probe = runtime::ProbeResult {
            backend_kind: kind,
            devices: devices
                .iter()
                .map(
                    |&(name, description, total_mib, free_mib)| runtime::Device {
                        name: name.into(),
                        description: description.into(),
                        total_mib,
                        free_mib,
                    },
                )
                .collect(),
            error: None,
            output: vec![],
        };
        (backend, probe)
    }

    #[test]
    fn the_card_is_lent_and_not_the_integrated_gpu_listed_first() {
        use runtime::BackendKind::{Cpu, Rocm, Vulkan};
        let dir = tempfile::tempdir().unwrap();
        // The integrated GPU reports more memory, shared with the processor.
        let integrated = "AMD Radeon(TM) Graphics";
        let card = "AMD Radeon RX 9070 XT";
        let gpus = |a, b| [(a, integrated, 32_000, 30_000), (b, card, 16_384, 14_000)];
        let card_free = Some(14_000 * 1024 * 1024);
        let cpu = probed(dir.path(), Cpu, &[("CPU", "", 0, 0)]);

        let vulkan = probed(dir.path(), Vulkan, &gpus("Vulkan0", "Vulkan1"));
        let found = [cpu.clone(), vulkan];
        let picked = pick_lending_backend(&found).unwrap();
        assert_eq!(picked.lent.device.as_deref(), Some("Vulkan1"));
        assert_eq!(picked.lent.hip_visible_devices, None);
        assert_eq!(picked.free_bytes, card_free);
        assert!(picked.helper.is_file());
        // What is shown as free is that same card's.
        assert_eq!(
            estimate_local_free_bytes_from_probes(Some(&found)),
            card_free
        );

        // ROCm sees only the card, which is then its first.
        let rocm = probed(dir.path(), Rocm, &gpus("ROCm0", "ROCm1"));
        let picked = pick_lending_backend(&[cpu.clone(), rocm]).unwrap();
        assert_eq!(picked.lent.device.as_deref(), Some("ROCm0"));
        assert_eq!(picked.lent.hip_visible_devices.as_deref(), Some("1"));
        assert_eq!(picked.free_bytes, card_free);

        let picked = pick_lending_backend(&[cpu]).unwrap();
        assert_eq!(picked.lent.device, None);
        assert_eq!(picked.lent.hip_visible_devices, None);
    }

    #[test]
    fn fallback_reason_maps_rpc_errors_clearly() {
        assert_eq!(
            fallback_reason_from_rpc_error(&RpcError::Refused(codes::MODEL_LOADED.into())),
            SplitFallbackReason::ModelLoaded
        );
        assert_eq!(
            fallback_reason_from_rpc_error(&RpcError::Refused(codes::NOT_ALLOWED.into())),
            SplitFallbackReason::NotAllowed
        );
        assert_eq!(
            fallback_reason_from_rpc_error(&RpcError::Refused(codes::NOT_SHARING.into())),
            SplitFallbackReason::NotSharing
        );
        assert_eq!(
            fallback_reason_from_rpc_error(&RpcError::UpdateBoth),
            SplitFallbackReason::EngineMismatch
        );
        assert_eq!(
            fallback_reason_from_rpc_error(&RpcError::NotOnHomeNetwork),
            SplitFallbackReason::Unreachable
        );
    }

    #[test]
    fn the_engine_tag_is_a_valid_hello_tag() {
        assert!(connect::rpc::valid_engine_tag(engine_tag()));
    }

    #[test]
    fn the_cache_cap_is_sixteen_gib() {
        assert_eq!(RPC_CACHE_CAP_BYTES, 16 * 1024 * 1024 * 1024);
    }
}
