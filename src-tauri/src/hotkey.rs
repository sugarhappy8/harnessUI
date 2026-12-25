//! The global stop hotkey (ARCHITECTURE.md 4.2, decision D14), registered from Rust so
//! it works when the window is not focused. It cancels the running turn's root token.
//! A user-chosen combination is test-registered before it is saved; if the hotkey
//! cannot be registered the UI shows a persistent warning. Every change of its status is
//! sent to the main window as a `stop-hotkey-status` event.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Ctrl+Alt+Backspace on Windows; Ctrl+Option+Delete on macOS (Delete is Backspace).
/// Not Ctrl+Alt+<letter>, which AltGr keyboards type with.
pub const DEFAULT_HOTKEY: &str = "Control+Alt+Backspace";
const SETTING: &str = "stopHotkey";
/// Sent to the main window with a [`HotkeyStatus`] when the hotkey is registered at start
/// and whenever `set_stop_hotkey` changes it. The window warns while it is not registered.
pub const STATUS_EVENT: &str = "stop-hotkey-status";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub accelerator: String,
    pub registered: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Hotkey(Mutex<HotkeyStatus>);

impl Hotkey {
    /// The current hotkey, as text for the indicator.
    pub fn accelerator(&self) -> Option<String> {
        self.0
            .lock()
            .ok()
            .filter(|s| s.registered)
            .map(|s| s.accelerator.clone())
    }
}

/// Stores the hotkey's status and sends it to the main window.
fn publish(app: &AppHandle, status: HotkeyStatus) {
    if let Some(h) = app.try_state::<Hotkey>()
        && let Ok(mut s) = h.0.lock()
    {
        *s = status.clone();
    }
    let _ = app.emit_to(crate::MAIN_WINDOW, STATUS_EVENT, status);
}

/// The status after a new combination could not be registered: the previous one, if it
/// could be registered again.
fn after_failed_change(previous: String, restored: bool, error: String) -> HotkeyStatus {
    HotkeyStatus {
        accelerator: previous,
        registered: restored,
        error: (!restored).then_some(error),
    }
}

/// Stops the turn (and, in M7, releases held input). Used by the hotkey and the
/// computer-use indicator's Stop button.
pub fn stop_now(app: &AppHandle) {
    // [0.0.7] Known before any turn is cancelled: a stepped-aside main window that the end
    // of a stopped turn brings back gets the keyboard, as Stop's own restore would give it.
    crate::computer_cmd::stop_requested();
    crate::handsfree::stop_now(app);
    if let Some(state) = app.try_state::<AppState>() {
        state.generation.cancel();
    }
    crate::computer_cmd::release_all(app);
    // [0.0.7] A main window that stepped aside for computer use comes back.
    crate::computer_cmd::stopped(app);
    crate::turns::cancel_all_pending(app);
    let _ = app.emit_to(crate::MAIN_WINDOW, "stop-requested", ());
    tracing::info!("stop hotkey pressed");
}

fn register(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("\"{accelerator}\" is not a valid key combination: {e}"))?;
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                stop_now(app);
            }
        })
        .map_err(|e| format!("another program is using {accelerator} ({e})"))
}

/// Registers the saved hotkey (or the default) at startup.
pub async fn init(app: &AppHandle) {
    let state = app.state::<AppState>();
    let accelerator: String = state
        .store
        .get_setting(SETTING)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| DEFAULT_HOTKEY.to_string());
    let result = register(app, &accelerator);
    if let Err(e) = &result {
        tracing::warn!("stop hotkey not registered: {e}");
    }
    publish(
        app,
        HotkeyStatus {
            accelerator,
            registered: result.is_ok(),
            error: result.err(),
        },
    );

    // [0.7.0 C15.2b] Register saved Quick ask shortcut if the user chose one (off by default).
    if let Ok(Some(qa)) = state
        .store
        .get_setting::<String>(crate::quickask::QUICKASK_HOTKEY_SETTING)
        .await
        && !qa.trim().is_empty()
        && let Err(e) = register_quickask(app, &qa)
    {
        tracing::warn!("quick ask hotkey not registered: {e}");
    }

    // [0.8.5] Register saved Hands Free shortcut if the user chose one (off by default).
    if let Ok(Some(hf)) = state
        .store
        .get_setting::<String>(crate::handsfree::HANDSFREE_HOTKEY_SETTING)
        .await
        && !hf.trim().is_empty()
        && let Err(e) = register_handsfree(app, &hf)
    {
        tracing::warn!("hands free hotkey not registered: {e}");
    }
}

