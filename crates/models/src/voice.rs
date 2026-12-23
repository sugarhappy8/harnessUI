//! Voice models (0.3.0; docs/dev/0.3.0/voice-design.md, sections 5 and 6.3): whether a
//! pair of model files is a voice model the pinned engine can run ("the verdict"), and the
//! signed catalog's suggested voice models (its `voices` key, which [`Catalog`] keeps as raw
//! JSON, read here one entry at a time).
//!
//! A voice model is two files: a backbone and an mmproj. The verdict is read from the
//! mmproj's header, never from a name, and never from the backbone's architecture (Soprano's
//! is `qwen3` and Chatterbox Turbo's is `gpt2`, which are ordinary chat architectures).
//!
//! A catalog entry that cannot be used is hidden with a reason, never an error, and the
//! chat and Studio parts of the catalog never depend on it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::catalog::{Catalog, Tested, is_hex};
use crate::gen_catalog::{BUNDLED_LICENCE_TEXTS, GenLicence, Hidden, sha256_hex};
use crate::gguf::GgufHeader;
use crate::hf::{validate_repo_id, validate_repo_path};

/// What a projector type of the pinned engine makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FamilyKind {
    /// Speech from text: what Voice runs.
    Speech,
    /// Songs, not speech.
    Songs,
    /// Speech in a live conversation only (the engine's realtime endpoint, not `/tts`).
    LiveOnly,
}

/// A family of voice models: one speech projector type of the pinned engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Family {
    /// The mmproj's `clip.gen.audio.projector_type`, as the engine spells it.
    pub projector: &'static str,
    /// The family's proper name ("Kokoro"), never a sentence.
    pub name: &'static str,
    /// Whether this app's tests have run the family on the pinned engine.
    pub tried: bool,
    pub kind: FamilyKind,
}

/// This app's tests have run the family on the pinned engine.
const TRIED: bool = true;
/// The pinned engine lists the family and nobody here has run it. When it has been run,
/// this word becomes [`TRIED`] in its row (and `false` becomes `true` in the test's row).
const NOT_TRIED: bool = false;

/// A family that speaks.
const fn speech(projector: &'static str, name: &'static str, tried: bool) -> Family {
    Family {
        projector,
        name,
        tried,
        kind: FamilyKind::Speech,
    }
}

/// A family Voice does not run, whatever `kind` it is.
const fn not_for_voice(projector: &'static str, name: &'static str, kind: FamilyKind) -> Family {
    Family {
        projector,
        name,
        tried: NOT_TRIED,
        kind,
    }
}

/// Every speech projector type the pinned engine (llama.cpp b12774) has: the names of
/// `PROJECTOR_TYPE_NAMES` in its `tools/mtmd/mtmd-impl.h` that `mtmd_gen_audio_get_info`
/// (`tools/mtmd/mtmd.cpp`) gives a speech pipeline, each with the name the engine's docs
/// (`docs/multimodal/tts.md`) and the design's families table give it. A bump of the pin
/// checks the list against those three files again.
pub const FAMILIES: &[Family] = &[
    speech("kokoro", "Kokoro", TRIED),
    speech("soprano", "Soprano", TRIED),
    speech("tiny_voca", "Tiny Voca", TRIED),
    // Run by hand at b12774 (design 5.1): it loads with the app's flags and clones.
    speech("qwen3tts_gen", "Qwen3-TTS", TRIED),
    // Chatterbox Turbo and Chatterbox Multilingual share it; both were run by hand at b12774
    // (design 5.1), and both load with the app's flags and clone.
    speech("chatterbox", "Chatterbox", TRIED),
    speech("zonos3_gen", "ZONOS3", NOT_TRIED),
    speech("lfm3a_gen", "LFM3-Audio", NOT_TRIED),
    speech("fish_s2_gen", "Fish Audio S2 Pro", NOT_TRIED),
    speech("voxcpm2_gen", "VoxCPM2", NOT_TRIED),
    speech("drama3_gen", "Drama 3", NOT_TRIED),
    speech("pockettts_gen", "Pocket TTS", NOT_TRIED),
    not_for_voice("yue2_gen", "YuE2", FamilyKind::Songs),
    not_for_voice("minimax_music3_gen", "MiniMax Music 3", FamilyKind::Songs),
    // The Moshi family's speech part; the engine speaks with it only on its realtime endpoint.
    not_for_voice("moshi_gen", "Hibiki", FamilyKind::LiveOnly),
];

/// The family whose projector type is exactly `projector` (the engine compares the same way).
pub fn family(projector: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|f| f.projector == projector)
}

/// The families known to have no voices of their own: they speak only in a voice made from a
/// person's recording (Qwen3-TTS Base, run by hand at b12774, design 5.1).
const NO_VOICES_OF_THEIR_OWN: &[&str] = &["qwen3tts_gen"];

/// Whether family `projector` is known to have no voices of its own, so it needs a voice made
/// from a person's recording even before a model of it was ever loaded.
pub fn has_no_voices_of_its_own(projector: &str) -> bool {
    NO_VOICES_OF_THEIR_OWN.contains(&projector)
}

/// Why a model can't run in Voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CantRun {
    /// No mmproj has a speech part.
    NoSpeechPart,
    /// Its speech part is of a kind the pinned engine does not have: it was made for a
    /// newer version.
    NewerEngine,
    /// It makes songs, not speech.
    Songs,
    /// It works only in live conversation.
    LiveOnly,
    /// There is no model file to go with the speech part.
    NoBackbone,
    /// The files could not be read (a gated repository, or the network failed).
    NotRead,
}

/// Whether Voice can run a model, as the webview receives it (`VoiceVerdict` in
/// `src/components/voice/types.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum VoiceVerdict {
    /// It works in Voice.
    Works {
        /// The projector type ([`Family::projector`]).
        family: String,
        /// The family's proper name ([`Family::name`]).
        family_name: String,
        /// Whether it speaks in a voice made from a reference clip.
        clones: bool,
        /// Whether this app's tests have run the family ([`Family::tried`]).
        tried: bool,
    },
    /// It can't run in Voice.
    CantRun {
        reason: CantRun,
        /// The projector type the mmproj names, when it names one.
        projector: Option<String>,
    },
}

/// A yes-or-no key of a header: a GGUF boolean or an integer (converters have written both).
/// A missing key, or one of another type, is no.
pub(crate) fn flag(header: &GgufHeader, key: &str) -> bool {
    header
        .get(key)
        .and_then(crate::gguf::Value::as_bool)
        .unwrap_or(false)
}

/// Whether `header` is the header of a speech mmproj: `general.type` is `mmproj` and
/// `clip.has_gen_audio_encoder` is true.
pub fn is_speech_mmproj(header: &GgufHeader) -> bool {
    header.get_str("general.type") == Some("mmproj") && flag(header, "clip.has_gen_audio_encoder")
}

/// The projector type of an mmproj's speech part, read as the engine reads it
/// (`tools/mtmd/mtmd-model.cpp`): `clip.projector_type` when it is there and not empty, else
/// the speech part's own `clip.gen.audio.projector_type`, which every real speech mmproj uses.
fn speech_projector(mmproj: &GgufHeader) -> Option<&str> {
    ["clip.projector_type", "clip.gen.audio.projector_type"]
        .into_iter()
        .filter_map(|key| mmproj.get_str(key))
        .find(|projector| !projector.is_empty())
}

/// The longest projector type a verdict passes on (the engine's own are under 20 bytes).
const MAX_PROJECTOR_WORD: usize = 64;

/// `projector` when it is a short plain word, as every projector type of the engine is. It
/// comes from a file off the internet and the verdict is shown, so anything else is left out.
fn plain_word(projector: &str) -> Option<String> {
    let plain = !projector.is_empty()
        && projector.len() <= MAX_PROJECTOR_WORD
        && projector
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    plain.then(|| projector.to_string())
}

/// Whether an mmproj has a voice encoder: `clip.has_audio_encoder` is true and
/// `clip.audio.projector_type` ends in `_spkenc`. The first alone is not enough: Hibiki and
/// the models that hear set it too.
fn clones(mmproj: &GgufHeader) -> bool {
    flag(mmproj, "clip.has_audio_encoder")
        && mmproj
            .get_str("clip.audio.projector_type")
            .is_some_and(|encoder| encoder.ends_with("_spkenc"))
}

