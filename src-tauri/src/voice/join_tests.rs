//! The two halves of Voice joined on the real engine (0.3.0 Task X1): voice models added
//! through the app's own registration (`import::add`, the body of `voice_add_files`, the files
//! used where they are), their first load through the voice engine (`models::prepare`), clips
//! made by `Clips` through `VoiceEngine` and the pinned `llama-server`, and, with a model that
//! clones, a voice made by `voices::create` from a recording another model spoke.
//!
//! It reads the env vars `crates/runtime/tests/llama_voice.rs` reads (`LLAMA_SERVER_BIN`,
//! `TEST_VOICE_GGUF`, `TEST_VOICE_MMPROJ`: Soprano 1.1 in CI) and skips with a note when one is
//! unset. Kokoro and Chatterbox Turbo are used when their files lie beside `TEST_VOICE_GGUF`
//! (`.cache/models/voice`), under the names their repositories give them; each part without
//! its files says so and is left out.
//!
//! Only the server's start is the test's own: the app starts it through its `AppHandle`, so
//! here `Servers` starts it the same way with the same flags (`engine::launch_config`), on the
//! processor, with two threads (`-t 2`) where the app takes half the cores. Each timing is
//! printed: the engine's start with the first model, each clip, and the voice made.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use runtime::llama::tts::{SpeechInfo, TtsError, TtsRequest};
use runtime::{BackendKind, Candidate, RunningServer, RuntimeLayout, StartSpec};
use tokio::sync::mpsc;
use voice::wav;

use super::clips::{ClipDeps, ClipSink, Clips};
use super::dto::{NewVoice, VoiceChoice, VoiceClip, VoiceClipState, VoiceEngineStatus};
use super::engine::{
    Card, CardNow, Clock, EngineDeps, Launch, Server, Servers, StatusSink, VoiceEngine, file_path,
    launch_config, load_timeout, without_paths,
};
use super::speak::Reading;
use crate::error::AppResult;
use crate::studio::import::ImportMode;
use crate::studio::test_support::Scratch;

/// The processor threads every server here gets (`-t`).
const THREADS: u16 = 2;

/// How long a clip may take on a busy processor.
const CLIP_TIMEOUT: Duration = Duration::from_secs(1800);

/// Two sentences: two requests to the engine, joined into one clip.
const TWO_SENTENCES: &str = "The first sentence is short. The second one follows it.";

/// About ten seconds of speech, read aloud by Kokoro, from which a voice is made.
const REFERENCE_TEXT: &str = "A voice is made from a recording of five to fifteen seconds of \
    clear speech. This one was spoken by another model, so that the test needs no person's \
    voice at all.";

fn var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The pair `backbone` and `mmproj` in `dir`, when both are there.
fn beside(dir: &Path, backbone: &str, mmproj: &str) -> Option<(PathBuf, PathBuf)> {
    let (b, m) = (dir.join(backbone), dir.join(mmproj));
    (b.is_file() && m.is_file()).then_some((b, m))
}

/// The app's start of a voice model's server, without the app: the processor backend beside
/// `LLAMA_SERVER_BIN`, found as the app finds a development runtime, and the app's flags.
struct RealServers {
    bin: PathBuf,
    models_dir: PathBuf,
}

