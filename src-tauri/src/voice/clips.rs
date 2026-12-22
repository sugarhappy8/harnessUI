//! Clips (design 6.5): a text spoken in a voice and kept as one WAV file in the Voice folder.
//!
//! - **Starting** ([`Clips::start`]). The text, the model and the voice are checked, the
//!   text is cut into pieces (`voice::text::split`, with the person's voice names only for a
//!   model that clones), and the clip is recorded as `working` before any sound exists. The
//!   work goes on in the background.
//! - **One clip at a time**, in the order they were started: the others wait their turn.
//!   When its turn comes, its model and the person's voices it is spoken in are looked up
//!   again: one deleted while it waited fails it with `voice_no_model` or "That voice is no
//!   longer on this computer.".
//! - **Each piece** is one request to the voice engine ([`Speaker`]) with the clip's seed:
//!   a voice of the person's sends its reference recording (`<Voice folder>/voices/<id>/
//!   reference.wav`), one of the model's own voices its name, and the model's default voice
//!   nothing. After each piece the row is updated and the `voice-clip` event sent, with a
//!   higher `seq`. The engine is held for the clip's model from its first piece to its last
//!   ([`Speaker::hold`]): a read aloud for another model waits for it (Task RW1).
//! - **What the cloning check found** (design 5.1, `recon-clone.md`). A long piece is cut
//!   without notice at 512 frames, so a model whose frame rate is known ([`FRAME_RATES`])
//!   gets `n_predict` sized from the piece's length ([`n_predict`]); a piece whose sound
//!   ends at that limit is noted on the card ([`notes::CUT_SHORT`]). `speaker_ref_text` does
//!   nothing with the catalog's Qwen3-TTS files and is never sent. `lang` is sent only when
//!   the model lists the voice's language: Qwen3-TTS refuses any other.
//! - **The end.** The pieces are joined (`voice::wav::join`) and written with the AI label
//!   to `<Voice folder>/clips/YYYY-MM/<id>.wav`, through `.partial/`, and the clip is `done`.
//!   The person's cancel keeps the pieces made as a `stopped` clip; one stopped before any
//!   piece was made is forgotten (its card is told it stopped). A failure keeps the pieces as
//!   a `failed` clip with the error. When the engine gives way to a chat model or a Studio
//!   job, the piece it was speaking is asked again of the engine started afresh, at most
//!   [`GIVE_WAY_TRIES`] times. A piece cancelled by anything but the person (the engine
//!   stopped, or it gave way once more) is such a failure, with that error.
//! - **At start-up** ([`repair`]) a clip the app closed on is `failed`, with "The app closed
//!   while this was being made.", and a clip file no clip's row names is removed once it is
//!   ten minutes old.
//! - **Privacy.** The text, a voice's name and the Voice folder's path never reach a log
//!   line or an error: clips are named by id.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use futures_util::FutureExt as _;
use rand::Rng as _;
use runtime::llama::tts::TtsRequest;
use store::{ClipState, Store, VoiceClipRow, VoiceModelRow};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use voice::text::Piece;
use voice::wav::{self, Pcm};

use super::dto::{
    VoiceChoice, VoiceClip, VoiceClipDeleted, VoiceClipSound, VoiceClipState, VoiceClipsPage,
};
use super::engine::{RunHeld, RunKind, VoiceEngine, longest_seconds};
use super::errors::{self, notes, why};
use super::prefs;
use crate::error::{AppError, AppResult};

/// The event that carries a clip's new state to the main window.
pub const CLIP_EVENT: &str = "voice-clip";

/// The clips one page of `voice_clips` holds.
pub const CLIPS_PAGE: u32 = 30;

/// The most characters of a clip's first line its card's heading gets.
pub const FIRST_LINE_CHARS: usize = 120;

/// The label of a clip whose voice of the person's was deleted.
pub const VOICE_DELETED: &str = "voice deleted";

/// Audio frames a second of the families whose sound the pinned server cuts at a number of
/// frames (512 unless `n_predict` says otherwise), measured in the cloning check: Chatterbox
/// at 25 a second (Turbo and Multilingual), Qwen3-TTS at 12.5. A family not here gets no
/// `n_predict` and the model's own limit.
pub const FRAME_RATES: &[(&str, f64)] = &[("chatterbox", 25.0), ("qwen3tts_gen", 12.5)];

/// The most frames a piece is allowed: both families took 1500 without an error.
pub const MAX_FRAMES: i32 = 1500;

/// How close to its frame limit a piece's sound must end to be noted as maybe cut short:
/// Chatterbox gives three frames more than asked (0.12 seconds).
const CUT_SLACK_SECONDS: f64 = 0.2;

/// How often one piece is asked again after the engine gave way to a chat model or a Studio
/// job while it spoke it.
const GIVE_WAY_TRIES: usize = 3;

/// The largest clip the player gets whole: 256 MiB, 93 minutes at 24 kHz.
pub const PLAY_CAP: u64 = 256 * 1024 * 1024;

/// The most characters one clip's text may have; more is refused before anything starts.
pub const MAX_CLIP_CHARS: usize = 20_000;

/// Under the Voice folder: the clips, the voices, and what is being written.
const CLIPS_FOLDER: &str = "clips";
const VOICES_FOLDER: &str = "voices";
const PARTIAL_FOLDER: &str = ".partial";
/// A voice's reference recording, in its folder.
const REFERENCE_FILE: &str = "reference.wav";

// ---- what the clips ask of the app ---------------------------------------------------------

/// The voice engine as clips and read aloud use it: one request for speech, ended as
/// `voice_cancelled` when `cancel` fires (the app's is [`VoiceEngine::speak`]), and the engine
/// held for one model while a clip's or a read aloud's pieces are made (the app's is
/// [`VoiceEngine::run`]).
#[async_trait]
pub trait Speaker: Send + Sync {
    /// Speaks `request` with `model` and returns the WAV file.
    async fn speak(
        &self,
        model: &VoiceModelRow,
        request: TtsRequest,
        cancel: CancellationToken,
    ) -> AppResult<Vec<u8>>;

    /// Holds the engine for `model_id` while the guard lives, so no other model's work goes
    /// between the pieces (Task RW1). A speaker with no engine to load holds nothing.
    async fn hold(&self, _model_id: &str, _kind: RunKind) -> AppResult<Option<RunHeld>> {
        Ok(None)
    }
}

#[async_trait]
impl Speaker for VoiceEngine {
    async fn speak(
        &self,
        model: &VoiceModelRow,
        request: TtsRequest,
        cancel: CancellationToken,
    ) -> AppResult<Vec<u8>> {
        VoiceEngine::speak(self, model, request, cancel).await
    }

    async fn hold(&self, model_id: &str, kind: RunKind) -> AppResult<Option<RunHeld>> {
        VoiceEngine::run(self, model_id, kind).await.map(Some)
    }
}

/// Where a clip's new state goes (the app's: the `voice-clip` event).
pub trait ClipSink: Send + Sync {
    /// Clip `clip` changed.
    fn clip(&self, clip: &VoiceClip);
}

/// The app's sink: the `voice-clip` event to the main window.
pub struct AppClipSink(pub AppHandle);

