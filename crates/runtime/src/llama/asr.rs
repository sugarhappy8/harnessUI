//! Speech to text from llama-server (0.4.0, speaking instead of typing):
//! `POST /v1/audio/transcriptions`.
//!
//! A speech-to-text model is two files, a model file and an audio part, started like any model
//! with the audio part as [`LaunchConfig::mmproj`](super::launch::LaunchConfig::mmproj). What
//! the pinned build (b12774) does, read from its `tools/server/server-context.cpp` and
//! `server-chat.cpp` and checked by `crates/runtime/tests/llama_dictate.rs` against the real
//! server when its model is there:
//!
//! - The body is `multipart/form-data`: the audio as the file `file` (a part is a file only
//!   when it has a file name), and `response_format`, which must be `json` (any other is a
//!   400: "Only 'json' response_format is supported for transcription").
//! - The answer is JSON: `{"type":"transcript.text.done","text":"…","usage":{…}}`. With
//!   Qwen3-ASR the model first says the language it heard (`language English`); the model's
//!   own chat template (llama.cpp PR 32571, in b12774) puts that part in the reasoning, so
//!   `text` is only what was said. [`clean_transcript`] takes it off anyway, should a model's
//!   template not.
//! - Errors are JSON, `{"error":{"code":N,"message":"…","type":"…"}}`: 401 for a wrong key;
//!   501 ("The current model does not support audio input.") when the model was started
//!   without an audio part; 400 for a request it cannot use ("No input file found for
//!   transcription", "the input file is not a supported audio file"). A build without the
//!   endpoint answers 404.

use std::time::Duration;

use reqwest::header::CONTENT_TYPE;
use reqwest::{Response, StatusCode};
use serde_json::Value;

use super::server::loopback_client_builder;
use super::tts::{bounded, contains, error_message, random_boundary};

/// The endpoint.
const PATH: &str = "/v1/audio/transcriptions";

/// The form field that carries the audio, and the file name and type sent with it.
const FILE_FIELD: &str = "file";
const FILE_NAME: &str = "audio.wav";
const FILE_TYPE: &str = "audio/wav";

/// The answer format asked for: the only one the pinned server gives.
const RESPONSE_FORMAT: &str = "json";

/// Largest answer accepted: a transcript of a 30-second piece is a few hundred bytes.
const MAX_REPLY_BYTES: usize = 1024 * 1024;

/// How much of an error reply is read; the rest is dropped.
const MAX_ERROR_BYTES: usize = 64 * 1024;

/// The server's words when the model it loaded has no audio part (b12774's
/// `post_transcriptions_oai`, and `mtmd`'s own refusal).
const NO_AUDIO_INPUT: [&str; 2] = [
    "does not support audio input",
    "audio input is not supported",
];

/// The server's words when the audio could not be read.
const BAD_AUDIO: &str = "not a supported audio file";

/// Why a transcription failed. Nothing here holds the audio or a transcript: `message` is the
/// server's own text.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AsrError {
    /// The key was refused (401).
    #[error("llama-server refused the key")]
    Unauthorized,
    /// The loaded model has no audio part: started without it, or not a model that hears.
    #[error("the model llama-server loaded cannot hear")]
    NoAudioInput,
    /// The server could not read the audio sent.
    #[error("llama-server could not read the audio")]
    BadAudio,
    /// The server has no transcription endpoint (404): a build without it.
    #[error("llama-server has no transcription endpoint")]
    NotFound,
    /// The time ran out before the whole answer came.
    #[error("the transcription timed out")]
    Timeout,
    /// Another error status, with the server's own words.
    #[error("llama-server answered HTTP {status}: {message}")]
    Server {
        /// The HTTP status.
        status: u16,
        /// What the server said.
        message: String,
    },
    /// No whole answer came: the connection failed, or the answer could not be read.
    #[error("the request to llama-server failed: {0}")]
    Transport(String),
}

/// Asks a running server what is said in `wav` (the bytes of a WAV file) and returns its text
/// as the server gave it (see [`clean_transcript`]), waiting at most `timeout` for the whole
/// answer. Dropping the returned future closes the connection.
pub async fn transcribe(
    base_url: &str,
    api_key: &str,
    wav: &[u8],
    timeout: Duration,
) -> Result<String, AsrError> {
    let client = loopback_client_builder()
        .timeout(timeout)
        .build()
        .map_err(|error| {
            AsrError::Transport(format!("could not create the HTTP client: {error}"))
        })?;
    let (boundary, body) = form_body(wav, random_boundary);
    let response = client
        .post(format!("{base_url}{PATH}"))
        .bearer_auth(api_key)
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(transport_error)?;
    let status = response.status();
    if !status.is_success() {
        return Err(status_error(response).await);
    }
    let body = read_body(response, MAX_REPLY_BYTES, false).await?;
    text_of(&body)
}

