//! OAuth 2.1 Authorization Code + PKCE sign-in for hosted remote MCP servers (0.7.0 C19).
//!
//! Security invariants enforced here:
//! - **M1 (HTTPS only):** Every discovered endpoint (protected-resource metadata,
//!   authorization-server metadata, registration, authorize, token, revocation) must use `https`.
//! - **M2 / M12 / M16 (Loopback callback):** The callback listener binds strictly `127.0.0.1:0`,
//!   accepts only `GET /callback`, enforces 8 KiB max request and 10 s read timeout, requires an
//!   exact single-use `state` match, responds with a fixed HTML page, and closes immediately after
//!   one matching request, on cancel, or after 5 minutes.
//! - **M3 (No secret leaks):** Tokens, codes, states, and PKCE verifiers are never logged;
//!   [`OAuthTokenRecord`] redacts secrets in `Debug`; tokens are stored only in the keychain under
//!   `mcp.oauth:<server_id>`.
//! - **M4 (Resource binding):** Tokens include `resource` in the exchange/refresh and are attached
//!   only when the stored `resource` matches the MCP server's resolved URL.
//! - **M5 (Single refresh):** Refresh runs shortly before expiry or at most once on HTTP 401.
//! - **M7 (Safe browser open):** Only an `https://` URL whose host matches the discovered
//!   authorization server's host is ever passed to the browser opener.
//! - **M8 (Single network door):** Production HTTP traffic goes exclusively through
//!   [`NetOAuthHttp`] built on `net::client(net::Reason::McpSignIn)`.
//! - **M9 (Address-class guard):** Discovered authorization server URLs cannot resolve/point to
//!   private or loopback addresses for an internet MCP server (and never link-local).
//! - **M10 / M11 (Safe sign-out):** Keychain deletion happens BEFORE best-effort RFC 7009
//!   revocation (10 s timeout, `https://`, auth server's own host only).

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

/// Maximum time the loopback callback listener waits for sign-in to finish (5 minutes).
pub const CALLBACK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Maximum time allowed to read a single HTTP request on the loopback callback socket.
const CALLBACK_READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Maximum request bytes accepted on the loopback callback socket (8 KiB).
const CALLBACK_MAX_REQUEST_BYTES: usize = 8 * 1024;
/// Maximum timeout for RFC 7009 best-effort token revocation on sign-out.
pub const REVOCATION_TIMEOUT: Duration = Duration::from_secs(10);
/// Standard HTTP timeout for discovery, dynamic registration, and token requests.
const OAUTH_HTTP_TIMEOUT: Duration = Duration::from_secs(30);
/// Renew access tokens when within this many milliseconds of expiry (60 s).
const REFRESH_LEEWAY_MS: i64 = 60_000;

/// Fixed HTML page returned on a successful sign-in callback.
const CALLBACK_OK_HTML: &str = "<!doctype html><meta charset=\"utf-8\"><title>harnessUI</title>\
<body style=\"font-family:system-ui,sans-serif;max-width:34rem;margin:4rem auto;padding:0 1rem\">\
<h1>Signed in</h1><p>You can close this tab and return to harnessUI.</p></body>";

/// Fixed HTML page returned when a callback arrives with a missing or mismatched `state`.
const CALLBACK_BAD_HTML: &str = "<!doctype html><meta charset=\"utf-8\"><title>harnessUI</title>\
<body style=\"font-family:system-ui,sans-serif;max-width:34rem;margin:4rem auto;padding:0 1rem\">\
<h1>Sign-in could not be verified</h1><p>This request did not match an active sign-in.</p></body>";

/// Keychain entry name for a server's OAuth credentials (`mcp.oauth:<server_id>`).
pub fn secret_key(server_id: i64) -> String {
    format!("mcp.oauth:{server_id}")
}

/// Errors returned during OAuth discovery, sign-in, token refresh, or revocation.
#[derive(Debug, thiserror::Error)]
pub enum OAuthError {
    /// A URL failed the HTTPS or address-class security policy.
    #[error("{0}")]
    InvalidUrl(String),
    /// Network or HTTP failure (never contains tokens or codes).
    #[error("{0}")]
    Http(String),
    /// Metadata or token response could not be parsed or missed required fields.
    #[error("{0}")]
    Protocol(String),
    /// User cancelled the sign-in flow.
    #[error("Sign-in was cancelled.")]
    Cancelled,
    /// Callback did not arrive within 5 minutes.
    #[error("Sign-in took longer than 5 minutes and was stopped.")]
    TimedOut,
    /// Authorization server returned an error on the callback.
    #[error("The service did not complete sign-in: {0}")]
    Denied(String),
    /// Refresh token missing or rejected; user must sign in again.
    #[error("Needs sign-in.")]
    NeedsSignIn,
}

/// HTTP method for [`OAuthHttpRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    /// HTTP GET.
    Get,
    /// HTTP POST.
    Post,
}

/// Outbound request passed to [`OAuthHttp`].
#[derive(Clone)]
pub struct OAuthHttpRequest {
    /// Method (`GET` or `POST`).
    pub method: HttpMethod,
    /// Target URL (validated before calling).
    pub url: Url,
    /// Optional `Content-Type` header.
    pub content_type: Option<String>,
    /// Optional request body bytes.
    pub body: Vec<u8>,
    /// Optional request timeout override.
    pub timeout: Duration,
}

