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
pub mod media;
pub mod pairing;
pub mod pake;
pub mod payload;
pub mod protocol;
pub mod qr;
pub mod relay;
pub mod route;
pub mod rpc;
pub mod sas;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use iroh::Watcher as _;
use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::Connection;
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use tokio::sync::Mutex;

use crate::code::PairCode;
use crate::discovery::{AnnouncementRecord, Announcer, BlindedLookup, epoch_for};
use crate::endpoint::{BindMode, EndpointBuildError, Gatekeeper, build_endpoint_with_relay};
use crate::identity::{DeviceId, DeviceKey, PairKey};
use crate::limits::{
    ALPN_LINK, ALPN_MEDIA, ALPN_PAIR_CODE, ALPN_PAIR_QR, ALPN_RPC, LinkTimes, MediaTimes,
    PairLimits, RPC_HELLO_TIMEOUT_SECS,
};
use crate::link::{HostLinkCallbacks, HostLinkHandler, LinkError, PeerSession};
use crate::media::{MediaCaps, MediaDoor};
use crate::pairing::{
    Clock, HostPairDecider, OpenedPairWindow, PairOutcome, PairRefusal, PairWindowManager,
    SystemClock, guest_pair_with_code, guest_pair_with_qr_for_node, handle_host_pair_code,
    handle_host_pair_qr,
};
use crate::relay::{RelayChoice, RelayStateSnapshot, classify_home_relay_status, relay_urls_match};
use crate::rpc::RpcDoor;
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
    relay_choice: RelayChoice,
    media_door: MediaDoor,
    rpc_door: RpcDoor,
}

impl std::fmt::Debug for ConnectNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectNode")
            .field("device_id", &self.device_id)
            .field("relay_choice", &self.relay_choice)
            .finish_non_exhaustive()
    }
}

