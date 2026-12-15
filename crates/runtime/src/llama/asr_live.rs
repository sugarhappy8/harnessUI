//! Live speech-to-text over llama-server's loopback WebSocket endpoint (0.5.0 D7.2):
//! `ws://127.0.0.1:<port>/v1/realtime?intent=transcription`.
//!
//! Protocol verified against the pinned llama.cpp build (`tools/server/server-context.cpp`,
//! `ws_realtime`):
//! - Loopback only (`127.0.0.1`). The per-launch API key is sent in the HTTP upgrade
//!   `Authorization: Bearer <key>` header and never placed in the URL, stored on the session,
//!   or written to logs/`Debug` output.
//! - On connect, the server answers `session.created` or `error` (for example when the loaded
//!   speech model does not support realtime streaming).
//! - Client appends 16-bit little-endian mono PCM at 16 kHz base64-encoded in
//!   `input_audio_buffer.append` events, bounded to [`MAX_CHUNK_BYTES`] (64 KiB) per chunk and
//!   [`MAX_SESSION_AUDIO_BYTES`] (60 seconds of 16 kHz mono PCM16) per session.
//! - Server emits `conversation.item.input_audio_transcription.delta` events with partial text,
//!   forwarded as [`LiveEvent::Delta`].
//! - Client ends the utterance with `input_audio_buffer.commit` (`"final": true`); server
//!   drains and emits `conversation.item.input_audio_transcription.completed` with the final
//!   transcript (cleaned through [`super::asr::clean_transcript`]).
//! - Connection handshake times out after [`CONNECT_TIMEOUT`] (5 s), and an idle session with
//!   no server event times out after [`IDLE_TIMEOUT`] (10 s).

use std::fmt;
use std::time::Duration;

use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use super::asr::clean_transcript;

/// Endpoint path and query string required for live transcription.
pub const REALTIME_PATH: &str = "/v1/realtime?intent=transcription";

/// Maximum PCM bytes accepted per `append` call (64 KiB).
pub const MAX_CHUNK_BYTES: usize = 64 * 1024;

/// Maximum PCM bytes accepted over one session: 60 seconds of 16 kHz, mono, 16-bit PCM.
pub const MAX_SESSION_AUDIO_BYTES: usize = 60 * 16_000 * 2;

/// Handshake and initial `session.created` timeout (5 s).
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum wait between server events before declaring the session stuck (10 s).
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(10);

/// Cap on a single WebSocket message read from the local server.
const MAX_WS_MESSAGE_BYTES: usize = 2 * 1024 * 1024;

/// Configurable timeouts for [`LiveSession::connect_with_config`].
#[derive(Clone, Copy, Debug)]
pub struct LiveConfig {
    /// Maximum time to open the loopback WebSocket and receive `session.created`.
    pub connect_timeout: Duration,
    /// Maximum time without a server event before ending the session.
    pub idle_timeout: Duration,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            connect_timeout: CONNECT_TIMEOUT,
            idle_timeout: IDLE_TIMEOUT,
        }
    }
}

/// Incremental output emitted while a [`LiveSession`] is active.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveEvent {
    /// Additional transcript text emitted by the server before commit.
    Delta(String),
}

/// Why a live transcription session failed. Never contains the API key, audio, or transcript.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LiveError {
    /// The target URL was not a valid loopback `http://127.0.0.1:<port>` address.
    #[error("live transcription refused a non-loopback address")]
    NotLoopback,
    /// The API key was empty or invalid as an HTTP header value.
    #[error("live transcription requires a valid per-launch key")]
    InvalidKey,
    /// The server rejected the WebSocket upgrade with HTTP 401.
    #[error("llama-server refused the live transcription key")]
    Unauthorized,
    /// The chunk exceeded [`MAX_CHUNK_BYTES`] or was not 16-bit aligned.
    #[error("audio chunk exceeds the 64 KiB limit or is not 16-bit PCM")]
    ChunkTooLarge,
    /// The session exceeded [`MAX_SESSION_AUDIO_BYTES`] (60 seconds).
    #[error("live transcription session exceeded the 60-second limit")]
    SessionTooLong,
    /// Connecting or waiting for `session.created` timed out.
    #[error("live transcription timed out while connecting")]
    ConnectTimeout,
    /// No server event arrived within [`LiveConfig::idle_timeout`].
    #[error("live transcription timed out waiting for the server")]
    IdleTimeout,
    /// The server returned an `error` event (e.g. model does not support realtime ASR).
    #[error("llama-server live transcription error: {0}")]
    Server(String),
    /// The WebSocket closed or failed before a completed transcript arrived.
    #[error("live transcription connection closed: {0}")]
    Transport(String),
}

