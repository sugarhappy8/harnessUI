//! Commands for the local runtime: backends, loading a model, model options,
//! settings, diagnostics.

use std::path::PathBuf;
use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tokio_util::sync::CancellationToken;

use crate::dto::{
    BackendDto, DiagnosticsReportDto, LocalModelSettings, ModelBusy, ModelOptionDto,
    RuntimeStatusDto,
};
use crate::error::{AppError, AppResult};
use crate::load_settings::{self as load, ModelLoadInfo, ModelLoadSettings, Plan};
use crate::settings;
use crate::state::{AppState, BusyKind};

#[tauri::command]
pub async fn runtime_status(state: State<'_, AppState>) -> AppResult<RuntimeStatusDto> {
    Ok(state.runtime.status())
}

#[tauri::command]
pub async fn list_backends(
    state: State<'_, AppState>,
    reprobe: bool,
) -> AppResult<Vec<BackendDto>> {
    Ok(state.runtime.backend_dtos(reprobe).await)
}

/// A local model file the user picked: a `.gguf` file.
fn gguf_path(path: &str) -> AppResult<PathBuf> {
    let model = PathBuf::from(path);
    if model
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
        != Some("gguf")
    {
        return Err(AppError::bad_request("Pick a .gguf model file."));
    }
    Ok(model)
}

/// A context size a command was given: one of [`load::CTX_RANGE`] (`-c 0` would mean the
/// trained length, which can be far more than this computer has).
fn check_ctx(ctx: u32) -> AppResult<()> {
    if load::CTX_RANGE.contains(&ctx) {
        Ok(())
    } else {
        Err(AppError::bad_request(
            "The context size must be between 512 and 1,048,576 tokens.",
        ))
    }
}

/// A model file that must be there (the settings panel's commands).
fn existing_model(path: &str) -> AppResult<PathBuf> {
    let model = gguf_path(path)?;
    if !model.is_file() {
        return Err(AppError::new(
            "model_missing",
            "The model file could not be found.",
            "Pick the file again; it may have been moved or deleted.",
            path.to_string(),
        ));
    }
    Ok(model)
}

/// Starts the load of `plan` and, once the model is ready, records whether it can think
/// and starts the speed check.
///
/// 0.0.7 (P2): an image file the plan found next to the model is recorded on its Installed
/// row first, and the load is told when the plan left out one that could not be read before,
/// so the header says why the model cannot see images (`hub::image_file`).
async fn run_load(state: &AppState, model: PathBuf, plan: &Plan) -> AppResult<()> {
    let image_file_left_out = crate::hub::image_file::prepare_for_load(
        &state.store,
        &model.display().to_string(),
        plan.resolved.mmproj.as_deref(),
    )
    .await;
    state
        .runtime
        .clone()
        .load(
            model,
            plan.resolved.clone(),
            plan.footprint(),
            image_file_left_out,
        )
        .await?;
    state.runtime.set_thinking(plan.thinking());
    // Settings saved while the model loaded could not mark it then (only a ready model is
    // compared): compare what this load used with the settings as saved now.
    if plan.saved {
        refresh_settings_changed(state).await;
    }
    let checker = state.runtime.clone();
    tauri::async_runtime::spawn(async move { checker.speed_check().await });
    Ok(())
}

/// 0.0.7 (P6b review m6): runs `change` (the D3 step that may stop a reply, a model check or
/// another app's request) only once `check` (the backend the load would start on can run on
/// this computer) passed. A refused check stops nothing and leaves the loaded model running.
async fn after_backend_check<T>(
    check: impl std::future::Future<Output = AppResult<()>>,
    change: impl std::future::Future<Output = AppResult<T>>,
) -> AppResult<T> {
    check.await?;
    change.await
}

/// After any settings change: whether the loaded model runs with older settings than the
/// saved ones ("Settings changed. Restart the model to use them.").
async fn refresh_settings_changed(state: &AppState) {
    let Some(path) = state.runtime.status().model_path else {
        return;
    };
    let Some(loaded) = state.runtime.loaded_choices(&path) else {
        return;
    };
    let now = load::plan(state, &path, None).await;
    state
        .runtime
        .set_settings_changed(!loaded.same_launch(&now.resolved));
}

/// Loads a local model. `settings` absent (0.0.5) means the model's own saved settings
/// (the resolver: its overrides, the defaults for all models, the projector, the trained
/// length, Automatic); the 0.0.4 shape `{ctx, backend, device}` still works and is used as
/// given. Picking the loaded model again with the same choices is a no-op; picking the
/// model being loaded with the same choices joins that load. `when_idle` (D3): `true`
/// waits until nothing uses the model (cancellable, ending with `load_replaced`); absent
/// or `false` loads now and stops the reply or model check that uses the model first.
#[tauri::command]
pub async fn load_local_model(
    state: State<'_, AppState>,
    path: String,
    settings: Option<LocalModelSettings>,
    when_idle: Option<bool>,
) -> AppResult<()> {
    load_local_model_inner(&state, path, settings, when_idle).await
}

/// Internal entry point shared by `load_local_model` and scheduled task runs (0.7.0 C14).
pub(crate) async fn load_local_model_inner(
    state: &AppState,
    path: String,
    settings: Option<LocalModelSettings>,
    when_idle: Option<bool>,
) -> AppResult<()> {
    let model = gguf_path(&path)?;
    if let Some(s) = &settings {
        check_ctx(s.ctx)?;
    }
    settings::remember_local_model(state, &path).await;
    // What no engine opens as a chat (a speech or picture model, an early layout) is refused
    // from the file's first bytes, as if the engine knew every kind, before the plan reads
    // the file at length: a speech model's header can run to tens of megabytes.
    if let Some(refusal) = unknown_kind_refusal(&model, None, true).await {
        state.runtime.cancel_waiting();
        return Err(refusal);
    }
    let plan = load::plan(state, &path, settings.clone()).await;
    // A newer load cancels a change that waits, even when nothing needs to change.
    if state
        .runtime
        .loaded_choices(&path)
        .is_some_and(|loaded| loaded.same_launch(&plan.resolved))
    {
        state.runtime.cancel_waiting();
        return Ok(());
    }
    if let Some(result) = state.runtime.join_load(&model, &plan.resolved).await {
        state.runtime.cancel_waiting();
        return result;
    }
    // What this version's runner cannot open (a kind it does not know, a speech or picture
    // model, an early layout: what the model list dims) is refused before anything is stopped:
    // the model that works stays loaded, and the words say what is true (not "download it
    // again"). The file's first bytes are read here, when it is opened, and remembered.
    if let Some(refusal) =
        unknown_kind_refusal(&model, plan.machine.backend, crate::hub::dev_engine()).await
    {
        state.runtime.cancel_waiting();
        return Err(refusal);
    }
    let waited = after_backend_check(
        state.runtime.check_backend(&plan.resolved),
        state
            .runtime
            .before_change(&state.model_busy, when_idle.unwrap_or(false)),
    )
    .await?;
    // After a wait the settings may have changed meanwhile: use them as they are now.
    let plan = if waited {
        load::plan(state, &path, settings).await
    } else {
        plan
    };
    run_load(state, model, &plan).await
}

/// Why a model file must not be loaded because of what its own first bytes say it is, or
/// `None`: the same judge as the chat's model list, the Installed row and the click on
/// Download (`hub::file_check`), so what they dim is what this refuses, before anything is
/// stopped. A kind the list of the pinned build does not have ends in "unknown model
/// architecture" after the loaded model was stopped, so it is refused first, in the words of
/// that failure ([`runtime::LoadFailure::UnknownArchitecture`]); a speech or picture model
/// (the runner opens some speech kinds, and the chat then fails on its first message) and a
/// file in an early layout get the page's words for them, whatever the engine. Left to the
/// load itself: a file whose first bytes cannot be read or name no kind, and for a kind the
/// list lacks, a development engine (`dev_engine`: it may know more) and a load that starts on
/// the ROCm download (`backend`, the plan's: its build is newer than the list's), by the rule
/// the list and the rows keep too ([`crate::hub::file_check::newer_kinds_may_open`]). The first bytes
/// are read on a blocking thread, as the model list reads them (once in a session: the second
/// check of a load finds them remembered).
async fn unknown_kind_refusal(
    model: &std::path::Path,
    backend: Option<runtime::BackendKind>,
    dev_engine: bool,
) -> Option<AppError> {
    use crate::hub::file_check::{FileCheck, newer_kinds_may_open};
    let kind = crate::hub::file_check::local_kind_off_thread(model.to_path_buf()).await?;
    Some(
        match kind.check(newer_kinds_may_open(dev_engine, backend))? {
            FileCheck::Opens => return None,
            FileCheck::Speech => crate::studio::errors::speech_model(),
            FileCheck::Voice => crate::studio::errors::voice_model(),
            FileCheck::Picture => crate::studio::errors::picture_model(),
            FileCheck::Layout => crate::hub::early_layout_refusal(),
            FileCheck::UnknownKind => {
                let failure = runtime::LoadFailure::UnknownArchitecture;
                AppError::new(
                    "load_failed",
                    failure.user_message(),
                    failure.next_step(),
                    format!("unknown model architecture: {}", kind.name),
                )
            }
        },
    )
}

/// Unloads the model ("Unload to free memory"), and remembers it in `unloaded_path` for
/// "Unloaded to free memory · Load". `when_idle` (D3) as for `load_local_model`.
#[tauri::command]
pub async fn unload_model(state: State<'_, AppState>, when_idle: Option<bool>) -> AppResult<()> {
    state
        .runtime
        .before_change(&state.model_busy, when_idle.unwrap_or(false))
        .await?;
    state.runtime.unload_by_user().await;
    Ok(())
}

