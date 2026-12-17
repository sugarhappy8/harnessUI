//! Embedding and reranker models for Ask my folder (0.6.5 C1.4b).
//!
//! Reads the signed catalog's raw `embedding` and `reranker` maps one entry at a time.
//! Any malformed or unpinned entry is hidden with a reason, never failing the rest of the
//! catalog. Under OD-17's safe default `catalog/models.json` carries neither key yet, so
//! both catalogs return empty until entries are signed.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{Catalog, Tested, is_hex};
use crate::gen_catalog::{GenLicence, Hidden};
use crate::hf::validate_repo_id;
use crate::voice::{VoicePart, check_licence, check_part};

/// Allowed pooling modes for embedding models.
pub const POOLING_MODES: &[&str] = &["mean", "cls", "last"];

/// Valid vector dimension bounds for embedding models.
pub const MIN_DIMS: u32 = 32;
pub const MAX_DIMS: u32 = 4096;

/// Valid maximum token bounds for embedding and reranker models.
pub const MIN_MAX_TOKENS: u32 = 64;
pub const MAX_MAX_TOKENS: u32 = 32768;

/// Longest allowed query or passage prefix (in characters).
pub const MAX_PREFIX_CHARS: usize = 200;

/// An embedding model entry validated from `catalog.embedding`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbedEntry {
    pub id: String,
    pub name: String,
    pub repo: String,
    /// 40-hex pinned commit.
    pub revision: String,
    pub file: VoicePart,
    pub licence: GenLicence,
    pub dims: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pooling: Option<String>,
    #[serde(default)]
    pub query_prefix: String,
    #[serde(default)]
    pub passage_prefix: String,
    pub max_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested: Option<Tested>,
}

/// A reranker model entry validated from `catalog.reranker`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RerankerEntry {
    pub id: String,
    pub name: String,
    pub repo: String,
    /// 40-hex pinned commit.
    pub revision: String,
    pub file: VoicePart,
    pub licence: GenLicence,
    #[serde(default = "default_rerank_tokens")]
    pub max_tokens: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested: Option<Tested>,
}

fn default_rerank_tokens() -> u32 {
    512
}

/// Validated embedding models in catalog rank order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmbedCatalog {
    pub entries: Vec<EmbedEntry>,
    pub hidden: Vec<Hidden>,
}

/// Validated reranker models in catalog rank order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RerankerCatalog {
    pub entries: Vec<RerankerEntry>,
    pub hidden: Vec<Hidden>,
}

