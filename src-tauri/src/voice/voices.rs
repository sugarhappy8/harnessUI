//! Making a voice from a person's recordings (design 6.4 and 6.9): the commands of *Make a
//! voice* and of the person's voices.
//!
//! - **Reading the recordings** (`voice_reference_analyze`). Each file is read by
//!   [`voice::decode::decode_file`] into one channel at 24 kHz, off the async runtime's worker
//!   threads and one file at a time in the whole app (`DECODE_TURN`). A file that cannot be
//!   used says why in plain words and the others are read on: one of a kind that is not read
//!   (an M4A file among them), a broken one, one that is gone, one over a limit (524 MB, 30
//!   minutes, under a second), one that is silent or whose two channels cancel each other out,
//!   and one that would take the files kept past 30 minutes in all. The clearest speech is
//!   picked in the files that can be used ([`voice::reference::pick`]). `problem` is set only
//!   when their speech totals under [`MIN_REFERENCE_SECONDS`]; under
//!   [`voice::reference::MIN_SPEECH_SECONDS`] the dialog gives its own hint.
//! - **The reference** (`voice_reference_preview`, `voice_create_voice`). The files the parts
//!   are in are read again, the same way and to no more than 30 minutes in all, and the parts
//!   are joined by [`voice::reference::build`]. Parts that keep under
//!   [`MIN_REFERENCE_SECONDS`] or over [`MAX_REFERENCE_SECONDS`] once the silence at the
//!   reference's two ends is trimmed (the count *Choose the clip* shows and gates Next on,
//!   `voice_reference_measure`), and more parts than [`MAX_PARTS`], are refused in plain
//!   words. The preview is exactly what is saved: a WAV of
//!   24 kHz, one channel, 16 bits, with the AI label ([`voice::wav::write`]).
//! - **A voice** is the reference at [`reference_path`] (`<Voice folder>/voices/<id>/
//!   reference.wav`, which the clips read) and a row of the store. The row holds the consent
//!   the person gave, the reference's SHA-256 and length, and the SHA-256, size and length of
//!   each file a part is in. It holds no path and no file name. The words said in the
//!   recordings are accepted and not kept: 0.3.0 keeps no transcript.
//! - **A name** is 1 to 40 characters once trimmed, has no colon (`:` or the full-width `：`,
//!   which also end a name in a "Name:" line), and is unique without regard to case. A rename
//!   keeps the same rules.
//!   The reference is written under another name, put on the disk, then given its own name,
//!   so a power cut never leaves an empty one under a saved voice.
//! - **Delete** takes the voice out of the preferences (the default voice is then the model's
//!   own), forgets the row, then removes what the app made in the voice's folder (its
//!   reference, and a reference left half written) and the folder when nothing else is in
//!   it. A clip spoken in the voice keeps its row and its sound.
//! - **At start-up** a voice's folder that no row owns (the app closed between writing the
//!   reference and saving the row) is swept the same way ([`sweep_orphans`]), unless its
//!   reference was written in the last ten minutes: another copy of the app may be saving it.
//!
//! **Privacy.** No error, log line or `Debug` output holds a voice's name, a file's name or a
//! path: a file's problem is a fixed sentence, and the errors are `super::errors`' fixed
//! sentences with fixed details or the system's words for an I/O failure, which hold no path.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};
use tauri::{Emitter, State};
use voice::decode::{self, DecodeError, REFERENCE_RATE};
use voice::reference::{
    self, CONSENT_TEXT, CONSENT_VERSION, CONSENT_WARNING, MAX_PARTS, MAX_REFERENCE_SECONDS,
    MIN_REFERENCE_SECONDS, Part,
};
use voice::wav::{self, Pcm};

use super::dto::{Consent, NewVoice, ReferenceAnalysis, ReferenceFile, ReferencePart, Voice};
use super::errors;
use super::prefs;
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The most characters a voice's name has, once trimmed (design 6.4).
pub const MAX_NAME_CHARS: usize = 40;

/// The most values a file's shape has in the analysis (the contract's limit).
pub const PEAK_POINTS: usize = 1_000;

/// The colons a name may not hold: `:` and the full-width colon Chinese and Japanese use,
/// both of which end a name in a "Name:" line (`voice::text`).
const COLONS: [char; 2] = [':', '\u{ff1a}'];

/// The most sound the files of one analysis keep in all, in seconds: 30 minutes, as for one
/// file. The samples of every file kept are held at once to pick the speech in them, so this
/// bounds the memory an analysis takes (about 170 MB).
const MAX_TOTAL_SECONDS: f64 = decode::MAX_SECONDS;

/// How far a length may be off its limit and still be at it, in seconds: the parts come as
/// decimal numbers from the dialog, whose sum may be a hair off.
const LENGTH_SLACK: f64 = 0.001;

/// The folder of the Voice folder that holds the voices, one folder each.
const VOICES_FOLDER: &str = "voices";

/// A voice's reference recording, in its folder.
const REFERENCE_FILE: &str = "reference.wav";

/// How a reference being written is named in its folder until it is whole: this, a random
/// part, then [`PARTIAL_END`].
const PARTIAL_START: &str = ".reference.wav.";
/// See [`PARTIAL_START`].
const PARTIAL_END: &str = ".part";

