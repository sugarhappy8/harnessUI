//! What a repository's page says of its model and of each of its files before a click (0.3.0
//! F7): the model's kind (`page_kind`), the template's badges (`template_flags`), what the click
//! on Download would find for each file (`known_checks` as the page is made, `page_checks` after
//! it shows, under one remembered rate limit), and what a row of Models → Installed says
//! (`installed_verdict`). Moved out of `hub.rs` as they were.

use models::hf::HfError;
use models::summary::ModelSummary;

use super::{compare, file_check};

/// How long the checks of a page's files (`hub_file_checks`) wait for the files' first bytes,
/// all of them together. A file not read by then says "Not checked yet" on its row.
pub(crate) const FILE_CHECK_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
/// How many files of a page are read at a time.
const FILE_CHECKS_AT_ONCE: usize = 6;
/// The most files of one page that are read (two requests each): a repository with more
/// says "Not checked yet" for the rest, so one page never spends Hugging Face's rate limit.
const FILE_CHECKS_MOST: usize = 40;
/// How long the per-file reads of a page wait after Hugging Face said "too many requests"
/// without saying for how long.
const RATE_LIMIT_PAUSE: std::time::Duration = std::time::Duration::from_secs(60);
/// The longest they wait, whatever Hugging Face says.
const RATE_LIMIT_MOST: std::time::Duration = std::time::Duration::from_secs(600);

/// Until when Hugging Face limits this network, as it last said: the per-file reads of a
/// page are not asked for until then (the rows say "Not checked yet"), so going Back and
/// opening a page again does not repeat the burst it refused. The page itself and the click
/// on Download still ask, as before. In memory only.
pub(crate) struct RateLimit(std::sync::Mutex<Option<tokio::time::Instant>>);

/// The one rate limit of the app's Hugging Face requests.
pub(crate) static RATE_LIMIT: RateLimit = RateLimit::new();

impl RateLimit {
    pub(crate) const fn new() -> Self {
        Self(std::sync::Mutex::new(None))
    }

    /// Hugging Face said "too many requests" at `now`, and to wait `retry_after` seconds (0:
    /// it did not say, [`RATE_LIMIT_PAUSE`]); never longer than [`RATE_LIMIT_MOST`]. A
    /// shorter wait said later does not cut a longer one short.
    fn note(&self, retry_after: u64, now: tokio::time::Instant) {
        let wait = match retry_after {
            0 => RATE_LIMIT_PAUSE,
            secs => std::time::Duration::from_secs(secs).min(RATE_LIMIT_MOST),
        };
        if let Ok(mut until) = self.0.lock() {
            let end = now + wait;
            *until = Some(until.map_or(end, |old| old.max(end)));
        }
    }

    /// Whether the per-file reads still wait at `now`.
    pub(crate) fn limits(&self, now: tokio::time::Instant) -> bool {
        self.0
            .lock()
            .ok()
            .and_then(|until| *until)
            .is_some_and(|until| now < until)
    }

    /// `result`, after noting the rate limit it may hold.
    pub(crate) fn noted<T>(&self, result: Result<T, HfError>) -> Result<T, HfError> {
        if let Err(HfError::RateLimited(secs)) = &result {
            self.note(*secs, tokio::time::Instant::now());
        }
        result
    }
}

/// What the click on Download would find for one file, from what is known of it without a
/// request (a header read at length, or its first bytes read earlier in this session).
/// `None`: not known yet; `Some(None)`: known, and nothing to say.
fn cached_check(
    hub: &impl compare::Hub,
    repo: &str,
    commit: &str,
    file: &str,
    newer_kinds: bool,
) -> Option<Option<file_check::FileCheck>> {
    hub.cached_kind(repo, commit, file)
        .map(|kind| kind.and_then(|kind| kind.check(newer_kinds)))
}

/// What a repository's page says on each of `files`' rows as it shows: only what is known
/// without a request ([`cached_check`]). `newer_kinds`: whether a kind the pinned list lacks
/// may open, as the chat's model list, Installed and the load judge it
/// (`hub::newer_kinds_for_lists`). The page does not wait for the rest: they are read
/// after it shows ([`page_checks`]), and their rows say "Checking…" until then.
pub(super) fn known_checks(
    hub: &impl compare::Hub,
    repo: &str,
    commit: &str,
    files: &[&str],
    newer_kinds: bool,
) -> Vec<Option<file_check::FileCheck>> {
    files
        .iter()
        .map(|file| cached_check(hub, repo, commit, file, newer_kinds).flatten())
        .collect()
}

