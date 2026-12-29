//! 0.6.5 A1.5c: set-aside mode after the database file is replaced (recovery from a copy,
//! starting fresh, or restoring a backup).
//!
//! Instead of deleting files that no row in the replaced database owns (Voice clips, custom
//! voices, Studio added pictures, and undo checkpoints), startup sweeps move them into a
//! sibling `set-aside-YYYYMMDD-HHMMSS` folder so nothing is silently lost.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const REPLACED_FILE: &str = "replaced.json";
const CHECKPOINTS_DIR: &str = "checkpoints";
const CHECKPOINTS_SET_ASIDE_PREFIX: &str = "checkpoints.set-aside-";

/// Why the database file was replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplacedWhy {
    Copy,
    Fresh,
    Restore,
}

/// Persisted in `<data>/replaced.json` right before `app.db` is swapped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplacedMarker {
    /// Unix milliseconds when the replacement happened.
    pub at: i64,
    /// UTC stamp formatted `YYYYMMDD-HHMMSS` used in folder names.
    pub stamp: String,
    /// Reason for replacement.
    pub why: ReplacedWhy,
}

impl ReplacedMarker {
    /// Folder name under each data root (`set-aside-YYYYMMDD-HHMMSS`).
    pub fn folder_name(&self) -> String {
        format!("set-aside-{}", self.stamp)
    }

    pub fn sweep_mode(&self) -> SweepMode {
        SweepMode::SetAside(self.folder_name())
    }
}

/// How startup orphan sweeps treat files no database row references.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SweepMode {
    /// Normal run: delete orphaned files as usual.
    #[default]
    Delete,
    /// After a database replacement: move orphaned files into `<root>/<folder_name>/...`.
    SetAside(String),
}

/// Formats Unix milliseconds as `YYYYMMDD-HHMMSS` in UTC.
pub fn stamp_utc(now_ms: i64) -> String {
    let ts = jiff::Timestamp::from_millisecond(now_ms).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    ts.strftime("%Y%m%d-%H%M%S").to_string()
}

fn replaced_path(data_dir: &Path) -> PathBuf {
    data_dir.join(REPLACED_FILE)
}

