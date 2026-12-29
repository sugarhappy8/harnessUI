//! Studio and Voice jobs over the link (connect-later.md 4.3, CN3.6): ALPN `harnessui/media/1`.
//!
//! One bidirectional stream per job. The guest sends one [`MediaAsk`] frame (part 1's framing: a
//! big-endian `u32` length, then JSON, at most 64 KiB), followed by the bytes of every payload the
//! ask declares (added pictures, or the audio of a transcribe ask), exactly as declared. The host
//! answers [`MediaReply::Accepted`] or [`MediaReply::Refused`] within 10 s, then
//! [`MediaReply::Progress`] at most once a second and at least every 15 s, then
//! [`MediaReply::Result`] followed by each part's bytes exactly as declared, or
//! [`MediaReply::Failed`].
//!
//! Every byte count is declared in a JSON frame first and checked against the cap for its kind
//! before a byte is read; readers read exactly the declared count, and anything more ends the
//! stream as an error. A reset stream or a closed connection cancels the host's job: the door
//! drops the job's future, and the host's [`MediaResult::keep`] guard (its job folder) with it.
//!
//! This module is transport only. Who may use what (sharing on, `canUseMine` on, the safe
//! default that keeps recordings on their own computer) is decided by the app's [`MediaHost`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iroh::endpoint::{Connection, RecvStream, SendStream, VarInt};
use iroh::protocol::{AcceptError, ProtocolHandler};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;

use crate::identity::DeviceId;
use crate::limits::{
    CLOSE_CODE_PROTOCOL_ERROR, MEDIA_AUDIO_MAX, MEDIA_ENGINES_MAX, MEDIA_MAX_ASK_BYTES,
    MEDIA_MAX_IN_FLIGHT_BYTES, MEDIA_MAX_REFS, MEDIA_MAX_RESULT_PARTS,
    MEDIA_MAX_STREAM_TRANSFER_SECS, MEDIA_MAX_STREAMS_PER_DEVICE, MEDIA_MAX_STREAMS_TOTAL,
    MEDIA_MAX_TRANSFER_SECS, MEDIA_PICTURE_MAX, MEDIA_SPEAK_MAX_CHARS,
    MEDIA_STREAM_MIN_BYTES_PER_SEC, MEDIA_VIDEO_MAX, MediaTimes, SPOKEN_MAX,
};
use crate::link::{BoxFuture, LinkError};
use crate::protocol::{ProtocolError, read_raw_frame, write_frame};
use crate::route::{Route, route_for_connection};

/// Version of the media asks this build speaks.
pub const MEDIA_VERSION: u16 = 1;

/// Refusal and failure codes carried in [`MediaReply::Refused`] and [`MediaReply::Failed`].
pub mod codes {
    /// Too many open job streams (4 per computer, 8 in all).
    pub const BUSY: &str = "busy";
    /// The host has sharing switched off.
    pub const NOT_SHARING: &str = "notSharing";
    /// The host does not let this computer use it (`canUseMine` off).
    pub const NOT_ALLOWED: &str = "notAllowed";
    /// The host does not offer this job (or this kind of job under its settings).
    pub const NOT_OFFERED: &str = "notOffered";
    /// The ask failed the host's checks (prompt, model, settings, voice, sizes).
    pub const BAD_ASK: &str = "badAsk";
    /// A declared size is over its cap.
    pub const TOO_LARGE: &str = "tooLarge";
    /// The two computers speak different media versions: update both.
    pub const UPDATE_BOTH: &str = "updateBoth";
    /// The job was stopped on the host (its Stop, quitting, an update).
    pub const STOPPED: &str = "stopped";
    /// The job failed on the host.
    pub const FAILED: &str = "failed";
}

/// One added picture declared in a Studio ask; its bytes follow the ask in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefDecl {
    pub role: String,
    pub mime: String,
    pub size: u64,
}

/// The one frame a guest sends to start a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "job", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MediaAsk {
    /// The host's installed Studio models, voice models and voices: names and ids only.
    Engines { v: u16 },
    /// One picture or video made with one of the host's own Studio models.
    Studio {
        v: u16,
        kind: String,
        model: String,
        prompt: String,
        #[serde(default)]
        settings: serde_json::Value,
        #[serde(default)]
        refs: Vec<RefDecl>,
    },
    /// Text read aloud by one of the host's voice models.
    Speak {
        v: u16,
        text: String,
        model_id: String,
        #[serde(default)]
        voice: Option<String>,
    },
    /// Audio turned into text on the host (refused while recordings stay local, OD-11f).
    Transcribe { v: u16, kind: String, size: u64 },
}

impl MediaAsk {
    /// The audit tool name for this ask.
    #[must_use]
    pub const fn tool(&self) -> &'static str {
        match self {
            Self::Engines { .. } => "engines",
            Self::Studio { .. } => "studio",
            Self::Speak { .. } => "speak",
            Self::Transcribe { .. } => "transcribe",
        }
    }

    /// The version the guest spoke.
    #[must_use]
    pub const fn version(&self) -> u16 {
        match self {
            Self::Engines { v }
            | Self::Studio { v, .. }
            | Self::Speak { v, .. }
            | Self::Transcribe { v, .. } => *v,
        }
    }

    /// The payloads whose bytes follow this ask, in order: `(role, mime, size)`.
    #[must_use]
    pub fn payloads(&self) -> Vec<(String, String, u64)> {
        match self {
            Self::Studio { refs, .. } => refs
                .iter()
                .map(|r| (r.role.clone(), r.mime.clone(), r.size))
                .collect(),
            Self::Transcribe { kind, size, .. } => vec![("audio".into(), kind.clone(), *size)],
            Self::Engines { .. } | Self::Speak { .. } => Vec::new(),
        }
    }
}

/// Where a running job is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgressState {
    Waiting,
    Running,
}

/// A job's latest progress, as sent in [`MediaReply::Progress`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub state: ProgressState,
    #[serde(default)]
    pub progress: Option<f32>,
    #[serde(default)]
    pub waiting_for: Option<String>,
}

impl JobProgress {
    /// Running, with no fraction known.
    #[must_use]
    pub const fn running() -> Self {
        Self {
            state: ProgressState::Running,
            progress: None,
            waiting_for: None,
        }
    }
}

/// One result part declared before its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartDecl {
    pub mime: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// Frames the host sends on a job stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum MediaReply {
    Accepted {
        place: u32,
    },
    Refused {
        code: String,
    },
    Progress {
        state: ProgressState,
        #[serde(default)]
        progress: Option<f32>,
        #[serde(default)]
        waiting_for: Option<String>,
    },
    Result {
        parts: Vec<PartDecl>,
    },
    Failed {
        code: String,
    },
}