// ---- 0.0.5 per-model load settings and reload (WP1b) --------------------------------

/// Everything the settings panel shows about one model file. With `overrides` (the
/// panel's unsaved choices, checked like `set_model_load_settings` checks them), the facts
/// are worked out as if they were saved, so the fit marks follow the draft; nothing is
/// saved and nothing restarts. Without them, the model's saved settings.
#[tauri::command]
pub async fn model_load_info(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    path: String,
    overrides: Option<ModelLoadSettings>,
) -> AppResult<ModelLoadInfo> {
    crate::commands::only_main_window(window.label())?;
    let model = existing_model(&path)?;
    match overrides {
        None => {
            // The panel opened (item 6, I6-14): a measurement that failed or took too
            // long for this file may be tried once more.
            state.offload.forget_failures(&model);
            info_for(&state, &path).await
        }
        Some(draft) => {
            let plan = load::plan_draft(&state, &path, draft).await;
            let facts = plan_facts(&plan, &path)?;
            let saved = saved_overrides(&state, facts).await;
            load::validate_change(&plan.overrides, &saved, facts, &plan.machine)
                .map_err(AppError::bad_request)?;
            Ok(info_from(&state, &path, &plan, facts).await)
        }
    }
}

/// "Where the model goes" with llama.cpp's own figures for the unsaved choices `overrides`
/// (0.0.6 item 6, 4.2 step 6; asked while Fine control is open): the model file must be
/// there, the choices are checked as `set_model_load_settings` checks them, nothing is
/// saved and nothing loads. One measurement runs at a time (a newer request cancels the
/// older one; the same choices join the run going), results are cached, and a failure
/// gives the instant estimate with the reason. The answer's `key` is the draft's, as in
/// `model_load_info`'s picture.
#[tauri::command]
pub async fn offload_measure(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    path: String,
    overrides: ModelLoadSettings,
) -> AppResult<crate::offload::OffloadPreview> {
    crate::commands::only_main_window(window.label())?;
    existing_model(&path)?;
    let plan = load::plan_draft(&state, &path, overrides).await;
    let facts = plan_facts(&plan, &path)?;
    let saved = saved_overrides(&state, facts).await;
    load::validate_change(&plan.overrides, &saved, facts, &plan.machine)
        .map_err(AppError::bad_request)?;
    let found = state.runtime.backends(false).await;
    Ok(crate::offload::measured(&state.offload, &path, &plan, facts, &found).await)
}

/// The choices saved for the model file of `facts`, which a draft is compared with.
async fn saved_overrides(state: &AppState, facts: &load::ModelFacts) -> ModelLoadSettings {
    load::read_overrides(&state.store, &facts.file_name, facts.size_bytes).await
}

/// The model file's facts in `plan`, or "could not be found".
fn plan_facts<'a>(plan: &'a Plan, path: &str) -> AppResult<&'a load::ModelFacts> {
    plan.facts.as_ref().ok_or_else(|| {
        AppError::new(
            "model_missing",
            "The model file could not be found.",
            "Pick the file again; it may have been moved or deleted.",
            path.to_string(),
        )
    })
}

/// The panel's facts for `path` as saved now.
async fn info_for(state: &AppState, path: &str) -> AppResult<ModelLoadInfo> {
    let plan = load::plan(state, path, None).await;
    let facts = plan_facts(&plan, path)?;
    Ok(info_from(state, path, &plan, facts).await)
}

async fn info_from(
    state: &AppState,
    path: &str,
    plan: &Plan,
    facts: &load::ModelFacts,
) -> ModelLoadInfo {
    let loaded = state.runtime.loaded_choices(path);
    let mut info = load::build_info(
        path,
        facts,
        plan.overrides.clone(),
        plan.defaults.clone(),
        plan.resolved.clone(),
        &plan.machine,
        loaded.as_ref(),
    );
    let newer = crate::hub::file_check::newer_kinds_may_open(
        crate::hub::dev_engine(),
        plan.machine.backend,
    );
    let kind = file_kind(std::path::Path::new(path), newer);
    info.architecture = kind.architecture;
    info.architecture_supported = kind.supported;
    info.cant_open_why = kind.why;
    // [0.6.0 C17] Recommended temperature (maker from catalog, else model default while loaded)
    // and in-effect temperature (Model check profile, else model default while loaded).
    let model_default = state.runtime.loaded_default_temperature(path);
    let maker = maker_temperature(state, path).await;
    let profile_temp = profile_temperature(state, path, plan).await;
    info.recommended = load::recommended_temp(maker, model_default);
    info.in_effect = load::in_effect_temp(profile_temp, model_default);
    // [0.6.0 D1.4b–D1.4c & D5.2a] Installed row id, speed-up file offer/state, and measured speed.
    let catalog = crate::hub::current_catalog_in_store(&state.store).await;
    let speedup = crate::hub::speedup_file::choice_for(&state.store, &catalog, path).await;
    if let Ok(Some(row)) = state.store.model_by_path(path).await {
        info.model_id = Some(row.id.0);
    }
    info.speedup_offer = speedup.offer;
    info.speedup_path = speedup.path.clone();
    info.speedup_bytes = speedup.bytes;
    info.speedup_unreadable = speedup.unreadable;
    let probed = state.runtime.probed_backends();
    info.measured_speed = crate::model_speed::read_for_model(
        &state.store,
        &facts.file_name,
        facts.size_bytes,
        &plan.defaults,
        probed.as_deref(),
        speedup.path.is_some(),
    )
    .await;
    info
}

/// [0.6.0 D1.4b] Called when a speed-up file finishes downloading for `model_path`: if that
/// model is currently loaded with Faster replies enabled, reloads it cleanly through
/// `before_change` (`when_idle: true`) so any running reply finishes first.
pub(crate) fn reload_after_speedup_download(app: AppHandle, model_path: String) {
    tauri::async_runtime::spawn(async move {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let status = state.runtime.status();
        let is_loaded = matches!(status.state, crate::dto::RuntimeStateDto::Ready)
            && status
                .model_path
                .as_deref()
                .is_some_and(|p| crate::model_options::same_file(p, &model_path));
        if !is_loaded {
            return;
        }
        let active_path = status.model_path.unwrap_or(model_path);
        let plan = load::plan(&state, &active_path, None).await;
        if !matches!(plan.resolved.speculation, runtime::Speculation::Mtp { .. }) {
            return;
        }
        if state
            .runtime
            .loaded_choices(&active_path)
            .is_some_and(|loaded| loaded.same_launch(&plan.resolved))
        {
            return;
        }
        let Ok(waited) = after_backend_check(
            state.runtime.check_backend(&plan.resolved),
            state.runtime.before_change(&state.model_busy, true),
        )
        .await
        else {
            return;
        };
        let plan = if waited {
            load::plan(&state, &active_path, None).await
        } else {
            plan
        };
        let _ = run_load(&state, PathBuf::from(&active_path), &plan).await;
    });
}

async fn maker_temperature(state: &AppState, path: &str) -> Option<f32> {
    let rows = state.store.list_models().await.ok()?;
    let target = std::fs::canonicalize(path).ok();
    let row = rows.iter().find(|r| {
        r.path == path
            || target
                .as_ref()
                .is_some_and(|t| std::fs::canonicalize(&r.path).ok().as_ref() == Some(t))
    })?;
    let catalog = crate::hub::current_catalog_in_store(&state.store).await;
    let rec = crate::hub::Installed::from_record(row);
    crate::hub::catalog_temperature_of(&catalog, &rec)
}

async fn profile_temperature(state: &AppState, path: &str, plan: &Plan) -> Option<f32> {
    let model_ref = format!("local:{path}");
    if let Some(profile) = crate::evals::profile::for_model(state, &model_ref).await {
        return profile.defaults.and_then(|d| d.temperature);
    }
    let backend = plan.machine.backend?.as_str();
    let id = crate::evals::profile::local_identity(std::path::Path::new(path), backend)?;
    crate::evals::profile::load(&state.store, &id)
        .await
        .and_then(|p| p.defaults)
        .and_then(|d| d.temperature)
}

/// What the file's own header says about whether this version's runner can open it, for the
/// settings panel (which gives no memory verdict for a file that cannot open).
#[derive(Debug, PartialEq, Eq)]
struct FileKind {
    architecture: Option<String>,
    /// `Some(false)`: it cannot; `None`: not read, or an engine that may know more.
    supported: Option<bool>,
    why: Option<models::arch::Why>,
}

/// [`FileKind`] of the file at `path`, judged as the Installed row and the load judge it:
/// `newer_kinds` is [`crate::hub::file_check::newer_kinds_may_open`] for the load's backend.
fn file_kind(path: &std::path::Path, newer_kinds: bool) -> FileKind {
    let Ok(header) = models::read_file(path) else {
        return FileKind {
            architecture: None,
            supported: None,
            why: None,
        };
    };
    let summary = models::summary::ModelSummary::from_header(&header);
    let kind = header
        .architecture()
        .map(str::trim)
        .filter(|k| !k.is_empty());
    let judged =
        models::arch::page_architecture(kind, None, None).with_layout(summary.older_layout);
    // A development engine or the ROCm build may open a kind the list lacks; neither opens a
    // speech or picture model as a chat, nor an early layout.
    let supported = if newer_kinds && judged.why.is_none() {
        None
    } else {
        judged.supported
    };
    FileKind {
        architecture: judged.name,
        supported,
        why: judged.why,
    }
}

