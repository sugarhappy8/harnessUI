//! Single webview window builder shared by start-up (`create_windows`) and lazy windows
//! such as Quick ask (`quickask.rs`) so every window receives identical security guards
//! (navigation confinement, pop-up denial, permission rules, WebView2 switches, and proxy
//! routing; 0.7.0 C15.2a).

use std::sync::Arc;

use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

use crate::{MAIN_WINDOW, artifacts, connect, mic_permission, navigation, webview_net};

/// Pure security policy derived from a window label so unit tests can verify every
/// window's guards without creating a native window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowSecurityPolicy {
    /// Whether artifact sandbox iframes may navigate inside this window.
    pub allow_artifact_frames: bool,
    /// Whether microphone (and gated QR camera) permission prompts are permitted.
    pub allow_media_permissions: bool,
    /// Whether `window.open` / pop-ups are allowed (always false).
    pub allow_popups: bool,
}

impl WindowSecurityPolicy {
    /// Returns the security policy for window `label`. Only `main` allows artifact frames
    /// and the QR camera scan gate; `handsfree` also allows microphone permissions for live
    /// voice steering; every other window (`overlay`, `indicator`, `quickask`, or unknown)
    /// refuses all permissions and frames.
    pub fn for_label(label: &str) -> Self {
        let is_main = label == MAIN_WINDOW;
        let is_handsfree = label == crate::handsfree::HANDSFREE_WINDOW;
        Self {
            allow_artifact_frames: is_main,
            allow_media_permissions: is_main || is_handsfree,
            allow_popups: false,
        }
    }
}

/// Builds a webview window from its `tauri.conf.json` entry with every app security guard
/// attached (navigation filter, pop-up denial, permission handler, WebView2 switches, and
/// Linux loopback proxy URL).
pub fn build_webview_window(
    app: &AppHandle,
    config: &tauri::utils::config::WindowConfig,
    product_name: &str,
    proxy_port: Option<u16>,
    #[cfg(windows)] win_args: &str,
) -> tauri::Result<WebviewWindow> {
    let dev = cfg!(debug_assertions);
    let policy = WindowSecurityPolicy::for_label(&config.label);
    let is_main = config.label == MAIN_WINDOW;
    let scan_gate = app
        .try_state::<Arc<connect::ConnectState>>()
        .map(|c| c.scan_gate().clone());

    let mut builder = WebviewWindowBuilder::from_config(app, config)?
        .on_navigation(move |url| {
            navigation::is_allowed(url, dev)
                || (policy.allow_artifact_frames && artifacts::is_frame_navigation(url))
        })
        .on_new_window(|_url, _features| NewWindowResponse::Deny)
        .on_permission_request(move |webview, kind| {
            let scan_open = is_main
                && policy.allow_media_permissions
                && scan_gate.as_ref().is_some_and(|g| g.is_open());
            mic_permission::answer(
                policy.allow_media_permissions,
                kind,
                webview.url().ok().as_ref(),
                dev,
                scan_open,
            )
        });

    if config.label == MAIN_WINDOW {
        builder = builder.title(product_name).visible(false);
    }

    #[cfg(windows)]
    {
        builder = builder.additional_browser_args(win_args);
    }

    #[cfg(target_os = "linux")]
    if let Some(port) = proxy_port {
        builder = builder.proxy_url(webview_net::proxy_url_for(port));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = proxy_port;

    let window = builder.build()?;
    #[cfg(target_os = "macos")]
    if should_disable_webrtc_for_window(proxy_port)
        && !webview_net::macos::disable_window_webrtc(&window)
    {
        tracing::warn!(
            window = %config.label,
            "WebKit preferences did not expose _setPeerConnectionEnabled:"
        );
    }
    #[cfg(all(target_os = "linux", debug_assertions))]
    if let Some(port) = proxy_port {
        webview_net::allow_linux_dev_loopback(&window, port);
    }
    Ok(window)
}

/// Pure policy helper: every macOS webview window built while the loopback proxy is active
/// must disable WebRTC so UDP cannot bypass the refusing HTTP proxy.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn should_disable_webrtc_for_window(proxy_port: Option<u16>) -> bool {
    proxy_port.is_some()
}

