//! Length-prefixed JSON framing (<= 64 KiB), pairing wire messages, link control messages, and
//! opaque per-session `load_key` generation (connect-p1.md 3.5, CN1.4/CN1.6).

use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::limits::MAX_MESSAGE_BYTES;

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("frame exceeds 64 KiB limit ({0} bytes)")]
    Oversize(usize),
    #[error("empty frame")]
    Empty,
    #[error("malformed JSON frame: {0}")]
    Malformed(String),
    #[error("stream closed")]
    Eof,
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Writes a big-endian u32 length-prefixed JSON frame (strictly <= 64 KiB).
pub async fn write_frame<W, T>(writer: &mut W, message: &T) -> Result<(), ProtocolError>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let bytes = serde_json::to_vec(message).map_err(|e| ProtocolError::Malformed(e.to_string()))?;
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(ProtocolError::Oversize(bytes.len()));
    }
    let len = u32::try_from(bytes.len()).map_err(|_| ProtocolError::Oversize(bytes.len()))?;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads a big-endian u32 length-prefixed raw frame, refusing anything empty or over 64 KiB
/// before allocating the buffer.
pub async fn read_raw_frame<R>(reader: &mut R) -> Result<Vec<u8>, ProtocolError>
where
    R: AsyncRead + Unpin,
{
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Err(ProtocolError::Eof),
        Err(e) => return Err(ProtocolError::Io(e)),
    }
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 {
        return Err(ProtocolError::Empty);
    }
    if len > MAX_MESSAGE_BYTES {
        return Err(ProtocolError::Oversize(len));
    }
    let mut buf = vec![0u8; len];
    match reader.read_exact(&mut buf).await {
        Ok(_) => Ok(buf),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Err(ProtocolError::Eof),
        Err(e) => Err(ProtocolError::Io(e)),
    }
}

/// Reads and deserialises a length-prefixed JSON frame.
pub async fn read_frame<R, T>(reader: &mut R) -> Result<T, ProtocolError>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let buf = read_raw_frame(reader).await?;
    serde_json::from_slice(&buf).map_err(|e| ProtocolError::Malformed(e.to_string()))
}

// ---- Pairing wire messages ------------------------------------------------------------------

/// Messages exchanged on `ALPN_PAIR_QR` and `ALPN_PAIR_CODE`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum PairMessage {
    /// Guest -> Host (QR flow): sends the 16-byte QR secret (base64), its display name and app version.
    PairHello {
        v: u16,
        secret: String,
        name: String,
        app: String,
    },
    /// Guest -> Host (6-digit code flow): sends SPAKE2 message `m_guest` (base64), name and app version.
    PairCodeInit {
        v: u16,
        m_guest: String,
        name: String,
        app: String,
    },
    /// Host -> Guest (6-digit code flow): sends SPAKE2 message `m_host` (base64).
    PairCodeChallenge { v: u16, m_host: String },
    /// Guest -> Host (6-digit code flow): guest proves first with HMAC confirmation (base64).
    PairCodeGuestConfirm { mac: String },
    /// Host -> Guest (6-digit code flow): host proves second with HMAC confirmation (base64).
    PairCodeHostConfirm { mac: String },
    /// Host -> Guest: host user pressed *Pair*.
    PairAccepted { name: String },
    /// Host -> Guest: pairing refused with wire reason code (`expired`, `wrong`, `used`, `declined`, `timed_out`, `too_many_tries`).
    PairRefused { reason: String },
    /// Guest -> Host: guest received `PairAccepted` and is ready to close cleanly.
    PairDone,
}

// ---- Link control stream messages -----------------------------------------------------------

/// Summary of the chat model currently loaded on the host (never a file path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedModelInfo {
    pub name: String,
    pub ctx: u32,
}

/// One installed chat model the host permits a paired computer to load (OD-11d; opaque key, no path).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadableModel {
    pub key: String,
    pub name: String,
    pub size_gb: f64,
}

