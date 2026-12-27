//! Loopback integration tests for the pooled-memory door (1.0.0 plan 2.2, CN4.2).
//!
//! A TCP echo server stands in for `ggml-rpc-server`; every socket is on `127.0.0.1`.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use connect::ConnectNode;
use connect::endpoint::BindMode;
use connect::identity::{DeviceId, DeviceKey};
use connect::limits::{ALPN_RPC, LinkTimes, PairLimits};
use connect::link::{self, BoxFuture, HostLinkCallbacks, LinkError};
use connect::pairing::FixedDecider;
use connect::protocol::HostStatus;
use connect::route::Route;
use connect::rpc::{RpcError, RpcGrant, RpcHost, RpcReport, RpcTunnel, codes};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

const ENGINE: &str = "b12977";
const HELLO: Duration = Duration::from_secs(5);

#[derive(Debug)]
struct QuietLink {
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
}

impl QuietLink {
    fn new() -> Self {
        let (status_tx, _) = watch::channel(HostStatus {
            model: None,
            loading: false,
            busy_here: false,
            queue: 0,
            can_load: None,
            addrs: vec![],
            relay: None,
            free_memory_bytes: None,
        });
        let (stop_tx, _) = watch::channel(0u64);
        Self { status_tx, stop_tx }
    }
}

impl HostLinkCallbacks for QuietLink {
    fn host_name(&self) -> String {
        "Gaming PC".into()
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
        _send: SendStream,
        _recv: RecvStream,
    ) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// The helper app stand-in: lends memory through an echo server unless told to refuse.
#[derive(Debug)]
struct FakeHelper {
    port: u16,
    refuse: Mutex<Option<String>>,
    admitted: AtomicUsize,
    ended: Mutex<Vec<RpcReport>>,
}

impl FakeHelper {
    fn new(port: u16) -> Self {
        Self {
            port,
            refuse: Mutex::new(None),
            admitted: AtomicUsize::new(0),
            ended: Mutex::new(Vec::new()),
        }
    }
}

impl RpcHost for FakeHelper {
    fn engine(&self) -> &str {
        ENGINE
    }
    fn admit(&self, _peer: DeviceId) -> BoxFuture<'_, Result<RpcGrant, String>> {
        Box::pin(async move {
            if let Some(code) = self.refuse.lock().unwrap().clone() {
                return Err(code);
            }
            self.admitted.fetch_add(1, Ordering::SeqCst);
            Ok(RpcGrant {
                port: self.port,
                free_bytes: Some(24 * 1024 * 1024 * 1024),
            })
        })
    }
    fn ended(&self, report: RpcReport) {
        self.ended.lock().unwrap().push(report);
    }
}

/// An echo server; `cut` makes it drop every open connection at once (the helper stopping).
async fn echo_server() -> (u16, Arc<AtomicBool>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cut = Arc::new(AtomicBool::new(false));
    let cut_flag = Arc::clone(&cut);
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let cut = Arc::clone(&cut_flag);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                loop {
                    if cut.load(Ordering::SeqCst) {
                        return;
                    }
                    match tokio::time::timeout(Duration::from_millis(50), tcp.read(&mut buf)).await
                    {
                        Ok(Ok(0)) | Ok(Err(_)) => return,
                        Ok(Ok(n)) => {
                            if tcp.write_all(&buf[..n]).await.is_err() {
                                return;
                            }
                        }
                        Err(_) => {}
                    }
                }
            });
        }
    });
    (port, cut)
}

async fn node() -> ConnectNode {
    ConnectNode::start(
        &DeviceKey::generate(),
        BindMode::Loopback(0),
        Arc::new(QuietLink::new()),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap()
}

async fn pair(allow: bool) -> (ConnectNode, ConnectNode) {
    let helper = node().await;
    let borrower = node().await;
    if allow {
        helper.gatekeeper().allow_peer(borrower.device_id());
        borrower.gatekeeper().allow_peer(helper.device_id());
    }
    (helper, borrower)
}

async fn dial(helper: &ConnectNode, borrower: &ConnectNode) -> Result<Connection, LinkError> {
    link::dial(
        borrower.endpoint(),
        helper.device_id(),
        &helper.bound_sockets(),
        None,
        ALPN_RPC,
        Duration::from_secs(5),
    )
    .await
}

async fn round_trip(addr: std::net::SocketAddr, data: &[u8]) -> Vec<u8> {
    let mut tcp = TcpStream::connect(addr).await.unwrap();
    tcp.write_all(data).await.unwrap();
    let mut back = vec![0u8; data.len()];
    tokio::time::timeout(Duration::from_secs(5), tcp.read_exact(&mut back))
        .await
        .unwrap()
        .unwrap();
    back
}

#[tokio::test]
async fn bytes_cross_the_tunnel_both_ways() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let tunnel = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    assert!(tunnel.local_addr().ip().is_loopback());
    assert_eq!(tunnel.free_bytes(), Some(24 * 1024 * 1024 * 1024));

    let data: Vec<u8> = (0..20_000u32).map(|i| (i % 251) as u8).collect();
    assert_eq!(round_trip(tunnel.local_addr(), &data).await, data);
    // A second connection (llama.cpp opens more than one) works too.
    assert_eq!(round_trip(tunnel.local_addr(), b"tensor").await, b"tensor");
    assert!(tunnel.is_open());
    assert_eq!(host.admitted.load(Ordering::SeqCst), 1);

    tunnel.shutdown().await;
    for _ in 0..200 {
        if !host.ended.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let ended = host.ended.lock().unwrap().clone();
    assert_eq!(ended.len(), 1, "the helper was not told the session ended");
    assert_eq!(ended[0].peer, borrower.device_id());
    assert!(ended[0].bytes_in >= data.len() as u64);
}

async fn wait_for_end(host: &FakeHelper) -> Vec<RpcReport> {
    for _ in 0..200 {
        if !host.ended.lock().unwrap().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    host.ended.lock().unwrap().clone()
}

/// A session normally ends by closing the connection while `llama-server`'s sockets are open.
#[tokio::test]
async fn bytes_are_counted_while_a_stream_is_live_and_when_it_is_cut() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let tunnel = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    let mut tcp = TcpStream::connect(tunnel.local_addr()).await.unwrap();
    let mut back = [0u8; 5000];
    tcp.write_all(&[7u8; 5000]).await.unwrap();
    tcp.read_exact(&mut back).await.unwrap();
    assert_eq!(tunnel.bytes(), (5000, 5000));

    tunnel.close();
    let ended = wait_for_end(&host).await;
    assert_eq!(ended.len(), 1);
    assert_eq!((ended[0].bytes_in, ended[0].bytes_out), (5000, 5000));
}

#[tokio::test]
async fn a_dead_memory_helper_ends_the_tunnel() {
    // Nothing listens on the granted port: the helper died after the session began.
    let port = {
        let gone = TcpListener::bind("127.0.0.1:0").await.unwrap();
        gone.local_addr().unwrap().port()
    };
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let tunnel = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    let mut tcp = TcpStream::connect(tunnel.local_addr()).await.unwrap();
    let _ = tcp.write_all(b"hello").await;
    tokio::time::timeout(Duration::from_secs(10), tunnel.closed())
        .await
        .expect("the tunnel to a dead helper stayed open");
    assert!(!tunnel.is_open());
    assert_eq!(wait_for_end(&host).await.len(), 1);
}

#[tokio::test]
async fn stopping_the_helper_closes_that_computers_tunnel() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let tunnel = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    helper.rpc_door().close_peer(&helper.device_id());
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(tunnel.is_open());
    helper.rpc_door().close_peer(&borrower.device_id());
    tokio::time::timeout(Duration::from_secs(5), tunnel.closed())
        .await
        .expect("the tunnel stayed open");

    let conn = dial(&helper, &borrower).await.unwrap();
    let tunnel = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    helper.rpc_door().close_all_peers();
    tokio::time::timeout(Duration::from_secs(5), tunnel.closed())
        .await
        .expect("the tunnel stayed open");
}

