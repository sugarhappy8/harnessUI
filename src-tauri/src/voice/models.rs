//! Voice models (0.3.0, design 6.3): the installed list and the signed catalog's suggestions
//! (`voice_models`), a suggested model's download (`voice_download_suggested`), its first load
//! (`voice_model_prepare`) and its delete (`voice_model_delete`).
//!
//! - **Download.** One `DownloadManager` group holds the backbone and the mmproj, each checked
//!   by its size and SHA-256, placed in the models folder as a chat download is
//!   (`<models>/<owner>/<repo>/<path>`, `hub::download_destination`). Its saved metadata's
//!   [`VoiceGroup`] says what row it makes. When both files are checked, both headers are
//!   read from disk and the verdict must be "works" ([`register`]); then the row is inserted.
//!   A model Voice can't run removes only the files its group wrote, and says why. A voice
//!   download never adds a chat model or a Studio model.
//! - **Files in use.** Both files of every voice model count as in use for every delete in the
//!   models folder ([`voice_model_paths`], read by `hub::app_model_files`), and a voice
//!   model's delete removes only files no chat, Studio or other voice model uses, no download
//!   writes, and that the person did not bring (`local`).
//! - **Privacy.** A model is named by its id in logs and errors; its files by nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use models::catalog::Catalog;
use models::download::FileSpec;
use models::voice::{VoiceEntry, VoiceVerdict, voice_catalog};
use serde::{Deserialize, Serialize};
use store::{VoiceFile, VoiceModelRow, VoiceSource};
use tauri::{AppHandle, Emitter, Manager, State};

use super::dto::{SuggestedVoiceModel, VoiceModel, VoiceModels};
use super::engine::{VoiceEngine, file_path};
use super::errors;
use super::prefs;
use crate::commands::only_main_window;
use crate::downloads::{DownloadManager, GroupMeta, files_being_written};
use crate::error::{AppError, AppResult};
use crate::hub::UsedFile;
use crate::state::AppState;

/// The event that tells the main window the installed voice models changed (no payload: it
/// reads `voice_models` again).
pub const MODELS_CHANGED: &str = "voice-models-changed";

/// The voice model a download group adds (its saved metadata's `GroupMeta::voice`), as its
/// row will be. Both files are of `repo` at `revision`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceGroup {
    /// The installed model's id: `catalog:<catalog id>`, or `repo:<sha16>` for a searched
    /// model (`search::repo_model_id`).
    pub voice_model_id: String,
    /// The signed catalog's entry; `None` for a searched model.
    pub catalog_id: Option<String>,
    pub name: String,
    /// Language codes; empty when unknown.
    pub languages: Vec<String>,
    /// The suggested list or a Hugging Face search.
    pub source: store::VoiceSource,
    /// `owner/name` on Hugging Face.
    pub repo: String,
    /// The 40-hex commit both files are downloaded at.
    pub revision: String,
    pub backbone: VoiceGroupPart,
    pub mmproj: VoiceGroupPart,
    /// Its licence as JSON text, kept on the row.
    pub licence_json: Option<String>,
}

/// One of a [`VoiceGroup`]'s two files, pinned as its catalog entry gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceGroupPart {
    /// Its path inside the repository.
    pub path: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

// ---- commands ----------------------------------------------------------------------------------

