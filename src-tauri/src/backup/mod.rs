//! Full backup and staged restore (0.6.5 C2 step 2).
//!
//! - [`format`]: archive format, strict entry validation, inspect command, pending-restore plan.
//! - [`write`]: creating a `.zip` backup and computing the gallery overview.
//! - [`restore`]: staging a verified restore into `restore-pending` and restarting.
//! - [`apply`]: journaled startup apply before the database opens.

pub mod apply;
pub mod format;
pub mod restore;
pub mod write;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::AppError;

/// An inspect token stays valid for 10 minutes.
pub const TOKEN_TTL: Duration = Duration::from_secs(600);

/// Starts the name of the temporary database copy a backup is made from (in `<data>/backups`).
pub(crate) const BACKUP_COPY_PREFIX: &str = ".backup-";
/// Starts the name of the temporary copy of the current database that staging a restore reads.
pub(crate) const CURRENT_COPY_PREFIX: &str = ".restore-cur-";

struct HeldInspect {
    token: String,
    path: PathBuf,
    created: Instant,
}

/// Shared state preventing concurrent backup/restore operations and holding the last
/// inspected backup path behind an opaque token so the window never sends raw file paths.
#[derive(Default)]
pub struct BackupState {
    busy: Arc<tokio::sync::Mutex<()>>,
    inspected: Mutex<Option<HeldInspect>>,
}

impl BackupState {
    /// Attempts to claim the exclusive backup/restore lock without waiting.
    pub fn try_lock(&self) -> Result<tokio::sync::OwnedMutexGuard<()>, AppError> {
        self.busy.clone().try_lock_owned().map_err(|_| {
            AppError::new(
                "backup_busy",
                "A backup or restore is already running.",
                "Wait until it finishes, then try again.",
                String::new(),
            )
        })
    }

    /// Stores `path` under a fresh random token, replacing any previous inspected path.
    pub fn issue_token(&self, path: PathBuf, now: Instant) -> String {
        let token = uuid::Uuid::new_v4().to_string();
        if let Ok(mut guard) = self.inspected.lock() {
            *guard = Some(HeldInspect {
                token: token.clone(),
                path,
                created: now,
            });
        }
        token
    }

    /// Validates `token` against the currently held inspect entry and TTL, returning its path.
    pub fn resolve_token(&self, token: &str, now: Instant) -> Result<PathBuf, AppError> {
        let mut guard = self.inspected.lock().unwrap_or_else(|e| e.into_inner());
        let Some(held) = guard.as_ref() else {
            return Err(token_expired_error());
        };
        if held.token != token {
            return Err(token_expired_error());
        }
        if now.saturating_duration_since(held.created) > TOKEN_TTL {
            *guard = None;
            return Err(token_expired_error());
        }
        Ok(held.path.clone())
    }

    /// Clears the held inspect token once a restore has finished staging.
    pub fn clear_token(&self) {
        if let Ok(mut guard) = self.inspected.lock() {
            *guard = None;
        }
    }
}

pub(crate) fn token_expired_error() -> AppError {
    AppError::new(
        "backup_token",
        "Choose the backup again.",
        "Open Restore from a backup and pick the file again.",
        String::new(),
    )
}

/// Formats a SHA-256 digest slice as lowercase hex.
pub(crate) fn digest_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Formats the current UTC timestamp as `YYYYMMDD-HHMMSS` for temp/leftover directory names.
pub(crate) fn utc_stamp() -> String {
    let z = jiff::Timestamp::now().to_zoned(jiff::tz::TimeZone::UTC);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        z.year(),
        z.month(),
        z.day(),
        z.hour(),
        z.minute(),
        z.second(),
    )
}
