//! WAV sound read, joined and written with its AI label (design 6.5 and 6.9).
//!
//! The voice engine answers each piece of text with a WAV file: 16-bit PCM at the model's own
//! rate. [`parse`] reads one, [`join`] puts the pieces one after another with silence between
//! them, and [`write()`] gives the clip's file: RIFF/WAVE with a `fmt ` chunk, a `LIST` chunk of
//! type `INFO` and the `data` chunk. The `INFO` list is the honest label every saved clip
//! carries: `ISFT` is [`SOFTWARE`] and `ICMT` is [`AI_COMMENT`]. [`label`] reads it back.
//!
//! A RIFF file is chunks, each a four-byte type, a size (four bytes, little-endian), the data
//! and a padding byte when the size is odd. No dependency: the reader and the writer are here.

/// The `ISFT` (software) text of every WAV file Voice writes.
pub const SOFTWARE: &str = "harnessUI";

/// The `ICMT` (comment) text of every WAV file Voice writes: the honest label.
pub const AI_COMMENT: &str = "Made with an AI voice";

/// The silence between two pieces of one paragraph, in seconds.
pub const SENTENCE_GAP: f32 = 0.25;

/// The silence after a piece that ends a paragraph, in seconds.
pub const PARAGRAPH_GAP: f32 = 0.6;

/// The format tag of PCM: whole-number samples, not compressed.
const PCM: u16 = 1;

/// The format tag of the extensible form of WAV, which is not read.
const EXTENSIBLE: u16 = 0xFFFE;

/// The longest silence [`silence`] gives, in seconds.
const MAX_SILENCE_SECONDS: f64 = 60.0;

/// The highest rate [`silence`] counts at: no sound card plays faster than 192 kHz.
const MAX_SILENCE_RATE: u32 = 192_000;

/// The size a writer gives when it does not know the length: the chunk runs to the end.
const UNKNOWN_SIZE: u32 = 0xFFFF_FFFF;

/// Sound in one channel: 16-bit samples at `rate` samples a second.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pcm {
    /// Samples a second.
    pub rate: u32,
    /// The samples.
    pub samples: Vec<i16>,
}

/// Why sound could not be read or joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavError {
    /// The bytes are not a WAV file.
    NotWav,
    /// A WAV file, or pieces, this code does not handle. The text says what is wrong with
    /// them, such as "it is not 16-bit".
    Unsupported(&'static str),
    /// The file ends before its sound does.
    Truncated,
}

impl std::fmt::Display for WavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotWav => f.write_str("the sound is not a WAV file"),
            Self::Unsupported(what) => write!(f, "the sound cannot be used: {what}"),
            Self::Truncated => f.write_str("the WAV file is cut short"),
        }
    }
}

impl std::error::Error for WavError {}

/// The sound of a WAV file: 16-bit PCM in one channel, or in two, which are averaged into
/// one.
///
/// Chunks other than `fmt ` and `data` are stepped over, and the RIFF size is not relied on.
/// A `data` size of `0xFFFF_FFFF` (a writer that did not know the length when it wrote the
/// header) means the sound runs to the end of the file. Half a sample at the end is dropped.
pub fn parse(bytes: &[u8]) -> Result<Pcm, WavError> {
    let mut rest = wave_chunks(bytes).ok_or(WavError::NotWav)?;
    let mut format = None;
    while let Some(chunk) = first_chunk(rest)? {
        match &chunk.id {
            b"fmt " => format = Some(Format::read(chunk.data)?),
            b"data" => {
                // Sound with nothing before it that says what it is.
                let format: Format = format.ok_or(WavError::NotWav)?;
                return Ok(Pcm {
                    rate: format.rate,
                    samples: format.samples(chunk.data),
                });
            }
            _ => {}
        }
        rest = chunk.after;
    }
    // The file ended before its sound began.
    Err(WavError::Truncated)
}

/// `pcm` as a WAV file: RIFF/WAVE with `fmt ` (16-bit PCM, one channel), a `LIST` chunk of
/// type `INFO` holding the label (`ISFT` = [`SOFTWARE`], `ICMT` = [`AI_COMMENT`]) and `data`.
///
/// A WAV file's sizes are 32 bits. Sound too long for them (4 GB, a day at 24 kHz) gets the
/// size `0xFFFF_FFFF`, which [`parse`] reads as "to the end of the file".
pub fn write(pcm: &Pcm) -> Vec<u8> {
    let mut format = Vec::with_capacity(16);
    format.extend_from_slice(&PCM.to_le_bytes());
    // One channel.
    format.extend_from_slice(&1u16.to_le_bytes());
    format.extend_from_slice(&pcm.rate.to_le_bytes());
    // Bytes a second, bytes a sample and bits a sample.
    format.extend_from_slice(&pcm.rate.saturating_mul(2).to_le_bytes());
    format.extend_from_slice(&2u16.to_le_bytes());
    format.extend_from_slice(&16u16.to_le_bytes());

    let mut info = b"INFO".to_vec();
    put(&mut info, b"ISFT", &zero_ended(SOFTWARE));
    put(&mut info, b"ICMT", &zero_ended(AI_COMMENT));

    let sound = pcm.samples.len() * 2;
    let mut out = Vec::with_capacity(12 + 8 + format.len() + 8 + info.len() + 8 + sound);
    // The RIFF size is filled in at the end.
    out.extend_from_slice(b"RIFF\0\0\0\0WAVE");
    put(&mut out, b"fmt ", &format);
    put(&mut out, b"LIST", &info);
    // Two bytes a sample: the size is even, so no padding byte follows.
    out.extend_from_slice(b"data");
    out.extend_from_slice(&size32(sound).to_le_bytes());
    for sample in &pcm.samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    let riff_size = size32(out.len() - 8);
    out[4..8].copy_from_slice(&riff_size.to_le_bytes());
    out
}

