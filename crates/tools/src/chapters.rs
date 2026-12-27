//! Document chapter extraction for Voice's *Read a document* (0.7.0 C21).
//!
//! Splits EPUB, PDF (via [`crate::pdf::extract_pages`]), plain text (`.txt`), and Markdown (`.md`)
//! documents into ordered [`Chapter`]s ready for speech synthesis.
//!
//! Safety limits:
//! - Source file size capped at [`MAX_FILE_BYTES`] (64 MiB).
//! - Total extracted text capped at [`MAX_TOTAL_CHARS`] (2,000,000 characters).
//! - Chapter count capped at [`MAX_CHAPTERS`] (300 chapters).
//! - EPUB zip entries are checked for path traversal and entry count, and the text entries for
//!   per-entry size, total unpacked size, and compression ratio (zip-bomb defense) before reading.
//!   Every entry that is read is counted against the same limits while it is unpacked. Pictures,
//!   fonts and audio are never unpacked, so their size does not matter.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use quick_xml::Reader;
use quick_xml::events::Event;

use crate::pdf::{self, PdfError, PdfPages};

/// Largest document file accepted on disk (64 MiB).
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum total characters extracted across all chapters.
pub const MAX_TOTAL_CHARS: usize = 2_000_000;
/// Maximum chapters returned for one document.
pub const MAX_CHAPTERS: usize = 300;
/// Target chunk size when a plain text or PDF document has no headings.
pub const CHUNK_CHARS: usize = 20_000;

/// EPUB zip limits.
const MAX_ZIP_ENTRIES: usize = 1_000;
const MAX_ZIP_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 128 * 1024 * 1024;
const MAX_ZIP_RATIO: u64 = 100;

/// One extracted chapter.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Chapter {
    pub title: String,
    pub text: String,
}

/// Document extraction error (never leaks full file paths).
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ChapterError {
    #[error("The file is larger than 64 MB.")]
    TooLarge,
    #[error("This file format is not supported. Choose an EPUB, PDF, text, or Markdown file.")]
    UnsupportedFormat,
    #[error("The document could not be read or contains no readable text.")]
    Unreadable,
    #[error("The document has more than 2,000,000 characters of text.")]
    TooLong,
    #[error("Reading the document took too long.")]
    Timeout,
    #[error("The file could not be opened.")]
    Io,
}

/// Reads chapters from an EPUB, PDF, TXT, or Markdown file at `path`.
/// PDFs are parsed in the isolated `--internal-pdf-worker` child process using `app_exe`.
pub async fn read_document(
    app_exe: &Path,
    path: &Path,
    timeout: Duration,
) -> Result<Vec<Chapter>, ChapterError> {
    let meta = std::fs::metadata(path).map_err(|_| ChapterError::Io)?;
    if !meta.is_file() {
        return Err(ChapterError::Unreadable);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ChapterError::TooLarge);
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "epub" => {
            let p = path.to_path_buf();
            tokio::task::spawn_blocking(move || read_epub(&p))
                .await
                .map_err(|_| ChapterError::Unreadable)?
        }
        "txt" | "md" | "markdown" => {
            let p = path.to_path_buf();
            let is_md = ext == "md" || ext == "markdown";
            tokio::task::spawn_blocking(move || read_text_file(&p, is_md))
                .await
                .map_err(|_| ChapterError::Unreadable)?
        }
        "pdf" => {
            let pages = pdf::extract_pages(app_exe, path, timeout)
                .await
                .map_err(|e| match e {
                    PdfError::TooLarge => ChapterError::TooLarge,
                    PdfError::Timeout => ChapterError::Timeout,
                    PdfError::Unreadable | PdfError::Worker(_) => ChapterError::Unreadable,
                })?;
            chapters_from_pdf(pages)
        }
        _ => Err(ChapterError::UnsupportedFormat),
    }
}

/// Reads chapters from a `.txt` or `.md` file.
pub fn read_text_file(path: &Path, is_markdown: bool) -> Result<Vec<Chapter>, ChapterError> {
    let meta = std::fs::metadata(path).map_err(|_| ChapterError::Io)?;
    if !meta.is_file() {
        return Err(ChapterError::Unreadable);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ChapterError::TooLarge);
    }
    let raw = std::fs::read(path).map_err(|_| ChapterError::Io)?;
    let text = String::from_utf8(raw).map_err(|_| ChapterError::Unreadable)?;
    chapters_from_plain_text(&text, is_markdown)
}

/// Splits plain text or Markdown into chapters on headings (`# ...` or `Chapter ...`),
/// falling back to [`CHUNK_CHARS`] chunks on paragraph boundaries.
pub fn chapters_from_plain_text(
    input: &str,
    is_markdown: bool,
) -> Result<Vec<Chapter>, ChapterError> {
    // Windows tools often start a UTF-8 file with a byte order mark.
    let input = input.strip_prefix('\u{feff}').unwrap_or(input);
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut current_title: Option<String> = None;
    let mut current_body = String::new();
    // The open Markdown code fence: its character and length.
    let mut fence: Option<(char, usize)> = None;
    // Whether the line starts a paragraph (nothing, a blank line or a heading is above it).
    let mut starts_paragraph = true;

    for line in normalized.lines() {
        if is_markdown {
            let mark = fence_mark(line);
            if let Some((open, len)) = fence {
                if !current_body.is_empty() {
                    current_body.push('\n');
                }
                if mark.is_some_and(|(c, n, bare)| c == open && n >= len && bare) {
                    fence = None;
                } else {
                    // Code: no headings, and nothing in it is emphasis.
                    current_body.push_str(line);
                }
                starts_paragraph = false;
                continue;
            }
            if let Some((c, n, _)) = mark {
                fence = Some((c, n));
                if !current_body.is_empty() {
                    current_body.push('\n');
                }
                starts_paragraph = false;
                continue;
            }
        }
        let heading = detect_heading(line, is_markdown, starts_paragraph);
        starts_paragraph = heading.is_some() || line.trim().is_empty();
        if let Some(title) = heading {
            flush_chapter(&mut chapters, current_title.take(), &mut current_body);
            current_title = Some(title);
        } else {
            if !current_body.is_empty() {
                current_body.push('\n');
            }
            if is_markdown {
                current_body.push_str(&strip_inline_markdown(line));
            } else {
                current_body.push_str(line);
            }
        }
    }
    flush_chapter(&mut chapters, current_title.take(), &mut current_body);

    if chapters.is_empty() {
        return Err(ChapterError::Unreadable);
    }
    // If no headings produced splits and the single chapter is very long, chunk it cleanly.
    if chapters.len() == 1 && chapters[0].text.chars().count() > CHUNK_CHARS {
        let whole = chapters.remove(0).text;
        chapters = chunk_text(&whole, "Part");
    }
    finalize_chapters(chapters)
}

