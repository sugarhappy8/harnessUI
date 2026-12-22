//! Unsaved-transcript quit guard (0.7.0 C12).
//!
//! Mirrors `studio::quit`: while the Transcribe view holds an unsaved transcript, the webview
//! calls `dictate_hold_quit(true)`. Closing the main window or quitting without an explicit exit
//! code emits [`QUIT_REQUESTED_EVENT`] so the user can save first or choose *Quit anyway*
//! (`dictate_quit_now`, which releases the hold and calls `app.exit(0)`).

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};

/// Event sent to the main window when the user tries to quit with an unsaved transcript.
pub const QUIT_REQUESTED_EVENT: &str = "dictate-quit-requested";

/// Managed state tracking whether the webview holds an unsaved transcript.
#[derive(Default)]
pub struct QuitHold(AtomicBool);

impl QuitHold {
    pub fn set(&self, held: bool) {
        self.0.store(held, Ordering::SeqCst);
    }

    pub fn is_held(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Closing the main window or quitting without an exit code asks while a transcript is unsaved.
pub fn ask_before_quit(unsaved: bool, exit_code: Option<i32>) -> bool {
    unsaved && exit_code.is_none()
}

/// Returns `true` if quit/close should be prevented after notifying the main window.
pub fn hold_back(app: &AppHandle, exit_code: Option<i32>) -> bool {
    let unsaved = app
        .try_state::<QuitHold>()
        .is_some_and(|hold| hold.is_held());
    if !ask_before_quit(unsaved, exit_code) {
        return false;
    }
    if let Err(e) = app.emit_to(crate::MAIN_WINDOW, QUIT_REQUESTED_EVENT, ()) {
        tracing::warn!("the question about an unsaved transcript was not sent: {e}");
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsaved_transcript_asks_unless_exiting_with_code() {
        assert!(ask_before_quit(true, None));
        assert!(!ask_before_quit(false, None));
        assert!(!ask_before_quit(true, Some(0)));
        assert!(!ask_before_quit(false, Some(0)));
    }
}
