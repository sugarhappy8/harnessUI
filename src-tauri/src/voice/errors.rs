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
/// Voice's settings: *Read aloud on* names something that is not a paired computer's id.
pub const READ_ON_UNKNOWN: &str = "Choose this computer or one of your paired computers.";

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

/// The code of [`settings_newer`].
pub const SETTINGS_NEWER: &str = "voice_settings_newer";

/// Voice's settings were saved by a newer version of the app (Task RW3): a change is not saved
/// over them.
pub fn settings_newer() -> AppError {
    AppError::new(
        SETTINGS_NEWER,
        "These Voice settings were saved by a newer version of the app.",
        "Update the app to change them.",
        "the saved Voice preferences are of a newer version",
    )
}

/// The code of [`folder_missing`].
pub const FOLDER_MISSING: &str = "voice_folder_missing";

/// The Voice folder the person chose is not there when a clip or a voice is to be written
/// (Task RW3): most often a drive that is not connected now. It is not made again on the disk
/// the app runs from. The details name no path.
pub fn folder_missing() -> AppError {
    AppError::new(
        FOLDER_MISSING,
        "The Voice folder is not there.",
        "Connect its drive, or choose another folder in Settings, then Voice.",
        "the Voice folder chosen in the settings is not there",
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

/// One of a voice model's files is not where the person keeps it (added with *Use it where it
/// is*): on a drive that is not connected now, or moved. They were never downloaded, so the
/// words say to connect the drive or add them again, not to get the model again.
pub fn local_files_missing() -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "This voice model's files are not where they were.",
        "Connect the drive or folder that holds them, or add the files again.",
        "a file of the voice model the person keeps elsewhere is missing",
    )
}

/// The code of [`no_runtime`].
pub const NO_RUNTIME: &str = "voice_no_runtime";

/// No backend could run the voice engine, after the probes were made again: the app's own
/// engine is missing or cannot run here (the chat says to reinstall the app for the same).
/// `details` say which device it was for, with no path.
pub fn no_runtime(details: impl Into<String>) -> AppError {
    AppError::new(
        NO_RUNTIME,
        "The voice engine could not run on this computer.",
        "Try again. If it keeps happening, reinstall the app.",
        details,
    )
}

/// An error of Voice as a clip's card says it: the card offers *Make again*, never a button to
/// try again, so a next step that says "Try again" or "Start it again" says "Make it again";
/// any other is as it was. Read aloud keeps its own ([`for_read_aloud`]).
pub fn for_clip(e: AppError) -> AppError {
    let next_step = if let Some(rest) = e.next_step.strip_prefix("Try again") {
        format!("Make it again{rest}")
    } else if let Some(rest) = e.next_step.strip_prefix("Start it again") {
        format!("Make it again{rest}")
    } else {
        return e;
    };
    AppError { next_step, ..e }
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

/// A clip's next step when the engine stopped while it was speaking.
const MAKE_IT_AGAIN: &str = "Make it again. If it keeps happening, try a smaller model.";

/// Read aloud's next step for the same: a reply is not made again, it is read again.
const READ_IT_AGAIN: &str = "Try again. If it keeps happening, try a smaller model.";

/// The voice engine stopped by itself while it was speaking, a second time: it was started
/// again once already for this request. `details` are the engine's own last lines. Read aloud
/// says it with its own next step ([`for_read_aloud`]).
pub fn engine_stopped_speaking(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "The voice engine stopped while it was speaking.",
        MAKE_IT_AGAIN,
        details,
    )
}

/// An error of the voice engine as read aloud says it: one whose next step is a clip's ("Make
/// it again") takes read aloud's ("Try again"); any other is as it was.
pub fn for_read_aloud(e: AppError) -> AppError {
    if e.next_step == MAKE_IT_AGAIN {
        AppError {
            next_step: READ_IT_AGAIN.to_owned(),
            ..e
        }
    } else {
        e
    }
}

/// The engine runs, but no whole answer came for this request (it took too long, or the
/// answer could not be read).
pub fn speech_not_finished(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "The voice engine could not finish speaking.",
        READ_IT_AGAIN,
        details,
    )
}

