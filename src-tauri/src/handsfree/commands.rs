//! Scoped Tauri IPC commands for Hands Free (v0.8.5).
//!
//! Security invariants:
//! - Pill + main commands enforce `only_windows(window.label(), &[MAIN_WINDOW, HANDSFREE_WINDOW])`.
//! - Settings and global-hotkey mutations enforce `only_main_window(window.label())`.
//! - Voice streaming delegates to `dictate::live::LiveSessions::start_for_window` so partial
//!   transcripts return only to the requesting window.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};

use super::{
    ConfirmDecision, HANDSFREE_HOTKEY_SETTING, HANDSFREE_OPEN_MAIN_EVENT,
    HANDSFREE_SETTINGS_SETTING, HANDSFREE_WINDOW, HandsFreeManager, HandsFreeMode,
    HandsFreeSettingsDto, HandsFreeSpeed, HandsFreeStatusDto, HandsFreeVisionModelDto, emit_state,
    loop_runner, window as hf_window,
};
use crate::error::{AppError, AppResult};
use crate::hotkey::Hotkey;
use crate::state::AppState;

const MAX_GOAL_CHARS: usize = 4_000;

fn check_pill_or_main(label: &str) -> AppResult<()> {
    crate::commands::only_windows(label, &[crate::MAIN_WINDOW, HANDSFREE_WINDOW])
}

async fn load_settings(state: &AppState) -> HandsFreeSettingsDto {
    let mut dto: HandsFreeSettingsDto = state
        .store
        .get_setting(HANDSFREE_SETTINGS_SETTING)
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    dto.shortcut = state
        .store
        .get_setting::<String>(HANDSFREE_HOTKEY_SETTING)
        .await
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty());
    dto
}

#[tauri::command]
pub async fn handsfree_status(
    window: tauri::WebviewWindow,
    app: AppHandle,
    mgr: State<'_, HandsFreeManager>,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    let (model_name, supports_vision) = hf_window::current_vision_readiness(&app);
    let computer_available = app
        .try_state::<crate::computer_cmd::ComputerHandle>()
        .is_some_and(|c| c.0.is_some());
    let mut status = mgr.snapshot();
    status.model_name = model_name;
    status.supports_vision = supports_vision;
    status.computer_available = computer_available;
    Ok(status)
}

#[tauri::command]
pub async fn handsfree_open(
    window: tauri::WebviewWindow,
    app: AppHandle,
    mode: Option<HandsFreeMode>,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    hf_window::show(&app, mode).await
}

#[tauri::command]
pub async fn handsfree_close(window: tauri::WebviewWindow, app: AppHandle) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    hf_window::hide(&app);
    Ok(())
}

#[tauri::command]
pub async fn handsfree_resize(
    window: tauri::WebviewWindow,
    app: AppHandle,
    height: f64,
) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    hf_window::resize_height(&app, height);
    Ok(())
}

#[tauri::command]
pub async fn handsfree_start_task(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    goal: String,
    mode: HandsFreeMode,
    speed: HandsFreeSpeed,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    let trimmed = goal.trim();
    if trimmed.is_empty() {
        return Err(AppError::bad_request(
            "Tell Hands Free what you want to do first.",
        ));
    }
    if trimmed.chars().count() > MAX_GOAL_CHARS {
        return Err(AppError::bad_request(
            "Keep your request under 4,000 characters.",
        ));
    }
    let settings = load_settings(&state).await;
    loop_runner::spawn_for_app(app, trimmed.to_string(), mode, speed, settings).await
}

#[tauri::command]
pub async fn handsfree_steer(
    window: tauri::WebviewWindow,
    app: AppHandle,
    mgr: State<'_, HandsFreeManager>,
    instruction: String,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    if let Some(st) = mgr.push_steer(instruction) {
        emit_state(&app, &st);
        Ok(st)
    } else {
        Ok(mgr.snapshot())
    }
}

