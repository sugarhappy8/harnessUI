//! Pooled GPU memory over the link (1.0.0 plan 2.2, CN4.2): ALPN `harnessui/rpc/1`.
//!
//! llama.cpp's `ggml-rpc-server` has no encryption and no authentication, so it only ever binds
//! `127.0.0.1` on the helper. This module carries its TCP streams inside the paired, encrypted
//! QUIC connection:
//!
//! - The borrower ([`RpcTunnel::open`]) dials the helper on `ALPN_RPC`, sends an [`RpcHello`] with
//!   its llama.cpp engine tag on the first stream, and on [`RpcAnswer::Welcome`] listens on
//!   `127.0.0.1:0`. Every TCP connection `llama-server --rpc 127.0.0.1:<port>` makes there becomes
//!   one bidirectional QUIC stream.
//! - The helper ([`RpcDoor`]) admits only paired computers (the gatekeeper), only on the home
//!   network (never through a relay, never a direct internet path), only with the same engine tag
//!   (fails closed: "update both computers"), and only when its app says yes ([`RpcHost::admit`]:
//!   sharing on, this computer may borrow memory, no model loaded there). Each stream is forwarded
//!   to the loopback port the app's helper process listens on.
//!
//! Both sides keep watching the route: a connection that leaves the home network later (iroh keeps
//! known relays as backup paths) is closed. One computer has one session at a time, so a new
//! connection from the same computer replaces the older one without ending the lending.
//!
//! Closing the connection (Stop on the helper, a removed pair, the borrower stopping) ends every
//! forwarded stream at once; the borrower's [`RpcTunnel::closed`] resolves so it can stop its
//! `llama-server` and say why.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::TransportAddr;
use iroh::endpoint::{
    Connection, LocalTransportAddr, RecvStream, SendStream, VarInt, WeakConnectionHandle,
};
use iroh::protocol::{AcceptError, ProtocolHandler};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::identity::DeviceId;
use crate::limits::{
    CLOSE_CODE_OK, CLOSE_CODE_PROTOCOL_ERROR, RPC_ENGINE_TAG_MAX, RPC_ROUTE_GRACE_SECS,
};
use crate::link::{BoxFuture, LinkError};
use crate::protocol::{read_frame, write_frame};
use crate::route::{Route, route_for_connection, route_for_socket};

/// Version of the RPC tunnel this build speaks.
pub const RPC_VERSION: u16 = 1;

/// Refusal codes carried in [`RpcAnswer::Refused`].
pub mod codes {
    /// The two computers run different llama.cpp engines: update both to the same harnessUI.
    pub const ENGINE_MISMATCH: &str = "engineMismatch";
    /// Split models only run on the home network, never through a relay.
    pub const NOT_ON_HOME_NETWORK: &str = "notOnHomeNetwork";
    /// The helper has sharing switched off.
    pub const NOT_SHARING: &str = "notSharing";
    /// The helper does not let this computer borrow its memory.
    pub const NOT_ALLOWED: &str = "notAllowed";
    /// The helper has a model of its own loaded (OD-11m: refuse rather than unload it).
    pub const MODEL_LOADED: &str = "modelLoaded";
    /// The helper already lends its memory to another computer.
    pub const BUSY: &str = "busy";
    /// The helper could not start its memory helper.
    pub const FAILED: &str = "failed";
    /// The hello could not be read.
    pub const BAD_HELLO: &str = "badHello";
}

/// The borrower's first frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RpcHello {
    pub v: u16,
    /// The borrower's pinned llama.cpp tag (`llama.lock.json`, e.g. `b12977`).
    pub engine: String,
}

/// The helper's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RpcAnswer {
    /// Lending: `free_bytes` is the graphics or unified memory the helper reports free.
    Welcome {
        free_bytes: Option<u64>,
    },
    Refused {
        code: String,
    },
}

/// Why a tunnel could not be opened, or ended.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RpcError {
    #[error("the other computer refused to lend its memory: {0}")]
    Refused(String),
    #[error("update both computers to the same version of harnessUI")]
    UpdateBoth,
    #[error("split models only run when both computers are on the same home network")]
    NotOnHomeNetwork,
    #[error("the other computer did not answer")]
    Lost,
    #[error("the link closed: {0}")]
    Closed(String),
    #[error("could not listen on this computer: {0}")]
    Listen(String),
}

