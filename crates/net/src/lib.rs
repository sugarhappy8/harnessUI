//! The one door for everything the app sends to another computer (ARCHITECTURE.md 13.6;
//! design: docs/dev/0.5.0/added/network-safety.md, 2.3).
//!
//! The app's web clients are made here (0.5.0 E6.2 moves them, E6.3 checks that none is made
//! elsewhere): [`client`] for requests made for a [`Reason`] from the fixed list of 13.6, or
//! [`loopback`] for the engines and servers on this computer. A [`NetClient`] notes each
//! contact with another computer in a list kept in memory ([`contacts`]): when, why, and the
//! scheme, host and port. Never the user name, password, path, query, fragment, headers or
//! body, which can hold keys. The list keeps the last 500 rows, is never written to disk and
//! is gone when the app quits (E6-D2, safe default).
//!
//! - **What is noted.** Every request, and every redirect hop that is followed, whose host
//!   [`place`] does not call this computer. A note is written before the request is sent, so
//!   a try that fails is listed too.
//! - **A loopback client** reaches nothing but this computer. It uses no proxy and follows no
//!   redirect whatever it is told, asks no name server for `localhost`, and refuses any other
//!   address before a connection is tried: the request fails with an error whose
//!   `is_builder()` is true.
//! - **Nothing else changes.** A builder sets only what its caller asks for: no header and no
//!   user agent of its own. The system proxy stays on unless [`NetBuilder::no_proxy`] is
//!   called, and without [`NetBuilder::redirect`] reqwest's default rule applies (follow up to
//!   10 hops).

#![forbid(unsafe_code)]

use std::collections::VecDeque;
use std::fmt;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hyper_util::client::proxy::matcher::Matcher;
use reqwest::dns::Resolve;
use reqwest::header::HeaderValue;
use reqwest::{Method, Request, RequestBuilder, Response, StatusCode};
use url::{Host, Url};

// ===== Reasons =====

/// Defines [`Reason`] from one list, so that [`Reason::ALL`], [`Reason::as_str`] and
/// [`Reason::table_name`] can never miss a reason.
macro_rules! reasons {
    ($($(#[$doc:meta])* $variant:ident => $row:literal,)+) => {
        /// Why a request leaves this computer: one for each row of the table in
        /// ARCHITECTURE.md 13.6, in its order. A test reads the table and fails when a row has
        /// no reason or a reason has no row.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Reason {
            $($(#[$doc])* $variant,)+
        }

        impl Reason {
            /// Every reason, in the order of the table.
            pub const ALL: &'static [Reason] = &[$(Reason::$variant,)+];

            /// The reason's id, the name of its variant (`"ModelSearchAndDownload"`): the key
            /// the contacts page looks its words up by.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Reason::$variant => stringify!($variant),)+
                }
            }

            /// The name of the reason's row in ARCHITECTURE.md 13.6, without the version in
            /// brackets that some rows carry.
            #[must_use]
            pub const fn table_name(self) -> &'static str {
                match self {
                    $(Reason::$variant => $row,)+
                }
            }
        }
    };
}

reasons! {
    /// Searching Hugging Face for a model, reading a repository's listing or a file's
    /// header, and downloading a model.
    ModelSearchAndDownload => "Model search and download",
    /// Downloading a graphics card engine (ROCm or CUDA) in Settings.
    BackendDownload => "Backend download",
    /// Refreshing the model list from this repository's GitHub releases.
    CatalogRefresh => "Catalog refresh",
    /// The update check and the update download. The updater plugin has a client of its
    /// own: [`note_outside`] is for its requests.
    UpdateCheck => "Update check",
    /// A chat with a model at an address the person added, or a cloud company.
    RemoteEndpoint => "Remote endpoint",
    /// An MCP server the person added by its URL.
    RemoteMcpServer => "Remote MCP server",
    /// Looking for Ollama or LM Studio. It goes to 127.0.0.1, so it is never noted; the
    /// reason exists to match its row.
    LocalEndpointProbe => "Local endpoint probe",
    /// A web search the person allowed.
    WebSearch => "Web search",
    /// Reading the page of a search result or a library's documentation, through the
    /// guarded fetcher.
    ReadingSources => "Reading sources",
    /// Studio with a cloud endpoint.
    Studio => "Studio",
    /// Studio getting a model, a LoRA or its engine for this computer.
    StudioOnThisComputer => "Studio on this computer",
    /// Voice getting a voice model.
    Voice => "Voice",
    /// Getting the speech model for speaking instead of typing.
    SpeechModel => "Speaking instead of typing",
    /// Downloading rea, Node.js and a decompiler in Settings → Reverse engineering.
    ReverseEngineeringDownload => "Reverse-engineering download",
    /// Downloading the agent's own browser (Chrome for Testing) in Settings → Browser.
    AgentBrowserDownload => "Agent browser download",
    /// Pairing and chatting with the owner's own paired computers on the same local network.
    MyComputers => "My computers",
    /// Relaying encrypted QUIC packets between paired computers away from home when Use from anywhere is switched on.
    MyComputersRelay => "My computers relay",
    /// Signing in to a hosted MCP server using OAuth 2.1 (0.7.0 C19).
    McpSignIn => "MCP sign-in",
}

// ===== Where an address leads =====

/// Where a server is, as far as its address says: the agent's rule, the one rule for "this
/// computer" everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// This computer: `localhost` in any case, 127.0.0.0/8 and 0.0.0.0, `::1` and `::`, and
    /// the IPv4-mapped forms of those.
    ThisComputer,
    /// The local network: private (10/8, 172.16/12, 192.168/16), shared (100.64.0.0/10) and
    /// link-local IP addresses, and IPv6 unique-local and link-local addresses.
    LocalNetwork,
    /// Anywhere else, every host name but `localhost` included. What is sent there leaves
    /// this computer and the local network, or may.
    Internet,
}

/// Where the server of `url` is. A URL without a host counts as the internet, so it is never
/// treated as safer than it is. `localhost.` is the internet too: written with the final dot,
/// the system asks a name server for it instead of reading the hosts file.
#[must_use]
pub fn place(url: &Url) -> Place {
    match url.host() {
        Some(Host::Domain(domain)) => domain_place(domain),
        Some(Host::Ipv4(ip)) => ipv4_place(ip),
        Some(Host::Ipv6(ip)) => ipv6_place(ip),
        None => Place::Internet,
    }
}

/// Only `localhost` is known without asking a name server (the hosts file answers it). Any
/// other name, `.local`, `.lan` and one-word names included, can lead to the internet: a
/// search domain, a misconfigured or hostile name server, or DNS rebinding decide.
fn domain_place(domain: &str) -> Place {
    if domain.eq_ignore_ascii_case("localhost") {
        Place::ThisComputer
    } else {
        Place::Internet
    }
}

fn ipv4_place(ip: Ipv4Addr) -> Place {
    let [a, b, ..] = ip.octets();
    if ip.is_loopback() || ip.is_unspecified() {
        Place::ThisComputer
    } else if ip.is_private() || ip.is_link_local() || (a == 100 && (b & 0xc0) == 64) {
        Place::LocalNetwork
    } else {
        Place::Internet
    }
}

fn ipv6_place(ip: Ipv6Addr) -> Place {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return ipv4_place(v4);
    }
    let first = ip.segments()[0];
    if ip.is_loopback() || ip.is_unspecified() {
        Place::ThisComputer
    } else if (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80 {
        Place::LocalNetwork
    } else {
        Place::Internet
    }
}

// ===== The contact list =====

