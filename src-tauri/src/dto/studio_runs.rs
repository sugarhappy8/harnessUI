//! Studio creation runs, estimates, media models, and engine status DTOs.

use agent::media::{
    Company, EndpointCompany, MediaKind, MediaModel, ParamSpec, Price, RefRole, Routing,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::AppError;
use crate::studio::prefs::RunTarget;
use crate::studio::spend::ConfirmReason;

// ---- Studio runs (0.1.0) ----------------------------------------------------------------------

/// A press of Create, as the webview sends it to `studio_start` (and to the estimate and the
/// preview, which send nothing anywhere).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRequest {
    /// Made once per press, so the same press sent twice makes one run.
    pub client_token: String,
    /// An endpoint, or this computer.
    pub target: RunTarget,
    /// Pictures or video; it must be the model's kind.
    pub kind: MediaKind,
    /// The model's id at the target.
    pub model: String,
    /// The prompt, sent as written.
    pub prompt: String,
    /// The model's typed settings, by key; a setting left out is not sent.
    pub params: Map<String, Value>,
    /// Extra settings (JSON), by name.
    pub extra: Map<String, Value>,
    /// The added pictures, by their name in the gallery's `refs/`.
    pub refs: Vec<RefInput>,
    /// Which companies may run an OpenRouter request.
    pub routing: Option<Routing>,
}

/// An added picture in a [`StartRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefInput {
    /// Its SHA-256, the name it is kept under in the gallery's `refs/`.
    pub sha256: String,
    /// What it is for.
    pub role: RefRole,
}

/// An added picture of a run, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RefDto {
    /// Its SHA-256.
    pub sha256: String,
    /// Its media type.
    pub mime: String,
    /// Its size.
    pub size_bytes: u64,
    /// What it was for, when recorded.
    pub role: Option<RefRole>,
}

/// Why a run ended without its results: a four-part error plus what the company said. It is
/// kept as the run's error JSON, so it always carries `charged`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunErrorDto {
    /// The error code, for example `studio_blocked`.
    pub code: String,
    /// What happened, in plain words.
    pub message: String,
    /// What the user can do.
    pub next_step: String,
    /// Details for a bug report.
    pub details: String,
    /// Whether the run was charged; `None` when that is not known.
    pub charged: Option<bool>,
    /// The company's request id, for an appeal.
    pub request_id: Option<String>,
    /// `openrouter`, `openai` or `local`.
    pub company: String,
    /// Where a safety filter stopped it (`prompt` or `output`), when the company said.
    pub stage: Option<String>,
}

/// One file a run made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputDto {
    /// Its id.
    pub id: String,
    /// The run that made it.
    pub run_id: String,
    /// Its place among the run's files, from 0.
    pub idx: u32,
    /// Its media type, read from its bytes.
    pub mime: String,
    /// Its size.
    pub size_bytes: u64,
    /// Its width in pixels, when known.
    pub width: Option<u32>,
    /// Its height in pixels, when known.
    pub height: Option<u32>,
    /// A video's length, when known.
    pub duration_ms: Option<u64>,
    /// The seed it was made with, when known.
    pub seed: Option<u64>,
    /// Starred by the user.
    pub starred: bool,
    /// Whether its thumbnail was made.
    pub has_thumb: bool,
    /// Its absolute path in the gallery folder.
    pub path: String,
}

