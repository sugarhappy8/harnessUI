//! A person's recording read into sound the voice engine can be given (design 6.4).
//!
//! [`decode_file`] reads one MP3, WAV, FLAC or Ogg Vorbis file and gives its sound back in
//! one channel at [`REFERENCE_RATE`]. Symphonia reads the file and rubato changes the rate.
//! It is the only function in this crate that opens a file.
//!
//! An M4A file is not read. Its sound is AAC, which is not a codec that is free to use, so
//! no decoder for it is built in until the owner decides to carry one. The workspace's
//! `Cargo.toml` says how to turn it on.
//!
//! The file is a stranger's: it may be broken, or made to do harm. So:
//!
//! - **It is never trusted about its size.** A file over [`MAX_FILE_BYTES`] is turned away
//!   before a byte of it is read, and no more is read than the size it had when it was
//!   opened. Only a real file is opened, never a device or a pipe.
//! - **Reading stops at [`MAX_SECONDS`] of sound.** A file whose header says it is longer is
//!   turned away at once. One that does not say is read until its sound passes the limit,
//!   and not to its end.
//! - **Memory stays near the size of the answer.** The sound is brought to one channel and
//!   to the new rate a small block at a time, so the most this holds is the answer itself:
//!   30 minutes at 24 kHz are 43 million samples, about 170 MB. The room set aside for the
//!   length a header says is given back once the sound is read, so a file that holds less
//!   than it says keeps only the room of what it holds.
//! - **A file's rate cannot make the work large.** A file may be at any rate from 4 kHz to
//!   384 kHz. The usual rates are changed by FFT, in blocks of a few thousand samples. A
//!   rate that shares too little with the new rate for such blocks is changed by sinc
//!   interpolation, which needs none. So no header can ask for a block of a second of sound.
//! - **Bad samples do not get through.** A sample that is not a number becomes silence, and
//!   one louder than full scale is cut to full scale.
//! - **A broken stretch costs only itself.** A piece of the file that cannot be read is
//!   stepped over, up to 64 of them (`MAX_BAD_PACKETS`); after that, or when the file ends
//!   early, the sound read so far is kept. A file with something wrong in it and less than
//!   [`MIN_SECONDS`] of sound is [`DecodeError::Unreadable`].
//! - **A file cannot keep the reader busy with nothing.** After 100,000 pieces in a row
//!   that hold no sound (`MAX_EMPTY_PACKETS`) the rest of the file is left out, like the
//!   rest of a broken file.
//! - **Nothing here panics on a file.** The readers are other people's code, so a panic in
//!   them is caught and counts as a broken file.
//!
//! This module logs nothing, and no error holds the file's name or where it is. Symphonia
//! may write a line through the `log` crate about what it stepped over in a broken file:
//! sizes and the names of parts of the format, never the file's name, where it is, or the
//! words in its tags.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, Fft, FixedAsync, FixedSync, Indexing, Resampler, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};
use symphonia::core::codecs::audio::well_known::CODEC_ID_MP3;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Duration, Timestamp};

/// Samples a second of every sound this module gives back, and of the reference recording a
/// voice is made from. It is the rate the suggested cloning models work at (design 5).
pub const REFERENCE_RATE: u32 = 24_000;

/// The largest file that is read: 500 MiB, which the app says as 524 MB.
pub const MAX_FILE_BYTES: u64 = 500 * 1024 * 1024;

/// The longest sound that is read, in seconds: 30 minutes.
pub const MAX_SECONDS: f64 = 30.0 * 60.0;

/// The shortest sound that is of use, in seconds.
pub const MIN_SECONDS: f64 = 1.0;

/// The most channels a file may have. They are averaged into one.
const MAX_CHANNELS: usize = 8;

/// The rates a file may have, in samples a second. Less than the lowest cannot carry a
/// voice. No recorder goes above the highest, and the memory the rate change needs grows
/// with the rate.
const SOURCE_RATES: std::ops::RangeInclusive<u32> = 4_000..=384_000;

/// How many pieces of a file may fail to be read before the rest of it is left out. Players
/// step over a broken piece the same way; 64 of them are a second or two of sound.
const MAX_BAD_PACKETS: u32 = 64;

/// How many pieces in a row may hold no sound before the rest of the file is left out. A
/// real file has a few such pieces where its sound starts; this many are a file made to
/// keep the reader busy.
const MAX_EMPTY_PACKETS: u32 = 100_000;

/// The most pieces that are taken from one file. 30 minutes of sound are well under a
/// million pieces in every format read here, so this only stops a file made to keep the
/// reader busy with pieces that hold nothing.
const MAX_PACKETS: u64 = 20_000_000;

/// About how many samples of a file the rate change takes at a time: this many, or up to
/// twice as many where a block must be a whole number of samples at both rates. More makes
/// the filter of the FFT resampler sharper; this many leaves a tone at 440 Hz as it was and
/// takes out what the new rate cannot hold.
const RESAMPLE_BLOCK: usize = 2_048;

/// How long the filter of the sinc resampler is, in samples at the lower of the two rates.
/// Going down from a file's rate that is more samples of the file: 2,048 at the highest
/// rate a file may have.
const SINC_TAPS: usize = 128;

/// How many places between two samples the sinc resampler keeps its filter ready for. It
/// goes in a straight line between two of them.
const SINC_STEPS: usize = 128;

/// How much room is added when the answer outgrows what was set aside for it: one minute of
/// sound. A `Vec` left to itself doubles, which near the end of a long file would ask for
/// twice the file's room at once.
const GROWTH: usize = REFERENCE_RATE as usize * 60;

/// The sound of one file: one channel at [`REFERENCE_RATE`].
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// The samples, each between -1.0 and 1.0.
    pub samples: Vec<f32>,
    /// How long the sound is: the number of samples over [`REFERENCE_RATE`].
    pub seconds: f64,
}

/// Why a file gave no sound. It says nothing about which file: no name and no path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The file is not there, it is not sound this app reads, or it is too broken to give a
    /// second of sound.
    Unreadable,
    /// The file is there but could not be opened: no permission, another program holds it,
    /// or it is a cloud file that is not on the disk (Task RW3).
    Unopenable,
    /// Less than [`MIN_SECONDS`] of sound.
    TooShort,
    /// More than [`MAX_SECONDS`] of sound.
    TooLong,
    /// More than [`MAX_FILE_BYTES`] on disk.
    TooBig,
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "the file could not be read as sound",
            Self::Unopenable => "the file is there but could not be opened",
            Self::TooShort => "the file holds less than one second of sound",
            Self::TooLong => "the file holds more than 30 minutes of sound",
            Self::TooBig => "the file is larger than 524 MB",
        })
    }
}

impl std::error::Error for DecodeError {}

/// The two limits of a read. The tests read with smaller ones.
struct Limits {
    max_bytes: u64,
    max_seconds: f64,
    /// Less sound than this is too short ([`MIN_SECONDS`] for a voice's recording).
    min_seconds: f64,
}

/// The limits [`decode_file`] keeps.
const LIMITS: Limits = Limits {
    max_bytes: MAX_FILE_BYTES,
    max_seconds: MAX_SECONDS,
    min_seconds: MIN_SECONDS,
};

/// The shortest sound [`decode_bytes`] gives back, in seconds: a tenth of a second, so a file
/// that holds sound at all is read, however short.
pub const MIN_BYTES_SECONDS: f64 = 0.1;

/// The sound of an audio file's bytes held in memory (0.4.0, speaking instead of typing: an
/// audio file attached in the chat), in one channel at [`REFERENCE_RATE`]. The same reader and
/// the same rules as [`decode_file`], with no file opened: `bytes` may be at most `max_bytes`
/// long and hold [`MIN_BYTES_SECONDS`] to `max_seconds` of sound.
///
/// Like [`decode_file`] it can take seconds, so it must not run on a thread that other work
/// waits for.
pub fn decode_bytes(
    bytes: Vec<u8>,
    max_bytes: u64,
    max_seconds: f64,
) -> Result<Decoded, DecodeError> {
    if bytes.len() as u64 > max_bytes {
        return Err(DecodeError::TooBig);
    }
    let limits = Limits {
        max_bytes,
        max_seconds,
        min_seconds: MIN_BYTES_SECONDS,
    };
    decode_source(Box::new(std::io::Cursor::new(bytes)), None, &limits)
}

/// The sound of the file at `path`, in one channel at [`REFERENCE_RATE`].
///
/// The file may be MP3, WAV, FLAC or Ogg Vorbis. What it is is found from its bytes; its
/// name only says where to look first. It may be at most [`MAX_FILE_BYTES`] on disk and hold
/// [`MIN_SECONDS`] to [`MAX_SECONDS`] of sound. Any other kind of file, an M4A file among
/// them, is [`DecodeError::Unreadable`]; one that is there but cannot be opened is
/// [`DecodeError::Unopenable`].
///
/// This reads the whole file and can take seconds, so it must not run on a thread that
/// other work waits for.
pub fn decode_file(path: &Path) -> Result<Decoded, DecodeError> {
    decode_file_within(path, &LIMITS)
}

/// Error from [`decode_file_stream`]: either a decode failure or the caller's callback stopped
/// early (for instance on cancellation or a downstream error).
#[derive(Debug, PartialEq, Eq)]
pub enum StreamDecodeError<E> {
    /// Underlying audio decoding or limit error.
    Decode(DecodeError),
    /// The caller's block callback requested an early stop.
    Stop(E),
}

impl<E: std::fmt::Display> std::fmt::Display for StreamDecodeError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(e) => write!(f, "{e}"),
            Self::Stop(e) => write!(f, "{e}"),
        }
    }
}

impl<E: std::fmt::Debug + std::fmt::Display> std::error::Error for StreamDecodeError<E> {}

/// What [`decode_file_stream`] delivered.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StreamDecoded {
    /// How long the delivered sound is.
    pub seconds: f64,
    /// Whether that is all the file holds. `false` when a part of the file could not be read:
    /// the sound that could be was delivered, and the person should be told of the rest.
    pub whole: bool,
}

/// Decodes the audio file at `path` into mono `f32` samples at [`REFERENCE_RATE`], delivering
/// small blocks to `on_block` without holding the whole file's sound in memory (0.7.0 C12).
///
/// Enforces `max_bytes` on disk and `max_seconds` of decoded sound (minimum
/// [`MIN_BYTES_SECONDS`]). Returning `Err(e)` from `on_block` stops decoding immediately and
/// returns `Err(StreamDecodeError::Stop(e))`. Returns the total seconds decoded on success, and
/// whether that was the whole file.
pub fn decode_file_stream<E>(
    path: &Path,
    max_bytes: u64,
    max_seconds: f64,
    mut on_block: impl FnMut(&[f32]) -> Result<(), E>,
) -> Result<StreamDecoded, StreamDecodeError<E>> {
    let limits = Limits {
        max_bytes,
        max_seconds,
        min_seconds: MIN_BYTES_SECONDS,
    };
    let (source, extension) = open_file_source(path, &limits).map_err(StreamDecodeError::Decode)?;
    let mut sink = FnSink {
        on_block: &mut on_block,
        emitted: 0,
    };
    let read = panic::catch_unwind(AssertUnwindSafe(|| {
        read_all_into(source, extension.as_deref(), &limits, &mut sink)
    }));
    let whole = match read {
        Ok(Ok(whole)) => whole,
        Ok(Err(e)) => return Err(e),
        Err(_) => false,
    };
    let seconds = sink.emitted as f64 / f64::from(REFERENCE_RATE);
    if seconds > limits.max_seconds {
        return Err(StreamDecodeError::Decode(DecodeError::TooLong));
    }
    if seconds < limits.min_seconds {
        return Err(StreamDecodeError::Decode(if whole {
            DecodeError::TooShort
        } else {
            DecodeError::Unreadable
        }));
    }
    Ok(StreamDecoded { seconds, whole })
}

