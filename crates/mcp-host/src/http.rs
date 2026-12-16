//! The one HTTP client configuration for remote MCP servers (ARCHITECTURE.md 9.2 "HTTP",
//! 13.6).
//!
//! - **Redirects:** only same-origin 307/308 redirects are followed (they keep the method
//!   and body), so the configured headers, which often carry a token, are never replayed to
//!   another host. rmcp applies such a policy only to its private default client.
//! - **Timeouts:** a connect timeout, and a read timeout longer than the per-call timeout
//!   so a slow tool is ended by the call timeout, not by the socket.
//! - **Size:** rmcp caps JSON bodies at 16 MiB; SSE events are capped here at
//!   [`MAX_SSE_EVENT_BYTES`].
//! - **Proxy:** the system proxy, as for all non-loopback traffic.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use http::{HeaderName, HeaderValue};
use rmcp::model::ClientJsonRpcMessage;
use rmcp::transport::common::client_side_sse::BoxedSseResponse;
use rmcp::transport::streamable_http_client::{
    StreamableHttpClient, StreamableHttpError, StreamableHttpPostResponse,
};

use crate::error::HostError;
use crate::secrets;

/// Connect timeout for remote servers.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Largest server-sent event accepted from a remote server.
pub const MAX_SSE_EVENT_BYTES: usize = 8 * 1024 * 1024;

/// Most redirects followed for one request.
const MAX_REDIRECTS: usize = 5;

/// Wraps a `reqwest::Client` obtained from [`net::NetClient::library_parts`] so every
/// request rmcp's Streamable HTTP transport makes is noted in the contact list first.
#[derive(Clone)]
pub(crate) struct NotingHttpClient {
    inner: reqwest::Client,
    noter: net::Noter,
}

impl NotingHttpClient {
    pub(crate) fn from_net(client: &net::NetClient) -> Self {
        let (inner, noter) = client.library_parts();
        Self { inner, noter }
    }

    fn note_uri(&self, uri: &str) {
        if let Ok(url) = url::Url::parse(uri) {
            self.noter.note(&url);
        }
    }
}

impl StreamableHttpClient for NotingHttpClient {
    type Error = reqwest::Error;

    async fn post_message(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        self.note_uri(&uri);
        self.inner
            .post_message(uri, message, session_id, auth_header, custom_headers)
            .await
    }

    async fn post_message_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        message: ClientJsonRpcMessage,
        session_id: Option<Arc<str>>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
        max_sse_event_size: usize,
    ) -> Result<StreamableHttpPostResponse, StreamableHttpError<Self::Error>> {
        self.note_uri(&uri);
        self.inner
            .post_message_with_max_sse_event_size(
                uri,
                message,
                session_id,
                auth_header,
                custom_headers,
                max_sse_event_size,
            )
            .await
    }

    async fn delete_session(
        &self,
        uri: Arc<str>,
        session_id: Arc<str>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<(), StreamableHttpError<Self::Error>> {
        self.note_uri(&uri);
        self.inner
            .delete_session(uri, session_id, auth_header, custom_headers)
            .await
    }

    async fn get_stream(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
    ) -> Result<BoxedSseResponse, StreamableHttpError<Self::Error>> {
        self.note_uri(&uri);
        self.inner
            .get_stream(uri, session_id, last_event_id, auth_header, custom_headers)
            .await
    }

    async fn get_stream_with_max_sse_event_size(
        &self,
        uri: Arc<str>,
        session_id: Option<Arc<str>>,
        last_event_id: Option<String>,
        auth_header: Option<String>,
        custom_headers: HashMap<HeaderName, HeaderValue>,
        max_sse_event_size: usize,
    ) -> Result<BoxedSseResponse, StreamableHttpError<Self::Error>> {
        self.note_uri(&uri);
        self.inner
            .get_stream_with_max_sse_event_size(
                uri,
                session_id,
                last_event_id,
                auth_header,
                custom_headers,
                max_sse_event_size,
            )
            .await
    }
}

