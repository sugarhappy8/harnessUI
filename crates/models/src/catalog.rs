//! The curated model catalog (`catalog/models.json`, ARCHITECTURE.md 11): per memory
//! tier, a ranked list of models with pinned commits, files, sizes and SHA-256.
//!
//! No model name appears in code; everything comes from the JSON. A newer catalog is
//! accepted only if its minisign signature verifies against the updater's public key,
//! it is not made for a newer app than this one (`minAppVersion`, 0.5.0), and its
//! sequence number is higher than the current one.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::files::RepoFile;
use crate::hf::{validate_repo_id, validate_repo_path};

/// The catalog shipped with the app.
pub const BUNDLED: &str = include_str!("../../../catalog/models.json");

/// Memory assumed for KV cache and compute buffers at the recommended context
/// when an entry has no measured figure.
pub const UNMEASURED_ALLOWANCE_BYTES: u64 = 1_500_000_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub schema_version: u32,
    pub sequence: u64,
    pub generated: String,
    #[serde(default)]
    pub note: Option<String>,
    /// 0.5.0: the oldest harnessUI the catalog is for, as three numbers (`0.6.0`); none for
    /// any. A downloaded catalog that names a newer app than the one running, or something
    /// that is not a version, is refused ([`verify_refresh`]). Builds before 0.5.0 ignore
    /// the key. Set only when a change needs a newer app, and in the bundled catalog never
    /// above the release it ships in (OD-20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_app_version: Option<String>,
    /// Keyed by memory size in GB ("8", "12", …).
    pub tiers: BTreeMap<String, Tier>,
    pub models: BTreeMap<String, Entry>,

    // ---- 0.1.0 Studio: picture and video models, read by `gen_catalog`. Kept as raw
    // JSON so that one bad entry never fails the chat catalog (and older parsers, which
    // ignore unknown keys, still read the file). A value that is not an object is left
    // out when read, with a warning in the log; none of the three is written back when
    // empty.
    /// Picture and video entries by id.
    #[serde(
        default,
        deserialize_with = "generators_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub generators: BTreeMap<String, serde_json::Value>,
    /// Recommended entry ids per kind and memory size in GB, best first.
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub generator_tiers: serde_json::Value,
    /// The known-good record of each picture and video family, by family id.
    #[serde(
        default,
        deserialize_with = "families_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub generator_families: BTreeMap<String, serde_json::Value>,

    // ---- 0.2.0 Studio: read by `sd::companions`, raw for the same reasons.
    /// Shared extra files (text encoders, decoders, CLIP vision), their licences and the
    /// default per version and recipe.
    #[serde(
        default,
        deserialize_with = "companions_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub companions: BTreeMap<String, serde_json::Value>,

    // ---- 0.3.0 Voice: read by `voice::voice_catalog`, raw for the same reasons. Builds
    // before 0.3.0 ignore the key, so adding it did not raise `sequence`.
    /// Suggested voice models by id.
    #[serde(
        default,
        deserialize_with = "voices_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub voices: BTreeMap<String, serde_json::Value>,

    // ---- 0.4.0 speaking instead of typing: read by `dictate::dictate_catalog`, raw for the
    // same reasons. Builds before 0.4.0 ignore the key, so adding it did not raise `sequence`.
    /// Speech-to-text models by id.
    #[serde(
        default,
        deserialize_with = "dictation_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub dictation: BTreeMap<String, serde_json::Value>,

    // ---- 0.6.5 Ask my folder (C1.4b): read by `embed::embed_catalog` and
    // `embed::reranker_catalog`, raw so older builds ignore them and one bad entry never
    // fails the rest of the catalog.
    /// Local embedding models for Settings → Library, by id.
    #[serde(
        default,
        deserialize_with = "embedding_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub embedding: BTreeMap<String, serde_json::Value>,
    /// Optional local reranker models for Settings → Library, by id.
    #[serde(
        default,
        deserialize_with = "reranker_or_empty",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub reranker: BTreeMap<String, serde_json::Value>,
}

fn generators_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "generators")
}

fn families_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "generatorFamilies")
}

fn companions_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "companions")
}

fn voices_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "voices")
}

fn dictation_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "dictation")
}

fn embedding_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "embedding")
}

fn reranker_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    object_or_empty(d, "reranker")
}

/// Reads the catalog's `key` as a map of raw values. Anything but an object (a malformed
/// signed catalog) is an empty map, so the chat models still read, and a warning naming
/// `key` is logged.
fn object_or_empty<'de, D: serde::Deserializer<'de>>(
    d: D,
    key: &str,
) -> Result<BTreeMap<String, serde_json::Value>, D::Error> {
    use serde_json::Value;
    let found = match Value::deserialize(d)? {
        Value::Object(map) => return Ok(map.into_iter().collect()),
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Array(_) => "a list",
    };
    tracing::warn!(
        key,
        found,
        "the catalog's {key} is not an object, so it is read as empty"
    );
    Ok(BTreeMap::new())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
    pub recommended_ctx: u64,
    /// Model ids, best first.
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct License {
    pub spdx: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

/// When and where an entry last passed the catalog test (section 17).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tested {
    pub llama_build: String,
    pub date: String,
    #[serde(default)]
    pub hardware: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub repo: String,
    /// 40-hex commit; `/resolve/<commit>/<file>` is immutable.
    pub revision: String,
    /// In order, so split models work.
    pub files: Vec<RepoFile>,
    #[serde(default)]
    pub mmproj: Option<RepoFile>,
    /// [0.5.0 D1.4a] Optional MTP speed-up file (`mtp-*.gguf`) offered when Faster replies is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speedup: Option<RepoFile>,
    pub quant: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    pub license: License,
    #[serde(default)]
    pub gated: bool,
    /// [0.6.0 C17] Sampling recommendations from the model card (temperature): shown as the
    /// maker's recommendation, never sent automatically.
    #[serde(default)]
    pub sampling: BTreeMap<String, serde_json::Value>,
    /// Oldest llama.cpp build known to run the model.
    #[serde(default)]
    pub min_llama_build: Option<String>,
    #[serde(default)]
    pub tested: Option<Tested>,
    /// Measured memory at the tier's recommended context, in bytes.
    #[serde(default)]
    pub memory_at_recommended_ctx: Option<u64>,

    // ---- 0.0.6 item 4 (comparison): all optional, so older catalogs still read and
    // older parsers (which ignore unknown fields) still read newer catalogs. What a
    // model is good at comes only from the publisher's own model card (D6).
    /// A verbatim quote of at most two sentences from the publisher's model card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Keys from [`GOOD_AT`], each backed by a phrase on the publisher's card. Unknown
    /// keys (and anything that is not a string) are dropped when read, never an error.
    #[serde(
        default,
        deserialize_with = "good_at_keys",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub good_at: Vec<String>,
    /// Parameters, in units (9 billion is 9000000000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameters: Option<u64>,
    /// For a mixture of experts: the parameters used at a time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_parameters: Option<u64>,
    /// Who made the model (not who converted it to GGUF).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
    /// Language codes from the publisher's card (`en`, `fr`, or `multilingual`). A single
    /// string is read as a list of one; anything that is not a string is dropped.
    #[serde(
        default,
        deserialize_with = "string_list",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub languages: Vec<String>,
    /// Release date, `YYYY-MM-DD` or `YYYY-MM` (see [`Entry::released_date`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released: Option<String>,
    /// The publisher's model card on huggingface.co that `summary` and `goodAt` come
    /// from (see [`Entry::source_repo`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// [0.6.5 E9.2] How this model writes computer-use click coordinates, when measured.
    /// Read leniently: missing, null, non-string or unknown values become `None` without
    /// failing the catalog.
    #[serde(
        default,
        deserialize_with = "lenient_click_convention",
        skip_serializing_if = "Option::is_none"
    )]
    pub click_convention: Option<ClickConvention>,
}

/// [0.6.5 E9.2] Coordinate convention stored on a catalog entry for computer use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClickConvention {
    Pixels,
    Grid1000,
    Box1000,
    Box1000Yx,
}

