//! Minimal ring-only iroh endpoint builder (no relay, no n0 DNS) and after-handshake gatekeeper
//! (connect-p1.md 3.4, CN1.5).

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddrV4, SocketAddrV6};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::{
    AfterHandshakeOutcome, BeforeConnectOutcome, BindOpts, Connection, EndpointHooks, IdleTimeout,
    QuicTransportConfig, Side, VarInt, WeakConnectionHandle, presets,
};
use iroh::{Endpoint, EndpointAddr, RelayMode, RelayUrl, TransportAddr};
use thiserror::Error;

use crate::discovery::BlindedLookup;
use crate::identity::{DeviceId, DeviceKey};
use crate::limits::{
    ALPN_LINK, ALPN_MEDIA, ALPN_PAIR_CODE, ALPN_PAIR_QR, ALPN_RPC, CLOSE_CODE_FORBIDDEN, LinkTimes,
    MAX_BI_STREAMS, UNKNOWN_PEER_REFUSALS_PER_SEC,
};
use crate::relay::relay_urls_match;

#[derive(Debug, Error)]
pub enum EndpointBuildError {
    #[error("could not configure socket bind: {0}")]
    Bind(String),
    #[error("could not configure QUIC transport: {0}")]
    Transport(String),
}

/// How the QUIC endpoint binds UDP sockets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindMode {
    /// Production app mode: listens on `0.0.0.0:<port>` and optionally `[::]:<port>`.
    Any(u16),
    /// Test mode: listens strictly on `127.0.0.1:<port>` (never touches LAN interfaces or
    /// triggers macOS Local Network prompts).
    Loopback(u16),
}

/// Sliding 1-second counter capping unknown-peer refusal logging/handling at 20/sec.
#[derive(Debug)]
struct UnknownRefusalWindow {
    window_start: Instant,
    in_window: u32,
}

impl Default for UnknownRefusalWindow {
    fn default() -> Self {
        Self {
            window_start: Instant::now(),
            in_window: 0,
        }
    }
}

/// After-handshake & before-connect gatekeeper installed via `Endpoint::builder().hooks(...)`.
///
/// - Rejects any outgoing dial in `before_connect` that tries to route via a relay not matching
///   the user's configured `allowed_relay` (CN2.1).
/// - Admits `ALPN_LINK`, `ALPN_MEDIA` and `ALPN_RPC` only for devices currently in
///   `allowed_peers` (`canUseMine = true`); each door then checks its own per-device switch.
/// - Admits `ALPN_PAIR_QR` and `ALPN_PAIR_CODE` only while a pairing window is open.
/// - Tracks weak handles to active incoming link connections so removing a device or flipping
///   `canUseMine` off closes its live connection immediately with code `403`.
/// - Counts unknown-peer refusals in memory (never audited) and caps handling at 20/sec.
#[derive(Debug, Clone)]
pub struct Gatekeeper {
    inner: Arc<GatekeeperInner>,
}

#[derive(Debug)]
struct GatekeeperInner {
    allowed_peers: RwLock<HashSet<DeviceId>>,
    known_peers: RwLock<HashSet<DeviceId>>,
    allowed_relay: RwLock<Option<RelayUrl>>,
    pairing_open: AtomicBool,
    active_links: Mutex<HashMap<DeviceId, Vec<WeakConnectionHandle>>>,
    unknown_refusals_total: AtomicU64,
    unknown_dropped_silent: AtomicU64,
    refusal_window: Mutex<UnknownRefusalWindow>,
}

impl Default for Gatekeeper {
    fn default() -> Self {
        Self::new()
    }
}