/// Host status broadcast on welcome, on every change, and every 30 seconds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    pub model: Option<LoadedModelInfo>,
    #[serde(default)]
    pub loading: bool,
    #[serde(default)]
    pub busy_here: bool,
    #[serde(default)]
    pub queue: u32,
    #[serde(default)]
    pub can_load: Option<Vec<LoadableModel>>,
    #[serde(default)]
    pub addrs: Vec<String>,
    /// Canonical `https://...` URL of the relay this host currently uses, if any (CN2.1).
    #[serde(default)]
    pub relay: Option<String>,
    /// Estimated free memory in bytes reported by the host for pre-load split previews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_memory_bytes: Option<u64>,
}

/// Known control-stream messages on `ALPN_LINK`. Unknown fields are ignored automatically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum ControlMessage {
    /// Guest -> Host: first message on the control stream.
    Hello { v: u16, app: String },
    /// Guest -> Host: keep-alive ping.
    Ping,
    /// Guest -> Host: request the host to load an installed chat model by opaque key (OD-11d).
    LoadRequest { key: String },
    /// Guest -> Host: polite disconnect.
    Bye,
    /// Host -> Guest: response to `Hello` when sharing is on.
    Welcome {
        v: u16,
        name: String,
        status: HostStatus,
    },
    /// Host -> Guest: response to `Hello` when sharing is off, followed by close.
    SharingOff { name: String },
    /// Host -> Guest: live status update.
    Status {
        model: Option<LoadedModelInfo>,
        #[serde(default)]
        loading: bool,
        #[serde(default)]
        busy_here: bool,
        #[serde(default)]
        queue: u32,
        #[serde(default)]
        can_load: Option<Vec<LoadableModel>>,
        #[serde(default)]
        addrs: Vec<String>,
        #[serde(default)]
        relay: Option<String>,
        #[serde(
            default,
            rename = "freeMemoryBytes",
            skip_serializing_if = "Option::is_none"
        )]
        free_memory_bytes: Option<u64>,
    },
    /// Host -> Guest: reply to `Ping`.
    Pong,
    /// Host -> Guest: reply to `LoadRequest`.
    LoadAnswer {
        key: String,
        ok: bool,
        #[serde(default)]
        reason: Option<String>,
    },
    /// Host -> Guest: host user pressed *Stop* or turned sharing off mid-session.
    Stopped,
    /// Either side: response when an unknown message `"t"` tag is received.
    Unsupported { unknown: String },
}

impl ControlMessage {
    #[must_use]
    pub fn from_status(s: HostStatus) -> Self {
        Self::Status {
            model: s.model,
            loading: s.loading,
            busy_here: s.busy_here,
            queue: s.queue,
            can_load: s.can_load,
            addrs: s.addrs,
            relay: s.relay,
            free_memory_bytes: s.free_memory_bytes,
        }
    }
}

/// Result of parsing a raw control frame: preserves forward compatibility by distinguishing
/// an unknown `"t"` tag (answered with `Unsupported { unknown }`) from malformed JSON (closed with code 2).
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedControl {
    Known(ControlMessage),
    Unknown(String),
}

const KNOWN_CONTROL_TAGS: &[&str] = &[
    "hello",
    "ping",
    "loadRequest",
    "bye",
    "welcome",
    "sharingOff",
    "status",
    "pong",
    "loadAnswer",
    "stopped",
    "unsupported",
];

/// Parses a raw control frame JSON buffer into `ParsedControl`.
pub fn parse_control_bytes(bytes: &[u8]) -> Result<ParsedControl, ProtocolError> {
    if bytes.is_empty() {
        return Err(ProtocolError::Empty);
    }
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(ProtocolError::Oversize(bytes.len()));
    }
    let val: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| ProtocolError::Malformed(e.to_string()))?;
    let Some(tag) = val.get("t").and_then(|v| v.as_str()) else {
        return Err(ProtocolError::Malformed("missing string tag 't'".into()));
    };
    if !KNOWN_CONTROL_TAGS.contains(&tag) {
        return Ok(ParsedControl::Unknown(tag.to_owned()));
    }
    let msg: ControlMessage =
        serde_json::from_value(val).map_err(|e| ProtocolError::Malformed(e.to_string()))?;
    Ok(ParsedControl::Known(msg))
}

