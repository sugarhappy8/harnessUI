//! The voice engine's tests. Everything the engine asks of the app is a fake here: no server
//! is started, no card is read and no real time passes (the clock is the test's, and tokio's
//! own time is paused, so a wait ends as soon as nothing else can run).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex, Weak};
use std::time::Duration;

use async_trait::async_trait;
use runtime::llama::tts::{SpeechInfo, TtsError, TtsRequest};
use store::{VoiceFile, VoiceModelRow, VoiceSource};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::*;
use crate::voice::dto::{EngineState, ProcessorNote, VoiceEngineStatus};
use crate::voice::errors;
use crate::voice::prefs::{RunOn, VoicePrefs};

const MIB: u64 = 1024 * 1024;
const GIB: u64 = 1024 * MIB;
const MINUTE_MS: i64 = 60_000;
const KOKORO: &str = "catalog:kokoro-82m";
const QWEN: &str = "catalog:qwen3-tts-1.7b";

/// How a start the test planned goes.
enum Start {
    Fails,
    /// It does not come up until the test says so.
    Waits(Arc<Notify>),
}

/// How a request the test planned is answered.
enum Answer {
    /// The server's process ends while it speaks.
    Dies,
    /// No answer until the test says so; then the sound.
    Waits(Arc<Notify>),
    Fails(TtsError),
}

/// One started server's process.
#[derive(Default)]
struct Process {
    /// Fired by a test: the process ended by itself.
    exit: CancellationToken,
    /// The engine stopped it.
    stopped: AtomicBool,
    /// The engine let go of it, stopped or not.
    gone: AtomicBool,
}

/// Everything the engine asks of the app.
pub(crate) struct Fake {
    now_ms: AtomicI64,
    card: StdMutex<CardNow>,
    /// How often the card was read.
    card_reads: AtomicUsize,
    /// Set by a test: the next read of the card answers only when the test says so, with the
    /// card as it was when the read began.
    card_read_held: StdMutex<Option<Arc<Notify>>>,
    statuses: StdMutex<Vec<VoiceEngineStatus>>,
    /// Each start asked for: the model and whether it was on the card.
    starts: StdMutex<Vec<(String, bool)>>,
    /// How the next starts go; one that is not planned works.
    start_plan: StdMutex<VecDeque<Start>>,
    info: StdMutex<Result<SpeechInfo, TtsError>>,
    processes: StdMutex<Vec<Arc<Process>>>,
    /// How the next requests are answered; one that is not planned gets its sound.
    answers: StdMutex<VecDeque<Answer>>,
    /// The texts that reached a server, in the order they came.
    spoken: StdMutex<Vec<String>>,
    /// The time each request that reached a server was given, in the order they came.
    timeouts: StdMutex<Vec<Duration>>,
    speaking: AtomicUsize,
    most_at_once: AtomicUsize,
    /// Set by a test: the models folder, so each start finds the model's two files as the app's
    /// servers do ([`launch_files`]) and fails as they do when one is not there.
    models_dir: StdMutex<Option<std::path::PathBuf>>,
}

impl Fake {
    /// A computer with a large empty graphics card, and a model that speaks.
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            now_ms: AtomicI64::new(1_800_000_000_000),
            card: StdMutex::new(CardNow {
                free_bytes: Some(24 * GIB),
                chat_on_card: false,
                studio_working: false,
            }),
            card_reads: AtomicUsize::new(0),
            card_read_held: StdMutex::new(None),
            statuses: StdMutex::new(Vec::new()),
            starts: StdMutex::new(Vec::new()),
            start_plan: StdMutex::new(VecDeque::new()),
            info: StdMutex::new(Ok(SpeechInfo {
                speaks: true,
                voices: vec!["af_heart".into(), "am_adam".into()],
            })),
            processes: StdMutex::new(Vec::new()),
            answers: StdMutex::new(VecDeque::new()),
            spoken: StdMutex::new(Vec::new()),
            timeouts: StdMutex::new(Vec::new()),
            speaking: AtomicUsize::new(0),
            most_at_once: AtomicUsize::new(0),
            models_dir: StdMutex::new(None),
        })
    }

    /// Each start from now finds the model's two files with `models_dir` as the models folder,
    /// as the app's servers do, and fails as they do when one is not there.
    pub(crate) fn find_files_in(&self, models_dir: &std::path::Path) {
        *self.models_dir.lock().unwrap() = Some(models_dir.to_path_buf());
    }

    pub(crate) fn engine(self: &Arc<Self>) -> Arc<VoiceEngine> {
        VoiceEngine::new(EngineDeps {
            servers: self.clone(),
            card: self.clone(),
            clock: self.clone(),
            sink: self.clone(),
        })
    }

    fn set_card(&self, card: CardNow) {
        *self.card.lock().unwrap() = card;
    }

    /// The next read of the card answers only once `go` is told.
    fn hold_next_card_read(&self, go: &Arc<Notify>) {
        *self.card_read_held.lock().unwrap() = Some(go.clone());
    }

    pub(crate) fn set_info(&self, info: Result<SpeechInfo, TtsError>) {
        *self.info.lock().unwrap() = info;
    }

    fn plan_start(&self, start: Start) {
        self.start_plan.lock().unwrap().push_back(start);
    }

    fn plan_answer(&self, answer: Answer) {
        self.answers.lock().unwrap().push_back(answer);
    }

    /// The clock moves on by `ms`.
    pub(crate) fn pass(&self, ms: i64) {
        self.now_ms.fetch_add(ms, Ordering::SeqCst);
    }

    fn starts(&self) -> Vec<(String, bool)> {
        self.starts.lock().unwrap().clone()
    }

    fn spoken(&self) -> Vec<String> {
        self.spoken.lock().unwrap().clone()
    }

    fn process(&self, n: usize) -> Arc<Process> {
        self.processes.lock().unwrap()[n].clone()
    }

    fn statuses(&self) -> Vec<VoiceEngineStatus> {
        self.statuses.lock().unwrap().clone()
    }

    /// Each status that was sent, in short: its state, the processor and the note.
    fn sent(&self) -> Vec<(EngineState, bool, Option<ProcessorNote>)> {
        self.statuses()
            .iter()
            .map(|s| (s.state, s.on_processor, s.note))
            .collect()
    }
}

/// One request being answered, counted while it is.
struct Speaking<'a>(&'a Fake);

impl<'a> Speaking<'a> {
    fn begin(fake: &'a Fake) -> Self {
        let now = fake.speaking.fetch_add(1, Ordering::SeqCst) + 1;
        fake.most_at_once.fetch_max(now, Ordering::SeqCst);
        Self(fake)
    }
}

