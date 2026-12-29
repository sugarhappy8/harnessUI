//! Authenticated host-guest links, control stream, HTTP stream hand-off, version/ALPN checks,
//! and reconnect backoff (connect-p1.md 3.5, CN1.6).

use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use iroh::endpoint::{Connection, ConnectionError, VarInt};
pub use iroh::endpoint::{RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler};
use iroh::{Endpoint, EndpointAddr, TransportAddr};
use thiserror::Error;
use tokio::sync::{Mutex, Notify, oneshot, watch};

use crate::identity::{DeviceId, sanitize_name};
use crate::limits::{
    ALPN_LINK, CLOSE_CODE_OK, CLOSE_CODE_PROTOCOL_ERROR, LinkTimes, PROTOCOL_VERSION,
};
use crate::protocol::{
    ControlMessage, HostStatus, ParsedControl, ProtocolError, read_control_frame, write_frame,
};
use crate::route::{Route, route_for_connection};

/// Boxed future helper for host callbacks.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Errors when dialling or communicating over a host-guest link.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum LinkError {
    #[error("the other computer could not be reached")]
    Unreachable,
    #[error("local network send was denied by the operating system (EHOSTUNREACH)")]
    LocalNetworkDenied,
    #[error("the other computer has sharing switched off")]
    NotSharing,
    #[error("the other computer does not allow this computer to use it")]
    NotAllowed,
    #[error("the other computer removed this computer")]
    Removed,
    #[error("the other computer is running a newer version of harnessUI")]
    NewerApp,
    #[error("the other computer is running an older version of harnessUI")]
    OlderApp,
    #[error("timed out opening a stream to the other computer")]
    StreamTimeout,
    #[error("link closed: {0}")]
    Closed(String),
}

/// Live guest-side link state shared with the tunnel, model picker, and Settings → My computers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkStateKind {
    Off,
    Connecting,
    Connected,
    Unreachable,
    NotSharing,
    NotAllowed,
    Removed,
    Newer,
    Older,
}

impl LinkStateKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Unreachable => "unreachable",
            Self::NotSharing => "notSharing",
            Self::NotAllowed => "notAllowed",
            Self::Removed => "removed",
            Self::Newer => "newer",
            Self::Older => "older",
        }
    }
}

/// Snapshot of a guest's link to one paired host.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkSnapshot {
    pub state: LinkStateKind,
    pub route: Option<Route>,
    pub host_name: Option<String>,
    pub negotiated_version: Option<u16>,
    pub status: HostStatus,
    /// Set when the host sent `ControlMessage::Stopped` on the current or last connection.
    pub host_stopped: bool,
}

impl Default for LinkSnapshot {
    fn default() -> Self {
        Self {
            state: LinkStateKind::Off,
            route: None,
            host_name: None,
            negotiated_version: None,
            status: HostStatus::default(),
            host_stopped: false,
        }
    }
}

// ---- Host-side link handler -----------------------------------------------------------------

/// Callbacks supplied by the host application (`src-tauri/src/connect/bridge.rs`) to serve
/// incoming paired-computer links.
pub trait HostLinkCallbacks: Send + Sync + std::fmt::Debug + 'static {
    /// Current host display name.
    fn host_name(&self) -> String;
    /// Whether host sharing is currently switched on.
    fn is_sharing(&self) -> bool;
    /// Current host status snapshot.
    fn current_status(&self) -> HostStatus;
    /// Subscribes to host status changes so the link pushes `Status` immediately on change.
    fn subscribe_status(&self) -> watch::Receiver<HostStatus>;
    /// Subscribes to explicit *Stop* notifications (sends `ControlMessage::Stopped` before close).
    fn subscribe_stop(&self) -> watch::Receiver<u64>;
    /// Handles a guest's `LoadRequest { key }` (OD-11d). Returns `(ok, reason)`.
    fn handle_load_request(
        &self,
        peer: DeviceId,
        key: String,
    ) -> BoxFuture<'_, (bool, Option<String>)>;
    /// Serves one HTTP/1.1 request stream opened by a paired guest.
    fn handle_http_stream(
        &self,
        peer: DeviceId,
        route: Route,
        send: SendStream,
        recv: RecvStream,
    ) -> BoxFuture<'_, ()>;
    /// Optional hook when a paired guest connects or disconnects (for session audit rows).
    fn on_peer_session(&self, _peer: DeviceId, _route: Route, _connected: bool) {}
}

/// `iroh::protocol::ProtocolHandler` for `ALPN_LINK`.
#[derive(Debug, Clone)]
pub struct HostLinkHandler {
    callbacks: Arc<dyn HostLinkCallbacks>,
    times: LinkTimes,
}

impl HostLinkHandler {
    #[must_use]
    pub fn new(callbacks: Arc<dyn HostLinkCallbacks>, times: LinkTimes) -> Self {
        Self { callbacks, times }
    }
}

impl ProtocolHandler for HostLinkHandler {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let peer = DeviceId::from_endpoint_id(conn.remote_id());
        let route = route_for_connection(&conn);

        // First bi-stream MUST be the control stream starting with `Hello`.
        let (mut ctrl_send, mut ctrl_recv) = match conn.accept_bi().await {
            Ok(pair) => pair,
            Err(_) => return Ok(()),
        };

