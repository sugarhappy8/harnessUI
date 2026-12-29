//! The two halves of Voice joined (0.3.0 Task X1): the Rust side checked against
//! `src/components/voice/contract.json`, the one fixture the webview is checked against too
//! (`src/components/voice/api.wire.test.ts`). Every Voice DTO is serialised and its keys and
//! values compared with the contract's type, field by field; every enum's words, both ways;
//! every command's arguments (in the webview's camelCase) and answer; every Voice event and its
//! payload; every `voice_` code the backend can answer; and the limits both halves hold to.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::dto::LicenceDto;
use crate::error::AppError;
use crate::studio::import::ImportMode;
use crate::voice::commands::tests::{VOICE_COMMAND_MODULES, VOICE_COMMANDS};
use crate::voice::dto::{
    EngineState, NewVoice, PairFit, ProcessorNote, ReferenceAnalysis, ReferenceFile, ReferencePart,
    SuggestedVoiceModel, Voice, VoiceBook, VoiceBookChapter, VoiceBookChapterState,
    VoiceBookPronunciation, VoiceBookState, VoiceChoice, VoiceClip, VoiceClipDeleted,
    VoiceClipSound, VoiceClipState, VoiceClipsPage, VoiceEngineStatus, VoiceFilesInspection,
    VoiceModel, VoiceModels, VoicePair, VoiceRepoDetail, VoiceSearchResult,
};
use crate::voice::owner::{OwnerState, VoiceFolderOwner};
use crate::voice::prefs::{RunOn, TalkPause, VoicePrefs, VoicePrefsPatch};

const CONTRACT: &str = include_str!("../../../src/components/voice/contract.json");

fn contract() -> Value {
    serde_json::from_str(CONTRACT).expect("contract.json is JSON")
}

/// The contract's type or app type named `name`.
fn shape<'a>(c: &'a Value, name: &str) -> Option<&'a Value> {
    c["types"]
        .get(name)
        .or_else(|| c["external"].get(name))
        .filter(|s| !s.is_null())
}

/// The words of a type written as a union of strings (`"a" | "b"`); `None` for any other.
fn words_of(ty: &str) -> Option<BTreeSet<String>> {
    ty.split(" | ")
        .map(|part| {
            part.strip_prefix('"')
                .and_then(|p| p.strip_suffix('"'))
                .map(str::to_owned)
        })
        .collect()
}

/// Whether `fields` names `key`, as `key` or as `key?` (left out when it is optional).
fn names(fields: &Map<String, Value>, key: &str) -> bool {
    fields.contains_key(key) || fields.contains_key(&format!("{key}?"))
}

/// `object` against `fields`: the same keys (an optional one may be left out, and `open` lets
/// keys the contract does not name stay), each value of its field's type.
fn check_fields(
    c: &Value,
    object: &Map<String, Value>,
    fields: &Map<String, Value>,
    open: bool,
    at: &str,
) -> Result<(), String> {
    for key in object.keys() {
        if !names(fields, key) && !open {
            return Err(format!("{at}: the key {key:?} is not the contract's"));
        }
    }
    for (name, ty) in fields {
        let (key, optional) = match name.strip_suffix('?') {
            Some(key) => (key, true),
            None => (name.as_str(), false),
        };
        match object.get(key) {
            Some(value) => check(
                c,
                value,
                ty.as_str().unwrap_or_default(),
                &format!("{at}.{key}"),
            )?,
            None if optional => {}
            None => return Err(format!("{at}: the key {key:?} of the contract is missing")),
        }
    }
    Ok(())
}

/// `value` against the contract's type text `ty`: one of its alternatives must fit.
fn check(c: &Value, value: &Value, ty: &str, at: &str) -> Result<(), String> {
    let mut first = None;
    for part in ty.split(" | ") {
        match check_one(c, value, part, at) {
            Ok(()) => return Ok(()),
            Err(e) => {
                first.get_or_insert(e);
            }
        }
    }
    Err(first.unwrap_or_else(|| format!("{at}: an empty type")))
}

fn check_one(c: &Value, value: &Value, ty: &str, at: &str) -> Result<(), String> {
    let wrong = || Err(format!("{at}: {value} is not {ty}"));
    if let Some(word) = ty.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
        return if value.as_str() == Some(word) {
            Ok(())
        } else {
            wrong()
        };
    }
    if let Some(item) = ty.strip_suffix("[]") {
        let Some(items) = value.as_array() else {
            return wrong();
        };
        return items
            .iter()
            .enumerate()
            .try_for_each(|(i, v)| check(c, v, item, &format!("{at}[{i}]")));
    }
    let ok = match ty {
        "null" => value.is_null(),
        "string" => value.is_string(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        name => {
            let Some(s) = shape(c, name) else {
                return Err(format!("{at}: the contract has no type {name}"));
            };
            return check_shape(c, value, s, name, at);
        }
    };
    if ok { Ok(()) } else { wrong() }
}

