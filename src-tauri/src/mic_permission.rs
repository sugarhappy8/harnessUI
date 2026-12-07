//! Who may use the microphone (0.4.0, speaking instead of typing).
//!
//! The main window's own page asks for the microphone when the person presses the microphone
//! button (`src/lib/dictate/recorder.ts`). WebView2 on Windows would otherwise show its own
//! "allow this site" prompt on top of the system's, and WKWebView on macOS grants every page
//! the microphone when the app sets no handler. So the app answers itself:
//!
//! - **The microphone, for the main window's own page** (the bundled frontend, or the Vite
//!   dev server in a debug build, as `navigation::is_allowed` says): allowed. The system's own
//!   privacy switch still applies (Windows Settings, the macOS prompt that names
//!   `NSMicrophoneUsageDescription` in `src-tauri/Info.plist`).
//! - **The microphone, anywhere else** (the overlay, the indicator, a page that is not the
//!   app's): refused.
//! - **Anything else** (camera, location, ...): the webview's own default.
//!
//! An artifact preview's frame never gets the microphone: it is a cross-origin, sandboxed
//! frame with no `allow="microphone"`, which the webview refuses before asking the app.

use tauri::webview::{PermissionKind, PermissionResponse};
use url::Url;

/// The answer to a webview's request for `kind`: the main window's (`main`) page at `url`.
pub fn answer(
    main: bool,
    kind: PermissionKind,
    url: Option<&Url>,
    dev: bool,
) -> PermissionResponse {
    match kind {
        PermissionKind::Microphone
            if main && url.is_some_and(|u| crate::navigation::is_allowed(u, dev)) =>
        {
            PermissionResponse::Allow
        }
        PermissionKind::Microphone => PermissionResponse::Deny,
        _ => PermissionResponse::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    fn allowed(r: PermissionResponse) -> bool {
        matches!(r, PermissionResponse::Allow)
    }

    fn denied(r: PermissionResponse) -> bool {
        matches!(r, PermissionResponse::Deny)
    }

    #[test]
    fn the_main_windows_own_page_may_use_the_microphone() {
        let mic = || PermissionKind::Microphone;
        for page in [
            "tauri://localhost/index.html",
            "http://tauri.localhost/index.html",
            "https://tauri.localhost/",
        ] {
            assert!(
                allowed(answer(true, mic(), Some(&url(page)), false)),
                "{page}"
            );
        }
        let dev = url("http://localhost:1420/");
        assert!(allowed(answer(true, mic(), Some(&dev), true)));
        assert!(denied(answer(true, mic(), Some(&dev), false)));
    }

    #[test]
    fn nothing_else_gets_the_microphone() {
        let mic = || PermissionKind::Microphone;
        let app = url("tauri://localhost/index.html");
        assert!(denied(answer(false, mic(), Some(&app), false)), "overlay");
        assert!(denied(answer(true, mic(), None, false)), "no page yet");
        for page in [
            "https://example.com/",
            "http://127.0.0.1:1420/",
            "http://tauri.localhost:8080/",
        ] {
            assert!(
                denied(answer(true, mic(), Some(&url(page)), true)),
                "{page}"
            );
        }
    }

    #[test]
    fn other_kinds_keep_the_webviews_default() {
        let app = url("tauri://localhost/index.html");
        for kind in [PermissionKind::Camera, PermissionKind::Geolocation] {
            assert!(matches!(
                answer(true, kind, Some(&app), false),
                PermissionResponse::Default
            ));
        }
    }
}