/// The body of `hub_file_checks`: what the click on Download would find for each file of a
/// repository's page, by the path of each row's first file, at the commit the page showed
/// (`revision`). The listing is the one the page read (remembered for the session); under a
/// rate limit it is not asked for again, and only what is known without a request answers.
pub(super) async fn page_checks(
    hub: &impl compare::Hub,
    limit: &RateLimit,
    repo: &str,
    revision: &str,
    newer_kinds: bool,
    wait: std::time::Duration,
) -> Result<std::collections::BTreeMap<String, Option<file_check::FileCheck>>, HfError> {
    let detail = match hub.cached_listing(repo, Some(revision)) {
        Some(detail) => detail,
        None if limit.limits(tokio::time::Instant::now()) => return Ok(Default::default()),
        None => limit.noted(hub.listing(repo, Some(revision)).await)?,
    };
    let classified = models::classify(&detail.files);
    let files: Vec<&str> = classified
        .variants
        .iter()
        .map(|v| v.first_file().path.as_str())
        .collect();
    let checks = file_checks(
        hub,
        limit,
        &detail.id,
        &detail.commit,
        &files,
        newer_kinds,
        wait,
    )
    .await;
    Ok(files.into_iter().map(str::to_owned).zip(checks).collect())
}

/// What the click on Download would find for each of `files` of a repository at `commit`, in
/// their order. What is known without a request answers first ([`cached_check`]); the other
/// files' first bytes are read (`Hub::kind`: 64 KiB of each, [`FILE_CHECKS_AT_ONCE`] at a time,
/// at most [`FILE_CHECKS_MOST`], remembered by commit for the session), all within one `wait`.
/// `None` for a file that could not be read in time (offline, a busy server, a gated
/// repository), whose first bytes do not say what it is, or that was not asked for: past the
/// page's share, after the wait, or while Hugging Face limits this network (`limit`).
async fn file_checks(
    hub: &impl compare::Hub,
    limit: &RateLimit,
    repo: &str,
    commit: &str,
    files: &[&str],
    newer_kinds: bool,
    wait: std::time::Duration,
) -> Vec<Option<file_check::FileCheck>> {
    use futures_util::StreamExt as _;
    // One wait for the page, not one for each file.
    let deadline = tokio::time::Instant::now() + wait;
    let known: Vec<_> = files
        .iter()
        .map(|file| cached_check(hub, repo, commit, file, newer_kinds))
        .collect();
    let mut checks: Vec<Option<file_check::FileCheck>> =
        known.iter().map(|check| check.flatten()).collect();
    // The rest are read, up to the page's share; each read starts when its turn comes (a
    // future does nothing until it is polled).
    let unknown: Vec<usize> = (0..files.len())
        .filter(|&i| known[i].is_none())
        .take(FILE_CHECKS_MOST)
        .collect();
    let reads: Vec<_> = unknown
        .iter()
        .map(|&i| file_check_by(hub, limit, repo, commit, files[i], newer_kinds, deadline))
        .collect();
    let read: Vec<Option<file_check::FileCheck>> = futures_util::stream::iter(reads)
        .buffered(FILE_CHECKS_AT_ONCE)
        .collect()
        .await;
    for (i, check) in unknown.into_iter().zip(read) {
        checks[i] = check;
    }
    checks
}

/// What one file's own first bytes say, when they are read by `deadline` ([`file_checks`]). A
/// file whose turn comes after the wait, or while Hugging Face limits this network, is not
/// asked for; a refusal for too many requests is remembered (`limit`).
async fn file_check_by(
    hub: &impl compare::Hub,
    limit: &RateLimit,
    repo: &str,
    commit: &str,
    file: &str,
    newer_kinds: bool,
    deadline: tokio::time::Instant,
) -> Option<file_check::FileCheck> {
    let now = tokio::time::Instant::now();
    if now >= deadline || limit.limits(now) {
        return None;
    }
    match tokio::time::timeout_at(deadline, hub.kind(repo, commit, file)).await {
        Ok(read) => limit.noted(read).ok().flatten()?.check(newer_kinds),
        // Not read in time: not known.
        Err(_) => None,
    }
}

/// What a repository's page says about the kind of its model, and so does its Compare column
/// (one judge, so the two cannot disagree). The page claims "this version can't open it" only
/// on evidence that holds together: `summary`, the header of the repository's smallest file
/// (when it was read), Hugging Face's listing and the author's task
/// (`arch::page_architecture`). A header with no kind is not read, and two that disagree claim
/// nothing. A file in an early layout of a kind the engine knows (an early Inkling 2 upload)
/// still cannot load; no update brings it, and the name alone would have said it can. Where a
/// kind the pinned list lacks may open (`newer_kinds`: the engine a load starts on, ROCm or a
/// development engine, may know it), the page makes no claim about it.
pub(crate) fn page_kind(
    summary: Option<&ModelSummary>,
    detail: &models::hf::RepoDetail,
    newer_kinds: bool,
) -> models::arch::PageArchitecture {
    let mut judged = models::arch::page_architecture(
        summary.map(|s| s.architecture.as_str()),
        detail.gguf.as_ref().and_then(|g| g.architecture.as_deref()),
        detail.info.pipeline_tag.as_deref(),
    )
    .with_layout(summary.is_some_and(|s| s.older_layout));
    // A kind the pinned list lacks, where the engine a load starts on may know it: no claim,
    // as Installed and the load make none (Task RW3).
    if newer_kinds && judged.supported == Some(false) && judged.why.is_none() {
        judged.supported = None;
    }
    judged
}

