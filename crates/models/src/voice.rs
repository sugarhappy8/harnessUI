//! Voice models (0.3.0; docs/dev/0.3.0/voice-design.md, section 5): whether a pair of model
//! files is a voice model the pinned engine can run ("the verdict").
//!
//! A voice model is two files: a backbone and an mmproj. The verdict is read from the
//! mmproj's header, never from a name, and never from the backbone's architecture (Soprano's
//! is `qwen3` and Chatterbox Turbo's is `gpt2`, which are ordinary chat architectures).

use serde::{Deserialize, Serialize};

use crate::gguf::GgufHeader;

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
    speech("qwen3tts_gen", "Qwen3-TTS", NOT_TRIED),
    // Chatterbox Turbo and Chatterbox Multilingual share it.
    speech("chatterbox", "Chatterbox", NOT_TRIED),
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
fn flag(header: &GgufHeader, key: &str) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gguf::testing::Writer;
    use crate::gguf::{read_file, read_prefix};
    use serde_json::json;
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
        ("qwen3tts_gen", "Qwen3-TTS", Speech, false),
        ("chatterbox", "Chatterbox", Speech, false),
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
        assert_eq!(judge(w), works("qwen3tts_gen", "Qwen3-TTS", true, false));
    }

    #[test]
    fn chatterbox_turbo_works_and_clones() {
        let w = cloning_mmproj("chatterbox", "chatterbox_spkenc")
            .str("general.name", "chatterbox-turbo")
            .u32("clip.audio.num_mel_bins", 80)
            .u32("clip.audio.block_count", 0)
            .u32("clip.gen.audio.block_count", 6);
        assert_eq!(judge(w), works("chatterbox", "Chatterbox", true, false));
    }

    /// Chatterbox Multilingual's mmproj is the same kind as Turbo's: what sets it apart
    /// (`llama.classifier_free_guidance`) is in its backbone, which this verdict does not read.
    #[test]
    fn chatterbox_multilingual_reads_as_chatterbox_from_its_mmproj() {
        let w = cloning_mmproj("chatterbox", "chatterbox_spkenc").str("general.name", "chatterbox");
        assert_eq!(judge(w), works("chatterbox", "Chatterbox", true, false));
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
        let clones = works("qwen3tts_gen", "Qwen3-TTS", true, false);
        let speaks = works("qwen3tts_gen", "Qwen3-TTS", false, false);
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
        let speaks = works("chatterbox", "Chatterbox", false, false);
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
            works("qwen3tts_gen", "Qwen3-TTS", true, false),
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
                works("qwen3tts_gen", "Qwen3-TTS", true, false),
            ),
            (
                "mmproj-chatterbox-turbo-F16.gguf",
                555_371_392,
                works("chatterbox", "Chatterbox", true, false),
            ),
            (
                "mmproj-chatterbox-F16.gguf",
                595_185_120,
                works("chatterbox", "Chatterbox", true, false),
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
}
