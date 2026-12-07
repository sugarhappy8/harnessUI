//! Speech from llama-server: whether the loaded model speaks, which voices it has, and
//! `POST /tts` (`docs/dev/0.3.0/voice-design.md` sections 5 and 6.2).
//!
//! A voice model is two files, a backbone and a speech file, started like any model with the
//! speech file as [`LaunchConfig::mmproj`](super::launch::LaunchConfig::mmproj). What the
//! pinned build (b12774) does, checked by `crates/runtime/tests/llama_voice.rs` against the
//! real server:
//!
//! - **Whether it speaks** is `GET /v1/models` → `data[0].architecture.output_modalities`
//!   containing `"audio"`. `GET /props` → `modalities.audio` is about audio *input* and is
//!   false for a model that only speaks, so it is not read here. Without its speech file a
//!   voice model loads as a text model and `/health` is 200.
//! - **Built-in voices** are `GET /props` → `voices`, a list that exists only when the model
//!   has voices.
//! - **`POST /tts`** takes JSON, or a `multipart/form-data` body when a reference clip is
//!   sent as the file `speaker_ref`, and answers a WAV file: 16-bit PCM at the model's own
//!   rate. Errors are JSON, `{"error":{"code":N,"message":"…","type":"…"}}`: 400 for a
//!   request it cannot use (an empty `input`, `voice` together with a reference clip, a
//!   reference clip for a model that cannot copy a voice), 401 for a wrong key, 501 when the
//!   loaded model has no speech part.
//! - **Threads on a busy processor.** With llama.cpp's own thread count (no `-t`) speech
//!   gets very slow when other programs want the processor too. Measured with that test's
//!   model (Soprano 1.1) on 4 cores that had 14 to 23 programs wanting them: one short
//!   sentence took 92 to 415 seconds, against 4.5 seconds with `-t 2` and 0.5 to 2.2 with
//!   `-t 1`. Whoever starts a voice model on a processor it may share should choose the
//!   thread count ([`FineLaunch::threads`](super::launch::FineLaunch::threads)).

use std::time::Duration;

use rand::Rng as _;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Response, StatusCode};
use serde_json::{Map, Value, json};

use super::server::loopback_client_builder;

/// How long each of the two questions of [`speech_info`] may take. Neither waits for the
/// model: the same limit as the `/props` call of a start.
const INFO_TIMEOUT: Duration = Duration::from_secs(5);

/// Largest `/v1/models` or `/props` body accepted (`/props` carries the chat template).
const MAX_INFO_BYTES: usize = 8 * 1024 * 1024;

/// Largest sound accepted from `/tts`: 23 minutes at 48 kHz in one channel, far more than
/// the one sentence Voice asks for at a time.
const MAX_SOUND_BYTES: usize = 128 * 1024 * 1024;

/// How much of an error reply is read; the rest is dropped.
const MAX_ERROR_BYTES: usize = 64 * 1024;

/// The most characters of the server's own words kept from an error reply.
const MAX_MESSAGE_CHARS: usize = 600;

/// The sound format asked for: a WAV file, 16-bit PCM at the model's own rate.
const RESPONSE_FORMAT: &str = "wav";

/// The form field that carries the reference clip, and the file name and type sent with
/// it. The server takes a part as a file only when it has a file name.
const CLIP_FIELD: &str = "speaker_ref";
const CLIP_FILE_NAME: &str = "reference.wav";
const CLIP_TYPE: &str = "audio/wav";

/// Whether the loaded model speaks, and with which voices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpeechInfo {
    /// The model gives sound: `/v1/models` lists `audio` among its output kinds.
    pub speaks: bool,
    /// The model's built-in voices, in the server's order (a request without a voice uses
    /// the first). Empty for a model with one fixed voice or with none of its own.
    pub voices: Vec<String>,
}

/// One request for speech.
///
/// `Debug` shows the text and the reference clip by their sizes only, so a logged request
/// never carries what the person wrote or recorded.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct TtsRequest {
    /// The text to speak (`input`). The server refuses an empty one.
    pub input: String,
    /// The language code (`lang`), for models that take one.
    pub lang: Option<String>,
    /// One of the model's built-in voices (`voice`). Not together with a reference clip.
    pub voice: Option<String>,
    /// A reference clip to copy the voice of, as the bytes of a WAV file. It is sent as the
    /// file `speaker_ref` of a `multipart/form-data` body.
    pub speaker_ref_wav: Option<Vec<u8>>,
    /// What the reference clip says (`speaker_ref_text`); some models use it.
    pub speaker_ref_text: Option<String>,
    /// The seed (`seed`); `None` leaves the server's, which is random.
    pub seed: Option<i64>,
    /// The most audio frames to make (`n_predict`); `None` leaves the model's own limit.
    pub n_predict: Option<i32>,
}

