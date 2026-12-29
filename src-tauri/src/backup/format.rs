//! Backup archive format, strict entry validation, inspect command, and pending-restore
//! plan types (0.6.5 C2.5a).

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use zip::CompressionMethod;

use crate::backup::BackupState;
use crate::error::{AppError, AppResult};

pub const FORMAT_VERSION: u32 = 1;
pub const MANIFEST_NAME: &str = "manifest.json";
pub const DB_ENTRY_NAME: &str = "app.db";
pub const MAX_ENTRIES: usize = 100_000;
pub const MAX_ENTRY_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// Room for a manifest that lists [`MAX_ENTRIES`] files, each with its path and hash.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;

const S_IFMT: u32 = 0o170_000;
const S_IFDIR: u32 = 0o040_000;
const S_IFLNK: u32 = 0o120_000;
const S_IFREG: u32 = 0o100_000;

/// Allowed attachment file extensions.
pub const ATTACHMENT_EXTS: &[&str] = &["png", "jpg", "gif", "webp", "pdf", "txt"];
/// Allowed Studio added-picture (`refs/`) file extensions.
pub const REF_EXTS: &[&str] = &["png", "jpg", "webp", "gif"];

/// JSON manifest written as `manifest.json` inside every backup `.zip`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    pub format: u32,
    pub app_version: String,
    pub schema: u32,
    pub created_at: String,
    pub chats: u32,
    pub voices: u32,
    pub includes_gallery: bool,
    pub gallery_root: Option<String>,
    pub files: Vec<ManifestFile>,
}

/// One non-manifest entry declared inside `manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestFile {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// Summary returned to the window after inspecting a backup archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub created_at: String,
    pub app_version: String,
    pub chats: u32,
    pub voices: u32,
    pub bytes: u64,
    pub includes_gallery: bool,
    pub too_new: bool,
}

/// Result of `backup_inspect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectResult {
    pub token: String,
    pub info: BackupInfo,
}

/// Plan written to `restore-pending/plan.json` by staging (`restore.rs`) and executed at
/// next startup by `apply.rs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestorePlan {
    pub backup_date: String,
    pub roots: Vec<PathBuf>,
    pub files: Vec<PlannedFile>,
    pub keys_to_remove: Vec<String>,
    pub report: RestoreReport,
}

/// One unpacked non-database file staged for placement by `apply.rs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedFile {
    /// Relative path inside `restore-pending/` (always forward slashes).
    pub name: String,
    /// Absolute destination path on this computer, verified to be under `RestorePlan::roots`.
    pub target: PathBuf,
    pub size: u64,
    pub sha256: String,
}

/// Full unshortened safety report stored in `RestorePlan`; shortened by `apply.rs` when
/// writing `StartNotice::FromBackup`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreReport {
    /// `(provider name, base_url as stored)` for providers new on this computer or whose address differs.
    pub new_services: Vec<(String, String)>,
    pub servers_off: Vec<String>,
    pub servers_keys: Vec<String>,
    pub keys_cleared: Vec<String>,
    pub folders_dropped: u32,
    pub paths_cleared: u32,
}

/// Verified manifest plus summary returned by [`validate_archive`].
#[derive(Debug, Clone)]
pub struct VerifiedArchive {
    pub manifest: BackupManifest,
    pub info: BackupInfo,
}

/// Errors returned while inspecting or validating a backup archive.
#[derive(Debug)]
pub enum InspectError {
    TooNew(BackupInfo),
    Broken(String),
    Io(std::io::Error),
}

impl std::fmt::Display for InspectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooNew(info) => {
                write!(f, "backup is from a newer version ({})", info.app_version)
            }
            Self::Broken(msg) => write!(f, "backup archive is invalid: {msg}"),
            Self::Io(err) => write!(f, "could not read backup archive: {err}"),
        }
    }
}

impl std::error::Error for InspectError {}

