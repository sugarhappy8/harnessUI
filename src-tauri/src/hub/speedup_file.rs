//! [0.5.0 / 0.6.0 D1.4b–D1.4c] MTP speed-up files (`mtp-*.gguf`) beside an installed model.
//!
//! Modelled on [`super::image_file`]:
//! - Never downloaded automatically when a model is installed (OD-35): only via
//!   [`download_speedup_file`] when a person switches *Faster replies* on.
//! - The webview passes only `model_id` (never a URL or file path); Rust resolves the offer
//!   from the model's saved repository listing (`StoredSummary.speedup`) or the catalog entry
//!   (`Entry.speedup`), validates that its local name is a plain `mtp-*.gguf` file with no path
//!   separators or `..`, and downloads it directly into the model's folder.
//! - A file that broke a load (`LoadFailure::SpeedUpFileInvalid`) is stamped in
//!   `StoredSummary.unreadable_speedups` and left out of later loads until it changes or the user
//!   chooses *Use the speed-up file again* (`forget_unreadable_speedup_file`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use models::RepoFile;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::StoredSummary;
use super::image_file::{FileStamp, is_unreadable, remember};
use crate::downloads::{DownloadManager, GroupMeta};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Refusal message returned when a requested speed-up file name fails validation (engine.md §2.9).
pub const NOT_SPEEDUP_FILE_ERROR: &str = "That file is not this model's speed-up file.";

/// An offered `mtp-*.gguf` speed-up file for an installed model (from its repository listing or
/// the catalog). Sent to the webview on `InstalledModelDto` and `ModelLoadInfo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedupOffer {
    /// Path inside the Hugging Face repository (may include a subfolder such as `MTP/mtp-...`).
    pub repo_path: String,
    /// Plain file name stored locally beside the model (`mtp-*.gguf`).
    pub file_name: String,
    pub size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// Resolved local state of a model's speed-up file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpeedupChoice {
    /// Usable `mtp-*.gguf` file on disk beside the model, if any.
    pub path: Option<String>,
    /// File size on disk in bytes (`0` when `path` is `None`).
    pub bytes: u64,
    /// True when a speed-up file exists beside the model but is remembered as unreadable.
    pub unreadable: bool,
    /// Offered downloadable speed-up file (when known from saved listing or catalog).
    pub offer: Option<SpeedupOffer>,
}

/// Extracts and validates the plain local file name (`mtp-*.gguf`) from a repository path or
/// plain file name. Returns `Err` with [`NOT_SPEEDUP_FILE_ERROR`] for any name that is not a
/// plain `mtp-*.gguf` file, contains `..`, backslashes, control characters, or empty segments.
pub fn plain_speedup_name(path: &str) -> AppResult<String> {
    if path.is_empty() || path.contains('\\') || path.chars().any(|c| c.is_control()) {
        return Err(AppError::bad_request(NOT_SPEEDUP_FILE_ERROR));
    }
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(AppError::bad_request(NOT_SPEEDUP_FILE_ERROR));
        }
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let lower = name.to_ascii_lowercase();
    if !lower.starts_with("mtp-") || !lower.ends_with(".gguf") || name.len() <= "mtp-.gguf".len() {
        return Err(AppError::bad_request(NOT_SPEEDUP_FILE_ERROR));
    }
    Ok(name.to_owned())
}

/// Validates a plain local file name strictly (no `/` or `\` separators at all, no `..`,
/// starts with `mtp-`, ends `.gguf`). Used before writing to disk.
pub fn validate_local_name(name: &str) -> AppResult<&str> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.chars().any(|c| c.is_control())
    {
        return Err(AppError::bad_request(NOT_SPEEDUP_FILE_ERROR));
    }
    let lower = name.to_ascii_lowercase();
    if !lower.starts_with("mtp-") || !lower.ends_with(".gguf") || name.len() <= "mtp-.gguf".len() {
        return Err(AppError::bad_request(NOT_SPEEDUP_FILE_ERROR));
    }
    Ok(name)
}

