//! Image attachments (ARCHITECTURE.md 8.6, M2): validated, stored once by content hash
//! under the local data folder, referenced from message content by attachment id, and
//! sent to the model as base64 data URIs (never as file or http URLs).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};
use tokio::sync::{OwnedRwLockWriteGuard, RwLock};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Largest image accepted (decoded bytes).
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
/// Images per message.
pub const MAX_IMAGES: usize = 8;

/// An image sent from the composer, or (0.1.0) a Studio picture on its way to it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInput {
    pub mime: String,
    pub file_name: String,
    /// Base64 of the bytes (no data: prefix).
    pub data: String,
}

/// The picture types the composer takes: PNG, JPEG, GIF and WebP. A Studio picture goes to a
/// chat or a prompt only as one of these (`studio::actions::for_chat`).
pub(crate) const PICTURE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Checks the bytes really are the claimed image type (magic numbers), so a renamed
/// file cannot be passed off as an image. Only [`PICTURE_TYPES`] count; the magic numbers
/// are Studio's ([`crate::studio::gallery::sniff_media`]).
pub(crate) fn sniff(mime: &str, bytes: &[u8]) -> bool {
    PICTURE_TYPES.contains(&mime) && crate::studio::gallery::sniff_media(bytes) == Some(mime)
}

fn extension(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        _ => "webp",
    }
}

/// [0.0.6] Widest or tallest WebP picture turned into JPEG or PNG, in pixels.
const MAX_PICTURE_SIDE: u32 = 8_192;
/// [0.0.6] Most memory the WebP decoder may set aside for one picture's pixels: 128 MiB, a
/// 33-megapixel picture with see-through parts or a 44-megapixel one without. This bounds
/// the decoded picture only. The decoder's own tables are not counted (a 4 MB crafted file
/// can make them take over a gigabyte), which is why decoding runs in the picture worker,
/// under [`PICTURE_WORKER_MEMORY`].
const MAX_PICTURE_DECODE_BYTES: u64 = 128 * 1024 * 1024;
/// [0.0.6] JPEG quality for a WebP picture without see-through parts.
const JPEG_QUALITY: u8 = 90;

/// [0.0.6] Hidden command-line flag that turns the app binary into the picture worker
/// ([`picture_worker_main`]).
pub const PICTURE_WORKER_FLAG: &str = "--internal-picture-worker";
/// [0.0.6] Memory the picture worker may use, its own program and libraries included (about
/// 320 MB of address space for the debug build on Linux); the largest picture the limits
/// let through takes about 300 MB more.
const PICTURE_WORKER_MEMORY: u64 = 1024 * 1024 * 1024;
/// [0.0.6] How long the picture worker may take for one picture.
const PICTURE_WORKER_TIMEOUT: Duration = Duration::from_secs(60);
/// [0.0.6] Starts the converted picture on the worker's output; anything written before it
/// (a test harness's own lines) is skipped.
const PICTURE_MARK: &[u8] = b"@@harness-picture-worker@@\n";
/// [0.0.6] Output skipped before [`PICTURE_MARK`] at most, in bytes.
const PICTURE_PREAMBLE: usize = 4096;
/// [0.0.6] The worker's error output kept for the details, in bytes.
const PICTURE_ERROR_TAIL: usize = 4096;
/// [0.0.6] The worker's exit code when the converted picture would be larger than
/// [`MAX_IMAGE_BYTES`].
const PICTURE_TOO_LARGE_EXIT: i32 = 3;

/// [0.1.0 Studio] Argument after [`PICTURE_WORKER_FLAG`] that makes the picture worker make
/// a Studio thumbnail ([`thumbnail`]) instead of turning a WebP picture into JPEG or PNG.
pub const THUMB_MODE: &str = "thumb";
/// [0.1.0 Studio] Longest side of a Studio thumbnail, in pixels.
pub const THUMB_SIDE: u32 = 512;
/// [0.1.0 Studio] Largest picture the worker takes for a thumbnail, in bytes: Studio's cap
/// for one picture.
const MAX_THUMB_INPUT_BYTES: usize = 50 * 1024 * 1024;
/// [0.1.0 Studio] JPEG quality of a thumbnail.
const THUMB_JPEG_QUALITY: u8 = 80;

/// [0.0.6] What the user is told when a WebP picture cannot be turned into JPEG or PNG
/// (broken, larger than the limits, or too slow); what went wrong is in the details.
fn unreadable_picture(details: impl Into<String>) -> AppError {
    AppError::new(
        "picture_unreadable",
        "This picture could not be read.",
        "Try a PNG or JPEG.",
        details,
    )
}

/// [0.0.6] What the user is told when a WebP picture would be larger than
/// [`MAX_IMAGE_BYTES`] once turned into JPEG or PNG.
fn picture_too_large(file_name: &str) -> AppError {
    AppError::new(
        "picture_too_large",
        format!(
            "{file_name} is larger than {} MB once it is turned into a picture the model can read.",
            MAX_IMAGE_BYTES / (1024 * 1024)
        ),
        "Try a smaller picture.",
        String::new(),
    )
}

/// [0.0.6] Whether every picture header in a WebP file, its own and each animation frame's,
/// claims at most [`MAX_PICTURE_SIDE`] pixels a side. The decoder checks the limits against
/// the canvas only, but sizes its buffers from each frame's own header, so a small canvas
/// holding a frame that claims 16,383 x 16,383 pixels would cost about 400 MB before it is
/// refused. A header cut short counts as too large.
fn webp_sides_within_limits(bytes: &[u8]) -> bool {
    fn side_ok(side: u32) -> bool {
        side <= MAX_PICTURE_SIDE
    }
    fn chunks_ok(mut data: &[u8], in_frame: bool) -> bool {
        while data.len() >= 8 {
            let size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
            let body = &data[8..];
            let body = &body[..size.min(body.len())];
            let ok = match &data[..4] {
                b"VP8 " => {
                    body.len() >= 10
                        && side_ok(u32::from(u16::from_le_bytes([body[6], body[7]]) & 0x3FFF))
                        && side_ok(u32::from(u16::from_le_bytes([body[8], body[9]]) & 0x3FFF))
                }
                b"VP8L" => {
                    body.len() >= 5 && {
                        let header = u32::from_le_bytes([body[1], body[2], body[3], body[4]]);
                        side_ok((header & 0x3FFF) + 1) && side_ok(((header >> 14) & 0x3FFF) + 1)
                    }
                }
                // A frame's picture follows its 16-byte frame header.
                b"ANMF" if !in_frame => body.len() < 16 || chunks_ok(&body[16..], true),
                _ => true,
            };
            if !ok {
                return false;
            }
            // Each chunk is padded to an even size.
            let next = size.saturating_add(8).saturating_add(size & 1);
            if next >= data.len() {
                break;
            }
            data = &data[next..];
        }
        true
    }
    bytes.len() >= 12 && chunks_ok(&bytes[12..], false)
}

/// [0.0.6] Why a WebP picture was not turned into JPEG or PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotConverted {
    /// Broken, larger than the decoding limits, too slow, or the worker failed: what went
    /// wrong, for the details.
    Unreadable(String),
    /// Larger than [`MAX_IMAGE_BYTES`] once converted.
    TooLarge,
}

/// [0.0.6] Encoded bytes up to a cap: a write past it fails, so a picture that would be too
/// large stops being encoded as soon as it is.
struct CappedOutput {
    bytes: Vec<u8>,
    cap: usize,
    over: bool,
}

