//! Folder safety rules, breadth-first scanner (with online-only placeholder detection),
//! and document readers (PDF, Word `.docx`, Markdown, plain text) (0.6.5 C1.5).
//!
//! Privacy: logs never carry file names or paths.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use async_trait::async_trait;
use policy::path::{Flavor, PathSandbox, RealFs, volume_case};
use store::{LibraryDocKind, LibrarySkipReason};

/// Maximum directory nesting depth below a library folder root.
pub const MAX_SCAN_DEPTH: usize = 32;
/// Maximum files scanned per library.
pub const MAX_SCAN_FILES: usize = 100_000;
/// Maximum size for PDF and Word files (64 MB).
pub const MAX_RICH_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum size for Markdown and plain text files (16 MB).
pub const MAX_TEXT_FILE_BYTES: u64 = 16 * 1024 * 1024;
/// Wall-clock timeout for PDF and Word extraction workers.
pub const WORKER_TIMEOUT: Duration = Duration::from_secs(30);
/// Minimum average letters per PDF page before classifying as scanned.
pub const MIN_LETTERS_PER_PAGE: usize = 20;

/// Directory names always skipped during scans (case-insensitive on Windows).
const SKIP_DIR_NAMES: &[&str] = &[
    "node_modules",
    "target",
    "$RECYCLE.BIN",
    "System Volume Information",
];

// Windows file attribute bits for cloud placeholders (OneDrive / Files On-Demand).
#[allow(dead_code)]
const WIN_ATTR_HIDDEN: u32 = 0x0000_0002;
#[allow(dead_code)]
const WIN_ATTR_SYSTEM: u32 = 0x0000_0004;
#[allow(dead_code)]
const WIN_ATTR_OFFLINE: u32 = 0x0000_1000;
#[allow(dead_code)]
const WIN_ATTR_RECALL_ON_OPEN: u32 = 0x0004_0000;
#[allow(dead_code)]
const WIN_ATTR_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

// macOS `stat.st_flags` bit for iCloud Drive dataless placeholders (`SF_DATALESS`).
#[allow(dead_code)]
const MAC_SF_DATALESS: u32 = 0x4000_0000;

/// Why adding a folder to a library was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderRefusal {
    Broad,
    Own,
    Overlap,
}

impl FolderRefusal {
    pub fn as_code(self) -> &'static str {
        match self {
            Self::Broad => "broad",
            Self::Own => "own",
            Self::Overlap => "overlap",
        }
    }
}

/// Validates a candidate canonical folder path against broad roots, app forbidden folders,
/// and folders already in the same library.
pub fn check_folder_rules(
    candidate: &Path,
    is_broad: bool,
    forbidden: &[PathBuf],
    existing_in_library: &[PathBuf],
) -> Result<(), FolderRefusal> {
    if is_broad {
        return Err(FolderRefusal::Broad);
    }
    let cand = dunce::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
    for f in forbidden {
        let fc = dunce::canonicalize(f).unwrap_or_else(|_| f.clone());
        if crate::permissions::overlaps(&cand, &fc) {
            return Err(FolderRefusal::Own);
        }
    }
    for ex in existing_in_library {
        let ec = dunce::canonicalize(ex).unwrap_or_else(|_| ex.clone());
        if crate::permissions::overlaps(&cand, &ec) {
            return Err(FolderRefusal::Overlap);
        }
    }
    Ok(())
}

/// Pure function tested on every OS: whether Windows file attributes or macOS `st_flags`
/// indicate a cloud placeholder kept online only (OneDrive / iCloud Drive).
#[allow(dead_code)]
pub fn is_online_only_bits(win_attrs: u32, mac_flags: u32) -> bool {
    (win_attrs & (WIN_ATTR_OFFLINE | WIN_ATTR_RECALL_ON_OPEN | WIN_ATTR_RECALL_ON_DATA_ACCESS)) != 0
        || (mac_flags & MAC_SF_DATALESS) != 0
}

/// Pure function tested on every OS: whether Windows attributes mark a hidden or system entry.
#[allow(dead_code)]
pub fn is_windows_hidden_or_system(win_attrs: u32) -> bool {
    (win_attrs & (WIN_ATTR_HIDDEN | WIN_ATTR_SYSTEM)) != 0
}

/// Maps a file extension (any case) to one of the four supported library document kinds.
pub fn doc_kind_for(path: &Path) -> Option<LibraryDocKind> {
    let ext = path.extension()?.to_str()?;
    if ext.eq_ignore_ascii_case("pdf") {
        Some(LibraryDocKind::Pdf)
    } else if ext.eq_ignore_ascii_case("docx") {
        Some(LibraryDocKind::Docx)
    } else if ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown") {
        Some(LibraryDocKind::Md)
    } else if ext.eq_ignore_ascii_case("txt") {
        Some(LibraryDocKind::Txt)
    } else {
        None
    }
}

