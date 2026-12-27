//! Loopback integration tests for the media door (connect-later.md 4.3, CN3.6).
//!
//! Every endpoint binds strictly to `127.0.0.1`; no LAN packets are ever sent.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use connect::ConnectNode;
use connect::endpoint::BindMode;
use connect::identity::{DeviceId, DeviceKey};
use connect::limits::{ALPN_MEDIA, LinkTimes, MediaTimes, PairLimits};
use connect::link::{self, BoxFuture, HostLinkCallbacks, LinkError};
use connect::media::{
    JobProgress, MEDIA_VERSION, MediaAsk, MediaCaps, MediaClient, MediaError, MediaEvent,
    MediaHost, MediaJob, MediaOutcome, MediaPart, MediaReport, MediaResult, PartBody, PartDecl,
    RefDecl, codes,
};
use connect::pairing::FixedDecider;
use connect::protocol::HostStatus;
use connect::route::Route;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use tokio::sync::{Notify, watch};

/// A link host that is never used (the media door is a separate ALPN).
#[derive(Debug)]
struct QuietLink {
    status_tx: watch::Sender<HostStatus>,
    stop_tx: watch::Sender<u64>,
}

impl QuietLink {
    fn new() -> Self {
        let (status_tx, _) = watch::channel(HostStatus {
            model: None,
            loading: false,
            busy_here: false,
            queue: 0,
            can_load: None,
            addrs: vec![],
            relay: None,
            free_memory_bytes: None,
        });
        let (stop_tx, _) = watch::channel(0u64);
        Self { status_tx, stop_tx }
    }
}

impl HostLinkCallbacks for QuietLink {
    fn host_name(&self) -> String {
        "Gaming PC".into()
    }
    fn is_sharing(&self) -> bool {
        true
    }
    fn current_status(&self) -> HostStatus {
        self.status_tx.borrow().clone()
    }
    fn subscribe_status(&self) -> watch::Receiver<HostStatus> {
        self.status_tx.subscribe()
    }
    fn subscribe_stop(&self) -> watch::Receiver<u64> {
        self.stop_tx.subscribe()
    }
    fn handle_load_request(
        &self,
        _peer: DeviceId,
        _key: String,
    ) -> BoxFuture<'_, (bool, Option<String>)> {
        Box::pin(async { (false, Some("disabled".into())) })
    }
    fn handle_http_stream(
        &self,
        _peer: DeviceId,
        _route: Route,
        _send: SendStream,
        _recv: RecvStream,
    ) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// A host app stand-in: `canUseMine` switch, a gate that holds jobs, and every report.
#[derive(Debug, Default)]
struct FakeHost {
    refuse_all: AtomicBool,
    hold: AtomicBool,
    release: Notify,
    running: AtomicUsize,
    dropped: Arc<AtomicUsize>,
    started: Notify,
    /// Progress steps sent 5 ms apart once a held job is released.
    steps: AtomicUsize,
    reports: Mutex<Vec<MediaReport>>,
    last_job: Mutex<Option<MediaJob>>,
}

/// Counts drops so a test can see the door dropped a cancelled job's future.
struct DropCount(Arc<AtomicUsize>);

impl Drop for DropCount {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl MediaHost for FakeHost {
    fn admit(&self, _peer: DeviceId, ask: &MediaAsk) -> Result<(), String> {
        if self.refuse_all.load(Ordering::SeqCst) {
            return Err(codes::NOT_ALLOWED.into());
        }
        if matches!(ask, MediaAsk::Transcribe { .. }) {
            // The safe default (OD-11f): recordings stay on their own computer.
            return Err(codes::NOT_OFFERED.into());
        }
        Ok(())
    }

