//! Voice models with the bundled catalog, a models folder of the test's own, a download manager
//! whose groups are recorded but not run, and a fake voice engine: the list, a suggested
//! model's download to its end (added, or refused), its first load, and its delete with shared
//! folders.

use std::path::{Path, PathBuf};

use models::catalog::Catalog;
use models::gguf::testing::Writer;
use models::voice::{VoiceEntry, voice_catalog};
use runtime::llama::tts::SpeechInfo;
use store::{
    DownloadStatus, ModelInput, ModelSource, Store, VoiceFile, VoiceModelRow, VoiceSource,
};

use super::*;
use crate::downloads::{DownloadManager, finish_gen_group};
use crate::studio::test_support::Scratch;
use crate::voice::dto::{EngineState, VoiceChoice, VoiceModel};
use crate::voice::engine::tests::Fake;
use crate::voice::prefs;

const KOKORO: &str = "kokoro-82m-f32";
const SOPRANO: &str = "soprano-1.1-80m-q8";
const QWEN: &str = "qwen3-tts-1.7b-base-q4km";
const CHATTERBOX: &str = "chatterbox-turbo-q8";

/// The bundled catalog's suggested voice model `id`.
fn entry(id: &str) -> VoiceEntry {
    voice_catalog(&Catalog::bundled())
        .entries
        .into_iter()
        .find(|e| e.id == id)
        .unwrap()
}

/// A backbone's header: a model file of kind `architecture`.
fn backbone(architecture: &str) -> Vec<u8> {
    Writer::new()
        .str("general.architecture", architecture)
        .str("general.type", "model")
        .build()
}