/// A size shown in place of the thing itself: `<19 characters>`.
struct Size(usize, &'static str);

impl std::fmt::Debug for Size {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} {}>", self.0, self.1)
    }
}

impl std::fmt::Debug for TtsRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let characters = |text: &String| Size(text.chars().count(), "characters");
        f.debug_struct("TtsRequest")
            .field("input", &characters(&self.input))
            .field("lang", &self.lang)
            .field("voice", &self.voice)
            .field(
                "speaker_ref_wav",
                &self
                    .speaker_ref_wav
                    .as_ref()
                    .map(|clip| Size(clip.len(), "bytes")),
            )
            .field(
                "speaker_ref_text",
                &self.speaker_ref_text.as_ref().map(characters),
            )
            .field("seed", &self.seed)
            .field("n_predict", &self.n_predict)
            .finish()
    }
}

/// Why a question to the server about speech, or a request for it, failed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TtsError {
    /// The server answered with an error status. `message` is the server's own text (its
    /// JSON `error.message`), never the person's.
    #[error("llama-server answered HTTP {status}: {message}")]
    Http {
        /// The HTTP status.
        status: u16,
        /// What the server said.
        message: String,
    },
    /// The loaded model has no speech part (`/tts` answered 501): a text model, or a voice
    /// model started without its speech file.
    #[error("the model llama-server loaded cannot speak")]
    NotSpeech,
    /// No whole answer came: the connection failed, the time ran out, or the answer could
    /// not be read.
    #[error("the request to llama-server failed: {0}")]
    Io(String),
    /// The request was given up. Nothing here returns it: a caller that drops the future of
    /// [`speak`] (which closes the connection) reports its own stop with it.
    #[error("the request to llama-server was cancelled")]
    Cancelled,
}