/// Picks the best offered speed-up file from `saved` (the model's saved repository `mtp-` list)
/// or falls back to `catalog_speedup` (`Entry.speedup`).
pub fn offer_from(
    saved: &[RepoFile],
    catalog_speedup: Option<&RepoFile>,
    model_file_name: &str,
) -> Option<SpeedupOffer> {
    let picked = pick_repo_speedup(saved, model_file_name).or(catalog_speedup)?;
    let file_name = plain_speedup_name(&picked.path).ok()?;
    if picked.size == 0 {
        return None;
    }
    Some(SpeedupOffer {
        repo_path: picked.path.clone(),
        file_name,
        size: picked.size,
        sha256: picked.sha256.clone(),
    })
}

/// Matches the model's base stem (before quant label) when multiple `mtp-` files exist,
/// otherwise chooses the smallest valid `mtp-*.gguf`.
fn pick_repo_speedup<'a>(files: &'a [RepoFile], model_file_name: &str) -> Option<&'a RepoFile> {
    let base_stem = model_base_stem(model_file_name);
    let mut valid: Vec<&RepoFile> = files
        .iter()
        .filter(|f| f.size > 0 && plain_speedup_name(&f.path).is_ok())
        .collect();
    valid.sort_by(|a, b| {
        let a_match = !base_stem.is_empty()
            && plain_speedup_name(&a.path)
                .ok()
                .is_some_and(|n| n.to_ascii_lowercase().contains(&base_stem));
        let b_match = !base_stem.is_empty()
            && plain_speedup_name(&b.path)
                .ok()
                .is_some_and(|n| n.to_ascii_lowercase().contains(&base_stem));
        b_match
            .cmp(&a_match)
            .then(a.size.cmp(&b.size))
            .then(a.path.cmp(&b.path))
    });
    valid.into_iter().next()
}

fn model_base_stem(file_name: &str) -> String {
    let name = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    let cut = models::quant_span(name)
        .map(|(s, _)| s)
        .unwrap_or_else(|| name.len().saturating_sub(5));
    name[..cut]
        .trim_end_matches(['-', '_', '.'])
        .to_ascii_lowercase()
}

/// Local destination inside the model's own folder for an offered speed-up file.
pub fn destination(model_path: &Path, offer: &SpeedupOffer) -> AppResult<PathBuf> {
    let name = validate_local_name(&offer.file_name)?;
    let dir = model_path
        .parent()
        .ok_or_else(|| AppError::bad_request(NOT_SPEEDUP_FILE_ERROR))?;
    Ok(dir.join(name))
}

/// Resolves the local speed-up file state for an installed row.
pub fn choice_of_row(
    model_path: &str,
    file_name: &str,
    stored: &StoredSummary,
    catalog_speedup: Option<&RepoFile>,
) -> SpeedupChoice {
    let offer = offer_from(&stored.speedup, catalog_speedup, file_name);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(ref downloaded) = stored.downloaded_speedup {
        candidates.push(PathBuf::from(downloaded));
    }
    if let Some(ref o) = offer
        && let Ok(dest) = destination(Path::new(model_path), o)
        && !candidates.contains(&dest)
    {
        candidates.push(dest);
    }
    let mut unreadable = false;
    for cand in candidates {
        let Some(stamp) = FileStamp::of(&cand) else {
            continue;
        };
        if is_unreadable(&stored.unreadable_speedups, &stamp) {
            unreadable = true;
            continue;
        }
        return SpeedupChoice {
            path: Some(cand.display().to_string()),
            bytes: stamp.size,
            unreadable: false,
            offer,
        };
    }
    SpeedupChoice {
        path: None,
        bytes: 0,
        unreadable,
        offer,
    }
}

async fn row_by_path(
    store: &store::Store,
    path: &str,
) -> Option<(store::ModelRecord, StoredSummary)> {
    let rec = store.model_by_path(path).await.ok().flatten()?;
    let stored = serde_json::from_value(rec.gguf_summary.clone()).unwrap_or_default();
    Some((rec, stored))
}