/// Saves one model's overrides (validated against the fixed lists, the trained length and
/// this computer's graphics cards) and returns the model's info with them. All "Same as
/// default" deletes the saved overrides. Nothing restarts: a loaded model shows
/// "Settings changed" until Apply and restart.
#[tauri::command]
pub async fn set_model_load_settings(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    path: String,
    overrides: ModelLoadSettings,
) -> AppResult<ModelLoadInfo> {
    crate::commands::only_main_window(window.label())?;
    existing_model(&path)?;
    let plan = load::plan(&state, &path, None).await;
    let Some(facts) = plan.facts.as_ref() else {
        return Err(AppError::not_found("model file"));
    };
    // The device list is the backend's, which these overrides do not change.
    load::validate_change(&overrides, &plan.overrides, facts, &plan.machine)
        .map_err(AppError::bad_request)?;
    load::save_overrides(&state.store, &facts.file_name, facts.size_bytes, &overrides).await?;
    refresh_settings_changed(&state).await;
    info_for(&state, &path).await
}

/// "Reset to defaults": deletes the model's overrides and returns its info.
#[tauri::command]
pub async fn reset_model_load_settings(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    path: String,
) -> AppResult<ModelLoadInfo> {
    crate::commands::only_main_window(window.label())?;
    let model = existing_model(&path)?;
    if let Some((name, size)) = load::file_identity(&model) {
        load::save_overrides(&state.store, &name, size, &ModelLoadSettings::default()).await?;
    }
    refresh_settings_changed(&state).await;
    info_for(&state, &path).await
}

/// Restarts the loaded model with its current resolved settings (Reload, Apply and
/// restart); also the model whose load failed. `force`: restart even when the loaded copy
/// already uses the current settings (Reload; it also retries the chosen backend after a
/// step-down); without it, nothing happens when nothing changed. `when_idle`: wait until
/// nothing uses the model (the busy counter is zero), with `reload_waiting` set on the
/// status, cancellable with `cancel_pending_reload`; without it, restart now: the reply or
/// model check that uses the model is stopped first (D3 "Stop and restart").
///
/// The same `when_idle` rules apply to `load_local_model` and `unload_model`. At most one
/// change waits at a time: a newer load, unload or reload (waiting or not) cancels the one
/// that waits. The call returns when the change is over; a wait that was cancelled ends
/// with the error code `load_replaced` (the UI shows nothing for it) and changes nothing.
#[tauri::command]
pub async fn reload_local_model(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    force: bool,
    when_idle: bool,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    let Some(path) = state.runtime.status().model_path else {
        return Err(AppError::new(
            "model_not_loaded",
            "No model is loaded.",
            "Pick a model from the list at the top of a chat.",
            String::new(),
        ));
    };
    let model = PathBuf::from(&path);
    let plan = load::plan(&state, &path, None).await;
    if !force
        && state
            .runtime
            .loaded_choices(&path)
            .is_some_and(|loaded| loaded.same_launch(&plan.resolved))
    {
        state.runtime.cancel_waiting();
        return Ok(());
    }
    let waited = after_backend_check(
        state.runtime.check_backend(&plan.resolved),
        state.runtime.before_change(&state.model_busy, when_idle),
    )
    .await?;
    let plan = if waited {
        load::plan(&state, &path, None).await
    } else {
        plan
    };
    run_load(&state, model, &plan).await
}

/// Cancels the change that waits for the model to be free ("Restarts when the reply ends
/// · Cancel"): a reload, a load of another model or an unload called with `when_idle`. The
/// waiting call then ends with `load_replaced`. Nothing waiting is not an error.
#[tauri::command]
pub async fn cancel_pending_reload(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    state.runtime.cancel_waiting();
    Ok(())
}