impl From<std::io::Error> for InspectError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl InspectError {
    pub fn into_app_error(self) -> AppError {
        match self {
            InspectError::TooNew(info) => AppError::new(
                "backup_too_new",
                "This backup was made by a newer version of harnessUI.",
                "Update harnessUI first, then restore this backup.",
                info.app_version,
            ),
            InspectError::Broken(detail) => AppError::new(
                "backup_broken",
                "This file is not a valid harnessUI backup or it is damaged.",
                "Choose another backup file.",
                detail,
            ),
            InspectError::Io(e) => AppError::new(
                "backup_broken",
                "Could not read the backup file.",
                "Check that the file is accessible and try again.",
                e.to_string(),
            ),
        }
    }
}

/// Returns `true` if `s` is 64 lowercase ASCII hex characters.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Returns `true` if `s` is 1..=64 ASCII letters, digits, or dashes.
pub fn is_voice_or_clip_stem(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Returns `true` if `s` looks like `YYYY-MM` (4 digits, `-`, 01..=12).
pub fn is_year_month(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 7 || b[4] != b'-' {
        return false;
    }
    let digits = b[..4].iter().chain(&b[5..]).all(|c| c.is_ascii_digit());
    if !digits {
        return false;
    }
    matches!(
        &s[5..],
        "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12"
    )
}

/// Returns `true` if `part` is a Windows reserved device name (with or without an extension).
pub fn is_windows_reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Validates common safety rules on an archive entry path and splits it into segments.
fn validate_common_path(name: &str) -> Result<Vec<&str>, String> {
    if name.is_empty() {
        return Err("empty entry name".into());
    }
    if name.starts_with('/') || name.ends_with('/') {
        return Err(format!("leading or trailing slash in {name:?}"));
    }
    if name.contains('\\') || name.contains('\0') {
        return Err(format!("forbidden character in {name:?}"));
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!("drive prefix in {name:?}"));
    }
    let parts: Vec<&str> = name.split('/').collect();
    for &part in &parts {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!("forbidden path segment in {name:?}"));
        }
        if part.len() > 255 {
            return Err(format!("path segment over 255 bytes in {name:?}"));
        }
        if part.contains(':') || part.chars().any(|c| c.is_control()) {
            return Err(format!("forbidden character in segment of {name:?}"));
        }
        if is_windows_reserved(part) {
            return Err(format!("Windows reserved name in {name:?}"));
        }
    }
    Ok(parts)
}

/// Validates a non-manifest entry path against the allowed backup shapes, gallery toggle,
/// and hash-as-name rules (for attachments and `gallery/refs/`).
pub fn validate_entry_shape(
    name: &str,
    sha256: &str,
    includes_gallery: bool,
) -> Result<(), String> {
    if !is_sha256_hex(sha256) {
        return Err(format!("invalid sha256 for {name:?}"));
    }
    let parts = validate_common_path(name)?;
    if name == DB_ENTRY_NAME {
        return Ok(());
    }
    match parts.as_slice() {
        ["voice", "voices", voice_id, "reference.wav"] => {
            if !is_voice_or_clip_stem(voice_id) {
                return Err(format!("invalid voice id in {name:?}"));
            }
            Ok(())
        }
        ["voice", "clips", ym, file] => {
            if !is_year_month(ym) {
                return Err(format!("invalid clip month folder in {name:?}"));
            }
            let Some(stem) = file.strip_suffix(".wav") else {
                return Err(format!("clip entry must end in .wav: {name:?}"));
            };
            if !is_voice_or_clip_stem(stem) {
                return Err(format!("invalid clip filename in {name:?}"));
            }
            Ok(())
        }
        ["attachments", file] => {
            let Some((stem, ext)) = file.rsplit_once('.') else {
                return Err(format!("attachment lacks extension: {name:?}"));
            };
            if !is_sha256_hex(stem) || !ATTACHMENT_EXTS.contains(&ext) {
                return Err(format!("invalid attachment name: {name:?}"));
            }
            if stem != sha256 {
                return Err(format!(
                    "attachment name does not match manifest sha256: {name:?}"
                ));
            }
            Ok(())
        }
        ["gallery", rest @ ..] => {
            if !includes_gallery {
                return Err(format!(
                    "gallery entry present while includes_gallery is false: {name:?}"
                ));
            }
            if rest.is_empty() || rest.len() > 8 {
                return Err(format!("invalid gallery path depth: {name:?}"));
            }
            for &part in rest {
                if part.starts_with('.') && part != ".thumbs" {
                    return Err(format!("hidden gallery path segment not allowed: {name:?}"));
                }
            }
            if let ["refs", file] = rest {
                let Some((stem, ext)) = file.rsplit_once('.') else {
                    return Err(format!("gallery ref lacks extension: {name:?}"));
                };
                if !is_sha256_hex(stem) || !REF_EXTS.contains(&ext) {
                    return Err(format!("invalid gallery ref name: {name:?}"));
                }
                if stem != sha256 {
                    return Err(format!(
                        "gallery ref name does not match manifest sha256: {name:?}"
                    ));
                }
            }
            Ok(())
        }
        _ => Err(format!("unexpected backup entry path: {name:?}")),
    }
}