async fn row_by_id(
    store: &store::Store,
    model_id: i64,
) -> Option<(store::ModelRecord, StoredSummary)> {
    let rec = store
        .get_model(store::ModelId(model_id))
        .await
        .ok()
        .flatten()?;
    let stored = serde_json::from_value(rec.gguf_summary.clone()).unwrap_or_default();
    Some((rec, stored))
}

async fn save_row(
    store: &store::Store,
    rec: &store::ModelRecord,
    stored: &StoredSummary,
) -> AppResult<()> {
    store
        .upsert_model(store::ModelInput {
            path: rec.path.clone(),
            repo: rec.repo.clone(),
            file_name: rec.file_name.clone(),
            size_bytes: rec.size_bytes,
            sha256: rec.sha256.clone(),
            gguf_summary: serde_json::to_value(stored).unwrap_or_default(),
            source: rec.source,
        })
        .await?;
    Ok(())
}

/// Catalog `Entry` for an installed row, when it matches a bundled or refreshed catalog model.
pub fn catalog_entry_for<'a>(
    catalog: &'a models::catalog::Catalog,
    rec: &store::ModelRecord,
    stored: &StoredSummary,
) -> Option<&'a models::catalog::Entry> {
    if let Some(id) = stored.catalog_id.as_deref()
        && let Some(entry) = catalog.models.get(id)
    {
        return Some(entry);
    }
    catalog.models.values().find(|entry| {
        rec.repo.as_deref() == Some(entry.repo.as_str())
            && entry
                .files
                .first()
                .is_some_and(|f| f.path.rsplit('/').next() == Some(rec.file_name.as_str()))
    })
}

/// Resolves the speed-up choice for the model at `model_path`.
pub async fn choice_for(
    store: &store::Store,
    catalog: &models::catalog::Catalog,
    model_path: &str,
) -> SpeedupChoice {
    let Some((rec, stored)) = row_by_path(store, model_path).await else {
        return SpeedupChoice::default();
    };
    let cat_speedup = catalog_entry_for(catalog, &rec, &stored).and_then(|e| e.speedup.as_ref());
    choice_of_row(&rec.path, &rec.file_name, &stored, cat_speedup)
}

/// Remembers that `speedup` could not be read with the model at `model_path`, so later loads
/// fall back to n-gram speculation until the file changes or the user forgets the stamp.
pub async fn mark_unreadable(store: &store::Store, model_path: &Path, speedup: &Path) {
    let Some(mut stamp) = FileStamp::of(speedup) else {
        return;
    };
    let Some((rec, mut stored)) = row_by_path(store, &model_path.display().to_string()).await
    else {
        return;
    };
    if stored.downloaded_speedup.as_deref() == Some(stamp.path.as_str()) {
        stamp.sha256.clone_from(&stored.speedup_sha256);
    }
    if is_unreadable(&stored.unreadable_speedups, &stamp) {
        return;
    }
    stored.unreadable_speedups = remember(&stored.unreadable_speedups, stamp);
    if let Err(e) = save_row(store, &rec, &stored).await {
        tracing::warn!("could not remember unreadable speed-up file: {e}");
    }
}

/// Forgets every unreadable speed-up file stamp on the model `model_id`.
pub async fn forget_unreadable_by_id(store: &store::Store, model_id: i64) -> AppResult<bool> {
    let Some((rec, mut stored)) = row_by_id(store, model_id).await else {
        return Err(AppError::not_found("model"));
    };
    if stored.unreadable_speedups.is_empty() {
        return Ok(false);
    }
    stored.unreadable_speedups.clear();
    save_row(store, &rec, &stored).await?;
    Ok(true)
}

