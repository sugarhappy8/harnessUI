//! Voice's backend wording: every sentence a Voice error shows, in plain English, one
//! function a sentence.
//!
//! Each error is a four-part [`AppError`]: a code the webview can test, a message and a next
//! step in plain words, and details for a bug report. No message, and no details, holds the
//! text to speak, a voice's name, a transcript or the path of a person's file: the details
//! are the voice engine's own last lines with the model files named by file name only
//! (`engine::without_paths`), or a fixed phrase.

use crate::error::AppError;

/// The code of every failure of the voice engine itself: it could not start, its model cannot
/// speak, or it stopped while it was speaking.
pub const ENGINE_FAILED: &str = "voice_engine_failed";
/// The code of a request that was stopped: by the person, by a stop of the engine, or because
/// the engine gave way to a chat model or a Studio job. The webview shows nothing for it.
pub const CANCELLED: &str = "voice_cancelled";

/// Voice's settings: the read-aloud speed is outside [`super::prefs::READ_SPEED_RANGE`].
pub const READ_SPEED_OUT_OF_RANGE: &str = "Choose a speed from 0.75× to 1.5×.";
/// Voice's settings: the minutes the engine stays loaded are not a whole number within
/// [`super::prefs::KEEP_LOADED_RANGE`].
pub const KEEP_LOADED_OUT_OF_RANGE: &str = "Choose a whole number of minutes from 0 to 60.";

/// The Voice folder given is not a full path: it would be read from the folder the app was
/// started in.
pub fn folder_not_full_path() -> AppError {
    AppError::new(
        "bad_request",
        "Pick an existing folder.",
        "Choose the folder again.",
        String::new(),
    )
}

/// The voice engine could not start: its process did not start, ended while the model loaded,
/// or did not answer. `details` are the engine's own last lines.
pub fn engine_not_started(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "The voice engine could not start.",
        "Try again, or pick a smaller model.",
        details,
    )
}

/// One of the voice model's two files is no longer where it was.
pub fn model_files_missing() -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "This voice model's files could not be found.",
        "Delete the model in Voice and get it again.",
        "a file of the voice model is missing",
    )
}

/// The engine started, but the model it loaded cannot speak: its speech part (the second
/// file) did not load, so it came up as a text model.
pub fn no_speech_part() -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "This model's speech part did not load, so it cannot speak.",
        "Delete the model in Voice and get it again.",
        "the engine does not list audio among what the loaded model gives",
    )
}

/// The voice engine stopped by itself while it was speaking, a second time: it was started
/// again once already for this request. `details` are the engine's own last lines.
pub fn engine_stopped_speaking(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "The voice engine stopped while it was speaking.",
        "Make it again. If it keeps happening, try a smaller model.",
        details,
    )
}

/// The engine runs, but no whole answer came for this request (it took too long, or the
/// answer could not be read).
pub fn speech_not_finished(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "The voice engine could not finish speaking.",
        "Try again. If it keeps happening, try a smaller model.",
        details,
    )
}

/// The engine refused the request (a setting this model does not take, or a voice it does
/// not have). `details` are the status and the engine's own words.
pub fn request_refused(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "This voice model could not speak that.",
        "Try another voice or another model.",
        details,
    )
}

/// The request was stopped before it was spoken. `details` say what stopped it, in a fixed
/// phrase.
pub fn cancelled(details: &'static str) -> AppError {
    AppError::new(
        CANCELLED,
        "Speaking was stopped.",
        "Start it again when you want it.",
        details,
    )
}

/// What stopped a request ([`cancelled`]'s details).
pub mod why {
    /// The caller cancelled its own request.
    pub const BY_REQUEST: &str = "the request was cancelled";
    /// The voice engine was stopped (the person's Stop, quitting, an update).
    pub const ENGINE_STOPPED: &str = "the voice engine was stopped";
    /// The voice engine left the graphics card to a chat model or a Studio job.
    pub const GAVE_WAY: &str =
        "the voice engine left the graphics card to the chat model or to Studio";
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sentence is plain: it ends with a full stop, shouts nothing and names no part of
    /// the machinery.
    #[test]
    fn every_sentence_is_plain() {
        let errors = [
            folder_not_full_path(),
            engine_not_started("lines"),
            model_files_missing(),
            no_speech_part(),
            engine_stopped_speaking("lines"),
            speech_not_finished("lines"),
            request_refused("HTTP 400"),
            cancelled(why::BY_REQUEST),
        ];
        for e in &errors {
            for sentence in [&e.message, &e.next_step] {
                assert!(sentence.ends_with('.'), "{sentence}");
                assert!(!sentence.contains('!'), "{sentence}");
                for jargon in [
                    "llama", "mmproj", "GGUF", "server", "GPU", "CPU", "HTTP", "_",
                ] {
                    assert!(!sentence.contains(jargon), "{sentence}: {jargon}");
                }
            }
        }
        for rule in [READ_SPEED_OUT_OF_RANGE, KEEP_LOADED_OUT_OF_RANGE] {
            assert!(rule.ends_with('.') && !rule.contains('!'), "{rule}");
        }
    }

    #[test]
    fn the_codes_are_the_contracts() {
        assert_eq!(engine_not_started("x").code, "voice_engine_failed");
        assert_eq!(model_files_missing().code, "voice_engine_failed");
        assert_eq!(no_speech_part().code, "voice_engine_failed");
        assert_eq!(engine_stopped_speaking("x").code, "voice_engine_failed");
        assert_eq!(speech_not_finished("x").code, "voice_engine_failed");
        assert_eq!(request_refused("x").code, "voice_engine_failed");
        assert_eq!(cancelled(why::GAVE_WAY).code, "voice_cancelled");
        assert_eq!(folder_not_full_path().code, "bad_request");
    }

    /// The words a model that cannot speak gets say that its speech part did not load.
    #[test]
    fn a_model_that_cannot_speak_says_its_speech_part_did_not_load() {
        assert_eq!(
            no_speech_part().message,
            "This model's speech part did not load, so it cannot speak."
        );
    }
}
