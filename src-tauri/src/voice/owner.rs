//! Voice folder ownership mark (0.7.0 D8.3a).
//!
//! Prevents two installs pointed at the same Voice folder from cleaning up each other's clips and
//! voices. A small JSON file `.harnessui-voice-owner.json` at the top of the Voice folder records
//! `{ "install": "<32-hex>", "app": "harnessUI", "since": "<RFC3339>" }` — no computer or user
//! name.
//!
//! Claiming never overwrites an existing mark: it writes to a temporary file in the same folder,
//! syncs it, and creates the mark exclusively via `hard_link` (falling back to `create_new` on
//! filesystems without hard links), then reads the mark back. Only `take_over`
//! (`voice_use_folder_here`) replaces the mark on purpose via atomic rename, and says in it that
//! the folder was taken over (`takenOver`): it holds, and may still get, files of the other copy
//! that this install has no rows for, so the start-up sweeps ([`sweep_mode_at_start`]) move what no row
//! names aside in it and never delete it.

use std::io::Write;
use std::path::{Path, PathBuf};

use rand::Rng as _;
use serde::{Deserialize, Serialize};
use store::Store;

use super::clips::ready_root;
use crate::error::{AppError, AppResult};
use crate::set_aside::SweepMode;

/// The ownership mark file at the top of the Voice folder.
pub const MARK_FILE: &str = ".harnessui-voice-owner.json";

/// The internal settings key holding this install's random 16-byte hex id.
/// Never listed in `models_cmd.rs`'s plain-setting allow-list so a backup restore from another
/// computer never overwrites this install's identity.
pub const INSTALL_ID_KEY: &str = "voiceInstallId";

const APP_TAG: &str = "harnessUI";

/// Ownership state of the active Voice folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OwnerState {
    /// Claimed by this install: start-up sweeps may run.
    Ours,
    /// Claimed by another install (or a damaged/unreadable mark): no sweep runs until the user
    /// chooses to take the folder over or pick another folder.
    Other,
    /// Folder could not be written (e.g. read-only or missing): no sweep runs and no warning shows.
    Unclaimed,
}

/// Answer of `voice_folder_owner` and `voice_use_folder_here`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceFolderOwner {
    pub state: OwnerState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct OwnerMark {
    install: String,
    app: String,
    since: String,
    /// Another copy's folder that this install took over at `since`.
    #[serde(
        default,
        rename = "takenOver",
        skip_serializing_if = "std::ops::Not::not"
    )]
    taken_over: bool,
}

/// Result of reading an existing mark file without mutating the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ReadMark {
    Missing,
    Valid(OwnerMark),
    Damaged,
}

/// Returns this install's 32-hex random id, generating and persisting it once if missing. An id
/// that cannot be read now, or a new one that cannot be saved, is an error: another id in its
/// place would lock the app out of its own folder.
pub async fn install_id(store: &Store) -> AppResult<String> {
    if let Some(existing) = saved_id(store.get_setting(INSTALL_ID_KEY).await)? {
        return Ok(existing);
    }
    let mut raw = [0u8; 16];
    rand::rng().fill(&mut raw);
    let mut id = String::with_capacity(32);
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut id, "{b:02x}");
    }
    store.set_setting(INSTALL_ID_KEY, &id).await?;
    Ok(id)
}

/// The saved id: `None` when there is none, or it is not one.
fn saved_id(
    read: Result<Option<serde_json::Value>, store::StoreError>,
) -> AppResult<Option<String>> {
    Ok(read?
        .and_then(|value| value.as_str().map(str::to_owned))
        .filter(|id| is_valid_id(id)))
}

fn is_valid_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn read_mark(folder: &Path) -> ReadMark {
    let path = folder.join(MARK_FILE);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return ReadMark::Missing,
        Err(_) => return ReadMark::Damaged,
    };
    match serde_json::from_slice::<OwnerMark>(&bytes) {
        Ok(m) if is_valid_id(&m.install) => ReadMark::Valid(m),
        _ => ReadMark::Damaged,
    }
}

fn now_rfc3339() -> String {
    jiff::Timestamp::now().to_string()
}

fn temp_path(folder: &Path) -> PathBuf {
    folder.join(format!(
        ".harnessui-voice-owner.{}.tmp",
        uuid::Uuid::new_v4().simple()
    ))
}

