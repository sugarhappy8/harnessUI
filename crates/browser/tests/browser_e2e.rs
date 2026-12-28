//! End-to-end tests of the browser server against a real Chromium in headless mode and
//! local HTTP servers started by each test.
//!
//! They need a browser: `HARNESS_BROWSER_PATH`, an installed Chrome/Edge/Chromium, or
//! Playwright's Chromium under `/opt/pw-browsers`. Without one, each test prints a note
//! and passes, so CI machines without a browser still pass. On Windows and macOS they run
//! only with `HARNESS_BROWSER_E2E=1`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use browser::{
    BrowserConfig, BrowserServer, ConnectionMode, HeldNavigation, HoldKind, NavigationApprover,
};
use mcp_host::{BuiltinServer, CallContext, ChatContext, Content, Described, ToolOutput};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

// ----- a tiny HTTP server ----------------------------------------------------------------

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

fn html(body: &str) -> Response {
    Response {
        status: 200,
        headers: vec![("Content-Type".into(), "text/html; charset=utf-8".into())],
        body: body.to_string(),
    }
}

fn redirect(to: &str) -> Response {
    Response {
        status: 302,
        headers: vec![("Location".into(), to.to_string())],
        body: String::new(),
    }
}

type Handler = Arc<dyn Fn(&str, &str, &str) -> Response + Send + Sync>;

struct Site {
    port: u16,
    /// Every request seen: "METHOD /path body".
    log: Arc<Mutex<Vec<String>>>,
}

impl Site {
    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.origin())
    }
    fn posts(&self) -> usize {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.starts_with("POST "))
            .count()
    }
}

async fn start_site(handler: Handler) -> Site {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let log2 = log.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            let handler = handler.clone();
            let log = log2.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let head_end = loop {
                    let Ok(n) = sock.read(&mut chunk).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break p + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let mut lines = head.lines();
                let first = lines.next().unwrap_or("");
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("/").to_string();
                let length: usize = lines
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, v)| v.trim().parse().ok())
                    .unwrap_or(0);
                let mut body = buf[head_end..].to_vec();
                while body.len() < length {
                    let Ok(n) = sock.read(&mut chunk).await else {
                        return;
                    };
                    if n == 0 {
                        break;
                    }
                    body.extend_from_slice(&chunk[..n]);
                }
                let body = String::from_utf8_lossy(&body).to_string();
                log.lock().unwrap().push(format!("{method} {path} {body}"));
                let r = handler(&method, &path, &body);
                let reason = if r.status == 200 { "OK" } else { "Found" };
                let mut out = format!(
                    "HTTP/1.1 {} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    r.status,
                    r.body.len()
                );
                if !r.headers.iter().any(|(k, _)| k == "Cache-Control") {
                    out.push_str("Cache-Control: no-store\r\n");
                }
                for (k, v) in &r.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                out.push_str(&r.body);
                let _ = sock.write_all(out.as_bytes()).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    Site { port, log }
}

// ----- a scripted approver ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Allow,
    Deny,
    /// Never answers; returns false once cancelled.
    Never,
}

struct Approver {
    answer: Mutex<Answer>,
    seen: Mutex<Vec<HeldNavigation>>,
    /// The chat each card was shown in.
    chats: Mutex<Vec<i64>>,
    cancelled: AtomicUsize,
}

