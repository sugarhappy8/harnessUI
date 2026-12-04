//! *Add a model file* in Voice with files in scratch folders: what a person's files are (one
//! picked, or both), and adding them, copied into the models folder or used where they are,
//! with the delete that never removes a person's own file.

use std::path::{Path, PathBuf};

use models::gguf::testing::Writer;
use models::voice::{CantRun, VoiceVerdict};
use store::{Store, VoiceSource};

use super::*;
use crate::studio::test_support::Scratch;
use crate::voice::engine::tests::Fake;

/// A backbone's header: a model file of kind `architecture`.
fn backbone(architecture: &str) -> Vec<u8> {
    Writer::new()
        .str("general.architecture", architecture)
        .str("general.type", "model")
        .build()
}

/// A speech mmproj's header, of family `projector`.
fn speech(projector: &str) -> Vec<u8> {
    Writer::new()
        .str("general.type", "mmproj")
        .bool("clip.has_gen_audio_encoder", true)
        .str("clip.gen.audio.projector_type", projector)
        .build()
}

/// A vision mmproj's header: no speech part.
fn vision() -> Vec<u8> {
    Writer::new()
        .str("general.type", "mmproj")
        .bool("clip.has_vision_encoder", true)
        .build()
}

fn kokoro_works() -> VoiceVerdict {
    VoiceVerdict::Works {
        family: "kokoro".into(),
        family_name: "Kokoro".into(),
        clones: false,
        tried: true,
    }
}

struct T {
    store: Store,
    /// The models folder.
    models: PathBuf,
    /// A folder of the person's, outside the models folder.
    mine: PathBuf,
    _dir: Scratch,
}

impl T {
    fn new() -> Self {
        let dir = Scratch::new();
        let models = dir.path().join("models");
        let mine = dir.path().join("My Voice Files");
        std::fs::create_dir_all(&models).unwrap();
        std::fs::create_dir_all(&mine).unwrap();
        Self {
            store: Store::open_in_memory().unwrap(),
            models,
            mine,
            _dir: dir,
        }
    }

    /// Writes `bytes` at `name` in the person's folder, padded to `pad` bytes in all.
    fn mine(&self, name: &str, bytes: &[u8], pad: usize) -> PathBuf {
        write(&self.mine.join(name), bytes, pad)
    }

    async fn inspect(&self, paths: &[&Path]) -> AppResult<VoiceFilesInspection> {
        let paths: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        inspect(&self.models, &paths).await
    }

    async fn add(&self, backbone: &Path, mmproj: &Path, mode: ImportMode) -> AppResult<VoiceModel> {
        add(&self.store, &self.models, backbone, mmproj, mode).await
    }
}

fn write(path: &Path, bytes: &[u8], pad: usize) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut all = bytes.to_vec();
    all.resize(pad.max(bytes.len()), 0);
    std::fs::write(path, all).unwrap();
    dunce::canonicalize(path).unwrap()
}

fn shown(path: &Path) -> Option<String> {
    Some(path.display().to_string())
}

// ---- what the files are -----------------------------------------------------------------------

/// A version number in a file's name keeps its dot (the real run's Soprano file was named
/// "Soprano 1 1 80M Q8_0"); dots between words still part them.
#[test]
fn a_version_number_in_a_file_name_keeps_its_dot() {
    let name = |file: &str| model_name(Path::new(file));
    assert_eq!(name("/m/Soprano-1.1-80M-Q8_0.gguf"), "Soprano 1.1 80M Q8_0");
    assert_eq!(
        name("/m/mmproj-Soprano-1.1-80M-F16.gguf"),
        "Soprano 1.1 80M F16"
    );
    assert_eq!(name("/m/my.voice.model.gguf"), "my voice model");
    assert_eq!(name("/m/Kokoro-82M-F32.gguf"), "Kokoro 82M F32");
}