/// One row of the contact list: a contact with another computer, or several alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// When it was last noted, in milliseconds since 1970-01-01 UTC.
    pub at_ms: i64,
    /// Why it was made.
    pub reason: Reason,
    /// `http` or `https`.
    pub scheme: String,
    /// The host as the URL writes it: a name in lower case (punycode for other scripts), an
    /// IPv4 address, or an IPv6 address in brackets. At most 255 bytes are kept.
    pub host: String,
    /// The port, the scheme's own when the URL names none.
    pub port: u16,
    /// How many contacts this row stands for.
    pub count: u32,
}

/// How many rows the list keeps; the oldest goes first.
const RING_SIZE: usize = 500;
/// A note joins a row among this many newest rows...
const JOIN_AMONG: usize = 20;
/// ...noted at most this long before (in either direction, should the clock move).
const JOIN_WITHIN_MS: u64 = 60_000;
/// The most of a host a row keeps. A DNS name is at most 253 bytes, so only a host no name
/// server answers is ever cut; it bounds what a hostile redirect could make the list hold.
const MAX_HOST_BYTES: usize = 255;

/// A contact list. The app has one ([`contacts`]); a test makes its own, so that tests that
/// run at the same time do not share one.
#[doc(hidden)]
#[derive(Debug, Default)]
pub struct ContactLog {
    ring: Mutex<VecDeque<Contact>>,
}

impl ContactLog {
    /// An empty list.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            ring: Mutex::new(VecDeque::new()),
        }
    }

    /// The rows, newest first.
    #[must_use]
    pub fn contacts(&self) -> Vec<Contact> {
        self.lock().iter().rev().cloned().collect()
    }

    /// The list, even after a panic elsewhere while it was held: a note must never fail a
    /// request.
    fn lock(&self) -> MutexGuard<'_, VecDeque<Contact>> {
        self.ring.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes a contact with `url`'s server for `reason`, now.
    fn note(&self, reason: Reason, url: &Url) {
        self.note_at(reason, url, now_ms());
    }

    /// Notes a contact with `url`'s server for `reason` at `at_ms`: nothing for a URL that is
    /// not http or https (reqwest refuses those before connecting), has no host, or leads to
    /// this computer; otherwise only its scheme, host and port.
    fn note_at(&self, reason: Reason, url: &Url, at_ms: i64) {
        let scheme = url.scheme();
        if scheme != "http" && scheme != "https" {
            return;
        }
        let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
            return;
        };
        if place(url) == Place::ThisComputer {
            return;
        }
        let host = kept_host(host);
        tracing::debug!(
            reason = reason.as_str(),
            host = %host,
            "a contact with another computer"
        );
        let mut ring = self.lock();
        let newest = ring.len().saturating_sub(JOIN_AMONG);
        let joins = (newest..ring.len()).rev().find(|&index| {
            let row = &ring[index];
            row.reason == reason
                && row.port == port
                && row.scheme == scheme
                && row.host == host
                && row.at_ms.abs_diff(at_ms) <= JOIN_WITHIN_MS
        });
        let row = match joins.and_then(|index| ring.remove(index)) {
            Some(row) => Contact {
                at_ms: row.at_ms.max(at_ms),
                count: row.count.saturating_add(1),
                ..row
            },
            None => Contact {
                at_ms,
                reason,
                scheme: scheme.to_owned(),
                host,
                port,
                count: 1,
            },
        };
        // The newest row is last, so the list stays newest first by time.
        ring.push_back(row);
        while ring.len() > RING_SIZE {
            ring.pop_front();
        }
    }
}

/// The app's own contact list.
static CONTACTS: LazyLock<Arc<ContactLog>> = LazyLock::new(Arc::default);

/// Every contact with another computer since the app started, newest first: the last 500
/// rows, kept in memory only.
#[must_use]
pub fn contacts() -> Vec<Contact> {
    CONTACTS.contacts()
}

/// Notes a contact made by a client the app does not own (the updater plugin's).
pub fn note_outside(reason: Reason, url: &Url) {
    CONTACTS.note(reason, url);
}

/// [`note_outside`] into a list of the test's own.
#[doc(hidden)]
pub fn note_outside_to(log: &ContactLog, reason: Reason, url: &Url) {
    log.note(reason, url);
}

/// Milliseconds since 1970-01-01 UTC (0 for a clock set before then).
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

/// `host`, cut to [`MAX_HOST_BYTES`] with a mark when it is longer.
fn kept_host(host: &str) -> String {
    if host.len() <= MAX_HOST_BYTES {
        return host.to_owned();
    }
    let mut end = MAX_HOST_BYTES;
    while !host.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &host[..end])
}

// ===== Redirects =====

/// Which redirects a client follows. Followed hops are noted; a hop that is stopped or
/// refused is not.
#[derive(Clone)]
pub enum Redirect {
    /// Follow none: the redirect's own answer is the response.
    None,
    /// Follow at most this many hops; one more is an error ("too many redirects"), as
    /// reqwest's `Policy::limited`. The default is 10, reqwest's own.
    Limited(usize),
    /// Ask the rule at every hop.
    Custom(Arc<dyn Fn(&Hop<'_>) -> HopDecision + Send + Sync>),
}

impl Redirect {
    /// A [`Redirect::Custom`] rule.
    pub fn custom(rule: impl Fn(&Hop<'_>) -> HopDecision + Send + Sync + 'static) -> Self {
        Self::Custom(Arc::new(rule))
    }
}

impl Default for Redirect {
    /// reqwest's default: follow up to 10 hops.
    fn default() -> Self {
        Self::Limited(10)
    }
}

impl fmt::Debug for Redirect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Limited(max) => f.debug_tuple("Limited").field(max).finish(),
            Self::Custom(_) => f.write_str("Custom"),
        }
    }
}

/// A redirect a [`Redirect::Custom`] rule decides on.
#[derive(Debug, Clone, Copy)]
pub struct Hop<'a> {
    status: StatusCode,
    next: &'a Url,
    previous: &'a [Url],
}

impl<'a> Hop<'a> {
    /// A hop with the redirect's `status`, the URL it leads to and the URLs asked for so far
    /// (the first is the request's own), for testing a rule.
    #[must_use]
    pub fn new(status: StatusCode, next: &'a Url, previous: &'a [Url]) -> Self {
        Self {
            status,
            next,
            previous,
        }
    }

    /// The redirect's status.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// The URL the redirect leads to.
    #[must_use]
    pub fn url(&self) -> &'a Url {
        self.next
    }

    /// The URLs asked for so far in this chain; the first is the request's own.
    #[must_use]
    pub fn previous(&self) -> &'a [Url] {
        self.previous
    }
}

/// What a [`Redirect::Custom`] rule decides for a hop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HopDecision {
    /// Follow it.
    Follow,
    /// Stop: the redirect's own answer is the response.
    Stop,
    /// End the request with this error. It is reqwest's redirect error, so its
    /// `is_redirect()` is true.
    Error(String),
}

/// The error of a [`Redirect::Limited`] chain that is too long (reqwest's own words).
#[derive(Debug)]
struct TooManyRedirects;

impl fmt::Display for TooManyRedirects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("too many redirects")
    }
}

impl std::error::Error for TooManyRedirects {}

// ===== Builders =====

/// A builder for the web client of one [`Reason`].
pub fn client(reason: Reason) -> NetBuilder {
    NetBuilder::new(Some(reason), CONTACTS.clone())
}

/// A builder for a client that reaches only this computer: the engines (llama-server, the
/// voice and dictation engines), the sharing proxy's upstream and test servers. Not noted.
pub fn loopback() -> NetBuilder {
    NetBuilder::new(None, CONTACTS.clone())
}

/// [`client`] noting into a list of the test's own.
#[doc(hidden)]
pub fn client_with_log(reason: Reason, log: Arc<ContactLog>) -> NetBuilder {
    NetBuilder::new(Some(reason), log)
}