/// Task FW1: how long after its reference (or a half-written one) was last written a folder
/// no voice owns is left alone at start-up: a voice being made in another copy of the app has
/// its reference written before its row is saved, so it looks like an orphan for a moment.
/// Clip files no clip owns get the same grace (`super::clips::repair`, Task RW1).
pub(super) const ORPHAN_QUIET: Duration = Duration::from_secs(10 * 60);

/// What a voice was made from: the one kind there is in 0.3.0.
const KIND_REFERENCE: &str = "reference";

/// The extensions of the kinds of file that are read. A file of another kind that cannot be
/// read is told to use one of these.
const READ_KINDS: [&str; 6] = ["mp3", "wav", "wave", "flac", "ogg", "oga"];

/// One file is read at a time in the whole app, whoever asks: reading takes a core and up to
/// about 170 MB, and two dialogs reading at once must not take twice that.
static DECODE_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Where voice `id`'s reference recording is, under the Voice folder `voice_folder`. The
/// clips read it from here.
pub fn reference_path(voice_folder: &Path, id: &str) -> PathBuf {
    voice_folder
        .join(VOICES_FOLDER)
        .join(id)
        .join(REFERENCE_FILE)
}

/// The statement a person agrees to before a voice is made from audio.
#[tauri::command]
pub async fn voice_consent(window: tauri::WebviewWindow) -> AppResult<Consent> {
    only_main_window(window.label())?;
    Ok(consent())
}

