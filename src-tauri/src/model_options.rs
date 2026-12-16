//! The chat's model list, "On this computer" (0.0.6 item 8): every installed model (the
//! same rows as Models → Installed) and every file used recently, each file once.
//!
//! Before 0.0.6 the list held only the files used recently (`recentLocalModels`), so a
//! finished download appeared only after it had been loaded once. Now the files used
//! recently come first, newest first, then the other installed models by name; a file that
//! is no longer there is left out. One file reached by two spellings of its path (a link,
//! `..`, or letters in another case on Windows and macOS) is one entry, keyed by its
//! canonical path, and listed under the spelling Models → Installed uses, so what the list
//! loads is the file Installed knows (its picture reader, its row); only the chat that asks
//! sees its own model file the way its reference names it (a link, a mapped drive), so
//! picking it there leaves that reference as it is. Two different files with the same name
//! each carry the end of their folder (`hint`), so the list can tell them apart.
//!
//! Only the app's own model table and its own setting are read; nothing a model or a tool
//! writes reaches this list, and it is reachable only through the main window's command.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;

use crate::dto::ModelOptionDto;
use crate::settings::RECENT_LOCAL_MODELS;

/// How many recently used files are remembered.
pub const RECENT_LIMIT: usize = 20;

/// How a system compares paths. Tests name the rule, so they never depend on the build
/// machine's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathRule {
    /// Linux and the rest: the case of a letter matters, `/` separates.
    Unix,
    /// macOS: the default file system ignores case; `/` separates.
    Mac,
    /// Windows: case is ignored, and `\` and `/` both separate.
    Windows,
}

impl PathRule {
    /// The rule of the system this build runs on.
    pub const fn this_system() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Unix
        }
    }

    fn is_separator(self, c: char) -> bool {
        c == '/' || (self == Self::Windows && c == '\\')
    }

    fn separator(self) -> &'static str {
        if self == Self::Windows { "\\" } else { "/" }
    }

    /// What two spellings of one file share, given each one's canonical path: the path
    /// itself, with letters compared without case on Windows and macOS (and either slash on
    /// Windows). A case-sensitive volume on a Mac is not told apart (two files whose names
    /// differ only in case would show as one there).
    pub fn key(self, canonical: &str) -> String {
        match self {
            Self::Unix => canonical.to_owned(),
            Self::Mac => fold_case(canonical),
            Self::Windows => fold_case(&canonical.replace('/', "\\")),
        }
    }

    /// The file name: the part after the last separator.
    fn file_name(self, path: &str) -> &str {
        path.rsplit(|c| self.is_separator(c))
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(path)
    }

    /// The names of the folders the file is in, outermost first.
    fn folders(self, path: &str) -> Vec<&str> {
        let mut parts: Vec<&str> = path
            .split(|c| self.is_separator(c))
            .filter(|p| !p.is_empty())
            .collect();
        parts.pop();
        parts
    }
}

/// Letters in one case, one for one (as Windows' own table does: "ß" stays "ß"), so a
/// path never changes length or folds into another letter's spelling.
fn fold_case(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        })
        .collect()
}

/// One entry of the chat's model list: the option, and for a local file whose name another
/// file in the list shares, the end of its folder ("Downloads\models"), shown in small text.
/// `recent` marks a local file used recently (sent only when true), so a view that offers
/// "where you left off" can leave out installed models that were never used.
#[derive(Debug, Clone, Serialize)]
pub struct ModelOptionEntry {
    #[serde(flatten)]
    pub option: ModelOptionDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recent: bool,
    /// An installed file whose kind this version's runner cannot open (sent only when true):
    /// the picker dims it, as Models → Installed switches Use off, instead of letting a pick
    /// stop the working model and fail.
    #[serde(rename = "cantOpen", skip_serializing_if = "std::ops::Not::not")]
    pub cant_open: bool,
    /// 0.3.0 (F7): with `cant_open`, why no update would change it (a speech or picture model,
    /// a file in an early layout), so the chat header can say what the model's page says.
    /// Left out for a kind the runner has not learned yet.
    #[serde(rename = "cantOpenWhy", skip_serializing_if = "Option::is_none")]
    pub cant_open_why: Option<models::arch::Why>,
    /// 0.4.0: the catalog's name for a file that is exactly a catalog model (sent only then),
    /// for the header, the sidebar and a reply's byline. `label` stays the file name.
    #[serde(rename = "friendlyName", skip_serializing_if = "Option::is_none")]
    pub friendly_name: Option<String>,
    /// 0.6.0 (B11): file size in bytes from the installed model row, shown on the menu's second line.
    #[serde(rename = "sizeBytes", skip_serializing_if = "Option::is_none")]
    pub size_bytes: Option<u64>,
    /// 0.6.0 (B11): quantisation name from `gguf_summary["quantization"]`, made visible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quant: Option<String>,
    /// 0.6.0 (B11): for an endpoint's model: "thisComputer", "localNetwork" or "internet".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<&'static str>,
    /// 0.6.0 (D5.2a): measured reply and prompt speeds per engine on this computer.
    #[serde(rename = "measuredSpeed", skip_serializing_if = "Option::is_none")]
    pub measured_speed: Option<crate::model_speed::MeasuredSpeedDto>,
    /// 0.6.0 (CN1.8b): paired computer device id (`source == "computer"`).
    #[serde(rename = "deviceId", skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    /// 0.6.0 (CN1.8b): paired computer display name (`source == "computer"`).
    #[serde(rename = "computerName", skip_serializing_if = "Option::is_none")]
    pub computer_name: Option<String>,
    /// 0.6.0 (CN1.8b): short reason a paired computer entry is dimmed in the model picker.
    #[serde(rename = "disabledReason", skip_serializing_if = "Option::is_none")]
    pub disabled_reason: Option<String>,
}

impl ModelOptionEntry {
    /// An entry without a folder hint (an endpoint's model).
    pub fn plain(option: ModelOptionDto) -> Self {
        Self {
            option,
            hint: None,
            recent: false,
            cant_open: false,
            cant_open_why: None,
            friendly_name: None,
            size_bytes: None,
            quant: None,
            place: None,
            measured_speed: None,
            device_id: None,
            computer_name: None,
            disabled_reason: None,
        }
    }
}

/// Gives each local entry whose file is exactly a catalog model the catalog's name
/// (`friendly_name`). `rows` are the installed rows; the entry's file is matched to its row
/// under any spelling of the path ([`row_for`]), then judged by
/// [`crate::hub::catalog_name_of`].
pub fn apply_catalog_names(
    entries: &mut [ModelOptionEntry],
    rows: &[store::ModelRecord],
    catalog: &models::catalog::Catalog,
) {
    apply_catalog_names_with(entries, rows, catalog, PathRule::this_system(), locate);
}

fn apply_catalog_names_with(
    entries: &mut [ModelOptionEntry],
    rows: &[store::ModelRecord],
    catalog: &models::catalog::Catalog,
    rule: PathRule,
    locate: impl Fn(&str) -> Option<String>,
) {
    let paths: Vec<String> = rows.iter().map(|m| m.path.clone()).collect();
    for entry in entries {
        let Some(path) = entry.option.reference.strip_prefix("local:") else {
            continue;
        };
        let Some(i) = row_for(path, &paths, rule, &locate) else {
            continue;
        };
        let rec = crate::hub::Installed::from_record(&rows[i]);
        entry.friendly_name = crate::hub::catalog_name_of(catalog, &rec).map(visible);
    }
}

/// [0.6.0 B11] Fills `size_bytes` and `quant` on each local entry from its installed model row,
/// matched under any spelling of the path ([`row_for`]).
pub fn apply_model_facts(entries: &mut [ModelOptionEntry], rows: &[store::ModelRecord]) {
    apply_model_facts_with(entries, rows, PathRule::this_system(), locate);
}

fn apply_model_facts_with(
    entries: &mut [ModelOptionEntry],
    rows: &[store::ModelRecord],
    rule: PathRule,
    locate: impl Fn(&str) -> Option<String>,
) {
    let paths: Vec<String> = rows.iter().map(|m| m.path.clone()).collect();
    for entry in entries {
        let Some(path) = entry.option.reference.strip_prefix("local:") else {
            continue;
        };
        let Some(i) = row_for(path, &paths, rule, &locate) else {
            continue;
        };
        let row = &rows[i];
        entry.size_bytes = Some(row.size_bytes);
        entry.quant = row
            .gguf_summary
            .get("quantization")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(visible);
    }
}

/// [0.6.0 B11] Maps an endpoint's base URL to `"thisComputer"`, `"localNetwork"`, or `"internet"`,
/// using the same offline rule as the Cloud mark (`agent::endpoint_place`).
pub fn place_word(base_url: &str) -> &'static str {
    match agent::endpoint_place(base_url) {
        agent::EndpointPlace::ThisComputer => "thisComputer",
        agent::EndpointPlace::LocalNetwork => "localNetwork",
        agent::EndpointPlace::Internet => "internet",
    }
}