/// The engine refused the request (a setting this model does not take, or a voice it does
/// not have). `details` are the status only: the engine's own words can echo a voice's name.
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
/// The code when a live clip piece requested during playback is not ready yet (0.7.0 C11).
pub const PIECE_NOT_READY: &str = "voice_piece_not_ready";

/// Live clip piece `index` is not ready yet (or the clip is no longer being made).
pub fn piece_not_ready() -> AppError {
    AppError::new(
        PIECE_NOT_READY,
        "That part of the clip is not ready yet.",
        "Wait a moment or play the finished clip once it is done.",
        "live piece unavailable",
    )
}

/// A file of *Make a voice* whose kind is not read: an M4A file, or anything not MP3, WAV,
/// FLAC or Ogg Vorbis.
pub const FILE_KIND_UNREADABLE: &str =
    "This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).";
/// A file whose name says it is sound the app reads, but whose bytes could not be read.
pub const FILE_DAMAGED: &str = "This file can't be read. It may be damaged.";
/// An Ogg file whose bytes could not be read: it may be damaged, or hold Opus sound (as phone
/// and chat voice notes do), which is not read (Task RW2).
pub const FILE_OGG_UNREADABLE: &str = "This file can't be read. It may be damaged, or its sound may be Opus, which isn't read. Use MP3, WAV or FLAC.";
/// An Opus file: Opus sound is not read (Task RW2).
pub const FILE_OPUS: &str = "Opus files can't be read. Use MP3, WAV, FLAC or OGG (Vorbis).";
/// A file that is not there any more, or is not a file.
pub const FILE_MISSING: &str = "This file can't be opened. It may have been moved or deleted.";
/// A file that is there but could not be opened: no permission, another program holds it, or
/// a cloud file that is not on this computer (Task RW3).
pub const FILE_UNOPENABLE: &str =
    "This file can't be opened. Close the program using it, or copy it to this computer.";
/// A file with less than a second of sound (`voice::decode::MIN_SECONDS`).
pub const FILE_TOO_SHORT: &str = "This file has less than a second of sound.";
/// A file with more than 30 minutes of sound (`voice::decode::MAX_SECONDS`).
pub const FILE_TOO_LONG: &str = "This file is longer than 30 minutes. Use a shorter one.";
/// A file larger than 500 MiB (524 MB) on disk (`voice::decode::MAX_FILE_BYTES`).
pub const FILE_TOO_BIG: &str = "This file is larger than 524 MB. Use a smaller one.";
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

/// There is nothing to speak: the text is empty, or holds no letter and no digit.
pub fn text_empty() -> AppError {
    AppError::new(
        "voice_text_empty",
        "There is nothing to speak.",
        "Type some words first.",
        "the text has no letter and no digit",
    )
}

/// A clip was asked for with more than [`super::clips::MAX_CLIP_CHARS`] characters.
pub fn text_too_long() -> AppError {
    AppError::new(
        "voice_text_too_long",
        "This text is too long for one clip.",
        "Split it into clips of up to 20,000 characters.",
        "the text is longer than 20,000 characters",
    )
}

/// Read aloud was asked for more than [`super::speak::MAX_READ_CHARS`] characters at once.
pub fn too_long_to_read() -> AppError {
    AppError::new(
        "bad_request",
        "Read aloud takes up to 2,000 characters at a time.",
        "Read a shorter part.",
        "the text is longer than 2,000 characters",
    )
}

/// No voice model to speak with: none is chosen, or the one asked for is not installed (any
/// more).
pub fn no_model() -> AppError {
    AppError::new(
        "voice_no_model",
        "There is no voice model to speak with.",
        "Get a voice model in Voice, or pick another one.",
        "the voice model is not installed",
    )
}

/// A voice of the person's was asked of a model that does not clone.
pub fn not_cloning() -> AppError {
    AppError::new(
        "voice_not_cloning",
        "This model can't use your voices.",
        "Pick a model that clones, or one of its own voices.",
        "the model does not clone",
    )
}

