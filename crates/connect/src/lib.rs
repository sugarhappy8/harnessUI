//! Connect Part 1: pair two computers on the same WiFi and chat with the other computer's model.
//!
//! Pure Rust transport, pairing, discovery, and link crate — contains no Tauri dependencies.

#![forbid(unsafe_code)]

pub mod code;
pub mod discovery;
pub mod endpoint;
pub mod identity;
pub mod limits;
pub mod link;
pub mod pairing;
pub mod pake;
pub mod payload;
pub mod protocol;
pub mod qr;
pub mod route;
pub mod sas;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use tokio::sync::Mutex;

use crate::code::PairCode;
use crate::discovery::{AnnouncementRecord, Announcer, BlindedLookup, epoch_for};
use crate::endpoint::{BindMode, EndpointBuildError, Gatekeeper, build_endpoint};
use crate::identity::{DeviceId, DeviceKey, PairKey};
use crate::limits::{ALPN_LINK, ALPN_PAIR_CODE, ALPN_PAIR_QR, LinkTimes, PairLimits};
use crate::link::{HostLinkCallbacks, HostLinkHandler, LinkError, PeerSession};
use crate::pairing::{
    Clock, HostPairDecider, OpenedPairWindow, PairOutcome, PairRefusal, PairWindowManager,
    SystemClock, guest_pair_with_code, guest_pair_with_qr, handle_host_pair_code,
    handle_host_pair_qr,
};
use crate::sas::CheckCode;

/// Callback invoked on the host when an incoming pairing flow finishes (accepted or refused).
pub type PairOutcomeHook = Arc<dyn Fn(Result<PairOutcome, PairRefusal>) + Send + Sync>;

#[derive(Clone)]
struct PairQrHandler {
    host_id: DeviceId,
    callbacks: Arc<dyn HostLinkCallbacks>,
    windows: Arc<PairWindowManager>,
    decider: Arc<dyn HostPairDecider>,
    on_outcome: PairOutcomeHook,
    gatekeeper: Gatekeeper,
}

impl std::fmt::Debug for PairQrHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairQrHandler")
            .field("host_id", &self.host_id)
            .finish()
    }
}

impl ProtocolHandler for PairQrHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let host_name = self.callbacks.host_name();
        let outcome = handle_host_pair_qr(
            conn,
            self.host_id,
            host_name,
            Arc::clone(&self.windows),
            Arc::clone(&self.decider),
        )
        .await;
        if !self.windows.is_open() {
            self.gatekeeper.set_pairing_open(false);
        }
        (self.on_outcome)(outcome);
        Ok(())
    }
}

#[derive(Clone)]
struct PairCodeHandler {
    host_id: DeviceId,
    callbacks: Arc<dyn HostLinkCallbacks>,
    windows: Arc<PairWindowManager>,
    decider: Arc<dyn HostPairDecider>,
    on_outcome: PairOutcomeHook,
    gatekeeper: Gatekeeper,
}

impl std::fmt::Debug for PairCodeHandler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairCodeHandler")
            .field("host_id", &self.host_id)
            .finish()
    }
}

impl ProtocolHandler for PairCodeHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let host_name = self.callbacks.host_name();
        let outcome = handle_host_pair_code(
            conn,
            self.host_id,
            host_name,
            Arc::clone(&self.windows),
            Arc::clone(&self.decider),
        )
        .await;
        if !self.windows.is_open() {
            self.gatekeeper.set_pairing_open(false);
        }
        (self.on_outcome)(outcome);
        Ok(())
    }
}

/// Running Connect QUIC node combining the endpoint, router, gatekeeper, address lookups,
/// blinded announcer, and pairing window manager.
pub struct ConnectNode {
    device_id: DeviceId,
    endpoint: Endpoint,
    router: Router,
    gatekeeper: Gatekeeper,
    memory_lookup: MemoryLookup,
    blinded_lookup: BlindedLookup,
    windows: Arc<PairWindowManager>,
    announcer: Option<Arc<dyn Announcer>>,
    blinded_instances: Mutex<Vec<String>>,
    clock: Arc<dyn Clock>,
    allow_loopback_announce: bool,
}

