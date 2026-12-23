//! Voice's preferences (the Voice page of Settings), kept as one setting ([`PREFS_KEY`]) with a
//! version, like Studio's.
//!
//! - **Defaults**: no default model, the model's own voice, replies are not read aloud, the
//!   read-aloud speed is 1×, the voice engine stays loaded for 5 minutes after its last use,
//!   it runs where it fits ([`RunOn::Auto`]), a pause of normal length ends what a person says
//!   to Talk ([`TalkPause::Normal`]), and the Voice folder is `<home>/<app name>/voice`.
//! - **Reading** ([`load`], Task RW3): each preference is read alone; one that is missing,
//!   cannot be read or breaks a rule reads as its default, and the others as saved.
//! - **Saving** ([`save_fields`], Task RW3): only the preferences a change names are written
//!   into the saved row, so one this version does not know or could not read stays as it was;
//!   a row a newer version of the app saved is not written (`voice_settings_newer`).
//! - **Rules** ([`VoicePrefs::validate`]): the speed is within [`READ_SPEED_RANGE`] and the
//!   minutes within [`KEEP_LOADED_RANGE`] (0 keeps the engine loaded until the app quits).
//!   [`save`] checks them first and, when the folder changed, that the new folder is a full
//!   path, exists and takes files.
//! - **Changes** ([`VoicePrefs::apply`]): only the fields a [`VoicePrefsPatch`] sends change;
//!   `null` clears the default model or puts the folder back in its default place.
//! - **What is deleted** ([`forget`], Task RW1): a voice or a voice model that is deleted is
//!   taken out of every preference that names it, so nothing (Read aloud above all) asks for
//!   it again: a voice gives way to the model's own voice, and a model is no longer the
//!   default, with a built-in voice of it.
//! - **One change at a time** ([`changing`]): what loads the preferences to save them again
//!   holds it from the load to the save, so two changes never write over each other.
//! - **Talk's pause** (0.5.0 A8.2, *How long a pause ends my turn*): kept here with Voice's other
//!   settings and used by the webview alone, which turns it into the detector's end timings
//!   (`src/lib/talk/vad.ts`); the backend holds the choice and no audio. A row saved before it
//!   existed reads as Normal, and [`PREFS_VERSION`] is not raised for it.
//! - **Privacy**: the folder is a path of the person's, so `Debug` never prints it and no log
//!   line or error names it.

use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::dto::VoiceChoice;
use super::errors;
use crate::error::{AppError, AppResult};
use crate::hub::check_writable_folder;

/// The settings key the preferences are kept under, as one JSON value.
pub const PREFS_KEY: &str = "voicePrefs";
/// The version of the saved preferences.
pub const PREFS_VERSION: u32 = 1;
/// What the read-aloud speed can be set to (playback only: the engine is not asked for it).
pub const READ_SPEED_RANGE: RangeInclusive<f64> = 0.75..=1.5;
/// The minutes the voice engine may stay loaded after its last use; 0 means until the app
/// quits.
pub const KEEP_LOADED_RANGE: RangeInclusive<u32> = 0..=60;
/// The minutes the voice engine stays loaded unless the person changes it.
pub const DEFAULT_KEEP_LOADED_MINUTES: u32 = 5;
/// The folder under `<home>/<app name>` that Voice keeps its clips and voices in.
const FOLDER_NAME: &str = "voice";

/// *Run voice on*: `"auto"` or `"processor"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunOn {
    /// On the graphics card when the model fits there, else on the processor.
    #[default]
    Auto,
    /// Always on the processor.
    Processor,
}

/// *How long a pause ends my turn* (Talk, 0.5.0 A8.2): `"short"`, `"normal"` or `"long"`. The
/// webview turns each into how long a quiet gap must last before what was said is sent; the
/// backend only keeps the choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TalkPause {
    /// Sends sooner.
    Short,
    /// The wait Talk has always had.
    #[default]
    Normal,
    /// Waits for a person who stops to think.
    Long,
}

/// Voice's settings.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VoicePrefs {
    /// Which version of the preferences this is. Set only by [`load`], never by a patch.
    pub prefs_version: u32,
    /// The voice model read aloud uses, by its id; `None` when none was chosen.
    pub default_model_id: Option<String>,
    /// The voice read aloud speaks in.
    pub default_voice: VoiceChoice,
    /// *Read replies aloud*: a reply is read as it arrives.
    pub read_aloud: bool,
    /// The read-aloud speed, within [`READ_SPEED_RANGE`].
    pub read_speed: f64,
    /// *Keep the voice engine loaded*: minutes after its last use, within
    /// [`KEEP_LOADED_RANGE`]; 0 means until the app quits.
    pub keep_loaded_minutes: u32,
    /// *Run voice on*.
    pub run_on: RunOn,
    /// The folder Voice keeps clips and voices in; `None` for the default one.
    pub folder: Option<String>,
    /// *How long a pause ends my turn* in Talk. Normal for settings saved before it existed.
    pub talk_pause: TalkPause,
    /// Dismissed the "Name:" multi-speaker tip in Voice composer (0.7.0 C11).
    pub voice_names_hint_closed: bool,
    /// *Read aloud on* (0.7.0 CN3): a paired computer's id (64 hex) whose voice models read
    /// replies aloud; `None` for this computer.
    pub read_on: Option<String>,
}

