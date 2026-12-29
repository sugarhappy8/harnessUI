//! Library embedding and reranker models (0.6.5 C1.4b): catalog offers, installed
//! settings (`library.model` / `library.reranker`), debug-only dev env overrides
//! (`APP_DEV_LIBRARY_GGUF` / `APP_DEV_LIBRARY_RERANKER_GGUF`), download planning,
//! file-in-use protection, and removal.
//!
//! Privacy: logs name models only by catalog id or `"dev"`, never full paths.

use std::path::{Path, PathBuf};

use models::catalog::Catalog;
use models::download::FileSpec;
use models::embed::{EmbedEntry, RerankerEntry, embed_catalog, reranker_catalog};
use runtime::EmbedPooling;
use serde::{Deserialize, Serialize};
use store::DownloadStatus;

use super::LibraryModel;
use crate::downloads::GroupMeta;
use crate::error::{AppError, AppResult};
use crate::hub::UsedFile;

/// Setting key for the installed embedding model.
pub const EMBED_MODEL_KEY: &str = "library.model";
/// Setting key for the installed reranker model.
pub const RERANKER_MODEL_KEY: &str = "library.reranker";

/// Debug-only environment variable overriding the embedding model with a local `.gguf` file.
pub const DEV_EMBED_ENV: &str = "APP_DEV_LIBRARY_GGUF";
/// Debug-only environment variable overriding the reranker model with a local `.gguf` file.
pub const DEV_RERANKER_ENV: &str = "APP_DEV_LIBRARY_RERANKER_GGUF";

/// Which library model slot a command refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelWhich {
    Embed,
    Rerank,
}

impl ModelWhich {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "embed" => Some(Self::Embed),
            "rerank" => Some(Self::Rerank),
            _ => None,
        }
    }
}

/// Recorded embedding model on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledEmbedModel {
    pub catalog_id: String,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub dims: u32,
    #[serde(default)]
    pub pooling: Option<String>,
    #[serde(default)]
    pub query_prefix: String,
    #[serde(default)]
    pub passage_prefix: String,
    pub max_tokens: u32,
    #[serde(default)]
    pub licence_id: String,
    /// True only for debug-only `APP_DEV_LIBRARY_GGUF` models (never persisted).
    #[serde(default, skip_serializing)]
    pub dev: bool,
}

impl InstalledEmbedModel {
    pub fn pooling_enum(&self) -> Option<EmbedPooling> {
        match self.pooling.as_deref() {
            Some("mean") => Some(EmbedPooling::Mean),
            Some("cls") => Some(EmbedPooling::Cls),
            Some("last") => Some(EmbedPooling::Last),
            _ => None,
        }
    }

    fn present_inside(&self, models_dir: &Path) -> bool {
        let path = Path::new(&self.path);
        if !self.dev && !crate::downloads::inside_folder(path, models_dir) {
            return false;
        }
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == self.size)
    }
}

/// Recorded reranker model on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledRerankerModel {
    pub catalog_id: String,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub max_tokens: u32,
    #[serde(default)]
    pub licence_id: String,
    /// True only for debug-only `APP_DEV_LIBRARY_RERANKER_GGUF` models (never persisted).
    #[serde(default, skip_serializing)]
    pub dev: bool,
}

impl InstalledRerankerModel {
    fn present_inside(&self, models_dir: &Path) -> bool {
        let path = Path::new(&self.path);
        if !self.dev && !crate::downloads::inside_folder(path, models_dir) {
            return false;
        }
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == self.size)
    }
}