impl RpcError {
    /// Maps a dial error; a helper without the RPC door means "update both".
    #[must_use]
    pub fn from_link(err: &LinkError) -> Self {
        match err {
            LinkError::NewerApp | LinkError::OlderApp => Self::UpdateBoth,
            LinkError::NotAllowed => Self::Refused(codes::NOT_ALLOWED.into()),
            LinkError::NotSharing => Self::Refused(codes::NOT_SHARING.into()),
            other => Self::Closed(other.to_string()),
        }
    }

    /// The refusal code, when the helper refused.
    #[must_use]
    pub fn code(&self) -> Option<&str> {
        match self {
            Self::Refused(code) => Some(code),
            Self::UpdateBoth => Some(codes::ENGINE_MISMATCH),
            Self::NotOnHomeNetwork => Some(codes::NOT_ON_HOME_NETWORK),
            _ => None,
        }
    }
}

/// Whether a route may carry a split model: the home network only.
#[must_use]
pub const fn route_allows_rpc(route: Route) -> bool {
    matches!(route, Route::Lan)
}

/// Whether an open connection still runs over the home network. Two computers at home may also
/// settle on their public IPv6 addresses, which then share a /64 with each other.
fn still_on_home_network(conn: &Connection) -> bool {
    let paths = conn.paths();
    let chosen = paths
        .iter()
        .find(|p| p.is_selected())
        .or_else(|| paths.iter().next());
    match chosen {
        Some(p) => path_is_home(p.local_addr(), p.remote_addr()),
        None => route_allows_rpc(route_for_connection(conn)),
    }
}

fn path_is_home(local: &LocalTransportAddr, remote: &TransportAddr) -> bool {
    match remote {
        TransportAddr::Ip(sock) => {
            route_allows_rpc(route_for_socket(*sock))
                || matches!(
                    (local, sock.ip()),
                    (LocalTransportAddr::Ip(Some(IpAddr::V6(l))), IpAddr::V6(r))
                        if l.segments()[..4] == r.segments()[..4]
                )
        }
        _ => false,
    }
}

/// Resolves once `conn` has been off the home network for [`RPC_ROUTE_GRACE_SECS`].
async fn left_home_network(conn: &Connection) {
    use futures_util::StreamExt as _;
    away_for(
        conn.paths_stream().map(|_| ()),
        || still_on_home_network(conn),
        Duration::from_secs(RPC_ROUTE_GRACE_SECS),
    )
    .await;
}

/// Resolves once `at_home` has been false for `grace` without a break; it is asked again after
/// every item of `changes`.
async fn away_for<S>(mut changes: S, at_home: impl Fn() -> bool, grace: Duration)
where
    S: futures_util::Stream<Item = ()> + Unpin,
{
    use futures_util::StreamExt as _;
    let mut deadline = None;
    loop {
        if at_home() {
            deadline = None;
        } else if deadline.is_none() {
            deadline = Some(tokio::time::Instant::now() + grace);
        }
        let expired = async {
            match deadline {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = expired => return,
            // Ends with the connection, which every caller sees for itself.
            next = changes.next() => if next.is_none() {
                std::future::pending::<()>().await;
            },
        }
    }
}

/// Whether an engine tag is acceptable in a hello (short, printable, no spaces).
#[must_use]
pub fn valid_engine_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= RPC_ENGINE_TAG_MAX
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

// ---- Helper side ------------------------------------------------------------------------------

/// What the helper's app granted: the loopback port its `ggml-rpc-server` listens on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RpcGrant {
    /// Must be a `127.0.0.1` port; the door never forwards anywhere else.
    pub port: u16,
    pub free_bytes: Option<u64>,
}

/// One lending session that ended, for the helper's audit row (never prompts or replies). Covers
/// every connection of `peer` since the first one was admitted.
#[derive(Debug, Clone, PartialEq)]
pub struct RpcReport {
    pub peer: DeviceId,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub seconds: f64,
}

/// The helper app's side of the RPC door (`src-tauri/src/connect/rpc.rs`).
pub trait RpcHost: Send + Sync + std::fmt::Debug + 'static {
    /// This build's pinned llama.cpp tag (`llama.lock.json`); a borrower on another tag is
    /// refused because the RPC wire protocol changes between llama.cpp builds.
    fn engine(&self) -> &str;
    /// Starts (or reuses) the memory helper for `peer`, or refuses with a [`codes`] value.
    fn admit(&self, peer: DeviceId) -> BoxFuture<'_, Result<RpcGrant, String>>;
    /// The session for `peer` ended (its last connection closed): stop the helper process. Not
    /// called while a newer connection of the same computer is being admitted or served. Runs
    /// before that computer's next [`Self::admit`], and must return at once without calling the
    /// door.
    fn ended(&self, report: RpcReport);
}