/// The `ISFT` (software) and `ICMT` (comment) texts of a WAV file's first `INFO` list. For a
/// file from [`write()`] they are [`SOFTWARE`] and [`AI_COMMENT`]. `None` when the bytes are
/// not a WAV file, or the list or one of the two texts is missing.
pub fn label(bytes: &[u8]) -> Option<(String, String)> {
    let mut rest = wave_chunks(bytes)?;
    while let Some(chunk) = first_chunk(rest).ok()? {
        if chunk.id == *b"LIST"
            && let Some(entries) = chunk.data.strip_prefix(b"INFO")
        {
            return info_texts(entries);
        }
        rest = chunk.after;
    }
    None
}

/// `seconds` of silence at `rate` samples a second. A time of zero or less, or one that is
/// not a number, gives none.
///
/// There is a cap, so that a wrong number (a rate read from a broken file, say) cannot ask
/// for a huge block of memory: at most 60 seconds, counted at no more than 192,000 samples a
/// second. That is 11,520,000 samples, or 23 MB.
pub fn silence(rate: u32, seconds: f32) -> Vec<i16> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return Vec::new();
    }
    let rate = f64::from(rate.min(MAX_SILENCE_RATE));
    let seconds = f64::from(seconds).min(MAX_SILENCE_SECONDS);
    vec![0; (rate * seconds).round() as usize]
}

/// The pieces one after another as one sound. Between two pieces there is silence:
/// [`PARAGRAPH_GAP`] seconds when the first of the two ends a paragraph (its `bool`), else
/// [`SENTENCE_GAP`] seconds. Nothing is added after the last piece.
///
/// All pieces must share one rate: pieces at different rates, and no pieces at all, are
/// [`WavError::Unsupported`].
pub fn join(pieces: &[(Pcm, bool)]) -> Result<Pcm, WavError> {
    let Some((first, _)) = pieces.first() else {
        return Err(WavError::Unsupported("there are no pieces"));
    };
    let rate = first.rate;
    if pieces.iter().any(|(pcm, _)| pcm.rate != rate) {
        return Err(WavError::Unsupported(
            "the pieces have different sample rates",
        ));
    }
    let mut samples = Vec::new();
    for (index, (pcm, ends_paragraph)) in pieces.iter().enumerate() {
        samples.extend_from_slice(&pcm.samples);
        if index + 1 < pieces.len() {
            let gap = if *ends_paragraph {
                PARAGRAPH_GAP
            } else {
                SENTENCE_GAP
            };
            samples.extend(silence(rate, gap));
        }
    }
    Ok(Pcm { rate, samples })
}

/// Error from streaming WAV assembly ([`WavWriter`]).
#[derive(Debug)]
pub enum StreamWavError {
    /// Underlying filesystem or stream I/O error.
    Io(std::io::Error),
    /// WAV format or sample-rate mismatch error.
    Wav(WavError),
}

