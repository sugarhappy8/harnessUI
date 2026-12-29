//! Studio ESRGAN upscalers (0.7.0 C9.4i, C9.4s, C9.4b): mirrors `studio::loras` for
//! 2x and 4x ESRGAN upscalers stored in `gen_upscalers` and `<models>/@upscalers/`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use models::download::FileSpec;
use models::hf::{Gated, HfError};
use models::sd::inspect::{FileKind, inspect_local};
use models::sd::remote::RemoteError;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use super::errors;
use super::import::{ProgressSink, Report, copy_to_partial, place_partial};
use super::local_cmd::{LocalCmdDeps, app_deps_for_writing};
use super::local_models::remove_unused_files;
use super::loras::{free_name, rel_name_for_download, sanitize_lora_component};
use super::manager::StudioManager;
use super::setup_plan::{checked_disk_file, readable_file_name_with};
use crate::commands::only_main_window;
use crate::downloads::{DownloadManager, GroupMeta, files_being_written};
use crate::dto::{RunDto, UpscalerDto};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Subfolder inside the models directory where Studio keeps upscalers.
pub const UPSCALER_FOLDER: &str = "@upscalers";

/// Maximum allowed side in pixels for either the final result or the 4x intermediate (C9.4b).
pub const MAX_UPSCALE_SIDE: u32 = 8192;

/// Metadata saved on a download group for a searched upscaler (`GroupMeta::upscaler`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpscalerGroup {
    pub id: String,
    pub name: String,
    pub scale: u8,
    pub repo: String,
    pub revision: String,
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

pub fn upscaler_folder(models_dir: &Path) -> PathBuf {
    models_dir.join(UPSCALER_FOLDER)
}

fn upscaler_dto(row: &store::GenUpscaler, models_dir: &Path) -> UpscalerDto {
    let full = Path::new(&row.file);
    let path = if full.is_absolute() {
        full.to_path_buf()
    } else {
        models_dir.join(full)
    };
    UpscalerDto {
        id: row.id.clone(),
        name: row.name.clone(),
        scale: row.scale,
        size_bytes: row.size_bytes,
        missing: !path.is_file(),
    }
}

/// Lists all installed upscalers, newest first.
pub async fn list_upscalers(
    store: &store::Store,
    models_dir: &Path,
) -> AppResult<Vec<UpscalerDto>> {
    Ok(store
        .list_gen_upscalers()
        .await?
        .iter()
        .map(|row| upscaler_dto(row, models_dir))
        .collect())
}

/// Picks an upscaler for `target_scale` (2 or 4): the one named by `upscaler_id`, else the first
/// installed whose scale matches `target_scale`, else the first 4x upscaler.
pub fn pick_upscaler(
    installed: &[store::GenUpscaler],
    target_scale: u8,
    upscaler_id: Option<&str>,
) -> Option<store::GenUpscaler> {
    if let Some(id) = upscaler_id {
        return installed.iter().find(|u| u.id == id).cloned();
    }
    if let Some(exact) = installed.iter().find(|u| u.scale == target_scale) {
        return Some(exact.clone());
    }
    if target_scale == 2
        && let Some(four) = installed.iter().find(|u| u.scale == 4)
    {
        return Some(four.clone());
    }
    None
}

/// Reads an upscaler file's header off the async runtime and verifies it is a 2x or 4x ESRGAN.
pub(crate) async fn read_upscaler_scale(path: &Path) -> AppResult<u8> {
    let read_from = path.to_path_buf();
    let facts = tokio::task::spawn_blocking(move || inspect_local(&read_from))
        .await
        .map_err(|e| AppError::internal(format!("reading an upscaler's header: {e}")))?
        .map_err(|e| {
            errors::not_supported_yet(format!("The file's header could not be read: {e}"))
        })?;
    match facts.kind {
        FileKind::Upscaler { scale } if scale == 2 || scale == 4 => Ok(scale),
        _ => Err(errors::not_supported_yet(errors::NOT_A_RUNNABLE_FILE)),
    }
}

