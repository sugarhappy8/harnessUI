//! Speaking instead of typing (0.4.0, roadmap B2 step 1): a microphone button and a
//! hold-to-talk key in the chat box and in Voice, and *Turn into text* on audio files attached
//! in the chat. The webview records; this turns the audio into text on this computer.
//!
//! - [`engine`]: the dictation engine, a third managed `llama-server` running the speech
//!   model. It starts on first use, goes on the graphics card only when it fits beside the chat
//!   model, gives way to a chat model's load and to a Studio job, stops after five minutes
//!   unused, and is started again once after a crash.
//! - [`transcribe`]: what is done with the audio: size limits, reading an attached file in
//!   memory, silence, pieces of at most 30 seconds, and the text.
//! - [`models`]: the speech model: what the catalog offers, its download, knowing it is on this
//!   computer, its files kept safe from deletes, and its removal.
//! - [`commands`]: the commands, each for the main window alone.
//! - [`dto`]: the shapes the webview reads (`src/lib/dictate/types.ts`).
//! - [`errors`]: every sentence a dictation error shows.
//!
//! **Privacy.** The audio and the words heard never reach a file, a log line, an error or an
//! event. The microphone is opened by the webview only while the person records; this side
//! never asks for it.

pub mod commands;
pub mod dto;
pub mod engine;
pub mod errors;
pub mod file;
pub mod live;
pub mod models;
pub mod quit;
pub mod subtitles;
pub mod transcribe;

use std::sync::Arc;

use tauri::{AppHandle, Manager};

use engine::DictateEngine;

/// Stops the dictation engine: when the app quits, and before an update is installed.
pub async fn stop(app: &AppHandle) {
    if let Some(sessions) = app.try_state::<live::LiveSessions>() {
        sessions.cancel_all();
    }
    if let Some(engine) = app.try_state::<Arc<DictateEngine>>() {
        engine.stop().await;
    }
}

/// As the app quits: the dictation engine starts nothing new from now on.
pub fn hold_starts_for_good(app: &AppHandle) {
    if let Some(engine) = app.try_state::<Arc<DictateEngine>>() {
        engine.hold_starts_for_good();
    }
}

/// Before an update is installed: the dictation engine starts nothing new while the returned
/// guard lives. `None` while the app is still starting.
pub fn hold_starts(app: &AppHandle) -> Option<engine::StartsHeld> {
    app.try_state::<Arc<DictateEngine>>()
        .map(|engine| engine.hold_starts())
}

/// The dictation engine gives way: a chat model's load and a Studio job call this before they
/// read the graphics card. An engine on the card is stopped; one on the processor is left.
pub async fn stop_if_on_card(app: &AppHandle) {
    if let Some(engine) = app.try_state::<Arc<DictateEngine>>() {
        engine.stop_if_on_card().await;
    }
}
