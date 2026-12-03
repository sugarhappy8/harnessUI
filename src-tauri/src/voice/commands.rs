//! Voice's commands (the Voice contract, `src/components/voice/api.ts`): each one is granted
//! to the main window alone and checks the calling window first. The commands of this file:
//! the voice engine's status and its stop, and Voice's settings.
//!
//! Every Voice command is named in [`tests::VOICE_COMMANDS`], which a test checks against
//! `commands.list`, `capabilities/main.json` and `lib.rs`: a command added by a later task
//! goes on that list.

use std::sync::Arc;

use tauri::State;

use super::dto::VoiceEngineStatus;
use super::engine::VoiceEngine;
use super::prefs::{self, VoicePrefs, VoicePrefsPatch};
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// The voice engine as it is now (its changes come as the `voice-engine` event).
#[tauri::command]
pub async fn voice_engine_status(
    window: tauri::WebviewWindow,
    engine: State<'_, Arc<VoiceEngine>>,
) -> AppResult<VoiceEngineStatus> {
    only_main_window(window.label())?;
    Ok(engine.status())
}

/// Stops the voice engine. What it was speaking, and what waited to be spoken, ends as
/// stopped; it starts again at its next use.
#[tauri::command]
pub async fn voice_engine_stop(
    window: tauri::WebviewWindow,
    engine: State<'_, Arc<VoiceEngine>>,
) -> AppResult<()> {
    only_main_window(window.label())?;
    engine.stop().await;
    Ok(())
}