impl ClipSink for AppClipSink {
    fn clip(&self, clip: &VoiceClip) {
        let _ = self.0.emit_to(crate::MAIN_WINDOW, CLIP_EVENT, clip.clone());
    }
}

// ---- the voice of each piece ---------------------------------------------------------------

/// A voice a piece is spoken in.
#[derive(Clone)]
pub(crate) enum SpokenIn {
    /// A voice the person made: its reference recording is sent.
    Own {
        id: String,
        name: String,
        language: Option<String>,
    },
    /// One of the model's own voices, by name.
    BuiltIn(String),
    /// The voice the model speaks in when none is named.
    Default,
}

impl SpokenIn {
    /// How a card names it: the voice's name, the built-in voice's name, or for the model's
    /// default its default voice, else the model's name (as the webview names it).
    fn label(&self, model: &VoiceModelRow) -> String {
        match self {
            Self::Own { name, .. } => name.clone(),
            Self::BuiltIn(name) => name.clone(),
            Self::Default => default_voice(model).unwrap_or_else(|| model.name.clone()),
        }
    }

    fn own_id(&self) -> Option<&str> {
        match self {
            Self::Own { id, .. } => Some(id),
            _ => None,
        }
    }
}

/// The model's default voice, when it is one of its voices (or its voices are not known yet).
fn default_voice(model: &VoiceModelRow) -> Option<String> {
    let voice = model.default_voice.clone()?;
    match &model.voices {
        Some(voices) if !voices.contains(&voice) => None,
        _ => Some(voice),
    }
}

/// The voice `choice` names for `model`: refused when the model cannot speak in it.
///
/// - A voice of the person's needs a model that clones, and must still exist.
/// - One of the model's own voices must be one it has, once its voices are known.
/// - The model's default voice needs a model that has one: a cloning model with no voices
///   of its own (Qwen3-TTS) picks a voice at random without a reference.
pub(crate) async fn voice_of(
    store: &Store,
    model: &VoiceModelRow,
    choice: &VoiceChoice,
) -> AppResult<SpokenIn> {
    match choice {
        VoiceChoice::Own { voice_id } => {
            if !model.clones {
                return Err(errors::not_cloning());
            }
            let voice = store
                .voice(voice_id)
                .await?
                .ok_or_else(errors::voice_gone)?;
            Ok(SpokenIn::Own {
                id: voice.id,
                name: voice.name,
                language: voice.language,
            })
        }
        VoiceChoice::BuiltIn { name } => {
            if model.voices.as_ref().is_some_and(|v| !v.contains(name)) {
                return Err(errors::no_such_built_in_voice());
            }
            Ok(SpokenIn::BuiltIn(name.clone()))
        }
        VoiceChoice::Default => {
            // Known to have none: read when it was loaded, or, before that, by its family.
            let none_of_its_own = match &model.voices {
                Some(voices) => voices.is_empty(),
                None => models::voice::has_no_voices_of_its_own(&model.family),
            };
            if model.clones && none_of_its_own {
                return Err(errors::needs_voice());
            }
            Ok(SpokenIn::Default)
        }
    }
}

/// The frames a second of `family`'s sound, when the pinned server cuts it at a number of
/// frames ([`FRAME_RATES`]).
pub fn frame_rate(family: &str) -> Option<f64> {
    FRAME_RATES
        .iter()
        .find(|(name, _)| *name == family)
        .map(|(_, rate)| *rate)
}

/// The most frames a piece of `chars` characters is allowed for `family`: the longest it may
/// take to say ([`longest_seconds`]) at the family's frame rate, at most [`MAX_FRAMES`].
/// `None` for a family whose frame rate is not known: it keeps the model's own limit.
pub fn n_predict(family: &str, chars: usize) -> Option<i32> {
    let rate = frame_rate(family)?;
    let frames = (longest_seconds(chars) * rate).ceil();
    // At most MAX_FRAMES, so the cast loses nothing.
    Some((frames as i32).min(MAX_FRAMES))
}

/// Whether a piece's sound of `seconds` ended at its frame limit `n_predict` (within
/// [`CUT_SLACK_SECONDS`]): its end may be missing.
pub fn ended_at_limit(family: &str, n_predict: Option<i32>, seconds: f64) -> bool {
    match (frame_rate(family), n_predict) {
        (Some(rate), Some(frames)) => {
            (seconds - f64::from(frames) / rate).abs() <= CUT_SLACK_SECONDS
        }
        _ => false,
    }
}

/// The request for one piece: its text, the clip's seed, the most frames it is allowed, and
/// its voice as the cloning check says to send it (a reference without `speaker_ref_text`;
/// `lang` only when the model lists the voice's language).
pub(crate) fn request(
    model: &VoiceModelRow,
    voice: &SpokenIn,
    reference: Option<&[u8]>,
    text: &str,
    seed: i64,
) -> TtsRequest {
    let (named, lang) = match voice {
        SpokenIn::Own { language, .. } => (
            None,
            language
                .as_ref()
                .filter(|code| model.languages.contains(code))
                .cloned(),
        ),
        SpokenIn::BuiltIn(name) => (Some(name.clone()), None),
        SpokenIn::Default => (default_voice(model), None),
    };
    TtsRequest {
        input: text.to_owned(),
        lang,
        voice: named,
        speaker_ref_wav: match voice {
            SpokenIn::Own { .. } => reference.map(<[u8]>::to_vec),
            _ => None,
        },
        speaker_ref_text: None,
        seed: Some(seed),
        n_predict: n_predict(&model.family, text.chars().count()),
    }
}

/// A seed for a clip or a read-aloud request: every piece of it is spoken with the same one.
pub(crate) fn new_seed() -> i64 {
    rand::rng().random_range(1..=i64::from(i32::MAX))
}

/// One piece asked of the engine, and asked again (at most [`GIVE_WAY_TRIES`] times) when the
/// engine gave way to a chat model or a Studio job while it spoke it.
pub(crate) async fn speak_piece(
    speaker: &dyn Speaker,
    model: &VoiceModelRow,
    request: &TtsRequest,
    cancel: &CancellationToken,
) -> AppResult<Vec<u8>> {
    let mut tries = 0;
    loop {
        match speaker.speak(model, request.clone(), cancel.clone()).await {
            Err(e)
                if e.code == errors::CANCELLED
                    && e.details == errors::why::GAVE_WAY
                    && tries < GIVE_WAY_TRIES
                    && !cancel.is_cancelled() =>
            {
                tries += 1;
                tracing::info!(model = %model.id, "speaking a piece again after the engine gave way");
            }
            other => return other,
        }
    }
}

/// The sound of one piece, read from the engine's WAV file.
pub(crate) fn sound_of(bytes: &[u8]) -> AppResult<Pcm> {
    let pcm = wav::parse(bytes).map_err(|e| errors::sound_unreadable(e.to_string()))?;
    if pcm.rate == 0 {
        return Err(errors::sound_unreadable("the sound has no sample rate"));
    }
    Ok(pcm)
}

/// The pieces joined, as a WAV file with the AI label.
pub(crate) fn joined_wav(pieces: &[(Pcm, bool)]) -> AppResult<(Vec<u8>, f64)> {
    let joined = wav::join(pieces).map_err(|e| errors::sound_unreadable(e.to_string()))?;
    let seconds = seconds_of(&joined);
    Ok((wav::write(&joined), seconds))
}

