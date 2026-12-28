//! Model downloads (ARCHITECTURE.md 11): one group per model (its shards and the
//! projector), persisted in the `downloads` table so an interrupted download resumes
//! after a restart. Pause, resume and cancel act on a whole group.
//!
//! 0.1.0 Studio: a picture or video model is one group too ([`GenGroup`]): its parts come
//! from several repositories, each at its own revision ([`row_commit`]), and once every part
//! is checked it joins Studio's installed models instead of the chat list
//! ([`register_gen_model`]). 0.2.0: a LoRA is a group of one file, which joins Studio's LoRAs
//! once it is checked ([`register_lora`]).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use models::download::{FileSpec, Progress, download_file_checked, resumable_bytes};
use models::gen_catalog::{GateMode, GenEntry, GenFamily, GenGate, GenPart, GenRole, GenericSpec};
use models::sd::detect::SdVersion;
use models::sd::inspect::{FileKind, inspect_local, inspect_local_folder};
use models::sd::matching::{Match, match_recipe, recipes_for};
use serde::{Deserialize, Serialize};
use store::{DownloadPatch, DownloadStatus, ModelSource, NewDownload};
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::studio::errors as studio_errors;

/// 0.1.0 Studio: the picture or video model a group downloads (its saved metadata's
/// [`GroupMeta::generator`]), as its installed row will be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenGroup {
    /// The installed model's id: the catalog id, `hf:<owner>/<repo>:<file>`, or (0.2.0) for a
    /// file imported from this computer `local:<its SHA-256, 16 characters>`.
    pub gen_model_id: String,
    /// The signed catalog's entry; `None` for a searched model.
    pub catalog_id: Option<String>,
    pub name: String,
    /// `image`, `image-edit` or `video`.
    pub kind: String,
    /// Its family's key in the known-good family table (`flux2-klein-4b`).
    pub family: String,
    /// `catalog`, `search` or (0.2.0) `import`.
    pub source: String,
    /// Every part, in the entry's order.
    pub parts: Vec<GenGroupPart>,
    /// 0.2.0: the engine recipe it runs with (a searched file's from its set-up plan, else
    /// its entry's). Absent in a group saved before, whose family gives it.
    #[serde(default)]
    pub recipe_id: Option<String>,
    /// 0.2.0: its set-up is untested: the recipe is not among those of the version its file
    /// was detected as (or no version was), so the downloaded file is checked only for being
    /// weights that read ([`check_main_file`]).
    #[serde(default)]
    pub untested: bool,
}

/// One part of a [`GenGroup`], pinned as its catalog entry or search result gave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenGroupPart {
    /// Its role's key (`diffusion`, `llm`, `vae`…).
    pub role: String,
    pub repo: String,
    /// The 40-hex commit it is downloaded at.
    pub revision: String,
    /// Its path inside the repository.
    pub path: String,
    pub size: u64,
    pub sha256: String,
    /// Its licence's id.
    pub license: String,
    /// 0.2.0: a diffusers folder's part: its engine name in the folder, under which it is
    /// saved (`unet/diffusion_pytorch_model.safetensors`, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// 0.2.0: a file from this computer, used where it is (its repository and revision are
    /// empty); always [`present`](Self::present) there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local: Option<PathBuf>,
    /// 0.2.0: the file already on this computer the part uses (another installed model's, or
    /// a file from this computer: an imported file's main part): it has no row, nothing
    /// fetches or checks it, and the model's row records it as the part's file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub present: Option<String>,
}

/// 0.2.0 (Task S10): the LoRA a group downloads (its saved metadata's [`GroupMeta::lora`]),
/// as its row will be (`studio::loras`). Its one file is the group's one row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraGroup {
    /// The LoRA's id: `hf:<owner>/<repo>:<path>`.
    pub id: String,
    /// Its name as shown: its file's stem.
    pub name: String,
    /// Its name relative to the LoRA folder (`studio::loras::lora_folder`), with `/`
    /// separators and no extension: the name its engine tag carries.
    pub rel_name: String,
    pub repo: String,
    /// The 40-hex commit it is downloaded at.
    pub revision: String,
    /// Its path inside the repository.
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// What a group is for, kept beside its rows.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupMeta {
    pub repo: String,
    pub commit: String,
    pub label: String,
    /// Model files in order (the first is what llama-server opens).
    pub model_files: Vec<String>,
    pub projector: Option<String>,
    pub catalog_id: Option<String>,
    /// 0.0.6: what the uploader listed when the download started, saved with the model
    /// for comparing it offline (absent in groups saved before; dropped on its own when
    /// this version cannot read it).
    #[serde(
        default,
        deserialize_with = "crate::hub::lenient_hub",
        skip_serializing_if = "Option::is_none"
    )]
    pub hub: Option<crate::dto::HubFacts>,
    /// 0.0.6: the parameter count Hugging Face gave for the repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<u64>,
    /// 0.0.7 (P2): this group is only the image file (`projector`) of the installed model
    /// at this path ("Download the image file" in Models → Installed; `model_files` is
    /// empty). When it is done it is recorded on that model's row instead of adding a
    /// model. Absent in every other group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_file_for: Option<String>,
    /// [0.6.0 D1.4b] This group is only the `mtp-*.gguf` speed-up file of the installed
    /// model at this path (`download_speedup_file`; `model_files` is empty). When finished,
    /// it is recorded on that model's row and reloads the model if loaded with Faster replies on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speedup_file_for: Option<String>,
    /// 0.0.7 (P2 review M2): the image files of the model's repository when the download
    /// started (Browse's listing, or the catalog's image file), saved with the model so
    /// Installed can offer one later without asking Hugging Face. Absent in groups saved
    /// before, and in a group that is only an image file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_files: Option<Vec<models::RepoFile>>,
    /// [0.6.0 D1.4b] The `mtp-*.gguf` speed-up files of the model's repository when the
    /// download started (never downloaded automatically; saved so Installed and ModelSettings
    /// can offer one offline).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speedup_files: Option<Vec<models::RepoFile>>,
    /// 0.1.0 Studio: the picture or video model this group downloads (`model_files` is
    /// empty, and `repo` and `commit` are its diffusion part's). When it is done it joins
    /// Studio's installed models ([`register_gen_model`]). Absent in every other group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generator: Option<GenGroup>,
    /// Save a verified Hub file without registering an installed chat or Studio model.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub file_only: bool,
    /// 0.2.0 (Task S10): the LoRA this group downloads (`model_files` is empty, and `repo` and
    /// `commit` are its file's). When it is done it joins Studio's LoRAs ([`register_lora`]).
    /// Absent in every other group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lora: Option<LoraGroup>,
    /// 0.7.0 (C9.4s): the ESRGAN upscaler this group downloads (`register_upscaler`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upscaler: Option<crate::studio::upscalers::UpscalerGroup>,
    /// 0.3.0 (Voice): the voice model this group downloads (`model_files` is empty, and `repo`
    /// and `commit` are its two files'). When it is done it joins Voice's models
    /// ([`register_voice_model`]), never the chat's or Studio's. Absent in every other group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<crate::voice::models::VoiceGroup>,
}

/// The commit `file` of `repo` is downloaded at. The `downloads` table has no commit column:
/// a picture or video model's part downloads at its own revision (its parts come from
/// several repositories), any other row at the group's.
pub(crate) fn row_commit(meta: &GroupMeta, repo: &str, file: &str) -> String {
    meta.generator
        .as_ref()
        .and_then(|g| g.parts.iter().find(|p| p.repo == repo && p.path == file))
        .map_or_else(|| meta.commit.clone(), |p| p.revision.clone())
}

/// The installed row a picture or video model's group makes once every part completed with
/// its pinned SHA-256 (its row checked, `Verifying`, or done), each part with its own file on
/// disk. A row is its part's when it is of the part's repository and path: two repositories
/// may hold files of the same name, and each part's file is the row's own destination. A part
/// already on this computer ([`GenGroupPart::present`]) has no row: its file is that one,
/// still there with its size. A part missing, unfinished or unchecked is
/// `studio_model_incomplete` (Resume finishes it).
pub(crate) fn gen_model_from(
    meta: &GroupMeta,
    rows: &[store::Download],
) -> AppResult<store::NewGenModel> {
    let Some(generator) = &meta.generator else {
        return Err(AppError::internal(
            "a download without a picture or video model",
        ));
    };
    let mut parts = Vec::with_capacity(generator.parts.len());
    for part in &generator.parts {
        let file = match &part.present {
            Some(present) => {
                if !file_whole(Path::new(present), part.size) {
                    // The person's own file can only have been moved or changed.
                    return Err(if part.local.is_some() {
                        studio_errors::local_file_moved()
                    } else {
                        studio_errors::model_incomplete()
                    });
                }
                present.clone()
            }
            None => row_of(rows, part)
                .filter(|r| {
                    matches!(
                        r.status,
                        DownloadStatus::Verifying | DownloadStatus::Completed
                    )
                })
                .filter(|r| {
                    !r.sha256.is_empty()
                        && r.sha256.eq_ignore_ascii_case(&part.sha256)
                        && r.size_bytes == part.size
                })
                .ok_or_else(studio_errors::model_incomplete)?
                .dest_path
                .clone(),
        };
        let mut saved = serde_json::to_value(part).map_err(AppError::internal)?;
        if let Some(saved) = saved.as_object_mut() {
            saved.remove("present");
        }
        saved["file"] = file.into();
        parts.push(saved);
    }
    let source = generator
        .source
        .parse::<store::GenSource>()
        .map_err(AppError::internal)?;
    // 0.2.0: the engine recipe it runs with. A group saved before has none: its family's. A
    // family this build does not know has none; `register_gen_model` refuses it.
    let recipe_id = generator.recipe_id.clone().or_else(|| {
        serde_json::from_value::<GenFamily>(generator.family.clone().into())
            .ok()
            .map(|f| f.recipe_id().to_owned())
    });
    Ok(store::NewGenModel {
        id: generator.gen_model_id.clone(),
        catalog_id: generator.catalog_id.clone(),
        name: generator.name.clone(),
        kind: generator.kind.clone(),
        family: generator.family.clone(),
        recipe_id,
        parts: serde_json::Value::Array(parts),
        size_bytes: generator.parts.iter().map(|p| p.size).sum(),
        source,
    })
}

/// The row of `part` among a group's `rows`: the one of its repository and path.
fn row_of<'a>(rows: &'a [store::Download], part: &GenGroupPart) -> Option<&'a store::Download> {
    rows.iter()
        .find(|r| r.repo == part.repo && r.file == part.path)
}

/// Whether the model file at `path` (a download's or an installed model's) is a model `entry`
/// runs, by the engine's own detection on its header (`sd::inspect`: most such files name no
/// architecture), so a file whose name lies is never added or run:
/// - the file is a model of a version that takes the entry's recipe
///   (`sd::matching::recipes_for`): an SDXL Vega or SSD-1B checkpoint takes
///   `sdxl-checkpoint`;
/// - for a 0.1.x family's entry, the recipe the file's own facts pick is the entry's, as
///   0.1.x's tensor signatures told sizes apart: a FLUX.2 klein 9B named like the 4B is
///   refused. The name the matching reads is the entry's recipe, never the file's: the
///   family decided the recipe (schema 4 maps it by family alone), so only the file's facts
///   can disagree, and a file whose repository and name never say `turbo` (found by its
///   `base_model` tag) is still Z-Image Turbo;
/// - an untested set-up takes any weights that read;
/// - a diffusers folder's entry (parts with a `folder` name) is checked by its folder.
///
/// Otherwise `studio_not_that_model`.
pub(crate) fn check_main_file(entry: &GenEntry, path: &Path) -> AppResult<()> {
    let main = entry
        .parts
        .iter()
        .find(|p| matches!(p.role, GenRole::Diffusion | GenRole::Model));
    let read = if entry.parts.iter().any(|p| p.folder.is_some()) {
        inspect_local_folder(&folder_root(path, main.and_then(|p| p.folder.as_deref()))?)
    } else {
        inspect_local(path)
    };
    let facts = read.map_err(|e| studio_errors::not_that_model(format!("its header: {e}")))?;
    let refused = |is: String| {
        studio_errors::not_that_model(format!(
            "expected a model for {}, {is}",
            studio_errors::recipe_name(&entry.recipe)
        ))
    };
    if entry.untested {
        return match facts.kind {
            FileKind::CannotRun {
                reason: models::sd::CannotRunReason::Pickle,
                ..
            } => Err(refused("the file is a pickle file".into())),
            _ => Ok(()),
        };
    }
    let (version, embeds) = match &facts.kind {
        FileKind::Model {
            version, embeds, ..
        } => (*version, embeds),
        FileKind::Lora { .. } => return Err(refused("the file is a LoRA".into())),
        FileKind::Upscaler { .. } => return Err(refused("the file is an upscaler".into())),
        FileKind::Extra { .. } => {
            return Err(refused(
                "the file is a part of a model, not the model itself".into(),
            ));
        }
        FileKind::CannotRun { reason, .. } => {
            return Err(refused(cannot_run_words(*reason)));
        }
    };
    if !recipes_for(version).contains(&entry.recipe.as_str()) {
        return Err(refused(format!(
            "the file is a {} model",
            studio_errors::version_name(version)
        )));
    }
    if entry.family.is_some() {
        match match_recipe(version, &facts.facts, embeds, &entry.recipe) {
            Match::Recipe { id, .. } if id == entry.recipe => {}
            Match::Recipe { id, .. } => {
                return Err(refused(format!(
                    "the file is one for {}",
                    studio_errors::recipe_name(id)
                )));
            }
            Match::Refused(reason) => {
                return Err(refused(cannot_run_words(reason)));
            }
        }
    }
    Ok(())
}