impl Drop for Speaking<'_> {
    fn drop(&mut self) {
        self.0.speaking.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The fake engine's answer to `text`: a WAV file (a clip reads it), a tenth of a second of the
/// text's bytes over and over, so each text has its own.
fn sound(text: &str) -> Vec<u8> {
    voice::wav::write(&voice::wav::Pcm {
        rate: 24_000,
        samples: text.bytes().map(i16::from).cycle().take(2_400).collect(),
    })
}

#[async_trait]
impl Servers for Fake {
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>> {
        self.starts
            .lock()
            .unwrap()
            .push((launch.model_id.clone(), launch.on_card));
        let models_dir = self.models_dir.lock().unwrap().clone();
        if let Some(models_dir) = models_dir {
            launch_files(&models_dir, launch)?;
        }
        let planned = self.start_plan.lock().unwrap().pop_front();
        match planned {
            Some(Start::Fails) => {
                return Err(errors::engine_not_started("the fake engine did not start"));
            }
            Some(Start::Waits(go)) => go.notified().await,
            None => {}
        }
        let process = Arc::new(Process::default());
        let n = {
            let mut all = self.processes.lock().unwrap();
            all.push(process.clone());
            all.len() - 1
        };
        Ok(Box::new(FakeServer { n, process }))
    }

    async fn speech_info(&self, _base_url: &str, _api_key: &str) -> Result<SpeechInfo, TtsError> {
        self.info.lock().unwrap().clone()
    }

    async fn speak(
        &self,
        base_url: &str,
        _api_key: &str,
        request: &TtsRequest,
        timeout: Duration,
    ) -> Result<Vec<u8>, TtsError> {
        let n: usize = base_url
            .strip_prefix("http://fake/")
            .expect("a fake server's address")
            .parse()
            .unwrap();
        let process = self.process(n);
        if process.gone.load(Ordering::SeqCst) || process.exit.is_cancelled() {
            return Err(TtsError::Io("connection refused".into()));
        }
        self.spoken.lock().unwrap().push(request.input.clone());
        self.timeouts.lock().unwrap().push(timeout);
        let _speaking = Speaking::begin(self);
        let planned = self.answers.lock().unwrap().pop_front();
        match planned {
            Some(Answer::Dies) => {
                process.exit.cancel();
                Err(TtsError::Io("connection reset".into()))
            }
            Some(Answer::Waits(go)) => {
                go.notified().await;
                Ok(sound(&request.input))
            }
            Some(Answer::Fails(error)) => Err(error),
            None => Ok(sound(&request.input)),
        }
    }
}

struct FakeServer {
    n: usize,
    process: Arc<Process>,
}

#[async_trait]
impl Server for FakeServer {
    fn base_url(&self) -> String {
        format!("http://fake/{}", self.n)
    }

    fn api_key(&self) -> String {
        format!("key-{}", self.n)
    }

    async fn wait_exit(&mut self) {
        self.process.exit.cancelled().await;
    }

    fn last_lines(&self) -> String {
        format!("fake engine {}: its last line", self.n)
    }

    async fn stop(self: Box<Self>) {
        self.process.stopped.store(true, Ordering::SeqCst);
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.process.gone.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl Card for Fake {
    async fn now(&self) -> CardNow {
        self.card_reads.fetch_add(1, Ordering::SeqCst);
        let seen = *self.card.lock().unwrap();
        let held = self.card_read_held.lock().unwrap().take();
        if let Some(go) = held {
            go.notified().await;
        }
        seen
    }
}

impl Clock for Fake {
    fn now_ms(&self) -> i64 {
        self.now_ms.load(Ordering::SeqCst)
    }
}

impl StatusSink for Fake {
    fn status(&self, status: &VoiceEngineStatus) {
        self.statuses.lock().unwrap().push(status.clone());
    }
}

/// An installed voice model whose two files take `files_bytes` together.
fn model(id: &str, files_bytes: u64) -> VoiceModelRow {
    let file = |name: &str, size: u64| VoiceFile {
        path: format!("ggml-org/voices/{name}"),
        size,
        sha256: "0".repeat(64),
        local: false,
    };
    VoiceModelRow {
        id: id.to_owned(),
        catalog_id: None,
        name: "A voice model".to_owned(),
        family: "kokoro".to_owned(),
        clones: false,
        tried: true,
        voices: None,
        default_voice: None,
        languages: Vec::new(),
        size_bytes: files_bytes,
        source: VoiceSource::Catalog,
        repo: None,
        revision: None,
        backbone: file("backbone.gguf", files_bytes / 4),
        mmproj: file("mmproj.gguf", files_bytes - files_bytes / 4),
        licence_json: None,
        added_at: "2026-11-30T09:15:02.123Z".to_owned(),
    }
}

pub(crate) fn kokoro() -> VoiceModelRow {
    model(KOKORO, 270 * MIB)
}

fn say(text: &str) -> TtsRequest {
    TtsRequest {
        input: text.to_owned(),
        ..TtsRequest::default()
    }
}

fn token() -> CancellationToken {
    CancellationToken::new()
}

/// Lets everything that can run now run (tokio's time is paused: this takes no real time).
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

/// Lets a running engine's check against its last use happen once.
pub(crate) async fn next_check() {
    tokio::time::sleep(IDLE_CHECK_EVERY).await;
    settle().await;
}

fn keep_loaded(minutes: u32) -> VoicePrefs {
    VoicePrefs {
        keep_loaded_minutes: minutes,
        ..VoicePrefs::default()
    }
}

fn full_card() -> CardNow {
    CardNow {
        free_bytes: Some(100 * MIB),
        chat_on_card: true,
        studio_working: false,
    }
}

// ---- placement and threads --------------------------------------------------------------------

#[test]
fn the_card_must_hold_three_times_the_two_files_and_512_mib() {
    assert_eq!(CARD_FILES_FACTOR, 3);
    assert_eq!(card_need(1000 * MIB), (3000 + 512) * MIB);
    assert_eq!(card_need(0), 512 * MIB);
    assert_eq!(card_need(u64::MAX), u64::MAX, "no overflow");
    // What the real engine was seen to use, after a few requests on the processor, is
    // within what the rule sets aside: Qwen3-TTS (1.48 GB of files) up to 4.8 GB, and
    // Chatterbox Turbo (1.04 GB of files) 2.3 GB.
    assert!(card_need(1_480_000_000) >= 4_800_000_000);
    assert!(card_need(1_040_000_000) >= 2_300_000_000);
    // The first rule, the files plus a quarter, set aside far less than was used.
    let first_rule = |files: u64| files + files / 4 + 512 * MIB;
    assert!(first_rule(1_480_000_000) < 4_300_000_000);
}

#[test]
fn a_model_goes_on_the_card_exactly_when_it_fits_there() {
    let files = 1000 * MIB;
    let card = |free: Option<u64>, chat_on_card: bool, studio_working: bool| CardNow {
        free_bytes: free,
        chat_on_card,
        studio_working,
    };
    let need = card_need(files);
    // It fits, to the byte.
    assert_eq!(
        place(&card(Some(need), true, false), files, RunOn::Auto),
        Placement::Card
    );
    // One byte short beside the chat model: the processor, and the line says why.
    assert_eq!(
        place(&card(Some(need - 1), true, false), files, RunOn::Auto),
        Placement::Processor(Some(ProcessorNote::ChatFillsCard))
    );
    // Too big for a card with no chat model on it: no line would be true.
    assert_eq!(
        place(&card(Some(need - 1), false, false), files, RunOn::Auto),
        Placement::Processor(None)
    );
    // No card: the processor, with nothing to explain.
    assert_eq!(
        place(&card(None, false, false), files, RunOn::Auto),
        Placement::Processor(None)
    );
    // The person chose the processor: nothing to explain either, whatever the card holds.
    for studio in [false, true] {
        assert_eq!(
            place(&card(Some(need), true, studio), files, RunOn::Processor),
            Placement::Processor(None)
        );
    }
    // Studio works: the processor, however much is free.
    assert_eq!(
        place(&card(Some(24 * GIB), false, true), files, RunOn::Auto),
        Placement::Processor(Some(ProcessorNote::StudioWorking))
    );
    assert_eq!(
        place(&card(None, false, true), files, RunOn::Auto),
        Placement::Processor(None),
        "with no card there is nothing Studio keeps Voice from"
    );
}

#[test]
fn the_server_gets_half_the_cores_from_one_to_four_threads() {
    for (cores, threads) in [(1, 1), (2, 1), (4, 2), (8, 4), (16, 4), (64, 4)] {
        assert_eq!(voice_threads(cores), threads, "{cores} cores");
    }
    assert_eq!(voice_threads(0), 1, "a count that could not be read");
    assert_eq!(MAX_VOICE_THREADS, 4);
}

#[test]
fn the_cores_are_half_the_threads_on_an_x86_processor() {
    assert_eq!(physical_cores(8, true), 4);
    assert_eq!(physical_cores(8, false), 8);
    assert_eq!(physical_cores(1, true), 1);
    assert_eq!(physical_cores(0, false), 1);
}

#[test]
fn a_model_files_path_never_shows_in_the_engines_lines() {
    let lines = "load_model: loading model '/home/mira/models/ggml-org/Kokoro/Kokoro-82M-F32.gguf'\n\
                 load_model: loaded multimodal model, 'C:\\Users\\mira\\voices\\mmproj-Kokoro-82M-F16.gguf'\n\
                 error: out of memory";
    let shown = without_paths(
        lines,
        &[
            std::path::Path::new("/home/mira/models/ggml-org/Kokoro/Kokoro-82M-F32.gguf"),
            std::path::Path::new("C:\\Users\\mira\\voices\\mmproj-Kokoro-82M-F16.gguf"),
        ],
    );
    assert!(!shown.contains("mira"), "{shown}");
    assert!(shown.contains("Kokoro-82M-F32.gguf"), "{shown}");
    assert!(shown.contains("mmproj-Kokoro-82M-F16.gguf"), "{shown}");
    assert!(shown.contains("error: out of memory"), "{shown}");
}

// ---- starting: where it goes ------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_model_that_fits_starts_on_the_card() {
    let fake = Fake::new();
    let engine = fake.engine();
    assert_eq!(engine.status(), VoiceEngineStatus::default());

    let running = engine.ensure(&kokoro()).await.unwrap();
    assert!(!running.on_processor);
    assert_eq!(running.base_url, "http://fake/0");
    assert_eq!(running.api_key, "key-0");
    assert_eq!(running.info.voices, ["af_heart", "am_adam"]);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), true)]);
    assert_eq!(
        engine.status(),
        VoiceEngineStatus {
            state: EngineState::Ready,
            model_id: Some(KOKORO.into()),
            on_processor: false,
            note: None,
            error: None,
            behind_clip: false,
        }
    );
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Ready, false, None)
        ]
    );
    assert_eq!(fake.statuses()[0].model_id.as_deref(), Some(KOKORO));
}

#[tokio::test(start_paused = true)]
async fn a_model_that_does_not_fit_beside_the_chat_model_runs_on_the_processor_and_says_why() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_card(full_card());
    let running = engine.ensure(&kokoro()).await.unwrap();
    assert!(running.on_processor);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    let note = Some(ProcessorNote::ChatFillsCard);
    // Starting while the card is read, then where it starts and why.
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Starting, true, note),
            (EngineState::Ready, true, note)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn with_no_card_it_runs_on_the_processor_and_says_nothing() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_card(CardNow {
        free_bytes: None,
        chat_on_card: false,
        studio_working: false,
    });
    assert!(engine.ensure(&kokoro()).await.unwrap().on_processor);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    assert_eq!(fake.sent().last(), Some(&(EngineState::Ready, true, None)));
}

#[tokio::test(start_paused = true)]
async fn processor_only_in_settings_keeps_it_off_the_card() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.set_prefs(&VoicePrefs {
        run_on: RunOn::Processor,
        ..VoicePrefs::default()
    });
    assert!(engine.ensure(&kokoro()).await.unwrap().on_processor);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    assert_eq!(fake.sent().last(), Some(&(EngineState::Ready, true, None)));
}

#[tokio::test(start_paused = true)]
async fn while_studio_works_it_runs_on_the_processor() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_card(CardNow {
        free_bytes: Some(24 * GIB),
        chat_on_card: false,
        studio_working: true,
    });
    assert!(engine.ensure(&kokoro()).await.unwrap().on_processor);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    assert_eq!(
        fake.sent().last(),
        Some(&(EngineState::Ready, true, Some(ProcessorNote::StudioWorking)))
    );
}

#[tokio::test(start_paused = true)]
async fn choosing_the_processor_moves_a_running_engine_at_its_next_use() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.ensure(&kokoro()).await.unwrap();
    engine.set_prefs(&VoicePrefs {
        run_on: RunOn::Processor,
        ..VoicePrefs::default()
    });
    // Nothing moves until it is used.
    assert!(!fake.process(0).stopped.load(Ordering::SeqCst));
    assert!(engine.ensure(&kokoro()).await.unwrap().on_processor);
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));
    // Back to Automatic: placed afresh at the next use, on the card again.
    engine.set_prefs(&VoicePrefs::default());
    assert!(!engine.ensure(&kokoro()).await.unwrap().on_processor);
    assert_eq!(
        fake.starts(),
        [
            (KOKORO.to_owned(), true),
            (KOKORO.to_owned(), false),
            (KOKORO.to_owned(), true)
        ]
    );
}