/// The model's own voice was asked of a model that has none (Qwen3-TTS): without a
/// reference it picks a voice at random.
pub fn needs_voice() -> AppError {
    AppError::new(
        "voice_needs_voice",
        "This model has no voices of its own.",
        "Pick a voice made from your audio.",
        "the model has no built-in voices",
    )
}

/// The voice of the person's that was asked for is no longer on this computer.
pub fn voice_gone() -> AppError {
    AppError::new(
        "not_found",
        "That voice is no longer on this computer.",
        "Pick another voice.",
        "no voice has that id",
    )
}

/// One of the model's own voices was asked for by a name the model does not have.
pub fn no_such_built_in_voice() -> AppError {
    AppError::new(
        "bad_request",
        "This model has no voice by that name.",
        "Pick one of its voices.",
        "the model's voices do not have that name",
    )
}

/// The recording a voice of the person's was made from is missing or cannot be read.
/// `details` say how, without the path.
pub fn reference_unreadable(details: impl Into<String>) -> AppError {
    AppError::new(
        "voice_audio_unreadable",
        "The recording this voice was made from could not be read.",
        "Make the voice again from your audio.",
        details,
    )
}

/// The engine answered with sound that is not a WAV file this app reads, or pieces that do
/// not join. `details` say what is wrong with it.
pub fn sound_unreadable(details: impl Into<String>) -> AppError {
    AppError::new(
        ENGINE_FAILED,
        "The voice engine's sound could not be read.",
        "Try again. If it keeps happening, try another model.",
        details,
    )
}

/// A clip's sound file is missing or cannot be read: often a clip made before the Voice
/// folder changed, which stays in the old one (Task FW2).
pub fn clip_missing() -> AppError {
    AppError::new(
        "voice_clip_missing",
        "This clip's sound file could not be read.",
        "If you changed the Voice folder in Settings, change it back. Or make the clip again.",
        "the clip's file is missing or cannot be read",
    )
}

/// A clip's file is larger than the player takes (`super::clips::PLAY_CAP`).
pub fn clip_too_big() -> AppError {
    AppError::new(
        "voice_clip_too_big",
        "This clip is too long to play here.",
        "Save it and play it in another app.",
        "the clip's file is larger than 256 MiB",
    )
}

/// A clip's sound could not be written to the Voice folder. `details` say how, without the
/// path.
pub fn clip_not_written(details: impl Into<String>) -> AppError {
    AppError::new(
        "voice_clip_not_saved",
        "The clip's sound could not be saved.",
        "Check that the Voice folder has room, then make it again.",
        details,
    )
}

/// *Save as…* could not copy a clip to the place chosen. `details` say how, without the path.
pub fn clip_not_copied(details: impl Into<String>) -> AppError {
    AppError::new(
        "voice_clip_not_saved",
        "The clip could not be saved there.",
        "Choose another place and try again.",
        details,
    )
}

/// *Save as…* was given a place that is not a full path.
pub fn save_place_not_full_path() -> AppError {
    AppError::new(
        "bad_request",
        "The clip could not be saved there.",
        "Choose where to save it again.",
        "the place to save to is not a full path",
    )
}

/// The app closed while a clip was being made: found at the next start.
pub fn app_closed() -> AppError {
    AppError::new(
        "voice_interrupted",
        "The app closed while this was being made.",
        "Make it again.",
        "the clip was still being made when the app closed",
    )
}

/// The place a page of clips starts after could not be read.
pub fn bad_page_mark() -> AppError {
    AppError::new(
        "bad_request",
        "The list of clips could not be read further.",
        "Open Voice again.",
        "the page mark is not one a page of clips gave",
    )
}

/// The code of [`cant_run`].
pub const CANT_RUN: &str = "voice_cant_run";