/// Where a loopback client finds `localhost`, so that no name server is asked (port 0: the
/// URL's own port is used).
const LOCALHOST: [SocketAddr; 2] = [
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0),
    SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 0),
];

/// Builds a [`NetClient`]. It offers the settings the app's clients use and nothing more,
/// and sets nothing its caller did not ask for.
#[must_use = "a builder makes nothing until build() is called"]
pub struct NetBuilder {
    inner: reqwest::ClientBuilder,
    /// `None` for a loopback client.
    reason: Option<Reason>,
    redirect: Option<Redirect>,
    log: Arc<ContactLog>,
}

impl NetBuilder {
    fn new(reason: Option<Reason>, log: Arc<ContactLog>) -> Self {
        Self {
            inner: reqwest::Client::builder(),
            reason,
            redirect: None,
            log,
        }
    }

    /// Which redirects to follow. Without it, reqwest's default (up to 10 hops). A loopback
    /// client follows none whatever this says.
    pub fn redirect(mut self, rule: Redirect) -> Self {
        self.redirect = Some(rule);
        self
    }

    /// The `User-Agent` header of every request (reqwest's `user_agent`).
    pub fn user_agent<V>(mut self, value: V) -> Self
    where
        V: TryInto<HeaderValue>,
        V::Error: Into<http::Error>,
    {
        self.inner = self.inner.user_agent(value);
        self
    }

    /// How long a connection may take to open.
    pub fn connect_timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.connect_timeout(timeout);
        self
    }

    /// Uses no proxy, not even the system's. A loopback client never uses one anyway.
    pub fn no_proxy(mut self) -> Self {
        self.inner = self.inner.no_proxy();
        self
    }

    /// How long a whole request may take, body included.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.timeout(timeout);
        self
    }

    /// How long a read may wait for data.
    pub fn read_timeout(mut self, timeout: Duration) -> Self {
        self.inner = self.inner.read_timeout(timeout);
        self
    }

    /// Whether a followed redirect carries a `Referer` header (reqwest's default: yes).
    pub fn referer(mut self, enable: bool) -> Self {
        self.inner = self.inner.referer(enable);
        self
    }

    /// How many idle connections to keep for each host.
    pub fn pool_max_idle_per_host(mut self, max: usize) -> Self {
        self.inner = self.inner.pool_max_idle_per_host(max);
        self
    }

    /// The resolver for host names. A loopback client still finds `localhost` without it.
    pub fn dns_resolver(mut self, resolver: Arc<dyn Resolve>) -> Self {
        self.inner = self.inner.dns_resolver(resolver);
        self
    }

    /// The client.
    ///
    /// # Errors
    /// reqwest's error when the client cannot be made (for example no TLS backend, or a
    /// user agent that is not a valid header value).
    pub fn build(self) -> Result<NetClient, reqwest::Error> {
        let Self {
            inner,
            reason,
            redirect,
            log,
        } = self;
        let inner = match reason {
            // Whatever else was asked: no proxy (a proxy would receive what the engines are
            // sent, and their keys), no redirect (a hop could lead anywhere), and `localhost`
            // without a name server.
            None => inner
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .resolve_to_addrs("localhost", &LOCALHOST),
            Some(reason) => inner.redirect(redirect_policy(
                redirect.unwrap_or_default(),
                reason,
                log.clone(),
            )),
        };
        Ok(NetClient {
            inner: inner.build()?,
            reason,
            log,
        })
    }
}

/// reqwest's rule for `rule`, noting every hop it follows: a hop that is stopped or refused
/// is never sent, so it is not noted. (A followed hop that is not http or https is refused by
/// reqwest itself, and is not noted either: only http and https are.)
fn redirect_policy(
    rule: Redirect,
    reason: Reason,
    log: Arc<ContactLog>,
) -> reqwest::redirect::Policy {
    use reqwest::redirect::Policy;
    match rule {
        Redirect::None => Policy::none(),
        // reqwest's `Policy::limited`: the first previous URL is the request's own.
        Redirect::Limited(max) => Policy::custom(move |attempt| {
            if attempt.previous().len() > max {
                attempt.error(TooManyRedirects)
            } else {
                log.note(reason, attempt.url());
                attempt.follow()
            }
        }),
        Redirect::Custom(rule) => Policy::custom(move |attempt| {
            let hop = Hop::new(attempt.status(), attempt.url(), attempt.previous());
            match rule(&hop) {
                HopDecision::Follow => {
                    log.note(reason, attempt.url());
                    attempt.follow()
                }
                HopDecision::Stop => attempt.stop(),
                HopDecision::Error(message) => attempt.error(message),
            }
        }),
    }
}

impl fmt::Debug for NetBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetBuilder")
            .field("reason", &self.reason)
            .field("redirect", &self.redirect)
            .finish_non_exhaustive()
    }
}

// ===== Clients =====

/// What a [`NetClient`]'s request methods take as an address: the types reqwest takes (a
/// `Url`, `&str`, `String` or `&String`).
pub trait IntoUrl: sealed::Sealed {}

impl IntoUrl for Url {}
impl IntoUrl for String {}
impl IntoUrl for &str {}
impl IntoUrl for &String {}

mod sealed {
    use url::Url;

    pub trait Sealed {
        /// The address, parsed as reqwest parses it, or the text as given when it does not
        /// parse (reqwest then refuses it with its own error).
        fn into_parsed(self) -> Result<Url, String>;
    }

    impl Sealed for Url {
        fn into_parsed(self) -> Result<Url, String> {
            Ok(self)
        }
    }

    impl Sealed for String {
        fn into_parsed(self) -> Result<Url, String> {
            match Url::parse(&self) {
                Ok(url) => Ok(url),
                Err(_) => Err(self),
            }
        }
    }

    impl Sealed for &str {
        fn into_parsed(self) -> Result<Url, String> {
            Url::parse(self).map_err(|_| self.to_owned())
        }
    }

    impl Sealed for &String {
        fn into_parsed(self) -> Result<Url, String> {
            self.as_str().into_parsed()
        }
    }
}

/// What a loopback client hands reqwest in place of an address that is not this computer: a
/// URL with no host, whose scheme reqwest refuses, so the request fails as it is built and
/// nothing is contacted (reqwest 0.13.5, `into_url.rs` and `Client::execute_request`).
static REFUSED: LazyLock<Url> =
    LazyLock::new(|| Url::parse("loopback-only:refused").expect("a constant URL"));

/// A web client. Each request notes its contact before it is built and sent; a loopback
/// client refuses every address that is not this computer. Cheap to clone: clones share the
/// connection pool. It has no `Deref` and no accessor for the client inside; only
/// [`NetClient::library_parts`] (for one library) and reqwest's own
/// `RequestBuilder::build_split` hand it out, and requests made with it directly skip the
/// note and a loopback client's refusal.
#[derive(Clone)]
pub struct NetClient {
    inner: reqwest::Client,
    /// `None` for a loopback client.
    reason: Option<Reason>,
    log: Arc<ContactLog>,
}

impl NetClient {
    /// A `GET` request (see [`NetClient::request`]).
    pub fn get<U: IntoUrl>(&self, url: U) -> RequestBuilder {
        self.request(Method::GET, url)
    }

    /// A `POST` request (see [`NetClient::request`]).
    pub fn post<U: IntoUrl>(&self, url: U) -> RequestBuilder {
        self.request(Method::POST, url)
    }

    /// A `PUT` request (see [`NetClient::request`]).
    pub fn put<U: IntoUrl>(&self, url: U) -> RequestBuilder {
        self.request(Method::PUT, url)
    }

    /// A `DELETE` request (see [`NetClient::request`]).
    pub fn delete<U: IntoUrl>(&self, url: U) -> RequestBuilder {
        self.request(Method::DELETE, url)
    }