/// What one computer borrows right now, over one or more connections.
#[derive(Debug, Default)]
struct Lending {
    /// Connections being admitted or served, newest last.
    open: Vec<(u64, WeakConnectionHandle)>,
    /// When the first connection was admitted; `None` until then.
    started: Option<Instant>,
    /// Bytes of the connections that ended.
    bytes_in: u64,
    bytes_out: u64,
}

/// `iroh::protocol::ProtocolHandler` for [`crate::limits::ALPN_RPC`].
#[derive(Clone)]
pub struct RpcDoor {
    host: Arc<std::sync::RwLock<Option<Arc<dyn RpcHost>>>>,
    lending: Arc<Mutex<HashMap<DeviceId, Lending>>>,
    next_session: Arc<AtomicU64>,
    hello_timeout: Duration,
}

/// One connection's place in [`RpcDoor::lending`]. Dropping it ends the lending when no other
/// connection of the same computer is left.
struct Session<'a> {
    door: &'a RpcDoor,
    host: Arc<dyn RpcHost>,
    peer: DeviceId,
    id: u64,
    counters: Arc<Counters>,
}

impl Drop for Session<'_> {
    fn drop(&mut self) {
        let mut all = self.door.lending();
        let Some(lending) = all.get_mut(&self.peer) else {
            return;
        };
        lending.open.retain(|(id, _)| *id != self.id);
        lending.bytes_in += self.counters.from_peer.load(Ordering::Relaxed);
        lending.bytes_out += self.counters.to_peer.load(Ordering::Relaxed);
        if !lending.open.is_empty() {
            return;
        }
        let ended = all.remove(&self.peer);
        // Still under the lock, so a new connection cannot be admitted before `ended` is told.
        if let Some(Lending {
            started: Some(started),
            bytes_in,
            bytes_out,
            ..
        }) = ended
        {
            self.host.ended(RpcReport {
                peer: self.peer,
                bytes_in,
                bytes_out,
                seconds: started.elapsed().as_secs_f64(),
            });
        }
    }
}

impl std::fmt::Debug for RpcDoor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpcDoor")
            .field("hello_timeout", &self.hello_timeout)
            .finish_non_exhaustive()
    }
}

impl RpcDoor {
    /// A door that refuses everything until [`Self::set_host`].
    #[must_use]
    pub fn new(hello_timeout: Duration) -> Self {
        Self {
            host: Arc::new(std::sync::RwLock::new(None)),
            lending: Arc::new(Mutex::new(HashMap::new())),
            next_session: Arc::new(AtomicU64::new(0)),
            hello_timeout,
        }
    }

    /// Serves `host` from now on (`None` refuses every new session).
    pub fn set_host(&self, host: Option<Arc<dyn RpcHost>>) {
        if let Ok(mut g) = self.host.write() {
            *g = host;
        }
    }

    /// Whether a host is serving the door right now.
    #[must_use]
    pub fn has_host(&self) -> bool {
        self.current_host().is_some()
    }

    fn current_host(&self) -> Option<Arc<dyn RpcHost>> {
        self.host.read().ok().and_then(|g| g.clone())
    }

    fn lending(&self) -> std::sync::MutexGuard<'_, HashMap<DeviceId, Lending>> {
        self.lending.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Closes every connection `peer` borrows memory through (its helper was stopped here), so
    /// that computer does not keep using a tunnel that leads nowhere.
    pub fn close_peer(&self, peer: &DeviceId) {
        let open: Vec<_> = self
            .lending()
            .get(peer)
            .map(|l| l.open.iter().map(|(_, conn)| conn.clone()).collect())
            .unwrap_or_default();
        Self::close_each(open, b"helper stopped");
    }

    /// Closes every connection memory is lent through.
    pub fn close_all_peers(&self) {
        let open: Vec<_> = self
            .lending()
            .values()
            .flat_map(|l| l.open.iter().map(|(_, conn)| conn.clone()))
            .collect();
        Self::close_each(open, b"helper stopped");
    }