#[tauri::command]
pub async fn handsfree_pause(
    window: tauri::WebviewWindow,
    app: AppHandle,
    mgr: State<'_, HandsFreeManager>,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    if let Some(st) = mgr.request_pause(None) {
        emit_state(&app, &st);
        Ok(st)
    } else {
        Ok(mgr.snapshot())
    }
}

#[tauri::command]
pub async fn handsfree_resume(
    window: tauri::WebviewWindow,
    app: AppHandle,
    mgr: State<'_, HandsFreeManager>,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    if let Some(st) = mgr.resume() {
        emit_state(&app, &st);
        Ok(st)
    } else {
        Ok(mgr.snapshot())
    }
}

#[tauri::command]
pub async fn handsfree_next_guide(
    window: tauri::WebviewWindow,
    mgr: State<'_, HandsFreeManager>,
) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    mgr.next_guide_step();
    Ok(())
}

#[tauri::command]
pub async fn handsfree_stop(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    super::stop_now(&app);
    crate::computer_cmd::release_all(&app);
    Ok(app.state::<HandsFreeManager>().snapshot())
}

#[tauri::command]
pub async fn handsfree_confirm_action(
    window: tauri::WebviewWindow,
    app: AppHandle,
    mgr: State<'_, HandsFreeManager>,
    id: String,
    decision: ConfirmDecision,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    if let Some(st) = mgr.resolve_confirm(&id, decision) {
        if decision == ConfirmDecision::Stop {
            crate::overlay::hide_handsfree(&app);
            crate::computer_cmd::release_all(&app);
        }
        emit_state(&app, &st);
        Ok(st)
    } else {
        Ok(mgr.snapshot())
    }
}

#[tauri::command]
pub async fn handsfree_open_main(
    window: tauri::WebviewWindow,
    app: AppHandle,
    target: Option<String>,
) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    if let Some(main) = app.get_webview_window(crate::MAIN_WINDOW) {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
    let _ = app.emit_to(
        crate::MAIN_WINDOW,
        HANDSFREE_OPEN_MAIN_EVENT,
        target.unwrap_or_else(|| "models".into()),
    );
    Ok(())
}