/// A model Voice can't run: its download finished, both headers were read from disk, and the
/// verdict was not "works" (design 6.3, in its words). Its files are gone again.
pub fn cant_run(reason: models::voice::CantRun) -> AppError {
    use models::voice::CantRun;
    let why = match reason {
        CantRun::NoSpeechPart => "it has no speech part",
        CantRun::NewerEngine => "it was made for a newer version of the app",
        CantRun::Songs => "it makes songs, not speech",
        CantRun::LiveOnly => "it works only in live conversation",
        CantRun::NoBackbone => "it has no model file to go with its speech part",
        CantRun::NotRead => "its files could not be read",
    };
    // Made for a newer engine: an update of the app is what runs it.
    let next = if reason == CantRun::NewerEngine {
        "Check for updates, or pick another voice model."
    } else {
        "Pick another voice model."
    };
    AppError::new(
        CANT_RUN,
        format!("Voice can't run this model: {why}."),
        next,
        format!("the verdict is can't run: {reason:?}"),
    )
}

// ---- models from Hugging Face and a person's own files (V9) ------------------------------

/// A searched model's download named a version that is not a pinned commit.
pub fn version_not_pinned() -> AppError {
    AppError::new(
        "bad_request",
        "This model's version could not be read.",
        "Open the model again.",
        "the revision is not a 40-hex commit",
    )
}

/// A searched model's download named files that are not a backbone and an mmproj of the
/// repository at that revision.
pub fn pair_not_in_model() -> AppError {
    AppError::new(
        "voice_pair_not_found",
        "Those files are not part of this model.",
        "Open the model again.",
        "the backbone or the mmproj is not in the repository's listing at that revision",
    )
}

/// A searched model's file has no SHA-256 in the listing, so its download could not be checked.
pub fn no_checksum() -> AppError {
    AppError::new(
        "voice_no_checksum",
        "This model's files can't be checked after they download.",
        "Pick another voice model.",
        "a file of the pair has no SHA-256 in the repository's listing",
    )
}

/// *Add a model file* was given no file, or more than two.
pub fn one_or_two_files() -> AppError {
    AppError::new(
        "bad_request",
        "Pick one or two model files.",
        "Pick the model file and its speech part.",
        "voice_inspect_files takes one or two paths",
    )
}

/// A file a person picked in *Add a model file* is not there any more, or is a folder: the
/// dialog has no list to refresh, so the next step is to pick it again (Task RW2).
pub fn picked_file_missing() -> AppError {
    AppError::new(
        "not_found",
        FILE_MISSING,
        "Pick the file again.",
        "the picked file is missing or is not a file",
    )
}

/// A file a person picked is not a model file Voice reads (by its name).
pub fn not_a_voice_file() -> AppError {
    AppError::new(
        "voice_not_a_model_file",
        "This is not a voice model file Voice can read.",
        "Pick the model file and its speech part.",
        "the file's name does not end in .gguf",
    )
}

/// *Add a model file* was given the same file twice.
pub fn same_file_twice() -> AppError {
    AppError::new(
        "bad_request",
        "The model file and its speech part must be two different files.",
        "Pick the model file and its speech part.",
        "the backbone and the mmproj are the same file",
    )
}

/// A person's file could not be read or copied into the models folder. `details` say how,
/// without the path.
pub fn import_failed(details: impl Into<String>) -> AppError {
    AppError::new(
        "voice_import_failed",
        "Voice could not read or copy the file.",
        "Check that the file is still there and the models folder has room, then try again.",
        details,
    )
}

/// A person's file changed while it was being copied.
pub fn import_changed() -> AppError {
    AppError::new(
        "voice_import_changed",
        "The file changed while it was being copied.",
        "Try again when nothing else is writing to it.",
        "the file's size or contents changed during the copy",
    )
}

/// What a clip's card notes under its heading, one sentence each.
pub mod notes {
    /// A piece of the clip ended at the most frames it was allowed: its end may be missing.
    pub const CUT_SHORT: &str = "A part may have been cut short.";

    /// A "Name:" line whose name is no voice of the person's: it was read as written.
    pub fn no_voice_called(name: &str) -> String {
        format!("No voice called '{name}', so that line was read as written.")
    }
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
    use models::voice::CantRun;

