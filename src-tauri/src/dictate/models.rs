//! The speech model (0.4.0, speaking instead of typing): what the catalog offers, getting it,
//! knowing it is on this computer, keeping its files safe from deletes, and removing it.
//!
//! - **Download.** One `DownloadManager` group with both files, each checked by its size and
//!   SHA-256, placed as a chat download is (`<models>/<owner>/<repo>/<path>`,
//!   `hub::download_destination`). The group is `file_only`: finishing it adds no chat,
//!   Studio or voice model.
//! - **On this computer.** Found from the finished download (or the files at their place, for a
//!   download list that was cleared), then recorded in one setting ([`INSTALLED_KEY`]) with each
//!   file's place, size and SHA-256. While its two files are there with their sizes, it is the
//!   model the engine runs.
//! - **Files in use.** Both recorded files count as in use for every delete in the models folder
//!   (`hub::app_model_files`), and no download is renamed over them.
//! - **Remove** stops the engine and deletes the two files (only inside the models folder), the
//!   finished download and the setting.

use std::path::{Path, PathBuf};

use models::catalog::Catalog;
use models::dictate::{DictateEntry, dictate_catalog};
use models::download::FileSpec;
use serde::{Deserialize, Serialize};
use store::DownloadStatus;

use super::dto::{DictateInstalled, DictateOffer, DictateStatus};
use super::engine::{DictateEngine, ModelFiles};
use crate::downloads::GroupMeta;
use crate::error::{AppError, AppResult};
use crate::hub::UsedFile;

/// The setting that records the speech model on this computer.
pub const INSTALLED_KEY: &str = "dictate.model";

/// The speech model on this computer, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModel {
    pub catalog_id: String,
    pub name: String,
    pub backbone: InstalledFile,
    pub mmproj: InstalledFile,
}

/// One of its two files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledFile {
    /// Where it is, whole.
    pub path: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

impl InstalledFile {
    /// Whether the file is there with its size.
    fn present(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|m| m.is_file() && m.len() == self.size)
    }
}

impl InstalledModel {
    /// The files the engine starts with.
    pub fn files(&self) -> ModelFiles {
        ModelFiles {
            key: self.catalog_id.clone(),
            backbone: PathBuf::from(&self.backbone.path),
            mmproj: PathBuf::from(&self.mmproj.path),
            bytes: self.backbone.size.saturating_add(self.mmproj.size),
        }
    }
}

/// The catalog's speech model offered (the first usable entry).
pub fn offered(catalog: &Catalog) -> Option<DictateEntry> {
    dictate_catalog(catalog).entries.into_iter().next()
}

/// The recorded model, whatever state its files are in.
pub(crate) async fn recorded(store: &store::Store) -> AppResult<Option<InstalledModel>> {
    Ok(store
        .get_setting::<InstalledModel>(INSTALLED_KEY)
        .await
        .ok()
        .flatten())
}

/// The speech model on this computer: the recorded one while both its files are there.
pub async fn installed(store: &store::Store) -> AppResult<Option<InstalledModel>> {
    Ok(recorded(store)
        .await?
        .filter(|m| m.backbone.present() && m.mmproj.present()))
}

/// Where a file of `entry` is on this computer, checked: a finished download of it whose file
/// is there with its size, else the file at its place in the models folder with its size.
fn found_part(
    downloads: &[store::Download],
    models_dir: &Path,
    entry: &DictateEntry,
    part: &models::voice::VoicePart,
) -> Option<PathBuf> {
    let sized = |p: &Path| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == part.size);
    downloads
        .iter()
        .filter(|d| {
            d.status == DownloadStatus::Completed
                && d.repo == entry.repo
                && d.file == part.path
                && d.sha256.eq_ignore_ascii_case(&part.sha256)
        })
        .map(|d| PathBuf::from(&d.dest_path))
        .find(|p| sized(p))
        .or_else(|| {
            models::download::destination(models_dir, &entry.repo, &part.path)
                .ok()
                .filter(|p| sized(p))
        })
}