/// Inspects a backup archive strictly (directory + `manifest.json` only, without unpacking
/// payload entries).
///
/// For `format > 1` or `schema > MIGRATIONS.len()`, returns `Ok(info)` with `info.too_new = true`
/// when `allow_too_new` is true (used by `inspect_backup`), or `Err(InspectError::TooNew(info))`
/// when `allow_too_new` is false (used by staging).
pub fn validate_archive(path: &Path, allow_too_new: bool) -> Result<VerifiedArchive, InspectError> {
    let file = std::fs::File::open(path)?;
    let archive_bytes = file.metadata()?.len();
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|e| InspectError::Broken(format!("not a valid zip file: {e}")))?;

    if zip.len() > MAX_ENTRIES {
        return Err(InspectError::Broken(format!(
            "too many entries ({} > {MAX_ENTRIES})",
            zip.len()
        )));
    }

    let mut seen_exact: HashSet<String> = HashSet::with_capacity(zip.len());
    let mut seen_lower: HashSet<String> = HashSet::with_capacity(zip.len());
    let mut zip_sizes: HashMap<String, u64> = HashMap::with_capacity(zip.len());
    let mut manifest_index: Option<usize> = None;

    for i in 0..zip.len() {
        let entry = zip
            .by_index_raw(i)
            .map_err(|e| InspectError::Broken(format!("unreadable zip entry #{i}: {e}")))?;
        if entry.encrypted() {
            return Err(InspectError::Broken(format!("encrypted entry #{i}")));
        }
        if !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ) {
            return Err(InspectError::Broken(format!(
                "unsupported compression on entry #{i}: {:?}",
                entry.compression()
            )));
        }
        let name = entry
            .name()
            .map_err(|e| InspectError::Broken(format!("invalid UTF-8 entry name: {e}")))?
            .into_owned();
        if entry.is_dir() || entry.is_symlink() {
            return Err(InspectError::Broken(format!(
                "directory or symlink entry not allowed: {name:?}"
            )));
        }
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & S_IFMT;
            if kind == S_IFDIR || kind == S_IFLNK || (kind != 0 && kind != S_IFREG) {
                return Err(InspectError::Broken(format!(
                    "non-regular unix mode {mode:#o} on {name:?}"
                )));
            }
        }
        validate_common_path(&name).map_err(InspectError::Broken)?;

        if !seen_exact.insert(name.clone()) {
            return Err(InspectError::Broken(format!("duplicate entry {name:?}")));
        }
        let lower = name.to_ascii_lowercase();
        if !seen_lower.insert(lower) {
            return Err(InspectError::Broken(format!(
                "case-colliding entry {name:?}"
            )));
        }

        let size = entry.size();
        if size > MAX_ENTRY_BYTES {
            return Err(InspectError::Broken(format!(
                "entry {name:?} exceeds 4 GiB limit ({size} bytes)"
            )));
        }
        if name == MANIFEST_NAME {
            if size > MAX_MANIFEST_BYTES {
                return Err(InspectError::Broken(format!(
                    "manifest.json exceeds 64 MiB ({size} bytes)"
                )));
            }
            manifest_index = Some(i);
        } else {
            zip_sizes.insert(name, size);
        }
    }

    let Some(m_idx) = manifest_index else {
        return Err(InspectError::Broken("manifest.json is missing".into()));
    };

    let manifest_bytes = {
        let mut entry = zip
            .by_index(m_idx)
            .map_err(|e| InspectError::Broken(format!("cannot read manifest.json: {e}")))?;
        let mut buf = Vec::new();
        (&mut entry)
            .take(MAX_MANIFEST_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| InspectError::Broken(format!("manifest.json read error: {e}")))?;
        if buf.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(InspectError::Broken(
                "manifest.json expands past 64 MiB".into(),
            ));
        }
        buf
    };

    let manifest: BackupManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|e| InspectError::Broken(format!("manifest.json is not valid JSON: {e}")))?;

    let latest_schema = store::latest_schema_version();
    let too_new = manifest.format > FORMAT_VERSION || manifest.schema > latest_schema;

    let info = BackupInfo {
        created_at: manifest.created_at.clone(),
        app_version: manifest.app_version.clone(),
        chats: manifest.chats,
        voices: manifest.voices,
        bytes: archive_bytes,
        includes_gallery: manifest.includes_gallery,
        too_new,
    };

    if too_new {
        if allow_too_new {
            return Ok(VerifiedArchive { manifest, info });
        }
        return Err(InspectError::TooNew(info));
    }

    if manifest.format != FORMAT_VERSION {
        return Err(InspectError::Broken(format!(
            "unsupported backup format {}",
            manifest.format
        )));
    }
    if manifest.schema == 0 {
        return Err(InspectError::Broken("manifest schema version is 0".into()));
    }
    if manifest.includes_gallery {
        let Some(root) = manifest.gallery_root.as_deref() else {
            return Err(InspectError::Broken(
                "includes_gallery is true without gallery_root".into(),
            ));
        };
        if root.trim().is_empty() {
            return Err(InspectError::Broken("empty gallery_root".into()));
        }
    }

    // Check 1-to-1 match between manifest.files and zip entries, plus shape rules.
    let mut manifest_by_name: HashMap<String, ManifestFile> =
        HashMap::with_capacity(manifest.files.len());
    for mf in &manifest.files {
        if mf.name == MANIFEST_NAME {
            return Err(InspectError::Broken(
                "manifest.json must not list itself".into(),
            ));
        }
        if mf.size > MAX_ENTRY_BYTES {
            return Err(InspectError::Broken(format!(
                "manifest entry {:?} exceeds 4 GiB",
                mf.name
            )));
        }
        validate_entry_shape(&mf.name, &mf.sha256, manifest.includes_gallery)
            .map_err(InspectError::Broken)?;
        if manifest_by_name
            .insert(mf.name.clone(), mf.clone())
            .is_some()
        {
            return Err(InspectError::Broken(format!(
                "duplicate manifest entry {:?}",
                mf.name
            )));
        }
        match zip_sizes.get(&mf.name) {
            Some(&zsize) if zsize == mf.size => {}
            Some(&zsize) => {
                return Err(InspectError::Broken(format!(
                    "size mismatch for {:?}: zip={zsize}, manifest={}",
                    mf.name, mf.size
                )));
            }
            None => {
                return Err(InspectError::Broken(format!(
                    "manifest entry {:?} missing from zip",
                    mf.name
                )));
            }
        }
    }

    if !manifest_by_name.contains_key(DB_ENTRY_NAME) {
        return Err(InspectError::Broken("app.db missing from manifest".into()));
    }

    for name in zip_sizes.keys() {
        if !manifest_by_name.contains_key(name) {
            return Err(InspectError::Broken(format!(
                "zip entry {name:?} is not listed in manifest.json"
            )));
        }
    }

    Ok(VerifiedArchive { manifest, info })
}