/// A speech mmproj's header, of family `projector`.
fn mmproj(projector: &str) -> Writer {
    Writer::new()
        .str("general.type", "mmproj")
        .bool("clip.has_gen_audio_encoder", true)
        .str("clip.gen.audio.projector_type", projector)
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

struct T {
    store: Store,
    models: PathBuf,
    downloads: DownloadManager,
    _dir: Scratch,
}

impl T {
    fn new() -> Self {
        let dir = Scratch::new();
        let models = dir.path().join("models");
        std::fs::create_dir_all(&models).unwrap();
        Self {
            store: Store::open_in_memory().unwrap(),
            models,
            downloads: DownloadManager::default(),
            _dir: dir,
        }
    }

    /// What `voice_download_suggested` does for suggested model `id`: the group recorded as
    /// `DownloadManager::start` records it, and not run. Returns its id.
    async fn start(&self, id: &str) -> String {
        let used = voice_files_used(&self.store, &self.models).await.unwrap();
        let planned = plan_download(&entry(id), &self.models, &used).unwrap();
        self.downloads
            .record_group(&self.store, &planned.meta, &planned.files)
            .await
            .unwrap()
    }

    async fn rows(&self, group: &str) -> Vec<store::Download> {
        self.store
            .list_downloads(Some(group.to_owned()))
            .await
            .unwrap()
    }

    /// Puts `backbone` and `mmproj` at the places of `group`'s two files, then finishes the
    /// group as its task does once both are fetched and checked.
    async fn complete(
        &self,
        group: &str,
        backbone: &[u8],
        mmproj: &[u8],
    ) -> crate::error::AppResult<()> {
        for row in self.rows(group).await {
            let bytes = if row.file.starts_with("mmproj") {
                mmproj
            } else {
                backbone
            };
            write(Path::new(&row.dest_path), bytes);
        }
        finish_gen_group(&self.store, &self.models, group).await
    }

    /// A file of the models folder at `relative`, written, as a voice model's file.
    fn file(&self, relative: &str) -> VoiceFile {
        write(&self.models.join(relative), b"gguf");
        VoiceFile {
            path: relative.to_owned(),
            size: 4,
            sha256: "a".repeat(64),
            local: false,
        }
    }

    /// Installs voice model `id` with these two files.
    async fn install(&self, id: &str, backbone: VoiceFile, mmproj: VoiceFile) {
        self.store
            .insert_voice_model(row(id, backbone, mmproj))
            .await
            .unwrap();
    }

    /// Puts a chat model on the Installed list whose file is `file`.
    async fn chat_model(&self, file: &Path) {
        self.store
            .upsert_model(ModelInput {
                path: file.display().to_string(),
                repo: None,
                file_name: file.file_name().unwrap().to_string_lossy().into_owned(),
                size_bytes: 4,
                sha256: None,
                gguf_summary: serde_json::json!({}),
                source: ModelSource::Download,
            })
            .await
            .unwrap();
    }

    /// Installs a Studio model whose one part's file is `file`.
    async fn studio_model(&self, file: &Path) {
        self.store
            .insert_gen_model(store::NewGenModel {
                id: "flux2-klein-4b-q4".into(),
                catalog_id: Some("flux2-klein-4b-q4".into()),
                name: "FLUX.2 klein 4B".into(),
                kind: "image".into(),
                family: "flux2-klein-4b".into(),
                recipe_id: Some("flux2-klein-4b".into()),
                parts: serde_json::json!([{"role": "llm", "file": file.display().to_string()}]),
                size_bytes: 4,
                source: store::GenSource::Catalog,
            })
            .await
            .unwrap();
    }
}

/// An installed voice model `id` of the Kokoro family with these two files.
/// A voice model row with these two files; other modules' delete tests use it too.
pub(crate) fn row(id: &str, backbone: VoiceFile, mmproj: VoiceFile) -> VoiceModelRow {
    VoiceModelRow {
        id: id.to_owned(),
        catalog_id: None,
        name: "Kokoro 82M".into(),
        family: "kokoro".into(),
        clones: false,
        tried: true,
        voices: None,
        default_voice: None,
        languages: Vec::new(),
        size_bytes: backbone.size + mmproj.size,
        source: VoiceSource::Catalog,
        repo: None,
        revision: None,
        backbone,
        mmproj,
        licence_json: None,
        added_at: "2026-11-30T09:15:02.123Z".into(),
    }
}

// ---- the list ---------------------------------------------------------------------------------

#[tokio::test]
async fn the_list_has_the_installed_models_and_each_suggestion_with_its_model_or_its_download() {
    let t = T::new();
    let kokoro = t.start(KOKORO).await;
    t.complete(&kokoro, &backbone("kokoro"), &mmproj("kokoro").build())
        .await
        .unwrap();
    let soprano = t.start(SOPRANO).await;

    let listed = list(&t.store, &Catalog::bundled()).await.unwrap();
    let e = entry(KOKORO);
    assert_eq!(
        listed.installed,
        [VoiceModel {
            id: "catalog:kokoro-82m-f32".into(),
            name: "Kokoro 82M".into(),
            family: "kokoro".into(),
            family_name: "Kokoro".into(),
            clones: false,
            tried: true,
            voices: None,
            default_voice: None,
            languages: e.languages.clone(),
            size_bytes: e.total_bytes(),
            source: "catalog".into(),
        }]
    );
    let suggested: Vec<_> = listed
        .suggested
        .iter()
        .map(|s| {
            (
                s.catalog_id.as_str(),
                s.installed_id.as_deref(),
                s.download_group.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        suggested,
        [
            (KOKORO, Some("catalog:kokoro-82m-f32"), None),
            (SOPRANO, None, Some(soprano.as_str())),
            (QWEN, None, None),
            (CHATTERBOX, None, None),
        ],
        "in the catalog's order, each with its installed model or its download"
    );
    // Each suggestion says what the catalog says.
    let qwen = &listed.suggested[2];
    let e = entry(QWEN);
    assert_eq!(
        (
            qwen.name.as_str(),
            qwen.family_name.as_str(),
            qwen.repo.as_str(),
            qwen.clones,
            qwen.voices_note.as_str(),
            qwen.languages_note.as_str(),
            qwen.why.as_str(),
            qwen.size_bytes,
            qwen.licence.id.as_str(),
        ),
        (
            e.name.as_str(),
            "Qwen3-TTS",
            e.repo.as_str(),
            true,
            e.voices_note.as_str(),
            e.languages_note.as_str(),
            e.why.as_str(),
            e.total_bytes(),
            "apache-2.0",
        )
    );
}

// ---- a suggested model's download -------------------------------------------------------------

#[tokio::test]
async fn a_suggested_model_downloads_both_files_into_its_repository_folder_checked_by_size_and_hash()
 {
    let t = T::new();
    let group = t.start(KOKORO).await;
    let e = entry(KOKORO);
    let rows = t.rows(&group).await;
    let got: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.repo.as_str(),
                r.file.as_str(),
                PathBuf::from(&r.dest_path),
                r.size_bytes,
                r.sha256.as_str(),
            )
        })
        .collect();
    let folder = t.models.join("ggml-org").join("Kokoro-82M-GGUF");
    assert_eq!(
        got,
        [
            (
                e.repo.as_str(),
                e.backbone.path.as_str(),
                folder.join(&e.backbone.path),
                e.backbone.size,
                e.backbone.sha256.as_str(),
            ),
            (
                e.repo.as_str(),
                e.mmproj.path.as_str(),
                folder.join(&e.mmproj.path),
                e.mmproj.size,
                e.mmproj.sha256.as_str(),
            ),
        ]
    );
    let planned = plan_download(&e, &t.models, &[]).unwrap();
    assert_eq!(planned.meta.commit, e.revision);
    assert_eq!(planned.meta.label, "Kokoro 82M");
    assert!(planned.meta.model_files.is_empty() && planned.meta.projector.is_none());
    assert_eq!(
        planned.meta.catalog_id, None,
        "never taken for a chat model's suggestion"
    );
    assert!(planned.meta.generator.is_none() && planned.meta.lora.is_none());
    let specs: Vec<_> = planned
        .files
        .iter()
        .map(|(spec, _)| (spec.commit.as_str(), spec.sha256.as_deref()))
        .collect();
    assert_eq!(
        specs,
        [
            (e.revision.as_str(), Some(e.backbone.sha256.as_str())),
            (e.revision.as_str(), Some(e.mmproj.sha256.as_str())),
        ]
    );
}

