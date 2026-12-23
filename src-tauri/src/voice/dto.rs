//! Voice's shapes on the wire: what its commands answer and its events carry. Each one
//! serialises to exactly the shape of the same name in `src/components/voice/types.ts`
//! (camelCase; a Rust `Option` is `null`), which the webview is written against.

use serde::{Deserialize, Serialize};

use crate::error::AppError;

/// Where the voice engine is: `"stopped"`, `"starting"`, `"ready"` or `"failed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EngineState {
    /// No voice engine runs.
    #[default]
    Stopped,
    /// Its model is loading.
    Starting,
    /// It can speak.
    Ready,
    /// It could not start, or it stopped twice while speaking.
    Failed,
}

/// Why Voice runs on the processor although this computer has a graphics card. The webview
/// shows one line for each:
///
/// - `chatFillsCard`: "Voice runs on the processor because the chat model fills the graphics
///   memory, so it is slower."
/// - `studioWorking`: "Voice runs on the processor while Studio is working."
/// - `cardFailed`: "Voice could not start on the graphics card, so it runs on the processor."
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProcessorNote {
    /// The voice model does not fit beside the chat model on the graphics card.
    ChatFillsCard,
    /// A Studio job on this computer holds the graphics card.
    StudioWorking,
    /// The start on the graphics card failed, and the one on the processor worked.
    CardFailed,
}

/// The voice engine as the webview shows it: the answer of `voice_engine_status` and the
/// payload of the `voice-engine` event.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceEngineStatus {
    /// Where the engine is.
    pub state: EngineState,
    /// The voice model it loads, runs or failed with; `None` when it is stopped.
    pub model_id: Option<String>,
    /// It runs (or starts) on the processor.
    pub on_processor: bool,
    /// Why it runs on the processor although there is a graphics card; `None` on the card,
    /// with no card, and when the person chose the processor.
    pub note: Option<ProcessorNote>,
    /// Why it failed; `None` unless `state` is failed.
    pub error: Option<AppError>,
    /// A read aloud for another voice model waits for the clip being made to have all its
    /// pieces (Task RW1): the reply's note says so meanwhile.
    pub behind_clip: bool,
}

impl PartialEq for VoiceEngineStatus {
    /// Two statuses are the same when the webview would show the same: every field, and an
    /// error by its four parts.
    fn eq(&self, other: &Self) -> bool {
        let same_error = match (&self.error, &other.error) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.code == b.code
                    && a.message == b.message
                    && a.next_step == b.next_step
                    && a.details == b.details
            }
            _ => false,
        };
        self.state == other.state
            && self.model_id == other.model_id
            && self.on_processor == other.on_processor
            && self.note == other.note
            && self.behind_clip == other.behind_clip
            && same_error
    }
}

/// The voice to speak with: one the person made (`{"kind":"own","voiceId":…}`), one of the
/// model's own (`{"kind":"builtIn","name":…}`), or the model's default (`{"kind":"default"}`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum VoiceChoice {
    /// A voice the person made, by its id.
    Own {
        /// The voice's id.
        voice_id: String,
    },
    /// One of the model's built-in voices, by the model's name for it.
    BuiltIn {
        /// The built-in voice's name.
        name: String,
    },
    /// The voice the model speaks in when none is chosen.
    #[default]
    Default,
}

/// The statement a person agrees to before a voice is made from audio: the answer of
/// `voice_consent`. Its words are the voice crate's (`voice::reference`), so the dialog shows
/// exactly what is kept with every voice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Consent {
    /// Its version, which `voice_create_voice` must be sent back.
    pub version: u32,
    /// The statement the person ticks.
    pub text: String,
    /// What the dialog says beside it.
    pub warning: String,
}

/// A voice the person made: what `voice_voices` lists and `voice_create_voice` and
/// `voice_rename_voice` answer. It holds no path and nothing of the files it was made from.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    /// Its id.
    pub id: String,
    /// Its name, as used in "Name:" lines.
    pub name: String,
    /// The language it speaks, for models that take one.
    pub language: Option<String>,
    /// What its reference says; always `None` in 0.3.0, which keeps no transcript.
    pub transcript: Option<String>,
    /// How long its reference recording is.
    pub seconds: f64,
    /// When it was made (RFC 3339, UTC, milliseconds).
    pub created_at: String,
}

