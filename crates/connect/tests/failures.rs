//! Failure-table integration tests for Connect Part 1 (connect-p1.md 6.2, CN1.17):
//! - host gone mid-stream
//! - guest gone mid-stream (stops host generation)
//! - 33 MiB body exceeds 32 MiB cap
//! - malformed control JSON closes connection with code 2
//! - stream opened before Hello closes connection with code 2

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use connect::ConnectNode;
use connect::endpoint::{BindMode, Gatekeeper, build_endpoint};
use connect::identity::{DeviceId, DeviceKey};
use connect::limits::{ALPN_LINK, LinkTimes, PairLimits};
use connect::link::{BoxFuture, HostLinkCallbacks};
use connect::pairing::FixedDecider;
use connect::protocol::{ControlMessage, HostStatus};
use connect::route::Route;
use iroh::address_lookup::MemoryLookup;
use iroh::endpoint::{RecvStream, SendStream};
use iroh::{EndpointAddr, TransportAddr};
use tokio::sync::{Notify, watch};

#[derive(Debug)]
struct StreamHost {
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
    host_cancelled: Arc<AtomicBool>,
    stream_started: Arc<Notify>,
    max_body: usize,
}

impl StreamHost {
    fn new(max_body: usize) -> Self {
        let (status_tx, _) = watch::channel(HostStatus::default());
        let (stop_tx, _) = watch::channel(0u64);
        Self {
            status_tx,
            stop_tx,
            host_cancelled: Arc::new(AtomicBool::new(false)),
            stream_started: Arc::new(Notify::new()),
            max_body,
        }
    }
}

impl HostLinkCallbacks for StreamHost {
    fn host_name(&self) -> String {
        "StreamHost".into()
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
        Box::pin(async { (false, None) })
    }
    fn handle_http_stream(
        &self,
        _peer: DeviceId,
        _route: Route,
        mut send: SendStream,
        mut recv: RecvStream,
    ) -> BoxFuture<'_, ()> {
        let cancelled = Arc::clone(&self.host_cancelled);
        let started = Arc::clone(&self.stream_started);
        let max_body = self.max_body;
        Box::pin(async move {
            struct OnDrop {
                flag: Arc<AtomicBool>,
                finished: bool,
            }
            impl Drop for OnDrop {
                fn drop(&mut self) {
                    if !self.finished {
                        self.flag.store(true, Ordering::SeqCst);
                    }
                }
            }
            let mut guard = OnDrop {
                flag: cancelled,
                finished: false,
            };
            started.notify_waiters();
            let mut total = 0usize;
            let mut buf = [0u8; 8192];
            loop {
                match recv.read(&mut buf).await {
                    Ok(Some(n)) => {
                        total += n;
                        if total > max_body {
                            let _ = send
                                .write_all(b"HTTP/1.1 413 Payload Too Large\r\n\r\n")
                                .await;
                            let _ = send.finish();
                            guard.finished = true;
                            return;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => {
                        return;
                    }
                }
            }
            // Stream tokens slowly until guest disappears or finishes.
            for _ in 0..50 {
                if send.write_all(b"chunk\n").await.is_err() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let _ = send.finish();
            guard.finished = true;
        })
    }
}

#[tokio::test]
async fn host_gone_mid_stream_ends_guest_stream_cleanly() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let cb = Arc::new(StreamHost::new(32 * 1024 * 1024));
    let started = Arc::clone(&cb.stream_started);

    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        cb,
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());
    let addrs = host.bound_sockets();

    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        Arc::new(StreamHost::new(32 * 1024 * 1024)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let session = guest
        .connect_peer(host.device_id(), &addrs, "0.6.0", Duration::from_secs(5))
        .await
        .unwrap();
    let (mut tx, mut rx) = session
        .open_http_stream(Duration::from_secs(3))
        .await
        .unwrap();
    tx.write_all(b"start").await.unwrap();
    tx.finish().unwrap();

    let mut first = [0u8; 6];
    rx.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"chunk\n");
    let _ = started;

    // Kill host mid-stream.
    host.shutdown().await;
    let rest = rx.read_to_end(1024 * 1024).await;
    assert!(
        rest.is_err(),
        "guest read must error when host vanishes mid-stream"
    );
    guest.shutdown().await;
}