/// Outbound response returned by [`OAuthHttp`].
#[derive(Debug, Clone)]
pub struct OAuthHttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Optional `WWW-Authenticate` header value.
    pub www_authenticate: Option<String>,
    /// Response body bytes.
    pub body: Vec<u8>,
}

/// Testable HTTP abstraction for OAuth 2.1 requests; in production implemented solely by
/// [`NetOAuthHttp`] over `crates/net` (`Reason::McpSignIn`).
#[async_trait]
pub trait OAuthHttp: Send + Sync {
    /// Executes one OAuth HTTP request.
    async fn send(&self, req: OAuthHttpRequest) -> Result<OAuthHttpResponse, OAuthError>;
}

/// Supplies a resource-bound OAuth bearer token for an external HTTP MCP server, refreshing
/// before expiry or once on HTTP 401 when `force_refresh` is true.
#[async_trait]
pub trait OAuthTokenProvider: Send + Sync {
    /// Returns the bearer access token (without `"Bearer "` prefix) for `server_name` at
    /// `server_url`, or `None` when the server is not signed in or renewal failed.
    async fn bearer_for(
        &self,
        server_name: &str,
        server_url: &str,
        force_refresh: bool,
    ) -> Option<String>;
}

/// Production [`OAuthHttp`] backed strictly by `net::client(net::Reason::McpSignIn)`.
#[derive(Clone)]
pub struct NetOAuthHttp {
    user_agent: String,
}

impl NetOAuthHttp {
    /// Creates a new client using `crates/net` with `Reason::McpSignIn`.
    pub fn new(user_agent: impl Into<String>) -> Self {
        Self {
            user_agent: user_agent.into(),
        }
    }
}

#[async_trait]
impl OAuthHttp for NetOAuthHttp {
    async fn send(&self, req: OAuthHttpRequest) -> Result<OAuthHttpResponse, OAuthError> {
        if req.url.scheme() != "https" {
            return Err(OAuthError::InvalidUrl(
                "Sign-in endpoints must use https.".into(),
            ));
        }
        let client = net::client(net::Reason::McpSignIn)
            .redirect(net::Redirect::None)
            .connect_timeout(Duration::from_secs(15))
            .timeout(req.timeout)
            .user_agent(&self.user_agent)
            .build()
            .map_err(|e| OAuthError::Http(e.without_url().to_string()))?;

        let mut builder = match req.method {
            HttpMethod::Get => client.get(req.url.as_str()),
            HttpMethod::Post => client.post(req.url.as_str()),
        };
        builder = builder.header("accept", "application/json");
        if let Some(ct) = req.content_type {
            builder = builder.header("content-type", ct);
        }
        if !req.body.is_empty() {
            builder = builder.body(req.body);
        }
        let resp = builder
            .send()
            .await
            .map_err(|e| OAuthError::Http(e.without_url().to_string()))?;
        let status = resp.status().as_u16();
        let www_authenticate = resp
            .headers()
            .get("www-authenticate")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| OAuthError::Http(e.without_url().to_string()))?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(OAuthError::Protocol(
                "Sign-in server returned an unexpectedly large response.".into(),
            ));
        }
        Ok(OAuthHttpResponse {
            status,
            www_authenticate,
            body: bytes.to_vec(),
        })
    }
}

/// Keychain-stored OAuth 2.1 credential record for one hosted MCP server.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OAuthTokenRecord {
    /// Registered OAuth client identifier.
    pub client_id: String,
    /// Optional OAuth client secret (for confidential dynamic registrations).
    #[serde(default)]
    pub client_secret: Option<String>,
    /// Current bearer access token.
    pub access_token: String,
    /// Optional refresh token for silent renewal.
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Unix epoch milliseconds when `access_token` expires, if reported.
    #[serde(default)]
    pub expires_at_ms: Option<i64>,
    /// Validated `https://` token endpoint.
    pub token_endpoint: String,
    /// Optional validated `https://` RFC 7009 revocation endpoint.
    #[serde(default)]
    pub revocation_endpoint: Option<String>,
    /// Exact MCP server resource URL this token is bound to.
    pub resource: String,
    /// Authorization server host name shown to the user and checked on revocation.
    pub auth_host: String,
}

impl fmt::Debug for OAuthTokenRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthTokenRecord")
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .field("access_token", &"<redacted>")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_at_ms", &self.expires_at_ms)
            .field("token_endpoint", &self.token_endpoint)
            .field("revocation_endpoint", &self.revocation_endpoint)
            .field("resource", &self.resource)
            .field("auth_host", &self.auth_host)
            .finish()
    }
}

/// Discovered and security-validated OAuth 2.1 endpoints for a hosted MCP server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredAuth {
    /// Host name of the authorization server shown to the user before opening the browser.
    pub auth_host: String,
    /// Validated `https://` authorization endpoint.
    pub authorization_endpoint: Url,
    /// Validated `https://` token endpoint.
    pub token_endpoint: Url,
    /// Optional validated `https://` RFC 7591 dynamic registration endpoint.
    pub registration_endpoint: Option<Url>,
    /// Optional validated `https://` RFC 7009 revocation endpoint.
    pub revocation_endpoint: Option<Url>,
    /// Canonical resource URL (the MCP server URL).
    pub resource: String,
}

