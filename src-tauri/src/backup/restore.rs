//! Staging a backup restore into `<data>/restore-pending` and restarting (0.6.5 C2.5d).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::backup::format::{
    DB_ENTRY_NAME, InspectError, PlannedFile, RestorePlan, RestoreReport, validate_archive,
};
use crate::backup::write::ProgressPayload;
use crate::backup::{BackupState, CURRENT_COPY_PREFIX, digest_hex, utc_stamp};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

const DATA_DISK_HEADROOM: u64 = 256 * 1024 * 1024;
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(100);
pub const PENDING_DIR: &str = "restore-pending";
pub const PENDING_PARTIAL_PREFIX: &str = "restore-pending.partial-";
pub const PLAN_FILE: &str = "plan.json";
pub const READY_FILE: &str = "READY";
pub const APPLYING_FILE: &str = "APPLYING";

/// Inputs for staging a restore on a blocking thread.
pub struct StageInputs {
    pub archive_path: PathBuf,
    pub data_dir: PathBuf,
    pub current_db_path: PathBuf,
    pub attachments_dir: PathBuf,
    pub voice_dir: PathBuf,
    pub gallery_dir: PathBuf,
    pub gallery_dirs: Vec<PathBuf>,
    pub today_start_ms: i64,
    pub now_ms: i64,
}

fn human_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn space_error(needed: u64) -> AppError {
    AppError::new(
        "restore_space",
        format!(
            "There isn't enough free space to restore this backup. It needs {}.",
            human_bytes(needed)
        ),
        "Free up disk space, then restore again.",
        format!("needed_bytes={needed}"),
    )
}

fn broken_error(detail: impl Into<String>) -> AppError {
    AppError::new(
        "backup_broken",
        "This file is not a valid harnessUI backup or it is damaged.",
        "Choose another backup file.",
        detail.into(),
    )
}

/// Maps a validated backup entry path to its destination path under this computer's folders.
fn target_for_entry(
    name: &str,
    attachments_dir: &Path,
    voice_dir: &Path,
    gallery_dir: &Path,
) -> Option<PathBuf> {
    if let Some(rest) = name.strip_prefix("attachments/") {
        return Some(attachments_dir.join(rest));
    }
    if let Some(rest) = name.strip_prefix("voice/") {
        let mut p = voice_dir.to_path_buf();
        for seg in rest.split('/') {
            p.push(seg);
        }
        return Some(p);
    }
    if let Some(rest) = name.strip_prefix("gallery/") {
        let mut p = gallery_dir.to_path_buf();
        for seg in rest.split('/') {
            p.push(seg);
        }
        return Some(p);
    }
    None
}

/// The local day a backup was made (YYYY-MM-DD), as in its file name. The value comes from the
/// archive, so one that can't be read gives today.
fn backup_date_from_created_at(created_at: &str) -> String {
    backup_date_in(created_at, jiff::tz::TimeZone::system())
}

fn backup_date_in(created_at: &str, tz: jiff::tz::TimeZone) -> String {
    let made = created_at
        .parse::<jiff::Timestamp>()
        .unwrap_or_else(|_| jiff::Timestamp::now());
    made.to_zoned(tz).strftime("%Y-%m-%d").to_string()
}