/// Builds the client used for every remote server.
pub(crate) fn build_client(
    call_timeout: Duration,
    user_agent: &str,
) -> Result<NotingHttpClient, HostError> {
    let client = net::client(net::Reason::RemoteMcpServer)
        .redirect(same_origin_redirects())
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(call_timeout + Duration::from_secs(30))
        .pool_max_idle_per_host(0)
        .user_agent(user_agent)
        .build()
        .map_err(|e| HostError::Http(e.without_url().to_string()))?;
    Ok(NotingHttpClient::from_net(&client))
}

/// Follows only same-origin 307 and 308 redirects, at most [`MAX_REDIRECTS`] hops.
/// Anything else is handed back to rmcp as the redirect response, which fails the request.
fn same_origin_redirects() -> net::Redirect {
    net::Redirect::custom(|hop| {
        let keeps_body = matches!(
            hop.status(),
            reqwest::StatusCode::TEMPORARY_REDIRECT | reqwest::StatusCode::PERMANENT_REDIRECT
        );
        let same_origin = hop
            .previous()
            .first()
            .is_some_and(|first| first.origin() == hop.url().origin());
        if !keeps_body || !same_origin {
            net::HopDecision::Stop
        } else if hop.previous().len() > MAX_REDIRECTS {
            net::HopDecision::Error(format!("more than {MAX_REDIRECTS} redirects"))
        } else {
            net::HopDecision::Follow
        }
    })
}

/// The configured URL with secret placeholders resolved.
pub(crate) fn resolve_url(
    url: &str,
    resolver: &dyn Fn(&str) -> Option<String>,
) -> Result<String, HostError> {
    let resolved = secrets::resolve(url, resolver)?;
    crate::config::validate_url(&resolved).map_err(HostError::InvalidConfig)?;
    Ok(resolved.trim().to_owned())
}

