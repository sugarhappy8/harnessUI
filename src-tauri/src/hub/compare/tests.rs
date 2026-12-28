//! Tests of the comparison's facts (0.0.6 item 4) with a fake Hugging Face, fixture
//! catalog and answers (made-up names), GGUF headers written for the test and an
//! in-memory store. Nothing here touches the network.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::dto::LocalModelSettings;
use crate::hub::{SavedFacts, register_installed_in};
use crate::load_settings::{
    ContextChoice, ContextSize, GpuChoice, HeaderFacts, LayerFacts, Machine, ModelFacts,
    ModelLoadSettings,
};

const CATALOG: &str =
    include_str!("../../../../crates/models/tests/fixtures/catalog/compare-fields.json");
const FULL: &str = include_str!("../../../../crates/models/tests/fixtures/hf/repo-full.json");
const HOSTILE: &str = include_str!("../../../../crates/models/tests/fixtures/hf/repo-hostile.json");

const GB: u64 = 1_000_000_000;
const CTX: u32 = 16_384;

// ---- Fakes --------------------------------------------------------------------------

/// The ways a fake request fails.
#[derive(Debug, Clone, Copy)]
enum Fail {
    Offline,
    Busy,
    Gated,
    Missing,
}

fn error(f: Fail) -> HfError {
    match f {
        Fail::Offline => HfError::Network("connection refused".into()),
        Fail::Busy => HfError::RateLimited(30),
        Fail::Gated => HfError::NeedsToken,
        Fail::Missing => HfError::NotFound,
    }
}

/// Hugging Face as the test says it answers. A repository it was not told about is
/// offline. Counts every request.
#[derive(Default)]
struct FakeHub {
    listings: HashMap<String, Result<RepoDetail, Fail>>,
    heads: HashMap<String, Result<ModelSummary, Fail>>,
    cached_heads: HashMap<String, ModelSummary>,
    /// What a file's own first bytes say, by the file's path (`None`: they name no kind); a
    /// file not here cannot be read.
    kinds: HashMap<String, Option<Kind>>,
    /// How reading a file's first bytes fails, by the file's path (else offline).
    kind_failures: HashMap<String, Fail>,
    listing_calls: AtomicUsize,
    head_calls: AtomicUsize,
    /// Every listing asked for: the repository and the revision.
    asked: std::sync::Mutex<Vec<(String, Option<String>)>>,
}

impl FakeHub {
    fn with_listing(mut self, json: &str) -> Self {
        let d = detail(json);
        self.listings.insert(d.id.clone(), Ok(d));
        self
    }
    fn failing_listing(mut self, repo: &str, f: Fail) -> Self {
        self.listings.insert(repo.into(), Err(f));
        self
    }
    fn with_head(mut self, repo: &str, s: ModelSummary) -> Self {
        self.heads.insert(repo.into(), Ok(s));
        self
    }
    fn failing_head(mut self, repo: &str, f: Fail) -> Self {
        self.heads.insert(repo.into(), Err(f));
        self
    }
    fn with_kind(mut self, file: &str, bytes: &[u8]) -> Self {
        let kind = Kind::of_first_bytes(bytes).expect("the bytes name a kind");
        self.kinds.insert(file.into(), Some(kind));
        self
    }
    fn with_no_kind(mut self, file: &str) -> Self {
        self.kinds.insert(file.into(), None);
        self
    }
    fn failing_kind(mut self, file: &str, f: Fail) -> Self {
        self.kind_failures.insert(file.into(), f);
        self
    }
    fn requests(&self) -> usize {
        self.listing_calls.load(Ordering::SeqCst) + self.head_calls.load(Ordering::SeqCst)
    }
}

impl Hub for FakeHub {
    async fn listing(
        &self,
        repo: &str,
        revision: Option<&str>,
    ) -> Result<Arc<RepoDetail>, HfError> {
        self.listing_calls.fetch_add(1, Ordering::SeqCst);
        self.asked
            .lock()
            .unwrap()
            .push((repo.to_string(), revision.map(str::to_string)));
        match self.listings.get(repo) {
            Some(Ok(d)) => Ok(Arc::new(d.clone())),
            Some(Err(f)) => Err(error(*f)),
            None => Err(error(Fail::Offline)),
        }
    }
    async fn head(
        &self,
        repo: &str,
        _commit: &str,
        _file: &str,
    ) -> Result<Arc<ModelSummary>, HfError> {
        self.head_calls.fetch_add(1, Ordering::SeqCst);
        match self.heads.get(repo) {
            Some(Ok(s)) => Ok(Arc::new(s.clone())),
            Some(Err(f)) => Err(error(*f)),
            None => Err(error(Fail::Offline)),
        }
    }
    async fn kind(&self, _repo: &str, _commit: &str, file: &str) -> Result<Option<Kind>, HfError> {
        match self.kinds.get(file) {
            Some(kind) => Ok(kind.clone()),
            None => Err(error(
                self.kind_failures
                    .get(file)
                    .copied()
                    .unwrap_or(Fail::Offline),
            )),
        }
    }
    fn cached_head(&self, repo: &str, _commit: &str, _file: &str) -> Option<Arc<ModelSummary>> {
        self.cached_heads.get(repo).cloned().map(Arc::new)
    }
    fn cached_listing(&self, _repo: &str, _revision: Option<&str>) -> Option<Arc<RepoDetail>> {
        None
    }
    fn page_url(&self, repo: &str) -> String {
        format!("https://huggingface.co/{repo}")
    }
}

fn detail(json: &str) -> RepoDetail {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    let endpoint = url::Url::parse(models::hf::OFFICIAL_ENDPOINT).unwrap();
    models::hf::parse_repo_detail(&id, &v, &endpoint).unwrap()
}

/// GGUF header bytes of a dense 7B-class model (32 layers, 8 KV heads of 128).
fn dense_bytes() -> Vec<u8> {
    models::gguf::testing::Writer::new()
        .str("general.architecture", "sample")
        .str("general.size_label", "7B")
        .u32("general.file_type", 15)
        .u32("sample.context_length", 32_768)
        .u32("sample.block_count", 32)
        .u32("sample.embedding_length", 4096)
        .u32("sample.attention.head_count", 32)
        .u32("sample.attention.head_count_kv", 8)
        .u32("sample.vocab_size", 32_000)
        .str(
            "tokenizer.chat_template",
            "{% if tools %}{% endif %}<think>",
        )
        .build()
}

/// A mixture of experts: 128 experts, 8 used, labelled 30B-A3B.
fn moe_bytes() -> Vec<u8> {
    models::gguf::testing::Writer::new()
        .str("general.architecture", "samplemoe")
        .str("general.size_label", "30B-A3B")
        .u32("general.file_type", 15)
        .u32("samplemoe.context_length", 65_536)
        .u32("samplemoe.block_count", 48)
        .u32("samplemoe.embedding_length", 2048)
        .u32("samplemoe.attention.head_count", 32)
        .u32("samplemoe.attention.head_count_kv", 4)
        .u32("samplemoe.expert_count", 128)
        .u32("samplemoe.expert_used_count", 8)
        .u32("samplemoe.vocab_size", 150_000)
        .build()
}

fn summary(bytes: &[u8]) -> ModelSummary {
    ModelSummary::from_header(&models::gguf::read_prefix(bytes).unwrap())
}

fn target() -> Target {
    Target::Gpu {
        name: "Test graphics card".into(),
        free_bytes: 16 * GB,
        ram_free_bytes: Some(32 * GB),
    }
}

fn known(installed: Vec<Installed>, results: Vec<LocalResult>) -> Known {
    Known {
        catalog: Catalog::parse(CATALOG).unwrap(),
        installed,
        target: target(),
        usable_bytes: 16 * GB,
        results,
        plans: HashMap::new(),
        newer_kinds: false,
    }
}

/// A graphics card with `free` bytes free and 32 GB of computer memory free: [`target`]'s
/// computer, as Settings for this model sees it.
fn card(free: u64) -> Machine {
    Machine {
        backend: Some(runtime::BackendKind::Vulkan),
        gpu_free_bytes: free,
        gpu_total_bytes: 16 * GB,
        ram_free_bytes: 32 * GB,
        ram_total_bytes: 64 * GB,
        ..Machine::default()
    }
}

/// No graphics device: the processor, with `free` bytes of computer memory free.
fn processor(free: u64) -> Machine {
    Machine {
        backend: Some(runtime::BackendKind::Cpu),
        ram_free_bytes: free,
        ram_total_bytes: 64 * GB,
        ..Machine::default()
    }
}

/// The defaults of a fresh install (Automatic), and the model's own `overrides`.
fn plan_with(facts: Option<ModelFacts>, machine: Machine, overrides: ModelLoadSettings) -> Plan {
    let defaults = LocalModelSettings {
        context_auto: true,
        ..LocalModelSettings::default()
    };
    let resolved =
        crate::load_settings::resolve(&overrides, &defaults, None, facts.as_ref(), &machine);
    Plan {
        resolved,
        facts,
        machine,
        overrides,
        defaults,
        saved: true,
    }
}

fn plan_for(facts: ModelFacts, machine: Machine) -> Plan {
    plan_with(Some(facts), machine, ModelLoadSettings::default())
}

/// A header written for the test as the resolver reads it, without the model's sizes (no
/// tensor table): fit.rs's rule decides, as for such a file in Settings for this model.
fn header_facts(file_name: &str, bytes: &[u8], size: u64) -> ModelFacts {
    let s = summary(bytes);
    ModelFacts {
        file_name: file_name.into(),
        size_bytes: size,
        weights_bytes: size,
        projector_bytes: 0,
        speedup_bytes: 0,
        header: Some(HeaderFacts::from_summary(&s)),
        layers: LayerFacts::from_summary(&s, None),
    }
}

/// [`dense_bytes`] with its sizes known (32 blocks of 120 MB, input and output 300 MB each,
/// 4.44 GB in all): `placement::judge_in` decides, as for a real file.
fn sized_facts() -> ModelFacts {
    let s = summary(&dense_bytes());
    let sizes = models::LayerSizes {
        input_bytes: 300_000_000,
        output_bytes: 300_000_000,
        layers: vec![
            models::LayerSize {
                dense_bytes: 120_000_000,
                expert_bytes: 0,
            };
            32
        ],
        other_bytes: 0,
    };
    let total = sizes.total();
    ModelFacts {
        file_name: "Sample-7B-Q4_K_M.gguf".into(),
        size_bytes: total,
        weights_bytes: total,
        projector_bytes: 0,
        speedup_bytes: 0,
        header: Some(HeaderFacts::from_summary(&s)),
        layers: LayerFacts::from_summary(&s, Some(sizes)),
    }
}

/// A folder of its own under the system's temporary folder.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("compare-{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A GGUF file on disk with `bytes` as its header.
fn gguf_file(dir: &Path, rel: &str, bytes: &[u8]) -> String {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, bytes).unwrap();
    p.display().to_string()
}

fn installed(
    path: &str,
    repo: Option<&str>,
    size: u64,
    sha: Option<&str>,
    stored: StoredSummary,
) -> Installed {
    Installed {
        path: path.into(),
        repo: repo.map(str::to_string),
        file_name: file_name(path).to_string(),
        size,
        sha256: sha.map(str::to_string),
        stored,
    }
}

fn catalog_item(id: &str) -> CompareItem {
    CompareItem::Catalog {
        catalog_id: id.into(),
    }
}

fn repo_item(repo: &str, file: &str) -> CompareItem {
    CompareItem::Repo {
        repo: repo.into(),
        file: file.into(),
    }
}

fn result(kind: YourResultKind, id: &str, at: i64, passed: u32, total: u32) -> YourResult {
    YourResult {
        kind,
        id: id.into(),
        at,
        backend: Some("vulkan".into()),
        passed,
        total,
    }
}

const SHA_7B: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

// ---- Catalog items ------------------------------------------------------------------

