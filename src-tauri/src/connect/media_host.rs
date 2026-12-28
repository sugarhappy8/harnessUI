//! The app's side of the media door (CN3): what a paired computer may run on this one.
//!
//! Offered: the engines list (voice models and their built-in voices, names and ids only, never
//! file paths) and Read aloud with one of this computer's voice models. Refused with
//! `notOffered`: speech to text (recordings stay on the computer that made them, OD-11f),
//! voices made from a recording (CN3.11, same reason) and Studio jobs (not built in 0.7.0).
//!
//! Every admitted job needs Connect sharing on and `canUseMine` for the asking computer; one
//! audit row per job (`my-computers`) holds sizes, seconds and the outcome only.

use std::sync::{Arc, Weak};
use std::time::Duration;

use connect::identity::{DeviceId, StoredDevice};
use connect::limits::MediaTimes;
use connect::media::{
    JobProgress, MediaAsk, MediaCaps, MediaClient, MediaError, MediaEvent, MediaHost, MediaJob,
    MediaPart, MediaReport, MediaResult, PartBody, PartDecl, codes,
};
use futures_util::future::BoxFuture;
use serde_json::json;
use tauri::Manager;
use tokio::sync::watch;

use super::ConnectState;
use crate::error::{AppError, AppResult};
use crate::voice::dto::VoiceChoice;

/// Whether `ask` from `device` may run here. `Err` carries a `connect::media::codes` value.
pub fn media_decision(
    sharing: bool,
    device: Option<&StoredDevice>,
    ask: &MediaAsk,
) -> Result<(), &'static str> {
    if !sharing {
        return Err(codes::NOT_SHARING);
    }
    if !device.is_some_and(|d| d.can_use_mine) {
        return Err(codes::NOT_ALLOWED);
    }
    match ask {
        MediaAsk::Engines { .. } | MediaAsk::Speak { .. } => Ok(()),
        MediaAsk::Studio { .. } | MediaAsk::Transcribe { .. } => Err(codes::NOT_OFFERED),
    }
}

/// One voice model in the engines answer: by type, names and ids only (never file paths).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceEngine {
    pub id: String,
    pub name: String,
    pub voices: Vec<String>,
    pub default_voice: Option<String>,
}

impl From<&store::VoiceModelRow> for VoiceEngine {
    fn from(m: &store::VoiceModelRow) -> Self {
        Self {
            id: m.id.clone(),
            name: m.name.clone(),
            voices: m.voices.clone().unwrap_or_default(),
            default_voice: m.default_voice.clone(),
        }
    }
}

/// The engines answer: voice models and their built-in voices; Studio is not offered.
pub fn engines_document(voice: &[VoiceEngine]) -> serde_json::Value {
    json!({ "voice": voice, "studio": [] })
}

/// The voice a paired computer's Read aloud speaks in. Without a name it is the model's own, never
/// the default voice saved here, which may be one made from a recording (CN3.11).
fn peer_voice(name: Option<String>) -> VoiceChoice {
    name.map_or(VoiceChoice::Default, |name| VoiceChoice::BuiltIn { name })
}

/// The app's side of the media door.
pub(crate) struct AppMediaHost {
    app: tauri::AppHandle,
    connect: Weak<ConnectState>,
}

impl std::fmt::Debug for AppMediaHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppMediaHost").finish_non_exhaustive()
    }
}

impl AppMediaHost {
    pub(crate) fn new(app: tauri::AppHandle, connect: Weak<ConnectState>) -> Self {
        Self { app, connect }
    }

    /// Counts the peer's job as use of this computer (auto-stop).
    fn note_use(&self) {
        if let Some(connect) = self.connect.upgrade() {
            connect.note_peer_activity();
        }
    }