fn register_handsfree(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("\"{accelerator}\" is not a valid key combination: {e}"))?;
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    crate::handsfree::window::toggle(&handle).await;
                });
            }
        })
        .map_err(|e| format!("Another app uses that shortcut. Choose another. ({e})"))
}

/// Registers, validates, and saves (or clears) the Hands Free global shortcut.
pub(crate) async fn set_handsfree_hotkey(
    app: &AppHandle,
    state: &AppState,
    hotkey: &Hotkey,
    combo: Option<String>,
) -> AppResult<Option<String>> {
    let previous: Option<String> = state
        .store
        .get_setting(crate::handsfree::HANDSFREE_HOTKEY_SETTING)
        .await
        .ok()
        .flatten()
        .filter(|s: &String| !s.trim().is_empty());

    let next = combo
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    if let Some(ref candidate) = next {
        if is_altgr_letter_combo(candidate) {
            return Err(AppError::new(
                "hotkey_altgr",
                "That combination types letters on some keyboards. Choose another.",
                "Try Alt+Space, Option+Space, or a Ctrl+Shift combination.",
                String::new(),
            ));
        }
        let stop_combo = hotkey
            .0
            .lock()
            .map(|s| s.accelerator.clone())
            .unwrap_or_default();
        if !stop_combo.is_empty() && candidate.eq_ignore_ascii_case(&stop_combo) {
            return Err(AppError::new(
                "hotkey_same_as_stop",
                "That's the Stop shortcut. Choose another.",
                "Pick a different key combination for Hands Free.",
                String::new(),
            ));
        }
        let qa_combo: Option<String> = state
            .store
            .get_setting(crate::quickask::QUICKASK_HOTKEY_SETTING)
            .await
            .ok()
            .flatten();
        if qa_combo
            .as_deref()
            .is_some_and(|q| !q.trim().is_empty() && candidate.eq_ignore_ascii_case(q.trim()))
        {
            return Err(AppError::new(
                "hotkey_same_as_quickask",
                "Quick ask already uses that shortcut.",
                "Pick a different key combination for Hands Free.",
                String::new(),
            ));
        }
    }

    if let Some(ref old_str) = previous
        && let Ok(old_sc) = old_str.parse::<Shortcut>()
    {
        let _ = app.global_shortcut().unregister(old_sc);
    }

    match next {
        None => {
            state
                .store
                .set_setting(
                    crate::handsfree::HANDSFREE_HOTKEY_SETTING,
                    &Option::<String>::None,
                )
                .await?;
        }
        Some(ref candidate) => {
            if let Err(err) = register_handsfree(app, candidate) {
                if let Some(ref old_str) = previous {
                    let _ = register_handsfree(app, old_str);
                }
                return Err(AppError::new(
                    "hotkey_unavailable",
                    "Another app uses that shortcut. Choose another.",
                    "Pick a different key combination.",
                    err,
                ));
            }
            state
                .store
                .set_setting(crate::handsfree::HANDSFREE_HOTKEY_SETTING, &Some(candidate))
                .await?;
        }
    }
    Ok(next)
}

/// Settings returned by `quickask_settings` (0.7.0 C15.2b).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAskSettingsDto {
    pub shortcut: Option<String>,
    pub include_copied: bool,
}

