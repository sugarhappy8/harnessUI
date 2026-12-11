//! [0.5.0 A7] A model server that refuses tools is asked once, not on every reply.
//!
//! Since 0.4.0 a request that a model server you connected turns down because of the tools
//! from connected servers is made again with the app's own tools alone (`agent::turn`). That
//! lasted one reply, so every reply began with a request that failed, and said so. Now the
//! app remembers which models' servers did it: a turn for such a model starts without those
//! tools (`TurnInput::start_without_external_tools`), with no failing request and no note, and
//! the window shows a line with *Try tools again* (`tools_refusal_forget`).
//!
//! The models are kept by model reference (`remote:{endpoint id}:{model}`) in
//! `AppState::tools_refused`, in memory only: nothing here is written down, so quitting the
//! app forgets them all. Saving or deleting an endpoint forgets its models
//! (`providers::forget_refusals`).

use std::collections::HashSet;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, State};

use crate::error::AppResult;
use crate::state::AppState;

/// Event to the main window: the models whose server turned the tools down changed. The
/// payload is the list as it is now, in order (what [`tools_refused_models`] answers).
pub(crate) const CHANGED_EVENT: &str = "tools-refusal-changed";

/// The set as `AppState` holds it.
pub(crate) type Refused = Mutex<HashSet<String>>;

fn sorted(set: &HashSet<String>) -> Vec<String> {
    let mut models: Vec<String> = set.iter().cloned().collect();
    models.sort();
    models
}

/// The models in the set, in order.
pub(crate) fn listed(refused: &Refused) -> Vec<String> {
    refused.lock().map(|set| sorted(&set)).unwrap_or_default()
}

/// Whether this model's server turned the tools down since the app started.
pub(crate) fn is_refused(refused: &Refused, model_ref: &str) -> bool {
    refused.lock().is_ok_and(|set| set.contains(model_ref))
}

/// Notes that the server of `model_ref` turned the tools down. Only a model on a server is
/// noted: a model on this computer is never asked again with fewer tools. True when it was
/// not known already.
fn insert(set: &mut HashSet<String>, model_ref: &str) -> bool {
    model_ref.starts_with("remote:") && set.insert(model_ref.to_owned())
}

/// Changes the set with `change`, which says whether it changed anything: the list as it is
/// now when it did, `None` when it did not (or the set cannot be read).
pub(crate) fn apply(
    refused: &Refused,
    change: impl FnOnce(&mut HashSet<String>) -> bool,
) -> Option<Vec<String>> {
    let mut set = refused.lock().ok()?;
    change(&mut set).then(|| sorted(&set))
}

/// Tells the main window which models are in the set now.
pub(crate) fn tell_window(app: &AppHandle, list: Vec<String>) {
    let _ = app.emit_to(crate::MAIN_WINDOW, CHANGED_EVENT, list);
}

/// A turn found that the server of `model_ref` turns the tools of connected servers down: the
/// model's next turn starts without them. The window is told when this is news.
pub(crate) fn remember(app: &AppHandle, refused: &Refused, model_ref: &str) {
    if let Some(list) = apply(refused, |set| insert(set, model_ref)) {
        tracing::info!(
            model = model_ref,
            "the model's server turned the tools down; not asked again until Try tools again"
        );
        tell_window(app, list);
    }
}

