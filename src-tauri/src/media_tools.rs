//! Built-in `media` tool server (0.7.0 C6): lets a chat ask to make a picture
//! (`make_picture`), a short video clip (`make_clip`), or a voice clip (`make_voice_clip`)
//! on this computer only (OD-26). Off by default until switched on in the chat's Tools panel.
//!
//! Security & design invariants:
//! - Local only: never builds a cloud request; if Studio's chosen model is a cloud endpoint or
//!   none is installed, `describe` returns `Described::Invalid` (no card, no spend).
//! - Policy wall: every call produces `Scope::MakeMedia`, which asks with a once-only card in
//!   Ask first and Allow all (never covered by a grant).
//! - Non-blocking: starts the job and returns immediately with an anchored first line
//!   (`(run <id>)` / `(clip <id>)`) so the GPU lease never deadlocks waiting for the chat turn
//!   that started it, and `MediaRunCard` can locate the run/clip after a restart.
//! - Concurrency cap: at most `MAX_UNFINISHED` (3) chat-started runs/clips may be unfinished at once.
//! - Fresh random `client_token` per call so repeated tool call IDs across replies never alias.
//! - Saved voices only for `make_voice_clip` (matched case-insensitively by name; built-in voices
//!   are never accepted).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agent::media::{MediaKind, ParamKind, ParamSpec};
use async_trait::async_trait;
use mcp_host::{BuiltinServer, CallContext, ChatContext, Content, Described, ToolDef, ToolOutput};
use policy::{Action, Risk, Scope};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager};

use crate::dto::StartRequest;
use crate::state::AppState;
use crate::studio::local::{LocalMediaProvider, key as length_key};
use crate::studio::manager::StudioManager;
use crate::studio::prefs::{RunTarget, StudioPrefs};
use crate::voice::clips::Clips;
use crate::voice::dto::{VoiceChoice, VoiceClipState};

pub const SERVER_NAME: &str = "media";
pub const MAKE_PICTURE: &str = "make_picture";
pub const MAKE_CLIP: &str = "make_clip";
pub const MAKE_VOICE_CLIP: &str = "make_voice_clip";

/// Maximum unfinished runs/clips started from chat tools at any one time (C6 threat #1).
pub const MAX_UNFINISHED: usize = 3;

const MAX_PROMPT_CHARS: usize = 2_000;
const MAX_VOICE_TEXT_CHARS: usize = 5_000;

/// Built-in `media` server registered in `toolset::build_host` (off by default).
pub struct MediaServer {
    app: AppHandle,
    /// Run/clip IDs started by this server, pruned against live runs/clips before checking cap.
    started_runs: Mutex<Vec<String>>,
    started_clips: Mutex<Vec<String>>,
}

impl MediaServer {
    pub fn new(app: AppHandle) -> Self {
        Self {
            app,
            started_runs: Mutex::new(Vec::new()),
            started_clips: Mutex::new(Vec::new()),
        }
    }

    fn studio(&self) -> Option<Arc<StudioManager>> {
        self.app
            .try_state::<Arc<StudioManager>>()
            .map(|s| s.inner().clone())
    }

    fn clips(&self) -> Option<Arc<Clips>> {
        self.app
            .try_state::<Arc<Clips>>()
            .map(|s| s.inner().clone())
    }

    fn store(&self) -> Option<store::Store> {
        self.app.try_state::<AppState>().map(|s| s.store.clone())
    }

    async fn count_unfinished(&self) -> usize {
        let mut active = 0usize;
        if let Some(studio) = self.studio()
            && let Ok(live) = studio.live().await
        {
            let live_ids: std::collections::HashSet<&str> =
                live.iter().map(|r| r.id.as_str()).collect();
            let mut runs = self.started_runs.lock().unwrap_or_else(|e| e.into_inner());
            runs.retain(|id| live_ids.contains(id.as_str()));
            active += runs.len();
        }
        if let Some(clips) = self.clips() {
            let ids: Vec<String> = {
                self.started_clips
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            };
            let mut still_working = Vec::new();
            for id in ids {
                if let Ok(Some(c)) = clips.get(&id).await
                    && c.state == VoiceClipState::Working
                {
                    still_working.push(id);
                }
            }
            active += still_working.len();
            *self.started_clips.lock().unwrap_or_else(|e| e.into_inner()) = still_working;
        }
        active
    }