impl From<JobProgress> for MediaReply {
    fn from(p: JobProgress) -> Self {
        Self::Progress {
            state: p.state,
            progress: p.progress,
            waiting_for: p.waiting_for,
        }
    }
}

/// Byte caps for every kind of payload and part (connect-later.md 4.3, "Limits").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaCaps {
    pub picture: u64,
    pub video: u64,
    pub wav: u64,
    pub engines: u64,
    pub audio: u64,
    pub max_refs: usize,
    pub max_ask_bytes: u64,
    pub max_parts: usize,
    pub speak_chars: usize,
}

impl Default for MediaCaps {
    fn default() -> Self {
        Self {
            picture: MEDIA_PICTURE_MAX,
            video: MEDIA_VIDEO_MAX,
            wav: SPOKEN_MAX,
            engines: MEDIA_ENGINES_MAX,
            audio: MEDIA_AUDIO_MAX,
            max_refs: MEDIA_MAX_REFS,
            max_ask_bytes: MEDIA_MAX_ASK_BYTES,
            max_parts: MEDIA_MAX_RESULT_PARTS,
            speak_chars: MEDIA_SPEAK_MAX_CHARS,
        }
    }
}

/// Picture types accepted as added pictures and picture results.
const PICTURE_MIMES: [&str; 3] = ["image/png", "image/jpeg", "image/webp"];
/// Audio types accepted for a transcribe ask.
const AUDIO_MIMES: [&str; 5] = [
    "audio/wav",
    "audio/x-wav",
    "audio/webm",
    "audio/ogg",
    "audio/mpeg",
];

impl MediaCaps {
    /// The cap for a result part of type `mime`, or `None` when that type is never accepted.
    #[must_use]
    pub fn for_part(&self, mime: &str) -> Option<u64> {
        let mime = mime.trim().to_ascii_lowercase();
        if PICTURE_MIMES.contains(&mime.as_str()) {
            Some(self.picture)
        } else if mime == "video/mp4" {
            Some(self.video)
        } else if mime == "audio/wav" || mime == "audio/x-wav" {
            Some(self.wav)
        } else if mime == "application/json" {
            Some(self.engines)
        } else {
            None
        }
    }

    /// Checks an ask's declared sizes, counts and types before a payload byte is read.
    pub fn check_ask(&self, ask: &MediaAsk) -> Result<(), &'static str> {
        match ask {
            MediaAsk::Engines { .. } => Ok(()),
            MediaAsk::Studio {
                kind,
                model,
                prompt,
                refs,
                ..
            } => {
                if !matches!(kind.as_str(), "picture" | "video") || model.trim().is_empty() {
                    return Err(codes::BAD_ASK);
                }
                if prompt.trim().is_empty() {
                    return Err(codes::BAD_ASK);
                }
                if refs.len() > self.max_refs {
                    return Err(codes::TOO_LARGE);
                }
                let mut total_bytes = 0u64;
                for r in refs {
                    if !PICTURE_MIMES.contains(&r.mime.trim().to_ascii_lowercase().as_str()) {
                        return Err(codes::BAD_ASK);
                    }
                    if r.size == 0 || r.size > self.picture {
                        return Err(codes::TOO_LARGE);
                    }
                    total_bytes = total_bytes.checked_add(r.size).ok_or(codes::TOO_LARGE)?;
                    if total_bytes > self.max_ask_bytes {
                        return Err(codes::TOO_LARGE);
                    }
                }
                Ok(())
            }
            MediaAsk::Speak { text, model_id, .. } => {
                if text.trim().is_empty() || model_id.trim().is_empty() {
                    return Err(codes::BAD_ASK);
                }
                if text.chars().count() > self.speak_chars {
                    return Err(codes::TOO_LARGE);
                }
                Ok(())
            }
            MediaAsk::Transcribe { kind, size, .. } => {
                if !AUDIO_MIMES.contains(&kind.trim().to_ascii_lowercase().as_str()) {
                    return Err(codes::BAD_ASK);
                }
                if *size == 0 || *size > self.audio || *size > self.max_ask_bytes {
                    return Err(codes::TOO_LARGE);
                }
                Ok(())
            }
        }
    }

    /// Checks a result's declared parts against their caps.
    pub fn check_parts(&self, parts: &[PartDecl]) -> Result<(), &'static str> {
        if parts.is_empty() || parts.len() > self.max_parts {
            return Err(codes::TOO_LARGE);
        }
        for p in parts {
            match self.for_part(&p.mime) {
                None => return Err(codes::BAD_ASK),
                Some(cap) if p.size > cap => return Err(codes::TOO_LARGE),
                Some(_) => {}
            }
        }
        Ok(())
    }
}

/// Why a media job could not be run or finished, as the guest sees it.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum MediaError {
    /// The host refused the job before any work (a [`codes`] value).
    #[error("the other computer refused the job: {0}")]
    Refused(String),
    /// The host ran the job and it failed (a [`codes`] value).
    #[error("the job failed on the other computer: {0}")]
    Failed(String),
    /// The other computer does not speak this media version: update both computers.
    #[error("update both computers to the same version of harnessUI")]
    UpdateBoth,
    /// Nothing was heard for too long, or the first answer never came.
    #[error("the other computer stopped answering")]
    Lost,
    /// A declared size is over its cap.
    #[error("the other computer sent more than this computer accepts")]
    TooLarge,
    /// A frame or a byte count was not what the protocol allows.
    #[error("the other computer sent something this computer could not read: {0}")]
    Protocol(String),
    /// The link could not be opened or was closed.
    #[error("the link closed: {0}")]
    Closed(String),
}

impl MediaError {
    /// Maps a dial error to a media error; a host without the media door means "update both".
    #[must_use]
    pub fn from_link(err: &LinkError) -> Self {
        match err {
            LinkError::NewerApp | LinkError::OlderApp => Self::UpdateBoth,
            LinkError::NotAllowed => Self::Refused(codes::NOT_ALLOWED.into()),
            LinkError::NotSharing => Self::Refused(codes::NOT_SHARING.into()),
            other => Self::Closed(other.to_string()),
        }
    }
}

// ---- Exact, capped byte transfer ------------------------------------------------------------

const CHUNK: usize = 64 * 1024;

