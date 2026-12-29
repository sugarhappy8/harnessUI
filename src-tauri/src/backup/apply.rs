//! Applying a staged `restore-pending` folder at startup before `app.db` opens (0.6.5 C2.5e).
//!
//! Uses a crash-safe `APPLYING` journal so a crash halfway through any step finishes cleanly
//! on the next launch without losing existing files or duplicating notices.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::backup::format::{DB_ENTRY_NAME, PlannedFile, RestorePlan};
use crate::backup::restore::{
    APPLYING_FILE, PENDING_DIR, PENDING_PARTIAL_PREFIX, PLAN_FILE, READY_FILE,
};
use crate::backup::{BACKUP_COPY_PREFIX, CURRENT_COPY_PREFIX, digest_hex, utc_stamp};
use crate::set_aside::{self, ReplacedWhy};
use crate::start_notice::{
    RestoreFailedWhy, ServiceLine, Shortlist, StartNotice, add_notice, clean_notice_name,
};

const DONE_PREFIX: &str = "restore-done-";
const LEFTOVER_PREFIX: &str = "restore-leftover-";
const MAX_NEW_SERVICES: usize = 3;

/// Outcome returned by [`apply_pending_restore`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
pub enum Applied {
    /// No `restore-pending` folder was present.
    None,
    /// Pending restore completed cleanly (possibly leaving unplaced/kept files in a leftover folder).
    Applied,
    /// Pending restore was invalid or stopped before DB swap (current DB untouched).
    Dropped,
    /// DB swap already occurred, but `plan.json` was unreadable on resume; files preserved in leftover.
    Partial,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ApplyJournal {
    stamp: String,
    had_db: bool,
    done: Vec<String>,
}

impl ApplyJournal {
    fn is_done(&self, step: &str) -> bool {
        self.done.iter().any(|s| s == step)
    }

