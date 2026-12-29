//! App commands callable from the main window.
//!
//! Every command here must also be listed in `commands.list`, and granted in
//! `capabilities/main.json` as `allow-<name-with-hyphens>`. A test checks both.

use serde::Serialize;

/// What the About box and the window title show.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub identifier: String,
    pub os: &'static str,
    pub arch: &'static str,
    /// The start of the commit this build was made from, so that two builds with the same
    /// version number can be told apart. Empty when the build could not tell.
    pub commit: &'static str,
    /// [0.6.5 E2.5] Whether pre-upgrade or daily database copies currently exist in the data
    /// folder (used by the delete-chat dialog to show the copies notice only when relevant).
    pub upgrade_copies: bool,
}

#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    use tauri::Manager as _;
    let config = app.config();
    let upgrade_copies = app
        .path()
        .app_local_data_dir()
        .ok()
        .is_some_and(|dir| !store::copy::find_copies(&dir, crate::DATABASE_FILE).is_empty());
    AppInfo {
        name: config
            .product_name
            .clone()
            .unwrap_or_else(|| "App".to_string()),
        version: app.package_info().version.to_string(),
        identifier: config.identifier.clone(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        commit: env!("APP_COMMIT"),
        upgrade_copies,
    }
}

/// Refuses a call that does not come from the main window. The capability files grant app
/// commands to the main window alone; 0.0.5's commands check the label again where they
/// run, like their neighbours (approvals, outputs).
pub fn only_main_window(label: &str) -> crate::error::AppResult<()> {
    only_windows(label, &[crate::MAIN_WINDOW])
}

/// Refuses a call whose window label is not in `allowed` (0.7.0 C15.2a).
pub fn only_windows(label: &str, allowed: &[&str]) -> crate::error::AppResult<()> {
    if allowed.contains(&label) {
        Ok(())
    } else {
        Err(crate::error::AppError::bad_request(
            "This window is not allowed to do that.",
        ))
    }
}

/// One row of the in-memory network contact list (`net::contacts()`), for
/// Settings → What this app contacted (0.6.0 E6.4).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkContactDto {
    pub at_ms: i64,
    pub reason: &'static str,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub count: u32,
}

