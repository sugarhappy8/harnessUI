//! The dictation commands (0.4.0), each for the main window alone.

use std::sync::Arc;

use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, State};

use super::dto::{DictateStatus, DictateText};
use super::engine::DictateEngine;
use super::errors;
use super::models;
use super::transcribe::{self, Cancels, Kind};
use crate::commands::only_main_window;
use crate::downloads::DownloadManager;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The header that says what the body is: `pcm16k` or `file`.
pub const KIND_HEADER: &str = "x-dictate-kind";

/// The header with the request's id, for `dictate_cancel`.
pub const REQUEST_HEADER: &str = "x-dictate-request";

/// The speech model the catalog offers, the one on this computer, and its download. Sends
/// nothing over the network.
#[tauri::command]
pub async fn dictate_status(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<DictateStatus> {
    only_main_window(window.label())?;
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    models::status(&state.store, &models_dir, &catalog).await
}

/// Starts the download of the catalog's speech model `catalog_id`, refused before it starts
/// when it will not fit. Answers the download group.
#[tauri::command]
pub async fn dictate_download(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    catalog_id: String,
) -> AppResult<String> {
    only_main_window(window.label())?;
    let catalog = crate::hub::current_catalog(&app).await;
    let entry = models::offered(&catalog)
        .filter(|e| e.id == catalog_id)
        .ok_or_else(|| AppError::not_found("speech model"))?;
    let models_dir = crate::hub::models_dir(&app).await;
    crate::voice::models::make_models_dir(&models_dir).await?;
    let used = crate::voice::models::files_in_use(&state.store, &models_dir).await?;
    let (meta, files) = models::plan_download(&entry, &models_dir, &used)?;
    let remaining = models::remaining_bytes(&files);
    if reverse::diskspace::free_bytes(&models_dir).is_some_and(|free| remaining > free) {
        return Err(crate::studio::errors::disk_too_small(remaining));
    }
    let downloads = app.state::<Arc<DownloadManager>>().inner().clone();
    downloads.start(&app, meta, files).await
}

/// Removes the speech model: the engine stops and its two files are deleted.
#[tauri::command]
pub async fn dictate_remove(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<DictateEngine>>,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    models::remove(&state.store, &models_dir, &catalog, &engine).await
}

/// Turns the audio in the request's body into text: a recording (`x-dictate-kind: pcm16k`,
/// 16-bit mono at 16 kHz) or an audio file's bytes (`file`). Nothing is written to disk.
#[tauri::command]
pub async fn dictate_transcribe(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<DictateEngine>>,
    cancels: State<'_, Cancels>,
    request: Request<'_>,
) -> AppResult<DictateText> {
    only_main_window(window.label())?;
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let kind = header(KIND_HEADER)
        .as_deref()
        .and_then(Kind::parse)
        .ok_or_else(|| transcribe::bad_header("kind"))?;
    let id = header(REQUEST_HEADER)
        .filter(|id| transcribe::valid_request_id(id))
        .ok_or_else(|| transcribe::bad_header("request id"))?;
    let body = match request.body() {
        InvokeBody::Raw(bytes) => {
            transcribe::check_size(kind, bytes.len())?;
            bytes.clone()
        }
        InvokeBody::Json(_) => return Err(transcribe::bad_header("audio")),
    };
    let guard = cancels.register(&id);
    let model = match models::installed(&state.store).await? {
        Some(model) => model,
        // Downloaded since the webview last asked: found and recorded now.
        None => {
            let catalog = crate::hub::current_catalog(&app).await;
            let models_dir = crate::hub::models_dir(&app).await;
            let offered = models::offered(&catalog);
            models::refresh_installed(&state.store, &models_dir, offered.as_ref())
                .await?
                .ok_or_else(errors::no_model)?
        }
    };
    let text = transcribe::run(&engine, &model.files(), kind, body, &guard.token).await?;
    Ok(DictateText { text })
}

/// Stops the transcription `request_id`, when it is on its way: it ends as `dictate_cancelled`.
#[tauri::command]
pub async fn dictate_cancel(
    window: tauri::WebviewWindow,
    cancels: State<'_, Cancels>,
    request_id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    cancels.cancel(&request_id);
    Ok(())
}

/// Resolves the installed speech model (refreshing from disk if it finished downloading recently).
async fn resolve_speech_model(
    app: &AppHandle,
    state: &AppState,
) -> AppResult<models::InstalledModel> {
    match models::installed(&state.store).await? {
        Some(model) => Ok(model),
        None => {
            let catalog = crate::hub::current_catalog(app).await;
            let models_dir = crate::hub::models_dir(app).await;
            let offered = models::offered(&catalog);
            models::refresh_installed(&state.store, &models_dir, offered.as_ref())
                .await?
                .ok_or_else(errors::no_model)
        }
    }
}

/// [0.6.0 D7.2] Opens a live WebSocket transcription session `id` against the local speech engine.
#[tauri::command]
pub async fn dictate_live_start(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<DictateEngine>>,
    live: State<'_, super::live::LiveSessions>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    if !transcribe::valid_request_id(&id) {
        return Err(transcribe::bad_header("request id"));
    }
    let model = resolve_speech_model(&app, &state).await?;
    live.start(&app, &engine, &model.files(), id).await
}