/// Opens `path` as a capped [`MediaSource`] after verifying it is a regular file within `limits`.
fn open_file_source(
    path: &Path,
    limits: &Limits,
) -> Result<(Box<dyn MediaSource>, Option<String>), DecodeError> {
    // Asked of the path first: opening a pipe would wait for its other end.
    let is_file = |about: std::fs::Metadata| about.is_file().then_some(about);
    std::fs::metadata(path)
        .map_err(|e| open_problem(&e))
        .and_then(|about| is_file(about).ok_or(DecodeError::Unreadable))?;
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK: if the path became a FIFO since metadata(), opening must not block.
        opts.custom_flags(libc::O_NONBLOCK);
    }
    let file = opts.open(path).map_err(|e| open_problem(&e))?;
    // Asked again of what was opened, which is the file that is read.
    let length = file
        .metadata()
        .ok()
        .and_then(is_file)
        .ok_or(DecodeError::Unreadable)?
        .len();
    if length > limits.max_bytes {
        return Err(DecodeError::TooBig);
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_owned);
    Ok((Box::new(Capped { file, length }), extension))
}

/// [`decode_file`] with the limits given.
fn decode_file_within(path: &Path, limits: &Limits) -> Result<Decoded, DecodeError> {
    let (source, extension) = open_file_source(path, limits)?;
    decode_source(source, extension.as_deref(), limits)
}

/// What a failed open or look at a file that was asked for means: one not there (gone since
/// it was picked) is unreadable, as before; any other failure is a file that is there but
/// could not be opened (no permission, another program holds it, a cloud file that is not on
/// the disk), which is not the sound's fault (Task RW3).
fn open_problem(error: &std::io::Error) -> DecodeError {
    if error.kind() == std::io::ErrorKind::NotFound {
        DecodeError::Unreadable
    } else {
        DecodeError::Unopenable
    }
}

/// A file read no further than the length it had when it was opened, so one that grows
/// while it is read does not go on for ever.
struct Capped {
    file: File,
    length: u64,
}

impl Read for Capped {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let left = self.length.saturating_sub(self.file.stream_position()?);
        let most = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        self.file.read(&mut buffer[..most])
    }
}

impl Seek for Capped {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

impl MediaSource for Capped {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.length)
    }
}

/// Receives cleaned mono [`REFERENCE_RATE`] sample blocks from [`Mixer`].
trait BlockSink<E> {
    fn reserve(&mut self, _samples: usize) {}
    fn push(&mut self, samples: &[f32]) -> Result<(), StreamDecodeError<E>>;
}

struct VecSink<'a>(&'a mut Vec<f32>);

impl BlockSink<std::convert::Infallible> for VecSink<'_> {
    fn reserve(&mut self, samples: usize) {
        let _ = self.0.try_reserve_exact(samples);
    }

    fn push(&mut self, samples: &[f32]) -> Result<(), StreamDecodeError<std::convert::Infallible>> {
        append(self.0, samples).map_err(StreamDecodeError::Decode)
    }
}

struct FnSink<'a, F> {
    on_block: &'a mut F,
    emitted: u64,
}

impl<E, F: FnMut(&[f32]) -> Result<(), E>> BlockSink<E> for FnSink<'_, F> {
    fn push(&mut self, samples: &[f32]) -> Result<(), StreamDecodeError<E>> {
        if samples.is_empty() {
            return Ok(());
        }
        (self.on_block)(samples).map_err(StreamDecodeError::Stop)?;
        self.emitted += samples.len() as u64;
        Ok(())
    }
}

/// The sound of `source`. `extension` is the ending of the file's name, when it has one.
fn decode_source(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
    limits: &Limits,
) -> Result<Decoded, DecodeError> {
    sound_from(limits, |samples| {
        let mut sink = VecSink(samples);
        match read_all_into(source, extension, limits, &mut sink) {
            Ok(whole) => Ok(whole),
            Err(StreamDecodeError::Decode(e)) => Err(e),
            Err(StreamDecodeError::Stop(never)) => match never {},
        }
    })
}

/// The answer for the sound `read` puts into the list it is given. `read` says `Ok(true)`
/// when it came to the end of a file with nothing wrong in it, and `Ok(false)` when a part
/// of the file could not be read and the list holds the rest. A panic in `read` counts as
/// a part that could not be read.
fn sound_from(
    limits: &Limits,
    read: impl FnOnce(&mut Vec<f32>) -> Result<bool, DecodeError>,
) -> Result<Decoded, DecodeError> {
    let mut samples = Vec::new();
    // The sound read before a panic is in `samples` and is whole samples, so it is kept
    // like the sound before any other broken stretch.
    let read = panic::catch_unwind(AssertUnwindSafe(|| read(&mut samples)));
    let whole = match read {
        Ok(read) => read?,
        Err(_) => false,
    };
    let seconds = samples.len() as f64 / f64::from(REFERENCE_RATE);
    if seconds > limits.max_seconds {
        return Err(DecodeError::TooLong);
    }
    if seconds < limits.min_seconds {
        return Err(if whole {
            DecodeError::TooShort
        } else {
            DecodeError::Unreadable
        });
    }
    // The room set aside for what the header said, and for growth, is given back: the
    // answer is kept while others are read (Task RW2).
    samples.shrink_to_fit();
    Ok(Decoded { samples, seconds })
}

/// Reads the sound of `source` into `sink`: finds what kind of file it is and which decoder
/// it needs, then leaves the rest to [`read_packets`], whose answer this gives.
fn read_all_into<E>(
    source: Box<dyn MediaSource>,
    extension: Option<&str>,
    limits: &Limits,
    sink: &mut impl BlockSink<E>,
) -> Result<bool, StreamDecodeError<E>> {
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| StreamDecodeError::Decode(DecodeError::Unreadable))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(StreamDecodeError::Decode(DecodeError::Unreadable))?;
    let track_id = track.id;
    let about = track
        .codec_params
        .as_ref()
        .and_then(|about| about.audio())
        .ok_or(StreamDecodeError::Decode(DecodeError::Unreadable))?;
    // An MP3 file says how long it is only in the tag some encoders write, which also gives the
    // silence they added. Without that the reader guesses the length from the first few pieces,
    // and a guess must neither turn a file away nor cut its sound short.
    let mp3 = about.codec == CODEC_ID_MP3;
    let guessed = mp3 && track.delay.is_none() && track.padding.is_none();
    let said_frames = track.num_frames.filter(|_| !guessed);
    // Where the sound an MP3 file's tag speaks of ends, the encoder's silence included. What
    // comes after is more sound (files joined end to end), not silence to be cut.
    let tag_end = said_frames
        .filter(|_| mp3)
        .and_then(|frames| frames.checked_add(track.padding.unwrap_or(0).into()))
        .and_then(|frames| Timestamp::try_from(frames).ok());
    // What the file says of itself, before any of its sound is read.
    if let Some(rate) = about.sample_rate {
        if !SOURCE_RATES.contains(&rate) {
            return Err(StreamDecodeError::Decode(DecodeError::Unreadable));
        }
        if said_frames.is_some_and(|frames| frames as f64 / f64::from(rate) > limits.max_seconds) {
            return Err(StreamDecodeError::Decode(DecodeError::TooLong));
        }
    }
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(about, &AudioDecoderOptions::default().gapless(!guessed))
        .map_err(|_| StreamDecodeError::Decode(DecodeError::Unreadable))?;
    read_packets(
        format.as_mut(),
        decoder.as_mut(),
        track_id,
        said_frames,
        tag_end,
        limits,
        sink,
    )
}

/// Takes the sound of one track of a file, piece by piece, from its reader through its
/// decoder into `sink`. `said_frames` is how many samples the file says the track has in
/// each channel; pieces that start at or after `tag_end` are taken whole, whatever the reader
/// would cut from their end. `Ok(true)` when the file was read to its end and nothing in it was wrong;
/// `Ok(false)` when a part of it could not be read, and `sink` holds the rest.
fn read_packets<E>(
    format: &mut dyn FormatReader,
    decoder: &mut dyn AudioDecoder,
    track_id: u32,
    said_frames: Option<u64>,
    tag_end: Option<Timestamp>,
    limits: &Limits,
    sink: &mut impl BlockSink<E>,
) -> Result<bool, StreamDecodeError<E>> {
    let mut mixer: Option<Mixer> = None;
    let mut interleaved = Vec::new();
    let (mut packets, mut bad, mut empty) = (0u64, 0u32, 0u32);
    // Scale the packet guard when decoding longer recordings (e.g. up to 3 h in C12).
    let packet_cap =
        ((limits.max_seconds / MAX_SECONDS).max(1.0) * MAX_PACKETS as f64).ceil() as u64;
    let whole = loop {
        packets += 1;
        if packets > packet_cap {
            break false;
        }
        let mut packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break true,
            Err(_) => break false,
        };
        if packet.track_id != track_id {
            continue;
        }
        if tag_end.is_some_and(|end| packet.pts >= end) {
            packet.trim_end = Duration::ZERO;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            // A piece that cannot be read: stepped over.
            Err(Error::DecodeError(_) | Error::IoError(_)) if bad < MAX_BAD_PACKETS => {
                bad += 1;
                continue;
            }
            Err(_) => break false,
        };
        if audio.frames() == 0 {
            empty += 1;
            if empty == MAX_EMPTY_PACKETS {
                break false;
            }
            continue;
        }
        empty = 0;
        let (rate, channels) = (audio.spec().rate(), audio.num_planes());
        let mixer = match &mut mixer {
            Some(mixer) => mixer,
            None => {
                let seconds = said_frames.map(|frames| frames as f64 / f64::from(rate));
                let m = Mixer::new(rate, channels, seconds, limits, sink)
                    .map_err(StreamDecodeError::Decode)?;
                mixer.insert(m)
            }
        };
        // A file that changes its rate or its channels part of the way: the first part.
        if rate != mixer.rate || channels != mixer.channels {
            break false;
        }
        audio.copy_to_vec_interleaved(&mut interleaved);
        mixer.take(&interleaved, sink)?;
        if mixer.seconds_taken() > limits.max_seconds {
            return Err(StreamDecodeError::Decode(DecodeError::TooLong));
        }
    };
    let taken = mixer.as_ref().map_or(0, |mixer| mixer.taken);
    if let Some(mixer) = mixer {
        mixer.finish(sink)?;
    }
    // A file that gives less sound than it says it has is broken, even when its reader
    // stepped over the broken part without a word.
    let all_there = said_frames.is_none_or(|said| taken >= said);
    Ok(whole && bad == 0 && all_there)
}

