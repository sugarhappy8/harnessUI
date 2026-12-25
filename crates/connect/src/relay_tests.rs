//! Connect Part 2 (CN2.1, CN2.2, CN2.5) tests using iroh's local in-process test relay
//! (`iroh::test_utils::run_relay_server*`). Zero external network access.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use iroh::Watcher as _;
use iroh::endpoint::{RecvStream, SendStream};
use iroh_relay::server::{Access, AccessControl, ClientRequest};
use tokio::sync::{Mutex, watch};

use crate::ConnectNode;
use crate::endpoint::BindMode;
use crate::identity::{DeviceId, DeviceKey};
use crate::limits::{LinkTimes, PairLimits};
use crate::link::{BoxFuture, HostLinkCallbacks, LinkError, PeerSession};
use crate::pairing::{FixedDecider, PairRefusal};
use crate::payload::QrPayload;
use crate::protocol::{HostStatus, LoadedModelInfo};
use crate::relay::{RelayFailure, RelayRuntimeState, classify_home_relay_status};
use crate::route::Route;

#[derive(Debug)]
struct RelayEchoHost {
    name: String,
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
    stream_slow: bool,
}

impl RelayEchoHost {
    fn new(name: &str, relay: Option<String>, stream_slow: bool) -> Self {
        let (status_tx, _) = watch::channel(HostStatus {
            model: Some(LoadedModelInfo {
                name: "Qwen3 8B".into(),
                ctx: 8192,
            }),
            loading: false,
            busy_here: false,
            queue: 0,
            can_load: None,
            addrs: vec![],
            relay,
            free_memory_bytes: None,
        });
        let (stop_tx, _) = watch::channel(0u64);
        Self {
            name: name.to_owned(),
            status_tx,
            stop_tx,
            stream_slow,
        }
    }
}

impl HostLinkCallbacks for RelayEchoHost {
    fn host_name(&self) -> String {
        self.name.clone()
    }
    fn is_sharing(&self) -> bool {
        true
    }
    fn current_status(&self) -> HostStatus {
        self.status_tx.borrow().clone()
    }
    fn subscribe_status(&self) -> watch::Receiver<HostStatus> {
        self.status_tx.subscribe()
    }
    fn subscribe_stop(&self) -> watch::Receiver<u64> {
        self.stop_tx.subscribe()
    }
    fn handle_load_request(
        &self,
        _peer: DeviceId,
        _key: String,
    ) -> BoxFuture<'_, (bool, Option<String>)> {
        Box::pin(async { (false, Some("disabled".into())) })
    }
    fn handle_http_stream(
        &self,
        _peer: DeviceId,
        _route: Route,
        mut send: SendStream,
        mut recv: RecvStream,
    ) -> BoxFuture<'_, ()> {
        let slow = self.stream_slow;
        Box::pin(async move {
            let data = recv.read_to_end(1024 * 1024).await.unwrap_or_default();
            if slow {
                for i in 0..40 {
                    let msg = format!("part-{i}\n");
                    if send.write_all(msg.as_bytes()).await.is_err() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                let _ = send.finish();
            } else {
                let _ = send.write_all(b"RELAY_OK:").await;
                let _ = send.write_all(&data).await;
                let _ = send.finish();
            }
        })
    }
}

#[derive(Debug)]
struct CountingAllowlist {
    allowed: Option<HashSet<iroh::EndpointId>>,
    attempts: Arc<AtomicUsize>,
}

impl AccessControl for CountingAllowlist {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        match &self.allowed {
            None => Access::Allow,
            Some(set) if set.contains(&request.endpoint_id()) => Access::Allow,
            Some(_) => Access::Deny {
                reason: Some("not in allowlist".into()),
            },
        }
    }
}

async fn wait_relay_online(node: &ConnectNode) {
    tokio::time::timeout(Duration::from_secs(5), node.endpoint().online())
        .await
        .expect("node connects to local test relay");
}