impl From<store::VoiceRow> for Voice {
    fn from(row: store::VoiceRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            language: row.language,
            transcript: row.transcript,
            seconds: row.seconds,
            created_at: row.created_at,
        }
    }
}

/// Where a clip is in its making: `"working"`, `"done"`, `"stopped"` or `"failed"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceClipState {
    /// Its pieces are being spoken, or wait their turn.
    Working,
    /// Every piece was spoken.
    Done,
    /// It was stopped; the pieces spoken by then are kept.
    Stopped,
    /// It failed; the pieces spoken by then are kept, with the error.
    Failed,
}

impl From<store::ClipState> for VoiceClipState {
    fn from(state: store::ClipState) -> Self {
        match state {
            store::ClipState::Working => Self::Working,
            store::ClipState::Done => Self::Done,
            store::ClipState::Stopped => Self::Stopped,
            store::ClipState::Failed => Self::Failed,
        }
    }
}

/// A voice's name and its words are the person's: they never show in a `Debug` output.
impl std::fmt::Debug for Voice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Voice")
            .field("id", &self.id)
            .field("seconds", &self.seconds)
            .field("created_at", &self.created_at)
            .finish_non_exhaustive()
    }
}

/// One file of `voice_reference_analyze`'s answer, in the order the paths were given.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceFile {
    /// Its place in the paths given, counted from zero.
    pub index: usize,
    /// The file's name, never the folder it is in.
    pub name: String,
    /// How long its sound is; 0 when it cannot be used.
    pub seconds: f64,
    /// Its shape for drawing: at most 1,000 values from 0 to 1; empty when it cannot be used.
    pub peaks: Vec<f32>,
    /// Why it cannot be used, in plain words; `None` when it can.
    pub error: Option<String>,
}

/// A file's name is the person's: it never shows in a `Debug` output.
impl std::fmt::Debug for ReferenceFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReferenceFile")
            .field("index", &self.index)
            .field("seconds", &self.seconds)
            .field("peaks", &self.peaks.len())
            .field("error", &self.error)
            .finish_non_exhaustive()
    }
}

/// A stretch of one file: seconds from the start of file `file` (its place in the paths
/// given).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferencePart {
    /// Which file, counted from zero.
    pub file: usize,
    /// Where it starts, in seconds.
    pub start: f64,
    /// Where it ends, in seconds.
    pub end: f64,
}

/// The answer of `voice_reference_analyze`: each file read, the clearest speech picked in
/// them, and how much speech they hold.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceAnalysis {
    /// Every file, in the order given, those that cannot be used among them.
    pub files: Vec<ReferenceFile>,
    /// The clearest speech, by file and then by time.
    pub picked: Vec<ReferencePart>,
    /// The seconds of speech in all the files that can be used.
    pub speech_seconds: f64,
    /// Set, in plain words, only when the speech totals under the shortest reference: the
    /// dialog then keeps Next off. `None` otherwise.
    pub problem: Option<String>,
}

/// What `voice_create_voice` is sent. A field the webview leaves out reads as empty, so a
/// missing consent is refused in words and not as a broken message.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewVoice {
    /// The name as typed; it is trimmed.
    #[serde(default)]
    pub name: String,
    /// The language it speaks, for models that take one.
    #[serde(default)]
    pub language: Option<String>,
    /// What the clip says. Accepted and not used: 0.3.0 keeps no transcript and sends none
    /// to the engine.
    #[serde(default)]
    pub transcript: Option<String>,
    /// The recordings, as chosen.
    #[serde(default)]
    pub paths: Vec<String>,
    /// The stretches of them the reference is made of.
    #[serde(default)]
    pub parts: Vec<ReferencePart>,
    /// The version of the statement the person ticked; `None` when none was sent.
    #[serde(default)]
    pub consent_version: Option<u32>,
}

/// The name, the words and the paths are the person's: they never show in a `Debug` output.
impl std::fmt::Debug for NewVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewVoice")
            .field("language", &self.language)
            .field("paths", &self.paths.len())
            .field("parts", &self.parts)
            .field("consent_version", &self.consent_version)
            .finish_non_exhaustive()
    }
}