#[async_trait]
impl Servers for RealServers {
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>> {
        let dir = self.bin.parent().expect("a folder").to_path_buf();
        let layout = RuntimeLayout {
            installed_dir: None,
            packs_dir: dir.join("no-packs-here"),
            dev_override: Some(dir),
        };
        let backend = runtime::discover(&layout)
            .into_iter()
            .find(|b| b.kind == BackendKind::Cpu)
            .expect("the processor backend beside LLAMA_SERVER_BIN");
        assert!(!launch.on_card, "no graphics card is offered here");
        let files = [
            file_path(&self.models_dir, &launch.backbone),
            file_path(&self.models_dir, &launch.mmproj),
        ];
        let candidate = Candidate {
            backend: backend.clone(),
            device: None,
            hip_visible_devices: None,
        };
        let spec = StartSpec {
            backend,
            launch: launch_config(
                &candidate,
                files[0].clone(),
                files[1].clone(),
                runtime::free_loopback_port().expect("a port"),
                runtime::random_api_key(),
                THREADS,
            ),
            load_timeout: load_timeout(launch.backbone.size.saturating_add(launch.mmproj.size)),
        };
        let (events, mut heard) = mpsc::unbounded_channel();
        tokio::spawn(async move { while heard.recv().await.is_some() {} });
        let server = runtime::start(spec, events).await.map_err(|e| {
            super::errors::engine_not_started(format!(
                "{:?}\n\n{}",
                e.failure(),
                e.stderr_tail().join("\n")
            ))
        })?;
        Ok(Box::new(RealServer {
            server: Some(server),
            files,
        }))
    }

    async fn speech_info(&self, base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError> {
        runtime::llama::tts::speech_info(base_url, api_key).await
    }

    async fn speak(
        &self,
        base_url: &str,
        api_key: &str,
        request: &TtsRequest,
        timeout: Duration,
    ) -> Result<Vec<u8>, TtsError> {
        runtime::llama::tts::speak(base_url, api_key, request, timeout).await
    }
}

/// A started server; dropping it ends its process.
struct RealServer {
    server: Option<RunningServer>,
    files: [PathBuf; 2],
}

#[async_trait]
impl Server for RealServer {
    fn base_url(&self) -> String {
        self.server
            .as_ref()
            .map(RunningServer::base_url)
            .unwrap_or_default()
    }

    fn api_key(&self) -> String {
        self.server
            .as_ref()
            .map(|s| s.api_key().to_owned())
            .unwrap_or_default()
    }

    async fn wait_exit(&mut self) {
        if let Some(server) = self.server.as_mut() {
            server.wait_exit().await;
        }
    }

    fn last_lines(&self) -> String {
        let tail = self
            .server
            .as_ref()
            .map(|s| s.stderr_tail().join("\n"))
            .unwrap_or_default();
        without_paths(&tail, &[self.files[0].as_path(), self.files[1].as_path()])
    }

    async fn stop(mut self: Box<Self>) {
        if let Some(server) = self.server.take() {
            server.stop().await;
        }
    }
}

/// A computer with no graphics card the engine can use.
struct NoCard;

#[async_trait]
impl Card for NoCard {
    async fn now(&self) -> CardNow {
        CardNow {
            free_bytes: None,
            chat_on_card: false,
            studio_working: false,
        }
    }
}

struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> i64 {
        jiff::Timestamp::now().as_millisecond()
    }
}

/// The engine's statuses, the last one kept.
#[derive(Default)]
struct Statuses(StdMutex<Option<VoiceEngineStatus>>);

impl StatusSink for Statuses {
    fn status(&self, status: &VoiceEngineStatus) {
        *self.0.lock().unwrap() = Some(status.clone());
    }
}

/// Each clip's new state, as the `voice-clip` event would carry it.
struct Events(mpsc::UnboundedSender<VoiceClip>);

impl ClipSink for Events {
    fn clip(&self, clip: &VoiceClip) {
        let _ = self.0.send(clip.clone());
    }
}

/// Makes a clip and waits until it ends; returns it with its file and how long it took.
async fn clip(
    clips: &Arc<Clips>,
    events: &mut mpsc::UnboundedReceiver<VoiceClip>,
    (text, model, voice): (&str, &str, VoiceChoice),
) -> (VoiceClip, Vec<u8>, Duration) {
    let making = Instant::now();
    let started = clips.start(text, model, &voice).await.unwrap();
    let ended = tokio::time::timeout(CLIP_TIMEOUT, async {
        loop {
            let clip = events.recv().await.expect("the events stopped");
            if clip.id == started.id && clip.state != VoiceClipState::Working {
                return clip;
            }
        }
    })
    .await
    .expect("the clip ended in time");
    let took = making.elapsed();
    let error = ended
        .error
        .as_ref()
        .map(|e| (&e.code, &e.message, &e.details));
    assert_eq!(ended.state, VoiceClipState::Done, "{error:?}");
    let bytes = clips.bytes(&ended.id).await.unwrap();
    (ended, bytes, took)
}

