//! Every sentence a dictation error shows (0.4.0, speaking instead of typing). The webview
//! shows `message` then `next_step` (`src/store/dictate.ts`); its own words for the
//! microphone's errors are in `src/lib/words.ts` (`DICTATE`).
//!
//! **Privacy.** No error here holds the audio, a transcript or the name of a file: `details`
//! (which [`AppError::new`] logs) holds only the engine's own lines, with the model's files
//! named by file name, or a size.

use crate::error::AppError;

/// No speech-to-text model is on this computer.
pub fn no_model() -> AppError {
    AppError::new(
        "dictate_no_model",
        "To type with your voice, get the free speech model first.",
        "Open Voice → Get models and download the speech model. It is a one-time download.",
        String::new(),
    )
}

/// The recording holds no words: silence, or too quiet.
pub fn nothing_heard() -> AppError {
    AppError::new(
        "dictate_nothing_heard",
        "I couldn't hear any words.",
        "Try again, a little closer to the microphone.",
        String::new(),
    )
}

/// The speech model's engine did not start, or ended twice while it listened.
pub fn engine_failed(details: impl Into<String>) -> AppError {
    AppError::new(
        "dictate_engine_failed",
        "The speech model didn't start.",
        "Try again. If it keeps happening, remove it in Voice → Get models and download it again.",
        details,
    )
}

/// The engine cannot hear with the model it loaded (no audio part, or no transcription in
/// this build of the engine).
pub fn cant_hear(details: impl Into<String>) -> AppError {
    AppError::new(
        "dictate_cant_hear",
        "This version of the app can't turn speech into text with that model.",
        "Update the app, or remove the model in Voice → Get models and download it again.",
        details,
    )
}

/// An attached audio file that cannot be read.
pub fn bad_audio() -> AppError {
    AppError::new(
        "dictate_bad_audio",
        "This audio file can't be read.",
        "Use a WAV, MP3, FLAC or Ogg file.",
        String::new(),
    )
}

/// Audio longer than [`super::transcribe::MAX_AUDIO_SECONDS`].
pub fn too_long() -> AppError {
    AppError::new(
        "dictate_too_long",
        "That recording is longer than 10 minutes.",
        "Use a shorter one.",
        String::new(),
    )
}

/// Audio larger than [`super::transcribe::MAX_FILE_BYTES`] (or a recording past its limit).
pub fn too_big(bytes: usize) -> AppError {
    AppError::new(
        "dictate_too_big",
        "That audio file is larger than 32 MB.",
        "Use a smaller one.",
        format!("{bytes} bytes"),
    )
}

/// The person stopped it, or the app is closing: the webview says nothing.
pub fn cancelled() -> AppError {
    AppError::new(
        "dictate_cancelled",
        "Stopped.",
        String::new(),
        String::new(),
    )
}

/// The engine answered with an error of its own.
pub fn failed(details: impl Into<String>) -> AppError {
    AppError::new(
        "dictate_failed",
        "Your speech couldn't be turned into text.",
        "Try again.",
        details,
    )
}

/// Every error code above, for the tests and the webview's mock.
#[cfg(test)]
pub const CODES: &[&str] = &[
    "dictate_no_model",
    "dictate_nothing_heard",
    "dictate_engine_failed",
    "dictate_cant_hear",
    "dictate_bad_audio",
    "dictate_too_long",
    "dictate_too_big",
    "dictate_cancelled",
    "dictate_failed",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Vec<AppError> {
        vec![
            no_model(),
            nothing_heard(),
            engine_failed("x"),
            cant_hear("x"),
            bad_audio(),
            too_long(),
            too_big(1),
            cancelled(),
            failed("x"),
        ]
    }

    #[test]
    fn every_error_has_its_code_and_plain_words() {
        let errors = all();
        let codes: Vec<&str> = errors.iter().map(|e| e.code.as_str()).collect();
        assert_eq!(codes, CODES);
        for e in &errors {
            for words in [&e.message, &e.next_step] {
                assert!(!words.contains('_'), "{words}");
                assert!(!words.contains('\u{2014}'), "no em dash: {words}");
                for code_word in ["llama", "ASR", "mmproj", "endpoint", "dictat"] {
                    assert!(!words.contains(code_word), "{words}");
                }
            }
        }
    }

    #[test]
    fn the_webview_mock_answers_with_the_same_words() {
        // The preview harness's mock (e2e/preview/mock/ipc.ts) says the backend's words.
        let mock = include_str!("../../../e2e/preview/mock/ipc.ts");
        for e in [no_model(), nothing_heard()] {
            assert!(mock.contains(&e.code), "{}", e.code);
            assert!(mock.contains(&e.message), "{}", e.message);
        }
    }
}