fn lenient_click_convention<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<ClickConvention>, D::Error> {
    let val = serde_json::Value::deserialize(d)?;
    let Some(s) = val.as_str() else {
        return Ok(None);
    };
    Ok(match s {
        "pixels" => Some(ClickConvention::Pixels),
        "grid1000" => Some(ClickConvention::Grid1000),
        "box1000" => Some(ClickConvention::Box1000),
        "box1000Yx" | "box1000yx" => Some(ClickConvention::Box1000Yx),
        _ => None,
    })
}

/// What a model can be "good at" (0.0.6 item 4), in the order the specification lists
/// them. The webview has a phrase for each (`src/lib/abilities.ts`).
pub const GOOD_AT: [&str; 10] = [
    "chat",
    "writing",
    "coding",
    "reasoning",
    "math",
    "tools",
    "images",
    "long-documents",
    "languages",
    "speed",
];

/// Reads `goodAt` leniently: the known keys of a list, once each, in the order given.
fn good_at_keys<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let mut out: Vec<String> = Vec::new();
    for key in strings_of(&v) {
        if GOOD_AT.contains(&key) && !out.iter().any(|k| k == key) {
            out.push(key.to_string());
        }
    }
    Ok(out)
}

/// Reads a string or a list of strings; other values are dropped.
fn string_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(strings_of(&v).map(str::to_string).collect())
}

fn strings_of(v: &serde_json::Value) -> impl Iterator<Item = &str> {
    let items: Vec<&serde_json::Value> = match v {
        serde_json::Value::Array(a) => a.iter().collect(),
        other => vec![other],
    };
    items.into_iter().filter_map(serde_json::Value::as_str)
}

impl Entry {
    /// The `owner/name` of the publisher's model card, when `source` is an https link
    /// to a repository page on huggingface.co; `None` otherwise (the link is not shown).
    pub fn source_repo(&self) -> Option<String> {
        let url = reqwest::Url::parse(self.source.as_deref()?.trim()).ok()?;
        if url.scheme() != "https"
            || url.host_str() != Some("huggingface.co")
            || url.port().is_some()
            || !url.username().is_empty()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        let path = url.path().trim_matches('/');
        validate_repo_id(path).ok()?;
        Some(path.to_string())
    }

    /// The publisher's model card link, only when [`Self::source_repo`] accepts it.
    pub fn source_url(&self) -> Option<String> {
        self.source_repo()
            .map(|repo| format!("https://huggingface.co/{repo}"))
    }

    /// `released` when it is a date the app can show (`YYYY-MM-DD` or `YYYY-MM`).
    pub fn released_date(&self) -> Option<&str> {
        let r = self.released.as_deref()?.trim();
        let b = r.as_bytes();
        let digits = |range: std::ops::Range<usize>| b[range].iter().all(u8::is_ascii_digit);
        let month_ok = |m: &[u8]| matches!(m, [b'0', b'1'..=b'9'] | [b'1', b'0'..=b'2']);
        let ok = match b.len() {
            7 => digits(0..4) && b[4] == b'-' && month_ok(&b[5..7]),
            10 => {
                digits(0..4)
                    && b[4] == b'-'
                    && month_ok(&b[5..7])
                    && b[7] == b'-'
                    && digits(8..10)
                    && (b"01".as_slice()..=b"31".as_slice()).contains(&&b[8..10])
            }
            _ => false,
        };
        ok.then_some(r)
    }

    /// `active_parameters` only when it is smaller than `parameters` (a mixture of
    /// experts); a value that cannot be right is not shown.
    pub fn active_parameters_checked(&self) -> Option<u64> {
        let active = self.active_parameters?;
        match self.parameters {
            Some(total) if active > 0 && active < total => Some(active),
            _ => None,
        }
    }

    pub fn weights_bytes(&self) -> u64 {
        self.files
            .iter()
            .map(|f| f.size)
            .fold(0u64, u64::saturating_add)
    }
    pub fn total_bytes(&self) -> u64 {
        self.weights_bytes()
            .saturating_add(self.mmproj.as_ref().map_or(0, |m| m.size))
    }
    /// Memory needed at the recommended context: measured, or files + allowance.
    pub fn memory_needed(&self) -> u64 {
        self.memory_at_recommended_ctx
            .unwrap_or_else(|| self.total_bytes() + UNMEASURED_ALLOWANCE_BYTES)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("the catalog is not valid JSON: {0}")]
    Parse(String),
    #[error("the catalog is invalid: {0}")]
    Invalid(String),
    #[error("the catalog signature does not verify")]
    BadSignature,
    #[error("the downloaded catalog is not newer than the current one")]
    NotNewer,
    #[error("no updater key is configured, so catalogs cannot be verified")]
    NoKey,
    /// The catalog's `minAppVersion` (given here) is newer than this app.
    #[error("the catalog needs harnessUI {0} or newer")]
    NeedsNewerApp(String),
}

/// Whether `s` is exactly `len` lowercase hex digits.
pub(crate) fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl Catalog {
    pub fn parse(json: &str) -> Result<Self, CatalogError> {
        let c: Catalog =
            serde_json::from_str(json).map_err(|e| CatalogError::Parse(e.to_string()))?;
        c.validate()?;
        Ok(c)
    }

    pub fn bundled() -> Self {
        Self::parse(BUNDLED).expect("the bundled catalog is checked by a unit test")
    }

    fn validate(&self) -> Result<(), CatalogError> {
        let bad = |m: String| Err(CatalogError::Invalid(m));
        if self.schema_version != 1 {
            return bad(format!(
                "unsupported schema version {}",
                self.schema_version
            ));
        }
        for (id, e) in &self.models {
            if validate_repo_id(&e.repo).is_err() {
                return bad(format!("{id}: bad repo"));
            }
            if !is_hex(&e.revision, 40) {
                return bad(format!("{id}: revision must be a 40-hex commit"));
            }
            if e.files.is_empty() {
                return bad(format!("{id}: no files"));
            }
            for f in e
                .files
                .iter()
                .chain(e.mmproj.iter())
                .chain(e.speedup.iter())
            {
                if validate_repo_path(&f.path).is_err()
                    || !f.path.to_ascii_lowercase().ends_with(".gguf")
                {
                    return bad(format!("{id}: bad file path {}", f.path));
                }
                if !f.sha256.as_deref().is_some_and(|s| is_hex(s, 64)) {
                    return bad(format!("{id}: {} needs a lowercase SHA-256", f.path));
                }
                if f.size == 0 {
                    return bad(format!("{id}: {} has no size", f.path));
                }
            }
            if let Some(speedup) = &e.speedup
                && !crate::files::is_speedup(&speedup.path)
            {
                return bad(format!(
                    "{id}: speedup {} must be an mtp-*.gguf file",
                    speedup.path
                ));
            }
        }
        for (tier, t) in &self.tiers {
            if tier.parse::<u64>().is_err() {
                return bad(format!("tier {tier} is not a number of GB"));
            }
            for id in &t.models {
                if !self.models.contains_key(id) {
                    return bad(format!("tier {tier} lists unknown model {id}"));
                }
            }
        }
        Ok(())
    }

    /// Tiers in ascending order of memory, as (GB, tier).
    pub fn tiers_ascending(&self) -> Vec<(u64, &Tier)> {
        let mut v: Vec<(u64, &Tier)> = self
            .tiers
            .iter()
            .filter_map(|(k, t)| k.parse::<u64>().ok().map(|gb| (gb, t)))
            .collect();
        v.sort_by_key(|(gb, _)| *gb);
        v
    }
}

/// One suggestion for the first-run screen.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub id: String,
    pub tier_gb: u64,
    pub recommended_ctx: u64,
    pub fits: bool,
    pub tested: bool,
    pub memory_needed: u64,
}

/// What first run offers on hardware with `usable_bytes` for the model.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FirstRunPick {
    /// The automatic pick: the highest-ranked *tested* entry that fits. `None` when
    /// nothing tested fits; the UI then lists `suggestions` without preselecting.
    pub pick: Option<String>,
    /// Every entry from the largest tier that has a fitting model downward, best first.
    pub suggestions: Vec<Suggestion>,
}