/// The verdict from an mmproj's header alone: whether it has a speech part, of a family the
/// pinned engine speaks with through `/tts` ([`FAMILIES`]), and whether it clones. What only
/// a backbone can say (that there is one, [`CantRun::NoBackbone`]) and what was never read
/// ([`CantRun::NotRead`]) are the caller's to add.
pub fn judge_mmproj(mmproj: &GgufHeader) -> VoiceVerdict {
    if !is_speech_mmproj(mmproj) {
        return VoiceVerdict::CantRun {
            reason: CantRun::NoSpeechPart,
            projector: None,
        };
    }
    let projector = speech_projector(mmproj);
    let cant_run = |reason| VoiceVerdict::CantRun {
        reason,
        projector: projector.and_then(plain_word),
    };
    match projector.and_then(family) {
        None => cant_run(CantRun::NewerEngine),
        Some(family) => match family.kind {
            FamilyKind::Speech => VoiceVerdict::Works {
                family: family.projector.to_string(),
                family_name: family.name.to_string(),
                clones: clones(mmproj),
                tried: family.tried,
            },
            FamilyKind::Songs => cant_run(CantRun::Songs),
            FamilyKind::LiveOnly => cant_run(CantRun::LiveOnly),
        },
    }
}

/// Whether `header` is a model file a speech part can go with: it names its kind
/// (`general.architecture`) and is not an mmproj. Its kind does not have to be a speech kind:
/// Soprano's and Chatterbox's are ordinary chat kinds.
fn is_backbone(header: &GgufHeader) -> bool {
    header.get_str("general.type") != Some("mmproj")
        && header.architecture().is_some_and(|kind| !kind.is_empty())
}

/// The verdict from both files' headers: the mmproj's ([`judge_mmproj`]) first, then
/// [`CantRun::NoBackbone`] when the other file is not a model file ([`is_backbone`]).
pub fn judge_pair(backbone: &GgufHeader, mmproj: &GgufHeader) -> VoiceVerdict {
    match judge_mmproj(mmproj) {
        VoiceVerdict::Works { family, .. } if !is_backbone(backbone) => VoiceVerdict::CantRun {
            reason: CantRun::NoBackbone,
            projector: Some(family),
        },
        verdict => verdict,
    }
}

/// The built-in voice an mmproj speaks in when none is chosen
/// (`clip.gen.audio.default_voice`), when it is a short plain word as every real one is.
pub fn default_voice(mmproj: &GgufHeader) -> Option<String> {
    mmproj
        .get_str("clip.gen.audio.default_voice")
        .and_then(plain_word)
}

/// One pinned file of a suggested voice model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoicePart {
    /// Path inside the repository.
    pub path: String,
    pub size: u64,
    /// Lowercase hex.
    pub sha256: String,
}

/// A suggested voice model that can be offered on this build.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceEntry {
    pub id: String,
    pub name: String,
    /// The projector type ([`Family::projector`]): a [`FamilyKind::Speech`] family.
    pub family: String,
    /// The family's proper name ([`Family::name`]).
    pub family_name: String,
    /// Whether it speaks in a voice made from a reference clip.
    pub clones: bool,
    /// Its built-in voices, in a few words.
    pub voices_note: String,
    /// The languages it speaks, in a few words.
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
    /// Marked as the quickest suggested voice for Talk (0.7.0 D8.2b); at most one entry in
    /// rank order keeps this true.
    #[serde(default)]
    pub talk: bool,
}

impl VoiceEntry {
    /// Both files' sizes added up: what a download from nothing takes.
    pub fn total_bytes(&self) -> u64 {
        self.backbone.size.saturating_add(self.mmproj.size)
    }
}

/// The catalog's suggested voice models as this build can use them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VoiceCatalog {
    /// In the order the catalog ranks them.
    pub entries: Vec<VoiceEntry>,
    /// Each entry left out (by id), and why.
    pub hidden: Vec<Hidden>,
}

/// Canonical licence texts bundled for voice models (third_party/licenses/models/), by
/// licence id, beside Studio's ([`BUNDLED_LICENCE_TEXTS`]): the catalog pins their SHA-256.
/// MIT's is here and not in Studio's list because the signed catalog's Studio rows named
/// `mit` pin a publisher's own page, which Studio's check would then refuse.
pub const VOICE_LICENCE_TEXTS: &[(&str, &str)] = &[(
    "mit",
    include_str!("../../../third_party/licenses/models/mit.txt"),
)];

/// The bundled canonical text of licence `id`, Studio's or Voice's, whatever the id's case.
fn bundled_licence_text(id: &str) -> Option<&'static str> {
    BUNDLED_LICENCE_TEXTS
        .iter()
        .chain(VOICE_LICENCE_TEXTS)
        .find(|(bundled, _)| bundled.eq_ignore_ascii_case(id))
        .map(|(_, text)| *text)
}

const UNKNOWN_FAMILY: &str = "unknown family";
const NOT_SPEECH: &str = "its family does not make speech";
const NOT_PINNED: &str = "a file is not pinned";
const NOT_GGUF: &str = "a file is not a .gguf file";
const NO_LICENCE: &str = "no licence";
const TEXT_MISMATCH: &str = "licence text does not match";
const LICENCE_NOT_PINNED: &str = "its licence is not pinned";

/// An entry as the catalog writes it. Its family's name is not written: it is the family's.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VoiceEntryRaw {
    /// Its place among the suggested models, lowest first; an entry with none comes last.
    #[serde(default)]
    order: Option<u32>,
    name: String,
    family: String,
    #[serde(default)]
    clones: bool,
    #[serde(default)]
    voices_note: String,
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
    #[serde(default)]
    talk: bool,
}

/// Reads the catalog's suggested voice models, in the catalog's order (`order`, then id).
/// Never fails: an entry that cannot be used is listed in `hidden` with a reason, and a
/// catalog without `voices` has none. At most one entry (the first marked in rank order)
/// keeps `talk = true`.
pub fn voice_catalog(catalog: &Catalog) -> VoiceCatalog {
    let mut ranked = Vec::new();
    let mut hidden = Vec::new();
    for (id, raw) in &catalog.voices {
        match read_entry(id, raw) {
            Ok(entry) => ranked.push(entry),
            Err(reason) => hidden.push(Hidden {
                id: id.clone(),
                reason,
            }),
        }
    }
    // Stable, and the ids come sorted: entries of one place stay in the order of their ids.
    ranked.sort_by_key(|(order, _)| order.unwrap_or(u32::MAX));
    let mut seen_talk = false;
    let entries = ranked
        .into_iter()
        .map(|(_, mut entry)| {
            if entry.talk {
                if seen_talk {
                    entry.talk = false;
                } else {
                    seen_talk = true;
                }
            }
            entry
        })
        .collect();
    VoiceCatalog { entries, hidden }
}