#[tokio::test]
async fn a_finished_download_reads_both_headers_and_adds_the_voice_model_and_nothing_else() {
    let t = T::new();
    let group = t.start(KOKORO).await;
    t.complete(&group, &backbone("kokoro"), &mmproj("kokoro").build())
        .await
        .unwrap();

    let e = entry(KOKORO);
    // Recorded whole (Task RW3), as the download's destination is spelled.
    let whole = |name: &str| {
        ::models::download::destination(&t.models, &e.repo, name)
            .unwrap()
            .display()
            .to_string()
    };
    let added = t
        .store
        .voice_model("catalog:kokoro-82m-f32")
        .await
        .unwrap()
        .expect("the row is inserted");
    assert_eq!(
        added,
        VoiceModelRow {
            id: "catalog:kokoro-82m-f32".into(),
            catalog_id: Some(KOKORO.into()),
            name: "Kokoro 82M".into(),
            family: "kokoro".into(),
            clones: false,
            tried: true,
            voices: None,
            default_voice: None,
            languages: e.languages.clone(),
            size_bytes: e.total_bytes(),
            source: VoiceSource::Catalog,
            repo: Some(e.repo.clone()),
            revision: Some(e.revision.clone()),
            backbone: VoiceFile {
                path: whole("Kokoro-82M-F32.gguf"),
                size: e.backbone.size,
                sha256: e.backbone.sha256.clone(),
                local: false,
            },
            mmproj: VoiceFile {
                path: whole("mmproj-Kokoro-82M-F16.gguf"),
                size: e.mmproj.size,
                sha256: e.mmproj.sha256.clone(),
                local: false,
            },
            licence_json: Some(serde_json::to_string(&e.licence).unwrap()),
            added_at: added.added_at.clone(),
        }
    );
    assert!(added.added_at.parse::<jiff::Timestamp>().is_ok());
    // Never a chat model or a Studio model.
    assert!(t.store.list_models().await.unwrap().is_empty());
    assert!(t.store.list_gen_models().await.unwrap().is_empty());
    assert!(t.store.list_gen_loras().await.unwrap().is_empty());
    // Done, and its files are the model's now.
    assert!(
        t.rows(&group)
            .await
            .iter()
            .all(|r| r.status == DownloadStatus::Completed)
    );
    for file in [&added.backbone, &added.mmproj] {
        assert!(t.models.join(&file.path).is_file());
    }
}

#[tokio::test]
async fn a_model_voice_cannot_run_is_refused_in_plain_words_and_the_files_its_group_wrote_go() {
    for (backbone, mmproj, words) in [
        (
            backbone("kokoro"),
            mmproj("yue2_gen").build(),
            "Voice can't run this model: it makes songs, not speech.",
        ),
        (
            backbone("kokoro"),
            Writer::new().str("general.type", "mmproj").build(),
            "Voice can't run this model: it has no speech part.",
        ),
        (
            mmproj("kokoro").build(),
            mmproj("kokoro").build(),
            "Voice can't run this model: it has no model file to go with its speech part.",
        ),
        (
            backbone("kokoro"),
            b"not a model file".to_vec(),
            "Voice can't run this model: its files could not be read.",
        ),
    ] {
        let t = T::new();
        let group = t.start(KOKORO).await;
        let e = t.complete(&group, &backbone, &mmproj).await.unwrap_err();
        assert_eq!(
            (e.code.as_str(), e.message.as_str()),
            ("voice_cant_run", words)
        );
        assert!(t.store.voice_models().await.unwrap().is_empty(), "{words}");
        for row in t.rows(&group).await {
            assert!(!Path::new(&row.dest_path).exists(), "{words}");
        }
        assert!(
            !t.models.join("ggml-org").exists(),
            "and their emptied folders"
        );
        assert!(t.models.exists(), "never the models folder");
        assert!(t.store.list_models().await.unwrap().is_empty());
    }
}