enum Outbound {
    Append(String),
    Commit,
    Cancel,
}

/// An active loopback WebSocket live-transcription session.
pub struct LiveSession {
    outbound: mpsc::UnboundedSender<Outbound>,
    outcome: oneshot::Receiver<Result<String, LiveError>>,
    sent_bytes: usize,
}

impl fmt::Debug for LiveSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LiveSession")
            .field("sent_bytes", &self.sent_bytes)
            .finish()
    }
}

/// Parses `http://127.0.0.1:<port>` and returns `(port, ws_url)`. Refuses anything else.
fn parse_loopback_ws(base_url: &str) -> Result<(u16, String), LiveError> {
    let parsed = reqwest::Url::parse(base_url).map_err(|_| LiveError::NotLoopback)?;
    if parsed.scheme() != "http" || parsed.host_str() != Some("127.0.0.1") {
        return Err(LiveError::NotLoopback);
    }
    let port = parsed.port().ok_or(LiveError::NotLoopback)?;
    Ok((port, format!("ws://127.0.0.1:{port}{REALTIME_PATH}")))
}

impl LiveSession {
    /// Connects to llama-server's loopback realtime transcription endpoint with default limits.
    pub async fn connect(
        base_url: &str,
        api_key: &str,
        deltas: mpsc::UnboundedSender<LiveEvent>,
    ) -> Result<Self, LiveError> {
        Self::connect_with_config(base_url, api_key, deltas, LiveConfig::default()).await
    }