/// The installed voice models, newest first, and the catalog's suggestions in its order, each
/// with the model it became and the download that fetches it, when there are.
#[tauri::command]
pub async fn voice_models(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<VoiceModels> {
    only_main_window(window.label())?;
    let catalog = crate::hub::current_catalog(&app).await;
    list(&state.store, &catalog).await
}

/// Starts the download of the catalog's suggested voice model `catalog_id`: one group of its
/// two files, refused before it starts when it will not fit. Answers the download group; the
/// model joins the list when both files are checked and Voice can run it
/// (`voice-models-changed`).
#[tauri::command]
pub async fn voice_download_suggested(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    catalog_id: String,
) -> AppResult<String> {
    only_main_window(window.label())?;
    let catalog = crate::hub::current_catalog(&app).await;
    let entry = voice_catalog(&catalog)
        .entries
        .into_iter()
        .find(|e| e.id == catalog_id)
        .ok_or_else(|| AppError::not_found("voice model"))?;
    let models_dir = crate::hub::models_dir(&app).await;
    make_models_dir(&models_dir).await?;
    let used = files_in_use(&state.store, &models_dir).await?;
    let planned = plan_download(&entry, &models_dir, &used)?;
    let downloads = app.state::<Arc<DownloadManager>>().inner().clone();
    downloads.start(&app, planned.meta, planned.files).await
}

/// Makes the models folder `dir` for a download, off the async workers (Task RW3): a slow or
/// network disk holds no other command meanwhile.
pub(crate) async fn make_models_dir(dir: &Path) -> AppResult<()> {
    tokio::fs::create_dir_all(dir).await.map_err(|e| {
        AppError::new(
            "models_dir",
            "The models folder could not be created.",
            "Choose another folder in Models → Installed.",
            e.to_string(),
        )
    })
}

/// Loads voice model `id` once, so its built-in voices and the one it speaks in by default
/// are known, and answers it with them. The engine's status shows meanwhile. Once they are
/// stored, the webview is told the models changed ([`MODELS_CHANGED`]), so every list that
/// shows the model reads its voices.
#[tauri::command]
pub async fn voice_model_prepare(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<VoiceEngine>>,
    id: String,
) -> AppResult<VoiceModel> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    prepare(&state.store, &engine, &models_dir, &id, |_: &VoiceModel| {
        let _ = app.emit_to(crate::MAIN_WINDOW, MODELS_CHANGED, ());
    })
    .await
}

/// Deletes voice model `id` and each of its files nothing else uses.
#[tauri::command]
pub async fn voice_model_delete(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    engine: State<'_, Arc<VoiceEngine>>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    let changed = || {
        let _ = app.emit_to(crate::MAIN_WINDOW, MODELS_CHANGED, ());
    };
    delete(&state.store, engine.inner(), &models_dir, &id, changed).await
}

// ---- the list ----------------------------------------------------------------------------------

/// The installed model `row` as the webview reads it.
pub(crate) fn model_dto(row: &VoiceModelRow) -> VoiceModel {
    VoiceModel {
        id: row.id.clone(),
        name: row.name.clone(),
        family: row.family.clone(),
        family_name: models::voice::family(&row.family)
            .map_or_else(|| row.family.clone(), |f| f.name.to_owned()),
        clones: row.clones,
        tried: row.tried,
        voices: row.voices.clone(),
        default_voice: row.default_voice.clone(),
        languages: row.languages.clone(),
        size_bytes: row.size_bytes,
        source: row.source.as_str().to_owned(),
    }
}

/// The id a suggested model's row has once it is installed.
fn catalog_model_id(catalog_id: &str) -> String {
    format!("catalog:{catalog_id}")
}

/// The installed voice models, newest first, and `catalog`'s suggestions in its order, each
/// with the installed model it became (`installed_id`) and the download not finished yet that
/// fetches it (`download_group`; a paused or failed one too: it can go on).
pub(crate) async fn list(store: &store::Store, catalog: &Catalog) -> AppResult<VoiceModels> {
    let installed = store.voice_models().await?;
    let downloads = crate::downloads::voice_downloads(store).await?;
    let suggested = voice_catalog(catalog)
        .entries
        .into_iter()
        .map(|e| {
            let id = catalog_model_id(&e.id);
            SuggestedVoiceModel {
                installed_id: installed
                    .iter()
                    .find(|m| m.catalog_id.as_deref() == Some(e.id.as_str()))
                    .map(|m| m.id.clone()),
                download_group: downloads.get(&id).cloned(),
                size_bytes: e.total_bytes(),
                licence: crate::studio::local_cmd::licence_dto(&e.licence),
                catalog_id: e.id,
                name: e.name,
                family_name: e.family_name,
                repo: e.repo,
                clones: e.clones,
                voices_note: e.voices_note,
                languages_note: e.languages_note,
                why: e.why,
                talk: e.talk,
            }
        })
        .collect();
    Ok(VoiceModels {
        installed: installed.iter().map(model_dto).collect(),
        suggested,
    })
}

