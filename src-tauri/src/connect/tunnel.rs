//! Guest-side per-device loopback HTTP/1.1 tunnel to a paired host's QUIC link (CN1.8a, CN1.8c, CN1.13).
//!
//! Security invariants:
//! - Binds `127.0.0.1:<tunnelPort>` only (never another interface).
//! - Runs `share::proxy::check_target` (plain path, exact Host `127.0.0.1:<port>` or `localhost:<port>`,
//!   no `Origin`) and `share::proxy::key_matches` (constant-time check against keychain tunnel key)
//!   before reading the body or touching the link.
//! - Accepts only exact proxy paths (`GET /v1/models`, `POST /v1/chat/completions`,
//!   `POST /v1/responses`, `POST /v1/messages`, `POST /v1/messages/count_tokens`).
//! - Strips `authorization` and `x-api-key`, sets `Host: harnessui.peer`, enforces 32 MiB body cap,
//!   and streams the request/response over a dedicated QUIC bi-stream (5s stream-open timeout).
//! - Answers `GET /v1/models` locally from the cached `LinkSnapshot` with no round trip.
//! - Answers host link failures with HTTP **424** (`type: "harnessui_computer"`) and the exact
//!   plain sentence so `crates/agent` shows it as written without retries. A link whose streams
//!   are all taken is not a failure: it answers the host's own HTTP 429 `computer_busy`.

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
#[cfg(test)]
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use bytes::Bytes;
use connect::identity::DeviceId;
use connect::limits::TUNNEL_OPEN_STREAM_TIMEOUT_SECS;
use connect::link::{BoxFuture, LinkError, LinkSnapshot, LinkStateKind, PeerSession};
use http::{HeaderMap, HeaderValue, Request, Response, StatusCode, header};
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_util::sync::{CancellationToken, DropGuard};
use zeroize::Zeroizing;

use super::dto::LoadOnResultDto;
use super::words;
use crate::share::proxy::{
    self, Api, HEADER_TIMEOUT, MAX_BODY, MAX_CONNECTIONS, PEER_HOST, Refused, Route, check_target,
    error_body, key_matches, models_body, peer_busy_response, route,
};

type Body = BoxBody<Bytes, io::Error>;

/// How long a paired computer may take to load a model asked for from here. It answers once the
/// load is over: it may first wait for its model to be free, and gives the load itself up to 15
/// minutes (`runtime_manager::load_timeout`). A link that ends stops the wait at once.
const REMOTE_LOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);

/// Why a paired computer's stream cut off mid-reply (queried by `turns.rs`, CN1.8c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutOffCause {
    ModelChanged,
    StoppedThere,
}

/// Callback supplied by `ConnectState` so a tunnel lazily ensures/dials the QUIC link to its host.
pub trait TunnelDialer: Send + Sync + std::fmt::Debug + 'static {
    fn dial_or_get(&self, peer: DeviceId) -> BoxFuture<'_, Result<Arc<PeerSession>, LinkError>>;
    fn cached_snapshot(&self, peer: DeviceId) -> LinkSnapshot;
    fn record_link_error(&self, peer: DeviceId, err: &LinkError);
}

/// One running loopback tunnel for a paired host (`i_use_theirs = true`).
pub struct DeviceTunnel {
    pub peer: DeviceId,
    pub provider_id: i64,
    pub port: u16,
    name: Arc<RwLock<String>>,
    cutoff_cause: Arc<Mutex<Option<CutOffCause>>>,
    #[cfg(test)]
    refused: Arc<AtomicU64>,
    cancel: CancellationToken,
    task: tokio::task::JoinHandle<()>,
}

impl std::fmt::Debug for DeviceTunnel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceTunnel")
            .field("peer", &self.peer)
            .field("provider_id", &self.provider_id)
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

struct TunnelShared {
    peer: DeviceId,
    port: u16,
    name: Arc<RwLock<String>>,
    key: Arc<RwLock<Zeroizing<String>>>,
    dialer: Arc<dyn TunnelDialer>,
    cutoff_cause: Arc<Mutex<Option<CutOffCause>>>,
    refused: Arc<AtomicU64>,
    refusal_window: Mutex<Option<(Instant, u32)>>,
}