/// [0.6.0 D7.2] Appends one 16 kHz mono 16-bit PCM chunk (at most 64 KiB) to live session `id`.
#[tauri::command]
pub async fn dictate_live_append(
    window: tauri::WebviewWindow,
    live: State<'_, super::live::LiveSessions>,
    id: String,
    pcm: Vec<u8>,
) -> AppResult<()> {
    only_main_window(window.label())?;
    if !transcribe::valid_request_id(&id) {
        return Err(transcribe::bad_header("request id"));
    }
    live.append_for_window(crate::MAIN_WINDOW, &id, &pcm)
}

/// [0.6.0 D7.2] Commits live session `id` and returns the cleaned final transcript.
#[tauri::command]
pub async fn dictate_live_commit(
    window: tauri::WebviewWindow,
    live: State<'_, super::live::LiveSessions>,
    id: String,
) -> AppResult<DictateText> {
    only_main_window(window.label())?;
    if !transcribe::valid_request_id(&id) {
        return Err(transcribe::bad_header("request id"));
    }
    let text = live.commit_for_window(crate::MAIN_WINDOW, &id).await?;
    Ok(DictateText { text })
}

/// [0.6.0 D7.2] Cancels live session `id` and closes its loopback WebSocket.
#[tauri::command]
pub async fn dictate_live_cancel(
    window: tauri::WebviewWindow,
    live: State<'_, super::live::LiveSessions>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    if !transcribe::valid_request_id(&id) {
        return Err(transcribe::bad_header("request id"));
    }
    live.cancel_for_window(crate::MAIN_WINDOW, &id)
}

/// [0.7.0 C12] Streams an audio file on disk (up to 3 h / 2 GiB) through the local speech engine,
/// emitting `dictate-file-progress` updates without writing anything to disk.
#[tauri::command]
pub async fn dictate_transcribe_file(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<DictateEngine>>,
    cancels: State<'_, Cancels>,
    request_id: String,
    path: String,
) -> AppResult<super::file::DictateFileResult> {
    only_main_window(window.label())?;
    if !transcribe::valid_request_id(&request_id) {
        return Err(transcribe::bad_header("request id"));
    }
    let guard = cancels.register(&request_id);
    let model = resolve_speech_model(&app, &state).await?;
    let forbidden: Vec<std::path::PathBuf> = crate::permissions::forbidden_for_tools(&app)
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect();
    super::file::transcribe_file(
        &app,
        &engine,
        &model.files(),
        &request_id,
        std::path::Path::new(&path),
        &forbidden,
        guard.token.clone(),
    )
    .await
}

/// [0.7.0 C12] Saves a transcript as `.txt`, `.srt`, or `.vtt` through `.partial` + rename,
/// refusing the app's own folders.
#[tauri::command]
pub async fn dictate_save_transcript(
    window: tauri::WebviewWindow,
    app: AppHandle,
    segments: Vec<super::subtitles::TimedText>,
    format: super::subtitles::TranscriptFormat,
    path: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let forbidden: Vec<std::path::PathBuf> = crate::permissions::forbidden_for_tools(&app)
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect();
    super::file::save_transcript(segments, format, path, forbidden).await
}