    fn close_each(conns: Vec<WeakConnectionHandle>, reason: &[u8]) {
        for conn in conns.iter().filter_map(WeakConnectionHandle::upgrade) {
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), reason);
        }
    }

    /// Registers `conn` and closes the older connections of the same computer: it uses one
    /// tunnel, so they are left over from before it restarted or redialled, and the helper
    /// answers one client at a time.
    fn begin_session(
        &self,
        conn: &Connection,
        peer: DeviceId,
        host: Arc<dyn RpcHost>,
    ) -> Session<'_> {
        let id = self.next_session.fetch_add(1, Ordering::Relaxed);
        let older = {
            let mut all = self.lending();
            let lending = all.entry(peer).or_default();
            let older = lending.open.iter().map(|(_, conn)| conn.clone()).collect();
            lending.open.push((id, conn.weak_handle()));
            older
        };
        Self::close_each(older, b"replaced");
        Session {
            door: self,
            host,
            peer,
            id,
            counters: Arc::new(Counters::default()),
        }
    }

    const REFUSAL_CLOSE_GRACE: Duration = Duration::from_secs(2);

    async fn answer(send: &mut SendStream, answer: &RpcAnswer) {
        let _ = write_frame(send, answer).await;
    }

    async fn refuse_and_close(conn: &Connection, send: &mut SendStream, code: &str) {
        Self::answer(send, &RpcAnswer::Refused { code: code.into() }).await;
        let _ = send.finish();
        if tokio::time::timeout(Self::REFUSAL_CLOSE_GRACE, conn.closed())
            .await
            .is_err()
        {
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"refused");
        }
    }

    async fn serve(&self, conn: Connection) {
        let peer = DeviceId::from_endpoint_id(conn.remote_id());
        let route = route_for_connection(&conn);
        let Ok(Ok((mut ctrl_send, mut ctrl_recv))) =
            tokio::time::timeout(self.hello_timeout, conn.accept_bi()).await
        else {
            conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"no hello");
            return;
        };
        let hello: RpcHello =
            match tokio::time::timeout(self.hello_timeout, read_frame(&mut ctrl_recv)).await {
                Ok(Ok(h)) => h,
                _ => {
                    let refused = RpcAnswer::Refused {
                        code: codes::BAD_HELLO.into(),
                    };
                    Self::answer(&mut ctrl_send, &refused).await;
                    let _ = ctrl_send.finish();
                    conn.close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"bad hello");
                    return;
                }
            };
        if !route_allows_rpc(route) {
            Self::refuse_and_close(&conn, &mut ctrl_send, codes::NOT_ON_HOME_NETWORK).await;
            return;
        }
        let Some(host) = self.current_host() else {
            Self::refuse_and_close(&conn, &mut ctrl_send, codes::NOT_ALLOWED).await;
            return;
        };
        // Fail closed: the RPC wire protocol is specific to one llama.cpp build.
        if hello.v != RPC_VERSION
            || !valid_engine_tag(&hello.engine)
            || hello.engine != host.engine()
        {
            Self::refuse_and_close(&conn, &mut ctrl_send, codes::ENGINE_MISMATCH).await;
            return;
        }
        let session = self.begin_session(&conn, peer, Arc::clone(&host));
        let grant = match host.admit(peer).await {
            Ok(grant) => grant,
            Err(code) => {
                drop(session);
                Self::refuse_and_close(&conn, &mut ctrl_send, &code).await;
                return;
            }
        };
        if let Some(lending) = self.lending().get_mut(&peer) {
            lending.started.get_or_insert_with(Instant::now);
        }
        let mut reason: &[u8] = b"done";
        if write_frame(
            &mut ctrl_send,
            &RpcAnswer::Welcome {
                free_bytes: grant.free_bytes,
            },
        )
        .await
        .is_ok()
        {
            let target = SocketAddr::from((Ipv4Addr::LOCALHOST, grant.port));
            let mut tasks = tokio::task::JoinSet::new();
            let helper_gone = Arc::new(tokio::sync::Notify::new());
            let left_home = left_home_network(&conn);
            tokio::pin!(left_home);
            // Until the connection closes (the borrower stopping, Stop here, a removed pair):
            // each new stream is one TCP connection to the helper process.
            loop {
                let (send, recv) = tokio::select! {
                    accepted = conn.accept_bi() => match accepted {
                        Ok(stream) => stream,
                        Err(_) => break,
                    },
                    // Without a helper the borrower would keep a tunnel that leads nowhere.
                    () = helper_gone.notified() => {
                        reason = b"helper stopped";
                        break;
                    }
                    () = &mut left_home => {
                        reason = b"not on home network";
                        break;
                    }
                };
                let counters = Arc::clone(&session.counters);
                let helper_gone = Arc::clone(&helper_gone);
                tasks.spawn(async move {
                    if let Ok(tcp) = TcpStream::connect(target).await {
                        let _ = tcp.set_nodelay(true);
                        pump(tcp, send, recv, &counters).await;
                        // The helper may be what ended it.
                        if TcpStream::connect(target).await.is_ok() {
                            return;
                        }
                    }
                    helper_gone.notify_one();
                });
                while tasks.try_join_next().is_some() {}
            }
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        }
        conn.close(VarInt::from_u32(CLOSE_CODE_OK), reason);
        drop(session);
    }
}