/// A catalog entry not on this computer: the catalog's text, the uploader's facts and
/// one fit at the chosen size from the file's own header, and the user's results.
#[tokio::test]
async fn a_catalog_item_with_the_network() {
    let hub = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&dense_bytes()));
    let mine = LocalResult {
        file: "Sample-7B-Q4_K_M.gguf".into(),
        size: 4_400_000_000,
        result: result(YourResultKind::ModelCheck, "modelProfile:1", 5, 3, 3),
    };
    let other_size = LocalResult {
        size: 1,
        ..mine.clone()
    };
    let k = known(Vec::new(), vec![mine.clone(), other_size]);
    let f = facts_for(&hub, &k, catalog_item("sample-7b-q4km"), CTX).await;

    assert_eq!(f.item, catalog_item("sample-7b-q4km"));
    assert_eq!(f.title, "Sample 7B");
    assert_eq!(f.file.as_deref(), Some("Sample-7B-Q4_K_M.gguf"));
    assert_eq!(f.quant.as_deref(), Some("Q4_K_M"));
    assert_eq!(f.size_bytes, Some(5_000_000_000), "model and projector");
    assert_eq!(f.ctx, CTX);
    assert_eq!(f.problem, None);
    assert_eq!(f.installed_path, None);
    let c = f.catalog.as_ref().unwrap();
    assert_eq!(c.id, "sample-7b-q4km");
    assert_eq!(c.good_at, ["chat", "coding", "long-documents"]);
    assert_eq!(
        c.source.as_deref(),
        Some("https://huggingface.co/example-labs/Sample-7B")
    );
    assert_eq!(c.capabilities, ["tools", "vision", "thinking"]);
    assert_eq!(c.license.as_ref().unwrap().name, "apache-2.0");
    // The fit: this entry's weights and projector, the header's shape, at CTX.
    let s = summary(&dense_bytes());
    assert_eq!(
        f.fit,
        Some(fit_for(&s, 4_400_000_000, 600_000_000, CTX, &target()))
    );
    let ff = f.file_facts.as_ref().unwrap();
    assert_eq!(
        ff.parameters,
        Some(7_241_732_096),
        "Hugging Face's exact count"
    );
    assert_eq!(ff.context_length, Some(32_768));
    assert!(ff.tools && ff.thinking && ff.vision && !ff.moe);
    let h = f.hub.as_ref().unwrap();
    assert_eq!(h.downloads, Some(123_456));
    assert_eq!(
        h.card_url,
        "https://huggingface.co/example-quants/Sample-7B-GGUF"
    );
    assert_eq!(f.base_catalog, None, "an exact match needs no claim");
    assert_eq!(f.results, vec![mine.result]);
}

/// Offline, a catalog entry keeps its catalog text and says why the rest is missing.
#[tokio::test]
async fn a_catalog_item_offline() {
    let hub = FakeHub::default();
    let k = known(Vec::new(), Vec::new());
    let f = facts_for(&hub, &k, catalog_item("sample-moe-q4km"), CTX).await;
    assert_eq!(f.problem, Some(CompareProblem::Offline));
    let c = f.catalog.unwrap();
    assert_eq!(c.parameters, Some(30 * GB));
    assert_eq!(c.active_parameters, Some(3 * GB));
    assert_eq!(c.languages, ["multilingual"]);
    assert_eq!(
        c.license.unwrap().url.as_deref(),
        Some("https://example.com/model-license")
    );
    assert_eq!(f.size_bytes, Some(18_500_000_000), "both shards");
    assert_eq!(f.fit, None);
    assert_eq!(f.hub, None);
    // The listing failed, so the file was not asked for as well.
    assert_eq!(hub.head_calls.load(Ordering::SeqCst), 0);
    // Rate limited and gated read the same way.
    let busy = FakeHub::default().failing_listing("example-quants/Sample-MoE-30B-GGUF", Fail::Busy);
    let f = facts_for(&busy, &k, catalog_item("sample-moe-q4km"), CTX).await;
    assert_eq!(f.problem, Some(CompareProblem::RateLimited));
    let gated = FakeHub::default()
        .with_listing(FULL)
        .failing_head("example-quants/Sample-7B-GGUF", Fail::Gated);
    let f = facts_for(&gated, &k, catalog_item("sample-7b-q4km"), CTX).await;
    assert_eq!(f.problem, Some(CompareProblem::Gated));
    assert!(f.hub.is_some() && f.fit.is_none());
}

#[tokio::test]
async fn an_unknown_catalog_id_is_not_found() {
    let hub = FakeHub::default();
    let f = facts_for(
        &hub,
        &known(Vec::new(), Vec::new()),
        catalog_item("nope\u{202E}"),
        CTX,
    )
    .await;
    assert_eq!(f.problem, Some(CompareProblem::NotFound));
    assert_eq!(f.title, "nope[U+202E]");
    assert!(f.catalog.is_none() && f.fit.is_none());
    assert_eq!(hub.requests(), 0);
}

/// An installed catalog entry is compared from its file on this computer: the fit and
/// facts need no network, and a failed request for the uploader's extras is no warning.
#[tokio::test]
async fn an_installed_catalog_item_needs_no_network() {
    let dir = scratch("installed-catalog");
    let path = gguf_file(
        &dir,
        "example-quants/Sample-7B-GGUF/Sample-7B-Q4_K_M.gguf",
        &dense_bytes(),
    );
    let stored = StoredSummary {
        catalog_id: Some("sample-7b-q4km".into()),
        ..StoredSummary::default()
    };
    let rec = installed(
        &path,
        Some("example-quants/Sample-7B-GGUF"),
        4_400_000_000,
        Some(SHA_7B),
        stored,
    );
    let hub = FakeHub::default();
    let mut k = known(vec![rec], Vec::new());
    let plan = plan_for(
        header_facts("Sample-7B-Q4_K_M.gguf", &dense_bytes(), 4_400_000_000),
        card(16 * GB),
    );
    k.plans.insert(path.clone(), plan.clone());
    let f = facts_for(&hub, &k, catalog_item("sample-7b-q4km"), CTX).await;
    assert_eq!(f.installed_path.as_deref(), Some(path.as_str()));
    assert_eq!(f.problem, None);
    // The fit of Installed and Settings for this model, not the repository page's.
    assert!(f.fit.is_some());
    assert_eq!(f.fit, installed_fit(&plan, CTX));
    let ff = f.file_facts.unwrap();
    assert_eq!(ff.parameters, Some(7 * GB), "from the size label");
    assert!(!ff.vision, "no projector beside it");
    assert_eq!(hub.head_calls.load(Ordering::SeqCst), 0);
    std::fs::remove_dir_all(dir).ok();
}

/// 0.0.7 (P2 review m6): "Can it read images?" answers as a load chooses its image file:
/// one put next to the model after it was registered counts; one that could not be read
/// with it does not, nor does a recorded one that is gone.
#[tokio::test]
async fn an_installed_model_reads_images_as_a_load_would() {
    let dir = scratch("installed-vision");
    let path = gguf_file(
        &dir,
        "someone/Sample-GGUF/Sample-7B-Q4_K_M.gguf",
        &dense_bytes(),
    );
    let image = dir.join("someone/Sample-GGUF/mmproj-Sample-7B-F16.gguf");
    let vision = |stored: StoredSummary| {
        let k = known(
            vec![installed(&path, None, 4_400_000_000, None, stored)],
            Vec::new(),
        );
        let item = CompareItem::Installed {
            installed_path: path.clone(),
        };
        async move {
            facts_for(&FakeHub::default(), &k, item, CTX)
                .await
                .file_facts
                .unwrap()
                .vision
        }
    };
    let gone = StoredSummary {
        projector: Some(dir.join("gone-mmproj.gguf").display().to_string()),
        ..StoredSummary::default()
    };
    assert!(!vision(gone.clone()).await);
    std::fs::write(&image, vec![7u8; 64]).unwrap();
    assert!(vision(StoredSummary::default()).await, "put there later");
    assert!(vision(gone).await);
    let unreadable = StoredSummary {
        projector: Some(image.display().to_string()),
        unreadable_projectors: vec![super::super::image_file::FileStamp::of(&image).unwrap()],
        ..StoredSummary::default()
    };
    assert!(!vision(unreadable).await);
    std::fs::remove_dir_all(dir).ok();
}

/// A saved catalog id does not make another file a catalog match.
#[test]
fn a_saved_catalog_id_with_another_sha_is_not_a_match() {
    let k = known(Vec::new(), Vec::new());
    let e = &k.catalog.models["sample-7b-q4km"];
    let stored = StoredSummary {
        catalog_id: Some("sample-7b-q4km".into()),
        ..StoredSummary::default()
    };
    let other = installed("/m/x.gguf", None, 1, Some(&"f".repeat(64)), stored.clone());
    assert!(!installed_is_entry(&other, "sample-7b-q4km", e));
    let unknown_sha = installed("/m/x.gguf", None, 1, None, stored);
    assert!(installed_is_entry(&unknown_sha, "sample-7b-q4km", e));
    // The same bytes under any name or folder are the same file.
    let same = installed(
        "/elsewhere/renamed.gguf",
        None,
        1,
        Some(SHA_7B),
        StoredSummary::default(),
    );
    assert!(installed_is_entry(&same, "sample-7b-q4km", e));
    // An older download without its repository path: where downloads put the file.
    let old = installed(
        "/models/example-quants/Sample-7B-GGUF/Sample-7B-Q4_K_M.gguf",
        Some("example-quants/Sample-7B-GGUF"),
        1,
        None,
        StoredSummary::default(),
    );
    assert!(installed_is_entry(&old, "sample-7b-q4km", e));
    let near = installed(
        "/models/example-quants/Sample-7B-GGUF-v2/Sample-7B-Q4_K_M.gguf",
        Some("example-quants/Sample-7B-GGUF"),
        1,
        None,
        StoredSummary::default(),
    );
    assert!(!installed_is_entry(&near, "sample-7b-q4km", e));
    // The same on Windows, whose paths use backslashes.
    let windows = installed(
        "C:\\Users\\owner\\harnessUI\\models\\example-quants\\Sample-7B-GGUF\\Sample-7B-Q4_K_M.gguf",
        Some("example-quants/Sample-7B-GGUF"),
        1,
        None,
        StoredSummary::default(),
    );
    assert!(installed_is_entry(&windows, "sample-7b-q4km", e));
    let imported = installed(
        "/m/Sample-7B-Q4_K_M.gguf",
        None,
        4_400_000_000,
        None,
        StoredSummary::default(),
    );
    assert!(
        !installed_is_entry(&imported, "sample-7b-q4km", e),
        "a name alone is not a match"
    );
}

// ---- Repository items -----------------------------------------------------------------

/// A repository file that is a catalog entry's file (same repository and path) gets the
/// catalog's text; the fit is the file's own.
#[tokio::test]
async fn a_repo_item_that_is_a_catalog_file() {
    let hub = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&dense_bytes()));
    let k = known(Vec::new(), Vec::new());
    let item = repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q4_K_M.gguf");
    let f = facts_for(&hub, &k, item.clone(), CTX).await;
    assert_eq!(f.item, item);
    assert_eq!(
        f.catalog.as_ref().map(|c| c.id.as_str()),
        Some("sample-7b-q4km")
    );
    assert_eq!(f.title, "Sample 7B");
    assert_eq!(f.size_bytes, Some(4_400_000_000));
    let s = summary(&dense_bytes());
    assert_eq!(
        f.fit,
        Some(fit_for(&s, 4_400_000_000, 600_000_000, CTX, &target()))
    );
    assert_eq!(f.problem, None);
    // Another file of the same repository is not the catalog's file: only the uploader's
    // claim, labelled as such.
    let q8 = repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q8_0.gguf");
    let f = facts_for(&hub, &k, q8, CTX).await;
    assert_eq!(f.catalog, None);
    assert_eq!(f.title, "example-quants/Sample-7B-GGUF");
    assert_eq!(f.quant.as_deref(), Some("Q8_0"));
    assert_eq!(
        f.file_facts.as_ref().unwrap().quantization.as_deref(),
        Some("Q8_0")
    );
    let b = f.base_catalog.unwrap();
    assert_eq!(b.base_model, "example-labs/Sample-7B");
    assert_eq!(b.catalog.id, "sample-7b-q4km");
}