/// True when `accelerator` is Ctrl+Alt+<single ASCII letter>, which collides with AltGr typing.
pub(crate) fn is_altgr_letter_combo(accelerator: &str) -> bool {
    let parts: Vec<String> = accelerator
        .split('+')
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() != 3 {
        return false;
    }
    let has_ctrl = parts.iter().any(|p| p == "control" || p == "ctrl");
    let has_alt = parts.iter().any(|p| p == "alt" || p == "option");
    let key = parts
        .iter()
        .find(|p| !matches!(p.as_str(), "control" | "ctrl" | "alt" | "option"));
    has_ctrl
        && has_alt
        && key.is_some_and(|k| k.len() == 1 && k.chars().all(|c| c.is_ascii_alphabetic()))
}

fn register_quickask(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("\"{accelerator}\" is not a valid key combination: {e}"))?;
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    crate::quickask::toggle(&handle).await;
                });
            }
        })
        .map_err(|e| format!("Another app uses that shortcut. Choose another. ({e})"))
}

#[tauri::command]
pub async fn quickask_settings(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<QuickAskSettingsDto> {
    crate::commands::only_main_window(window.label())?;
    let shortcut: Option<String> = state
        .store
        .get_setting(crate::quickask::QUICKASK_HOTKEY_SETTING)
        .await
        .ok()
        .flatten()
        .filter(|s: &String| !s.trim().is_empty());
    let include_copied: bool = state
        .store
        .get_setting(crate::quickask::QUICKASK_INCLUDE_COPIED_SETTING)
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
    Ok(QuickAskSettingsDto {
        shortcut,
        include_copied,
    })
}

#[tauri::command]
pub async fn set_quickask_hotkey(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: State<'_, Hotkey>,
    combo: Option<String>,
) -> AppResult<QuickAskSettingsDto> {
    crate::commands::only_main_window(window.label())?;
    let previous: Option<String> = state
        .store
        .get_setting(crate::quickask::QUICKASK_HOTKEY_SETTING)
        .await
        .ok()
        .flatten()
        .filter(|s: &String| !s.trim().is_empty());

    let next = combo
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    if let Some(ref candidate) = next {
        if is_altgr_letter_combo(candidate) {
            return Err(AppError::new(
                "hotkey_altgr",
                "That combination types letters on some keyboards. Choose another.",
                "Try Alt+Space, Option+Space, or a Ctrl+Shift combination.",
                String::new(),
            ));
        }
        let stop_combo = hotkey
            .0
            .lock()
            .map(|s| s.accelerator.clone())
            .unwrap_or_default();
        if !stop_combo.is_empty() && candidate.eq_ignore_ascii_case(&stop_combo) {
            return Err(AppError::new(
                "hotkey_same_as_stop",
                "That's the Stop shortcut. Choose another.",
                "Pick a different key combination for Quick ask.",
                String::new(),
            ));
        }
        let hf_combo: Option<String> = state
            .store
            .get_setting(crate::handsfree::HANDSFREE_HOTKEY_SETTING)
            .await
            .ok()
            .flatten();
        if hf_combo
            .as_deref()
            .is_some_and(|h| !h.trim().is_empty() && candidate.eq_ignore_ascii_case(h.trim()))
        {
            return Err(AppError::new(
                "hotkey_same_as_handsfree",
                "Hands Free already uses that shortcut.",
                "Pick a different key combination for Quick ask.",
                String::new(),
            ));
        }
    }

    if let Some(ref old_str) = previous
        && let Ok(old_sc) = old_str.parse::<Shortcut>()
    {
        let _ = app.global_shortcut().unregister(old_sc);
    }

    match next {
        None => {
            state
                .store
                .set_setting(
                    crate::quickask::QUICKASK_HOTKEY_SETTING,
                    &Option::<String>::None,
                )
                .await?;
        }
        Some(ref candidate) => {
            if let Err(err) = register_quickask(&app, candidate) {
                if let Some(ref old_str) = previous {
                    let _ = register_quickask(&app, old_str);
                }
                return Err(AppError::new(
                    "hotkey_unavailable",
                    "Another app uses that shortcut. Choose another.",
                    "Pick a different key combination.",
                    err,
                ));
            }
            state
                .store
                .set_setting(crate::quickask::QUICKASK_HOTKEY_SETTING, &Some(candidate))
                .await?;
        }
    }

    let include_copied: bool = state
        .store
        .get_setting(crate::quickask::QUICKASK_INCLUDE_COPIED_SETTING)
        .await
        .ok()
        .flatten()
        .unwrap_or(false);
    Ok(QuickAskSettingsDto {
        shortcut: next,
        include_copied,
    })
}

#[tauri::command]
pub async fn set_quickask_include_copied(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    on: bool,
) -> AppResult<QuickAskSettingsDto> {
    crate::commands::only_main_window(window.label())?;
    state
        .store
        .set_setting(crate::quickask::QUICKASK_INCLUDE_COPIED_SETTING, &on)
        .await?;
    let shortcut: Option<String> = state
        .store
        .get_setting(crate::quickask::QUICKASK_HOTKEY_SETTING)
        .await
        .ok()
        .flatten()
        .filter(|s: &String| !s.trim().is_empty());
    Ok(QuickAskSettingsDto {
        shortcut,
        include_copied: on,
    })
}

#[tauri::command]
pub async fn quickask_open(window: tauri::WebviewWindow, app: AppHandle) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    crate::quickask::show(&app).await
}