/// The models whose server turned the tools of connected servers down since the app started
/// (memory only), in order.
#[tauri::command]
pub fn tools_refused_models(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<String>> {
    crate::commands::only_main_window(window.label())?;
    Ok(listed(&state.tools_refused))
}

/// *Try tools again*: forgets that this model's server turned the tools down, so the next
/// reply asks with them once more. Nothing happens for a model that is not remembered.
#[tauri::command]
pub fn tools_refusal_forget(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    model_ref: String,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    if let Some(list) = apply(&state.tools_refused, |set| set.remove(&model_ref)) {
        tell_window(&app, list);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(refs: &[&str]) -> Refused {
        Mutex::new(refs.iter().map(|r| (*r).to_owned()).collect())
    }

    /// The list the window gets is in order, whatever order the set holds it in.
    #[test]
    fn the_list_is_in_order() {
        let refs = set(&["remote:2:b", "remote:1:z", "remote:1:a"]);
        assert_eq!(listed(&refs), ["remote:1:a", "remote:1:z", "remote:2:b"]);
        assert!(listed(&set(&[])).is_empty());
    }

    /// Only a model on a server is remembered (a model on this computer is never asked again
    /// with fewer tools), and a model already known is nothing new to say.
    #[test]
    fn only_a_model_on_a_server_is_remembered_and_once() {
        let refs = set(&[]);
        assert_eq!(
            apply(&refs, |s| insert(s, "remote:3:llama3.2")),
            Some(vec!["remote:3:llama3.2".to_owned()])
        );
        assert_eq!(apply(&refs, |s| insert(s, "remote:3:llama3.2")), None);
        assert_eq!(apply(&refs, |s| insert(s, "local:/models/m.gguf")), None);
        assert_eq!(apply(&refs, |s| insert(s, "")), None);
        assert_eq!(listed(&refs), ["remote:3:llama3.2"]);
        assert!(is_refused(&refs, "remote:3:llama3.2"));
        // Another model on the same server was not turned down, as far as anyone knows.
        assert!(!is_refused(&refs, "remote:3:qwen3"));
        assert!(!is_refused(&refs, "local:/models/m.gguf"));
        assert!(!is_refused(&refs, ""));
    }

    /// Try tools again: one model is forgotten, the others stay, and a model that was not
    /// there is nothing to tell.
    #[test]
    fn forgetting_one_model_leaves_the_others() {
        let refs = set(&["remote:3:a", "remote:3:b", "remote:4:a"]);
        assert_eq!(
            apply(&refs, |s| s.remove("remote:3:a")),
            Some(vec!["remote:3:b".to_owned(), "remote:4:a".to_owned()])
        );
        assert_eq!(apply(&refs, |s| s.remove("remote:3:a")), None);
        assert_eq!(apply(&refs, |s| s.remove("remote:9:a")), None);
        assert_eq!(listed(&refs), ["remote:3:b", "remote:4:a"]);
    }

    /// A set that a panic poisoned asks nothing and says nothing, and never panics.
    #[test]
    fn a_poisoned_set_is_left_alone() {
        let refs = std::sync::Arc::new(set(&["remote:3:a"]));
        let held = std::sync::Arc::clone(&refs);
        let _ = std::thread::spawn(move || {
            let _guard = held.lock().unwrap();
            panic!("a turn failed");
        })
        .join();
        assert!(!is_refused(&refs, "remote:3:a"));
        assert!(listed(&refs).is_empty());
        assert_eq!(apply(&refs, |s| insert(s, "remote:3:b")), None);
    }

    /// The two commands are the main window's alone: granted there only, registered, and each
    /// checks the calling window first.
    #[test]
    fn the_commands_are_for_the_main_window_only() {
        for (command, handler) in [
            ("tools_refused_models", "pub fn tools_refused_models("),
            ("tools_refusal_forget", "pub fn tools_refusal_forget("),
        ] {
            let permission = format!("\"allow-{}\"", command.replace('_', "-"));
            assert!(
                include_str!("../capabilities/main.json").contains(&permission),
                "{command}: not granted to the main window"
            );
            for other in [
                include_str!("../capabilities/overlay.json"),
                include_str!("../capabilities/indicator.json"),
            ] {
                assert!(!other.contains(&permission), "{command}");
            }
            assert!(
                include_str!("../commands.list")
                    .lines()
                    .any(|l| l.trim() == command),
                "{command}: not in commands.list"
            );
            assert!(
                include_str!("lib.rs").contains(&format!("tools_refused::{command},")),
                "{command}: not registered"
            );
            let body = include_str!("tools_refused.rs")
                .split_once(handler)
                .unwrap()
                .1;
            let body = body.split_once('{').unwrap().1;
            let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
            assert_eq!(
                first, "crate::commands::only_main_window(window.label())?;",
                "{command}"
            );
        }
    }

    /// The window is told with the list as it is now, under the event name the webview
    /// listens for.
    #[test]
    fn the_event_carries_the_list() {
        assert_eq!(CHANGED_EVENT, "tools-refusal-changed");
        let source = include_str!("tools_refused.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        assert!(code.contains("emit_to(crate::MAIN_WINDOW, CHANGED_EVENT, list)"));
    }
}
