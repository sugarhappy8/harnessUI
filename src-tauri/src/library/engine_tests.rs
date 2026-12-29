//! The library engine with fakes: no process, no card, no network.

use std::sync::atomic::{AtomicU32, Ordering};

use tokio::sync::Notify;

use super::*;
use crate::voice::engine::CardNow;

/// Which step of the fake waits for `release` (once).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Nothing,
    Card,
    Start,
    Embed,
}

struct Fake {
    hold: StdMutex<Hold>,
    /// Told when the held step is reached.
    reached: Notify,
    release: Notify,
    /// Each start's placement, in order.
    starts: StdMutex<Vec<bool>>,
    embeds: AtomicU32,
    /// This many embeds fail as a server that went away does.
    broken: AtomicU32,
    /// Servers stopped, or dropped.
    ends: Arc<AtomicU32>,
}

impl Fake {
    fn new(hold: Hold) -> Arc<Self> {
        Arc::new(Self {
            hold: StdMutex::new(hold),
            reached: Notify::new(),
            release: Notify::new(),
            starts: StdMutex::default(),
            embeds: AtomicU32::new(0),
            broken: AtomicU32::new(0),
            ends: Arc::default(),
        })
    }

    async fn step(&self, step: Hold) {
        {
            let mut hold = self.hold.lock().unwrap();
            if *hold != step {
                return;
            }
            *hold = Hold::Nothing;
        }
        self.reached.notify_one();
        self.release.notified().await;
    }

    fn starts(&self) -> Vec<bool> {
        self.starts.lock().unwrap().clone()
    }
}

struct FakeServer(Arc<AtomicU32>);

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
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
        std::future::pending().await
    }
    fn last_lines(&self) -> String {
        String::new()
    }
    async fn stop(self: Box<Self>) {}
}

#[async_trait]
impl LibraryServers for Fake {
    async fn start(&self, launch: &LibraryLaunch) -> AppResult<Box<dyn Server>> {
        self.starts.lock().unwrap().push(launch.on_card);
        self.step(Hold::Start).await;
        Ok(Box::new(FakeServer(self.ends.clone())))
    }

    async fn embed(
        &self,
        _base_url: &str,
        _api_key: &str,
        texts: &[String],
        _timeout: Duration,
    ) -> Result<Vec<Vec<f32>>, EmbedError> {
        self.embeds.fetch_add(1, Ordering::SeqCst);
        self.step(Hold::Embed).await;
        let left = self.broken.load(Ordering::SeqCst);
        if left > 0 {
            self.broken.store(left - 1, Ordering::SeqCst);
            return Err(EmbedError::Transport("connection reset".into()));
        }
        Ok(vec![vec![1.0]; texts.len()])
    }

    async fn rerank(
        &self,
        _base_url: &str,
        _api_key: &str,
        _query: &str,
        docs: &[String],
        _timeout: Duration,
    ) -> Result<Vec<(usize, f32)>, EmbedError> {
        Ok((0..docs.len()).map(|i| (i, 1.0)).collect())
    }
}

/// A card with room for the model.
#[async_trait]
impl Card for Fake {
    async fn now(&self) -> CardNow {
        self.step(Hold::Card).await;
        CardNow {
            free_bytes: Some(64 << 30),
            chat_on_card: false,
            studio_working: false,
        }
    }
}

fn engine(fake: &Arc<Fake>) -> Arc<LibraryEngine> {
    Arc::new(LibraryEngine::new(
        LibraryRole::Embed,
        fake.clone(),
        fake.clone(),
        Arc::new(app_clock()),
    ))
}

/// One request for `engine`, on its own task.
fn ask(
    engine: &Arc<LibraryEngine>,
) -> tokio::task::JoinHandle<Result<Vec<Vec<f32>>, EmbedCallError>> {
    let engine = Arc::clone(engine);
    let model = InstalledEmbedModel {
        catalog_id: "embed".into(),
        name: "Embed".into(),
        path: "embed.gguf".into(),
        size: 1_000,
        sha256: "a".repeat(64),
        dims: 1,
        pooling: None,
        query_prefix: String::new(),
        passage_prefix: String::new(),
        max_tokens: 512,
        licence_id: "mit".into(),
        dev: false,
    };
    tokio::spawn(async move { engine.embed_batch(&model, &["text".to_owned()]).await })
}

#[tokio::test]
async fn a_stop_ends_a_request_at_any_step_and_starts_nothing_after_it() {
    for (hold, started) in [(Hold::Card, 0), (Hold::Start, 1), (Hold::Embed, 1)] {
        let fake = Fake::new(hold);
        let engine = engine(&fake);
        let asked = ask(&engine);
        fake.reached.notified().await;
        engine.stop().await;
        fake.release.notify_one();
        assert_eq!(asked.await.unwrap(), Err(EmbedCallError::Stopped));
        assert_eq!(fake.starts().len(), started);
        assert!(engine.shared.state().slot.is_none());
        // It starts again at its next use.
        assert!(ask(&engine).await.unwrap().is_ok());
        assert_eq!(fake.starts().len(), started + 1);
    }
}