/// One clip of speech made in Voice: an answer of `voice_clip_start` and `voice_clips`, and
/// the payload of the `voice-clip` event. `Debug` shows the text by its length only.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceClip {
    /// Its id.
    pub id: String,
    /// Higher for a later state of the same clip: the webview keeps only an update with a
    /// higher one.
    pub seq: u64,
    /// What it says.
    pub text: String,
    /// Its first line with something in it, for its card's heading.
    pub first_line: String,
    /// The installed model it was made with; `None` once that model is deleted.
    pub model_id: Option<String>,
    /// That model's name when the clip was made.
    pub model_name: String,
    /// The voices it was spoken in ("Mira", "af_heart", "Mira, Tom"), or "voice deleted"
    /// once a voice of the person's it was spoken in is deleted.
    pub voice_label: String,
    /// Where it is in its making.
    pub state: VoiceClipState,
    /// Pieces spoken so far (and kept).
    pub pieces_done: u32,
    /// Pieces its text was split into.
    pub pieces_total: u32,
    /// Its length so far, in seconds.
    pub seconds: f64,
    /// Why it failed; `None` unless it did.
    pub error: Option<AppError>,
    /// What its card notes, one sentence each.
    pub notes: Vec<String>,
    /// When it was started (RFC 3339, UTC, with milliseconds).
    pub created_at: String,
}

impl std::fmt::Debug for VoiceClip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceClip")
            .field("id", &self.id)
            .field("seq", &self.seq)
            .field(
                "text",
                &format_args!("<{} characters>", self.text.chars().count()),
            )
            .field("model_id", &self.model_id)
            .field("state", &self.state)
            .field("pieces_done", &self.pieces_done)
            .field("pieces_total", &self.pieces_total)
            .field("seconds", &self.seconds)
            .field("error", &self.error.as_ref().map(|e| &e.code))
            .field("notes", &self.notes.len())
            .field("created_at", &self.created_at)
            .finish()
    }
}

/// One page of clips, newest first: the answer of `voice_clips`. `next` is the mark of the
/// next page, `None` after the last.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceClipsPage {
    /// The clips of this page.
    pub clips: Vec<VoiceClip>,
    /// What `voice_clips` takes as `before` for the next page; `None` when there is none.
    pub next: Option<String>,
}

/// What deleting a clip did with its sound file: the answer of `voice_clip_delete` (Task RW1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceClipDeleted {
    /// Its sound file: removed, none kept, not in the Voice folder, or not removed.
    pub sound: VoiceClipSound,
}

/// What became of a deleted clip's sound file: `"removed"`, `"noSound"`, `"notFound"` or
/// `"notRemoved"`. The row keeps the file relative to the Voice folder, so a clip made before
/// the folder was changed has its sound file in the earlier folder, where it stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceClipSound {
    /// It was in the Voice folder and was removed.
    Removed,
    /// The clip kept no sound file (or there was no such clip).
    NoSound,
    /// It was not in the Voice folder: made in an earlier one, or removed already.
    NotFound,
    /// It is in the Voice folder and could not be removed.
    NotRemoved,
}

/// An installed voice model, as `voice_models` lists it and `voice_model_prepare` answers it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceModel {
    /// `catalog:<id>`, `repo:<sha16>` or `local:<sha16>`.
    pub id: String,
    pub name: String,
    /// The projector type, for example `kokoro`.
    pub family: String,
    /// The family's proper name ("Kokoro").
    pub family_name: String,
    pub clones: bool,
    pub tried: bool,
    /// Its built-in voices; `None` until the model has been loaded once.
    pub voices: Option<Vec<String>>,
    pub default_voice: Option<String>,
    /// Language codes; empty when unknown.
    pub languages: Vec<String>,
    pub size_bytes: u64,
    /// `catalog`, `search` or `import`.
    pub source: String,
}

/// A voice model the signed catalog suggests, with the installed model it became and the
/// download that fetches it, when there are.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedVoiceModel {
    pub catalog_id: String,
    pub name: String,
    pub family_name: String,
    pub repo: String,
    pub clones: bool,
    pub voices_note: String,
    pub languages_note: String,
    pub why: String,
    pub size_bytes: u64,
    pub licence: crate::dto::LicenceDto,
    /// The [`VoiceModel`] id when it is installed.
    pub installed_id: Option<String>,
    /// The download group while it downloads (paused or failed too: it can go on).
    pub download_group: Option<String>,
    /// Marked as the quickest suggested voice for Talk (0.7.0 D8.2b).
    pub talk: bool,
}