    async fn run_inner(&self, job: MediaJob) -> Result<MediaResult, String> {
        match job.ask {
            MediaAsk::Engines { .. } => {
                let st = self
                    .app
                    .try_state::<crate::state::AppState>()
                    .ok_or_else(|| codes::FAILED.to_owned())?;
                let models = st
                    .store
                    .voice_models()
                    .await
                    .map_err(|_| codes::FAILED.to_owned())?;
                let bytes = serde_json::to_vec(&engines_document(
                    &models.iter().map(VoiceEngine::from).collect::<Vec<_>>(),
                ))
                .map_err(|_| codes::FAILED.to_owned())?;
                Ok(one_part("application/json", bytes))
            }
            MediaAsk::Speak {
                text,
                model_id,
                voice,
                ..
            } => {
                let reading = self
                    .app
                    .try_state::<Arc<crate::voice::speak::Reading>>()
                    .ok_or_else(|| codes::FAILED.to_owned())?;
                let choice = peer_voice(voice);
                let request = format!("connect-{}", job.id);
                let wav = reading
                    .speak(&request, &text, Some(&model_id), Some(&choice))
                    .await
                    .map_err(|e| {
                        tracing::info!("read aloud for a paired computer failed: {}", e.code);
                        codes::FAILED.to_owned()
                    })?;
                Ok(one_part("audio/wav", wav))
            }
            MediaAsk::Studio { .. } | MediaAsk::Transcribe { .. } => {
                Err(codes::NOT_OFFERED.to_owned())
            }
        }
    }
}

fn one_part(mime: &str, bytes: Vec<u8>) -> MediaResult {
    MediaResult {
        parts: vec![MediaPart {
            decl: PartDecl {
                mime: mime.to_owned(),
                size: bytes.len() as u64,
                width: None,
                height: None,
                duration_ms: None,
            },
            body: PartBody::Bytes(bytes),
        }],
        keep: None,
    }
}

impl MediaHost for AppMediaHost {
    fn admit(&self, peer: DeviceId, ask: &MediaAsk) -> Result<(), String> {
        let connect = self
            .connect
            .upgrade()
            .ok_or_else(|| codes::FAILED.to_owned())?;
        let sharing = connect.sharing_fast();
        let device = connect.device_snapshot(&peer);
        media_decision(sharing, device.as_ref(), ask).map_err(str::to_owned)?;
        self.note_use();
        Ok(())
    }

    fn run(
        &self,
        job: MediaJob,
        _progress: watch::Sender<Option<JobProgress>>,
    ) -> BoxFuture<'_, Result<MediaResult, String>> {
        Box::pin(self.run_inner(job))
    }

    fn finished(&self, report: MediaReport) {
        self.note_use();
        let Some(connect) = self.connect.upgrade() else {
            return;
        };
        tauri::async_runtime::spawn(async move {
            let name = connect
                .device_snapshot(&report.peer)
                .map(|d| d.name)
                .unwrap_or_default();
            super::audit::record_media_job(&connect.store, &report, &name).await;
        });
    }
}

// ---- Guest side ---------------------------------------------------------------------------------

/// What a media error means for the person, as an app error naming the other computer.
pub fn media_app_error(name: &str, err: &MediaError) -> AppError {
    use super::words;
    let (code, message, next) = match err {
        MediaError::Refused(c) if c == codes::NOT_SHARING => (
            "connect_not_sharing",
            words::err_not_sharing(name),
            "Switch sharing on there, then try again.",
        ),
        MediaError::Refused(c) if c == codes::NOT_ALLOWED => (
            "connect_not_allowed",
            words::err_not_allowed(name),
            "Allow this computer there, then try again.",
        ),
        MediaError::Refused(c) if c == codes::NOT_OFFERED => (
            "connect_not_offered",
            format!("{name} doesn't offer that to other computers."),
            "Use this computer for it instead.",
        ),
        MediaError::Refused(c) if c == codes::BUSY => (
            "connect_busy",
            words::err_busy(name),
            "Try again in a moment.",
        ),
        MediaError::UpdateBoth => (
            "connect_update_both",
            "Update both computers to the same version of harnessUI.".to_owned(),
            "Then try again.",
        ),
        MediaError::Lost | MediaError::Closed(_) => (
            "connect_unreachable",
            words::err_unreachable(name),
            words::UNREACHABLE_NEXT,
        ),
        MediaError::Refused(_)
        | MediaError::Failed(_)
        | MediaError::TooLarge
        | MediaError::Protocol(_) => (
            "connect_media_failed",
            format!("{name} couldn't finish that."),
            "Try again, or use this computer instead.",
        ),
    };
    AppError::new(code, message, next, err.to_string())
}