#[tokio::test]
async fn nothing_starts_while_starts_are_held() {
    let fake = Fake::new(Hold::Nothing);
    let engine = engine(&fake);
    let held = engine.hold_starts();
    assert_eq!(ask(&engine).await.unwrap(), Err(EmbedCallError::Stopped));
    assert!(fake.starts().is_empty());
    drop(held);
    assert!(ask(&engine).await.unwrap().is_ok());
    engine.hold_starts_for_good();
    engine.stop().await;
    assert_eq!(ask(&engine).await.unwrap(), Err(EmbedCallError::Stopped));
    assert_eq!(fake.starts().len(), 1);
}

/// A chat model's load leaves nothing of the library on the card when `stop_if_on_card`
/// returns, whatever the engine was doing, and the request is placed afresh.
#[tokio::test]
async fn it_leaves_the_card_while_it_reads_it_starts_or_answers() {
    for (hold, started) in [(Hold::Card, 0), (Hold::Start, 1), (Hold::Embed, 1)] {
        let fake = Fake::new(hold);
        let engine = engine(&fake);
        let asked = ask(&engine);
        fake.reached.notified().await;
        // The next step waits too, so the state right after giving way can be looked at.
        *fake.hold.lock().unwrap() = if hold == Hold::Card {
            Hold::Nothing
        } else {
            Hold::Card
        };
        engine.stop_if_on_card().await;
        assert!(engine.shared.state().slot.is_none());
        assert_eq!(fake.starts().len(), started);
        fake.release.notify_one();
        if hold != Hold::Card {
            fake.reached.notified().await;
            fake.release.notify_one();
        }
        assert!(asked.await.unwrap().is_ok());
        assert_eq!(fake.starts().len(), started + 1);
    }
}

#[tokio::test]
async fn a_request_that_keeps_giving_way_runs_on_the_processor() {
    let fake = Fake::new(Hold::Start);
    let engine = engine(&fake);
    let asked = ask(&engine);
    for _ in 0..GIVE_WAY_RETRIES {
        fake.reached.notified().await;
        *fake.hold.lock().unwrap() = Hold::Start;
        engine.stop_if_on_card().await;
    }
    // Starting on the processor, it is left alone.
    fake.reached.notified().await;
    engine.stop_if_on_card().await;
    fake.release.notify_one();
    assert!(asked.await.unwrap().is_ok());
    assert_eq!(fake.starts(), [true, true, true, false]);
}

#[tokio::test]
async fn a_server_that_went_away_is_started_again_once() {
    let fake = Fake::new(Hold::Nothing);
    let engine = engine(&fake);
    fake.broken.store(1, Ordering::SeqCst);
    assert!(ask(&engine).await.unwrap().is_ok());
    assert_eq!(fake.starts().len(), 2);
    assert_eq!(fake.ends.load(Ordering::SeqCst), 1);
    fake.broken.store(2, Ordering::SeqCst);
    assert!(matches!(
        ask(&engine).await.unwrap(),
        Err(EmbedCallError::Failed(_))
    ));
    assert_eq!(fake.starts().len(), 3);
    assert_eq!(fake.embeds.load(Ordering::SeqCst), 4);
}

/// A start that fails is told apart from a request that does: it says nothing about the texts.
#[tokio::test]
async fn a_failed_start_is_not_the_texts_fault() {
    struct NoStart;
    #[async_trait]
    impl LibraryServers for NoStart {
        async fn start(&self, _launch: &LibraryLaunch) -> AppResult<Box<dyn Server>> {
            Err(engine_err("no memory"))
        }
        async fn embed(
            &self,
            _base_url: &str,
            _api_key: &str,
            _texts: &[String],
            _timeout: Duration,
        ) -> Result<Vec<Vec<f32>>, EmbedError> {
            unreachable!("nothing started")
        }
        async fn rerank(
            &self,
            _base_url: &str,
            _api_key: &str,
            _query: &str,
            _docs: &[String],
            _timeout: Duration,
        ) -> Result<Vec<(usize, f32)>, EmbedError> {
            unreachable!("nothing started")
        }
    }
    let engine = Arc::new(LibraryEngine::new(
        LibraryRole::Embed,
        Arc::new(NoStart),
        Fake::new(Hold::Nothing),
        Arc::new(app_clock()),
    ));
    assert!(matches!(
        ask(&engine).await.unwrap(),
        Err(EmbedCallError::CannotStart(_))
    ));
}

/// The starts are held before the engines are stopped, and kept held to the end of the
/// install: a failed one lets go of them, and the queue goes on.
#[test]
fn installing_an_update_and_restoring_hold_the_library_and_do_not_end_its_queue() {
    for (source, command) in [
        (
            include_str!("../updates.rs"),
            "pub async fn install_update(",
        ),
        (
            include_str!("../backup/restore.rs"),
            "pub async fn backup_restore(",
        ),
    ] {
        let source = source.replace("\r\n", "\n");
        let body = source.split_once(command).unwrap().1;
        let body = body.split_once("\n}\n").unwrap().0;
        let held = body
            .find("let _library_held = crate::library::hold_starts(&app);")
            .expect("the starts are held");
        let stop = body.find("crate::library::stop(&app).await;").unwrap();
        assert!(held < stop);
        assert!(!body.contains("library::stop_all"));
    }
}
