//! Local Studio model, LoRA, hardware strip, and setup plan DTOs.

use agent::media::MediaKind;
use models::gen_catalog::GenRole;
use models::sd::detect::SdVersion;
use models::sd::inspect::LoraFormat;
use models::sd::matching::RecipeKind;
use models::sd::setup::PartSource;
use models::sd::{FileLabel, Verdict};
use serde::{Deserialize, Serialize};

use super::studio_runs::{EngineStatusDto, EtaDto, MediaModelDto};

// ---- Get models (0.1.0) -----------------------------------------------------------------

/// What Get models' header says about this computer: "This computer: Radeon RX 7600, 8
/// GB graphics memory · 32 GB memory · 412 GB free".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareLineDto {
    /// The graphics device's name, or "Processor" on a computer that runs models there.
    pub device: String,
    /// A graphics card's total memory, as its probe says (its free memory with the chat
    /// model's share counted as free when the probe gives no total); on Apple silicon, the
    /// share of memory Metal may use; `None` on the processor.
    pub graphics_bytes: Option<u64>,
    /// Apple silicon: the graphics device shares the computer's memory.
    pub shared_memory: bool,
    /// The computer's memory, when the system says.
    pub ram_bytes: Option<u64>,
    /// The free space on the models folder's disk, when the system says.
    pub free_disk_bytes: Option<u64>,
}

/// A model licence as Get models and the download dialog show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenceDto {
    /// Its key among the model's licences, which parts name (`apache-2.0`).
    pub id: String,
    pub name: String,
    /// The upstream page at a pinned revision.
    pub url: String,
    /// The licence fingerprint supplied with the model metadata.
    pub sha256: String,
    /// `green`, `amber` or `red`.
    pub badge: String,
    /// What it allows for what you make: `yes`, `underRevenue`, `registration`,
    /// `withUseRules`, `unclear` or `no`.
    pub commercial: String,
    /// The yearly revenue under which commercial use is allowed, in US dollars, when
    /// `commercial` is `underRevenue` and the licence states one.
    pub revenue_limit_usd: Option<u64>,
    pub plain_words: String,
    pub obligations: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub excluded_regions: Vec<String>,
}

/// How a model's Hugging Face repository is gated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GateDto {
    /// `none`, `auto` (access at once after accepting) or `manual` (the publisher approves).
    pub mode: String,
    /// What the publisher collects when access is asked for.
    pub collects: Vec<String>,
}

/// One file of a model, as the download dialog and a set-up plan list it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartDto {
    /// The slot it fills (`diffusion`, `llm`, `t5xxl`, `vae`, …): the webview words it.
    pub role: GenRole,
    /// `owner/name` on Hugging Face; empty for a file from this computer.
    pub repo: String,
    /// Its path in the repository; for a file from this computer, where it is.
    pub path: String,
    pub size_bytes: u64,
    /// The id of its licence among the model's licences; empty for a file from this computer.
    pub licence_id: String,
    /// Its file is already in place (another model's shared part): checked, not fetched.
    pub already_here: bool,
    /// A file from this computer (the person's own), used where it is.
    pub local: bool,
}

/// Whether a model fits this computer at one size, and how long a run takes here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFitDto {
    /// `fits`, `slow`, `afterUnload` or `notHere`.
    pub word: String,
    /// The colour of the fit it would run with: `green` (whole on the device), `yellow` (one
    /// part at a time, or partly on the processor) or `red`.
    pub verdict: String,
    /// Why not, when `word` is `notHere` ("needs 6 GB of graphics memory").
    pub reason: Option<String>,
    /// The largest preset size that fits, when this size does not ("Fits at 832×480, 49
    /// frames").
    pub suggestion: Option<String>,
    /// How long a run takes here, rounded as people read it; `None` before anything was
    /// measured ("Time shown after your first run here").
    pub eta: Option<EtaDto>,
    /// Not here, or a run would take longer than 15 minutes: Studio offers a cloud model.
    pub very_slow: bool,
    /// A video that would run on the processor (this computer runs models there): very slow.
    pub video_on_processor: bool,
}