/// The spoofed base model: a stranger's repository that names a catalog model as its base
/// gets the publisher's text only as the uploader's claim, without the catalog's
/// capabilities, sizes, licence or fit. The same bytes as the catalog's file (equal
/// SHA-256) are an exact match wherever they were uploaded.
#[tokio::test]
async fn the_spoofed_base_model() {
    let repo = "evil-uploads/Totally-Official-GGUF";
    let hub = FakeHub::default()
        .with_listing(HOSTILE)
        .with_head(repo, summary(&moe_bytes()));
    let k = known(Vec::new(), Vec::new());
    let f = facts_for(
        &hub,
        &k,
        repo_item(repo, "Totally-Official-Q5_K_M.gguf"),
        CTX,
    )
    .await;
    assert_eq!(f.catalog, None, "never a plain catalog match");
    assert_eq!(f.title, repo);
    let b = f.base_catalog.clone().unwrap();
    assert_eq!(b.base_model, "example-labs/Sample-7B");
    assert_eq!(
        b.catalog.summary.as_deref(),
        Some("Sample 7B is a small model made for testing. It answers questions and writes code.")
    );
    assert!(b.catalog.capabilities.is_empty());
    assert_eq!(b.catalog.parameters, None);
    assert_eq!(b.catalog.license, None);
    assert!(b.catalog.languages.is_empty() && b.catalog.released.is_none());
    // The fit and the file's facts are this repository's own file's.
    let s = summary(&moe_bytes());
    assert_eq!(f.fit, Some(fit_for(&s, 5_100_000_000, 0, CTX, &target())));
    let ff = f.file_facts.as_ref().unwrap();
    assert!(ff.moe && !ff.vision);
    assert_eq!(ff.expert_count, Some(128));
    assert_eq!(ff.expert_used_count, Some(8));
    assert_eq!(ff.parameters, Some(30 * GB));
    assert_eq!(ff.active_parameters, Some(3 * GB));
    // The uploader's text is made safe.
    let h = f.hub.as_ref().unwrap();
    assert_eq!(h.author.as_deref(), Some("evil[U+202E]uploads"));
    assert!(h.gated);
    assert_eq!(h.tags, ["uncensored"]);
    let json = serde_json::to_string(&f).unwrap();
    assert!(!json.contains('\u{202E}') && !json.contains('\u{200B}'));

    // The repository's other file has the catalog file's SHA-256: the same bytes.
    let f = facts_for(
        &hub,
        &k,
        repo_item(repo, "Totally-Official-Q4_K_M.gguf"),
        CTX,
    )
    .await;
    assert_eq!(f.catalog.map(|c| c.id), Some("sample-7b-q4km".to_string()));
    assert_eq!(f.base_catalog, None);
}

// ---- Split models ---------------------------------------------------------------------

/// The SHA-256 values of the fixture catalog's split model (`sample-moe-q4km`).
const SHA_MOE_1: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const SHA_MOE_2: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
const SHA_OTHER: &str = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
const MOE_REPO: &str = "example-quants/Sample-MoE-30B-GGUF";
const MOE_FIRST: &str = "Q4_K_M/Sample-MoE-30B-Q4_K_M-00001-of-00002.gguf";

/// A listing of `repo` holding the catalog split model's two files (same paths and
/// sizes) with these SHA-256 values.
fn split_listing(repo: &str, sha_1: &str, sha_2: &str) -> String {
    serde_json::json!({
        "id": repo,
        "sha": "5555555555555555555555555555555555555555",
        "cardData": {"base_model": "example-labs/Sample-MoE-30B"},
        "siblings": [
            {"rfilename": MOE_FIRST, "size": 9_000_000_000u64,
             "lfs": {"sha256": sha_1, "size": 9_000_000_000u64}},
            {"rfilename": "Q4_K_M/Sample-MoE-30B-Q4_K_M-00002-of-00002.gguf",
             "size": 9_500_000_000u64,
             "lfs": {"sha256": sha_2, "size": 9_500_000_000u64}}
        ]
    })
    .to_string()
}

/// A split model is the catalog's only when every file is: a stranger who uploads the
/// catalog's first file beside another second file gets no catalog text (only the
/// uploader's claim), and neither does the catalog's own repository once its second file
/// changed. All files the same bytes are the same model wherever they were uploaded.
#[tokio::test]
async fn a_split_model_matches_only_when_every_file_matches() {
    let k = known(Vec::new(), Vec::new());
    let stranger = "stranger/Sample-MoE-30B-GGUF";
    for (repo, sha_2, matches) in [
        (stranger, SHA_OTHER, false),
        (MOE_REPO, SHA_OTHER, false),
        (stranger, SHA_MOE_2, true),
        (MOE_REPO, SHA_MOE_2, true),
    ] {
        let hub = FakeHub::default()
            .with_listing(&split_listing(repo, SHA_MOE_1, sha_2))
            .with_head(repo, summary(&moe_bytes()));
        let f = facts_for(&hub, &k, repo_item(repo, MOE_FIRST), CTX).await;
        let case = format!("{repo} {sha_2}");
        if matches {
            assert_eq!(
                f.catalog.map(|c| c.id).as_deref(),
                Some("sample-moe-q4km"),
                "{case}"
            );
            assert_eq!(f.title, "Sample MoE 30B", "{case}");
            assert_eq!(f.base_catalog, None, "{case}");
        } else {
            assert_eq!(f.catalog, None, "{case}");
            assert_eq!(f.title, repo, "{case}");
            // Only the uploader's claim, without the catalog's capabilities or sizes.
            let b = f.base_catalog.expect(&case);
            assert_eq!(b.catalog.id, "sample-moe-q4km");
            assert!(b.catalog.capabilities.is_empty() && b.catalog.parameters.is_none());
        }
        assert_eq!(f.size_bytes, Some(18_500_000_000), "{case}");
    }
}

/// An installed split model keeps only its first file's SHA-256, so that alone never
/// makes it a split catalog model: its repository and path, or the catalog id it was
/// downloaded with, must say so. A repository column is not "installed" because of an
/// installed copy whose first file only is the same.
#[tokio::test]
async fn an_installed_split_model_needs_more_than_its_first_file() {
    let k0 = known(Vec::new(), Vec::new());
    let e = &k0.catalog.models["sample-moe-q4km"];
    let stranger = "stranger/Sample-MoE-30B-GGUF";
    let from_stranger = installed(
        &format!("/models/{stranger}/{MOE_FIRST}"),
        Some(stranger),
        18_500_000_000,
        Some(SHA_MOE_1),
        StoredSummary {
            repo_file: Some(MOE_FIRST.into()),
            ..StoredSummary::default()
        },
    );
    assert!(!installed_is_entry(&from_stranger, "sample-moe-q4km", e));
    let from_catalog = installed(
        &format!("/models/{MOE_REPO}/{MOE_FIRST}"),
        Some(MOE_REPO),
        18_500_000_000,
        Some(SHA_MOE_1),
        StoredSummary {
            repo_file: Some(MOE_FIRST.into()),
            catalog_id: Some("sample-moe-q4km".into()),
            ..StoredSummary::default()
        },
    );
    assert!(installed_is_entry(&from_catalog, "sample-moe-q4km", e));
    let by_id_only = installed(
        "/m/renamed-00001-of-00002.gguf",
        None,
        18_500_000_000,
        Some(SHA_MOE_1),
        StoredSummary {
            catalog_id: Some("sample-moe-q4km".into()),
            ..StoredSummary::default()
        },
    );
    assert!(installed_is_entry(&by_id_only, "sample-moe-q4km", e));
    let other_first = installed(
        "/m/renamed-00001-of-00002.gguf",
        None,
        18_500_000_000,
        Some(SHA_OTHER),
        StoredSummary {
            catalog_id: Some("sample-moe-q4km".into()),
            ..StoredSummary::default()
        },
    );
    assert!(!installed_is_entry(&other_first, "sample-moe-q4km", e));
    // A single-file catalog model with the same bytes still matches by SHA-256 alone.
    let single = installed(
        "/elsewhere/renamed.gguf",
        None,
        1,
        Some(SHA_7B),
        StoredSummary::default(),
    );
    assert!(installed_is_entry(
        &single,
        "sample-7b-q4km",
        &k0.catalog.models["sample-7b-q4km"]
    ));

    // The stranger's copy, compared as installed: no catalog text.
    let k = known(vec![from_stranger.clone()], Vec::new());
    let f = facts_for(
        &FakeHub::default(),
        &k,
        CompareItem::Installed {
            installed_path: from_stranger.path.clone(),
        },
        CTX,
    )
    .await;
    assert_eq!(f.catalog, None);
    assert_eq!(f.title, "Sample-MoE-30B-Q4_K_M-00001-of-00002.gguf");

    // The stranger's repository (second file changed) while the catalog's copy is
    // installed: not that installed copy.
    let k = known(vec![from_catalog.clone()], Vec::new());
    let hub = FakeHub::default()
        .with_listing(&split_listing(stranger, SHA_MOE_1, SHA_OTHER))
        .with_head(stranger, summary(&moe_bytes()));
    let f = facts_for(&hub, &k, repo_item(stranger, MOE_FIRST), CTX).await;
    assert_eq!(f.installed_path, None);
    assert_eq!(f.catalog, None);
    // The catalog's own repository and files: that installed copy.
    let hub = FakeHub::default()
        .with_listing(&split_listing(MOE_REPO, SHA_MOE_1, SHA_MOE_2))
        .with_head(MOE_REPO, summary(&moe_bytes()));
    let f = facts_for(&hub, &k, repo_item(MOE_REPO, MOE_FIRST), CTX).await;
    assert_eq!(
        f.installed_path.as_deref(),
        Some(from_catalog.path.as_str())
    );
    assert_eq!(f.catalog.map(|c| c.id).as_deref(), Some("sample-moe-q4km"));
}

// ---- Catalog downloads ------------------------------------------------------------------

/// A catalog download saves the uploader's facts even when the comparison never read
/// them: one listing request at the catalog's pinned commit, and no file is read. When
/// it fails the download goes ahead without them.
#[tokio::test]
async fn a_catalog_download_reads_the_uploader_facts_once() {
    let k = known(Vec::new(), Vec::new());
    let e = &k.catalog.models["sample-7b-q4km"];
    let hub = FakeHub::default().with_listing(FULL);
    let (facts, parameters) = catalog_download_facts(&hub, e).await.unwrap();
    assert_eq!(facts.repo, "example-quants/Sample-7B-GGUF");
    assert_eq!(facts.downloads, Some(123_456));
    assert_eq!(
        facts.card_url,
        "https://huggingface.co/example-quants/Sample-7B-GGUF"
    );
    assert_eq!(parameters, Some(7_241_732_096));
    assert_eq!(
        *hub.asked.lock().unwrap(),
        [(
            "example-quants/Sample-7B-GGUF".to_string(),
            Some("1111111111111111111111111111111111111111".to_string())
        )]
    );
    assert_eq!(hub.head_calls.load(Ordering::SeqCst), 0);

    for fail in [Fail::Offline, Fail::Busy, Fail::Gated, Fail::Missing] {
        let hub = FakeHub::default().failing_listing("example-quants/Sample-7B-GGUF", fail);
        assert_eq!(catalog_download_facts(&hub, e).await, None, "{fail:?}");
        assert_eq!(hub.requests(), 1, "{fail:?}");
    }
}

/// Offline, a repository file keeps what needs no network: an exact catalog match by
/// repository and path. Rate limits, gated repositories and missing files are named.
#[tokio::test]
async fn repo_item_problems() {
    let k = known(Vec::new(), Vec::new());
    let item = repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q4_K_M.gguf");
    let f = facts_for(&FakeHub::default(), &k, item.clone(), CTX).await;
    assert_eq!(f.problem, Some(CompareProblem::Offline));
    assert_eq!(f.catalog.map(|c| c.id), Some("sample-7b-q4km".to_string()));
    assert_eq!(
        f.size_bytes,
        Some(4_400_000_000),
        "the same as online (a_repo_item_that_is_a_catalog_file): the file, not its projector"
    );
    assert!(f.hub.is_none() && f.fit.is_none());

    let busy = FakeHub::default().failing_listing("example-quants/Sample-7B-GGUF", Fail::Busy);
    let f = facts_for(&busy, &k, item.clone(), CTX).await;
    assert_eq!(f.problem, Some(CompareProblem::RateLimited));
    assert_eq!(busy.head_calls.load(Ordering::SeqCst), 0);

    // Gated: the listing is public, the file needs a token. What the listing says about
    // the files still shows.
    let gated = FakeHub::default()
        .with_listing(HOSTILE)
        .failing_head("evil-uploads/Totally-Official-GGUF", Fail::Gated);
    let f = facts_for(
        &gated,
        &k,
        repo_item(
            "evil-uploads/Totally-Official-GGUF",
            "Totally-Official-Q5_K_M.gguf",
        ),
        CTX,
    )
    .await;
    assert_eq!(f.problem, Some(CompareProblem::Gated));
    assert!(f.hub.as_ref().unwrap().gated);
    assert_eq!(f.fit, None);

    let full = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&dense_bytes()))
        .failing_listing("example-quants/Removed-GGUF", Fail::Missing);
    let f = facts_for(
        &full,
        &k,
        repo_item("example-quants/Removed-GGUF", "x.gguf"),
        CTX,
    )
    .await;
    assert_eq!(f.problem, Some(CompareProblem::NotFound));
    let f = facts_for(
        &full,
        &k,
        repo_item("example-quants/Sample-7B-GGUF", "Not-There-Q4_K_M.gguf"),
        CTX,
    )
    .await;
    assert_eq!(f.problem, Some(CompareProblem::NotFound));
    assert!(f.hub.is_some(), "the repository's facts are still shown");
}

