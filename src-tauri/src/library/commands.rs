//! Library status, rescan, pause commands, startup wiring, and privacy tests (0.6.5 C1.6b).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use store::DEFAULT_LIBRARY_ID;
use tauri::{AppHandle, Emitter, Manager, State};

use super::engine::{AppEmbedder, LibraryEngines};
use super::index::Generations;
use super::models;
use super::queue::Queue;
use super::read::AppReader;
use super::search::LibrarySearch;
use super::server::{AppLibraryBackend, LibraryServer};
use super::{FolderRow, LIBRARY_CHANGED, LIBRARY_PAUSED_KEY, LibraryStatus};
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Rescan staleness threshold when the Library settings page asks for status (1 minute).
const STATUS_STALE_AGE: Duration = Duration::from_secs(60);

/// Holds shared library state managed on the Tauri `AppHandle` alongside `Queue` and `LibraryEngines`.
pub struct LibraryRuntime {
    pub generations: Arc<Generations>,
    pub search: Arc<LibrarySearch>,
    pub queue: Arc<Queue>,
    pub engines: Arc<LibraryEngines>,
}

/// Wires up the library engines, reader, generations, background queue, hybrid search,
/// and built-in `library` MCP server at app startup.
pub fn init_library(app: &AppHandle, state: &AppState) -> Arc<LibraryRuntime> {
    let engines = Arc::new(LibraryEngines::for_app(app.clone()));
    let generations = Arc::new(Generations::new());
    let embedder = Arc::new(AppEmbedder::new(
        app.clone(),
        state.store.clone(),
        engines.clone(),
    ));
    let app_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("harnessui"));
    let forbidden: Vec<PathBuf> = crate::permissions::forbidden_for_tools(app)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let reader = Arc::new(AppReader::new(app_exe, forbidden));

    let emit_handle = app.clone();
    let on_progress = Arc::new(move |ev: super::LibraryChangedEvent| {
        let _ = emit_handle.emit_to(crate::MAIN_WINDOW, LIBRARY_CHANGED, ev);
    });

    let queue = Queue::start(
        state.store.clone(),
        reader,
        embedder.clone(),
        generations.clone(),
        state.model_busy.clone(),
        on_progress,
        true,
    );
    let search = Arc::new(LibrarySearch::new(
        state.store.clone(),
        embedder.clone(),
        Some(embedder),
        generations.clone(),
    ));

    let backend = Arc::new(AppLibraryBackend::new(
        state.store.clone(),
        search.clone(),
        queue.clone(),
    ));
    state
        .host
        .add_builtin(Arc::new(LibraryServer::new(backend)));

    app.manage(engines.clone());
    app.manage(queue.clone());
    let rt = Arc::new(LibraryRuntime {
        generations,
        search,
        queue,
        engines,
    });
    app.manage(rt.clone());
    rt
}

/// Builds `LibraryStatus` for `library_id` from store, catalog, and queue progress.
pub async fn build_status(
    store: &store::Store,
    models_dir: &Path,
    catalog: &::models::catalog::Catalog,
    queue: &Queue,
    library_id: i64,
) -> AppResult<LibraryStatus> {
    if store.get_library(library_id).await?.is_none() {
        return Err(AppError::not_found("library"));
    }
    let model = models::embed_status(store, models_dir, catalog).await?;
    let reranker = models::reranker_status(store, models_dir, catalog).await?;
    let folders = store.list_library_folders(library_id).await?;
    let counts = store.library_counts(library_id).await?;
    let by_folder: HashMap<i64, store::FolderCounts> = counts
        .folders
        .into_iter()
        .map(|c| (c.folder_id, c))
        .collect();
    let progress = queue.progress();

    let rows: Vec<FolderRow> = folders
        .into_iter()
        .map(|f| {
            let c = by_folder.get(&f.id);
            let name = Path::new(&f.path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| f.path.clone());
            let missing = progress.missing_folders.contains(&f.id) || !Path::new(&f.path).is_dir();
            FolderRow {
                id: f.id,
                name,
                path: f.path,
                ready: c.map_or(0, |x| x.ready),
                skipped: c.map_or(0, |x| x.skipped),
                failed: c.map_or(0, |x| x.failed),
                missing,
            }
        })
        .collect();

    Ok(LibraryStatus {
        library_id,
        model,
        reranker,
        folders: rows,
        state: progress.state,
        done: progress.done,
        total: progress.total,
        passages: counts.passages,
        last_checked_at: progress.last_checked_at,
        cannot_start: progress.cannot_start,
    })
}

