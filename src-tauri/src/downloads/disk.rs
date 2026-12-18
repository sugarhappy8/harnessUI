//! Disk-space validation before starting or resuming a download (0.3.0 F5).

use std::path::{Path, PathBuf};

use super::*;

// ---- 0.3.0 (F5): room on the disk before a download starts ----------------------------
//
// Every download is checked here, whatever it fetches, when it is recorded and when it is
// resumed: before, a chat model's was never checked, and filled the disk near its end.
// Studio still makes its own check first where it plans a download (`studio_disk_too_small`:
// a model's parts, a LoRA, a weights file), without the margin or the other downloads.

/// What a download leaves free on the volume it writes to, besides the bytes it still
/// fetches: 1 GiB (1,073,741,824 bytes).
pub(super) const SPACE_MARGIN_BYTES: u64 = 1 << 30;

/// The disk as the check before a download reads it ([`check_room`]); given, so a test can
/// fill it. [`Disk::system`] is the computer's own.
pub(super) struct Disk<'a> {
    /// The free bytes for this user on the volume that holds a path; `None` when the system
    /// does not say.
    pub(super) free: &'a (dyn Fn(&Path) -> Option<u64> + Send + Sync),
    /// The volume that holds a path, the same for two paths on one volume ([`volume_of`]);
    /// `None` when it is not known.
    pub(super) volume: &'a (dyn Fn(&Path) -> Option<String> + Send + Sync),
    /// The models folder, which names the place of a file inside it ([`place_name`]).
    pub(super) models_dir: &'a Path,
}

impl<'a> Disk<'a> {
    /// The computer's own disks, with the models folder at `models_dir`.
    pub(super) fn system(models_dir: &'a Path) -> Self {
        Self {
            free: &reverse::diskspace::free_bytes,
            volume: &volume_of,
            models_dir,
        }
    }
}

#[cfg(test)]
impl Disk<'static> {
    /// A disk the system says nothing about: nothing is refused for want of room.
    pub(super) fn unread() -> Self {
        Self {
            free: &|_| None,
            volume: &|_| None,
            models_dir: Path::new(""),
        }
    }
}

/// The volume that holds `path`: on Windows its drive ([`windows_drive`]), elsewhere the
/// device number of the path, or of its nearest folder that exists.
pub(super) fn volume_of(path: &Path) -> Option<String> {
    if cfg!(windows) {
        return windows_drive(&path.to_string_lossy());
    }
    device_of(path)
}

#[cfg(unix)]
fn device_of(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let existing = path.ancestors().find(|p| p.exists())?;
    let meta = std::fs::metadata(existing).ok()?;
    Some(meta.dev().to_string())
}

#[cfg(not(unix))]
fn device_of(_path: &Path) -> Option<String> {
    None
}