/// Reads and parses one control message from a stream.
pub async fn read_control_frame<R>(reader: &mut R) -> Result<ParsedControl, ProtocolError>
where
    R: AsyncRead + Unpin,
{
    let raw = read_raw_frame(reader).await?;
    parse_control_bytes(&raw)
}

/// Computes an opaque per-session load key: `BASE32_NOPAD(HMAC-SHA256(session_key, path))`.
/// Prevents a paired computer from naming arbitrary host filesystem paths (connect-p1.md 3.5, 3.13).
#[must_use]
pub fn load_key(session_key: &[u8; 32], path: &str) -> String {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(session_key).expect("HMAC accepts any key size");
    mac.update(path.as_bytes());
    let digest = mac.finalize().into_bytes();
    BASE32_NOPAD.encode(&digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[tokio::test]
    async fn pairing_messages_over_64_kib_close_the_stream() {
        let (mut tx, mut rx) = tokio::io::duplex(256);
        let big_len = (MAX_MESSAGE_BYTES as u32) + 1;
        tx.write_all(&big_len.to_be_bytes()).await.unwrap();
        let err = read_frame::<_, PairMessage>(&mut rx).await.unwrap_err();
        assert!(matches!(err, ProtocolError::Oversize(n) if n == MAX_MESSAGE_BYTES + 1));

        // Writer side also refuses oversized payloads.
        let mut sink = Vec::new();
        let huge = PairMessage::PairAccepted {
            name: "a".repeat(MAX_MESSAGE_BYTES + 10),
        };
        let werr = write_frame(&mut sink, &huge).await.unwrap_err();
        assert!(matches!(werr, ProtocolError::Oversize(_)));
    }

    #[test]
    fn unknown_control_tag_and_extra_fields_are_handled_gracefully() {
        let parsed = parse_control_bytes(br#"{"t":"futureFeature","x":123}"#).unwrap();
        assert_eq!(parsed, ParsedControl::Unknown("futureFeature".into()));

        let known =
            parse_control_bytes(br#"{"t":"hello","v":2,"app":"0.9.0","extraField":true}"#).unwrap();
        assert_eq!(
            known,
            ParsedControl::Known(ControlMessage::Hello {
                v: 2,
                app: "0.9.0".into(),
            })
        );
    }

    #[test]
    fn load_key_is_opaque_deterministic_and_rotates_with_session_key() {
        let k1 = [1u8; 32];
        let k2 = [2u8; 32];
        let a = load_key(&k1, "/Users/me/models/qwen.gguf");
        let b = load_key(&k1, "/Users/me/models/qwen.gguf");
        let c = load_key(&k2, "/Users/me/models/qwen.gguf");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(!a.contains("qwen"));
        assert!(!a.contains('/'));
    }

    #[test]
    fn status_message_deserializes_with_and_without_free_memory_bytes() {
        let legacy = br#"{"t":"status","model":null,"loading":false,"busyHere":false,"queue":0}"#;
        let parsed_legacy = parse_control_bytes(legacy).unwrap();
        assert!(matches!(
            parsed_legacy,
            ParsedControl::Known(ControlMessage::Status {
                free_memory_bytes: None,
                ..
            })
        ));

        let with_mem = br#"{"t":"status","model":null,"loading":false,"busyHere":false,"queue":0,"freeMemoryBytes":12884901888}"#;
        let parsed_mem = parse_control_bytes(with_mem).unwrap();
        assert!(matches!(
            parsed_mem,
            ParsedControl::Known(ControlMessage::Status {
                free_memory_bytes: Some(12_884_901_888),
                ..
            })
        ));

        let encoded = serde_json::to_value(ControlMessage::from_status(HostStatus {
            free_memory_bytes: Some(8_589_934_592),
            ..HostStatus::default()
        }))
        .unwrap();
        assert_eq!(
            encoded["freeMemoryBytes"],
            serde_json::json!(8_589_934_592u64)
        );

        let encoded_none =
            serde_json::to_value(ControlMessage::from_status(HostStatus::default())).unwrap();
        assert!(encoded_none.get("freeMemoryBytes").is_none());
    }

    proptest! {
        #[test]
        fn protocol_decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
            let _ = parse_control_bytes(&bytes);
            let _ = serde_json::from_slice::<PairMessage>(&bytes);
        }
    }
}