impl ProtocolHandler for RpcDoor {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        self.serve(conn).await;
        Ok(())
    }
}

#[derive(Debug, Default)]
struct Counters {
    /// Bytes the borrower sent (host side) / sent to the helper (borrower side).
    from_peer: AtomicU64,
    to_peer: AtomicU64,
}

/// Copies both ways between a TCP stream and a QUIC stream until either side ends.
async fn pump(tcp: TcpStream, mut send: SendStream, mut recv: RecvStream, c: &Counters) {
    let (mut tcp_r, mut tcp_w) = tcp.into_split();
    let up = async {
        copy_counted(&mut tcp_r, &mut send, &c.to_peer).await;
        let _ = send.finish();
    };
    let down = async {
        copy_counted(&mut recv, &mut tcp_w, &c.from_peer).await;
        let _ = tcp_w.shutdown().await;
    };
    tokio::join!(up, down);
}

/// Copies until either side ends, counting each chunk as it goes: a session usually ends by
/// closing the connection, which fails or drops the copy.
async fn copy_counted<R, W>(r: &mut R, w: &mut W, count: &AtomicU64)
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut buf = vec![0u8; 64 * 1024];
    while let Ok(n @ 1..) = r.read(&mut buf).await {
        if w.write_all(&buf[..n]).await.is_err() {
            break;
        }
        count.fetch_add(n as u64, Ordering::Relaxed);
    }
}

// ---- Borrower side ----------------------------------------------------------------------------

/// A borrower's open tunnel: `llama-server --rpc <local_addr>` reaches the helper through it.
#[derive(Debug)]
pub struct RpcTunnel {
    conn: Connection,
    local: SocketAddr,
    free_bytes: Option<u64>,
    counters: Arc<Counters>,
    accept_task: tokio::task::JoinHandle<()>,
    ctrl_send: tokio::sync::Mutex<SendStream>,
}