/// Reads exactly `size` bytes into memory, refusing a size over `cap` before reading, and ending
/// as [`MediaError::Lost`] when no byte arrives within `silence` or when the total transfer
/// exceeds [`MEDIA_MAX_TRANSFER_SECS`].
pub async fn read_exact_capped<R>(
    reader: &mut R,
    size: u64,
    cap: u64,
    silence: std::time::Duration,
) -> Result<Vec<u8>, MediaError>
where
    R: AsyncRead + Unpin,
{
    read_exact_capped_with_deadline(
        reader,
        size,
        cap,
        silence,
        std::time::Duration::from_secs(MEDIA_MAX_TRANSFER_SECS),
    )
    .await
}

/// Same as [`read_exact_capped`] with an explicit total transfer deadline.
pub async fn read_exact_capped_with_deadline<R>(
    reader: &mut R,
    size: u64,
    cap: u64,
    silence: std::time::Duration,
    max_transfer: std::time::Duration,
) -> Result<Vec<u8>, MediaError>
where
    R: AsyncRead + Unpin,
{
    if size > cap {
        return Err(MediaError::TooLarge);
    }
    let len = usize::try_from(size).map_err(|_| MediaError::TooLarge)?;
    let mut buf = Vec::with_capacity(len.min(CHUNK * 16));
    read_exact_into_with_deadline(reader, size, cap, silence, max_transfer, &mut buf).await?;
    Ok(buf)
}

/// Copies exactly `size` bytes into `writer` (a file being written by the guest), refusing a
/// size over `cap` before reading. Returns the bytes copied.
pub async fn read_exact_into<R, W>(
    reader: &mut R,
    size: u64,
    cap: u64,
    silence: std::time::Duration,
    writer: &mut W,
) -> Result<u64, MediaError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    read_exact_into_with_deadline(
        reader,
        size,
        cap,
        silence,
        std::time::Duration::from_secs(MEDIA_MAX_TRANSFER_SECS),
        writer,
    )
    .await
}

fn stream_transfer_deadline(base: std::time::Duration, size: u64) -> std::time::Duration {
    let needed_secs = size.div_ceil(MEDIA_STREAM_MIN_BYTES_PER_SEC);
    let max_stream = std::time::Duration::from_secs(MEDIA_MAX_STREAM_TRANSFER_SECS);
    base.max(std::time::Duration::from_secs(needed_secs).min(max_stream))
}

/// Same as [`read_exact_into`] with an explicit total transfer deadline in addition to the
/// per-read `silence` timeout.
pub async fn read_exact_into_with_deadline<R, W>(
    reader: &mut R,
    size: u64,
    cap: u64,
    silence: std::time::Duration,
    max_transfer: std::time::Duration,
    writer: &mut W,
) -> Result<u64, MediaError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    if size > cap {
        return Err(MediaError::TooLarge);
    }
    tokio::time::timeout(max_transfer, async {
        let mut left = size;
        let mut chunk = vec![0u8; CHUNK];
        while left > 0 {
            let want = usize::try_from(left.min(CHUNK as u64)).unwrap_or(CHUNK);
            let n = tokio::time::timeout(silence, reader.read(&mut chunk[..want]))
                .await
                .map_err(|_| MediaError::Lost)?
                .map_err(|e| MediaError::Closed(e.to_string()))?;
            if n == 0 {
                return Err(MediaError::Protocol("shorter than declared".into()));
            }
            writer
                .write_all(&chunk[..n])
                .await
                .map_err(|e| MediaError::Closed(e.to_string()))?;
            left -= n as u64;
        }
        writer
            .flush()
            .await
            .map_err(|e| MediaError::Closed(e.to_string()))?;
        Ok(size)
    })
    .await
    .map_err(|_| MediaError::Lost)?
}

/// Checks that nothing follows the last declared byte: more ends the stream as an error.
pub async fn expect_end<R>(reader: &mut R, silence: std::time::Duration) -> Result<(), MediaError>
where
    R: AsyncRead + Unpin,
{
    let mut one = [0u8; 1];
    let n = tokio::time::timeout(silence, reader.read(&mut one))
        .await
        .map_err(|_| MediaError::Lost)?
        .map_err(|e| MediaError::Closed(e.to_string()))?;
    if n == 0 {
        Ok(())
    } else {
        Err(MediaError::Protocol("longer than declared".into()))
    }
}

async fn read_reply<R>(reader: &mut R, wait: std::time::Duration) -> Result<MediaReply, MediaError>
where
    R: AsyncRead + Unpin,
{
    let raw = tokio::time::timeout(wait, read_raw_frame(reader))
        .await
        .map_err(|_| MediaError::Lost)?
        .map_err(|e| match e {
            ProtocolError::Eof => MediaError::Closed("stream ended".into()),
            ProtocolError::Io(e) => MediaError::Closed(e.to_string()),
            other => MediaError::Protocol(other.to_string()),
        })?;
    serde_json::from_slice(&raw).map_err(|e| MediaError::Protocol(e.to_string()))
}

// ---- Host side --------------------------------------------------------------------------------

/// One payload the guest sent with its ask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaBlob {
    pub role: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// One job handed to the host app.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaJob {
    /// Door-made id, unique while the app runs (never from the guest).
    pub id: u64,
    pub peer: DeviceId,
    pub route: Route,
    pub ask: MediaAsk,
    pub payloads: Vec<MediaBlob>,
}

/// Where a result part's bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartBody {
    Bytes(Vec<u8>),
    /// A file inside the host's job folder; its length must equal the declared size.
    File(PathBuf),
}

/// One result part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaPart {
    pub decl: PartDecl,
    pub body: PartBody,
}

/// What a finished job gives the door: its parts, and a guard (for example the job folder) the
/// door drops once the parts are sent or the stream fails.
pub struct MediaResult {
    pub parts: Vec<MediaPart>,
    pub keep: Option<Box<dyn std::any::Any + Send>>,
}

impl std::fmt::Debug for MediaResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaResult")
            .field("parts", &self.parts.len())
            .finish_non_exhaustive()
    }
}

/// How a job ended, for the host's one audit row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaOutcome {
    Done,
    Refused(String),
    Failed(String),
    Cancelled,
}

/// One finished job: sizes, seconds and outcome; never the prompt, the text or the audio.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaReport {
    pub job: u64,
    pub peer: DeviceId,
    pub route: Route,
    pub tool: &'static str,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub seconds: f64,
    pub outcome: MediaOutcome,
}