    /// A `HEAD` request (see [`NetClient::request`]).
    pub fn head<U: IntoUrl>(&self, url: U) -> RequestBuilder {
        self.request(Method::HEAD, url)
    }

    /// A request, as reqwest's builder, so the caller goes on with `header`, `json`, `send`
    /// and the rest. The contact is noted first. A loopback client given an address that is
    /// not this computer gives a builder whose `send()` fails at once with an error whose
    /// `is_builder()` is true; an address that does not parse fails the same way, with
    /// reqwest's own error.
    pub fn request<U: IntoUrl>(&self, method: Method, url: U) -> RequestBuilder {
        match url.into_parsed() {
            Ok(url) if self.admit(&url) => self.inner.request(method, url),
            Ok(_) => self.inner.request(method, REFUSED.clone()),
            Err(text) => self.inner.request(method, text),
        }
    }

    /// Sends a request built elsewhere. The contact is noted first; a loopback client refuses
    /// an address that is not this computer before any connection, with an error whose
    /// `is_builder()` is true.
    pub fn execute(
        &self,
        mut request: Request,
    ) -> impl Future<Output = Result<Response, reqwest::Error>> + Send + use<> {
        if !self.admit(request.url()) {
            *request.url_mut() = REFUSED.clone();
        }
        self.inner.execute(request)
    }

    /// The client's reason; `None` for a loopback client.
    #[must_use]
    pub fn reason(&self) -> Option<Reason> {
        self.reason
    }

    /// The client inside and a [`Noter`] for its reason, for one library that needs a
    /// `reqwest::Client` of its own: rmcp's Streamable HTTP transport (`crates/mcp-host`),
    /// which notes each request with the noter before handing it on. Nothing else may use
    /// it: requests made with the client directly are not noted, and a loopback client's
    /// refusal does not hold for them.
    #[must_use]
    pub fn library_parts(&self) -> (reqwest::Client, Noter) {
        (
            self.inner.clone(),
            Noter {
                reason: self.reason,
                log: self.log.clone(),
            },
        )
    }

    /// Whether `url` may be used as it is. A client with a reason notes the contact and
    /// always may; a loopback client may only for this computer.
    fn admit(&self, url: &Url) -> bool {
        match self.reason {
            Some(reason) => {
                self.log.note(reason, url);
                true
            }
            None if place(url) == Place::ThisComputer => true,
            None => {
                tracing::debug!(
                    host = %kept_host(url.host_str().unwrap_or_default()),
                    "a loopback client refused an address that is not this computer"
                );
                false
            }
        }
    }
}

impl fmt::Debug for NetClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NetClient")
            .field("reason", &self.reason)
            .field("loopback", &self.reason.is_none())
            .finish_non_exhaustive()
    }
}

/// Notes the requests a library makes with the client of [`NetClient::library_parts`].
#[derive(Clone)]
pub struct Noter {
    reason: Option<Reason>,
    log: Arc<ContactLog>,
}

impl Noter {
    /// Notes a contact with `url`'s server, as the client's own requests are noted. A loopback
    /// client's noter notes nothing.
    pub fn note(&self, url: &Url) {
        if let Some(reason) = self.reason {
            self.log.note(reason, url);
        }
    }
}

impl fmt::Debug for Noter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Noter")
            .field("reason", &self.reason)
            .finish_non_exhaustive()
    }
}

// ===== The system proxy =====

/// How long the system's proxy settings are used before they are read again.
const READ_PROXY_SETTINGS_EVERY: Duration = Duration::from_secs(60);

/// The system's proxy settings, read at most once a minute.
static SYSTEM_PROXY: Mutex<ProxySettings> = Mutex::new(ProxySettings::new());

/// Whether a client with the system proxy on (a [`client`] without
/// [`NetBuilder::no_proxy`]) sends a request for `url` through a proxy, as reqwest decides
/// it: the proxy variables (`HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and `NO_PROXY`) and,
/// for what they leave unset, the Windows registry's or macOS's own proxy settings. Not a
/// PAC file or WPAD, and on macOS not the list of hosts that skip the proxy, which reqwest
/// does not read either. The settings are read at most once a minute.
#[must_use]
pub fn system_proxy_applies(url: &Url) -> bool {
    let matcher = SYSTEM_PROXY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .current(Instant::now(), Matcher::from_system);
    proxy_applies(&matcher, url)
}

/// Whether `matcher` sends a request for `url` through a proxy.
fn proxy_applies(matcher: &Matcher, url: &Url) -> bool {
    // The matcher reads only the scheme and the host, so the address it is given carries
    // nothing else. One that cannot be written as a `Uri` answers "no": the stricter answer
    // for E4.3, whose address check then runs.
    let Some(host) = url.host_str() else {
        return false;
    };
    let authority = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    http::Uri::builder()
        .scheme(url.scheme())
        .authority(authority)
        .path_and_query("/")
        .build()
        .is_ok_and(|uri| matcher.intercept(&uri).is_some())
}

/// Proxy settings and when they were read.
struct ProxySettings {
    read: Option<(Instant, Arc<Matcher>)>,
}

impl ProxySettings {
    const fn new() -> Self {
        Self { read: None }
    }

    /// The settings read at most [`READ_PROXY_SETTINGS_EVERY`] before `now`, or new ones
    /// from `read`.
    fn current(&mut self, now: Instant, read: impl FnOnce() -> Matcher) -> Arc<Matcher> {
        if let Some((at, matcher)) = &self.read
            && now.saturating_duration_since(*at) < READ_PROXY_SETTINGS_EVERY
        {
            return matcher.clone();
        }
        let matcher = Arc::new(read());
        self.read = Some((now, matcher.clone()));
        matcher
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicUsize, Ordering};

    // ----- Helpers -----

    /// Resolves every name to 127.0.0.1, so a test reaches its server on this computer
    /// through a made-up name (contacts with this computer are never noted).
    struct ToThisComputer;

    impl Resolve for ToThisComputer {
        fn resolve(&self, _name: reqwest::dns::Name) -> reqwest::dns::Resolving {
            Box::pin(async {
                let addrs: reqwest::dns::Addrs =
                    Box::new(std::iter::once(SocketAddr::from(([127, 0, 0, 1], 0))));
                Ok(addrs)
            })
        }
    }

    /// [`ToThisComputer`] that writes down every name it is asked for.
    struct Recording(Arc<Mutex<Vec<String>>>);