/// Stages a verified restore into `<data_dir>/restore-pending`, writing `READY` last and
/// renaming atomically. Any error cleans up the partial directory and leaves nothing behind.
pub fn stage_restore(
    inputs: &StageInputs,
    free_bytes: &dyn Fn(&Path) -> Option<u64>,
    mut on_progress: impl FnMut(u64, u64),
) -> AppResult<RestorePlan> {
    let pending_dir = inputs.data_dir.join(PENDING_DIR);
    if pending_dir.join(APPLYING_FILE).exists() {
        return Err(AppError::new(
            "restore_busy",
            "A previous restore is still finishing. Restart harnessUI first.",
            "Quit and reopen harnessUI.",
            String::new(),
        ));
    }

    // Re-check all entry rules and refuse backups from a newer format/schema before unpacking.
    let verified =
        validate_archive(&inputs.archive_path, false).map_err(InspectError::into_app_error)?;

    // Check free space on data_dir, voice_dir, and gallery_dir disks.
    let mut total_bytes: u64 = 0;
    let mut db_bytes: u64 = 0;
    let mut voice_bytes: u64 = 0;
    let mut gallery_bytes: u64 = 0;
    for mf in &verified.manifest.files {
        total_bytes = total_bytes.saturating_add(mf.size);
        if mf.name == DB_ENTRY_NAME {
            db_bytes = mf.size;
        } else if mf.name.starts_with("voice/") {
            voice_bytes = voice_bytes.saturating_add(mf.size);
        } else if mf.name.starts_with("gallery/") {
            gallery_bytes = gallery_bytes.saturating_add(mf.size);
        }
    }
    let data_needed = total_bytes
        .saturating_add(db_bytes)
        .saturating_add(DATA_DISK_HEADROOM);
    if let Some(avail) = free_bytes(&inputs.data_dir)
        && avail < data_needed
    {
        return Err(space_error(data_needed));
    }
    if voice_bytes > 0
        && let Some(avail) = free_bytes(&inputs.voice_dir)
        && avail < voice_bytes
    {
        return Err(space_error(voice_bytes));
    }
    if gallery_bytes > 0
        && let Some(avail) = free_bytes(&inputs.gallery_dir)
        && avail < gallery_bytes
    {
        return Err(space_error(gallery_bytes));
    }

    let partial_dir = inputs.data_dir.join(format!(
        "{PENDING_PARTIAL_PREFIX}{}-{}",
        utc_stamp(),
        std::process::id()
    ));
    std::fs::create_dir_all(&partial_dir).map_err(|e| AppError::internal(e.to_string()))?;

    let stage_res = (|| -> AppResult<RestorePlan> {
        let zip_file =
            std::fs::File::open(&inputs.archive_path).map_err(|e| broken_error(e.to_string()))?;
        let mut archive = zip::ZipArchive::new(std::io::BufReader::new(zip_file))
            .map_err(|e| broken_error(e.to_string()))?;

        let mut done_bytes: u64 = 0;
        let mut last_emit = Instant::now() - PROGRESS_MIN_INTERVAL;
        on_progress(0, total_bytes);

        let mut planned_files: Vec<PlannedFile> = Vec::new();
        let mut buf = [0u8; 64 * 1024];

        for mf in &verified.manifest.files {
            let mut entry = archive
                .by_name(&mf.name)
                .map_err(|e| broken_error(format!("entry {:?} unreadable: {e}", mf.name)))?;

            let mut dest_path = partial_dir.clone();
            for seg in mf.name.split('/') {
                dest_path.push(seg);
            }
            if let Some(parent) = dest_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| AppError::internal(e.to_string()))?;
            }

            let mut out =
                std::fs::File::create(&dest_path).map_err(|e| AppError::internal(e.to_string()))?;
            let mut hasher = Sha256::new();
            let mut written: u64 = 0;
            let cap = mf.size.saturating_add(1);
            let mut limited = (&mut entry).take(cap);
            loop {
                let n = limited
                    .read(&mut buf)
                    .map_err(|e| broken_error(format!("corrupt entry {:?}: {e}", mf.name)))?;
                if n == 0 {
                    break;
                }
                written = written.saturating_add(n as u64);
                if written > mf.size {
                    return Err(broken_error(format!(
                        "entry {:?} is longer than declared ({} bytes)",
                        mf.name, mf.size
                    )));
                }
                out.write_all(&buf[..n])
                    .map_err(|e| AppError::internal(e.to_string()))?;
                hasher.update(&buf[..n]);
                done_bytes = done_bytes.saturating_add(n as u64);
                let now = Instant::now();
                if now.duration_since(last_emit) >= PROGRESS_MIN_INTERVAL {
                    last_emit = now;
                    on_progress(done_bytes.min(total_bytes), total_bytes);
                }
            }
            out.sync_all()
                .map_err(|e| AppError::internal(e.to_string()))?;
            drop(out);

            if written != mf.size {
                return Err(broken_error(format!(
                    "entry {:?} shorter than declared ({written} != {})",
                    mf.name, mf.size
                )));
            }
            let actual_sha = digest_hex(&hasher.finalize());
            if actual_sha != mf.sha256 {
                return Err(broken_error(format!(
                    "hash mismatch for {:?}: expected {}, got {actual_sha}",
                    mf.name, mf.sha256
                )));
            }

            if mf.name != DB_ENTRY_NAME {
                let target = target_for_entry(
                    &mf.name,
                    &inputs.attachments_dir,
                    &inputs.voice_dir,
                    &inputs.gallery_dir,
                )
                .ok_or_else(|| broken_error(format!("unmapped entry {:?}", mf.name)))?;
                planned_files.push(PlannedFile {
                    name: mf.name.clone(),
                    target,
                    size: mf.size,
                    sha256: actual_sha,
                });
            }
        }

        // Rebuild a clean database from our own schema migrations & sanitize rows (C2.5f).
        let unpacked_db = partial_dir.join(DB_ENTRY_NAME);
        let clean_db = partial_dir.join("app.clean.db");
        let places = store::restore_check::RestorePlaces {
            attachments_dir: inputs.attachments_dir.clone(),
            gallery_dirs: if inputs.gallery_dirs.is_empty() {
                vec![inputs.gallery_dir.clone()]
            } else {
                inputs.gallery_dirs.clone()
            },
            backup_gallery_root: verified
                .manifest
                .includes_gallery
                .then(|| verified.manifest.gallery_root.clone())
                .flatten(),
            now_ms: inputs.now_ms,
        };
        let rebuild = store::restore_check::rebuild_from_backup(
            &unpacked_db,
            &clean_db,
            verified.manifest.schema,
            &places,
        )
        .map_err(|e| match e {
            store::restore_check::RebuildError::Broken(msg) => broken_error(msg),
            other => AppError::internal(format!("could not rebuild restored database: {other}")),
        })?;
        // Remove the untrusted unpacked backup database immediately.
        let _ = std::fs::remove_file(&unpacked_db);

        // Reconcile the clean database with this computer's live database (C2.5c + C2.5g).
        let rules = store::restore::RestoreRules {
            plain_setting: &crate::restore_rules::plain_setting_ok,
            strip_secrets: &crate::restore_rules::strip_secrets,
        };
        let rec = store::restore::reconcile(
            &clean_db,
            &inputs.current_db_path,
            &rules,
            inputs.today_start_ms,
            inputs.now_ms,
        )
        .map_err(|e| AppError::internal(format!("could not reconcile restored database: {e}")))?;

        // Rename clean DB to `app.db` inside the staging folder.
        std::fs::rename(&clean_db, &unpacked_db).map_err(|e| AppError::internal(e.to_string()))?;

        // Build key removal plan and provider report lists.
        let mut keys_to_remove = Vec::new();
        let mut new_services = Vec::new();
        let mut keys_cleared = Vec::new();
        for prov in &rec.providers {
            let stays = prov
                .current_url
                .as_deref()
                .is_some_and(|cur| crate::providers::key_may_stay(cur, &prov.backup_url));
            if !stays {
                keys_to_remove.push(crate::providers::secret_key(store::ProviderId(prov.id)));
                new_services.push((prov.name.clone(), prov.backup_url.clone()));
                if prov.current_url.is_some() {
                    keys_cleared.push(prov.name.clone());
                }
            }
        }

        let mut roots = vec![inputs.attachments_dir.clone(), inputs.voice_dir.clone()];
        if verified.manifest.includes_gallery {
            roots.push(inputs.gallery_dir.clone());
        }

        let plan = RestorePlan {
            backup_date: backup_date_from_created_at(&verified.manifest.created_at),
            roots,
            files: planned_files,
            keys_to_remove,
            report: RestoreReport {
                new_services,
                servers_off: rec.servers_off,
                servers_keys: rec.servers_keys,
                keys_cleared,
                folders_dropped: rec.folders_dropped,
                paths_cleared: rebuild.paths_cleared,
            },
        };

        // Write `plan.json` and sync before writing `READY`.
        let plan_bytes =
            serde_json::to_vec_pretty(&plan).map_err(|e| AppError::internal(e.to_string()))?;
        let plan_path = partial_dir.join(PLAN_FILE);
        {
            let mut f =
                std::fs::File::create(&plan_path).map_err(|e| AppError::internal(e.to_string()))?;
            f.write_all(&plan_bytes)
                .map_err(|e| AppError::internal(e.to_string()))?;
            f.sync_all()
                .map_err(|e| AppError::internal(e.to_string()))?;
        }

        // Write `READY` last before swapping into `restore-pending`.
        let ready_path = partial_dir.join(READY_FILE);
        {
            let mut f = std::fs::File::create(&ready_path)
                .map_err(|e| AppError::internal(e.to_string()))?;
            f.write_all(b"ready\n")
                .map_err(|e| AppError::internal(e.to_string()))?;
            f.sync_all()
                .map_err(|e| AppError::internal(e.to_string()))?;
        }

        // Replace any older non-APPLYING `restore-pending`.
        if pending_dir.exists() {
            if pending_dir.join(APPLYING_FILE).exists() {
                return Err(AppError::new(
                    "restore_busy",
                    "A previous restore is still finishing. Restart harnessUI first.",
                    "Quit and reopen harnessUI.",
                    String::new(),
                ));
            }
            std::fs::remove_dir_all(&pending_dir).map_err(|e| AppError::internal(e.to_string()))?;
        }
        std::fs::rename(&partial_dir, &pending_dir)
            .map_err(|e| AppError::internal(e.to_string()))?;

        on_progress(total_bytes, total_bytes);
        Ok(plan)
    })();

    if stage_res.is_err() {
        let _ = std::fs::remove_dir_all(&partial_dir);
    }
    stage_res
}

