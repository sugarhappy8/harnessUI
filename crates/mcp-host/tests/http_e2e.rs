//! Remote (Streamable HTTP) servers through the host, against a small hand-written MCP
//! server on a loopback port: the legacy handshake, listing and calling tools, secret
//! placeholders in the URL and headers, redaction in the server log, a refused
//! cross-origin redirect, the sign-in (OAuth) message and the legacy-SSE message.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mcp_host::{
    CallContext, ChatContext, Described, Host, HostError, HostOptions, Lifecycle, ServerConfig,
    ServerKind, ServerState, ToolPrefs,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

/// One request the fake server received.
#[derive(Debug, Clone)]
struct Seen {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    rpc_method: Option<String>,
}

#[derive(Clone, Copy)]
enum Mode {
    /// A working MCP server (stateless, JSON responses).
    Mcp,
    /// Every request: 401 with a `WWW-Authenticate` challenge.
    SignIn,
    /// Every request: 404.
    NotFound,
    /// Every request: 307 to the given base URL.
    Redirect,
    /// Reads the request and never answers.
    Silent,
}

/// What a test changes about a [`Mode::Mcp`] server while it runs.
#[derive(Default)]
struct Script {
    /// The only bearer token accepted; anything else gets a 401 with a challenge.
    token: Option<&'static str>,
    /// The 401 comes without a challenge.
    bare: bool,
    /// `token` is asked for on `tools/call` only.
    calls_only: bool,
    /// The status (and an HTML page) for each `tools/call`, one per call.
    call_failures: Vec<u16>,
}

struct FakeServer {
    base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    script: Arc<Mutex<Script>>,
}

impl FakeServer {
    fn count(&self, rpc_method: &str) -> usize {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.rpc_method.as_deref() == Some(rpc_method))
            .count()
    }
}

async fn start(mode: Mode, redirect_to: Option<String>) -> FakeServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let base = format!("http://{}", listener.local_addr().expect("addr"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let script = Arc::new(Mutex::new(Script::default()));
    let shared = script.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let log = log.clone();
            let redirect_to = redirect_to.clone();
            let script = shared.clone();
            tokio::spawn(async move { handle(socket, mode, redirect_to, log, script).await });
        }
    });
    FakeServer { base, seen, script }
}

async fn handle(
    mut socket: TcpStream,
    mode: Mode,
    redirect_to: Option<String>,
    log: Arc<Mutex<Vec<Seen>>>,
    script: Arc<Mutex<Script>>,
) {
    let Some((method, path, headers, body)) = read_request(&mut socket).await else {
        return;
    };
    let rpc: Option<Value> = serde_json::from_slice(&body).ok();
    let rpc_method = rpc
        .as_ref()
        .and_then(|v| v.get("method"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    log.lock().unwrap().push(Seen {
        method: method.clone(),
        path: path.clone(),
        headers: headers.clone(),
        rpc_method: rpc_method.clone(),
    });
    if rpc_method.as_deref() == Some("prompts/get") {
        // Hangs up without an answer.
        return;
    }
    let response = match mode {
        Mode::Silent => {
            tokio::time::sleep(Duration::from_secs(60)).await;
            return;
        }
        Mode::SignIn => reply(
            401,
            "Unauthorized",
            &[("www-authenticate", "Bearer realm=\"mcp\"")],
            "",
        ),
        Mode::NotFound => reply(404, "Not Found", &[], ""),
        Mode::Redirect => {
            let location = format!("{}/mcp", redirect_to.unwrap_or_default());
            reply(307, "Temporary Redirect", &[("location", &location)], "")
        }
        Mode::Mcp => match (method.as_str(), rpc) {
            ("POST", Some(rpc)) => scripted_reply(&script, &headers, rpc_method.as_deref())
                .unwrap_or_else(|| mcp_reply(&rpc)),
            ("POST", None) => reply(400, "Bad Request", &[], ""),
            ("DELETE", _) => reply(200, "OK", &[], ""),
            _ => reply(405, "Method Not Allowed", &[], ""),
        },
    };
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.shutdown().await;
}

/// The reply the script asks for, or `None` for the ordinary one.
fn scripted_reply(
    script: &Mutex<Script>,
    headers: &HashMap<String, String>,
    rpc_method: Option<&str>,
) -> Option<String> {
    let mut script = script.lock().unwrap();
    let is_call = rpc_method == Some("tools/call");
    if let Some(token) = script.token
        && (is_call || !script.calls_only)
        && headers.get("authorization") != Some(&format!("Bearer {token}"))
    {
        let challenge = [("www-authenticate", "Bearer error=\"invalid_token\"")];
        let headers = if script.bare { &[] } else { &challenge[..] };
        return Some(reply(401, "Unauthorized", headers, ""));
    }
    if is_call && !script.call_failures.is_empty() {
        let status = script.call_failures.remove(0);
        return Some(reply(
            status,
            "Failed",
            &[("content-type", "text/html")],
            "<h1>busy</h1>",
        ));
    }
    None
}

fn mcp_reply(rpc: &Value) -> String {
    let Some(id) = rpc.get("id").cloned() else {
        // A notification.
        return reply(202, "Accepted", &[], "");
    };
    let method = rpc
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let body = match method {
        "initialize" => json!({"jsonrpc": "2.0", "id": id, "result": {
            "protocolVersion": "2025-11-25",
            "capabilities": {"tools": {}, "prompts": {}},
            "serverInfo": {"name": "http-fake", "version": "1.0"}
        }}),
        "tools/list" => json!({"jsonrpc": "2.0", "id": id, "result": {"tools": [{
            "name": "greet",
            "description": "Say hello",
            "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}
        }]}}),
        "tools/call" => {
            let name = rpc
                .pointer("/params/arguments/name")
                .and_then(Value::as_str)
                .unwrap_or("?");
            json!({"jsonrpc": "2.0", "id": id, "result": {
                "content": [{"type": "text", "text": format!("hello {name}")}]
            }})
        }
        _ => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}})
        }
    };
    reply(
        200,
        "OK",
        &[("content-type", "application/json")],
        &body.to_string(),
    )
}