// ---- starting: when it fails ------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_failed_start_on_the_card_is_tried_once_more_on_the_processor() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.plan_start(Start::Fails);
    let running = engine.ensure(&kokoro()).await.unwrap();
    assert!(running.on_processor);
    assert_eq!(
        fake.starts(),
        [(KOKORO.to_owned(), true), (KOKORO.to_owned(), false)]
    );
    let note = Some(ProcessorNote::CardFailed);
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Starting, true, note),
            (EngineState::Ready, true, note)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn a_start_that_fails_on_the_processor_too_fails_with_the_engines_own_lines() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.plan_start(Start::Fails);
    fake.plan_start(Start::Fails);
    let err = engine.ensure(&kokoro()).await.unwrap_err();
    assert_eq!(err.code, "voice_engine_failed");
    assert_eq!(err.message, "The voice engine could not start.");
    assert_eq!(err.details, "the fake engine did not start");
    assert_eq!(fake.starts().len(), 2, "one retry, no more");
    let status = engine.status();
    assert_eq!(status.state, EngineState::Failed);
    assert_eq!(status.model_id.as_deref(), Some(KOKORO));
    assert_eq!(
        status.error.as_ref().map(|e| e.message.as_str()),
        Some("The voice engine could not start.")
    );
    assert_eq!(fake.statuses().last(), Some(&status));

    // The next use tries again, placed afresh.
    assert!(!engine.ensure(&kokoro()).await.unwrap().on_processor);
    assert_eq!(engine.status().state, EngineState::Ready);
    assert!(engine.status().error.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_failed_start_on_the_processor_is_not_tried_again() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_card(full_card());
    fake.plan_start(Start::Fails);
    let err = engine.ensure(&kokoro()).await.unwrap_err();
    assert_eq!(err.code, "voice_engine_failed");
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    assert_eq!(engine.status().state, EngineState::Failed);
}

#[tokio::test(start_paused = true)]
async fn a_model_whose_speech_part_did_not_load_is_stopped_and_refused() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_info(Ok(SpeechInfo {
        speaks: false,
        voices: Vec::new(),
    }));
    let err = engine.ensure(&kokoro()).await.unwrap_err();
    assert_eq!(err.code, "voice_engine_failed");
    assert_eq!(
        err.message,
        "This model's speech part did not load, so it cannot speak."
    );
    assert!(
        fake.process(0).stopped.load(Ordering::SeqCst),
        "the server that cannot speak is stopped"
    );
    assert_eq!(
        fake.starts(),
        [(KOKORO.to_owned(), true)],
        "the processor would load the same files"
    );
    let status = engine.status();
    assert_eq!(status.state, EngineState::Failed);
    assert_eq!(
        status.error.map(|e| e.message),
        Some("This model's speech part did not load, so it cannot speak.".to_owned())
    );
}

#[tokio::test(start_paused = true)]
async fn a_server_that_cannot_be_asked_whether_it_speaks_is_stopped_and_refused() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_info(Err(TtsError::Io("the request timed out".into())));
    let err = engine.ensure(&kokoro()).await.unwrap_err();
    assert_eq!(err.code, "voice_engine_failed");
    assert_eq!(err.message, "The voice engine could not start.");
    assert!(
        err.details.contains("the request timed out"),
        "{}",
        err.details
    );
    assert!(err.details.contains("its last line"), "{}", err.details);
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));
    assert_eq!(engine.status().state, EngineState::Failed);
}

#[tokio::test(start_paused = true)]
async fn a_start_that_is_given_up_leaves_nothing_behind() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.plan_start(Start::Waits(Arc::new(Notify::new())));
    let m = kokoro();
    // The caller drops its wait while the model loads.
    let given_up = tokio::time::timeout(Duration::from_secs(30), engine.ensure(&m)).await;
    assert!(given_up.is_err());
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Stopped, false, None)
        ]
    );
    engine.ensure(&m).await.unwrap();
    assert_eq!(fake.starts().len(), 2);
    assert_eq!(engine.status().state, EngineState::Ready);
}

// ---- reuse and another model ------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn the_same_model_is_reused_and_another_model_takes_its_place() {
    let fake = Fake::new();
    let engine = fake.engine();
    let first = engine.ensure(&kokoro()).await.unwrap();
    let again = engine.ensure(&kokoro()).await.unwrap();
    assert_eq!(first.base_url, again.base_url);
    assert_eq!(fake.starts().len(), 1);

    let other = engine.ensure(&model(QWEN, 1500 * MIB)).await.unwrap();
    assert_eq!(other.base_url, "http://fake/1");
    assert!(
        fake.process(0).stopped.load(Ordering::SeqCst),
        "the first model's server is stopped"
    );
    assert!(!fake.process(1).stopped.load(Ordering::SeqCst));
    assert_eq!(
        fake.starts(),
        [(KOKORO.to_owned(), true), (QWEN.to_owned(), true)]
    );
    assert_eq!(engine.status().model_id.as_deref(), Some(QWEN));
    assert_eq!(engine.status().state, EngineState::Ready);
}

// ---- the idle stop ----------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn it_stops_five_minutes_after_its_last_use() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.ensure(&kokoro()).await.unwrap();

    fake.pass(5 * MINUTE_MS - 1);
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Ready);
    assert!(!fake.process(0).stopped.load(Ordering::SeqCst));

    fake.pass(1);
    next_check().await;
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));
    assert_eq!(
        fake.sent().last(),
        Some(&(EngineState::Stopped, false, None))
    );

    // It starts again at its next use.
    engine.ensure(&kokoro()).await.unwrap();
    assert_eq!(fake.starts().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn zero_minutes_keeps_it_loaded() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.set_prefs(&keep_loaded(0));
    engine.ensure(&kokoro()).await.unwrap();
    fake.pass(24 * 60 * MINUTE_MS);
    next_check().await;
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Ready);
    assert!(!fake.process(0).stopped.load(Ordering::SeqCst));
}

#[tokio::test(start_paused = true)]
async fn a_new_time_in_settings_counts_at_once() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.ensure(&kokoro()).await.unwrap();
    fake.pass(2 * MINUTE_MS);
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Ready);
    // One minute now: the two that passed are already more.
    engine.set_prefs(&keep_loaded(1));
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Stopped);

    // And the other way: a longer time keeps a running engine.
    engine.ensure(&kokoro()).await.unwrap();
    engine.set_prefs(&keep_loaded(60));
    fake.pass(59 * MINUTE_MS);
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Ready);
}

#[tokio::test(start_paused = true)]
async fn a_use_starts_the_wait_again_and_a_request_that_runs_is_never_cut_off() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    engine.ensure(&m).await.unwrap();

    fake.pass(4 * MINUTE_MS);
    engine.speak(&m, say("one"), token()).await.unwrap();
    fake.pass(4 * MINUTE_MS);
    next_check().await;
    assert_eq!(
        engine.status().state,
        EngineState::Ready,
        "four minutes since it last spoke"
    );

    // A request that takes longer than the time it may stay loaded.
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let long = {
        let (engine, m) = (engine.clone(), m.clone());
        tokio::spawn(async move { engine.speak(&m, say("two"), token()).await })
    };
    settle().await;
    fake.pass(30 * MINUTE_MS);
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Ready);
    go.notify_one();
    long.await.unwrap().unwrap();

    // The wait counts from the end of that request.
    fake.pass(5 * MINUTE_MS - 1);
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Ready);
    fake.pass(1);
    next_check().await;
    assert_eq!(engine.status().state, EngineState::Stopped);
    assert_eq!(fake.starts().len(), 1);
}

// ---- giving way to the chat model and to Studio ------------------------------------------------

#[tokio::test(start_paused = true)]
async fn giving_way_stops_it_on_the_card_and_leaves_it_on_the_processor() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.ensure(&kokoro()).await.unwrap();
    engine.stop_if_on_card().await;
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));
    assert_eq!(engine.status(), VoiceEngineStatus::default());

    // Placed afresh at its next use: the chat model fills the card now.
    fake.set_card(full_card());
    assert!(engine.ensure(&kokoro()).await.unwrap().on_processor);
    let before = fake.statuses().len();
    engine.stop_if_on_card().await;
    assert!(
        !fake.process(1).stopped.load(Ordering::SeqCst),
        "on the processor it takes nothing from the card"
    );
    assert_eq!(engine.status().state, EngineState::Ready);
    assert_eq!(fake.statuses().len(), before);

    // With nothing running there is nothing to do.
    engine.stop().await;
    engine.stop_if_on_card().await;
    assert_eq!(engine.status(), VoiceEngineStatus::default());
}

#[tokio::test(start_paused = true)]
async fn giving_way_ends_the_request_that_runs_and_the_next_one_is_placed_afresh() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    fake.plan_answer(Answer::Waits(Arc::new(Notify::new())));
    let speak = |text: &'static str| {
        let (engine, m) = (engine.clone(), m.clone());
        tokio::spawn(async move { engine.speak(&m, say(text), token()).await })
    };
    let running = speak("one");
    settle().await;
    let waiting = speak("two");
    settle().await;

    // A chat model starts loading: the hook returns once the server is stopped.
    fake.set_card(full_card());
    engine.stop_if_on_card().await;
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));

    let err = running.await.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(err.details, errors::why::GAVE_WAY);
    assert_eq!(waiting.await.unwrap().unwrap(), sound("two"));
    assert_eq!(
        fake.starts(),
        [(KOKORO.to_owned(), true), (KOKORO.to_owned(), false)]
    );
    assert_eq!(
        fake.sent().last(),
        Some(&(EngineState::Ready, true, Some(ProcessorNote::ChatFillsCard)))
    );
}