    fn mark_done(&mut self, step: &str) {
        if !self.is_done(step) {
            self.done.push(step.to_owned());
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp.{}", uuid::Uuid::new_v4()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn save_journal(pending: &Path, j: &ApplyJournal) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(j).map_err(std::io::Error::other)?;
    write_atomic(&pending.join(APPLYING_FILE), &bytes)
}

fn remove_stale_folders(data_dir: &Path) {
    let Ok(rd) = std::fs::read_dir(data_dir) else {
        return;
    };
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with(PENDING_PARTIAL_PREFIX) || name.starts_with(DONE_PREFIX) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Deletes the temporary copies of the chat database that an interrupted backup or restore
/// left in `<data>/backups`, with their `.partial`, `-wal` and `-shm` files.
fn remove_stale_db_copies(data_dir: &Path) {
    let Ok(rd) = std::fs::read_dir(data_dir.join("backups")) else {
        return;
    };
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with(BACKUP_COPY_PREFIX) || name.starts_with(CURRENT_COPY_PREFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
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

/// Checks part-by-part that `target` is strictly under one of `roots` with no `.` or `..`
/// segments and without traversing an existing symlink inside that root.
fn target_under_roots(target: &Path, roots: &[PathBuf]) -> bool {
    if !target.is_absolute() {
        return false;
    }
    for comp in target.components() {
        if matches!(comp, Component::CurDir | Component::ParentDir) {
            return false;
        }
    }
    for root in roots {
        if !root.is_absolute() {
            continue;
        }
        if let Ok(rel) = target.strip_prefix(root) {
            if rel.as_os_str().is_empty() {
                continue;
            }
            // Refuse if any existing ancestor between root and target is a symlink.
            let mut probe = root.clone();
            let mut symlink_found = false;
            for part in rel.components() {
                probe.push(part);
                if let Ok(meta) = std::fs::symlink_metadata(&probe)
                    && meta.file_type().is_symlink()
                {
                    symlink_found = true;
                    break;
                }
            }
            if !symlink_found {
                return true;
            }
        }
    }
    false
}

fn pending_file_path(pending: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.starts_with('\\')
        || rel.contains('\\')
        || rel.contains(':')
        || rel.contains('\0')
    {
        return None;
    }
    let mut p = pending.to_path_buf();
    for seg in rel.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return None;
        }
        p.push(seg);
        if let Ok(meta) = std::fs::symlink_metadata(&p)
            && meta.file_type().is_symlink()
        {
            return None;
        }
    }
    Some(p)
}

fn partial_copy_path(target: &Path, stamp: &str) -> PathBuf {
    let mut os = target.as_os_str().to_os_string();
    os.push(format!(".partial-{stamp}"));
    PathBuf::from(os)
}

/// Cuts a provider URL down to `scheme://host[:port]` (fallback to cleaned plain text).
pub fn short_service_address(raw: &str) -> String {
    if let Ok(u) = url::Url::parse(raw)
        && let Some(host) = u.host_str()
    {
        return match u.port() {
            Some(port) => format!("{}://{host}:{port}", u.scheme()),
            None => format!("{}://{host}", u.scheme()),
        };
    }
    clean_notice_name(raw)
}

fn build_from_backup_notice(
    plan: &RestorePlan,
    kept_existing: u32,
    not_placed: u32,
) -> StartNotice {
    let mut new_services = Vec::new();
    let mut new_services_more = 0u32;
    for (name, addr) in &plan.report.new_services {
        let clean_name = clean_notice_name(name);
        let clean_addr = short_service_address(addr);
        if new_services.len() < MAX_NEW_SERVICES {
            new_services.push(ServiceLine {
                name: clean_name,
                address: clean_addr,
            });
        } else {
            new_services_more = new_services_more.saturating_add(1);
        }
    }
    StartNotice::FromBackup {
        backup_date: plan.backup_date.clone(),
        new_services,
        new_services_more,
        servers_off: Shortlist::from_names(&plan.report.servers_off),
        servers_keys: Shortlist::from_names(&plan.report.servers_keys),
        keys_cleared: Shortlist::from_names(&plan.report.keys_cleared),
        folders_dropped: plan.report.folders_dropped,
        paths_cleared: plan.report.paths_cleared,
        kept_existing,
        not_placed,
    }
}

enum PlaceOutcome {
    Placed,
    KeptExisting,
    NotPlaced,
}

fn inspect_file_state(pf: &PlannedFile, roots: &[PathBuf]) -> PlaceOutcome {
    if !target_under_roots(&pf.target, roots) {
        return PlaceOutcome::NotPlaced;
    }
    match std::fs::symlink_metadata(&pf.target) {
        Ok(m) if m.file_type().is_file() => match sha256_file(&pf.target) {
            Ok(h) if h == pf.sha256 => PlaceOutcome::Placed,
            _ => PlaceOutcome::KeptExisting,
        },
        Ok(_) => PlaceOutcome::KeptExisting,
        Err(_) => PlaceOutcome::NotPlaced,
    }
}

fn place_one_file(
    pending: &Path,
    pf: &PlannedFile,
    roots: &[PathBuf],
    stamp: &str,
) -> PlaceOutcome {
    if !target_under_roots(&pf.target, roots) {
        return PlaceOutcome::NotPlaced;
    }
    // Remove any stale cross-disk partial copy from an interrupted run.
    let partial = partial_copy_path(&pf.target, stamp);
    let _ = std::fs::remove_file(&partial);

    let Some(src) = pending_file_path(pending, &pf.name) else {
        return PlaceOutcome::NotPlaced;
    };
    match std::fs::symlink_metadata(&pf.target) {
        Ok(m) if m.file_type().is_file() => match sha256_file(&pf.target) {
            Ok(h) if h == pf.sha256 => {
                let _ = std::fs::remove_file(&src);
                PlaceOutcome::Placed
            }
            _ => PlaceOutcome::KeptExisting,
        },
        Ok(_) => PlaceOutcome::KeptExisting,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !src.is_file() {
                return PlaceOutcome::NotPlaced;
            }
            if let Some(parent) = pf.target.parent()
                && std::fs::create_dir_all(parent).is_err()
            {
                return PlaceOutcome::NotPlaced;
            }
            // Fast path: atomic same-filesystem rename.
            if std::fs::rename(&src, &pf.target).is_ok() {
                return PlaceOutcome::Placed;
            }
            // Cross-disk copy -> sync -> re-verify target absent -> rename -> remove pending.
            let copied = (|| -> std::io::Result<()> {
                let mut reader = std::fs::File::open(&src)?;
                let mut writer = std::fs::File::create(&partial)?;
                std::io::copy(&mut reader, &mut writer)?;
                writer.sync_all()?;
                Ok(())
            })();
            if copied.is_err() {
                let _ = std::fs::remove_file(&partial);
                return PlaceOutcome::NotPlaced;
            }
            if std::fs::symlink_metadata(&pf.target).is_ok() {
                let _ = std::fs::remove_file(&partial);
                return PlaceOutcome::KeptExisting;
            }
            if std::fs::rename(&partial, &pf.target).is_err() {
                let _ = std::fs::remove_file(&partial);
                return PlaceOutcome::NotPlaced;
            }
            let _ = std::fs::remove_file(&src);
            PlaceOutcome::Placed
        }
        Err(_) => PlaceOutcome::NotPlaced,
    }
}

fn move_to_leftover(data_dir: &Path, pending: &Path, stamp: &str) {
    let _ = std::fs::remove_file(pending.join(PLAN_FILE));
    let _ = std::fs::remove_file(pending.join(READY_FILE));
    let _ = std::fs::remove_file(pending.join(APPLYING_FILE));
    let target = unique_sibling(data_dir, &format!("{LEFTOVER_PREFIX}{stamp}"));
    let _ = std::fs::rename(pending, target);
}

fn drop_pending(data_dir: &Path, pending: &Path, stamp: &str) {
    let done = unique_sibling(data_dir, &format!("{DONE_PREFIX}{stamp}"));
    if std::fs::rename(pending, &done).is_ok() {
        let _ = std::fs::remove_dir_all(&done);
    } else {
        let _ = std::fs::remove_dir_all(pending);
    }
}

/// The database swap failed. Puts the previous database back when it was moved to
/// `before_name`, and its undo checkpoints, and says that nothing was changed. If the
/// database can't be put back either, the staged files are kept.
fn undo_failed_swap(
    data_dir: &Path,
    pending: &Path,
    db_name: &str,
    before_name: Option<&str>,
    stamp: &str,
) -> Applied {
    let put_back = match before_name {
        Some(before) => store::copy::move_db_aside(&data_dir.join(before), db_name),
        None => Ok(()),
    };
    let (why, outcome) = match put_back {
        Ok(()) => {
            set_aside::put_back_checkpoints(data_dir, stamp);
            drop_pending(data_dir, pending, stamp);
            (RestoreFailedWhy::Unreadable, Applied::Dropped)
        }
        Err(e) => {
            tracing::error!(error = %e, "could not roll back previous database after failed swap");
            move_to_leftover(data_dir, pending, stamp);
            (RestoreFailedWhy::Partial, Applied::Partial)
        }
    };
    let _ = add_notice(data_dir, StartNotice::RestoreFailed { why });
    outcome
}

fn unique_sibling(parent: &Path, base: &str) -> PathBuf {
    let first = parent.join(base);
    if !first.exists() {
        return first;
    }
    for n in 1u32..1000 {
        let cand = parent.join(format!("{base}-{n}"));
        if !cand.exists() {
            return cand;
        }
    }
    parent.join(format!("{base}-{}", uuid::Uuid::new_v4()))
}

/// Applies `<data_dir>/restore-pending` if present, before `app.db` is opened.
pub fn apply_pending_restore(
    data_dir: &Path,
    db_name: &str,
    secrets: &dyn store::secrets::SecretStore,
) -> Applied {
    apply_pending_restore_inner(data_dir, db_name, secrets, None)
}

fn apply_pending_restore_inner(
    data_dir: &Path,
    db_name: &str,
    secrets: &dyn store::secrets::SecretStore,
    stop_after: Option<&str>,
) -> Applied {
    remove_stale_folders(data_dir);
    remove_stale_db_copies(data_dir);
    let pending = data_dir.join(PENDING_DIR);
    if !pending.is_dir() {
        return Applied::None;
    }

    let applying_path = pending.join(APPLYING_FILE);
    let has_applying = applying_path.exists();
    let db_path = data_dir.join(db_name);
    let pending_db = pending.join(DB_ENTRY_NAME);

    let mut journal: ApplyJournal = if has_applying {
        match std::fs::read(&applying_path)
            .ok()
            .and_then(|b| serde_json::from_slice::<ApplyJournal>(&b).ok())
        {
            Some(j) => j,
            None => {
                // Journal unreadable: infer whether DB swap already happened.
                let swapped = !pending_db.exists();
                let stamp = utc_stamp();
                if swapped {
                    move_to_leftover(data_dir, &pending, &stamp);
                    let _ = add_notice(
                        data_dir,
                        StartNotice::RestoreFailed {
                            why: RestoreFailedWhy::Partial,
                        },
                    );
                    return Applied::Partial;
                }
                drop_pending(data_dir, &pending, &stamp);
                let _ = add_notice(
                    data_dir,
                    StartNotice::RestoreFailed {
                        why: RestoreFailedWhy::Unreadable,
                    },
                );
                return Applied::Dropped;
            }
        }
    } else {
        // Step 1: Check READY, readable plan.json, and all planned files present with expected sizes.
        let stamp = utc_stamp();
        if !pending.join(READY_FILE).is_file() || !pending_db.is_file() {
            drop_pending(data_dir, &pending, &stamp);
            let _ = add_notice(
                data_dir,
                StartNotice::RestoreFailed {
                    why: RestoreFailedWhy::Incomplete,
                },
            );
            return Applied::Dropped;
        }
        let Ok(plan_bytes) = std::fs::read(pending.join(PLAN_FILE)) else {
            drop_pending(data_dir, &pending, &stamp);
            let _ = add_notice(
                data_dir,
                StartNotice::RestoreFailed {
                    why: RestoreFailedWhy::Unreadable,
                },
            );
            return Applied::Dropped;
        };
        let Ok(plan) = serde_json::from_slice::<RestorePlan>(&plan_bytes) else {
            drop_pending(data_dir, &pending, &stamp);
            let _ = add_notice(
                data_dir,
                StartNotice::RestoreFailed {
                    why: RestoreFailedWhy::Unreadable,
                },
            );
            return Applied::Dropped;
        };
        let all_present = plan.files.iter().all(|pf| {
            let Some(src) = pending_file_path(&pending, &pf.name) else {
                return false;
            };
            std::fs::symlink_metadata(&src)
                .is_ok_and(|m| m.file_type().is_file() && m.len() == pf.size)
        });
        if !all_present {
            drop_pending(data_dir, &pending, &stamp);
            let _ = add_notice(
                data_dir,
                StartNotice::RestoreFailed {
                    why: RestoreFailedWhy::Incomplete,
                },
            );
            return Applied::Dropped;
        }
        // Step 2: Write initial APPLYING journal.
        let j = ApplyJournal {
            stamp,
            had_db: db_path.exists(),
            done: Vec::new(),
        };
        if save_journal(&pending, &j).is_err() {
            drop_pending(data_dir, &pending, &j.stamp);
            let _ = add_notice(
                data_dir,
                StartNotice::RestoreFailed {
                    why: RestoreFailedWhy::Unreadable,
                },
            );
            return Applied::Dropped;
        }
        if stop_after == Some("journal") {
            return Applied::None;
        }
        j
    };

    // Read plan.json.
    let plan = match std::fs::read(pending.join(PLAN_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<RestorePlan>(&b).ok())
    {
        Some(p) => p,
        None => {
            if journal.is_done("db") || !pending_db.exists() {
                move_to_leftover(data_dir, &pending, &journal.stamp);
                let _ = add_notice(
                    data_dir,
                    StartNotice::RestoreFailed {
                        why: RestoreFailedWhy::Partial,
                    },
                );
                return Applied::Partial;
            }
            drop_pending(data_dir, &pending, &journal.stamp);
            let _ = add_notice(
                data_dir,
                StartNotice::RestoreFailed {
                    why: RestoreFailedWhy::Unreadable,
                },
            );
            return Applied::Dropped;
        }
    };

    // Step 3: Remove planned keychain keys. Any failure aborts before DB swap.
    if !journal.is_done("keys") {
        for key in &plan.keys_to_remove {
            if let Err(e) = secrets.remove(key) {
                tracing::error!(error = %e, "keychain remove failed before backup restore swap");
                drop_pending(data_dir, &pending, &journal.stamp);
                let _ = add_notice(
                    data_dir,
                    StartNotice::RestoreFailed {
                        why: RestoreFailedWhy::Keychain,
                    },
                );
                return Applied::Dropped;
            }
        }
        journal.mark_done("keys");
        let _ = save_journal(&pending, &journal);
        if stop_after == Some("keys") {
            return Applied::None;
        }
    }

    // Step 4: Write replaced.json marker and set aside undo checkpoints.
    if !journal.is_done("marker") {
        let now_ms = jiff::Timestamp::now().as_millisecond();
        let _ = set_aside::write_replaced(data_dir, ReplacedWhy::Restore, now_ms);
        let _ = set_aside::set_aside_checkpoints(data_dir, &journal.stamp);
        journal.mark_done("marker");
        let _ = save_journal(&pending, &journal);
        if stop_after == Some("marker") {
            return Applied::None;
        }
    }

    // Step 5: Move old DB aside (when had_db) and move restored DB into place.
    // Check `pending_db.exists()` FIRST so a lost `save_journal` write after swap can never
    // move the newly restored `app.db` aside on relaunch (F-03).
    if !journal.is_done("db") {
        if pending_db.exists() {
            let before_name = format!("{db_name}.before-restore-{}", journal.stamp);
            let mut moved_aside = false;
            if journal.had_db {
                if let Err(e) = store::copy::move_db_aside(&db_path, &before_name) {
                    tracing::error!(error = %e, "could not move old database aside during restore");
                    // `app.db` itself may have been moved before its `-wal` or `-shm` failed.
                    return undo_failed_swap(
                        data_dir,
                        &pending,
                        db_name,
                        Some(&before_name),
                        &journal.stamp,
                    );
                }
                moved_aside = true;
            }
            if let Err(e) = std::fs::rename(&pending_db, &db_path) {
                tracing::error!(error = %e, "could not move restored database into place");
                return undo_failed_swap(
                    data_dir,
                    &pending,
                    db_name,
                    moved_aside.then_some(before_name.as_str()),
                    &journal.stamp,
                );
            }
        }
        journal.mark_done("db");
        if let Err(e) = save_journal(&pending, &journal) {
            tracing::error!(error = %e, "could not save restore journal after database swap");
        }
        if stop_after == Some("db") {
            return Applied::None;
        }
    }

    // Step 6: Place planned files (never overwriting an existing differing file).
    if !journal.is_done("files") {
        for (idx, pf) in plan.files.iter().enumerate() {
            let _ = place_one_file(&pending, pf, &plan.roots, &journal.stamp);
            if stop_after == Some("files_mid") && idx == 0 {
                return Applied::None;
            }
        }
        journal.mark_done("files");
        let _ = save_journal(&pending, &journal);
        if stop_after == Some("files") {
            return Applied::None;
        }
    }

    // Step 7: Count final outcomes from disk and write FromBackup start notice.
    let mut kept_existing = 0u32;
    let mut not_placed = 0u32;
    for pf in &plan.files {
        match inspect_file_state(pf, &plan.roots) {
            PlaceOutcome::Placed => {}
            PlaceOutcome::KeptExisting => kept_existing = kept_existing.saturating_add(1),
            PlaceOutcome::NotPlaced => not_placed = not_placed.saturating_add(1),
        }
    }
    if !journal.is_done("notice") {
        let notice = build_from_backup_notice(&plan, kept_existing, not_placed);
        let _ = add_notice(data_dir, notice);
        journal.mark_done("notice");
        let _ = save_journal(&pending, &journal);
        if stop_after == Some("notice") {
            return Applied::None;
        }
    }

    // Step 8: Finish — preserve unplaced/kept files in `restore-leftover-<stamp>` or clean up.
    if kept_existing > 0 || not_placed > 0 {
        move_to_leftover(data_dir, &pending, &journal.stamp);
    } else {
        drop_pending(data_dir, &pending, &journal.stamp);
    }
    Applied::Applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::format::RestoreReport;
    use crate::start_notice::take_notices;
    use store::secrets::{MemorySecretStore, SecretError, SecretStore};
    use tempfile::TempDir;

    struct FailingSecrets;
    impl SecretStore for FailingSecrets {
        fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
            Err(SecretError::NoAccess("locked".into()))
        }
        fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
            Err(SecretError::NoAccess("locked".into()))
        }
        fn delete(&self, _key: &str) -> Result<(), SecretError> {
            Err(SecretError::NoAccess("locked".into()))
        }
        fn remove(&self, _key: &str) -> Result<bool, SecretError> {
            Err(SecretError::NoAccess("locked".into()))
        }
    }

    fn sha(b: &[u8]) -> String {
        digest_hex(&Sha256::digest(b))
    }

    fn seed_pending(dir: &Path, with_existing_db: bool) -> RestorePlan {
        let data = dir.join("data");
        let att_root = data.join("attachments");
        let voice_root = dir.join("voice");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&att_root).unwrap();
        std::fs::create_dir_all(&voice_root).unwrap();
        std::fs::create_dir_all(data.join("checkpoints/1")).unwrap();
        std::fs::write(data.join("checkpoints/1/turn.json"), b"{}").unwrap();

        if with_existing_db {
            std::fs::write(data.join("app.db"), b"old-db").unwrap();
            std::fs::write(data.join("app.db-wal"), b"old-wal").unwrap();
            std::fs::write(data.join("app.db-shm"), b"old-shm").unwrap();
        }

        let pending = data.join(PENDING_DIR);
        std::fs::create_dir_all(pending.join("attachments")).unwrap();
        std::fs::create_dir_all(pending.join("voice/voices/v1")).unwrap();
        std::fs::write(pending.join(DB_ENTRY_NAME), b"new-db").unwrap();

        let f1 = b"file-one";
        let f2 = b"file-two";
        std::fs::write(pending.join("attachments/f1.txt"), f1).unwrap();
        std::fs::write(pending.join("voice/voices/v1/reference.wav"), f2).unwrap();

        let plan = RestorePlan {
            backup_date: "2026-12-16".into(),
            roots: vec![att_root.clone(), voice_root.clone()],
            files: vec![
                PlannedFile {
                    name: "attachments/f1.txt".into(),
                    target: att_root.join("f1.txt"),
                    size: f1.len() as u64,
                    sha256: sha(f1),
                },
                PlannedFile {
                    name: "voice/voices/v1/reference.wav".into(),
                    target: voice_root.join("voices/v1/reference.wav"),
                    size: f2.len() as u64,
                    sha256: sha(f2),
                },
            ],
            keys_to_remove: vec![
                "provider-api-key:2".into(),
                "provider-api-key:missing".into(),
            ],
            report: RestoreReport {
                new_services: vec![
                    (
                        "One\x07".into(),
                        "https://a.example:8443/v1/chat?k=1".into(),
                    ),
                    ("Two".into(), "https://b.example/v1".into()),
                    ("Three".into(), "https://c.example/v1".into()),
                    ("Four".into(), "https://d.example/v1".into()),
                ],
                servers_off: vec!["s1".into(), "s2".into(), "s3".into(), "s4".into()],
                servers_keys: vec!["s1".into()],
                keys_cleared: vec!["a".repeat(80)],
                folders_dropped: 2,
                paths_cleared: 1,
            },
        };
        std::fs::write(pending.join(PLAN_FILE), serde_json::to_vec(&plan).unwrap()).unwrap();
        std::fs::write(pending.join(READY_FILE), b"ready\n").unwrap();
        plan
    }