/// The host app's side of the media door (`src-tauri/src/connect/media.rs`).
pub trait MediaHost: Send + Sync + std::fmt::Debug + 'static {
    /// Per-stream admission, before any payload byte is read: sharing on, this computer's
    /// `canUseMine` on, and the job offered. `Err` carries a [`codes`] value.
    fn admit(&self, peer: DeviceId, ask: &MediaAsk) -> Result<(), String>;
    /// Runs one job. Dropping the returned future cancels the job (a reset stream, a closed
    /// connection); implementations release everything they hold on drop.
    fn run(
        &self,
        job: MediaJob,
        progress: watch::Sender<Option<JobProgress>>,
    ) -> BoxFuture<'_, Result<MediaResult, String>>;
    /// A job started or ended for `peer` (the using bar and keep-awake follow this).
    fn active_changed(&self, _peer: DeviceId, _jobs_for_peer: usize) {}
    /// One row per job that got past the busy check.
    fn finished(&self, _report: MediaReport) {}
}

#[derive(Debug, Default)]
struct Counts {
    per_device: HashMap<DeviceId, usize>,
    total: usize,
    next_job: u64,
}

/// Open job streams: 4 per computer, 8 in all.
#[derive(Debug)]
struct StreamLimiter {
    counts: Mutex<Counts>,
    per_device: usize,
    total: usize,
}

struct Slot {
    limiter: Arc<StreamLimiter>,
    peer: DeviceId,
    host: Option<Arc<dyn MediaHost>>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let left = {
            let Ok(mut c) = self.limiter.counts.lock() else {
                return;
            };
            c.total = c.total.saturating_sub(1);
            let left = match c.per_device.get_mut(&self.peer) {
                Some(n) => {
                    *n = n.saturating_sub(1);
                    *n
                }
                None => 0,
            };
            if left == 0 {
                c.per_device.remove(&self.peer);
            }
            left
        };
        if let Some(host) = &self.host {
            host.active_changed(self.peer, left);
        }
    }
}

impl StreamLimiter {
    fn new(per_device: usize, total: usize) -> Self {
        Self {
            counts: Mutex::new(Counts::default()),
            per_device,
            total,
        }
    }

    /// Takes a slot, returning it with the job id and its place among open jobs (0 = first).
    fn try_acquire(
        self: &Arc<Self>,
        peer: DeviceId,
        host: Option<Arc<dyn MediaHost>>,
    ) -> Option<(Slot, u64, u32, usize)> {
        let (job, place, for_peer) = {
            let mut c = self.counts.lock().ok()?;
            let mine = c.per_device.get(&peer).copied().unwrap_or(0);
            if mine >= self.per_device || c.total >= self.total {
                return None;
            }
            let place = u32::try_from(c.total).unwrap_or(u32::MAX);
            c.total += 1;
            c.per_device.insert(peer, mine + 1);
            c.next_job += 1;
            (c.next_job, place, mine + 1)
        };
        Some((
            Slot {
                limiter: Arc::clone(self),
                peer,
                host,
            },
            job,
            place,
            for_peer,
        ))
    }
}

/// `iroh::protocol::ProtocolHandler` for [`crate::limits::ALPN_MEDIA`].
#[derive(Clone)]
pub struct MediaDoor {
    host: Arc<std::sync::RwLock<Option<Arc<dyn MediaHost>>>>,
    limiter: Arc<StreamLimiter>,
    in_flight_budget: Arc<tokio::sync::Semaphore>,
    caps: MediaCaps,
    times: MediaTimes,
}

impl std::fmt::Debug for MediaDoor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaDoor")
            .field("offered", &self.current_host().is_some())
            .field("caps", &self.caps)
            .finish_non_exhaustive()
    }
}

fn budget_kib(bytes: u64) -> Result<u32, ()> {
    u32::try_from(bytes.div_ceil(1024)).map_err(|_| ())
}

impl MediaDoor {
    /// A door serving `host`; `None` refuses every job as not offered until
    /// [`Self::set_host`] gives it one (the app's state is built after the node starts).
    #[must_use]
    pub fn new(host: Option<Arc<dyn MediaHost>>, caps: MediaCaps, times: MediaTimes) -> Self {
        let permits = budget_kib(MEDIA_MAX_IN_FLIGHT_BYTES).unwrap_or(128 * 1024) as usize;
        Self {
            host: Arc::new(std::sync::RwLock::new(host)),
            limiter: Arc::new(StreamLimiter::new(
                MEDIA_MAX_STREAMS_PER_DEVICE,
                MEDIA_MAX_STREAMS_TOTAL,
            )),
            in_flight_budget: Arc::new(tokio::sync::Semaphore::new(permits)),
            caps,
            times,
        }
    }

    /// Serves `host` from now on (`None` refuses every new job). Running jobs are unaffected.
    pub fn set_host(&self, host: Option<Arc<dyn MediaHost>>) {
        if let Ok(mut g) = self.host.write() {
            *g = host;
        }
    }

    fn current_host(&self) -> Option<Arc<dyn MediaHost>> {
        self.host.read().ok().and_then(|g| g.clone())
    }

    async fn refuse(send: &mut SendStream, code: &str) {
        let _ = write_frame(send, &MediaReply::Refused { code: code.into() }).await;
        let _ = send.finish();
    }

    fn report(host: Option<&Arc<dyn MediaHost>>, report: MediaReport) {
        if let Some(host) = host {
            host.finished(report);
        }
    }