impl std::io::Write for CappedOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.bytes.len().saturating_add(buf.len()) > self.cap {
            self.over = true;
            return Err(std::io::Error::other("the picture is too large"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// [0.0.6] A WebP picture decoded (the first frame of an animation) within limits: at most
/// [`MAX_PICTURE_SIDE`] pixels a side, the canvas and every frame
/// ([`webp_sides_within_limits`]), and [`MAX_PICTURE_DECODE_BYTES`] for the pixels. Pure
/// Rust (the `image` crate's WebP decoder). The limits do not bound the decoder's own
/// tables, so this runs only in the picture worker ([`picture_worker_main`]).
fn decode_webp(bytes: &[u8]) -> image::ImageResult<image::DynamicImage> {
    use image::error::{LimitError, LimitErrorKind};
    if !webp_sides_within_limits(bytes) {
        return Err(image::ImageError::Limits(LimitError::from_kind(
            LimitErrorKind::DimensionError,
        )));
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::WebP);
    reader.limits(picture_limits());
    reader.decode()
}

/// [0.0.6] The decoder's limits for one picture: at most [`MAX_PICTURE_SIDE`] pixels a side
/// and [`MAX_PICTURE_DECODE_BYTES`] for the pixels.
fn picture_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    limits.max_alloc = Some(MAX_PICTURE_DECODE_BYTES);
    limits
}

/// [0.0.6] A decoded picture as the model gets it, at most `cap` bytes: JPEG at quality
/// [`JPEG_QUALITY`] when every pixel is opaque (a photo is many times smaller than as PNG),
/// PNG when some are see-through.
fn encode_for_model(picture: image::DynamicImage, cap: usize) -> Result<Vec<u8>, NotConverted> {
    use image::ImageEncoder;
    let (width, height) = (picture.width(), picture.height());
    let opaque = match picture.as_rgba8() {
        Some(rgba) => rgba.pixels().all(|p| p.0[3] == u8::MAX),
        None => !picture.color().has_alpha(),
    };
    let mut out = CappedOutput {
        bytes: Vec::new(),
        cap,
        over: false,
    };
    let encoded = if opaque {
        let rgb = picture.into_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY).write_image(
            rgb.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
    } else {
        let rgba = picture.into_rgba8();
        image::codecs::png::PngEncoder::new(&mut out).write_image(
            rgba.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
    };
    match encoded {
        Ok(()) => Ok(out.bytes),
        Err(_) if out.over => Err(NotConverted::TooLarge),
        Err(e) => Err(NotConverted::Unreadable(e.to_string())),
    }
}

/// [0.0.6] A WebP picture as JPEG or PNG, at most [`MAX_IMAGE_BYTES`] ([`decode_webp`],
/// [`encode_for_model`]). Runs only in the picture worker.
fn webp_for_model(bytes: &[u8]) -> Result<Vec<u8>, NotConverted> {
    let picture = decode_webp(bytes).map_err(|e| NotConverted::Unreadable(e.to_string()))?;
    encode_for_model(picture, MAX_IMAGE_BYTES)
}

/// [0.1.0 Studio] A PNG, JPEG or WebP picture decoded within the limits
/// ([`picture_limits`]; a WebP picture through [`decode_webp`], with its frame checks), the
/// first frame of an animation. Anything else, GIF and SVG included, is refused. Runs only
/// in the picture worker.
fn decode_for_thumbnail(bytes: &[u8]) -> Result<image::DynamicImage, NotConverted> {
    let unreadable = |e: image::ImageError| NotConverted::Unreadable(e.to_string());
    let format = match crate::studio::gallery::sniff_media(bytes) {
        Some("image/png") => image::ImageFormat::Png,
        Some("image/jpeg") => image::ImageFormat::Jpeg,
        Some("image/webp") => return decode_webp(bytes).map_err(unreadable),
        _ => {
            return Err(NotConverted::Unreadable(
                "only PNG, JPEG and WebP pictures get a thumbnail".into(),
            ));
        }
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    reader.limits(picture_limits());
    reader.decode().map_err(unreadable)
}

/// [0.1.0 Studio] A thumbnail's size for a picture of `width` x `height` pixels: the longest
/// side [`THUMB_SIDE`] and the shape kept, never larger than the picture, never under one
/// pixel a side.
fn thumb_sides(width: u32, height: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= THUMB_SIDE {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled =
            (u64::from(side) * u64::from(THUMB_SIDE) + u64::from(longest) / 2) / u64::from(longest);
        u32::try_from(scaled).unwrap_or(THUMB_SIDE).max(1)
    };
    (scale(width), scale(height))
}

/// [0.1.0 Studio] A decoded picture without see-through parts, as JPEG holds it: those parts
/// are shown on white.
fn on_white(picture: image::DynamicImage) -> image::RgbImage {
    if !picture.color().has_alpha() {
        return picture.into_rgb8();
    }
    let rgba = picture.into_rgba8();
    image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let a = u16::from(a);
        let blend = |c: u8| ((u16::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        image::Rgb([blend(r), blend(g), blend(b)])
    })
}

/// [0.1.0 Studio] A Studio thumbnail: a PNG, JPEG or WebP picture
/// ([`decode_for_thumbnail`]) made at most [`THUMB_SIDE`] pixels a side
/// ([`thumb_sides`], `image::imageops::thumbnail`) and written as JPEG at quality
/// [`THUMB_JPEG_QUALITY`]. GIF and SVG get none (the gallery shows the original). Runs only
/// in the picture worker.
pub(crate) fn thumbnail(bytes: &[u8]) -> Result<Vec<u8>, NotConverted> {
    use image::ImageEncoder;
    let picture = on_white(decode_for_thumbnail(bytes)?);
    let (width, height) = thumb_sides(picture.width(), picture.height());
    let small = if (width, height) == picture.dimensions() {
        picture
    } else {
        image::imageops::thumbnail(&picture, width, height)
    };
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, THUMB_JPEG_QUALITY)
        .write_image(
            small.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| NotConverted::Unreadable(e.to_string()))?;
    Ok(out)
}

/// [0.0.6] The picture worker's entry point (`main.rs`), with the argument after
/// [`PICTURE_WORKER_FLAG`] as `mode`. It caps its own memory ([`PICTURE_WORKER_MEMORY`])
/// before anything else, then reads one picture from stdin and writes [`PICTURE_MARK`] and
/// the result to stdout. Without a mode the picture is WebP (at most [`MAX_IMAGE_BYTES`])
/// and the result JPEG or PNG ([`webp_for_model`]); with [`THUMB_MODE`] the picture is PNG,
/// JPEG or WebP (at most [`MAX_THUMB_INPUT_BYTES`]) and the result its thumbnail
/// ([`thumbnail`]). Never returns. Exits with 0 on success, [`PICTURE_TOO_LARGE_EXIT`] when
/// the result would be too large, and 2 when the picture cannot be read or the mode is
/// unknown, with the reason on stderr. A failed allocation aborts it.
pub fn picture_worker_main(mode: Option<&str>) -> ! {
    use std::io::{Read, Write};
    tools::pdf::limit_own_memory(PICTURE_WORKER_MEMORY);
    let thumb = match mode {
        None => false,
        Some(THUMB_MODE) => true,
        Some(_) => {
            eprintln!("unknown picture worker mode");
            std::process::exit(2);
        }
    };
    let most = if thumb {
        MAX_THUMB_INPUT_BYTES
    } else {
        MAX_IMAGE_BYTES
    };
    let mut input = Vec::new();
    let read = std::io::stdin()
        .lock()
        .take(most as u64 + 1)
        .read_to_end(&mut input);
    if read.is_err() || input.len() > most {
        eprintln!("the picture could not be read whole");
        std::process::exit(2);
    }
    let work = || {
        if thumb {
            thumbnail(&input)
        } else {
            webp_for_model(&input)
        }
    };
    match std::panic::catch_unwind(work) {
        Ok(Ok(picture)) => {
            let mut out = std::io::stdout().lock();
            let written = out
                .write_all(PICTURE_MARK)
                .and_then(|()| out.write_all(&picture))
                .and_then(|()| out.flush());
            std::process::exit(if written.is_ok() { 0 } else { 2 })
        }
        Ok(Err(NotConverted::TooLarge)) => std::process::exit(PICTURE_TOO_LARGE_EXIT),
        Ok(Err(NotConverted::Unreadable(why))) => {
            eprintln!("{why}");
            std::process::exit(2)
        }
        // The panic message is already on stderr.
        Err(_) => std::process::exit(2),
    }
}

/// [0.0.6] How the app starts the picture worker: its own binary with
/// [`PICTURE_WORKER_FLAG`] and no other argument ([`THUMB_MODE`] after it for Studio's
/// thumbnails), through the runtime spawn module; the picture goes in on stdin and comes
/// back on stdout. Tests start their own binary instead.
#[derive(Debug, Clone)]
pub(crate) struct PictureWorker {
    program: PathBuf,
    args: Vec<std::ffi::OsString>,
    env: runtime::EnvSpec,
    timeout: Duration,
    /// Largest converted picture taken from the worker, in bytes.
    max_output: usize,
}

impl PictureWorker {
    /// The app's own binary as the worker. Without its path the worker cannot start, and
    /// the picture counts as unreadable.
    pub(crate) fn app() -> Self {
        Self::of(std::env::current_exe().unwrap_or_default())
    }

    fn of(program: PathBuf) -> Self {
        Self {
            program,
            args: vec![PICTURE_WORKER_FLAG.into()],
            env: runtime::EnvSpec::minimal(),
            timeout: PICTURE_WORKER_TIMEOUT,
            max_output: MAX_IMAGE_BYTES,
        }
    }

    /// [0.1.0 Studio] The app's own binary as the worker in thumbnail mode
    /// ([`THUMB_MODE`] after the flag).
    pub(crate) fn thumbs() -> Self {
        let mut worker = Self::app();
        worker.args.push(THUMB_MODE.into());
        worker
    }

    /// `webp` as JPEG or PNG, with its MIME type, turned in a worker process
    /// ([`picture_worker_main`]), so a crafted file can cost the app neither its memory
    /// nor its life. A worker that fails, aborts or takes longer than its time is killed
    /// with its process tree, and the picture counts as unreadable.
    pub(crate) async fn convert(&self, webp: &[u8]) -> Result<(String, Vec<u8>), NotConverted> {
        let picture = self
            .run(webp, "turning the picture into JPEG or PNG took too long")
            .await?;
        let mime = if sniff("image/png", &picture) {
            "image/png"
        } else if sniff("image/jpeg", &picture) {
            "image/jpeg"
        } else {
            return Err(NotConverted::Unreadable(
                "the picture worker gave no picture".into(),
            ));
        };
        Ok((mime.to_owned(), picture))
    }

    /// [0.1.0 Studio] A PNG, JPEG or WebP picture's thumbnail, a JPEG at most
    /// [`THUMB_SIDE`] pixels a side, made in a worker process started by [`Self::thumbs`]
    /// ([`thumbnail`]), as safely as [`Self::convert`]. GIF, SVG and a picture that cannot
    /// be read get none.
    pub(crate) async fn thumbnail(&self, bytes: &[u8]) -> Result<Vec<u8>, NotConverted> {
        let jpeg = self
            .run(bytes, "making the thumbnail took too long")
            .await?;
        if !sniff("image/jpeg", &jpeg) {
            return Err(NotConverted::Unreadable(
                "the picture worker gave no thumbnail".into(),
            ));
        }
        Ok(jpeg)
    }

    /// Runs the worker on `input` and returns what it wrote after [`PICTURE_MARK`], at most
    /// `max_output` bytes. A worker that fails, aborts or takes longer than its time
    /// (`too_slow` is then the reason) is killed with its process tree.
    async fn run(&self, input: &[u8], too_slow: &str) -> Result<Vec<u8>, NotConverted> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let failed = NotConverted::Unreadable;
        let cwd = self
            .program
            .parent()
            .map_or_else(std::env::temp_dir, Path::to_path_buf);
        let spec = runtime::SpawnSpec::new(&self.program, cwd)
            .args(self.args.iter().cloned())
            .env(self.env.clone())
            .stdin(runtime::StdioMode::Piped)
            .stdout(runtime::StdioMode::Piped)
            .stderr(runtime::StdioMode::Piped);
        let mut child = runtime::spawn(spec)
            .map_err(|e| failed(format!("the picture worker could not start: {e}")))?;
        let (Some(mut stdin), Some(stdout), Some(stderr)) =
            (child.take_stdin(), child.take_stdout(), child.take_stderr())
        else {
            return Err(failed("the picture worker could not be reached".into()));
        };
        let most = PICTURE_PREAMBLE + PICTURE_MARK.len() + self.max_output + 1;
        let work = async {
            let write = async move {
                // A worker that stops early closes its end; its exit code says why.
                let _ = stdin.write_all(input).await;
            };
            // Reading stops after `most` bytes and closes the pipe, so a worker that writes
            // more fails instead of waiting.
            let output = async move {
                let mut out = Vec::new();
                let _ = stdout.take(most as u64).read_to_end(&mut out).await;
                out
            };
            let errors = async move {
                let mut err = Vec::new();
                let _ = stderr
                    .take(PICTURE_ERROR_TAIL as u64)
                    .read_to_end(&mut err)
                    .await;
                err
            };
            let ((), out, err) = tokio::join!(write, output, errors);
            (out, err, child.wait().await)
        };
        let (mut out, err, status) = tokio::time::timeout(self.timeout, work)
            .await
            .map_err(|_| failed(too_slow.to_owned()))?;
        let status = status.map_err(|e| failed(format!("the picture worker was lost: {e}")))?;
        if out.len() >= most || status.code() == Some(PICTURE_TOO_LARGE_EXIT) {
            return Err(NotConverted::TooLarge);
        }
        if !status.success() {
            let why = String::from_utf8_lossy(&err).trim().to_owned();
            return Err(failed(if why.is_empty() {
                format!("the picture worker stopped ({status})")
            } else {
                why
            }));
        }
        let start = out
            .windows(PICTURE_MARK.len())
            .take(PICTURE_PREAMBLE + 1)
            .position(|w| w == PICTURE_MARK)
            .ok_or_else(|| failed("the picture worker gave no picture".into()))?;
        let picture = out.split_off(start + PICTURE_MARK.len());
        if picture.len() > self.max_output {
            return Err(NotConverted::TooLarge);
        }
        Ok(picture)
    }
}

/// [0.0.6] A picture's MIME type and bytes as the model gets them. llama-server reads WebP
/// only through ffmpeg, which the app never lets it start (`--video-ffmpeg-dir` is a fixed
/// empty folder), so a WebP picture becomes JPEG or PNG in the picture worker
/// ([`PictureWorker::convert`]); PNG, JPEG and GIF are kept byte for byte.
async fn picture_for_model(
    worker: &PictureWorker,
    mime: String,
    bytes: Vec<u8>,
) -> Result<(String, Vec<u8>), NotConverted> {
    if mime != "image/webp" {
        return Ok((mime, bytes));
    }
    worker.convert(&bytes).await
}

/// [0.0.6] What the model gets instead of a stored or tool WebP picture that cannot be
/// turned into JPEG or PNG.
const PICTURE_LEFT_OUT: &str = "[a WebP picture could not be read and was left out]";
/// [0.0.6] As [`PICTURE_LEFT_OUT`], for a picture too large once turned into JPEG or PNG.
const PICTURE_LEFT_OUT_TOO_LARGE: &str =
    "[a WebP picture was left out: it is larger than 20 MB as JPEG or PNG]";
/// [0.0.6 webp-other-paths, last round] What the model gets instead of data labelled WebP
/// that is neither WebP nor PNG, JPEG or GIF by its first bytes.
const PICTURE_UNKNOWN_LEFT_OUT: &str = "[a picture could not be read and was left out]";

/// [0.0.6 webp-other-paths] Whether base64 `data` holds a WebP file, read from its first 12
/// bytes (whitespace skipped). llama-server goes by a picture's bytes, not by the type it is
/// given, so a WebP picture labelled PNG or JPEG fails there as surely as one labelled WebP.
pub(crate) fn base64_is_webp(data: &str) -> bool {
    let head: String = data
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .take(16)
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(head)
        .is_ok_and(|b| b.len() == 12 && b.starts_with(b"RIFF") && b.ends_with(b"WEBP"))
}

/// [0.0.6 webp-other-paths, final round] The type a PNG, JPEG or GIF picture really is,
/// read from the first bytes of its base64 (whitespace skipped) as [`sniff`] reads them.
fn base64_picture_type(data: &str) -> Option<&'static str> {
    let head: String = data
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .take(16)
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(head)
        .ok()?;
    ["image/png", "image/jpeg", "image/gif"]
        .into_iter()
        .find(|mime| sniff(mime, &bytes))
}

/// [0.0.6] A picture from a tool or stored inline in a chat, as the model gets it.
enum InlinePicture {
    /// Not labelled WebP and not a WebP file by its first bytes: sent as it is (data that is
    /// not base64 is replaced by the agent with its own note). Data labelled WebP that is not
    /// a WebP file is [`Self::Relabel`] or [`Self::LeftOut`], never this.
    Keep,
    /// A PNG, JPEG or GIF picture labelled WebP: sent as it is, under the type it really is.
    /// Other data labelled WebP is [`Self::LeftOut`] instead.
    Relabel(&'static str),
    /// The MIME type and base64 of the picture as JPEG or PNG.
    Converted(String, String),
    /// The note sent instead: llama-server refuses a whole request holding a picture it
    /// cannot read, and the picture would be sent again with every later request.
    LeftOut(&'static str),
}

/// Decided by the picture's bytes, not by its type, as llama-server reads it: a WebP file
/// becomes JPEG or PNG (or the note, when it cannot be read), anything else goes as it is.
/// [last round] Data labelled WebP that is no picture type llama-server reads is left out
/// with the general note, since nothing here can make it readable.
async fn inline_picture(worker: &PictureWorker, mime: &str, data_base64: &str) -> InlinePicture {
    if !base64_is_webp(data_base64) {
        if !mime.trim().eq_ignore_ascii_case("image/webp") {
            return InlinePicture::Keep;
        }
        return match base64_picture_type(data_base64) {
            Some(real) => InlinePicture::Relabel(real),
            None => InlinePicture::LeftOut(PICTURE_UNKNOWN_LEFT_OUT),
        };
    }
    let compact: String = data_base64
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(compact) else {
        return InlinePicture::Keep;
    };
    match worker.convert(&bytes).await {
        Ok((mime, picture)) => InlinePicture::Converted(
            mime,
            base64::engine::general_purpose::STANDARD.encode(picture),
        ),
        Err(NotConverted::TooLarge) => InlinePicture::LeftOut(PICTURE_LEFT_OUT_TOO_LARGE),
        Err(NotConverted::Unreadable(_)) => InlinePicture::LeftOut(PICTURE_LEFT_OUT),
    }
}

/// [0.0.6] The pictures in a tool's output as the model gets them ([`inline_picture`]):
/// called after every tool call (`turns.rs`), so the chat stores them that way too.
pub async fn tool_pictures_for_model(out: &mut mcp_host::ToolOutput) {
    tool_pictures_with(&PictureWorker::app(), out).await;
}

async fn tool_pictures_with(worker: &PictureWorker, out: &mut mcp_host::ToolOutput) {
    for block in &mut out.content {
        let mcp_host::Content::Image { mime, data_base64 } = block else {
            continue;
        };
        match inline_picture(worker, mime, data_base64).await {
            InlinePicture::Keep => {}
            InlinePicture::Relabel(real) => *mime = real.to_owned(),
            InlinePicture::Converted(new_mime, data) => {
                *mime = new_mime;
                *data_base64 = data;
            }
            InlinePicture::LeftOut(note) => {
                *block = mcp_host::Content::Text {
                    text: note.to_owned(),
                };
            }
        }
    }
}

/// [0.0.6] The pictures stored in a chat message, inline or in tool results, as the model
/// gets them ([`inline_picture`]): chats from earlier versions can hold WebP pictures, which
/// would make every later request in the chat fail (`turns.rs` `history_of`). Pictures
/// attached from the composer go through [`load_base64`].
pub async fn stored_pictures_for_model(parts: &mut [agent::history::Part]) {
    stored_pictures_with(&PictureWorker::app(), parts).await;
}

async fn stored_pictures_with(worker: &PictureWorker, parts: &mut [agent::history::Part]) {
    use agent::history::Part;
    for part in parts.iter_mut() {
        match part {
            Part::Image { mime, data_base64 } => {
                match inline_picture(worker, mime, data_base64).await {
                    InlinePicture::Keep => {}
                    InlinePicture::Relabel(real) => *mime = real.to_owned(),
                    InlinePicture::Converted(new_mime, data) => {
                        *mime = new_mime;
                        *data_base64 = data;
                    }
                    InlinePicture::LeftOut(note) => *part = Part::Text(note.to_owned()),
                }
            }
            Part::ToolResult(result) => {
                let mut kept = Vec::new();
                for (mime, data) in std::mem::take(&mut result.images) {
                    match inline_picture(worker, &mime, &data).await {
                        InlinePicture::Keep => kept.push((mime, data)),
                        InlinePicture::Relabel(real) => kept.push((real.to_owned(), data)),
                        InlinePicture::Converted(new_mime, data) => kept.push((new_mime, data)),
                        InlinePicture::LeftOut(note) => {
                            if !result.text.is_empty() {
                                result.text.push('\n');
                            }
                            result.text.push_str(note);
                        }
                    }
                }
                result.images = kept;
            }
            _ => {}
        }
    }
}

/// A composer picture checked (its size, and that its bytes really are the type it claims)
/// and in the form it is stored and sent: its MIME type, file extension and bytes. [0.0.6] A
/// WebP picture comes back as JPEG or PNG ([`picture_for_model`]). Studio's added pictures
/// pass the same checks (`studio::gallery::Gallery::add_ref`).
pub(crate) async fn checked_picture(
    worker: &PictureWorker,
    img: &ImageInput,
) -> AppResult<(String, &'static str, Vec<u8>)> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(img.data.as_bytes())
        .map_err(|_| AppError::bad_request("An attached image could not be read."))?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(AppError::bad_request(format!(
            "{} is larger than {} MB.",
            img.file_name,
            MAX_IMAGE_BYTES / (1024 * 1024)
        )));
    }
    if !sniff(&img.mime, &bytes) {
        return Err(AppError::bad_request(format!(
            "{} is not a PNG, JPEG, GIF or WebP image.",
            img.file_name
        )));
    }
    let (mime, bytes) = picture_for_model(worker, img.mime.clone(), bytes)
        .await
        .map_err(|e| match e {
            NotConverted::Unreadable(why) => unreadable_picture(why),
            NotConverted::TooLarge => picture_too_large(&img.file_name),
        })?;
    let ext = extension(&mime);
    Ok((mime, ext, bytes))
}

/// The app's attachments folder, made if it is missing.
pub(crate) fn store_dir(app: &AppHandle) -> AppResult<PathBuf> {
    let dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| AppError::internal(e.to_string()))?
        .join("attachments");
    std::fs::create_dir_all(&dir).map_err(|e| AppError::internal(e.to_string()))?;
    Ok(dir)
}

/// Validates and stores the images; returns the content parts for the message.
pub async fn save_images(
    app: &AppHandle,
    state: &AppState,
    chat_id: store::ChatId,
    images: &[ImageInput],
) -> AppResult<Vec<serde_json::Value>> {
    if images.len() > MAX_IMAGES {
        return Err(AppError::bad_request(format!(
            "Attach at most {MAX_IMAGES} images to one message."
        )));
    }
    let dir = store_dir(app)?;
    save_images_in(&state.store, &dir, &PictureWorker::app(), chat_id, images).await
}

/// [`save_images`] in the attachments folder `dir`, pictures converted by `worker`. Task M1:
/// all or nothing: when one picture is refused, the ones saved before it are taken back.
async fn save_images_in(
    store: &store::Store,
    dir: &std::path::Path,
    worker: &PictureWorker,
    chat_id: store::ChatId,
    images: &[ImageInput],
) -> AppResult<Vec<serde_json::Value>> {
    let mut parts = Vec::new();
    for img in images {
        match save_image(store, dir, worker, chat_id, img).await {
            Ok(part) => parts.push(part),
            Err(e) => {
                take_back(store, &parts).await;
                return Err(e);
            }
        }
    }
    Ok(parts)
}

/// One picture of [`save_images_in`]; returns its content part.
async fn save_image(
    store: &store::Store,
    dir: &std::path::Path,
    worker: &PictureWorker,
    chat_id: store::ChatId,
    img: &ImageInput,
) -> AppResult<serde_json::Value> {
    let (mime, ext, bytes) = checked_picture(worker, img).await?;
    let sha: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let path = dir.join(format!("{sha}.{ext}"));
    let saving = file_lock(&path).read_owned().await;
    let (written, bytes) = write_new_off_thread(path.clone(), bytes).await?;
    let name: String = img
        .file_name
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let id = store
        .insert_attachment(store::NewAttachment {
            chat_id,
            sha256: sha,
            mime,
            file_name: name,
            size_bytes: bytes.len() as u64,
            bytes_path: path.display().to_string(),
            extracted_text: None,
        })
        .await;
    let id = match id {
        Ok(id) => id,
        Err(e) => {
            drop(saving);
            forget_written(store, &path, written).await;
            return Err(e.into());
        }
    };
    Ok(serde_json::json!({ "type": "image", "attachment_id": id.0 }))
}

/// [`write_new`] on a thread for blocking work, so a synced write of up to 32 MB never holds
/// one of the async runtime's few threads (Task RW3). The bytes come back with the answer.
async fn write_new_off_thread(
    path: std::path::PathBuf,
    bytes: Vec<u8>,
) -> AppResult<(bool, Vec<u8>)> {
    tokio::task::spawn_blocking(move || write_new(&path, &bytes).map(|written| (written, bytes)))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

/// Writes `bytes` to `path` (under another name first, then given its own) unless a file is
/// there already: another attachment's, of the same bytes. Returns whether it wrote it.
/// 0.3.0 (Task RW2): the bytes are on the disk before the file gets its name, and a file under
/// the name that does not hold as many bytes (a power cut left it empty or short) is written
/// again.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> AppResult<bool> {
    write_new_with(path, bytes, |from, to| std::fs::rename(from, to))
}

/// [`write_new`], given how the file under another name is given its own (a test makes
/// that fail). 0.3.0 (Task VB): when the write or the rename fails, the file under the other
/// name is removed; a file another send of the same bytes gave the name first is kept, and
/// this call did not write it. Task FW2: the other name is this call's own
/// ([`temporary_name`]), so two sends of the same bytes at once never write one file, and one
/// never gives the other's half-written file its name or removes it.
fn write_new_with(
    path: &std::path::Path,
    bytes: &[u8],
    rename: fn(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
) -> AppResult<bool> {
    #[cfg(test)]
    tests::wait_if_held(path)?;
    if holds(path, bytes) {
        return Ok(false);
    }
    let tmp = temporary_name(path);
    let written = crate::voice::voices::write_synced(&tmp, bytes).and_then(|()| rename(&tmp, path));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        if holds(path, bytes) {
            return Ok(false);
        }
        return Err(AppError::internal(e.to_string()));
    }
    Ok(true)
}

/// Whether a file under `path` holds as many bytes as `bytes`: the same bytes, as its name is
/// their hash, unless a power cut left it empty or short (Task RW2).
fn holds(path: &std::path::Path, bytes: &[u8]) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == bytes.len() as u64)
}