/// Why Studio cannot run a file, as [`check_main_file`]'s details say it: the label's own
/// sentence (`errors::cannot_run`).
fn cannot_run_words(reason: models::sd::CannotRunReason) -> String {
    format!(
        "Studio cannot run the file: {}",
        studio_errors::cannot_run(reason).message
    )
}

/// The root of the diffusers folder whose file `inside` (`unet/…`, the main part's engine
/// name in it) is at `path`; `path` itself when it is the folder. A file that is not at that
/// name (saved under its name in the repository, `…fp16.safetensors`) is in no folder the
/// engine reads: an internal error, never a guess at a parent folder.
fn folder_root(path: &Path, inside: Option<&str>) -> AppResult<PathBuf> {
    if path.is_dir() {
        return Ok(path.to_path_buf());
    }
    let inside = inside.map(Path::new).unwrap_or(Path::new(""));
    let depth = inside.components().count();
    match path.ancestors().nth(depth) {
        Some(root) if depth > 0 && path.ends_with(inside) => Ok(root.to_path_buf()),
        _ => Err(AppError::internal(format!(
            "a folder model's file is not at {} in its folder",
            inside.display()
        ))),
    }
}

/// The entry the finished download `new` is checked as ([`check_main_file`]): its parts, with
/// its recipe: a 0.1.x family's (as 0.1.2 checked it), else the recipe the group recorded,
/// with the version its family column names and whether its set-up is `untested`. A model
/// with no recipe (a family this build does not know, in a group saved before) is
/// `studio_not_supported_yet`.
fn downloaded_entry(new: &store::NewGenModel, untested: bool) -> AppResult<GenEntry> {
    let family = serde_json::from_value::<GenFamily>(new.family.clone().into()).ok();
    let recipe_id = match (family, new.recipe_id.as_deref()) {
        (Some(family), _) => family.recipe_id(),
        (None, Some(recipe_id)) => recipe_id,
        (None, None) => {
            return Err(studio_errors::not_supported_yet(
                studio_errors::NO_RECIPE_YET,
            ));
        }
    };
    let recipe = models::sd::recipes::recipe(recipe_id)
        .ok_or_else(|| studio_errors::not_supported_yet(format!("no engine recipe {recipe_id}")))?;
    let parts: Vec<GenPart> = serde_json::from_value(new.parts.clone())
        .map_err(|e| AppError::internal(format!("a downloaded model's parts: {e}")))?;
    let mut entry = models::gen_catalog::generic_entry(GenericSpec {
        id: new.id.clone(),
        name: new.name.clone(),
        publisher: String::new(),
        recipe,
        version: match family {
            Some(family) => Some(family.version()),
            None => SdVersion::from_word(&new.family),
        },
        parts,
        licenses: Default::default(),
        gate: GenGate {
            mode: GateMode::None,
            collects: Vec::new(),
        },
        untested: family.is_none() && untested,
    });
    entry.family = family;
    Ok(entry)
}

/// 0.1.0 Studio: adds the picture or video model `group` downloaded ([`GroupMeta::generator`])
/// to Studio's installed models: every part checked ([`gen_model_from`]), then the model
/// part's header ([`check_main_file`], read off the async runtime). A diffusion file
/// of another model is refused: nothing is added, and the diffusion file and the files the
/// group wrote itself ([`written_by`], as Cancel deletes only those) are removed when no
/// installed model uses them and no other download writes them, with their emptied folders.
/// A part the download found already in place stays. A model installed already (downloaded
/// again, or set up again: *Set it up yourself*) is replaced ([`insert_replacing`]; `in_use`:
/// whether a run on this computer holds a model).
pub(crate) async fn register_gen_model(
    store: &store::Store,
    models_dir: &Path,
    group: &str,
    meta: &GroupMeta,
    in_use: &(dyn Fn(&str) -> bool + Sync),
) -> AppResult<()> {
    let rows = store.list_downloads(Some(group.to_string())).await?;
    let new = gen_model_from(meta, &rows)?;
    let main = main_part(meta)?;
    // The model file: the row's, or the file already here (a file from this computer).
    let (path, fetched) = match &main.present {
        Some(present) => (PathBuf::from(present), None),
        None => {
            let row = row_of(&rows, main).ok_or_else(|| {
                AppError::internal("a picture or video model without its model part")
            })?;
            (PathBuf::from(&row.dest_path), Some(row.dest_path.clone()))
        }
    };
    if let Err(refused) = check_added(meta, &new, path).await? {
        let writing = files_being_written(store, Some(group)).await?;
        let written = written_by(store, group).await;
        // Only the group's own rows: a file already here is never removed.
        let files: Vec<PathBuf> = rows
            .iter()
            .filter(|r| fetched.as_ref() == Some(&r.dest_path) || written.contains(&r.dest_path))
            .map(|r| PathBuf::from(&r.dest_path))
            .collect();
        let busy = |p: &Path| writing.contains(&p.display().to_string());
        crate::studio::local_models::remove_unused_files(store, models_dir, &files, &busy).await?;
        tracing::warn!(
            model = %new.id,
            "a downloaded model file is another model: {}",
            refused.details
        );
        return Err(refused);
    }
    let id = new.id.clone();
    insert_replacing(store, models_dir, new, Some(group), in_use).await?;
    tracing::info!(model = %id, "picture or video model downloaded");
    Ok(())
}

/// 0.2.0 (Task S8): adds the picture or video model `meta` describes when every part of it is
/// already on this computer ([`GenGroupPart::present`]: an imported file whose set-up fetches
/// nothing, or an installed model set up again with its own files), with no group or rows:
/// each present file still whole ([`gen_model_from`]), then the model file's header
/// ([`check_main_file`]). A refusal adds nothing and removes nothing. A model installed
/// already is replaced ([`insert_replacing`]; `in_use`: whether a run on this computer holds a
/// model). Returns the model's id.
pub(crate) async fn register_present_gen_model(
    store: &store::Store,
    models_dir: &Path,
    meta: &GroupMeta,
    in_use: &(dyn Fn(&str) -> bool + Sync),
) -> AppResult<String> {
    let new = gen_model_from(meta, &[])?;
    let path = main_part(meta)?
        .present
        .as_ref()
        .map(PathBuf::from)
        .ok_or_else(|| AppError::internal("a model added at once whose file is not here"))?;
    check_added(meta, &new, path).await??;
    let id = new.id.clone();
    insert_replacing(store, models_dir, new, None, in_use).await?;
    tracing::info!(model = %id, "picture or video model added");
    Ok(id)
}

/// Adds `new` to Studio's installed models, replacing the row with its id (same id, `INSERT
/// OR REPLACE`). The files the replaced row used that Studio may remove (a file from this
/// computer is the person's own and stays, unless it is Studio's copy of an import:
/// `local_models::KeptFiles::of`) are kept back, then removed once nothing needs them
/// (`local_models::keep_and_remove_files`): never while a run on this computer holds the
/// model (`in_use`), nor while a download other than `group` writes or will use one, nor one an
/// installed model uses, nor one outside the models folder it was written under. What stays
/// kept is tried again at the next replacement and the next start. A failure there is logged
/// and does not fail the change.
async fn insert_replacing(
    store: &store::Store,
    models_dir: &Path,
    new: store::NewGenModel,
    group: Option<&str>,
    in_use: &(dyn Fn(&str) -> bool + Sync),
) -> AppResult<()> {
    let old = store.get_gen_model(&new.id).await?;
    store.insert_gen_model(new).await?;
    let replaced = old.map(|old| crate::studio::local_models::KeptFiles::of(&old, models_dir));
    let removed = crate::studio::local_models::keep_and_remove_files(
        store, models_dir, replaced, in_use, group,
    )
    .await;
    if let Err(e) = removed {
        tracing::warn!(code = %e.code, "the files a replaced set-up used stay for now");
    }
    Ok(())
}