#[tauri::command]
pub fn list_network_contacts(
    window: tauri::WebviewWindow,
) -> crate::error::AppResult<Vec<NetworkContactDto>> {
    only_main_window(window.label())?;
    Ok(net::contacts()
        .into_iter()
        .map(|c| NetworkContactDto {
            at_ms: c.at_ms,
            reason: c.reason.as_str(),
            scheme: c.scheme,
            host: c.host,
            port: c.port,
            count: c.count,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_main_window_passes() {
        assert!(super::only_main_window(crate::MAIN_WINDOW).is_ok());
        for other in ["overlay", "indicator", "quickask", "", "Main", "main "] {
            assert!(super::only_main_window(other).is_err(), "{other:?}");
        }
        assert!(
            super::only_windows(
                crate::quickask::QUICKASK_WINDOW,
                &[crate::MAIN_WINDOW, crate::quickask::QUICKASK_WINDOW],
            )
            .is_ok()
        );
        assert!(
            super::only_windows(
                "overlay",
                &[crate::MAIN_WINDOW, crate::quickask::QUICKASK_WINDOW],
            )
            .is_err()
        );
    }

    /// `Object.prototype` is frozen in every page of the app, by the first thing the page
    /// runs (`src/lib/freeze.ts`, each page's first import, and the same line first in
    /// `public/theme-boot.js`, the classic script index.html runs before its module), and
    /// not by Tauri's setting, which on Windows would freeze it in the preview frames of
    /// artifacts too, where the diagram library cannot start with it frozen. The setting,
    /// the imports and that line are changed together or not at all.
    #[test]
    fn each_page_of_the_app_freezes_the_prototype_first() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            conf["app"]["security"]["freezePrototype"],
            serde_json::json!(false),
            "with freezePrototype on, Tauri freezes the prototype in preview frames on Windows"
        );
        let freeze_line = "Object.freeze(Object.prototype);";
        let freeze = include_str!("../../src/lib/freeze.ts");
        // By lines: a checkout on Windows may end them differently.
        assert!(
            freeze.lines().any(|line| line == freeze_line),
            "src/lib/freeze.ts no longer freezes the prototype"
        );
        // Every page of the app (the HTML files next to package.json) starts one module.
        // index.html and quickask.html also run, before it, the classic script that sets
        // the theme chosen in the app before the first paint (R3-27). No other script runs.
        let theme_boot = (
            "<script src=\"/theme-boot.js\"></script>",
            include_str!("../../public/theme-boot.js"),
        );
        for (page, entry, source, import, classic) in [
            (
                include_str!("../../index.html"),
                "/src/main.tsx",
                include_str!("../../src/main.tsx"),
                "import \"./lib/freeze\";",
                Some(theme_boot),
            ),
            (
                include_str!("../../overlay.html"),
                "/src/overlay/main.tsx",
                include_str!("../../src/overlay/main.tsx"),
                "import \"../lib/freeze\";",
                None,
            ),
            (
                include_str!("../../indicator.html"),
                "/src/overlay/indicator.tsx",
                include_str!("../../src/overlay/indicator.tsx"),
                "import \"../lib/freeze\";",
                None,
            ),
            (
                include_str!("../../quickask.html"),
                "/src/quickask/main.tsx",
                include_str!("../../src/quickask/main.tsx"),
                "import \"../lib/freeze\";",
                Some(theme_boot),
            ),
        ] {
            let scripts = 1 + usize::from(classic.is_some());
            assert_eq!(
                page.matches("<script").count(),
                scripts,
                "{entry}: its module and no other script but the theme's"
            );
            assert!(
                page.contains(&format!("<script type=\"module\" src=\"{entry}\">")),
                "{entry} is not the page's script"
            );
            // Imports run in the order they are written: the first one runs before
            // anything else the module loads.
            assert_eq!(source.lines().next(), Some(import), "{entry}");
            if let Some((tag, script)) = classic {
                // Neither deferred nor async: it runs where it stands, before any module.
                // So it freezes the prototype before it does anything else.
                assert!(page.contains(tag), "{entry}: {tag} is not on the page");
                assert_eq!(
                    script.lines().next(),
                    Some(freeze_line),
                    "{entry}: {tag} must freeze the prototype first"
                );
            }
        }
    }

    /// Every command in `commands.list` is granted to the main window and to no other
    /// (except `overlay_stop` for `indicator` and the six `quickask_*` box commands for `quickask`).
    #[test]
    fn commands_list_matches_capabilities() {
        let list = include_str!("../commands.list");
        let main: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        let overlay: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/overlay.json")).unwrap();
        let perms = |v: &serde_json::Value| -> Vec<String> {
            v["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        };
        let main_perms = perms(&main);
        let overlay_perms = perms(&overlay);
        let indicator: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/indicator.json")).unwrap();
        let indicator_perms = perms(&indicator);
        let quickask: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/quickask.json")).unwrap();
        let quickask_perms = perms(&quickask);
        const QUICKASK_ALLOWED: &[&str] = &[
            "quickask_opened_state",
            "quickask_peek",
            "quickask_ask",
            "quickask_stop",
            "quickask_continue",
            "quickask_hide",
        ];
        for command in list
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let permission = format!("allow-{}", command.replace('_', "-"));
            assert!(
                main_perms.contains(&permission),
                "capabilities/main.json must grant {permission}"
            );
            assert!(
                !overlay_perms.contains(&permission),
                "the overlay must not be granted {permission}"
            );
            // The Stop window may call exactly one app command.
            assert_eq!(
                indicator_perms.contains(&permission),
                command == "overlay_stop",
                "the indicator window may only be granted allow-overlay-stop ({permission})"
            );
            // The Quick ask window may call exactly its six commands.
            assert_eq!(
                quickask_perms.contains(&permission),
                QUICKASK_ALLOWED.contains(&command),
                "capabilities/quickask.json must grant only the six quickask commands ({permission})"
            );
        }
    }

    /// Tauri refuses a command that `commands.list` does not name, so every one that is
    /// registered is in it.
    #[test]
    fn every_registered_command_is_in_commands_list() {
        // A checkout on Windows ends its lines in "\r\n".
        let source = include_str!("lib.rs").replace("\r\n", "\n");
        let start = "generate_handler![";
        let from = source.find(start).expect("the handler list") + start.len();
        let handlers = &source[from..];
        let handlers = &handlers[..handlers.find("\n        ])").expect("its end")];
        let mut registered: Vec<&str> = handlers
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with('#'))
            .map(|l| l.trim_end_matches(',').rsplit("::").next().unwrap())
            .collect();
        let mut listed: Vec<&str> = include_str!("../commands.list")
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        registered.sort_unstable();
        listed.sort_unstable();
        assert_eq!(registered, listed);
    }

    /// The webview may open http(s), mailto and tel links, plus exactly the three macOS
    /// Privacy panes (computer-use Screen Recording + Accessibility, and Connect Local Network;
    /// the scope is a glob; `[?]` is a literal `?`).
    #[test]
    fn open_url_scope_is_the_three_privacy_panes() {
        let main: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/main.json")).unwrap();
        let perms = main["permissions"].as_array().unwrap();
        assert!(perms.contains(&serde_json::json!("opener:allow-default-urls")));
        assert!(
            !perms.contains(&serde_json::json!("opener:allow-open-url")),
            "open_url is granted only with its scope"
        );
        let scoped: Vec<&serde_json::Value> = perms
            .iter()
            .filter(|p| p["identifier"] == "opener:allow-open-url")
            .collect();
        assert_eq!(scoped.len(), 1);
        let patterns: Vec<&str> = scoped[0]["allow"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["url"].as_str().unwrap())
            .collect();
        // No wildcard: a bare `?` would match any one character.
        assert!(patterns.iter().all(|p| !p.replace("[?]", "").contains('?')));
        let mut urls: Vec<String> = patterns.iter().map(|p| p.replace("[?]", "?")).collect();
        urls.sort();
        let mut want = vec![
            computer::MACOS_ACCESSIBILITY_URL.to_string(),
            computer::MACOS_SCREEN_RECORDING_URL.to_string(),
            crate::connect::platform::MACOS_LOCAL_NETWORK_URL.to_string(),
        ];
        want.sort();
        assert_eq!(urls, want);
        assert!(urls.iter().all(|u| !u.contains('*') && !u.contains('[')));
        assert!(scoped[0].get("deny").is_none());
    }

    /// The config names its capabilities explicitly, so a stray file is never enabled.
    #[test]
    fn capabilities_are_listed_explicitly() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let caps = &conf["app"]["security"]["capabilities"];
        assert_eq!(
            caps,
            &serde_json::json!(["main", "overlay", "indicator", "quickask", "handsfree"])
        );
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        assert!(csp.contains("script-src 'self';"));
        assert!(!csp.contains("unsafe-eval"));
        assert!(!csp.contains("127.0.0.1"));
        // The whole policy, word for word, so that loosening it is a deliberate change
        // here. `frame-src` names the one origin artifact previews load from, as the two
        // kinds of webview spell it (artifacts/protocol.rs), and nothing else. `media-src`
        // lets Studio's viewer play a video from the `blob:` it makes of the file's bytes
        // (`studio_output_bytes`), and nothing else.
        assert_eq!(
            csp,
            "default-src 'self'; script-src 'self'; connect-src 'self' ipc: http://ipc.localhost; \
             img-src 'self' data: blob:; media-src blob:; style-src 'self' 'unsafe-inline'; \
             font-src 'self' data:; object-src 'none'; \
             frame-src artifact://sandbox.localhost http://artifact.sandbox.localhost; \
             form-action 'none'; base-uri 'self'; require-trusted-types-for 'script'"
        );
        assert_eq!(conf["app"]["withGlobalTauri"], serde_json::json!(false));
    }

    /// [0.5.0 E1.1] Ctrl or Cmd with + - 0 (and Ctrl with the mouse wheel) make the main window's
    /// text bigger, smaller and normal again. The computer-use overlay, Stop window, Quick ask
    /// box, and Hands Free pill are small pieces of screen of a fixed size: they are never zoomed.
    /// Tauri's setting is `zoomHotkeysEnabled` on a window, and a window that leaves it out has it
    /// off, so this reads every window of the config and wants it on for `main` alone.
    #[test]
    fn zoom_keys_are_on_for_the_main_window_only() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = conf["app"]["windows"].as_array().unwrap();
        let mut seen = Vec::new();
        for window in windows {
            let label = window["label"].as_str().unwrap();
            seen.push(label);
            // The config also reads the setting spelled "zoom-hotkeys-enabled".
            let on = ["zoomHotkeysEnabled", "zoom-hotkeys-enabled"]
                .iter()
                .any(|key| window.get(*key) == Some(&serde_json::json!(true)));
            assert_eq!(
                on,
                label == crate::MAIN_WINDOW,
                "window {label:?}: zoom keys must be on for the main window and off for every other"
            );
        }
        // Not true for want of windows: all five are in the config.
        for label in [
            crate::MAIN_WINDOW,
            crate::OVERLAY_WINDOW,
            crate::overlay::INDICATOR_WINDOW,
            crate::quickask::QUICKASK_WINDOW,
            crate::handsfree::HANDSFREE_WINDOW,
        ] {
            assert!(seen.contains(&label), "{label} is not in tauri.conf.json");
        }
    }

    /// [0.5.0 E1.1] Off Windows, Tauri's zoom keys are a small script in the page that calls the
    /// webview plugin's `set_webview_zoom`. That is a core permission, not an app command (so it
    /// is not in `commands.list`), and `core:default` does not include it: the main window is
    /// granted it, and the overlay, Stop, Quick ask, and Hands Free windows are not.
    #[test]
    fn the_main_window_may_set_its_zoom() {
        let permission = "core:webview:allow-set-webview-zoom";
        let grants = |capability: &str| -> bool {
            let capability: serde_json::Value = serde_json::from_str(capability).unwrap();
            capability["permissions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p.as_str() == Some(permission))
        };
        assert!(
            grants(include_str!("../capabilities/main.json")),
            "capabilities/main.json must grant {permission}"
        );
        assert!(
            !grants(include_str!("../capabilities/overlay.json")),
            "the overlay is never zoomed and must not be granted {permission}"
        );
        assert!(
            !grants(include_str!("../capabilities/indicator.json")),
            "the Stop window is never zoomed and must not be granted {permission}"
        );
        assert!(
            !grants(include_str!("../capabilities/quickask.json")),
            "Quick ask is never zoomed and must not be granted {permission}"
        );
        assert!(
            !grants(include_str!("../capabilities/handsfree.json")),
            "Hands Free is never zoomed and must not be granted {permission}"
        );
    }

    /// One version number for the crates, the app's config (what the About box, the updater
    /// and the release notes read) and the webview's package files, changed together.
    #[test]
    fn the_version_is_the_same_everywhere() {
        let v = env!("CARGO_PKG_VERSION");
        let parts: Vec<&str> = v.split('.').collect();
        assert!(
            parts.len() == 3
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())),
            "CARGO_PKG_VERSION must be valid major.minor.patch semver, got {v:?}"
        );
        let workspace_toml = include_str!("../../Cargo.toml");
        let workspace_version = workspace_toml
            .split_once("[workspace.package]")
            .and_then(|(_, rest)| {
                rest.lines()
                    .take_while(|line| !line.trim_start().starts_with('['))
                    .find_map(|l| l.trim().strip_prefix("version = \""))
            })
            .and_then(|s| s.strip_suffix('"'))
            .expect("Cargo.toml [workspace.package] version");
        assert_eq!(
            workspace_version, v,
            "Cargo.toml workspace version mismatch"
        );
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let pkg: serde_json::Value =
            serde_json::from_str(include_str!("../../package.json")).unwrap();
        let lock: serde_json::Value =
            serde_json::from_str(include_str!("../../package-lock.json")).unwrap();
        assert_eq!(conf["version"], v);
        assert_eq!(pkg["version"], v);
        assert_eq!(lock["version"], v);
        assert_eq!(lock["packages"][""]["version"], v);
    }
}