    /// Every sentence is plain: it ends with a full stop, shouts nothing and names no part of
    /// the machinery.
    #[test]
    fn every_sentence_is_plain() {
        let errors = [
            folder_not_full_path(),
            settings_newer(),
            folder_missing(),
            engine_not_started("lines"),
            no_runtime("no backend"),
            model_files_missing(),
            local_files_missing(),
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
            text_empty(),
            text_too_long(),
            too_long_to_read(),
            no_model(),
            not_cloning(),
            needs_voice(),
            voice_gone(),
            no_such_built_in_voice(),
            reference_unreadable("not found"),
            sound_unreadable("not a WAV file"),
            clip_missing(),
            clip_too_big(),
            clip_not_written("disk full"),
            clip_not_copied("permission denied"),
            save_place_not_full_path(),
            app_closed(),
            bad_page_mark(),
            cant_run(CantRun::NoSpeechPart),
            cant_run(CantRun::NewerEngine),
            cant_run(CantRun::Songs),
            cant_run(CantRun::LiveOnly),
            cant_run(CantRun::NoBackbone),
            cant_run(CantRun::NotRead),
            version_not_pinned(),
            pair_not_in_model(),
            no_checksum(),
            one_or_two_files(),
            not_a_voice_file(),
            same_file_twice(),
            import_failed("disk full"),
            import_changed(),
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
            READ_ON_UNKNOWN,
            FILE_KIND_UNREADABLE,
            FILE_DAMAGED,
            FILE_OGG_UNREADABLE,
            FILE_OPUS,
            FILE_MISSING,
            FILE_TOO_SHORT,
            FILE_TOO_LONG,
            FILE_TOO_BIG,
            FILE_NO_SOUND,
            FILE_OVER_TOTAL,
            TOO_LITTLE_SPEECH,
            notes::CUT_SHORT,
            &notes::no_voice_called("Bob"),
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
            "This kind of file can't be read. Use MP3, WAV, FLAC or OGG (Vorbis)."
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
        assert_eq!(text_empty().code, "voice_text_empty");
        assert_eq!(text_too_long().code, "voice_text_too_long");
        assert_eq!(no_model().code, "voice_no_model");
        assert_eq!(not_cloning().code, "voice_not_cloning");
        assert_eq!(needs_voice().code, "voice_needs_voice");
        assert_eq!(reference_unreadable("x").code, "voice_audio_unreadable");
        assert_eq!(sound_unreadable("x").code, "voice_engine_failed");
        assert_eq!(cant_run(CantRun::Songs).code, "voice_cant_run");
        assert_eq!(CANT_RUN, "voice_cant_run");
        assert_eq!(local_files_missing().code, "voice_engine_failed");
        assert_eq!(no_runtime("x").code, "voice_no_runtime");
    }

    /// 0.3.0 (Task RW1, R1-9): no way to run the voice engine on this computer, after a fresh
    /// look, says what the chat says for the same: reinstall the app, never a smaller model.
    #[test]
    fn no_way_to_run_the_engine_says_to_reinstall_the_app() {
        let e = no_runtime("no backend for the processor after a fresh probe");
        assert_eq!(
            e.message,
            "The voice engine could not run on this computer."
        );
        assert_eq!(
            e.next_step,
            "Try again. If it keeps happening, reinstall the app."
        );
        assert!(!e.next_step.contains("smaller"));
        assert_eq!(
            e.details,
            "no backend for the processor after a fresh probe"
        );
    }

    /// 0.3.0 (Task RW1, R2-15): a person's own files that are not where they were (a drive not
    /// connected) say to connect it or add the files again, never to delete the model and get
    /// it again: they were never downloaded. A downloaded model keeps its words.
    #[test]
    fn files_the_person_keeps_elsewhere_say_to_connect_the_drive() {
        let e = local_files_missing();
        assert_eq!(
            e.message,
            "This voice model's files are not where they were."
        );
        assert_eq!(
            e.next_step,
            "Connect the drive or folder that holds them, or add the files again."
        );
        assert!(!e.next_step.contains("get it again"));
        assert_eq!(
            model_files_missing().next_step,
            "Delete the model in Voice and get it again."
        );
    }

    /// 0.3.0 (Task RW1, R2-36): a failed clip's next step names what its card offers (*Make
    /// again*), never "Try again", which the card has no button for; read aloud keeps its own.
    #[test]
    fn a_clip_s_next_step_says_make_it_again_and_read_aloud_keeps_try_again() {
        for (e, clip, read) in [
            (
                engine_not_started("x"),
                "Make it again, or pick a smaller model.",
                "Try again, or pick a smaller model.",
            ),
            (
                speech_not_finished("x"),
                "Make it again. If it keeps happening, try a smaller model.",
                "Try again. If it keeps happening, try a smaller model.",
            ),
            (
                sound_unreadable("x"),
                "Make it again. If it keeps happening, try another model.",
                "Try again. If it keeps happening, try another model.",
            ),
            (
                engine_stopped_speaking("x"),
                "Make it again. If it keeps happening, try a smaller model.",
                "Try again. If it keeps happening, try a smaller model.",
            ),
            (
                no_runtime("x"),
                "Make it again. If it keeps happening, reinstall the app.",
                "Try again. If it keeps happening, reinstall the app.",
            ),
            (
                cancelled(why::ENGINE_STOPPED),
                "Make it again when you want it.",
                "Start it again when you want it.",
            ),
        ] {
            assert_eq!(for_clip(e.clone()).next_step, clip, "{}", e.message);
            assert_eq!(for_read_aloud(e.clone()).next_step, read, "{}", e.message);
            // The rest is as it was.
            let clipped = for_clip(e.clone());
            assert_eq!(
                (clipped.code, clipped.message, clipped.details),
                (e.code, e.message, e.details)
            );
        }
        // A next step that names no retry is left as it is.
        for e in [
            request_refused("HTTP 400"),
            no_model(),
            clip_not_written("x"),
        ] {
            assert_eq!(for_clip(e.clone()).next_step, e.next_step);
        }
    }

    /// A model refused after its download says why in the design's words (6.3), one reason
    /// each, and its details name the reason, never a file.
    #[test]
    fn a_model_voice_cannot_run_says_why() {
        for (reason, message) in [
            (
                CantRun::NoSpeechPart,
                "Voice can't run this model: it has no speech part.",
            ),
            (
                CantRun::NewerEngine,
                "Voice can't run this model: it was made for a newer version of the app.",
            ),
            (
                CantRun::Songs,
                "Voice can't run this model: it makes songs, not speech.",
            ),
            (
                CantRun::LiveOnly,
                "Voice can't run this model: it works only in live conversation.",
            ),
            (
                CantRun::NoBackbone,
                "Voice can't run this model: it has no model file to go with its speech part.",
            ),
            (
                CantRun::NotRead,
                "Voice can't run this model: its files could not be read.",
            ),
        ] {
            let e = cant_run(reason);
            assert_eq!(e.message, message, "{reason:?}");
            // 0.3.0 (Task RW1, R2-35): one made for a newer engine is fixed by an update.
            let next = if reason == CantRun::NewerEngine {
                "Check for updates, or pick another voice model."
            } else {
                "Pick another voice model."
            };
            assert_eq!(e.next_step, next, "{reason:?}");
            assert!(
                e.details.starts_with("the verdict is can't run: "),
                "{}",
                e.details
            );
        }
    }

    /// The words the lane's rulings give: a model with no voices of its own, and a clip the
    /// app closed on.
    #[test]
    fn the_rulings_words_are_kept() {
        let e = needs_voice();
        assert_eq!(
            (e.message.as_str(), e.next_step.as_str()),
            (
                "This model has no voices of its own.",
                "Pick a voice made from your audio."
            )
        );
        assert_eq!(
            app_closed().message,
            "The app closed while this was being made."
        );
        assert_eq!(notes::CUT_SHORT, "A part may have been cut short.");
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
