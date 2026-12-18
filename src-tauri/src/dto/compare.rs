//! Model comparison, catalog list, and memory placement DTOs.

use serde::{Deserialize, Serialize};

// ---- Model comparison (0.0.5 item 4; commands in hub.rs, WP4a) ---------------------

/// One model to compare: exactly one of a catalog entry, a file in a Hugging Face
/// repository, or an installed file. JSON: `{"catalogId": "…"}`, `{"repo": "…", "file":
/// "…"}` or `{"installedPath": "…"}`; anything else (none, two, unknown keys, a repo
/// without its file) is refused when read.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "CompareItemWire", into = "CompareItemWire")]
pub enum CompareItem {
    /// An entry of the signed catalog, by id.
    Catalog { catalog_id: String },
    /// A GGUF file in a Hugging Face repository (`owner/name`, path in the repository).
    Repo { repo: String, file: String },
    /// A model file on this computer, by path.
    Installed { installed_path: String },
}

/// The JSON form of [`CompareItem`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CompareItemWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    catalog_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    installed_path: Option<String>,
}

impl TryFrom<CompareItemWire> for CompareItem {
    type Error = String;
    fn try_from(w: CompareItemWire) -> Result<Self, Self::Error> {
        match (w.catalog_id, w.repo, w.file, w.installed_path) {
            (Some(catalog_id), None, None, None) => Ok(Self::Catalog { catalog_id }),
            (None, Some(repo), Some(file), None) => Ok(Self::Repo { repo, file }),
            (None, None, None, Some(installed_path)) => Ok(Self::Installed { installed_path }),
            _ => Err(
                "A model to compare names exactly one of: a catalog id, a repository \
                 and file, or an installed file."
                    .to_string(),
            ),
        }
    }
}

impl From<CompareItem> for CompareItemWire {
    fn from(item: CompareItem) -> Self {
        match item {
            CompareItem::Catalog { catalog_id } => Self {
                catalog_id: Some(catalog_id),
                ..Self::default()
            },
            CompareItem::Repo { repo, file } => Self {
                repo: Some(repo),
                file: Some(file),
                ..Self::default()
            },
            CompareItem::Installed { installed_path } => Self {
                installed_path: Some(installed_path),
                ..Self::default()
            },
        }
    }
}

/// A licence: its name (or SPDX id) and a link to its text when known.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseFacts {
    pub name: String,
    pub url: Option<String>,
}

/// Curated facts from the signed catalog (D6 source 1, "From the publisher's model card").
/// Attached to a column only on an exact match (sha256, repo + file, or catalog id).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFacts {
    /// The catalog id.
    pub id: String,
    /// The display name from the catalog.
    pub name: String,
    /// A verbatim quote of at most two sentences from the publisher's model card.
    pub summary: Option<String>,
    /// The URL of the publisher's model card the summary is quoted from.
    pub source: Option<String>,
    /// Keys from the fixed vocabulary: chat, writing, coding, reasoning, math, tools,
    /// images, long-documents, languages, speed (unknown keys are dropped when read).
    pub good_at: Vec<String>,
    pub publisher: Option<String>,
    /// Parameters, in units (9 billion is 9000000000).
    pub parameters: Option<u64>,
    /// For a mixture of experts: parameters used at a time.
    pub active_parameters: Option<u64>,
    pub languages: Vec<String>,
    /// Release date as written in the catalog (`YYYY-MM-DD` or `YYYY-MM`).
    pub released: Option<String>,
    /// The catalog's capabilities: `tools`, `vision`, `thinking`.
    pub capabilities: Vec<String>,
    pub license: Option<LicenseFacts>,
}

/// Catalog text shown for a Hugging Face repository whose uploader names that catalog
/// model's source as its base model. Shown only under "The uploader says this is made
/// from <base model>. That model's publisher says:", never as a plain catalog match and
/// never with the catalog's capabilities or fit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseModelFacts {
    /// The base model as the uploader wrote it (sanitised).
    pub base_model: String,
    /// The catalog entry whose source is that base model.
    pub catalog: CatalogFacts,
}

/// What the Hugging Face uploader lists (D6 source 2, "The uploader lists"). All text is
/// sanitised (bidi and zero-width characters made visible) and capped at 300 characters;
/// unknown tags are dropped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HubFacts {
    /// `owner/name`.
    pub repo: String,
    /// The account that uploaded the repository.
    pub author: Option<String>,
    pub pipeline_tag: Option<String>,
    pub base_model: Option<String>,
    pub languages: Vec<String>,
    pub license: Option<LicenseFacts>,
    /// Known tags only.
    pub tags: Vec<String>,
    pub downloads: Option<u64>,
    pub likes: Option<u64>,
    /// As Hugging Face reports it (an ISO 8601 time).
    pub last_modified: Option<String>,
    pub gated: bool,
    /// The repository page, opened through the destination-confirm dialog
    /// ("Show model card").
    pub card_url: String,
}