/// Writes `<data>/replaced.json` atomically.
pub fn write_replaced(
    data_dir: &Path,
    why: ReplacedWhy,
    now_ms: i64,
) -> std::io::Result<ReplacedMarker> {
    std::fs::create_dir_all(data_dir)?;
    let marker = ReplacedMarker {
        at: now_ms,
        stamp: stamp_utc(now_ms),
        why,
    };
    let bytes = serde_json::to_vec(&marker).map_err(std::io::Error::other)?;
    let path = replaced_path(data_dir);
    let tmp = path.with_extension(format!("json.tmp.{}", uuid::Uuid::new_v4()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        use std::io::Write as _;
        f.write_all(&bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(marker)
}

/// Reads `<data>/replaced.json` if present and valid.
pub fn read_replaced(data_dir: &Path) -> Option<ReplacedMarker> {
    let bytes = std::fs::read(replaced_path(data_dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Removes `<data>/replaced.json` once every startup sweep has completed.
pub fn clear_replaced(data_dir: &Path) {
    let _ = std::fs::remove_file(replaced_path(data_dir));
}

/// Picks a unique non-existing path next to `candidate`, appending `-1`, `-2`, … before any
/// file extension.
fn unique_dest(candidate: PathBuf) -> PathBuf {
    if !candidate.exists() {
        return candidate;
    }
    let parent = candidate.parent().unwrap_or_else(|| Path::new("."));
    let file_name = candidate
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "item".into());
    let (stem, ext) = match file_name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() => (s.to_owned(), Some(e.to_owned())),
        _ => (file_name, None),
    };
    for i in 1u64..100_000 {
        let name = match &ext {
            Some(e) => format!("{stem}-{i}.{e}"),
            None => format!("{stem}-{i}"),
        };
        let try_path = parent.join(name);
        if !try_path.exists() {
            return try_path;
        }
    }
    parent.join(format!("{stem}-{}", uuid::Uuid::new_v4()))
}

/// Moves `path` (which must sit inside `root`) to `<root>/<folder_name>/<relative path>`,
/// creating parent directories and never overwriting an existing file or folder.
pub fn move_aside(path: &Path, root: &Path, folder_name: &str) -> std::io::Result<PathBuf> {
    let rel = path.strip_prefix(root).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path to set aside must sit inside its root folder",
        )
    })?;
    let target = unique_dest(root.join(folder_name).join(rel));
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::rename(path, &target)?;
    Ok(target)
}

/// Moves `<data>/checkpoints` to `<data>/checkpoints.set-aside-<stamp>` if it exists.
/// Placed beside `checkpoints/` (never inside it) so checkpoint pruning never touches it.
pub fn set_aside_checkpoints(data_dir: &Path, stamp: &str) -> std::io::Result<Option<PathBuf>> {
    let src = data_dir.join(CHECKPOINTS_DIR);
    if !src.exists() {
        return Ok(None);
    }
    let dest = unique_dest(data_dir.join(format!("{CHECKPOINTS_SET_ASIDE_PREFIX}{stamp}")));
    std::fs::rename(&src, &dest)?;
    Ok(Some(dest))
}

/// Undoes [`set_aside_checkpoints`], for a database that was not replaced after all.
pub fn put_back_checkpoints(data_dir: &Path, stamp: &str) {
    let set_aside = data_dir.join(format!("{CHECKPOINTS_SET_ASIDE_PREFIX}{stamp}"));
    let dest = data_dir.join(CHECKPOINTS_DIR);
    if set_aside.is_dir() && !dest.exists() {
        let _ = std::fs::rename(set_aside, dest);
    }
}

/// Parses a `YYYYMMDD-HHMMSS` prefix into Unix milliseconds in UTC.
fn parse_stamp_ms(raw: &str) -> Option<i64> {
    let stamp = raw.get(..15)?;
    let dt = jiff::civil::DateTime::strptime("%Y%m%d-%H%M%S", stamp).ok()?;
    let ts = dt.to_zoned(jiff::tz::TimeZone::UTC).ok()?.timestamp();
    Some(ts.as_millisecond())
}

/// Removes `checkpoints.set-aside-*` folders older than `tools::checkpoint::KEEP_MS` (30 days),
/// judged from the stamp in the folder name. Returns how many were removed.
pub fn remove_old_checkpoint_copies(data_dir: &Path, now_ms: i64) -> usize {
    let Ok(entries) = std::fs::read_dir(data_dir) else {
        return 0;
    };
    let keep_ms = tools::checkpoint::KEEP_MS;
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        let Some(rest) = name_str.strip_prefix(CHECKPOINTS_SET_ASIDE_PREFIX) else {
            continue;
        };
        let Some(created_ms) = parse_stamp_ms(rest) else {
            continue;
        };
        if now_ms.saturating_sub(created_ms) > keep_ms
            && std::fs::remove_dir_all(entry.path()).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn move_aside_never_overwrites() {
        let dir = TempDir::new().expect("dir");
        let root = dir.path();
        let clips = root.join("clips").join("2026-12");
        std::fs::create_dir_all(&clips).unwrap();
        let f = clips.join("a.wav");
        std::fs::write(&f, b"first").unwrap();
        let moved1 = move_aside(&f, root, "set-aside-20261216-120000").expect("move 1");
        assert!(moved1.ends_with("set-aside-20261216-120000/clips/2026-12/a.wav"));
        assert!(!f.exists());

        std::fs::write(&f, b"second").unwrap();
        let moved2 = move_aside(&f, root, "set-aside-20261216-120000").expect("move 2");
        assert_ne!(moved1, moved2);
        assert!(moved2.ends_with("a-1.wav"));
        assert_eq!(std::fs::read(&moved1).unwrap(), b"first");
        assert_eq!(std::fs::read(&moved2).unwrap(), b"second");
    }

    #[test]
    fn the_marker_round_trips_and_clears() {
        let dir = TempDir::new().expect("dir");
        let m = write_replaced(dir.path(), ReplacedWhy::Copy, 1_765_886_400_000).expect("write");
        assert_eq!(read_replaced(dir.path()), Some(m.clone()));
        assert_eq!(
            m.sweep_mode(),
            SweepMode::SetAside(format!("set-aside-{}", m.stamp))
        );
        clear_replaced(dir.path());
        assert_eq!(read_replaced(dir.path()), None);
    }

    #[test]
    fn set_aside_checkpoints_renames_the_folder() {
        let dir = TempDir::new().expect("dir");
        let cp = dir.path().join("checkpoints");
        std::fs::create_dir_all(cp.join("42")).unwrap();
        std::fs::write(cp.join("42").join("turn.json"), b"{}").unwrap();

        let moved = set_aside_checkpoints(dir.path(), "20261216-120000")
            .expect("rename")
            .expect("moved");
        assert!(!cp.exists());
        assert!(moved.join("42").join("turn.json").exists());
        assert_eq!(
            set_aside_checkpoints(dir.path(), "20261216-120000").expect("idempotent"),
            None
        );
    }

    #[test]
    fn old_set_aside_checkpoints_go_after_30_days() {
        let dir = TempDir::new().expect("dir");
        let now_ms = parse_stamp_ms("20261216-120000").expect("now");
        let old = dir.path().join("checkpoints.set-aside-20261101-120000");
        let recent = dir.path().join("checkpoints.set-aside-20261210-120000");
        let keep_other = dir.path().join("set-aside-20250101-000000");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&recent).unwrap();
        std::fs::create_dir_all(&keep_other).unwrap();

        let removed = remove_old_checkpoint_copies(dir.path(), now_ms);
        assert_eq!(removed, 1);
        assert!(!old.exists());
        assert!(recent.exists());
        assert!(keep_other.exists());
    }

    #[test]
    fn set_aside_folders_are_never_swept() {
        let dir = TempDir::new().expect("dir");
        let root = dir.path();
        let aside = root.join("set-aside-20261216-120000").join("clips");
        std::fs::create_dir_all(&aside).unwrap();
        let file = aside.join("keep.wav");
        std::fs::write(&file, b"audio").unwrap();
        assert_eq!(remove_old_checkpoint_copies(root, i64::MAX / 2), 0);
        assert!(file.exists());
    }
}