impl ConnectState {
    /// Opens a media connection to paired computer `id_hex` (it must be one this computer
    /// uses: `iUseTheirs`). Returns the client and the computer's name.
    async fn media_client(self: &Arc<Self>, id_hex: &str) -> AppResult<(MediaClient, String)> {
        let peer = DeviceId::from_hex(id_hex)
            .map_err(|_| AppError::bad_request("Unknown computer id."))?;
        let dev = self
            .device_snapshot(&peer)
            .filter(|d| d.i_use_theirs)
            .ok_or_else(|| AppError::not_found("paired computer"))?;
        let node = self.ensure_node().await?;
        let mut addrs = dev.parsed_addrs();
        for a in node.blinded_lookup().resolved_addrs(&peer) {
            if !addrs.contains(&a) {
                addrs.insert(0, a);
            }
        }
        super::note_peer_contact(&addrs);
        let conn = node
            .dial_peer_alpn(
                peer,
                &addrs,
                dev.relay.as_deref(),
                connect::limits::ALPN_MEDIA,
                Duration::from_secs(connect::limits::TUNNEL_OPEN_STREAM_TIMEOUT_SECS),
            )
            .await
            .map_err(|e| media_app_error(&dev.name, &MediaError::from_link(&e)))?;
        Ok((
            MediaClient::new(conn, MediaCaps::default(), MediaTimes::default()),
            dev.name,
        ))
    }

    /// The voice models (names, ids and built-in voices) on paired computer `id_hex`.
    pub async fn list_engines(self: &Arc<Self>, id_hex: &str) -> AppResult<serde_json::Value> {
        let (client, name) = self.media_client(id_hex).await?;
        let doc = client
            .engines()
            .await
            .map_err(|e| media_app_error(&name, &e));
        client.connection().close(0u32.into(), b"done");
        doc
    }

    /// Reads `text` aloud on paired computer `id_hex` with one of its voice models (its first
    /// one when `model_id` is `None`) and returns the WAV file. Voices made from a recording
    /// stay on their own computer, so only built-in voice names are sent.
    pub async fn speak_on(
        self: &Arc<Self>,
        id_hex: &str,
        text: &str,
        model_id: Option<&str>,
        voice: Option<&VoiceChoice>,
    ) -> AppResult<Vec<u8>> {
        let voice = match voice {
            None | Some(VoiceChoice::Default) => None,
            Some(VoiceChoice::BuiltIn { name }) => Some(name.clone()),
            Some(VoiceChoice::Own { .. }) => {
                return Err(AppError::new(
                    "connect_not_offered",
                    "Voices made from a recording stay on this computer.",
                    "Pick a built-in voice, or read aloud on this computer.",
                    String::new(),
                ));
            }
        };
        let (client, name) = self.media_client(id_hex).await?;
        let model_id = match model_id {
            Some(id) => id.to_owned(),
            None => {
                let doc = client
                    .engines()
                    .await
                    .map_err(|e| media_app_error(&name, &e))?;
                first_voice_model(&doc).ok_or_else(|| {
                    AppError::new(
                        "voice_no_model",
                        format!("{name} has no voice model yet."),
                        "Add one in Voice there, or read aloud on this computer.",
                        String::new(),
                    )
                })?
            }
        };
        let result = speak_with(&client, text, model_id, voice).await;
        client.connection().close(0u32.into(), b"done");
        result.map_err(|e| media_app_error(&name, &e))
    }
}

/// The first voice model id in an engines answer.
pub fn first_voice_model(doc: &serde_json::Value) -> Option<String> {
    doc.get("voice")?
        .as_array()?
        .iter()
        .find_map(|m| m.get("id")?.as_str().map(str::to_owned))
}