/// Shared WebView environment computed once in `create_windows` and reused by every lazy
/// window (`quickask`, `handsfree`) so Windows WebView2 receives byte-for-byte identical
/// browser arguments (avoiding `HRESULT(0x8007139F)` / `ERROR_INVALID_STATE`).
#[derive(Debug, Clone)]
pub struct SharedWebviewEnv {
    pub proxy_port: Option<u16>,
    #[cfg(windows)]
    pub win_args: String,
}

/// Builds a lazy secondary window (`quickask`, `handsfree`) using the exact
/// [`SharedWebviewEnv`] recorded at startup (falling back to `Arc<WebviewNet>` if queried
/// before `create_windows` ran).
pub fn build_lazy_window(app: &AppHandle, label: &str) -> crate::error::AppResult<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == label)
        .cloned()
        .ok_or_else(|| {
            crate::error::AppError::internal(format!("{label} window missing from tauri.conf.json"))
        })?;
    let product_name = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| "harnessUI".to_string());
    let shared = app
        .try_state::<SharedWebviewEnv>()
        .map(|s| s.inner().clone());
    let proxy_port = shared.as_ref().map(|s| s.proxy_port).unwrap_or_else(|| {
        app.try_state::<Arc<webview_net::WebviewNet>>()
            .and_then(|n| n.port())
    });
    #[cfg(windows)]
    let win_args = match shared {
        Some(s) => s.win_args,
        None => {
            #[cfg(debug_assertions)]
            let smoke_port = std::env::var(crate::WINDOWS_SMOKE_CDP_PORT_ENV).ok();
            #[cfg(not(debug_assertions))]
            let smoke_port: Option<String> = None;
            crate::webview2_args_with_smoke_port(
                proxy_port,
                smoke_port.as_deref(),
                cfg!(debug_assertions),
            )
        }
    };
    build_webview_window(
        app,
        &config,
        &product_name,
        proxy_port,
        #[cfg(windows)]
        &win_args,
    )
    .map_err(|e| crate::error::AppError::internal(format!("could not create {label} window: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quickask_and_secondary_windows_refuse_frames_popups_and_permissions() {
        let main = WindowSecurityPolicy::for_label(MAIN_WINDOW);
        assert!(main.allow_artifact_frames);
        assert!(main.allow_media_permissions);
        assert!(!main.allow_popups);

        for other in ["quickask", "overlay", "indicator", ""] {
            let p = WindowSecurityPolicy::for_label(other);
            assert!(!p.allow_artifact_frames, "{other}");
            assert!(!p.allow_media_permissions, "{other}");
            assert!(!p.allow_popups, "{other}");
        }

        let hf = WindowSecurityPolicy::for_label(crate::handsfree::HANDSFREE_WINDOW);
        assert!(!hf.allow_artifact_frames);
        assert!(hf.allow_media_permissions);
        assert!(!hf.allow_popups);
    }

    #[test]
    fn webview_net_managed_type_is_arc() {
        let _: fn() -> Arc<webview_net::WebviewNet> = webview_net::WebviewNet::start;
    }

    #[test]
    fn macos_webrtc_seal_applies_to_all_windows_when_proxy_is_active() {
        assert!(should_disable_webrtc_for_window(Some(41234)));
        assert!(!should_disable_webrtc_for_window(None));
        let src = include_str!("windows.rs");
        assert!(
            src.contains("webview_net::macos::disable_window_webrtc(&window)"),
            "build_webview_window must disable WebRTC on every macOS window"
        );
        let mac_src = include_str!("webview_net/macos.rs");
        assert!(
            mac_src.contains("let disabled = disable_window_webrtc(window);"),
            "seal_main_window must reuse disable_window_webrtc"
        );
    }
}
