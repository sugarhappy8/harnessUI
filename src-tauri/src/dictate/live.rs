//! [0.6.0 D7.2] Live speech-to-text sessions over the speech engine's loopback WebSocket.
//!
//! Each session is keyed by a validated request id (`transcribe::valid_request_id`), holds a
//! [`LiveLease`] on [`DictateEngine`] so the engine does not idle-stop mid-utterance, forwards
//! `LiveEvent::Delta` events to the main window as `dictate-live-delta`, and cleans up on commit,
//! cancel, or drop. Nothing writes audio or transcripts to disk or logs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex as StdMutex};

use runtime::llama::asr_live::{LiveError, LiveEvent, LiveSession};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use super::engine::{DictateEngine, LiveLease, ModelFiles};
use crate::error::{AppError, AppResult};

/// Main-window event emitted when live transcription receives partial words.
pub const LIVE_DELTA_EVENT: &str = "dictate-live-delta";

/// Maximum concurrent live sessions (guards memory even if the webview misbehaves).
const MAX_SESSIONS: usize = 4;

/// Payload of [`LIVE_DELTA_EVENT`].
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveDelta {
    pub id: String,
    pub text: String,
}

struct ActiveSession {
    session: LiveSession,
    _lease: LiveLease,
}

/// Managed registry of active live transcription sessions.
#[derive(Default)]
pub struct LiveSessions {
    sessions: StdMutex<HashMap<String, ActiveSession>>,
}

fn live_error(err: LiveError) -> AppError {
    let code = match &err {
        LiveError::ChunkTooLarge => "dictate_live_chunk_too_large",
        LiveError::SessionTooLong => "dictate_live_session_too_long",
        LiveError::ConnectTimeout | LiveError::IdleTimeout => "dictate_live_timeout",
        LiveError::Unauthorized | LiveError::InvalidKey | LiveError::NotLoopback => {
            "dictate_live_refused"
        }
        LiveError::Server(_) => "dictate_live_unsupported",
        LiveError::Transport(_) => "dictate_live_closed",
    };
    AppError::new(
        code,
        "Live words stopped; falling back to the full recording.",
        "Speak again, or wait a moment for the full text.",
        err.to_string(),
    )
}

impl LiveSessions {
    /// Opens a live WebSocket session on `engine` for `model` and registers it under `id`,
    /// emitting partial deltas to `target_window`.
    pub async fn start_for_window(
        &self,
        app: &AppHandle,
        target_window: &'static str,
        engine: &Arc<DictateEngine>,
        model: &ModelFiles,
        id: String,
    ) -> AppResult<()> {
        {
            let guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            if guard.len() >= MAX_SESSIONS && !guard.contains_key(&id) {
                return Err(AppError::bad_request("Too many live speech sessions open."));
            }
        }
        let lease = engine.acquire_live(model).await?;
        let (delta_tx, mut delta_rx) = mpsc::unbounded_channel::<LiveEvent>();
        let session = LiveSession::connect(&lease.base_url, &lease.api_key, delta_tx)
            .await
            .map_err(live_error)?;

        let app_for_events = app.clone();
        let event_id = id.clone();
        tokio::spawn(async move {
            while let Some(LiveEvent::Delta(text)) = delta_rx.recv().await {
                let _ = app_for_events.emit_to(
                    target_window,
                    LIVE_DELTA_EVENT,
                    LiveDelta {
                        id: event_id.clone(),
                        text,
                    },
                );
            }
        });

        let previous = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(
                id,
                ActiveSession {
                    session,
                    _lease: lease,
                },
            )
        };
        if let Some(old) = previous {
            old.session.cancel();
        }
        Ok(())
    }

    /// Opens a live WebSocket session on `engine` for `model` and registers it under `id`.
    pub async fn start(
        &self,
        app: &AppHandle,
        engine: &Arc<DictateEngine>,
        model: &ModelFiles,
        id: String,
    ) -> AppResult<()> {
        self.start_for_window(app, crate::MAIN_WINDOW, engine, model, id)
            .await
    }

    /// Appends one chunk of 16 kHz mono 16-bit PCM to session `id`.
    pub fn append(&self, id: &str, pcm: &[u8]) -> AppResult<()> {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let active = guard
            .get_mut(id)
            .ok_or_else(|| AppError::not_found("live speech session"))?;
        if let Err(err) = active.session.append(pcm) {
            if let Some(dropped) = guard.remove(id) {
                dropped.session.cancel();
            }
            return Err(live_error(err));
        }
        Ok(())
    }

    /// Commits session `id` and returns the cleaned final transcript.
    pub async fn commit(&self, id: &str) -> AppResult<String> {
        let active = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard
                .remove(id)
                .ok_or_else(|| AppError::not_found("live speech session"))?
        };
        let _lease = active._lease;
        active.session.commit().await.map_err(live_error)
    }

    /// Cancels and removes session `id` (no-op if already ended).
    pub fn cancel(&self, id: &str) {
        let active = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        if let Some(active) = active {
            active.session.cancel();
        }
    }

    /// Cancels every open live session (called on app quit or speech model removal).
    pub fn cancel_all(&self) {
        let all: Vec<ActiveSession> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
            .map(|(_, s)| s)
            .collect();
        for active in all {
            active.session.cancel();
        }
    }
}
