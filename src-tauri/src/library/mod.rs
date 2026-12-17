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

/// Stops both library engines and shuts down the background queue (called on quit / update).
pub async fn stop_all(app: &AppHandle) {
    if let Some(q) = app.try_state::<Arc<queue::Queue>>() {
        q.shutdown();
    }
    if let Some(engines) = app.try_state::<Arc<engine::LibraryEngines>>() {
        engines.stop_all().await;
    }
}
