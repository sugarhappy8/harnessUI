//! The dictation engine with fakes: no process, no card, no network.

use std::collections::VecDeque;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicU32, Ordering};

use tokio::sync::Notify;

use super::*;
use crate::voice::engine::CardNow;

/// What the fake servers saw and are told to do.
#[derive(Default)]
pub(crate) struct Script {
    /// Each start's placement, in order.
    pub starts: Vec<bool>,
    /// Starts on the card fail.
    pub card_fails: bool,
    /// Answers for transcriptions, in order; once empty, "heard".
    pub answers: VecDeque<Result<String, AsrError>>,
    /// Kill the running server at the next transcription (it "dies" during the request).
    pub die_on_ask: u32,
    /// How many transcriptions were asked.
    pub asked: u32,
    /// Hold each transcription until `release` is notified.
    pub hold: bool,
    /// Hold each start until `release` is notified.
    pub hold_start: bool,
}

pub(crate) struct FakeServers {
    pub script: Arc<StdMutex<Script>>,
    pub release: Arc<Notify>,
    /// The `died` switch of the last server started.
    pub kill: Arc<StdMutex<Option<Arc<Notify>>>>,
    pub stops: Arc<AtomicU32>,
}

impl FakeServers {
    pub(crate) fn new() -> Self {
        Self {
            script: Arc::new(StdMutex::new(Script::default())),
            release: Arc::new(Notify::new()),
            kill: Arc::new(StdMutex::new(None)),
            stops: Arc::new(AtomicU32::new(0)),
        }
    }
}

struct FakeServer {
    exit: Arc<Notify>,
    stops: Arc<AtomicU32>,
}

#[async_trait]
impl Server for FakeServer {
    fn base_url(&self) -> String {
        "http://127.0.0.1:1".into()
    }
    fn api_key(&self) -> String {
        "key".into()
    }
    async fn wait_exit(&mut self) {
        self.exit.notified().await;
    }
    fn last_lines(&self) -> String {
        "the engine's own last line".into()
    }
    async fn stop(self: Box<Self>) {
        self.stops.fetch_add(1, Ordering::SeqCst);
    }
}

#[async_trait]
impl DictateServers for FakeServers {
    async fn start(&self, launch: &Launch) -> AppResult<Box<dyn Server>> {
        let (fail, hold) = {
            let mut script = self.script.lock().unwrap();
            script.starts.push(launch.on_card);
            (launch.on_card && script.card_fails, script.hold_start)
        };
        if hold {
            self.release.notified().await;
        }
        if fail {
            return Err(errors::engine_failed("out of graphics memory"));
        }
        let exit = Arc::new(Notify::new());
        *self.kill.lock().unwrap() = Some(exit.clone());
        Ok(Box::new(FakeServer {
            exit,
            stops: self.stops.clone(),
        }))
    }

    async fn transcribe(
        &self,
        _base_url: &str,
        _api_key: &str,
        wav: &[u8],
        _timeout: Duration,
    ) -> Result<String, AsrError> {
        let (die, hold, answer) = {
            let mut script = self.script.lock().unwrap();
            script.asked += 1;
            let die = script.die_on_ask > 0;
            if die {
                script.die_on_ask -= 1;
            }
            (die, script.hold, script.answers.pop_front())
        };
        if die {
            if let Some(exit) = self.kill.lock().unwrap().clone() {
                exit.notify_one();
            }
            std::future::pending::<()>().await;
        }
        if hold {
            self.release.notified().await;
        }
        answer.unwrap_or_else(|| Ok(format!("heard {} bytes", wav.len())))
    }
}

pub(crate) struct FakeCard(pub StdMutex<CardNow>);

#[async_trait]
impl Card for FakeCard {
    async fn now(&self) -> CardNow {
        *self.0.lock().unwrap()
    }
}

/// The tokio clock, so a paused test's time moves it.
pub(crate) struct TokioClock(tokio::time::Instant);

impl Clock for TokioClock {
    fn now_ms(&self) -> i64 {
        self.0.elapsed().as_millis() as i64
    }
}

pub(crate) fn no_card() -> CardNow {
    CardNow {
        free_bytes: None,
        chat_on_card: false,
        studio_working: false,
    }
}