fn seconds_of(pcm: &Pcm) -> f64 {
    pcm.samples.len() as f64 / f64::from(pcm.rate)
}

/// The length of `pieces` once joined, without joining them.
fn joined_seconds(pieces: &[(Pcm, bool)]) -> f64 {
    let Some((first, _)) = pieces.first() else {
        return 0.0;
    };
    let mut samples = 0usize;
    for (index, (pcm, ends_paragraph)) in pieces.iter().enumerate() {
        samples += pcm.samples.len();
        if index + 1 < pieces.len() {
            let gap = if *ends_paragraph {
                wav::PARAGRAPH_GAP
            } else {
                wav::SENTENCE_GAP
            };
            samples += wav::silence(first.rate, gap).len();
        }
    }
    samples as f64 / f64::from(first.rate)
}

// ---- folders -------------------------------------------------------------------------------

/// The Voice folder now: the one in Voice's settings, or `default`.
pub(crate) async fn voice_folder(store: &Store, default: &Path) -> PathBuf {
    match prefs::load(store).await.folder {
        Some(folder) => PathBuf::from(folder),
        None => default.to_path_buf(),
    }
}

/// Whether the Voice folder `folder` can be written in (Task RW3): it is there, or it is the
/// default folder `default`, which is the app's own and is made when it is not. A folder the
/// person chose that is not there, most often on a drive that is not connected now, is
/// refused (`voice_folder_missing`), so nothing is made again on the disk the app runs from.
/// `not_made` words a failure to make the default folder.
pub(crate) fn ready_root(
    folder: &Path,
    default: &Path,
    not_made: impl FnOnce(std::io::Error) -> AppError,
) -> AppResult<()> {
    if folder.is_dir() {
        return Ok(());
    }
    if folder == default {
        return std::fs::create_dir_all(folder).map_err(not_made);
    }
    Err(errors::folder_missing())
}