        let first =
            match tokio::time::timeout(Duration::from_secs(10), read_control_frame(&mut ctrl_recv))
                .await
            {
                Ok(Ok(ParsedControl::Known(ControlMessage::Hello { v, app: _ }))) => v,
                Ok(Ok(_))
                | Ok(Err(
                    ProtocolError::Oversize(_) | ProtocolError::Malformed(_) | ProtocolError::Empty,
                )) => {
                    conn.close(
                        VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR),
                        b"expected hello",
                    );
                    return Ok(());
                }
                _ => {
                    conn.close(
                        VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR),
                        b"hello timeout",
                    );
                    return Ok(());
                }
            };

        let negotiated = first.min(PROTOCOL_VERSION);
        let host_name = sanitize_name(&self.callbacks.host_name());

        if !self.callbacks.is_sharing() {
            let _ = write_frame(
                &mut ctrl_send,
                &ControlMessage::SharingOff { name: host_name },
            )
            .await;
            let _ = ctrl_send.finish();
            conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"sharing off");
            return Ok(());
        }

        let initial_status = self.callbacks.current_status();
        if write_frame(
            &mut ctrl_send,
            &ControlMessage::Welcome {
                v: negotiated,
                name: host_name,
                status: initial_status,
            },
        )
        .await
        .is_err()
        {
            return Ok(());
        }

        self.callbacks.on_peer_session(peer, route, true);

        let send_lock = Arc::new(Mutex::new(ctrl_send));
        let mut status_rx = self.callbacks.subscribe_status();
        let mut stop_rx = self.callbacks.subscribe_stop();
        let initial_stop_gen = *stop_rx.borrow();

        let mut ctrl_tasks = tokio::task::JoinSet::new();

        // Task 1: Push status updates on change & periodically, plus `Stopped` on explicit stop.
        let status_send = Arc::clone(&send_lock);
        let status_conn = conn.clone();
        let status_interval = self.times.status_interval;
        let status_cb = Arc::clone(&self.callbacks);
        ctrl_tasks.spawn(async move {
            let mut ticker = tokio::time::interval(status_interval);
            ticker.tick().await; // consume immediate first tick
            loop {
                tokio::select! {
                    changed = status_rx.changed() => {
                        if changed.is_err() {
                            break;
                        }
                        let st = status_rx.borrow().clone();
                        let mut w = status_send.lock().await;
                        if write_frame(&mut *w, &ControlMessage::from_status(st)).await.is_err() {
                            break;
                        }
                    }
                    stopped = stop_rx.changed() => {
                        match stopped {
                            Ok(()) if *stop_rx.borrow() != initial_stop_gen => {
                                let mut w = status_send.lock().await;
                                let _ = write_frame(&mut *w, &ControlMessage::Stopped).await;
                                let _ = w.finish();
                                status_conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"stopped");
                                break;
                            }
                            Ok(()) => {}
                            Err(_) => break,
                        }
                    }
                    _ = ticker.tick() => {
                        let st = status_cb.current_status();
                        let mut w = status_send.lock().await;
                        if write_frame(&mut *w, &ControlMessage::from_status(st)).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });

        // Task 2: Read incoming control frames (Ping, LoadRequest, Bye, unknown -> Unsupported).
        let read_send = Arc::clone(&send_lock);
        let read_conn = conn.clone();
        let read_cb = Arc::clone(&self.callbacks);
        ctrl_tasks.spawn(async move {
            loop {
                match read_control_frame(&mut ctrl_recv).await {
                    Ok(ParsedControl::Known(ControlMessage::Ping)) => {
                        let mut w = read_send.lock().await;
                        if write_frame(&mut *w, &ControlMessage::Pong).await.is_err() {
                            break;
                        }
                    }
                    Ok(ParsedControl::Known(ControlMessage::LoadRequest { key })) => {
                        let (ok, reason) = read_cb.handle_load_request(peer, key.clone()).await;
                        let mut w = read_send.lock().await;
                        if write_frame(&mut *w, &ControlMessage::LoadAnswer { key, ok, reason })
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(ParsedControl::Known(ControlMessage::Bye)) => {
                        read_conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"bye");
                        break;
                    }
                    Ok(ParsedControl::Known(_)) => {
                        // Ignore unexpected valid control messages from guest.
                    }
                    Ok(ParsedControl::Unknown(tag)) => {
                        let mut w = read_send.lock().await;
                        if write_frame(&mut *w, &ControlMessage::Unsupported { unknown: tag })
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(
                        ProtocolError::Oversize(_)
                        | ProtocolError::Malformed(_)
                        | ProtocolError::Empty,
                    ) => {
                        read_conn
                            .close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"bad control");
                        break;
                    }
                    Err(_) => break,
                }
            }
        });

        // Main loop: accept additional bi-streams, each carrying one HTTP/1.1 request.
        let mut http_tasks = tokio::task::JoinSet::new();
        while let Ok((send, recv)) = conn.accept_bi().await {
            let cb = Arc::clone(&self.callbacks);
            http_tasks.spawn(async move {
                cb.handle_http_stream(peer, route, send, recv).await;
            });
        }

        ctrl_tasks.abort_all();
        http_tasks.abort_all();
        while ctrl_tasks.join_next().await.is_some() {}
        while http_tasks.join_next().await.is_some() {}
        self.callbacks.on_peer_session(peer, route, false);
        Ok(())
    }
}

