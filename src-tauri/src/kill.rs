//! Kill one running command without stopping the turn (0.4.0 A6).
//!
//! Each call the chat's own tool host runs gets a token of its own, a child of the token
//! the turn gives the call. The button on a running terminal card cancels that one token:
//! the command's process tree ends, the tool returns its normal result ("Stopped by the
//! user ..."), and the turn goes on. Stop cancels the turn's token, so every call.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mcp_host::{Content, ToolOutput};
use tauri::State;
use tokio_util::sync::CancellationToken;

use crate::error::AppResult;

/// The line the model reads after a command was ended with the button.
pub const KILLED_NOTE: &str = "[You ended this command with its Stop this command button. Only the command was stopped; the turn goes on. Do not run it again unless the user asks.]";

/// The running calls of the chats' own turns, by chat and call id.
#[derive(Default)]
pub struct CallKills(Arc<Mutex<HashMap<(i64, String), CancellationToken>>>);

/// Removes its call from [`CallKills`] when dropped.
pub struct KillGuard {
    calls: Arc<Mutex<HashMap<(i64, String), CancellationToken>>>,
    key: (i64, String),
}

impl Drop for KillGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.calls.lock() {
            map.remove(&self.key);
        }
    }
}

impl CallKills {
    /// Registers the token of call `call_id` of `chat_id`; the guard removes it on drop.
    pub fn register(&self, chat_id: i64, call_id: &str, token: CancellationToken) -> KillGuard {
        let key = (chat_id, call_id.to_owned());
        if let Ok(mut map) = self.0.lock() {
            map.insert(key.clone(), token);
        }
        KillGuard {
            calls: self.0.clone(),
            key,
        }
    }

    /// Cancels that one call. True when a running call was found.
    pub fn kill(&self, chat_id: i64, call_id: &str) -> bool {
        let token = self
            .0
            .lock()
            .ok()
            .and_then(|map| map.get(&(chat_id, call_id.to_owned())).cloned());
        match token {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }
}

/// Tells the model, on a result that ended because of the button, that only the command was
/// stopped. The result stays an error (the card shows it as stopped, not as a mistake).
pub fn note_killed(out: &mut ToolOutput) {
    out.content.push(Content::Text {
        text: KILLED_NOTE.to_owned(),
    });
    if let Some(full) = out.full_text.as_mut() {
        full.push('\n');
        full.push_str(KILLED_NOTE);
    }
}

/// Ends one running command of a chat. False (not an error) when none runs under that id:
/// it finished first, or it still waits for approval.
#[tauri::command]
pub fn kill_command(
    window: tauri::WebviewWindow,
    state: State<'_, CallKills>,
    chat_id: i64,
    call_id: String,
) -> AppResult<bool> {
    crate::commands::only_main_window(window.label())?;
    Ok(state.kill(chat_id, &call_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kill_cancels_only_that_call() {
        let kills = CallKills::default();
        let parent = CancellationToken::new();
        let (a, b) = (parent.child_token(), parent.child_token());
        let _ga = kills.register(1, "a", a.clone());
        let _gb = kills.register(1, "b", b.clone());
        assert!(kills.kill(1, "a"));
        assert!(a.is_cancelled());
        assert!(!b.is_cancelled());
        assert!(!parent.is_cancelled());
    }

    #[test]
    fn a_dropped_guard_unregisters() {
        let kills = CallKills::default();
        let token = CancellationToken::new();
        let guard = kills.register(1, "a", token.clone());
        drop(guard);
        assert!(!kills.kill(1, "a"));
        assert!(!token.is_cancelled());
    }

    #[test]
    fn the_same_call_id_in_another_chat_is_not_touched() {
        let kills = CallKills::default();
        let (one, two) = (CancellationToken::new(), CancellationToken::new());
        let _g1 = kills.register(1, "a", one.clone());
        let _g2 = kills.register(2, "a", two.clone());
        assert!(kills.kill(2, "a"));
        assert!(two.is_cancelled());
        assert!(!one.is_cancelled());
        assert!(!kills.kill(3, "a"));
    }

    #[test]
    fn a_turn_stop_still_reaches_a_registered_call() {
        let kills = CallKills::default();
        let parent = CancellationToken::new();
        let token = parent.child_token();
        let _g = kills.register(1, "a", token.clone());
        parent.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn the_note_reaches_the_model_and_the_card() {
        let mut out = ToolOutput::error("Stopped by the user");
        out.full_text = Some("Stopped by the user\nlong".to_owned());
        note_killed(&mut out);
        assert!(out.is_error);
        assert_eq!(out.content.len(), 2);
        assert!(out.full_text.unwrap().ends_with(KILLED_NOTE));
        assert!(!KILLED_NOTE.contains('!'));
    }

    #[test]
    fn the_command_is_for_the_main_window_only() {
        assert!(include_str!("../capabilities/main.json").contains("\"allow-kill-command\""));
        for other in [
            include_str!("../capabilities/overlay.json"),
            include_str!("../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("kill"));
        }
        assert!(
            include_str!("../commands.list")
                .lines()
                .any(|l| l.trim() == "kill_command")
        );
        assert!(include_str!("lib.rs").contains("kill::kill_command,"));
        let body = include_str!("kill.rs")
            .split_once("pub fn kill_command(")
            .unwrap()
            .1;
        let body = body.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }

    #[test]
    fn the_webview_uses_this_name() {
        assert!(
            include_str!("../../src/lib/ipc.ts")
                .contains("invoke<boolean>(\"kill_command\", { chatId, callId })")
        );
    }
}
