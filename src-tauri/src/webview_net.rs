//! [0.6.5 E5] Refusing loopback proxy for webview network sealing.
//!
//! Every webview window is routed to a local HTTP proxy bound to `127.0.0.1:0` that
//! answers every request (`CONNECT`, `GET`, etc.) with `403 Forbidden` and never opens
//! an outbound socket. Owning the port for the app's life guarantees no other local
//! program can claim it and receive preview traffic.
//!
//! - Windows (E5.2): every window gets `--proxy-server=http://127.0.0.1:<port>` and
//!   `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` via WebView2 arguments.
//! - Linux (E5.3): every window sets `WebviewWindowBuilder::proxy_url`.
//! - macOS 14+ (E5.4): [`macos`] looks up `nw_proxy_config_create_http_connect` and
//!   `nw_endpoint_create_host` with `dlsym(RTLD_DEFAULT, ...)` (no macOS 14 link-time
//!   dependency, so macOS 13.3 still launches) and sets the proxy on the default
//!   `WKWebsiteDataStore`, plus disables WebRTC on `WKPreferences`.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;

use crate::error::AppResult;

#[cfg(target_os = "macos")]
pub mod macos;

/// Maximum bytes read from one proxy request before refusing and closing.
const MAX_REQUEST_BYTES: usize = 8 * 1024;
/// Maximum time allowed to read the first line of a proxy request.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum concurrent proxy connections accepted at once; extras are closed immediately.
const MAX_CONCURRENT: usize = 64;
/// Maximum host length written to the local log (RFC 1035 max hostname length).
const MAX_HOST_LEN: usize = 253;
/// Maximum refused-attempt log lines written per minute.
const LOG_PER_MINUTE: usize = 20;
const LOG_WINDOW: Duration = Duration::from_secs(60);

const RESPONSE_403: &[u8] =
    b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";

/// [0.6.5 E5.5] Whether preview scripts are sealed off from the network on this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewNetworkStatus {
    /// `true` only when the refusing proxy is listening AND this OS routed webviews to it.
    pub sealed: bool,
}

/// Refusing loopback proxy state managed by Tauri for the app's life.
pub struct WebviewNet {
    addr: Option<SocketAddr>,
    route_set: AtomicBool,
    refused: Arc<AtomicU64>,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl Drop for WebviewNet {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.task.lock()
            && let Some(handle) = guard.take()
        {
            handle.abort();
        }
    }
}

impl WebviewNet {
    /// Start the refusing proxy on `127.0.0.1:0`. If binding fails, log it and return an
    /// open [`WebviewNet`] so the app still starts normally with `sealed: false`.
    pub fn start() -> Arc<Self> {
        Self::start_on("127.0.0.1:0")
    }

    fn start_on(bind_addr: &str) -> Arc<Self> {
        let std_listener = match std::net::TcpListener::bind(bind_addr) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(
                    addr = bind_addr,
                    "webview refusing proxy could not bind (previews stay open): {e}"
                );
                return Self::unbound();
            }
        };
        if let Err(e) = std_listener.set_nonblocking(true) {
            tracing::warn!("webview refusing proxy could not set nonblocking: {e}");
            return Self::unbound();
        }
        let Ok(addr) = std_listener.local_addr() else {
            return Self::unbound();
        };
        Self::from_std_listener(std_listener, addr)
    }

    fn from_std_listener(std_listener: std::net::TcpListener, addr: SocketAddr) -> Arc<Self> {
        let refused = Arc::new(AtomicU64::new(0));
        let refused_bg = refused.clone();
        let handle = tauri::async_runtime::spawn(async move {
            let listener = match TcpListener::from_std(std_listener) {
                Ok(l) => l,
                Err(e) => {
                    tracing::warn!("webview refusing proxy could not attach to tokio: {e}");
                    return;
                }
            };
            serve(listener, refused_bg, READ_TIMEOUT, MAX_CONCURRENT).await;
        });
        Arc::new(Self {
            addr: Some(addr),
            route_set: AtomicBool::new(false),
            refused,
            task: Mutex::new(Some(handle)),
        })
    }

    /// An inactive handle used when binding failed.
    pub fn unbound() -> Arc<Self> {
        Arc::new(Self {
            addr: None,
            route_set: AtomicBool::new(false),
            refused: Arc::new(AtomicU64::new(0)),
            task: Mutex::new(None),
        })
    }

    /// Loopback port the refusing proxy listens on, if running.
    pub fn port(&self) -> Option<u16> {
        self.addr.map(|a| a.port())
    }

    /// Socket address the refusing proxy bound to, if running.
    #[cfg(test)]
    pub fn local_addr(&self) -> Option<SocketAddr> {
        self.addr
    }

    /// Record that the current platform wired every webview through this proxy.
    pub fn mark_route_set(&self) {
        self.route_set.store(true, Ordering::SeqCst);
    }

    /// Whether the platform wired webviews through this proxy.
    pub fn route_set(&self) -> bool {
        self.route_set.load(Ordering::SeqCst)
    }

    /// Number of webview network attempts refused so far.
    #[allow(dead_code)]
    pub fn refused_count(&self) -> u64 {
        self.refused.load(Ordering::SeqCst)
    }

    /// Status reported to the frontend for the Run scripts notice.
    pub fn status(&self) -> PreviewNetworkStatus {
        PreviewNetworkStatus {
            sealed: self.addr.is_some() && self.route_set(),
        }
    }
}