fn check_shape(c: &Value, value: &Value, s: &Value, name: &str, at: &str) -> Result<(), String> {
    if let Some(words) = s["enum"].as_array() {
        return if words.contains(value) {
            Ok(())
        } else {
            Err(format!("{at}: {value} is not a {name}"))
        };
    }
    let Some(object) = value.as_object() else {
        return Err(format!("{at}: {value} is not a {name} object"));
    };
    if let Some(variants) = s["variants"].as_object() {
        let tag = s["tag"].as_str().unwrap_or("kind");
        let kind = object.get(tag).and_then(Value::as_str).unwrap_or_default();
        let Some(fields) = variants.get(kind).and_then(Value::as_object) else {
            return Err(format!("{at}: {kind:?} is not a kind of {name}"));
        };
        let mut rest = object.clone();
        rest.remove(tag);
        return check_fields(c, &rest, fields, false, &format!("{at}({kind})"));
    }
    if let Some(fields) = s["fields"].as_object() {
        let open = s.get("extends").is_some();
        return check_fields(c, object, fields, open, at);
    }
    Err(format!(
        "{at}: {name} is not a type a value is checked against"
    ))
}

/// `value` serialised and checked against the contract's type `ty`.
fn fits(c: &Value, ty: &str, value: impl Serialize) -> Result<(), String> {
    let json = serde_json::to_value(value).expect("it serialises");
    check(c, &json, ty, ty)
}

/// The words a Rust enum serialises to, each of its variants once.
fn serialised<T: Serialize>(all: &[T]) -> BTreeSet<String> {
    all.iter()
        .map(|v| {
            serde_json::to_value(v)
                .expect("it serialises")
                .as_str()
                .expect("a word")
                .to_owned()
        })
        .collect()
}

/// Every variant of a unit enum, and a match that stops compiling when one is added.
macro_rules! every {
    ($($t:ident)::+ { $($v:ident),* $(,)? }) => {{
        use $($t)::+ as E;
        let all = vec![$(E::$v),*];
        for x in &all {
            match x {
                $(E::$v)|* => {}
            }
        }
        all
    }};
}

// ---- one value of every DTO ------------------------------------------------------------------

fn licence() -> LicenceDto {
    LicenceDto {
        id: "apache-2.0".into(),
        name: "Apache 2.0".into(),
        url: "https://huggingface.co/x/blob/0123/LICENSE".into(),
        sha256: "ab".repeat(32),
        badge: "green".into(),
        commercial: "yes".into(),
        revenue_limit_usd: Some(1_000_000),
        plain_words: "You may use it.".into(),
        obligations: vec!["Keep the notice.".into()],
        excluded_regions: vec!["XX".into()],
    }
}

fn works() -> models::voice::VoiceVerdict {
    models::voice::VoiceVerdict::Works {
        family: "kokoro".into(),
        family_name: "Kokoro".into(),
        clones: false,
        tried: true,
    }
}

fn cant_run(reason: models::voice::CantRun) -> models::voice::VoiceVerdict {
    models::voice::VoiceVerdict::CantRun {
        reason,
        projector: Some("yue2_gen".into()),
    }
}

fn voice_model(voices: Option<Vec<String>>, source: &str) -> VoiceModel {
    VoiceModel {
        id: "catalog:kokoro-82m".into(),
        name: "Kokoro 82M".into(),
        family: "kokoro".into(),
        family_name: "Kokoro".into(),
        clones: false,
        tried: true,
        default_voice: voices.as_ref().and_then(|v| v.first().cloned()),
        voices,
        languages: vec!["en".into()],
        size_bytes: 270_000_000,
        source: source.into(),
    }
}

fn suggested(installed: Option<&str>) -> SuggestedVoiceModel {
    SuggestedVoiceModel {
        catalog_id: "kokoro-82m".into(),
        name: "Kokoro 82M".into(),
        family_name: "Kokoro".into(),
        repo: "ggml-org/Kokoro-82M-GGUF".into(),
        clones: false,
        voices_note: "54 voices".into(),
        languages_note: "English and 8 more".into(),
        why: "Small and quick.".into(),
        size_bytes: 270_000_000,
        licence: licence(),
        installed_id: installed.map(str::to_owned),
        download_group: installed.map(|_| "group-1".to_owned()),
        talk: false,
    }
}

fn clip(state: VoiceClipState, error: Option<AppError>) -> VoiceClip {
    VoiceClip {
        id: "clip-1".into(),
        seq: 3,
        text: "It was late.".into(),
        first_line: "It was late.".into(),
        model_id: Some("catalog:kokoro-82m".into()),
        model_name: "Kokoro 82M".into(),
        voice_label: "af_heart".into(),
        state,
        pieces_done: 1,
        pieces_total: 2,
        seconds: 1.5,
        error,
        notes: vec!["A part may have been cut short.".into()],
        created_at: "2026-12-03T10:00:00.000Z".into(),
    }
}

fn failure() -> AppError {
    AppError::new(
        "voice_engine_failed",
        "The voice engine stopped while it was speaking.",
        "Make it again.",
        "exit status 1",
    )
}

fn pair(fit: PairFit, installed: Option<&str>) -> VoicePair {
    VoicePair {
        backbone: "Kokoro-82M-F32.gguf".into(),
        mmproj: "mmproj-Kokoro-82M-F16.gguf".into(),
        size_bytes: 270_000_000,
        label: "F32".into(),
        fit,
        installed_id: installed.map(str::to_owned),
    }
}