/// Pure testable parser for the debug-only `APP_DEV_LIBRARY_GGUF` override.
/// Release builds (`is_debug == false`) always return `None`.
pub fn dev_embed_from(env_val: Option<&str>, is_debug: bool) -> Option<InstalledEmbedModel> {
    if !is_debug {
        return None;
    }
    let raw = env_val?.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    let is_gguf = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
    if !is_gguf {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file_name = path.file_name()?.to_string_lossy().into_owned();
    Some(InstalledEmbedModel {
        catalog_id: format!("dev:{file_name}"),
        name: file_name,
        path: path.display().to_string(),
        size: meta.len(),
        sha256: String::new(),
        dims: 0, // Learned from first embedding answer.
        pooling: None,
        query_prefix: String::new(),
        passage_prefix: String::new(),
        max_tokens: 512,
        licence_id: String::new(),
        dev: true,
    })
}

/// Pure testable parser for the debug-only `APP_DEV_LIBRARY_RERANKER_GGUF` override.
pub fn dev_reranker_from(env_val: Option<&str>, is_debug: bool) -> Option<InstalledRerankerModel> {
    if !is_debug {
        return None;
    }
    let raw = env_val?.trim();
    if raw.is_empty() {
        return None;
    }
    let path = Path::new(raw);
    let is_gguf = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gguf"));
    if !is_gguf {
        return None;
    }
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file_name = path.file_name()?.to_string_lossy().into_owned();
    Some(InstalledRerankerModel {
        catalog_id: format!("dev:{file_name}"),
        name: file_name,
        path: path.display().to_string(),
        size: meta.len(),
        sha256: String::new(),
        max_tokens: 512,
        licence_id: String::new(),
        dev: true,
    })
}

fn active_dev_embed() -> Option<InstalledEmbedModel> {
    #[cfg(debug_assertions)]
    {
        let val = std::env::var(DEV_EMBED_ENV).ok();
        dev_embed_from(val.as_deref(), true)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

fn active_dev_reranker() -> Option<InstalledRerankerModel> {
    #[cfg(debug_assertions)]
    {
        let val = std::env::var(DEV_RERANKER_ENV).ok();
        dev_reranker_from(val.as_deref(), true)
    }
    #[cfg(not(debug_assertions))]
    {
        None
    }
}

/// First usable embedding model offered by the catalog, if any.
pub fn offered_embed(catalog: &Catalog) -> Option<EmbedEntry> {
    embed_catalog(catalog).entries.into_iter().next()
}

/// First usable reranker model offered by the catalog, if any.
pub fn offered_reranker(catalog: &Catalog) -> Option<RerankerEntry> {
    reranker_catalog(catalog).entries.into_iter().next()
}

async fn recorded_embed(store: &store::Store) -> Option<InstalledEmbedModel> {
    store
        .get_setting::<InstalledEmbedModel>(EMBED_MODEL_KEY)
        .await
        .ok()
        .flatten()
}

async fn recorded_reranker(store: &store::Store) -> Option<InstalledRerankerModel> {
    store
        .get_setting::<InstalledRerankerModel>(RERANKER_MODEL_KEY)
        .await
        .ok()
        .flatten()
}

/// Returns the active embedding model: debug dev override first, else the recorded model if
/// its file is still present inside `models_dir` with its exact recorded size.
pub async fn installed_embed(
    store: &store::Store,
    models_dir: &Path,
) -> Option<InstalledEmbedModel> {
    if let Some(dev) = active_dev_embed() {
        return Some(dev);
    }
    recorded_embed(store)
        .await
        .filter(|m| m.present_inside(models_dir))
}

/// Returns the active reranker model: debug dev override first, else recorded if valid.
pub async fn installed_reranker(
    store: &store::Store,
    models_dir: &Path,
) -> Option<InstalledRerankerModel> {
    if let Some(dev) = active_dev_reranker() {
        return Some(dev);
    }
    recorded_reranker(store)
        .await
        .filter(|m| m.present_inside(models_dir))
}

fn find_downloaded_part(
    downloads: &[store::Download],
    models_dir: &Path,
    repo: &str,
    part: &models::voice::VoicePart,
) -> Option<PathBuf> {
    let sized = |p: &Path| {
        crate::downloads::inside_folder(p, models_dir)
            && std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == part.size)
    };
    downloads
        .iter()
        .filter(|d| {
            d.status == DownloadStatus::Completed
                && d.repo == repo
                && d.file == part.path
                && d.sha256.eq_ignore_ascii_case(&part.sha256)
        })
        .map(|d| PathBuf::from(&d.dest_path))
        .find(|p| sized(p))
        .or_else(|| {
            models::download::destination(models_dir, repo, &part.path)
                .ok()
                .filter(|p| sized(p))
        })
}

/// Checks if a finished download of `entry` is present and records it under `library.model`.
pub async fn refresh_installed_embed(
    store: &store::Store,
    models_dir: &Path,
    entry: Option<&EmbedEntry>,
) -> AppResult<Option<InstalledEmbedModel>> {
    if let Some(dev) = active_dev_embed() {
        return Ok(Some(dev));
    }
    if let Some(existing) = recorded_embed(store)
        .await
        .filter(|m| m.present_inside(models_dir))
    {
        return Ok(Some(existing));
    }
    let Some(entry) = entry else {
        return Ok(None);
    };
    let downloads = store.list_downloads(None).await?;
    let Some(path) = find_downloaded_part(&downloads, models_dir, &entry.repo, &entry.file) else {
        return Ok(None);
    };
    let model = InstalledEmbedModel {
        catalog_id: entry.id.clone(),
        name: entry.name.clone(),
        path: path.display().to_string(),
        size: entry.file.size,
        sha256: entry.file.sha256.to_ascii_lowercase(),
        dims: entry.dims,
        pooling: entry.pooling.clone(),
        query_prefix: entry.query_prefix.clone(),
        passage_prefix: entry.passage_prefix.clone(),
        max_tokens: entry.max_tokens,
        licence_id: entry.licence.id.clone(),
        dev: false,
    };
    store.set_setting(EMBED_MODEL_KEY, &model).await?;
    tracing::info!(model = %model.catalog_id, "the library embedding model is ready");
    Ok(Some(model))
}

/// Checks if a finished download of `entry` is present and records it under `library.reranker`.
pub async fn refresh_installed_reranker(
    store: &store::Store,
    models_dir: &Path,
    entry: Option<&RerankerEntry>,
) -> AppResult<Option<InstalledRerankerModel>> {
    if let Some(dev) = active_dev_reranker() {
        return Ok(Some(dev));
    }
    if let Some(existing) = recorded_reranker(store)
        .await
        .filter(|m| m.present_inside(models_dir))
    {
        return Ok(Some(existing));
    }
    let Some(entry) = entry else {
        return Ok(None);
    };
    let downloads = store.list_downloads(None).await?;
    let Some(path) = find_downloaded_part(&downloads, models_dir, &entry.repo, &entry.file) else {
        return Ok(None);
    };
    let model = InstalledRerankerModel {
        catalog_id: entry.id.clone(),
        name: entry.name.clone(),
        path: path.display().to_string(),
        size: entry.file.size,
        sha256: entry.file.sha256.to_ascii_lowercase(),
        max_tokens: entry.max_tokens,
        licence_id: entry.licence.id.clone(),
        dev: false,
    };
    store.set_setting(RERANKER_MODEL_KEY, &model).await?;
    tracing::info!(model = %model.catalog_id, "the library reranker model is ready");
    Ok(Some(model))
}

/// Records the library models that a finished download of a file of `repo` brought. Returns
/// whether it was one the library uses.
pub async fn record_downloaded(
    store: &store::Store,
    models_dir: &Path,
    catalog: &Catalog,
    repo: &str,
) -> AppResult<bool> {
    let embed = offered_embed(catalog).filter(|e| e.repo == repo);
    let reranker = offered_reranker(catalog).filter(|e| e.repo == repo);
    if embed.is_some() {
        refresh_installed_embed(store, models_dir, embed.as_ref()).await?;
    }
    if reranker.is_some() {
        refresh_installed_reranker(store, models_dir, reranker.as_ref()).await?;
    }
    Ok(embed.is_some() || reranker.is_some())
}

async fn downloading_pct(
    store: &store::Store,
    repo: &str,
    part: &models::voice::VoicePart,
) -> AppResult<Option<u8>> {
    let downloads = store.list_downloads(None).await?;
    for d in downloads {
        if d.repo == repo
            && d.file == part.path
            && d.sha256.eq_ignore_ascii_case(&part.sha256)
            && matches!(
                d.status,
                DownloadStatus::Queued
                    | DownloadStatus::Downloading
                    | DownloadStatus::Verifying
                    | DownloadStatus::Paused
            )
        {
            let pct = d
                .bytes_done
                .saturating_mul(100)
                .checked_div(d.size_bytes)
                .unwrap_or(0)
                .min(100) as u8;
            return Ok(Some(pct));
        }
    }
    Ok(None)
}

/// Computes the UI status of the embedding model.
pub async fn embed_status(
    store: &store::Store,
    models_dir: &Path,
    catalog: &Catalog,
) -> AppResult<LibraryModel> {
    let offer = offered_embed(catalog);
    if let Some(m) = refresh_installed_embed(store, models_dir, offer.as_ref()).await? {
        return Ok(LibraryModel::Ready {
            name: m.name,
            size: m.size,
            dev: m.dev,
        });
    }
    let Some(entry) = offer else {
        return Ok(LibraryModel::NotOffered);
    };
    if let Some(pct) = downloading_pct(store, &entry.repo, &entry.file).await? {
        return Ok(LibraryModel::Downloading { pct });
    }
    Ok(LibraryModel::Offered {
        name: entry.name,
        size: entry.file.size,
    })
}

/// Computes the UI status of the optional reranker model.
pub async fn reranker_status(
    store: &store::Store,
    models_dir: &Path,
    catalog: &Catalog,
) -> AppResult<LibraryModel> {
    let offer = offered_reranker(catalog);
    if let Some(m) = refresh_installed_reranker(store, models_dir, offer.as_ref()).await? {
        return Ok(LibraryModel::Ready {
            name: m.name,
            size: m.size,
            dev: m.dev,
        });
    }
    let Some(entry) = offer else {
        return Ok(LibraryModel::NotOffered);
    };
    if let Some(pct) = downloading_pct(store, &entry.repo, &entry.file).await? {
        return Ok(LibraryModel::Downloading { pct });
    }
    Ok(LibraryModel::Offered {
        name: entry.name,
        size: entry.file.size,
    })
}

/// Plans a `file_only` download group for a single library model file.
pub fn plan_single_download(
    repo: &str,
    revision: &str,
    label: &str,
    part: &models::voice::VoicePart,
    models_dir: &Path,
    used: &[UsedFile],
) -> AppResult<(GroupMeta, Vec<(FileSpec, PathBuf)>)> {
    let dest = crate::hub::download_destination(
        models_dir,
        repo,
        &part.path,
        revision,
        Some(&part.sha256),
        used,
    )
    .map_err(crate::hub::hf_error)?;
    let files = vec![(
        FileSpec {
            repo: repo.to_owned(),
            commit: revision.to_owned(),
            path: part.path.clone(),
            size: part.size,
            sha256: Some(part.sha256.clone()),
        },
        dest,
    )];
    let meta = GroupMeta {
        repo: repo.to_owned(),
        commit: revision.to_owned(),
        label: label.to_owned(),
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

/// All recorded library model file paths (embed + reranker) kept safe from model-folder deletes
/// (`hub::app_model_files`).
pub async fn library_model_paths(store: &store::Store) -> AppResult<Vec<String>> {
    let mut paths = Vec::new();
    if let Some(m) = recorded_embed(store).await {
        paths.push(m.path);
    }
    if let Some(m) = recorded_reranker(store).await {
        paths.push(m.path);
    }
    Ok(paths)
}

/// All recorded library model files with SHA-256 so downloads never overwrite them
/// (`voice::models::files_in_use`).
pub async fn library_files_used(store: &store::Store) -> AppResult<Vec<UsedFile>> {
    let mut used = Vec::new();
    if let Some(m) = recorded_embed(store).await {
        used.push(UsedFile {
            path: m.path,
            sha256: Some(m.sha256),
        });
    }
    if let Some(m) = recorded_reranker(store).await {
        used.push(UsedFile {
            path: m.path,
            sha256: Some(m.sha256),
        });
    }
    Ok(used)
}

/// Removes the installed embedding or reranker model (refusing debug dev models).
pub async fn remove_installed(
    store: &store::Store,
    models_dir: &Path,
    catalog: &Catalog,
    which: ModelWhich,
) -> AppResult<()> {
    match which {
        ModelWhich::Embed => {
            if active_dev_embed().is_some() {
                return Err(AppError::bad_request(
                    "The development test library model comes from APP_DEV_LIBRARY_GGUF and cannot be removed here.",
                ));
            }
            let offer = offered_embed(catalog);
            let _ = refresh_installed_embed(store, models_dir, offer.as_ref()).await?;
            if let Some(m) = recorded_embed(store).await {
                remove_file_if_inside(Path::new(&m.path), models_dir).await?;
            }
            if let Some(entry) = offer {
                forget_completed_groups(store, &entry.repo, &entry.file).await?;
            }
            let _ = store.delete_setting(EMBED_MODEL_KEY).await;
            tracing::info!("the library embedding model was removed");
        }
        ModelWhich::Rerank => {
            if active_dev_reranker().is_some() {
                return Err(AppError::bad_request(
                    "The development test reranker model comes from APP_DEV_LIBRARY_RERANKER_GGUF and cannot be removed here.",
                ));
            }
            let offer = offered_reranker(catalog);
            let _ = refresh_installed_reranker(store, models_dir, offer.as_ref()).await?;
            if let Some(m) = recorded_reranker(store).await {
                remove_file_if_inside(Path::new(&m.path), models_dir).await?;
            }
            if let Some(entry) = offer {
                forget_completed_groups(store, &entry.repo, &entry.file).await?;
            }
            let _ = store.delete_setting(RERANKER_MODEL_KEY).await;
            tracing::info!("the library reranker model was removed");
        }
    }
    Ok(())
}

async fn remove_file_if_inside(path: &Path, models_dir: &Path) -> AppResult<()> {
    if !crate::downloads::inside_folder(path, models_dir) {
        return Ok(());
    }
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(AppError::new(
            "library_model_remove_failed",
            "The library model could not be removed.",
            "Close other apps that may use the models folder, then try again.",
            e.to_string(),
        )),
    }
}

async fn forget_completed_groups(
    store: &store::Store,
    repo: &str,
    part: &models::voice::VoicePart,
) -> AppResult<()> {
    let mut groups = Vec::new();
    for d in store.list_downloads(None).await? {
        if d.status == DownloadStatus::Completed
            && d.repo == repo
            && d.file == part.path
            && d.sha256.eq_ignore_ascii_case(&part.sha256)
            && !groups.contains(&d.group_id)
        {
            groups.push(d.group_id);
        }
    }
    for group in groups {
        crate::downloads::forget_finished_group(store, &group).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn dev_override_only_works_in_debug_and_requires_existing_gguf() {
        let dir = TempDir::new().unwrap();
        let gguf = dir.path().join("mini-embed.gguf");
        std::fs::write(&gguf, b"GGUF_FAKE_BYTES").unwrap();
        let txt = dir.path().join("not-gguf.txt");
        std::fs::write(&txt, b"hello").unwrap();

        let gguf_s = gguf.to_string_lossy().into_owned();
        // Release builds never read the env var.
        assert!(dev_embed_from(Some(&gguf_s), false).is_none());
        assert!(dev_reranker_from(Some(&gguf_s), false).is_none());

        // Non-.gguf or missing files are ignored.
        assert!(dev_embed_from(Some(&txt.to_string_lossy()), true).is_none());
        assert!(dev_embed_from(Some("/no/such/file.gguf"), true).is_none());

        // Debug build with existing .gguf succeeds.
        let m = dev_embed_from(Some(&gguf_s), true).expect("dev embed");
        assert_eq!(m.catalog_id, "dev:mini-embed.gguf");
        assert_eq!(m.name, "mini-embed.gguf");
        assert!(m.dev);
        assert_eq!(m.max_tokens, 512);
        assert_eq!(m.pooling, None);
    }

    #[tokio::test]
    async fn corrupted_or_missing_file_counts_as_no_model() {
        let dir = TempDir::new().unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let outside = dir.path().join("outside.gguf");
        std::fs::write(&outside, b"1234").unwrap();
        let models_dir = dir.path().join("models");
        std::fs::create_dir_all(&models_dir).unwrap();

        let bad = InstalledEmbedModel {
            catalog_id: "test".into(),
            name: "Test".into(),
            path: outside.display().to_string(),
            size: 4,
            sha256: "a".repeat(64),
            dims: 384,
            pooling: Some("mean".into()),
            query_prefix: String::new(),
            passage_prefix: String::new(),
            max_tokens: 512,
            licence_id: "mit".into(),
            dev: false,
        };
        store.set_setting(EMBED_MODEL_KEY, &bad).await.unwrap();
        assert!(recorded_embed(&store).await.is_some());
        assert!(
            !bad.present_inside(&models_dir),
            "file outside models_dir must not count as installed"
        );
    }

    #[tokio::test]
    async fn a_finished_download_is_recorded_without_the_library_page() {
        let mut catalog = Catalog::bundled();
        let licence = catalog.dictation.values().next().unwrap()["licence"].clone();
        catalog.embedding = serde_json::from_value(serde_json::json!({ "e": {
            "order": 1,
            "name": "Test Embed",
            "repo": "org/test-embed-gguf",
            "revision": "a".repeat(40),
            "file": { "path": "model-q8_0.gguf", "size": 4, "sha256": "b".repeat(64) },
            "licence": licence,
            "dims": 768,
            "maxTokens": 512
        }}))
        .unwrap();
        let entry = offered_embed(&catalog).expect("offered");
        let dir = TempDir::new().unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let file =
            ::models::download::destination(dir.path(), &entry.repo, &entry.file.path).unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"GGUF").unwrap();

        // Another file finished: nothing of the library's.
        let ours = record_downloaded(&store, dir.path(), &catalog, "org/other").await;
        assert!(!ours.unwrap());
        assert!(recorded_embed(&store).await.is_none());
        let ours = record_downloaded(&store, dir.path(), &catalog, &entry.repo).await;
        assert!(ours.unwrap());
        assert_eq!(recorded_embed(&store).await.unwrap().catalog_id, "e");
    }
}
