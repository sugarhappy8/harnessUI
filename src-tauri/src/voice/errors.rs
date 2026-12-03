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

// ---- making a voice -----------------------------------------------------------------------

/// The code of a name that breaks a rule: empty, too long, or with a colon.
pub const NAME_INVALID: &str = "voice_name_invalid";
/// The code of a name another voice has, however it is typed.
pub const NAME_TAKEN: &str = "voice_name_taken";
/// The code of a voice asked for without the consent statement of this version.
pub const CONSENT_MISSING: &str = "voice_consent_missing";
/// The code of a reference with less speech than the shortest one.
pub const AUDIO_TOO_SHORT: &str = "voice_audio_too_short";
/// The code of a reference with more speech than the longest one.
pub const AUDIO_TOO_LONG: &str = "voice_audio_too_long";
/// The code of a recording that could not be read when the reference was made.
pub const AUDIO_UNREADABLE: &str = "voice_audio_unreadable";

/// A file of *Make a voice* whose kind is not read: an M4A file, or anything not MP3, WAV,
/// FLAC or Ogg.
pub const FILE_KIND_UNREADABLE: &str =
    "This kind of file can't be read. Use MP3, WAV, FLAC or OGG.";
/// A file whose name says it is sound the app reads, but whose bytes could not be read.
pub const FILE_DAMAGED: &str = "This file can't be read. It may be damaged.";
/// A file that is not there any more, or is not a file.
pub const FILE_MISSING: &str = "This file can't be opened. It may have been moved or deleted.";
/// A file with less than a second of sound (`voice::decode::MIN_SECONDS`).
pub const FILE_TOO_SHORT: &str = "This file has less than a second of sound.";
/// A file with more than 30 minutes of sound (`voice::decode::MAX_SECONDS`).
pub const FILE_TOO_LONG: &str = "This file is longer than 30 minutes. Use a shorter one.";
/// A file larger than 500 MB on disk (`voice::decode::MAX_FILE_BYTES`).
pub const FILE_TOO_BIG: &str = "This file is larger than 500 MB. Use a smaller one.";
/// A file that is silent, or whose two channels cancel each other out.
pub const FILE_NO_SOUND: &str = "There's no usable sound in this file.";
/// A file that would take the files read past 30 minutes of sound in all.
pub const FILE_OVER_TOTAL: &str =
    "With this file the recordings come to more than 30 minutes. Use fewer or shorter files.";
/// The analysis's problem: the files hold less speech than the shortest reference.
pub const TOO_LITTLE_SPEECH: &str = "The files need at least 5 seconds of speech in all.";

/// The name is empty, or only spaces.
pub fn name_empty() -> AppError {
    AppError::new(
        NAME_INVALID,
        "Give the voice a name.",
        "Type a name of 1 to 40 characters.",
        "the name is empty",
    )
}

/// The name has a colon, which would end it early in a "Name:" line.
pub fn name_has_colon() -> AppError {
    AppError::new(
        NAME_INVALID,
        "A name can't have a colon in it.",
        "Take the colon out of the name.",
        "the name has a colon",
    )
}

/// The name is longer than 40 characters.
pub fn name_too_long() -> AppError {
    AppError::new(
        NAME_INVALID,
        "A name can have at most 40 characters.",
        "Use a shorter name.",
        "the name is longer than 40 characters",
    )
}

/// Another voice has this name, however it is typed. The name is not repeated.
pub fn name_taken() -> AppError {
    AppError::new(
        NAME_TAKEN,
        "You already have a voice with that name.",
        "Pick another name.",
        "another voice has the same name",
    )
}

/// The voice was asked for without the statement of this version: none was sent, or one
/// the person saw before it changed.
pub fn consent_missing() -> AppError {
    AppError::new(
        CONSENT_MISSING,
        "Confirm that you have the right to clone this voice.",
        "Tick the box under the statement, then save again.",
        "no consent of the current version was given",
    )
}

/// The parts picked hold less than 5 seconds of speech (`MIN_REFERENCE_SECONDS`).
pub fn too_little_speech() -> AppError {
    AppError::new(
        AUDIO_TOO_SHORT,
        "Pick at least 5 seconds of speech.",
        "Make the parts longer or add one, over speech and not silence.",
        "the reference is shorter than 5 seconds",
    )
}

