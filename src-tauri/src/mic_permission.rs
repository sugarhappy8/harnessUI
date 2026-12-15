//! Who may use the microphone (0.4.0) and camera (0.6.0 Connect QR scanning).
//!
//! - **The microphone, for the main window's own page** (the bundled frontend, or the Vite
//!   dev server in a debug build, as `navigation::is_allowed` says): allowed.
//! - **The camera, for the main window's own page ONLY while a Connect QR scan window is open**
//!   (opened by `connect_scan_begin`, at most 5 minutes, closed by `connect_scan_end`): allowed.
//! - **Microphone or camera anywhere else** (overlay, indicator, foreign page, or camera outside
//!   an active scan window): explicitly denied.
//! - **Anything else** (location, ...): the webview's own default.

use tauri::webview::{PermissionKind, PermissionResponse};
use url::Url;

/// The answer to a webview's request for `kind`: the main window's (`main`) page at `url`.
/// `camera_scan_open` is true only while Connect's `ScanGate` has an active 5-minute window.
pub fn answer(
    main: bool,
    kind: PermissionKind,
    url: Option<&Url>,
    dev: bool,
    camera_scan_open: bool,
) -> PermissionResponse {
    let main_own_page = main && url.is_some_and(|u| crate::navigation::is_allowed(u, dev));
    match kind {
        PermissionKind::Microphone if main_own_page => PermissionResponse::Allow,
        PermissionKind::Microphone => PermissionResponse::Deny,
        PermissionKind::Camera if main_own_page && camera_scan_open => PermissionResponse::Allow,
        PermissionKind::Camera => PermissionResponse::Deny,
        _ => PermissionResponse::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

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
                allowed(answer(true, mic(), Some(&url(page)), false, false)),
                "{page}"
            );
        }
        let dev = url("http://localhost:1420/");
        assert!(allowed(answer(true, mic(), Some(&dev), true, false)));
        assert!(denied(answer(true, mic(), Some(&dev), false, false)));
    }

    #[test]
    fn nothing_else_gets_the_microphone() {
        let mic = || PermissionKind::Microphone;
        let app = url("tauri://localhost/index.html");
        assert!(
            denied(answer(false, mic(), Some(&app), false, false)),
            "overlay"
        );
        assert!(
            denied(answer(true, mic(), None, false, false)),
            "no page yet"
        );
        for page in [
            "https://example.com/",
            "http://127.0.0.1:1420/",
            "http://tauri.localhost:8080/",
        ] {
            assert!(
                denied(answer(true, mic(), Some(&url(page)), true, false)),
                "{page}"
            );
        }
    }

    #[test]
    fn camera_is_allowed_only_while_scanning() {
        let app = url("tauri://localhost/index.html");
        assert!(denied(answer(
            true,
            PermissionKind::Camera,
            Some(&app),
            false,
            false
        )));
        assert!(allowed(answer(
            true,
            PermissionKind::Camera,
            Some(&app),
            false,
            true
        )));
    }

    #[test]
    fn camera_is_denied_to_other_pages_and_windows() {
        let app = url("tauri://localhost/index.html");
        assert!(denied(answer(
            false,
            PermissionKind::Camera,
            Some(&app),
            false,
            true
        )));
        assert!(denied(answer(
            true,
            PermissionKind::Camera,
            None,
            false,
            true
        )));
        for page in [
            "https://example.com/",
            "http://127.0.0.1:1420/",
            "http://tauri.localhost:8080/",
        ] {
            assert!(
                denied(answer(
                    true,
                    PermissionKind::Camera,
                    Some(&url(page)),
                    true,
                    true
                )),
                "{page}"
            );
        }
    }

    #[test]
    fn camera_permission_ends_after_five_minutes() {
        let gate = crate::connect::scan::ScanGate::new();
        let app = url("tauri://localhost/index.html");
        let t0 = Instant::now();
        gate.begin_at(t0);

        assert!(allowed(answer(
            true,
            PermissionKind::Camera,
            Some(&app),
            false,
            gate.is_open_at(t0 + Duration::from_secs(299))
        )));
        assert!(denied(answer(
            true,
            PermissionKind::Camera,
            Some(&app),
            false,
            gate.is_open_at(t0 + Duration::from_secs(300))
        )));
    }

    #[test]
    fn other_kinds_keep_the_webviews_default() {
        let app = url("tauri://localhost/index.html");
        assert!(matches!(
            answer(true, PermissionKind::Geolocation, Some(&app), false, false),
            PermissionResponse::Default
        ));
    }
}