impl Gatekeeper {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(GatekeeperInner {
                allowed_peers: RwLock::new(HashSet::new()),
                known_peers: RwLock::new(HashSet::new()),
                allowed_relay: RwLock::new(None),
                pairing_open: AtomicBool::new(false),
                active_links: Mutex::new(HashMap::new()),
                unknown_refusals_total: AtomicU64::new(0),
                unknown_dropped_silent: AtomicU64::new(0),
                refusal_window: Mutex::new(UnknownRefusalWindow::default()),
            }),
        }
    }

    /// Sets the sole relay URL this endpoint is permitted to dial through (`None` when relay is off).
    pub fn set_allowed_relay(&self, relay: Option<RelayUrl>) {
        if let Ok(mut guard) = self.inner.allowed_relay.write() {
            *guard = relay;
        }
    }

    /// Replaces the allowed (`canUseMine = true`) and known paired device sets, immediately
    /// closing live incoming link connections for any device no longer allowed.
    pub fn set_peers(
        &self,
        allowed: impl IntoIterator<Item = DeviceId>,
        known: impl IntoIterator<Item = DeviceId>,
    ) {
        let allowed_set: HashSet<DeviceId> = allowed.into_iter().collect();
        let known_set: HashSet<DeviceId> = known.into_iter().collect();
        if let Ok(mut guard) = self.inner.allowed_peers.write() {
            *guard = allowed_set.clone();
        }
        if let Ok(mut guard) = self.inner.known_peers.write() {
            *guard = known_set;
        }
        if let Ok(mut links) = self.inner.active_links.lock() {
            let revoked: Vec<DeviceId> = links
                .keys()
                .copied()
                .filter(|id| !allowed_set.contains(id))
                .collect();
            for id in revoked {
                if let Some(handles) = links.remove(&id) {
                    for weak in handles {
                        if let Some(conn) = weak.upgrade() {
                            conn.close(VarInt::from_u32(CLOSE_CODE_FORBIDDEN), b"not allowed");
                        }
                    }
                }
            }
        }
    }

    /// Replaces the full allowed-peer set, revoking any previously allowed peer no longer listed.
    pub fn set_allowed_peers(&self, allowed: impl IntoIterator<Item = DeviceId>) {
        let next: HashSet<DeviceId> = allowed.into_iter().collect();
        let removed: Vec<DeviceId> = {
            let Ok(mut guard) = self.inner.allowed_peers.write() else {
                return;
            };
            let prev: Vec<DeviceId> = guard.iter().copied().collect();
            *guard = next.clone();
            prev.into_iter().filter(|id| !next.contains(id)).collect()
        };
        if let Ok(mut known) = self.inner.known_peers.write() {
            for id in &next {
                known.insert(*id);
            }
        }
        for id in removed {
            self.revoke_peer(&id, false);
        }
    }

    /// Allows one peer (`canUseMine = true`).
    pub fn allow_peer(&self, id: DeviceId) {
        if let Ok(mut guard) = self.inner.allowed_peers.write() {
            guard.insert(id);
        }
        if let Ok(mut guard) = self.inner.known_peers.write() {
            guard.insert(id);
        }
    }

    /// Disallows one peer (and optionally forgets it as known) and closes any live link at once.
    pub fn revoke_peer(&self, id: &DeviceId, removed: bool) {
        if let Ok(mut guard) = self.inner.allowed_peers.write() {
            guard.remove(id);
        }
        if removed && let Ok(mut guard) = self.inner.known_peers.write() {
            guard.remove(id);
        }
        if let Ok(mut links) = self.inner.active_links.lock()
            && let Some(handles) = links.remove(id)
        {
            let reason: &[u8] = if removed {
                b"not paired"
            } else {
                b"not allowed"
            };
            for weak in handles {
                if let Some(conn) = weak.upgrade() {
                    conn.close(VarInt::from_u32(CLOSE_CODE_FORBIDDEN), reason);
                }
            }
        }
    }

    /// Closes every active incoming link connection (used on *Stop* / sharing turned off).
    pub fn close_all_links(&self, code: u32, reason: &[u8]) {
        if let Ok(mut links) = self.inner.active_links.lock() {
            for (_, handles) in links.drain() {
                for weak in handles {
                    if let Some(conn) = weak.upgrade() {
                        conn.close(VarInt::from_u32(code), reason);
                    }
                }
            }
        }
    }

    /// Opens or closes acceptance of pairing ALPNs.
    pub fn set_pairing_open(&self, open: bool) {
        self.inner.pairing_open.store(open, Ordering::SeqCst);
    }

    /// Total unknown-peer refusals recorded in memory since start.
    #[must_use]
    pub fn unknown_refusals(&self) -> u64 {
        self.inner.unknown_refusals_total.load(Ordering::Relaxed)
    }

    /// Unknown-peer refusals that exceeded the 20/sec cap and were dropped silently.
    #[must_use]
    pub fn unknown_dropped_silent(&self) -> u64 {
        self.inner.unknown_dropped_silent.load(Ordering::Relaxed)
    }

    /// Records one unknown-peer refusal and returns `true` if within the 20/sec budget, or
    /// `false` when over the cap (caller drops silently without logging).
    pub fn record_unknown_refusal(&self, now: Instant) -> bool {
        self.inner
            .unknown_refusals_total
            .fetch_add(1, Ordering::Relaxed);
        let Ok(mut w) = self.inner.refusal_window.lock() else {
            return false;
        };
        if now.duration_since(w.window_start) >= Duration::from_secs(1) {
            w.window_start = now;
            w.in_window = 0;
        }
        w.in_window = w.in_window.saturating_add(1);
        if w.in_window <= UNKNOWN_PEER_REFUSALS_PER_SEC {
            true
        } else {
            self.inner
                .unknown_dropped_silent
                .fetch_add(1, Ordering::Relaxed);
            false
        }
    }

    fn is_allowed(&self, id: &DeviceId) -> bool {
        self.inner
            .allowed_peers
            .read()
            .map(|s| s.contains(id))
            .unwrap_or(false)
    }

    /// Tracks a new link from an allowed peer; `false` when the peer is not allowed. The set is
    /// read again once the link is tracked: a peer revoked in between either finds the link in
    /// `active_links` and closes it, or is seen here.
    fn admit_link(&self, id: DeviceId, handle: impl FnOnce() -> WeakConnectionHandle) -> bool {
        if !self.is_allowed(&id) {
            return false;
        }
        self.track_link(id, handle());
        self.is_allowed(&id)
    }

    fn track_link(&self, id: DeviceId, weak: WeakConnectionHandle) {
        if let Ok(mut links) = self.inner.active_links.lock() {
            let entry = links.entry(id).or_default();
            entry.retain(|w| w.upgrade().is_some());
            entry.push(weak);
        }
    }
}