/// The text of a reply: its `text`, which must be a string.
fn text_of(body: &[u8]) -> Result<String, AsrError> {
    let reply: Value = serde_json::from_slice(body)
        .map_err(|error| AsrError::Transport(format!("unexpected JSON: {error}")))?;
    reply
        .get("text")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| AsrError::Transport("the reply has no text".to_owned()))
}

/// The error for a reply with an error status.
async fn status_error(response: Response) -> AsrError {
    let status = response.status().as_u16();
    match read_body(response, MAX_ERROR_BYTES, true).await {
        Ok(body) => classify(status, &error_message(status, &body)),
        Err(error) => error,
    }
}

/// What an error status and the server's words mean.
fn classify(status: u16, message: &str) -> AsrError {
    let lower = message.to_ascii_lowercase();
    if status == StatusCode::UNAUTHORIZED.as_u16() {
        return AsrError::Unauthorized;
    }
    if status == StatusCode::NOT_FOUND.as_u16() {
        return AsrError::NotFound;
    }
    if status == StatusCode::NOT_IMPLEMENTED.as_u16()
        || NO_AUDIO_INPUT.iter().any(|words| lower.contains(words))
    {
        return AsrError::NoAudioInput;
    }
    if lower.contains(BAD_AUDIO) {
        return AsrError::BadAudio;
    }
    AsrError::Server {
        status,
        message: message.to_owned(),
    }
}