/// Names that are not a repository and a GGUF file in it are refused before any request.
#[tokio::test]
async fn bad_repo_names_ask_nothing() {
    let hub = FakeHub::default().with_listing(FULL);
    let k = known(Vec::new(), Vec::new());
    for (repo, file) in [
        ("../etc", "passwd.gguf"),
        ("a/b/c", "x.gguf"),
        ("example-quants/Sample-7B-GGUF", "../x.gguf"),
        ("example-quants/Sample-7B-GGUF", "README.md"),
        ("example-quants/Sample-7B-GGUF", "C:\\x.gguf"),
    ] {
        let f = facts_for(&hub, &k, repo_item(repo, file), CTX).await;
        assert_eq!(f.problem, Some(CompareProblem::NotFound), "{repo} {file}");
    }
    assert_eq!(hub.requests(), 0);
}

/// A repository file that is installed is compared from the file on this computer, with
/// no warning when the network is down.
#[tokio::test]
async fn an_installed_repo_item_offline() {
    let dir = scratch("installed-repo");
    let path = gguf_file(
        &dir,
        "example-quants/Sample-7B-GGUF/Sample-7B-Q8_0.gguf",
        &moe_bytes(),
    );
    let stored = StoredSummary {
        repo_file: Some("Sample-7B-Q8_0.gguf".into()),
        ..StoredSummary::default()
    };
    let rec = installed(
        &path,
        Some("example-quants/Sample-7B-GGUF"),
        7_700_000_000,
        None,
        stored,
    );
    let mut k = known(vec![rec], Vec::new());
    let plan = plan_for(
        header_facts("Sample-7B-Q8_0.gguf", &moe_bytes(), 7_700_000_000),
        card(16 * GB),
    );
    k.plans.insert(path.clone(), plan.clone());
    let f = facts_for(
        &FakeHub::default(),
        &k,
        repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q8_0.gguf"),
        CTX,
    )
    .await;
    assert_eq!(f.installed_path.as_deref(), Some(path.as_str()));
    assert_eq!(f.problem, None);
    assert!(f.fit.is_some() && f.file_facts.is_some());
    assert_eq!(f.fit, installed_fit(&plan, CTX));
    assert_eq!(f.size_bytes, Some(7_700_000_000));
    std::fs::remove_dir_all(dir).ok();
}

// ---- Installed items ------------------------------------------------------------------

/// A path that is not an installed model is "not found", and nothing is read from it.
#[tokio::test]
async fn an_unknown_path_is_not_read() {
    let dir = scratch("not-installed");
    let path = gguf_file(&dir, "secret.gguf", &dense_bytes());
    let hub = FakeHub::default();
    let f = facts_for(
        &hub,
        &known(Vec::new(), Vec::new()),
        CompareItem::Installed {
            installed_path: path.clone(),
        },
        CTX,
    )
    .await;
    assert_eq!(f.problem, Some(CompareProblem::NotFound));
    assert_eq!(f.title, "secret.gguf");
    assert!(f.file_facts.is_none() && f.fit.is_none() && f.installed_path.is_none());
    assert_eq!(hub.requests(), 0);
    std::fs::remove_dir_all(dir).ok();
}

/// An installed model with facts saved at download is compared offline: the saved
/// uploader's facts, the file's header, the base-model claim, and the user's results
/// matched by file name and size (the first shard's size, as model checks remember it).
#[tokio::test]
async fn an_installed_item_with_saved_facts() {
    let dir = scratch("installed-saved");
    let bytes = dense_bytes();
    let path = gguf_file(&dir, "Sample-7B-Q8_0.gguf", &bytes);
    let saved_hub = hub_facts(
        &detail(FULL),
        "https://huggingface.co/example-quants/Sample-7B-GGUF".into(),
    );
    let stored = StoredSummary {
        quantization: Some("Q8_0".into()),
        repo_file: Some("Sample-7B-Q8_0.gguf".into()),
        hub: Some(saved_hub.clone()),
        parameters: Some(7_241_732_096),
        ..StoredSummary::default()
    };
    let rec = installed(
        &path,
        Some("example-quants/Sample-7B-GGUF"),
        7_700_000_000,
        None,
        stored,
    );
    let first_size = bytes.len() as u64;
    let check = LocalResult {
        file: "Sample-7B-Q8_0.gguf".into(),
        size: first_size,
        result: result(YourResultKind::ModelCheck, "modelProfile:a", 10, 2, 3),
    };
    let bench = LocalResult {
        file: "Sample-7B-Q8_0.gguf".into(),
        size: first_size,
        result: result(YourResultKind::Benchmark, "20261101-101010-abcd", 20, 4, 5),
    };
    let elsewhere = LocalResult {
        file: "Other.gguf".into(),
        ..check.clone()
    };
    let k = known(vec![rec], vec![check.clone(), bench.clone(), elsewhere]);
    let hub = FakeHub::default();
    let item = CompareItem::Installed {
        installed_path: path.clone(),
    };
    let f = facts_for(&hub, &k, item.clone(), CTX).await;
    assert_eq!(f.item, item);
    assert_eq!(f.title, "Sample-7B-Q8_0.gguf");
    assert_eq!(f.installed_path.as_deref(), Some(path.as_str()));
    assert_eq!(f.quant.as_deref(), Some("Q8_0"));
    assert_eq!(f.size_bytes, Some(7_700_000_000));
    assert_eq!(f.hub, Some(saved_hub));
    assert_eq!(f.catalog, None);
    assert_eq!(f.base_catalog.unwrap().catalog.id, "sample-7b-q4km");
    assert_eq!(f.file_facts.unwrap().parameters, Some(7_241_732_096));
    assert_eq!(f.results, vec![bench.result, check.result], "newest first");
    assert_eq!(f.problem, None);
    assert_eq!(hub.requests(), 0, "everything was saved");
    std::fs::remove_dir_all(dir).ok();
}

/// An installed model whose file is gone still shows what was saved for it.
#[tokio::test]
async fn an_installed_item_whose_file_is_gone() {
    let stored = StoredSummary {
        architecture: Some("sample".into()),
        size_label: Some("30B-A3B".into()),
        is_moe: true,
        expert_count: Some(128),
        expert_used_count: Some(8),
        context_length: Some(65_536),
        ..StoredSummary::default()
    };
    let rec = installed("/nowhere/Gone-Q4_K_M.gguf", None, 9, None, stored);
    let k = known(vec![rec], Vec::new());
    let f = facts_for(
        &FakeHub::default(),
        &k,
        CompareItem::Installed {
            installed_path: "/nowhere/Gone-Q4_K_M.gguf".into(),
        },
        CTX,
    )
    .await;
    let ff = f.file_facts.unwrap();
    assert_eq!(ff.parameters, Some(30 * GB));
    assert_eq!(ff.active_parameters, Some(3 * GB));
    assert_eq!(ff.expert_count, Some(128));
    assert_eq!(f.quant.as_deref(), Some("Q4_K_M"), "from the file name");
    assert_eq!(f.fit, None);
}

// ---- A model this version's model runner cannot open yet -----------------------------

/// A header naming `arch`, with the sizes of a small dense model.
fn bytes_of(arch: &str) -> Vec<u8> {
    models::gguf::testing::Writer::new()
        .str("general.architecture", arch)
        .u32(&format!("{arch}.context_length"), 8192)
        .u32(&format!("{arch}.block_count"), 8)
        .u32(&format!("{arch}.embedding_length"), 512)
        .u32(&format!("{arch}.attention.head_count"), 8)
        .u32(&format!("{arch}.attention.head_count_kv"), 2)
        .build()
}

/// The comparison's "Will it fit on this computer?" must not give a verdict for a file the
/// model runner cannot open, so its facts say whether the runner knows the file's kind, from
/// the file's own header (the exact witness).
#[test]
fn the_facts_of_a_file_say_whether_the_model_runner_knows_its_kind() {
    let facts = |arch: &str| file_facts(&summary(&bytes_of(arch)), None, false, None);
    assert_eq!(facts("qwen3").engine_knows, Some(true));
    assert_eq!(facts("inkling2_loop").engine_knows, Some(true));
    assert_eq!(facts("futurearch").engine_knows, Some(false));
    // A header with no kind cannot be opened either, and that is the file's own word.
    let nameless = models::gguf::testing::Writer::new()
        .u32("general.file_type", 15)
        .build();
    let ff = file_facts(&summary(&nameless), None, false, None);
    assert_eq!((ff.architecture, ff.engine_knows), (None, Some(false)));
}

/// A picture or speech model is not for chat whether or not the runner knows its kind (it knows
/// kokoro, a speech model): the comparison says what it is instead of "this version can't open
/// it yet", which promises an update that would change nothing. Kokoro is a voice model (0.3.0).
#[test]
fn the_facts_of_a_picture_or_speech_file_say_it_is_not_for_chat() {
    let facts = |arch: &str| file_facts(&summary(&bytes_of(arch)), None, false, None);
    for (arch, why) in [
        ("kokoro", Some(models::arch::Why::Voice)),
        ("whisper", Some(models::arch::Why::Speech)),
        ("flux", Some(models::arch::Why::Picture)),
        ("qwen3", None),
        ("futurearch", None),
    ] {
        assert_eq!(facts(arch).cant_open_why, why, "{arch}");
    }
    assert_eq!(facts("kokoro").engine_knows, Some(false));
    assert_eq!(facts("qwen3").engine_knows, Some(true));
    // An early Inkling 2 upload: the runner knows the name and cannot read the file.
    let early = models::gguf::testing::Writer::new()
        .str("general.architecture", "inkling2")
        .u32("inkling2.block_count", 48)
        .u32("inkling2.num_loops", 2)
        .build();
    let ff = file_facts(&summary(&early), None, false, None);
    assert_eq!(
        (ff.engine_knows, ff.cant_open_why),
        (Some(false), Some(models::arch::Why::Layout))
    );
    let stored = |arch: &str| StoredSummary {
        architecture: Some(arch.into()),
        ..StoredSummary::default()
    };
    let saved = stored_file_facts(&stored("kokoro"), false).unwrap();
    assert_eq!(
        (saved.engine_knows, saved.cant_open_why),
        (Some(false), Some(models::arch::Why::Voice))
    );
    let saved = stored_file_facts(&stored("whisper"), false).unwrap();
    assert_eq!(
        (saved.engine_knows, saved.cant_open_why),
        (Some(false), Some(models::arch::Why::Speech))
    );
    assert_eq!(
        stored_file_facts(&stored("qwen3"), false)
            .unwrap()
            .cant_open_why,
        None
    );
}

/// What was saved when a model was installed is that file's header too.
#[test]
fn the_saved_facts_of_an_installed_file_say_it_too() {
    let stored = |arch: &str| StoredSummary {
        architecture: Some(arch.into()),
        ..StoredSummary::default()
    };
    assert_eq!(
        stored_file_facts(&stored("futurearch"), false)
            .unwrap()
            .engine_knows,
        Some(false)
    );
    assert_eq!(
        stored_file_facts(&stored("qwen3"), false)
            .unwrap()
            .engine_knows,
        Some(true)
    );
}

/// The listing's kind is a hint (the repository's first file): with no header to read, what
/// it names is all there is, and a kind the runner does not know says so.
#[tokio::test]
async fn a_listing_alone_says_what_it_can() {
    let k = known(Vec::new(), Vec::new());
    let gated = FakeHub::default()
        .with_listing(FULL)
        .failing_head("example-quants/Sample-7B-GGUF", Fail::Gated);
    let f = facts_for(
        &gated,
        &k,
        repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q4_K_M.gguf"),
        CTX,
    )
    .await;
    let ff = f.file_facts.expect("the listing's facts");
    // The fixture's listing names a kind that is not in the list.
    assert_eq!(ff.architecture.as_deref(), Some("sample"));
    assert_eq!(ff.engine_knows, Some(false));
    assert_eq!(f.fit, None);
}

/// The fixture's listing with its kind (`gguf.architecture`) and the author's task
/// (`pipeline_tag`) replaced; `None` leaves the field out.
fn listing_naming(kind: Option<&str>, task: Option<&str>) -> String {
    let mut v: serde_json::Value = serde_json::from_str(FULL).unwrap();
    match kind {
        Some(kind) => v["gguf"]["architecture"] = kind.into(),
        None => {
            v["gguf"].as_object_mut().unwrap().remove("architecture");
        }
    }
    match task {
        Some(task) => v["pipeline_tag"] = task.into(),
        None => {
            v.as_object_mut().unwrap().remove("pipeline_tag");
        }
    }
    v.to_string()
}