/// 0.3.0 (Task RW2, R1-1): the file's own spelling of its quantization is cut from the words,
/// so a file named FP16 or FP32 gets the label once, as F16 or F32, the same name as a file
/// named F16; and both pair with a speech part named either way.
#[test]
fn a_file_named_fp16_or_fp32_gets_its_quantization_once() {
    let name = |file: &str| model_name(Path::new(file));
    assert_eq!(name("/m/Kokoro-82M-FP16.gguf"), "Kokoro 82M F16");
    assert_eq!(name("/m/Kokoro-82M-FP32.gguf"), "Kokoro 82M F32");
    assert_eq!(name("/m/kokoro-82m-fp16.gguf"), "kokoro 82m F16");
    assert_eq!(name("/m/Kokoro-82M-F16.gguf"), "Kokoro 82M F16");
    assert_eq!(name("/m/Kokoro-82M-Q4_K_M.gguf"), "Kokoro 82M Q4_K_M");
    assert_eq!(name("/m/Kokoro-82M.gguf"), "Kokoro 82M");
    assert_eq!(name("/m/mmproj-Kokoro-82M-FP16.gguf"), "Kokoro 82M F16");
    let stem = |file: &str| name_stem(Path::new(file));
    assert_eq!(stem("/m/Kokoro-82M-FP16.gguf"), "kokoro 82m");
    assert_eq!(stem("/m/mmproj-Kokoro-82M-F16.gguf"), "kokoro 82m");
    assert_eq!(stem("/m/mmproj-Kokoro-82M-FP32.gguf"), "kokoro 82m");
}

/// Both files picked: each is told by its own header, whatever order they come in; the name
/// comes from the model file's name.
#[tokio::test]
async fn two_files_are_told_apart_by_their_headers() {
    let t = T::new();
    let b = t.mine("Kokoro-82M-F32.gguf", &backbone("kokoro"), 6_000);
    // Its name says nothing of what it is: its header does.
    let m = t.mine("speech-part.gguf", &speech("kokoro"), 2_000);
    for paths in [[b.as_path(), m.as_path()], [m.as_path(), b.as_path()]] {
        let found = t.inspect(&paths).await.unwrap();
        assert_eq!(found.backbone, shown(&b));
        assert_eq!(found.mmproj, shown(&m));
        assert_eq!(found.verdict, kokoro_works());
        assert_eq!(found.name, "Kokoro 82M F32");
        assert_eq!(found.size_bytes, 8_000);
        assert!(!found.inside_models);
    }
}

/// One file picked: the other half is looked for beside it, by the headers there. Beside a
/// model file, the speech part (not one that sees pictures, nor a file of another kind); beside
/// a speech part, the smallest model file.
#[tokio::test]
async fn one_file_finds_its_other_half_beside_it() {
    let t = T::new();
    let b = t.mine("voice-Q8_0.gguf", &backbone("qwen3"), 3_000);
    let big = t.mine("voice-F16.gguf", &backbone("qwen3"), 6_000);
    let pictures = t.mine("mmproj-a-vision.gguf", &vision(), 1_000);
    let m = t.mine("mmproj-z-speech.gguf", &speech("soprano"), 1_500);
    t.mine("notes.txt", b"not a model", 10);
    t.mine("broken.gguf", b"GGUF but not really", 10);
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(found.backbone, shown(&b));
    assert_eq!(found.mmproj, shown(&m));
    assert_eq!(found.size_bytes, 4_500);
    assert!(matches!(found.verdict, VoiceVerdict::Works { ref family, .. } if family == "soprano"));
    assert_eq!(found.name, "voice Q8_0");
    let found = t.inspect(&[&m]).await.unwrap();
    assert_eq!(
        found.backbone,
        shown(&b),
        "the smaller of {big:?} and {b:?}"
    );
    assert_eq!(found.mmproj, shown(&m));
    assert!(pictures.exists());
}