/// Whether a download not finished yet (a paused, failed or cancelled one too: it can go on)
/// adds or replaces picture or video model `gen_model_id`. A group's metadata that cannot be
/// read is an error, never taken for another model's.
pub(crate) async fn gen_model_downloading(
    store: &store::Store,
    gen_model_id: &str,
) -> AppResult<bool> {
    let groups: BTreeSet<String> = store
        .list_downloads(None)
        .await?
        .into_iter()
        .filter(|r| r.status != DownloadStatus::Completed)
        .map(|r| r.group_id)
        .collect();
    for group in groups {
        let meta: Option<GroupMeta> = store.get_setting(&meta_key(&group)).await?;
        if meta
            .and_then(|m| m.generator)
            .is_some_and(|g| g.gen_model_id == gen_model_id)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// 0.3.0 (Voice): the download not finished yet (a paused, failed or cancelled one too: it can
/// go on) of each voice model a download adds, by the voice model's id. Not one refused as a
/// model Voice can't run (Task VB): its files are gone, and going on would fetch them all again
/// for the same refusal; the downloads list keeps it, with its reason, until it is dismissed. A
/// group's metadata that cannot be read is an error, never taken for another model's.
pub(crate) async fn voice_downloads(store: &store::Store) -> AppResult<HashMap<String, String>> {
    let rows = store.list_downloads(None).await?;
    let refused: BTreeSet<&str> = rows
        .iter()
        .filter(|r| failed_with(r, crate::voice::errors::CANT_RUN))
        .map(|r| r.group_id.as_str())
        .collect();
    let groups: BTreeSet<&str> = rows
        .iter()
        .filter(|r| r.status != DownloadStatus::Completed && !refused.contains(r.group_id.as_str()))
        .map(|r| r.group_id.as_str())
        .collect();
    let mut downloads = HashMap::new();
    for group in groups {
        let meta: Option<GroupMeta> = store.get_setting(&meta_key(group)).await?;
        if let Some(voice) = meta.and_then(|m| m.voice) {
            downloads.insert(voice.voice_model_id, group.to_owned());
        }
    }
    Ok(downloads)
}

/// The model part of the picture or video model `meta` downloads.
fn main_part(meta: &GroupMeta) -> AppResult<&GenGroupPart> {
    meta.generator
        .iter()
        .flat_map(|g| &g.parts)
        .find(|p| matches!(p.role.as_str(), "diffusion" | "model"))
        .ok_or_else(|| AppError::internal("a picture or video model without its model part"))
}

/// Whether the model file at `path` of `new` (the row `meta`'s group makes) is a model its
/// recipe runs ([`check_main_file`], read off the async runtime): the outer error is the
/// check's own failure, the inner one its refusal.
async fn check_added(
    meta: &GroupMeta,
    new: &store::NewGenModel,
    path: PathBuf,
) -> AppResult<AppResult<()>> {
    let untested = meta.generator.as_ref().is_some_and(|g| g.untested);
    let entry = downloaded_entry(new, untested)?;
    tokio::task::spawn_blocking(move || check_main_file(&entry, &path))
        .await
        .map_err(|e| AppError::internal(format!("the model file's check stopped: {e}")))
}

/// 0.2.0 (Task S10): adds the LoRA `group` downloaded ([`GroupMeta::lora`]) to Studio's LoRAs
/// once its file is checked (its row `Verifying` or done, with the pinned SHA-256 and size):
/// its header, read again here, gives its format and base (`studio::loras::read_lora_file`).
/// A file whose header is not a LoRA's is refused (`studio_not_a_lora`): nothing is added, and
/// the file goes when the group wrote it itself and nothing else uses or writes it. The same
/// LoRA downloaded again replaces its row: the same id, name and file; while a run on this
/// computer holds it (`in_use`, ruling S10-lora-in-use) that is refused
/// (`studio_lora_in_use`), its row and file left as they are, and Resume tries again.
pub(crate) async fn register_lora(
    store: &store::Store,
    models_dir: &Path,
    group: &str,
    meta: &GroupMeta,
    in_use: &(dyn Fn(&str) -> bool + Sync),
) -> AppResult<()> {
    let Some(lora) = &meta.lora else {
        return Err(AppError::internal("a download without a LoRA"));
    };
    if in_use(&lora.id) {
        return Err(studio_errors::lora_in_use_for_download());
    }
    let rows = store.list_downloads(Some(group.to_string())).await?;
    let row = rows
        .iter()
        .find(|r| r.repo == lora.repo && r.file == lora.path)
        .filter(|r| {
            matches!(
                r.status,
                DownloadStatus::Verifying | DownloadStatus::Completed
            )
        })
        .filter(|r| r.sha256.eq_ignore_ascii_case(&lora.sha256) && r.size_bytes == lora.size)
        .ok_or_else(|| AppError::internal("a LoRA's file is not checked"))?;
    let path = PathBuf::from(&row.dest_path);
    let (format, base) = match crate::studio::loras::read_lora_file(&path).await {
        Ok(read) => read,
        Err(refused) if refused.code == studio_errors::NOT_A_LORA => {
            // Only a file the group wrote itself: a file already here is never removed.
            if written_by(store, group).await.contains(&row.dest_path) {
                let writing = files_being_written(store, Some(group)).await?;
                let busy = |p: &Path| writing.contains(&p.display().to_string());
                crate::studio::local_models::remove_unused_files(store, models_dir, &[path], &busy)
                    .await?;
            }
            tracing::warn!(
                lora = %lora.id,
                "a downloaded LoRA file is not a LoRA: {}",
                refused.details
            );
            return Err(refused);
        }
        Err(e) => return Err(e),
    };
    store
        .insert_gen_lora(store::NewGenLora {
            id: lora.id.clone(),
            name: lora.name.clone(),
            file: row.dest_path.clone(),
            rel_name: lora.rel_name.clone(),
            repo: Some(lora.repo.clone()),
            revision: Some(lora.revision.clone()),
            path: Some(lora.path.clone()),
            size_bytes: lora.size,
            sha256: lora.sha256.clone(),
            base_hint: base.map(|b| b.word().to_owned()),
            format: crate::studio::loras::file_format(format),
            source: store::LoraSource::Search,
        })
        .await?;
    tracing::info!(lora = %lora.id, "LoRA downloaded");
    Ok(())
}

/// 0.7.0 (C9.4s): checks a downloaded upscaler's header again and records it in `gen_upscalers`.
/// If the file is no longer an ESRGAN of the expected scale, deletes it (if written by this group)
/// and refuses the download.
pub(crate) async fn register_upscaler(
    store: &store::Store,
    models_dir: &Path,
    group: &str,
    meta: &GroupMeta,
) -> AppResult<()> {
    let Some(upscaler) = &meta.upscaler else {
        return Err(AppError::internal("a download without an upscaler"));
    };
    let rows = store.list_downloads(Some(group.to_string())).await?;
    let row = rows
        .iter()
        .find(|r| r.repo == upscaler.repo && r.file == upscaler.path)
        .filter(|r| {
            matches!(
                r.status,
                DownloadStatus::Verifying | DownloadStatus::Completed
            )
        })
        .filter(|r| {
            r.sha256.eq_ignore_ascii_case(&upscaler.sha256) && r.size_bytes == upscaler.size
        })
        .ok_or_else(|| AppError::internal("an upscaler's file is not checked"))?;
    let path = PathBuf::from(&row.dest_path);
    match crate::studio::upscalers::read_upscaler_scale(&path).await {
        Ok(scale) if scale == upscaler.scale => {}
        Ok(_) | Err(_) => {
            if written_by(store, group).await.contains(&row.dest_path) {
                let writing = files_being_written(store, Some(group)).await?;
                let busy = |p: &Path| writing.contains(&p.display().to_string());
                crate::studio::local_models::remove_unused_files(store, models_dir, &[path], &busy)
                    .await?;
            }
            return Err(studio_errors::not_supported_yet(
                studio_errors::NOT_A_RUNNABLE_FILE,
            ));
        }
    }
    let rel = Path::new(&row.dest_path)
        .strip_prefix(models_dir)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| row.dest_path.clone());
    store
        .insert_gen_upscaler(store::NewGenUpscaler {
            id: upscaler.id.clone(),
            name: upscaler.name.clone(),
            file: rel,
            scale: upscaler.scale,
            repo: Some(upscaler.repo.clone()),
            revision: Some(upscaler.revision.clone()),
            path: Some(upscaler.path.clone()),
            size_bytes: upscaler.size,
            sha256: upscaler.sha256.clone(),
            source: store::UpscalerSource::Search,
        })
        .await?;
    tracing::info!(upscaler = %upscaler.id, "upscaler downloaded");
    Ok(())
}

/// 0.3.0 (Voice): adds the voice model `group` downloaded ([`GroupMeta::voice`]) to Voice's
/// models once both its files are checked (each row `Verifying` or done, with its pinned
/// SHA-256 and size): both headers are read from disk and the verdict must be "works"
/// (`voice::models::register`). A model Voice can't run is refused (`voice_cant_run`, in plain
/// words): nothing is added, and of its two files only those the group wrote itself
/// ([`written_by`], as Cancel deletes only those) go, when no installed model uses them and no
/// other download writes them, with their emptied folders. It never adds a chat model or a
/// Studio model.
pub(crate) async fn register_voice_model(
    store: &store::Store,
    models_dir: &Path,
    group: &str,
    meta: &GroupMeta,
) -> AppResult<()> {
    let Some(voice) = &meta.voice else {
        return Err(AppError::internal("a download without a voice model"));
    };
    let rows = store.list_downloads(Some(group.to_string())).await?;
    let checked = |part: &crate::voice::models::VoiceGroupPart| {
        rows.iter()
            .find(|r| r.repo == voice.repo && r.file == part.path)
            .filter(|r| {
                matches!(
                    r.status,
                    DownloadStatus::Verifying | DownloadStatus::Completed
                )
            })
            .filter(|r| r.sha256.eq_ignore_ascii_case(&part.sha256) && r.size_bytes == part.size)
            .map(|r| r.dest_path.clone())
            .ok_or_else(|| AppError::internal("a voice model's file is not checked"))
    };
    let backbone = checked(&voice.backbone)?;
    let mmproj = checked(&voice.mmproj)?;
    let added = crate::voice::models::register(
        store,
        models_dir,
        voice,
        Path::new(&backbone),
        Path::new(&mmproj),
    )
    .await?;
    let Err(refused) = added else {
        tracing::info!(model = %voice.voice_model_id, "voice model downloaded");
        return Ok(());
    };
    // Only the group's own files: a file already here is never removed.
    let written = written_by(store, group).await;
    let files: Vec<PathBuf> = [&backbone, &mmproj]
        .into_iter()
        .filter(|f| written.contains(f))
        .map(PathBuf::from)
        .collect();
    let writing = files_being_written(store, Some(group)).await?;
    let busy = |p: &Path| writing.contains(&p.display().to_string());
    crate::studio::local_models::remove_unused_files(store, models_dir, &files, &busy).await?;
    tracing::warn!(
        model = %voice.voice_model_id,
        "a downloaded voice model can't run in Voice: {}",
        refused.details
    );
    Err(refused)
}

/// What a picture or video model's group's task does once every file is fetched and checked
/// (`DownloadManager::run_group`), for tests that put the files in place themselves: each row
/// checked (`Verifying`) and its file noted as one the group wrote, the model added
/// ([`register_gen_model`]; 0.2.0: a LoRA's group adds its LoRA, [`register_lora`]; 0.3.0: a
/// voice model's group adds its voice model, [`register_voice_model`]), then every row done
/// and the note dropped.
#[cfg(test)]
pub(crate) async fn finish_gen_group(
    store: &store::Store,
    models_dir: &Path,
    group: &str,
) -> AppResult<()> {
    finish_gen_group_while(store, models_dir, group, &|_| false).await
}

/// [`finish_gen_group`] while `in_use` says which models (or LoRAs) a run on this computer
/// holds.
#[cfg(test)]
pub(crate) async fn finish_gen_group_while(
    store: &store::Store,
    models_dir: &Path,
    group: &str,
    in_use: &(dyn Fn(&str) -> bool + Sync),
) -> AppResult<()> {
    let meta: GroupMeta = store
        .get_setting(&meta_key(group))
        .await?
        .ok_or_else(|| AppError::internal("download group without metadata"))?;
    let rows = store.list_downloads(Some(group.to_string())).await?;
    for row in &rows {
        note_written(store, group, &row.dest_path).await?;
        store
            .update_download(
                row.id,
                DownloadPatch {
                    status: Some(DownloadStatus::Verifying),
                    bytes_done: Some(row.size_bytes),
                    ..Default::default()
                },
            )
            .await?;
    }
    if meta.voice.is_some() {
        register_voice_model(store, models_dir, group, &meta).await?;
    } else if meta.lora.is_some() {
        register_lora(store, models_dir, group, &meta, in_use).await?;
    } else if meta.upscaler.is_some() {
        register_upscaler(store, models_dir, group, &meta).await?;
    } else {
        register_gen_model(store, models_dir, group, &meta, in_use).await?;
    }
    for row in &rows {
        store
            .update_download(
                row.id,
                DownloadPatch {
                    status: Some(DownloadStatus::Completed),
                    ..Default::default()
                },
            )
            .await?;
    }
    let _ = store.delete_setting(&written_key(group)).await;
    Ok(())
}

/// The files a download not finished yet writes (a paused, failed or cancelled one too: it
/// can go on), other than group `except`'s, and the files such a picture or video model's
/// download found already here and will use ([`GenGroupPart::present`]): nothing deletes
/// them meanwhile. A group's metadata that cannot be read is an error, never taken for a
/// group that uses nothing: what this returns guards deleting.
pub(crate) async fn files_being_written(
    store: &store::Store,
    except: Option<&str>,
) -> AppResult<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    let mut groups = BTreeSet::new();
    for row in store.list_downloads(None).await? {
        if row.status != DownloadStatus::Completed && Some(row.group_id.as_str()) != except {
            files.insert(row.dest_path);
            groups.insert(row.group_id);
        }
    }
    for group in groups {
        let meta: Option<GroupMeta> = store.get_setting(&meta_key(&group)).await?;
        let present = meta
            .into_iter()
            .flat_map(|m| m.generator)
            .flat_map(|g| g.parts)
            .filter_map(|p| p.present);
        files.extend(present);
    }
    Ok(files)
}

fn meta_key(group: &str) -> String {
    format!("downloadGroup:{group}")
}

/// 0.0.7 (P6b round 2): the settings key saved while a group is being cancelled, from before
/// its task is stopped until its files are gone. Meanwhile it shows as "cancelling", nothing
/// follows it or starts beside it, it cannot be resumed, and if the app stops first the
/// cancel is finished at the next start.
fn cancelling_key(group: &str) -> String {
    format!("downloadCancelling:{group}")
}

/// Whether `group` is being cancelled ([`cancelling_key`]).
async fn is_cancelling(store: &store::Store, group: &str) -> bool {
    store
        .get_setting::<bool>(&cancelling_key(group))
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// What the UI shows for a group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadGroupDto {
    pub id: String,
    pub repo: String,
    pub label: String,
    pub file_count: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub status: String,
    pub error: Option<AppError>,
    pub bytes_per_second: Option<f64>,
    pub unverified: bool,
    /// 0.0.7 (P6b review m5): a file is being checked (its SHA-256 worked out), which takes
    /// minutes for a large one; the row says so instead of "downloading".
    pub checking: bool,
    /// 0.1.0 Studio: what the picture or video model this group downloads makes (`image`,
    /// `image-edit` or `video`), so Downloads labels it; `None` for a chat model's group.
    pub generator_kind: Option<String>,
    /// 0.1.0 Studio: the installed id of the picture or video model this group downloads
    /// ([`GenGroup::gen_model_id`]), so Get models shows its progress on that model's
    /// row; `None` for a chat model's group.
    pub gen_model_id: Option<String>,
    /// 0.2.0 (Task S10): the id of the LoRA this group downloads ([`LoraGroup::id`]), so a
    /// finished LoRA download can be offered for use; `None` for any other group.
    pub lora_id: Option<String>,
    /// The id of the upscaler this group downloads (`hf:<owner>/<repo>:<file>`, the id its
    /// installed row gets), so two of one file name in a repository keep apart; `None` for any
    /// other group.
    pub upscaler_id: Option<String>,
    /// 0.3.0 (Voice): the id of the voice model this group downloads
    /// ([`VoiceGroup::voice_model_id`](crate::voice::models::VoiceGroup)), so Voice shows its
    /// progress on that suggestion and Downloads names it a voice model; `None` for any other
    /// group.
    pub voice_model_id: Option<String>,
    /// 0.3.0 (Task X1): the paths in their repository of the voice model's backbone and
    /// mmproj, so Downloads tells two searched voice models of one name apart (their ids name
    /// no file); `None` for any other group.
    pub voice_backbone: Option<String>,
    pub voice_mmproj: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_file: Option<SavedFileDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SavedFileDto {
    pub commit: String,
    pub path: String,
}

#[derive(Default)]
struct Live {
    /// Bytes on disk per file path, while running.
    done: HashMap<String, u64>,
    speed: Option<f64>,
    last_emit: Option<Instant>,
    last_persist: Option<Instant>,
    window: Option<(Instant, u64)>,
    /// A file is being checked now ([`Progress::Checking`]).
    checking: bool,
}

impl Live {
    /// Notes progress on `file` at `now`. Returns whether to tell the window, and whether to
    /// save the bytes on the file's row.
    fn note(&mut self, file: &str, p: Progress, now: Instant) -> (bool, bool) {
        let n = match p {
            Progress::Bytes(n) => {
                self.checking = false;
                n
            }
            // A file found in place counts as done as far as it is checked; the check of a
            // file that just finished downloading keeps its bytes, so the bar never goes back.
            Progress::Checking(n) => {
                self.checking = true;
                let done = self.done.get(file).copied().unwrap_or(0).max(n);
                self.done.insert(file.to_string(), done);
                let emit = self
                    .last_emit
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(300));
                if emit {
                    self.last_emit = Some(now);
                }
                return (emit, false);
            }
        };
        self.done.insert(file.to_string(), n);
        let total: u64 = self.done.values().sum();
        match self.window {
            Some((t0, b0)) if now.duration_since(t0) >= Duration::from_secs(2) => {
                let secs = now.duration_since(t0).as_secs_f64();
                self.speed = Some(total.saturating_sub(b0) as f64 / secs);
                self.window = Some((now, total));
            }
            None => self.window = Some((now, total)),
            _ => {}
        }
        let emit = self
            .last_emit
            .is_none_or(|t| now.duration_since(t) >= Duration::from_millis(300));
        if emit {
            self.last_emit = Some(now);
        }
        let persist = self
            .last_persist
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(3));
        if persist {
            self.last_persist = Some(now);
        }
        (emit, persist)
    }
}