impl std::fmt::Display for StreamWavError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Wav(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for StreamWavError {}

impl From<std::io::Error> for StreamWavError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<WavError> for StreamWavError {
    fn from(e: WavError) -> Self {
        Self::Wav(e)
    }
}

/// Streaming mono 16-bit PCM WAV writer with the honest AI `LIST/INFO` label (`ISFT` + `ICMT`),
/// so multi-hour chapters can be joined onto disk without holding the full file in RAM (0.7.0 C21).
pub struct WavWriter<W: std::io::Write + std::io::Seek> {
    inner: W,
    rate: u32,
    data_size_pos: u64,
    data_bytes: u64,
    header_bytes: u64,
}

impl<W: std::io::Write + std::io::Seek> WavWriter<W> {
    /// Writes the RIFF/WAVE header, `fmt `, `LIST/INFO` AI label, and `data` chunk preamble.
    pub fn new(mut inner: W, rate: u32) -> std::io::Result<Self> {
        let mut format = Vec::with_capacity(16);
        format.extend_from_slice(&PCM.to_le_bytes());
        format.extend_from_slice(&1u16.to_le_bytes());
        format.extend_from_slice(&rate.to_le_bytes());
        format.extend_from_slice(&rate.saturating_mul(2).to_le_bytes());
        format.extend_from_slice(&2u16.to_le_bytes());
        format.extend_from_slice(&16u16.to_le_bytes());

        let mut info = b"INFO".to_vec();
        put(&mut info, b"ISFT", &zero_ended(SOFTWARE));
        put(&mut info, b"ICMT", &zero_ended(AI_COMMENT));

        let mut head = Vec::with_capacity(12 + 8 + format.len() + 8 + info.len() + 8);
        head.extend_from_slice(b"RIFF\0\0\0\0WAVE");
        put(&mut head, b"fmt ", &format);
        put(&mut head, b"LIST", &info);
        head.extend_from_slice(b"data");
        let data_size_pos = head.len() as u64;
        head.extend_from_slice(&0u32.to_le_bytes());
        inner.write_all(&head)?;
        Ok(Self {
            inner,
            rate,
            data_size_pos,
            data_bytes: 0,
            header_bytes: head.len() as u64,
        })
    }

    /// Sample rate of this WAV stream.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Appends mono 16-bit PCM samples.
    pub fn write_samples(&mut self, samples: &[i16]) -> std::io::Result<()> {
        let mut buf = Vec::with_capacity(samples.len().min(8192) * 2);
        for chunk in samples.chunks(8192) {
            buf.clear();
            for &s in chunk {
                buf.extend_from_slice(&s.to_le_bytes());
            }
            self.inner.write_all(&buf)?;
            self.data_bytes = self.data_bytes.saturating_add(buf.len() as u64);
        }
        Ok(())
    }

    /// Appends `seconds` of silence at this stream's sample rate.
    pub fn write_silence(&mut self, seconds: f32) -> std::io::Result<()> {
        let samples = silence(self.rate, seconds);
        self.write_samples(&samples)
    }

    /// Streams the PCM `data` chunk of an existing 16-bit mono/stereo WAV file at the same rate
    /// into this writer without reading the whole source WAV into RAM.
    pub fn append_wav_file(&mut self, path: &std::path::Path) -> Result<u64, StreamWavError> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(path)?;
        let mut riff = [0u8; 12];
        file.read_exact(&mut riff).map_err(|_| WavError::NotWav)?;
        if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
            return Err(WavError::NotWav.into());
        }
        let mut format: Option<Format> = None;
        let mut chunk_head = [0u8; 8];
        while file.read_exact(&mut chunk_head).is_ok() {
            let id = [chunk_head[0], chunk_head[1], chunk_head[2], chunk_head[3]];
            let len =
                u32::from_le_bytes([chunk_head[4], chunk_head[5], chunk_head[6], chunk_head[7]]);
            if &id == b"fmt " {
                if len > 4096 {
                    return Err(WavError::NotWav.into());
                }
                let mut data = vec![0u8; len as usize];
                file.read_exact(&mut data)
                    .map_err(|_| WavError::Truncated)?;
                format = Some(Format::read(&data)?);
                if len % 2 == 1 {
                    let _ = file.seek(SeekFrom::Current(1));
                }
            } else if &id == b"data" {
                let fmt = format.ok_or(WavError::NotWav)?;
                if fmt.rate != self.rate {
                    return Err(
                        WavError::Unsupported("the pieces have different sample rates").into(),
                    );
                }
                let frame_bytes = if fmt.two_channels { 4usize } else { 2usize };
                let mut remaining: Option<u64> = if len == UNKNOWN_SIZE {
                    None
                } else {
                    Some(u64::from(len))
                };
                let mut buf = vec![0u8; 32 * 1024];
                let mut carry = Vec::with_capacity(4);
                let mut written_samples = 0u64;
                loop {
                    let max_read = match remaining {
                        Some(0) => break,
                        Some(r) => (r as usize).min(buf.len()),
                        None => buf.len(),
                    };
                    let n = file.read(&mut buf[..max_read])?;
                    if n == 0 {
                        break;
                    }
                    if let Some(r) = &mut remaining {
                        *r -= n as u64;
                    }
                    let slice = if carry.is_empty() {
                        &buf[..n]
                    } else {
                        carry.extend_from_slice(&buf[..n]);
                        &carry[..]
                    };
                    let usable = (slice.len() / frame_bytes) * frame_bytes;
                    if usable > 0 {
                        let samples = fmt.samples(&slice[..usable]);
                        self.write_samples(&samples)?;
                        written_samples += samples.len() as u64;
                    }
                    let leftover = slice[usable..].to_vec();
                    carry = leftover;
                }
                if matches!(remaining, Some(r) if r > 0) {
                    return Err(WavError::Truncated.into());
                }
                return Ok(written_samples);
            } else {
                let skip = i64::from(len) + i64::from(len % 2);
                file.seek(SeekFrom::Current(skip))
                    .map_err(|_| WavError::Truncated)?;
            }
        }
        Err(WavError::Truncated.into())
    }

    /// Patches the RIFF and `data` chunk sizes and flushes. Returns total data bytes written.
    pub fn finish(mut self) -> std::io::Result<u64> {
        let total_size = self.header_bytes.saturating_add(self.data_bytes);
        let riff_size = u32::try_from(total_size.saturating_sub(8)).unwrap_or(UNKNOWN_SIZE);
        let data_size = u32::try_from(self.data_bytes).unwrap_or(UNKNOWN_SIZE);
        self.inner.seek(std::io::SeekFrom::Start(4))?;
        self.inner.write_all(&riff_size.to_le_bytes())?;
        self.inner
            .seek(std::io::SeekFrom::Start(self.data_size_pos))?;
        self.inner.write_all(&data_size.to_le_bytes())?;
        self.inner.flush()?;
        Ok(self.data_bytes)
    }
}

/// What a `fmt ` chunk says, once it is known to be 16-bit PCM in one or two channels.
struct Format {
    rate: u32,
    two_channels: bool,
}