/// Facts read from the GGUF file's header (before download from its first bytes, or
/// saved at download in `gguf_summary`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFacts {
    pub architecture: Option<String>,
    /// Whether this version's model runner knows the file's kind. `Some(false)` is the file's
    /// own header (or the listing's kind, for a repository whose header could not be read), and
    /// the comparison then gives no "will it fit" verdict: the memory estimate has no rule for
    /// a kind the runner does not know, and the model cannot open anyway. `None`: not known.
    pub engine_knows: Option<bool>,
    /// Set with `engine_knows == Some(false)` when no newer version would change it: a picture,
    /// video or speech model. The comparison then says what it is, not "can't open it yet".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cant_open_why: Option<models::arch::Why>,
    pub parameters: Option<u64>,
    /// The context the model was trained for ("Longest conversation it was made for").
    pub context_length: Option<u64>,
    /// The chat template can call tools.
    pub tools: bool,
    /// The chat template can think.
    pub thinking: bool,
    /// An image projector comes with it.
    pub vision: bool,
    /// A mixture of experts.
    pub moe: bool,
    /// The quantisation name (`Q4_K_M`).
    pub quantization: Option<String>,
    /// 0.0.5: for a mixture of experts, how many experts it has and how many it uses for
    /// each token (from the header); `None` for other models.
    pub expert_count: Option<u64>,
    pub expert_used_count: Option<u64>,
    /// 0.0.5: for a mixture of experts, the parameters used at a time ("35 billion, using
    /// 3 billion at a time"), when they can be worked out from the file; `None` otherwise.
    pub active_parameters: Option<u64>,
    /// 0.3.0 (Task RW3): a repository's file whose own first bytes could not be read now (the
    /// network, a busy Hugging Face) or named no kind. The comparison then gives no "will it
    /// fit" verdict for it yet, as its row on the repository's page says "Not checked yet".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub file_unread: bool,
}

/// Which kind of local result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum YourResultKind {
    /// A 0.0.4 model check ("Tested settings").
    ModelCheck,
    /// A coding benchmark run.
    Benchmark,
}

/// One of the user's own results with this model file on this computer (D6 source 3,
/// "Your results"), matched by file name and size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YourResult {
    pub kind: YourResultKind,
    /// The profile's settings key or the benchmark run's id, to open it.
    pub id: String,
    /// When it ran (milliseconds since 1970).
    pub at: i64,
    /// The backend it ran on (`vulkan`, `cpu`…).
    pub backend: Option<String>,
    pub passed: u32,
    pub total: u32,
}

/// Why some facts of a column are missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompareProblem {
    /// Hugging Face could not be reached.
    Offline,
    /// Hugging Face answered 429.
    RateLimited,
    /// The repository needs a Hugging Face token (or its terms accepted).
    Gated,
    /// The repository, file, catalog entry or installed file was not found.
    NotFound,
    /// Anything else.
    Failed,
}

/// Everything known about one model to compare (`compare_facts`). The webview picks the
/// answer to each row from these parts and names the part as the row's source.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareFacts {
    /// The item asked for, as given.
    pub item: CompareItem,
    /// A short name for the column (catalog name, repository id, or file name).
    pub title: String,
    /// The GGUF file the column is about (the first part of a split model).
    pub file: Option<String>,
    /// The quantisation name from the file name or header (`Q4_K_M`).
    pub quant: Option<String>,
    /// Download size of all the model's files, in bytes.
    pub size_bytes: Option<u64>,
    /// The path when this model is installed on this computer.
    pub installed_path: Option<String>,
    /// The context the fit was checked at ("Compare at …").
    pub ctx: u32,
    /// One fit verdict at `ctx` ("Will it fit on this computer?").
    pub fit: Option<models::FitResult>,
    /// Exact catalog match only.
    pub catalog: Option<CatalogFacts>,
    /// The uploader names a catalog model's source as its base model.
    pub base_catalog: Option<BaseModelFacts>,
    /// From Hugging Face (known, or fetched for this one repository).
    pub hub: Option<HubFacts>,
    /// From the GGUF header.
    pub file_facts: Option<FileFacts>,
    /// The user's own results with this file.
    pub results: Vec<YourResult>,
    /// Why facts are missing, if some are.
    pub problem: Option<CompareProblem>,
}

/// One entry of the signed catalog for Suggested models (`catalog_list`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogListEntry {
    pub catalog: CatalogFacts,
    /// `owner/name` on Hugging Face.
    pub repo: String,
    /// The first model file's path in the repository.
    pub file: String,
    /// The quantisation as the catalog names it.
    pub quant: String,
    /// Download size of every file (model parts and projector), in bytes.
    pub size_bytes: u64,
    /// One fit verdict at the context asked for.
    pub fit: Option<models::FitResult>,
    /// The path when this entry is installed.
    pub installed_path: Option<String>,
    /// The user's own results with this file.
    pub results: Vec<YourResult>,
    /// 0.4.0: whether the catalog's own estimate says it fits this computer (the first-run
    /// rule). Not a measurement; the file's own fit is `fit`.
    pub fits: bool,
    /// 0.4.0: exactly one entry, the first that fits (the tested pick when there is one),
    /// is the top pick; none when nothing fits.
    pub top_pick: bool,
    /// 0.4.0: the SPDX id of the entry's licence; the screen puts it in plain words.
    pub licence_id: String,
}

/// 0.0.6 item 6 (WP10d): what the loaded model takes on its graphics device. JSON
/// `{"name": "AMD Radeon RX 9070 XT", "use": {"model": …, "context": …, "compute": …,
/// "imageReader": …}}`.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsUse {
    /// The probe's description of the device ("Graphics card" / "Apple graphics" when not
    /// known).
    pub name: String,
    #[serde(rename = "use")]
    pub parts: models::placement::Parts,
}

/// 0.0.6 item 6 (WP10d): where the loaded model went ("Where the model went" in the usage
/// menu; WP2's "part on the processor" note).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    /// `None` when nothing is on a graphics device.
    pub graphics: Option<GraphicsUse>,
    pub computer: models::placement::Parts,
    /// llama.cpp's units ("of 41 layers"), when the model's sizes are known.
    pub units: Option<u32>,
    /// `None`: only amounts are known.
    pub layers_on_graphics: Option<u32>,
    /// Blocks on the card whose expert parts are on the processor (mixture of experts).
    pub expert_layers_on_processor: Option<u32>,
    /// As much as fits: the count is worked out from the bytes ("About").
    pub layers_about: bool,
    /// Fine control chose the layers or expert parts.
    pub custom: bool,
}