impl TunnelShared {
    fn computer_name(&self) -> String {
        self.name.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn key(&self) -> Zeroizing<String> {
        self.key.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn allow_refusal(&self) -> bool {
        let now = Instant::now();
        let mut g = self
            .refusal_window
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match *g {
            Some((since, ref mut n)) if now.duration_since(since) < Duration::from_secs(1) => {
                *n = n.saturating_add(1);
                *n <= proxy::REFUSALS_PER_SECOND
            }
            _ => {
                *g = Some((now, 1));
                true
            }
        }
    }

    fn refuse(&self, api: Option<Api>, why: Refused) -> Response<Body> {
        self.refused.fetch_add(1, Ordering::Relaxed);
        if !self.allow_refusal() {
            let mut resp = Response::new(full(Bytes::new()));
            *resp.status_mut() = StatusCode::TOO_MANY_REQUESTS;
            resp.headers_mut()
                .insert(header::CONNECTION, HeaderValue::from_static("close"));
            return resp;
        }
        let (status, message, code) = match why {
            Refused::Host | Refused::Origin => (StatusCode::FORBIDDEN, "Forbidden.", None),
            Refused::Key => (
                StatusCode::UNAUTHORIZED,
                "Invalid API key.",
                Some("invalid_api_key"),
            ),
        };
        let mut resp = json_response(status, &error_body(api, status, message, code));
        resp.headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
        resp
    }
}

impl DeviceTunnel {
    /// Binds `127.0.0.1:<port>` (or an ephemeral loopback port when `port == 0` in tests) and
    /// spawns the HTTP/1.1 accept loop.
    pub async fn start(
        peer: DeviceId,
        provider_id: i64,
        name: String,
        port: u16,
        tunnel_key: Zeroizing<String>,
        dialer: Arc<dyn TunnelDialer>,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let actual_port = listener.local_addr()?.port();
        let name = Arc::new(RwLock::new(name));
        let key = Arc::new(RwLock::new(tunnel_key));
        let cutoff_cause = Arc::new(Mutex::new(None));
        let refused = Arc::new(AtomicU64::new(0));
        let shared = Arc::new(TunnelShared {
            peer,
            port: actual_port,
            name: Arc::clone(&name),
            key,
            dialer,
            cutoff_cause: Arc::clone(&cutoff_cause),
            refused: Arc::clone(&refused),
            refusal_window: Mutex::new(None),
        });
        let cancel = CancellationToken::new();
        let task = tokio::spawn(accept_loop(listener, shared, cancel.clone()));
        Ok(Self {
            peer,
            provider_id,
            port: actual_port,
            name,
            cutoff_cause,
            #[cfg(test)]
            refused,
            cancel,
            task,
        })
    }

    pub fn set_name(&self, name: String) {
        *self.name.write().unwrap_or_else(|e| e.into_inner()) = name;
    }

    #[cfg(test)]
    pub fn local_addr(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))
    }

