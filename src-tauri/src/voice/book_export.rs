//! Streaming WAV export for *Read a document* / Audiobooks (0.7.0 C21).
//!
//! Exports finished chapters into a user-chosen folder as `01 - <title>.wav`, `02 - <title>.wav`,
//! ... using `voice::wav::WavWriter` through `.partial` + rename. Never overwrites an existing
//! file in the destination folder and refuses any folder inside the app's own folders or the
//! Voice folder.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// One finished chapter to export.
pub struct ExportChapter {
    pub number: usize,
    pub title: String,
    pub source_wav: PathBuf,
}

/// Sanitizes a chapter title into a safe filename stem (cross-platform, <= 80 chars).
pub fn safe_stem(title: &str, fallback_number: usize) -> String {
    let mut out = String::new();
    for ch in title.chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    let collapsed = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed
        .trim_matches(|c: char| c == '.' || c == ' ')
        .chars()
        .take(80)
        .collect::<String>()
        .trim()
        .to_owned();
    if trimmed.is_empty() {
        format!("Chapter {fallback_number}")
    } else {
        trimmed
    }
}

/// Builds a chapter filename such as `01 - Prologue.wav`.
pub fn chapter_filename(number: usize, title: &str) -> String {
    let stem = safe_stem(title, number);
    format!("{number:02} - {stem}.wav")
}

/// Validates that `dest_dir` is an existing directory outside every forbidden folder.
pub fn check_export_folder(dest_dir: &Path, forbidden: &[PathBuf]) -> AppResult<PathBuf> {
    if !dest_dir.is_absolute() {
        return Err(AppError::bad_request("Pick an existing folder."));
    }
    let canonical = dunce::canonicalize(dest_dir)
        .map_err(|_| AppError::bad_request("Pick an existing folder."))?;
    if !canonical.is_dir() {
        return Err(AppError::bad_request("Pick an existing folder."));
    }
    for f in forbidden {
        if let Ok(fc) = dunce::canonicalize(f)
            && canonical.starts_with(&fc)
        {
            return Err(AppError::bad_request(
                "Choose a folder outside the app's own folders.",
            ));
        }
    }
    Ok(canonical)
}

/// Exports each chapter WAV into `dest_dir` as `NN - <title>.wav` via `.partial` + rename,
/// never overwriting an existing file. Returns the number of files written.
pub fn export_chapters_to_folder(
    chapters: &[ExportChapter],
    dest_dir: &Path,
    forbidden: &[PathBuf],
) -> AppResult<usize> {
    let target_dir = check_export_folder(dest_dir, forbidden)?;
    if chapters.is_empty() {
        return Err(AppError::bad_request("No finished chapters to export yet."));
    }
    let mut plan: Vec<(&ExportChapter, PathBuf)> = Vec::with_capacity(chapters.len());
    for ch in chapters {
        if !ch.source_wav.is_file() {
            return Err(AppError::new(
                "io_error",
                "A chapter's audio file is missing.",
                "Choose Resume to read that chapter aloud again, then export.",
                "chapter wav missing",
            ));
        }
        let dest = target_dir.join(chapter_filename(ch.number, &ch.title));
        if dest.exists() {
            return Err(AppError::bad_request(
                "That folder already has a chapter file with the same name. Pick an empty folder.",
            ));
        }
        plan.push((ch, dest));
    }

    for (ch, dest) in &plan {
        let tmp = target_dir.join(format!(
            ".book-export-{}.partial",
            uuid::Uuid::new_v4().simple()
        ));
        let copied =
            copy_streaming(&ch.source_wav, &tmp).and_then(|()| std::fs::rename(&tmp, dest));
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&tmp);
            return Err(AppError::new(
                "io_error",
                "The chapters could not be exported.",
                "Check free disk space and folder permissions, then try again.",
                e.to_string(),
            ));
        }
    }
    Ok(plan.len())
}

fn copy_streaming(src: &Path, dest: &Path) -> std::io::Result<()> {
    let mut reader = std::fs::File::open(src)?;
    let mut writer = std::fs::File::create(dest)?;
    std::io::copy(&mut reader, &mut writer)?;
    writer.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filenames_are_sanitized_and_export_refuses_overwrite_and_app_folders() {
        assert_eq!(chapter_filename(1, "Intro: A/B*?"), "01 - Intro A B.wav");
        assert_eq!(chapter_filename(12, "   ...  "), "12 - Chapter 12.wav");

        let src_dir = tempfile::tempdir().unwrap();
        let out_dir = tempfile::tempdir().unwrap();
        let forbidden = tempfile::tempdir().unwrap();
        let wav = src_dir.path().join("ch1.wav");
        std::fs::write(&wav, b"RIFFfake").unwrap();

        let chapters = vec![ExportChapter {
            number: 1,
            title: "Prologue".into(),
            source_wav: wav,
        }];

        // Refuses forbidden folder.
        let err = export_chapters_to_folder(
            &chapters,
            forbidden.path(),
            &[forbidden.path().to_path_buf()],
        )
        .unwrap_err();
        assert_eq!(err.code, "bad_request");

        // Exports cleanly to an empty folder.
        let count =
            export_chapters_to_folder(&chapters, out_dir.path(), &[forbidden.path().to_path_buf()])
                .unwrap();
        assert_eq!(count, 1);
        assert!(out_dir.path().join("01 - Prologue.wav").is_file());

        // Refuses to overwrite existing file.
        let err2 =
            export_chapters_to_folder(&chapters, out_dir.path(), &[forbidden.path().to_path_buf()])
                .unwrap_err();
        assert_eq!(err2.code, "bad_request");
    }
}