/// Returns status for `library_id` (default library 1 when omitted) and triggers a background
/// rescan if the last check is older than 1 minute, unless `rescan` is false (the page asking
/// again and again how far a download is).
#[tauri::command]
pub async fn library_status(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
    library_id: Option<i64>,
    rescan: Option<bool>,
) -> AppResult<LibraryStatus> {
    only_main_window(window.label())?;
    let lib_id = library_id.unwrap_or(DEFAULT_LIBRARY_ID);
    if rescan.unwrap_or(true) {
        runtime.queue.rescan_if_older(STATUS_STALE_AGE);
    }
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    build_status(&state.store, &models_dir, &catalog, &runtime.queue, lib_id).await
}

/// Triggers an immediate rescan across every library, which also reads the files again that could
/// not be read before, and returns status for library 1.
#[tauri::command]
pub async fn library_rescan(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
) -> AppResult<LibraryStatus> {
    only_main_window(window.label())?;
    state.store.retry_unreadable_library_docs().await?;
    runtime.queue.rescan_now();
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    build_status(
        &state.store,
        &models_dir,
        &catalog,
        &runtime.queue,
        DEFAULT_LIBRARY_ID,
    )
    .await
}

/// Persists `library.paused` across all reading and wakes the queue; returns status for library 1.
#[tauri::command]
pub async fn library_set_paused(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
    paused: bool,
) -> AppResult<LibraryStatus> {
    only_main_window(window.label())?;
    state.store.set_setting(LIBRARY_PAUSED_KEY, &paused).await?;
    runtime.queue.wake();
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    build_status(
        &state.store,
        &models_dir,
        &catalog,
        &runtime.queue,
        DEFAULT_LIBRARY_ID,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies each command in `commands.rs` calls `only_main_window`, is in `commands.list`,
    /// is granted in `capabilities/main.json`, and is registered in `generate_handler!`.
    #[test]
    fn library_status_commands_are_wired_and_main_window_only() {
        let src = include_str!("commands.rs");
        let commands_list = include_str!("../../commands.list");
        let main_cap = include_str!("../../capabilities/main.json");
        let lib_rs = include_str!("../lib.rs");

        for cmd in ["library_status", "library_rescan", "library_set_paused"] {
            assert!(
                commands_list.lines().any(|l| l.trim() == cmd),
                "{cmd} missing from commands.list"
            );
            assert!(
                main_cap.contains(&format!("\"allow-{}\"", cmd.replace('_', "-"))),
                "{cmd} missing from capabilities/main.json"
            );
            assert!(
                lib_rs.contains(&format!("library::commands::{cmd}")),
                "{cmd} missing from generate_handler!"
            );
            let fn_pos = src
                .find(&format!("pub async fn {cmd}"))
                .unwrap_or_else(|| panic!("{cmd} definition missing"));
            let body = &src[fn_pos..(fn_pos + 600).min(src.len())];
            assert!(
                body.contains("only_main_window(window.label())?;"),
                "{cmd} must check only_main_window first"
            );
        }
    }

    #[test]
    fn the_status_never_carries_the_engine_key() {
        let status = LibraryStatus {
            library_id: 1,
            model: super::super::LibraryModel::Ready {
                name: "embed".into(),
                size: 100,
                dev: false,
            },
            reranker: super::super::LibraryModel::NotOffered,
            folders: Vec::new(),
            state: super::super::LibraryState::Idle,
            done: 0,
            total: 0,
            passages: 0,
            last_checked_at: None,
            cannot_start: false,
        };
        let json = serde_json::to_string(&status).expect("json");
        assert!(!json.contains("apiKey"));
        assert!(!json.contains("api_key"));
    }

    /// T27: verifies no library source module logs passages, queries, file names, paths, or keys.
    #[test]
    fn library_logs_hold_no_passage_query_file_name_path_or_key() {
        let sources = [
            ("mod.rs", include_str!("mod.rs")),
            ("models.rs", include_str!("models.rs")),
            ("engine.rs", include_str!("engine.rs")),
            ("read.rs", include_str!("read.rs")),
            ("index.rs", include_str!("index.rs")),
            ("queue.rs", include_str!("queue.rs")),
            ("search.rs", include_str!("search.rs")),
            ("server.rs", include_str!("server.rs")),
            ("commands.rs", include_str!("commands.rs")),
            ("folders.rs", include_str!("folders.rs")),
            ("libraries.rs", include_str!("libraries.rs")),
            ("open.rs", include_str!("open.rs")),
        ];
        for (name, src) in sources {
            let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
            for line in prod.lines() {
                let trimmed = line.trim();
                if trimmed.contains("tracing::") {
                    for forbidden in [
                        "passage",
                        "query",
                        "rel_path",
                        "folder_path",
                        "api_key",
                        "text =",
                    ] {
                        assert!(
                            !trimmed.contains(forbidden),
                            "{name} tracing line must not log {forbidden}: {trimmed}"
                        );
                    }
                }
            }
        }
    }
}