/// One discovered file returned by [`scan_folder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedFile {
    pub rel_path: String,
    pub kind: LibraryDocKind,
    pub size_bytes: u64,
    pub mtime_ms: i64,
    pub online_only: bool,
}

/// Result of scanning one library folder root.
#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    /// True if the folder root itself is currently missing or unreadable (keep existing docs!).
    pub root_missing: bool,
    /// Relative paths of directories that were successfully listed (`""` for the root).
    /// Only documents directly under these directories are pruned when missing.
    pub listed_dirs: Vec<String>,
    /// Supported files found.
    pub files: Vec<ScannedFile>,
    /// True if the library's 100,000-file scan ceiling was reached.
    pub hit_file_limit: bool,
}

fn should_skip_name(name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    SKIP_DIR_NAMES.iter().any(|s| s.eq_ignore_ascii_case(name))
}

fn metadata_online_only(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        is_online_only_bits(meta.file_attributes(), 0)
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        is_online_only_bits(0, meta.st_flags())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = meta;
        false
    }
}

fn metadata_hidden_or_system(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        is_windows_hidden_or_system(meta.file_attributes())
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

fn metadata_is_reparse_or_symlink(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT (junctions, symlinks) — except cloud placeholder files
        // which are handled explicitly via `metadata_online_only`.
        const REPARSE: u32 = 0x0400;
        let attrs = meta.file_attributes();
        if (attrs & REPARSE) != 0 && !is_online_only_bits(attrs, 0) {
            return true;
        }
    }
    false
}

fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Scans `root` breadth-first without following symlinks or junctions, enforcing `PathSandbox`,
/// depth cap (32), file cap (`remaining_budget`), skip rules, and online-only detection.
pub fn scan_folder(root: &Path, forbidden: &[PathBuf], remaining_budget: usize) -> ScanReport {
    let mut report = ScanReport::default();
    let Ok(root_meta) = std::fs::symlink_metadata(root) else {
        report.root_missing = true;
        return report;
    };
    if !root_meta.is_dir() || metadata_is_reparse_or_symlink(&root_meta) {
        report.root_missing = true;
        return report;
    }
    let approved = vec![root.to_string_lossy().into_owned()];
    let forb: Vec<String> = forbidden
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let (sandbox, _skipped) = PathSandbox::new(Flavor::native(), &approved, &forb, &RealFs, &|p| {
        volume_case(p)
    });
    let check_existing = |p: &Path| -> Option<PathBuf> {
        let s = p.to_str()?;
        let checked = sandbox.check(s, None, &RealFs).ok()?;
        if !checked.exists {
            return None;
        }
        sandbox.recheck(&checked, &RealFs).ok()?;
        Some(PathBuf::from(checked.canonical))
    };
    if check_existing(root).is_none() {
        report.root_missing = true;
        return report;
    }

    let mut queue: VecDeque<(PathBuf, String, usize)> = VecDeque::new();
    queue.push_back((root.to_path_buf(), String::new(), 0));

    while let Some((dir_path, rel_dir, depth)) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir_path) else {
            // Unreadable subfolder: do NOT add to `listed_dirs` so its existing docs are kept.
            if depth == 0 {
                report.root_missing = true;
            }
            continue;
        };
        report.listed_dirs.push(rel_dir.clone());

        for entry_res in entries {
            let Ok(entry) = entry_res else {
                continue;
            };
            let os_name = entry.file_name();
            let Some(name) = os_name.to_str() else {
                continue;
            };
            if should_skip_name(name) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata_hidden_or_system(&meta) || metadata_is_reparse_or_symlink(&meta) {
                continue;
            }
            let rel = if rel_dir.is_empty() {
                name.to_owned()
            } else {
                format!("{rel_dir}/{name}")
            };

            if meta.is_dir() {
                if depth < MAX_SCAN_DEPTH && check_existing(&path).is_some() {
                    queue.push_back((path, rel, depth + 1));
                }
                continue;
            }

            if !meta.is_file() {
                continue;
            }
            let Some(kind) = doc_kind_for(&path) else {
                continue;
            };
            if report.files.len() >= remaining_budget {
                report.hit_file_limit = true;
                return report;
            }

            let online_only = metadata_online_only(&meta);
            if !online_only && check_existing(&path).is_none() {
                continue;
            }
            report.files.push(ScannedFile {
                rel_path: rel,
                kind,
                size_bytes: meta.len(),
                mtime_ms: mtime_ms(&meta),
                online_only,
            });
        }
    }

    report
}