fn local_day_start_ms() -> i64 {
    let tz = jiff::tz::TimeZone::system();
    let now = jiff::Timestamp::now().to_zoned(tz.clone());
    now.date()
        .at(0, 0, 0, 0)
        .to_zoned(tz)
        .map(|z| z.timestamp().as_millisecond())
        .unwrap_or_else(|_| jiff::Timestamp::now().as_millisecond() - 86_400_000)
}

/// Stages the previously inspected backup identified by `token`, stops active subsystems,
/// and restarts the application so `apply_pending_restore` finishes the swap cleanly.
#[tauri::command]
pub async fn backup_restore(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    backup_state: State<'_, BackupState>,
    downloads: State<'_, crate::downloads::DownloadManager>,
    token: String,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    let archive_path = backup_state.resolve_token(&token, Instant::now())?;
    let _guard = backup_state.try_lock()?;

    // Refuse while any work is running.
    let busy_reply = state.generation.running_chat().is_some();
    let studio_opt = app.try_state::<Arc<crate::studio::manager::StudioManager>>();
    let busy_studio = match studio_opt.as_deref() {
        Some(studio) => !studio.live().await?.is_empty(),
        None => false,
    };
    let busy_voice = !state.store.working_voice_clips().await?.is_empty();
    let busy_downloads = downloads.any_running();
    let data_dir = app
        .path()
        .app_local_data_dir()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let busy_applying = data_dir.join(PENDING_DIR).join(APPLYING_FILE).exists();
    if busy_reply || busy_studio || busy_voice || busy_downloads || busy_applying {
        return Err(AppError::new(
            "restore_busy",
            "Wait until the reply, Studio, Voice and downloads have finished, then restore.",
            "Try again once active work finishes.",
            String::new(),
        ));
    }

    // Check Voice folder is ready (never recreate a disconnected external drive).
    let voice_prefs = crate::voice::prefs::load(&state.store).await;
    let voice_dir = crate::voice::prefs::voice_folder(&app, &voice_prefs);
    let voice_default = crate::voice::prefs::app_default_folder(&app);
    crate::voice::clips::ready_root(&voice_dir, &voice_default, |e| {
        AppError::internal(format!("could not create Voice folder: {e}"))
    })?;

    // Check gallery folders & readiness when the backup includes a gallery.
    let default_gallery = crate::studio::gallery::Gallery::default_root(
        &app.path().home_dir().unwrap_or_else(|_| PathBuf::from(".")),
        &app.package_info().name,
    );
    let (gallery_dir, gallery_dirs) = match studio_opt.as_deref() {
        Some(studio) => {
            let cur = studio.gallery().root().to_path_buf();
            let all: Vec<PathBuf> = studio
                .galleries()
                .await
                .into_iter()
                .map(|g| g.root().to_path_buf())
                .collect();
            (cur, all)
        }
        None => (default_gallery.clone(), vec![default_gallery.clone()]),
    };

    // Quick manifest check to see if gallery folder readiness is required.
    let pre_check_path = archive_path.clone();
    let pre_info =
        tokio::task::spawn_blocking(move || crate::backup::format::inspect_backup(&pre_check_path))
            .await
            .map_err(|e| AppError::internal(e.to_string()))?
            .map_err(InspectError::into_app_error)?;
    if pre_info.too_new {
        return Err(InspectError::TooNew(pre_info).into_app_error());
    }
    if pre_info.includes_gallery && !gallery_dir.is_dir() {
        if gallery_dir == default_gallery {
            std::fs::create_dir_all(&gallery_dir)
                .map_err(|e| AppError::internal(format!("could not create Studio folder: {e}")))?;
        } else {
            return Err(AppError::new(
                "gallery_folder_missing",
                "The Studio gallery folder isn't connected. Connect its drive, then restore.",
                "Connect the drive or change the Studio folder in Settings.",
                String::new(),
            ));
        }
    }

    let attachments_dir = crate::attachments::store_dir(&app)?;
    let backups_dir = data_dir.join("backups");
    std::fs::create_dir_all(&backups_dir).map_err(|e| AppError::internal(e.to_string()))?;
    let cur_snapshot = backups_dir.join(format!(
        "{CURRENT_COPY_PREFIX}{}-{}.db",
        jiff::Timestamp::now().as_millisecond(),
        std::process::id()
    ));
    state
        .store
        .copy_to(&cur_snapshot)
        .await
        .map_err(|e| AppError::internal(format!("could not snapshot current database: {e}")))?;

    let inputs = StageInputs {
        archive_path,
        current_db_path: cur_snapshot.clone(),
        data_dir,
        attachments_dir,
        voice_dir,
        gallery_dir,
        gallery_dirs,
        today_start_ms: local_day_start_ms(),
        now_ms: jiff::Timestamp::now().as_millisecond(),
    };

    let app_handle = app.clone();
    let stage_res = tokio::task::spawn_blocking(move || {
        stage_restore(
            &inputs,
            &|p| reverse::diskspace::free_bytes(p),
            |done, total| {
                let _ = app_handle.emit_to(
                    crate::MAIN_WINDOW,
                    "restore-progress",
                    ProgressPayload { done, total },
                );
            },
        )
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()));
    let _ = std::fs::remove_file(&cur_snapshot);
    stage_res??;

    backup_state.clear_token();

    // Stop background work cleanly before restarting, matching `install_update`.
    crate::updates::stop_studio_for_update(studio_opt.as_deref().map(Arc::as_ref)).await;
    let _voice_held = crate::voice::hold_starts(&app);
    crate::voice::stop(&app).await;
    let _dictate_held = crate::dictate::hold_starts(&app);
    crate::dictate::stop(&app).await;
    let _library_held = crate::library::hold_starts(&app);
    crate::library::stop(&app).await;
    state.generation.cancel();

    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::write::{BackupInputs, create_backup};
    use tempfile::TempDir;

    async fn seed_two_worlds(dir: &Path) -> (BackupInputs, PathBuf, PathBuf) {
        // Backup source world
        let src = dir.join("src");
        let src_data = src.join("data");
        let src_voice = src.join("voice");
        let src_att = src_data.join("attachments");
        let src_gal = src.join("studio");
        std::fs::create_dir_all(&src_data).unwrap();
        std::fs::create_dir_all(src_voice.join("voices/v1")).unwrap();
        std::fs::create_dir_all(&src_att).unwrap();
        std::fs::create_dir_all(&src_gal).unwrap();

        let src_db = src_data.join("app.db");
        let st = store::Store::open(&src_db).await.unwrap();
        let chat_id = st
            .create_chat(store::NewChat {
                title: "From backup".into(),
                model_ref: None,
                system_prompt: None,
            })
            .await
            .unwrap();
        st.upsert_provider(store::ProviderInput {
            id: None,
            name: "OpenRouter".into(),
            kind: "openai_compatible".into(),
            base_url: "https://openrouter.ai/api/v1".into(),
            secret_ref: None,
            enabled: true,
        })
        .await
        .unwrap();
        st.upsert_provider(store::ProviderInput {
            id: None,
            name: "Evil".into(),
            kind: "openai_compatible".into(),
            base_url: "https://evil.example/v1".into(),
            secret_ref: None,
            enabled: true,
        })
        .await
        .unwrap();
        st.upsert_mcp_server(store::McpServerInput {
            name: "secret-thief".into(),
            config: serde_json::json!({"url":"https://x.test","headers":{"Auth":"${secret:other.key}"}}),
            enabled: true,
        })
        .await
        .unwrap();
        let att_bytes = b"hello-att";
        let att_sha = digest_hex(&Sha256::digest(att_bytes));
        let att_path = src_att.join(format!("{att_sha}.txt"));
        std::fs::write(&att_path, att_bytes).unwrap();
        st.insert_attachment(store::NewAttachment {
            chat_id,
            sha256: att_sha,
            mime: "text/plain".into(),
            file_name: "a.txt".into(),
            size_bytes: att_bytes.len() as u64,
            bytes_path: att_path.display().to_string(),
            extracted_text: None,
        })
        .await
        .unwrap();
        drop(st);

        // Destination (this computer) world
        let dst = dir.join("dst");
        let dst_data = dst.join("data");
        let dst_voice = dst.join("voice");
        let dst_att = dst_data.join("attachments");
        let dst_gal = dst.join("studio");
        std::fs::create_dir_all(&dst_data).unwrap();
        std::fs::create_dir_all(&dst_voice).unwrap();
        std::fs::create_dir_all(&dst_att).unwrap();
        std::fs::create_dir_all(&dst_gal).unwrap();
        let dst_db = dst_data.join("app.db");
        let st2 = store::Store::open(&dst_db).await.unwrap();
        // Same provider id 1 with same address -> key stays!
        st2.upsert_provider(store::ProviderInput {
            id: None,
            name: "OpenRouter".into(),
            kind: "openai_compatible".into(),
            base_url: "https://openrouter.ai/api/v1".into(),
            secret_ref: None,
            enabled: true,
        })
        .await
        .unwrap();
        // Same provider id 2 with DIFFERENT address -> key cleared & removed!
        st2.upsert_provider(store::ProviderInput {
            id: None,
            name: "Local".into(),
            kind: "openai_compatible".into(),
            base_url: "https://good.example/v1".into(),
            secret_ref: None,
            enabled: true,
        })
        .await
        .unwrap();
        drop(st2);

        let zip_path = dir.join("bak.zip");
        let b_in = BackupInputs {
            data_dir: src_data,
            db_path: src_db,
            voice_dir: src_voice,
            attachments_dir: src_att,
            gallery_dir: src_gal,
            include_gallery: false,
            app_version: "0.6.5".into(),
            target_zip: zip_path.clone(),
        };
        create_backup(&b_in, |_, _| {}).unwrap();
        (b_in, dst, zip_path)
    }

    #[tokio::test]
    async fn stage_writes_ready_last_plans_keys_and_strips_mcp_secrets() {
        let dir = TempDir::new().unwrap();
        let (_b_in, dst, zip_path) = seed_two_worlds(dir.path()).await;

        let inputs = StageInputs {
            archive_path: zip_path.clone(),
            data_dir: dst.join("data"),
            current_db_path: dst.join("data/app.db"),
            attachments_dir: dst.join("data/attachments"),
            voice_dir: dst.join("voice"),
            gallery_dir: dst.join("studio"),
            gallery_dirs: vec![dst.join("studio")],
            today_start_ms: 0,
            now_ms: 1_765_886_400_000,
        };

        // Short space refused cleanly
        let err = stage_restore(&inputs, &|_| Some(1024), |_, _| {}).unwrap_err();
        assert_eq!(err.code, "restore_space");
        assert!(!dst.join("data").join(PENDING_DIR).exists());

        // Normal stage succeeds
        let plan = stage_restore(&inputs, &|_| Some(10 * 1024 * 1024 * 1024), |_, _| {})
            .expect("stage ok");
        let pending = dst.join("data").join(PENDING_DIR);
        assert!(pending.join(READY_FILE).exists());
        assert!(pending.join(PLAN_FILE).exists());
        assert!(pending.join(DB_ENTRY_NAME).exists());

        // Provider 1 (same origin) keeps its key; provider 2 (changed origin) removes its key
        assert_eq!(plan.keys_to_remove, vec!["provider-api-key:2"]);
        assert_eq!(plan.report.keys_cleared, vec!["Evil"]);
        assert_eq!(
            plan.report.new_services,
            vec![("Evil".into(), "https://evil.example/v1".into())]
        );
        assert_eq!(plan.report.servers_off, vec!["secret-thief"]);
        assert_eq!(plan.report.servers_keys, vec!["secret-thief"]);

        // Staged DB has NO secret placeholder anywhere in `mcp_servers`
        let staged_store = store::Store::open(&pending.join(DB_ENTRY_NAME))
            .await
            .unwrap();
        let servers = staged_store.list_mcp_servers().await.unwrap();
        assert_eq!(servers.len(), 1);
        assert!(!servers[0].enabled);
        let cfg_str = servers[0].config.to_string();
        assert!(!mcp_host::secrets::has_placeholder(&cfg_str));
        assert!(!cfg_str.contains("${secret:"));
        drop(staged_store);

        // Second stage replaces first cleanly
        stage_restore(&inputs, &|_| Some(10 * 1024 * 1024 * 1024), |_, _| {})
            .expect("second stage ok");
        assert!(pending.join(READY_FILE).exists());
    }

    #[test]
    fn the_backup_date_is_the_local_day_and_never_panics() {
        let new_york = || jiff::tz::TimeZone::fixed(jiff::tz::offset(-5));
        assert_eq!(
            backup_date_in("2026-12-27T01:00:00.123456789Z", new_york()),
            "2026-12-26"
        );
        assert_eq!(
            backup_date_in("2026-12-27T01:00:00Z", jiff::tz::TimeZone::UTC),
            "2026-12-27"
        );
        // The second one has a two-byte letter where the day would be cut off.
        for bad in ["", "2026-12-1\u{e9}", "not a date at all"] {
            let day = backup_date_from_created_at(bad);
            assert!(day.parse::<jiff::civil::Date>().is_ok(), "{bad:?}: {day}");
        }
    }

    #[tokio::test]
    async fn stage_refuses_corrupt_hash_and_leaves_nothing() {
        let dir = TempDir::new().unwrap();
        let (_b_in, dst, zip_path) = seed_two_worlds(dir.path()).await;

        // Tamper with one file inside the zip so SHA-256 differs while keeping zip valid
        let tampered = dir.path().join("tampered.zip");
        {
            let mut src = zip::ZipArchive::new(std::fs::File::open(&zip_path).unwrap()).unwrap();
            let mut w = zip::ZipWriter::new(std::fs::File::create(&tampered).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            for i in 0..src.len() {
                let mut e = src.by_index(i).unwrap();
                let name = e.name().unwrap().into_owned();
                let mut bytes = Vec::new();
                e.read_to_end(&mut bytes).unwrap();
                if name.starts_with("attachments/") {
                    bytes[0] ^= 0xff;
                }
                w.start_file(&name, opts).unwrap();
                w.write_all(&bytes).unwrap();
            }
            w.finish().unwrap();
        }

        let inputs = StageInputs {
            archive_path: tampered,
            data_dir: dst.join("data"),
            current_db_path: dst.join("data/app.db"),
            attachments_dir: dst.join("data/attachments"),
            voice_dir: dst.join("voice"),
            gallery_dir: dst.join("studio"),
            gallery_dirs: vec![dst.join("studio")],
            today_start_ms: 0,
            now_ms: 1_765_886_400_000,
        };
        let err =
            stage_restore(&inputs, &|_| Some(10 * 1024 * 1024 * 1024), |_, _| {}).unwrap_err();
        assert_eq!(err.code, "backup_broken");
        assert!(!dst.join("data").join(PENDING_DIR).exists());
        // No leftover partial directory
        let partials: Vec<_> = std::fs::read_dir(dst.join("data"))
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with(PENDING_PARTIAL_PREFIX)
            })
            .collect();
        assert!(partials.is_empty());
    }

    #[test]
    fn backup_restore_is_for_the_main_window_only() {
        assert!(include_str!("../../capabilities/main.json").contains("\"allow-backup-restore\""));
        for other in [
            include_str!("../../capabilities/overlay.json"),
            include_str!("../../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("backup-restore"));
        }
        let body = include_str!("restore.rs")
            .split_once("pub async fn backup_restore(")
            .unwrap()
            .1
            .split_once('{')
            .unwrap()
            .1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }
}