/// A model of the recommended list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEntryDto {
    /// Its catalog id (`studio_local_download`'s `{"catalog":{"entryId":…}}`).
    pub id: String,
    pub name: String,
    /// One line about what it is good for.
    pub summary: String,
    pub publisher: String,
    pub kind: MediaKind,
    /// Every part's size: a download from nothing.
    pub size_bytes: u64,
    /// The strictest licence of its parts: it decides the badge.
    pub licence: LicenceDto,
    /// Every licence shown with the download, each once: its parts', then the Studio
    /// engine's when the engine comes with it.
    pub licences: Vec<LicenceDto>,
    pub gate: GateDto,
    /// At its default size.
    pub fit: LocalFitDto,
    /// "Recommended for this computer": one per kind at most.
    pub recommended: bool,
    pub installed: bool,
    pub parts: Vec<PartDto>,
    /// What the download fetches: the parts not already in place.
    pub to_fetch_bytes: u64,
    /// The Studio engine downloads with it (Windows, before the first model).
    pub needs_engine: bool,
    /// Less than 10 GB would be left on the disk after the download.
    pub low_disk: bool,
    /// 0.8.0: output quality tier (`fast`, `high`, `flagship`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality_tier: Option<models::gen_catalog::GenQualityTier>,
    /// 0.8.0: hardware power tier (`light`, `everyday`, `heavy`, `workstation`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power_tier: Option<models::gen_catalog::GenPowerTier>,
    /// 0.8.0: suggested minimum graphics / unified memory in GB.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_vram_gb: Option<u32>,
    /// 0.8.0: structured capability tags (`nativeAudio`, `omniRef`, `motionRemix`, `audioDriven`,
    /// `startEndFrames`, `imageEdit`, `typography`, `fast`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
    /// 0.8.0: short plain-language comparison note (e.g. open alternative hint).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub similar_to: Option<String>,
}

/// An installed picture or video model. One this build cannot read (its family record hidden
/// by a newer signed catalog, a part's licence no longer known, a family this build does not
/// know), and one with no recipe yet (`needs_setup`), are listed too, so they can be deleted
/// or set up: its fit `notHere` with why, and its `model` without controls, `usable` saying
/// why.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledLocalDto {
    /// Its installed id (`studio_local_delete`, `{"installed":{"genModelId":…}}`).
    pub id: String,
    pub name: String,
    pub kind: MediaKind,
    /// Its parts' total size.
    pub size_bytes: u64,
    /// At its default size.
    pub fit: LocalFitDto,
    /// As Studio's picker offers it: free, with its controls.
    pub model: MediaModelDto,
    /// The recipe it runs with (the Model type menu's words); `None` before it is set up.
    pub recipe: Option<RecipeChoiceDto>,
    /// The engine version its model file was detected as; `None` when none was.
    pub version: Option<SdVersion>,
    /// Its set-up is untested: its recipe is not one its version runs, or its version is
    /// unknown (the person chose it): a run's settings line says "untested set-up".
    pub untested: bool,
    /// It has no recipe yet: *Set it up yourself* first.
    pub needs_setup: bool,
    /// Its recipe takes a high-noise part (a two-model video).
    pub high_noise: bool,
    /// Its recipe takes LoRAs.
    pub takes_loras: bool,
    /// The family of LoRAs it takes (its version's), when its version is known.
    pub lora_base: Option<SdVersion>,
    /// Where it came from: `catalog`, `search` or `import`.
    pub source: String,
    /// A file from this computer used where it is (not Studio's copy of it), its model file
    /// or a part's: the person's own, which deleting the model never deletes.
    pub in_place: bool,
    /// Task M1: what tells it from another installed model of its name, said beside the name
    /// wherever it is listed (`studio::apart::tell_installed_apart`); `None` when no other
    /// installed model has its name.
    pub apart: Option<crate::studio::apart::ModelApart>,
}

/// Get models (`studio_local_models`). Nothing in it comes from the network.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelsDto {
    pub hardware: HardwareLineDto,
    pub engine: EngineStatusDto,
    /// Newest first.
    pub installed: Vec<InstalledLocalDto>,
    /// The recommended list's entries that run on this computer.
    pub recommended: Vec<LocalEntryDto>,
    /// The entries that may not fit this computer, each with its reason: shown with the
    /// warning, never refused.
    pub not_here: Vec<LocalEntryDto>,
    /// The note about local models was accepted.
    pub notice_accepted: bool,
    /// This computer runs models on the processor: a video is made there, very slowly.
    pub video_on_processor: bool,
    /// The disk the installed picture and video models take, a shared file counted once.
    pub installed_bytes: u64,
    /// The entries of `recommended` not installed yet whose word is `fits` or `afterUnload`
    /// ("2 more fit this computer"); one that is only `slow` is not counted.
    pub more_fit: u32,
    /// 0.2.0 (Task S10): the LoRAs, newest first.
    pub loras: Vec<LoraDto>,
}

/// 0.2.0 (Task S10): a LoRA Studio's engine can apply (`studio::loras`), as Get models
/// and the LoRA picker list it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraDto {
    /// `hf:<owner>/<repo>:<path>` for a downloaded LoRA, `local:<SHA-256>` for an imported
    /// one: what a draft attaches.
    pub id: String,
    /// Its file's stem, as written (spaces and any Unicode kept).
    pub name: String,
    /// The version of the models it was most likely made for, from its header; `None` when
    /// that cannot be told.
    pub base: Option<SdVersion>,
    pub format: LoraFormat,
    pub size_bytes: u64,
    /// `search` (downloaded from Hugging Face) or `import` (added from this computer).
    pub source: String,
    /// The Hugging Face repository it was downloaded from; `None` when imported.
    pub repo: Option<String>,
    /// Its file is gone.
    pub missing: bool,
}

