//! Ask my folder (0.6.5 C1): local document library, indexing queue, hybrid search,
//! optional reranking, built-in `library` tool server, and main-window commands.
//!
//! Privacy invariant: nothing in this module logs document passages, queries, file names,
//! folder paths, or engine API keys. Logs carry only counts, library/folder/doc ids, and
//! catalog model ids.

pub mod commands;
pub mod engine;
pub mod folders;
pub mod index;
pub mod libraries;
pub mod models;
pub mod open;
pub mod queue;
pub mod read;
pub mod search;
pub mod server;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

/// Main-window event fired when indexing progress or state changes (at most 4/sec).
pub const LIBRARY_CHANGED: &str = "library-changed";

/// Setting key storing whether background indexing is paused across all libraries.
pub const LIBRARY_PAUSED_KEY: &str = "library.paused";

/// Maximum passages indexed per library (spec 4.6).
pub const MAX_PASSAGES_PER_LIBRARY: u64 = 100_000;

/// Background indexing state reported to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LibraryState {
    Idle,
    Reading,
    WaitingForReply,
    Paused,
    NeedsModel,
}

/// Payload of the `"library-changed"` event sent to the main window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryChangedEvent {
    pub state: LibraryState,
    pub done: u64,
    pub total: u64,
    /// With `NeedsModel`: the model is there, but its engine could not start.
    #[serde(default)]
    pub cannot_start: bool,
}

/// Model availability state shown on Settings → Library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum LibraryModel {
    NotOffered,
    Offered { name: String, size: u64 },
    Downloading { pct: u8 },
    Ready { name: String, size: u64, dev: bool },
}

/// One watched folder row in `LibraryStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderRow {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub ready: u64,
    pub skipped: u64,
    pub failed: u64,
    pub missing: bool,
}

/// Full status returned by `library_status`, `library_rescan`, and `library_set_paused`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryStatus {
    pub library_id: i64,
    pub model: LibraryModel,
    pub reranker: LibraryModel,
    pub folders: Vec<FolderRow>,
    pub state: LibraryState,
    pub done: u64,
    pub total: u64,
    pub passages: u64,
    pub last_checked_at: Option<i64>,
    /// See [`LibraryChangedEvent::cannot_start`].
    #[serde(default)]
    pub cannot_start: bool,
}

/// One skipped or failed file row returned by `library_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryFile {
    pub doc_id: i64,
    pub folder_name: String,
    pub rel_path: String,
    pub kind: String,
    pub state: String,
    pub reason: Option<String>,
}

/// Result of `library_add_folder` (or `None` when the folder picker was cancelled).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddFolderResult {
    pub added: bool,
    pub refused: Option<String>,
}

/// Result of `library_create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedLibrary {
    pub id: i64,
}

/// Stops any library engine currently using the graphics card so a chat load or Studio job
/// gets full VRAM (matches `voice::stop_if_on_card` and `dictate::stop_if_on_card`).
pub async fn stop_if_on_card(app: &AppHandle) {
    if let Some(engines) = app.try_state::<Arc<engine::LibraryEngines>>() {
        engines.stop_if_on_card().await;
    }
}

/// A download of one file from `repo` finished: when it is a library model, it is recorded and
/// reading goes on at once, whether or not the Library page is open.
pub async fn file_downloaded(app: &AppHandle, catalog: &::models::catalog::Catalog, repo: &str) {
    let Some(state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    let models_dir = crate::hub::models_dir(app).await;
    match models::record_downloaded(&state.store, &models_dir, catalog, repo).await {
        Ok(true) => {
            if let Some(queue) = app.try_state::<Arc<queue::Queue>>() {
                queue.wake();
            }
        }
        Ok(false) => {}
        Err(e) => tracing::warn!(code = %e.code, "a library model could not be recorded"),
    }
}

/// While it lives, the library starts no engine and reads no files ([`hold_starts`]).
#[must_use = "the library is held only while this lives"]
pub struct Held {
    // In this order: the queue goes on once the engines may start again.
    _engines: Option<[engine::StartsHeld; 2]>,
    _queue: Option<queue::Held>,
}

/// Before an update is installed or a restore restarts the app, ahead of [`stop`]: the library
/// starts nothing new while the returned guard lives. Dropped (the install failed), it goes on
/// by itself.
pub fn hold_starts(app: &AppHandle) -> Held {
    Held {
        _engines: app
            .try_state::<Arc<engine::LibraryEngines>>()
            .map(|engines| engines.hold_starts()),
        _queue: app
            .try_state::<Arc<queue::Queue>>()
            .map(|queue| queue.hold()),
    }
}

/// As the app quits: the library engines start nothing new from now on.
pub fn hold_starts_for_good(app: &AppHandle) {
    if let Some(engines) = app.try_state::<Arc<engine::LibraryEngines>>() {
        engines.hold_starts_for_good();
    }
}

/// Stops both library engines. They start again at their next use.
pub async fn stop(app: &AppHandle) {
    if let Some(engines) = app.try_state::<Arc<engine::LibraryEngines>>() {
        engines.stop_all().await;
    }
}

/// Stops both library engines and shuts down the background queue for good (called on quit).
pub async fn stop_all(app: &AppHandle) {
    if let Some(q) = app.try_state::<Arc<queue::Queue>>() {
        q.shutdown();
    }
    stop(app).await;
}