// ---- the first load ---------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn preparing_a_model_loads_it_and_keeps_its_voices_and_the_default_its_speech_part_names() {
    for (named, default) in [
        (Some("am_adam"), Some("am_adam")),
        // None named, or one that is not among its voices: the first.
        (None, Some("af_heart")),
        (Some("nobody"), Some("af_heart")),
    ] {
        let t = T::new();
        let group = t.start(KOKORO).await;
        let mut speech = mmproj("kokoro");
        if let Some(named) = named {
            speech = speech.str("clip.gen.audio.default_voice", named);
        }
        t.complete(&group, &backbone("kokoro"), &speech.build())
            .await
            .unwrap();
        let fake = Fake::new();
        let engine = fake.engine();

        // Task X1: the webview is told the models changed, once, with the voices stored.
        let told = std::sync::Mutex::new(Vec::new());
        let model = prepare(
            &t.store,
            &engine,
            &t.models,
            "catalog:kokoro-82m-f32",
            |stored: &VoiceModel| told.lock().unwrap().push(stored.clone()),
        )
        .await
        .unwrap();
        let voices = Some(vec!["af_heart".to_owned(), "am_adam".to_owned()]);
        let default = default.map(str::to_owned);
        assert_eq!((&model.voices, &model.default_voice), (&voices, &default));
        let told = told.into_inner().unwrap();
        assert_eq!(told.len(), 1);
        assert_eq!(
            (&told[0].voices, &told[0].default_voice),
            (&voices, &default)
        );
        let stored = t
            .store
            .voice_model("catalog:kokoro-82m-f32")
            .await
            .unwrap()
            .unwrap();
        assert_eq!((stored.voices, stored.default_voice), (voices, default));
        // Loaded through the engine, so its status shows.
        let status = engine.status();
        assert_eq!(
            (status.state, status.model_id.as_deref()),
            (EngineState::Ready, Some("catalog:kokoro-82m-f32"))
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_model_with_no_voices_of_its_own_keeps_an_empty_list_and_no_default() {
    let t = T::new();
    let group = t.start(QWEN).await;
    t.complete(
        &group,
        &backbone("qwen3tts"),
        &mmproj("qwen3tts_gen")
            .bool("clip.has_audio_encoder", true)
            .str("clip.audio.projector_type", "qwen3tts_spkenc")
            .build(),
    )
    .await
    .unwrap();
    let id = "catalog:qwen3-tts-1.7b-base-q4km";
    assert!(t.store.voice_model(id).await.unwrap().unwrap().clones);
    let fake = Fake::new();
    fake.set_info(Ok(SpeechInfo {
        speaks: true,
        voices: Vec::new(),
    }));
    let engine = fake.engine();

    let model = prepare(&t.store, &engine, &t.models, id, |_: &VoiceModel| {})
        .await
        .unwrap();
    assert_eq!(
        (model.voices, model.default_voice),
        (Some(Vec::new()), None)
    );
    let stored = t.store.voice_model(id).await.unwrap().unwrap();
    assert_eq!(
        (stored.voices, stored.default_voice),
        (Some(Vec::new()), None)
    );
}

#[tokio::test(start_paused = true)]
async fn preparing_a_model_that_is_not_installed_says_so() {
    let t = T::new();
    let engine = Fake::new().engine();
    let mut told = false;
    let e = prepare(
        &t.store,
        &engine,
        &t.models,
        "catalog:kokoro-82m-f32",
        |_: &VoiceModel| told = true,
    )
    .await
    .unwrap_err();
    assert_eq!(e.code, "voice_no_model");
    assert!(!told, "nothing changed, so nothing is told");
    assert_eq!(engine.status().state, EngineState::Stopped);
}

// ---- delete -----------------------------------------------------------------------------------

/// The folder the shared-folder tests put every file in, as Kokoro's download does.
const FOLDER: &str = "ggml-org/Kokoro-82M-GGUF";

#[tokio::test(start_paused = true)]
async fn deleting_a_model_stops_the_engine_that_holds_it_and_removes_the_files_nothing_else_uses() {
    let t = T::new();
    let backbone = t.file(&format!("{FOLDER}/Kokoro-82M-F32.gguf"));
    let speech = t.file(&format!("{FOLDER}/mmproj-Kokoro-82M-F16.gguf"));
    // Another file in the folder, of nothing installed: not the delete's to remove.
    let stray = t.file(&format!("{FOLDER}/README.gguf"));
    t.install("catalog:kokoro", backbone.clone(), speech.clone())
        .await;
    let fake = Fake::new();
    let engine = fake.engine();
    let kokoro = t
        .store
        .voice_model("catalog:kokoro")
        .await
        .unwrap()
        .unwrap();
    engine.ensure(&kokoro).await.unwrap();

    delete(&t.store, &engine, &t.models, "catalog:kokoro", || {})
        .await
        .unwrap();
    assert!(
        t.store
            .voice_model("catalog:kokoro")
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(
        engine.status().state,
        EngineState::Stopped,
        "the engine held it"
    );
    assert!(!t.models.join(&backbone.path).exists());
    assert!(!t.models.join(&speech.path).exists());
    assert!(t.models.join(&stray.path).exists());

    // A model that is not installed (any more): nothing to do.
    delete(&t.store, &engine, &t.models, "catalog:kokoro", || {})
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn deleting_a_model_leaves_an_engine_that_holds_another_one() {
    let t = T::new();
    let a = (
        t.file(&format!("{FOLDER}/a.gguf")),
        t.file(&format!("{FOLDER}/mmproj-a.gguf")),
    );
    let b = (
        t.file(&format!("{FOLDER}/b.gguf")),
        t.file(&format!("{FOLDER}/mmproj-b.gguf")),
    );
    t.install("catalog:a", a.0, a.1).await;
    t.install("catalog:b", b.0, b.1).await;
    let engine = Fake::new().engine();
    let held = t.store.voice_model("catalog:b").await.unwrap().unwrap();
    engine.ensure(&held).await.unwrap();

    delete(&t.store, &engine, &t.models, "catalog:a", || {})
        .await
        .unwrap();
    let status = engine.status();
    assert_eq!(
        (status.state, status.model_id.as_deref()),
        (EngineState::Ready, Some("catalog:b"))
    );
}

/// Task RW1: deleting the saved default model takes it out of the preferences, and a built-in
/// voice of it with it (another model names its voices otherwise), so Read aloud never asks for a
/// model that is gone. A voice of the person's stays: any model that clones speaks it. The
/// webview is told after the preferences changed (`voice-models-changed`). Deleting another
/// model leaves them as they are.
#[tokio::test(start_paused = true)]
async fn deleting_the_default_model_takes_it_and_its_built_in_voice_out_of_the_preferences() {
    let t = T::new();
    let engine = Fake::new().engine();
    for id in ["a", "b"] {
        let backbone = t.file(&format!("{FOLDER}/{id}.gguf"));
        let speech = t.file(&format!("{FOLDER}/mmproj-{id}.gguf"));
        t.install(&format!("catalog:{id}"), backbone, speech).await;
    }
    let mut saved = prefs::load(&t.store).await;
    saved.default_model_id = Some("catalog:a".into());
    saved.default_voice = VoiceChoice::BuiltIn {
        name: "af_heart".into(),
    };
    prefs::save(&t.store, &saved).await.unwrap();

    delete(&t.store, &engine, &t.models, "catalog:b", || {})
        .await
        .unwrap();
    assert_eq!(
        prefs::load(&t.store).await,
        saved,
        "another model: as they were"
    );

    delete(&t.store, &engine, &t.models, "catalog:a", || {})
        .await
        .unwrap();
    let now = prefs::load(&t.store).await;
    assert_eq!(now.default_model_id, None);
    assert_eq!(now.default_voice, VoiceChoice::Default);
}

#[tokio::test(start_paused = true)]
async fn deleting_the_default_model_keeps_a_default_voice_of_the_persons() {
    let t = T::new();
    let engine = Fake::new().engine();
    let backbone = t.file(&format!("{FOLDER}/q.gguf"));
    let speech = t.file(&format!("{FOLDER}/mmproj-q.gguf"));
    t.install("catalog:qwen", backbone, speech).await;
    let mira = VoiceChoice::Own {
        voice_id: "6f1c1d8e-0000-4000-8000-000000000001".into(),
    };
    let mut saved = prefs::load(&t.store).await;
    saved.default_model_id = Some("catalog:qwen".into());
    saved.default_voice = mira.clone();
    prefs::save(&t.store, &saved).await.unwrap();

    delete(&t.store, &engine, &t.models, "catalog:qwen", || {})
        .await
        .unwrap();
    let now = prefs::load(&t.store).await;
    assert_eq!(now.default_model_id, None);
    assert_eq!(now.default_voice, mira);
}

#[tokio::test(start_paused = true)]
async fn deleting_a_model_keeps_each_file_a_chat_studio_or_other_voice_model_uses() {
    let t = T::new();
    let engine = Fake::new().engine();
    let backbone = t.file(&format!("{FOLDER}/Kokoro-82M-F32.gguf"));
    let speech = t.file(&format!("{FOLDER}/mmproj-Kokoro-82M-F16.gguf"));
    let full = |f: &VoiceFile| t.models.join(&f.path);

    // A chat model uses the backbone and a Studio model the speech part.
    t.install("catalog:kokoro", backbone.clone(), speech.clone())
        .await;
    t.chat_model(&full(&backbone)).await;
    t.studio_model(&full(&speech)).await;
    delete(&t.store, &engine, &t.models, "catalog:kokoro", || {})
        .await
        .unwrap();
    assert!(
        t.store
            .voice_model("catalog:kokoro")
            .await
            .unwrap()
            .is_none()
    );
    assert!(full(&backbone).exists(), "a chat model uses it");
    assert!(full(&speech).exists(), "a Studio model uses it");

    // Another voice model uses the speech part (spelled another way): only the backbone goes.
    for m in t.store.list_models().await.unwrap() {
        t.store.delete_model(m.id).await.unwrap();
    }
    t.store.delete_gen_model("flux2-klein-4b-q4").await.unwrap();
    t.install("catalog:kokoro", backbone.clone(), speech.clone())
        .await;
    let other_backbone = t.file(&format!("{FOLDER}/Other-F16.gguf"));
    let shared = VoiceFile {
        path: full(&speech).display().to_string(),
        ..speech.clone()
    };
    t.install("repo:other", other_backbone, shared).await;
    delete(&t.store, &engine, &t.models, "catalog:kokoro", || {})
        .await
        .unwrap();
    assert!(!full(&backbone).exists());
    assert!(full(&speech).exists(), "another voice model uses it");
    assert!(
        t.models.join(FOLDER).is_dir(),
        "the folder holds files still"
    );
}

#[tokio::test(start_paused = true)]
async fn deleting_a_model_keeps_a_file_a_download_writes_and_a_file_the_person_brought() {
    let t = T::new();
    let engine = Fake::new().engine();

    // A download of Kokoro writes its files: they stay while it can go on.
    let group = t.start(KOKORO).await;
    let e = entry(KOKORO);
    let backbone = t.file(&format!("{FOLDER}/{}", e.backbone.path));
    let speech = t.file(&format!("{FOLDER}/{}", e.mmproj.path));
    t.install("catalog:kokoro-82m-f32", backbone.clone(), speech.clone())
        .await;
    delete(
        &t.store,
        &engine,
        &t.models,
        "catalog:kokoro-82m-f32",
        || {},
    )
    .await
    .unwrap();
    assert!(t.models.join(&backbone.path).exists());
    assert!(t.models.join(&speech.path).exists());
    assert_eq!(t.rows(&group).await.len(), 2);

    // The person's own files, used where they are (here inside the models folder): never.
    let own_backbone = VoiceFile {
        path: t.file("mine/voice.gguf").path,
        local: true,
        ..backbone.clone()
    };
    let own_speech = VoiceFile {
        path: t
            .models
            .join("mine/mmproj-voice.gguf")
            .display()
            .to_string(),
        local: true,
        ..speech
    };
    write(Path::new(&own_speech.path), b"gguf");
    let own_backbone = VoiceFile {
        path: t.models.join(&own_backbone.path).display().to_string(),
        ..own_backbone
    };
    t.install(
        "local:0123456789abcdef",
        own_backbone.clone(),
        own_speech.clone(),
    )
    .await;
    delete(
        &t.store,
        &engine,
        &t.models,
        "local:0123456789abcdef",
        || {},
    )
    .await
    .unwrap();
    assert!(Path::new(&own_backbone.path).exists());
    assert!(Path::new(&own_speech.path).exists());
    assert!(
        t.store
            .voice_model("local:0123456789abcdef")
            .await
            .unwrap()
            .is_none()
    );
}

/// 0.3.0 (Task VB): once the row is gone, a clean-up of its files that fails does not fail the
/// delete: the list is told it changed and the call answers, so the model does not stay on the
/// list while a second Delete finds nothing to do.
#[tokio::test(start_paused = true)]
async fn a_delete_whose_clean_up_fails_tells_the_list_and_succeeds() {
    let t = T::new();
    let backbone = t.file(&format!("{FOLDER}/Kokoro-82M-F32.gguf"));
    let speech = t.file(&format!("{FOLDER}/mmproj-Kokoro-82M-F16.gguf"));
    t.install("catalog:kokoro", backbone, speech).await;
    // A download whose saved plan cannot be read: the clean-up's look at what downloads
    // write fails.
    let group = t.start(SOPRANO).await;
    t.store
        .set_setting(&format!("downloadGroup:{group}"), &42)
        .await
        .unwrap();
    let engine = Fake::new().engine();
    let told = std::sync::atomic::AtomicUsize::new(0);
    let changed = || {
        told.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    };

    delete(&t.store, &engine, &t.models, "catalog:kokoro", changed)
        .await
        .unwrap();
    assert_eq!(told.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert!(
        t.store
            .voice_model("catalog:kokoro")
            .await
            .unwrap()
            .is_none()
    );
}

/// An engine that holds every model and records, each time it is told to stop, whether the
/// model's row was still installed then.
struct RowAtStop {
    store: Store,
    rows: std::sync::Mutex<Vec<bool>>,
}

#[async_trait::async_trait]
impl HoldsModels for RowAtStop {
    async fn stop_if_holding(&self, id: &str) -> bool {
        let there = self.store.voice_model(id).await.unwrap().is_some();
        self.rows.lock().unwrap().push(there);
        true
    }
}

/// 0.3.0 (Task VB): the row goes before the engine holding the model is stopped, so a request
/// that comes between the two finds no model and cannot load it again.
#[tokio::test]
async fn a_delete_removes_the_row_before_it_stops_the_engine() {
    let t = T::new();
    let backbone = t.file(&format!("{FOLDER}/Kokoro-82M-F32.gguf"));
    let speech = t.file(&format!("{FOLDER}/mmproj-Kokoro-82M-F16.gguf"));
    t.install("catalog:kokoro", backbone, speech).await;
    let engine = RowAtStop {
        store: t.store.clone(),
        rows: std::sync::Mutex::new(Vec::new()),
    };

    delete(&t.store, &engine, &t.models, "catalog:kokoro", || {})
        .await
        .unwrap();
    assert_eq!(*engine.rows.lock().unwrap(), [false]);
}

// ---- the files in use -------------------------------------------------------------------------

#[tokio::test]
async fn every_voice_models_files_count_as_in_use_wherever_they_are() {
    // A whole path on this system: on Windows one with a drive, since a path that starts at
    // the root without one is read on the models folder's drive.
    let elsewhere = if cfg!(windows) {
        r"C:\elsewhere\mmproj-own.gguf"
    } else {
        "/elsewhere/mmproj-own.gguf"
    };
    let t = T::new();
    let backbone = t.file(&format!("{FOLDER}/Kokoro-82M-F32.gguf"));
    let speech = VoiceFile {
        path: elsewhere.into(),
        sha256: "b".repeat(64),
        local: true,
        ..backbone.clone()
    };
    t.install("catalog:kokoro", backbone.clone(), speech).await;

    // Spelled as the download's destination is (on Windows, with `\` throughout).
    let full = ::models::download::destination(&t.models, FOLDER, "Kokoro-82M-F32.gguf")
        .unwrap()
        .display()
        .to_string();
    assert_eq!(
        voice_model_paths(&t.store, &t.models).await.unwrap(),
        [full.clone(), elsewhere.to_owned()]
    );
    assert_eq!(
        voice_files_used(&t.store, &t.models).await.unwrap(),
        [
            crate::hub::UsedFile {
                path: full,
                sha256: Some("a".repeat(64)),
            },
            crate::hub::UsedFile {
                path: elsewhere.into(),
                sha256: Some("b".repeat(64)),
            },
        ]
    );
}

/// Task RW3 (R5-1): a person's files picked inside the models folder (recorded relative, and
/// `local`, before Task RW3) count as in use where they are, spelled as a download's destination
/// is, so a chat or Studio delete of the same file is refused.
#[tokio::test]
async fn a_persons_files_inside_the_models_folder_count_as_in_use_where_they_are() {
    let t = T::new();
    let own = |name: &str| VoiceFile {
        local: true,
        ..t.file(&format!("o/r/{name}"))
    };
    t.install(
        "local:soprano",
        own("Soprano-Q8_0.gguf"),
        own("mmproj-Soprano-F16.gguf"),
    )
    .await;
    let at = |name: &str| {
        ::models::download::destination(&t.models, "o/r", name)
            .unwrap()
            .display()
            .to_string()
    };
    assert_eq!(
        voice_model_paths(&t.store, &t.models).await.unwrap(),
        [at("Soprano-Q8_0.gguf"), at("mmproj-Soprano-F16.gguf")]
    );
    let used = crate::hub::app_model_files(&t.store, &t.models)
        .await
        .unwrap();
    let file = t.models.join("o").join("r").join("Soprano-Q8_0.gguf");
    assert!(crate::hub::used_elsewhere(&[], &used, &file));
}

/// Task RW3 (R4-1): a downloaded voice model's files are recorded whole, spelled as their
/// download's destination is (so a check by text still finds a download writing one), and a
/// change of the models folder, which moves nothing, strands nothing: the model still loads,
/// its files still count as in use for a chat or Studio delete, and Delete frees them in the
/// folder they were downloaded to.
#[tokio::test(start_paused = true)]
async fn a_downloaded_model_keeps_working_after_the_models_folder_changes() {
    let t = T::new();
    let group = t.start(KOKORO).await;
    let mut downloaded: Vec<String> = t
        .rows(&group)
        .await
        .into_iter()
        .map(|r| r.dest_path)
        .collect();
    t.complete(&group, &backbone("kokoro"), &mmproj("kokoro").build())
        .await
        .unwrap();
    let id = "catalog:kokoro-82m-f32";
    let row = t.store.voice_model(id).await.unwrap().unwrap();
    let mut recorded = vec![row.backbone.path.clone(), row.mmproj.path.clone()];
    recorded.sort();
    downloaded.sort();
    assert_eq!(
        recorded, downloaded,
        "recorded as the downloads' destinations"
    );

    // The person picks another models folder (Models > Installed > Change folder): nothing moves.
    let moved = t.models.parent().unwrap().join("models-2");
    std::fs::create_dir_all(&moved).unwrap();

    let fake = Fake::new();
    fake.find_files_in(&moved);
    let engine = fake.engine();
    let started = engine.ensure(&row).await;
    assert!(
        started.is_ok(),
        "it still loads: {:?}",
        started.err().map(|e| e.message)
    );

    let used = crate::hub::app_model_files(&t.store, &moved).await.unwrap();
    for file in &downloaded {
        assert!(
            crate::hub::used_elsewhere(&[], &used, Path::new(file)),
            "in use for a chat or Studio delete"
        );
    }

    delete(&t.store, &engine, &moved, id, || {}).await.unwrap();
    for file in &downloaded {
        assert!(
            !Path::new(file).exists(),
            "freed in the folder it was downloaded to"
        );
    }
    assert!(
        !t.models.join("ggml-org").exists(),
        "with the folders that leaves empty"
    );
    assert!(t.models.is_dir(), "the old models folder itself stays");
}

/// Task RW3 (R4-1): a row recorded before Task RW3 (each file relative to the models folder) is
/// recorded whole at start: where its download put it when the downloads list still has that
/// download, though the models folder changed since; else in the models folder now, where it was
/// read until now. A row recorded whole is left as it is.
#[tokio::test]
async fn a_row_recorded_relative_is_recorded_whole_where_its_download_put_it() {
    let t = T::new();
    let group = t.start(KOKORO).await;
    t.complete(&group, &backbone("kokoro"), &mmproj("kokoro").build())
        .await
        .unwrap();
    let id = "catalog:kokoro-82m-f32";
    let mut old = t.store.voice_model(id).await.unwrap().unwrap();
    let whole = (old.backbone.path.clone(), old.mmproj.path.clone());
    old.backbone.path = format!("{FOLDER}/Kokoro-82M-F32.gguf");
    old.mmproj.path = format!("{FOLDER}/mmproj-Kokoro-82M-F16.gguf");
    t.store.insert_voice_model(old).await.unwrap();
    // One no download on the list put there.
    let lone = t.file("o/r/a.gguf");
    let lone_speech = t.file("o/r/mmproj-a.gguf");
    t.install("repo:lone", lone.clone(), lone_speech).await;

    let moved = t.models.parent().unwrap().join("models-2");
    assert_eq!(pin_file_paths(&t.store, &moved).await.unwrap(), 2);

    let now = t.store.voice_model(id).await.unwrap().unwrap();
    assert_eq!((now.backbone.path, now.mmproj.path), whole);
    let lone_now = t.store.voice_model("repo:lone").await.unwrap().unwrap();
    assert_eq!(
        lone_now.backbone.path,
        crate::voice::engine::file_path(&moved, &lone)
            .display()
            .to_string()
    );
    assert_eq!(pin_file_paths(&t.store, &moved).await.unwrap(), 0);
}

/// Review round 3 (R3-30): the two download commands make the models folder off the async
/// workers (a slow or network disk holds no other command meanwhile); a folder that cannot be
/// made says so in plain words.
#[tokio::test]
async fn the_models_folder_is_made_for_a_download_and_a_failure_says_so() {
    let scratch = Scratch::new();
    let dir = scratch.path().join("drive").join("models");
    make_models_dir(&dir).await.unwrap();
    assert!(dir.is_dir());

    let in_the_way = scratch.path().join("not-a-folder");
    std::fs::write(&in_the_way, b"a file").unwrap();
    let err = make_models_dir(&in_the_way.join("models"))
        .await
        .unwrap_err();
    assert_eq!(err.code, "models_dir");
    assert_eq!(err.message, "The models folder could not be created.");
    assert_eq!(
        err.next_step,
        "Choose another folder in Models → Installed."
    );
}