impl Format {
    /// Reads a `fmt ` chunk's data: the format tag, the channels, the rate, the bytes a
    /// second, the bytes a frame and the bits a sample. What follows them is not needed.
    fn read(data: &[u8]) -> Result<Self, WavError> {
        let head = data.first_chunk::<16>().ok_or(WavError::NotWav)?;
        let number = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
        let rate = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        match number(0) {
            PCM => {}
            EXTENSIBLE => return Err(WavError::Unsupported("extensible WAV is not supported")),
            _ => return Err(WavError::Unsupported("it is not PCM sound")),
        }
        if number(14) != 16 {
            return Err(WavError::Unsupported("it is not 16-bit"));
        }
        let two_channels = match number(2) {
            1 => false,
            2 => true,
            _ => return Err(WavError::Unsupported("it is not in one or two channels")),
        };
        if rate == 0 {
            return Err(WavError::Unsupported("its sample rate is zero"));
        }
        Ok(Self { rate, two_channels })
    }

    /// The samples in a `data` chunk's data, two channels averaged into one. Bytes at the
    /// end that are less than a whole sample, or a whole pair, are dropped.
    fn samples(&self, data: &[u8]) -> Vec<i16> {
        if self.two_channels {
            data.as_chunks::<4>()
                .0
                .iter()
                .map(|&[a, b, c, d]| {
                    i16::from_le_bytes([a, b]).midpoint(i16::from_le_bytes([c, d]))
                })
                .collect()
        } else {
            data.as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| i16::from_le_bytes(pair))
                .collect()
        }
    }
}

/// One chunk of a RIFF file.
struct Chunk<'a> {
    /// Its type.
    id: [u8; 4],
    data: &'a [u8],
    /// The bytes after it and its padding byte.
    after: &'a [u8],
}

/// The chunks of a WAV file (what follows its twelve-byte header), or `None` when the bytes
/// are not one.
fn wave_chunks(bytes: &[u8]) -> Option<&[u8]> {
    let (head, chunks) = bytes.split_first_chunk::<12>()?;
    (head[..4] == *b"RIFF" && head[8..] == *b"WAVE").then_some(chunks)
}

/// The first chunk of `bytes`, or `None` at the end: where fewer bytes are left than the
/// type and the size take. A chunk that says it is longer than the bytes left is
/// [`WavError::Truncated`], but for a `data` chunk of the size `0xFFFF_FFFF`, which holds all
/// that is left.
fn first_chunk(bytes: &[u8]) -> Result<Option<Chunk<'_>>, WavError> {
    let Some((head, body)) = bytes.split_first_chunk::<8>() else {
        return Ok(None);
    };
    let id = [head[0], head[1], head[2], head[3]];
    let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
    if id == *b"data" && size == UNKNOWN_SIZE {
        return Ok(Some(Chunk {
            id,
            data: body,
            after: &[],
        }));
    }
    let size = size as usize;
    let data = body.get(..size).ok_or(WavError::Truncated)?;
    // An odd size has a padding byte after it, which the last chunk may lack.
    let padded = size.checked_add(size % 2).ok_or(WavError::Truncated)?;
    let after = body.get(padded..).unwrap_or_default();
    Ok(Some(Chunk { id, data, after }))
}

/// The `ISFT` and `ICMT` texts among the entries of an `INFO` list, which are chunks too.
fn info_texts(mut entries: &[u8]) -> Option<(String, String)> {
    let (mut software, mut comment) = (None, None);
    while let Some(entry) = first_chunk(entries).ok()? {
        match &entry.id {
            b"ISFT" => software = Some(info_text(entry.data)),
            b"ICMT" => comment = Some(info_text(entry.data)),
            _ => {}
        }
        entries = entry.after;
    }
    Some((software?, comment?))
}

/// The text of an `INFO` entry: what comes before its closing zero byte.
fn info_text(data: &[u8]) -> String {
    let end = data.iter().position(|b| *b == 0).unwrap_or(data.len());
    String::from_utf8_lossy(&data[..end]).into_owned()
}

/// `text` as an `INFO` entry's data: its bytes and a closing zero byte.
fn zero_ended(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}

/// Appends the chunk `id` holding `data`, with a padding byte when its size is odd.
fn put(out: &mut Vec<u8>, id: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&size32(data.len()).to_le_bytes());
    out.extend_from_slice(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
}