/// First-run choice (ARCHITECTURE.md 11): the highest-ranked tested entry that is
/// green on the detected hardware. Hardware above the largest tested tier gets the
/// largest tested entry; an untested entry is never picked automatically.
pub fn first_run(catalog: &Catalog, usable_bytes: u64) -> FirstRunPick {
    let mut suggestions = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (gb, tier) in catalog.tiers_ascending().into_iter().rev() {
        for id in &tier.models {
            let Some(e) = catalog.models.get(id) else {
                continue;
            };
            if !seen.insert(id.clone()) {
                continue;
            }
            let needed = e.memory_needed();
            suggestions.push(Suggestion {
                id: id.clone(),
                tier_gb: gb,
                recommended_ctx: tier.recommended_ctx,
                fits: needed + crate::fit::SPARE_BYTES <= usable_bytes,
                tested: e.tested.is_some(),
                memory_needed: needed,
            });
        }
    }
    let pick = suggestions
        .iter()
        .find(|s| s.fits && s.tested)
        .map(|s| s.id.clone());
    // Keep the fitting entries (best first), then the rest for "show all".
    suggestions.sort_by_key(|s| !s.fits);
    FirstRunPick { pick, suggestions }
}

/// Verifies a downloaded catalog with the updater key, checks that it is not made for a
/// newer app than `app_version` (this one's), and that it is newer. `public_key` is the
/// minisign public key as Tauri's updater stores it (the base64 of the key file) or the
/// key file text itself.
pub fn verify_refresh(
    json: &str,
    signature: &str,
    public_key: Option<&str>,
    current_sequence: u64,
    app_version: &str,
) -> Result<Catalog, CatalogError> {
    let key_text = public_key
        .filter(|k| !k.trim().is_empty())
        .ok_or(CatalogError::NoKey)?;
    let pk = decode_public_key(key_text).ok_or(CatalogError::BadSignature)?;
    let sig_text = decode_maybe_base64(signature);
    let sig =
        minisign_verify::Signature::decode(&sig_text).map_err(|_| CatalogError::BadSignature)?;
    pk.verify(json.as_bytes(), &sig, false)
        .map_err(|_| CatalogError::BadSignature)?;
    // Nothing in the bytes was read before this line. What app they are for is read first,
    // on its own: a catalog made for a newer app may be one this app cannot read in other
    // ways too (a newer schema), and the newer app is what the person can do something about.
    check_needs(json, app_version)?;
    let catalog = Catalog::parse(json)?;
    if catalog.sequence <= current_sequence {
        return Err(CatalogError::NotNewer);
    }
    Ok(catalog)
}

/// A version as harnessUI numbers its releases: exactly three numbers, `MAJOR.MINOR.PATCH`,
/// each plain ASCII digits without a leading zero (semver's core version). Anything else (a
/// `v`, a space, a fourth number, a pre-release or build suffix) is not one.
fn version_numbers(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !digits || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

/// Whether an app of version `app_version` may use a catalog whose `minAppVersion` is `min`:
/// the two compared number by number. A `min` that is not a version is a refusal
/// (`Invalid`), never ignored, because ignoring it would turn the guard off; so is an
/// `app_version` that is not one (a test holds this build's to be one).
fn check_min_app_version(min: &str, app_version: &str) -> Result<(), CatalogError> {
    let needed = version_numbers(min).ok_or_else(|| {
        CatalogError::Invalid(format!(
            "minAppVersion {} is not a version like 1.2.3",
            quoted(min)
        ))
    })?;
    let running = version_numbers(app_version).ok_or_else(|| {
        CatalogError::Invalid(format!(
            "this app's version {} cannot be compared with minAppVersion",
            quoted(app_version)
        ))
    })?;
    if needed > running {
        return Err(CatalogError::NeedsNewerApp(min.to_string()));
    }
    Ok(())
}

/// `text` as a log may show it: quoted with its control characters escaped, and cut after 40
/// characters. A catalog's text is signed, but it is still not written to the log raw.
fn quoted(text: &str) -> String {
    const MOST: usize = 40;
    let start: String = text.chars().take(MOST).collect();
    let more = if text.chars().nth(MOST).is_some() {
        "..."
    } else {
        ""
    };
    format!("{start:?}{more}")
}

/// The one key of a catalog that is read before the rest (see [`verify_refresh`]).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Needs {
    /// Raw, so that a value that is not text is refused here rather than read as none.
    #[serde(default)]
    min_app_version: Option<serde_json::Value>,
}

/// [`check_min_app_version`] on the `minAppVersion` of the catalog `json`, read on its own:
/// left out or `null` is none, and anything but text is a refusal. Only ever called on bytes
/// whose signature has verified.
fn check_needs(json: &str, app_version: &str) -> Result<(), CatalogError> {
    let needs: Needs =
        serde_json::from_str(json).map_err(|e| CatalogError::Parse(e.to_string()))?;
    match needs.min_app_version {
        None => Ok(()),
        Some(serde_json::Value::String(min)) => check_min_app_version(&min, app_version),
        Some(_) => Err(CatalogError::Invalid("minAppVersion is not text".into())),
    }
}

impl Catalog {
    /// Whether an app of version `app_version` may use this catalog: it names no newer app,
    /// and what it names is a version. [`verify_refresh`] holds a download to the same rule;
    /// this is for a catalog read back later (a stored copy that another build kept).
    pub fn check_app_version(&self, app_version: &str) -> Result<(), CatalogError> {
        match &self.min_app_version {
            Some(min) => check_min_app_version(min, app_version),
            None => Ok(()),
        }
    }
}

/// Tauri stores keys and signatures base64-encoded; accept both forms.
fn decode_maybe_base64(text: &str) -> String {
    use base64::Engine;
    let t = text.trim();
    if t.starts_with("untrusted comment:") {
        return t.to_string();
    }
    base64::engine::general_purpose::STANDARD
        .decode(t)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .unwrap_or_else(|| t.to_string())
}