impl RpcTunnel {
    /// Says hello on `conn` (already dialled on `ALPN_RPC`), and on a welcome listens on
    /// `127.0.0.1:0` and forwards every connection made there.
    pub async fn open(
        conn: Connection,
        engine: &str,
        hello_timeout: Duration,
    ) -> Result<Self, RpcError> {
        if !route_allows_rpc(route_for_connection(&conn)) {
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"not on home network");
            return Err(RpcError::NotOnHomeNetwork);
        }
        let (mut ctrl_send, mut ctrl_recv) = tokio::time::timeout(hello_timeout, conn.open_bi())
            .await
            .map_err(|_| RpcError::Lost)?
            .map_err(|e| RpcError::Closed(e.to_string()))?;
        write_frame(
            &mut ctrl_send,
            &RpcHello {
                v: RPC_VERSION,
                engine: engine.to_owned(),
            },
        )
        .await
        .map_err(|e| RpcError::Closed(e.to_string()))?;
        let answer: RpcAnswer = tokio::time::timeout(hello_timeout, read_frame(&mut ctrl_recv))
            .await
            .map_err(|_| RpcError::Lost)?
            .map_err(|e| RpcError::Closed(e.to_string()))?;
        let free_bytes = match answer {
            RpcAnswer::Welcome { free_bytes } => free_bytes,
            RpcAnswer::Refused { code } => {
                conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"refused");
                return Err(match code.as_str() {
                    codes::ENGINE_MISMATCH => RpcError::UpdateBoth,
                    codes::NOT_ON_HOME_NETWORK => RpcError::NotOnHomeNetwork,
                    _ => RpcError::Refused(code),
                });
            }
        };
        // Strictly loopback: nothing on the network can reach the tunnel's port.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|e| RpcError::Listen(e.to_string()))?;
        let local = listener
            .local_addr()
            .map_err(|e| RpcError::Listen(e.to_string()))?;
        let counters = Arc::new(Counters::default());
        let task_conn = conn.clone();
        let task_counters = Arc::clone(&counters);
        let accept_task = tokio::spawn(async move {
            let mut tasks = tokio::task::JoinSet::new();
            let left_home = left_home_network(&task_conn);
            tokio::pin!(left_home);
            let mut reason: &[u8] = b"bye";
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let Ok((tcp, from)) = accepted else { break };
                        if !from.ip().is_loopback() {
                            continue;
                        }
                        let _ = tcp.set_nodelay(true);
                        let Ok((send, recv)) = task_conn.open_bi().await else { break };
                        let c = Arc::clone(&task_counters);
                        tasks.spawn(async move { pump(tcp, send, recv, &c).await });
                    }
                    _ = task_conn.closed() => break,
                    () = &mut left_home => {
                        reason = b"not on home network";
                        break;
                    }
                }
                while tasks.try_join_next().is_some() {}
            }
            // Nothing listens for `llama-server` any more, so the tunnel must not look open.
            task_conn.close(VarInt::from_u32(CLOSE_CODE_OK), reason);
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        });
        Ok(Self {
            conn,
            local,
            free_bytes,
            counters,
            accept_task,
            ctrl_send: tokio::sync::Mutex::new(ctrl_send),
        })
    }

    /// The loopback address to pass to `llama-server --rpc`.
    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// The memory the helper reported free when it said yes.
    #[must_use]
    pub fn free_bytes(&self) -> Option<u64> {
        self.free_bytes
    }

    /// Bytes sent to and received from the helper so far.
    #[must_use]
    pub fn bytes(&self) -> (u64, u64) {
        (
            self.counters.to_peer.load(Ordering::Relaxed),
            self.counters.from_peer.load(Ordering::Relaxed),
        )
    }

    /// Whether the helper is still connected.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.conn.close_reason().is_none()
    }

    /// Resolves when the helper goes away (Stop, sleep, a removed pair, the network).
    pub async fn closed(&self) {
        self.conn.closed().await;
    }

    /// Ends the tunnel: says goodbye, stops listening and closes the connection.
    pub async fn shutdown(self) {
        if let Ok(mut s) = tokio::time::timeout(Duration::from_secs(1), self.ctrl_send.lock()).await
        {
            let _ = s.finish();
        }
        self.accept_task.abort();
        self.conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"bye");
    }

    /// Ends the tunnel through a shared reference: stops listening and closes the connection.
    pub fn close(&self) {
        self.accept_task.abort();
        self.conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"bye");
    }
}

