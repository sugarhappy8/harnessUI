//! 0.5.0 A1.2: the system box shown when the chat database can't be opened at start-up.
//!
//! The box appears before any window or webview exists, so its words are Rust constants
//! here rather than in `src/lib/words.ts` (as `attention.rs` does for system notices).
//! Everything that decides what the box says and what a button does is pure and tested;
//! [`show`] is the thin Tauri glue.

use store::{MigrationError, StoreError};
use tauri::AppHandle;
use tauri_plugin_dialog::{
    DialogExt, MessageDialogButtons, MessageDialogKind, MessageDialogResult,
};

pub const TITLE: &str = "harnessUI can't open your chats";
pub const BODY_CANNOT_OPEN: &str = "harnessUI could not open the file that holds your chats, so \
    it can't start. Your chats have not been deleted. Try again, or open the logs folder to see \
    what went wrong. If it keeps happening, open an issue on GitHub and attach the newest log \
    file.";
pub const BODY_TOO_NEW: &str = "Your chats were saved by a newer version of harnessUI, and this \
    version can't read them. Nothing was changed. Install the newest version from harnessui.site \
    to open them.";
pub const TRY_AGAIN: &str = "Try again";
pub const OPEN_LOGS: &str = "Open logs folder";
pub const QUIT: &str = "Quit";

/// Why the database could not be opened, as far as the box is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A newer version of the app wrote the database; this one can't read it.
    TooNew,
    /// Anything else: the file is missing, locked, damaged, or an upgrade failed.
    CannotOpen,
}

/// What the person chose in the box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    TryAgain,
    OpenLogs,
    Quit,
}

/// Managed while the box is open, in place of the app's state: no window and no other
/// state exists, and the single-instance callback leaves the box alone (lib.rs).
pub struct StartupFailed;

/// `TooNew` only for a database a newer app version wrote; every other failure is
/// `CannotOpen`.
pub fn classify(err: &StoreError) -> Kind {
    match err {
        StoreError::Migration(e) if matches!(**e, MigrationError::TooNew { .. }) => Kind::TooNew,
        _ => Kind::CannotOpen,
    }
}

/// The text of the box.
pub fn body(kind: Kind) -> &'static str {
    match kind {
        Kind::TooNew => BODY_TOO_NEW,
        Kind::CannotOpen => BODY_CANNOT_OPEN,
    }
}

/// The buttons of the box. A database from a newer version gets no Try again: trying again
/// can't help until a newer app is installed.
pub fn buttons(kind: Kind) -> MessageDialogButtons {
    match kind {
        Kind::TooNew => MessageDialogButtons::OkCancelCustom(OPEN_LOGS.into(), QUIT.into()),
        Kind::CannotOpen => {
            MessageDialogButtons::YesNoCancelCustom(TRY_AGAIN.into(), OPEN_LOGS.into(), QUIT.into())
        }
    }
}

/// The choice a result of the box stands for. The dialog plugin reports a custom button by
/// its label on every desktop system; anything else (Quit, a closed box, an unknown result)
/// ends the app.
pub fn choice(result: &MessageDialogResult) -> Choice {
    match result {
        MessageDialogResult::Custom(label) if label == TRY_AGAIN => Choice::TryAgain,
        MessageDialogResult::Custom(label) if label == OPEN_LOGS => Choice::OpenLogs,
        _ => Choice::Quit,
    }
}