// ---- a suggested model's download -----------------------------------------------------------

/// A suggested model's download, planned and not started: its group's metadata and each file
/// with its place.
pub(crate) struct PlannedDownload {
    pub meta: GroupMeta,
    pub files: Vec<(FileSpec, PathBuf)>,
}

/// The download of catalog entry `entry` into `models_dir`: its two files, each pinned to its
/// size and SHA-256 at the entry's revision, placed as a chat download is
/// (`<models>/<owner>/<repo>/<path>`), unless a file there that an installed model uses
/// (`used`) is another revision's (`hub::download_destination`: it then has a place of its
/// own). Its metadata names no chat model and no catalog entry of the chat's, so finishing
/// it adds only the voice model ([`GroupMeta::voice`]).
pub(crate) fn plan_download(
    entry: &VoiceEntry,
    models_dir: &Path,
    used: &[UsedFile],
) -> AppResult<PlannedDownload> {
    let part = |p: &models::voice::VoicePart| VoiceGroupPart {
        path: p.path.clone(),
        size: p.size,
        sha256: p.sha256.clone(),
    };
    let voice = VoiceGroup {
        voice_model_id: catalog_model_id(&entry.id),
        catalog_id: Some(entry.id.clone()),
        name: entry.name.clone(),
        languages: entry.languages.clone(),
        source: VoiceSource::Catalog,
        repo: entry.repo.clone(),
        revision: entry.revision.clone(),
        backbone: part(&entry.backbone),
        mmproj: part(&entry.mmproj),
        licence_json: Some(serde_json::to_string(&entry.licence).map_err(AppError::internal)?),
    };
    plan_group(voice, models_dir, used)
}

/// The download of `voice`'s two files into `models_dir`, each pinned to its size and SHA-256
/// at its revision and placed as a chat download is (`hub::download_destination`, which gives
/// a file of another revision that an installed model uses (`used`) a place of its own). Its
/// metadata names no chat model and no catalog entry of the chat's, so finishing it adds only
/// the voice model ([`GroupMeta::voice`]). A suggested model's ([`plan_download`]) and a
/// searched one's (`search::plan_repo_download`).
pub(crate) fn plan_group(
    voice: VoiceGroup,
    models_dir: &Path,
    used: &[UsedFile],
) -> AppResult<PlannedDownload> {
    let mut files = Vec::with_capacity(2);
    for part in [&voice.backbone, &voice.mmproj] {
        let dest = crate::hub::download_destination(
            models_dir,
            &voice.repo,
            &part.path,
            &voice.revision,
            Some(&part.sha256),
            used,
        )
        .map_err(crate::hub::hf_error)?;
        let spec = FileSpec {
            repo: voice.repo.clone(),
            commit: voice.revision.clone(),
            path: part.path.clone(),
            size: part.size,
            sha256: Some(part.sha256.clone()),
        };
        files.push((spec, dest));
    }
    let meta = GroupMeta {
        repo: voice.repo.clone(),
        commit: voice.revision.clone(),
        label: voice.name.clone(),
        model_files: Vec::new(),
        projector: None,
        catalog_id: None,
        hub: None,
        parameters: None,
        image_file_for: None,
        speedup_file_for: None,
        image_files: None,
        speedup_files: None,
        generator: None,
        file_only: false,
        lora: None,
        voice: Some(voice),
        upscaler: None,
    };
    Ok(PlannedDownload { meta, files })
}

/// How much of a backbone is read for its verdict: its kind and type are its first keys, and
/// Kokoro's whole metadata is 38 MB of pronunciations.
pub(crate) const BACKBONE_PREFIX: u64 = 256 * 1024;