impl std::fmt::Debug for ConnectNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectNode")
            .field("device_id", &self.device_id)
            .finish_non_exhaustive()
    }
}

impl ConnectNode {
    /// Starts a Connect node bound according to `bind`, accepting `ALPN_LINK`, `ALPN_PAIR_QR`,
    /// and `ALPN_PAIR_CODE`.
    #[allow(clippy::too_many_arguments)]
    pub async fn start(
        key: &DeviceKey,
        bind: BindMode,
        callbacks: Arc<dyn HostLinkCallbacks>,
        decider: Arc<dyn HostPairDecider>,
        on_pair_outcome: PairOutcomeHook,
        announcer: Option<Arc<dyn Announcer>>,
        pair_limits: PairLimits,
        link_times: LinkTimes,
    ) -> Result<Self, EndpointBuildError> {
        let device_id = key.device_id();
        let gatekeeper = Gatekeeper::new();
        let memory_lookup = MemoryLookup::new();
        let blinded_lookup = BlindedLookup::new();
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let windows = Arc::new(PairWindowManager::new(
            pair_limits,
            Arc::clone(&clock),
            announcer.clone(),
        ));

        let endpoint = build_endpoint(
            key,
            bind,
            memory_lookup.clone(),
            blinded_lookup.clone(),
            gatekeeper.clone(),
            link_times,
        )
        .await?;

        let router = Router::builder(endpoint.clone())
            .accept(
                ALPN_LINK,
                HostLinkHandler::new(Arc::clone(&callbacks), link_times),
            )
            .accept(
                ALPN_PAIR_QR,
                PairQrHandler {
                    host_id: device_id,
                    callbacks: Arc::clone(&callbacks),
                    windows: Arc::clone(&windows),
                    decider: Arc::clone(&decider),
                    on_outcome: Arc::clone(&on_pair_outcome),
                    gatekeeper: gatekeeper.clone(),
                },
            )
            .accept(
                ALPN_PAIR_CODE,
                PairCodeHandler {
                    host_id: device_id,
                    callbacks,
                    windows: Arc::clone(&windows),
                    decider,
                    on_outcome: on_pair_outcome,
                    gatekeeper: gatekeeper.clone(),
                },
            )
            .spawn();

        Ok(Self {
            device_id,
            endpoint,
            router,
            gatekeeper,
            memory_lookup,
            blinded_lookup,
            windows,
            announcer,
            blinded_instances: Mutex::new(Vec::new()),
            clock,
            allow_loopback_announce: matches!(bind, BindMode::Loopback(_)),
        })
    }

    #[must_use]
    pub fn device_id(&self) -> DeviceId {
        self.device_id
    }

    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    #[must_use]
    pub fn gatekeeper(&self) -> &Gatekeeper {
        &self.gatekeeper
    }

    #[must_use]
    pub fn blinded_lookup(&self) -> &BlindedLookup {
        &self.blinded_lookup
    }

    #[must_use]
    pub fn bound_sockets(&self) -> Vec<SocketAddr> {
        self.endpoint.bound_sockets()
    }

    /// Primary bound UDP port.
    #[must_use]
    pub fn local_port(&self) -> u16 {
        self.bound_sockets()
            .into_iter()
            .find(|s| s.is_ipv4())
            .or_else(|| self.bound_sockets().into_iter().next())
            .map(|s| s.port())
            .unwrap_or(0)
    }

    /// Loads remembered socket addresses for `peer` into the in-memory address book.
    pub fn remember_peer_addrs(&self, peer: DeviceId, addrs: &[SocketAddr]) {
        if addrs.is_empty() {
            return;
        }
        self.memory_lookup.add_endpoint_info(EndpointAddr {
            id: peer.to_endpoint_id(),
            addrs: addrs.iter().copied().map(TransportAddr::Ip).collect(),
        });
    }