/// Records a finished speed-up file download on its model row and clears unreadable stamps.
pub async fn attach(
    store: &store::Store,
    model_path: &str,
    speedup: &Path,
    sha256: Option<String>,
) -> AppResult<()> {
    let Some((rec, mut stored)) = row_by_path(store, model_path).await else {
        return Ok(());
    };
    stored.downloaded_speedup = Some(speedup.display().to_string());
    stored.speedup_sha256 = sha256;
    stored.unreadable_speedups.clear();
    save_row(store, &rec, &stored).await
}

/// [0.5.0 D1.4b] Downloads the offered `mtp-*.gguf` speed-up file for `model_id` into the
/// model's own folder through `downloads.rs` (size and SHA-256 checked before renaming into
/// place). When the download finishes, if that model is currently loaded with Faster replies on,
/// the app reloads it cleanly through `before_change`.
#[tauri::command]
pub async fn download_speedup_file(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: i64,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    let (rec, stored) = row_by_id(&state.store, model_id)
        .await
        .ok_or_else(|| AppError::not_found("model"))?;
    let catalog = super::current_catalog(&app).await;
    let cat_entry = catalog_entry_for(&catalog, &rec, &stored);
    let offer = offer_from(
        &stored.speedup,
        cat_entry.and_then(|e| e.speedup.as_ref()),
        &rec.file_name,
    )
    .ok_or_else(|| AppError::bad_request(NOT_SPEEDUP_FILE_ERROR))?;
    let dest = destination(Path::new(&rec.path), &offer)?;

    // Resolve repository & pinned commit: catalog entry commit when available, else live repo.
    let (repo, commit, repo_file) = if let Some(entry) = cat_entry
        && entry
            .speedup
            .as_ref()
            .is_some_and(|s| s.path == offer.repo_path)
    {
        (
            entry.repo.clone(),
            entry.revision.clone(),
            entry.speedup.clone().unwrap(),
        )
    } else {
        let repo = rec
            .repo
            .clone()
            .ok_or_else(|| AppError::bad_request(NOT_SPEEDUP_FILE_ERROR))?;
        let client = super::hf_client(&app).await?;
        let detail = client.repo(&repo, None).await.map_err(super::hf_error)?;
        let matched = detail
            .files
            .into_iter()
            .find(|f| f.path == offer.repo_path)
            .ok_or_else(|| AppError::bad_request(NOT_SPEEDUP_FILE_ERROR))?;
        let _ = plain_speedup_name(&matched.path)?;
        (detail.id, detail.commit, matched)
    };

    let manager = app.state::<Arc<DownloadManager>>().inner().clone();
    let meta = GroupMeta {
        repo: repo.clone(),
        commit: commit.clone(),
        label: "Speed-up file".into(),
        model_files: Vec::new(),
        projector: Some(repo_file.path.clone()),
        catalog_id: None,
        hub: None,
        parameters: None,
        image_file_for: None,
        speedup_file_for: Some(rec.path.clone()),
        image_files: None,
        speedup_files: None,
        generator: None,
        file_only: false,
        lora: None,
        voice: None,
        upscaler: None,
    };
    let _group = manager
        .start(
            &app,
            meta,
            vec![(super::file_spec(&repo, &commit, &repo_file), dest)],
        )
        .await?;
    Ok(())
}