/// The speech model on this computer, recording it when `entry`'s files are found and nothing
/// usable was recorded; a record whose files are gone is forgotten.
pub async fn refresh_installed(
    store: &store::Store,
    models_dir: &Path,
    entry: Option<&DictateEntry>,
) -> AppResult<Option<InstalledModel>> {
    if let Some(model) = installed(store).await? {
        return Ok(Some(model));
    }
    let found = match entry {
        Some(entry) => {
            let downloads = store.list_downloads(None).await?;
            match (
                found_part(&downloads, models_dir, entry, &entry.backbone),
                found_part(&downloads, models_dir, entry, &entry.mmproj),
            ) {
                (Some(backbone), Some(mmproj)) => Some(InstalledModel {
                    catalog_id: entry.id.clone(),
                    name: entry.name.clone(),
                    backbone: InstalledFile {
                        path: backbone.display().to_string(),
                        size: entry.backbone.size,
                        sha256: entry.backbone.sha256.to_ascii_lowercase(),
                    },
                    mmproj: InstalledFile {
                        path: mmproj.display().to_string(),
                        size: entry.mmproj.size,
                        sha256: entry.mmproj.sha256.to_ascii_lowercase(),
                    },
                }),
                _ => None,
            }
        }
        None => None,
    };
    match &found {
        Some(model) => {
            store.set_setting(INSTALLED_KEY, model).await?;
            tracing::info!(model = %model.catalog_id, "the speech model is on this computer");
        }
        None => {
            let _ = store.delete_setting(INSTALLED_KEY).await;
        }
    }
    Ok(found)
}

/// The download groups of `entry`'s files, each with whether all its files are finished.
async fn groups_of(store: &store::Store, entry: &DictateEntry) -> AppResult<Vec<(String, bool)>> {
    let mut groups: Vec<(String, bool)> = Vec::new();
    for d in store.list_downloads(None).await? {
        let mine = d.repo == entry.repo
            && [&entry.backbone, &entry.mmproj]
                .iter()
                .any(|p| p.path == d.file && p.sha256.eq_ignore_ascii_case(&d.sha256));
        if !mine || d.status == DownloadStatus::Cancelled {
            continue;
        }
        let done = d.status == DownloadStatus::Completed;
        match groups.iter_mut().find(|(g, _)| *g == d.group_id) {
            Some((_, all_done)) => *all_done &= done,
            None => groups.push((d.group_id.clone(), done)),
        }
    }
    Ok(groups)
}

/// What `dictate_status` answers.
pub async fn status(
    store: &store::Store,
    models_dir: &Path,
    catalog: &Catalog,
) -> AppResult<DictateStatus> {
    let entry = offered(catalog);
    let installed = refresh_installed(store, models_dir, entry.as_ref()).await?;
    let download_group = match (&entry, &installed) {
        (Some(entry), None) => groups_of(store, entry)
            .await?
            .into_iter()
            .find(|(_, done)| !done)
            .map(|(g, _)| g),
        _ => None,
    };
    Ok(DictateStatus {
        offer: entry.map(|e| DictateOffer {
            size_bytes: e.total_bytes(),
            licence: crate::studio::local_cmd::licence_dto(&e.licence),
            catalog_id: e.id,
            name: e.name,
            why: e.why,
            languages_note: e.languages_note,
            repo: e.repo,
        }),
        installed: installed.map(|m| DictateInstalled {
            catalog_id: m.catalog_id,
            name: m.name,
        }),
        download_group,
    })
}