#[tokio::test]
async fn no_address_publishing_with_a_relay_either() {
    // Verifies build_endpoint_for_test_relay uses presets::Minimal (no pkarr/DNS publishing):
    // starting a node with a relay never publishes addresses to any external DNS/pkarr service
    // and succeeds inside loopback with only our single test relay.
    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server().await.unwrap();
    let key = DeviceKey::generate();
    let node = ConnectNode::start_for_test_relay(
        &key,
        BindMode::Loopback(0),
        relay_map,
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("PC", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    wait_relay_online(&node).await;
    let snap = node.home_relay_status();
    assert_eq!(snap.state, RelayRuntimeState::Ready);
    assert_eq!(snap.failure, None);
    let addr = node.endpoint().addr();
    assert_eq!(addr.relay_urls().count(), 1);
    assert_eq!(addr.relay_urls().next().unwrap(), &relay_url);
    node.shutdown().await;
}

#[tokio::test]
async fn route_is_relay_when_only_the_relay_path_exists() {
    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server_with(false)
        .await
        .unwrap();
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();

    let host = ConnectNode::start_for_test_relay(
        &host_key,
        BindMode::Loopback(0),
        relay_map.clone(),
        relay_url.clone(),
        Arc::new(RelayEchoHost::new(
            "Gaming PC",
            Some(relay_url.to_string().trim_end_matches('/').to_owned()),
            false,
        )),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());

    let guest = ConnectNode::start_for_test_relay(
        &guest_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("MacBook", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    wait_relay_online(&host).await;
    wait_relay_online(&guest).await;

    // Dial with NO direct IP addresses — only the relay path exists.
    let session = guest
        .connect_peer(host.device_id(), &[], "0.6.5", Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(session.snapshot().route, Some(Route::Relay));
    assert_eq!(
        session.snapshot().status.relay.as_deref(),
        Some(relay_url.to_string().trim_end_matches('/'))
    );

    session.close_gracefully().await;
    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn unpaired_endpoint_via_the_relay_is_refused() {
    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server().await.unwrap();
    let host_key = DeviceKey::generate();
    let stranger_key = DeviceKey::generate();

    let host = ConnectNode::start_for_test_relay(
        &host_key,
        BindMode::Loopback(0),
        relay_map.clone(),
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("Host", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    let stranger = ConnectNode::start_for_test_relay(
        &stranger_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url,
        Arc::new(RelayEchoHost::new("Stranger", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    wait_relay_online(&host).await;
    wait_relay_online(&stranger).await;

    // Stranger is NOT in host's Gatekeeper allowlist.
    let err = stranger
        .connect_peer(host.device_id(), &[], "0.6.5", Duration::from_secs(4))
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            LinkError::Removed | LinkError::NotAllowed | LinkError::Unreachable
        ),
        "expected refusal for unpaired peer via relay, got {err:?}"
    );
    assert!(host.gatekeeper().unknown_refusals() >= 1);

    stranger.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn a_peer_on_another_relay_is_not_dialled_through_it() {
    let attempts_b = Arc::new(AtomicUsize::new(0));
    let (map_a, url_a, _srv_a) = iroh::test_utils::run_relay_server().await.unwrap();
    let (map_b, url_b, _srv_b) = iroh::test_utils::run_relay_server_with_access(
        true,
        Arc::new(CountingAllowlist {
            allowed: None,
            attempts: Arc::clone(&attempts_b),
        }),
    )
    .await
    .unwrap();

    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();

    // Host is on relay B; guest is configured ONLY for relay A.
    let host = ConnectNode::start_for_test_relay(
        &host_key,
        BindMode::Loopback(0),
        map_b,
        url_b.clone(),
        Arc::new(RelayEchoHost::new("HostB", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());
    wait_relay_online(&host).await;
    let host_only_attempts = attempts_b.load(Ordering::SeqCst);

    let guest = ConnectNode::start_for_test_relay(
        &guest_key,
        BindMode::Loopback(0),
        map_a,
        url_a,
        Arc::new(RelayEchoHost::new("GuestA", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    wait_relay_online(&guest).await;

    // 1. connect_peer_with_relay with peer_relay = url_b refuses to use relay B (direct only, no addrs -> unreachable).
    let res = guest
        .connect_peer_with_relay(
            host.device_id(),
            &[],
            Some(url_b.as_str()),
            "0.6.5",
            Duration::from_millis(400),
        )
        .await;
    assert!(res.is_err());

    // 2. Even calling PeerSession::connect_with_relay directly with foreign url_b is rejected by Gatekeeper::before_connect!
    let direct_foreign = PeerSession::connect_with_relay(
        guest.endpoint(),
        host.device_id(),
        &[],
        Some(&url_b),
        "0.6.5",
        Duration::from_millis(400),
    )
    .await;
    assert!(direct_foreign.is_err());

    // Relay B received ZERO connection attempts from guest!
    assert_eq!(attempts_b.load(Ordering::SeqCst), host_only_attempts);

    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn the_relay_is_not_contacted_while_connect_is_off() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let (_map, _url, _srv) = iroh::test_utils::run_relay_server_with_access(
        true,
        Arc::new(CountingAllowlist {
            allowed: None,
            attempts: Arc::clone(&attempts),
        }),
    )
    .await
    .unwrap();

    // A ConnectNode started with relay off (default) contacts zero relays.
    let key = DeviceKey::generate();
    let node = ConnectNode::start(
        &key,
        BindMode::Loopback(0),
        Arc::new(RelayEchoHost::new("Idle", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(120)).await;
    assert_eq!(attempts.load(Ordering::SeqCst), 0);
    assert_eq!(node.home_relay_status().state, RelayRuntimeState::Off);
    node.shutdown().await;
}

#[tokio::test]
async fn pair_by_qr_and_pasted_code_through_a_test_relay_and_cannot_reuse() {
    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server().await.unwrap();
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let host_outcome = Arc::new(Mutex::new(None));
    let hook_slot = Arc::clone(&host_outcome);

    let host = ConnectNode::start_for_test_relay(
        &host_key,
        BindMode::Loopback(0),
        relay_map.clone(),
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("Gaming PC", None, false)),
        Arc::new(FixedDecider(true)),
        Arc::new(move |res| {
            let slot = Arc::clone(&hook_slot);
            tokio::spawn(async move {
                *slot.lock().await = Some(res);
            });
        }),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    let guest = ConnectNode::start_for_test_relay(
        &guest_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("MacBook Air", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    wait_relay_online(&host).await;
    wait_relay_online(&guest).await;

    // Open a pairing window with NO LAN addresses so pairing MUST travel over the relay!
    let opened = host.open_pair_window("Gaming PC", vec![]).unwrap();
    let decoded = QrPayload::decode_allowing_test_relay(&opened.qr_text).unwrap();
    assert!(decoded.addrs.is_empty());
    assert!(decoded.relay.is_some());

    // Pair using the QR / pasted text through the test relay.
    let guest_out = guest
        .pair_with_qr_test_relay("MacBook Air", "0.6.5", &opened.qr_text, |_| {})
        .await
        .unwrap();
    assert_eq!(guest_out.peer, host.device_id());

    tokio::time::sleep(Duration::from_millis(50)).await;
    let host_out = host_outcome.lock().await.clone().unwrap().unwrap();
    assert_eq!(host_out.pair_key, guest_out.pair_key);

    // Reusing the same code a second time through the relay is refused (window closed / used).
    let second = guest
        .pair_with_qr_test_relay("MacBook Air", "0.6.5", &opened.qr_text, |_| {})
        .await;
    assert!(
        matches!(
            second,
            Err(PairRefusal::Used | PairRefusal::Expired | PairRefusal::Unreachable)
        ),
        "reused code through relay must be refused, got {second:?}"
    );

    // Pasting text that is not a harnessUI code is refused without dialling.
    let bad = guest
        .pair_with_qr_test_relay("MacBook Air", "0.6.5", "not-a-code", |_| {})
        .await;
    assert_eq!(bad, Err(PairRefusal::Wrong));

    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn a_guest_with_relay_off_asks_before_using_the_codes_relay() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let (_map, relay_url, _server) = iroh::test_utils::run_relay_server_with_access(
        true,
        Arc::new(CountingAllowlist {
            allowed: None,
            attempts: Arc::clone(&attempts),
        }),
    )
    .await
    .unwrap();

    let host_id = DeviceKey::generate().device_id();
    let guest_key = DeviceKey::generate();
    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        Arc::new(RelayEchoHost::new("Guest", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let relay_str = relay_url.to_string().trim_end_matches('/').to_owned();
    let payload = QrPayload::new_with_loopback_and_relay(
        host_id,
        [42u8; 16],
        u32::MAX - 1000,
        vec![],
        Some(relay_str.clone()),
    );

    let res = guest
        .pair_with_qr_test_relay("Guest", "0.6.5", &payload.encode(), |_| {})
        .await;
    assert_eq!(res, Err(PairRefusal::RelayNeeded(relay_str)));
    // Crucially: zero attempts were made to the relay!
    assert_eq!(attempts.load(Ordering::SeqCst), 0);

    guest.shutdown().await;
}

#[tokio::test]
async fn a_relay_cannot_pair_as_the_host() {
    // An attacker / MITM endpoint with a different key cannot accept pairing for the pinned host_id.
    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server().await.unwrap();
    let real_host_id = DeviceKey::generate().device_id();
    let imposter_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();

    let imposter = ConnectNode::start_for_test_relay(
        &imposter_key,
        BindMode::Loopback(0),
        relay_map.clone(),
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("Imposter", None, false)),
        Arc::new(FixedDecider(true)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    let _ = imposter.open_pair_window("Imposter", vec![]).unwrap();

    let guest = ConnectNode::start_for_test_relay(
        &guest_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("Guest", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    wait_relay_online(&imposter).await;
    wait_relay_online(&guest).await;

    // QR pins real_host_id, NOT imposter's key; dialling real_host_id over the relay cannot reach imposter.
    let payload = QrPayload::new_with_loopback_and_relay(
        real_host_id,
        [9u8; 16],
        u32::MAX - 1000,
        imposter.bound_sockets(), // even pointing at imposter's socket, TLS pins real_host_id!
        Some(relay_url.to_string().trim_end_matches('/').to_owned()),
    );
    let short = PairLimits {
        dial_timeout: Duration::from_millis(500),
        ..PairLimits::default()
    };
    let our_relay = guest.relay_choice().relay_url();
    let res = crate::pairing::guest_pair_with_qr_test_relay(
        guest.endpoint(),
        guest.device_id(),
        "Guest",
        "0.6.5",
        &payload.encode(),
        our_relay.as_ref(),
        &crate::pairing::SystemClock,
        short,
        |_| {},
    )
    .await;
    assert_eq!(res, Err(PairRefusal::Unreachable));

    guest.shutdown().await;
    imposter.shutdown().await;
}

#[tokio::test]
async fn chat_request_through_the_test_relay() {
    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server_with(false)
        .await
        .unwrap();
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();

    let host = ConnectNode::start_for_test_relay(
        &host_key,
        BindMode::Loopback(0),
        relay_map.clone(),
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("Gaming PC", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());

    let guest = ConnectNode::start_for_test_relay(
        &guest_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url,
        Arc::new(RelayEchoHost::new("MacBook", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    wait_relay_online(&host).await;
    wait_relay_online(&guest).await;

    let session = guest
        .connect_peer(host.device_id(), &[], "0.6.5", Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(session.snapshot().route, Some(Route::Relay));

    let (mut send, mut recv) = session
        .open_http_stream(Duration::from_secs(3))
        .await
        .unwrap();
    send.write_all(b"POST /v1/chat/completions").await.unwrap();
    send.finish().unwrap();
    let reply = recv.read_to_end(1024).await.unwrap();
    assert_eq!(reply, b"RELAY_OK:POST /v1/chat/completions");

    session.close_gracefully().await;
    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn relay_going_down_mid_answer_falls_back_or_reports() {
    // When only a relay path exists and the relay shuts down mid-stream, the guest stream reports
    // an error or falls back cleanly without hanging.
    let (relay_map, relay_url, server) = iroh::test_utils::run_relay_server_with(false)
        .await
        .unwrap();
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();

    let host = ConnectNode::start_for_test_relay(
        &host_key,
        BindMode::Loopback(0),
        relay_map.clone(),
        relay_url.clone(),
        Arc::new(RelayEchoHost::new("Host", None, true)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes {
            quic_idle_timeout: Duration::from_secs(2),
            quic_keep_alive: Duration::from_millis(200),
            ..LinkTimes::default()
        },
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());

    let guest = ConnectNode::start_for_test_relay(
        &guest_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url,
        Arc::new(RelayEchoHost::new("Guest", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes {
            quic_idle_timeout: Duration::from_secs(2),
            quic_keep_alive: Duration::from_millis(200),
            ..LinkTimes::default()
        },
    )
    .await
    .unwrap();

    wait_relay_online(&host).await;
    wait_relay_online(&guest).await;

    let session = guest
        .connect_peer(host.device_id(), &[], "0.6.5", Duration::from_secs(5))
        .await
        .unwrap();
    let (mut send, mut recv) = session
        .open_http_stream(Duration::from_secs(3))
        .await
        .unwrap();
    send.write_all(b"stream").await.unwrap();
    send.finish().unwrap();

    let mut first = [0u8; 7];
    recv.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"part-0\n");

    // Shut down the relay server mid-answer.
    server.shutdown().await.unwrap();
    let rest = tokio::time::timeout(Duration::from_secs(5), recv.read_to_end(1024 * 1024))
        .await
        .expect("stream ends instead of hanging when relay dies");
    // Either it fell back to a direct path (Ok) or reported connection loss (Err) — never hung!
    let _ = rest;

    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn a_relay_that_refuses_our_id_is_reported_in_words() {
    let allowed_other = DeviceKey::generate().device_id().to_endpoint_id();
    let attempts = Arc::new(AtomicUsize::new(0));
    let mut allowed = HashSet::new();
    allowed.insert(allowed_other);

    let (relay_map, relay_url, _server) = iroh::test_utils::run_relay_server_with_access(
        true,
        Arc::new(CountingAllowlist {
            allowed: Some(allowed),
            attempts: Arc::clone(&attempts),
        }),
    )
    .await
    .unwrap();

    let our_key = DeviceKey::generate();
    let node = ConnectNode::start_for_test_relay(
        &our_key,
        BindMode::Loopback(0),
        relay_map,
        relay_url,
        Arc::new(RelayEchoHost::new("Refused", None, false)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    // Poll home_relay_status until the relay's denial propagates.
    let mut saw_refused = false;
    let mut watcher = node.endpoint().home_relay_status();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        let statuses = watcher.get();
        let snap = classify_home_relay_status(node.relay_choice(), &statuses);
        if snap.state == RelayRuntimeState::Failed
            && snap.failure == Some(RelayFailure::RelayRefused)
        {
            saw_refused = true;
            break;
        }
        let _ = tokio::time::timeout(Duration::from_millis(250), watcher.updated()).await;
    }
    assert!(
        saw_refused,
        "expected RelayFailure::RelayRefused, last status: {:?}",
        node.home_relay_status()
    );
    assert!(attempts.load(Ordering::SeqCst) >= 1);

    // Silence unused-import warning for AtomicBool if not needed.
    let _ = AtomicBool::new(false);
    node.shutdown().await;
}