#[tokio::test(start_paused = true)]
async fn giving_way_ends_a_start_on_the_card_without_waiting_for_it() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.plan_start(Start::Waits(Arc::new(Notify::new())));
    let starting = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.ensure(&kokoro()).await })
    };
    settle().await;
    assert_eq!(engine.status().state, EngineState::Starting);

    engine.stop_if_on_card().await;
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    let err = starting.await.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(err.details, errors::why::GAVE_WAY);
}

/// The engine reads the card before anything of its start is in its state, so a chat load
/// that comes during the read finds nothing to stop. The reading is then of a card the chat
/// model is about to take: it is made again, never used.
#[tokio::test(start_paused = true)]
async fn a_chat_load_that_comes_while_the_card_is_read_makes_the_engine_read_it_again() {
    let fake = Fake::new();
    let engine = fake.engine();
    let go = Arc::new(Notify::new());
    fake.hold_next_card_read(&go);
    let starting = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.ensure(&kokoro()).await })
    };
    settle().await;
    assert_eq!(fake.card_reads.load(Ordering::SeqCst), 1);
    assert_eq!(engine.status().state, EngineState::Starting);

    // A chat model's load passes: the engine has nothing on the card yet.
    engine.stop_if_on_card().await;
    assert_eq!(
        engine.status().state,
        EngineState::Starting,
        "nothing of it was on the card, so the start goes on"
    );
    fake.set_card(full_card());
    // The read that began before answers now, with the empty card it saw.
    go.notify_one();

    let running = starting.await.unwrap().unwrap();
    assert!(running.on_processor, "placed by the second reading");
    assert_eq!(fake.card_reads.load(Ordering::SeqCst), 2);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    let note = Some(ProcessorNote::ChatFillsCard);
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Starting, true, note),
            (EngineState::Ready, true, note)
        ]
    );
}

/// The same for a Studio job that takes the card while it is read.
#[tokio::test(start_paused = true)]
async fn a_studio_job_that_comes_while_the_card_is_read_makes_the_engine_read_it_again() {
    let fake = Fake::new();
    let engine = fake.engine();
    let go = Arc::new(Notify::new());
    fake.hold_next_card_read(&go);
    let starting = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.ensure(&kokoro()).await })
    };
    settle().await;

    engine.stop_if_on_card().await;
    fake.set_card(CardNow {
        free_bytes: Some(24 * GIB),
        chat_on_card: false,
        studio_working: true,
    });
    go.notify_one();

    assert!(starting.await.unwrap().unwrap().on_processor);
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), false)]);
    assert_eq!(
        fake.sent().last(),
        Some(&(EngineState::Ready, true, Some(ProcessorNote::StudioWorking)))
    );

    // A reading nobody disturbed is used as it is: one read for one start.
    let reads = fake.card_reads.load(Ordering::SeqCst);
    engine.stop().await;
    engine.ensure(&kokoro()).await.unwrap();
    assert_eq!(fake.card_reads.load(Ordering::SeqCst), reads + 1);
}

/// Before a start reads the card it waits for a chat model's load that passed Studio's gate
/// to take the card (`AppCard`), which can last as long as that load. The status says
/// Starting all that time, so the webview shows the engine on its way, never stopped.
#[tokio::test(start_paused = true)]
async fn the_status_is_starting_while_a_chat_load_holds_the_card() {
    let fake = Fake::new();
    let engine = fake.engine();
    let go = Arc::new(Notify::new());
    fake.hold_next_card_read(&go);
    let starting = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.ensure(&kokoro()).await })
    };
    settle().await;
    assert_eq!(
        fake.card_reads.load(Ordering::SeqCst),
        1,
        "the card is read"
    );
    let status = engine.status();
    assert_eq!(status.state, EngineState::Starting);
    assert_eq!(status.model_id.as_deref(), Some(KOKORO));
    assert_eq!(fake.sent(), [(EngineState::Starting, false, None)]);

    go.notify_one();
    let running = starting.await.unwrap().unwrap();
    assert!(!running.on_processor);
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Ready, false, None)
        ],
        "the same Starting is not sent twice"
    );
}

/// Stop pressed while a start waits for the card ends the wait at once: the request ends as
/// a stop ends it, nothing is started, and the status says stopped. The next use starts the
/// engine again.
#[tokio::test(start_paused = true)]
async fn stop_while_the_card_is_awaited_ends_the_request_at_once() {
    let fake = Fake::new();
    let engine = fake.engine();
    // The chat model's load never ends while the test watches.
    let never = Arc::new(Notify::new());
    fake.hold_next_card_read(&never);
    let m = kokoro();
    let speaking = {
        let (engine, m) = (engine.clone(), m.clone());
        tokio::spawn(async move { engine.speak(&m, say("one"), token()).await })
    };
    settle().await;
    assert_eq!(engine.status().state, EngineState::Starting);

    engine.stop().await;
    let ended = tokio::time::timeout(Duration::from_secs(1), speaking)
        .await
        .expect("the wait for the card ended with the stop");
    let err = ended.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(err.message, "Speaking was stopped.");
    assert_eq!(err.details, errors::why::ENGINE_STOPPED);
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    assert!(fake.starts().is_empty(), "nothing was started");
    assert_eq!(fake.spoken(), Vec::<String>::new());
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Stopped, false, None)
        ]
    );

    engine.speak(&m, say("two"), token()).await.unwrap();
    assert_eq!(fake.starts(), [(KOKORO.to_owned(), true)]);
}

/// A request given up by its caller while its start waits for the card leaves the status as
/// it was before: stopped, never Starting with nothing on its way.
#[tokio::test(start_paused = true)]
async fn a_request_given_up_while_the_card_is_awaited_leaves_the_status_stopped() {
    let fake = Fake::new();
    let engine = fake.engine();
    let never = Arc::new(Notify::new());
    fake.hold_next_card_read(&never);
    let cancel = token();
    let speaking = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.speak(&kokoro(), say("one"), cancel).await })
    };
    settle().await;
    assert_eq!(engine.status().state, EngineState::Starting);
    cancel.cancel();
    let err = speaking.await.unwrap().unwrap_err();
    assert_eq!(err.details, errors::why::BY_REQUEST);
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    assert!(fake.starts().is_empty());
}

// ---- stop -------------------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn stop_ends_the_request_that_runs_and_those_that_wait_and_is_safe_to_repeat() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    fake.plan_answer(Answer::Waits(Arc::new(Notify::new())));
    let speak = |text: &'static str| {
        let (engine, m) = (engine.clone(), m.clone());
        tokio::spawn(async move { engine.speak(&m, say(text), token()).await })
    };
    let running = speak("one");
    settle().await;
    let waiting = speak("two");
    settle().await;

    engine.stop().await;
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    for task in [running, waiting] {
        let err = task.await.unwrap().unwrap_err();
        assert_eq!(err.code, "voice_cancelled");
        assert_eq!(err.details, errors::why::ENGINE_STOPPED);
    }
    assert_eq!(
        fake.spoken(),
        ["one"],
        "the one that waited reached no server"
    );
    assert_eq!(fake.starts().len(), 1);

    // Again, and again: nothing to stop, and nothing is said about it.
    let before = fake.statuses().len();
    engine.stop().await;
    engine.stop().await;
    assert_eq!(fake.statuses().len(), before);

    // A request made after the stop starts the engine again.
    engine.speak(&m, say("three"), token()).await.unwrap();
    assert_eq!(fake.starts().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn stop_ends_a_start() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.plan_start(Start::Waits(Arc::new(Notify::new())));
    let starting = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.ensure(&kokoro()).await })
    };
    settle().await;
    assert_eq!(engine.status().state, EngineState::Starting);
    engine.stop().await;
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    let err = starting.await.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Stopped, false, None)
        ]
    );
}

/// While an update is installed (it holds the engine's starts, then stops it), a use starts
/// nothing: no server starts from the folder the installer replaces, and the request ends as
/// a stop ends the ones that wait. Once the hold is let go (the install failed or was given
/// up), the next use starts the engine.
#[tokio::test(start_paused = true)]
async fn while_an_update_is_installed_a_use_starts_nothing_until_the_hold_is_let_go() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    engine.ensure(&m).await.unwrap();

    let held = engine.hold_starts();
    engine.stop().await;
    assert!(fake.process(0).stopped.load(Ordering::SeqCst));
    let err = engine.speak(&m, say("one"), token()).await.unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(err.message, "Speaking was stopped.");
    assert_eq!(err.details, errors::why::ENGINE_STOPPED);
    assert_eq!(engine.ensure(&m).await.unwrap_err().code, "voice_cancelled");
    assert_eq!(fake.starts().len(), 1, "nothing started while held");
    assert!(fake.spoken().is_empty());
    assert_eq!(engine.status(), VoiceEngineStatus::default());

    drop(held);
    engine.speak(&m, say("two"), token()).await.unwrap();
    assert_eq!(fake.starts().len(), 2, "a use starts it again");
    assert_eq!(fake.spoken(), ["two"]);
}

/// A start that is reading the card when an update holds the engine's starts claims nothing
/// once the reading answers, even before the update's stop comes.
#[tokio::test(start_paused = true)]
async fn a_start_reading_the_card_when_starts_are_held_starts_nothing() {
    let fake = Fake::new();
    let engine = fake.engine();
    let go = Arc::new(Notify::new());
    fake.hold_next_card_read(&go);
    let starting = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.ensure(&kokoro()).await })
    };
    settle().await;
    let held = engine.hold_starts();
    go.notify_one();
    let err = starting.await.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert!(fake.starts().is_empty());
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    drop(held);
}

