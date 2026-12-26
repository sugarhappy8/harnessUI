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
//! Closing the connection (Stop on the helper, a removed pair, the borrower stopping) ends every
//! forwarded stream at once; the borrower's [`RpcTunnel::closed`] resolves so it can stop its
//! `llama-server` and say why.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use iroh::endpoint::{Connection, RecvStream, SendStream, VarInt};
use iroh::protocol::{AcceptError, ProtocolHandler};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use crate::identity::DeviceId;
use crate::limits::{CLOSE_CODE_OK, CLOSE_CODE_PROTOCOL_ERROR, RPC_ENGINE_TAG_MAX};
use crate::link::{BoxFuture, LinkError};
use crate::protocol::{read_frame, write_frame};
use crate::route::{Route, route_for_connection};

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

/// One lending session that ended, for the helper's audit row (never prompts or replies).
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
    /// The session for `peer` ended (its connection closed): stop the helper process.
    fn ended(&self, report: RpcReport);
}

/// `iroh::protocol::ProtocolHandler` for [`crate::limits::ALPN_RPC`].
#[derive(Clone)]
pub struct RpcDoor {
    host: Arc<std::sync::RwLock<Option<Arc<dyn RpcHost>>>>,
    hello_timeout: Duration,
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
        let grant = match host.admit(peer).await {
            Ok(grant) => grant,
            Err(code) => {
                Self::refuse_and_close(&conn, &mut ctrl_send, &code).await;
                return;
            }
        };
        let started = Instant::now();
        let counters = Arc::new(Counters::default());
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
            // Until the connection closes (the borrower stopping, Stop here, a removed pair):
            // each new stream is one TCP connection to the helper process.
            while let Ok((send, recv)) = conn.accept_bi().await {
                let counters = Arc::clone(&counters);
                tasks.spawn(async move {
                    if let Ok(tcp) = TcpStream::connect(target).await {
                        let _ = tcp.set_nodelay(true);
                        pump(tcp, send, recv, &counters).await;
                    }
                });
                while tasks.try_join_next().is_some() {}
            }
            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        }
        conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
        host.ended(RpcReport {
            peer,
            bytes_in: counters.from_peer.load(Ordering::Relaxed),
            bytes_out: counters.to_peer.load(Ordering::Relaxed),
            seconds: started.elapsed().as_secs_f64(),
        });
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
        let n = copy_counted(&mut tcp_r, &mut send).await;
        let _ = send.finish();
        n
    };
    let down = async {
        let n = copy_counted(&mut recv, &mut tcp_w).await;
        let _ = tcp_w.shutdown().await;
        n
    };
    let (sent, got) = tokio::join!(up, down);
    c.to_peer.fetch_add(sent, Ordering::Relaxed);
    c.from_peer.fetch_add(got, Ordering::Relaxed);
}

async fn copy_counted<R, W>(r: &mut R, w: &mut W) -> u64
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    tokio::io::copy(r, w).await.unwrap_or(0)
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
                }
                while tasks.try_join_next().is_some() {}
            }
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