    fn run(
        &self,
        job: MediaJob,
        progress: watch::Sender<Option<JobProgress>>,
    ) -> BoxFuture<'_, Result<MediaResult, String>> {
        Box::pin(async move {
            let _guard = DropCount(Arc::clone(&self.dropped));
            self.running.fetch_add(1, Ordering::SeqCst);
            *self.last_job.lock().unwrap() = Some(job.clone());
            self.started.notify_waiters();
            let _ = progress.send(Some(JobProgress {
                progress: Some(0.5),
                ..JobProgress::running()
            }));
            if self.hold.load(Ordering::SeqCst) {
                self.release.notified().await;
            }
            let steps = self.steps.load(Ordering::SeqCst);
            for i in 0..steps {
                let _ = progress.send(Some(JobProgress {
                    progress: Some(i as f32 / steps as f32),
                    ..JobProgress::running()
                }));
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            self.running.fetch_sub(1, Ordering::SeqCst);
            match job.ask {
                MediaAsk::Engines { .. } => {
                    let body = serde_json::to_vec(&serde_json::json!({
                        "studio": [{ "id": "flux-schnell", "name": "FLUX.1 schnell" }],
                        "voices": [{ "id": "kokoro", "name": "Kokoro" }]
                    }))
                    .unwrap();
                    Ok(MediaResult {
                        parts: vec![MediaPart {
                            decl: PartDecl {
                                mime: "application/json".into(),
                                size: body.len() as u64,
                                width: None,
                                height: None,
                                duration_ms: None,
                            },
                            body: PartBody::Bytes(body),
                        }],
                        keep: None,
                    })
                }
                MediaAsk::Studio { .. } => {
                    // Echo the added picture back, reversed, as the "made" picture.
                    let mut out = job
                        .payloads
                        .first()
                        .map(|p| p.bytes.clone())
                        .unwrap_or_default();
                    out.reverse();
                    Ok(MediaResult {
                        parts: vec![MediaPart {
                            decl: PartDecl {
                                mime: "image/png".into(),
                                size: out.len() as u64,
                                width: Some(64),
                                height: Some(64),
                                duration_ms: None,
                            },
                            body: PartBody::Bytes(out),
                        }],
                        keep: None,
                    })
                }
                MediaAsk::Speak { .. } => Err(codes::FAILED.into()),
                MediaAsk::Transcribe { .. } => Err(codes::NOT_OFFERED.into()),
            }
        })
    }