impl Default for VoicePrefs {
    fn default() -> Self {
        Self {
            prefs_version: PREFS_VERSION,
            default_model_id: None,
            default_voice: VoiceChoice::Default,
            read_aloud: false,
            read_speed: 1.0,
            keep_loaded_minutes: DEFAULT_KEEP_LOADED_MINUTES,
            run_on: RunOn::Auto,
            folder: None,
            talk_pause: TalkPause::Normal,
            voice_names_hint_closed: false,
            read_on: None,
        }
    }
}

impl std::fmt::Debug for VoicePrefs {
    /// Everything but the folder, which is a path of the person's.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoicePrefs")
            .field("prefs_version", &self.prefs_version)
            .field("default_model_id", &self.default_model_id)
            .field("default_voice", &self.default_voice)
            .field("read_aloud", &self.read_aloud)
            .field("read_speed", &self.read_speed)
            .field("keep_loaded_minutes", &self.keep_loaded_minutes)
            .field("run_on", &self.run_on)
            .field("folder", &self.folder.as_ref().map(|_| "<a folder>"))
            .field("talk_pause", &self.talk_pause)
            .field("names_hint_closed", &self.voice_names_hint_closed)
            .field(
                "read_on",
                &self.read_on.as_ref().map(|_| "<a paired computer>"),
            )
            .finish()
    }
}

/// A change to [`VoicePrefs`]: only the fields sent change. For the default model and the
/// folder, a missing field keeps the value and `null` clears it.
#[derive(Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePrefsPatch {
    /// See [`VoicePrefs::default_model_id`]; `Some(None)` clears it.
    #[serde(default, with = "store::double_option")]
    pub default_model_id: Option<Option<String>>,
    /// See [`VoicePrefs::default_voice`].
    pub default_voice: Option<VoiceChoice>,
    /// See [`VoicePrefs::read_aloud`].
    pub read_aloud: Option<bool>,
    /// See [`VoicePrefs::read_speed`].
    pub read_speed: Option<f64>,
    /// See [`VoicePrefs::keep_loaded_minutes`]. Any number is read, so one that is not a
    /// whole number of minutes from 0 to 60 is refused in plain words.
    pub keep_loaded_minutes: Option<f64>,
    /// See [`VoicePrefs::run_on`].
    pub run_on: Option<RunOn>,
    /// See [`VoicePrefs::folder`]; `Some(None)` goes back to the default folder.
    #[serde(default, with = "store::double_option")]
    pub folder: Option<Option<String>>,
    /// See [`VoicePrefs::talk_pause`].
    pub talk_pause: Option<TalkPause>,
    /// See [`VoicePrefs::voice_names_hint_closed`].
    pub voice_names_hint_closed: Option<bool>,
    /// See [`VoicePrefs::read_on`]; `Some(None)` goes back to this computer.
    #[serde(default, with = "store::double_option")]
    pub read_on: Option<Option<String>>,
}

impl VoicePrefsPatch {
    /// The saved names ([`FIELDS`]) of the preferences this change sends.
    pub fn fields(&self) -> Vec<&'static str> {
        let sent = [
            self.default_model_id.is_some(),
            self.default_voice.is_some(),
            self.read_aloud.is_some(),
            self.read_speed.is_some(),
            self.keep_loaded_minutes.is_some(),
            self.run_on.is_some(),
            self.folder.is_some(),
            self.talk_pause.is_some(),
            self.voice_names_hint_closed.is_some(),
            self.read_on.is_some(),
        ];
        FIELDS
            .into_iter()
            .zip(sent)
            .filter_map(|(name, sent)| sent.then_some(name))
            .collect()
    }
}

impl VoicePrefs {
    /// The rules the preferences keep, as the sentence to show when one is broken. The folder
    /// is checked by [`save`], which can look at the disk.
    pub fn validate(&self) -> Result<(), String> {
        // A range holds no NaN, so a speed that is not a number is refused too.
        if !READ_SPEED_RANGE.contains(&self.read_speed) {
            return Err(errors::READ_SPEED_OUT_OF_RANGE.into());
        }
        if !KEEP_LOADED_RANGE.contains(&self.keep_loaded_minutes) {
            return Err(errors::KEEP_LOADED_OUT_OF_RANGE.into());
        }
        if !self.read_on.as_deref().is_none_or(valid_computer_id) {
            return Err(errors::READ_ON_UNKNOWN.into());
        }
        Ok(())
    }