/// What is using the model now, for the question of D3.
#[tauri::command]
pub async fn model_busy(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<ModelBusy> {
    crate::commands::only_main_window(window.label())?;
    Ok(state.model_busy.snapshot())
}

/// The defaults for all models, with Automatic for a fresh install and the 0.0.4 default
/// (D2), and the one-time upgrade note on the first start after the update.
#[tauri::command]
pub async fn get_local_model_settings(state: State<'_, AppState>) -> AppResult<LocalModelSettings> {
    Ok(load::settings_page_defaults(&state.store).await)
}

/// Validates `LocalModelSettings::unload_after_minutes` before saving (0.6.5 D3.2).
pub(crate) fn check_unload_after_minutes(minutes: u32) -> AppResult<()> {
    if crate::idle::is_valid_idle_minutes(minutes) {
        Ok(())
    } else {
        Err(AppError::bad_request(crate::idle::INVALID_IDLE_MINUTES_MSG))
    }
}

#[tauri::command]
pub async fn set_local_model_settings(
    state: State<'_, AppState>,
    mut settings: LocalModelSettings,
) -> AppResult<()> {
    settings.mmproj = None;
    // A response-only field (the one-time upgrade note); never stored.
    settings.upgrade_note = None;
    check_ctx(settings.ctx)?;
    check_unload_after_minutes(settings.unload_after_minutes)?;
    state
        .store
        .set_setting(settings::LOCAL_MODEL, &settings)
        .await?;
    state
        .runtime
        .set_idle_minutes(settings.unload_after_minutes);
    refresh_settings_changed(&state).await;
    Ok(())
}

/// [0.6.5 D3.2] Resets the idle-unload countdown while Talk or Model settings is open.
#[tauri::command]
pub async fn keep_chat_model_awake(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    state.runtime.keep_awake();
    Ok(())
}

/// Model picker entries (0.0.6 item 8; 0.6.0 B11; see `model_options`): the local files used
/// recently, then cached endpoint models, then every other installed model by name. The
/// picker shows the local ones as "On this computer" and endpoint models under "On your network"
/// or "Online models (need the internet)". Each file is listed once, with a folder hint when two
/// files share a name, and the model loaded now under the spelling it was loaded with.
/// `chat_model` is the model reference of the chat that asks (none for the Welcome card or a new
/// chat): its own model file is listed the way it names it (a link, a mapped drive), and no other
/// chat sees that spelling. Makes no network request.
#[tauri::command]
pub async fn list_model_options(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    chat_model: Option<String>,
) -> AppResult<Vec<crate::model_options::ModelOptionEntry>> {
    let status = state.runtime.status();
    let loaded = matches!(
        status.state,
        crate::dto::RuntimeStateDto::Ready | crate::dto::RuntimeStateDto::Starting
    )
    .then_some(status.model_path)
    .flatten();
    let chat = chat_model.as_deref().and_then(|r| r.strip_prefix("local:"));
    // A kind the pinned list lacks: judged as a load would judge it (Task RW2).
    let probed = state.runtime.probed_backends();
    let newer = crate::hub::newer_kinds_for_lists(&state.store, probed.as_deref()).await;
    let mut local = local_model_options(&state.store, loaded.as_deref(), chat, newer).await?;
    // 0.4.0: a file that is exactly a catalog model carries the catalog's name. The in-memory
    // catalog only; nothing is fetched.
    let rows = state.store.list_models().await?;
    let catalog = crate::hub::current_catalog(&app).await;
    crate::model_options::apply_catalog_names(&mut local, &rows, &catalog);
    crate::model_options::apply_model_facts(&mut local, &rows);
    // [0.6.0 D5.2a] Attach measured speeds per engine for each local model (offline, no probe).
    let defaults = load::read_defaults(&state.store).await.settings;
    for entry in &mut local {
        let Some(path) = entry.option.reference.strip_prefix("local:") else {
            continue;
        };
        let Some((file_name, size_bytes)) = load::file_identity(std::path::Path::new(path)) else {
            continue;
        };
        let speedup = crate::hub::speedup_file::choice_for(&state.store, &catalog, path).await;
        entry.measured_speed = crate::model_speed::read_for_model(
            &state.store,
            &file_name,
            size_bytes,
            &defaults,
            probed.as_deref(),
            speedup.path.is_some(),
        )
        .await;
    }
    let mut endpoints = Vec::new();
    // [0.6.0 CN1.8b] Paired computers come from live Connect link status, not cached lists.
    if let Some(connect) = app.try_state::<std::sync::Arc<crate::connect::ConnectState>>() {
        endpoints.extend(connect.model_options());
    }
    for p in state.store.list_providers().await? {
        if p.kind == crate::connect::provider::COMPUTER_PROVIDER_KIND {
            continue;
        }
        let place = crate::model_options::place_word(&p.base_url);
        let cached: Vec<ModelOptionDto> = state
            .store
            .get_setting(&settings::provider_models_key(p.id))
            .await?
            .unwrap_or_default();
        endpoints.extend(cached.into_iter().map(|opt| {
            let mut entry = crate::model_options::ModelOptionEntry::plain(opt);
            entry.place = Some(place);
            entry
        }));
    }
    Ok(crate::model_options::arrange(local, endpoints))
}

/// [0.6.5 C5.2/C3.3a] All model references currently listed by the app (local, paired
/// computers, and cached endpoint models), without making any network request.
pub(crate) async fn listed_model_refs(
    state: &AppState,
    connect: Option<&std::sync::Arc<crate::connect::ConnectState>>,
) -> AppResult<std::collections::HashSet<String>> {
    let mut refs = std::collections::HashSet::new();
    let status = state.runtime.status();
    let loaded = matches!(
        status.state,
        crate::dto::RuntimeStateDto::Ready | crate::dto::RuntimeStateDto::Starting
    )
    .then_some(status.model_path)
    .flatten();
    let probed = state.runtime.probed_backends();
    let newer = crate::hub::newer_kinds_for_lists(&state.store, probed.as_deref()).await;
    let local =
        crate::model_options::local_options(&state.store, loaded.as_deref(), None, newer).await?;
    for entry in local {
        refs.insert(entry.option.reference);
    }
    if let Some(conn) = connect {
        for entry in conn.model_options() {
            refs.insert(entry.option.reference);
        }
    }
    for p in state.store.list_providers().await? {
        if p.kind == crate::connect::provider::COMPUTER_PROVIDER_KIND {
            continue;
        }
        let cached: Vec<ModelOptionDto> = state
            .store
            .get_setting(&settings::provider_models_key(p.id))
            .await?
            .unwrap_or_default();
        for opt in cached {
            refs.insert(opt.reference);
        }
    }
    Ok(refs)
}

/// Verifies that `path` names an existing `.gguf` file registered in `store.list_models()`, and
/// returns the path that row has, so symlink/relative tricks cannot load arbitrary files. The
/// row's own spelling is what the chats, Installed and the model's own settings know the file
/// by: the canonical one is another on Windows (`\\?\`) and for a link.
pub(crate) async fn registered_model_path(store: &store::Store, path: &str) -> AppResult<PathBuf> {
    let model = existing_model(path)?;
    let target = std::fs::canonicalize(&model).map_err(|e| {
        AppError::new(
            "model_missing",
            "The model file could not be found.",
            "Pick the file again; it may have been moved or deleted.",
            e.to_string(),
        )
    })?;
    let rows = store.list_models().await?;
    rows.iter()
        .find(|row| row.path == path)
        .or_else(|| {
            rows.iter()
                .find(|row| std::fs::canonicalize(&row.path).ok().as_ref() == Some(&target))
        })
        .map(|row| PathBuf::from(&row.path))
        .ok_or_else(|| AppError::bad_request("That model is not in your installed models."))
}

/// The rows of `rows` whose file cannot open as a chat, by path: judged as Models → Installed
/// and the load judge them. For the models a paired computer may ask for.
pub(crate) async fn models_that_cannot_open(
    rows: &[store::ModelRecord],
    newer_kinds: bool,
) -> std::collections::HashSet<String> {
    let paths = rows.iter().map(|m| m.path.clone()).collect();
    let kinds = crate::hub::file_check::local_kinds(paths, crate::hub::file_check::LIST_WAIT).await;
    rows.iter()
        .filter(|m| {
            let saved = m.gguf_summary.get("architecture").and_then(|a| a.as_str());
            let (supported, why) =
                crate::hub::installed_verdict(saved, kinds.get(&m.path), newer_kinds);
            supported == Some(false) || why.is_some()
        })
        .map(|m| m.path.clone())
        .collect()
}

/// [0.6.0 CN1.13] Loads an installed chat model requested by a paired computer (OD-11d) or
/// Hands Free through the same path as `load_local_model` with `when_idle = true`: a file that
/// cannot open is refused before anything is stopped, and the model that is loaded with the
/// same choices already is not loaded again.
pub async fn load_local_model_for_connect(app: &tauri::AppHandle, path: String) -> AppResult<()> {
    let state = app.state::<AppState>();
    let model = registered_model_path(&state.store, &path).await?;
    let path = model.to_string_lossy().into_owned();
    load_local_model_inner(&state, path, None, Some(true)).await
}

/// Returns true when the installed local model at `path` resolves a vision projector (`mmproj`).
pub(crate) async fn load_plan_has_mmproj(state: &AppState, path: &str) -> bool {
    let plan = load::plan(state, path, None).await;
    plan.resolved.mmproj.is_some()
}

/// "On this computer" for the chat's model list (`model_options::local_options`), with each
/// file judged by its own first bytes as well (0.3.0 F7): a file opened from disk with *Open a
/// GGUF file…* is in no installed row, and a row saved before the app kept kinds has none, so
/// neither was dimmed and a pick was refused only after the click. The files are read once in
/// a session, off this thread, and the list never waits for a slow disk
/// (`hub::file_check::local_kinds`). `newer_kinds`: whether a kind the pinned list lacks may
/// open ([`crate::hub::newer_kinds_for_lists`]), as the load judges it.
async fn local_model_options(
    store: &store::Store,
    loaded: Option<&str>,
    chat: Option<&str>,
    newer_kinds: bool,
) -> Result<Vec<crate::model_options::ModelOptionEntry>, store::StoreError> {
    let mut local = crate::model_options::local_options(store, loaded, chat, newer_kinds).await?;
    let paths = local
        .iter()
        .filter_map(|e| e.option.reference.strip_prefix("local:"))
        .map(str::to_owned)
        .collect();
    let kinds = crate::hub::file_check::local_kinds(paths, crate::hub::file_check::LIST_WAIT).await;
    mark_from_files(&mut local, &kinds, newer_kinds);
    Ok(local)
}

/// Dims the entries whose file's own first bytes say the runner cannot open it (`kinds`, by
/// the path the entry names), with why when no update would change it. The file decides where
/// it could be judged; an entry whose file was not read keeps what its saved kind said.
fn mark_from_files(
    entries: &mut [crate::model_options::ModelOptionEntry],
    kinds: &std::collections::HashMap<String, crate::hub::file_check::Kind>,
    newer_kinds: bool,
) {
    for entry in entries {
        let Some(check) = entry
            .option
            .reference
            .strip_prefix("local:")
            .and_then(|path| kinds.get(path))
            .and_then(|kind| kind.check(newer_kinds))
        else {
            continue;
        };
        entry.cant_open = !check.opens();
        entry.cant_open_why = check.why();
    }
}

#[tauri::command]
pub async fn get_setting(
    state: State<'_, AppState>,
    key: String,
) -> AppResult<Option<serde_json::Value>> {
    Ok(state.store.get_setting(&key).await?)
}

/// The app's environment for a diagnostic probe: every variable except the ones that
/// steer llama.cpp or look like secrets, which never reach a child (4.1).
fn full_environment(names: impl Iterator<Item = String>) -> runtime::EnvSpec {
    // A crash never starts a debugger (item 6, I6-8); the app's own GGML_* are left out.
    let mut env = runtime::EnvSpec::minimal().set(runtime::llama::launch::NO_BACKTRACE_ENV, "1");
    for name in names {
        let upper = name.to_ascii_uppercase();
        let steers = ["LLAMA_", "GGML_", "HF_", "HUGGING"]
            .iter()
            .any(|p| upper.starts_with(p));
        let secret = ["TOKEN", "KEY", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"]
            .iter()
            .any(|p| upper.contains(p));
        if !steers && !secret {
            env = env.inherit(name);
        }
    }
    env
}

/// The keys the generic `set_setting` may write: plain UI preferences only. Anything with
/// a policy meaning has its own command (ARCHITECTURE.md 13.5); model settings (the
/// defaults for all models and each model's own) are never on it (D12).
const ALLOWED: &[&str] = &[
    "theme",
    settings::DEFAULT_SYSTEM_PROMPT,
    settings::REMOTE_CONTEXT_LENGTH,
    settings::STEPS_PER_TURN,
    // [0.0.6] Closing the note about renamed MCP servers (only ever cleared this way).
    crate::mcp_cmd::RENAMED_SERVERS,
    // [0.0.7] How many identical calls in a row end a turn (2 to 100).
    settings::SAME_CALL_LIMIT,
    // [0.4.0] System notices when something finishes (true or false).
    settings::NOTIFICATIONS,
];

#[tauri::command]
pub async fn set_setting(
    state: State<'_, AppState>,
    key: String,
    value: serde_json::Value,
) -> AppResult<()> {
    if !ALLOWED.contains(&key.as_str()) {
        return Err(AppError::bad_request(
            "That setting cannot be changed this way.",
        ));
    }
    if key == crate::mcp_cmd::RENAMED_SERVERS && value.as_array().is_none_or(|a| !a.is_empty()) {
        return Err(AppError::bad_request(
            "That setting cannot be changed this way.",
        ));
    }
    if key == settings::NOTIFICATIONS && !value.is_boolean() {
        return Err(AppError::bad_request(
            "Notifications can only be turned on or off.",
        ));
    }
    if key == settings::STEPS_PER_TURN && settings::parse_steps_per_turn(&value).is_none() {
        return Err(AppError::bad_request(
            "The step limit must be a whole number from 5 to 500.",
        ));
    }
    if key == settings::SAME_CALL_LIMIT && settings::parse_same_call_limit(&value).is_none() {
        return Err(AppError::bad_request(
            "The number of identical calls in a row must be a whole number from 2 to 100.",
        ));
    }
    if key == settings::REMOTE_CONTEXT_LENGTH && settings::parse_remote_context(&value).is_none() {
        return Err(AppError::bad_request(
            "The context size must be a whole number of tokens from 1,024 to 1,048,576.",
        ));
    }
    state.store.set_setting(&key, &value).await?;
    Ok(())
}

/// The backend check: every backend's devices, and with a model, a timed short
/// generation on each usable backend. The report is saved to the logs folder.
/// `when_idle` is the answer to the D3 question, as for a reload: the timed generation
/// replaces the loaded model, so with it the check waits until nothing uses the model
/// (a cancel of this wait ends with `load_replaced` and no report); without it,
/// what uses the model is stopped. With a model, that wait comes first, before the
/// backends are probed, and the check counts as a model check from then on. With
/// `when_idle` it waits again right before its first test load, for what began to use the
/// model while it probed (a reply, another app's request, another model check); a cancel
/// of that wait still gives the report of the devices, with nothing replaced.
#[tauri::command]
pub async fn run_diagnostics(
    app: AppHandle,
    state: State<'_, AppState>,
    model_path: Option<String>,
    when_idle: bool,
) -> AppResult<DiagnosticsReportDto> {
    use std::fmt::Write;
    // The timed generation replaces the loaded model (D3): as the user answered, the check
    // waits until nothing uses the model, or stops what does, before anything else (the
    // backends are probed first, up to 45 s each), so the waiting line and its Cancel are
    // true from the first moment. A change waiting for the model is replaced, as by a
    // reload. From then until what was there is back, the check is a model check: a change
    // of what is loaded asks first, then waits for the check or stops it.
    let timed = match model_path.filter(|p| std::path::Path::new(p).is_file()) {
        Some(path) => {
            state
                .runtime
                .before_change(&state.model_busy, when_idle)
                .await?;
            let previous = state.runtime.status();
            let stop = CancellationToken::new();
            let check = state
                .runtime
                .hold(&state.model_busy, BusyKind::ModelCheck, stop.clone());
            Some((path, previous, stop, check))
        }
        None => None,
    };
    let mut report = String::new();
    let info = app.package_info();
    let _ = writeln!(report, "{} {} diagnostics", info.name, info.version);
    let _ = writeln!(
        report,
        "os: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let lock = runtime::llama::lock::embedded();
    let _ = writeln!(
        report,
        "llama.cpp pin: {} ({})",
        lock.llama_cpp.tag, lock.llama_cpp.commit
    );
    let adapters = crate::gpu::adapters();
    if !adapters.is_empty() {
        let _ = writeln!(report, "graphics adapters (from the system):");
        for a in &adapters {
            let _ = writeln!(
                report,
                "  {} (driver {})",
                a.name,
                a.driver_version.as_deref().unwrap_or("unknown")
            );
        }
    }
    let _ = writeln!(report);
    let backends = state.runtime.backends(true).await;
    for (b, p) in &backends {
        let _ = writeln!(
            report,
            "backend {} [{}] {}",
            crate::runtime_manager::kind_name(b.kind),
            b.build,
            b.dir.display()
        );
        match &p.error {
            Some(e) => {
                let _ = writeln!(report, "  unusable: {e}");
                // What llama-server printed: "no device found" alone does not say why.
                if p.output.is_empty() {
                    let _ = writeln!(report, "  (llama-server printed nothing)");
                }
                for line in &p.output {
                    let _ = writeln!(report, "  | {line}");
                }
                // The app starts llama-server with a short list of environment variables.
                // If a graphics driver needs one that is not on it, the same check with
                // the whole environment finds the card: say so, it names the fix.
                if matches!(e, runtime::ProbeError::NoMatchingDevice { .. }) {
                    let wide = runtime::probe_with_env(
                        b,
                        std::time::Duration::from_secs(45),
                        full_environment(
                            std::env::vars_os()
                                .map(|(name, _)| name.to_string_lossy().into_owned()),
                        ),
                    )
                    .await;
                    if wide.devices.is_empty() {
                        let _ = writeln!(
                            report,
                            "  the same check with the system's full environment: also no device"
                        );
                    } else {
                        let _ = writeln!(
                            report,
                            "  the same check with the system's full environment FINDS {} device(s) (an environment variable the app does not pass on is needed):",
                            wide.devices.len()
                        );
                        for d in &wide.devices {
                            let _ = writeln!(
                                report,
                                "    {}: {} ({} MiB total)",
                                d.name, d.description, d.total_mib
                            );
                        }
                    }
                }
            }
            None => {
                for d in &p.devices {
                    let _ = writeln!(
                        report,
                        "  {}: {} ({} MiB total, {} MiB free)",
                        d.name, d.description, d.total_mib, d.free_mib
                    );
                }
            }
        }
    }
    if let Some((path, previous, stop, check)) = timed {
        let _ = writeln!(report, "\ntimed generation with {path}");
        // Asked to wait, the check waits again right before its first test load, for a
        // reply, another app's request or another model check that began while the
        // backends were probed: never stopped unasked, with the waiting line and its Cancel
        // as for the first wait. Cancel there, or a newer change, ends the check with the
        // report of the devices and nothing replaced.
        let cancelled = when_idle
            && state
                .runtime
                .wait_for_others(&state.model_busy, &stop)
                .await
                .is_err();
        if cancelled {
            let _ = writeln!(
                report,
                "  not run: cancelled while it waited for the model to be free (nothing was changed)"
            );
        }
        for (b, p) in backends.iter().filter(|(_, p)| p.error.is_none()) {
            if cancelled || stop.is_cancelled() {
                break;
            }
            let kind = crate::runtime_manager::kind_name(b.kind).to_string();
            let settings = diagnostic_load(
                &kind,
                runtime::pick_device(&p.devices).map(|d| d.name.clone()),
            );
            match state
                .runtime
                .clone()
                .load(
                    PathBuf::from(&path),
                    settings,
                    load::Footprint::default(),
                    false,
                )
                .await
            {
                Ok(()) if stop.is_cancelled() => break,
                Ok(()) => match crate::diagnostics::time_generation(&state).await {
                    Ok(line) => {
                        let _ = writeln!(report, "  {kind}: {line}");
                    }
                    Err(e) => {
                        let _ = writeln!(report, "  {kind}: generation failed: {}", e.details);
                    }
                },
                Err(e) => {
                    let _ = writeln!(
                        report,
                        "  {kind}: load failed: {} {}",
                        e.message,
                        e.details.lines().next().unwrap_or("")
                    );
                }
            }
        }
        let stopped = stop.is_cancelled();
        if stopped {
            let _ = writeln!(
                report,
                "  stopped: what is loaded was changed during the check"
            );
        }
        // Cancelled before its first test load, the check replaced nothing: it leaves it.
        put_back(&state, after_check(&previous, stopped || cancelled)).await;
        // A change that waited for the check goes ahead now.
        drop(check);
    }
    let saved_to = app.path().app_log_dir().ok().and_then(|dir| {
        std::fs::create_dir_all(&dir).ok()?;
        let file = dir.join(format!(
            "diagnostics-{}.txt",
            jiff::Timestamp::now().strftime("%Y%m%d-%H%M%S")
        ));
        std::fs::write(&file, &report).ok()?;
        Some(file.display().to_string())
    });
    Ok(DiagnosticsReportDto {
        text: report,
        saved_to,
    })
}

/// What the backend check, or the speed test of each engine (`engine_speed`), puts back when
/// it ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AfterCheck {
    /// The model loaded before (or whose load had failed), loaded again as a load
    /// resolves it.
    Load(String),
    /// Nothing was loaded: nothing is, and "Unloaded to free memory · Load" is as it was.
    Unloaded(Option<String>),
    /// A change of what is loaded stopped the check (Stop and restart): it decides what is
    /// loaded, so the check leaves it alone. Also when the check's wait before its first
    /// test load was cancelled: it replaced nothing.
    LeaveIt,
}

/// What the backend check puts back, from the status before it and whether a change
/// stopped it.
pub(crate) fn after_check(previous: &RuntimeStatusDto, stopped: bool) -> AfterCheck {
    if stopped {
        return AfterCheck::LeaveIt;
    }
    match &previous.model_path {
        Some(model) => AfterCheck::Load(model.clone()),
        None => AfterCheck::Unloaded(previous.unloaded_path.clone()),
    }
}

/// Puts back what was there before a check that replaced the loaded model ([`after_check`]).
pub(crate) async fn put_back(state: &AppState, after: AfterCheck) {
    match after {
        AfterCheck::LeaveIt => {}
        // The model loaded before comes back as a load resolves it: with its projector, its
        // own settings, whether it can think, and the speed check.
        AfterCheck::Load(model) => {
            state.runtime.stop_server().await;
            let plan = load::plan(state, &model, None).await;
            let _ = tokio::time::timeout(
                Duration::from_secs(600),
                run_load(state, PathBuf::from(model), &plan),
            )
            .await;
        }
        AfterCheck::Unloaded(path) => {
            state.runtime.stop_server().await;
            state.runtime.set_unloaded_path(path);
        }
    }
}

/// One timed load of the backend check: 4,096 tokens on `backend`, the whole model on the
/// graphics card, no projector.
fn diagnostic_load(backend: &str, device: Option<String>) -> load::ResolvedLoad {
    load::ResolvedLoad {
        ctx: 4096,
        ctx_choice: load::ContextSize::Fixed(4096),
        ctx_source: load::ContextSource::ModelSetting,
        ctx_checkpoints: models::kv::MAX_CTX_CHECKPOINTS,
        gpu: load::GpuUse::All,
        save_memory: false,
        keep_in_memory: false,
        thinking_limit: load::ThinkingLimit::NoLimit,
        backend: Some(backend.to_string()),
        device,
        mmproj: None,
        fine: runtime::FineLaunch::default(),
        speculation: runtime::Speculation::None,
        chat_template: None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    #[test]
    fn set_setting_allows_notifications_as_a_boolean_only() {
        assert!(super::ALLOWED.contains(&crate::settings::NOTIFICATIONS));
        // The check sits in `set_setting` itself, before the write.
        let src = include_str!("models_cmd.rs");
        let body = &src[src.find("pub async fn set_setting").unwrap()..];
        let check = body
            .find("key == settings::NOTIFICATIONS && !value.is_boolean()")
            .expect("set_setting checks the notifications value");
        assert!(check < body.find("state.store.set_setting").unwrap());
        assert!(!serde_json::json!("yes").is_boolean());
        assert!(!serde_json::json!(1).is_boolean());
        assert!(serde_json::json!(false).is_boolean());
    }

    fn model_of(kind: Option<&str>) -> PathBuf {
        let path = std::env::temp_dir().join(format!("kind-{}.gguf", uuid::Uuid::new_v4()));
        let mut w = models::gguf::testing::Writer::new().u32("general.file_type", 15);
        if let Some(kind) = kind {
            w = w.str("general.architecture", kind);
        }
        std::fs::write(&path, w.build()).unwrap();
        path
    }

    /// The settings dialog says why a model cannot open instead of giving verdicts for it:
    /// the file's own header, as the Installed row and the load judge it.
    #[test]
    fn the_settings_panel_learns_what_the_file_is() {
        let kind = |k: Option<&str>, dev: bool| {
            let path = model_of(k);
            let r = super::file_kind(&path, dev);
            let _ = std::fs::remove_file(path);
            r
        };
        use models::arch::Why;
        let k = kind(Some("futurearch"), false);
        assert_eq!(
            (k.architecture.as_deref(), k.supported, k.why),
            (Some("futurearch"), Some(false), None)
        );
        let k = kind(Some("qwen3"), false);
        assert_eq!((k.supported, k.why), (Some(true), None));
        let k = kind(Some("kokoro"), false);
        assert_eq!((k.supported, k.why), (Some(false), Some(Why::Voice)));
        let k = kind(Some("whisper"), false);
        assert_eq!((k.supported, k.why), (Some(false), Some(Why::Speech)));
        let k = kind(Some("flux"), false);
        assert_eq!((k.supported, k.why), (Some(false), Some(Why::Picture)));
        // A development engine may know a kind the list lacks, so the list says nothing.
        let k = kind(Some("futurearch"), true);
        assert_eq!(k.supported, None);
        // No kind in the file: the load says so itself.
        let k = kind(None, false);
        assert_eq!((k.architecture, k.supported), (None, None));
    }

    /// The owner's chat: picking a model whose kind the runner does not know stopped the loaded
    /// model, failed, and said "download it again". It is refused before anything is stopped,
    /// with the words of the failure it would have ended in.
    #[tokio::test]
    async fn a_kind_the_runner_does_not_know_is_refused_before_anything_stops() {
        async fn refusal(
            kind: Option<&str>,
            backend: Option<runtime::BackendKind>,
            dev: bool,
        ) -> Option<crate::error::AppError> {
            let path = model_of(kind);
            let r = super::unknown_kind_refusal(&path, backend, dev).await;
            let _ = std::fs::remove_file(path);
            r
        }
        let e = refusal(Some("futurearch"), None, false).await.unwrap();
        assert_eq!(e.code, "load_failed");
        assert_eq!(e.message, "This version can't open this kind of model yet.");
        assert!(e.next_step.contains("Check for updates"), "{}", e.next_step);
        assert!(!e.next_step.contains("Download the model again"));
        // Models the runner opens, and ones the load itself judges.
        assert!(refusal(Some("qwen3"), None, false).await.is_none());
        assert!(
            refusal(
                Some("inkling2_loop"),
                Some(runtime::BackendKind::Vulkan),
                false
            )
            .await
            .is_none()
        );
        assert!(
            refusal(None, None, false).await.is_none(),
            "no kind: llama.cpp says so itself"
        );
        assert!(
            refusal(Some("futurearch"), Some(runtime::BackendKind::Rocm), false)
                .await
                .is_none(),
            "ROCm may know it"
        );
        assert!(
            refusal(Some("futurearch"), None, true).await.is_none(),
            "a development engine may"
        );
        // A kind no update brings gets the page's words, not a promise.
        assert_eq!(
            refusal(Some("whisper"), None, false).await.unwrap().code,
            "speech_model"
        );
        assert_eq!(
            refusal(Some("flux"), None, false).await.unwrap().code,
            "picture_model"
        );
        // A file that is not GGUF at all: the load's own failure.
        let junk = std::env::temp_dir().join(format!("junk-{}.gguf", uuid::Uuid::new_v4()));
        std::fs::write(&junk, b"not a model").unwrap();
        assert!(
            super::unknown_kind_refusal(&junk, None, false)
                .await
                .is_none()
        );
        let _ = std::fs::remove_file(junk);
    }

    /// 0.3.0 (F7): the load judges a file as the model list judges it, before anything stops:
    /// a speech model the runner opens (it knows "kokoro", and the chat then failed on its
    /// first message) and a file in an early layout (the runner knows the name and the load
    /// failed after the working model was stopped) are refused like the rest, whatever the
    /// engine or the backend.
    #[tokio::test]
    async fn what_the_model_list_dims_is_refused_before_anything_stops() {
        async fn refusal(
            w: models::gguf::testing::Writer,
            backend: Option<runtime::BackendKind>,
            dev: bool,
        ) -> Option<crate::error::AppError> {
            let path = std::env::temp_dir().join(format!("kind-{}.gguf", uuid::Uuid::new_v4()));
            std::fs::write(&path, w.build()).unwrap();
            let r = super::unknown_kind_refusal(&path, backend, dev).await;
            let _ = std::fs::remove_file(path);
            r
        }
        let header = |kind: &str| {
            models::gguf::testing::Writer::new()
                .str("general.architecture", kind)
                .u32(&format!("{kind}.block_count"), 8)
        };
        for (backend, dev) in [
            (None, false),
            (Some(runtime::BackendKind::Rocm), false),
            (None, true),
        ] {
            let e = refusal(header("kokoro"), backend, dev).await.unwrap();
            assert_eq!(e.code, "voice_model", "{backend:?} {dev}");
            let e = refusal(header("moshi"), backend, dev).await.unwrap();
            assert_eq!(e.code, "speech_model", "{backend:?} {dev}");
            let e = refusal(
                header("inkling2").u32("inkling2.num_loops", 2),
                backend,
                dev,
            )
            .await
            .unwrap();
            assert_eq!(e.code, "cant_open", "{backend:?} {dev}");
            assert_eq!(
                e.message,
                "This file is in an early layout this version can't read."
            );
            assert!(e.next_step.contains("newer upload"), "{}", e.next_step);
            assert!(refusal(header("inkling2"), backend, dev).await.is_none());
        }
    }

    /// A speech model's header can run to tens of megabytes (38 MB in one), and the plan of a
    /// load reads the header and the tensor table whole, which takes many seconds for such a
    /// file. What no engine opens as a chat is refused from the file's first bytes before
    /// that, so a speech model opened from disk is refused at once, not after the wait.
    #[test]
    fn what_no_engine_opens_is_refused_before_the_file_is_read_at_length() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("models_cmd.rs").replace("\r\n", "\n");
        let cmd_start = source
            .find("pub async fn load_local_model(")
            .expect("load_local_model");
        let cmd_body = &source[cmd_start..];
        let cmd_body = &cmd_body[..cmd_body.find("\n}\n").expect("the end of load_local_model")];
        assert!(
            cmd_body.contains("load_local_model_inner("),
            "load_local_model must delegate to load_local_model_inner"
        );
        let start = source
            .find("pub(crate) async fn load_local_model_inner(")
            .expect("load_local_model_inner");
        let body = &source[start..];
        let body = &body[..body
            .find("\n}\n")
            .expect("the end of load_local_model_inner")];
        let early = body
            .find("unknown_kind_refusal(&model, None, true)")
            .expect("the refusal from the first bytes, as if the engine knew every kind");
        let plan = body.find("load::plan(").expect("the load's plan");
        assert!(early < plan, "refused before the file is read at length");
        // The kinds a newer engine may bring are left to the check after the plan, which
        // knows the backend the load would start on.
        let later = body
            .rfind("unknown_kind_refusal(")
            .expect("the refusal after the plan");
        assert!(plan < later);
    }

    /// D1: a file opened from disk is in no installed row, and a row saved before the app
    /// kept kinds has none, so neither was dimmed in the chat's model list: a pick was refused
    /// only after the click. Each listed file is judged by its own first bytes.
    #[tokio::test]
    async fn a_file_the_runner_cannot_open_is_dimmed_wherever_it_came_from() {
        use models::arch::Why;
        let dir = std::env::temp_dir().join(format!("options-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let header = |kind: &str| {
            models::gguf::testing::Writer::new()
                .str("general.architecture", kind)
                .u32(&format!("{kind}.block_count"), 8)
        };
        let file = |name: &str, bytes: Vec<u8>| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path.to_string_lossy().into_owned()
        };
        // Opened from disk: on the recent list only.
        let chat = file("a-chat.gguf", header("qwen3").build());
        let speech = file("b-speech.gguf", header("kokoro").build());
        let early = file(
            "c-early.gguf",
            header("inkling2").u32("inkling2.num_loops", 2).build(),
        );
        let next = file("d-next.gguf", header("futurearch").build());
        let nameless = file(
            "e-nameless.gguf",
            models::gguf::testing::Writer::new()
                .u32("general.file_type", 15)
                .build(),
        );
        // Installed, its row saved without a kind.
        let row = file("f-row.gguf", header("whisper").build());
        let store = store::Store::open_in_memory().unwrap();
        store
            .upsert_model(store::ModelInput {
                path: row.clone(),
                repo: None,
                file_name: "f-row.gguf".into(),
                size_bytes: 4,
                sha256: None,
                gguf_summary: serde_json::json!({}),
                source: store::ModelSource::Import,
            })
            .await
            .unwrap();
        store
            .set_setting(
                crate::settings::RECENT_LOCAL_MODELS,
                &serde_json::json!([chat, speech, early, next, nameless]),
            )
            .await
            .unwrap();

        let listed =
            |out: &[crate::model_options::ModelOptionEntry]| -> Vec<(String, bool, Option<Why>)> {
                out.iter()
                    .map(|e| (e.option.label.clone(), e.cant_open, e.cant_open_why))
                    .collect()
            };
        let out = super::local_model_options(&store, None, None, false)
            .await
            .unwrap();
        assert_eq!(
            listed(&out),
            vec![
                ("a-chat.gguf".to_owned(), false, None),
                ("b-speech.gguf".to_owned(), true, Some(Why::Voice)),
                ("c-early.gguf".to_owned(), true, Some(Why::Layout)),
                ("d-next.gguf".to_owned(), true, None),
                // Not known from its first bytes: left as it was (the click says why).
                ("e-nameless.gguf".to_owned(), false, None),
                ("f-row.gguf".to_owned(), true, Some(Why::Speech)),
            ]
        );
        // A development engine may know a kind the list lacks; it chats with no speech model.
        let out = super::local_model_options(&store, None, None, true)
            .await
            .unwrap();
        assert_eq!(
            listed(&out).iter().map(|e| e.1).collect::<Vec<_>>(),
            [false, true, true, false, false, true]
        );
        // The wire, as the picker and the chat header read it.
        let json = serde_json::to_value(&out[2]).unwrap();
        assert_eq!(json["cantOpen"], true);
        assert_eq!(json["cantOpenWhy"], "layout");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.3.0 (Task RW2, R2-16): a file of a kind the pinned list lacks, which the newer ROCm
    /// build may know, gets one answer from the chat's model list, its Installed row, its
    /// settings and the load: let through where a load starts on ROCm, dimmed and refused
    /// where it starts on the processor. Before, the load let it through on ROCm while the list
    /// dimmed it and its row said it cannot open, so it could never be picked.
    #[tokio::test]
    async fn a_kind_rocm_may_know_gets_one_answer_on_the_list_its_row_and_the_load() {
        use runtime::BackendKind;
        let dir = std::env::temp_dir().join(format!("rocm-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("next.gguf");
        let header = models::gguf::testing::Writer::new()
            .str("general.architecture", "futurearch")
            .u32("futurearch.block_count", 8)
            .build();
        std::fs::write(&path, &header).unwrap();
        let text = path.to_string_lossy().into_owned();
        let store = store::Store::open_in_memory().unwrap();
        store
            .set_setting(
                crate::settings::RECENT_LOCAL_MODELS,
                &serde_json::json!([text]),
            )
            .await
            .unwrap();
        let kind = crate::hub::file_check::Kind::of_first_bytes(&header).unwrap();
        let probed = |kind: BackendKind, device: &str| {
            let backend = runtime::Backend {
                kind,
                dir: "/b".into(),
                server: "/b/llama-server".into(),
                fit_params: None,
                build: "b1".into(),
                source: runtime::BackendSource::Installed,
            };
            let probe = runtime::ProbeResult {
                backend_kind: kind,
                devices: vec![runtime::Device {
                    name: device.into(),
                    description: device.into(),
                    total_mib: 16_000,
                    free_mib: 16_000,
                }],
                error: None,
                output: Vec::new(),
            };
            (backend, probe)
        };
        let found = [
            probed(BackendKind::Rocm, "ROCm0"),
            probed(BackendKind::Cpu, "CPU"),
        ];
        // The person's choice (ROCm, the processor) and Auto, which never picks ROCm.
        for (choice, starts_on) in [
            (Some("rocm"), BackendKind::Rocm),
            (None, BackendKind::Cpu),
            (Some("cpu"), BackendKind::Cpu),
        ] {
            let defaults = crate::dto::LocalModelSettings {
                backend: choice.map(str::to_owned),
                ..Default::default()
            };
            store
                .set_setting(
                    crate::settings::LOCAL_MODEL,
                    &serde_json::to_value(&defaults).unwrap(),
                )
                .await
                .unwrap();
            // The lists have no load plan: the backend a load with the saved defaults starts on.
            assert_eq!(
                crate::load_settings::start_backend(&defaults, Some(&found)),
                Some(starts_on),
                "{choice:?}"
            );
            let listed = crate::hub::newer_kinds_for_lists(&store, Some(&found)).await;
            // The load and the model's settings start on the plan's machine.
            let machine = crate::load_settings::Machine::from_probes(
                &found,
                defaults.backend.as_deref(),
                None,
                0,
                &Default::default(),
            );
            assert_eq!(machine.backend, Some(starts_on), "{choice:?}");
            let planned = crate::hub::file_check::newer_kinds_may_open(false, machine.backend);
            let load = super::unknown_kind_refusal(&path, machine.backend, false)
                .await
                .is_none();
            let list = !super::local_model_options(&store, None, None, listed)
                .await
                .unwrap()[0]
                .cant_open;
            let row = crate::hub::installed_verdict(Some("futurearch"), Some(&kind), listed).0
                != Some(false);
            let settings = super::file_kind(&path, planned).supported != Some(false);
            let opens = starts_on == BackendKind::Rocm;
            assert_eq!(
                [load, list, row, settings],
                [opens; 4],
                "{choice:?}: the load, the list, the row, the settings"
            );
        }
        // Before the first probe a backend chosen by hand is taken as it is; Auto is none yet.
        let rocm = crate::dto::LocalModelSettings {
            backend: Some("rocm".into()),
            ..Default::default()
        };
        assert_eq!(
            crate::load_settings::start_backend(&rocm, None),
            Some(BackendKind::Rocm)
        );
        assert_eq!(
            crate::load_settings::start_backend(&Default::default(), None),
            None
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 0.0.7 (P6b review m6): a load or reload whose backend cannot run here stops nothing.
    /// Before, "Stop and restart" stopped the reply first and the backend was refused only
    /// then.
    #[tokio::test]
    async fn a_backend_that_cannot_run_stops_nothing() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = |flag: Arc<AtomicBool>| async move {
            flag.store(true, Ordering::SeqCst);
            Ok(true)
        };
        let refused = crate::error::AppError::new(
            "backend_unavailable",
            "The vulkan backend is not usable on this computer.",
            "Pick Auto in Settings → Local models.",
            String::new(),
        );
        let err = super::after_backend_check(async { Err(refused) }, stop(stopped.clone()))
            .await
            .unwrap_err();
        assert_eq!(err.code, "backend_unavailable");
        assert!(!stopped.load(Ordering::SeqCst), "nothing was stopped");
        let waited = super::after_backend_check(async { Ok(()) }, stop(stopped.clone()))
            .await
            .unwrap();
        assert!(waited && stopped.load(Ordering::SeqCst));
    }

    /// D12: no tool, in any approval mode, reaches model settings through the generic
    /// setting command: neither the defaults for all models nor any model's own key is on
    /// its list (only their own validated commands write them).
    #[test]
    fn the_generic_setting_command_never_reaches_model_settings() {
        use crate::load_settings::{KEY_PREFIX, settings_key};
        assert_eq!(
            super::ALLOWED,
            [
                "theme",
                crate::settings::DEFAULT_SYSTEM_PROMPT,
                crate::settings::REMOTE_CONTEXT_LENGTH,
                crate::settings::STEPS_PER_TURN,
                crate::mcp_cmd::RENAMED_SERVERS,
                crate::settings::SAME_CALL_LIMIT,
                crate::settings::NOTIFICATIONS,
            ],
            "the list changed: model settings must stay off it"
        );
        for key in [
            crate::settings::LOCAL_MODEL.to_string(),
            settings_key("model.gguf", 4_920_000_000),
        ] {
            assert!(!super::ALLOWED.contains(&key.as_str()), "{key}");
        }
        assert!(
            super::ALLOWED
                .iter()
                .all(|k| !k.starts_with(KEY_PREFIX) && *k != crate::settings::LOCAL_MODEL)
        );
    }

    /// What the backend check puts back when it ends: the model that was loaded (also one
    /// whose load had failed), or with nothing loaded "Unloaded to free memory · Load" as it
    /// was; nothing when a change of what is loaded stopped the check (Stop and restart),
    /// since that change decides what is loaded now.
    #[test]
    fn the_backend_check_puts_back_what_was_there() {
        use super::{AfterCheck, after_check};
        use crate::dto::{RuntimeStateDto, RuntimeStatusDto};
        let loaded = RuntimeStatusDto {
            state: RuntimeStateDto::Ready,
            model_path: Some("/m/a.gguf".into()),
            ..Default::default()
        };
        assert_eq!(
            after_check(&loaded, false),
            AfterCheck::Load("/m/a.gguf".into())
        );
        let failed = RuntimeStatusDto {
            state: RuntimeStateDto::Failed,
            ..loaded.clone()
        };
        assert_eq!(
            after_check(&failed, false),
            AfterCheck::Load("/m/a.gguf".into())
        );
        let unloaded = RuntimeStatusDto {
            unloaded_path: Some("/m/a.gguf".into()),
            ..Default::default()
        };
        assert_eq!(
            after_check(&unloaded, false),
            AfterCheck::Unloaded(Some("/m/a.gguf".into()))
        );
        assert_eq!(
            after_check(&RuntimeStatusDto::default(), false),
            AfterCheck::Unloaded(None)
        );
        for before in [loaded, failed, unloaded, RuntimeStatusDto::default()] {
            assert_eq!(after_check(&before, true), AfterCheck::LeaveIt);
        }
    }

    /// The backend check loads with fixed settings on the backend it checks.
    #[test]
    fn the_backend_check_loads_with_fixed_settings() {
        let r = super::diagnostic_load("vulkan", Some("Vulkan1".into()));
        assert_eq!(r.ctx, 4096);
        assert_eq!(r.ctx_choice, crate::load_settings::ContextSize::Fixed(4096));
        assert_eq!(r.backend.as_deref(), Some("vulkan"));
        assert_eq!(r.device.as_deref(), Some("Vulkan1"));
        assert!(r.mmproj.is_none() && !r.save_memory && !r.keep_in_memory);
    }

    /// Item 6 (I6-8): the backend check's probe with the whole environment never lets a
    /// crash start a debugger, whatever the app's own environment says.
    #[test]
    fn diagnostics_environment_turns_off_debugger_backtraces() {
        let env = super::full_environment(
            ["GGML_NO_BACKTRACE", "GGML_BACKTRACE_LLDB", "PATH"]
                .iter()
                .map(|s| s.to_string()),
        );
        let passed: Vec<(String, String)> = env
            .resolve_from(
                [
                    ("GGML_NO_BACKTRACE", ""),
                    ("GGML_BACKTRACE_LLDB", "1"),
                    ("PATH", "/usr/bin"),
                ]
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into())),
            )
            .into_iter()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert!(
            passed.contains(&("GGML_NO_BACKTRACE".into(), "1".into())),
            "{passed:?}"
        );
        assert!(!passed.iter().any(|(k, _)| k == "GGML_BACKTRACE_LLDB"));
        // The backend check's timed loads carry no Fine control.
        assert_eq!(
            super::diagnostic_load("cpu", None).fine,
            runtime::FineLaunch::default()
        );
    }

    #[test]
    fn the_diagnostic_environment_leaves_out_steering_and_secret_variables() {
        let names = [
            "ProgramData",
            "NUMBER_OF_PROCESSORS",
            "LLAMA_ARG_MODEL",
            "GGML_BACKEND_PATH",
            "HF_TOKEN",
            "OPENAI_API_KEY",
            "MY_PASSWORD",
            "VK_ICD_FILENAMES",
        ];
        let env = super::full_environment(names.iter().map(|s| s.to_string()));
        let passed: Vec<String> = env
            .resolve_from(names.iter().map(|n| ((*n).into(), "v".into())))
            .into_iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        for wanted in ["ProgramData", "NUMBER_OF_PROCESSORS", "VK_ICD_FILENAMES"] {
            assert!(
                passed.iter().any(|p| p == wanted),
                "{wanted} missing: {passed:?}"
            );
        }
        for refused in [
            "LLAMA_ARG_MODEL",
            "GGML_BACKEND_PATH",
            "HF_TOKEN",
            "OPENAI_API_KEY",
            "MY_PASSWORD",
        ] {
            assert!(!passed.iter().any(|p| p == refused), "{refused} passed on");
        }
    }

    #[test]
    fn unload_after_minutes_refuses_disallowed_values() {
        for ok in [0, 5, 15, 30, 60] {
            assert!(super::check_unload_after_minutes(ok).is_ok(), "{ok}");
        }
        for bad in [1, 3, 10, 45, 120] {
            let err = super::check_unload_after_minutes(bad).unwrap_err();
            assert_eq!(err.code, "bad_request");
            assert_eq!(err.message, crate::idle::INVALID_IDLE_MINUTES_MSG);
        }
    }

    #[test]
    fn keep_chat_model_awake_is_main_window_only() {
        assert!(
            include_str!("../capabilities/main.json").contains("\"allow-keep-chat-model-awake\"")
        );
        assert!(
            include_str!("../commands.list")
                .lines()
                .any(|l| l.trim() == "keep_chat_model_awake")
        );
        assert!(include_str!("lib.rs").contains("models_cmd::keep_chat_model_awake,"));
        let body = include_str!("models_cmd.rs")
            .split_once("pub async fn keep_chat_model_awake(")
            .unwrap()
            .1;
        let body = body.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }

    #[tokio::test]
    async fn registered_model_path_rejects_unregistered_gguf_and_accepts_installed() {
        let store = store::Store::open_in_memory().unwrap();
        let unregistered = model_of(Some("qwen3"));
        let registered = model_of(Some("qwen3"));

        let err = super::registered_model_path(&store, &unregistered.to_string_lossy())
            .await
            .unwrap_err();
        assert_eq!(err.code, "bad_request");

        store
            .upsert_model(store::ModelInput {
                path: registered.to_string_lossy().into_owned(),
                repo: None,
                file_name: registered
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                size_bytes: 128,
                sha256: None,
                gguf_summary: serde_json::json!({}),
                source: store::ModelSource::Import,
            })
            .await
            .unwrap();

        // Another spelling (e.g. parent/./file.gguf) resolves to the path of the row.
        let dot_path = registered
            .parent()
            .unwrap()
            .join(".")
            .join(registered.file_name().unwrap());
        let ok = super::registered_model_path(&store, &dot_path.to_string_lossy())
            .await
            .unwrap();
        assert_eq!(ok, registered);

        let _ = std::fs::remove_file(&unregistered);
        let _ = std::fs::remove_file(&registered);
    }

    fn row(path: &std::path::Path, summary: serde_json::Value) -> store::ModelInput {
        store::ModelInput {
            path: path.to_string_lossy().into_owned(),
            repo: None,
            file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
            size_bytes: 128,
            sha256: None,
            gguf_summary: summary,
            source: store::ModelSource::Import,
        }
    }

    /// A model installed through a link (a Hugging Face cache entry points at `blobs/<sha>`,
    /// which is no `.gguf` name) is loaded by the path its row has, the one the chats use.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_linked_model_is_loaded_by_the_path_it_is_installed_under() {
        let store = store::Store::open_in_memory().unwrap();
        let file = model_of(Some("qwen3"));
        let blob = file.with_extension("");
        std::fs::rename(&file, &blob).unwrap();
        std::os::unix::fs::symlink(&blob, &file).unwrap();
        store
            .upsert_model(row(&file, serde_json::json!({})))
            .await
            .unwrap();
        let ok = super::registered_model_path(&store, &file.to_string_lossy())
            .await
            .unwrap();
        assert_eq!(ok, file);
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&blob);
    }

    /// What a paired computer is not offered: a file whose own first bytes, or whose saved
    /// kind, the runner cannot open as a chat.
    #[tokio::test]
    async fn models_that_cannot_open_are_not_offered_to_paired_computers() {
        let store = store::Store::open_in_memory().unwrap();
        let speech = model_of(Some("kokoro"));
        let later = model_of(Some("futurearch"));
        let chat = model_of(Some("qwen3"));
        let gone = std::env::temp_dir().join(format!("gone-{}.gguf", uuid::Uuid::new_v4()));
        for (path, summary) in [
            (&speech, serde_json::json!({})),
            (&later, serde_json::json!({})),
            (&chat, serde_json::json!({})),
            (&gone, serde_json::json!({"architecture": "kokoro"})),
        ] {
            store.upsert_model(row(path, summary)).await.unwrap();
        }
        let rows = store.list_models().await.unwrap();
        let name = |p: &PathBuf| p.to_string_lossy().into_owned();
        let found = super::models_that_cannot_open(&rows, false).await;
        assert_eq!(
            found,
            [name(&speech), name(&later), name(&gone)]
                .into_iter()
                .collect()
        );
        // An engine that may know more kinds still opens no speech model.
        let newer = super::models_that_cannot_open(&rows, true).await;
        assert_eq!(newer, [name(&speech), name(&gone)].into_iter().collect());
        for p in [&speech, &later, &chat] {
            let _ = std::fs::remove_file(p);
        }
        assert!(include_str!("connect/mod.rs").contains("models_that_cannot_open("));
    }

    /// A load asked for by a paired computer or Hands Free goes through the same checks as the
    /// app's own: refused before anything is stopped, and nothing done for the loaded model.
    #[test]
    fn a_load_for_connect_keeps_the_rules_of_a_load() {
        let source = include_str!("models_cmd.rs").replace("\r\n", "\n");
        let part = |start: &str| {
            let body = &source[source.find(start).expect(start)..];
            &body[..body.find("\n}\n").expect("its end")]
        };
        let connect = part("pub async fn load_local_model_for_connect(");
        assert!(connect.contains("registered_model_path(&state.store, &path).await?"));
        assert!(connect.contains("load_local_model_inner(&state, path, None, Some(true)).await"));
        assert!(!connect.contains("run_load("));
        let checked = part("pub(crate) async fn load_local_model_inner(");
        let mut from = 0;
        for step in [
            "unknown_kind_refusal(&model, None, true)",
            "loaded.same_launch(&plan.resolved)",
            "join_load(&model, &plan.resolved)",
            ".before_change(&state.model_busy",
            "run_load(state, model, &plan).await",
        ] {
            from += checked[from..].find(step).expect(step) + step.len();
        }
    }
}