// ---- Guest-side PeerLink --------------------------------------------------------------------

/// Error classifier turning an iroh connect/close error into a `LinkError` (detecting 403
/// `not paired`/`not allowed`, ALPN mismatch for newer/older app, and macOS `EHOSTUNREACH`).
#[must_use]
pub fn classify_connect_error(err: &str, peer_alpn_hint: Option<&[u8]>) -> LinkError {
    if let Some(alpn) = peer_alpn_hint
        && let Some(ver) = parse_link_alpn_version(alpn)
    {
        if ver > PROTOCOL_VERSION {
            return LinkError::NewerApp;
        }
        if ver < PROTOCOL_VERSION {
            return LinkError::OlderApp;
        }
    }
    let lower = err.to_ascii_lowercase();
    if lower.contains("no application protocol")
        || lower.contains("no_application_protocol")
        || lower.contains("noapplicationprotocol")
        || lower.contains("error 120")
        || lower.contains("0x178")
        || lower.contains("crypto(120)")
        || lower.contains("alpn")
        || lower.contains("application protocol")
    {
        return LinkError::NewerApp;
    }
    if lower.contains("not paired") {
        return LinkError::Removed;
    }
    if lower.contains("not allowed") || lower.contains("403") {
        return LinkError::NotAllowed;
    }
    if lower.contains("no route to host")
        || lower.contains("os error 65")
        || lower.contains("ehostunreach")
    {
        return LinkError::LocalNetworkDenied;
    }
    LinkError::Unreachable
}

/// Parses `harnessui/link/<N>` into `Some(N)`.
#[must_use]
pub fn parse_link_alpn_version(alpn: &[u8]) -> Option<u16> {
    let text = std::str::from_utf8(alpn).ok()?;
    let ver = text.strip_prefix("harnessui/link/")?;
    ver.parse::<u16>().ok()
}

/// Compares a peer's link ALPN against ours, returning `Err(LinkError::NewerApp)` or
/// `Err(LinkError::OlderApp)` when versions differ.
pub fn check_link_alpn(peer_alpn: &[u8]) -> Result<(), LinkError> {
    let Some(ver) = parse_link_alpn_version(peer_alpn) else {
        return Err(LinkError::NewerApp);
    };
    if ver > PROTOCOL_VERSION {
        Err(LinkError::NewerApp)
    } else if ver < PROTOCOL_VERSION {
        Err(LinkError::OlderApp)
    } else {
        Ok(())
    }
}

/// Dials `host_id` on `alpn` at `addrs` (plus the endpoint's lookups), adding `relay` only when
/// it is the user's own configured relay (foreign relays are stripped, CN2.1). Errors are
/// classified like the link's (`NewerApp` covers a host that does not speak `alpn`).
pub async fn dial(
    endpoint: &Endpoint,
    host_id: DeviceId,
    addrs: &[SocketAddr],
    relay: Option<&iroh::RelayUrl>,
    alpn: &[u8],
    dial_timeout: Duration,
) -> Result<Connection, LinkError> {
    let mut transport_addrs: std::collections::BTreeSet<TransportAddr> =
        addrs.iter().copied().map(TransportAddr::Ip).collect();
    if let Some(url) = relay {
        transport_addrs.insert(TransportAddr::Relay(url.clone()));
    }
    let target = crate::relay::strip_foreign_relays(
        EndpointAddr {
            id: host_id.to_endpoint_id(),
            addrs: transport_addrs,
        },
        relay,
    );
    tokio::time::timeout(dial_timeout, endpoint.connect(target, alpn))
        .await
        .map_err(|_| LinkError::Unreachable)?
        .map_err(|e| classify_connect_error(&format!("{e:?}"), None))
}

/// Runs `reader` to its end, calling `on_change` for every item of `changes` meanwhile. `reader`
/// is one future for its whole life: a change must never drop a frame it has read half of.
async fn run_beside<S>(
    mut changes: S,
    mut on_change: impl FnMut(),
    reader: impl Future<Output = ()>,
) where
    S: futures_util::Stream + Unpin,
{
    use futures_util::StreamExt as _;
    let watch = async {
        while changes.next().await.is_some() {
            on_change();
        }
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = watch => {}
        () = reader => {}
    }
}

type LoadAnswerTx = oneshot::Sender<(bool, Option<String>)>;

/// Load requests waiting for the host's answer, by key; `None` once the link has ended, when no
/// answer can come any more. Dropping a sender fails its request at once.
type PendingLoads = Arc<Mutex<Option<HashMap<String, Vec<LoadAnswerTx>>>>>;

/// Active guest connection to one paired host, owning its control stream and opening HTTP streams.
pub struct PeerSession {
    conn: Connection,
    ctrl_send: Arc<Mutex<SendStream>>,
    snapshot_tx: watch::Sender<LinkSnapshot>,
    pending_loads: PendingLoads,
    ctrl_task: tokio::task::JoinHandle<()>,
    closed_notify: Arc<Notify>,
}