/// The parts picked hold more than 15 seconds (`MAX_REFERENCE_SECONDS`).
pub fn too_much_speech() -> AppError {
    AppError::new(
        AUDIO_TOO_LONG,
        "Pick at most 15 seconds of speech.",
        "Make the parts shorter or remove one.",
        "the parts are longer than 15 seconds",
    )
}

/// More parts than a reference holds (`MAX_PARTS`).
pub fn too_many_parts() -> AppError {
    AppError::new(
        AUDIO_TOO_LONG,
        "Pick at most 15 parts.",
        "Remove a part, or make one part longer.",
        "more parts than a reference holds",
    )
}

/// The files the parts are in come to more than the most an analysis keeps (30 minutes):
/// they changed after they were read, or did not come from the analysis.
pub fn recordings_too_long() -> AppError {
    AppError::new(
        AUDIO_TOO_LONG,
        "The recordings come to more than 30 minutes in all.",
        "Use fewer or shorter files, then add them again.",
        "the recordings the parts are in pass the longest total",
    )
}

/// A recording read when the files were added cannot be read now. Which one is not said.
pub fn recording_unreadable() -> AppError {
    AppError::new(
        AUDIO_UNREADABLE,
        "One of the recordings can't be read now.",
        "Check that the files are still there, then add them again.",
        "a recording could not be read again",
    )
}

/// The reference could not be written to the Voice folder. `details` are the system's
/// words for why, with no path.
pub fn voice_not_saved(details: impl Into<String>) -> AppError {
    AppError::new(
        "storage",
        "The voice could not be saved.",
        "Make sure the disk is not full and the Voice folder in Settings can be written to, then try again.",
        details,
    )
}

/// A saved voice's reference recording is not in the Voice folder, or cannot be read.
pub fn reference_missing() -> AppError {
    AppError::new(
        "not_found",
        "This voice's recording can't be found.",
        "If you changed the Voice folder in Settings, change it back. Or delete the voice and make it again.",
        "the reference recording is missing or unreadable",
    )
}

/// The voice was deleted, but its recording could not be removed from the Voice folder.
/// `details` are the system's words for why, with no path.
pub fn reference_not_removed(details: impl Into<String>) -> AppError {
    AppError::new(
        "storage",
        "The voice is deleted, but its recording could not be removed.",
        "You can remove it from the voices folder inside the Voice folder yourself.",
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
            name_empty(),
            name_has_colon(),
            name_too_long(),
            name_taken(),
            consent_missing(),
            too_little_speech(),
            too_much_speech(),
            too_many_parts(),
            recordings_too_long(),
            recording_unreadable(),
            voice_not_saved("No space left on device (os error 28)"),
            reference_missing(),
            reference_not_removed("Permission denied (os error 13)"),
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
        for rule in [
            READ_SPEED_OUT_OF_RANGE,
            KEEP_LOADED_OUT_OF_RANGE,
            FILE_KIND_UNREADABLE,
            FILE_DAMAGED,
            FILE_MISSING,
            FILE_TOO_SHORT,
            FILE_TOO_LONG,
            FILE_TOO_BIG,
            FILE_NO_SOUND,
            FILE_OVER_TOTAL,
            TOO_LITTLE_SPEECH,
        ] {
            assert!(rule.ends_with('.') && !rule.contains('!'), "{rule}");
        }
    }

    #[test]
    fn making_a_voice_fails_with_the_contracts_codes() {
        for e in [name_empty(), name_has_colon(), name_too_long()] {
            assert_eq!(e.code, "voice_name_invalid");
        }
        assert_eq!(name_taken().code, "voice_name_taken");
        assert_eq!(consent_missing().code, "voice_consent_missing");
        assert_eq!(too_little_speech().code, "voice_audio_too_short");
        assert_eq!(recording_unreadable().code, "voice_audio_unreadable");
        for e in [too_much_speech(), too_many_parts(), recordings_too_long()] {
            assert_eq!(e.code, "voice_audio_too_long");
        }
        // The words the controller ruled, and the dialog's own for the same limits.
        assert_eq!(
            too_little_speech().message,
            "Pick at least 5 seconds of speech."
        );
        assert_eq!(
            too_much_speech().message,
            "Pick at most 15 seconds of speech."
        );
        assert_eq!(FILE_NO_SOUND, "There's no usable sound in this file.");
        assert_eq!(
            FILE_KIND_UNREADABLE,
            "This kind of file can't be read. Use MP3, WAV, FLAC or OGG."
        );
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