    async fn serve(
        &self,
        peer: DeviceId,
        route: Route,
        mut send: SendStream,
        mut recv: RecvStream,
    ) {
        let started = Instant::now();
        let current = self.current_host();
        let Some((slot, job_id, place, for_peer)) = self.limiter.try_acquire(peer, current.clone())
        else {
            Self::refuse(&mut send, codes::BUSY).await;
            let _ = recv.stop(VarInt::from_u32(0));
            return;
        };
        if let Some(host) = &current {
            host.active_changed(peer, for_peer);
        }

        // The ask: within the first-frame time, at most 64 KiB.
        let raw =
            match tokio::time::timeout(self.times.first_frame, read_raw_frame(&mut recv)).await {
                Ok(Ok(raw)) => raw,
                _ => {
                    let _ = send.reset(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR));
                    let _ = recv.stop(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR));
                    return;
                }
            };
        let ask = match parse_ask(&raw) {
            Ok(ask) => ask,
            Err(code) => {
                Self::refuse(&mut send, code).await;
                return;
            }
        };
        let tool = ask.tool();
        let rep = |bytes_in: u64, bytes_out: u64, outcome: MediaOutcome| MediaReport {
            job: job_id,
            peer,
            route,
            tool,
            bytes_in,
            bytes_out,
            seconds: started.elapsed().as_secs_f64(),
            outcome,
        };

        let Some(host) = current else {
            Self::refuse(&mut send, codes::NOT_OFFERED).await;
            return;
        };
        if let Err(code) = self.caps.check_ask(&ask) {
            Self::refuse(&mut send, code).await;
            Self::report(Some(&host), rep(0, 0, MediaOutcome::Refused(code.into())));
            return;
        }
        if let Err(code) = host.admit(peer, &ask) {
            Self::refuse(&mut send, &code).await;
            Self::report(Some(&host), rep(0, 0, MediaOutcome::Refused(code)));
            return;
        }

        // The declared payloads, bounded by the global in-flight RAM budget before reading.
        let declared_payloads = ask.payloads();
        let total_declared = declared_payloads
            .iter()
            .try_fold(0u64, |acc, (_, _, size)| acc.checked_add(*size));
        let Some(total_declared) = total_declared else {
            Self::refuse(&mut send, codes::TOO_LARGE).await;
            Self::report(
                Some(&host),
                rep(0, 0, MediaOutcome::Refused(codes::TOO_LARGE.into())),
            );
            return;
        };
        let _budget_permit = if total_declared > 0 {
            let Ok(permits) = budget_kib(total_declared) else {
                Self::refuse(&mut send, codes::TOO_LARGE).await;
                Self::report(
                    Some(&host),
                    rep(0, 0, MediaOutcome::Refused(codes::TOO_LARGE.into())),
                );
                return;
            };
            match Arc::clone(&self.in_flight_budget).try_acquire_many_owned(permits) {
                Ok(p) => Some(p),
                Err(_) => {
                    Self::refuse(&mut send, codes::BUSY).await;
                    Self::report(
                        Some(&host),
                        rep(0, 0, MediaOutcome::Refused(codes::BUSY.into())),
                    );
                    return;
                }
            }
        } else {
            None
        };
        let mut payloads = Vec::new();
        let mut bytes_in = 0u64;
        for (role, mime, size) in declared_payloads {
            let cap = if role == "audio" {
                self.caps.audio
            } else {
                self.caps.picture
            };
            match read_exact_capped_with_deadline(
                &mut recv,
                size,
                cap,
                self.times.silence,
                self.times.max_transfer,
            )
            .await
            {
                Ok(bytes) => {
                    bytes_in += size;
                    payloads.push(MediaBlob { role, mime, bytes });
                }
                Err(_) => {
                    let _ = send.reset(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR));
                    let _ = recv.stop(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR));
                    Self::report(
                        Some(&host),
                        rep(bytes_in, 0, MediaOutcome::Failed(codes::BAD_ASK.into())),
                    );
                    return;
                }
            }
        }

        if write_frame(&mut send, &MediaReply::Accepted { place })
            .await
            .is_err()
        {
            Self::report(Some(&host), rep(bytes_in, 0, MediaOutcome::Cancelled));
            return;
        }

        let job = MediaJob {
            id: job_id,
            peer,
            route,
            ask,
            payloads,
        };
        let (ptx, mut prx) = watch::channel::<Option<JobProgress>>(None);
        let stopped = send.stopped();
        tokio::pin!(stopped);
        let run = host.run(job, ptx);
        tokio::pin!(run);
        let mut keepalive = tokio::time::interval(self.times.keepalive);
        keepalive.tick().await;
        let mut throttle = tokio::time::interval(self.times.progress_min);
        // Polled only while there is progress to send: without this, the ticks missed during a
        // quiet stretch would all fire at once and let a burst of progress through.
        throttle.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut dirty = false;
        let mut progress_open = true;
        let result = loop {
            tokio::select! {
                res = &mut run => break res,
                _ = &mut stopped => {
                    // The guest reset the stream (Stop, a removed pair, quitting): dropping
                    // `run` cancels the job and its files.
                    Self::report(Some(&host), rep(bytes_in, 0, MediaOutcome::Cancelled));
                    return;
                }
                changed = prx.changed(), if progress_open => {
                    if changed.is_err() { progress_open = false; } else { dirty = true; }
                }
                _ = throttle.tick(), if dirty => {
                    dirty = false;
                    let latest = prx.borrow().clone().unwrap_or_else(JobProgress::running);
                    if write_frame(&mut send, &MediaReply::from(latest)).await.is_err() {
                        Self::report(Some(&host), rep(bytes_in, 0, MediaOutcome::Cancelled));
                        return;
                    }
                    keepalive.reset();
                }
                _ = keepalive.tick() => {
                    let latest = prx.borrow().clone().unwrap_or_else(JobProgress::running);
                    if write_frame(&mut send, &MediaReply::from(latest)).await.is_err() {
                        Self::report(Some(&host), rep(bytes_in, 0, MediaOutcome::Cancelled));
                        return;
                    }
                }
            }
        };

        match result {
            Ok(MediaResult { parts, keep }) => {
                let decls: Vec<PartDecl> = parts.iter().map(|p| p.decl.clone()).collect();
                if let Err(code) = self.caps.check_parts(&decls) {
                    let _ = write_frame(&mut send, &MediaReply::Failed { code: code.into() }).await;
                    let _ = send.finish();
                    drop(keep);
                    Self::report(
                        Some(&host),
                        rep(bytes_in, 0, MediaOutcome::Failed(code.into())),
                    );
                    return;
                }
                match send_parts(&mut send, parts, decls).await {
                    Ok(bytes_out) => {
                        let _ = send.finish();
                        drop(keep);
                        Self::report(Some(&host), rep(bytes_in, bytes_out, MediaOutcome::Done));
                    }
                    Err(code) => {
                        let _ = send.reset(VarInt::from_u32(CLOSE_CODE_PROTOCOL_ERROR));
                        drop(keep);
                        Self::report(
                            Some(&host),
                            rep(bytes_in, 0, MediaOutcome::Failed(code.into())),
                        );
                    }
                }
            }
            Err(code) => {
                let _ = write_frame(&mut send, &MediaReply::Failed { code: code.clone() }).await;
                let _ = send.finish();
                Self::report(Some(&host), rep(bytes_in, 0, MediaOutcome::Failed(code)));
            }
        }
        drop(slot);
    }
}

/// Parses an ask frame: an unknown job is "not offered", a newer version is "update both".
fn parse_ask(raw: &[u8]) -> Result<MediaAsk, &'static str> {
    let value: serde_json::Value = serde_json::from_slice(raw).map_err(|_| codes::BAD_ASK)?;
    let v = value.get("v").and_then(serde_json::Value::as_u64);
    if let Some(v) = v
        && v != u64::from(MEDIA_VERSION)
    {
        return Err(codes::UPDATE_BOTH);
    }
    let known = matches!(
        value.get("job").and_then(serde_json::Value::as_str),
        Some("engines" | "studio" | "speak" | "transcribe")
    );
    if !known {
        return Err(codes::NOT_OFFERED);
    }
    serde_json::from_value(value).map_err(|_| codes::BAD_ASK)
}