#[tokio::test]
async fn guest_gone_mid_stream_stops_host_generation() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let cb = Arc::new(StreamHost::new(32 * 1024 * 1024));
    let cancelled = Arc::clone(&cb.host_cancelled);

    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        cb,
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());
    let addrs = host.bound_sockets();

    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        Arc::new(StreamHost::new(32 * 1024 * 1024)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let session = guest
        .connect_peer(host.device_id(), &addrs, "0.6.0", Duration::from_secs(5))
        .await
        .unwrap();
    let (mut tx, mut rx) = session
        .open_http_stream(Duration::from_secs(3))
        .await
        .unwrap();
    tx.write_all(b"go").await.unwrap();
    tx.finish().unwrap();

    let mut first = [0u8; 6];
    rx.read_exact(&mut first).await.unwrap();
    assert_eq!(&first, b"chunk\n");

    // Drop the guest's stream and shut down the guest mid-stream.
    drop(rx);
    drop(tx);
    guest.shutdown().await;

    // Host writer notices closed stream within 1s and stops generating.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while !cancelled.load(Ordering::SeqCst) && tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        cancelled.load(Ordering::SeqCst),
        "host generation must stop when guest disconnects"
    );
    host.shutdown().await;
}

#[tokio::test]
async fn thirty_three_mib_body_is_refused() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let limit = 32 * 1024 * 1024;
    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        Arc::new(StreamHost::new(limit)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());
    let addrs = host.bound_sockets();

    let guest = ConnectNode::start(
        &guest_key,
        BindMode::Loopback(0),
        Arc::new(StreamHost::new(limit)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    let session = guest
        .connect_peer(host.device_id(), &addrs, "0.6.0", Duration::from_secs(5))
        .await
        .unwrap();
    let (mut tx, mut rx) = session
        .open_http_stream(Duration::from_secs(3))
        .await
        .unwrap();

    // Write 33 MiB in 1 MiB chunks; stop once peer responds or rejects.
    let chunk = vec![b'x'; 1024 * 1024];
    for _ in 0..33 {
        if tx.write_all(&chunk).await.is_err() {
            break;
        }
    }
    let _ = tx.finish();
    let reply = rx.read_to_end(4096).await.unwrap();
    assert!(
        String::from_utf8_lossy(&reply).contains("413"),
        "expected 413 for 33 MiB body, got {:?}",
        String::from_utf8_lossy(&reply)
    );
    session.close_gracefully().await;
    guest.shutdown().await;
    host.shutdown().await;
}

#[tokio::test]
async fn malformed_control_json_and_stream_before_hello_close_with_code_two() {
    let host_key = DeviceKey::generate();
    let guest_key = DeviceKey::generate();
    let host = ConnectNode::start(
        &host_key,
        BindMode::Loopback(0),
        Arc::new(StreamHost::new(32 * 1024 * 1024)),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap();
    host.gatekeeper().allow_peer(guest_key.device_id());
    let host_sock = host.bound_sockets()[0];

    let guest_ep = build_endpoint(
        &guest_key,
        BindMode::Loopback(0),
        MemoryLookup::new(),
        connect::discovery::BlindedLookup::new(),
        Gatekeeper::new(),
        LinkTimes::default(),
    )
    .await
    .unwrap();

    // Case 1: Malformed control JSON on first stream closes connection with code 2.
    let target = EndpointAddr {
        id: host.device_id().to_endpoint_id(),
        addrs: [TransportAddr::Ip(host_sock)].into_iter().collect(),
    };
    let conn1 = guest_ep.connect(target.clone(), ALPN_LINK).await.unwrap();
    let (mut s1, _r1) = conn1.open_bi().await.unwrap();
    let junk = b"not-json-at-all";
    s1.write_all(&(junk.len() as u32).to_be_bytes())
        .await
        .unwrap();
    s1.write_all(junk).await.unwrap();
    let err1 = tokio::time::timeout(Duration::from_secs(2), conn1.closed())
        .await
        .expect("closed on malformed json");
    assert!(
        format!("{err1:?}").contains("error_code: 2")
            || format!("{err1:?}").contains("expected hello"),
        "expected code 2 close, got {err1:?}"
    );

    // Case 2: Non-Hello message (e.g. Ping / HTTP bytes) before Hello closes connection with code 2.
    let conn2 = guest_ep.connect(target, ALPN_LINK).await.unwrap();
    let (mut s2, _r2) = conn2.open_bi().await.unwrap();
    connect::protocol::write_frame(&mut s2, &ControlMessage::Ping)
        .await
        .unwrap();
    let err2 = tokio::time::timeout(Duration::from_secs(2), conn2.closed())
        .await
        .expect("closed on non-Hello first message");
    assert!(
        format!("{err2:?}").contains("error_code: 2")
            || format!("{err2:?}").contains("expected hello"),
        "expected code 2 close, got {err2:?}"
    );

    guest_ep.close().await;
    host.shutdown().await;
}