#[tauri::command]
pub async fn handsfree_list_vision_models(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<HandsFreeVisionModelDto>> {
    check_pill_or_main(window.label())?;
    let rows = state.store.list_models().await?;
    let rt = state.runtime.status();
    let loaded_path = matches!(rt.state, crate::dto::RuntimeStateDto::Ready)
        .then_some(rt.model_path)
        .flatten();
    let catalog = crate::hub::current_catalog_in_store(&state.store).await;
    let mut out = Vec::new();
    for row in rows {
        let rec = crate::hub::Installed::from_record(&row);
        let has_vision = crate::models_cmd::load_plan_has_mmproj(&state, &row.path).await;
        if !has_vision {
            continue;
        }
        let name = crate::hub::catalog_name_of(&catalog, &rec)
            .map(str::to_string)
            .unwrap_or_else(|| row.file_name.clone());
        let loaded = loaded_path.as_deref() == Some(row.path.as_str());
        out.push(HandsFreeVisionModelDto {
            path: row.path,
            name,
            size_bytes: row.size_bytes,
            loaded,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn handsfree_load_vision_model(
    window: tauri::WebviewWindow,
    app: AppHandle,
    path: String,
) -> AppResult<HandsFreeStatusDto> {
    check_pill_or_main(window.label())?;
    crate::models_cmd::load_local_model_for_connect(&app, path).await?;
    let (model_name, supports_vision) = hf_window::current_vision_readiness(&app);
    let mgr = app.state::<HandsFreeManager>();
    let status = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.status.model_name = model_name;
        g.status.supports_vision = supports_vision;
        g.status.error = None;
        g.status.error_code = None;
        g.status.clone()
    };
    emit_state(&app, &status);
    Ok(status)
}

fn voice_owner(label: &str) -> &'static str {
    if label == HANDSFREE_WINDOW {
        HANDSFREE_WINDOW
    } else {
        crate::MAIN_WINDOW
    }
}

#[tauri::command]
pub async fn handsfree_voice_start(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<crate::dictate::engine::DictateEngine>>,
    live: State<'_, crate::dictate::live::LiveSessions>,
    id: String,
) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    if !crate::dictate::transcribe::valid_request_id(&id) {
        return Err(crate::dictate::transcribe::bad_header("request id"));
    }
    let model = match crate::dictate::models::installed(&state.store).await? {
        Some(m) => m,
        None => return Err(crate::dictate::errors::no_model()),
    };
    live.start_for_window(
        &app,
        voice_owner(window.label()),
        &engine,
        &model.files(),
        id,
    )
    .await
}

#[tauri::command]
pub async fn handsfree_voice_append(
    window: tauri::WebviewWindow,
    live: State<'_, crate::dictate::live::LiveSessions>,
    id: String,
    pcm: Vec<u8>,
) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    if !crate::dictate::transcribe::valid_request_id(&id) {
        return Err(crate::dictate::transcribe::bad_header("request id"));
    }
    live.append_for_window(voice_owner(window.label()), &id, &pcm)
}

#[tauri::command]
pub async fn handsfree_voice_commit(
    window: tauri::WebviewWindow,
    live: State<'_, crate::dictate::live::LiveSessions>,
    id: String,
) -> AppResult<String> {
    check_pill_or_main(window.label())?;
    if !crate::dictate::transcribe::valid_request_id(&id) {
        return Err(crate::dictate::transcribe::bad_header("request id"));
    }
    live.commit_for_window(voice_owner(window.label()), &id)
        .await
}

#[tauri::command]
pub async fn handsfree_voice_cancel(
    window: tauri::WebviewWindow,
    live: State<'_, crate::dictate::live::LiveSessions>,
    id: String,
) -> AppResult<()> {
    check_pill_or_main(window.label())?;
    if !crate::dictate::transcribe::valid_request_id(&id) {
        return Err(crate::dictate::transcribe::bad_header("request id"));
    }
    live.cancel_for_window(voice_owner(window.label()), &id)
}

#[tauri::command]
pub async fn handsfree_settings(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<HandsFreeSettingsDto> {
    crate::commands::only_main_window(window.label())?;
    Ok(load_settings(&state).await)
}

#[tauri::command]
pub async fn handsfree_set_settings(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    mgr: State<'_, HandsFreeManager>,
    settings: HandsFreeSettingsDto,
) -> AppResult<HandsFreeSettingsDto> {
    crate::commands::only_main_window(window.label())?;
    let mut sanitized = settings;
    sanitized.custom_instructions = sanitized
        .custom_instructions
        .trim()
        .chars()
        .take(400)
        .collect();
    // Shortcut is managed strictly through handsfree_set_hotkey.
    sanitized.shortcut = state
        .store
        .get_setting::<String>(HANDSFREE_HOTKEY_SETTING)
        .await
        .ok()
        .flatten()
        .filter(|s| !s.trim().is_empty());
    state
        .store
        .set_setting(HANDSFREE_SETTINGS_SETTING, &sanitized)
        .await?;
    let snapshot = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.status.speak_status = sanitized.speak_status;
        if !matches!(
            g.status.phase,
            super::HandsFreePhase::Thinking
                | super::HandsFreePhase::Acting
                | super::HandsFreePhase::Guiding
                | super::HandsFreePhase::Confirming
                | super::HandsFreePhase::Paused
        ) {
            g.status.mode = sanitized.default_mode;
            g.status.speed = sanitized.speed;
        }
        g.status.clone()
    };
    emit_state(&app, &snapshot);
    Ok(sanitized)
}

#[tauri::command]
pub async fn handsfree_set_hotkey(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: State<'_, Hotkey>,
    combo: Option<String>,
) -> AppResult<HandsFreeSettingsDto> {
    crate::commands::only_main_window(window.label())?;
    crate::hotkey::set_handsfree_hotkey(&app, &state, &hotkey, combo).await?;
    Ok(load_settings(&state).await)
}
