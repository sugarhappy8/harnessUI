//! Embeddings and reranking client for a managed `llama-server` (0.6.5 C1.4, C1.10).
//!
//! Talks only to the loopback server started by `runtime::start` using
//! [`loopback_client_builder`]:
//! - `POST /v1/embeddings` with `{"input": [...]}` (at most [`EMBED_BATCH_MAX`] inputs); each
//!   returned vector is L2-normalised in Rust so cosine similarity is a dot product.
//! - `POST /v1/rerank` with `{"query": ..., "documents": [...]}`; returns `(index, score)`
//!   pairs sorted highest score first.
//!
//! Privacy: errors carry only the HTTP status or the server's own bounded error words, never
//! the passages, query or API key sent in the request.

use std::time::Duration;

use reqwest::{Response, StatusCode};
use serde_json::{Value, json};

use super::server::loopback_client_builder;
use super::tts::{bounded, error_message};

/// Embeddings endpoint on `llama-server`.
const EMBED_PATH: &str = "/v1/embeddings";

/// Reranking endpoint on `llama-server`.
const RERANK_PATH: &str = "/v1/rerank";

/// Maximum inputs allowed per embeddings call.
pub const EMBED_BATCH_MAX: usize = 16;

/// Default per-request timeout (covers slow CPU-only embedding).
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// Largest response accepted from `/v1/embeddings` or `/v1/rerank`.
pub const MAX_REPLY_BYTES: usize = 8 * 1024 * 1024;

/// How much of an error body is read before stopping.
const MAX_ERROR_BYTES: usize = 64 * 1024;

/// Phrases `llama-server` uses when an input exceeds the model's context or batch limit.
const INPUT_TOO_LONG_PHRASES: &[&str] = &[
    "too large",
    "too long",
    "exceeds",
    "n_ctx",
    "n_ubatch",
    "physical batch",
    "context size",
    "input is larger",
];

/// Why an embeddings or reranking call failed. Never holds the passages, query or API key.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EmbedError {
    /// The server refused the per-launch API key (HTTP 401).
    #[error("llama-server refused the key")]
    Unauthorized,
    /// An input exceeded the model's token or batch limit so the caller can shorten it.
    #[error("input is too long for the library model")]
    InputTooLong,
    /// The caller sent more than [`EMBED_BATCH_MAX`] inputs or the reply exceeded [`MAX_REPLY_BYTES`].
    #[error("embedding request or reply exceeded size limit")]
    TooLarge,
    /// The server has no embeddings or reranking endpoint (HTTP 404).
    #[error("llama-server has no library endpoint")]
    NotFound,
    /// The request timed out before a complete answer arrived.
    #[error("the library model request timed out")]
    Timeout,
    /// Another non-success HTTP status, carrying only the server's own bounded message.
    #[error("llama-server answered HTTP {status}: {message}")]
    Server {
        /// HTTP status code.
        status: u16,
        /// Bounded server error message.
        message: String,
    },
    /// Transport failure or malformed JSON reply.
    #[error("the request to llama-server failed: {0}")]
    Transport(String),
}

/// Embeds up to [`EMBED_BATCH_MAX`] texts on a managed `llama-server` and returns one
/// L2-normalised vector per input, in the same order as `texts`.
pub async fn embed(
    base_url: &str,
    api_key: &str,
    texts: &[String],
    timeout: Duration,
) -> Result<Vec<Vec<f32>>, EmbedError> {
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    if texts.len() > EMBED_BATCH_MAX {
        return Err(EmbedError::TooLarge);
    }
    let body = post_json(
        base_url,
        EMBED_PATH,
        api_key,
        &json!({ "input": texts }),
        timeout,
    )
    .await?;
    parse_embeddings(&body, texts.len())
}

/// Scores `documents` against `query` on a managed reranking `llama-server` and returns
/// `(index, score)` pairs sorted highest score first.
pub async fn rerank(
    base_url: &str,
    api_key: &str,
    query: &str,
    documents: &[String],
    timeout: Duration,
) -> Result<Vec<(usize, f32)>, EmbedError> {
    if documents.is_empty() {
        return Ok(Vec::new());
    }
    let payload = json!({
        "query": query,
        "documents": documents,
    });
    let body = post_json(base_url, RERANK_PATH, api_key, &payload, timeout).await?;
    parse_rerank(&body, documents.len())
}