/// The download of `entry` into `models_dir`: both files pinned to their size and SHA-256 at
/// its revision, placed as a chat download is, unless a file there that an installed model
/// uses (`used`) is another revision's. The group is `file_only`: it adds no model.
pub fn plan_download(
    entry: &DictateEntry,
    models_dir: &Path,
    used: &[UsedFile],
) -> AppResult<(GroupMeta, Vec<(FileSpec, PathBuf)>)> {
    let mut files = Vec::with_capacity(2);
    for part in [&entry.backbone, &entry.mmproj] {
        let dest = crate::hub::download_destination(
            models_dir,
            &entry.repo,
            &part.path,
            &entry.revision,
            Some(&part.sha256),
            used,
        )
        .map_err(crate::hub::hf_error)?;
        files.push((
            FileSpec {
                repo: entry.repo.clone(),
                commit: entry.revision.clone(),
                path: part.path.clone(),
                size: part.size,
                sha256: Some(part.sha256.clone()),
            },
            dest,
        ));
    }
    let meta = GroupMeta {
        repo: entry.repo.clone(),
        commit: entry.revision.clone(),
        label: entry.name.clone(),
        file_only: true,
        model_files: Vec::new(),
        projector: None,
        catalog_id: None,
        parameters: None,
        hub: None,
        image_file_for: None,
        speedup_file_for: None,
        image_files: None,
        speedup_files: None,
        generator: None,
        lora: None,
        voice: None,
        upscaler: None,
    };
    Ok((meta, files))
}

/// The bytes still to fetch for `files`: what is not there yet.
pub fn remaining_bytes(files: &[(FileSpec, PathBuf)]) -> u64 {
    files
        .iter()
        .map(|(spec, dest)| {
            let present =
                std::fs::metadata(dest).is_ok_and(|m| m.is_file() && m.len() == spec.size);
            if present {
                0
            } else {
                spec.size
                    .saturating_sub(models::download::resumable_bytes(dest, spec))
            }
        })
        .sum()
}

/// Both recorded files of the speech model, where they are: files no delete in the models
/// folder removes (`hub::app_model_files`).
pub async fn dictate_model_paths(store: &store::Store) -> AppResult<Vec<String>> {
    Ok(recorded(store)
        .await?
        .map(|m| vec![m.backbone.path, m.mmproj.path])
        .unwrap_or_default())
}

/// [`dictate_model_paths`] with each file's SHA-256, so no download is renamed over them.
pub async fn dictate_files_used(store: &store::Store) -> AppResult<Vec<UsedFile>> {
    Ok(recorded(store)
        .await?
        .map(|m| {
            [m.backbone, m.mmproj]
                .into_iter()
                .map(|f| UsedFile {
                    path: f.path,
                    sha256: Some(f.sha256),
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Removes the speech model: the engine stops, its two files go (only inside `models_dir`),
/// then its finished downloads and the record.
pub async fn remove(
    store: &store::Store,
    models_dir: &Path,
    catalog: &Catalog,
    engine: &DictateEngine,
) -> AppResult<()> {
    let entry = offered(catalog);
    // Recorded first, so a model found only on disk is removed too.
    let _ = refresh_installed(store, models_dir, entry.as_ref()).await?;
    engine.stop().await;
    if let Some(model) = recorded(store).await? {
        for file in [&model.backbone, &model.mmproj] {
            let path = Path::new(&file.path);
            if !crate::downloads::inside_folder(path, models_dir) {
                tracing::warn!("a speech model file outside the models folder was left");
                continue;
            }
            match tokio::fs::remove_file(path).await {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(AppError::new(
                        "dictate_remove_failed",
                        "The speech model could not be removed.",
                        "Close other apps that may use the models folder, then try again.",
                        e.to_string(),
                    ));
                }
            }
        }
    }
    if let Some(entry) = &entry {
        for (group, done) in groups_of(store, entry).await? {
            if done {
                crate::downloads::forget_finished_group(store, &group).await?;
            }
        }
    }
    let _ = store.delete_setting(INSTALLED_KEY).await;
    tracing::info!("the speech model was removed");
    Ok(())
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