#[tokio::test(start_paused = true)]
async fn stop_clears_a_failure() {
    let fake = Fake::new();
    let engine = fake.engine();
    fake.set_card(full_card());
    fake.plan_start(Start::Fails);
    engine.ensure(&kokoro()).await.unwrap_err();
    assert_eq!(engine.status().state, EngineState::Failed);
    engine.stop().await;
    assert_eq!(engine.status(), VoiceEngineStatus::default());
}

// ---- one request at a time --------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn requests_are_spoken_one_at_a_time_in_the_order_they_came() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let mut tasks = Vec::new();
    for text in ["one", "two", "three"] {
        let (engine, m) = (engine.clone(), m.clone());
        tasks.push(tokio::spawn(async move {
            engine.speak(&m, say(text), token()).await
        }));
        settle().await;
    }
    assert_eq!(fake.spoken(), ["one"], "the others wait their turn");
    go.notify_one();
    let mut sounds = Vec::new();
    for task in tasks {
        sounds.push(task.await.unwrap().unwrap());
    }
    assert_eq!(sounds, [sound("one"), sound("two"), sound("three")]);
    assert_eq!(fake.spoken(), ["one", "two", "three"]);
    assert_eq!(fake.most_at_once.load(Ordering::SeqCst), 1);
    assert_eq!(fake.starts().len(), 1, "one engine for all of them");
}

/// A cloning model on a busy processor was 20 to 50 times slower than real time, so a request
/// gets ten minutes plus a minute for each second its text may take to say: the longest a
/// piece may last is its characters / 12, times 2.5, plus 5 seconds.
#[tokio::test(start_paused = true)]
async fn a_longer_piece_gets_longer_to_be_spoken() {
    assert_eq!(longest_seconds(0), 5.0);
    assert_eq!(longest_seconds(12), 7.5);
    assert_eq!(longest_seconds(300), 67.5);
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    engine.speak(&m, say(""), token()).await.unwrap();
    engine
        .speak(&m, say(&"a".repeat(12)), token())
        .await
        .unwrap();
    engine
        .speak(&m, say(&"a".repeat(300)), token())
        .await
        .unwrap();
    // Characters, not bytes: 12 letters of two bytes each are 12 characters.
    engine
        .speak(&m, say(&"é".repeat(12)), token())
        .await
        .unwrap();
    assert_eq!(
        *fake.timeouts.lock().unwrap(),
        [
            Duration::from_secs(600 + 5 * 60),
            Duration::from_secs(600 + 450),
            Duration::from_secs(600 + 4050),
            Duration::from_secs(600 + 450),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn the_callers_cancel_ends_only_its_own_request() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    fake.plan_answer(Answer::Waits(Arc::new(Notify::new())));
    let (first, second) = (token(), token());
    let speak = |text: &'static str, cancel: CancellationToken| {
        let (engine, m) = (engine.clone(), m.clone());
        tokio::spawn(async move { engine.speak(&m, say(text), cancel).await })
    };
    let running = speak("one", first.clone());
    settle().await;
    let waiting = speak("two", second.clone());
    let third = speak("three", token());
    settle().await;

    // The one that waits its turn is cancelled: it never reaches the server.
    second.cancel();
    let err = waiting.await.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(err.details, errors::why::BY_REQUEST);

    // The one that runs is cancelled: the engine stays, and the next one is spoken.
    first.cancel();
    let err = running.await.unwrap().unwrap_err();
    assert_eq!(err.code, "voice_cancelled");
    assert_eq!(third.await.unwrap().unwrap(), sound("three"));
    assert_eq!(fake.spoken(), ["one", "three"]);
    assert!(!fake.process(0).stopped.load(Ordering::SeqCst));
    assert_eq!(engine.status().state, EngineState::Ready);
    assert_eq!(fake.starts().len(), 1);
}

// ---- a crash ----------------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_crash_while_idle_shows_stopped_and_the_next_use_starts_it_again() {
    let fake = Fake::new();
    let engine = fake.engine();
    engine.ensure(&kokoro()).await.unwrap();
    fake.process(0).exit.cancel();
    settle().await;
    assert_eq!(engine.status(), VoiceEngineStatus::default());
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Ready, false, None),
            (EngineState::Stopped, false, None)
        ]
    );

    let running = engine.ensure(&kokoro()).await.unwrap();
    assert_eq!(running.base_url, "http://fake/1");
    assert_eq!(engine.status().state, EngineState::Ready);
}

#[tokio::test(start_paused = true)]
async fn a_crash_while_it_speaks_is_started_again_once_and_the_request_is_spoken() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    fake.plan_answer(Answer::Dies);
    assert_eq!(
        engine.speak(&m, say("one"), token()).await.unwrap(),
        sound("one")
    );
    assert_eq!(fake.starts().len(), 2, "one restart");
    assert_eq!(fake.spoken(), ["one", "one"]);
    assert_eq!(engine.status().state, EngineState::Ready);
    assert!(engine.status().error.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_second_crash_fails_the_request_with_the_engines_own_lines() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    fake.plan_answer(Answer::Dies);
    fake.plan_answer(Answer::Dies);
    let err = engine.speak(&m, say("one"), token()).await.unwrap_err();
    assert_eq!(err.code, "voice_engine_failed");
    assert_eq!(
        err.message,
        "The voice engine stopped while it was speaking."
    );
    assert_eq!(err.details, "fake engine 1: its last line");
    assert_eq!(fake.starts().len(), 2, "started again once, not twice");
    let status = engine.status();
    assert_eq!(status.state, EngineState::Failed);
    assert_eq!(status.model_id.as_deref(), Some(KOKORO));
    assert_eq!(
        status.error.map(|e| e.message),
        Some("The voice engine stopped while it was speaking.".to_owned())
    );

    // The next request starts it once more.
    engine.speak(&m, say("two"), token()).await.unwrap();
    assert_eq!(fake.starts().len(), 3);
    assert_eq!(engine.status().state, EngineState::Ready);
}

// ---- answers that are not sound ---------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn an_answer_that_fails_while_the_engine_lives_is_not_asked_again() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    for (answer, message, details) in [
        (
            TtsError::Io("the request timed out".into()),
            "The voice engine could not finish speaking.",
            "the request to llama-server failed: the request timed out",
        ),
        (
            TtsError::Http {
                status: 400,
                message: "this model has no voice encoder".into(),
            },
            "This voice model could not speak that.",
            // The status only: the server's own words can echo a voice's name.
            "llama-server answered HTTP 400",
        ),
        (
            TtsError::NotSpeech,
            "This model's speech part did not load, so it cannot speak.",
            "the engine does not list audio among what the loaded model gives",
        ),
    ] {
        fake.plan_answer(Answer::Fails(answer));
        let err = engine.speak(&m, say("one"), token()).await.unwrap_err();
        assert_eq!(err.code, "voice_engine_failed");
        assert_eq!(err.message, message);
        assert_eq!(err.details, details);
    }
    assert_eq!(fake.starts().len(), 1, "the engine was never started again");
    assert_eq!(fake.spoken().len(), 3, "each request was asked once");
    assert_eq!(
        engine.status().state,
        EngineState::Ready,
        "the engine itself is fine"
    );
}

// ---- the status event -------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn the_status_is_sent_only_when_it_changes() {
    let fake = Fake::new();
    let engine = fake.engine();
    let m = kokoro();
    engine.stop().await;
    engine.ensure(&m).await.unwrap();
    engine.ensure(&m).await.unwrap();
    engine.speak(&m, say("one"), token()).await.unwrap();
    engine.stop_if_on_card().await;
    engine.stop_if_on_card().await;
    engine.stop().await;
    assert_eq!(
        fake.sent(),
        [
            (EngineState::Starting, false, None),
            (EngineState::Ready, false, None),
            (EngineState::Stopped, false, None)
        ]
    );
    let all = fake.statuses();
    assert!(
        all.windows(2).all(|pair| pair[0] != pair[1]),
        "no status twice in a row"
    );
    assert_eq!(all.last(), Some(&engine.status()));
}

// ---- where the engine is wired into the app ---------------------------------------------------

/// The text of `source` from `start` to the first `end` after it.
fn part<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let from = source
        .find(start)
        .unwrap_or_else(|| panic!("not found: {start}"));
    let rest = &source[from..];
    &rest[..rest
        .find(end)
        .unwrap_or_else(|| panic!("no end after: {start}"))]
}

/// The product code of a source file: everything before its tests.
fn product(source: &str) -> String {
    // A checkout on Windows ends its lines in "\r\n".
    let source = source.replace("\r\n", "\n");
    match source.find("\n#[cfg(test)]\n") {
        Some(tests) => source[..tests].to_owned(),
        None => source,
    }
}

/// A chat model's load stops a voice engine that is on the graphics card: after the load has
/// passed Studio's gate (from then on the engine waits for the load before it reads the card,
/// `AppCard`), and before the load reads the card again or picks where the model goes. Every
/// load, reload and switch of the chat model goes through `RuntimeManager::load`.
#[test]
fn a_chat_load_stops_a_voice_engine_on_the_card_before_it_reads_the_card() {
    let source = product(include_str!("../runtime_manager.rs"));
    let hook = "crate::voice::stop_if_on_card(&self.app).await;";
    let wait = part(&source, "    async fn wait_for_studio(", "\n    }\n");
    let hooks: Vec<usize> = wait.match_indices(hook).map(|(at, _)| at).collect();
    assert_eq!(hooks.len(), 2, "with Studio's gate and without one");
    let gate = wait.find("pass_studio_gate(").expect("the gate");
    let read = wait
        .find("self.backends(true).await")
        .expect("the card is read again");
    assert!(hooks[0] < gate, "without a gate, the hook is all it does");
    assert!(gate < hooks[1], "after the gate");
    assert!(hooks[1] < read, "before the card is read again");
    assert_eq!(source.matches(hook).count(), 2);

    let load = part(&source, "    pub async fn load(\n", "\n    }\n");
    let pass = load
        .find("self.wait_for_studio().await")
        .expect("load passes the gate");
    let choose = load
        .find("self.choose(&settings).await?")
        .expect("load picks where the model goes");
    let stop = load
        .find("self.stop_server().await")
        .expect("load stops the loaded model");
    assert!(pass < choose && pass < stop);
    assert_eq!(
        source.matches("Supervisor::local(").count(),
        1,
        "only load starts the chat model's server"
    );
    assert_eq!(source.matches("self.wait_for_studio(").count(), 1);
}