/// The drive a Windows path is on, as a person knows it: `C:` (for `\\?\C:\…` too), or a
/// shared folder's `\\server\share` (for `\\?\UNC\server\share\…` too); `/` separates as `\`
/// does. `None` for any other path.
pub(super) fn windows_drive(path: &str) -> Option<String> {
    let path = path.replace('/', "\\");
    let path = path.as_str();
    let share = |rest: &str| {
        let mut names = rest.split('\\').filter(|name| !name.is_empty());
        let (server, share) = (names.next()?, names.next()?);
        Some(format!(r"\\{server}\{share}"))
    };
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        return share(rest);
    }
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    if let Some(rest) = path.strip_prefix(r"\\") {
        return share(rest);
    }
    let mut chars = path.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            Some(format!("{}:", letter.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// How [`no_room`] names the place a download writes to: on Windows its drive, which is its
/// volume (`C:`); elsewhere the folder, as it is (the app shortens no path): the models
/// folder for a file inside it, else the file's own folder (an image file next to a model
/// added from elsewhere).
pub(super) fn place_name(volume: &str, dest: &Path, models_dir: &Path, windows: bool) -> String {
    if windows {
        return volume.to_string();
    }
    let in_models = inside_by(
        &dest.to_string_lossy(),
        &models_dir.to_string_lossy(),
        false,
    );
    let folder = if in_models {
        models_dir
    } else {
        dest.parent().unwrap_or(dest)
    };
    folder.display().to_string()
}

/// A download refused before anything is recorded because it will not fit. `needs`: the
/// bytes it still fetches and [`SPACE_MARGIN_BYTES`]; `free`: what its volume has left for it;
/// `place`: the volume as a person knows it ([`place_name`]). The sizes are shown as download
/// sizes are (`models::fit::gb`), what it needs rounded up and what is free rounded down to
/// the tenth of a gigabyte shown, so the sentence never reads as if it fitted.
pub(super) fn no_room(needs: u64, free: u64, place: &str, details: String) -> AppError {
    const TENTH_GB: u64 = 100_000_000;
    let needs = models::fit::gb(needs.div_ceil(TENTH_GB).saturating_mul(TENTH_GB));
    let free = models::fit::gb(free / TENTH_GB * TENTH_GB);
    AppError::new(
        "disk_full",
        format!("Not enough disk space: this needs {needs} and {free} is free on {place}."),
        "Free some space, then try again.",
        details,
    )
}

/// A file of a download, and the bytes of it still to fetch.
pub(super) type ToFetch = (PathBuf, u64);

/// The bytes of `spec` still to fetch to `dest`, as its task fetches it
/// (`download_file_checked`): none of a file already there whole that can be checked (it is
/// checked, not fetched), else its size less the partial file the fetch goes on from. A size
/// Hugging Face did not give is 0 and adds nothing: the check is made with the sizes known.
pub(super) fn bytes_to_fetch(spec: &FileSpec, dest: &Path) -> u64 {
    if spec.sha256.is_some() && file_whole(dest, spec.size) {
        return 0;
    }
    spec.size.saturating_sub(resumable_bytes(dest, spec))
}

/// What a new download of `files` still fetches ([`bytes_to_fetch`]).
pub(super) fn files_to_fetch(files: &[(FileSpec, PathBuf)]) -> Vec<ToFetch> {
    files
        .iter()
        .map(|(spec, dest)| (dest.clone(), bytes_to_fetch(spec, dest)))
        .collect()
}

/// The file a group's row downloads, as its task asks for it.
pub(super) fn row_spec(meta: &GroupMeta, row: &store::Download) -> FileSpec {
    FileSpec {
        repo: row.repo.clone(),
        commit: row_commit(meta, &row.repo, &row.file),
        path: row.file.clone(),
        size: row.size_bytes,
        sha256: (!row.sha256.is_empty()).then(|| row.sha256.clone()),
    }
}

/// What the recorded group `group` still fetches, from its rows among `rows`: nothing of a
/// file the group is done with ([`file_done`]), else [`bytes_to_fetch`]. Nothing at all when
/// its metadata does not read (its files' revisions are in it).
pub(super) async fn group_to_fetch(
    store: &store::Store,
    rows: &[store::Download],
    group: &str,
) -> Vec<ToFetch> {
    let meta: Option<GroupMeta> = store.get_setting(&meta_key(group)).await.ok().flatten();
    let Some(meta) = meta else {
        return Vec::new();
    };
    rows.iter()
        .filter(|r| r.group_id == group)
        .map(|row| {
            let dest = PathBuf::from(&row.dest_path);
            let bytes = if file_done(row, file_whole(&dest, row.size_bytes)) {
                0
            } else {
                bytes_to_fetch(&row_spec(&meta, row), &dest)
            };
            (dest, bytes)
        })
        .collect()
}

/// Refuses a download that will not fit ([`no_room`]). For each volume its files go to: the
/// bytes it still fetches there (`mine`) and [`SPACE_MARGIN_BYTES`], against the volume's free
/// space less what the downloads that are going still fetch there (`going`), so two downloads
/// started one after the other cannot both take the room only one has. Nothing is refused on
/// a guess: a volume that is not known, or whose free space the system does not say, is not
/// checked, nor is one this download fetches nothing to.
pub(super) fn check_room(disk: &Disk<'_>, mine: &[ToFetch], going: &[ToFetch]) -> AppResult<()> {
    let volumes = |files: &[ToFetch]| -> Vec<(Option<String>, u64)> {
        files
            .iter()
            .map(|(dest, bytes)| ((disk.volume)(dest), *bytes))
            .collect()
    };
    let on = |files: &[(Option<String>, u64)], volume: &str| -> u64 {
        files
            .iter()
            .filter(|(v, _)| v.as_deref() == Some(volume))
            .fold(0, |sum, (_, bytes)| sum.saturating_add(*bytes))
    };
    let (mine_on, going_on) = (volumes(mine), volumes(going));
    let mut checked: Vec<&str> = Vec::new();
    for ((dest, _), (volume, _)) in mine.iter().zip(&mine_on) {
        let Some(volume) = volume.as_deref() else {
            continue;
        };
        if checked.contains(&volume) {
            continue;
        }
        checked.push(volume);
        let to_fetch = on(&mine_on, volume);
        if to_fetch == 0 {
            continue;
        }
        let Some(free) = (disk.free)(dest) else {
            continue;
        };
        let needs = to_fetch.saturating_add(SPACE_MARGIN_BYTES);
        let others = on(&going_on, volume);
        let left = free.saturating_sub(others);
        if needs > left {
            let place = place_name(volume, dest, disk.models_dir, cfg!(windows));
            let details = format!(
                "to fetch: {to_fetch} bytes; kept free: {SPACE_MARGIN_BYTES} bytes; free: {free} \
                 bytes; downloads that are going still fetch: {others} bytes"
            );
            return Err(no_room(needs, left, &place, details));
        }
    }
    Ok(())
}
