//! Two `ConnectState`s on loopback: how the link between paired computers is dialled, shared,
//! lost and found again, and what stops when sharing does.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use connect::discovery::{Announcer, FakeAnnouncer};
use connect::identity::{DeviceId, DeviceKey, PairKey};
use connect::limits::{LinkTimes, PairLimits};
use connect::link::{LinkError, LinkStateKind};
use connect::pairing::{HostPairDecider as _, HostPairPrompt, PairOutcome, PairRefusal};
use connect::rpc::{RpcGrant, RpcHost, RpcReport};
use store::secrets::{SecretError, SecretStore};

use super::awake::{AwakeBackend, AwakeController};
use super::bridge::{HostRuntimeSnapshot, LocalChatModelCandidate, RemoteModelLoader};
use super::dto::{
    ConnectBlockedReasonDto, ConnectPairReasonDto, ConnectStateKindDto, PairResultDto,
};
use super::memory::{BorrowOutcome, engine_tag};
use super::provider::tunnel_base_url;
use super::settings::{load_devices, load_settings};
use super::tunnel::{DeviceTunnel, request_remote_load_within};
use super::{
    BindPolicy, ConnectSink, ConnectState, NoopSink, REPAIR_EVERY, StatePairDecider,
    StateTunnelDialer, words,
};
use crate::share::proxy::{Counters, Deps, ModelSource, PeerShared, Upstream};
use crate::state::BusyCounter;

struct IdleModel;

#[async_trait::async_trait]
impl ModelSource for IdleModel {
    async fn current(&self) -> Upstream {
        Upstream::NotLoaded
    }
}

/// Never says what is loaded, so a request to it stays without an answer.
struct SilentModel;

#[async_trait::async_trait]
impl ModelSource for SilentModel {
    async fn current(&self) -> Upstream {
        std::future::pending().await
    }
}

/// Loads a model once told to.
#[derive(Debug, Default)]
struct SlowLoader(tokio::sync::Notify);

impl RemoteModelLoader for SlowLoader {
    fn load_model(&self, _path: String) -> connect::link::BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            self.0.notified().await;
            Ok(())
        })
    }
}

/// A keychain that can be locked.
#[derive(Default)]
struct Keychain {
    locked: AtomicBool,
    kept: store::MemorySecretStore,
}

impl Keychain {
    fn lock(&self, on: bool) {
        self.locked.store(on, Ordering::SeqCst);
    }

    fn open(&self) -> Result<&store::MemorySecretStore, SecretError> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(SecretError::NoAccess("keychain locked".into()));
        }
        Ok(&self.kept)
    }
}

impl SecretStore for Keychain {
    fn get(&self, key: &str) -> Result<Option<String>, SecretError> {
        self.open()?.get(key)
    }
    fn set(&self, key: &str, value: &str) -> Result<(), SecretError> {
        self.open()?.set(key, value)
    }
    fn delete(&self, key: &str) -> Result<(), SecretError> {
        self.open()?.delete(key)
    }
}

#[derive(Debug, Default, Clone)]
struct Awake(Arc<AtomicBool>);

impl AwakeBackend for Awake {
    fn set_awake(&self, awake: bool) {
        self.0.store(awake, Ordering::SeqCst);
    }
}

struct Computer {
    state: Arc<ConnectState>,
    store: store::Store,
    keychain: Arc<Keychain>,
    announcer: Arc<FakeAnnouncer>,
    awake: Awake,
    sink: Arc<NoopSink>,
}

impl Computer {
    fn new() -> Self {
        Self::with_store(store::Store::open_in_memory().unwrap(), Arc::default())
    }

    fn with_store(store: store::Store, keychain: Arc<Keychain>) -> Self {
        Self::with_model(store, keychain, Arc::new(IdleModel))
    }

    fn with_model(
        store: store::Store,
        keychain: Arc<Keychain>,
        model: Arc<dyn ModelSource>,
    ) -> Self {
        let busy = Arc::new(BusyCounter::default());
        let peer_shared = PeerShared::new(Deps {
            model,
            store: store.clone(),
            busy: Arc::clone(&busy),
            counters: Arc::new(Counters::default()),
            pictures: crate::attachments::tests::test_worker("convert"),
        })
        .unwrap();
        let announcer = Arc::new(FakeAnnouncer::new());
        let awake = Awake::default();
        let sink = Arc::new(NoopSink::default());
        let state = ConnectState::new_with(
            store.clone(),
            Arc::clone(&keychain) as Arc<dyn SecretStore>,
            peer_shared,
            busy,
            "0.6.0".into(),
            BindPolicy::LoopbackOnly,
            Some(Arc::clone(&announcer) as Arc<dyn Announcer>),
            PairLimits::default(),
            LinkTimes::default(),
            Arc::clone(&sink) as Arc<dyn ConnectSink>,
            AwakeController::new(Box::new(awake.clone())),
        );
        Self {
            state,
            store,
            keychain,
            announcer,
            awake,
            sink,
        }
    }

