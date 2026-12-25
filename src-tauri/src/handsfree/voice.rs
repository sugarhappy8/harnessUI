//! Voice (TTS) and Speech (ASR) readiness, automatic warm-up, and 1-click install helpers for
//! Hands Free.
//!
//! Reuses the app's existing managed [`VoiceEngine`] and [`DictateEngine`] servers without
//! duplicating download, verification, or process lifecycle logic.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use models::voice::voice_catalog;
use tauri::{AppHandle, Emitter, Manager};

use super::{HandsFreeManager, emit_state};
use crate::dictate::engine::DictateEngine;
use crate::dictate::models as dictate_models;
use crate::downloads::DownloadManager;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::voice::dto::EngineState;
use crate::voice::engine::VoiceEngine;
use crate::voice::models as voice_models;
use crate::voice::prefs as voice_prefs;

static WARMING: AtomicBool = AtomicBool::new(false);

/// Live speech-to-text (ASR) and text-to-speech (TTS) readiness snapshot for Hands Free.
#[derive(Debug, Clone, Default)]
pub struct HandsFreeVoiceSnapshot {
    pub speech_ready: bool,
    pub speech_model_name: Option<String>,
    pub speech_loaded: bool,
    pub speech_loading: bool,
    pub speech_downloading: bool,
    pub speech_offer_name: Option<String>,
    pub speech_offer_bytes: Option<u64>,
    pub voice_ready: bool,
    pub voice_model_name: Option<String>,
    pub voice_loaded: bool,
    pub voice_loading: bool,
    pub voice_downloading: bool,
    pub voice_offer_name: Option<String>,
    pub voice_offer_bytes: Option<u64>,
}

/// Resolves the installed speech model (refreshing from disk if it finished downloading recently).
pub async fn resolve_speech_model(
    app: &AppHandle,
    state: &AppState,
) -> AppResult<dictate_models::InstalledModel> {
    match dictate_models::installed(&state.store).await? {
        Some(model) => Ok(model),
        None => {
            let catalog = crate::hub::current_catalog(app).await;
            let models_dir = crate::hub::models_dir(app).await;
            let offered = dictate_models::offered(&catalog);
            dictate_models::refresh_installed(&state.store, &models_dir, offered.as_ref())
                .await?
                .ok_or_else(crate::dictate::errors::no_model)
        }
    }
}

/// Reads current speech (ASR) and voice (TTS) model readiness without making network requests.
pub async fn snapshot(app: &AppHandle) -> HandsFreeVoiceSnapshot {
    let mut snap = HandsFreeVoiceSnapshot::default();
    let Some(state) = app.try_state::<AppState>() else {
        return snap;
    };
    let catalog = crate::hub::current_catalog(app).await;
    let models_dir = crate::hub::models_dir(app).await;

    // Speech (ASR) status.
    if let Ok(ds) = dictate_models::status(&state.store, &models_dir, &catalog).await {
        snap.speech_ready = ds.installed.is_some();
        snap.speech_model_name = ds.installed.as_ref().map(|m| m.name.clone());
        snap.speech_downloading = ds.download_group.is_some();
        if let Some(offer) = ds.offer {
            snap.speech_offer_name = Some(offer.name);
            snap.speech_offer_bytes = Some(offer.size_bytes);
        }
    }
    if let Some(engine) = app.try_state::<Arc<DictateEngine>>() {
        snap.speech_loaded = engine.is_loaded();
    }

    // Voice (TTS) status.
    let saved_prefs = voice_prefs::load(&state.store).await;
    let installed_rows = state.store.voice_models().await.unwrap_or_default();
    let chosen_row = saved_prefs
        .default_model_id
        .as_deref()
        .and_then(|id| installed_rows.iter().find(|r| r.id == id))
        .or_else(|| installed_rows.first());
    if let Some(row) = chosen_row {
        snap.voice_ready = true;
        snap.voice_model_name = Some(row.name.clone());
    }
    if let Ok(list) = voice_models::list(&state.store, &catalog).await {
        snap.voice_downloading = list
            .suggested
            .iter()
            .any(|s| s.installed_id.is_none() && s.download_group.is_some());
        let best_offer = list
            .suggested
            .iter()
            .filter(|s| s.installed_id.is_none())
            .find(|s| s.talk)
            .or_else(|| list.suggested.iter().find(|s| s.installed_id.is_none()));
        if let Some(offer) = best_offer {
            snap.voice_offer_name = Some(offer.name.clone());
            snap.voice_offer_bytes = Some(offer.size_bytes);
        }
    }
    if let Some(engine) = app.try_state::<Arc<VoiceEngine>>() {
        let st = engine.status();
        snap.voice_loaded = matches!(st.state, EngineState::Ready);
        snap.voice_loading = matches!(st.state, EngineState::Starting);
    }

    snap
}