/// [0.5.0 D1.4c] Forgets the unreadable stamp for `model_id`'s speed-up file so the next load
/// tries it again.
#[tauri::command]
pub async fn forget_unreadable_speedup_file(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    model_id: i64,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    let _ = forget_unreadable_by_id(&state.store, model_id).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rf(path: &str, size: u64) -> RepoFile {
        RepoFile {
            path: path.into(),
            size,
            sha256: Some("ab".repeat(32)),
        }
    }

    #[test]
    fn the_offer_comes_from_the_saved_listing_or_the_catalog() {
        let saved = vec![rf("MTP/mtp-Qwen3.8-27B-Q4_0.gguf", 1_369_590_656)];
        let from_saved = offer_from(&saved, None, "Qwen3.8-27B-UD-Q4_K_M.gguf").expect("saved");
        assert_eq!(from_saved.repo_path, "MTP/mtp-Qwen3.8-27B-Q4_0.gguf");
        assert_eq!(from_saved.file_name, "mtp-Qwen3.8-27B-Q4_0.gguf");
        assert_eq!(from_saved.size, 1_369_590_656);

        let cat = models::catalog::Catalog::bundled();
        let cat_speedup = cat.models["qwen3.6-35b-a3b-q4km"].speedup.as_ref();
        let from_cat = offer_from(&[], cat_speedup, "Qwen3.6-35B-A3B-Q4_K_M.gguf").expect("cat");
        assert_eq!(from_cat.file_name, "mtp-Qwen3.6-35B-A3B-Q4_0.gguf");
        assert_eq!(from_cat.size, 1_060_038_720);
    }

    #[test]
    fn a_name_that_is_not_a_plain_mtp_file_is_refused() {
        for bad in [
            "",
            "model.gguf",
            "dflash-Qwen.gguf",
            "../mtp-evil.gguf",
            "MTP/../mtp-evil.gguf",
            "mtp-foo.bin",
            "mtp-.gguf",
            "sub\\mtp-win.gguf",
            "mtp-bad\n.gguf",
        ] {
            let err = plain_speedup_name(bad).expect_err(bad);
            assert_eq!(err.message, NOT_SPEEDUP_FILE_ERROR, "{bad}");
        }
        for bad_local in ["MTP/mtp-a.gguf", "..\\mtp-a.gguf", "mtp-a..gguf"] {
            assert!(validate_local_name(bad_local).is_err(), "{bad_local}");
        }
        assert_eq!(
            plain_speedup_name("MTP/mtp-Qwen3.8-27B-Q4_0.gguf").unwrap(),
            "mtp-Qwen3.8-27B-Q4_0.gguf"
        );
        assert_eq!(
            validate_local_name("mtp-Qwen3.8-27B-Q4_0.gguf").unwrap(),
            "mtp-Qwen3.8-27B-Q4_0.gguf"
        );
    }

    #[tokio::test]
    async fn forgetting_lets_the_file_be_used_again() {
        let dir = std::env::temp_dir().join(format!("speedup-file-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let model_path = dir.join("Qwen3.6-35B-A3B-Q4_K_M.gguf");
        let speedup_path = dir.join("mtp-Qwen3.6-35B-A3B-Q4_0.gguf");
        std::fs::write(&model_path, b"model").unwrap();
        std::fs::write(&speedup_path, b"mtp-bytes").unwrap();

        let store = store::Store::open_in_memory().expect("store");
        let stored = StoredSummary {
            speedup: vec![rf("mtp-Qwen3.6-35B-A3B-Q4_0.gguf", 9)],
            ..StoredSummary::default()
        };
        let id = store
            .upsert_model(store::ModelInput {
                path: model_path.display().to_string(),
                repo: Some("ggml-org/Qwen3.6-35B-A3B-GGUF".into()),
                file_name: "Qwen3.6-35B-A3B-Q4_K_M.gguf".into(),
                size_bytes: 5,
                sha256: None,
                gguf_summary: serde_json::to_value(&stored).unwrap(),
                source: store::ModelSource::Download,
            })
            .await
            .expect("insert");
        let cat = models::catalog::Catalog::bundled();

        // Initially usable.
        let c1 = choice_for(&store, &cat, &model_path.display().to_string()).await;
        assert_eq!(c1.path, Some(speedup_path.display().to_string()));
        assert!(!c1.unreadable);

        // Mark unreadable -> skipped.
        mark_unreadable(&store, &model_path, &speedup_path).await;
        let c2 = choice_for(&store, &cat, &model_path.display().to_string()).await;
        assert_eq!(c2.path, None);
        assert!(c2.unreadable);

        // Forget -> usable again.
        assert!(forget_unreadable_by_id(&store, id.0).await.expect("forget"));
        let c3 = choice_for(&store, &cat, &model_path.display().to_string()).await;
        assert_eq!(c3.path, Some(speedup_path.display().to_string()));
        assert!(!c3.unreadable);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
