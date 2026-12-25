//! Loopback integration tests for Connect Part 1 (connect-p1.md 6.2, CN1.17).
//!
//! Every endpoint binds strictly to `127.0.0.1` so no LAN packets are ever sent.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use connect::ConnectNode;
use connect::endpoint::BindMode;
use connect::identity::{DeviceId, DeviceKey};
use connect::limits::{LinkTimes, PairLimits};
use connect::link::{BoxFuture, HostLinkCallbacks, LinkError};
use connect::pairing::FixedDecider;
use connect::protocol::{HostStatus, LoadedModelInfo};
use connect::route::Route;
use iroh::endpoint::{RecvStream, SendStream};
use tokio::sync::{Mutex, Semaphore, watch};

#[derive(Debug)]
struct EchoHost {
    name: String,
    sharing: Arc<AtomicBool>,
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
    gate: Arc<Semaphore>,
    max_concurrent: Arc<AtomicUsize>,
    in_flight: Arc<AtomicUsize>,
}

impl EchoHost {
    fn new(name: &str, max_parallel: usize) -> Self {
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
            relay: None,
            free_memory_bytes: None,
        });
        let (stop_tx, _) = watch::channel(0u64);
        Self {
            name: name.to_owned(),
            sharing: Arc::new(AtomicBool::new(true)),
            status_tx,
            stop_tx,
            gate: Arc::new(Semaphore::new(max_parallel)),
            max_concurrent: Arc::new(AtomicUsize::new(0)),
            in_flight: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl HostLinkCallbacks for EchoHost {
    fn host_name(&self) -> String {
        self.name.clone()
    }
    fn is_sharing(&self) -> bool {
        self.sharing.load(Ordering::SeqCst)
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
        let gate = Arc::clone(&self.gate);
        let in_flight = Arc::clone(&self.in_flight);
        let max_concurrent = Arc::clone(&self.max_concurrent);
        Box::pin(async move {
            let _permit = gate.acquire_owned().await.unwrap();
            let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
            max_concurrent.fetch_max(now, Ordering::SeqCst);
            let data = recv.read_to_end(1024 * 1024).await.unwrap_or_default();
            tokio::time::sleep(Duration::from_millis(60)).await;
            let _ = send.write_all(b"ECHO:").await;
            let _ = send.write_all(&data).await;
            let _ = send.finish();
            in_flight.fetch_sub(1, Ordering::SeqCst);
        })
    }
}

#[tokio::test]
async fn pair_by_qr_then_send_request_and_remove() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let host_cb = Arc::new(EchoHost::new("Gaming PC", 4));
    let guest_cb = Arc::new(EchoHost::new("MacBook Air", 4));

    let host_outcome = Arc::new(Mutex::new(None));
    let hook_slot = Arc::clone(&host_outcome);
    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        host_cb,
        Arc::new(FixedDecider(true)),
        Arc::new(move |res| {
            let slot = Arc::clone(&hook_slot);
            tokio::spawn(async move {
                *slot.lock().await = Some(res);
            });
        }),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        guest_cb,
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let host_addrs = host.bound_sockets();
    let opened = host
        .open_pair_window("Gaming PC", host_addrs.clone())
        .unwrap();

    let guest_out = guest
        .pair_with_qr("MacBook Air", "0.6.0", &opened.qr_text, |_| {})
        .await
        .unwrap();
    assert_eq!(guest_out.peer, host.device_id());
    assert_eq!(guest_out.name, "Gaming PC");

    tokio::time::sleep(Duration::from_millis(40)).await;
    let host_out = host_outcome
        .lock()
        .await
        .clone()
        .expect("host outcome recorded")
        .unwrap();
    assert_eq!(host_out.peer, guest.device_id());
    assert_eq!(host_out.name, "MacBook Air");
    assert_eq!(host_out.pair_key, guest_out.pair_key);

    // Admit guest on host and send a request over an HTTP stream.
    host.gatekeeper().allow_peer(guest.device_id());
    let session = guest
        .connect_peer(
            host.device_id(),
            &host_addrs,
            "0.6.0",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(session.snapshot().route, Some(Route::Lan));
    assert_eq!(
        session
            .snapshot()
            .status
            .model
            .as_ref()
            .map(|m| m.name.as_str()),
        Some("Qwen3 8B")
    );

    let (mut s, mut r) = session
        .open_http_stream(Duration::from_secs(3))
        .await
        .unwrap();
    s.write_all(b"hello over quic").await.unwrap();
    s.finish().unwrap();
    let reply = r.read_to_end(1024).await.unwrap();
    assert_eq!(reply, b"ECHO:hello over quic");

    // Removing the guest closes its live connection and rejects future connects.
    host.gatekeeper().revoke_peer(&guest.device_id(), true);
    tokio::time::timeout(Duration::from_secs(2), session.closed())
        .await
        .expect("session closes on removal");

    let retry = guest
        .connect_peer(
            host.device_id(),
            &host_addrs,
            "0.6.0",
            Duration::from_secs(3),
        )
        .await;
    assert_eq!(retry.unwrap_err(), LinkError::Removed);

    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn pair_by_six_digit_code_derives_matching_keys_and_streams() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let host_outcome = Arc::new(Mutex::new(None));
    let hook_slot = Arc::clone(&host_outcome);

    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        Arc::new(EchoHost::new("Desktop", 2)),
        Arc::new(FixedDecider(true)),
        Arc::new(move |res| {
            let slot = Arc::clone(&hook_slot);
            tokio::spawn(async move {
                *slot.lock().await = Some(res);
            });
        }),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        Arc::new(EchoHost::new("Laptop", 2)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let host_addrs = host.bound_sockets();
    let opened = host
        .open_pair_window("Desktop", host_addrs.clone())
        .unwrap();
    let guest_out = guest
        .pair_with_code(
            "Laptop",
            "0.6.0",
            host.device_id(),
            &host_addrs,
            &opened.code,
            |_| {},
        )
        .await
        .unwrap();

    tokio::time::sleep(Duration::from_millis(40)).await;
    let host_out = host_outcome.lock().await.clone().unwrap().unwrap();
    assert_eq!(host_out.pair_key, guest_out.pair_key);

    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn reconnect_after_host_restart_on_same_port() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();

    let host1 = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        Arc::new(EchoHost::new("PC", 2)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    let port = host1.local_port();
    let addrs = host1.bound_sockets();
    host1.gatekeeper().allow_peer(guest_key.device_id());

    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        Arc::new(EchoHost::new("Mac", 2)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let s1 = guest
        .connect_peer(
            host_key.device_id(),
            &addrs,
            "0.6.0",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert!(s1.is_alive());

    // Shut down host and restart with the same key and port.
    host1.shutdown().await;
    tokio::time::timeout(Duration::from_secs(2), s1.closed())
        .await
        .expect("guest detects host shutdown");

    // Wait briefly for iroh's UDP socket actor to finish releasing the port before rebinding.
    let mut host2 = None;
    let mut last_err = None;
    for _ in 0..15 {
        match ConnectNode::start(
            &host_key,
            BindMode::Loopback(port),
            Arc::new(EchoHost::new("PC", 2)),
            Arc::new(FixedDecider(false)),
            Arc::new(|_| {}),
            None,
            PairLimits::default(),
            LinkTimes::default(),
        )
        .await
        {
            Ok(n) => {
                host2 = Some(n);
                break;
            }
            Err(e) => {
                last_err = Some(e);
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
    let host2 = host2.unwrap_or_else(|| panic!("host2 should rebind port {port}: {last_err:?}"));
    host2.gatekeeper().allow_peer(guest_key.device_id());

    let s2 = guest
        .connect_peer(
            host_key.device_id(),
            &addrs,
            "0.6.0",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    let (mut send, mut recv) = s2.open_http_stream(Duration::from_secs(3)).await.unwrap();
    send.write_all(b"reconnected").await.unwrap();
    send.finish().unwrap();
    assert_eq!(recv.read_to_end(1024).await.unwrap(), b"ECHO:reconnected");

    s2.close_gracefully().await;
    guest.shutdown().await;
    host2.shutdown().await;
}

#[tokio::test]
async fn two_guests_queue_on_one_host() {
    let host_key = DeviceKey::generate();
    let g1_key = DeviceKey::generate();
    let g2_key = DeviceKey::generate();
    let host_cb = Arc::new(EchoHost::new("Host", 1)); // single generation slot
    let max_conc = Arc::clone(&host_cb.max_concurrent);

    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        host_cb,
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(g1_key.device_id());
    host.gatekeeper().allow_peer(g2_key.device_id());
    let addrs = host.bound_sockets();

    let g1 = ConnectNode::start(
        &g1_key,
        BindMode::Loopback(0),
        Arc::new(EchoHost::new("G1", 1)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    let g2 = ConnectNode::start(
        &g2_key,
        BindMode::Loopback(0),
        Arc::new(EchoHost::new("G2", 1)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let s1 = g1
        .connect_peer(host.device_id(), &addrs, "0.6.0", Duration::from_secs(5))
        .await
        .unwrap();
    let s2 = g2
        .connect_peer(host.device_id(), &addrs, "0.6.0", Duration::from_secs(5))
        .await
        .unwrap();

    let t1 = tokio::spawn(async move {
        let (mut tx, mut rx) = s1.open_http_stream(Duration::from_secs(3)).await.unwrap();
        tx.write_all(b"from-g1").await.unwrap();
        tx.finish().unwrap();
        let out = rx.read_to_end(1024).await.unwrap();
        s1.close_gracefully().await;
        out
    });
    let t2 = tokio::spawn(async move {
        let (mut tx, mut rx) = s2.open_http_stream(Duration::from_secs(3)).await.unwrap();
        tx.write_all(b"from-g2").await.unwrap();
        tx.finish().unwrap();
        let out = rx.read_to_end(1024).await.unwrap();
        s2.close_gracefully().await;
        out
    });

    assert_eq!(t1.await.unwrap(), b"ECHO:from-g1");
    assert_eq!(t2.await.unwrap(), b"ECHO:from-g2");
    assert_eq!(max_conc.load(Ordering::SeqCst), 1);

    g1.shutdown().await;
    g2.shutdown().await;
    host.shutdown().await;
}