/// The answer of `voice_models`: the installed models, newest first, and the catalog's
/// suggestions in its order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceModels {
    pub installed: Vec<VoiceModel>,
    pub suggested: Vec<SuggestedVoiceModel>,
}

/// A repository a voice search found, as `voice_search` lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceSearchResult {
    /// `owner/name` on Hugging Face.
    pub repo: String,
    pub downloads: u64,
    pub likes: u64,
    /// When it last changed, as Hugging Face says (ISO 8601).
    pub updated: Option<String>,
    /// The licence's id as its tags name it.
    pub licence: Option<String>,
    pub gated: bool,
    /// From its smallest mmproj's first bytes; `None` when they were not read (not yet, or not
    /// in time).
    pub verdict: Option<models::voice::VoiceVerdict>,
}

/// How a pair of files fits this computer's memory (`search::fit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PairFit {
    Comfortable,
    Tight,
    TooBig,
    /// The computer did not say how much memory it has.
    Unknown,
}

/// One backbone with one mmproj of a repository, as `voice_repo` lists them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePair {
    /// Paths inside the repository.
    pub backbone: String,
    pub mmproj: String,
    pub size_bytes: u64,
    /// The backbone's quantization (`Q4_K_M`), and the mmproj's when the repository has more
    /// than one speech part.
    pub label: String,
    pub fit: PairFit,
    /// The installed model made from exactly this pair, when there is one (Task WW1): another
    /// pair of the repository installed leaves this one to download.
    pub installed_id: Option<String>,
}

/// A repository's page in *Get models*, as `voice_repo` answers it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceRepoDetail {
    pub repo: String,
    /// The 40-hex commit its files are listed at; a download pins it.
    pub revision: String,
    pub verdict: models::voice::VoiceVerdict,
    pub pairs: Vec<VoicePair>,
    /// The pair picked for this computer (an index into `pairs`); `None` when there is none.
    pub chosen: Option<usize>,
    pub licence: Option<crate::dto::LicenceDto>,
    pub gated: bool,
}

/// What a person's own files are, as `voice_inspect_files` answers it. The paths and the name
/// come from the person's computer, so its `Debug` output leaves them out.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceFilesInspection {
    /// Full paths of the model file and the speech part, when found.
    pub backbone: Option<String>,
    pub mmproj: Option<String>,
    pub verdict: models::voice::VoiceVerdict,
    /// The name the model gets, from the model file's name.
    pub name: String,
    pub size_bytes: u64,
    /// Both files are already in the models folder (they are then used where they are).
    pub inside_models: bool,
}

impl std::fmt::Debug for VoiceFilesInspection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceFilesInspection")
            .field("backbone", &self.backbone.as_ref().map(|_| "…"))
            .field("mmproj", &self.mmproj.as_ref().map(|_| "…"))
            .field("verdict", &self.verdict)
            .field("size_bytes", &self.size_bytes)
            .field("inside_models", &self.inside_models)
            .finish_non_exhaustive()
    }
}

/// Lifecycle state of an audiobook project (0.7.0 C21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceBookState {
    Draft,
    Working,
    Paused,
    Done,
    Stopped,
    Failed,
}

/// Lifecycle state of one chapter of an audiobook (0.7.0 C21).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VoiceBookChapterState {
    Pending,
    Working,
    Done,
    Failed,
}

/// One "Say it this way" pronunciation rule (0.7.0 C21).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBookPronunciation {
    pub from: String,
    pub to: String,
}

/// One chapter of an audiobook as shown in *Read a document* (0.7.0 C21).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBookChapter {
    pub id: String,
    pub idx: u32,
    pub title: String,
    pub chars: u32,
    pub skipped: bool,
    pub state: VoiceBookChapterState,
    pub parts_done: u32,
    pub parts_total: u32,
    pub seconds: f64,
}