/// Marks the entries whose installed file names a kind the runner cannot open (`kinds`: the
/// architecture saved with each installed row, by path; a file not in it is not marked here:
/// `models_cmd::local_model_options` then judges every listed file by its own first bytes). A
/// speech or picture kind is not for chat whatever the list says, and the entry says so
/// (`cant_open_why`); when a kind the list lacks may open (`newer_kinds`: a development engine,
/// or a load that starts on the ROCm build, by `hub::file_check::newer_kinds_may_open`), only
/// those stay marked.
pub fn mark_cant_open(
    entries: &mut [ModelOptionEntry],
    kinds: &HashMap<String, String>,
    newer_kinds: bool,
) {
    for entry in entries {
        let Some(path) = entry.option.reference.strip_prefix("local:") else {
            continue;
        };
        let Some(kind) = kinds.get(path).map(|k| k.trim()) else {
            continue;
        };
        let not_chat = models::arch::not_for_chat(Some(kind), None);
        let unknown = !newer_kinds && !kind.is_empty() && !models::arch::is_supported(kind);
        entry.cant_open = not_chat.is_some() || unknown;
        entry.cant_open_why = not_chat;
    }
}

/// The whole list in the order every view reads it: the local files used recently, then
/// the endpoints' models, then the installed models that were never used. The picker shows
/// local and endpoint models in sections of their own, so it reads as "On this computer"
/// (recent first, then by name) and "Endpoints"; the views that take the first entries as
/// the ones used last (the Welcome card, a new chat with nothing loaded, the model selects)
/// get the same first entries as before installed models were listed.
pub fn arrange(
    local: Vec<ModelOptionEntry>,
    endpoints: impl IntoIterator<Item = ModelOptionEntry>,
) -> Vec<ModelOptionEntry> {
    let (mut out, never_used): (Vec<_>, Vec<_>) = local.into_iter().partition(|e| e.recent);
    out.extend(endpoints);
    out.extend(never_used);
    out
}

/// Where an existing file really is: its canonical path (links and `..` resolved, on
/// Windows the real spelling without the `\\?\` prefix), or its path as given when that
/// cannot be worked out. `None` when there is no file there.
pub fn locate(path: &str) -> Option<String> {
    let p = Path::new(path);
    if !p.is_file() {
        return None;
    }
    Some(canonical(path).unwrap_or_else(|| path.to_owned()))
}

/// The canonical spelling of a path, if the file is there.
fn canonical(path: &str) -> Option<String> {
    dunce::canonicalize(path)
        .ok()
        .map(|c| c.to_string_lossy().into_owned())
}