fn reply(status: u16, reason: &str, headers: &[(&str, &str)], body: &str) -> String {
    let mut out = format!("HTTP/1.1 {status} {reason}\r\n");
    for (name, value) in headers {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str(&format!(
        "content-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    ));
    out
}

type Request = (String, String, HashMap<String, String>, Vec<u8>);

async fn read_request(socket: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_owned();
    let path = first.next()?.to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < length {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some((method, path, headers, body))
}

fn options() -> HostOptions {
    HostOptions {
        start_timeout: Duration::from_secs(10),
        call_timeout: Duration::from_secs(10),
        secret_resolver: Arc::new(|name: &str| match name {
            "tok" => Some("tok-123".to_owned()),
            "key" => Some("key-456".to_owned()),
            _ => None,
        }),
        ..HostOptions::default()
    }
}

#[tokio::test]
async fn connects_lists_and_calls_over_http() {
    let server = start(Mode::Mcp, None).await;
    let host = Host::new(options());
    let cfg = ServerConfig::Http {
        url: format!("{}/mcp?key=${{secret:key}}", server.base),
        headers: BTreeMap::from([(
            "Authorization".to_owned(),
            "Bearer ${secret:tok}".to_owned(),
        )]),
    };
    host.add_external("web", cfg).await.expect("connects");
    let status = host
        .servers()
        .into_iter()
        .find(|s| s.name == "web")
        .expect("status");
    assert_eq!(status.state, ServerState::Ready);
    assert_eq!(status.kind, ServerKind::Http);
    assert_eq!(status.lifecycle, Some(Lifecycle::Legacy));
    assert_eq!(status.protocol_version.as_deref(), Some("2025-11-25"));
    assert_eq!(status.pid, None);
    // The log names the server without its query string or secrets.
    let log = status.stderr_tail.join("\n");
    assert!(
        log.contains(&format!("connecting to {}/mcp", server.base)),
        "{log}"
    );
    assert!(
        !log.contains("key-456") && !log.contains("tok-123"),
        "{log}"
    );

    let tool = host
        .tools()
        .into_iter()
        .find(|t| t.exposed == "web__greet")
        .expect("tool");
    assert_eq!(tool.def.description, "Say hello");
    let args = json!({"name": "Ada"}).as_object().cloned().expect("object");
    let Described::Action(action) = host
        .describe(
            "web__greet",
            &args,
            &ChatContext::default(),
            ToolPrefs::default(),
        )
        .await
    else {
        panic!("no action")
    };
    let ctx = CallContext {
        chat: ChatContext::default(),
        cancel: CancellationToken::new(),
        progress: None,
    };
    let out = host.call("web__greet", &args, &action, ctx).await;
    assert!(!out.is_error, "{out:?}");
    assert_eq!(out.joined_text(), "hello Ada");

    let seen = server.seen.lock().unwrap().clone();
    let methods: Vec<&str> = seen
        .iter()
        .filter_map(|s| s.rpc_method.as_deref())
        .collect();
    assert_eq!(
        methods,
        vec![
            "initialize",
            "notifications/initialized",
            "tools/list",
            "tools/call"
        ]
    );
    for request in &seen {
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/mcp?key=key-456");
        assert_eq!(
            request.headers.get("authorization").map(String::as_str),
            Some("Bearer tok-123")
        );
    }
    host.shutdown().await;
}

#[tokio::test]
async fn cross_origin_redirects_are_not_followed() {
    let elsewhere = start(Mode::Mcp, None).await;
    let redirector = start(Mode::Redirect, Some(elsewhere.base.clone())).await;
    let host = Host::new(options());
    let cfg = ServerConfig::Http {
        url: format!("{}/mcp", redirector.base),
        headers: BTreeMap::from([("X-Api-Key".to_owned(), "${secret:tok}".to_owned())]),
    };
    let error = host.add_external("hop", cfg).await.unwrap_err();
    assert!(matches!(error, HostError::Connect(_)), "{error:?}");
    assert_eq!(redirector.seen.lock().unwrap().len(), 1);
    assert!(
        elsewhere.seen.lock().unwrap().is_empty(),
        "the headers were replayed to another origin"
    );
}

#[tokio::test]
async fn sign_in_required_is_explained() {
    let server = start(Mode::SignIn, None).await;
    let host = Host::new(options());
    let cfg = ServerConfig::Http {
        url: format!("{}/mcp", server.base),
        headers: BTreeMap::new(),
    };
    assert_eq!(
        host.add_external("oauth", cfg).await,
        Err(HostError::AuthRequired)
    );
    let status = host.servers().into_iter().next().expect("status");
    // [0.7.0 C19] HTTP 401 moves the server to NeedsSignIn so Settings offers Sign in.
    assert_eq!(status.state, ServerState::NeedsSignIn);
}

#[tokio::test]
async fn failing_legacy_sse_entries_point_to_the_bridge() {
    let server = start(Mode::NotFound, None).await;
    let host = Host::new(options());
    let cfg = ServerConfig::LegacySse {
        url: format!("{}/sse", server.base),
        headers: BTreeMap::new(),
    };
    assert_eq!(
        host.add_external("old", cfg).await,
        Err(HostError::LegacySseUnsupported)
    );
    let status = host.servers().into_iter().next().expect("status");
    let ServerState::Failed { reason } = &status.state else {
        panic!("not failed: {status:?}")
    };
    assert!(
        reason.contains("legacy SSE transport") && reason.contains("mcp-remote"),
        "{reason}"
    );
    // It was tried as Streamable HTTP first.
    assert!(!server.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_legacy_sse_entry_that_speaks_streamable_http_just_works() {
    let server = start(Mode::Mcp, None).await;
    let host = Host::new(options());
    let cfg = ServerConfig::LegacySse {
        url: format!("{}/mcp", server.base),
        headers: BTreeMap::new(),
    };
    host.add_external("relabelled", cfg)
        .await
        .expect("connects");
    assert!(host.tool_ready("relabelled__greet"));
    host.shutdown().await;
}

#[tokio::test]
async fn removing_a_server_that_is_still_connecting_stops_the_attempt() {
    let server = start(Mode::Silent, None).await;
    let mut opts = options();
    opts.start_timeout = Duration::from_secs(30);
    let host = Host::new(opts);
    let cfg = ServerConfig::Http {
        url: format!("{}/mcp", server.base),
        headers: BTreeMap::new(),
    };
    let adder = host.clone();
    let adding = tokio::spawn(async move { adder.add_external("hung", cfg).await });
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while server.seen.lock().unwrap().is_empty() {
        assert!(std::time::Instant::now() < deadline, "no request arrived");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let started = std::time::Instant::now();
    host.remove("hung").await.expect("removed");
    let result = tokio::time::timeout(Duration::from_secs(5), adding)
        .await
        .expect("the start ended")
        .expect("join");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(result, Err(HostError::NotFound("hung".into())));
    assert!(host.servers().is_empty());
}

/// Hands out `token`, and `renewed` when the host asks for a renewed one.
struct Tokens {
    token: Option<&'static str>,
    renewed: Option<&'static str>,
    renewals: std::sync::atomic::AtomicUsize,
}

#[async_trait::async_trait]
impl mcp_host::oauth::OAuthTokenProvider for Tokens {
    async fn bearer_for(&self, _name: &str, _url: &str, force_refresh: bool) -> Option<String> {
        if force_refresh {
            self.renewals
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return self.renewed.map(str::to_owned);
        }
        self.token.map(str::to_owned)
    }
}

fn tokens(token: Option<&'static str>, renewed: Option<&'static str>) -> Arc<Tokens> {
    Arc::new(Tokens {
        token,
        renewed,
        renewals: std::sync::atomic::AtomicUsize::new(0),
    })
}

/// A host with one connected server called `web`.
async fn connected(
    server: &FakeServer,
    headers: BTreeMap<String, String>,
    tokens: Option<Arc<Tokens>>,
) -> Host {
    let mut opts = options();
    if let Some(tokens) = tokens {
        opts.oauth_token_provider = Some(tokens);
    }
    let host = Host::new(opts);
    let url = format!("{}/mcp?key=${{secret:key}}", server.base);
    host.add_external("web", ServerConfig::Http { url, headers })
        .await
        .expect("connects");
    host
}

async fn greet(host: &Host) -> mcp_host::ToolOutput {
    let args = json!({"name": "Ada"}).as_object().cloned().expect("object");
    let chat = ChatContext::default();
    let Described::Action(action) = host
        .describe("web__greet", &args, &chat, ToolPrefs::default())
        .await
    else {
        panic!("no action")
    };
    let ctx = CallContext {
        chat,
        cancel: CancellationToken::new(),
        progress: None,
    };
    host.call("web__greet", &args, &action, ctx).await
}

fn state(host: &Host) -> ServerState {
    host.servers().into_iter().next().expect("status").state
}

#[tokio::test]
async fn one_failed_request_leaves_the_server_ready() {
    let server = start(Mode::Mcp, None).await;
    server.script.lock().unwrap().call_failures = vec![429, 503];
    let host = connected(&server, BTreeMap::new(), None).await;
    for status in ["HTTP 429", "HTTP 503"] {
        let out = greet(&host).await;
        assert!(out.is_error);
        assert!(out.joined_text().contains(status), "{out:?}");
        assert_eq!(state(&host), ServerState::Ready);
        assert!(host.tool_ready("web__greet"));
    }
    assert_eq!(greet(&host).await.joined_text(), "hello Ada");
    assert_eq!(server.count("initialize"), 1, "on the same connection");
    host.shutdown().await;
}

#[tokio::test]
async fn an_expired_token_is_renewed_in_the_middle_of_a_session() {
    let server = start(Mode::Mcp, None).await;
    server.script.lock().unwrap().token = Some("old");
    let tokens = tokens(Some("old"), Some("new"));
    let host = connected(&server, BTreeMap::new(), Some(tokens.clone())).await;
    assert_eq!(greet(&host).await.joined_text(), "hello Ada");
    // The server stops accepting the first token.
    server.script.lock().unwrap().token = Some("new");
    let out = greet(&host).await;
    assert_eq!(out.joined_text(), "hello Ada", "{out:?}");
    assert_eq!(state(&host), ServerState::Ready);
    assert_eq!(server.count("initialize"), 2);
    assert_eq!(
        tokens.renewals.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "renewed once"
    );
    host.shutdown().await;
}

#[tokio::test]
async fn a_token_that_cannot_be_renewed_asks_for_a_sign_in() {
    // One server refuses everything without a token, one only its tool calls.
    for calls_only in [false, true] {
        let server = start(Mode::Mcp, None).await;
        {
            let mut script = server.script.lock().unwrap();
            script.token = Some("old");
            script.calls_only = calls_only;
        }
        let host = connected(&server, BTreeMap::new(), Some(tokens(Some("old"), None))).await;
        server.script.lock().unwrap().token = Some("new");
        let out = greet(&host).await;
        assert!(out.is_error);
        assert!(out.joined_text().contains("sign"), "{out:?}");
        assert_eq!(state(&host), ServerState::NeedsSignIn, "{calls_only}");
        host.shutdown().await;
    }
}

/// Some gateways answer an expired token with a 401 that has no `WWW-Authenticate` header.
#[tokio::test]
async fn a_401_without_a_challenge_renews_the_token_or_asks_for_a_sign_in() {
    let server = start(Mode::Mcp, None).await;
    {
        let mut script = server.script.lock().unwrap();
        script.token = Some("old");
        script.bare = true;
    }
    let host = connected(
        &server,
        BTreeMap::new(),
        Some(tokens(Some("old"), Some("new"))),
    )
    .await;
    server.script.lock().unwrap().token = Some("new");
    let out = greet(&host).await;
    assert_eq!(out.joined_text(), "hello Ada", "{out:?}");
    assert_eq!(state(&host), ServerState::Ready);
    // Refused at a start: renewed as well.
    let started = host.restart("web").await;
    assert_eq!(
        started,
        Ok(()),
        "the old token is refused, the new one is not"
    );

    // Nothing to renew it with.
    for calls_only in [false, true] {
        {
            let mut script = server.script.lock().unwrap();
            script.token = Some("old");
            script.calls_only = calls_only;
        }
        let host = connected(&server, BTreeMap::new(), Some(tokens(Some("old"), None))).await;
        server.script.lock().unwrap().token = Some("newer");
        let out = greet(&host).await;
        assert!(out.is_error);
        assert_eq!(state(&host), ServerState::NeedsSignIn, "{calls_only}");
        host.shutdown().await;
    }
    host.shutdown().await;
}

/// Without an OAuth token the 401 may be about anything, such as an API key: the server
/// stays usable, is asked once, and no sign-in is offered.
#[tokio::test]
async fn a_401_without_a_challenge_or_a_token_is_an_ordinary_failure() {
    let server = start(Mode::Mcp, None).await;
    let host = connected(&server, BTreeMap::new(), Some(tokens(None, None))).await;
    {
        let mut script = server.script.lock().unwrap();
        script.token = Some("other");
        script.bare = true;
    }
    let out = greet(&host).await;
    assert!(out.joined_text().contains("HTTP 401"), "{out:?}");
    assert_eq!(server.count("tools/call"), 1);
    assert_eq!(state(&host), ServerState::Ready);
    assert!(host.restart("web").await.is_err());
    assert!(matches!(state(&host), ServerState::Failed { .. }));
    host.shutdown().await;
}

#[tokio::test]
async fn a_refused_authorization_header_of_the_config_is_named() {
    let server = start(Mode::Mcp, None).await;
    let headers = BTreeMap::from([(
        "authorization".to_owned(),
        "Bearer ${secret:tok}".to_owned(),
    )]);
    server.script.lock().unwrap().token = Some("tok-123");
    let host = connected(&server, headers, Some(tokens(None, Some("unused")))).await;
    // Refused later: the server is asked once and stays usable.
    server.script.lock().unwrap().token = Some("other");
    assert!(greet(&host).await.is_error);
    assert_eq!(server.count("tools/call"), 1);
    assert_eq!(state(&host), ServerState::Ready);
    // Refused at the start: signing in would not help, so it is not offered.
    let error = host.restart("web").await.unwrap_err();
    assert!(
        error.to_string().contains("Authorization header"),
        "{error}"
    );
    assert!(
        matches!(state(&host), ServerState::Failed { reason } if reason.contains("Authorization header"))
    );
    host.shutdown().await;
}

#[tokio::test]
async fn a_legacy_sse_entry_that_cannot_be_reached_says_so() {
    // A port nothing listens on any more.
    let gone = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = gone.local_addr().expect("addr");
    drop(gone);
    let host = Host::new(options());
    let cfg = ServerConfig::LegacySse {
        url: format!("http://{addr}/sse"),
        headers: BTreeMap::new(),
    };
    let error = host.add_external("old", cfg).await.unwrap_err();
    assert!(
        matches!(&error, HostError::Connect(m) if m.contains("connection error")),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_failed_prompt_request_never_shows_the_secret_in_the_url() {
    let server = start(Mode::Mcp, None).await;
    let host = connected(&server, BTreeMap::new(), None).await;
    let error = host
        .get_prompt("web", "any", BTreeMap::new())
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("Could not read prompt from \"web\""),
        "{error}"
    );
    assert!(error.contains(&server.base), "{error}");
    assert!(!error.contains("key-456"), "{error}");
    host.shutdown().await;
}