/// Asks a running server whether its model speaks and which voices it has: `GET /v1/models`
/// for the first, `GET /props` for the second. A `/props` without `voices` is no voices.
///
/// Each of the two gets five seconds; neither waits for the model.
pub async fn speech_info(base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError> {
    let client = client(INFO_TIMEOUT)?;
    let models = get_json(&client, base_url, "/v1/models", api_key).await?;
    let props = get_json(&client, base_url, "/props", api_key).await?;
    Ok(SpeechInfo {
        speaks: speaks(&models),
        voices: voices(&props),
    })
}

/// Asks a running server to speak `request` (`POST /tts`) and returns the WAV file it
/// answers, waiting at most `timeout` for the whole answer.
///
/// The body is JSON, or a `multipart/form-data` form when the request has a reference clip.
/// The request is sent as it is: one the server cannot use (an empty text, a voice together
/// with a reference clip) comes back as its [`TtsError::Http`] 400. A 501 is
/// [`TtsError::NotSpeech`].
///
/// Dropping the returned future closes the connection.
pub async fn speak(
    base_url: &str,
    api_key: &str,
    request: &TtsRequest,
    timeout: Duration,
) -> Result<Vec<u8>, TtsError> {
    let post = client(timeout)?
        .post(format!("{base_url}/tts"))
        .bearer_auth(api_key);
    let post = match &request.speaker_ref_wav {
        None => post.json(&json_body(request)),
        Some(clip) => {
            let (boundary, body) = form_body(request, clip, random_boundary);
            post.header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
        }
    };
    let response = post.send().await.map_err(io_error)?;
    let status = response.status();
    if status == StatusCode::NOT_IMPLEMENTED {
        return Err(TtsError::NotSpeech);
    }
    if !status.is_success() {
        return Err(http_error(response).await);
    }
    read_body(response, MAX_SOUND_BYTES, false).await
}

/// The client for one call: no proxy, no redirects, `timeout` for each request as a whole.
fn client(timeout: Duration) -> Result<reqwest::Client, TtsError> {
    loopback_client_builder()
        .timeout(timeout)
        .build()
        .map_err(|error| TtsError::Io(format!("could not create the HTTP client: {error}")))
}

/// `GET {base_url}{path}` with the key, as JSON.
async fn get_json(
    client: &reqwest::Client,
    base_url: &str,
    path: &str,
    api_key: &str,
) -> Result<Value, TtsError> {
    let response = client
        .get(format!("{base_url}{path}"))
        .bearer_auth(api_key)
        .send()
        .await
        .map_err(io_error)?;
    if !response.status().is_success() {
        return Err(http_error(response).await);
    }
    let body = read_body(response, MAX_INFO_BYTES, false).await?;
    serde_json::from_slice(&body)
        .map_err(|error| TtsError::Io(format!("unexpected JSON from {path}: {error}")))
}

/// The error for a reply with an error status: the status and the server's own words.
async fn http_error(response: Response) -> TtsError {
    let status = response.status().as_u16();
    match read_body(response, MAX_ERROR_BYTES, true).await {
        Ok(body) => TtsError::Http {
            status,
            message: error_message(status, &body),
        },
        Err(error) => error,
    }
}

/// Reads a reply's body up to `cap` bytes. With `cut`, what is over is dropped (an error
/// reply is read for its message only); otherwise a longer body is an error.
async fn read_body(mut response: Response, cap: usize, cut: bool) -> Result<Vec<u8>, TtsError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(io_error)? {
        let room = cap - body.len();
        if chunk.len() > room {
            if cut {
                body.extend_from_slice(&chunk[..room]);
                break;
            }
            return Err(TtsError::Io(format!(
                "the reply is larger than {} MiB",
                cap / (1024 * 1024)
            )));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// A request that got no whole answer, in words without the address (it is always this
/// computer).
fn io_error(error: reqwest::Error) -> TtsError {
    if error.is_timeout() {
        return TtsError::Io("the request timed out".to_owned());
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
    TtsError::Io(bounded(&message))
}

/// Whether a `/v1/models` reply says the loaded model gives sound:
/// `data[0].architecture.output_modalities` has `"audio"`. A missing key means no.
fn speaks(models: &Value) -> bool {
    models
        .pointer("/data/0/architecture/output_modalities")
        .and_then(Value::as_array)
        .is_some_and(|kinds| kinds.iter().any(|kind| kind.as_str() == Some("audio")))
}

/// The built-in voices of a `/props` reply (`voices`); none when it has no list.
fn voices(props: &Value) -> Vec<String> {
    props
        .get("voices")
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The fields of a request other than the reference clip, in the order they are sent: the
/// text, the sound format, then what was set.
fn fields(request: &TtsRequest) -> Vec<(&'static str, Value)> {
    let mut fields = vec![
        ("input", json!(request.input)),
        ("response_format", json!(RESPONSE_FORMAT)),
    ];
    let text = [
        ("lang", &request.lang),
        ("voice", &request.voice),
        ("speaker_ref_text", &request.speaker_ref_text),
    ];
    for (name, value) in text {
        if let Some(value) = value {
            fields.push((name, json!(value)));
        }
    }
    if let Some(seed) = request.seed {
        fields.push(("seed", json!(seed)));
    }
    if let Some(frames) = request.n_predict {
        fields.push(("n_predict", json!(frames)));
    }
    fields
}

/// The JSON body of a request without a reference clip.
fn json_body(request: &TtsRequest) -> Value {
    let object: Map<String, Value> = fields(request)
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    Value::Object(object)
}

/// A boundary nothing else is likely to contain: 32 random characters after a fixed word.
pub(super) fn random_boundary() -> String {
    const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    let random: String = (0..32)
        .map(|_| char::from(ALPHABET[rng.random_range(0..ALPHABET.len())]))
        .collect();
    format!("harnessui-{random}")
}

/// The `multipart/form-data` body (RFC 7578) of a request with the reference clip `clip`:
/// the boundary and the bytes. Every field of [`fields`] is a text part (the server gives
/// the numbers their types back), then the clip is the file [`CLIP_FIELD`]. Written by hand,
/// as the picture requests of the agent crate are, so that no dependency is needed.
/// `next_boundary` gives the boundaries to try; the first that occurs in no part is used.
fn form_body(
    request: &TtsRequest,
    clip: &[u8],
    mut next_boundary: impl FnMut() -> String,
) -> (String, Vec<u8>) {
    let fields: Vec<(&str, String)> = fields(request)
        .into_iter()
        .map(|(name, value)| match value {
            Value::String(text) => (name, text),
            other => (name, other.to_string()),
        })
        .collect();
    let boundary = loop {
        let candidate = next_boundary();
        let found_in = |part: &[u8]| contains(part, candidate.as_bytes());
        if !found_in(clip) && !fields.iter().any(|(_, value)| found_in(value.as_bytes())) {
            break candidate;
        }
    };
    let mut body = Vec::with_capacity(clip.len() + 1024);
    for (name, value) in &fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{CLIP_FIELD}\"; \
             filename=\"{CLIP_FILE_NAME}\"\r\nContent-Type: {CLIP_TYPE}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(clip);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (boundary, body)
}

/// Whether `needle` occurs in `haystack`.
pub(super) fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// What the server said in an error reply: its JSON `error.message`, or else the reply's
/// own text, or else the status's name. At most [`MAX_MESSAGE_CHARS`] characters.
pub(super) fn error_message(status: u16, body: &[u8]) -> String {
    let said = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|reply| {
            reply
                .pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    let text = said.unwrap_or_else(|| String::from_utf8_lossy(body).into_owned());
    let text = text.trim();
    if !text.is_empty() {
        return bounded(text);
    }
    StatusCode::from_u16(status)
        .ok()
        .and_then(|status| status.canonical_reason())
        .unwrap_or("no message")
        .to_owned()
}

/// `text`, cut after [`MAX_MESSAGE_CHARS`] characters with `…` when it is longer.
pub(super) fn bounded(text: &str) -> String {
    match text.char_indices().nth(MAX_MESSAGE_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex, mpsc};

    use serde_json::json;

    use super::*;

    /// `/v1/models` as b12774 answers for a voice model that only speaks (Soprano 1.1 with
    /// its speech file, started with the app's flags): the whole reply.
    const MODELS_SPEAKING: &str = r#"{"models":[{"name":"harnessui-local","model":"harnessui-local","modified_at":"","size":"","digest":"","type":"model","description":"","tags":[""],"capabilities":["completion","multimodal"],"parameters":"","details":{"parent_model":"","format":"gguf","family":"","families":[""],"parameter_size":"","quantization_level":""}}],"object":"list","data":[{"id":"harnessui-local","aliases":["harnessui-local"],"tags":[],"object":"model","architecture":{"input_modalities":["text"],"output_modalities":["audio"]},"created":1796004019,"owned_by":"llamacpp","meta":{"vocab_type":2,"n_vocab":8192,"n_ctx":1024,"n_ctx_train":1024,"n_embd":512,"n_params":79714048,"size":84761600,"ftype":"Q8_0"}}]}"#;

    /// The same model started without its speech file: the `data` part of the reply.
    const MODELS_TEXT: &str = r#"{"object":"list","data":[{"id":"harnessui-local","aliases":["harnessui-local"],"tags":[],"object":"model","architecture":{"input_modalities":["text"],"output_modalities":["text"]},"created":1796004045,"owned_by":"llamacpp","meta":{"vocab_type":2,"n_vocab":8192,"n_ctx":1024,"n_ctx_train":1024,"n_embd":512,"n_params":79714048,"size":84761600,"ftype":"Q8_0"}}]}"#;

    /// A model that copies a voice also hears (Chatterbox Turbo, as the engine notes of
    /// 0.3.0 recorded it): the `architecture` of its reply.
    const MODELS_COPYING: &str = r#"{"object":"list","data":[{"object":"model","architecture":{"input_modalities":["text","audio"],"output_modalities":["audio"]}}]}"#;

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

    /// Reads one HTTP request from `stream`: the head, then as many body bytes as its
    /// `Content-Length` says.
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

    /// A server on a loopback port that answers every request with what `answer` gives for
    /// it (status, content type, body) and keeps the requests. Returns its base URL.
    fn stub(
        answer: impl Fn(&Seen) -> (u16, &'static str, Vec<u8>) + Send + 'static,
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
                let (status, kind, body) = answer(&request);
                kept.lock().expect("lock").push(request);
                let head = format!(
                    "HTTP/1.1 {status} Stub\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        (url, seen)
    }

    fn json_error(status: u16, message: &str, kind: &str) -> (u16, &'static str, Vec<u8>) {
        let body = json!({"error": {"code": status, "message": message, "type": kind}});
        (
            status,
            "application/json; charset=utf-8",
            body.to_string().into_bytes(),
        )
    }

    fn say(text: &str) -> TtsRequest {
        TtsRequest {
            input: text.to_owned(),
            ..TtsRequest::default()
        }
    }

    const LIMIT: Duration = Duration::from_secs(30);

    #[test]
    fn a_model_speaks_only_when_models_lists_audio_output() {
        let models = |text: &str| serde_json::from_str::<serde_json::Value>(text).expect("json");
        assert!(speaks(&models(MODELS_SPEAKING)));
        assert!(speaks(&models(MODELS_COPYING)));
        assert!(!speaks(&models(MODELS_TEXT)));
        // A model that also writes text still speaks.
        assert!(speaks(
            &json!({"data": [{"architecture": {"output_modalities": ["text", "audio"]}}]})
        ));
        // Audio it can hear is not audio it can make.
        assert!(!speaks(&json!({"data": [{"architecture": {
            "input_modalities": ["text", "audio"], "output_modalities": ["text"]
        }}]})));
        // A missing key means no.
        for reply in [
            json!({}),
            json!({"data": []}),
            json!({"data": [{}]}),
            json!({"data": [{"architecture": {}}]}),
            json!({"data": [{"architecture": {"output_modalities": "audio"}}]}),
            json!({"data": [{"architecture": {"output_modalities": [1, null]}}]}),
            json!([]),
        ] {
            assert!(!speaks(&reply), "{reply}");
        }
    }

    #[test]
    fn voices_are_the_list_in_props_and_none_without_one() {
        // Soprano: `/props` has no `voices` key at all, and `modalities.audio` is false
        // although it speaks.
        let soprano = json!({
            "default_generation_settings": {"n_ctx": 1024},
            "modalities": {"vision": false, "video": false, "audio": false},
        });
        assert_eq!(voices(&soprano), Vec::<String>::new());
        // Tiny Voca.
        assert_eq!(voices(&json!({"voices": ["M2", "F2"]})), vec!["M2", "F2"]);
        assert_eq!(voices(&json!({"voices": []})), Vec::<String>::new());
        // Anything that is not a name is left out.
        assert_eq!(
            voices(&json!({"voices": ["af_heart", 7, null, ""]})),
            vec!["af_heart"]
        );
        assert_eq!(voices(&json!({"voices": "af_heart"})), Vec::<String>::new());
    }

    #[test]
    fn the_json_body_has_the_text_the_wav_format_and_only_what_was_set() {
        assert_eq!(
            json_body(&say("Hello.")),
            json!({"input": "Hello.", "response_format": "wav"})
        );
        let all = TtsRequest {
            input: "Hello.".to_owned(),
            lang: Some("en".to_owned()),
            voice: Some("af_heart".to_owned()),
            speaker_ref_wav: None,
            speaker_ref_text: Some("What the clip says.".to_owned()),
            seed: Some(-1),
            n_predict: Some(512),
        };
        assert_eq!(
            json_body(&all),
            json!({
                "input": "Hello.",
                "response_format": "wav",
                "lang": "en",
                "voice": "af_heart",
                "speaker_ref_text": "What the clip says.",
                "seed": -1,
                "n_predict": 512,
            })
        );
    }

    #[test]
    fn the_form_body_has_each_field_as_text_and_the_clip_as_a_file() {
        let clip = b"RIFF\x24\0\0\0WAVEfmt \r\n--not-the-boundary\r\n";
        let request = TtsRequest {
            input: "Hello,\r\nthis is a test.".to_owned(),
            lang: Some("en".to_owned()),
            voice: None,
            speaker_ref_wav: Some(clip.to_vec()),
            speaker_ref_text: Some("What the clip says.".to_owned()),
            seed: Some(7),
            n_predict: Some(-1),
        };
        let (boundary, body) = form_body(&request, clip, || "edge".to_owned());
        assert_eq!(boundary, "edge");
        let mut expected = "--edge\r\nContent-Disposition: form-data; name=\"input\"\r\n\r\n\
             Hello,\r\nthis is a test.\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"response_format\"\r\n\r\n\
             wav\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"lang\"\r\n\r\n\
             en\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"speaker_ref_text\"\r\n\r\n\
             What the clip says.\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"seed\"\r\n\r\n\
             7\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"n_predict\"\r\n\r\n\
             -1\r\n\
             --edge\r\nContent-Disposition: form-data; name=\"speaker_ref\"; \
             filename=\"reference.wav\"\r\nContent-Type: audio/wav\r\n\r\n"
            .as_bytes()
            .to_vec();
        expected.extend_from_slice(clip);
        expected.extend_from_slice(b"\r\n--edge--\r\n");
        assert_eq!(
            String::from_utf8_lossy(&body),
            String::from_utf8_lossy(&expected)
        );
        assert_eq!(body, expected);
    }

    #[test]
    fn a_boundary_found_in_the_text_or_the_clip_is_never_used() {
        let mut tries = ["test", "WAVE", "en", "harbour"]
            .into_iter()
            .map(str::to_owned);
        let request = TtsRequest {
            lang: Some("en".to_owned()),
            ..say("this is a test")
        };
        let (boundary, body) = form_body(&request, b"RIFF....WAVE", || {
            tries.next().expect("another boundary")
        });
        assert_eq!(boundary, "harbour");
        assert!(body.ends_with(b"\r\n--harbour--\r\n"));
    }

    #[test]
    fn the_message_of_an_error_reply_is_the_servers_own() {
        // The three bodies b12774 sends.
        assert_eq!(
            error_message(
                400,
                br#"{"error":{"code":400,"message":"\"input\" must be a non-empty string","type":"invalid_request_error"}}"#
            ),
            "\"input\" must be a non-empty string"
        );
        assert_eq!(
            error_message(
                401,
                br#"{"error":{"message":"Invalid API Key","type":"authentication_error","code":401}}"#
            ),
            "Invalid API Key"
        );
        assert_eq!(
            error_message(
                501,
                br#"{"error":{"code":501,"message":"this server does not support audio generation","type":"not_supported_error"}}"#
            ),
            "this server does not support audio generation"
        );
        // Anything else: the reply's own text, or the status's name when it has none.
        assert_eq!(error_message(500, b"  it broke\n"), "it broke");
        assert_eq!(
            error_message(500, br#"{"error":"it broke"}"#),
            r#"{"error":"it broke"}"#
        );
        assert_eq!(error_message(503, b""), "Service Unavailable");
        assert_eq!(error_message(599, b" \n"), "no message");
        assert_eq!(error_message(500, &[0xff, 0xfe, b'x']), "\u{fffd}\u{fffd}x");
        // A long one is cut, at a character.
        let long = "é".repeat(5000);
        let cut = error_message(500, long.as_bytes());
        assert_eq!(cut.chars().count(), MAX_MESSAGE_CHARS + 1);
        assert!(cut.ends_with('…') && cut.starts_with("ééé"));
        let json = json!({"error": {"message": long}}).to_string();
        assert_eq!(error_message(400, json.as_bytes()), cut);
    }

    #[test]
    fn a_request_shows_sizes_not_what_the_person_wrote_or_recorded() {
        let request = TtsRequest {
            input: "A private sentence.".to_owned(),
            lang: Some("en".to_owned()),
            voice: Some("af_heart".to_owned()),
            speaker_ref_wav: Some(vec![1, 2, 3]),
            speaker_ref_text: Some("What I said in the clip.".to_owned()),
            seed: Some(7),
            n_predict: None,
        };
        let shown = format!("{request:?}");
        assert!(
            !shown.contains("private") && !shown.contains("What I said"),
            "{shown}"
        );
        for part in [
            "input: <19 characters>",
            "lang: Some(\"en\")",
            "voice: Some(\"af_heart\")",
            "speaker_ref_wav: Some(<3 bytes>)",
            "speaker_ref_text: Some(<24 characters>)",
            "seed: Some(7)",
            "n_predict: None",
        ] {
            assert!(shown.contains(part), "{part} is not in {shown}");
        }
    }

    #[tokio::test]
    async fn speak_posts_json_with_the_key_and_returns_the_wav_bytes() {
        let wav = b"RIFF\x24\0\0\0WAVEfmt \0\x01\x02\xff".to_vec();
        let reply = wav.clone();
        let (url, seen) = stub(move |_| (200, "audio/wav", reply.clone()));
        let request = TtsRequest {
            seed: Some(1),
            ..say("Hello, this is a test.")
        };
        assert_eq!(speak(&url, "the-key", &request, LIMIT).await, Ok(wav));
        let seen = seen.lock().expect("lock");
        assert_eq!(seen.len(), 1, "one request");
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("POST", "/tts")
        );
        assert_eq!(seen[0].header("authorization"), Some("Bearer the-key"));
        assert_eq!(seen[0].header("content-type"), Some("application/json"));
        // Nothing a browser page would send: the managed server refuses those (403).
        for name in [
            "origin",
            "sec-fetch-site",
            "sec-fetch-mode",
            "referer",
            "cookie",
        ] {
            assert_eq!(seen[0].header(name), None, "{name}");
        }
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&seen[0].body).expect("json"),
            json!({"input": "Hello, this is a test.", "response_format": "wav", "seed": 1})
        );
    }

    #[tokio::test]
    async fn speak_sends_a_reference_clip_as_a_file_of_a_form() {
        let (url, seen) = stub(|_| (200, "audio/wav", b"RIFF".to_vec()));
        let clip = b"RIFF\x24\0\0\0WAVEfmt clip".to_vec();
        let request = TtsRequest {
            speaker_ref_wav: Some(clip.clone()),
            speaker_ref_text: Some("What the clip says.".to_owned()),
            ..say("Hello.")
        };
        assert_eq!(
            speak(&url, "the-key", &request, LIMIT).await,
            Ok(b"RIFF".to_vec())
        );
        let seen = seen.lock().expect("lock");
        assert_eq!(
            (seen[0].method.as_str(), seen[0].path.as_str()),
            ("POST", "/tts")
        );
        assert_eq!(seen[0].header("authorization"), Some("Bearer the-key"));
        let boundary = seen[0]
            .header("content-type")
            .and_then(|kind| kind.strip_prefix("multipart/form-data; boundary="))
            .expect("a form with a boundary")
            .to_owned();
        assert!(
            boundary.len() <= 70
                && boundary
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "{boundary}"
        );
        let (_, expected) = form_body(&request, &clip, || boundary.clone());
        assert_eq!(seen[0].body, expected);
        let text = String::from_utf8_lossy(&seen[0].body);
        assert!(
            text.contains("name=\"speaker_ref\"; filename=\"reference.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFF"),
            "{text}"
        );
    }

    #[tokio::test]
    async fn speak_carries_the_servers_refusal() {
        let (url, _) = stub(|_| {
            json_error(
                400,
                "\"input\" must be a non-empty string",
                "invalid_request_error",
            )
        });
        assert_eq!(
            speak(&url, "k", &say(""), LIMIT).await,
            Err(TtsError::Http {
                status: 400,
                message: "\"input\" must be a non-empty string".to_owned()
            })
        );
        let (url, _) = stub(|_| json_error(401, "Invalid API Key", "authentication_error"));
        assert_eq!(
            speak(&url, "wrong", &say("Hello."), LIMIT).await,
            Err(TtsError::Http {
                status: 401,
                message: "Invalid API Key".to_owned()
            })
        );
        let (url, _) = stub(|_| (500, "text/plain", b"it broke\n".to_vec()));
        assert_eq!(
            speak(&url, "k", &say("Hello."), LIMIT).await,
            Err(TtsError::Http {
                status: 500,
                message: "it broke".to_owned()
            })
        );
    }

    #[tokio::test]
    async fn a_501_from_tts_means_the_model_cannot_speak() {
        let (url, _) = stub(|_| {
            json_error(
                501,
                "this server does not support audio generation",
                "not_supported_error",
            )
        });
        assert_eq!(
            speak(&url, "k", &say("Hello."), LIMIT).await,
            Err(TtsError::NotSpeech)
        );
    }

    #[tokio::test]
    async fn speak_does_not_follow_a_redirect() {
        let (url, seen) = stub(|_| (302, "text/plain", Vec::new()));
        assert_eq!(
            speak(&url, "k", &say("Hello."), LIMIT).await,
            Err(TtsError::Http {
                status: 302,
                message: "Found".to_owned()
            })
        );
        assert_eq!(seen.lock().expect("lock").len(), 1);
    }

    #[tokio::test]
    async fn no_server_and_no_answer_in_time_are_io_errors() {
        // Nothing listens on a port that was free a moment ago.
        let free = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let url = format!(
            "http://127.0.0.1:{}",
            free.local_addr().expect("addr").port()
        );
        drop(free);
        match speak(&url, "k", &say("Hello."), LIMIT).await {
            Err(TtsError::Io(message)) => {
                assert!(
                    !message.is_empty() && !message.contains("127.0.0.1"),
                    "{message}"
                );
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(speech_info(&url, "k").await, Err(TtsError::Io(_))));

        // A server that takes the request and never answers.
        let silent = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let url = format!(
            "http://127.0.0.1:{}",
            silent.local_addr().expect("addr").port()
        );
        std::thread::spawn(move || {
            let held: Vec<TcpStream> = silent.incoming().flatten().collect();
            drop(held);
        });
        assert_eq!(
            speak(&url, "k", &say("Hello."), Duration::from_millis(300)).await,
            Err(TtsError::Io("the request timed out".to_owned()))
        );
    }

    #[tokio::test]
    async fn a_reply_over_its_limit_is_an_error_or_is_cut() {
        let (url, _) = stub(|_| (200, "audio/wav", vec![7; 3 * 1024 * 1024]));
        let get = || async {
            client(LIMIT)
                .expect("client")
                .get(&url)
                .send()
                .await
                .expect("reply")
        };
        // Sound and the answers to the two questions: a longer one is refused whole.
        assert_eq!(
            read_body(get().await, 2 * 1024 * 1024, false).await,
            Err(TtsError::Io("the reply is larger than 2 MiB".to_owned()))
        );
        assert_eq!(
            read_body(get().await, 3 * 1024 * 1024, false)
                .await
                .map(|body| body.len()),
            Ok(3 * 1024 * 1024)
        );
        // An error reply: only its start is read.
        assert_eq!(read_body(get().await, 10, true).await, Ok(vec![7; 10]));
    }

    #[tokio::test]
    async fn dropping_the_request_closes_the_connection() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let url = format!(
            "http://127.0.0.1:{}",
            listener.local_addr().expect("addr").port()
        );
        let (received, was_received) = mpsc::channel();
        let (closed, was_closed) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let request = read_request(&stream).expect("request");
            received.send(request.path).expect("send");
            // No answer: the next read ends when the other side closes the connection.
            let mut rest = [0_u8; 16];
            let ended = matches!(stream.read(&mut rest), Ok(0) | Err(_));
            closed.send(ended).expect("send");
        });
        let request = tokio::spawn(async move { speak(&url, "k", &say("Hello."), LIMIT).await });
        let path = tokio::task::spawn_blocking(move || was_received.recv_timeout(LIMIT))
            .await
            .expect("join")
            .expect("the request arrived");
        assert_eq!(path, "/tts");
        request.abort();
        assert!(request.await.expect_err("aborted").is_cancelled());
        let ended = tokio::task::spawn_blocking(move || was_closed.recv_timeout(LIMIT))
            .await
            .expect("join")
            .expect("the connection was closed, well before the time limit of the request");
        assert!(ended);
    }

    #[tokio::test]
    async fn speech_info_reads_models_for_speech_and_props_for_voices() {
        let (url, seen) = stub(|request| match request.path.as_str() {
            "/v1/models" => (200, "application/json", MODELS_SPEAKING.as_bytes().to_vec()),
            "/props" => (
                200,
                "application/json",
                // `modalities.audio` is audio the model can hear: not read.
                br#"{"modalities":{"vision":false,"audio":false},"voices":["M2","F2"]}"#.to_vec(),
            ),
            _ => (404, "text/plain", Vec::new()),
        });
        assert_eq!(
            speech_info(&url, "the-key").await,
            Ok(SpeechInfo {
                speaks: true,
                voices: vec!["M2".to_owned(), "F2".to_owned()]
            })
        );
        let seen = seen.lock().expect("lock");
        let asked: Vec<(&str, &str)> = seen
            .iter()
            .map(|request| (request.method.as_str(), request.path.as_str()))
            .collect();
        assert_eq!(asked, [("GET", "/v1/models"), ("GET", "/props")]);
        for request in seen.iter() {
            assert_eq!(request.header("authorization"), Some("Bearer the-key"));
        }
    }

    #[tokio::test]
    async fn speech_info_of_a_text_model_is_no_speech_and_no_voices() {
        let (url, _) = stub(|request| match request.path.as_str() {
            "/v1/models" => (200, "application/json", MODELS_TEXT.as_bytes().to_vec()),
            // Audio the model can hear does not make it speak, and no `voices` is no voices.
            _ => (
                200,
                "application/json",
                br#"{"modalities":{"vision":false,"audio":true}}"#.to_vec(),
            ),
        });
        assert_eq!(speech_info(&url, "k").await, Ok(SpeechInfo::default()));
    }

    #[tokio::test]
    async fn speech_info_carries_a_refusal_and_reports_an_unreadable_reply() {
        let (url, _) = stub(|_| json_error(401, "Invalid API Key", "authentication_error"));
        assert_eq!(
            speech_info(&url, "wrong").await,
            Err(TtsError::Http {
                status: 401,
                message: "Invalid API Key".to_owned()
            })
        );
        // A 501 is "cannot speak" only as the answer of `/tts`.
        let (url, _) = stub(|_| json_error(501, "not here", "not_supported_error"));
        assert_eq!(
            speech_info(&url, "k").await,
            Err(TtsError::Http {
                status: 501,
                message: "not here".to_owned()
            })
        );
        let (url, _) = stub(|_| (200, "text/html", b"<html>".to_vec()));
        match speech_info(&url, "k").await {
            Err(TtsError::Io(message)) => assert!(message.contains("/v1/models"), "{message}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn errors_read_as_sentences_about_the_server() {
        assert_eq!(
            TtsError::Http {
                status: 400,
                message: "\"input\" must be a non-empty string".to_owned()
            }
            .to_string(),
            "llama-server answered HTTP 400: \"input\" must be a non-empty string"
        );
        assert_eq!(
            TtsError::NotSpeech.to_string(),
            "the model llama-server loaded cannot speak"
        );
        assert_eq!(
            TtsError::Io("the request timed out".to_owned()).to_string(),
            "the request to llama-server failed: the request timed out"
        );
        assert_eq!(
            TtsError::Cancelled.to_string(),
            "the request to llama-server was cancelled"
        );
    }
}