/// [0.6.5 E5.3] Loopback proxy URL passed to `WebviewWindowBuilder::proxy_url` on Linux.
/// Built only there and in tests: Windows takes the proxy as a WebView2 argument and macOS
/// through [`macos::configure_default_data_store_proxy`].
#[cfg(any(target_os = "linux", test))]
pub fn proxy_url_for(port: u16) -> url::Url {
    url::Url::parse(&format!("http://127.0.0.1:{port}")).expect("loopback proxy url is valid")
}

/// [0.6.5 E5.3] Debug-only Linux fix: `wry` sets `WebKitNetworkProxySettings` with an empty
/// `ignore_hosts` list, which causes WebKitGTK to route `devUrl` (`http://localhost:1420`)
/// through our refusing proxy. In debug builds only, keep the custom refusing proxy for every
/// external host while letting `localhost` and `127.0.0.1` reach the local Vite dev server.
/// Release builds load from the in-process `tauri://` protocol and never call this.
#[cfg(all(target_os = "linux", debug_assertions))]
pub fn allow_linux_dev_loopback(window: &tauri::WebviewWindow, port: u16) {
    use webkit2gtk::{NetworkProxyMode, NetworkProxySettings, WebViewExt, WebsiteDataManagerExt};
    let proxy_uri = format!("http://127.0.0.1:{port}");
    let _ = window.with_webview(move |wv| {
        let view = wv.inner();
        if let Some(mgr) = view.website_data_manager() {
            let mut settings =
                NetworkProxySettings::new(Some(proxy_uri.as_str()), &["localhost", "127.0.0.1"]);
            mgr.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut settings));
            view.reload_bypass_cache();
        }
    });
}

/// [0.6.5 E5.5] Returns whether artifact preview scripts are sealed from the network.
#[tauri::command]
pub fn preview_network_status(
    window: tauri::WebviewWindow,
    net: tauri::State<'_, Arc<WebviewNet>>,
) -> AppResult<PreviewNetworkStatus> {
    crate::commands::only_main_window(window.label())?;
    Ok(net.status())
}

async fn serve(
    listener: TcpListener,
    refused: Arc<AtomicU64>,
    read_timeout: Duration,
    max_concurrent: usize,
) {
    let slots = Arc::new(Semaphore::new(max_concurrent));
    let limiter = Arc::new(Mutex::new(LogLimiter::new(LOG_PER_MINUTE, LOG_WINDOW)));
    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(25)).await;
            continue;
        };
        let Ok(permit) = slots.clone().try_acquire_owned() else {
            // Over connection cap: drop immediately without reading or spawning.
            drop(stream);
            continue;
        };
        let refused = refused.clone();
        let limiter = limiter.clone();
        tokio::spawn(async move {
            let _permit = permit;
            handle_connection(stream, refused, limiter, read_timeout).await;
        });
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    refused: Arc<AtomicU64>,
    limiter: Arc<Mutex<LogLimiter>>,
    read_timeout: Duration,
) {
    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0u8; 1024];
    let deadline = tokio::time::Instant::now() + read_timeout;
    let mut saw_newline = false;
    while buf.len() < MAX_REQUEST_BYTES {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let room = (MAX_REQUEST_BYTES - buf.len()).min(chunk.len());
        match tokio::time::timeout(remaining, stream.read(&mut chunk[..room])).await {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(n)) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.contains(&b'\n') {
                    saw_newline = true;
                    break;
                }
            }
            Ok(Err(_)) => break,
        }
    }
    let host = if buf.is_empty() {
        "<empty>".to_string()
    } else {
        extract_host(&buf)
    };
    refused.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut lim) = limiter.lock()
        && let Some((suppressed_prev, log_host)) = lim.record(Instant::now(), &host)
    {
        if suppressed_prev > 0 {
            tracing::info!(
                suppressed = suppressed_prev,
                "webview network attempts refused (suppressed in previous window)"
            );
        }
        tracing::info!("webview network attempt refused: {log_host}");
    }
    // Only write a 403 if we did not hit a raw read error; ignore write errors on dead sockets.
    let _ = saw_newline;
    let _ = tokio::time::timeout(Duration::from_secs(2), stream.write_all(RESPONSE_403)).await;
    let _ = stream.shutdown().await;
}

