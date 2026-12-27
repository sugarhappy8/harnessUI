//! Hugging Face Hub client: search, repository detail, token check and file
//! resolution (ARCHITECTURE.md 11, docs/research/huggingface.md).
//!
//! Two HTTP clients, neither following redirects on its own:
//! - the API client talks to the Hub endpoint and carries the optional token;
//! - the download client fetches the redirect target with no credentials, and only
//!   when that target is HTTPS on `huggingface.co`, a `*.hf.co` host or the
//!   configured mirror.
//!
//! The token is never sent to a mirror. Signed URLs are never logged.

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::header::{HeaderMap, LOCATION};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, Serialize};

use crate::files::RepoFile;
use crate::gen_search;
use crate::sd::Verdict;
use crate::sd::matching::RecipeKind;

pub const OFFICIAL_ENDPOINT: &str = "https://huggingface.co";
/// Model cards larger than this are cut.
const MAX_CARD_BYTES: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum HfError {
    #[error("this model is gated; add a Hugging Face token in Settings")]
    NeedsToken,
    #[error("this model is gated; open its page on Hugging Face and accept its terms")]
    NeedsTerms,
    #[error("the repository was not found, or it is private")]
    NotFound,
    #[error("that file is not in the repository")]
    FileNotFound,
    #[error("Hugging Face is rate-limiting requests; try again in {0} seconds")]
    RateLimited(u64),
    #[error("the download was redirected to a host the app does not trust: {0}")]
    BlockedHost(String),
    #[error("invalid repository or file name: {0}")]
    InvalidName(String),
    #[error("the Hugging Face token is not valid")]
    InvalidToken,
    #[error("unexpected answer from Hugging Face (HTTP {status}): {message}")]
    Http { status: u16, message: String },
    #[error("could not reach Hugging Face: {0}")]
    Network(String),
    #[error("could not read Hugging Face's answer: {0}")]
    Parse(String),
}

impl From<reqwest::Error> for HfError {
    fn from(e: reqwest::Error) -> Self {
        // reqwest errors can include the URL; strip it so signed URLs never reach logs.
        HfError::Network(e.without_url().to_string())
    }
}

/// Client settings.
#[derive(Debug, Clone)]
pub struct HfConfig {
    /// Hub endpoint: the official one, or an `https` mirror.
    pub endpoint: String,
    /// Sent only to the official endpoint.
    pub token: Option<String>,
    /// `<app>/<version>`, non-identifying.
    pub user_agent: String,
    /// Why this client contacts the Hub, for the network contact list.
    pub reason: net::Reason,
}