pub(crate) fn big_card() -> CardNow {
    CardNow {
        free_bytes: Some(64 * 1024 * 1024 * 1024),
        chat_on_card: false,
        studio_working: false,
    }
}

pub(crate) fn engine_with(card: CardNow) -> (DictateEngine, Arc<FakeServers>) {
    let servers = Arc::new(FakeServers::new());
    let engine = DictateEngine::new(EngineDeps {
        servers: servers.clone(),
        card: Arc::new(FakeCard(StdMutex::new(card))),
        clock: Arc::new(TokioClock(tokio::time::Instant::now())),
    });
    (engine, servers)
}

pub(crate) fn model() -> ModelFiles {
    ModelFiles {
        key: "qwen3-asr-0.6b-q8".into(),
        backbone: PathBuf::from("model.gguf"),
        mmproj: PathBuf::from("mmproj.gguf"),
        bytes: 1_000_000_000,
    }
}

pub(crate) fn piece(n: usize) -> Piece {
    Piece {
        wav: vec![0; n],
        seconds: 1.0,
    }
}

#[tokio::test]
async fn it_starts_once_for_two_requests_and_hears_each_piece() {
    let (engine, servers) = engine_with(no_card());
    let cancel = CancellationToken::new();
    let texts = engine
        .transcribe(&model(), &[piece(10), piece(20)], &cancel)
        .await
        .unwrap();
    assert_eq!(texts, ["heard 10 bytes", "heard 20 bytes"]);
    engine
        .transcribe(&model(), &[piece(5)], &cancel)
        .await
        .unwrap();
    assert_eq!(servers.script.lock().unwrap().starts, [false]);
    assert_eq!(engine.running_on_card(), Some(false));
}

#[tokio::test]
async fn it_goes_on_the_card_only_when_it_fits_and_falls_back_to_the_processor() {
    let (engine, servers) = engine_with(big_card());
    let cancel = CancellationToken::new();
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    assert_eq!(engine.running_on_card(), Some(true));
    assert_eq!(servers.script.lock().unwrap().starts, [true]);

    let (engine, servers) = engine_with(big_card());
    servers.script.lock().unwrap().card_fails = true;
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    assert_eq!(servers.script.lock().unwrap().starts, [true, false]);
    assert_eq!(engine.running_on_card(), Some(false));

    // Too small a card: the processor at once.
    let small = CardNow {
        free_bytes: Some(1024 * 1024 * 1024),
        chat_on_card: true,
        studio_working: false,
    };
    let (engine, servers) = engine_with(small);
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    assert_eq!(servers.script.lock().unwrap().starts, [false]);
}

#[tokio::test]
async fn one_request_at_a_time() {
    let (engine, servers) = engine_with(no_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold = true;
    let cancel = CancellationToken::new();
    let first = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.transcribe(&model(), &[piece(1)], &cancel).await })
    };
    tokio::task::yield_now().await;
    while servers.script.lock().unwrap().asked == 0 {
        tokio::task::yield_now().await;
    }
    let second = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.transcribe(&model(), &[piece(2)], &cancel).await })
    };
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    // The second waits its turn: nothing more was asked.
    assert_eq!(servers.script.lock().unwrap().asked, 1);
    servers.release.notify_one();
    assert_eq!(first.await.unwrap().unwrap(), ["heard 1 bytes"]);
    while servers.script.lock().unwrap().asked < 2 {
        tokio::task::yield_now().await;
    }
    servers.release.notify_one();
    assert_eq!(second.await.unwrap().unwrap(), ["heard 2 bytes"]);
}

#[tokio::test(start_paused = true)]
async fn it_stops_after_five_minutes_unused() {
    let (engine, servers) = engine_with(no_card());
    let cancel = CancellationToken::new();
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    tokio::time::sleep(KEEP_LOADED - Duration::from_secs(30)).await;
    assert_eq!(engine.running_on_card(), Some(false), "still loaded");
    tokio::time::sleep(Duration::from_secs(60)).await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
    assert_eq!(engine.running_on_card(), None, "stopped when idle");
    assert_eq!(servers.stops.load(Ordering::SeqCst), 1);
    // The next use starts it again.
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    assert_eq!(servers.script.lock().unwrap().starts.len(), 2);
}