    /// Connects with explicit timeouts (used by unit tests with short deadlines).
    pub async fn connect_with_config(
        base_url: &str,
        api_key: &str,
        deltas: mpsc::UnboundedSender<LiveEvent>,
        config: LiveConfig,
    ) -> Result<Self, LiveError> {
        if api_key.is_empty() || api_key.chars().any(|c| c.is_control()) {
            return Err(LiveError::InvalidKey);
        }
        let (port, ws_url) = parse_loopback_ws(base_url)?;
        let mut request = ws_url
            .into_client_request()
            .map_err(|e| LiveError::Transport(e.to_string()))?;
        let auth = http::HeaderValue::from_str(&format!("Bearer {api_key}"))
            .map_err(|_| LiveError::InvalidKey)?;
        request
            .headers_mut()
            .insert(http::header::AUTHORIZATION, auth);

        let ws_cfg = WebSocketConfig::default()
            .max_message_size(Some(MAX_WS_MESSAGE_BYTES))
            .max_frame_size(Some(MAX_WS_MESSAGE_BYTES));

        let connect_fut = async {
            let stream = TcpStream::connect(("127.0.0.1", port))
                .await
                .map_err(|e| LiveError::Transport(e.to_string()))?;
            let (mut socket, _) =
                tokio_tungstenite::client_async_with_config(request, stream, Some(ws_cfg))
                    .await
                    .map_err(|err| match err {
                        tokio_tungstenite::tungstenite::Error::Http(resp)
                            if resp.status().as_u16() == 401 =>
                        {
                            LiveError::Unauthorized
                        }
                        other => LiveError::Transport(other.to_string()),
                    })?;

            // Wait for `session.created` (or an immediate `error` when the model cannot stream).
            loop {
                match socket.next().await {
                    Some(Ok(Message::Text(text))) => {
                        let ev: Value = serde_json::from_str(&text).map_err(|e| {
                            LiveError::Transport(format!("invalid event JSON: {e}"))
                        })?;
                        match ev.get("type").and_then(Value::as_str) {
                            Some("session.created") => break,
                            Some("error") => {
                                let msg = ev
                                    .pointer("/error/message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("realtime transcription refused")
                                    .to_owned();
                                return Err(LiveError::Server(msg));
                            }
                            _ => continue,
                        }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Close(_))) | None => {
                        return Err(LiveError::Transport(
                            "server closed before session.created".into(),
                        ));
                    }
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => return Err(LiveError::Transport(e.to_string())),
                }
            }
            Ok(socket)
        };

        let socket = tokio::time::timeout(config.connect_timeout, connect_fut)
            .await
            .map_err(|_| LiveError::ConnectTimeout)??;

        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Outbound>();
        let (done_tx, done_rx) = oneshot::channel::<Result<String, LiveError>>();
        let idle = config.idle_timeout;

        tokio::spawn(async move {
            let (mut sink, mut stream) = socket.split();
            let mut accumulated = String::new();
            let mut committed = false;

            let result: Result<String, LiveError> = loop {
                tokio::select! {
                    biased;
                    cmd = out_rx.recv(), if !committed => {
                        match cmd {
                            Some(Outbound::Append(b64)) => {
                                let payload = json!({
                                    "type": "input_audio_buffer.append",
                                    "audio": b64,
                                });
                                if let Err(e) = sink.send(Message::text(payload.to_string())).await {
                                    break Err(LiveError::Transport(e.to_string()));
                                }
                            }
                            Some(Outbound::Commit) => {
                                committed = true;
                                let payload = json!({
                                    "type": "input_audio_buffer.commit",
                                    "final": true,
                                });
                                if let Err(e) = sink.send(Message::text(payload.to_string())).await {
                                    break Err(LiveError::Transport(e.to_string()));
                                }
                            }
                            Some(Outbound::Cancel) | None => {
                                let _ = sink.close().await;
                                break Err(LiveError::Transport("cancelled".into()));
                            }
                        }
                    }
                    incoming = tokio::time::timeout(idle, stream.next()) => {
                        match incoming {
                            Err(_) => {
                                let _ = sink.close().await;
                                break Err(LiveError::IdleTimeout);
                            }
                            Ok(Some(Ok(Message::Text(text)))) => {
                                let Ok(ev) = serde_json::from_str::<Value>(&text) else {
                                    continue;
                                };
                                match ev.get("type").and_then(Value::as_str) {
                                    Some("conversation.item.input_audio_transcription.delta") => {
                                        if let Some(delta) = ev.get("delta").and_then(Value::as_str)
                                            && !delta.is_empty()
                                        {
                                            accumulated.push_str(delta);
                                            let _ = deltas.send(LiveEvent::Delta(delta.to_owned()));
                                        }
                                    }
                                    Some("conversation.item.input_audio_transcription.completed") => {
                                        let raw = ev
                                            .get("transcript")
                                            .and_then(Value::as_str)
                                            .unwrap_or(&accumulated);
                                        let _ = sink.close().await;
                                        break Ok(clean_transcript(raw));
                                    }
                                    Some("error") => {
                                        let msg = ev
                                            .pointer("/error/message")
                                            .and_then(Value::as_str)
                                            .unwrap_or("server error")
                                            .to_owned();
                                        let _ = sink.close().await;
                                        break Err(LiveError::Server(msg));
                                    }
                                    _ => {}
                                }
                            }
                            Ok(Some(Ok(Message::Ping(payload)))) => {
                                let _ = sink.send(Message::Pong(payload)).await;
                            }
                            Ok(Some(Ok(Message::Pong(_) | Message::Binary(_) | Message::Frame(_)))) => {}
                            Ok(Some(Ok(Message::Close(_)))) | Ok(None) => {
                                if committed && !accumulated.is_empty() {
                                    break Ok(clean_transcript(&accumulated));
                                }
                                break Err(LiveError::Transport("server closed connection".into()));
                            }
                            Ok(Some(Err(e))) => {
                                break Err(LiveError::Transport(e.to_string()));
                            }
                        }
                    }
                }
            };
            let _ = done_tx.send(result);
        });

        Ok(Self {
            outbound: out_tx,
            outcome: done_rx,
            sent_bytes: 0,
        })
    }

    /// Appends a 16-bit mono 16 kHz PCM chunk (at most [`MAX_CHUNK_BYTES`]).
    pub fn append(&mut self, pcm16: &[u8]) -> Result<(), LiveError> {
        if pcm16.is_empty() {
            return Ok(());
        }
        if pcm16.len() > MAX_CHUNK_BYTES || !pcm16.len().is_multiple_of(2) {
            return Err(LiveError::ChunkTooLarge);
        }
        let next_total = self.sent_bytes.saturating_add(pcm16.len());
        if next_total > MAX_SESSION_AUDIO_BYTES {
            return Err(LiveError::SessionTooLong);
        }
        self.sent_bytes = next_total;
        let encoded = base64::engine::general_purpose::STANDARD.encode(pcm16);
        self.outbound
            .send(Outbound::Append(encoded))
            .map_err(|_| LiveError::Transport("session already ended".into()))
    }

