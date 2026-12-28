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
    /// Only the words that are new since the last event: the windows add them up.
    pub text: String,
}

struct SessionEntry<T> {
    owner: &'static str,
    value: T,
}

struct SessionRegistry<T> {
    sessions: HashMap<String, SessionEntry<T>>,
}

impl<T> Default for SessionRegistry<T> {
    fn default() -> Self {
        Self {
            sessions: HashMap::new(),
        }
    }
}

impl<T> SessionRegistry<T> {
    fn check_start_allowed(&self, owner: &'static str, id: &str) -> AppResult<()> {
        if let Some(existing) = self.sessions.get(id) {
            if existing.owner != owner {
                return Err(AppError::not_found("live speech session"));
            }
            return Ok(());
        }
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(AppError::bad_request("Too many live speech sessions open."));
        }
        Ok(())
    }

    fn insert_owned(&mut self, owner: &'static str, id: String, value: T) -> AppResult<Option<T>> {
        if let Some(existing) = self.sessions.get(&id)
            && existing.owner != owner
        {
            return Err(AppError::not_found("live speech session"));
        }
        Ok(self
            .sessions
            .insert(id, SessionEntry { owner, value })
            .map(|e| e.value))
    }

    fn get_mut_owned(&mut self, owner: &'static str, id: &str) -> AppResult<&mut T> {
        let entry = self
            .sessions
            .get_mut(id)
            .filter(|e| e.owner == owner)
            .ok_or_else(|| AppError::not_found("live speech session"))?;
        Ok(&mut entry.value)
    }

    fn remove_owned(&mut self, owner: &'static str, id: &str) -> AppResult<T> {
        let matches = self.sessions.get(id).is_some_and(|e| e.owner == owner);
        if !matches {
            return Err(AppError::not_found("live speech session"));
        }
        self.sessions
            .remove(id)
            .map(|e| e.value)
            .ok_or_else(|| AppError::not_found("live speech session"))
    }
}

struct ActiveSession {
    session: LiveSession,
    _lease: LiveLease,
}

/// Managed registry of active live transcription sessions.
#[derive(Default)]
pub struct LiveSessions {
    sessions: StdMutex<SessionRegistry<ActiveSession>>,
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
    /// owned by `target_window` (partial deltas return only to `target_window`).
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
            guard.check_start_allowed(target_window, &id)?;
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

        let active = ActiveSession {
            session,
            _lease: lease,
        };
        let previous = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            match guard.insert_owned(target_window, id, active) {
                Ok(prev) => prev,
                Err(err) => {
                    drop(guard);
                    return Err(err);
                }
            }
        };
        if let Some(old) = previous {
            old.session.cancel();
        }
        Ok(())
    }

    /// Opens a live WebSocket session on `engine` for `model` and registers it under `id`
    /// owned by the main window.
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

    /// Appends one chunk of 16 kHz mono 16-bit PCM to session `id` owned by `owner`.
    pub fn append_for_window(&self, owner: &'static str, id: &str, pcm: &[u8]) -> AppResult<()> {
        let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let active = guard.get_mut_owned(owner, id)?;
        if let Err(err) = active.session.append(pcm) {
            if let Ok(dropped) = guard.remove_owned(owner, id) {
                dropped.session.cancel();
            }
            return Err(live_error(err));
        }
        Ok(())
    }

    /// Appends one chunk of 16 kHz mono 16-bit PCM to main-window session `id`.
    #[allow(dead_code)]
    pub fn append(&self, id: &str, pcm: &[u8]) -> AppResult<()> {
        self.append_for_window(crate::MAIN_WINDOW, id, pcm)
    }

    /// Commits session `id` owned by `owner` and returns the cleaned final transcript.
    pub async fn commit_for_window(&self, owner: &'static str, id: &str) -> AppResult<String> {
        let active = {
            let mut guard = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove_owned(owner, id)?
        };
        let _lease = active._lease;
        active.session.commit().await.map_err(live_error)
    }

    /// Commits main-window session `id` and returns the cleaned final transcript.
    #[allow(dead_code)]
    pub async fn commit(&self, id: &str) -> AppResult<String> {
        self.commit_for_window(crate::MAIN_WINDOW, id).await
    }

    /// Cancels and removes session `id` if owned by `owner`.
    pub fn cancel_for_window(&self, owner: &'static str, id: &str) -> AppResult<()> {
        let active = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove_owned(owner, id)?;
        active.session.cancel();
        Ok(())
    }

    /// Cancels and removes main-window session `id` (no-op if already ended).
    #[allow(dead_code)]
    pub fn cancel(&self, id: &str) {
        let _ = self.cancel_for_window(crate::MAIN_WINDOW, id);
    }

    /// Cancels every open live session (called on app quit or speech model removal).
    pub fn cancel_all(&self) {
        let all: Vec<ActiveSession> = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .sessions
            .drain()
            .map(|(_, entry)| entry.value)
            .collect();
        for active in all {
            active.session.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_ownership_blocks_cross_window_overwrite_append_commit_and_cancel() {
        let mut reg = SessionRegistry::<String>::default();
        assert!(
            reg.check_start_allowed(crate::MAIN_WINDOW, "sess-1")
                .is_ok()
        );
        assert!(
            reg.insert_owned(crate::MAIN_WINDOW, "sess-1".into(), "audio-a".into())
                .unwrap()
                .is_none()
        );

        let hf = crate::handsfree::HANDSFREE_WINDOW;
        // Window B cannot start/overwrite Window A's session id.
        assert_eq!(
            reg.check_start_allowed(hf, "sess-1").unwrap_err().code,
            "not_found"
        );
        assert_eq!(
            reg.insert_owned(hf, "sess-1".into(), "audio-b".into())
                .unwrap_err()
                .code,
            "not_found"
        );
        // Window B cannot append, commit, or cancel Window A's session.
        assert_eq!(
            reg.get_mut_owned(hf, "sess-1").unwrap_err().code,
            "not_found"
        );
        assert_eq!(
            reg.remove_owned(hf, "sess-1").unwrap_err().code,
            "not_found"
        );

        // Window A's session remains intact and accessible only to Window A.
        reg.get_mut_owned(crate::MAIN_WINDOW, "sess-1")
            .unwrap()
            .push_str("+more");
        assert_eq!(
            reg.remove_owned(crate::MAIN_WINDOW, "sess-1").unwrap(),
            "audio-a+more"
        );
    }
}