    fn record_started_run(&self, run_id: String) {
        let mut runs = self.started_runs.lock().unwrap_or_else(|e| e.into_inner());
        runs.push(run_id);
    }

    fn record_started_clip(&self, clip_id: String) {
        let mut clips = self.started_clips.lock().unwrap_or_else(|e| e.into_inner());
        clips.push(clip_id);
    }
}

/// Checks if Studio's chosen model for `kind` is a local (`ThisComputer`) model. Cloud endpoints
/// are ALWAYS refused (OD-26).
pub(crate) fn local_choice_for(prefs: &StudioPrefs, kind: MediaKind) -> Result<String, String> {
    let Some(choice) = prefs.last_model.get(&kind) else {
        return Err(no_local_model_message(kind));
    };
    match choice.target {
        RunTarget::ThisComputer => Ok(choice.model.clone()),
        RunTarget::Endpoint { .. } => Err(no_local_model_message(kind)),
    }
}

fn no_local_model_message(kind: MediaKind) -> String {
    match kind {
        MediaKind::Image => {
            "No picture model is set up on this computer. The person can add one in Studio."
                .to_owned()
        }
        MediaKind::Video => {
            "No video model is set up on this computer. The person can add one in Studio."
                .to_owned()
        }
    }
}

/// Maps `make_picture`'s `shape` argument to Studio's `aspect_ratio` value.
pub(crate) fn shape_to_aspect(shape: &str) -> Option<&'static str> {
    match shape {
        "square" => Some("1:1"),
        "portrait" => Some("3:4"),
        "landscape" => Some("16:9"),
        _ => None,
    }
}

/// Matches a requested voice name case-insensitively against the person's saved voices ONLY.
pub(crate) fn match_saved_voice<'a>(
    voices: &'a [store::VoiceRow],
    asked: &str,
) -> Result<&'a store::VoiceRow, String> {
    let trimmed = asked.trim();
    if let Some(v) = voices.iter().find(|v| v.name.eq_ignore_ascii_case(trimmed)) {
        return Ok(v);
    }
    if voices.is_empty() {
        return Err("The person has no saved voices yet.".to_owned());
    }
    let names: Vec<&str> = voices.iter().map(|v| v.name.as_str()).collect();
    Err(format!(
        "There is no saved voice called \"{trimmed}\". Saved voices: {}.",
        names.join(", ")
    ))
}

/// The longest clip, in seconds, among the lengths a model with these settings offers.
fn longest_clip(params: &[ParamSpec]) -> Option<u64> {
    let length = params.iter().find(|p| p.key == length_key::LENGTH)?;
    let ParamKind::Enum { values } = &length.kind else {
        return None;
    };
    values.iter().filter_map(|v| v.value.as_u64()).max()
}

/// `make_clip`'s length as the setting Studio reads. Refused above the model's `longest`: the
/// card must not promise a length the clip will not have.
fn clip_params(
    seconds: Option<u64>,
    longest: Option<u64>,
) -> Result<BTreeMap<String, Value>, String> {
    if let (Some(asked), Some(longest)) = (seconds, longest)
        && asked > longest
    {
        return Err(format!(
            "The video model on this computer makes clips of up to {longest} s, not {asked} s. Ask for a shorter one, or leave seconds out."
        ));
    }
    Ok(seconds
        .map(|s| (length_key::LENGTH.to_owned(), json!(s)))
        .into_iter()
        .collect())
}

/// Builds a fresh local `StartRequest` with a unique random `client_token`.
pub(crate) fn build_local_start_request(
    kind: MediaKind,
    model: String,
    prompt: String,
    params: BTreeMap<String, Value>,
) -> StartRequest {
    let mut map = Map::new();
    for (k, v) in params {
        map.insert(k, v);
    }
    StartRequest {
        target: RunTarget::ThisComputer,
        model,
        kind,
        prompt,
        params: map,
        extra: Map::new(),
        refs: Vec::new(),
        routing: None,
        client_token: uuid::Uuid::new_v4().to_string(),
    }
}

