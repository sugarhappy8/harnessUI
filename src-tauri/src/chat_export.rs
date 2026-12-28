//! [0.5.0 C2.1] Chat export: Markdown, self-contained offline web page, print-to-PDF HTML,
//! and bulk Export all chats.
//!
//! Pure formatting and file-writing functions take `&store::Store` and plain paths so unit
//! tests run against `Store::open_in_memory()` without a Tauri `AppHandle`. Every Tauri
//! command handler checks `only_main_window` and validates paths before touching the disk.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, TextMergeStream};
use regex::Regex;
use serde::{Deserialize, Serialize};
use store::{ArtifactKind, Chat, ChatId, ListChats, Message, Role, Store};
use tauri::{AppHandle, Emitter, Manager, State, Window};
use tauri_plugin_opener::OpenerExt;

use crate::artifacts::{export_target, extension};
use crate::chat::text_of;
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::permissions::{forbidden_for_tools, overlaps};
use crate::state::AppState;
use crate::turns::shown_result_text;

/// What the person ticked in the dialog.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    pub attachments: bool,
    pub reasoning: bool,
    pub tools: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Markdown,
    Html,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }
}

/// Maximum length of any label string sent by the webview.
const MAX_LABEL_CHARS: usize = 200;
/// Maximum number of tool name entries accepted from the webview.
const MAX_TOOL_NAMES: usize = 4_000;

/// The words the exported file holds, sent by the webview from `src/lib/words.ts`
/// (`EXPORT_WORDS.file`) together with plain tool names. Every field is checked for length.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportWords {
    pub you: String,
    pub assistant: String,
    pub thinking: String,
    pub tool: String,
    pub sources: String,
    pub artifacts: String,
    pub model: String,
    pub started: String,
    pub attached: String,
    pub not_kept: String,
    pub picture_too_big: String,
    pub app_folder: String,
    pub untitled: String,
    pub all_folder: String,
    /// Raw tool name -> the plain name its card shows. At most 4,000 entries of 200 characters.
    #[serde(default)]
    pub tool_names: HashMap<String, String>,
}

impl ExportWords {
    pub fn validate(&self) -> Result<(), String> {
        let fields = [
            &self.you,
            &self.assistant,
            &self.thinking,
            &self.tool,
            &self.sources,
            &self.artifacts,
            &self.model,
            &self.started,
            &self.attached,
            &self.not_kept,
            &self.picture_too_big,
            &self.app_folder,
            &self.untitled,
            &self.all_folder,
        ];
        for f in fields {
            if f.chars().count() > MAX_LABEL_CHARS {
                return Err("An export label is too long.".into());
            }
        }
        if self.tool_names.len() > MAX_TOOL_NAMES {
            return Err("Too many tool names were sent for export.".into());
        }
        for (k, v) in &self.tool_names {
            if k.chars().count() > MAX_LABEL_CHARS || v.chars().count() > MAX_LABEL_CHARS {
                return Err("A tool name is too long for export.".into());
            }
        }
        Ok(())
    }
}

/// What the rows point to, loaded once per chat by [`load_parts`], so the builders stay pure.
pub struct ExportParts {
    pub attachments: HashMap<i64, PartFile>,
    pub artifacts: Vec<ArtifactFile>,
    pub sources: Vec<SourceRef>,
    pub files_folder: Option<String>,
    pub app_folders: Vec<String>,
    pub tz: jiff::tz::TimeZone,
}

pub struct PartFile {
    pub name: String,
    #[allow(dead_code)]
    pub mime: String,
    pub src: PathBuf,
    /// Unique filename inside `files_folder` (for Markdown).
    pub link: String,
    /// Embedded `data:` URL for images on the web page, or `None` if omitted/too big/non-image.
    pub data_url: Option<String>,
    /// True when an image exceeded `PICTURE_MAX` or the page picture budget.
    pub too_big: bool,
}

pub struct ArtifactFile {
    pub title: String,
    pub kind: ArtifactKind,
    pub content: String,
    /// Unique filename inside `files_folder` (for Markdown).
    pub link: String,
}

/// A stored source for a chat (`site` is a web host or a library passage's folder name).
pub struct SourceRef {
    pub n: u32,
    pub title: String,
    pub url: String,
    pub site: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportAllReport {
    pub folder: String,
    pub saved: u32,
    pub failed: Vec<FailedChat>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedChat {
    pub chat_id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportProgressPayload {
    done: u32,
    total: u32,
}

/// Picture budgets: a saved web page, and the page sent to the webview for printing.
pub const PICTURE_MAX: u64 = 20 * 1024 * 1024;
pub const PAGE_PICTURES_MAX: u64 = 200 * 1024 * 1024;
pub const PRINT_PICTURES_MAX: u64 = 32 * 1024 * 1024;

/// Fixed first five lines of every exported web page. Also checked against `src/lib/printPage.ts`.
pub const PAGE_HEAD: &str = "<!DOCTYPE html>\n\
<html lang=\"en\">\n\
<meta charset=\"utf-8\">\n\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'\">\n\
<meta name=\"referrer\" content=\"no-referrer\">\n";

/// Fixed style sheet for exported web pages: 45rem column, system fonts, light/dark via
/// `prefers-color-scheme`, framed code blocks, and clean `@media print`.
pub const PAGE_STYLE: &str = "<style>\n\
:root { color-scheme: light dark; --bg: #ffffff; --surface: #f7f7f9; --fg: #18181b; --muted: #52525b; --border: #e4e4e7; --accent: #2563eb; }\n\
@media (prefers-color-scheme: dark) {\n\
  :root { --bg: #121318; --surface: #1b1d24; --fg: #f4f4f5; --muted: #a1a1aa; --border: #373a47; --accent: #60a5fa; }\n\
}\n\
* { box-sizing: border-box; }\n\
body { margin: 0; padding: 2rem 1.25rem 3rem; background: var(--bg); color: var(--fg); font: 0.9375rem/1.65 system-ui, -apple-system, \"Segoe UI\", Roboto, sans-serif; }\n\
main { max-width: 45rem; margin: 0 auto; }\n\
header { margin-bottom: 1.75rem; padding-bottom: 1rem; border-bottom: 1px solid var(--border); }\n\
header h1 { margin: 0 0 0.25rem; font-size: 1.5rem; line-height: 1.3; }\n\
.meta { margin: 0; font-size: 0.875rem; color: var(--muted); }\n\
article.msg { padding: 1.25rem 0; border-bottom: 1px solid var(--border); }\n\
article.msg:last-of-type { border-bottom: 0; }\n\
.role { margin: 0 0 0.5rem; font-size: 0.875rem; font-weight: 600; color: var(--muted); }\n\
.content > :first-child { margin-top: 0; }\n\
.content > :last-child { margin-bottom: 0; }\n\
a { color: var(--accent); }\n\
a.cite { text-decoration: none; font-size: 0.8em; vertical-align: super; margin-inline: 0.1em; }\n\
pre, code { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 0.84375rem; }\n\
code { background: var(--surface); padding: 0.1em 0.35em; border-radius: 0.35rem; }\n\
figure.code { margin: 0.9rem 0; border: 1px solid var(--border); border-radius: 0.6rem; overflow: hidden; background: var(--surface); }\n\
figure.code figcaption { padding: 0.35rem 0.75rem; font-size: 0.75rem; color: var(--muted); border-bottom: 1px solid var(--border); font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; }\n\
figure.code pre, pre.raw { margin: 0; padding: 0.75rem; overflow-x: auto; line-height: 1.7; background: var(--surface); }\n\
pre.raw { border: 1px solid var(--border); border-radius: 0.6rem; }\n\
figure.code pre code { background: transparent; padding: 0; }\n\
blockquote { margin: 0.75rem 0; padding-left: 0.9rem; border-left: 3px solid var(--border); color: var(--muted); }\n\
table { border-collapse: collapse; margin: 0.9rem 0; max-width: 100%; display: block; overflow-x: auto; }\n\
th, td { border: 1px solid var(--border); padding: 0.4rem 0.65rem; text-align: left; }\n\
th { background: var(--surface); }\n\
details.thinking { margin: 0 0 0.75rem; padding: 0.6rem 0.85rem; border: 1px solid var(--border); border-radius: 0.6rem; background: var(--surface); }\n\
details.thinking summary { cursor: pointer; font-weight: 600; font-size: 0.875rem; color: var(--muted); }\n\
.tool-line, .att-line { margin: 0.4rem 0; font-size: 0.875rem; color: var(--muted); }\n\
.att-img { display: block; max-width: 100%; height: auto; margin: 0.75rem 0; border-radius: 0.6rem; border: 1px solid var(--border); }\n\
section.artifacts, section.sources { margin-top: 2rem; padding-top: 1.25rem; border-top: 1px solid var(--border); }\n\
section.sources ol { list-style: none; padding-left: 0; }\n\
section.sources li { margin: 0.35rem 0; }\n\
@media print { body { background: #ffffff; color: #000000; padding: 0; } main { max-width: none; } figure.code, details.thinking { break-inside: avoid; } }\n\
</style>\n";

static EXPORT_ALL_RUNNING: AtomicBool = AtomicBool::new(false);

struct RunningGuard;
impl Drop for RunningGuard {
    fn drop(&mut self) {
        EXPORT_ALL_RUNNING.store(false, Ordering::SeqCst);
    }
}

/// Escapes HTML text and attribute values (`&`, `<`, `>`, `"`, `'`).
fn attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn is_http_url(url: &str) -> bool {
    let bytes = url.trim().as_bytes();
    bytes
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"http://"))
        || bytes
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case(b"https://"))
}