fn seconds(pcm: &wav::Pcm) -> f64 {
    pcm.samples.len() as f64 / f64::from(pcm.rate)
}

/// The clip's file is a WAV file of more than a second, with the AI label.
fn check_sound(bytes: &[u8]) -> wav::Pcm {
    let pcm = wav::parse(bytes).expect("the clip is a WAV file");
    assert!(seconds(&pcm) > 1.0, "{} s", seconds(&pcm));
    assert_eq!(
        wav::label(bytes),
        Some((wav::SOFTWARE.to_owned(), wav::AI_COMMENT.to_owned())),
        "the clip's file carries the AI label"
    );
    pcm
}

#[tokio::test(flavor = "multi_thread")]
async fn voice_models_added_by_the_app_speak_through_the_real_engine() {
    let (Some(bin), Some(soprano), Some(soprano_mmproj)) = (
        var("LLAMA_SERVER_BIN"),
        var("TEST_VOICE_GGUF"),
        var("TEST_VOICE_MMPROJ"),
    ) else {
        eprintln!(
            "skipping: set LLAMA_SERVER_BIN, TEST_VOICE_GGUF and TEST_VOICE_MMPROJ to run it"
        );
        return;
    };
    let shelf = soprano.parent().expect("a folder").to_path_buf();
    let home = Scratch::new();
    let models_dir = home.path().join("models");
    let folder = home.path().join("voice");
    std::fs::create_dir_all(&models_dir).unwrap();
    let store = store::Store::open(&home.path().join("app.db"))
        .await
        .unwrap();

    let statuses = Arc::new(Statuses::default());
    let engine = VoiceEngine::new(EngineDeps {
        servers: Arc::new(RealServers {
            bin,
            models_dir: models_dir.clone(),
        }),
        card: Arc::new(NoCard),
        clock: Arc::new(SystemClock),
        sink: statuses.clone(),
    });
    let (tx, mut events) = mpsc::unbounded_channel();
    let clips = Clips::new(ClipDeps {
        store: store.clone(),
        speaker: engine.clone(),
        sink: Arc::new(Events(tx)),
        default_folder: folder.clone(),
    });
    // Each model added as the app adds a person's own files, with how long that took.
    let add = |backbone: PathBuf, mmproj: PathBuf| {
        let (store, models_dir) = (store.clone(), models_dir.clone());
        async move {
            let adding = Instant::now();
            let model =
                super::import::add(&store, &models_dir, &backbone, &mmproj, ImportMode::InPlace)
                    .await
                    .unwrap();
            eprintln!(
                "{}: added in {:.1} s",
                model.name,
                adding.elapsed().as_secs_f64()
            );
            model
        }
    };

    // Soprano, added as a person adds their own files; first loaded by a clip.
    let soprano = add(soprano, soprano_mmproj).await;
    assert!(soprano.id.starts_with("local:"), "{}", soprano.id);
    let (made, bytes, took) = clip(
        &clips,
        &mut events,
        (TWO_SENTENCES, &soprano.id, VoiceChoice::Default),
    )
    .await;
    assert_eq!((made.pieces_done, made.pieces_total), (2, 2));
    let pcm = check_sound(&bytes);
    eprintln!(
        "Soprano, -t {THREADS}: the engine started and two sentences gave {:.2} s of sound at {} Hz \
         in {:.1} s",
        seconds(&pcm),
        pcm.rate,
        took.as_secs_f64()
    );

    let Some((kokoro, kokoro_mmproj)) =
        beside(&shelf, "Kokoro-82M-F32.gguf", "mmproj-Kokoro-82M-F16.gguf")
    else {
        eprintln!(
            "no Kokoro beside TEST_VOICE_GGUF: the built-in voice and the clone are left out"
        );
        engine.stop().await;
        return;
    };
    // Kokoro: its first load learns its built-in voices (the engine moves from Soprano to it).
    let kokoro = add(kokoro, kokoro_mmproj).await;
    let loading = Instant::now();
    let kokoro = super::models::prepare(&store, &engine, &models_dir, &kokoro.id, |_| {})
        .await
        .unwrap();
    let started = loading.elapsed();
    let status = statuses.0.lock().unwrap().clone().expect("a status");
    assert_eq!(status.model_id.as_deref(), Some(kokoro.id.as_str()));
    let voices = kokoro.voices.clone().expect("Kokoro's voices are known");
    assert!(voices.len() > 1, "{voices:?}");
    let name = kokoro
        .default_voice
        .clone()
        .unwrap_or_else(|| voices[0].clone());
    let (made, bytes, took) = clip(
        &clips,
        &mut events,
        (
            TWO_SENTENCES,
            &kokoro.id,
            VoiceChoice::BuiltIn { name: name.clone() },
        ),
    )
    .await;
    assert_eq!((made.pieces_done, made.pieces_total), (2, 2));
    assert_eq!(made.voice_label, name);
    let pcm = check_sound(&bytes);
    eprintln!(
        "Kokoro, -t {THREADS}: started in {:.1} s with {} built-in voices; two sentences in its \
         default voice gave {:.2} s of sound at {} Hz in {:.1} s",
        started.as_secs_f64(),
        voices.len(),
        seconds(&pcm),
        pcm.rate,
        took.as_secs_f64()
    );

    let Some((chatterbox, chatterbox_mmproj)) = beside(
        &shelf,
        "chatterbox-turbo-Q8_0.gguf",
        "mmproj-chatterbox-turbo-F16.gguf",
    ) else {
        eprintln!("no Chatterbox Turbo beside TEST_VOICE_GGUF: no voice is made");
        engine.stop().await;
        return;
    };
    // A recording read aloud by Kokoro, made into a voice as the dialog makes one.
    let reading = Reading::new(store.clone(), engine.clone(), folder.clone());
    let read_for = Instant::now();
    let spoken = reading
        .speak("x1", REFERENCE_TEXT, Some(&kokoro.id), None)
        .await
        .unwrap();
    let read_in = read_for.elapsed();
    let recording = home.write("recording.wav", &spoken);
    let paths = vec![recording.to_string_lossy().into_owned()];
    let analysing = Instant::now();
    let analysis = super::voices::analyze(&paths).await;
    assert_eq!(analysis.problem, None);
    eprintln!(
        "Kokoro read the recording aloud in {:.1} s; it was analysed in {:.1} s",
        read_in.as_secs_f64(),
        analysing.elapsed().as_secs_f64()
    );
    let making = Instant::now();
    let made_voice = super::voices::create(
        &store,
        &folder,
        &folder,
        NewVoice {
            name: "Made".into(),
            language: Some("en".into()),
            transcript: None,
            paths,
            parts: analysis.picked,
            consent_version: Some(voice::reference::CONSENT_VERSION),
        },
    )
    .await
    .unwrap();
    let voice_made_in = making.elapsed();

    let chatterbox = add(chatterbox, chatterbox_mmproj).await;
    assert!(chatterbox.clones);
    let (made, bytes, took) = clip(
        &clips,
        &mut events,
        (
            "This sentence is spoken in a voice made from a recording.",
            &chatterbox.id,
            VoiceChoice::Own {
                voice_id: made_voice.id.clone(),
            },
        ),
    )
    .await;
    assert_eq!((made.pieces_done, made.pieces_total), (1, 1));
    let pcm = check_sound(&bytes);
    eprintln!(
        "Chatterbox Turbo, -t {THREADS}: the voice was made in {:.1} s from {:.1} s of speech; \
         the engine started and one sentence in it gave {:.2} s of sound at {} Hz in {:.1} s",
        voice_made_in.as_secs_f64(),
        analysis.speech_seconds,
        seconds(&pcm),
        pcm.rate,
        took.as_secs_f64()
    );
    engine.stop().await;
}