/// The name a file for `path` is written under first, its own for each call: `path`'s name
/// with the process's id and a count after it, ending in `.tmp` (Task FW2).
fn temporary_name(path: &std::path::Path) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!("{name}.{}-{n}.tmp", std::process::id()))
}

/// How old a send's file under its other name must be before [`sweep_temporary`] removes it:
/// a newer one may be a send of another copy of the app still running (Task RW2).
const TEMPORARY_QUIET: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// At start-up: removes the files in the attachments folder `dir` that a send wrote under
/// another name and never gave their own (the app closed, or the power went, in between),
/// once they are [`TEMPORARY_QUIET`] old. Only a file named as this code names one
/// ([`is_temporary_name`]) is touched. Returns how many went; only that count is logged
/// (Task RW2, the FW2 leftover).
pub(crate) fn sweep_temporary(dir: &std::path::Path, now: std::time::SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let swept = entries
        .flatten()
        .filter(|entry| {
            // Never a link or a folder: only a file of its own.
            entry.file_type().is_ok_and(|kind| kind.is_file())
                && entry.file_name().to_str().is_some_and(is_temporary_name)
                && entry
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|written| {
                        now.duration_since(written)
                            .is_ok_and(|age| age >= TEMPORARY_QUIET)
                    })
        })
        .filter(|entry| std::fs::remove_file(entry.path()).is_ok())
        .count();
    if swept > 0 {
        tracing::info!(
            files = swept,
            "attachment files a send left unfinished were swept"
        );
    }
    swept
}

/// Whether `name` is one [`temporary_name`] gives (`<sha>.<ext>.<pid>-<n>.tmp`), or the one
/// a send gave before Task FW2 (`<sha>.tmp`): the hash in lowercase hex.
fn is_temporary_name(name: &str) -> bool {
    let is_sha = |text: &str| {
        text.len() == 64
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let Some(stem) = name.strip_suffix(".tmp") else {
        return false;
    };
    if is_sha(stem) {
        return true;
    }
    let Some((own, count)) = stem.rsplit_once('.') else {
        return false;
    };
    let Some((sha, ext)) = own.split_once('.') else {
        return false;
    };
    is_sha(sha)
        && !ext.is_empty()
        && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        && count
            .split_once('-')
            .is_some_and(|(pid, n)| is_number(pid) && is_number(n))
}

/// The lock of the attachment file at `path`. A send shares it from before the file is written
/// or found in place until its row is inserted; a file is deleted only with it held alone
/// ([`remove_once_unused`]). So a chat deleted while another sends the same file (a PDF takes
/// up to 30 seconds to read) never takes that file away.
fn file_lock(path: &Path) -> Arc<RwLock<()>> {
    static LOCKS: Mutex<BTreeMap<PathBuf, Weak<RwLock<()>>>> = Mutex::new(BTreeMap::new());
    let mut locks = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    locks.retain(|_, lock| lock.strong_count() > 0);
    if let Some(lock) = locks.get(path).and_then(Weak::upgrade) {
        return lock;
    }
    let lock = Arc::new(RwLock::new(()));
    locks.insert(path.to_path_buf(), Arc::downgrade(&lock));
    lock
}

/// Deletes the file at `path` with `remove` unless an attachment uses it. While a send is
/// saving the same file, that waits, without holding up the caller, until the send is done.
async fn remove_once_unused(
    store: &store::Store,
    path: PathBuf,
    remove: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
) {
    let lock = file_lock(&path);
    let store = store.clone();
    if let Ok(alone) = Arc::clone(&lock).try_write_owned() {
        remove_if_unused(store, path, remove, alone).await;
    } else {
        tokio::spawn(async move {
            let alone = lock.write_owned().await;
            remove_if_unused(store, path, remove, alone).await;
        });
    }
}

/// [`remove_once_unused`] with the file's lock held `alone`. A file is kept when it is not
/// known whether it is in use.
async fn remove_if_unused(
    store: store::Store,
    path: PathBuf,
    remove: impl FnOnce(&Path) -> std::io::Result<()> + Send + 'static,
    alone: OwnedRwLockWriteGuard<()>,
) {
    match store
        .attachment_file_in_use(&path.display().to_string())
        .await
    {
        Ok(true) => return,
        Ok(false) => {}
        Err(e) => {
            tracing::warn!(error = %e, "an attached file stays: whether it is in use is not known");
            return;
        }
    }
    let removed = tokio::task::spawn_blocking(move || {
        let removed = remove(&path);
        drop(alone);
        removed
    })
    .await;
    if let Ok(Err(e)) = removed
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(error = %e, "an attached file no chat uses could not be removed");
    }
}

/// Task FW1: deletes the file at `path` when this call `written` it ([`write_new`]) and its
/// row was not inserted, so no file is left that no attachment points at. A file another
/// attachment uses stays. 0.3.0 (Task VB): so does a file this call wrote that a row points
/// at: another send of the same bytes, at the same time, found it in place and recorded it.
async fn forget_written(store: &store::Store, path: &std::path::Path, written: bool) {
    if written {
        remove_once_unused(store, path.to_path_buf(), |path| std::fs::remove_file(path)).await;
    }
}

/// Task M1: takes back the attachments a refused send saved (the parts [`save_images`],
/// [`save_documents`] and `mentions::attach` returned, which no message refers to): they are
/// forgotten, and each file no other attachment still uses is deleted.
pub async fn take_back(store: &store::Store, parts: &[serde_json::Value]) {
    let ids: Vec<store::AttachmentId> = parts
        .iter()
        .filter_map(|part| part.get("attachment_id")?.as_i64())
        .map(store::AttachmentId)
        .collect();
    if ids.is_empty() {
        return;
    }
    match store.forget_attachments(ids).await {
        Ok(unused) => {
            for path in unused {
                remove_once_unused(store, path.into(), |path| std::fs::remove_file(path)).await;
            }
        }
        Err(e) => tracing::warn!(error = %e, "a refused send's attachments were kept"),
    }
}

/// Deletes the files a deleted chat was the last to use (`store::Store::delete_chat` returns
/// them). Only a file of its own directly inside the attachments folder `dir` goes: a row of
/// a restored database could name any path. One that was attached again meanwhile, or that a
/// send is saving, stays.
pub(crate) async fn remove_unused(store: &store::Store, dir: PathBuf, paths: Vec<String>) {
    for path in paths {
        let dir = dir.clone();
        remove_once_unused(store, path.into(), move |path| {
            let folder = path.parent().and_then(|p| p.canonicalize().ok());
            let inside = folder.is_some() && folder == dir.canonicalize().ok();
            let is_file = path.symlink_metadata().is_ok_and(|m| m.is_file());
            if inside && is_file {
                std::fs::remove_file(path)
            } else {
                Ok(())
            }
        })
        .await;
    }
}

/// Largest text or PDF document accepted.
pub const MAX_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;
/// Bytes of text kept from one document at most, whatever the context (a last guard for
/// storage: [`document_cap_chars`] keeps every share under it, note included).
const MAX_DOCUMENT_TEXT: usize = 2 * 1024 * 1024;
/// [0.0.6] The most bytes one character takes in UTF-8: a share of at most
/// `MAX_DOCUMENT_TEXT / MAX_CHAR_BYTES` characters is under the storage guard in any language.
const MAX_CHAR_BYTES: usize = 4;

/// [0.0.5 memory] Characters per token when sizing a document to the context: the app's
/// cautious estimate (`agent::estimate`), as for mentions.
const CHARS_PER_TOKEN: usize = 3;
/// [0.0.5 memory] The fewest characters a document keeps, however small the context.
const MIN_DOCUMENT_CHARS: usize = 600;
/// [0.0.5 memory] Room kept in a cut document for the note about what was left out.
const CUT_NOTE_ROOM: usize = 320;

/// [0.0.5 memory] The characters each attached file of one message may keep with a context
/// of `n_ctx` tokens, when `shared_by` files (its documents and mentions together) are
/// attached: a fifth of the context each, and 40% of it shared by them all, the rule mentions
/// are cut by (`tools::symbols::resolve::cap_chars`, which also caps one mention at 8,000
/// tokens). [0.0.6] The mentions' share counts the documents too (`mentions::attach`), so
/// together they carry at most 40% of the context, apart from the 600-character floor.
/// The current message is never summarised, so a document larger than this would stop the
/// chat with "too long" instead.
/// [0.0.6] At most a quarter of the storage guard in characters (524,288, about 175,000
/// tokens: contexts above about 870,000 tokens, which endpoints may report), so the text
/// sent, note included, is never cut again by the guard, whatever bytes its characters take.
pub fn document_cap_chars(n_ctx: usize, shared_by: usize) -> usize {
    let shared_by = shared_by.max(1);
    let tokens = (n_ctx / 5).min(n_ctx * 2 / 5 / shared_by);
    (tokens * CHARS_PER_TOKEN).clamp(MIN_DOCUMENT_CHARS, MAX_DOCUMENT_TEXT / MAX_CHAR_BYTES)
}

/// [0.0.5 memory] What was left out of an attached document cut to fit the context; stored
/// with its part of the message (`"cut"`), so a turn can tell the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentCut {
    /// Characters of the file's text sent to the model.
    pub kept: usize,
    /// Characters of the file's text in all.
    pub total: usize,
}

/// [0.0.5 memory] `text` cut to at most `cap` characters, note included: the start of the
/// file, ending at a line end when one is near, then a note for the model saying how much
/// was left out and that the file tools can read more (with the line to start from, for a
/// text file; a PDF's text cannot be read by line). `None` when the whole text fits.
pub fn cut_document(text: &str, cap: usize, pdf: bool) -> (String, Option<DocumentCut>) {
    let total = text.chars().count();
    if total <= cap {
        return (text.to_owned(), None);
    }
    let room = cap.saturating_sub(CUT_NOTE_ROOM).max(1);
    // The byte where the `room`-th character starts.
    let mut end = text.char_indices().nth(room).map_or(text.len(), |(i, _)| i);
    // End at a line end in the last fifth of what is kept, so no line is cut in half.
    if let Some(nl) = text[..end].rfind('\n')
        && text[..nl].chars().count() >= room * 4 / 5
    {
        end = nl + 1;
    }
    let kept_text = &text[..end];
    let kept = kept_text.chars().count();
    let left = agent::context::group_digits((total - kept) as u64);
    let all = agent::context::group_digits(total as u64);
    let note = if pdf {
        format!(
            "[The rest of this file's text was left out to fit what the model can remember: \
             {left} of {all} characters. Tell the user if you need a part that is missing.]"
        )
    } else {
        let first = kept_text.matches('\n').count() + 1;
        let lines = text.lines().count().max(first);
        format!(
            "[The rest of this file was left out to fit what the model can remember: lines \
             {first}-{lines}, {left} of {all} characters. If the file is in an approved \
             folder, the file tools can read more: call read_file with its path and \
             offset={first}.]"
        )
    };
    let mut out = kept_text.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&note);
    (out, Some(DocumentCut { kept, total }))
}

/// [0.0.6] How many times [`cut_to_share`] measures a cut with the model server's tokens
/// (and `mentions::read_all` a mention).
pub(crate) const MAX_COUNTS: usize = 4;

/// [0.0.6] How many tokens `text` takes as the local model server counts them
/// (llama-server's `/tokenize`); `None` when it cannot say.
pub(crate) async fn server_tokens(client: &agent::OpenAiClient, text: String) -> Option<usize> {
    client
        .tokenize(&text, false)
        .await
        .ok()
        .flatten()
        .map(|tokens| tokens.len())
}

/// [0.0.6] The characters to cut to next when a cut of `chars` characters, `sent` of them
/// sent, took `tokens` of the model server's tokens where `allowed` fit: fewer in
/// proportion, with a tenth to spare, at least one fewer than before, never below `floor`.
/// The one rule for documents ([`cut_to_share`]) and mentions (`mentions::read_all`).
pub(crate) fn fewer_chars(
    sent: usize,
    chars: usize,
    allowed: usize,
    tokens: usize,
    floor: usize,
) -> usize {
    let fewer = sent.saturating_mul(allowed).saturating_mul(9) / tokens.saturating_mul(10).max(1);
    fewer.clamp(floor, chars.saturating_sub(1).max(floor))
}

/// [0.0.6] `text` cut to its share of the context ([`cut_document`] at `cap` characters),
/// then held to `cap / 3` tokens as the model server counts them, when it can count
/// (`count`: llama-server's own tokenizer for a local model; `None` for an endpoint, whose
/// requests the loop measures with the same 3-characters-a-token estimate). Numbers, code
/// and many languages take more tokens per character than the estimate: a local model's
/// loop counts exactly, so a document measured by the estimate alone could fill the
/// request and stop the turn with "too long" (seen with the real small model: a 1,200-line
/// table of numbers cut by the estimate took about 60% of 4,096 tokens). Each count that
/// is over shrinks the cut in proportion, with a tenth to spare; a count that fails keeps
/// the estimate's cut. Never below [`MIN_DOCUMENT_CHARS`].
pub async fn cut_to_share<F, Fut>(
    text: &str,
    cap: usize,
    pdf: bool,
    count: Option<F>,
) -> (String, Option<DocumentCut>)
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Option<usize>>,
{
    let mut chars = cap;
    let mut out = cut_document(text, chars, pdf);
    let Some(count) = count else {
        return out;
    };
    let allowed = (cap / CHARS_PER_TOKEN).max(1);
    for _ in 0..MAX_COUNTS {
        let Some(tokens) = count(out.0.clone()).await else {
            return out;
        };
        if tokens <= allowed || chars <= MIN_DOCUMENT_CHARS {
            return out;
        }
        let sent = out.0.chars().count().min(chars);
        chars = fewer_chars(sent, chars, allowed, tokens, MIN_DOCUMENT_CHARS);
        out = cut_document(text, chars, pdf);
    }
    out
}