/// Reads the verdict of the two files at `backbone` and `mmproj` from disk: the backbone's
/// first bytes and the mmproj's whole header ([`models::voice::judge_pair`]). A file that
/// does not read is [`models::voice::CantRun::NotRead`].
pub(crate) fn verdict_on_disk(backbone: &Path, mmproj: &Path) -> VoiceVerdict {
    use std::io::Read;
    let not_read = VoiceVerdict::CantRun {
        reason: models::voice::CantRun::NotRead,
        projector: None,
    };
    let mut first = Vec::new();
    let read =
        std::fs::File::open(backbone).and_then(|f| f.take(BACKBONE_PREFIX).read_to_end(&mut first));
    let (Ok(_), Ok(speech)) = (read, models::gguf::read_file(mmproj)) else {
        return not_read;
    };
    match models::gguf::read_prefix(&first) {
        Ok(model) => models::voice::judge_pair(&model, &speech),
        Err(_) => not_read,
    }
}

/// How a file at `path` is recorded on a voice model's row (Task RW3): whole, spelled as it is
/// (a download's destination as the download spells it), as a chat or Studio model's file is,
/// so a change of the models folder, which moves nothing, leaves the row where its files are.
pub(crate) fn recorded_path(path: &Path) -> String {
    path.display().to_string()
}

/// Whether `path`, as recorded on a voice model's row, is recorded whole (from the root);
/// otherwise it is relative to the models folder (a row recorded before Task RW3).
fn recorded_whole(path: &str) -> bool {
    let path = Path::new(path);
    path.has_root() || path.is_absolute()
}

/// Adds the voice model `voice` whose two checked files are at `backbone` and `mmproj`, once
/// both headers, read from disk, say Voice can run it: the outer error is the step's own
/// failure, the inner one the refusal (`voice_cant_run`, which removes nothing: the caller
/// removes what its group wrote). The same model added again replaces its row, keeping the
/// voices read at its first load when its files are the same, and the files only the row it
/// replaced used go ([`remove_unused`]).
pub(crate) async fn register(
    store: &store::Store,
    models_dir: &Path,
    voice: &VoiceGroup,
    backbone: &Path,
    mmproj: &Path,
) -> AppResult<AppResult<VoiceModelRow>> {
    let verdict = verdict_of_files(backbone, mmproj).await?;
    let file = |path: &Path, part: &VoiceGroupPart| VoiceFile {
        path: recorded_path(path),
        size: part.size,
        sha256: part.sha256.clone(),
        local: false,
    };
    let row = VoiceModelRow {
        id: voice.voice_model_id.clone(),
        catalog_id: voice.catalog_id.clone(),
        name: voice.name.clone(),
        family: String::new(),
        clones: false,
        tried: false,
        voices: None,
        default_voice: None,
        languages: voice.languages.clone(),
        size_bytes: voice.backbone.size.saturating_add(voice.mmproj.size),
        source: voice.source,
        repo: Some(voice.repo.clone()),
        revision: Some(voice.revision.clone()),
        backbone: file(backbone, &voice.backbone),
        mmproj: file(mmproj, &voice.mmproj),
        licence_json: voice.licence_json.clone(),
        added_at: String::new(),
    };
    save_checked(store, models_dir, verdict, row).await
}

/// The verdict of the two files at `backbone` and `mmproj`, read from disk off the async
/// threads ([`verdict_on_disk`]).
pub(crate) async fn verdict_of_files(backbone: &Path, mmproj: &Path) -> AppResult<VoiceVerdict> {
    let (b, m) = (backbone.to_path_buf(), mmproj.to_path_buf());
    tokio::task::spawn_blocking(move || verdict_on_disk(&b, &m))
        .await
        .map_err(|e| AppError::internal(format!("the voice model's check stopped: {e}")))
}