/// A Studio run as the webview shows it (`studio-progress`, `studio_runs`, `studio_live`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDto {
    /// Its id.
    pub id: String,
    /// Which state of a run is newest: one count for every run, taken just before the row is
    /// read, so of two copies of the same run (an event, a command's answer) the webview keeps
    /// the one with the higher number.
    pub seq: u64,
    /// Pictures or video.
    pub kind: MediaKind,
    /// `cloud` or `local`.
    pub runs_on: String,
    /// The endpoint; `None` for a run on this computer or once the endpoint is deleted.
    pub provider_id: Option<i64>,
    /// The endpoint's name when the run was made.
    pub provider_name: String,
    /// The endpoint's host when the run was made.
    pub provider_host: String,
    /// The company OpenRouter ran it at, by name, when known.
    pub upstream: Option<String>,
    /// The model's id.
    pub model: String,
    /// The model's name as shown.
    pub model_label: String,
    /// The prompt.
    pub prompt: String,
    /// The typed settings sent (with the seed Studio picked).
    pub params: Map<String, Value>,
    /// The extra settings, as the user set them.
    pub extra: Map<String, Value>,
    /// The routing sent.
    pub routing: Option<Routing>,
    /// The added pictures.
    pub refs: Vec<RefDto>,
    /// `queued`, `sending`, `waiting`, `running`, `downloading`, `done`, `failed`,
    /// `blocked`, `cancelled` or `interrupted`.
    pub status: String,
    /// Whether Studio is following the run now (queued, or its task is running).
    pub watching: bool,
    /// A video still not ready after the watch limit, no longer checked (Task A14).
    pub stale: bool,
    /// The company's id for the request or job.
    pub remote_id: Option<String>,
    /// Progress from 0 to 1, when reported.
    pub progress: Option<f64>,
    /// The estimate in US dollars; `None` when the price was unknown.
    pub estimate_usd: Option<f64>,
    /// What the company charged, in US dollars, when known.
    pub cost_usd: Option<f64>,
    /// Why it ended without its results.
    pub error: Option<RunErrorDto>,
    /// Unix ms when it was made.
    pub created_at: i64,
    /// Unix ms when sending (or the engine) started.
    pub started_at: Option<i64>,
    /// Unix ms when it ended.
    pub finished_at: Option<i64>,
    /// Its files, in order.
    pub outputs: Vec<OutputDto>,
    /// Its place in its endpoint's queue, from 1, while it waits for a free place.
    pub queue_position: Option<u32>,
    /// How long a local run takes; `None` for a cloud run.
    pub eta: Option<EtaDto>,
    /// A local run's stage and steps; `None` for a cloud run.
    pub local: Option<LocalRunDto>,
}

/// How long a local run takes. The backend always fills it through
/// `gen_eta::round_for_display` (`left_ms` included), so every view shows the same time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtaDto {
    /// The shortest time it should take, in ms.
    pub low_ms: u64,
    /// The longest time it should take, in ms.
    pub high_ms: u64,
    /// Measured on this computer (else the catalog's first guess).
    pub measured: bool,
    /// During a run: the time left, in ms.
    pub left_ms: Option<u64>,
}

/// Where a run on this computer is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalRunDto {
    /// `loading`, `readingPrompt`, `drawing`, `decoding` or `saving`.
    pub stage: Option<String>,
    /// The step being drawn.
    pub step: Option<u32>,
    /// The steps of each picture.
    pub steps: Option<u32>,
    /// The picture being drawn.
    pub picture: Option<u32>,
    /// The pictures the run makes.
    pub pictures: Option<u32>,
    /// The pass being run.
    pub pass: Option<u32>,
    /// The passes the run makes.
    pub passes: Option<u32>,
    /// What a queued local run waits for: `reply` (a chat reply being written), `studioJob`,
    /// `answer` (the user's answer about unloading the chat model) or `chatModelLoading` (a
    /// chat model starting, which goes first). `studioJob` is a defensive value, unreachable in
    /// 0.1.0: the single local queue never lets two Studio jobs ask for the graphics card at
    /// once, so a run behind another shows `queue_position` instead.
    pub waiting_for: Option<String>,
    /// The path of the chat model unloaded to make room.
    pub unloaded_chat: Option<String>,
    /// The engine is trying again with less memory.
    pub retrying: bool,
    /// No progress for 10 minutes.
    pub stalled: bool,
    /// The device it runs on, as shown.
    pub device: Option<String>,
    /// The Studio engine's build number.
    pub engine_build: Option<u32>,
    /// How long it has run, in ms.
    pub elapsed_ms: Option<u64>,
    /// Its files are labelled as AI-made.
    pub labelled: bool,
    /// It runs beside the loaded chat model.
    pub alongside: bool,
    /// It runs on the processor.
    pub on_processor: bool,
    /// Monotonic counter bumped whenever a whole preview PNG is ready for this run (0.7.0 C9.1).
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub preview_version: u32,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