/// Validates output dimensions against `MAX_UPSCALE_SIDE` (8192 px), checking both the target
/// dimensions and (for 2x produced via a 4x network) the 4x intermediate. A 4x refused says to
/// try 2x only when that would pass with the network it would use (`net_for_2x`; `None` when no
/// upscaler makes 2x).
pub fn validate_upscale_dimensions(
    in_w: u32,
    in_h: u32,
    target_scale: u8,
    net_scale: u8,
    net_for_2x: Option<u8>,
) -> AppResult<(u32, u32)> {
    if target_scale != 2 && target_scale != 4 {
        return Err(AppError::new(
            "studio_bad_upscale",
            "Make bigger supports 2x or 4x only.",
            String::new(),
            format!("scale={target_scale}"),
        ));
    }
    let check_scale = target_scale.max(net_scale);
    let max_in = in_w.max(in_h);
    let needed = u64::from(max_in) * u64::from(check_scale);
    if needed > u64::from(MAX_UPSCALE_SIDE) {
        let can_try_2x = target_scale == 4
            && net_for_2x.is_some_and(|net| {
                u64::from(max_in) * u64::from(net.max(2)) <= u64::from(MAX_UPSCALE_SIDE)
            });
        return Err(errors::too_big_to_upscale(can_try_2x));
    }
    Ok((
        in_w * u32::from(target_scale),
        in_h * u32::from(target_scale),
    ))
}

/// Verifies the upscaler engine really produced `in_w * net_scale` × `in_h * net_scale` pixels
/// (because `sd-cli -M upscale` exits 0 with the unchanged original on failure!). If `target_scale
/// == 2` and `net_scale == 4`, halves the PNG with Lanczos3 in place.
pub fn verify_and_finalize_upscale(
    in_w: u32,
    in_h: u32,
    target_scale: u8,
    net_scale: u8,
    output_png: &Path,
) -> AppResult<(u32, u32)> {
    let (out_w, out_h) =
        image::image_dimensions(output_png).map_err(|_| errors::upscale_failed())?;
    let expected_w = in_w.saturating_mul(u32::from(net_scale));
    let expected_h = in_h.saturating_mul(u32::from(net_scale));
    if out_w != expected_w || out_h != expected_h {
        let _ = std::fs::remove_file(output_png);
        return Err(errors::upscale_failed());
    }
    if target_scale == 2 && net_scale == 4 {
        let half_w = in_w * 2;
        let half_h = in_h * 2;
        let img = image::open(output_png).map_err(|_| errors::upscale_failed())?;
        let resized = img.resize_exact(half_w, half_h, image::imageops::FilterType::Lanczos3);
        let tmp = output_png.with_extension("half.png");
        resized
            .save_with_format(&tmp, image::ImageFormat::Png)
            .map_err(|_| errors::upscale_failed())?;
        std::fs::rename(&tmp, output_png).map_err(|_| errors::upscale_failed())?;
        return Ok((half_w, half_h));
    }
    Ok((out_w, out_h))
}

/// Imports a local ESRGAN upscaler file into `<models>/@upscalers/local/` and records it in
/// `gen_upscalers`. Importing the same file again keeps one row (`local:<sha256>`) and its file,
/// put back when it is gone or damaged.
pub async fn import_upscaler_file(
    deps: &LocalCmdDeps,
    path: &Path,
    progress: &ProgressSink,
) -> AppResult<UpscalerDto> {
    if !deps.notice_accepted {
        return Err(errors::notice_needed());
    }
    let (src, size) = checked_disk_file(path)?;
    let scale = read_upscaler_scale(&src).await?;
    if deps.free_disk_bytes.is_some_and(|free| size > free) {
        return Err(errors::upscaler_disk_too_small(size));
    }
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("upscaler")
        .to_owned();
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("safetensors")
        .to_ascii_lowercase();
    let safe_stem = sanitize_lora_component(&stem);
    let dest_dir = upscaler_folder(&deps.models_dir).join("local");
    tokio::fs::create_dir_all(&dest_dir)
        .await
        .map_err(|e| AppError::internal(format!("creating upscalers folder: {e}")))?;
    let mut report = Report::new(path.display().to_string(), progress.clone());
    let copy_dir = dest_dir.clone();
    let (partial, sha256, mut report) = tokio::task::spawn_blocking(move || {
        copy_to_partial(&src, size, &copy_dir, &mut report).map(|(p, sha)| (p, sha, report))
    })
    .await
    .map_err(|e| errors::import_failed(format!("copying the file stopped: {e}")))??;
    let id = format!("local:{sha256}");

    let final_name = deps
        .store
        .get_gen_upscaler(id.clone())
        .await?
        .and_then(|row| imported_file_name(&row.file).map(str::to_owned))
        .unwrap_or_else(|| format!("{safe_stem}-{}.{ext}", &sha256[..8]));
    let final_path = dest_dir.join(&final_name);
    let sha = sha256.clone();
    tokio::task::spawn_blocking(move || {
        place_partial(&partial, &final_path, size, &sha, &mut report)
    })
    .await
    .map_err(|e| errors::import_failed(format!("placing the file stopped: {e}")))??;
    let rel_file = format!("{UPSCALER_FOLDER}/local/{final_name}");

    let row = deps
        .store
        .insert_gen_upscaler(store::NewGenUpscaler {
            id,
            name: stem,
            file: rel_file,
            scale,
            repo: None,
            revision: None,
            path: None,
            size_bytes: size,
            sha256,
            source: store::UpscalerSource::Import,
        })
        .await?;
    Ok(upscaler_dto(&row, &deps.models_dir))
}