/// One entry with its place, or why it cannot be offered.
fn read_entry(id: &str, raw: &Value) -> Result<(Option<u32>, VoiceEntry), String> {
    let raw: VoiceEntryRaw =
        serde_json::from_value(raw.clone()).map_err(|e| format!("not a valid entry: {e}"))?;
    let family = family(&raw.family).ok_or(UNKNOWN_FAMILY)?;
    if family.kind != FamilyKind::Speech {
        return Err(NOT_SPEECH.into());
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
    let entry = VoiceEntry {
        id: id.to_string(),
        name: raw.name,
        family: family.projector.to_string(),
        family_name: family.name.to_string(),
        clones: raw.clones,
        voices_note: raw.voices_note,
        languages_note: raw.languages_note,
        languages: raw.languages,
        why: raw.why,
        repo: raw.repo,
        revision: raw.revision,
        backbone: raw.backbone,
        mmproj: raw.mmproj,
        licence,
        tested: raw.tested,
        talk: raw.talk,
    };
    Ok((raw.order, entry))
}

/// A file of an entry is a `.gguf` file (whatever the case) at a path inside its repository,
/// with its size and SHA-256.
pub(crate) fn check_part(part: &VoicePart) -> Result<(), String> {
    if validate_repo_path(&part.path).is_err() {
        return Err(NOT_PINNED.into());
    }
    if !part.path.to_ascii_lowercase().ends_with(".gguf") {
        return Err(NOT_GGUF.into());
    }
    if !is_hex(&part.sha256, 64) || part.size == 0 {
        return Err(NOT_PINNED.into());
    }
    Ok(())
}

/// Studio's rule for a licence (`gen_catalog::check_licences`): one whose id has a bundled
/// text pins that text's SHA-256, and any other keeps its own, which must be one.
pub(crate) fn check_licence(licence: &GenLicence) -> Result<(), String> {
    match bundled_licence_text(&licence.id) {
        Some(text) if sha256_hex(text.as_bytes()) != licence.sha256 => Err(TEXT_MISMATCH.into()),
        Some(_) => Ok(()),
        None if is_hex(&licence.sha256, 64) => Ok(()),
        None => Err(LICENCE_NOT_PINNED.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::BUNDLED;
    use crate::gen_catalog::Commercial;
    use crate::gguf::testing::Writer;
    use crate::gguf::{read_file, read_prefix};
    use serde_json::{Value, json};
    use std::path::PathBuf;

    // ---- the families ----------------------------------------------------------------------

    use FamilyKind::{LiveOnly, Songs, Speech};

    /// The families as written: one line each, so that a family this app's tests come to run
    /// is one word here and one word in [`FAMILIES`]. The projector types are the pinned
    /// engine's (`PROJECTOR_TYPE_NAMES` in tools/mtmd/mtmd-impl.h, the ones `mtmd.cpp` gives
    /// a speech pipeline), the names its docs' (docs/multimodal/tts.md).
    const ROWS: [(&str, &str, FamilyKind, bool); 14] = [
        ("kokoro", "Kokoro", Speech, true),
        ("soprano", "Soprano", Speech, true),
        ("tiny_voca", "Tiny Voca", Speech, true),
        ("qwen3tts_gen", "Qwen3-TTS", Speech, true),
        ("chatterbox", "Chatterbox", Speech, true),
        ("zonos3_gen", "ZONOS3", Speech, false),
        ("lfm3a_gen", "LFM3-Audio", Speech, false),
        ("fish_s2_gen", "Fish Audio S2 Pro", Speech, false),
        ("voxcpm2_gen", "VoxCPM2", Speech, false),
        ("drama3_gen", "Drama 3", Speech, false),
        ("pockettts_gen", "Pocket TTS", Speech, false),
        ("yue2_gen", "YuE2", Songs, false),
        ("minimax_music3_gen", "MiniMax Music 3", Songs, false),
        ("moshi_gen", "Hibiki", LiveOnly, false),
    ];

    #[test]
    fn the_families_are_the_pinned_engines_speech_projectors() {
        let written: Vec<_> = FAMILIES
            .iter()
            .map(|f| (f.projector, f.name, f.kind, f.tried))
            .collect();
        assert_eq!(written, ROWS);
        for (projector, name, ..) in ROWS {
            assert_eq!(family(projector).map(|f| f.name), Some(name), "{projector}");
        }
        // The engine compares the whole word, in its own case.
        for other in [
            "",
            "Kokoro",
            "kokoro ",
            "qwen3tts",
            "qwen3tts_spkenc",
            "moshi",
        ] {
            assert_eq!(family(other), None, "{other:?}");
        }
    }

    // ---- the verdict -----------------------------------------------------------------------

    /// An mmproj header with the keys every real speech mmproj has (the six of the design's
    /// section 5, whose values the tests below use).
    fn mmproj(projector: &str) -> Writer {
        Writer::new()
            .str("general.architecture", "clip")
            .str("general.type", "mmproj")
            .u32("general.file_type", 1)
            .bool("clip.has_gen_audio_encoder", true)
            .str("clip.gen.audio.projector_type", projector)
    }

    /// That header with a voice encoder beside the speech part, as the cloning families write
    /// it.
    fn cloning_mmproj(projector: &str, encoder: &str) -> Writer {
        mmproj(projector)
            .bool("clip.has_audio_encoder", true)
            .str("clip.audio.projector_type", encoder)
    }

    fn judge(w: Writer) -> VoiceVerdict {
        let bytes = w.build();
        judge_mmproj(&read_prefix(&bytes).unwrap())
    }

    fn works(family: &str, family_name: &str, clones: bool, tried: bool) -> VoiceVerdict {
        VoiceVerdict::Works {
            family: family.into(),
            family_name: family_name.into(),
            clones,
            tried,
        }
    }

    fn cant(reason: CantRun, projector: Option<&str>) -> VoiceVerdict {
        VoiceVerdict::CantRun {
            reason,
            projector: projector.map(str::to_string),
        }
    }

    // One test per row of the design's families table (section 5), with the real headers'
    // values for the six families whose files were read.

    #[test]
    fn kokoro_works_with_its_own_voices() {
        let w = mmproj("kokoro")
            .str("clip.gen.audio.default_voice", "af_heart")
            .u32("clip.gen.audio.block_count", 3)
            .u32("clip.gen.audio.projection_dim", 768);
        assert_eq!(judge(w), works("kokoro", "Kokoro", false, true));
    }

    #[test]
    fn soprano_works_with_its_one_voice() {
        // Soprano's header has no `clip.has_audio_encoder` key at all: missing is false.
        let w = mmproj("soprano")
            .u32("clip.gen.audio.projection_dim", 512)
            .u32("clip.gen.audio.embedding_length", 768)
            .u32("clip.gen.audio.feed_forward_length", 2304)
            .u32("clip.gen.audio.block_count", 8)
            .f32("clip.gen.audio.attention.layer_norm_epsilon", 1e-5);
        assert_eq!(judge(w), works("soprano", "Soprano", false, true));
    }

    #[test]
    fn tiny_voca_works_with_its_own_voices() {
        let w = mmproj("tiny_voca")
            .u32("general.file_type", 0)
            .str("clip.gen.audio.default_voice", "M2")
            .u32("clip.gen.audio.block_count", 5);
        assert_eq!(judge(w), works("tiny_voca", "Tiny Voca", false, true));
    }

    #[test]
    fn qwen3_tts_works_and_clones() {
        let w = cloning_mmproj("qwen3tts_gen", "qwen3tts_spkenc")
            .u32("clip.audio.num_mel_bins", 128)
            .u32("clip.gen.audio.embedding_length", 1024)
            .u32("clip.gen.audio.block_count", 5);
        assert_eq!(judge(w), works("qwen3tts_gen", "Qwen3-TTS", true, true));
    }

    #[test]
    fn chatterbox_turbo_works_and_clones() {
        let w = cloning_mmproj("chatterbox", "chatterbox_spkenc")
            .str("general.name", "chatterbox-turbo")
            .u32("clip.audio.num_mel_bins", 80)
            .u32("clip.audio.block_count", 0)
            .u32("clip.gen.audio.block_count", 6);
        assert_eq!(judge(w), works("chatterbox", "Chatterbox", true, true));
    }

    /// Chatterbox Multilingual's mmproj is the same kind as Turbo's: what sets it apart
    /// (`llama.classifier_free_guidance`) is in its backbone, which this verdict does not read.
    #[test]
    fn chatterbox_multilingual_reads_as_chatterbox_from_its_mmproj() {
        let w = cloning_mmproj("chatterbox", "chatterbox_spkenc").str("general.name", "chatterbox");
        assert_eq!(judge(w), works("chatterbox", "Chatterbox", true, true));
    }

    #[test]
    fn zonos3_works_and_clones() {
        let w = cloning_mmproj("zonos3_gen", "zonos3_spkenc")
            .u32("general.file_type", 0)
            .str("clip.gen.audio.model_variant", "keep2_plain")
            .str("clip.gen.audio.default_voice", "Savannah_en-American_F_1")
            .u32("clip.audio.num_mel_bins", 80);
        assert_eq!(judge(w), works("zonos3_gen", "ZONOS3", true, false));
    }

    /// The families the engine lists and nobody here has run: each works, untried, and clones
    /// only with a voice encoder (a `_spkenc` projector) in the file.
    #[test]
    fn the_untried_families_work_and_clone_only_with_a_voice_encoder() {
        // LFM3-Audio hears as well as speaks: its input encoder is not a voice encoder.
        assert_eq!(
            judge(cloning_mmproj("lfm3a_gen", "lfm3a")),
            works("lfm3a_gen", "LFM3-Audio", false, false)
        );
        assert_eq!(
            judge(cloning_mmproj("fish_s2_gen", "fish_s2_spkenc")),
            works("fish_s2_gen", "Fish Audio S2 Pro", true, false)
        );
        assert_eq!(
            judge(cloning_mmproj("voxcpm2_gen", "voxcpm2_spkenc")),
            works("voxcpm2_gen", "VoxCPM2", true, false)
        );
        // Drama 3 clones with Fish Audio's voice encoder.
        assert_eq!(
            judge(cloning_mmproj("drama3_gen", "fish_s2_spkenc")),
            works("drama3_gen", "Drama 3", true, false)
        );
        // Pocket TTS clones only with the weights that have the encoder.
        assert_eq!(
            judge(mmproj("pockettts_gen")),
            works("pockettts_gen", "Pocket TTS", false, false)
        );
        assert_eq!(
            judge(cloning_mmproj("pockettts_gen", "pockettts_spkenc")),
            works("pockettts_gen", "Pocket TTS", true, false)
        );
    }

    #[test]
    fn song_models_cant_run() {
        for projector in ["yue2_gen", "minimax_music3_gen"] {
            assert_eq!(
                judge(mmproj(projector)),
                cant(CantRun::Songs, Some(projector)),
                "{projector}"
            );
        }
    }

    /// Hibiki's mmproj has both an input encoder (`moshi`) and a speech part (`moshi_gen`),
    /// and speaks only through the engine's realtime endpoint.
    #[test]
    fn hibiki_works_only_in_live_conversation() {
        assert_eq!(
            judge(cloning_mmproj("moshi_gen", "moshi")),
            cant(CantRun::LiveOnly, Some("moshi_gen"))
        );
    }

    #[test]
    fn a_projector_the_pinned_engine_lacks_is_for_a_newer_version() {
        assert_eq!(
            judge(mmproj("futuretts_gen")),
            cant(CantRun::NewerEngine, Some("futuretts_gen"))
        );
        // A voice encoder beside it changes nothing.
        assert_eq!(
            judge(cloning_mmproj("futuretts_gen", "futuretts_spkenc")),
            cant(CantRun::NewerEngine, Some("futuretts_gen"))
        );
        // A speech part that names no kind, or an empty one, is no kind the engine has.
        let unnamed = Writer::new()
            .str("general.type", "mmproj")
            .bool("clip.has_gen_audio_encoder", true);
        assert_eq!(judge(unnamed), cant(CantRun::NewerEngine, None));
        assert_eq!(judge(mmproj("")), cant(CantRun::NewerEngine, None));
    }

    /// The projector type comes from a file off the internet and is shown: only a short plain
    /// word is passed on.
    #[test]
    fn an_unknown_projector_is_named_only_when_it_is_a_plain_word() {
        assert_eq!(
            judge(mmproj("muse-spark.audio_2")),
            cant(CantRun::NewerEngine, Some("muse-spark.audio_2"))
        );
        let long = "a".repeat(65);
        for odd in [
            "two words",
            "<b>bold</b>",
            "new\nline",
            "tts\u{202e}",
            long.as_str(),
        ] {
            assert_eq!(
                judge(mmproj(odd)),
                cant(CantRun::NewerEngine, None),
                "{odd:?}"
            );
        }
        assert_eq!(
            judge(mmproj(&"a".repeat(64))),
            cant(CantRun::NewerEngine, Some(&"a".repeat(64)))
        );
    }

    #[test]
    fn a_file_without_a_speech_part_has_no_speech_part() {
        let none = cant(CantRun::NoSpeechPart, None);
        // A picture mmproj, and an mmproj that hears without speaking.
        let vision = Writer::new()
            .str("general.architecture", "clip")
            .str("general.type", "mmproj")
            .bool("clip.has_vision_encoder", true)
            .str("clip.projector_type", "gemma3");
        let hears = Writer::new()
            .str("general.type", "mmproj")
            .bool("clip.has_audio_encoder", true)
            .str("clip.audio.projector_type", "voxtral");
        // The speech part switched off, with its kind still named.
        let off = Writer::new()
            .str("general.type", "mmproj")
            .bool("clip.has_gen_audio_encoder", false)
            .str("clip.gen.audio.projector_type", "kokoro");
        // A backbone (Kokoro's, Soprano's) is a model, whatever else it says.
        let backbone = Writer::new()
            .str("general.architecture", "kokoro")
            .str("general.type", "model")
            .bool("clip.has_gen_audio_encoder", true)
            .str("clip.gen.audio.projector_type", "kokoro");
        // No `general.type` at all, a type that is not a string, and an empty header.
        let untyped = Writer::new()
            .bool("clip.has_gen_audio_encoder", true)
            .str("clip.gen.audio.projector_type", "kokoro");
        let odd_type = Writer::new()
            .u32("general.type", 1)
            .bool("clip.has_gen_audio_encoder", true);
        // The flag as something that is not a yes or a no.
        let odd_flag = Writer::new()
            .str("general.type", "mmproj")
            .str("clip.has_gen_audio_encoder", "true")
            .str("clip.gen.audio.projector_type", "kokoro");
        for (what, w) in [
            ("vision", vision),
            ("hears", hears),
            ("off", off),
            ("backbone", backbone),
            ("untyped", untyped),
            ("odd type", odd_type),
            ("odd flag", odd_flag),
            ("empty", Writer::new()),
        ] {
            let header = read_prefix(&w.build()).unwrap();
            assert!(!is_speech_mmproj(&header), "{what}");
            assert_eq!(judge_mmproj(&header), none, "{what}");
        }
        let speech = read_prefix(&mmproj("soprano").build()).unwrap();
        assert!(is_speech_mmproj(&speech));
    }

    /// Converters have written yes and no as GGUF booleans and as integers.
    #[test]
    fn yes_and_no_may_be_booleans_or_integers() {
        let with = |speaks: Writer, hears: fn(Writer) -> Writer| {
            judge(hears(
                speaks.str("clip.gen.audio.projector_type", "qwen3tts_gen"),
            ))
        };
        let typed = || Writer::new().str("general.type", "mmproj");
        let encoder =
            |w: Writer| -> Writer { w.str("clip.audio.projector_type", "qwen3tts_spkenc") };
        let clones = works("qwen3tts_gen", "Qwen3-TTS", true, true);
        let speaks = works("qwen3tts_gen", "Qwen3-TTS", false, true);
        assert_eq!(
            with(typed().u32("clip.has_gen_audio_encoder", 1), |w| {
                w.u32("clip.has_audio_encoder", 1)
                    .str("clip.audio.projector_type", "qwen3tts_spkenc")
            }),
            clones
        );
        assert_eq!(
            with(typed().u64("clip.has_gen_audio_encoder", 1), |w| {
                w.u64("clip.has_audio_encoder", 0)
                    .str("clip.audio.projector_type", "qwen3tts_spkenc")
            }),
            speaks
        );
        assert_eq!(
            judge(encoder(
                typed()
                    .u32("clip.has_gen_audio_encoder", 0)
                    .str("clip.gen.audio.projector_type", "qwen3tts_gen")
            )),
            cant(CantRun::NoSpeechPart, None)
        );
    }

    /// It clones only with both: the encoder switched on, and an encoder that is a voice
    /// encoder. Hibiki and the models that hear set the first without the second.
    #[test]
    fn cloning_needs_the_encoder_on_and_a_voice_encoder() {
        let speaks = works("chatterbox", "Chatterbox", false, true);
        // No encoder key and no kind.
        assert_eq!(judge(mmproj("chatterbox")), speaks);
        // Switched on, with no kind or another kind.
        assert_eq!(
            judge(mmproj("chatterbox").bool("clip.has_audio_encoder", true)),
            speaks
        );
        assert_eq!(judge(cloning_mmproj("chatterbox", "whisper")), speaks);
        assert_eq!(
            judge(cloning_mmproj("chatterbox", "chatterbox_spkenc_v2")),
            speaks
        );
        // A voice encoder named, and switched off or not switched on.
        assert_eq!(
            judge(
                mmproj("chatterbox")
                    .bool("clip.has_audio_encoder", false)
                    .str("clip.audio.projector_type", "chatterbox_spkenc")
            ),
            speaks
        );
        assert_eq!(
            judge(mmproj("chatterbox").str("clip.audio.projector_type", "chatterbox_spkenc")),
            speaks
        );
    }

    /// The engine reads `clip.projector_type` first and the speech part's own key only when
    /// that one is empty (tools/mtmd/mtmd-model.cpp), so the verdict does too.
    #[test]
    fn the_projector_is_read_as_the_engine_reads_it() {
        let general = Writer::new()
            .str("general.type", "mmproj")
            .bool("clip.has_gen_audio_encoder", true)
            .str("clip.projector_type", "soprano");
        assert_eq!(judge(general), works("soprano", "Soprano", false, true));
        let both = mmproj("kokoro").str("clip.projector_type", "soprano");
        assert_eq!(judge(both), works("soprano", "Soprano", false, true));
        let empty_general = mmproj("kokoro").str("clip.projector_type", "");
        assert_eq!(judge(empty_general), works("kokoro", "Kokoro", false, true));
    }

    /// The webview's `VoiceVerdict` and `CantRunReason`, key for key.
    #[test]
    fn a_verdict_is_written_as_the_webview_reads_it() {
        assert_eq!(
            serde_json::to_value(works("kokoro", "Kokoro", false, true)).unwrap(),
            json!({
                "kind": "works",
                "family": "kokoro",
                "familyName": "Kokoro",
                "clones": false,
                "tried": true
            })
        );
        assert_eq!(
            serde_json::to_value(cant(CantRun::NewerEngine, Some("futuretts_gen"))).unwrap(),
            json!({ "kind": "cantRun", "reason": "newerEngine", "projector": "futuretts_gen" })
        );
        assert_eq!(
            serde_json::to_value(cant(CantRun::NoSpeechPart, None)).unwrap(),
            json!({ "kind": "cantRun", "reason": "noSpeechPart", "projector": null })
        );
        for (reason, word) in [
            (CantRun::NoSpeechPart, "noSpeechPart"),
            (CantRun::NewerEngine, "newerEngine"),
            (CantRun::Songs, "songs"),
            (CantRun::LiveOnly, "liveOnly"),
            (CantRun::NoBackbone, "noBackbone"),
            (CantRun::NotRead, "notRead"),
        ] {
            assert_eq!(serde_json::to_value(reason).unwrap(), json!(word));
            assert_eq!(
                serde_json::from_value::<CantRun>(json!(word)).unwrap(),
                reason
            );
        }
        for verdict in [
            works("qwen3tts_gen", "Qwen3-TTS", true, true),
            cant(CantRun::Songs, Some("yue2_gen")),
            cant(CantRun::NotRead, None),
        ] {
            let written = serde_json::to_string(&verdict).unwrap();
            assert_eq!(
                serde_json::from_str::<VoiceVerdict>(&written).unwrap(),
                verdict
            );
        }
    }

    // ---- both files --------------------------------------------------------------------------

    /// The first keys of a real backbone: its kind and type.
    fn backbone(architecture: &str) -> Writer {
        Writer::new()
            .str("general.architecture", architecture)
            .str("general.type", "model")
    }

    fn pair(backbone: Writer, mmproj: Writer) -> VoiceVerdict {
        let (backbone, mmproj) = (backbone.build(), mmproj.build());
        judge_pair(
            &read_prefix(&backbone).unwrap(),
            &read_prefix(&mmproj).unwrap(),
        )
    }

    #[test]
    fn a_pair_works_when_its_mmproj_works_and_its_backbone_is_a_model() {
        // Soprano's backbone is an ordinary chat kind: it is the mmproj that makes it speak.
        assert_eq!(
            pair(backbone("qwen3"), mmproj("soprano")),
            works("soprano", "Soprano", false, true)
        );
        assert_eq!(
            pair(
                backbone("qwen3tts"),
                cloning_mmproj("qwen3tts_gen", "qwen3tts_spkenc")
            ),
            works("qwen3tts_gen", "Qwen3-TTS", true, true)
        );
        // The mmproj's own refusal comes first.
        assert_eq!(
            pair(backbone("yue"), mmproj("yue2_gen")),
            cant(CantRun::Songs, Some("yue2_gen"))
        );
        // A second mmproj, or a file that names no kind, is no model file to go with it.
        for not_a_model in [mmproj("kokoro"), Writer::new().str("general.type", "model")] {
            assert_eq!(
                pair(not_a_model, mmproj("kokoro")),
                cant(CantRun::NoBackbone, Some("kokoro"))
            );
        }
    }

    #[test]
    fn the_default_voice_is_the_mmproj_s_own_when_it_is_a_plain_word() {
        let read = |w: Writer| default_voice(&read_prefix(&w.build()).unwrap());
        assert_eq!(
            read(mmproj("kokoro").str("clip.gen.audio.default_voice", "af_heart")),
            Some("af_heart".to_owned())
        );
        assert_eq!(
            read(
                mmproj("zonos3_gen")
                    .str("clip.gen.audio.default_voice", "Savannah_en-American_F_1")
            ),
            Some("Savannah_en-American_F_1".to_owned())
        );
        assert_eq!(read(mmproj("soprano")), None);
        assert_eq!(
            read(mmproj("kokoro").str("clip.gen.audio.default_voice", "")),
            None
        );
        assert_eq!(
            read(mmproj("kokoro").str("clip.gen.audio.default_voice", "<b>not a name</b>")),
            None
        );
    }

    #[test]
    fn only_qwen3_tts_is_known_to_have_no_voices_of_its_own() {
        for f in FAMILIES {
            assert_eq!(
                has_no_voices_of_its_own(f.projector),
                f.projector == "qwen3tts_gen",
                "{}",
                f.projector
            );
        }
    }

    // ---- the real files ----------------------------------------------------------------------

    /// The real model files (git-ignored, not in CI): `.cache/models/voice/` at the root.
    fn real_file(name: &str, size: u64) -> Option<PathBuf> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../.cache/models/voice")
            .join(name);
        match std::fs::metadata(&path) {
            Ok(m) if m.len() == size => Some(path),
            Ok(m) => {
                eprintln!(
                    "skipped {name}: {} of {size} bytes are there (still downloading?)",
                    m.len()
                );
                None
            }
            Err(_) => {
                eprintln!("skipped {name}: not in .cache/models/voice");
                None
            }
        }
    }

    /// The six real mmproj files, each of the size Hugging Face lists for it at its pinned
    /// revision, read whole from disk. Skipped with a note where a file is absent or incomplete.
    #[test]
    fn real_mmproj_files_get_their_verdicts_if_available() {
        let mut judged = 0;
        for (name, size, verdict) in [
            (
                "mmproj-Soprano-1.1-80M-F16.gguf",
                60_821_216,
                works("soprano", "Soprano", false, true),
            ),
            (
                "mmproj-Kokoro-82M-F16.gguf",
                208_456_512,
                works("kokoro", "Kokoro", false, true),
            ),
            (
                "mmproj-tiny-voca-F32.gguf",
                13_641_888,
                works("tiny_voca", "Tiny Voca", false, true),
            ),
            (
                "mmproj-Qwen3-TTS-12Hz-1.7B-Base-Q8_0.gguf",
                446_422_912,
                works("qwen3tts_gen", "Qwen3-TTS", true, true),
            ),
            (
                "mmproj-chatterbox-turbo-F16.gguf",
                555_371_392,
                works("chatterbox", "Chatterbox", true, true),
            ),
            (
                "mmproj-chatterbox-F16.gguf",
                595_185_120,
                works("chatterbox", "Chatterbox", true, true),
            ),
        ] {
            let Some(path) = real_file(name, size) else {
                continue;
            };
            let header = read_file(&path).unwrap();
            assert!(is_speech_mmproj(&header), "{name}");
            assert_eq!(judge_mmproj(&header), verdict, "{name}");
            eprintln!("{name}: {:?}", judge_mmproj(&header));
            judged += 1;
        }
        eprintln!("judged {judged} of 6 real mmproj files");
    }

    /// A backbone on its own is never a voice model, and its architecture does not say it is
    /// one's: Soprano's and both Chatterboxes' are ordinary chat architectures. Only the first
    /// bytes are read, as the app reads a backbone: Kokoro's metadata is 38 MB of
    /// pronunciations, and its kind and type are its first keys.
    #[test]
    fn real_backbones_have_no_speech_part_if_available() {
        use std::io::Read;
        for (name, size, architecture, speech_kind) in [
            ("Soprano-1.1-80M-Q8_0.gguf", 84_921_216, "qwen3", false),
            ("Kokoro-82M-F32.gguf", 61_774_240, "kokoro", true),
            ("tiny-voca-F32.gguf", 12_169_280, "tiny-voca", true),
            (
                "Qwen3-TTS-12Hz-1.7B-Base-Q4_K_M.gguf",
                1_035_965_280,
                "qwen3tts",
                true,
            ),
            ("chatterbox-turbo-Q8_0.gguf", 481_791_712, "gpt2", false),
            ("chatterbox-Q8_0.gguf", 558_520_640, "llama", false),
        ] {
            let Some(path) = real_file(name, size) else {
                continue;
            };
            let mut first = Vec::new();
            std::fs::File::open(&path)
                .unwrap()
                .take(64 * 1024)
                .read_to_end(&mut first)
                .unwrap();
            let header = read_prefix(&first).unwrap();
            assert_eq!(header.architecture(), Some(architecture), "{name}");
            assert_eq!(header.get_str("general.type"), Some("model"), "{name}");
            assert_eq!(crate::arch::is_speech(architecture), speech_kind, "{name}");
            assert!(crate::arch::is_supported(architecture), "{name}");
            assert!(!is_speech_mmproj(&header), "{name}");
            assert_eq!(
                judge_mmproj(&header),
                cant(CantRun::NoSpeechPart, None),
                "{name}"
            );
        }
    }

    // ---- the catalog's voices ----------------------------------------------------------------

    /// One chat model and two usable voice entries (`sample-reader`, ranked first, and
    /// `sample-cloner`). Every name, repository and number is made up; each licence hash is
    /// its bundled text's.
    const VOICES: &str = include_str!("../tests/fixtures/catalog/voices.json");
    /// One chat model beside made-up picture and video entries, and no `voices`.
    const GEN: &str = include_str!("../tests/fixtures/catalog/generators.json");
    /// The signed 0.0.5 test catalog: from before `voices`.
    const OLD: &str = include_str!("../tests/fixtures/catalog/models.json");

    /// The fixture after `change` to its whole JSON.
    fn read_with(change: impl FnOnce(&mut Value)) -> VoiceCatalog {
        let mut v: Value = serde_json::from_str(VOICES).unwrap();
        change(&mut v);
        voice_catalog(&Catalog::parse(&v.to_string()).unwrap())
    }

    /// The fixture after `change` to `sample-reader`.
    fn read_changed(change: impl FnOnce(&mut Value)) -> VoiceCatalog {
        read_with(|v| change(&mut v["voices"]["sample-reader"]))
    }

    fn ids(c: &VoiceCatalog) -> Vec<&str> {
        c.entries.iter().map(|e| e.id.as_str()).collect()
    }

    fn reason(c: &VoiceCatalog, id: &str) -> Option<String> {
        c.hidden
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.reason.clone())
    }

    /// `sample-reader` with `change` is hidden, for exactly `why`, and only it.
    fn hidden_for(why: &str, change: impl FnOnce(&mut Value)) {
        let c = read_changed(change);
        assert_eq!(reason(&c, "sample-reader").as_deref(), Some(why));
        assert_eq!(ids(&c), ["sample-cloner"], "{why}");
        assert_eq!(c.hidden.len(), 1, "{why}");
    }

    #[test]
    fn the_fixtures_entries_are_read() {
        let c = voice_catalog(&Catalog::parse(VOICES).unwrap());
        assert_eq!(c.hidden, []);
        // In the catalog's order, not the ids'.
        assert_eq!(ids(&c), ["sample-reader", "sample-cloner"]);
        let reader = &c.entries[0];
        assert_eq!(
            (reader.name.as_str(), reader.family.as_str()),
            ("Sample Reader 80M", "kokoro")
        );
        assert_eq!(reader.family_name, "Kokoro", "its family's, from FAMILIES");
        assert!(!reader.clones);
        assert_eq!(
            (reader.voices_note.as_str(), reader.languages_note.as_str()),
            ("12 built-in voices", "English")
        );
        assert_eq!(reader.languages, ["en"]);
        assert_eq!(reader.why, "Reading aloud, fast on any computer");
        assert_eq!(reader.repo, "example-quants/Sample-Reader-80M-GGUF");
        assert_eq!(reader.revision, "2".repeat(40));
        assert_eq!(
            reader.backbone,
            VoicePart {
                path: "Sample-Reader-80M-F32.gguf".into(),
                size: 61_000_000,
                sha256: "b".repeat(64),
            }
        );
        assert_eq!(reader.mmproj.path, "mmproj-Sample-Reader-80M-F16.gguf");
        assert_eq!(reader.total_bytes(), 61_000_000 + 208_000_000);
        assert_eq!(reader.licence.id, "apache-2.0");
        assert_eq!(reader.licence.commercial_outputs, Commercial::Yes);
        assert_eq!(
            reader.licence.plain_words,
            "Free for any use, including commercial."
        );

        let cloner = &c.entries[1];
        assert_eq!(
            (cloner.family.as_str(), cloner.family_name.as_str()),
            ("chatterbox", "Chatterbox")
        );
        assert!(cloner.clones);
        assert_eq!(cloner.languages, ["en", "fr"]);
        assert_eq!(cloner.licence.id, "mit");
    }

    /// 0.5.0 (F3): an entry may say when and where it passed a try-out on real hardware, in
    /// the shape of a chat model's `tested`; the mark is read, and written back as it came.
    #[test]
    fn a_voice_entry_may_carry_a_tested_mark() {
        let mark = json!({
            "llamaBuild": "b12774",
            "date": "2026-12-12",
            "hardware": "Windows AMD64 Vulkan0"
        });
        let c = read_changed(|e| e["tested"] = mark.clone());
        assert_eq!(c.hidden, []);
        assert_eq!(ids(&c), ["sample-reader", "sample-cloner"]);
        assert_eq!(
            c.entries[0].tested,
            Some(Tested {
                llama_build: "b12774".into(),
                date: "2026-12-12".into(),
                hardware: Some("Windows AMD64 Vulkan0".into()),
            })
        );
        assert_eq!(c.entries[1].tested, None, "only the entry that says so");
        assert_eq!(serde_json::to_value(&c.entries[0]).unwrap()["tested"], mark);
        // A mark without its build and date is not one: the entry is hidden, as it is for any
        // other value of the wrong shape.
        for odd in [json!("yes"), json!({ "date": "2026-12-12" })] {
            let c = read_changed(|e| e["tested"] = odd.clone());
            let why = reason(&c, "sample-reader").unwrap_or_default();
            assert!(why.starts_with("not a valid entry"), "{odd}: {why}");
            assert_eq!(ids(&c), ["sample-cloner"], "{odd}");
        }
    }

    /// An entry without the mark (every entry before 0.5.0) reads as before, untested; `null`
    /// (how the chat models write "not tested") is the same, and neither is written back.
    #[test]
    fn an_entry_without_tested_still_parses() {
        let c = voice_catalog(&Catalog::parse(VOICES).unwrap());
        assert_eq!(c.hidden, []);
        assert_eq!(ids(&c), ["sample-reader", "sample-cloner"]);
        assert!(c.entries.iter().all(|e| e.tested.is_none()));
        let c = read_changed(|e| e["tested"] = Value::Null);
        assert_eq!(c.hidden, []);
        assert!(c.entries.iter().all(|e| e.tested.is_none()));
        for e in &c.entries {
            let written = serde_json::to_value(e).unwrap();
            assert!(written.get("tested").is_none(), "{}", e.id);
        }
    }

    /// The keys later code and the webview's `SuggestedVoiceModel` are made from.
    #[test]
    fn an_entry_is_written_in_camel_case() {
        let c = voice_catalog(&Catalog::parse(VOICES).unwrap());
        let written = serde_json::to_value(&c.entries[0]).unwrap();
        let keys: Vec<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "backbone",
                "clones",
                "family",
                "familyName",
                "id",
                "languages",
                "languagesNote",
                "licence",
                "mmproj",
                "name",
                "repo",
                "revision",
                "talk",
                "voicesNote",
                "why"
            ]
        );
        assert_eq!(
            written["backbone"],
            json!({
                "path": "Sample-Reader-80M-F32.gguf",
                "size": 61_000_000,
                "sha256": "b".repeat(64)
            })
        );
        assert_eq!(written["licence"]["commercialOutputs"], "yes");
        assert_eq!(
            serde_json::from_value::<VoiceEntry>(written).unwrap(),
            c.entries[0]
        );
    }

    #[test]
    fn entries_come_in_the_catalogs_order_then_by_id() {
        let order = |reader: Value, cloner: Value| {
            let c = read_with(|v| {
                for (id, order) in [("sample-reader", &reader), ("sample-cloner", &cloner)] {
                    let e = v["voices"][id].as_object_mut().unwrap();
                    if order.is_null() {
                        e.remove("order");
                    } else {
                        e.insert("order".into(), order.clone());
                    }
                }
            });
            assert_eq!(c.hidden, []);
            c.entries.into_iter().map(|e| e.id).collect::<Vec<_>>()
        };
        assert_eq!(
            order(json!(2), json!(1)),
            ["sample-cloner", "sample-reader"]
        );
        assert_eq!(
            order(json!(1), json!(2)),
            ["sample-reader", "sample-cloner"]
        );
        // The same place, or none: by id. An entry with no place comes after one with.
        assert_eq!(
            order(json!(3), json!(3)),
            ["sample-cloner", "sample-reader"]
        );
        assert_eq!(
            order(Value::Null, Value::Null),
            ["sample-cloner", "sample-reader"]
        );
        assert_eq!(
            order(json!(7), Value::Null),
            ["sample-reader", "sample-cloner"]
        );
    }

    #[test]
    fn a_revision_that_is_not_a_commit_hides_the_entry() {
        for revision in [
            json!("main"),
            json!("2".repeat(39)),
            json!("2".repeat(41)),
            json!("A".repeat(40)),
            json!("g".repeat(40)),
            json!(""),
        ] {
            hidden_for("a file is not pinned", |e| e["revision"] = revision);
        }
    }

    #[test]
    fn a_sha256_that_is_not_lowercase_hex_hides_the_entry() {
        for (part, sha256) in [
            ("backbone", json!("b".repeat(63))),
            ("backbone", json!("B".repeat(64))),
            ("mmproj", json!("g".repeat(64))),
            ("mmproj", json!("c".repeat(65))),
            ("mmproj", json!("")),
        ] {
            hidden_for("a file is not pinned", |e| e[part]["sha256"] = sha256);
        }
    }

    #[test]
    fn a_size_of_nothing_hides_the_entry() {
        for part in ["backbone", "mmproj"] {
            hidden_for("a file is not pinned", |e| e[part]["size"] = json!(0));
        }
    }

    #[test]
    fn a_path_that_is_not_a_gguf_file_hides_the_entry() {
        for (part, path) in [
            ("backbone", "Sample-Reader-80M-F32.safetensors"),
            ("backbone", "Sample-Reader-80M-F32.bin"),
            ("mmproj", "mmproj-Sample-Reader-80M-F16.gguf.part"),
            ("mmproj", "mmproj-Sample-Reader-80M-F16"),
            ("mmproj", "gguf"),
        ] {
            hidden_for("a file is not a .gguf file", |e| {
                e[part]["path"] = json!(path)
            });
        }
        // Whatever the case, and in a folder.
        let c = read_changed(|e| {
            e["backbone"]["path"] = json!("f32/Sample-Reader-80M-F32.GGUF");
        });
        assert_eq!(c.hidden, []);
        assert_eq!(c.entries[0].backbone.path, "f32/Sample-Reader-80M-F32.GGUF");
    }

    /// A repository or a path that is not one could point a download anywhere.
    #[test]
    fn a_repository_or_path_that_is_not_one_hides_the_entry() {
        for repo in ["no-owner", "example/../evil", "", "a/b/c"] {
            hidden_for("a file is not pinned", |e| e["repo"] = json!(repo));
        }
        for (part, path) in [
            ("backbone", "../Sample-Reader-80M-F32.gguf"),
            ("backbone", "/Sample-Reader-80M-F32.gguf"),
            ("mmproj", "a/../../mmproj.gguf"),
            ("mmproj", "C:\\mmproj.gguf"),
            ("mmproj", ""),
        ] {
            hidden_for("a file is not pinned", |e| e[part]["path"] = json!(path));
        }
    }

    #[test]
    fn a_family_this_build_does_not_have_hides_the_entry() {
        for family in ["futuretts_gen", "Kokoro", "qwen3tts", "kokoro_spkenc", ""] {
            hidden_for("unknown family", |e| e["family"] = json!(family));
        }
    }

    #[test]
    fn a_family_that_does_not_make_speech_hides_the_entry() {
        for family in ["yue2_gen", "minimax_music3_gen", "moshi_gen"] {
            hidden_for("its family does not make speech", |e| {
                e["family"] = json!(family);
            });
        }
        // Every family that does is taken.
        for f in FAMILIES.iter().filter(|f| f.kind == Speech) {
            let c = read_changed(|e| e["family"] = json!(f.projector));
            assert_eq!(c.hidden, [], "{}", f.projector);
            assert_eq!(c.entries[0].family_name, f.name);
        }
    }

    #[test]
    fn an_entry_without_a_licence_is_hidden() {
        hidden_for("no licence", |e| {
            e.as_object_mut().unwrap().remove("licence");
        });
        hidden_for("no licence", |e| e["licence"] = Value::Null);
        hidden_for("no licence", |e| e["licence"]["id"] = json!(""));
        hidden_for("no licence", |e| {
            e["licence"].as_object_mut().unwrap().remove("id");
        });
    }

    #[test]
    fn a_licence_hash_is_the_bundled_texts() {
        hidden_for("licence text does not match", |e| {
            e["licence"]["sha256"] = json!("0".repeat(64));
        });
        // Whatever the case of the id, as in Studio.
        hidden_for("licence text does not match", |e| {
            e["licence"]["id"] = json!("Apache-2.0");
            e["licence"]["sha256"] = json!("ab".repeat(32));
        });
        // MIT's text is bundled too: the Apache text's hash is not MIT's.
        let c = read_with(|v| {
            let apache = v["voices"]["sample-reader"]["licence"]["sha256"].clone();
            v["voices"]["sample-cloner"]["licence"]["sha256"] = apache;
        });
        assert_eq!(
            reason(&c, "sample-cloner").as_deref(),
            Some("licence text does not match")
        );
        assert_eq!(ids(&c), ["sample-reader"]);
    }

    /// Studio's rule: a licence id with no bundled text keeps its own pinned SHA-256, which
    /// must be one.
    #[test]
    fn a_licence_without_a_bundled_text_keeps_its_own_hash() {
        let c = read_changed(|e| {
            e["licence"]["id"] = json!("example-licence");
            e["licence"]["sha256"] = json!("ab".repeat(32));
        });
        assert_eq!(c.hidden, []);
        assert_eq!(c.entries[0].licence.id, "example-licence");
        assert_eq!(c.entries[0].licence.sha256, "ab".repeat(32));
        for sha256 in ["", "ab", &"AB".repeat(32), &"g".repeat(64)] {
            hidden_for("its licence is not pinned", |e| {
                e["licence"]["id"] = json!("example-licence");
                e["licence"]["sha256"] = json!(sha256);
            });
        }
    }

    #[test]
    fn an_entry_that_cannot_be_read_says_why() {
        for change in [
            (|e| e["backbone"]["size"] = json!("big")) as fn(&mut Value),
            |e| {
                e.as_object_mut().unwrap().remove("mmproj");
            },
            |e| e["licence"]["commercialOutputs"] = json!("maybe"),
            |e| *e = json!(5),
            |e| *e = json!(["sample"]),
        ] {
            let c = read_changed(change);
            let why = reason(&c, "sample-reader").unwrap();
            assert!(why.starts_with("not a valid entry: "), "{why}");
            assert_eq!(ids(&c), ["sample-cloner"]);
        }
    }

    /// The canonical MIT text from SPDX's licence list (license-list-data v3.27.0,
    /// `text/MIT.txt`), byte for byte (`.gitattributes` keeps Git from changing its line
    /// endings on Windows, which would change the hash).
    #[test]
    fn the_bundled_mit_text_is_the_canonical_one() {
        assert_eq!(VOICE_LICENCE_TEXTS.len(), 1);
        let (id, text) = VOICE_LICENCE_TEXTS[0];
        assert_eq!(id, "mit");
        assert_eq!(
            sha256_hex(text.as_bytes()),
            "b05785f9f18e6716bab63424b11454513b9943a222595b70411009202fc592b5"
        );
        assert!(text.starts_with("MIT License\n\nCopyright (c) <year> <copyright holders>\n"));
    }

    /// MIT's text is Voice's alone. The signed catalog's Studio rows named `mit` pin a
    /// publisher's own page, so Studio's list cannot take the text (its check would refuse
    /// those rows), and no licence id has a text in both lists.
    #[test]
    fn no_licence_id_has_two_bundled_texts() {
        for (id, _) in VOICE_LICENCE_TEXTS {
            assert!(
                !BUNDLED_LICENCE_TEXTS
                    .iter()
                    .any(|(studio, _)| studio.eq_ignore_ascii_case(id)),
                "{id} has two texts"
            );
        }
        let studio = crate::gen_catalog::gen_catalog(&Catalog::bundled(), u32::MAX);
        assert!(studio.companions.licenses.contains_key("mit"));
    }

    /// A catalog from before `voices` gives no entries and hides nothing.
    /// (`voices` of the wrong shape is in `catalog::tests`, the one test that may reach the
    /// warning it logs.)
    #[test]
    fn a_catalog_from_before_voices_has_none() {
        for old in [OLD, GEN] {
            let c = Catalog::parse(old).unwrap();
            assert!(c.voices.is_empty());
            assert_eq!(voice_catalog(&c), VoiceCatalog::default());
        }
    }

    /// One bad voice entry, or all of them, never costs the chat or Studio their models.
    #[test]
    fn broken_voices_never_fail_the_rest_of_the_catalog() {
        let mut v: Value = serde_json::from_str(BUNDLED).unwrap();
        let good = Catalog::bundled();
        v["voices"] = json!({ "x": 5, "y": { "name": "Y" }, "z": null });
        let c = Catalog::parse(&v.to_string()).unwrap();
        let voices = voice_catalog(&c);
        assert_eq!(voices.entries, []);
        let hidden: Vec<&str> = voices.hidden.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(hidden, ["x", "y", "z"]);
        assert_eq!(c.models, good.models);
        assert_eq!(c.tiers, good.tiers);
        assert_eq!(c.generators, good.generators);
        assert_eq!(c.generator_families, good.generator_families);
        assert_eq!(c.companions, good.companions);
        let studio = crate::gen_catalog::gen_catalog(&c, u32::MAX);
        assert_eq!(studio, crate::gen_catalog::gen_catalog(&good, u32::MAX));
        assert!(!studio.entries.is_empty() && !studio.companions.files.is_empty());
    }

    // ---- the bundled catalog -----------------------------------------------------------------

    /// The four suggested models of the design (6.3), in its order, each with its pins as
    /// Hugging Face listed them on 2026-11-30: repository, revision, and each file's name, size
    /// and SHA-256.
    #[test]
    fn the_bundled_catalog_suggests_four_voice_models() {
        let c = voice_catalog(&Catalog::bundled());
        assert_eq!(c.hidden, []);
        let pins: Vec<_> = c
            .entries
            .iter()
            .map(|e| {
                (
                    e.id.as_str(),
                    e.name.as_str(),
                    e.family.as_str(),
                    e.clones,
                    e.repo.as_str(),
                    e.revision.as_str(),
                    (
                        e.backbone.path.as_str(),
                        e.backbone.size,
                        e.backbone.sha256.as_str(),
                    ),
                    (
                        e.mmproj.path.as_str(),
                        e.mmproj.size,
                        e.mmproj.sha256.as_str(),
                    ),
                    e.licence.id.as_str(),
                )
            })
            .collect();
        assert_eq!(
            pins,
            [
                (
                    "kokoro-82m-f32",
                    "Kokoro 82M",
                    "kokoro",
                    false,
                    "ggml-org/Kokoro-82M-GGUF",
                    "ed4a98eab16351c7d803ff011e88267a5b036666",
                    (
                        "Kokoro-82M-F32.gguf",
                        61_774_240,
                        "be19298184f1a2577eb20e4689f1e2b315cbf474c39e113f192991fef3c85c6e"
                    ),
                    (
                        "mmproj-Kokoro-82M-F16.gguf",
                        208_456_512,
                        "071d20f53b7c5d64b08a24bff5dfb77c2ea0df843a7c6c2356998a735ec6929d"
                    ),
                    "apache-2.0"
                ),
                (
                    "soprano-1.1-80m-q8",
                    "Soprano 1.1 80M",
                    "soprano",
                    false,
                    "ggml-org/Soprano-1.1-80M-GGUF",
                    "29f9f7b1871033ff9f35aa08cc6c44d2f324809a",
                    (
                        "Soprano-1.1-80M-Q8_0.gguf",
                        84_921_216,
                        "749b45e4cfecdde096d15def0ad9311453dcaff2ad44685278281e1d0d48bb2a"
                    ),
                    (
                        "mmproj-Soprano-1.1-80M-F16.gguf",
                        60_821_216,
                        "6ffe378cf5a89512bcd78d87f1b0bbcc95f76afdddaab44896bc11f144c08286"
                    ),
                    "apache-2.0"
                ),
                (
                    "qwen3-tts-1.7b-base-q4km",
                    "Qwen3-TTS 1.7B Base",
                    "qwen3tts_gen",
                    true,
                    "ggml-org/Qwen3-TTS-12Hz-1.7B-Base-GGUF",
                    "ca27d74bc954b73dadab5b71ca265d87fc861a7c",
                    (
                        "Qwen3-TTS-12Hz-1.7B-Base-Q4_K_M.gguf",
                        1_035_965_280,
                        "8d18c94acb2addd042f97da63c98be144eafa76d0d9495177eab65130cf85129"
                    ),
                    (
                        "mmproj-Qwen3-TTS-12Hz-1.7B-Base-Q8_0.gguf",
                        446_422_912,
                        "6fd65188839bcd6ecc91b277ad471e22a0edfada4699a0fe82f1165c18cfcce2"
                    ),
                    "apache-2.0"
                ),
                (
                    "chatterbox-turbo-q8",
                    "Chatterbox Turbo",
                    "chatterbox",
                    true,
                    "ggml-org/chatterbox-turbo-GGUF",
                    "66f0393558d0ac1e0337e23a4d15f26e8eca0e12",
                    (
                        "chatterbox-turbo-Q8_0.gguf",
                        481_791_712,
                        "c3b93d3c65327ef5affbdf6c7975475782bb29bc70357c7e863e2d564cadf70f"
                    ),
                    (
                        "mmproj-chatterbox-turbo-F16.gguf",
                        555_371_392,
                        "de86b2ead959ba7ffc487ac2ba278e99aed0ef3b5bd04f083352b36c9b86738f"
                    ),
                    "mit"
                ),
            ]
        );
    }

    /// What the bundled entries say is what the app shows and downloads: every licence is
    /// free for any use with its text bundled, every note is a short line, and the sizes are
    /// the design's (270 MB, 146 MB, 1.5 GB, 1.0 GB).
    #[test]
    fn the_bundled_voice_entries_are_usable() {
        let c = voice_catalog(&Catalog::bundled());
        assert_eq!(c.entries.len(), 4);
        let megabytes: Vec<u64> = c
            .entries
            .iter()
            .map(|e| (e.total_bytes() + 500_000) / 1_000_000)
            .collect();
        assert_eq!(megabytes, [270, 146, 1482, 1037]);
        for e in &c.entries {
            let family = family(&e.family).unwrap();
            assert_eq!((family.kind, family.name), (Speech, e.family_name.as_str()));
            assert_eq!(e.licence.commercial_outputs, Commercial::Yes, "{}", e.id);
            let text = BUNDLED_LICENCE_TEXTS
                .iter()
                .chain(VOICE_LICENCE_TEXTS)
                .find(|(id, _)| *id == e.licence.id)
                .unwrap_or_else(|| panic!("{}: no bundled text for {}", e.id, e.licence.id))
                .1;
            assert_eq!(e.licence.sha256, sha256_hex(text.as_bytes()), "{}", e.id);
            assert!(
                e.licence.url.starts_with("https://huggingface.co/")
                    && e.licence.url.contains("/blob/"),
                "{}: the publisher's page at a pinned revision",
                e.id
            );
            for (what, line) in [
                ("name", &e.name),
                ("voicesNote", &e.voices_note),
                ("languagesNote", &e.languages_note),
                ("why", &e.why),
            ] {
                assert!(
                    !line.trim().is_empty() && line.chars().count() <= 100,
                    "{}: {what}",
                    e.id
                );
                assert!(!line.chars().any(char::is_control), "{}: {what}", e.id);
            }
            assert!(!e.languages.is_empty(), "{}", e.id);
            assert!(e.backbone.path != e.mmproj.path, "{}", e.id);
        }
        assert!(
            voice_catalog(&Catalog::bundled())
                .entries
                .iter()
                .filter(|e| e.talk)
                .count()
                <= 1,
            "at most one bundled voice may carry talk=true"
        );
    }

    #[test]
    fn talk_mark_kept_only_on_first_in_rank_order() {
        let mut catalog = Catalog::bundled();
        let ids: Vec<String> = catalog.voices.keys().cloned().collect();
        assert!(ids.len() >= 2);
        for id in &ids {
            if let Some(obj) = catalog.voices.get_mut(id).and_then(|v| v.as_object_mut()) {
                obj.insert("talk".into(), Value::Bool(true));
            }
        }
        let parsed = voice_catalog(&catalog);
        let marked: Vec<&str> = parsed
            .entries
            .iter()
            .filter(|e| e.talk)
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(marked.len(), 1);
        assert_eq!(marked[0], parsed.entries[0].id);
    }

    /// The pinned files, where they are on this computer (they are not in CI): each is the
    /// size the catalog says, and each mmproj's own header agrees with the entry's family and
    /// whether it clones. Skipped with a note where a file is absent or incomplete. (Their
    /// SHA-256 are checked by hand with `sha256sum`; hashing 2.9 GB is not a unit test's job.)
    #[test]
    fn the_bundled_entries_match_the_real_files_if_available() {
        for e in voice_catalog(&Catalog::bundled()).entries {
            if real_file(&e.backbone.path, e.backbone.size).is_none() {
                continue;
            }
            let Some(path) = real_file(&e.mmproj.path, e.mmproj.size) else {
                continue;
            };
            let verdict = judge_mmproj(&read_file(&path).unwrap());
            assert_eq!(
                verdict,
                VoiceVerdict::Works {
                    family: e.family.clone(),
                    family_name: e.family_name.clone(),
                    clones: e.clones,
                    tried: family(&e.family).unwrap().tried,
                },
                "{}",
                e.id
            );
        }
    }
}