/// Whether the model's chat template knows tools and thinking (in that order), for the badges
/// of a repository's page and a Compare column. `summary` is the header read from the first
/// megabytes of a file, `listing` what Hugging Face's own listing says (it reads the whole
/// template of the repository's first file). The header decides only when the template was in
/// what was read: a tokenizer's lists come before it and can push it past those megabytes, and
/// "no template read" then said "no tools" for a model that has them.
pub(crate) fn template_flags(
    summary: Option<&ModelSummary>,
    listing: (bool, bool),
) -> (bool, bool) {
    match summary.filter(|s| s.has_chat_template) {
        Some(s) => (s.template_tools, s.template_thinking),
        None => listing,
    }
}

/// What a row of Models → Installed says about whether the runner can open its file
/// (`architecture_supported`, and why when no update would change it). `saved_kind` is the
/// kind saved with the row when it was installed; `file` what the file's own first bytes say
/// now (`file_check::local_kind`), when they were read.
/// The file decides when it could be judged (an early layout is in no saved row, and a row
/// saved before 0.0.6 has no kind); else the saved kind, where a speech or picture kind is
/// not for chat whatever the runner knows. `None` first: nothing says what the file is, or the
/// engine a load starts on may know a kind the list lacks (`newer_kinds`:
/// [`file_check::newer_kinds_may_open`], the rule the load keeps too).
pub(crate) fn installed_verdict(
    saved_kind: Option<&str>,
    file: Option<&file_check::Kind>,
    newer_kinds: bool,
) -> (Option<bool>, Option<models::arch::Why>) {
    if let Some(check) = file.and_then(|kind| kind.check(newer_kinds)) {
        return (Some(check.opens()), check.why());
    }
    let Some(kind) = saved_kind.map(str::trim) else {
        return (None, None);
    };
    // Saved from the whole header at install: a file that names no kind ("unknown") cannot
    // open, and no engine changes that.
    let named = !kind.is_empty() && kind != "unknown";
    match models::arch::not_for_chat(Some(kind), None) {
        Some(why) => (Some(false), Some(why)),
        None if models::arch::is_supported(kind) => (Some(true), None),
        None if newer_kinds && named => (None, None),
        None => (Some(false), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub::compare::LiveHub;
    use std::sync::Arc;

    fn summary_of(bytes: Vec<u8>) -> ModelSummary {
        ModelSummary::from_header(&models::gguf::read_prefix(&bytes).unwrap())
    }

    fn header_of(arch: &str) -> models::gguf::testing::Writer {
        models::gguf::testing::Writer::new()
            .str("general.architecture", arch)
            .u32(&format!("{arch}.block_count"), 8)
    }

    // ---- 0.3.0 F7: what each file's row of a repository's page says before the click ----

    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    /// A Hub on this computer serving `files` by path (`models::sd::testing::hub_server`).
    async fn hub_serving(files: Vec<(&str, Vec<u8>)>) -> models::sd::testing::HubServer {
        models::sd::testing::hub_server(
            files
                .into_iter()
                .map(|(path, bytes)| (path.to_owned(), models::sd::testing::Served::Bytes(bytes)))
                .collect(),
        )
        .await
    }

    /// D3 and "an early layout hidden in a file that is not the smallest": the page judged a
    /// repository by its smallest file and the listing, and every row promised Download
    /// whatever its own file was; the click then refused. Each file is judged by its own
    /// first bytes when the page is made, as the click judges it.
    #[tokio::test]
    async fn each_file_of_a_page_is_judged_by_its_own_first_bytes() {
        use file_check::FileCheck;
        let long = "x".repeat(2 * file_check::FIRST_BYTES as usize);
        let server = hub_serving(vec![
            ("chat.gguf", header_of("qwen3").build()),
            (
                "early.gguf",
                header_of("inkling2").u32("inkling2.num_loops", 2).build(),
            ),
            ("speech.gguf", header_of("kokoro").build()),
            ("next.gguf", header_of("futurearch").build()),
            (
                "nameless.gguf",
                models::gguf::testing::Writer::new()
                    .u32("general.file_type", 15)
                    .build(),
            ),
            // Its kind lies past the first bytes (a long text comes first): not known.
            (
                "far.gguf",
                models::gguf::testing::Writer::new()
                    .str("general.description", &long)
                    .str("general.architecture", "qwen3")
                    .build(),
            ),
            // Megabytes of tokenizer after the model's own keys: the first bytes are enough.
            (
                "large.gguf",
                header_of("qwen3")
                    .str("tokenizer.ggml.model", "gpt2")
                    .str("tokenizer.huge", &long.repeat(8))
                    .build(),
            ),
        ])
        .await;
        let live = LiveHub::new(Some(server.client()));
        let files = [
            "chat.gguf",
            "early.gguf",
            "speech.gguf",
            "next.gguf",
            "nameless.gguf",
            "far.gguf",
            "large.gguf",
            "gone.gguf",
        ];
        let wait = std::time::Duration::from_secs(20);
        let expected = vec![
            Some(FileCheck::Opens),
            Some(FileCheck::Layout),
            Some(FileCheck::Voice),
            Some(FileCheck::UnknownKind),
            // Not known: the row says "Not checked yet", and the click reads the file.
            None,
            None,
            Some(FileCheck::Opens),
            // Not in the repository any more: not read, so not known either.
            None,
        ];
        let checks = file_checks(
            &live,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &files,
            false,
            wait,
        )
        .await;
        assert_eq!(checks, expected);
        // One read of the first bytes for each file that is there.
        assert_eq!(server.header_requests(), 7);
        // A development engine may know a kind the list lacks; an early layout stays one.
        let dev = file_checks(
            &live,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &files,
            true,
            wait,
        )
        .await;
        assert_eq!(dev[3], Some(FileCheck::Opens));
        assert_eq!(dev[1], Some(FileCheck::Layout));
        // Read once in a session: a commit's files never change.
        assert_eq!(server.header_requests(), 7);
    }

    /// A header the page already read at length (the smallest file's, for the memory
    /// estimate) answers for that file without a second read.
    #[tokio::test]
    async fn a_header_read_before_answers_without_a_second_read() {
        use compare::Hub as _;
        let server = hub_serving(vec![(
            "early.gguf",
            header_of("inkling2").u32("inkling2.num_loops", 2).build(),
        )])
        .await;
        let live = LiveHub::new(Some(server.client()));
        live.head("someone/model-GGUF", COMMIT, "early.gguf")
            .await
            .unwrap();
        assert_eq!(server.header_requests(), 1);
        let checks = file_checks(
            &live,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &["early.gguf"],
            false,
            std::time::Duration::from_secs(20),
        )
        .await;
        assert_eq!(checks, vec![Some(file_check::FileCheck::Layout)]);
        assert_eq!(server.header_requests(), 1);
    }

    /// A Hub whose files answer after a wait of their own, and that counts how many are
    /// being read at once.
    #[derive(Default)]
    struct SlowHub {
        /// How long each file takes, by path; a file not here and not `busy` fails at once, as
        /// offline.
        delays: std::collections::HashMap<String, std::time::Duration>,
        /// Files Hugging Face refuses with "too many requests", by path, with the seconds it
        /// asks to wait (0: it does not say).
        busy: std::collections::HashMap<String, u64>,
        reading: std::sync::atomic::AtomicUsize,
        most_at_once: std::sync::atomic::AtomicUsize,
        /// How many files were asked for.
        asked: std::sync::atomic::AtomicUsize,
        /// What was read earlier in the session, by path: known without a request.
        known: std::collections::HashMap<String, Option<file_check::Kind>>,
        /// The repository's listing, at any revision; `listing_cached`: read earlier in this
        /// session, so known without a request.
        listing: Option<models::hf::RepoDetail>,
        listing_cached: bool,
        /// The revisions of the listings asked for.
        listings_asked: std::sync::Mutex<Vec<Option<String>>>,
    }

    impl compare::Hub for SlowHub {
        async fn listing(
            &self,
            _repo: &str,
            revision: Option<&str>,
        ) -> Result<Arc<models::hf::RepoDetail>, HfError> {
            self.listings_asked
                .lock()
                .unwrap()
                .push(revision.map(str::to_owned));
            self.listing
                .clone()
                .map(Arc::new)
                .ok_or_else(|| HfError::Network("offline".into()))
        }
        async fn head(
            &self,
            _repo: &str,
            _commit: &str,
            _file: &str,
        ) -> Result<Arc<ModelSummary>, HfError> {
            Err(HfError::Network("not asked".into()))
        }
        async fn kind(
            &self,
            _repo: &str,
            _commit: &str,
            file: &str,
        ) -> Result<Option<file_check::Kind>, HfError> {
            use std::sync::atomic::Ordering::SeqCst;
            self.asked.fetch_add(1, SeqCst);
            if let Some(&retry_after) = self.busy.get(file) {
                return Err(HfError::RateLimited(retry_after));
            }
            let Some(delay) = self.delays.get(file) else {
                return Err(HfError::Network("offline".into()));
            };
            let now = self.reading.fetch_add(1, SeqCst) + 1;
            self.most_at_once.fetch_max(now, SeqCst);
            tokio::time::sleep(*delay).await;
            self.reading.fetch_sub(1, SeqCst);
            Ok(file_check::Kind::of_first_bytes(
                &header_of("qwen3").build(),
            ))
        }
        fn cached_kind(
            &self,
            _repo: &str,
            _commit: &str,
            file: &str,
        ) -> Option<Option<file_check::Kind>> {
            self.known.get(file).cloned()
        }
        fn cached_head(
            &self,
            _repo: &str,
            _commit: &str,
            _file: &str,
        ) -> Option<Arc<ModelSummary>> {
            None
        }
        fn cached_listing(
            &self,
            _repo: &str,
            _revision: Option<&str>,
        ) -> Option<Arc<models::hf::RepoDetail>> {
            self.listing
                .clone()
                .filter(|_| self.listing_cached)
                .map(Arc::new)
        }
        fn page_url(&self, _repo: &str) -> String {
            String::new()
        }
    }

    /// Fix round 1: once the page's wait was over, each file whose turn came later was still
    /// asked for, and its request dropped at once (up to forty requests for nothing). After the
    /// wait nothing is asked for; and what was read earlier in the session answers without a
    /// request at any time, before or after it.
    #[tokio::test(start_paused = true)]
    async fn nothing_is_asked_for_once_the_wait_is_over() {
        use file_check::FileCheck;
        use std::sync::atomic::Ordering::SeqCst;
        use std::time::Duration;
        let names: Vec<String> = (0..10).map(|n| format!("file-{n}.gguf")).collect();
        let mut hub = SlowHub {
            delays: names
                .iter()
                .map(|name| (name.clone(), Duration::from_secs(5)))
                .collect(),
            ..SlowHub::default()
        };
        // Two files were read earlier: one whose turn comes at once, one whose turn comes late.
        let speech = file_check::Kind::of_first_bytes(&header_of("kokoro").build());
        hub.known.insert("file-1.gguf".into(), speech.clone());
        hub.known.insert("file-9.gguf".into(), speech);
        // And one was read and names no kind: known too, and not asked for again.
        hub.known.insert("file-8.gguf".into(), None);
        let files: Vec<&str> = names.iter().map(String::as_str).collect();
        let started = tokio::time::Instant::now();
        let checks = file_checks(
            &hub,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &files,
            false,
            Duration::from_secs(4),
        )
        .await;
        assert_eq!(started.elapsed(), Duration::from_secs(4));
        let mut expected = vec![None; 10];
        expected[1] = Some(FileCheck::Voice);
        expected[9] = Some(FileCheck::Voice);
        assert_eq!(checks, expected);
        // Six reads at a time: files 0 and 2 to 6 were asked for and ran out of time; file 7's
        // turn came after the wait, so it was not asked for; 1, 8 and 9 were known.
        assert_eq!(hub.asked.load(SeqCst), FILE_CHECKS_AT_ONCE);
    }

    /// The page never waits for its files longer than it says: a file that is slow, or that a
    /// busy server refuses, is "not checked yet", and the files read in time keep their word.
    /// (Fix round 1: the busy file comes last, because a refusal for too many requests now stops
    /// the reads that have not started yet; the ones under way keep their word.)
    #[tokio::test(start_paused = true)]
    async fn a_page_shows_with_the_files_read_in_time() {
        use file_check::FileCheck;
        use std::time::Duration;
        let hub = SlowHub {
            delays: [
                ("quick.gguf", Duration::from_millis(200)),
                ("slow.gguf", Duration::from_secs(60)),
                ("late.gguf", Duration::from_millis(3900)),
            ]
            .into_iter()
            .map(|(file, delay)| (file.to_owned(), delay))
            .collect(),
            busy: [("busy.gguf".to_owned(), 30)].into_iter().collect(),
            ..SlowHub::default()
        };
        let started = tokio::time::Instant::now();
        let checks = file_checks(
            &hub,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &["quick.gguf", "slow.gguf", "late.gguf", "busy.gguf"],
            false,
            Duration::from_secs(4),
        )
        .await;
        assert_eq!(
            checks,
            vec![Some(FileCheck::Opens), None, Some(FileCheck::Opens), None]
        );
        assert_eq!(started.elapsed(), Duration::from_secs(4));
    }

    /// Fix round 1, item 1: the page waited for every file's first bytes, up to four seconds on
    /// a slow connection. It shows at once, with a word only for the files known without a
    /// request (the smallest file, whose header it reads anyway, and what was read earlier in
    /// this session); the other rows are filled in after it shows (`hub_file_checks`).
    #[test]
    fn a_page_says_at_once_only_what_is_known_without_a_request() {
        use file_check::{FileCheck, Kind};
        let mut hub = SlowHub::default();
        hub.known.insert(
            "early.gguf".into(),
            Kind::of_first_bytes(&header_of("inkling2").u32("inkling2.num_loops", 2).build()),
        );
        hub.known.insert(
            "chat.gguf".into(),
            Kind::of_first_bytes(&header_of("qwen3").build()),
        );
        // Read earlier, and its first bytes name no kind: known, and nothing to say.
        hub.known.insert("nameless.gguf".into(), None);
        let checks = known_checks(
            &hub,
            "someone/model-GGUF",
            COMMIT,
            &["early.gguf", "chat.gguf", "nameless.gguf", "new.gguf"],
            false,
        );
        assert_eq!(
            checks,
            vec![Some(FileCheck::Layout), Some(FileCheck::Opens), None, None]
        );
        assert_eq!(hub.asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    /// A listing of `repo` at `commit` holding `files` (by path, with a size each).
    fn listing_of(repo: &str, commit: &str, files: &[(&str, u64)]) -> models::hf::RepoDetail {
        models::hf::RepoDetail {
            id: repo.into(),
            commit: commit.into(),
            quantized_from: None,
            gated: models::hf::Gated::No,
            license: None,
            files: files
                .iter()
                .map(|(path, size)| models::RepoFile {
                    path: (*path).into(),
                    size: *size,
                    sha256: None,
                })
                .collect(),
            gguf: None,
            template_tools: false,
            template_thinking: false,
            info: models::hf::HubInfo::default(),
            not_for_all_audiences: false,
        }
    }

    /// Fix round 1, item 1: what the click on Download would find for each file of the page,
    /// read after the page shows, by the path of each row's first file: the files the page
    /// showed, at the commit it showed, what is known without a request first.
    #[tokio::test(start_paused = true)]
    async fn the_checks_of_a_page_come_by_file_after_it_shows() {
        use file_check::{FileCheck, Kind};
        use std::time::Duration;
        let files = [
            ("model-Q4_K_M.gguf", 4_000),
            ("model-Q6_K.gguf", 6_000),
            ("model-Q8_0.gguf", 8_000),
            // Not a row of the page: no read for them.
            ("mmproj-model-f16.gguf", 1_000),
            ("README.md", 10),
        ];
        let mut hub = SlowHub {
            delays: [("model-Q8_0.gguf".to_owned(), Duration::from_millis(100))]
                .into_iter()
                .collect(),
            listing: Some(listing_of("someone/model-GGUF", COMMIT, &files)),
            ..SlowHub::default()
        };
        hub.known.insert(
            "model-Q4_K_M.gguf".into(),
            Kind::of_first_bytes(&header_of("kokoro").build()),
        );
        let checks = page_checks(
            &hub,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            false,
            Duration::from_secs(4),
        )
        .await
        .unwrap();
        assert_eq!(
            checks.into_iter().collect::<Vec<_>>(),
            vec![
                ("model-Q4_K_M.gguf".to_owned(), Some(FileCheck::Voice)),
                // Could not be read (offline): no verdict, the row says "Not checked yet".
                ("model-Q6_K.gguf".to_owned(), None),
                ("model-Q8_0.gguf".to_owned(), Some(FileCheck::Opens)),
            ]
        );
        // The listing at the commit the page showed; the known file was not asked for.
        assert_eq!(
            *hub.listings_asked.lock().unwrap(),
            vec![Some(COMMIT.to_owned())]
        );
        assert_eq!(hub.asked.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    /// Fix round 1, item 3: a rate limit was not remembered, so going Back and opening the page
    /// again after Hugging Face said "too many requests" asked for every file again. It is
    /// remembered for as long as Hugging Face asks, and the per-file reads wait it out: no file
    /// is asked for, and the rows say "Not checked yet" at once.
    #[tokio::test(start_paused = true)]
    async fn a_rate_limit_is_remembered_and_the_reads_wait_it_out() {
        use file_check::FileCheck;
        use std::sync::atomic::Ordering::SeqCst;
        use std::time::Duration;
        let limit = RateLimit::new();
        let hub = SlowHub {
            busy: [("busy.gguf".to_owned(), 30)].into_iter().collect(),
            delays: ["a.gguf", "b.gguf"]
                .into_iter()
                .map(|file| (file.to_owned(), Duration::from_millis(100)))
                .collect(),
            ..SlowHub::default()
        };
        let page = |files: &'static [&'static str]| {
            file_checks(
                &hub,
                &limit,
                "someone/model-GGUF",
                COMMIT,
                files,
                false,
                Duration::from_secs(4),
            )
        };
        // The first file is refused for too many requests: the files whose turn comes after it
        // are not asked for.
        assert_eq!(
            page(&["busy.gguf", "a.gguf", "b.gguf"]).await,
            vec![None, None, None]
        );
        assert_eq!(hub.asked.load(SeqCst), 1);
        // Back, and the page again 10 seconds later, then 29: nothing is asked for, and the
        // rows are filled in at once.
        for wait in [10, 19] {
            tokio::time::advance(Duration::from_secs(wait)).await;
            let started = tokio::time::Instant::now();
            assert_eq!(page(&["a.gguf", "b.gguf"]).await, vec![None, None]);
            assert_eq!(started.elapsed(), Duration::ZERO);
            assert_eq!(hub.asked.load(SeqCst), 1);
        }
        // Past the 30 seconds Hugging Face asked for: read again.
        tokio::time::advance(Duration::from_secs(2)).await;
        assert_eq!(
            page(&["a.gguf", "b.gguf"]).await,
            vec![Some(FileCheck::Opens), Some(FileCheck::Opens)]
        );
        assert_eq!(hub.asked.load(SeqCst), 3);

        // A refusal that does not say how long: RATE_LIMIT_PAUSE.
        let limit = RateLimit::new();
        let hub = SlowHub {
            busy: [("busy.gguf".to_owned(), 0)].into_iter().collect(),
            delays: [("a.gguf".to_owned(), Duration::from_millis(100))]
                .into_iter()
                .collect(),
            ..SlowHub::default()
        };
        let page = |files: &'static [&'static str]| {
            file_checks(
                &hub,
                &limit,
                "someone/model-GGUF",
                COMMIT,
                files,
                false,
                Duration::from_secs(4),
            )
        };
        assert_eq!(page(&["busy.gguf"]).await, vec![None]);
        tokio::time::advance(RATE_LIMIT_PAUSE - Duration::from_secs(1)).await;
        assert_eq!(page(&["a.gguf"]).await, vec![None]);
        assert_eq!(hub.asked.load(SeqCst), 1);
        tokio::time::advance(Duration::from_secs(2)).await;
        assert_eq!(page(&["a.gguf"]).await, vec![Some(FileCheck::Opens)]);
        assert_eq!(hub.asked.load(SeqCst), 2);
    }

    /// Under a rate limit the checks of a page ask for nothing, not even the listing, unless it
    /// was read earlier in this session; what is known without a request still answers.
    #[tokio::test(start_paused = true)]
    async fn under_a_rate_limit_the_checks_of_a_page_ask_for_nothing() {
        use file_check::{FileCheck, Kind};
        use std::time::Duration;
        let limit = RateLimit::new();
        limit.note(30, tokio::time::Instant::now());
        let files = [("model-Q4_K_M.gguf", 4_000), ("model-Q8_0.gguf", 8_000)];
        let mut hub = SlowHub {
            delays: files
                .iter()
                .map(|(file, _)| ((*file).to_owned(), Duration::from_millis(100)))
                .collect(),
            listing: Some(listing_of("someone/model-GGUF", COMMIT, &files)),
            ..SlowHub::default()
        };
        hub.known.insert(
            "model-Q4_K_M.gguf".into(),
            Kind::of_first_bytes(&header_of("flux").build()),
        );
        let checks = || {
            page_checks(
                &hub,
                &limit,
                "someone/model-GGUF",
                COMMIT,
                false,
                Duration::from_secs(4),
            )
        };
        assert!(checks().await.unwrap().is_empty());
        assert!(hub.listings_asked.lock().unwrap().is_empty());
        hub.listing_cached = true;
        let checks = page_checks(
            &hub,
            &limit,
            "someone/model-GGUF",
            COMMIT,
            false,
            Duration::from_secs(4),
        )
        .await
        .unwrap();
        assert_eq!(
            checks.into_iter().collect::<Vec<_>>(),
            vec![
                ("model-Q4_K_M.gguf".to_owned(), Some(FileCheck::Picture)),
                ("model-Q8_0.gguf".to_owned(), None),
            ]
        );
        assert!(hub.listings_asked.lock().unwrap().is_empty());
        assert_eq!(hub.asked.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    /// How long a rate limit is kept: as long as Hugging Face asks, never cut short by a shorter
    /// wait said later, RATE_LIMIT_PAUSE when it does not say, and a few minutes at most.
    #[tokio::test(start_paused = true)]
    async fn a_rate_limit_lasts_as_long_as_hugging_face_asks() {
        use std::time::Duration;
        let t0 = tokio::time::Instant::now();
        let s = Duration::from_secs;
        let limit = RateLimit::new();
        assert!(!limit.limits(t0));
        limit.note(30, t0);
        assert!(limit.limits(t0) && limit.limits(t0 + s(29)));
        assert!(!limit.limits(t0 + s(30)));
        limit.note(5, t0 + s(1));
        assert!(limit.limits(t0 + s(29)));
        let limit = RateLimit::new();
        limit.note(0, t0);
        assert!(limit.limits(t0 + RATE_LIMIT_PAUSE - s(1)));
        assert!(!limit.limits(t0 + RATE_LIMIT_PAUSE));
        // A number no server means: a few minutes at most, and no overflow.
        let limit = RateLimit::new();
        limit.note(u64::MAX, t0);
        assert!(limit.limits(t0 + RATE_LIMIT_MOST - s(1)));
        assert!(!limit.limits(t0 + RATE_LIMIT_MOST));
    }

    /// A repository with many files is read a few files at a time, and all of them within
    /// the one wait.
    #[tokio::test(start_paused = true)]
    async fn the_files_of_a_page_are_read_a_few_at_a_time() {
        use std::time::Duration;
        let names: Vec<String> = (0..20).map(|n| format!("file-{n}.gguf")).collect();
        let hub = SlowHub {
            delays: names
                .iter()
                .map(|name| (name.clone(), Duration::from_millis(100)))
                .collect(),
            ..SlowHub::default()
        };
        let files: Vec<&str> = names.iter().map(String::as_str).collect();
        let checks = file_checks(
            &hub,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &files,
            false,
            Duration::from_secs(4),
        )
        .await;
        assert!(checks.iter().all(Option::is_some), "{checks:?}");
        let most = hub.most_at_once.load(std::sync::atomic::Ordering::SeqCst);
        assert!((2..=FILE_CHECKS_AT_ONCE).contains(&most), "{most}");
    }

    /// One page never asks for more than its share of files: past it a file is not read, and
    /// its row says "Not checked yet".
    #[tokio::test(start_paused = true)]
    async fn a_page_reads_no_more_than_its_share_of_files() {
        use std::time::Duration;
        let names: Vec<String> = (0..FILE_CHECKS_MOST + 5)
            .map(|n| format!("file-{n}.gguf"))
            .collect();
        let hub = SlowHub {
            delays: names
                .iter()
                .map(|name| (name.clone(), Duration::from_millis(10)))
                .collect(),
            ..SlowHub::default()
        };
        let files: Vec<&str> = names.iter().map(String::as_str).collect();
        let checks = file_checks(
            &hub,
            &RateLimit::new(),
            "someone/model-GGUF",
            COMMIT,
            &files,
            false,
            Duration::from_secs(4),
        )
        .await;
        assert_eq!(checks.len(), files.len());
        assert!(checks[..FILE_CHECKS_MOST].iter().all(Option::is_some));
        assert!(checks[FILE_CHECKS_MOST..].iter().all(Option::is_none));
        assert_eq!(
            hub.asked.load(std::sync::atomic::Ordering::SeqCst),
            FILE_CHECKS_MOST
        );
    }

    /// D6: an installed speech or picture file, or one in an early layout (installed before
    /// the app refused them), read as fine on its Installed row: only the saved kind's name
    /// was asked whether the runner knows it, and it knows "kokoro" and "inkling2". The row
    /// is judged as the model's page and the load judge the file.
    #[test]
    fn an_installed_file_that_is_not_for_chat_says_so_on_its_row() {
        use file_check::Kind;
        use models::arch::Why;
        let file = |w: models::gguf::testing::Writer| Kind::of_first_bytes(&w.build());
        // From the kind saved with the row alone (the file was not read in time).
        assert_eq!(
            installed_verdict(Some("qwen3"), None, false),
            (Some(true), None)
        );
        assert_eq!(
            installed_verdict(Some("futurearch"), None, false),
            (Some(false), None)
        );
        assert_eq!(
            installed_verdict(Some("kokoro"), None, false),
            (Some(false), Some(Why::Voice))
        );
        assert_eq!(
            installed_verdict(Some("whisper"), None, false),
            (Some(false), Some(Why::Speech))
        );
        assert_eq!(
            installed_verdict(Some("flux"), None, false),
            (Some(false), Some(Why::Picture))
        );
        // A row saved without its kind: nothing to say. One whose file names none (read whole
        // when it was installed) cannot open, as before, whatever the engine.
        assert_eq!(installed_verdict(None, None, false), (None, None));
        for dev_engine in [false, true] {
            assert_eq!(
                installed_verdict(Some("unknown"), None, dev_engine),
                (Some(false), None)
            );
        }
        // The file's own first bytes: an early layout is in no saved row.
        let early = file(header_of("inkling2").u32("inkling2.num_loops", 2));
        assert_eq!(
            installed_verdict(Some("inkling2"), early.as_ref(), false),
            (Some(false), Some(Why::Layout))
        );
        // They decide for a row saved without its kind too.
        assert_eq!(
            installed_verdict(None, file(header_of("kokoro")).as_ref(), false),
            (Some(false), Some(Why::Voice))
        );
        assert_eq!(
            installed_verdict(None, file(header_of("futurearch")).as_ref(), false),
            (Some(false), None)
        );
        assert_eq!(
            installed_verdict(None, file(header_of("qwen3")).as_ref(), false),
            (Some(true), None)
        );
        // A development engine may open a kind the list lacks: the row claims nothing then,
        // as the model's settings do. It never chats with a speech model.
        assert_eq!(
            installed_verdict(Some("futurearch"), None, true),
            (None, None)
        );
        assert_eq!(
            installed_verdict(None, file(header_of("futurearch")).as_ref(), true),
            (Some(true), None)
        );
        assert_eq!(
            installed_verdict(Some("kokoro"), None, true),
            (Some(false), Some(Why::Voice))
        );
    }

    /// D5: the header is read from the first megabytes of a file, and a tokenizer's lists can
    /// push the chat template past them. The header then says nothing about tools, and the
    /// page said "no tools" for a model that has them: Hugging Face's listing reads the whole
    /// template, so it answers when the header could not.
    #[test]
    fn the_listing_says_whether_the_template_has_tools_when_the_header_read_stopped_before_it() {
        let cut = summary_of(header_of("qwen3").build());
        assert!(!cut.has_chat_template);
        assert_eq!(template_flags(Some(&cut), (true, true)), (true, true));
        assert_eq!(template_flags(Some(&cut), (true, false)), (true, false));
        assert_eq!(template_flags(Some(&cut), (false, false)), (false, false));
        // A header that holds the template is the file's own word, whatever the listing says.
        let plain = summary_of(
            header_of("qwen3")
                .str("tokenizer.chat_template", "{{ messages }}")
                .build(),
        );
        assert!(plain.has_chat_template);
        assert_eq!(template_flags(Some(&plain), (true, true)), (false, false));
        let both = summary_of(
            header_of("qwen3")
                .str(
                    "tokenizer.chat_template",
                    "{% if tools %}{% endif %}<think>",
                )
                .build(),
        );
        assert_eq!(template_flags(Some(&both), (false, false)), (true, true));
        // No header was read at all: the listing, as before.
        assert_eq!(template_flags(None, (true, false)), (true, false));
    }
}
