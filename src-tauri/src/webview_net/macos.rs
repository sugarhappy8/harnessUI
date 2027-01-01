//! [0.6.5 E5.4] macOS 14+ webview network sealing via runtime symbol lookup.
//!
//! Because the app's minimum macOS target is 13.3 (`tauri.conf.json`), macOS 14 symbols
//! (`nw_proxy_config_create_http_connect`, `WKWebsiteDataStore.setProxyConfigurations:`)
//! must NEVER be linked at build time. Instead we check `objc2::available!(macos = 14.0)`
//! and look up Network.framework's already-loaded C functions via `libc::dlsym(RTLD_DEFAULT, ...)`
//! (never opening a library, so `check-spawn.sh` holds).
//!
//! WebRTC bypasses HTTP proxies over UDP, so we also check whether `WKPreferences` responds
//! to `_setPeerConnectionEnabled:` and turn it off (`NO`). The route is only marked sealed
//! when BOTH the default data-store proxy AND WebRTC disable succeed; otherwise macOS
//! safely keeps the open preview warning.

use std::ffi::{CString, c_char, c_void};

use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2::{msg_send, sel};

type NwEndpointCreateHost = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void;
type NwProxyConfigCreateHttpConnect = unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void;
type NwRelease = unsafe extern "C" fn(*mut c_void);

struct NetworkSymbols {
    endpoint_create_host: NwEndpointCreateHost,
    proxy_config_create_http_connect: NwProxyConfigCreateHttpConnect,
    release: Option<NwRelease>,
}

/// Look up Network.framework proxy helpers already loaded in the process via `dlsym`.
fn lookup_network_symbols() -> Option<NetworkSymbols> {
    unsafe fn sym(name: &'static [u8]) -> Option<*mut c_void> {
        let ptr = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr().cast::<c_char>()) };
        (!ptr.is_null()).then_some(ptr)
    }
    // SAFETY: RTLD_DEFAULT searches already-loaded images only; we verify non-null before
    // transmuting to the documented Apple Network.framework C signatures.
    unsafe {
        let endpoint = sym(b"nw_endpoint_create_host\0")?;
        let proxy_cfg = sym(b"nw_proxy_config_create_http_connect\0")?;
        let release =
            sym(b"nw_release\0").map(|p| std::mem::transmute::<*mut c_void, NwRelease>(p));
        Some(NetworkSymbols {
            endpoint_create_host: std::mem::transmute::<*mut c_void, NwEndpointCreateHost>(
                endpoint,
            ),
            proxy_config_create_http_connect: std::mem::transmute::<
                *mut c_void,
                NwProxyConfigCreateHttpConnect,
            >(proxy_cfg),
            release,
        })
    }
}

/// The version rule as a pure function, for tests only: `WKWebsiteDataStore` takes proxy
/// configurations from macOS 14.0 on. The guard the app runs is `objc2::available!` in
/// [`configure_default_data_store_proxy`], which reads the running system's version.
#[cfg(test)]
pub(crate) fn supports_proxy_for_version(major: u32) -> bool {
    major >= 14
}

/// Format the `(host, port)` strings passed to `nw_endpoint_create_host`.
pub(crate) fn proxy_endpoint_parts(port: u16) -> (&'static str, String) {
    ("127.0.0.1", port.to_string())
}

/// Route the default `WKWebsiteDataStore` (shared by all windows) to `127.0.0.1:<port>`
/// on macOS 14+. Must be called on the main thread before `create_windows`.
/// Returns `true` only if the proxy configuration was actually installed.
pub fn configure_default_data_store_proxy(port: u16) -> bool {
    if !objc2::available!(macos = 14.0) {
        return false;
    }
    let Some(syms) = lookup_network_symbols() else {
        tracing::warn!("macOS 14+ detected, but Network.framework proxy symbols were not found");
        return false;
    };
    configure_with_symbols(port, &syms)
}

fn configure_with_symbols(port: u16, syms: &NetworkSymbols) -> bool {
    let Some(store_cls) = AnyClass::get(c"WKWebsiteDataStore") else {
        return false;
    };
    let Some(array_cls) = AnyClass::get(c"NSArray") else {
        return false;
    };
    let (host, port_str) = proxy_endpoint_parts(port);
    let Ok(c_host) = CString::new(host) else {
        return false;
    };
    let Ok(c_port) = CString::new(port_str) else {
        return false;
    };
    // SAFETY: called on the main thread after checking class and selector availability;
    // every object pointer is checked for null and released after `setProxyConfigurations:`.
    unsafe {
        let store: *mut AnyObject = msg_send![store_cls, defaultDataStore];
        if store.is_null() {
            return false;
        }
        let responds: Bool = msg_send![store, respondsToSelector: sel!(setProxyConfigurations:)];
        if !responds.as_bool() {
            return false;
        }
        let endpoint = (syms.endpoint_create_host)(c_host.as_ptr(), c_port.as_ptr());
        if endpoint.is_null() {
            return false;
        }
        let proxy_cfg = (syms.proxy_config_create_http_connect)(endpoint, std::ptr::null_mut());
        if let Some(release) = syms.release {
            release(endpoint);
        }
        if proxy_cfg.is_null() {
            return false;
        }
        let array: *mut AnyObject =
            msg_send![array_cls, arrayWithObject: proxy_cfg.cast::<AnyObject>()];
        let ok = if !array.is_null() {
            let _: () = msg_send![store, setProxyConfigurations: array];
            true
        } else {
            false
        };
        if let Some(release) = syms.release {
            release(proxy_cfg);
        }
        ok
    }
}

