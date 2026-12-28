//! Creating a full `.zip` backup and computing the optional Studio gallery overview
//! (0.6.5 C2.5b).

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::backup::format::{
    ATTACHMENT_EXTS, BackupManifest, DB_ENTRY_NAME, FORMAT_VERSION, MANIFEST_NAME, MAX_ENTRIES,
    MAX_ENTRY_BYTES, MAX_MANIFEST_BYTES, ManifestFile, REF_EXTS, is_sha256_hex,
    is_voice_or_clip_stem, is_year_month, validate_entry_shape,
};
use crate::backup::{BACKUP_COPY_PREFIX, BackupState, digest_hex, utc_stamp};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

const OVERVIEW_TIMEOUT: Duration = Duration::from_secs(10);
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100);
/// A file from this size on is written with zip64 sizes, which a file of 4 GiB or more needs.
/// A little less, as a file can grow while it is read.
const ZIP64_FROM_BYTES: u64 = 0xF000_0000;

/// Result of `backup_overview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupOverviewDto {
    pub gallery_bytes: Option<u64>,
    pub gallery_files: u32,
}

/// Result of `backup_create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupResultDto {
    pub path: String,
    pub bytes: u64,
    pub files: u32,
    pub missing: u32,
}

/// Progress event payload for `"backup-progress"` and `"restore-progress"`.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressPayload {
    pub done: u64,
    pub total: u64,
}

/// All local paths needed to assemble a backup archive.
#[derive(Debug, Clone)]
pub struct BackupInputs {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub voice_dir: PathBuf,
    pub attachments_dir: PathBuf,
    pub gallery_dir: PathBuf,
    pub include_gallery: bool,
    pub app_version: String,
    pub target_zip: PathBuf,
}

struct PendingEntry {
    zip_name: String,
    source_path: PathBuf,
    expected_sha: Option<String>,
    size: u64,
}

/// A backup the reader would refuse ([`crate::backup::format::validate_archive`]) must not be
/// reported as saved.
fn too_many_files_error(detail: String) -> AppError {
    AppError::new(
        "backup_too_many_files",
        "There are too many files for one backup.",
        "Save the backup without Studio pictures and videos.",
        detail,
    )
}

/// As [`too_many_files_error`]: the reader refuses a database over its size for one file, and a
/// backup without it holds no chats.
fn chats_too_large_error(detail: String) -> AppError {
    AppError::new(
        "backup_chats_too_large",
        "Your chats are too large for one backup.",
        "Delete chats you no longer need, then try again.",
        detail,
    )
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(digest_hex(&hasher.finalize()))
}

/// Verifies `candidate` is a regular non-symlink file whose canonical path stays inside
/// `canonical_root`.
fn regular_inside(candidate: &Path, canonical_root: &Path) -> Option<(PathBuf, u64)> {
    let meta = std::fs::symlink_metadata(candidate).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let real = dunce::canonicalize(candidate).ok()?;
    if !real.starts_with(canonical_root) {
        return None;
    }
    Some((real, meta.len()))
}