/// Turns extracted PDF pages + optional outline entries into chapters.
pub fn chapters_from_pdf(pdf: PdfPages) -> Result<Vec<Chapter>, ChapterError> {
    if pdf.pages.is_empty() {
        return Err(ChapterError::Unreadable);
    }
    let mut chapters = Vec::new();
    if !pdf.toc.is_empty() {
        let mut entries: Vec<(usize, String)> = pdf
            .toc
            .into_iter()
            .filter(|e| e.page < pdf.pages.len())
            .map(|e| (e.page, clean_title(&e.title)))
            .collect();
        entries.sort_by_key(|(p, _)| *p);
        entries.dedup_by_key(|(p, _)| *p);
        for (idx, (start_page, title)) in entries.iter().enumerate() {
            let end_page = entries
                .get(idx + 1)
                .map_or(pdf.pages.len(), |(next, _)| *next);
            let joined = pdf.pages[*start_page..end_page]
                .iter()
                .map(|p| p.trim())
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            let body = collapse_whitespace(&joined);
            if !body.is_empty() {
                chapters.push(Chapter {
                    title: if title.is_empty() {
                        format!("Chapter {}", chapters.len() + 1)
                    } else {
                        title.clone()
                    },
                    text: body,
                });
            }
        }
    }
    if chapters.is_empty() {
        let joined = pdf
            .pages
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        let body = collapse_whitespace(&joined);
        if body.is_empty() {
            return Err(ChapterError::Unreadable);
        }
        chapters = chunk_text(&body, "Section");
    }
    finalize_chapters(chapters)
}

/// Reads chapters from an EPUB archive with zip-bomb and path-traversal guards.
pub fn read_epub(path: &Path) -> Result<Vec<Chapter>, ChapterError> {
    let file = std::fs::File::open(path).map_err(|_| ChapterError::Io)?;
    let meta = file.metadata().map_err(|_| ChapterError::Io)?;
    if !meta.is_file() {
        return Err(ChapterError::Unreadable);
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(ChapterError::TooLarge);
    }
    let mut archive = zip::ZipArchive::new(file).map_err(|_| ChapterError::Unreadable)?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(ChapterError::Unreadable);
    }
    let mut total_unpacked = 0u64;
    for i in 0..archive.len() {
        let entry = archive
            .by_index_raw(i)
            .map_err(|_| ChapterError::Unreadable)?;
        let entry_name = entry.name().map_err(|_| ChapterError::Unreadable)?;
        if !safe_zip_path(&entry_name) {
            return Err(ChapterError::Unreadable);
        }
        // Only text is ever unpacked: a large picture or sound file is no reason to refuse.
        // (`read_zip_string` applies these limits again to every entry it reads.)
        if !is_text_entry(&entry_name) {
            continue;
        }
        let unpacked = entry.size();
        let compressed = entry.compressed_size().max(1);
        if unpacked > MAX_ZIP_ENTRY_BYTES {
            return Err(ChapterError::TooLarge);
        }
        if unpacked > 64 * 1024 && unpacked / compressed > MAX_ZIP_RATIO {
            return Err(ChapterError::Unreadable);
        }
        total_unpacked = total_unpacked.saturating_add(unpacked);
        if total_unpacked > MAX_ZIP_TOTAL_BYTES {
            return Err(ChapterError::TooLarge);
        }
    }

    let mut remaining_total = MAX_ZIP_TOTAL_BYTES;
    let container_xml =
        read_zip_string(&mut archive, "META-INF/container.xml", &mut remaining_total)?;
    let opf_path = parse_container_opf_path(&container_xml).ok_or(ChapterError::Unreadable)?;
    if !safe_zip_path(&opf_path) {
        return Err(ChapterError::Unreadable);
    }
    let opf_xml = read_zip_string(&mut archive, &opf_path, &mut remaining_total)?;
    let opf_dir = opf_path
        .rsplit_once('/')
        .map_or(String::new(), |(dir, _)| format!("{dir}/"));

    let (manifest, spine, ncx_href) = parse_opf(&opf_xml);
    if spine.is_empty() {
        return Err(ChapterError::Unreadable);
    }
    let ncx_titles = match ncx_href.and_then(|href| find_entry(&archive, &opf_dir, &href)) {
        Some(full) => match read_zip_string(&mut archive, &full, &mut remaining_total) {
            Ok(xml) => {
                // The addresses in the contents are relative to the contents file.
                let ncx_dir = full
                    .rsplit_once('/')
                    .map_or(String::new(), |(dir, _)| format!("{dir}/"));
                parse_ncx_titles(&xml, |src| find_entry(&archive, &ncx_dir, src))
            }
            Err(ChapterError::TooLarge) => return Err(ChapterError::TooLarge),
            Err(_) => HashMap::new(),
        },
        None => HashMap::new(),
    };

    let mut chapters = Vec::new();
    for item_id in spine {
        let Some(href) = manifest.get(&item_id) else {
            continue;
        };
        let Some(entry_path) = find_entry(&archive, &opf_dir, href) else {
            continue;
        };
        let xhtml = match read_zip_string(&mut archive, &entry_path, &mut remaining_total) {
            Ok(x) => x,
            Err(ChapterError::TooLarge) => return Err(ChapterError::TooLarge),
            Err(_) => continue,
        };
        let (heading, body) = extract_xhtml_text(&xhtml);
        let body = collapse_whitespace(&body);
        if body.is_empty() {
            continue;
        }
        let title = ncx_titles
            .get(&entry_path)
            .cloned()
            .or(heading)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| format!("Chapter {}", chapters.len() + 1));
        chapters.push(Chapter {
            title: clean_title(&title),
            text: body,
        });
    }
    if chapters.is_empty() {
        return Err(ChapterError::Unreadable);
    }
    finalize_chapters(chapters)
}

fn finalize_chapters(mut chapters: Vec<Chapter>) -> Result<Vec<Chapter>, ChapterError> {
    if chapters.len() > MAX_CHAPTERS {
        // Merge tail chapters into the final slot rather than dropping text silently.
        let tail = chapters.split_off(MAX_CHAPTERS - 1);
        let title = tail
            .first()
            .map_or_else(|| format!("Chapter {MAX_CHAPTERS}"), |c| c.title.clone());
        let text = tail
            .into_iter()
            .map(|c| c.text)
            .collect::<Vec<_>>()
            .join("\n\n");
        chapters.push(Chapter { title, text });
    }
    let total: usize = chapters.iter().map(|c| c.text.chars().count()).sum();
    if total == 0 {
        return Err(ChapterError::Unreadable);
    }
    if total > MAX_TOTAL_CHARS {
        return Err(ChapterError::TooLong);
    }
    Ok(chapters)
}

fn flush_chapter(chapters: &mut Vec<Chapter>, title: Option<String>, body: &mut String) {
    let text = collapse_whitespace(body);
    body.clear();
    if text.is_empty() {
        return;
    }
    let title = title
        .map(|t| clean_title(&t))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| format!("Part {}", chapters.len() + 1));
    chapters.push(Chapter { title, text });
}

/// The code fence a Markdown line opens or closes: its character, its length, and whether
/// nothing follows it (only such a line closes a fence).
fn fence_mark(line: &str) -> Option<(char, usize, bool)> {
    let trimmed = line.trim();
    let c = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = trimmed.chars().take_while(|&x| x == c).count();
    let rest = &trimmed[len..];
    // ```code``` on one line is code inside a paragraph, not a fence.
    if len < 3 || (c == '`' && rest.contains('`')) {
        return None;
    }
    Some((c, len, rest.is_empty()))
}