/// L2-normalises `vec` in place. Leaves a zero vector unchanged.
pub fn normalize_l2(vec: &mut [f32]) {
    let sum_sq: f64 = vec.iter().map(|&v| f64::from(v) * f64::from(v)).sum();
    let norm = sum_sq.sqrt();
    if norm > 0.0 && norm.is_finite() {
        let inv = 1.0 / norm;
        for v in vec.iter_mut() {
            *v = (f64::from(*v) * inv) as f32;
        }
    }
}

async fn post_json(
    base_url: &str,
    path: &str,
    api_key: &str,
    payload: &Value,
    timeout: Duration,
) -> Result<Vec<u8>, EmbedError> {
    let client = loopback_client_builder()
        .timeout(timeout)
        .build()
        .map_err(|e| EmbedError::Transport(format!("could not create the HTTP client: {e}")))?;
    let response = client
        .post(format!("{base_url}{path}"))
        .bearer_auth(api_key)
        .json(payload)
        .send()
        .await
        .map_err(transport_error)?;
    let status = response.status();
    if !status.is_success() {
        return Err(status_error(response).await);
    }
    read_body(response, MAX_REPLY_BYTES, false).await
}

fn parse_embeddings(body: &[u8], expected: usize) -> Result<Vec<Vec<f32>>, EmbedError> {
    let root: Value = serde_json::from_slice(body)
        .map_err(|e| EmbedError::Transport(format!("unexpected JSON: {e}")))?;
    let data = root
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| EmbedError::Transport("embeddings reply has no data array".to_owned()))?;
    if data.len() != expected {
        return Err(EmbedError::Transport(format!(
            "embeddings reply returned {} vectors for {expected} inputs",
            data.len()
        )));
    }
    let mut slots: Vec<Option<Vec<f32>>> = vec![None; expected];
    let mut width: Option<usize> = None;
    for (fallback_idx, item) in data.iter().enumerate() {
        let idx = item
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(fallback_idx);
        if idx >= expected {
            return Err(EmbedError::Transport(
                "embeddings reply returned an out-of-range index".to_owned(),
            ));
        }
        let raw = item
            .get("embedding")
            .and_then(Value::as_array)
            .ok_or_else(|| EmbedError::Transport("embedding item missing vector".to_owned()))?;
        if raw.is_empty() {
            return Err(EmbedError::Transport(
                "embedding vector is empty".to_owned(),
            ));
        }
        let mut vec = Vec::with_capacity(raw.len());
        for num in raw {
            let f = num.as_f64().ok_or_else(|| {
                EmbedError::Transport("embedding entry is not a number".to_owned())
            })? as f32;
            if !f.is_finite() {
                return Err(EmbedError::Transport(
                    "embedding vector contains a non-finite value".to_owned(),
                ));
            }
            vec.push(f);
        }
        if let Some(w) = width {
            if vec.len() != w {
                return Err(EmbedError::Transport(
                    "embedding vectors in one batch have different widths".to_owned(),
                ));
            }
        } else {
            width = Some(vec.len());
        }
        normalize_l2(&mut vec);
        slots[idx] = Some(vec);
    }
    slots
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| EmbedError::Transport("embeddings reply skipped an index".to_owned()))
}

fn parse_rerank(body: &[u8], doc_count: usize) -> Result<Vec<(usize, f32)>, EmbedError> {
    let root: Value = serde_json::from_slice(body)
        .map_err(|e| EmbedError::Transport(format!("unexpected JSON: {e}")))?;
    let results = root
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| EmbedError::Transport("rerank reply has no results array".to_owned()))?;
    let mut out = Vec::with_capacity(results.len());
    for item in results {
        let Some(idx) = item
            .get("index")
            .and_then(Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&i| i < doc_count)
        else {
            continue;
        };
        let score = item
            .get("relevance_score")
            .or_else(|| item.get("score"))
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .ok_or_else(|| EmbedError::Transport("rerank item missing score".to_owned()))?;
        out.push((idx, score));
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    Ok(out)
}

async fn status_error(response: Response) -> EmbedError {
    let status = response.status().as_u16();
    match read_body(response, MAX_ERROR_BYTES, true).await {
        Ok(body) => classify(status, &error_message(status, &body)),
        Err(error) => error,
    }
}