/// A length as a RIFF size: `0xFFFF_FFFF` when it does not fit 32 bits.
fn size32(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(UNKNOWN_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- Fixtures -----------------------------------------------------------------------------

    /// A clip the pinned engine made with Soprano (`POST /tts`, `response_format: wav`): its
    /// 44-byte header and first eight samples, the two sizes changed to fit them.
    const ENGINE_WAV: [u8; 60] = [
        0x52, 0x49, 0x46, 0x46, 0x34, 0x00, 0x00, 0x00, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74,
        0x20, 0x10, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x7d, 0x00, 0x00, 0x00, 0xfa,
        0x00, 0x00, 0x02, 0x00, 0x10, 0x00, 0x64, 0x61, 0x74, 0x61, 0x10, 0x00, 0x00, 0x00, 0x1f,
        0x00, 0xef, 0xff, 0x1f, 0x00, 0xef, 0xff, 0x20, 0x00, 0xef, 0xff, 0x1f, 0x00, 0xef, 0xff,
    ];

    /// A chunk as any writer makes it: the type, the size, the data and a padding byte when
    /// the size is odd.
    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    }

    /// A WAV file of `chunks`.
    fn wave(chunks: &[Vec<u8>]) -> Vec<u8> {
        let body = [b"WAVE".to_vec(), chunks.concat()].concat();
        [
            b"RIFF".as_slice(),
            &(body.len() as u32).to_le_bytes(),
            &body,
        ]
        .concat()
    }

    /// A `fmt ` chunk.
    fn format(tag: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let block = channels * (bits / 8);
        let mut data = tag.to_le_bytes().to_vec();
        data.extend_from_slice(&channels.to_le_bytes());
        data.extend_from_slice(&rate.to_le_bytes());
        data.extend_from_slice(&(rate * u32::from(block)).to_le_bytes());
        data.extend_from_slice(&block.to_le_bytes());
        data.extend_from_slice(&bits.to_le_bytes());
        chunk(b"fmt ", &data)
    }

    /// A `fmt ` chunk for 16-bit PCM in one channel at 24 kHz.
    fn mono() -> Vec<u8> {
        format(1, 1, 24_000, 16)
    }

    fn bytes_of(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    /// A `data` chunk.
    fn data(samples: &[i16]) -> Vec<u8> {
        chunk(b"data", &bytes_of(samples))
    }

    /// The chunks of a WAV file with where each starts, the RIFF size and every chunk's size
    /// and padding checked.
    fn chunks_of(bytes: &[u8]) -> Vec<(usize, [u8; 4], Vec<u8>)> {
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let riff_size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        assert_eq!(riff_size, bytes.len() - 8);
        let mut at = 12;
        let mut chunks = Vec::new();
        while at < bytes.len() {
            let id: [u8; 4] = bytes[at..at + 4].try_into().unwrap();
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            chunks.push((at, id, bytes[at + 8..at + 8 + size].to_vec()));
            at += 8 + size + size % 2;
        }
        assert_eq!(at, bytes.len());
        chunks
    }

    fn pcm(rate: u32, samples: &[i16]) -> Pcm {
        Pcm {
            rate,
            samples: samples.to_vec(),
        }
    }

    // ---- Writing ------------------------------------------------------------------------------

    #[test]
    fn write_then_parse_gives_the_samples_and_the_rate_back() {
        for rate in [24_000, 32_000, 44_100] {
            let sound = pcm(rate, &[0, 1, -1, 12_345, -12_345, i16::MAX, i16::MIN]);
            assert_eq!(parse(&write(&sound)), Ok(sound));
        }
        let long = Pcm {
            rate: 24_000,
            samples: (0..48_000).map(|n| (n % 2_000 - 1_000) as i16).collect(),
        };
        assert_eq!(parse(&write(&long)), Ok(long));
        let empty = pcm(24_000, &[]);
        assert_eq!(parse(&write(&empty)), Ok(empty));
    }

    #[test]
    fn a_written_file_carries_the_ai_label() {
        let file = write(&pcm(24_000, &[1, 2, 3]));
        assert_eq!(
            label(&file),
            Some(("harnessUI".to_owned(), "Made with an AI voice".to_owned()))
        );
        assert_eq!(
            label(&write(&pcm(44_100, &[]))),
            Some((SOFTWARE.to_owned(), AI_COMMENT.to_owned()))
        );
    }

    #[test]
    fn a_written_file_is_fmt_then_the_label_then_data() {
        let file = write(&pcm(32_000, &[7, -7, 300]));
        let chunks = chunks_of(&file);
        let ids: Vec<[u8; 4]> = chunks.iter().map(|(_, id, _)| *id).collect();
        assert_eq!(ids, [*b"fmt ", *b"LIST", *b"data"]);
        // Every chunk starts at an even place, and the file's length is even.
        assert!(chunks.iter().all(|(at, _, _)| at % 2 == 0));
        assert_eq!(file.len() % 2, 0);
        // 16-bit PCM in one channel: what the engine writes.
        assert_eq!(chunks[0].2, ENGINE_WAV[20..36]);
        // The label: `INFO`, then the software and the comment, each ending in a zero byte.
        assert_eq!(
            chunks[1].2,
            [
                b"INFO".as_slice(),
                b"ISFT\x0a\0\0\0harnessUI\0",
                b"ICMT\x16\0\0\0Made with an AI voice\0",
            ]
            .concat()
        );
        assert_eq!(chunks[2].2, [7, 0, 0xf9, 0xff, 0x2c, 0x01]);
        // The rate and the bytes a second follow it.
        let other = chunks_of(&write(&pcm(44_100, &[])));
        assert_eq!(other[0].2[4..8], 44_100u32.to_le_bytes());
        assert_eq!(other[0].2[8..12], 88_200u32.to_le_bytes());
    }

    #[test]
    fn a_chunk_of_odd_size_is_padded_to_an_even_length() {
        let mut out = Vec::new();
        put(&mut out, b"ICMT", b"abc");
        assert_eq!(out, b"ICMT\x03\0\0\0abc\0");
        put(&mut out, b"ISFT", b"ab");
        assert_eq!(out, b"ICMT\x03\0\0\0abc\0ISFT\x02\0\0\0ab");
        put(&mut out, b"data", b"");
        assert_eq!(out.len(), 30);
    }

    // ---- Reading ------------------------------------------------------------------------------

    #[test]
    fn parse_reads_a_clip_from_the_engine() {
        assert_eq!(
            parse(&ENGINE_WAV),
            Ok(pcm(32_000, &[31, -17, 31, -17, 32, -17, 31, -17]))
        );
        // The same file built by hand.
        let built = wave(&[
            format(1, 1, 32_000, 16),
            data(&[31, -17, 31, -17, 32, -17, 31, -17]),
        ]);
        assert_eq!(built, ENGINE_WAV);
    }

    #[test]
    fn two_channels_are_averaged() {
        let stereo = wave(&[
            format(1, 2, 44_100, 16),
            data(&[
                100,
                200,
                -100,
                -200,
                i16::MAX,
                i16::MAX,
                i16::MIN,
                i16::MIN,
                i16::MAX,
                i16::MIN,
                1,
                2,
            ]),
        ]);
        assert_eq!(
            parse(&stereo),
            Ok(pcm(44_100, &[150, -150, i16::MAX, i16::MIN, 0, 1]))
        );
    }

    #[test]
    fn parse_steps_over_other_chunks_and_their_padding() {
        let file = wave(&[
            chunk(b"JUNK", &[9; 7]),
            mono(),
            chunk(b"fact", &4u32.to_le_bytes()),
            chunk(b"LIST", b"INFOISFT\x03\0\0\0ab\0\0"),
            chunk(b"odd ", b"x"),
            data(&[5, -5, 6, -6]),
            chunk(b"LIST", b"INFOICMT\x02\0\0\0z\0"),
        ]);
        assert_eq!(parse(&file), Ok(pcm(24_000, &[5, -5, 6, -6])));
        // A `fmt ` chunk longer than sixteen bytes (with its extension size).
        let mut long_format = mono();
        long_format[4] = 18;
        long_format.extend_from_slice(&[0, 0]);
        assert_eq!(
            parse(&wave(&[long_format, data(&[1, 2])])),
            Ok(pcm(24_000, &[1, 2]))
        );
        // The RIFF size is not relied on: some writers leave it at zero or at all ones.
        for size in [0u32, u32::MAX] {
            let mut file = wave(&[mono(), data(&[1, 2])]);
            file[4..8].copy_from_slice(&size.to_le_bytes());
            assert_eq!(parse(&file), Ok(pcm(24_000, &[1, 2])), "{size:#x}");
        }
    }

    #[test]
    fn a_data_size_of_all_ones_runs_to_the_end_of_the_file() {
        // What the engine writes when it streams its answer: it does not know the length
        // when it writes the header, so both sizes are all ones.
        let mut file = wave(&[mono(), data(&[1, -2, 3])]);
        let size_at = file.len() - 6 - 4;
        file[size_at..size_at + 4].copy_from_slice(&[0xff; 4]);
        file[4..8].copy_from_slice(&[0xff; 4]);
        assert_eq!(parse(&file), Ok(pcm(24_000, &[1, -2, 3])));
        // Half a sample at the end is dropped.
        file.push(0x7f);
        assert_eq!(parse(&file), Ok(pcm(24_000, &[1, -2, 3])));
        // In two channels, so is half a pair.
        let mut stereo = wave(&[format(1, 2, 24_000, 16), data(&[10, 20, 30, 40, 50])]);
        let size_at = stereo.len() - 10 - 4;
        stereo[size_at..size_at + 4].copy_from_slice(&[0xff; 4]);
        assert_eq!(parse(&stereo), Ok(pcm(24_000, &[15, 35])));
    }

    #[test]
    fn a_file_with_no_samples_is_read() {
        assert_eq!(parse(&wave(&[mono(), data(&[])])), Ok(pcm(24_000, &[])));
    }

    #[test]
    fn what_is_not_a_wav_file_is_refused() {
        let webp = [b"RIFF\x04\0\0\0WEBP".as_slice(), &mono(), &data(&[1])].concat();
        let cases: [(&str, Vec<u8>); 7] = [
            ("nothing", Vec::new()),
            ("text", b"not a sound at all, just words".to_vec()),
            ("a short start", b"RIFF\x24\0\0\0WA".to_vec()),
            ("another RIFF file", webp),
            ("a big-endian file", {
                let mut file = wave(&[mono(), data(&[1])]);
                file[..4].copy_from_slice(b"RIFX");
                file
            }),
            ("data before fmt", wave(&[data(&[1]), mono()])),
            (
                "a fmt chunk too short",
                wave(&[chunk(b"fmt ", &[1, 0, 1, 0]), data(&[1])]),
            ),
        ];
        for (name, bytes) in cases {
            assert_eq!(parse(&bytes), Err(WavError::NotWav), "{name}");
            assert_eq!(label(&bytes), None, "{name}");
        }
    }

    #[test]
    fn sound_that_is_not_16_bit_pcm_in_one_or_two_channels_is_unsupported() {
        let cases = [
            ("float", format(3, 1, 24_000, 32)),
            ("compressed", format(0x55, 2, 44_100, 16)),
            ("extensible", format(0xfffe, 2, 48_000, 16)),
            ("8-bit", format(1, 1, 8_000, 8)),
            ("24-bit", format(1, 2, 48_000, 24)),
            ("three channels", format(1, 3, 48_000, 16)),
            ("six channels", format(1, 6, 48_000, 16)),
            ("no channel", format(1, 0, 48_000, 16)),
            ("no rate", format(1, 1, 0, 16)),
        ];
        for (name, format) in cases {
            let result = parse(&wave(&[format, chunk(b"data", &[0; 48])]));
            assert!(
                matches!(result, Err(WavError::Unsupported(what)) if !what.is_empty()),
                "{name}: {result:?}"
            );
        }
        // The extensible form says so by name.
        assert_eq!(
            parse(&wave(&[format(0xfffe, 2, 48_000, 16), data(&[1, 2])])),
            Err(WavError::Unsupported("extensible WAV is not supported"))
        );
    }

    #[test]
    fn a_chunk_that_says_it_is_larger_than_the_file_is_truncated() {
        // Sizes near the top of 32 bits, odd and even, in a chunk before `fmt `.
        for size in [u32::MAX, u32::MAX - 1, 0x8000_0001, 0x7fff_ffff] {
            let mut file = wave(&[chunk(b"LIST", b"INFO"), mono(), data(&[1, 2])]);
            file[16..20].copy_from_slice(&size.to_le_bytes());
            assert_eq!(parse(&file), Err(WavError::Truncated), "{size:#x}");
            assert_eq!(label(&file), None, "{size:#x}");
        }
    }

    #[test]
    fn a_file_cut_short_is_truncated() {
        let whole = wave(&[
            chunk(b"JUNK", &[0; 6]),
            mono(),
            data(&[1, 2, 3, 4, 5, 6, 7, 8]),
        ]);
        assert!(parse(&whole).is_ok());
        // Cut anywhere after the first twelve bytes: inside the first chunk, inside `fmt `,
        // inside the header of `data`, and inside the samples.
        for length in 12..whole.len() {
            assert_eq!(
                parse(&whole[..length]),
                Err(WavError::Truncated),
                "{length} of {} bytes",
                whole.len()
            );
        }
        // No `data` chunk at all.
        assert_eq!(parse(&wave(&[mono()])), Err(WavError::Truncated));
        assert_eq!(
            parse(&wave(&[mono(), chunk(b"LIST", b"INFO")])),
            Err(WavError::Truncated)
        );
    }

    // ---- The label ----------------------------------------------------------------------------

    #[test]
    fn label_reads_the_software_and_the_comment_of_any_wav_file() {
        // After the sound, in another order, among other entries, with odd sizes and no
        // zero byte at the end.
        let info = [
            b"INFO".as_slice(),
            &chunk(b"IART", b"abc"),
            &chunk(b"ICMT", b"A comment"),
            &chunk(b"INAM", b"A name\0"),
            &chunk(b"ISFT", b"Lavf58.76.100\0"),
        ]
        .concat();
        let file = wave(&[mono(), data(&[1, 2]), chunk(b"LIST", &info)]);
        assert_eq!(
            label(&file),
            Some(("Lavf58.76.100".to_owned(), "A comment".to_owned()))
        );
        assert_eq!(parse(&file), Ok(pcm(24_000, &[1, 2])));
        // The padding byte of the last entry, and of the last chunk, may be missing.
        let info = [
            b"INFO".as_slice(),
            &chunk(b"ISFT", b"ab\0"),
            b"ICMT\x03\0\0\0abc",
        ]
        .concat();
        let mut file = wave(&[mono(), data(&[1, 2]), chunk(b"LIST", &info)]);
        assert_eq!(file.pop(), Some(0));
        assert_eq!(label(&file), Some(("ab".to_owned(), "abc".to_owned())));
    }

    #[test]
    fn a_file_without_both_texts_has_no_label() {
        // The engine's own file has no label.
        assert_eq!(label(&ENGINE_WAV), None);
        let with = |list: &[u8]| wave(&[mono(), chunk(b"LIST", list), data(&[1])]);
        let software = chunk(b"ISFT", b"harnessUI\0");
        let comment = chunk(b"ICMT", b"Made with an AI voice\0");
        let list =
            |kind: &[u8; 4], entries: &[&[u8]]| with(&[kind, entries.concat().as_slice()].concat());
        assert_eq!(label(&list(b"INFO", &[&software])), None);
        assert_eq!(label(&list(b"INFO", &[&comment])), None);
        // A list of another kind.
        assert_eq!(label(&list(b"adtl", &[&software, &comment])), None);
        assert_eq!(
            label(&list(b"INFO", &[&software, &comment])),
            Some((SOFTWARE.to_owned(), AI_COMMENT.to_owned()))
        );
    }

    // ---- Silence and joining ------------------------------------------------------------------

    #[test]
    fn silence_is_zeros_for_the_time_asked() {
        assert_eq!(silence(24_000, 0.25), vec![0; 6_000]);
        assert_eq!(silence(24_000, SENTENCE_GAP).len(), 6_000);
        assert_eq!(silence(24_000, PARAGRAPH_GAP).len(), 14_400);
        assert_eq!(silence(32_000, PARAGRAPH_GAP).len(), 19_200);
        assert_eq!(silence(44_100, SENTENCE_GAP).len(), 11_025);
        assert_eq!(silence(44_100, PARAGRAPH_GAP).len(), 26_460);
        assert_eq!(silence(24_000, 0.2).len(), 4_800);
        // Rounded to the nearest sample: an `f32` holds 0.7 as a little less than 0.7.
        assert_eq!(silence(24_000, 0.7).len(), 16_800);
        assert_eq!(silence(22_050, 0.25).len(), 5_513);
        // No time, a time below zero and a time that is not a number give none.
        for seconds in [0.0, -1.0, f32::NAN, f32::NEG_INFINITY, f32::INFINITY] {
            assert_eq!(silence(24_000, seconds), [0i16; 0], "{seconds}");
        }
        assert_eq!(silence(0, 1.0), [0i16; 0]);
    }

    #[test]
    fn silence_is_never_longer_than_a_minute() {
        assert_eq!(silence(24_000, 60.0).len(), 1_440_000);
        assert_eq!(silence(24_000, 61.0).len(), 1_440_000);
        assert_eq!(silence(48_000, 3_600.0).len(), 2_880_000);
        // Nor is it counted at more than 192,000 samples a second, whatever rate a broken
        // file gave: a quarter of a second is then 48,000 samples and a minute 11,520,000.
        assert_eq!(silence(192_000, 0.25).len(), 48_000);
        assert_eq!(silence(u32::MAX, 0.25).len(), 48_000);
        assert_eq!(silence(u32::MAX, f32::MAX).len(), 11_520_000);
        // So joining pieces whose rate is absurd stays small.
        let piece = pcm(u32::MAX, &[1]);
        let joined = join(&[(piece.clone(), false), (piece, false)]).unwrap();
        assert_eq!(joined.samples.len(), 1 + 48_000 + 1);
    }

    #[test]
    fn join_puts_silence_between_pieces() {
        let (a, b, c) = (
            pcm(24_000, &[1, 2, 3]),
            pcm(24_000, &[-4, -5]),
            pcm(24_000, &[6]),
        );
        let joined = join(&[(a, false), (b, true), (c, false)]).unwrap();
        assert_eq!(joined.rate, 24_000);
        // 0.25 seconds after a sentence, 0.6 seconds after a paragraph.
        let expected = [
            vec![1, 2, 3],
            vec![0; 6_000],
            vec![-4, -5],
            vec![0; 14_400],
            vec![6],
        ]
        .concat();
        assert_eq!(joined.samples, expected);
    }

    #[test]
    fn join_adds_no_silence_after_the_last_piece() {
        let a = pcm(32_000, &[1, 2, 3]);
        assert_eq!(join(&[(a.clone(), false)]), Ok(a.clone()));
        assert_eq!(join(&[(a.clone(), true)]), Ok(a.clone()));
        let joined = join(&[(a.clone(), true), (a, true)]).unwrap();
        assert_eq!(joined.samples.len(), 3 + 19_200 + 3);
        assert_eq!(joined.samples[joined.samples.len() - 3..], [1, 2, 3]);
    }

    #[test]
    fn join_refuses_mixed_rates_and_no_pieces() {
        let result = join(&[
            (pcm(24_000, &[1]), false),
            (pcm(24_000, &[2]), false),
            (pcm(32_000, &[3]), false),
        ]);
        assert_eq!(
            result,
            Err(WavError::Unsupported(
                "the pieces have different sample rates"
            ))
        );
        assert_eq!(join(&[]), Err(WavError::Unsupported("there are no pieces")));
    }

    // ---- Errors -------------------------------------------------------------------------------

    #[test]
    fn errors_say_what_is_wrong() {
        assert_eq!(WavError::NotWav.to_string(), "the sound is not a WAV file");
        assert_eq!(WavError::Truncated.to_string(), "the WAV file is cut short");
        assert_eq!(
            WavError::Unsupported("it is not 16-bit").to_string(),
            "the sound cannot be used: it is not 16-bit"
        );
    }

    #[test]
    fn streaming_wav_writer_matches_join_and_keeps_ai_label() {
        let dir = tempfile::tempdir().unwrap();
        let a_path = dir.path().join("a.wav");
        let b_path = dir.path().join("b.wav");
        let out_path = dir.path().join("out.wav");

        let a = pcm(24_000, &[10, -20, 30, -40]);
        let b = pcm(24_000, &[50, 60]);
        std::fs::write(&a_path, write(&a)).unwrap();
        std::fs::write(&b_path, write(&b)).unwrap();

        let file = std::fs::File::create(&out_path).unwrap();
        let mut writer = WavWriter::new(file, 24_000).unwrap();
        assert_eq!(writer.rate(), 24_000);
        assert_eq!(writer.append_wav_file(&a_path).unwrap(), 4);
        writer.write_silence(PARAGRAPH_GAP).unwrap();
        assert_eq!(writer.append_wav_file(&b_path).unwrap(), 2);
        let data_bytes = writer.finish().unwrap();

        let bytes = std::fs::read(&out_path).unwrap();
        assert_eq!(
            label(&bytes),
            Some((SOFTWARE.to_owned(), AI_COMMENT.to_owned()))
        );
        let parsed = parse(&bytes).unwrap();
        let expected = join(&[(a, true), (b, false)]).unwrap();
        assert_eq!(parsed, expected);
        assert_eq!(data_bytes, (expected.samples.len() * 2) as u64);
    }

    #[test]
    fn append_wav_file_rejects_truncated_data_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let bad_path = dir.path().join("trunc.wav");
        let out_path = dir.path().join("out.wav");
        let valid = write(&pcm(24_000, &[1, 2, 3, 4, 5, 6, 7, 8]));
        // Drop trailing bytes so declared data chunk size exceeds actual bytes.
        std::fs::write(&bad_path, &valid[..valid.len() - 6]).unwrap();
        let mut writer = WavWriter::new(std::fs::File::create(&out_path).unwrap(), 24_000).unwrap();
        let err = writer.append_wav_file(&bad_path).unwrap_err();
        assert!(matches!(err, StreamWavError::Wav(WavError::Truncated)));
    }
}