/// `starts_paragraph`: whether nothing, a blank line or a heading is above this line.
fn detect_heading(line: &str, is_markdown: bool, starts_paragraph: bool) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_markdown && let Some(rest) = trimmed.strip_prefix('#') {
        let hashes = 1 + rest.bytes().take_while(|&b| b == b'#').count();
        if hashes <= 3 {
            let after = &trimmed[hashes..];
            if after.starts_with(' ') || after.starts_with('\t') {
                let title = clean_title(after.trim().trim_end_matches('#').trim());
                if !title.is_empty() {
                    return Some(title);
                }
            }
        }
    }
    if trimmed.len() <= 100 && is_numbered_heading(trimmed, starts_paragraph) {
        return Some(clean_title(trimmed));
    }
    None
}

/// "Chapter 3", "PART TWO: The Sea", "Chapter the First": the word, then a number. A wrapped
/// line of prose can start with "part of the reason" or even "Part one", so a line inside a
/// paragraph counts only when it is written like a heading: a capital, and nothing after the
/// number but a title set off by a colon or a dash. Nowhere does the number run on into a
/// sentence ("Part one of the plan").
fn is_numbered_heading(line: &str, starts_paragraph: bool) -> bool {
    let mut words = line.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    if !first.eq_ignore_ascii_case("chapter") && !first.eq_ignore_ascii_case("part") {
        return false;
    }
    let mut number = words.next().unwrap_or("");
    if number.eq_ignore_ascii_case("the") {
        number = words.next().unwrap_or("");
    }
    // "2:The Sea", "2.", "II-"
    let end = number
        .find(|c: char| !c.is_alphanumeric() && c != '-' && c != '.')
        .unwrap_or(number.len());
    let (value, after) = number.split_at(end);
    if !is_chapter_number(value.trim_end_matches(['.', '-'])) {
        return false;
    }
    let mut words = words.peekable();
    if starts_paragraph {
        // "Part one of the plan was", "Chapter 3 describes": prose.
        let sentence = after.is_empty()
            && !value.ends_with('.')
            && words
                .peek()
                .is_some_and(|w| w.starts_with(char::is_lowercase));
        return !sentence;
    }
    let set_off = |s: &str| s.starts_with([':', '-', '\u{2013}', '\u{2014}']);
    let titled = if after.is_empty() {
        words.next().is_none_or(set_off)
    } else {
        set_off(after)
    };
    first.starts_with(|c: char| c.is_uppercase()) && titled && !value.ends_with('.')
}

/// Digits ("12", "1.2", "3a"), a Roman numeral, or a number written out ("twenty-one",
/// "first").
fn is_chapter_number(word: &str) -> bool {
    const SPELLED: &[&str] = &[
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
        "twenty",
        "thirty",
        "forty",
        "fifty",
        "sixty",
        "seventy",
        "eighty",
        "ninety",
        "hundred",
        "first",
        "second",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
        "twentieth",
        "thirtieth",
        "fortieth",
        "fiftieth",
        "last",
    ];
    if word.is_empty() {
        return false;
    }
    if word.starts_with(|c: char| c.is_ascii_digit()) {
        return true;
    }
    let lower = word.to_ascii_lowercase();
    // Not "civil" or "did", which are made of the same letters.
    let roman = regex::Regex::new("^m{0,3}(cm|cd|d?c{0,3})(xc|xl|l?x{0,3})(ix|iv|v?i{0,3})$");
    roman.is_ok_and(|r| r.is_match(&lower)) || lower.split('-').all(|w| SPELLED.contains(&w))
}

fn strip_inline_markdown(line: &str) -> String {
    let trimmed = line.trim_start();
    // Skip fenced code delimiters and horizontal rules.
    if trimmed.starts_with("```") || trimmed == "---" || trimmed == "***" {
        return String::new();
    }
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    // `[label](url)` at `i`: where the label ends, and where the whole link ends.
    let link_at = |i: usize| {
        if chars.get(i) != Some(&'[') {
            return None;
        }
        let close_b = i + 1 + chars[i + 1..].iter().position(|&c| c == ']')?;
        if chars.get(close_b + 1) != Some(&'(') {
            return None;
        }
        let close_p = chars[close_b + 2..].iter().position(|&c| c == ')')?;
        Some((close_b, close_b + 2 + close_p + 1))
    };
    let mut i = 0;
    while i < chars.len() {
        // ![label](url) -> label
        if chars[i] == '!' && link_at(i + 1).is_some() {
            i += 1;
        }
        if let Some((label_end, end)) = link_at(i) {
            // [label](url) -> label
            out.extend(&chars[i + 1..label_end]);
            i = end;
            continue;
        }
        if matches!(chars[i], '*' | '_' | '`') && !is_literal_mark(&chars, i) {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Whether the `*` or `_` at `i` is part of the text and not emphasis: the underscore of
/// `MAX_FILE_SIZE`, the asterisk of `2 * 3` or `2*3` (not a list's bullet).
fn is_literal_mark(chars: &[char], i: usize) -> bool {
    let before = i.checked_sub(1).map(|j| chars[j]);
    let after = chars.get(i + 1).copied();
    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    match chars[i] {
        '_' => before.is_alphanumeric() && after.is_alphanumeric(),
        '*' => {
            (before.is_ascii_digit() && after.is_ascii_digit())
                || (before.is_whitespace()
                    && after.is_whitespace()
                    && chars[..i].iter().any(|&c| !c.is_whitespace() && c != '*'))
        }
        _ => false,
    }
}

fn chunk_text(text: &str, prefix: &str) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let mut buf = String::new();
    let mut chars_in_buf = 0usize;
    for para in text.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        let plen = p.chars().count();
        if !buf.is_empty() && chars_in_buf + plen + 2 > CHUNK_CHARS {
            chapters.push(Chapter {
                title: format!("{prefix} {}", chapters.len() + 1),
                text: std::mem::take(&mut buf),
            });
            chars_in_buf = 0;
        }
        if plen > CHUNK_CHARS && buf.is_empty() {
            // Hard split a single enormous paragraph on whitespace.
            for word in p.split_whitespace() {
                let wlen = word.chars().count();
                if !buf.is_empty() && chars_in_buf + wlen + 1 > CHUNK_CHARS {
                    chapters.push(Chapter {
                        title: format!("{prefix} {}", chapters.len() + 1),
                        text: std::mem::take(&mut buf),
                    });
                    chars_in_buf = 0;
                }
                if !buf.is_empty() {
                    buf.push(' ');
                    chars_in_buf += 1;
                }
                buf.push_str(word);
                chars_in_buf += wlen;
            }
        } else {
            if !buf.is_empty() {
                buf.push_str("\n\n");
                chars_in_buf += 2;
            }
            buf.push_str(p);
            chars_in_buf += plen;
        }
    }
    if !buf.is_empty() {
        chapters.push(Chapter {
            title: format!("{prefix} {}", chapters.len() + 1),
            text: buf,
        });
    }
    chapters
}

fn collapse_whitespace(input: &str) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in input.lines() {
        let trimmed = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if trimmed.is_empty() {
            if !cur.is_empty() {
                paras.push(std::mem::take(&mut cur));
            }
        } else {
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur.push_str(&trimmed);
        }
    }
    if !cur.is_empty() {
        paras.push(cur);
    }
    paras.join("\n\n")
}