    /// Commits the utterance and waits for the cleaned final transcript.
    pub async fn commit(self) -> Result<String, LiveError> {
        let _ = self.outbound.send(Outbound::Commit);
        self.outcome
            .await
            .map_err(|_| LiveError::Transport("session task ended".into()))?
    }

    /// Cancels the session and closes the WebSocket without waiting.
    pub fn cancel(self) {
        let _ = self.outbound.send(Outbound::Cancel);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};

    use super::*;

    async fn spawn_fake_ws<F, Fut>(
        expected_key: String,
        seen_auth: Arc<Mutex<Option<String>>>,
        seen_uri: Arc<Mutex<Option<String>>>,
        handler: F,
    ) -> (String, tokio::task::JoinHandle<()>)
    where
        F: FnOnce(tokio_tungstenite::WebSocketStream<TcpStream>) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let handle = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let auth_slot = seen_auth.clone();
            let uri_slot = seen_uri.clone();
            let accepted = tokio_tungstenite::accept_hdr_async(
                stream,
                #[allow(clippy::result_large_err)]
                move |req: &Request, resp: Response| {
                    *uri_slot.lock().unwrap() = Some(req.uri().to_string());
                    let auth = req
                        .headers()
                        .get(http::header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    *auth_slot.lock().unwrap() = auth.clone();
                    if auth.as_deref() != Some(&format!("Bearer {expected_key}")) {
                        let mut err = http::Response::builder()
                            .status(401)
                            .body(Some("unauthorized".into()))
                            .unwrap();
                        let _ = err.headers_mut();
                        return Err(err);
                    }
                    Ok(resp)
                },
            )
            .await;
            if let Ok(ws) = accepted {
                handler(ws).await;
            }
        });
        (format!("http://127.0.0.1:{port}"), handle)
    }

    #[tokio::test]
    async fn the_key_goes_in_the_header_and_never_in_logs() {
        let secret = "super-secret-per-launch-key-987654";
        let seen_auth = Arc::new(Mutex::new(None));
        let seen_uri = Arc::new(Mutex::new(None));
        let (base_url, server) = spawn_fake_ws(
            secret.to_owned(),
            seen_auth.clone(),
            seen_uri.clone(),
            |mut ws| async move {
                ws.send(Message::text(
                    json!({"type": "session.created", "session": {"id": "sess_1"}}).to_string(),
                ))
                .await
                .unwrap();
                let _ = ws.next().await;
                let _ = ws.close(None).await;
            },
        )
        .await;

        let (tx, _rx) = mpsc::unbounded_channel();
        let session = LiveSession::connect(&base_url, secret, tx)
            .await
            .expect("connect");

        let debug_str = format!("{session:?}");
        assert!(
            !debug_str.contains(secret),
            "Debug output must never leak the key: {debug_str}"
        );
        assert_eq!(
            seen_auth.lock().unwrap().as_deref(),
            Some(&format!("Bearer {secret}")[..])
        );
        let uri = seen_uri.lock().unwrap().clone().expect("uri");
        assert_eq!(uri, REALTIME_PATH);
        assert!(!uri.contains(secret));

        session.cancel();
        let _ = server.await;
    }

    #[tokio::test]
    async fn a_chunk_over_the_limit_is_refused() {
        let seen_auth = Arc::new(Mutex::new(None));
        let seen_uri = Arc::new(Mutex::new(None));
        let (base_url, server) =
            spawn_fake_ws("k".into(), seen_auth, seen_uri, |mut ws| async move {
                ws.send(Message::text(
                    json!({"type": "session.created"}).to_string(),
                ))
                .await
                .unwrap();
                let _ = ws.next().await;
            })
            .await;

        let (tx, _rx) = mpsc::unbounded_channel();
        let mut session = LiveSession::connect(&base_url, "k", tx)
            .await
            .expect("connect");

        let too_big = vec![0u8; MAX_CHUNK_BYTES + 2];
        assert_eq!(session.append(&too_big), Err(LiveError::ChunkTooLarge));
        // Odd byte count (not 16-bit PCM) is also refused.
        assert_eq!(session.append(&[0u8; 3]), Err(LiveError::ChunkTooLarge));
        // Exact 64 KiB boundary succeeds.
        assert!(session.append(&vec![0u8; MAX_CHUNK_BYTES]).is_ok());

        session.cancel();
        let _ = server.await;
    }

    #[tokio::test]
    async fn no_event_for_ten_seconds_ends_the_session() {
        let seen_auth = Arc::new(Mutex::new(None));
        let seen_uri = Arc::new(Mutex::new(None));
        let (base_url, _server) =
            spawn_fake_ws("k".into(), seen_auth, seen_uri, |mut ws| async move {
                ws.send(Message::text(
                    json!({"type": "session.created"}).to_string(),
                ))
                .await
                .unwrap();
                // Stay silent past the idle deadline.
                tokio::time::sleep(Duration::from_secs(30)).await;
            })
            .await;

        let (tx, _rx) = mpsc::unbounded_channel();
        // Verify default idle constant is 10 s while running the test quickly with 120 ms.
        assert_eq!(IDLE_TIMEOUT, Duration::from_secs(10));
        let session = LiveSession::connect_with_config(
            &base_url,
            "k",
            tx,
            LiveConfig {
                connect_timeout: Duration::from_secs(2),
                idle_timeout: Duration::from_millis(120),
            },
        )
        .await
        .expect("connect");

        let err = session.commit().await.expect_err("must time out");
        assert_eq!(err, LiveError::IdleTimeout);
    }

    #[tokio::test]
    async fn streams_deltas_and_returns_final_transcript() {
        let seen_auth = Arc::new(Mutex::new(None));
        let seen_uri = Arc::new(Mutex::new(None));
        let (base_url, server) =
            spawn_fake_ws("k".into(), seen_auth, seen_uri, |mut ws| async move {
                ws.send(Message::text(
                    json!({"type": "session.created"}).to_string(),
                ))
                .await
                .unwrap();
                // Expect append
                let msg = ws.next().await.unwrap().unwrap().into_text().unwrap();
                let ev: Value = serde_json::from_str(&msg).unwrap();
                assert_eq!(ev["type"], "input_audio_buffer.append");
                ws.send(Message::text(
                    json!({
                        "type": "conversation.item.input_audio_transcription.delta",
                        "delta": "Hello "
                    })
                    .to_string(),
                ))
                .await
                .unwrap();
                // Expect commit
                let msg = ws.next().await.unwrap().unwrap().into_text().unwrap();
                let ev: Value = serde_json::from_str(&msg).unwrap();
                assert_eq!(ev["type"], "input_audio_buffer.commit");
                assert_eq!(ev["final"], true);
                ws.send(Message::text(
                    json!({
                        "type": "conversation.item.input_audio_transcription.delta",
                        "delta": "world."
                    })
                    .to_string(),
                ))
                .await
                .unwrap();
                ws.send(Message::text(
                    json!({
                        "type": "conversation.item.input_audio_transcription.completed",
                        "transcript": "language English<asr_text>Hello world."
                    })
                    .to_string(),
                ))
                .await
                .unwrap();
            })
            .await;

        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut session = LiveSession::connect(&base_url, "k", tx)
            .await
            .expect("connect");
        session.append(&[0u8; 3200]).expect("append");
        let final_text = session.commit().await.expect("commit");
        assert_eq!(final_text, "Hello world.");

        let mut deltas = Vec::new();
        while let Ok(LiveEvent::Delta(d)) = rx.try_recv() {
            deltas.push(d);
        }
        assert_eq!(deltas, vec!["Hello ", "world."]);
        let _ = server.await;
    }

    #[tokio::test]
    async fn rejects_non_loopback_and_bad_key() {
        let (tx, _rx) = mpsc::unbounded_channel();
        assert_eq!(
            LiveSession::connect("http://192.168.1.10:8080", "k", tx.clone())
                .await
                .unwrap_err(),
            LiveError::NotLoopback
        );
        assert_eq!(
            LiveSession::connect("http://127.0.0.1:8080", "", tx)
                .await
                .unwrap_err(),
            LiveError::InvalidKey
        );
    }
}