impl std::fmt::Debug for PeerSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeerSession")
            .field("snapshot", &*self.snapshot_tx.borrow())
            .finish()
    }
}

impl PeerSession {
    /// Dials `host_id` at `addrs` (plus whatever the endpoint's `MemoryLookup` and `BlindedLookup`
    /// hold), completes the `Hello`/`Welcome` handshake on the control stream, and starts
    /// listening for `Status`, `LoadAnswer`, `Stopped`, and live path/route changes.
    pub async fn connect(
        endpoint: &Endpoint,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<Self, LinkError> {
        Self::connect_with_relay(endpoint, host_id, addrs, None, app_version, dial_timeout).await
    }

    /// Same as [`Self::connect`], optionally including the user's configured `relay` URL when
    /// dialling a peer away from home (CN2.1).
    pub async fn connect_with_relay(
        endpoint: &Endpoint,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        relay: Option<&iroh::RelayUrl>,
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<Self, LinkError> {
        Self::connect_with_alpn_and_relay(
            endpoint,
            host_id,
            addrs,
            relay,
            ALPN_LINK,
            app_version,
            dial_timeout,
        )
        .await
    }

    /// Same as [`Self::connect`] with an explicit ALPN (used in version/ALPN mismatch tests).
    pub async fn connect_with_alpn(
        endpoint: &Endpoint,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        alpn: &[u8],
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<Self, LinkError> {
        Self::connect_with_alpn_and_relay(
            endpoint,
            host_id,
            addrs,
            None,
            alpn,
            app_version,
            dial_timeout,
        )
        .await
    }

    /// Full dial entry point with explicit ALPN and optional allowed relay URL.
    pub async fn connect_with_alpn_and_relay(
        endpoint: &Endpoint,
        host_id: DeviceId,
        addrs: &[SocketAddr],
        relay: Option<&iroh::RelayUrl>,
        alpn: &[u8],
        app_version: &str,
        dial_timeout: Duration,
    ) -> Result<Self, LinkError> {
        let conn = dial(endpoint, host_id, addrs, relay, alpn, dial_timeout).await?;

        let (mut ctrl_send, mut ctrl_recv) = conn
            .open_bi()
            .await
            .map_err(|e| classify_connection_error(&e))?;

        write_frame(
            &mut ctrl_send,
            &ControlMessage::Hello {
                v: PROTOCOL_VERSION,
                app: app_version.to_owned(),
            },
        )
        .await
        .map_err(|e| LinkError::Closed(e.to_string()))?;

        let first = tokio::time::timeout(dial_timeout, read_control_frame(&mut ctrl_recv))
            .await
            .map_err(|_| LinkError::Unreachable)?;

        let (negotiated_v, host_name, initial_status) = match first {
            Ok(ParsedControl::Known(ControlMessage::Welcome { v, name, status })) => {
                (v.min(PROTOCOL_VERSION), sanitize_name(&name), status)
            }
            Ok(ParsedControl::Known(ControlMessage::SharingOff { .. })) => {
                conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"sharing off");
                return Err(LinkError::NotSharing);
            }
            Ok(_) => {
                conn.close(
                    VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR),
                    b"expected welcome",
                );
                return Err(LinkError::Closed("unexpected handshake reply".into()));
            }
            Err(_) => {
                if let Some(reason) = conn.close_reason() {
                    return Err(classify_connection_error(&reason));
                }
                return Err(LinkError::Unreachable);
            }
        };

        let route = route_for_connection(&conn);
        let initial = LinkSnapshot {
            state: LinkStateKind::Connected,
            route: Some(route),
            host_name: Some(host_name),
            negotiated_version: Some(negotiated_v),
            status: initial_status,
            host_stopped: false,
        };
        let (snapshot_tx, _) = watch::channel(initial);
        let pending_loads: PendingLoads = Arc::new(Mutex::new(Some(HashMap::new())));
        let ctrl_send = Arc::new(Mutex::new(ctrl_send));
        let closed_notify = Arc::new(Notify::new());

        let task_tx = snapshot_tx.clone();
        let task_loads = Arc::clone(&pending_loads);
        let task_send = Arc::clone(&ctrl_send);
        let task_conn = conn.clone();
        let task_notify = Arc::clone(&closed_notify);

        let ctrl_task = tokio::spawn(async move {
            let on_path_change = || {
                let next_route = route_for_connection(&task_conn);
                task_tx.send_modify(|snap| {
                    snap.route = Some(next_route);
                });
            };
            let read_frames = async {
                loop {
                    match read_control_frame(&mut ctrl_recv).await {
                        Ok(ParsedControl::Known(ControlMessage::Status {
                            model,
                            loading,
                            busy_here,
                            queue,
                            can_load,
                            addrs,
                            relay,
                            free_memory_bytes,
                        })) => {
                            task_tx.send_modify(|snap| {
                                snap.status = HostStatus {
                                    model,
                                    loading,
                                    busy_here,
                                    queue,
                                    can_load,
                                    addrs,
                                    relay,
                                    free_memory_bytes,
                                };
                            });
                        }
                        Ok(ParsedControl::Known(ControlMessage::LoadAnswer {
                            key,
                            ok,
                            reason,
                        })) => {
                            let waiting = task_loads
                                .lock()
                                .await
                                .as_mut()
                                .and_then(|loads| loads.remove(&key));
                            for tx in waiting.into_iter().flatten() {
                                let _ = tx.send((ok, reason.clone()));
                            }
                        }
                        Ok(ParsedControl::Known(ControlMessage::Stopped)) => {
                            task_tx.send_modify(|snap| {
                                snap.host_stopped = true;
                                snap.state = LinkStateKind::NotSharing;
                            });
                            break;
                        }
                        Ok(ParsedControl::Known(ControlMessage::Pong))
                        | Ok(ParsedControl::Known(ControlMessage::Unsupported { .. }))
                        | Ok(ParsedControl::Known(_)) => {}
                        Ok(ParsedControl::Unknown(tag)) => {
                            let mut w = task_send.lock().await;
                            let _ =
                                write_frame(&mut *w, &ControlMessage::Unsupported { unknown: tag })
                                    .await;
                        }
                        Err(
                            ProtocolError::Oversize(_)
                            | ProtocolError::Malformed(_)
                            | ProtocolError::Empty,
                        ) => {
                            task_conn
                                .close(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR), b"bad frame");
                            task_tx.send_modify(|snap| {
                                if !snap.host_stopped {
                                    snap.state = LinkStateKind::Unreachable;
                                }
                            });
                            break;
                        }
                        Err(_) => {
                            let next_state = task_conn
                                .close_reason()
                                .map(|r| match classify_connection_error(&r) {
                                    LinkError::Removed => LinkStateKind::Removed,
                                    LinkError::NotAllowed => LinkStateKind::NotAllowed,
                                    LinkError::NotSharing => LinkStateKind::NotSharing,
                                    _ => LinkStateKind::Unreachable,
                                })
                                .unwrap_or(LinkStateKind::Unreachable);
                            task_tx.send_modify(|snap| {
                                if !snap.host_stopped {
                                    snap.state = next_state;
                                }
                            });
                            break;
                        }
                    }
                }
            };
            run_beside(task_conn.paths_stream(), on_path_change, read_frames).await;
            // Fail any pending load requests on disconnect.
            task_loads.lock().await.take();
            task_notify.notify_waiters();
        });

        Ok(Self {
            conn,
            ctrl_send,
            snapshot_tx,
            pending_loads,
            ctrl_task,
            closed_notify,
        })
    }