fn clean_code_class(lang: &str) -> String {
    lang.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | '#'))
        .collect()
}

/// Collapses newlines, carriage returns and tabs into single spaces and trims ends.
fn one_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = true;
    for ch in s.chars() {
        if matches!(ch, '\r' | '\n' | '\t' | ' ') {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Escapes `\`, `[`, `]`, `<`, `>` for Markdown link labels and inline text.
fn escape_md_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '\\' | '[' | ']' | '<' | '>') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// Percent-encodes spaces, `<`, `>` and ASCII control characters for Markdown `<url>` links.
fn encode_md_url(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for ch in url.chars() {
        if ch == ' ' || ch == '<' || ch == '>' || (ch as u32) <= 0x1f || ch == '\x7f' {
            out.push_str(&format!("%{:02X}", ch as u32));
        } else {
            out.push(ch);
        }
    }
    out
}

fn is_windows_device_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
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

fn clean_stem_raw(raw: &str) -> String {
    let mut mapped = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            mapped.push(' ');
        } else {
            mapped.push(ch);
        }
    }
    let folded = one_line(&mapped);
    let trimmed = folded.trim_matches(|c: char| c == '.' || c == ' ');
    let cut: String = trimmed.chars().take(80).collect();
    let cut = cut.trim_end_matches(['.', ' ']);
    if cut.is_empty() {
        return String::new();
    }
    if is_windows_device_name(cut) {
        format!("{cut}_")
    } else {
        cut.to_owned()
    }
}

/// Safe single-segment file stem, following `src/components/artifacts/when.ts`'s `fileName`
/// plus Windows reserved device names (`CON`, `NUL`, …). Never contains path separators or `..`.
pub(crate) fn file_stem(title: &str, untitled: &str) -> String {
    let cleaned = clean_stem_raw(title);
    if !cleaned.is_empty() {
        return cleaned;
    }
    let fallback = clean_stem_raw(untitled);
    if !fallback.is_empty() {
        fallback
    } else {
        "Chat".to_owned()
    }
}

/// Safe single-segment filename keeping a safe extension if present.
fn safe_attachment_parts(file_name: &str, fallback_stem: &str) -> (String, String) {
    let p = Path::new(file_name);
    let raw_ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            e.chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(16)
                .collect::<String>()
        })
        .unwrap_or_default();
    let raw_stem = if !raw_ext.is_empty() {
        p.file_stem().and_then(|s| s.to_str()).unwrap_or(file_name)
    } else {
        file_name
    };
    (file_stem(raw_stem, fallback_stem), raw_ext)
}

/// Returns `folder/stem.ext`, or `folder/stem (2).ext`, `folder/stem (3).ext`, … until unused.
/// When `ext` is empty, returns a folder or extensionless name (`stem`, `stem (2)`, …).
pub(crate) fn unique_name(folder: &Path, stem: &str, ext: &str) -> PathBuf {
    let format_one = |n: u32| -> String {
        let base = if n == 1 {
            stem.to_owned()
        } else {
            format!("{stem} ({n})")
        };
        if ext.is_empty() {
            base
        } else {
            format!("{base}.{ext}")
        }
    };
    let mut n = 1u32;
    loop {
        let candidate = folder.join(format_one(n));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

/// Allocates a unique name within an in-memory set (case-insensitive, for files inside a new
/// `<name> files` folder before it is created).
fn reserve_unique(used: &mut HashSet<String>, stem: &str, ext: &str) -> String {
    let mut n = 1u32;
    loop {
        let base = if n == 1 {
            stem.to_owned()
        } else {
            format!("{stem} ({n})")
        };
        let name = if ext.is_empty() {
            base
        } else {
            format!("{base}.{ext}")
        };
        let key = name.to_ascii_lowercase();
        if used.insert(key) {
            return name;
        }
        n += 1;
    }
}

/// Validates a folder chosen for Export all chats: absolute, existing directory, not inside any
/// forbidden app folder.
pub(crate) fn export_folder(path: &str, forbidden: &[PathBuf]) -> Result<PathBuf, String> {
    let chosen = Path::new(path);
    if !chosen.is_absolute() {
        return Err("Choose a folder to save the chats in.".into());
    }
    let folder = dunce::canonicalize(chosen)
        .map_err(|_| "That folder does not exist. Choose another one.".to_owned())?;
    if !folder.is_dir() {
        return Err("That folder does not exist. Choose another one.".into());
    }
    for own in forbidden {
        let own = dunce::canonicalize(own).unwrap_or_else(|_| own.clone());
        if folder.starts_with(&own) {
            return Err("That folder belongs to the app. Choose another one.".into());
        }
    }
    Ok(folder)
}

/// Where the temporary browser-print page goes. Uses `<cache>/exports` when `cache` is given and
/// does not overlap any forbidden folder; otherwise `<temp>/harnessui-export` (Windows, where
/// `app_cache_dir()` equals `app_local_data_dir()`).
pub(crate) fn print_page_folder(
    cache: Option<&Path>,
    temp: &Path,
    forbidden: &[PathBuf],
) -> PathBuf {
    if let Some(c) = cache {
        let canon_cache = dunce::canonicalize(c).unwrap_or_else(|_| c.to_path_buf());
        let blocked = forbidden.iter().any(|f| {
            let cf = dunce::canonicalize(f).unwrap_or_else(|_| f.clone());
            overlaps(&canon_cache, &cf) || overlaps(c, f)
        });
        if !blocked {
            return c.join("exports");
        }
    }
    temp.join("harnessui-export")
}

/// Deletes only plain files named `chat-<digits>.html` directly inside `folder`. Never touches
/// any other file, sub-directory, or parent folder.
pub(crate) fn clear_print_pages(folder: &Path) -> std::io::Result<()> {
    let entries = match std::fs::read_dir(folder) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        // Use symlink_metadata so we never follow symlinks or remove directories.
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if is_print_page_name(&name) {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

fn is_print_page_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("chat-") else {
        return false;
    };
    let Some(digits) = rest.strip_suffix(".html") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Collects all string variants of the forbidden folders (as-given and canonical, `/` and `\`),
/// longest first so deeper paths are replaced before shorter prefixes.
fn app_folder_variants(forbidden: &[PathBuf]) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    for p in forbidden {
        let mut add = |path: &Path| {
            let s = path.to_string_lossy();
            let trimmed = s.trim_end_matches(['/', '\\']);
            if trimmed.len() >= 2 {
                set.insert(trimmed.to_owned());
                set.insert(trimmed.replace('\\', "/"));
                set.insert(trimmed.replace('/', "\\"));
            }
        };
        add(p);
        if let Ok(canon) = dunce::canonicalize(p) {
            add(&canon);
        }
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    out
}

/// Replaces occurrences of `needles` in `text` with `replacement`. `ignore_case` is `cfg!(windows)`
/// in production and configurable for unit tests.
pub(crate) fn scrub_folders_with_case(
    text: &str,
    needles: &[String],
    replacement: &str,
    ignore_case: bool,
) -> String {
    let mut current = text.to_owned();
    for needle in needles {
        if needle.is_empty() {
            continue;
        }
        if !ignore_case {
            current = current.replace(needle.as_str(), replacement);
        } else {
            current = replace_ascii_case_insensitive(&current, needle, replacement);
        }
    }
    current
}

fn replace_ascii_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    // Match case-insensitively on Unicode lowercased chars for paths (handles ASCII and non-ASCII).
    let needle: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let mut out = String::with_capacity(haystack.len());
    let mut kept = 0usize;
    for (at, _) in haystack.char_indices() {
        // Inside the text a match just replaced.
        if at < kept {
            continue;
        }
        if let Some(len) = lowercase_match(&haystack[at..], &needle) {
            out.push_str(&haystack[kept..at]);
            out.push_str(replacement);
            kept = at + len;
        }
    }
    out.push_str(&haystack[kept..]);
    out
}

/// How many bytes at the start of `text` read as `needle` (lowercased characters).
fn lowercase_match(text: &str, needle: &[char]) -> Option<usize> {
    let mut left = needle.iter();
    for (at, ch) in text.char_indices() {
        for lower in ch.to_lowercase() {
            match left.next() {
                Some(want) if *want == lower => {}
                Some(_) => return None,
                None => break,
            }
        }
        if left.as_slice().is_empty() {
            return Some(at + ch.len_utf8());
        }
    }
    None
}

fn scrub(text: &str, parts: &ExportParts, words: &ExportWords) -> String {
    scrub_folders_with_case(text, &parts.app_folders, &words.app_folder, cfg!(windows))
}

fn format_date(unix_ms: i64, tz: &jiff::tz::TimeZone) -> String {
    let ts = jiff::Timestamp::from_millisecond(unix_ms).unwrap_or(jiff::Timestamp::UNIX_EPOCH);
    let zoned = ts.to_zoned(tz.clone());
    zoned.date().to_string()
}

/// Display model name from a `model_ref`: file basename for `local:<path>`, model id for
/// `remote:<endpoint>:<id>`, or `None` for unknown/missing refs. Never returns raw paths or refs.
fn model_display_name(chat: &Chat, path: &[Message]) -> Option<String> {
    let raw = chat.model_ref.as_deref().or_else(|| {
        path.iter()
            .rev()
            .filter(|m| m.role == Role::Assistant)
            .find_map(|m| m.model_ref.as_deref())
    })?;
    if let Some(local) = raw.strip_prefix("local:") {
        let name = local.rsplit(['/', '\\']).next().unwrap_or("");
        if name.is_empty() {
            None
        } else {
            Some(name.to_owned())
        }
    } else if let Some(rest) = raw.strip_prefix("remote:") {
        let (_, id) = rest.split_once(':')?;
        if id.is_empty() {
            None
        } else {
            Some(id.to_owned())
        }
    } else {
        None
    }
}

fn citation_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\[([1-9]\d{0,2}(?:\s*,\s*[1-9]\d{0,2}){0,5})\]").expect("valid citation regex")
    })
}

/// Splits text into plain spans and known citation numbers, matching `src/components/sources/citations.ts`.
enum CitePiece<'a> {
    Text(&'a str),
    Cite(u32),
}

fn split_citations<'a>(text: &'a str, known: &HashSet<u32>) -> Vec<CitePiece<'a>> {
    let mut pieces = Vec::new();
    let mut last = 0usize;
    for caps in citation_regex().captures_iter(text) {
        let full = caps.get(0).expect("full match");
        let inner = caps.get(1).expect("group 1").as_str();
        let nums: Vec<u32> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<u32>().ok())
            .collect();
        if nums.is_empty() {
            continue;
        }
        // Single `[n]` links only if known; multi `[1, 2]` links only if every number is known.
        if !nums.iter().all(|n| known.contains(n)) {
            continue;
        }
        if full.start() > last {
            pieces.push(CitePiece::Text(&text[last..full.start()]));
        }
        for n in nums {
            pieces.push(CitePiece::Cite(n));
        }
        last = full.end();
    }
    if last < text.len() {
        pieces.push(CitePiece::Text(&text[last..]));
    }
    pieces
}

fn collect_cited_numbers(text: &str, known: &HashSet<u32>, out: &mut BTreeSet<u32>) {
    for piece in split_citations(text, known) {
        if let CitePiece::Cite(n) = piece {
            out.insert(n);
        }
    }
}

/// Extracts `(attachment_id, fallback_name, is_image)` parts from a user message's JSON content.
fn message_attachment_parts(content: &serde_json::Value) -> Vec<(i64, Option<String>, bool)> {
    let Some(parts) = content.as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for p in parts {
        let Some(kind) = p.get("type").and_then(|t| t.as_str()) else {
            continue;
        };
        if (kind == "image" || kind == "document")
            && let Some(id) = p.get("attachment_id").and_then(|v| v.as_i64())
        {
            let name = p.get("name").and_then(|v| v.as_str()).map(str::to_owned);
            out.push((id, name, kind == "image"));
        }
    }
    out
}

fn message_tool_calls(content: &serde_json::Value) -> Vec<agent::CallRecord> {
    let Some(parts) = content.as_array() else {
        return Vec::new();
    };
    parts
        .iter()
        .filter(|p| p.get("type").and_then(|t| t.as_str()) == Some("tool_calls"))
        .filter_map(|p| {
            serde_json::from_value::<Vec<agent::CallRecord>>(p.get("calls")?.clone()).ok()
        })
        .flatten()
        .collect()
}

fn message_tool_result(content: &serde_json::Value) -> Option<agent::ResultRecord> {
    let parts = content.as_array()?;
    let p = parts
        .iter()
        .find(|p| p.get("type").and_then(|t| t.as_str()) == Some("tool_result"))?;
    serde_json::from_value::<agent::ResultRecord>(p.get("result")?.clone()).ok()
}

fn first_meaningful_line(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("[Shortened:"))
        .unwrap_or("");
    let chars: Vec<char> = line.chars().collect();
    if chars.len() > 200 {
        let mut cut: String = chars[..200].iter().collect();
        cut.push('…');
        cut
    } else {
        line.to_owned()
    }
}

/// Builds a map `call_id -> effective tool name` (unwrapping `call_tool`'s `name` argument).
fn call_name_map(path: &[Message]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for msg in path {
        if msg.role != Role::Assistant {
            continue;
        }
        for call in message_tool_calls(&msg.content) {
            let effective = if call.name == "call_tool" {
                call.arguments
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
                    .unwrap_or(call.name)
            } else {
                call.name
            };
            map.insert(call.id, effective);
        }
    }
    map
}

fn tool_line_for_result(
    res: &agent::ResultRecord,
    call_names: &HashMap<String, String>,
    parts: &ExportParts,
    words: &ExportWords,
) -> String {
    let raw_name = call_names
        .get(&res.call_id)
        .map(String::as_str)
        .unwrap_or(res.name.as_str());
    let plain = words
        .tool_names
        .get(raw_name)
        .map(String::as_str)
        .unwrap_or(raw_name);
    let shown = shown_result_text(res);
    let first = scrub(&first_meaningful_line(&shown), parts, words);
    if first.is_empty() {
        format!("{}: {}", words.tool, plain)
    } else {
        format!("{}: {} - {}", words.tool, plain, first)
    }
}

/// Loads attachments, artifacts and sources for a chat once, so [`to_markdown`] and [`to_html`]
/// stay pure functions of rows.
#[allow(clippy::too_many_arguments)]
pub async fn load_parts(
    store: &Store,
    forbidden: &[PathBuf],
    tz: &jiff::tz::TimeZone,
    chat: &Chat,
    format: ExportFormat,
    opts: &ExportOptions,
    pictures_max: u64,
    files_folder: Option<String>,
) -> AppResult<ExportParts> {
    let mut attachments_map: HashMap<i64, PartFile> = HashMap::new();
    let mut used_names: HashSet<String> = HashSet::new();

    let rows = store.attachments_for_chat(chat.id).await?;
    let path_msgs = store.current_path(chat.id).await?;
    let mut referenced_ids: HashSet<i64> = HashSet::new();
    for msg in &path_msgs {
        for (id, _, _) in message_attachment_parts(&msg.content) {
            referenced_ids.insert(id);
        }
    }

    let mut picture_budget_used: u64 = 0;

    for att in rows {
        let (stem, ext) = safe_attachment_parts(&att.file_name, "file");
        let link = reserve_unique(&mut used_names, &stem, &ext);
        let src = PathBuf::from(&att.bytes_path);
        let is_referenced = referenced_ids.contains(&att.id.0);
        let is_image = att.mime.starts_with("image/");

        let mut data_url = None;
        let mut too_big = false;

        if opts.attachments && is_referenced {
            // Verify the file exists and can be read (fails export cleanly if deleted on disk).
            let meta = tokio::fs::metadata(&src).await.map_err(|e| {
                AppError::new(
                    "export_failed",
                    format!(
                        "A file attached to this chat could not be read: {}.",
                        att.file_name
                    ),
                    "Turn off Include attached files and artifacts, then export again.",
                    e.to_string(),
                )
            })?;
            if format == ExportFormat::Html && is_image {
                let len = meta.len();
                if len > PICTURE_MAX || picture_budget_used.saturating_add(len) > pictures_max {
                    too_big = true;
                } else {
                    let bytes = tokio::fs::read(&src).await.map_err(|e| {
                        AppError::new(
                            "export_failed",
                            format!(
                                "A file attached to this chat could not be read: {}.",
                                att.file_name
                            ),
                            "Turn off Include attached files and artifacts, then export again.",
                            e.to_string(),
                        )
                    })?;
                    let actual_len = bytes.len() as u64;
                    if actual_len > PICTURE_MAX
                        || picture_budget_used.saturating_add(actual_len) > pictures_max
                    {
                        too_big = true;
                    } else {
                        picture_budget_used = picture_budget_used.saturating_add(actual_len);
                        let encoded = BASE64.encode(&bytes);
                        data_url = Some(format!("data:{};base64,{}", att.mime, encoded));
                    }
                }
            }
        }

        attachments_map.insert(
            att.id.0,
            PartFile {
                name: att.file_name,
                mime: att.mime,
                src,
                link,
                data_url,
                too_big,
            },
        );
    }

    let mut artifacts = Vec::new();
    if opts.attachments {
        // `list_artifacts` returns most recently updated first; reverse for oldest first.
        let mut art_rows = store.list_artifacts(chat.id).await?;
        art_rows.reverse();
        for art in art_rows {
            if let Some(ver) = store.artifact_version(chat.id, art.id, None).await? {
                let ext = extension(art.kind);
                let stem = file_stem(&art.title, "artifact");
                let link = reserve_unique(&mut used_names, &stem, ext);
                artifacts.push(ArtifactFile {
                    title: art.title,
                    kind: art.kind,
                    content: ver.content,
                    link,
                });
            }
        }
    }

    let source_rows = store.list_sources(chat.id).await?;
    let sources = source_rows
        .into_iter()
        .map(|s| SourceRef {
            n: s.n,
            title: s.title,
            url: s.url,
            site: s.site,
        })
        .collect();

    Ok(ExportParts {
        attachments: attachments_map,
        artifacts,
        sources,
        files_folder,
        app_folders: app_folder_variants(forbidden),
        tz: tz.clone(),
    })
}

fn known_source_numbers(parts: &ExportParts) -> HashSet<u32> {
    parts.sources.iter().map(|s| s.n).collect()
}

fn format_source_md(src: &SourceRef, parts: &ExportParts, words: &ExportWords) -> String {
    let raw_title = one_line(&scrub(&src.title, parts, words));
    let raw_site = one_line(&scrub(&src.site, parts, words));
    if is_http_url(&src.url) {
        let url_clean = encode_md_url(&scrub(src.url.trim(), parts, words));
        let label = if raw_title.is_empty() {
            escape_md_label(&url_clean)
        } else {
            escape_md_label(&raw_title)
        };
        format!("[{}] [{}](<{}>)", src.n, label, url_clean)
    } else {
        let title = if raw_title.is_empty() {
            raw_site.clone()
        } else {
            raw_title
        };
        let title_esc = escape_md_label(&title);
        if raw_site.is_empty() || raw_site == title {
            format!("[{}] {}", src.n, title_esc)
        } else {
            format!("[{}] {} - {}", src.n, title_esc, escape_md_label(&raw_site))
        }
    }
}

fn format_source_html(src: &SourceRef, parts: &ExportParts, words: &ExportWords) -> String {
    let raw_title = one_line(&scrub(&src.title, parts, words));
    let raw_site = one_line(&scrub(&src.site, parts, words));
    if is_http_url(&src.url) {
        let url_clean = scrub(src.url.trim(), parts, words);
        let label = if raw_title.is_empty() {
            url_clean.clone()
        } else {
            raw_title
        };
        format!(
            "<li id=\"source-{n}\">[{n}] <a href=\"{href}\" rel=\"noopener noreferrer\">{label}</a></li>",
            n = src.n,
            href = attr(&url_clean),
            label = attr(&label),
        )
    } else {
        let title = if raw_title.is_empty() {
            raw_site.clone()
        } else {
            raw_title
        };
        let body = if raw_site.is_empty() || raw_site == title {
            attr(&title)
        } else {
            format!("{} - {}", attr(&title), attr(&raw_site))
        };
        format!("<li id=\"source-{n}\">[{n}] {body}</li>", n = src.n)
    }
}

/// Renders a chat's shown branch as a Markdown document. Pure function of rows.
pub fn to_markdown(
    chat: &Chat,
    path: &[Message],
    parts: &ExportParts,
    opts: &ExportOptions,
    words: &ExportWords,
) -> String {
    let mut out = String::new();
    let title = one_line(&scrub(&chat.title, parts, words));
    let title = if title.is_empty() {
        words.untitled.clone()
    } else {
        title
    };
    out.push_str(&format!("# {title}\n\n"));

    let date = format_date(chat.created_at, &parts.tz);
    if let Some(model) = model_display_name(chat, path) {
        let model = scrub(&model, parts, words);
        out.push_str(&format!(
            "{} {} · {} {}\n",
            words.started, date, words.model, model
        ));
    } else {
        out.push_str(&format!("{} {}\n", words.started, date));
    }

    let known_sources = known_source_numbers(parts);
    let mut cited = BTreeSet::new();
    let call_names = call_name_map(path);

    for msg in path {
        match msg.role {
            Role::System => continue,
            Role::Tool => {
                if !opts.tools {
                    continue;
                }
                if let Some(res) = message_tool_result(&msg.content) {
                    let line = tool_line_for_result(&res, &call_names, parts, words);
                    out.push('\n');
                    out.push_str(&line);
                    out.push('\n');
                }
            }
            Role::User => {
                let text = scrub(&text_of(&msg.content), parts, words);
                let att_parts = message_attachment_parts(&msg.content);
                if text.trim().is_empty() && att_parts.is_empty() {
                    continue;
                }
                if crate::chat::carried_from_of(&msg.content).is_some() {
                    // The app's own note about the chat this one carries on from.
                    out.push_str(&format!("\n---\n\n*{}*\n", one_line(&text)));
                    continue;
                }
                out.push_str(&format!("\n---\n\n**{}**\n\n", words.you));
                if !text.trim().is_empty() {
                    collect_cited_numbers(&text, &known_sources, &mut cited);
                    out.push_str(&text);
                    out.push('\n');
                }
                for (att_id, fallback_name, _is_img) in att_parts {
                    out.push('\n');
                    if let Some(pf) = parts.attachments.get(&att_id) {
                        let display = one_line(&scrub(&pf.name, parts, words));
                        if opts.attachments {
                            if let Some(folder) = &parts.files_folder {
                                let rel = format!("{folder}/{}", pf.link);
                                out.push_str(&format!(
                                    "[{}](<{}>)\n",
                                    escape_md_label(&display),
                                    rel
                                ));
                            } else {
                                out.push_str(&format!("{} {}\n", words.attached, display));
                            }
                        } else {
                            out.push_str(&format!("{} {}\n", words.attached, display));
                        }
                    } else {
                        let name = fallback_name
                            .map(|n| one_line(&scrub(&n, parts, words)))
                            .unwrap_or_else(|| "file".to_owned());
                        out.push_str(&format!("{} {} {}\n", words.attached, name, words.not_kept));
                    }
                }
            }
            Role::Assistant => {
                let text = scrub(&text_of(&msg.content), parts, words);
                let has_calls = !message_tool_calls(&msg.content).is_empty();
                let reasoning = if opts.reasoning {
                    msg.reasoning
                        .as_deref()
                        .map(|r| scrub(r, parts, words))
                        .filter(|r| !r.trim().is_empty())
                } else {
                    None
                };
                if text.trim().is_empty() && !has_calls && reasoning.is_none() {
                    continue;
                }
                if text.trim().is_empty() && reasoning.is_none() && !opts.tools {
                    continue;
                }
                out.push_str(&format!("\n---\n\n**{}**\n", words.assistant));
                if let Some(r) = reasoning {
                    collect_cited_numbers(&r, &known_sources, &mut cited);
                    out.push_str(&format!("\n> **{}**\n", words.thinking));
                    for line in r.lines() {
                        if line.is_empty() {
                            out.push_str(">\n");
                        } else {
                            out.push_str(&format!("> {line}\n"));
                        }
                    }
                }
                if !text.trim().is_empty() {
                    collect_cited_numbers(&text, &known_sources, &mut cited);
                    out.push('\n');
                    out.push_str(&text);
                    out.push('\n');
                }
            }
        }
    }

    if opts.attachments && !parts.artifacts.is_empty() {
        out.push_str(&format!("\n---\n\n## {}\n\n", words.artifacts));
        for art in &parts.artifacts {
            let label = one_line(&scrub(&art.title, parts, words));
            if let Some(folder) = &parts.files_folder {
                let rel = format!("{folder}/{}", art.link);
                out.push_str(&format!("- [{}](<{}>)\n", escape_md_label(&label), rel));
            } else {
                out.push_str(&format!("- {}\n", escape_md_label(&label)));
            }
        }
    }

    let cited_sources: Vec<&SourceRef> = parts
        .sources
        .iter()
        .filter(|s| cited.contains(&s.n))
        .collect();
    if !cited_sources.is_empty() {
        out.push_str(&format!("\n---\n\n## {}\n\n", words.sources));
        for src in cited_sources {
            out.push_str(&format_source_md(src, parts, words));
            out.push('\n');
        }
    }

    scrub(&out, parts, words)
}

/// Renders Markdown to safe HTML: raw HTML is escaped (HTML blocks inside `<pre class="raw">`),
/// only `http://` / `https://` links are kept, model images never become `<img>`, fenced code
/// blocks carry their language caption, and citations link to `#source-n`.
fn render_safe_markdown(
    md: &str,
    known_sources: &HashSet<u32>,
    cited: &mut BTreeSet<u32>,
) -> String {
    let mut md_opts = Options::empty();
    md_opts.insert(Options::ENABLE_TABLES);
    md_opts.insert(Options::ENABLE_STRIKETHROUGH);
    md_opts.insert(Options::ENABLE_TASKLISTS);

    let parser = TextMergeStream::new(Parser::new_ext(md, md_opts));
    let mut filtered: Vec<Event<'_>> = Vec::new();
    let mut in_code_block = false;
    let mut link_stack: Vec<bool> = Vec::new();
    let mut image_stack: Vec<bool> = Vec::new();
    let mut in_html_block = false;

    for ev in parser {
        match ev {
            Event::Start(Tag::HtmlBlock) => {
                in_html_block = true;
                filtered.push(Event::Html(CowStr::Borrowed("<pre class=\"raw\">")));
            }
            Event::End(TagEnd::HtmlBlock) => {
                in_html_block = false;
                filtered.push(Event::Html(CowStr::Borrowed("</pre>\n")));
            }
            Event::Html(s) | Event::InlineHtml(s) => {
                // Always escape raw HTML as text.
                filtered.push(Event::Text(s));
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                if is_http_url(&dest_url) {
                    link_stack.push(true);
                    let open = format!(
                        "<a href=\"{}\" rel=\"noopener noreferrer\">",
                        attr(&dest_url)
                    );
                    filtered.push(Event::Html(CowStr::Boxed(open.into_boxed_str())));
                } else {
                    link_stack.push(false);
                }
            }
            Event::End(TagEnd::Link) => {
                if link_stack.pop().unwrap_or(false) {
                    filtered.push(Event::Html(CowStr::Borrowed("</a>")));
                }
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                // Model text never renders `<img>`: http(s) becomes a link with alt text, else text.
                if is_http_url(&dest_url) {
                    image_stack.push(true);
                    let open = format!(
                        "<a href=\"{}\" rel=\"noopener noreferrer\">",
                        attr(&dest_url)
                    );
                    filtered.push(Event::Html(CowStr::Boxed(open.into_boxed_str())));
                } else {
                    image_stack.push(false);
                }
            }
            Event::End(TagEnd::Image) => {
                if image_stack.pop().unwrap_or(false) {
                    filtered.push(Event::Html(CowStr::Borrowed("</a>")));
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                in_code_block = true;
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                let open = if lang.is_empty() {
                    "<figure class=\"code\"><pre><code>".to_owned()
                } else {
                    let cls = clean_code_class(&lang);
                    if cls.is_empty() {
                        format!(
                            "<figure class=\"code\"><figcaption>{}</figcaption><pre><code>",
                            attr(&lang)
                        )
                    } else {
                        format!(
                            "<figure class=\"code\"><figcaption>{}</figcaption><pre><code class=\"language-{}\">",
                            attr(&lang),
                            attr(&cls)
                        )
                    }
                };
                filtered.push(Event::Html(CowStr::Boxed(open.into_boxed_str())));
            }
            Event::End(TagEnd::CodeBlock) => {
                in_code_block = false;
                filtered.push(Event::Html(CowStr::Borrowed("</code></pre></figure>\n")));
            }
            Event::Text(s) => {
                if in_code_block
                    || in_html_block
                    || !link_stack.is_empty()
                    || !image_stack.is_empty()
                    || known_sources.is_empty()
                {
                    filtered.push(Event::Text(s));
                } else {
                    let pieces = split_citations(&s, known_sources);
                    for piece in pieces {
                        match piece {
                            CitePiece::Text(t) => {
                                filtered.push(Event::Text(CowStr::Boxed(
                                    t.to_owned().into_boxed_str(),
                                )));
                            }
                            CitePiece::Cite(n) => {
                                cited.insert(n);
                                let a = format!("<a class=\"cite\" href=\"#source-{n}\">[{n}]</a>");
                                filtered.push(Event::Html(CowStr::Boxed(a.into_boxed_str())));
                            }
                        }
                    }
                }
            }
            other => filtered.push(other),
        }
    }

    let mut out = String::new();
    pulldown_cmark::html::push_html(&mut out, filtered.into_iter());
    out
}

/// Renders a chat's shown branch as a single self-contained offline HTML page. Pure function of rows.
pub fn to_html(
    chat: &Chat,
    path: &[Message],
    parts: &ExportParts,
    opts: &ExportOptions,
    words: &ExportWords,
) -> String {
    let title = one_line(&scrub(&chat.title, parts, words));
    let title = if title.is_empty() {
        words.untitled.clone()
    } else {
        title
    };

    let mut out = String::new();
    // Where in `out` each picture's data URL belongs. They go in last: the search for the
    // app's folders below is for text, and pictures can be hundreds of megabytes.
    let mut pictures: Vec<(usize, String)> = Vec::new();
    out.push_str(PAGE_HEAD);
    out.push_str(&format!("<title>{}</title>\n", attr(&title)));
    out.push_str(PAGE_STYLE);
    out.push_str("<body>\n<main>\n<header>\n");
    out.push_str(&format!("<h1>{}</h1>\n", attr(&title)));

    let date = format_date(chat.created_at, &parts.tz);
    let meta = if let Some(model) = model_display_name(chat, path) {
        let model = scrub(&model, parts, words);
        format!("{} {} · {} {}", words.started, date, words.model, model)
    } else {
        format!("{} {}", words.started, date)
    };
    out.push_str(&format!(
        "<p class=\"meta\">{}</p>\n</header>\n",
        attr(&meta)
    ));

    let known_sources = known_source_numbers(parts);
    let mut cited = BTreeSet::new();
    let call_names = call_name_map(path);

    for msg in path {
        match msg.role {
            Role::System => continue,
            Role::Tool => {
                if !opts.tools {
                    continue;
                }
                if let Some(res) = message_tool_result(&msg.content) {
                    let line = tool_line_for_result(&res, &call_names, parts, words);
                    out.push_str(&format!("<p class=\"tool-line\">{}</p>\n", attr(&line)));
                }
            }
            Role::User => {
                let text = scrub(&text_of(&msg.content), parts, words);
                let att_parts = message_attachment_parts(&msg.content);
                if text.trim().is_empty() && att_parts.is_empty() {
                    continue;
                }
                if crate::chat::carried_from_of(&msg.content).is_some() {
                    // The app's own note about the chat this one carries on from.
                    out.push_str(&format!(
                        "<p class=\"meta\">{}</p>\n",
                        attr(&one_line(&text))
                    ));
                    continue;
                }
                out.push_str("<article class=\"msg user\">\n");
                out.push_str(&format!("<p class=\"role\">{}</p>\n", attr(&words.you)));
                if !text.trim().is_empty() {
                    out.push_str("<div class=\"content\">\n");
                    out.push_str(&render_safe_markdown(&text, &known_sources, &mut cited));
                    out.push_str("</div>\n");
                }
                for (att_id, fallback_name, _is_img) in att_parts {
                    if let Some(pf) = parts.attachments.get(&att_id) {
                        let display = one_line(&scrub(&pf.name, parts, words));
                        if opts.attachments {
                            if let Some(data_url) = &pf.data_url {
                                out.push_str("<img class=\"att-img\" src=\"");
                                pictures.push((out.len(), attr(data_url)));
                                out.push_str(&format!("\" alt=\"{}\">\n", attr(&display)));
                            } else if pf.too_big {
                                out.push_str(&format!(
                                    "<p class=\"att-line\">{} {}</p>\n",
                                    attr(&words.picture_too_big),
                                    attr(&display)
                                ));
                            } else {
                                out.push_str(&format!(
                                    "<p class=\"att-line\">{} {}</p>\n",
                                    attr(&words.attached),
                                    attr(&display)
                                ));
                            }
                        } else {
                            out.push_str(&format!(
                                "<p class=\"att-line\">{} {}</p>\n",
                                attr(&words.attached),
                                attr(&display)
                            ));
                        }
                    } else {
                        let name = fallback_name
                            .map(|n| one_line(&scrub(&n, parts, words)))
                            .unwrap_or_else(|| "file".to_owned());
                        out.push_str(&format!(
                            "<p class=\"att-line\">{} {} {}</p>\n",
                            attr(&words.attached),
                            attr(&name),
                            attr(&words.not_kept)
                        ));
                    }
                }
                out.push_str("</article>\n");
            }
            Role::Assistant => {
                let text = scrub(&text_of(&msg.content), parts, words);
                let has_calls = !message_tool_calls(&msg.content).is_empty();
                let reasoning = if opts.reasoning {
                    msg.reasoning
                        .as_deref()
                        .map(|r| scrub(r, parts, words))
                        .filter(|r| !r.trim().is_empty())
                } else {
                    None
                };
                if text.trim().is_empty() && !has_calls && reasoning.is_none() {
                    continue;
                }
                if text.trim().is_empty() && reasoning.is_none() && !opts.tools {
                    continue;
                }
                out.push_str("<article class=\"msg assistant\">\n");
                out.push_str(&format!(
                    "<p class=\"role\">{}</p>\n",
                    attr(&words.assistant)
                ));
                if let Some(r) = reasoning {
                    out.push_str(&format!(
                        "<details class=\"thinking\" open><summary>{}</summary>\n<div class=\"content\">\n",
                        attr(&words.thinking)
                    ));
                    out.push_str(&render_safe_markdown(&r, &known_sources, &mut cited));
                    out.push_str("</div>\n</details>\n");
                }
                if !text.trim().is_empty() {
                    out.push_str("<div class=\"content\">\n");
                    out.push_str(&render_safe_markdown(&text, &known_sources, &mut cited));
                    out.push_str("</div>\n");
                }
                out.push_str("</article>\n");
            }
        }
    }

    if opts.attachments && !parts.artifacts.is_empty() {
        out.push_str(&format!(
            "<section class=\"artifacts\">\n<h2>{}</h2>\n",
            attr(&words.artifacts)
        ));
        for art in &parts.artifacts {
            let label = one_line(&scrub(&art.title, parts, words));
            let content = scrub(&art.content, parts, words);
            out.push_str(&format!("<h3>{}</h3>\n", attr(&label)));
            match art.kind {
                ArtifactKind::Markdown => {
                    out.push_str("<div class=\"content\">\n");
                    out.push_str(&render_safe_markdown(&content, &known_sources, &mut cited));
                    out.push_str("</div>\n");
                }
                ArtifactKind::Svg => {
                    let encoded = BASE64.encode(content.as_bytes());
                    let data_url = format!("data:image/svg+xml;base64,{encoded}");
                    out.push_str("<img class=\"att-img\" src=\"");
                    pictures.push((out.len(), attr(&data_url)));
                    out.push_str(&format!("\" alt=\"{}\">\n", attr(&label)));
                }
                ArtifactKind::Html => {
                    out.push_str(&format!(
                        "<figure class=\"code\"><figcaption>html</figcaption><pre><code class=\"language-html\">{}</code></pre></figure>\n",
                        attr(&content)
                    ));
                }
                ArtifactKind::Mermaid => {
                    out.push_str(&format!(
                        "<figure class=\"code\"><figcaption>mermaid</figcaption><pre><code class=\"language-mermaid\">{}</code></pre></figure>\n",
                        attr(&content)
                    ));
                }
            }
        }
        out.push_str("</section>\n");
    }

    let cited_sources: Vec<&SourceRef> = parts
        .sources
        .iter()
        .filter(|s| cited.contains(&s.n))
        .collect();
    if !cited_sources.is_empty() {
        out.push_str(&format!(
            "<section class=\"sources\">\n<h2>{}</h2>\n<ol>\n",
            attr(&words.sources)
        ));
        for src in cited_sources {
            out.push_str(&format_source_html(src, parts, words));
            out.push('\n');
        }
        out.push_str("</ol>\n</section>\n");
    }

    out.push_str("</main>\n</body>\n</html>\n");
    let size = out.len() + pictures.iter().map(|(_, url)| url.len()).sum::<usize>();
    let mut page = String::with_capacity(size);
    let mut done = 0;
    for (at, url) in pictures {
        page.push_str(&scrub(&out[done..at], parts, words));
        page.push_str(&url);
        done = at;
    }
    page.push_str(&scrub(&out[done..], parts, words));
    page
}

/// [`to_markdown`] or [`to_html`] on a thread for blocking work: a page can hold hundreds of
/// megabytes of pictures.
async fn render(
    format: ExportFormat,
    chat: Chat,
    path: Vec<Message>,
    parts: ExportParts,
    opts: ExportOptions,
    words: ExportWords,
) -> AppResult<String> {
    tokio::task::spawn_blocking(move || match format {
        ExportFormat::Markdown => to_markdown(&chat, &path, &parts, &opts, &words),
        ExportFormat::Html => to_html(&chat, &path, &parts, &opts, &words),
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))
}

/// Exports one chat into `target` (already checked by `export_target`): writes the `<name> files`
/// folder first for Markdown with attachments/artifacts, then writes the exported file.
#[allow(clippy::too_many_arguments)]
pub async fn export_chat_to(
    store: &Store,
    forbidden: &[PathBuf],
    tz: &jiff::tz::TimeZone,
    chat_id: i64,
    format: ExportFormat,
    opts: &ExportOptions,
    words: &ExportWords,
    target: &Path,
) -> AppResult<PathBuf> {
    words.validate().map_err(AppError::bad_request)?;
    let chat = store
        .get_chat(ChatId(chat_id))
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    let path = store.current_path(chat.id).await?;

    // Determine whether Markdown needs a companion `<stem> files` folder.
    let parent = target
        .parent()
        .ok_or_else(|| AppError::bad_request("Choose where to save the file."))?;
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| file_stem(s, &words.untitled))
        .unwrap_or_else(|| file_stem(&chat.title, &words.untitled));

    let wants_files_folder = format == ExportFormat::Markdown && opts.attachments;
    let files_dir_path = if wants_files_folder {
        let desired_stem = format!("{stem} files");
        Some(unique_name(parent, &desired_stem, ""))
    } else {
        None
    };
    let files_folder_name = files_dir_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_owned);

    let parts = load_parts(
        store,
        forbidden,
        tz,
        &chat,
        format,
        opts,
        PAGE_PICTURES_MAX,
        files_folder_name,
    )
    .await?;

    // Collect referenced attachments on the shown branch.
    let mut referenced_atts: Vec<&PartFile> = Vec::new();
    let mut seen_att = HashSet::new();
    for msg in &path {
        for (att_id, _, _) in message_attachment_parts(&msg.content) {
            if seen_att.insert(att_id)
                && let Some(pf) = parts.attachments.get(&att_id)
            {
                referenced_atts.push(pf);
            }
        }
    }

    if let Some(files_dir) = &files_dir_path
        && (!referenced_atts.is_empty() || !parts.artifacts.is_empty())
    {
        tokio::fs::create_dir_all(files_dir).await.map_err(|e| {
            AppError::new(
                "export_failed",
                "The export folder could not be created.",
                "Choose another folder.",
                e.to_string(),
            )
        })?;
        for pf in &referenced_atts {
            let dst = files_dir.join(&pf.link);
            tokio::fs::copy(&pf.src, &dst).await.map_err(|e| {
                AppError::new(
                    "export_failed",
                    format!(
                        "A file attached to this chat could not be read: {}.",
                        pf.name
                    ),
                    "Turn off Include attached files and artifacts, then export again.",
                    e.to_string(),
                )
            })?;
        }
        for art in &parts.artifacts {
            let dst = files_dir.join(&art.link);
            let content = scrub(&art.content, &parts, words);
            tokio::fs::write(&dst, content).await.map_err(|e| {
                AppError::new(
                    "export_failed",
                    "An artifact could not be saved.",
                    "Choose another folder.",
                    e.to_string(),
                )
            })?;
        }
    }

    let rendered = render(format, chat, path, parts, *opts, words.clone()).await?;

    tokio::fs::write(target, rendered).await.map_err(|e| {
        AppError::new(
            "export_failed",
            "The file could not be saved.",
            "Choose another folder.",
            e.to_string(),
        )
    })?;

    Ok(target.to_path_buf())
}

/// Exports every chat (including archived chats) into a new dated folder inside `folder`
/// (already checked by `export_folder`).
#[allow(clippy::too_many_arguments)]
pub async fn export_all_to(
    store: &Store,
    folder: &Path,
    forbidden: &[PathBuf],
    tz: &jiff::tz::TimeZone,
    words: &ExportWords,
    format: ExportFormat,
    opts: &ExportOptions,
    mut progress: impl FnMut(u32, u32) + Send,
) -> AppResult<ExportAllReport> {
    words.validate().map_err(AppError::bad_request)?;
    let summaries = store
        .list_chats(ListChats {
            query: None,
            limit: 0,
            offset: 0,
            include_archived: true,
            ..Default::default()
        })
        .await?;

    let today = jiff::Timestamp::now()
        .to_zoned(tz.clone())
        .date()
        .to_string();
    let folder_prefix = file_stem(&words.all_folder, "harnessUI chats");
    let dated_stem = format!("{folder_prefix} {today}");
    let out_dir = unique_name(folder, &dated_stem, "");

    if summaries.is_empty() {
        return Ok(ExportAllReport {
            folder: out_dir.display().to_string(),
            saved: 0,
            failed: Vec::new(),
        });
    }

    tokio::fs::create_dir_all(&out_dir).await.map_err(|e| {
        AppError::new(
            "export_failed",
            "The export folder could not be created.",
            "Choose another folder.",
            e.to_string(),
        )
    })?;

    let total = u32::try_from(summaries.len()).unwrap_or(u32::MAX);
    progress(0, total);

    let mut saved: u32 = 0;
    let mut done: u32 = 0;
    let mut failed: Vec<FailedChat> = Vec::new();

    for summary in summaries {
        let Some(chat) = store.get_chat(summary.id).await? else {
            // Deleted while export was running; skip without counting.
            continue;
        };
        let date = format_date(chat.created_at, tz);
        let stem = file_stem(&chat.title, &words.untitled);
        let base_stem = format!("{date} {stem}");
        let target = unique_name(&out_dir, &base_stem, format.ext());

        match export_chat_to(
            store, forbidden, tz, chat.id.0, format, opts, words, &target,
        )
        .await
        {
            Ok(_) => saved += 1,
            Err(_) => failed.push(FailedChat {
                chat_id: chat.id.0,
                title: chat.title,
            }),
        }
        done += 1;
        progress(done, total);
    }

    Ok(ExportAllReport {
        folder: out_dir.display().to_string(),
        saved,
        failed,
    })
}

fn forbidden_paths(app: &AppHandle) -> Vec<PathBuf> {
    forbidden_for_tools(app)
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

/// Exports one chat as Markdown or a self-contained web page to `path`.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn export_chat(
    window: Window,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    format: ExportFormat,
    options: ExportOptions,
    words: ExportWords,
    path: String,
) -> AppResult<String> {
    only_main_window(window.label())?;
    words.validate().map_err(AppError::bad_request)?;
    let forbidden = forbidden_paths(&app);
    let target = export_target(&path, format.ext(), &forbidden).map_err(AppError::bad_request)?;
    let tz = jiff::tz::TimeZone::system();
    let written = export_chat_to(
        &state.store,
        &forbidden,
        &tz,
        chat_id,
        format,
        &options,
        &words,
        &target,
    )
    .await?;
    Ok(written.display().to_string())
}

/// Renders one chat as an offline HTML page string for printing to PDF inside the webview.
#[tauri::command]
pub async fn export_chat_html(
    window: Window,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    options: ExportOptions,
    words: ExportWords,
) -> AppResult<String> {
    only_main_window(window.label())?;
    words.validate().map_err(AppError::bad_request)?;
    let chat = state
        .store
        .get_chat(ChatId(chat_id))
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    let path = state.store.current_path(chat.id).await?;
    let forbidden = forbidden_paths(&app);
    let tz = jiff::tz::TimeZone::system();
    let parts = load_parts(
        &state.store,
        &forbidden,
        &tz,
        &chat,
        ExportFormat::Html,
        &options,
        PRINT_PICTURES_MAX,
        None,
    )
    .await?;
    render(ExportFormat::Html, chat, path, parts, options, words).await
}

/// Exports every chat (including archived chats) into a new dated folder inside `folder`,
/// emitting `export-progress` events as it runs. Only one run is allowed at a time.
#[tauri::command]
pub async fn export_all_chats(
    window: Window,
    app: AppHandle,
    state: State<'_, AppState>,
    format: ExportFormat,
    options: ExportOptions,
    words: ExportWords,
    folder: String,
) -> AppResult<ExportAllReport> {
    only_main_window(window.label())?;
    words.validate().map_err(AppError::bad_request)?;
    if EXPORT_ALL_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(AppError::bad_request(
            "An export of all chats is already running.",
        ));
    }
    let _guard = RunningGuard;
    let forbidden = forbidden_paths(&app);
    let target_dir = export_folder(&folder, &forbidden).map_err(AppError::bad_request)?;
    let tz = jiff::tz::TimeZone::system();
    let app_for_events = app.clone();
    export_all_to(
        &state.store,
        &target_dir,
        &forbidden,
        &tz,
        &words,
        format,
        &options,
        move |done, total| {
            let _ = app_for_events.emit("export-progress", ExportProgressPayload { done, total });
        },
    )
    .await
}

