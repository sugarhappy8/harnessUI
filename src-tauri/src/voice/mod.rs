//! Voice (0.3.0): speech from local voice models (`docs/dev/0.3.0/voice-design.md`).
//!
//! - [`engine`]: the voice engine, Voice's own `llama-server` beside the chat model's. It
//!   starts on first use, goes on the graphics card only when it fits beside the chat model,
//!   gives way to a chat model's load and to a Studio job, stops when it was not used for a
//!   while, and is started again once after a crash.
//! - [`prefs`]: Voice's settings, one saved setting with a version.
//! - [`clips`]: clips, a text spoken in a voice and kept as a WAV file in the Voice folder,
//!   made one at a time in the background.
//! - [`speak`]: read aloud, a text spoken and handed back, with nothing kept.
//! - [`dto`]: the shapes the webview reads (`src/components/voice/types.ts`).
//! - [`errors`]: every sentence a Voice error shows.
//! - [`import`]: a person's own voice model files: what they are, and adding them, copied into
//!   the models folder or used where they are.
//! - [`commands`]: the commands, each for the main window alone.
//! - [`models`]: the voice models: the installed list and the catalog's suggestions, a
//!   suggested model's download, its first load and its delete.
//! - [`search`]: voice models on Hugging Face: the search, a repository's page with its pairs
//!   of files, and their download.
//! - [`voices`]: making a voice from a person's recordings, and the person's voices: their
//!   list, rename, delete and reference recording.
//!
//! **Privacy.** The text to speak, a voice's name, a transcript and the path of a person's
//! file never reach a log line, an error or an event: things are named by id, and a model's
//! files by their file names.

pub mod book_export;
pub mod books;
pub mod clips;
pub mod commands;
pub mod dto;
pub mod engine;
pub mod errors;
pub mod import;
pub mod models;
pub mod owner;
pub mod prefs;
pub mod search;
pub mod speak;
pub mod voices;

/// Both halves of Voice checked against `src/components/voice/contract.json` (Task X1).
#[cfg(test)]
#[path = "contract_tests.rs"]
mod contract_tests;

/// The preview harness's mock says the backend's words for each Voice error (Task WW1).
#[cfg(test)]
#[path = "mock_words_tests.rs"]
mod mock_words_tests;

/// Both halves of Voice joined on the real engine, behind `llama_voice.rs`'s env vars (Task X1).
#[cfg(test)]
#[path = "join_tests.rs"]
mod join_tests;

use std::sync::Arc;

use tauri::{AppHandle, Manager};

use engine::VoiceEngine;

/// Stops the voice engine: when the app quits, and before an update is installed. It starts
/// again at its next use. Without an engine (the app is still starting) there is nothing to
/// stop.
pub async fn stop(app: &AppHandle) {
    if let Some(engine) = app.try_state::<Arc<VoiceEngine>>() {
        engine.stop().await;
    }
}

/// As the app quits, ahead of everything that waits there and of [`stop`] (Task RW1): the
/// voice engine starts nothing new from now on, so a clip that waited its turn, or a read
/// aloud, starts no `llama-server` while the app ends. Nothing while the app is still starting
/// (no engine yet).
pub fn hold_starts_for_good(app: &AppHandle) {
    if let Some(engine) = app.try_state::<Arc<VoiceEngine>>() {
        engine.hold_starts_for_good();
    }
}

/// Before an update is installed, ahead of [`stop`]: the voice engine starts nothing new
/// while the returned guard lives, so a read-aloud pressed meanwhile starts no
/// `llama-server` from the folder the installer replaces (it is refused as the stop refuses
/// the requests that wait). Dropped, when the install failed or was given up, the engine
/// starts again at its next use. `None` while the app is still starting (no engine yet).
pub fn hold_starts(app: &AppHandle) -> Option<engine::StartsHeld> {
    app.try_state::<Arc<VoiceEngine>>()
        .map(|engine| engine.hold_starts())
}

/// The voice engine gives way: a chat model's load calls this before it reads the graphics
/// card, and a Studio job on this computer once the card is its own. An engine on the card is
/// stopped (it starts again at its next use, placed afresh); one on the processor is left
/// running. It cannot fail, and it takes no longer than the stop.
pub async fn stop_if_on_card(app: &AppHandle) {
    if let Some(engine) = app.try_state::<Arc<VoiceEngine>>() {
        engine.stop_if_on_card().await;
    }
}