/// [0.0.6] An attached document's text as it is stored and sent: cut to its share of a
/// context of `n_ctx` tokens ([`document_cap_chars`], [`cut_to_share`]), then held under
/// the storage guard ([`MAX_DOCUMENT_TEXT`] bytes).
pub async fn document_for_model<F, Fut>(
    text: &str,
    n_ctx: usize,
    shared_by: usize,
    pdf: bool,
    count: Option<F>,
) -> (String, Option<DocumentCut>)
where
    F: Fn(String) -> Fut,
    Fut: std::future::Future<Output = Option<usize>>,
{
    let (mut text, cut) =
        cut_to_share(text, document_cap_chars(n_ctx, shared_by), pdf, count).await;
    if text.len() > MAX_DOCUMENT_TEXT {
        let mut end = MAX_DOCUMENT_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    (text, cut)
}

/// [0.0.5 memory] What the user is told when a turn sends a document that was cut to fit
/// (plain words; the model's own note is in the document's text). [0.0.6] In Full access
/// the file tools reach the whole computer except the app's own folders, so the note does
/// not narrow it to the chat's folders (D12); Ask first and Allow all say the same.
/// The file name's hidden characters (bidirectional overrides, zero-width and tag
/// characters) come as visible escapes, as on approval cards, so the note reads as written.
pub fn cut_note(name: &str, cut: DocumentCut, full_access: bool) -> String {
    let name = policy::sanitize::visible(name);
    let percent = (cut.kept * 100 / cut.total.max(1)).clamp(1, 99);
    let rest = if full_access {
        "Full access is on, so the model can read the rest itself if it finds the file on \
         this computer."
    } else {
        "If the file is in one of this chat's folders, the model can read the rest itself."
    };
    format!(
        "Only the first part of {name} was sent (about {percent}%), because the whole file is \
         more than the model can remember at once. {rest}"
    )
}

/// [0.0.5 memory] The documents of a stored message that were cut to fit, with what was
/// left out: (file name, cut).
pub fn document_cuts(content: &serde_json::Value) -> Vec<(String, DocumentCut)> {
    content
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("document"))
                .filter(|p| p.get("mention").is_none())
                .filter_map(|p| {
                    let cut = serde_json::from_value::<DocumentCut>(p.get("cut")?.clone()).ok()?;
                    let name = p.get("name").and_then(|n| n.as_str()).unwrap_or("document");
                    Some((name.to_owned(), cut))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A text or PDF file sent from the composer.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentInput {
    pub file_name: String,
    /// Base64 of the bytes.
    pub data: String,
}

fn looks_like_text(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(8192)];
    !sample.contains(&0) && std::str::from_utf8(sample).is_ok_or_cut()
}

trait Utf8Cut {
    fn is_ok_or_cut(&self) -> bool;
}
impl Utf8Cut for Result<&str, std::str::Utf8Error> {
    /// Valid UTF-8, or valid up to a character cut off by the sample boundary.
    fn is_ok_or_cut(&self) -> bool {
        match self {
            Ok(_) => true,
            Err(e) => e.error_len().is_none(),
        }
    }
}

/// Extracts and stores documents; returns content parts for the message.
///
/// [0.0.5 memory] Each document's text is cut to its share of a context of `n_ctx` tokens
/// ([`document_cap_chars`], shared by the `shared_by` documents and mentions of the
/// message) with a note for the model ([`cut_document`]); what was left out is kept in the
/// part as `"cut"` ([`DocumentCut`]). [0.0.6] `counter` is the local model server, whose
/// own token counts hold each share ([`cut_to_share`]); `None` for an endpoint.
pub async fn save_documents(
    app: &AppHandle,
    state: &AppState,
    chat_id: store::ChatId,
    docs: &[DocumentInput],
    n_ctx: usize,
    shared_by: usize,
    counter: Option<&agent::OpenAiClient>,
) -> AppResult<Vec<serde_json::Value>> {
    if docs.len() > MAX_IMAGES {
        return Err(AppError::bad_request(format!(
            "Attach at most {MAX_IMAGES} files to one message."
        )));
    }
    let dir = store_dir(app)?;
    let shares = Shares {
        n_ctx,
        shared_by,
        counter,
    };
    save_documents_in(&state.store, &dir, chat_id, docs, shares).await
}

/// What a message's documents may hold of the context ([`save_documents`]).
struct Shares<'a> {
    n_ctx: usize,
    shared_by: usize,
    counter: Option<&'a agent::OpenAiClient>,
}

/// [`save_documents`] in the attachments folder `dir`. Task M1: all or nothing: when one file
/// is refused, the ones saved before it are taken back.
async fn save_documents_in(
    store: &store::Store,
    dir: &std::path::Path,
    chat_id: store::ChatId,
    docs: &[DocumentInput],
    shares: Shares<'_>,
) -> AppResult<Vec<serde_json::Value>> {
    let mut parts = Vec::new();
    for doc in docs {
        match save_document(store, dir, chat_id, doc, &shares).await {
            Ok(part) => parts.push(part),
            Err(e) => {
                take_back(store, &parts).await;
                return Err(e);
            }
        }
    }
    Ok(parts)
}

/// One file of [`save_documents_in`]; returns its content part. Task M1: a file written for it
/// is deleted again when it is refused (a PDF is read from the written file).
async fn save_document(
    store: &store::Store,
    dir: &std::path::Path,
    chat_id: store::ChatId,
    doc: &DocumentInput,
    shares: &Shares<'_>,
) -> AppResult<serde_json::Value> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(doc.data.as_bytes())
        .map_err(|_| AppError::bad_request("An attached file could not be read."))?;
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(AppError::bad_request(format!(
            "{} is larger than 32 MB.",
            doc.file_name
        )));
    }
    let sha: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let is_pdf = bytes.starts_with(b"%PDF-");
    let ext = if is_pdf { "pdf" } else { "txt" };
    let path = dir.join(format!("{sha}.{ext}"));
    let saving = file_lock(&path).read_owned().await;
    let (written, bytes) = write_new_off_thread(path.clone(), bytes).await?;
    // The file is in place (a PDF is read from it): its text, cut to its share, and its row.
    let saved: AppResult<serde_json::Value> = async {
        let (mime, text) = if is_pdf {
            let exe = std::env::current_exe().map_err(|e| AppError::internal(e.to_string()))?;
            let text = tools::pdf::extract_text(&exe, &path, std::time::Duration::from_secs(30))
                .await
                .map_err(|e| {
                    AppError::new(
                        "pdf_unreadable",
                        format!("{} could not be read.", doc.file_name),
                        "Try another file, or copy its text into the message.",
                        e.to_string(),
                    )
                })?;
            if text.trim().is_empty() {
                return Err(AppError::new(
                    "pdf_no_text",
                    format!(
                        "{} has no text the app can extract (it may be scanned pages).",
                        doc.file_name
                    ),
                    "Attach the pages as images to a model with vision instead.",
                    String::new(),
                ));
            }
            ("application/pdf".to_string(), text)
        } else if looks_like_text(&bytes) {
            (
                "text/plain".to_string(),
                String::from_utf8_lossy(&bytes).into_owned(),
            )
        } else {
            return Err(AppError::bad_request(format!(
                "{} is neither text nor a PDF. Attach images with the image button.",
                doc.file_name
            )));
        };
        // [0.0.5 memory] Its share of the context, with a note on what was left out;
        // [0.0.6] in the local model's own tokens.
        let count = shares
            .counter
            .map(|client| move |t: String| server_tokens(client, t));
        let (text, cut) =
            document_for_model(&text, shares.n_ctx, shares.shared_by, is_pdf, count).await;
        let name: String = doc
            .file_name
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        let id = store
            .insert_attachment(store::NewAttachment {
                chat_id,
                sha256: sha,
                mime,
                file_name: name.clone(),
                size_bytes: bytes.len() as u64,
                bytes_path: path.display().to_string(),
                extracted_text: Some(text),
            })
            .await?;
        let mut part =
            serde_json::json!({ "type": "document", "attachment_id": id.0, "name": name });
        if let Some(cut) = cut {
            part["cut"] = serde_json::json!(cut);
        }
        Ok(part)
    }
    .await;
    drop(saving);
    if saved.is_err() {
        forget_written(store, &path, written).await;
    }
    saved
}

/// Stores `text` (a resolved mention) as a text document of the chat and returns its
/// attachment id. The text is copied into the app's own attachments folder `dir`: the row
/// never points at the user's file, because the paths of a deleted chat's attachments are
/// returned for deletion (`Store::delete_chat`).
pub async fn save_text_in(
    store: &store::Store,
    dir: &std::path::Path,
    chat_id: store::ChatId,
    name: &str,
    text: &str,
) -> AppResult<i64> {
    let bytes = text.as_bytes();
    let sha: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let path = dir.join(format!("{sha}.txt"));
    let saving = file_lock(&path).read_owned().await;
    let (written, _) = write_new_off_thread(path.clone(), bytes.to_vec()).await?;
    let name: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    let id = store
        .insert_attachment(store::NewAttachment {
            chat_id,
            sha256: sha,
            mime: "text/plain".into(),
            file_name: name,
            size_bytes: bytes.len() as u64,
            bytes_path: path.display().to_string(),
            extracted_text: Some(text.to_string()),
        })
        .await;
    match id {
        Ok(id) => Ok(id.0),
        Err(e) => {
            drop(saving);
            forget_written(store, &path, written).await;
            Err(e.into())
        }
    }
}

