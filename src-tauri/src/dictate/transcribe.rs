//! Turning audio into text (0.4.0, speaking instead of typing): what the app does with a
//! recording from the microphone or an attached audio file, before and after the engine.
//!
//! 1. **Size first.** A recording is at most [`MAX_RECORD_SECONDS`] of 16-bit sound at
//!    [`PCM_RATE`] (and a second more); a file at most [`MAX_FILE_BYTES`]. Anything larger is
//!    refused before any work.
//! 2. **A file is read in memory** by `voice::decode::decode_bytes` (Symphonia: MP3, WAV,
//!    FLAC, Ogg Vorbis), off the async workers and one file at a time in the whole app (the
//!    decode turn Voice's recordings use). Sound longer than [`MAX_AUDIO_SECONDS`] is refused.
//! 3. **Silence starts nothing** ([`is_silent`]): a press with nothing said never loads a model.
//! 4. **Pieces** of at most [`PIECE_SECONDS`], each cut at the quietest moment near its end
//!    ([`split`]), each sent as a plain 16-bit WAV ([`wav16`]). The texts are joined with a
//!    space and cleaned ([`join`]).
//!
//! **Privacy.** Nothing here is written to a file or logged: the audio and the text stay in
//! memory until the answer goes back to the webview. Log lines hold sizes and seconds only.

use std::ops::Range;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use super::engine::{DictateEngine, ModelFiles, Piece};
use super::errors;
use crate::error::{AppError, AppResult};

/// The rate of a recording from the microphone (the webview's recorder sends 16-bit mono at
/// this rate).
pub const PCM_RATE: u32 = 16_000;

/// The longest recording from the microphone, in seconds: the recorder stops there.
pub const MAX_RECORD_SECONDS: u64 = 300;

/// The longest sound turned into text, in seconds (an attached file).
pub const MAX_AUDIO_SECONDS: u64 = 600;

/// The largest attached audio file: 32 MiB, the chat box's limit for a file.
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

/// The longest piece sent to the engine at a time, in seconds.
pub const PIECE_SECONDS: f64 = 30.0;

/// Where a piece may be cut: within the last this many seconds of its span.
const CUT_WINDOW_SECONDS: f64 = 5.0;

/// The window the quietest moment is looked for in, in seconds.
const QUIET_WINDOW_SECONDS: f64 = 0.1;

/// A piece shorter than this is dropped (a breath at the end).
const MIN_PIECE_SECONDS: f64 = 0.3;

/// Below this peak (about -40 dBFS) and [`SILENT_RMS`], a recording holds no words.
const SILENT_PEAK: f32 = 0.01;
const SILENT_RMS: f32 = 0.003;

/// What the webview sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A recording: little-endian signed 16-bit mono at [`PCM_RATE`].
    Pcm16k,
    /// An audio file's bytes.
    File,
}

impl Kind {
    /// The `x-dictate-kind` header's value.
    pub fn parse(header: &str) -> Option<Self> {
        match header {
            "pcm16k" => Some(Self::Pcm16k),
            "file" => Some(Self::File),
            _ => None,
        }
    }
}

/// The most bytes of `kind` taken.
pub fn max_bytes(kind: Kind) -> u64 {
    match kind {
        Kind::Pcm16k => (MAX_RECORD_SECONDS + 1) * u64::from(PCM_RATE) * 2,
        Kind::File => MAX_FILE_BYTES,
    }
}

/// Refuses a body larger than `kind` takes, or empty.
pub fn check_size(kind: Kind, bytes: usize) -> AppResult<()> {
    if bytes as u64 > max_bytes(kind) {
        return Err(match kind {
            Kind::Pcm16k => errors::too_long(),
            Kind::File => errors::too_big(bytes),
        });
    }
    if bytes == 0 {
        return Err(errors::nothing_heard());
    }
    Ok(())
}

/// The samples of a recording (16-bit little-endian), between -1.0 and 1.0. A last odd byte
/// is left out.
pub fn pcm_samples(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 32768.0)
        .collect()
}

/// Whether `samples` hold no words: the loudest sample under [`SILENT_PEAK`] and the average
/// loudness (RMS) under [`SILENT_RMS`], or nothing at all.
pub fn is_silent(samples: &[f32]) -> bool {
    if samples.is_empty() {
        return true;
    }
    let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
    let rms = (samples
        .iter()
        .map(|s| f64::from(*s) * f64::from(*s))
        .sum::<f64>()
        / samples.len() as f64)
        .sqrt() as f32;
    peak < SILENT_PEAK && rms < SILENT_RMS
}

/// `samples` at `rate` in pieces of at most [`PIECE_SECONDS`]: each piece but the last ends at
/// the quietest [`QUIET_WINDOW_SECONDS`] of the last [`CUT_WINDOW_SECONDS`] of its span, so a
/// word is cut only when there is no pause. A last piece shorter than [`MIN_PIECE_SECONDS`]
/// is dropped (unless it is the only one). The pieces follow each other with no gap.
pub fn split(samples: &[f32], rate: u32) -> Vec<Range<usize>> {
    let rate = rate as usize;
    let most = (PIECE_SECONDS * rate as f64) as usize;
    let window = ((QUIET_WINDOW_SECONDS * rate as f64) as usize).max(1);
    let search = (CUT_WINDOW_SECONDS * rate as f64) as usize;
    let least = (MIN_PIECE_SECONDS * rate as f64) as usize;
    let mut pieces = Vec::new();
    let mut start = 0;
    while samples.len() - start > most {
        let end = start + most;
        let from = end.saturating_sub(search).max(start + window);
        let cut = quietest(samples, from, end, window);
        pieces.push(start..cut);
        start = cut;
    }
    if start < samples.len() && (samples.len() - start >= least || pieces.is_empty()) {
        pieces.push(start..samples.len());
    }
    pieces
}