#[tauri::command]
pub async fn stop_hotkey_status(hotkey: State<'_, Hotkey>) -> AppResult<HotkeyStatus> {
    Ok(hotkey.0.lock().map(|s| s.clone()).unwrap_or_default())
}

/// Test-registers `accelerator`; saves it only if registration works, otherwise the
/// previous hotkey stays.
#[tauri::command]
pub async fn set_stop_hotkey(
    app: AppHandle,
    state: State<'_, AppState>,
    hotkey: State<'_, Hotkey>,
    accelerator: String,
) -> AppResult<HotkeyStatus> {
    let accelerator = accelerator.trim().to_string();
    let previous = hotkey
        .0
        .lock()
        .map(|s| s.accelerator.clone())
        .unwrap_or_default();
    if let Ok(old) = previous.parse::<Shortcut>() {
        let _ = app.global_shortcut().unregister(old);
    }
    match register(&app, &accelerator) {
        Ok(()) => {
            state.store.set_setting(SETTING, &accelerator).await?;
            let status = HotkeyStatus {
                accelerator,
                registered: true,
                error: None,
            };
            publish(&app, status.clone());
            Ok(status)
        }
        Err(e) => {
            let restored = register(&app, &previous).is_ok();
            publish(&app, after_failed_change(previous, restored, e.clone()));
            Err(AppError::new(
                "hotkey_unavailable",
                "That key combination cannot be used.",
                "Choose a different one.",
                e,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `stop-hotkey-status` payload the main window reads (src/lib/types.ts
    /// `HotkeyStatus`).
    #[test]
    fn the_status_event_has_the_shape_the_window_reads() {
        assert_eq!(STATUS_EVENT, "stop-hotkey-status");
        let v = serde_json::to_value(HotkeyStatus {
            accelerator: DEFAULT_HOTKEY.into(),
            registered: false,
            error: Some("another program is using it".into()),
        })
        .unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "accelerator": "Control+Alt+Backspace",
                "registered": false,
                "error": "another program is using it",
            })
        );
    }

    /// A combination that cannot be used keeps the previous hotkey. If that cannot be
    /// registered again either, the status says so and the window keeps warning.
    #[test]
    fn a_failed_change_reports_whether_the_previous_hotkey_still_works() {
        let kept = after_failed_change("Control+Alt+Backspace".into(), true, "busy".into());
        assert!(kept.registered);
        assert_eq!(kept.accelerator, "Control+Alt+Backspace");
        assert_eq!(kept.error, None);
        let lost = after_failed_change("Control+Alt+Backspace".into(), false, "busy".into());
        assert!(!lost.registered);
        assert_eq!(lost.accelerator, "Control+Alt+Backspace");
        assert_eq!(lost.error.as_deref(), Some("busy"));
    }
}