    /// Current live snapshot.
    #[must_use]
    pub fn snapshot(&self) -> LinkSnapshot {
        self.snapshot_tx.borrow().clone()
    }

    /// Subscribes to live status/state updates from the host.
    #[must_use]
    pub fn subscribe(&self) -> watch::Receiver<LinkSnapshot> {
        self.snapshot_tx.subscribe()
    }

    /// True if the underlying QUIC connection is still open.
    #[must_use]
    pub fn is_alive(&self) -> bool {
        self.conn.close_reason().is_none()
    }

    /// Waits until the control stream exits / connection closes.
    pub async fn closed(&self) {
        if !self.is_alive() {
            return;
        }
        self.closed_notify.notified().await;
    }

    /// Opens one bidirectional QUIC stream for a single HTTP/1.1 request and response.
    pub async fn open_http_stream(
        &self,
        timeout: Duration,
    ) -> Result<(SendStream, RecvStream), LinkError> {
        tokio::time::timeout(timeout, self.conn.open_bi())
            .await
            .map_err(|_| LinkError::StreamTimeout)?
            .map_err(|e| classify_connection_error(&e))
    }

    /// Sends a `Ping` on the control stream.
    pub async fn send_ping(&self) -> Result<(), LinkError> {
        let mut w = self.ctrl_send.lock().await;
        write_frame(&mut *w, &ControlMessage::Ping)
            .await
            .map_err(|e| LinkError::Closed(e.to_string()))
    }

    /// Sends an arbitrary raw JSON frame on the control stream (used in forward-compat tests).
    pub async fn send_raw_control(&self, json: &serde_json::Value) -> Result<(), LinkError> {
        let mut w = self.ctrl_send.lock().await;
        write_frame(&mut *w, json)
            .await
            .map_err(|e| LinkError::Closed(e.to_string()))
    }