/// D4: the comparison read the header of the repository's smallest file and judged the column
/// by it alone, so a good repository whose smallest file is a helper (a patch file that names
/// no kind, a draft model) read "Not checked. This file does not say what kind of model it is."
/// A column is judged as the repository's page judges it (`hub::page_kind`): the header, the
/// listing's kind and the author's task, where a header with no kind is not read, one witness
/// decides, two that agree decide and two that disagree claim nothing.
#[tokio::test]
async fn a_repository_is_judged_as_its_page_judges_it() {
    const REPO: &str = "example-quants/Sample-7B-GGUF";
    let k = known(Vec::new(), Vec::new());
    let nameless = models::gguf::testing::Writer::new()
        .u32("general.file_type", 15)
        .build();
    let early = models::gguf::testing::Writer::new()
        .str("general.architecture", "inkling2")
        .u32("inkling2.block_count", 48)
        .u32("inkling2.num_loops", 2)
        .build();
    let picture = Some(models::arch::Why::Picture);
    let layout = Some(models::arch::Why::Layout);
    type Judged<'a> = (Option<&'a str>, Option<bool>, Option<models::arch::Why>);
    // The smallest file's header, the listing's kind, the author's task, and what is judged.
    type Case<'a> = (&'a [u8], Option<&'a str>, Option<&'a str>, Judged<'a>);
    let cases: [Case; 7] = [
        // A helper that names no kind is not read: the listing's kind decides.
        (
            &nameless,
            Some("qwen35"),
            Some("text-generation"),
            (Some("qwen35"), Some(true), None),
        ),
        // The smallest file is a helper of another kind: two witnesses that disagree claim
        // nothing, and the name the runner knows is shown.
        (
            &bytes_of("deepseek4_mtp_support"),
            Some("deepseek4"),
            None,
            (Some("deepseek4"), None, None),
        ),
        // Both name a kind the runner has not learned.
        (
            &bytes_of("futurearch"),
            Some("futurearch"),
            None,
            (Some("futurearch"), Some(false), None),
        ),
        // The header alone, where the listing names no kind.
        (
            &bytes_of("qwen3"),
            None,
            None,
            (Some("qwen3"), Some(true), None),
        ),
        // Nothing names a kind: nothing is claimed (the click reads the file itself).
        (&nameless, None, Some("text-generation"), (None, None, None)),
        // The author's task speaks where nothing else was read: a picture model is not for chat.
        (
            &nameless,
            None,
            Some("text-to-image"),
            (None, Some(false), picture),
        ),
        // An early layout of a kind the runner knows, said by the header.
        (
            &early,
            Some("inkling2"),
            None,
            (Some("inkling2"), Some(false), layout),
        ),
    ];
    for (head, kind, task, expected) in cases {
        let hub = FakeHub::default()
            .with_listing(&listing_naming(kind, task))
            .with_head(REPO, summary(head));
        let f = facts_for(&hub, &k, repo_item(REPO, "Sample-7B-Q8_0.gguf"), CTX).await;
        let ff = f.file_facts.expect("the header's facts");
        assert_eq!(
            (
                ff.architecture.as_deref(),
                ff.engine_knows,
                ff.cant_open_why
            ),
            expected,
            "listing {kind:?}, task {task:?}"
        );
        // The estimate is the page's, from the same header, whatever the verdict on the kind.
        assert!(f.fit.is_some());
    }
}

/// "An early layout hidden in a file that is not the smallest": the repository is judged by
/// its smallest file, and a column is one file. Where that file's own first bytes say the chat
/// cannot open it, the column says so (as its row on the repository's page does), instead of
/// a memory verdict for a file the click then refuses.
#[tokio::test]
async fn a_column_says_what_its_own_file_is() {
    const REPO: &str = "example-quants/Sample-7B-GGUF";
    let k = known(Vec::new(), Vec::new());
    let early = models::gguf::testing::Writer::new()
        .str("general.architecture", "inkling2")
        .u32("inkling2.block_count", 48)
        .u32("inkling2.num_loops", 2)
        .build();
    let listing = listing_naming(Some("inkling2"), None);
    let column = |hub: FakeHub| async move {
        let k = known(Vec::new(), Vec::new());
        let f = facts_for(&hub, &k, repo_item(REPO, "Sample-7B-Q8_0.gguf"), CTX).await;
        let ff = f.file_facts.expect("the header's facts");
        (ff.architecture, ff.engine_knows, ff.cant_open_why)
    };
    let _ = &k;
    // The smallest file is a plain Inkling 2 that opens; the column's file is an early upload.
    let hub = FakeHub::default()
        .with_listing(&listing)
        .with_head(REPO, summary(&bytes_of("inkling2")))
        .with_kind("Sample-7B-Q8_0.gguf", &early);
    assert_eq!(
        column(hub).await,
        (
            Some("inkling2".to_owned()),
            Some(false),
            Some(models::arch::Why::Layout)
        )
    );
    // Its own bytes say it opens, or they could not be read: as the page judged the repository.
    let hub = FakeHub::default()
        .with_listing(&listing)
        .with_head(REPO, summary(&bytes_of("inkling2")))
        .with_kind("Sample-7B-Q8_0.gguf", &bytes_of("inkling2"));
    assert_eq!(
        column(hub).await,
        (Some("inkling2".to_owned()), Some(true), None)
    );
    let hub = FakeHub::default()
        .with_listing(&listing)
        .with_head(REPO, summary(&bytes_of("inkling2")));
    assert_eq!(
        column(hub).await,
        (Some("inkling2".to_owned()), Some(true), None)
    );
    // A helper of another kind among files that open (a draft model beside the model).
    let hub = FakeHub::default()
        .with_listing(&listing_naming(Some("qwen3"), None))
        .with_head(REPO, summary(&bytes_of("qwen3")))
        .with_kind("Sample-7B-Q8_0.gguf", &bytes_of("futurearch"));
    assert_eq!(
        column(hub).await,
        (Some("futurearch".to_owned()), Some(false), None)
    );
}

/// 0.3.0 (Task RW3, R3-34): a column whose own file's first bytes could not be read now
/// (offline, a busy Hugging Face) or named no kind says so, and its "will it fit" waits, as
/// its row on the repository's page says "Not checked yet". A "too many requests" is noted, so
/// the page's own reads wait too.
#[tokio::test]
async fn a_column_whose_own_file_was_not_read_says_so_and_a_busy_answer_is_noted() {
    const REPO: &str = "example-quants/Sample-7B-GGUF";
    const FILE: &str = "Sample-7B-Q8_0.gguf";
    let listing = listing_naming(Some("inkling2"), None);
    let unread = |hub: FakeHub| async move {
        let k = known(Vec::new(), Vec::new());
        let f = facts_for(&hub, &k, repo_item(REPO, FILE), CTX).await;
        f.file_facts.expect("the header's facts").file_unread
    };
    let base = || {
        FakeHub::default()
            .with_listing(&listing)
            .with_head(REPO, summary(&bytes_of("inkling2")))
    };
    // Read, and they say it opens: nothing more to say.
    assert!(!unread(base().with_kind(FILE, &bytes_of("inkling2"))).await);
    // Not read (offline), or they name no kind.
    assert!(unread(base()).await);
    assert!(unread(base().with_no_kind(FILE)).await);
    // Hugging Face said "too many requests": noted for the page's reads.
    assert!(unread(base().failing_kind(FILE, Fail::Busy)).await);
    assert!(RATE_LIMIT.limits(tokio::time::Instant::now()));
    // The repository already judged as one the chat cannot open needs no read of the file.
    let hub = FakeHub::default()
        .with_listing(&listing_naming(Some("futurearch"), None))
        .with_head(REPO, summary(&bytes_of("futurearch")));
    assert!(!unread(hub).await);
}

/// Task RW3 (C-1, the R2-16 rule followed through): where a load with the saved defaults
/// starts on ROCm (or on a development engine), a kind the pinned list lacks may open
/// (`Known::newer_kinds`, from `hub::newer_kinds_for_lists`), and a Compare column makes no
/// claim that it cannot, as the chat's model list, Installed, the page, the Download click and
/// the load do not. Where a load starts on the processor, it says so, as before.
#[tokio::test]
async fn a_kind_the_list_lacks_gets_the_loads_answer_in_a_compare_column() {
    const REPO: &str = "example-quants/Sample-7B-GGUF";
    const FILE: &str = "Sample-7B-Q8_0.gguf";
    let dir = std::env::temp_dir().join(format!("newer-{}", uuid::Uuid::new_v4()));
    let path = gguf_file(&dir, "Next-Q4_K_M.gguf", &bytes_of("futurearch"));
    let stored = StoredSummary {
        architecture: Some("futurearch".into()),
        ..StoredSummary::default()
    };
    let gone = "/nowhere/Gone-Q4_K_M.gguf";
    for newer_kinds in [false, true] {
        let k = Known {
            newer_kinds,
            ..known(
                vec![
                    installed(&path, None, 9, None, stored.clone()),
                    installed(gone, None, 9, None, stored.clone()),
                ],
                Vec::new(),
            )
        };
        let refused = |ff: &FileFacts| ff.engine_knows == Some(false);
        // A repository whose page, listing and file all name the kind.
        let hub = FakeHub::default()
            .with_listing(&listing_naming(Some("futurearch"), None))
            .with_head(REPO, summary(&bytes_of("futurearch")))
            .with_kind(FILE, &bytes_of("futurearch"));
        let ff = facts_for(&hub, &k, repo_item(REPO, FILE), CTX)
            .await
            .file_facts
            .unwrap();
        assert_eq!(refused(&ff), !newer_kinds, "a repository's file: {ff:?}");
        // The page judges the repository by the same rule (one judge, so they cannot disagree).
        let page = crate::hub::page_kind(
            Some(&summary(&bytes_of("futurearch"))),
            &detail(&listing_naming(Some("futurearch"), None)),
            newer_kinds,
        );
        assert_eq!(page.supported == Some(false), !newer_kinds, "the page");
        // A repository of a known kind whose column's own file names one the list lacks.
        let hub = FakeHub::default()
            .with_listing(&listing_naming(Some("qwen3"), None))
            .with_head(REPO, summary(&bytes_of("qwen3")))
            .with_kind(FILE, &bytes_of("futurearch"));
        let ff = facts_for(&hub, &k, repo_item(REPO, FILE), CTX)
            .await
            .file_facts
            .unwrap();
        assert_eq!(refused(&ff), !newer_kinds, "the column's own file: {ff:?}");
        // An installed file, read now, and one whose saved facts are all there is.
        for at in [path.as_str(), gone] {
            let item = CompareItem::Installed {
                installed_path: at.into(),
            };
            let ff = facts_for(&FakeHub::default(), &k, item, CTX)
                .await
                .file_facts
                .unwrap();
            assert_eq!(refused(&ff), !newer_kinds, "an installed file: {ff:?}");
        }
        // A picture model stays refused: no engine opens it as a chat model.
        let hub = FakeHub::default()
            .with_listing(&listing_naming(Some("flux"), None))
            .with_head(REPO, summary(&bytes_of("flux")));
        let ff = facts_for(&hub, &k, repo_item(REPO, FILE), CTX)
            .await
            .file_facts
            .unwrap();
        assert!(refused(&ff), "a picture model: {ff:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// D5: a header read from the first megabytes of a file can stop before the chat template
/// (the tokenizer's lists come first), and then it says nothing about tools. The column said
/// "no" for a model whose listing says it has them: the listing answers when the header could
/// not, for a repository's file and for a catalog entry alike.
#[tokio::test]
async fn the_listing_answers_for_tools_when_the_header_read_stopped_before_the_template() {
    let k = known(Vec::new(), Vec::new());
    // `moe_bytes` holds no chat template; the fixture's listing has one with tools and thinking.
    assert!(!summary(&moe_bytes()).has_chat_template);
    let hub = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&moe_bytes()));
    let f = facts_for(
        &hub,
        &k,
        repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q8_0.gguf"),
        CTX,
    )
    .await;
    let ff = f.file_facts.expect("the header's facts");
    assert!(ff.tools && ff.thinking, "{ff:?}");
    let f = facts_for(&hub, &k, catalog_item("sample-7b-q4km"), CTX).await;
    let ff = f.file_facts.expect("the header's facts");
    assert!(ff.tools && ff.thinking, "{ff:?}");
    // A header that holds a template without them is the file's own word.
    let plain = models::gguf::testing::Writer::new()
        .str("general.architecture", "sample")
        .str("tokenizer.chat_template", "{{ messages }}")
        .build();
    let hub = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&plain));
    let f = facts_for(
        &hub,
        &k,
        repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q8_0.gguf"),
        CTX,
    )
    .await;
    let ff = f.file_facts.expect("the header's facts");
    assert!(!ff.tools && !ff.thinking, "{ff:?}");
}

// ---- "Will it fit on this computer?" for an installed file (compare-fit-words) ----------