/// Walks `gallery_dir`, collecting regular non-symlink files while skipping `.partial/` and
/// `set-aside-*` folders and any hidden segment other than `.thumbs`.
fn walk_gallery(root: &Path, deadline: Option<Instant>) -> Result<Vec<(String, PathBuf, u64)>, ()> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let canonical_root = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut out = Vec::new();
    let mut stack: Vec<(PathBuf, Vec<String>)> = vec![(root.to_path_buf(), Vec::new())];

    while let Some((dir, parts)) = stack.pop() {
        if deadline.is_some_and(|d| Instant::now() > d) {
            return Err(());
        }
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if parts.is_empty() && (name == ".partial" || name.starts_with("set-aside-")) {
                continue;
            }
            if name.starts_with('.') && name != ".thumbs" {
                continue;
            }
            let mut next_parts = parts.clone();
            next_parts.push(name);
            if next_parts.len() > 8 {
                continue;
            }
            let p = entry.path();
            if ft.is_dir() {
                stack.push((p, next_parts));
            } else if ft.is_file()
                && let Some((real, size)) = regular_inside(&p, &canonical_root)
            {
                let rel = next_parts.join("/");
                out.push((rel, real, size));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// Computes the size and file count of `gallery_dir` up to `timeout`.
pub fn measure_gallery(gallery_dir: &Path, timeout: Duration) -> BackupOverviewDto {
    let deadline = Instant::now() + timeout;
    match walk_gallery(gallery_dir, Some(deadline)) {
        Ok(files) => {
            let total_bytes: u64 = files.iter().map(|(_, _, sz)| *sz).sum();
            let count = u32::try_from(files.len()).unwrap_or(u32::MAX);
            BackupOverviewDto {
                gallery_bytes: Some(total_bytes),
                gallery_files: count,
            }
        }
        Err(()) => BackupOverviewDto {
            gallery_bytes: None,
            gallery_files: 0,
        },
    }
}

/// Builds a full backup archive at `inputs.target_zip` atomically via `<target>.partial-<pid>`.
/// Copies `inputs.db_path` directly (for offline/test callers). Live Tauri commands should use
/// [`create_backup_from_copy`] with a snapshot taken through [`store::Store::copy_to`].
#[cfg_attr(not(test), allow(dead_code))]
pub fn create_backup(
    inputs: &BackupInputs,
    on_progress: impl FnMut(u64, u64),
) -> AppResult<BackupResultDto> {
    let backups_dir = inputs.data_dir.join("backups");
    std::fs::create_dir_all(&backups_dir).map_err(|e| AppError::internal(e.to_string()))?;
    let temp_db = backups_dir.join(format!(
        "{BACKUP_COPY_PREFIX}{}-{}.db",
        utc_stamp(),
        std::process::id()
    ));
    let copy_info = store::copy::copy_database(&inputs.db_path, &temp_db)
        .map_err(|e| AppError::internal(format!("could not copy database for backup: {e}")))?;
    create_backup_from_copy(inputs, temp_db, copy_info, on_progress)
}

/// Builds a full backup archive from an already-taken database snapshot at `temp_db` (which this
/// function always removes before returning).
pub fn create_backup_from_copy(
    inputs: &BackupInputs,
    temp_db: PathBuf,
    copy_info: store::copy::CopyInfo,
    on_progress: impl FnMut(u64, u64),
) -> AppResult<BackupResultDto> {
    write_backup(inputs, temp_db, copy_info, MAX_ENTRY_BYTES, on_progress)
}

/// [`create_backup_from_copy`] with files of at most `max_file` bytes, which is what the reader
/// takes: a larger one would make it refuse the whole backup, so it is left out and counted.
fn write_backup(
    inputs: &BackupInputs,
    temp_db: PathBuf,
    copy_info: store::copy::CopyInfo,
    max_file: u64,
    mut on_progress: impl FnMut(u64, u64),
) -> AppResult<BackupResultDto> {
    let regular_inside =
        |file: &Path, root: &Path| regular_inside(file, root).filter(|(_, size)| *size <= max_file);
    let partial_zip = {
        let mut os = inputs.target_zip.as_os_str().to_os_string();
        os.push(format!(".partial-{}", std::process::id()));
        PathBuf::from(os)
    };

    let result = (|| -> AppResult<BackupResultDto> {
        let snapshot = store::copy::finalize_backup_snapshot(copy_info, &temp_db).map_err(|e| {
            AppError::internal(format!("could not prepare database for backup: {e}"))
        })?;
        let db_size = std::fs::metadata(&temp_db)
            .map_err(|e| AppError::internal(e.to_string()))?
            .len();
        if db_size > max_file {
            return Err(chats_too_large_error(format!("db_bytes={db_size}")));
        }

        let mut planned: Vec<PendingEntry> = Vec::new();
        let mut seen_lower: HashSet<String> = HashSet::new();
        let mut missing: u32 = 0;

        seen_lower.insert(DB_ENTRY_NAME.to_owned());
        planned.push(PendingEntry {
            zip_name: DB_ENTRY_NAME.to_owned(),
            source_path: temp_db.clone(),
            expected_sha: None,
            size: db_size,
        });

        // Voices and finished clips inside Voice folder.
        let canon_voice = dunce::canonicalize(&inputs.voice_dir).ok();
        for voice_id in &snapshot.voice_ids {
            if !is_voice_or_clip_stem(voice_id) {
                missing = missing.saturating_add(1);
                continue;
            }
            let Some(ref root) = canon_voice else {
                missing = missing.saturating_add(1);
                continue;
            };
            let cand = inputs
                .voice_dir
                .join("voices")
                .join(voice_id)
                .join("reference.wav");
            let zip_name = format!("voice/voices/{voice_id}/reference.wav");
            if let Some((real, size)) = regular_inside(&cand, root)
                && seen_lower.insert(zip_name.to_ascii_lowercase())
            {
                planned.push(PendingEntry {
                    zip_name,
                    source_path: real,
                    expected_sha: None,
                    size,
                });
            } else {
                missing = missing.saturating_add(1);
            }
        }

        for rel_clip in &snapshot.done_clip_files {
            let normalized = rel_clip.replace('\\', "/");
            let parts: Vec<&str> = normalized.split('/').collect();
            let valid_rel = match parts.as_slice() {
                ["clips", ym, file] => {
                    is_year_month(ym)
                        && file.strip_suffix(".wav").is_some_and(is_voice_or_clip_stem)
                }
                _ => false,
            };
            if !valid_rel {
                missing = missing.saturating_add(1);
                continue;
            }
            let Some(ref root) = canon_voice else {
                missing = missing.saturating_add(1);
                continue;
            };
            let cand = inputs
                .voice_dir
                .join(parts[0])
                .join(parts[1])
                .join(parts[2]);
            let zip_name = format!("voice/{}/{}/{}", parts[0], parts[1], parts[2]);
            if !seen_lower.insert(zip_name.to_ascii_lowercase()) {
                continue;
            }
            if let Some((real, size)) = regular_inside(&cand, root) {
                planned.push(PendingEntry {
                    zip_name,
                    source_path: real,
                    expected_sha: None,
                    size,
                });
            } else {
                seen_lower.remove(&zip_name.to_ascii_lowercase());
                missing = missing.saturating_add(1);
            }
        }

        // Attached files directly inside `attachments_dir`, named `<sha256>.<ext>` and
        // verified to hash to their name.
        let canon_att = dunce::canonicalize(&inputs.attachments_dir).ok();
        let mut seen_att_rows: HashSet<String> = HashSet::new();
        for att in &snapshot.attachments {
            let p = Path::new(&att.bytes_path);
            let Some(file_name) = p.file_name().and_then(|n| n.to_str()) else {
                missing = missing.saturating_add(1);
                continue;
            };
            let Some((stem, ext)) = file_name.rsplit_once('.') else {
                missing = missing.saturating_add(1);
                continue;
            };
            if !is_sha256_hex(stem) || stem != att.sha256 || !ATTACHMENT_EXTS.contains(&ext) {
                missing = missing.saturating_add(1);
                continue;
            }
            let zip_name = format!("attachments/{file_name}");
            if !seen_att_rows.insert(zip_name.to_ascii_lowercase()) {
                // Multiple rows pointing to the same attachment file: include once.
                continue;
            }
            let Some(ref root) = canon_att else {
                missing = missing.saturating_add(1);
                continue;
            };
            let Some((real, size)) = regular_inside(p, root) else {
                missing = missing.saturating_add(1);
                continue;
            };
            // Must live directly inside `attachments_dir`.
            if real.parent() != Some(root.as_path()) {
                missing = missing.saturating_add(1);
                continue;
            }
            // Pre-hash so corrupt attachments never invalidate the archive's hash-as-name rule.
            match sha256_file(&real) {
                Ok(h) if h == stem => {
                    if seen_lower.insert(zip_name.to_ascii_lowercase()) {
                        planned.push(PendingEntry {
                            zip_name,
                            source_path: real,
                            expected_sha: Some(h),
                            size,
                        });
                    }
                }
                _ => {
                    missing = missing.saturating_add(1);
                }
            }
        }

        // Optional Studio gallery.
        if inputs.include_gallery
            && let Ok(gfiles) = walk_gallery(&inputs.gallery_dir, None)
        {
            // Only a `refs/` name must match its file's hash; those are checked below.
            let any_sha = "0".repeat(64);
            for (rel, real, size) in gfiles {
                if size > max_file {
                    missing = missing.saturating_add(1);
                    continue;
                }
                let zip_name = format!("gallery/{rel}");
                if let Some(ref_file) = rel.strip_prefix("refs/") {
                    let Some((stem, ext)) = ref_file.rsplit_once('.') else {
                        missing = missing.saturating_add(1);
                        continue;
                    };
                    if !is_sha256_hex(stem) || !REF_EXTS.contains(&ext) {
                        missing = missing.saturating_add(1);
                        continue;
                    }
                    match sha256_file(&real) {
                        Ok(h) if h == stem => {
                            if seen_lower.insert(zip_name.to_ascii_lowercase()) {
                                planned.push(PendingEntry {
                                    zip_name,
                                    source_path: real,
                                    expected_sha: Some(h),
                                    size,
                                });
                            }
                        }
                        _ => {
                            missing = missing.saturating_add(1);
                        }
                    }
                    continue;
                }
                // One name the reader refuses (Finder's "Icon\r", a ':') would make it refuse
                // the whole backup.
                if validate_entry_shape(&zip_name, &any_sha, true).is_err() {
                    missing = missing.saturating_add(1);
                    continue;
                }
                if seen_lower.insert(zip_name.to_ascii_lowercase()) {
                    planned.push(PendingEntry {
                        zip_name,
                        source_path: real,
                        expected_sha: None,
                        size,
                    });
                }
            }
        }

        // The manifest is an entry too.
        if planned.len() >= MAX_ENTRIES {
            return Err(too_many_files_error(format!("files={}", planned.len())));
        }

        let total_bytes: u64 = planned.iter().map(|e| e.size).sum();
        let mut done_bytes: u64 = 0;
        let mut last_emit = Instant::now() - PROGRESS_MIN_INTERVAL;
        on_progress(0, total_bytes);

        let f = std::fs::File::create(&partial_zip)
            .map_err(|e| AppError::internal(format!("could not create backup file: {e}")))?;
        let mut writer = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let mut manifest_files: Vec<ManifestFile> = Vec::with_capacity(planned.len());
        let mut buf = [0u8; 64 * 1024];

        for item in &planned {
            writer
                .start_file(
                    &item.zip_name,
                    opts.large_file(item.size >= ZIP64_FROM_BYTES),
                )
                .map_err(|e| AppError::internal(format!("zip write error: {e}")))?;
            let mut src = std::fs::File::open(&item.source_path)
                .map_err(|e| AppError::internal(format!("could not read file for backup: {e}")))?;
            let mut hasher = Sha256::new();
            let mut written: u64 = 0;
            loop {
                let n = src
                    .read(&mut buf)
                    .map_err(|e| AppError::internal(e.to_string()))?;
                if n == 0 {
                    break;
                }
                writer
                    .write_all(&buf[..n])
                    .map_err(|e| AppError::internal(e.to_string()))?;
                hasher.update(&buf[..n]);
                written = written.saturating_add(n as u64);
                if written > max_file {
                    return Err(AppError::internal(
                        "a file grew too large while the backup was being written",
                    ));
                }
                done_bytes = done_bytes.saturating_add(n as u64);
                let now = Instant::now();
                if now.duration_since(last_emit) >= PROGRESS_MIN_INTERVAL {
                    last_emit = now;
                    on_progress(done_bytes.min(total_bytes), total_bytes);
                }
            }
            let actual_sha = digest_hex(&hasher.finalize());
            if let Some(ref exp) = item.expected_sha
                && &actual_sha != exp
            {
                return Err(AppError::internal(
                    "a file changed while the backup was being written",
                ));
            }
            manifest_files.push(ManifestFile {
                name: item.zip_name.clone(),
                size: written,
                sha256: actual_sha,
            });
        }

        let manifest = BackupManifest {
            format: FORMAT_VERSION,
            app_version: inputs.app_version.clone(),
            schema: snapshot.schema,
            created_at: jiff::Timestamp::now().to_string(),
            chats: snapshot.chats,
            voices: snapshot.voices,
            includes_gallery: inputs.include_gallery,
            gallery_root: inputs
                .include_gallery
                .then(|| inputs.gallery_dir.display().to_string()),
            files: manifest_files,
        };
        let manifest_json =
            serde_json::to_vec(&manifest).map_err(|e| AppError::internal(e.to_string()))?;
        if manifest_json.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(too_many_files_error(format!(
                "manifest_bytes={}",
                manifest_json.len()
            )));
        }
        writer
            .start_file(MANIFEST_NAME, opts)
            .map_err(|e| AppError::internal(e.to_string()))?;
        writer
            .write_all(&manifest_json)
            .map_err(|e| AppError::internal(e.to_string()))?;

        let bw = writer
            .finish()
            .map_err(|e| AppError::internal(e.to_string()))?;
        let file = bw
            .into_inner()
            .map_err(|e| AppError::internal(e.to_string()))?;
        file.sync_all()
            .map_err(|e| AppError::internal(e.to_string()))?;
        drop(file);

        std::fs::rename(&partial_zip, &inputs.target_zip)
            .map_err(|e| AppError::internal(format!("could not finish backup file: {e}")))?;

        on_progress(total_bytes, total_bytes);
        let zip_bytes = std::fs::metadata(&inputs.target_zip)
            .map(|m| m.len())
            .unwrap_or(0);
        let files = u32::try_from(manifest.files.len()).unwrap_or(u32::MAX);
        Ok(BackupResultDto {
            path: inputs.target_zip.display().to_string(),
            bytes: zip_bytes,
            files,
            missing,
        })
    })();

    let _ = std::fs::remove_file(&temp_db);
    if result.is_err() {
        let _ = std::fs::remove_file(&partial_zip);
    }
    result
}

/// Measures the Studio gallery size (giving up after 10 seconds).
#[tauri::command]
pub async fn backup_overview(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> AppResult<BackupOverviewDto> {
    crate::commands::only_main_window(window.label())?;
    let gallery_dir = app
        .try_state::<Arc<crate::studio::manager::StudioManager>>()
        .map(|s| s.gallery().root().to_path_buf());
    let Some(dir) = gallery_dir else {
        return Ok(BackupOverviewDto {
            gallery_bytes: Some(0),
            gallery_files: 0,
        });
    };
    tokio::task::spawn_blocking(move || measure_gallery(&dir, OVERVIEW_TIMEOUT))
        .await
        .map_err(|e| AppError::internal(e.to_string()))
}

/// Opens a native save dialog and writes a full backup `.zip`.
#[tauri::command]
pub async fn backup_create(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    backup_state: State<'_, BackupState>,
    include_gallery: bool,
) -> AppResult<Option<BackupResultDto>> {
    crate::commands::only_main_window(window.label())?;
    let _guard = backup_state.try_lock()?;

    let today = jiff::Timestamp::now().to_zoned(jiff::tz::TimeZone::system());
    let default_name = format!(
        "harnessUI backup {:04}-{:02}-{:02}.zip",
        today.year(),
        today.month(),
        today.day(),
    );

    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Save backup")
        .set_file_name(default_name)
        .add_filter("Backup archive", &["zip"])
        .save_file(move |p| {
            let _ = tx.send(p);
        });
    let Some(chosen) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let chosen_path = chosen
        .into_path()
        .map_err(|e| AppError::internal(e.to_string()))?;

    let data_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let voice_prefs = crate::voice::prefs::load(&state.store).await;
    let voice_dir = crate::voice::prefs::voice_folder(&app, &voice_prefs);
    let attachments_dir = crate::attachments::store_dir(&app)?;
    let gallery_dir = app
        .try_state::<Arc<crate::studio::manager::StudioManager>>()
        .map(|s| s.gallery().root().to_path_buf())
        .unwrap_or_else(|| data_dir.join("studio"));

    let mut forbidden = vec![data_dir.clone(), voice_dir.clone()];
    if include_gallery {
        forbidden.push(gallery_dir.clone());
    }
    let target_zip =
        crate::artifacts::export_target(&chosen_path.to_string_lossy(), "zip", &forbidden)
            .map_err(AppError::bad_request)?;

    let backups_dir = data_dir.join("backups");
    std::fs::create_dir_all(&backups_dir).map_err(|e| AppError::internal(e.to_string()))?;
    let temp_db = backups_dir.join(format!(
        "{BACKUP_COPY_PREFIX}{}-{}.db",
        utc_stamp(),
        std::process::id()
    ));
    let copy_info = state
        .store
        .copy_to(&temp_db)
        .await
        .map_err(|e| AppError::internal(format!("could not copy database for backup: {e}")))?;

    let inputs = BackupInputs {
        db_path: data_dir.join(crate::DATABASE_FILE),
        data_dir,
        voice_dir,
        attachments_dir,
        gallery_dir,
        include_gallery,
        app_version: app.package_info().version.to_string(),
        target_zip,
    };
    let app_handle = app.clone();
    let res = tokio::task::spawn_blocking(move || {
        create_backup_from_copy(&inputs, temp_db, copy_info, |done, total| {
            let _ = app_handle.emit_to(
                crate::MAIN_WINDOW,
                "backup-progress",
                ProgressPayload { done, total },
            );
        })
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))??;
    Ok(Some(res))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::format::inspect_backup;
    use tempfile::TempDir;

    fn sha(b: &[u8]) -> String {
        digest_hex(&Sha256::digest(b))
    }

    async fn setup_env(dir: &Path) -> BackupInputs {
        let data_dir = dir.join("data");
        let voice_dir = dir.join("voice");
        let attachments_dir = data_dir.join("attachments");
        let gallery_dir = dir.join("studio");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(voice_dir.join("voices/v1")).unwrap();
        std::fs::create_dir_all(voice_dir.join("clips/2026-12")).unwrap();
        std::fs::create_dir_all(&attachments_dir).unwrap();
        std::fs::create_dir_all(gallery_dir.join("2026-12")).unwrap();
        std::fs::create_dir_all(gallery_dir.join("refs")).unwrap();
        std::fs::create_dir_all(gallery_dir.join(".partial")).unwrap();
        std::fs::create_dir_all(gallery_dir.join("set-aside-20261216-000000")).unwrap();
        std::fs::create_dir_all(data_dir.join("checkpoints/1")).unwrap();
        std::fs::write(data_dir.join("checkpoints/1/turn.json"), b"{}").unwrap();

        let db_path = data_dir.join("app.db");
        let st = store::Store::open(&db_path).await.unwrap();
        let chat_id = st
            .create_chat(store::NewChat {
                title: "Backup chat".into(),
                model_ref: None,
                system_prompt: None,
            })
            .await
            .unwrap();
        st.insert_message(store::NewMessage {
            chat_id,
            parent_id: None,
            role: store::Role::User,
            content: serde_json::json!([{"type":"text","text":"hello"}]),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: "hello".into(),
        })
        .await
        .unwrap();

        // Voice + done clip + working clip
        std::fs::write(voice_dir.join("voices/v1/reference.wav"), b"RIFFvoice").unwrap();
        std::fs::write(voice_dir.join("clips/2026-12/clip-done.wav"), b"RIFFdone").unwrap();
        std::fs::write(voice_dir.join("clips/2026-12/clip-work.wav"), b"RIFFwork").unwrap();
        st.insert_voice(store::VoiceRow {
            id: "v1".into(),
            name: "Mira".into(),
            language: None,
            transcript: None,
            kind: "reference".into(),
            reference_sha256: sha(b"RIFFvoice"),
            seconds: 3.0,
            sources_json: "[]".into(),
            consent_version: 1,
            consent_text: "ok".into(),
            consent_at: "2026-12-16T00:00:00.000Z".into(),
            created_at: "2026-12-16T00:00:00.000Z".into(),
        })
        .await
        .unwrap();
        st.insert_voice_clip(store::VoiceClipRow {
            id: "c1".into(),
            model_id: None,
            model_name: "M".into(),
            voice_label: "Mira".into(),
            voice_ids_json: "[]".into(),
            seed: 1,
            rate: 24000,
            seconds: 1.0,
            state: store::ClipState::Done,
            pieces_done: 1,
            pieces_total: 1,
            error_json: None,
            notes_json: "[]".into(),
            file: Some("clips/2026-12/clip-done.wav".into()),
            created_at: "2026-12-16T00:00:00.000Z".into(),
            text: "hi".into(),
        })
        .await
        .unwrap();
        st.insert_voice_clip(store::VoiceClipRow {
            id: "c2".into(),
            model_id: None,
            model_name: "M".into(),
            voice_label: "Mira".into(),
            voice_ids_json: "[]".into(),
            seed: 1,
            rate: 24000,
            seconds: 0.0,
            state: store::ClipState::Working,
            pieces_done: 0,
            pieces_total: 1,
            error_json: None,
            notes_json: "[]".into(),
            file: Some("clips/2026-12/clip-work.wav".into()),
            created_at: "2026-12-16T00:00:01.000Z".into(),
            text: "working".into(),
        })
        .await
        .unwrap();

        // Good attachment + corrupt attachment whose bytes don't match hash
        let att_bytes = b"good-png-content";
        let att_sha = sha(att_bytes);
        let att_path = attachments_dir.join(format!("{att_sha}.png"));
        std::fs::write(&att_path, att_bytes).unwrap();
        st.insert_attachment(store::NewAttachment {
            chat_id,
            sha256: att_sha,
            mime: "image/png".into(),
            file_name: "pic.png".into(),
            size_bytes: att_bytes.len() as u64,
            bytes_path: att_path.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();

        let bad_sha = "b".repeat(64);
        let bad_path = attachments_dir.join(format!("{bad_sha}.png"));
        std::fs::write(&bad_path, b"corrupted").unwrap();
        st.insert_attachment(store::NewAttachment {
            chat_id,
            sha256: bad_sha,
            mime: "image/png".into(),
            file_name: "corrupt.png".into(),
            size_bytes: 9,
            bytes_path: bad_path.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();

        // Library folder & doc (index rows must be stripped from backup DB)
        let lib_id = st.create_library("Notes".into()).await.unwrap();
        let folder = st
            .add_library_folder(lib_id, "/tmp/notes".into())
            .await
            .unwrap();
        let (doc_id, _) = st
            .upsert_library_doc(
                folder.id,
                "a.txt".into(),
                store::LibraryDocKind::Txt,
                10,
                1000,
                false,
            )
            .await
            .unwrap();
        st.replace_library_chunks(
            doc_id,
            vec![store::NewLibraryChunk {
                ordinal: 0,
                page: None,
                text: "SECRET_INDEX_TEXT".into(),
                vector: vec![0u8; 4],
            }],
            10,
            1000,
        )
        .await
        .unwrap();

        // Gallery files
        let ref_bytes = b"ref-picture";
        let ref_sha = sha(ref_bytes);
        std::fs::write(gallery_dir.join("2026-12/pic.png"), b"generated-pic").unwrap();
        std::fs::write(gallery_dir.join(format!("refs/{ref_sha}.png")), ref_bytes).unwrap();
        std::fs::write(gallery_dir.join(".partial/tmp.png"), b"ignore").unwrap();
        std::fs::write(
            gallery_dir.join("set-aside-20261216-000000/old.png"),
            b"ignore",
        )
        .unwrap();

        drop(st);
        BackupInputs {
            data_dir,
            db_path,
            voice_dir,
            attachments_dir,
            gallery_dir,
            include_gallery: false,
            app_version: "0.6.5".into(),
            target_zip: dir.join("out.zip"),
        }
    }

    #[tokio::test]
    async fn backup_holds_manifest_db_voices_done_clips_attachments_and_reads_back_with_inspect() {
        let dir = TempDir::new().unwrap();
        let mut inputs = setup_env(dir.path()).await;

        // Without gallery
        let res = create_backup(&inputs, |_, _| {}).expect("create backup");
        assert_eq!(res.missing, 1, "corrupt attachment counted as missing");
        let info = inspect_backup(&inputs.target_zip).expect("inspect backup");
        assert_eq!(info.chats, 1);
        assert_eq!(info.voices, 1);
        assert!(!info.includes_gallery);

        // Check zip contents: no working clip, no gallery, no checkpoints, no library index text
        let raw_zip = std::fs::read(&inputs.target_zip).unwrap();
        assert!(!raw_zip.windows(17).any(|w| w == b"SECRET_INDEX_TEXT"));
        let mut z = zip::ZipArchive::new(std::fs::File::open(&inputs.target_zip).unwrap()).unwrap();
        let names: Vec<String> = (0..z.len())
            .map(|i| z.by_index_raw(i).unwrap().name().unwrap().into_owned())
            .collect();
        assert!(names.contains(&"manifest.json".to_string()));
        assert!(names.contains(&"app.db".to_string()));
        assert!(names.contains(&"voice/voices/v1/reference.wav".to_string()));
        assert!(names.contains(&"voice/clips/2026-12/clip-done.wav".to_string()));
        assert!(!names.iter().any(|n| n.contains("clip-work")));
        assert!(!names.iter().any(|n| n.starts_with("gallery/")));
        assert!(!names.iter().any(|n| n.contains("checkpoints")));

        // With gallery
        inputs.include_gallery = true;
        inputs.target_zip = dir.path().join("out-gallery.zip");
        create_backup(&inputs, |_, _| {}).expect("create backup with gallery");
        let info2 = inspect_backup(&inputs.target_zip).expect("inspect with gallery");
        assert!(info2.includes_gallery);
        let mut z2 =
            zip::ZipArchive::new(std::fs::File::open(&inputs.target_zip).unwrap()).unwrap();
        let names2: Vec<String> = (0..z2.len())
            .map(|i| z2.by_index_raw(i).unwrap().name().unwrap().into_owned())
            .collect();
        assert!(names2.contains(&"gallery/2026-12/pic.png".to_string()));
        assert!(names2.iter().any(|n| n.starts_with("gallery/refs/")));
        assert!(!names2.iter().any(|n| n.contains(".partial")));
        assert!(!names2.iter().any(|n| n.contains("set-aside")));

        // Failed backup leaves no target or partial file
        let mut bad = inputs.clone();
        bad.db_path = dir.path().join("does-not-exist.db");
        bad.target_zip = dir.path().join("failed.zip");
        assert!(create_backup(&bad, |_, _| {}).is_err());
        assert!(!bad.target_zip.exists());
    }

    /// Each file takes about 170 bytes of the manifest, so this one is over the 1 MiB the
    /// reader once allowed.
    #[tokio::test]
    async fn a_backup_of_many_files_can_be_read_back() {
        let dir = TempDir::new().unwrap();
        let mut inputs = setup_env(dir.path()).await;
        inputs.include_gallery = true;
        for n in 0..7_000 {
            std::fs::write(
                inputs
                    .gallery_dir
                    .join(format!("2026-12/{n:06}-{}.png", "x".repeat(50))),
                b"p",
            )
            .unwrap();
        }
        let made = create_backup(&inputs, |_, _| {}).expect("create backup");
        assert!(made.files > 7_000);
        let mut z = zip::ZipArchive::new(std::fs::File::open(&inputs.target_zip).unwrap()).unwrap();
        assert!(z.by_name(MANIFEST_NAME).unwrap().size() > 1024 * 1024);
        inspect_backup(&inputs.target_zip).expect("inspect backup");
    }

    /// The reader refuses a whole backup for one file over its limit (here a small one).
    #[tokio::test]
    async fn a_file_too_large_for_the_reader_is_left_out_and_counted() {
        const LIMIT: u64 = 4 * 1024 * 1024;
        let dir = TempDir::new().unwrap();
        let mut inputs = setup_env(dir.path()).await;
        inputs.include_gallery = true;
        let temp_db = dir.path().join("copy.db");
        let write = |limit, on_progress: &mut dyn FnMut(u64, u64)| {
            let copied = store::copy::copy_database(&inputs.db_path, &temp_db).unwrap();
            write_backup(&inputs, temp_db.clone(), copied, limit, on_progress)
        };
        let before = write(LIMIT, &mut |_, _| {}).expect("create backup");

        let sized = |path: PathBuf, size| {
            let file = std::fs::File::create(path).unwrap();
            file.set_len(size).unwrap();
        };
        let video = inputs.gallery_dir.join("2026-12/long.mp4");
        sized(video.clone(), LIMIT + 1);
        sized(inputs.gallery_dir.join("2026-12/fits.mp4"), LIMIT);
        sized(
            inputs.voice_dir.join("clips/2026-12/clip-done.wav"),
            LIMIT + 1,
        );
        let made = write(LIMIT, &mut |_, _| {}).expect("create backup");
        assert_eq!(made.missing, before.missing + 2);
        assert_eq!(made.files, before.files, "one more, the clip less");
        inspect_backup(&inputs.target_zip).expect("inspect backup");

        // One that grows past it once the files were counted: no backup is reported as saved.
        std::fs::remove_file(&inputs.target_zip).unwrap();
        sized(video.clone(), LIMIT);
        write(LIMIT, &mut |done, _| {
            if done == 0 {
                sized(video.clone(), LIMIT + 1);
            }
        })
        .unwrap_err();
        assert!(!inputs.target_zip.exists());

        // The chats themselves are never left out.
        let err = write(1024, &mut |_, _| {}).unwrap_err();
        assert_eq!(err.code, "backup_chats_too_large");
        assert!(!inputs.target_zip.exists());
        assert!(!temp_db.exists());
    }

    /// Names Windows does not allow at all, so there is nothing to test there.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_gallery_file_the_reader_refuses_is_left_out_and_counted() {
        let dir = TempDir::new().unwrap();
        let mut inputs = setup_env(dir.path()).await;
        inputs.include_gallery = true;
        let before = create_backup(&inputs, |_, _| {}).expect("create backup");
        for name in ["Icon\r", "a:b.png", "a\\b.png", "con.png"] {
            std::fs::write(inputs.gallery_dir.join(name), b"p").unwrap();
        }
        let made = create_backup(&inputs, |_, _| {}).expect("create backup");
        assert_eq!(made.files, before.files);
        assert_eq!(made.missing, before.missing + 4);
        inspect_backup(&inputs.target_zip).expect("inspect backup");
    }

    #[test]
    fn backup_create_is_for_the_main_window_only() {
        assert!(include_str!("../../capabilities/main.json").contains("\"allow-backup-create\""));
        assert!(include_str!("../../capabilities/main.json").contains("\"allow-backup-overview\""));
        for fn_sig in [
            "pub async fn backup_overview(",
            "pub async fn backup_create(",
        ] {
            let body = include_str!("write.rs")
                .split_once(fn_sig)
                .unwrap()
                .1
                .split_once('{')
                .unwrap()
                .1;
            let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
            assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
        }
    }
}