/// The daily limit as it stands for a run.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitDto {
    /// The limit in US dollars; `None` when it is off.
    pub limit_usd: Option<f64>,
    /// What ended and finished runs spent today, in US dollars.
    pub spent_today_usd: f64,
    /// What runs still going count, in US dollars.
    pub pending_usd: f64,
    /// Whether `spend::check_limit` would allow this run (`true`: it may be sent).
    pub would_pass: bool,
    /// Why it would not: `over` (it would take today's spending past the limit) or
    /// `unknownNeedsReserve` (its price is unknown and less than `reserve_usd` of the limit is
    /// left); `None` when it would pass.
    pub refusal: Option<LimitRefusalDto>,
    /// What a run whose price is unknown counts against the limit, in US dollars.
    pub reserve_usd: f64,
}

/// Why the daily limit refuses a run (`LimitDto::refusal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitRefusalDto {
    Over,
    UnknownNeedsReserve,
}

/// What a run would cost and meet before it is sent, without sending anything.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EstimateDto {
    /// The estimate in US dollars; `None` when the price is unknown.
    pub usd: Option<f64>,
    /// Why the run would ask before it is sent; empty when it would not.
    pub reasons: Vec<ConfirmReason>,
    /// The amount from which a cloud run asks, in US dollars; `None` when that is off.
    pub confirm_at_usd: Option<f64>,
    /// The daily limit as it stands for this run.
    pub limit: LimitDto,
    /// A plain sentence for each setting the model would refuse.
    pub invalid: Vec<String>,
    /// How long a local run takes; `None` for a cloud run.
    pub eta: Option<EtaDto>,
    /// Whether a local run fits this computer; `None` for a cloud run.
    pub local: Option<LocalEstimateDto>,
    /// Short-lived single-use confirmation token issued when a cloud run requires confirmation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm_token: Option<String>,
}

/// Whether a local run fits this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEstimateDto {
    /// `fits`, `slow`, `afterUnload` or `notHere`.
    pub fit: String,
    /// The chat model would be unloaded to make room.
    pub unload_chat: bool,
    /// The run would take longer than 15 minutes, or runs on the processor.
    pub very_slow: bool,
    /// The run would take longer than 15 minutes.
    pub over_15_min: bool,
    /// Why it does not fit, when `fit` is `notHere` ("needs 6 GB of graphics memory").
    pub reason: Option<String>,
}

/// Today's spending and the gallery's size, for Studio's top bar and Settings → Studio.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageDto {
    /// What ended and finished cloud runs spent today, in US dollars.
    pub spent_today_usd: f64,
    /// What cloud runs still going count, in US dollars.
    pub pending_usd: f64,
    /// The daily limit in US dollars; `None` when it is off.
    pub limit_usd: Option<f64>,
    /// The gallery folder.
    pub folder: String,
    /// The bytes of the results and added pictures kept.
    pub bytes: u64,
    /// The pictures kept.
    pub pictures: u64,
    /// The videos kept.
    pub videos: u64,
}

// ---- Studio models and the gallery's pages (0.1.0) --------------------------------------------

/// A model's price as the picker hints it: per what, and the lowest and highest price of one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceHintDto {
    /// `image`, `second`, `token`, `unknown` or `free`.
    pub unit: String,
    /// The lowest price of one picture or one second, in US dollars, when there is a number.
    pub low: Option<f64>,
    /// The highest price of one picture or one second, in US dollars, when there is a number.
    pub high: Option<f64>,
}

/// A picture or video model as Studio's picker shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaModelDto {
    /// The id sent to the company.
    pub id: String,
    /// The name shown.
    pub display_name: String,
    /// The maker and the model's name without its version.
    pub family: String,
    /// Pictures or video.
    pub kind: MediaKind,
    /// Whether the model takes added pictures.
    pub accepts_images: bool,
    /// The controls, simple ones first.
    pub params: Vec<ParamSpec>,
    /// Its price, as the picker hints it.
    pub price: PriceHintDto,
    /// Whether the price has a number (a run on this computer is free, which counts).
    pub price_known: bool,
    /// When the price was fetched. `None` on an OpenRouter picture means "price shown when
    /// picked"; a time with `price_known` false means "price unknown".
    pub price_fetched_at: Option<i64>,
    /// The companies that run an OpenRouter picture model, once its price was fetched.
    pub companies: Vec<EndpointCompany>,
    /// Plain sentences shown with the model.
    pub notes: Vec<String>,
    /// Why Studio cannot use the model, when it cannot.
    pub usable: Option<String>,
    /// When the company added the model, in seconds since 1970.
    pub created: Option<i64>,
}