/// Makes the folder `dir` inside the Voice folder `root`, one level at a time and never `root`
/// itself, so a Voice folder that went after [`ready_root`] is not made again: the write fails
/// as not found instead.
pub(crate) fn make_below(root: &Path, dir: &Path) -> std::io::Result<()> {
    let below = dir
        .strip_prefix(root)
        .map_err(|_| std::io::Error::other("the folder is not inside the Voice folder"))?;
    let mut at = root.to_path_buf();
    for part in below.components() {
        at.push(part);
        match std::fs::create_dir(&at) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && at.is_dir() => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Whether `id` can name a file or folder: not empty, and no separator or dot-dot in it. Ids
/// are the app's own, so this only guards against a broken row.
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', ':'])
}

/// Where the reference recording of the person's voice `id` is.
pub(crate) fn reference_path(folder: &Path, id: &str) -> PathBuf {
    folder.join(VOICES_FOLDER).join(id).join(REFERENCE_FILE)
}

/// The reference recording of the person's voice `id`.
pub(crate) async fn read_reference(folder: &Path, id: &str) -> AppResult<Vec<u8>> {
    if !safe_id(id) {
        return Err(errors::reference_unreadable(
            "the voice's id is not one a file can have",
        ));
    }
    let path = reference_path(folder, id);
    tokio::task::spawn_blocking(move || std::fs::read(path))
        .await
        .map_err(AppError::internal)?
        .map_err(|e| errors::reference_unreadable(format!("its reference.wav: {}", e.kind())))
}

/// [`read_reference`] for a clip or a read aloud, whose voice row was looked at before. When the
/// read fails, the row is looked up again: a voice deleted in between (a delete takes its row
/// first, then its folder) is said to be gone ([`errors::voice_gone`]), not to have a recording
/// that cannot be read (Task RW3).
pub(crate) async fn read_reference_of(
    store: &Store,
    folder: &Path,
    id: &str,
) -> AppResult<Vec<u8>> {
    match read_reference(folder, id).await {
        Ok(bytes) => Ok(bytes),
        Err(e) => match store.voice(id).await {
            Ok(None) => Err(errors::voice_gone()),
            Ok(Some(_)) | Err(_) => Err(e),
        },
    }
}

/// A clip's file, relative to the Voice folder (as the row keeps it, `/` between the parts):
/// `clips/YYYY-MM/<id>.wav`, by the month it was started.
fn clip_file(id: &str, created_at: &str) -> String {
    let month = created_at.get(..7).unwrap_or("0000-00");
    format!("{CLIPS_FOLDER}/{month}/{id}.wav")
}

/// `relative` (a clip's file as the row keeps it) within `folder`; `None` for a path that
/// would leave it, or one that is not a sound file under `clips/` (a broken row could name a
/// voice's reference recording), so the player, *Save as…* and delete never touch it.
fn within(folder: &Path, relative: &str) -> Option<PathBuf> {
    let mut parts = relative.split('/');
    if parts.next() != Some(CLIPS_FOLDER) || !relative.ends_with(".wav") {
        return None;
    }
    let mut path = folder.join(CLIPS_FOLDER);
    for part in parts {
        if !safe_id(part) {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

/// Where clip `id` is written before it is moved into place.
fn partial_file(folder: &Path, id: &str) -> PathBuf {
    folder.join(PARTIAL_FOLDER).join(format!("{id}.wav"))
}

/// Writes `bytes` to `folder`'s `relative`, through `.partial/`: the file there is on the
/// disk before it is given its name, so a power cut never leaves a half-written clip.
fn write_clip(folder: &Path, id: &str, relative: &str, bytes: &[u8]) -> std::io::Result<()> {
    write_clip_with(folder, id, relative, bytes, super::voices::write_synced)
}

/// [`write_clip`], with `write` writing the file in `.partial/` (a test fails it halfway).
fn write_clip_with(
    folder: &Path,
    id: &str,
    relative: &str,
    bytes: &[u8],
    write: impl FnOnce(&Path, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let dest = within(folder, relative)
        .ok_or_else(|| std::io::Error::other("the clip's file name is not one the app makes"))?;
    let partial = partial_file(folder, id);
    make_below(folder, partial.parent().unwrap_or(folder))?;
    // Any error from here on removes what was written in `.partial/`.
    let placed = write(&partial, bytes).and_then(|()| {
        dest.parent()
            .map_or(Ok(()), |parent| make_below(folder, parent))
            .and_then(|()| std::fs::rename(&partial, &dest))
    });
    if placed.is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    placed
}

/// Removes a deleted clip's sound file at `path`: removed, not there, or not removed.
fn remove_sound(path: &Path) -> VoiceClipSound {
    match std::fs::remove_file(path) {
        Ok(()) => VoiceClipSound::Removed,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => VoiceClipSound::NotFound,
        Err(e) => {
            tracing::warn!("a clip's file could not be removed: {}", e.kind());
            VoiceClipSound::NotRemoved
        }
    }
}

/// Removes `path`; a file that is not there is no error.
fn remove_if_there(path: &Path) {
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("a clip's file could not be removed: {}", e.kind()),
    }
}

// ---- the shape the webview reads -----------------------------------------------------------

/// The first line of `text` with something in it, at most [`FIRST_LINE_CHARS`] characters
/// (a longer one ends in "…"). A long line is cut between graphemes, what a person sees as
/// one character, so never inside an emoji joined from several or between a letter and its
/// accent (Task RW3).
pub fn first_line(text: &str) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    if line.chars().count() <= FIRST_LINE_CHARS {
        return line.to_owned();
    }
    let mut room = FIRST_LINE_CHARS - 1;
    let mut cut = String::new();
    for grapheme in line.graphemes(true) {
        let chars = grapheme.chars().count();
        if chars > room {
            break;
        }
        room -= chars;
        cut.push_str(grapheme);
    }
    format!("{}…", cut.trim_end())
}

/// A clip as the webview reads it. `voices` are the ids of the person's voices now: a clip
/// spoken in one that is gone is labelled [`VOICE_DELETED`].
///
/// Its `seq` follows from the row, so a page read and an event agree. While it is working it
/// is the pieces made plus one, so each piece makes it higher. Once it ended it is the pieces
/// asked for plus two, higher than any piece's, whatever was kept: a clip whose file could not
/// be written, or that a fault stopped, keeps nothing and says `piecesDone` 0, so its card
/// offers no sound.
pub fn clip_dto(row: &VoiceClipRow, voices: &HashSet<String>) -> VoiceClip {
    let used: Vec<String> = serde_json::from_str(&row.voice_ids_json).unwrap_or_default();
    let voice_label = if used.iter().any(|id| !voices.contains(id)) {
        VOICE_DELETED.to_owned()
    } else {
        row.voice_label.clone()
    };
    let seq = if row.state == ClipState::Working {
        u64::from(row.pieces_done) + 1
    } else {
        u64::from(row.pieces_total.max(row.pieces_done)) + 2
    };
    VoiceClip {
        id: row.id.clone(),
        seq,
        text: row.text.clone(),
        first_line: first_line(&row.text),
        model_id: row.model_id.clone(),
        model_name: row.model_name.clone(),
        voice_label,
        state: VoiceClipState::from(row.state),
        pieces_done: row.pieces_done,
        pieces_total: row.pieces_total,
        seconds: row.seconds,
        error: row
            .error_json
            .as_deref()
            .and_then(|json| serde_json::from_str(json).ok()),
        notes: serde_json::from_str(&row.notes_json).unwrap_or_default(),
        created_at: row.created_at.clone(),
    }
}

/// The ids of the person's voices now.
async fn voice_ids(store: &Store) -> AppResult<HashSet<String>> {
    Ok(store.voices().await?.into_iter().map(|v| v.id).collect())
}

fn json_of<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

/// The next page's mark: the last clip's time and id.
fn page_mark(row: &VoiceClipRow) -> String {
    format!("{}|{}", row.created_at, row.id)
}

/// A page mark read back.
fn read_mark(mark: &str) -> AppResult<(String, String)> {
    let (at, id) = mark.split_once('|').ok_or_else(errors::bad_page_mark)?;
    if at.is_empty() || id.is_empty() {
        return Err(errors::bad_page_mark());
    }
    Ok((at.to_owned(), id.to_owned()))
}

// ---- the clips -----------------------------------------------------------------------------

/// What clips need from the app.
pub struct ClipDeps {
    /// The database.
    pub store: Store,
    /// The voice engine.
    pub speaker: Arc<dyn Speaker>,
    /// Where a clip's new state goes.
    pub sink: Arc<dyn ClipSink>,
    /// The Voice folder when Voice's settings name none (`<home>/harnessUI/voice`).
    pub default_folder: PathBuf,
}

/// One clip to make.
struct Job {
    /// The row as it was recorded.
    row: VoiceClipRow,
    model: VoiceModelRow,
    /// The pieces, each with its voice (an index into `voices`).
    pieces: Vec<(Piece, usize)>,
    voices: Vec<SpokenIn>,
    notes: Vec<String>,
    cancel: CancellationToken,
}

#[derive(Default)]
struct Queue {
    /// The clips that wait their turn, in the order they were started.
    waiting: VecDeque<Job>,
    /// The clip being made: its id and its cancel.
    running: Option<(String, CancellationToken)>,
    /// A task is making the clips of the queue.
    draining: bool,
}

/// What became of the record of how a clip ended.
#[derive(Debug, PartialEq, Eq)]
enum Recorded {
    /// Its row says so, and its card was told.
    Kept,
    /// It was deleted meanwhile.
    Gone,
    /// The database refused it: its row says what it said before.
    Refused,
}

/// How a clip's making ended.
enum Ended {
    Done,
    Stopped,
    Failed(AppError),
}

/// The clips: started, made one at a time, cancelled, listed, read and deleted.
pub struct Clips {
    deps: ClipDeps,
    queue: StdMutex<Queue>,
    /// Completed pieces of the currently working clip, each wrapped as a labeled WAV, so the
    /// webview can play pieces live as they finish (0.7.0 C11). Cleared when the clip ends or
    /// is deleted.
    live_pieces: StdMutex<HashMap<String, Vec<Arc<Vec<u8>>>>>,
    /// A test's database that refuses the record naming a clip's file.
    #[cfg(test)]
    refuse_final_record: std::sync::atomic::AtomicBool,
    /// A test's database that refuses the list of voices a new clip's card is told about.
    #[cfg(test)]
    refuse_voice_ids: std::sync::atomic::AtomicBool,
}

impl Clips {
    /// No clip is being made.
    pub fn new(deps: ClipDeps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            queue: StdMutex::new(Queue::default()),
            live_pieces: StdMutex::new(HashMap::new()),
            #[cfg(test)]
            refuse_final_record: std::sync::atomic::AtomicBool::new(false),
            #[cfg(test)]
            refuse_voice_ids: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the labeled WAV bytes of piece `index` while clip `id` is still being made
    /// (0.7.0 C11), or [`errors::piece_not_ready`] if that piece is not available.
    pub fn piece_bytes(&self, id: &str, index: u32) -> AppResult<Vec<u8>> {
        let map = self
            .live_pieces
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let pieces = map.get(id).ok_or_else(errors::piece_not_ready)?;
        let piece = pieces
            .get(index as usize)
            .ok_or_else(errors::piece_not_ready)?;
        Ok((**piece).clone())
    }

    fn push_live_piece(&self, id: &str, pcm: &Pcm) {
        let wav = Arc::new(wav::write(pcm));
        let mut map = self
            .live_pieces
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        map.entry(id.to_owned()).or_default().push(wav);
    }

    fn clear_live_pieces(&self, id: &str) {
        let mut map = self
            .live_pieces
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        map.remove(id);
    }

    /// The ids of the person's voices now, which a clip's card is told about.
    async fn known_voice_ids(&self) -> AppResult<HashSet<String>> {
        #[cfg(test)]
        if self
            .refuse_voice_ids
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(AppError::internal("the voices could not be read: refused"));
        }
        voice_ids(&self.deps.store).await
    }

    /// The Voice folder now.
    pub async fn folder(&self) -> PathBuf {
        voice_folder(&self.deps.store, &self.deps.default_folder).await
    }

    /// Checks `text`, the model `model_id` and the voice `choice`, records the clip as
    /// `working` and returns it; it is made in the background, after the clips started
    /// before it.
    ///
    /// Refused: a text with nothing to speak (`voice_text_empty`); a model that is not
    /// installed (`voice_no_model`); a voice of the person's with a model that does not clone
    /// (`voice_not_cloning`) or that is gone; a built-in voice the model does not have; the
    /// model's default voice with a model that has none (`voice_needs_voice`).
    pub async fn start(
        self: &Arc<Self>,
        text: &str,
        model_id: &str,
        choice: &VoiceChoice,
    ) -> AppResult<VoiceClip> {
        let store = &self.deps.store;
        if text.trim().is_empty() {
            return Err(errors::text_empty());
        }
        if text.chars().count() > MAX_CLIP_CHARS {
            return Err(errors::text_too_long());
        }
        let model = store
            .voice_model(model_id)
            .await?
            .ok_or_else(errors::no_model)?;
        let selected = voice_of(store, &model, choice).await?;
        // "Name:" lines need a model that clones; with another they are plain text.
        let own = if model.clones {
            store.voices().await?
        } else {
            Vec::new()
        };
        let names: Vec<&str> = own.iter().map(|v| v.name.as_str()).collect();
        let split = voice::text::split(text, &names);
        if split.pieces.is_empty() {
            return Err(errors::text_empty());
        }

        // The voices the pieces are spoken in, each once, in the order they are first used.
        let mut voices: Vec<SpokenIn> = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        let mut pieces = Vec::with_capacity(split.pieces.len());
        for piece in split.pieces {
            let voice = match piece.voice {
                Some(index) => {
                    let v = &own[index];
                    SpokenIn::Own {
                        id: v.id.clone(),
                        name: v.name.clone(),
                        language: v.language.clone(),
                    }
                }
                None => selected.clone(),
            };
            let key = match &voice {
                SpokenIn::Own { id, .. } => format!("own:{id}"),
                SpokenIn::BuiltIn(name) => format!("builtIn:{name}"),
                SpokenIn::Default => "default".to_owned(),
            };
            let index = match keys.iter().position(|k| *k == key) {
                Some(index) => index,
                None => {
                    keys.push(key);
                    voices.push(voice);
                    voices.len() - 1
                }
            };
            pieces.push((piece, index));
        }
        let label = {
            let mut labels: Vec<String> = Vec::new();
            for voice in &voices {
                let label = voice.label(&model);
                if !labels.contains(&label) {
                    labels.push(label);
                }
            }
            labels.join(", ")
        };
        let own_ids: Vec<&str> = voices.iter().filter_map(SpokenIn::own_id).collect();
        let notes: Vec<String> = split
            .unknown_names
            .iter()
            .map(|name| notes::no_voice_called(name))
            .collect();

        // A chosen Voice folder that is not there is refused now, not after the clip is made.
        let (folder, default) = (self.folder().await, self.deps.default_folder.clone());
        if !tokio::task::spawn_blocking(move || folder.is_dir() || folder == default)
            .await
            .map_err(AppError::internal)?
        {
            return Err(errors::folder_missing());
        }

        let row = VoiceClipRow {
            id: uuid::Uuid::new_v4().to_string(),
            text: text.to_owned(),
            model_id: Some(model.id.clone()),
            model_name: model.name.clone(),
            voice_label: label,
            voice_ids_json: json_of(&own_ids),
            seed: new_seed(),
            rate: 0,
            seconds: 0.0,
            state: ClipState::Working,
            pieces_done: 0,
            pieces_total: u32::try_from(pieces.len()).unwrap_or(u32::MAX),
            error_json: None,
            notes_json: json_of(&notes),
            file: None,
            created_at: format!("{:.3}", jiff::Timestamp::now()),
        };
        // What the card is told is read first: nothing that can fail sits between the row and
        // the clip's place in the queue, so no clip is left working that nothing makes.
        let known = self.known_voice_ids().await?;
        store.insert_voice_clip(row.clone()).await?;
        tracing::info!(clip = %row.id, model = %model.id, pieces = pieces.len(), "a clip was started");
        let dto = clip_dto(&row, &known);

        let job = Job {
            row,
            model,
            pieces,
            voices,
            notes,
            cancel: CancellationToken::new(),
        };
        let drain = {
            let mut queue = self.queue();
            queue.waiting.push_back(job);
            !std::mem::replace(&mut queue.draining, true)
        };
        if drain {
            tokio::spawn(Arc::clone(self).drain());
        }
        Ok(dto)
    }

    /// Reads one voice clip by id (0.7.0 C6).
    pub async fn get(&self, id: &str) -> AppResult<Option<VoiceClip>> {
        let Some(row) = self.deps.store.voice_clip(id).await? else {
            return Ok(None);
        };
        let known = self.known_voice_ids().await?;
        Ok(Some(clip_dto(&row, &known)))
    }

    /// Makes the clips that wait, one at a time, in the order they were started. A fault in
    /// the app while one is made fails that clip, and the next is made all the same.
    async fn drain(self: Arc<Self>) {
        loop {
            let job = {
                let mut queue = self.queue();
                match queue.waiting.pop_front() {
                    Some(job) => {
                        queue.running = Some((job.row.id.clone(), job.cancel.clone()));
                        job
                    }
                    None => {
                        queue.running = None;
                        queue.draining = false;
                        return;
                    }
                }
            };
            let id = job.row.id.clone();
            if AssertUnwindSafe(self.make(job))
                .catch_unwind()
                .await
                .is_err()
            {
                let fault = AppError::internal("making a clip stopped at a fault in the app");
                self.record(&id, ClipState::Failed, 0, 0, 0.0, None, Some(fault), &[])
                    .await;
            }
            self.queue().running = None;
        }
    }

    /// Cancels clip `id`: one being made stops once its request is dropped and keeps what was
    /// made; one that waits its turn ends at once, with nothing made. A clip that ended
    /// already, or that does not exist, is left as it is.
    pub async fn cancel(&self, id: &str) -> AppResult<()> {
        let waiting = {
            let mut queue = self.queue();
            if let Some((running, cancel)) = &queue.running
                && running == id
            {
                cancel.cancel();
                None
            } else {
                let at = queue.waiting.iter().position(|job| job.row.id == id);
                at.and_then(|at| queue.waiting.remove(at))
            }
        };
        if let Some(job) = waiting {
            tracing::info!(clip = %id, "a clip that waited its turn was cancelled");
            self.finish(&job, Vec::new(), job.notes.clone(), Ended::Stopped)
                .await;
        }
        Ok(())
    }

    /// Makes clip `job`: each piece, then the file.
    async fn make(&self, job: Job) {
        let id = job.row.id.clone();
        let store = &self.deps.store;
        let folder = self.folder().await;
        let mut made: Vec<(Pcm, bool)> = Vec::new();
        let mut notes = job.notes.clone();

        // The model and the person's voices may have been deleted while it waited its turn:
        // it then says so, not that a file is missing (Task RW1).
        if let Err(e) = self.still_there(&job).await {
            self.finish(&job, made, notes, Ended::Failed(e)).await;
            return;
        }

        // The reference recordings of the person's voices it is spoken in, read once.
        let mut references: Vec<Option<Vec<u8>>> = Vec::with_capacity(job.voices.len());
        for voice in &job.voices {
            match voice {
                SpokenIn::Own { id: voice_id, .. } => {
                    match read_reference_of(store, &folder, voice_id).await {
                        Ok(bytes) => references.push(Some(bytes)),
                        Err(e) => {
                            self.finish(&job, made, notes, Ended::Failed(e)).await;
                            return;
                        }
                    }
                }
                _ => references.push(None),
            }
        }

        // The engine is held for the clip's model until its last piece (Task RW1): a read
        // aloud for another model waits for it, so the engine loads each model once.
        let held = tokio::select! {
            biased;
            () = job.cancel.cancelled() => Err(errors::cancelled(why::BY_REQUEST)),
            held = self.deps.speaker.hold(&job.model.id, RunKind::Clip) => held,
        };
        let held = match held {
            Ok(held) => held,
            Err(e) => {
                let ended = if job.cancel.is_cancelled() {
                    Ended::Stopped
                } else {
                    Ended::Failed(e)
                };
                self.finish(&job, made, notes, ended).await;
                return;
            }
        };

        let mut ended = Ended::Done;
        for (index, (piece, voice)) in job.pieces.iter().enumerate() {
            if job.cancel.is_cancelled() {
                ended = Ended::Stopped;
                break;
            }
            let request = request(
                &job.model,
                &job.voices[*voice],
                references[*voice].as_deref(),
                &piece.text,
                job.row.seed,
            );
            let spoken = speak_piece(
                self.deps.speaker.as_ref(),
                &job.model,
                &request,
                &job.cancel,
            )
            .await
            .and_then(|bytes| sound_of(&bytes));
            let pcm = match spoken {
                Ok(pcm) => pcm,
                // The person's own cancel. Anything else that cancelled the piece (the engine
                // stopped, or it gave way too many times) fails the clip with that error.
                Err(e) if e.code == errors::CANCELLED && job.cancel.is_cancelled() => {
                    ended = Ended::Stopped;
                    break;
                }
                Err(e) => {
                    ended = Ended::Failed(e);
                    break;
                }
            };
            if made
                .first()
                .is_some_and(|(first, _)| first.rate != pcm.rate)
            {
                ended = Ended::Failed(errors::sound_unreadable(
                    "the pieces have different sample rates",
                ));
                break;
            }
            if ended_at_limit(&job.model.family, request.n_predict, seconds_of(&pcm))
                && !notes.iter().any(|n| n == notes::CUT_SHORT)
            {
                notes.push(notes::CUT_SHORT.to_owned());
            }
            let rate = pcm.rate;
            self.push_live_piece(&id, &pcm);
            made.push((pcm, piece.ends_paragraph));
            let updated = store
                .update_voice_clip(
                    &id,
                    ClipState::Working,
                    u32::try_from(index + 1).unwrap_or(u32::MAX),
                    rate,
                    joined_seconds(&made),
                    None,
                    None,
                    json_of(&notes),
                )
                .await;
            match updated {
                Ok(Some(row)) => self.tell(&row).await,
                // Deleted while it was made: nothing more to do.
                Ok(None) => {
                    self.clear_live_pieces(&id);
                    return;
                }
                Err(e) => {
                    ended = Ended::Failed(e.into());
                    break;
                }
            }
        }
        drop(held);
        self.finish(&job, made, notes, ended).await;
        self.clear_live_pieces(&id);
    }

    /// Refused when clip `job`'s model (`voice_no_model`) or a voice of the person's it is
    /// spoken in ([`errors::voice_gone`]) is no longer there.
    async fn still_there(&self, job: &Job) -> AppResult<()> {
        let store = &self.deps.store;
        store
            .voice_model(&job.model.id)
            .await?
            .ok_or_else(errors::no_model)?;
        for id in job.voices.iter().filter_map(SpokenIn::own_id) {
            store.voice(id).await?.ok_or_else(errors::voice_gone)?;
        }
        Ok(())
    }

    /// Ends clip `job` with the pieces `made`: joined and written once there is one, and
    /// recorded as done, stopped or failed. One stopped with nothing made is forgotten, and
    /// its card told it stopped.
    async fn finish(&self, job: &Job, made: Vec<(Pcm, bool)>, notes: Vec<String>, ended: Ended) {
        let id = &job.row.id;
        let store = &self.deps.store;
        let (state, error) = match ended {
            Ended::Done => (ClipState::Done, None),
            Ended::Stopped => (ClipState::Stopped, None),
            Ended::Failed(e) => (ClipState::Failed, Some(e)),
        };
        tracing::info!(clip = %id, state = ?state, pieces = made.len(), "a clip ended");
        if made.is_empty() {
            if state == ClipState::Stopped {
                match store.delete_voice_clip(id).await {
                    Ok(Some(row)) => {
                        let stopped = VoiceClipRow {
                            state: ClipState::Stopped,
                            ..row
                        };
                        self.tell(&stopped).await;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        tracing::warn!(clip = %id, "a stopped clip could not be forgotten: {e}")
                    }
                }
                return;
            }
            self.record(id, state, 0, 0, 0.0, None, error, &notes).await;
            return;
        }

        let rate = made[0].0.rate;
        let pieces = u32::try_from(made.len()).unwrap_or(u32::MAX);
        let (bytes, seconds) = match joined_wav(&made) {
            Ok(joined) => joined,
            Err(e) => {
                self.record(id, ClipState::Failed, 0, rate, 0.0, None, Some(e), &notes)
                    .await;
                return;
            }
        };
        drop(made);
        let folder = self.folder().await;
        let relative = clip_file(id, &job.row.created_at);
        let written = {
            let (folder, id, relative) = (folder.clone(), id.clone(), relative.clone());
            let default = self.deps.default_folder.clone();
            let not_written = |e: std::io::Error| errors::clip_not_written(e.kind().to_string());
            tokio::task::spawn_blocking(move || {
                ready_root(&folder, &default, not_written)?;
                write_clip(&folder, &id, &relative, &bytes).map_err(not_written)
            })
            .await
        };
        match written {
            Ok(Ok(())) => {}
            Ok(Err(failed)) => {
                self.record(
                    id,
                    ClipState::Failed,
                    0,
                    rate,
                    0.0,
                    None,
                    Some(failed),
                    &notes,
                )
                .await;
                return;
            }
            Err(e) => {
                let failed = AppError::internal(e);
                self.record(
                    id,
                    ClipState::Failed,
                    0,
                    rate,
                    0.0,
                    None,
                    Some(failed),
                    &notes,
                )
                .await;
                return;
            }
        }
        let recorded = self
            .record(
                id,
                state,
                pieces,
                rate,
                seconds,
                Some(relative.clone()),
                error,
                &notes,
            )
            .await;
        if recorded == Recorded::Kept {
            return;
        }
        // Deleted while it was written, or no row names the file: it goes (Task RW1).
        if let Some(path) = within(&folder, &relative) {
            remove_if_there(&path);
        }
        if recorded == Recorded::Refused {
            let failed = errors::clip_not_written("how the clip ended could not be recorded");
            self.record(
                id,
                ClipState::Failed,
                0,
                rate,
                0.0,
                None,
                Some(failed),
                &notes,
            )
            .await;
        }
    }

    /// Records how clip `id` ended and tells the webview.
    #[allow(clippy::too_many_arguments)]
    async fn record(
        &self,
        id: &str,
        state: ClipState,
        pieces_done: u32,
        rate: u32,
        seconds: f64,
        file: Option<String>,
        error: Option<AppError>,
        notes: &[String],
    ) -> Recorded {
        // The card offers *Make again*: the error's next step says so (Task RW1).
        let error = error.map(errors::for_clip);
        #[cfg(test)]
        if file.is_some()
            && self
                .refuse_final_record
                .load(std::sync::atomic::Ordering::SeqCst)
        {
            tracing::warn!(clip = %id, "how a clip ended could not be recorded: refused");
            return Recorded::Refused;
        }
        let updated = self
            .deps
            .store
            .update_voice_clip(
                id,
                state,
                pieces_done,
                rate,
                seconds,
                file,
                error.as_ref().map(json_of),
                json_of(&notes),
            )
            .await;
        match updated {
            Ok(Some(row)) => {
                self.tell(&row).await;
                Recorded::Kept
            }
            Ok(None) => Recorded::Gone,
            Err(e) => {
                tracing::warn!(clip = %id, "how a clip ended could not be recorded: {e}");
                Recorded::Refused
            }
        }
    }

    /// Sends clip `row` to the webview.
    async fn tell(&self, row: &VoiceClipRow) {
        let voices = voice_ids(&self.deps.store).await.unwrap_or_default();
        self.deps.sink.clip(&clip_dto(row, &voices));
    }

    /// A page of clips, newest first, [`CLIPS_PAGE`] at most, after the page mark `before`
    /// (the previous page's `next`).
    pub async fn page(&self, before: Option<&str>) -> AppResult<VoiceClipsPage> {
        let before = before.map(read_mark).transpose()?;
        let mut rows = self.deps.store.voice_clips(before, CLIPS_PAGE + 1).await?;
        let more = rows.len() > CLIPS_PAGE as usize;
        rows.truncate(CLIPS_PAGE as usize);
        let voices = voice_ids(&self.deps.store).await?;
        Ok(VoiceClipsPage {
            next: if more {
                rows.last().map(page_mark)
            } else {
                None
            },
            clips: rows.iter().map(|row| clip_dto(row, &voices)).collect(),
        })
    }

    /// Deletes clip `id`: its row and the file the app made for it, and says what became of
    /// that file. One being made, or waiting its turn, is stopped first. A clip that does not
    /// exist is no error. The row keeps its file relative to the Voice folder, so a clip made
    /// before the folder was changed has its file in the earlier folder: that file is left
    /// there and the answer says it was not found, never that it was removed (Task RW1).
    pub async fn delete(&self, id: &str) -> AppResult<VoiceClipDeleted> {
        let waiting = {
            let mut queue = self.queue();
            if let Some((running, cancel)) = &queue.running
                && running == id
            {
                cancel.cancel();
            }
            let at = queue.waiting.iter().position(|job| job.row.id == id);
            at.and_then(|at| queue.waiting.remove(at))
        };
        drop(waiting);
        let Some(row) = self.deps.store.delete_voice_clip(id).await? else {
            return Ok(VoiceClipDeleted {
                sound: VoiceClipSound::NoSound,
            });
        };
        tracing::info!(clip = %id, "a clip was deleted");
        let folder = self.folder().await;
        // A row that names a file outside `clips/` has nothing the app would remove.
        let file = row
            .file
            .as_deref()
            .map(|relative| within(&folder, relative));
        let partial = safe_id(id).then(|| partial_file(&folder, id));
        let sound = tokio::task::spawn_blocking(move || {
            if let Some(partial) = partial {
                remove_if_there(&partial);
            }
            match file {
                None => VoiceClipSound::NoSound,
                Some(None) => VoiceClipSound::NotFound,
                Some(Some(path)) => remove_sound(&path),
            }
        })
        .await
        .map_err(AppError::internal)?;
        if sound != VoiceClipSound::Removed && sound != VoiceClipSound::NoSound {
            tracing::info!(clip = %id, sound = ?sound, "a deleted clip's sound file was not removed");
        }
        Ok(VoiceClipDeleted { sound })
    }

    /// The path of clip `id`'s file, once it has one.
    async fn file_of(&self, id: &str) -> AppResult<PathBuf> {
        let row = self
            .deps
            .store
            .voice_clip(id)
            .await?
            .ok_or_else(|| AppError::not_found("clip"))?;
        let relative = row.file.ok_or_else(errors::clip_missing)?;
        within(&self.folder().await, &relative).ok_or_else(errors::clip_missing)
    }

    /// The bytes of clip `id`'s file, for the player. More than [`PLAY_CAP`] is refused.
    pub async fn bytes(&self, id: &str) -> AppResult<Vec<u8>> {
        let path = self.file_of(id).await?;
        tokio::task::spawn_blocking(move || read_capped(&path))
            .await
            .map_err(AppError::internal)?
    }

    /// Copies clip `id`'s file to `path`, a full path the person chose (*Save as…*). The path
    /// comes from the webview and is not trusted (Task RW3): it goes through the export's own
    /// check (`artifacts::export_target`), which wants a name ending in `.wav` in a folder that
    /// exists and is in none of `forbidden` (the app's own folders) nor the Voice folder's own
    /// `clips`, `voices` and `.partial`; a refusal is in the export's words. The check asks the
    /// disk, which can wait on a slow or sleeping drive, so it runs off the async runtime's
    /// threads with the copy (Task RW4). The copy is written beside the place the check answers
    /// first and then put in its place, so a file that was there is never left half written.
    pub async fn save_as(&self, id: &str, path: &str, forbidden: &[PathBuf]) -> AppResult<()> {
        self.save_as_with(id, path, forbidden, crate::artifacts::export_target)
            .await
    }

    /// [`Clips::save_as`], with `check` for the export's check of the place chosen.
    async fn save_as_with<C>(
        &self,
        id: &str,
        path: &str,
        forbidden: &[PathBuf],
        check: C,
    ) -> AppResult<()>
    where
        C: FnOnce(&str, &str, &[PathBuf]) -> Result<PathBuf, String> + Send + 'static,
    {
        let folder = self.folder().await;
        let mut forbidden = forbidden.to_vec();
        forbidden.extend(["clips", "voices", PARTIAL_FOLDER].map(|own| folder.join(own)));
        // The clip's file, or why there is none: said after a refusal of the place, as before.
        let from = self.file_of(id).await;
        let (path, id) = (path.to_owned(), id.to_owned());
        tokio::task::spawn_blocking(move || {
            let dest = check(&path, "wav", &forbidden).map_err(AppError::bad_request)?;
            copy_clip(&from?, &dest, &id)
        })
        .await
        .map_err(AppError::internal)?
    }
}

/// A clip's file, refused above [`PLAY_CAP`].
fn read_capped(path: &Path) -> AppResult<Vec<u8>> {
    let file = std::fs::File::open(path).map_err(|_| errors::clip_missing())?;
    let size = file.metadata().map_err(|_| errors::clip_missing())?.len();
    if size > PLAY_CAP {
        return Err(errors::clip_too_big());
    }
    let mut bytes = Vec::new();
    file.take(PLAY_CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| errors::clip_missing())?;
    if bytes.len() as u64 > PLAY_CAP {
        return Err(errors::clip_too_big());
    }
    Ok(bytes)
}

/// Copies `from` to `dest` through a file beside `dest`.
fn copy_clip(from: &Path, dest: &Path, id: &str) -> AppResult<()> {
    if !from.is_file() {
        return Err(errors::clip_missing());
    }
    let folder = dest.parent().ok_or_else(errors::save_place_not_full_path)?;
    let beside = folder.join(format!(".{id}.partial"));
    let copied = std::fs::copy(from, &beside).and_then(|_| std::fs::rename(&beside, dest));
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&beside);
        return Err(errors::clip_not_copied(e.kind().to_string()));
    }
    Ok(())
}

/// At start-up: every clip still marked as working was being made when the app closed. Each
/// becomes `failed` with [`errors::app_closed`], nothing kept (its pieces were not written).
/// Returns how many there were. Only the database is read and written: the start does not
/// wait for the Voice folder's disk, which may be slow or not there (Task RW3); [`sweep`]
/// cleans the folder afterwards.
pub async fn repair(store: &Store) -> AppResult<usize> {
    let working = store.working_voice_clips().await?;
    if !working.is_empty() {
        let closed = json_of(&errors::app_closed());
        for row in &working {
            store
                .update_voice_clip(
                    &row.id,
                    ClipState::Failed,
                    0,
                    row.rate,
                    0.0,
                    None,
                    Some(closed.clone()),
                    row.notes_json.clone(),
                )
                .await?;
        }
        tracing::info!(
            clips = working.len(),
            "clips the app closed on were marked as failed"
        );
    }
    Ok(working.len())
}

/// After start-up, off the start (Task RW3): `.partial/` is swept of each clip file last
/// changed at least `ORPHAN_QUIET` before `started`, when the app started (the files the
/// closed-on clips were written to, and those a failed write could not remove; one changed
/// since, or just before on a Voice folder whose clock runs behind, may be a clip being made
/// now, Task RW4).
/// Then a clip file in `clips/` that no clip's row names (the app closed between writing it
/// and recording it, or its row was deleted) is removed once it was last changed more than
/// `ORPHAN_QUIET` before. The Voice folder is the one in the settings, else `default_folder`.
/// Returns how many files were removed.
#[allow(dead_code)]
pub async fn sweep(
    store: &Store,
    default_folder: &Path,
    started: std::time::SystemTime,
) -> AppResult<usize> {
    sweep_with_mode(
        store,
        default_folder,
        started,
        &crate::set_aside::SweepMode::Delete,
    )
    .await
}

/// Like [`sweep`], but in [`crate::set_aside::SweepMode::SetAside`] moves orphaned clip
/// files into `<Voice folder>/<set-aside-...>/clips/...` instead of deleting them
/// (0.6.5 A1.5c). Half-written `.partial/` files are still removed.
pub async fn sweep_with_mode(
    store: &Store,
    default_folder: &Path,
    started: std::time::SystemTime,
    mode: &crate::set_aside::SweepMode,
) -> AppResult<usize> {
    let folder = voice_folder(store, default_folder).await;
    let swept = {
        let folder = folder.clone();
        tokio::task::spawn_blocking(move || sweep_partial(&folder, started))
            .await
            .map_err(AppError::internal)?
    };
    if swept > 0 {
        tracing::info!(files = swept, "clip files left half written were removed");
    }
    let orphans = sweep_clip_files(store, &folder, mode).await?;
    if orphans > 0 {
        match mode {
            crate::set_aside::SweepMode::Delete => {
                tracing::info!(files = orphans, "clip files no clip owns were removed");
            }
            crate::set_aside::SweepMode::SetAside(_) => {
                tracing::info!(files = orphans, "clip files no clip owns were moved aside");
            }
        }
    }
    Ok(swept + orphans)
}

/// Removes (or sets aside) the clip files in `folder`'s `clips/` that no clip's row names,
/// among those last changed more than `ORPHAN_QUIET` before ([`quiet_clip_files`]).
async fn sweep_clip_files(
    store: &Store,
    folder: &Path,
    mode: &crate::set_aside::SweepMode,
) -> AppResult<usize> {
    let clips = folder.join(CLIPS_FOLDER);
    let quiet =
        tokio::task::spawn_blocking(move || quiet_clip_files(&clips, std::time::SystemTime::now()))
            .await
            .map_err(AppError::internal)?;
    if quiet.is_empty() {
        return Ok(0);
    }
    // Every clip's file, read once, so a folder of many clips costs one query.
    let kept: HashMap<String, String> = store.voice_clip_files().await?.into_iter().collect();
    let orphans: Vec<PathBuf> = quiet
        .into_iter()
        .filter(|(id, relative, _)| kept.get(id) != Some(relative))
        .map(|(_, _, path)| path)
        .collect();
    let root = folder.to_path_buf();
    let mode = mode.clone();
    tokio::task::spawn_blocking(move || {
        orphans
            .iter()
            .filter(|path| match &mode {
                crate::set_aside::SweepMode::Delete => std::fs::remove_file(path).is_ok(),
                crate::set_aside::SweepMode::SetAside(name) => {
                    crate::set_aside::move_aside(path, &root, name).is_ok()
                }
            })
            .count()
    })
    .await
    .map_err(AppError::internal)
}

/// The clip files in `clips` as the app names them (`<month>/<id>.wav`, a file of its own in
/// a folder of its own, its id a UUID as the app writes it), last changed more than
/// `ORPHAN_QUIET` before `now`: each one's id, its path as a row keeps it, and where it is.
/// A time that cannot be read, or one ahead of `now` (a clock put back), is not quiet.
fn quiet_clip_files(clips: &Path, now: std::time::SystemTime) -> Vec<(String, String, PathBuf)> {
    let Ok(months) = std::fs::read_dir(clips) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for month in months.flatten() {
        let month_name = month.file_name();
        let Some(month_name) = month_name.to_str().filter(|name| safe_id(name)) else {
            continue;
        };
        // Never a link: only a folder of its own is looked into.
        if !month.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(month.path()) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|name| name.strip_suffix(".wav"))
                .filter(|id| super::voices::is_voice_id(id))
            else {
                continue;
            };
            if !file.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let quiet = file
                .metadata()
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|changed| now.duration_since(changed).ok())
                .is_some_and(|age| age >= super::voices::ORPHAN_QUIET);
            if quiet {
                found.push((
                    id.to_owned(),
                    format!("{CLIPS_FOLDER}/{month_name}/{id}.wav"),
                    file.path(),
                ));
            }
        }
    }
    found
}

/// Removes the clip files in `folder`'s `.partial/` (`<id>.wav`, as [`partial_file`] names
/// them; nothing else there, and no folder) last changed at least `ORPHAN_QUIET` before
/// `started`, as the sweep of `clips/` waits: one changed since, or in the minutes before (a
/// Voice folder on another computer whose clock runs behind), may be a clip being written now
/// (Task RW4). A time that cannot be read, or one after `started`, is not that old. Returns
/// how many were removed.
fn sweep_partial(folder: &Path, started: std::time::SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(folder.join(PARTIAL_FOLDER)) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let is_clip = name
            .to_str()
            .and_then(|name| name.strip_suffix(".wav"))
            .is_some_and(safe_id);
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        let quiet = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|changed| started.duration_since(changed).ok())
            .is_some_and(|age| age >= super::voices::ORPHAN_QUIET);
        if is_clip && is_file && quiet && std::fs::remove_file(entry.path()).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
#[path = "clips_tests.rs"]
pub(crate) mod tests;