fn clean_title(raw: &str) -> String {
    let cleaned = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    cleaned.chars().take(120).collect()
}

fn safe_zip_path(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.starts_with('\\') || name.contains('\\') {
        return false;
    }
    for part in name.split('/') {
        if part == ".." {
            return false;
        }
    }
    true
}

/// Whether an entry can hold text that is read: the package, the contents and the chapters.
fn is_text_entry(name: &str) -> bool {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    ["xhtml", "html", "htm", "xml", "opf", "ncx"]
        .iter()
        .any(|t| ext.eq_ignore_ascii_case(t))
}

/// The entry that `href`, an address relative to `base_dir`, names. An address is
/// percent-encoded ("Chapter%201.xhtml" is the file "Chapter 1.xhtml"); some books list the
/// file name as it is, so that is tried when the decoded name is not there.
fn find_entry(
    archive: &zip::ZipArchive<std::fs::File>,
    base_dir: &str,
    href: &str,
) -> Option<String> {
    let decoded = resolve_zip_rel(base_dir, href, percent_decode);
    if let Some(name) = &decoded
        && archive.index_for_name(name).is_some()
    {
        return decoded;
    }
    resolve_zip_rel(base_dir, href, |part| Some(part.to_string()))
        .filter(|name| archive.index_for_name(name).is_some())
        .or(decoded)
}

/// One part of a path with its `%XX` sequences decoded; a `%` that starts none stays. `None`
/// when the result is not text or would not be a single name in this folder.
fn percent_decode(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let hex = |i: usize| {
        bytes
            .get(i)
            .and_then(|b| char::from(*b).to_digit(16))
            .map(|d| d as u8)
    };
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) = (hex(i + 1), hex(i + 2))
        {
            out.push(high * 16 + low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let name = String::from_utf8(out).ok()?;
    let one_name =
        part == name || !(name == ".." || name == "." || name.contains(['/', '\\', '\0']));
    one_name.then_some(name)
}

/// `rel` resolved against `base_dir`, with each of its parts read by `decode`.
fn resolve_zip_rel(
    base_dir: &str,
    rel: &str,
    decode: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    let clean_rel = rel.split('#').next().unwrap_or(rel);
    if clean_rel.is_empty() || clean_rel.contains('\\') || clean_rel.starts_with('/') {
        return None;
    }
    let mut stack: Vec<String> = base_dir
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    for part in clean_rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            other => stack.push(decode(other)?),
        }
    }
    if stack.is_empty() {
        None
    } else {
        Some(stack.join("/"))
    }
}

fn read_zip_string(
    archive: &mut zip::ZipArchive<std::fs::File>,
    name: &str,
    remaining_total: &mut u64,
) -> Result<String, ChapterError> {
    if !safe_zip_path(name) {
        return Err(ChapterError::Unreadable);
    }
    let entry = archive
        .by_name(name)
        .map_err(|_| ChapterError::Unreadable)?;
    let compressed = entry.compressed_size();
    let entry_cap = MAX_ZIP_ENTRY_BYTES.min(*remaining_total);
    let mut reader = crate::docx::CountingReader::new_with_limits(
        entry,
        compressed,
        entry_cap,
        MAX_ZIP_RATIO,
        "epub inflate cap exceeded",
    );
    let mut buf = Vec::new();
    reader.read_to_end(&mut buf).map_err(|e| {
        if e.kind() == std::io::ErrorKind::InvalidData
            && (reader.limit_exceeded()
                || e.to_string()
                    .contains("larger than its declared uncompressed size"))
        {
            ChapterError::TooLarge
        } else {
            ChapterError::Unreadable
        }
    })?;
    *remaining_total = remaining_total.saturating_sub(buf.len() as u64);
    String::from_utf8(buf).map_err(|_| ChapterError::Unreadable)
}

fn attr_val(attr: &quick_xml::events::attributes::Attribute<'_>) -> Option<String> {
    attr.normalized_value(quick_xml::XmlVersion::default())
        .ok()
        .map(|v| v.into_owned())
}