impl Default for HfConfig {
    fn default() -> Self {
        Self {
            endpoint: OFFICIAL_ENDPOINT.into(),
            token: None,
            user_agent: "app/0".into(),
            reason: net::Reason::ModelSearchAndDownload,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HfClient {
    api: net::NetClient,
    download: net::NetClient,
    endpoint: Url,
    token: Option<String>,
    official: bool,
    #[cfg(any(test, feature = "test-support"))]
    allow_http_loopback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Downloads,
    TrendingScore,
    LastModified,
    Likes,
}

impl Sort {
    fn as_str(self) -> &'static str {
        match self {
            Sort::Downloads => "downloads",
            Sort::TrendingScore => "trendingScore",
            Sort::LastModified => "lastModified",
            Sort::Likes => "likes",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub text: String,
    #[serde(default)]
    pub sort: Sort,
    /// Show every GGUF repository, not only chat models.
    #[serde(default)]
    pub all_gguf: bool,
}

/// `false`, `"auto"` or `"manual"` in the API.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gated {
    No,
    Auto,
    Manual,
}

fn gated_of(v: &serde_json::Value) -> Gated {
    match v.as_str() {
        Some("manual") => Gated::Manual,
        Some(_) => Gated::Auto,
        None if v.as_bool() == Some(true) => Gated::Auto,
        None => Gated::No,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSummary {
    pub id: String,
    pub downloads: u64,
    pub likes: u64,
    pub gated: Gated,
    pub license: Option<String>,
    pub last_modified: Option<String>,
    pub pipeline_tag: Option<String>,
    /// 0.1.0 Studio: tagged `not-for-all-audiences`.
    pub not_for_all_audiences: bool,
    /// The kind Hugging Face's listing names for the repository (`gguf.architecture`), only
    /// when this app's model runner does not know it, so the card can say so before the page
    /// is opened. A hint from the listing (the repository's first file), never a verdict: the
    /// page reads the files. Only the chat search asks for it, so a picture or video search,
    /// and a picture or video kind, carry none.
    pub unknown_architecture: Option<String>,
    /// Parameter count from the listing's `gguf.total`; only the chat search asks for the
    /// block, so any other search carries none. Lets a row estimate a size without reading
    /// a file.
    pub parameters: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub items: Vec<RepoSummary>,
    /// Opaque URL of the next page, or `None` at the end.
    pub next: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GgufInfo {
    pub architecture: Option<String>,
    pub context_length: Option<u64>,
    /// Parameter count (not bytes).
    pub parameters: Option<u64>,
    /// Untrusted text; only used for the tools/thinking heuristics.
    #[serde(skip_serializing)]
    pub chat_template: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoDetail {
    pub id: String,
    /// The commit the listing describes; downloads pin it.
    pub commit: String,
    /// The upstream of an explicitly tagged quantization, if unambiguous.
    pub quantized_from: Option<String>,
    pub gated: Gated,
    pub license: Option<String>,
    pub files: Vec<RepoFile>,
    pub gguf: Option<GgufInfo>,
    pub template_tools: bool,
    pub template_thinking: bool,
    /// 0.0.6: what the uploader lists about the repository, made safe to show.
    pub info: HubInfo,
    /// 0.1.0 Studio: tagged `not-for-all-audiences`.
    pub not_for_all_audiences: bool,
}

/// A repository a voice search found ([`HfClient::search_voice`], 0.3.0 Voice): what the
/// search said of it, the commit its answer described (`None` when it named none) and its
/// `.gguf` files. A search answer names files without sizes or checksums (0 and `None`); a
/// full repository id is answered by its listing, which gives both.
#[derive(Debug, Clone)]
pub struct VoiceSearchHit {
    pub summary: RepoSummary,
    pub commit: Option<String>,
    pub files: Vec<RepoFile>,
}

/// The pipeline tags a voice model's repository carries on Hugging Face.
const VOICE_PIPELINE_TAGS: [&str; 2] = ["text-to-speech", "text-to-audio"];

/// The most results a voice search gives.
pub const VOICE_SEARCH_MOST: usize = 30;

/// The most characters of typed text a voice search sends; the rest is cut (Task VB).
pub const VOICE_SEARCH_TEXT_MOST: usize = 200;

/// What a picture and video search looks for (`HfClient::search_generators`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GenSearchKind {
    Pictures,
    Video,
    /// LoRA repositories (tagged `lora`), for pictures and video.
    Loras,
}

impl GenSearchKind {
    /// The two pipeline tags a repository of this kind carries.
    fn pipeline_tags(self) -> [&'static str; 2] {
        match self {
            Self::Pictures => ["text-to-image", "image-to-image"],
            Self::Video => ["text-to-video", "image-to-video"],
            Self::Loras => ["text-to-image", "image-to-video"],
        }
    }

    /// The tag every request of this kind also asks for.
    fn filter(self) -> Option<&'static str> {
        match self {
            Self::Loras => Some("lora"),
            Self::Pictures | Self::Video => None,
        }
    }

    /// Whether an untagged search hit is kept, by what its name says
    /// ([`gen_search::verdict_hint`]): a model of this kind, a LoRA or a model Studio can't
    /// run; never a name that says nothing (a chat model).
    fn keeps(self, hint: &Verdict) -> bool {
        match hint {
            Verdict::Works { kind, .. } | Verdict::NeedsFiles { kind, .. } => match self {
                Self::Pictures => *kind != RecipeKind::Video,
                Self::Video => *kind == RecipeKind::Video,
                Self::Loras => true,
            },
            Verdict::Lora { .. } | Verdict::Upscaler { .. } | Verdict::CannotRun { .. } => true,
            Verdict::Unknown => false,
        }
    }

    /// A hit's place by what its name says: a model of this kind that works (a LoRA, for
    /// the LoRA search), then a LoRA or upscaler (a model), then a name that says nothing,
    /// then a model Studio can't run.
    fn rank(self, hint: &Verdict) -> u8 {
        match (self, hint) {
            (Self::Loras, Verdict::Lora { .. }) => 0,
            (Self::Loras, Verdict::Works { .. } | Verdict::NeedsFiles { .. }) => 1,
            // A hint is never "needs files" (only an opened repository is), but it ranks as a
            // model of its kind all the same.
            (_, Verdict::Works { .. } | Verdict::NeedsFiles { .. }) if self.keeps(hint) => 0,
            (_, Verdict::Lora { .. } | Verdict::Upscaler { .. }) => 1,
            (_, Verdict::Works { .. } | Verdict::NeedsFiles { .. } | Verdict::Unknown) => 2,
            (_, Verdict::CannotRun { .. }) => 3,
        }
    }
}

// ---- What an uploader lists (0.0.6 item 4, D6 source 2) ------------------------------

/// The most characters of any one piece of uploader text that is kept (0.0.6 item 4).
pub const UPLOADER_TEXT_CAP: usize = 300;
/// The most base models and languages kept from one repository.
const MAX_BASE_MODELS: usize = 5;
const MAX_LANGUAGES: usize = 50;

/// Tags that say what a model does. Every other tag (formats, regions, model families,
/// anything an uploader made up) is dropped. The webview has a phrase for each of these
/// (`TAG_WORDS` in `src/lib/abilities.ts`).
pub const KNOWN_TAGS: [&str; 23] = [
    "conversational",
    "chat",
    "code",
    "coding",
    "math",
    "reasoning",
    "thinking",
    "tool-use",
    "function-calling",
    "tools",
    "agent",
    "vision",
    "multimodal",
    "long-context",
    "multilingual",
    "translation",
    "creative-writing",
    "roleplay",
    "medical",
    "legal",
    "finance",
    "uncensored",
    "abliterated",
];

/// What the uploader of a repository lists about it. Every string is uploader text made
/// safe to show with [`uploader_text`]; links are https only; tags are [`KNOWN_TAGS`]
/// only. Nothing here is ever rendered as markup or treated as an instruction.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubInfo {
    /// The account that uploaded the repository.
    pub author: Option<String>,
    /// What the uploader says the model does (`text-generation`…), shape-checked.
    pub pipeline_tag: Option<String>,
    /// The base models the uploader names, as `owner/name` (at most five). An
    /// uploader's claim only: anyone can name any model here.
    pub base_models: Vec<String>,
    /// Language codes (`en`, `zh-Hans`) or `multilingual`.
    pub languages: Vec<String>,
    /// The licence's name or id.
    pub license: Option<String>,
    /// An https link to the licence text, when the uploader gives one.
    pub license_url: Option<String>,
    /// Known tags only, lower case, once each.
    pub tags: Vec<String>,
    /// Downloads in the last 30 days, as Hugging Face counts them.
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    /// When the repository last changed, as Hugging Face reports it (ISO 8601).
    pub last_modified: Option<String>,
}

/// Characters that change how text looks without being visible, and control characters:
/// the same set as the approval cards' sanitiser (`crates/policy/src/sanitize.rs`) and the
/// comparison screen's.
fn is_invisible_or_control(c: char) -> bool {
    let u = c as u32;
    c.is_control()
        || matches!(u,
            0x00AD            // soft hyphen
            | 0x061C          // Arabic letter mark
            | 0x115F | 0x1160 // Hangul fillers
            | 0x17B4 | 0x17B5
            | 0x180B..=0x180F // Mongolian variation selectors and vowel separator
            | 0x200B..=0x200F // zero-width space and joiners, LRM, RLM
            | 0x202A..=0x202E // bidi embeddings and overrides
            | 0x2060..=0x206F // word joiner, invisible operators, bidi isolates
            | 0x3164          // Hangul filler
            | 0xFE00..=0xFE0F // variation selectors
            | 0xFEFF          // zero-width no-break space
            | 0xFFA0
            | 0xFFF9..=0xFFFB // interlinear annotation
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE007F // tag characters
            | 0xE0100..=0xE01EF)
}

/// Uploader text as the app shows it: one line (runs of spaces, tabs and line breaks
/// become one space), every invisible or control character written as `[U+XXXX]`, and
/// at most `cap` characters with `…` at the end when it was cut. An escape is never cut
/// in half. Empty text gives an empty string.
///
/// Reading stops as soon as the text is known to be longer than `cap`, so a hostile
/// string of many megabytes costs no more than its first few hundred characters.
pub fn uploader_text(text: &str, cap: usize) -> String {
    let mut t = Capped {
        out: String::new(),
        used: 0,
        cut_at: None,
        cap,
    };
    let mut space = false;
    let mut buf = [0u8; 4];
    for c in text.trim().chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        let fits = (!space || t.push(" ", 1))
            && if is_invisible_or_control(c) {
                let escape = format!("[U+{:04X}]", c as u32);
                t.push(&escape, escape.len())
            } else {
                t.push(c.encode_utf8(&mut buf), 1)
            };
        space = false;
        if !fits {
            // Too long: cut after the last whole piece that leaves room for `…`.
            let mut out = t.out;
            out.truncate(t.cut_at.unwrap_or(0));
            out.truncate(out.trim_end().len());
            out.push('…');
            return out;
        }
    }
    t.out
}

/// Text being built by [`uploader_text`], one piece (a character, a space or an escape)
/// at a time.
struct Capped {
    out: String,
    /// Characters in `out`.
    used: usize,
    /// The end of the last whole piece that fits in `cap - 1` characters, leaving room
    /// for `…`; where `out` is cut when the text turns out longer than `cap`.
    cut_at: Option<usize>,
    cap: usize,
}

impl Capped {
    /// Adds a piece of `chars` characters; false once the text is longer than the cap.
    fn push(&mut self, piece: &str, chars: usize) -> bool {
        if self.cut_at.is_none() && self.used + chars > self.cap.saturating_sub(1) {
            self.cut_at = Some(self.out.len());
        }
        self.out.push_str(piece);
        self.used += chars;
        self.used <= self.cap
    }
}

/// A string, or the strings of a list (other values dropped).
fn strings(v: Option<&serde_json::Value>) -> Vec<&str> {
    match v {
        Some(serde_json::Value::String(s)) => vec![s.as_str()],
        Some(serde_json::Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).collect(),
        _ => Vec::new(),
    }
}

/// A language code (`en`, `fra`, `zh-Hans`, `pt-BR`) or `multilingual`.
fn is_language_code(s: &str) -> bool {
    if s.eq_ignore_ascii_case("multilingual") {
        return true;
    }
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_alphabetic())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// A Hugging Face task name: lower-case letters, digits and hyphens.
fn is_task_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 50
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// An absolute https link without a user name, as text; `None` for anything else.
fn https_link(text: &str) -> Option<String> {
    let url = Url::parse(text.trim()).ok()?;
    (url.scheme() == "https" && url.host_str().is_some() && url.username().is_empty())
        .then(|| url.to_string())
        .filter(|u| u.len() <= MAX_LINK_CHARS)
}

/// The longest licence link kept (a link is percent-encoded ASCII once parsed).
const MAX_LINK_CHARS: usize = 500;

/// What the uploader lists, from a repository answer (`repo_id` already validated).
fn parse_hub_info(repo_id: &str, commit: &str, endpoint: &Url, v: &serde_json::Value) -> HubInfo {
    let card = v.get("cardData").filter(|c| c.is_object());
    let card_field = |k: &str| card.and_then(|c| c.get(k));
    let tags: Vec<String> = strings(v.get("tags"))
        .into_iter()
        .map(str::to_ascii_lowercase)
        .collect();

    // Base models: the card's `base_model`, else the `base_model:[relation:]owner/name`
    // tags. Only real repository ids are kept.
    let mut bases: Vec<String> = strings(card_field("base_model"))
        .into_iter()
        .map(str::trim)
        .map(str::to_string)
        .collect();
    if bases.is_empty() {
        for t in strings(v.get("tags")) {
            let Some(rest) = t.strip_prefix("base_model:") else {
                continue;
            };
            let rest = ["quantized:", "finetune:", "adapter:", "merge:"]
                .iter()
                .find_map(|r| rest.strip_prefix(r))
                .unwrap_or(rest);
            bases.push(rest.trim().to_string());
        }
    }
    let mut base_models: Vec<String> = Vec::new();
    for b in bases {
        if validate_repo_id(&b).is_ok() && !base_models.iter().any(|x| x.eq_ignore_ascii_case(&b)) {
            base_models.push(b);
        }
        if base_models.len() == MAX_BASE_MODELS {
            break;
        }
    }

    let mut languages: Vec<String> = Vec::new();
    for l in strings(card_field("language")) {
        let l = l.trim();
        if is_language_code(l) && !languages.iter().any(|x| x.eq_ignore_ascii_case(l)) {
            languages.push(l.to_string());
        }
        if languages.len() == MAX_LANGUAGES {
            break;
        }
    }

    // The licence: the `license:` tag, else the card's; "other" names itself in
    // `license_name`.
    let license_id = v.get("tags").and_then(license_from_tags).or_else(|| {
        strings(card_field("license"))
            .first()
            .map(|s| s.to_string())
    });
    let license = license_id
        .map(
            |id| match card_field("license_name").and_then(|n| n.as_str()) {
                Some(name) if id.eq_ignore_ascii_case("other") && !name.trim().is_empty() => {
                    name.to_string()
                }
                _ => id,
            },
        )
        .map(|l| uploader_text(&l, UPLOADER_TEXT_CAP))
        .filter(|l| !l.is_empty());
    let license_url = card_field("license_link")
        .and_then(|l| l.as_str())
        .and_then(|link| {
            https_link(link).or_else(|| {
                let path = link.trim().trim_start_matches("./");
                validate_repo_path(path).ok()?;
                let mut u = endpoint.clone();
                u.path_segments_mut()
                    .ok()?
                    .pop_if_empty()
                    .extend(repo_id.split('/'))
                    .push("blob")
                    .push(commit)
                    .extend(path.split('/'));
                Some(u.to_string())
            })
        });

    let mut known: Vec<String> = Vec::new();
    for t in &tags {
        if KNOWN_TAGS.contains(&t.as_str()) && !known.contains(t) {
            known.push(t.clone());
        }
    }

    let pipeline_tag = v
        .get("pipeline_tag")
        .or_else(|| card_field("pipeline_tag"))
        .and_then(|p| p.as_str())
        .filter(|p| is_task_name(p))
        .map(str::to_string);
    let last_modified = v
        .get("lastModified")
        .and_then(|d| d.as_str())
        .filter(|d| {
            let b = d.as_bytes();
            b.len() >= 10
                && b[..4].iter().all(u8::is_ascii_digit)
                && b[4] == b'-'
                && b[5..7].iter().all(u8::is_ascii_digit)
                && b[7] == b'-'
                && b[8..10].iter().all(u8::is_ascii_digit)
        })
        .map(|d| uploader_text(d, 40));

    HubInfo {
        author: v
            .get("author")
            .and_then(|a| a.as_str())
            .map(|a| uploader_text(a, UPLOADER_TEXT_CAP))
            .filter(|a| !a.is_empty()),
        pipeline_tag,
        base_models,
        languages,
        license,
        license_url,
        tags: known,
        downloads: v.get("downloads").and_then(|d| d.as_u64()),
        likes: v.get("likes").and_then(|d| d.as_u64()),
        last_modified,
    }
}

/// Where a file's bytes are, with the Hub's own size and hash for it.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// The URL to fetch with [`HfClient::download_client`]. Never log it.
    pub url: Url,
    pub size: Option<u64>,
    pub sha256: Option<String>,
    pub commit: Option<String>,
}

/// Checks a repository id: `owner/name`, ASCII letters, digits, `-`, `_`, `.`.
pub fn validate_repo_id(id: &str) -> Result<(&str, &str), HfError> {
    let bad = || HfError::InvalidName(id.to_string());
    let (owner, name) = id.split_once('/').ok_or_else(bad)?;
    let ok = |s: &str| {
        !s.is_empty()
            && s.len() <= 96
            && s != "."
            && s != ".."
            && !s.starts_with('.')
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if ok(owner) && ok(name) {
        Ok((owner, name))
    } else {
        Err(bad())
    }
}

/// Checks a file path inside a repository and returns its segments. Rejects
/// anything that could escape the destination folder on Windows or macOS, a Windows
/// device name, and characters that hide what a name says (invisible, bidirectional or
/// control characters, [`is_invisible_or_control`], and the line and paragraph
/// separators).
pub fn validate_repo_path(path: &str) -> Result<Vec<&str>, HfError> {
    let bad = || HfError::InvalidName(path.to_string());
    if path.is_empty() || path.len() > 512 || path.starts_with('/') {
        return Err(bad());
    }
    let segments: Vec<&str> = path.split('/').collect();
    for s in &segments {
        if s.is_empty()
            || *s == "."
            || *s == ".."
            || s.ends_with('.')
            || s.ends_with(' ')
            || is_device_name(s)
            || s.chars().any(|c| {
                is_invisible_or_control(c)
                    || matches!(
                        c,
                        '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\u{2028}' | '\u{2029}'
                    )
            })
        {
            return Err(bad());
        }
    }
    Ok(segments)
}

/// Whether Windows reads the file name `segment` as a device: CON, PRN, AUX, NUL, COM and
/// LPT with a digit or a superscript one, two or three, before any extension, whatever the
/// case and with spaces before the first dot ("AUX .gguf" is AUX).
fn is_device_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            let mut chars = rest.chars();
            matches!(
                (chars.next(), chars.next()),
                (Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
            )
        })
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

/// Whether a redirect target may be fetched (HTTPS on the Hub, its CDN, or the mirror).
fn allowed_download_host(url: &Url, mirror_host: Option<&str>) -> bool {
    if url.scheme() != "https" || url.port().is_some_and(|p| p != 443) {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "huggingface.co" || host.ends_with(".hf.co") || mirror_host.is_some_and(|m| host == m)
}

fn strip_quotes(s: &str) -> String {
    s.trim()
        .trim_start_matches("W/")
        .trim_matches('"')
        .to_ascii_lowercase()
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn header_str<'a>(h: &'a HeaderMap, name: &str) -> Option<&'a str> {
    h.get(name).and_then(|v| v.to_str().ok())
}

/// Seconds until the rate-limit window resets, from `ratelimit: "api";r=0;t=29`.
fn retry_after(h: &HeaderMap) -> u64 {
    header_str(h, "ratelimit")
        .and_then(|v| {
            v.split(';')
                .find_map(|p| p.trim().strip_prefix("t=")?.parse().ok())
        })
        .or_else(|| header_str(h, "retry-after").and_then(|v| v.parse().ok()))
        .unwrap_or(60)
}

/// Maps an error response to [`HfError`] (docs/research/huggingface.md).
fn error_for(status: StatusCode, headers: &HeaderMap, body: &str) -> HfError {
    let code = header_str(headers, "x-error-code").unwrap_or("");
    match (status.as_u16(), code) {
        (401, "GatedRepo") => HfError::NeedsToken,
        (403, "GatedRepo") => HfError::NeedsTerms,
        (401, _) => HfError::NotFound,
        (404, "EntryNotFound") => HfError::FileNotFound,
        (404, _) => HfError::NotFound,
        (429, _) => HfError::RateLimited(retry_after(headers)),
        (s, _) => HfError::Http {
            status: s,
            message: header_str(headers, "x-error-message")
                .map(str::to_string)
                .unwrap_or_else(|| body.chars().take(300).collect()),
        },
    }
}

/// The most redirects one question follows.
const MAX_REDIRECTS: usize = 5;

fn too_many_redirects() -> HfError {
    HfError::Http {
        status: 310,
        message: "too many redirects".into(),
    }
}

/// Whether the raw `tags` hold `not-for-all-audiences` (any case).
fn not_for_all_audiences(tags: Option<&serde_json::Value>) -> bool {
    strings(tags)
        .iter()
        .any(|t| t.eq_ignore_ascii_case("not-for-all-audiences"))
}

fn license_from_tags(tags: &serde_json::Value) -> Option<String> {
    tags.as_array()?
        .iter()
        .filter_map(|t| t.as_str())
        .find_map(|t| t.strip_prefix("license:").map(str::to_string))
}

fn template_flags(template: Option<&str>) -> (bool, bool) {
    let t = template.unwrap_or("").to_ascii_lowercase();
    let tools = t.contains("tools");
    let thinking =
        t.contains("<think>") || t.contains("enable_thinking") || t.contains("reasoning_content");
    (tools, thinking)
}

impl HfClient {
    pub fn new(config: HfConfig) -> Result<Self, HfError> {
        let mut endpoint = Url::parse(config.endpoint.trim_end_matches('/'))
            .map_err(|_| HfError::InvalidName(config.endpoint.clone()))?;
        if endpoint.scheme() != "https" {
            return Err(HfError::InvalidName(
                "the Hugging Face endpoint must use https".into(),
            ));
        }
        let official = endpoint.host_str() == Some("huggingface.co");
        if official {
            // The Hub is at its host's root, whatever page of it was given.
            endpoint.set_path("");
        }
        let build = || {
            net::client(config.reason)
                .user_agent(config.user_agent.clone())
                .redirect(net::Redirect::None)
                .connect_timeout(Duration::from_secs(20))
                .read_timeout(Duration::from_secs(60))
                .build()
                .map_err(HfError::from)
        };
        Ok(Self {
            api: build()?,
            download: build()?,
            endpoint,
            token: if official {
                config.token.filter(|t| !t.trim().is_empty())
            } else {
                None
            },
            official,
            #[cfg(any(test, feature = "test-support"))]
            allow_http_loopback: false,
        })
    }

    /// A client for tests that talks plain HTTP to a local server. Other crates' tests reach
    /// it through the `test-support` feature, which only a dev-dependency turns on.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test(endpoint: &str) -> Self {
        let api = net::loopback().build().unwrap();
        Self {
            download: api.clone(),
            api,
            endpoint: Url::parse(endpoint).unwrap(),
            token: None,
            official: false,
            allow_http_loopback: true,
        }
    }

    /// Why this client contacts the Hub (`None` for a loopback test client).
    pub fn reason(&self) -> Option<net::Reason> {
        self.api.reason()
    }

    pub fn is_official(&self) -> bool {
        self.official
    }

    pub fn has_token(&self) -> bool {
        self.token.is_some()
    }

    /// `path` (from `/`) on the endpoint, below the endpoint's own path when it has one (a
    /// mirror such as `https://proxy.example/huggingface`).
    fn url(&self, path: &str) -> Url {
        let mut u = self.endpoint.clone();
        u.set_path(&format!(
            "{}{path}",
            self.endpoint.path().trim_end_matches('/')
        ));
        u
    }

    fn api_get(&self, url: Url) -> reqwest::RequestBuilder {
        let req = self.api.get(url);
        match &self.token {
            Some(t) => req.bearer_auth(t),
            None => req,
        }
    }

    /// Asks for `url`, following the redirects that stay on this endpoint, as
    /// [`HfClient::resolve`] does: Hugging Face answers a renamed repository's old id with
    /// one. Any other redirect is the answer, which the caller refuses. The query goes along
    /// when the new address has none.
    async fn get(&self, mut url: Url) -> Result<reqwest::Response, HfError> {
        for _ in 0..MAX_REDIRECTS {
            let resp = self.api_get(url.clone()).send().await?;
            let next = Some(resp.status())
                .filter(StatusCode::is_redirection)
                .and_then(|_| header_str(resp.headers(), LOCATION.as_str()))
                .and_then(|to| url.join(to).ok())
                .filter(|to| to.origin() == self.endpoint.origin());
            let Some(mut next) = next else {
                return Ok(resp);
            };
            if next.query().is_none() {
                next.set_query(url.query());
            }
            url = next;
        }
        Err(too_many_redirects())
    }

    async fn json(&self, url: Url) -> Result<(serde_json::Value, HeaderMap), HfError> {
        let resp = self.get(url).await?;
        let status = resp.status();
        let headers = resp.headers().clone();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(error_for(status, &headers, &body));
        }
        let v = resp
            .json()
            .await
            .map_err(|e| HfError::Parse(e.without_url().to_string()))?;
        Ok((v, headers))
    }