/// Reads a reply's body up to `cap` bytes. With `cut`, what is over is dropped (an error
/// reply is read for its message only); otherwise a longer body is an error.
async fn read_body(mut response: Response, cap: usize, cut: bool) -> Result<Vec<u8>, AsrError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
        let room = cap - body.len();
        if chunk.len() > room {
            if cut {
                body.extend_from_slice(&chunk[..room]);
                break;
            }
            return Err(AsrError::Transport(format!(
                "the reply is larger than {} KiB",
                cap / 1024
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A request that got no whole answer, in words without the address (it is always this
/// computer).
fn transport_error(error: reqwest::Error) -> AsrError {
    if error.is_timeout() {
        return AsrError::Timeout;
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
    AsrError::Transport(bounded(&message))
}

/// The `multipart/form-data` body (RFC 7578) with the audio `wav`: the boundary and the bytes.
/// `response_format` first, then the audio as the file [`FILE_FIELD`]. `next_boundary` gives
/// the boundaries to try; the first that does not occur in the audio is used.
fn form_body(wav: &[u8], mut next_boundary: impl FnMut() -> String) -> (String, Vec<u8>) {
    let boundary = loop {
        let candidate = next_boundary();
        if !contains(wav, candidate.as_bytes())
            && !contains(RESPONSE_FORMAT.as_bytes(), candidate.as_bytes())
        {
            break candidate;
        }
    };
    let mut body = Vec::with_capacity(wav.len() + 512);
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\n\
             {RESPONSE_FORMAT}\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{FILE_FIELD}\"; \
             filename=\"{FILE_NAME}\"\r\nContent-Type: {FILE_TYPE}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(wav);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (boundary, body)
}

/// The tag Qwen3-ASR writes between the language it heard and what was said.
const ASR_TEXT_TAG: &str = "<asr_text>";

/// A transcript as the person reads it: what comes after a `language <Name>` prefix and its
/// `<asr_text>` tag, should the server leave them in (a model whose template does not move
/// them to the reasoning), with every run of whitespace one space, trimmed.
pub fn clean_transcript(text: &str) -> String {
    let mut said = text.trim();
    if let Some(at) = said.find(ASR_TEXT_TAG) {
        said = &said[at + ASR_TEXT_TAG.len()..];
    } else if let Some(rest) = said.strip_prefix("language ") {
        // `language English` on a line of its own, then what was said.
        if let Some((name, after)) = rest.split_once('\n')
            && !name.trim().is_empty()
            && name.trim().chars().all(char::is_alphabetic)
        {
            said = after;
        }
    }
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    use serde_json::json;

    use super::*;

    /// One request as the stub read it.
    #[derive(Clone, Debug)]
    struct Seen {
        method: String,
        path: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    impl Seen {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
                .map(|(_, value)| value.as_str())
        }
    }

    fn read_request(stream: &TcpStream) -> Option<Seen> {
        let mut reader = BufReader::new(stream.try_clone().ok()?);
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let mut words = line.split_whitespace();
        let method = words.next()?.to_owned();
        let path = words.next()?.to_owned();
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            let (name, value) = line.split_once(':')?;
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
        let length = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        Some(Seen {
            method,
            path,
            headers,
            body,
        })
    }

    /// A server on a loopback port that answers every request with what `answer` gives.
    fn stub(
        answer: impl Fn(&Seen) -> (u16, Vec<u8>) + Send + 'static,
    ) -> (String, Arc<Mutex<Vec<Seen>>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let url = format!(
            "http://127.0.0.1:{}",
            listener.local_addr().expect("addr").port()
        );
        let seen = Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let Some(request) = read_request(&stream) else {
                    continue;
                };
                let (status, body) = answer(&request);
                kept.lock().expect("lock").push(request);
                let head = format!(
                    "HTTP/1.1 {status} Stub\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        (url, seen)
    }

    fn error_reply(status: u16, message: &str) -> (u16, Vec<u8>) {
        let body = json!({"error": {"code": status, "message": message, "type": "x"}});
        (status, body.to_string().into_bytes())
    }

    const LIMIT: Duration = Duration::from_secs(30);

    #[tokio::test]
    async fn a_transcription_posts_the_audio_as_a_file_with_json_and_the_key() {
        let (url, seen) = stub(|_| {
            (
                200,
                br#"{"type":"transcript.text.done","text":" hello there ","usage":{}}"#.to_vec(),
            )
        });
        let wav = b"RIFF\x24\0\0\0WAVEfmt data".to_vec();
        let text = transcribe(&url, "secret", &wav, LIMIT).await.expect("text");
        assert_eq!(text, " hello there ");
        assert_eq!(clean_transcript(&text), "hello there");
        let seen = seen.lock().expect("lock");
        let request = &seen[0];
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, PATH);
        assert_eq!(request.header("authorization"), Some("Bearer secret"));
        let kind = request.header("content-type").expect("type");
        let boundary = kind
            .strip_prefix("multipart/form-data; boundary=")
            .expect("multipart");
        let body = String::from_utf8_lossy(&request.body);
        assert!(body.contains(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\njson\r\n"
        )));
        assert!(body.contains(
            "Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
        ));
        assert!(contains(&request.body, &wav));
        assert!(body.ends_with(&format!("\r\n--{boundary}--\r\n")));
    }

    #[test]
    fn a_boundary_found_in_the_audio_is_never_used() {
        let mut tries = ["WAVE", "json", "harbour"].into_iter().map(str::to_owned);
        let (boundary, body) = form_body(b"RIFF....WAVE", || tries.next().expect("another"));
        assert_eq!(boundary, "harbour");
        assert!(body.ends_with(b"\r\n--harbour--\r\n"));
    }

    #[tokio::test]
    async fn each_error_the_pinned_server_sends_has_its_meaning() {
        let cases: Vec<((u16, Vec<u8>), AsrError)> = vec![
            (error_reply(401, "Invalid API Key"), AsrError::Unauthorized),
            (error_reply(404, "File Not Found"), AsrError::NotFound),
            (
                error_reply(501, "The current model does not support audio input."),
                AsrError::NoAudioInput,
            ),
            (
                error_reply(
                    500,
                    "audio input is not supported - hint: if this is unexpected, you may need to provide the mmproj",
                ),
                AsrError::NoAudioInput,
            ),
            (
                error_reply(400, "the input file is not a supported audio file"),
                AsrError::BadAudio,
            ),
            (
                error_reply(400, "No input file found for transcription"),
                AsrError::Server {
                    status: 400,
                    message: "No input file found for transcription".to_owned(),
                },
            ),
        ];
        for (reply, want) in cases {
            let (url, _) = stub(move |_| reply.clone());
            let got = transcribe(&url, "k", b"RIFF", LIMIT).await;
            assert_eq!(got, Err(want));
        }
    }

    #[tokio::test]
    async fn a_reply_without_text_or_too_large_is_refused() {
        let (url, _) = stub(|_| (200, br#"{"type":"transcript.text.done"}"#.to_vec()));
        assert!(matches!(
            transcribe(&url, "k", b"RIFF", LIMIT).await,
            Err(AsrError::Transport(_))
        ));
        let (url, _) = stub(|_| {
            let huge = format!(r#"{{"text":"{}"}}"#, "a".repeat(MAX_REPLY_BYTES + 10));
            (200, huge.into_bytes())
        });
        assert!(matches!(
            transcribe(&url, "k", b"RIFF", LIMIT).await,
            Err(AsrError::Transport(message)) if message.contains("larger")
        ));
    }

    #[test]
    fn an_error_shows_the_servers_words_never_the_audio() {
        let shown = format!(
            "{:?} {}",
            AsrError::Server {
                status: 400,
                message: "bad".to_owned()
            },
            AsrError::BadAudio
        );
        assert!(!shown.contains("RIFF"), "{shown}");
    }

    #[test]
    fn a_transcript_loses_the_language_its_tag_and_extra_spaces() {
        assert_eq!(clean_transcript("  Hello,   world.  "), "Hello, world.");
        assert_eq!(
            clean_transcript("language English<asr_text>Hello there."),
            "Hello there."
        );
        assert_eq!(
            clean_transcript("language English\nHello\n there."),
            "Hello there."
        );
        // Words that only start with "language" stay.
        assert_eq!(
            clean_transcript("language models are useful"),
            "language models are useful"
        );
        assert_eq!(
            clean_transcript("language is hard\nto learn"),
            "language is hard to learn"
        );
        assert_eq!(clean_transcript("language None<asr_text>"), "");
        assert_eq!(clean_transcript(""), "");
    }
}