const NOT_PINNED: &str = "a file is not pinned";
const NO_LICENCE: &str = "no licence";
const BAD_DIMS: &str = "dims must be between 32 and 4096";
const BAD_POOLING: &str = "pooling must be mean, cls, or last";
const BAD_PREFIX: &str = "prefix exceeds 200 characters";
const BAD_MAX_TOKENS: &str = "maxTokens must be between 64 and 32768";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmbedEntryRaw {
    #[serde(default)]
    order: Option<u32>,
    name: String,
    repo: String,
    revision: String,
    file: VoicePart,
    #[serde(default)]
    licence: Option<GenLicence>,
    dims: u32,
    #[serde(default)]
    pooling: Option<String>,
    #[serde(default)]
    query_prefix: String,
    #[serde(default)]
    passage_prefix: String,
    max_tokens: u32,
    #[serde(default)]
    tested: Option<Tested>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RerankerEntryRaw {
    #[serde(default)]
    order: Option<u32>,
    name: String,
    repo: String,
    revision: String,
    file: VoicePart,
    #[serde(default)]
    licence: Option<GenLicence>,
    #[serde(default = "default_rerank_tokens")]
    max_tokens: u32,
    #[serde(default)]
    tested: Option<Tested>,
}

/// Reads and validates `catalog.embedding` in catalog rank order (`order`, then id).
pub fn embed_catalog(catalog: &Catalog) -> EmbedCatalog {
    let mut ranked = Vec::new();
    let mut hidden = Vec::new();
    for (id, raw) in &catalog.embedding {
        match read_embed_entry(id, raw) {
            Ok(entry) => ranked.push(entry),
            Err(reason) => hidden.push(Hidden {
                id: id.clone(),
                reason,
            }),
        }
    }
    ranked.sort_by_key(|(order, _)| order.unwrap_or(u32::MAX));
    EmbedCatalog {
        entries: ranked.into_iter().map(|(_, e)| e).collect(),
        hidden,
    }
}

/// Reads and validates `catalog.reranker` in catalog rank order (`order`, then id).
pub fn reranker_catalog(catalog: &Catalog) -> RerankerCatalog {
    let mut ranked = Vec::new();
    let mut hidden = Vec::new();
    for (id, raw) in &catalog.reranker {
        match read_reranker_entry(id, raw) {
            Ok(entry) => ranked.push(entry),
            Err(reason) => hidden.push(Hidden {
                id: id.clone(),
                reason,
            }),
        }
    }
    ranked.sort_by_key(|(order, _)| order.unwrap_or(u32::MAX));
    RerankerCatalog {
        entries: ranked.into_iter().map(|(_, e)| e).collect(),
        hidden,
    }
}

fn read_embed_entry(id: &str, raw: &Value) -> Result<(Option<u32>, EmbedEntry), String> {
    let raw: EmbedEntryRaw =
        serde_json::from_value(raw.clone()).map_err(|e| format!("not a valid entry: {e}"))?;
    if raw.name.trim().is_empty() {
        return Err("name is empty".into());
    }
    if validate_repo_id(&raw.repo).is_err() || !is_hex(&raw.revision, 40) {
        return Err(NOT_PINNED.into());
    }
    check_part(&raw.file)?;
    let licence = raw
        .licence
        .filter(|l| !l.id.trim().is_empty())
        .ok_or(NO_LICENCE)?;
    check_licence(&licence)?;
    if !(MIN_DIMS..=MAX_DIMS).contains(&raw.dims) {
        return Err(BAD_DIMS.into());
    }
    if let Some(p) = raw.pooling.as_deref()
        && !POOLING_MODES.contains(&p)
    {
        return Err(BAD_POOLING.into());
    }
    if raw.query_prefix.chars().count() > MAX_PREFIX_CHARS
        || raw.passage_prefix.chars().count() > MAX_PREFIX_CHARS
    {
        return Err(BAD_PREFIX.into());
    }
    if !(MIN_MAX_TOKENS..=MAX_MAX_TOKENS).contains(&raw.max_tokens) {
        return Err(BAD_MAX_TOKENS.into());
    }
    Ok((
        raw.order,
        EmbedEntry {
            id: id.to_owned(),
            name: raw.name,
            repo: raw.repo,
            revision: raw.revision,
            file: raw.file,
            licence,
            dims: raw.dims,
            pooling: raw.pooling,
            query_prefix: raw.query_prefix,
            passage_prefix: raw.passage_prefix,
            max_tokens: raw.max_tokens,
            tested: raw.tested,
        },
    ))
}

fn read_reranker_entry(id: &str, raw: &Value) -> Result<(Option<u32>, RerankerEntry), String> {
    let raw: RerankerEntryRaw =
        serde_json::from_value(raw.clone()).map_err(|e| format!("not a valid entry: {e}"))?;
    if raw.name.trim().is_empty() {
        return Err("name is empty".into());
    }
    if validate_repo_id(&raw.repo).is_err() || !is_hex(&raw.revision, 40) {
        return Err(NOT_PINNED.into());
    }
    check_part(&raw.file)?;
    let licence = raw
        .licence
        .filter(|l| !l.id.trim().is_empty())
        .ok_or(NO_LICENCE)?;
    check_licence(&licence)?;
    if !(MIN_MAX_TOKENS..=MAX_MAX_TOKENS).contains(&raw.max_tokens) {
        return Err(BAD_MAX_TOKENS.into());
    }
    Ok((
        raw.order,
        RerankerEntry {
            id: id.to_owned(),
            name: raw.name,
            repo: raw.repo,
            revision: raw.revision,
            file: raw.file,
            licence,
            max_tokens: raw.max_tokens,
            tested: raw.tested,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_licence() -> Value {
        Catalog::bundled()
            .dictation
            .values()
            .next()
            .expect("dictation sample")
            .get("licence")
            .expect("licence")
            .clone()
    }

    fn good_embed() -> Value {
        json!({
            "order": 1,
            "name": "Test Embed",
            "repo": "org/test-embed-gguf",
            "revision": "a".repeat(40),
            "file": {
                "path": "model-q8_0.gguf",
                "size": 123_456,
                "sha256": "b".repeat(64)
            },
            "licence": sample_licence(),
            "dims": 768,
            "pooling": "mean",
            "queryPrefix": "query: ",
            "passagePrefix": "passage: ",
            "maxTokens": 512
        })
    }

    fn good_reranker() -> Value {
        json!({
            "order": 1,
            "name": "Test Rerank",
            "repo": "org/test-rerank-gguf",
            "revision": "c".repeat(40),
            "file": {
                "path": "rerank-q8_0.gguf",
                "size": 234_567,
                "sha256": "d".repeat(64)
            },
            "licence": sample_licence(),
            "maxTokens": 512
        })
    }

    #[test]
    fn bundled_catalog_has_no_embed_or_reranker_yet_and_reads_cleanly() {
        let bundled = Catalog::bundled();
        assert!(embed_catalog(&bundled).entries.is_empty());
        assert!(reranker_catalog(&bundled).entries.is_empty());
    }

    #[test]
    fn embed_catalog_validates_bounds_and_hides_bad_entries() {
        let good = good_embed();
        let mut bad_dims = good.clone();
        bad_dims["dims"] = json!(16);
        let mut bad_pooling = good.clone();
        bad_pooling["pooling"] = json!("rank");
        let mut bad_prefix = good.clone();
        bad_prefix["queryPrefix"] = json!("x".repeat(201));
        let mut bad_tokens = good.clone();
        bad_tokens["maxTokens"] = json!(32);

        let mut c = Catalog::bundled();
        c.embedding = serde_json::from_value(json!({
            "ok": good,
            "bad_dims": bad_dims,
            "bad_pooling": bad_pooling,
            "bad_prefix": bad_prefix,
            "bad_tokens": bad_tokens,
        }))
        .unwrap();
        let parsed = embed_catalog(&c);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].id, "ok");
        assert_eq!(parsed.entries[0].dims, 768);
        assert_eq!(parsed.hidden.len(), 4);
    }

    #[test]
    fn reranker_catalog_validates_entries() {
        let mut c = Catalog::bundled();
        let mut bad = good_reranker();
        bad["revision"] = json!("main");
        c.reranker = serde_json::from_value(json!({
            "ok": good_reranker(),
            "bad": bad
        }))
        .unwrap();
        let parsed = reranker_catalog(&c);
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].id, "ok");
        assert_eq!(parsed.hidden.len(), 1);
    }
}