/// Extract ONLY the host name (no path, no query, no credentials, sanitized and capped at
/// 253 characters) from the start of an HTTP proxy request.
pub(crate) fn extract_host(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let first_line = text.lines().next().unwrap_or("").trim();
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    let host_candidate: Option<String> = if method.eq_ignore_ascii_case("CONNECT") {
        // CONNECT host:port HTTP/1.1 (or [::1]:443)
        Some(strip_host_port(target).to_string())
    } else if target.contains("://") {
        // GET http://host:port/path?secret=1 HTTP/1.1
        url::Url::parse(target)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
    } else {
        // Relative URI: fall back to Host header if present in the buffered prefix.
        text.lines().skip(1).find_map(|line| {
            let (name, val) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("host")
                .then(|| strip_host_port(val.trim()).to_string())
        })
    };

    let raw_host = host_candidate.unwrap_or_default();
    sanitize_host(&raw_host)
}

fn strip_host_port(authority: &str) -> &str {
    // Drop any userinfo if someone crafted `user:pass@host:port`.
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    // Drop any accidental path/query/fragment if malformed.
    let authority = authority.split(['/', '?', '#']).next().unwrap_or(authority);
    if let Some(rest) = authority.strip_prefix('[') {
        rest.split(']').next().unwrap_or(authority)
    } else {
        authority.split(':').next().unwrap_or(authority)
    }
}

fn sanitize_host(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .take(MAX_HOST_LEN)
        .collect();
    if clean.is_empty() {
        "<unknown>".to_string()
    } else {
        clean
    }
}

/// Rate limiter for refused-attempt log lines: emits at most `max_per_window` lines per
/// `window`, then counts suppressed events until the next window begins.
pub(crate) struct LogLimiter {
    max_per_window: usize,
    window: Duration,
    window_start: Option<Instant>,
    emitted_in_window: usize,
    suppressed: usize,
}

impl LogLimiter {
    pub(crate) fn new(max_per_window: usize, window: Duration) -> Self {
        Self {
            max_per_window,
            window,
            window_start: None,
            emitted_in_window: 0,
            suppressed: 0,
        }
    }

    /// Returns `Some((suppressed_from_prior_window, formatted_host))` if this event should
    /// be logged now, or `None` if rate-limited.
    pub(crate) fn record(&mut self, now: Instant, host: &str) -> Option<(usize, String)> {
        let mut prior_suppressed = 0;
        match self.window_start {
            None => {
                self.window_start = Some(now);
            }
            Some(start) if now.duration_since(start) >= self.window => {
                prior_suppressed = self.suppressed;
                self.window_start = Some(now);
                self.emitted_in_window = 0;
                self.suppressed = 0;
            }
            Some(_) => {}
        }
        if self.emitted_in_window < self.max_per_window {
            self.emitted_in_window += 1;
            Some((prior_suppressed, sanitize_host(host)))
        } else {
            self.suppressed += 1;
            None
        }
    }