/// 0.7.0 (C9.4i): an installed ESRGAN upscaler for Make bigger (`studio::upscalers`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpscalerDto {
    pub id: String,
    pub name: String,
    pub scale: u8,
    pub size_bytes: u64,
    pub missing: bool,
}

/// A recipe a model can run with, as the Model type menu offers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecipeChoiceDto {
    /// The recipe's id (`flux1-kontext`): never shown.
    pub id: String,
    /// The recipe's own name.
    pub name: String,
    pub kind: RecipeKind,
}

/// One slot of a set-up plan and the file that fills it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedSlotDto {
    pub role: GenRole,
    /// The plan cannot run without it.
    pub required: bool,
    /// Where its file comes from; `missing` when nothing fills it.
    pub source: PartSource,
    /// `None` when the main file carries the part (`embedded`) and when nothing fills it.
    pub part: Option<PartDto>,
    /// Why Studio can't fill the slot, for a `missing` one the catalog lists on purpose
    /// (`companions.notCovered`); `None` for any other.
    pub why: Option<String>,
    /// For a `missing` slot the main file's repository can fill (Ideogram 4's second model
    /// file, D9.2), the file it offers; `None` for any other.
    pub offer: Option<OfferedFileDto>,
}

/// A file of the main file's repository the plan offers for a slot nothing fills: taking it
/// is choosing the slot's file as `{"hub": {repo, commit, path}}`, which pins it by the SHA-256
/// the listing gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfferedFileDto {
    /// `owner/name` on Hugging Face.
    pub repo: String,
    /// The commit the listing was read at.
    pub commit: String,
    /// Its path in the repository.
    pub path: String,
    pub size_bytes: u64,
}

/// What setting a model up takes (`studio_setup_plan`, and each file of a repository): its
/// recipe, each slot's file, the licences, the sizes and its fit here.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupPlanDto {
    pub recipe: RecipeChoiceDto,
    /// The recipes the model's version can run with, the default first.
    pub recipes: Vec<RecipeChoiceDto>,
    /// In the recipe's slot order.
    pub slots: Vec<PlannedSlotDto>,
    /// Every licence shown with the download, each once: its parts', then the Studio
    /// engine's when the engine comes with it.
    pub licences: Vec<LicenceDto>,
    /// Every part's size.
    pub total_bytes: u64,
    /// The parts not already on this computer: what is fetched.
    pub to_fetch_bytes: u64,
    /// At the recipe's default size.
    pub fit: LocalFitDto,
    /// Every slot the plan needs has a file.
    pub can_download: bool,
    /// Less than 10 GB would be left on the disk after the download.
    pub low_disk: bool,
    /// The Studio engine downloads with it.
    pub needs_engine: bool,
    /// The recipe was never matched to the model (the person chose it).
    pub untested: bool,
}

/// An installed model's files (`studio_model_files`, *Set it up yourself*): its recipe, the
/// recipes it can be set up as, and each slot with its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelFilesDto {
    pub gen_model_id: String,
    /// `None` for a model with no recipe yet.
    pub recipe: Option<RecipeChoiceDto>,
    /// The recipes its version runs, the default first; for an untested set-up, or a model of
    /// no recipe yet, every recipe Studio runs, by kind and then name.
    pub recipes: Vec<RecipeChoiceDto>,
    /// In the recipe's slot order: its model file `main`, its other files `installed`, a
    /// file the person chose `chosen`, one to fetch from where it comes. With no recipe yet,
    /// its own files.
    pub slots: Vec<PlannedSlotDto>,
    /// The recipe is not one its version runs, or its version is unknown.
    pub untested: bool,
    /// Every slot its recipe needs has a file.
    pub can_run: bool,
}

/// What *Set it up yourself* did (`studio_set_model_files`): the model's files as they are
/// now, or as the download that brings the missing ones makes them (`download_group`; the
/// model keeps its old set-up until it is done).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetModelFilesDto {
    pub files: ModelFilesDto,
    pub download_group: Option<String>,
}

/// A file of a repository with what Studio found it is.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoFileDto {
    pub path: String,
    pub size_bytes: u64,
    /// Its quantisation (`Q4_K_M`), when its name says.
    pub quant: Option<String>,
    pub label: FileLabel,
    /// What tells it from another file the page shows under the same name, a main file's
    /// choice or a file under the choices (`studio::apart`); `None` when no other has its
    /// name, and for a file not listed under the choices.
    pub apart: Option<crate::studio::apart::Apart>,
}