/// Voice's settings, as saved.
#[tauri::command]
pub async fn voice_prefs(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<VoicePrefs> {
    only_main_window(window.label())?;
    Ok(prefs::load(&state.store).await)
}

/// Changes the fields of Voice's settings that `patch` sends, and answers them all. A value
/// outside its rule is refused in plain words and nothing is saved.
#[tauri::command]
pub async fn voice_set_prefs(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    engine: State<'_, Arc<VoiceEngine>>,
    patch: VoicePrefsPatch,
) -> AppResult<VoicePrefs> {
    only_main_window(window.label())?;
    set_prefs(&state.store, &engine, patch).await
}

/// The saved preferences with `patch` applied: checked, saved, and told to the engine, so how
/// long it stays loaded and where it runs change without a restart of the app.
pub(crate) async fn set_prefs(
    store: &store::Store,
    engine: &VoiceEngine,
    patch: VoicePrefsPatch,
) -> AppResult<VoicePrefs> {
    let next = prefs::load(store)
        .await
        .apply(patch)
        .map_err(AppError::bad_request)?;
    prefs::save(store, &next).await?;
    engine.set_prefs(&next);
    Ok(next)
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::json;

    use super::*;
    use crate::voice::dto::EngineState;
    use crate::voice::engine::tests::{Fake, kokoro, next_check};
    use crate::voice::prefs::RunOn;

    /// Every Voice command. A task that adds one adds its name here.
    pub(crate) const VOICE_COMMANDS: &[&str] = &[
        "voice_engine_status",
        "voice_engine_stop",
        "voice_prefs",
        "voice_set_prefs",
        "voice_consent",
        "voice_voices",
        "voice_reference_analyze",
        "voice_reference_preview",
        "voice_create_voice",
        "voice_rename_voice",
        "voice_delete_voice",
        "voice_voice_reference",
    ];

    /// The modules Voice's commands live in, each with its source. A task that puts commands
    /// in another file of `voice/` adds it here.
    pub(crate) const VOICE_COMMAND_MODULES: &[(&str, &str)] = &[
        ("commands", include_str!("commands.rs")),
        ("voices", include_str!("voices.rs")),
    ];

    /// The names of the `#[tauri::command]` functions in `source`'s product code.
    fn commands_in(source: &str) -> Vec<String> {
        let product = &source[..source.find("\n#[cfg(test)]\n").unwrap_or(source.len())];
        product
            .split("#[tauri::command]\npub async fn ")
            .skip(1)
            .map(|rest| rest[..rest.find('(').expect("a command's name")].to_owned())
            .collect()
    }

    #[test]
    fn every_voice_command_is_listed_granted_registered_and_checks_the_window_first() {
        let list = include_str!("../../commands.list");
        let main = include_str!("../../capabilities/main.json");
        let others = [
            include_str!("../../capabilities/overlay.json"),
            include_str!("../../capabilities/indicator.json"),
        ];
        let lib = include_str!("../lib.rs");
        for c in VOICE_COMMANDS {
            assert!(list.lines().any(|l| l.trim() == *c), "{c} is not listed");
            let grant = format!("\"allow-{}\"", c.replace('_', "-"));
            assert!(main.contains(&grant), "main.json lacks {grant}");
            for other in others {
                assert!(
                    !other.contains(&grant),
                    "{grant} is for the main window alone"
                );
            }
            let start = format!("pub async fn {c}(");
            let (module, source) = VOICE_COMMAND_MODULES
                .iter()
                .find(|(_, source)| source.contains(&start))
                .unwrap_or_else(|| panic!("{c} is in none of the modules"));
            // A `#[tauri::command]` function is registered by its own module path (a
            // re-export does not work in generate_handler!).
            assert!(
                lib.contains(&format!("voice::{module}::{c},")),
                "{c} is not registered"
            );
            // A checkout on Windows ends its lines in "\r\n".
            let source = source.replace("\r\n", "\n");
            let body = &source[source.find(&start).expect("the command")..];
            let first = body[body.find('{').expect("its body") + 1..].trim_start();
            assert!(
                first.starts_with("only_main_window(window.label())?;"),
                "{c} must check the window first"
            );
        }
        // And the other way: nothing of Voice is listed, or is a command, without being here.
        for listed in list
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("voice_"))
        {
            assert!(VOICE_COMMANDS.contains(&listed), "{listed}");
        }
        for (module, source) in VOICE_COMMAND_MODULES {
            let found = commands_in(&source.replace("\r\n", "\n"));
            assert!(!found.is_empty(), "{module} has no command");
            for command in found {
                assert!(
                    VOICE_COMMANDS.contains(&command.as_str()),
                    "{command} in {module}"
                );
            }
        }
    }

    fn patch(v: serde_json::Value) -> VoicePrefsPatch {
        serde_json::from_value(v).unwrap()
    }

    #[tokio::test]
    async fn a_change_that_breaks_a_rule_is_refused_in_plain_words_and_nothing_is_saved() {
        let store = store::Store::open_in_memory().unwrap();
        let engine = Fake::new().engine();
        for (sent, words) in [
            (
                json!({"readSpeed": 0.5}),
                "Choose a speed from 0.75× to 1.5×.",
            ),
            (
                json!({"readSpeed": 1.6}),
                "Choose a speed from 0.75× to 1.5×.",
            ),
            (
                json!({"keepLoadedMinutes": 61}),
                "Choose a whole number of minutes from 0 to 60.",
            ),
            (
                json!({"keepLoadedMinutes": -5}),
                "Choose a whole number of minutes from 0 to 60.",
            ),
            (
                json!({"readAloud": true, "folder": "/no/such/folder/for/voice"}),
                "Pick an existing folder.",
            ),
            (json!({"folder": "voices"}), "Pick an existing folder."),
        ] {
            let err = set_prefs(&store, &engine, patch(sent.clone()))
                .await
                .unwrap_err();
            assert_eq!(err.code, "bad_request", "{sent}");
            assert_eq!(err.message, words, "{sent}");
            assert!(!err.details.contains("folder"), "{}", err.details);
        }
        assert_eq!(prefs::load(&store).await, VoicePrefs::default());
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_is_saved_answered_and_used_by_the_engine_at_once() {
        let store = store::Store::open_in_memory().unwrap();
        let fake = Fake::new();
        let engine = fake.engine();
        engine.ensure(&kokoro()).await.unwrap();

        let answered = set_prefs(
            &store,
            &engine,
            patch(json!({"keepLoadedMinutes": 1, "runOn": "processor", "readSpeed": 1.25})),
        )
        .await
        .unwrap();
        assert_eq!(
            answered,
            VoicePrefs {
                keep_loaded_minutes: 1,
                run_on: RunOn::Processor,
                read_speed: 1.25,
                ..VoicePrefs::default()
            }
        );
        assert_eq!(prefs::load(&store).await, answered);

        // The engine that was running stops after the one minute now.
        fake.pass(60_000);
        next_check().await;
        assert_eq!(engine.status().state, EngineState::Stopped);
        // And its next start is on the processor.
        assert!(engine.ensure(&kokoro()).await.unwrap().on_processor);
    }
}