/// Saves `row` as an installed voice model when `verdict` (its two files' own, read from disk)
/// says Voice can run it: its family, whether it clones and whether it was tried come from the
/// verdict, and it is added now. The refusal is the inner error (`voice_cant_run`), and nothing
/// is saved or removed. A row of the same id is replaced, keeping the voices read at its first
/// load when its files are the same; the files only the replaced row used go
/// ([`remove_unused`]: never a file the person brought).
pub(crate) async fn save_checked(
    store: &store::Store,
    models_dir: &Path,
    verdict: VoiceVerdict,
    mut row: VoiceModelRow,
) -> AppResult<AppResult<VoiceModelRow>> {
    match verdict {
        VoiceVerdict::Works {
            family,
            clones,
            tried,
            ..
        } => (row.family, row.clones, row.tried) = (family, clones, tried),
        VoiceVerdict::CantRun { reason, .. } => return Ok(Err(errors::cant_run(reason))),
    }
    let old = store.voice_model(&row.id).await?;
    let same_files = old
        .as_ref()
        .is_some_and(|o| o.backbone == row.backbone && o.mmproj == row.mmproj);
    (row.voices, row.default_voice) = match &old {
        Some(old) if same_files => (old.voices.clone(), old.default_voice.clone()),
        _ => (None, None),
    };
    row.added_at = format!("{:.3}", jiff::Timestamp::now());
    store.insert_voice_model(row.clone()).await?;
    if let Some(old) = old.filter(|_| !same_files)
        && let Err(e) = remove_unused(store, models_dir, &old).await
    {
        tracing::warn!(code = %e.code, "the files a replaced voice model used stay for now");
    }
    Ok(Ok(row))
}

// ---- the first load ----------------------------------------------------------------------------

/// Loads voice model `id` through the engine (its status and notes show meanwhile) and records
/// its built-in voices, in the engine's order, and the one it speaks in by default: the one its
/// mmproj names (`clip.gen.audio.default_voice`) when it is among them, else the first. A
/// family with no voices of its own (Qwen3-TTS) records none and no default. Answers the model
/// as it now is; `voice_no_model` when it is not installed. `changed` is called once the
/// voices are stored, with the model as it now is (the command tells the webview).
pub(crate) async fn prepare(
    store: &store::Store,
    engine: &VoiceEngine,
    models_dir: &Path,
    id: &str,
    changed: impl FnOnce(&VoiceModel),
) -> AppResult<VoiceModel> {
    let row = store.voice_model(id).await?.ok_or_else(errors::no_model)?;
    let running = engine.ensure(&row).await?;
    let (voices, default_voice) = if models::voice::has_no_voices_of_its_own(&row.family) {
        (Vec::new(), None)
    } else {
        let mmproj = file_path(models_dir, &row.mmproj);
        let named = tokio::task::spawn_blocking(move || {
            models::gguf::read_file(&mmproj)
                .ok()
                .and_then(|h| models::voice::default_voice(&h))
        })
        .await
        .ok()
        .flatten();
        let voices = running.info.voices;
        let default = named
            .filter(|v| voices.contains(v))
            .or_else(|| voices.first().cloned());
        (voices, default)
    };
    let row = store
        .set_voice_model_voices(id, voices, default_voice)
        .await?
        .ok_or_else(errors::no_model)?;
    let model = model_dto(&row);
    changed(&model);
    Ok(model)
}

// ---- delete -----------------------------------------------------------------------------------

/// Deletes voice model `id`: it is taken out of the preferences first, so it is no longer the
/// default model (nor a built-in voice of it the default voice: Task RW1); its row goes next,
/// so a request that comes now finds no model and cannot load it again; then the engine is stopped when it holds the model (a request
/// that waits for it ends as cancelled); then `changed` is called (the command tells the
/// webview the list changed); then each of its files goes that no chat, Studio or other voice
/// model uses, that no download not finished yet writes, that is inside the models folder, and
/// that the person did not bring (`local`), with the folders that leaves empty
/// ([`remove_unused`]). A clean-up that fails is logged by its kind and the delete still
/// answers, as the row is gone. Clips made with it stay. A model that is not installed is
/// nothing to do (`changed` is still called, so a list read before shows it gone).
pub(crate) async fn delete(
    store: &store::Store,
    engine: &dyn HoldsModels,
    models_dir: &Path,
    id: &str,
    changed: impl FnOnce(),
) -> AppResult<()> {
    // Out of the preferences first (Task RW1), held until the row is gone, so nothing asks for
    // it as the default model again; `changed` then tells the webview, which reads them again.
    let changing = prefs::changing().await;
    // On purpose before the row's delete, which may then fail: a default the model no longer
    // is costs one choice, while a default that names a deleted model fails every Read aloud.
    prefs::forget(store, &changing, prefs::Gone::Model(id)).await?;
    let row = store.delete_voice_model(id).await;
    drop(changing);
    let Some(gone) = row? else {
        changed();
        return Ok(());
    };
    if engine.stop_if_holding(id).await {
        tracing::info!(model = %id, "the voice engine stopped: its model was deleted");
    }
    changed();
    if let Err(e) = remove_unused(store, models_dir, &gone).await {
        tracing::warn!(model = %id, code = %e.code, "a deleted voice model's files stay for now");
    }
    tracing::info!(model = %id, "voice model deleted");
    Ok(())
}