/// A main file of a searched repository that works in Studio, with its set-up plan.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFileChoiceDto {
    /// Its path in the repository (`studio_setup_plan`'s and `studio_local_download`'s
    /// `{"search":{…,"file":…}}`); a diffusers folder's UNet file.
    pub file: String,
    /// The name its choice shows: its quantisation or precision when no other choice has the
    /// same (`Q4_K_M`), else its file's name (`studio::apart::choice_names`).
    pub name: String,
    /// Its quantisation (`Q4_K_M`), when its name says; `fp16` or `fp32` for a diffusers
    /// folder.
    pub quant: String,
    pub label: FileLabel,
    /// With nothing chosen: the file's own recipe and the files the planner picks.
    pub plan: SetupPlanDto,
    /// "Best for this computer": the largest whose fit word is `fits` or `afterUnload`.
    pub best: bool,
    /// What tells it from another file the page shows under the same name, another choice or
    /// a file under the choices (`studio::apart`); `None` when no other has its name.
    pub apart: Option<crate::studio::apart::Apart>,
}

/// A searched repository at its latest commit, as Studio reads it (`studio_local_repo`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRepoDto {
    pub repo: String,
    /// The commit the listing describes; a download pins it.
    pub commit: String,
    /// The repository's owner.
    pub author: String,
    /// The model card's first paragraph in plain words, made safe (`studio::card`); `None`
    /// when the card was not read or has nothing to read.
    pub summary: Option<String>,
    /// From its files' labels, or its name's hint while files that could change it are not
    /// read.
    pub verdict: Verdict,
    /// One per main file that works, largest set-up first: one per quantisation (an A14B
    /// pair's low-noise half within its high-noise half's plan), a diffusers folder once.
    pub files: Vec<LocalFileChoiceDto>,
    /// The LoRAs among its files.
    pub loras: Vec<RepoFileDto>,
    /// Every file Studio labelled, by path.
    pub file_views: Vec<RepoFileDto>,
    /// The repository's own licence, as its label says.
    pub licence: Option<LicenceDto>,
    /// Every licence shown with its files, each once.
    pub licences: Vec<LicenceDto>,
    /// "The repository says MIT; FLUX.2 klein 4B is Apache 2.0." when its label is not its
    /// family's licence; `None` for a generic model, which has no family upstream.
    pub label_mismatch: Option<String>,
    pub gate: GateDto,
    /// Files whose header was read.
    pub read_files: u32,
    /// Files labelled not read.
    pub unread_files: u32,
    /// When a file of it can be set up by hand (*Set it up yourself*: weights the engine does
    /// not recognise, or a file whose header was not read for the budget or a failed read):
    /// the model types it may be set up as, every recipe Studio runs, by kind and then name.
    /// Empty otherwise.
    pub by_hand_recipes: Vec<RecipeChoiceDto>,
}

/// A picture or video repository Hugging Face found.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSearchHitDto {
    /// `owner/name`.
    pub repo: String,
    /// The owner.
    pub author: String,
    pub downloads: u64,
    pub likes: u64,
    /// When it last changed, as Hugging Face gives it.
    pub updated_at: Option<String>,
    /// `none`, `auto` or `manual`, as [`GateDto::mode`] says it.
    pub gated: String,
    /// The repository's own licence label (`apache-2.0`), as it gives it.
    pub license_label: Option<String>,
    /// From its files' labels once it was opened (`exact`), else from its name.
    pub verdict: Verdict,
    pub exact: bool,
}

/// A Hugging Face search for picture or video models: one page, matching models first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSearchPage {
    pub items: Vec<LocalSearchHitDto>,
}

/// What a search looks for: `pictures`, `video` or `loras`.
pub type SearchFilter = models::hf::GenSearchKind;

/// The person's choices for a set-up: another recipe, and files for some slots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupChoice {
    /// A recipe id; `None` keeps the file's own.
    pub recipe: Option<String>,
    #[serde(default)]
    pub overrides: Vec<SlotOverride>,
}

/// A file the person chose for one slot.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotOverride {
    pub role: GenRole,
    pub file: SlotFile,
}

/// Where a chosen file is: `{"hub":{…}}`, `{"installed":{…}}`, `{"disk":{…}}` or `"none"`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SlotFile {
    /// A file of a Hugging Face repository at a commit.
    Hub {
        repo: String,
        commit: String,
        path: String,
    },
    /// The file an installed model uses for `role`.
    Installed { gen_model_id: String, role: GenRole },
    /// A file on this computer: untrusted, checked before it is read.
    Disk { path: String },
    /// No file: clears an optional slot.
    None,
}