    /// Reads and clears the most recent cut-off cause recorded during an open stream to this host.
    pub fn take_cutoff_cause(&self) -> Option<CutOffCause> {
        self.cutoff_cause
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    #[cfg(test)]
    pub fn refused_count(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    pub async fn stop(self) {
        self.cancel.cancel();
        let _ = self.task.await;
    }
}

/// Sends a `LoadRequest { key }` over the paired computer's QUIC link (CN1.13).
pub async fn request_remote_load(
    dialer: &dyn TunnelDialer,
    peer: DeviceId,
    computer_name: &str,
    key: String,
) -> LoadOnResultDto {
    request_remote_load_within(dialer, peer, computer_name, key, REMOTE_LOAD_TIMEOUT).await
}

pub(super) async fn request_remote_load_within(
    dialer: &dyn TunnelDialer,
    peer: DeviceId,
    computer_name: &str,
    key: String,
    timeout: Duration,
) -> LoadOnResultDto {
    let not_loaded = |reason: String| LoadOnResultDto {
        ok: false,
        reason: Some(reason),
    };
    let session = match dialer.dial_or_get(peer).await {
        Ok(s) => s,
        Err(err) => {
            dialer.record_link_error(peer, &err);
            return not_loaded(link_error_code_and_message(&err, computer_name).1);
        }
    };
    // From here on the link was up. If it ended meanwhile, whoever watches the session has
    // recorded how, so nothing is recorded here: the computer may be connected again by now.
    match session.request_load(key, timeout).await {
        Ok((ok, reason)) => LoadOnResultDto { ok, reason },
        // Slow, not lost.
        Err(LinkError::StreamTimeout) if session.is_alive() => {
            not_loaded(words::err_busy(computer_name))
        }
        Err(err) => {
            let err = match session.snapshot().state {
                LinkStateKind::NotSharing => LinkError::NotSharing,
                LinkStateKind::NotAllowed => LinkError::NotAllowed,
                LinkStateKind::Removed => LinkError::Removed,
                _ => err,
            };
            not_loaded(link_error_code_and_message(&err, computer_name).1)
        }
    }
}

async fn accept_loop(listener: TcpListener, shared: Arc<TunnelShared>, cancel: CancellationToken) {
    let slots = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let mut conns = tokio::task::JoinSet::new();
    loop {
        let accepted = tokio::select! {
            () = cancel.cancelled() => break,
            res = listener.accept() => res,
        };
        while conns.try_join_next().is_some() {}
        let Ok((stream, peer_addr)) = accepted else {
            tokio::time::sleep(Duration::from_millis(50)).await;
            continue;
        };
        if !peer_addr.ip().is_loopback() {
            continue;
        }
        let Ok(permit) = Arc::clone(&slots).try_acquire_owned() else {
            continue;
        };
        let shared = Arc::clone(&shared);
        let child = cancel.child_token();
        conns.spawn(async move {
            let _permit = permit;
            let service = hyper::service::service_fn(move |req| {
                let shared = Arc::clone(&shared);
                async move { Ok::<_, Infallible>(handle(req, &shared).await) }
            });
            let mut builder = hyper::server::conn::http1::Builder::new();
            builder
                .timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIMEOUT)
                .max_buf_size(64 * 1024)
                .max_headers(64);
            let conn = builder.serve_connection(TokioIo::new(stream), service);
            tokio::select! {
                _ = conn => {}
                () = child.cancelled() => {}
            }
        });
    }
    drop(listener);
    conns.abort_all();
    while conns.join_next().await.is_some() {}
}

async fn handle(req: Request<Incoming>, shared: &TunnelShared) -> Response<Body> {
    let path = req.uri().path().to_owned();
    let api = Api::from_path(&path);

    // Gate 1: loopback Host, plain path, no Origin.
    if let Err(why) = check_target(req.uri(), req.headers(), shared.port) {
        return shared.refuse(api, why);
    }
    // Gate 2: constant-time tunnel key match.
    if !key_matches(req.headers(), &shared.key()) {
        return shared.refuse(api, Refused::Key);
    }

    // Gate 3: exact proxy routes only.
    match route(req.method(), &path) {
        Route::Models => {
            let snap = shared.dialer.cached_snapshot(shared.peer);
            let body = models_body_from_snapshot(&snap);
            json_response(StatusCode::OK, &body)
        }
        Route::Api(api) => forward_to_peer(req, api, shared).await,
        Route::MethodNotAllowed => {
            let status = StatusCode::METHOD_NOT_ALLOWED;
            json_response(
                status,
                &error_body(api, status, "This method is not allowed here.", None),
            )
        }
        Route::NotFound => {
            let status = StatusCode::NOT_FOUND;
            json_response(
                status,
                &error_body(api, status, "There is nothing at this address.", None),
            )
        }
    }
}

fn models_body_from_snapshot(snap: &LinkSnapshot) -> Value {
    if snap.state == LinkStateKind::Connected && snap.status.model.is_some() {
        models_body()
    } else {
        json!({ "object": "list", "data": [] })
    }
}

/// Maps a `LinkError` to its stable `computer_*` error code and exact plain sentence.
pub fn link_error_code_and_message(err: &LinkError, computer_name: &str) -> (&'static str, String) {
    match err {
        LinkError::NotSharing => (
            "computer_not_sharing",
            words::err_not_sharing(computer_name),
        ),
        LinkError::NotAllowed => (
            "computer_not_allowed",
            words::err_not_allowed(computer_name),
        ),
        LinkError::Removed => ("computer_removed", words::err_removed(computer_name)),
        LinkError::NewerApp => ("computer_newer", words::err_newer(computer_name)),
        LinkError::OlderApp => ("computer_older", words::err_older(computer_name)),
        LinkError::Unreachable
        | LinkError::LocalNetworkDenied
        | LinkError::StreamTimeout
        | LinkError::Closed(_) => (
            "computer_unreachable",
            words::err_unreachable(computer_name),
        ),
    }
}

/// Builds the HTTP 424 `type: "harnessui_computer"` answer in the API's own error shape.
fn computer_424_response(api: Api, err: &LinkError, computer_name: &str) -> Response<Body> {
    let (code, message) = link_error_code_and_message(err, computer_name);
    let body = match api {
        Api::Messages | Api::CountTokens => json!({
            "type": "error",
            "error": {
                "type": "harnessui_computer",
                "code": code,
                "message": message,
            }
        }),
        Api::Responses | Api::ChatCompletions => json!({
            "error": {
                "type": "harnessui_computer",
                "code": code,
                "message": message,
            }
        }),
    };
    json_response(StatusCode::FAILED_DEPENDENCY, &body)
}

/// Notes in `slot` why the host would cut off the request that starts now, until the returned
/// guard is dropped. The guard goes wherever the request goes, so one that is stopped at any
/// point leaves no watcher behind to blame a later reply on.
fn watch_for_cut_off(
    mut link: tokio::sync::watch::Receiver<LinkSnapshot>,
    slot: Arc<Mutex<Option<CutOffCause>>>,
) -> DropGuard {
    let initial_model = link.borrow().status.model.as_ref().map(|m| m.name.clone());
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                () = token.cancelled() => break,
                res = link.changed() => {
                    if res.is_err() {
                        break;
                    }
                    let snap = link.borrow().clone();
                    if snap.host_stopped {
                        *slot.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(CutOffCause::StoppedThere);
                    } else if let Some(ref before) = initial_model {
                        let now_name = snap.status.model.as_ref().map(|m| m.name.as_str());
                        if now_name != Some(before.as_str()) {
                            *slot.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(CutOffCause::ModelChanged);
                        }
                    }
                }
            }
        }
    });
    cancel.drop_guard()
}