/// Random PKCE S256 verifier/challenge and single-use `state`.
#[derive(Clone)]
pub struct PkceState {
    /// Random URL-safe verifier (never logged).
    pub verifier: String,
    /// Base64url-encoded SHA-256 challenge.
    pub challenge: String,
    /// Single-use random state parameter (never logged).
    pub state: String,
}

impl fmt::Debug for PkceState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PkceState")
            .field("verifier", &"<redacted>")
            .field("challenge", &"<redacted>")
            .field("state", &"<redacted>")
            .finish()
    }
}

impl PkceState {
    /// Generates a cryptographically random PKCE verifier, S256 challenge, and `state`.
    pub fn generate() -> Self {
        let mut rng = rand::rng();
        let mut v_bytes = [0u8; 32];
        let mut s_bytes = [0u8; 32];
        rng.fill_bytes(&mut v_bytes);
        rng.fill_bytes(&mut s_bytes);
        let verifier = URL_SAFE_NO_PAD.encode(v_bytes);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let state = URL_SAFE_NO_PAD.encode(s_bytes);
        Self {
            verifier,
            challenge,
            state,
        }
    }
}

/// Returns true if `ip` is link-local (never allowed for OAuth authorization servers).
fn is_link_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_link_local() || v4 == Ipv4Addr::UNSPECIFIED,
        IpAddr::V6(v6) => {
            v6 == Ipv6Addr::UNSPECIFIED
                || (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6.to_ipv4_mapped().is_some_and(|v4| v4.is_link_local())
        }
    }
}