/// What Settings for this model shows for `plan` with its context fixed at `ctx`: the
/// panel's mark and its picture.
fn settings_panel(plan: &Plan) -> crate::load_settings::ModelLoadInfo {
    crate::load_settings::build_info(
        "/models/Sample-7B-Q4_K_M.gguf",
        plan.facts.as_ref().unwrap(),
        plan.overrides.clone(),
        plan.defaults.clone(),
        plan.resolved.clone(),
        &plan.machine,
        None,
    )
}

fn fixed(ctx: u32, gpu: GpuChoice) -> ModelLoadSettings {
    ModelLoadSettings {
        context: ContextChoice::Fixed(ctx),
        gpu,
        ..ModelLoadSettings::default()
    }
}

/// An installed column is judged by the one verdict of Installed and Settings for this
/// model (`placement::judge_in` with the model's own settings), with the settings panel's
/// amounts, not by the repository page's estimate: with 7.7 GB free on the card the model
/// fits there with the spare (its input layer stays on the processor), which fit.rs's
/// whole-model estimate calls "Fits with limits".
#[tokio::test]
async fn an_installed_column_is_judged_as_settings_for_this_model() {
    let facts = sized_facts();
    let plan = plan_with(
        Some(facts.clone()),
        card(7_700_000_000),
        fixed(CTX, GpuChoice::Default),
    );
    let info = settings_panel(&plan);
    let rec = installed(
        "/models/Sample-7B-Q4_K_M.gguf",
        None,
        facts.weights_bytes,
        None,
        StoredSummary::default(),
    );
    let mut k = known(vec![rec], Vec::new());
    k.plans
        .insert("/models/Sample-7B-Q4_K_M.gguf".into(), plan.clone());
    let f = facts_for(
        &FakeHub::default(),
        &k,
        CompareItem::Installed {
            installed_path: "/models/Sample-7B-Q4_K_M.gguf".into(),
        },
        CTX,
    )
    .await;
    let fit = f.fit.expect("a fit");
    // The panel's mark for this size, its picture's mark and its graphics bar's figures.
    assert_eq!(Some(fit.verdict), info.fit);
    assert_eq!(fit.verdict, Verdict::Green);
    let option = info
        .context_options
        .iter()
        .find(|o| o.choice == ContextSize::Fixed(CTX))
        .unwrap();
    assert_eq!(fit.verdict, option.fit);
    assert_eq!(fit.verdict, info.picture.mark);
    let bar = info.picture.graphics.as_ref().expect("a graphics card bar");
    assert_eq!(fit.needed_bytes, bar.need.total());
    assert_eq!(fit.available_bytes, bar.free_bytes);
    assert_eq!(fit.device, FitDevice::GraphicsCard);
    assert!(!fit.partial_offload && fit.suggested_ctx.is_none());
    // The repository page's estimate for the same file and computer says otherwise.
    let old = fit_for(
        &summary(&dense_bytes()),
        facts.weights_bytes,
        0,
        CTX,
        &Target::Gpu {
            name: "Test graphics card".into(),
            free_bytes: 7_700_000_000,
            ram_free_bytes: Some(32 * GB),
        },
    );
    assert_eq!(old.verdict, Verdict::Yellow);
}

/// The other answers follow the same judge: part of the model on the processor with As
/// much as fits; a card too small for All of it at this size, with the size Automatic
/// would choose (which the same judge marks green); the processor only, with all of the
/// model in computer memory; a file whose header cannot be read gets no answer, as in
/// Settings for this model.
#[test]
fn installed_answers_follow_the_one_verdict() {
    let facts = sized_facts();
    let check = |plan: &Plan| {
        let fit = installed_fit(plan, CTX).unwrap();
        let info = settings_panel(plan);
        assert_eq!(Some(fit.verdict), info.fit, "{fit:?}");
        assert_eq!(fit.verdict, info.picture.mark, "{fit:?}");
        (fit, info)
    };

    let (fit, info) = check(&plan_with(
        Some(facts.clone()),
        card(4 * GB),
        fixed(CTX, GpuChoice::Fit),
    ));
    assert_eq!(fit.verdict, Verdict::Yellow);
    assert!(fit.partial_offload, "part of it on the processor");
    assert_eq!(
        fit.suggested_ctx, None,
        "no size puts all of it on the card"
    );
    let bar = info.picture.graphics.unwrap();
    assert_eq!(
        (fit.needed_bytes, fit.available_bytes),
        (bar.need.total(), bar.free_bytes)
    );

    let small = plan_with(
        Some(facts.clone()),
        card(6_500_000_000),
        fixed(CTX, GpuChoice::All),
    );
    let (fit, _) = check(&small);
    assert_eq!(fit.verdict, Verdict::Yellow);
    assert!(
        fit.partial_offload,
        "the step-down would put part on the processor"
    );
    let shorter = fit.suggested_ctx.expect("a shorter memory that fits");
    assert!(shorter < u64::from(CTX), "{shorter}");
    let at_shorter = crate::offload::Placer::new(&facts, &small.machine, false)
        .unwrap()
        .judge(shorter, small.resolved.gpu, &small.resolved.fine);
    assert_eq!(at_shorter.0, Verdict::Green);

    let (fit, info) = check(&plan_with(
        Some(facts.clone()),
        processor(12 * GB),
        fixed(CTX, GpuChoice::Default),
    ));
    assert_eq!(fit.device, FitDevice::Processor);
    assert!(info.picture.graphics.is_none());
    assert_eq!(
        (fit.needed_bytes, fit.available_bytes),
        (info.picture.computer.need.total(), 12 * GB)
    );

    // Without the model's sizes: fit.rs's rule on the same memory, as the panel's marks.
    let plain = plan_with(
        Some(header_facts(
            "Sample-7B-Q4_K_M.gguf",
            &dense_bytes(),
            4_440_000_000,
        )),
        card(7_700_000_000),
        fixed(CTX, GpuChoice::Default),
    );
    let (fit, info) = check(&plain);
    assert_eq!(fit.device, FitDevice::GraphicsCard);
    // It fits the card's free memory, not with the spare: only just, as the picture says,
    // not part of it on the processor.
    assert_eq!(fit.verdict, Verdict::Yellow);
    assert_eq!(info.picture.fits, Fits::Tight);
    assert!(!fit.partial_offload && fit.needed_bytes <= fit.available_bytes);

    let unreadable = ModelFacts {
        header: None,
        layers: None,
        ..facts
    };
    assert_eq!(
        installed_fit(&plan_for(unreadable, card(16 * GB)), CTX),
        None
    );
    assert_eq!(
        installed_fit(
            &plan_with(None, card(16 * GB), ModelLoadSettings::default()),
            CTX
        ),
        None,
        "the file is gone"
    );
}

// ---- Suggested models -----------------------------------------------------------------

/// The catalog list asks nothing of the network: a fit where the header is known
/// (installed, or read earlier this session), none otherwise.
#[tokio::test]
async fn catalog_list_fetches_nothing() {
    let dir = scratch("catalog-list");
    let path = gguf_file(&dir, "Sample-Plain-Q8_0.gguf", &dense_bytes());
    let rec = installed(
        &path,
        None,
        1_200_000_000,
        Some("eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"),
        StoredSummary::default(),
    );
    let mine = LocalResult {
        file: "Sample-Plain-Q8_0.gguf".into(),
        size: 1_200_000_000,
        result: result(YourResultKind::Benchmark, "20261101-101010-abcd", 1, 1, 2),
    };
    let mut k = known(vec![rec], vec![mine.clone()]);
    let plan = plan_for(
        header_facts("Sample-Plain-Q8_0.gguf", &dense_bytes(), 1_200_000_000),
        card(16 * GB),
    );
    k.plans.insert(path.clone(), plan.clone());
    let mut hub = FakeHub::default();
    hub.cached_heads.insert(
        "example-quants/Sample-MoE-30B-GGUF".into(),
        summary(&moe_bytes()),
    );
    let list = catalog_list(&hub, &k, CTX).await;
    assert_eq!(hub.requests(), 0);
    let ids: Vec<&str> = list.iter().map(|e| e.catalog.id.as_str()).collect();
    // The entries that fit 16 GB first (by the catalog's own estimate), then the rest.
    assert_eq!(
        ids,
        ["sample-7b-q4km", "sample-plain-q8", "sample-moe-q4km"]
    );
    let by_id = |id: &str| list.iter().find(|e| e.catalog.id == id).unwrap();
    let plain = by_id("sample-plain-q8");
    assert_eq!(plain.installed_path.as_deref(), Some(path.as_str()));
    assert!(plain.fit.is_some());
    assert_eq!(
        plain.fit,
        installed_fit(&plan, CTX),
        "as Installed judges it"
    );
    assert_eq!(plain.results, vec![mine.result]);
    assert_eq!(plain.quant, "Q8_0");
    assert_eq!(plain.catalog.source, None, "an http link is not shown");
    let moe = by_id("sample-moe-q4km");
    assert_eq!(
        moe.fit,
        Some(fit_for(
            &summary(&moe_bytes()),
            18_500_000_000,
            0,
            CTX,
            &target()
        ))
    );
    assert_eq!(moe.file, "Q4_K_M/Sample-MoE-30B-Q4_K_M-00001-of-00002.gguf");
    let small = by_id("sample-7b-q4km");
    assert_eq!(small.fit, None, "not known without the network");
    assert_eq!(small.size_bytes, 5_000_000_000);
    assert_eq!(small.repo, "example-quants/Sample-7B-GGUF");
    assert_eq!(small.installed_path, None);
    // 0.4.0: the catalog's own estimate against 16 GB, one top pick, the licence id.
    assert!(small.fits);
    assert_eq!(small.licence_id, "apache-2.0");
    let picks: Vec<&str> = list
        .iter()
        .filter(|e| e.top_pick)
        .map(|e| e.catalog.id.as_str())
        .collect();
    let first_fit = list.iter().find(|e| e.fits).unwrap();
    assert_eq!(picks, [first_fit.catalog.id.as_str()]);
    std::fs::remove_dir_all(dir).ok();
}

/// With a computer too small for any entry nothing is fitting and nothing is the top pick.
#[tokio::test]
async fn top_pick_is_none_when_nothing_fits() {
    let mut k = known(vec![], vec![]);
    k.usable_bytes = GB;
    let hub = FakeHub::default();
    let list = catalog_list(&hub, &k, CTX).await;
    assert!(!list.is_empty());
    assert!(list.iter().all(|e| !e.fits && !e.top_pick));
}

// ---- Your results ---------------------------------------------------------------------

fn profile_json(
    file: &str,
    size: u64,
    backend: &str,
    chosen: Option<&str>,
    passed: &[(&str, &[bool])],
) -> Profile {
    let probe = |ok: &bool| {
        serde_json::json!({
            "probe": "toolCalling", "passed": ok, "arrival": "native", "toolFailures": 0,
            "failedEdits": 0, "blocked": 0, "steps": 1, "tokens": 1, "timeMs": 1,
            "status": "completed", "note": ""
        })
    };
    let results: Vec<serde_json::Value> = passed
        .iter()
        .map(|(label, oks)| {
            serde_json::json!({
                "label": label, "settings": {}, "toolFailures": 0,
                "passed": oks.iter().filter(|o| **o).count(),
                "probes": oks.iter().map(probe).collect::<Vec<_>>()
            })
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "version": 1,
        "identity": {"kind": "local", "file": file, "size": size, "backend": backend},
        "label": format!("{file} ({backend})"),
        "checkedAt": 1000,
        "chosen": chosen,
        "defaults": null,
        "results": results
    }))
    .unwrap()
}

fn bench_json(
    id: &str,
    model: &str,
    model_ref: &str,
    cancelled: bool,
    ran: u32,
    completed: u32,
) -> BenchRun {
    serde_json::from_value(serde_json::json!({
        "id": id, "startedAt": 2000, "finishedAt": 3000, "model": model, "modelRef": model_ref,
        "settings": {}, "toolchains": [], "cancelled": cancelled, "tasks": [],
        "totals": {"tasks": 5, "ran": ran, "completed": completed, "skipped": 5 - ran,
                   "brokenEdits": 0, "toolFailures": 0, "blocked": 0, "steps": 0,
                   "tokens": 0, "timeMs": 0}
    }))
    .unwrap()
}

