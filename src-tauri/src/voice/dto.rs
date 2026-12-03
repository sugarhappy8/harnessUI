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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_engine_status_serialises_as_the_contract_shapes_it() {
        let stopped = serde_json::to_value(VoiceEngineStatus::default()).unwrap();
        assert_eq!(
            stopped,
            json!({"state": "stopped", "modelId": null, "onProcessor": false, "note": null, "error": null})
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
        };
        assert_eq!(
            serde_json::to_value(failed).unwrap(),
            json!({
                "state": "failed", "modelId": "catalog:kokoro-82m", "onProcessor": false, "note": null,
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