/// Whether a character changes how text is displayed without being visible: control
/// characters (new lines and tabs too: a name is one line), bidirectional embeddings,
/// overrides and isolates, zero-width characters, separators, fillers, variation selectors
/// and tag characters. The same set as the webview's `visiblePath` (`FolderChip.tsx`).
fn is_invisible(c: char) -> bool {
    matches!(c as u32,
        0x00..=0x1F | 0x7F..=0x9F | 0xAD | 0x34F | 0x61C | 0x115F | 0x1160 | 0x17B4 | 0x17B5
        | 0x180B..=0x180F | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x206F | 0x3164
        | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF9..=0xFFFB | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// Text as the list shows it: every invisible or direction-changing character as
/// `\u{XXXX}`, exactly as the webview's `visiblePath` writes it, so a file name from a
/// download or another program cannot pass for another name in any view of the list (the
/// picker, the Welcome card, the model selects).
fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_invisible(c) {
            out.push_str(&format!("\\u{{{:04X}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

/// The local entries of the list. `recent` (newest first) and `installed` (the model
/// table's paths) as stored; `loaded` is the path of the model loaded or loading now, as
/// it was loaded; `locate` gives an existing file's canonical path and `None` for a file
/// that is gone. `chat` is the model file of the chat that asks, as its reference names it.
/// Files used recently come first, then the other installed models by name (ignoring
/// case), then by path. One file is one entry; an installed one keeps the spelling of a
/// row of Models → Installed, so picking it here or there loads the same path, the one
/// whose picture reader and settings Installed knows: of two rows for one file, the one
/// spelled as its real path, else the first by path. The asking chat's own file keeps the
/// chat's spelling (a link, a mapped drive), so picking it there leaves that chat's
/// reference as it is; no other chat is offered that spelling. The loaded model keeps the
/// spelling it was loaded with, before the chat's own, so picking it here in another chat
/// is the model already loaded, not a restart of the same file under another spelling
/// (which would leave the chat that loaded it with "A different model is loaded").
/// Same-looking names (ignoring case) carry folder hints.
pub fn local_entries(
    recent: &[String],
    installed: &[String],
    loaded: Option<&str>,
    chat: Option<&str>,
    rule: PathRule,
    locate: impl Fn(&str) -> Option<String>,
) -> Vec<ModelOptionEntry> {
    // One row per file: (is it spelled as the real path, its path), the better one kept.
    let mut rows: HashMap<String, (bool, String)> = HashMap::new();
    for p in installed {
        let Some(c) = locate(p) else { continue };
        let row = (*p == c, p.clone());
        let better = |old: &(bool, String)| (row.0 && !old.0) || (row.0 == old.0 && row.1 < old.1);
        match rows.get(&rule.key(&c)) {
            Some(old) if !better(old) => {}
            _ => {
                rows.insert(rule.key(&c), row);
            }
        }
    }
    let mut installed: Vec<(String, String)> =
        rows.into_iter().map(|(key, (_, p))| (key, p)).collect();
    installed.sort_by_cached_key(|(_, p)| (rule.file_name(p).to_lowercase(), p.clone()));
    let row_path: HashMap<&str, &str> = installed
        .iter()
        .map(|(key, path)| (key.as_str(), path.as_str()))
        .collect();

    let loaded = loaded.and_then(|l| locate(l).map(|c| (rule.key(&c), l.to_owned())));
    let chat = chat.and_then(|p| locate(p).map(|c| (rule.key(&c), p.to_owned())));
    let spelled = |key: &str, path: String| match (&loaded, &chat) {
        (Some((k, l)), _) if k == key => l.clone(),
        (_, Some((k, p))) if k == key => p.clone(),
        _ => path,
    };

    let mut seen: HashSet<String> = HashSet::new();
    // (the path shown and picked, whether it was used recently)
    let mut paths: Vec<(String, bool)> = Vec::new();
    for path in recent {
        let Some(c) = locate(path) else { continue };
        let key = rule.key(&c);
        if seen.contains(&key) {
            continue;
        }
        let path = row_path
            .get(key.as_str())
            .map_or_else(|| path.clone(), |p| (*p).to_owned());
        paths.push((spelled(&key, path), true));
        seen.insert(key);
    }
    for (key, path) in &installed {
        if seen.insert(key.clone()) {
            paths.push((spelled(key, path.clone()), false));
        }
    }

    let shown: Vec<String> = paths.iter().map(|(p, _)| p.clone()).collect();
    let hints = folder_hints(&shown, rule);
    paths
        .into_iter()
        .zip(hints)
        .map(|((path, recent), hint)| ModelOptionEntry {
            option: ModelOptionDto {
                label: visible(rule.file_name(&path)),
                reference: format!("local:{path}"),
                source: "local".into(),
                context_length: None,
            },
            hint: hint.map(|h| visible(&h)),
            recent,
            cant_open: false,
            cant_open_why: None,
            friendly_name: None,
            size_bytes: None,
            quant: None,
            place: None,
            measured_speed: None,
            device_id: None,
            computer_name: None,
            disabled_reason: None,
        })
        .collect()
}

/// For each path, the end of its folder when another path has a file of the same name
/// (ignoring case): the last two folders, or more until every one of those names differs,
/// at most the whole folder.
fn folder_hints(paths: &[String], rule: PathRule) -> Vec<Option<String>> {
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, p) in paths.iter().enumerate() {
        by_name
            .entry(rule.file_name(p).to_lowercase())
            .or_default()
            .push(i);
    }
    let mut hints = vec![None; paths.len()];
    for group in by_name.values().filter(|g| g.len() > 1) {
        let folders: Vec<Vec<&str>> = group.iter().map(|&i| rule.folders(&paths[i])).collect();
        let deepest = folders.iter().map(Vec::len).max().unwrap_or(0);
        let mut n = 2.min(deepest);
        loop {
            let tails: Vec<String> = folders
                .iter()
                .map(|f| {
                    let tail = f[f.len().saturating_sub(n)..].join(rule.separator());
                    if tail.is_empty() {
                        rule.separator().to_owned()
                    } else {
                        tail
                    }
                })
                .collect();
            let keys: HashSet<String> = tails.iter().map(|t| rule.key(t)).collect();
            if keys.len() == tails.len() || n >= deepest {
                for (&i, tail) in group.iter().zip(tails) {
                    hints[i] = Some(tail);
                }
                break;
            }
            n += 1;
        }
    }
    hints
}

/// Whether a path names a `.gguf` file (any case), as loading and importing require: a
/// name with something before the extension.
fn is_gguf_name(rule: PathRule, path: &str) -> bool {
    rule.file_name(path)
        .rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && ext.eq_ignore_ascii_case("gguf"))
}

/// What a remembered path is compared by: its canonical spelling under `rule`, or the path
/// as written when the file is gone.
fn file_key(rule: PathRule, canonical: &impl Fn(&str) -> Option<String>, path: &str) -> String {
    rule.key(&canonical(path).unwrap_or_else(|| path.to_owned()))
}

/// The recent list after `path` was used: its canonical spelling first, every other
/// spelling of the same file dropped, at most [`RECENT_LIMIT`]. `canonical` gives a path's
/// canonical spelling when the file is there; a file that is gone is compared as written
/// and kept (a drive that is not plugged in comes back). When the canonical spelling has
/// no `.gguf` name (a Hugging Face cache link `snapshots/<rev>/x.gguf` points at
/// `blobs/<sha>`), loading would refuse it, so the spelling used is stored instead; the
/// file's other spellings are dropped either way. The chat that opened the file through a
/// link or a mapped drive still sees that spelling in its own list ([`local_entries`]'s
/// `chat`).
pub fn remembered(
    mut recent: Vec<String>,
    path: &str,
    rule: PathRule,
    canonical: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let key = file_key(rule, &canonical, path);
    let stored = canonical(path)
        .filter(|c| is_gguf_name(rule, c))
        .unwrap_or_else(|| path.to_owned());
    recent.retain(|p| file_key(rule, &canonical, p) != key);
    recent.insert(0, stored);
    recent.truncate(RECENT_LIMIT);
    recent
}

/// Which of the model table's paths `rows` is the file at `path`: the row with that very
/// path, else one that is the same file under another spelling (a link, a mapped drive,
/// letters in another case on Windows and macOS), the one spelled as its real path first,
/// then the first by path. `None` when no row is, or the file is gone.
pub fn row_for(
    path: &str,
    rows: &[String],
    rule: PathRule,
    locate: impl Fn(&str) -> Option<String>,
) -> Option<usize> {
    if let Some(i) = rows.iter().position(|r| r == path) {
        return Some(i);
    }
    let key = rule.key(&locate(path)?);
    rows.iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let c = locate(r)?;
            (rule.key(&c) == key).then(|| (*r != c, r, i))
        })
        .min()
        .map(|(_, _, i)| i)
}

/// The recent list after `path` was removed from Models → Installed: every spelling of the
/// file dropped, the rest kept in order.
pub fn forgotten(
    mut recent: Vec<String>,
    path: &str,
    rule: PathRule,
    canonical: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let key = file_key(rule, &canonical, path);
    recent.retain(|p| file_key(rule, &canonical, p) != key);
    recent
}

/// The stored recent list; one that cannot be read counts as empty, so it never hides the
/// installed models.
async fn read_recent(store: &store::Store) -> Vec<String> {
    match store.get_setting::<Vec<String>>(RECENT_LOCAL_MODELS).await {
        Ok(v) => v.unwrap_or_default(),
        Err(e) => {
            tracing::warn!("could not read recent models: {e}");
            Vec::new()
        }
    }
}

/// "On this computer", read from the store and this computer's files; `loaded` is the
/// path of the model loaded or loading now, `chat` the asking chat's model file (see
/// [`local_entries`]); `newer_kinds`, whether a kind the pinned list lacks may open on the
/// backend a load would start on (`hub::newer_kinds_for_lists`, the load's rule).
pub async fn local_options(
    store: &store::Store,
    loaded: Option<&str>,
    chat: Option<&str>,
    newer_kinds: bool,
) -> Result<Vec<ModelOptionEntry>, store::StoreError> {
    let recent = read_recent(store).await;
    let rows = store.list_models().await?;
    // What each row saved about its file's kind, so the list can say which cannot open yet.
    let kinds: HashMap<String, String> = rows
        .iter()
        .filter_map(|m| {
            let kind = m.gguf_summary.get("architecture")?.as_str()?;
            Some((m.path.clone(), kind.to_owned()))
        })
        .collect();
    let installed: Vec<String> = rows.into_iter().map(|m| m.path).collect();
    let mut entries = local_entries(
        &recent,
        &installed,
        loaded,
        chat,
        PathRule::this_system(),
        locate,
    );
    mark_cant_open(&mut entries, &kinds, newer_kinds);
    Ok(entries)
}

/// The row of Models → Installed for the file at `path`, under any spelling of it (see
/// [`row_for`]), so a model opened through a link or a mapped drive still finds its
/// picture reader and the facts saved with it.
pub async fn installed_row(
    store: &store::Store,
    path: &str,
) -> Result<Option<store::ModelRecord>, store::StoreError> {
    let mut rows = store.list_models().await?;
    let paths: Vec<String> = rows.iter().map(|m| m.path.clone()).collect();
    Ok(row_for(path, &paths, PathRule::this_system(), locate).map(|i| rows.swap_remove(i)))
}

/// Whether two paths name one file on this computer: the same text, or two spellings of
/// one existing file (a link, `..`, a mapped drive, letters in another case on Windows and
/// macOS).
pub fn same_file(a: &str, b: &str) -> bool {
    same_file_by(a, b, PathRule::this_system(), locate)
}

fn same_file_by(a: &str, b: &str, rule: PathRule, locate: impl Fn(&str) -> Option<String>) -> bool {
    a == b
        || locate(a)
            .zip(locate(b))
            .is_some_and(|(x, y)| rule.key(&x) == rule.key(&y))
}

async fn save_recent(store: &store::Store, recent: &[String]) {
    if let Err(e) = store.set_setting(RECENT_LOCAL_MODELS, &recent).await {
        tracing::warn!("could not save recent models: {e}");
    }
}

/// Remembers a model file as the one used most recently (see [`remembered`]).
pub async fn remember(store: &store::Store, path: &str) {
    let recent = remembered(
        read_recent(store).await,
        path,
        PathRule::this_system(),
        canonical,
    );
    save_recent(store, &recent).await;
}

/// Forgets a model file removed from Models → Installed (see [`forgotten`]), so "Remove
/// from the list" takes it off the chat's model list too. The file itself is not touched.
pub async fn forget(store: &store::Store, path: &str) {
    let before = read_recent(store).await;
    let recent = forgotten(before.clone(), path, PathRule::this_system(), canonical);
    if recent != before {
        save_recent(store, &recent).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- 0.4.0: the catalog's name ----------------------------------------------------

    const NAMES_CATALOG: &str =
        include_str!("../../crates/models/tests/fixtures/catalog/compare-fields.json");

    fn row(path: &str, repo: Option<&str>, sha: Option<&str>) -> store::ModelRecord {
        store::ModelRecord {
            id: store::ModelId(1),
            path: path.into(),
            repo: repo.map(str::to_owned),
            file_name: path.rsplit('/').next().unwrap().into(),
            size_bytes: 1,
            sha256: sha.map(str::to_owned),
            gguf_summary: serde_json::json!({}),
            added_at: 0,
            source: store::ModelSource::Download,
        }
    }

    fn named(rows: &[store::ModelRecord], listed: &str, rule: PathRule) -> Option<String> {
        let catalog = models::catalog::Catalog::parse(NAMES_CATALOG).unwrap();
        let mut entries = vec![ModelOptionEntry::plain(ModelOptionDto {
            label: "x.gguf".into(),
            reference: format!("local:{listed}"),
            source: "local".into(),
            context_length: None,
        })];
        apply_catalog_names_with(&mut entries, rows, &catalog, rule, |p| Some(p.to_owned()));
        entries.remove(0).friendly_name
    }

    const SAMPLE_SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn a_catalog_download_gets_the_catalogs_name() {
        let rows = [row(
            "/m/example-quants/Sample-7B-GGUF/Sample-7B-Q4_K_M.gguf",
            Some("example-quants/Sample-7B-GGUF"),
            Some(SAMPLE_SHA),
        )];
        assert_eq!(
            named(&rows, &rows[0].path, PathRule::Unix).as_deref(),
            Some("Sample 7B")
        );
    }

    #[test]
    fn a_file_with_the_same_name_from_another_repo_gets_none() {
        let rows = [row(
            "/m/someone/else/Sample-7B-Q4_K_M.gguf",
            Some("someone/else"),
            Some("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"),
        )];
        assert_eq!(named(&rows, &rows[0].path, PathRule::Unix), None);
    }

    #[test]
    fn an_imported_file_gets_none() {
        let rows = [row("/m/Sample-7B-Q4_K_M.gguf", None, None)];
        assert_eq!(named(&rows, &rows[0].path, PathRule::Unix), None);
    }

    #[test]
    fn two_spellings_of_one_path_both_resolve() {
        let rows = [row(
            "c:/models/Sample-7B-Q4_K_M.gguf",
            None,
            Some(SAMPLE_SHA),
        )];
        for spelling in [
            "c:/models/Sample-7B-Q4_K_M.gguf",
            "C:/MODELS/sample-7b-q4_k_m.gguf",
        ] {
            assert_eq!(
                named(&rows, spelling, PathRule::Windows).as_deref(),
                Some("Sample 7B"),
                "{spelling}"
            );
        }
    }

    #[test]
    fn the_wire_key_is_friendly_name() {
        let mut e = ModelOptionEntry::plain(ModelOptionDto {
            label: "a.gguf".into(),
            reference: "local:/a.gguf".into(),
            source: "local".into(),
            context_length: None,
        });
        let v = serde_json::to_value(&e).unwrap();
        assert!(v.get("friendlyName").is_none());
        e.friendly_name = Some("Sample 7B".into());
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["friendlyName"], "Sample 7B");
    }

    #[test]
    fn size_and_quantisation_come_from_the_installed_row() {
        let row = store::ModelRecord {
            id: store::ModelId(1),
            path: "/models/qwen.gguf".into(),
            repo: None,
            file_name: "qwen.gguf".into(),
            size_bytes: 5_200_000_000,
            sha256: None,
            gguf_summary: serde_json::json!({ "quantization": "Q4_K_M" }),
            added_at: 0,
            source: store::ModelSource::Download,
        };
        let mut list = vec![ModelOptionEntry::plain(ModelOptionDto {
            label: "qwen.gguf".into(),
            reference: "local:/models/qwen.gguf".into(),
            source: "local".into(),
            context_length: None,
        })];
        apply_model_facts_with(&mut list, &[row], PathRule::Unix, all_there);
        assert_eq!(list[0].size_bytes, Some(5_200_000_000));
        assert_eq!(list[0].quant.as_deref(), Some("Q4_K_M"));
    }

    #[test]
    fn a_row_without_quantisation_leaves_it_out() {
        let row = store::ModelRecord {
            id: store::ModelId(1),
            path: "/models/plain.gguf".into(),
            repo: None,
            file_name: "plain.gguf".into(),
            size_bytes: 1_000_000_000,
            sha256: None,
            gguf_summary: serde_json::json!({}),
            added_at: 0,
            source: store::ModelSource::Import,
        };
        let mut list = vec![ModelOptionEntry::plain(ModelOptionDto {
            label: "plain.gguf".into(),
            reference: "local:/models/plain.gguf".into(),
            source: "local".into(),
            context_length: None,
        })];
        apply_model_facts_with(&mut list, &[row], PathRule::Unix, all_there);
        assert_eq!(list[0].size_bytes, Some(1_000_000_000));
        assert_eq!(list[0].quant, None);
    }

    #[test]
    fn the_wire_keys_are_size_bytes_quant_and_place() {
        let mut e = ModelOptionEntry::plain(ModelOptionDto {
            label: "a.gguf".into(),
            reference: "local:/a.gguf".into(),
            source: "local".into(),
            context_length: None,
        });
        let v = serde_json::to_value(&e).unwrap();
        assert!(v.get("sizeBytes").is_none());
        assert!(v.get("quant").is_none());
        assert!(v.get("place").is_none());
        e.size_bytes = Some(42);
        e.quant = Some("Q4_K_M".into());
        e.place = Some("localNetwork");
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["sizeBytes"], 42);
        assert_eq!(v["quant"], "Q4_K_M");
        assert_eq!(v["place"], "localNetwork");
    }

    #[test]
    fn place_word_says_where_an_endpoint_is() {
        assert_eq!(place_word("http://127.0.0.1:8080"), "thisComputer");
        assert_eq!(place_word("http://192.168.1.20:11434"), "localNetwork");
        assert_eq!(place_word("https://api.anthropic.com"), "internet");
        assert_eq!(place_word("http://mac-mini.local:11434"), "internet");
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    /// The local entries with no model loaded, asked for without a chat (the Welcome card, a
    /// new chat).
    fn entries(
        recent: &[String],
        installed: &[String],
        rule: PathRule,
        locate: impl Fn(&str) -> Option<String>,
    ) -> Vec<ModelOptionEntry> {
        local_entries(recent, installed, None, None, rule, locate)
    }

    /// Every path exists and is already canonical (a file system that keeps the spelling it
    /// is given, as macOS may).
    fn all_there(p: &str) -> Option<String> {
        Some(p.to_owned())
    }

    fn refs(entries: &[ModelOptionEntry]) -> Vec<String> {
        entries.iter().map(|e| e.option.reference.clone()).collect()
    }

    fn shown(entries: &[ModelOptionEntry]) -> Vec<(String, Option<String>)> {
        entries
            .iter()
            .map(|e| (e.option.label.clone(), e.hint.clone()))
            .collect()
    }

    #[test]
    fn a_model_installed_but_never_loaded_is_listed() {
        let out = entries(&[], &strings(&["/m/fresh.gguf"]), PathRule::Unix, all_there);
        assert_eq!(refs(&out), ["local:/m/fresh.gguf"]);
        let e = &out[0];
        assert_eq!(
            (
                e.option.label.as_str(),
                e.option.source.as_str(),
                e.hint.as_deref()
            ),
            ("fresh.gguf", "local", None)
        );
        assert_eq!(e.option.context_length, None);
    }

    #[test]
    fn files_that_are_gone_are_left_out() {
        let gone = |p: &str| (!p.contains("gone")).then(|| p.to_owned());
        let out = entries(
            &strings(&["/m/gone-recent.gguf", "/m/kept.gguf"]),
            &strings(&["/m/gone-installed.gguf", "/m/other.gguf"]),
            PathRule::Unix,
            gone,
        );
        assert_eq!(refs(&out), ["local:/m/kept.gguf", "local:/m/other.gguf"]);
    }

    /// Recently used first (newest first, installed or not), then the rest of the installed
    /// models by name, ignoring case.
    #[test]
    fn recently_used_first_then_the_rest_by_name() {
        let out = entries(
            &strings(&["/m/c.gguf", "/elsewhere/opened.gguf", "/m/a.gguf"]),
            &strings(&[
                "/m/b.gguf",
                "/m/Zeta.gguf",
                "/m/a.gguf",
                "/m/alpha.gguf",
                "/m/c.gguf",
                "/m/Beta.gguf",
            ]),
            PathRule::Unix,
            all_there,
        );
        assert_eq!(
            refs(&out),
            [
                "local:/m/c.gguf",
                "local:/elsewhere/opened.gguf",
                "local:/m/a.gguf",
                "local:/m/alpha.gguf",
                "local:/m/b.gguf",
                "local:/m/Beta.gguf",
                "local:/m/Zeta.gguf",
            ]
        );
        assert!(out.iter().all(|e| e.hint.is_none()));
    }

    /// The owner's screenshot, first reading: one file under two spellings (the drive letter
    /// and folders in another case, the other slash). One entry on Windows and macOS, in the
    /// spelling Installed uses, used recently or not; the rule is named, so this holds on any
    /// build machine.
    #[test]
    fn two_spellings_of_one_file_give_one_entry_on_windows_and_macos() {
        let recent = strings(&[r"c:/users/me/downloads/MODELS/ornith-1.5-9b-uncensored.q8_0.GGUF"]);
        let installed =
            strings(&[r"C:\Users\Me\Downloads\models\Ornith-1.5-9B-uncensored.Q8_0.gguf"]);
        let out = entries(&recent, &installed, PathRule::Windows, all_there);
        assert_eq!(
            shown(&out),
            [("Ornith-1.5-9B-uncensored.Q8_0.gguf".to_owned(), None)]
        );
        assert_eq!(
            refs(&out),
            [r"local:C:\Users\Me\Downloads\models\Ornith-1.5-9B-uncensored.Q8_0.gguf"]
        );
        assert!(out[0].recent);
        let out = entries(&[], &installed, PathRule::Windows, all_there);
        assert_eq!(
            refs(&out),
            [r"local:C:\Users\Me\Downloads\models\Ornith-1.5-9B-uncensored.Q8_0.gguf"]
        );

        let out = entries(
            &strings(&["/Users/me/Models/Ornith.Q8_0.gguf"]),
            &strings(&["/users/ME/models/ornith.q8_0.gguf"]),
            PathRule::Mac,
            all_there,
        );
        assert_eq!(refs(&out), ["local:/users/ME/models/ornith.q8_0.gguf"]);

        // On Linux the case matters: those are two files, told apart by their folders.
        let out = entries(
            &strings(&["/home/me/Models/Ornith.Q8_0.gguf"]),
            &strings(&["/home/me/models/ornith.q8_0.gguf"]),
            PathRule::Unix,
            all_there,
        );
        assert_eq!(
            shown(&out),
            [
                ("Ornith.Q8_0.gguf".to_owned(), Some("me/Models".to_owned())),
                ("ornith.q8_0.gguf".to_owned(), Some("me/models".to_owned())),
            ]
        );
    }

    /// One file in two rows of Installed (a link and the file itself, or one path in two
    /// cases on Windows): one entry, the row spelled as the file's real path, whatever the
    /// link is called; without such a row, the first by path, the same every time.
    #[test]
    fn one_file_in_two_rows_is_listed_by_its_real_path() {
        let canonical = |p: &str| Some(p.replace("/m/alias.gguf", "/m/real/z.gguf"));
        let out = entries(
            &[],
            &strings(&["/m/alias.gguf", "/m/real/z.gguf"]),
            PathRule::Unix,
            canonical,
        );
        assert_eq!(shown(&out), [("z.gguf".to_owned(), None)]);
        assert_eq!(refs(&out), ["local:/m/real/z.gguf"]);
        // Used recently under the link's name: still the real path, first.
        let out = entries(
            &strings(&["/m/alias.gguf"]),
            &strings(&["/m/other.gguf", "/m/real/z.gguf", "/m/alias.gguf"]),
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&out), ["local:/m/real/z.gguf", "local:/m/other.gguf"]);

        let real = |_: &str| Some(r"C:\m\A.gguf".to_owned());
        let out = entries(
            &[],
            &strings(&[r"c:\m\a.gguf", r"C:\m\A.gguf", r"C:\M\A.GGUF"]),
            PathRule::Windows,
            real,
        );
        assert_eq!(refs(&out), [r"local:C:\m\A.gguf"]);
        for rows in [
            [r"c:\m\a.gguf", r"C:\M\A.GGUF"],
            [r"C:\M\A.GGUF", r"c:\m\a.gguf"],
        ] {
            let out = entries(&[], &strings(&rows), PathRule::Windows, real);
            assert_eq!(refs(&out), [r"local:C:\M\A.GGUF"]);
        }
    }

    /// Two spellings that only the file system can tell are one file (a link, `..`): the
    /// canonical path is the key.
    #[test]
    fn two_spellings_resolved_by_the_file_system_give_one_entry() {
        let canonical = |p: &str| Some(p.replace("/link/", "/models/").replace("/x/../", "/"));
        let out = entries(
            &strings(&["/home/me/link/a.gguf", "/home/me/x/../models/a.gguf"]),
            &strings(&["/home/me/models/a.gguf"]),
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&out), ["local:/home/me/models/a.gguf"]);
        // Not installed: the spelling used most recently stays.
        let out = entries(
            &strings(&["/home/me/link/a.gguf", "/home/me/models/a.gguf"]),
            &[],
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&out), ["local:/home/me/link/a.gguf"]);
    }

    /// The owner's screenshot, second reading: two copies in different folders. Two entries,
    /// each with the end of its folder.
    #[test]
    fn two_copies_give_two_entries_with_folder_hints() {
        let name = "Ornith-1.5-9B-uncensored.Q8_0.gguf";
        let out = entries(
            &strings(&[&format!(r"C:\Users\Me\Downloads\models\{name}")]),
            &strings(&[
                &format!(r"C:\Users\Me\AppData\Roaming\harnessUI\models\{name}"),
                r"C:\Users\Me\Downloads\models\other.gguf",
            ]),
            PathRule::Windows,
            all_there,
        );
        assert_eq!(
            shown(&out),
            [
                (name.to_owned(), Some(r"Downloads\models".to_owned())),
                (name.to_owned(), Some(r"harnessUI\models".to_owned())),
                ("other.gguf".to_owned(), None),
            ]
        );

        let out = entries(
            &[],
            &strings(&[
                "/home/me/Downloads/models/Q8_0.gguf",
                "/home/me/.local/share/harnessUI/models/q8_0.gguf",
            ]),
            PathRule::Unix,
            all_there,
        );
        assert_eq!(
            shown(&out),
            [
                ("q8_0.gguf".to_owned(), Some("harnessUI/models".to_owned())),
                ("Q8_0.gguf".to_owned(), Some("Downloads/models".to_owned())),
            ]
        );
    }

    /// Hints grow until they differ, and stop at the whole folder.
    #[test]
    fn folder_hints_show_enough_to_tell_the_copies_apart() {
        let out = entries(
            &[],
            &strings(&[
                "/a/x/models/m.gguf",
                "/b/x/models/m.gguf",
                "/m.gguf",
                "/srv/m.gguf",
            ]),
            PathRule::Unix,
            all_there,
        );
        let mut hints: Vec<String> = out.iter().filter_map(|e| e.hint.clone()).collect();
        hints.sort();
        assert_eq!(hints, ["/", "a/x/models", "b/x/models", "srv"]);

        let out = entries(
            &[],
            &strings(&[r"D:\models\m.gguf", r"E:\models\m.gguf", r"C:\m.gguf"]),
            PathRule::Windows,
            all_there,
        );
        let mut hints: Vec<String> = out.iter().filter_map(|e| e.hint.clone()).collect();
        hints.sort();
        assert_eq!(hints, ["C:", r"D:\models", r"E:\models"]);
    }

    /// Case folding is one letter for one letter, so it never merges different names.
    #[test]
    fn case_folding_keeps_every_letter() {
        assert_eq!(
            PathRule::Windows.key(r"c:/Straße/model.gguf"),
            r"C:\STRAßE\MODEL.GGUF"
        );
        assert_ne!(
            PathRule::Mac.key("/m/strasse.gguf"),
            PathRule::Mac.key("/m/straße.gguf")
        );
        assert_eq!(PathRule::Mac.key("/Ä/b"), PathRule::Mac.key("/ä/B"));
        assert_ne!(PathRule::Unix.key("/A/b"), PathRule::Unix.key("/a/b"));
        // A backslash is part of a name on Linux and macOS.
        assert_ne!(PathRule::Unix.key(r"/m/a\b"), PathRule::Unix.key("/m/a/b"));
        assert_eq!(PathRule::Unix.file_name(r"/m/a\b.gguf"), r"a\b.gguf");
        assert_eq!(PathRule::Windows.file_name(r"C:\m\a/b.gguf"), "b.gguf");
    }

    #[test]
    fn remembering_keeps_one_spelling_of_each_file_newest_first() {
        let recent = strings(&[r"c:\models\x.gguf", r"C:\other\y.gguf"]);
        let out = remembered(recent, r"C:/Models/X.gguf", PathRule::Windows, all_there);
        assert_eq!(out, strings(&[r"C:/Models/X.gguf", r"C:\other\y.gguf"]));

        // The canonical spelling is what is stored.
        let canonical = |p: &str| Some(p.replace("/link/", "/models/"));
        let out = remembered(
            strings(&["/m/models/a.gguf", "/m/b.gguf"]),
            "/m/link/a.gguf",
            PathRule::Unix,
            canonical,
        );
        assert_eq!(out, strings(&["/m/models/a.gguf", "/m/b.gguf"]));

        // A file that is gone stays remembered under its own spelling.
        let out = remembered(
            strings(&["/unplugged/a.gguf"]),
            "/m/b.gguf",
            PathRule::Unix,
            |p: &str| (!p.starts_with("/unplugged")).then(|| p.to_owned()),
        );
        assert_eq!(out, strings(&["/m/b.gguf", "/unplugged/a.gguf"]));

        let many: Vec<String> = (0..30).map(|i| format!("/m/{i}.gguf")).collect();
        let out = remembered(many, "/m/new.gguf", PathRule::Unix, all_there);
        assert_eq!(out.len(), RECENT_LIMIT);
        assert_eq!(out[0], "/m/new.gguf");
        assert_eq!(out[1], "/m/0.gguf");
    }

    /// The picker lists an installed model whose kind the runner does not know as one that
    /// cannot open yet, from the architecture saved with its row, so choosing it is not a
    /// load that stops the working model and fails.
    #[test]
    fn a_model_the_runner_does_not_know_is_marked_in_the_list() {
        let mut out = local_entries(
            &[],
            &strings(&[
                "/m/new.gguf",
                "/m/ok.gguf",
                "/m/unread.gguf",
                "/m/voice.gguf",
            ]),
            None,
            None,
            PathRule::Unix,
            all_there,
        );
        assert!(out.iter().all(|e| !e.cant_open));
        let kinds: HashMap<String, String> = [
            ("/m/new.gguf", "futurearch"),
            ("/m/ok.gguf", "qwen3"),
            ("/m/voice.gguf", "kokoro"),
        ]
        .into_iter()
        .map(|(p, k)| (p.to_owned(), k.to_owned()))
        .collect();
        mark_cant_open(&mut out, &kinds, false);
        let marked: Vec<(&str, bool)> = out
            .iter()
            .map(|e| (e.option.reference.as_str(), e.cant_open))
            .collect();
        assert_eq!(
            marked,
            vec![
                ("local:/m/new.gguf", true),
                ("local:/m/ok.gguf", false),
                ("local:/m/unread.gguf", false),
                ("local:/m/voice.gguf", true),
            ]
        );
        // A development engine may know a kind the list lacks: only what is not for chat stays.
        let mut out = local_entries(
            &[],
            &strings(&["/m/new.gguf", "/m/voice.gguf"]),
            None,
            None,
            PathRule::Unix,
            all_there,
        );
        mark_cant_open(&mut out, &kinds, true);
        assert_eq!(
            out.iter().map(|e| e.cant_open).collect::<Vec<_>>(),
            vec![false, true]
        );
        // The wire: sent only when true.
        let json = serde_json::to_value(&out[1]).unwrap();
        assert_eq!(json["cantOpen"], true);
        // 0.3.0 (F7): and why, when no update would change it (the header says what the
        // model's page says): a voice model here (0.3.0), nothing for a kind not learned yet.
        assert_eq!(json["cantOpenWhy"], "voice");
        let json = serde_json::to_value(&out[0]).unwrap();
        assert!(json.get("cantOpen").is_none());
        assert!(json.get("cantOpenWhy").is_none());
        let mut out = local_entries(
            &[],
            &strings(&["/m/new.gguf"]),
            None,
            None,
            PathRule::Unix,
            all_there,
        );
        mark_cant_open(&mut out, &kinds, false);
        let json = serde_json::to_value(&out[0]).unwrap();
        assert_eq!(json["cantOpen"], true);
        assert!(json.get("cantOpenWhy").is_none());
    }

    /// The model loaded now is listed under the spelling it was loaded with (a link, a mapped
    /// drive), whether it is installed or not, so picking it in another chat is the loaded
    /// model. Other files keep their spelling; a loaded file that is in neither list is not
    /// added; with nothing loaded the list is as before.
    #[test]
    fn the_loaded_model_keeps_the_spelling_it_was_loaded_with() {
        let canonical = |p: &str| Some(p.replace("/x/link/", "/x/real/"));
        let recent = strings(&["/x/real/M.gguf", "/m/b.gguf"]);
        let out = local_entries(
            &recent,
            &[],
            Some("/x/link/M.gguf"),
            None,
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&out), ["local:/x/link/M.gguf", "local:/m/b.gguf"]);
        assert!(out[0].recent && out[1].recent);
        let out = local_entries(&recent, &[], None, None, PathRule::Unix, canonical);
        assert_eq!(refs(&out), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);

        // Installed under its real path, loaded through the link: the loaded spelling.
        let installed = strings(&["/x/real/M.gguf", "/m/c.gguf"]);
        let out = local_entries(
            &[],
            &installed,
            Some("/x/link/M.gguf"),
            None,
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&out), ["local:/m/c.gguf", "local:/x/link/M.gguf"]);
        assert!(!out[1].recent);

        // A Windows mapped drive and its network path, and letters in another case.
        let unc = |p: &str| Some(p.replace(r"Z:\", r"\\server\share\"));
        let out = local_entries(
            &strings(&[r"\\server\share\models\M.gguf"]),
            &[],
            Some(r"z:\MODELS\m.gguf"),
            None,
            PathRule::Windows,
            |p: &str| unc(&p.replace("z:", "Z:")),
        );
        assert_eq!(shown(&out), [("m.gguf".to_owned(), None)]);
        assert_eq!(refs(&out), [r"local:z:\MODELS\m.gguf"]);

        // A loaded file that is not listed is not added, and one that is gone changes nothing.
        let out = local_entries(
            &recent,
            &[],
            Some("/other/n.gguf"),
            None,
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&out), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);
        let gone = |p: &str| (!p.contains("link")).then(|| p.to_owned());
        let out = local_entries(
            &recent,
            &[],
            Some("/x/link/M.gguf"),
            None,
            PathRule::Unix,
            gone,
        );
        assert_eq!(refs(&out), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);
    }

    /// The chat that opened a model through a link or a mapped drive sees its own file under
    /// that spelling, installed under its real path or not, and whatever spelling the file
    /// was used under last (Models → Installed's Use, another chat), so picking it there
    /// leaves that chat's reference as it is. Every other chat, and a view asked without a
    /// chat (the Welcome card, a new chat), sees the spelling Installed uses, so no new chat
    /// takes the link by default. The canonical path only tells that two spellings are one
    /// file.
    #[test]
    fn the_asking_chat_sees_its_own_file_the_way_it_names_it() {
        let canonical = |p: &str| {
            Some(
                p.replace("/x/link/", "/x/real/")
                    .replace("/x/Alias.gguf", "/x/real/M.gguf"),
            )
        };
        let chat = |recent: &[String], installed: &[String], own: &str| {
            local_entries(
                recent,
                installed,
                None,
                Some(own),
                PathRule::Unix,
                canonical,
            )
        };
        // Opened through the link: the real path is what is remembered.
        let recent = remembered(
            strings(&["/m/b.gguf"]),
            "/x/link/M.gguf",
            PathRule::Unix,
            canonical,
        );
        assert_eq!(recent, strings(&["/x/real/M.gguf", "/m/b.gguf"]));
        let installed = strings(&["/m/b.gguf", "/x/real/M.gguf"]);
        for rows in [Vec::new(), installed.clone()] {
            let own = chat(&recent, &rows, "/x/link/M.gguf");
            assert_eq!(refs(&own), ["local:/x/link/M.gguf", "local:/m/b.gguf"]);
            assert_eq!(shown(&own)[0], ("M.gguf".to_owned(), None));
            assert!(own[0].recent && own[1].recent);
            let other = chat(&recent, &rows, "/m/b.gguf");
            assert_eq!(refs(&other), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);
            let asked_without = entries(&recent, &rows, PathRule::Unix, canonical);
            assert_eq!(refs(&asked_without), refs(&other));
        }
        // Used later under its real path: that chat still sees the link.
        let recent = remembered(recent, "/x/real/M.gguf", PathRule::Unix, canonical);
        assert_eq!(recent, strings(&["/x/real/M.gguf", "/m/b.gguf"]));
        let own = chat(&recent, &installed, "/x/link/M.gguf");
        assert_eq!(refs(&own), ["local:/x/link/M.gguf", "local:/m/b.gguf"]);
        // A link with another name: that name, in that chat only.
        let own = chat(&recent, &installed, "/x/Alias.gguf");
        assert_eq!(shown(&own)[0], ("Alias.gguf".to_owned(), None));
        assert_eq!(refs(&own), ["local:/x/Alias.gguf", "local:/m/b.gguf"]);
        // Installed and never used: the same, in its place by name.
        let own = chat(&[], &installed, "/x/link/M.gguf");
        assert_eq!(refs(&own), ["local:/m/b.gguf", "local:/x/link/M.gguf"]);
        assert!(!own[1].recent);
        // Folder hints are worked out on what that chat sees.
        let copies = strings(&["/y/models/M.gguf", "/x/real/M.gguf"]);
        let own = chat(&[], &copies, "/x/link/M.gguf");
        assert_eq!(
            shown(&own),
            [
                ("M.gguf".to_owned(), Some("x/link".to_owned())),
                ("M.gguf".to_owned(), Some("y/models".to_owned())),
            ]
        );

        // The loaded model's spelling comes first: loaded under the real path by another
        // chat, this chat is offered the model already loaded, not a restart under its link.
        let own = local_entries(
            &recent,
            &installed,
            Some("/x/real/M.gguf"),
            Some("/x/link/M.gguf"),
            PathRule::Unix,
            canonical,
        );
        assert_eq!(refs(&own), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);

        // A chat's file that is in neither list is not added; one that is gone changes nothing.
        let own = chat(&recent, &installed, "/elsewhere/n.gguf");
        assert_eq!(refs(&own), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);
        let gone = |p: &str| (!p.contains("link")).then(|| p.to_owned());
        let own = local_entries(
            &recent,
            &installed,
            None,
            Some("/x/link/M.gguf"),
            PathRule::Unix,
            gone,
        );
        assert_eq!(refs(&own), ["local:/x/real/M.gguf", "local:/m/b.gguf"]);

        // A Windows mapped drive typed in another case, whose network path is the one the file
        // system gives back and the one Installed lists.
        let unc = |p: &str| {
            Some(if PathRule::Windows.key(p).ends_with(r"\MODELS\M.GGUF") {
                r"\\server\share\models\M.gguf".to_owned()
            } else {
                p.to_owned()
            })
        };
        let recent = remembered(Vec::new(), r"z:\MODELS\m.gguf", PathRule::Windows, unc);
        assert_eq!(recent, strings(&[r"\\server\share\models\M.gguf"]));
        let installed = strings(&[r"\\server\share\models\M.gguf"]);
        let own = local_entries(
            &recent,
            &installed,
            None,
            Some(r"z:\MODELS\m.gguf"),
            PathRule::Windows,
            unc,
        );
        assert_eq!(shown(&own), [("m.gguf".to_owned(), None)]);
        assert_eq!(refs(&own), [r"local:z:\MODELS\m.gguf"]);
        let other = entries(&recent, &installed, PathRule::Windows, unc);
        assert_eq!(refs(&other), [r"local:\\server\share\models\M.gguf"]);
    }

    /// The row of Models → Installed for a file opened under another spelling (a link, a
    /// mapped drive, another case on Windows): its picture reader and saved facts follow the
    /// file, not the spelling. Of two rows for one file, the one with that very path, else
    /// the one spelled as its real path, else the first by path. Two paths are one file when
    /// they are the same text or two spellings of one existing file.
    #[test]
    fn the_installed_row_and_the_loaded_check_follow_the_file() {
        let canonical = |p: &str| {
            (!p.contains("gone")).then(|| {
                p.replace("/x/link/", "/x/real/")
                    .replace("/x/Alias.gguf", "/x/real/M.gguf")
            })
        };
        let row =
            |path: &str, rows: &[&str]| row_for(path, &strings(rows), PathRule::Unix, canonical);
        let rows = ["/m/b.gguf", "/x/real/M.gguf"];
        assert_eq!(row("/x/real/M.gguf", &rows), Some(1));
        assert_eq!(row("/x/link/M.gguf", &rows), Some(1));
        assert_eq!(row("/x/Alias.gguf", &rows), Some(1));
        assert_eq!(row("/m/c.gguf", &rows), None);
        assert_eq!(row("/x/gone/M.gguf", &rows), None);
        let rows = ["/x/link/M.gguf", "/x/real/M.gguf", "/x/Alias.gguf"];
        assert_eq!(row("/x/link/M.gguf", &rows), Some(0));
        assert_eq!(row("/x/Alias.gguf", &rows), Some(2));
        assert_eq!(row("/x/real/M.gguf", &rows), Some(1));
        assert_eq!(
            row("/x/real/M.gguf", &["/x/link/M.gguf", "/x/Alias.gguf"]),
            Some(1)
        );
        let rows = ["/x/link/M.gguf", "/x/real/M.gguf"];
        assert_eq!(row("/x/Alias.gguf", &rows), Some(1));
        // A row whose file is gone is found only by its own path.
        assert_eq!(row("/x/gone/M.gguf", &["/x/gone/M.gguf"]), Some(0));
        assert_eq!(row("/x/real/M.gguf", &["/x/gone/M.gguf"]), None);
        // Windows: letters in another case and either slash; Linux: case matters.
        let rows = strings(&[r"C:\Models\M.gguf"]);
        assert_eq!(
            row_for(r"c:/models/m.GGUF", &rows, PathRule::Windows, all_there),
            Some(0)
        );
        assert_eq!(
            row_for(r"c:/models/m.GGUF", &rows, PathRule::Unix, all_there),
            None
        );

        let same = |a: &str, b: &str| same_file_by(a, b, PathRule::Unix, canonical);
        assert!(same("/x/link/M.gguf", "/x/real/M.gguf"));
        assert!(same("/x/Alias.gguf", "/x/link/M.gguf"));
        assert!(same("/x/gone/a.gguf", "/x/gone/a.gguf"));
        assert!(!same("/m/b.gguf", "/x/real/M.gguf"));
        assert!(!same("/x/gone/M.gguf", "/x/real/M.gguf"));
        assert!(same_file_by(
            r"C:\M\a.gguf",
            r"c:/m/A.GGUF",
            PathRule::Windows,
            all_there
        ));
        assert!(same_file_by(
            "/M/a.gguf",
            "/m/A.gguf",
            PathRule::Mac,
            all_there
        ));
        assert!(!same_file_by(
            "/m/a.gguf",
            "/m/A.gguf",
            PathRule::Unix,
            all_there
        ));
    }

    /// Removing a model from Models → Installed forgets every spelling of its file; the rest of
    /// the list keeps its order.
    #[test]
    fn forgetting_drops_every_spelling_of_the_file() {
        let canonical = |p: &str| Some(p.replace("/link/", "/models/"));
        let out = forgotten(
            strings(&["/m/b.gguf", "/m/models/a.gguf", "/m/c.gguf"]),
            "/m/link/a.gguf",
            PathRule::Unix,
            canonical,
        );
        assert_eq!(out, strings(&["/m/b.gguf", "/m/c.gguf"]));
        let out = forgotten(
            strings(&[r"c:\models\X.gguf", r"C:\other\y.gguf"]),
            r"C:/Models/x.GGUF",
            PathRule::Windows,
            all_there,
        );
        assert_eq!(out, strings(&[r"C:\other\y.gguf"]));
        // A file that is gone is compared as written.
        let gone = |_: &str| None;
        let out = forgotten(
            strings(&["/m/a.gguf", "/m/b.gguf"]),
            "/m/a.gguf",
            PathRule::Unix,
            gone,
        );
        assert_eq!(out, strings(&["/m/b.gguf"]));
        let out = forgotten(
            strings(&["/m/a.gguf"]),
            "/m/z.gguf",
            PathRule::Unix,
            all_there,
        );
        assert_eq!(out, strings(&["/m/a.gguf"]));
    }

    /// The order every view reads: local files used recently, then the endpoints' models, then
    /// the installed models never used. The picker's two sections read as before; the first
    /// entries (the Welcome card, a new chat with nothing loaded) are the ones used last, as
    /// before installed models were listed. `recent` is sent only when true.
    #[test]
    fn recently_used_entries_are_marked_and_come_before_the_endpoints() {
        let local = entries(
            &strings(&["/m/used.gguf"]),
            &strings(&["/m/a-never.gguf", "/m/used.gguf"]),
            PathRule::Unix,
            all_there,
        );
        let endpoint = ModelOptionEntry::plain(ModelOptionDto {
            reference: "provider:1:remote-model".into(),
            label: "remote-model".into(),
            source: "provider".into(),
            context_length: Some(32768),
        });
        let out = arrange(local, [endpoint]);
        assert_eq!(
            refs(&out),
            [
                "local:/m/used.gguf",
                "provider:1:remote-model",
                "local:/m/a-never.gguf"
            ]
        );
        let json = serde_json::to_value(&out).unwrap();
        assert_eq!(json[0]["recent"], serde_json::json!(true));
        assert!(
            json[1].get("recent").is_none() && json[2].get("recent").is_none(),
            "{json}"
        );
        assert!(json[1].get("hint").is_none());
        // Nothing used yet and no endpoints: the installed models.
        let out = arrange(
            entries(&[], &strings(&["/m/a.gguf"]), PathRule::Unix, all_there),
            Vec::new(),
        );
        assert_eq!(refs(&out), ["local:/m/a.gguf"]);
    }

    /// A Hugging Face cache link (`snapshots/<rev>/x.gguf` pointing at `blobs/<sha>`): the
    /// file it points at has no `.gguf` name, and loading refuses such a path, so the link's
    /// own spelling is what is remembered. Other spellings of the file are still dropped.
    #[test]
    fn remembering_a_link_to_a_file_without_a_gguf_name_keeps_the_link() {
        let link = "/hf/snapshots/rev/Qwen-Q4_K_M.gguf";
        let canonical = |p: &str| {
            Some(if p == link || p == "/hf/blobs/3f2a9c0d1e" {
                "/hf/blobs/3f2a9c0d1e".to_owned()
            } else {
                p.to_owned()
            })
        };
        let out = remembered(
            strings(&["/hf/blobs/3f2a9c0d1e", "/m/b.gguf"]),
            link,
            PathRule::Unix,
            canonical,
        );
        assert_eq!(out, strings(&[link, "/m/b.gguf"]));
        let listed = entries(&out, &[], PathRule::Unix, canonical);
        assert_eq!(
            refs(&listed),
            [format!("local:{link}"), "local:/m/b.gguf".to_owned()]
        );
        assert_eq!(listed[0].option.label, "Qwen-Q4_K_M.gguf");
        // A real path that keeps a `.gguf` name, in any case, is still the one stored.
        let upper = |p: &str| Some(p.replace("/link/", "/models/").replace("a.gguf", "A.GGUF"));
        let out = remembered(Vec::new(), "/m/link/a.gguf", PathRule::Unix, upper);
        assert_eq!(out, strings(&["/m/models/A.GGUF"]));
        let dotfile = |_: &str| Some("/m/blobs/.gguf".to_owned());
        let out = remembered(Vec::new(), "/m/link/a.gguf", PathRule::Unix, dotfile);
        assert_eq!(out, strings(&["/m/link/a.gguf"]));
    }

    /// File names come from downloads and other programs; the label and the folder hint show
    /// every invisible or direction-changing character as a code (the picker's `visiblePath`
    /// does the same, so it changes nothing more), for every view that shows the list. The
    /// reference keeps the real path, so picking it loads that file.
    #[test]
    fn labels_and_hints_show_invisible_characters_as_codes() {
        let out = entries(
            &[],
            &strings(&[
                "/a/x\u{200B}y/evil\u{202E}fuug.Q4.gguf",
                "/b/z/evil\u{202E}fuug.Q4.gguf",
                "/c/tab\there\u{2066}.gguf",
            ]),
            PathRule::Unix,
            all_there,
        );
        assert_eq!(
            shown(&out),
            [
                (
                    "evil\\u{202E}fuug.Q4.gguf".to_owned(),
                    Some("a/x\\u{200B}y".to_owned())
                ),
                (
                    "evil\\u{202E}fuug.Q4.gguf".to_owned(),
                    Some("b/z".to_owned())
                ),
                ("tab\\u{0009}here\\u{2066}.gguf".to_owned(), None),
            ]
        );
        assert_eq!(
            out[0].option.reference,
            "local:/a/x\u{200B}y/evil\u{202E}fuug.Q4.gguf"
        );
        for (raw, shown) in [
            (
                "\u{0}\u{1F}\u{7F}\u{9F}\u{AD}\u{34F}\u{61C}",
                "\\u{0000}\\u{001F}\\u{007F}\\u{009F}\\u{00AD}\\u{034F}\\u{061C}",
            ),
            (
                "\u{115F}\u{1160}\u{17B4}\u{17B5}\u{180B}\u{180F}",
                "\\u{115F}\\u{1160}\\u{17B4}\\u{17B5}\\u{180B}\\u{180F}",
            ),
            (
                "\u{200F}\u{2028}\u{202A}\u{2060}\u{206F}\u{3164}",
                "\\u{200F}\\u{2028}\\u{202A}\\u{2060}\\u{206F}\\u{3164}",
            ),
            (
                "\u{FE00}\u{FE0F}\u{FEFF}\u{FFA0}\u{FFF9}\u{FFFB}",
                "\\u{FE00}\\u{FE0F}\\u{FEFF}\\u{FFA0}\\u{FFF9}\\u{FFFB}",
            ),
            (
                "\u{1BCA0}\u{1BCA3}\u{1D173}\u{1D17A}\u{E0001}\u{E0FFF}",
                "\\u{1BCA0}\\u{1BCA3}\\u{1D173}\\u{1D17A}\\u{E0001}\\u{E0FFF}",
            ),
            ("Straße é 模型 \\u{41} 🙂", "Straße é 模型 \\u{41} 🙂"),
        ] {
            assert_eq!(visible(raw), shown, "{raw:?}");
        }
    }

    /// The JSON the picker reads: the 0.0.4 fields as before, and `hint` only when there is one.
    #[test]
    fn entries_serialise_as_model_options_with_an_optional_hint() {
        let out = entries(
            &[],
            &strings(&["/a/b/m.gguf", "/c/d/m.gguf", "/c/d/n.gguf"]),
            PathRule::Unix,
            all_there,
        );
        let json = serde_json::to_value(&out).unwrap();
        assert_eq!(
            json,
            serde_json::json!([
                {"ref": "local:/a/b/m.gguf", "label": "m.gguf", "source": "local", "contextLength": null, "hint": "a/b"},
                {"ref": "local:/c/d/m.gguf", "label": "m.gguf", "source": "local", "contextLength": null, "hint": "c/d"},
                {"ref": "local:/c/d/n.gguf", "label": "n.gguf", "source": "local", "contextLength": null},
            ])
        );
    }

    // ---- With the real store and real files ----

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("model-options-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        // Its real path (on macOS the temporary folder is reached through a link).
        dunce::canonicalize(&d).unwrap()
    }

    async fn register(store: &store::Store, path: &std::path::Path) {
        store
            .upsert_model(store::ModelInput {
                path: path.to_string_lossy().into_owned(),
                repo: Some("someone/Model-GGUF".into()),
                file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
                size_bytes: 4,
                sha256: None,
                gguf_summary: serde_json::json!({}),
                source: store::ModelSource::Download,
            })
            .await
            .unwrap();
    }

    /// A finished download (a registered model that was never loaded) is listed; one whose
    /// file was deleted is not; old `recentLocalModels` data (a plain list of paths, with a
    /// file that is gone) still works and comes first.
    #[tokio::test]
    async fn the_store_lists_installed_models_and_recent_files() {
        let dir = temp_dir("store");
        let downloaded = dir.join("Downloaded.Q4_K_M.gguf");
        let opened = dir.join("opened.gguf");
        let deleted = dir.join("deleted.gguf");
        for f in [&downloaded, &opened, &deleted] {
            std::fs::write(f, b"GGUF").unwrap();
        }
        let store = store::Store::open_in_memory().unwrap();
        register(&store, &downloaded).await;
        register(&store, &deleted).await;
        std::fs::remove_file(&deleted).unwrap();
        store
            .set_setting(
                RECENT_LOCAL_MODELS,
                &serde_json::json!([opened, dir.join("gone.gguf")]),
            )
            .await
            .unwrap();

        let out = local_options(&store, None, None, false).await.unwrap();
        assert_eq!(
            refs(&out),
            [
                format!("local:{}", opened.display()),
                format!("local:{}", downloaded.display()),
            ]
        );
        assert_eq!(out[1].option.label, "Downloaded.Q4_K_M.gguf");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two spellings of one file through the real file system (`..`, and on Unix a link) are
    /// one entry, and remembering stores the canonical path once. The list shows the row
    /// spelled as the file's real path, except to the chat that names the file another way.
    #[tokio::test]
    async fn the_store_keys_files_by_their_canonical_path() {
        let dir = temp_dir("canon");
        std::fs::create_dir_all(dir.join("models")).unwrap();
        std::fs::create_dir_all(dir.join("other")).unwrap();
        let file = dir.join("models").join("m.gguf");
        std::fs::write(&file, b"GGUF").unwrap();
        let dotted = dir.join("other").join("..").join("models").join("m.gguf");
        let store = store::Store::open_in_memory().unwrap();
        register(&store, &file).await;

        remember(&store, &dotted.to_string_lossy()).await;
        remember(&store, &file.to_string_lossy()).await;
        let recent: Vec<String> = store
            .get_setting(RECENT_LOCAL_MODELS)
            .await
            .unwrap()
            .unwrap();
        let canonical = dunce::canonicalize(&file)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert_eq!(recent, vec![canonical.clone()]);

        // The spelling a chat names the file by: on Unix a link (registered too, as an
        // import of the link does), elsewhere `..`.
        let own = if cfg!(unix) {
            dir.join("link.gguf")
        } else {
            dotted.clone()
        };
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&file, &own).unwrap();
            register(&store, &own).await;
            remember(&store, &own.to_string_lossy()).await;
            let recent: Vec<String> = store
                .get_setting(RECENT_LOCAL_MODELS)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(recent, vec![canonical.clone()]);
        }
        let out = local_options(&store, None, None, false).await.unwrap();
        assert_eq!(out.len(), 1, "{:?}", refs(&out));
        assert_eq!(out[0].hint, None);
        // The row spelled as the file's real path, not the link's.
        assert_eq!(refs(&out), [format!("local:{}", file.display())]);
        assert_eq!(out[0].option.label, "m.gguf");
        // The chat that names it the other way sees that spelling, once.
        let own = own.to_string_lossy().into_owned();
        let out = local_options(&store, None, Some(&own), false)
            .await
            .unwrap();
        assert_eq!(refs(&out), [format!("local:{own}")]);
        // Its Installed row is found under any spelling: the row with that very path (the
        // link is a row too on Unix), else the one spelled as its real path. The spellings
        // are one file.
        let row = installed_row(&store, &dotted.to_string_lossy())
            .await
            .unwrap();
        assert_eq!(row.unwrap().path, file.to_string_lossy());
        let row = installed_row(&store, &own).await.unwrap().unwrap();
        let expected = if cfg!(unix) {
            own.clone()
        } else {
            file.to_string_lossy().into_owned()
        };
        assert_eq!(row.path, expected);
        assert!(same_file(&own, &file.to_string_lossy()));
        assert!(!same_file(&own, &dir.join("other").to_string_lossy()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The picture reader recorded with an installed model is found when the model is opened
    /// through a link with another name (Unix) or a `..` spelling, and no row is found for a
    /// file Installed does not have.
    #[tokio::test]
    async fn the_store_finds_the_installed_row_under_another_spelling() {
        let dir = temp_dir("row");
        std::fs::create_dir_all(dir.join("real")).unwrap();
        std::fs::create_dir_all(dir.join("opened")).unwrap();
        let file = dir.join("real").join("Vis-Q4_K_M.gguf");
        let lone = dir.join("real").join("Lone.gguf");
        std::fs::write(&file, b"GGUF").unwrap();
        std::fs::write(&lone, b"GGUF").unwrap();
        let store = store::Store::open_in_memory().unwrap();
        register(&store, &file).await;
        let dotted = dir
            .join("opened")
            .join("..")
            .join("real")
            .join("Vis-Q4_K_M.gguf");
        let mut spellings = vec![file.clone(), dotted];
        #[cfg(unix)]
        {
            let alias = dir.join("opened").join("Alias.gguf");
            std::os::unix::fs::symlink(&file, &alias).unwrap();
            spellings.push(alias);
        }
        for p in &spellings {
            let row = installed_row(&store, &p.to_string_lossy()).await.unwrap();
            assert_eq!(
                row.map(|r| r.path),
                Some(file.to_string_lossy().into_owned()),
                "{}",
                p.display()
            );
        }
        assert!(
            installed_row(&store, &lone.to_string_lossy())
                .await
                .unwrap()
                .is_none()
        );
        let gone = dir.join("real").join("gone.gguf");
        assert!(
            installed_row(&store, &gone.to_string_lossy())
                .await
                .unwrap()
                .is_none()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The Hugging Face cache through the real file system: a model opened through
    /// `snapshots/<rev>/x.gguf`, a link to `blobs/<sha>`, is remembered and listed by the
    /// link, whose name loading accepts.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_store_remembers_a_hub_cache_link_by_its_own_name() {
        let dir = temp_dir("hfcache");
        std::fs::create_dir_all(dir.join("blobs")).unwrap();
        std::fs::create_dir_all(dir.join("snapshots").join("rev")).unwrap();
        let blob = dir.join("blobs").join("3f2a9c0d1e");
        std::fs::write(&blob, b"GGUF").unwrap();
        let link = dir.join("snapshots").join("rev").join("Qwen-Q4_K_M.gguf");
        std::os::unix::fs::symlink("../../blobs/3f2a9c0d1e", &link).unwrap();
        let store = store::Store::open_in_memory().unwrap();
        remember(&store, &link.to_string_lossy()).await;
        let recent: Vec<String> = store
            .get_setting(RECENT_LOCAL_MODELS)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(recent, vec![link.to_string_lossy().into_owned()]);
        let out = local_options(&store, None, None, false).await.unwrap();
        assert_eq!(refs(&out), [format!("local:{}", link.display())]);
        assert_eq!(out[0].option.label, "Qwen-Q4_K_M.gguf");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An imported model (import also remembers it) removed from Models → Installed leaves
    /// the chat's model list; its file stays. A model loaded through a link is listed under
    /// the link while it is loaded, and after that to the chat that names it so.
    #[tokio::test]
    async fn the_store_forgets_a_removed_model_and_keeps_the_loaded_spelling() {
        let dir = temp_dir("forget");
        let file = dir.join("Imported.gguf");
        let other = dir.join("other.gguf");
        std::fs::write(&file, b"GGUF").unwrap();
        std::fs::write(&other, b"GGUF").unwrap();
        let store = store::Store::open_in_memory().unwrap();
        register(&store, &file).await;
        remember(&store, &other.to_string_lossy()).await;
        remember(&store, &file.to_string_lossy()).await;
        let model = store.list_models().await.unwrap().remove(0);
        store.delete_model(model.id).await.unwrap();
        forget(&store, &file.to_string_lossy()).await;
        let out = local_options(&store, None, None, false).await.unwrap();
        assert_eq!(refs(&out), [format!("local:{}", other.display())]);
        assert!(file.exists());
        // Forgetting a file that is not on the list writes nothing new.
        forget(&store, &file.to_string_lossy()).await;
        let recent: Vec<String> = store
            .get_setting(RECENT_LOCAL_MODELS)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(recent, vec![other.to_string_lossy().into_owned()]);

        #[cfg(unix)]
        {
            let link = dir.join("link.gguf");
            std::os::unix::fs::symlink(&other, &link).unwrap();
            let link = link.to_string_lossy().into_owned();
            remember(&store, &link).await;
            let out = local_options(&store, Some(&link), None, false)
                .await
                .unwrap();
            assert_eq!(refs(&out), [format!("local:{link}")]);
            let out = local_options(&store, None, None, false).await.unwrap();
            assert_eq!(refs(&out), [format!("local:{}", other.display())]);
            // Not loaded any more: the chat that names it by the link still sees the link.
            let out = local_options(&store, None, Some(&link), false)
                .await
                .unwrap();
            assert_eq!(refs(&out), [format!("local:{link}")]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A stored list that cannot be read never hides the installed models.
    #[tokio::test]
    async fn an_unreadable_recent_list_still_lists_installed_models() {
        let dir = temp_dir("bad");
        let file = dir.join("m.gguf");
        std::fs::write(&file, b"GGUF").unwrap();
        let store = store::Store::open_in_memory().unwrap();
        register(&store, &file).await;
        store
            .set_setting(RECENT_LOCAL_MODELS, &serde_json::json!({"not": "a list"}))
            .await
            .unwrap();
        let out = local_options(&store, None, None, false).await.unwrap();
        assert_eq!(refs(&out), [format!("local:{}", file.display())]);
        remember(&store, &file.to_string_lossy()).await;
        let recent: Vec<String> = store
            .get_setting(RECENT_LOCAL_MODELS)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(recent.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