async fn forward_to_peer(
    req: Request<Incoming>,
    api: Api,
    shared: &TunnelShared,
) -> Response<Body> {
    let computer_name = shared.computer_name();

    // Enforce 32 MiB cap before opening a stream or touching the link.
    let content_type = req.headers().get(header::CONTENT_TYPE).cloned();
    let accept = req.headers().get(header::ACCEPT).cloned();
    let method = req.method().clone();
    let collected = match tokio::time::timeout(
        proxy::BODY_TIMEOUT,
        Limited::new(req.into_body(), MAX_BODY).collect(),
    )
    .await
    {
        Ok(Ok(c)) => c.to_bytes(),
        Ok(Err(_)) => {
            return json_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                &error_body(
                    Some(api),
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "The request is too large.",
                    None,
                ),
            );
        }
        Err(_) => {
            return json_response(
                StatusCode::REQUEST_TIMEOUT,
                &error_body(
                    Some(api),
                    StatusCode::REQUEST_TIMEOUT,
                    "The request took too long to send.",
                    None,
                ),
            );
        }
    };

    // Obtain or dial the host link (waiting at most 5s for stream open).
    let session = match shared.dialer.dial_or_get(shared.peer).await {
        Ok(s) => s,
        Err(err) => {
            shared.dialer.record_link_error(shared.peer, &err);
            return computer_424_response(api, &err, &computer_name);
        }
    };

    let (send, recv) = match session
        .open_http_stream(Duration::from_secs(TUNNEL_OPEN_STREAM_TIMEOUT_SECS))
        .await
    {
        Ok(pair) => pair,
        // The link is up, with as many requests under way as the other computer takes.
        Err(LinkError::StreamTimeout) if session.is_alive() => {
            return peer_busy_response(api, &words::err_busy(&computer_name));
        }
        Err(err) => {
            shared.dialer.record_link_error(shared.peer, &err);
            return computer_424_response(api, &err, &computer_name);
        }
    };

    // Reset cut-off tracker for this new turn and watch host status while the stream is open.
    *shared
        .cutoff_cause
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    let watcher = watch_for_cut_off(session.subscribe(), Arc::clone(&shared.cutoff_cause));

    // Forward HTTP/1.1 over the dedicated QUIC bi-stream, stripping auth headers and setting
    // Host: harnessui.peer.
    let io = TokioIo::new(tokio::io::join(recv, send));
    let (mut sender, conn) = match hyper::client::conn::http1::handshake(io).await {
        Ok(pair) => pair,
        Err(e) => {
            let err = LinkError::Closed(e.to_string());
            return computer_424_response(api, &err, &computer_name);
        }
    };
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let mut out_headers = HeaderMap::new();
    out_headers.insert(header::HOST, HeaderValue::from_static(PEER_HOST));
    out_headers.insert(header::CONNECTION, HeaderValue::from_static("close"));
    if let Some(ct) = content_type {
        out_headers.insert(header::CONTENT_TYPE, ct);
    } else {
        out_headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
    }
    if let Some(ac) = accept {
        out_headers.insert(header::ACCEPT, ac);
    }

    let mut builder = Request::builder().method(method).uri(api.upstream_path());
    if let Some(h) = builder.headers_mut() {
        *h = out_headers;
    }
    let out_req = match builder.body(Full::new(collected)) {
        Ok(r) => r,
        Err(e) => {
            let err = LinkError::Closed(e.to_string());
            return computer_424_response(api, &err, &computer_name);
        }
    };

    let upstream = match sender.send_request(out_req).await {
        Ok(resp) => resp,
        Err(e) => {
            let err = LinkError::Closed(e.to_string());
            return computer_424_response(api, &err, &computer_name);
        }
    };

    let (parts, body) = upstream.into_parts();
    // Stream frames back via mpsc + StreamBody so the watcher stops on finish or error.
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<hyper::body::Frame<Bytes>, io::Error>>(8);
    tokio::spawn(async move {
        let _watcher = watcher;
        let mut body = body;
        loop {
            let next = tokio::select! {
                biased;
                () = tx.closed() => None,
                frame = body.frame() => frame,
            };
            let Some(frame) = next else {
                break;
            };
            match frame {
                Ok(f) => {
                    if let Ok(data) = f.into_data()
                        && tx.send(Ok(hyper::body::Frame::data(data))).await.is_err()
                    {
                        break;
                    }
                }
                Err(e) => {
                    let _ = tx.send(Err(io::Error::other(e.to_string()))).await;
                    break;
                }
            }
        }
    });
    let rx_body =
        http_body_util::StreamBody::new(futures_util::stream::unfold(rx, |mut rx| async move {
            rx.recv().await.map(|item| (item, rx))
        }));

    let mut resp = Response::new(rx_body.boxed());
    *resp.status_mut() = parts.status;
    for (k, v) in &parts.headers {
        if matches!(
            *k,
            header::CONTENT_TYPE | header::RETRY_AFTER | header::CACHE_CONTROL
        ) {
            resp.headers_mut().append(k.clone(), v.clone());
        }
    }
    resp
}