/// What a finished download saves with the model besides its file (0.0.6 item 4): the
/// catalog id, the file's path in its repository and what the uploader listed.
fn saved_facts(meta: &GroupMeta) -> crate::hub::SavedFacts {
    crate::hub::SavedFacts {
        catalog_id: meta.catalog_id.clone(),
        repo_file: meta.model_files.first().cloned(),
        hub: meta.hub.clone(),
        parameters: meta.parameters,
        image_files: meta.image_files.clone(),
        projector_sha256: None,
        speedup_files: meta.speedup_files.clone(),
    }
}

/// A group's task while it runs.
struct Running {
    /// Cancelled by Pause and by Cancel.
    token: CancellationToken,
    /// Pause cancelled `token` (else Cancel did).
    paused: bool,
    /// 0.0.7 (P6b review m1): cancelled once the task has ended. Cancel waits for it before it
    /// deletes anything, so no file is written, renamed or added after Cancel looked.
    ended: CancellationToken,
    /// Which task this is ([`NEXT_TASK`]), so the end of one never takes off a newer task of
    /// the same group ([`TaskEnd`]).
    id: u64,
}

/// The id of the next group task.
static NEXT_TASK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// 0.0.7 (P6b round 2): ends a group's task however it ends, a panic included: its entry
/// leaves `running` (only its own: a newer task of the group keeps its entry), its live
/// progress goes, and `ended` fires, so Cancel never waits for a task that is gone.
struct TaskEnd {
    manager: Arc<DownloadManager>,
    group: String,
    id: u64,
    ended: CancellationToken,
    finished: bool,
}

impl TaskEnd {
    fn new(
        manager: Arc<DownloadManager>,
        group: String,
        id: u64,
        ended: CancellationToken,
    ) -> Self {
        Self {
            manager,
            group,
            id,
            ended,
            finished: false,
        }
    }

    /// Takes the task off `running` and drops its live progress, once. Returns whether Pause
    /// stopped it.
    fn finish(&mut self) -> bool {
        if std::mem::replace(&mut self.finished, true) {
            return false;
        }
        let mine = self.manager.running.lock().ok().and_then(|mut r| {
            if r.get(&self.group).is_some_and(|e| e.id == self.id) {
                r.remove(&self.group)
            } else {
                None
            }
        });
        let Some(mine) = mine else {
            return false;
        };
        if let Ok(mut l) = self.manager.live.lock() {
            l.remove(&self.group);
        }
        mine.paused
    }
}

impl Drop for TaskEnd {
    fn drop(&mut self) {
        self.finish();
        self.ended.cancel();
    }
}

/// How long Cancel waits for a group's task to end. Every step stops at once on cancel
/// (checking a file too) except adding the finished model, which reads only its header.
const CANCEL_WAIT: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct DownloadManager {
    running: StdMutex<HashMap<String, Running>>,
    live: StdMutex<HashMap<String, Live>>,
    /// 0.0.7 (P6): held while a new download is checked against the others and recorded,
    /// so two starts at once (a double click) cannot both find nothing.
    starting: tokio::sync::Mutex<()>,
}

impl DownloadManager {
    /// Whether any model or engine download is currently active.
    pub fn any_running(&self) -> bool {
        let running = self.running.lock().map(|m| !m.is_empty()).unwrap_or(false);
        let live = self.live.lock().map(|m| !m.is_empty()).unwrap_or(false);
        running || live
    }
}

/// The unsigned resolve URL stored with each row (the signed CDN URL is never stored).
fn resolve_url(repo: &str, commit: &str, file: &str) -> String {
    format!("https://huggingface.co/{repo}/resolve/{commit}/{file}")
}

fn status_name(s: DownloadStatus) -> &'static str {
    match s {
        DownloadStatus::Queued => "queued",
        DownloadStatus::Downloading => "downloading",
        DownloadStatus::Paused => "paused",
        DownloadStatus::Verifying => "verifying",
        DownloadStatus::Completed => "done",
        DownloadStatus::Failed => "error",
        DownloadStatus::Cancelled => "cancelled",
    }
}

fn download_error_to_app(e: &models::download::DownloadError) -> AppError {
    use models::download::DownloadError as D;
    use models::hf::HfError as H;
    match e {
        D::Hub(H::NeedsToken) => AppError::new(
            "hf_needs_token",
            "This model is gated.",
            "Add a Hugging Face token in Settings → Hugging Face, then resume the download.",
            e.to_string(),
        ),
        D::Hub(H::NeedsTerms) => AppError::new(
            "hf_needs_terms",
            "You have not accepted this model's terms.",
            "Open the model page on Hugging Face, accept its terms, then resume the download.",
            e.to_string(),
        ),
        D::Hub(H::BlockedHost(h)) => AppError::new(
            "blocked_host",
            format!("The download was redirected to a host the app does not trust ({h})."),
            "Report this; Hugging Face may have changed its download servers.",
            e.to_string(),
        ),
        D::Hub(H::RateLimited(s)) => AppError::new(
            "hf_rate_limited",
            "Hugging Face is limiting requests from this network.",
            format!("Wait about {s} seconds, then resume."),
            e.to_string(),
        ),
        D::Hub(H::Network(_)) => AppError::new(
            "network",
            "The download was interrupted.",
            "Check your connection, then resume; the download continues where it stopped.",
            e.to_string(),
        ),
        D::ChecksumMismatch => AppError::new(
            "checksum_mismatch",
            "The downloaded file does not match its published checksum, so it was deleted.",
            "Try the download again. If it keeps failing, the file on Hugging Face may be damaged.",
            e.to_string(),
        ),
        D::ChangedUpstream => AppError::new(
            "changed_upstream",
            "The file changed on Hugging Face after it was listed.",
            "Open the model again and start a new download.",
            e.to_string(),
        ),
        D::DiskFull => AppError::new(
            "disk_full",
            "The disk is full.",
            "Free some space or choose another models folder, then resume.",
            e.to_string(),
        ),
        _ => AppError::new(
            "download_failed",
            "The download failed.",
            "Resume it, or cancel and try again.",
            e.to_string(),
        ),
    }
}

/// [`download_error_to_app`] for a download of `what`: a LoRA's (ruling S10-lora-words) is
/// never called a model: a gated repo, its terms, and a file that changed upstream.
fn download_error_for(e: &models::download::DownloadError, what: Fetching) -> AppError {
    let err = download_error_to_app(e);
    if what != Fetching::Lora {
        return err;
    }
    let (message, next_step) = match err.code.as_str() {
        "hf_needs_token" => (
            studio_errors::LORA_GATED,
            "Add a Hugging Face token in Settings → Hugging Face, then resume the download.",
        ),
        "hf_needs_terms" => (
            studio_errors::LORA_TERMS,
            "Open its page on Hugging Face, accept its terms, then resume the download.",
        ),
        "changed_upstream" => (
            "The file changed on Hugging Face after it was listed.",
            "Open the repository again and start a new download.",
        ),
        _ => return err,
    };
    AppError::new(&err.code, message, next_step, err.details)
}

// ---- 0.0.7 (P6): what a group's rows mean -------------------------------------------

/// Whether the file at `dest` is whole: `size` bytes at its final name. A download gets its
/// final name only once it finished and was checked (`download_file` renames it then).
fn file_whole(dest: &Path, size: u64) -> bool {
    std::fs::metadata(dest).is_ok_and(|m| m.is_file() && m.len() == size)
}

/// The code of [`last_step_error`]: the group's files were all finished and checked when
/// its last step failed.
const LAST_STEP_FAILED: &str = "download_not_added";

/// Whether a failed row failed at the group's last step, after its file was finished and
/// checked ([`mark_failed`] with [`last_step_error`]), not while it was being downloaded.
fn failed_at_last_step(row: &store::Download) -> bool {
    failed_with(row, LAST_STEP_FAILED)
}

/// Whether `row` failed with the error of code `code` ([`mark_failed`]).
fn failed_with(row: &store::Download, code: &str) -> bool {
    row.status == DownloadStatus::Failed
        && row
            .error
            .as_deref()
            .and_then(|e| serde_json::from_str::<AppError>(e).ok())
            .is_some_and(|e| e.code == code)
}

/// Whether a row's file needs no more downloading: the group is done with it, or the file
/// is whole and only the group's last step (adding the model) is left, or failed. 0.0.7
/// (P6b review M1): a row that failed while downloading never counts, whatever is at its
/// final name (an older or damaged file of the same size the fetch never replaced): it is
/// downloaded again, so checked, and not fetched again when it is the same file.
fn file_done(row: &store::Download, whole: bool) -> bool {
    match row.status {
        DownloadStatus::Completed => true,
        DownloadStatus::Verifying => whole,
        DownloadStatus::Failed => whole && failed_at_last_step(row),
        _ => false,
    }
}

/// What Resume makes of a row: `None` leaves it (the group is done with it); a whole file
/// waits for the last step again (`Verifying`), so it is never downloaded again; any other
/// file is downloaded (`Queued`), going on from its partial file.
fn status_on_resume(row: &store::Download, whole: bool) -> Option<DownloadStatus> {
    if row.status == DownloadStatus::Completed {
        None
    } else if file_done(row, whole) {
        Some(DownloadStatus::Verifying)
    } else {
        Some(DownloadStatus::Queued)
    }
}

/// The status the UI shows for a group, from its rows and whether its task runs. A finished
/// file (`Verifying`) is progress only while the task runs: a group paused after its first
/// file is paused, and one that stopped for any other reason can be resumed. A cancelled
/// row means "cancelled" only while Cancel stops the task (P6b review m2): left over by a
/// cancel that did not finish, the group shows as paused, so Cancel and Resume are there.
fn group_status(rows: &[DownloadStatus], running: bool) -> DownloadStatus {
    use DownloadStatus as S;
    if rows.iter().all(|s| *s == S::Completed) {
        S::Completed
    } else if rows.contains(&S::Failed) {
        S::Failed
    } else if running && rows.contains(&S::Cancelled) {
        S::Cancelled
    } else if rows.contains(&S::Paused) || !running {
        S::Paused
    } else if rows
        .iter()
        .any(|s| matches!(s, S::Downloading | S::Verifying))
    {
        S::Downloading
    } else {
        S::Queued
    }
}

/// Whether a group was going when the app last stopped, so it goes on by itself at the next
/// start: a file to download or the last step left, and nothing paused, failed or cancelled.
fn resumes_at_start(rows: &[DownloadStatus]) -> bool {
    use DownloadStatus as S;
    rows.iter()
        .any(|s| matches!(s, S::Downloading | S::Queued | S::Verifying))
        && !rows
            .iter()
            .any(|s| matches!(s, S::Paused | S::Failed | S::Cancelled))
}

/// What a new download does about the downloads not finished yet that write the same files
/// (anything not done: a paused or failed one can go on, and so can one whose cancel did not
/// finish), so that two downloads never write one file at once ([`plan_start`]).
#[derive(Debug, PartialEq, Eq)]
enum Start {
    /// No other download writes its files: it is recorded and starts.
    New,
    /// A download of the same kind writes all its files and runs (a second click on
    /// Download, the same model again after Back, the image file asked for again): that
    /// one is it.
    Join(String),
    /// That download stopped (paused, or the app closed meanwhile): it goes on.
    Resume(String),
    /// That download failed: it is forgotten, and this one starts with the newest listing,
    /// going on from the partial files that are still the same file.
    Replace(String),
    /// Another download writes some of its files (another model of the repository that
    /// shares the image file, or the image file for another model): refused until that one
    /// is done. `running`: that download's task runs (else it is paused or failed).
    Busy { running: bool },
    /// A download that writes some of its files is being cancelled: refused until it is gone.
    Cancelling,
}