    #[test]
    fn pending_restore_without_ready_is_deleted_not_applied() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        std::fs::create_dir_all(data.join("restore-pending.partial-old")).unwrap();
        std::fs::create_dir_all(data.join("restore-done-old")).unwrap();
        std::fs::remove_file(data.join(PENDING_DIR).join(READY_FILE)).unwrap();

        let secrets = MemorySecretStore::new();
        let res = apply_pending_restore(&data, "app.db", &secrets);
        assert_eq!(res, Applied::Dropped);
        assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"old-db");
        assert!(!data.join(PENDING_DIR).exists());
        assert!(!data.join("restore-pending.partial-old").exists());
        assert!(!data.join("restore-done-old").exists());
        let notices = take_notices(&data);
        assert_eq!(
            notices,
            vec![StartNotice::RestoreFailed {
                why: RestoreFailedWhy::Incomplete
            }]
        );
    }

    #[test]
    fn a_keychain_failure_stops_the_apply_and_keeps_the_current_db() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        let res = apply_pending_restore(&data, "app.db", &FailingSecrets);
        assert_eq!(res, Applied::Dropped);
        assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"old-db");
        assert_eq!(
            take_notices(&data),
            vec![StartNotice::RestoreFailed {
                why: RestoreFailedWhy::Keychain
            }]
        );
    }

    #[test]
    fn apply_keeps_old_db_sets_aside_checkpoints_clears_planned_keys_and_writes_shortened_notice() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        let secrets = MemorySecretStore::new();
        secrets.set("provider-api-key:1", "keep").unwrap();
        secrets.set("provider-api-key:2", "remove").unwrap();

        let res = apply_pending_restore(&data, "app.db", &secrets);
        assert_eq!(res, Applied::Applied);
        assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"new-db");
        assert!(!data.join(PENDING_DIR).exists());
        // Old DB + WAL + SHM moved aside
        let before: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("app.db.before-restore-"))
            .collect();
        assert_eq!(before.len(), 3, "expected main + wal + shm: {before:?}");
        assert!(set_aside::read_replaced(&data).is_some());
        assert!(!data.join("checkpoints").exists());

        // Keys
        assert_eq!(
            secrets.get("provider-api-key:1").unwrap(),
            Some("keep".into())
        );
        assert_eq!(secrets.get("provider-api-key:2").unwrap(), None);

        // Files placed
        assert_eq!(
            std::fs::read(data.join("attachments/f1.txt")).unwrap(),
            b"file-one"
        );
        assert_eq!(
            std::fs::read(dir.path().join("voice/voices/v1/reference.wav")).unwrap(),
            b"file-two"
        );

        // Notice shortened properly
        let notices = take_notices(&data);
        assert_eq!(notices.len(), 1);
        match &notices[0] {
            StartNotice::FromBackup {
                new_services,
                new_services_more,
                servers_off,
                keys_cleared,
                kept_existing,
                not_placed,
                ..
            } => {
                assert_eq!(new_services.len(), 3);
                assert_eq!(*new_services_more, 1);
                assert_eq!(new_services[0].name, "One");
                assert_eq!(new_services[0].address, "https://a.example:8443");
                assert_eq!(servers_off.names.len(), 3);
                assert_eq!(servers_off.more, 1);
                assert_eq!(keys_cleared.names[0].len(), 60);
                assert_eq!(*kept_existing, 0);
                assert_eq!(*not_placed, 0);
            }
            other => panic!("unexpected notice: {other:?}"),
        }
    }

    #[test]
    fn apply_never_overwrites_existing_file_and_keeps_leftover_and_refuses_outside_root() {
        let dir = TempDir::new().unwrap();
        let mut plan = seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        // Existing differing file at f1 target
        std::fs::write(data.join("attachments/f1.txt"), b"existing-different").unwrap();
        // Second file target points outside roots!
        plan.files[1].target = dir.path().join("outside/evil.wav");
        std::fs::write(
            data.join(PENDING_DIR).join(PLAN_FILE),
            serde_json::to_vec(&plan).unwrap(),
        )
        .unwrap();

        let secrets = MemorySecretStore::new();
        let res = apply_pending_restore(&data, "app.db", &secrets);
        assert_eq!(res, Applied::Applied);
        assert_eq!(
            std::fs::read(data.join("attachments/f1.txt")).unwrap(),
            b"existing-different"
        );
        assert!(!dir.path().join("outside/evil.wav").exists());
        let leftovers: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(LEFTOVER_PREFIX))
            .collect();
        assert_eq!(leftovers.len(), 1);
        let notices = take_notices(&data);
        match &notices[0] {
            StartNotice::FromBackup {
                kept_existing,
                not_placed,
                ..
            } => {
                assert_eq!(*kept_existing, 1);
                assert_eq!(*not_placed, 1);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn apply_after_crash_halfway_finishes_and_fresh_data_folder_works() {
        for stop in [
            "journal",
            "keys",
            "marker",
            "db",
            "files_mid",
            "files",
            "notice",
        ] {
            let dir = TempDir::new().unwrap();
            seed_pending(dir.path(), true);
            let data = dir.path().join("data");
            let secrets = MemorySecretStore::new();
            secrets.set("provider-api-key:2", "rm").unwrap();

            assert_eq!(
                apply_pending_restore_inner(&data, "app.db", &secrets, Some(stop)),
                Applied::None
            );
            assert_eq!(
                apply_pending_restore(&data, "app.db", &secrets),
                Applied::Applied
            );
            assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"new-db");
            assert_eq!(
                std::fs::read(data.join("attachments/f1.txt")).unwrap(),
                b"file-one"
            );
            assert_eq!(
                std::fs::read(dir.path().join("voice/voices/v1/reference.wav")).unwrap(),
                b"file-two"
            );
            assert_eq!(
                take_notices(&data).len(),
                1,
                "notice shown once after stop={stop}"
            );
        }

        // Fresh data folder (no existing app.db) + crash right after db swap
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), false);
        let data = dir.path().join("data");
        let secrets = MemorySecretStore::new();
        assert_eq!(
            apply_pending_restore_inner(&data, "app.db", &secrets, Some("db")),
            Applied::None
        );
        assert_eq!(
            apply_pending_restore(&data, "app.db", &secrets),
            Applied::Applied
        );
        assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"new-db");
        let before: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("app.db.before-restore-")
            })
            .collect();
        assert!(before.is_empty(), "must not treat restored db as old db");
    }

    #[test]
    fn an_unreadable_plan_after_the_swap_keeps_the_files() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        let secrets = MemorySecretStore::new();
        assert_eq!(
            apply_pending_restore_inner(&data, "app.db", &secrets, Some("db")),
            Applied::None
        );
        // Corrupt plan.json after DB swap
        std::fs::write(data.join(PENDING_DIR).join(PLAN_FILE), b"corrupt").unwrap();
        assert_eq!(
            apply_pending_restore(&data, "app.db", &secrets),
            Applied::Partial
        );
        let leftovers: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(LEFTOVER_PREFIX))
            .collect();
        assert_eq!(leftovers.len(), 1);
        assert_eq!(
            take_notices(&data),
            vec![StartNotice::RestoreFailed {
                why: RestoreFailedWhy::Partial
            }]
        );
    }

    #[test]
    fn traversal_pf_name_in_plan_is_rejected() {
        let dir = TempDir::new().unwrap();
        let data = dir.path().join("data");
        let outside = dir.path().join("secret.txt");
        std::fs::write(&outside, b"keep-me").unwrap();
        let mut plan = seed_pending(dir.path(), true);
        plan.files.push(PlannedFile {
            name: "../../secret.txt".into(),
            target: data.join("attachments/stolen.txt"),
            size: 7,
            sha256: sha(b"keep-me"),
        });
        let pending = data.join(PENDING_DIR);
        std::fs::write(pending.join(PLAN_FILE), serde_json::to_vec(&plan).unwrap()).unwrap();
        assert_eq!(
            apply_pending_restore(&data, "app.db", &MemorySecretStore::new()),
            Applied::Dropped
        );
        assert_eq!(std::fs::read(&outside).unwrap(), b"keep-me");
        assert!(pending_file_path(&pending, "../escape").is_none());
        assert!(pending_file_path(&pending, "/abs/path").is_none());
        assert!(pending_file_path(&pending, "a\\b").is_none());
        assert!(pending_file_path(&pending, "C:file").is_none());
        assert!(pending_file_path(&pending, "a/./b").is_none());
        assert!(pending_file_path(&pending, "a//b").is_none());
    }

    #[test]
    fn lost_journal_after_db_swap_does_not_move_restored_db_aside() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), false);
        let data = dir.path().join("data");
        let pending = data.join(PENDING_DIR);
        // Simulate state right after rename(pending_db, db_path) succeeded while save_journal failed.
        std::fs::rename(pending.join(DB_ENTRY_NAME), data.join("app.db")).unwrap();
        let journal = ApplyJournal {
            stamp: "20261216T000000Z".into(),
            had_db: true,
            done: vec!["keys".into(), "marker".into()],
        };
        save_journal(&pending, &journal).unwrap();
        assert_eq!(
            apply_pending_restore(&data, "app.db", &MemorySecretStore::new()),
            Applied::Applied
        );
        assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"new-db");
        let before: Vec<_> = std::fs::read_dir(&data)
            .unwrap()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("app.db.before-restore-")
            })
            .collect();
        assert!(before.is_empty(), "must not move newly restored db aside");
    }

    /// Applies a restore whose swap fails, and expects it to give up with everything as it was
    /// and a notice that says so.
    fn assert_swap_gives_up(data: &Path, had_db: bool, stamp: &str) {
        let pending = data.join(PENDING_DIR);
        let journal = ApplyJournal {
            stamp: stamp.into(),
            had_db,
            done: Vec::new(),
        };
        save_journal(&pending, &journal).unwrap();
        assert_eq!(
            apply_pending_restore(data, "app.db", &MemorySecretStore::new()),
            Applied::Dropped
        );
        assert!(!pending.exists());
        assert!(data.join("checkpoints/1/turn.json").is_file());
        assert_eq!(
            take_notices(data),
            vec![StartNotice::RestoreFailed {
                why: RestoreFailedWhy::Unreadable
            }]
        );
    }

    /// A `-wal` that can't be renamed: here its new name is too long for the file system,
    /// while the database's own is not.
    #[cfg(unix)]
    #[test]
    fn a_half_moved_database_is_put_back() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        let stamp = "s".repeat(255 - "app.db.before-restore-".len());
        assert_swap_gives_up(&data, true, &stamp);
        assert_eq!(std::fs::read(data.join("app.db")).unwrap(), b"old-db");
        assert_eq!(std::fs::read(data.join("app.db-wal")).unwrap(), b"old-wal");
        assert!(!data.join(format!("app.db.before-restore-{stamp}")).exists());
    }

    #[test]
    fn a_swap_that_fails_says_that_nothing_was_changed() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), false);
        let data = dir.path().join("data");
        // A folder with a file in it can't be replaced by a file.
        std::fs::create_dir_all(data.join("app.db/in-the-way")).unwrap();
        assert_swap_gives_up(&data, false, "test");
    }

    #[test]
    fn database_copies_of_an_interrupted_backup_or_restore_are_removed() {
        let dir = TempDir::new().unwrap();
        let backups = dir.path().join("backups");
        std::fs::create_dir_all(&backups).unwrap();
        for name in [
            ".backup-20261227-000000-12.db",
            ".backup-20261227-000000-12.db.partial",
            ".restore-cur-1766793600000-12.db",
            ".restore-cur-1766793600000-12.db-wal",
            "app-2026-12-26.db",
        ] {
            std::fs::write(backups.join(name), b"x").unwrap();
        }
        assert_eq!(
            apply_pending_restore(dir.path(), "app.db", &MemorySecretStore::new()),
            Applied::None
        );
        let left: Vec<_> = std::fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, ["app-2026-12-26.db"]);
    }

    #[test]
    fn failed_db_rename_rolls_back_previous_db() {
        let dir = TempDir::new().unwrap();
        seed_pending(dir.path(), true);
        let data = dir.path().join("data");
        let db_path = data.join("app.db");
        let before_name = "app.db.before-restore-test";
        let before_path = db_path.with_file_name(before_name);
        store::copy::move_db_aside(&db_path, before_name).unwrap();
        assert!(!db_path.exists());
        assert!(before_path.exists());
        // Same rollback call Step 5 performs when rename(&pending_db, &db_path) fails.
        store::copy::move_db_aside(&before_path, "app.db").unwrap();
        assert_eq!(std::fs::read(&db_path).unwrap(), b"old-db");
        assert_eq!(std::fs::read(data.join("app.db-wal")).unwrap(), b"old-wal");
        assert_eq!(std::fs::read(data.join("app.db-shm")).unwrap(), b"old-shm");
        assert!(!before_path.exists());
    }
}