async fn speak_with(
    client: &MediaClient,
    text: &str,
    model_id: String,
    voice: Option<String>,
) -> Result<Vec<u8>, MediaError> {
    let mut job = client
        .start(
            MediaAsk::Speak {
                v: connect::media::MEDIA_VERSION,
                text: text.to_owned(),
                model_id,
                voice,
            },
            Vec::new(),
        )
        .await?;
    loop {
        match job.next().await? {
            MediaEvent::Progress(_) => {}
            MediaEvent::Result(parts) => {
                let [part] = parts.as_slice() else {
                    return Err(MediaError::Protocol(
                        "read aloud answer has one part".into(),
                    ));
                };
                if part.mime != "audio/wav" {
                    return Err(MediaError::Protocol(
                        "read aloud answer is a WAV file".into(),
                    ));
                }
                let bytes = job.read_part(part).await?;
                job.expect_end().await?;
                return Ok(bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(can_use_mine: bool) -> StoredDevice {
        StoredDevice {
            id: "a".repeat(64),
            name: "Desk PC".into(),
            paired_at: "2026-12-15T00:00:00Z".into(),
            can_use_mine,
            i_use_theirs: false,
            lend_memory: false,
            borrow_memory: false,
            last_addrs: Vec::new(),
            tunnel_port: None,
            provider_id: None,
            relay: None,
        }
    }

    fn speak() -> MediaAsk {
        MediaAsk::Speak {
            v: 1,
            text: "hi".into(),
            model_id: "catalog:kokoro".into(),
            voice: None,
        }
    }

    #[test]
    fn engines_and_read_aloud_need_sharing_and_permission() {
        let ok = device(true);
        assert_eq!(media_decision(true, Some(&ok), &speak()), Ok(()));
        assert_eq!(
            media_decision(true, Some(&ok), &MediaAsk::Engines { v: 1 }),
            Ok(())
        );
        assert_eq!(
            media_decision(false, Some(&ok), &speak()),
            Err(codes::NOT_SHARING)
        );
        assert_eq!(
            media_decision(true, Some(&device(false)), &speak()),
            Err(codes::NOT_ALLOWED)
        );
        assert_eq!(
            media_decision(true, None, &speak()),
            Err(codes::NOT_ALLOWED)
        );
    }

    #[test]
    fn a_request_without_a_voice_never_uses_the_voice_saved_here() {
        // `None` would mean "the default saved here" to `Reading::speak`.
        assert_eq!(peer_voice(None), VoiceChoice::Default);
        assert_eq!(
            peer_voice(Some("af_heart".into())),
            VoiceChoice::BuiltIn {
                name: "af_heart".into()
            }
        );
    }

    #[test]
    fn speech_to_text_and_studio_are_not_offered() {
        let ok = device(true);
        let transcribe = MediaAsk::Transcribe {
            v: 1,
            kind: "audio/wav".into(),
            size: 10,
        };
        let studio = MediaAsk::Studio {
            v: 1,
            kind: "picture".into(),
            model: "m".into(),
            prompt: "p".into(),
            settings: serde_json::Value::Null,
            refs: Vec::new(),
        };
        assert_eq!(
            media_decision(true, Some(&ok), &transcribe),
            Err(codes::NOT_OFFERED)
        );
        assert_eq!(
            media_decision(true, Some(&ok), &studio),
            Err(codes::NOT_OFFERED)
        );
    }

    #[test]
    fn the_engines_answer_has_names_and_ids_only() {
        let doc = engines_document(&[VoiceEngine {
            id: "catalog:kokoro".into(),
            name: "Kokoro".into(),
            voices: vec!["af_heart".into()],
            default_voice: Some("af_heart".into()),
        }]);
        assert_eq!(
            doc,
            json!({
                "voice": [{
                    "id": "catalog:kokoro",
                    "name": "Kokoro",
                    "voices": ["af_heart"],
                    "defaultVoice": "af_heart",
                }],
                "studio": [],
            })
        );
    }

    #[test]
    fn the_first_voice_model_is_picked_from_the_engines_answer() {
        let doc = json!({ "voice": [{ "id": "repo:1" }, { "id": "repo:2" }], "studio": [] });
        assert_eq!(first_voice_model(&doc), Some("repo:1".into()));
        assert_eq!(first_voice_model(&json!({ "voice": [] })), None);
        assert_eq!(first_voice_model(&json!({})), None);
    }

    #[test]
    fn refusals_name_the_other_computer() {
        let e = media_app_error("Desk PC", &MediaError::Refused(codes::NOT_ALLOWED.into()));
        assert_eq!(e.code, "connect_not_allowed");
        assert!(e.message.contains("Desk PC"));
        let e = media_app_error("Desk PC", &MediaError::Refused(codes::NOT_OFFERED.into()));
        assert_eq!(e.code, "connect_not_offered");
        let e = media_app_error("Desk PC", &MediaError::Lost);
        assert_eq!(e.code, "connect_unreachable");
    }
}