/// The file's name when `file`, a row's, is one this computer's folder of upscalers holds
/// (`@upscalers/local/<name>`).
fn imported_file_name(file: &str) -> Option<&str> {
    let name = file
        .strip_prefix(UPSCALER_FOLDER)?
        .strip_prefix("/local/")?;
    (sanitize_lora_component(name) == name && !name.contains('/')).then_some(name)
}

/// Where the upscaler `path` of repository `repo` (row id `id`) is downloaded to:
/// `<models>/@upscalers/<owner>/<repo>/<its folders and name in the repository>`, so two files
/// of one name in different folders are two files. The same upscaler downloaded again keeps its
/// file, unless another upscaler's row has that file too (0.7.0 left the folders out); a file
/// another upscaler has, in any case (one file on Windows and macOS), is never taken.
fn download_dest(
    models_dir: &Path,
    rows: &[store::GenUpscaler],
    id: &str,
    repo: &str,
    path: &str,
) -> PathBuf {
    // Compared as text, `/` between the parts, in lowercase.
    let key = |file: &Path| file.to_string_lossy().replace('\\', "/").to_lowercase();
    let folder = upscaler_folder(models_dir);
    let taken: BTreeSet<String> = rows
        .iter()
        .filter(|row| row.id != id)
        .map(|row| key(&models_dir.join(&row.file)))
        .collect();
    let own = rows
        .iter()
        .find(|row| row.id == id)
        .map(|row| models_dir.join(&row.file))
        .filter(|file| {
            file.strip_prefix(&folder).is_ok_and(|rest| {
                rest.components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            }) && !taken.contains(&key(file))
        });
    if let Some(own) = own {
        return own;
    }
    let ext = Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("safetensors")
        .to_ascii_lowercase();
    let name = free_name(&rel_name_for_download(repo, path), |name| {
        taken.contains(&key(&folder.join(format!("{name}.{ext}"))))
    });
    folder.join(format!("{name}.{ext}"))
}

/// Removes an upscaler row and deletes its file from the models folder when unused. Refused
/// with `studio_upscaler_in_use` while a run on this computer waits for it or uses it
/// (`in_use`), its row and file left as they are.
pub async fn delete_upscaler(
    store: &store::Store,
    models_dir: &Path,
    id: &str,
    in_use: &(dyn Fn(&str) -> bool + Sync),
) -> AppResult<()> {
    if in_use(id) {
        return Err(errors::upscaler_in_use());
    }
    let Some(row) = store.get_gen_upscaler(id.to_owned()).await? else {
        return Ok(());
    };
    store.delete_gen_upscaler(id.to_owned()).await?;
    let writing = files_being_written(store, None).await?;
    let other_files: std::collections::BTreeSet<String> = store
        .list_gen_upscalers()
        .await?
        .into_iter()
        .map(|u| u.file)
        .collect();
    if !other_files.contains(&row.file) {
        let p = Path::new(&row.file);
        let abs = if p.is_absolute() {
            p.to_path_buf()
        } else {
            models_dir.join(p)
        };
        let busy = |path: &Path| writing.contains(&path.display().to_string());
        remove_unused_files(store, models_dir, &[abs], &busy).await?;
    }
    Ok(())
}