/// The chat model's side of the card, watched: whether the lease held the card for the job
/// each time it was told to stop a voice engine on the card.
#[derive(Default)]
struct WatchedChat {
    lease: StdMutex<Option<Weak<crate::gpu_lease::GpuLease>>>,
    held_when_told: StdMutex<Vec<bool>>,
}

#[async_trait]
impl crate::gpu_lease::ChatSide for WatchedChat {
    fn loaded_device_bytes(&self) -> Option<u64> {
        None
    }

    fn keeps_in_memory(&self) -> bool {
        false
    }

    async fn unload_when_idle(
        &self,
        _on_wait: &(dyn Fn(bool) + Send + Sync),
        _go_ahead: &(dyn Fn() -> bool + Send + Sync),
    ) -> AppResult<Option<String>> {
        Ok(None)
    }

    async fn reload(&self, _path: &str, _loads_in_flight: usize) {}

    async fn stop_voice_on_card(&self) {
        use crate::runtime_manager::StudioGate as _;
        let lease = self.lease.lock().unwrap().as_ref().and_then(Weak::upgrade);
        let held = lease.is_some_and(|lease| lease.holds_card());
        self.held_when_told.lock().unwrap().push(held);
    }
}

/// A Studio job on this computer stops a voice engine that is on the graphics card, once the
/// card is the job's own (from then on the engine starts on the processor), and before the
/// job gets its grant.
#[tokio::test]
async fn a_studio_job_stops_a_voice_engine_on_the_card_once_the_card_is_its_own() {
    use crate::gpu_lease::{GpuLease, Grant, StudioNeed};
    use crate::runtime_manager::StudioGate as _;
    use crate::studio::prefs::GpuPolicy;

    let chat = Arc::new(WatchedChat::default());
    let lease = GpuLease::new(chat.clone());
    *chat.lease.lock().unwrap() = Some(Arc::downgrade(&lease));
    let need = StudioNeed {
        alongside: true,
        after_unload: true,
        processor_ok: true,
        shared_memory: false,
        judged_with: None,
    };
    let (grant, hold) = lease
        .acquire_for_studio(&need, GpuPolicy::Unload, None, &token(), &|_| {})
        .await
        .unwrap();
    assert_eq!(grant, Grant::Alongside);
    assert_eq!(*chat.held_when_told.lock().unwrap(), [true]);
    drop(hold);
    assert!(!lease.holds_card());

    // The app's own chat side does it through the engine's hook.
    let source = product(include_str!("../gpu_lease.rs"));
    let runtime_chat = part(&source, "impl ChatSide for RuntimeChat {", "\n}\n");
    assert!(
        runtime_chat.contains("crate::voice::stop_if_on_card(self.runtime.app()).await;"),
        "the app's chat side stops the voice engine"
    );
    assert_eq!(
        source
            .matches("self.chat.stop_voice_on_card().await;")
            .count(),
        1,
        "every local job takes the card through acquire_for_studio"
    );
}

/// The engine stops when the app quits, before the chat model's server does. Task RW1: its
/// starts are held for good first, before anything of the quit waits, so a clip that waited its
/// turn starts no server while the app ends.
#[test]
fn the_engine_stops_when_the_app_quits() {
    let lib = product(include_str!("../lib.rs"));
    let exit = part(
        &lib,
        "if let RunEvent::Exit = event {",
        "tracing::info!(\"stopped\");",
    );
    let held = exit
        .find("voice::hold_starts_for_good(handle);")
        .expect("the exit block holds the voice engine's starts for good");
    let waits = exit
        .find("block_on(")
        .expect("the exit block waits for the stops");
    assert!(held < waits, "held before anything of the quit waits");
    let voice = exit
        .find("voice::stop(handle).await;")
        .expect("the exit block stops the voice engine");
    let chat = exit
        .find("runtime.shutdown().await;")
        .expect("the exit block stops the chat model");
    assert!(voice < chat);
}

/// The engine stops before an update is installed: only once the package is here (a refusal
/// or a failed download stops nothing), and before the installer starts. Its starts are held
/// first, so a use that comes between the stop and the install starts nothing; the hold lives
/// to the end of the install (a failed or given-up install drops it on its way out).
#[test]
fn the_engine_stops_before_an_update_is_installed() {
    let updates = product(include_str!("../updates.rs"));
    let install = part(&updates, "pub async fn install_update(", "\n}\n");
    let package = install
        .find("package_to_install(")
        .expect("the package is fetched first");
    let held = install
        .find("let _voice_held = crate::voice::hold_starts(&app);")
        .expect("installing holds the voice engine's starts, kept to the end");
    let voice = install
        .find("crate::voice::stop(&app).await;")
        .expect("installing stops the voice engine");
    let installed = install
        .find("package.update.install(")
        .expect("the install");
    assert!(
        package < held && held < voice && voice < installed,
        "only once the package is here, held, stopped, then installed"
    );
    assert!(
        !install.contains("drop(_voice_held)"),
        "the hold is let go only on the way out"
    );
}

// ---- the app's own launch ---------------------------------------------------------------------

/// What the voice engine's server is started with: the two files, one slot, the context and
/// the small prompt cache its contract test runs with, its own thread count, every layer on
/// the card or nothing on it, and none of the chat's own settings.
#[test]
fn the_voice_launch_names_its_two_files_its_threads_and_nothing_of_the_chats() {
    let backend = |kind| runtime::Backend {
        kind,
        dir: "/b".into(),
        server: "/b/llama-server".into(),
        fit_params: None,
        build: "b1".into(),
        source: runtime::BackendSource::Installed,
    };
    let words = |candidate: &Candidate| {
        let launch = launch_config(
            candidate,
            "/m/backbone.gguf".into(),
            "/m/mmproj.gguf".into(),
            4242,
            "sekrit-0451".into(),
            2,
        );
        runtime::build_args(&launch).join(" ")
    };
    let on_card = words(&Candidate {
        backend: backend(BackendKind::Vulkan),
        device: Some("Vulkan0".into()),
        hip_visible_devices: None,
    });
    let on_processor = words(&Candidate {
        backend: backend(BackendKind::Cpu),
        device: None,
        hip_visible_devices: None,
    });
    for launch in [&on_card, &on_processor] {
        assert!(
            launch.contains("-m /m/backbone.gguf --mmproj /m/mmproj.gguf -c 4096 -np 1 "),
            "{launch}"
        );
        assert!(launch.contains("--host 127.0.0.1 --port 4242 "), "{launch}");
        assert!(launch.ends_with(" -t 2 --cache-ram 128"), "{launch}");
        for once in ["-t", "-np", "-c", "--fit"] {
            assert_eq!(
                launch.split(' ').filter(|word| *word == once).count(),
                1,
                "{once} in {launch}"
            );
        }
        assert!(!launch.contains("sekrit"), "the key is never an argument");
        for chats in [
            "--reasoning-budget",
            "-ctk",
            "-ctv",
            "-lm",
            "-fa",
            "-nkvo",
            "-fitt",
            "--cpu-moe",
            "--n-cpu-moe",
        ] {
            assert!(
                !launch.split(' ').any(|word| word == chats),
                "{chats} in {launch}"
            );
        }
    }
    assert!(
        on_card.contains(" --device Vulkan0 -ngl all --fit off "),
        "{on_card}"
    );
    assert!(
        on_processor.contains(" --device none -ngl 0 --fit off "),
        "{on_processor}"
    );
}

#[test]
fn a_bigger_model_gets_longer_to_load_up_to_a_quarter_of_an_hour() {
    assert_eq!(load_timeout(270 * MIB), Duration::from_secs(180));
    assert_eq!(load_timeout(1_500_000_000), Duration::from_secs(240));
    assert_eq!(load_timeout(u64::MAX), Duration::from_secs(900));
    // Never less than three times the slowest cold load seen (53 seconds).
    assert!(load_timeout(0) >= Duration::from_secs(3 * 53));
}

#[test]
fn a_models_file_is_in_the_models_folder_unless_the_person_keeps_it_elsewhere() {
    let models = std::path::Path::new("/home/mira/harnessUI/models");
    let file = |path: &str, local: bool| VoiceFile {
        path: path.to_owned(),
        size: 1,
        sha256: "0".repeat(64),
        local,
    };
    assert_eq!(
        file_path(models, &file("ggml-org/Kokoro/Kokoro-82M-F32.gguf", false)),
        models.join("ggml-org/Kokoro/Kokoro-82M-F32.gguf")
    );
    assert_eq!(
        file_path(models, &file("/data/voices/kokoro.gguf", true)),
        std::path::Path::new("/data/voices/kokoro.gguf")
    );
}

/// A downloaded file's place is spelled as its download's destination is, separator for
/// separator (on Windows the two were `models\ggml-org/Kokoro/…` and `models\ggml-org\Kokoro\…`,
/// so a check by text missed a download writing the file); a place recorded whole stays as is.
#[test]
fn a_downloaded_files_place_is_spelled_as_its_downloads_destination() {
    // Nothing is written: both places are only spelled.
    let root = std::env::temp_dir().join("voice-file-place");
    let models_dir = root.join("models");
    let file = |path: &str| VoiceFile {
        path: path.to_owned(),
        size: 1,
        sha256: "0".repeat(64),
        local: false,
    };
    let dest =
        ::models::download::destination(&models_dir, "ggml-org/Kokoro", "sub/Kokoro-F32.gguf")
            .unwrap();
    assert_eq!(
        file_path(&models_dir, &file("ggml-org/Kokoro/sub/Kokoro-F32.gguf"))
            .display()
            .to_string(),
        dest.display().to_string()
    );
    let whole = root.join("elsewhere").join("k.gguf");
    assert_eq!(
        file_path(&models_dir, &file(&whole.display().to_string())),
        whole
    );
}