/// Outcome of reading one library document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome {
    /// Text extracted successfully. `paginated` is true for PDFs.
    Text { text: String, paginated: bool },
    /// Document should be skipped with the given reason.
    Skip(LibrarySkipReason),
}

/// Abstraction over filesystem scanning and document text extraction so `queue.rs` can be
/// tested deterministically with fakes.
#[async_trait]
pub trait Reader: Send + Sync {
    async fn scan(&self, root: &Path, remaining_budget: usize) -> ScanReport;
    async fn read_doc(
        &self,
        folder_root: &Path,
        rel_path: &str,
        kind: LibraryDocKind,
        size_bytes: u64,
    ) -> ReadOutcome;
}

/// Production [`Reader`] using `PathSandbox`, `tools::pdf::extract_text`, and
/// `tools::docx::extract_text`.
pub struct AppReader {
    app_exe: PathBuf,
    forbidden: Vec<PathBuf>,
}

impl AppReader {
    pub fn new(app_exe: PathBuf, forbidden: Vec<PathBuf>) -> Self {
        Self { app_exe, forbidden }
    }
}

/// Checks whether extracted PDF text has too few letters per page (likely scanned images).
pub fn is_scanned_pdf(text: &str) -> bool {
    let pages: Vec<&str> = text.split('\x0c').collect();
    let page_count = pages.len().max(1);
    let letters: usize = text.chars().filter(|c| c.is_alphabetic()).count();
    (letters / page_count) < MIN_LETTERS_PER_PAGE
}

/// Maps `tools::docx::DocxError` to a library skip reason.
pub fn map_docx_error(err: &tools::docx::DocxError) -> LibrarySkipReason {
    match err {
        tools::docx::DocxError::TooLarge => LibrarySkipReason::TooBig,
        tools::docx::DocxError::Locked => LibrarySkipReason::Locked,
        tools::docx::DocxError::Timeout
        | tools::docx::DocxError::Unreadable
        | tools::docx::DocxError::Worker(_) => LibrarySkipReason::Unreadable,
    }
}

/// Maps `tools::pdf::PdfError` to a library skip reason.
pub fn map_pdf_error(err: &tools::pdf::PdfError) -> LibrarySkipReason {
    match err {
        tools::pdf::PdfError::TooLarge => LibrarySkipReason::TooBig,
        tools::pdf::PdfError::Timeout
        | tools::pdf::PdfError::Unreadable
        | tools::pdf::PdfError::Worker(_) => LibrarySkipReason::Unreadable,
    }
}

#[async_trait]
impl Reader for AppReader {
    async fn scan(&self, root: &Path, remaining_budget: usize) -> ScanReport {
        let root = root.to_path_buf();
        let forbidden = self.forbidden.clone();
        tokio::task::spawn_blocking(move || scan_folder(&root, &forbidden, remaining_budget))
            .await
            .unwrap_or_else(|_| ScanReport {
                root_missing: true,
                ..ScanReport::default()
            })
    }