impl ConnectNode {
    /// Starts a Connect node with relay off (Part 1 default), accepting `ALPN_LINK`,
    /// `ALPN_PAIR_QR`, and `ALPN_PAIR_CODE`.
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
        Self::start_with_relay(
            key,
            bind,
            RelayChoice::off(),
            callbacks,
            decider,
            on_pair_outcome,
            announcer,
            pair_limits,
            link_times,
        )
        .await
    }

    /// Starts a Connect node with the user's chosen `relay_choice` (`Off`, one `n0` region, or
    /// `Own`), accepting `ALPN_LINK`, `ALPN_PAIR_QR`, and `ALPN_PAIR_CODE` (CN2.1).
    #[allow(clippy::too_many_arguments)]
    pub async fn start_with_relay(
        key: &DeviceKey,
        bind: BindMode,
        relay_choice: RelayChoice,
        callbacks: Arc<dyn HostLinkCallbacks>,
        decider: Arc<dyn HostPairDecider>,
        on_pair_outcome: PairOutcomeHook,
        announcer: Option<Arc<dyn Announcer>>,
        pair_limits: PairLimits,
        link_times: LinkTimes,
    ) -> Result<Self, EndpointBuildError> {
        let relay_choice = relay_choice.clamp();
        let relay_mode = relay_choice
            .to_relay_mode()
            .map_err(|e| EndpointBuildError::Transport(e.to_string()))?;
        let device_id = key.device_id();
        let gatekeeper = Gatekeeper::new();
        gatekeeper.set_allowed_relay(relay_choice.relay_url());
        let memory_lookup = MemoryLookup::new();
        let blinded_lookup = BlindedLookup::new();
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let windows = Arc::new(PairWindowManager::new(
            pair_limits,
            Arc::clone(&clock),
            announcer.clone(),
        ));

        let endpoint = build_endpoint_with_relay(
            key,
            bind,
            relay_mode,
            memory_lookup.clone(),
            blinded_lookup.clone(),
            gatekeeper.clone(),
            link_times,
        )
        .await?;

        Ok(Self::from_parts(
            device_id,
            endpoint,
            gatekeeper,
            memory_lookup,
            blinded_lookup,
            windows,
            announcer,
            clock,
            matches!(bind, BindMode::Loopback(_)),
            relay_choice,
            callbacks,
            decider,
            on_pair_outcome,
            link_times,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    fn from_parts(
        device_id: DeviceId,
        endpoint: Endpoint,
        gatekeeper: Gatekeeper,
        memory_lookup: MemoryLookup,
        blinded_lookup: BlindedLookup,
        windows: Arc<PairWindowManager>,
        announcer: Option<Arc<dyn Announcer>>,
        clock: Arc<dyn Clock>,
        allow_loopback_announce: bool,
        relay_choice: RelayChoice,
        callbacks: Arc<dyn HostLinkCallbacks>,
        decider: Arc<dyn HostPairDecider>,
        on_pair_outcome: PairOutcomeHook,
        link_times: LinkTimes,
    ) -> Self {
        // Both doors refuse everything until the app sets a host (CN3, CN4).
        let media_door = MediaDoor::new(None, MediaCaps::default(), MediaTimes::default());
        let rpc_door = RpcDoor::new(Duration::from_secs(RPC_HELLO_TIMEOUT_SECS));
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
            .accept(ALPN_MEDIA, media_door.clone())
            .accept(ALPN_RPC, rpc_door.clone())
            .spawn();

        Self {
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
            allow_loopback_announce,
            relay_choice,
            media_door,
            rpc_door,
        }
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

    /// The Studio/Voice door (`harnessui/media/1`); the app serves it with
    /// [`MediaDoor::set_host`].
    #[must_use]
    pub fn media_door(&self) -> &MediaDoor {
        &self.media_door
    }

    /// The pooled-memory door (`harnessui/rpc/1`); the app serves it with [`RpcDoor::set_host`].
    #[must_use]
    pub fn rpc_door(&self) -> &RpcDoor {
        &self.rpc_door
    }

    #[must_use]
    pub fn blinded_lookup(&self) -> &BlindedLookup {
        &self.blinded_lookup
    }

    #[must_use]
    pub fn relay_choice(&self) -> &RelayChoice {
        &self.relay_choice
    }

    /// Reads the current home-relay state snapshot from `Endpoint::home_relay_status()`.
    #[must_use]
    pub fn home_relay_status(&self) -> RelayStateSnapshot {
        let statuses = self.endpoint.home_relay_status().get();
        classify_home_relay_status(&self.relay_choice, &statuses)
    }

    /// Spawns a background task watching `Endpoint::home_relay_status()` and invoking `on_change`
    /// whenever the classified relay state or failure changes. Aborts cleanly when dropped/aborted.
    pub fn spawn_home_relay_watcher(
        &self,
        on_change: Arc<dyn Fn(RelayStateSnapshot) + Send + Sync>,
    ) -> tokio::task::JoinHandle<()> {
        let mut watcher = self.endpoint.home_relay_status();
        let choice = self.relay_choice.clone();
        tokio::spawn(async move {
            let mut last = classify_home_relay_status(&choice, &watcher.get());
            while watcher.updated().await.is_ok() {
                let next = classify_home_relay_status(&choice, &watcher.get());
                if next != last {
                    last = next;
                    on_change(next);
                }
            }
        })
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
        self.blinded_lookup
            .set_own_addrs(advertisable_addrs.to_vec());
        if !sharing {
            return;
        }
        let port = self.local_port();
        let epoch = epoch_for(self.clock.now_unix_secs());
        for (_, pair_key) in allowed_pair_keys {
            // This computer's own name, and the name shared with the peer, which is the only one
            // older versions look for.
            let records = [
                AnnouncementRecord::blinded_for_device(
                    pair_key,
                    epoch,
                    &self.device_id,
                    port,
                    advertisable_addrs,
                    self.allow_loopback_announce,
                ),
                AnnouncementRecord::blinded(
                    pair_key,
                    epoch,
                    port,
                    advertisable_addrs,
                    self.allow_loopback_announce,
                ),
            ];
            for rec in records {
                let name = rec.instance_name.clone();
                if announcer.register(rec).is_ok() {
                    active.push(name);
                }
            }
        }
    }

    /// Opens a 5-minute pairing window on the host and enables the pairing ALPNs in the gatekeeper.
    /// Includes this node's configured relay URL in the QR payload when relay is enabled (CN2.2).
    pub fn open_pair_window(
        &self,
        host_name: &str,
        addrs: Vec<SocketAddr>,
    ) -> Result<OpenedPairWindow, PairRefusal> {
        let port = self.local_port();
        let opened = self.windows.open_with_relay(
            self.device_id,
            host_name,
            port,
            addrs,
            self.allow_loopback_announce,
            self.relay_choice.canonical_url(),
        )?;
        self.gatekeeper.set_pairing_open(true);
        Ok(opened)
    }

    /// Cancels any open pairing window and disables the pairing ALPNs in the gatekeeper.
    pub fn cancel_pair_window(&self) {
        self.windows.cancel();
        self.gatekeeper.set_pairing_open(false);
    }

    /// Pairs as guest using a scanned or pasted QR string.
    pub async fn pair_with_qr(
        &self,
        guest_name: &str,
        app_version: &str,
        qr_text: &str,
        on_check_code: impl FnOnce(CheckCode),
    ) -> Result<PairOutcome, PairRefusal> {
        let our_relay = self.relay_choice.relay_url();
        guest_pair_with_qr_for_node(
            &self.endpoint,
            self.device_id,
            guest_name,
            app_version,
            qr_text,
            our_relay.as_ref(),
            self.clock.as_ref(),
            self.windows.limits(),
            self.allow_loopback_announce,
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

    /// Connects a guest `PeerSession` to a paired host, using this node's relay when enabled.
    pub async fn connect_peer(
        &self,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<PeerSession, LinkError> {
        self.connect_peer_with_relay(host_id, addrs, None, app_version, dial_timeout)
            .await
    }

    /// Connects a guest `PeerSession` to a paired host, checking `peer_relay`:
    /// - If this node's relay is enabled and `peer_relay` is either `None` (not yet known) or
    ///   matches our relay, dials via both `addrs` and our relay.
    /// - If `peer_relay` names a *different* relay than ours, dials direct paths only (never dials
    ///   through a relay the user did not choose — CN2.1).
    pub async fn connect_peer_with_relay(
        &self,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        peer_relay: Option<&str>,
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<PeerSession, LinkError> {
        self.remember_peer_addrs(host_id, addrs);
        let our_relay = self.relay_choice.relay_url();
        let use_relay = match (our_relay.as_ref(), peer_relay) {
            (Some(ours), None) => Some(ours),
            (Some(ours), Some(theirs)) if relay_urls_match(ours.as_str(), theirs) => Some(ours),
            _ => None,
        };
        PeerSession::connect_with_relay(
            &self.endpoint,
            host_id,
            addrs,
            use_relay,
            app_version,
            dial_timeout,
        )
        .await
    }

    /// Dials paired host `host_id` on `alpn` (the media door), with the same relay rule as
    /// [`Self::connect_peer_with_relay`]: our own relay only, never one the user did not choose.
    pub async fn dial_peer_alpn(
        &self,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        peer_relay: Option<&str>,
        alpn: &[u8],
        dial_timeout: Duration,
    ) -> Result<Connection, LinkError> {
        self.remember_peer_addrs(host_id, addrs);
        let our_relay = self.relay_choice.relay_url();
        let use_relay = match (our_relay.as_ref(), peer_relay) {
            (Some(ours), None) => Some(ours),
            (Some(ours), Some(theirs)) if relay_urls_match(ours.as_str(), theirs) => Some(ours),
            _ => None,
        };
        link::dial(
            &self.endpoint,
            host_id,
            addrs,
            use_relay,
            alpn,
            dial_timeout,
        )
        .await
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

    /// Test-only helper starting a `ConnectNode` against a local self-signed
    /// `iroh::test_utils::run_relay_server()`. Never compiled outside `cfg(test)`.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn start_for_test_relay(
        key: &DeviceKey,
        bind: BindMode,
        relay_map: iroh::RelayMap,
        relay_url: iroh::RelayUrl,
        callbacks: Arc<dyn HostLinkCallbacks>,
        decider: Arc<dyn HostPairDecider>,
        on_pair_outcome: PairOutcomeHook,
        pair_limits: PairLimits,
        link_times: LinkTimes,
    ) -> Result<Self, EndpointBuildError> {
        let device_id = key.device_id();
        let gatekeeper = Gatekeeper::new();
        gatekeeper.set_allowed_relay(Some(relay_url.clone()));
        let memory_lookup = MemoryLookup::new();
        let blinded_lookup = BlindedLookup::new();
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let windows = Arc::new(PairWindowManager::new(
            pair_limits,
            Arc::clone(&clock),
            None,
        ));

        let endpoint = crate::endpoint::build_endpoint_for_test_relay(
            key,
            bind,
            iroh::RelayMode::Custom(relay_map),
            memory_lookup.clone(),
            blinded_lookup.clone(),
            gatekeeper.clone(),
            link_times,
        )
        .await?;

        let relay_choice = RelayChoice {
            kind: crate::relay::RelayKind::Own,
            region: None,
            url: Some(relay_url.to_string().trim_end_matches('/').to_owned()),
        };

        Ok(Self::from_parts(
            device_id,
            endpoint,
            gatekeeper,
            memory_lookup,
            blinded_lookup,
            windows,
            None,
            clock,
            matches!(bind, BindMode::Loopback(_)),
            relay_choice,
            callbacks,
            decider,
            on_pair_outcome,
            link_times,
        ))
    }

    /// Test-only QR pairing allowing loopback test-relay URLs.
    #[cfg(test)]
    pub(crate) async fn pair_with_qr_test_relay(
        &self,
        guest_name: &str,
        app_version: &str,
        qr_text: &str,
        on_check_code: impl FnOnce(CheckCode),
    ) -> Result<PairOutcome, PairRefusal> {
        let our_relay = self.relay_choice.relay_url();
        crate::pairing::guest_pair_with_qr_test_relay(
            &self.endpoint,
            self.device_id,
            guest_name,
            app_version,
            qr_text,
            our_relay.as_ref(),
            self.clock.as_ref(),
            self.windows.limits(),
            on_check_code,
        )
        .await
    }
}

#[cfg(test)]
mod relay_tests;
