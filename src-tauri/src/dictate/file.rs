//! Long-recording file transcription (0.7.0 C12): streams an audio file up to 3 hours / 2 GiB
//! off disk using `voice::decode::decode_file_stream`, buffers ~35 s at a time, cuts pieces <= 30 s
//! at quiet points, transcribes each piece with `DictateEngine`, and emits incremental
//! [`PROGRESS_EVENT`] updates without writing anything to disk until the user chooses *Save*.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

use super::engine::{DictateEngine, ModelFiles, Piece};
use super::errors;
use super::subtitles::{TimedText, TranscriptFormat, format_transcript};
use super::transcribe;
use crate::error::{AppError, AppResult};

/// Progress event sent to the main window as each piece of a recording finishes.
pub const PROGRESS_EVENT: &str = "dictate-file-progress";

/// Largest recording accepted for file transcription: 2 GiB.
pub const MAX_RECORDING_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Longest recording accepted for file transcription: 3 hours.
pub const MAX_RECORDING_SECONDS: f64 = 3.0 * 3600.0;

/// Streaming buffer window before cutting at a quiet point (~35 s at 24 kHz).
const BUFFER_SECONDS: f64 = 35.0;

/// Event payload emitted on [`PROGRESS_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictateFileProgress {
    pub request_id: String,
    pub done_seconds: f64,
    pub total_seconds: Option<f64>,
    pub segment: TimedText,
}

/// Answer of `dictate_transcribe_file`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DictateFileResult {
    pub segments: Vec<TimedText>,
    pub text: String,
    pub seconds: f64,
    /// False when part of the recording could not be read, so the transcript is not all of it.
    pub whole: bool,
}

/// Refuses paths inside any of `forbidden` (the app's own folders).
pub fn check_source_path(path: &Path, forbidden: &[PathBuf]) -> AppResult<PathBuf> {
    if !path.is_absolute() {
        return Err(AppError::bad_request("Choose a file on this computer."));
    }
    let canonical = dunce::canonicalize(path).map_err(|_| errors::bad_audio())?;
    if !canonical.is_file() {
        return Err(errors::bad_audio());
    }
    for f in forbidden {
        if let Ok(fc) = dunce::canonicalize(f)
            && canonical.starts_with(&fc)
        {
            return Err(AppError::bad_request(
                "Files inside the app's own folders cannot be transcribed here.",
            ));
        }
    }
    let size = canonical.metadata().map_err(|_| errors::bad_audio())?.len();
    if size > MAX_RECORDING_BYTES {
        return Err(AppError::bad_request("That recording is larger than 2 GB."));
    }
    Ok(canonical)
}

/// Streams `path` through Symphonia, splits into <= 30 s pieces at quiet points, and transcribes
/// each piece on `engine`, emitting [`PROGRESS_EVENT`] after each non-empty segment.
pub async fn transcribe_file(
    app: &AppHandle,
    engine: &Arc<DictateEngine>,
    model: &ModelFiles,
    request_id: &str,
    path: &Path,
    forbidden: &[PathBuf],
    cancel: CancellationToken,
) -> AppResult<DictateFileResult> {
    let source = check_source_path(path, forbidden)?;
    let rate = voice::decode::REFERENCE_RATE;
    let target_buf = (BUFFER_SECONDS * f64::from(rate)) as usize;

    // Channel of (start_s, end_s, wav_bytes) pieces produced on a blocking decode thread so
    // decoding never blocks the async runtime and stays bounded in memory (~2 buffered pieces).
    let (tx, mut rx) = tokio::sync::mpsc::channel::<(f64, f64, Vec<u8>)>(2);
    let cancel_decode = cancel.clone();
    let decode_handle = tokio::task::spawn_blocking(move || {
        let mut buf: Vec<f32> = Vec::with_capacity(target_buf + 4096);
        let mut cursor_samples: u64 = 0;

        let flush_ready =
            |buf: &mut Vec<f32>, cursor: &mut u64, final_flush: bool| -> Result<(), AppError> {
                loop {
                    if cancel_decode.is_cancelled() {
                        return Err(errors::cancelled());
                    }
                    if !final_flush && buf.len() < target_buf {
                        break;
                    }
                    if buf.is_empty() {
                        break;
                    }
                    let ranges = transcribe::split(buf, rate);
                    let Some(first) = ranges.first() else {
                        if final_flush {
                            buf.clear();
                        }
                        break;
                    };
                    // When not final_flush, only emit the first cut piece and keep the remainder.
                    let emit_ranges: Vec<_> = if final_flush {
                        ranges
                    } else {
                        vec![first.clone()]
                    };
                    let mut consumed = 0usize;
                    for r in emit_ranges {
                        if cancel_decode.is_cancelled() {
                            return Err(errors::cancelled());
                        }
                        let piece = &buf[r.clone()];
                        let start_s = (*cursor + r.start as u64) as f64 / f64::from(rate);
                        let end_s = (*cursor + r.end as u64) as f64 / f64::from(rate);
                        if !transcribe::is_silent(piece) {
                            let wav = transcribe::wav16(piece, rate);
                            if tx.blocking_send((start_s, end_s, wav)).is_err() {
                                return Err(errors::cancelled());
                            }
                        }
                        consumed = r.end;
                    }
                    *cursor += consumed as u64;
                    buf.drain(..consumed);
                    if final_flush {
                        break;
                    }
                }
                Ok(())
            };

        let res = voice::decode::decode_file_stream(
            &source,
            MAX_RECORDING_BYTES,
            MAX_RECORDING_SECONDS,
            |block| {
                if cancel_decode.is_cancelled() {
                    return Err(errors::cancelled());
                }
                buf.extend_from_slice(block);
                flush_ready(&mut buf, &mut cursor_samples, false)
            },
        );
        match res {
            Ok(read) => {
                flush_ready(&mut buf, &mut cursor_samples, true)?;
                Ok(read)
            }
            Err(voice::decode::StreamDecodeError::Stop(err)) => Err(err),
            Err(voice::decode::StreamDecodeError::Decode(e)) => Err(map_decode_error(e)),
        }
    });

    let mut segments: Vec<TimedText> = Vec::new();
    while let Some((start_s, end_s, wav)) = rx.recv().await {
        if cancel.is_cancelled() {
            return Err(errors::cancelled());
        }
        let piece = Piece {
            wav,
            seconds: (end_s - start_s).max(0.5),
        };
        let texts = engine.transcribe(model, &[piece], &cancel).await?;
        let cleaned = transcribe::join(&texts);
        if !cleaned.is_empty() {
            let segment = TimedText {
                start_s,
                end_s,
                text: cleaned,
            };
            let _ = app.emit_to(
                crate::MAIN_WINDOW,
                PROGRESS_EVENT,
                DictateFileProgress {
                    request_id: request_id.to_owned(),
                    done_seconds: end_s,
                    total_seconds: None,
                    segment: segment.clone(),
                },
            );
            segments.push(segment);
        }
    }

    let read = decode_handle.await.map_err(AppError::internal)??;
    let text = super::subtitles::to_txt(&segments);
    Ok(DictateFileResult {
        segments,
        text,
        seconds: read.seconds,
        whole: read.whole,
    })
}