/// The configured headers with secret placeholders resolved. Values are marked sensitive
/// so they never appear in debug output.
pub(crate) fn resolve_headers(
    headers: &BTreeMap<String, String>,
    resolver: &dyn Fn(&str) -> Option<String>,
) -> Result<HashMap<HeaderName, HeaderValue>, HostError> {
    let mut out = HashMap::new();
    for (name, value) in headers {
        crate::config::validate_header(name, value).map_err(HostError::InvalidConfig)?;
        let header = HeaderName::from_bytes(name.as_bytes()).map_err(|_| {
            HostError::InvalidConfig(format!("\"{name}\" is not a valid header name"))
        })?;
        let resolved = secrets::resolve(value, resolver)?;
        let mut header_value = HeaderValue::from_str(&resolved).map_err(|_| {
            HostError::InvalidConfig(format!(
                "the value of header \"{name}\" contains characters a header cannot carry"
            ))
        })?;
        header_value.set_sensitive(true);
        out.insert(header, header_value);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keychain(name: &str) -> Option<String> {
        match name {
            "tok" => Some("abc123".into()),
            "nl" => Some("a\nb".into()),
            _ => None,
        }
    }

    #[test]
    fn resolves_header_placeholders_and_marks_them_sensitive() {
        let headers = BTreeMap::from([
            (
                "Authorization".to_owned(),
                "Bearer ${secret:tok}".to_owned(),
            ),
            ("X-Plain".to_owned(), "v".to_owned()),
        ]);
        let resolved = resolve_headers(&headers, &keychain).unwrap();
        let auth = &resolved[&HeaderName::from_static("authorization")];
        assert_eq!(auth.to_str().unwrap(), "Bearer abc123");
        assert!(auth.is_sensitive());
        assert!(!format!("{auth:?}").contains("abc123"));
        // A missing secret, or one that cannot go in a header, is an error.
        let missing = BTreeMap::from([("X".to_owned(), "${secret:nope}".to_owned())]);
        assert!(matches!(
            resolve_headers(&missing, &keychain),
            Err(HostError::Secret(_))
        ));
        let bad = BTreeMap::from([("X".to_owned(), "${secret:nl}".to_owned())]);
        assert!(matches!(
            resolve_headers(&bad, &keychain),
            Err(HostError::InvalidConfig(_))
        ));
        let reserved = BTreeMap::from([("Mcp-Session-Id".to_owned(), "x".to_owned())]);
        assert!(matches!(
            resolve_headers(&reserved, &keychain),
            Err(HostError::InvalidConfig(_))
        ));
    }

    #[test]
    fn resolves_url_placeholders() {
        assert_eq!(
            resolve_url("https://h.example/mcp?key=${secret:tok}", &keychain).unwrap(),
            "https://h.example/mcp?key=abc123"
        );
        assert!(matches!(
            resolve_url("https://h.example/${secret:nope}", &keychain),
            Err(HostError::Secret(_))
        ));
    }

    /// A one-shot HTTP/1.1 server on a loopback port that answers every request with
    /// `status` and `location`, or 200 when `location` is empty. Returns its base URL.
    async fn tiny_server(status: u16, location: String) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buf = vec![0u8; 4096];
                let _ = socket.read(&mut buf).await;
                let response = if location.is_empty() {
                    "HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok".to_owned()
                } else {
                    format!(
                        "HTTP/1.1 {status} Redirect\r\nlocation: {location}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                    )
                };
                let _ = socket.write_all(response.as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn only_same_origin_body_preserving_redirects_are_followed() {
        let client = net::client(net::Reason::RemoteMcpServer)
            .redirect(same_origin_redirects())
            .no_proxy()
            .build()
            .unwrap();
        // Another origin (a different port): not followed, the 307 comes back.
        let target = tiny_server(200, String::new()).await;
        let cross = tiny_server(307, format!("{target}/x")).await;
        let response = client.post(format!("{cross}/mcp")).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 307);
        // A 302 is never followed, even to the same origin.
        let found = tiny_server(302, "/elsewhere".into()).await;
        let response = client.post(format!("{found}/mcp")).send().await.unwrap();
        assert_eq!(response.status().as_u16(), 302);
        // Same origin and a 307: followed. The server redirects every request, so the
        // hop limit ends it with an error rather than a loop.
        let same = tiny_server(307, "/again".into()).await;
        let error = client.post(format!("{same}/mcp")).send().await.unwrap_err();
        assert!(error.is_redirect(), "{error}");
    }

    #[tokio::test]
    async fn an_mcp_post_through_the_wrapper_is_noted() {
        use std::net::{IpAddr, Ipv4Addr, SocketAddr};

        struct ToLoopback;
        impl reqwest::dns::Resolve for ToLoopback {
            fn resolve(&self, _name: reqwest::dns::Name) -> reqwest::dns::Resolving {
                let addrs: reqwest::dns::Addrs = Box::new(std::iter::once(SocketAddr::new(
                    IpAddr::V4(Ipv4Addr::LOCALHOST),
                    0,
                )));
                Box::pin(std::future::ready(Ok(addrs)))
            }
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            if let Ok((mut s, _)) = listener.accept().await {
                let mut buf = vec![0u8; 4096];
                let _ = s.read(&mut buf).await;
                let _ = s
                    .write_all(
                        b"HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                    )
                    .await;
            }
        });

        let log = Arc::new(net::ContactLog::new());
        let net_client = net::client_with_log(net::Reason::RemoteMcpServer, log.clone())
            .no_proxy()
            .dns_resolver(Arc::new(ToLoopback))
            .build()
            .unwrap();
        let wrapped = NotingHttpClient::from_net(&net_client);
        let msg: ClientJsonRpcMessage = serde_json::from_value(serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .unwrap();
        let _ = wrapped
            .post_message(
                Arc::from(format!("http://mcp.noted.test:{port}/mcp?token=secret")),
                msg,
                None,
                None,
                HashMap::new(),
            )
            .await;

        let contacts = log.contacts();
        assert_eq!(contacts.len(), 1, "{contacts:?}");
        assert_eq!(contacts[0].reason, net::Reason::RemoteMcpServer);
        assert_eq!(contacts[0].scheme, "http");
        assert_eq!(contacts[0].host, "mcp.noted.test");
        assert_eq!(contacts[0].port, port);
        let debug = format!("{:?}", contacts[0]);
        assert!(!debug.contains("secret"), "{debug}");
    }

    #[test]
    fn the_client_builds() {
        build_client(Duration::from_secs(300), "test-agent/1").unwrap();
    }
}
