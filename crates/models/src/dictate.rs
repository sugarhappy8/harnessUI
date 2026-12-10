//! Speech-to-text models (0.4.0, speaking instead of typing): the signed catalog's
//! `dictation` key, which [`Catalog`] keeps as raw JSON, read here one entry at a time, and
//! whether an mmproj is one that hears.
//!
//! A speech-to-text model is two files, like a voice model: a model file and an mmproj with an
//! audio encoder (`clip.has_audio_encoder`), which the engine's transcription endpoint feeds.
//! An entry that cannot be used is hidden with a reason, never an error, and the rest of the
//! catalog never depends on it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{Catalog, Tested, is_hex};
use crate::gen_catalog::{GenLicence, Hidden};
use crate::gguf::GgufHeader;
use crate::hf::validate_repo_id;
use crate::voice::{VoicePart, check_licence, check_part, flag};

/// The audio projector types of the pinned engine (llama.cpp b12774) this app turns speech
/// into text with: the mmproj's `clip.audio.projector_type`. Qwen3-ASR's is `qwen3a`, read
/// from its mmproj's header (ggml-org/Qwen3-ASR-0.6B-GGUF at the catalog's revision).
pub const LISTEN_FAMILIES: &[&str] = &["qwen3a"];

/// A speech-to-text model that can be offered on this build.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictateEntry {
    pub id: String,
    pub name: String,
    /// The audio projector type (one of [`LISTEN_FAMILIES`]).
    pub family: String,
    /// The languages it hears, in a few words.
    pub languages_note: String,
    /// Language codes (`en`); empty when unknown.
    pub languages: Vec<String>,
    /// One line about what it is for.
    pub why: String,
    /// `owner/name` on Hugging Face.
    pub repo: String,
    /// 40-hex commit.
    pub revision: String,
    pub backbone: VoicePart,
    pub mmproj: VoicePart,
    pub licence: GenLicence,
    /// When and where it last passed a try-out on real hardware (0.5.0), in a chat model's
    /// shape; `None` until a run marks it. Older builds ignore the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tested: Option<Tested>,
}

impl DictateEntry {
    /// Both files' sizes added up: what a download from nothing takes.
    pub fn total_bytes(&self) -> u64 {
        self.backbone.size.saturating_add(self.mmproj.size)
    }
}

/// The catalog's speech-to-text models as this build can use them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DictateCatalog {
    /// In the order the catalog ranks them.
    pub entries: Vec<DictateEntry>,
    /// Each entry left out (by id), and why.
    pub hidden: Vec<Hidden>,
}

const UNKNOWN_FAMILY: &str = "unknown family";
const NOT_PINNED: &str = "a file is not pinned";
const NO_LICENCE: &str = "no licence";

/// An entry as the catalog writes it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DictateEntryRaw {
    #[serde(default)]
    order: Option<u32>,
    name: String,
    family: String,
    #[serde(default)]
    languages_note: String,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    why: String,
    repo: String,
    revision: String,
    backbone: VoicePart,
    mmproj: VoicePart,
    #[serde(default)]
    licence: Option<GenLicence>,
    #[serde(default)]
    tested: Option<Tested>,
}

/// Reads the catalog's speech-to-text models, in the catalog's order (`order`, then id).
/// Never fails: an entry that cannot be used is listed in `hidden` with a reason, and a
/// catalog without `dictation` has none.
pub fn dictate_catalog(catalog: &Catalog) -> DictateCatalog {
    let mut ranked = Vec::new();
    let mut hidden = Vec::new();
    for (id, raw) in &catalog.dictation {
        match read_entry(id, raw) {
            Ok(entry) => ranked.push(entry),
            Err(reason) => hidden.push(Hidden {
                id: id.clone(),
                reason,
            }),
        }
    }
    ranked.sort_by_key(|(order, _)| order.unwrap_or(u32::MAX));
    DictateCatalog {
        entries: ranked.into_iter().map(|(_, entry)| entry).collect(),
        hidden,
    }
}