/// The documents referenced by a message's content: (attachment id, file name). Mentions
/// are documents too, but are listed by `mentions::mention_refs`.
pub fn document_refs(content: &serde_json::Value) -> Vec<(i64, String)> {
    content
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("document"))
                .filter(|p| p.get("mention").is_none())
                .filter_map(|p| {
                    Some((
                        p.get("attachment_id")?.as_i64()?,
                        p.get("name")
                            .and_then(|n| n.as_str())
                            .unwrap_or("document")
                            .to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The attachment ids referenced by a message's content.
pub fn image_ids(content: &serde_json::Value) -> Vec<i64> {
    content
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("image"))
                .filter_map(|p| p.get("attachment_id").and_then(|i| i.as_i64()))
                .collect()
        })
        .unwrap_or_default()
}

/// Base64 of an attachment's bytes with its MIME type, as the model gets them: [0.0.6] a
/// WebP picture stored by an earlier version is turned into JPEG or PNG here
/// ([`picture_for_model`]).
pub async fn load_base64(state: &AppState, id: i64) -> AppResult<(String, String)> {
    let (mime, bytes) = load_bytes(state, id).await?;
    let (mime, bytes) = picture_for_model(&PictureWorker::app(), mime, bytes)
        .await
        .map_err(|e| {
            unreadable_picture(match e {
                NotConverted::Unreadable(why) => why,
                NotConverted::TooLarge => "larger than 20 MB as JPEG or PNG".to_owned(),
            })
        })?;
    Ok((
        mime,
        base64::engine::general_purpose::STANDARD.encode(bytes),
    ))
}

/// An attachment's MIME type and bytes as stored.
async fn load_bytes(state: &AppState, id: i64) -> AppResult<(String, Vec<u8>)> {
    let att = state
        .store
        .get_attachment(store::AttachmentId(id))
        .await?
        .ok_or_else(|| AppError::not_found("attachment"))?;
    let bytes = tokio::fs::read(&att.bytes_path).await.map_err(|e| {
        AppError::new(
            "attachment_missing",
            "An attached image is no longer on disk.",
            "Attach it again.",
            e.to_string(),
        )
    })?;
    Ok((att.mime, bytes))
}

/// A data: URI for showing an attachment in the chat (CSP allows `img-src data:`): the bytes
/// as stored ([0.0.6] the webview shows a WebP picture from an earlier version itself).
#[tauri::command]
pub async fn get_attachment(state: State<'_, AppState>, id: i64) -> AppResult<String> {
    let (mime, bytes) = load_bytes(&state, id).await?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{b64}"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::studio::test_support::png;

    #[test]
    fn magic_numbers() {
        assert!(sniff("image/png", b"\x89PNG\r\n\x1a\n...."));
        assert!(!sniff("image/png", b"GIF89a"));
        assert!(sniff("image/jpeg", &[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(sniff("image/webp", b"RIFF\0\0\0\0WEBPVP8 "));
        assert!(!sniff("image/svg+xml", b"<svg"));
        assert!(!sniff("text/plain", b"hello"));
    }

    #[test]
    fn text_detection() {
        assert!(looks_like_text(b"hello\nworld"));
        assert!(looks_like_text("héllo".as_bytes()));
        assert!(!looks_like_text(&[0, 1, 2]));
        assert!(!looks_like_text(&[0xff, 0xfe, 0x00, 0x41]));
    }

    #[test]
    fn ids_from_content() {
        let c = serde_json::json!([
            {"type": "text", "text": "look"},
            {"type": "image", "attachment_id": 7},
            {"type": "image", "attachment_id": 9}
        ]);
        assert_eq!(image_ids(&c), vec![7, 9]);
        assert!(image_ids(&serde_json::json!("plain")).is_empty());
    }

    /// [0.0.5 memory] A document's share: a fifth of the context, 40% shared by the files
    /// of the message, never below the floor; no 8,000-token ceiling as for one mention.
    #[test]
    fn a_document_gets_its_share_of_the_context() {
        assert_eq!(document_cap_chars(8_192, 1), 1_638 * 3);
        assert_eq!(document_cap_chars(8_192, 2), 1_638 * 3);
        assert_eq!(document_cap_chars(8_192, 4), 819 * 3);
        assert_eq!(document_cap_chars(4_096, 1), 819 * 3);
        assert_eq!(document_cap_chars(4_096, 0), 819 * 3);
        assert_eq!(document_cap_chars(200_000, 1), 40_000 * 3);
        assert_eq!(document_cap_chars(100, 8), 600);
        // Every context keeps the share under the storage guard, in bytes ([0.0.6]: 4 bytes
        // a character at most).
        assert!(document_cap_chars(1_048_576, 1) * MAX_CHAR_BYTES <= MAX_DOCUMENT_TEXT);
        assert_eq!(document_cap_chars(2_000_000, 1), MAX_DOCUMENT_TEXT / 4);
        // A share is what the turn can carry: with the reply kept free and tools at their
        // 40%, a document still fits under the point where room is made.
        for n_ctx in [4_096u32, 8_192, 32_768] {
            let budget = agent::ContextBudget::new(n_ctx, 0);
            let tools = budget.budget * agent::context::TOOLS_FIT_PERCENT / 100;
            let document = u32::try_from(document_cap_chars(n_ctx as usize, 1) / 3).unwrap();
            assert!(tools + document <= budget.trigger, "{n_ctx}");
        }
    }

    fn numbered_lines(n: usize) -> String {
        (1..=n)
            .map(|i| format!("line {i} of the report\n"))
            .collect()
    }

    /// [0.0.5 memory] A document larger than its share is cut at a line end, with a note
    /// that says which lines and how much were left out and where the file tools can go on;
    /// a document that fits is sent whole.
    #[test]
    fn a_long_document_is_cut_with_a_note() {
        let short = numbered_lines(10);
        assert_eq!(cut_document(&short, 4_000, false), (short.clone(), None));

        let text = numbered_lines(1_000);
        let total = text.chars().count();
        let (out, cut) = cut_document(&text, 2_457, false);
        let cut = cut.expect("cut");
        assert!(out.chars().count() <= 2_457, "{}", out.chars().count());
        assert_eq!(cut.total, total);
        assert!(text.starts_with(&out[..cut.kept]));
        // Whole lines only.
        assert!(out[..cut.kept].ends_with('\n'));
        let first = out[..cut.kept].matches('\n').count() + 1;
        let note = &out[cut.kept..];
        assert!(
            note.starts_with("[The rest of this file was left out"),
            "{note}"
        );
        assert!(note.contains(&format!("lines {first}-1000")), "{note}");
        assert!(
            note.contains(&format!(
                "{} of {} characters",
                agent::context::group_digits((total - cut.kept) as u64),
                agent::context::group_digits(total as u64)
            )),
            "{note}"
        );
        assert!(note.contains(&format!("offset={first}")), "{note}");
        assert!(note.trim_end().ends_with(".]"), "{note}");

        // A PDF's text has no lines to read on from.
        let (out, cut) = cut_document(&text, 2_457, true);
        assert!(cut.is_some());
        assert!(out.contains("this file's text was left out"), "{out}");
        assert!(!out.contains("offset="), "{out}");
    }

    /// [0.0.5 memory] One long line (or text with no line breaks) is cut inside the line,
    /// never inside a character, and the note still fits in the share.
    #[test]
    fn a_document_without_line_ends_is_cut_between_characters() {
        let text = "é".repeat(5_000);
        let (out, cut) = cut_document(&text, 600, false);
        let cut = cut.expect("cut");
        assert!(out.chars().count() <= 600, "{}", out.chars().count());
        assert_eq!(cut.total, 5_000);
        assert!(cut.kept >= 200, "{}", cut.kept);
        assert!(out.contains("lines 1-1"), "{out}");
    }

    /// [0.0.5 memory] What the user is told about a cut document, read back from the
    /// stored message; mentions (cut by their own rule) and whole documents say nothing.
    #[test]
    fn the_user_is_told_which_documents_were_cut() {
        let content = serde_json::json!([
            {"type": "text", "text": "read these"},
            {"type": "document", "attachment_id": 1, "name": "report.txt", "cut": {"kept": 2_400, "total": 10_000}},
            {"type": "document", "attachment_id": 2, "name": "short.txt"},
            {"type": "document", "attachment_id": 3, "name": "src/a.rs", "mention": {"path": "/w/src/a.rs"}, "cut": {"kept": 1, "total": 2}}
        ]);
        let cuts = document_cuts(&content);
        assert_eq!(
            cuts,
            vec![(
                "report.txt".to_owned(),
                DocumentCut {
                    kept: 2_400,
                    total: 10_000
                }
            )]
        );
        // Ask first and Allow all: the chat's folders.
        assert_eq!(
            cut_note(&cuts[0].0, cuts[0].1, false),
            "Only the first part of report.txt was sent (about 24%), because the whole file is \
             more than the model can remember at once. If the file is in one of this chat's \
             folders, the model can read the rest itself."
        );
        // [0.0.6] Full access: the file tools reach the whole computer (D12).
        assert_eq!(
            cut_note(&cuts[0].0, cuts[0].1, true),
            "Only the first part of report.txt was sent (about 24%), because the whole file is \
             more than the model can remember at once. Full access is on, so the model can read \
             the rest itself if it finds the file on this computer."
        );
        assert!(document_cuts(&serde_json::json!("plain")).is_empty());
        // A stored part round-trips the cut as the save path writes it.
        let part = serde_json::json!({"cut": DocumentCut { kept: 5, total: 9 }});
        assert_eq!(part["cut"], serde_json::json!({"kept": 5, "total": 9}));
    }

    /// A made-up model server's count for [`cut_to_share`]: `per_char` tokens for each
    /// character of a digit, one for every three other characters (the estimate), and the
    /// texts it was asked to count.
    fn counter(
        per_char: usize,
        asked: &std::sync::Mutex<Vec<usize>>,
    ) -> impl Fn(String) -> std::future::Ready<Option<usize>> + '_ {
        move |t: String| {
            asked.lock().unwrap().push(t.chars().count());
            let digits = t.chars().filter(char::is_ascii_digit).count();
            let other = t.chars().count() - digits;
            std::future::ready(Some(digits * per_char + other.div_ceil(3)))
        }
    }

    fn table(rows: usize) -> String {
        (1..=rows)
            .map(|i| {
                format!(
                    "{i},{},{}\n",
                    (i * 7_919) % 100_003,
                    (i * 104_729) % 1_000_003
                )
            })
            .collect()
    }

    /// [0.0.6] With a local model the share is held in the model server's own tokens: a
    /// table of numbers (a token per digit, as the small test model counts them) is cut
    /// further than the estimate alone would, to at most its share of tokens, still at a
    /// line end with the note; prose that the estimate already covers is cut as before and
    /// counted once.
    #[tokio::test]
    async fn a_documents_share_is_held_in_the_models_own_tokens() {
        let cap = document_cap_chars(4_096, 1);
        let allowed = cap / 3;
        let numbers = table(1_200);

        // An endpoint: the estimate alone (no count).
        type Count = fn(String) -> std::future::Ready<Option<usize>>;
        let by_estimate = cut_to_share(&numbers, cap, false, None::<Count>).await;
        assert_eq!(by_estimate, cut_document(&numbers, cap, false));

        // A local model whose tokenizer splits digits.
        let asked = std::sync::Mutex::new(Vec::new());
        let count = counter(1, &asked);
        let (out, cut) = cut_to_share(&numbers, cap, false, Some(&count)).await;
        let cut = cut.expect("cut");
        let tokens = count(out.clone()).await.unwrap();
        assert!(tokens <= allowed, "{tokens} > {allowed}");
        // Not cut to nothing: more than half the share is used.
        assert!(tokens * 2 > allowed, "{tokens} of {allowed}");
        assert!(cut.kept < by_estimate.1.unwrap().kept);
        assert!(out[..cut.kept].ends_with('\n'));
        assert!(out[cut.kept..].starts_with("[The rest of this file was left out"));
        assert_eq!(cut.total, numbers.chars().count());
        // Counted only a few times.
        assert!(asked.lock().unwrap().len() <= MAX_COUNTS + 1);

        // Prose the estimate covers: the same cut, counted once.
        let prose = "The river runs past the old mill and on to the sea.\n".repeat(400);
        let asked = std::sync::Mutex::new(Vec::new());
        let count = counter(1, &asked);
        assert_eq!(
            cut_to_share(&prose, cap, false, Some(&count)).await,
            cut_document(&prose, cap, false)
        );
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    /// [0.0.6] A short document that fits by characters but not in tokens is cut too; a
    /// server that cannot count leaves the estimate's cut; nothing goes below the floor,
    /// even for a tokenizer far denser than any real one.
    #[tokio::test]
    async fn the_models_count_cuts_short_dense_text_and_never_below_the_floor() {
        let cap = document_cap_chars(8_192, 1);
        let dense = "1234567890\n".repeat(cap / 11);
        assert_eq!(
            cut_document(&dense, cap, false).1,
            None,
            "fits by characters"
        );
        let asked = std::sync::Mutex::new(Vec::new());
        let count = counter(1, &asked);
        let (out, cut) = cut_to_share(&dense, cap, false, Some(&count)).await;
        assert!(cut.is_some());
        assert!(count(out).await.unwrap() <= cap / 3);

        // The server could not count: the estimate's cut.
        let failed = |_: String| std::future::ready(None::<usize>);
        let numbers = table(1_200);
        assert_eq!(
            cut_to_share(&numbers, cap, false, Some(failed)).await,
            cut_document(&numbers, cap, false)
        );

        // Fifty tokens a digit: the floor, and a bounded number of counts.
        let asked = std::sync::Mutex::new(Vec::new());
        let count = counter(50, &asked);
        let (out, cut) = cut_to_share(&numbers, cap, false, Some(&count)).await;
        assert!(cut.is_some());
        assert!(
            out.chars().count() <= MIN_DOCUMENT_CHARS,
            "{}",
            out.chars().count()
        );
        assert!(out.chars().count() > 0);
        assert!(asked.lock().unwrap().len() <= MAX_COUNTS);
    }

    /// `n` characters of `c`, a line break after every 99.
    fn lines_of(c: char, n: usize) -> String {
        (0..n)
            .map(|i| if i % 100 == 99 { '\n' } else { c })
            .collect()
    }

    /// [0.0.6] The share is held in bytes too: an endpoint may report a context of a
    /// million tokens or more, and text of 3 or 4 bytes a character (Chinese, Japanese,
    /// emoji) would otherwise pass the 2 MiB storage guard, which then cut off the model's
    /// note, made the user's "about N%" wrong, or dropped text with no note at all.
    #[tokio::test]
    async fn a_documents_share_fits_the_storage_guard_in_bytes() {
        type Count = fn(String) -> std::future::Ready<Option<usize>>;
        for n_ctx in [1_048_576usize, 2_000_000, u32::MAX as usize] {
            assert!(
                document_cap_chars(n_ctx, 1) * 4 <= MAX_DOCUMENT_TEXT,
                "{n_ctx}"
            );
        }
        // Longer than the share and than the guard: cut, with the note, under the guard,
        // and what is stored as kept is what was sent.
        for (c, chars) in [('漢', 1_200_000), ('𝄞', 600_000), ('漢', 984_000)] {
            let text = lines_of(c, chars);
            assert!(text.len() > MAX_DOCUMENT_TEXT);
            let (out, cut) = document_for_model(&text, 2_000_000, 1, false, None::<Count>).await;
            let cut = cut.unwrap_or_else(|| panic!("{c} {chars}: not cut"));
            assert!(out.len() <= MAX_DOCUMENT_TEXT, "{c} {chars}: {}", out.len());
            assert_eq!(cut.total, chars);
            let kept_end = out
                .char_indices()
                .nth(cut.kept)
                .map_or(out.len(), |(i, _)| i);
            assert!(text.starts_with(&out[..kept_end]), "{c} {chars}");
            let note = &out[kept_end..];
            assert!(
                note.starts_with("[The rest of this file was left out"),
                "{c} {chars}: {}",
                &note[..note.len().min(80)]
            );
            assert!(note.ends_with(".]"), "{c} {chars}");
        }
        // Short text is sent whole, as before.
        let short = lines_of('漢', 5_000);
        assert_eq!(
            document_for_model(&short, 2_000_000, 1, false, None::<Count>).await,
            (short.clone(), None)
        );
    }

    /// [0.0.6] A file name holding characters that change how text is shown (a right-to-left
    /// override, zero-width or tag characters) is shown with them as visible escapes in the
    /// user's note, as approval cards show them, so the rest of the note reads as written.
    #[test]
    fn the_cut_note_shows_hidden_characters_in_the_file_name() {
        let cut = DocumentCut { kept: 1, total: 4 };
        for full_access in [false, true] {
            let note = cut_note("evil\u{202E}txt.exe\u{200B}\u{E0041}", cut, full_access);
            assert!(
                note.starts_with(
                    "Only the first part of evil\\u{202E}txt.exe\\u{200B}\\u{E0041} was sent"
                ),
                "{note}"
            );
            assert!(
                !note.contains(['\u{202E}', '\u{200B}', '\u{E0041}']),
                "{note}"
            );
        }
    }

    /// A 4 x 3 lossy WebP picture (made with Pillow): left half red, right half blue.
    pub(crate) const LOSSY_WEBP: &[u8] = &[
        0x52, 0x49, 0x46, 0x46, 0x5c, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x20, 0x50, 0x00, 0x00, 0x00, 0x70, 0x03, 0x00, 0x9d, 0x01, 0x2a, 0x04, 0x00, 0x03, 0x00,
        0x00, 0xc0, 0x12, 0x25, 0xa8, 0x02, 0x74, 0xba, 0x01, 0x40, 0x03, 0xf0, 0x02, 0xb4, 0x03,
        0xf8, 0x06, 0x50, 0x07, 0xe8, 0x00, 0x2d, 0xda, 0xcb, 0xc2, 0xc0, 0x00, 0xfe, 0xfe, 0x7a,
        0x36, 0x21, 0xbf, 0xaa, 0x18, 0xff, 0xfd, 0x1f, 0x89, 0x32, 0x46, 0xb5, 0xff, 0xf8, 0x33,
        0x1f, 0xfd, 0x0d, 0x46, 0x1a, 0xb0, 0x5c, 0xff, 0xf0, 0x66, 0x3f, 0xb4, 0x89, 0x9b, 0x6b,
        0xdf, 0xbb, 0x70, 0x64, 0xb6, 0x15, 0x01, 0xe7, 0x40, 0x00,
    ];
    /// A 3 x 2 lossless WebP picture with see-through parts (made with Pillow): green, the
    /// top left pixel clear and the bottom right one (10, 20, 30) half see-through.
    pub(crate) const LOSSLESS_WEBP: &[u8] = &[
        0x52, 0x49, 0x46, 0x46, 0x36, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x4c, 0x2a, 0x00, 0x00, 0x00, 0x2f, 0x02, 0x40, 0x00, 0x10, 0x17, 0x20, 0x90, 0x4d, 0x0e,
        0x11, 0x76, 0xfe, 0x13, 0x12, 0x24, 0x64, 0xff, 0x6f, 0x35, 0x0b, 0x04, 0x92, 0x48, 0xf6,
        0xe7, 0x9a, 0x44, 0x40, 0x50, 0xf4, 0x9c, 0xe9, 0x01, 0xd5, 0x7f, 0xb8, 0x06, 0x4a, 0x44,
        0xff, 0x23,
    ];
    /// A 4 x 4 animated WebP picture (made with Pillow): a yellow frame, then a blue one.
    const ANIMATED_WEBP: &[u8] = &[
        0x52, 0x49, 0x46, 0x46, 0x84, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x58, 0x0a, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x00,
        0x41, 0x4e, 0x49, 0x4d, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x41,
        0x4e, 0x4d, 0x46, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00,
        0x00, 0x03, 0x00, 0x00, 0x64, 0x00, 0x00, 0x02, 0x56, 0x50, 0x38, 0x4c, 0x10, 0x00, 0x00,
        0x00, 0x2f, 0x03, 0xc0, 0x00, 0x00, 0x07, 0x50, 0xe4, 0xea, 0x47, 0xff, 0x03, 0x11, 0xd1,
        0xff, 0x00, 0x41, 0x4e, 0x4d, 0x46, 0x28, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x03, 0x00, 0x00, 0x03, 0x00, 0x00, 0x64, 0x00, 0x00, 0x00, 0x56, 0x50, 0x38, 0x4c,
        0x0f, 0x00, 0x00, 0x00, 0x2f, 0x03, 0xc0, 0x00, 0x00, 0x07, 0x10, 0x51, 0xfd, 0xfe, 0x07,
        0x22, 0xa2, 0xff, 0x01, 0x00,
    ];

    fn picture(mime: &str, bytes: &[u8]) -> ImageInput {
        ImageInput {
            mime: mime.to_owned(),
            file_name: "picture".to_owned(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }

    fn png_pixels(bytes: &[u8]) -> image::RgbaImage {
        assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "not a PNG");
        image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .expect("a valid PNG")
            .to_rgba8()
    }

    fn jpeg_pixels(bytes: &[u8]) -> image::RgbImage {
        assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "not a JPEG");
        image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
            .expect("a valid JPEG")
            .to_rgb8()
    }

    const TEST_WORKER_ENV: &str = "HARNESS_TEST_PICTURE_WORKER";

    /// The picture worker when this test binary is started as one ([`test_worker`]):
    /// `convert` runs the real worker, `thumb` runs it in thumbnail mode, `other` runs it in
    /// a mode it does not know, `slow` runs it after 3 s, `hang` never answers. The mode
    /// comes from the environment, since libtest owns the command line. A plain test run
    /// does nothing.
    #[test]
    fn picture_worker_process() {
        match std::env::var(TEST_WORKER_ENV).as_deref() {
            Ok("convert") => picture_worker_main(None),
            Ok("thumb") => picture_worker_main(Some(THUMB_MODE)),
            Ok("other") => picture_worker_main(Some("other")),
            Ok("slow") => {
                std::thread::sleep(Duration::from_secs(3));
                picture_worker_main(None)
            }
            Ok("hang") => {
                std::thread::sleep(Duration::from_secs(600));
                std::process::exit(0);
            }
            _ => {}
        }
    }

    /// This test binary as the picture worker, running only [`picture_worker_process`] as
    /// `mode` says (libtest's own line comes before the worker's mark).
    pub(crate) fn test_worker(mode: &str) -> PictureWorker {
        PictureWorker {
            args: [
                "attachments::tests::picture_worker_process",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ]
            .into_iter()
            .map(std::ffi::OsString::from)
            .collect(),
            env: runtime::EnvSpec::minimal().set(TEST_WORKER_ENV, mode),
            timeout: Duration::from_secs(120),
            ..PictureWorker::of(std::env::current_exe().unwrap())
        }
    }

    /// A WebP file holding `chunks` (name and body), with the sizes filled in and odd
    /// bodies padded, as the format has it.
    fn riff(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        for (name, data) in chunks {
            body.extend_from_slice(*name);
            body.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
            body.extend_from_slice(data);
            if data.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend(body);
        out
    }

    /// The start of a lossy (VP8) key frame claiming `w` x `h` pixels, and no picture data.
    fn vp8_claiming(w: u16, h: u16) -> Vec<u8> {
        let mut d = vec![0x10, 0x02, 0x00, 0x9d, 0x01, 0x2a];
        d.extend_from_slice(&w.to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&[0; 32]);
        d
    }

    /// The start of a lossless (VP8L) picture with see-through parts claiming `w` x `h`
    /// pixels, and no picture data.
    fn vp8l_claiming(w: u32, h: u32) -> Vec<u8> {
        let header = (w - 1) | ((h - 1) << 14) | (1 << 28);
        let mut d = vec![0x2f];
        d.extend_from_slice(&header.to_le_bytes());
        d.extend_from_slice(&[0; 32]);
        d
    }

    /// An extended-format header (VP8X): `flags` (2 animated, 16 see-through) and a canvas
    /// of `w` x `h` pixels.
    fn vp8x(flags: u8, w: u32, h: u32) -> Vec<u8> {
        let mut d = vec![flags, 0, 0, 0];
        d.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
        d.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
        d
    }

    /// An animation frame (ANMF) of 1 x 1 pixels at the top left holding `name` / `data`.
    fn frame_holding(name: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut d = vec![0; 12];
        d.extend_from_slice(&[100, 0, 0, 0]);
        d.extend_from_slice(name);
        d.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        d.extend_from_slice(data);
        d
    }

    /// A valid lossless WebP picture of one colour, `w` x `h` pixels: tiny however large.
    pub(crate) fn plain_webp(w: u32, h: u32) -> Vec<u8> {
        let pixels = vec![90u8; (w * h * 3) as usize];
        let mut out = Vec::new();
        image::codecs::webp::WebPEncoder::new_lossless(&mut out)
            .encode(&pixels, w, h, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    /// Bits as a lossless WebP stream holds them, least significant first.
    #[derive(Default)]
    struct Bits {
        acc: u64,
        n: u32,
        out: Vec<u8>,
    }

    impl Bits {
        fn put(&mut self, value: u32, bits: u32) {
            self.acc |= u64::from(value) << self.n;
            self.n += bits;
            while self.n >= 8 {
                self.out.push(self.acc as u8);
                self.acc >>= 8;
                self.n -= 8;
            }
        }

        /// A Huffman code, its most significant bit first.
        fn code(&mut self, (code, len): (u32, u32)) {
            for i in (0..len).rev() {
                self.put((code >> i) & 1, 1);
            }
        }

        fn finish(mut self) -> Vec<u8> {
            if self.n > 0 {
                self.out.push(self.acc as u8);
            }
            self.out
        }
    }

    /// The canonical Huffman code of each symbol, `(code, length)`, from the symbols' code
    /// lengths (0 for a symbol not used).
    fn canonical(lengths: &[u32]) -> Vec<(u32, u32)> {
        let mut count = [0u32; 16];
        for &len in lengths.iter().filter(|&&len| len > 0) {
            count[len as usize] += 1;
        }
        let mut next = [0u32; 16];
        let mut code = 0;
        for len in 1..16 {
            next[len] = code;
            code = (code + count[len]) << 1;
        }
        lengths
            .iter()
            .map(|&len| {
                if len == 0 {
                    return (0, 0);
                }
                let c = next[len as usize];
                next[len as usize] += 1;
                (c, len)
            })
            .collect()
    }

    /// The reviewer's crafted sample: a lossless WebP picture of 1 x 1 pixels whose entropy
    /// image asks for `groups` Huffman groups of five full trees each, which the decoder
    /// builds before it reads a pixel. 65,536 groups take about 1.3 GB in a 3.8 MB file.
    fn many_huffman_groups(groups: u32) -> Vec<u8> {
        const ORDER: [usize; 19] = [
            17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        ];
        let mut length_lengths = [0u32; 19];
        length_lengths[1..=6].fill(3);
        length_lengths[7..=10].fill(4);
        let length_codes = canonical(&length_lengths);
        let symbol_lengths = [1u32, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10];
        let single = |b: &mut Bits, symbol: u32| {
            b.put(1, 1);
            b.put(0, 1);
            if symbol < 2 {
                b.put(0, 1);
                b.put(symbol, 1);
            } else {
                b.put(1, 1);
                b.put(symbol, 8);
            }
        };
        let mut b = Bits::default();
        b.put(0x2f, 8);
        b.put(0, 14); // 1 pixel wide
        b.put(0, 14); // 1 pixel tall
        b.put(0, 1); // no see-through parts
        b.put(0, 3); // version 0
        b.put(0, 1); // no transforms
        b.put(0, 1); // no colour cache
        b.put(1, 1); // an entropy image
        b.put(0, 3); // of 4 x 4 pixel blocks: one pixel here
        // The entropy image: no colour cache, single-symbol trees, its pixel naming the
        // last group.
        b.put(0, 1);
        single(&mut b, (groups - 1) & 0xFF);
        single(&mut b, (groups - 1) >> 8);
        for _ in 0..3 {
            single(&mut b, 0);
        }
        for _ in 0..groups * 5 {
            b.put(0, 1); // a full tree
            b.put(14 - 4, 4); // 14 code length code lengths
            for &symbol in &ORDER[..14] {
                b.put(length_lengths[symbol], 3);
            }
            b.put(1, 1); // the number of symbols is given
            b.put(1, 3); // in 4 bits
            b.put(symbol_lengths.len() as u32 - 2, 4);
            for &len in &symbol_lengths {
                b.code(length_codes[len as usize]);
            }
        }
        riff(&[(b"VP8L", b.finish())])
    }

    /// [0.0.6] llama-server cannot read WebP (it would need ffmpeg, which the app never lets
    /// it start), so a WebP picture is stored and sent as JPEG when it is opaque and as PNG
    /// when it has see-through parts: the same size and colours, see-through parts kept, and
    /// the first frame of an animation.
    #[tokio::test]
    async fn a_webp_picture_is_stored_and_sent_as_jpeg_or_png() {
        let worker = test_worker("convert");
        let (mime, ext, bytes) = checked_picture(&worker, &picture("image/webp", LOSSY_WEBP))
            .await
            .unwrap();
        assert_eq!((mime.as_str(), ext), ("image/jpeg", "jpg"));
        let px = jpeg_pixels(&bytes);
        assert_eq!(px.dimensions(), (4, 3));
        let [r, _, b] = px.get_pixel(0, 0).0;
        assert!(r > 180 && b < 80, "{:?}", px.get_pixel(0, 0));
        let [r, _, b] = px.get_pixel(3, 0).0;
        assert!(b > 180 && r < 80, "{:?}", px.get_pixel(3, 0));

        let (mime, ext, bytes) = checked_picture(&worker, &picture("image/webp", LOSSLESS_WEBP))
            .await
            .unwrap();
        assert_eq!((mime.as_str(), ext), ("image/png", "png"));
        let px = png_pixels(&bytes);
        assert_eq!(px.dimensions(), (3, 2));
        assert_eq!(px.get_pixel(1, 0).0, [0, 160, 0, 255]);
        assert_eq!(px.get_pixel(2, 1).0, [10, 20, 30, 128]);
        assert_eq!(px.get_pixel(0, 0).0[3], 0);

        let (mime, _, bytes) = checked_picture(&worker, &picture("image/webp", ANIMATED_WEBP))
            .await
            .unwrap();
        assert_eq!(mime, "image/jpeg");
        let px = jpeg_pixels(&bytes);
        assert_eq!(px.dimensions(), (4, 4));
        let [r, g, b] = px.get_pixel(2, 2).0;
        assert!(
            r > 220 && (170..=230).contains(&g) && b < 40,
            "{:?}",
            px.get_pixel(2, 2)
        );
    }

    /// [0.0.6] PNG, JPEG and GIF pictures are stored and sent byte for byte as they came,
    /// without starting the picture worker.
    #[tokio::test]
    async fn png_jpeg_and_gif_pictures_are_kept_as_they_are() {
        let no_worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        for (mime, ext, bytes) in [
            ("image/png", "png", &b"\x89PNG\r\n\x1a\nnot decoded"[..]),
            ("image/jpeg", "jpg", &[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3][..]),
            ("image/gif", "gif", &b"GIF89a not decoded"[..]),
        ] {
            let got = checked_picture(&no_worker, &picture(mime, bytes))
                .await
                .unwrap();
            assert_eq!(got, (mime.to_owned(), ext, bytes.to_vec()), "{mime}");
        }
    }

    /// [0.0.6] A WebP picture that is broken, or larger than the decoder may take, gives the
    /// user a plain message, and nothing panics: cut short, not a picture inside, wider than
    /// 8,192 pixels, more pixels than the memory limit, or a frame inside claiming more than
    /// its canvas. So does a worker that cannot start.
    #[tokio::test]
    async fn a_broken_or_oversized_webp_gives_the_plain_message() {
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("cut short", LOSSY_WEBP[..40].to_vec()),
            (
                "bad frame",
                riff(&[(b"VP8 ", vec![0x10, 0x02, 0x00, 1, 2, 3, 4])]),
            ),
            ("no picture", riff(&[(b"JUNK", vec![0; 16])])),
            ("too wide", plain_webp(10_000, 8)),
            (
                "too many pixels",
                riff(&[(b"VP8L", vp8l_claiming(8_000, 8_000))]),
            ),
            (
                "largest lossy",
                riff(&[(b"VP8 ", vp8_claiming(16_383, 16_383))]),
            ),
            (
                "frame larger than its canvas",
                riff(&[
                    (b"VP8X", vp8x(0, 1, 1)),
                    (b"VP8 ", vp8_claiming(16_383, 16_383)),
                ]),
            ),
            (
                "animation frame larger than its canvas",
                riff(&[
                    (b"VP8X", vp8x(2, 2, 2)),
                    (b"ANIM", vec![0; 6]),
                    (
                        b"ANMF",
                        frame_holding(b"VP8 ", &vp8_claiming(16_383, 16_383)),
                    ),
                ]),
            ),
        ];
        let worker = test_worker("convert");
        for (what, bytes) in cases {
            let err = checked_picture(&worker, &picture("image/webp", &bytes))
                .await
                .expect_err(what);
            assert_eq!(err.code, "picture_unreadable", "{what}");
            assert_eq!(err.message, "This picture could not be read.", "{what}");
            assert_eq!(err.next_step, "Try a PNG or JPEG.", "{what}");
        }
        let no_worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let err = checked_picture(&no_worker, &picture("image/webp", LOSSY_WEBP))
            .await
            .unwrap_err();
        assert_eq!(err.code, "picture_unreadable");
        assert!(
            err.details
                .starts_with("the picture worker could not start"),
            "{err:?}"
        );
    }

    /// [0.0.6] The limits refuse an oversized WebP picture before it is decoded (a limit
    /// error, not a decoding error after the buffers were made), including a frame that
    /// claims more than its small canvas; a picture at the limit is still converted.
    #[test]
    fn the_webp_limits_refuse_before_decoding() {
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("too wide", plain_webp(10_000, 8)),
            ("too tall", plain_webp(8, 10_000)),
            (
                "too many pixels",
                riff(&[(b"VP8L", vp8l_claiming(8_000, 8_000))]),
            ),
            (
                "largest lossy",
                riff(&[(b"VP8 ", vp8_claiming(16_383, 16_383))]),
            ),
            (
                "frame larger than its canvas",
                riff(&[
                    (b"VP8X", vp8x(0, 1, 1)),
                    (b"VP8 ", vp8_claiming(16_383, 16_383)),
                ]),
            ),
            (
                "animation frame larger than its canvas",
                riff(&[
                    (b"VP8X", vp8x(2, 2, 2)),
                    (b"ANIM", vec![0; 6]),
                    (
                        b"ANMF",
                        frame_holding(b"VP8L", &vp8l_claiming(16_384, 16_384)),
                    ),
                ]),
            ),
            (
                "canvas too large",
                riff(&[
                    (b"VP8X", vp8x(16, 9_000, 9_000)),
                    (b"VP8L", vp8l_claiming(1, 1)),
                ]),
            ),
        ];
        for (what, bytes) in cases {
            match decode_webp(&bytes) {
                Err(image::ImageError::Limits(_)) => {}
                other => panic!("{what}: {other:?}"),
            }
        }
        let jpeg = webp_for_model(&plain_webp(MAX_PICTURE_SIDE, 2)).unwrap();
        assert_eq!(jpeg_pixels(&jpeg).dimensions(), (MAX_PICTURE_SIDE, 2));
    }

    /// [0.0.6] No WebP file, however damaged, makes the decoder panic: every cut and many
    /// changed bytes of the three sample pictures give a JPEG, a PNG or an error.
    #[test]
    fn damaged_webp_files_never_panic() {
        let mut tried = 0;
        let check = |bytes: &[u8]| {
            if let Ok(out) = webp_for_model(bytes) {
                image::load_from_memory(&out).expect("a valid JPEG or PNG");
            }
        };
        for sample in [LOSSY_WEBP, LOSSLESS_WEBP, ANIMATED_WEBP] {
            for end in 0..sample.len() {
                check(&sample[..end]);
                tried += 1;
            }
            for at in 0..sample.len() {
                for change in [0x00, 0xFF, sample[at] ^ 0x55, sample[at].wrapping_add(1)] {
                    let mut bytes = sample.to_vec();
                    bytes[at] = change;
                    check(&bytes);
                    tried += 1;
                }
            }
        }
        assert!(tried > 1_000, "{tried}");
    }

    /// [0.0.6] A crafted WebP picture cannot make the app's own process take gigabytes: it is
    /// decoded in the picture worker, under the worker's memory cap. The reviewer's sample (1
    /// x 1 pixels in 3.8 MB, asking for 65,536 Huffman groups, about 1.3 GB to decode) is
    /// refused with the plain message; the same file with 16 groups is a valid picture.
    #[tokio::test]
    async fn a_crafted_webp_is_stopped_by_the_workers_memory_cap() {
        let worker = test_worker("convert");
        let (mime, bytes) = worker.convert(&many_huffman_groups(16)).await.unwrap();
        assert_eq!(mime, "image/jpeg");
        assert_eq!(jpeg_pixels(&bytes).dimensions(), (1, 1));

        let crafted = many_huffman_groups(65_536);
        assert!(
            (3_000_000..MAX_IMAGE_BYTES).contains(&crafted.len()),
            "{}",
            crafted.len()
        );
        let started = std::time::Instant::now();
        let got = worker.convert(&crafted).await;
        if cfg!(target_os = "linux") {
            // The address-space cap holds on Linux: the worker cannot allocate past it.
            let Err(NotConverted::Unreadable(why)) = &got else {
                panic!("{got:?}")
            };
            assert!(why.contains("memory allocation"), "{why}");
        } else {
            // macOS may not hold every allocation to the cap; the app is unharmed either way.
            assert!(
                matches!(&got, Err(NotConverted::Unreadable(_)) | Ok(_)),
                "{got:?}"
            );
        }
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{:?}",
            started.elapsed()
        );
        if cfg!(target_os = "linux") {
            let err = checked_picture(&worker, &picture("image/webp", &crafted))
                .await
                .unwrap_err();
            assert_eq!(err.message, "This picture could not be read.");
        }
    }

    /// [0.0.6] A worker that takes longer than its time is stopped, and the picture counts as
    /// unreadable.
    #[tokio::test]
    async fn a_worker_that_takes_too_long_is_stopped() {
        let worker = PictureWorker {
            timeout: Duration::from_secs(2),
            ..test_worker("hang")
        };
        let started = std::time::Instant::now();
        let got = worker.convert(LOSSY_WEBP).await;
        assert_eq!(
            got,
            Err(NotConverted::Unreadable(
                "turning the picture into JPEG or PNG took too long".into()
            ))
        );
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }

    /// [0.0.6] The app starts the picture worker as its own binary with one fixed argument and
    /// the minimal environment; the picture goes in on stdin, never on the command line.
    #[test]
    fn the_picture_worker_is_the_app_with_one_fixed_argument() {
        let worker = PictureWorker::of(PathBuf::from("/opt/app/harness"));
        assert_eq!(worker.program, PathBuf::from("/opt/app/harness"));
        assert_eq!(
            worker.args,
            vec![std::ffi::OsString::from("--internal-picture-worker")]
        );
        assert_eq!(worker.env, runtime::EnvSpec::minimal());
        assert_eq!(worker.timeout, Duration::from_secs(60));
        assert_eq!(worker.max_output, MAX_IMAGE_BYTES);
        assert_eq!(
            PictureWorker::app().program,
            std::env::current_exe().unwrap()
        );
    }

    /// [0.0.6] A converted picture is held to the 20 MB limit too: the encoder stops past its
    /// cap, the app takes no more than the limit from the worker, and the user is told which
    /// file was too large.
    #[tokio::test]
    async fn a_picture_too_large_once_converted_is_refused_with_its_name() {
        let decoded = decode_webp(LOSSLESS_WEBP).unwrap();
        assert_eq!(
            encode_for_model(decoded.clone(), 40),
            Err(NotConverted::TooLarge)
        );
        assert!(encode_for_model(decoded, 4096).is_ok());

        let worker = PictureWorker {
            max_output: 40,
            ..test_worker("convert")
        };
        let mut input = picture("image/webp", LOSSLESS_WEBP);
        input.file_name = "holiday.webp".into();
        let err = checked_picture(&worker, &input).await.unwrap_err();
        assert_eq!(err.code, "picture_too_large");
        assert_eq!(
            err.message,
            "holiday.webp is larger than 20 MB once it is turned into a picture the model can read."
        );
        assert_eq!(err.next_step, "Try a smaller picture.");
    }

    /// [0.0.6] A WebP picture from a tool, or stored in a chat by an earlier version, reaches
    /// the model as JPEG or PNG. One that cannot be read is left out with a note, since
    /// llama-server would refuse the request and every later one in the chat. Other pictures
    /// are kept as they are.
    #[tokio::test]
    async fn webp_pictures_from_tools_and_old_chats_become_jpeg_or_png() {
        use agent::history::{CallStatus, Part, ResultRecord};
        use mcp_host::Content;
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let image = |mime: &str, data: String| Content::Image {
            mime: mime.into(),
            data_base64: data,
        };
        let png = b64(b"\x89PNG\r\n\x1a\nkept as it is");
        let worker = test_worker("convert");

        let mut out = mcp_host::ToolOutput {
            content: vec![
                Content::Text {
                    text: "two pictures".into(),
                },
                image("image/webp", b64(LOSSLESS_WEBP)),
                image("image/webp", b64(&LOSSY_WEBP[..40])),
                image("image/png", png.clone()),
            ],
            ..Default::default()
        };
        tool_pictures_with(&worker, &mut out).await;
        let Content::Image { mime, data_base64 } = &out.content[1] else {
            panic!("{:?}", out.content[1])
        };
        assert_eq!(mime, "image/png");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data_base64)
            .unwrap();
        assert_eq!(png_pixels(&bytes).get_pixel(2, 1).0, [10, 20, 30, 128]);
        assert_eq!(
            out.content[2],
            Content::Text {
                text: PICTURE_LEFT_OUT.into()
            }
        );
        assert_eq!(out.content[3], image("image/png", png.clone()));

        // Stored by an earlier version: inline, and in a tool result (whitespace in the
        // base64 and capitals in the type are taken as they come).
        let mut spaced = b64(LOSSY_WEBP);
        spaced.insert(10, '\n');
        let mut parts = vec![
            Part::Image {
                mime: "image/webp".into(),
                data_base64: b64(&LOSSY_WEBP[..40]),
            },
            Part::ToolResult(ResultRecord {
                call_id: "c1".into(),
                name: "screenshot".into(),
                status: CallStatus::Ok,
                text: "here".into(),
                images: vec![
                    ("Image/WebP".into(), spaced),
                    ("image/webp".into(), b64(b"RIFF\x04\x00\x00\x00WEBP")),
                    ("image/png".into(), png.clone()),
                ],
                source: None,
                notes: Vec::new(),
            }),
        ];
        stored_pictures_with(&worker, &mut parts).await;
        assert_eq!(parts[0], Part::Text(PICTURE_LEFT_OUT.into()));
        let Part::ToolResult(result) = &parts[1] else {
            panic!("{:?}", parts[1])
        };
        assert_eq!(result.text, format!("here\n{PICTURE_LEFT_OUT}"));
        assert_eq!(result.images.len(), 2);
        assert_eq!(result.images[0].0, "image/jpeg");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&result.images[0].1)
            .unwrap();
        assert_eq!(jpeg_pixels(&bytes).dimensions(), (4, 3));
        assert_eq!(result.images[1], ("image/png".to_owned(), png));
    }

    /// [0.0.6 webp-other-paths] llama-server reads a picture by its bytes, not by the type it
    /// is given, so a WebP picture that an MCP tool (or a chat stored by an earlier version)
    /// labels PNG, JPEG or GIF fails the request just the same. It is known by its first
    /// bytes and becomes JPEG or PNG too; a crafted one too large to decode is left out with
    /// the note. Other pictures are kept as they are.
    #[tokio::test]
    async fn webp_pictures_under_another_type_become_jpeg_or_png() {
        use agent::history::{CallStatus, Part, ResultRecord};
        use mcp_host::Content;
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let unb64 = |data: &str| {
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .unwrap()
        };
        let image = |mime: &str, data: String| Content::Image {
            mime: mime.into(),
            data_base64: data,
        };
        let png = b64(b"\x89PNG\r\n\x1a\nkept as it is");
        let worker = test_worker("convert");

        let mut out = mcp_host::ToolOutput {
            content: vec![
                image("image/png", b64(LOSSY_WEBP)),
                image("image/jpeg", b64(LOSSLESS_WEBP)),
                image("image/png", b64(&plain_webp(10_000, 8))),
                image("image/png", png.clone()),
                image("image/png", "AAAA".into()),
            ],
            ..Default::default()
        };
        tool_pictures_with(&worker, &mut out).await;
        let Content::Image { mime, data_base64 } = &out.content[0] else {
            panic!("{:?}", out.content[0])
        };
        assert_eq!(mime, "image/jpeg");
        assert_eq!(jpeg_pixels(&unb64(data_base64)).dimensions(), (4, 3));
        let Content::Image { mime, data_base64 } = &out.content[1] else {
            panic!("{:?}", out.content[1])
        };
        assert_eq!(mime, "image/png");
        let px = png_pixels(&unb64(data_base64));
        assert_eq!(px.get_pixel(2, 1).0, [10, 20, 30, 128]);
        assert_eq!(
            out.content[2],
            Content::Text {
                text: PICTURE_LEFT_OUT.into()
            }
        );
        assert_eq!(out.content[3], image("image/png", png.clone()));
        assert_eq!(out.content[4], image("image/png", "AAAA".into()));

        let mut parts = vec![
            Part::Image {
                mime: "image/gif".into(),
                data_base64: b64(LOSSY_WEBP),
            },
            Part::ToolResult(ResultRecord {
                call_id: "c1".into(),
                name: "screenshot".into(),
                status: CallStatus::Ok,
                text: "here".into(),
                images: vec![
                    ("image/png".into(), b64(LOSSLESS_WEBP)),
                    ("image/png".into(), png.clone()),
                ],
                source: None,
                notes: Vec::new(),
            }),
        ];
        stored_pictures_with(&worker, &mut parts).await;
        let Part::Image { mime, data_base64 } = &parts[0] else {
            panic!("{:?}", parts[0])
        };
        assert_eq!(mime, "image/jpeg");
        assert_eq!(jpeg_pixels(&unb64(data_base64)).dimensions(), (4, 3));
        let Part::ToolResult(result) = &parts[1] else {
            panic!("{:?}", parts[1])
        };
        assert_eq!(result.text, "here");
        assert_eq!(result.images[0].0, "image/png");
        assert_eq!(png_pixels(&unb64(&result.images[0].1)).dimensions(), (3, 2));
        assert_eq!(result.images[1], ("image/png".to_owned(), png));
    }

    /// [0.0.6 webp-other-paths, final round] The bytes decide, not the type a picture is
    /// given: a PNG, JPEG or GIF that a tool (or a chat stored by an earlier version) labels
    /// WebP reaches the model byte for byte under the type it really is, where it used to be
    /// left out with a note that wrongly called it a WebP picture. A real WebP picture is
    /// still turned into JPEG or PNG, and only one that cannot be read is left out, with the
    /// note. Data labelled WebP that is neither WebP nor PNG, JPEG or GIF (here 3 zero bytes)
    /// is left out too, with a note that does not call it WebP: llama-server would refuse
    /// every later request in the chat over it. The same data under another label still goes
    /// as it came (`webp_pictures_under_another_type_become_jpeg_or_png`).
    #[tokio::test]
    async fn pictures_labelled_webp_are_known_by_their_bytes() {
        use agent::history::{CallStatus, Part, ResultRecord};
        use mcp_host::Content;
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let unb64 = |data: &str| {
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .unwrap()
        };
        let image = |mime: &str, data: String| Content::Image {
            mime: mime.into(),
            data_base64: data,
        };
        let png = b64(b"\x89PNG\r\n\x1a\nreally a PNG");
        let jpeg = b64(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0]);
        let gif = b64(b"GIF89a\x01\x00\x01\x00really a GIF");
        let worker = test_worker("convert");

        let mut out = mcp_host::ToolOutput {
            content: vec![
                image("image/webp", png.clone()),
                image(" Image/WebP ", jpeg.clone()),
                image("image/webp", gif.clone()),
                image("image/webp", b64(LOSSY_WEBP)),
                image("image/webp", b64(&LOSSY_WEBP[..40])),
                image("image/webp", "AAAA".into()),
            ],
            ..Default::default()
        };
        tool_pictures_with(&worker, &mut out).await;
        assert_eq!(out.content[0], image("image/png", png.clone()));
        assert_eq!(out.content[1], image("image/jpeg", jpeg.clone()));
        assert_eq!(out.content[2], image("image/gif", gif.clone()));
        let Content::Image { mime, data_base64 } = &out.content[3] else {
            panic!("{:?}", out.content[3])
        };
        assert_eq!(mime, "image/jpeg");
        assert_eq!(jpeg_pixels(&unb64(data_base64)).dimensions(), (4, 3));
        assert_eq!(
            out.content[4],
            Content::Text {
                text: PICTURE_LEFT_OUT.into()
            }
        );
        assert_eq!(
            out.content[5],
            Content::Text {
                text: PICTURE_UNKNOWN_LEFT_OUT.into()
            }
        );

        let mut parts = vec![
            Part::Image {
                mime: "image/webp".into(),
                data_base64: jpeg.clone(),
            },
            Part::ToolResult(ResultRecord {
                call_id: "c1".into(),
                name: "screenshot".into(),
                status: CallStatus::Ok,
                text: "here".into(),
                images: vec![
                    ("image/webp".into(), png.clone()),
                    ("image/webp".into(), b64(LOSSLESS_WEBP)),
                    ("image/webp".into(), "AAAA".into()),
                ],
                source: None,
                notes: Vec::new(),
            }),
            Part::Image {
                mime: "image/webp".into(),
                data_base64: "AAAA".into(),
            },
        ];
        stored_pictures_with(&worker, &mut parts).await;
        assert_eq!(
            parts[0],
            Part::Image {
                mime: "image/jpeg".into(),
                data_base64: jpeg,
            }
        );
        let Part::ToolResult(result) = &parts[1] else {
            panic!("{:?}", parts[1])
        };
        assert_eq!(result.text, format!("here\n{PICTURE_UNKNOWN_LEFT_OUT}"));
        assert_eq!(result.images.len(), 2);
        assert_eq!(result.images[0], ("image/png".to_owned(), png));
        assert_eq!(result.images[1].0, "image/png");
        assert_eq!(png_pixels(&unb64(&result.images[1].1)).dimensions(), (3, 2));
        assert_eq!(parts[2], Part::Text(PICTURE_UNKNOWN_LEFT_OUT.into()));
    }

    /// A JPEG picture of one colour, `w` x `h` pixels.
    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_pixel(w, h, image::Rgb([40, 120, 200]));
        let mut out = Vec::new();
        picture
            .write_to(
                &mut std::io::Cursor::new(&mut out),
                image::ImageFormat::Jpeg,
            )
            .unwrap();
        out
    }

    /// A valid JPEG picture of 1024 x 768 pixels made at least `size` bytes long with
    /// comment segments, which decoders skip.
    fn jpeg_padded_to(size: usize) -> Vec<u8> {
        let small = jpeg(1024, 768);
        let mut out = small[..2].to_vec();
        while out.len() + small.len() < size {
            out.extend_from_slice(&[0xFF, 0xFE, 0xFF, 0xFF]);
            out.extend(std::iter::repeat_n(b'x', 0xFFFF - 2));
        }
        out.extend_from_slice(&small[2..]);
        out
    }

    /// Checks that each channel of the pixel at `(x, y)` is within 8 of `want` (JPEG is
    /// lossy).
    fn assert_near(px: &image::RgbImage, (x, y): (u32, u32), want: [u8; 3]) {
        let got = px.get_pixel(x, y).0;
        let near = got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 8);
        assert!(near, "({x}, {y}) is {got:?}, not about {want:?}");
    }

    /// [0.1.0 Studio] A thumbnail is a JPEG whose longest side is 512 pixels, the picture's
    /// shape kept.
    #[test]
    fn a_thumbnail_is_a_jpeg_at_most_512_px() {
        use image::GenericImageView;
        let jpg = thumbnail(&png(1536, 1024)).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
        let (w, h) = image::load_from_memory(&jpg).unwrap().dimensions();
        assert_eq!((w, h), (512, 341));
    }

    /// [0.1.0 Studio] A picture already within 512 pixels keeps its size and its colour.
    #[test]
    fn a_small_picture_is_not_enlarged() {
        let px = jpeg_pixels(&thumbnail(&png(300, 200)).unwrap());
        assert_eq!(px.dimensions(), (300, 200));
        assert_near(&px, (150, 100), [200, 120, 40]);
    }

    /// [0.1.0 Studio] JPEG and WebP pictures get thumbnails too: a tall one becomes 512 pixels
    /// tall, a wide one 512 wide, colours kept; the smaller side is never under one pixel.
    #[test]
    fn jpeg_and_webp_pictures_get_thumbnails_too() {
        let px = jpeg_pixels(&thumbnail(&jpeg(600, 1200)).unwrap());
        assert_eq!(px.dimensions(), (256, 512));
        assert_near(&px, (128, 256), [40, 120, 200]);

        let px = jpeg_pixels(&thumbnail(&plain_webp(2048, 1024)).unwrap());
        assert_eq!(px.dimensions(), (512, 256));
        assert_near(&px, (256, 128), [90, 90, 90]);

        let px = jpeg_pixels(&thumbnail(&png(MAX_PICTURE_SIDE, 2)).unwrap());
        assert_eq!(px.dimensions(), (512, 1));
    }

    /// [0.1.0 Studio] JPEG has no see-through parts, so a thumbnail shows them on white.
    #[test]
    fn see_through_parts_are_white_in_a_thumbnail() {
        let picture = image::RgbaImage::from_fn(64, 32, |x, _| {
            if x < 32 {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let mut bytes = Vec::new();
        picture
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        let px = jpeg_pixels(&thumbnail(&bytes).unwrap());
        assert_near(&px, (8, 16), [255, 255, 255]);
        assert_near(&px, (56, 16), [0, 0, 255]);
    }

    /// [0.1.0 Studio] GIF and SVG get no thumbnail (the grid shows the original), nor does a
    /// broken picture, one that is not a picture, or one wider or taller than 8,192 pixels.
    #[test]
    fn gif_svg_broken_and_oversized_pictures_get_no_thumbnail() {
        let mut cut = png(64, 64);
        cut.truncate(60);
        let cases: Vec<(&str, Vec<u8>)> = vec![
            ("gif", b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec()),
            (
                "svg",
                b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec(),
            ),
            ("cut short", cut),
            ("not a picture", b"hello".to_vec()),
            ("too wide", png(MAX_PICTURE_SIDE + 1, 2)),
            ("too tall", jpeg(2, MAX_PICTURE_SIDE + 1)),
            ("too wide WebP", plain_webp(10_000, 8)),
        ];
        for (what, bytes) in cases {
            let got = thumbnail(&bytes);
            assert!(
                matches!(got, Err(NotConverted::Unreadable(_))),
                "{what}: {got:?}"
            );
        }
    }

    /// [0.1.0 Studio] The thumbnail worker is the app's binary with the worker flag and then
    /// `thumb`, under the same environment and time limit as the WebP worker.
    #[test]
    fn the_thumbnail_worker_is_the_app_with_the_thumb_argument() {
        let worker = PictureWorker::thumbs();
        assert_eq!(worker.program, std::env::current_exe().unwrap());
        assert_eq!(
            worker.args,
            vec![
                std::ffi::OsString::from("--internal-picture-worker"),
                std::ffi::OsString::from("thumb")
            ]
        );
        assert_eq!(worker.env, runtime::EnvSpec::minimal());
        assert_eq!(worker.timeout, Duration::from_secs(60));
        assert_eq!((THUMB_MODE, THUMB_SIDE), ("thumb", 512));
    }

    /// [0.1.0 Studio] Thumbnails are made in the picture worker, never in the app's own
    /// process.
    #[tokio::test]
    async fn the_worker_makes_thumbnails() {
        let jpg = test_worker("thumb")
            .thumbnail(&png(1536, 1024))
            .await
            .unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
    }

    /// [0.1.0 Studio] In thumbnail mode the worker takes pictures up to 50 MiB, more than
    /// the 20 MB a chat picture may have, and refuses a larger one, or a GIF, as unreadable.
    #[tokio::test]
    async fn the_thumbnail_worker_takes_pictures_up_to_50_mib() {
        let worker = test_worker("thumb");
        let big = jpeg_padded_to(MAX_IMAGE_BYTES + 1024 * 1024);
        assert!(big.len() > MAX_IMAGE_BYTES && big.len() < MAX_THUMB_INPUT_BYTES);
        let jpg = worker.thumbnail(&big).await.unwrap();
        assert_eq!(jpeg_pixels(&jpg).dimensions(), (512, 384));

        let too_big = jpeg_padded_to(MAX_THUMB_INPUT_BYTES + 1);
        let got = worker.thumbnail(&too_big).await;
        let Err(NotConverted::Unreadable(why)) = &got else {
            panic!("{got:?}")
        };
        assert!(why.contains("could not be read whole"), "{why}");

        let got = worker
            .thumbnail(b"GIF89a\x01\x00\x01\x00\x00\x00\x00;")
            .await;
        assert!(matches!(got, Err(NotConverted::Unreadable(_))), "{got:?}");
    }

    /// [0.1.0 Studio] A thumbnail worker that takes longer than its time is stopped, and the
    /// picture gets no thumbnail.
    #[tokio::test]
    async fn a_thumbnail_that_takes_too_long_is_stopped() {
        let worker = PictureWorker {
            timeout: Duration::from_secs(2),
            ..test_worker("hang")
        };
        assert_eq!(
            worker.thumbnail(&png(8, 8)).await,
            Err(NotConverted::Unreadable(
                "making the thumbnail took too long".into()
            ))
        );
    }

    /// [0.1.0 Studio] A worker started in a mode it does not know does nothing with the
    /// picture.
    #[tokio::test]
    async fn the_worker_refuses_a_mode_it_does_not_know() {
        let got = test_worker("other").convert(LOSSY_WEBP).await;
        let Err(NotConverted::Unreadable(why)) = &got else {
            panic!("{got:?}")
        };
        assert!(why.contains("unknown picture worker mode"), "{why}");
    }

    /// Writes a test holds until it lets them go, by the file's path (Task RW3).
    static HELD_WRITES: std::sync::Mutex<Vec<(PathBuf, std::sync::mpsc::Receiver<()>)>> =
        std::sync::Mutex::new(Vec::new());

    /// Holds the write of the file at `path` until the answer is sent (two seconds at most):
    /// a write that holds the async runtime's only thread meanwhile never sees it.
    fn hold_write(path: &Path) -> std::sync::mpsc::Sender<()> {
        let (go, wait) = std::sync::mpsc::channel();
        HELD_WRITES.lock().unwrap().push((path.to_path_buf(), wait));
        go
    }

    /// Called as a write begins: waits when a test holds it ([`hold_write`]).
    pub(super) fn wait_if_held(path: &Path) -> AppResult<()> {
        let held = {
            let mut writes = HELD_WRITES.lock().unwrap();
            let at = writes.iter().position(|(held, _)| held == path);
            at.map(|at| writes.remove(at).1)
        };
        match held {
            Some(wait) => wait
                .recv_timeout(std::time::Duration::from_secs(2))
                .map_err(|_| AppError::internal("the held write was never let go")),
            None => Ok(()),
        }
    }

    fn sha_of(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Task RW3 (C-6): a send's file is written and synced (up to 32 MB) on a thread for
    /// blocking work, so the async runtime goes on meanwhile: on a runtime of one thread, a
    /// task that must run before the write can end still runs, for a picture, a document and
    /// a mention's text alike.
    #[tokio::test(flavor = "current_thread")]
    async fn a_sends_file_is_written_off_the_async_runtimes_thread() {
        let (store, chat, dir) = sending("off-thread").await;
        let let_go = |path: PathBuf| {
            let go = hold_write(&path);
            tokio::spawn(async move { go.send(()).unwrap() })
        };

        let picture_bytes = png(4, 4);
        let released = let_go(dir.join(format!("{}.png", sha_of(&picture_bytes))));
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let images = [picture("image/png", &picture_bytes)];
        let saved = save_images_in(&store, &dir, &worker, chat, &images).await;
        released.await.unwrap();
        assert!(saved.is_ok(), "a picture: {saved:?}");

        let text = b"Read me first.\n";
        let released = let_go(dir.join(format!("{}.txt", sha_of(text))));
        let saved =
            save_documents_in(&store, &dir, chat, &[document("notes.txt", text)], shares()).await;
        released.await.unwrap();
        assert!(saved.is_ok(), "a document: {saved:?}");

        let mention = "A mention's text.";
        let released = let_go(dir.join(format!("{}.txt", sha_of(mention.as_bytes()))));
        let saved = save_text_in(&store, &dir, chat, "note", mention).await;
        released.await.unwrap();
        assert!(saved.is_ok(), "a mention: {saved:?}");
        assert_eq!(store.attachments_for_chat(chat).await.unwrap().len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task M1: an empty attachments folder of its own and a store with one chat.
    async fn sending(name: &str) -> (store::Store, store::ChatId, PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "m1-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let chat = store
            .create_chat(store::NewChat {
                title: "t".into(),
                model_ref: None,
                system_prompt: None,
            })
            .await
            .unwrap();
        (store, chat, dir)
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn document(name: &str, bytes: &[u8]) -> DocumentInput {
        DocumentInput {
            file_name: name.to_owned(),
            data: base64::engine::general_purpose::STANDARD.encode(bytes),
        }
    }

    fn shares() -> Shares<'static> {
        Shares {
            n_ctx: 8192,
            shared_by: 2,
            counter: None,
        }
    }

    /// The files of a deleted chat go with it, except the ones another chat still uses and
    /// whatever is not a file of the attachments folder.
    #[tokio::test]
    async fn a_deleted_chat_takes_its_own_files_with_it() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("attachments");
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let chat = store.create_chat(store::NewChat::default()).await.unwrap();
        let other = store.create_chat(store::NewChat::default()).await.unwrap();
        let (own, shared) = (dir.join("own.pdf"), dir.join("shared.png"));
        let outside = base.path().join("outside.txt");
        let up = dir.join("folder").join("..").join("..").join("outside.txt");
        for file in [&own, &shared, &outside] {
            std::fs::write(file, "x").unwrap();
        }
        let link = dir.join("link.txt");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        for (chat_id, path) in [
            (chat, &own),
            (chat, &shared),
            (other, &shared),
            (chat, &outside),
            (chat, &up),
            (chat, &link),
            (chat, &dir.join("folder")),
            (chat, &dir.join("missing.txt")),
        ] {
            store
                .insert_attachment(store::NewAttachment {
                    chat_id,
                    sha256: "0".repeat(64),
                    mime: "text/plain".into(),
                    file_name: "f".into(),
                    size_bytes: 1,
                    bytes_path: path.display().to_string(),
                    extracted_text: None,
                })
                .await
                .unwrap();
        }
        let unused = store.delete_chat(chat).await.unwrap();
        assert_eq!(unused.len(), 6, "{unused:?}");
        remove_unused(&store, dir.clone(), unused).await;
        assert!(!own.exists());
        assert!(shared.exists() && outside.exists() && dir.join("folder").exists());

        let unused = store.delete_chat(other).await.unwrap();
        remove_unused(&store, dir, unused).await;
        assert!(!shared.exists());
    }

    /// A chat deleted while another chat sends the same file leaves the file to that send,
    /// from before it finds the file in place until its row is there. When the send is
    /// refused, the file goes once it is over.
    #[tokio::test]
    async fn a_deleted_chat_leaves_a_file_another_chat_is_sending() {
        let (store, before, dir) = sending("deleted-while-sent").await;
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let bytes = png(4, 4);
        let file = dir.join(format!("{}.png", sha_of(&bytes)));
        let images = [picture("image/png", &bytes)];
        save_images_in(&store, &dir, &worker, before, &images)
            .await
            .unwrap();
        let sender = store.create_chat(store::NewChat::default()).await.unwrap();

        // The other send found the file in place; its row is not there yet.
        let saving = file_lock(&file).read_owned().await;
        assert!(!write_new(&file, &bytes).unwrap());
        let unused = store.delete_chat(before).await.unwrap();
        assert_eq!(unused, [file.display().to_string()]);
        remove_unused(&store, dir.clone(), unused.clone()).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(file.exists(), "the file being sent stays");
        let row = store::NewAttachment {
            chat_id: sender,
            sha256: sha_of(&bytes),
            mime: "image/png".into(),
            file_name: "f.png".into(),
            size_bytes: bytes.len() as u64,
            bytes_path: file.display().to_string(),
            extracted_text: None,
        };
        store.insert_attachment(row).await.unwrap();
        drop(saving);
        // Once the removal that waited has had its turn, the file is still there.
        drop(file_lock(&file).write_owned().await);
        assert!(file.exists(), "a row points at it now");

        // The same, but the send is refused: nothing uses the file any more.
        let saving = file_lock(&file).read_owned().await;
        let unused = store.delete_chat(sender).await.unwrap();
        remove_unused(&store, dir.clone(), unused).await;
        assert!(file.exists());
        drop(saving);
        let started = std::time::Instant::now();
        while file.exists() {
            assert!(started.elapsed() < Duration::from_secs(10), "it goes");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Every kind of save takes its file's lock before it looks for the file, so a removal
    /// under way ends first and the file is written again.
    #[tokio::test]
    async fn a_save_waits_for_the_removal_of_its_file() {
        let (store, chat, dir) = sending("saved-while-removed").await;
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let (picture_bytes, text, mention) = (png(4, 4), b"a note", "def add");
        let images = [picture("image/png", &picture_bytes)];
        let docs = [document("notes.txt", text)];
        let names = [
            format!("{}.png", sha_of(&picture_bytes)),
            format!("{}.txt", sha_of(text)),
            format!("{}.txt", sha_of(mention.as_bytes())),
        ];
        let mut held = Vec::new();
        for name in &names {
            std::fs::write(dir.join(name), "").unwrap();
            held.push(file_lock(&dir.join(name)).write_owned().await);
        }
        let saves = async {
            tokio::join!(
                save_images_in(&store, &dir, &worker, chat, &images),
                save_documents_in(&store, &dir, chat, &docs, shares()),
                save_text_in(&store, &dir, chat, "calc.py#add", mention),
            )
        };
        let removal = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            for name in &names {
                let path = dir.join(name);
                assert_eq!(std::fs::metadata(&path).unwrap().len(), 0, "not yet saved");
                std::fs::remove_file(path).unwrap();
            }
            drop(held);
        };
        let ((pictures, documents, texts), ()) = tokio::join!(saves, removal);
        assert!(pictures.is_ok() && documents.is_ok() && texts.is_ok());
        for name in &names {
            assert!(std::fs::metadata(dir.join(name)).unwrap().len() > 0);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task M1: a send refused for its second picture keeps nothing of the first: no
    /// attachment of the chat and no file in the attachments folder.
    #[tokio::test]
    async fn a_picture_that_cannot_be_read_takes_back_the_pictures_before_it() {
        let (store, chat, dir) = sending("pictures").await;
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let images = [
            picture("image/png", &png(4, 4)),
            picture("image/png", b"not a picture at all"),
        ];
        let got = save_images_in(&store, &dir, &worker, chat, &images).await;
        assert!(got.is_err(), "the second picture is refused");
        assert_eq!(store.attachments_for_chat(chat).await.unwrap(), []);
        assert_eq!(files_in(&dir), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task M1: a send refused for a file that is neither text nor a PDF keeps nothing of the
    /// files before it, nor of the refused file itself.
    #[tokio::test]
    async fn a_file_that_is_neither_text_nor_a_pdf_leaves_nothing_saved() {
        let (store, chat, dir) = sending("documents").await;
        let docs = [
            document("notes.txt", b"Read me first.\n"),
            document("data.bin", &[0, 1, 2, 3, 0xff, 0xfe, 0, 0x41]),
        ];
        let got = save_documents_in(&store, &dir, chat, &docs, shares()).await;
        let err = got.expect_err("the binary file is refused");
        assert!(
            err.message.contains("neither text nor a PDF"),
            "{}",
            err.message
        );
        assert_eq!(store.attachments_for_chat(chat).await.unwrap(), []);
        assert_eq!(files_in(&dir), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task M1: what a send saved before a later step refused it is taken back: its
    /// attachments go, and so does each file no other attachment still uses (a picture sent
    /// before in the chat stays).
    #[tokio::test]
    async fn a_refused_send_takes_back_what_it_saved_and_keeps_what_others_use() {
        let (store, chat, dir) = sending("take-back").await;
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let sent_before = save_images_in(
            &store,
            &dir,
            &worker,
            chat,
            &[picture("image/png", &png(4, 4))],
        )
        .await
        .unwrap();
        let images = [
            picture("image/png", &png(4, 4)),
            picture("image/png", &png(6, 6)),
        ];
        let saved = save_images_in(&store, &dir, &worker, chat, &images)
            .await
            .unwrap();
        let docs = [document("notes.txt", b"Read me first.\n")];
        let saved_docs = save_documents_in(&store, &dir, chat, &docs, shares())
            .await
            .unwrap();
        assert_eq!(files_in(&dir).len(), 3);

        take_back(&store, &[saved, saved_docs].concat()).await;

        let left = store.attachments_for_chat(chat).await.unwrap();
        assert_eq!(left.len(), 1, "only the picture sent before is left");
        assert_eq!(Some(left[0].id.0), sent_before[0]["attachment_id"].as_i64());
        assert_eq!(
            files_in(&dir),
            [Path::new(&left[0].bytes_path)
                .file_name()
                .unwrap()
                .to_string_lossy()]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task FW1: a picture whose row cannot be inserted (here, for a chat that is gone) leaves
    /// no file of its own behind.
    #[tokio::test]
    async fn a_picture_whose_row_is_not_inserted_leaves_no_file() {
        let (store, _chat, dir) = sending("picture-row").await;
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let gone = store::ChatId(999);
        let got = save_images_in(
            &store,
            &dir,
            &worker,
            gone,
            &[picture("image/png", &png(4, 4))],
        )
        .await;
        assert!(got.is_err(), "no row for a chat that is gone");
        assert_eq!(files_in(&dir), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task FW1: a picture whose row cannot be inserted leaves a file another attachment
    /// already uses (it did not write it).
    #[tokio::test]
    async fn a_picture_whose_row_is_not_inserted_keeps_a_file_it_did_not_write() {
        let (store, chat, dir) = sending("picture-row-shared").await;
        let worker = PictureWorker::of(PathBuf::from("/no/such/program"));
        let image = [picture("image/png", &png(4, 4))];
        save_images_in(&store, &dir, &worker, chat, &image)
            .await
            .unwrap();
        let before = files_in(&dir);
        assert_eq!(before.len(), 1);
        let got = save_images_in(&store, &dir, &worker, store::ChatId(999), &image).await;
        assert!(got.is_err());
        assert_eq!(
            files_in(&dir),
            before,
            "the file the chat's picture uses stays"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Task FW1: the same for a mention's text: no file is left when its row is not inserted.
    #[tokio::test]
    async fn a_text_whose_row_is_not_inserted_leaves_no_file() {
        let (store, _chat, dir) = sending("text-row").await;
        let got = save_text_in(&store, &dir, store::ChatId(999), "calc.py#add", "def add").await;
        assert!(got.is_err(), "no row for a chat that is gone");
        assert_eq!(files_in(&dir), Vec::<String>::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task VB): two sends of the same bytes at once. This one wrote the file but
    /// cannot record it; the other found the file in place and recorded it first. The file
    /// stays, because a row points at it; a file this send wrote that no row points at goes.
    #[tokio::test]
    async fn a_file_this_send_wrote_stays_when_another_sends_row_points_at_it() {
        let (store, chat, dir) = sending("written-shared").await;
        let shared = dir.join(format!("{}.txt", "ab".repeat(32)));
        assert!(
            write_new(&shared, b"def add").unwrap(),
            "this send wrote it"
        );
        store
            .insert_attachment(store::NewAttachment {
                chat_id: chat,
                sha256: "ab".repeat(32),
                mime: "text/plain".into(),
                file_name: "calc.py#add".into(),
                size_bytes: 7,
                bytes_path: shared.display().to_string(),
                extracted_text: Some("def add".into()),
            })
            .await
            .unwrap();
        let alone = dir.join(format!("{}.txt", "cd".repeat(32)));
        assert!(write_new(&alone, b"def sub").unwrap());

        forget_written(&store, &shared, true).await;
        forget_written(&store, &alone, true).await;

        assert_eq!(
            files_in(&dir),
            [format!("{}.txt", "ab".repeat(32))],
            "the file the other send's row points at stays; the one no row points at goes"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task VB): a file that cannot be given its own name leaves no file under the
    /// other name behind, and the send is refused.
    #[tokio::test]
    async fn a_failed_rename_leaves_no_tmp_file() {
        let (_store, _chat, dir) = sending("rename-fails").await;
        let path = dir.join(format!("{}.png", "ef".repeat(32)));
        let got = write_new_with(&path, b"picture", |_, _| {
            Err(std::io::Error::other("the disk said no"))
        });
        assert_eq!(got.expect_err("not written").code, "internal");
        assert_eq!(files_in(&dir), Vec::<String>::new(), "no .tmp is left");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task VB): when the rename fails because another send of the same bytes gave the
    /// file its name first, the file is there: this send did not write it, and no `.tmp` is
    /// left.
    #[tokio::test]
    async fn a_rename_beaten_by_another_send_keeps_its_file_and_no_tmp() {
        let (_store, _chat, dir) = sending("rename-beaten").await;
        let path = dir.join(format!("{}.png", "ef".repeat(32)));
        let got = write_new_with(&path, b"picture", |_, to| {
            std::fs::write(to, b"picture")?;
            Err(std::io::Error::other("the other send was first"))
        });
        assert!(
            !got.expect("the file is there"),
            "this send did not write it"
        );
        assert_eq!(files_in(&dir), [format!("{}.png", "ef".repeat(32))]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task FW2): two sends of the same bytes at once each write their own file under
    /// another name, so one never gives the other's half-written file its name: the second
    /// send runs whole while the first is between its write and its rename, and the first
    /// still finds its own file there. Both are written, one file is left, and no `.tmp`.
    #[tokio::test]
    async fn two_sends_of_the_same_bytes_at_once_each_write_their_own_file() {
        fn the_other_send_runs_now(
            from: &std::path::Path,
            to: &std::path::Path,
        ) -> std::io::Result<()> {
            let other = write_new_with(to, b"picture", |from, to| std::fs::rename(from, to));
            assert!(other.expect("the other send"), "the other send wrote it");
            assert_eq!(
                std::fs::read(from).ok().as_deref(),
                Some(&b"picture"[..]),
                "this send's file is still its own"
            );
            std::fs::rename(from, to)
        }
        let (_store, _chat, dir) = sending("two-at-once").await;
        let path = dir.join(format!("{}.png", "ef".repeat(32)));
        let first = write_new_with(&path, b"picture", the_other_send_runs_now);
        assert!(first.expect("the first send"), "the first send wrote it");
        assert_eq!(files_in(&dir), [format!("{}.png", "ef".repeat(32))]);
        assert_eq!(std::fs::read(&path).unwrap(), b"picture");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task RW2, R2-31): a send's file is on the disk before it is given its own name,
    /// so a power cut after the rename never leaves an empty or short file under that name.
    #[tokio::test]
    async fn a_sends_file_is_on_the_disk_before_it_gets_its_name() {
        let (_store, _chat, dir) = sending("synced").await;
        let path = dir.join(format!("{}.png", "aa".repeat(32)));
        let got = write_new_with(&path, b"picture", |from, to| {
            if !crate::voice::voices::was_synced(from) {
                return Err(std::io::Error::other(
                    "given its name before its bytes were on the disk",
                ));
            }
            std::fs::rename(from, to)
        });
        match got {
            Ok(written) => assert!(written, "this send wrote it"),
            Err(e) => panic!("not written: {}", e.details),
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"picture");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task RW2, R2-31): a file under the name that does not hold as many bytes as the
    /// send (left empty or short by a power cut) is written again, not trusted for every later
    /// attachment of the same bytes; one of the right length is used as it is.
    #[tokio::test]
    async fn a_damaged_file_under_the_name_is_written_again() {
        let (_store, _chat, dir) = sending("damaged").await;
        for (left, label) in [(&b""[..], "empty"), (&b"pict"[..], "short")] {
            let path = dir.join(format!("{}.png", "bb".repeat(32)));
            std::fs::write(&path, left).unwrap();
            assert!(
                write_new(&path, b"picture").unwrap(),
                "an {label} file is written again"
            );
            assert_eq!(std::fs::read(&path).unwrap(), b"picture", "{label}");
            assert!(
                !write_new(&path, b"picture").unwrap(),
                "a whole file is used as it is"
            );
            std::fs::remove_file(&path).unwrap();
        }
        assert_eq!(files_in(&dir), Vec::<String>::new(), "no .tmp is left");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task RW2, FW2 leftover): at start, a send's file under its other name that the app
    /// closed on (or a power cut left) goes once it is ten minutes old, in either name this code
    /// gives it (`<sha>.<ext>.<pid>-<n>.tmp`, and `<sha>.tmp` from before Task FW2). A newer
    /// one may be a send of another copy of the app still running, and stays; so does every
    /// file this code does not name, and anything that is not a file.
    #[tokio::test]
    async fn a_sends_file_the_app_closed_on_is_swept_at_start() {
        let (_store, _chat, dir) = sending("sweep").await;
        let now = std::time::SystemTime::now();
        let sha = "cd".repeat(32);
        let aged = |name: &str, minutes: u64| {
            let path = dir.join(name);
            std::fs::write(&path, b"half").unwrap();
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(now - std::time::Duration::from_secs(minutes * 60))
                .unwrap();
        };
        aged(&format!("{sha}.png.4242-7.tmp"), 11);
        aged(&format!("{sha}.tmp"), 11);
        aged(&format!("{sha}.pdf.4242-8.tmp"), 1);
        aged(&format!("{sha}.png"), 11);
        aged("notes.tmp", 11);
        aged(&format!("{}.png.4242-9.tmp", "CD".repeat(32)), 11);
        aged(&format!("{sha}.png.42x-9.tmp"), 11);
        std::fs::create_dir(dir.join(format!("{sha}.txt.1-2.tmp"))).unwrap();

        assert_eq!(
            sweep_temporary(&dir, now),
            2,
            "the two old files this code named"
        );

        let mut left = vec![
            format!("{sha}.pdf.4242-8.tmp"),
            format!("{sha}.png"),
            format!("{sha}.png.42x-9.tmp"),
            format!("{sha}.txt.1-2.tmp"),
            format!("{}.png.4242-9.tmp", "CD".repeat(32)),
            "notes.tmp".to_owned(),
        ];
        left.sort();
        assert_eq!(files_in(&dir), left);
        assert_eq!(
            sweep_temporary(&dir.join("gone"), now),
            0,
            "no folder yet: nothing to do"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