/// Prepares a pinned download group for a searched Hugging Face upscaler file (C9.4s).
pub async fn prepare_upscaler_download(
    deps: &LocalCmdDeps,
    repo: &str,
    commit: &str,
    file: &str,
) -> AppResult<(Vec<(FileSpec, PathBuf)>, GroupMeta)> {
    if !deps.notice_accepted {
        return Err(errors::notice_needed());
    }
    let hf = deps
        .hf
        .as_ref()
        .ok_or_else(|| AppError::internal("an upscaler download without Hugging Face"))?;
    let pinned = |c: &str| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit());
    let wrong_revision =
        || AppError::bad_request("The repository revision does not match this download.");
    if !pinned(commit) {
        return Err(wrong_revision());
    }
    let detail = hf
        .repo(repo, Some(commit))
        .await
        .map_err(errors::upscaler_hub_error)?;
    if detail.commit != commit {
        return Err(wrong_revision());
    }
    let listed = detail
        .files
        .iter()
        .find(|f| f.path == file)
        .ok_or_else(|| errors::upscaler_hub_error(HfError::FileNotFound))?;
    readable_file_name_with(&listed.path, errors::not_a_model_format)?;
    if detail.gated != Gated::No && !hf.has_token() {
        return Err(errors::upscaler_hub_error(HfError::NeedsToken));
    }
    let Some(sha256) = listed.sha256.clone() else {
        return Err(errors::upscaler_no_checksum());
    };
    let facts =
        deps.detect
            .read_one(hf, &detail, listed)
            .await
            .map_err(|e: RemoteError| match e {
                RemoteError::Hf(h) => errors::upscaler_hub_error(h),
                RemoteError::Index(i) => {
                    errors::not_supported_yet(format!("its header does not read: {i}"))
                }
            })?;
    let scale = match facts.kind {
        FileKind::Upscaler { scale } if scale == 2 || scale == 4 => scale,
        _ => return Err(errors::not_supported_yet(errors::NOT_A_RUNNABLE_FILE)),
    };

    let stem = Path::new(&listed.path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("upscaler")
        .to_owned();
    let id = format!("hf:{}:{}", detail.id, listed.path);
    let rows = deps.store.list_gen_upscalers().await?;
    let dest = download_dest(&deps.models_dir, &rows, &id, &detail.id, &listed.path);
    let spec = FileSpec {
        repo: detail.id.clone(),
        commit: detail.commit.clone(),
        path: listed.path.clone(),
        size: listed.size,
        sha256: Some(sha256.clone()),
    };
    let here = std::fs::metadata(&dest).is_ok_and(|m| m.is_file() && m.len() == listed.size);
    let to_fetch = if here {
        0
    } else {
        listed
            .size
            .saturating_sub(models::download::resumable_bytes(&dest, &spec))
    };
    if deps.free_disk_bytes.is_some_and(|free| to_fetch > free) {
        return Err(errors::upscaler_disk_too_small(to_fetch));
    }
    let meta = GroupMeta {
        repo: detail.id.clone(),
        commit: detail.commit.clone(),
        label: stem.clone(),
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
        upscaler: Some(UpscalerGroup {
            id,
            name: stem,
            scale,
            repo: detail.id.clone(),
            revision: detail.commit.clone(),
            path: listed.path.clone(),
            size: listed.size,
            sha256,
        }),
        voice: None,
    };
    Ok((vec![(spec, dest)], meta))
}

// ---- Tauri commands -------------------------------------------------------------------------

#[tauri::command]
pub async fn studio_upscalers(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<UpscalerDto>> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    list_upscalers(&state.store, &models_dir).await
}

#[tauri::command]
pub async fn studio_upscaler_delete(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    studio: State<'_, Arc<StudioManager>>,
    id: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    let in_use = |id: &str| studio.local_uses_upscaler(id);
    delete_upscaler(&state.store, &models_dir, &id, &in_use).await
}