impl EndpointHooks for Gatekeeper {
    async fn before_connect(
        &self,
        remote_addr: &EndpointAddr,
        _alpn: &[u8],
    ) -> BeforeConnectOutcome {
        let allowed = self.inner.allowed_relay.read().ok().and_then(|g| g.clone());
        for ta in &remote_addr.addrs {
            if let TransportAddr::Relay(url) = ta {
                let matches = allowed
                    .as_ref()
                    .is_some_and(|ok| relay_urls_match(url.as_str(), ok.as_str()));
                if !matches {
                    tracing::debug!("refused outgoing dial through unconfigured relay");
                    return BeforeConnectOutcome::Reject;
                }
            }
        }
        BeforeConnectOutcome::Accept
    }

    async fn after_handshake(&self, conn: &Connection) -> AfterHandshakeOutcome {
        // Outgoing connections already authenticate the expected EndpointId via TLS.
        if conn.side() == Side::Client {
            return AfterHandshakeOutcome::Accept;
        }
        let alpn = conn.alpn();
        let peer = DeviceId::from_endpoint_id(conn.remote_id());

        if alpn == ALPN_PAIR_QR || alpn == ALPN_PAIR_CODE {
            if self.inner.pairing_open.load(Ordering::SeqCst) {
                return AfterHandshakeOutcome::Accept;
            }
            return AfterHandshakeOutcome::Reject {
                error_code: VarInt::from_u32(CLOSE_CODE_FORBIDDEN),
                reason: b"not allowed".to_vec(),
            };
        }

        if alpn == ALPN_LINK || alpn == ALPN_MEDIA || alpn == ALPN_RPC {
            if self.admit_link(peer, || conn.weak_handle()) {
                return AfterHandshakeOutcome::Accept;
            }
            let known = self
                .inner
                .known_peers
                .read()
                .map(|s| s.contains(&peer))
                .unwrap_or(false);
            if known {
                return AfterHandshakeOutcome::Reject {
                    error_code: VarInt::from_u32(CLOSE_CODE_FORBIDDEN),
                    reason: b"not allowed".to_vec(),
                };
            }
            let within_budget = self.record_unknown_refusal(Instant::now());
            if within_budget {
                tracing::debug!(peer = %peer.short_hex(), "refused unknown peer on link ALPN");
            }
            return AfterHandshakeOutcome::Reject {
                error_code: VarInt::from_u32(CLOSE_CODE_FORBIDDEN),
                reason: if within_budget {
                    b"not paired".to_vec()
                } else {
                    Vec::new()
                },
            };
        }

        AfterHandshakeOutcome::Reject {
            error_code: VarInt::from_u32(CLOSE_CODE_FORBIDDEN),
            reason: b"not allowed".to_vec(),
        }
    }
}