/// Writes the chat's web page to the app's print folder (outside all forbidden folders) and opens
/// it in the system browser so the person can print or save a PDF there.
#[tauri::command]
pub async fn open_export_in_browser(
    window: Window,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    options: ExportOptions,
    words: ExportWords,
) -> AppResult<()> {
    only_main_window(window.label())?;
    words.validate().map_err(AppError::bad_request)?;
    let chat = state
        .store
        .get_chat(ChatId(chat_id))
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    let path = state.store.current_path(chat.id).await?;
    let forbidden = forbidden_paths(&app);
    let tz = jiff::tz::TimeZone::system();
    let parts = load_parts(
        &state.store,
        &forbidden,
        &tz,
        &chat,
        ExportFormat::Html,
        &options,
        PAGE_PICTURES_MAX,
        None,
    )
    .await?;
    let html = render(ExportFormat::Html, chat, path, parts, options, words).await?;

    let cache = app.path().app_cache_dir().ok();
    let temp = std::env::temp_dir();
    let folder = print_page_folder(cache.as_deref(), &temp, &forbidden);
    tokio::fs::create_dir_all(&folder).await.map_err(|e| {
        AppError::new(
            "export_failed",
            "The page could not be saved for printing.",
            "Export as a Web page instead, then open that file in your browser.",
            e.to_string(),
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700)).map_err(|e| {
            AppError::new(
                "export_failed",
                "The page could not be saved for printing.",
                "Export as a Web page instead, then open that file in your browser.",
                e.to_string(),
            )
        })?;
    }
    let _ = clear_print_pages(&folder);

    let page_path = folder.join(format!("chat-{chat_id}.html"));
    tokio::fs::write(&page_path, html).await.map_err(|e| {
        AppError::new(
            "export_failed",
            "The page could not be saved for printing.",
            "Export as a Web page instead, then open that file in your browser.",
            e.to_string(),
        )
    })?;
    app.opener()
        .open_path(page_path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|e| {
            AppError::new(
                "export_failed",
                "Your browser could not be opened.",
                "Export as a Web page instead, then open that file in your browser.",
                e.to_string(),
            )
        })?;
    Ok(())
}

#[cfg(test)]
#[path = "chat_export_tests.rs"]
mod tests;