#[tauri::command]
pub async fn studio_upscaler_download(
    window: tauri::WebviewWindow,
    app: AppHandle,
    studio: State<'_, Arc<StudioManager>>,
    downloads: State<'_, Arc<DownloadManager>>,
    repo: String,
    commit: String,
    file: String,
) -> AppResult<String> {
    only_main_window(window.label())?;
    let hf = crate::hub::hf_client_for(&app, net::Reason::StudioOnThisComputer).await?;
    let deps = app_deps_for_writing(&app, &studio, Some(hf)).await?;
    let (files, meta) = prepare_upscaler_download(&deps, &repo, &commit, &file).await?;
    downloads.start(&app, meta, files).await
}

#[tauri::command]
pub async fn studio_upscale(
    window: tauri::WebviewWindow,
    app: AppHandle,
    studio: State<'_, Arc<StudioManager>>,
    output_id: String,
    scale: u8,
    upscaler_id: Option<String>,
) -> AppResult<RunDto> {
    only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;
    studio
        .start_upscale(&output_id, scale, upscaler_id.as_deref(), &models_dir)
        .await
}

#[cfg(test)]
mod tests {
    use models::sd::index::FileFormat;
    use models::sd::testing::{file_of, index_of};

    use super::*;
    use crate::studio::local_cmd::tests::{COMMIT, TestRepo, gpu, hub, repo_deps};
    use crate::studio::test_support::Scratch;

    fn sample_upscaler(id: &str, scale: u8) -> store::GenUpscaler {
        store::GenUpscaler {
            id: id.into(),
            name: id.into(),
            file: format!("{UPSCALER_FOLDER}/local/{id}.safetensors"),
            scale,
            repo: None,
            revision: None,
            path: None,
            size_bytes: 100,
            sha256: "a".repeat(64),
            source: store::UpscalerSource::Import,
            added_at: 1,
        }
    }

    #[test]
    fn the_upscaler_is_picked_by_id_then_scale_then_4x() {
        let u2 = sample_upscaler("u2", 2);
        let u4 = sample_upscaler("u4", 4);
        assert_eq!(
            pick_upscaler(&[u2.clone(), u4.clone()], 4, Some("u2"))
                .unwrap()
                .id,
            "u2"
        );
        assert_eq!(
            pick_upscaler(&[u2.clone(), u4.clone()], 2, None)
                .unwrap()
                .id,
            "u2"
        );
        assert_eq!(
            pick_upscaler(std::slice::from_ref(&u4), 2, None)
                .unwrap()
                .id,
            "u4"
        );
        assert!(pick_upscaler(&[u2], 4, None).is_none());
    }

    #[test]
    fn a_result_past_8192_is_refused_before_the_run() {
        // 4096 * 4 = 16384 > 8192, but 2x (8192) would fit with a 2x upscaler -> "Try 2x."
        let err = validate_upscale_dimensions(4096, 2048, 4, 4, Some(2)).unwrap_err();
        assert_eq!(err.code, "studio_too_big_to_upscale");
        assert!(err.message.contains("Try 2x"));
        // With only a 4x one, 2x is refused too: it is not advised.
        assert!(validate_upscale_dimensions(4096, 2048, 2, 4, Some(4)).is_err());
        for net_for_2x in [Some(4), None] {
            let err = validate_upscale_dimensions(4096, 2048, 4, 4, net_for_2x).unwrap_err();
            assert!(err.message.contains("already too big"), "{net_for_2x:?}");
        }
        // 5000 * 2 = 10000 > 8192 -> "already too big"
        let err2 = validate_upscale_dimensions(5000, 5000, 2, 2, Some(2)).unwrap_err();
        assert_eq!(err2.code, "studio_too_big_to_upscale");
        assert!(err2.message.contains("already too big"));
        // 2x via 4x network on 3000px fails because 4x intermediate is 12000 > 8192.
        assert!(validate_upscale_dimensions(3000, 3000, 2, 4, Some(4)).is_err());
        // 1024 * 4 = 4096 <= 8192 passes.
        assert_eq!(
            validate_upscale_dimensions(1024, 512, 2, 4, Some(4)).unwrap(),
            (2048, 1024)
        );
    }

    #[test]
    fn two_x_from_a_four_x_network_is_halved_and_wrong_size_fails() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("out.png");
        // Write a 40x40 PNG (4x of 10x10) and ask for 2x -> halved to 20x20.
        let img = image::RgbaImage::new(40, 40);
        img.save(&p).unwrap();
        assert_eq!(
            verify_and_finalize_upscale(10, 10, 2, 4, &p).unwrap(),
            (20, 20)
        );
        assert_eq!(image::image_dimensions(&p).unwrap(), (20, 20));