/// One entry with its place, or why it cannot be offered.
fn read_entry(id: &str, raw: &Value) -> Result<(Option<u32>, DictateEntry), String> {
    let raw: DictateEntryRaw =
        serde_json::from_value(raw.clone()).map_err(|e| format!("not a valid entry: {e}"))?;
    if !LISTEN_FAMILIES.contains(&raw.family.as_str()) {
        return Err(UNKNOWN_FAMILY.into());
    }
    if validate_repo_id(&raw.repo).is_err() || !is_hex(&raw.revision, 40) {
        return Err(NOT_PINNED.into());
    }
    check_part(&raw.backbone)?;
    check_part(&raw.mmproj)?;
    let licence = raw
        .licence
        .filter(|l| !l.id.trim().is_empty())
        .ok_or(NO_LICENCE)?;
    check_licence(&licence)?;
    let entry = DictateEntry {
        id: id.to_string(),
        name: raw.name,
        family: raw.family,
        languages_note: raw.languages_note,
        languages: raw.languages,
        why: raw.why,
        repo: raw.repo,
        revision: raw.revision,
        backbone: raw.backbone,
        mmproj: raw.mmproj,
        licence,
        tested: raw.tested,
    };
    Ok((raw.order, entry))
}

/// Whether `mmproj` is the header of an mmproj that hears: `general.type` is `mmproj`,
/// `clip.has_audio_encoder` is true, it has no speech part (`clip.has_gen_audio_encoder`, a
/// voice model's), and its `clip.audio.projector_type` is one of [`LISTEN_FAMILIES`].
pub fn judge_listener(mmproj: &GgufHeader) -> bool {
    mmproj.get_str("general.type") == Some("mmproj")
        && flag(mmproj, "clip.has_audio_encoder")
        && !flag(mmproj, "clip.has_gen_audio_encoder")
        && mmproj
            .get_str("clip.audio.projector_type")
            .is_some_and(|family| LISTEN_FAMILIES.contains(&family))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::read_prefix;
    use crate::gguf::testing::Writer;
    use serde_json::json;

    fn bundled_entry() -> Value {
        Catalog::bundled()
            .dictation
            .values()
            .next()
            .expect("an entry")
            .clone()
    }

    fn catalog_with(entries: Value) -> Catalog {
        let mut c = Catalog::bundled();
        c.dictation = serde_json::from_value(entries).expect("a map");
        c
    }

    #[test]
    fn the_bundled_entry_is_read() {
        let found = dictate_catalog(&Catalog::bundled());
        assert!(found.hidden.is_empty(), "{:?}", found.hidden);
        let entry = &found.entries[0];
        assert_eq!(entry.id, "qwen3-asr-0.6b-q8");
        assert_eq!(entry.name, "Qwen3-ASR 0.6B");
        assert_eq!(entry.family, "qwen3a");
        assert_eq!(entry.repo, "ggml-org/Qwen3-ASR-0.6B-GGUF");
        assert_eq!(entry.languages.len(), 30);
        assert_eq!(entry.total_bytes(), 804_749_536 + 214_392_544);
        assert_eq!(entry.licence.id, "apache-2.0");
        // Voice's list is untouched by it.
        assert_eq!(
            crate::voice::voice_catalog(&Catalog::bundled())
                .entries
                .len(),
            4
        );
    }

    #[test]
    fn a_bad_entry_is_hidden_with_a_reason() {
        let good = bundled_entry();
        let mut cases: Vec<(Value, &str)> = Vec::new();
        let mut v = good.clone();
        v["family"] = json!("kokoro");
        cases.push((v, UNKNOWN_FAMILY));
        let mut v = good.clone();
        v["revision"] = json!("main");
        cases.push((v, NOT_PINNED));
        let mut v = good.clone();
        v["backbone"]["size"] = json!(0);
        cases.push((v, NOT_PINNED));
        let mut v = good.clone();
        v["mmproj"]["path"] = json!("mmproj.bin");
        cases.push((v, "a file is not a .gguf file"));
        let mut v = good.clone();
        v.as_object_mut().unwrap().remove("licence");
        cases.push((v, NO_LICENCE));
        let mut v = good.clone();
        v["licence"]["sha256"] = json!("0".repeat(64));
        cases.push((v, "licence text does not match"));
        for (entry, reason) in cases {
            let found = dictate_catalog(&catalog_with(json!({ "bad": entry, "good": good })));
            assert_eq!(found.entries.len(), 1, "{reason}");
            assert_eq!(found.entries[0].id, "good");
            assert_eq!(
                found.hidden,
                vec![Hidden {
                    id: "bad".into(),
                    reason: reason.into()
                }]
            );
        }
        let found = dictate_catalog(&catalog_with(json!({ "odd": 7 })));
        assert!(found.entries.is_empty());
        assert!(found.hidden[0].reason.starts_with("not a valid entry"));
    }

    /// 0.5.0 (F3): an entry may say when and where it passed a try-out on real hardware, in
    /// the shape of a chat model's `tested`; the mark is read, and written back as it came.
    #[test]
    fn a_dictation_entry_may_carry_a_tested_mark() {
        let mark = json!({
            "llamaBuild": "b12774",
            "date": "2026-12-12",
            "hardware": "Windows AMD64 Vulkan0"
        });
        let mut marked = bundled_entry();
        marked["tested"] = mark.clone();
        let found = dictate_catalog(&catalog_with(json!({ "marked": marked })));
        assert!(found.hidden.is_empty(), "{:?}", found.hidden);
        let entry = &found.entries[0];
        assert_eq!(
            entry.tested,
            Some(Tested {
                llama_build: "b12774".into(),
                date: "2026-12-12".into(),
                hardware: Some("Windows AMD64 Vulkan0".into()),
            })
        );
        assert_eq!(serde_json::to_value(entry).unwrap()["tested"], mark);
        // A mark without its build and date is not one: the entry is hidden, as it is for any
        // other value of the wrong shape.
        for odd in [json!("yes"), json!({ "date": "2026-12-12" })] {
            let mut entry = bundled_entry();
            entry["tested"] = odd.clone();
            let found = dictate_catalog(&catalog_with(json!({ "odd": entry })));
            assert!(found.entries.is_empty(), "{odd}");
            assert!(
                found.hidden[0].reason.starts_with("not a valid entry"),
                "{odd}: {:?}",
                found.hidden
            );
        }
    }

    /// An entry without the mark (every entry before 0.5.0) reads as before, untested; `null`
    /// (how the chat models write "not tested") is the same, and neither is written back.
    #[test]
    fn an_entry_without_tested_still_parses() {
        let mut without = bundled_entry();
        without.as_object_mut().unwrap().remove("tested");
        let mut nulled = bundled_entry();
        nulled["tested"] = Value::Null;
        let found = dictate_catalog(&catalog_with(json!({ "a": without, "b": nulled })));
        assert!(found.hidden.is_empty(), "{:?}", found.hidden);
        assert_eq!(found.entries.len(), 2);
        for entry in &found.entries {
            assert_eq!(entry.tested, None, "{}", entry.id);
            let written = serde_json::to_value(entry).unwrap();
            assert!(written.get("tested").is_none(), "{}", entry.id);
        }
    }

    #[test]
    fn entries_come_in_the_catalogs_order() {
        let good = bundled_entry();
        let mut second = good.clone();
        second["order"] = json!(2);
        let mut first = good.clone();
        first["order"] = json!(1);
        let mut none = good;
        none.as_object_mut().unwrap().remove("order");
        let found = dictate_catalog(&catalog_with(json!({ "a": none, "b": second, "c": first })));
        let ids: Vec<_> = found.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["c", "b", "a"]);
    }

    fn judge(w: Writer) -> bool {
        judge_listener(&read_prefix(&w.build()).unwrap())
    }

    /// The keys Qwen3-ASR's mmproj has (read from the real file's header).
    fn hearing() -> Writer {
        Writer::new()
            .str("general.architecture", "clip")
            .str("general.type", "mmproj")
            .bool("clip.has_audio_encoder", true)
            .str("clip.audio.projector_type", "qwen3a")
    }

    #[test]
    fn only_an_mmproj_that_hears_is_a_listener() {
        assert!(judge(hearing()));
        // A voice model's mmproj (it speaks, and may hear to copy a voice).
        assert!(!judge(hearing().bool("clip.has_gen_audio_encoder", true)));
        // An audio encoder of another family.
        assert!(!judge(
            Writer::new()
                .str("general.type", "mmproj")
                .bool("clip.has_audio_encoder", true)
                .str("clip.audio.projector_type", "whisper")
        ));
        // Not an mmproj, or keys missing.
        assert!(!judge(
            Writer::new()
                .str("general.type", "model")
                .bool("clip.has_audio_encoder", true)
                .str("clip.audio.projector_type", "qwen3a")
        ));
        assert!(!judge(Writer::new().str("general.type", "mmproj")));
        assert!(!judge(
            Writer::new()
                .str("general.type", "mmproj")
                .str("clip.audio.projector_type", "qwen3a")
        ));
    }
}