    fn finished(&self, report: MediaReport) {
        self.reports.lock().unwrap().push(report);
    }
}

struct Pair {
    host: ConnectNode,
    guest: ConnectNode,
}

async fn node(key: &DeviceKey) -> ConnectNode {
    ConnectNode::start(
        key,
        BindMode::Loopback(0),
        Arc::new(QuietLink::new()),
        Arc::new(FixedDecider(false)),
        Arc::new(|_| {}),
        None,
        PairLimits::default(),
        LinkTimes::default(),
    )
    .await
    .unwrap()
}

async fn pair(allow: bool) -> Pair {
    let host = node(&DeviceKey::generate()).await;
    let guest = node(&DeviceKey::generate()).await;
    if allow {
        host.gatekeeper().allow_peer(guest.device_id());
        guest.gatekeeper().allow_peer(host.device_id());
    }
    Pair { host, guest }
}

async fn dial(p: &Pair) -> Result<Connection, LinkError> {
    link::dial(
        p.guest.endpoint(),
        p.host.device_id(),
        &p.host.bound_sockets(),
        None,
        ALPN_MEDIA,
        Duration::from_secs(5),
    )
    .await
}

fn client(conn: Connection) -> MediaClient {
    MediaClient::new(conn, MediaCaps::default(), MediaTimes::default())
}

fn studio_ask(size: u64) -> MediaAsk {
    MediaAsk::Studio {
        v: MEDIA_VERSION,
        kind: "picture".into(),
        model: "flux-schnell".into(),
        prompt: "a red bicycle".into(),
        settings: serde_json::json!({ "size": "1024x1024" }),
        refs: vec![RefDecl {
            role: "edit".into(),
            mime: "image/png".into(),
            size,
        }],
    }
}

async fn wait_for_reports(host: &FakeHost, n: usize) -> Vec<MediaReport> {
    for _ in 0..200 {
        let got = host.reports.lock().unwrap().clone();
        if got.len() >= n {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    host.reports.lock().unwrap().clone()
}

#[tokio::test]
async fn an_unpaired_computer_cannot_open_the_media_door() {
    let p = pair(false).await;
    let host = Arc::new(FakeHost::default());
    p.host.media_door().set_host(Some(host.clone()));
    let result = match dial(&p).await {
        Err(_) => Err(()),
        Ok(conn) => client(conn).engines().await.map(|_| ()).map_err(|_| ()),
    };
    assert!(result.is_err(), "an unpaired computer got an answer");
    assert!(host.reports.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_door_without_a_host_offers_nothing() {
    let p = pair(true).await;
    let conn = dial(&p).await.unwrap();
    let err = client(conn).engines().await.unwrap_err();
    assert_eq!(err, MediaError::Refused(codes::NOT_OFFERED.into()));
}

#[tokio::test]
async fn engines_come_back_as_names_and_ids() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let engines = client(conn).engines().await.unwrap();
    assert_eq!(engines["studio"][0]["id"], "flux-schnell");
    assert_eq!(engines["voices"][0]["name"], "Kokoro");
    let text = engines.to_string();
    assert!(
        !text.contains('/') && !text.contains('\\'),
        "a path leaked: {text}"
    );
    let reports = wait_for_reports(&host, 1).await;
    assert_eq!(reports[0].tool, "engines");
    assert_eq!(reports[0].outcome, MediaOutcome::Done);
}

#[tokio::test]
async fn a_refused_computer_gets_not_allowed_and_one_audit_row() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    host.refuse_all.store(true, Ordering::SeqCst);
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let err = client(conn)
        .start(studio_ask(4), vec![vec![1, 2, 3, 4]])
        .await
        .unwrap_err();
    assert_eq!(err, MediaError::Refused(codes::NOT_ALLOWED.into()));
    let reports = wait_for_reports(&host, 1).await;
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].tool, "studio");
    assert_eq!(
        reports[0].outcome,
        MediaOutcome::Refused(codes::NOT_ALLOWED.into())
    );
    assert_eq!(
        reports[0].bytes_in, 0,
        "payload bytes were read after a refusal"
    );
}

#[tokio::test]
async fn recordings_stay_on_their_own_computer() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let ask = MediaAsk::Transcribe {
        v: MEDIA_VERSION,
        kind: "audio/wav".into(),
        size: 8,
    };
    let err = client(conn).start(ask, vec![vec![0; 8]]).await.unwrap_err();
    assert_eq!(err, MediaError::Refused(codes::NOT_OFFERED.into()));
}

#[tokio::test]
async fn a_studio_job_carries_its_picture_both_ways() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let picture: Vec<u8> = (0u8..=200).collect();
    let mut job = client(conn)
        .start(studio_ask(picture.len() as u64), vec![picture.clone()])
        .await
        .unwrap();
    let parts = loop {
        match job.next().await.unwrap() {
            MediaEvent::Progress(p) => assert!(p.progress.unwrap_or(0.0) <= 1.0),
            MediaEvent::Result(parts) => break parts,
        }
    };
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].mime, "image/png");
    let bytes = job.read_part(&parts[0]).await.unwrap();
    job.expect_end().await.unwrap();
    let mut expected = picture.clone();
    expected.reverse();
    assert_eq!(bytes, expected);

    let seen = host.last_job.lock().unwrap().clone().unwrap();
    assert_eq!(seen.payloads[0].bytes, picture);
    assert_eq!(seen.peer, p.guest.device_id());
    assert_eq!(seen.route, Route::Lan);
    let reports = wait_for_reports(&host, 1).await;
    assert_eq!(reports[0].outcome, MediaOutcome::Done);
    assert_eq!(reports[0].bytes_in, picture.len() as u64);
    assert_eq!(reports[0].bytes_out, picture.len() as u64);
}