    async fn id(&self) -> DeviceId {
        self.state.ensure_node().await.unwrap().device_id()
    }

    fn link(&self, peer: &DeviceId) -> LinkStateKind {
        self.state
            .snapshots_fast
            .lock()
            .unwrap()
            .get(peer)
            .map_or(LinkStateKind::Off, |s| s.state)
    }

    async fn session_count(&self) -> usize {
        self.state.inner.lock().await.sessions.len()
    }

    async fn reaches(&self, peer: &DeviceId, wanted: LinkStateKind) {
        let started = Instant::now();
        while self.link(peer) != wanted {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "link stays {:?}, wanted {wanted:?}",
                self.link(peer)
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Pairs this computer as the guest of a host with `peer`'s id at `addrs`.
    async fn pair_as_guest_of(&self, peer: DeviceId, key: PairKey, addrs: &[SocketAddr]) {
        let paired = self
            .state
            .finish_guest_pairing(Ok(outcome(peer, "Gaming PC", key)), None, addrs, None)
            .await
            .unwrap();
        assert!(paired.ok);
    }

    /// The pairing results sent to the window so far.
    fn pair_results(&self) -> Vec<PairResultDto> {
        self.sink.pair_results.lock().unwrap().clone()
    }

    /// Lets the picker dial `peer` again at once.
    fn skip_backoff(&self, peer: &DeviceId) {
        self.state.redials.lock().unwrap().remove(peer);
    }
}

fn outcome(peer: DeviceId, name: &str, pair_key: PairKey) -> PairOutcome {
    PairOutcome {
        peer,
        name: name.into(),
        pair_key,
    }
}

/// A sharing host and a guest that uses it, paired.
struct Pair {
    host: Computer,
    guest: Computer,
    host_id: DeviceId,
    guest_id: DeviceId,
}

impl Pair {
    async fn new() -> Self {
        Self::with_host(Computer::new()).await
    }

    async fn with_host(host: Computer) -> Self {
        let guest = Computer::new();
        host.state.start_saved().await;
        guest.state.start_saved().await;
        host.state.set_sharing(true).await.unwrap();
        let (host_id, guest_id) = (host.id().await, guest.id().await);
        let key = PairKey::from_bytes([7; 32]);
        host.state
            .on_host_pair_finished(Ok(outcome(guest_id, "MacBook Air", key.clone())))
            .await;
        let addrs = host.state.ensure_node().await.unwrap().bound_sockets();
        guest.pair_as_guest_of(host_id, key, &addrs).await;
        Self {
            host,
            guest,
            host_id,
            guest_id,
        }
    }

    async fn allow_guest(&self, allowed: bool) {
        self.host
            .state
            .set_device_allowed(&self.guest_id.to_hex(), Some(allowed), None, None, None)
            .await
            .unwrap();
    }

    fn dialer(&self) -> StateTunnelDialer {
        StateTunnelDialer {
            state: Arc::downgrade(&self.guest.state),
        }
    }

    /// A tunnel to the host with a key this test knows.
    async fn tunnel(&self) -> DeviceTunnel {
        DeviceTunnel::start(
            self.host_id,
            1,
            "Gaming PC".into(),
            0,
            zeroize::Zeroizing::new("tunnel-key".into()),
            Arc::new(self.dialer()),
        )
        .await
        .unwrap()
    }

    /// Waits until the host runs `count` streams.
    async fn host_streams(&self, count: usize) {
        eventually(|| self.host.state.bridge.active_stream_count() == count).await;
    }

    async fn end(self) {
        self.guest.state.shutdown().await;
        self.host.state.shutdown().await;
    }
}

async fn eventually(reached: impl Fn() -> bool) {
    let started = Instant::now();
    while !reached() {
        assert!(started.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Sends a chat request to `tunnel` and leaves the answer to the caller.
async fn chat_through(tunnel: &DeviceTunnel) -> tokio::net::TcpStream {
    use tokio::io::AsyncWriteExt as _;
    let body = r#"{"model":"x","messages":[{"role":"user","content":"hi"}]}"#;
    let mut stream = tokio::net::TcpStream::connect(tunnel.local_addr())
        .await
        .unwrap();
    stream
        .write_all(
            format!(
                "POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer tunnel-key\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                tunnel.port,
                body.len()
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    stream
}

#[tokio::test(flavor = "multi_thread")]
async fn callers_at_the_same_time_share_one_endpoint_and_one_link() {
    let c = Computer::new();
    let nodes = futures_util::future::join_all((0..8).map(|_| c.state.ensure_node())).await;
    let first = nodes[0].as_ref().unwrap();
    for node in &nodes {
        assert!(Arc::ptr_eq(first, node.as_ref().unwrap()));
    }
    drop(nodes);
    c.state.shutdown().await;

    let pair = Pair::new().await;
    let sessions = futures_util::future::join_all(
        (0..8).map(|_| pair.guest.state.dial_or_get_session(pair.host_id)),
    )
    .await;
    let first = sessions[0].as_ref().unwrap();
    for session in &sessions {
        assert!(Arc::ptr_eq(first, session.as_ref().unwrap()));
    }
    assert_eq!(pair.guest.session_count().await, 1);
    assert!(pair.guest.state.dials.lock().unwrap().is_empty());
    drop(sessions);
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_that_stops_waiting_leaves_the_shared_dial_running() {
    let pair = Pair::new().await;
    let state = Arc::clone(&pair.guest.state);
    let host_id = pair.host_id;
    let first = tokio::spawn(async move { state.dial_or_get_session(host_id).await });
    while pair.guest.state.dials.lock().unwrap().is_empty() && pair.guest.session_count().await == 0
    {
        tokio::task::yield_now().await;
    }
    first.abort();
    let session = pair.guest.state.dial_or_get_session(host_id).await;
    assert!(session.unwrap().is_alive());
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dial_that_fails_never_leaves_the_link_connecting() {
    let pair = Pair::new().await;
    pair.host.state.set_sharing(false).await.unwrap();
    let refused = pair.guest.state.dial_or_get_session(pair.host_id).await;
    assert_eq!(refused.unwrap_err(), LinkError::NotSharing);
    assert_eq!(pair.guest.link(&pair.host_id), LinkStateKind::NotSharing);
    pair.end().await;

    // Nor does an endpoint that cannot start.
    let guest = Computer::new();
    let host = DeviceKey::generate().device_id();
    guest.state.start_saved().await;
    guest
        .pair_as_guest_of(host, PairKey::from_bytes([1; 32]), &[])
        .await;
    guest.keychain.lock(true);
    let failed = guest.state.dial_or_get_session(host).await;
    assert_eq!(failed.unwrap_err(), LinkError::Unreachable);
    assert_eq!(guest.link(&host), LinkStateKind::Unreachable);
    guest.state.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_picker_dials_again_once_the_other_computer_shares_or_allows_again() {
    let pair = Pair::new().await;
    let guest = &pair.guest;

    pair.host.state.set_sharing(false).await.unwrap();
    assert_eq!(guest.state.model_options().len(), 1);
    guest
        .reaches(&pair.host_id, LinkStateKind::NotSharing)
        .await;

    // Not at once: the failed dial's own status event makes the picker ask again.
    let now = Instant::now();
    assert!(!guest.state.may_redial(&pair.host_id, now));
    assert!(
        guest
            .state
            .may_redial(&pair.host_id, now + Duration::from_secs(1))
    );

    pair.host.state.set_sharing(true).await.unwrap();
    guest.skip_backoff(&pair.host_id);
    guest.state.model_options();
    guest.reaches(&pair.host_id, LinkStateKind::Connected).await;

    // Switched off here is "not allowed", also for the endpoint that starts knowing it so.
    pair.allow_guest(false).await;
    guest
        .reaches(&pair.host_id, LinkStateKind::NotAllowed)
        .await;
    pair.allow_guest(true).await;
    guest.skip_backoff(&pair.host_id);
    guest.state.model_options();
    guest.reaches(&pair.host_id, LinkStateKind::Connected).await;
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_switched_off_before_the_restart_is_not_told_it_was_removed() {
    let pair = Pair::new().await;
    pair.allow_guest(false).await;
    pair.host.state.shutdown().await;

    let restarted = Computer::with_store(pair.host.store.clone(), Arc::clone(&pair.host.keychain));
    restarted.state.start_saved().await;
    let addrs = restarted.state.ensure_node().await.unwrap().bound_sockets();
    pair.guest
        .state
        .ensure_node()
        .await
        .unwrap()
        .remember_peer_addrs(pair.host_id, &addrs);
    let refused = pair.guest.state.dial_or_get_session(pair.host_id).await;
    assert_eq!(refused.unwrap_err(), LinkError::NotAllowed);
    restarted.state.shutdown().await;
    pair.guest.state.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_again_or_switching_on_forgets_the_last_refusal() {
    let guest = Computer::new();
    guest.state.start_saved().await;
    let host = DeviceKey::generate().device_id();
    let key = PairKey::from_bytes([3; 32]);
    guest.pair_as_guest_of(host, key.clone(), &[]).await;

    guest
        .state
        .record_guest_link_error(host, &LinkError::Removed);
    guest.pair_as_guest_of(host, key, &[]).await;
    assert_eq!(guest.link(&host), LinkStateKind::Off);

    guest
        .state
        .record_guest_link_error(host, &LinkError::NotAllowed);
    for on in [false, true] {
        guest
            .state
            .set_device_allowed(&host.to_hex(), None, Some(on), None, None)
            .await
            .unwrap();
    }
    assert_eq!(guest.link(&host), LinkStateKind::Off);
    guest.state.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_computer_switched_off_during_its_dial_keeps_no_link() {
    let pair = Pair::new().await;
    for _ in 0..5 {
        let hex = pair.host_id.to_hex();
        let (_, off) = tokio::join!(
            pair.guest.state.dial_or_get_session(pair.host_id),
            pair.guest
                .state
                .set_device_allowed(&hex, None, Some(false), None, None)
        );
        off.unwrap();
        assert_eq!(pair.guest.session_count().await, 0);
        assert_eq!(pair.guest.link(&pair.host_id), LinkStateKind::Off);
        pair.guest
            .state
            .set_device_allowed(&hex, None, Some(true), None, None)
            .await
            .unwrap();
    }
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_link_marked_lost_by_one_request_is_shown_connected_again() {
    let pair = Pair::new().await;
    let guest = &pair.guest;
    let session = guest.state.dial_or_get_session(pair.host_id).await.unwrap();
    guest
        .state
        .record_guest_link_error(pair.host_id, &LinkError::StreamTimeout);
    assert_eq!(guest.link(&pair.host_id), LinkStateKind::Unreachable);

    let again = guest.state.dial_or_get_session(pair.host_id).await.unwrap();
    assert!(Arc::ptr_eq(&session, &again));
    assert_eq!(guest.link(&pair.host_id), LinkStateKind::Connected);
    drop((session, again));
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn switching_sharing_off_ends_the_links_that_are_open() {
    let pair = Pair::new().await;
    let session = pair
        .guest
        .state
        .dial_or_get_session(pair.host_id)
        .await
        .unwrap();
    // A request that never ends its header keeps a stream running on the host.
    let (mut send, _recv) = session
        .open_http_stream(Duration::from_secs(5))
        .await
        .unwrap();
    send.write_all(b"POST /v1/chat/completions HTTP/1.1\r\n")
        .await
        .unwrap();
    let started = Instant::now();
    while pair.host.state.bridge.active_stream_count() == 0 {
        assert!(started.elapsed() < Duration::from_secs(5));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(pair.host.awake.0.load(Ordering::SeqCst));

    pair.host.state.set_sharing(false).await.unwrap();
    pair.guest
        .reaches(&pair.host_id, LinkStateKind::NotSharing)
        .await;
    assert!(!session.is_alive());
    let started = Instant::now();
    while pair.host.state.bridge.active_stream_count() != 0 {
        assert!(started.elapsed() < Duration::from_secs(5));
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(!pair.host.awake.0.load(Ordering::SeqCst));
    drop(session);
    pair.end().await;
}

#[tokio::test]
async fn announcements_are_renewed_when_their_name_runs_out_or_the_address_changes() {
    let host = Computer::new();
    host.state.start_saved().await;
    host.state.set_sharing(true).await.unwrap();
    let guest = DeviceKey::generate().device_id();
    host.state
        .on_host_pair_finished(Ok(outcome(guest, "Laptop", PairKey::from_bytes([5; 32]))))
        .await;
    let withdrawn = || host.announcer.unregistered_names().len();
    let announced = host.announcer.active_records().len();
    assert!(announced > 0);

    // Nothing changed: the tick leaves them alone.
    let before = withdrawn();
    let (epoch, addrs) = host.state.announced.lock().unwrap().clone().unwrap();
    host.state.housekeep_tick(Instant::now()).await;
    // Unless the ten minutes ended just now.
    if host.state.announced.lock().unwrap().as_ref().unwrap().0 == epoch {
        assert_eq!(withdrawn(), before);
    }

    let old_address = SocketAddr::from(([192, 168, 1, 9], 50_000));
    for stale in [(epoch - 1, addrs), (epoch, vec![old_address])] {
        let before = withdrawn();
        *host.state.announced.lock().unwrap() = Some(stale);
        host.state.housekeep_tick(Instant::now()).await;
        assert_eq!(withdrawn(), before + announced);
        assert_eq!(host.announcer.active_records().len(), announced);
    }

    host.state.set_sharing(false).await.unwrap();
    assert!(host.announcer.active_records().is_empty());
    assert!(host.state.announced.lock().unwrap().is_none());
    host.state.shutdown().await;
}

#[tokio::test]
async fn sharing_that_could_not_start_is_not_left_on() {
    let host = Computer::new();
    host.state.start_saved().await;
    host.keychain.lock(true);
    assert!(host.state.set_sharing(true).await.is_err());
    assert!(!host.state.status_dto().await.sharing);
    assert!(!load_settings(&host.store).await.sharing);
    assert!(!host.state.sharing_fast());

    host.keychain.lock(false);
    assert!(host.state.set_sharing(true).await.unwrap().sharing);
    assert!(host.state.has_running_node().await);
    host.state.shutdown().await;
}

#[tokio::test]
async fn sharing_left_on_starts_later_when_it_could_not_at_launch() {
    let store = store::Store::open_in_memory().unwrap();
    let mut saved = load_settings(&store).await;
    saved.sharing = true;
    super::settings::save_settings(&store, &saved)
        .await
        .unwrap();
    let keychain = Arc::<Keychain>::default();
    keychain.lock(true);
    let host = Computer::with_store(store, Arc::clone(&keychain));
    host.state.start_saved().await;
    assert!(!host.state.has_running_node().await);
    let shown = host.state.status_dto().await;
    assert!(shown.sharing);
    assert_eq!(shown.state, ConnectStateKindDto::Off, "nothing listens");
    // On a network Windows treats as public, that is what is said: it needs fixing anyway.
    host.state.platform.refresh_profile_with(true);
    let shown = host.state.status_dto().await;
    assert_eq!(shown.state, ConnectStateKindDto::Blocked);
    assert_eq!(
        shown.blocked_reason,
        Some(ConnectBlockedReasonDto::PublicProfile)
    );
    host.state.platform.refresh_profile_with(false);

    keychain.lock(false);
    let launched = *host.state.last_repair.lock().unwrap();
    host.state.housekeep_tick(launched).await;
    assert!(!host.state.has_running_node().await, "tried again too soon");
    host.state.housekeep_tick(launched + REPAIR_EVERY).await;
    assert!(host.state.has_running_node().await);
    assert_eq!(
        host.state.status_dto().await.state,
        ConnectStateKindDto::Ready
    );
    host.state.shutdown().await;
}

#[tokio::test]
async fn a_tunnel_whose_port_is_taken_moves_to_a_free_one() {
    let guest = Computer::new();
    guest.state.start_saved().await;
    let host = DeviceKey::generate().device_id();
    guest
        .pair_as_guest_of(host, PairKey::from_bytes([4; 32]), &[])
        .await;
    guest.state.shutdown().await;
    let before = load_devices(&guest.store).await.remove(0);
    let taken = before.tunnel_port.unwrap();
    let _other_program = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, taken))
        .await
        .unwrap();

    let restarted = Computer::with_store(guest.store.clone(), Arc::clone(&guest.keychain));
    restarted.state.start_saved().await;
    let port = restarted.state.inner.lock().await.tunnels[&host].port;
    assert_ne!(port, taken);
    let after = load_devices(&restarted.store).await.remove(0);
    assert_eq!(after.tunnel_port, Some(port));
    assert_eq!(after.provider_id, before.provider_id);
    let row = restarted
        .store
        .get_provider(store::ProviderId(after.provider_id.unwrap()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.base_url, tunnel_base_url(port));

    // Starts at the same time do not take each other's port.
    let tunnel = restarted.state.inner.lock().await.tunnels.remove(&host);
    tunnel.unwrap().stop().await;
    futures_util::future::join_all((0..4).map(|_| restarted.state.ensure_tunnel_for(&after))).await;
    assert_eq!(restarted.state.inner.lock().await.tunnels[&host].port, port);
    restarted.state.shutdown().await;
}

#[tokio::test]
async fn switches_that_could_not_be_saved_stay_as_they_were() {
    let c = Computer::new();
    c.state.start_saved().await;
    let peer = DeviceKey::generate().device_id();
    // Paired as the host: no provider and no tunnel key yet.
    c.state
        .on_host_pair_finished(Ok(outcome(peer, "Laptop", PairKey::from_bytes([6; 32]))))
        .await;
    c.keychain.lock(true);
    let refused = c
        .state
        .set_device_allowed(&peer.to_hex(), None, Some(true), Some(true), None)
        .await;
    assert!(refused.is_err());
    let shown = c.state.status_dto().await.devices.remove(0);
    assert!(!shown.i_use_theirs && !shown.lend_memory);
    let saved = load_devices(&c.store).await.remove(0);
    assert!(!saved.i_use_theirs && !saved.lend_memory);
    assert_eq!(*c.state.devices_fast.lock().unwrap(), vec![saved]);
    c.state.shutdown().await;
}

#[tokio::test]
async fn a_paired_computers_other_uses_count_for_auto_stop() {
    let host = Computer::new();
    host.state.start_saved().await;
    host.state.set_sharing(true).await.unwrap();
    let long_ago = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .expect("the clock runs for a second");
    *host.state.last_peer_activity.lock().unwrap() = long_ago;
    host.state.note_peer_activity();
    assert!(*host.state.last_peer_activity.lock().unwrap() > long_ago);
    host.state.shutdown().await;
}

#[tokio::test]
async fn lent_memory_keeps_the_computer_awake() {
    let host = Computer::new();
    host.state.lending_changed(1);
    assert!(host.awake.0.load(Ordering::SeqCst));
    // A request that ends meanwhile does not let it sleep.
    host.state.refresh_awake();
    assert!(host.awake.0.load(Ordering::SeqCst));
    host.state.stop_all_lending().await;
    assert!(!host.awake.0.load(Ordering::SeqCst));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_load_on_the_other_computer_does_not_lose_the_link() {
    let pair = Pair::new().await;
    let loader = Arc::<SlowLoader>::default();
    let bridge = &pair.host.state.bridge;
    bridge.set_loader(Arc::clone(&loader) as Arc<dyn RemoteModelLoader>);
    bridge.set_allow_remote_load(true);
    let offered = bridge.refresh_status(&HostRuntimeSnapshot {
        loadable_models: vec![LocalChatModelCandidate {
            path: "/models/big.gguf".into(),
            display_name: "Big".into(),
            size_bytes: 40_000_000_000,
        }],
        ..Default::default()
    });
    let key = offered.can_load.unwrap().remove(0).key;
    let dialer = pair.dialer();
    let load = |wait_ms: u64| {
        request_remote_load_within(
            &dialer,
            pair.host_id,
            "Gaming PC",
            key.clone(),
            Duration::from_millis(wait_ms),
        )
    };

    // Longer than the wait: slow, but still connected.
    let slow = load(200).await;
    assert!(!slow.ok);
    assert_eq!(slow.reason, Some(words::err_busy("Gaming PC")));
    assert_eq!(pair.guest.link(&pair.host_id), LinkStateKind::Connected);

    // Within the wait: the answer that comes at the end of the load counts.
    let (loaded, ()) = tokio::join!(load(20_000), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        loader.0.notify_one();
    });
    assert!(loaded.ok, "{:?}", loaded.reason);

    // Sharing switched off there meanwhile: said at once, and as what it is.
    let (stopped, ()) = tokio::join!(load(600_000), async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        pair.host.state.set_sharing(false).await.unwrap();
    });
    assert!(!stopped.ok);
    assert_eq!(stopped.reason, Some(words::err_not_sharing("Gaming PC")));
    pair.guest
        .reaches(&pair.host_id, LinkStateKind::NotSharing)
        .await;
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_request_too_many_is_told_the_other_computer_is_busy() {
    use tokio::io::AsyncReadExt as _;
    let pair = Pair::new().await;
    let tunnel = pair.tunnel().await;
    let session = pair
        .guest
        .state
        .dial_or_get_session(pair.host_id)
        .await
        .unwrap();
    let mut open = Vec::new();
    for _ in 1..connect::limits::MAX_BI_STREAMS {
        let mut stream = session
            .open_http_stream(Duration::from_secs(5))
            .await
            .unwrap();
        stream.0.write_all(b"POST ").await.unwrap();
        open.push(stream);
    }

    let mut answer = String::new();
    chat_through(&tunnel)
        .await
        .read_to_string(&mut answer)
        .await
        .unwrap();
    assert!(answer.starts_with("HTTP/1.1 429"), "{answer}");
    assert!(answer.contains("\"computer_busy\""), "{answer}");
    assert!(answer.contains(&words::err_busy("Gaming PC")), "{answer}");
    assert_eq!(pair.guest.link(&pair.host_id), LinkStateKind::Connected);

    drop((open, session));
    tunnel.stop().await;
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_stopped_before_its_answer_leaves_no_cut_off_cause_behind() {
    let store = store::Store::open_in_memory().unwrap();
    let host = Computer::with_model(store, Arc::default(), Arc::new(SilentModel));
    let pair = Pair::with_host(host).await;
    let host_loads = |name: &str| {
        pair.host.state.bridge.refresh_status(&HostRuntimeSnapshot {
            loaded_name: Some(name.into()),
            loaded_ctx: 8192,
            ..Default::default()
        });
    };
    host_loads("Model A");
    let tunnel = pair.tunnel().await;
    let session = pair
        .guest
        .state
        .dial_or_get_session(pair.host_id)
        .await
        .unwrap();
    let mut seen = session.subscribe();

    // One that is still running learns why it is about to be cut off.
    let running = chat_through(&tunnel).await;
    pair.host_streams(1).await;
    host_loads("Model B");
    let mut cause = None;
    let started = Instant::now();
    while cause.is_none() {
        assert!(started.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(5)).await;
        cause = tunnel.take_cutoff_cause();
    }
    assert_eq!(cause, Some(super::tunnel::CutOffCause::ModelChanged));

    // Stopped: a later change of model is no longer about it.
    drop(running);
    pair.host_streams(0).await;
    host_loads("Model C");
    seen.wait_for(|s| s.status.model.as_ref().is_some_and(|m| m.name == "Model C"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(tunnel.take_cutoff_cause(), None);

    drop((seen, session));
    tunnel.stop().await;
    pair.end().await;
}

/// Lends a port where nothing answers, to everyone who asks.
#[derive(Debug)]
struct LendsToAll;

impl RpcHost for LendsToAll {
    fn engine(&self) -> &str {
        engine_tag()
    }
    fn admit(&self, _peer: DeviceId) -> connect::link::BoxFuture<'_, Result<RpcGrant, String>> {
        Box::pin(async {
            Ok(RpcGrant {
                port: 9,
                free_bytes: None,
            })
        })
    }
    fn ended(&self, _report: RpcReport) {}
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_that_is_no_longer_lent_ends_the_other_computers_tunnel() {
    let host = Computer::new();
    host.state.memory.hosts.lock().unwrap().rpc = Some(Arc::new(LendsToAll));
    let pair = Pair::with_host(host).await;
    let (host, guest) = (&pair.host.state, &pair.guest.state);
    let host_hex = pair.host_id.to_hex();
    guest
        .set_device_allowed(&host_hex, None, None, None, Some(true))
        .await
        .unwrap();

    for stop_all in [false, true] {
        let borrowed = guest.borrow_memory().await;
        assert!(matches!(borrowed, BorrowOutcome::Connected(_)));
        assert!(guest.has_active_memory().await);
        if stop_all {
            host.stop_all_lending().await;
        } else {
            // Lending switched off; the computer may still use this one's model.
            host.set_device_allowed(&pair.guest_id.to_hex(), None, None, Some(false), None)
                .await
                .unwrap();
        }
        // Far sooner than a dead connection would be noticed.
        let started = Instant::now();
        while guest.has_active_memory().await {
            assert!(started.elapsed() < Duration::from_secs(5));
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
    pair.end().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_while_the_other_computer_decides_pairs_nothing() {
    let (host, guest) = (Computer::new(), Computer::new());
    host.state.start_saved().await;
    guest.state.start_saved().await;

    for by_code in [false, true] {
        guest.sink.pair_results.lock().unwrap().clear();
        host.sink.pair_results.lock().unwrap().clear();
        host.sink.pair_requests.lock().unwrap().clear();
        let shown = host.state.open_pair_window().await.unwrap();
        let host_node = host.state.ensure_node().await.unwrap();
        let host_id = host_node.device_id();
        guest
            .state
            .inner
            .lock()
            .await
            .nearby_cache
            .insert(host_id, host_node.bound_sockets());
        let state = Arc::clone(&guest.state);
        let pairing = tokio::spawn(async move {
            if by_code {
                state.pair_with_code(&host_id.to_hex(), &shown.code).await
            } else {
                state.pair_with_qr(&shown.text).await
            }
        });
        // The other computer asks its user, who does not answer.
        eventually(|| !host.sink.pair_requests.lock().unwrap().is_empty()).await;
        // The late clean-up of a code nobody sees any more leaves this try alone.
        guest.state.cancel_pair_window().await;
        assert!(guest.state.guest_pairing.lock().unwrap().is_some());
        assert!(!pairing.is_finished());
        guest.state.cancel_pairing().await;
        let answer = tokio::time::timeout(Duration::from_secs(5), pairing)
            .await
            .expect("cancelled at once")
            .unwrap()
            .unwrap();
        assert!(!answer.ok);
        assert_eq!(answer.reason, Some(ConnectPairReasonDto::Declined));
        assert!(guest.state.guest_pairing.lock().unwrap().is_none());

        // The other computer sees it leave, and its question ends.
        eventually(|| !host.pair_results().is_empty()).await;
        let told = host.pair_results().remove(0);
        assert!(!told.ok);
        assert_eq!(told.request_ended, Some(true));
        // Its user's late yes pairs nothing.
        host.state.answer_pair_request(true);
        assert!(load_devices(&host.store).await.is_empty());
        assert!(load_devices(&guest.store).await.is_empty());
        // Only the numbers to compare were sent to the window here, no result.
        for sent in guest.pair_results() {
            assert!(sent.check.is_some() && sent.reason.is_none() && !sent.ok);
            assert_eq!(sent.request_ended, Some(false));
        }
    }

    // One that is not cancelled still pairs.
    host.sink.pair_requests.lock().unwrap().clear();
    let shown = host.state.open_pair_window().await.unwrap();
    let state = Arc::clone(&guest.state);
    let pairing = tokio::spawn(async move { state.pair_with_qr(&shown.text).await });
    eventually(|| !host.sink.pair_requests.lock().unwrap().is_empty()).await;
    host.state.answer_pair_request(true);
    let paired = pairing.await.unwrap().unwrap();
    assert!(paired.ok);
    assert_eq!(load_devices(&guest.store).await.len(), 1);
    assert!(guest.state.guest_pairing.lock().unwrap().is_none());
    guest.state.shutdown().await;
    host.state.shutdown().await;
}

#[tokio::test]
async fn only_a_result_that_ends_the_question_on_screen_says_so() {
    let host = Computer::new();
    host.state.start_saved().await;
    let decider = StatePairDecider {
        pending: Arc::clone(&host.state.pending_prompt),
        sink: Arc::clone(&host.sink) as Arc<dyn ConnectSink>,
    };
    let ask = || {
        decider.ask(HostPairPrompt {
            guest_id: DeviceKey::generate().device_id(),
            guest_name: "Laptop".into(),
            check_code: connect::sas::CheckCode::from_exporter_bytes([1; 4]),
        })
    };
    let ended = |refusal| async {
        host.state.on_host_pair_finished(Err(refusal)).await;
        host.pair_results().pop().unwrap().request_ended
    };

    // Yet another computer fails while the question waits: it stays, and can be answered.
    let mut asked = ask();
    assert_eq!(ended(PairRefusal::Unreachable).await, Some(false));
    assert_eq!(ended(PairRefusal::TimedOut).await, Some(false));
    host.state.answer_pair_request(true);
    assert_eq!(asked.try_recv(), Ok(true));
    assert_eq!(ended(PairRefusal::Unreachable).await, Some(true));

    // Nobody answered in time.
    drop(ask());
    assert_eq!(ended(PairRefusal::TimedOut).await, Some(true));
    assert!(host.state.pending_prompt.lock().unwrap().is_none());

    // Taken back here, with the question still on screen.
    let _asked = ask();
    host.state.cancel_pair_window().await;
    assert_eq!(ended(PairRefusal::Declined).await, Some(true));
    host.state.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn every_dial_to_another_computer_is_listed_as_a_contact() {
    let guest = Computer::new();
    guest.state.start_saved().await;
    let listed = |host: &str| {
        net::contacts()
            .iter()
            .any(|c| c.reason == net::Reason::MyComputers && c.host == host)
    };
    // Addresses nothing answers at: only the note counts, so each dial is dropped after it.
    let brief = Duration::from_millis(300);
    let key = PairKey::from_bytes([8; 32]);
    let pair_at = |ip: &'static str| {
        let (guest, key) = (&guest, key.clone());
        async move {
            let peer = DeviceKey::generate().device_id();
            let addr = SocketAddr::new(ip.parse().unwrap(), 50_000);
            guest.pair_as_guest_of(peer, key, &[addr]).await;
            assert!(!listed(ip), "pairing's own save dials nobody");
            peer
        }
    };

    let link = pair_at("10.99.1.1").await;
    let _ = tokio::time::timeout(brief, guest.state.dial_or_get_session(link)).await;
    assert!(listed("10.99.1.1"));

    let media = pair_at("10.99.1.2").await.to_hex();
    let _ = tokio::time::timeout(brief, guest.state.list_engines(&media)).await;
    assert!(listed("10.99.1.2"));

    let memory = pair_at("10.99.1.3").await.to_hex();
    guest
        .state
        .set_device_allowed(&memory, None, None, None, Some(true))
        .await
        .unwrap();
    let _ = tokio::time::timeout(brief, guest.state.borrow_memory()).await;
    assert!(listed("10.99.1.3"));

    let near = DeviceKey::generate().device_id();
    let addr = SocketAddr::from(([10, 99, 1, 4], 50_000));
    let mut inner = guest.state.inner.lock().await;
    inner.nearby_cache.insert(near, vec![addr]);
    drop(inner);
    let near = near.to_hex();
    let _ = tokio::time::timeout(brief, guest.state.pair_with_code(&near, "123456")).await;
    assert!(listed("10.99.1.4"));

    let qr = connect::payload::QrPayload::new_with_relay(
        DeviceKey::generate().device_id(),
        [3; 16],
        u32::MAX - 1000,
        vec![SocketAddr::from(([10, 99, 1, 5], 50_000))],
        None,
    )
    .encode();
    let _ = tokio::time::timeout(brief, guest.state.pair_with_qr(&qr)).await;
    assert!(listed("10.99.1.5"));
    guest.state.shutdown().await;
}
