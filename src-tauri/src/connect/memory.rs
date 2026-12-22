//! Model split across two paired computers (CN4): lending this computer's spare graphics memory
//! to a paired computer, and borrowing a paired computer's memory for a big local model.
//!
//! - Lending ([`AppRpcHost`]): `crates/connect`'s RPC door asks [`AppRpcHost::admit`] for every
//!   borrower. It is refused unless Connect sharing is on, the borrower may use this computer
//!   (`canUseMine`) and lending is on for it (`lendMemory`), and no model is loaded here. The
//!   memory helper (`ggml-rpc-server`) only ever listens on `127.0.0.1`; the door carries its
//!   streams inside the paired, encrypted QUIC connection, on the home network only.
//! - Borrowing ([`ConnectState::borrow_memory_port`]): when a local chat model loads and a
//!   paired computer has `borrowMemory` on, the RPC tunnel is opened (LAN only, no relay) and
//!   `llama-server` gets `--rpc 127.0.0.1:<tunnel port>`. Any failure loads the model on this
//!   computer alone.
//!
//! Audit rows (`my-computers`, tool `lend-memory`) record seconds and bytes only.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::{Duration, Instant};

use connect::identity::{DeviceId, StoredDevice};
use connect::media::MediaHost;
use connect::rpc::{RpcGrant, RpcHost, RpcReport, RpcTunnel, codes};
use futures_util::future::BoxFuture;
use tauri::Manager;

use super::ConnectState;

/// Disk budget for the helper's weight cache (OD-11l).
pub const RPC_CACHE_CAP_BYTES: u64 = connect::limits::RPC_DEFAULT_CACHE_BYTES;

/// The cache root under the app's local data folder (`<root>/rpc` holds the tensors).
pub const RPC_CACHE_ROOT_DIR: &str = "connect-rpc";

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

/// Picks the backend that lends best: usable, has the memory helper next to it, a graphics
/// backend before the CPU one. Returns the backend, its helper and the first device's free bytes.
fn pick_lending_backend(
    found: &[(runtime::Backend, runtime::ProbeResult)],
) -> Option<(runtime::Backend, PathBuf, Option<u64>)> {
    let mut usable: Vec<_> = found
        .iter()
        .filter(|(_, probe)| probe.is_usable())
        .filter_map(|(backend, probe)| {
            runtime::rpc_server_path(backend).map(|path| (backend, path, probe))
        })
        .collect();
    usable.sort_by_key(|(backend, _, _)| backend.kind == runtime::BackendKind::Cpu);
    usable.into_iter().next().map(|(backend, path, probe)| {
        let free = probe
            .devices
            .first()
            .map(|d| d.free_mib.saturating_mul(1024 * 1024))
            .filter(|b| *b > 0);
        (backend.clone(), path, free)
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
        let sharing = connect.inner.lock().await.settings.sharing;
        let device = connect.device_snapshot(&peer);
        lend_decision(sharing, device.as_ref(), model_loaded_here(&self.app))
            .map_err(str::to_owned)?;

        let mut lending = connect.memory.lending.lock().await;
        if let Some(lend) = lending.get_mut(&peer) {
            if lend.server.is_running() {
                return Ok(RpcGrant {
                    port: lend.server.port(),
                    free_bytes: None,
                });
            }
            lending.remove(&peer);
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
        let (backend, program, free_bytes) =
            pick_lending_backend(&found).ok_or_else(|| codes::FAILED.to_owned())?;
        let root = rpc_cache_root(&self.app).ok_or_else(|| codes::FAILED.to_owned())?;
        let _ = runtime::trim_rpc_cache(&runtime::rpc_cache_dir(&root), RPC_CACHE_CAP_BYTES);
        let port = runtime::free_loopback_port().map_err(|_| codes::FAILED.to_owned())?;
        let server =
            runtime::RpcServer::start(&backend, &program, port, &root, runtime::RPC_READY_TIMEOUT)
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
            },
        );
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
        let root = rpc_cache_root(&self.app);
        tauri::async_runtime::spawn(async move {
            connect.stop_lending(&report.peer).await;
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

    /// Stops the memory helper lent to `peer`, if one runs.
    pub(crate) async fn stop_lending(&self, peer: &DeviceId) {
        let lend = self.memory.lending.lock().await.remove(peer);
        if let Some(lend) = lend {
            tracing::info!(
                seconds = lend.started.elapsed().as_secs(),
                "stopped lending memory"
            );
            lend.server.stop().await;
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

    /// For a local chat model about to load: the loopback port of an RPC tunnel to the paired
    /// computer whose memory may be borrowed, opening it when needed. `None` loads locally.
    pub async fn borrow_memory_port(self: &Arc<Self>) -> Option<u16> {
        let device = {
            let devices = self.devices_fast.lock().unwrap_or_else(|e| e.into_inner());
            borrow_target(&devices).cloned()
        }?;
        let peer = DeviceId::from_hex(&device.id).ok()?;
        {
            let borrowed = self.memory.borrowed.lock().await;
            if let Some(b) = borrowed.as_ref()
                && b.peer == peer
                && b.tunnel.is_open()
            {
                return Some(b.tunnel.local_addr().port());
            }
        }
        self.stop_borrowing(None).await;
        let node = self.ensure_node().await.ok()?;
        let mut addrs = device.parsed_addrs();
        for a in node.blinded_lookup().resolved_addrs(&peer) {
            if !addrs.contains(&a) {
                addrs.insert(0, a);
            }
        }
        let timeout = Duration::from_secs(connect::limits::RPC_HELLO_TIMEOUT_SECS);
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
                return None;
            }
        };
        let tunnel = match RpcTunnel::open(conn, engine_tag(), timeout).await {
            Ok(t) => Arc::new(t),
            Err(e) => {
                tracing::warn!("{} did not lend its memory: {e}", device.name);
                return None;
            }
        };
        let port = tunnel.local_addr().port();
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
        Some(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_engine_tag_is_a_valid_hello_tag() {
        assert!(connect::rpc::valid_engine_tag(engine_tag()));
    }

    #[test]
    fn the_cache_cap_is_sixteen_gib() {
        assert_eq!(RPC_CACHE_CAP_BYTES, 16 * 1024 * 1024 * 1024);
    }
}
