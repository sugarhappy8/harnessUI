//! Background library indexing queue and rescan scheduler (0.6.5 C1.5d).
//!
//! One background task serves every library:
//! - Pauses when `library.paused` is true, when no model is installed (`needsModel`), or while
//!   `BusyCounter` says the chat model is busy (`waitingForReply`).
//! - Rebuilds a library's passages if the installed embedding model id changed.
//! - Reads pending files, splits into passages, embeds 16 at a time, halves overlong passages
//!   up to 3 times (`EmbedCallError::InputTooLong`), marks `Failed` after 2 engine failures,
//!   skips with `Full` past 100,000 passages, and writes passages + ready mark atomically.
//! - Runs `optimize_library_text_index()` once when idle after deletions or replacements.
//! - Rate-limits progress callbacks to at most 4 events per second.
//! - Rescans at 30 s after startup, every 30 min, when stale (>1 min on Library open, >10 min
//!   before search), and on manual `rescan_now()`.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use runtime::EMBED_BATCH_MAX;
use store::{LibraryDocKind, LibraryDocState, LibrarySkipReason, NewLibraryChunk};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::index::{
    EmbedCallError, Embedder, Generations, chunk_document, format_passage_for_embed, quantize_i8,
};
use super::read::{MAX_SCAN_FILES, ReadOutcome, Reader};
use super::{LIBRARY_PAUSED_KEY, LibraryChangedEvent, LibraryState, MAX_PASSAGES_PER_LIBRARY};
use crate::state::BusyCounter;

/// Startup delay before the first automatic scan.
pub const STARTUP_RESCAN_DELAY: Duration = Duration::from_secs(30);
/// Periodic automatic rescan interval.
pub const PERIODIC_RESCAN_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// Minimum interval between progress events (at most 4/second).
const PROGRESS_MIN_INTERVAL: Duration = Duration::from_millis(250);
/// Maximum times an overlong passage is halved before being dropped.
const MAX_HALVINGS: u32 = 3;
/// Maximum engine failures per document before marking it `Failed`.
const MAX_DOC_TRIES: u32 = 2;

/// Snapshot of queue state exposed to `library_status`.
#[derive(Debug, Clone)]
pub struct QueueProgress {
    pub state: LibraryState,
    pub done: u64,
    pub total: u64,
    pub last_checked_at: Option<i64>,
    pub missing_folders: HashSet<i64>,
}

impl Default for QueueProgress {
    fn default() -> Self {
        Self {
            state: LibraryState::Idle,
            done: 0,
            total: 0,
            last_checked_at: None,
            missing_folders: HashSet::new(),
        }
    }
}

struct Inner {
    progress: Mutex<QueueProgress>,
    pending_rescan: Mutex<bool>,
    dirty_fts: Mutex<bool>,
    last_emit: Mutex<Option<Instant>>,
    wake: Notify,
    stop: CancellationToken,
}

/// Handle to the background library queue managed as Tauri state.
pub struct Queue {
    inner: Arc<Inner>,
    on_progress: Arc<dyn Fn(LibraryChangedEvent) + Send + Sync>,
}

impl Queue {
    /// Spawns the background worker task and returns its handle.
    pub fn start(
        store: store::Store,
        reader: Arc<dyn Reader>,
        embedder: Arc<dyn Embedder>,
        generations: Arc<Generations>,
        busy: Arc<BusyCounter>,
        on_progress: Arc<dyn Fn(LibraryChangedEvent) + Send + Sync>,
        with_timers: bool,
    ) -> Arc<Self> {
        let inner = Arc::new(Inner {
            progress: Mutex::new(QueueProgress::default()),
            pending_rescan: Mutex::new(false),
            dirty_fts: Mutex::new(false),
            last_emit: Mutex::new(None),
            wake: Notify::new(),
            stop: CancellationToken::new(),
        });
        let queue = Arc::new(Self {
            inner: inner.clone(),
            on_progress: on_progress.clone(),
        });

        let worker_queue = queue.clone();
        let fut = async move {
            worker_loop(
                worker_queue,
                store,
                reader,
                embedder,
                generations,
                busy,
                with_timers,
            )
            .await;
        };
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(fut);
        } else {
            tauri::async_runtime::spawn(fut);
        }