#[test]
fn your_results_from_checks_and_benchmarks() {
    let chosen = profile_json(
        "m.gguf",
        42,
        "Vulkan",
        Some("Thinking off"),
        &[
            ("Default", &[true, false, false]),
            ("Thinking off", &[true, true, false]),
        ],
    );
    let none_chosen = profile_json(
        "n.gguf",
        7,
        "cpu",
        None,
        &[("Default", &[false, false, false])],
    );
    let empty = profile_json("e.gguf", 1, "cpu", None, &[]);
    let remote: Profile = serde_json::from_value(serde_json::json!({
        "version": 1, "identity": {"kind": "remote", "url": "http://h/v1", "model": "m.gguf"},
        "label": "m", "checkedAt": 1, "chosen": null, "defaults": null, "results": []
    }))
    .unwrap();
    let profiles = vec![
        ("modelProfile:1".to_string(), chosen),
        ("modelProfile:2".to_string(), none_chosen),
        ("modelProfile:3".to_string(), empty),
        ("modelProfile:4".to_string(), remote),
    ];
    let bench = vec![
        (
            bench_json(
                "20261101-101010-aaaa",
                "m.gguf (rocm)",
                "local:/models/m.gguf",
                false,
                4,
                3,
            ),
            Some(42),
        ),
        (
            bench_json(
                "20261101-101010-bbbb",
                "m.gguf (vulkan)",
                "local:/models/m.gguf",
                true,
                4,
                3,
            ),
            Some(42),
        ),
        (
            bench_json(
                "20261101-101010-cccc",
                "m.gguf (cpu)",
                "local:/gone/m.gguf",
                false,
                4,
                3,
            ),
            None,
        ),
        (
            bench_json(
                "20261101-101010-dddd",
                "m.gguf (cpu)",
                "local:/models/m.gguf",
                false,
                0,
                0,
            ),
            Some(42),
        ),
        (
            bench_json("20261101-101010-eeee", "remote", "remote:1:m", false, 4, 4),
            Some(42),
        ),
        (
            bench_json(
                "20261101-101010-ffff",
                "m.gguf (weird)",
                "local:C:\\models\\m.gguf",
                false,
                2,
                2,
            ),
            Some(42),
        ),
    ];
    let got = local_results(&profiles, &bench);
    // (file, size, id, backend, passed, total)
    type Row<'a> = (&'a str, u64, &'a str, Option<&'a str>, u32, u32);
    let summary: Vec<Row> = got
        .iter()
        .map(|r| {
            (
                r.file.as_str(),
                r.size,
                r.result.id.as_str(),
                r.result.backend.as_deref(),
                r.result.passed,
                r.result.total,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("m.gguf", 42, "modelProfile:1", Some("vulkan"), 2, 3),
            ("n.gguf", 7, "modelProfile:2", Some("cpu"), 0, 3),
            ("m.gguf", 42, "20261101-101010-aaaa", Some("rocm"), 3, 4),
            ("m.gguf", 42, "20261101-101010-ffff", None, 2, 2),
        ]
    );
    assert_eq!(got[0].result.kind, YourResultKind::ModelCheck);
    assert_eq!(got[0].result.at, 1000);
    assert_eq!(got[2].result.kind, YourResultKind::Benchmark);
    assert_eq!(got[2].result.at, 2000);
}

// ---- Small rules ----------------------------------------------------------------------

#[test]
fn size_labels() {
    assert_eq!(size_label_parameters(Some("7B")), (Some(7 * GB), None));
    assert_eq!(
        size_label_parameters(Some("0.6B")),
        (Some(600_000_000), None)
    );
    assert_eq!(
        size_label_parameters(Some("596M")),
        (Some(596_000_000), None)
    );
    assert_eq!(
        size_label_parameters(Some("1.2T")),
        (Some(1_200 * GB), None)
    );
    assert_eq!(
        size_label_parameters(Some("30B-A3B")),
        (Some(30 * GB), Some(3 * GB))
    );
    assert_eq!(size_label_parameters(Some("3B-A30B")), (Some(3 * GB), None));
    for odd in ["8x7B", "E4B", "B", "7", "-7B", "1e3B", "7 B", "", "７B"] {
        assert_eq!(size_label_parameters(Some(odd)), (None, None), "{odd:?}");
    }
    assert_eq!(size_label_parameters(None), (None, None));
}

#[test]
fn problems_from_errors() {
    assert_eq!(
        problem_of(&HfError::Network("x".into())),
        CompareProblem::Offline
    );
    assert_eq!(
        problem_of(&HfError::RateLimited(5)),
        CompareProblem::RateLimited
    );
    assert_eq!(problem_of(&HfError::NeedsToken), CompareProblem::Gated);
    assert_eq!(problem_of(&HfError::NeedsTerms), CompareProblem::Gated);
    assert_eq!(problem_of(&HfError::NotFound), CompareProblem::NotFound);
    assert_eq!(problem_of(&HfError::FileNotFound), CompareProblem::NotFound);
    assert_eq!(
        problem_of(&HfError::Http {
            status: 500,
            message: String::new()
        }),
        CompareProblem::Failed
    );
    assert_eq!(
        problem_of(&HfError::BlockedHost("x".into())),
        CompareProblem::Failed
    );
}

#[test]
fn sizes_are_clamped() {
    assert_eq!(clamp_ctx(0), 512);
    assert_eq!(clamp_ctx(8192), 8192);
    assert_eq!(clamp_ctx(u32::MAX), 1_048_576);
}

/// The JSON the comparison screen reads: every field of the contract, camelCase.
#[tokio::test]
async fn the_json_has_every_contract_field() {
    let hub = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&dense_bytes()));
    let f = facts_for(
        &hub,
        &known(Vec::new(), Vec::new()),
        catalog_item("sample-7b-q4km"),
        CTX,
    )
    .await;
    let v = serde_json::to_value(&f).unwrap();
    for key in [
        "item",
        "title",
        "file",
        "quant",
        "sizeBytes",
        "installedPath",
        "ctx",
        "fit",
        "catalog",
        "baseCatalog",
        "hub",
        "fileFacts",
        "results",
        "problem",
    ] {
        assert!(v.get(key).is_some(), "{key} missing: {v}");
    }
    assert_eq!(
        v["item"],
        serde_json::json!({"catalogId": "sample-7b-q4km"})
    );
    assert_eq!(
        v["catalog"]["goodAt"],
        serde_json::json!(["chat", "coding", "long-documents"])
    );
    assert_eq!(v["fileFacts"]["expertCount"], serde_json::Value::Null);
    // The made-up kind of the fixtures is not one the model runner knows.
    assert_eq!(v["fileFacts"]["engineKnows"], false);
    assert_eq!(v["hub"]["pipelineTag"], "text-generation");
}

// ---- Saved at download ----------------------------------------------------------------

/// A download saves its catalog id and the uploader's facts in `gguf_summary`; an import
/// of the same file later keeps them; a different file at that path does not.
#[tokio::test]
async fn facts_saved_at_download() {
    let dir = scratch("saved");
    let path = gguf_file(&dir, "Sample-7B-Q4_K_M.gguf", &moe_bytes());
    let store = store::Store::open_in_memory().unwrap();
    let hub = hub_facts(
        &detail(FULL),
        "https://huggingface.co/example-quants/Sample-7B-GGUF".into(),
    );
    let saved = SavedFacts {
        catalog_id: Some("sample-7b-q4km".into()),
        repo_file: Some("Sample-7B-Q4_K_M.gguf".into()),
        hub: Some(hub.clone()),
        parameters: Some(7_241_732_096),
        ..SavedFacts::default()
    };
    let size = std::fs::metadata(&path).unwrap().len();
    register_installed_in(
        &store,
        Path::new(&path),
        Some("example-quants/Sample-7B-GGUF".into()),
        size,
        Some(SHA_7B.into()),
        None,
        store::ModelSource::Download,
        saved,
    )
    .await
    .unwrap();
    let rec = Installed::from_record(&store.model_by_path(&path).await.unwrap().unwrap());
    assert_eq!(rec.stored.catalog_id.as_deref(), Some("sample-7b-q4km"));
    assert_eq!(
        rec.stored.repo_file.as_deref(),
        Some("Sample-7B-Q4_K_M.gguf")
    );
    assert_eq!(rec.stored.hub.as_ref(), Some(&hub));
    assert_eq!(rec.stored.parameters, Some(7_241_732_096));
    assert_eq!(rec.stored.expert_count, Some(128));
    assert_eq!(rec.stored.expert_used_count, Some(8));
    assert!(rec.stored.is_moe);

    // Offline comparison of the installed model: everything from what was saved.
    let k = known(vec![rec], Vec::new());
    let f = facts_for(
        &FakeHub::default(),
        &k,
        CompareItem::Installed {
            installed_path: path.clone(),
        },
        CTX,
    )
    .await;
    assert_eq!(f.hub, Some(hub.clone()));
    assert_eq!(f.catalog.map(|c| c.id), Some("sample-7b-q4km".to_string()));
    assert_eq!(f.title, "Sample 7B");

    // Imported again (same size): the saved facts stay.
    register_installed_in(
        &store,
        Path::new(&path),
        None,
        size,
        None,
        None,
        store::ModelSource::Import,
        SavedFacts::default(),
    )
    .await
    .unwrap();
    let rec = Installed::from_record(&store.model_by_path(&path).await.unwrap().unwrap());
    assert_eq!(rec.stored.catalog_id.as_deref(), Some("sample-7b-q4km"));
    assert_eq!(rec.stored.hub.as_ref(), Some(&hub));
    // And it is still the download it was: Delete can remove its file, and Compare knows it.
    let row = store.model_by_path(&path).await.unwrap().unwrap();
    assert_eq!(row.source, store::ModelSource::Download);
    assert_eq!(row.repo.as_deref(), Some("example-quants/Sample-7B-GGUF"));
    assert_eq!(row.sha256.as_deref(), Some(SHA_7B));

    // Another file at the same path (another size): nothing carried over.
    std::fs::write(&path, dense_bytes()).unwrap();
    let new_size = std::fs::metadata(&path).unwrap().len();
    assert_ne!(new_size, size);
    register_installed_in(
        &store,
        Path::new(&path),
        None,
        new_size,
        None,
        None,
        store::ModelSource::Import,
        SavedFacts::default(),
    )
    .await
    .unwrap();
    let rec = Installed::from_record(&store.model_by_path(&path).await.unwrap().unwrap());
    assert!(rec.stored.catalog_id.is_none() && rec.stored.hub.is_none());
    let row = store.model_by_path(&path).await.unwrap().unwrap();
    assert_eq!(row.source, store::ModelSource::Import);
    assert!(row.repo.is_none() && row.sha256.is_none());
    assert!(!rec.stored.is_moe);
    std::fs::remove_dir_all(dir).ok();
}

/// The session cache: a header at a commit is kept, the oldest goes first when full.
#[test]
fn the_session_cache_keeps_at_most_its_limit() {
    let mut map: HashMap<String, (Instant, u32)> = HashMap::new();
    for n in 0..(CACHE_MAX as u32 + 5) {
        remember(&mut map, format!("k{n}"), n);
    }
    assert_eq!(map.len(), CACHE_MAX);
    assert!(map.contains_key(&format!("k{}", CACHE_MAX + 4)));
    assert!(is_commit(&"a".repeat(40)) && !is_commit("main"));
    // Without a client nothing is cached or fetched, and the card link is still built.
    let live = LiveHub::new(None);
    assert!(live.cached_head("a/b", &"a".repeat(40), "f.gguf").is_none());
    assert_eq!(live.page_url("a/b"), "https://huggingface.co/a/b");
}

// ---- compare-fit-minors ---------------------------------------------------------------

/// With part of the model in the computer's memory on a graphics card, an installed answer
/// carries that part too (the settings panel's second bar), so the screen gives the whole
/// need and how it is split, never only the card's share. All of it on the card leaves only
/// its input part there; on the processor `needed_bytes` counts everything.
#[test]
fn an_installed_answer_says_what_goes_in_the_computers_memory() {
    let facts = sized_facts();
    // As much as fits on a 4 GB card (`installed_answers_follow_the_one_verdict`).
    let plan = plan_with(
        Some(facts.clone()),
        card(4 * GB),
        fixed(CTX, GpuChoice::Fit),
    );
    let fit = installed_fit(&plan, CTX).unwrap();
    let info = settings_panel(&plan);
    let graphics = info.picture.graphics.as_ref().unwrap();
    assert!(fit.partial_offload);
    assert_eq!(fit.needed_bytes, graphics.need.total());
    assert_eq!(fit.computer_bytes, info.picture.computer.need.total());
    let split = crate::offload::Placer::new(&facts, &plan.machine, false)
        .unwrap()
        .work(u64::from(CTX), plan.resolved.gpu, &plan.resolved.fine)
        .split;
    assert_eq!(
        fit.needed_bytes + fit.computer_bytes,
        split.gpu.total() + split.cpu.total(),
        "the whole need"
    );
    assert!(fit.needed_bytes + fit.computer_bytes > fit.available_bytes);

    // All of it on the card: only the input part (300 MB) stays in the computer's memory.
    let roomy = plan_with(
        Some(facts.clone()),
        card(16 * GB),
        fixed(CTX, GpuChoice::All),
    );
    let fit = installed_fit(&roomy, CTX).unwrap();
    assert_eq!(fit.verdict, Verdict::Green);
    assert_eq!(fit.computer_bytes, 300_000_000);
    assert_eq!(
        fit.computer_bytes,
        settings_panel(&roomy).picture.computer.need.total()
    );

    // The processor, and a file without its sizes: everything is in `needed_bytes`.
    let cpu = plan_with(
        Some(facts),
        processor(12 * GB),
        fixed(CTX, GpuChoice::Default),
    );
    let fit = installed_fit(&cpu, CTX).unwrap();
    assert_eq!(fit.computer_bytes, 0);
    assert_eq!(
        fit.needed_bytes,
        settings_panel(&cpu).picture.computer.need.total()
    );
    let plain = plan_with(
        Some(header_facts(
            "Sample-7B-Q4_K_M.gguf",
            &dense_bytes(),
            4_440_000_000,
        )),
        card(4 * GB),
        fixed(CTX, GpuChoice::Fit),
    );
    assert_eq!(installed_fit(&plain, CTX).unwrap().computer_bytes, 0);
}