/// Task RW3 (R5-1): a file is found by the shape of its recorded path, whatever `local` says: a
/// whole path as it is, a relative one in the models folder. A person's file picked inside the
/// models folder was recorded relative and `local`, and was looked for relative to the app's own
/// working folder, so its model never loaded.
#[test]
fn a_files_place_follows_the_shape_of_its_path_whatever_local_says() {
    let models = std::path::Path::new("/home/mira/harnessUI/models");
    let file = |path: &str, local: bool| VoiceFile {
        path: path.to_owned(),
        size: 1,
        sha256: "0".repeat(64),
        local,
    };
    let inside = models.join("o").join("r").join("Soprano-Q8_0.gguf");
    assert_eq!(
        file_path(models, &file("o/r/Soprano-Q8_0.gguf", true)),
        inside
    );
    assert_eq!(
        file_path(models, &file("o/r/Soprano-Q8_0.gguf", false)),
        inside
    );
    let whole = inside.display().to_string();
    assert_eq!(file_path(models, &file(&whole, false)), inside);
    assert_eq!(file_path(models, &file(&whole, true)), inside);
}

/// Task RW3 (R5-1): a model whose files a person picked inside the models folder (recorded
/// relative, and `local`) starts: its files are found where they are, as the app's servers find
/// them.
#[tokio::test(start_paused = true)]
async fn a_model_of_the_persons_files_inside_the_models_folder_starts() {
    let dir = crate::studio::test_support::Scratch::new();
    let models_dir = dir.path().join("models");
    for name in ["Soprano-Q8_0.gguf", "mmproj-Soprano-F16.gguf"] {
        let path = models_dir.join("o").join("r").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"gguf").unwrap();
    }
    let mut row = kokoro();
    for (file, name) in [
        (&mut row.backbone, "Soprano-Q8_0.gguf"),
        (&mut row.mmproj, "mmproj-Soprano-F16.gguf"),
    ] {
        file.path = format!("o/r/{name}");
        file.local = true;
    }
    let fake = Fake::new();
    fake.find_files_in(&models_dir);
    let engine = fake.engine();

    let started = engine.ensure(&row).await;
    assert!(started.is_ok(), "{:?}", started.err().map(|e| e.code));
    assert_eq!(engine.status().state, EngineState::Ready);
}

/// Task FW1: the app's clock for the idle stop is a monotonic one, counted from when the
/// engine was made, so a system clock put forward (a time zone trip, a sync) cannot stop an
/// engine in use, and one put back cannot keep an idle one loaded for hours.
#[test]
fn the_idle_stop_counts_on_a_monotonic_clock() {
    let clock = app_clock();
    let first = clock.now_ms();
    assert!(
        (0..MINUTE_MS).contains(&first),
        "the clock counts from when it was made, not from 1970: {first}"
    );
    let second = clock.now_ms();
    assert!(
        (first..MINUTE_MS).contains(&second),
        "the clock never goes back: {first} then {second}"
    );
}

/// 0.3.0 (Task RW1, R2-15): a model whose files are gone says so in words that fit how it came:
/// a person's own files (kept where they are, on a drive that may not be connected now) say to
/// connect it or add them again; downloaded files say to get the model again.
#[test]
fn missing_files_say_how_to_get_them_back_by_where_they_came_from() {
    let scratch = crate::studio::test_support::Scratch::new();
    let here = scratch.path().join("here.gguf");
    std::fs::write(&here, b"GGUF").unwrap();
    let gone = scratch.path().join("on-a-drive").join("gone.gguf");
    let file = |path: &std::path::Path, local: bool| VoiceFile {
        path: path.display().to_string(),
        size: 4,
        sha256: "0".repeat(64),
        local,
    };
    let launch = |backbone: VoiceFile, mmproj: VoiceFile| Launch {
        model_id: "import:mine".to_owned(),
        backbone,
        mmproj,
        on_card: false,
    };
    let both_here = launch(file(&here, true), file(&here, true));
    assert!(missing_files(&both_here, &[here.clone(), here.clone()]).is_none());

    let local_gone = launch(file(&gone, true), file(&here, true));
    let e = missing_files(&local_gone, &[gone.clone(), here.clone()]).unwrap();
    assert_eq!(e.message, errors::local_files_missing().message);
    assert_eq!(e.next_step, errors::local_files_missing().next_step);
    assert!(!e.details.contains("on-a-drive"), "no path: {}", e.details);

    let downloaded_gone = launch(file(&here, false), file(&gone, false));
    let e = missing_files(&downloaded_gone, &[here.clone(), gone.clone()]).unwrap();
    assert_eq!(e.next_step, errors::model_files_missing().next_step);
}

/// A probe as the voice engine reads one: of `kind`, usable or failed.
fn probed(kind: runtime::BackendKind, usable: bool) -> (runtime::Backend, runtime::ProbeResult) {
    (
        runtime::Backend {
            kind,
            dir: "/b".into(),
            server: "/b/llama-server".into(),
            fit_params: None,
            build: "b1".into(),
            source: runtime::BackendSource::Installed,
        },
        runtime::ProbeResult {
            backend_kind: kind,
            devices: if usable {
                vec![runtime::llama::devices::cpu_device()]
            } else {
                Vec::new()
            },
            error: (!usable)
                .then_some(runtime::llama::devices::ProbeError::Timeout { seconds: 45 }),
            output: Vec::new(),
        },
    )
}

/// 0.3.0 (Task RW1, R1-9): the probes are cached, and one that failed once (the first start's
/// malware scan on macOS took longer than its wait) would fail every start until the app
/// restarted. With no backend to start on, the probes are made again once; with none still,
/// the error says to reinstall the app, as the chat's does, not to pick a smaller model.
#[tokio::test]
async fn with_no_backend_the_probes_are_made_again_once_then_it_says_to_reinstall() {
    // The cached probe failed; the fresh one finds the processor.
    let asked = StdMutex::new(Vec::new());
    let found = voice_candidate(false, |reprobe: bool| {
        asked.lock().unwrap().push(reprobe);
        std::future::ready(vec![probed(runtime::BackendKind::Cpu, reprobe)])
    })
    .await
    .unwrap();
    assert_eq!(found.backend.kind, runtime::BackendKind::Cpu);
    assert_eq!(*asked.lock().unwrap(), [false, true]);

    // The cached probe is good: nothing is probed again.
    let asked = StdMutex::new(Vec::new());
    voice_candidate(false, |reprobe: bool| {
        asked.lock().unwrap().push(reprobe);
        std::future::ready(vec![probed(runtime::BackendKind::Cpu, true)])
    })
    .await
    .unwrap();
    assert_eq!(*asked.lock().unwrap(), [false]);

    // Still nothing after the fresh probe: its own error, once probed again.
    let asked = StdMutex::new(Vec::new());
    let e = voice_candidate(false, |reprobe: bool| {
        asked.lock().unwrap().push(reprobe);
        std::future::ready(vec![probed(runtime::BackendKind::Cpu, false)])
    })
    .await
    .unwrap_err();
    assert_eq!(*asked.lock().unwrap(), [false, true]);
    assert_eq!(e.code, "voice_no_runtime");
    assert_eq!(e.next_step, errors::no_runtime("").next_step);
    assert!(e.details.contains("processor"), "{}", e.details);
}

// ---- clips and read aloud on the engine (Task RW1) ---------------------------------------------

/// Clips made by [`Clips`] through the engine, as the app makes them: a store with Kokoro and
/// Qwen, and a Voice folder. The store and the clip files work on threads of their own, so these
/// tests run on the real clock (a paused one would jump ahead while they work).
struct ClipsOn {
    _scratch: crate::studio::test_support::Scratch,
    clips: Arc<crate::voice::clips::Clips>,
    /// Read aloud, through the same engine.
    reading: Arc<crate::voice::speak::Reading>,
    events: tokio::sync::mpsc::UnboundedReceiver<crate::voice::dto::VoiceClip>,
}

/// Where the clips' changes go in these tests.
struct ClipEvents(tokio::sync::mpsc::UnboundedSender<crate::voice::dto::VoiceClip>);

impl crate::voice::clips::ClipSink for ClipEvents {
    fn clip(&self, clip: &crate::voice::dto::VoiceClip) {
        let _ = self.0.send(clip.clone());
    }
}

impl ClipsOn {
    async fn new(engine: &Arc<VoiceEngine>) -> Self {
        let scratch = crate::studio::test_support::Scratch::new();
        let store = store::Store::open_in_memory().unwrap();
        store.insert_voice_model(kokoro()).await.unwrap();
        store
            .insert_voice_model(model(QWEN, 1500 * MIB))
            .await
            .unwrap();
        let (tx, events) = tokio::sync::mpsc::unbounded_channel();
        let clips = crate::voice::clips::Clips::new(crate::voice::clips::ClipDeps {
            store: store.clone(),
            speaker: engine.clone(),
            sink: Arc::new(ClipEvents(tx)),
            default_folder: scratch.path().join("voice"),
        });
        let reading = Arc::new(crate::voice::speak::Reading::new(
            store,
            engine.clone(),
            scratch.path().join("voice"),
        ));
        Self {
            _scratch: scratch,
            clips,
            reading,
            events,
        }
    }