/// Sends the result frame and every part's bytes, exactly as declared.
async fn send_parts(
    send: &mut SendStream,
    parts: Vec<MediaPart>,
    decls: Vec<PartDecl>,
) -> Result<u64, &'static str> {
    // Every body must match its declared size before the result frame goes out.
    for p in &parts {
        let len = match &p.body {
            PartBody::Bytes(b) => b.len() as u64,
            PartBody::File(path) => tokio::fs::metadata(path)
                .await
                .map_err(|_| codes::FAILED)?
                .len(),
        };
        if len != p.decl.size {
            return Err(codes::FAILED);
        }
    }
    write_frame(send, &MediaReply::Result { parts: decls })
        .await
        .map_err(|_| codes::FAILED)?;
    let mut total = 0u64;
    for p in parts {
        match p.body {
            PartBody::Bytes(b) => send.write_all(&b).await.map_err(|_| codes::FAILED)?,
            PartBody::File(path) => {
                let file = tokio::fs::File::open(&path)
                    .await
                    .map_err(|_| codes::FAILED)?;
                let mut limited = file.take(p.decl.size);
                let copied = tokio::io::copy(&mut limited, send)
                    .await
                    .map_err(|_| codes::FAILED)?;
                if copied != p.decl.size {
                    return Err(codes::FAILED);
                }
            }
        }
        total += p.decl.size;
    }
    Ok(total)
}

impl ProtocolHandler for MediaDoor {
    async fn accept(&self, conn: Connection) -> Result<(), AcceptError> {
        let peer = DeviceId::from_endpoint_id(conn.remote_id());
        let route = route_for_connection(&conn);
        let mut tasks = tokio::task::JoinSet::new();
        while let Ok((send, recv)) = conn.accept_bi().await {
            let door = self.clone();
            tasks.spawn(async move { door.serve(peer, route, send, recv).await });
            while tasks.try_join_next().is_some() {}
        }
        // The connection closed (Stop, a removed pair, the guest quit): every job sees its
        // stream fail, drops its host future (cancelling it) and still writes its audit row.
        while tasks.join_next().await.is_some() {}
        Ok(())
    }
}

// ---- Guest side -------------------------------------------------------------------------------

/// What a running job says next.
#[derive(Debug, Clone, PartialEq)]
pub enum MediaEvent {
    Progress(JobProgress),
    /// The parts follow; read each with [`MediaJobStream::read_part`] in order.
    Result(Vec<PartDecl>),
}

/// A guest's media connection to one paired host.
#[derive(Debug, Clone)]
pub struct MediaClient {
    conn: Connection,
    caps: MediaCaps,
    times: MediaTimes,
}

impl MediaClient {
    #[must_use]
    pub fn new(conn: Connection, caps: MediaCaps, times: MediaTimes) -> Self {
        Self { conn, caps, times }
    }

    /// The underlying connection.
    #[must_use]
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Whether the connection is still open.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.conn.close_reason().is_none()
    }

    /// Asks the host for its engines: a JSON document of names and ids, at most 1 MiB.
    pub async fn engines(&self) -> Result<serde_json::Value, MediaError> {
        let mut job = self
            .start(MediaAsk::Engines { v: MEDIA_VERSION }, Vec::new())
            .await?;
        loop {
            match job.next().await? {
                MediaEvent::Progress(_) => {}
                MediaEvent::Result(parts) => {
                    let [part] = parts.as_slice() else {
                        return Err(MediaError::Protocol("engines answer has one part".into()));
                    };
                    if part.mime != "application/json" {
                        return Err(MediaError::Protocol("engines answer is JSON".into()));
                    }
                    let bytes = job.read_part(part).await?;
                    job.expect_end().await?;
                    return serde_json::from_slice(&bytes)
                        .map_err(|e| MediaError::Protocol(e.to_string()));
                }
            }
        }
    }

    /// Opens a job stream, sends `ask` and its payloads (in the declared order), and waits for
    /// the host's answer. `Ok` means the host accepted the job.
    pub async fn start(
        &self,
        ask: MediaAsk,
        payloads: Vec<Vec<u8>>,
    ) -> Result<MediaJobStream, MediaError> {
        self.caps
            .check_ask(&ask)
            .map_err(|code| MediaError::Refused(code.into()))?;
        let declared = ask.payloads();
        if declared.len() != payloads.len()
            || declared
                .iter()
                .zip(&payloads)
                .any(|((_, _, size), bytes)| *size != bytes.len() as u64)
        {
            return Err(MediaError::Protocol("payloads differ from the ask".into()));
        }
        let (mut send, mut recv) =
            tokio::time::timeout(self.times.first_frame, self.conn.open_bi())
                .await
                .map_err(|_| MediaError::Lost)?
                .map_err(|e| MediaError::Closed(e.to_string()))?;
        let mut wrote = write_frame(&mut send, &ask)
            .await
            .map_err(|e| MediaError::Closed(e.to_string()));
        if wrote.is_ok() {
            for bytes in &payloads {
                if let Err(e) = send.write_all(bytes).await {
                    wrote = Err(MediaError::Closed(e.to_string()));
                    break;
                }
            }
        }
        let _ = send.finish();
        // A refusal may come before the host read the payloads: read the answer either way.
        let reply = read_reply(&mut recv, self.times.first_frame).await;
        match reply {
            Ok(MediaReply::Accepted { place }) => {
                wrote?;
                Ok(MediaJobStream {
                    send,
                    recv,
                    place,
                    caps: self.caps,
                    times: self.times,
                    finished: false,
                })
            }
            Ok(MediaReply::Refused { code }) => Err(MediaError::Refused(code)),
            Ok(_) => Err(MediaError::Protocol("expected an answer to the ask".into())),
            Err(e) => Err(wrote.err().unwrap_or(e)),
        }
    }
}

/// One accepted job's stream on the guest.
#[derive(Debug)]
pub struct MediaJobStream {
    send: SendStream,
    recv: RecvStream,
    place: u32,
    caps: MediaCaps,
    times: MediaTimes,
    finished: bool,
}

impl MediaJobStream {
    /// The job's place among the host's open jobs when it was accepted (0 = first).
    #[must_use]
    pub fn place(&self) -> u32 {
        self.place
    }