/// An endpoint that makes pictures or video, with the models of its saved lists.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioEndpointDto {
    /// The endpoint.
    pub provider_id: i64,
    /// Its name as shown.
    pub name: String,
    /// The company behind it.
    pub company: Company,
    /// The host its requests go to, for example `openrouter.ai`.
    pub host: String,
    /// Whether the endpoint is on the internet.
    pub cloud: bool,
    /// Whether it may have a key (its models are greyed out without one).
    pub has_key: bool,
    /// When its lists were fetched; `None` when none are saved ("Get the list").
    pub fetched_at: Option<i64>,
    /// The models of its saved lists: pictures, then videos.
    pub models: Vec<MediaModelDto>,
}

/// Every endpoint that makes pictures or video, with its saved models (`studio_models`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioModelsDto {
    /// The endpoints, in the order of Settings → Endpoints.
    pub endpoints: Vec<StudioEndpointDto>,
}

/// `model` as the picker shows it, with when its price was fetched. A model on this
/// computer (`Price::Free`) has the unit `free`, a range of 0 to 0 and a known price.
pub fn media_model_dto(model: &MediaModel, price_fetched_at: Option<i64>) -> MediaModelDto {
    let unit = match model.price {
        Price::PerImage(_) => "image",
        Price::PerSecond(_) => "second",
        Price::PerToken => "token",
        Price::Unknown => "unknown",
        Price::Free => "free",
    };
    let range = model.price.range();
    MediaModelDto {
        id: model.id.clone(),
        display_name: model.display_name.clone(),
        family: model.family.clone(),
        kind: model.kind,
        accepts_images: model.accepts_images,
        params: model.params.clone(),
        price: PriceHintDto {
            unit: unit.to_owned(),
            low: range.map(|(low, _)| low),
            high: range.map(|(_, high)| high),
        },
        price_known: range.is_some(),
        price_fetched_at,
        companies: model.companies.clone(),
        notes: model.notes.clone(),
        usable: model.usable.clone(),
        created: model.created,
    }
}

/// Which runs the gallery shows (`studio_runs`). Every field left out does not filter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunsFilter {
    /// Only pictures, or only videos.
    pub kind: Option<MediaKind>,
    /// Only runs with a starred result.
    pub starred: bool,
    /// Only runs whose prompt holds this text (any case); blank does not filter.
    pub text: String,
    /// Only runs of this model id.
    pub model: Option<String>,
    /// Only runs made at or after this Unix ms.
    pub since: Option<i64>,
    /// Only runs made before this Unix ms.
    pub until: Option<i64>,
}

/// A place in the gallery's order (newest first, then by id): the last run of a page, so the
/// next page starts just after it. Both are needed, as runs can share a creation time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunsCursorDto {
    /// The run's `created_at`.
    pub created_at: i64,
    /// The run's id.
    pub id: String,
}

impl From<RunsCursorDto> for store::RunCursor {
    fn from(cursor: RunsCursorDto) -> Self {
        Self {
            created_at: cursor.created_at,
            id: cursor.id,
        }
    }
}

/// One page of the gallery's runs.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunsPage {
    /// The runs, newest first.
    pub runs: Vec<RunDto>,
    /// Where the next page starts: the last run's place when the page is full, else `None`.
    pub next: Option<RunsCursorDto>,
}

// ---- The Studio engine (0.1.0) ----------------------------------------------------------------

/// The Studio engine on this computer (`studio_engine_status`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatusDto {
    /// "builtIn" (macOS, or a development engine), "notInstalled", "partial", "downloading",
    /// "installed" (the Windows pack) or "unavailable" (no engine for this computer).
    pub state: String,
    /// The pinned stable-diffusion.cpp build, as its release tag (`master-1247-bb5af6a`).
    pub build: String,
    /// The Windows pack's download size; 0 when the engine is built in or unavailable.
    pub download_bytes: u64,
    pub license_name: String,
    pub license_url: String,
    /// Bytes downloaded so far, while the pack is `partial` or `downloading`.
    pub bytes_done: Option<u64>,
}

/// The `studio-engine-progress` event: the Windows pack's download, at most every 300 ms,
/// then once with `finished` set (and `error` when it failed; a cancelled download has none).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineProgressDto {
    pub done: u64,
    pub total: u64,
    /// The download is complete and the pack is being unpacked.
    pub unpacking: bool,
    pub finished: bool,
    pub error: Option<AppError>,
}