/// The voices the person made, newest first.
#[tauri::command]
pub async fn voice_voices(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<Voice>> {
    only_main_window(window.label())?;
    voices(&state.store).await
}

/// The recordings chosen for a new voice, read: each file's length and shape or why it cannot
/// be used, and the clearest speech in them.
#[tauri::command]
pub async fn voice_reference_analyze(
    window: tauri::WebviewWindow,
    paths: Vec<String>,
) -> AppResult<ReferenceAnalysis> {
    only_main_window(window.label())?;
    Ok(analyze(&paths).await)
}

/// *Play the reference*: the reference made of `parts`, exactly as it would be saved, as a
/// WAV.
#[tauri::command]
pub async fn voice_reference_preview(
    window: tauri::WebviewWindow,
    paths: Vec<String>,
    parts: Vec<ReferencePart>,
) -> AppResult<tauri::ipc::Response> {
    only_main_window(window.label())?;
    Ok(tauri::ipc::Response::new(preview(&paths, &parts).await?))
}

/// *Choose the clip*'s count: how many seconds of `parts` the reference would keep once the
/// silence at its two ends is trimmed, which Next and *Play the reference* go by (Task RW3).
#[tauri::command]
pub async fn voice_reference_measure(
    window: tauri::WebviewWindow,
    paths: Vec<String>,
    parts: Vec<ReferencePart>,
) -> AppResult<f64> {
    only_main_window(window.label())?;
    measure(&paths, &parts).await
}

/// *Make a voice* closed without a voice saved: the sound read from the recordings is let go
/// now, not kept until the app quits (Task RW4).
#[tauri::command]
pub async fn voice_reference_forget(window: tauri::WebviewWindow) -> AppResult<()> {
    only_main_window(window.label())?;
    forget_analysed();
    Ok(())
}

/// Makes a voice: its reference in the Voice folder and its row.
#[tauri::command]
pub async fn voice_create_voice(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    voice: NewVoice,
) -> AppResult<Voice> {
    only_main_window(window.label())?;
    let folder = prefs::voice_folder(&app, &prefs::load(&state.store).await);
    create(
        &state.store,
        &folder,
        &prefs::app_default_folder(&app),
        voice,
    )
    .await
}

/// Gives a voice another name, by the same rules as a new one.
#[tauri::command]
pub async fn voice_rename_voice(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> AppResult<Voice> {
    only_main_window(window.label())?;
    rename(&state.store, &id, &name).await
}

/// Deletes a voice: out of the preferences, its row and what the app made in its folder. When
/// the preferences changed, the webview is told (`voice-models-changed`, which reads them again).
#[tauri::command]
pub async fn voice_delete_voice(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let folder = prefs::voice_folder(&app, &prefs::load(&state.store).await);
    let changed = || {
        let _ = app.emit_to(crate::MAIN_WINDOW, super::models::MODELS_CHANGED, ());
    };
    delete(&state.store, &folder, &id, changed).await
}

/// A saved voice's reference recording, as a WAV.
#[tauri::command]
pub async fn voice_voice_reference(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<tauri::ipc::Response> {
    only_main_window(window.label())?;
    let folder = prefs::voice_folder(&app, &prefs::load(&state.store).await);
    Ok(tauri::ipc::Response::new(
        reference(&state.store, &folder, &id).await?,
    ))
}

/// The statement, its version and its warning, as the voice crate words them.
pub(crate) fn consent() -> Consent {
    Consent {
        version: CONSENT_VERSION,
        text: CONSENT_TEXT.to_owned(),
        warning: CONSENT_WARNING.to_owned(),
    }
}

/// Every voice the person made, newest first.
pub(crate) async fn voices(store: &store::Store) -> AppResult<Vec<Voice>> {
    Ok(store.voices().await?.into_iter().map(Voice::from).collect())
}

// ---- reading the recordings -----------------------------------------------------------------

/// What reading one file gave: its sound and what the analysis says of it, or why it cannot
/// be used.
struct Heard {
    samples: Vec<f32>,
    seconds: f64,
    speech: f64,
    peaks: Vec<f32>,
}

/// The analysis of the recordings at `paths`.
pub(crate) async fn analyze(paths: &[String]) -> ReferenceAnalysis {
    analyze_within(paths, MAX_TOTAL_SECONDS).await
}

/// [`analyze`], keeping at most `max_total` seconds of sound in all.
async fn analyze_within(paths: &[String], max_total: f64) -> ReferenceAnalysis {
    analyze_with(paths, max_total, &ANALYSED, decode::decode_file).await
}

/// What the files of the last analysis gave, by each one's path, size and modified time, so
/// the same list analysed again (as *Make a voice* does when a file is added) reads only the
/// files that are new or changed (Task RW3). Each analysis keeps only its own files, so it
/// holds at most one list's sound (up to about 170 MB). It is let go when a voice is made,
/// when *Make a voice* closes without one (`voice_reference_forget`), and on its own after
/// [`ANALYSED_IDLE`] unused, so a webview that crashed with the dialog open does not keep it
/// until the app quits (Task RW4).
static ANALYSED: std::sync::Mutex<Analysed> = std::sync::Mutex::new(Analysed::new());

/// How long the sound an analysis kept stays unused before it is let go on its own: ten
/// minutes (Task RW4). *Make a voice* uses it with each file added and each part moved, and
/// saving a voice reads the files again anyway, so letting it go costs at most a read.
const ANALYSED_IDLE: Duration = Duration::from_secs(10 * 60);

/// What earlier analyses learned of each file, by [`FileKey`].
#[derive(Default)]
pub(crate) struct Analysed {
    /// What each file gave; `None` when nothing is kept.
    files: Option<HashMap<FileKey, Known>>,
    /// How many times it was used (an analysis, a count of the parts), so a wait for it to go
    /// unused knows whether it was used meanwhile.
    uses: u64,
    /// How many times it was let go, so an analysis still reading when the dialog closed
    /// keeps nothing once it ends.
    forgets: u64,
}

impl Analysed {
    const fn new() -> Self {
        Self {
            files: None,
            uses: 0,
            forgets: 0,
        }
    }

    fn get(&self, key: &FileKey) -> Option<Known> {
        self.files.as_ref()?.get(key).cloned()
    }
}

/// `analysed`, locked.
fn hold(analysed: &std::sync::Mutex<Analysed>) -> std::sync::MutexGuard<'_, Analysed> {
    analysed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Lets go of the sound the analyses kept: once a voice is made, or *Make a voice* closes
/// without one.
pub(crate) fn forget_analysed() {
    forget(&ANALYSED);
}

/// Lets go of what `analysed` kept, and of what an analysis still reading would keep.
fn forget(analysed: &std::sync::Mutex<Analysed>) {
    let mut analysed = hold(analysed);
    analysed.files = None;
    analysed.forgets += 1;
}

/// Counts a use of `analysed` now: unless it is used again within [`ANALYSED_IDLE`], what it
/// kept is let go then. The wait holds no sound.
fn keep_while_used(analysed: &'static std::sync::Mutex<Analysed>) {
    let used = {
        let mut analysed = hold(analysed);
        analysed.uses += 1;
        analysed.uses
    };
    tokio::spawn(async move {
        tokio::time::sleep(ANALYSED_IDLE).await;
        let mut analysed = hold(analysed);
        if analysed.uses == used {
            analysed.files = None;
        }
    });
}

/// A file as it was when it was read: its path, its size and when it was last changed.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct FileKey {
    path: String,
    size: u64,
    modified: SystemTime,
}

/// What reading a file gave.
#[derive(Clone)]
enum Known {
    /// Its sound and what the analysis says of it.
    Heard(Arc<Heard>),
    /// How long it is, when it was too long for the total then: its sound is not kept.
    Long(f64),
    /// Why it cannot be used, when reading it again would say the same.
    Refused(&'static str),
}

/// The key of the file at `path` now; `None` when it cannot be asked (it is read as usual).
async fn file_key(path: &str) -> Option<FileKey> {
    let about = tokio::fs::metadata(path).await.ok()?;
    Some(FileKey {
        path: path.to_owned(),
        size: about.len(),
        modified: about.modified().ok()?,
    })
}

/// [`analyze_within`], with `analysed` keeping what each file gave and `decode` reading one.
/// Once the files kept reach `max_total`, those after them are over the total without being
/// read: a file shorter than [`decode::MIN_SECONDS`] could not be kept anyway.
async fn analyze_with<D>(
    paths: &[String],
    max_total: f64,
    analysed: &'static std::sync::Mutex<Analysed>,
    decode: D,
) -> ReferenceAnalysis
where
    D: Fn(&Path) -> Result<decode::Decoded, DecodeError> + Clone + Send + 'static,
{
    let lock = || hold(analysed);
    // A close of the dialog while the files are read lets go of what this analysis learns.
    let forgets = lock().forgets;
    let mut learned: HashMap<FileKey, Known> = HashMap::new();
    let mut files = Vec::with_capacity(paths.len());
    // The sound of each file that can be used, with its place in `paths`.
    let mut kept: Vec<(usize, Arc<Heard>)> = Vec::new();
    let mut total = 0.0;
    let mut speech = 0.0;
    for (index, path) in paths.iter().enumerate() {
        let name = file_name(path);
        let heard = if total + decode::MIN_SECONDS > max_total + LENGTH_SLACK {
            Err(errors::FILE_OVER_TOTAL)
        } else {
            let key = file_key(path).await;
            let known = key
                .as_ref()
                .and_then(|key| learned.get(key).cloned().or_else(|| lock().get(key)));
            let heard = match known {
                Some(Known::Heard(heard)) => Ok(heard),
                Some(Known::Long(seconds)) if total + seconds > max_total + LENGTH_SLACK => {
                    Err(errors::FILE_OVER_TOTAL)
                }
                Some(Known::Refused(why)) => Err(why),
                Some(Known::Long(_)) | None => hear_with(PathBuf::from(path), decode.clone())
                    .await
                    .map(Arc::new),
            };
            let over = matches!(&heard, Ok(h) if total + h.seconds > max_total + LENGTH_SLACK);
            if let Some(key) = key {
                let known = match &heard {
                    Ok(heard) if over => Some(Known::Long(heard.seconds)),
                    Ok(heard) => Some(Known::Heard(heard.clone())),
                    // Over the total, or a file another program held or that went: asked
                    // again next time.
                    Err(why)
                        if [
                            errors::FILE_OVER_TOTAL,
                            errors::FILE_UNOPENABLE,
                            errors::FILE_MISSING,
                        ]
                        .contains(why) =>
                    {
                        None
                    }
                    Err(why) => Some(Known::Refused(why)),
                };
                if let Some(known) = known {
                    learned.insert(key, known);
                }
            }
            if over {
                Err(errors::FILE_OVER_TOTAL)
            } else {
                heard
            }
        };
        files.push(match heard {
            Ok(heard) => {
                total += heard.seconds;
                speech += heard.speech;
                let file = ReferenceFile {
                    index,
                    name,
                    seconds: heard.seconds,
                    peaks: heard.peaks.clone(),
                    error: None,
                };
                kept.push((index, heard));
                file
            }
            Err(why) => ReferenceFile {
                index,
                name,
                seconds: 0.0,
                peaks: Vec::new(),
                error: Some(why.to_owned()),
            },
        });
    }
    let still_open = {
        let mut analysed = lock();
        let open = analysed.forgets == forgets;
        if open {
            analysed.files = Some(learned);
        }
        open
    };
    if still_open {
        keep_while_used(analysed);
    }
    let picked = pick(kept).await;
    ReferenceAnalysis {
        files,
        picked,
        speech_seconds: speech,
        problem: (speech < MIN_REFERENCE_SECONDS - LENGTH_SLACK)
            .then(|| errors::TOO_LITTLE_SPEECH.to_owned()),
    }
}

/// The name of the file at `path`, without the folder it is in.
fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Reads the file at `path` with `decode` off the async runtime's threads, in its turn, and
/// measures it. The error is the sentence the dialog shows beside it.
async fn hear_with(
    path: PathBuf,
    decode: impl FnOnce(&Path) -> Result<decode::Decoded, DecodeError> + Send + 'static,
) -> Result<Heard, &'static str> {
    in_decode_turn(move || {
        let decoded = decode(&path).map_err(|e| file_problem(&path, e))?;
        let speech = reference::speech_seconds(&decoded.samples);
        if speech <= 0.0 {
            return Err(errors::FILE_NO_SOUND);
        }
        let peaks = reference::peaks(&decoded.samples, PEAK_POINTS)
            .into_iter()
            .map(|peak| (peak * 1_000.0).round() / 1_000.0)
            .collect();
        Ok(Heard {
            seconds: decoded.seconds,
            samples: decoded.samples,
            speech,
            peaks,
        })
    })
    .await
    // The reading task ended without an answer: the file is taken as broken.
    .unwrap_or(Err(errors::FILE_DAMAGED))
}

/// Runs `work` off the async runtime's threads in the decode turn ([`DECODE_TURN`]), which the
/// work itself holds until it ends: a call dropped while it runs (the dialog closed) does not
/// let a second decode start beside it. `None` when the work ended without an answer.
pub(crate) async fn in_decode_turn<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let turn = DECODE_TURN.lock().await;
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        work()
    })
    .await
    .ok()
}