    /// Asks the host to load an installed chat model by opaque `key` (OD-11d). The host answers
    /// once the load is over, which takes minutes for a big model; `LinkError::StreamTimeout`
    /// means that it did not within `timeout`, and a link that ends fails the request at once.
    /// Requests for the same model share the first answer.
    pub async fn request_load(
        &self,
        key: String,
        timeout: Duration,
    ) -> Result<(bool, Option<String>), LinkError> {
        let ended = || LinkError::Closed("link closed while loading".into());
        let (tx, rx) = oneshot::channel();
        match self.pending_loads.lock().await.as_mut() {
            Some(loads) => loads.entry(key.clone()).or_default().push(tx),
            None => return Err(ended()),
        }
        let sent = {
            let mut w = self.ctrl_send.lock().await;
            write_frame(&mut *w, &ControlMessage::LoadRequest { key: key.clone() }).await
        };
        if let Err(e) = sent {
            drop(rx);
            self.forget_ended_loads(&key).await;
            return Err(LinkError::Closed(e.to_string()));
        }
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(ans)) => Ok(ans),
            Ok(Err(_)) => Err(ended()),
            Err(_) => {
                self.forget_ended_loads(&key).await;
                Err(LinkError::StreamTimeout)
            }
        }
    }

    /// Forgets the requests for `key` that nobody waits for any more.
    async fn forget_ended_loads(&self, key: &str) {
        if let Some(loads) = self.pending_loads.lock().await.as_mut()
            && let Some(waiting) = loads.get_mut(key)
        {
            waiting.retain(|tx| !tx.is_closed());
            if waiting.is_empty() {
                loads.remove(key);
            }
        }
    }

    /// Sends `Bye` and closes the QUIC connection cleanly with code 0.
    pub async fn close_gracefully(&self) {
        {
            let mut w = self.ctrl_send.lock().await;
            let _ = write_frame(&mut *w, &ControlMessage::Bye).await;
            let _ = w.finish();
        }
        self.conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"bye");
        self.ctrl_task.abort();
        self.pending_loads.lock().await.take();
    }
}

impl Drop for PeerSession {
    fn drop(&mut self) {
        self.ctrl_task.abort();
    }
}

