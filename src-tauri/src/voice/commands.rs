//! Voice's commands (the Voice contract, `src/components/voice/api.ts`): each one is granted
//! to the main window alone and checks the calling window first. The commands of this file:
//! the voice engine's status and its stop, Voice's settings, clips, and read aloud (the voices
//! are in `voices.rs`, the voice models in `models.rs`).
//!
//! Every Voice command is named in [`tests::VOICE_COMMANDS`], which a test checks against
//! `commands.list`, `capabilities/main.json` and `lib.rs`: a command added by a later task
//! goes on that list.

use std::sync::Arc;

use tauri::{Manager, State};

use super::clips::Clips;
use super::dto::{VoiceChoice, VoiceClip, VoiceClipDeleted, VoiceClipsPage, VoiceEngineStatus};
use super::engine::VoiceEngine;
use super::prefs::{self, VoicePrefs, VoicePrefsPatch};
use super::speak::Reading;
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
/// long it stays loaded and where it runs change without a restart of the app. One change at a
/// time: two quick ones are made one after the other.
pub(crate) async fn set_prefs(
    store: &store::Store,
    engine: &VoiceEngine,
    patch: VoicePrefsPatch,
) -> AppResult<VoicePrefs> {
    // From the load to the engine's update, so a change asked while another is being saved
    // (or a delete takes a voice or model out) is made on top of it rather than over it.
    let _one_at_a_time = prefs::changing().await;
    // Only what the change sends is written (Task RW3): a setting that could not be read stays
    // as it was saved.
    let fields = patch.fields();
    let next = prefs::load(store)
        .await
        .apply(patch)
        .map_err(AppError::bad_request)?;
    prefs::save_fields(store, &next, &fields).await?;
    engine.set_prefs(&next);
    Ok(next)
}

/// Records a clip of `text` spoken with the model `model_id` in the voice `voice`, and answers
/// it as `working`. It is made in the background, after the clips started before it; each
/// piece, and its end, come as the `voice-clip` event.
#[tauri::command]
pub async fn voice_clip_start(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    text: String,
    model_id: String,
    voice: VoiceChoice,
) -> AppResult<VoiceClip> {
    only_main_window(window.label())?;
    clips.start(&text, &model_id, &voice).await
}

/// Cancels clip `id`: what was made so far is kept as a shorter clip.
#[tauri::command]
pub async fn voice_clip_cancel(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    clips.cancel(&id).await
}

/// One page of clips, newest first, after `before` (the page before's `next`).
#[tauri::command]
pub async fn voice_clips(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    before: Option<String>,
) -> AppResult<VoiceClipsPage> {
    only_main_window(window.label())?;
    clips.page(before.as_deref()).await
}

/// One clip by id (0.7.0 C6: used by chat MediaRunCard after restart).
#[tauri::command]
pub async fn voice_clip(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    id: String,
) -> AppResult<Option<VoiceClip>> {
    only_main_window(window.label())?;
    clips.get(&id).await
}

/// Deletes clip `id` and the file the app made for it, and says what became of that file.
#[tauri::command]
pub async fn voice_clip_delete(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    id: String,
) -> AppResult<VoiceClipDeleted> {
    only_main_window(window.label())?;
    clips.delete(&id).await
}

/// Clip `id`'s sound, as the bytes of its WAV file, for the player.
#[tauri::command]
pub async fn voice_clip_bytes(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    id: String,
) -> AppResult<tauri::ipc::Response> {
    only_main_window(window.label())?;
    Ok(tauri::ipc::Response::new(clips.bytes(&id).await?))
}

/// *Save as…*: copies clip `id`'s file, label and all, to `path`, chosen in the save dialog,
/// never into a folder of the app's (as Studio's export checks it: Task RW3).
#[tauri::command]
pub async fn voice_clip_save_as(
    window: tauri::WebviewWindow,
    clips: State<'_, Arc<Clips>>,
    id: String,
    path: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let forbidden: Vec<std::path::PathBuf> =
        crate::permissions::forbidden_for_tools(window.app_handle())
            .into_iter()
            .map(std::path::PathBuf::from)
            .collect();
    clips.save_as(&id, &path, &forbidden).await
}