        // Unchanged 10x10 output from a 4x network fails and deletes the file.
        let p2 = dir.path().join("unchanged.png");
        image::RgbaImage::new(10, 10).save(&p2).unwrap();
        let err = verify_and_finalize_upscale(10, 10, 4, 4, &p2).unwrap_err();
        assert_eq!(err.code, "studio_upscale_failed");
        assert!(!p2.exists());
    }

    /// A file whose header is a `scale`x ESRGAN's.
    fn esrgan(scale: u8) -> Vec<u8> {
        let mut tensors: Vec<(&str, &[u64])> = vec![
            ("conv_first.weight", &[64, 3, 3, 3]),
            ("body.0.rdb1.conv1.weight", &[32, 64, 3, 3]),
            ("conv_up1.weight", &[64, 64, 3, 3]),
            ("conv_hr.weight", &[64, 64, 3, 3]),
            ("conv_last.weight", &[3, 64, 3, 3]),
        ];
        if scale == 4 {
            tensors.push(("conv_up2.weight", &[64, 64, 3, 3]));
        }
        file_of(&index_of(FileFormat::Safetensors, &tensors))
    }

    async fn deps_for(repos: Vec<TestRepo>, scratch: &Scratch) -> LocalCmdDeps {
        let mut deps = repo_deps(&hub(repos).await, gpu(24, 64), scratch);
        deps.notice_accepted = true;
        deps
    }

    #[tokio::test]
    async fn adding_an_upscaler_again_puts_its_missing_or_damaged_file_back() {
        let scratch = Scratch::new();
        let deps = deps_for(Vec::new(), &scratch).await;
        let bytes = esrgan(4);
        let src = scratch.write("My ESRGAN.safetensors", &bytes);
        let quiet: ProgressSink = Arc::new(|_| {});
        let added = import_upscaler_file(&deps, &src, &quiet).await.unwrap();
        assert!(!added.missing && added.scale == 4);
        let row = |id: String| {
            let store = deps.store.clone();
            async move { store.get_gen_upscaler(id).await.unwrap().unwrap() }
        };
        let file = row(added.id.clone()).await.file;
        let path = deps.models_dir.join(&file);
        // The same file under another name keeps its place: once deleted, once damaged, once
        // whole.
        let again = scratch.write("renamed.safetensors", &bytes);
        for damage in [None, Some(b"damaged".to_vec()), Some(bytes.clone())] {
            std::fs::remove_file(&path).unwrap();
            if let Some(damaged) = damage {
                std::fs::write(&path, damaged).unwrap();
            }
            let back = import_upscaler_file(&deps, &again, &quiet).await.unwrap();
            assert_eq!((back.id.as_str(), back.missing), (added.id.as_str(), false));
            assert_eq!(row(back.id).await.file, file);
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        let here = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
        assert_eq!(here, 1, "no copy is left beside it");
        assert_eq!(deps.store.list_gen_upscalers().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn an_upscaler_that_does_not_fit_is_not_called_a_lora() {
        let scratch = Scratch::new();
        let bytes = esrgan(4);
        let repo = TestRepo::new("someone/up").serving("up.safetensors", 1_000, bytes.clone());
        let mut deps = deps_for(vec![repo], &scratch).await;
        deps.free_disk_bytes = Some(1);
        let src = scratch.write("up.safetensors", &bytes);
        let quiet: ProgressSink = Arc::new(|_| {});
        let import = import_upscaler_file(&deps, &src, &quiet).await.unwrap_err();
        let download = prepare_upscaler_download(&deps, "someone/up", COMMIT, "up.safetensors")
            .await
            .unwrap_err();
        for e in [import, download] {
            assert_eq!(e.code, "studio_disk_too_small");
            assert_eq!(
                e.message,
                "There is not enough free space for this upscaler."
            );
        }
        let wrong = import_upscaler_file(&deps, &scratch.write("up.txt", b"x"), &quiet).await;
        assert!(!wrong.unwrap_err().message.contains("LoRA"));
    }

    /// Two files of one name in different folders of a repository are two files on this
    /// computer; the same one downloaded again keeps its own.
    #[tokio::test]
    async fn upscalers_of_one_name_in_different_folders_do_not_share_a_file() {
        const REPO: &str = "someone/up";
        let scratch = Scratch::new();
        let repo = TestRepo::new(REPO)
            .serving("x2/model.safetensors", 1_000, esrgan(2))
            .serving("x4/model.safetensors", 1_000, esrgan(4));
        let deps = deps_for(vec![repo], &scratch).await;
        let dest = async |file: &str| {
            let (files, meta) = prepare_upscaler_download(&deps, REPO, COMMIT, file)
                .await
                .unwrap();
            (files[0].1.clone(), meta.upscaler.unwrap())
        };
        let folder = upscaler_folder(&deps.models_dir).join("someone").join("up");
        let (x2, group) = dest("x2/model.safetensors").await;
        assert_eq!(x2, folder.join("x2").join("model.safetensors"));
        assert_eq!(group.scale, 2);
        let (x4, _) = dest("x4/model.safetensors").await;
        assert_eq!(x4, folder.join("x4").join("model.safetensors"));

        // As 0.7.0 saved it: beside no other it stays there; with a file another upscaler has
        // too, it gets its own.
        let save = async |name: &str| {
            let shared = format!("{UPSCALER_FOLDER}/someone/up/model.safetensors");
            let row = sample_upscaler(&format!("hf:{REPO}:{name}/model.safetensors"), 2);
            deps.store
                .insert_gen_upscaler(store::NewGenUpscaler {
                    id: row.id,
                    name: "model".into(),
                    file: shared,
                    scale: 2,
                    repo: None,
                    revision: None,
                    path: None,
                    size_bytes: row.size_bytes,
                    sha256: row.sha256,
                    source: store::UpscalerSource::Search,
                })
                .await
                .unwrap();
        };
        save("x2").await;
        assert_eq!(
            dest("x2/model.safetensors").await.0,
            folder.join("model.safetensors")
        );
        assert_eq!(dest("x4/model.safetensors").await.0, x4);
        save("x4").await;
        assert_eq!(dest("x2/model.safetensors").await.0, x2);
    }

    #[test]
    fn a_file_another_upscaler_has_is_never_taken() {
        let models = Path::new("models");
        let mut other = sample_upscaler("hf:a/b:Model.safetensors", 4);
        other.file = format!("{UPSCALER_FOLDER}/a/b/Model.safetensors");
        let to = |rows: &[store::GenUpscaler]| {
            download_dest(
                models,
                rows,
                "hf:a/b:model?.safetensors",
                "a/b",
                "model?.safetensors",
            )
        };
        let folder = upscaler_folder(models).join("a/b");
        assert_eq!(to(&[]), folder.join("model.safetensors"));
        assert_eq!(to(&[other]), folder.join("model (2).safetensors"));
        // A row's path is followed only inside the upscalers' folder.
        let mut own = sample_upscaler("hf:a/b:model?.safetensors", 4);
        own.file = format!("{UPSCALER_FOLDER}/../x.safetensors");
        assert_eq!(to(&[own]), folder.join("model.safetensors"));
    }

    #[tokio::test]
    async fn removing_an_upscaler_removes_its_row_and_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let file_rel = format!("{UPSCALER_FOLDER}/local/test.safetensors");
        let abs = dir.path().join(&file_rel);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, b"esrgan").unwrap();
        store
            .insert_gen_upscaler(store::NewGenUpscaler {
                id: "local:abc".into(),
                name: "test".into(),
                file: file_rel,
                scale: 4,
                repo: None,
                revision: None,
                path: None,
                size_bytes: 6,
                sha256: "a".repeat(64),
                source: store::UpscalerSource::Import,
            })
            .await
            .unwrap();
        // Never while a run on this computer needs it.
        let e = delete_upscaler(&store, dir.path(), "local:abc", &|id| id == "local:abc")
            .await
            .unwrap_err();
        assert_eq!(e.code, "studio_upscaler_in_use");
        assert_eq!(store.list_gen_upscalers().await.unwrap().len(), 1);
        assert!(abs.exists());
        delete_upscaler(&store, dir.path(), "local:abc", &|_| false)
            .await
            .unwrap();
        assert!(store.list_gen_upscalers().await.unwrap().is_empty());
        assert!(!abs.exists());
    }
}