    /// One page of GGUF repositories matching the query.
    pub async fn search(&self, q: &SearchQuery) -> Result<SearchPage, HfError> {
        self.search_url(self.chat_search_url(q)).await
    }

    /// The chat search's address. Besides [`SEARCH_EXPAND`] it asks for `gguf`, for each
    /// repository's kind ([`RepoSummary::unknown_architecture`]). The field cannot be narrowed
    /// to the name (`expand[]=gguf.architecture` is refused), and the chat template's text
    /// comes with it: about 0.8 MB for a page of 50 against 25 KB without it.
    fn chat_search_url(&self, q: &SearchQuery) -> Url {
        let text = q.text.trim();
        let mut url = self.url("/api/models");
        {
            let mut p = url.query_pairs_mut();
            p.append_pair("filter", "gguf");
            if !q.all_gguf {
                p.append_pair("filter", "conversational");
            }
            if !text.is_empty() {
                p.append_pair("search", text);
            }
            p.append_pair("sort", q.sort.as_str());
            p.append_pair("limit", "50");
            for e in SEARCH_EXPAND.iter().chain(&["gguf"]) {
                p.append_pair("expand[]", e);
            }
        }
        url
    }

    /// Search both media pipeline tags across formats, plus repositories without a tag whose
    /// names say what they are ([`gen_search::verdict_hint`]); the LoRA search asks for the
    /// `lora` tag in all three. An exact owner/repository query is answered by its listing.
    pub async fn search_generators(
        &self,
        text: &str,
        kind: GenSearchKind,
    ) -> Result<Vec<RepoSummary>, HfError> {
        let text = text.trim();
        if validate_repo_id(text).is_ok() {
            // An exact repository can be private, untagged or outside the popular search page.
            match self.repo_by_current_id(text).await {
                Ok(repo) => {
                    return Ok(vec![RepoSummary {
                        id: repo.id,
                        gated: repo.gated,
                        license: repo.license,
                        downloads: repo.info.downloads.unwrap_or_default(),
                        likes: repo.info.likes.unwrap_or_default(),
                        pipeline_tag: repo.info.pipeline_tag,
                        last_modified: repo.info.last_modified,
                        not_for_all_audiences: repo.not_for_all_audiences,
                        unknown_architecture: None,
                        parameters: None,
                    }]);
                }
                Err(HfError::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
        let [first, second, untagged] = self.generator_search_urls(text, kind);
        let (first, second, untagged) = futures_util::try_join!(
            self.search_url(first),
            self.search_url(second),
            self.search_url(untagged)
        )?;
        Ok(rank_generator_searches(
            vec![first.items, second.items],
            untagged.items,
            kind,
            text.trim(),
        ))
    }

    /// 0.3.0 Voice: GGUF repositories tagged text-to-speech or text-to-audio, and when text is
    /// typed, GGUF repositories without a tag that match it ([`merge_voice_searches`]); each
    /// with its commit and file names, at most [`VOICE_SEARCH_MOST`]. An exact owner/repository
    /// query is answered by its listing, as [`HfClient::search_generators`] does. Text past
    /// [`VOICE_SEARCH_TEXT_MOST`] characters is cut first.
    pub async fn search_voice(&self, text: &str) -> Result<Vec<VoiceSearchHit>, HfError> {
        let text = text.trim();
        // 0.3.0 (Task VB): text past the most a search sends is cut, before anything is asked.
        let text = match text.char_indices().nth(VOICE_SEARCH_TEXT_MOST) {
            Some((end, _)) => text[..end].trim_end(),
            None => text,
        };
        if validate_repo_id(text).is_ok() {
            match self.repo_by_current_id(text).await {
                Ok(repo) => {
                    let files = repo
                        .files
                        .iter()
                        .filter(|f| is_gguf_path(&f.path))
                        .cloned()
                        .collect();
                    return Ok(vec![VoiceSearchHit {
                        summary: RepoSummary {
                            id: repo.id,
                            gated: repo.gated,
                            license: repo.license,
                            downloads: repo.info.downloads.unwrap_or_default(),
                            likes: repo.info.likes.unwrap_or_default(),
                            pipeline_tag: repo.info.pipeline_tag,
                            last_modified: repo.info.last_modified,
                            not_for_all_audiences: repo.not_for_all_audiences,
                            unknown_architecture: None,
                            parameters: None,
                        },
                        commit: Some(repo.commit),
                        files,
                    }]);
                }
                Err(HfError::NotFound) => {}
                Err(e) => return Err(e),
            }
        }
        let pages = futures_util::future::try_join_all(
            self.voice_search_urls(text)
                .into_iter()
                .map(|url| self.voice_search_page(url)),
        )
        .await?;
        let mut pages = pages.into_iter();
        let tagged: Vec<VoiceSearchHit> = pages
            .by_ref()
            .take(VOICE_PIPELINE_TAGS.len())
            .flatten()
            .collect();
        let untagged: Vec<VoiceSearchHit> = pages.flatten().collect();
        Ok(merge_voice_searches(tagged, untagged, text))
    }

    /// The addresses [`HfClient::search_voice`] asks: each voice tag, then (only when `text`
    /// is not empty) no tag; all for GGUF repositories, most downloads first, with their files
    /// and commit.
    fn voice_search_urls(&self, text: &str) -> Vec<Url> {
        let mut tags: Vec<Option<&str>> = VOICE_PIPELINE_TAGS.iter().copied().map(Some).collect();
        if !text.is_empty() {
            tags.push(None);
        }
        tags.into_iter()
            .map(|tag| {
                let mut url = self.url("/api/models");
                {
                    let mut p = url.query_pairs_mut();
                    if let Some(tag) = tag {
                        p.append_pair("pipeline_tag", tag);
                    }
                    p.append_pair("filter", "gguf");
                    if !text.is_empty() {
                        p.append_pair("search", text);
                    }
                    p.append_pair("sort", Sort::Downloads.as_str());
                    p.append_pair("limit", &VOICE_SEARCH_MOST.to_string());
                    for e in SEARCH_EXPAND.iter().chain(&["siblings", "sha"]) {
                        p.append_pair("expand[]", e);
                    }
                }
                url
            })
            .collect()
    }

    /// One answer of a voice search, read with each item's commit and `.gguf` file names.
    async fn voice_search_page(&self, url: Url) -> Result<Vec<VoiceSearchHit>, HfError> {
        let (v, _) = self.json(url).await?;
        let arr = v
            .as_array()
            .ok_or_else(|| HfError::Parse("expected a list".into()))?;
        Ok(arr
            .iter()
            .filter_map(|m| {
                let summary = parse_search_item(m)?;
                let commit = m
                    .get("sha")
                    .and_then(|s| s.as_str())
                    .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_ascii_lowercase);
                let files = m
                    .get("siblings")
                    .and_then(|s| s.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|f| f.get("rfilename")?.as_str())
                            .filter(|path| is_gguf_path(path) && validate_repo_path(path).is_ok())
                            .map(|path| RepoFile {
                                path: path.to_string(),
                                size: 0,
                                sha256: None,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(VoiceSearchHit {
                    summary,
                    commit,
                    files,
                })
            })
            .collect())
    }

    /// The three addresses [`HfClient::search_generators`] asks: the two pipeline tags of
    /// `kind`, then none; each with `kind`'s filter, if any.
    fn generator_search_urls(&self, text: &str, kind: GenSearchKind) -> [Url; 3] {
        let [first, second] = kind.pipeline_tags();
        [Some(first), Some(second), None].map(|tag| {
            let mut url = self.url("/api/models");
            {
                let mut p = url.query_pairs_mut();
                if let Some(tag) = tag {
                    p.append_pair("pipeline_tag", tag);
                }
                if let Some(filter) = kind.filter() {
                    p.append_pair("filter", filter);
                }
                let text = text.trim();
                if !text.is_empty() {
                    p.append_pair("search", text);
                }
                p.append_pair("sort", Sort::Downloads.as_str());
                p.append_pair("limit", "30");
                for e in SEARCH_EXPAND {
                    p.append_pair("expand[]", e);
                }
            }
            url
        })
    }

    /// The page after `next` (from a previous [`SearchPage`]). The URL must point at
    /// this client's endpoint and its search API.
    pub async fn search_next(&self, next: &str) -> Result<SearchPage, HfError> {
        let url = Url::parse(next).map_err(|_| HfError::InvalidName(next.into()))?;
        if !self.is_search(&url) {
            return Err(HfError::InvalidName("unexpected next-page address".into()));
        }
        self.search_url(url).await
    }

    async fn search_url(&self, url: Url) -> Result<SearchPage, HfError> {
        let (v, headers) = self.json(url).await?;
        let arr = v
            .as_array()
            .ok_or_else(|| HfError::Parse("expected a list".into()))?;
        let items = parse_search_items(arr);
        let next = header_str(&headers, "link")
            .and_then(parse_next_link)
            .filter(|n| Url::parse(n).is_ok_and(|u| self.is_search(&u)));
        Ok(SearchPage { items, next })
    }

    /// Whether `url` is this client's endpoint's search API.
    fn is_search(&self, url: &Url) -> bool {
        url.origin() == self.endpoint.origin() && url.path() == self.url("/api/models").path()
    }

    /// Every file with size and SHA-256, the commit, the gated state and the GGUF block.
    pub async fn repo(&self, repo_id: &str, revision: Option<&str>) -> Result<RepoDetail, HfError> {
        let v = self.repo_answer(repo_id, revision).await?;
        parse_repo_detail(repo_id, &v, &self.endpoint)
    }

    /// [`HfClient::repo`] of an id someone typed, under the id its answer gives: a renamed
    /// repository's new one, or the same one in its own case.
    async fn repo_by_current_id(&self, typed: &str) -> Result<RepoDetail, HfError> {
        let v = self.repo_answer(typed, None).await?;
        let id = v
            .get("id")
            .and_then(|id| id.as_str())
            .filter(|id| validate_repo_id(id).is_ok())
            .unwrap_or(typed);
        parse_repo_detail(id, &v, &self.endpoint)
    }

    async fn repo_answer(
        &self,
        repo_id: &str,
        revision: Option<&str>,
    ) -> Result<serde_json::Value, HfError> {
        validate_repo_id(repo_id)?;
        let path = match revision {
            Some(rev) => {
                if !rev
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                {
                    return Err(HfError::InvalidName(rev.into()));
                }
                format!("/api/models/{repo_id}/revision/{rev}")
            }
            None => format!("/api/models/{repo_id}"),
        };
        let mut url = self.url(&path);
        url.query_pairs_mut()
            .append_pair("blobs", "true")
            .append_pair("expand[]", "gguf");
        // expand[] limits the answer to the listed fields, so ask for the rest too
        // (0.0.6: and what the comparison shows from the uploader).
        for e in REPO_EXPAND {
            url.query_pairs_mut().append_pair("expand[]", e);
        }
        Ok(self.json(url).await?.0)
    }

    /// The repository's page on this client's endpoint (`<endpoint>/<owner>/<name>`), for
    /// "Show model card". `None` for a name that is not a repository id.
    pub fn page_url(&self, repo_id: &str) -> Option<String> {
        validate_repo_id(repo_id).ok()?;
        let mut u = self.endpoint.clone();
        u.path_segments_mut()
            .ok()?
            .pop_if_empty()
            .extend(repo_id.split('/'));
        Some(u.to_string())
    }

    /// The endpoint as text (`https://huggingface.co`), to key what is remembered per
    /// endpoint.
    pub fn endpoint(&self) -> &str {
        self.endpoint.as_str()
    }

    /// The model card as text, cut at 256 KB. Untrusted: shown as sanitised text.
    pub async fn model_card(&self, repo_id: &str, commit: &str) -> Result<String, HfError> {
        validate_repo_id(repo_id)?;
        let url = self.url(&format!("/{repo_id}/raw/{commit}/README.md"));
        let resp = self.get(url).await?;
        let status = resp.status();
        if !status.is_success() {
            let headers = resp.headers().clone();
            return Err(error_for(status, &headers, ""));
        }
        let bytes = resp.bytes().await?;
        let cut = &bytes[..bytes.len().min(MAX_CARD_BYTES)];
        Ok(String::from_utf8_lossy(cut).into_owned())
    }

    /// Checks the token and returns the account name.
    pub async fn whoami(&self) -> Result<String, HfError> {
        if self.token.is_none() {
            return Err(HfError::InvalidToken);
        }
        match self.json(self.url("/api/whoami-v2")).await {
            Ok((v, _)) => Ok(v
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string()),
            Err(HfError::NotFound) | Err(HfError::NeedsToken) => Err(HfError::InvalidToken),
            Err(e) => Err(e),
        }
    }

    /// Resolves a file to its download URL without downloading it, following at
    /// most a few same-host redirects.
    pub async fn resolve(
        &self,
        repo_id: &str,
        commit: &str,
        file: &str,
    ) -> Result<Resolved, HfError> {
        validate_repo_id(repo_id)?;
        validate_repo_path(file)?;
        if !commit
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err(HfError::InvalidName(commit.into()));
        }
        let mut url = self.url(&format!("/{repo_id}/resolve/{commit}/"));
        url.path_segments_mut()
            .map_err(|_| HfError::InvalidName(file.into()))?
            .pop_if_empty()
            .extend(file.split('/'));
        let mut size = None;
        let mut sha = None;
        let mut repo_commit = None;
        for _ in 0..MAX_REDIRECTS {
            let req = self.api.head(url.clone());
            let req = match &self.token {
                Some(t) => req.bearer_auth(t),
                None => req,
            };
            let resp = req.send().await?;
            let status = resp.status();
            let headers = resp.headers().clone();
            if size.is_none() {
                size = header_str(&headers, "x-linked-size").and_then(|v| v.parse().ok());
            }
            if sha.is_none() {
                sha = header_str(&headers, "x-linked-etag")
                    .map(strip_quotes)
                    .filter(|s| is_sha256_hex(s));
            }
            if repo_commit.is_none() {
                repo_commit = header_str(&headers, "x-repo-commit").map(str::to_string);
            }
            if status.is_redirection() {
                let loc = header_str(&headers, LOCATION.as_str())
                    .ok_or_else(|| HfError::Parse("redirect without a location".into()))?;
                let next = url
                    .join(loc)
                    .map_err(|_| HfError::Parse("bad redirect location".into()))?;
                if next.origin() == self.endpoint.origin() {
                    url = next;
                    continue;
                }
                let mirror = (!self.official).then(|| self.endpoint.host_str()).flatten();
                if !self.download_host_ok(&next, mirror) {
                    return Err(HfError::BlockedHost(
                        next.host_str().unwrap_or("?").to_string(),
                    ));
                }
                return Ok(Resolved {
                    url: next,
                    size,
                    sha256: sha,
                    commit: repo_commit,
                });
            }
            if status.is_success() {
                // Served directly (small files, or a mirror without a CDN).
                if size.is_none() {
                    size = header_str(&headers, "content-length").and_then(|v| v.parse().ok());
                }
                return Ok(Resolved {
                    url,
                    size,
                    sha256: sha,
                    commit: repo_commit,
                });
            }
            let body = resp.text().await.unwrap_or_default();
            return Err(error_for(status, &headers, &body));
        }
        Err(too_many_redirects())
    }

    /// The first `max_bytes` of a file (for reading a GGUF header before download).
    pub async fn fetch_head(
        &self,
        repo_id: &str,
        commit: &str,
        file: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, HfError> {
        let resolved = self.resolve(repo_id, commit, file).await?;
        let resp = self
            .request_for(&resolved)
            .header("Range", format!("bytes=0-{}", max_bytes.saturating_sub(1)))
            .header("Accept-Encoding", "identity")
            .send()
            .await?;
        let status = resp.status();
        if !(status.is_success()) {
            let headers = resp.headers().clone();
            return Err(error_for(status, &headers, ""));
        }
        // A server that ignores Range sends the whole file; stop reading at the limit.
        let mut out = Vec::with_capacity(max_bytes.min(16 << 20) as usize);
        let mut stream = resp.bytes_stream();
        use futures_util::StreamExt;
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            let room = (max_bytes as usize).saturating_sub(out.len());
            out.extend_from_slice(&chunk[..chunk.len().min(room)]);
            if out.len() as u64 >= max_bytes {
                break;
            }
        }
        Ok(out)
    }

    fn download_host_ok(&self, url: &Url, mirror: Option<&str>) -> bool {
        #[cfg(any(test, feature = "test-support"))]
        if self.allow_http_loopback && url.host_str() == Some("127.0.0.1") {
            return true;
        }
        allowed_download_host(url, mirror)
    }

    /// The credential-free client for fetching [`Resolved::url`]; or, when the URL is
    /// on the Hub endpoint itself, the API client.
    pub(crate) fn request_for(&self, resolved: &Resolved) -> reqwest::RequestBuilder {
        if resolved.url.origin() == self.endpoint.origin() {
            self.api_get(resolved.url.clone())
        } else {
            self.download.get(resolved.url.clone())
        }
    }
}

/// The search answer's items that are repositories (others are left out).
fn parse_search_items(arr: &[serde_json::Value]) -> Vec<RepoSummary> {
    arr.iter().filter_map(parse_search_item).collect()
}

/// One search answer's item, when it is a repository.
fn parse_search_item(m: &serde_json::Value) -> Option<RepoSummary> {
    let id = m.get("id")?.as_str()?.to_string();
    validate_repo_id(&id).ok()?;
    Some(RepoSummary {
        downloads: m.get("downloads").and_then(|d| d.as_u64()).unwrap_or(0),
        likes: m.get("likes").and_then(|d| d.as_u64()).unwrap_or(0),
        gated: gated_of(m.get("gated").unwrap_or(&serde_json::Value::Bool(false))),
        license: m.get("tags").and_then(license_from_tags),
        last_modified: m
            .get("lastModified")
            .and_then(|d| d.as_str())
            .map(str::to_string),
        pipeline_tag: m
            .get("pipeline_tag")
            .and_then(|d| d.as_str())
            .map(str::to_string),
        not_for_all_audiences: not_for_all_audiences(m.get("tags")),
        unknown_architecture: unknown_kind(m),
        parameters: m
            .get("gguf")
            .and_then(|g| g.get("total"))
            .and_then(|t| t.as_u64())
            .filter(|&t| t > 0),
        id,
    })
}

/// Whether `path` names a GGUF file.
fn is_gguf_path(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".gguf")
}

/// Whether a file of a repository is an mmproj, by its name, as [`crate::classify`] tells
/// one.
fn is_mmproj_path(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.to_ascii_lowercase().contains("mmproj"))
}

/// A voice search's results ([`HfClient::search_voice`]): every repository the voice tags
/// found, and of the untagged search's, the exact repository and the ones that name no other
/// task and have an mmproj to read (an untagged chat model with no speech part is left out);
/// each repository once, the exact one first, then the most downloaded, at most
/// [`VOICE_SEARCH_MOST`].
fn merge_voice_searches(
    tagged: Vec<VoiceSearchHit>,
    untagged: Vec<VoiceSearchHit>,
    query: &str,
) -> Vec<VoiceSearchHit> {
    let exact = |hit: &VoiceSearchHit| hit.summary.id.eq_ignore_ascii_case(query);
    let speech_tag = |hit: &VoiceSearchHit| {
        hit.summary
            .pipeline_tag
            .as_deref()
            .is_none_or(|tag| VOICE_PIPELINE_TAGS.contains(&tag))
    };
    let has_mmproj = |hit: &VoiceSearchHit| hit.files.iter().any(|f| is_mmproj_path(&f.path));
    let mut by_id: BTreeMap<String, VoiceSearchHit> = BTreeMap::new();
    let kept = untagged
        .into_iter()
        .filter(|hit| exact(hit) || (speech_tag(hit) && has_mmproj(hit)));
    for hit in tagged.into_iter().chain(kept) {
        by_id.entry(hit.summary.id.clone()).or_insert(hit);
    }
    let mut out: Vec<VoiceSearchHit> = by_id.into_values().collect();
    out.sort_by_cached_key(|hit| {
        (
            !exact(hit),
            std::cmp::Reverse(hit.summary.downloads),
            hit.summary.id.clone(),
        )
    });
    out.truncate(VOICE_SEARCH_MOST);
    out
}

/// The kind a search item's `gguf` block names, when the model runner does not know it. The
/// name is the uploader's text: control characters are dropped and a long one is cut. A name
/// that is empty or "unknown" is not one, and neither is a picture, video or speech model's
/// (by its kind or by the author's task): no newer version will chat with it, so the card must
/// not hint that one might.
fn unknown_kind(item: &serde_json::Value) -> Option<String> {
    let name = item.get("gguf")?.get("architecture")?.as_str()?;
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let task = item.get("pipeline_tag").and_then(|t| t.as_str());
    (!name.is_empty()
        && name != "unknown"
        && !crate::arch::is_supported(&name)
        && crate::arch::not_for_chat(Some(&name), task).is_none())
    .then_some(name)
}

/// Merge media search pages when no exact repository was requested.
pub fn merge_generator_searches(
    tagged: Vec<Vec<RepoSummary>>,
    untagged: Vec<RepoSummary>,
    kind: GenSearchKind,
) -> Vec<RepoSummary> {
    rank_generator_searches(tagged, untagged, kind, "")
}

/// Search results: the exact repository first, then by what their names say
/// ([`GenSearchKind::rank`]), then by popularity. An untagged hit is kept only when it is the
/// exact repository or its name says what it is ([`GenSearchKind::keeps`]).
fn rank_generator_searches(
    tagged: Vec<Vec<RepoSummary>>,
    untagged: Vec<RepoSummary>,
    kind: GenSearchKind,
    query: &str,
) -> Vec<RepoSummary> {
    let hint =
        |item: &RepoSummary| gen_search::verdict_hint(&item.id, item.pipeline_tag.as_deref());
    let exact = |item: &RepoSummary| item.id.eq_ignore_ascii_case(query);
    let mut by_id: BTreeMap<String, RepoSummary> = BTreeMap::new();
    let all = tagged.into_iter().flatten().chain(
        untagged
            .into_iter()
            .filter(|i| exact(i) || kind.keeps(&hint(i))),
    );
    for item in all {
        by_id.entry(item.id.clone()).or_insert(item);
    }
    let mut out: Vec<RepoSummary> = by_id.into_values().collect();
    out.sort_by_cached_key(|item| {
        (
            !exact(item),
            kind.rank(&hint(item)),
            std::cmp::Reverse(item.downloads),
            item.id.clone(),
        )
    });
    out
}

/// The `rel="next"` target of a `Link` header.
fn parse_next_link(link: &str) -> Option<String> {
    link.split(',').find_map(|part| {
        let (target, params) = part.split_once(';')?;
        if !params
            .split(';')
            .any(|p| p.trim().replace(' ', "") == "rel=\"next\"")
        {
            return None;
        }
        Some(
            target
                .trim()
                .trim_start_matches('<')
                .trim_end_matches('>')
                .to_string(),
        )
    })
}

/// The fields [`HfClient::search`] (and `search_generators`) ask for.
const SEARCH_EXPAND: [&str; 6] = [
    "downloads",
    "likes",
    "gated",
    "tags",
    "lastModified",
    "pipeline_tag",
];

/// The fields [`HfClient::repo`] asks for besides `gguf` (expand[] limits the answer to
/// the listed fields).
pub const REPO_EXPAND: [&str; 10] = [
    "sha",
    "gated",
    "tags",
    "siblings",
    "cardData",
    "author",
    "downloads",
    "likes",
    "lastModified",
    "pipeline_tag",
];

/// Reads a repository answer (`GET /api/models/<repo>` with [`REPO_EXPAND`]) for
/// `repo_id`, already validated. Public so other crates' tests can read fixtures; the app
/// gets it through [`HfClient::repo`].
pub fn parse_repo_detail(
    repo_id: &str,
    v: &serde_json::Value,
    endpoint: &Url,
) -> Result<RepoDetail, HfError> {
    let commit = v
        .get("sha")
        .and_then(|s| s.as_str())
        .filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| HfError::Parse("no commit in the repository listing".into()))?
        .to_string();
    let files = v
        .get("siblings")
        .and_then(|s| s.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    let path = f.get("rfilename")?.as_str()?.to_string();
                    validate_repo_path(&path).ok()?;
                    let lfs = f.get("lfs");
                    let size = lfs
                        .and_then(|l| l.get("size"))
                        .or_else(|| f.get("size"))
                        .and_then(|s| s.as_u64())
                        .unwrap_or(0);
                    let sha256 = lfs
                        .and_then(|l| l.get("sha256"))
                        .and_then(|s| s.as_str())
                        .map(str::to_ascii_lowercase)
                        .filter(|s| is_sha256_hex(s));
                    Some(RepoFile { path, size, sha256 })
                })
                .collect()
        })
        .unwrap_or_default();
    let gguf = v.get("gguf").filter(|g| g.is_object()).map(|g| GgufInfo {
        architecture: g
            .get("architecture")
            .and_then(|s| s.as_str())
            .map(str::to_string),
        context_length: g.get("context_length").and_then(|s| s.as_u64()),
        parameters: g.get("total").and_then(|s| s.as_u64()),
        chat_template: g
            .get("chat_template")
            .and_then(|s| s.as_str())
            .map(str::to_string),
    });
    let (template_tools, template_thinking) =
        template_flags(gguf.as_ref().and_then(|g| g.chat_template.as_deref()));
    let license = v.get("tags").and_then(license_from_tags).or_else(|| {
        v.get("cardData")
            .and_then(|c| c.get("license"))
            .and_then(|l| l.as_str())
            .map(str::to_string)
    });
    let info = parse_hub_info(repo_id, &commit, endpoint, v);
    let mut quantized = strings(v.get("tags"))
        .into_iter()
        .filter_map(|tag| tag.strip_prefix("base_model:quantized:"))
        .filter(|id| validate_repo_id(id).is_ok());
    let quantized_from = quantized
        .next()
        .filter(|first| quantized.all(|other| other == *first))
        .map(str::to_owned);
    Ok(RepoDetail {
        info,
        quantized_from,
        id: repo_id.to_string(),
        commit,
        gated: gated_of(v.get("gated").unwrap_or(&serde_json::Value::Bool(false))),
        license,
        files,
        gguf,
        template_tools,
        template_thinking,
        not_for_all_audiences: not_for_all_audiences(v.get("tags")),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn repo_ids() {
        assert!(validate_repo_id("unsloth/Qwen3-8B-GGUF").is_ok());
        assert!(validate_repo_id("ggml-org/gpt-oss-20b-GGUF").is_ok());
        for bad in [
            "noslash",
            "a/b/c",
            "../x",
            "a/..",
            "a/.hidden",
            "a /b",
            "a/b?x",
            "",
            "/b",
            "a/",
        ] {
            assert!(validate_repo_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn repo_paths_cannot_escape() {
        assert_eq!(
            validate_repo_path("BF16/Model-BF16-00001-of-00002.gguf")
                .unwrap()
                .len(),
            2
        );
        assert!(validate_repo_path("model.gguf").is_ok());
        for bad in [
            "../x.gguf",
            "a/../../x.gguf",
            "/etc/passwd",
            "a//b.gguf",
            "a\\..\\b.gguf",
            "C:/x.gguf",
            "c:x.gguf",
            "con.gguf",
            "dir/NUL",
            "COM1.gguf",
            "lpt9",
            "trailing.",
            "space ",
            "a/./b",
            "",
            "x\u{0}.gguf",
            "what?.gguf",
            // 0.0.7 (P2 review m10): Windows' other device names, a device name before
            // spaces, and names that hide characters (a right-to-left override that shows
            // "fs.gguf" for "fs\u{202e}fugg.exe", a zero-width space, a byte order mark).
            "COM\u{b9}.gguf",
            "lpt\u{b2}",
            "COM\u{b3}.mmproj.gguf",
            "AUX .mmproj.gguf",
            "dir/con  .gguf",
            "Nul .txt",
            "COM0.gguf",
            "mmproj\u{202e}fugg.exe",
            "mmproj\u{200b}-F16.gguf",
            "\u{feff}mmproj.gguf",
            "a\u{2066}b/c.gguf",
            "mmproj\u{2028}x.gguf",
            "mmproj\u{2029}x.gguf",
        ] {
            assert!(validate_repo_path(bad).is_err(), "{bad:?}");
        }
        assert!(validate_repo_path("COMPUTE.gguf").is_ok());
        assert!(validate_repo_path("COM10.gguf").is_ok());
        assert!(validate_repo_path("AUXILIARY.gguf").is_ok());
        assert!(validate_repo_path("Ünïcödé/modèle-日本語.gguf").is_ok());
    }

    #[test]
    fn download_hosts() {
        let ok = |s: &str, m: Option<&str>| allowed_download_host(&Url::parse(s).unwrap(), m);
        assert!(ok("https://us.aws.cdn.hf.co/xet-bridge-us/abc?sig=1", None));
        assert!(ok("https://cas-bridge.xethub.hf.co/x", None));
        assert!(ok("https://huggingface.co/x", None));
        assert!(!ok("http://us.aws.cdn.hf.co/x", None));
        assert!(!ok("https://evil.com/x", None));
        assert!(!ok("https://hf.co.evil.com/x", None));
        assert!(!ok("https://evilhf.co/x", None));
        assert!(!ok("https://us.aws.cdn.hf.co:8443/x", None));
        assert!(ok("https://mirror.example/x", Some("mirror.example")));
        assert!(!ok("https://mirror.example/x", None));
    }

    #[test]
    fn errors_map_from_status_and_code() {
        let mut h = HeaderMap::new();
        h.insert("x-error-code", "GatedRepo".parse().unwrap());
        assert!(matches!(
            error_for(StatusCode::UNAUTHORIZED, &h, ""),
            HfError::NeedsToken
        ));
        assert!(matches!(
            error_for(StatusCode::FORBIDDEN, &h, ""),
            HfError::NeedsTerms
        ));
        let empty = HeaderMap::new();
        assert!(matches!(
            error_for(StatusCode::UNAUTHORIZED, &empty, ""),
            HfError::NotFound
        ));
        let mut h = HeaderMap::new();
        h.insert("x-error-code", "EntryNotFound".parse().unwrap());
        assert!(matches!(
            error_for(StatusCode::NOT_FOUND, &h, ""),
            HfError::FileNotFound
        ));
        let mut h = HeaderMap::new();
        h.insert("ratelimit", "\"api\";r=0;t=29".parse().unwrap());
        assert!(matches!(
            error_for(StatusCode::TOO_MANY_REQUESTS, &h, ""),
            HfError::RateLimited(29)
        ));
    }

    #[test]
    fn next_link() {
        let link = r#"<https://huggingface.co/api/models?filter=gguf&cursor=abc>; rel="next""#;
        assert_eq!(
            parse_next_link(link).as_deref(),
            Some("https://huggingface.co/api/models?filter=gguf&cursor=abc")
        );
        assert_eq!(parse_next_link(r#"<https://x>; rel="prev""#), None);
    }

    #[test]
    fn token_only_for_official_endpoint() {
        let c = HfClient::new(HfConfig {
            token: Some("hf_x".into()),
            ..HfConfig::default()
        })
        .unwrap();
        assert!(c.has_token());
        let m = HfClient::new(HfConfig {
            endpoint: "https://mirror.example".into(),
            token: Some("hf_x".into()),
            ..HfConfig::default()
        })
        .unwrap();
        assert!(!m.has_token());
        assert!(
            HfClient::new(HfConfig {
                endpoint: "http://mirror.example".into(),
                ..HfConfig::default()
            })
            .is_err()
        );
    }

    #[test]
    fn repo_detail_parsing() {
        let v = serde_json::json!({
            "sha": "0123456789abcdef0123456789abcdef01234567",
            "gated": "manual",
            "tags": ["gguf", "license:apache-2.0"],
            "gguf": {"architecture": "qwen3", "context_length": 40960, "total": 600000000,
                      "chat_template": "{% if tools %}{% endif %}<think>"},
            "siblings": [
                {"rfilename": "README.md", "size": 100},
                {"rfilename": "Qwen3-0.6B-Q8_0.gguf", "size": 1, "lfs": {"sha256": "AB".repeat(32), "size": 639447744}},
                {"rfilename": "../escape.gguf", "size": 1}
            ]
        });
        let d = parse_repo_detail("Qwen/Qwen3-0.6B-GGUF", &v, &official()).unwrap();
        assert_eq!(d.gated, Gated::Manual);
        assert_eq!(d.license.as_deref(), Some("apache-2.0"));
        assert_eq!(d.files.len(), 2);
        assert_eq!(d.files[1].size, 639447744);
        assert_eq!(d.files[1].sha256.as_deref(), Some("ab".repeat(32).as_str()));
        assert!(d.template_tools && d.template_thinking);
        assert_eq!(d.gguf.unwrap().context_length, Some(40960));
        assert!(
            parse_repo_detail("a/b", &serde_json::json!({"sha": "short"}), &official()).is_err()
        );
        // Without the new fields the uploader's list holds only the licence.
        let d = parse_repo_detail("Qwen/Qwen3-0.6B-GGUF", &v, &official()).unwrap();
        assert_eq!(
            d.info,
            HubInfo {
                license: Some("apache-2.0".into()),
                ..HubInfo::default()
            }
        );
    }

    // ---- 0.0.6 item 4: what the uploader lists -----------------------------------------

    fn official() -> Url {
        Url::parse(OFFICIAL_ENDPOINT).unwrap()
    }

    const FULL: &str = include_str!("../tests/fixtures/hf/repo-full.json");
    const HOSTILE: &str = include_str!("../tests/fixtures/hf/repo-hostile.json");

    fn detail(json: &str) -> RepoDetail {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        let id = v["id"].as_str().unwrap().to_string();
        parse_repo_detail(&id, &v, &official()).unwrap()
    }

    #[test]
    fn uploader_fields_are_kept() {
        let d = detail(FULL);
        assert_eq!(d.files.len(), 6);
        assert_eq!(d.gguf.as_ref().unwrap().parameters, Some(7_241_732_096));
        let i = &d.info;
        assert_eq!(i.author.as_deref(), Some("example-quants"));
        assert_eq!(i.pipeline_tag.as_deref(), Some("text-generation"));
        assert_eq!(i.base_models, ["example-labs/Sample-7B"]);
        assert_eq!(i.languages, ["en", "fr", "zh-Hans"]);
        // "other" names itself; a relative link points at the file in the repository.
        assert_eq!(i.license.as_deref(), Some("example-model-license"));
        assert_eq!(
            i.license_url.as_deref(),
            Some(
                "https://huggingface.co/example-quants/Sample-7B-GGUF/blob/4444444444444444444444444444444444444444/LICENSE"
            )
        );
        // Known tags only, lower case, once each: no formats, regions or base-model tags.
        assert_eq!(i.tags, ["conversational", "code", "tool-use"]);
        assert_eq!(i.downloads, Some(123_456));
        assert_eq!(i.likes, Some(789));
        assert_eq!(i.last_modified.as_deref(), Some("2026-04-18T09:12:44.000Z"));
    }

    /// The base models come from the tags when the card names none.
    #[test]
    fn base_model_from_tags() {
        let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
        v["cardData"].as_object_mut().unwrap().remove("base_model");
        v["tags"] = serde_json::json!([
            "base_model:finetune:example-labs/Sample-7B-Base",
            "base_model:example-labs/Sample-7B-Base",
            "base_model:quantized:not a repo"
        ]);
        let d = parse_repo_detail("example-quants/Sample-7B-GGUF", &v, &official()).unwrap();
        assert_eq!(d.info.base_models, ["example-labs/Sample-7B-Base"]);
        assert!(d.info.tags.is_empty());
    }

    /// Everything an uploader could use to mislead is made visible, capped or dropped.
    #[test]
    fn hostile_uploader_text_is_made_safe() {
        let d = detail(HOSTILE);
        let i = &d.info;
        // The right-to-left override is shown as its code, never applied.
        assert_eq!(i.author.as_deref(), Some("evil[U+202E]uploads"));
        // Markup in a task name or date is not a task name or a date.
        assert_eq!(i.pipeline_tag, None);
        assert_eq!(i.last_modified, None);
        // Only real repository ids; the zero-width space makes one invalid; five at most.
        assert_eq!(
            i.base_models,
            ["example-labs/Sample-7B", "a/b", "c/d", "e/f", "g/h"]
        );
        assert_eq!(i.languages, ["en", "multilingual"]);
        assert_eq!(i.tags, ["uncensored"]);
        // A licence name is one line of at most 300 characters; a javascript: link is not
        // a link.
        let l = i.license.as_deref().unwrap();
        assert!(
            (290..=UPLOADER_TEXT_CAP).contains(&l.chars().count()),
            "{l}"
        );
        assert!(
            l.starts_with("AAAA") && l.ends_with('…') && !l.contains('\n'),
            "{l}"
        );
        assert_eq!(i.license_url, None);
        assert_eq!(d.gated, Gated::Manual);
        // Nothing invisible survives anywhere.
        let all = serde_json::to_string(i).unwrap();
        for c in ['\u{202E}', '\u{200B}', '\n'] {
            assert!(!all.contains(c), "{c:?} in {all}");
        }
    }

    #[test]
    fn uploader_text_rules() {
        assert_eq!(uploader_text("  plain  ", 300), "plain");
        assert_eq!(uploader_text("a\n\tb\r\n  c", 300), "a b c");
        assert_eq!(uploader_text("abc\u{202E}def", 300), "abc[U+202E]def");
        assert_eq!(
            uploader_text("x\u{200B}\u{FEFF}y", 300),
            "x[U+200B][U+FEFF]y"
        );
        assert_eq!(uploader_text("\u{7}bell", 300), "[U+0007]bell");
        assert_eq!(
            uploader_text("<b>bold</b>", 300),
            "<b>bold</b>",
            "text, never markup"
        );
        assert_eq!(uploader_text("", 300), "");
        // Cut to the cap with an ellipsis, counted in characters.
        let long = "é".repeat(400);
        let cut = uploader_text(&long, 300);
        assert_eq!(cut.chars().count(), 300);
        assert!(cut.ends_with('…'));
        assert_eq!(uploader_text(&"a".repeat(300), 300), "a".repeat(300));
        // An escape is never cut in half.
        let cut = uploader_text(&format!("{}\u{202E}tail", "a".repeat(295)), 300);
        assert_eq!(cut, format!("{}…", "a".repeat(295)));
    }

    /// The rules of [`uploader_text`] as first written: every character expanded, then
    /// cut. The real one must give the same text without expanding past the cap.
    fn uploader_text_reference(text: &str, cap: usize) -> String {
        let mut pieces: Vec<String> = Vec::new();
        let mut space = false;
        for c in text.trim().chars() {
            if c.is_whitespace() {
                space = true;
                continue;
            }
            if space {
                pieces.push(" ".into());
                space = false;
            }
            if is_invisible_or_control(c) {
                pieces.push(format!("[U+{:04X}]", c as u32));
            } else {
                pieces.push(c.to_string());
            }
        }
        let len = |p: &String| p.chars().count();
        if pieces.iter().map(len).sum::<usize>() <= cap {
            return pieces.concat();
        }
        let mut out = String::new();
        let mut used = 0;
        for p in &pieces {
            let n = len(p);
            if used + n > cap.saturating_sub(1) {
                break;
            }
            out.push_str(p);
            used += n;
        }
        out.truncate(out.trim_end().len());
        out.push('…');
        out
    }

    /// Hostile uploader text of many megabytes (a licence name, a GGUF architecture)
    /// costs no more than its first few hundred characters, and the result is the same
    /// as the rules give.
    #[test]
    fn uploader_text_stops_at_the_cap() {
        let huge = "a".repeat(16 << 20);
        let invisible = "\u{200B}".repeat(4 << 20);
        for (text, cap) in [(&huge, 300), (&invisible, 300), (&huge, 64)] {
            let started = std::time::Instant::now();
            let cut = uploader_text(text, cap);
            let took = started.elapsed();
            assert!(
                took < std::time::Duration::from_millis(200),
                "took {took:?} for {} bytes",
                text.len()
            );
            assert!(cut.chars().count() <= cap && cut.ends_with('…'));
        }

        // The same text as the rules, on edge cases and on many made-up strings.
        let alphabet = [
            'a', ' ', '\n', '\t', 'é', '\u{202E}', '\u{200B}', '…', '\u{7}', '中',
        ];
        let mut cases: Vec<String> = vec![
            String::new(),
            "   ".into(),
            "a".into(),
            " a ".into(),
            "\u{202E}".into(),
            format!("{}\u{202E}", "a".repeat(287)),
            format!("{}\u{202E}", "a".repeat(288)),
            format!("{} b", "a".repeat(298)),
            format!("{} b", "a".repeat(299)),
            format!("{}  \n b", "a".repeat(297)),
        ];
        let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
        for _ in 0..3000 {
            let mut s = String::new();
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let len = (seed >> 33) % 40;
            for _ in 0..len {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                s.push(alphabet[((seed >> 33) % alphabet.len() as u64) as usize]);
            }
            cases.push(s);
        }
        for text in &cases {
            for cap in [0, 1, 2, 3, 7, 8, 9, 10, 11, 12, 13, 20, 25, 300] {
                assert_eq!(
                    uploader_text(text, cap),
                    uploader_text_reference(text, cap),
                    "{text:?} at {cap}"
                );
            }
        }
    }

    #[test]
    fn licence_links() {
        assert_eq!(
            https_link(" https://example.com/licence ").as_deref(),
            Some("https://example.com/licence")
        );
        for bad in [
            "http://example.com/licence",
            "javascript:alert(1)",
            "https://user@example.com/x",
            "LICENSE",
            "",
        ] {
            assert_eq!(https_link(bad), None, "{bad}");
        }
        assert_eq!(
            https_link(&format!("https://example.com/{}", "a".repeat(600))),
            None
        );
        // Invisible characters in a link are percent-encoded, never kept as they are.
        let l = https_link("https://example.com/a\u{202E}b").unwrap();
        assert!(!l.contains('\u{202E}') && l.contains("%E2%80%AE"), "{l}");
    }

    #[test]
    fn page_urls() {
        let c = HfClient::new(HfConfig::default()).unwrap();
        assert_eq!(
            c.page_url("owner/name").as_deref(),
            Some("https://huggingface.co/owner/name")
        );
        assert_eq!(c.page_url("../etc"), None);
        assert_eq!(c.endpoint(), "https://huggingface.co/");
        let m = HfClient::new(HfConfig {
            endpoint: "https://mirror.example/hf".into(),
            ..HfConfig::default()
        })
        .unwrap();
        assert_eq!(
            m.page_url("owner/name").as_deref(),
            Some("https://mirror.example/hf/owner/name")
        );
    }

    /// A mirror below a path is asked there: its searches, listings, pages and files.
    #[tokio::test]
    async fn a_mirrors_own_path_is_kept() {
        for endpoint in [
            "https://proxy.example/api/huggingface",
            "https://proxy.example/api/huggingface/",
        ] {
            let m = HfClient::new(HfConfig {
                endpoint: endpoint.into(),
                ..HfConfig::default()
            })
            .unwrap();
            assert_eq!(
                m.url("/api/models").as_str(),
                "https://proxy.example/api/huggingface/api/models"
            );
            assert_eq!(
                m.page_url("owner/name").as_deref(),
                Some("https://proxy.example/api/huggingface/owner/name")
            );
        }
        // The Hub itself is at its host's root, whatever page of it was given.
        let hub = HfClient::new(HfConfig {
            endpoint: "https://huggingface.co/models".into(),
            ..HfConfig::default()
        })
        .unwrap();
        assert_eq!(
            hub.url("/api/models").as_str(),
            "https://huggingface.co/api/models"
        );

        let (url, mut seen) = answer_each(3, "200 OK", "", |line| {
            if line.starts_with("GET /hf/api/models?") {
                "[]".into()
            } else {
                FULL.to_string()
            }
        })
        .await;
        let mirror = HfClient::for_test(&format!("{url}/hf"));
        let next = format!("{url}/hf/api/models?cursor=x");
        assert!(mirror.search_next(&next).await.unwrap().items.is_empty());
        assert!(matches!(
            mirror
                .search_next(&format!("{url}/api/models?cursor=x"))
                .await,
            Err(HfError::InvalidName(_))
        ));
        mirror.repo("o/r", None).await.unwrap();
        mirror.resolve("o/r", "c0ffee", "a/b.gguf").await.unwrap();
        for start in [
            "GET /hf/api/models?cursor=x ",
            "GET /hf/api/models/o/r?",
            "HEAD /hf/o/r/resolve/c0ffee/a/b.gguf ",
        ] {
            let line = seen.recv().await.unwrap();
            assert!(line.starts_with(start), "{line}");
        }
    }

    /// Hugging Face answers a renamed repository's old id with a redirect to its new one: its
    /// listing and model card are read there, with what was asked for, and a search shows the
    /// new id. A redirect to another origin is never followed.
    #[tokio::test]
    async fn a_renamed_repository_is_read_at_its_new_address() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        let url = crate::sd::testing::serve(move |line, _| {
            log.lock().unwrap().push(line.clone());
            let path = line.split(' ').nth(1).unwrap();
            let redirect = |to: &str| {
                format!("HTTP/1.1 307 Temporary Redirect\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            };
            if path.starts_with("/api/models/old/name?") {
                return redirect("/api/models/new/name").into_bytes();
            }
            if path == "/old/name/raw/c0ffee/README.md" {
                return redirect("/new/name/raw/c0ffee/README.md").into_bytes();
            }
            if path.starts_with("/api/models/away/name?") {
                return redirect("http://localhost:1/api/models/new/name").into_bytes();
            }
            if path.starts_with("/api/models/round/name?") {
                return redirect("/api/models/round/name").into_bytes();
            }
            let body = if path.ends_with("README.md") {
                "The card".to_string()
            } else {
                serde_json::json!({
                    "id": "new/name",
                    "sha": "a".repeat(40),
                    "siblings": [{"rfilename": "m-Q8_0.gguf", "size": 100}],
                })
                .to_string()
            };
            format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        })
        .await;
        let client = HfClient::for_test(&url);

        let detail = client.repo("old/name", None).await.unwrap();
        assert_eq!(detail.id, "old/name", "the id asked for");
        assert_eq!(detail.files.len(), 1);
        {
            let lines = seen.lock().unwrap();
            assert_eq!(lines.len(), 2, "{lines:?}");
            assert!(
                lines[1].starts_with("GET /api/models/new/name?blobs=true&"),
                "{lines:?}"
            );
        }
        assert_eq!(
            client.model_card("old/name", "c0ffee").await.unwrap(),
            "The card"
        );
        let found = client
            .search_generators("old/name", GenSearchKind::Pictures)
            .await
            .unwrap();
        assert_eq!(found[0].id, "new/name");
        let found = client.search_voice("old/name").await.unwrap();
        assert_eq!(found[0].summary.id, "new/name");

        assert!(matches!(
            client.repo("away/name", None).await,
            Err(HfError::Http { status: 307, .. })
        ));
        seen.lock().unwrap().clear();
        assert!(matches!(
            client.repo("round/name", None).await,
            Err(HfError::Http { status: 310, .. })
        ));
        assert_eq!(seen.lock().unwrap().len(), MAX_REDIRECTS);
    }

    /// A one-request server: answers with `status`, `headers` and `body`, and sends the
    /// request line it saw.
    async fn answer_once(
        status: &'static str,
        headers: &'static str,
        body: String,
    ) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
        answer_each(1, status, headers, move |_| body.clone()).await
    }

    /// `repo` asks for the uploader's fields and reads them from the answer.
    #[tokio::test]
    async fn repo_asks_for_the_uploader_fields() {
        let (url, mut seen) = answer_once("200 OK", "", FULL.to_string()).await;
        let d = HfClient::for_test(&url)
            .repo("example-quants/Sample-7B-GGUF", None)
            .await
            .unwrap();
        assert_eq!(d.info.downloads, Some(123_456));
        let line = seen.recv().await.unwrap();
        assert!(
            line.starts_with("GET /api/models/example-quants/Sample-7B-GGUF?"),
            "{line}"
        );
        for e in REPO_EXPAND.iter().chain(&["gguf"]) {
            assert!(
                line.contains(&format!("expand%5B%5D={e}&"))
                    || line.contains(&format!("expand%5B%5D={e} ")),
                "{e}: {line}"
            );
        }
    }

    /// The answers the comparison turns into "Hugging Face is busy" and "needs a token".
    #[tokio::test]
    async fn rate_limit_and_gated_answers() {
        let (url, _) = answer_once(
            "429 Too Many Requests",
            "ratelimit: \"api\";r=0;t=42\r\n",
            "{}".into(),
        )
        .await;
        let e = HfClient::for_test(&url)
            .repo("a/b", None)
            .await
            .unwrap_err();
        assert!(matches!(e, HfError::RateLimited(42)), "{e:?}");

        let (url, _) = answer_once(
            "401 Unauthorized",
            "x-error-code: GatedRepo\r\n",
            "{}".into(),
        )
        .await;
        let e = HfClient::for_test(&url)
            .fetch_head("a/b", "main", "m.gguf", 1024)
            .await
            .unwrap_err();
        assert!(matches!(e, HfError::NeedsToken), "{e:?}");

        // Nothing listening: offline.
        let e = HfClient::for_test("http://127.0.0.1:9")
            .repo("a/b", None)
            .await
            .unwrap_err();
        assert!(matches!(e, HfError::Network(_)), "{e:?}");
    }

    // ---- 0.1.0 Studio: searching for picture and video models ----------------------------

    /// Recorded on 2026-11-18 with the three queries `search_generators` sends (limit 30,
    /// most downloads first): text-to-image for "klein", image-to-video for "wan2.2 5b",
    /// and no pipeline tag for "5b". Unrelated items were removed from the recorded
    /// untagged answer (one chat repository no assertion uses), so it holds 29 items.
    const GEN_TEXT_TO_IMAGE: &str =
        include_str!("../tests/fixtures/hf/gen-search-text-to-image.json");
    const GEN_IMAGE_TO_VIDEO: &str =
        include_str!("../tests/fixtures/hf/gen-search-image-to-video.json");
    const GEN_UNTAGGED: &str = include_str!("../tests/fixtures/hf/gen-search-untagged.json");

    fn items(json: &str) -> Vec<RepoSummary> {
        let v: serde_json::Value = serde_json::from_str(json).unwrap();
        parse_search_items(v.as_array().unwrap())
    }

    #[test]
    fn generator_search_includes_repos_not_for_all_audiences() {
        let mut v: serde_json::Value = serde_json::from_str(GEN_TEXT_TO_IMAGE).unwrap();
        v[3]["tags"]
            .as_array_mut()
            .unwrap()
            .push("Not-For-All-Audiences".into());
        let items = parse_search_items(v.as_array().unwrap());
        assert_eq!(items.len(), 30);
        // Read from the raw tags.
        assert_eq!(
            items
                .iter()
                .filter(|i| i.not_for_all_audiences)
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
            [v[3]["id"].as_str().unwrap()]
        );
        let merged = rank_generator_searches(vec![items], vec![], GenSearchKind::Pictures, "");
        assert_eq!(merged.len(), 30);
        assert!(merged.iter().any(|i| i.id == v[3]["id"].as_str().unwrap()));
    }

    fn query(url: &Url) -> Vec<(String, String)> {
        url.query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    #[test]
    fn generator_search_asks_three_ways() {
        let c = HfClient::new(HfConfig::default()).unwrap();
        let tags = |kind| {
            c.generator_search_urls(" wan2.2 5b ", kind)
                .iter()
                .map(|u| {
                    let q = query(u);
                    assert_eq!(u.path(), "/api/models");
                    let filters: Vec<&str> = q
                        .iter()
                        .filter(|(k, _)| k == "filter")
                        .map(|(_, v)| v.as_str())
                        .collect();
                    // Every query finds safetensors repos too, the untagged one included.
                    assert!(filters.is_empty(), "{u}");
                    for (k, v) in [
                        ("search", "wan2.2 5b"),
                        ("sort", "downloads"),
                        ("limit", "30"),
                    ] {
                        assert!(q.contains(&(k.into(), v.into())), "{k}={v}: {u}");
                    }
                    let expand: Vec<&str> = q
                        .iter()
                        .filter(|(k, _)| k == "expand[]")
                        .map(|(_, v)| v.as_str())
                        .collect();
                    assert_eq!(expand, SEARCH_EXPAND, "{u}");
                    let tags: Vec<String> = q
                        .iter()
                        .filter(|(k, _)| k == "pipeline_tag")
                        .map(|(_, v)| v.clone())
                        .collect();
                    assert!(tags.len() <= 1, "{u}");
                    tags.into_iter().next()
                })
                .collect::<Vec<_>>()
        };
        let named = |list: &[Option<&str>]| -> Vec<Option<String>> {
            list.iter().map(|t| t.map(str::to_string)).collect()
        };
        assert_eq!(
            tags(GenSearchKind::Video),
            named(&[Some("text-to-video"), Some("image-to-video"), None])
        );
        assert_eq!(
            tags(GenSearchKind::Pictures),
            named(&[Some("text-to-image"), Some("image-to-image"), None])
        );
    }

    #[test]
    fn video_search_finds_turbo_and_untagged_repos() {
        let m = rank_generator_searches(
            vec![items(GEN_IMAGE_TO_VIDEO)],
            items(GEN_UNTAGGED),
            GenSearchKind::Video,
            "5b",
        );
        // Other distillations remain visible for standalone download.
        assert!(m.iter().any(|i| i.id.to_lowercase().contains("turbo")));
        assert!(
            m.iter()
                .any(|i| i.id == "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF")
        );
        // Untagged results include the full Wan family, and exclude unrelated chat models.
        assert!(items(GEN_UNTAGGED).iter().any(|i| i.id.contains("Qwen3")));
        assert!(m.iter().all(|i| !i.id.contains("Qwen3")));
        assert!(m.iter().any(|i| i.id == "QuantStack/Wan2.2-TI2V-5B-GGUF"));
        // Known GGUF families appear before download-only results.
        let ids: BTreeSet<&str> = m.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.len(), m.len());
        assert_eq!(m[0].id, "QuantStack/Wan2.2-TI2V-5B-GGUF");
        // 0.2.0 runs any Wan 2.2 5B, so an untagged Turbo distillation is kept too.
        assert!(
            m.iter()
                .any(|i| i.id == "jc-builds/Wan2.2-TI2V-5B-Turbo-iOS")
        );
        assert_eq!(m.len(), items(GEN_IMAGE_TO_VIDEO).len() + 7);
        // A picture search keeps none of the video names.
        let p = rank_generator_searches(vec![], items(GEN_UNTAGGED), GenSearchKind::Pictures, "");
        assert!(p.is_empty(), "{p:?}");
    }

    #[test]
    fn exact_search_includes_an_untagged_repository_of_any_format() {
        let query = "some-owner/Weights";
        let c = HfClient::new(HfConfig::default()).unwrap();
        let urls = c.generator_search_urls(query, GenSearchKind::Pictures);
        assert!(urls[2].query_pairs().all(|(k, _)| k != "filter"));
        let mut list = items(GEN_UNTAGGED);
        list[0].id = query.to_string();
        let found = rank_generator_searches(vec![], list, GenSearchKind::Pictures, query);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, query);
    }

    /// A server answering `n` requests, each with `status`, `headers` and the body `respond`
    /// gives for its request line, and sending the request lines it saw.
    async fn answer_each(
        n: usize,
        status: &'static str,
        headers: &'static str,
        respond: impl Fn(&str) -> String + Send + Sync + 'static,
    ) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let respond = std::sync::Arc::new(respond);
        tokio::spawn(async move {
            for _ in 0..n {
                let (sock, _) = listener.accept().await.unwrap();
                let tx = tx.clone();
                let respond = respond.clone();
                tokio::spawn(async move {
                    let (r, mut w) = sock.into_split();
                    let mut r = BufReader::new(r);
                    let mut line = String::new();
                    r.read_line(&mut line).await.unwrap();
                    loop {
                        let mut h = String::new();
                        if r.read_line(&mut h).await.unwrap() == 0 || h == "\r\n" {
                            break;
                        }
                    }
                    let body = respond(&line);
                    let _ = tx.send(line);
                    let resp = format!(
                        "HTTP/1.1 {status}\r\n{headers}content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    w.write_all(resp.as_bytes()).await.unwrap();
                    let _ = w.shutdown().await;
                });
            }
        });
        (format!("http://{addr}"), rx)
    }

    /// `search_generators` sends the three queries and gives one list.
    #[tokio::test]
    async fn generator_search_sends_three_queries_and_merges_them() {
        let (url, mut seen) = answer_each(3, "200 OK", "", |line| {
            if line.contains("pipeline_tag=image-to-video") {
                GEN_IMAGE_TO_VIDEO.to_string()
            } else if line.contains("pipeline_tag=") {
                "[]".to_string()
            } else {
                GEN_UNTAGGED.to_string()
            }
        })
        .await;
        let found = HfClient::for_test(&url)
            .search_generators("5b", GenSearchKind::Video)
            .await
            .unwrap();
        let mut lines = Vec::new();
        for _ in 0..3 {
            lines.push(seen.recv().await.unwrap());
        }
        assert!(lines.iter().all(|l| l.starts_with("GET /api/models?")));
        assert_eq!(
            lines.iter().filter(|l| l.contains("pipeline_tag=")).count(),
            2
        );
        assert!(
            found
                .iter()
                .any(|i| i.id == "Green-Sky/FastWan2.2-TI2V-5B-FullAttn-GGUF")
        );
        assert_eq!(found.len(), items(GEN_IMAGE_TO_VIDEO).len() + 7);
    }

    /// One search answer item as Hugging Face sends it for `expand[]=gguf` (real keys; the
    /// chat template's text is shortened).
    fn listed(id: &str, gguf: Option<serde_json::Value>) -> serde_json::Value {
        let mut m = serde_json::json!({
            "_id": "6b03c90407272a8488d9d0b0",
            "id": id,
            "downloads": 39177,
            "likes": 44,
            "gated": false,
            "tags": ["gguf", "conversational", "license:apache-2.0"],
            "lastModified": "2026-11-24T02:39:11.000Z",
            "pipeline_tag": "image-text-to-text",
        });
        if let Some(g) = gguf {
            m["gguf"] = g;
        }
        m
    }

    fn kind(name: &str) -> serde_json::Value {
        serde_json::json!({
            "total": 26070385152u64,
            "architecture": name,
            "context_length": 1048576,
            "chat_template": "{% for m in messages %}...{% endfor %}",
            "eos_token": "<|end|>",
        })
    }

    fn hint(id: &str, gguf: Option<serde_json::Value>) -> Option<String> {
        parse_search_items(&[listed(id, gguf)])
            .remove(0)
            .unknown_architecture
    }

    fn parameters_of(gguf: Option<serde_json::Value>) -> Option<u64> {
        parse_search_items(&[listed("o/m", gguf)])
            .remove(0)
            .parameters
    }

    #[test]
    fn a_listing_names_the_parameter_count() {
        assert_eq!(parameters_of(Some(kind("qwen3"))), Some(26_070_385_152));
    }

    #[test]
    fn an_item_with_no_gguf_block_has_no_parameter_count() {
        assert_eq!(parameters_of(None), None);
    }

    #[test]
    fn a_zero_total_is_no_count() {
        assert_eq!(
            parameters_of(Some(
                serde_json::json!({"total": 0, "architecture": "qwen3"})
            )),
            None
        );
    }

    /// The owner's photo: the search card said nothing, so the person opened the page to find
    /// out the model could not open. The listing already says the kind, for 0.8 MB a page.
    #[test]
    fn a_card_carries_the_kind_the_engine_does_not_know() {
        // Newer than the pinned build (the list is of v1.1.0's names).
        assert_eq!(
            hint("a/new-GGUF", Some(kind("futurearch"))).as_deref(),
            Some("futurearch")
        );
        // Known: no hint. Not listed, or nothing named: no hint.
        assert_eq!(hint("a/ok-GGUF", Some(kind("qwen3"))), None);
        assert_eq!(hint("a/ok-GGUF", Some(kind("inkling2_loop"))), None);
        assert_eq!(hint("a/none-GGUF", None), None);
        assert_eq!(hint("a/blank-GGUF", Some(kind("  "))), None);
        assert_eq!(hint("a/unnamed-GGUF", Some(kind("unknown"))), None);
        assert_eq!(
            hint("a/no-key-GGUF", Some(serde_json::json!({"total": 1}))),
            None
        );
    }

    /// A picture or video model is not "not yet": no newer version will chat with it, and
    /// Studio has its own words for it.
    #[test]
    fn a_picture_model_gets_no_hint() {
        assert_eq!(hint("a/flux-GGUF", Some(kind("flux"))), None);
        assert_eq!(hint("a/wan-GGUF", Some(kind("wan"))), None);
    }

    /// The same for a speech or sound model of another engine (whisper.cpp's, parakeet's), and
    /// for any kind the engine does not know that its author tags as a picture, video or speech
    /// model: of the 48 repositories a default search would have red-boxed after the v1.1.0
    /// bump, 14 were speech models, and "may not know this kind of model" hinted at an update
    /// that never comes. A chat task, or none, keeps the hint.
    #[test]
    fn a_speech_model_or_one_tagged_so_gets_no_hint() {
        assert_eq!(hint("a/whisper-GGUF", Some(kind("whisper"))), None);
        assert_eq!(hint("a/audio-GGUF", Some(kind("audiocpp"))), None);
        let tagged = |kind_name: &str, task: &str| {
            let mut item = listed("a/x-GGUF", Some(kind(kind_name)));
            item["pipeline_tag"] = serde_json::json!(task);
            parse_search_items(&[item]).remove(0).unknown_architecture
        };
        assert_eq!(tagged("futurearch", "text-to-speech"), None);
        assert_eq!(tagged("futurearch", "automatic-speech-recognition"), None);
        assert_eq!(tagged("futurearch", "text-to-image"), None);
        assert_eq!(tagged("futurearch", "image-to-video"), None);
        assert_eq!(
            tagged("futurearch", "text-generation").as_deref(),
            Some("futurearch")
        );
        assert_eq!(
            tagged("futurearch", "image-text-to-text").as_deref(),
            Some("futurearch")
        );
    }

    /// The name is the uploader's text and a card shows it: control characters go and a long
    /// one is cut, whatever Hugging Face sends.
    #[test]
    fn the_kind_on_a_card_is_short_and_without_control_characters() {
        let long = "x".repeat(500);
        assert_eq!(
            hint("a/long-GGUF", Some(kind(&long))).unwrap(),
            "x".repeat(64)
        );
        assert_eq!(
            hint("a/ctl-GGUF", Some(kind("fu\u{0}\n\u{7}ture"))).as_deref(),
            Some("future")
        );
    }

    #[test]
    fn the_hint_reaches_the_window_under_its_own_name() {
        let items = parse_search_items(&[listed("a/new-GGUF", Some(kind("futurearch")))]);
        let json = serde_json::to_value(&items[0]).unwrap();
        assert_eq!(json["unknownArchitecture"], "futurearch");
        let items = parse_search_items(&[listed("a/ok-GGUF", None)]);
        assert!(serde_json::to_value(&items[0]).unwrap()["unknownArchitecture"].is_null());
    }

    fn expanded(url: &Url) -> Vec<String> {
        url.query_pairs()
            .filter(|(k, _)| k == "expand[]")
            .map(|(_, v)| v.into_owned())
            .collect()
    }

    /// Only the chat search asks for the kind: the answer carries each repository's chat
    /// template with it, and a picture or video search has no use for any of it.
    #[test]
    fn only_the_chat_search_asks_for_the_kind() {
        let c = client();
        let chat = c.chat_search_url(&SearchQuery {
            text: "inkling".into(),
            sort: Sort::Downloads,
            all_gguf: false,
        });
        let mut want: Vec<String> = SEARCH_EXPAND.iter().map(|e| e.to_string()).collect();
        want.push("gguf".into());
        assert_eq!(expanded(&chat), want);
        assert_eq!(chat.path(), "/api/models");
        let q = query(&chat);
        for (k, v) in [
            ("filter", "gguf"),
            ("filter", "conversational"),
            ("search", "inkling"),
            ("sort", "downloads"),
            ("limit", "50"),
        ] {
            assert!(q.contains(&(k.into(), v.into())), "{k}={v}: {chat}");
        }
        let all = c.chat_search_url(&SearchQuery {
            text: String::new(),
            sort: Sort::Likes,
            all_gguf: true,
        });
        assert!(!query(&all).contains(&("filter".into(), "conversational".into())));
        for kind in [
            GenSearchKind::Pictures,
            GenSearchKind::Video,
            GenSearchKind::Loras,
        ] {
            for u in c.generator_search_urls("wan", kind) {
                assert!(!expanded(&u).iter().any(|e| e == "gguf"), "{u}");
            }
        }
    }

    fn client() -> HfClient {
        HfClient::new(HfConfig::default()).unwrap()
    }

    fn summary(id: &str, pipeline_tag: Option<&str>) -> RepoSummary {
        RepoSummary {
            id: id.into(),
            downloads: 0,
            likes: 0,
            gated: Gated::No,
            license: None,
            last_modified: None,
            pipeline_tag: pipeline_tag.map(str::to_string),
            not_for_all_audiences: false,
            unknown_architecture: None,
            parameters: None,
        }
    }

    #[test]
    fn the_lora_search_asks_for_lora_repositories() {
        let urls = client().generator_search_urls("style", GenSearchKind::Loras);
        assert!(
            urls.iter()
                .all(|u| u.query().unwrap().contains("filter=lora"))
        );
        let tags: Vec<Option<String>> = urls
            .iter()
            .map(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "pipeline_tag")
                    .map(|(_, v)| v.into_owned())
            })
            .collect();
        assert_eq!(
            tags,
            [
                Some("text-to-image".to_string()),
                Some("image-to-video".to_string()),
                None
            ]
        );
        assert!(urls.iter().all(|u| {
            let q = query(u);
            q.contains(&("search".into(), "style".into()))
                && q.contains(&("sort".into(), "downloads".into()))
                && q.contains(&("limit".into(), "30".into()))
        }));
    }

    #[test]
    fn the_untagged_query_finds_safetensors_repos_and_drops_unknown_names() {
        let [_, _, untagged] = client().generator_search_urls("sdxl", GenSearchKind::Pictures);
        // Every search asks for `expand[]=pipeline_tag`, so the tag is looked for as a key.
        assert!(
            !untagged.query().unwrap().contains("filter=gguf")
                && !untagged.query_pairs().any(|(k, _)| k == "pipeline_tag")
        );
        let ranked = rank_generator_searches(
            vec![vec![], vec![]],
            vec![
                summary("o/my-sdxl-merge", None),
                summary("Qwen/Qwen3-8B", None),
            ],
            GenSearchKind::Pictures,
            "",
        );
        assert_eq!(
            ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["o/my-sdxl-merge"]
        );
    }

    /// A "longcat" or "xl" search's untagged query also finds text models whose names hold
    /// a version word: they are dropped, and the picture model is kept.
    #[test]
    fn text_models_named_like_picture_models_are_dropped() {
        let ranked = rank_generator_searches(
            vec![vec![], vec![]],
            vec![
                summary(
                    "meituan-longcat/LongCat-Flash-Chat",
                    Some("text-generation"),
                ),
                summary("meituan-longcat/LongCat-2.5", Some("image-text-to-text")),
                summary("google/flan-t5-xl", None),
                summary("Rostlab/prot_t5_xl_half_uniref50-enc", None),
                summary("meituan-longcat/LongCat-Image", Some("text-to-image")),
                summary("nerijs/pixel-art-xl-lora", None),
            ],
            GenSearchKind::Pictures,
            "",
        );
        assert_eq!(
            ranked.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            ["meituan-longcat/LongCat-Image", "nerijs/pixel-art-xl-lora"]
        );
    }

    #[test]
    fn hits_are_ranked_by_what_their_names_say() {
        let mut hits = vec![
            summary("a/flux-killer-pickle", Some("text-to-image")),
            summary("b/Lumina-Image-2.0", Some("text-to-image")),
            summary("c/my-sdxl-lora", Some("text-to-image")),
            summary("d/FLUX.1-dev", Some("text-to-image")),
        ];
        for (i, h) in hits.iter_mut().enumerate() {
            h.downloads = 10 * (i as u64 + 1);
        }
        let order = |kind| {
            rank_generator_searches(vec![hits.clone()], vec![], kind, "")
                .into_iter()
                .map(|r| r.id)
                .collect::<Vec<_>>()
        };
        // A model that works, a LoRA, a name that says nothing, a model Studio can't run.
        assert_eq!(
            order(GenSearchKind::Pictures),
            [
                "d/FLUX.1-dev",
                "c/my-sdxl-lora",
                "a/flux-killer-pickle",
                "b/Lumina-Image-2.0"
            ]
        );
        // The LoRA search puts LoRAs first.
        assert_eq!(order(GenSearchKind::Loras)[0], "c/my-sdxl-lora");
        // An untagged picture model is no video search's, nor a video model a picture one's.
        let untagged = vec![
            summary("o/my-sdxl-merge", None),
            summary("o/Wan2.1-T2V-14B-merge", None),
            summary("o/some-style-lora", None),
        ];
        let kept = |kind| {
            rank_generator_searches(vec![], untagged.clone(), kind, "")
                .into_iter()
                .map(|r| r.id)
                .collect::<BTreeSet<_>>()
        };
        assert_eq!(
            kept(GenSearchKind::Pictures),
            BTreeSet::from([
                "o/my-sdxl-merge".to_string(),
                "o/some-style-lora".to_string()
            ])
        );
        assert_eq!(
            kept(GenSearchKind::Video),
            BTreeSet::from([
                "o/Wan2.1-T2V-14B-merge".to_string(),
                "o/some-style-lora".to_string()
            ])
        );
        assert_eq!(kept(GenSearchKind::Loras).len(), 3);
    }

    #[test]
    fn a_listing_says_when_it_is_not_for_all_audiences() {
        let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
        assert!(
            !parse_repo_detail("a/b", &v, &official())
                .unwrap()
                .not_for_all_audiences
        );
        v["tags"]
            .as_array_mut()
            .unwrap()
            .push("not-for-all-audiences".into());
        assert!(
            parse_repo_detail("a/b", &v, &official())
                .unwrap()
                .not_for_all_audiences
        );
    }

    // ---- 0.3.0 Voice: searching for voice models ------------------------------------------

    /// A search item as Hugging Face sends it with `expand[]=siblings` and `expand[]=sha`:
    /// file names only, no sizes.
    fn voice_item(
        id: &str,
        tag: Option<&str>,
        downloads: u64,
        files: &[&str],
    ) -> serde_json::Value {
        serde_json::json!({
            "_id": "x",
            "id": id,
            "gated": false,
            "lastModified": "2026-11-20T10:00:00.000Z",
            "likes": 3,
            "downloads": downloads,
            "sha": format!("{:0>40}", downloads),
            "pipeline_tag": tag,
            "tags": ["gguf", "license:apache-2.0"],
            "siblings": files.iter().map(|f| serde_json::json!({"rfilename": f})).collect::<Vec<_>>(),
        })
    }

    /// With no text, the voice search asks both speech tags for GGUF repositories, with
    /// their files and commit, and gives one list without the same repository twice, most
    /// downloads first.
    #[tokio::test]
    async fn voice_search_asks_both_speech_tags_and_merges_them() {
        let (url, mut seen) = answer_each(2, "200 OK", "", |line| {
            let kokoro = voice_item(
                "ggml-org/Kokoro-82M-GGUF",
                Some("text-to-speech"),
                500,
                &[
                    "README.md",
                    "Kokoro-82M-F32.gguf",
                    "mmproj-Kokoro-82M-F16.gguf",
                ],
            );
            if line.contains("pipeline_tag=text-to-speech") {
                serde_json::json!([
                    voice_item(
                        "a/Small-TTS-GGUF",
                        Some("text-to-speech"),
                        20,
                        &["small-Q8_0.gguf"]
                    ),
                    kokoro,
                ])
                .to_string()
            } else {
                serde_json::json!([
                    kokoro,
                    voice_item(
                        "b/Songs-GGUF",
                        Some("text-to-audio"),
                        900,
                        &["songs.gguf", "mmproj-songs.gguf"]
                    ),
                ])
                .to_string()
            }
        })
        .await;
        let found = HfClient::for_test(&url).search_voice("  ").await.unwrap();
        let mut lines = vec![seen.recv().await.unwrap(), seen.recv().await.unwrap()];
        lines.sort();
        assert!(
            lines[0].contains("pipeline_tag=text-to-audio"),
            "{}",
            lines[0]
        );
        assert!(
            lines[1].contains("pipeline_tag=text-to-speech"),
            "{}",
            lines[1]
        );
        for line in &lines {
            assert!(line.starts_with("GET /api/models?"), "{line}");
            assert!(line.contains("filter=gguf"), "{line}");
            assert!(line.contains("expand%5B%5D=siblings"), "{line}");
            assert!(line.contains("expand%5B%5D=sha"), "{line}");
            assert!(line.contains("limit=30"), "{line}");
            assert!(!line.contains("search="), "{line}");
        }
        let ids: Vec<&str> = found.iter().map(|h| h.summary.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "b/Songs-GGUF",
                "ggml-org/Kokoro-82M-GGUF",
                "a/Small-TTS-GGUF"
            ]
        );
        let kokoro = &found[1];
        assert_eq!(
            kokoro.commit.as_deref(),
            Some(format!("{:0>40}", 500).as_str())
        );
        // Only the GGUF files, with no size or checksum (the search does not give them).
        let files: Vec<&str> = kokoro.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["Kokoro-82M-F32.gguf", "mmproj-Kokoro-82M-F16.gguf"]);
        assert!(
            kokoro
                .files
                .iter()
                .all(|f| f.size == 0 && f.sha256.is_none())
        );
        assert_eq!(kokoro.summary.license.as_deref(), Some("apache-2.0"));
    }

    /// Typed text also searches GGUF repositories without a tag; of those it keeps the ones
    /// that name no other task and have a speech part to read, not a chat model's.
    #[tokio::test]
    async fn voice_search_with_text_also_asks_without_a_tag() {
        let (url, mut seen) = answer_each(3, "200 OK", "", |line| {
            if line.contains("pipeline_tag=") {
                "[]".to_string()
            } else {
                serde_json::json!([
                    voice_item(
                        "c/Chat-Vision-GGUF",
                        Some("image-text-to-text"),
                        9000,
                        &["chat-Q4_K_M.gguf", "mmproj-F16.gguf"]
                    ),
                    voice_item("d/Chat-GGUF", None, 8000, &["chat-Q4_K_M.gguf"]),
                    voice_item(
                        "e/Untagged-TTS-GGUF",
                        None,
                        10,
                        &["tts-Q8_0.gguf", "mmproj-tts-F16.gguf"]
                    ),
                ])
                .to_string()
            }
        })
        .await;
        let found = HfClient::for_test(&url).search_voice("tts").await.unwrap();
        let mut lines = Vec::new();
        for _ in 0..3 {
            lines.push(seen.recv().await.unwrap());
        }
        assert!(
            lines
                .iter()
                .all(|l| l.contains("search=tts") && l.contains("filter=gguf"))
        );
        assert_eq!(
            lines
                .iter()
                .filter(|l| !l.contains("pipeline_tag="))
                .count(),
            1
        );
        let ids: Vec<&str> = found.iter().map(|h| h.summary.id.as_str()).collect();
        assert_eq!(ids, ["e/Untagged-TTS-GGUF"]);
    }

    /// 0.3.0 (Task VB): typed text over 200 characters is cut to its first 200 (characters,
    /// not bytes) before anything is asked: no request carries more.
    #[tokio::test]
    async fn voice_search_cuts_text_over_two_hundred_characters_before_it_asks() {
        let (url, mut seen) = answer_each(3, "200 OK", "", |_| "[]".to_string()).await;
        let typed = format!("  {}{}  ", "é".repeat(150), "b".repeat(150));
        HfClient::for_test(&url).search_voice(&typed).await.unwrap();
        let searched = format!("search={}{}&", "%C3%A9".repeat(150), "b".repeat(50));
        for _ in 0..3 {
            let line = seen.recv().await.unwrap();
            assert!(line.contains(&searched), "{line}");
        }
    }

    /// The search gives at most 30 results, however many the two tags answer.
    #[tokio::test]
    async fn voice_search_gives_at_most_thirty() {
        let (url, _seen) = answer_each(2, "200 OK", "", |line| {
            let tag = if line.contains("text-to-speech") {
                "tts"
            } else {
                "tta"
            };
            let items: Vec<_> = (0..25)
                .map(|i| {
                    voice_item(
                        &format!("o/{tag}-{i}"),
                        Some("text-to-speech"),
                        i,
                        &["m.gguf"],
                    )
                })
                .collect();
            serde_json::Value::Array(items).to_string()
        })
        .await;
        let found = HfClient::for_test(&url).search_voice("").await.unwrap();
        assert_eq!(found.len(), VOICE_SEARCH_MOST);
        assert_eq!(VOICE_SEARCH_MOST, 30);
        assert!(
            found
                .windows(2)
                .all(|w| w[0].summary.downloads >= w[1].summary.downloads)
        );
    }

    /// A full repository id is answered by its listing alone, with each file's size and
    /// checksum, even when it carries no speech tag.
    #[tokio::test]
    async fn voice_search_for_a_repository_id_reads_its_listing() {
        let (url, mut seen) = answer_each(1, "200 OK", "", |_| {
            serde_json::json!({
                "id": "someone/My-Voice-GGUF",
                "sha": "a".repeat(40),
                "gated": "auto",
                "downloads": 7,
                "likes": 1,
                "tags": ["gguf"],
                "siblings": [
                    {"rfilename": "voice-Q8_0.gguf", "size": 100, "lfs": {"size": 100, "sha256": "b".repeat(64)}},
                    {"rfilename": "mmproj-voice-F16.gguf", "lfs": {"size": 40, "sha256": "c".repeat(64)}},
                    {"rfilename": "README.md", "size": 5},
                ],
            })
            .to_string()
        })
        .await;
        let found = HfClient::for_test(&url)
            .search_voice(" someone/My-Voice-GGUF ")
            .await
            .unwrap();
        let line = seen.recv().await.unwrap();
        assert!(
            line.starts_with("GET /api/models/someone/My-Voice-GGUF?"),
            "{line}"
        );
        assert_eq!(found.len(), 1);
        let hit = &found[0];
        assert_eq!(hit.summary.id, "someone/My-Voice-GGUF");
        assert_eq!(hit.summary.gated, Gated::Auto);
        assert_eq!(hit.commit.as_deref(), Some("a".repeat(40).as_str()));
        let files: Vec<(&str, u64)> = hit
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.size))
            .collect();
        assert_eq!(
            files,
            [("voice-Q8_0.gguf", 100), ("mmproj-voice-F16.gguf", 40)]
        );
    }

    /// A repository id that is not there falls back to the searches.
    #[tokio::test]
    async fn voice_search_for_a_missing_repository_id_searches() {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        let url = crate::sd::testing::serve(move |line, _| {
            log.lock().unwrap().push(line.clone());
            let (status, extra, body) = if line.starts_with("GET /api/models/") {
                ("404 Not Found", "x-error-code: RepoNotFound\r\n", "{}".to_string())
            } else {
                ("200 OK", "", serde_json::json!([voice_item("o/missing-TTS", Some("text-to-speech"), 1, &["a.gguf"])]).to_string())
            };
            format!(
                "HTTP/1.1 {status}\r\n{extra}content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        })
        .await;
        let found = HfClient::for_test(&url)
            .search_voice("o/missing")
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].summary.id, "o/missing-TTS");
        let lines = seen.lock().unwrap().clone();
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(
            lines[0].starts_with("GET /api/models/o/missing?"),
            "{lines:?}"
        );
    }

    #[test]
    fn hub_clients_carry_the_configured_reason() {
        let default_client = HfClient::new(HfConfig::default()).unwrap();
        assert_eq!(
            default_client.reason(),
            Some(net::Reason::ModelSearchAndDownload)
        );
        assert_eq!(
            default_client.download.reason(),
            Some(net::Reason::ModelSearchAndDownload)
        );
        let studio = HfClient::new(HfConfig {
            reason: net::Reason::StudioOnThisComputer,
            ..HfConfig::default()
        })
        .unwrap();
        assert_eq!(studio.reason(), Some(net::Reason::StudioOnThisComputer));
        assert_eq!(
            studio.download.reason(),
            Some(net::Reason::StudioOnThisComputer)
        );
        let test_client = HfClient::for_test("http://127.0.0.1:1");
        assert_eq!(test_client.reason(), None);
        assert_eq!(test_client.download.reason(), None);
    }
}