    #[cfg(test)]
    pub(crate) fn suppressed(&self) -> usize {
        self.suppressed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn start_test_proxy(
        read_timeout: Duration,
        max_concurrent: usize,
    ) -> (SocketAddr, Arc<AtomicU64>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let refused = Arc::new(AtomicU64::new(0));
        let r = refused.clone();
        let handle = tokio::spawn(async move {
            serve(listener, r, read_timeout, max_concurrent).await;
        });
        (addr, refused, handle)
    }

    async fn send_raw(addr: SocketAddr, req: &[u8]) -> String {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(req).await.unwrap();
        let mut resp = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), stream.read_to_end(&mut resp)).await;
        String::from_utf8_lossy(&resp).into_owned()
    }

    #[tokio::test]
    async fn the_proxy_refuses_and_counts_a_connect() {
        let (addr, refused, handle) = start_test_proxy(READ_TIMEOUT, MAX_CONCURRENT).await;
        let resp = send_raw(
            addr,
            b"CONNECT example.invalid:443 HTTP/1.1\r\nHost: example.invalid:443\r\n\r\n",
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden"), "{resp:?}");
        assert_eq!(refused.load(Ordering::SeqCst), 1);
        handle.abort();
    }

    #[tokio::test]
    async fn the_proxy_refuses_a_plain_get() {
        let (addr, refused, handle) = start_test_proxy(READ_TIMEOUT, MAX_CONCURRENT).await;
        let resp = send_raw(
            addr,
            b"GET http://example.invalid/secret?token=abc HTTP/1.1\r\nHost: example.invalid\r\n\r\n",
        )
        .await;
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden"), "{resp:?}");
        assert_eq!(refused.load(Ordering::SeqCst), 1);
        handle.abort();
    }

    #[tokio::test]
    async fn the_proxy_never_opens_an_outbound_connection() {
        let target = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_port = target.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicBool::new(false));
        let accepted_bg = accepted.clone();
        let target_task = tokio::spawn(async move {
            if target.accept().await.is_ok() {
                accepted_bg.store(true, Ordering::SeqCst);
            }
        });

        let (addr, refused, handle) = start_test_proxy(READ_TIMEOUT, MAX_CONCURRENT).await;
        let req = format!(
            "CONNECT 127.0.0.1:{target_port} HTTP/1.1\r\nHost: 127.0.0.1:{target_port}\r\n\r\n"
        );
        let resp = send_raw(addr, req.as_bytes()).await;
        assert!(resp.starts_with("HTTP/1.1 403 Forbidden"), "{resp:?}");
        let get = format!(
            "GET http://127.0.0.1:{target_port}/ping HTTP/1.1\r\nHost: 127.0.0.1:{target_port}\r\n\r\n"
        );
        let resp2 = send_raw(addr, get.as_bytes()).await;
        assert!(resp2.starts_with("HTTP/1.1 403 Forbidden"), "{resp2:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            !accepted.load(Ordering::SeqCst),
            "proxy connected outbound!"
        );
        assert_eq!(refused.load(Ordering::SeqCst), 2);
        handle.abort();
        target_task.abort();
    }

    #[test]
    fn a_proxy_that_cannot_bind_does_not_stop_the_app() {
        // Port already occupied on 127.0.0.1 -> bind fails cleanly and reports open.
        let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = occupied.local_addr().unwrap();
        let net = WebviewNet::start_on(&addr.to_string());
        assert_eq!(net.port(), None);
        assert!(!net.status().sealed);
        drop(occupied);
    }

    #[tokio::test]
    async fn the_proxy_listens_on_loopback_only() {
        let net = WebviewNet::start();
        let addr = net.local_addr().expect("bound");
        assert!(addr.ip().is_loopback(), "must listen on loopback: {addr}");
        assert_eq!(addr.ip().to_string(), "127.0.0.1");
        assert!(net.port().unwrap() > 0);
        assert_eq!(net.refused_count(), 0);
        let url = proxy_url_for(net.port().unwrap());
        assert_eq!(url.scheme(), "http");
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert_eq!(url.port(), net.port());
    }

    #[tokio::test]
    async fn a_slow_or_huge_request_is_cut_off() {
        // 1. Slow client: never sends a newline -> cut off at read_timeout.
        let (addr, _, handle) = start_test_proxy(Duration::from_millis(200), MAX_CONCURRENT).await;
        let t0 = Instant::now();
        let mut slow = TcpStream::connect(addr).await.unwrap();
        slow.write_all(b"GET http://slow.invalid").await.unwrap();
        let mut resp = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), slow.read_to_end(&mut resp)).await;
        assert!(
            t0.elapsed() < Duration::from_secs(1),
            "slow request was not cut off quickly: {:?}",
            t0.elapsed()
        );
        assert!(
            String::from_utf8_lossy(&resp).starts_with("HTTP/1.1 403 Forbidden"),
            "{:?}",
            String::from_utf8_lossy(&resp)
        );

        // 2. Huge request without newline (> 8 KiB) -> cut off immediately without waiting for timeout.
        let (addr2, _, handle2) = start_test_proxy(Duration::from_secs(10), MAX_CONCURRENT).await;
        let t1 = Instant::now();
        let mut huge = TcpStream::connect(addr2).await.unwrap();
        let payload = vec![b'A'; MAX_REQUEST_BYTES + 4096];
        let _ = huge.write_all(&payload).await;
        let mut resp2 = Vec::new();
        let _ = tokio::time::timeout(Duration::from_secs(2), huge.read_to_end(&mut resp2)).await;
        assert!(
            t1.elapsed() < Duration::from_secs(2),
            "huge request was not cut off at 8 KiB: {:?}",
            t1.elapsed()
        );
        assert!(
            String::from_utf8_lossy(&resp2).starts_with("HTTP/1.1 403 Forbidden"),
            "{:?}",
            String::from_utf8_lossy(&resp2)
        );
        handle.abort();
        handle2.abort();
    }

    #[tokio::test]
    async fn many_connections_at_once_are_capped() {
        // Cap of 2: hold 2 silent connections open, verify the 3rd is dropped immediately
        // without receiving a 403 or incrementing refused.
        let (addr, refused, handle) = start_test_proxy(Duration::from_secs(5), 2).await;
        let mut held = Vec::new();
        for _ in 0..2 {
            let s = TcpStream::connect(addr).await.unwrap();
            held.push(s);
        }
        // Let the accept loop acquire both permits.
        tokio::time::sleep(Duration::from_millis(80)).await;

        let mut extra = TcpStream::connect(addr).await.unwrap();
        let _ = extra
            .write_all(b"CONNECT capped.invalid:443 HTTP/1.1\r\n\r\n")
            .await;
        let mut buf = Vec::new();
        let read_res =
            tokio::time::timeout(Duration::from_millis(500), extra.read_to_end(&mut buf)).await;
        assert!(
            read_res.is_ok() && buf.is_empty(),
            "connection past cap should be closed immediately: res={read_res:?}, buf={buf:?}"
        );
        assert_eq!(refused.load(Ordering::SeqCst), 0);
        drop(held);
        handle.abort();
    }

    #[test]
    fn the_log_line_names_the_host_only_and_is_rate_limited() {
        // Host extraction strips path, query, credentials, and caps at 253 chars.
        let get_req =
            b"GET https://user:pw@secret.example.invalid:8443/private/path?token=xyz HTTP/1.1\r\n\r\n";
        assert_eq!(extract_host(get_req), "secret.example.invalid");

        let connect_req = b"CONNECT leak.example.invalid:443 HTTP/1.1\r\n\r\n";
        assert_eq!(extract_host(connect_req), "leak.example.invalid");

        let long_host = format!("CONNECT {}.invalid:443 HTTP/1.1\r\n\r\n", "a".repeat(400));
        let extracted = extract_host(long_host.as_bytes());
        assert_eq!(extracted.len(), MAX_HOST_LEN);
        assert!(!extracted.contains('/'));
        assert!(!extracted.contains('?'));

        // Rate limit: 20 lines per minute, then suppressed until the next minute window.
        let mut lim = LogLimiter::new(LOG_PER_MINUTE, LOG_WINDOW);
        let t0 = Instant::now();
        for i in 0..LOG_PER_MINUTE {
            let got = lim.record(t0, &format!("h{i}.invalid"));
            assert!(got.is_some(), "event {i} should log");
        }
        for i in 0..5 {
            assert!(
                lim.record(t0 + Duration::from_secs(10), &format!("over{i}.invalid"))
                    .is_none()
            );
        }
        assert_eq!(lim.suppressed(), 5);
        // After a minute, logging resumes and reports the 5 suppressed attempts.
        let after = lim
            .record(t0 + LOG_WINDOW + Duration::from_secs(1), "next.invalid")
            .expect("should log after window");
        assert_eq!(after.0, 5);
        assert_eq!(after.1, "next.invalid");
    }

    #[tokio::test]
    async fn the_status_is_open_until_a_route_is_set() {
        let net = WebviewNet::start();
        assert!(net.port().is_some());
        assert!(!net.route_set());
        assert!(!net.status().sealed);

        net.mark_route_set();
        assert!(net.route_set());
        assert!(net.status().sealed);

        // Even if mark_route_set were called on an unbound proxy, status stays open.
        let unbound = WebviewNet::unbound();
        unbound.mark_route_set();
        assert!(!unbound.status().sealed);
    }
}