struct WarmGuard;
impl Drop for WarmGuard {
    fn drop(&mut self) {
        WARMING.store(false, Ordering::SeqCst);
    }
}

/// Automatically warms/loads installed TTS voice and ASR speech models in the background so
/// Hands Free speaks and listens without lag. Safe to call repeatedly (deduplicated).
pub async fn warm_models(app: AppHandle) {
    if WARMING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _guard = WarmGuard;
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Some(mgr) = app.try_state::<HandsFreeManager>() else {
        return;
    };

    // 1. Warm the TTS voice model first so spoken responses are ready quickly.
    if let Some(voice_engine) = app.try_state::<Arc<VoiceEngine>>() {
        let saved_prefs = voice_prefs::load(&state.store).await;
        let rows = state.store.voice_models().await.unwrap_or_default();
        let chosen = saved_prefs
            .default_model_id
            .as_deref()
            .and_then(|id| rows.iter().find(|r| r.id == id))
            .or_else(|| rows.first())
            .cloned();
        if let Some(row) = chosen
            && !matches!(voice_engine.status().state, EngineState::Ready)
        {
            let mut snap = snapshot(&app).await;
            snap.voice_loading = true;
            let st = mgr.apply_voice_snapshot(&snap);
            emit_state(&app, &st);

            let res = if row.voices.is_none() {
                let models_dir = crate::hub::models_dir(&app).await;
                let app_emit = app.clone();
                voice_models::prepare(
                    &state.store,
                    &voice_engine,
                    &models_dir,
                    &row.id,
                    move |_| {
                        let _ =
                            app_emit.emit_to(crate::MAIN_WINDOW, voice_models::MODELS_CHANGED, ());
                    },
                )
                .await
                .map(|_| ())
            } else {
                voice_engine.ensure(&row).await.map(|_| ())
            };
            if let Err(err) = res {
                tracing::warn!(code = %err.code, "handsfree voice model warm-up failed");
            }
            let snap = snapshot(&app).await;
            let st = mgr.apply_voice_snapshot(&snap);
            emit_state(&app, &st);
        }
    }

    // 2. Warm the ASR speech model so voice commands start immediately.
    if let Some(dictate_engine) = app.try_state::<Arc<DictateEngine>>()
        && !dictate_engine.is_loaded()
        && let Ok(model) = resolve_speech_model(&app, &state).await
    {
        let mut snap = snapshot(&app).await;
        snap.speech_loading = true;
        let st = mgr.apply_voice_snapshot(&snap);
        emit_state(&app, &st);

        if let Err(err) = dictate_engine.warm(&model.files()).await {
            tracing::warn!(code = %err.code, "handsfree speech model warm-up failed");
        }
        let snap = snapshot(&app).await;
        let st = mgr.apply_voice_snapshot(&snap);
        emit_state(&app, &st);
    }
}

/// Starts downloading the catalog's recommended `"speech"` (ASR) or `"voice"` (TTS) model
/// using the exact same verified download pipeline as Dictate and Voice settings.
pub async fn install_model(app: &AppHandle, kind: &str) -> AppResult<String> {
    let state = app.state::<AppState>();
    let catalog = crate::hub::current_catalog(app).await;
    let models_dir = crate::hub::models_dir(app).await;
    voice_models::make_models_dir(&models_dir).await?;
    let used = voice_models::files_in_use(&state.store, &models_dir).await?;
    let downloads = app.state::<Arc<DownloadManager>>().inner().clone();

    match kind {
        "speech" => {
            let entry = dictate_models::offered(&catalog)
                .ok_or_else(|| AppError::not_found("speech model"))?;
            let (meta, files) = dictate_models::plan_download(&entry, &models_dir, &used)?;
            let remaining = dictate_models::remaining_bytes(&files);
            if reverse::diskspace::free_bytes(&models_dir).is_some_and(|free| remaining > free) {
                return Err(crate::studio::errors::disk_too_small(remaining));
            }
            downloads.start(app, meta, files).await
        }
        "voice" => {
            let installed = state.store.voice_models().await.unwrap_or_default();
            let entries = voice_catalog(&catalog).entries;
            let entry = entries
                .iter()
                .filter(|e| {
                    !installed
                        .iter()
                        .any(|m| m.catalog_id.as_deref() == Some(e.id.as_str()))
                })
                .find(|e| e.talk)
                .or_else(|| {
                    entries.iter().find(|e| {
                        !installed
                            .iter()
                            .any(|m| m.catalog_id.as_deref() == Some(e.id.as_str()))
                    })
                })
                .ok_or_else(|| AppError::not_found("voice model"))?;
            let planned = voice_models::plan_download(entry, &models_dir, &used)?;
            downloads.start(app, planned.meta, planned.files).await
        }
        other => Err(AppError::bad_request(format!(
            "Unknown model kind: {other}. Expected \"speech\" or \"voice\"."
        ))),
    }
}