#[tokio::test]
async fn giving_way_stops_only_an_engine_on_the_card() {
    let (engine, servers) = engine_with(no_card());
    let cancel = CancellationToken::new();
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    engine.stop_if_on_card().await;
    assert_eq!(
        engine.running_on_card(),
        Some(false),
        "on the processor: left"
    );

    let (engine, servers2) = engine_with(big_card());
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    engine.stop_if_on_card().await;
    assert_eq!(engine.running_on_card(), None, "on the card: stopped");
    assert_eq!(servers2.stops.load(Ordering::SeqCst), 1);
    assert_eq!(servers.stops.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_death_during_a_request_restarts_once_then_fails_with_the_last_lines() {
    let (engine, servers) = engine_with(no_card());
    let cancel = CancellationToken::new();
    servers.script.lock().unwrap().die_on_ask = 1;
    let texts = engine
        .transcribe(&model(), &[piece(3)], &cancel)
        .await
        .unwrap();
    assert_eq!(texts, ["heard 3 bytes"]);
    assert_eq!(servers.script.lock().unwrap().starts.len(), 2);

    let (engine, servers) = engine_with(no_card());
    servers.script.lock().unwrap().die_on_ask = 2;
    let err = engine
        .transcribe(&model(), &[piece(3)], &cancel)
        .await
        .unwrap_err();
    assert_eq!(err.code, "dictate_engine_failed");
    assert!(
        err.details.contains("the engine's own last line"),
        "{}",
        err.details
    );
    assert!(!err.details.contains("model.gguf"));
}

#[tokio::test]
async fn the_engines_errors_have_plain_meanings() {
    let cases = [
        (AsrError::NoAudioInput, "dictate_cant_hear"),
        (AsrError::NotFound, "dictate_cant_hear"),
        (AsrError::BadAudio, "dictate_bad_audio"),
        (AsrError::Unauthorized, "dictate_failed"),
    ];
    for (answer, code) in cases {
        let (engine, servers) = engine_with(no_card());
        servers
            .script
            .lock()
            .unwrap()
            .answers
            .push_back(Err(answer));
        let err = engine
            .transcribe(&model(), &[piece(1)], &CancellationToken::new())
            .await
            .unwrap_err();
        assert_eq!(err.code, code);
    }
}

#[tokio::test]
async fn a_cancel_ends_the_request_at_once() {
    let (engine, servers) = engine_with(no_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold = true;
    let cancel = CancellationToken::new();
    let asked = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.transcribe(&model(), &[piece(1)], &cancel).await })
    };
    while servers.script.lock().unwrap().asked == 0 {
        tokio::task::yield_now().await;
    }
    cancel.cancel();
    assert_eq!(asked.await.unwrap().unwrap_err().code, "dictate_cancelled");
}

#[tokio::test]
async fn a_stop_ends_the_request_and_held_starts_refuse_new_ones() {
    let (engine, servers) = engine_with(no_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold = true;
    let cancel = CancellationToken::new();
    let asked = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.transcribe(&model(), &[piece(1)], &cancel).await })
    };
    while servers.script.lock().unwrap().asked == 0 {
        tokio::task::yield_now().await;
    }
    engine.stop().await;
    assert_eq!(asked.await.unwrap().unwrap_err().code, "dictate_cancelled");
    assert_eq!(engine.running_on_card(), None);

    servers.script.lock().unwrap().hold = false;
    let held = engine.hold_starts();
    let err = engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap_err();
    assert_eq!(err.code, "dictate_cancelled");
    drop(held);
    engine
        .transcribe(&model(), &[piece(1)], &cancel)
        .await
        .unwrap();
    engine.hold_starts_for_good();
    engine.stop().await;
    assert!(
        engine
            .transcribe(&model(), &[piece(1)], &cancel)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_piece_heard_while_the_engine_gives_way_is_asked_again() {
    let (engine, servers) = engine_with(big_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold = true;
    let cancel = CancellationToken::new();
    let asked = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.transcribe(&model(), &[piece(4)], &cancel).await })
    };
    while servers.script.lock().unwrap().asked == 0 {
        tokio::task::yield_now().await;
    }
    servers.script.lock().unwrap().hold = false;
    engine.stop_if_on_card().await;
    assert_eq!(asked.await.unwrap().unwrap(), ["heard 4 bytes"]);
    assert_eq!(servers.script.lock().unwrap().starts.len(), 2);
}