/// [0.7.0 C12] Marks whether the Transcribe view currently holds an unsaved transcript.
#[tauri::command]
pub async fn dictate_hold_quit(
    window: tauri::WebviewWindow,
    hold: State<'_, super::quit::QuitHold>,
    held: bool,
) -> AppResult<()> {
    only_main_window(window.label())?;
    hold.set(held);
    Ok(())
}

/// [0.7.0 C12] Releases the unsaved-transcript quit hold and exits the app cleanly. While a local
/// Studio job works, its own question comes next instead (the close asked only about the
/// transcript): "Keep working" there keeps the transcript's hold too.
#[tauri::command]
pub async fn dictate_quit_now(
    window: tauri::WebviewWindow,
    app: AppHandle,
    hold: State<'_, super::quit::QuitHold>,
) -> AppResult<()> {
    only_main_window(window.label())?;
    if crate::studio::quit::hold_back(&app, None) {
        return Ok(());
    }
    hold.set(false);
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Every dictation command.
    pub(crate) const DICTATE_COMMANDS: &[&str] = &[
        "dictate_status",
        "dictate_download",
        "dictate_remove",
        "dictate_transcribe",
        "dictate_cancel",
        "dictate_live_start",
        "dictate_live_append",
        "dictate_live_commit",
        "dictate_live_cancel",
        "dictate_transcribe_file",
        "dictate_save_transcript",
        "dictate_hold_quit",
        "dictate_quit_now",
    ];

    /// The names of the `#[tauri::command]` functions in `source`'s product code.
    fn commands_in(source: &str) -> Vec<String> {
        let product = &source[..source.find("\n#[cfg(test)]\n").unwrap_or(source.len())];
        product
            .split("#[tauri::command]\npub async fn ")
            .skip(1)
            .map(|rest| rest[..rest.find('(').expect("a command's name")].to_owned())
            .collect()
    }

    #[test]
    fn every_dictate_command_is_listed_granted_registered_and_checks_the_window_first() {
        let list = include_str!("../../commands.list");
        let main = include_str!("../../capabilities/main.json");
        let others = [
            include_str!("../../capabilities/overlay.json"),
            include_str!("../../capabilities/indicator.json"),
        ];
        let lib = include_str!("../lib.rs");
        let source = include_str!("commands.rs").replace("\r\n", "\n");
        for c in DICTATE_COMMANDS {
            assert!(list.lines().any(|l| l.trim() == *c), "{c} is not listed");
            let grant = format!("\"allow-{}\"", c.replace('_', "-"));
            assert!(main.contains(&grant), "main.json lacks {grant}");
            for other in others {
                assert!(
                    !other.contains(&grant),
                    "{grant} is for the main window alone"
                );
            }
            assert!(
                lib.contains(&format!("dictate::commands::{c},")),
                "{c} is not registered"
            );
            let start = format!("pub async fn {c}(");
            let body = &source[source.find(&start).expect("the command")..];
            let first = body[body.find("{\n").expect("its body") + 1..].trim_start();
            assert!(
                first.starts_with("only_main_window(window.label())?;"),
                "{c} must check the window first"
            );
        }
        for listed in list
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("dictate_"))
        {
            assert!(DICTATE_COMMANDS.contains(&listed), "{listed}");
        }
        assert_eq!(commands_in(&source), DICTATE_COMMANDS);
    }

    /// A close asks one question at a time, the transcript's first: "Quit anyway" to it must not
    /// end a Studio job unasked, nor let go of the transcript before the app really quits.
    #[test]
    fn quit_anyway_asks_about_a_studio_job_before_it_exits() {
        let source = include_str!("commands.rs").replace("\r\n", "\n");
        let body = &source[source.find("pub async fn dictate_quit_now(").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let at = |what: &str| {
            body.find(what)
                .unwrap_or_else(|| panic!("no {what} in {body}"))
        };
        let asks = at("if crate::studio::quit::hold_back(&app, None) {");
        assert!(asks < at("return Ok(());"));
        assert!(asks < at("hold.set(false);"));
        assert!(asks < at("app.exit(0);"));
    }
}