/// The voice engine as a voice model's delete uses it (the app's is [`VoiceEngine`]).
#[async_trait::async_trait]
pub(crate) trait HoldsModels: Send + Sync {
    /// Stops the engine when it holds model `id`, or is loading it; whether it did.
    async fn stop_if_holding(&self, id: &str) -> bool;
}

#[async_trait::async_trait]
impl HoldsModels for VoiceEngine {
    async fn stop_if_holding(&self, id: &str) -> bool {
        VoiceEngine::stop_if_holding(self, id).await
    }
}

#[async_trait::async_trait]
impl<T: HoldsModels + ?Sized> HoldsModels for Arc<T> {
    async fn stop_if_holding(&self, id: &str) -> bool {
        (**self).stop_if_holding(id).await
    }
}

/// Removes each file of `row` (no longer installed) that the app may remove: not one the person
/// brought, and, as `local_models::remove_unused_files` checks, not one any installed model uses
/// or an unfinished download writes, nor one outside the folder the app wrote it under: the models
/// folder it was downloaded or copied into ([`written_root`], Task RW3: an earlier models folder
/// too), else the models folder now.
async fn remove_unused(
    store: &store::Store,
    models_dir: &Path,
    row: &VoiceModelRow,
) -> AppResult<()> {
    let writing = files_being_written(store, None).await?;
    let busy = |p: &Path| writing.iter().any(|w| Path::new(w) == p);
    for file in [&row.backbone, &row.mmproj]
        .into_iter()
        .filter(|f| !f.local)
    {
        let path = file_path(models_dir, file);
        let root =
            written_root(&path, row.repo.as_deref()).unwrap_or_else(|| models_dir.to_path_buf());
        crate::studio::local_models::remove_unused_files_under(
            store,
            models_dir,
            &root,
            &[path],
            &busy,
        )
        .await?;
    }
    Ok(())
}

/// The models folder the app wrote a voice model's file at `path` under, as its place shows it: a
/// download of repository `repo` puts it at `<folder>/<owner>/<name>/…`
/// (`hub::download_destination`), an import's copy at `<folder>/@imported/<16 characters>/<its
/// name>` (`studio::import::copy_in`). `None` when its place shows neither. The deepest such
/// folder is taken, so the fewest folders count as the app's.
pub(crate) fn written_root(path: &Path, repo: Option<&str>) -> Option<PathBuf> {
    use std::ffi::OsStr;
    let named =
        |p: Option<&Path>, name: &str| p.and_then(Path::file_name) == Some(OsStr::new(name));
    let folder = match repo {
        Some(repo) => {
            let (owner, name) = repo.split_once('/')?;
            path.ancestors()
                .skip(1)
                .find(|a| named(Some(a), name) && named(a.parent(), owner))?
                .parent()?
                .parent()?
        }
        None => {
            let imported = path.parent()?.parent()?;
            if !named(Some(imported), "@imported") {
                return None;
            }
            imported.parent()?
        }
    };
    Some(folder.to_path_buf())
}

// ---- the files in use -------------------------------------------------------------------------