/// The borrower's app restarted: its old connection must not take the helper away from the new
/// one when it finally ends.
#[tokio::test]
async fn an_older_connection_ending_does_not_end_the_newer_one() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let old = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    assert_eq!(round_trip(old.local_addr(), b"before").await, b"before");

    let conn = dial(&helper, &borrower).await.unwrap();
    let new = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), old.closed())
        .await
        .expect("the older connection was left open");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(
        host.ended.lock().unwrap().is_empty(),
        "the helper was stopped under the newer connection"
    );
    assert_eq!(round_trip(new.local_addr(), b"after").await, b"after");

    // A connection the helper refuses does not end it either.
    *host.refuse.lock().unwrap() = Some(codes::BUSY.into());
    new.shutdown().await;
    let ended = wait_for_end(&host).await;
    assert_eq!(ended.len(), 1);
    assert_eq!(ended[0].bytes_in, 11, "both connections count");
    let conn = dial(&helper, &borrower).await.unwrap();
    assert!(RpcTunnel::open(conn, ENGINE, HELLO).await.is_err());
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(host.ended.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_unpaired_computer_cannot_borrow_memory() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(false).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let opened = match dial(&helper, &borrower).await {
        Err(_) => false,
        Ok(conn) => RpcTunnel::open(conn, ENGINE, HELLO).await.is_ok(),
    };
    assert!(!opened);
    assert_eq!(host.admitted.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_helper_that_says_no_is_refused_with_its_reason() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    *host.refuse.lock().unwrap() = Some(codes::MODEL_LOADED.into());
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let err = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap_err();
    assert_eq!(err, RpcError::Refused(codes::MODEL_LOADED.into()));
}

#[tokio::test]
async fn a_door_without_a_host_lends_nothing() {
    let (helper, borrower) = pair(true).await;
    let conn = dial(&helper, &borrower).await.unwrap();
    let err = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap_err();
    assert_eq!(err, RpcError::Refused(codes::NOT_ALLOWED.into()));
}

#[tokio::test]
async fn a_different_engine_means_update_both() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let err = RpcTunnel::open(conn, "b9999", HELLO).await.unwrap_err();
    assert_eq!(err, RpcError::UpdateBoth);
    assert_eq!(
        host.admitted.load(Ordering::SeqCst),
        0,
        "admitted before the check"
    );
}

#[tokio::test]
async fn the_borrower_learns_when_the_helper_goes_away() {
    let (port, _cut) = echo_server().await;
    let (helper, borrower) = pair(true).await;
    let host = Arc::new(FakeHelper::new(port));
    helper.rpc_door().set_host(Some(host.clone()));
    let conn = dial(&helper, &borrower).await.unwrap();
    let tunnel = RpcTunnel::open(conn, ENGINE, HELLO).await.unwrap();
    let mut tcp = TcpStream::connect(tunnel.local_addr()).await.unwrap();
    tcp.write_all(b"hello").await.unwrap();
    let mut back = [0u8; 5];
    tcp.read_exact(&mut back).await.unwrap();

    // Stop on the helper: its node goes away with every connection.
    helper.shutdown().await;
    tokio::time::timeout(Duration::from_secs(10), tunnel.closed())
        .await
        .expect("the tunnel never noticed the helper left");
    assert!(!tunnel.is_open());
    let mut rest = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(10), tcp.read_to_end(&mut rest)).await;
    assert!(
        read.is_ok(),
        "llama-server's socket stayed open after the helper left"
    );
}