#[tokio::test]
async fn an_oversized_ask_is_refused_before_a_byte_is_sent() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let huge = MediaCaps::default().picture + 1;
    let err = client(conn)
        .start(studio_ask(huge), vec![Vec::new()])
        .await
        .unwrap_err();
    assert_eq!(err, MediaError::Refused(codes::TOO_LARGE.into()));
    assert_eq!(host.running.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_fifth_job_from_one_computer_is_busy() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    host.hold.store(true, Ordering::SeqCst);
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let c = client(conn);
    // The transport allows 4 streams per connection; the door allows 4 jobs per computer.
    // Use a second connection for the fifth so the door's own limit answers it.
    let mut held = Vec::new();
    for _ in 0..4 {
        held.push(c.start(studio_ask(2), vec![vec![9, 9]]).await.unwrap());
    }
    let conn2 = dial(&p).await.unwrap();
    let err = client(conn2)
        .start(studio_ask(2), vec![vec![9, 9]])
        .await
        .unwrap_err();
    assert_eq!(err, MediaError::Refused(codes::BUSY.into()));
    host.release.notify_waiters();
    drop(held);
}

/// Progress goes out at most once a second, also right after the job was quiet for a while.
#[tokio::test]
async fn a_burst_of_progress_after_a_quiet_stretch_is_still_throttled() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    host.hold.store(true, Ordering::SeqCst);
    host.steps.store(40, Ordering::SeqCst);
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let c = client(conn);
    let mut job = c.start(studio_ask(2), vec![vec![1, 2]]).await.unwrap();
    // The progress before the quiet stretch.
    assert!(matches!(job.next().await, Ok(MediaEvent::Progress(_))));
    tokio::time::sleep(Duration::from_millis(4200)).await;
    let released = std::time::Instant::now();
    host.release.notify_one();
    let mut sent = 0;
    while let MediaEvent::Progress(_) = job.next().await.unwrap() {
        sent += 1;
    }
    let allowed = 1 + released.elapsed().as_secs();
    assert!(sent <= allowed, "{sent} progress frames, {allowed} allowed");
}

#[tokio::test]
async fn stopping_a_job_cancels_it_on_the_host() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    host.hold.store(true, Ordering::SeqCst);
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let started = host.started.notified();
    let c = client(conn);
    let job = c.start(studio_ask(2), vec![vec![1, 2]]).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), started)
        .await
        .unwrap();
    job.cancel();
    let reports = wait_for_reports(&host, 1).await;
    assert_eq!(reports[0].outcome, MediaOutcome::Cancelled);
    for _ in 0..200 {
        if host.dropped.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        host.dropped.load(Ordering::SeqCst),
        1,
        "the job kept running"
    );
}

#[tokio::test]
async fn closing_the_connection_cancels_every_job() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    host.hold.store(true, Ordering::SeqCst);
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    let started = host.started.notified();
    let _job = client(conn.clone())
        .start(studio_ask(2), vec![vec![1, 2]])
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), started)
        .await
        .unwrap();
    conn.close(0u32.into(), b"stop");
    let reports = wait_for_reports(&host, 1).await;
    for _ in 0..200 {
        if host.dropped.load(Ordering::SeqCst) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(host.dropped.load(Ordering::SeqCst), 1);
    assert_eq!(
        reports.len(),
        1,
        "a job cut off by a closed connection left no audit row"
    );
    assert_eq!(reports[0].outcome, MediaOutcome::Cancelled);
}

#[tokio::test]
async fn a_silent_stream_is_dropped_after_the_first_frame_time() {
    let p = pair(true).await;
    let host = Arc::new(FakeHost::default());
    p.host.media_door().set_host(Some(host.clone()));
    let conn = dial(&p).await.unwrap();
    // Open a stream and say nothing: the door gives up after its first-frame time (10 s by
    // default); the guest sees the stream reset well before its own 60 s silence limit.
    let (mut send, mut recv) = conn.open_bi().await.unwrap();
    send.write_all(&[0, 0]).await.unwrap(); // half a length prefix, then nothing
    let ended = tokio::time::timeout(
        MediaTimes::default().first_frame + Duration::from_secs(5),
        recv.read_to_end(1024),
    )
    .await
    .expect("the door kept a silent stream open");
    assert!(ended.is_err() || ended.unwrap().is_empty());
    assert_eq!(host.running.load(Ordering::SeqCst), 0);
}