    impl Resolve for Recording {
        fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
            self.0.lock().unwrap().push(name.as_str().to_owned());
            ToThisComputer.resolve(name)
        }
    }

    type Answer = dyn Fn(&str, u16) -> String + Send + Sync;

    /// An HTTP server on 127.0.0.1 only. `answer` gets each request's head and the server's
    /// port and returns the whole response; every response closes its connection.
    struct Server {
        port: u16,
        heads: Arc<Mutex<Vec<String>>>,
    }

    impl Server {
        fn start(answer: impl Fn(&str, u16) -> String + Send + Sync + 'static) -> Self {
            let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
            let port = listener.local_addr().expect("address").port();
            let heads = Arc::new(Mutex::new(Vec::new()));
            let seen = heads.clone();
            let answer: Arc<Answer> = Arc::new(answer);
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { continue };
                    let (seen, answer) = (seen.clone(), answer.clone());
                    std::thread::spawn(move || serve(stream, &seen, &*answer, port));
                }
            });
            Self { port, heads }
        }

        /// The request heads seen so far, in order.
        fn heads(&self) -> Vec<String> {
            self.heads.lock().unwrap().clone()
        }
    }

    fn serve(mut stream: TcpStream, seen: &Mutex<Vec<String>>, answer: &Answer, port: u16) {
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut head = String::new();
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if line == "\r\n" || line == "\n" => break,
                Ok(_) => head.push_str(&line),
            }
        }
        if head.is_empty() {
            return;
        }
        seen.lock().unwrap().push(head.clone());
        let _ = stream.write_all(answer(&head, port).as_bytes());
    }

    fn ok(body: &str) -> String {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn redirect_to(location: &str) -> String {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    }

    /// The path of a request head's first line.
    fn path_of(head: &str) -> &str {
        head.split_whitespace().nth(1).unwrap_or_default()
    }

    /// A client for `reason` noting into `log`, that reaches every name on this computer and
    /// uses no proxy (the system proxy is tested in tests/system_proxy.rs).
    fn test_client(reason: Reason, log: &Arc<ContactLog>) -> NetBuilder {
        client_with_log(reason, log.clone())
            .dns_resolver(Arc::new(ToThisComputer))
            .no_proxy()
    }

    /// The hosts of `log`'s rows, newest first.
    fn hosts(log: &ContactLog) -> Vec<String> {
        log.contacts().into_iter().map(|c| c.host).collect()
    }

    fn url(text: &str) -> Url {
        Url::parse(text).expect(text)
    }

    // ----- What is noted -----

    #[tokio::test]
    async fn a_request_is_noted_with_its_reason_and_host_only() {
        let server = Server::start(|_, _| ok("hello"));
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::ModelSearchAndDownload, &log)
            .build()
            .unwrap();
        assert_eq!(client.reason(), Some(Reason::ModelSearchAndDownload));
        assert_eq!(loopback().build().unwrap().reason(), None);

        let before = now_ms();
        let address = format!(
            "http://noted.test:{}/api/models/private-model?search=diary#part",
            server.port
        );
        let response = client.get(&address).send().await.unwrap();
        assert_eq!(response.text().await.unwrap(), "hello");
        let after = now_ms();

        let contacts = log.contacts();
        assert_eq!(contacts.len(), 1, "{contacts:?}");
        let contact = &contacts[0];
        assert_eq!(contact.reason, Reason::ModelSearchAndDownload);
        assert_eq!(contact.scheme, "http");
        assert_eq!(contact.host, "noted.test");
        assert_eq!(contact.port, server.port);
        assert_eq!(contact.count, 1);
        assert!(
            (before..=after).contains(&contact.at_ms),
            "{contact:?} not within {before}..={after}"
        );

        // Every way of making a request notes it before anything is sent, with the scheme's
        // own port when the URL names none.
        for method in [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::HEAD,
            Method::PATCH,
        ] {
            let log = Arc::new(ContactLog::new());
            let client = test_client(Reason::WebSearch, &log).build().unwrap();
            let address = "https://search.example.test/api?q=private";
            let built = match method.as_str() {
                "GET" => client.get(address),
                "POST" => client.post(address),
                "PUT" => client.put(address),
                "DELETE" => client.delete(address),
                "HEAD" => client.head(address),
                _ => client.request(method.clone(), address),
            };
            drop(built);
            let rows: Vec<_> = log
                .contacts()
                .into_iter()
                .map(|c| (c.reason, c.scheme, c.host, c.port))
                .collect();
            assert_eq!(
                rows,
                [(
                    Reason::WebSearch,
                    "https".to_owned(),
                    "search.example.test".to_owned(),
                    443
                )],
                "{method}"
            );
        }

        // A request built elsewhere and sent with execute.
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::Voice, &log).build().unwrap();
        let request = Request::new(
            Method::GET,
            url(&format!("http://executed.test:{}/file?x=1", server.port)),
        );
        assert_eq!(client.execute(request).await.unwrap().status(), 200);
        assert_eq!(hosts(&log), ["executed.test"]);
    }

    #[tokio::test]
    async fn a_note_never_keeps_user_name_path_or_query() {
        let server = Server::start(|_, _| ok(""));
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::RemoteEndpoint, &log).build().unwrap();
        let secret = |host: &str| {
            format!(
                "http://someone:hunter2@{host}:{}/v1/private-folder/chat?key=sk-live-123&q=diary#fragment",
                server.port
            )
        };
        client.post(secret("posted.test")).send().await.unwrap();
        client
            .execute(Request::new(Method::GET, url(&secret("executed.test"))))
            .await
            .unwrap();
        note_outside_to(
            &log,
            Reason::UpdateCheck,
            &url(
                "https://someone:hunter2@outside.test/private-folder/latest.json?key=sk-live-123#fragment",
            ),
        );
        let (_, noter) = client.library_parts();
        noter.note(&url(&secret("library.test")));

        let contacts = log.contacts();
        let rows: Vec<_> = contacts
            .iter()
            .map(|c| (c.scheme.as_str(), c.host.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                ("http", "library.test"),
                ("https", "outside.test"),
                ("http", "executed.test"),
                ("http", "posted.test"),
            ]
        );
        let kept = format!("{contacts:?}");
        for word in [
            "someone",
            "hunter2",
            "private-folder",
            "chat",
            "sk-live-123",
            "diary",
            "fragment",
            "latest.json",
        ] {
            assert!(!kept.contains(word), "a note kept {word:?}: {kept}");
        }
    }

    #[test]
    fn a_note_keeps_at_most_255_bytes_of_a_host() {
        let log = ContactLog::new();
        let long = format!("{}.test", "a".repeat(1000));
        note_outside_to(
            &log,
            Reason::CatalogRefresh,
            &url(&format!("https://{long}/")),
        );
        let host = &log.contacts()[0].host;
        assert!(host.starts_with("aaaa"), "{host}");
        assert!(host.ends_with('…'), "{host}");
        assert!(
            host.len() <= MAX_HOST_BYTES + '…'.len_utf8(),
            "{}",
            host.len()
        );
    }

    #[tokio::test]
    async fn a_redirect_to_another_host_is_noted() {
        let server = Server::start(|head, port| match path_of(head) {
            "/start" => redirect_to(&format!("http://other.test:{port}/landed?ticket=private")),
            _ => ok("landed"),
        });
        let hops = Arc::new(Mutex::new(Vec::new()));
        let seen = hops.clone();
        let rules = [
            None,
            Some(Redirect::Limited(3)),
            Some(Redirect::custom(move |hop| {
                seen.lock().unwrap().push((
                    hop.status(),
                    hop.url().clone(),
                    hop.previous().to_vec(),
                ));
                HopDecision::Follow
            })),
        ];
        for rule in rules {
            let described = format!("{rule:?}");
            let log = Arc::new(ContactLog::new());
            let mut builder = test_client(Reason::CatalogRefresh, &log);
            if let Some(rule) = rule {
                builder = builder.redirect(rule);
            }
            let response = builder
                .build()
                .unwrap()
                .get(format!("http://noted.test:{}/start", server.port))
                .send()
                .await
                .unwrap();
            assert_eq!(response.text().await.unwrap(), "landed", "{described}");
            let contacts = log.contacts();
            let rows: Vec<_> = contacts
                .iter()
                .map(|c| (c.reason, c.host.as_str(), c.port))
                .collect();
            assert_eq!(
                rows,
                [
                    (Reason::CatalogRefresh, "other.test", server.port),
                    (Reason::CatalogRefresh, "noted.test", server.port),
                ],
                "{described}"
            );
            assert!(!format!("{contacts:?}").contains("ticket"));
        }
        // The rule saw the hop as reqwest gives it.
        let hops = hops.lock().unwrap();
        assert_eq!(hops.len(), 1);
        let (status, next, previous) = &hops[0];
        assert_eq!(*status, StatusCode::FOUND);
        assert_eq!(next.host_str(), Some("other.test"));
        assert_eq!(previous.len(), 1);
        assert_eq!(previous[0].host_str(), Some("noted.test"));
    }

    #[tokio::test]
    async fn a_stopped_redirect_is_not_noted() {
        let server = Server::start(|head, port| match path_of(head) {
            "/start" => redirect_to(&format!("http://other.test:{port}/landed")),
            "/to-ftp" => redirect_to("ftp://ftp-other.test/file"),
            _ => ok("landed"),
        });
        let start = format!("http://noted.test:{}/start", server.port);

        // Stopped: the redirect's own answer is the response.
        for rule in [Redirect::None, Redirect::custom(|_| HopDecision::Stop)] {
            let described = format!("{rule:?}");
            let log = Arc::new(ContactLog::new());
            let client = test_client(Reason::WebSearch, &log)
                .redirect(rule)
                .build()
                .unwrap();
            let response = client.get(&start).send().await.unwrap();
            assert_eq!(response.status(), StatusCode::FOUND, "{described}");
            assert_eq!(hosts(&log), ["noted.test"], "{described}");
        }

        // Refused: an error that is still a redirect error, with the rule's own words.
        for (rule, words) in [
            (
                Redirect::custom(|_| HopDecision::Error("not that host".into())),
                "not that host",
            ),
            (Redirect::Limited(0), "too many redirects"),
        ] {
            let described = format!("{rule:?}");
            let log = Arc::new(ContactLog::new());
            let client = test_client(Reason::WebSearch, &log)
                .redirect(rule)
                .build()
                .unwrap();
            let error = client.get(&start).send().await.unwrap_err();
            assert!(error.is_redirect(), "{described}: {error}");
            let source = std::error::Error::source(&error).map(ToString::to_string);
            assert_eq!(source.as_deref(), Some(words), "{described}");
            assert_eq!(hosts(&log), ["noted.test"], "{described}");
        }

        // A hop the rule follows but reqwest refuses itself (not http or https) is not noted.
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::WebSearch, &log)
            .redirect(Redirect::custom(|_| HopDecision::Follow))
            .build()
            .unwrap();
        let address = format!("http://noted.test:{}/to-ftp", server.port);
        assert!(client.get(&address).send().await.is_err());
        assert_eq!(hosts(&log), ["noted.test"]);

        assert!(
            server.heads().iter().all(|head| path_of(head) != "/landed"),
            "a stopped hop was followed"
        );
    }

    #[tokio::test]
    async fn the_default_redirect_rule_is_reqwest_s() {
        // `/chain/N` leads to `hN-1.test`, down to `/chain/0`.
        let server = Server::start(|head, port| {
            let left = path_of(head)
                .strip_prefix("/chain/")
                .and_then(|n| n.parse::<u32>().ok());
            match left {
                Some(n) if n > 0 => {
                    redirect_to(&format!("http://h{}.test:{port}/chain/{}", n - 1, n - 1))
                }
                _ => ok("end"),
            }
        });
        // Ten hops are followed, and each is noted...
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::CatalogRefresh, &log).build().unwrap();
        let response = client
            .get(format!("http://start.test:{}/chain/10", server.port))
            .send()
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "end");
        assert_eq!(log.contacts().len(), 11, "{:?}", hosts(&log));
        // ...and an eleventh is an error, not followed.
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::CatalogRefresh, &log).build().unwrap();
        let error = client
            .get(format!("http://start.test:{}/chain/11", server.port))
            .send()
            .await
            .unwrap_err();
        assert!(error.is_redirect(), "{error}");
        assert_eq!(log.contacts().len(), 11, "{:?}", hosts(&log));
        assert!(!hosts(&log).contains(&"h0.test".to_owned()));
    }

    #[tokio::test]
    async fn the_builder_adds_no_header_of_its_own() {
        let server = Server::start(|_, _| ok(""));
        let address = format!("http://noted.test:{}/", server.port);
        let log = Arc::new(ContactLog::new());
        let plain = || {
            reqwest::Client::builder()
                .no_proxy()
                .dns_resolver(Arc::new(ToThisComputer))
        };
        let clients = [
            test_client(Reason::WebSearch, &log).build().unwrap(),
            test_client(Reason::WebSearch, &log)
                .user_agent("app-test/1")
                .build()
                .unwrap(),
        ];
        for client in &clients {
            client.get(&address).send().await.unwrap();
        }
        for client in [
            plain().build().unwrap(),
            plain().user_agent("app-test/1").build().unwrap(),
        ] {
            client.get(&address).send().await.unwrap();
        }
        let lines = |head: &str| {
            let mut lines: Vec<String> = head.lines().map(str::to_ascii_lowercase).collect();
            lines.sort();
            lines
        };
        let heads = server.heads();
        assert_eq!(heads.len(), 4);
        assert_eq!(lines(&heads[0]), lines(&heads[2]), "net added something");
        assert_eq!(lines(&heads[1]), lines(&heads[3]), "net added something");
        assert!(!heads[0].to_ascii_lowercase().contains("user-agent"));
        assert!(heads[1].contains("app-test/1"));
    }

    // ----- This computer -----

    #[tokio::test]
    async fn loopback_refuses_a_host_that_is_not_loopback() {
        let server = Server::start(|_, _| ok("reached"));
        // A resolver that would take any name to the server: a refused name must not even
        // get that far.
        let client = loopback()
            .dns_resolver(Arc::new(ToThisComputer))
            .build()
            .unwrap();
        for address in [
            "http://192.0.2.1:9/".to_owned(),
            format!("http://sneaky.test:{}/", server.port),
            format!("http://[::ffff:10.0.0.1]:{}/", server.port),
            format!("http://localhost.:{}/", server.port),
        ] {
            for built in [
                client.get(&address),
                client.post(&address),
                client.put(&address),
                client.delete(&address),
                client.head(&address),
                client.request(Method::PATCH, &address),
            ] {
                let error = built.build().unwrap_err();
                assert!(error.is_builder(), "{address}: {error}");
            }
            let error = client.get(&address).send().await.unwrap_err();
            assert!(error.is_builder(), "{address}: {error}");
            let error = client
                .execute(Request::new(Method::GET, url(&address)))
                .await
                .unwrap_err();
            assert!(error.is_builder(), "{address}: {error}");
        }
        assert!(
            server.heads().is_empty(),
            "a refused address reached the server"
        );
        // The same client reaches the server at an address of this computer.
        let response = client
            .get(format!("http://127.0.0.1:{}/", server.port))
            .send()
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "reached");
    }

    #[test]
    fn loopback_accepts_exactly_what_the_agent_calls_this_computer() {
        let client = loopback().build().unwrap();
        for (address, accepted) in [
            ("http://localhost:8080/v1", true),
            ("http://LOCALHOST:8080/v1", true),
            ("http://127.0.0.1:8080/v1", true),
            ("http://127.0.0.2:8080/v1", true),
            ("http://[::1]:8080/v1", true),
            ("http://0.0.0.0:8080/v1", true),
            ("http://0:8080", true),
            ("http://[::]:8080/v1", true),
            ("http://[::ffff:127.0.0.1]:8080/v1", true),
            ("http://[::ffff:10.0.0.1]:8080/v1", false),
            ("http://192.168.1.5:8080/v1", false),
            ("http://localhost.:8080/v1", false),
            ("http://localhost.example.com:8080/v1", false),
            ("http://api.localhost:8080/v1", false),
            ("http://api.example.com/v1", false),
        ] {
            let parsed = url(address);
            assert_eq!(
                place(&parsed) == Place::ThisComputer,
                accepted,
                "{address}: place"
            );
            match client.get(address).build() {
                Ok(request) => {
                    assert!(accepted, "{address} was accepted");
                    assert_eq!(request.url(), &parsed, "{address}");
                }
                Err(error) => {
                    assert!(!accepted, "{address} was refused: {error}");
                    assert!(error.is_builder(), "{address}: {error}");
                }
            }
        }
    }

    #[test]
    fn place_sorts_addresses_as_the_agent_does() {
        use Place::{Internet, LocalNetwork, ThisComputer};
        // The URL rows of the agent's `places_from_addresses` (crates/agent/src/cloud.rs),
        // plus the forms `loopback_detection` and the agent's comments name. Left out: the
        // rows that are not URLs ("not a url at all", ""), and "ftp://192.168.1.5", which the
        // agent refuses for its scheme before it sorts the host (its `endpoint_url`); `place`
        // sorts by the host alone. "localhost:8080" is written with its scheme here.
        for (address, expected) in [
            ("http://127.0.0.1:11434", ThisComputer),
            ("http://localhost:1234/v1", ThisComputer),
            ("http://localhost:8080", ThisComputer),
            ("http://[::1]:8000", ThisComputer),
            ("http://[::ffff:127.0.0.1]:8000", ThisComputer),
            ("http://0.0.0.0:8000", ThisComputer),
            ("http://0:8000", ThisComputer),
            ("http://[::]:8000", ThisComputer),
            ("http://127.0.0.2:8080", ThisComputer),
            // Hexadecimal and IPv4-in-IPv6 spellings read as the address they are.
            ("http://0x7f000001:8080", ThisComputer),
            ("http://[::ffff:7f00:1]", ThisComputer),
            ("http://192.168.1.5:11434", LocalNetwork),
            ("http://10.0.0.7:8000", LocalNetwork),
            ("http://172.16.4.2", LocalNetwork),
            ("http://169.254.10.1", LocalNetwork),
            ("http://100.101.102.103:11434", LocalNetwork),
            ("http://[fd12:3456::1]:8000", LocalNetwork),
            ("http://[fe80::1]:8000", LocalNetwork),
            ("http://[::ffff:10.0.0.1]:8000", LocalNetwork),
            // A name leads wherever the name server says: only `localhost` is known.
            ("http://nas:8000", Internet),
            ("http://studio.local:1234", Internet),
            ("http://gpu-box.lan", Internet),
            ("http://ollama.home.arpa", Internet),
            ("http://api.localhost", Internet),
            ("https://api.anthropic.com", Internet),
            ("https://api.openai.com/v1", Internet),
            ("https://openrouter.ai/api/v1", Internet),
            ("http://8.8.8.8:80", Internet),
            ("http://172.32.0.1", Internet),
            ("http://100.128.0.1", Internet),
            ("http://[2001:db8::1]", Internet),
            ("http://localhost.example.com", Internet),
            // Not rewritten here: the agent turns `localhost.` into `localhost` before it asks
            // (its `endpoint_url`), which is why its own row says "this computer".
            ("http://LOCALHOST.:8080", Internet),
            // No host at all.
            ("data:text/plain,hello", Internet),
        ] {
            assert_eq!(place(&url(address)), expected, "{address}");
        }
    }

    #[tokio::test]
    async fn loopback_requests_are_not_noted() {
        let server = Server::start(|head, port| match path_of(head) {
            "/hop" => redirect_to(&format!("http://127.0.0.1:{port}/back")),
            _ => ok("here"),
        });
        let port = server.port;
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::RemoteEndpoint, &log).build().unwrap();
        for address in [
            format!("http://127.0.0.1:{port}/"),
            format!("http://localhost:{port}/"),
        ] {
            let response = client.get(&address).send().await.unwrap();
            assert_eq!(response.text().await.unwrap(), "here", "{address}");
        }
        // These are this computer too; built, not sent (not every system connects to them).
        for address in [
            "http://0.0.0.0:9/",
            "http://[::1]:9/",
            "http://[::]:9/",
            "http://[::ffff:127.0.0.1]:9/",
            "http://127.0.0.2:9/",
        ] {
            drop(client.get(address));
        }
        note_outside_to(
            &log,
            Reason::UpdateCheck,
            &url("http://localhost:8080/latest.json"),
        );
        // A request to another computer is noted; its hop back to this computer is not.
        let response = client
            .get(format!("http://noted.test:{port}/hop"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "here");
        assert_eq!(hosts(&log), ["noted.test"]);

        // A loopback client notes nothing, in its list or in the app's.
        let loopback = loopback().build().unwrap();
        let response = loopback
            .get(format!("http://localhost:{port}/"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "here");
        let (_, noter) = loopback.library_parts();
        noter.note(&url("http://loopback-noter.test/"));
        let kept: Vec<String> = contacts().into_iter().map(|c| c.host).collect();
        for host in ["127.0.0.1", "localhost", "loopback-noter.test"] {
            assert!(!kept.contains(&host.to_owned()), "{host} in {kept:?}");
        }
    }

    #[tokio::test]
    async fn loopback_pins_localhost_without_asking_a_name_server() {
        let server = Server::start(|_, _| ok("here"));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let client = loopback()
            .dns_resolver(Arc::new(Recording(asked.clone())))
            .build()
            .unwrap();
        let response = client
            .get(format!("http://localhost:{}/", server.port))
            .send()
            .await
            .unwrap();
        assert_eq!(response.text().await.unwrap(), "here");
        assert!(asked.lock().unwrap().is_empty(), "asked {asked:?}");
        // Control: a client that is not a loopback client asks its resolver for `localhost`.
        let log = Arc::new(ContactLog::new());
        let other = client_with_log(Reason::RemoteEndpoint, log)
            .no_proxy()
            .dns_resolver(Arc::new(Recording(asked.clone())))
            .build()
            .unwrap();
        other
            .get(format!("http://localhost:{}/", server.port))
            .send()
            .await
            .unwrap();
        assert_eq!(*asked.lock().unwrap(), ["localhost"]);
    }

    #[tokio::test]
    async fn a_loopback_client_follows_no_redirect_whatever_it_is_told() {
        let server = Server::start(|head, port| match path_of(head) {
            "/a" => redirect_to(&format!("http://127.0.0.1:{port}/b")),
            _ => ok("b"),
        });
        for rule in [
            Redirect::default(),
            Redirect::Limited(5),
            Redirect::custom(|_| HopDecision::Follow),
        ] {
            let client = loopback().redirect(rule).build().unwrap();
            let response = client
                .get(format!("http://127.0.0.1:{}/a", server.port))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FOUND);
        }
        assert!(server.heads().iter().all(|head| path_of(head) == "/a"));
    }

    #[test]
    fn the_refused_address_has_no_host_and_a_scheme_reqwest_refuses() {
        assert!(!REFUSED.has_host());
        assert!(!matches!(REFUSED.scheme(), "http" | "https"));
        assert_eq!(place(&REFUSED), Place::Internet);
    }

    // ----- The list -----

    #[test]
    fn the_ring_keeps_the_last_500() {
        let log = ContactLog::new();
        for i in 0..600 {
            note_outside_to(
                &log,
                Reason::ReadingSources,
                &url(&format!("https://site-{i}.test/page")),
            );
        }
        let contacts = log.contacts();
        assert_eq!(contacts.len(), 500);
        assert_eq!(contacts[0].host, "site-599.test");
        assert_eq!(contacts[499].host, "site-100.test");
        assert!(contacts.iter().all(|c| c.count == 1));
    }

    #[tokio::test]
    async fn repeated_requests_to_one_host_share_a_row() {
        let server = Server::start(|_, _| ok(""));
        let log = Arc::new(ContactLog::new());
        let client = test_client(Reason::ModelSearchAndDownload, &log)
            .build()
            .unwrap();
        for part in 0..3 {
            client
                .get(format!(
                    "http://noted.test:{}/file?part={part}",
                    server.port
                ))
                .send()
                .await
                .unwrap();
        }
        let contacts = log.contacts();
        assert_eq!(contacts.len(), 1, "{contacts:?}");
        assert_eq!(contacts[0].count, 3);

        // A note joins a row noted at most 60 s before, among the 20 newest rows, with the same
        // reason, scheme, host and port; the row takes the note's time and moves to the top.
        let log = ContactLog::new();
        let rows = |log: &ContactLog| -> Vec<(String, u32, i64)> {
            log.contacts()
                .into_iter()
                .map(|c| (c.host, c.count, c.at_ms))
                .collect()
        };
        let hub = url("https://huggingface.co/api/models?search=private");
        let t0 = 1_800_000_000_000_i64;
        log.note_at(Reason::ModelSearchAndDownload, &hub, t0);
        log.note_at(
            Reason::ModelSearchAndDownload,
            &url("https://cdn.test/x"),
            t0 + 1,
        );
        log.note_at(Reason::ModelSearchAndDownload, &hub, t0 + 30_000);
        assert_eq!(
            rows(&log),
            [
                ("huggingface.co".to_owned(), 2, t0 + 30_000),
                ("cdn.test".to_owned(), 1, t0 + 1),
            ]
        );
        // 60 s after its last note it still joins; later, it is a new row.
        log.note_at(Reason::ModelSearchAndDownload, &hub, t0 + 90_000);
        log.note_at(Reason::ModelSearchAndDownload, &hub, t0 + 150_001);
        assert_eq!(
            rows(&log)[..2],
            [
                ("huggingface.co".to_owned(), 1, t0 + 150_001),
                ("huggingface.co".to_owned(), 3, t0 + 90_000),
            ]
        );
        // Another reason, scheme or port is another row.
        let log = ContactLog::new();
        log.note_at(Reason::ModelSearchAndDownload, &hub, t0);
        log.note_at(Reason::StudioOnThisComputer, &hub, t0);
        log.note_at(
            Reason::ModelSearchAndDownload,
            &url("http://huggingface.co/"),
            t0,
        );
        log.note_at(
            Reason::ModelSearchAndDownload,
            &url("https://huggingface.co:8443/"),
            t0,
        );
        assert_eq!(log.contacts().len(), 4);
        // A row older than the 20 newest is not joined.
        let log = ContactLog::new();
        log.note_at(Reason::WebSearch, &hub, t0);
        for i in 0..19 {
            log.note_at(
                Reason::WebSearch,
                &url(&format!("https://site-{i}.test/")),
                t0,
            );
        }
        log.note_at(Reason::WebSearch, &hub, t0);
        assert_eq!(log.contacts().len(), 20);
        assert_eq!(log.contacts()[0].count, 2);
        for i in 19..39 {
            log.note_at(
                Reason::WebSearch,
                &url(&format!("https://site-{i}.test/")),
                t0,
            );
        }
        log.note_at(Reason::WebSearch, &hub, t0);
        let contacts = log.contacts();
        assert_eq!(contacts.len(), 41);
        assert_eq!(
            (contacts[0].host.as_str(), contacts[0].count),
            ("huggingface.co", 1)
        );
    }

    #[test]
    fn a_poisoned_log_still_takes_notes() {
        let log = Arc::new(ContactLog::new());
        let held = log.clone();
        let _ = std::thread::spawn(move || {
            let _guard = held.ring.lock().unwrap();
            panic!("a panic while the list is held");
        })
        .join();
        assert!(log.ring.is_poisoned());
        note_outside_to(
            &log,
            Reason::WebSearch,
            &url("https://search.example.test/?q=x"),
        );
        assert_eq!(hosts(&log), ["search.example.test"]);
    }

    // ----- Reasons -----

    /// The name of a 13.6 table row, without a version in brackets ("Voice (0.3.0)").
    fn row_name(line: &str) -> &str {
        let cell = line
            .trim_start_matches('|')
            .split('|')
            .next()
            .unwrap_or_default()
            .trim();
        match cell.rsplit_once(" (") {
            Some((name, version))
                if version.strip_suffix(')').is_some_and(|v| {
                    !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')
                }) =>
            {
                name
            }
            _ => cell,
        }
    }

    #[test]
    fn every_row_of_architecture_13_6_has_a_reason() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../ARCHITECTURE.md"
        ))
        .expect("ARCHITECTURE.md");
        let section: Vec<&str> = text
            .lines()
            .skip_while(|line| *line != "### 13.6 Network use")
            .skip(1)
            .take_while(|line| !line.starts_with('#'))
            .collect();
        let rows: Vec<&str> = section
            .iter()
            .skip_while(|line| !line.starts_with("| Reason |"))
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .map(|line| row_name(line))
            .collect();
        assert!(rows.len() > 10, "13.6's table was not found: {rows:?}");
        let names: Vec<&str> = Reason::ALL.iter().map(|r| r.table_name()).collect();
        for row in &rows {
            assert!(names.contains(row), "13.6 has a row {row:?} with no Reason");
        }
        for name in &names {
            assert!(
                rows.contains(name),
                "the Reason for {name:?} has no row in 13.6"
            );
        }
        assert_eq!(rows.len(), names.len(), "a row is there twice: {rows:?}");
        let ids: HashSet<&str> = Reason::ALL.iter().map(|r| r.as_str()).collect();
        assert_eq!(ids.len(), Reason::ALL.len());
        assert_eq!(
            Reason::SpeechModel.table_name(),
            "Speaking instead of typing"
        );
        assert_eq!(
            Reason::ModelSearchAndDownload.as_str(),
            "ModelSearchAndDownload"
        );
    }

    // ----- The system proxy -----

    #[test]
    fn system_proxy_check_follows_the_given_settings() {
        // Matchers built from values given here: the process's own variables and the system's
        // settings are never read.
        let none = Matcher::builder().build();
        let both = Matcher::builder()
            .http("http://proxy.test:3128")
            .https("http://proxy.test:3128")
            .no("localhost, .corp.test, 10.0.0.0/8, 2001:db8::1")
            .build();
        let https_only = Matcher::builder().https("proxy.test:3128").build();
        for (matcher, address, applies) in [
            (&none, "https://huggingface.co/api/models", false),
            (&none, "http://example.test/", false),
            (&both, "https://huggingface.co/api/models?search=x", true),
            (&both, "http://example.test:8080/x", true),
            (&both, "http://someone:secret@example.test/", true),
            (&both, "http://192.168.1.5/", true),
            (&both, "http://[2001:db8::2]/", true),
            (&both, "http://localhost:11434/", false),
            (&both, "https://wiki.corp.test/", false),
            (&both, "https://corp.test/", false),
            (&both, "http://10.1.2.3/", false),
            (&both, "http://[2001:db8::1]:8080/", false),
            (&both, "ftp://example.test/", false),
            (&https_only, "https://example.test/", true),
            (&https_only, "http://example.test/", false),
        ] {
            assert_eq!(proxy_applies(matcher, &url(address)), applies, "{address}");
        }
    }

    #[test]
    fn the_system_proxy_settings_are_read_at_most_once_a_minute() {
        let reads = AtomicUsize::new(0);
        let read = || {
            reads.fetch_add(1, Ordering::SeqCst);
            Matcher::builder().build()
        };
        let mut settings = ProxySettings::new();
        let t0 = Instant::now();
        for seconds in [0, 30, 59] {
            let _ = settings.current(t0 + Duration::from_secs(seconds), read);
        }
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        for seconds in [60, 61, 119] {
            let _ = settings.current(t0 + Duration::from_secs(seconds), read);
        }
        assert_eq!(reads.load(Ordering::SeqCst), 2);
    }
}