    async fn read_doc(
        &self,
        folder_root: &Path,
        rel_path: &str,
        kind: LibraryDocKind,
        size_bytes: u64,
    ) -> ReadOutcome {
        let max_bytes = match kind {
            LibraryDocKind::Pdf | LibraryDocKind::Docx => MAX_RICH_BYTES,
            LibraryDocKind::Md | LibraryDocKind::Txt => MAX_TEXT_FILE_BYTES,
        };
        if size_bytes > max_bytes {
            return ReadOutcome::Skip(LibrarySkipReason::TooBig);
        }

        // Join relative path segments safely and re-verify inside PathSandbox without following links.
        let mut candidate = folder_root.to_path_buf();
        for seg in rel_path.split('/').filter(|s| !s.is_empty()) {
            if seg == "." || seg == ".." {
                return ReadOutcome::Skip(LibrarySkipReason::Unreadable);
            }
            candidate.push(seg);
        }
        let Ok(meta) = std::fs::symlink_metadata(&candidate) else {
            return ReadOutcome::Skip(LibrarySkipReason::Unreadable);
        };
        if !meta.is_file() || metadata_is_reparse_or_symlink(&meta) {
            return ReadOutcome::Skip(LibrarySkipReason::Unreadable);
        }
        if metadata_online_only(&meta) {
            return ReadOutcome::Skip(LibrarySkipReason::OnlineOnly);
        }
        if meta.len() > max_bytes {
            return ReadOutcome::Skip(LibrarySkipReason::TooBig);
        }

        let approved = vec![folder_root.to_string_lossy().into_owned()];
        let forb: Vec<String> = self
            .forbidden
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let (sandbox, _skipped) =
            PathSandbox::new(Flavor::native(), &approved, &forb, &RealFs, &|p| {
                volume_case(p)
            });
        let Some(cand_str) = candidate.to_str() else {
            return ReadOutcome::Skip(LibrarySkipReason::Unreadable);
        };
        let Ok(checked) = sandbox.check(cand_str, None, &RealFs) else {
            return ReadOutcome::Skip(LibrarySkipReason::Unreadable);
        };
        if !checked.exists || sandbox.recheck(&checked, &RealFs).is_err() {
            return ReadOutcome::Skip(LibrarySkipReason::Unreadable);
        }
        let safe_path = PathBuf::from(checked.canonical);

        match kind {
            LibraryDocKind::Pdf => {
                match tools::pdf::extract_text(&self.app_exe, &safe_path, WORKER_TIMEOUT).await {
                    Ok(text) => {
                        if is_scanned_pdf(&text) {
                            ReadOutcome::Skip(LibrarySkipReason::Scanned)
                        } else {
                            ReadOutcome::Text {
                                text,
                                paginated: true,
                            }
                        }
                    }
                    Err(e) => ReadOutcome::Skip(map_pdf_error(&e)),
                }
            }
            LibraryDocKind::Docx => {
                match tools::docx::extract_text(&self.app_exe, &safe_path, WORKER_TIMEOUT).await {
                    Ok(text) => ReadOutcome::Text {
                        text,
                        paginated: false,
                    },
                    Err(e) => ReadOutcome::Skip(map_docx_error(&e)),
                }
            }
            LibraryDocKind::Md | LibraryDocKind::Txt => match tokio::fs::read(&safe_path).await {
                Ok(bytes) => ReadOutcome::Text {
                    text: String::from_utf8_lossy(&bytes).into_owned(),
                    paginated: false,
                },
                Err(_) => ReadOutcome::Skip(LibrarySkipReason::Unreadable),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn online_only_bits_detect_onedrive_and_icloud_placeholders() {
        assert!(!is_online_only_bits(0, 0));
        assert!(is_online_only_bits(WIN_ATTR_OFFLINE, 0));
        assert!(is_online_only_bits(WIN_ATTR_RECALL_ON_OPEN, 0));
        assert!(is_online_only_bits(WIN_ATTR_RECALL_ON_DATA_ACCESS, 0));
        assert!(is_online_only_bits(0, MAC_SF_DATALESS));
    }

    #[test]
    fn folder_rules_refuse_broad_own_and_overlap() {
        let dir = TempDir::new().unwrap();
        let app_dir = dir.path().join("appdata");
        let work = dir.path().join("work");
        let sub = work.join("sub");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&sub).unwrap();

        assert_eq!(
            check_folder_rules(&work, true, &[], &[]),
            Err(FolderRefusal::Broad)
        );
        assert_eq!(
            check_folder_rules(&app_dir, false, std::slice::from_ref(&app_dir), &[]),
            Err(FolderRefusal::Own)
        );
        assert_eq!(
            check_folder_rules(dir.path(), false, std::slice::from_ref(&app_dir), &[]),
            Err(FolderRefusal::Own)
        );
        assert_eq!(
            check_folder_rules(&sub, false, &[], std::slice::from_ref(&work)),
            Err(FolderRefusal::Overlap)
        );
        assert_eq!(
            check_folder_rules(&work, false, &[], std::slice::from_ref(&sub)),
            Err(FolderRefusal::Overlap)
        );
        assert_eq!(check_folder_rules(&work, false, &[app_dir], &[]), Ok(()));
    }

    #[test]
    fn scan_skips_dot_dirs_node_modules_and_symlinks_leaving_folder() {
        let dir = TempDir::new().unwrap();
        let root = dir.path().join("docs");
        let outside = dir.path().join("secret.txt");
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::write(root.join("note.md"), "# Hello").unwrap();
        std::fs::write(root.join(".hidden/a.txt"), "hidden").unwrap();
        std::fs::write(root.join("node_modules/b.md"), "skip").unwrap();
        std::fs::write(&outside, "outside secret").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, root.join("escape.txt")).unwrap();

        let report = scan_folder(&root, &[], MAX_SCAN_FILES);
        assert!(!report.root_missing);
        let names: Vec<&str> = report.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(names, vec!["note.md"]);
    }

    #[test]
    fn a_missing_folder_marks_root_missing() {
        let report = scan_folder(Path::new("/nonexistent/library/folder/xyz"), &[], 100);
        assert!(report.root_missing);
        assert!(report.files.is_empty());
        assert!(report.listed_dirs.is_empty());
    }

    #[test]
    fn scanned_pdf_detection_checks_letters_per_page() {
        assert!(is_scanned_pdf("   \x0c  12345  "));
        assert!(!is_scanned_pdf(
            "This contract states the notice period is thirty days."
        ));
    }
}