/// The end of the quietest `window` of samples ending between `from` and `to`, stepping a
/// window at a time; `to` when nothing is quieter.
fn quietest(samples: &[f32], from: usize, to: usize, window: usize) -> usize {
    let energy = |end: usize| -> f64 {
        samples[end - window..end]
            .iter()
            .map(|s| f64::from(*s) * f64::from(*s))
            .sum()
    };
    let mut best = to;
    let mut best_energy = energy(to);
    let mut end = from;
    while end < to {
        let e = energy(end);
        if e < best_energy {
            best = end;
            best_energy = e;
        }
        end += window;
    }
    best
}

/// A plain WAV file of `samples` at `rate`: 16-bit PCM, one channel, the 44-byte header and
/// nothing else (no label: it is the person's own voice, not a made one).
pub fn wav16(samples: &[f32], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + samples.len() * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}

/// How long the engine may take for a piece of `seconds`: a minute, plus four times the
/// piece, at most ten minutes. A backstop: Cancel ends a request at once.
pub fn piece_timeout(seconds: f64) -> Duration {
    Duration::from_secs_f64((60.0 + 4.0 * seconds).min(600.0))
}

/// The pieces' texts as one: each cleaned (`runtime::clean_transcript`), the empty ones left
/// out, joined with a space.
pub fn join(texts: &[String]) -> String {
    texts
        .iter()
        .map(|t| runtime::clean_transcript(t))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The sound of an attached file, read in the decode turn: its samples and rate.
async fn read_file(bytes: Vec<u8>) -> AppResult<(Vec<f32>, u32)> {
    use voice::decode::{DecodeError, REFERENCE_RATE, decode_bytes};
    let read = crate::voice::voices::in_decode_turn(move || {
        decode_bytes(bytes, MAX_FILE_BYTES, MAX_AUDIO_SECONDS as f64)
    })
    .await
    .unwrap_or(Err(DecodeError::Unreadable));
    match read {
        Ok(decoded) => Ok((decoded.samples, REFERENCE_RATE)),
        Err(DecodeError::TooLong) => Err(errors::too_long()),
        Err(DecodeError::TooBig) => Err(errors::too_big(MAX_FILE_BYTES as usize + 1)),
        Err(DecodeError::TooShort) => Err(errors::nothing_heard()),
        Err(_) => Err(errors::bad_audio()),
    }
}

/// Turns `body` of `kind` into text with `model` on `engine`, unless `cancel` fires first.
pub async fn run(
    engine: &DictateEngine,
    model: &ModelFiles,
    kind: Kind,
    body: Vec<u8>,
    cancel: &CancellationToken,
) -> AppResult<String> {
    check_size(kind, body.len())?;
    let (samples, rate) = match kind {
        Kind::Pcm16k => (pcm_samples(&body), PCM_RATE),
        Kind::File => read_file(body).await?,
    };
    if cancel.is_cancelled() {
        return Err(errors::cancelled());
    }
    let seconds = samples.len() as f64 / f64::from(rate);
    if seconds > MAX_AUDIO_SECONDS as f64 {
        return Err(errors::too_long());
    }
    if is_silent(&samples) {
        return Err(errors::nothing_heard());
    }
    let pieces: Vec<Piece> = split(&samples, rate)
        .into_iter()
        .map(|range| Piece {
            seconds: range.len() as f64 / f64::from(rate),
            wav: wav16(&samples[range], rate),
        })
        .collect();
    drop(samples);
    tracing::info!(
        seconds = format!("{seconds:.1}"),
        pieces = pieces.len(),
        "turning speech into text"
    );
    let texts = engine.transcribe(model, &pieces, cancel).await?;
    let text = join(&texts);
    if text.is_empty() {
        return Err(errors::nothing_heard());
    }
    Ok(text)
}

/// A request id the webview made (`x-dictate-request`): at most 64 letters, digits and dashes.
pub fn valid_request_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The cancels of the requests on their way, by request id.
#[derive(Default)]
pub struct Cancels(std::sync::Mutex<std::collections::HashMap<String, CancellationToken>>);

impl Cancels {
    /// A token for request `id`, forgotten when the returned guard is dropped.
    pub fn register(&self, id: &str) -> CancelGuard<'_> {
        let token = CancellationToken::new();
        if let Ok(mut map) = self.0.lock() {
            map.insert(id.to_owned(), token.clone());
        }
        CancelGuard {
            cancels: self,
            id: id.to_owned(),
            token,
        }
    }

    /// Cancels request `id`, when it is on its way.
    pub fn cancel(&self, id: &str) {
        if let Ok(map) = self.0.lock()
            && let Some(token) = map.get(id)
        {
            token.cancel();
        }
    }
}

/// A request's cancel, forgotten when dropped.
pub struct CancelGuard<'a> {
    cancels: &'a Cancels,
    id: String,
    pub token: CancellationToken,
}

impl Drop for CancelGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut map) = self.cancels.0.lock() {
            map.remove(&self.id);
        }
    }
}

/// An error from a request whose header was missing or odd.
pub fn bad_header(what: &str) -> AppError {
    AppError::bad_request(format!("The request has no valid {what}."))
}

#[cfg(test)]
#[path = "transcribe_tests.rs"]
mod tests;
