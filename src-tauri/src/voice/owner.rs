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
//! (`voice_use_folder_here`) replaces the mark on purpose via atomic rename.

use std::io::Write;
use std::path::{Path, PathBuf};

use rand::Rng as _;
use serde::{Deserialize, Serialize};
use store::Store;

use crate::error::{AppError, AppResult};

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
}

/// Result of reading an existing mark file without mutating the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ReadMark {
    Missing,
    Valid(OwnerMark),
    Damaged,
}

/// Returns this install's 32-hex random id, generating and persisting it once if missing.
pub async fn install_id(store: &Store) -> AppResult<String> {
    if let Ok(Some(existing)) = store.get_setting::<String>(INSTALL_ID_KEY).await
        && is_valid_id(&existing)
    {
        return Ok(existing);
    }
    let mut raw = [0u8; 16];
    rand::rng().fill(&mut raw);
    let mut id = String::with_capacity(32);
    for b in raw {
        use std::fmt::Write as _;
        let _ = write!(&mut id, "{b:02x}");
    }
    let _ = store.set_setting(INSTALL_ID_KEY, &id).await;
    Ok(id)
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

    if !folder.is_dir() && std::fs::create_dir_all(folder).is_err() {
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
/// and reads the mark back.
pub fn take_over_sync(folder: &Path, my_id: &str) -> AppResult<VoiceFolderOwner> {
    if !folder.is_dir() {
        std::fs::create_dir_all(folder)
            .map_err(|_| AppError::bad_request("Pick an existing folder."))?;
    }
    sweep_stray_temps(folder);
    let mark = OwnerMark {
        install: my_id.to_owned(),
        app: APP_TAG.to_owned(),
        since: now_rfc3339(),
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

/// Async wrapper around [`claim_or_check_sync`].
pub async fn claim_or_check(store: &Store, folder: &Path) -> VoiceFolderOwner {
    let Ok(id) = install_id(store).await else {
        return VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        };
    };
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || claim_or_check_sync(&folder, &id))
        .await
        .unwrap_or(VoiceFolderOwner {
            state: OwnerState::Unclaimed,
            since: None,
        })
}

/// Async wrapper around [`take_over_sync`].
pub async fn take_over(store: &Store, folder: &Path) -> AppResult<VoiceFolderOwner> {
    let id = install_id(store).await?;
    let folder = folder.to_path_buf();
    tokio::task::spawn_blocking(move || take_over_sync(&folder, &id))
        .await
        .map_err(AppError::internal)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fresh_folder_is_claimed_and_other_install_is_never_overwritten() {
        let store_a = Store::open_in_memory().unwrap();
        let store_b = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();

        let a = claim_or_check(&store_a, dir.path()).await;
        assert_eq!(a.state, OwnerState::Ours);
        assert!(a.since.is_some());

        // Second install sees Other and leaves the first install's mark untouched.
        let b = claim_or_check(&store_b, dir.path()).await;
        assert_eq!(b.state, OwnerState::Other);
        assert_eq!(b.since, a.since);

        let a_again = claim_or_check(&store_a, dir.path()).await;
        assert_eq!(a_again.state, OwnerState::Ours);

        // Explicit takeover replaces the mark.
        let taken = take_over(&store_b, dir.path()).await.unwrap();
        assert_eq!(taken.state, OwnerState::Ours);
        let a_after = claim_or_check(&store_a, dir.path()).await;
        assert_eq!(a_after.state, OwnerState::Other);
    }

    #[tokio::test]
    async fn damaged_mark_counts_as_other_and_never_overwrites() {
        let store = Store::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(MARK_FILE), b"{not valid json").unwrap();

        let owner = claim_or_check(&store, dir.path()).await;
        assert_eq!(owner.state, OwnerState::Other);
        assert_eq!(owner.since, None);
        // Damaged mark was not overwritten.
        assert_eq!(
            std::fs::read(dir.path().join(MARK_FILE)).unwrap(),
            b"{not valid json"
        );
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