/// Decides [`Start`] for a new download of `new` that writes `dests`, from every download
/// row, the saved metadata of a group (`meta_of`) and whether a group's task runs
/// (`running`) or is being cancelled (`cancelling`, [`cancelling_key`]). A download joins only
/// one of the same kind that writes all its files: an
/// image file for an installed model joins only a download of the image file for that same
/// model (never another model's download, which would then be restarted, shown and added in
/// its place), and a model download only a model download.
fn plan_start(
    new: &GroupMeta,
    dests: &[String],
    rows: &[store::Download],
    meta_of: impl Fn(&str) -> Option<GroupMeta>,
    running: impl Fn(&str) -> bool,
    cancelling: impl Fn(&str) -> bool,
) -> Start {
    // P6b round 2: a cancelled row counts too. It is left only by a cancel that did not
    // finish, and that group's cancel would delete what a second download wrote.
    let busy: Vec<&store::Download> = rows
        .iter()
        .filter(|r| r.status != DownloadStatus::Completed)
        .filter(|r| dests.contains(&r.dest_path))
        .collect();
    let Some(first) = busy.first() else {
        return Start::New;
    };
    if busy.iter().any(|r| cancelling(&r.group_id)) {
        return Start::Cancelling;
    }
    let group = first.group_id.as_str();
    let one_group = busy.iter().all(|r| r.group_id == group);
    let all_there = dests.iter().all(|d| busy.iter().any(|r| &r.dest_path == d));
    // 0.1.0 Studio: a chat download of FLUX.2 klein's text encoder never joins klein's.
    let same_kind = meta_of(group).is_some_and(|m| {
        m.file_only == new.file_only
            && m.image_file_for == new.image_file_for
            && m.speedup_file_for == new.speedup_file_for
            && generator_id(&m) == generator_id(new)
            && lora_id(&m) == lora_id(new)
            && voice_id(&m) == voice_id(new)
    });
    if !(one_group && all_there && same_kind) {
        return Start::Busy {
            running: busy.iter().any(|r| running(&r.group_id)),
        };
    }
    let failed = rows
        .iter()
        .any(|r| r.group_id == group && r.status == DownloadStatus::Failed);
    if running(group) {
        Start::Join(group.to_string())
    } else if failed {
        Start::Replace(group.to_string())
    } else {
        Start::Resume(group.to_string())
    }
}

/// The picture or video model a group downloads, if any.
fn generator_id(meta: &GroupMeta) -> Option<&str> {
    meta.generator.as_ref().map(|g| g.gen_model_id.as_str())
}

/// 0.2.0: the LoRA a group downloads, if any. Two LoRAs whose names meet in one file (a
/// repo's `x.safetensors` and `x.sft`) never join: the second waits for the first.
fn lora_id(meta: &GroupMeta) -> Option<&str> {
    meta.lora.as_ref().map(|l| l.id.as_str())
}

/// 0.3.0: the voice model a group downloads, if any. A chat download of a voice model's
/// backbone never joins the voice model's download.
fn voice_id(meta: &GroupMeta) -> Option<&str> {
    meta.voice.as_ref().map(|v| v.voice_model_id.as_str())
}

/// What a download fetches, for the words of its refusals: a model's files, the image file
/// or speed-up file for an installed model, or (0.2.0, ruling S10-lora-words) a LoRA's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fetching {
    Model,
    ImageFile,
    SpeedupFile,
    Lora,
}

impl Fetching {
    /// What the download `meta` describes fetches.
    fn of(meta: &GroupMeta) -> Self {
        if meta.lora.is_some() {
            Fetching::Lora
        } else if meta.image_file_for.is_some() {
            Fetching::ImageFile
        } else if meta.speedup_file_for.is_some() {
            Fetching::SpeedupFile
        } else {
            Fetching::Model
        }
    }
}

/// A new download refused because another download writes some of its files
/// ([`Start::Busy`]). An image file for an installed model is written next to that model, so
/// once the other download is done the model finds it there and uses it. `running`: that
/// download runs (else it is paused or failed).
fn busy_error(what: Fetching, running: bool) -> AppError {
    let (message, next_step) = match (what, running) {
        (Fetching::ImageFile, true) => (
            "This image file is already being downloaded with another model. This model uses it too once that download is done.",
            "See Models → Downloads.",
        ),
        (Fetching::ImageFile, false) => (
            "This image file is part of another model's download, which has stopped. This model uses it too once that download is done.",
            "Resume that download in Models → Downloads, or cancel it there and try again.",
        ),
        (Fetching::SpeedupFile, true) => (
            "This speed-up file is already being downloaded for another model. This model uses it too once that download is done.",
            "See Models → Downloads.",
        ),
        (Fetching::SpeedupFile, false) => (
            "This speed-up file is part of another download, which has stopped.",
            "Resume that download in Models → Downloads, or cancel it there and try again.",
        ),
        (Fetching::Model, true) => (
            "One of this model's files is already being downloaded.",
            "Let that download finish, or cancel it in Downloads, then try again.",
        ),
        (Fetching::Model, false) => (
            "One of this model's files is part of another download, which has stopped.",
            "Resume or cancel that download in Downloads, then try again.",
        ),
        (Fetching::Lora, true) => (
            "This LoRA's file is already being downloaded.",
            "Let that download finish, or cancel it in Downloads, then try again.",
        ),
        (Fetching::Lora, false) => (
            "This LoRA's file is part of another download, which has stopped.",
            "Resume or cancel that download in Downloads, then try again.",
        ),
    };
    AppError::new("already_downloading", message, next_step, String::new())
}

/// A new download refused because a download of some of its files is being cancelled
/// ([`Start::Cancelling`]).
fn cancelling_error(what: Fetching) -> AppError {
    let message = match what {
        Fetching::ImageFile => "This image file is part of a download that is being cancelled.",
        Fetching::SpeedupFile => {
            "This speed-up file is part of a download that is being cancelled."
        }
        Fetching::Model => {
            "One of this model's files is part of a download that is being cancelled."
        }
        Fetching::Lora => "This LoRA's file is part of a download that is being cancelled.",
    };
    AppError::new(
        "download_cancelling",
        message,
        "Wait a moment, then try again.",
        String::new(),
    )
}

/// What [`DownloadManager::record`] did with a new download.
#[derive(Debug)]
enum Recorded {
    /// Recorded it as a new group, to start.
    New(String),
    /// The group that writes the same files, which runs: nothing to do.
    Join(String),
    /// Readied the group that writes the same files to go on, to start.
    Resume(String),
    /// Recorded it as a new group, to start, in place of a failed group; `old` is how that
    /// one now shows (cancelled).
    Replaced {
        new: String,
        old: Option<Box<DownloadGroupDto>>,
    },
}

/// Records a new group: its metadata and a row per file. Returns its id.
async fn insert_group(
    store: &store::Store,
    meta: &GroupMeta,
    files: &[(FileSpec, PathBuf)],
) -> AppResult<String> {
    let group = uuid::Uuid::new_v4().to_string();
    store.set_setting(&meta_key(&group), meta).await?;
    for (spec, dest) in files {
        store
            .insert_download(NewDownload {
                group_id: group.clone(),
                repo: spec.repo.clone(),
                file: spec.path.clone(),
                url: resolve_url(&spec.repo, &spec.commit, &spec.path),
                dest_path: dest.display().to_string(),
                size_bytes: spec.size,
                sha256: spec.sha256.clone().unwrap_or_default(),
            })
            .await?;
    }
    Ok(group)
}

/// Forgets a failed group that a new download of the same files replaces: its rows and
/// metadata go. Its partial files of the files in `keep` stay, so the new download goes on
/// from those that are still the same file; its other partial files go. Returns the files
/// in `keep` it wrote itself ([`written_key`]), which the new download takes over.
async fn forget_group(
    store: &store::Store,
    group: &str,
    keep: &[String],
) -> AppResult<Vec<String>> {
    for row in store.list_downloads(Some(group.to_string())).await? {
        if !keep.contains(&row.dest_path) {
            models::download::discard_partial(Path::new(&row.dest_path)).await;
        }
    }
    let written: Vec<String> = written_by(store, group)
        .await
        .into_iter()
        .filter(|d| keep.contains(d))
        .collect();
    store.delete_download_group(group.to_string()).await?;
    let _ = store.delete_setting(&meta_key(group)).await;
    let _ = store.delete_setting(&written_key(group)).await;
    let _ = store.delete_setting(&cancelling_key(group)).await;
    Ok(written)
}

/// 0.4.0: forgets a group whose files are gone (the speech model was removed): its rows and
/// saved metadata go, and no file is touched.
pub(crate) async fn forget_finished_group(store: &store::Store, group: &str) -> AppResult<()> {
    store.delete_download_group(group.to_string()).await?;
    let _ = store.delete_setting(&meta_key(group)).await;
    let _ = store.delete_setting(&written_key(group)).await;
    let _ = store.delete_setting(&cancelling_key(group)).await;
    Ok(())
}

/// Whether the last step of the group `meta` refused its file for what it is, so trying that
/// step again could not help: the group then says the refusal itself.
fn refused_for_good(meta: &GroupMeta, e: &AppError) -> bool {
    [
        studio_errors::NOT_THAT_MODEL,
        studio_errors::NOT_A_LORA,
        crate::voice::errors::CANT_RUN,
    ]
    .contains(&e.code.as_str())
        // Of an upscaler only: a model whose recipe this version lacks keeps its files.
        || (meta.upscaler.is_some() && e.code == studio_errors::not_supported_yet("").code)
}

/// What the group `meta` says when its files are all there but its last step failed: adding
/// the model to Installed (0.1.0: a picture or video model to Studio), or recording the image
/// file on its model. Resume tries that step again without downloading anything.
fn last_step_error(meta: &GroupMeta, e: &AppError) -> AppError {
    let what = if meta.image_file_for.is_some() {
        "The image file was downloaded, but it could not be added to its model."
    } else if meta.speedup_file_for.is_some() {
        "The speed-up file was downloaded, but it could not be added to its model."
    } else if meta.generator.is_some() {
        "The model was downloaded, but it could not be added to Studio."
    } else if meta.lora.is_some() {
        "The LoRA was downloaded, but it could not be added to Studio."
    } else if meta.upscaler.is_some() {
        "The upscaler was downloaded, but it could not be added to Studio."
    } else if meta.voice.is_some() {
        "The voice model was downloaded, but it could not be added to Voice."
    } else {
        "The model was downloaded, but it could not be added to Installed."
    };
    AppError::new(
        LAST_STEP_FAILED,
        format!("{what} {}", e.message),
        "Resume to try again. If it fails again, cancel the download.",
        format!("{}: {}", e.code, e.details),
    )
}

/// Readies the rows of a stopped group to go on, each as [`status_on_resume`] says, with its
/// error cleared.
async fn requeue(store: &store::Store, group: &str) -> AppResult<()> {
    for row in store.list_downloads(Some(group.to_string())).await? {
        let whole = file_whole(Path::new(&row.dest_path), row.size_bytes);
        if let Some(status) = status_on_resume(&row, whole) {
            store
                .update_download(
                    row.id,
                    DownloadPatch {
                        status: Some(status),
                        error: Some(None),
                        ..Default::default()
                    },
                )
                .await?;
        }
    }
    Ok(())
}

/// Marks every row of `group` failed with `err`, for the UI ([`last_step_error`]).
async fn mark_failed(store: &store::Store, group: &str, err: &AppError) -> AppResult<()> {
    let text = serde_json::to_string(err).unwrap_or_default();
    for row in store.list_downloads(Some(group.to_string())).await? {
        store
            .update_download(
                row.id,
                DownloadPatch {
                    status: Some(DownloadStatus::Failed),
                    error: Some(Some(text.clone())),
                    ..Default::default()
                },
            )
            .await?;
    }
    Ok(())
}

/// 0.0.7 (P6b review C1): the settings key of the files a group wrote itself (renamed from
/// its own partial file into place), the only finished files Cancel may delete. Kept beside
/// the group's metadata, so nothing that builds a `GroupMeta` changes.
fn written_key(group: &str) -> String {
    format!("downloadWritten:{group}")
}