/// A sample as this crate gives it out: silence in place of what is not a number, and
/// nothing louder than full scale.
pub(crate) fn clean(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Adds `samples` to the end of `out`, each made [`clean`]. When `out` is full it grows by
/// [`GROWTH`]; with no memory left for that the file is given up.
fn append(out: &mut Vec<f32>, samples: &[f32]) -> Result<(), DecodeError> {
    if out.capacity() - out.len() < samples.len() {
        out.try_reserve_exact(samples.len().max(GROWTH))
            .map_err(|_| DecodeError::Unreadable)?;
    }
    out.extend(samples.iter().copied().map(clean));
    Ok(())
}

/// Brings a file's sound to one channel at [`REFERENCE_RATE`], a block at a time.
struct Mixer {
    /// The file's samples a second.
    rate: u32,
    /// The file's channels.
    channels: usize,
    /// Changes the rate. `None` when the file is at [`REFERENCE_RATE`] already.
    resampler: Option<Box<dyn Resampler<f32>>>,
    /// Sound in one channel at the file's rate that the resampler has not taken yet: less
    /// than one of its blocks and one piece of the file.
    waiting: Vec<f32>,
    /// One block out of the resampler.
    block: Vec<f32>,
    /// How many samples at the start of the resampler's output are still to be dropped. It
    /// gives everything back late by this many, with silence first.
    late: usize,
    /// How many samples of the file have been taken, in each channel.
    taken: u64,
    /// How many samples at [`REFERENCE_RATE`] have been delivered to the sink.
    emitted: u64,
}

impl Mixer {
    /// A mixer for sound of `rate` samples a second in `channels` channels. `seconds` is
    /// how long the file says it is: room for that much, and never for more than the limit,
    /// is set aside in `sink` at once, so that a buffer need not be moved as it grows.
    fn new<E>(
        rate: u32,
        channels: usize,
        seconds: Option<f64>,
        limits: &Limits,
        sink: &mut impl BlockSink<E>,
    ) -> Result<Self, DecodeError> {
        if !SOURCE_RATES.contains(&rate) || !(1..=MAX_CHANNELS).contains(&channels) {
            return Err(DecodeError::Unreadable);
        }
        let resampler = resampler(rate)?;
        let (block, late) = resampler.as_ref().map_or((0, 0), |resampler| {
            (resampler.output_frames_max(), resampler.output_delay())
        });
        if let Some(seconds) = seconds.filter(|seconds| seconds.is_finite()) {
            // A second more than the file says: some hold a little more than they say, and
            // the last block out of the resampler runs past the end before it is cut.
            let room = (seconds.min(limits.max_seconds) + 1.0) * f64::from(REFERENCE_RATE);
            // Not having the room now is no error: `append` asks again, for less.
            sink.reserve(room.ceil() as usize + block);
        }
        Ok(Self {
            rate,
            channels,
            resampler,
            waiting: Vec::new(),
            block: vec![0.0; block],
            late,
            taken: 0,
            emitted: 0,
        })
    }

    /// How much of the file's sound has been taken, in seconds.
    fn seconds_taken(&self) -> f64 {
        self.taken as f64 / f64::from(self.rate)
    }

    /// Takes sound from the file, `interleaved`: the first sample of every channel, then the
    /// second of every channel. What is ready at the new rate is delivered to `sink`.
    fn take<E>(
        &mut self,
        interleaved: &[f32],
        sink: &mut impl BlockSink<E>,
    ) -> Result<(), StreamDecodeError<E>> {
        let frames = interleaved.chunks_exact(self.channels);
        self.taken += frames.len() as u64;
        let mixed = frames
            .map(|frame| frame.iter().copied().map(clean).sum::<f32>() / self.channels as f32);
        if self.resampler.is_none() {
            let mixed: Vec<f32> = mixed.collect();
            sink.push(&mixed)?;
            self.emitted += mixed.len() as u64;
            return Ok(());
        }
        self.waiting.extend(mixed);
        self.resample(false, None, sink)
    }

    /// Gives the resampler every whole block that is waiting and sends what comes out to
    /// `sink`. With `last`, what is left over goes in too, as a block that ends in silence.
    /// When `cap` is set, emits at most `cap - self.emitted` samples.
    fn resample<E>(
        &mut self,
        last: bool,
        cap: Option<u64>,
        sink: &mut impl BlockSink<E>,
    ) -> Result<(), StreamDecodeError<E>> {
        let Some(resampler) = &mut self.resampler else {
            return Ok(());
        };
        let broken = |_| StreamDecodeError::Decode(DecodeError::Unreadable);
        let mut at = 0;
        loop {
            let wanted = resampler.input_frames_next();
            let ready = (self.waiting.len() - at).min(wanted);
            if ready < wanted && !last {
                break;
            }
            let input =
                InterleavedSlice::new(&self.waiting[at..at + ready], 1, ready).map_err(broken)?;
            let room = self.block.len();
            let mut output = InterleavedSlice::new_mut(&mut self.block, 1, room).map_err(broken)?;
            let partly = Indexing::new().partial_len(ready);
            let (_, made) = resampler
                .process_into_buffer(&input, &mut output, Some(&partly))
                .map_err(|_| StreamDecodeError::Decode(DecodeError::Unreadable))?;
            at += ready;
            let dropped = self.late.min(made);
            self.late -= dropped;
            let slice = &mut self.block[dropped..made];
            for s in slice.iter_mut() {
                *s = clean(*s);
            }
            let emit_len = match cap {
                Some(max_total) => {
                    let remain = max_total.saturating_sub(self.emitted);
                    slice
                        .len()
                        .min(usize::try_from(remain).unwrap_or(usize::MAX))
                }
                None => slice.len(),
            };
            if emit_len > 0 {
                sink.push(&slice[..emit_len])?;
                self.emitted += emit_len as u64;
            }
            if last {
                break;
            }
        }
        self.waiting.drain(..at);
        Ok(())
    }

    /// Delivers the end of the sound to `sink`: what is still waiting, and what the resampler
    /// still holds back, stopping cleanly at the exact output sample count.
    fn finish<E>(mut self, sink: &mut impl BlockSink<E>) -> Result<(), StreamDecodeError<E>> {
        if self.resampler.is_none() {
            return Ok(());
        }
        // How long the sound is at the new rate, to the nearest sample.
        let rate = u128::from(self.rate);
        let wanted = (u128::from(self.taken) * u128::from(REFERENCE_RATE) + rate / 2) / rate;
        let wanted = u64::try_from(wanted)
            .map_err(|_| StreamDecodeError::Decode(DecodeError::Unreadable))?;
        while self.emitted < wanted {
            let before = (self.late, self.emitted);
            self.resample(true, Some(wanted), sink)?;
            if (self.late, self.emitted) == before {
                return Err(StreamDecodeError::Decode(DecodeError::Unreadable));
            }
        }
        Ok(())
    }
}

/// What changes sound of `rate` samples a second to [`REFERENCE_RATE`], a block at a time.
/// `None` for sound that is at that rate already.
///
/// There are two ways, and the rate decides. The FFT resampler is exact and fast, but its
/// blocks must be a whole number of samples at both rates. For the usual rates such a
/// stretch is short: 147 samples at 44.1 kHz are 80 at 24 kHz. For a rate that shares little
/// with 24,000 it is long: a whole second at 22,051 Hz. So where two of the shortest such
/// stretches are longer than [`RESAMPLE_BLOCK`], sinc interpolation is used instead, which
/// needs no such block. Either way the blocks are small whatever rate a file claims: under
/// 4,096 samples in, and what goes with them at the new rate out, which from the lowest
/// rate a file may have is six times as many.
fn resampler(rate: u32) -> Result<Option<Box<dyn Resampler<f32>>>, DecodeError> {
    if rate == REFERENCE_RATE {
        return Ok(None);
    }
    // The shortest stretch of the sound that is a whole number of samples at both rates.
    let shared = (rate / common_factor(rate, REFERENCE_RATE)) as usize;
    let resampler: Box<dyn Resampler<f32>> = if 2 * shared <= RESAMPLE_BLOCK {
        // Blocks of one size in and one size out: as few pairs of those stretches as make
        // up `RESAMPLE_BLOCK` samples. Pairs, because the resampler gives the sound back
        // half a block late, and half of a block of an odd size, at either rate, is not a
        // whole number of samples: the sound would come back a little out of its place.
        let block = 2 * shared * RESAMPLE_BLOCK.div_ceil(2 * shared);
        let fft = Fft::<f32>::new(
            rate as usize,
            REFERENCE_RATE as usize,
            block,
            1,
            FixedSync::Both,
        );
        Box::new(fft.map_err(|_| DecodeError::Unreadable)?)
    } else {
        let ratio = f64::from(REFERENCE_RATE) / f64::from(rate);
        // The filter is as long at the lower rate whichever way the change goes, so that
        // it is as sharp, and takes out what the new rate cannot hold.
        let taps = (SINC_TAPS as f64 / ratio.min(1.0)).ceil() as usize;
        let filter = SincInterpolationParameters::new(taps, WindowFunction::BlackmanHarris2)
            .oversampling_factor(SINC_STEPS)
            .interpolation(SincInterpolationType::Linear);
        let sinc =
            Async::<f32>::new_sinc(ratio, 1.0, &filter, RESAMPLE_BLOCK, 1, FixedAsync::Input);
        Box::new(sinc.map_err(|_| DecodeError::Unreadable)?)
    };
    Ok(Some(resampler))
}

/// The largest number that divides both `a` and `b`, neither of which is zero.
fn common_factor(a: u32, b: u32) -> u32 {
    let (mut a, mut b) = (a, b);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Read, Seek, SeekFrom};
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    // ---- Fixtures -----------------------------------------------------------------------------

    // One and a half seconds of a 440 Hz tone at an eighth of full scale, made once with
    // ffmpeg 6.1.1 (`-f lavfi -i sine=frequency=440:duration=1.5`), each with a title tag.

    /// MPEG-2 Layer III, 22.05 kHz, one channel, 16 kbit/s, behind an ID3v2 tag
    /// (`-ar 22050 -ac 1 -c:a libmp3lame -b:a 16k`).
    const MP3: &[u8] = include_bytes!("../tests/fixtures/tone.mp3");
    /// FLAC, 11.025 kHz, two channels, 16-bit (`-ar 11025 -ac 2 -c:a flac -sample_fmt s16
    /// -compression_level 8`), its 8 KB padding block taken out afterwards. ffmpeg puts one
    /// channel into two at 0.7071 of its height, so this tone is that much lower.
    const FLAC: &[u8] = include_bytes!("../tests/fixtures/tone.flac");
    /// Ogg Vorbis, 16 kHz, one channel (`-ar 16000 -ac 1 -c:a libvorbis -q:a 0`).
    const OGG: &[u8] = include_bytes!("../tests/fixtures/tone.ogg");

    /// The tone of the three files above: its pitch, its length and its height.
    const FIXTURE_HZ: f64 = 440.0;
    const FIXTURE_SECONDS: f64 = 1.5;
    const FIXTURE_AMPLITUDE: f64 = 0.125;
    /// The height of the tone in the FLAC file.
    const FLAC_AMPLITUDE: f64 = FIXTURE_AMPLITUDE * std::f64::consts::FRAC_1_SQRT_2;

    // ---- Made-up sound ------------------------------------------------------------------------

    /// The rate of every sound that comes back.
    const RATE: u32 = REFERENCE_RATE;

    /// How many samples this many seconds are when they come back.
    fn at_rate(seconds: f64) -> usize {
        (seconds * f64::from(RATE)).round() as usize
    }

    /// A tone in `channels` channels, the same in each, as one list: the first sample of
    /// every channel, then the second of every channel.
    fn tone(rate: u32, channels: u16, seconds: f64, hz: f64, amplitude: f32) -> Vec<f32> {
        let frames = (f64::from(rate) * seconds).round() as usize;
        let mut out = Vec::with_capacity(frames * usize::from(channels));
        for n in 0..frames {
            let angle = std::f64::consts::TAU * hz * n as f64 / f64::from(rate);
            for _ in 0..channels {
                out.push(amplitude * angle.sin() as f32);
            }
        }
        out
    }

    /// How a WAV file holds one sample.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Depth {
        /// 8-bit, where silence is 128.
        U8,
        I16,
        I24,
        /// 32-bit floating point.
        F32,
    }

    impl Depth {
        fn bits(self) -> u16 {
            match self {
                Self::U8 => 8,
                Self::I16 => 16,
                Self::I24 => 24,
                Self::F32 => 32,
            }
        }
    }

    /// Samples as the bytes of a WAV file's sound.
    fn encode(samples: &[f32], depth: Depth) -> Vec<u8> {
        let mut out = Vec::with_capacity(samples.len() * usize::from(depth.bits() / 8));
        for sample in samples {
            match depth {
                Depth::U8 => out.push((f64::from(*sample) * 127.0 + 128.0).round() as u8),
                Depth::I16 => {
                    let value = (f64::from(*sample) * 32_767.0).round() as i16;
                    out.extend_from_slice(&value.to_le_bytes());
                }
                Depth::I24 => {
                    let value = (f64::from(*sample) * 8_388_607.0).round() as i32;
                    out.extend_from_slice(&value.to_le_bytes()[..3]);
                }
                Depth::F32 => out.extend_from_slice(&sample.to_le_bytes()),
            }
        }
        out
    }

    /// A WAV file whose `data` chunk says it holds `claimed` bytes, whatever it holds.
    fn wav_claiming(depth: Depth, channels: u16, rate: u32, data: &[u8], claimed: u32) -> Vec<u8> {
        let block = channels.wrapping_mul(depth.bits() / 8);
        let mut format = Vec::new();
        // The format tag: 1 is PCM, 3 is floating point.
        format.extend_from_slice(&(if depth == Depth::F32 { 3u16 } else { 1 }).to_le_bytes());
        format.extend_from_slice(&channels.to_le_bytes());
        format.extend_from_slice(&rate.to_le_bytes());
        format.extend_from_slice(&rate.wrapping_mul(u32::from(block)).to_le_bytes());
        format.extend_from_slice(&block.to_le_bytes());
        format.extend_from_slice(&depth.bits().to_le_bytes());
        if depth == Depth::F32 {
            // No extra bytes after the format.
            format.extend_from_slice(&0u16.to_le_bytes());
        }
        let mut out = b"RIFF".to_vec();
        // The size of the whole file goes with the size of its sound, as a writer keeps
        // them: both are the highest number when the length was not known.
        let riff = (4 + 8 + format.len() as u32 + 8).saturating_add(claimed);
        out.extend_from_slice(&riff.to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&(format.len() as u32).to_le_bytes());
        out.extend_from_slice(&format);
        out.extend_from_slice(b"data");
        out.extend_from_slice(&claimed.to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    /// A WAV file of `samples`.
    fn wav(depth: Depth, channels: u16, rate: u32, samples: &[f32]) -> Vec<u8> {
        let data = encode(samples, depth);
        wav_claiming(depth, channels, rate, &data, data.len() as u32)
    }

    /// A 16-bit WAV file of a 440 Hz tone at half of full scale.
    fn tone_wav(rate: u32, channels: u16, seconds: f64) -> Vec<u8> {
        wav(
            Depth::I16,
            channels,
            rate,
            &tone(rate, channels, seconds, 440.0, 0.5),
        )
    }

    // ---- Reading ------------------------------------------------------------------------------

    /// The sound of `bytes`, read from memory with the real limits.
    fn from_bytes(bytes: &[u8]) -> Result<Decoded, DecodeError> {
        decode_source(Box::new(Cursor::new(bytes.to_vec())), None, &LIMITS)
    }

    /// `bytes` as a file called `name` in a folder of its own, which lives as long as the
    /// first value does.
    fn on_disk(name: &str, bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        (folder, path)
    }

    // ---- Measuring ----------------------------------------------------------------------------

    /// The square of how much of `hz` is in `samples` (the Goertzel sum): for a pure tone of
    /// height `a` over `n` samples it is `(a * n / 2)` squared.
    fn power_at(samples: &[f32], hz: f64) -> f64 {
        let turn = 2.0 * (std::f64::consts::TAU * hz / f64::from(REFERENCE_RATE)).cos();
        let (mut one, mut two) = (0.0f64, 0.0f64);
        for sample in samples {
            let next = f64::from(*sample) + turn * one - two;
            two = one;
            one = next;
        }
        one * one + two * two - turn * one * two
    }

    /// The share of the sound's energy that is a tone of `hz`: 1.0 for that tone alone.
    fn share_at(samples: &[f32], hz: f64) -> f64 {
        let energy: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
        2.0 * power_at(samples, hz) / (samples.len() as f64 * energy)
    }

    /// The whole number of hertz between `low` and `high` that `samples` hold most of.
    fn strongest(samples: &[f32], low: u32, high: u32) -> f64 {
        (low..=high)
            .map(f64::from)
            .max_by(|a, b| power_at(samples, *a).total_cmp(&power_at(samples, *b)))
            .unwrap()
    }

    fn rms(samples: &[f32]) -> f64 {
        let energy: f64 = samples.iter().map(|s| f64::from(*s).powi(2)).sum();
        (energy / samples.len() as f64).sqrt()
    }

    /// The root mean square of a tone of this height.
    fn tone_rms(amplitude: f64) -> f64 {
        amplitude / std::f64::consts::SQRT_2
    }

    /// Checks that `sound` is a 440 Hz tone of this length and height and next to nothing
    /// else.
    #[track_caller]
    fn assert_is_the_tone(sound: &Decoded, seconds: f64, amplitude: f64, what: &str) {
        let samples = &sound.samples;
        assert_eq!(
            sound.seconds,
            samples.len() as f64 / f64::from(REFERENCE_RATE),
            "{what}"
        );
        // Within two thousandths of a second.
        let wanted = seconds * f64::from(REFERENCE_RATE);
        assert!(
            (samples.len() as f64 - wanted).abs() <= at_rate(0.002) as f64,
            "{what}: {} samples, not {wanted}",
            samples.len()
        );
        assert_eq!(strongest(samples, 420, 460), 440.0, "{what}");
        assert!(share_at(samples, 440.0) > 0.99, "{what}");
        let height = rms(samples) / tone_rms(amplitude);
        assert!((0.97..=1.03).contains(&height), "{what}: {height}");
        assert!(samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }

    // ---- WAV ----------------------------------------------------------------------------------

    #[test]
    fn a_wav_file_at_the_reference_rate_comes_back_sample_for_sample() {
        let original = tone(RATE, 1, 1.5, 440.0, 0.5);
        let (_folder, path) = on_disk("mine.wav", &wav(Depth::I16, 1, RATE, &original));
        let sound = decode_file(&path).unwrap();
        assert_eq!(sound.samples.len(), at_rate(1.5));
        assert_eq!(sound.seconds, 1.5);
        for (got, wanted) in sound.samples.iter().zip(&original) {
            // One step of a 16-bit sample, and the two ways of scaling it.
            assert!((got - wanted).abs() <= 1.0 / 16_384.0, "{got} {wanted}");
        }
    }

    #[test]
    fn stereo_at_44_1_khz_becomes_one_channel_at_24_khz_with_the_same_tone() {
        let (_folder, path) = on_disk("mine.wav", &tone_wav(44_100, 2, 2.0));
        let sound = decode_file(&path).unwrap();
        // Two seconds are 88,200 samples at 44.1 kHz and 48,000 at 24 kHz: within a
        // thousandth of a second.
        assert!(
            sound.samples.len().abs_diff(at_rate(2.0)) <= at_rate(0.001),
            "{}",
            sound.samples.len()
        );
        assert_eq!(sound.seconds, sound.samples.len() as f64 / f64::from(RATE));
        assert_eq!(strongest(&sound.samples, 400, 480), 440.0);
        assert!(share_at(&sound.samples, 440.0) > 0.999);
        // The tone is where it was: no sample is further from it than moving the sound by
        // half a sample would put it.
        assert_is_in_place(&sound, 0.5, "44.1 kHz");
    }

    /// Checks that a 440 Hz tone at half of full scale, which started with the file, is
    /// where it was: no sample is further from it than moving the sound by `samples`
    /// samples would put it. The first and the last twentieth of a second, where the sound
    /// starts and stops at once, are left out.
    #[track_caller]
    fn assert_is_in_place(sound: &Decoded, samples: f64, what: &str) {
        let turn = std::f64::consts::TAU * 440.0 / f64::from(RATE);
        // The most a sample of this tone changes when the sound moves by one sample.
        let a_sample = 0.5 * turn;
        let middle = at_rate(0.05)..sound.samples.len() - at_rate(0.05);
        for (n, got) in sound.samples.iter().enumerate() {
            let wanted = 0.5 * (turn * n as f64).sin();
            let off = (f64::from(*got) - wanted).abs();
            assert!(
                !middle.contains(&n) || off < a_sample * samples,
                "{what}, sample {n}: {got} {wanted}"
            );
        }
    }

    #[test]
    fn sound_too_high_for_the_new_rate_is_taken_out_not_folded_down() {
        // A file at twice the rate, with a tone the new rate cannot hold (15 kHz, where
        // 12 kHz is the most). Only thinned out, it would come back as a lower tone (9 kHz).
        let high = tone(2 * RATE, 1, 1.5, 0.625 * f64::from(RATE), 0.5);
        let sound = from_bytes(&wav(Depth::I16, 1, 2 * RATE, &high)).unwrap();
        assert_eq!(sound.samples.len(), at_rate(1.5));
        assert!(rms(&sound.samples) < 0.005, "{}", rms(&sound.samples));
        // And from the usual rate of a music file.
        let high = tone(44_100, 1, 1.5, 15_000.0, 0.5);
        let sound = from_bytes(&wav(Depth::I16, 1, 44_100, &high)).unwrap();
        if RATE <= 24_000 {
            assert!(rms(&sound.samples) < 0.005, "{}", rms(&sound.samples));
        }
    }

    /// The most samples of a file the rate change takes at a time, whatever the file's rate
    /// is, and the most it gives at a time: what goes with that many at the lowest rate a
    /// file may have, which is six times as many at 24 kHz.
    const MOST_IN: usize = 2 * RESAMPLE_BLOCK;
    const MOST_OUT: usize = MOST_IN * RATE as usize / *SOURCE_RATES.start() as usize;

    /// The size of the blocks the rate change works in for a file of this rate: how many
    /// samples it takes at a time and how many it gives. Nothing for a file whose rate
    /// needs no change.
    fn blocks_at(rate: u32) -> (usize, usize) {
        let mut buf = Vec::new();
        let mut sink = VecSink(&mut buf);
        let mixer = Mixer::new(rate, 1, None, &LIMITS, &mut sink).unwrap();
        mixer.resampler.as_ref().map_or((0, 0), |resampler| {
            (resampler.input_frames_max(), resampler.output_frames_max())
        })
    }

    #[test]
    fn a_rate_that_shares_no_factor_with_the_new_rate_is_changed_in_small_blocks_too() {
        // A header may claim any rate. These three share no factor with 24,000, so no short
        // stretch of the file is a whole number of samples at both rates: the shortest is a
        // whole second.
        for rate in [4_001, 22_051, 383_999] {
            let (taken, given) = blocks_at(rate);
            assert!(taken <= MOST_IN, "{rate} Hz: {taken} samples at a time");
            assert!(given <= MOST_OUT, "{rate} Hz: {given} samples at a time");
            let sound = from_bytes(&tone_wav(rate, 1, 1.0)).unwrap();
            assert_is_the_tone(&sound, 1.0, 0.5, &format!("{rate} Hz"));
            // It is in its place to within two samples: the resampler for such rates does
            // not say more exactly than that how late it gives the sound back.
            assert_is_in_place(&sound, 2.0, &format!("{rate} Hz"));
        }
        // Sound too high for the new rate is taken out at such a rate as well.
        let high = tone(96_001, 1, 1.0, 0.625 * f64::from(RATE), 0.5);
        let sound = from_bytes(&wav(Depth::I16, 1, 96_001, &high)).unwrap();
        assert_eq!(sound.samples.len(), at_rate(1.0));
        assert!(rms(&sound.samples) < 0.005, "{}", rms(&sound.samples));
    }

    #[test]
    fn sound_stays_in_its_place_at_a_rate_whose_blocks_could_be_an_odd_size() {
        // The first two rates whose shortest stretch that is whole at both rates is an odd
        // number of samples, and of which an odd number make up a block: at 24 kHz they are
        // 4,004 Hz, with three stretches of 1,001 samples, and 4,008 Hz, with thirteen of
        // 167. The middle of such a block is no sample, and the sound came back half a
        // sample of the file late: three samples at the new rate.
        let odd: Vec<u32> = SOURCE_RATES
            .filter(|rate| {
                let shared = (rate / common_factor(*rate, RATE)) as usize;
                let odd_stretch = shared % 2 == 1 && 2 * shared <= RESAMPLE_BLOCK;
                odd_stretch && RESAMPLE_BLOCK.div_ceil(shared) % 2 == 1
            })
            .take(2)
            .collect();
        assert_eq!(odd.len(), 2);
        if RATE == 24_000 {
            assert_eq!(odd, [4_004, 4_008]);
        }
        for rate in odd {
            let sound = from_bytes(&tone_wav(rate, 1, 1.5)).unwrap();
            assert_is_the_tone(&sound, 1.5, 0.5, &format!("{rate} Hz"));
            assert_is_in_place(&sound, 0.5, &format!("{rate} Hz"));
        }
    }

    #[test]
    fn the_rate_change_works_in_small_blocks_at_every_kind_of_rate() {
        // The lowest and the highest rate a file may have.
        let ends = [4_000, 384_000];
        let usual = [
            8_000, 11_025, 12_000, 16_000, 22_050, 32_000, 44_100, 48_000, 88_200, 96_000, 176_400,
            192_000,
        ];
        // Rates of old machines and of film, and rates one off a usual one.
        let unusual = [
            11_127, 22_254, 37_800, 44_056, 47_952, 50_000, 44_101, 96_001, 191_999,
        ];
        // The two rates with the largest blocks of all. At 6,138 Hz the shortest stretch
        // that is whole at both rates is 1,023 samples, just under half of what is asked
        // for, so four of them are taken: 4,092 samples. At 4,084 Hz the blocks are 4,084
        // samples, which are 24,000 at the new rate.
        let largest = [6_138, 4_084];
        // Two just past those, where the other way of changing the rate takes over.
        let past = [4_094, 4_098];
        for rate in [&ends[..], &usual, &unusual, &largest, &past].concat() {
            let (taken, given) = blocks_at(rate);
            assert!(taken <= MOST_IN, "{rate} Hz: {taken} samples at a time");
            assert!(given <= MOST_OUT, "{rate} Hz: {given} samples at a time");
        }
        if RATE == 24_000 {
            assert_eq!(blocks_at(6_138), (4_092, 16_000));
            assert_eq!(blocks_at(4_084), (4_084, 24_000));
            assert_eq!(blocks_at(44_100), (2_058, 1_120));
        }
    }

    #[test]
    fn the_channels_are_averaged_into_one() {
        // A tone on the left and silence on the right: half the height.
        let mut samples = tone(RATE, 2, 1.5, 440.0, 0.5);
        samples.iter_mut().skip(1).step_by(2).for_each(|s| *s = 0.0);
        let sound = from_bytes(&wav(Depth::I16, 2, RATE, &samples)).unwrap();
        assert_is_the_tone(&sound, 1.5, 0.25, "left only");

        // The same tone upside down on the right: nothing is left.
        let mut samples = tone(RATE, 2, 1.5, 440.0, 0.5);
        samples.iter_mut().skip(1).step_by(2).for_each(|s| *s = -*s);
        let sound = from_bytes(&wav(Depth::I16, 2, RATE, &samples)).unwrap();
        assert!(rms(&sound.samples) < 1e-4);

        // Six channels, as a film's sound has.
        let sound = from_bytes(&tone_wav(48_000, 6, 1.5)).unwrap();
        assert_is_the_tone(&sound, 1.5, 0.5, "six channels");
    }

    /// Reads a WAV file of the 440 Hz tone and checks what comes back.
    #[track_caller]
    fn assert_reads_a_wav_file(depth: Depth, channels: u16, rate: u32) {
        let samples = tone(rate, channels, 1.2, 440.0, 0.5);
        let what = format!("{depth:?}, {channels} channels, {rate} Hz");
        let sound = from_bytes(&wav(depth, channels, rate, &samples))
            .unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_is_the_tone(&sound, 1.2, 0.5, &what);
        assert_is_in_place(&sound, 0.5, &what);
    }

    #[test]
    fn a_wav_file_at_every_usual_rate_is_read() {
        for rate in [
            8_000, 11_025, 12_000, 16_000, 22_050, 24_000, 32_000, 44_100, 48_000, 88_200, 96_000,
        ] {
            assert_reads_a_wav_file(Depth::I16, 1, rate);
            assert_reads_a_wav_file(Depth::I16, 2, rate);
        }
    }

    #[test]
    fn a_wav_file_of_every_sample_size_is_read() {
        // How a sample is held and what the rate is do not touch each other, so each size
        // is read at the lowest rate, the usual one and the highest.
        for depth in [Depth::U8, Depth::I16, Depth::I24, Depth::F32] {
            for rate in [8_000, 44_100, 96_000] {
                assert_reads_a_wav_file(depth, 1, rate);
                assert_reads_a_wav_file(depth, 2, rate);
            }
        }
    }

    #[test]
    fn a_wav_file_that_does_not_say_how_long_it_is_is_read_to_its_end() {
        // What a program writes when it cannot go back to fill the size in.
        let data = encode(&tone(16_000, 1, 2.0, 440.0, 0.5), Depth::I16);
        let file = wav_claiming(Depth::I16, 1, 16_000, &data, u32::MAX);
        assert_is_the_tone(&from_bytes(&file).unwrap(), 2.0, 0.5, "no length");
    }

    // ---- MP3, FLAC and Ogg Vorbis -------------------------------------------------------------

    /// Checks one of the three fixture files. `slack` is how far from one and a half seconds
    /// the sound may be: a file may hold a little silence its encoder added.
    #[track_caller]
    fn assert_is_the_fixture_tone(name: &str, bytes: &[u8], slack: f64) {
        let amplitude = if bytes == FLAC {
            FLAC_AMPLITUDE
        } else {
            FIXTURE_AMPLITUDE
        };
        let (_folder, path) = on_disk(name, bytes);
        let sound = decode_file(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(
            (sound.seconds - FIXTURE_SECONDS).abs() <= slack,
            "{name}: {} seconds",
            sound.seconds
        );
        assert_eq!(sound.seconds, sound.samples.len() as f64 / f64::from(RATE));
        assert_eq!(strongest(&sound.samples, 400, 480), FIXTURE_HZ, "{name}");
        assert!(
            share_at(&sound.samples, FIXTURE_HZ) > 0.9,
            "{name}: {}",
            share_at(&sound.samples, FIXTURE_HZ)
        );
        let height = rms(&sound.samples) / tone_rms(amplitude);
        assert!((0.9..=1.1).contains(&height), "{name}: {height}");
        assert!(
            sound
                .samples
                .iter()
                .all(|s| s.is_finite() && s.abs() <= 1.0)
        );
    }

    #[test]
    fn an_mp3_file_is_read() {
        assert_is_the_fixture_tone("mine.mp3", MP3, 0.01);
    }

    /// An MP3 file of nothing but silence with no tag to say how long it is: for each
    /// `(count, kbit)`, that many pieces of 576 samples at 22.05 kHz in one channel, held in
    /// 8 or in 160 kbit/s.
    fn untagged_mp3(runs: &[(usize, u32)]) -> Vec<u8> {
        let mut file = Vec::new();
        for &(count, kbit) in runs {
            let index: u8 = match kbit {
                8 => 1,
                160 => 14,
                other => panic!("{other} kbit/s"),
            };
            let mut piece = vec![0xFF, 0xF3, index << 4, 0xC0];
            piece.resize((72 * kbit as usize * 1000) / 22_050, 0);
            file.extend(piece.repeat(count));
        }
        file
    }

    /// How long that many pieces of [`untagged_mp3`] are, in seconds.
    fn pieces_seconds(count: usize) -> f64 {
        count as f64 * 576.0 / 22_050.0
    }

    #[test]
    fn two_mp3_files_joined_end_to_end_are_both_read() {
        // The tag at the start speaks of the first one only.
        let joined = [MP3, MP3].concat();
        let sound = from_bytes(&joined).unwrap();
        assert!(
            (3.0..3.1).contains(&sound.seconds),
            "{} seconds",
            sound.seconds
        );
        // The end of the second one is the tone, not silence.
        let end = &sound.samples[sound.samples.len() - at_rate(1.0)..];
        assert_eq!(strongest(end, 420, 460), 440.0);
        assert!(rms(end) > 0.9 * tone_rms(FIXTURE_AMPLITUDE));
    }

    #[test]
    fn an_mp3_file_that_starts_with_large_pieces_is_read_to_its_end() {
        // Taken for the size of all of them, the first pieces make this half a second.
        let file = untagged_mp3(&[(20, 160), (100, 8)]);
        let sound = from_bytes(&file).unwrap();
        assert!(
            (sound.seconds - pieces_seconds(120)).abs() < 0.001,
            "{} seconds",
            sound.seconds
        );
    }

    #[test]
    fn an_mp3_file_that_starts_with_small_pieces_is_not_taken_for_a_long_one() {
        // Taken for the size of all of them, the first pieces make this eleven seconds.
        let file = untagged_mp3(&[(20, 8), (20, 160)]);
        let sound = decode_bytes(file.clone(), MAX_FILE_BYTES, 5.0).unwrap();
        assert!((sound.seconds - pieces_seconds(40)).abs() < 0.001);
        // One that is over the limit is still turned away.
        assert_eq!(
            decode_bytes(file, MAX_FILE_BYTES, 0.9),
            Err(DecodeError::TooLong)
        );
    }

    #[test]
    fn a_flac_file_is_read() {
        assert_is_the_fixture_tone("mine.flac", FLAC, 0.01);
    }

    #[test]
    fn an_ogg_vorbis_file_is_read() {
        assert_is_the_fixture_tone("mine.ogg", OGG, 0.01);
    }

    /// What an M4A file is made of: the box that says what kind of MP4 file it is, and the
    /// box that holds its sound, here bytes that mean nothing.
    fn m4a_shaped() -> Vec<u8> {
        let sound: Vec<u8> = (0..4_000u32)
            .map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let mut file = 32u32.to_be_bytes().to_vec();
        file.extend_from_slice(b"ftypM4A \0\0\x02\0M4A mp42isom\0\0\0\0");
        file.extend_from_slice(&(8 + sound.len() as u32).to_be_bytes());
        file.extend_from_slice(b"mdat");
        file.extend_from_slice(&sound);
        file
    }

    #[test]
    fn an_m4a_file_is_unreadable_while_aac_is_turned_off() {
        use symphonia::core::codecs::audio::well_known::{
            CODEC_ID_AAC, CODEC_ID_FLAC, CODEC_ID_MP3, CODEC_ID_PCM_S16LE, CODEC_ID_VORBIS,
        };
        // AAC is not a codec that is free to use, so whether to carry a decoder for it is
        // the owner's to decide. Until then there is none, and an M4A file is one more file
        // that is not sound this app reads.
        let (_folder, path) = on_disk("mine.m4a", &m4a_shaped());
        assert_eq!(decode_file(&path), Err(DecodeError::Unreadable));
        let decoders = symphonia::default::get_codecs();
        assert!(decoders.get_audio_decoder(CODEC_ID_AAC).is_none());
        // The four kinds that are read each have theirs.
        for kind in [
            CODEC_ID_MP3,
            CODEC_ID_FLAC,
            CODEC_ID_VORBIS,
            CODEC_ID_PCM_S16LE,
        ] {
            assert!(decoders.get_audio_decoder(kind).is_some(), "{kind}");
        }
    }

    #[test]
    fn the_name_of_a_file_does_not_decide_how_it_is_read() {
        // A wrong ending, and no ending.
        assert_is_the_fixture_tone("mine.wav", MP3, 0.01);
        assert_is_the_fixture_tone("mine", FLAC, 0.01);
        assert_is_the_fixture_tone("mine.mp3", OGG, 0.01);
    }

    #[test]
    fn an_mp3_file_behind_a_large_tag_is_read() {
        // An ID3v2 tag of 2 MB, as a file with a cover picture has: the ten-byte header (the
        // size is four bytes of seven bits) and one padding of zeros.
        let size: u32 = 2 * 1024 * 1024;
        let mut file = b"ID3\x04\x00\x00".to_vec();
        file.extend((0..4).rev().map(|n| ((size >> (7 * n)) & 0x7F) as u8));
        file.resize(10 + size as usize, 0);
        // The fixture's sound, without its own small tag.
        let own_tag = 10
            + MP3[6..10]
                .iter()
                .fold(0usize, |sum, b| (sum << 7) | usize::from(*b));
        assert_eq!(&MP3[..3], b"ID3");
        file.extend_from_slice(&MP3[own_tag..]);
        assert_is_the_fixture_tone("mine.mp3", &file, 0.01);
    }

    // ---- The limits ---------------------------------------------------------------------------

    #[test]
    fn the_limits_are_500_mb_and_30_minutes_and_one_second() {
        assert_eq!(MAX_FILE_BYTES, 524_288_000);
        assert_eq!(MAX_SECONDS, 1_800.0);
        assert_eq!(MIN_SECONDS, 1.0);
        assert_eq!(REFERENCE_RATE, 24_000);
        assert_eq!(LIMITS.max_bytes, MAX_FILE_BYTES);
        assert_eq!(LIMITS.max_seconds, MAX_SECONDS);
    }

    #[test]
    fn a_file_over_500_mb_is_too_big_and_is_not_read() {
        // A real WAV header and nothing behind it but the size: the file has holes, so it
        // takes next to no room on disk.
        let (_folder, path) = on_disk("mine.wav", &tone_wav(RATE, 1, 2.0));
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(MAX_FILE_BYTES + 1).unwrap();
        drop(file);
        assert_eq!(decode_file(&path), Err(DecodeError::TooBig));
    }

    #[test]
    fn a_file_of_exactly_the_size_limit_is_read() {
        let limits = Limits {
            max_bytes: tone_wav(RATE, 1, 2.0).len() as u64,
            max_seconds: MAX_SECONDS,
            min_seconds: MIN_SECONDS,
        };
        let (_folder, path) = on_disk("mine.wav", &tone_wav(RATE, 1, 2.0));
        assert_eq!(
            decode_file_within(&path, &limits).unwrap().samples.len(),
            at_rate(2.0)
        );
        let smaller = Limits {
            max_bytes: limits.max_bytes - 1,
            ..limits
        };
        assert_eq!(
            decode_file_within(&path, &smaller),
            Err(DecodeError::TooBig)
        );
    }

    #[test]
    fn less_than_one_second_is_too_short() {
        assert_eq!(
            from_bytes(&tone_wav(RATE, 1, 0.99)),
            Err(DecodeError::TooShort)
        );
        assert_eq!(
            from_bytes(&tone_wav(44_100, 2, 0.5)),
            Err(DecodeError::TooShort)
        );
        // A WAV file with no sound in it at all.
        assert_eq!(
            from_bytes(&tone_wav(RATE, 1, 0.0)),
            Err(DecodeError::TooShort)
        );
        assert_eq!(from_bytes(&tone_wav(RATE, 1, 1.0)).unwrap().seconds, 1.0);
    }

    #[test]
    fn a_file_that_says_it_is_longer_than_30_minutes_is_too_long_before_it_is_read() {
        // Two hours by its header (8 kHz, 8-bit, one channel), two seconds in truth.
        let data = encode(&tone(8_000, 1, 2.0, 440.0, 0.5), Depth::U8);
        let file = wav_claiming(Depth::U8, 1, 8_000, &data, 2 * 3_600 * 8_000);
        let read_to = Arc::new(AtomicU64::new(0));
        let source = Watched {
            inner: Cursor::new(file),
            read_to: read_to.clone(),
            endless: false,
        };
        assert_eq!(
            decode_source(Box::new(source), None, &LIMITS),
            Err(DecodeError::TooLong)
        );
        // 30 minutes and one sample is too long; 30 minutes is not said to be.
        let claim = |frames: u32| wav_claiming(Depth::U8, 1, 8_000, &data, frames);
        assert_eq!(
            from_bytes(&claim(1_800 * 8_000 + 1)),
            Err(DecodeError::TooLong)
        );
        assert!(from_bytes(&claim(1_800 * 8_000)).is_ok());
    }

    /// 0.3.0 (Task RW2, R2-27): a file whose header says far more than it holds (29 minutes
    /// said, two seconds there, as a download cut short) gives sound that holds no more room
    /// than its two seconds: what was set aside for the 29 minutes is given back.
    #[test]
    fn a_file_that_holds_less_than_it_says_keeps_no_room_for_the_rest() {
        let data = encode(&tone(RATE, 1, 2.0, 440.0, 0.5), Depth::I16);
        let file = wav_claiming(Depth::I16, 1, RATE, &data, 1_740 * RATE * 2);
        let sound = from_bytes(&file).unwrap();
        assert_eq!(sound.seconds, 2.0);
        let spare = sound.samples.capacity() - sound.samples.len();
        assert!(
            spare <= REFERENCE_RATE as usize,
            "room for {spare} more samples is kept"
        );
    }

    /// A source that notes how far into it anything was read, and that can go on for ever:
    /// with `endless`, the same bytes come again and again after its end.
    struct Watched {
        inner: Cursor<Vec<u8>>,
        read_to: Arc<AtomicU64>,
        endless: bool,
    }

    impl Read for Watched {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let mut count = self.inner.read(buffer)?;
            if count == 0 && self.endless && !buffer.is_empty() {
                // Back to where the sound starts, well after the header.
                self.inner.set_position(1_024);
                count = self.inner.read(buffer)?;
            }
            self.read_to.fetch_add(count as u64, Ordering::Relaxed);
            Ok(count)
        }
    }

    impl Seek for Watched {
        fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(to)
        }
    }

    impl MediaSource for Watched {
        fn is_seekable(&self) -> bool {
            !self.endless
        }

        fn byte_len(&self) -> Option<u64> {
            (!self.endless).then(|| self.inner.get_ref().len() as u64)
        }
    }

    #[test]
    fn reading_stops_as_soon_as_the_sound_is_too_long() {
        // A minute of sound that does not say how long it is, and a limit of two seconds.
        let data = encode(&tone(16_000, 1, 60.0, 440.0, 0.5), Depth::I16);
        let file = wav_claiming(Depth::I16, 1, 16_000, &data, u32::MAX);
        let limits = Limits {
            max_bytes: MAX_FILE_BYTES,
            max_seconds: 2.0,
            min_seconds: MIN_SECONDS,
        };
        let read_to = Arc::new(AtomicU64::new(0));
        let source = Watched {
            inner: Cursor::new(file),
            read_to: read_to.clone(),
            endless: false,
        };
        assert_eq!(
            decode_source(Box::new(source), None, &limits),
            Err(DecodeError::TooLong)
        );
        // Two seconds are 64,000 bytes. Not the whole minute was read: no more than the two
        // seconds and what the reader takes in ahead of itself.
        let read = read_to.load(Ordering::Relaxed);
        assert!(read < 64_000 + 4 * 65_536, "{read} bytes were read");

        // Just under the limit is fine.
        let data = encode(&tone(16_000, 1, 2.0, 440.0, 0.5), Depth::I16);
        let file = wav_claiming(Depth::I16, 1, 16_000, &data, u32::MAX);
        let source = Box::new(Cursor::new(file));
        assert_eq!(decode_source(source, None, &limits).unwrap().seconds, 2.0);
    }

    #[test]
    fn a_stream_that_never_ends_is_too_long_and_does_not_run_on() {
        let data = encode(&tone(8_000, 1, 1.0, 440.0, 0.5), Depth::I16);
        let file = wav_claiming(Depth::I16, 1, 8_000, &data, u32::MAX);
        let limits = Limits {
            max_bytes: MAX_FILE_BYTES,
            max_seconds: 3.0,
            min_seconds: MIN_SECONDS,
        };
        let read_to = Arc::new(AtomicU64::new(0));
        let source = Watched {
            inner: Cursor::new(file),
            read_to: read_to.clone(),
            endless: true,
        };
        assert_eq!(
            decode_source(Box::new(source), None, &limits),
            Err(DecodeError::TooLong)
        );
        assert!(read_to.load(Ordering::Relaxed) < 48_000 + 4 * 65_536);
    }

    #[cfg(unix)]
    #[test]
    fn something_that_is_not_a_file_is_not_read() {
        // It never ends, and it has no size.
        assert_eq!(
            decode_file(Path::new("/dev/zero")),
            Err(DecodeError::Unreadable)
        );
    }

    // ---- Files that are not sound, or are broken -----------------------------------------------

    #[test]
    fn what_cannot_be_opened_or_is_not_sound_is_unreadable() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            decode_file(&folder.path().join("missing.wav")),
            Err(DecodeError::Unreadable)
        );
        // A folder.
        assert_eq!(decode_file(folder.path()), Err(DecodeError::Unreadable));
        for (name, bytes) in [
            ("empty.wav", Vec::new()),
            ("words.mp3", b"These are words, not sound.\n".repeat(400)),
            ("zeros.flac", vec![0; 300_000]),
            ("header.wav", tone_wav(RATE, 1, 2.0)[..40].to_vec()),
            ("riff.wav", b"RIFF\x04\0\0\0WAVE".to_vec()),
        ] {
            let (_folder, path) = on_disk(name, &bytes);
            assert_eq!(decode_file(&path), Err(DecodeError::Unreadable), "{name}");
        }
    }

    #[test]
    fn a_wav_file_with_a_header_that_makes_no_sense_is_unreadable() {
        let data = encode(&tone(RATE, 1, 2.0, 440.0, 0.5), Depth::I16);
        let claimed = data.len() as u32;
        for (what, channels, rate) in [
            ("a rate of zero", 1, 0),
            ("no channels", 0, RATE),
            ("nine channels", 9, RATE),
            ("65,535 channels", u16::MAX, RATE),
            ("a rate of one sample a second", 1, 1),
            ("a rate of four thousand million", 1, u32::MAX),
        ] {
            let file = wav_claiming(Depth::I16, channels, rate, &data, claimed);
            assert_eq!(from_bytes(&file), Err(DecodeError::Unreadable), "{what}");
        }
        // Eight channels is the most.
        let sound = from_bytes(&tone_wav(RATE, 8, 1.5)).unwrap();
        assert_is_the_tone(&sound, 1.5, 0.5, "eight channels");
    }

    #[test]
    fn samples_that_are_not_numbers_become_silence_and_loud_ones_are_cut_to_full_scale() {
        let mut samples = tone(RATE, 1, 1.5, 440.0, 0.5);
        samples[100] = f32::NAN;
        samples[200] = f32::INFINITY;
        samples[300] = f32::NEG_INFINITY;
        samples[400] = 7.5;
        samples[500] = -1e30;
        let sound = from_bytes(&wav(Depth::F32, 1, RATE, &samples)).unwrap();
        assert_eq!(sound.samples.len(), samples.len());
        assert_eq!(
            &sound.samples[98..103],
            &[samples[98], samples[99], 0.0, samples[101], samples[102]]
        );
        assert_eq!(sound.samples[200], 0.0);
        assert_eq!(sound.samples[300], 0.0);
        assert_eq!(sound.samples[400], 1.0);
        assert_eq!(sound.samples[500], -1.0);

        // At another rate, where every sample is worked out from its neighbours, they still
        // do not spread.
        let mut samples = tone(48_000, 2, 1.5, 440.0, 0.5);
        for n in (0..samples.len()).step_by(997) {
            samples[n] = [f32::NAN, f32::INFINITY, -1e38, 1e38][n % 4];
        }
        let sound = from_bytes(&wav(Depth::F32, 2, 48_000, &samples)).unwrap();
        assert_eq!(sound.samples.len(), at_rate(1.5));
        assert!(
            sound
                .samples
                .iter()
                .all(|s| s.is_finite() && s.abs() <= 1.0)
        );
        assert_eq!(strongest(&sound.samples, 400, 480), 440.0);
    }

    #[test]
    fn a_file_cut_short_keeps_the_sound_it_has() {
        // The header says three seconds; half of them are there.
        let whole = tone_wav(RATE, 1, 3.0);
        let cut = &whole[..whole.len() - 2 * at_rate(1.5)];
        assert_is_the_tone(&from_bytes(cut).unwrap(), 1.5, 0.5, "WAV cut short");

        // Compressed files with their last quarter missing: a little over a second is left.
        for (name, bytes) in [("MP3", MP3), ("FLAC", FLAC)] {
            let cut = &bytes[..bytes.len() * 3 / 4];
            let sound = from_bytes(cut).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert!(
                (1.0..1.4).contains(&sound.seconds),
                "{name}: {}",
                sound.seconds
            );
            assert_eq!(strongest(&sound.samples, 400, 480), 440.0, "{name}");
        }
        // The Ogg file holds its sound in two pages, 0.99 seconds and the rest. Without the
        // second page there is less than a second, from a file that is not whole.
        assert_eq!(from_bytes(&OGG[..4_300]), Err(DecodeError::Unreadable));
    }

    #[test]
    fn a_file_with_a_broken_stretch_keeps_the_sound_around_it() {
        // An MP3 file with a twentieth of its sound overwritten: what is before and after is
        // kept.
        let mut broken = MP3.to_vec();
        let middle = broken.len() / 2;
        broken[middle..middle + 150].fill(0xA5);
        let sound = from_bytes(&broken).unwrap();
        assert!((1.2..=1.51).contains(&sound.seconds), "{}", sound.seconds);
        assert!(
            sound
                .samples
                .iter()
                .all(|s| s.is_finite() && s.abs() <= 1.0)
        );
    }

    #[test]
    fn a_file_broken_from_the_start_is_unreadable_not_too_short() {
        // A FLAC file whose sound is noise after the header: nothing can be read.
        let mut broken = FLAC[..200].to_vec();
        broken.extend((0..6_000u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8));
        assert_eq!(from_bytes(&broken), Err(DecodeError::Unreadable));
        // An MP3 file with only its first frames: some sound, an error, under one second.
        let sound = from_bytes(&MP3[..MP3.len() / 3]);
        assert!(
            matches!(sound, Err(DecodeError::Unreadable | DecodeError::TooShort)),
            "{sound:?}"
        );
    }

    /// A number that is different each time, and the same on every run.
    fn next(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    #[test]
    fn no_damage_to_a_file_makes_reading_panic_or_give_bad_samples() {
        let wav = tone_wav(22_050, 2, 1.2);
        let mut seed = 0x2545_F491_4F6C_DD1D;
        for (name, bytes) in [
            ("WAV", wav.as_slice()),
            ("MP3", MP3),
            ("FLAC", FLAC),
            ("Ogg", OGG),
        ] {
            for round in 0..20 {
                let mut damaged = bytes.to_vec();
                match round % 5 {
                    // Cut short.
                    0 => damaged.truncate(next(&mut seed) as usize % bytes.len()),
                    // One byte of the header set as low or as high as it goes.
                    4 => {
                        let at = next(&mut seed) as usize % bytes.len().min(200);
                        damaged[at] = [0, 0x7F, 0x80, 0xFF][next(&mut seed) as usize % 4];
                    }
                    // A few bytes changed, mostly near the start, where the header is.
                    1 => {
                        for _ in 0..4 {
                            let at = next(&mut seed) as usize % bytes.len().min(600);
                            damaged[at] = next(&mut seed) as u8;
                        }
                    }
                    // A stretch overwritten with one byte.
                    2 => {
                        let at = next(&mut seed) as usize % bytes.len();
                        let to = (at + 1 + next(&mut seed) as usize % 400).min(bytes.len());
                        damaged[at..to].fill(next(&mut seed) as u8);
                    }
                    // A few bytes changed anywhere.
                    _ => {
                        for _ in 0..6 {
                            let at = next(&mut seed) as usize % bytes.len();
                            damaged[at] ^= 1 << (next(&mut seed) % 8);
                        }
                    }
                }
                match from_bytes(&damaged) {
                    Ok(sound) => {
                        assert!(sound.seconds >= MIN_SECONDS, "{name} {round}");
                        assert!(sound.seconds <= MAX_SECONDS, "{name} {round}");
                        assert_eq!(
                            sound.seconds,
                            sound.samples.len() as f64 / f64::from(RATE),
                            "{name} {round}"
                        );
                        assert!(
                            sound
                                .samples
                                .iter()
                                .all(|s| s.is_finite() && s.abs() <= 1.0),
                            "{name} {round}"
                        );
                    }
                    Err(error) => assert_ne!(error, DecodeError::TooBig, "{name} {round}"),
                }
            }
        }
    }

    // ---- A reader made to keep this busy -------------------------------------------------------

    use symphonia::core::audio::{AudioBuffer, AudioSpec, Channels, GenericAudioBufferRef};
    use symphonia::core::codecs::CodecInfo;
    use symphonia::core::codecs::audio::{AudioCodecParameters, FinalizeResult};
    use symphonia::core::errors::SeekErrorKind;
    use symphonia::core::formats::{
        FORMAT_ID_NULL, FormatInfo, MediaInfo, SeekMode, SeekTo, SeekedTo, Track,
    };
    use symphonia::core::meta::{Metadata, MetadataLog};
    use symphonia::core::packet::{Packet, PacketRef};
    use symphonia::core::units::{Duration, Timestamp};

    /// A stand-in for a file's reader. It gives one piece after another for as long as its
    /// plan says, and counts how many it was asked for.
    struct MadeUpFile {
        /// How many samples the piece of this number holds, or `None` where the file ends.
        plan: fn(u64) -> Option<usize>,
        asked: Arc<AtomicU64>,
        tracks: Vec<Track>,
        about: MediaInfo,
        tags: MetadataLog,
    }

    impl FormatReader for MadeUpFile {
        fn format_info(&self) -> &FormatInfo {
            &FormatInfo {
                format: FORMAT_ID_NULL,
                short_name: "made-up",
                long_name: "A file made up by a test",
            }
        }

        fn media_info(&self) -> &MediaInfo {
            &self.about
        }

        fn metadata(&mut self) -> Metadata<'_> {
            self.tags.metadata()
        }

        fn seek(&mut self, _: SeekMode, _: SeekTo) -> symphonia::core::errors::Result<SeekedTo> {
            Err(Error::SeekError(SeekErrorKind::Unseekable))
        }

        fn tracks(&self) -> &[Track] {
            &self.tracks
        }

        fn next_packet(&mut self) -> symphonia::core::errors::Result<Option<Packet>> {
            let number = self.asked.fetch_add(1, Ordering::Relaxed);
            // The piece is nothing but the number of samples it stands for.
            Ok((self.plan)(number).map(|samples| {
                let data = (samples as u64).to_le_bytes();
                Packet::new(0, Timestamp::ZERO, Duration::ZERO, data)
            }))
        }

        fn into_inner<'s>(self: Box<Self>) -> MediaSourceStream<'s>
        where
            Self: 's,
        {
            MediaSourceStream::new(Box::new(Cursor::new(Vec::new())), Default::default())
        }
    }

    /// The decoder that goes with [`MadeUpFile`]: each piece becomes as many samples as it
    /// says, in one channel at the rate that needs no change, all a quarter of full scale.
    struct MadeUpDecoder {
        sound: AudioBuffer<f32>,
        about: AudioCodecParameters,
    }

    impl AudioDecoder for MadeUpDecoder {
        fn reset(&mut self) {}

        fn codec_info(&self) -> &CodecInfo {
            &CodecInfo {
                short_name: "made-up",
                long_name: "Sound made up by a test",
                profiles: &[],
            }
        }

        fn codec_params(&self) -> &AudioCodecParameters {
            &self.about
        }

        fn decode_ref(
            &mut self,
            packet: &PacketRef<'_>,
        ) -> symphonia::core::errors::Result<GenericAudioBufferRef<'_>> {
            let samples = u64::from_le_bytes(packet.data.try_into().unwrap()) as usize;
            self.sound.clear();
            self.sound.render(Some(samples), &[0.25]);
            Ok(self.last_decoded())
        }

        fn finalize(&mut self) -> FinalizeResult {
            FinalizeResult::default()
        }

        fn last_decoded(&self) -> GenericAudioBufferRef<'_> {
            GenericAudioBufferRef::F32(&self.sound)
        }
    }

    /// The most samples one made-up piece holds: a twentieth of a second.
    const PIECE: usize = RATE as usize / 20;

    /// Reads a made-up file with this plan. Gives the answer and how many pieces the reader
    /// was asked for.
    fn read_made_up(plan: fn(u64) -> Option<usize>) -> (Result<Decoded, DecodeError>, u64) {
        let asked = Arc::new(AtomicU64::new(0));
        let mut file = MadeUpFile {
            plan,
            asked: asked.clone(),
            tracks: vec![Track::new(0)],
            about: MediaInfo::default(),
            tags: MetadataLog::default(),
        };
        let mut decoder = MadeUpDecoder {
            sound: AudioBuffer::new(AudioSpec::new(RATE, Channels::Discrete(1)), PIECE),
            about: AudioCodecParameters::new(),
        };
        let sound = sound_from(&LIMITS, |samples| {
            let mut sink = VecSink(samples);
            match read_packets(&mut file, &mut decoder, 0, None, None, &LIMITS, &mut sink) {
                Ok(whole) => Ok(whole),
                Err(StreamDecodeError::Decode(e)) => Err(e),
                Err(StreamDecodeError::Stop(never)) => match never {},
            }
        });
        (sound, asked.load(Ordering::Relaxed))
    }

    #[test]
    fn a_made_up_file_is_read_like_a_real_one() {
        // Thirty pieces of sound and the end: a second and a half, and one more ask to
        // learn that there is no more.
        let (sound, asked) = read_made_up(|piece| (piece < 30).then_some(PIECE));
        let sound = sound.unwrap();
        assert_eq!(sound.samples.len(), 30 * PIECE);
        assert!(sound.samples.iter().all(|sample| *sample == 0.25));
        assert_eq!(asked, 31);
        // Nine empty pieces among the thirty, as real files have a few, change nothing.
        let (sound, asked) = read_made_up(|piece| match piece {
            0..3 | 10..13 | 30..33 => Some(0),
            3..39 => Some(PIECE),
            _ => None,
        });
        assert_eq!(sound.unwrap().samples.len(), 30 * PIECE);
        assert_eq!(asked, 40);
        // The same pieces with too little sound: a whole file that is too short.
        let (sound, _) = read_made_up(|piece| (piece < 10).then_some(PIECE));
        assert_eq!(sound, Err(DecodeError::TooShort));
    }

    #[test]
    fn reading_stops_after_a_hundred_thousand_empty_pieces_in_a_row() {
        const LIMIT: u64 = MAX_EMPTY_PACKETS as u64;
        assert_eq!(LIMIT, 100_000);
        // A second and a quarter of sound, then empty pieces without end: the sound is
        // kept, and the reader is asked for no piece after the last empty one it may give.
        let (sound, asked) = read_made_up(|piece| Some(if piece < 25 { PIECE } else { 0 }));
        assert_eq!(sound.unwrap().samples.len(), 25 * PIECE);
        assert_eq!(asked, 25 + LIMIT);
        // Half a second of sound first: too little, from a file that is not whole.
        let (sound, asked) = read_made_up(|piece| Some(if piece < 10 { PIECE } else { 0 }));
        assert_eq!(sound, Err(DecodeError::Unreadable));
        assert_eq!(asked, 10 + LIMIT);
        // One empty piece fewer than the limit, with sound on both sides of them: all the
        // sound is kept, and the file is whole. So it is pieces in a row that are counted,
        // and sound starts the count again.
        let (sound, asked) = read_made_up(|piece| match piece {
            0..20 => Some(PIECE),
            20..100_019 => Some(0),
            100_019..100_029 => Some(PIECE),
            100_029..200_028 => Some(0),
            _ => None,
        });
        assert_eq!(sound.unwrap().samples.len(), 30 * PIECE);
        assert_eq!(asked, 200_029);
        let (sound, _) = read_made_up(|piece| match piece {
            0..10 => Some(PIECE),
            10..100_009 => Some(0),
            _ => None,
        });
        assert_eq!(sound, Err(DecodeError::TooShort));
    }

    // ---- The error ----------------------------------------------------------------------------

    #[test]
    fn an_error_says_what_is_wrong_in_plain_words_and_never_names_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("my-private-recording.wav");
        let missing = decode_file(&path).unwrap_err();
        std::fs::write(&path, tone_wav(RATE, 1, 0.5)).unwrap();
        let short = decode_file(&path).unwrap_err();
        assert_eq!(
            (missing, short),
            (DecodeError::Unreadable, DecodeError::TooShort)
        );
        for error in [
            DecodeError::Unreadable,
            DecodeError::Unopenable,
            DecodeError::TooShort,
            DecodeError::TooLong,
            DecodeError::TooBig,
        ] {
            let text = format!("{error} {error:?}");
            assert!(!text.contains("my-private-recording"), "{text}");
            assert!(!text.contains(std::path::MAIN_SEPARATOR), "{text}");
        }
        assert_eq!(
            DecodeError::Unreadable.to_string(),
            "the file could not be read as sound"
        );
        assert_eq!(
            DecodeError::TooShort.to_string(),
            "the file holds less than one second of sound"
        );
        assert_eq!(
            DecodeError::TooLong.to_string(),
            "the file holds more than 30 minutes of sound"
        );
        assert_eq!(
            DecodeError::TooBig.to_string(),
            "the file is larger than 524 MB"
        );
        // The error is one of five words and holds nothing else.
        assert_eq!(std::mem::size_of::<DecodeError>(), 1);
        assert_eq!(
            DecodeError::Unopenable.to_string(),
            "the file is there but could not be opened"
        );
    }

    /// Review round 3 (R3-31): a file that is there but cannot be opened (no permission, held
    /// by another program, a cloud file that is not on the disk) is not called unreadable
    /// sound, so the person is not told a good recording is damaged. A file gone between the
    /// check and the open is unreadable as before.
    #[test]
    fn a_file_that_cannot_be_opened_is_told_apart_from_one_that_cannot_be_read() {
        use std::io::{Error, ErrorKind};
        for kind in [
            ErrorKind::PermissionDenied,
            ErrorKind::ResourceBusy,
            ErrorKind::Other,
        ] {
            assert_eq!(
                open_problem(&Error::from(kind)),
                DecodeError::Unopenable,
                "{kind:?}"
            );
        }
        // Windows: a file another program holds (ERROR_SHARING_VIOLATION), and a cloud file
        // whose provider cannot fetch it (ERROR_CLOUD_FILE_PROVIDER_NOT_RUNNING).
        for code in [32, 362] {
            assert_eq!(
                open_problem(&Error::from_raw_os_error(code)),
                DecodeError::Unopenable
            );
        }
        assert_eq!(
            open_problem(&Error::from(ErrorKind::NotFound)),
            DecodeError::Unreadable
        );
    }

    #[test]
    fn bytes_in_memory_are_read_like_a_file_with_no_one_second_minimum() {
        // A short word: half a second is read, where a voice's recording needs a second.
        let short = decode_bytes(tone_wav(RATE, 1, 0.5), MAX_FILE_BYTES, 600.0).unwrap();
        assert_eq!(short.samples.len(), at_rate(0.5));
        // Two channels at another rate come back as one at the reference rate.
        let stereo = decode_bytes(tone_wav(44_100, 2, 2.0), MAX_FILE_BYTES, 600.0).unwrap();
        assert_eq!(stereo.seconds, 2.0);
        // Next to nothing is too short; bytes that are not sound are unreadable.
        assert_eq!(
            decode_bytes(tone_wav(RATE, 1, 0.05), MAX_FILE_BYTES, 600.0),
            Err(DecodeError::TooShort)
        );
        assert_eq!(
            decode_bytes(b"not sound at all".repeat(100), MAX_FILE_BYTES, 600.0),
            Err(DecodeError::Unreadable)
        );
        assert_eq!(
            decode_bytes(Vec::new(), MAX_FILE_BYTES, 600.0),
            Err(DecodeError::Unreadable)
        );
    }

    #[test]
    fn bytes_in_memory_keep_their_limits() {
        let wav = tone_wav(RATE, 1, 3.0);
        assert_eq!(
            decode_bytes(wav.clone(), wav.len() as u64 - 1, 600.0),
            Err(DecodeError::TooBig)
        );
        assert_eq!(
            decode_bytes(wav.clone(), wav.len() as u64, 2.0),
            Err(DecodeError::TooLong)
        );
        assert_eq!(
            decode_bytes(wav.clone(), wav.len() as u64, 3.0)
                .unwrap()
                .seconds,
            3.0
        );
    }

    #[test]
    fn stream_decode_matches_decode_file_and_stops_early_on_cancel() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sample.wav");
        std::fs::write(&path, tone_wav(44_100, 2, 2.0)).unwrap();

        let whole = decode_file(&path).unwrap();
        let mut streamed = Vec::new();
        let read = decode_file_stream(&path, MAX_FILE_BYTES, 10.0, |block| -> Result<(), ()> {
            streamed.extend_from_slice(block);
            Ok(())
        })
        .unwrap();
        assert_eq!(
            read,
            StreamDecoded {
                seconds: whole.seconds,
                whole: true
            }
        );
        assert_eq!(streamed.len(), whole.samples.len());
        assert_eq!(streamed, whole.samples);

        // A file cut short: the sound it has, and word that it is not all there.
        let cut = folder.path().join("cut.wav");
        let bytes = tone_wav(44_100, 2, 2.0);
        std::fs::write(&cut, &bytes[..bytes.len() / 2]).unwrap();
        let read = decode_file_stream(&cut, MAX_FILE_BYTES, 10.0, |_| -> Result<(), ()> { Ok(()) })
            .unwrap();
        assert!(!read.whole);
        assert!((0.9..1.1).contains(&read.seconds), "{}", read.seconds);
        // Every kind of file that is all there says so, an MP3 file with no tag among them.
        for (name, bytes) in [
            ("tone.mp3", MP3.to_vec()),
            ("tone.flac", FLAC.to_vec()),
            ("tone.ogg", OGG.to_vec()),
            ("joined.mp3", [MP3, MP3].concat()),
            ("untagged.mp3", untagged_mp3(&[(20, 8), (20, 160)])),
        ] {
            let path = folder.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            let read = decode_file_stream(&path, MAX_FILE_BYTES, 10.0, |_| -> Result<(), ()> {
                Ok(())
            })
            .unwrap();
            assert!(read.whole, "{name}");
        }

        // Early stop stops reading and propagates the caller's error.
        let mut seen = 0usize;
        let err = decode_file_stream(&path, MAX_FILE_BYTES, 10.0, |block| {
            seen += block.len();
            Err("cancelled")
        })
        .unwrap_err();
        assert_eq!(err, StreamDecodeError::Stop("cancelled"));
        assert!(seen > 0 && seen < whole.samples.len());

        // Limits are enforced.
        let too_long =
            decode_file_stream(&path, MAX_FILE_BYTES, 1.0, |_| -> Result<(), ()> { Ok(()) })
                .unwrap_err();
        assert_eq!(too_long, StreamDecodeError::Decode(DecodeError::TooLong));
    }
}