/// Shows the box and acts on the choice: Try again restarts the app, Open logs folder opens
/// the logs folder and shows the box again, and Quit (or closing the box) ends the app with
/// exit code 1. Returns at once: setup runs on the main thread, where the dialog plugin's
/// `blocking_show` must not be used.
pub fn show(app: &AppHandle, kind: Kind) {
    let handle = app.clone();
    app.dialog()
        .message(body(kind))
        .title(TITLE)
        .kind(MessageDialogKind::Error)
        .buttons(buttons(kind))
        .show_with_result(move |result| {
            let picked = choice(&result);
            tracing::info!(?kind, choice = ?picked, "start-up box answered");
            match picked {
                // Runs the plugins' clean-up first, which lets go of the single-instance
                // lock, then starts a fresh copy of the app.
                Choice::TryAgain => handle.restart(),
                Choice::OpenLogs => {
                    if let Err(e) = crate::logging::open_logs_dir(&handle) {
                        tracing::warn!("could not open the logs folder: {e}");
                    }
                    show(&handle, kind);
                }
                Choice::Quit => handle.exit(1),
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_words() -> [&'static str; 6] {
        [
            TITLE,
            BODY_CANNOT_OPEN,
            BODY_TOO_NEW,
            TRY_AGAIN,
            OPEN_LOGS,
            QUIT,
        ]
    }

    #[test]
    fn too_new_gets_its_own_words() {
        let err = StoreError::Migration(Box::new(MigrationError::TooNew { found: 6, known: 5 }));
        assert_eq!(classify(&err), Kind::TooNew);
        assert!(body(Kind::TooNew).contains("newer version"));
        assert!(matches!(
            buttons(Kind::TooNew),
            MessageDialogButtons::OkCancelCustom(ref open, ref quit)
                if open == OPEN_LOGS && quit == QUIT
        ));
        // The newer-version box offers no Try again: trying again can't help.
        assert_ne!(body(Kind::TooNew), body(Kind::CannotOpen));
    }

    #[test]
    fn other_failures_get_the_general_words() {
        let failures = [
            StoreError::Io(std::io::Error::other("is a directory")),
            StoreError::Corrupt("file is not a database".into()),
        ];
        for err in &failures {
            assert_eq!(classify(err), Kind::CannotOpen, "{err}");
        }
        assert_eq!(body(Kind::CannotOpen), BODY_CANNOT_OPEN);
        assert_eq!(body(Kind::TooNew), BODY_TOO_NEW);
        assert!(matches!(
            buttons(Kind::CannotOpen),
            MessageDialogButtons::YesNoCancelCustom(ref again, ref open, ref quit)
                if again == TRY_AGAIN && open == OPEN_LOGS && quit == QUIT
        ));
    }

    #[test]
    fn buttons_map_to_choices() {
        let custom = |s: &str| MessageDialogResult::Custom(s.to_string());
        assert_eq!(choice(&custom("Try again")), Choice::TryAgain);
        assert_eq!(choice(&custom("Open logs folder")), Choice::OpenLogs);
        assert_eq!(choice(&custom(TRY_AGAIN)), Choice::TryAgain);
        assert_eq!(choice(&custom(OPEN_LOGS)), Choice::OpenLogs);
        // Quit, a closed box and anything unknown all end the app.
        assert_eq!(choice(&custom("Quit")), Choice::Quit);
        assert_eq!(choice(&MessageDialogResult::Cancel), Choice::Quit);
        assert_eq!(choice(&MessageDialogResult::No), Choice::Quit);
        assert_eq!(choice(&custom("x")), Choice::Quit);
    }

    #[test]
    fn words_are_plain_and_complete() {
        for word in all_words() {
            assert!(!word.trim().is_empty(), "a word is empty");
            assert!(!word.contains("  "), "{word:?} has a double space");
            for banned in ["SQLite", "schema", "migration", "{", "Ctrl+"] {
                assert!(
                    !word.to_lowercase().contains(&banned.to_lowercase()),
                    "{word:?} contains {banned:?}"
                );
            }
        }
        for body in [BODY_CANNOT_OPEN, BODY_TOO_NEW] {
            assert!(
                body.ends_with('.'),
                "{body:?} does not end with a full stop"
            );
        }
        // The three button labels are different, so a result names one button.
        assert_ne!(TRY_AGAIN, OPEN_LOGS);
        assert_ne!(OPEN_LOGS, QUIT);
        assert_ne!(TRY_AGAIN, QUIT);
    }
}