fn sweep_stray_temps(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with(".harnessui-voice-owner.") && s.ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn write_and_sync(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Checks ownership of `folder` and claims it exclusively when no mark exists yet.
/// Never overwrites an existing mark. Returns `Unclaimed` if `folder` does not exist or cannot be
/// written.
pub fn claim_or_check_sync(folder: &Path, my_id: &str) -> VoiceFolderOwner {
    match read_mark(folder) {
        ReadMark::Valid(m) if m.install == my_id => {
            return VoiceFolderOwner {
                state: OwnerState::Ours,
                since: Some(m.since),
            };
        }
        ReadMark::Valid(m) => {
            return VoiceFolderOwner {
                state: OwnerState::Other,
                since: Some(m.since),
            };
        }
        ReadMark::Damaged => {
            return VoiceFolderOwner {
                state: OwnerState::Other,
                since: None,
            };
        }
        ReadMark::Missing => {}
    }

    if !folder.is_dir() {
        return VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        };
    }

    sweep_stray_temps(folder);
    let mark = OwnerMark {
        install: my_id.to_owned(),
        app: APP_TAG.to_owned(),
        since: now_rfc3339(),
        taken_over: false,
    };
    let Ok(bytes) = serde_json::to_vec_pretty(&mark) else {
        return VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        };
    };

    let tmp = temp_path(folder);
    let target = folder.join(MARK_FILE);
    if write_and_sync(&tmp, &bytes).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        };
    }

    // Exclusive create via hard_link (atomic on APFS, ext4, NTFS); fall back to create_new on
    // filesystems without hard links (exFAT, FAT32, some network/sync folders).
    let link_res = std::fs::hard_link(&tmp, &target);
    let _ = std::fs::remove_file(&tmp);

    match link_res {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(_) => {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
            {
                Ok(mut f) => {
                    if f.write_all(&bytes).is_err() || f.sync_all().is_err() {
                        return VoiceFolderOwner {
                            state: OwnerState::Unclaimed,
                            since: None,
                        };
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => {
                    return VoiceFolderOwner {
                        state: OwnerState::Unclaimed,
                        since: None,
                    };
                }
            }
        }
    }

    // Always read back to confirm who won any race.
    match read_mark(folder) {
        ReadMark::Valid(m) if m.install == my_id => VoiceFolderOwner {
            state: OwnerState::Ours,
            since: Some(m.since),
        },
        ReadMark::Valid(m) => VoiceFolderOwner {
            state: OwnerState::Other,
            since: Some(m.since),
        },
        ReadMark::Damaged | ReadMark::Missing => VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        },
    }
}

/// Intentionally takes over `folder` for this install (`voice_use_folder_here`) via atomic rename
/// and reads the mark back. A folder that is not there is refused.
pub fn take_over_sync(folder: &Path, my_id: &str) -> AppResult<VoiceFolderOwner> {
    if !folder.is_dir() {
        return Err(super::errors::folder_missing());
    }
    sweep_stray_temps(folder);
    let mark = OwnerMark {
        install: my_id.to_owned(),
        app: APP_TAG.to_owned(),
        since: now_rfc3339(),
        taken_over: true,
    };
    let bytes = serde_json::to_vec_pretty(&mark).map_err(AppError::internal)?;
    let tmp = temp_path(folder);
    let target = folder.join(MARK_FILE);
    let res = write_and_sync(&tmp, &bytes).and_then(|()| std::fs::rename(&tmp, &target));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::new(
            "io_error",
            "The Voice folder could not be claimed.",
            "Check that this folder is writable and try again.",
            "take_over_sync failed",
        ));
    }
    match read_mark(folder) {
        ReadMark::Valid(m) if m.install == my_id => Ok(VoiceFolderOwner {
            state: OwnerState::Ours,
            since: Some(m.since),
        }),
        _ => Err(AppError::new(
            "io_error",
            "The Voice folder ownership mark could not be verified.",
            "Check that this folder is writable and try again.",
            "take_over_sync read-back mismatch",
        )),
    }
}

/// Async wrapper around [`claim_or_check_sync`]. The app's own default folder `default` is made
/// first when it is not there; a chosen one that is missing never is ([`ready_root`]).
pub async fn claim_or_check(store: &Store, folder: &Path, default: &Path) -> VoiceFolderOwner {
    let Ok(id) = install_id(store).await else {
        return VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        };
    };
    let (folder, default) = (folder.to_path_buf(), default.to_path_buf());
    tokio::task::spawn_blocking(move || {
        // One that could not be made is not there, which the check answers.
        let _ = ready_root(&folder, &default, AppError::internal);
        claim_or_check_sync(&folder, &id)
    })
    .await
    .unwrap_or(VoiceFolderOwner {
        state: OwnerState::Unclaimed,
        since: None,
    })
}

/// Async wrapper around [`take_over_sync`]; the folder is made ready as [`claim_or_check`] does.
pub async fn take_over(
    store: &Store,
    folder: &Path,
    default: &Path,
) -> AppResult<VoiceFolderOwner> {
    let id = install_id(store).await?;
    let (folder, default) = (folder.to_path_buf(), default.to_path_buf());
    tokio::task::spawn_blocking(move || {
        ready_root(&folder, &default, AppError::internal)?;
        take_over_sync(&folder, &id)
    })
    .await
    .map_err(AppError::internal)?
}