/// The files `group` wrote itself ([`written_key`]); none when they cannot be read (then
/// Cancel keeps every finished file).
async fn written_by(store: &store::Store, group: &str) -> Vec<String> {
    store
        .get_setting(&written_key(group))
        .await
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Remembers that `group` wrote the file at `dest` itself.
async fn note_written(store: &store::Store, group: &str, dest: &str) -> AppResult<()> {
    let mut written = written_by(store, group).await;
    if !written.iter().any(|d| d == dest) {
        written.push(dest.to_string());
        store.set_setting(&written_key(group), &written).await?;
    }
    Ok(())
}

/// The finished files Cancel deletes besides the partial ones (0.0.7, P6b review C1): only
/// files the group wrote itself (`written`), still whole at their final name, inside `root`
/// once links are followed (the models folder, or for an image file the model's own
/// folder), and used by no installed model (`in_use`: its own file, or its image file,
/// which two models can share; 0.1.0: or a part of a picture or video model). A file the
/// download found in place (another app's copy, a
/// model taken off the list, a file copied in by hand) or one a failed fetch never replaced
/// is not its own and stays. When unsure (no folder known, a path that cannot be followed),
/// the file stays.
fn files_to_delete_on_cancel(
    rows: &[store::Download],
    written: &[String],
    root: Option<&Path>,
    in_use: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let Some(root) = root.and_then(|r| dunce::canonicalize(r).ok()) else {
        return Vec::new();
    };
    rows.iter()
        .filter(|r| r.status != DownloadStatus::Completed)
        .filter(|r| written.contains(&r.dest_path))
        .filter(|r| file_whole(Path::new(&r.dest_path), r.size_bytes))
        .map(|r| PathBuf::from(&r.dest_path))
        .filter(|p| dunce::canonicalize(p).is_ok_and(|real| inside_folder(&real, &root)))
        .filter(|p| !in_use(p))
        .collect()
}

/// 0.0.7 (P6b round 2): whether the real path `file` is inside the real folder `root`.
/// `dunce` keeps Windows' verbatim prefix (`\\?\C:\…`, `\\?\UNC\server\…`) for a path
/// over 260 characters, so one side can have it and the other not: it is left out of both.
pub(crate) fn inside_folder(file: &Path, root: &Path) -> bool {
    inside_by(
        &file.to_string_lossy(),
        &root.to_string_lossy(),
        cfg!(windows),
    )
}

/// [`inside_folder`] on paths as text; `windows`: `\` separates too, and the verbatim
/// prefix is known.
fn inside_by(file: &str, root: &str, windows: bool) -> bool {
    let plain = |p: &str| -> String {
        if windows {
            if let Some(rest) = p.strip_prefix(r"\\?\UNC\") {
                return format!(r"\\{rest}");
            }
            if let Some(rest) = p.strip_prefix(r"\\?\") {
                return rest.to_string();
            }
        }
        p.to_string()
    };
    let separator = |c: char| c == '/' || (windows && c == '\\');
    let (file, root) = (plain(file), plain(root));
    file.strip_prefix(root.trim_end_matches(separator))
        .is_some_and(|rest| rest.starts_with(separator))
}

/// Deletes a cancelled group's files and forgets it: its partial files, and the finished
/// files [`files_to_delete_on_cancel`] allows (the models folder, or for an image file the
/// model's own folder, is where they may be). P6b round 2: never a file, partial or whole,
/// that another download not finished yet writes; and for Delete's cancel of an image file
/// (`deleting_model`), the model being deleted counts as using nothing, so the image file the
/// download wrote goes.
async fn clean_up(
    store: &store::Store,
    group: &str,
    models_dir: &Path,
    deleting_model: Option<&str>,
) -> AppResult<()> {
    let rows = store.list_downloads(Some(group.to_string())).await?;
    let elsewhere = files_being_written(store, Some(group)).await?;
    let meta: Option<GroupMeta> = store.get_setting(&meta_key(group)).await.ok().flatten();
    let written = written_by(store, group).await;
    for row in &rows {
        if row.status != DownloadStatus::Completed && !elsewhere.contains(&row.dest_path) {
            models::download::discard_partial(Path::new(&row.dest_path)).await;
        }
    }
    let root = match meta.as_ref().and_then(|m| {
        m.image_file_for
            .as_deref()
            .or(m.speedup_file_for.as_deref())
    }) {
        Some(model) => Path::new(model).parent().map(Path::to_path_buf),
        None => Some(models_dir.to_path_buf()),
    };
    // 0.1.0 Studio: nor a part of an installed picture or video model (*Download again*
    // fetches a damaged shared part again).
    // 0.3.0: nor a file of a voice model.
    match (
        store.list_models().await.map_err(AppError::from),
        crate::hub::app_model_files(store, models_dir).await,
    ) {
        (Ok(mut installed), Ok(gen_files)) => {
            if let Some(model) = deleting_model {
                installed.retain(|m| !crate::model_options::same_file(&m.path, model));
            }
            let in_use = |p: &Path| {
                elsewhere.iter().any(|d| Path::new(d) == p)
                    || crate::hub::used_elsewhere(&installed, &gen_files, p)
            };
            for path in files_to_delete_on_cancel(&rows, &written, root.as_deref(), in_use) {
                if let Err(e) = tokio::fs::remove_file(&path).await {
                    tracing::warn!("a finished file of a cancelled download stayed: {e}");
                }
            }
        }
        (Err(e), _) | (_, Err(e)) => {
            tracing::warn!("the finished files of a cancelled download stayed: {e}");
        }
    }
    store.delete_download_group(group.to_string()).await?;
    let _ = store.delete_setting(&meta_key(group)).await;
    let _ = store.delete_setting(&written_key(group)).await;
    let _ = store.delete_setting(&cancelling_key(group)).await;
    Ok(())
}

/// What the app does with a group it finds when it starts.
#[derive(Debug, PartialEq, Eq)]
enum AtStart {
    /// It was going when the app stopped: it goes on.
    Resume,
    /// It was being cancelled when the app stopped: the cancel is finished.
    FinishCancel,
    /// Paused, failed or done: it stays as it is.
    Leave,
}

/// [`AtStart`] for a group with rows in `statuses`. A cancelled row is left only by a cancel
/// that did not finish (the app was closed while it ran, or a store error): it is finished
/// (P6b review m2). P6b round 2: so is a group marked as being cancelled (`cancelling`,
/// [`cancelling_key`]) whatever its rows say: its last file had finished (nothing was marked
/// cancelled), or its task was stuck (still "downloading").
fn at_start(statuses: &[DownloadStatus], cancelling: bool) -> AtStart {
    if cancelling || statuses.contains(&DownloadStatus::Cancelled) {
        AtStart::FinishCancel
    } else if resumes_at_start(statuses) {
        AtStart::Resume
    } else {
        AtStart::Leave
    }
}

mod disk;
use disk::*;

impl DownloadManager {
    fn emit(&self, app: &AppHandle, dto: DownloadGroupDto) {
        crate::attention::download_changed(app, &dto);
        let _ = app.emit_to(crate::MAIN_WINDOW, "download-progress", dto);
    }

    /// Whether the group's task runs now.
    fn is_running(&self, group: &str) -> bool {
        self.running.lock().is_ok_and(|r| r.contains_key(group))
    }

    /// Builds the DTO for one group from its rows and live progress.
    async fn group_dto(
        &self,
        store: &store::Store,
        group: &str,
    ) -> AppResult<Option<DownloadGroupDto>> {
        let rows = store.list_downloads(Some(group.to_string())).await?;
        if rows.is_empty() {
            return Ok(None);
        }
        let meta: Option<GroupMeta> = store.get_setting(&meta_key(group)).await?;
        let cancelling = is_cancelling(store, group).await;
        // 0.0.7 (P6): the status is worked out knowing whether the task runs.
        let running = self.is_running(group);
        let live = self.live.lock().ok();
        let live = live.as_ref().and_then(|l| l.get(group));
        let bytes_total = rows.iter().map(|r| r.size_bytes).sum();
        let bytes_done = rows
            .iter()
            .map(|r| {
                live.and_then(|l| l.done.get(&r.file).copied())
                    .unwrap_or(r.bytes_done)
            })
            .sum();
        let statuses: Vec<DownloadStatus> = rows.iter().map(|r| r.status).collect();
        let status = group_status(&statuses, running);
        // P6b round 2: while Cancel stops it and deletes its files (and after a cancel that
        // did not finish in time), it says so; done before Cancel could stop it, it is done.
        let status = if status != DownloadStatus::Completed && cancelling {
            "cancelling"
        } else {
            status_name(status)
        };
        let error = rows
            .iter()
            .find_map(|r| r.error.as_ref())
            .and_then(|e| serde_json::from_str::<AppError>(e).ok());
        Ok(Some(DownloadGroupDto {
            id: group.to_string(),
            repo: meta
                .as_ref()
                .map(|m| m.repo.clone())
                .unwrap_or_else(|| rows[0].repo.clone()),
            label: meta
                .as_ref()
                .map(|m| m.label.clone())
                .unwrap_or_else(|| rows[0].file.clone()),
            saved_file: meta.as_ref().filter(|m| m.file_only).map(|m| SavedFileDto {
                commit: m.commit.clone(),
                path: rows[0].dest_path.clone(),
            }),
            file_count: rows.len(),
            bytes_done,
            bytes_total,
            status: status.to_string(),
            error,
            bytes_per_second: live.and_then(|l| l.speed),
            unverified: rows.iter().any(|r| r.sha256.is_empty()),
            checking: live.is_some_and(|l| l.checking),
            generator_kind: meta
                .as_ref()
                .and_then(|m| m.generator.as_ref())
                .map(|g| g.kind.clone()),
            gen_model_id: meta
                .as_ref()
                .and_then(|m| m.generator.as_ref())
                .map(|g| g.gen_model_id.clone()),
            lora_id: meta
                .as_ref()
                .and_then(|m| m.lora.as_ref())
                .map(|l| l.id.clone()),
            upscaler_id: meta
                .as_ref()
                .and_then(|m| m.upscaler.as_ref())
                .map(|u| u.id.clone()),
            voice_model_id: meta
                .as_ref()
                .and_then(|m| m.voice.as_ref())
                .map(|v| v.voice_model_id.clone()),
            voice_backbone: meta
                .as_ref()
                .and_then(|m| m.voice.as_ref())
                .map(|v| v.backbone.path.clone()),
            voice_mmproj: meta
                .as_ref()
                .and_then(|m| m.voice.as_ref())
                .map(|v| v.mmproj.path.clone()),
        }))
    }

    pub async fn list(&self, state: &AppState) -> AppResult<Vec<DownloadGroupDto>> {
        let rows = state.store.list_downloads(None).await?;
        let mut groups: Vec<String> = Vec::new();
        for r in rows.iter().rev() {
            if !groups.contains(&r.group_id) {
                groups.push(r.group_id.clone());
            }
        }
        let mut out = Vec::new();
        for g in groups {
            if let Some(dto) = self.group_dto(&state.store, &g).await? {
                out.push(dto);
            }
        }
        Ok(out)
    }

    /// Registers a new group and starts it. Returns the id of the download to follow.
    ///
    /// 0.0.7 (P6): two downloads never write one file at once ([`Self::record`]): the same
    /// files asked for again follow the download that has them (going on with it when it
    /// stopped, or starting afresh in place of one that failed), and a download some of whose
    /// files another one writes is refused until that one is done.
    pub async fn start(
        self: &Arc<Self>,
        app: &AppHandle,
        meta: GroupMeta,
        files: Vec<(FileSpec, PathBuf)>,
    ) -> AppResult<String> {
        let state = app.state::<AppState>();
        let models_dir = crate::hub::models_dir(app).await;
        let disk = Disk::system(&models_dir);
        let _starting = self.starting.lock().await;
        let recorded = self
            .record_locked(&state.store, &disk, &meta, &files)
            .await?;
        let group = match recorded {
            Recorded::Join(group) => return Ok(group),
            Recorded::New(group) | Recorded::Resume(group) => group,
            Recorded::Replaced { new, old } => {
                if let Some(old) = old {
                    self.emit(app, *old);
                }
                new
            }
        };
        self.spawn_group(app.clone(), group.clone());
        Ok(group)
    }

    /// [`Self::record_on`] a disk the system says nothing about ([`Disk::unread`]), so no
    /// test depends on the room its computer has.
    #[cfg(test)]
    async fn record(
        &self,
        store: &store::Store,
        meta: &GroupMeta,
        files: &[(FileSpec, PathBuf)],
    ) -> AppResult<Recorded> {
        self.record_on(store, &Disk::unread(), meta, files).await
    }

    /// [`Self::record_locked`] holding `starting`, as [`Self::start`] does.
    #[cfg(test)]
    async fn record_on(
        &self,
        store: &store::Store,
        disk: &Disk<'_>,
        meta: &GroupMeta,
        files: &[(FileSpec, PathBuf)],
    ) -> AppResult<Recorded> {
        let _starting = self.starting.lock().await;
        self.record_locked(store, disk, meta, files).await
    }

    /// The group [`Self::record`] gives: a new one, or the one it joins, resumes or replaces.
    #[cfg(test)]
    pub(crate) async fn record_group(
        &self,
        store: &store::Store,
        meta: &GroupMeta,
        files: &[(FileSpec, PathBuf)],
    ) -> AppResult<String> {
        Ok(match self.record(store, meta, files).await? {
            Recorded::New(group) | Recorded::Join(group) | Recorded::Resume(group) => group,
            Recorded::Replaced { new, .. } => new,
        })
    }

    /// 0.0.7 (P6): checks a new download against the downloads not finished yet
    /// ([`plan_start`]) and records what it decided. The caller holds `starting`, so two
    /// starts at once (a double click, the image file asked for twice) cannot both find
    /// nothing and then write one file, and a resume or cancel cannot come in between.
    /// 0.3.0 (F5): a download that would start, go on or start afresh is first checked for
    /// room on `disk` ([`Self::check_room_for`]), whatever it downloads; refused, nothing is
    /// recorded or changed.
    async fn record_locked(
        &self,
        store: &store::Store,
        disk: &Disk<'_>,
        meta: &GroupMeta,
        files: &[(FileSpec, PathBuf)],
    ) -> AppResult<Recorded> {
        let dests: Vec<String> = files
            .iter()
            .map(|(_, dest)| dest.display().to_string())
            .collect();
        let rows = store.list_downloads(None).await?;
        let mut metas: HashMap<String, Option<GroupMeta>> = HashMap::new();
        let mut cancelling: Vec<String> = Vec::new();
        for r in rows.iter().filter(|r| dests.contains(&r.dest_path)) {
            if !metas.contains_key(&r.group_id) {
                let saved = store
                    .get_setting(&meta_key(&r.group_id))
                    .await
                    .ok()
                    .flatten();
                metas.insert(r.group_id.clone(), saved);
                if is_cancelling(store, &r.group_id).await {
                    cancelling.push(r.group_id.clone());
                }
            }
        }
        let plan = plan_start(
            meta,
            &dests,
            &rows,
            |g| metas.get(g).cloned().flatten(),
            |g| self.is_running(g),
            |g| cancelling.iter().any(|c| c == g),
        );
        match plan {
            Start::New => {
                self.check_room_for(store, disk, &rows, files_to_fetch(files))
                    .await?;
                Ok(Recorded::New(insert_group(store, meta, files).await?))
            }
            Start::Join(group) => Ok(Recorded::Join(group)),
            Start::Resume(group) => {
                let left = group_to_fetch(store, &rows, &group).await;
                self.check_room_for(store, disk, &rows, left).await?;
                requeue(store, &group).await?;
                Ok(Recorded::Resume(group))
            }
            Start::Replace(group) => {
                self.check_room_for(store, disk, &rows, files_to_fetch(files))
                    .await?;
                let old = self.group_dto(store, &group).await?.map(|mut d| {
                    d.status = status_name(DownloadStatus::Cancelled).into();
                    Box::new(d)
                });
                let written = forget_group(store, &group, &dests).await?;
                let new = insert_group(store, meta, files).await?;
                if !written.is_empty() {
                    store.set_setting(&written_key(&new), &written).await?;
                }
                Ok(Recorded::Replaced { new, old })
            }
            Start::Busy { running } => Err(busy_error(Fetching::of(meta), running)),
            Start::Cancelling => Err(cancelling_error(Fetching::of(meta))),
        }
    }

    /// 0.3.0 (F5): refuses a download that still fetches `mine` when it will not fit on
    /// `disk` ([`check_room`]) beside the downloads that are going: those whose task runs,
    /// from every download row `rows`. A paused or failed download counts for nothing until it
    /// is resumed (it may never be), and is checked itself then. The download asked about is
    /// never among them: it is new, or it has stopped. The caller holds `starting`.
    async fn check_room_for(
        &self,
        store: &store::Store,
        disk: &Disk<'_>,
        rows: &[store::Download],
        mine: Vec<ToFetch>,
    ) -> AppResult<()> {
        let mut groups: Vec<&str> = Vec::new();
        for r in rows {
            if !groups.contains(&r.group_id.as_str()) && self.is_running(&r.group_id) {
                groups.push(&r.group_id);
            }
        }
        let mut going = Vec::new();
        for group in groups {
            going.extend(group_to_fetch(store, rows, group).await);
        }
        check_room(disk, &mine, &going)
    }

    /// Resumes every group that was running or queued when the app last stopped. 0.0.7
    /// (P6): not one the user paused, or one that failed ([`resumes_at_start`]).
    pub async fn resume_interrupted(self: &Arc<Self>, app: &AppHandle) {
        let state = app.state::<AppState>();
        let Ok(rows) = state.store.list_downloads(None).await else {
            return;
        };
        let mut groups: Vec<(String, Vec<DownloadStatus>)> = Vec::new();
        for r in rows {
            match groups.iter_mut().find(|(g, _)| *g == r.group_id) {
                Some((_, statuses)) => statuses.push(r.status),
                None => groups.push((r.group_id, vec![r.status])),
            }
        }
        for (g, statuses) in groups {
            let cancelling = is_cancelling(&state.store, &g).await;
            match at_start(&statuses, cancelling) {
                AtStart::Resume => {
                    tracing::info!(group = %g, "resuming an interrupted download");
                    self.spawn_group(app.clone(), g);
                }
                AtStart::FinishCancel => {
                    tracing::info!(group = %g, "finishing a cancel the app stopped during");
                    if let Err(e) = self.cancel(app, &g).await {
                        tracing::warn!(group = %g, "could not finish the cancel: {e}");
                    }
                }
                AtStart::Leave => {}
            }
        }
    }

    fn spawn_group(self: &Arc<Self>, app: AppHandle, group: String) {
        let token = CancellationToken::new();
        let ended = CancellationToken::new();
        let id = NEXT_TASK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        {
            let Ok(mut running) = self.running.lock() else {
                return;
            };
            if running.contains_key(&group) {
                return;
            }
            running.insert(
                group.clone(),
                Running {
                    token: token.clone(),
                    paused: false,
                    ended: ended.clone(),
                    id,
                },
            );
        }
        let me = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            // P6b round 2: however the task ends, a panic included, it leaves `running` and
            // `ended` fires (when `end` is dropped, after the group's look was sent).
            let mut end = TaskEnd::new(Arc::clone(&me), group.clone(), id, ended);
            let result = me.run_group(&app, &group, &token).await;
            let paused = end.finish();
            if let Err(e) = result {
                tracing::warn!(group = %group, "download group stopped: {e}");
            }
            if paused {
                tracing::info!(group = %group, "download paused");
            }
            // P6b round 2: always shown: paused, failed or done, or "cancelling" when Cancel
            // did not finish in time (Cancel shows "cancelled" once the files are gone).
            let state = app.state::<AppState>();
            if let Ok(Some(dto)) = me.group_dto(&state.store, &group).await {
                me.emit(&app, dto);
            }
            drop(end);
        });
    }

    async fn run_group(
        &self,
        app: &AppHandle,
        group: &str,
        token: &CancellationToken,
    ) -> AppResult<()> {
        let state = app.state::<AppState>();
        let meta: GroupMeta = state
            .store
            .get_setting(&meta_key(group))
            .await?
            .ok_or_else(|| AppError::internal("download group without metadata"))?;
        let catalog = crate::hub::current_catalog(app).await;
        let reason = if meta.generator.is_some() || meta.lora.is_some() || meta.upscaler.is_some() {
            net::Reason::StudioOnThisComputer
        } else if meta.voice.is_some() {
            net::Reason::Voice
        } else if meta.file_only {
            if models::dictate::dictate_catalog(&catalog)
                .entries
                .iter()
                .any(|e| e.repo == meta.repo)
            {
                net::Reason::SpeechModel
            } else {
                net::Reason::StudioOnThisComputer
            }
        } else {
            net::Reason::ModelSearchAndDownload
        };
        let client = crate::hub::hf_client_for(app, reason).await?;
        let rows = state.store.list_downloads(Some(group.to_string())).await?;
        for row in rows {
            if file_done(&row, file_whole(Path::new(&row.dest_path), row.size_bytes)) {
                continue;
            }
            let spec = row_spec(&meta, &row);
            let dest = PathBuf::from(&row.dest_path);
            state
                .store
                .update_download(
                    row.id,
                    DownloadPatch {
                        status: Some(DownloadStatus::Downloading),
                        error: Some(None),
                        bytes_done: Some(resumable_bytes(&dest, &spec)),
                        ..Default::default()
                    },
                )
                .await?;
            let progress = {
                let app = app.clone();
                let group = group.to_string();
                let file = row.file.clone();
                let row_id = row.id;
                move |p: Progress| self.on_progress(&app, &group, &file, row_id, p)
            };
            match download_file_checked(&client, &spec, &dest, token, &progress).await {
                Ok(downloaded) => {
                    // 0.0.7 (P6b review C1): a file this group wrote itself, the only kind
                    // Cancel may delete; remembered before the row says it is finished.
                    if downloaded.fetched {
                        note_written(&state.store, group, &row.dest_path).await?;
                    }
                    // Verified; the group becomes "done" once the model is registered.
                    state
                        .store
                        .update_download(
                            row.id,
                            DownloadPatch {
                                status: Some(DownloadStatus::Verifying),
                                bytes_done: Some(row.size_bytes),
                                ..Default::default()
                            },
                        )
                        .await?;
                }
                Err(models::download::DownloadError::Cancelled) => {
                    let paused = self
                        .running
                        .lock()
                        .ok()
                        .is_some_and(|r| r.get(group).is_some_and(|r| r.paused));
                    let status = if paused {
                        DownloadStatus::Paused
                    } else {
                        DownloadStatus::Cancelled
                    };
                    let done = resumable_bytes(&dest, &spec);
                    state
                        .store
                        .update_download(
                            row.id,
                            DownloadPatch {
                                status: Some(status),
                                bytes_done: Some(done),
                                ..Default::default()
                            },
                        )
                        .await?;
                    return Ok(());
                }
                Err(e) => {
                    let err = download_error_for(&e, Fetching::of(&meta));
                    tracing::warn!(file = %row.file, code = %err.code, "download failed");
                    state
                        .store
                        .update_download(
                            row.id,
                            DownloadPatch {
                                status: Some(DownloadStatus::Failed),
                                error: Some(Some(serde_json::to_string(&err).unwrap_or_default())),
                                ..Default::default()
                            },
                        )
                        .await?;
                    return Err(err);
                }
            }
        }
        // 0.0.7 (P6b review m1): paused or cancelled meanwhile (a check that just ended): the
        // model is not added. Paused, it is added on Resume; cancelled, Cancel deletes it.
        if token.is_cancelled() {
            return Ok(());
        }
        let added = if let Some(model) = meta.image_file_for.as_deref() {
            self.attach_image_file(app, group, &meta, model).await
        } else if let Some(model) = meta.speedup_file_for.as_deref() {
            self.attach_speedup_file(app, group, &meta, model).await
        } else if meta.file_only {
            Ok(())
        } else {
            self.register_model(app, group, &meta).await
        };
        if let Err(e) = added {
            // 0.0.7 (P6): the group says why it stopped instead of staying "downloading"
            // (and starting again at every start of the app). Its files stay: Resume tries
            // this step again without downloading them. 0.1.0 Studio: a picture or video
            // model whose diffusion file is another model says so in its own words; its files
            // are gone, so Resume would download them again. 0.2.0: so does a LoRA's file that
            // is not a LoRA.
            // 0.3.0: so does a voice model Voice can't run.
            // And an upscaler's file that is not one.
            let err = if refused_for_good(&meta, &e) {
                e
            } else {
                last_step_error(&meta, &e)
            };
            mark_failed(&state.store, group, &err).await?;
            return Err(err);
        }
        for row in state.store.list_downloads(Some(group.to_string())).await? {
            state
                .store
                .update_download(
                    row.id,
                    DownloadPatch {
                        status: Some(DownloadStatus::Completed),
                        ..Default::default()
                    },
                )
                .await?;
        }
        // Its files belong to the model now: no Cancel will look for them.
        let _ = state.store.delete_setting(&written_key(group)).await;
        if meta.file_only {
            crate::library::file_downloaded(app, &catalog, &meta.repo).await;
        }
        Ok(())
    }

    fn on_progress(
        &self,
        app: &AppHandle,
        group: &str,
        file: &str,
        row_id: store::DownloadId,
        p: Progress,
    ) {
        let now = Instant::now();
        let (emit, persist) = {
            let Ok(mut all) = self.live.lock() else {
                return;
            };
            all.entry(group.to_string()).or_default().note(file, p, now)
        };
        if !(emit || persist) {
            return;
        }
        let n = match p {
            Progress::Bytes(n) | Progress::Checking(n) => n,
        };
        let app = app.clone();
        let group = group.to_string();
        tauri::async_runtime::spawn(async move {
            let state = app.state::<AppState>();
            if persist {
                let _ = state
                    .store
                    .update_download(
                        row_id,
                        DownloadPatch {
                            bytes_done: Some(n),
                            ..Default::default()
                        },
                    )
                    .await;
            }
            if emit
                && let Some(dl) = app.try_state::<Arc<DownloadManager>>()
                && let Ok(Some(dto)) = dl.group_dto(&state.store, &group).await
            {
                dl.emit(&app, dto);
            }
        });
    }

    /// Adds the finished model to the installed list; a picture or video model joins Studio's
    /// instead ([`register_gen_model`]), (0.2.0) a LoRA Studio's LoRAs ([`register_lora`]), and
    /// (0.3.0) a voice model Voice's ([`register_voice_model`]), which the main window is told
    /// (`voice-models-changed`).
    async fn register_model(
        &self,
        app: &AppHandle,
        group: &str,
        meta: &GroupMeta,
    ) -> AppResult<()> {
        let state = app.state::<AppState>();
        if meta.voice.is_some() {
            let models_dir = crate::hub::models_dir(app).await;
            register_voice_model(&state.store, &models_dir, group, meta).await?;
            let _ = app.emit_to(crate::MAIN_WINDOW, crate::voice::models::MODELS_CHANGED, ());
            return Ok(());
        }
        if meta.lora.is_some() {
            let models_dir = crate::hub::models_dir(app).await;
            // A run on this computer may hold the LoRA downloaded again.
            let studio = app
                .try_state::<Arc<crate::studio::manager::StudioManager>>()
                .map(|s| s.inner().clone());
            let in_use = move |id: &str| studio.as_ref().is_some_and(|s| s.local_uses_lora(id));
            return register_lora(&state.store, &models_dir, group, meta, &in_use).await;
        }
        if meta.upscaler.is_some() {
            let models_dir = crate::hub::models_dir(app).await;
            return register_upscaler(&state.store, &models_dir, group, meta).await;
        }
        if meta.generator.is_some() {
            let models_dir = crate::hub::models_dir(app).await;
            // A run on this computer may hold the model a set-up change or *Download again*
            // replaces: the old row's files stay until it ends.
            let studio = app
                .try_state::<Arc<crate::studio::manager::StudioManager>>()
                .map(|s| s.inner().clone());
            let in_use = move |id: &str| studio.as_ref().is_some_and(|s| s.local_uses_model(id));
            return register_gen_model(&state.store, &models_dir, group, meta, &in_use).await;
        }
        let rows = state.store.list_downloads(Some(group.to_string())).await?;
        let path_of = |file: &str| {
            rows.iter()
                .find(|r| r.file == file)
                .map(|r| r.dest_path.clone())
        };
        let Some(first) = meta.model_files.first().and_then(|f| path_of(f)) else {
            return Err(AppError::internal("finished download has no model file"));
        };
        let projector = meta.projector.as_deref().and_then(path_of);
        let size: u64 = meta
            .model_files
            .iter()
            .filter_map(|f| rows.iter().find(|r| &r.file == f))
            .map(|r| r.size_bytes)
            .sum();
        let sha = rows
            .iter()
            .find(|r| r.dest_path == first)
            .map(|r| r.sha256.clone())
            .filter(|s| !s.is_empty());
        // 0.0.7 (P2 review M1): what was published for the image file downloaded with it.
        let projector_sha256 = meta
            .projector
            .as_deref()
            .and_then(|file| rows.iter().find(|r| r.file == file))
            .map(|r| r.sha256.clone())
            .filter(|s| !s.is_empty());
        crate::hub::register_installed(
            &state,
            Path::new(&first),
            Some(meta.repo.clone()),
            size,
            sha,
            projector.clone(),
            ModelSource::Download,
            crate::hub::SavedFacts {
                projector_sha256,
                ..saved_facts(meta)
            },
        )
        .await?;
        // 0.0.7 (P6b review m4): an image file this download wrote itself is one Delete may
        // remove with the model; one it found in place is not.
        if let Some(image) = projector
            && written_by(&state.store, group).await.contains(&image)
        {
            crate::hub::note_downloaded_image(&state.store, &first, Path::new(&image)).await?;
        }
        tracing::info!(repo = %meta.repo, label = %meta.label, "download finished");
        Ok(())
    }

    /// 0.0.7 (P2): records a finished image file on the installed model it was downloaded
    /// for (`GroupMeta::image_file_for`).
    async fn attach_image_file(
        &self,
        app: &AppHandle,
        group: &str,
        meta: &GroupMeta,
        model: &str,
    ) -> AppResult<()> {
        let state = app.state::<AppState>();
        let rows = state.store.list_downloads(Some(group.to_string())).await?;
        let Some(row) = meta
            .projector
            .as_deref()
            .and_then(|file| rows.iter().find(|r| r.file == file))
        else {
            return Err(AppError::internal("finished download has no image file"));
        };
        let image = PathBuf::from(&row.dest_path);
        // Checked against what the repository published (0.0.7 P2 review M1).
        let sha256 = (!row.sha256.is_empty()).then(|| row.sha256.clone());
        crate::hub::image_file::attach(&state.store, model, &image, sha256).await?;
        // 0.0.7 (P6b review m4): written by this download, so Delete may remove it.
        let dest = image.display().to_string();
        if written_by(&state.store, group).await.contains(&dest) {
            crate::hub::note_downloaded_image(&state.store, model, &image).await?;
        }
        tracing::info!(repo = %meta.repo, "image file downloaded");
        Ok(())
    }

    /// [0.6.0 D1.4b] Records a finished `mtp-*.gguf` speed-up file on the installed model it
    /// was downloaded for (`GroupMeta::speedup_file_for`) and reloads the model cleanly if it
    /// is currently loaded with Faster replies on.
    async fn attach_speedup_file(
        &self,
        app: &AppHandle,
        group: &str,
        meta: &GroupMeta,
        model: &str,
    ) -> AppResult<()> {
        let state = app.state::<AppState>();
        let rows = state.store.list_downloads(Some(group.to_string())).await?;
        let Some(row) = meta
            .projector
            .as_deref()
            .and_then(|file| rows.iter().find(|r| r.file == file))
        else {
            return Err(AppError::internal("finished download has no speed-up file"));
        };
        let speedup = PathBuf::from(&row.dest_path);
        let sha256 = (!row.sha256.is_empty()).then(|| row.sha256.clone());
        crate::hub::speedup_file::attach(&state.store, model, &speedup, sha256).await?;
        crate::models_cmd::reload_after_speedup_download(app.clone(), model.to_owned());
        tracing::info!(repo = %meta.repo, "speed-up file downloaded");
        Ok(())
    }

    pub fn pause(&self, group: &str) {
        if let Ok(mut r) = self.running.lock()
            && let Some(running) = r.get_mut(group)
        {
            running.paused = true;
            running.token.cancel();
        }
    }

    /// Goes on with a stopped group. 0.0.7 (P6): a file that finished stays as it is and is
    /// never downloaded again ([`status_on_resume`]). It holds `starting` (P6b review m3) until
    /// the task is in `running` (P6b round 2, as [`Self::start`] does), so a start or a Cancel
    /// that comes next sees it running.
    pub async fn resume(self: &Arc<Self>, app: &AppHandle, group: &str) -> AppResult<()> {
        let state = app.state::<AppState>();
        let models_dir = crate::hub::models_dir(app).await;
        let disk = Disk::system(&models_dir);
        let _starting = self.starting.lock().await;
        self.ready_to_resume_locked(&state.store, &disk, group)
            .await?;
        self.spawn_group(app.clone(), group.to_string());
        Ok(())
    }

    /// [`Self::ready_to_resume_on`] a disk the system says nothing about ([`Disk::unread`]).
    #[cfg(test)]
    async fn ready_to_resume(&self, store: &store::Store, group: &str) -> AppResult<()> {
        self.ready_to_resume_on(store, &Disk::unread(), group).await
    }

    /// [`Self::ready_to_resume_locked`] holding `starting`.
    #[cfg(test)]
    async fn ready_to_resume_on(
        &self,
        store: &store::Store,
        disk: &Disk<'_>,
        group: &str,
    ) -> AppResult<()> {
        let _starting = self.starting.lock().await;
        self.ready_to_resume_locked(store, disk, group).await
    }

    /// Readies a stopped group to go on ([`requeue`]); the caller holds `starting`. P6b round
    /// 2: refused while the group is being cancelled, and while another download not finished
    /// yet writes one of its files (both would write one partial file). A group that runs is
    /// left as it is. 0.3.0 (F5): refused too when the bytes it still fetches will not fit on
    /// `disk` ([`Self::check_room_for`]); nothing is changed then.
    async fn ready_to_resume_locked(
        &self,
        store: &store::Store,
        disk: &Disk<'_>,
        group: &str,
    ) -> AppResult<()> {
        if self.is_running(group) {
            return Ok(());
        }
        if is_cancelling(store, group).await {
            return Err(AppError::new(
                "download_cancelling",
                "This download is being cancelled.",
                "Wait a moment, then download it again.",
                String::new(),
            ));
        }
        let rows = store.list_downloads(None).await?;
        let mine: Vec<&str> = rows
            .iter()
            .filter(|r| r.group_id == group)
            .map(|r| r.dest_path.as_str())
            .collect();
        let others: Vec<&store::Download> = rows
            .iter()
            .filter(|r| r.group_id != group && r.status != DownloadStatus::Completed)
            .filter(|r| mine.contains(&r.dest_path.as_str()))
            .collect();
        if !others.is_empty() {
            let what = store
                .get_setting::<GroupMeta>(&meta_key(group))
                .await
                .ok()
                .flatten()
                .map_or(Fetching::Model, |m| Fetching::of(&m));
            let running = others.iter().any(|r| self.is_running(&r.group_id));
            return Err(busy_error(what, running));
        }
        let left = group_to_fetch(store, &rows, group).await;
        self.check_room_for(store, disk, &rows, left).await?;
        requeue(store, group).await
    }

    /// Stops the group, deletes its partial files and forgets it. 0.0.7 (P6): the files it
    /// wrote itself go too, unless an installed model uses them
    /// ([`files_to_delete_on_cancel`]). P6b review: it waits for the group's task to end
    /// first (m1), so nothing is written, renamed or added after it looked. P6b round 2: it
    /// first saves the group's marker ([`cancelling_key`]) and tells the task to stop, holding
    /// `starting`; it waits for the task without it, so other downloads go on meanwhile (the
    /// marker keeps a start or resume of these files out); and it deletes holding it again. A
    /// group that finished before it could stop is left as it is.
    pub async fn cancel(&self, app: &AppHandle, group: &str) -> AppResult<()> {
        let state = app.state::<AppState>();
        let models_dir = crate::hub::models_dir(app).await;
        self.cancel_core(&state.store, &models_dir, group, None, CANCEL_WAIT, |dto| {
            self.emit(app, dto)
        })
        .await
    }

    /// [`Self::cancel`], with the store, the models folder, how long to wait for the task and
    /// where the group's new look goes (`emit`) given. `deleting_model`: the installed model
    /// whose Delete cancels this download of its image file.
    async fn cancel_core(
        &self,
        store: &store::Store,
        models_dir: &Path,
        group: &str,
        deleting_model: Option<&str>,
        wait: Duration,
        emit: impl Fn(DownloadGroupDto),
    ) -> AppResult<()> {
        let ended = {
            let _starting = self.starting.lock().await;
            let rows = store.list_downloads(Some(group.to_string())).await?;
            if rows.is_empty() {
                return Ok(());
            }
            if rows.iter().all(|r| r.status == DownloadStatus::Completed) {
                return self.leave_done(store, group, &emit).await;
            }
            store.set_setting(&cancelling_key(group), &true).await?;
            let task = self
                .running
                .lock()
                .ok()
                .and_then(|r| r.get(group).map(|r| (r.token.clone(), r.ended.clone())));
            if let Ok(Some(dto)) = self.group_dto(store, group).await {
                emit(dto);
            }
            task.map(|(token, ended)| {
                token.cancel();
                ended
            })
        };
        if let Some(ended) = ended
            && tokio::time::timeout(wait, ended.cancelled()).await.is_err()
        {
            return Err(stopping_error());
        }
        let _starting = self.starting.lock().await;
        let rows = store.list_downloads(Some(group.to_string())).await?;
        if rows.is_empty() {
            // Another Cancel finished it meanwhile.
            return Ok(());
        }
        if self.is_running(group) {
            return Err(stopping_error());
        }
        if rows.iter().all(|r| r.status == DownloadStatus::Completed) {
            return self.leave_done(store, group, &emit).await;
        }
        let mut dto = self.group_dto(store, group).await?;
        clean_up(store, group, models_dir, deleting_model).await?;
        if let Some(d) = dto.as_mut() {
            d.status = "cancelled".into();
            emit(d.clone());
        }
        Ok(())
    }

    /// A group Cancel finds done (it finished before it could stop) stays done.
    async fn leave_done(
        &self,
        store: &store::Store,
        group: &str,
        emit: &impl Fn(DownloadGroupDto),
    ) -> AppResult<()> {
        let _ = store.delete_setting(&cancelling_key(group)).await;
        if let Ok(Some(dto)) = self.group_dto(store, group).await {
            emit(dto);
        }
        Ok(())
    }

    /// 0.0.7 (P6b review m1): cancels the downloads of an image file or speed-up file for the
    /// installed model at `model` (Delete of that model), so none finishes after the model is
    /// gone and leaves its file behind.
    pub async fn cancel_image_files_for(&self, app: &AppHandle, model: &str) -> AppResult<()> {
        let state = app.state::<AppState>();
        let models_dir = crate::hub::models_dir(app).await;
        for g in image_file_downloads_for(&state.store, model).await? {
            self.cancel_core(
                &state.store,
                &models_dir,
                &g,
                Some(model),
                CANCEL_WAIT,
                |dto| self.emit(app, dto),
            )
            .await?;
        }
        Ok(())
    }
}

/// What Cancel says when the group's task did not end in time.
fn stopping_error() -> AppError {
    AppError::new(
        "download_stopping",
        "The download is still stopping.",
        "Wait a moment, then cancel it again.",
        String::new(),
    )
}

/// The groups still downloading an image file or speed-up file for the installed model at
/// `model` (P6b review m1: Delete cancels them first).
async fn image_file_downloads_for(store: &store::Store, model: &str) -> AppResult<Vec<String>> {
    let mut unfinished: Vec<String> = Vec::new();
    for r in store.list_downloads(None).await? {
        if r.status != DownloadStatus::Completed && !unfinished.contains(&r.group_id) {
            unfinished.push(r.group_id);
        }
    }
    let mut out = Vec::new();
    for group in unfinished {
        let meta: Option<GroupMeta> = store.get_setting(&meta_key(&group)).await.ok().flatten();
        if meta.as_ref().is_some_and(|m| {
            m.image_file_for
                .as_deref()
                .is_some_and(|p| crate::model_options::same_file(p, model))
                || m.speedup_file_for
                    .as_deref()
                    .is_some_and(|p| crate::model_options::same_file(p, model))
        }) {
            out.push(group);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