/// The sentence for a file `decode_file` could not read. One it could not open is there (the
/// decoder says unreadable for a file that is not found), so it is never called moved or
/// deleted, even when this app cannot see it either, as in a folder it may not enter (Task
/// RW4).
fn file_problem(path: &Path, error: DecodeError) -> &'static str {
    match error {
        DecodeError::TooBig => errors::FILE_TOO_BIG,
        DecodeError::TooLong => errors::FILE_TOO_LONG,
        DecodeError::TooShort => errors::FILE_TOO_SHORT,
        DecodeError::Unopenable => errors::FILE_UNOPENABLE,
        DecodeError::Unreadable if !path.is_file() => errors::FILE_MISSING,
        DecodeError::Unreadable => {
            let kind = path
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase);
            match kind.as_deref() {
                Some("ogg" | "oga") => errors::FILE_OGG_UNREADABLE,
                Some("opus") => errors::FILE_OPUS,
                Some(kind) if READ_KINDS.contains(&kind) => errors::FILE_DAMAGED,
                _ => errors::FILE_KIND_UNREADABLE,
            }
        }
    }
}

/// The clearest speech in the files `kept`, numbered by each file's place in the paths given.
/// The work is done off the async runtime's threads.
async fn pick(kept: Vec<(usize, Arc<Heard>)>) -> Vec<ReferencePart> {
    tokio::task::spawn_blocking(move || {
        let sounds: Vec<&[f32]> = kept
            .iter()
            .map(|(_, heard)| heard.samples.as_slice())
            .collect();
        reference::pick(&sounds)
            .into_iter()
            .map(|part| ReferencePart {
                file: kept[part.file].0,
                start: part.start,
                end: part.end,
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

// ---- the reference --------------------------------------------------------------------------

/// One file a reference was made from, for the record: never its path or its name.
#[derive(serde::Serialize)]
struct Source {
    sha256: String,
    bytes: u64,
    seconds: f64,
}

/// A reference made of parts: its samples (24 kHz, one channel) and the files it was made
/// from.
struct Made {
    samples: Vec<i16>,
    sources: Vec<Source>,
}

/// The reference made of `parts` of the files at `paths`, as a WAV with the AI label.
pub(crate) async fn preview(paths: &[String], parts: &[ReferencePart]) -> AppResult<Vec<u8>> {
    let made = make_reference(paths, parts, false, MAX_TOTAL_SECONDS).await?;
    Ok(wav::write(&Pcm {
        rate: REFERENCE_RATE,
        samples: made.samples,
    }))
}

/// How many seconds of `parts` of the files at `paths` the reference would keep: the parts
/// with the silence at its two ends trimmed, without the gaps between them
/// ([`reference::kept_seconds`]). *Choose the clip* shows this and gates Next and *Play the
/// reference* on it, and [`make_reference`] refuses by the same count (0.3.0, Task RW3), so a
/// pick that starts in the quiet before the first word no longer passes there and fails on
/// step 3. A file the last analysis read, unchanged since, is not read again.
pub(crate) async fn measure(paths: &[String], parts: &[ReferencePart]) -> AppResult<f64> {
    if parts.len() > MAX_PARTS {
        return Err(errors::too_many_parts());
    }
    let parts = usable_parts(paths, parts);
    let (sounds, _) = sounds_of(paths, &parts, Reading::Analysed, MAX_TOTAL_SECONDS).await?;
    // The person is choosing the parts: what the analysis kept is in use.
    keep_while_used(&ANALYSED);
    tokio::task::spawn_blocking(move || {
        let files: Vec<&[f32]> = sounds.iter().map(Sound::samples).collect();
        reference::kept_seconds(&files, &parts)
    })
    .await
    .map_err(|_| AppError::internal("the parts could not be measured"))
}

/// The parts of the files at `paths` that can be used: a part of a file that is not given, or
/// whose ends are not in order, is not used.
fn usable_parts(paths: &[String], parts: &[ReferencePart]) -> Vec<Part> {
    parts
        .iter()
        .filter(|p| p.file < paths.len() && p.start.is_finite() && p.end.is_finite())
        .filter(|p| p.end > p.start)
        .map(|p| Part {
            file: p.file,
            start: p.start,
            end: p.end,
        })
        .collect()
}

/// The sound of a file a part is in.
enum Sound {
    /// No part is in the file: it is not read.
    Unused,
    /// As the last analysis read it, the file unchanged since.
    Analysed(Arc<Heard>),
    /// Read again now.
    Read(Vec<f32>),
}

impl Sound {
    fn samples(&self) -> &[f32] {
        match self {
            Self::Unused => &[],
            Self::Analysed(heard) => &heard.samples,
            Self::Read(samples) => samples,
        }
    }
}

/// How [`sounds_of`] gets a file's sound.
#[derive(Clone, Copy)]
enum Reading {
    /// Each file is read again, with its record when `record` (for a voice).
    Again { record: bool },
    /// The sound the last analysis kept of a file unchanged since; another is read again.
    Analysed,
}

/// The sound of each file at `paths` that one of `parts` is in, read as `reading` says, in
/// the order given, and no more sound in all than `max_total` seconds.
async fn sounds_of(
    paths: &[String],
    parts: &[Part],
    reading: Reading,
    max_total: f64,
) -> AppResult<(Vec<Sound>, Vec<Source>)> {
    let mut sounds: Vec<Sound> = paths.iter().map(|_| Sound::Unused).collect();
    let mut sources = Vec::new();
    let mut total = 0.0;
    for (index, path) in paths.iter().enumerate() {
        if !parts.iter().any(|p| p.file == index) {
            continue;
        }
        let (analysed, record) = match reading {
            Reading::Analysed => (analysed_sound(path).await, false),
            Reading::Again { record } => (None, record),
        };
        let sound = match analysed {
            Some(heard) => Sound::Analysed(heard),
            None => {
                let (samples, source) = read_again(path, record).await?;
                sources.extend(source);
                Sound::Read(samples)
            }
        };
        total += sound.samples().len() as f64 / f64::from(REFERENCE_RATE);
        if total > max_total + LENGTH_SLACK {
            return Err(errors::recordings_too_long());
        }
        sounds[index] = sound;
    }
    Ok((sounds, sources))
}

/// The sound the last analysis kept of the file at `path`, when the file has not changed
/// since.
async fn analysed_sound(path: &str) -> Option<Arc<Heard>> {
    let key = file_key(path).await?;
    match hold(&ANALYSED).get(&key)? {
        Known::Heard(heard) => Some(heard),
        Known::Long(_) | Known::Refused(_) => None,
    }
}

/// Makes the reference of `parts` of the files at `paths`: reads the files the parts are in
/// (with their SHA-256 when `record`), at most `max_total` seconds of them in all, checks what
/// the reference keeps ([`measure`]'s count) and joins the parts.
async fn make_reference(
    paths: &[String],
    parts: &[ReferencePart],
    record: bool,
    max_total: f64,
) -> AppResult<Made> {
    if parts.len() > MAX_PARTS {
        return Err(errors::too_many_parts());
    }
    let parts = usable_parts(paths, parts);
    // The files the parts are in, each read again once, in the order given.
    let (sounds, sources) = sounds_of(paths, &parts, Reading::Again { record }, max_total).await?;
    let samples = tokio::task::spawn_blocking(move || {
        let files: Vec<&[f32]> = sounds.iter().map(Sound::samples).collect();
        // What the reference keeps, as *Choose the clip* counted it: the silence at its two
        // ends is not counted, nor are the gaps between its parts. A reference that keeps
        // enough is at least that long with its gaps.
        let kept = reference::kept_seconds(&files, &parts);
        if kept < MIN_REFERENCE_SECONDS - LENGTH_SLACK {
            return Err(errors::too_little_speech());
        }
        if kept > MAX_REFERENCE_SECONDS + LENGTH_SLACK {
            return Err(errors::too_much_speech());
        }
        Ok(reference::build(&files, &parts))
    })
    .await
    .map_err(|_| AppError::internal("the reference could not be made"))??;
    Ok(Made { samples, sources })
}

/// Reads a file the parts are in again, off the async runtime's threads and in its turn, with
/// its record when `record`. Any failure is [`errors::recording_unreadable`]: the file was
/// read when it was added, so it has changed or gone since.
async fn read_again(path: &str, record: bool) -> AppResult<(Vec<f32>, Option<Source>)> {
    let path = PathBuf::from(path);
    in_decode_turn(move || {
        let source = if record {
            let (sha256, bytes) = sha256_file(&path).ok_or_else(errors::recording_unreadable)?;
            Some((sha256, bytes))
        } else {
            None
        };
        let decoded = decode::decode_file(&path).map_err(|_| errors::recording_unreadable())?;
        let source = source.map(|(sha256, bytes)| Source {
            sha256,
            bytes,
            seconds: decoded.seconds,
        });
        Ok((decoded.samples, source))
    })
    .await
    .unwrap_or_else(|| Err(errors::recording_unreadable()))
}

/// The SHA-256 of the file at `path`, in lowercase hex, and its size in bytes; `None` when it
/// cannot be read, or is not a regular file. A file larger than `decode` reads is not read
/// here either.
fn sha256_file(path: &Path) -> Option<(String, u64)> {
    // Asked of the path first, as `decode_file` does: opening a pipe would wait for its other
    // end, in the decode turn every other read waits for (Task RW2).
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    // Asked again of what was opened, which is the file that is hashed.
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut file = file.take(decode::MAX_FILE_BYTES + 1);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    let mut bytes = 0u64;
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        bytes += read as u64;
    }
    Some((hex(&hasher.finalize()), bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---- a voice --------------------------------------------------------------------------------

/// `name` trimmed and in NFC, when it keeps the rules of a name: 1 to [`MAX_NAME_CHARS`] characters and
/// no colon. Whether another voice has it is the caller's to ask.
fn checked_name(name: &str) -> AppResult<String> {
    use unicode_normalization::UnicodeNormalization;
    // Kept in one Unicode form (NFC), so an accent typed apart from its letter is the same
    // name, for "name taken" and for "Name:" lines alike (Task RW3).
    let name: String = name.trim().nfc().collect();
    let name = name.as_str();
    if name.is_empty() {
        return Err(errors::name_empty());
    }
    if name.contains(COLONS) {
        return Err(errors::name_has_colon());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(errors::name_too_long());
    }
    Ok(name.to_owned())
}

/// A taken name from the store is [`errors::name_taken`]; anything else is its own error.
fn taken_or(error: store::StoreError) -> AppError {
    match error {
        store::StoreError::Conflict(_) => errors::name_taken(),
        other => other.into(),
    }
}

/// Whether `id` can name a folder of the Voice folder: the ids the app makes are UUIDs, and
/// nothing else is joined to a path.
fn is_folder_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Makes the voice `new` in the Voice folder `folder` and the store: the consent of this
/// version first, then the name, then the reference. Nothing is left behind when any of them
/// is refused.
pub(crate) async fn create(
    store: &store::Store,
    folder: &Path,
    default: &Path,
    new: NewVoice,
) -> AppResult<Voice> {
    if new.consent_version != Some(CONSENT_VERSION) {
        return Err(errors::consent_missing());
    }
    let name = checked_name(&new.name)?;
    if store.voice_by_name(&name).await?.is_some() {
        return Err(errors::name_taken());
    }
    let language = new
        .language
        .as_deref()
        .map(str::trim)
        .filter(|language| !language.is_empty())
        .map(str::to_owned);

    let made = make_reference(&new.paths, &new.parts, true, MAX_TOTAL_SECONDS).await?;
    let seconds = made.samples.len() as f64 / f64::from(REFERENCE_RATE);
    let bytes = wav::write(&Pcm {
        rate: REFERENCE_RATE,
        samples: made.samples,
    });
    let reference_sha256 = hex(&Sha256::digest(&bytes));
    let sources_json = serde_json::to_string(&made.sources).map_err(AppError::internal)?;

    let id = uuid::Uuid::new_v4().to_string();
    let home = folder.join(VOICES_FOLDER).join(&id);
    let (root, default, written) = (folder.to_path_buf(), default.to_path_buf(), home.clone());
    tokio::task::spawn_blocking(move || {
        let not_saved = |e: std::io::Error| errors::voice_not_saved(e.to_string());
        super::clips::ready_root(&root, &default, not_saved)?;
        write_reference(&root, &written, &bytes).map_err(not_saved)
    })
    .await
    .map_err(|_| errors::voice_not_saved("the write did not finish"))??;

    let now = format!("{:.3}", jiff::Timestamp::now());
    let row = store::VoiceRow {
        id,
        name,
        language,
        // Accepted and not kept: see the module's words.
        transcript: None,
        kind: KIND_REFERENCE.to_owned(),
        reference_sha256,
        seconds,
        sources_json,
        consent_version: CONSENT_VERSION,
        consent_text: CONSENT_TEXT.to_owned(),
        consent_at: now.clone(),
        created_at: now,
    };
    if let Err(e) = store.insert_voice(row.clone()).await {
        let _ = tokio::task::spawn_blocking(move || remove_voice_files(&home)).await;
        return Err(taken_or(e));
    }
    forget_analysed();
    Ok(Voice::from(row))
}

/// Writes `bytes` as the reference in the voice's folder `home`, which it makes inside the
/// Voice folder `root` (never `root` itself): under another name first, then given its own,
/// so a reference is never half written.
fn write_reference(root: &Path, home: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_reference_with(root, home, bytes, sync_folder)
}

/// [`write_reference`], with `sync` to wait for the folder's names to be on the disk. The
/// reference itself is synced before its rename, and that is required. The folder's sync is
/// done where it can be: a network share or a FUSE drive refuses it, and the reference is
/// whole by then, so its failure is logged by its kind alone and the reference kept.
fn write_reference_with(
    root: &Path,
    home: &Path,
    bytes: &[u8],
    sync: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    super::clips::make_below(root, home)?;
    let partial = home.join(format!(
        "{PARTIAL_START}{}{PARTIAL_END}",
        uuid::Uuid::new_v4().simple()
    ));
    let written = write_synced(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, home.join(REFERENCE_FILE)));
    if written.is_err() {
        let _ = std::fs::remove_file(&partial);
        let _ = std::fs::remove_dir(home);
        return written;
    }
    if let Err(e) = sync(home) {
        tracing::warn!(
            kind = ?e.kind(),
            "the Voice folder could not be synced; the reference is written"
        );
    }
    Ok(())
}

/// Writes `bytes` to a new file at `path` and waits until they are on the disk, so a power
/// cut after the rename that follows never leaves an empty or half-written reference.
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    std::io::Write::write_all(&mut file, bytes)?;
    file.sync_all()?;
    #[cfg(test)]
    SYNCED.lock().unwrap().push(path.to_path_buf());
    Ok(())
}

/// The files [`write_synced`] waited for, in a test.
#[cfg(test)]
static SYNCED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Whether `path` was written by [`write_synced`], in a test.
#[cfg(test)]
pub(crate) fn was_synced(path: &Path) -> bool {
    SYNCED.lock().unwrap().iter().any(|p| p == path)
}

/// Waits until the names in folder `folder` are on the disk (the rename of a reference), where
/// the system allows a folder to be opened for that (Unix); elsewhere nothing to do.
fn sync_folder(folder: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(folder)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

/// Removes what the app made in a voice's folder `home`: its reference and any reference left
/// half written, then the folder when nothing else is in it. A file the person put there
/// stays, and so does the folder with it. A file already gone is no failure.
fn remove_voice_files(home: &Path) -> std::io::Result<()> {
    let gone_is_fine = |result: std::io::Result<()>| match result {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    };
    gone_is_fine(std::fs::remove_file(home.join(REFERENCE_FILE)))?;
    let entries = match std::fs::read_dir(home) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(PARTIAL_START) && name.ends_with(PARTIAL_END) {
            gone_is_fine(std::fs::remove_file(entry.path()))?;
        }
    }
    // Not empty: something the person put there.
    let _ = std::fs::remove_dir(home);
    Ok(())
}

/// Gives voice `id` the name `name`, by the rules of a new name. A voice may take its own
/// name typed another way.
pub(crate) async fn rename(store: &store::Store, id: &str, name: &str) -> AppResult<Voice> {
    let name = checked_name(name)?;
    if store
        .voice_by_name(&name)
        .await?
        .is_some_and(|other| other.id != id)
    {
        return Err(errors::name_taken());
    }
    match store.rename_voice(id, &name).await {
        Ok(Some(row)) => Ok(Voice::from(row)),
        Ok(None) => Err(AppError::not_found("voice")),
        Err(e) => Err(taken_or(e)),
    }
}

/// Deletes voice `id`: first out of the preferences, so the default voice is the model's own
/// when it was this one (Task RW1: Read aloud speaks in the saved default), and `changed` is
/// called once that is saved, so the webview reads them again; then its row, so it is gone
/// from every list; then what the app made in its folder of the Voice folder `folder`. The
/// preferences are held from the first to the row's delete, so no change in between names the
/// voice again. A voice already gone is nothing to do. The clips spoken in it keep their rows
/// and their sound.
pub(crate) async fn delete(
    store: &store::Store,
    folder: &Path,
    id: &str,
    changed: impl FnOnce(),
) -> AppResult<()> {
    let changing = prefs::changing().await;
    // On purpose before the row's delete, which may then fail: a default the voice no longer
    // is costs one choice, while a default that names a deleted voice fails every Read aloud.
    let forgot = prefs::forget(store, &changing, prefs::Gone::Voice(id)).await?;
    let row = store.delete_voice(id).await;
    drop(changing);
    if forgot {
        changed();
    }
    let Some(row) = row? else {
        return Ok(());
    };
    if !is_folder_id(&row.id) {
        return Ok(());
    }
    let home = folder.join(VOICES_FOLDER).join(&row.id);
    tokio::task::spawn_blocking(move || remove_voice_files(&home))
        .await
        .map_err(|_| errors::reference_not_removed("the removal did not finish"))?
        .map_err(|e| errors::reference_not_removed(e.to_string()))
}

/// The bytes of voice `id`'s reference recording, from the Voice folder `folder`.
pub(crate) async fn reference(store: &store::Store, folder: &Path, id: &str) -> AppResult<Vec<u8>> {
    if !is_folder_id(id) || store.voice(id).await?.is_none() {
        return Err(AppError::not_found("voice"));
    }
    tokio::fs::read(reference_path(folder, id))
        .await
        .map_err(|_| errors::reference_missing())
}

/// At start-up: removes what the app made in each folder of `voices` that no voice owns (the
/// app closed between writing a reference and saving its row), and the folder when nothing
/// else is in it, in the Voice folder the settings name (else `default_folder`). Only a
/// folder whose name is a voice id (a UUID as the app writes it) and that no row has is
/// touched; anything else in the Voice folder stays, and so does one whose reference was
/// written in the last [`ORPHAN_QUIET`] ([`written_lately`]). Returns how many were swept;
/// only that count is logged.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) async fn sweep_orphans(store: &store::Store, default_folder: &Path) -> usize {
    sweep_orphans_with_mode(store, default_folder, &crate::set_aside::SweepMode::Delete).await
}

pub(crate) async fn sweep_orphans_with_mode(
    store: &store::Store,
    default_folder: &Path,
    mode: &crate::set_aside::SweepMode,
) -> usize {
    let folder = super::clips::voice_folder(store, default_folder).await;
    let owned: std::collections::BTreeSet<String> = match store.voices().await {
        Ok(rows) => rows.into_iter().map(|row| row.id).collect(),
        Err(e) => {
            tracing::warn!("voice folders were not swept: the voices could not be read: {e}");
            return 0;
        }
    };
    let voices = folder.join(VOICES_FOLDER);
    let root = folder.clone();
    let mode = mode.clone();
    let swept = tokio::task::spawn_blocking(move || {
        let Ok(entries) = std::fs::read_dir(&voices) else {
            return 0;
        };
        let now = SystemTime::now();
        let orphans = entries.flatten().filter(|entry| {
            let name = entry.file_name();
            // Never a link: only a folder of its own is looked into.
            entry.file_type().is_ok_and(|kind| kind.is_dir())
                && name
                    .to_str()
                    .is_some_and(|id| is_voice_id(id) && !owned.contains(id))
                && !written_lately(&entry.path(), now)
        });
        orphans
            .filter(|entry| match &mode {
                crate::set_aside::SweepMode::Delete => remove_voice_files(&entry.path()).is_ok(),
                crate::set_aside::SweepMode::SetAside(name) => {
                    crate::set_aside::move_aside(&entry.path(), &root, name).is_ok()
                }
            })
            .count()
    })
    .await
    .unwrap_or(0);
    if swept > 0 {
        tracing::info!(folders = swept, "voice folders no voice owns were swept");
    }
    swept
}

/// Whether the reference in voice folder `home`, or a half-written one, was written less than
/// [`ORPHAN_QUIET`] before `now`. A time that cannot be read, or one ahead of `now` (a clock
/// put back), counts as lately: the folder is left for a later start-up. Only the app's files
/// are looked at, not the folder's own time, which not every file system keeps.
fn written_lately(home: &Path, now: SystemTime) -> bool {
    let Ok(entries) = std::fs::read_dir(home) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return false;
        };
        let ours = name == REFERENCE_FILE
            || (name.starts_with(PARTIAL_START) && name.ends_with(PARTIAL_END));
        if !ours {
            return false;
        }
        match entry.metadata().and_then(|meta| meta.modified()) {
            Ok(written) => match now.duration_since(written) {
                Ok(age) => age < ORPHAN_QUIET,
                Err(_) => true,
            },
            Err(_) => true,
        }
    })
}

/// Whether `name` is a voice id as the app writes it: a UUID, lowercase, with its hyphens.
/// A clip's id is one too.
pub(super) fn is_voice_id(name: &str) -> bool {
    uuid::Uuid::parse_str(name).is_ok_and(|id| id.hyphenated().to_string() == name)
}

#[cfg(test)]
#[path = "voices_tests.rs"]
mod tests;