/// How the sweeps of `folder`, which is ours, treat files no row names: as `mode` says, but never
/// deleted in a folder taken over from another copy, nor in one whose mark cannot be read now.
fn sweep_mode_in(folder: &Path, mode: &SweepMode) -> SweepMode {
    if *mode != SweepMode::Delete {
        return mode.clone();
    }
    let since = match read_mark(folder) {
        ReadMark::Valid(mark) if !mark.taken_over => return SweepMode::Delete,
        // One folder for all that is moved after one takeover, named by its time.
        ReadMark::Valid(mark) => mark.since.parse().unwrap_or(jiff::Timestamp::UNIX_EPOCH),
        ReadMark::Damaged | ReadMark::Missing => jiff::Timestamp::now(),
    };
    SweepMode::SetAside(format!(
        "set-aside-{}",
        crate::set_aside::stamp_utc(since.as_millisecond())
    ))
}

/// How the start-up sweeps of the Voice folder run ([`sweep_mode_in`]), or `None` when they must
/// not run because this install does not own the folder now: a one-time `mode` still has to be
/// kept for the start at which they do.
pub async fn sweep_mode_at_start(
    store: &Store,
    default_folder: &Path,
    mode: &SweepMode,
) -> Option<SweepMode> {
    let folder = super::clips::voice_folder(store, default_folder).await;
    let owner = claim_or_check(store, &folder, default_folder).await;
    if owner.state != OwnerState::Ours {
        tracing::info!(
            state = ?owner.state,
            "skipping Voice folder sweeps because this install does not own the folder"
        );
        return None;
    }
    let mode = mode.clone();
    tokio::task::spawn_blocking(move || sweep_mode_in(&folder, &mode))
        .await
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fresh_folder_is_claimed_and_other_install_is_never_overwritten() {
        let store_a = Store::open_in_memory().unwrap();
        let store_b = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();

        let a = claim_or_check(&store_a, dir.path(), dir.path()).await;
        assert_eq!(a.state, OwnerState::Ours);
        assert!(a.since.is_some());

        // Second install sees Other and leaves the first install's mark untouched.
        let b = claim_or_check(&store_b, dir.path(), dir.path()).await;
        assert_eq!(b.state, OwnerState::Other);
        assert_eq!(b.since, a.since);

        let a_again = claim_or_check(&store_a, dir.path(), dir.path()).await;
        assert_eq!(a_again.state, OwnerState::Ours);

        // Explicit takeover replaces the mark.
        let taken = take_over(&store_b, dir.path(), dir.path()).await.unwrap();
        assert_eq!(taken.state, OwnerState::Ours);
        let a_after = claim_or_check(&store_a, dir.path(), dir.path()).await;
        assert_eq!(a_after.state, OwnerState::Other);
    }

    #[tokio::test]
    async fn damaged_mark_counts_as_other_and_never_overwrites() {
        let store = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MARK_FILE), b"{not valid json").unwrap();

        let owner = claim_or_check(&store, dir.path(), dir.path()).await;
        assert_eq!(owner.state, OwnerState::Other);
        assert_eq!(owner.since, None);
        // Damaged mark was not overwritten.
        assert_eq!(
            std::fs::read(dir.path().join(MARK_FILE)).unwrap(),
            b"{not valid json"
        );
    }

    /// A chosen folder that is not there (its drive is not connected) is not made again; only the
    /// app's own default folder is made.
    #[tokio::test]
    async fn a_missing_chosen_folder_is_not_made_again() {
        let store = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let default = dir.path().join("home/voice");
        let chosen = dir.path().join("drive/voice");

        let owner = claim_or_check(&store, &chosen, &default).await;
        assert_eq!(owner.state, OwnerState::Unclaimed);
        let refused = take_over(&store, &chosen, &default).await.unwrap_err();
        assert_eq!(refused.code, super::super::errors::FOLDER_MISSING);
        assert!(!dir.path().join("drive").exists());

        let owner = claim_or_check(&store, &default, &default).await;
        assert_eq!(owner.state, OwnerState::Ours);
        assert!(default.join(MARK_FILE).is_file());
    }

    /// An id that cannot be read now is not "no id": a new one would be saved over it.
    #[tokio::test]
    async fn an_unreadable_install_id_is_an_error_and_not_a_new_id() {
        assert!(saved_id(Err(store::StoreError::Closed)).is_err());
        assert_eq!(saved_id(Ok(None)).unwrap(), None);
        assert_eq!(saved_id(Ok(Some(serde_json::json!(7)))).unwrap(), None);
        assert_eq!(saved_id(Ok(Some("no id".into()))).unwrap(), None);

        let store = Store::open_in_memory().unwrap();
        let id = install_id(&store).await.unwrap();
        assert_eq!(install_id(&store).await.unwrap(), id);
        let read = store.get_setting(INSTALL_ID_KEY).await;
        assert_eq!(saved_id(read).unwrap(), Some(id));
    }

    /// A clip and a voice in `folder` that no row names, long unchanged. Answers their files.
    fn unowned_files(folder: &Path) -> [PathBuf; 2] {
        let id = uuid::Uuid::new_v4();
        let files = [
            folder.join(format!("clips/2026-12/{id}.wav")),
            folder.join(format!("voices/{id}/reference.wav")),
        ];
        for path in &files {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"sound").unwrap();
            let then = std::time::SystemTime::now() - std::time::Duration::from_secs(20 * 60);
            let file = std::fs::File::options().write(true).open(path).unwrap();
            file.set_modified(then).unwrap();
        }
        files
    }

    /// The files under `folder`'s one set-aside folder.
    fn set_aside_in(folder: &Path) -> PathBuf {
        let mut found = std::fs::read_dir(folder)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("set-aside-"))
            .map(|e| e.path());
        let one = found.next().expect("a set-aside folder");
        assert_eq!(found.next(), None);
        one
    }

    /// The Voice folder's sweeps as `lib.rs` runs them at start-up. Answers whether they ran.
    async fn sweep_at_start(
        store: &Store,
        default: &Path,
        started: std::time::SystemTime,
        mode: &SweepMode,
    ) -> bool {
        let Some(mode) = sweep_mode_at_start(store, default, mode).await else {
            return false;
        };
        super::super::clips::sweep_with_mode(store, default, started, &mode)
            .await
            .unwrap();
        super::super::voices::sweep_orphans_with_mode(store, default, &mode).await;
        true
    }

    /// Files another copy made in a folder this one took over are moved aside, at every start
    /// (that copy may still write there); in a folder that was always ours they are removed.
    #[tokio::test]
    async fn a_folder_taken_over_never_loses_the_other_copys_files() {
        let (other, store) = (
            Store::open_in_memory().unwrap(),
            Store::open_in_memory().unwrap(),
        );
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        let started = std::time::SystemTime::now();
        claim_or_check(&other, folder, folder).await;
        let theirs = unowned_files(folder);

        // Not ours: nothing is touched, and the caller hears that no sweep ran.
        assert!(!sweep_at_start(&store, folder, started, &SweepMode::Delete).await);
        assert!(theirs.iter().all(|path| path.is_file()));

        take_over(&store, folder, folder).await.unwrap();
        assert!(sweep_at_start(&store, folder, started, &SweepMode::Delete).await);
        let later = unowned_files(folder);
        assert!(sweep_at_start(&store, folder, started, &SweepMode::Delete).await);
        let aside = set_aside_in(folder);
        for path in theirs.iter().chain(&later) {
            assert!(!path.exists());
            assert!(aside.join(path.strip_prefix(folder).unwrap()).is_file());
        }

        let own = tempfile::tempdir().unwrap();
        let left = unowned_files(own.path());
        assert!(sweep_at_start(&store, own.path(), started, &SweepMode::Delete).await);
        assert!(left.iter().all(|path| !path.exists()));
    }

    /// After the database was replaced, a start whose Voice folder is not there has not swept:
    /// the one-time set-aside mode is still wanted at the next start.
    #[tokio::test]
    async fn a_start_without_the_voice_folder_has_not_swept() {
        let store = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let chosen = dir.path().join("drive");
        let prefs = super::super::prefs::VoicePrefs {
            folder: Some(chosen.to_string_lossy().into_owned()),
            ..Default::default()
        };
        // It is there when it is chosen, and not at the start.
        std::fs::create_dir(&chosen).unwrap();
        super::super::prefs::save(&store, &prefs).await.unwrap();
        std::fs::remove_dir(&chosen).unwrap();
        let default = dir.path().join("home");
        let started = std::time::SystemTime::now();
        let mode = SweepMode::SetAside("set-aside-20261216-091500".into());
        assert!(!sweep_at_start(&store, &default, started, &mode).await);
        assert!(!chosen.exists());

        std::fs::create_dir_all(&chosen).unwrap();
        let files = unowned_files(&chosen);
        assert!(sweep_at_start(&store, &default, started, &mode).await);
        for path in &files {
            let kept = chosen.join("set-aside-20261216-091500");
            assert!(kept.join(path.strip_prefix(&chosen).unwrap()).is_file());
        }
    }

    #[test]
    fn install_id_is_not_on_plain_settings_allow_list() {
        let models_cmd = include_str!("../models_cmd.rs");
        assert!(
            !models_cmd.contains(INSTALL_ID_KEY),
            "voiceInstallId must never be in the plain settings allow-list (D8.3a)"
        );
    }
}