    /// These preferences with `patch` applied (only the fields it sends change), if the
    /// result keeps the rules.
    pub fn apply(&self, patch: VoicePrefsPatch) -> Result<VoicePrefs, String> {
        let VoicePrefsPatch {
            default_model_id,
            default_voice,
            read_aloud,
            read_speed,
            keep_loaded_minutes,
            run_on,
            folder,
            talk_pause,
            voice_names_hint_closed,
            read_on,
        } = patch;
        let keep_loaded_minutes = match keep_loaded_minutes {
            Some(minutes) => {
                whole_minutes(minutes).ok_or_else(|| errors::KEEP_LOADED_OUT_OF_RANGE.to_owned())?
            }
            None => self.keep_loaded_minutes,
        };
        let next = VoicePrefs {
            prefs_version: self.prefs_version,
            default_model_id: default_model_id.unwrap_or_else(|| self.default_model_id.clone()),
            default_voice: default_voice.unwrap_or_else(|| self.default_voice.clone()),
            read_aloud: read_aloud.unwrap_or(self.read_aloud),
            read_speed: read_speed.unwrap_or(self.read_speed),
            keep_loaded_minutes,
            run_on: run_on.unwrap_or(self.run_on),
            folder: folder.unwrap_or_else(|| self.folder.clone()),
            talk_pause: talk_pause.unwrap_or(self.talk_pause),
            voice_names_hint_closed: voice_names_hint_closed
                .unwrap_or(self.voice_names_hint_closed),
            read_on: read_on.unwrap_or_else(|| self.read_on.clone()),
        };
        next.validate()?;
        Ok(next)
    }
}

/// Whether `id` is a paired computer's id as saved: 64 lowercase hex characters.
fn valid_computer_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `minutes` as a whole number within [`KEEP_LOADED_RANGE`], or `None` when it is not one.
fn whole_minutes(minutes: f64) -> Option<u32> {
    let range = f64::from(*KEEP_LOADED_RANGE.start())..=f64::from(*KEEP_LOADED_RANGE.end());
    // Within the range and whole, so the cast loses nothing.
    (range.contains(&minutes) && minutes.fract() == 0.0).then_some(minutes as u32)
}

/// The name of each preference as it is saved (`prefsVersion` aside), in [`VoicePrefs`]'s order.
pub(crate) const FIELDS: [&str; 10] = [
    "defaultModelId",
    "defaultVoice",
    "readAloud",
    "readSpeed",
    "keepLoadedMinutes",
    "runOn",
    "folder",
    "talkPause",
    "voiceNamesHintClosed",
    "readOn",
];

/// The saved preferences, read one by one (Task RW3): one that is missing, cannot be read (a
/// value a newer build saved, a hand edit) or breaks a rule reads as its default alone, and the
/// others as saved. The defaults when none were saved or the row is not an object of them.
pub async fn load(store: &store::Store) -> VoicePrefs {
    match store.get_setting::<serde_json::Value>(PREFS_KEY).await {
        Ok(Some(serde_json::Value::Object(saved))) => read_fields(&saved),
        Ok(Some(_)) => {
            tracing::warn!(
                "the saved Voice preferences are not a set of settings; using the defaults"
            );
            VoicePrefs::default()
        }
        Ok(None) => VoicePrefs::default(),
        Err(e) => {
            tracing::warn!(
                "the saved Voice preferences could not be read ({e}); using the defaults"
            );
            VoicePrefs::default()
        }
    }
}

/// The version the row `saved` was written at; [`PREFS_VERSION`] when it names none.
fn version_of(saved: &serde_json::Map<String, serde_json::Value>) -> u64 {
    saved
        .get("prefsVersion")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(u64::from(PREFS_VERSION))
}

/// The preferences in the saved row `saved`, each read alone ([`load`]).
fn read_fields(saved: &serde_json::Map<String, serde_json::Value>) -> VoicePrefs {
    fn field<T: serde::de::DeserializeOwned>(
        saved: &serde_json::Map<String, serde_json::Value>,
        name: &str,
        keeps: impl Fn(&T) -> bool,
        default: T,
    ) -> T {
        match saved
            .get(name)
            .map(|v| serde_json::from_value::<T>(v.clone()))
        {
            None => default,
            Some(Ok(value)) if keeps(&value) => value,
            Some(_) => {
                tracing::warn!(
                    setting = name,
                    "a saved Voice setting cannot be read; using its default"
                );
                default
            }
        }
    }
    let d = VoicePrefs::default();
    let any = |_: &_| true;
    VoicePrefs {
        prefs_version: u32::try_from(version_of(saved)).unwrap_or(u32::MAX),
        default_model_id: field(saved, "defaultModelId", any, d.default_model_id),
        default_voice: field(
            saved,
            "defaultVoice",
            |_: &VoiceChoice| true,
            d.default_voice,
        ),
        read_aloud: field(saved, "readAloud", |_: &bool| true, d.read_aloud),
        read_speed: field(
            saved,
            "readSpeed",
            |s| READ_SPEED_RANGE.contains(s),
            d.read_speed,
        ),
        keep_loaded_minutes: field(
            saved,
            "keepLoadedMinutes",
            |m| KEEP_LOADED_RANGE.contains(m),
            d.keep_loaded_minutes,
        ),
        run_on: field(saved, "runOn", |_: &RunOn| true, d.run_on),
        folder: field(saved, "folder", |_: &Option<String>| true, d.folder),
        talk_pause: field(saved, "talkPause", |_: &TalkPause| true, d.talk_pause),
        voice_names_hint_closed: field(
            saved,
            "voiceNamesHintClosed",
            |_: &bool| true,
            d.voice_names_hint_closed,
        ),
        read_on: field(
            saved,
            "readOn",
            |v: &Option<String>| v.as_deref().is_none_or(valid_computer_id),
            d.read_on,
        ),
    }
}