fn parse_container_opf_path(xml: &str) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e) | Event::Start(e)) => {
                if local_name(e.name().as_ref()) == "rootfile" {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == "full-path"
                            && let Some(val) = attr_val(&attr)
                        {
                            return Some(val);
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    None
}

fn parse_opf(xml: &str) -> (HashMap<String, String>, Vec<String>, Option<String>) {
    let mut manifest = HashMap::new();
    let mut spine = Vec::new();
    let mut ncx_id: Option<String> = None;
    let mut reader = Reader::from_str(xml);
    // A bare "&" in the book's title must not end the reading before the list of files.
    reader.config_mut().allow_dangling_amp = true;
    loop {
        match reader.read_event() {
            Ok(Event::Empty(e) | Event::Start(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag == "item" {
                    let (mut id, mut href, mut media) = (None, None, None);
                    for attr in e.attributes().flatten() {
                        match local_name(attr.key.as_ref()) {
                            "id" => id = attr_val(&attr),
                            "href" => href = attr_val(&attr),
                            "media-type" => media = attr_val(&attr),
                            _ => {}
                        }
                    }
                    if let (Some(id), Some(href)) = (id, href) {
                        if media.as_deref() == Some("application/x-dtbncx+xml") {
                            ncx_id = Some(id.clone());
                        }
                        manifest.insert(id, href);
                    }
                } else if tag == "spine" {
                    for attr in e.attributes().flatten() {
                        if local_name(attr.key.as_ref()) == "toc"
                            && let Some(val) = attr_val(&attr)
                        {
                            ncx_id = Some(val);
                        }
                    }
                } else if tag == "itemref" {
                    let mut idref = None;
                    let mut linear_no = false;
                    for attr in e.attributes().flatten() {
                        match local_name(attr.key.as_ref()) {
                            "idref" => idref = attr_val(&attr),
                            "linear" if attr_val(&attr).as_deref() == Some("no") => {
                                linear_no = true;
                            }
                            _ => {}
                        }
                    }
                    if !linear_no && let Some(id) = idref {
                        spine.push(id);
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    let ncx_href = ncx_id.and_then(|id| manifest.get(&id).cloned());
    (manifest, spine, ncx_href)
}

/// The title of each entry in the contents, by the entry's name as `resolve` finds it from
/// the address in the contents file.
fn parse_ncx_titles(
    xml: &str,
    resolve: impl Fn(&str) -> Option<String>,
) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    let mut reader = Reader::from_str(xml);
    reader.config_mut().allow_dangling_amp = true;
    let mut in_text = false;
    let mut current_label = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let qname = e.name();
                let tag = local_name(qname.as_ref());
                if tag == "text" {
                    in_text = true;
                    current_label.clear();
                } else if tag == "content" {
                    record_ncx_src(&e, &resolve, &current_label, &mut titles);
                }
            }
            Ok(Event::Empty(e)) => {
                if local_name(e.name().as_ref()) == "content" {
                    record_ncx_src(&e, &resolve, &current_label, &mut titles);
                }
            }
            Ok(Event::Text(t)) if in_text => {
                current_label.push_str(t.as_ref());
            }
            Ok(Event::GeneralRef(r)) if in_text => {
                current_label.push(resolve_reference(r.as_ref()));
            }
            Ok(Event::End(e)) => {
                if local_name(e.name().as_ref()) == "text" {
                    in_text = false;
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    titles
}

fn record_ncx_src(
    e: &quick_xml::events::BytesStart<'_>,
    resolve: impl Fn(&str) -> Option<String>,
    label: &str,
    titles: &mut HashMap<String, String>,
) {
    let cleaned = clean_title(label);
    if cleaned.is_empty() {
        return;
    }
    for attr in e.attributes().flatten() {
        if local_name(attr.key.as_ref()) == "src"
            && let Some(val) = attr_val(&attr)
            && let Some(path) = resolve(&val)
        {
            titles.entry(path).or_insert_with(|| cleaned.clone());
        }
    }
}

/// The character of an `&...;` reference: a number (`#8217`, `#x2014`), XML's own five, or
/// one of HTML's names. One that is not known is read as a space, so that the words around it
/// stay apart.
fn resolve_reference(name: &str) -> char {
    /// HTML's names for U+00A0 to U+00FF, in order.
    const LATIN1: &str = "nbsp iexcl cent pound curren yen brvbar sect uml copy ordf laquo not \
        shy reg macr deg plusmn sup2 sup3 acute micro para middot cedil sup1 ordm raquo frac14 \
        frac12 frac34 iquest Agrave Aacute Acirc Atilde Auml Aring AElig Ccedil Egrave Eacute \
        Ecirc Euml Igrave Iacute Icirc Iuml ETH Ntilde Ograve Oacute Ocirc Otilde Ouml times \
        Oslash Ugrave Uacute Ucirc Uuml Yacute THORN szlig agrave aacute acirc atilde auml aring \
        aelig ccedil egrave eacute ecirc euml igrave iacute icirc iuml eth ntilde ograve oacute \
        ocirc otilde ouml divide oslash ugrave uacute ucirc uuml yacute thorn yuml";
    const OTHER: &[(&str, char)] = &[
        ("amp", '&'),
        ("lt", '<'),
        ("gt", '>'),
        ("quot", '"'),
        ("apos", '\''),
        ("OElig", '\u{152}'),
        ("oelig", '\u{153}'),
        ("Scaron", '\u{160}'),
        ("scaron", '\u{161}'),
        ("Yuml", '\u{178}'),
        ("fnof", '\u{192}'),
        ("circ", '\u{2c6}'),
        ("tilde", '\u{2dc}'),
        ("zwnj", '\u{200c}'),
        ("zwj", '\u{200d}'),
        ("lrm", '\u{200e}'),
        ("rlm", '\u{200f}'),
        ("ndash", '\u{2013}'),
        ("mdash", '\u{2014}'),
        ("lsquo", '\u{2018}'),
        ("rsquo", '\u{2019}'),
        ("sbquo", '\u{201a}'),
        ("ldquo", '\u{201c}'),
        ("rdquo", '\u{201d}'),
        ("bdquo", '\u{201e}'),
        ("dagger", '\u{2020}'),
        ("Dagger", '\u{2021}'),
        ("bull", '\u{2022}'),
        ("hellip", '\u{2026}'),
        ("permil", '\u{2030}'),
        ("prime", '\u{2032}'),
        ("Prime", '\u{2033}'),
        ("lsaquo", '\u{2039}'),
        ("rsaquo", '\u{203a}'),
        ("frasl", '\u{2044}'),
        ("euro", '\u{20ac}'),
        ("trade", '\u{2122}'),
        ("larr", '\u{2190}'),
        ("rarr", '\u{2192}'),
        ("minus", '\u{2212}'),
        ("infin", '\u{221e}'),
        ("asymp", '\u{2248}'),
        ("ne", '\u{2260}'),
        ("le", '\u{2264}'),
        ("ge", '\u{2265}'),
    ];
    if name.starts_with('#') {
        return crate::docx::resolve_entity(name)
            .ok()
            .and_then(|s| s.chars().next())
            .filter(|c| !c.is_control())
            .unwrap_or(' ');
    }
    if let Some((_, c)) = OTHER.iter().find(|(n, _)| *n == name) {
        return *c;
    }
    LATIN1
        .split_whitespace()
        .zip('\u{a0}'..='\u{ff}')
        .find(|(n, _)| *n == name)
        .map_or(' ', |(_, c)| c)
}

fn extract_xhtml_text(xhtml: &str) -> (Option<String>, String) {
    let mut reader = Reader::from_str(xhtml);
    // A bare "&" is text; it must not end the chapter there.
    reader.config_mut().allow_dangling_amp = true;
    let mut skip_depth = 0usize;
    let mut in_heading = false;
    let mut heading_buf = String::new();
    let mut first_heading: Option<String> = None;
    let mut out = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let tag = local_name(e.name().as_ref()).to_ascii_lowercase();
                if matches!(tag.as_str(), "head" | "script" | "style" | "nav") {
                    skip_depth += 1;
                } else if skip_depth == 0 {
                    if matches!(tag.as_str(), "h1" | "h2" | "h3") && first_heading.is_none() {
                        in_heading = true;
                        heading_buf.clear();
                    }
                    if is_block_tag(&tag) && !out.ends_with("\n\n") {
                        out.push_str("\n\n");
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                let tag = local_name(e.name().as_ref()).to_ascii_lowercase();
                if skip_depth == 0 && (tag == "br" || tag == "hr") {
                    if in_heading {
                        heading_buf.push(' ');
                    }
                    out.push('\n');
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name(e.name().as_ref()).to_ascii_lowercase();
                if matches!(tag.as_str(), "head" | "script" | "style" | "nav") {
                    skip_depth = skip_depth.saturating_sub(1);
                } else if skip_depth == 0 {
                    if in_heading && matches!(tag.as_str(), "h1" | "h2" | "h3") {
                        in_heading = false;
                        let title = clean_title(&heading_buf);
                        if !title.is_empty() && first_heading.is_none() {
                            first_heading = Some(title);
                        }
                    }
                    if is_block_tag(&tag) && !out.ends_with("\n\n") {
                        out.push_str("\n\n");
                    }
                }
            }
            Ok(Event::Text(t)) if skip_depth == 0 => {
                let s = t.as_ref();
                if in_heading {
                    heading_buf.push_str(s);
                }
                out.push_str(s);
            }
            Ok(Event::CData(t)) if skip_depth == 0 => {
                let s = t.as_ref();
                if in_heading {
                    heading_buf.push_str(s);
                }
                out.push_str(s);
            }
            Ok(Event::GeneralRef(r)) if skip_depth == 0 => {
                let c = resolve_reference(r.as_ref());
                if in_heading {
                    heading_buf.push(c);
                }
                out.push(c);
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    (first_heading, out)
}

fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "div"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "blockquote"
            | "section"
            | "article"
    )
}

fn local_name(raw: &str) -> &str {
    match raw.rsplit_once(':') {
        Some((_, local)) => local,
        None => raw,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    use super::*;

    fn write_epub(path: &Path, entries: &[(&str, &str)]) {
        let file = std::fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        for (name, body) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn markdown_and_plain_text_split_on_headings_and_chunk_long_text() {
        let md = "# Prologue\n\nFirst *word* with [a link](https://example.com).\n\n## Chapter Two\n\nSecond paragraph.\n";
        let chapters = chapters_from_plain_text(md, true).unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Prologue");
        assert_eq!(chapters[0].text, "First word with a link.");
        assert_eq!(chapters[1].title, "Chapter Two");
        assert_eq!(chapters[1].text, "Second paragraph.");

        // Long text with no headings splits into <= CHUNK_CHARS chunks.
        let para = "word ".repeat(3_000); // 15,000 chars
        let long = format!("{para}\n\n{para}");
        let chunks = chapters_from_plain_text(&long, false).unwrap();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].title, "Part 1");
        assert_eq!(chunks[1].title, "Part 2");
    }

    /// `don&#8217;t` must not be read aloud as "dont", and a stray `&` must not end a chapter.
    #[test]
    fn character_references_and_stray_ampersands_are_kept() {
        let (heading, text) = extract_xhtml_text(
            "<html><body><h1>Tom &amp; Jerry<br/>R&eacute;sum&#233;</h1><p>don&#8217;t word&#160;word one&mdash;two&hellip; a&#x2014;b x&nosuch;y 5&yuml;</p><p>Q & A, then more.</p><p>The end.</p></body></html>",
        );
        assert_eq!(heading.as_deref(), Some("Tom & Jerry R\u{e9}sum\u{e9}"));
        assert!(
            text.contains(
                "don\u{2019}t word\u{a0}word one\u{2014}two\u{2026} a\u{2014}b x y 5\u{ff}"
            ),
            "{text}"
        );
        assert!(text.contains("Q & A, then more."), "{text}");
        assert!(text.contains("The end."), "{text}");
        assert_eq!(resolve_reference("nbsp"), '\u{a0}');
        assert_eq!(resolve_reference("times"), '\u{d7}');
        assert_eq!(resolve_reference("#0"), ' ');

        let titles = parse_ncx_titles(
            r#"<ncx><navPoint><navLabel><text>Tom &amp; Jerry &#8212; Q & A</text></navLabel><content src="a.xhtml"/></navPoint></ncx>"#,
            |src| Some(src.to_string()),
        );
        assert_eq!(titles["a.xhtml"], "Tom & Jerry \u{2014} Q & A");
    }

    #[test]
    fn only_numbered_chapter_lines_are_headings() {
        let prose = "He sat by the window, and\npart of the reason he had come was\nchapter and verse of\npart one of the plan, as told in\nChapter 2. After that he left.\n";
        let chapters = chapters_from_plain_text(prose, false).unwrap();
        assert_eq!(chapters.len(), 1, "{chapters:?}");
        assert!(
            chapters[0]
                .text
                .contains("part of the reason he had come was chapter and verse")
        );
        assert!(chapters[0].text.contains("Chapter 2. After that"));

        let book = "PART ONE\nChapter I\nIt began.\nChapter 2\nIt went on.\n\nChapter the Third\n\nMore.\n\nchapter twenty-one: The Sea\nWaves.\nChapter 22 \u{2014} Home\nDone.\n\nPart of it was true.\n\nPart one of the plan was done.\n\nPart civil servant, part spy.\n";
        let titles: Vec<String> = chapters_from_plain_text(book, false)
            .unwrap()
            .into_iter()
            .map(|c| c.title)
            .collect();
        assert_eq!(
            titles,
            [
                "Chapter I",
                "Chapter 2",
                "Chapter the Third",
                "chapter twenty-one: The Sea",
                "Chapter 22 \u{2014} Home"
            ]
        );
    }

    #[test]
    fn code_fences_hold_no_headings_and_keep_their_text() {
        let md = "# Setup\n\n```sh\n# install deps\npip install a_b *.whl\n```\n\nThen ```x``` runs.\n\n~~~\n```\n# not one\n~~~\n\n# Use\n\nRun it.\n";
        let chapters = chapters_from_plain_text(md, true).unwrap();
        assert_eq!(chapters.len(), 2, "{chapters:?}");
        assert_eq!(chapters[0].title, "Setup");
        assert_eq!(
            chapters[0].text,
            "# install deps pip install a_b *.whl\n\nThen x runs.\n\n``` # not one"
        );
        assert_eq!(chapters[1].title, "Use");
    }

    #[test]
    fn a_byte_order_mark_does_not_hide_the_first_heading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        std::fs::write(&path, "\u{feff}# Prologue\r\n\r\nText.\r\n").unwrap();
        let chapters = read_text_file(&path, true).unwrap();
        assert_eq!(chapters[0].title, "Prologue");
        assert_eq!(chapters[0].text, "Text.");
    }

    #[test]
    fn only_emphasis_marks_are_removed_from_markdown() {
        for (line, want) in [
            ("Set MAX_FILE_SIZE to 2 * 3", "Set MAX_FILE_SIZE to 2 * 3"),
            ("2*3 is **six** and _not_ *five*", "2*3 is six and not five"),
            ("![A cat](cat.png) sat!", "A cat sat!"),
            ("Wow![link](x) and ![no", "Wowlink and ![no"),
            ("* a bullet with `code`", " a bullet with code"),
            ("  * nested", "   nested"),
        ] {
            assert_eq!(strip_inline_markdown(line), want, "{line}");
        }
    }

    const CONTAINER: &str = r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#;

    #[test]
    fn encoded_addresses_and_contents_in_another_folder_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let epub = dir.path().join("book.epub");
        write_epub(
            &epub,
            &[
                ("META-INF/container.xml", CONTAINER),
                (
                    "OEBPS/content.opf",
                    r#"<package><metadata><title>Q & A</title></metadata><manifest><item id="ncx" href="toc/toc.ncx" media-type="application/x-dtbncx+xml"/><item id="c1" href="Text/Chapter%201.xhtml"/><item id="c2" href="Text/caf%C3%A9.xhtml"/><item id="c3" href="Text/50%25.xhtml"/><item id="c4" href="Text/raw%20name.xhtml"/><item id="c5" href="%2e%2e/Text%2Fx.xhtml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/><itemref idref="c3"/><itemref idref="c4"/><itemref idref="c5"/></spine></package>"#,
                ),
                (
                    "OEBPS/toc/toc.ncx",
                    r#"<ncx><navMap><navPoint><navLabel><text>Opening</text></navLabel><content src="../Text/Chapter%201.xhtml#top"/></navPoint></navMap></ncx>"#,
                ),
                (
                    "OEBPS/Text/Chapter 1.xhtml",
                    "<html><body><p>One.</p></body></html>",
                ),
                (
                    "OEBPS/Text/caf\u{e9}.xhtml",
                    "<html><body><p>Two.</p></body></html>",
                ),
                (
                    "OEBPS/Text/50%.xhtml",
                    "<html><body><p>Three.</p></body></html>",
                ),
                // Listed under its file name as it is, percent sign and all.
                (
                    "OEBPS/Text/raw%20name.xhtml",
                    "<html><body><p>Four.</p></body></html>",
                ),
                ("Text/x.xhtml", "<html><body><p>Never.</p></body></html>"),
            ],
        );
        let chapters = read_epub(&epub).unwrap();
        let texts: Vec<&str> = chapters.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, ["One.", "Two.", "Three.", "Four."]);
        assert_eq!(chapters[0].title, "Opening");
    }

    #[test]
    fn a_book_with_more_items_than_chapters_keeps_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let epub = dir.path().join("long.epub");
        let count = MAX_CHAPTERS + 50;
        let (mut items, mut refs) = (String::new(), String::new());
        for i in 0..count {
            items.push_str(&format!(r#"<item id="c{i}" href="{i}.xhtml"/>"#));
            refs.push_str(&format!(r#"<itemref idref="c{i}"/>"#));
        }
        let opf = format!("<package><manifest>{items}</manifest><spine>{refs}</spine></package>");
        let bodies: Vec<(String, String)> = (0..count)
            .map(|i| {
                (
                    format!("OEBPS/{i}.xhtml"),
                    format!("<p>Item number {i}.</p>"),
                )
            })
            .collect();
        let mut entries = vec![
            ("META-INF/container.xml", CONTAINER),
            ("OEBPS/content.opf", opf.as_str()),
        ];
        entries.extend(bodies.iter().map(|(n, b)| (n.as_str(), b.as_str())));
        write_epub(&epub, &entries);
        let chapters = read_epub(&epub).unwrap();
        assert_eq!(chapters.len(), MAX_CHAPTERS);
        assert!(
            chapters[MAX_CHAPTERS - 1]
                .text
                .contains(&format!("Item number {}.", count - 1))
        );
    }

    #[test]
    fn a_large_picture_does_not_refuse_the_book() {
        let dir = tempfile::tempdir().unwrap();
        let epub = dir.path().join("pictures.epub");
        let picture = "P".repeat(MAX_ZIP_ENTRY_BYTES as usize + 1);
        write_epub(
            &epub,
            &[
                ("META-INF/container.xml", CONTAINER),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="p" href="big.jpg"/><item id="c1" href="ch1.xhtml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
                ),
                ("OEBPS/big.jpg", &picture),
                ("OEBPS/ch1.xhtml", "<p>Text.</p>"),
            ],
        );
        assert_eq!(read_epub(&epub).unwrap()[0].text, "Text.");
    }

    #[test]
    fn epub_reads_spine_and_ncx_titles_and_rejects_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let epub = dir.path().join("book.epub");
        write_epub(
            &epub,
            &[
                (
                    "META-INF/container.xml",
                    r#"<?xml version="1.0"?><container version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
                ),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/></manifest><spine toc="ncx"><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#,
                ),
                (
                    "OEBPS/toc.ncx",
                    r#"<ncx><navMap><navPoint><navLabel><text>Opening</text></navLabel><content src="ch1.xhtml"/></navPoint></navMap></ncx>"#,
                ),
                (
                    "OEBPS/ch1.xhtml",
                    r#"<html><head><title>Ignored</title><style>p{}</style></head><body><h1>First</h1><p>Hello &amp; welcome.</p></body></html>"#,
                ),
                (
                    "OEBPS/ch2.xhtml",
                    r#"<html><body><h2>Second Heading</h2><p>Another chapter.</p></body></html>"#,
                ),
            ],
        );
        let chapters = read_epub(&epub).unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Opening");
        assert!(chapters[0].text.contains("Hello & welcome."));
        assert!(!chapters[0].text.contains("Ignored"));
        assert_eq!(chapters[1].title, "Second Heading");
        assert!(chapters[1].text.contains("Another chapter."));

        // Path traversal entry in zip is rejected.
        let evil = dir.path().join("evil.epub");
        write_epub(&evil, &[("../escape.txt", "boom")]);
        assert_eq!(read_epub(&evil), Err(ChapterError::Unreadable));

        // High-compression zip bomb chapter with honest headers is rejected by the pre-scan ratio check.
        let bomb_body = format!(
            "<html><body><p>{}</p></body></html>",
            "A".repeat(2 * 1024 * 1024)
        );
        let bomb = dir.path().join("bomb.epub");
        write_epub(
            &bomb,
            &[
                (
                    "META-INF/container.xml",
                    r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
                ),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="c1" href="ch1.xhtml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
                ),
                ("OEBPS/ch1.xhtml", &bomb_body),
            ],
        );
        assert_eq!(read_epub(&bomb), Err(ChapterError::Unreadable));
    }

    fn forge_uncompressed_size(zip_path: &Path, entry_name: &str, fake_size: u32) {
        let mut data = std::fs::read(zip_path).unwrap();
        let name = entry_name.as_bytes();
        let fake_le = fake_size.to_le_bytes();
        let mut patched_local = 0usize;
        let mut patched_central = 0usize;
        for i in 0..data.len() {
            // Local file header: PK\x03\x04, uncompressed size @ +22, name_len @ +26, name @ +30.
            if data[i..].starts_with(b"PK\x03\x04") && i + 30 + name.len() <= data.len() {
                let name_len = u16::from_le_bytes([data[i + 26], data[i + 27]]) as usize;
                if name_len == name.len() && &data[i + 30..i + 30 + name_len] == name {
                    data[i + 22..i + 26].copy_from_slice(&fake_le);
                    patched_local += 1;
                }
            }
            // Central directory header: PK\x01\x02, uncompressed size @ +24, name_len @ +28, name @ +46.
            if data[i..].starts_with(b"PK\x01\x02") && i + 46 + name.len() <= data.len() {
                let name_len = u16::from_le_bytes([data[i + 28], data[i + 29]]) as usize;
                if name_len == name.len() && &data[i + 46..i + 46 + name_len] == name {
                    data[i + 24..i + 28].copy_from_slice(&fake_le);
                    patched_central += 1;
                }
            }
        }
        assert_eq!(patched_local, 1, "expected 1 local header for {entry_name}");
        assert_eq!(
            patched_central, 1,
            "expected 1 central directory header for {entry_name}"
        );
        std::fs::write(zip_path, data).unwrap();
    }

    #[test]
    fn forged_epub_ratio_cap_hits_counting_reader_and_aborts() {
        let dir = tempfile::tempdir().unwrap();
        // 2 MiB of 'A' deflates to ~2 KiB -> ratio ~1000x (> MAX_ZIP_RATIO = 100 and > 64 KiB floor,
        // yet far below MAX_ZIP_ENTRY_BYTES = 16 MiB).
        let bomb_body = format!(
            "<html><body><p>{}</p></body></html>",
            "A".repeat(2 * 1024 * 1024)
        );

        // Case 1: valid chapter followed by forged-header bomb spine entry must abort with TooLarge,
        // not silently skip the bomb entry and return [ch1].
        let forged_spine = dir.path().join("forged_spine.epub");
        write_epub(
            &forged_spine,
            &[
                (
                    "META-INF/container.xml",
                    r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
                ),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="c1" href="ch1.xhtml"/><item id="c2" href="bomb.xhtml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#,
                ),
                (
                    "OEBPS/ch1.xhtml",
                    r#"<html><body><h1>One</h1><p>Valid chapter.</p></body></html>"#,
                ),
                ("OEBPS/bomb.xhtml", &bomb_body),
            ],
        );
        forge_uncompressed_size(&forged_spine, "OEBPS/bomb.xhtml", 100);

        // Verify read_zip_string propagates zip's declared-size abort as TooLarge without
        // consuming remaining_total (zip 9.5.0's Crc32Reader stops at the forged size).
        {
            let file = std::fs::File::open(&forged_spine).unwrap();
            let mut archive = zip::ZipArchive::new(file).unwrap();
            let mut remaining = MAX_ZIP_TOTAL_BYTES;
            assert_eq!(
                read_zip_string(&mut archive, "OEBPS/bomb.xhtml", &mut remaining),
                Err(ChapterError::TooLarge)
            );
            assert_eq!(remaining, MAX_ZIP_TOTAL_BYTES);
        }
        assert_eq!(read_epub(&forged_spine), Err(ChapterError::TooLarge));

        // Case 2: forged-header bomb in NCX table of contents must not be swallowed by ncx_titles.
        let forged_ncx = dir.path().join("forged_ncx.epub");
        write_epub(
            &forged_ncx,
            &[
                (
                    "META-INF/container.xml",
                    r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
                ),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="ncx" href="toc.ncx"/><item id="c1" href="ch1.xhtml"/></manifest><spine toc="ncx"><itemref idref="c1"/></spine></package>"#,
                ),
                ("OEBPS/toc.ncx", &bomb_body),
                (
                    "OEBPS/ch1.xhtml",
                    r#"<html><body><h1>One</h1><p>Valid chapter.</p></body></html>"#,
                ),
            ],
        );
        forge_uncompressed_size(&forged_ncx, "OEBPS/toc.ncx", 100);
        assert_eq!(read_epub(&forged_ncx), Err(ChapterError::TooLarge));
    }

    /// Generates an honest deflated payload where `unpacked / compressed == MAX_ZIP_RATIO`
    /// and `unpacked > compressed * MAX_ZIP_RATIO` (and `unpacked > 64 KiB`), so both the
    /// integer-division pre-scan and zip's declared-size check pass while `CountingReader`
    /// itself aborts the stream.
    fn make_ratio_edge_payload(dir: &Path) -> String {
        let mut state: u64 = 0x5EED_CAFE_BABE_1234;
        let mut prefix = String::with_capacity(1024);
        for _ in 0..1024 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let idx = (state >> 33) as usize % 62;
            let ch = match idx {
                0..=25 => b'a' + idx as u8,
                26..=51 => b'A' + (idx as u8 - 26),
                _ => b'0' + (idx as u8 - 52),
            };
            prefix.push(ch as char);
        }
        let probe = dir.join("probe.epub");
        let mut pad = 120_000usize;
        for _ in 0..12 {
            let body = format!("<p>{prefix}{}</p>", "A".repeat(pad));
            write_epub(&probe, &[("probe.xhtml", &body)]);
            let file = std::fs::File::open(&probe).unwrap();
            let mut archive = zip::ZipArchive::new(file).unwrap();
            let entry = archive.by_index_raw(0).unwrap();
            let unpacked = entry.size();
            let compressed = entry.compressed_size().max(1);
            let ratio_cap = compressed.saturating_mul(MAX_ZIP_RATIO).max(64 * 1024);
            if unpacked > ratio_cap && unpacked / compressed == MAX_ZIP_RATIO {
                return body;
            }
            // Aim squarely at the middle of (MAX_ZIP_RATIO * compressed, (MAX_ZIP_RATIO + 1) * compressed).
            let target = compressed * MAX_ZIP_RATIO + compressed / 2;
            let overhead = body.len() - pad;
            pad = (target as usize).saturating_sub(overhead);
        }
        panic!("could not construct ratio-edge payload");
    }

    #[test]
    fn counting_reader_ratio_cap_aborts_spine_and_ncx() {
        let dir = tempfile::tempdir().unwrap();
        let edge_body = make_ratio_edge_payload(dir.path());

        let spine_epub = dir.path().join("edge_spine.epub");
        write_epub(
            &spine_epub,
            &[
                (
                    "META-INF/container.xml",
                    r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
                ),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="c1" href="ch1.xhtml"/><item id="c2" href="edge.xhtml"/></manifest><spine><itemref idref="c1"/><itemref idref="c2"/></spine></package>"#,
                ),
                (
                    "OEBPS/ch1.xhtml",
                    r#"<html><body><h1>One</h1><p>Valid chapter.</p></body></html>"#,
                ),
                ("OEBPS/edge.xhtml", &edge_body),
            ],
        );

        // Directly verify CountingReader fires inside read_zip_string with full budget.
        {
            let file = std::fs::File::open(&spine_epub).unwrap();
            let mut archive = zip::ZipArchive::new(file).unwrap();
            let mut remaining = MAX_ZIP_TOTAL_BYTES;
            assert_eq!(
                read_zip_string(&mut archive, "OEBPS/edge.xhtml", &mut remaining),
                Err(ChapterError::TooLarge)
            );
            assert_eq!(remaining, MAX_ZIP_TOTAL_BYTES);
        }
        // Spine loop must propagate TooLarge instead of silently skipping edge.xhtml.
        assert_eq!(read_epub(&spine_epub), Err(ChapterError::TooLarge));

        // NCX lookup must propagate TooLarge instead of swallowing it via .ok().
        let ncx_epub = dir.path().join("edge_ncx.epub");
        write_epub(
            &ncx_epub,
            &[
                (
                    "META-INF/container.xml",
                    r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#,
                ),
                (
                    "OEBPS/content.opf",
                    r#"<package><manifest><item id="ncx" href="toc.ncx"/><item id="c1" href="ch1.xhtml"/></manifest><spine toc="ncx"><itemref idref="c1"/></spine></package>"#,
                ),
                ("OEBPS/toc.ncx", &edge_body),
                (
                    "OEBPS/ch1.xhtml",
                    r#"<html><body><h1>One</h1><p>Valid chapter.</p></body></html>"#,
                ),
            ],
        );
        assert_eq!(read_epub(&ncx_epub), Err(ChapterError::TooLarge));
    }

    #[test]
    fn pdf_pages_use_toc_when_present_or_chunk_otherwise() {
        let pages = PdfPages {
            pages: vec![
                "Page one text.".into(),
                "Page two text.".into(),
                "Page three text.".into(),
            ],
            toc: vec![
                pdf::TocEntry {
                    title: "Intro".into(),
                    page: 0,
                },
                pdf::TocEntry {
                    title: "Body".into(),
                    page: 2,
                },
            ],
        };
        let chapters = chapters_from_pdf(pages).unwrap();
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].title, "Intro");
        assert!(chapters[0].text.contains("Page one text."));
        assert!(chapters[0].text.contains("Page two text."));
        assert_eq!(chapters[1].title, "Body");
        assert_eq!(chapters[1].text, "Page three text.");
    }
}