/// Builds a Connect `iroh::Endpoint` with `RelayMode::Disabled` (Phase 1 / relay off).
pub async fn build_endpoint(
    key: &DeviceKey,
    bind: BindMode,
    memory_lookup: MemoryLookup,
    blinded_lookup: BlindedLookup,
    gatekeeper: Gatekeeper,
    times: LinkTimes,
) -> Result<Endpoint, EndpointBuildError> {
    build_endpoint_with_relay(
        key,
        bind,
        RelayMode::Disabled,
        memory_lookup,
        blinded_lookup,
        gatekeeper,
        times,
    )
    .await
}

/// Builds a Connect `iroh::Endpoint` with the user's chosen `relay_mode` (`Disabled` or a single-
/// entry `Custom` relay map), keeping `presets::Minimal` (ring TLS only, no pkarr, no n0 DNS
/// publishing, no portmapper).
pub async fn build_endpoint_with_relay(
    key: &DeviceKey,
    bind: BindMode,
    relay_mode: RelayMode,
    memory_lookup: MemoryLookup,
    blinded_lookup: BlindedLookup,
    gatekeeper: Gatekeeper,
    times: LinkTimes,
) -> Result<Endpoint, EndpointBuildError> {
    build_endpoint_inner(
        key,
        bind,
        relay_mode,
        vec![
            ALPN_LINK.to_vec(),
            ALPN_PAIR_QR.to_vec(),
            ALPN_PAIR_CODE.to_vec(),
            ALPN_MEDIA.to_vec(),
            ALPN_RPC.to_vec(),
        ],
        memory_lookup,
        blinded_lookup,
        gatekeeper,
        times,
        false,
    )
    .await
}

/// Same as [`build_endpoint`] with custom ALPNs (used to test version/ALPN mismatch handling).
pub async fn build_endpoint_with_alpns(
    key: &DeviceKey,
    bind: BindMode,
    alpns: Vec<Vec<u8>>,
    memory_lookup: MemoryLookup,
    blinded_lookup: BlindedLookup,
    gatekeeper: Gatekeeper,
    times: LinkTimes,
) -> Result<Endpoint, EndpointBuildError> {
    build_endpoint_inner(
        key,
        bind,
        RelayMode::Disabled,
        alpns,
        memory_lookup,
        blinded_lookup,
        gatekeeper,
        times,
        false,
    )
    .await
}