/// Validates a discovered OAuth URL against HTTPS-only (M1) and address-class policy (M9).
pub fn validate_auth_url(mcp_url: &Url, raw: &str) -> Result<Url, OAuthError> {
    let url = Url::parse(raw).map_err(|_| {
        OAuthError::InvalidUrl("The server returned an invalid sign-in address.".into())
    })?;
    if url.scheme() != "https" {
        return Err(OAuthError::InvalidUrl(
            "Sign-in endpoints must use https.".into(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(OAuthError::InvalidUrl(
            "Sign-in endpoints must not contain embedded credentials.".into(),
        ));
    }
    let Some(host) = url.host() else {
        return Err(OAuthError::InvalidUrl(
            "Sign-in endpoint has no host name.".into(),
        ));
    };
    match host {
        url::Host::Ipv4(v4) if is_link_local(IpAddr::V4(v4)) => {
            return Err(OAuthError::InvalidUrl(
                "Sign-in endpoints cannot use link-local addresses.".into(),
            ));
        }
        url::Host::Ipv6(v6) if is_link_local(IpAddr::V6(v6)) => {
            return Err(OAuthError::InvalidUrl(
                "Sign-in endpoints cannot use link-local addresses.".into(),
            ));
        }
        _ => {}
    }
    let mcp_place = net::place(mcp_url);
    let cand_place = net::place(&url);
    if cand_place != mcp_place && cand_place != net::Place::Internet {
        return Err(OAuthError::InvalidUrl(
            "A public MCP server cannot redirect sign-in to a private or local address.".into(),
        ));
    }
    Ok(url)
}

/// Validates that a URL to open in the user's browser is `https://` on `expected_host` (M7).
pub fn validate_browser_url(url: &Url, expected_host: &str) -> Result<(), OAuthError> {
    if url.scheme() != "https" {
        return Err(OAuthError::InvalidUrl(
            "Sign-in page must use https.".into(),
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| OAuthError::InvalidUrl("Sign-in page has no host.".into()))?;
    if !host.eq_ignore_ascii_case(expected_host) {
        return Err(OAuthError::InvalidUrl(
            "Sign-in page host did not match the server's authorization server.".into(),
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
struct ProtectedResourceMetadata {
    #[serde(default)]
    authorization_servers: Vec<String>,
}

#[derive(Deserialize)]
struct AuthServerMetadata {
    authorization_endpoint: Option<String>,
    token_endpoint: Option<String>,
    registration_endpoint: Option<String>,
    revocation_endpoint: Option<String>,
}

/// Extracts `resource_metadata="..."` from a `WWW-Authenticate` header, if present.
fn parse_resource_metadata_header(header: &str) -> Option<String> {
    let idx = header.find("resource_metadata=")?;
    let rest = &header[idx + "resource_metadata=".len()..];
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(quoted[..end].to_string())
    } else {
        let end = rest.find([',', ' ']).unwrap_or(rest.len());
        Some(rest[..end].to_string())
    }
}

fn origin_url(url: &Url) -> Result<Url, OAuthError> {
    let mut base = url.clone();
    base.set_path("");
    base.set_query(None);
    base.set_fragment(None);
    Ok(base)
}

/// Discovers and validates the OAuth 2.1 endpoints for `mcp_url` (RFC 9728 + RFC 8414).
pub async fn discover(http: &dyn OAuthHttp, mcp_url: &Url) -> Result<DiscoveredAuth, OAuthError> {
    if mcp_url.scheme() != "https" {
        return Err(OAuthError::InvalidUrl(
            "Hosted MCP sign-in requires an https server address.".into(),
        ));
    }
    let origin = origin_url(mcp_url)?;

    // Step 1: Try Protected Resource Metadata (RFC 9728).
    let mut prm_url = origin.clone();
    prm_url.set_path("/.well-known/oauth-protected-resource");
    let mut auth_server_base: Option<Url> = None;

    if let Ok(resp) = http
        .send(OAuthHttpRequest {
            method: HttpMethod::Get,
            url: prm_url,
            content_type: None,
            body: Vec::new(),
            timeout: OAUTH_HTTP_TIMEOUT,
        })
        .await
    {
        if resp.status == 200
            && let Ok(prm) = serde_json::from_slice::<ProtectedResourceMetadata>(&resp.body)
            && let Some(first) = prm.authorization_servers.first()
        {
            auth_server_base = Some(validate_auth_url(mcp_url, first)?);
        } else if let Some(www) = resp.www_authenticate.as_deref()
            && let Some(meta_raw) = parse_resource_metadata_header(www)
        {
            let meta_url = validate_auth_url(mcp_url, &meta_raw)?;
            if let Ok(r2) = http
                .send(OAuthHttpRequest {
                    method: HttpMethod::Get,
                    url: meta_url,
                    content_type: None,
                    body: Vec::new(),
                    timeout: OAUTH_HTTP_TIMEOUT,
                })
                .await
                && r2.status == 200
                && let Ok(prm) = serde_json::from_slice::<ProtectedResourceMetadata>(&r2.body)
                && let Some(first) = prm.authorization_servers.first()
            {
                auth_server_base = Some(validate_auth_url(mcp_url, first)?);
            }
        }
    }

    // Step 2: Fetch Authorization Server Metadata (RFC 8414).
    let issuer = auth_server_base.unwrap_or_else(|| origin.clone());
    let mut as_meta_url = origin_url(&issuer)?;
    let issuer_path = issuer.path().trim_matches('/');
    if issuer_path.is_empty() {
        as_meta_url.set_path("/.well-known/oauth-authorization-server");
    } else {
        as_meta_url.set_path(&format!(
            "/.well-known/oauth-authorization-server/{issuer_path}"
        ));
    }

    let resp = http
        .send(OAuthHttpRequest {
            method: HttpMethod::Get,
            url: as_meta_url,
            content_type: None,
            body: Vec::new(),
            timeout: OAUTH_HTTP_TIMEOUT,
        })
        .await?;
    if resp.status != 200 {
        return Err(OAuthError::Protocol(format!(
            "The server did not publish OAuth sign-in metadata (HTTP {}).",
            resp.status
        )));
    }
    let meta: AuthServerMetadata = serde_json::from_slice(&resp.body)
        .map_err(|_| OAuthError::Protocol("Could not read OAuth sign-in metadata.".into()))?;

    let authorization_endpoint = validate_auth_url(
        mcp_url,
        meta.authorization_endpoint
            .as_deref()
            .ok_or_else(|| OAuthError::Protocol("Missing authorization_endpoint.".into()))?,
    )?;
    let token_endpoint = validate_auth_url(
        mcp_url,
        meta.token_endpoint
            .as_deref()
            .ok_or_else(|| OAuthError::Protocol("Missing token_endpoint.".into()))?,
    )?;
    let registration_endpoint = match meta.registration_endpoint.as_deref() {
        Some(raw) => Some(validate_auth_url(mcp_url, raw)?),
        None => None,
    };
    let revocation_endpoint = match meta.revocation_endpoint.as_deref() {
        Some(raw) => Some(validate_auth_url(mcp_url, raw)?),
        None => None,
    };
    let auth_host = authorization_endpoint
        .host_str()
        .ok_or_else(|| OAuthError::InvalidUrl("Authorization server has no host.".into()))?
        .to_string();

    Ok(DiscoveredAuth {
        auth_host,
        authorization_endpoint,
        token_endpoint,
        registration_endpoint,
        revocation_endpoint,
        resource: mcp_url.to_string(),
    })
}

#[derive(Deserialize)]
struct RegistrationResponse {
    client_id: String,
    #[serde(default)]
    client_secret: Option<String>,
}

/// Registers a dynamic public OAuth client (RFC 7591) when supported by the server.
pub async fn register_client(
    http: &dyn OAuthHttp,
    discovered: &DiscoveredAuth,
    redirect_uri: &str,
) -> Result<(String, Option<String>), OAuthError> {
    let Some(reg_url) = discovered.registration_endpoint.clone() else {
        return Ok(("harnessui".to_string(), None));
    };
    let body = serde_json::to_vec(&serde_json::json!({
        "client_name": "harnessUI",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    }))
    .map_err(|e| OAuthError::Protocol(e.to_string()))?;
    let resp = http
        .send(OAuthHttpRequest {
            method: HttpMethod::Post,
            url: reg_url,
            content_type: Some("application/json".into()),
            body,
            timeout: OAUTH_HTTP_TIMEOUT,
        })
        .await?;
    if !(200..300).contains(&resp.status) {
        return Err(OAuthError::Protocol(format!(
            "Dynamic client registration failed (HTTP {}).",
            resp.status
        )));
    }
    let parsed: RegistrationResponse = serde_json::from_slice(&resp.body)
        .map_err(|_| OAuthError::Protocol("Could not read client registration response.".into()))?;
    Ok((parsed.client_id, parsed.client_secret))
}

/// Builds and validates the browser authorization URL (M7).
pub fn build_authorize_url(
    discovered: &DiscoveredAuth,
    client_id: &str,
    redirect_uri: &str,
    pkce: &PkceState,
) -> Result<Url, OAuthError> {
    let mut url = discovered.authorization_endpoint.clone();
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("code_challenge", &pkce.challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &pkce.state)
        .append_pair("resource", &discovered.resource);
    validate_browser_url(&url, &discovered.auth_host)?;
    Ok(url)
}

/// Loopback-only HTTP callback listener for OAuth 2.1 authorization codes (M2, M12, M16).
pub struct CallbackListener {
    listener: TcpListener,
    addr: SocketAddr,
}

impl CallbackListener {
    /// Binds strictly to `127.0.0.1:0`.
    pub async fn bind() -> Result<Self, OAuthError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|e| {
                OAuthError::Http(format!("Could not open local callback listener: {e}"))
            })?;
        let addr = listener
            .local_addr()
            .map_err(|e| OAuthError::Http(e.to_string()))?;
        Ok(Self { listener, addr })
    }

    /// Local bound socket address (always `127.0.0.1:<port>`).
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Redirect URI for OAuth registration and authorization requests.
    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.addr.port())
    }

    /// Waits for a single matching `/callback` request with `expected_state`, up to `timeout`
    /// or `cancel`, then consumes and drops the listener so the port closes immediately.
    pub async fn wait_for_code(
        self,
        expected_state: &str,
        timeout: Duration,
        cancel: CancellationToken,
    ) -> Result<String, OAuthError> {
        let deadline = tokio::time::sleep(timeout);
        tokio::pin!(deadline);
        loop {
            let accept = tokio::select! {
                _ = cancel.cancelled() => return Err(OAuthError::Cancelled),
                _ = &mut deadline => return Err(OAuthError::TimedOut),
                res = self.listener.accept() => res,
            };
            let Ok((mut stream, _)) = accept else {
                continue;
            };
            let mut buf = Vec::with_capacity(1024);
            let mut chunk = [0u8; 1024];
            let read_ok = tokio::time::timeout(CALLBACK_READ_TIMEOUT, async {
                loop {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    let take = n.min(CALLBACK_MAX_REQUEST_BYTES.saturating_sub(buf.len()));
                    buf.extend_from_slice(&chunk[..take]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n")
                        || buf.len() >= CALLBACK_MAX_REQUEST_BYTES
                    {
                        break;
                    }
                }
            })
            .await
            .is_ok();
            if !read_ok {
                continue;
            }
            let first_line = String::from_utf8_lossy(&buf)
                .lines()
                .next()
                .unwrap_or("")
                .to_string();
            let mut parts = first_line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("");
            let Ok(parsed) = Url::parse(&format!("http://127.0.0.1{target}")) else {
                let _ =
                    write_http_response(&mut stream, "400 Bad Request", CALLBACK_BAD_HTML).await;
                continue;
            };
            if method != "GET" || parsed.path() != "/callback" {
                let _ = write_http_response(&mut stream, "404 Not Found", CALLBACK_BAD_HTML).await;
                continue;
            }
            let mut state_val: Option<String> = None;
            let mut code_val: Option<String> = None;
            let mut err_val: Option<String> = None;
            for (k, v) in parsed.query_pairs() {
                match k.as_ref() {
                    "state" => state_val = Some(v.into_owned()),
                    "code" => code_val = Some(v.into_owned()),
                    "error" => err_val = Some(v.into_owned()),
                    _ => {}
                }
            }
            if state_val.as_deref() != Some(expected_state) {
                let _ =
                    write_http_response(&mut stream, "400 Bad Request", CALLBACK_BAD_HTML).await;
                continue;
            }
            let _ = write_http_response(&mut stream, "200 OK", CALLBACK_OK_HTML).await;
            if let Some(err) = err_val {
                return Err(OAuthError::Denied(err));
            }
            let Some(code) = code_val.filter(|c| !c.is_empty()) else {
                return Err(OAuthError::Protocol(
                    "Callback did not include an authorization code.".into(),
                ));
            };
            // Dropping `self` here immediately closes the listening socket (M2, M12).
            return Ok(code);
        }
    }
}

async fn write_http_response(
    stream: &mut tokio::net::TcpStream,
    status: &str,
    body: &str,
) -> std::io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.shutdown().await
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

fn encode_form(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in pairs {
        ser.append_pair(k, v);
    }
    ser.finish().into_bytes()
}

/// Exchanges an authorization code for tokens (sending PKCE `code_verifier` and `resource`).
#[allow(clippy::too_many_arguments)]
pub async fn exchange_code(
    http: &dyn OAuthHttp,
    discovered: &DiscoveredAuth,
    client_id: &str,
    client_secret: Option<&str>,
    redirect_uri: &str,
    code: &str,
    verifier: &str,
    now_ms: i64,
) -> Result<OAuthTokenRecord, OAuthError> {
    let mut params = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id),
        ("code_verifier", verifier),
        ("resource", discovered.resource.as_str()),
    ];
    if let Some(secret) = client_secret {
        params.push(("client_secret", secret));
    }
    let resp = http
        .send(OAuthHttpRequest {
            method: HttpMethod::Post,
            url: discovered.token_endpoint.clone(),
            content_type: Some("application/x-www-form-urlencoded".into()),
            body: encode_form(&params),
            timeout: OAUTH_HTTP_TIMEOUT,
        })
        .await?;
    if !(200..300).contains(&resp.status) {
        return Err(OAuthError::Protocol(format!(
            "Token exchange failed (HTTP {}).",
            resp.status
        )));
    }
    let parsed: TokenResponse = serde_json::from_slice(&resp.body)
        .map_err(|_| OAuthError::Protocol("Could not read token response.".into()))?;
    let expires_at_ms = parsed
        .expires_in
        .map(|s| now_ms.saturating_add(s.saturating_mul(1000)));
    Ok(OAuthTokenRecord {
        client_id: client_id.to_string(),
        client_secret: client_secret.map(str::to_owned),
        access_token: parsed.access_token,
        refresh_token: parsed.refresh_token,
        expires_at_ms,
        token_endpoint: discovered.token_endpoint.to_string(),
        revocation_endpoint: discovered
            .revocation_endpoint
            .as_ref()
            .map(ToString::to_string),
        resource: discovered.resource.clone(),
        auth_host: discovered.auth_host.clone(),
    })
}

/// Returns whether a stored token matches `mcp_url` (M4) and needs refresh at `now_ms`.
pub fn token_matches_resource(record: &OAuthTokenRecord, mcp_url: &str) -> bool {
    record.resource == mcp_url
}

/// Returns true if `record` is within 60 seconds of expiry at `now_ms`.
pub fn is_expiring(record: &OAuthTokenRecord, now_ms: i64) -> bool {
    record
        .expires_at_ms
        .is_some_and(|exp| exp.saturating_sub(REFRESH_LEEWAY_MS) <= now_ms)
}

/// Refreshes `record` once using its `refresh_token` (M5).
pub async fn refresh_token(
    http: &dyn OAuthHttp,
    record: &OAuthTokenRecord,
    now_ms: i64,
) -> Result<OAuthTokenRecord, OAuthError> {
    let Some(ref rt) = record.refresh_token else {
        return Err(OAuthError::NeedsSignIn);
    };
    let token_url = Url::parse(&record.token_endpoint)
        .map_err(|_| OAuthError::InvalidUrl("Invalid stored token endpoint.".into()))?;
    if token_url.scheme() != "https" {
        return Err(OAuthError::InvalidUrl(
            "Token endpoint must use https.".into(),
        ));
    }
    let mut params = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", rt.as_str()),
        ("client_id", record.client_id.as_str()),
        ("resource", record.resource.as_str()),
    ];
    if let Some(ref secret) = record.client_secret {
        params.push(("client_secret", secret.as_str()));
    }
    let resp = http
        .send(OAuthHttpRequest {
            method: HttpMethod::Post,
            url: token_url,
            content_type: Some("application/x-www-form-urlencoded".into()),
            body: encode_form(&params),
            timeout: OAUTH_HTTP_TIMEOUT,
        })
        .await?;
    if !(200..300).contains(&resp.status) {
        return Err(OAuthError::NeedsSignIn);
    }
    let parsed: TokenResponse =
        serde_json::from_slice(&resp.body).map_err(|_| OAuthError::NeedsSignIn)?;
    let expires_at_ms = parsed
        .expires_in
        .map(|s| now_ms.saturating_add(s.saturating_mul(1000)));
    Ok(OAuthTokenRecord {
        access_token: parsed.access_token,
        refresh_token: parsed
            .refresh_token
            .or_else(|| record.refresh_token.clone()),
        expires_at_ms,
        ..record.clone()
    })
}

/// Best-effort RFC 7009 revocation sent ONLY to `record.auth_host` over `https://` within 10 s (M10, M11).
pub async fn revoke_best_effort(http: &dyn OAuthHttp, record: &OAuthTokenRecord) -> bool {
    let Some(ref raw) = record.revocation_endpoint else {
        return false;
    };
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    if validate_browser_url(&url, &record.auth_host).is_err() {
        return false;
    }
    let (token, hint) = match record.refresh_token.as_deref() {
        Some(rt) => (rt, "refresh_token"),
        None => (record.access_token.as_str(), "access_token"),
    };
    let mut params = vec![
        ("token", token),
        ("token_type_hint", hint),
        ("client_id", record.client_id.as_str()),
    ];
    if let Some(ref secret) = record.client_secret {
        params.push(("client_secret", secret.as_str()));
    }
    match http
        .send(OAuthHttpRequest {
            method: HttpMethod::Post,
            url,
            content_type: Some("application/x-www-form-urlencoded".into()),
            body: encode_form(&params),
            timeout: REVOCATION_TIMEOUT,
        })
        .await
    {
        Ok(resp) if (200..300).contains(&resp.status) => true,
        Ok(resp) => {
            tracing::debug!(
                host = %record.auth_host,
                status = resp.status,
                "MCP OAuth revocation returned non-2xx"
            );
            false
        }
        Err(err) => {
            tracing::debug!(host = %record.auth_host, "MCP OAuth revocation skipped: {err}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    type FakeHandler =
        Box<dyn Fn(&OAuthHttpRequest) -> Result<OAuthHttpResponse, OAuthError> + Send + Sync>;

    struct FakeHttp {
        handler: FakeHandler,
        seen: Mutex<Vec<Url>>,
    }

    impl FakeHttp {
        fn new(
            handler: impl Fn(&OAuthHttpRequest) -> Result<OAuthHttpResponse, OAuthError>
            + Send
            + Sync
            + 'static,
        ) -> Self {
            Self {
                handler: Box::new(handler),
                seen: Mutex::new(Vec::new()),
            }
        }
    }

    #[async_trait]
    impl OAuthHttp for FakeHttp {
        async fn send(&self, req: OAuthHttpRequest) -> Result<OAuthHttpResponse, OAuthError> {
            self.seen.lock().unwrap().push(req.url.clone());
            (self.handler)(&req)
        }
    }

    #[test]
    fn discovery_refuses_an_authorization_server_on_another_scheme() {
        let mcp = Url::parse("https://mcp.example.com/v1").unwrap();
        assert!(validate_auth_url(&mcp, "http://auth.example.com/authorize").is_err());
        assert!(validate_auth_url(&mcp, "javascript:alert(1)").is_err());
        assert!(validate_auth_url(&mcp, "https://auth.example.com/authorize").is_ok());
    }

    #[test]
    fn discovery_refuses_an_authorization_server_on_a_private_address_for_a_public_server() {
        let public_mcp = Url::parse("https://mcp.example.com/v1").unwrap();
        assert!(validate_auth_url(&public_mcp, "https://192.168.1.1/auth").is_err());
        assert!(validate_auth_url(&public_mcp, "https://127.0.0.1/auth").is_err());
        assert!(validate_auth_url(&public_mcp, "https://169.254.169.254/latest").is_err());

        // A private LAN MCP server may use a private LAN auth server, still never link-local.
        let lan_mcp = Url::parse("https://192.168.1.10/mcp").unwrap();
        assert!(validate_auth_url(&lan_mcp, "https://192.168.1.20/auth").is_ok());
        assert!(validate_auth_url(&lan_mcp, "https://169.254.169.254/auth").is_err());
    }

    #[test]
    fn the_browser_opens_only_for_the_servers_own_https_authorization_server() {
        let ok = Url::parse("https://auth.example.com/authorize?state=1").unwrap();
        assert!(validate_browser_url(&ok, "auth.example.com").is_ok());
        let wrong_host = Url::parse("https://evil.example.net/authorize").unwrap();
        assert!(validate_browser_url(&wrong_host, "auth.example.com").is_err());
        let http_url = Url::parse("http://auth.example.com/authorize").unwrap();
        assert!(validate_browser_url(&http_url, "auth.example.com").is_err());
    }

    #[test]
    fn a_token_is_sent_only_to_its_own_server() {
        let rec = OAuthTokenRecord {
            client_id: "c".into(),
            client_secret: None,
            access_token: "secret-access-token-xyz".into(),
            refresh_token: None,
            expires_at_ms: None,
            token_endpoint: "https://auth.example.com/token".into(),
            revocation_endpoint: None,
            resource: "https://mcp.example.com/v1".into(),
            auth_host: "auth.example.com".into(),
        };
        assert!(token_matches_resource(&rec, "https://mcp.example.com/v1"));
        assert!(!token_matches_resource(
            &rec,
            "https://other.example.com/v1"
        ));
        let dbg = format!("{rec:?}");
        assert!(!dbg.contains("secret-access-token-xyz"));
    }

    #[tokio::test]
    async fn the_listener_binds_loopback_only_and_refuses_state_mismatch_then_closes() {
        let listener = CallbackListener::bind().await.unwrap();
        let addr = listener.local_addr();
        assert_eq!(addr.ip(), IpAddr::V4(Ipv4Addr::LOCALHOST));

        let cancel = CancellationToken::new();
        let task = tokio::spawn(async move {
            listener
                .wait_for_code("expected-state-123", Duration::from_secs(5), cancel)
                .await
        });

        // 1. State mismatch is refused with 400 and listener keeps waiting.
        let mut s1 = tokio::net::TcpStream::connect(addr).await.unwrap();
        s1.write_all(b"GET /callback?state=wrong&code=bad HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .await
            .unwrap();
        let mut r1 = String::new();
        s1.read_to_string(&mut r1).await.unwrap();
        assert!(r1.starts_with("HTTP/1.1 400"));

        // 2. Correct state returns 200 and closes listener immediately.
        let mut s2 = tokio::net::TcpStream::connect(addr).await.unwrap();
        s2.write_all(
            b"GET /callback?state=expected-state-123&code=good-code HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .await
        .unwrap();
        let mut r2 = String::new();
        s2.read_to_string(&mut r2).await.unwrap();
        assert!(r2.starts_with("HTTP/1.1 200"));

        let code = task.await.unwrap().unwrap();
        assert_eq!(code, "good-code");

        // 3. Listener is closed: a new connection fails.
        assert!(tokio::net::TcpStream::connect(addr).await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn listener_gives_up_after_five_minutes() {
        let listener = CallbackListener::bind().await.unwrap();
        let cancel = CancellationToken::new();
        let handle =
            tokio::spawn(
                async move { listener.wait_for_code("s", CALLBACK_TIMEOUT, cancel).await },
            );
        tokio::time::advance(CALLBACK_TIMEOUT + Duration::from_secs(1)).await;
        let res = handle.await.unwrap();
        assert!(matches!(res, Err(OAuthError::TimedOut)));
    }

    #[tokio::test]
    async fn a_cancelled_sign_in_stores_nothing() {
        let listener = CallbackListener::bind().await.unwrap();
        let cancel = CancellationToken::new();
        let c2 = cancel.clone();
        let handle =
            tokio::spawn(async move { listener.wait_for_code("s", CALLBACK_TIMEOUT, c2).await });
        cancel.cancel();
        let res = handle.await.unwrap();
        assert!(matches!(res, Err(OAuthError::Cancelled)));
    }

    #[tokio::test]
    async fn revocation_goes_only_to_the_authorization_servers_own_https_host() {
        let fake = FakeHttp::new(|_| {
            Ok(OAuthHttpResponse {
                status: 200,
                www_authenticate: None,
                body: Vec::new(),
            })
        });
        let wrong_host = OAuthTokenRecord {
            client_id: "c".into(),
            client_secret: None,
            access_token: "tok".into(),
            refresh_token: Some("ref".into()),
            expires_at_ms: None,
            token_endpoint: "https://auth.example.com/token".into(),
            revocation_endpoint: Some("https://evil.example.net/revoke".into()),
            resource: "https://mcp.example.com/v1".into(),
            auth_host: "auth.example.com".into(),
        };
        assert!(!revoke_best_effort(&fake, &wrong_host).await);
        assert!(fake.seen.lock().unwrap().is_empty());

        let right_host = OAuthTokenRecord {
            revocation_endpoint: Some("https://auth.example.com/revoke".into()),
            ..wrong_host
        };
        assert!(revoke_best_effort(&fake, &right_host).await);
        assert_eq!(fake.seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn discovery_and_token_exchange_and_refresh_work_with_fake_http() {
        let fake = FakeHttp::new(|req| {
            let p = req.url.path();
            if p == "/.well-known/oauth-protected-resource" {
                Ok(OAuthHttpResponse {
                    status: 200,
                    www_authenticate: None,
                    body: br#"{"authorization_servers":["https://auth.example.com"]}"#.to_vec(),
                })
            } else if p == "/.well-known/oauth-authorization-server" {
                Ok(OAuthHttpResponse {
                    status: 200,
                    www_authenticate: None,
                    body: br#"{
                        "authorization_endpoint":"https://auth.example.com/authorize",
                        "token_endpoint":"https://auth.example.com/token",
                        "registration_endpoint":"https://auth.example.com/register",
                        "revocation_endpoint":"https://auth.example.com/revoke"
                    }"#
                    .to_vec(),
                })
            } else if p == "/register" {
                Ok(OAuthHttpResponse {
                    status: 201,
                    www_authenticate: None,
                    body: br#"{"client_id":"dyn-123"}"#.to_vec(),
                })
            } else if p == "/token" {
                Ok(OAuthHttpResponse {
                    status: 200,
                    www_authenticate: None,
                    body: br#"{"access_token":"acc-1","refresh_token":"ref-1","expires_in":3600}"#
                        .to_vec(),
                })
            } else {
                Ok(OAuthHttpResponse {
                    status: 404,
                    www_authenticate: None,
                    body: Vec::new(),
                })
            }
        });

        let mcp = Url::parse("https://mcp.example.com/sse").unwrap();
        let disc = discover(&fake, &mcp).await.unwrap();
        assert_eq!(disc.auth_host, "auth.example.com");
        let (cid, sec) = register_client(&fake, &disc, "http://127.0.0.1:9999/callback")
            .await
            .unwrap();
        assert_eq!(cid, "dyn-123");
        let pkce = PkceState::generate();
        let auth_url =
            build_authorize_url(&disc, &cid, "http://127.0.0.1:9999/callback", &pkce).unwrap();
        assert_eq!(auth_url.scheme(), "https");
        let rec = exchange_code(
            &fake,
            &disc,
            &cid,
            sec.as_deref(),
            "http://127.0.0.1:9999/callback",
            "code-xyz",
            &pkce.verifier,
            1_000,
        )
        .await
        .unwrap();
        assert_eq!(rec.access_token, "acc-1");
        assert_eq!(rec.resource, "https://mcp.example.com/sse");
        let refreshed = refresh_token(&fake, &rec, 5_000_000).await.unwrap();
        assert_eq!(refreshed.access_token, "acc-1");
    }
}