/// A request, a live session and a warm-up that come while the engine loads wait for the same
/// start: none ends another's, and the model is loaded once.
#[tokio::test]
async fn those_who_come_while_it_starts_use_what_starts() {
    let (engine, servers) = engine_with(no_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold_start = true;
    let recording = {
        let engine = engine.clone();
        tokio::spawn(async move {
            engine
                .transcribe(&model(), &[piece(7)], &CancellationToken::new())
                .await
        })
    };
    while servers.script.lock().unwrap().starts.is_empty() {
        tokio::task::yield_now().await;
    }
    let live = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.acquire_live(&model()).await.map(|l| l.base_url) })
    };
    let warm = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.warm(&model()).await })
    };
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    assert_eq!(servers.script.lock().unwrap().starts.len(), 1);
    servers.release.notify_one();
    assert_eq!(recording.await.unwrap().unwrap(), ["heard 7 bytes"]);
    assert_eq!(live.await.unwrap().unwrap(), "http://127.0.0.1:1");
    warm.await.unwrap().unwrap();
    assert_eq!(servers.script.lock().unwrap().starts.len(), 1);
}

/// A stop while the engine loads (the model is being removed) ends those who wait for it too:
/// none starts it again on files that are going.
#[tokio::test]
async fn a_stop_while_it_starts_ends_those_who_wait_as_well() {
    let (engine, servers) = engine_with(no_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold_start = true;
    let warm = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.warm(&model()).await })
    };
    while servers.script.lock().unwrap().starts.is_empty() {
        tokio::task::yield_now().await;
    }
    let live = {
        let engine = engine.clone();
        tokio::spawn(async move { engine.acquire_live(&model()).await.map(|l| l.base_url) })
    };
    // The second of these waits for its turn, the first for the start.
    let recordings: Vec<_> = (0..2)
        .map(|_| {
            let engine = engine.clone();
            tokio::spawn(async move {
                engine
                    .transcribe(&model(), &[piece(1)], &CancellationToken::new())
                    .await
            })
        })
        .collect();
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
    engine.stop().await;
    assert_eq!(warm.await.unwrap().unwrap_err().code, "dictate_cancelled");
    assert_eq!(live.await.unwrap().unwrap_err().code, "dictate_cancelled");
    for recording in recordings {
        let ended = recording.await.unwrap();
        assert_eq!(ended.unwrap_err().code, "dictate_cancelled");
    }
    assert_eq!(servers.script.lock().unwrap().starts.len(), 1);
    assert!(!engine.is_loaded());

    // The next use starts it.
    servers.script.lock().unwrap().hold_start = false;
    engine.warm(&model()).await.unwrap();
    assert_eq!(servers.script.lock().unwrap().starts.len(), 2);
}

/// The start is dropped with the request, before any watcher could clear up after it.
#[tokio::test]
async fn a_request_cancelled_while_it_starts_leaves_no_engine_that_seems_loaded() {
    let (engine, servers) = engine_with(no_card());
    let engine = Arc::new(engine);
    servers.script.lock().unwrap().hold_start = true;
    let cancel = CancellationToken::new();
    let asked = {
        let (engine, cancel) = (engine.clone(), cancel.clone());
        tokio::spawn(async move { engine.transcribe(&model(), &[piece(1)], &cancel).await })
    };
    while servers.script.lock().unwrap().starts.is_empty() {
        tokio::task::yield_now().await;
    }
    assert!(engine.is_loaded());
    cancel.cancel();
    assert_eq!(asked.await.unwrap().unwrap_err().code, "dictate_cancelled");
    assert!(!engine.is_loaded());

    // The next use starts it.
    servers.script.lock().unwrap().hold_start = false;
    engine.warm(&model()).await.unwrap();
    assert!(engine.is_loaded());
    assert_eq!(servers.script.lock().unwrap().starts.len(), 2);
}

#[test]
fn a_piece_shows_its_size_never_its_sound() {
    let shown = format!("{:?}", piece(12));
    assert_eq!(shown, "Piece(<12 bytes>, 1.0 s)");
}