/// Saves every preference of `prefs` ([`save_fields`] with all of [`FIELDS`]), as the tests
/// set the settings up; a change from the webview saves only what it sends.
#[cfg(test)]
pub async fn save(store: &store::Store, prefs: &VoicePrefs) -> AppResult<()> {
    save_fields(store, prefs, &FIELDS).await
}

/// Saves the preferences of `prefs` named in `fields` once they keep the rules
/// ([`VoicePrefs::validate`], refused as `bad_request`) and, when the folder changed, the new
/// folder passes its check. A folder saved earlier is not checked again, so other settings
/// still save while it is away (a drive unplugged).
///
/// They are written into the saved row as it is (Task RW3): a preference not named, one this
/// version does not know and one it could not read stay as they were, so a fall-back to a
/// default ([`load`]) is never saved over what was saved. A row a newer version of the app
/// saved is not written ([`errors::settings_newer`]), nor is one that could not be read from
/// the database.
pub async fn save_fields(
    store: &store::Store,
    prefs: &VoicePrefs,
    fields: &[&str],
) -> AppResult<()> {
    prefs.validate().map_err(AppError::bad_request)?;
    let mut saved = match store.get_setting::<serde_json::Value>(PREFS_KEY).await? {
        Some(serde_json::Value::Object(saved)) => saved,
        _ => serde_json::Map::new(),
    };
    if version_of(&saved) > u64::from(PREFS_VERSION) {
        return Err(errors::settings_newer());
    }
    if fields.contains(&"folder")
        && let Some(folder) = &prefs.folder
        && read_fields(&saved).folder.as_ref() != Some(folder)
    {
        check_folder(PathBuf::from(folder)).await?;
    }
    let serde_json::Value::Object(all) = serde_json::to_value(prefs).map_err(AppError::internal)?
    else {
        return Err(AppError::internal(
            "the Voice preferences are not an object",
        ));
    };
    for name in fields {
        if let Some(value) = all.get(*name) {
            saved.insert((*name).to_owned(), value.clone());
        }
    }
    saved.insert("prefsVersion".to_owned(), PREFS_VERSION.into());
    store
        .set_setting(PREFS_KEY, &serde_json::Value::Object(saved))
        .await?;
    Ok(())
}

/// Held from a load of the preferences to their save ([`changing`]).
static CHANGE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Held by whatever loads the preferences to save them changed: two changes are made one after
/// the other, the later on top of the earlier, never over it.
pub(crate) type Changing = tokio::sync::MutexGuard<'static, ()>;

/// Waits for the changes before to be saved, then holds the preferences until it is dropped.
pub(crate) async fn changing() -> Changing {
    CHANGE.lock().await
}