fn map_decode_error(err: voice::decode::DecodeError) -> AppError {
    use voice::decode::DecodeError;
    match err {
        DecodeError::TooBig => AppError::bad_request("That recording is larger than 2 GB."),
        DecodeError::TooLong => AppError::bad_request("That recording is longer than 3 hours."),
        DecodeError::TooShort => errors::nothing_heard(),
        DecodeError::Unreadable | DecodeError::Unopenable => errors::bad_audio(),
    }
}

/// Saves a formatted transcript to `path` via `.partial` + rename, refusing app folders via
/// `artifacts::export_text_file`. Recordings themselves never touch disk.
pub async fn save_transcript(
    segments: Vec<TimedText>,
    format: TranscriptFormat,
    path: String,
    forbidden: Vec<PathBuf>,
) -> AppResult<()> {
    tokio::task::spawn_blocking(move || {
        let content = format_transcript(&segments, format);
        crate::artifacts::export_text_file(&path, format.extension(), &forbidden, &content)?;
        Ok(())
    })
    .await
    .map_err(AppError::internal)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_says_whether_the_whole_recording_was_read() {
        let answer = DictateFileResult {
            segments: Vec::new(),
            text: String::new(),
            seconds: 600.0,
            whole: false,
        };
        assert_eq!(
            serde_json::to_value(answer).unwrap(),
            serde_json::json!({"segments": [], "text": "", "seconds": 600.0, "whole": false})
        );
    }

    #[tokio::test]
    async fn save_transcript_writes_cleanly_and_refuses_forbidden_folders() {
        let dir = tempfile::tempdir().unwrap();
        let forbidden_dir = tempfile::tempdir().unwrap();
        let segs = vec![TimedText {
            start_s: 0.0,
            end_s: 2.5,
            text: "Hello transcript.".into(),
        }];

        let ok_path = dir.path().join("notes.srt");
        save_transcript(
            segs.clone(),
            TranscriptFormat::Srt,
            ok_path.to_string_lossy().into_owned(),
            vec![forbidden_dir.path().to_path_buf()],
        )
        .await
        .unwrap();
        let body = std::fs::read_to_string(&ok_path).unwrap();
        assert!(body.contains("00:00:00,000 --> 00:00:02,500"));
        assert!(body.contains("Hello transcript."));

        // Saving inside a forbidden app folder is refused.
        let bad_path = forbidden_dir.path().join("nope.txt");
        let err = save_transcript(
            segs,
            TranscriptFormat::Txt,
            bad_path.to_string_lossy().into_owned(),
            vec![forbidden_dir.path().to_path_buf()],
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "bad_request");
        assert!(!bad_path.exists());
    }
}