impl Drop for RpcTunnel {
    fn drop(&mut self) {
        self.accept_task.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_home_network_carries_a_split_model() {
        assert!(route_allows_rpc(Route::Lan));
        assert!(!route_allows_rpc(Route::Relay));
        assert!(!route_allows_rpc(Route::Direct));
    }

    #[test]
    fn a_path_counts_as_home_by_its_addresses() {
        let ip = |s: &str| LocalTransportAddr::Ip(Some(s.parse().unwrap()));
        let to = |s: &str| TransportAddr::Ip(s.parse().unwrap());
        assert!(path_is_home(&ip("192.168.1.2"), &to("192.168.1.3:5000")));
        assert!(!path_is_home(&ip("192.168.1.2"), &to("8.8.8.8:5000")));
        // Public IPv6 addresses: the same /64 is the same home network.
        let local = ip("2001:db8:1:2::10");
        assert!(path_is_home(&local, &to("[2001:db8:1:2::20]:5000")));
        assert!(!path_is_home(&local, &to("[2001:db8:1:3::20]:5000")));
        assert!(!path_is_home(
            &LocalTransportAddr::Ip(None),
            &to("[2001:db8:1:2::20]:5000")
        ));
        let relay: iroh::RelayUrl = "https://relay.example.com".parse().unwrap();
        assert!(!path_is_home(
            &LocalTransportAddr::Relay(relay.clone()),
            &TransportAddr::Relay(relay)
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_that_moves_off_the_home_network_is_noticed() {
        use std::sync::atomic::AtomicBool;
        let grace = Duration::from_secs(2);
        let home = AtomicBool::new(true);
        let at_home = || home.load(Ordering::SeqCst);
        // The paths change all the time.
        let changes = || {
            Box::pin(futures_util::stream::unfold((), |()| async {
                tokio::time::sleep(Duration::from_millis(100)).await;
                Some(((), ()))
            }))
        };
        // At home it never ends, and a short detour does not end it either.
        let mut watch = Box::pin(away_for(changes(), at_home, grace));
        for away in [false, true, false, true] {
            home.store(!away, Ordering::SeqCst);
            let wait = tokio::time::timeout(Duration::from_millis(1500), &mut watch).await;
            assert!(wait.is_err());
        }
        // Away for good: more path changes do not start the grace over.
        tokio::time::timeout(Duration::from_secs(3), &mut watch)
            .await
            .expect("the connection stayed open off the home network");
        // The connection ending is not leaving home.
        let ended = away_for(futures_util::stream::empty(), || true, grace);
        assert!(
            tokio::time::timeout(Duration::from_secs(60), ended)
                .await
                .is_err()
        );
    }

    #[test]
    fn engine_tags_are_short_and_plain() {
        assert!(valid_engine_tag("b12977"));
        assert!(!valid_engine_tag(""));
        assert!(!valid_engine_tag("b1 2"));
        assert!(!valid_engine_tag(&"b".repeat(RPC_ENGINE_TAG_MAX + 1)));
        assert!(!valid_engine_tag("../etc"));
    }

    #[test]
    fn hello_and_answers_use_the_documented_wire_shape() {
        let hello = serde_json::to_value(RpcHello {
            v: 1,
            engine: "b12977".into(),
        })
        .unwrap();
        assert_eq!(hello, serde_json::json!({ "v": 1, "engine": "b12977" }));
        let w = serde_json::to_value(RpcAnswer::Welcome {
            free_bytes: Some(10),
        })
        .unwrap();
        assert_eq!(w, serde_json::json!({ "t": "welcome", "freeBytes": 10 }));
        let r = serde_json::to_value(RpcAnswer::Refused {
            code: codes::MODEL_LOADED.into(),
        })
        .unwrap();
        assert_eq!(
            r,
            serde_json::json!({ "t": "refused", "code": "modelLoaded" })
        );
    }

    #[test]
    fn a_helper_without_the_door_means_update_both() {
        assert_eq!(
            RpcError::from_link(&LinkError::NewerApp),
            RpcError::UpdateBoth
        );
        assert_eq!(
            RpcError::from_link(&LinkError::NotAllowed).code(),
            Some(codes::NOT_ALLOWED)
        );
    }

    #[tokio::test]
    async fn refused_connection_closes_within_grace_timeout() {
        use crate::endpoint::{BindMode, Gatekeeper, build_endpoint};
        use crate::identity::DeviceKey;
        use crate::limits::{ALPN_RPC, LinkTimes};
        use iroh::address_lookup::memory::MemoryLookup;
        use iroh::{EndpointAddr, TransportAddr};

        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let guest_id = guest_key.device_id();
        let host_gk = Gatekeeper::new();
        host_gk.allow_peer(guest_id);
        let door = RpcDoor::new(Duration::from_secs(2));
        let host_ep = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            crate::discovery::BlindedLookup::new(),
            host_gk,
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            crate::discovery::BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let host_addr = host_ep
            .bound_sockets()
            .into_iter()
            .find(|a| a.is_ipv4())
            .unwrap();
        let door_task = {
            let host_ep = host_ep.clone();
            tokio::spawn(async move {
                let conn = host_ep.accept().await.unwrap().await.unwrap();
                door.serve(conn).await;
            })
        };
        let addr = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(host_addr)].into_iter().collect(),
        };
        let conn = guest_ep.connect(addr, ALPN_RPC).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        write_frame(
            &mut send,
            &RpcHello {
                v: RPC_VERSION,
                engine: "b12977".into(),
            },
        )
        .await
        .unwrap();
        let reply: RpcAnswer = read_frame(&mut recv).await.unwrap();
        assert_eq!(
            reply,
            RpcAnswer::Refused {
                code: codes::NOT_ALLOWED.into()
            }
        );
        // Guest intentionally keeps the connection open; RpcDoor::serve must close it.
        tokio::time::timeout(Duration::from_secs(5), door_task)
            .await
            .expect("RpcDoor::serve did not return after refusing")
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), conn.closed())
            .await
            .expect("guest connection was not closed after refusal");
        guest_ep.close().await;
        host_ep.close().await;
    }
}