/// Inspects a backup `.zip` file at `path` (read-only directory + manifest check).
pub fn inspect_backup(path: &Path) -> Result<BackupInfo, InspectError> {
    validate_archive(path, true).map(|v| v.info)
}

/// Opens a native file picker for a `.zip` backup, inspects it, and returns an opaque token
/// alongside its summary (or `None` if the user cancelled the picker).
#[tauri::command]
pub async fn backup_inspect(
    window: tauri::WebviewWindow,
    app: AppHandle,
    backup_state: State<'_, BackupState>,
) -> AppResult<Option<InspectResult>> {
    crate::commands::only_main_window(window.label())?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose a harnessUI backup")
        .add_filter("Backup archive", &["zip"])
        .pick_file(move |p| {
            let _ = tx.send(p);
        });
    let Some(picked) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let check_path = path.clone();
    let info = tokio::task::spawn_blocking(move || inspect_backup(&check_path))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
        .map_err(InspectError::into_app_error)?;
    let token = if info.too_new {
        String::new()
    } else {
        backup_state.issue_token(path, Instant::now())
    };
    Ok(Some(InspectResult { token, info }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::TOKEN_TTL;
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    fn sha(bytes: &[u8]) -> String {
        crate::backup::digest_hex(&Sha256::digest(bytes))
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let f = std::fs::File::create(path).unwrap();
        let mut w = zip::ZipWriter::new(f);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in entries {
            w.start_file(*name, opts).unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    fn good_manifest(files: Vec<ManifestFile>, includes_gallery: bool) -> BackupManifest {
        BackupManifest {
            format: FORMAT_VERSION,
            app_version: "0.6.5".into(),
            schema: store::latest_schema_version(),
            created_at: "2026-12-16T12:00:00Z".into(),
            chats: 3,
            voices: 1,
            includes_gallery,
            gallery_root: includes_gallery.then(|| "/studio".into()),
            files,
        }
    }

    fn make_good_backup(dir: &Path) -> PathBuf {
        let db = b"db bytes";
        let voice = b"wav bytes";
        let att = b"png bytes";
        let att_sha = sha(att);
        let att_name = format!("attachments/{att_sha}.png");
        let clip = b"clip bytes";
        let ref_img = b"ref bytes";
        let ref_sha = sha(ref_img);
        let ref_name = format!("gallery/refs/{ref_sha}.png");
        let manifest = good_manifest(
            vec![
                ManifestFile {
                    name: "app.db".into(),
                    size: db.len() as u64,
                    sha256: sha(db),
                },
                ManifestFile {
                    name: "voice/voices/v1/reference.wav".into(),
                    size: voice.len() as u64,
                    sha256: sha(voice),
                },
                ManifestFile {
                    name: "voice/clips/2026-12/clip-1.wav".into(),
                    size: clip.len() as u64,
                    sha256: sha(clip),
                },
                ManifestFile {
                    name: att_name.clone(),
                    size: att.len() as u64,
                    sha256: att_sha,
                },
                ManifestFile {
                    name: "gallery/2026-12/out.png".into(),
                    size: 3,
                    sha256: sha(b"out"),
                },
                ManifestFile {
                    name: "gallery/.thumbs/t.jpg".into(),
                    size: 2,
                    sha256: sha(b"th"),
                },
                ManifestFile {
                    name: ref_name.clone(),
                    size: ref_img.len() as u64,
                    sha256: ref_sha,
                },
            ],
            true,
        );
        let mbytes = serde_json::to_vec(&manifest).unwrap();
        let p = dir.join("good.zip");
        write_zip(
            &p,
            &[
                ("app.db", db),
                ("voice/voices/v1/reference.wav", voice),
                ("voice/clips/2026-12/clip-1.wav", clip),
                (&att_name, att),
                ("gallery/2026-12/out.png", b"out"),
                ("gallery/.thumbs/t.jpg", b"th"),
                (&ref_name, ref_img),
                (MANIFEST_NAME, &mbytes),
            ],
        );
        p
    }

    #[test]
    fn inspect_reads_a_good_backup() {
        let dir = TempDir::new().unwrap();
        let p = make_good_backup(dir.path());
        let info = inspect_backup(&p).expect("good backup");
        assert_eq!(info.chats, 3);
        assert_eq!(info.voices, 1);
        assert!(info.includes_gallery);
        assert!(!info.too_new);
    }

    #[test]
    fn inspect_refuses_a_newer_schema_and_format() {
        let dir = TempDir::new().unwrap();
        for (format, schema) in [
            (FORMAT_VERSION, store::latest_schema_version() + 1),
            (FORMAT_VERSION + 1, 1),
        ] {
            let mut m = good_manifest(
                vec![ManifestFile {
                    name: "app.db".into(),
                    size: 2,
                    sha256: sha(b"db"),
                }],
                false,
            );
            m.format = format;
            m.schema = schema;
            let mbytes = serde_json::to_vec(&m).unwrap();
            let p = dir.path().join(format!("new-{format}-{schema}.zip"));
            write_zip(&p, &[("app.db", b"db"), (MANIFEST_NAME, &mbytes)]);
            let info = inspect_backup(&p).expect("inspect returns too_new flag");
            assert!(info.too_new);
            let err = validate_archive(&p, false).unwrap_err();
            assert!(matches!(err, InspectError::TooNew(_)));
        }
    }

    #[test]
    fn inspect_refuses_paths_that_leave_the_folder_and_windows_reserved_names() {
        for bad in [
            "../evil",
            "/abs/app.db",
            "gallery/a\\b.png",
            "C:/app.db",
            "gallery/./a.png",
            "gallery/CON.png",
            "gallery/NUL",
            "gallery/.hidden/a.png",
        ] {
            let h = sha(b"x");
            assert!(
                validate_entry_shape(bad, &h, true).is_err(),
                "{bad:?} should be refused"
            );
        }
    }

    #[test]
    fn duplicate_case_twin_link_folder_missing_extra_and_oversized_manifest_are_refused() {
        let dir = TempDir::new().unwrap();
        let db = b"db";
        let m = good_manifest(
            vec![ManifestFile {
                name: "app.db".into(),
                size: 2,
                sha256: sha(db),
            }],
            false,
        );
        let mbytes = serde_json::to_vec(&m).unwrap();

        // Case twin
        let p = dir.path().join("twin.zip");
        write_zip(
            &p,
            &[("app.db", db), ("APP.DB", db), (MANIFEST_NAME, &mbytes)],
        );
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));

        // Folder entry
        let p = dir.path().join("dir.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            w.add_directory("voice/", SimpleFileOptions::default())
                .unwrap();
            w.start_file("app.db", SimpleFileOptions::default())
                .unwrap();
            w.write_all(db).unwrap();
            w.start_file(MANIFEST_NAME, SimpleFileOptions::default())
                .unwrap();
            w.write_all(&mbytes).unwrap();
            w.finish().unwrap();
        }
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));

        // Symlink entry
        let p = dir.path().join("link.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            w.add_symlink("voice/link", "/etc/passwd", SimpleFileOptions::default())
                .unwrap();
            w.start_file("app.db", SimpleFileOptions::default())
                .unwrap();
            w.write_all(db).unwrap();
            w.start_file(MANIFEST_NAME, SimpleFileOptions::default())
                .unwrap();
            w.write_all(&mbytes).unwrap();
            w.finish().unwrap();
        }
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));

        // Extra entry not in manifest
        let p = dir.path().join("extra.zip");
        write_zip(
            &p,
            &[
                ("app.db", db),
                ("voice/voices/v1/reference.wav", b"v"),
                (MANIFEST_NAME, &mbytes),
            ],
        );
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));

        // Missing file listed in manifest
        let mut m2 = m.clone();
        m2.files.push(ManifestFile {
            name: "voice/voices/v1/reference.wav".into(),
            size: 1,
            sha256: sha(b"v"),
        });
        let p = dir.path().join("missing.zip");
        write_zip(
            &p,
            &[
                ("app.db", db),
                (MANIFEST_NAME, &serde_json::to_vec(&m2).unwrap()),
            ],
        );
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));

        // Oversized manifest (> 64 MiB)
        let big = vec![b' '; (MAX_MANIFEST_BYTES + 16) as usize];
        let p = dir.path().join("bigm.zip");
        write_zip(&p, &[("app.db", db), (MANIFEST_NAME, &big)]);
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));
    }

    #[test]
    fn attachment_and_ref_hash_and_type_and_gallery_flag_rules_hold() {
        let wrong = "0".repeat(64);
        let right = "a".repeat(64);
        assert!(validate_entry_shape(&format!("attachments/{right}.png"), &wrong, false).is_err());
        assert!(validate_entry_shape(&format!("attachments/{right}.exe"), &right, false).is_err());
        assert!(validate_entry_shape(&format!("attachments/{right}.png"), &right, false).is_ok());

        assert!(validate_entry_shape(&format!("gallery/refs/{right}.png"), &wrong, true).is_err());
        assert!(validate_entry_shape(&format!("gallery/refs/{right}.pdf"), &right, true).is_err());
        assert!(validate_entry_shape(&format!("gallery/refs/{right}.png"), &right, true).is_ok());
        assert!(validate_entry_shape(&format!("gallery/refs/{right}.png"), &right, false).is_err());

        // includes_gallery = true without gallery_root refused
        let dir = TempDir::new().unwrap();
        let mut m = good_manifest(
            vec![ManifestFile {
                name: "app.db".into(),
                size: 2,
                sha256: sha(b"db"),
            }],
            true,
        );
        m.gallery_root = None;
        let p = dir.path().join("nogroot.zip");
        write_zip(
            &p,
            &[
                ("app.db", b"db"),
                (MANIFEST_NAME, &serde_json::to_vec(&m).unwrap()),
            ],
        );
        assert!(matches!(inspect_backup(&p), Err(InspectError::Broken(_))));
    }

    #[test]
    fn the_restore_plan_round_trips_and_token_ttl_enforced() {
        let plan = RestorePlan {
            backup_date: "2026-12-16".into(),
            roots: vec![PathBuf::from("/data/attachments")],
            files: vec![PlannedFile {
                name: "attachments/abc.png".into(),
                target: PathBuf::from("/data/attachments/abc.png"),
                size: 42,
                sha256: "a".repeat(64),
            }],
            keys_to_remove: vec!["provider-api-key:1".into()],
            report: RestoreReport {
                new_services: vec![("OpenRouter".into(), "https://openrouter.ai/api/v1".into())],
                servers_off: vec!["github".into()],
                servers_keys: vec!["slack".into()],
                keys_cleared: vec!["OpenRouter".into()],
                folders_dropped: 2,
                paths_cleared: 1,
            },
        };
        let json = serde_json::to_string(&plan).unwrap();
        let back: RestorePlan = serde_json::from_str(&json).unwrap();
        assert_eq!(back, plan);

        let st = BackupState::default();
        let t0 = Instant::now();
        let tok = st.issue_token(PathBuf::from("/tmp/a.zip"), t0);
        assert_eq!(
            st.resolve_token(&tok, t0).unwrap(),
            PathBuf::from("/tmp/a.zip")
        );
        assert!(st.resolve_token("wrong", t0).is_err());
        assert!(
            st.resolve_token(&tok, t0 + TOKEN_TTL + std::time::Duration::from_secs(1))
                .is_err()
        );
        let _g = st.try_lock().expect("first lock succeeds");
        assert!(st.try_lock().is_err());
    }

    #[test]
    fn backup_inspect_is_for_the_main_window_only() {
        assert!(include_str!("../../capabilities/main.json").contains("\"allow-backup-inspect\""));
        for other in [
            include_str!("../../capabilities/overlay.json"),
            include_str!("../../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("backup-inspect"));
        }
        let body = include_str!("format.rs")
            .split_once("pub async fn backup_inspect(")
            .unwrap()
            .1
            .split_once('{')
            .unwrap()
            .1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }
}