/// Test-only helper that configures a local self-signed `iroh::test_utils::run_relay_server()`
/// with `CaTlsConfig::insecure_skip_verify()` so tests run completely offline without contacting
/// any external host. Never compiled outside `cfg(test)`.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub async fn build_endpoint_for_test_relay(
    key: &DeviceKey,
    bind: BindMode,
    relay_mode: RelayMode,
    memory_lookup: MemoryLookup,
    blinded_lookup: BlindedLookup,
    gatekeeper: Gatekeeper,
    times: LinkTimes,
) -> Result<Endpoint, EndpointBuildError> {
    build_endpoint_inner(
        key,
        bind,
        relay_mode,
        vec![
            ALPN_LINK.to_vec(),
            ALPN_PAIR_QR.to_vec(),
            ALPN_PAIR_CODE.to_vec(),
            ALPN_MEDIA.to_vec(),
            ALPN_RPC.to_vec(),
        ],
        memory_lookup,
        blinded_lookup,
        gatekeeper,
        times,
        true,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn build_endpoint_inner(
    key: &DeviceKey,
    bind: BindMode,
    relay_mode: RelayMode,
    alpns: Vec<Vec<u8>>,
    memory_lookup: MemoryLookup,
    blinded_lookup: BlindedLookup,
    gatekeeper: Gatekeeper,
    times: LinkTimes,
    insecure_test_relay_tls: bool,
) -> Result<Endpoint, EndpointBuildError> {
    let idle = IdleTimeout::try_from(times.quic_idle_timeout)
        .map_err(|e| EndpointBuildError::Transport(e.to_string()))?;
    let transport = QuicTransportConfig::builder()
        .max_concurrent_bidi_streams(VarInt::from_u32(MAX_BI_STREAMS))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .max_idle_timeout(Some(idle))
        .keep_alive_interval(times.quic_keep_alive)
        .build();

    let relay_disabled = matches!(relay_mode, RelayMode::Disabled);
    let mut builder = Endpoint::builder(presets::Minimal)
        .secret_key(key.to_iroh_secret_key())
        .relay_mode(relay_mode)
        .clear_ip_transports()
        .alpns(alpns)
        .transport_config(transport)
        .hooks(gatekeeper)
        .address_lookup(memory_lookup)
        .address_lookup(blinded_lookup);

    if relay_disabled {
        builder = builder.clear_relay_transports();
    }

    #[cfg(test)]
    if insecure_test_relay_tls {
        builder = builder.ca_tls_config(iroh::tls::CaTlsConfig::insecure_skip_verify());
    }
    #[cfg(not(test))]
    let _ = insecure_test_relay_tls;

    match bind {
        BindMode::Loopback(port) => {
            builder = builder
                .bind_addr_with_opts(
                    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port),
                    BindOpts::default().set_prefix_len(8),
                )
                .map_err(|e| EndpointBuildError::Bind(e.to_string()))?;
        }
        BindMode::Any(port) => {
            builder = builder
                .bind_addr(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port))
                .map_err(|e| EndpointBuildError::Bind(e.to_string()))?
                .bind_addr_with_opts(
                    SocketAddrV6::new(Ipv6Addr::UNSPECIFIED, port, 0, 0),
                    BindOpts::default().set_is_required(false),
                )
                .map_err(|e| EndpointBuildError::Bind(e.to_string()))?;
        }
    }

    builder
        .bind()
        .await
        .map_err(|e| EndpointBuildError::Bind(format!("{e:#}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::{EndpointAddr, TransportAddr};

    #[tokio::test]
    async fn the_endpoint_uses_no_relay_and_no_address_publishing_in_phase_1() {
        let key = DeviceKey::generate();
        let ep = build_endpoint(
            &key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let addr = ep.addr();
        assert!(
            addr.relay_urls().next().is_none(),
            "Phase 1 must never configure a relay URL"
        );
        let sockets = ep.bound_sockets();
        assert!(!sockets.is_empty());
        assert!(
            sockets.iter().all(|s| s.ip().is_loopback()),
            "loopback test endpoint must bind only loopback sockets, got {sockets:?}"
        );
        ep.close().await;
    }

    #[tokio::test]
    async fn unknown_peers_are_rejected_after_the_handshake() {
        let host_key = DeviceKey::generate();
        let stranger_key = DeviceKey::generate();
        let gk = Gatekeeper::new();
        let host = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk.clone(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let stranger = build_endpoint(
            &stranger_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let host_sock = host.bound_sockets()[0];
        let host_task = tokio::spawn({
            let host = host.clone();
            async move {
                if let Some(inc) = host.accept().await {
                    let _ = inc.await;
                }
            }
        });

        let target = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(host_sock)].into_iter().collect(),
        };
        let res = stranger.connect(target, ALPN_LINK).await;
        // Either connect itself fails or opening a stream fails once the host closes with 403.
        if let Ok(conn) = res {
            let err = conn.closed().await;
            assert!(
                format!("{err:?}").contains("403") || format!("{err:?}").contains("not paired"),
                "expected 403 rejection, got {err:?}"
            );
        }
        assert!(gk.unknown_refusals() >= 1);
        host_task.abort();
        stranger.close().await;
        host.close().await;
    }

    #[test]
    fn unknown_peer_refusals_are_counted_and_capped() {
        let gk = Gatekeeper::new();
        let t0 = Instant::now();
        let mut allowed_in_budget = 0u32;
        for _ in 0..35 {
            if gk.record_unknown_refusal(t0) {
                allowed_in_budget += 1;
            }
        }
        assert_eq!(allowed_in_budget, UNKNOWN_PEER_REFUSALS_PER_SEC);
        assert_eq!(gk.unknown_refusals(), 35);
        assert_eq!(gk.unknown_dropped_silent(), 15);

        // Next second resets the budget.
        assert!(gk.record_unknown_refusal(t0 + Duration::from_secs(1)));
    }

    #[tokio::test]
    async fn pairing_alpns_are_closed_without_a_window() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let gk = Gatekeeper::new(); // pairing_open defaults to false
        let host = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk,
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let guest = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let host_sock = host.bound_sockets()[0];
        let host_task = tokio::spawn({
            let host = host.clone();
            async move {
                while let Some(inc) = host.accept().await {
                    let _ = inc.await;
                }
            }
        });

        for alpn in [ALPN_PAIR_QR, ALPN_PAIR_CODE] {
            let target = EndpointAddr {
                id: host_key.device_id().to_endpoint_id(),
                addrs: [TransportAddr::Ip(host_sock)].into_iter().collect(),
            };
            if let Ok(conn) = guest.connect(target, alpn).await {
                let err = conn.closed().await;
                assert!(
                    format!("{err:?}").contains("403")
                        || format!("{err:?}").contains("not allowed"),
                    "expected pairing rejection when window closed, got {err:?}"
                );
            }
        }
        host_task.abort();
        guest.close().await;
        host.close().await;
    }

    #[tokio::test]
    async fn switching_off_can_use_closes_its_connection() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let guest_id = guest_key.device_id();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_id);

        let host = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk.clone(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let guest = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let host_sock = host.bound_sockets()[0];
        let host_task = tokio::spawn({
            let host = host.clone();
            async move {
                let inc = host.accept().await.unwrap();
                let conn = inc.await.unwrap();
                conn.closed().await
            }
        });

        let target = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(host_sock)].into_iter().collect(),
        };
        let conn = guest.connect(target, ALPN_LINK).await.unwrap();
        // Give host a moment to accept and register the weak handle.
        tokio::time::sleep(Duration::from_millis(50)).await;

        gk.revoke_peer(&guest_id, false);
        let closed = tokio::time::timeout(Duration::from_secs(2), conn.closed())
            .await
            .expect("live connection should close promptly");
        assert!(
            format!("{closed:?}").contains("403") || format!("{closed:?}").contains("not allowed"),
            "expected 403 close on revoke, got {closed:?}"
        );
        let _ = host_task.await;
        guest.close().await;
        host.close().await;
    }

    /// A peer revoked between the allowed check and the link being tracked: `revoke_peer` finds
    /// no link to close, so the handshake itself must refuse.
    #[tokio::test]
    async fn a_device_switched_off_during_its_handshake_is_refused() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let guest_id = guest_key.device_id();
        let host_gk = Gatekeeper::new();
        host_gk.allow_peer(guest_id);
        let mut eps = Vec::new();
        for (key, gk) in [(&host_key, host_gk), (&guest_key, Gatekeeper::new())] {
            eps.push(
                build_endpoint(
                    key,
                    BindMode::Loopback(0),
                    MemoryLookup::new(),
                    BlindedLookup::new(),
                    gk,
                    LinkTimes::default(),
                )
                .await
                .unwrap(),
            );
        }
        let host_task = tokio::spawn({
            let host = eps[0].clone();
            async move {
                let conn = host.accept().await.unwrap().await.unwrap();
                conn.closed().await
            }
        });
        let target = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(eps[0].bound_sockets()[0])]
                .into_iter()
                .collect(),
        };
        let conn = eps[1].connect(target, ALPN_LINK).await.unwrap();

        let gk = Gatekeeper::new();
        gk.allow_peer(guest_id);
        assert!(gk.admit_link(guest_id, || conn.weak_handle()));
        assert!(!gk.admit_link(guest_id, || {
            gk.revoke_peer(&guest_id, false);
            conn.weak_handle()
        }));

        conn.close(VarInt::from_u32(0), b"done");
        let _ = host_task.await;
        for ep in eps {
            ep.close().await;
        }
    }

    #[tokio::test]
    async fn a_removed_device_can_no_longer_connect() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let guest_id = guest_key.device_id();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_id);
        gk.revoke_peer(&guest_id, true);

        let host = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk.clone(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let guest = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let host_sock = host.bound_sockets()[0];
        let host_task = tokio::spawn({
            let host = host.clone();
            async move {
                if let Some(inc) = host.accept().await {
                    let _ = inc.await;
                }
            }
        });

        let target = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(host_sock)].into_iter().collect(),
        };
        if let Ok(conn) = guest.connect(target, ALPN_LINK).await {
            let err = conn.closed().await;
            assert!(
                format!("{err:?}").contains("403") || format!("{err:?}").contains("not paired"),
                "removed device must be rejected, got {err:?}"
            );
        }
        host_task.abort();
        guest.close().await;
        host.close().await;
    }
}