/// On a graphics card a model is too large either because its part in the computer's
/// memory does not fit there (`placement::judge_in`: larger than the computer's free memory
/// less the reserve) or because the whole does not fit even with part of it there. An
/// installed answer says which (`computer_short`) and carries the computer's free memory as
/// Settings for this model's second bar shows it, so the screen can name what is short.
#[test]
fn a_too_large_answer_on_a_graphics_card_says_whether_the_computers_part_is_short() {
    let facts = sized_facts();
    let little_computer = |gpu_free: u64, ram_free: u64| Machine {
        ram_free_bytes: ram_free,
        ..card(gpu_free)
    };
    let room = |plan: &Plan| plan.machine.room(plan.resolved.gpu);

    // As much as fits with 2.5 GB of computer memory free: the card's share leaves room on
    // the card, and the computer's part is larger than the 0.5 GB the reserve leaves.
    let fit_choice = plan_with(
        Some(facts.clone()),
        little_computer(4 * GB, 2_500_000_000),
        fixed(CTX, GpuChoice::Fit),
    );
    let fit = installed_fit(&fit_choice, CTX).unwrap();
    let info = settings_panel(&fit_choice);
    assert_eq!(fit.verdict, Verdict::Red);
    assert_eq!(fit.verdict, info.picture.mark);
    assert!(
        fit.needed_bytes < fit.available_bytes,
        "the card has room for its share"
    );
    let r = room(&fit_choice);
    assert!(fit.computer_bytes > r.partial - r.whole);
    assert!(fit.computer_short, "{fit:?}");
    assert_eq!(fit.computer_free_bytes, 2_500_000_000);
    assert_eq!(fit.computer_free_bytes, info.picture.computer.free_bytes);

    // Fine control keeps the conversation memory in the computer's memory: a 16 GB card
    // could hold all of it, and 2.2 GB of computer memory free leaves 0.2 GB for its part.
    let mut kv = fixed(CTX, GpuChoice::All);
    kv.fine.kv = crate::load_settings::KvPlace::ComputerMemory;
    let kv_plan = plan_with(
        Some(facts.clone()),
        little_computer(16 * GB, 2_200_000_000),
        kv,
    );
    let fit = installed_fit(&kv_plan, CTX).unwrap();
    let info = settings_panel(&kv_plan);
    assert_eq!(fit.verdict, Verdict::Red);
    assert_eq!(fit.verdict, info.picture.mark);
    assert!(fit.needed_bytes + fit.computer_bytes < fit.available_bytes);
    assert!(fit.computer_short, "{fit:?}");
    assert_eq!(fit.computer_free_bytes, info.picture.computer.free_bytes);

    // All of it on a 2 GB card with 3 GB of computer memory free: the whole does not fit
    // even with part of it there, while the computer's part (the input part) fits.
    let all = plan_with(
        Some(facts.clone()),
        little_computer(2 * GB, 3 * GB),
        fixed(CTX, GpuChoice::All),
    );
    let fit = installed_fit(&all, CTX).unwrap();
    assert_eq!(fit.verdict, Verdict::Red);
    assert_eq!(fit.verdict, settings_panel(&all).picture.mark);
    let r = room(&all);
    assert!(fit.computer_bytes <= r.partial - r.whole);
    assert!(!fit.computer_short, "{fit:?}");
    assert_eq!(fit.computer_free_bytes, 3 * GB);

    // A model that fits is never short; the processor, Apple graphics and a file without
    // its sizes send no computer figures (their amount counts all of it).
    let roomy = plan_with(
        Some(facts.clone()),
        card(16 * GB),
        fixed(CTX, GpuChoice::All),
    );
    let fit = installed_fit(&roomy, CTX).unwrap();
    assert_eq!(fit.verdict, Verdict::Green);
    assert!(!fit.computer_short);
    assert_eq!(fit.computer_free_bytes, 32 * GB);
    let apple = Machine {
        backend: Some(runtime::BackendKind::Metal),
        ..little_computer(4 * GB, 2_500_000_000)
    };
    for machine in [processor(3 * GB), apple] {
        let plan = plan_with(Some(facts.clone()), machine, fixed(CTX, GpuChoice::Default));
        let fit = installed_fit(&plan, CTX).unwrap();
        assert_eq!(fit.verdict, Verdict::Red, "{fit:?}");
        assert!(!fit.computer_short, "{fit:?}");
        assert_eq!(fit.computer_free_bytes, 0, "{fit:?}");
    }
    let plain = plan_with(
        Some(header_facts(
            "Sample-7B-Q4_K_M.gguf",
            &dense_bytes(),
            4_440_000_000,
        )),
        little_computer(4 * GB, 2_500_000_000),
        fixed(CTX, GpuChoice::Fit),
    );
    let fit = installed_fit(&plain, CTX).unwrap();
    assert!(
        !fit.computer_short && fit.computer_free_bytes == 0,
        "{fit:?}"
    );
}

/// The repository page, and Compare's Change menu which lists the page's files, judge an
/// installed file as its column does (the same plan, the same judge), so one column never
/// gives two verdicts for one file. A file that is not installed keeps the page's estimate.
#[tokio::test]
async fn the_repository_page_judges_an_installed_file_as_its_column() {
    let facts = sized_facts();
    let plan = plan_with(
        Some(facts.clone()),
        card(7_700_000_000),
        fixed(CTX, GpuChoice::Default),
    );
    let path = "/models/example-quants/Sample-7B-GGUF/Sample-7B-Q4_K_M.gguf";
    let stored = StoredSummary {
        repo_file: Some("Sample-7B-Q4_K_M.gguf".into()),
        ..StoredSummary::default()
    };
    let rec = installed(
        path,
        Some("example-quants/Sample-7B-GGUF"),
        facts.weights_bytes,
        Some(SHA_7B),
        stored,
    );
    let mut k = known(vec![rec], Vec::new());
    k.plans.insert(path.into(), plan.clone());
    let hub = FakeHub::default()
        .with_listing(FULL)
        .with_head("example-quants/Sample-7B-GGUF", summary(&dense_bytes()));
    let row = facts_for(
        &hub,
        &k,
        repo_item("example-quants/Sample-7B-GGUF", "Sample-7B-Q4_K_M.gguf"),
        CTX,
    )
    .await;
    assert_eq!(row.installed_path.as_deref(), Some(path));
    let row_fit = row.fit.expect("a fit");
    assert_eq!(row_fit.verdict, Verdict::Green);

    // The page's files, each with the estimate `hub_repo` makes for it.
    let d = detail(FULL);
    let target = Target::Gpu {
        name: "Test graphics card".into(),
        free_bytes: 7_700_000_000,
        ram_free_bytes: Some(32 * GB),
    };
    let mut page = Vec::new();
    for v in &models::classify(&d.files).variants {
        let estimate = Some(fit_for(
            &summary(&dense_bytes()),
            v.total_size,
            0,
            CTX,
            &target,
        ));
        let fit = variant_fit(&k.installed, &k.plans, &d.id, v, CTX, estimate.clone()).await;
        page.push((v.first_file().path.clone(), estimate, fit));
    }
    let file = |name: &str| page.iter().find(|(p, ..)| p == name).unwrap().clone();
    let (_, estimate, q4) = file("Sample-7B-Q4_K_M.gguf");
    assert_eq!(
        estimate.unwrap().verdict,
        Verdict::Yellow,
        "the estimate alone says otherwise"
    );
    assert_eq!(q4, Some(row_fit));
    let (_, estimate, q8) = file("Sample-7B-Q8_0.gguf");
    assert_eq!(q8, estimate);
}

/// Plans as the test made them, with every file they were asked for.
struct CountingPlans {
    plans: HashMap<String, Plan>,
    asked: std::sync::Mutex<Vec<String>>,
}

impl Plans for CountingPlans {
    async fn plan(&self, path: &str) -> Option<Plan> {
        self.asked.lock().unwrap().push(path.to_string());
        self.plans.get(path).cloned()
    }
}

/// With 40 installed models (more than the 32 headers the app remembers for Settings for
/// this model), a comparison and Suggested models ask for the plans of the installed files
/// they show and no others: changing "Compare at" no longer reads every model's header.
#[tokio::test]
async fn forty_installed_models_plan_only_what_is_shown() {
    let dir = scratch("forty");
    let mut list = Vec::new();
    let mut plans = HashMap::new();
    for n in 0..40u32 {
        let name = format!("Local-{n:02}-Q4_K_M.gguf");
        let path = gguf_file(&dir, &name, &dense_bytes());
        let sha = format!("{n:064x}");
        list.push(installed(
            &path,
            None,
            4_400_000_000,
            Some(&sha),
            StoredSummary::default(),
        ));
        let facts = header_facts(&name, &dense_bytes(), 4_400_000_000);
        plans.insert(path, plan_for(facts, card(16 * GB)));
    }
    // One of them is the catalog's 7B file: the same SHA-256.
    list[7].sha256 = Some(SHA_7B.into());
    let paths: Vec<String> = list.iter().map(|r| r.path.clone()).collect();
    let base = known(list, Vec::new());
    let k = Known {
        catalog: base.catalog,
        installed: base.installed,
        target: base.target,
        usable_bytes: base.usable_bytes,
        results: base.results,
        plans: CountingPlans {
            plans,
            asked: Default::default(),
        },
        newer_kinds: base.newer_kinds,
    };
    let hub = FakeHub::default();
    let items = [
        CompareItem::Installed {
            installed_path: paths[3].clone(),
        },
        CompareItem::Installed {
            installed_path: paths[30].clone(),
        },
        catalog_item("sample-7b-q4km"),
    ];
    for item in items {
        let f = facts_for(&hub, &k, item, CTX).await;
        assert!(f.fit.is_some(), "{:?}", f.item);
    }
    assert_eq!(
        *k.plans.asked.lock().unwrap(),
        [paths[3].clone(), paths[30].clone(), paths[7].clone()]
    );

    k.plans.asked.lock().unwrap().clear();
    let suggested = catalog_list(&hub, &k, CTX).await;
    assert_eq!(*k.plans.asked.lock().unwrap(), [paths[7].clone()]);
    let seven = suggested
        .iter()
        .find(|e| e.catalog.id == "sample-7b-q4km")
        .unwrap();
    assert_eq!(seven.installed_path.as_deref(), Some(paths[7].as_str()));
    assert_eq!(
        seven.fit,
        installed_fit(&k.plans.plans[&paths[7]], CTX),
        "as Installed judges it"
    );
    assert_eq!(hub.requests(), 1, "only the installed 7B's own listing");
    std::fs::remove_dir_all(dir).ok();
}

/// 0.0.7 round 2: when the computer does not say how much of its memory is free, an
/// installed answer is never red or "not enough" for the part in the computer's memory
/// (unknown is not 0), and says the memory couldn't be read.
#[test]
fn an_installed_answer_with_the_computers_memory_unknown() {
    let unknown = Machine {
        ram_free_bytes: 0,
        ram_unknown: true,
        ..card(2 * GB)
    };
    let fit = installed_fit(&plan_for(sized_facts(), unknown), CTX).unwrap();
    assert!(fit.computer_unknown);
    assert!(!fit.computer_short && !fit.copies_short, "{fit:?}");
    assert_ne!(fit.verdict, Verdict::Red);
    // Known to have nothing free: too large, and the computer's part is what is short.
    let nothing = Machine {
        ram_free_bytes: 0,
        ..card(2 * GB)
    };
    let fit = installed_fit(&plan_for(sized_facts(), nothing), CTX).unwrap();
    assert_eq!(fit.verdict, Verdict::Red);
    assert!(fit.computer_short && !fit.computer_unknown, "{fit:?}");
}