fn full(bytes: Bytes) -> Body {
    Full::new(bytes).map_err(|never| match never {}).boxed()
}

fn json_response(status: StatusCode, value: &Value) -> Response<Body> {
    let mut resp = Response::new(full(Bytes::from(value.to_string())));
    *resp.status_mut() = status;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::bridge::{HostBridge, HostRuntimeSnapshot};
    use crate::share::proxy::{Counters, Deps, ModelSource, PeerShared, Upstream};
    use crate::state::BusyCounter;
    use connect::ConnectNode;
    use connect::endpoint::BindMode;
    use connect::identity::DeviceKey;
    use connect::limits::{LinkTimes, PairLimits};
    use connect::pairing::FixedDecider;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    #[derive(Debug)]
    struct StaticDialer {
        err: LinkError,
        attempts: Arc<AtomicU64>,
    }

    impl TunnelDialer for StaticDialer {
        fn dial_or_get(
            &self,
            _peer: DeviceId,
        ) -> BoxFuture<'_, Result<Arc<PeerSession>, LinkError>> {
            self.attempts.fetch_add(1, Ordering::SeqCst);
            let err = self.err.clone();
            Box::pin(async move { Err(err) })
        }
        fn cached_snapshot(&self, _peer: DeviceId) -> LinkSnapshot {
            LinkSnapshot {
                state: LinkStateKind::Unreachable,
                ..Default::default()
            }
        }
        fn record_link_error(&self, _peer: DeviceId, _err: &LinkError) {}
    }

    #[tokio::test]
    async fn the_tunnel_refuses_requests_without_its_key_or_with_a_foreign_host() {
        let peer = DeviceKey::generate().device_id();
        let dialer = Arc::new(StaticDialer {
            err: LinkError::Unreachable,
            attempts: Arc::new(AtomicU64::new(0)),
        });
        let tunnel = DeviceTunnel::start(
            peer,
            1,
            "Gaming PC".into(),
            0,
            Zeroizing::new("secret-tunnel-key".into()),
            dialer.clone(),
        )
        .await
        .unwrap();

        // Missing key -> 401
        let mut s = TcpStream::connect(tunnel.local_addr()).await.unwrap();
        s.write_all(
            format!(
                "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n",
                tunnel.port
            )
            .as_bytes(),
        )
        .await
        .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 401"), "{resp}");

        // Wrong key -> 401
        let mut s = TcpStream::connect(tunnel.local_addr()).await.unwrap();
        s.write_all(
            format!(
                "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer wrong\r\nConnection: close\r\n\r\n",
                tunnel.port
            )
            .as_bytes(),
        )
        .await
        .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 401"), "{resp}");

        // Foreign Host (DNS rebinding) even with right key -> 403
        let mut s = TcpStream::connect(tunnel.local_addr()).await.unwrap();
        s.write_all(
            b"GET /v1/models HTTP/1.1\r\nHost: evil.example\r\nAuthorization: Bearer secret-tunnel-key\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");

        // Never touched the dialer on refused requests.
        assert_eq!(dialer.attempts.load(Ordering::SeqCst), 0);
        assert_eq!(tunnel.refused_count(), 3);
        tunnel.stop().await;
    }

    #[tokio::test]
    async fn the_tunnel_refuses_an_origin_header_and_unknown_paths() {
        let peer = DeviceKey::generate().device_id();
        let dialer = Arc::new(StaticDialer {
            err: LinkError::Unreachable,
            attempts: Arc::new(AtomicU64::new(0)),
        });
        let tunnel = DeviceTunnel::start(
            peer,
            1,
            "Gaming PC".into(),
            0,
            Zeroizing::new("secret-tunnel-key".into()),
            dialer.clone(),
        )
        .await
        .unwrap();

        // Origin header -> 403
        let mut s = TcpStream::connect(tunnel.local_addr()).await.unwrap();
        s.write_all(
            format!(
                "GET /v1/models HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://evil.example\r\nAuthorization: Bearer secret-tunnel-key\r\nConnection: close\r\n\r\n",
                tunnel.port
            )
            .as_bytes(),
        )
        .await
        .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 403"), "{resp}");

        // Unknown path -> 404
        let mut s = TcpStream::connect(tunnel.local_addr()).await.unwrap();
        s.write_all(
            format!(
                "POST /v1/admin HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer secret-tunnel-key\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}",
                tunnel.port
            )
            .as_bytes(),
        )
        .await
        .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 404"), "{resp}");

        assert_eq!(dialer.attempts.load(Ordering::SeqCst), 0);
        tunnel.stop().await;
    }

    #[tokio::test]
    async fn the_tunnel_listens_on_loopback_only() {
        let peer = DeviceKey::generate().device_id();
        let dialer = Arc::new(StaticDialer {
            err: LinkError::Unreachable,
            attempts: Arc::new(AtomicU64::new(0)),
        });
        let tunnel = DeviceTunnel::start(
            peer,
            1,
            "Gaming PC".into(),
            0,
            Zeroizing::new("key".into()),
            dialer,
        )
        .await
        .unwrap();
        assert!(tunnel.local_addr().ip().is_loopback());
        assert_eq!(
            tunnel.local_addr().ip(),
            std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        tunnel.stop().await;
    }

    #[tokio::test]
    async fn an_unreachable_computer_is_reported_once_without_retries() {
        let peer = DeviceKey::generate().device_id();
        let attempts = Arc::new(AtomicU64::new(0));
        let dialer = Arc::new(StaticDialer {
            err: LinkError::Unreachable,
            attempts: Arc::clone(&attempts),
        });
        let tunnel = DeviceTunnel::start(
            peer,
            1,
            "Gaming PC".into(),
            0,
            Zeroizing::new("secret-tunnel-key".into()),
            dialer,
        )
        .await
        .unwrap();

        let mut cfg = agent::ClientConfig::new(
            format!("http://127.0.0.1:{}/v1", tunnel.port),
            agent::ProviderKind::Generic,
        );
        cfg.api_key = Some("secret-tunnel-key".into());
        cfg.plain_errors = true;
        let client = agent::OpenAiClient::new(cfg).unwrap();

        let mut req = agent::ChatRequest::new(
            runtime::MODEL_ALIAS,
            vec![agent::ChatMessage::user("hello")],
        );
        req.max_tokens = Some(32);
        let err = client
            .stream_chat(&req, CancellationToken::new())
            .await
            .unwrap_err();

        assert_eq!(
            attempts.load(Ordering::SeqCst),
            1,
            "must not retry computer 424"
        );
        match err {
            agent::ProviderError::PlainHttp {
                status,
                code,
                message,
            } => {
                assert_eq!(status, 424);
                assert_eq!(code.as_deref(), Some("computer_unreachable"));
                assert_eq!(message, words::err_unreachable("Gaming PC"));
            }
            other => panic!("expected PlainHttp 424, got {other:?}"),
        }
        tunnel.stop().await;
    }

    // ---- Full end-to-end loopback pairing -> tunnel -> real agent client -> host proxy -> fake llama ----

    struct FakeLlamaModel(SocketAddr);

    #[async_trait::async_trait]
    impl ModelSource for FakeLlamaModel {
        async fn current(&self) -> Upstream {
            Upstream::Ready {
                base_url: format!("http://{}", self.0),
                key: "private-llama-key".into(),
                model: "/private/Host-Model-Q4.gguf".into(),
                n_ctx: 8192,
            }
        }
    }

    #[derive(Debug)]
    struct NodeDialer {
        node: Arc<ConnectNode>,
        addr: SocketAddr,
        session: tokio::sync::Mutex<Option<Arc<PeerSession>>>,
    }

    impl TunnelDialer for NodeDialer {
        fn dial_or_get(
            &self,
            peer: DeviceId,
        ) -> BoxFuture<'_, Result<Arc<PeerSession>, LinkError>> {
            Box::pin(async move {
                let mut g = self.session.lock().await;
                if let Some(ref s) = *g
                    && s.is_alive()
                {
                    return Ok(Arc::clone(s));
                }
                let s = Arc::new(
                    self.node
                        .connect_peer(peer, &[self.addr], "0.6.0", Duration::from_secs(5))
                        .await?,
                );
                *g = Some(Arc::clone(&s));
                Ok(s)
            })
        }
        fn cached_snapshot(&self, _peer: DeviceId) -> LinkSnapshot {
            LinkSnapshot::default()
        }
        fn record_link_error(&self, _peer: DeviceId, _err: &LinkError) {}
    }

    #[tokio::test]
    async fn pair_then_chat_through_the_tunnel_end_to_end() {
        // 1. Start fake llama-server answering SSE chat completions.
        let llama_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let llama_addr = llama_listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((stream, _)) = llama_listener.accept().await {
                tokio::spawn(async move {
                    let svc = hyper::service::service_fn(|_req| async move {
                        let sse = concat!(
                            "data: {\"id\":\"1\",\"model\":\"/private/Host-Model-Q4.gguf\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hello \"}}]}\n\n",
                            "data: {\"id\":\"1\",\"model\":\"/private/Host-Model-Q4.gguf\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"from GPU!\"}}]}\n\n",
                            "data: {\"id\":\"1\",\"model\":\"/private/Host-Model-Q4.gguf\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":6,\"completion_tokens\":3}}\n\n",
                            "data: [DONE]\n\n"
                        );
                        Ok::<_, Infallible>(
                            Response::builder()
                                .status(200)
                                .header("content-type", "text/event-stream")
                                .body(Full::new(Bytes::from(sse)))
                                .unwrap(),
                        )
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), svc)
                        .await;
                });
            }
        });

        // 2. Start host ConnectNode + HostBridge + PeerShared.
        let host_store = store::Store::open_in_memory().unwrap();
        let host_busy = Arc::new(BusyCounter::default());
        let peer_shared = PeerShared::new(Deps {
            model: Arc::new(FakeLlamaModel(llama_addr)),
            store: host_store.clone(),
            busy: Arc::clone(&host_busy),
            counters: Arc::new(Counters::default()),
            pictures: crate::attachments::tests::test_worker("convert"),
        })
        .unwrap();
        let bridge = Arc::new(HostBridge::new(
            "Gaming PC".into(),
            peer_shared,
            host_store.clone(),
            Arc::clone(&host_busy),
        ));
        bridge.set_sharing(true);
        bridge.refresh_status(&HostRuntimeSnapshot {
            loaded_name: Some("Qwen3 32B".into()),
            loaded_ctx: 8192,
            ..Default::default()
        });

        let host_key = DeviceKey::generate();
        let host_node = Arc::new(
            ConnectNode::start(
                &host_key,
                BindMode::Loopback(0),
                Arc::clone(&bridge) as Arc<dyn connect::link::HostLinkCallbacks>,
                Arc::new(FixedDecider(true)),
                Arc::new(|_| {}),
                None,
                PairLimits::default(),
                LinkTimes::default(),
            )
            .await
            .unwrap(),
        );
        let host_addr = host_node.bound_sockets()[0];

        // 3. Start guest ConnectNode and pair via QR over loopback.
        let guest_key = DeviceKey::generate();
        let guest_store = store::Store::open_in_memory().unwrap();
        let guest_bridge = Arc::new(HostBridge::new(
            "MacBook Air".into(),
            PeerShared::new(Deps {
                model: Arc::new(FakeLlamaModel(llama_addr)),
                store: guest_store,
                busy: Arc::new(BusyCounter::default()),
                counters: Arc::new(Counters::default()),
                pictures: crate::attachments::tests::test_worker("convert"),
            })
            .unwrap(),
            host_store.clone(),
            Arc::new(BusyCounter::default()),
        ));
        let guest_node = Arc::new(
            ConnectNode::start(
                &guest_key,
                BindMode::Loopback(0),
                guest_bridge,
                Arc::new(FixedDecider(true)),
                Arc::new(|_| {}),
                None,
                PairLimits::default(),
                LinkTimes::default(),
            )
            .await
            .unwrap(),
        );

        let opened = host_node
            .open_pair_window("Gaming PC", vec![host_addr])
            .unwrap();
        let outcome = guest_node
            .pair_with_qr("MacBook Air", "0.6.0", &opened.qr_text, |_| {})
            .await
            .unwrap();
        assert_eq!(outcome.peer, host_key.device_id());

        // Host admits guest after pairing completes.
        host_node.gatekeeper().allow_peer(guest_key.device_id());
        bridge.sync_devices(&[connect::identity::StoredDevice {
            id: guest_key.device_id().to_hex(),
            name: "MacBook Air".into(),
            paired_at: "2026-12-15T00:00:00Z".into(),
            can_use_mine: true,
            i_use_theirs: false,
            lend_memory: false,
            borrow_memory: false,
            last_addrs: vec![],
            relay: None,
            tunnel_port: None,
            provider_id: None,
        }]);

        // 4. Start guest DeviceTunnel and stream a real crates/agent chat turn through it.
        let dialer = Arc::new(NodeDialer {
            node: Arc::clone(&guest_node),
            addr: host_addr,
            session: tokio::sync::Mutex::new(None),
        });
        let tunnel = DeviceTunnel::start(
            host_key.device_id(),
            42,
            "Gaming PC".into(),
            0,
            Zeroizing::new("e2e-tunnel-key".into()),
            dialer,
        )
        .await
        .unwrap();

        let mut cfg = agent::ClientConfig::new(
            format!("http://127.0.0.1:{}/v1", tunnel.port),
            agent::ProviderKind::Generic,
        );
        cfg.api_key = Some("e2e-tunnel-key".into());
        cfg.plain_errors = true;
        let client = agent::OpenAiClient::new(cfg).unwrap();

        let mut req = agent::ChatRequest::new(
            runtime::MODEL_ALIAS,
            vec![agent::ChatMessage::user("say hi")],
        );
        req.max_tokens = Some(64);
        use futures_util::StreamExt as _;
        let mut stream = client
            .stream_chat(&req, CancellationToken::new())
            .await
            .unwrap();
        let mut streamed = String::new();
        while let Some(ev) = stream.next().await {
            if let agent::StreamEvent::Content(t) = ev.unwrap() {
                streamed.push_str(&t);
            }
        }

        assert_eq!(streamed, "Hello from GPU!");

        // Verify host audited the peer request under my-computers without leaking prompt text.
        let mut rows = Vec::new();
        for _ in 0..40 {
            rows = host_store
                .list_audit(store::AuditQuery {
                    server: Some(crate::share::proxy::AUDIT_SERVER_PEERS.into()),
                    ..Default::default()
                })
                .await
                .unwrap();
            if rows.iter().any(|r| {
                r.tool == "/v1/chat/completions" && r.result_status.as_deref() == Some("ok")
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(
            rows.iter()
                .any(|r| r.tool == "/v1/chat/completions"
                    && r.result_status.as_deref() == Some("ok")),
            "expected peer chat audit row, got {rows:?}"
        );
        for row in &rows {
            assert!(!row.arguments.to_string().contains("say hi"));
            assert!(!row.preview.contains("say hi"));
        }

        tunnel.stop().await;
        if let Ok(n) = Arc::try_unwrap(guest_node) {
            n.shutdown().await;
        }
        if let Ok(n) = Arc::try_unwrap(host_node) {
            n.shutdown().await;
        }
    }
}
