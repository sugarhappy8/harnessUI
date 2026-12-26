//! Document chapter extraction for Voice's *Read a document* (0.7.0 C21).
//!
//! Splits EPUB, PDF (via [`crate::pdf::extract_pages`]), plain text (`.txt`), and Markdown (`.md`)
//! documents into ordered [`Chapter`]s ready for speech synthesis.
//!
//! Safety limits:
//! - Source file size capped at [`MAX_FILE_BYTES`] (64 MiB).
//! - Total extracted text capped at [`MAX_TOTAL_CHARS`] (2,000,000 characters).
//! - Chapter count capped at [`MAX_CHAPTERS`] (300 chapters).
//! - EPUB zip entries are checked for path traversal, entry count, per-entry size, total unpacked
//!   size, and compression ratio (zip-bomb defense) before reading, with bounded `.take()` reads.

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
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut current_title: Option<String> = None;
    let mut current_body = String::new();

    for line in normalized.lines() {
        let heading = detect_heading(line, is_markdown);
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
    let ncx_titles = match ncx_href.and_then(|href| resolve_zip_rel(&opf_dir, &href)) {
        Some(full) => match read_zip_string(&mut archive, &full, &mut remaining_total) {
            Ok(xml) => parse_ncx_titles(&xml, &opf_dir),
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
        let Some(entry_path) = resolve_zip_rel(&opf_dir, href) else {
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
        if chapters.len() >= MAX_CHAPTERS {
            break;
        }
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

fn detect_heading(line: &str, is_markdown: bool) -> Option<String> {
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
    let lower = trimmed.to_ascii_lowercase();
    if (lower.starts_with("chapter ") || lower.starts_with("part ")) && trimmed.len() <= 100 {
        return Some(clean_title(trimmed));
    }
    None
}

fn strip_inline_markdown(line: &str) -> String {
    let trimmed = line.trim_start();
    // Skip fenced code delimiters and horizontal rules.
    if trimmed.starts_with("```") || trimmed == "---" || trimmed == "***" {
        return String::new();
    }
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            // [label](url) -> label
            if let Some(close_b) = chars[i + 1..].iter().position(|&c| c == ']') {
                let close_b = i + 1 + close_b;
                if chars.get(close_b + 1) == Some(&'(')
                    && let Some(close_p) = chars[close_b + 2..].iter().position(|&c| c == ')')
                {
                    for &c in &chars[i + 1..close_b] {
                        out.push(c);
                    }
                    i = close_b + 2 + close_p + 1;
                    continue;
                }
            }
        }
        if matches!(chars[i], '*' | '_' | '`') {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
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

fn resolve_zip_rel(base_dir: &str, rel: &str) -> Option<String> {
    let clean_rel = rel.split('#').next().unwrap_or(rel);
    if clean_rel.is_empty() || clean_rel.contains('\\') || clean_rel.starts_with('/') {
        return None;
    }
    let mut stack: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for part in clean_rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            other => stack.push(other),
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

fn parse_ncx_titles(xml: &str, opf_dir: &str) -> HashMap<String, String> {
    let mut titles = HashMap::new();
    let mut reader = Reader::from_str(xml);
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
                    record_ncx_src(&e, opf_dir, &current_label, &mut titles);
                }
            }
            Ok(Event::Empty(e)) => {
                if local_name(e.name().as_ref()) == "content" {
                    record_ncx_src(&e, opf_dir, &current_label, &mut titles);
                }
            }
            Ok(Event::Text(t)) if in_text => {
                current_label.push_str(t.as_ref());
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
    opf_dir: &str,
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
            && let Some(path) = resolve_zip_rel(opf_dir, &val)
        {
            titles.entry(path).or_insert_with(|| cleaned.clone());
        }
    }
}

fn extract_xhtml_text(xhtml: &str) -> (Option<String>, String) {
    let mut reader = Reader::from_str(xhtml);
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
                let replacement = match r.as_ref() {
                    "amp" => Some("&"),
                    "lt" => Some("<"),
                    "gt" => Some(">"),
                    "quot" => Some("\""),
                    "apos" => Some("'"),
                    "nbsp" => Some(" "),
                    _ => None,
                };
                if let Some(s) = replacement {
                    if in_heading {
                        heading_buf.push_str(s);
                    }
                    out.push_str(s);
                }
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