fn decode_public_key(text: &str) -> Option<minisign_verify::PublicKey> {
    let t = decode_maybe_base64(text);
    if t.starts_with("untrusted comment:") {
        minisign_verify::PublicKey::decode(&t).ok()
    } else {
        minisign_verify::PublicKey::from_base64(t.trim()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    #[test]
    fn bundled_catalog_is_valid() {
        let c = Catalog::bundled();
        assert!(c.sequence >= 1);
        assert!(!c.tiers.is_empty());
        for t in c.tiers.values() {
            assert!(!t.models.is_empty());
        }
    }

    #[test]
    fn untested_entries_are_never_picked() {
        let c = Catalog::bundled();
        let r = first_run(&c, 64 * GB);
        if c.models.values().all(|e| e.tested.is_none()) {
            assert_eq!(r.pick, None);
        }
        assert!(r.suggestions.iter().any(|s| s.fits));
    }

    fn with_tested(mut c: Catalog, ids: &[&str]) -> Catalog {
        for id in ids {
            c.models.get_mut(*id).unwrap().tested = Some(Tested {
                llama_build: "b12110".into(),
                date: "2026-11-10".into(),
                hardware: None,
            });
        }
        c
    }

    #[test]
    fn picks_highest_ranked_tested_entry_that_fits() {
        let c = Catalog::bundled();
        let small_tier = c.tiers_ascending()[0].1.models.clone();
        let all: Vec<String> = c.models.keys().cloned().collect();
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        let c = with_tested(c, &refs);
        // Lots of memory: the first entry of the largest tier.
        let big = first_run(&c, 200 * GB);
        let largest = c.tiers_ascending().last().unwrap().1.models[0].clone();
        assert_eq!(big.pick.as_deref(), Some(largest.as_str()));
        // Little memory: something from the smallest tier that fits.
        let r = first_run(&c, 6 * GB);
        let pick = r.pick.unwrap();
        assert!(small_tier.contains(&pick), "{pick}");
        assert!(c.models[&pick].memory_needed() + crate::fit::SPARE_BYTES <= 6 * GB);
        // Nothing fits.
        assert_eq!(first_run(&c, GB).pick, None);
    }

    #[test]
    fn rejects_bad_catalogs() {
        let mut v: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        let first = v["models"]
            .as_object()
            .unwrap()
            .keys()
            .next()
            .unwrap()
            .clone();
        v["models"][&first]["revision"] = "main".into();
        assert!(Catalog::parse(&v.to_string()).is_err());
        let mut v: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        v["models"][&first]["files"][0]["path"] = "../x.gguf".into();
        assert!(Catalog::parse(&v.to_string()).is_err());
        let mut v: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        v["tiers"]["8"]["models"][0] = "missing".into();
        assert!(Catalog::parse(&v.to_string()).is_err());
    }

    // A minisign key pair and signature made for this test only (see
    // tests/fixtures/catalog/README.md); not the release key.
    const TEST_PUBKEY: &str = include_str!("../tests/fixtures/catalog/test.pub");
    const TEST_CATALOG: &str = include_str!("../tests/fixtures/catalog/models.json");
    const TEST_SIG: &str = include_str!("../tests/fixtures/catalog/models.json.minisig");

    /// The version of this build: the workspace's, which the app crate shares.
    const THIS_BUILD: &str = env!("CARGO_PKG_VERSION");

    #[test]
    fn refresh_accepts_a_signed_newer_catalog() {
        let c = verify_refresh(TEST_CATALOG, TEST_SIG, Some(TEST_PUBKEY), 1, THIS_BUILD).unwrap();
        assert_eq!(c.sequence, 2);
        // Tauri-style base64 forms work too.
        use base64::Engine;
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        assert!(
            verify_refresh(
                TEST_CATALOG,
                &b64(TEST_SIG),
                Some(&b64(TEST_PUBKEY)),
                1,
                THIS_BUILD
            )
            .is_ok()
        );
    }

    // ---- 0.0.6 item 4: comparison fields ---------------------------------------------

    /// A catalog with the comparison fields (made-up names and numbers).
    const COMPARE_CATALOG: &str = include_str!("../tests/fixtures/catalog/compare-fields.json");

    #[test]
    fn new_fields_are_read() {
        let c = Catalog::parse(COMPARE_CATALOG).unwrap();
        let e = &c.models["sample-7b-q4km"];
        assert_eq!(
            e.summary.as_deref(),
            Some(
                "Sample 7B is a small model made for testing. It answers questions and writes code."
            )
        );
        assert_eq!(e.parameters, Some(7_000_000_000));
        assert_eq!(e.active_parameters, None);
        assert_eq!(e.publisher.as_deref(), Some("Example Labs"));
        assert_eq!(e.languages, ["en", "fr"]);
        assert_eq!(e.released_date(), Some("2026-03"));
        assert_eq!(e.source_repo().as_deref(), Some("example-labs/Sample-7B"));
        assert_eq!(
            e.source_url().as_deref(),
            Some("https://huggingface.co/example-labs/Sample-7B")
        );

        let moe = &c.models["sample-moe-q4km"];
        assert_eq!(moe.active_parameters_checked(), Some(3_000_000_000));
        assert_eq!(moe.released_date(), Some("2026-05-02"));
        // A single string is a list of one.
        assert_eq!(moe.languages, ["multilingual"]);
        assert_eq!(moe.license.name.as_deref(), Some("Example Model License"));
    }

    /// `goodAt` keeps the known keys once each, in order, and drops the rest without
    /// rejecting the catalog.
    #[test]
    fn good_at_vocabulary() {
        let c = Catalog::parse(COMPARE_CATALOG).unwrap();
        assert_eq!(
            c.models["sample-7b-q4km"].good_at,
            ["chat", "coding", "long-documents"]
        );
        assert_eq!(
            c.models["sample-moe-q4km"].good_at,
            ["reasoning", "math", "speed"]
        );
        assert!(c.models["sample-plain-q8"].good_at.is_empty());
        // Every key of the vocabulary is accepted; a lone string, an object or null
        // are not lists of keys but do not break the catalog.
        let mut v: serde_json::Value = serde_json::from_str(COMPARE_CATALOG).unwrap();
        v["models"]["sample-plain-q8"]["goodAt"] = serde_json::json!(GOOD_AT);
        let c = Catalog::parse(&v.to_string()).unwrap();
        assert_eq!(c.models["sample-plain-q8"].good_at, GOOD_AT);
        for odd in [
            serde_json::json!("coding"),
            serde_json::json!({"coding": true}),
            serde_json::Value::Null,
        ] {
            v["models"]["sample-plain-q8"]["goodAt"] = odd.clone();
            let c = Catalog::parse(&v.to_string()).unwrap();
            let keys = &c.models["sample-plain-q8"].good_at;
            assert!(keys.is_empty() || keys == &["coding"], "{odd}: {keys:?}");
        }
    }

    /// Values the app cannot show are left out at use, never a reason to reject the
    /// catalog (a bundled catalog that did not parse would stop the app).
    #[test]
    fn unusable_values_are_left_out() {
        let c = Catalog::parse(COMPARE_CATALOG).unwrap();
        let plain = &c.models["sample-plain-q8"];
        assert_eq!(plain.source_repo(), None, "http and another host");
        assert_eq!(plain.source_url(), None);
        assert_eq!(plain.released_date(), None);
        assert_eq!(
            plain.active_parameters_checked(),
            None,
            "more than the total"
        );
        let with = |source: &str| Entry {
            source: Some(source.into()),
            ..plain.clone()
        };
        for bad in [
            "https://huggingface.co/",
            "https://huggingface.co/only-owner",
            "https://huggingface.co/a/b/tree/main",
            "https://huggingface.co.evil.example/a/b",
            "https://user@huggingface.co/a/b",
            "https://huggingface.co:8443/a/b",
            "https://huggingface.co/a/b?x=1",
            "https://huggingface.co/a/..",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(with(bad).source_repo(), None, "{bad}");
        }
        assert_eq!(
            with("https://huggingface.co/a-b/c.d_e/")
                .source_repo()
                .as_deref(),
            Some("a-b/c.d_e")
        );
        let on = |released: &str| Entry {
            released: Some(released.into()),
            ..plain.clone()
        };
        for good in ["2026-01", "2026-12", "2026-02-28", "2025-10-31"] {
            assert_eq!(on(good).released_date(), Some(good));
        }
        for bad in [
            "2026-13",
            "2026-00",
            "2026-1",
            "2026-01-32",
            "2026-01-00",
            "26-01",
        ] {
            assert_eq!(on(bad).released_date(), None, "{bad}");
        }
    }

    /// The catalog as 0.0.5 parsed it, field for field (no `deny_unknown_fields`, as
    /// then): a 0.0.5 app reading a 0.0.6 catalog ignores the new fields.
    mod v005 {
        #![allow(dead_code)]
        use std::collections::BTreeMap;

        #[derive(Debug, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Catalog {
            pub schema_version: u32,
            pub sequence: u64,
            pub generated: String,
            #[serde(default)]
            pub note: Option<String>,
            pub tiers: BTreeMap<String, Tier>,
            pub models: BTreeMap<String, Entry>,
        }
        #[derive(Debug, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Tier {
            pub recommended_ctx: u64,
            pub models: Vec<String>,
        }
        #[derive(Debug, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct License {
            pub spdx: String,
            #[serde(default)]
            pub name: Option<String>,
            #[serde(default)]
            pub url: Option<String>,
        }
        #[derive(Debug, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Tested {
            pub llama_build: String,
            pub date: String,
            #[serde(default)]
            pub hardware: Option<String>,
        }
        #[derive(Debug, serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        pub struct Entry {
            pub name: String,
            pub repo: String,
            pub revision: String,
            pub files: Vec<crate::files::RepoFile>,
            #[serde(default)]
            pub mmproj: Option<crate::files::RepoFile>,
            pub quant: String,
            #[serde(default)]
            pub capabilities: Vec<String>,
            pub license: License,
            #[serde(default)]
            pub gated: bool,
            #[serde(default)]
            pub sampling: BTreeMap<String, serde_json::Value>,
            #[serde(default)]
            pub min_llama_build: Option<String>,
            #[serde(default)]
            pub tested: Option<Tested>,
            #[serde(default)]
            pub memory_at_recommended_ctx: Option<u64>,
        }
    }

    #[test]
    fn an_older_parser_reads_a_catalog_with_the_new_fields() {
        let old: v005::Catalog = serde_json::from_str(COMPARE_CATALOG).unwrap();
        assert_eq!(old.schema_version, 1);
        assert_eq!(old.sequence, 2);
        assert_eq!(old.models.len(), 3);
        let e = &old.models["sample-moe-q4km"];
        assert_eq!(e.files.len(), 2);
        assert_eq!(e.license.spdx, "other");
        assert_eq!(old.tiers["24"].models, ["sample-moe-q4km"]);
        assert_eq!(e.name, "Sample MoE 30B");
        // And the bundled catalog, whatever it holds now.
        let bundled: v005::Catalog = serde_json::from_str(BUNDLED).unwrap();
        assert_eq!(bundled.models.len(), Catalog::bundled().models.len());
    }

    // ---- 0.1.0 Studio: picture and video entries ----------------------------------------

    /// One chat model beside made-up picture and video entries, family records and tiers.
    const GEN_CATALOG: &str = include_str!("../tests/fixtures/catalog/generators.json");

    #[test]
    fn an_older_parser_reads_a_catalog_with_generators() {
        let old: v005::Catalog = serde_json::from_str(GEN_CATALOG).unwrap();
        assert_eq!(old.models.len(), 1);
        assert_eq!(old.tiers["8"].models, ["sample-chat-q4km"]);
    }

    #[test]
    fn writing_a_catalog_keeps_its_generators_and_adds_none_to_others() {
        let c = Catalog::parse(GEN_CATALOG).unwrap();
        let written = serde_json::to_value(&c).unwrap();
        assert!(written["generators"].as_object().unwrap().len() >= 2);
        assert!(written["generatorTiers"]["image"].is_object());
        assert!(written["generatorFamilies"]["flux2-klein-4b"].is_object());
        assert_eq!(Catalog::parse(&written.to_string()).unwrap(), c);
        let others = serde_json::to_value(Catalog::parse(TEST_CATALOG).unwrap()).unwrap();
        for key in [
            "generators",
            "generatorTiers",
            "generatorFamilies",
            "companions",
            "voices",
            "dictation",
        ] {
            assert!(others.get(key).is_none(), "{key}");
        }
        // The bundled catalog's companion table is written back as it came.
        let bundled = serde_json::to_value(Catalog::bundled()).unwrap();
        let raw: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        assert_eq!(bundled["companions"], raw["companions"]);
        // And its suggested voice models (0.3.0).
        assert!(raw["voices"].is_object());
        assert_eq!(bundled["voices"], raw["voices"]);
        // And its speech-to-text models (0.4.0).
        assert!(raw["dictation"].is_object());
        assert_eq!(bundled["dictation"], raw["dictation"]);
        assert_eq!(
            Catalog::parse(&bundled.to_string()).unwrap(),
            Catalog::bundled()
        );
    }

    /// The Studio keys are read as they come; one that is not even an object is left out,
    /// never a reason to refuse the chat models, and the log names the key so that a
    /// malformed signed catalog shows. (The only test that reaches that warning: met first
    /// on a thread with no capture, its callsite could be cached as never logging.)
    #[test]
    fn generators_of_the_wrong_shape_never_fail_the_catalog() {
        let mut v: serde_json::Value = serde_json::from_str(GEN_CATALOG).unwrap();
        v["generators"] = serde_json::json!([1, 2]);
        v["generatorTiers"] = serde_json::json!("nope");
        v["generatorFamilies"] = serde_json::json!(5);
        v["companions"] = serde_json::json!(true);
        v["voices"] = serde_json::json!("kokoro");
        let (c, log) = warnings(|| Catalog::parse(&v.to_string()).unwrap());
        assert_eq!(c.models.len(), 1);
        assert!(c.generators.is_empty() && c.generator_families.is_empty());
        assert!(c.companions.is_empty());
        assert_eq!(c.generator_tiers, "nope");
        // 0.3.0 Voice: `voices` of the wrong shape gives no voice model and hides none.
        assert!(c.voices.is_empty());
        assert_eq!(
            crate::voice::voice_catalog(&c),
            crate::voice::VoiceCatalog::default()
        );
        assert_eq!(log.lines().count(), 4, "{log}");
        assert!(log.contains(r#"key="voices" found="a string""#), "{log}");
        assert!(
            log.contains(r#"key="companions" found="a boolean""#),
            "{log}"
        );
        assert!(log.contains(r#"key="generators" found="a list""#), "{log}");
        assert!(
            log.contains(r#"key="generatorFamilies" found="a number""#),
            "{log}"
        );
        assert!(log.contains("generatorFamilies is not an object"), "{log}");
        // Each other shape `voices` may wrongly have, the chat models still read.
        for (odd, found) in [
            (serde_json::json!([{ "name": "Kokoro" }]), "a list"),
            (serde_json::json!(7), "a number"),
            (serde_json::json!(false), "a boolean"),
            (serde_json::Value::Null, "null"),
        ] {
            let mut v: serde_json::Value = serde_json::from_str(VOICE_CATALOG).unwrap();
            v["voices"] = odd;
            let (c, log) = warnings(|| Catalog::parse(&v.to_string()).unwrap());
            assert_eq!(c.models.len(), 1, "{found}");
            assert!(c.voices.is_empty(), "{found}");
            assert!(
                crate::voice::voice_catalog(&c).entries.is_empty(),
                "{found}"
            );
            assert_eq!(log.lines().count(), 1, "{log}");
            assert!(
                log.contains(&format!(r#"key="voices" found="{found}""#)),
                "{log}"
            );
            assert!(log.contains("voices is not an object"), "{log}");
        }
        // Objects, or the keys left out, log nothing.
        assert_eq!(warnings(|| Catalog::parse(GEN_CATALOG).unwrap()).1, "");
        assert_eq!(warnings(|| Catalog::parse(TEST_CATALOG).unwrap()).1, "");
        assert_eq!(warnings(|| Catalog::parse(VOICE_CATALOG).unwrap()).1, "");
        assert_eq!(warnings(Catalog::bundled).1, "");
    }

    // ---- 0.3.0 Voice: suggested voice models ---------------------------------------------

    /// One chat model beside two made-up voice entries.
    const VOICE_CATALOG: &str = include_str!("../tests/fixtures/catalog/voices.json");

    #[test]
    fn an_older_parser_reads_a_catalog_with_voices() {
        let old: v005::Catalog = serde_json::from_str(VOICE_CATALOG).unwrap();
        assert_eq!(old.models.len(), 1);
        assert_eq!(old.tiers["8"].models, ["sample-chat-q4km"]);
    }

    /// `voices` is kept as it comes, entry by entry (`voice::voice_catalog` reads them), and
    /// written back the same; a catalog from before it has none.
    #[test]
    fn voices_are_kept_raw_and_written_back() {
        let c = Catalog::parse(VOICE_CATALOG).unwrap();
        let raw: serde_json::Value = serde_json::from_str(VOICE_CATALOG).unwrap();
        assert_eq!(
            c.voices.keys().collect::<Vec<_>>(),
            ["sample-cloner", "sample-reader"]
        );
        assert_eq!(c.voices["sample-reader"], raw["voices"]["sample-reader"]);
        let written = serde_json::to_value(&c).unwrap();
        assert_eq!(written["voices"], raw["voices"]);
        assert_eq!(Catalog::parse(&written.to_string()).unwrap(), c);
        for before in [TEST_CATALOG, GEN_CATALOG, COMPARE_CATALOG] {
            assert!(Catalog::parse(before).unwrap().voices.is_empty());
        }
    }

    /// Adding `voices` did not raise the bundled catalog's `sequence`: 0.3.0 reads the key
    /// from its own bundled catalog, and no older build is pushed a catalog for it.
    #[test]
    fn the_bundled_catalog_has_voices_at_sequence_5() {
        let c = Catalog::bundled();
        assert_eq!(c.sequence, 5);
        assert_eq!(c.voices.len(), 4);
    }

    /// 0.4.0: the bundled catalog has one speech-to-text model beside the four voice models,
    /// and adding it did not raise `sequence` either.
    #[test]
    fn the_bundled_catalog_has_dictation() {
        let c = Catalog::bundled();
        assert_eq!(c.dictation.len(), 1);
        assert_eq!(c.voices.len(), 4);
        let found = crate::dictate::dictate_catalog(&c);
        assert!(found.hidden.is_empty(), "{:?}", found.hidden);
        assert_eq!(found.entries.len(), 1);
    }

    /// `dictation` of the wrong shape is read as empty, and the log names the key.
    #[test]
    fn dictation_of_the_wrong_shape_never_fails_the_catalog() {
        let mut v: serde_json::Value = serde_json::from_str(TEST_CATALOG).unwrap();
        v["dictation"] = serde_json::json!("qwen");
        let (c, log) = warnings(|| Catalog::parse(&v.to_string()).unwrap());
        assert!(!c.models.is_empty());
        assert!(c.dictation.is_empty());
        assert!(log.contains(r#"key="dictation" found="a string""#), "{log}");
        // Kept raw and written back as it came.
        let bundled = Catalog::bundled();
        let written = serde_json::to_value(&bundled).unwrap();
        assert_eq!(Catalog::parse(&written.to_string()).unwrap(), bundled);
        assert!(Catalog::parse(TEST_CATALOG).unwrap().dictation.is_empty());
    }

    /// What `f` returns, and every warning logged on this thread while it runs, one
    /// `WARN field=value …` line each.
    fn warnings<T>(f: impl FnOnce() -> T) -> (T, String) {
        use std::fmt::{Debug, Write};
        use std::sync::{Arc, Mutex};
        use tracing::field::{Field, Visit};
        use tracing::span::{Attributes, Id, Record};

        struct Line<'a>(&'a mut String);
        impl Visit for Line<'_> {
            fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
                let _ = write!(self.0, " {}={value:?}", field.name());
            }
        }
        struct Capture(Arc<Mutex<String>>);
        impl tracing::Subscriber for Capture {
            fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
                true
            }
            fn new_span(&self, _: &Attributes<'_>) -> Id {
                Id::from_u64(1)
            }
            fn record(&self, _: &Id, _: &Record<'_>) {}
            fn record_follows_from(&self, _: &Id, _: &Id) {}
            fn event(&self, event: &tracing::Event<'_>) {
                if *event.metadata().level() == tracing::Level::WARN {
                    let mut out = self.0.lock().unwrap();
                    out.push_str("WARN");
                    event.record(&mut Line(&mut out));
                    out.push('\n');
                }
            }
            fn enter(&self, _: &Id) {}
            fn exit(&self, _: &Id) {}
        }
        let out = Arc::new(Mutex::new(String::new()));
        let value = tracing::subscriber::with_default(Capture(out.clone()), f);
        let text = out.lock().unwrap().clone();
        (value, text)
    }

    /// A catalog without the new fields (the signed 0.0.5 test catalog) reads with
    /// every new field empty; writing it again leaves them out.
    #[test]
    fn a_catalog_without_the_new_fields_still_reads() {
        let c = Catalog::parse(TEST_CATALOG).unwrap();
        for e in c.models.values() {
            assert!(e.summary.is_none() && e.good_at.is_empty() && e.parameters.is_none());
            assert!(e.publisher.is_none() && e.languages.is_empty() && e.source.is_none());
            assert!(e.released.is_none() && e.active_parameters.is_none());
        }
        let again = serde_json::to_value(&c).unwrap();
        let first = again["models"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap();
        for key in [
            "summary",
            "goodAt",
            "parameters",
            "publisher",
            "languages",
            "source",
        ] {
            assert!(first.get(key).is_none(), "{key}");
        }
        // The new fields survive a round trip.
        let c = Catalog::parse(COMPARE_CATALOG).unwrap();
        let back = Catalog::parse(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }

    /// What the bundled catalog says in the new fields is what the app shows: a link,
    /// date or count it would leave out is a mistake in the catalog (WP4c's content).
    #[test]
    fn bundled_comparison_fields_are_usable() {
        let c = Catalog::bundled();
        for (id, e) in &c.models {
            if e.source.is_some() {
                assert!(e.source_repo().is_some(), "{id}: source {:?}", e.source);
            }
            if e.released.is_some() {
                assert!(
                    e.released_date().is_some(),
                    "{id}: released {:?}",
                    e.released
                );
            }
            if e.active_parameters.is_some() {
                assert!(
                    e.active_parameters_checked().is_some(),
                    "{id}: active parameters"
                );
            }
            if let Some(s) = &e.summary {
                assert!(
                    !s.trim().is_empty() && s.chars().count() <= 600,
                    "{id}: summary"
                );
                assert!(!s.chars().any(char::is_control), "{id}: summary");
            }
        }
    }

    #[test]
    fn refresh_rejects_tampering_old_sequence_and_missing_key() {
        let tampered = TEST_CATALOG.replace("\"sequence\": 2", "\"sequence\": 3");
        assert!(matches!(
            verify_refresh(&tampered, TEST_SIG, Some(TEST_PUBKEY), 1, THIS_BUILD),
            Err(CatalogError::BadSignature)
        ));
        assert!(matches!(
            verify_refresh(TEST_CATALOG, TEST_SIG, Some(TEST_PUBKEY), 2, THIS_BUILD),
            Err(CatalogError::NotNewer)
        ));
        assert!(matches!(
            verify_refresh(TEST_CATALOG, TEST_SIG, None, 1, THIS_BUILD),
            Err(CatalogError::NoKey)
        ));
        assert!(matches!(
            verify_refresh(TEST_CATALOG, "garbage", Some(TEST_PUBKEY), 1, THIS_BUILD),
            Err(CatalogError::BadSignature)
        ));
    }

    // ---- 0.5.0 (F3): minAppVersion, the oldest app a catalog is for --------------------------

    // A second throwaway key and the catalogs it signed (tests/fixtures/catalog/README.md).
    const MIN_PUBKEY: &str = include_str!("../tests/fixtures/catalog/min-app-version.pub");
    /// A catalog this build can read, for harnessUI 99.0.0, at sequence 7.
    const NEEDS_NEWER: &str = include_str!("../tests/fixtures/catalog/needs-newer-app.json");
    const NEEDS_NEWER_SIG: &str =
        include_str!("../tests/fixtures/catalog/needs-newer-app.json.minisig");
    /// The same, but its `minAppVersion` is "banana".
    const UNREADABLE_MIN: &str =
        include_str!("../tests/fixtures/catalog/unreadable-min-version.json");
    const UNREADABLE_MIN_SIG: &str =
        include_str!("../tests/fixtures/catalog/unreadable-min-version.json.minisig");
    /// Schema version 2, for harnessUI 99.0.0.
    const NEWER_SCHEMA: &str = include_str!("../tests/fixtures/catalog/newer-schema.json");
    const NEWER_SCHEMA_SIG: &str =
        include_str!("../tests/fixtures/catalog/newer-schema.json.minisig");

    /// Refresh of a fixture signed with the second key, by an app of version `app` whose
    /// catalog is at sequence 6.
    fn refresh_signed(json: &str, sig: &str, app: &str) -> Result<Catalog, CatalogError> {
        verify_refresh(json, sig, Some(MIN_PUBKEY), 6, app)
    }

    /// A downloaded catalog that names a newer harnessUI than the one running is refused for
    /// that reason, and the same signed catalog is taken by an app as new as it names. Its
    /// signature is checked before the version is read: a copy whose version was changed, or
    /// left out, is refused for its signature, whatever it now says.
    #[test]
    fn a_catalog_that_needs_a_newer_app_is_refused() {
        match refresh_signed(NEEDS_NEWER, NEEDS_NEWER_SIG, "0.5.0") {
            Err(CatalogError::NeedsNewerApp(v)) => assert_eq!(v, "99.0.0"),
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            refresh_signed(NEEDS_NEWER, NEEDS_NEWER_SIG, THIS_BUILD),
            Err(CatalogError::NeedsNewerApp(_))
        ));
        for app in ["99.0.0", "99.0.1", "99.1.0", "100.0.0"] {
            let c = refresh_signed(NEEDS_NEWER, NEEDS_NEWER_SIG, app)
                .unwrap_or_else(|e| panic!("{app}: {e}"));
            assert_eq!(c.sequence, 7);
            assert_eq!(c.min_app_version.as_deref(), Some("99.0.0"));
        }
        // The signature first: any change to the bytes is a bad signature.
        for tampered in [
            NEEDS_NEWER.replace("\"99.0.0\"", "\"0.0.1\""),
            NEEDS_NEWER.replace("\"99.0.0\"", "\"banana\""),
            NEEDS_NEWER.replace("  \"minAppVersion\": \"99.0.0\",\n", ""),
        ] {
            assert_ne!(tampered, NEEDS_NEWER);
            assert!(
                matches!(
                    refresh_signed(&tampered, NEEDS_NEWER_SIG, "0.5.0"),
                    Err(CatalogError::BadSignature)
                ),
                "{tampered}"
            );
        }
        // Another key's (the 0.0.5 fixture's), or none: never read either.
        assert!(matches!(
            verify_refresh(NEEDS_NEWER, NEEDS_NEWER_SIG, Some(TEST_PUBKEY), 6, "0.5.0"),
            Err(CatalogError::BadSignature)
        ));
        assert!(matches!(
            verify_refresh(NEEDS_NEWER, NEEDS_NEWER_SIG, None, 6, "0.5.0"),
            Err(CatalogError::NoKey)
        ));
        // Made for a newer app and no newer than the current catalog: the app is what to
        // change. For an app as new as it names, it is only not newer.
        assert!(matches!(
            verify_refresh(NEEDS_NEWER, NEEDS_NEWER_SIG, Some(MIN_PUBKEY), 7, "0.5.0"),
            Err(CatalogError::NeedsNewerApp(_))
        ));
        assert!(matches!(
            verify_refresh(NEEDS_NEWER, NEEDS_NEWER_SIG, Some(MIN_PUBKEY), 7, "99.0.0"),
            Err(CatalogError::NotNewer)
        ));
    }

    /// A catalog that names no app (every catalog before 0.5.0, the signed 0.0.5 test catalog
    /// among them) is taken by any app, as before; so is one whose `minAppVersion` is `null`,
    /// the catalog's way of writing "none".
    #[test]
    fn a_catalog_with_no_min_version_is_accepted() {
        for app in ["0.5.0", "0.0.1", THIS_BUILD, "99.0.0"] {
            let c = verify_refresh(TEST_CATALOG, TEST_SIG, Some(TEST_PUBKEY), 1, app)
                .unwrap_or_else(|e| panic!("{app}: {e}"));
            assert_eq!(c.sequence, 2);
            assert_eq!(c.min_app_version, None);
            assert!(c.check_app_version(app).is_ok());
        }
        let nulled = TEST_CATALOG.replacen(
            "\"sequence\": 2,",
            "\"sequence\": 2,\n  \"minAppVersion\": null,",
            1,
        );
        assert_ne!(nulled, TEST_CATALOG);
        assert!(check_needs(&nulled, "0.5.0").is_ok());
        let c = Catalog::parse(&nulled).unwrap();
        assert_eq!(c.min_app_version, None);
        // Written back without the key, as before.
        let written = serde_json::to_value(&c).unwrap();
        assert!(written.get("minAppVersion").is_none());
    }

    /// Three numbers, compared as numbers: 0.10.0 is newer than 0.9.0, though as text it sorts
    /// first (and 100.0.0 is newer than 99.0.0, though as text it sorts first too).
    #[test]
    fn the_min_version_compare_is_numeric_not_text() {
        assert!(matches!(
            check_min_app_version("0.10.0", "0.9.0"),
            Err(CatalogError::NeedsNewerApp(v)) if v == "0.10.0"
        ));
        assert!(check_min_app_version("0.9.0", "0.10.0").is_ok());
        for (newer, older) in [
            ("0.5.10", "0.5.9"),
            ("0.5.1", "0.5.0"),
            ("0.6.0", "0.5.99"),
            ("1.0.0", "0.99.99"),
            ("10.0.0", "9.9.9"),
            ("2.0.0", "1.10.10"),
        ] {
            assert!(
                matches!(
                    check_min_app_version(newer, older),
                    Err(CatalogError::NeedsNewerApp(_))
                ),
                "{newer} needs more than {older}"
            );
            assert!(
                check_min_app_version(older, newer).is_ok(),
                "{older} by {newer}"
            );
        }
        // The same version is enough.
        for same in ["0.0.0", "0.5.0", "12.34.56"] {
            assert!(check_min_app_version(same, same).is_ok(), "{same}");
        }
        // Through a signed catalog too: 100.0.0 takes a catalog for 99.0.0.
        assert!(refresh_signed(NEEDS_NEWER, NEEDS_NEWER_SIG, "100.0.0").is_ok());
        assert!(refresh_signed(NEEDS_NEWER, NEEDS_NEWER_SIG, "9.0.0").is_err());
    }

    /// A `minAppVersion` that is not a version is a refusal, never ignored: ignoring it would
    /// turn the guard off for exactly the catalogs it is there for.
    #[test]
    fn an_unreadable_min_version_is_refused_not_ignored() {
        for app in ["0.5.0", THIS_BUILD, "999.0.0"] {
            match refresh_signed(UNREADABLE_MIN, UNREADABLE_MIN_SIG, app) {
                Err(CatalogError::Invalid(why)) => {
                    assert!(why.contains("minAppVersion \"banana\""), "{why}")
                }
                other => panic!("{app}: {other:?}"),
            }
        }
        for odd in [
            "banana",
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            " 1.2.3",
            "1.2.3 ",
            "1.2.3\n",
            "1.2.3-beta",
            "1.2.3+build",
            "01.2.3",
            "1.02.3",
            "1.2.03",
            "-1.2.3",
            "+1.2.3",
            "1..3",
            "1.2.",
            ".1.2",
            "1.2.x",
            "1,2,3",
            "\u{ff11}.2.3",
            "99999999999999999999.0.0",
        ] {
            assert!(
                matches!(
                    check_min_app_version(odd, "0.5.0"),
                    Err(CatalogError::Invalid(_))
                ),
                "{odd:?}"
            );
        }
        // A value that is not text at all: refused before the rest is read, and a stored copy
        // with it does not parse (so it is never used).
        for odd in [
            serde_json::json!(5),
            serde_json::json!(0.5),
            serde_json::json!(true),
            serde_json::json!([0, 5, 0]),
            serde_json::json!({ "major": 0 }),
        ] {
            let mut v: serde_json::Value = serde_json::from_str(TEST_CATALOG).unwrap();
            v["minAppVersion"] = odd.clone();
            let json = v.to_string();
            assert!(
                matches!(check_needs(&json, "0.5.0"), Err(CatalogError::Invalid(_))),
                "{odd}"
            );
            assert!(Catalog::parse(&json).is_err(), "{odd}");
        }
        // Two of them: refused, so no reader takes the one another passed over.
        let twice = TEST_CATALOG.replacen(
            "\"sequence\": 2,",
            "\"sequence\": 2,\n  \"minAppVersion\": \"0.0.1\",\n  \"minAppVersion\": \"99.0.0\",",
            1,
        );
        assert!(check_needs(&twice, "0.5.0").is_err());
        assert!(Catalog::parse(&twice).is_err());
        // This build's own version must be one as well, or no catalog that names one is taken.
        assert!(matches!(
            check_min_app_version("0.5.0", "0.6.0-rc.1"),
            Err(CatalogError::Invalid(_))
        ));
        // The reason quotes the value escaped and cut short: it goes to the log.
        let long = format!("1.2.3\n{}", "x".repeat(500));
        let Err(CatalogError::Invalid(why)) = check_min_app_version(&long, "0.5.0") else {
            panic!("not refused")
        };
        assert!(!why.contains('\n') && why.len() < 200, "{why}");
    }

    /// A catalog this app cannot read in other ways too (a newer schema), that names the newer
    /// app it is for, is refused for needing that app, not as unreadable: once the signature
    /// has verified, the version is read before the rest.
    #[test]
    fn a_catalog_of_a_newer_schema_says_it_needs_a_newer_app() {
        assert!(matches!(
            refresh_signed(NEWER_SCHEMA, NEWER_SCHEMA_SIG, "0.5.0"),
            Err(CatalogError::NeedsNewerApp(v)) if v == "99.0.0"
        ));
        // To an app as new as it names, the rest is still checked.
        assert!(matches!(
            refresh_signed(NEWER_SCHEMA, NEWER_SCHEMA_SIG, "99.0.0"),
            Err(CatalogError::Invalid(why)) if why.contains("schema version 2")
        ));
    }

    /// Apps before 0.5.0 read the catalog with no `minAppVersion` field and no
    /// `deny_unknown_fields` (the 0.0.5 copy above, field for field; 0.4.1's `Catalog` has no
    /// `deny_unknown_fields` either), so a catalog that has the field still reads in them, and
    /// they take it whatever it says. The guard protects 0.5.0 and later only.
    #[test]
    fn an_old_style_reader_ignores_min_app_version() {
        for json in [NEEDS_NEWER, UNREADABLE_MIN] {
            let old: v005::Catalog = serde_json::from_str(json).unwrap();
            assert_eq!(old.schema_version, 1);
            assert_eq!(old.sequence, 7);
            assert_eq!(old.tiers["8"].models, ["sample-chat-q4km"]);
            assert_eq!(old.models["sample-chat-q4km"].name, "Sample Chat 4B");
        }
        let c = Catalog::parse(NEEDS_NEWER).unwrap();
        assert_eq!(c.min_app_version.as_deref(), Some("99.0.0"));
        // Kept, and written back as it came.
        let written = serde_json::to_value(&c).unwrap();
        assert_eq!(written["minAppVersion"], "99.0.0");
        assert_eq!(Catalog::parse(&written.to_string()).unwrap(), c);
    }

    /// The bundled catalog never names a newer app than the build it ships in (OD-20): the
    /// release signs that same file for Refresh, so the release would refuse its own catalog.
    /// The workspace's version, which the app shares, is one the guard can compare.
    #[test]
    fn the_bundled_catalog_needs_no_newer_app_than_its_build() {
        assert!(version_numbers(THIS_BUILD).is_some(), "{THIS_BUILD}");
        assert!(check_needs(BUNDLED, THIS_BUILD).is_ok());
        assert!(Catalog::bundled().check_app_version(THIS_BUILD).is_ok());
    }

    #[test]
    fn every_recommended_temperature_is_between_0_and_1_5() {
        let cat = Catalog::bundled();
        let mut count = 0usize;
        for (id, entry) in &cat.models {
            if entry.sampling.is_empty() {
                continue;
            }
            assert_eq!(
                entry.sampling.keys().collect::<Vec<_>>(),
                vec!["temperature"],
                "{id} sampling map must hold only temperature"
            );
            let t = entry.sampling["temperature"]
                .as_f64()
                .expect("temperature must be a number");
            assert!(
                (0.0..=1.5).contains(&t),
                "{id} recommended temperature {t} out of 0.0..=1.5"
            );
            count += 1;
        }
        assert!(
            count >= 1,
            "at least one chat model should carry a recommended temperature"
        );
    }

    #[test]
    fn a_speedup_file_is_checked_like_the_image_file() {
        let valid_sha = "11".repeat(32);
        let check = |speedup: RepoFile| {
            let mut cat = Catalog::bundled();
            cat.models
                .get_mut("qwen3.5-4b-q4km")
                .expect("entry")
                .speedup = Some(speedup);
            cat.validate()
        };

        // Valid speedup (root or repo subfolder) passes.
        assert!(
            check(RepoFile {
                path: "mtp-Qwen3.5-4B-Q4_0.gguf".into(),
                size: 1024,
                sha256: Some(valid_sha.clone()),
            })
            .is_ok()
        );

        assert!(
            check(RepoFile {
                path: "MTP/mtp-Qwen3.5-4B-Q4_0.gguf".into(),
                size: 1024,
                sha256: Some(valid_sha.clone()),
            })
            .is_ok()
        );

        // Non-mtp name refused.
        assert!(
            check(RepoFile {
                path: "dflash-Qwen3.5-4B.gguf".into(),
                size: 1024,
                sha256: Some(valid_sha.clone()),
            })
            .is_err()
        );

        // Traversal refused.
        assert!(
            check(RepoFile {
                path: "../mtp-evil.gguf".into(),
                size: 1024,
                sha256: Some(valid_sha.clone()),
            })
            .is_err()
        );

        // Zero size refused.
        assert!(
            check(RepoFile {
                path: "mtp-Qwen3.5-4B-Q4_0.gguf".into(),
                size: 0,
                sha256: Some(valid_sha.clone()),
            })
            .is_err()
        );

        // Uppercase SHA-256 refused.
        assert!(
            check(RepoFile {
                path: "mtp-Qwen3.5-4B-Q4_0.gguf".into(),
                size: 1024,
                sha256: Some("AA".repeat(32)),
            })
            .is_err()
        );
    }

    #[test]
    fn speedup_files_are_on_exactly_the_entries_d1_3_lists() {
        let cat = Catalog::bundled();
        let expected = [
            "qwen3.6-35b-a3b-q4km",
            "qwen3.8-27b-udq4km",
            "qwen3.8-27b-udq6k",
        ];
        let mut actual: Vec<&str> = cat
            .models
            .iter()
            .filter_map(|(id, e)| e.speedup.as_ref().map(|_| id.as_str()))
            .collect();
        actual.sort_unstable();
        assert_eq!(actual, expected);

        for id in expected {
            let e = &cat.models[id];
            let s = e.speedup.as_ref().expect("speedup");
            assert!(crate::files::is_speedup(&s.path), "{id}: {}", s.path);
            assert!(s.size > 0, "{id}: zero size");
            let sha = s.sha256.as_deref().expect("sha256");
            assert!(is_hex(sha, 64), "{id}: bad sha");
            for f in e.files.iter().chain(e.mmproj.iter()) {
                assert_ne!(
                    f.sha256.as_deref(),
                    Some(sha),
                    "{id}: speedup sha must differ from model/mmproj"
                );
            }
        }
    }

    fn minimal_entry_json(extra: &str) -> String {
        format!(
            r#"{{
                "name": "Test",
                "repo": "org/model",
                "revision": "0123456789abcdef0123456789abcdef01234567",
                "files": [{{"path": "model.gguf", "size": 100}}],
                "quant": "Q4_K_M",
                "license": {{"spdx": "MIT"}}
                {extra}
            }}"#
        )
    }

    #[test]
    fn click_convention_reads_and_may_be_missing_or_null() {
        let missing: Entry = serde_json::from_str(&minimal_entry_json("")).unwrap();
        assert_eq!(missing.click_convention, None);

        let null_val: Entry =
            serde_json::from_str(&minimal_entry_json(r#", "clickConvention": null"#)).unwrap();
        assert_eq!(null_val.click_convention, None);

        for (raw, expected) in [
            ("pixels", ClickConvention::Pixels),
            ("grid1000", ClickConvention::Grid1000),
            ("box1000", ClickConvention::Box1000),
            ("box1000Yx", ClickConvention::Box1000Yx),
        ] {
            let entry: Entry = serde_json::from_str(&minimal_entry_json(&format!(
                r#", "clickConvention": "{raw}""#
            )))
            .unwrap();
            assert_eq!(entry.click_convention, Some(expected), "{raw}");
        }
    }

    #[test]
    fn an_unknown_click_convention_is_ignored_not_an_error() {
        for raw in [
            r#", "clickConvention": "futureGrid9999""#,
            r#", "clickConvention": 123"#,
            r#", "clickConvention": ["pixels"]"#,
        ] {
            let entry: Entry = serde_json::from_str(&minimal_entry_json(raw)).unwrap();
            assert_eq!(entry.click_convention, None, "{raw}");
        }
    }

    #[test]
    fn the_lower_case_spelling_is_accepted() {
        let entry: Entry =
            serde_json::from_str(&minimal_entry_json(r#", "clickConvention": "box1000yx""#))
                .unwrap();
        assert_eq!(entry.click_convention, Some(ClickConvention::Box1000Yx));
    }
}