    /// The next frame: progress, or the result's declared parts. A failure is an error; 60 s
    /// without a frame is [`MediaError::Lost`].
    pub async fn next(&mut self) -> Result<MediaEvent, MediaError> {
        if self.finished {
            return Err(MediaError::Protocol("the result was already read".into()));
        }
        match read_reply(&mut self.recv, self.times.silence).await? {
            MediaReply::Progress {
                state,
                progress,
                waiting_for,
            } => Ok(MediaEvent::Progress(JobProgress {
                state,
                progress: progress.map(|p| p.clamp(0.0, 1.0)),
                waiting_for,
            })),
            MediaReply::Result { parts } => {
                self.caps.check_parts(&parts).map_err(|code| {
                    if code == codes::TOO_LARGE {
                        MediaError::TooLarge
                    } else {
                        MediaError::Protocol("a result type this computer does not accept".into())
                    }
                })?;
                self.finished = true;
                Ok(MediaEvent::Result(parts))
            }
            MediaReply::Failed { code } => Err(MediaError::Failed(code)),
            MediaReply::Accepted { .. } | MediaReply::Refused { .. } => {
                Err(MediaError::Protocol("unexpected frame".into()))
            }
        }
    }

    /// Reads one declared part into memory (pictures, WAVs, the engines answer).
    pub async fn read_part(&mut self, decl: &PartDecl) -> Result<Vec<u8>, MediaError> {
        let cap = self.caps.for_part(&decl.mime).ok_or(MediaError::TooLarge)?;
        read_exact_capped_with_deadline(
            &mut self.recv,
            decl.size,
            cap,
            self.times.silence,
            self.times.max_transfer,
        )
        .await
    }

    /// Copies one declared part into `writer` (a video written straight to its file).
    pub async fn read_part_into<W>(
        &mut self,
        decl: &PartDecl,
        writer: &mut W,
    ) -> Result<u64, MediaError>
    where
        W: AsyncWrite + Unpin,
    {
        let cap = self.caps.for_part(&decl.mime).ok_or(MediaError::TooLarge)?;
        let deadline = stream_transfer_deadline(self.times.max_transfer, decl.size);
        read_exact_into_with_deadline(
            &mut self.recv,
            decl.size,
            cap,
            self.times.silence,
            deadline,
            writer,
        )
        .await
    }

    /// After the last part: nothing may follow.
    pub async fn expect_end(&mut self) -> Result<(), MediaError> {
        expect_end(&mut self.recv, self.times.silence).await
    }