        queue
    }

    #[cfg(test)]
    pub(crate) fn new_unspawned() -> Arc<Self> {
        Arc::new(Self {
            inner: Arc::new(Inner {
                progress: Mutex::new(QueueProgress::default()),
                pending_rescan: Mutex::new(false),
                dirty_fts: Mutex::new(false),
                last_emit: Mutex::new(None),
                wake: Notify::new(),
                stop: CancellationToken::new(),
            }),
            on_progress: Arc::new(|_| {}),
        })
    }

    /// Wakes the worker loop to inspect pending work or pause changes.
    pub fn wake(&self) {
        self.inner.wake.notify_one();
    }

    /// Schedules an immediate rescan across all libraries (non-blocking).
    pub fn rescan_now(&self) {
        if let Ok(mut flag) = self.inner.pending_rescan.lock() {
            *flag = true;
        }
        self.wake();
    }

    /// Schedules a rescan if the last completed scan is older than `age` (or never ran).
    pub fn rescan_if_older(&self, age: Duration) {
        let now = now_ms();
        let stale = self
            .inner
            .progress
            .lock()
            .map(|p| match p.last_checked_at {
                None => true,
                Some(ts) => now.saturating_sub(ts) >= age.as_millis() as i64,
            })
            .unwrap_or(true);
        if stale {
            self.rescan_now();
        }
    }

    /// Marks that passages were deleted or replaced so the FTS5 index will optimize when idle.
    pub fn mark_fts_dirty(&self) {
        if let Ok(mut dirty) = self.inner.dirty_fts.lock() {
            *dirty = true;
        }
        self.wake();
    }

    /// Current progress snapshot.
    pub fn progress(&self) -> QueueProgress {
        self.inner
            .progress
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default()
    }

    /// Stops the background task cleanly.
    pub fn shutdown(&self) {
        self.inner.stop.cancel();
        self.wake();
    }

    fn update_progress(&self, state: LibraryState, done: u64, total: u64, force_emit: bool) {
        let changed = {
            let Ok(mut p) = self.inner.progress.lock() else {
                return;
            };
            let diff = p.state != state || p.done != done || p.total != total;
            p.state = state;
            p.done = done;
            p.total = total;
            diff
        };
        if !changed && !force_emit {
            return;
        }
        let allow = {
            let Ok(mut last) = self.inner.last_emit.lock() else {
                return;
            };
            let now = Instant::now();
            if force_emit
                || last
                    .map(|t| now.duration_since(t) >= PROGRESS_MIN_INTERVAL)
                    .unwrap_or(true)
            {
                *last = Some(now);
                true
            } else {
                false
            }
        };
        if allow {
            (self.on_progress)(LibraryChangedEvent { state, done, total });
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

async fn is_paused(store: &store::Store) -> bool {
    store
        .get_setting::<bool>(LIBRARY_PAUSED_KEY)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

async fn total_counts(store: &store::Store) -> (u64, u64) {
    let Ok(libs) = store.list_libraries().await else {
        return (0, 0);
    };
    let mut done = 0u64;
    let mut pending = 0u64;
    for lib in libs {
        if let Ok(counts) = store.library_counts(lib.id).await {
            for f in counts.folders {
                done += f.ready + f.skipped + f.failed;
                pending += f.pending;
            }
        }
    }
    (done, done + pending)
}

/// Runs one rescan pass across every library folder and updates `library_docs`.
pub async fn run_rescan_once(
    store: &store::Store,
    reader: &dyn Reader,
    generations: &Generations,
    queue: &Queue,
) {
    let Ok(folders) = store.all_library_folders().await else {
        return;
    };
    let mut missing = HashSet::new();
    let mut budget = MAX_SCAN_FILES;
    let mut any_deleted = false;
    let mut total_scanned = 0usize;

    for folder in &folders {
        if queue.inner.stop.is_cancelled() {
            return;
        }
        let report = reader.scan(Path::new(&folder.path), budget).await;
        if report.root_missing {
            missing.insert(folder.id);
            continue;
        }
        budget = budget.saturating_sub(report.files.len());
        total_scanned += report.files.len();

        let mut seen = Vec::with_capacity(report.files.len());
        for f in report.files {
            seen.push(f.rel_path.clone());
            let _ = store
                .upsert_library_doc(
                    folder.id,
                    f.rel_path,
                    f.kind,
                    f.size_bytes,
                    f.mtime_ms,
                    f.online_only,
                )
                .await;
        }

        // Only prune files under directories that were actually listed.
        if !report.listed_dirs.is_empty()
            && let Ok(deleted) = store
                .delete_missing_library_docs(folder.id, report.listed_dirs, seen)
                .await
            && deleted > 0
        {
            any_deleted = true;
            generations.bump(folder.library_id);
        }
        let _ = store.mark_folder_scanned(folder.id, now_ms()).await;
    }

    if let Ok(mut p) = queue.inner.progress.lock() {
        p.missing_folders = missing;
        p.last_checked_at = Some(now_ms());
    }
    if any_deleted {
        queue.mark_fts_dirty();
    }
    tracing::info!(
        folders = folders.len(),
        files = total_scanned,
        "library folder scan finished"
    );
}

/// Processes at most one pending document (useful for unit tests and the background loop).
/// Returns `Ok(true)` if a document was processed, `Ok(false)` if idle/waiting/paused.
pub async fn process_one_pending(
    store: &store::Store,
    reader: &dyn Reader,
    embedder: &dyn Embedder,
    generations: &Generations,
    busy: &Arc<BusyCounter>,
    queue: &Queue,
) -> bool {
    let (done, total) = total_counts(store).await;
    if is_paused(store).await {
        queue.update_progress(LibraryState::Paused, done, total, true);
        return false;
    }

    let Some(model) = embedder.model_info().await else {
        queue.update_progress(LibraryState::NeedsModel, done, total, true);
        return false;
    };

    // If any library has vectors from a different model, clear them so they rebuild cleanly.
    if let Ok(libs) = store.list_libraries().await {
        for lib in libs {
            if let Some(prev_model) = lib.model_id.as_deref()
                && prev_model != model.id
                && store.clear_library_passages(lib.id).await.is_ok()
            {
                generations.bump(lib.id);
                queue.mark_fts_dirty();
                tracing::info!(
                    library_id = lib.id,
                    "cleared library passages after model change"
                );
            }
        }
    }

    let Ok(pending) = store.pending_library_docs(1).await else {
        return false;
    };
    let Some(doc) = pending.into_iter().next() else {
        // Nothing left to read: run FTS5 optimize once if passages changed/deleted.
        let need_opt = queue
            .inner
            .dirty_fts
            .lock()
            .map(|mut d| {
                let was = *d;
                *d = false;
                was
            })
            .unwrap_or(false);
        if need_opt {
            let _ = store.optimize_library_text_index().await;
        }
        queue.update_progress(LibraryState::Idle, done, total, true);
        return false;
    };

    queue.update_progress(LibraryState::Reading, done, total, false);

    // Read document text.
    let outcome = reader
        .read_doc(
            Path::new(&doc.folder_path),
            &doc.rel_path,
            doc.kind,
            doc.size_bytes,
        )
        .await;
    let (text, paginated) = match outcome {
        ReadOutcome::Text { text, paginated } => (text, paginated),
        ReadOutcome::Skip(reason) => {
            let _ = store
                .mark_library_doc(doc.doc_id, LibraryDocState::Skipped, Some(reason))
                .await;
            let (d, t) = total_counts(store).await;
            queue.update_progress(LibraryState::Reading, d, t, false);
            return true;
        }
    };

    let is_markdown = doc.kind == LibraryDocKind::Md;
    let passages = chunk_document(&text, paginated, is_markdown);

    // Check 100,000-passage cap before embedding.
    let existing_passages = store
        .library_counts(doc.library_id)
        .await
        .map(|c| c.passages)
        .unwrap_or(0);
    if existing_passages.saturating_add(passages.len() as u64) > MAX_PASSAGES_PER_LIBRARY {
        let _ = store
            .mark_library_doc(
                doc.doc_id,
                LibraryDocState::Skipped,
                Some(LibrarySkipReason::Full),
            )
            .await;
        return true;
    }

    let file_name = Path::new(&doc.rel_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut chunks = Vec::with_capacity(passages.len());
    let mut learned_dims: Option<u32> = (model.dims > 0).then_some(model.dims);

    // Embed 16 passages at a time, yielding whenever chat is busy or queue is paused.
    for batch in passages.chunks(EMBED_BATCH_MAX) {
        loop {
            if queue.inner.stop.is_cancelled() {
                return false;
            }
            if is_paused(store).await {
                let (d, t) = total_counts(store).await;
                queue.update_progress(LibraryState::Paused, d, t, true);
                return false;
            }
            if busy.is_busy() {
                let (d, t) = total_counts(store).await;
                queue.update_progress(LibraryState::WaitingForReply, d, t, true);
                tokio::select! {
                    () = busy.wait_idle() => {}
                    () = queue.inner.stop.cancelled() => return false,
                }
                continue;
            }
            break;
        }

        let inputs: Vec<String> = batch
            .iter()
            .map(|p| format_passage_for_embed(&model.passage_prefix, &file_name, &p.text))
            .collect();

        match embedder.embed(&inputs).await {
            Ok(vectors) if vectors.len() == batch.len() => {
                for (p, v) in batch.iter().zip(vectors) {
                    if learned_dims.is_none() && !v.is_empty() {
                        learned_dims = Some(v.len() as u32);
                    }
                    chunks.push(NewLibraryChunk {
                        ordinal: p.ordinal,
                        page: p.page,
                        text: p.text.clone(),
                        vector: quantize_i8(&v),
                    });
                }
            }
            Err(EmbedCallError::InputTooLong) => {
                // Embed passages one by one, halving any overlong passage up to 3 times.
                for p in batch {
                    match embed_with_halving(embedder, &model.passage_prefix, &file_name, &p.text)
                        .await
                    {
                        Ok(Some(vec)) => {
                            if learned_dims.is_none() && !vec.is_empty() {
                                learned_dims = Some(vec.len() as u32);
                            }
                            chunks.push(NewLibraryChunk {
                                ordinal: p.ordinal,
                                page: p.page,
                                text: p.text.clone(),
                                vector: quantize_i8(&vec),
                            });
                        }
                        Ok(None) => {
                            // Still too long after 3 halvings -> drop this passage.
                        }
                        Err(EmbedCallError::NoModel) => {
                            let (d, t) = total_counts(store).await;
                            queue.update_progress(LibraryState::NeedsModel, d, t, true);
                            return false;
                        }
                        Err(_) => {
                            record_doc_failure(store, doc.doc_id).await;
                            return true;
                        }
                    }
                }
            }
            Err(EmbedCallError::NoModel) => {
                let (d, t) = total_counts(store).await;
                queue.update_progress(LibraryState::NeedsModel, d, t, true);
                return false;
            }
            Err(_) | Ok(_) => {
                record_doc_failure(store, doc.doc_id).await;
                return true;
            }
        }
    }

    // Store library's model_id and dims on first passages.
    if let Ok(Some(lib)) = store.get_library(doc.library_id).await
        && lib.model_id.is_none()
        && let Some(dims) = learned_dims
    {
        let _ = store
            .set_library_model(doc.library_id, Some(model.id.clone()), Some(dims))
            .await;
    }

    if store
        .replace_library_chunks(doc.doc_id, chunks, doc.size_bytes, doc.mtime_ms)
        .await
        .is_ok()
    {
        generations.bump(doc.library_id);
        queue.mark_fts_dirty();
    }
    let (d, t) = total_counts(store).await;
    queue.update_progress(LibraryState::Reading, d, t, false);
    true
}

/// Halves an overlong passage up to `MAX_HALVINGS` times; returns `Ok(None)` if still too long.
async fn embed_with_halving(
    embedder: &dyn Embedder,
    prefix: &str,
    file_name: &str,
    text: &str,
) -> Result<Option<Vec<f32>>, EmbedCallError> {
    let mut current = text.to_owned();
    for attempt in 0..=MAX_HALVINGS {
        let input = vec![format_passage_for_embed(prefix, file_name, &current)];
        match embedder.embed(&input).await {
            Ok(mut vecs) => return Ok(vecs.pop()),
            Err(EmbedCallError::InputTooLong) if attempt < MAX_HALVINGS => {
                let chars: usize = current.chars().count();
                let half = (chars / 2).max(1);
                if half == chars {
                    return Ok(None);
                }
                current = current.chars().take(half).collect();
            }
            Err(EmbedCallError::InputTooLong) => return Ok(None),
            Err(e) => return Err(e),
        }
    }
    Ok(None)
}

async fn record_doc_failure(store: &store::Store, doc_id: i64) {
    let tries = store
        .bump_library_doc_tries(doc_id)
        .await
        .unwrap_or(MAX_DOC_TRIES);
    if tries >= MAX_DOC_TRIES {
        let _ = store
            .mark_library_doc(doc_id, LibraryDocState::Failed, None)
            .await;
        tracing::warn!(
            doc_id,
            tries,
            "library document marked failed after retries"
        );
    }
}

async fn worker_loop(
    queue: Arc<Queue>,
    store: store::Store,
    reader: Arc<dyn Reader>,
    embedder: Arc<dyn Embedder>,
    generations: Arc<Generations>,
    busy: Arc<BusyCounter>,
    with_timers: bool,
) {
    if with_timers {
        tokio::select! {
            () = tokio::time::sleep(STARTUP_RESCAN_DELAY) => {
                queue.rescan_now();
            }
            () = queue.inner.wake.notified() => {}
            () = queue.inner.stop.cancelled() => return,
        }
    }

    let mut next_periodic = Instant::now() + PERIODIC_RESCAN_INTERVAL;

    loop {
        if queue.inner.stop.is_cancelled() {
            return;
        }

        let do_rescan = queue
            .inner
            .pending_rescan
            .lock()
            .map(|mut flag| {
                let v = *flag;
                *flag = false;
                v
            })
            .unwrap_or(false);

        if do_rescan {
            run_rescan_once(&store, reader.as_ref(), &generations, &queue).await;
            next_periodic = Instant::now() + PERIODIC_RESCAN_INTERVAL;
        }

        if process_one_pending(
            &store,
            reader.as_ref(),
            embedder.as_ref(),
            &generations,
            &busy,
            &queue,
        )
        .await
        {
            continue;
        }

        // Wait until woken, periodic rescan due, or cancelled.
        if with_timers {
            let wait = next_periodic.saturating_duration_since(Instant::now());
            tokio::select! {
                () = queue.inner.stop.cancelled() => return,
                () = queue.inner.wake.notified() => {}
                () = tokio::time::sleep(wait) => {
                    queue.rescan_now();
                }
            }
        } else {
            tokio::select! {
                () = queue.inner.stop.cancelled() => return,
                () = queue.inner.wake.notified() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::index::EmbedModelInfo;
    use super::super::read::ScanReport;
    use super::*;
    use async_trait::async_trait;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use store::DEFAULT_LIBRARY_ID;

    struct FakeReader {
        text: String,
    }

    #[async_trait]
    impl Reader for FakeReader {
        async fn scan(&self, _root: &Path, _remaining: usize) -> ScanReport {
            ScanReport::default()
        }
        async fn read_doc(
            &self,
            _root: &Path,
            _rel: &str,
            _kind: LibraryDocKind,
            _size: u64,
        ) -> ReadOutcome {
            ReadOutcome::Text {
                text: self.text.clone(),
                paginated: false,
            }
        }
    }

    struct HalvingEmbedder {
        max_len: usize,
        calls: AtomicUsize,
    }

    #[async_trait]
    impl Embedder for HalvingEmbedder {
        async fn model_info(&self) -> Option<EmbedModelInfo> {
            Some(EmbedModelInfo {
                id: "m1".into(),
                dims: 32,
                query_prefix: String::new(),
                passage_prefix: String::new(),
                max_tokens: 512,
            })
        }
        async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            if texts.iter().any(|t| t.chars().count() > self.max_len) {
                return Err(EmbedCallError::InputTooLong);
            }
            let mut v = vec![0.0_f32; 32];
            v[0] = 1.0;
            Ok(vec![v; texts.len()])
        }
    }

    struct FailingEmbedder;

    #[async_trait]
    impl Embedder for FailingEmbedder {
        async fn model_info(&self) -> Option<EmbedModelInfo> {
            Some(EmbedModelInfo {
                id: "m1".into(),
                dims: 32,
                query_prefix: String::new(),
                passage_prefix: String::new(),
                max_tokens: 512,
            })
        }
        async fn embed(&self, _texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedCallError> {
            Err(EmbedCallError::Failed("boom".into()))
        }
    }

    #[tokio::test]
    async fn an_overlong_passage_is_embedded_by_its_first_part() {
        let store = store::Store::open_in_memory().unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/tmp/lib".into())
            .await
            .unwrap();
        store
            .upsert_library_doc(f.id, "long.txt".into(), LibraryDocKind::Txt, 500, 1, false)
            .await
            .unwrap();
        let reader = Arc::new(FakeReader {
            text: "word ".repeat(80), // 400 chars
        });
        let embedder = Arc::new(HalvingEmbedder {
            max_len: 160,
            calls: AtomicUsize::new(0),
        });
        let gens = Arc::new(Generations::new());
        let busy = Arc::new(BusyCounter::default());
        let queue = Queue::new_unspawned();

        assert!(
            process_one_pending(
                &store,
                reader.as_ref(),
                embedder.as_ref(),
                &gens,
                &busy,
                &queue
            )
            .await
        );
        let counts = store.library_counts(DEFAULT_LIBRARY_ID).await.unwrap();
        assert_eq!(counts.passages, 1);
        assert_eq!(counts.folders[0].ready, 1);
        assert!(embedder.calls.load(Ordering::Relaxed) >= 2);
    }

    #[tokio::test]
    async fn an_engine_failure_marks_the_file_failed_after_two_tries() {
        let store = store::Store::open_in_memory().unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/tmp/lib".into())
            .await
            .unwrap();
        store
            .upsert_library_doc(f.id, "bad.txt".into(), LibraryDocKind::Txt, 10, 1, false)
            .await
            .unwrap();
        let reader = Arc::new(FakeReader {
            text: "hello world".into(),
        });
        let embedder = Arc::new(FailingEmbedder);
        let gens = Arc::new(Generations::new());
        let busy = Arc::new(BusyCounter::default());
        let queue = Queue::new_unspawned();

        // Try 1: still pending.
        assert!(
            process_one_pending(
                &store,
                reader.as_ref(),
                embedder.as_ref(),
                &gens,
                &busy,
                &queue
            )
            .await
        );
        let c1 = store.library_counts(DEFAULT_LIBRARY_ID).await.unwrap();
        assert_eq!(c1.folders[0].pending, 1);
        assert_eq!(c1.folders[0].failed, 0);

        // Try 2: marked failed.
        assert!(
            process_one_pending(
                &store,
                reader.as_ref(),
                embedder.as_ref(),
                &gens,
                &busy,
                &queue
            )
            .await
        );
        let c2 = store.library_counts(DEFAULT_LIBRARY_ID).await.unwrap();
        assert_eq!(c2.folders[0].pending, 0);
        assert_eq!(c2.folders[0].failed, 1);
    }

    #[tokio::test]
    async fn a_different_model_rebuilds_the_index() {
        let store = store::Store::open_in_memory().unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, "/tmp/lib".into())
            .await
            .unwrap();
        let (doc_id, _) = store
            .upsert_library_doc(f.id, "a.txt".into(), LibraryDocKind::Txt, 10, 1, false)
            .await
            .unwrap();
        store
            .set_library_model(DEFAULT_LIBRARY_ID, Some("old-model".into()), Some(32))
            .await
            .unwrap();
        store
            .replace_library_chunks(
                doc_id,
                vec![NewLibraryChunk {
                    ordinal: 0,
                    page: None,
                    text: "old text".into(),
                    vector: quantize_i8(&[1.0_f32; 32]),
                }],
                10,
                1,
            )
            .await
            .unwrap();

        let reader = Arc::new(FakeReader {
            text: "new indexed text".into(),
        });
        let embedder = Arc::new(HalvingEmbedder {
            max_len: 1000,
            calls: AtomicUsize::new(0),
        });
        let gens = Arc::new(Generations::new());
        let busy = Arc::new(BusyCounter::default());
        let queue = Queue::new_unspawned();

        assert!(
            process_one_pending(
                &store,
                reader.as_ref(),
                embedder.as_ref(),
                &gens,
                &busy,
                &queue
            )
            .await
        );
        let lib = store
            .get_library(DEFAULT_LIBRARY_ID)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(lib.model_id.as_deref(), Some("m1"));
        let counts = store.library_counts(DEFAULT_LIBRARY_ID).await.unwrap();
        assert_eq!(counts.passages, 1);
    }

    #[test]
    fn start_succeeds_outside_a_tokio_runtime() {
        assert!(tokio::runtime::Handle::try_current().is_err());
        let store = store::Store::open_in_memory().unwrap();
        let reader = Arc::new(FakeReader {
            text: String::new(),
        });
        let embedder = Arc::new(HalvingEmbedder {
            max_len: 1000,
            calls: AtomicUsize::new(0),
        });
        let gens = Arc::new(Generations::new());
        let busy = Arc::new(BusyCounter::default());
        let queue = Queue::start(store, reader, embedder, gens, busy, Arc::new(|_| {}), false);
        queue.shutdown();
    }
}