/// Speaks `text` and answers the WAV file; nothing is kept. `None` for the model or the voice
/// means the one in Voice's settings. `request_id` names the request for
/// [`voice_speak_cancel`].
#[tauri::command]
pub async fn voice_speak(
    window: tauri::WebviewWindow,
    reading: State<'_, Arc<Reading>>,
    request_id: String,
    text: String,
    model_id: Option<String>,
    voice: Option<VoiceChoice>,
) -> AppResult<tauri::ipc::Response> {
    only_main_window(window.label())?;
    let bytes = reading
        .speak(&request_id, &text, model_id.as_deref(), voice.as_ref())
        .await?;
    Ok(tauri::ipc::Response::new(bytes))
}

/// Stops the read-aloud requests named `request_id`, or every one for `None`; each ends with
/// `voice_cancelled`.
#[tauri::command]
pub async fn voice_speak_cancel(
    window: tauri::WebviewWindow,
    reading: State<'_, Arc<Reading>>,
    request_id: Option<String>,
) -> AppResult<()> {
    only_main_window(window.label())?;
    reading.cancel(request_id.as_deref());
    Ok(())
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
        "voice_reference_measure",
        "voice_reference_forget",
        "voice_create_voice",
        "voice_rename_voice",
        "voice_delete_voice",
        "voice_voice_reference",
        "voice_clip_start",
        "voice_clip_cancel",
        "voice_clips",
        "voice_clip",
        "voice_clip_delete",
        "voice_clip_bytes",
        "voice_clip_save_as",
        "voice_speak",
        "voice_speak_cancel",
        "voice_models",
        "voice_download_suggested",
        "voice_model_prepare",
        "voice_model_delete",
        "voice_search",
        "voice_repo",
        "voice_download_repo",
        "voice_inspect_files",
        "voice_add_files",
    ];

    /// The modules Voice's commands live in, each with its source. A task that puts commands
    /// in another file of `voice/` adds it here.
    pub(crate) const VOICE_COMMAND_MODULES: &[(&str, &str)] = &[
        ("commands", include_str!("commands.rs")),
        ("voices", include_str!("voices.rs")),
        ("models", include_str!("models.rs")),
        ("search", include_str!("search.rs")),
        ("import", include_str!("import.rs")),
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

    #[tokio::test(start_paused = true)]
    async fn two_quick_changes_both_stay_and_the_engine_uses_both() {
        let store = store::Store::open_in_memory().unwrap();
        let fake = Fake::new();
        let engine = fake.engine();
        engine.ensure(&kokoro()).await.unwrap();

        // Two switches flicked one after the other: the second is asked before the first is
        // saved.
        let (first, second) = tokio::join!(
            set_prefs(&store, &engine, patch(json!({"keepLoadedMinutes": 1}))),
            set_prefs(&store, &engine, patch(json!({"readAloud": true}))),
        );
        let both = VoicePrefs {
            keep_loaded_minutes: 1,
            read_aloud: true,
            ..VoicePrefs::default()
        };
        assert_eq!(first.unwrap().keep_loaded_minutes, 1);
        assert_eq!(
            second.unwrap(),
            both,
            "the second is made on top of the first"
        );
        assert_eq!(prefs::load(&store).await, both);

        // The engine has both too: it stops after the one minute.
        fake.pass(60_000);
        next_check().await;
        assert_eq!(engine.status().state, EngineState::Stopped);
    }

    /// The saved row as it is, JSON and all.
    async fn saved(store: &store::Store) -> serde_json::Value {
        store
            .get_setting::<serde_json::Value>(prefs::PREFS_KEY)
            .await
            .unwrap()
            .unwrap()
    }

    /// Task RW3 (R3-16, R3-28): a saved setting that cannot be read (a value of a newer build, a
    /// hand edit) or breaks a rule falls back to its default alone; every other setting reads
    /// as saved. The next change writes only what it changes into the saved row, so the
    /// setting that could not be read, and one this version does not know, stay as they were.
    #[tokio::test]
    async fn one_unreadable_setting_falls_back_alone_and_a_change_keeps_it_as_saved() {
        let store = store::Store::open_in_memory().unwrap();
        let engine = Fake::new().engine();
        let dir = crate::studio::test_support::Scratch::new();
        let folder = dir.path().display().to_string();
        let row = json!({
            "prefsVersion": 1, "defaultModelId": "catalog:kokoro", "runOn": "gpu",
            "readSpeed": 9.0, "keepLoadedMinutes": 0, "folder": folder, "laterThing": [1, 2],
            "defaultVoice": {"kind": "builtIn", "name": "af_heart"}
        });
        store.set_setting(prefs::PREFS_KEY, &row).await.unwrap();

        let read = prefs::load(&store).await;
        assert_eq!(
            read,
            VoicePrefs {
                default_model_id: Some("catalog:kokoro".into()),
                default_voice: VoiceChoice::BuiltIn {
                    name: "af_heart".into()
                },
                keep_loaded_minutes: 0,
                folder: Some(folder.clone()),
                ..VoicePrefs::default()
            },
            "runOn and readSpeed alone read as their defaults"
        );

        let answered = set_prefs(&store, &engine, patch(json!({"readAloud": true})))
            .await
            .unwrap();
        assert!(answered.read_aloud);
        let after = saved(&store).await;
        assert_eq!(after["readAloud"], json!(true));
        for kept in [
            "runOn",
            "readSpeed",
            "folder",
            "laterThing",
            "defaultModelId",
            "defaultVoice",
            "keepLoadedMinutes",
        ] {
            assert_eq!(after[kept], row[kept], "{kept} stays as saved");
        }
    }

    /// Task RW3 (R3-28): a folder that cannot be read never becomes the default folder on the
    /// next save.
    #[tokio::test]
    async fn an_unreadable_folder_is_never_saved_over_with_the_default() {
        let store = store::Store::open_in_memory().unwrap();
        let engine = Fake::new().engine();
        let row = json!({"prefsVersion": 1, "folder": {"drive": "E:"}, "readAloud": false});
        store.set_setting(prefs::PREFS_KEY, &row).await.unwrap();
        assert_eq!(prefs::load(&store).await.folder, None);

        set_prefs(&store, &engine, patch(json!({"readSpeed": 1.25})))
            .await
            .unwrap();
        let after = saved(&store).await;
        assert_eq!(after["folder"], row["folder"]);
        assert_eq!(after["readSpeed"], json!(1.25));
    }

    /// Task RW3 (R3-16): settings a newer version of the app saved are not saved over: a change
    /// is refused in plain words that say to update the app, and the row stays as it was.
    #[tokio::test]
    async fn settings_a_newer_version_saved_are_not_saved_over() {
        let store = store::Store::open_in_memory().unwrap();
        let engine = Fake::new().engine();
        let row = json!({"prefsVersion": 2, "readAloud": true, "runOn": "gpu"});
        store.set_setting(prefs::PREFS_KEY, &row).await.unwrap();
        assert!(prefs::load(&store).await.read_aloud, "still read");

        let refused = set_prefs(&store, &engine, patch(json!({"readAloud": false})))
            .await
            .unwrap_err();
        assert_eq!(refused.code, "voice_settings_newer");
        assert_eq!(
            refused.message,
            "These Voice settings were saved by a newer version of the app."
        );
        assert_eq!(refused.next_step, "Update the app to change them.");
        assert_eq!(saved(&store).await, row);
    }
}