/// What was deleted, for [`forget`].
#[derive(Debug, Clone, Copy)]
pub(crate) enum Gone<'a> {
    /// A voice of the person's, by its id.
    Voice(&'a str),
    /// A voice model, by its id.
    Model(&'a str),
}

/// Takes `gone` out of every preference that names it, while the caller holds [`changing`]
/// (Task RW1). A voice of the person's that was the default voice gives way to the model's own
/// voice. A model that was the default model is the default no more, and a built-in voice that
/// was the default goes with it, since its name is that model's; a voice of the person's stays,
/// as any model that clones speaks it. Whether anything changed (and was saved).
pub(crate) async fn forget(
    store: &store::Store,
    _changing: &Changing,
    gone: Gone<'_>,
) -> AppResult<bool> {
    let mut prefs = load(store).await;
    let changed = match gone {
        Gone::Voice(id) => {
            let named =
                matches!(&prefs.default_voice, VoiceChoice::Own { voice_id } if voice_id == id);
            if named {
                prefs.default_voice = VoiceChoice::Default;
            }
            named
        }
        Gone::Model(id) => {
            let named = prefs.default_model_id.as_deref() == Some(id);
            if named {
                prefs.default_model_id = None;
                if matches!(prefs.default_voice, VoiceChoice::BuiltIn { .. }) {
                    prefs.default_voice = VoiceChoice::Default;
                }
            }
            named
        }
    };
    if !changed {
        return Ok(false);
    }
    let fields: &[&str] = match gone {
        Gone::Voice(_) => &["defaultVoice"],
        Gone::Model(_) => &["defaultModelId", "defaultVoice"],
    };
    match save_fields(store, &prefs, fields).await {
        Ok(()) => {
            tracing::info!("a deleted voice or model was taken out of the Voice preferences");
            Ok(true)
        }
        // Settings a newer version saved are left as they are; the delete goes on (Read aloud
        // speaks with another model when the saved one is gone).
        Err(e) if e.code == errors::SETTINGS_NEWER => {
            tracing::warn!("a deleted voice or model stays named in newer Voice preferences");
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

/// A folder the person picked for Voice: it is a full path (clips keep where they are), and
/// it exists and takes files (the models folder's check). Its errors never name it.
async fn check_folder(folder: PathBuf) -> AppResult<()> {
    if !folder.is_absolute() {
        return Err(errors::folder_not_full_path());
    }
    tokio::task::spawn_blocking(move || check_writable_folder(&folder))
        .await
        .map_err(AppError::internal)?
}

/// The folder Voice keeps clips and voices in when the person chose none:
/// `<home>/<app name>/voice`.
pub fn default_folder(home: &Path, app_name: &str) -> PathBuf {
    home.join(app_name).join(FOLDER_NAME)
}

/// The folder Voice keeps clips and voices in: the one in `prefs`, or the default
/// `<home>/<app name>/voice`.
#[allow(
    dead_code,
    reason = "0.3.0 Voice contract: the clips and the voices of the next tasks are kept there"
)]
pub fn voice_folder(app: &AppHandle, prefs: &VoicePrefs) -> PathBuf {
    match &prefs.folder {
        Some(folder) => PathBuf::from(folder),
        None => app_default_folder(app),
    }
}

/// [`default_folder`] for this app: the folder the app makes when it is not there.
pub fn app_default_folder(app: &AppHandle) -> PathBuf {
    default_folder(
        &app.path().home_dir().unwrap_or_else(|_| PathBuf::from(".")),
        &app.package_info().name,
    )
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::studio::test_support::Scratch;

    fn patch(v: Value) -> VoicePrefsPatch {
        serde_json::from_value(v).unwrap()
    }

    fn with_folder(dir: &Path) -> VoicePrefs {
        VoicePrefs {
            folder: Some(dir.to_string_lossy().into_owned()),
            ..VoicePrefs::default()
        }
    }

    #[test]
    fn the_defaults_are_the_designs() {
        let p = VoicePrefs::default();
        assert_eq!((PREFS_KEY, PREFS_VERSION), ("voicePrefs", 1));
        assert_eq!(p.prefs_version, 1);
        assert_eq!(p.default_model_id, None);
        assert_eq!(p.default_voice, VoiceChoice::Default);
        assert!(!p.read_aloud);
        assert_eq!(p.read_speed, 1.0);
        assert_eq!(p.keep_loaded_minutes, 5);
        assert_eq!(p.run_on, RunOn::Auto);
        assert_eq!(p.talk_pause, TalkPause::Normal);
        assert_eq!(p.folder, None);
        assert_eq!(p.validate(), Ok(()));
    }

    #[test]
    fn prefs_serialise_as_the_contract_shapes_them() {
        let v = serde_json::to_value(VoicePrefs::default()).unwrap();
        assert_eq!(
            v,
            json!({
                "prefsVersion": 1, "defaultModelId": null, "defaultVoice": {"kind": "default"},
                "readAloud": false, "readSpeed": 1.0, "keepLoadedMinutes": 5, "runOn": "auto",
                "talkPause": "normal", "folder": null, "voiceNamesHintClosed": false,
                "readOn": null
            })
        );
        let p = VoicePrefs {
            default_model_id: Some("catalog:kokoro-82m".into()),
            default_voice: VoiceChoice::BuiltIn {
                name: "af_heart".into(),
            },
            read_aloud: true,
            read_speed: 1.25,
            keep_loaded_minutes: 0,
            run_on: RunOn::Processor,
            talk_pause: TalkPause::Long,
            folder: Some("/voices".into()),
            ..VoicePrefs::default()
        };
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["runOn"], json!("processor"));
        assert_eq!(v["talkPause"], json!("long"));
        assert_eq!(
            v["defaultVoice"],
            json!({"kind": "builtIn", "name": "af_heart"})
        );
        assert_eq!(serde_json::from_value::<VoicePrefs>(v).unwrap(), p);
    }

    #[test]
    fn the_speed_is_between_three_quarters_and_one_and_a_half() {
        for bad in [0.74, 1.51, 0.0, -1.0, f64::NAN, f64::INFINITY] {
            let p = VoicePrefs {
                read_speed: bad,
                ..VoicePrefs::default()
            };
            assert_eq!(
                p.validate(),
                Err("Choose a speed from 0.75× to 1.5×.".into()),
                "{bad}"
            );
        }
        for good in [0.75, 1.0, 1.5] {
            let p = VoicePrefs {
                read_speed: good,
                ..VoicePrefs::default()
            };
            assert_eq!(p.validate(), Ok(()), "{good}");
        }
    }

    #[test]
    fn the_engine_stays_loaded_for_0_to_60_minutes() {
        let p = VoicePrefs {
            keep_loaded_minutes: 61,
            ..VoicePrefs::default()
        };
        assert_eq!(
            p.validate(),
            Err("Choose a whole number of minutes from 0 to 60.".into())
        );
        for good in [0, 5, 60] {
            let p = VoicePrefs {
                keep_loaded_minutes: good,
                ..VoicePrefs::default()
            };
            assert_eq!(p.validate(), Ok(()), "{good}");
        }
        // A patch may carry any number: what is not a whole number from 0 to 60 is refused in
        // plain words, never by a failure to read the patch.
        for bad in [json!(-1), json!(61), json!(2.5), json!(1e12)] {
            assert_eq!(
                VoicePrefs::default().apply(patch(json!({"keepLoadedMinutes": bad}))),
                Err("Choose a whole number of minutes from 0 to 60.".into()),
                "{bad}"
            );
        }
        for (sent, kept) in [(json!(0), 0), (json!(60), 60), (json!(12.0), 12)] {
            assert_eq!(
                VoicePrefs::default()
                    .apply(patch(json!({"keepLoadedMinutes": sent})))
                    .unwrap()
                    .keep_loaded_minutes,
                kept
            );
        }
    }

    #[test]
    fn a_patch_changes_only_the_fields_it_sends() {
        let p = VoicePrefs {
            default_model_id: Some("catalog:kokoro-82m".into()),
            read_speed: 1.25,
            folder: Some("/voices".into()),
            ..VoicePrefs::default()
        };
        assert_eq!(p.apply(patch(json!({}))).unwrap(), p);
        let q = p.apply(patch(json!({"readAloud": true}))).unwrap();
        assert_eq!(
            q,
            VoicePrefs {
                read_aloud: true,
                ..p.clone()
            }
        );
        // `null` clears the default model and puts the folder back in its default place.
        let cleared = p
            .apply(patch(json!({"defaultModelId": null, "folder": null})))
            .unwrap();
        assert_eq!((cleared.default_model_id, cleared.folder), (None, None));
        assert_eq!(cleared.read_speed, 1.25);
    }

    #[test]
    fn a_patch_sets_every_field_it_names_but_never_the_version() {
        let q = VoicePrefs::default()
            .apply(patch(json!({
                "prefsVersion": 9,
                "defaultModelId": "repo:0123456789abcdef",
                "defaultVoice": {"kind": "own", "voiceId": "v1"},
                "readAloud": true,
                "readSpeed": 0.75,
                "keepLoadedMinutes": 0,
                "runOn": "processor",
                "talkPause": "long",
                "folder": "/voices"
            })))
            .unwrap();
        assert_eq!(
            q,
            VoicePrefs {
                prefs_version: PREFS_VERSION,
                default_model_id: Some("repo:0123456789abcdef".into()),
                default_voice: VoiceChoice::Own {
                    voice_id: "v1".into()
                },
                read_aloud: true,
                read_speed: 0.75,
                keep_loaded_minutes: 0,
                run_on: RunOn::Processor,
                talk_pause: TalkPause::Long,
                folder: Some("/voices".into()),
                voice_names_hint_closed: false,
                read_on: None,
            }
        );
    }

    #[test]
    fn read_aloud_on_takes_a_paired_computer_id_or_this_computer() {
        let id = "ab".repeat(32);
        let q = VoicePrefs::default()
            .apply(patch(json!({ "readOn": id })))
            .unwrap();
        assert_eq!(q.read_on.as_deref(), Some(id.as_str()));
        let back = q.apply(patch(json!({ "readOn": null }))).unwrap();
        assert_eq!(back.read_on, None);
        assert_eq!(
            VoicePrefs::default().apply(patch(json!({ "readOn": "../other" }))),
            Err(errors::READ_ON_UNKNOWN.into())
        );
        let shown = format!("{q:?}");
        assert!(!shown.contains(&id), "{shown}");
        let mut saved = serde_json::Map::new();
        saved.insert("readOn".into(), json!("not-an-id"));
        assert_eq!(read_fields(&saved).read_on, None);
    }

    #[test]
    fn a_patch_that_breaks_a_rule_is_refused() {
        assert_eq!(
            VoicePrefs::default().apply(patch(json!({"readSpeed": 2.0}))),
            Err("Choose a speed from 0.75× to 1.5×.".into())
        );
    }

    #[test]
    fn the_folder_is_never_printed() {
        let shown = format!("{:?}", with_folder(Path::new("/home/mira/my voices")));
        assert!(!shown.contains("mira"), "{shown}");
        assert!(shown.contains("<a folder>"), "{shown}");
    }

    /// 0.5.0 A8.2: `Debug` is written by hand (it hides the folder), so a field it does not list
    /// is a field no log line can show.
    #[test]
    fn debug_lists_the_talk_pause() {
        let p = VoicePrefs {
            talk_pause: TalkPause::Long,
            ..with_folder(Path::new("/home/mira/my voices"))
        };
        let shown = format!("{p:?}");
        assert!(shown.contains("talk_pause: Long"), "{shown}");
        assert!(!shown.contains("mira"), "{shown}");
    }

    /// 0.5.0 A8.2: every saved name but the version is a field a change can name, so a
    /// preference that is added to the struct and not to `FIELDS` is found here.
    #[test]
    fn every_saved_name_but_the_version_is_a_field() {
        let serde_json::Value::Object(all) = serde_json::to_value(VoicePrefs::default()).unwrap()
        else {
            panic!("the preferences are an object");
        };
        let mut saved: Vec<&str> = all
            .keys()
            .map(String::as_str)
            .filter(|name| *name != "prefsVersion")
            .collect();
        let mut named = FIELDS.to_vec();
        saved.sort_unstable();
        named.sort_unstable();
        assert_eq!(saved, named);
    }

    /// 0.5.0 A8.2: *How long a pause ends my turn* is Normal until it is chosen; a row saved
    /// before it existed (0.4.1's) reads as Normal with everything else as saved, and the
    /// version stays 1; a patch sets it alone, and it is saved beside what was there; a saved
    /// choice that is none of the three reads as Normal and nothing else.
    #[tokio::test]
    async fn talk_pause_defaults_to_normal_and_reads_old_files() {
        assert_eq!(TalkPause::default(), TalkPause::Normal);
        assert_eq!(VoicePrefs::default().talk_pause, TalkPause::Normal);

        // A row as 0.4.1 saved it: no `talkPause` in it.
        let store = store::Store::open_in_memory().unwrap();
        let old = json!({
            "prefsVersion": 1, "defaultModelId": "catalog:kokoro-82m",
            "defaultVoice": {"kind": "default"}, "readAloud": true, "readSpeed": 1.25,
            "keepLoadedMinutes": 0, "runOn": "processor", "folder": null
        });
        store.set_setting(PREFS_KEY, &old).await.unwrap();
        let read = load(&store).await;
        assert_eq!(read.talk_pause, TalkPause::Normal);
        assert_eq!(
            read,
            VoicePrefs {
                default_model_id: Some("catalog:kokoro-82m".into()),
                read_aloud: true,
                read_speed: 1.25,
                keep_loaded_minutes: 0,
                run_on: RunOn::Processor,
                ..VoicePrefs::default()
            }
        );
        assert_eq!(read.prefs_version, PREFS_VERSION);

        // A patch that names it sets it alone.
        let short = patch(json!({"talkPause": "short"}));
        assert_eq!(short.fields(), vec!["talkPause"]);
        let next = read.apply(short).unwrap();
        assert_eq!(
            next,
            VoicePrefs {
                talk_pause: TalkPause::Short,
                ..read.clone()
            }
        );

        // Saved with the change's own names: it lands in the row beside what was there, and the
        // version is the one it was.
        save_fields(&store, &next, &["talkPause"]).await.unwrap();
        let saved: Value = store.get_setting(PREFS_KEY).await.unwrap().unwrap();
        assert_eq!(saved["talkPause"], json!("short"));
        assert_eq!(saved["prefsVersion"], json!(1));
        for kept in [
            "defaultModelId",
            "readAloud",
            "readSpeed",
            "keepLoadedMinutes",
            "runOn",
        ] {
            assert_eq!(saved[kept], old[kept], "{kept} stays as saved");
        }
        assert_eq!(load(&store).await, next);

        // Every choice is read back as it was saved.
        for choice in [TalkPause::Short, TalkPause::Normal, TalkPause::Long] {
            let chosen = VoicePrefs {
                talk_pause: choice,
                ..VoicePrefs::default()
            };
            save(&store, &chosen).await.unwrap();
            assert_eq!(load(&store).await, chosen);
        }

        // A saved choice that is none of the three reads as Normal alone, the rest as saved;
        // so does one that is not a word.
        for bad in [json!("forever"), json!("Short"), json!(2), json!(null)] {
            store
                .set_setting(PREFS_KEY, &json!({"readAloud": true, "talkPause": bad}))
                .await
                .unwrap();
            assert_eq!(
                load(&store).await,
                VoicePrefs {
                    read_aloud: true,
                    ..VoicePrefs::default()
                },
                "{bad}"
            );
        }

        // Words the backend cannot use are refused when they are sent, not turned into Normal.
        assert!(
            serde_json::from_value::<VoicePrefsPatch>(json!({"talkPause": "forever"})).is_err()
        );
    }

    #[test]
    fn the_default_folder_is_voice_under_the_apps_folder_at_home() {
        assert_eq!(
            default_folder(Path::new("/home/mira"), "harnessUI"),
            Path::new("/home/mira").join("harnessUI").join("voice")
        );
    }

    #[tokio::test]
    async fn saved_prefs_read_back() {
        let store = store::Store::open_in_memory().unwrap();
        assert_eq!(load(&store).await, VoicePrefs::default());
        let p = VoicePrefs {
            default_model_id: Some("catalog:kokoro-82m".into()),
            default_voice: VoiceChoice::BuiltIn {
                name: "af_heart".into(),
            },
            read_aloud: true,
            read_speed: 1.5,
            keep_loaded_minutes: 0,
            run_on: RunOn::Processor,
            ..VoicePrefs::default()
        };
        save(&store, &p).await.unwrap();
        assert_eq!(load(&store).await, p);
        let saved: Value = store.get_setting(PREFS_KEY).await.unwrap().unwrap();
        assert_eq!(saved["prefsVersion"], json!(1));
        assert_eq!(saved["keepLoadedMinutes"], json!(0));
    }

    #[tokio::test]
    async fn prefs_saved_without_newer_fields_read_with_defaults() {
        let store = store::Store::open_in_memory().unwrap();
        store
            .set_setting(PREFS_KEY, &json!({"readAloud": true}))
            .await
            .unwrap();
        let p = load(&store).await;
        assert!(p.read_aloud);
        assert_eq!(
            (p.read_speed, p.keep_loaded_minutes, p.run_on),
            (1.0, 5, RunOn::Auto)
        );
    }

    /// Task RW3: a row that is not a set of settings reads as the defaults; a setting that
    /// cannot be read or breaks a rule reads as its default alone, the others as saved.
    #[tokio::test]
    async fn missing_unreadable_or_broken_prefs_read_as_their_defaults_alone() {
        let store = store::Store::open_in_memory().unwrap();
        store
            .set_setting(PREFS_KEY, &json!("not prefs"))
            .await
            .unwrap();
        assert_eq!(load(&store).await, VoicePrefs::default());
        let read_aloud = VoicePrefs {
            read_aloud: true,
            ..VoicePrefs::default()
        };
        for saved in [
            json!({"readAloud": true, "runOn": "card"}),
            json!({"readAloud": true, "readSpeed": 3.0}),
            json!({"readAloud": true, "keepLoadedMinutes": 600}),
            json!({"readAloud": true, "defaultVoice": {"kind": "later"}}),
        ] {
            store.set_setting(PREFS_KEY, &saved).await.unwrap();
            assert_eq!(load(&store).await, read_aloud, "{saved}");
        }
    }

    #[tokio::test]
    async fn save_refuses_prefs_that_break_a_rule() {
        let store = store::Store::open_in_memory().unwrap();
        let fast = VoicePrefs {
            read_speed: 2.0,
            ..VoicePrefs::default()
        };
        let err = save(&store, &fast).await.unwrap_err();
        assert_eq!(
            (err.code.as_str(), err.message.as_str()),
            ("bad_request", "Choose a speed from 0.75× to 1.5×.")
        );
        assert_eq!(load(&store).await, VoicePrefs::default());
    }

    #[tokio::test]
    async fn a_folder_must_be_a_full_path_that_exists_and_takes_files() {
        let store = store::Store::open_in_memory().unwrap();
        let scratch = Scratch::new();

        let missing = scratch.path().join("missing");
        let err = save(&store, &with_folder(&missing)).await.unwrap_err();
        assert_eq!(err.message, "Pick an existing folder.");
        // Nothing of the folder's path is in the error.
        assert!(!err.details.contains("missing"), "{}", err.details);

        let file = scratch.write("a file", b"not a folder");
        let err = save(&store, &with_folder(&file)).await.unwrap_err();
        assert_eq!(err.message, "Pick an existing folder.");

        // "." exists and takes files, but it means wherever the app was started.
        for relative in [".", "voices"] {
            let err = save(&store, &with_folder(Path::new(relative)))
                .await
                .unwrap_err();
            assert_eq!(
                (
                    err.code.as_str(),
                    err.message.as_str(),
                    err.next_step.as_str()
                ),
                (
                    "bad_request",
                    "Pick an existing folder.",
                    "Choose the folder again."
                ),
                "{relative}"
            );
        }
        assert_eq!(load(&store).await.folder, None);

        let good = scratch.path().join("voices");
        std::fs::create_dir(&good).unwrap();
        save(&store, &with_folder(&good)).await.unwrap();
        assert_eq!(load(&store).await, with_folder(&good));
        assert!(!good.join(".write-test").exists());
    }

    #[tokio::test]
    async fn a_saved_folder_is_checked_only_when_it_changes() {
        let store = store::Store::open_in_memory().unwrap();
        let scratch = Scratch::new();
        let folder = scratch.path().join("voices");
        std::fs::create_dir(&folder).unwrap();
        save(&store, &with_folder(&folder)).await.unwrap();

        // The folder goes away (a drive unplugged): other settings still save.
        std::fs::remove_dir(&folder).unwrap();
        let p = VoicePrefs {
            read_aloud: true,
            ..with_folder(&folder)
        };
        save(&store, &p).await.unwrap();
        assert_eq!(load(&store).await, p);
    }
}