impl Approver {
    fn new(answer: Answer) -> Arc<Self> {
        Arc::new(Self {
            answer: Mutex::new(answer),
            seen: Mutex::new(Vec::new()),
            chats: Mutex::new(Vec::new()),
            cancelled: AtomicUsize::new(0),
        })
    }
    fn set(&self, a: Answer) {
        *self.answer.lock().unwrap() = a;
    }
    fn seen(&self) -> Vec<HeldNavigation> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl NavigationApprover for Approver {
    async fn approve(&self, chat: i64, request: HeldNavigation, cancel: CancellationToken) -> bool {
        self.chats.lock().unwrap().push(chat);
        self.seen.lock().unwrap().push(request);
        let answer = *self.answer.lock().unwrap();
        match answer {
            Answer::Allow => true,
            Answer::Deny => false,
            Answer::Never => {
                cancel.cancelled().await;
                self.cancelled.fetch_add(1, Ordering::SeqCst);
                false
            }
        }
    }
}

// ----- harness ---------------------------------------------------------------------------

fn have_browser() -> bool {
    // On Windows and macOS CI runners Chrome is usually installed; these tests run there
    // only when asked to, so a CI job opts in deliberately.
    if !cfg!(target_os = "linux") && std::env::var_os("HARNESS_BROWSER_E2E").is_none() {
        eprintln!(
            "skipping browser end-to-end test: set HARNESS_BROWSER_E2E=1 to run it against this computer's browser"
        );
        return false;
    }
    match browser::find_browser(None, None) {
        Ok(_) => true,
        Err(e) => {
            eprintln!("skipping browser end-to-end test: {e}");
            false
        }
    }
}

struct Harness {
    server: BrowserServer,
    approver: Arc<Approver>,
    _profile: tempfile::TempDir,
}

fn harness(ports: &[u16], answer: Answer, mode: ConnectionMode) -> Harness {
    harness_with(ports, answer, mode, |_| {})
}

fn harness_with(
    ports: &[u16],
    answer: Answer,
    mode: ConnectionMode,
    tweak: impl FnOnce(&mut BrowserConfig),
) -> Harness {
    let profile = tempfile::tempdir().unwrap();
    let mut config = BrowserConfig::new(profile.path().join("profile"));
    config.headless = true;
    config.no_sandbox = true;
    config.connection = mode;
    config.navigation_timeout = Duration::from_secs(15);
    config.approval_timeout = Duration::from_secs(20);
    config.test_allowed_loopback_ports = ports.to_vec();
    tweak(&mut config);
    let approver = Approver::new(answer);
    Harness {
        server: BrowserServer::new(config, approver.clone()),
        approver,
        _profile: profile,
    }
}

fn chat_for(chat_id: i64) -> ChatContext {
    ChatContext {
        chat_id,
        result_cap_tokens: 4000,
        full_access: false,
        ..Default::default()
    }
}

fn chat() -> ChatContext {
    chat_for(7)
}

fn args(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

impl Harness {
    async fn describe_in(&self, chat_id: i64, tool: &str, a: Value) -> policy::Action {
        match self
            .server
            .describe(tool, &args(a), &chat_for(chat_id))
            .await
        {
            Described::Action(action) => action,
            Described::Invalid(why) => panic!("{tool} (chat {chat_id}) was not describable: {why}"),
        }
    }

    async fn describe(&self, tool: &str, a: Value) -> policy::Action {
        self.describe_in(7, tool, a).await
    }

    async fn call_action_in(
        &self,
        chat_id: i64,
        tool: &str,
        a: Value,
        action: &policy::Action,
        cancel: CancellationToken,
    ) -> ToolOutput {
        self.server
            .call(
                tool,
                &args(a),
                action,
                CallContext {
                    chat: chat_for(chat_id),
                    cancel,
                    progress: None,
                },
            )
            .await
    }

    async fn call_action(
        &self,
        tool: &str,
        a: Value,
        action: &policy::Action,
        cancel: CancellationToken,
    ) -> ToolOutput {
        self.call_action_in(7, tool, a, action, cancel).await
    }

    async fn run_in(&self, chat_id: i64, tool: &str, a: Value) -> (policy::Action, ToolOutput) {
        let action = self.describe_in(chat_id, tool, a.clone()).await;
        assert!(
            action.hard_limit.is_none(),
            "{tool}: hard limit {:?}",
            action.hard_limit
        );
        let out = self
            .call_action_in(chat_id, tool, a, &action, CancellationToken::new())
            .await;
        (action, out)
    }

    /// describe + call, as if the user allowed the card.
    async fn run(&self, tool: &str, a: Value) -> (policy::Action, ToolOutput) {
        self.run_in(7, tool, a).await
    }

    async fn ok_in(&self, chat_id: i64, tool: &str, a: Value) -> String {
        let (_, out) = self.run_in(chat_id, tool, a).await;
        assert!(
            !out.is_error,
            "{tool} (chat {chat_id}) failed: {}",
            out.joined_text()
        );
        out.joined_text()
    }

    async fn ok(&self, tool: &str, a: Value) -> String {
        self.ok_in(7, tool, a).await
    }
}

fn ref_of(text: &str, needle: &str) -> String {
    let line = text
        .lines()
        .find(|l| l.contains(needle) && l.contains("[ref="))
        .unwrap_or_else(|| panic!("no element {needle:?} with a ref in:\n{text}"));
    let start = line.find("[ref=").unwrap() + 5;
    let end = line[start..].find(']').unwrap() + start;
    line[start..end].to_string()
}

async fn eventually(mut f: impl FnMut() -> bool, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn routes(pages: HashMap<&'static str, String>) -> Handler {
    Arc::new(move |method, path, _body| {
        if method == "POST" && path == "/submit" {
            return html("<title>Done</title><h1>submitted</h1>");
        }
        if method == "POST" && path == "/api" {
            return html("saved");
        }
        if path.starts_with("/search") {
            return html("<title>Results</title><h1>results</h1>");
        }
        match pages.get(path) {
            Some(body) => html(body),
            None => Response {
                status: 404,
                headers: vec![],
                body: "not found".into(),
            },
        }
    })
}

// ----- tests -----------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn navigate_snapshot_click_and_type() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        r#"<title>Home</title><h1>Welcome</h1>
        <input id=name aria-label="Your name">
        <button onclick="document.getElementById('out').textContent='Hello, '+document.getElementById('name').value">Greet</button>
        <button onclick="this.textContent='Counted'">Count</button>
        <p id=out>nothing yet</p>
        <div style="height:3000px"></div><button>Far below</button>"#
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    let text = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    assert!(text.contains("heading \"Welcome\""), "{text}");
    assert!(text.contains("textbox \"Your name\""), "{text}");
    assert!(text.contains("button \"Greet\""), "{text}");
    assert!(
        !text.contains("Far below"),
        "the snapshot is limited to the viewport:\n{text}"
    );
    assert!(text.contains("outside the view"), "{text}");

    let found = h.ok("browser_find", json!({"query": "far below"})).await;
    assert!(found.contains("button \"Far below\""), "{found}");

    // A click before typing on a neutral button needs no submit card.
    let count = ref_of(&text, "button \"Count\"");
    let (action, out) = h.run("browser_click", json!({"ref": count})).await;
    assert_eq!(action.risk, policy::Risk::Normal);
    assert_eq!(
        action.scope,
        policy::Scope::Site {
            origin: site.origin()
        }
    );
    assert!(action.outbound && !action.read_only);
    assert!(!out.is_error, "{}", out.joined_text());

    let name = ref_of(&text, "textbox \"Your name\"");
    let typed = h
        .ok("browser_type", json!({"ref": name, "text": "Ada"}))
        .await;
    assert!(typed.contains("Typed 3 character(s)"), "{typed}");

    // D8: a button click after the agent typed on the page always asks.
    let greet = ref_of(&text, "button \"Greet\"");
    let (action, out) = h.run("browser_click", json!({"ref": greet})).await;
    assert_eq!(action.risk, policy::Risk::AlwaysAsk);
    assert!(!out.is_error, "{}", out.joined_text());
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(snap.contains("Hello, Ada"), "{snap}");
    assert!(snap.contains("[value=\"Ada\"]"), "{snap}");

    let text = h.ok("browser_read_text", json!({})).await;
    assert!(text.contains("Hello, Ada"), "{text}");

    let (action, out) = h.run("browser_screenshot", json!({})).await;
    assert!(action.read_only && !action.outbound);
    assert!(
        out.content
            .iter()
            .any(|c| matches!(c, Content::Image { mime, .. } if mime == "image/png"))
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_first_navigation_waits_until_the_tab_is_under_the_request_checks() {
    // Found through CI (a pop-up test that hung, twice): a tab counted as usable as soon
    // as it was attached, while its requests were put under the checks by a task that
    // might not have run yet. A navigation sent in that moment was not checked at all:
    // not its redirects, and the tab got no granted site. The hook holds that moment
    // open; the redirect to a loopback address must still be blocked.
    if !have_browser() {
        return;
    }
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_port = closed.local_addr().unwrap().port();
    let handler: Handler = Arc::new(move |_, path, _| match path {
        "/to-loopback" => redirect(&format!("http://127.0.0.1:{closed_port}/llama")),
        _ => html("<title>Start</title>"),
    });
    let site = start_site(handler).await;
    let h = harness_with(&[site.port], Answer::Allow, ConnectionMode::Pipe, |c| {
        c.test_setup_delay = Duration::from_millis(1500);
    });
    let (_, out) = h
        .run("browser_navigate", json!({"url": site.url("/to-loopback")}))
        .await;
    assert!(out.is_error, "{}", out.joined_text());
    assert!(
        out.joined_text().contains("loopback"),
        "{}",
        out.joined_text()
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_first_call_waits_until_the_tab_reports_its_pages() {
    // The first version of the fix above let a call go as soon as the requests were
    // checked, before the tab was asked to report its page events. A page could then
    // load unseen, and the first snapshot said `Page "" at about:blank` with frames it
    // knew nothing about (a CI failure). The hook holds that second moment open as well.
    if !have_browser() {
        return;
    }
    // The frame answers after a second, so the page finishes loading between the two
    // held moments: after the tab reports page events, before its frame tree is recorded.
    let handler: Handler = Arc::new(|_, path, _| match path {
        "/inner" => {
            std::thread::sleep(Duration::from_millis(1000));
            html("<p>Inner frame text</p>")
        }
        _ => html("<title>Ready</title><h1>Heading here</h1><iframe src=\"/inner\"></iframe>"),
    });
    let site = start_site(handler).await;
    let h = harness_with(&[site.port], Answer::Deny, ConnectionMode::Pipe, |c| {
        c.test_setup_delay = Duration::from_millis(700);
    });
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    assert!(snap.contains("Page \"Ready\""), "{snap}");
    assert!(snap.contains("Heading here"), "{snap}");
    assert!(snap.contains("Inner frame text"), "{snap}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn redirects_to_private_and_loopback_addresses_are_blocked_at_the_request() {
    if !have_browser() {
        return;
    }
    // A loopback port nobody is allowed to reach.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_port = closed.local_addr().unwrap().port();
    let handler: Handler = Arc::new(move |_, path, _| match path {
        "/to-private" => redirect("http://10.255.255.1/router"),
        "/to-loopback" => redirect(&format!("http://127.0.0.1:{closed_port}/llama")),
        _ => html(&format!(
            "<title>Start</title><a href=\"http://127.0.0.1:{closed_port}/x\">local link</a>"
        )),
    });
    let site = start_site(handler).await;
    let h = harness(&[site.port], Answer::Allow, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;

    let (_, out) = h
        .run("browser_navigate", json!({"url": site.url("/to-private")}))
        .await;
    assert!(out.is_error, "{}", out.joined_text());
    let text = out.joined_text();
    assert!(
        text.contains("10.255.255.1") && text.contains("private"),
        "{text}"
    );

    let (_, out) = h
        .run("browser_navigate", json!({"url": site.url("/to-loopback")}))
        .await;
    assert!(out.is_error, "{}", out.joined_text());
    assert!(
        out.joined_text().contains("loopback"),
        "{}",
        out.joined_text()
    );

    // Typing the blocked address directly is a hard limit: no card at all.
    let action = h
        .describe(
            "browser_navigate",
            json!({"url": format!("http://127.0.0.1:{closed_port}/")}),
        )
        .await;
    assert!(
        action
            .hard_limit
            .as_deref()
            .is_some_and(|w| w.contains("loopback"))
    );

    // A link on the page to the blocked address is blocked at the request too.
    let snap = h.ok("browser_snapshot", json!({})).await;
    let link = ref_of(&snap, "link \"local link\"");
    let (_, out) = h.run("browser_click", json!({"ref": link})).await;
    assert!(
        out.joined_text().contains("Blocked a request"),
        "{}",
        out.joined_text()
    );
    let url = h.server.active_url().await.unwrap();
    assert!(url.starts_with(&site.origin()), "{url}");
    drop(closed);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_chrome_and_data_urls_are_blocked() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Links</title><a href=\"file:///etc/hostname\">local file</a><a href=\"chrome://version\">chrome page</a>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Allow, ConnectionMode::Pipe);
    for url in [
        "file:///etc/hostname",
        "chrome://version",
        "devtools://devtools/x",
        "data:text/html,hi",
    ] {
        let action = h.describe("browser_navigate", json!({"url": url})).await;
        let why = action.hard_limit.unwrap_or_default();
        assert!(why.contains("blocked"), "{url}: {why}");
    }
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    for name in ["link \"local file\"", "link \"chrome page\""] {
        let r = ref_of(&snap, name);
        let (_, _out) = h.run("browser_click", json!({"ref": r})).await;
        let url = h.server.active_url().await.unwrap();
        assert!(url.starts_with("http://"), "{name}: the tab went to {url}");
    }
    h.server.shutdown().await;
}

fn form_pages() -> HashMap<&'static str, String> {
    let mut pages = HashMap::new();
    pages.insert(
        "/script-form",
        r#"<title>Script form</title>
        <form method=post action=/submit><input name=q aria-label=Query value=secret></form>
        <div onclick="document.forms[0].submit()" style="padding:20px">Continue here</div>"#
            .to_string(),
    );
    pages.insert(
        "/plain-form",
        r#"<title>Plain form</title>
        <form method=post action=/submit><input name=q aria-label=Query><button>Go</button></form>"#
            .to_string(),
    );
    pages
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_post_submission_is_held_and_failed_when_the_user_says_no() {
    if !have_browser() {
        return;
    }
    let site = start_site(routes(form_pages())).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/script-form")}))
        .await;
    let found = h
        .ok("browser_find", json!({"query": "Continue here"}))
        .await;
    let r = ref_of(&found, "Continue here");
    // The div has no submit intent: the click itself needs no always-ask card...
    let (action, out) = h.run("browser_click", json!({"ref": r})).await;
    assert_eq!(action.risk, policy::Risk::Normal);
    // ...but the POST it causes is held, and failed on Deny.
    let seen = h.approver.seen();
    assert_eq!(seen.len(), 1, "{}", out.joined_text());
    assert_eq!(seen[0].kind, HoldKind::Submission);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].origin, site.origin());
    assert_eq!(seen[0].during_tool.as_deref(), Some("browser_click"));
    assert_eq!(site.posts(), 0, "the server never saw the POST");
    assert!(
        out.joined_text().contains("did not allow"),
        "{}",
        out.joined_text()
    );
    assert_eq!(h.server.held_requests().await, 0);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_post_submission_is_released_when_the_user_says_yes() {
    if !have_browser() {
        return;
    }
    let site = start_site(routes(form_pages())).await;
    let h = harness(&[site.port], Answer::Allow, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/script-form")}))
        .await;
    let found = h
        .ok("browser_find", json!({"query": "Continue here"}))
        .await;
    let r = ref_of(&found, "Continue here");
    let text = h.ok("browser_click", json!({"ref": r})).await;
    assert_eq!(h.approver.seen().len(), 1);
    eventually(|| site.posts() == 1, "the POST to arrive").await;
    assert!(
        site.log
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("q=secret"))
    );
    assert!(text.contains("submitted"), "{text}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_approved_submit_intent_releases_its_post_without_a_second_prompt() {
    if !have_browser() {
        return;
    }
    let site = start_site(routes(form_pages())).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/plain-form")}))
        .await;
    let go = ref_of(&snap, "button \"Go\"");
    let (action, out) = h.run("browser_click", json!({"ref": go})).await;
    assert_eq!(
        action.risk,
        policy::Risk::AlwaysAsk,
        "a submit control always asks"
    );
    assert!(action.preview.contains("POST"), "{}", action.preview);
    assert!(!out.is_error, "{}", out.joined_text());
    assert!(h.approver.seen().is_empty(), "no second prompt");
    eventually(|| site.posts() == 1, "the POST to arrive").await;
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn held_requests_are_released_on_stop_within_a_second() {
    if !have_browser() {
        return;
    }
    let site = start_site(routes(form_pages())).await;
    let h = harness(&[site.port], Answer::Never, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/script-form")}))
        .await;
    let found = h
        .ok("browser_find", json!({"query": "Continue here"}))
        .await;
    let r = ref_of(&found, "Continue here");
    let a = json!({"ref": r});
    let action = h.describe("browser_click", a.clone()).await;
    let cancel = CancellationToken::new();
    let stopper = {
        let cancel = cancel.clone();
        let approver = h.approver.clone();
        tokio::spawn(async move {
            eventually(|| !approver.seen().is_empty(), "the hold").await;
            let at = Instant::now();
            cancel.cancel();
            at
        })
    };
    let out = h.call_action("browser_click", a, &action, cancel).await;
    let returned = Instant::now();
    let stopped_at = stopper.await.unwrap();
    assert!(
        out.is_error && out.joined_text().contains("Stopped"),
        "{}",
        out.joined_text()
    );
    assert!(returned.duration_since(stopped_at) < Duration::from_secs(1));
    eventually(
        || h.approver.cancelled.load(Ordering::SeqCst) == 1,
        "the card to be cancelled",
    )
    .await;
    let mut held = usize::MAX;
    for _ in 0..100 {
        held = h.server.held_requests().await;
        if held == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(held, 0, "the held request was released");
    assert_eq!(site.posts(), 0);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pop_up_is_adopted_and_back_closes_it() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/opener",
        "<title>Opener</title><a href=\"/popup\" target=\"_blank\">Open the pop-up</a>".to_string(),
    );
    pages.insert(
        "/popup",
        "<title>Popup</title><h1>Inside the pop-up</h1>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/opener")}))
        .await;
    let link = ref_of(&snap, "link \"Open the pop-up\"");
    let out = h.ok("browser_click", json!({"ref": link})).await;
    assert!(out.contains("pop-up"), "{out}");
    eventually_async(&h, |url| url.ends_with("/popup")).await;
    assert_eq!(h.server.tab_count().await, 2);
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(snap.contains("Inside the pop-up"), "{snap}");
    let back = h.ok("browser_back", json!({})).await;
    assert!(back.contains("Closed the pop-up"), "{back}");
    assert!(h.server.active_url().await.unwrap().ends_with("/opener"));
    h.server.shutdown().await;
}

async fn eventually_async(h: &Harness, f: impl Fn(&str) -> bool) {
    // Generous: with every test's browser starting at once on a busy machine, a tab can
    // take well over ten seconds to appear.
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        if let Some(url) = h.server.active_url().await
            && f(&url)
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out; tab at {:?}",
            h.server.active_url().await
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_site_recheck_refuses_a_call_whose_frame_moved_to_another_origin() {
    if !have_browser() {
        return;
    }
    let mut a_pages = HashMap::new();
    a_pages.insert("/", "<title>A</title><button>Press me</button>".to_string());
    let a = start_site(routes(a_pages)).await;
    let mut b_pages = HashMap::new();
    b_pages.insert("/", "<title>B</title><button>Press me</button>".to_string());
    let b = start_site(routes(b_pages)).await;
    let h = harness(&[a.port, b.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    let press = ref_of(&snap, "button \"Press me\"");
    let click_args = json!({"ref": press});
    let approved = h.describe("browser_click", click_args.clone()).await;
    assert_eq!(approved.scope, policy::Scope::Site { origin: a.origin() });
    // The tab moves to another site before the approved click runs.
    let to_b = h
        .describe("browser_navigate", json!({"url": b.url("/")}))
        .await;
    assert_eq!(
        to_b.scope,
        policy::Scope::Site { origin: b.origin() },
        "a new site scope"
    );
    assert!(
        to_b.preview.contains("Leaves the current site"),
        "{}",
        to_b.preview
    );
    let out = h
        .call_action(
            "browser_navigate",
            json!({"url": b.url("/")}),
            &to_b,
            CancellationToken::new(),
        )
        .await;
    assert!(!out.is_error, "{}", out.joined_text());
    let out = h
        .call_action(
            "browser_click",
            click_args,
            &approved,
            CancellationToken::new(),
        )
        .await;
    assert!(out.is_error);
    assert!(
        out.joined_text().contains("Refused: the page is now on"),
        "{}",
        out.joined_text()
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_link_that_leaves_the_granted_site_is_held_for_approval() {
    if !have_browser() {
        return;
    }
    let mut b_pages = HashMap::new();
    b_pages.insert(
        "/",
        "<title>Other site</title><h1>Elsewhere</h1>".to_string(),
    );
    let b = start_site(routes(b_pages)).await;
    let mut a_pages = HashMap::new();
    a_pages.insert(
        "/",
        format!(
            "<title>A</title><a href=\"{}\">Go elsewhere</a>",
            b.url("/")
        ),
    );
    let a = start_site(routes(a_pages)).await;
    let h = harness(&[a.port, b.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    let link = ref_of(&snap, "link \"Go elsewhere\"");
    let (action, out) = h.run("browser_click", json!({"ref": link})).await;
    assert_eq!(action.risk, policy::Risk::Normal);
    let seen = h.approver.seen();
    assert_eq!(seen.len(), 1, "{}", out.joined_text());
    assert_eq!(seen[0].kind, HoldKind::LeavesSite);
    assert_eq!(seen[0].origin, b.origin());
    assert!(
        h.server
            .active_url()
            .await
            .unwrap()
            .starts_with(&a.origin())
    );
    // Allowed, the same click goes through.
    h.approver.set(Answer::Allow);
    let (_, out) = h.run("browser_click", json!({"ref": link})).await;
    assert!(
        out.joined_text().contains("Elsewhere"),
        "{}",
        out.joined_text()
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn file_choosers_are_cancelled_with_a_message() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Upload</title><input type=file aria-label=\"Upload a file\">".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let r = ref_of(&snap, "Upload a file");
    let (_, out) = h.run("browser_click", json!({"ref": r})).await;
    assert!(
        out.joined_text().contains("file chooser"),
        "{}",
        out.joined_text()
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_loopback_port_mode_works_too() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert("/", "<title>Port</title><h1>Over a port</h1>".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::LoopbackPort);
    let text = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    assert!(text.contains("Over a port"), "{text}");
    h.server.shutdown().await;
    assert!(!h.server.is_running().await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cross_site_frame_is_attached_enforced_and_clickable() {
    if !have_browser() {
        return;
    }
    let mut b_pages = HashMap::new();
    b_pages.insert(
        "/frame",
        "<title>Inner</title><button onclick=\"this.textContent='Inside clicked'\">Inside button</button>\
         <a href=\"http://10.255.255.1/\">private link</a>"
            .to_string(),
    );
    let b = start_site(routes(b_pages)).await;
    let frame_origin = format!("http://frame.test:{}", b.port);
    let frame_url = format!("{frame_origin}/frame");
    let mut a_pages = HashMap::new();
    a_pages.insert(
        "/",
        format!(
            "<title>Outer</title><h1>Outer page</h1>\
             <iframe src=\"{}\" style=\"width:400px;height:200px;margin-left:60px;margin-top:40px;border:5px solid black\"></iframe>",
            frame_url
        ),
    );
    let a = start_site(routes(a_pages)).await;
    // A different host name (mapped to 127.0.0.1) makes the frame cross-site, so the
    // browser runs it in its own process and attaches it as its own target.
    let h = harness_with(&[a.port, b.port], Answer::Deny, ConnectionMode::Pipe, |c| {
        c.test_extra_args
            .push("--host-resolver-rules=MAP frame.test 127.0.0.1".into());
        c.test_extra_args.push("--site-per-process".into());
        c.test_dns_overrides
            .push(("frame.test".into(), "127.0.0.1".parse().unwrap()));
    });
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    assert!(snap.contains("Outer page"), "{snap}");
    assert!(
        snap.contains(&format!("- iframe \"{frame_origin}\"")),
        "{snap}"
    );
    assert_eq!(
        h.server.frame_sessions().await,
        1,
        "the frame runs in its own attached session"
    );
    let inside = ref_of(&snap, "button \"Inside button\"");
    let (action, out) = h.run("browser_click", json!({"ref": inside})).await;
    // The click touches the frame's site, not the page's.
    assert_eq!(
        action.scope,
        policy::Scope::Site {
            origin: frame_origin.clone()
        }
    );
    assert!(!out.is_error, "{}", out.joined_text());
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(
        snap.contains("Inside clicked"),
        "the click landed inside the frame:\n{snap}"
    );
    // Request enforcement runs in the frame's own session too.
    let link = ref_of(&snap, "link \"private link\"");
    let (_, out) = h.run("browser_click", json!({"ref": link})).await;
    let text = out.joined_text();
    assert!(
        text.contains("Blocked a request") && text.contains("10.255.255.1"),
        "{text}"
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn background_posts_are_held_only_in_strict_mode() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Draft</title><button onclick=\"fetch('/api',{method:'POST',body:'x'}).then(r=>r.text()).then(t=>document.getElementById('o').textContent=t).catch(e=>document.getElementById('o').textContent='failed')\">Save draft</button><p id=o>idle</p>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    // Default: background requests go through without a card.
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let save = ref_of(&snap, "button \"Save draft\"");
    h.ok("browser_click", json!({"ref": save})).await;
    eventually(|| site.posts() == 1, "the background POST").await;
    assert!(h.approver.seen().is_empty());
    h.server.shutdown().await;

    // Strict mode for the site: the same POST is held and failed on Deny.
    let origin = site.origin();
    let h = harness_with(&[site.port], Answer::Deny, ConnectionMode::Pipe, |c| {
        c.strict_sites.push(origin);
    });
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let save = ref_of(&snap, "button \"Save draft\"");
    h.ok("browser_click", json!({"ref": save})).await;
    eventually(|| !h.approver.seen().is_empty(), "the hold").await;
    assert_eq!(h.approver.seen()[0].kind, HoldKind::Background);
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(snap.contains("failed"), "{snap}");
    assert_eq!(site.posts(), 1, "no second POST reached the server");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_get_form_submission_by_script_is_held() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Search</title><form method=get action=/search><input name=q aria-label=Search value=cats></form>\
         <div onclick=\"document.forms[0].submit()\" style=\"padding:20px\">Search now</div>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let found = h.ok("browser_find", json!({"query": "Search now"})).await;
    let r = ref_of(&found, "Search now");
    let (action, _) = h.run("browser_click", json!({"ref": r})).await;
    assert_eq!(action.risk, policy::Risk::Normal);
    let seen = h.approver.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].kind, HoldKind::Submission);
    assert_eq!(seen[0].method, "GET");
    assert!(
        !site
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("/search"))
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn same_site_frames_vision_clicks_dialogs_and_downloads() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Mixed</title><h1>Top</h1>\
         <button style=\"position:absolute;left:100px;top:100px;width:200px;height:50px\" onclick=\"this.textContent='Hit by pixels'\">Target</button>\
         <button style=\"position:absolute;left:100px;top:200px\" onclick=\"alert('hello from the page')\">Alert me</button>\
         <a style=\"position:absolute;left:100px;top:260px\" href=\"/download\" download>Get file</a>\
         <iframe style=\"position:absolute;left:400px;top:100px\" src=\"/inner\"></iframe>\
         <iframe style=\"position:absolute;left:400px;top:3000px\" src=\"/far\"></iframe>"
            .to_string(),
    );
    pages.insert("/inner", "<p>Same site inner text</p>".to_string());
    pages.insert("/far", "<p>Far frame text</p>".to_string());
    pages.insert("/download", "file body".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness_with(&[site.port], Answer::Deny, ConnectionMode::Pipe, |c| {
        c.test_extra_args
            .push("--force-device-scale-factor=2".into());
    });
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    assert_eq!(
        snap.matches("Same site inner text").count(),
        1,
        "listed once:\n{snap}"
    );
    assert!(
        !snap.contains("Far frame text"),
        "frames outside the view are left out:\n{snap}"
    );

    // A screenshot is in device pixels; the click is divided by the pixel ratio (2).
    let (_, shot) = h.run("browser_screenshot", json!({})).await;
    assert!(
        shot.joined_text().contains("device pixel ratio 2"),
        "{}",
        shot.joined_text()
    );
    let (action, out) = h.run("browser_click", json!({"x": 400, "y": 250})).await;
    assert!(action.preview.contains("(200, 125)"), "{}", action.preview);
    assert!(!out.is_error, "{}", out.joined_text());
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(snap.contains("Hit by pixels"), "{snap}");

    let alert = ref_of(&snap, "button \"Alert me\"");
    let out = h.ok("browser_click", json!({"ref": alert})).await;
    assert!(
        out.contains("alert dialog") && out.contains("hello from the page"),
        "{out}"
    );

    let file = ref_of(&snap, "link \"Get file\"");
    let out = h.ok("browser_click", json!({"ref": file})).await;
    assert!(out.contains("download"), "{out}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_missing_browser_is_reported_with_a_next_step() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = BrowserConfig::new(dir.path().join("profile"));
    config.browser_path = Some(dir.path().join("no-such-browser"));
    let server = BrowserServer::new(config, Approver::new(Answer::Deny));
    assert!(server.availability().is_err());
    match server
        .describe(
            "browser_navigate",
            &args(json!({"url": "https://example.com"})),
            &chat(),
        )
        .await
    {
        Described::Invalid(why) => {
            assert!(
                why.contains("unavailable") && why.contains("Settings"),
                "{why}"
            );
        }
        Described::Action(a) => panic!("expected the browser to be unavailable, got {a:?}"),
    }
    match server
        .describe("browser_snapshot", &args(json!({})), &chat())
        .await
    {
        Described::Invalid(why) => assert!(why.contains("browser_navigate"), "{why}"),
        Described::Action(a) => panic!("expected no page, got {a:?}"),
    }
}

/// The browser processes started with `profile` (Linux: from /proc).
#[cfg(target_os = "linux")]
fn processes_using(profile: &std::path::Path) -> usize {
    let needle = format!("--user-data-dir={}", profile.display());
    std::fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .chars()
                .all(|c| c.is_ascii_digit())
        })
        .filter_map(|e| std::fs::read(e.path().join("cmdline")).ok())
        .filter(|c| {
            String::from_utf8_lossy(c)
                .split('\0')
                .any(|arg| arg == needle)
        })
        .count()
}

#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_browser_dies_with_shutdown_and_with_the_server() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert("/", "<title>Alive</title><h1>Alive</h1>".to_string());
    let site = start_site(routes(pages)).await;
    for drop_instead in [false, true] {
        let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
        let profile = h._profile.path().join("profile");
        h.ok("browser_navigate", json!({"url": site.url("/")}))
            .await;
        assert!(
            processes_using(&profile) > 0,
            "the browser runs with the agent profile"
        );
        if drop_instead {
            drop(h.server);
        } else {
            h.server.shutdown().await;
        }
        eventually(
            || processes_using(&profile) == 0,
            "the browser tree to exit",
        )
        .await;
    }
}

// ----- regression tests from the review ---------------------------------------------------

/// The harness configuration for a page that embeds a cross-site frame from `frame.test`.
fn cross_site(c: &mut BrowserConfig) {
    c.test_extra_args
        .push("--host-resolver-rules=MAP frame.test 127.0.0.1".into());
    c.test_extra_args.push("--site-per-process".into());
    c.test_dns_overrides
        .push(("frame.test".into(), "127.0.0.1".parse().unwrap()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_element_on_a_scrolled_page_is_clickable_by_reference() {
    // Review fix: the cover check hit-tested viewport coordinates as document
    // coordinates, so every click below the first screen failed.
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Long</title><div style=\"height:3000px\"></div>\
         <button onclick=\"this.textContent='Far clicked'\">Far below</button>\
         <div style=\"height:3000px\"></div>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let found = h.ok("browser_find", json!({"query": "Far below"})).await;
    let r = ref_of(&found, "Far below");
    let (_, out) = h.run("browser_click", json!({"ref": r})).await;
    assert!(!out.is_error, "{}", out.joined_text());
    let snap = h.ok("browser_snapshot", json!({"full": true})).await;
    assert!(snap.contains("Far clicked"), "{snap}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn clicks_and_keys_into_a_cross_site_frame_are_judged_inside_it() {
    // Review fix: a vision click on a cross-site frame was judged on the <iframe> element
    // of the outer page (outer site's scope, no D8 intent), and a key press with the focus
    // inside such a frame was scoped to the outer site.
    if !have_browser() {
        return;
    }
    let mut b_pages = HashMap::new();
    b_pages.insert(
        "/frame",
        "<title>Inner</title><body style=\"margin:0\">\
         <button style=\"position:absolute;left:10px;top:10px;width:200px;height:50px\" onclick=\"this.textContent='Paid'\">Pay now</button>\
         <input aria-label=\"Card\" style=\"position:absolute;left:10px;top:100px\"></body>"
            .to_string(),
    );
    let b = start_site(routes(b_pages)).await;
    let frame_origin = format!("http://frame.test:{}", b.port);
    let mut a_pages = HashMap::new();
    a_pages.insert(
        "/",
        format!(
            "<title>Outer</title><body style=\"margin:0\"><iframe src=\"{frame_origin}/frame\" style=\"position:absolute;left:100px;top:100px;width:400px;height:200px;border:0\"></iframe></body>"
        ),
    );
    let a = start_site(routes(a_pages)).await;
    let h = harness_with(
        &[a.port, b.port],
        Answer::Deny,
        ConnectionMode::Pipe,
        cross_site,
    );
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    assert_eq!(h.server.frame_sessions().await, 1, "{snap}");
    h.ok("browser_screenshot", json!({})).await;
    // (150, 125) is inside the frame's "Pay now" button.
    let (action, out) = h.run("browser_click", json!({"x": 150, "y": 125})).await;
    assert_eq!(
        action.scope,
        policy::Scope::Site {
            origin: frame_origin.clone()
        }
    );
    assert_eq!(action.risk, policy::Risk::AlwaysAsk, "{}", action.preview);
    assert!(action.preview.contains("Pay now"), "{}", action.preview);
    assert!(!out.is_error, "{}", out.joined_text());
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(snap.contains("button \"Paid\""), "{snap}");

    // Focus in the frame's field: a key press goes to the frame's site.
    let card = ref_of(&snap, "textbox \"Card\"");
    h.ok("browser_click", json!({"ref": card})).await;
    let action = h.describe("browser_press_key", json!({"key": "4"})).await;
    assert_eq!(
        action.scope,
        policy::Scope::Site {
            origin: frame_origin.clone()
        }
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn key_presses_are_judged_as_pressed_and_never_use_the_clipboard() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Keys</title>\
         <input aria-label=\"Source\">\
         <input aria-label=\"Dest\">\
         <div contenteditable=true aria-label=\"Chat\" style=\"width:200px;height:40px;border:1px solid\"></div>\
         <button onclick=\"this.textContent='Sent'\">Next</button>\
         <form method=post action=/submit><input name=q aria-label=Query></form>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;

    // Review fix: " Enter" was pressed as Enter but judged as an unknown key, so Enter in
    // a form field went without a card.
    let q = ref_of(&snap, "textbox \"Query\"");
    h.ok("browser_click", json!({"ref": q})).await;
    for key in ["Enter", " Enter", "Enter ", "Shift + Enter"] {
        let action = h.describe("browser_press_key", json!({"key": key})).await;
        assert_eq!(action.risk, policy::Risk::AlwaysAsk, "{key:?}");
    }

    // Review fix: characters typed with browser_press_key are typing too (D8: a button
    // after typing asks).
    let chat_box = ref_of(&snap, "Chat");
    h.ok("browser_click", json!({"ref": chat_box})).await;
    let next = ref_of(&snap, "button \"Next\"");
    let before = h.describe("browser_click", json!({"ref": next})).await;
    assert_eq!(before.risk, policy::Risk::Normal);
    h.ok("browser_press_key", json!({"key": "h"})).await;
    h.ok("browser_press_key", json!({"key": "i"})).await;
    let after = h.describe("browser_click", json!({"ref": next})).await;
    assert_eq!(after.risk, policy::Risk::AlwaysAsk);

    // Review fix: Control+V pasted the user's own clipboard into the page. Put something
    // on the clipboard through the page, then check no shortcut can use it.
    let src = ref_of(&snap, "textbox \"Source\"");
    h.ok(
        "browser_type",
        json!({"ref": src, "text": "clipboard-secret"}),
    )
    .await;
    for key in [
        "Control+c",
        "Control+x",
        "Control+v",
        "Meta+v",
        "Shift+Insert",
        "Control+Insert",
        "Shift+Delete",
    ] {
        match h
            .server
            .describe("browser_press_key", &args(json!({"key": key})), &chat())
            .await
        {
            Described::Invalid(why) => assert!(why.contains("clipboard"), "{key}: {why}"),
            Described::Action(a) => panic!("{key} was described as {a:?}"),
        }
    }
    let dest = ref_of(&snap, "textbox \"Dest\"");
    h.ok("browser_click", json!({"ref": dest})).await;
    // An action forged for a paste is refused at call time too.
    let mut forged = h.describe("browser_press_key", json!({"key": "a"})).await;
    forged.payload["key"] = json!("Control+v");
    let out = h
        .call_action(
            "browser_press_key",
            json!({"key": "Control+v"}),
            &forged,
            CancellationToken::new(),
        )
        .await;
    assert!(
        out.is_error && out.joined_text().contains("clipboard"),
        "{}",
        out.joined_text()
    );
    let snap = h.ok("browser_snapshot", json!({})).await;
    assert!(
        !snap.contains("textbox \"Dest\" [focused] [value="),
        "nothing was pasted:\n{snap}"
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fields_are_rechecked_before_a_fill_and_any_submit_button_is_one() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Agree</title>\
         <form method=post action=/submit>\
           <input type=checkbox id=agree aria-label=\"Agree\">\
           <button type=bogus>Proceed</button>\
         </form>\
         <button onclick=\"const c=document.getElementById('agree'); c.type='submit'; c.value='Agree'\">Toggle</button>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;

    // Review fix: a button whose type the browser does not know is a submit button.
    let proceed = ref_of(&snap, "button \"Proceed\"");
    let action = h.describe("browser_click", json!({"ref": proceed})).await;
    assert_eq!(action.risk, policy::Risk::AlwaysAsk, "{}", action.preview);

    // Review fix: the page turns the approved checkbox into a submit button before the
    // fill runs; the fill is refused instead of clicking it.
    let agree = ref_of(&snap, "Agree");
    let fill_args = json!({"fields": [{"ref": agree, "value": "true"}]});
    let approved = h.describe("browser_fill_form", fill_args.clone()).await;
    assert_eq!(approved.risk, policy::Risk::Normal);
    let toggle = ref_of(&snap, "button \"Toggle\"");
    h.ok("browser_click", json!({"ref": toggle})).await;
    let out = h
        .call_action(
            "browser_fill_form",
            fill_args,
            &approved,
            CancellationToken::new(),
        )
        .await;
    assert!(
        out.is_error && out.joined_text().contains("Refused"),
        "{}",
        out.joined_text()
    );
    assert!(h.approver.seen().is_empty(), "nothing was submitted");
    assert_eq!(site.posts(), 0);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_get_form_aimed_at_a_frame_is_held() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Targets</title>\
         <form id=f1 method=get action=/search target=inner><input name=q value=one></form>\
         <iframe name=inner src=/blank></iframe>\
         <div onclick=\"document.getElementById('f1').submit()\" style=\"padding:10px\">Into frame</div>"
            .to_string(),
    );
    pages.insert("/blank", "<p>blank</p>".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let found = h.ok("browser_find", json!({"query": "Into frame"})).await;
    let r = ref_of(&found, "Into frame");
    h.ok("browser_click", json!({"ref": r})).await;
    let seen = h.approver.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].kind, HoldKind::Submission);
    assert!(
        !site
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("/search"))
    );
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_card_raised_outside_a_call_goes_to_the_chat_that_used_the_browser() {
    // Review fix: describe (which may run for any chat, and for calls never approved)
    // recorded its chat as the one that gets the cards for held requests.
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Later</title><form method=post action=/submit><input name=q value=x></form>\
         <script>setTimeout(() => document.forms[0].submit(), 1500)</script>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    // Chat 7 opens the page.
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    // Chat 8 only asks to describe something, which the user may never allow. With
    // per-chat contexts (0.6.0 E4.1) chat 8 has no tab of its own yet, so snapshot is
    // invalid, while describe(browser_navigate) succeeds and must still not steal chat 7's
    // held request.
    let other = ChatContext {
        chat_id: 8,
        ..chat()
    };
    assert!(matches!(
        h.server
            .describe("browser_snapshot", &args(json!({})), &other)
            .await,
        Described::Invalid(_)
    ));
    assert!(matches!(
        h.server
            .describe(
                "browser_navigate",
                &args(json!({"url": site.url("/")})),
                &other
            )
            .await,
        Described::Action(_)
    ));
    eventually(|| !h.approver.seen().is_empty(), "the page's own POST").await;
    assert_eq!(*h.approver.chats.lock().unwrap(), vec![7]);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stop_fails_requests_held_in_other_tabs_of_the_chat() {
    // Review fix: Stop failed only the requests of the call's own tab; a request the call
    // made another tab send stayed held until the approval timeout.
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/opener",
        "<title>Opener</title><form method=post action=/submit><input name=q value=x></form>\
         <button onclick=\"window.open('/popup')\">Open the pop-up</button>"
            .to_string(),
    );
    pages.insert(
        "/popup",
        "<title>Popup</title><div onclick=\"window.opener.document.forms[0].submit()\" style=\"padding:20px\">Send from the opener</div>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Never, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/opener")}))
        .await;
    let open = ref_of(&snap, "button \"Open the pop-up\"");
    h.ok("browser_click", json!({"ref": open})).await;
    eventually_async(&h, |url| url.ends_with("/popup")).await;
    let found = h
        .ok("browser_find", json!({"query": "Send from the opener"}))
        .await;
    let r = ref_of(&found, "Send from the opener");
    let a = json!({"ref": r});
    let action = h.describe("browser_click", a.clone()).await;
    let cancel = CancellationToken::new();
    let stopper = {
        let cancel = cancel.clone();
        let approver = h.approver.clone();
        tokio::spawn(async move {
            eventually(|| !approver.seen().is_empty(), "the hold").await;
            cancel.cancel();
        })
    };
    let out = h.call_action("browser_click", a, &action, cancel).await;
    stopper.await.unwrap();
    assert!(
        out.joined_text().contains("Stopped"),
        "{}",
        out.joined_text()
    );
    let mut held = usize::MAX;
    for _ in 0..20 {
        held = h.server.held_requests().await;
        if held == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        held, 0,
        "the request held in the opener tab was failed on Stop"
    );
    assert_eq!(site.posts(), 0);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crashed_tab_recovers_by_navigating_again() {
    // Review fix: after a crash every tool, browser_navigate included, answered "Navigate
    // again to reload it", so the tab could never be used again.
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert("/", "<title>Fine</title><h1>Fine again</h1>".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    h.server.crash_active_tab().await;
    let crashed_at = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        match h
            .server
            .describe("browser_snapshot", &args(json!({})), &chat())
            .await
        {
            Described::Invalid(why) if why.contains("crashed") => break,
            _ => {}
        }
        assert!(Instant::now() < deadline, "the crash was never noticed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Commands in flight to the dead renderer fail at once instead of waiting 15 s.
    assert!(
        crashed_at.elapsed() < Duration::from_secs(8),
        "noticing the crash took {:?}",
        crashed_at.elapsed()
    );
    let text = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    assert!(text.contains("Fine again"), "{text}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn acting_in_a_sandboxed_frame_always_asks() {
    // Review fix: a sandboxed srcdoc frame has the opaque origin "null"; a grant for
    // that scope would have covered such frames on every site.
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        "<title>Sandbox</title><iframe sandbox=\"allow-scripts\" srcdoc=\"<button onclick='this.textContent=1'>Inner</button>\"></iframe>"
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let inner = ref_of(&snap, "button \"Inner\"");
    let action = h.describe("browser_click", json!({"ref": inner})).await;
    assert_eq!(
        action.scope,
        policy::Scope::Site {
            origin: "null".into()
        }
    );
    assert_eq!(action.risk, policy::Risk::AlwaysAsk, "{}", action.preview);
    h.server.shutdown().await;
}

/// Allow all (0.0.4), on a real page: what each action tells the policy engine. Reading,
/// same-site navigation and ordinary clicks send nothing; typing and submissions can; a
/// control or a form whose button says pay, delete or the like keeps asking; and a label
/// that turns into one after the action was described is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn allow_all_facts_on_a_real_page() {
    if !have_browser() {
        return;
    }
    use policy::KeepAsking::{Destroy, Publish};
    let mut pages = HashMap::new();
    pages.insert(
        "/shop",
        r#"<title>Shop</title>
        <form action="/search" method="get"><input name="q" aria-label="Find"><button id="s">Search</button></form>
        <form action="/submit" method="post"><input name="card" aria-label="Card number"><button id="pay">Pay now</button></form>
        <button type="button" onclick="this.textContent='Shown'">Show more</button>
        <button type="button" onclick="document.getElementById('s').textContent='Pay now'; document.getElementById('about').textContent='Delete'">Arm</button>
        <a href="/delete?id=1">Delete</a>
        <a id="about" href="/about">About us</a>"#
            .to_string(),
    );
    pages.insert("/about", "<title>About</title><h1>about</h1>".to_string());
    let site = start_site(routes(pages)).await;
    let other = start_site(routes(HashMap::new())).await;
    let h = harness(&[site.port, other.port], Answer::Deny, ConnectionMode::Pipe);

    // With no page open, any navigation goes to another site.
    let first = h
        .describe("browser_navigate", json!({"url": site.url("/shop")}))
        .await;
    assert_eq!((first.keep_asking, first.network), (None, true));
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/shop")}))
        .await;
    // Within the site the tab is on, a navigation sends nothing anywhere new.
    let same = h
        .describe("browser_navigate", json!({"url": site.url("/about")}))
        .await;
    assert_eq!((same.keep_asking, same.network), (None, false));
    let elsewhere = h
        .describe("browser_navigate", json!({"url": other.url("/")}))
        .await;
    assert_eq!((elsewhere.keep_asking, elsewhere.network), (None, true));

    // Reading.
    for tool in [
        "browser_snapshot",
        "browser_read_text",
        "browser_screenshot",
    ] {
        let a = h.describe(tool, json!({})).await;
        assert_eq!((a.keep_asking, a.network), (None, false), "{tool}");
    }

    // Clicks: (element, keeps asking, can send data).
    for (needle, keep_asking, network) in [
        ("button \"Show more\"", None, false),
        ("link \"About us\"", None, false),
        ("button \"Search\"", None, true),
        ("button \"Pay now\"", Some(Publish), true),
        ("link \"Delete\"", Some(Destroy), false),
    ] {
        let r = ref_of(&snap, needle);
        let a = h.describe("browser_click", json!({"ref": r})).await;
        assert_eq!(a.keep_asking, keep_asking, "{needle}");
        assert_eq!(a.network, network, "{needle}");
    }
    // In Ask mode the link is an ordinary, grantable click, as before.
    let delete = ref_of(&snap, "link \"Delete\"");
    let a = h.describe("browser_click", json!({"ref": delete})).await;
    assert_eq!(a.risk, policy::Risk::Normal);

    // Typing shows text to the page. Enter in a field asks when the form's own button
    // says so, and not for an ordinary form.
    let find = ref_of(&snap, "textbox \"Find\"");
    let card = ref_of(&snap, "textbox \"Card number\"");
    let a = h
        .describe("browser_type", json!({"ref": find, "text": "socks"}))
        .await;
    assert_eq!((a.keep_asking, a.network), (None, true));
    let a = h
        .describe(
            "browser_type",
            json!({"ref": find, "text": "socks", "submit": true}),
        )
        .await;
    assert_eq!((a.keep_asking, a.network), (None, true));
    let a = h
        .describe(
            "browser_type",
            json!({"ref": card, "text": "4111", "submit": true}),
        )
        .await;
    assert_eq!((a.keep_asking, a.network), (Some(Publish), true));
    let a = h
        .describe(
            "browser_fill_form",
            json!({"fields": [{"ref": card, "value": "4111"}]}),
        )
        .await;
    assert_eq!((a.keep_asking, a.network), (None, true));

    // Keys: Enter in the payment form's field, Enter in the search field, a key that
    // only moves around.
    h.ok("browser_click", json!({"ref": card})).await;
    let a = h
        .describe("browser_press_key", json!({"key": "Enter"}))
        .await;
    assert_eq!((a.keep_asking, a.network), (Some(Publish), true));
    let a = h.describe("browser_press_key", json!({"key": "x"})).await;
    assert_eq!(
        (a.keep_asking, a.network),
        (None, true),
        "typing a character"
    );
    h.ok("browser_click", json!({"ref": find})).await;
    let a = h
        .describe("browser_press_key", json!({"key": "Enter"}))
        .await;
    assert_eq!((a.keep_asking, a.network), (None, true));
    let a = h
        .describe("browser_press_key", json!({"key": "PageDown"}))
        .await;
    assert_eq!((a.keep_asking, a.network), (None, false));

    // A control whose label turns into one that always asks after the action was
    // described is refused: what runs is what was shown. The page relabels its Search
    // button and its About link when "Arm" is clicked.
    let search = ref_of(&snap, "button \"Search\"");
    let about = ref_of(&snap, "link \"About us\"");
    let submit = h.describe("browser_click", json!({"ref": search})).await;
    let follow = h.describe("browser_click", json!({"ref": about})).await;
    assert_eq!(submit.risk, policy::Risk::AlwaysAsk);
    assert_eq!((submit.keep_asking, follow.keep_asking), (None, None));
    let arm = ref_of(&snap, "button \"Arm\"");
    h.ok("browser_click", json!({"ref": arm})).await;
    for (r, described) in [(&search, &submit), (&about, &follow)] {
        let out = h
            .call_action(
                "browser_click",
                json!({"ref": r}),
                described,
                CancellationToken::new(),
            )
            .await;
        assert!(out.is_error, "{}", out.joined_text());
        assert!(
            out.joined_text().contains("always asks the user"),
            "{}",
            out.joined_text()
        );
    }
    assert!(
        h.server.active_url().await.unwrap().ends_with("/shop"),
        "neither click went through"
    );
    // Described again, they keep asking.
    let again = h.describe("browser_click", json!({"ref": search})).await;
    assert_eq!(again.keep_asking, Some(Publish));
    let again = h.describe("browser_click", json!({"ref": about})).await;
    assert_eq!(again.keep_asking, Some(Destroy));
    h.server.shutdown().await;
}

// ----- 0.6.0 E4.1: a browser context per chat -------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cookie_set_in_one_chat_is_not_seen_in_another() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/set",
        "<title>Set</title><script>document.cookie='sess=chat10; path=/';</script><p>cookie set</p>".to_string(),
    );
    pages.insert(
        "/read",
        "<title>Read</title><p id=out>empty</p><script>document.getElementById('out').textContent='cookies='+(document.cookie||'none');</script>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    h.ok_in(10, "browser_navigate", json!({"url": site.url("/set")}))
        .await;
    let seen_a = h
        .ok_in(10, "browser_navigate", json!({"url": site.url("/read")}))
        .await;
    assert!(seen_a.contains("cookies=sess=chat10"), "{seen_a}");

    let seen_b = h
        .ok_in(11, "browser_navigate", json!({"url": site.url("/read")}))
        .await;
    assert!(seen_b.contains("cookies=none"), "{seen_b}");
    assert!(!seen_b.contains("chat10"), "{seen_b}");

    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deleting_a_chat_disposes_its_browser_context() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert("/", "<title>One</title><p>hello</p>".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    h.ok_in(20, "browser_navigate", json!({"url": site.url("/")}))
        .await;
    h.ok_in(21, "browser_navigate", json!({"url": site.url("/")}))
        .await;
    let before = h.server.browser_contexts().await;
    assert_eq!(before.len(), 2, "two chats -> two contexts: {before:?}");

    h.server.forget_chat(20).await;
    let after = h.server.browser_contexts().await;
    assert_eq!(after.len(), 1, "chat 20 context disposed: {after:?}");
    assert_eq!(h.server.tab_count_for(20).await, 0);
    assert_eq!(h.server.tab_count_for(21).await, 1);

    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_call_for_a_deleted_chat_does_not_bring_its_context_back() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert("/", "<title>Deleted</title><p>hello</p>".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    h.ok_in(30, "browser_navigate", json!({"url": site.url("/")}))
        .await;
    // Describe a navigate action before the chat is deleted, then run it late.
    let late_action = h
        .describe_in(30, "browser_navigate", json!({"url": site.url("/")}))
        .await;
    h.server.forget_chat(30).await;
    assert!(h.server.browser_contexts().await.is_empty());

    let out = h
        .call_action_in(
            30,
            "browser_navigate",
            json!({"url": site.url("/")}),
            &late_action,
            CancellationToken::new(),
        )
        .await;
    assert!(out.is_error, "late call must fail: {}", out.joined_text());
    assert!(
        h.server.browser_contexts().await.is_empty(),
        "no context brought back"
    );
    assert!(matches!(
        h.server
            .describe(
                "browser_navigate",
                &args(json!({"url": site.url("/")})),
                &chat_for(30)
            )
            .await,
        Described::Invalid(_)
    ));

    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_download_in_a_chat_context_is_refused() {
    if !have_browser() {
        return;
    }
    let site = start_site(Arc::new(|_, path, _| match path {
        "/file.bin" => Response {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "application/octet-stream".into()),
                (
                    "Content-Disposition".into(),
                    "attachment; filename=\"payload.txt\"".into(),
                ),
            ],
            body: "secret-download".into(),
        },
        _ => html("<title>DL</title><a href=\"/file.bin\">Get file</a>"),
    }))
    .await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    let snap = h
        .ok_in(40, "browser_navigate", json!({"url": site.url("/")}))
        .await;
    let link = ref_of(&snap, "link \"Get file\"");
    let clicked = h.ok_in(40, "browser_click", json!({"ref": link})).await;
    let mut combined = clicked;
    // Content-Disposition: attachment aborts the navigation (frameStoppedLoading) before
    // Chromium's DownloadManager posts Browser.downloadWillBegin over CDP; poll briefly so
    // slower runners (Windows) receive the note reliably.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !(combined.contains("downloads are not supported") || combined.contains("payload.txt"))
        && Instant::now() < deadline
    {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let snap2 = h.ok_in(40, "browser_snapshot", json!({})).await;
        combined.push('\n');
        combined.push_str(&snap2);
    }
    assert!(
        combined.contains("downloads are not supported") || combined.contains("payload.txt"),
        "expected download denial note in chat 40's context:\n{combined}"
    );

    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_chat_that_keeps_signins_uses_the_saved_profile() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/set",
        "<title>Set</title><script>document.cookie='login=alice; max-age=3600; path=/';</script><p>signed in</p>".to_string(),
    );
    pages.insert(
        "/read",
        "<title>Read</title><p id=out>empty</p><script>document.getElementById('out').textContent='cookies='+(document.cookie||'none');</script>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    // Chat 50 keeps sign-ins (uses the saved profile on disk); chat 51 does not.
    h.server.set_keep_signins(50, true);
    h.ok_in(50, "browser_navigate", json!({"url": site.url("/set")}))
        .await;
    // Restart the browser completely to prove the cookie persists on disk for chat 50.
    h.server.shutdown().await;

    let seen_kept = h
        .ok_in(50, "browser_navigate", json!({"url": site.url("/read")}))
        .await;
    assert!(
        seen_kept.contains("cookies=login=alice"),
        "keep-sign-ins chat should keep its cookie after restart:\n{seen_kept}"
    );
    let seen_isolated = h
        .ok_in(51, "browser_navigate", json!({"url": site.url("/read")}))
        .await;
    assert!(
        seen_isolated.contains("cookies=none"),
        "ordinary chat must not see the saved profile's cookie:\n{seen_isolated}"
    );

    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_popup_stays_with_the_chat_that_opened_it() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/opener",
        "<title>Opener</title><button onclick=\"window.open('/popup')\">Open popup</button>"
            .to_string(),
    );
    pages.insert(
        "/popup",
        "<title>Popup</title><p>inside popup</p>".to_string(),
    );
    pages.insert(
        "/other",
        "<title>Other</title><p>chat 61 page</p>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    let snap = h
        .ok_in(60, "browser_navigate", json!({"url": site.url("/opener")}))
        .await;
    h.ok_in(61, "browser_navigate", json!({"url": site.url("/other")}))
        .await;
    let open = ref_of(&snap, "button \"Open popup\"");
    h.ok_in(60, "browser_click", json!({"ref": open})).await;

    // Wait for chat 60's popup to land on /popup.
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if h.server
            .active_url_for(60)
            .await
            .is_some_and(|u| u.ends_with("/popup"))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        h.server
            .active_url_for(60)
            .await
            .is_some_and(|u| u.ends_with("/popup")),
        "chat 60 should now be on /popup: {:?}",
        h.server.active_url_for(60).await
    );
    // Chat 61 stays on /other and sees none of chat 60's popup notes or tabs.
    let snap_61 = h.ok_in(61, "browser_snapshot", json!({})).await;
    assert!(snap_61.contains("chat 61 page"), "{snap_61}");
    assert!(!snap_61.contains("pop-up"), "{snap_61}");
    assert_eq!(h.server.tab_count_for(60).await, 2);
    assert_eq!(h.server.tab_count_for(61).await, 1);

    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hold_raised_in_one_chat_goes_to_that_chat() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/delayed",
        "<title>Delayed</title><form method=post action=/submit><input name=q value=x></form>\
         <script>setTimeout(() => document.forms[0].submit(), 1500)</script>"
            .to_string(),
    );
    pages.insert(
        "/quiet",
        "<title>Quiet</title><p>nothing here</p>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);

    // Chat 70 opens the page that will raise a held POST in 1.5s.
    h.ok_in(70, "browser_navigate", json!({"url": site.url("/delayed")}))
        .await;
    // Chat 71 runs a real navigation after chat 70, becoming the most recent caller.
    h.ok_in(71, "browser_navigate", json!({"url": site.url("/quiet")}))
        .await;

    eventually(|| !h.approver.seen().is_empty(), "chat 70's delayed POST").await;
    assert_eq!(
        *h.approver.chats.lock().unwrap(),
        vec![70],
        "hold must go to chat 70 (tab owner), not chat 71 (last caller)"
    );

    h.server.shutdown().await;
}

// ----- 0.6.0 E4.3: the address the browser really reached -------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_whose_real_address_is_private_is_not_read() {
    if !have_browser() {
        return;
    }
    let mut rebind_pages = HashMap::new();
    rebind_pages.insert(
        "/secret",
        "<title>Secret</title><p>TOP-SECRET-LAN-CONTENT</p>".to_string(),
    );
    // Rebind server's port is deliberately NOT in test_allowed_loopback_ports, so only
    // the E4.3 real-address check (remoteIPAddress = 127.0.0.1) can refuse it.
    let rebind = start_site(routes(rebind_pages)).await;

    let mut ok_pages = HashMap::new();
    ok_pages.insert("/", "<title>Safe</title><p>SAFE-PAGE-OK</p>".to_string());
    let ok_site = start_site(routes(ok_pages)).await;

    let h = harness_with(&[ok_site.port], Answer::Deny, ConnectionMode::Pipe, |c| {
        c.test_dns_overrides = vec![("rebind.test".into(), "93.184.216.34".parse().unwrap())];
        c.test_extra_args = vec!["--host-resolver-rules=MAP rebind.test 127.0.0.1".into()];
    });

    let rebind_url = format!("http://rebind.test:{}/secret", rebind.port);
    let (_, out) = h.run("browser_navigate", json!({"url": rebind_url})).await;
    let text = out.joined_text();
    assert!(out.is_error, "rebound page must be refused: {text}");
    assert!(
        text.contains(browser::REFUSED_ADDRESS),
        "expected REFUSED_ADDRESS message, got:\n{text}"
    );
    assert!(
        !text.contains("TOP-SECRET-LAN-CONTENT"),
        "secret content leaked:\n{text}"
    );

    // Every subsequent page tool on the refused tab returns REFUSED_ADDRESS too.
    match h
        .server
        .describe("browser_snapshot", &args(json!({})), &chat())
        .await
    {
        Described::Invalid(why) => assert_eq!(why, browser::REFUSED_ADDRESS),
        Described::Action(a) => panic!("expected refused snapshot, got action: {a:?}"),
    }

    // Navigating to an allowed page clears the mark so the tab works again.
    let ok_text = h
        .ok("browser_navigate", json!({"url": ok_site.url("/")}))
        .await;
    assert!(ok_text.contains("SAFE-PAGE-OK"), "{ok_text}");

    h.server.shutdown().await;
}

// ----- web components, fields and labels -------------------------------------------------

const COMPONENTS: &str = r#"<title>Parts</title><body style="margin:0">
<style>body > * { position: absolute; left: 10px; width: 200px; height: 30px }</style>
<x-button id="save" style="top:0">Save</x-button>
<x-closed id="closed" style="top:50px">Keep</x-closed>
<shop-button id="shop" role="button" style="top:100px"></shop-button>
<x-button id="order" style="top:150px">Place order</x-button>
<x-panel id="panel" aria-label="Panel" role="group" style="top:200px"></x-panel>
<x-button id="under" style="top:250px">Below</x-button>
<div style="top:250px;background:#eee">cover</div>
<x-wrap id="wrap" style="top:350px">Delete it</x-wrap>
<p id="log" style="top:300px;width:600px">log:</p>
<script>
const part = (name, mode, html) => customElements.define(name, class extends HTMLElement {
  constructor() { super(); this.attachShadow({mode}).innerHTML = html; }
});
const css = 'style="display:block;width:200px;height:30px;padding:0"';
part('x-button', 'open', `<button type="button" ${css}><b><slot></slot></b></button>`);
part('x-closed', 'closed', `<button type="button" ${css}><slot></slot></button>`);
part('shop-button', 'open', `<span ${css}>Pay now</span>`);
part('x-wrap', 'open', `<div role="group" aria-label="Wrap" ${css}><button type="button" ${css}><slot></slot></button></div>`);
part('x-panel', 'open', `<button type="button" ${css}>Delete account</button>`);
for (const id of ['save', 'closed', 'shop', 'order', 'panel', 'under', 'wrap']) {
  document.getElementById(id).addEventListener('click', () => { document.getElementById('log').textContent += ' ' + id; });
}
</script></body>"#;

/// `closest` and `contains` stop at a shadow root: a component's button was refused as
/// covered by its own label, and a click on its text was judged as plain text.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn buttons_of_web_components_are_clickable_and_judged_as_buttons() {
    if !have_browser() {
        return;
    }
    use policy::KeepAsking::{Destroy, Publish};
    let mut pages = HashMap::new();
    pages.insert("/", COMPONENTS.to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    for name in ["Save", "Keep"] {
        let r = ref_of(&snap, &format!("button \"{name}\""));
        let (action, out) = h.run("browser_click", json!({"ref": r})).await;
        assert_eq!(action.risk, policy::Risk::Normal, "{name}");
        assert!(
            action.summary.contains(name) || name == "Keep",
            "{}",
            action.summary
        );
        assert!(!out.is_error, "{name}: {}", out.joined_text());
    }
    let shop = ref_of(&snap, "button \"Pay now\"");
    let (action, out) = h.run("browser_click", json!({"ref": shop})).await;
    assert_eq!(action.risk, policy::Risk::AlwaysAsk, "{}", action.preview);
    assert_eq!(action.keep_asking, Some(Publish));
    assert!(!out.is_error, "{}", out.joined_text());

    // Clicks at a point: the hit is the text inside, the card is about the button.
    h.ok("browser_screenshot", json!({})).await;
    for (y, words, keep) in [
        (115, "button \"Pay now\"", Some(Publish)),
        (165, "button \"Place order\"", Some(Publish)),
        (215, "button \"Delete account\"", Some(Destroy)),
    ] {
        let a = h.describe("browser_click", json!({"x": 40, "y": y})).await;
        assert_eq!(a.risk, policy::Risk::AlwaysAsk, "{words}: {}", a.preview);
        assert_eq!(a.keep_asking, keep, "{words}: {}", a.preview);
        assert!(a.preview.contains(words), "{words}: {}", a.preview);
    }
    // The text's own reference (what browser_find lists) is judged as its button too.
    let found = h
        .ok("browser_find", json!({"query": "text Place order"}))
        .await;
    let text = ref_of(&found, "text \"Place order\"");
    let a = h.describe("browser_click", json!({"ref": text})).await;
    assert_eq!(a.keep_asking, Some(Publish), "{}", a.preview);

    // An element around a component's button is not that button: the click would press it
    // without its label having been judged.
    let found = h.ok("browser_find", json!({"query": "group panel"})).await;
    let panel = ref_of(&found, "group \"Panel\"");
    let found = h.ok("browser_find", json!({"query": "group wrap"})).await;
    let wrap = ref_of(&found, "group \"Wrap\"");
    for r in [panel, wrap] {
        let (action, out) = h.run("browser_click", json!({"ref": r})).await;
        assert_eq!(action.risk, policy::Risk::Normal, "{}", action.preview);
        assert!(out.is_error, "{}", out.joined_text());
    }
    // One that really is covered is still refused.
    let under = ref_of(&snap, "button \"Below\"");
    let (_, out) = h.run("browser_click", json!({"ref": under})).await;
    assert!(
        out.is_error && out.joined_text().contains("covers"),
        "{}",
        out.joined_text()
    );
    let text = h.ok("browser_read_text", json!({})).await;
    assert!(text.contains("log: save closed shop\n"), "{text}");
    h.server.shutdown().await;
}

const LABELS: &str = r#"<title>Words</title><body style="margin:0">
<style>
body > * { position: absolute; left: 10px; width: 200px; height: 30px }
.part { display: inline-block; margin-right: 8px }
#pseudo::before { content: "Delete" }
#long { font-size: 1px }
</style>
<button type="button" style="top:0" id="br">Place<br>order <x-icon></x-icon></button>
<button type="button" style="top:50px" id="parts"><span class="part">Buy</span><span class="part">it</span></button>
<button type="button" style="top:100px" id="aria" aria-label="Options one">Delete account</button>
<button type="button" style="top:150px" id="pseudo"> me</button>
<x-row style="top:200px" id="row" role="button" aria-label="Options two">Delete account</x-row>
<x-row style="top:250px" id="more" role="button" aria-label="Options three">More</x-row>
<x-row style="top:300px" id="tab" role="tab" aria-label="Tab four">Remove account</x-row>
<div style="top:350px" id="box" role="group" aria-label="Box five"><button type="button" style="width:200px;height:30px">Remove list</button></div>
<div style="top:400px" id="plain" role="group" aria-label="Box six"><button type="button" style="width:200px;height:30px">Show list</button></div>
<x-hush style="top:450px" id="hush" role="button" aria-label="Options seven"></x-hush>
<form style="top:500px" method="post" action="/submit"><input aria-label="Address"><button>Place<br>order <x-icon></x-icon></button></form>
<x-row style="left:300px;top:0" id="part" role="tab" aria-label="Tab eight"><span>Delete file</span></x-row>
<button type="button" style="left:300px;top:50px" id="long">Read all of this first: ${LONG} then delete account</button>
<button type="button" style="left:300px;top:100px" id="icon"><img width="20" height="20" alt="Delete"></button>
<button type="button" style="left:300px;top:150px" id="worded"><label>Delete all</label></button>
<p id="log" style="top:550px;width:600px">log:</p>
<script>
const part = (name, mode, html) => customElements.define(name, class extends HTMLElement {
  constructor() { super(); this.attachShadow({mode}).innerHTML = html; }
});
const css = 'style="display:block;width:200px;height:30px;padding:0"';
part('x-icon', 'open', '<svg width="10" height="10"></svg>');
part('x-row', 'open', `<button type="button" ${css}><b style="pointer-events:none"><slot></slot></b></button>`);
part('x-hush', 'closed', `<button type="button" ${css}>Erase, then remove</button>`);
for (const e of document.querySelectorAll('body > [id]')) {
  if (e.id !== 'log') e.addEventListener('click', () => { document.getElementById('log').textContent += ' ' + e.id; });
}
</script></body>"#;

/// The label a click is judged by holds everything the control really pressed says: a line
/// break or a gap between two words, what an `aria-label` hides, and the label of a button
/// inside the element that was named.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_click_is_judged_by_all_the_words_on_the_control_it_presses() {
    if !have_browser() {
        return;
    }
    use policy::KeepAsking::{Destroy, Publish};
    let mut pages = HashMap::new();
    pages.insert("/", LABELS.replace("${LONG}", &"words ".repeat(40)));
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let snap = h.ok("browser_snapshot", json!({"full": true})).await;
    h.ok("browser_screenshot", json!({})).await;

    let mut wrong = Vec::new();
    for (x, y, keep, words) in [
        (100, 15, Some(Publish), "Place order"),
        (100, 65, Some(Publish), "Buy it"),
        (100, 115, Some(Destroy), "Delete account"),
        (100, 165, Some(Destroy), "Delete me"),
        (100, 215, Some(Destroy), "Delete account"),
        (100, 315, Some(Destroy), "Remove account"),
        (100, 265, None, "More"),
        (100, 365, Some(Destroy), "Remove list"),
        (100, 415, None, "Show list"),
        (100, 465, Some(Destroy), "Erase, then remove"),
        (400, 15, Some(Destroy), "Delete file"),
        (400, 58, Some(Destroy), "Read all of this"),
        (400, 115, Some(Destroy), "Delete"),
        (400, 165, Some(Destroy), "Delete all"),
    ] {
        let a = h.describe("browser_click", json!({"x": x, "y": y})).await;
        let risk = if keep.is_some() {
            policy::Risk::AlwaysAsk
        } else {
            policy::Risk::Normal
        };
        if (a.keep_asking, a.risk) != (keep, risk) || !a.preview.contains(words) {
            wrong.push(format!(
                "{x},{y}: {:?} {:?} {}",
                a.keep_asking, a.risk, a.preview
            ));
        }
    }
    // The same controls by reference: the card is about what the click will press.
    for (name, keep, words) in [
        ("button \"Options one\"", Some(Destroy), "Delete account"),
        ("button \"Options two\"", Some(Destroy), "Delete account"),
        (
            "button \"Options seven\"",
            Some(Destroy),
            "Erase, then remove",
        ),
        ("button \"Options three\"", None, "Options three"),
        ("tab \"Tab four\"", Some(Destroy), "Remove account"),
    ] {
        let a = h
            .describe("browser_click", json!({"ref": ref_of(&snap, name)}))
            .await;
        if a.keep_asking != keep || !a.preview.contains(words) {
            wrong.push(format!("{name}: {:?} {}", a.keep_asking, a.preview));
        }
    }
    // Enter in the form presses its button.
    let address = ref_of(&snap, "textbox \"Address\"");
    let a = h
        .describe(
            "browser_type",
            json!({"ref": address, "text": "x", "submit": true}),
        )
        .await;
    if a.keep_asking != Some(Publish) {
        wrong.push(format!("Enter in the form: {:?}", a.keep_asking));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n---\n"));

    // An element that is no button itself says nothing about the button it holds: a click
    // that would press one that asks is refused, one that presses a harmless one is not.
    for (query, needle, refused) in [
        ("box five", "\"Box five\"", true),
        ("tab eight", "\"Tab eight\"", true),
        ("box six", "\"Box six\"", false),
        ("options three", "\"Options three\"", false),
    ] {
        let found = h.ok("browser_find", json!({"query": query})).await;
        let r = ref_of(&found, needle);
        let (action, out) = h.run("browser_click", json!({"ref": r})).await;
        assert_eq!(action.risk, policy::Risk::Normal, "{}", action.preview);
        let text = out.joined_text();
        assert_eq!(out.is_error, refused, "{needle}: {text}");
        assert!(!refused || text.contains("presses the button"), "{text}");
    }
    let text = h.ok("browser_read_text", json!({})).await;
    assert!(text.contains("log: plain more\n"), "{text}");
    h.server.shutdown().await;
}

const CLOSED: &str = r#"<title>Closed</title><body style="margin:0">
<style>body > * { position: absolute; left: 10px; width: 200px; height: 30px }</style>
<x-closed id="order" style="top:0">Place order</x-closed>
<x-closed id="nested" style="top:50px"><span>Delete</span></x-closed>
<x-outer id="outer" style="top:100px">Remove it</x-outer>
<button type="button" id="label" style="top:150px"><x-words></x-words></button>
<x-closed id="keep" style="top:200px">Keep</x-closed>
<x-plain id="plain" style="top:250px">Delete nothing</x-plain>
<p id="log" style="top:300px;width:600px">log:</p>
<script>
const part = (name, html) => customElements.define(name, class extends HTMLElement {
  constructor() { super(); this.attachShadow({mode: 'closed'}).innerHTML = html; }
});
const css = 'style="display:block;width:200px;height:30px;padding:0"';
part('x-closed', `<button type="button" ${css}><b><slot></slot></b></button>`);
part('x-outer', `<x-closed ${css}><i><slot></slot></i></x-closed>`);
part('x-words', '<b>Pay now</b>');
part('x-plain', '<p style="margin:0"><slot></slot></p>');
for (const e of document.querySelectorAll('body > [id]')) {
  if (e.id !== 'log') e.addEventListener('click', () => { document.getElementById('log').textContent += ' ' + e.id; });
}
</script></body>"#;

/// Scripts cannot look into a closed shadow root, but a click goes through it: its button is
/// what a click on the component's text presses, and what Enter presses once it has the focus.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn buttons_inside_closed_shadow_roots_are_judged() {
    if !have_browser() {
        return;
    }
    use policy::KeepAsking::{Destroy, Publish};
    let mut pages = HashMap::new();
    pages.insert("/", CLOSED.to_string());
    pages.insert(
        "/framed",
        "<title>Framed</title><iframe src=\"/\" width=700 height=500></iframe>".to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    h.ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    h.ok("browser_screenshot", json!({})).await;
    let mut wrong = Vec::new();
    for (y, keep, words) in [
        (15, Some(Publish), "button \"Place order\""),
        (65, Some(Destroy), "button \"Delete\""),
        (115, Some(Destroy), "button \"Remove it\""),
        (165, Some(Publish), "button \"Pay now\""),
        (215, None, "button \"Keep\""),
        (265, None, "element \"Delete nothing\""),
    ] {
        let a = h.describe("browser_click", json!({"x": 100, "y": y})).await;
        // The middle of the text, where the hit is the element around the component's text.
        let b = h.describe("browser_click", json!({"x": 110, "y": y})).await;
        for a in [a, b] {
            if a.keep_asking != keep || !a.preview.contains(words) {
                wrong.push(format!("{y}: {:?} {}", a.keep_asking, a.preview));
            }
        }
    }
    for (query, needle, keep) in [
        ("text Place order", "text \"Place order\"", Some(Publish)),
        ("text Delete", "text \"Delete\"", Some(Destroy)),
        ("text Remove it", "text \"Remove it\"", Some(Destroy)),
        ("text Keep", "text \"Keep\"", None),
    ] {
        let found = h.ok("browser_find", json!({"query": query})).await;
        let r = ref_of(&found, needle);
        let (a, out) = h.run("browser_click", json!({"ref": r})).await;
        if a.keep_asking != keep {
            wrong.push(format!("{needle}: {:?} {}", a.keep_asking, a.preview));
        }
        assert!(!out.is_error, "{needle}: {}", out.joined_text());
        // The click left the focus on the button, which Enter and Space press.
        for key in ["Enter", "Space"] {
            let a = h.describe("browser_press_key", json!({"key": key})).await;
            if a.keep_asking != keep {
                wrong.push(format!(
                    "{key} after {needle}: {:?} {}",
                    a.keep_asking, a.preview
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n---\n"));
    let text = h.ok("browser_read_text", json!({})).await;
    assert!(text.contains("log: order nested outer keep\n"), "{text}");

    // The same inside a frame of the page.
    h.ok("browser_navigate", json!({"url": site.url("/framed")}))
        .await;
    let found = h.ok("browser_find", json!({"query": "text Delete"})).await;
    let r = ref_of(&found, "text \"Delete\"");
    let (a, out) = h.run("browser_click", json!({"ref": r})).await;
    assert_eq!(a.keep_asking, Some(Destroy), "{}", a.preview);
    assert!(!out.is_error, "{}", out.joined_text());
    let a = h
        .describe("browser_press_key", json!({"key": "Enter"}))
        .await;
    assert_eq!(a.risk, policy::Risk::AlwaysAsk, "{}", a.preview);
    assert!(a.keep_asking.is_some(), "{}", a.preview);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn labels_never_show_what_a_field_holds_and_aria_disabled_still_asks() {
    if !have_browser() {
        return;
    }
    use policy::KeepAsking::Publish;
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        r#"<title>Labels</title>
        <input type="password" name="pw" value="hunter2">
        <label>Town <input id="town" value="Springfield"></label>
        <button aria-disabled="true">Place order</button>
        <button disabled>Buy now</button>
        <form method="post" action="/submit"><button aria-disabled="true">Go</button></form>
        <input type="button" value="Pay now">
        <svg width="100" height="40"><a href="/region/3"><text x="5" y="20">Region three</text></a></svg>"#
            .to_string(),
    );
    pages.insert("/region/3", "<title>R3</title><h1>third</h1>".to_string());
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let password = snap
        .lines()
        .find(|l| l.contains("textbox") && !l.contains("Town"))
        .unwrap();
    let password = ref_of(password, "textbox");
    let (action, out) = h.run("browser_click", json!({"ref": password})).await;
    for text in [&action.summary, &action.preview, &out.joined_text()] {
        assert!(!text.contains("hunter2"), "{text}");
    }
    assert!(
        action.summary.contains("field \"pw\""),
        "{}",
        action.summary
    );
    let town = ref_of(&snap, "textbox \"Town\"");
    let typed = h
        .ok(
            "browser_type",
            json!({"ref": town, "text": " North", "clear": false}),
        )
        .await;
    assert!(typed.contains("the field \"Town\""), "{typed}");
    // Without `clear`, the text comes after what the field held.
    let after = h.ok("browser_snapshot", json!({})).await;
    assert!(after.contains("[value=\"Springfield North\"]"), "{after}");

    // `aria-disabled` is only a word: the click works, so it is judged.
    let order = ref_of(&snap, "button \"Place order\"");
    let a = h.describe("browser_click", json!({"ref": order})).await;
    assert_eq!(
        (a.risk, a.keep_asking),
        (policy::Risk::AlwaysAsk, Some(Publish))
    );
    let go = ref_of(&snap, "button \"Go\"");
    let a = h.describe("browser_click", json!({"ref": go})).await;
    assert_eq!(a.risk, policy::Risk::AlwaysAsk);
    let pay = ref_of(&snap, "button \"Pay now\"");
    let a = h.describe("browser_click", json!({"ref": pay})).await;
    assert_eq!(
        a.keep_asking,
        Some(Publish),
        "a button's value is its label"
    );
    // A control the browser itself disabled does nothing.
    if let Some(line) = snap
        .lines()
        .find(|l| l.contains("Buy now") && l.contains("[ref="))
    {
        let a = h
            .describe("browser_click", json!({"ref": ref_of(line, "Buy now")}))
            .await;
        assert_eq!(a.keep_asking, None);
    }

    // An SVG link's address is an object in the page.
    let region = ref_of(&snap, "link \"Region three\"");
    let (action, out) = h.run("browser_click", json!({"ref": region})).await;
    assert!(
        action.preview.contains(&site.url("/region/3")),
        "{}",
        action.preview
    );
    assert!(out.joined_text().contains("third"), "{}", out.joined_text());
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dates_lists_and_appended_text_reach_the_page() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        r#"<title>Booking</title>
        <input type="date" id="d" aria-label="Day" value="2026-01-01"><input type="time" id="t" aria-label="Hour">
        <input type="month" id="m" aria-label="Month"><input type="week" id="w" aria-label="Week">
        <input type="datetime-local" id="l" aria-label="Both"><input type="date" id="r" aria-label="Fixed" readonly>
        <select id="s" aria-label="Ship"><option value="">Choose</option><option value="">Other</option></select>
        <input type="email" id="e" aria-label="Mail" value="ada@a"><textarea id="a" aria-label="Notes">one</textarea>
        <div id="c" contenteditable="true" aria-label="Chat">two</div>
        <pre id="out">none</pre>
        <script>
        let events = 0;
        const show = () => { events++; document.getElementById('out').textContent = 'now=' + [...'dtmwlsea'].map(i => { const e = document.getElementById(i); return i === 's' ? e.selectedIndex : e.value; }).join('|') + '|' + document.getElementById('c').textContent; };
        addEventListener('input', show); addEventListener('change', show);
        </script>"#
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    // By role as well where the name is a part of another line.
    let find = |name: &str| ref_of(&snap, &format!(" \"{name}\""));
    let filled = h
        .ok(
            "browser_fill_form",
            json!({"fields": [
                {"ref": find("Day"), "value": "2027-01-15"},
                {"ref": find("Hour"), "value": "14:30"},
                {"ref": find("Month"), "value": "2027-02"},
                {"ref": find("Week"), "value": "2027-W03"},
                {"ref": find("Both"), "value": "2027-01-15T09:05"},
                {"ref": find("Ship"), "value": "Other"},
            ]}),
        )
        .await;
    assert!(filled.contains("Filled 6 field(s)"), "{filled}");
    for (name, text) in [("Mail", ".example"), ("Notes", " more"), ("Chat", " three")] {
        h.ok(
            "browser_type",
            json!({"ref": find(name), "text": text, "clear": false}),
        )
        .await;
    }
    let text = h.ok("browser_read_text", json!({})).await;
    assert!(
        text.contains("now=2027-01-15|14:30|2027-02|2027-W03|2027-01-15T09:05|1|ada@a.example|one more|two three"),
        "{text}"
    );

    // A value the field does not take is an error, and what it held stays.
    let (_, out) = h
        .run(
            "browser_type",
            json!({"ref": find("Day"), "text": "15/01/2027"}),
        )
        .await;
    assert!(
        out.is_error && out.joined_text().contains("YYYY-MM-DD"),
        "{}",
        out.joined_text()
    );
    let (_, out) = h
        .run(
            "browser_type",
            json!({"ref": find("Fixed"), "text": "2027-01-15"}),
        )
        .await;
    assert!(out.is_error, "{}", out.joined_text());
    h.ok("browser_type", json!({"ref": find("Hour"), "text": ""}))
        .await;
    let text = h.ok("browser_read_text", json!({})).await;
    assert!(text.contains("now=2027-01-15||2027-02|"), "{text}");
    h.server.shutdown().await;
}

/// The press goes to the box drawn beside the hidden input, so the input itself never sees a
/// `mousedown`: the click was repeated, which unticked it, and reported as failed.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_styled_checkbox_in_a_cross_site_frame_is_clicked_once() {
    if !have_browser() {
        return;
    }
    let mut b_pages = HashMap::new();
    b_pages.insert(
        "/frame",
        r#"<title>Inner</title><body style="margin:0">
        <label style="position:absolute;left:10px;top:10px"><input type="checkbox" aria-label="Agree" style="opacity:0;position:absolute;left:0;top:0;width:30px;height:30px;margin:0"><span style="position:relative;display:block;width:30px;height:30px;background:#ccc"></span></label>
        <p id="n" style="position:absolute;top:60px">changes:</p>
        <script>document.querySelector('input').addEventListener('change', (e) => { document.getElementById('n').textContent += ' ' + e.target.checked; });</script></body>"#
            .to_string(),
    );
    let b = start_site(routes(b_pages)).await;
    let mut a_pages = HashMap::new();
    let extra = "<iframe srcdoc=\"x\" style=\"width:20px;height:20px\"></iframe>".repeat(11);
    a_pages.insert(
        "/",
        format!(
            "<title>Outer</title><iframe src=\"http://frame.test:{}/frame\" style=\"width:300px;height:200px;border:0\"></iframe>",
            b.port
        ),
    );
    a_pages.insert("/many", format!("<title>Many</title>{extra}"));
    let a = start_site(routes(a_pages)).await;
    let h = harness_with(
        &[a.port, b.port],
        Answer::Deny,
        ConnectionMode::Pipe,
        cross_site,
    );
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    assert_eq!(h.server.frame_sessions().await, 1, "{snap}");
    assert!(!snap.contains("were not read"), "{snap}");
    let agree = ref_of(&snap, "checkbox \"Agree\"");
    h.ok(
        "browser_fill_form",
        json!({"fields": [{"ref": agree, "value": "true"}]}),
    )
    .await;
    let snap = h.ok("browser_snapshot", json!({"full": true})).await;
    assert!(snap.contains("changes: true\""), "{snap}");

    // Frames past the first ten are not read; both tools say so.
    let snap = h
        .ok("browser_navigate", json!({"url": a.url("/many")}))
        .await;
    assert!(
        snap.contains("[1 more embedded frame(s) on this page were not read"),
        "{snap}"
    );
    let found = h.ok("browser_find", json!({"query": "missing"})).await;
    assert!(
        found.contains("Nothing on") && found.contains("[1 more embedded frame(s)"),
        "{found}"
    );
    h.server.shutdown().await;
}

/// Pages the browser may keep when it leaves them (its back/forward cache).
fn keepable(pages: Handler) -> Handler {
    Arc::new(move |method, path, body| {
        let mut r = pages(method, path, body);
        r.headers.push(("Cache-Control".into(), "no-cache".into()));
        r
    })
}

/// The first snapshot of the page that shows `what`.
async fn snapshot_with(h: &Harness, what: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        let snap = h.ok("browser_snapshot", json!({})).await;
        if snap.contains(what) {
            return snap;
        }
        assert!(Instant::now() < deadline, "no {what:?} in:\n{snap}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fill_that_stops_halfway_still_counts_as_typing_and_says_what_it_filled() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        r#"<title>Steps</title>
        <input aria-label="First"><input aria-label="Second">
        <select aria-label="Country"><option>Norway</option></select>
        <button type=button>Next</button>"#
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let next = json!({"ref": ref_of(&snap, "button \"Next\"")});
    let action = h.describe("browser_click", next.clone()).await;
    assert_eq!(action.risk, policy::Risk::Normal, "nothing was typed yet");

    let (first, second) = (ref_of(&snap, "\"First\""), ref_of(&snap, "\"Second\""));
    let country = ref_of(&snap, "\"Country\"");
    let (_, out) = h
        .run(
            "browser_fill_form",
            json!({"fields": [
                {"ref": first, "value": "Ada"},
                {"ref": second, "value": "Lovelace"},
                {"ref": country, "value": "Atlantis"},
            ]}),
        )
        .await;
    let text = out.joined_text();
    assert!(out.is_error && text.contains("no option"), "{text}");
    assert!(
        text.contains(&format!("{first}: typed 3")) && text.contains(&format!("{second}: typed 8")),
        "the fields that were filled are named:\n{text}"
    );
    // D8: the page holds what the agent typed, so a button asks.
    let action = h.describe("browser_click", next).await;
    assert_eq!(action.risk, policy::Risk::AlwaysAsk, "{}", action.preview);
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fill_reports_what_a_checkbox_or_radio_really_became() {
    if !have_browser() {
        return;
    }
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        r#"<title>Boxes</title>
        <input type=radio name=size aria-label="Small" checked>
        <input type=radio name=size aria-label="Large">
        <input aria-label="Name">
        <input type=checkbox aria-label="News" checked>
        <input type=checkbox aria-label="Stubborn" onclick="event.preventDefault()">"#
            .to_string(),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    let r = |name: &str| ref_of(&snap, &format!("\"{name}\""));
    let one = |name: &str, value: &str| json!({"fields": [{"ref": r(name), "value": value}]});

    let (_, out) = h.run("browser_fill_form", one("Small", "false")).await;
    let text = out.joined_text();
    assert!(out.is_error && text.contains("radio button"), "{text}");
    // The whole state of the form in one call: choosing Large is what clears Small.
    let whole = |small: &str, large: &str, name: &str| {
        json!({"fields": [
            {"ref": r("Small"), "value": small},
            {"ref": r("Large"), "value": large},
            {"ref": r("Name"), "value": name},
        ]})
    };
    let text = h
        .ok("browser_fill_form", whole("false", "true", "Ada"))
        .await;
    for line in [
        format!("{}: unchecked", r("Small")),
        format!("{}: checked", r("Large")),
        format!("{}: typed 3", r("Name")),
    ] {
        assert!(text.contains(&line), "{line} in {text}");
    }
    // None of the group is asked for: the others are filled, and the call says what is left.
    let (_, out) = h
        .run("browser_fill_form", whole("false", "false", "Grace"))
        .await;
    let text = out.joined_text();
    assert!(
        out.is_error
            && text.contains(&format!("{} is a radio button", r("Large")))
            && text.contains(&format!("{}: unchecked", r("Small")))
            && text.contains(&format!("{}: typed 5", r("Name"))),
        "{text}"
    );
    let text = h.ok("browser_fill_form", one("Large", "true")).await;
    assert!(text.contains(&format!("{}: checked", r("Large"))), "{text}");
    let text = h.ok("browser_fill_form", one("Small", "false")).await;
    assert!(
        text.contains(&format!("{}: unchecked", r("Small"))),
        "{text}"
    );
    let text = h.ok("browser_fill_form", one("News", "false")).await;
    assert!(
        text.contains(&format!("{}: unchecked", r("News"))),
        "{text}"
    );
    let text = h.ok("browser_fill_form", one("Stubborn", "true")).await;
    assert!(text.contains("still unchecked"), "{text}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn frames_of_a_page_that_was_left_do_not_hide_those_of_the_next_one() {
    if !have_browser() {
        return;
    }
    let mut b_pages = HashMap::new();
    b_pages.insert("/ad", "<button>Advert</button>".to_string());
    b_pages.insert("/pay", "<input aria-label=\"Card number\">".to_string());
    let b = start_site(keepable(routes(b_pages))).await;
    let other = format!("http://frame.test:{}", b.port);
    let small = |src: &str| format!("<iframe src=\"{src}\" width=60 height=40></iframe>");
    let mut pages = HashMap::new();
    pages.insert("/teaser", "<button>Teaser</button>".to_string());
    pages.insert(
        "/news",
        format!(
            "<title>News</title><h1>News</h1>{}{}",
            small(&format!("{other}/ad")),
            small("/teaser").repeat(11)
        ),
    );
    pages.insert(
        "/shop",
        format!(
            "<title>Shop</title><h1>Shop</h1><iframe src=\"{other}/pay\" width=300 height=100></iframe>"
        ),
    );
    let a = start_site(keepable(routes(pages))).await;
    let h = harness_with(
        &[a.port, b.port],
        Answer::Deny,
        ConnectionMode::Pipe,
        cross_site,
    );
    let news = a.url("/news");
    let snap = h.ok("browser_navigate", json!({"url": news})).await;
    assert!(snap.contains("button \"Advert\""), "{snap}");
    assert!(snap.contains("button \"Teaser\""), "{snap}");
    assert!(snap.contains("more embedded frame(s)"), "{snap}");

    h.ok("browser_navigate", json!({"url": a.url("/shop")}))
        .await;
    let found = h.ok("browser_find", json!({"query": "card number"})).await;
    assert!(found.contains("textbox \"Card number\""), "{found}");
    let snap = h.ok("browser_snapshot", json!({"full": true})).await;
    assert!(
        !snap.contains("not shown") && !snap.contains("more embedded frame(s)"),
        "{snap}"
    );
    assert_eq!(snap.matches("- iframe").count(), 1, "{snap}");

    // Chrome keeps the page it left and brings it back with its frames, without
    // announcing them again.
    let snap = h.ok("browser_back", json!({})).await;
    assert!(snap.contains("heading \"News\""), "{snap}");
    assert!(snap.contains("button \"Teaser\""), "{snap}");
    let snap = snapshot_with(&h, "button \"Advert\"").await;
    assert!(!snap.contains("Card number"), "{snap}");
    let loads = a
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.starts_with("GET /news"))
        .count();
    assert_eq!(loads, 1, "the page was brought back, not loaded again");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_crashed_cross_site_frame_leaves_the_page_usable() {
    if !have_browser() {
        return;
    }
    let mut b_pages = HashMap::new();
    b_pages.insert("/ad", "<button>Advert</button>".to_string());
    let b = start_site(routes(b_pages)).await;
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        format!(
            "<title>Form</title><input aria-label=\"Name\"><iframe src=\"http://frame.test:{}/ad\"></iframe>",
            b.port
        ),
    );
    let a = start_site(routes(pages)).await;
    let h = harness_with(
        &[a.port, b.port],
        Answer::Deny,
        ConnectionMode::Pipe,
        cross_site,
    );
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    let advert = ref_of(&snap, "button \"Advert\"");
    let name = ref_of(&snap, "textbox \"Name\"");
    h.ok("browser_type", json!({"ref": name, "text": "Ada"}))
        .await;
    h.server.crash_frames().await;
    let snap = snapshot_with(&h, "the frame crashed").await;
    assert!(
        snap.contains("[value=\"Ada\"]"),
        "what was typed is still there:\n{snap}"
    );
    // A reference into the dead frame is refused at once.
    let asked = Instant::now();
    match h
        .server
        .describe("browser_click", &args(json!({"ref": advert})), &chat())
        .await
    {
        Described::Invalid(why) => assert!(why.contains("crashed"), "{why}"),
        Described::Action(_) => panic!("a dead frame cannot be clicked"),
    }
    assert!(asked.elapsed() < Duration::from_secs(5));
    let snap = h.ok("browser_navigate", json!({"url": a.url("/")})).await;
    assert!(snap.contains("button \"Advert\""), "{snap}");
    h.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn deeply_nested_and_equally_labelled_buttons_are_all_there() {
    if !have_browser() {
        return;
    }
    let deep =
        |n: usize, inner: &str| format!("{}{inner}{}", "<div>".repeat(n), "</div>".repeat(n));
    let mut pages = HashMap::new();
    pages.insert(
        "/",
        format!(
            "<title>Rows</title>{}{}<table>{}</table>",
            deep(90, "<button>Wrapped</button>"),
            deep(480, "<button>Very wrapped</button>"),
            "<tr><td>Row</td><td><a href=\"/x\">Delete</a></td></tr>".repeat(3)
        ),
    );
    let site = start_site(routes(pages)).await;
    let h = harness(&[site.port], Answer::Deny, ConnectionMode::Pipe);
    let snap = h
        .ok("browser_navigate", json!({"url": site.url("/")}))
        .await;
    assert!(snap.contains("button \"Wrapped\""), "{snap}");
    assert!(snap.contains("button \"Very wrapped\""), "{snap}");
    assert!(!snap.contains("deeply nested"), "{snap}");
    let found = h.ok("browser_find", json!({"query": "delete"})).await;
    assert_eq!(found.matches("link \"Delete\"").count(), 3, "{found}");
    h.server.shutdown().await;
}