fn classify(status: u16, message: &str) -> EmbedError {
    if status == StatusCode::UNAUTHORIZED.as_u16() {
        return EmbedError::Unauthorized;
    }
    if status == StatusCode::NOT_FOUND.as_u16() {
        return EmbedError::NotFound;
    }
    let lower = message.to_ascii_lowercase();
    if status == StatusCode::PAYLOAD_TOO_LARGE.as_u16()
        || INPUT_TOO_LONG_PHRASES.iter().any(|p| lower.contains(p))
    {
        return EmbedError::InputTooLong;
    }
    EmbedError::Server {
        status,
        message: message.to_owned(),
    }
}

async fn read_body(mut response: Response, cap: usize, cut: bool) -> Result<Vec<u8>, EmbedError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        let room = cap.saturating_sub(body.len());
        if chunk.len() > room {
            if cut {
                body.extend_from_slice(&chunk[..room]);
                break;
            }
            return Err(EmbedError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn transport_error(error: reqwest::Error) -> EmbedError {
    if error.is_timeout() {
        return EmbedError::Timeout;
    }
    let error = error.without_url();
    let mut message = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        let text = cause.to_string();
        if !message.contains(&text) {
            message.push_str(": ");
            message.push_str(&text);
        }
        source = cause.source();
    }
    EmbedError::Transport(bounded(&message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn mock_server(status: &str, body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let status = status.to_owned();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut req = vec![0u8; 8192];
            let _ = stream.read(&mut req).await;
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn embed_normalizes_and_orders_by_index() {
        let url = mock_server(
            "200 OK",
            json!({
                "data": [
                    { "index": 1, "embedding": [0.0, 5.0] },
                    { "index": 0, "embedding": [3.0, 4.0] }
                ]
            })
            .to_string(),
        )
        .await;
        let out = embed(
            &url,
            "secret-key",
            &["first".into(), "second".into()],
            Duration::from_secs(5),
        )
        .await
        .expect("embed");
        assert_eq!(out.len(), 2);
        assert!((out[0][0] - 0.6).abs() < 1e-5);
        assert!((out[0][1] - 0.8).abs() < 1e-5);
        assert!((out[1][0] - 0.0).abs() < 1e-5);
        assert!((out[1][1] - 1.0).abs() < 1e-5);
    }

    #[tokio::test]
    async fn embed_refuses_over_batch_limit_without_network() {
        let texts: Vec<String> = (0..=EMBED_BATCH_MAX).map(|i| format!("t{i}")).collect();
        let err = embed("http://127.0.0.1:1", "k", &texts, Duration::from_secs(1))
            .await
            .expect_err("too many");
        assert_eq!(err, EmbedError::TooLarge);
    }

    #[tokio::test]
    async fn embed_maps_401_and_input_too_long_without_leaking_text() {
        let url = mock_server(
            "401 Unauthorized",
            json!({"error": {"message": "Invalid API Key"}}).to_string(),
        )
        .await;
        let err = embed(
            &url,
            "k",
            &["TOP_SECRET_PASSAGE".into()],
            Duration::from_secs(5),
        )
        .await
        .expect_err("401");
        assert_eq!(err, EmbedError::Unauthorized);
        assert!(!err.to_string().contains("TOP_SECRET_PASSAGE"));

        let url2 = mock_server(
            "400 Bad Request",
            json!({"error": {"message": "input is larger than the physical batch size (n_ubatch)"}})
                .to_string(),
        )
        .await;
        let err2 = embed(&url2, "k", &["SECRET_LONG".into()], Duration::from_secs(5))
            .await
            .expect_err("too long");
        assert_eq!(err2, EmbedError::InputTooLong);
        assert!(!err2.to_string().contains("SECRET_LONG"));
    }

    #[tokio::test]
    async fn rerank_sorts_highest_score_first() {
        let url = mock_server(
            "200 OK",
            json!({
                "results": [
                    { "index": 0, "relevance_score": 0.15 },
                    { "index": 2, "relevance_score": 0.92 },
                    { "index": 1, "relevance_score": 0.44 }
                ]
            })
            .to_string(),
        )
        .await;
        let out = rerank(
            &url,
            "k",
            "notice period",
            &["a".into(), "b".into(), "c".into()],
            Duration::from_secs(5),
        )
        .await
        .expect("rerank");
        assert_eq!(out[0].0, 2);
        assert_eq!(out[1].0, 1);
        assert_eq!(out[2].0, 0);
    }
}