/// An audiobook project as returned by `voice_book_*` commands and `voice-book` events (0.7.0 C21).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBook {
    pub id: String,
    pub title: String,
    pub source_name: String,
    pub model_id: Option<String>,
    pub model_name: String,
    pub voice_label: String,
    pub state: VoiceBookState,
    pub pronunciations: Vec<VoiceBookPronunciation>,
    pub chapters: Vec<VoiceBookChapter>,
    pub parts_done: u32,
    pub parts_total: u32,
    pub total_seconds: f64,
    pub error: Option<AppError>,
    pub created_at: String,
    pub updated_at: String,
}

/// Editable fields for a single chapter inside `voice_book_update` (0.7.0 C21).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBookChapterPatch {
    pub id: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub skipped: Option<bool>,
}

/// Patch payload accepted by `voice_book_update` (0.7.0 C21).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceBookUpdatePatch {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub voice: Option<VoiceChoice>,
    #[serde(default)]
    pub pronunciations: Option<Vec<VoiceBookPronunciation>>,
    #[serde(default)]
    pub chapters: Option<Vec<VoiceBookChapterPatch>>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_engine_status_serialises_as_the_contract_shapes_it() {
        let stopped = serde_json::to_value(VoiceEngineStatus::default()).unwrap();
        assert_eq!(
            stopped,
            json!({"state": "stopped", "modelId": null, "onProcessor": false, "note": null, "error": null, "behindClip": false})
        );
        let failed = VoiceEngineStatus {
            state: EngineState::Failed,
            model_id: Some("catalog:kokoro-82m".into()),
            on_processor: false,
            note: None,
            error: Some(AppError::new(
                "voice_engine_failed",
                "The voice engine could not start.",
                "Try again, or pick a smaller model.",
                "exit status 1",
            )),
            behind_clip: true,
        };
        assert_eq!(
            serde_json::to_value(failed).unwrap(),
            json!({
                "state": "failed", "modelId": "catalog:kokoro-82m", "onProcessor": false, "note": null,
                "behindClip": true,
                "error": {
                    "code": "voice_engine_failed",
                    "message": "The voice engine could not start.",
                    "nextStep": "Try again, or pick a smaller model.",
                    "details": "exit status 1"
                }
            })
        );
        for (state, word) in [
            (EngineState::Stopped, "stopped"),
            (EngineState::Starting, "starting"),
            (EngineState::Ready, "ready"),
            (EngineState::Failed, "failed"),
        ] {
            assert_eq!(serde_json::to_value(state).unwrap(), json!(word));
        }
        for (note, word) in [
            (ProcessorNote::ChatFillsCard, "chatFillsCard"),
            (ProcessorNote::StudioWorking, "studioWorking"),
            (ProcessorNote::CardFailed, "cardFailed"),
        ] {
            let status = VoiceEngineStatus {
                state: EngineState::Ready,
                model_id: Some("catalog:kokoro-82m".into()),
                on_processor: true,
                note: Some(note),
                error: None,
                behind_clip: false,
            };
            assert_eq!(serde_json::to_value(status).unwrap()["note"], json!(word));
        }
    }

    #[test]
    fn two_statuses_are_the_same_when_every_part_is() {
        let error = |details: &str| {
            Some(AppError::new(
                "voice_engine_failed",
                "The voice engine could not start.",
                "Try again, or pick a smaller model.",
                details,
            ))
        };
        let failed = |details: &str| VoiceEngineStatus {
            state: EngineState::Failed,
            model_id: Some("m".into()),
            error: error(details),
            ..VoiceEngineStatus::default()
        };
        assert_eq!(failed("a"), failed("a"));
        assert_ne!(failed("a"), failed("b"));
        assert_ne!(failed("a"), VoiceEngineStatus::default());
        assert_ne!(
            VoiceEngineStatus {
                on_processor: true,
                ..VoiceEngineStatus::default()
            },
            VoiceEngineStatus::default()
        );
        assert_ne!(
            VoiceEngineStatus {
                behind_clip: true,
                ..VoiceEngineStatus::default()
            },
            VoiceEngineStatus::default()
        );
    }

    #[test]
    fn a_clip_serialises_as_the_contract_shapes_it() {
        let clip = VoiceClip {
            id: "c1".into(),
            seq: 3,
            text: "Hello there.\nMira: Hi.".into(),
            first_line: "Hello there.".into(),
            model_id: None,
            model_name: "Chatterbox Turbo".into(),
            voice_label: "default, Mira".into(),
            state: VoiceClipState::Failed,
            pieces_done: 1,
            pieces_total: 2,
            seconds: 1.5,
            error: Some(AppError::new("voice_engine_failed", "M.", "N.", "d")),
            notes: vec!["A part may have been cut short.".into()],
            created_at: "2026-12-03T10:00:00.000Z".into(),
        };
        assert_eq!(
            serde_json::to_value(&clip).unwrap(),
            json!({
                "id": "c1", "seq": 3, "text": "Hello there.\nMira: Hi.", "firstLine": "Hello there.",
                "modelId": null, "modelName": "Chatterbox Turbo", "voiceLabel": "default, Mira",
                "state": "failed", "piecesDone": 1, "piecesTotal": 2, "seconds": 1.5,
                "error": {"code": "voice_engine_failed", "message": "M.", "nextStep": "N.", "details": "d"},
                "notes": ["A part may have been cut short."], "createdAt": "2026-12-03T10:00:00.000Z"
            })
        );
        for (state, word) in [
            (store::ClipState::Working, "working"),
            (store::ClipState::Done, "done"),
            (store::ClipState::Stopped, "stopped"),
            (store::ClipState::Failed, "failed"),
        ] {
            assert_eq!(
                serde_json::to_value(VoiceClipState::from(state)).unwrap(),
                json!(word)
            );
        }
        // The text is never printed.
        let shown = format!("{clip:?}");
        assert!(
            !shown.contains("Hello") && !shown.contains("Mira"),
            "{shown}"
        );
        let page = VoiceClipsPage {
            clips: vec![clip],
            next: Some("mark".into()),
        };
        let page = serde_json::to_value(&page).unwrap();
        assert_eq!(page["next"], json!("mark"));
        assert_eq!(page["clips"][0]["id"], json!("c1"));
    }

    #[test]
    fn a_voice_choice_serialises_as_the_contract_shapes_it() {
        for (choice, shape) in [
            (
                VoiceChoice::Own {
                    voice_id: "v1".into(),
                },
                json!({"kind": "own", "voiceId": "v1"}),
            ),
            (
                VoiceChoice::BuiltIn {
                    name: "af_heart".into(),
                },
                json!({"kind": "builtIn", "name": "af_heart"}),
            ),
            (VoiceChoice::Default, json!({"kind": "default"})),
        ] {
            assert_eq!(serde_json::to_value(&choice).unwrap(), shape);
            assert_eq!(
                serde_json::from_value::<VoiceChoice>(shape).unwrap(),
                choice
            );
        }
    }

    #[test]
    fn the_shapes_of_making_a_voice_are_the_contracts() {
        let consent = Consent {
            version: 1,
            text: "This is my voice.".into(),
            warning: "Not a public figure.".into(),
        };
        assert_eq!(
            serde_json::to_value(consent).unwrap(),
            json!({"version": 1, "text": "This is my voice.", "warning": "Not a public figure."})
        );

        let voice = Voice {
            id: "v1".into(),
            name: "Mira".into(),
            language: None,
            transcript: None,
            seconds: 9.5,
            created_at: "2026-11-30T09:15:02.123Z".into(),
        };
        assert_eq!(
            serde_json::to_value(voice).unwrap(),
            json!({
                "id": "v1", "name": "Mira", "language": null, "transcript": null,
                "seconds": 9.5, "createdAt": "2026-11-30T09:15:02.123Z"
            })
        );

        let analysis = ReferenceAnalysis {
            files: vec![
                ReferenceFile {
                    index: 0,
                    name: "a.wav".into(),
                    seconds: 12.0,
                    peaks: vec![0.0, 0.5, 1.0],
                    error: None,
                },
                ReferenceFile {
                    index: 1,
                    name: "b.m4a".into(),
                    seconds: 0.0,
                    peaks: vec![],
                    error: Some("This kind of file can't be read.".into()),
                },
            ],
            picked: vec![ReferencePart {
                file: 0,
                start: 1.5,
                end: 9.0,
            }],
            speech_seconds: 11.0,
            problem: None,
        };
        assert_eq!(
            serde_json::to_value(analysis).unwrap(),
            json!({
                "files": [
                    {"index": 0, "name": "a.wav", "seconds": 12.0, "peaks": [0.0, 0.5, 1.0], "error": null},
                    {"index": 1, "name": "b.m4a", "seconds": 0.0, "peaks": [], "error": "This kind of file can't be read."}
                ],
                "picked": [{"file": 0, "start": 1.5, "end": 9.0}],
                "speechSeconds": 11.0,
                "problem": null
            })
        );

        // What the webview sends, as it sends it.
        let sent: NewVoice = serde_json::from_value(json!({
            "name": "Mira", "language": "en", "transcript": null,
            "paths": ["/home/me/a.wav"], "parts": [{"file": 0, "start": 0.5, "end": 8.25}],
            "consentVersion": 1
        }))
        .unwrap();
        assert_eq!(sent.name, "Mira");
        assert_eq!(sent.language.as_deref(), Some("en"));
        assert_eq!(sent.paths, ["/home/me/a.wav"]);
        assert_eq!(
            sent.parts,
            [ReferencePart {
                file: 0,
                start: 0.5,
                end: 8.25
            }]
        );
        assert_eq!(sent.consent_version, Some(1));
        // A message without the consent still reads, so it can be refused in words.
        let without: NewVoice =
            serde_json::from_value(json!({"name": "Mira", "paths": [], "parts": []})).unwrap();
        assert_eq!(without.consent_version, None);
    }

    #[test]
    fn the_voice_models_serialise_as_the_contract_shapes_them() {
        let installed = VoiceModel {
            id: "catalog:kokoro-82m-f32".into(),
            name: "Kokoro 82M".into(),
            family: "kokoro".into(),
            family_name: "Kokoro".into(),
            clones: false,
            tried: true,
            voices: None,
            default_voice: None,
            languages: vec!["en".into()],
            size_bytes: 270_230_752,
            source: "catalog".into(),
        };
        assert_eq!(
            serde_json::to_value(&installed).unwrap(),
            json!({
                "id": "catalog:kokoro-82m-f32", "name": "Kokoro 82M", "family": "kokoro",
                "familyName": "Kokoro", "clones": false, "tried": true, "voices": null,
                "defaultVoice": null, "languages": ["en"], "sizeBytes": 270_230_752_u64,
                "source": "catalog"
            })
        );
        let suggested = SuggestedVoiceModel {
            catalog_id: "kokoro-82m-f32".into(),
            name: "Kokoro 82M".into(),
            family_name: "Kokoro".into(),
            repo: "ggml-org/Kokoro-82M-GGUF".into(),
            clones: false,
            voices_note: "54 voices".into(),
            languages_note: "English".into(),
            why: "Reading aloud".into(),
            size_bytes: 270_230_752,
            licence: crate::dto::LicenceDto {
                id: "apache-2.0".into(),
                name: "Apache 2.0".into(),
                url: "https://example.org/licence".into(),
                sha256: "0".repeat(64),
                badge: "green".into(),
                commercial: "yes".into(),
                revenue_limit_usd: None,
                plain_words: "Free for any use.".into(),
                obligations: Vec::new(),
                excluded_regions: Vec::new(),
            },
            installed_id: Some("catalog:kokoro-82m-f32".into()),
            download_group: None,
            talk: false,
        };
        let value = serde_json::to_value(VoiceModels {
            installed: vec![installed],
            suggested: vec![suggested],
        })
        .unwrap();
        let keys = |v: &serde_json::Value| -> Vec<String> {
            let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            keys.sort();
            keys
        };
        assert_eq!(keys(&value), ["installed", "suggested"]);
        assert_eq!(
            keys(&value["suggested"][0]),
            [
                "catalogId",
                "clones",
                "downloadGroup",
                "familyName",
                "installedId",
                "languagesNote",
                "licence",
                "name",
                "repo",
                "sizeBytes",
                "talk",
                "voicesNote",
                "why"
            ]
        );
        assert_eq!(
            value["suggested"][0]["installedId"],
            "catalog:kokoro-82m-f32"
        );
        assert_eq!(
            value["suggested"][0]["downloadGroup"],
            serde_json::Value::Null
        );
        assert_eq!(
            value["suggested"][0]["licence"]["plainWords"],
            "Free for any use."
        );
    }

    #[test]
    fn the_search_shapes_are_the_contracts() {
        use models::voice::{CantRun, VoiceVerdict};
        let keys = |v: &serde_json::Value| -> Vec<String> {
            let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            keys.sort();
            keys
        };
        let result = serde_json::to_value(VoiceSearchResult {
            repo: "ggml-org/Kokoro-82M-GGUF".into(),
            downloads: 12,
            likes: 3,
            updated: None,
            licence: Some("apache-2.0".into()),
            gated: false,
            verdict: None,
        })
        .unwrap();
        assert_eq!(
            result,
            json!({"repo": "ggml-org/Kokoro-82M-GGUF", "downloads": 12, "likes": 3,
                   "updated": null, "licence": "apache-2.0", "gated": false, "verdict": null})
        );
        let pair = VoicePair {
            backbone: "Kokoro-82M-F32.gguf".into(),
            mmproj: "mmproj-Kokoro-82M-F16.gguf".into(),
            size_bytes: 270,
            label: "F32".into(),
            fit: PairFit::TooBig,
            installed_id: Some("repo:0123456789abcdef".into()),
        };
        let detail = serde_json::to_value(VoiceRepoDetail {
            repo: "o/r".into(),
            revision: "a".repeat(40),
            verdict: VoiceVerdict::CantRun {
                reason: CantRun::NotRead,
                projector: None,
            },
            pairs: vec![pair],
            chosen: Some(0),
            licence: None,
            gated: true,
        })
        .unwrap();
        assert_eq!(
            keys(&detail),
            [
                "chosen", "gated", "licence", "pairs", "repo", "revision", "verdict"
            ]
        );
        assert_eq!(
            detail["pairs"][0],
            json!({"backbone": "Kokoro-82M-F32.gguf", "mmproj": "mmproj-Kokoro-82M-F16.gguf",
                   "sizeBytes": 270, "label": "F32", "fit": "tooBig",
                   "installedId": "repo:0123456789abcdef"})
        );
        assert_eq!(
            detail["verdict"],
            json!({"kind": "cantRun", "reason": "notRead", "projector": null})
        );
        for (fit, word) in [
            (PairFit::Comfortable, "comfortable"),
            (PairFit::Tight, "tight"),
            (PairFit::Unknown, "unknown"),
        ] {
            assert_eq!(serde_json::to_value(fit).unwrap(), word);
        }
        let inspection = VoiceFilesInspection {
            backbone: Some("/home/me/Secret/Kokoro-82M-F32.gguf".into()),
            mmproj: None,
            verdict: VoiceVerdict::CantRun {
                reason: CantRun::NoSpeechPart,
                projector: None,
            },
            name: "Kokoro 82M F32".into(),
            size_bytes: 61,
            inside_models: false,
        };
        let value = serde_json::to_value(&inspection).unwrap();
        assert_eq!(
            keys(&value),
            [
                "backbone",
                "insideModels",
                "mmproj",
                "name",
                "sizeBytes",
                "verdict"
            ]
        );
        assert_eq!(value["mmproj"], serde_json::Value::Null);
        // The person's folders and file names stay out of a Debug output.
        let shown = format!("{inspection:?}");
        assert!(
            !shown.contains("Secret") && !shown.contains("Kokoro"),
            "{shown}"
        );
    }

    /// A voice's name, a file's name and the paths of a person's recordings never show in a
    /// `Debug` output, which a log line could carry.
    #[test]
    fn nothing_of_the_persons_shows_in_a_debug_output() {
        let voice = Voice {
            id: "v1".into(),
            name: "Mira Secretname".into(),
            language: None,
            transcript: Some("what she said".into()),
            seconds: 9.5,
            created_at: "2026-11-30T09:15:02.123Z".into(),
        };
        let file = ReferenceFile {
            index: 0,
            name: "mira-secret-reading.wav".into(),
            seconds: 12.0,
            peaks: vec![0.5],
            error: None,
        };
        let new = NewVoice {
            name: "Mira Secretname".into(),
            language: None,
            transcript: Some("what she said".into()),
            paths: vec!["/home/me/Recordings/mira-secret-reading.wav".into()],
            parts: vec![],
            consent_version: Some(1),
        };
        for shown in [
            format!("{voice:?}"),
            format!("{file:?}"),
            format!("{new:?}"),
        ] {
            for private in ["Secretname", "secret", "what she said", "Recordings"] {
                assert!(!shown.contains(private), "{shown}");
            }
        }
    }
}