/// 0.3.0 (Task VB): two models' files in one folder. A file picked alone goes with the other
/// half whose name is its own (without `mmproj` and the quantization), not the first speech
/// part by name nor the smallest model file.
#[tokio::test]
async fn one_file_beside_two_models_goes_with_its_own_other_half() {
    let t = T::new();
    let kokoro = t.mine("two/Kokoro-82M-F32.gguf", &backbone("kokoro"), 6_000);
    let kokoro_speech = t.mine("two/mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 2_000);
    let soprano = t.mine("two/Soprano-1.1-80M-Q8_0.gguf", &backbone("qwen3"), 3_000);
    let soprano_speech = t.mine(
        "two/mmproj-Soprano-1.1-80M-F16.gguf",
        &speech("soprano"),
        1_000,
    );
    for (picked, other) in [
        (&soprano, &soprano_speech),
        (&kokoro, &kokoro_speech),
        (&kokoro_speech, &kokoro),
        (&soprano_speech, &soprano),
    ] {
        let found = t.inspect(&[picked]).await.unwrap();
        let both = [found.backbone.clone(), found.mmproj.clone()];
        assert!(both.contains(&shown(picked)), "{picked:?}");
        assert!(
            both.contains(&shown(other)),
            "{picked:?} goes with {other:?}"
        );
    }
    // A speech part whose name is no model's here: the first that works, by name.
    let lone = t.mine("lone/Voice-Q8_0.gguf", &backbone("kokoro"), 100);
    let first = t.mine("lone/mmproj-a-F16.gguf", &speech("kokoro"), 100);
    t.mine("lone/mmproj-b-F16.gguf", &speech("kokoro"), 100);
    assert_eq!(t.inspect(&[&lone]).await.unwrap().mmproj, shown(&first));
}

/// 0.3.0 (Task VB): in a folder of many files, the look for a picked file's other half stops
/// after 256 names that end in `.gguf`, so a big folder is never read whole.
#[test]
fn the_look_beside_a_picked_file_stops_after_256_model_files() {
    let t = T::new();
    let picked = t.mine("many/a-Q8_0.gguf", &backbone("kokoro"), 10);
    for i in 0..300 {
        t.mine(&format!("many/f{i:03}.gguf"), b"", 0);
    }
    for i in 0..50 {
        t.mine(&format!("many/n{i:03}.txt"), b"", 0);
    }
    let seen = gguf_beside(&picked);
    assert_eq!(seen.len(), 256);
    assert!(seen.iter().all(|p| is_gguf(p) && *p != picked));
    assert_eq!(siblings(&picked).len(), SIBLINGS_MOST);
}

/// 0.3.0 (Task FW2): in a folder of more than 256 model files, a picked file's own other half
/// is found even when its name sorts after all the others, whatever order the folder lists
/// them in: the names that share the picked file's name come first, before any cap.
#[tokio::test]
async fn a_big_folder_still_gives_a_file_its_own_other_half() {
    let t = T::new();
    for i in 0..300 {
        t.mine(&format!("big/A{i:03}.gguf"), b"", 0);
    }
    let b = t.mine("big/Zebra-Q8_0.gguf", &backbone("kokoro"), 3_000);
    // Its name sorts last of all.
    let m = t.mine("big/mmproj-Zebra-F16.gguf", &speech("kokoro"), 1_000);
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(
        found.mmproj,
        shown(&m),
        "the model file finds its speech part"
    );
    assert_eq!(found.verdict, kokoro_works());
    let found = t.inspect(&[&m]).await.unwrap();
    assert_eq!(
        found.backbone,
        shown(&b),
        "the speech part finds its model file"
    );
}

/// 0.3.0 (Task FW2): a model file beside the picked one that is a link to a file elsewhere is
/// still found, as it was before Task VB.
#[cfg(unix)]
#[tokio::test]
async fn a_linked_file_beside_a_picked_one_is_found() {
    let t = T::new();
    let b = t.mine("linked/Kokoro-82M-F32.gguf", &backbone("kokoro"), 6_000);
    let real = t.mine(
        "elsewhere/mmproj-Kokoro-82M-F16.gguf",
        &speech("kokoro"),
        2_000,
    );
    let link = b.parent().unwrap().join("mmproj-Kokoro-82M-F16.gguf");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(found.mmproj, shown(&link));
    assert_eq!(found.verdict, kokoro_works());
    assert_eq!(found.size_bytes, 8_000, "the linked file's own size");
}

/// The times the file at `path` had its header read since the test began: its first bytes, to
/// tell what it is, and a speech part's whole header, for its verdict.
fn header_reads(path: &Path) -> (usize, usize) {
    let reads = HEADER_READS.lock().unwrap();
    let count = |whole: bool| reads.iter().filter(|r| r.0 == path && r.1 == whole).count();
    (count(false), count(true))
}

/// 0.3.0 (Task FW2): the speech part that is kept has its header read once to tell what it
/// is and once for its verdict, however it was found: picked alone, found beside a model file,
/// picked with its model file, or picked with another speech part.
#[tokio::test]
async fn the_chosen_speech_part_has_its_header_read_once() {
    let t = T::new();
    let b = t.mine("once/Kokoro-82M-F32.gguf", &backbone("kokoro"), 6_000);
    let m = t.mine("once/mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 2_000);
    let pictures = t.mine("once/mmproj-pictures.gguf", &vision(), 1_000);
    let mut before = header_reads(&m);
    let picks: [&[&Path]; 4] = [&[&b], &[&m], &[&b, &m], &[&pictures, &m]];
    for paths in picks {
        let found = t.inspect(paths).await.unwrap();
        assert_eq!(found.mmproj, shown(&m), "{paths:?}");
        let after = header_reads(&m);
        assert_eq!(
            (after.0 - before.0, after.1 - before.1),
            (1, 1),
            "read once to tell what it is and once for its verdict: {paths:?}"
        );
        before = after;
    }
}

/// A model file alone has no speech part; a speech part alone has no model file to go with it;
/// a speech part that makes songs says so.
#[tokio::test]
async fn half_a_model_says_what_is_missing() {
    let t = T::new();
    let b = t.mine("alone/Model-Q8_0.gguf", &backbone("llama"), 100);
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(found.backbone, shown(&b));
    assert_eq!(found.mmproj, None);
    assert_eq!(
        found.verdict,
        VoiceVerdict::CantRun {
            reason: CantRun::NoSpeechPart,
            projector: None
        }
    );
    let m = t.mine("other/mmproj-tts.gguf", &speech("kokoro"), 100);
    let found = t.inspect(&[&m]).await.unwrap();
    assert_eq!(found.backbone, None);
    assert_eq!(found.mmproj, shown(&m));
    assert_eq!(
        found.verdict,
        VoiceVerdict::CantRun {
            reason: CantRun::NoBackbone,
            projector: Some("kokoro".into())
        }
    );
    assert_eq!(found.name, "tts");
    let songs = t.mine("songs/mmproj-songs.gguf", &speech("yue2_gen"), 100);
    let model = t.mine("songs/songs-Q4_K_M.gguf", &backbone("llama"), 100);
    let found = t.inspect(&[&model, &songs]).await.unwrap();
    assert_eq!(
        found.verdict,
        VoiceVerdict::CantRun {
            reason: CantRun::Songs,
            projector: Some("yue2_gen".into())
        }
    );
}

/// Files inside the models folder say so: they are used where they are.
#[tokio::test]
async fn files_in_the_models_folder_are_inside() {
    let t = T::new();
    let b = write(
        &t.models.join("o/r/Kokoro-82M-F32.gguf"),
        &backbone("kokoro"),
        100,
    );
    let m = write(
        &t.models.join("o/r/mmproj-Kokoro-82M-F16.gguf"),
        &speech("kokoro"),
        100,
    );
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(found.mmproj, shown(&m));
    assert!(found.inside_models);
    let elsewhere = t.mine("mmproj.gguf", &speech("kokoro"), 100);
    assert!(!t.inspect(&[&b, &elsewhere]).await.unwrap().inside_models);
}

/// What is refused, and that no refusal names the person's folders or files.
#[tokio::test]
async fn wrong_picks_are_refused_without_naming_the_files() {
    let t = T::new();
    let b = t.mine("Secret-Q8_0.gguf", &backbone("llama"), 100);
    let m = t.mine("mmproj-secret.gguf", &speech("kokoro"), 100);
    let text = t.mine("secret.txt", b"words", 10);
    let code = |r: AppResult<VoiceFilesInspection>| {
        let e = r.unwrap_err();
        for part in [&e.message, &e.next_step, &e.details] {
            assert!(
                !part.contains("ecret") && !part.contains("My Voice"),
                "{part}"
            );
        }
        e.code
    };
    assert_eq!(code(t.inspect(&[]).await), "bad_request");
    assert_eq!(code(t.inspect(&[&b, &m, &m]).await), "bad_request");
    assert_eq!(code(t.inspect(&[&text]).await), "voice_not_a_model_file");
    assert_eq!(
        code(t.inspect(&[&t.mine.join("missing-secret.gguf")]).await),
        "not_found"
    );
    assert_eq!(code(t.inspect(&[&b, &b]).await), "bad_request");
}

/// 0.3.0 (Task RW2, R2-38): a picked file that is gone, or a folder picked, says the file can't
/// be opened and to pick it again: the dialog has no list to refresh. Adding says the same.
#[tokio::test]
async fn a_picked_file_that_is_gone_says_to_pick_it_again() {
    let t = T::new();
    let gone = t.mine.join("gone.gguf");
    let folder = t.mine.join("folder.gguf");
    std::fs::create_dir_all(&folder).unwrap();
    let m = t.mine("mmproj-secret.gguf", &speech("kokoro"), 100);
    for e in [
        t.inspect(&[&gone]).await.unwrap_err(),
        t.inspect(&[&folder]).await.unwrap_err(),
        t.add(&gone, &m, ImportMode::Copy).await.unwrap_err(),
        t.add(&m, &folder, ImportMode::InPlace).await.unwrap_err(),
    ] {
        assert_eq!(e.code, "not_found");
        assert_eq!(e.message, errors::FILE_MISSING);
        assert_eq!(e.next_step, "Pick the file again.");
        assert!(!e.details.contains("gone") && !e.details.contains("folder"));
    }
}

/// 0.3.0 (Task RW2, R2-29): a file beside the picked one whose name is not UTF-8 is not
/// offered as its other half: its name could not come back from the webview to be added.
/// Linux only: macOS refuses to make a file whose name is not UTF-8 ("Illegal byte sequence"),
/// so there no such file can lie beside a picked one.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_file_beside_whose_name_is_not_utf8_is_not_offered() {
    use std::os::unix::ffi::OsStrExt;
    let t = T::new();
    let b = t.mine("Kokoro-82M-F32.gguf", &backbone("kokoro"), 600);
    let odd = std::ffi::OsStr::from_bytes(b"mmproj-Kokoro-82M-\xff.gguf");
    write(&t.mine.join(odd), &speech("kokoro"), 200);
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(found.backbone, shown(&b));
    assert_eq!(found.mmproj, None, "{:?}", found.mmproj);
    assert_eq!(
        found.verdict,
        VoiceVerdict::CantRun {
            reason: CantRun::NoSpeechPart,
            projector: None
        }
    );
    // A speech part with a plain name beside it is offered.
    let m = t.mine("mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 200);
    let found = t.inspect(&[&b]).await.unwrap();
    assert_eq!(found.mmproj, shown(&m));
}

// ---- adding them --------------------------------------------------------------------------------

/// Copied: both files go into `@imported/<sha16>/` in the models folder and the person's files
/// stay as they are. The model is the person's own (`import`), named by its file, and deleting
/// it removes the copies only.
#[tokio::test]
async fn copied_files_go_into_the_models_folder_and_their_delete_keeps_the_persons() {
    let t = T::new();
    let b = t.mine("Kokoro-82M-F32.gguf", &backbone("kokoro"), 6_000);
    let m = t.mine("mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 2_000);
    let model = t.add(&b, &m, ImportMode::Copy).await.unwrap();
    assert!(model.id.starts_with("local:"), "{}", model.id);
    assert_eq!(model.id.len(), "local:".len() + 16);
    assert_eq!(model.name, "Kokoro 82M F32");
    assert_eq!(model.family, "kokoro");
    assert_eq!(model.source, "import");
    assert_eq!(model.size_bytes, 8_000);
    let row = t.store.voice_model(&model.id).await.unwrap().unwrap();
    assert_eq!(row.source, VoiceSource::Import);
    assert_eq!(row.repo, None);
    for (file, original) in [(&row.backbone, &b), (&row.mmproj, &m)] {
        assert!(!file.local);
        let sha16 = &file.sha256[..16];
        let name = original.file_name().unwrap().to_string_lossy();
        // Recorded whole (Task RW3).
        let copy = t.models.join("@imported").join(sha16).join(name.as_ref());
        assert_eq!(file.path, copy.display().to_string());
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            std::fs::read(original).unwrap()
        );
    }
    let engine = Fake::new().engine();
    super::super::models::delete(&t.store, &engine, &t.models, &model.id, || {})
        .await
        .unwrap();
    assert!(b.exists() && m.exists(), "the person's files stay");
    assert!(!t.models.join(&row.backbone.path).exists());
    assert!(!t.models.join(&row.mmproj.path).exists());
}

/// Used where they are: the row names the person's files, marked as theirs, and deleting the
/// model never removes them; inside the models folder, a copy is never made.
#[tokio::test]
async fn files_used_where_they_are_are_never_removed() {
    let t = T::new();
    let b = t.mine("Kokoro-82M-F32.gguf", &backbone("kokoro"), 600);
    let m = t.mine("mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 200);
    let model = t.add(&b, &m, ImportMode::InPlace).await.unwrap();
    let row = t.store.voice_model(&model.id).await.unwrap().unwrap();
    assert!(row.backbone.local && row.mmproj.local);
    assert_eq!(row.backbone.path, b.display().to_string());
    assert!(!t.models.join("@imported").exists());
    let engine = Fake::new().engine();
    super::super::models::delete(&t.store, &engine, &t.models, &model.id, || {})
        .await
        .unwrap();
    assert!(b.exists() && m.exists());

    // Inside the models folder "copy" uses them where they are too.
    let ib = write(
        &t.models.join("o/r/Soprano-Q8_0.gguf"),
        &backbone("qwen3"),
        300,
    );
    let im = write(
        &t.models.join("o/r/mmproj-Soprano-F16.gguf"),
        &speech("soprano"),
        300,
    );
    let model = t.add(&ib, &im, ImportMode::Copy).await.unwrap();
    let row = t.store.voice_model(&model.id).await.unwrap().unwrap();
    // Recorded whole (Task RW3), as the person's picked file is (made canonical).
    assert_eq!(
        row.backbone.path,
        dunce::canonicalize(&ib).unwrap().display().to_string()
    );
    assert!(row.backbone.local && row.mmproj.local);
    assert!(!t.models.join("@imported").exists());
    super::super::models::delete(&t.store, &engine, &t.models, &model.id, || {})
        .await
        .unwrap();
    assert!(ib.exists() && im.exists());
}

/// A pair Voice can't run is refused before anything is copied, with the reason.
#[tokio::test]
async fn a_pair_voice_cant_run_is_refused_before_a_copy() {
    let t = T::new();
    let b = t.mine("Songs-Q8_0.gguf", &backbone("llama"), 100);
    let m = t.mine("mmproj-songs.gguf", &speech("yue2_gen"), 100);
    let e = t.add(&b, &m, ImportMode::Copy).await.unwrap_err();
    assert_eq!(e.code, "voice_cant_run");
    assert!(!t.models.join("@imported").exists());
    assert!(t.store.voice_models().await.unwrap().is_empty());
    // Two speech parts are no pair either.
    let m2 = t.mine("mmproj-other.gguf", &speech("kokoro"), 100);
    let e = t.add(&m2, &m2, ImportMode::Copy).await.unwrap_err();
    assert_eq!(e.code, "bad_request");
    let e = t.add(&m2, &m, ImportMode::InPlace).await.unwrap_err();
    assert_eq!(e.code, "voice_cant_run");
}

/// 0.3.0 (Task VB): when the copying stops after the first copy (its task fails), the copy
/// this call placed under `@imported` is removed: none is left that no model uses.
#[tokio::test]
async fn a_copy_is_not_left_when_the_copying_stops_halfway() {
    fn first_then_stop(
        models_dir: &Path,
        src: &Path,
        size: u64,
        mode: ImportMode,
    ) -> AppResult<Placed> {
        if src
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("mmproj"))
        {
            panic!("the copying stopped");
        }
        place(models_dir, src, size, mode)
    }
    let t = T::new();
    let b = t.mine("Kokoro-82M-F32.gguf", &backbone("kokoro"), 600);
    let m = t.mine("mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 200);
    let e = add_with(
        &t.store,
        &t.models,
        &b,
        &m,
        ImportMode::Copy,
        first_then_stop,
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "voice_import_failed");
    assert!(!t.models.join("@imported").exists(), "no copy is left");
    assert!(t.store.voice_models().await.unwrap().is_empty());
    assert!(b.exists() && m.exists(), "the person's files stay");
}

/// The same pair added again is the same model: its row is replaced, not doubled.
#[tokio::test]
async fn the_same_pair_added_again_is_one_model() {
    let t = T::new();
    let b = t.mine("Kokoro-82M-F32.gguf", &backbone("kokoro"), 100);
    let m = t.mine("mmproj-Kokoro-82M-F16.gguf", &speech("kokoro"), 100);
    let first = t.add(&b, &m, ImportMode::Copy).await.unwrap();
    let again = t.add(&b, &m, ImportMode::Copy).await.unwrap();
    assert_eq!(first.id, again.id);
    assert_eq!(t.store.voice_models().await.unwrap().len(), 1);
}