/// Task RW3: records whole each file of an installed voice model recorded relative to the models
/// folder (a row recorded before Task RW3): where its download put it, when the downloads list
/// still has that download (a file of the same SHA-256 whose destination ends in the recorded
/// path), though the models folder changed since; else in the models folder now (`models_dir`),
/// where it was read until now. Answers how many rows changed. The app calls it at start, before
/// any command reads the rows.
pub(crate) async fn pin_file_paths(store: &store::Store, models_dir: &Path) -> AppResult<usize> {
    let rows = store.voice_models().await?;
    if rows
        .iter()
        .all(|r| recorded_whole(&r.backbone.path) && recorded_whole(&r.mmproj.path))
    {
        return Ok(0);
    }
    let downloads = store.list_downloads(None).await?;
    let mut changed = 0;
    for mut row in rows {
        let mut pinned = false;
        for file in [&mut row.backbone, &mut row.mmproj] {
            if recorded_whole(&file.path) {
                continue;
            }
            let place =
                downloaded_place(&downloads, file).unwrap_or_else(|| file_path(models_dir, file));
            file.path = recorded_path(&place);
            pinned = true;
        }
        if pinned {
            let id = row.id.clone();
            store.insert_voice_model(row).await?;
            tracing::info!(model = %id, "a voice model's files are recorded whole");
            changed += 1;
        }
    }
    Ok(changed)
}

/// Where a download on the list put `file` (recorded relative to the models folder it was
/// downloaded into): a checked file of its SHA-256 whose destination ends in its recorded path.
fn downloaded_place(downloads: &[store::Download], file: &VoiceFile) -> Option<PathBuf> {
    let relative: PathBuf = file.path.split('/').filter(|s| !s.is_empty()).collect();
    downloads
        .iter()
        .filter(|d| {
            matches!(
                d.status,
                store::DownloadStatus::Verifying | store::DownloadStatus::Completed
            ) && d.sha256.eq_ignore_ascii_case(&file.sha256)
        })
        .map(|d| PathBuf::from(&d.dest_path))
        .find(|dest| dest.ends_with(&relative))
}

/// Both files of every installed voice model, the backbone then the mmproj, newest model first,
/// each where it is (`models_dir` joined to a relative path): files no delete in the models
/// folder removes (`hub::app_model_files`).
pub(crate) async fn voice_model_paths(
    store: &store::Store,
    models_dir: &Path,
) -> AppResult<Vec<String>> {
    Ok(store
        .voice_model_files()
        .await?
        .iter()
        .map(|f| file_path(models_dir, f).display().to_string())
        .collect())
}

/// [`voice_model_paths`] with each file's SHA-256, so no download is renamed over a voice
/// model's file of another revision (`hub::download_destination`).
pub(crate) async fn voice_files_used(
    store: &store::Store,
    models_dir: &Path,
) -> AppResult<Vec<UsedFile>> {
    Ok(store
        .voice_model_files()
        .await?
        .iter()
        .map(|f| UsedFile {
            path: file_path(models_dir, f).display().to_string(),
            sha256: Some(f.sha256.clone()),
        })
        .collect())
}

/// The files every installed model uses (chat, Studio, LoRAs and voice), each with its SHA-256
/// when one is recorded: where a voice download's file may not be renamed over another
/// revision's.
pub(crate) async fn files_in_use(
    store: &store::Store,
    models_dir: &Path,
) -> AppResult<Vec<UsedFile>> {
    let mut used = crate::hub::chat_files_used(&store.list_models().await?);
    used.extend(crate::hub::gen_files_used(
        &store.list_gen_models().await?,
        &store.list_gen_loras().await?,
        None,
    ));
    used.extend(voice_files_used(store, models_dir).await?);
    // 0.4.0: and the speech model's.
    used.extend(crate::dictate::models::dictate_files_used(store).await?);
    // 0.6.5 C1: and the library models'.
    used.extend(crate::library::models::library_files_used(store).await?);
    Ok(used)
}

#[cfg(test)]
#[path = "models_tests.rs"]
pub(crate) mod tests;