fn prefs(run_on: RunOn, voice: VoiceChoice, model: Option<&str>) -> VoicePrefs {
    VoicePrefs {
        prefs_version: 1,
        default_model_id: model.map(str::to_owned),
        default_voice: voice,
        read_aloud: true,
        read_speed: 1.25,
        keep_loaded_minutes: 5,
        run_on,
        talk_pause: TalkPause::Normal,
        folder: model.map(|_| "/home/me/Voice".to_owned()),
        voice_names_hint_closed: false,
        read_on: None,
    }
}

fn choices() -> Vec<VoiceChoice> {
    vec![
        VoiceChoice::Own {
            voice_id: "v1".into(),
        },
        VoiceChoice::BuiltIn {
            name: "af_heart".into(),
        },
        VoiceChoice::Default,
    ]
}

/// `x` as JSON.
fn v<T: Serialize>(x: &T) -> Value {
    serde_json::to_value(x).expect("it serialises")
}

/// One or more values of each type the backend sends, by the contract's name for it: every
/// `Option` both ways, every kind of a union.
fn samples() -> Vec<(&'static str, Value)> {
    let mut out: Vec<(&'static str, Value)> = Vec::new();
    for model in [
        voice_model(Some(vec!["af_heart".into()]), "catalog"),
        voice_model(None, "search"),
    ] {
        out.push(("VoiceModel", v(&model)));
    }
    for s in [suggested(Some("catalog:kokoro-82m")), suggested(None)] {
        out.push(("SuggestedVoiceModel", v(&s)));
    }
    out.push((
        "VoiceModels",
        v(&VoiceModels {
            installed: vec![voice_model(Some(vec![]), "import")],
            suggested: vec![suggested(None)],
        }),
    ));
    for voice in [
        Voice {
            id: "v1".into(),
            name: "Mira".into(),
            language: Some("en".into()),
            transcript: Some("Hello.".into()),
            seconds: 9.5,
            created_at: "2026-12-03T10:00:00.000Z".into(),
        },
        Voice {
            id: "v2".into(),
            name: "Tom".into(),
            language: None,
            transcript: None,
            seconds: 12.0,
            created_at: "2026-12-03T10:00:00.000Z".into(),
        },
    ] {
        out.push(("Voice", v(&voice)));
    }
    for choice in choices() {
        out.push(("VoiceChoice", v(&choice)));
    }
    for state in every!(VoiceClipState {
        Working,
        Done,
        Stopped,
        Failed
    }) {
        out.push(("VoiceClip", v(&clip(state, None))));
    }
    out.push((
        "VoiceClip",
        v(&VoiceClip {
            model_id: None,
            ..clip(VoiceClipState::Failed, Some(failure()))
        }),
    ));
    out.push((
        "VoiceClipsPage",
        v(&VoiceClipsPage {
            clips: vec![clip(VoiceClipState::Done, None)],
            next: Some("2026-12-03T10:00:00.000Z|clip-1".into()),
        }),
    ));
    out.push((
        "VoiceClipsPage",
        v(&VoiceClipsPage {
            clips: vec![],
            next: None,
        }),
    ));
    for sound in every!(VoiceClipSound {
        Removed,
        NoSound,
        NotFound,
        NotRemoved
    }) {
        out.push(("VoiceClipDeleted", v(&VoiceClipDeleted { sound })));
    }
    for (run_on, choice) in every!(RunOn { Auto, Processor }).into_iter().zip(choices()) {
        out.push((
            "VoicePrefs",
            v(&prefs(run_on, choice, Some("catalog:kokoro-82m"))),
        ));
    }
    out.push((
        "VoicePrefs",
        v(&prefs(RunOn::Auto, VoiceChoice::Default, None)),
    ));
    // 0.5.0 A8.2: each answer to *How long a pause ends my turn*.
    for talk_pause in every!(TalkPause {
        Short,
        Normal,
        Long
    }) {
        out.push((
            "VoicePrefs",
            v(&VoicePrefs {
                talk_pause,
                ..prefs(RunOn::Auto, VoiceChoice::Default, None)
            }),
        ));
    }
    for state in every!(EngineState {
        Stopped,
        Starting,
        Ready,
        Failed
    }) {
        out.push((
            "VoiceEngineStatus",
            v(&VoiceEngineStatus {
                state,
                model_id: None,
                on_processor: false,
                note: None,
                error: None,
                behind_clip: false,
            }),
        ));
    }
    for note in every!(ProcessorNote {
        ChatFillsCard,
        StudioWorking,
        CardFailed
    }) {
        out.push((
            "VoiceEngineStatus",
            v(&VoiceEngineStatus {
                state: EngineState::Failed,
                model_id: Some("catalog:kokoro-82m".into()),
                on_processor: true,
                note: Some(note),
                error: Some(failure()),
                behind_clip: true,
            }),
        ));
    }
    let file = |error: Option<&str>| ReferenceFile {
        index: 0,
        name: "a.wav".into(),
        seconds: 12.0,
        peaks: vec![0.0, 0.5, 1.0],
        error: error.map(str::to_owned),
    };
    let part = ReferencePart {
        file: 0,
        start: 1.0,
        end: 9.5,
    };
    out.push(("ReferenceFile", v(&file(None))));
    out.push(("ReferenceFile", v(&file(Some("This file can't be read.")))));
    out.push(("ReferencePart", v(&part)));
    for problem in [
        None,
        Some("The files need at least 5 seconds of speech in all."),
    ] {
        out.push((
            "ReferenceAnalysis",
            v(&ReferenceAnalysis {
                files: vec![file(None)],
                picked: vec![part],
                speech_seconds: 9.5,
                problem: problem.map(str::to_owned),
            }),
        ));
    }
    out.push(("Consent", v(&crate::voice::voices::consent())));
    let reasons = every!(models::voice::CantRun {
        NoSpeechPart,
        NewerEngine,
        Songs,
        LiveOnly,
        NoBackbone,
        NotRead,
    });
    let mut verdicts = vec![works()];
    verdicts.extend(reasons.iter().map(|r| cant_run(*r)));
    verdicts.push(models::voice::VoiceVerdict::CantRun {
        reason: models::voice::CantRun::NotRead,
        projector: None,
    });
    for verdict in &verdicts {
        out.push(("VoiceVerdict", v(verdict)));
    }
    for (verdict, updated) in [
        (Some(works()), Some("2026-11-30T09:00:00.000Z")),
        (None, None),
    ] {
        out.push((
            "VoiceSearchResult",
            v(&VoiceSearchResult {
                repo: "ggml-org/Kokoro-82M-GGUF".into(),
                downloads: 10,
                likes: 2,
                updated: updated.map(str::to_owned),
                licence: updated.map(|_| "apache-2.0".to_owned()),
                gated: false,
                verdict,
            }),
        ));
    }
    for fit in every!(PairFit {
        Comfortable,
        Tight,
        TooBig,
        Unknown
    }) {
        out.push(("VoicePair", v(&pair(fit, None))));
    }
    out.push((
        "VoicePair",
        v(&pair(PairFit::Comfortable, Some("repo:0123456789abcdef"))),
    ));
    for (chosen, licence, installed) in [
        (Some(0), Some(licence()), Some("repo:0123456789abcdef")),
        (None, None, None),
    ] {
        out.push((
            "VoiceRepoDetail",
            v(&VoiceRepoDetail {
                repo: "ggml-org/Kokoro-82M-GGUF".into(),
                revision: "0123456789abcdef0123456789abcdef01234567".into(),
                verdict: works(),
                pairs: vec![pair(PairFit::Comfortable, installed)],
                chosen,
                licence,
                gated: true,
            }),
        ));
    }
    for found in [true, false] {
        out.push((
            "VoiceFilesInspection",
            v(&VoiceFilesInspection {
                backbone: found.then(|| "/m/Kokoro-82M-F32.gguf".to_owned()),
                mmproj: found.then(|| "/m/mmproj-Kokoro-82M-F16.gguf".to_owned()),
                verdict: if found {
                    works()
                } else {
                    cant_run(models::voice::CantRun::NoSpeechPart)
                },
                name: "Kokoro 82M F32".into(),
                size_bytes: 270_000_000,
                inside_models: found,
            }),
        ));
    }
    for state in every!(OwnerState {
        Ours,
        Other,
        Unclaimed
    }) {
        out.push((
            "VoiceFolderOwner",
            v(&VoiceFolderOwner {
                state,
                since: (state != OwnerState::Unclaimed).then(|| "2026-12-19T00:00:00Z".into()),
            }),
        ));
    }
    let pron = VoiceBookPronunciation {
        from: "SQLite".into(),
        to: "ess queue light".into(),
    };
    out.push(("VoiceBookPronunciation", v(&pron)));
    let chapter = VoiceBookChapter {
        id: "ch-1".into(),
        idx: 0,
        title: "Prologue".into(),
        chars: 1200,
        skipped: false,
        state: VoiceBookChapterState::Done,
        parts_done: 1,
        parts_total: 1,
        seconds: 42.5,
    };
    out.push(("VoiceBookChapter", v(&chapter)));
    for state in every!(VoiceBookState {
        Draft,
        Working,
        Paused,
        Done,
        Stopped,
        Failed
    }) {
        out.push((
            "VoiceBook",
            v(&VoiceBook {
                id: "book-1".into(),
                title: "Sample Book".into(),
                source_name: "sample.epub".into(),
                model_id: Some("catalog:kokoro-82m".into()),
                model_name: "Kokoro 82M".into(),
                voice_label: "af_heart".into(),
                state,
                pronunciations: vec![pron.clone()],
                chapters: vec![chapter.clone()],
                parts_done: 1,
                parts_total: 1,
                total_seconds: 42.5,
                error: (state == VoiceBookState::Failed).then(failure),
                created_at: "2026-12-19T00:00:00Z".into(),
                updated_at: "2026-12-19T00:00:00Z".into(),
            }),
        ));
    }
    out
}

#[test]
fn every_voice_dto_serialises_to_the_contract_s_keys_and_types() {
    let c = contract();
    let samples = samples();
    let mut problems = Vec::new();
    for (ty, value) in &samples {
        if let Err(e) = check(&c, value, ty, ty) {
            problems.push(e);
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    // Every object or union of the contract has a value here, but the ones the backend only
    // reads or extends, which the tests below check.
    let sampled: BTreeSet<&str> = samples.iter().map(|(ty, _)| *ty).collect();
    for (name, s) in c["types"].as_object().unwrap() {
        let read_only = [
            "NewVoice",
            "VoicePrefsPatch",
            "VoiceDownloadGroup",
            "VoiceBookChapterPatch",
            "VoiceBookUpdatePatch",
        ];
        if s.get("enum").is_none() && !read_only.contains(&name.as_str()) {
            assert!(
                sampled.contains(name.as_str()),
                "no value of {name} was checked"
            );
        }
    }
}

/// The checker itself refuses what it is there to catch, so a test above that passes means
/// something: a key the contract does not name, a key of the contract left out, a value of the
/// wrong type, a word that is not the enum's, and a kind that is not the union's.
#[test]
fn the_checker_refuses_an_extra_key_a_missing_key_a_wrong_type_and_a_wrong_word() {
    let c = contract();
    let good = v(&clip(VoiceClipState::Done, None));
    assert_eq!(check(&c, &good, "VoiceClip", "VoiceClip"), Ok(()));
    let with = |key: &str, value: Option<Value>| {
        let mut bad = good.clone();
        let object = bad.as_object_mut().unwrap();
        match value {
            Some(value) => object.insert(key.to_owned(), value),
            None => object.remove(key),
        };
        check(&c, &bad, "VoiceClip", "VoiceClip").unwrap_err()
    };
    assert!(with("voiceName", Some(json!("x"))).contains("\"voiceName\" is not the contract's"));
    assert!(with("piecesDone", None).contains("\"piecesDone\" of the contract is missing"));
    assert!(with("seq", Some(json!("1"))).contains("is not number"));
    assert!(with("modelId", Some(json!(3))).contains("VoiceClip.modelId"));
    assert!(with("state", Some(json!("cancelled"))).contains("VoiceClip.state"));
    assert!(with("notes", Some(json!([1]))).contains("VoiceClip.notes[0]"));
    let mut verdict = v(&works());
    assert_eq!(check(&c, &verdict, "VoiceVerdict", "v"), Ok(()));
    verdict["kind"] = json!("maybe");
    assert!(
        check(&c, &verdict, "VoiceVerdict", "v")
            .unwrap_err()
            .contains("not a kind of")
    );
}

#[test]
fn every_kind_of_a_union_the_contract_names_is_sent() {
    let c = contract();
    let samples = samples();
    for (name, s) in c["types"].as_object().unwrap() {
        let Some(variants) = s["variants"].as_object() else {
            continue;
        };
        let sent: BTreeSet<&str> = samples
            .iter()
            .filter(|(ty, _)| ty == name)
            .filter_map(|(_, v)| v["kind"].as_str())
            .collect();
        let named: BTreeSet<&str> = variants.keys().map(String::as_str).collect();
        assert_eq!(sent, named, "{name}");
    }
}

#[test]
fn every_enum_s_words_are_the_contract_s_both_ways() {
    let c = contract();
    let t = &c["types"];
    let field = |ty: &str, key: &str| words_of(t[ty]["fields"][key].as_str().unwrap()).unwrap();
    let listed = |ty: &str| -> BTreeSet<String> {
        t[ty]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        serialised(&every!(models::voice::CantRun {
            NoSpeechPart,
            NewerEngine,
            Songs,
            LiveOnly,
            NoBackbone,
            NotRead,
        })),
        listed("CantRunReason")
    );
    assert_eq!(
        serialised(&every!(ProcessorNote {
            ChatFillsCard,
            StudioWorking,
            CardFailed
        })),
        listed("ProcessorNote")
    );
    assert_eq!(
        serialised(&every!(EngineState {
            Stopped,
            Starting,
            Ready,
            Failed
        })),
        field("VoiceEngineStatus", "state")
    );
    assert_eq!(
        serialised(&every!(VoiceClipState {
            Working,
            Done,
            Stopped,
            Failed
        })),
        field("VoiceClip", "state")
    );
    assert_eq!(
        serialised(&every!(VoiceClipSound {
            Removed,
            NoSound,
            NotFound,
            NotRemoved
        })),
        field("VoiceClipDeleted", "sound")
    );
    assert_eq!(
        serialised(&every!(RunOn { Auto, Processor })),
        field("VoicePrefs", "runOn")
    );
    // 0.5.0 A8.2: the Talk pause's three words, named once as the webview's `TalkPausePref`.
    assert_eq!(
        serialised(&every!(TalkPause {
            Short,
            Normal,
            Long
        })),
        listed("TalkPausePref")
    );
    assert_eq!(
        serialised(&every!(PairFit {
            Comfortable,
            Tight,
            TooBig,
            Unknown
        })),
        field("VoicePair", "fit")
    );
    // A model's source is the store's word for where it came from.
    let sources: BTreeSet<String> = every!(store::VoiceSource {
        Catalog,
        Search,
        Import
    })
    .iter()
    .map(|s| s.as_str().to_owned())
    .collect();
    assert_eq!(sources, field("VoiceModel", "source"));
    // *Add a model file*'s mode, as voice_add_files reads it.
    let modes = words_of(
        c["commands"]["voice_add_files"]["args"]["mode"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(serialised(&every!(ImportMode { Copy, InPlace })), modes);
    for mode in &modes {
        serde_json::from_value::<ImportMode>(json!(mode)).unwrap();
    }
}

/// A value of the contract's type `ty` for the backend to read: every field set, none left to a
/// default.
fn value_of(c: &Value, ty: &str) -> Value {
    let first = ty.split(" | ").find(|p| *p != "null").unwrap_or("null");
    if let Some(word) = first.strip_prefix('"').and_then(|w| w.strip_suffix('"')) {
        return json!(word);
    }
    if let Some(item) = first.strip_suffix("[]") {
        return json!([value_of(c, item)]);
    }
    match first {
        "string" => json!("/home/me/a.wav"),
        "number" => json!(1),
        "boolean" => json!(true),
        name => {
            let s = shape(c, name).unwrap_or_else(|| panic!("no type {name}"));
            if let Some(words) = s["enum"].as_array() {
                return words.last().cloned().unwrap();
            }
            if let Some(variants) = s["variants"].as_object() {
                let (kind, fields) = variants.iter().next().unwrap();
                let mut object = object_of(c, fields.as_object().unwrap());
                object.insert("kind".into(), json!(kind));
                return Value::Object(object);
            }
            Value::Object(object_of(c, s["fields"].as_object().unwrap()))
        }
    }
}

fn object_of(c: &Value, fields: &Map<String, Value>) -> Map<String, Value> {
    fields
        .iter()
        .map(|(k, t)| {
            (
                k.trim_end_matches('?').to_owned(),
                value_of(c, t.as_str().unwrap()),
            )
        })
        .collect()
}

#[test]
fn what_the_backend_reads_takes_every_field_the_contract_names() {
    let c = contract();
    // A new voice, as the webview sends it: each field arrives (a field the contract named and
    // the backend did not read would be left at its default).
    let sent = value_of(&c, "NewVoice");
    let NewVoice {
        name,
        language,
        transcript,
        paths,
        parts,
        consent_version,
    } = serde_json::from_value(sent).unwrap();
    assert!(!name.is_empty() && language.is_some() && transcript.is_some());
    assert!(!paths.is_empty() && !parts.is_empty() && consent_version.is_some());

    // A change to the preferences: each field of the preferences but its version.
    let s = &c["types"]["VoicePrefsPatch"];
    let mut fields = c["types"][s["partialOf"].as_str().unwrap()]["fields"]
        .as_object()
        .unwrap()
        .clone();
    for omitted in s["omit"].as_array().unwrap() {
        fields.remove(omitted.as_str().unwrap());
    }
    let mut patch = object_of(&c, &fields);
    // Within the rules, so it is the keys that are checked.
    patch.insert("readSpeed".into(), json!(1.25));
    patch.insert("keepLoadedMinutes".into(), json!(5));
    let VoicePrefsPatch {
        default_model_id,
        default_voice,
        read_aloud,
        read_speed,
        keep_loaded_minutes,
        run_on,
        talk_pause,
        folder,
        voice_names_hint_closed,
        read_on,
    } = serde_json::from_value(Value::Object(patch)).unwrap();
    assert!(default_model_id.is_some() && default_voice.is_some() && read_aloud.is_some());
    assert!(read_speed.is_some() && keep_loaded_minutes.is_some() && run_on.is_some());
    assert!(talk_pause.is_some() && folder.is_some() && voice_names_hint_closed.is_some());
    assert!(read_on.is_some());

    // Each kind of voice choice, as the webview sends it.
    for (kind, fields) in c["types"]["VoiceChoice"]["variants"].as_object().unwrap() {
        let mut object = object_of(&c, fields.as_object().unwrap());
        object.insert("kind".into(), json!(kind));
        let choice: VoiceChoice = serde_json::from_value(Value::Object(object.clone())).unwrap();
        assert_eq!(
            serde_json::to_value(&choice).unwrap(),
            Value::Object(object),
            "{kind}"
        );
    }
}

#[test]
fn a_download_group_carries_what_voice_reads_of_it() {
    let c = contract();
    let group = crate::downloads::DownloadGroupDto {
        id: "group-1".into(),
        repo: "someone/voices-GGUF".into(),
        label: "Q8_0".into(),
        file_count: 2,
        bytes_done: 1,
        bytes_total: 2,
        status: "running".into(),
        error: None,
        bytes_per_second: None,
        unverified: false,
        checking: false,
        generator_kind: None,
        gen_model_id: None,
        lora_id: None,
        upscaler_id: None,
        voice_model_id: Some("repo:0123456789abcdef".into()),
        voice_backbone: Some("voices-Q8_0.gguf".into()),
        voice_mmproj: Some("mmproj-voices-F16.gguf".into()),
        saved_file: None,
    };
    fits(&c, "VoiceDownloadGroup", &group).unwrap();
    let json = serde_json::to_value(&group).unwrap();
    for key in c["types"]["VoiceDownloadGroup"]["fields"]
        .as_object()
        .unwrap()
        .keys()
    {
        let key = key.trim_end_matches('?');
        assert!(json.get(key).is_some(), "the group does not send {key}");
    }
}

// ---- commands ----------------------------------------------------------------------------------

/// The contract's text for a Rust type of a command's argument or answer.
fn contract_type(rust: &str) -> String {
    let rust = rust.trim();
    if let Some(inner) = rust
        .strip_prefix("Option<")
        .and_then(|r| r.strip_suffix('>'))
    {
        return format!("{} | null", contract_type(inner));
    }
    if let Some(inner) = rust.strip_prefix("Vec<").and_then(|r| r.strip_suffix('>')) {
        return format!("{}[]", contract_type(inner));
    }
    match rust {
        "String" => "string".into(),
        "f64" | "u32" => "number".into(),
        "()" => "void".into(),
        "tauri::ipc::Response" => "bytes".into(),
        "ImportMode" => "\"copy\" | \"inPlace\"".into(),
        other => other.into(),
    }
}

fn camel(snake: &str) -> String {
    let mut out = String::new();
    let mut up = false;
    for ch in snake.chars() {
        if ch == '_' {
            up = true;
        } else if up {
            out.extend(ch.to_uppercase());
            up = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// `text` split at each `,` outside `<…>` and `(…)`.
fn split_top(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let (mut depth, mut part) = (0i32, String::new());
    for ch in text.chars() {
        match ch {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut part));
                continue;
            }
            _ => {}
        }
        part.push(ch);
    }
    parts.push(part);
    parts
        .into_iter()
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .collect()
}

/// Each command of `source`: its arguments the webview sends (camelCase, with the contract's
/// type) and its answer's type.
fn commands_of(source: &str) -> BTreeMap<String, (BTreeMap<String, String>, String)> {
    let source = source.replace("\r\n", "\n");
    let product = &source[..source.find("\n#[cfg(test)]\n").unwrap_or(source.len())];
    let mut out = BTreeMap::new();
    for rest in product.split("#[tauri::command]\npub async fn ").skip(1) {
        let open = rest.find('(').unwrap();
        let name = rest[..open].to_owned();
        let returns_at = rest
            .find(") -> AppResult<")
            .expect("a command answers AppResult");
        let params = &rest[open + 1..returns_at];
        let after = &rest[returns_at + ") -> AppResult<".len()..];
        let returns = &after[..after.find("> {").expect("the answer's type")];
        let mut args = BTreeMap::new();
        for param in split_top(params) {
            let (arg, ty) = param.split_once(": ").expect("name: type");
            let app_side = ty == "tauri::WebviewWindow"
                || ty == "AppHandle"
                || ty == "tauri::AppHandle"
                || ty.starts_with("State<");
            if !app_side {
                args.insert(camel(arg), contract_type(ty));
            }
        }
        out.insert(name, (args, contract_type(returns)));
    }
    out
}

#[test]
fn every_command_takes_the_contract_s_arguments_and_answers_its_type() {
    let c = contract();
    let mut found = BTreeMap::new();
    for (_, source) in VOICE_COMMAND_MODULES {
        found.extend(commands_of(source));
    }
    let named: BTreeSet<&str> = c["commands"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let listed: BTreeSet<&str> = VOICE_COMMANDS.iter().copied().collect();
    assert_eq!(named, listed, "the contract's commands and VOICE_COMMANDS");
    for (name, command) in c["commands"].as_object().unwrap() {
        let (args, returns) = found
            .get(name)
            .unwrap_or_else(|| panic!("{name} is not a command"));
        let wanted: BTreeMap<String, String> = command["args"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
            .collect();
        assert_eq!(args, &wanted, "{name}'s arguments");
        assert_eq!(
            returns,
            command["returns"].as_str().unwrap(),
            "{name}'s answer"
        );
    }
}

// ---- the app's sources -------------------------------------------------------------------------

/// The product code of every Rust file of the app (`src-tauri/src`), by path: tests left out.
fn product_sources() -> Vec<(PathBuf, String)> {
    product_sources_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"))
}

/// Where a Voice code could be written (Task FW2): the app's product code and the voice and
/// models crates'.
fn code_sources() -> Vec<(PathBuf, String)> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates");
    let mut out = product_sources();
    out.extend(product_sources_in(&crates.join("voice/src")));
    out.extend(product_sources_in(&crates.join("models/src")));
    out
}

/// The product code of every Rust file under `dir`, by path: a `*_tests.rs` file, and a file's
/// lines from its first test-only item on, left out.
fn product_sources_in(dir: &Path) -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.to_string_lossy().ends_with("_tests.rs")
            {
                let text = std::fs::read_to_string(&path)
                    .unwrap()
                    .replace("\r\n", "\n");
                let product =
                    text[..text.find("\n#[cfg(test)]\n").unwrap_or(text.len())].to_owned();
                out.push((path, product));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out
}

/// Each `"voice_…"` written right after `AppError::new(`, or as a `&str` constant's value.
fn codes_in(source: &str) -> BTreeSet<String> {
    let flat = source.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = BTreeSet::new();
    for marker in ["AppError::new( \"", "AppError::new(\"", ": &str = \""] {
        for rest in flat.split(marker).skip(1) {
            let word = &rest[..rest.find('"').unwrap_or(0)];
            if word.starts_with("voice_")
                && word.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                && !VOICE_COMMANDS.contains(&word)
            {
                out.insert(word.to_owned());
            }
        }
    }
    out
}

/// Each quoted word that is `voice_` and then lower-case letters and `_`, however it is
/// written (Task FW2).
fn voice_words_in(source: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for rest in source.split("\"voice_").skip(1) {
        let Some(end) = rest.find('"') else {
            continue;
        };
        let tail = &rest[..end];
        if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            out.insert(format!("voice_{tail}"));
        }
    }
    out
}

#[test]
fn every_voice_code_the_backend_can_answer_is_the_contract_s_and_the_reverse() {
    let c = contract();
    let mut found = BTreeSet::new();
    for (_, source) in code_sources() {
        found.extend(codes_in(&source));
    }
    let named: BTreeSet<String> = c["errorCodes"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(found, named);
    for code in c["webviewTests"].as_array().unwrap() {
        assert!(named.contains(code.as_str().unwrap()), "{code}");
    }
}

/// 0.3.0 (Task FW2): a code written another way than the scan above reads (a field set to it,
/// a function's answer, in the voice or models crate) is still a quoted word, which the
/// stricter scan finds.
#[test]
fn every_quoted_voice_word_is_found_however_it_is_written() {
    let source = r#"
        let e = Thing { code: "voice_sneaky".into(), message: m };
        fn code() -> &'static str { "voice_answered" }
        let not_one = "voice-clip"; let prefix = "voice_"; let mixed = "voice_Upper";
    "#;
    assert_eq!(
        voice_words_in(source),
        BTreeSet::from(["voice_answered".to_owned(), "voice_sneaky".to_owned()])
    );
}

/// 0.3.0 (Task FW2): every quoted `"voice_…"` word in the product code of the app and of the
/// voice and models crates is a command's name or a code in the contract, so a code written
/// another way than [`codes_in`] reads cannot escape the contract.
#[test]
fn no_voice_word_in_the_code_is_outside_the_contract() {
    let c = contract();
    let codes: BTreeSet<&str> = c["errorCodes"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut stray = Vec::new();
    for (path, source) in code_sources() {
        for word in voice_words_in(&source) {
            if !VOICE_COMMANDS.contains(&word.as_str()) && !codes.contains(word.as_str()) {
                stray.push(format!("{}: {word}", path.display()));
            }
        }
    }
    assert!(
        stray.is_empty(),
        "not commands nor the contract's codes: {stray:?}"
    );
}

#[test]
fn every_voice_event_the_backend_sends_is_the_contract_s_with_its_payload() {
    let c = contract();
    let sources = product_sources();
    // The names of Voice's events, by the constants that hold them.
    let mut names = BTreeMap::new();
    for (_, source) in &sources {
        for rest in source.split("pub const ").skip(1) {
            let Some((constant, value)) = rest.split_once(": &str = \"") else {
                continue;
            };
            let value = &value[..value.find('"').unwrap()];
            if value.starts_with("voice-") {
                names.insert(constant.to_owned(), value.to_owned());
            }
        }
    }
    let mut sent: BTreeMap<String, Value> = BTreeMap::new();
    for (path, source) in &sources {
        let flat = source.split_whitespace().collect::<Vec<_>>().join(" ");
        for (at, _) in flat.match_indices("emit_to(crate::MAIN_WINDOW, ") {
            let rest = &flat[at + "emit_to(crate::MAIN_WINDOW, ".len()..];
            let (constant, rest) = rest.split_once(", ").unwrap();
            let constant = constant.rsplit("::").next().unwrap();
            let Some(name) = names.get(constant) else {
                continue;
            };
            let payload = &rest[..rest.find(");").expect("the emit's end")];
            let payload = if payload == "()" {
                Value::Null
            } else {
                // `status.clone()`: the type its function takes it as (`status: &VoiceEngineStatus`).
                let ident = payload.trim_end_matches(".clone()");
                let before = &flat[..at];
                let typed = before
                    .rfind(&format!("{ident}: &"))
                    .unwrap_or_else(|| panic!("{}: no type for {ident}", path.display()));
                let ty = &before[typed + ident.len() + 3..];
                json!(ty[..ty.find(|c: char| !c.is_alphanumeric()).unwrap()])
            };
            if let Some(earlier) = sent.insert(name.clone(), payload.clone()) {
                assert_eq!(earlier, payload, "{name} is sent with two payloads");
            }
        }
    }
    let wanted: BTreeMap<String, Value> = c["events"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    assert_eq!(sent, wanted);
}

#[test]
fn the_limits_are_the_backend_s() {
    let c = contract();
    #[allow(clippy::cast_precision_loss)] // small whole numbers
    let ours: BTreeMap<&str, f64> = BTreeMap::from([
        ("clipChars", crate::voice::clips::MAX_CLIP_CHARS as f64),
        ("speakChars", crate::voice::speak::MAX_READ_CHARS as f64),
        ("nameChars", crate::voice::voices::MAX_NAME_CHARS as f64),
        (
            "referenceLeastSeconds",
            voice::reference::MIN_REFERENCE_SECONDS,
        ),
        (
            "referenceMostSeconds",
            voice::reference::MAX_REFERENCE_SECONDS,
        ),
        ("referenceParts", voice::reference::MAX_PARTS as f64),
        ("searchChars", models::hf::VOICE_SEARCH_TEXT_MOST as f64),
    ]);
    let theirs: BTreeMap<&str, f64> = c["limits"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, n)| (k.as_str(), n.as_f64().unwrap()))
        .collect();
    assert_eq!(ours, theirs);
}