    /// Starts a clip of `text` spoken by `model_id` in its default voice.
    async fn start(&self, text: &str, model_id: &str) -> crate::voice::dto::VoiceClip {
        self.clips
            .start(text, model_id, &crate::voice::dto::VoiceChoice::Default)
            .await
            .unwrap()
    }

    /// Reads `text` aloud with `model_id` in its default voice, as `voice_speak` does.
    fn read(
        &self,
        text: &'static str,
        model_id: &'static str,
    ) -> tokio::task::JoinHandle<AppResult<Vec<u8>>> {
        let reading = self.reading.clone();
        tokio::spawn(async move { reading.speak(text, text, Some(model_id), None).await })
    }

    /// Clip `id` once it has ended (a guard of 30 seconds of the test's time).
    async fn ended(&mut self, id: &str) -> crate::voice::dto::VoiceClip {
        loop {
            let clip = tokio::time::timeout(Duration::from_secs(30), self.events.recv())
                .await
                .expect("the clip ended")
                .expect("the events go on");
            if clip.id == id && clip.state != crate::voice::dto::VoiceClipState::Working {
                return clip;
            }
        }
    }
}

/// Waits on the real clock until `what` holds (at most 10 seconds).
async fn until(what: impl Fn() -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !what() {
        assert!(std::time::Instant::now() < deadline, "it never came");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// Task RW1 (R1-6): the app's quit holds the engine's starts for good, then stops it. A clip
/// that waited its turn behind the one being spoken then ends without starting a server while
/// the app ends: on macOS and Linux nothing would stop one started then.
#[tokio::test]
async fn after_the_quits_hold_a_clip_that_waited_its_turn_starts_no_server() {
    let fake = Fake::new();
    let engine = fake.engine();
    let mut on = ClipsOn::new(&engine).await;
    fake.plan_answer(Answer::Waits(Arc::new(Notify::new())));
    let first = on.start("One.", KOKORO).await;
    let second = on.start("Two.", KOKORO).await;
    until(|| fake.spoken().len() == 1).await;
    assert_eq!(fake.spoken(), ["One."]);

    engine.hold_starts_for_good();
    engine.stop().await;
    let first = on.ended(&first.id).await;
    let second = on.ended(&second.id).await;
    assert_eq!(first.state, crate::voice::dto::VoiceClipState::Failed);
    assert_eq!(second.state, crate::voice::dto::VoiceClipState::Failed);
    assert_eq!(
        fake.starts().len(),
        1,
        "the clip that waited started no server"
    );
    assert_eq!(fake.spoken(), ["One."]);
    assert_eq!(engine.status(), VoiceEngineStatus::default());
}

/// Task RW1 (R1-7): a read aloud for another model waits until the clip being made has had all
/// its pieces, then runs, so the engine loads each model once, not once for every piece. While
/// it waits, the engine's status says a read aloud waits behind a clip, and stops saying so once
/// it runs.
#[tokio::test]
async fn a_read_aloud_for_another_model_waits_for_the_clips_pieces_then_runs() {
    let fake = Fake::new();
    let engine = fake.engine();
    let mut on = ClipsOn::new(&engine).await;
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let clip = on.start("One. Two. Three.", QWEN).await;
    until(|| fake.spoken() == ["One."]).await;

    let read = on.read("Hello.", KOKORO);
    until(|| engine.status().behind_clip).await;
    assert_eq!(fake.spoken(), ["One."], "it waits for the clip");
    go.notify_one();
    assert_eq!(read.await.unwrap().unwrap(), sound("Hello."));
    assert_eq!(
        on.ended(&clip.id).await.state,
        crate::voice::dto::VoiceClipState::Done
    );
    assert_eq!(fake.spoken(), ["One.", "Two.", "Three.", "Hello."]);
    assert_eq!(
        fake.starts()
            .into_iter()
            .map(|(model, _)| model)
            .collect::<Vec<_>>(),
        [QWEN, KOKORO],
        "each model loaded once"
    );
    assert!(!engine.status().behind_clip);
}

/// A read aloud for the model the clip speaks with still goes between the clip's pieces: it
/// loads nothing, and nothing says it waits.
#[tokio::test]
async fn a_read_aloud_for_the_clips_own_model_goes_between_its_pieces() {
    let fake = Fake::new();
    let engine = fake.engine();
    let mut on = ClipsOn::new(&engine).await;
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let clip = on.start("One. Two. Three.", QWEN).await;
    until(|| fake.spoken() == ["One."]).await;

    let read = on.read("Hello.", QWEN);
    settle_real().await;
    assert!(!engine.status().behind_clip);
    go.notify_one();
    read.await.unwrap().unwrap();
    on.ended(&clip.id).await;
    assert_eq!(fake.spoken(), ["One.", "Hello.", "Two.", "Three."]);
    assert_eq!(fake.starts().len(), 1);
}

/// A read aloud that waited behind a clip runs before the clip queued after that one, and so
/// does its next request when it comes within [`READ_ALOUD_KEEPS`]: it waits for the clip that
/// was being made, never for the ones after it.
#[tokio::test]
async fn the_next_clip_waits_for_a_read_aloud_that_waited_behind_the_one_before() {
    let fake = Fake::new();
    let engine = fake.engine();
    let mut on = ClipsOn::new(&engine).await;
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let first = on.start("One. Two.", QWEN).await;
    let second = on.start("Three.", QWEN).await;
    until(|| fake.spoken() == ["One."]).await;

    let read = on.read("Hello.", KOKORO);
    until(|| engine.status().behind_clip).await;
    go.notify_one();
    read.await.unwrap().unwrap();
    // The reply's next sentence, asked as soon as the first came back.
    on.read("World.", KOKORO).await.unwrap().unwrap();
    on.ended(&first.id).await;
    on.ended(&second.id).await;
    assert_eq!(
        fake.spoken(),
        ["One.", "Two.", "Hello.", "World.", "Three."]
    );
    assert_eq!(
        fake.starts()
            .into_iter()
            .map(|(model, _)| model)
            .collect::<Vec<_>>(),
        [QWEN, KOKORO, QWEN]
    );
}

/// A read aloud cancelled while it waits behind a clip leaves the line: nothing says it waits,
/// and the clip goes on with its model loaded once.
#[tokio::test]
async fn a_read_aloud_cancelled_while_it_waits_behind_a_clip_leaves_the_line() {
    let fake = Fake::new();
    let engine = fake.engine();
    let mut on = ClipsOn::new(&engine).await;
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let clip = on.start("One. Two.", QWEN).await;
    until(|| fake.spoken() == ["One."]).await;

    let read = on.read("Hello.", KOKORO);
    until(|| engine.status().behind_clip).await;
    on.reading.cancel(Some("Hello."));
    assert_eq!(read.await.unwrap().unwrap_err().code, "voice_cancelled");
    assert!(!engine.status().behind_clip);
    go.notify_one();
    assert_eq!(
        on.ended(&clip.id).await.state,
        crate::voice::dto::VoiceClipState::Done
    );
    assert_eq!(fake.spoken(), ["One.", "Two."]);
    assert_eq!(fake.starts().len(), 1);
}

/// A read aloud that waits behind a clip when the engine is stopped ends as cancelled, as a
/// request that waits its turn does, and starts nothing.
#[tokio::test]
async fn a_read_aloud_that_waits_behind_a_clip_when_the_engine_stops_is_cancelled() {
    let fake = Fake::new();
    let engine = fake.engine();
    let mut on = ClipsOn::new(&engine).await;
    let go = Arc::new(Notify::new());
    fake.plan_answer(Answer::Waits(go.clone()));
    let clip = on.start("One. Two.", QWEN).await;
    until(|| fake.spoken() == ["One."]).await;

    let read = on.read("Hello.", KOKORO);
    until(|| engine.status().behind_clip).await;
    engine.stop().await;
    let refused = read.await.unwrap().unwrap_err();
    assert_eq!(refused.code, "voice_cancelled");
    assert_eq!(
        on.ended(&clip.id).await.state,
        crate::voice::dto::VoiceClipState::Failed
    );
    assert_eq!(
        fake.starts()
            .into_iter()
            .map(|(model, _)| model)
            .collect::<Vec<_>>(),
        [QWEN]
    );
    assert!(!engine.status().behind_clip);
}

/// Task RW3 (C-2): a stopped engine keeps no model for a reply's next part. A clip of another
/// model asked within [`READ_ALOUD_KEEPS`] of a read aloud, after the engine was stopped, starts
/// at once instead of waiting out the keep for an engine that is off: after a read aloud that
/// ended, and after one the stop cut short (its run ends after the stop).
#[tokio::test]
async fn after_a_stop_a_clip_of_another_model_does_not_wait_for_the_last_read_alouds_model() {
    for cut_short in [false, true] {
        let fake = Fake::new();
        let engine = fake.engine();
        let mut on = ClipsOn::new(&engine).await;
        if cut_short {
            fake.plan_answer(Answer::Waits(Arc::new(Notify::new())));
            let read = on.read("Hello.", KOKORO);
            until(|| fake.spoken() == ["Hello."]).await;
            engine.stop().await;
            assert_eq!(read.await.unwrap().unwrap_err().code, "voice_cancelled");
        } else {
            on.read("Hello.", KOKORO).await.unwrap().unwrap();
            engine.stop().await;
        }
        let asked = std::time::Instant::now();
        let clip = on.start("One.", QWEN).await;
        assert_eq!(
            on.ended(&clip.id).await.state,
            crate::voice::dto::VoiceClipState::Done
        );
        assert!(
            asked.elapsed() < READ_ALOUD_KEEPS / 2,
            "cut short {cut_short}: the clip waited {:?}",
            asked.elapsed()
        );
        assert_eq!(fake.spoken(), ["Hello.", "One."]);
    }
}

/// Lets what can run now run, on the real clock.
async fn settle_real() {
    tokio::time::sleep(Duration::from_millis(50)).await;
}