fn classify_connection_error(err: &ConnectionError) -> LinkError {
    match err {
        ConnectionError::ApplicationClosed(app) => {
            let code = app.error_code.into_inner();
            let reason = String::from_utf8_lossy(&app.reason);
            if code == 403 {
                if reason.contains("not paired") {
                    return LinkError::Removed;
                }
                return LinkError::NotAllowed;
            }
            if reason.contains("sharing off") || reason.contains("stopped") {
                return LinkError::NotSharing;
            }
            LinkError::Closed(reason.into_owned())
        }
        other => classify_connect_error(&other.to_string(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discovery::BlindedLookup;
    use crate::endpoint::{BindMode, Gatekeeper, build_endpoint, build_endpoint_with_alpns};
    use crate::identity::DeviceKey;
    use crate::limits::reconnect_delay;
    use iroh::address_lookup::MemoryLookup;
    use iroh::protocol::Router;

    #[derive(Debug)]
    struct TestCallbacks {
        name: String,
        sharing: Arc<std::sync::atomic::AtomicBool>,
        status_tx: watch::Sender<HostStatus>,
        stop_tx: watch::Sender<u64>,
    }

    impl HostLinkCallbacks for TestCallbacks {
        fn host_name(&self) -> String {
            self.name.clone()
        }
        fn is_sharing(&self) -> bool {
            self.sharing.load(std::sync::atomic::Ordering::SeqCst)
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
            key: String,
        ) -> BoxFuture<'_, (bool, Option<String>)> {
            Box::pin(async move {
                if key == "slow" {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                } else if key == "never" {
                    std::future::pending::<()>().await;
                }
                (true, None)
            })
        }
        fn handle_http_stream(
            &self,
            _peer: DeviceId,
            _route: Route,
            mut send: SendStream,
            mut recv: RecvStream,
        ) -> BoxFuture<'_, ()> {
            Box::pin(async move {
                let mut buf = [0u8; 64];
                if let Ok(Some(n)) = recv.read(&mut buf).await {
                    let _ = send.write_all(&buf[..n]).await;
                }
                // Hold stream open briefly so concurrent-stream limit tests see it open.
                tokio::time::sleep(Duration::from_millis(200)).await;
                let _ = send.finish();
            })
        }
    }

    #[test]
    fn reconnect_backoff_follows_1_2_4_8_30_schedule() {
        assert_eq!(reconnect_delay(0), Duration::from_secs(1));
        assert_eq!(reconnect_delay(1), Duration::from_secs(2));
        assert_eq!(reconnect_delay(2), Duration::from_secs(4));
        assert_eq!(reconnect_delay(3), Duration::from_secs(8));
        assert_eq!(reconnect_delay(4), Duration::from_secs(30));
        assert_eq!(reconnect_delay(99), Duration::from_secs(30));
    }

    #[tokio::test]
    async fn a_path_change_does_not_lose_half_a_frame() {
        use tokio::io::AsyncWriteExt as _;
        let (mut tx, mut rx) = tokio::io::duplex(1024);
        let change = Box::pin(futures_util::stream::once(tokio::time::sleep(
            Duration::from_millis(20),
        )));
        let changed = std::sync::atomic::AtomicUsize::new(0);
        let mut got = None;
        let body = serde_json::to_vec(&ControlMessage::Pong).unwrap();
        let writer = async {
            // The length arrives, then the path changes, then the body arrives.
            tx.write_all(&(body.len() as u32).to_be_bytes())
                .await
                .unwrap();
            tokio::time::sleep(Duration::from_millis(60)).await;
            tx.write_all(&body).await.unwrap();
        };
        let reader = async { got = Some(read_control_frame(&mut rx).await) };
        let on_change = || {
            changed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        };
        tokio::join!(writer, run_beside(change, on_change, reader));
        assert_eq!(changed.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(
            matches!(got, Some(Ok(ParsedControl::Known(ControlMessage::Pong)))),
            "got {got:?}"
        );
    }

    #[tokio::test]
    async fn a_bad_frame_from_the_host_ends_as_unreachable() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_key.device_id());
        let mut eps = Vec::new();
        for (key, gk) in [(&host_key, gk), (&guest_key, Gatekeeper::new())] {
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
                let (mut send, mut recv) = conn.accept_bi().await.unwrap();
                read_control_frame(&mut recv).await.unwrap();
                let welcome = ControlMessage::Welcome {
                    v: PROTOCOL_VERSION,
                    name: "Host".into(),
                    status: HostStatus::default(),
                };
                write_frame(&mut send, &welcome).await.unwrap();
                // An empty frame is never valid.
                send.write_all(&0u32.to_be_bytes()).await.unwrap();
                conn.closed().await;
            }
        });
        let session = PeerSession::connect(
            &eps[1],
            host_key.device_id(),
            &eps[0].bound_sockets(),
            "0.6.0",
            Duration::from_secs(5),
        )
        .await
        .unwrap();
        let mut snaps = session.subscribe();
        tokio::time::timeout(
            Duration::from_secs(5),
            snaps.wait_for(|s| s.state == LinkStateKind::Unreachable),
        )
        .await
        .expect("the link still says it is connected")
        .unwrap();
        host_task.await.unwrap();
        for ep in eps {
            ep.close().await;
        }
    }

    #[tokio::test]
    async fn load_requests_share_an_answer_and_end_with_the_link() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_key.device_id());
        let mut eps = Vec::new();
        for (key, gk) in [(&host_key, gk), (&guest_key, Gatekeeper::new())] {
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
        let cb = Arc::new(TestCallbacks {
            name: "Host".into(),
            sharing: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            status_tx: watch::channel(HostStatus::default()).0,
            stop_tx: watch::channel(0u64).0,
        });
        let router = Router::builder(eps[0].clone())
            .accept(
                ALPN_LINK,
                HostLinkHandler::new(Arc::clone(&cb) as _, LinkTimes::default()),
            )
            .spawn();
        let host_addrs = eps[0].bound_sockets();
        let connect = || {
            PeerSession::connect(
                &eps[1],
                host_key.device_id(),
                &host_addrs,
                "0.6.0",
                Duration::from_secs(5),
            )
        };
        let long = Duration::from_secs(600);

        // The same model asked for twice: one that gives up leaves the others waiting.
        let session = connect().await.unwrap();
        let (gave_up, first, second) = tokio::join!(
            session.request_load("slow".into(), Duration::from_millis(50)),
            session.request_load("slow".into(), long),
            session.request_load("slow".into(), long),
        );
        assert_eq!(gave_up, Err(LinkError::StreamTimeout));
        assert_eq!(first, Ok((true, None)));
        assert_eq!(second, Ok((true, None)));

        // Closed here, or stopped there: nobody waits for an answer that cannot come.
        let soon = Duration::from_secs(5);
        for closed_here in [true, false] {
            let session = connect().await.unwrap();
            let (loaded, ()) = tokio::join!(
                tokio::time::timeout(soon, session.request_load("never".into(), long)),
                async {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    if closed_here {
                        session.close_gracefully().await;
                    } else {
                        cb.stop_tx.send_modify(|stops| *stops += 1);
                    }
                }
            );
            assert!(
                matches!(loaded, Ok(Err(LinkError::Closed(_)))),
                "{loaded:?}"
            );
            let after =
                tokio::time::timeout(soon, session.request_load("never".into(), long)).await;
            assert!(matches!(after, Ok(Err(LinkError::Closed(_)))), "{after:?}");
        }

        drop(session);
        let _ = router.shutdown().await;
        for ep in eps {
            ep.close().await;
        }
    }

    #[tokio::test]
    async fn a_fifth_bi_stream_is_refused() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_key.device_id());

        let (status_tx, _) = watch::channel(HostStatus::default());
        let (stop_tx, _) = watch::channel(0u64);
        let cb = Arc::new(TestCallbacks {
            name: "Host".into(),
            sharing: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            status_tx,
            stop_tx,
        });

        let host_ep = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk,
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let host_addr = host_ep.bound_sockets()[0];
        let router = Router::builder(host_ep.clone())
            .accept(ALPN_LINK, HostLinkHandler::new(cb, LinkTimes::default()))
            .spawn();

        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let session = PeerSession::connect(
            &guest_ep,
            host_key.device_id(),
            &[host_addr],
            "0.6.0",
            Duration::from_secs(5),
        )
        .await
        .unwrap();

        // Stream 1 is the control stream; streams 2, 3, 4 succeed (total = 4 bi streams).
        let mut open = Vec::new();
        for _ in 0..3 {
            let (mut s, r) = session
                .open_http_stream(Duration::from_secs(2))
                .await
                .unwrap();
            s.write_all(b"hi").await.unwrap();
            open.push((s, r));
        }

        // Stream 5 blocks past the short open_stream_timeout because QUIC max_concurrent_bidi_streams = 4.
        let fifth = session.open_http_stream(Duration::from_millis(120)).await;
        assert_eq!(fifth.unwrap_err(), LinkError::StreamTimeout);

        drop(open);
        session.close_gracefully().await;
        guest_ep.close().await;
        let _ = router.shutdown().await;
    }

    #[tokio::test]
    async fn a_newer_hello_version_is_answered_with_version_one() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_key.device_id());

        let (status_tx, _) = watch::channel(HostStatus::default());
        let (stop_tx, _) = watch::channel(0u64);
        let cb = Arc::new(TestCallbacks {
            name: "Host".into(),
            sharing: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            status_tx,
            stop_tx,
        });
        let host_ep = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk,
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let host_addr = host_ep.bound_sockets()[0];
        let router = Router::builder(host_ep.clone())
            .accept(ALPN_LINK, HostLinkHandler::new(cb, LinkTimes::default()))
            .spawn();

        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let target = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(host_addr)].into_iter().collect(),
        };
        let conn = guest_ep.connect(target, ALPN_LINK).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        write_frame(
            &mut send,
            &ControlMessage::Hello {
                v: 9,
                app: "9.0.0".into(),
            },
        )
        .await
        .unwrap();
        let reply = read_control_frame(&mut recv).await.unwrap();
        match reply {
            ParsedControl::Known(ControlMessage::Welcome { v, .. }) => assert_eq!(v, 1),
            other => panic!("expected Welcome v=1, got {other:?}"),
        }
        conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
        guest_ep.close().await;
        let _ = router.shutdown().await;
    }

    #[tokio::test]
    async fn an_alpn_mismatch_reports_a_newer_or_older_app() {
        assert_eq!(
            check_link_alpn(b"harnessui/link/2"),
            Err(LinkError::NewerApp)
        );
        assert_eq!(
            check_link_alpn(b"harnessui/link/0"),
            Err(LinkError::OlderApp)
        );
        assert_eq!(check_link_alpn(b"harnessui/link/1"), Ok(()));

        // Real QUIC handshake against a host speaking only `harnessui/link/2` reports NewerApp.
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let host_ep = build_endpoint_with_alpns(
            &host_key,
            BindMode::Loopback(0),
            vec![b"harnessui/link/2".to_vec()],
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let host_addr = host_ep.bound_sockets()[0];
        let host_task = tokio::spawn({
            let host_ep = host_ep.clone();
            async move {
                if let Some(inc) = host_ep.accept().await {
                    let _ = inc.await;
                }
            }
        });
        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let err = PeerSession::connect(
            &guest_ep,
            host_key.device_id(),
            &[host_addr],
            "0.6.0",
            Duration::from_secs(3),
        )
        .await
        .unwrap_err();
        assert_eq!(err, LinkError::NewerApp);
        host_task.abort();
        guest_ep.close().await;
        host_ep.close().await;
    }

    #[tokio::test]
    async fn unknown_message_types_get_unsupported_and_are_ignored() {
        let host_key = DeviceKey::generate();
        let guest_key = DeviceKey::generate();
        let gk = Gatekeeper::new();
        gk.allow_peer(guest_key.device_id());

        let (status_tx, _) = watch::channel(HostStatus::default());
        let (stop_tx, _) = watch::channel(0u64);
        let cb = Arc::new(TestCallbacks {
            name: "Host".into(),
            sharing: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            status_tx,
            stop_tx,
        });
        let host_ep = build_endpoint(
            &host_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            gk,
            LinkTimes::default(),
        )
        .await
        .unwrap();
        let host_addr = host_ep.bound_sockets()[0];
        let router = Router::builder(host_ep.clone())
            .accept(ALPN_LINK, HostLinkHandler::new(cb, LinkTimes::default()))
            .spawn();

        let guest_ep = build_endpoint(
            &guest_key,
            BindMode::Loopback(0),
            MemoryLookup::new(),
            BlindedLookup::new(),
            Gatekeeper::new(),
            LinkTimes::default(),
        )
        .await
        .unwrap();

        let target = EndpointAddr {
            id: host_key.device_id().to_endpoint_id(),
            addrs: [TransportAddr::Ip(host_addr)].into_iter().collect(),
        };
        let conn = guest_ep.connect(target, ALPN_LINK).await.unwrap();
        let (mut send, mut recv) = conn.open_bi().await.unwrap();
        write_frame(
            &mut send,
            &ControlMessage::Hello {
                v: 1,
                app: "0.6.0".into(),
            },
        )
        .await
        .unwrap();
        let _welcome = read_control_frame(&mut recv).await.unwrap();

        // Send unknown message tag -> host answers Unsupported { t } and keeps link alive.
        write_frame(
            &mut send,
            &serde_json::json!({"t": "futureCommand", "x": 1}),
        )
        .await
        .unwrap();
        let reply = read_control_frame(&mut recv).await.unwrap();
        assert_eq!(
            reply,
            ParsedControl::Known(ControlMessage::Unsupported {
                unknown: "futureCommand".into()
            })
        );

        // Link still works afterward (Ping -> Pong).
        write_frame(&mut send, &ControlMessage::Ping).await.unwrap();
        let pong = read_control_frame(&mut recv).await.unwrap();
        assert_eq!(pong, ParsedControl::Known(ControlMessage::Pong));

        conn.close(VarInt::from_u32(CLOSE_CODE_OK), b"done");
        guest_ep.close().await;
        let _ = router.shutdown().await;
    }
}