    /// Refreshes blinded mDNS announcements for the currently allowed paired devices.
    /// When `sharing` is false or `peers` is empty, withdraws all blinded announcements.
    pub async fn sync_blinded_announcements(
        &self,
        sharing: bool,
        allowed_pair_keys: &[(DeviceId, PairKey)],
        advertisable_addrs: &[SocketAddr],
    ) {
        let Some(ref announcer) = self.announcer else {
            return;
        };
        let mut active = self.blinded_instances.lock().await;
        for old in active.drain(..) {
            let _ = announcer.unregister(&old);
        }
        if !sharing {
            return;
        }
        let port = self.local_port();
        let epoch = epoch_for(self.clock.now_unix_secs());
        for (_, pair_key) in allowed_pair_keys {
            let rec = AnnouncementRecord::blinded(
                pair_key,
                epoch,
                port,
                advertisable_addrs,
                self.allow_loopback_announce,
            );
            let name = rec.instance_name.clone();
            if announcer.register(rec).is_ok() {
                active.push(name);
            }
        }
    }

    /// Opens a 5-minute pairing window on the host and enables the pairing ALPNs in the gatekeeper.
    pub fn open_pair_window(
        &self,
        host_name: &str,
        addrs: Vec<SocketAddr>,
    ) -> Result<OpenedPairWindow, PairRefusal> {
        let port = self.local_port();
        let opened = self.windows.open(
            self.device_id,
            host_name,
            port,
            addrs,
            self.allow_loopback_announce,
        )?;
        self.gatekeeper.set_pairing_open(true);
        Ok(opened)
    }

    /// Cancels any open pairing window and disables the pairing ALPNs in the gatekeeper.
    pub fn cancel_pair_window(&self) {
        self.windows.cancel();
        self.gatekeeper.set_pairing_open(false);
    }

    /// Pairs as guest using a scanned QR string.
    pub async fn pair_with_qr(
        &self,
        guest_name: &str,
        app_version: &str,
        qr_text: &str,
        on_check_code: impl FnOnce(CheckCode),
    ) -> Result<PairOutcome, PairRefusal> {
        guest_pair_with_qr(
            &self.endpoint,
            self.device_id,
            guest_name,
            app_version,
            qr_text,
            self.clock.as_ref(),
            self.windows.limits(),
            on_check_code,
        )
        .await
    }

    /// Pairs as guest using a nearby host's ID, addresses, and 6-digit code.
    pub async fn pair_with_code(
        &self,
        guest_name: &str,
        app_version: &str,
        host_id: DeviceId,
        host_addrs: &[SocketAddr],
        code: &PairCode,
        on_check_code: impl FnOnce(CheckCode),
    ) -> Result<PairOutcome, PairRefusal> {
        guest_pair_with_code(
            &self.endpoint,
            self.device_id,
            guest_name,
            app_version,
            host_id,
            host_addrs,
            code,
            self.windows.limits(),
            on_check_code,
        )
        .await
    }

    /// Connects a guest `PeerSession` to a paired host.
    pub async fn connect_peer(
        &self,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<PeerSession, LinkError> {
        self.remember_peer_addrs(host_id, addrs);
        PeerSession::connect(&self.endpoint, host_id, addrs, app_version, dial_timeout).await
    }

    /// Withdraws all announcements, closes connections, and shuts down the router cleanly.
    pub async fn shutdown(self) {
        self.cancel_pair_window();
        if let Some(ref announcer) = self.announcer {
            let mut active = self.blinded_instances.lock().await;
            for name in active.drain(..) {
                let _ = announcer.unregister(&name);
            }
        }
        self.gatekeeper
            .close_all_links(crate::limits::CLOSE_CODE_OK, b"shutdown");
        let _ = self.router.shutdown().await;
        self.endpoint.close().await;
    }
}