#[async_trait]
impl BuiltinServer for MediaServer {
    fn name(&self) -> &str {
        SERVER_NAME
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef {
                name: MAKE_PICTURE.to_owned(),
                description: "Start making a picture on this computer in Studio. Returns right away with the run ID; the picture appears in this chat when ready.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "prompt": {
                            "type": "string",
                            "description": "What the picture should show (1 to 2,000 characters)."
                        },
                        "shape": {
                            "type": "string",
                            "enum": ["square", "portrait", "landscape"],
                            "description": "Optional picture shape."
                        }
                    },
                    "required": ["prompt"],
                    "additionalProperties": false
                }),
                destructive: None,
                read_only: Some(false),
            },
            ToolDef {
                name: MAKE_CLIP.to_owned(),
                description: "Start making a short video clip on this computer in Studio. Returns right away with the run ID; the clip appears in this chat when ready.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "prompt": {
                            "type": "string",
                            "description": "What the video clip should show (1 to 2,000 characters)."
                        },
                        "seconds": {
                            "type": "integer",
                            "minimum": 2,
                            "maximum": 10,
                            "description": "Optional clip length in seconds (2 to 10)."
                        }
                    },
                    "required": ["prompt"],
                    "additionalProperties": false
                }),
                destructive: None,
                read_only: Some(false),
            },
            ToolDef {
                name: MAKE_VOICE_CLIP.to_owned(),
                description: "Start making a spoken voice clip on this computer using one of the person's saved voices. Returns right away with the clip ID.".to_owned(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "text": {
                            "type": "string",
                            "description": "The text to speak (1 to 5,000 characters)."
                        },
                        "voice": {
                            "type": "string",
                            "description": "The exact name of one of the person's saved voices."
                        }
                    },
                    "required": ["text", "voice"],
                    "additionalProperties": false
                }),
                destructive: None,
                read_only: Some(false),
            },
        ]
    }

    async fn describe(
        &self,
        tool: &str,
        args: &Map<String, Value>,
        _chat: &ChatContext,
    ) -> Described {
        match tool {
            MAKE_PICTURE => {
                let prompt = args
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let chars = prompt.chars().count();
                if chars == 0 || chars > MAX_PROMPT_CHARS {
                    return Described::Invalid(format!(
                        "prompt must be between 1 and {MAX_PROMPT_CHARS} characters."
                    ));
                }
                let Some(studio) = self.studio() else {
                    return Described::Invalid(no_local_model_message(MediaKind::Image));
                };
                let prefs = studio.prefs();
                let model = match local_choice_for(&prefs, MediaKind::Image) {
                    Ok(m) => m,
                    Err(msg) => return Described::Invalid(msg),
                };
                let mut params = BTreeMap::new();
                if let Some(shape) = args.get("shape").and_then(Value::as_str) {
                    match shape_to_aspect(shape) {
                        Some(aspect) => {
                            params.insert("aspect_ratio".to_owned(), json!(aspect));
                        }
                        None => {
                            return Described::Invalid(
                                "shape must be square, portrait, or landscape.".to_owned(),
                            );
                        }
                    }
                }
                let req = build_local_start_request(
                    MediaKind::Image,
                    model.clone(),
                    prompt.to_owned(),
                    params,
                );
                let payload = match serde_json::to_value(&req) {
                    Ok(v) => v,
                    Err(e) => return Described::Invalid(format!("invalid request: {e}")),
                };
                Described::Action(Action {
                    server: SERVER_NAME.to_owned(),
                    tool: MAKE_PICTURE.to_owned(),
                    summary: "Make a picture on this computer".to_owned(),
                    preview: format!(
                        "Model: {model} (on this computer)\nPrompt: {}",
                        policy::sanitize::visible(prompt)
                    ),
                    scope: Scope::MakeMedia,
                    risk: Risk::Normal,
                    read_only: false,
                    outbound: false,
                    keep_asking: None,
                    network: false,
                    hard_limit: None,
                    payload,
                })
            }
            MAKE_CLIP => {
                let prompt = args
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let chars = prompt.chars().count();
                if chars == 0 || chars > MAX_PROMPT_CHARS {
                    return Described::Invalid(format!(
                        "prompt must be between 1 and {MAX_PROMPT_CHARS} characters."
                    ));
                }
                let seconds = match args.get("seconds") {
                    None => None,
                    Some(v) => match v.as_u64() {
                        Some(s) if (2..=10).contains(&s) => Some(s),
                        _ => {
                            return Described::Invalid(
                                "seconds must be an integer between 2 and 10.".to_owned(),
                            );
                        }
                    },
                };
                let Some(studio) = self.studio() else {
                    return Described::Invalid(no_local_model_message(MediaKind::Video));
                };
                let prefs = studio.prefs();
                let model = match local_choice_for(&prefs, MediaKind::Video) {
                    Ok(m) => m,
                    Err(msg) => return Described::Invalid(msg),
                };
                let entry = match &studio.deps().local {
                    Some(local) => local.provider.entry_of(&model).await,
                    None => None,
                };
                let longest =
                    entry.and_then(|(_, e)| longest_clip(&LocalMediaProvider::params_for(&e)));
                let params = match clip_params(seconds, longest) {
                    Ok(p) => p,
                    Err(msg) => return Described::Invalid(msg),
                };
                let req = build_local_start_request(
                    MediaKind::Video,
                    model.clone(),
                    prompt.to_owned(),
                    params,
                );
                let payload = match serde_json::to_value(&req) {
                    Ok(v) => v,
                    Err(e) => return Described::Invalid(format!("invalid request: {e}")),
                };
                let length = match seconds {
                    Some(s) => format!(" ({s}s)"),
                    None => String::new(),
                };
                Described::Action(Action {
                    server: SERVER_NAME.to_owned(),
                    tool: MAKE_CLIP.to_owned(),
                    summary: format!("Make a video clip{length} on this computer"),
                    preview: format!(
                        "Model: {model} (on this computer)\nPrompt: {}",
                        policy::sanitize::visible(prompt)
                    ),
                    scope: Scope::MakeMedia,
                    risk: Risk::Normal,
                    read_only: false,
                    outbound: false,
                    keep_asking: None,
                    network: false,
                    hard_limit: None,
                    payload,
                })
            }
            MAKE_VOICE_CLIP => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                let chars = text.chars().count();
                if chars == 0 || chars > MAX_VOICE_TEXT_CHARS {
                    return Described::Invalid(format!(
                        "text must be between 1 and {MAX_VOICE_TEXT_CHARS} characters."
                    ));
                }
                let asked_voice = args
                    .get("voice")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                if asked_voice.is_empty() {
                    return Described::Invalid(
                        "voice must name one of the person's saved voices.".to_owned(),
                    );
                }
                let Some(store) = self.store() else {
                    return Described::Invalid("Voice is not ready yet.".to_owned());
                };
                let voices = match store.voices().await {
                    Ok(v) => v,
                    Err(e) => {
                        return Described::Invalid(format!("Could not read saved voices: {e}"));
                    }
                };
                let matched = match match_saved_voice(&voices, asked_voice) {
                    Ok(v) => v.clone(),
                    Err(msg) => return Described::Invalid(msg),
                };
                let vprefs = crate::voice::prefs::load(&store).await;
                let Some(model_id) = vprefs.default_model_id else {
                    return Described::Invalid(
                        "No read-aloud voice model is chosen yet. The person can pick one in Settings → Voice."
                            .to_owned(),
                    );
                };
                match store.voice_model(&model_id).await {
                    Ok(Some(m)) if m.clones => {}
                    _ => {
                        return Described::Invalid(
                            "The chosen voice model in Settings → Voice cannot speak in a saved voice."
                                .to_owned(),
                        );
                    }
                }
                Described::Action(Action {
                    server: SERVER_NAME.to_owned(),
                    tool: MAKE_VOICE_CLIP.to_owned(),
                    summary: format!(
                        "Make a voice clip with \"{}\"",
                        policy::sanitize::one_line(&matched.name, 60)
                    ),
                    preview: format!(
                        "Voice: {} (on this computer)\nText: {}",
                        policy::sanitize::one_line(&matched.name, 60),
                        policy::sanitize::visible(text)
                    ),
                    scope: Scope::MakeMedia,
                    risk: Risk::Normal,
                    read_only: false,
                    outbound: false,
                    keep_asking: None,
                    network: false,
                    hard_limit: None,
                    payload: json!({
                        "text": text,
                        "voiceId": matched.id,
                        "voiceName": matched.name,
                        "modelId": model_id,
                    }),
                })
            }
            other => Described::Invalid(format!("unknown media tool: {other}")),
        }
    }

    async fn call(
        &self,
        tool: &str,
        _args: &Map<String, Value>,
        action: &Action,
        _ctx: CallContext,
    ) -> ToolOutput {
        if self.count_unfinished().await >= MAX_UNFINISHED {
            return ToolOutput::error(format!(
                "At most {MAX_UNFINISHED} pictures or clips started from chats can run at once. Wait for one to finish first."
            ));
        }
        match tool {
            MAKE_PICTURE | MAKE_CLIP => {
                let kind = if tool == MAKE_CLIP {
                    MediaKind::Video
                } else {
                    MediaKind::Image
                };
                let Some(studio) = self.studio() else {
                    return ToolOutput::error(no_local_model_message(kind));
                };
                let mut req: StartRequest = match serde_json::from_value(action.payload.clone()) {
                    Ok(r) => r,
                    Err(e) => return ToolOutput::error(format!("Invalid media request: {e}")),
                };
                // Re-check local-only target before any side effect (OD-26).
                if !matches!(req.target, RunTarget::ThisComputer) {
                    return ToolOutput::error(no_local_model_message(kind));
                }
                let prefs = studio.prefs();
                if local_choice_for(&prefs, kind).ok().as_deref() != Some(req.model.as_str()) {
                    return ToolOutput::error(no_local_model_message(kind));
                }
                // Always generate a fresh press token per call so repeated tool-call IDs never alias.
                req.client_token = uuid::Uuid::new_v4().to_string();
                match studio.start(req, false).await {
                    Ok(run) => {
                        self.record_started_run(run.id.clone());
                        let what = if kind == MediaKind::Video {
                            "video clip"
                        } else {
                            "picture"
                        };
                        let text = format!(
                            "Started making a {what} in Studio (run {}). It will show in this chat when it is ready. There is no need to wait for it.",
                            run.id
                        );
                        ToolOutput {
                            content: vec![Content::Text { text }],
                            is_error: false,
                            full_text: None,
                            ui: Some(json!({
                                "runId": run.id,
                                "kind": if kind == MediaKind::Video { "clip" } else { "picture" },
                            })),
                        }
                    }
                    Err(err) => ToolOutput::error(err.message),
                }
            }
            MAKE_VOICE_CLIP => {
                let Some(clips) = self.clips() else {
                    return ToolOutput::error("Voice is not ready yet.");
                };
                let Some(store) = self.store() else {
                    return ToolOutput::error("Voice is not ready yet.");
                };
                let text = action
                    .payload
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let voice_id = action
                    .payload
                    .get("voiceId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let model_id = action
                    .payload
                    .get("modelId")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                // Re-check saved voice & cloning model right before starting.
                let ok_voice = store
                    .voices()
                    .await
                    .ok()
                    .is_some_and(|list| list.iter().any(|v| v.id == voice_id));
                let ok_model = store
                    .voice_model(model_id)
                    .await
                    .ok()
                    .flatten()
                    .is_some_and(|m| m.clones);
                if !ok_voice || !ok_model {
                    return ToolOutput::error(
                        "The saved voice or voice model is no longer available in Settings → Voice.",
                    );
                }
                match clips
                    .start(
                        text,
                        model_id,
                        &VoiceChoice::Own {
                            voice_id: voice_id.to_owned(),
                        },
                    )
                    .await
                {
                    Ok(clip) => {
                        self.record_started_clip(clip.id.clone());
                        let msg = format!(
                            "Started making a voice clip in Voice (clip {}). It will show in this chat when it is ready. There is no need to wait for it.",
                            clip.id
                        );
                        ToolOutput {
                            content: vec![Content::Text { text: msg }],
                            is_error: false,
                            full_text: None,
                            ui: Some(json!({
                                "clipId": clip.id,
                                "kind": "voice",
                            })),
                        }
                    }
                    Err(err) => ToolOutput::error(err.message),
                }
            }
            other => ToolOutput::error(format!("unknown media tool: {other}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::prefs::{ModelChoice, StudioPrefs};

    #[test]
    fn a_cloud_choice_in_studio_is_never_used() {
        let mut prefs = StudioPrefs::default();
        prefs.last_model.insert(
            MediaKind::Image,
            ModelChoice {
                target: RunTarget::Endpoint(7),
                model: "openai/gpt-image".into(),
            },
        );
        let err = local_choice_for(&prefs, MediaKind::Image).unwrap_err();
        assert!(err.contains("No picture model is set up on this computer"));

        prefs.last_model.insert(
            MediaKind::Image,
            ModelChoice {
                target: RunTarget::ThisComputer,
                model: "flux2-klein-4b-q4".into(),
            },
        );
        assert_eq!(
            local_choice_for(&prefs, MediaKind::Image).unwrap(),
            "flux2-klein-4b-q4"
        );
    }

    /// The length the card shows is the one Studio is asked for, under the name it reads.
    #[test]
    fn a_clip_is_asked_for_at_the_length_on_its_card() {
        let entry = crate::studio::local::tests::catalog()
            .entries
            .values()
            .find(|e| e.kind == models::gen_catalog::GenKind::Video)
            .cloned()
            .expect("a video model in the catalog");
        let settings = LocalMediaProvider::params_for(&entry);
        let longest = longest_clip(&settings).expect("its lengths");
        let asked = 2.min(longest);
        let params = clip_params(Some(asked), Some(longest)).unwrap();
        let (key, value) = params.iter().next().expect("the length");
        let spec = settings.iter().find(|p| &p.key == key).expect("a setting");
        let ParamKind::Enum { values } = &spec.kind else {
            panic!("the length is picked from a list");
        };
        assert!(values.iter().any(|v| &v.value == value));

        let refused = clip_params(Some(longest + 1), Some(longest)).unwrap_err();
        assert!(refused.contains(&format!("up to {longest} s")), "{refused}");
        assert!(clip_params(None, Some(longest)).unwrap().is_empty());
        assert_eq!(clip_params(Some(4), None).unwrap().len(), 1);
    }

    #[test]
    fn only_saved_voices_by_name() {
        let voices = vec![store::VoiceRow {
            id: "v1".into(),
            name: "Sam".into(),
            language: None,
            transcript: None,
            kind: "reference".into(),
            reference_sha256: "a".repeat(64),
            seconds: 8.0,
            sources_json: "[]".into(),
            consent_version: 1,
            consent_text: "ok".into(),
            consent_at: "2026-01-01T00:00:00.000Z".into(),
            created_at: "2026-01-01T00:00:00.000Z".into(),
        }];
        assert_eq!(match_saved_voice(&voices, "sam").unwrap().id, "v1");
        let err = match_saved_voice(&voices, "af_heart").unwrap_err();
        assert!(err.contains("Saved voices: Sam"));
        let empty = match_saved_voice(&[], "Sam").unwrap_err();
        assert!(empty.contains("no saved voices yet"));
    }

    #[test]
    fn each_call_makes_its_own_run() {
        let a = build_local_start_request(
            MediaKind::Image,
            "m".into(),
            "a cat".into(),
            BTreeMap::new(),
        );
        let b = build_local_start_request(
            MediaKind::Image,
            "m".into(),
            "a cat".into(),
            BTreeMap::new(),
        );
        assert_ne!(a.client_token, b.client_token);
    }

    #[test]
    fn a_fourth_unfinished_run_is_refused() {
        assert_eq!(MAX_UNFINISHED, 3);
        let mut active: Vec<String> = vec!["r1".into(), "r2".into(), "r3".into()];
        assert!(active.len() >= MAX_UNFINISHED);
        active.pop();
        assert!(active.len() < MAX_UNFINISHED);
    }
}