    /// Stops the job: resets the stream, which cancels it on the host.
    pub fn cancel(mut self) {
        let _ = self.send.reset(VarInt::from_u32(0));
        let _ = self.recv.stop(VarInt::from_u32(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_use_the_documented_wire_shape() {
        let ask = MediaAsk::Speak {
            v: 1,
            text: "Hello".into(),
            model_id: "kokoro".into(),
            voice: Some("af_heart".into()),
        };
        let json = serde_json::to_value(&ask).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "job": "speak", "v": 1, "text": "Hello", "modelId": "kokoro", "voice": "af_heart" })
        );
        let engines: MediaAsk = serde_json::from_str(r#"{ "v": 1, "job": "engines" }"#).unwrap();
        assert_eq!(engines, MediaAsk::Engines { v: 1 });
        let reply = serde_json::to_value(MediaReply::Progress {
            state: ProgressState::Waiting,
            progress: None,
            waiting_for: Some("lane".into()),
        })
        .unwrap();
        assert_eq!(reply["t"], "progress");
        assert_eq!(reply["waitingFor"], "lane");
    }

    #[test]
    fn unknown_jobs_and_newer_versions_are_refused_by_code() {
        assert_eq!(
            parse_ask(br#"{"v":1,"job":"paint"}"#),
            Err(codes::NOT_OFFERED)
        );
        assert_eq!(
            parse_ask(br#"{"v":2,"job":"engines"}"#),
            Err(codes::UPDATE_BOTH)
        );
        assert_eq!(parse_ask(b"not json"), Err(codes::BAD_ASK));
        assert_eq!(
            parse_ask(br#"{"v":1,"job":"speak","text":1}"#),
            Err(codes::BAD_ASK)
        );
        assert!(parse_ask(br#"{"v":1,"job":"engines"}"#).is_ok());
    }

    #[test]
    fn added_pictures_over_the_cap_are_refused() {
        let caps = MediaCaps::default();
        let studio = |refs: Vec<RefDecl>| MediaAsk::Studio {
            v: 1,
            kind: "picture".into(),
            model: "sdxl".into(),
            prompt: "a lighthouse".into(),
            settings: serde_json::Value::Null,
            refs,
        };
        let pic = |size| RefDecl {
            role: "reference".into(),
            mime: "image/png".into(),
            size,
        };
        assert!(caps.check_ask(&studio(vec![pic(1024)])).is_ok());
        assert_eq!(
            caps.check_ask(&studio(vec![pic(MEDIA_PICTURE_MAX + 1)])),
            Err(codes::TOO_LARGE)
        );
        assert_eq!(
            caps.check_ask(&studio((0..9).map(|_| pic(10)).collect())),
            Err(codes::TOO_LARGE)
        );
        let svg = RefDecl {
            role: "reference".into(),
            mime: "image/svg+xml".into(),
            size: 10,
        };
        assert_eq!(caps.check_ask(&studio(vec![svg])), Err(codes::BAD_ASK));
        let long = MediaAsk::Speak {
            v: 1,
            text: "a".repeat(MEDIA_SPEAK_MAX_CHARS + 1),
            model_id: "m".into(),
            voice: None,
        };
        assert_eq!(caps.check_ask(&long), Err(codes::TOO_LARGE));
    }

    #[test]
    fn media_results_over_the_cap_are_refused() {
        let caps = MediaCaps::default();
        let part = |mime: &str, size| PartDecl {
            mime: mime.into(),
            size,
            width: None,
            height: None,
            duration_ms: None,
        };
        assert!(caps.check_parts(&[part("image/png", 10)]).is_ok());
        assert!(
            caps.check_parts(&[part("video/mp4", MEDIA_VIDEO_MAX)])
                .is_ok()
        );
        assert_eq!(
            caps.check_parts(&[part("image/png", MEDIA_PICTURE_MAX + 1)]),
            Err(codes::TOO_LARGE)
        );
        assert_eq!(
            caps.check_parts(&[part("audio/wav", SPOKEN_MAX + 1)]),
            Err(codes::TOO_LARGE)
        );
        assert_eq!(
            caps.check_parts(&[part("application/x-msdownload", 10)]),
            Err(codes::BAD_ASK)
        );
        assert_eq!(caps.check_parts(&[]), Err(codes::TOO_LARGE));
    }

    #[tokio::test]
    async fn results_longer_than_declared_end_the_stream() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        a.write_all(b"abcdefXYZ").await.unwrap();
        drop(a);
        let got = read_exact_capped(&mut b, 6, 100, std::time::Duration::from_secs(1))
            .await
            .unwrap();
        assert_eq!(got, b"abcdef");
        assert_eq!(
            expect_end(&mut b, std::time::Duration::from_secs(1)).await,
            Err(MediaError::Protocol("longer than declared".into()))
        );
    }

    #[tokio::test]
    async fn sizes_over_the_cap_are_refused_before_a_byte_is_read() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(b"xx").await.unwrap();
        assert_eq!(
            read_exact_capped(&mut b, 101, 100, std::time::Duration::from_secs(1)).await,
            Err(MediaError::TooLarge)
        );
        // Nothing was consumed.
        let mut two = [0u8; 2];
        b.read_exact(&mut two).await.unwrap();
        assert_eq!(&two, b"xx");
    }

    #[tokio::test]
    async fn a_short_or_silent_payload_ends_the_stream() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(b"abc").await.unwrap();
        drop(a);
        assert_eq!(
            read_exact_capped(&mut b, 5, 100, std::time::Duration::from_secs(1)).await,
            Err(MediaError::Protocol("shorter than declared".into()))
        );
        let (_keep, mut silent) = tokio::io::duplex(64);
        assert_eq!(
            read_exact_capped(&mut silent, 5, 100, std::time::Duration::from_millis(50)).await,
            Err(MediaError::Lost)
        );
    }

    #[test]
    fn the_stream_limits_are_four_per_computer_and_eight_in_all() {
        let limiter = Arc::new(StreamLimiter::new(
            MEDIA_MAX_STREAMS_PER_DEVICE,
            MEDIA_MAX_STREAMS_TOTAL,
        ));
        let a = crate::identity::DeviceKey::generate().device_id();
        let b = crate::identity::DeviceKey::generate().device_id();
        let c = crate::identity::DeviceKey::generate().device_id();
        let mut held = Vec::new();
        for _ in 0..4 {
            held.push(limiter.try_acquire(a, None).expect("a has room"));
        }
        assert!(
            limiter.try_acquire(a, None).is_none(),
            "a fifth from one computer is busy"
        );
        for _ in 0..4 {
            held.push(limiter.try_acquire(b, None).expect("b has room"));
        }
        assert!(
            limiter.try_acquire(c, None).is_none(),
            "a ninth in all is busy"
        );
        held.pop();
        assert!(
            limiter.try_acquire(c, None).is_some(),
            "a freed slot is usable again"
        );
    }

    #[test]
    fn the_link_error_for_a_host_without_media_is_update_both() {
        assert_eq!(
            MediaError::from_link(&LinkError::NewerApp),
            MediaError::UpdateBoth
        );
        assert_eq!(
            MediaError::from_link(&LinkError::OlderApp),
            MediaError::UpdateBoth
        );
    }

    #[test]
    fn studio_ask_combined_refs_over_total_cap_are_refused() {
        let caps = MediaCaps::default();
        let studio = |refs: Vec<RefDecl>| MediaAsk::Studio {
            v: 1,
            kind: "picture".into(),
            model: "sdxl".into(),
            prompt: "a lighthouse".into(),
            settings: serde_json::Value::Null,
            refs,
        };
        let pic = |size| RefDecl {
            role: "reference".into(),
            mime: "image/png".into(),
            size,
        };
        assert!(
            caps.check_ask(&studio(vec![pic(32 * 1024 * 1024), pic(32 * 1024 * 1024)]))
                .is_ok()
        );
        assert_eq!(
            caps.check_ask(&studio(vec![pic(40 * 1024 * 1024), pic(40 * 1024 * 1024)])),
            Err(codes::TOO_LARGE)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn trickle_transfer_ends_at_total_deadline() {
        use std::pin::Pin;
        use std::task::{Context, Poll};
        use std::time::Duration;

        struct TrickleReader {
            interval: Duration,
            timer: Option<Pin<Box<tokio::time::Sleep>>>,
        }
        impl AsyncRead for TrickleReader {
            fn poll_read(
                mut self: Pin<&mut Self>,
                cx: &mut Context<'_>,
                buf: &mut tokio::io::ReadBuf<'_>,
            ) -> Poll<std::io::Result<()>> {
                if self.timer.is_none() {
                    self.timer = Some(Box::pin(tokio::time::sleep(self.interval)));
                }
                if let Some(t) = self.timer.as_mut() {
                    match t.as_mut().poll(cx) {
                        Poll::Ready(()) => {
                            self.timer = None;
                            buf.put_slice(b"x");
                            Poll::Ready(Ok(()))
                        }
                        Poll::Pending => Poll::Pending,
                    }
                } else {
                    Poll::Pending
                }
            }
        }

        let mut reader = TrickleReader {
            interval: Duration::from_secs(5),
            timer: None,
        };
        let mut sink = Vec::new();
        let res = read_exact_into_with_deadline(
            &mut reader,
            100,
            100,
            Duration::from_secs(10),
            Duration::from_secs(12),
            &mut sink,
        )
        .await;
        assert_eq!(res, Err(MediaError::Lost));
        assert!(sink.len() < 10);
    }

    #[test]
    fn stream_transfer_deadline_scales_for_large_video_parts() {
        use std::time::Duration;

        let base = Duration::from_secs(MEDIA_MAX_TRANSFER_SECS);
        // Small payloads keep the base deadline.
        assert_eq!(stream_transfer_deadline(base, 10 * 1024 * 1024), base);
        // Short test base deadlines stay short for tiny parts.
        assert_eq!(
            stream_transfer_deadline(Duration::from_secs(2), 100),
            Duration::from_secs(2)
        );
        // 300 MiB scales above 300s (600s at 512 KiB/s).
        assert_eq!(
            stream_transfer_deadline(base, 300 * 1024 * 1024),
            Duration::from_secs(600)
        );
        // 1 GiB is capped at MEDIA_MAX_STREAM_TRANSFER_SECS (1800s).
        assert_eq!(
            stream_transfer_deadline(base, MEDIA_VIDEO_MAX),
            Duration::from_secs(MEDIA_MAX_STREAM_TRANSFER_SECS)
        );
    }
}
