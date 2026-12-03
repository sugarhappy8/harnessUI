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
}