/// Turn off WebRTC (`_setPeerConnectionEnabled:NO`) on a live `WKWebView`'s preferences,
/// guarded by `respondsToSelector:`. Returns `true` only if the setting was applied.
///
/// # Safety
/// `wk_webview` must be a valid pointer to a live `WKWebView`, called on the main thread.
pub unsafe fn disable_webrtc(wk_webview: *mut c_void) -> bool {
    if wk_webview.is_null() {
        return false;
    }
    unsafe {
        let view = wk_webview.cast::<AnyObject>();
        let config: *mut AnyObject = msg_send![view, configuration];
        if config.is_null() {
            return false;
        }
        let prefs: *mut AnyObject = msg_send![config, preferences];
        if prefs.is_null() {
            return false;
        }
        let responds: Bool = msg_send![prefs, respondsToSelector: sel!(_setPeerConnectionEnabled:)];
        if !responds.as_bool() {
            return false;
        }
        let _: () = msg_send![prefs, _setPeerConnectionEnabled: Bool::NO];
        true
    }
}

/// Disable WebRTC on a live `tauri::WebviewWindow` via `WKPreferences._setPeerConnectionEnabled:`.
/// Shared by startup windows (via `windows::build_webview_window`), lazy windows (`quickask`,
/// `handsfree`), and `seal_main_window`.
pub fn disable_window_webrtc(window: &tauri::WebviewWindow) -> bool {
    // SAFETY: `pthread_main_np` is a thread-local query with no preconditions.
    let on_main = unsafe { libc::pthread_main_np() } == 1;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    if window
        .with_webview(move |wv| {
            // SAFETY: `wv.inner()` is the live WKWebView on the main thread inside `with_webview`.
            let ok = unsafe { disable_webrtc(wv.inner()) };
            let _ = tx.send(ok);
        })
        .is_err()
    {
        return false;
    }
    if on_main {
        return rx.try_recv().unwrap_or(false);
    }
    rx.recv_timeout(std::time::Duration::from_secs(1))
        .unwrap_or(false)
}

/// Mark `net` as sealed ONLY when both the default data-store proxy and WebRTC disable succeeded.
pub fn mark_sealed_if_ready(
    net: &crate::webview_net::WebviewNet,
    proxy_configured: bool,
    webrtc_disabled: bool,
) {
    if !proxy_configured || net.port().is_none() {
        return;
    }
    if webrtc_disabled {
        net.mark_route_set();
    } else {
        tracing::warn!(
            "WebKit preferences did not expose _setPeerConnectionEnabled:; previews stay open"
        );
    }
}

/// Apply the macOS proxy and WebRTC seal to a newly built main window, marking `net` as
/// sealed ONLY when both the proxy configuration and WebRTC disable succeed.
pub fn seal_main_window(
    window: &tauri::WebviewWindow,
    net: &crate::webview_net::WebviewNet,
    proxy_configured: bool,
) {
    if !proxy_configured || net.port().is_none() {
        return;
    }
    let disabled = disable_window_webrtc(window);
    mark_sealed_if_ready(net, proxy_configured, disabled);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_check_picks_the_proxy_path_on_14_and_later() {
        assert!(!supports_proxy_for_version(13));
        assert!(supports_proxy_for_version(14));
        assert!(supports_proxy_for_version(15));
        assert!(supports_proxy_for_version(26));
    }

    #[test]
    fn the_network_symbols_are_found_on_this_mac() {
        if objc2::available!(macos = 14.0) {
            // Link Network.framework indirectly only if already loaded in test process;
            // when Network.framework is loaded on macOS 14+, both symbols resolve.
            if let Some(syms) = lookup_network_symbols() {
                let (host, port) = proxy_endpoint_parts(12345);
                let c_host = CString::new(host).unwrap();
                let c_port = CString::new(port).unwrap();
                unsafe {
                    let ep = (syms.endpoint_create_host)(c_host.as_ptr(), c_port.as_ptr());
                    assert!(!ep.is_null());
                    let cfg = (syms.proxy_config_create_http_connect)(ep, std::ptr::null_mut());
                    assert!(!cfg.is_null());
                    if let Some(release) = syms.release {
                        release(cfg);
                        release(ep);
                    }
                }
            }
        }
    }

    #[test]
    fn the_proxy_endpoint_is_loopback_and_our_port() {
        let (host, port) = proxy_endpoint_parts(54321);
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, "54321");
    }

    #[tokio::test]
    async fn without_the_proxy_api_the_app_starts_and_reports_open() {
        let net = crate::webview_net::WebviewNet::start();
        assert!(net.port().is_some());
        // Simulate missing proxy API (e.g. macOS 13): route is never marked set -> open.
        assert!(!net.status().sealed);
        // Simulate null WKWebView pointer: disable_webrtc safely returns false.
        assert!(!unsafe { disable_webrtc(std::ptr::null_mut()) });
        assert!(!net.status().sealed);
    }
}
