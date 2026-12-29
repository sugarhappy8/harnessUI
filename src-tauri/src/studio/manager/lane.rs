//! The local lane (Task L15): runs on this computer, one at a time for the whole computer, in
//! a queue of their own beside the cloud queues. The rules it keeps are in the manager's
//! documentation; in more detail:
//!
//! - **Starting** ([`StudioManager::start`] with `RunTarget::ThisComputer`): the same press
//!   sent twice gives the run it made; the prompt's length (at most
//!   `runtime::sd::args::LOCAL_PROMPT_MAX_CHARS`, a hidden bound,
//!   `studio_prompt_too_long_here`), then the prompt check (`studio_wont_make`), which reads
//!   every prompt of at most that length all four ways (rulings S2-attention-2 and
//!   G3-safety-bound); the model among the installed ones (`parse_catalog` of
//!   the provider's list), its settings checked (`spec::validate`) and a seed picked when
//!   none is set; the run's fit and time ([`local_verdict`](super::local_verdict)), the time
//!   where the lease would run it (on the processor rather than after an unload, as Create
//!   estimates it). The fit only warns (design 9.2): one that may not fit even with the chat
//!   model unloaded still runs, the lease unloading the chat model and the engine's auto-fit
//!   spreading the weights. A local run is free (`Price::Free`): it never asks and never
//!   meets the daily limit. Only then, under the same `starting` lock as a cloud start (the
//!   hardware is asked before it, so a cloud start never waits for a probe), is the press
//!   checked again, each added picture found
//!   still there (a delete may have removed it meanwhile: `studio_ref_missing`), and the run
//!   recorded (`queued`, $0, "This computer", the installed model and the engine's build),
//!   with its audit row (the prompt's length, never the prompt), and queued.
//! - **Its task**, once it has the lane's one place: the fit again, on the hardware and the
//!   chat model as they are now, and its time where the lease would run it; the graphics
//!   card from the lease (`queued` meanwhile, with what it waits for, and under Ask until
//!   [`StudioManager::answer_unload`]); `running`, with the device it runs on, as shown, and
//!   how ([`job_options`]), and its time judged again on the processor when the grant puts
//!   it there; one engine job, checked every [`LOCAL_CHECK_EVERY`] in memory (its progress
//!   written and sent at most every [`PROGRESS_EVERY`]; its engine's load, the time until it
//!   first tells it is drawing, recorded with what it was made at); each result moved to
//!   `.partial/<output id>`, labelled as AI-made there (never with the prompt) and kept in
//!   the gallery as a cloud picture is; `done` at $0 with the time it took. A failure is
//!   never charged. The card is held from the grant until the task ends, an out-of-memory
//!   retry inside the engine job included, and freed however it ends.
//! - **Stop** kills the engine's whole tree (`MediaProvider::cancel`); a run still waiting for
//!   the card never starts. *Quit and stop* stops every local run for good
//!   ([`StudioManager::stop_local`]); installing an update stops them too, and Studio stays
//!   usable should the install fail ([`StudioManager::stop_local_for_update`]), when the chat
//!   model is loaded again ([`StudioManager::resume_after_failed_update`]).
//! - **The chat model** a grant unloaded is kept while the local queue has work; when the
//!   queue empties and "Reload it after Studio" is on, it is loaded again, once; never while
//!   the app is closing or an update installs.
//! - **Restarts**: a local run the app left queued or running is `interrupted`, never
//!   charged, and its `.partial/<run>` goes. At exit the engine is stopped and nothing is
//!   recorded.

use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, PoisonError};
use std::time::Instant;

use agent::media::{
    Company, Fetched, Invalid, JobDone, JobState, MediaError, MediaKind, MediaModel, MediaProvider,
    MediaRequest, Price, RefImage, RequestPreview, Saved, Started, parse_catalog, validate,
};
use jiff::Timestamp;
use models::gen_catalog::GenEntry;
use models::gen_eta::{self, Eta, FitWord};
use runtime::sd::args::LOCAL_PROMPT_MAX_CHARS;
use runtime::sd::progress::{LocalProgress, LocalStage};
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::verdict::{
    LocalVerdict, PROCESSOR, eta_dto, job_record, processor_instead_of_unload, verdict, word_tag,
};
use super::{
    Ending, Inner, Job, LOCAL_CHECK_EVERY, LaneKey, PROGRESS_EVERY, Step, StudioManager, Task,
    Waited, audit_settings, creation_kind, job_options, pick_seed, refs_json, remove_scratch,
    tool_of,
};
use crate::dto::{EstimateDto, LocalEstimateDto, LocalRunDto, RunDto, StartRequest};
use crate::error::{AppError, AppResult};
use crate::gpu_lease::{Grant, LeaseWait, Refused, StudioNeed};
use crate::studio::deps::{Endpoint, LocalLane};
use crate::studio::errors;
use crate::studio::gallery::io_error;
use crate::studio::label::{AiLabel, label_file};
use crate::studio::local::{LocalRunStatus, RunShape, key, run_shape, runs_on_processor};
use crate::studio::prompt_check;
use crate::studio::spend;

/// Runs this computer makes at once.
pub(super) const LOCAL_AT_ONCE: usize = 1;

/// What a run on this computer records where a cloud run records its endpoint.
const THIS_COMPUTER: &str = "This computer";

/// A recorded run on this computer, for its task.
pub(super) struct LocalStep {
    /// The request as the engine job gets it (the seed added).
    request: MediaRequest,
    entry: GenEntry,
    shape: RunShape,
    /// The model part's pinned revision, for the label.
    revision: String,
}

impl LocalStep {
    /// The installed model the run is made with.
    pub(super) fn model(&self) -> &str {
        &self.request.model
    }

    /// The LoRAs the run attaches, by id ([`lora_ids`]).
    pub(super) fn loras(&self) -> Vec<String> {
        lora_ids(&self.request)
    }
}

/// An ESRGAN Make-bigger run queued on the local lane (0.7.0 C9.4b).
pub(super) struct UpscaleStep {
    pub(super) source_path: std::path::PathBuf,
    pub(super) source_stem: String,
    pub(super) in_w: u32,
    pub(super) in_h: u32,
    pub(super) target_scale: u8,
    pub(super) upscaler_id: String,
    pub(super) upscaler_name: String,
    pub(super) upscaler_path: std::path::PathBuf,
    pub(super) net_scale: u8,
}

/// The ids of the LoRAs `request` attaches: its `loras` value (`local::key::LORAS`),
/// `[{"id": …, "weight": …, "highNoise": …}, …]` (`LoraUse`). A value of another shape
/// attaches none, and the run's own check refuses it.
fn lora_ids(request: &MediaRequest) -> Vec<String> {
    request
        .params
        .get(key::LORAS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|lora| lora.get("id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

/// What a local run's card shows beyond its row while Studio follows it, and the answer to
/// "Unload the chat model?" its task waits for.
#[derive(Default)]
pub(super) struct LocalLive {
    /// How long it takes, as last judged.
    eta: Option<Eta>,
    /// What it waits for before its grant.
    waiting_for: Option<LeaseWait>,
    /// The chat model its grant unloaded.
    unloaded_chat: Option<String>,
    /// It runs beside a loaded chat model.
    alongside: bool,
    /// It runs on the processor.
    on_processor: bool,
    /// What the engine last told.
    status: Option<LocalRunStatus>,
    /// When its engine job started.
    started: Option<Instant>,
    /// The answer given and not yet read.
    answer: Option<bool>,
    /// Woken when an answer is given.
    answered: Arc<Notify>,
    /// [0.7.0 C9.1] Monotonic version bumped whenever a new whole preview PNG is read.
    preview_version: u32,
    /// [0.7.0 C9.1] Latest accepted whole preview PNG bytes (memory only; dropped when run ends).
    preview_bytes: Option<Vec<u8>>,
}

/// Cap on an in-progress preview PNG read from `.partial/<run>/preview.png` (16 MiB).
const MAX_PREVIEW_BYTES: u64 = 16 * 1024 * 1024;
const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const PNG_IEND: &[u8; 12] = &[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

/// True only when `bytes` starts with the PNG signature and ends with the exact 12-byte IEND
/// chunk, preventing half-written files from being served to the webview.
pub(crate) fn is_whole_png(bytes: &[u8]) -> bool {
    bytes.len() >= PNG_SIG.len() + PNG_IEND.len()
        && bytes.starts_with(PNG_SIG)
        && bytes.ends_with(PNG_IEND)
}

/// A local request checked against its installed model, before it is recorded or estimated.
struct LocalPrepared {
    model: MediaModel,
    row: store::GenModel,
    entry: GenEntry,
    request: MediaRequest,
    seed: Option<u64>,
    /// What the settings break; empty when they pass. The prompt's length is checked on its
    /// own (`studio_prompt_too_long_here`).
    problems: Vec<Invalid>,
    /// The engine job's shape, or why it cannot be made.
    shape: Result<RunShape, AppError>,
    /// Its fit and time, once the shape is known.
    verdict: Option<LocalVerdict>,
}

/// How the graphics card was asked for.
enum Card {
    Granted(Grant, Box<dyn Any + Send + Sync>),
    /// Asked "Unload the chat model?", the person answered "Keep the chat model", and the run
    /// cannot use the processor instead.
    KeptChat,
    /// The unload it waited for did not happen.
    NotStarted,
    Stopped,
    Shutdown,
    /// The chat model on the card is not the one the job was judged with: judge it again.
    JudgeAgain,
}

/// The time left in a run that is drawing, from its live seconds a step (the passes of a
/// model that draws in two counted as more steps); `None` before the first step ends.
fn left_of(p: &LocalProgress) -> Option<u64> {
    let sec_per_step = p.sec_per_step?;
    if p.stage != LocalStage::Drawing || p.steps == 0 {
        return None;
    }
    let passes = p.passes.max(1);
    let steps = p.steps.saturating_mul(passes);
    let step = (p.pass.clamp(1, passes) - 1)
        .saturating_mul(p.steps)
        .saturating_add(p.step.min(p.steps));
    let pictures_left = p.pictures.max(1).saturating_sub(p.picture.max(1)) + 1;
    Some(gen_eta::left_ms(
        step,
        steps,
        pictures_left,
        sec_per_step,
        0,
    ))
}

fn stage_tag(stage: LocalStage) -> &'static str {
    match stage {
        LocalStage::Loading => "loading",
        LocalStage::ReadingPrompt => "readingPrompt",
        LocalStage::Drawing => "drawing",
        LocalStage::Decoding => "decoding",
        LocalStage::Saving => "saving",
    }
}

fn wait_tag(wait: LeaseWait) -> &'static str {
    match wait {
        LeaseWait::ReplyRunning => "reply",
        LeaseWait::AnotherStudioJob => "studioJob",
        LeaseWait::NeedsAnswer => "answer",
        LeaseWait::ChatModelLoading => "chatModelLoading",
    }
}

/// What a local run records it was given: `request`'s settings, and the engine job's
/// `shape` with its engine's `load_ms` once known ([`job_record`]).
fn local_params(request: &MediaRequest, shape: &RunShape, load_ms: Option<u64>) -> Value {
    json!({
        "params": request.params,
        "extra": request.extra,
        "routing": Value::Null,
        "job": job_record(shape, load_ms),
    })
}

/// Where a run on this computer goes, as the run records it.
fn this_computer() -> Endpoint {
    Endpoint {
        id: None,
        name: THIS_COMPUTER.to_owned(),
        host: String::new(),
        company: Company::Local,
    }
}

/// How a local engine job's failure is recorded: as the engine named it, never charged.
fn local_ending(e: &MediaError, kind: MediaKind, cap: u64) -> Ending {
    let error = match e {
        MediaError::Answered(f) => errors::from_local_failure(f, kind),
        MediaError::Local(io) => errors::from_local(io, cap),
        MediaError::NotSent(why) => AppError {
            details: why.to_string(),
            ..errors::not_sent(Company::Local)
        },
        MediaError::Unknown(why) => AppError {
            details: why.to_string(),
            ..errors::not_answered(Company::Local, Some(false))
        },
    };
    Ending::failed(error, Some(false))
}

/// Removes a file, if it is there.
async fn remove_file(path: &Path) {
    match tokio::fs::remove_file(path).await {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("a local Studio result could not be removed: {e}"),
    }
}

/// Each added picture of `refs`, found in the gallery's `refs/` before the `starting` lock,
/// is still there: a delete (which takes that lock) removes an added picture with the last
/// result that used it. One gone is refused by name, as at the checks
/// (`studio_ref_missing`), rather than recorded for a run that would fail at the engine's
/// start.
fn refs_still_there(refs: &[RefImage]) -> AppResult<()> {
    refs.iter().try_for_each(|r| match r.path.try_exists() {
        Ok(true) => Ok(()),
        Ok(false) => Err(errors::added_picture_missing()),
        Err(e) => Err(errors::from_gallery(&io_error(e))),
    })
}

/// The run's audit row: as a cloud run's (the model, the settings set, the prompt's and a
/// negative prompt's length but never their text: [`audit_settings`]), on this computer,
/// with the catalog id, the revision and the engine's build.
fn audit_entry(
    req: &StartRequest,
    model: &MediaModel,
    request: &MediaRequest,
    row: &store::GenModel,
    revision: &str,
    engine_build: Option<u32>,
    at: i64,
) -> store::AuditEntry {
    let what = match model.kind {
        MediaKind::Image => "a picture",
        MediaKind::Video => "a video",
    };
    let extra_fields: Vec<&String> = req.extra.keys().collect();
    let (changed, text_lengths) = audit_settings(model, &request.params);
    let mut arguments = json!({
        "endpoint": THIS_COMPUTER,
        "host": "",
        "model": model.id,
        "changed": changed,
        "extra_fields": extra_fields,
        "pictures_sent": request.refs.len(),
        "estimate_usd": 0.0,
        "confirmed": false,
        "prompt_chars": req.prompt.chars().count(),
        "runsOn": "local",
        "catalog_id": row.catalog_id,
        "revision": revision,
        "engine_build": engine_build,
    });
    if let Some(arguments) = arguments.as_object_mut() {
        arguments.extend(text_lengths);
    }
    store::AuditEntry {
        ts: Some(at),
        chat_id: None,
        server: "studio".to_owned(),
        tool: tool_of(model.kind).to_owned(),
        arguments,
        preview: format!("Made {what} on this computer with {}", model.display_name),
        risk: "normal".to_owned(),
        decision: store::AuditDecision::AllowedWithoutPrompt,
        decided_by: "user".to_owned(),
        note: None,
        parent_audit_id: None,
        result: None,
    }
}

impl StudioManager {
    /// Whether a local run is queued or running: quitting asks first, and installing an
    /// update stops it.
    pub fn local_running(&self) -> bool {
        let lanes = self.inner.lanes();
        lanes.running.values().any(|r| r.lane == LaneKey::Local)
            || lanes
                .queues
                .get(&LaneKey::Local)
                .is_some_and(|queue| !queue.is_empty())
    }

    /// Whether a local run of the installed model `model` is queued or running: *Delete*
    /// refuses the model while one is (`studio_model_in_use`).
    pub fn local_uses_model(&self, model: &str) -> bool {
        let lanes = self.inner.lanes();
        lanes
            .running
            .values()
            .any(|r| r.local_model.as_deref() == Some(model))
            || lanes
                .queues
                .get(&LaneKey::Local)
                .into_iter()
                .flatten()
                .any(|job| job.local_model() == Some(model))
    }

    /// 0.2.0 (Task S10): whether a local run that attaches LoRA `id` is queued or running:
    /// the engine opens its file, so *Delete* refuses the LoRA while one is
    /// (`studio_lora_in_use`).
    pub fn local_uses_lora(&self, id: &str) -> bool {
        let lanes = self.inner.lanes();
        lanes
            .running
            .values()
            .any(|r| r.local_loras.iter().any(|l| l == id))
            || lanes
                .queues
                .get(&LaneKey::Local)
                .into_iter()
                .flatten()
                .any(|job| job.local_loras().iter().any(|l| l == id))
    }

    /// Whether a local run that makes a picture bigger with upscaler `id` is queued or
    /// running: the engine opens its file, so *Delete* refuses the upscaler while one is
    /// (`studio_upscaler_in_use`).
    pub fn local_uses_upscaler(&self, id: &str) -> bool {
        let lanes = self.inner.lanes();
        lanes
            .running
            .values()
            .any(|r| r.local_upscaler.as_deref() == Some(id))
            || lanes
                .queues
                .get(&LaneKey::Local)
                .into_iter()
                .flatten()
                .any(|job| job.local_upscaler() == Some(id))
    }

    /// The answer to "Unload the chat model?" for local run `run_id` under
    /// `GpuPolicy::Ask`: its task asks the lease again with it. A run that is not waiting for
    /// an answer is given as it is.
    pub async fn answer_unload(&self, run_id: &str, unload: bool) -> AppResult<RunDto> {
        self.inner.give_answer(run_id, unload);
        let seq = self.inner.next_seq();
        let run = self
            .inner
            .deps
            .store
            .get_creation_run(run_id)
            .await?
            .ok_or_else(|| AppError::not_found("run"))?;
        Ok(self.inner.dto_of(&run, seq))
    }

    /// *Quit and stop*: stops every local run, those waiting first, so none starts after the
    /// one running. The app is closing, so the chat model a grant unloaded is not loaded
    /// again ("Reload it after Studio") once the queue is empty.
    pub async fn stop_local(&self) {
        self.inner.quitting.store(true, Ordering::SeqCst);
        self.inner
            .local_unloaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        self.stop_every_local_run().await;
    }

    /// 0.2.0 (design 9.2): installing an update stops every local run, those waiting first,
    /// as *Quit and stop* does, once the update box has said so ("Installing stops the
    /// picture being made"). The app is not closing yet, so local runs can still start (a
    /// failed install leaves Studio usable). The chat model a grant unloaded is not loaded
    /// again while the update installs: the install and the restart follow, and a reload
    /// would start llama-server under them (ruling G3-no-reload-on-update). It stays kept for
    /// [`StudioManager::resume_after_failed_update`].
    pub async fn stop_local_for_update(&self) {
        self.inner.updating.store(true, Ordering::SeqCst);
        self.stop_every_local_run().await;
    }

    /// The update did not install: the chat model a grant unloaded is loaded again now, as
    /// "Reload it after Studio" says, when no local run is left to do it at its end.
    pub fn resume_after_failed_update(&self) {
        self.inner.updating.store(false, Ordering::SeqCst);
        if let Some(lane) = &self.inner.deps.local
            && !self.local_running()
        {
            self.inner.after_local(lane);
        }
    }

    /// Stops every local run, those waiting first, then the one running; returns once each
    /// has ended (or was given up on: `cancel`'s wait).
    async fn stop_every_local_run(&self) {
        let ids: Vec<String> = {
            let lanes = self.inner.lanes();
            let waiting = lanes
                .queues
                .get(&LaneKey::Local)
                .into_iter()
                .flatten()
                .map(|job| job.run_id.clone());
            let running = lanes
                .running
                .iter()
                .filter(|(_, r)| r.lane == LaneKey::Local)
                .map(|(id, _)| id.clone());
            waiting.chain(running).collect()
        };
        for id in ids {
            if let Err(e) = self.cancel(&id).await {
                tracing::warn!(run = %id, code = %e.code, "a local Studio run was not stopped");
            }
        }
    }

    /// Records a run on this computer and queues it (see the module documentation). Its
    /// checks, the hardware and its fit are worked out before the `starting` lock (asking
    /// the hardware can wait for a probe of every backend, and cloud starts and *Get it
    /// anyway* must not wait behind it); only the same-press check, the check that its added
    /// pictures are still there (a delete takes that lock) and the insert run under it.
    pub(super) async fn start_local(&self, req: StartRequest) -> AppResult<RunDto> {
        let inner = &self.inner;
        let lane = inner
            .deps
            .local
            .clone()
            .ok_or_else(errors::no_local_engine)?;
        // The same press sent again gives the run it made, whatever its checks say now
        // (checked again under the lock, for a press whose first copy is being recorded).
        let seq = inner.next_seq();
        if let Some(run) = inner.known_press(&req.client_token).await? {
            return Ok(inner.dto_of(&run, seq));
        }
        // The length first: the prompt check reads the engine's weighting of a prompt of at
        // most LOCAL_PROMPT_MAX_CHARS characters, and that reading grows with the square of
        // the brackets.
        if req.prompt.chars().count() > LOCAL_PROMPT_MAX_CHARS {
            return Err(errors::prompt_too_long_here());
        }
        if prompt_check::refuses(&req.prompt) {
            return Err(errors::wont_make());
        }
        let prepared = inner.prepare_local(&req, &lane).await?;
        if !prepared.problems.is_empty() {
            return Err(errors::invalid_settings(
                &prepared.problems,
                &prepared.model,
            ));
        }
        let shape = prepared.shape.clone()?;
        // Its fit only warns: one that may not fit still runs.
        let verdict = prepared
            .verdict
            .clone()
            .ok_or_else(|| AppError::internal("a local run without its fit"))?;
        // The time its card shows until the grant: where the lease would run it.
        let eta = inner
            .processor_instead(&verdict, &prepared.entry, shape, &lane)
            .await
            .map_or(verdict.eta, |there| there.eta);
        let _starting = inner.starting.lock().await;
        let seq = inner.next_seq();
        if let Some(run) = inner.known_press(&req.client_token).await? {
            return Ok(inner.dto_of(&run, seq));
        }
        // Found before the lock: one may have gone since (removed outside Studio).
        refs_still_there(&prepared.request.refs)?;
        let job = inner
            .record_local(&req, prepared, shape, eta, &lane)
            .await?;
        inner.remember_press(&req.client_token, &job.run_id);
        inner.enqueue(job).await
    }

    /// What a run on this computer would take: a time, not a price; its fit and its word; the
    /// settings it would refuse, the prompt's length among them. Records and starts nothing.
    pub(super) async fn estimate_local(&self, req: &StartRequest) -> AppResult<EstimateDto> {
        let inner = &self.inner;
        let lane = inner
            .deps
            .local
            .clone()
            .ok_or_else(errors::no_local_engine)?;
        let LocalPrepared {
            model,
            entry,
            problems,
            shape,
            verdict,
            ..
        } = inner.prepare_local(req, &lane).await?;
        let prefs = inner.prefs();
        // A run the lease would put on the processor instead of unloading the chat model is
        // judged there: its word, its time, and no unload (ruling L15-processor-eta).
        let verdict = match (verdict, shape) {
            (Some(v), Ok(shape)) => Some(
                inner
                    .processor_instead(&v, &entry, shape, &lane)
                    .await
                    .unwrap_or(v),
            ),
            (verdict, _) => verdict,
        };
        let spend = inner.spend_today().await?;
        // Free: it never asks and always passes the limit.
        let billing = spend::billing_of(&Price::Free, Some(0.0));
        let mut invalid = errors::invalid_sentences(&problems, &model);
        if req.prompt.chars().count() > LOCAL_PROMPT_MAX_CHARS {
            invalid.push(errors::PROMPT_TOO_LONG.to_owned());
        }
        let verdict = verdict.as_ref();
        Ok(EstimateDto {
            usd: Some(0.0),
            reasons: spend::confirm_reasons(model.kind, billing, &prefs.confirm_rules()),
            confirm_at_usd: prefs.confirm_at_usd,
            limit: spend::limit_dto(prefs.daily_limit_usd, &spend, billing),
            invalid,
            eta: verdict
                .and_then(|v| v.eta.as_ref())
                .map(|eta| eta_dto(eta, None)),
            local: verdict.map(|v| LocalEstimateDto {
                fit: word_tag(v.word).to_owned(),
                unload_chat: gen_eta::running_fit(&v.fit).1,
                very_slow: gen_eta::very_slow(v.word, v.eta.as_ref()),
                over_15_min: gen_eta::over_15_min(v.word, v.eta.as_ref()),
                reason: v.reason.clone(),
            }),
            confirm_token: None,
        })
    }

    /// The exact command a run on this computer would use, with the options it would get (a
    /// grant beside the chat model, or after its unload when the run needs that). Starts no
    /// run, but it may have the engine list its devices, once per engine (as a run would);
    /// it waits 5 s at most for that.
    pub(super) async fn preview_local(&self, req: &StartRequest) -> AppResult<RequestPreview> {
        let inner = &self.inner;
        let lane = inner
            .deps
            .local
            .clone()
            .ok_or_else(errors::no_local_engine)?;
        let prepared = inner.prepare_local(req, &lane).await?;
        if !prepared.problems.is_empty() {
            return Err(errors::invalid_settings(
                &prepared.problems,
                &prepared.model,
            ));
        }
        prepared.shape?;
        let verdict = prepared
            .verdict
            .ok_or_else(|| AppError::internal("a local run without its fit"))?;
        let grant = if verdict.word == FitWord::AfterUnload {
            Grant::AfterUnload { unloaded: None }
        } else {
            Grant::Alongside
        };
        let mut opts = job_options(
            &grant,
            &verdict.fit,
            &prepared.request,
            verdict.description.as_deref(),
            lane.hardware.logical_cores(),
        );
        // As the run sets it.
        opts.show_preview = inner.prefs().show_preview;
        // The engine's devices first (once per engine, as a run lists them before it starts),
        // so a first command names the graphics card the run would pass. A listing that takes
        // longer than 5 s goes on for the run, and this command leaves the card out.
        lane.provider.list_devices_for(&opts).await;
        Ok(lane.provider.preview_local(&prepared.request, &opts))
    }
}

impl Inner {
    /// Why installed model `id` is not offered to a local run: a row with no engine recipe
    /// yet needs setting up (ruling U4-needs-setup-create); without a row, or one that cannot
    /// be read, it is not installed (any more).
    async fn not_offered(&self, id: &str) -> AppError {
        match self.deps.store.get_gen_model(id).await {
            Ok(Some(row)) if row.recipe_id.is_none() => errors::needs_set_up(),
            _ => errors::local_model_missing(),
        }
    }

    /// `req` checked against its installed model: the model from the provider's list (it
    /// reads the store, never the network), the seed added, the settings checked, the job's
    /// shape and its verdict.
    async fn prepare_local(
        &self,
        req: &StartRequest,
        lane: &LocalLane,
    ) -> AppResult<LocalPrepared> {
        let raw = lane
            .provider
            .fetch_catalog()
            .await
            .map_err(|e| local_ending(&e, req.kind, self.cap_of(req.kind)).error)?;
        let Some(model) = parse_catalog(Company::Local, &raw, &BTreeMap::new())
            .into_iter()
            .find(|m| m.id == req.model)
        else {
            return Err(self.not_offered(&req.model).await);
        };
        if req.kind != model.kind {
            return Err(errors::wrong_kind(model.kind));
        }
        let Some((row, entry)) = lane.provider.entry_of(&model.id).await else {
            return Err(self.not_offered(&model.id).await);
        };
        let mut params = req.params.clone();
        // A setting of an earlier run, or a saved setup, that is no longer offered: the engine
        // never took it, so the run is the same without it.
        params.remove(key::HIGH_NOISE_CFG);
        let seed = pick_seed(&model, &mut params);
        let request = MediaRequest {
            kind: model.kind,
            model: model.id.clone(),
            prompt: req.prompt.clone(),
            params,
            extra: req.extra.clone(),
            refs: self.refs_of(req).await?,
            routing: None,
            provider_options: BTreeMap::new(),
        };
        let mut problems = validate(&model, &request).err().unwrap_or_default();
        // A local prompt has its own, shorter limit.
        problems.retain(|p| !matches!(p, Invalid::PromptTooLong));
        let shape = run_shape(&entry, &request)
            .map_err(|e| local_ending(&e, model.kind, self.cap_of(model.kind)).error);
        let verdict = match &shape {
            Ok(shape) => Some(
                verdict(
                    &entry,
                    *shape,
                    runs_on_processor(&request),
                    lane.hardware.as_ref(),
                    &self.deps.store,
                )
                .await,
            ),
            Err(_) => None,
        };
        Ok(LocalPrepared {
            model,
            row,
            entry,
            request,
            seed,
            problems,
            shape,
            verdict,
        })
    }

    /// The run of `entry` at `shape` judged on the processor, as a run there records it
    /// ("Processor"): for a run the lease puts there although its fit was judged for the
    /// graphics device.
    async fn on_processor(
        &self,
        entry: &GenEntry,
        shape: RunShape,
        lane: &LocalLane,
    ) -> LocalVerdict {
        verdict(entry, shape, true, lane.hardware.as_ref(), &self.deps.store).await
    }

    /// The run of `entry` at `shape` judged on the processor when the lease would put it
    /// there rather than unload the chat model ([`processor_instead_of_unload`], with the
    /// policy and the chat model as they are now); `None` when it stays where `verdict`
    /// judged it. What Create estimates and the time a run's card shows before its grant,
    /// so the two say the same (ruling L15-processor-eta).
    async fn processor_instead(
        &self,
        verdict: &LocalVerdict,
        entry: &GenEntry,
        shape: RunShape,
        lane: &LocalLane,
    ) -> Option<LocalVerdict> {
        let chat_loaded = lane.hardware.chat_device_bytes().is_some();
        if !processor_instead_of_unload(verdict, self.prefs().gpu_policy, chat_loaded) {
            return None;
        }
        Some(self.on_processor(entry, shape, lane).await)
    }

    /// Records the local run (`queued`, $0) and its audit row, and gives its job, its card
    /// showing `eta` until the grant.
    async fn record_local(
        &self,
        req: &StartRequest,
        prepared: LocalPrepared,
        shape: RunShape,
        eta: Option<Eta>,
        lane: &LocalLane,
    ) -> AppResult<Job> {
        let LocalPrepared {
            model,
            row,
            entry,
            request,
            seed,
            ..
        } = prepared;
        let run_id = uuid::Uuid::new_v4().to_string();
        let created_at = self.deps.clock.now_ms();
        let engine_build = lane.provider.engine_build();
        let revision = entry.diffusion().revision.clone();
        let endpoint = this_computer();
        let run = store::NewCreationRun {
            id: run_id.clone(),
            kind: creation_kind(model.kind),
            runs_on: store::RunsOn::Local,
            provider_id: None,
            provider_name: endpoint.name.clone(),
            provider_host: endpoint.host.clone(),
            model: model.id.clone(),
            model_label: model.display_name.clone(),
            prompt: req.prompt.clone(),
            params: local_params(&request, &shape, None),
            refs: refs_json(&request.refs),
            estimate_usd: Some(0.0),
            gen_model_id: Some(row.id.clone()),
            engine_build,
            // Written once the grant decides where it runs.
            device: None,
            created_at,
        };
        let entry_row = audit_entry(
            req,
            &model,
            &request,
            &row,
            &revision,
            engine_build,
            created_at,
        );
        let provider: Arc<dyn MediaProvider> = lane.provider.clone();
        let job = Job {
            run_id,
            created_at,
            kind: model.kind,
            lane: LaneKey::Local,
            provider,
            endpoint,
            seed,
            audit_id: None,
            step: Step::Local(Box::new(LocalStep {
                request,
                entry,
                shape,
                revision,
            })),
        };
        let job = self
            .insert_and_audit(run, entry_row, job, store::CreationPatch::default())
            .await?;
        self.with_live(&job.run_id, |live| live.eta = eta);
        Ok(job)
    }

    /// A local run's task: the run is made (see the module documentation), then its live
    /// state is forgotten and, once the local queue is empty, the chat model a grant
    /// unloaded is loaded again when the preferences say so.
    pub(super) async fn run_local(&self, t: &Task<'_>, step: &LocalStep) {
        let Some(lane) = self.deps.local.clone() else {
            // Never: a local run is recorded only with a lane.
            let ending = Ending::failed(errors::no_local_engine(), Some(false));
            self.end_run(t.job, ending, None).await;
            return;
        };
        // The hold on the card is dropped when this returns.
        self.make_local(t, step, &lane).await;
        self.forget_live(&t.job.run_id);
        self.after_local(&lane);
    }

    /// "Reload it after Studio": when no local run waits, the chat model a grant unloaded
    /// is loaded again, once (in a task of its own: the lane does not wait for it), when the
    /// preferences say so; either way it is no longer kept.
    fn after_local(&self, lane: &LocalLane) {
        // The app is closing (*Quit and stop*): a reload would start just as it exits.
        if self.root.is_cancelled() || self.quitting.load(Ordering::SeqCst) {
            return;
        }
        // An update installs: the model stays kept until the install fails
        // (`resume_after_failed_update`).
        if self.updating.load(Ordering::SeqCst) {
            return;
        }
        let empty = self
            .lanes()
            .queues
            .get(&LaneKey::Local)
            .is_none_or(VecDeque::is_empty);
        if !empty {
            return;
        }
        let unloaded = self
            .local_unloaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(path) = unloaded
            && self.prefs().reload_chat_after
        {
            let lease = Arc::clone(&lane.lease);
            tauri::async_runtime::spawn(async move { lease.reload_chat(&path).await });
        }
    }

    /// Makes the run: the fit again, the card, `running`, the engine job; records how it
    /// ended (except at a Shutdown).
    async fn make_local(&self, t: &Task<'_>, step: &LocalStep, lane: &LocalLane) {
        let job = t.job;
        let row = match self.deps.store.get_creation_run(&job.run_id).await {
            Ok(Some(row)) => row,
            Ok(None) => return,
            Err(e) => {
                let ending = Ending::failed(e.into(), Some(false));
                self.end_run(job, ending, None).await;
                return;
            }
        };
        let (verdict, grant, _hold) = loop {
            // Read again now: the chat model, or what is free, may have changed while it
            // waited.
            let verdict = verdict(
                &step.entry,
                step.shape,
                runs_on_processor(&step.request),
                lane.hardware.as_ref(),
                &self.deps.store,
            )
            .await;
            // Its time until the grant: where the lease would run it, as Create estimates it.
            let eta = self
                .processor_instead(&verdict, &step.entry, step.shape, lane)
                .await
                .map_or(verdict.eta, |there| there.eta);
            self.with_live(&job.run_id, |live| live.eta = eta);
            // Its fit only warns: one that may not fit still asks for the card, and the lease
            // unloads the chat model for it when nothing else would make room.
            let card = self.take_card(t, lane, &verdict.need, &row).await;
            // It no longer waits for anything, however that ended.
            self.with_live(&job.run_id, |live| live.waiting_for = None);
            match card {
                Card::Granted(grant, hold) => break (verdict, grant, hold),
                // The chat model on the card changed while it waited: judged again, on the
                // card as it is now, and asked again.
                Card::JudgeAgain => {}
                Card::KeptChat => {
                    let ending = Ending::failed(errors::chat_model_kept(), Some(false));
                    self.end_run(job, ending, None).await;
                    return;
                }
                Card::NotStarted => {
                    let ending = Ending::failed(errors::not_sent(Company::Local), Some(false));
                    self.end_run(job, ending, None).await;
                    return;
                }
                Card::Stopped => {
                    self.end_run(job, Ending::stopped(job, Some(false)), None)
                        .await;
                    return;
                }
                Card::Shutdown => return,
            }
        };
        let chat_loaded = lane.hardware.chat_device_bytes().is_some();
        let unloaded = match &grant {
            Grant::AfterUnload { unloaded } | Grant::UseProcessor { unloaded } => unloaded.clone(),
            Grant::Alongside => None,
        };
        if let Some(path) = &unloaded {
            *self
                .local_unloaded
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(path.clone());
        }
        let mut opts = job_options(
            &grant,
            &verdict.fit,
            &step.request,
            verdict.description.as_deref(),
            lane.hardware.logical_cores(),
        );
        opts.show_preview = self.prefs().show_preview;
        let device = if opts.processor_only {
            PROCESSOR.to_owned()
        } else {
            verdict.card.clone()
        };
        // A run the grant moved to the processor, away from the device its fit was judged
        // for, is timed there: with no time measured on the processor, none is shown (ruling
        // L15-processor-eta).
        if opts.processor_only && !verdict.fit.processor_only {
            let there = self.on_processor(&step.entry, step.shape, lane).await;
            self.with_live(&job.run_id, |live| live.eta = there.eta);
        }
        self.with_live(&job.run_id, |live| {
            live.unloaded_chat = unloaded;
            live.alongside = grant == Grant::Alongside && chat_loaded;
            live.on_processor = opts.processor_only;
        });
        let started = self.deps.clock.now_ms();
        let running = store::CreationPatch {
            status: Some(store::CreationStatus::Running),
            started_at: Some(Some(started)),
            device: Some(Some(device)),
            ..Default::default()
        };
        if let Err(e) = self
            .deps
            .store
            .update_creation_run(&job.run_id, running)
            .await
        {
            // Never start a run whose start is not recorded.
            tracing::warn!(run = %job.run_id, "a local Studio run could not be marked as running: {e}");
            let ending = Ending::failed(errors::not_sent(Company::Local), Some(false));
            self.end_run(job, ending, None).await;
            return;
        }
        self.emit(&job.run_id).await;
        if self.root.is_cancelled() {
            return;
        }
        if t.token.is_cancelled() {
            self.end_run(job, Ending::stopped(job, Some(false)), Some(started))
                .await;
            return;
        }
        let clock = Instant::now();
        self.with_live(&job.run_id, |live| live.started = Some(clock));
        let begun = self
            .until_stopped(
                t.token,
                lane.provider.start_local(&step.request, &t.scratch, &opts),
            )
            .await;
        let remote_id = match begun {
            // Dropped before it began: nothing runs.
            Waited::Shutdown => return,
            Waited::Stopped => {
                self.end_run(job, Ending::stopped(job, Some(false)), Some(started))
                    .await;
                return;
            }
            Waited::Got(Ok(Started::Job { remote_id })) => remote_id,
            Waited::Got(Ok(Started::Done { outputs, .. })) => {
                let outputs = outputs
                    .into_iter()
                    .map(|saved| (uuid::Uuid::new_v4().to_string(), saved))
                    .collect();
                self.keep_local(t, step, outputs, started, clock).await;
                return;
            }
            Waited::Got(Err(e)) => {
                let ending = local_ending(&e, job.kind, self.cap_of(job.kind));
                self.end_run(job, ending, Some(started)).await;
                return;
            }
        };
        let with_id = store::CreationPatch {
            remote_id: Some(Some(remote_id.clone())),
            ..Default::default()
        };
        if let Err(e) = self
            .deps
            .store
            .update_creation_run(&job.run_id, with_id)
            .await
        {
            tracing::warn!(run = %job.run_id, "a local Studio run's id was not recorded: {e}");
        }
        self.watch_local(t, step, lane, &remote_id, started, clock)
            .await;
    }

    /// The graphics card for run `row` (its task `t`): asked of the lease with the policy as
    /// it is now, `queued` with what it waits for meanwhile, and under Ask again with the
    /// person's answer.
    async fn take_card(
        &self,
        t: &Task<'_>,
        lane: &LocalLane,
        need: &StudioNeed,
        row: &store::CreationRun,
    ) -> Card {
        let run_id = &t.job.run_id;
        let on_wait = |wait: LeaseWait| {
            self.with_live(run_id, |live| live.waiting_for = Some(wait));
            // While it waits for the card, only this task changes the run, so `row` is as it
            // is now; the live state it adds is read after this number is taken.
            self.deps.sink.progress(&self.dto_of(row, self.next_seq()));
        };
        let mut answered = None;
        loop {
            let policy = self.prefs().gpu_policy;
            let asked = tokio::select! {
                biased;
                asked = lane.lease.acquire(need, policy, answered, t.token, &on_wait) => asked,
                () = self.root.cancelled() => return Card::Shutdown,
            };
            match asked {
                Ok((grant, hold)) => return Card::Granted(grant, hold),
                // Kept, for a run that cannot use the processor (any video): it does not fit
                // because the person chose so, not because of this computer. The lease gives
                // no other refusal of the kind: a run that fits nowhere unloads the chat model.
                Err(Refused::DoesNotFit) => return Card::KeptChat,
                Err(Refused::JudgeAgain) => return Card::JudgeAgain,
                Err(Refused::Cancelled) if self.root.is_cancelled() => return Card::Shutdown,
                Err(Refused::Cancelled) if t.token.is_cancelled() => return Card::Stopped,
                Err(Refused::Cancelled) => return Card::NotStarted,
                Err(Refused::NeedsAnswer) => match self.answer_for(run_id, t.token).await {
                    Waited::Got(answer) => answered = Some(answer),
                    Waited::Stopped => return Card::Stopped,
                    Waited::Shutdown => return Card::Shutdown,
                },
            }
        }
    }

    /// Waits for the answer to "Unload the chat model?" for run `run_id`.
    async fn answer_for(
        &self,
        run_id: &str,
        token: &tokio_util::sync::CancellationToken,
    ) -> Waited<bool> {
        loop {
            let (answer, answered) = self.with_live(run_id, |live| {
                (live.answer.take(), Arc::clone(&live.answered))
            });
            if let Some(answer) = answer {
                return Waited::Got(answer);
            }
            tokio::select! {
                biased;
                () = token.cancelled() => return Waited::Stopped,
                () = self.root.cancelled() => return Waited::Shutdown,
                () = answered.notified() => {}
            }
        }
    }

    /// Gives run `run_id`'s task the answer to "Unload the chat model?", when it was asked
    /// (the question is shown only then).
    fn give_answer(&self, run_id: &str, unload: bool) {
        let mut live = self
            .local_live
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(live) = live
            .get_mut(run_id)
            .filter(|live| live.waiting_for == Some(LeaseWait::NeedsAnswer))
        {
            live.answer = Some(unload);
            live.answered.notify_one();
        }
    }

    /// Checks engine job `remote_id` every [`LOCAL_CHECK_EVERY`] until it is done (then its
    /// results are kept), fails or is gone, or the run is stopped (the engine is killed) or
    /// the app closes (the engine is killed, and nothing is recorded).
    async fn watch_local(
        &self,
        t: &Task<'_>,
        step: &LocalStep,
        lane: &LocalLane,
        remote_id: &str,
        started: i64,
        clock: Instant,
    ) {
        let job = t.job;
        let provider = &lane.provider;
        let cap = self.cap_of(job.kind);
        // Its `running` event was just sent.
        let mut last_event = Instant::now();
        // The engine's load (the time until it first tells it is drawing) is recorded once.
        let mut load_recorded = false;
        let preview_file = t.scratch.join(runtime::sd::args::PREVIEW_FILE);
        let mut last_preview_meta: Option<(u64, std::time::SystemTime)> = None;
        let mut preview_pending = false;
        loop {
            match self
                .until_stopped(t.token, tokio::time::sleep(LOCAL_CHECK_EVERY))
                .await
            {
                Waited::Got(()) => {}
                Waited::Stopped => {
                    stop_engine(provider.as_ref(), remote_id).await;
                    self.end_run(job, Ending::stopped(job, Some(false)), Some(started))
                        .await;
                    return;
                }
                Waited::Shutdown => {
                    stop_engine(provider.as_ref(), remote_id).await;
                    return;
                }
            }
            let state = provider.check(remote_id).await;
            let status = provider.status(remote_id);
            let drawing = status
                .as_ref()
                .and_then(|s| s.progress.as_ref())
                .is_some_and(|p| p.stage == LocalStage::Drawing);
            if drawing && !load_recorded {
                load_recorded = true;
                let load_ms = u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX);
                self.record_load(job, step, load_ms).await;
            }
            let progress = match state {
                Ok(JobState::Pending) => None,
                Ok(JobState::Running { progress }) => progress.map(f64::from),
                Ok(JobState::Done(done)) => {
                    self.with_live(&job.run_id, |live| live.status = status);
                    let outputs = self
                        .move_results(t, provider.as_ref(), remote_id, &done)
                        .await;
                    provider.release(remote_id).await;
                    match outputs {
                        Ok(outputs) => self.keep_local(t, step, outputs, started, clock).await,
                        Err(e) => {
                            self.end_run(job, local_ending(&e, job.kind, cap), Some(started))
                                .await;
                        }
                    }
                    return;
                }
                Ok(JobState::Failed(f)) => {
                    provider.release(remote_id).await;
                    let ending =
                        Ending::failed(errors::from_local_failure(&f, job.kind), Some(false));
                    self.end_run(job, ending, Some(started)).await;
                    return;
                }
                Ok(JobState::Gone) => {
                    provider.release(remote_id).await;
                    let ending = Ending::failed(errors::job_lost(Company::Local), Some(false));
                    self.end_run(job, ending, Some(started)).await;
                    return;
                }
                Err(e) => {
                    provider.release(remote_id).await;
                    self.end_run(job, local_ending(&e, job.kind, cap), Some(started))
                        .await;
                    return;
                }
            };
            // [0.7.0 C9.1] Check preview.png for a new whole PNG (signature + IEND, <= 16 MiB).
            if let Ok(meta) = tokio::fs::metadata(&preview_file).await
                && meta.is_file()
                && meta.len() > 0
                && meta.len() <= MAX_PREVIEW_BYTES
                && let Ok(modified) = meta.modified()
            {
                let stamp = (meta.len(), modified);
                if last_preview_meta != Some(stamp)
                    && let Ok(bytes) = tokio::fs::read(&preview_file).await
                    && is_whole_png(&bytes)
                {
                    last_preview_meta = Some(stamp);
                    self.with_live(&job.run_id, |live| {
                        live.preview_bytes = Some(bytes);
                        live.preview_version = live.preview_version.saturating_add(1);
                    });
                    preview_pending = true;
                }
            }
            // Still going: its progress, written and sent at most every PROGRESS_EVERY.
            let changed = self.with_live(&job.run_id, |live| {
                let changed = live.status != status;
                live.status = status;
                changed
            });
            if (changed || preview_pending) && last_event.elapsed() >= PROGRESS_EVERY {
                if changed {
                    let patch = store::CreationPatch {
                        progress: Some(progress),
                        ..Default::default()
                    };
                    if let Err(e) = self
                        .deps
                        .store
                        .update_creation_run(&job.run_id, patch)
                        .await
                    {
                        tracing::debug!(run = %job.run_id, "a local Studio run's progress was not written: {e}");
                    }
                }
                self.emit(&job.run_id).await;
                last_event = Instant::now();
                preview_pending = false;
            }
        }
    }

    /// Records with run `job` how long its engine took to load (`load_ms`, until it first
    /// told it was drawing), in what it was made at, for this computer's measured times.
    async fn record_load(&self, job: &Job, step: &LocalStep, load_ms: u64) {
        let patch = store::CreationPatch {
            params: Some(local_params(&step.request, &step.shape, Some(load_ms))),
            ..Default::default()
        };
        if let Err(e) = self
            .deps
            .store
            .update_creation_run(&job.run_id, patch)
            .await
        {
            tracing::warn!(run = %job.run_id, "a local Studio run's load time was not recorded: {e}");
        }
    }

    /// Moves each result of done engine job `remote_id` out of the run's folder to
    /// `.partial/<output id>`. On a failure, the results moved so far go.
    async fn move_results(
        &self,
        t: &Task<'_>,
        provider: &dyn crate::studio::local::LocalProvider,
        remote_id: &str,
        done: &JobDone,
    ) -> Result<Vec<(String, Saved)>, MediaError> {
        let partial = t.gallery.partial_dir();
        let mut moved: Vec<(String, Saved)> = Vec::new();
        for index in 0..done.outputs {
            let output_id = uuid::Uuid::new_v4().to_string();
            let dest = partial.join(&output_id);
            let failed = match provider.download(remote_id, done, index, &dest).await {
                Ok(Fetched::Saved(saved)) => {
                    moved.push((output_id, saved));
                    continue;
                }
                Ok(Fetched::Elsewhere(_)) => MediaError::Local(agent::media::LocalIo::Io(
                    "the engine's result is not on this computer".to_owned(),
                )),
                Err(e) => e,
            };
            for (_, saved) in &moved {
                remove_file(&saved.path).await;
            }
            remove_file(&dest).await;
            return Err(failed);
        }
        Ok(moved)
    }

    /// Keeps the results of the run: each labelled as AI-made where it waits (so no local
    /// file reaches the gallery without its label), then moved into the gallery with its
    /// thumbnail and row as a cloud picture is; then the time it took, and `done` at $0. A
    /// failure removes what is left and ends the run failed, not charged.
    async fn keep_local(
        &self,
        t: &Task<'_>,
        step: &LocalStep,
        outputs: Vec<(String, Saved)>,
        started: i64,
        clock: Instant,
    ) {
        let job = t.job;
        let cap = self.cap_of(job.kind);
        for (at, (output_id, saved)) in outputs.iter().enumerate() {
            let idx = u32::try_from(at).unwrap_or(u32::MAX);
            let kept = match self.label(step, output_id, saved).await {
                Ok(()) => {
                    self.keep_one(job, &t.gallery, output_id.clone(), idx, saved, cap)
                        .await
                }
                Err(e) => Err(e),
            };
            if let Err(error) = kept {
                for (_, left) in &outputs[at..] {
                    remove_file(&left.path).await;
                }
                self.end_run(job, Ending::failed(error, Some(false)), Some(started))
                    .await;
                return;
            }
        }
        let elapsed = u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX);
        let took = store::CreationPatch {
            elapsed_ms: Some(Some(elapsed)),
            ..Default::default()
        };
        if let Err(e) = self.deps.store.update_creation_run(&job.run_id, took).await {
            tracing::warn!(run = %job.run_id, "a local Studio run's time was not recorded: {e}");
        }
        self.finish(job, &t.gallery, Some(0.0), Some(started)).await;
    }

    /// Writes the AI label into result `saved` (output `output_id`): the model, its revision,
    /// the output's id and the time now, never the prompt.
    async fn label(&self, step: &LocalStep, output_id: &str, saved: &Saved) -> AppResult<()> {
        let created = Timestamp::from_millisecond(self.deps.clock.now_ms())
            .map(|at| at.to_string())
            .unwrap_or_default();
        let label = AiLabel {
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            model: step.entry.name.clone(),
            revision: step.revision.clone(),
            id: output_id.to_owned(),
            created,
        };
        let (path, mime) = (saved.path.clone(), saved.mime.clone());
        tokio::task::spawn_blocking(move || label_file(&path, &mime, &label))
            .await
            .map_err(AppError::internal)?
            .map_err(|e| errors::from_gallery(&e))
    }

    /// Records a local run the app left queued or running as `interrupted` (a local job
    /// cannot outlive the app), not charged, and removes its `.partial/<run>`.
    pub(super) async fn interrupt_local(&self, run: &store::CreationRun) {
        let ending = Ending {
            status: store::CreationStatus::Interrupted,
            ..Ending::failed(
                errors::interrupted(Company::Local, Some(false)),
                Some(false),
            )
        };
        self.record_end(
            &run.id,
            Company::Local,
            run.audit_id,
            ending,
            run.started_at,
        )
        .await;
        remove_scratch(&self.gallery(), &run.id).await;
    }

    /// Changes run `run_id`'s live state (made when it is missing) and gives what `change`
    /// returns.
    fn with_live<T>(&self, run_id: &str, change: impl FnOnce(&mut LocalLive) -> T) -> T {
        let mut live = self
            .local_live
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        change(live.entry(run_id.to_owned()).or_default())
    }

    /// Applies a `run_upscale` progress/stall/retry event to `run_id`'s live state. Returns
    /// `true` when the change should be emitted immediately (`Stalled` / `Retrying`).
    fn record_upscale_event(&self, run_id: &str, ev: runtime::sd::RunEvent) -> bool {
        self.with_live(run_id, |live| {
            let status = live.status.get_or_insert(LocalRunStatus {
                progress: None,
                stalled: false,
                retrying: false,
                outputs: 0,
                failure: None,
            });
            apply_upscale_event(status, ev)
        })
    }

    /// Forgets run `run_id`'s live state, once Studio no longer follows it.
    pub(super) fn forget_live(&self, run_id: &str) {
        self.local_live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(run_id);
    }

    /// A local run's card and time: from its row (the device, the engine's build, the time
    /// it took, its label) and, while Studio follows it, its live state.
    pub(super) fn fill_local(&self, run: &store::CreationRun, dto: &mut RunDto) {
        if run.runs_on != store::RunsOn::Local {
            return;
        }
        let live = self
            .local_live
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let live = live.get(&run.id);
        let status = live.and_then(|l| l.status.as_ref());
        let progress = status.and_then(|s| s.progress.as_ref());
        let elapsed = live
            .and_then(|l| l.started)
            .map(|at| u64::try_from(at.elapsed().as_millis()).unwrap_or(u64::MAX));
        dto.local = Some(LocalRunDto {
            stage: progress.map(|p| stage_tag(p.stage).to_owned()),
            step: progress.map(|p| p.step),
            steps: progress.map(|p| p.steps),
            picture: progress.map(|p| p.picture),
            pictures: progress.map(|p| p.pictures),
            pass: progress.map(|p| p.pass),
            passes: progress.map(|p| p.passes),
            waiting_for: live
                .and_then(|l| l.waiting_for)
                .map(|wait| wait_tag(wait).to_owned()),
            unloaded_chat: live.and_then(|l| l.unloaded_chat.clone()),
            retrying: status.is_some_and(|s| s.retrying),
            stalled: status.is_some_and(|s| s.stalled),
            device: run.device.clone(),
            engine_build: run.engine_build,
            elapsed_ms: run.elapsed_ms.or(elapsed),
            labelled: run.status == store::CreationStatus::Done && !run.outputs.is_empty(),
            alongside: live.is_some_and(|l| l.alongside),
            on_processor: live.is_some_and(|l| l.on_processor),
            preview_version: live.map_or(0, |l| l.preview_version),
        });
        dto.eta = live
            .and_then(|l| l.eta.as_ref())
            .map(|eta| eta_dto(eta, progress.and_then(left_of)));
    }

    /// Executes one queued ESRGAN Make-bigger run on the local lane (0.7.0 C9.4b), then does
    /// what every local run does at its end ([`Self::run_local`]): its live state is forgotten
    /// and, once the local queue is empty, the chat model a grant unloaded is loaded again when
    /// the preferences say so.
    pub(super) async fn run_upscale_step(&self, t: &Task<'_>, step: &UpscaleStep) {
        let Some(lane) = self.deps.local.clone() else {
            let ending = Ending::failed(errors::no_local_engine(), Some(false));
            self.end_run(t.job, ending, None).await;
            return;
        };
        // The hold on the card is dropped when this returns.
        self.make_bigger(t, step, &lane).await;
        self.forget_live(&t.job.run_id);
        self.after_local(&lane);
    }

    /// Makes the picture bigger: the card, `running`, one upscaler engine job; records how it
    /// ended (except at a Shutdown).
    async fn make_bigger(&self, t: &Task<'_>, step: &UpscaleStep, lane: &LocalLane) {
        let job = t.job;
        let Some(engine) = lane.provider.sd_engine() else {
            self.end_run(
                job,
                Ending::failed(errors::no_local_engine(), Some(false)),
                None,
            )
            .await;
            return;
        };
        let row = match self.deps.store.get_creation_run(&job.run_id).await {
            Ok(Some(row)) => row,
            Ok(None) => return,
            Err(e) => {
                self.end_run(job, Ending::failed(e.into(), Some(false)), None)
                    .await;
                return;
            }
        };
        let row_ref = &row;
        let card = acquire_upscale_card(lane.hardware.as_ref(), |need| async move {
            let card = self.take_card(t, lane, &need, row_ref).await;
            self.with_live(&job.run_id, |live| live.waiting_for = None);
            card
        })
        .await;
        let (grant, _hold) = match card {
            Card::Granted(grant, hold) => (grant, hold),
            Card::JudgeAgain => unreachable!("acquire_upscale_card retries JudgeAgain"),
            Card::KeptChat => {
                self.end_run(
                    job,
                    Ending::failed(errors::chat_model_kept(), Some(false)),
                    None,
                )
                .await;
                return;
            }
            Card::NotStarted => {
                self.end_run(
                    job,
                    Ending::failed(errors::not_sent(Company::Local), Some(false)),
                    None,
                )
                .await;
                return;
            }
            Card::Stopped => {
                self.end_run(job, Ending::stopped(job, Some(false)), None)
                    .await;
                return;
            }
            Card::Shutdown => return,
        };
        let chat_loaded = lane.hardware.chat_device_bytes().is_some();
        let processor_only = matches!(grant, Grant::UseProcessor { .. });
        let unloaded = match &grant {
            Grant::AfterUnload { unloaded } | Grant::UseProcessor { unloaded } => unloaded.clone(),
            Grant::Alongside => None,
        };
        if let Some(path) = &unloaded {
            *self
                .local_unloaded
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Some(path.clone());
        }
        let started = self.deps.clock.now_ms();
        let clock = Instant::now();
        let running = store::CreationPatch {
            status: Some(store::CreationStatus::Running),
            started_at: Some(Some(started)),
            ..Default::default()
        };
        let _ = self
            .deps
            .store
            .update_creation_run(&job.run_id, running)
            .await;
        self.with_live(&job.run_id, |live| {
            live.unloaded_chat = unloaded;
            live.alongside = grant == Grant::Alongside && chat_loaded;
            live.on_processor = processor_only;
            live.started = Some(clock);
        });
        self.emit(&job.run_id).await;
        if self.root.is_cancelled() {
            return;
        }

        let ujob = runtime::sd::args::UpscaleJob {
            model: step.upscaler_path.clone(),
            input: step.source_path.clone(),
            out_dir: t.scratch.clone(),
            out_stem: job.run_id.clone(),
            backend: None,
            processor_only,
            threads: None,
        };
        let run_id = job.run_id.clone();
        // Cancelled by Cancel, and by the app closing (below).
        let stop = t.token.child_token();
        let result = {
            let tick = Notify::new();
            let urgent = std::sync::atomic::AtomicBool::new(false);
            let on_event = |ev| {
                if self.record_upscale_event(&run_id, ev) {
                    urgent.store(true, Ordering::Release);
                }
                tick.notify_one();
            };
            let upscale_fut = runtime::sd::run_upscale(
                &engine,
                &ujob,
                runtime::sd::RunLimits::default(),
                stop.clone(),
                &on_event,
            );
            tokio::pin!(upscale_fut);
            let mut last_event = Instant::now();
            let mut dirty = false;
            loop {
                tokio::select! {
                    res = &mut upscale_fut => break res,
                    // The app is closing: the engine's whole tree is stopped, and nothing is
                    // recorded (the next start finds the run and calls it interrupted).
                    () = self.root.cancelled() => {
                        stop.cancel();
                        let _ = upscale_fut.as_mut().await;
                        return;
                    }
                    () = tick.notified() => {
                        if urgent.swap(false, Ordering::AcqRel)
                            || last_event.elapsed() >= PROGRESS_EVERY
                        {
                            self.emit(&run_id).await;
                            last_event = Instant::now();
                            dirty = false;
                        } else {
                            dirty = true;
                        }
                    }
                    () = tokio::time::sleep(PROGRESS_EVERY.saturating_sub(last_event.elapsed())), if dirty => {
                        self.emit(&run_id).await;
                        last_event = Instant::now();
                        dirty = false;
                    }
                }
            }
        };
        let files = match result {
            Ok(out) => out.files,
            Err(runtime::sd::failure::SdFailure::Cancelled) => {
                self.end_run(job, Ending::stopped(job, Some(false)), Some(started))
                    .await;
                return;
            }
            Err(failure) => {
                self.end_run(
                    job,
                    Ending::failed(errors::upscale_engine_failure(&failure), Some(false)),
                    Some(started),
                )
                .await;
                return;
            }
        };
        let Some(out_png) = files.into_iter().next() else {
            self.end_run(
                job,
                Ending::failed(errors::upscale_failed(), Some(false)),
                Some(started),
            )
            .await;
            return;
        };
        let (in_w, in_h, target_scale, net_scale) =
            (step.in_w, step.in_h, step.target_scale, step.net_scale);
        let verify_path = out_png.clone();
        let verified = tokio::task::spawn_blocking(move || {
            crate::studio::upscalers::verify_and_finalize_upscale(
                in_w,
                in_h,
                target_scale,
                net_scale,
                &verify_path,
            )
        })
        .await
        .map_err(AppError::internal)
        .and_then(|r| r);
        let (final_w, final_h) = match verified {
            Ok(dims) => dims,
            Err(err) => {
                self.end_run(job, Ending::failed(err, Some(false)), Some(started))
                    .await;
                return;
            }
        };
        let output_id = uuid::Uuid::new_v4().to_string();
        // Beside the picture; for one kept in an earlier gallery folder (Settings → Studio
        // moved the gallery), where this gallery keeps the month's results.
        let in_gallery = dunce::canonicalize(t.gallery.root())
            .is_ok_and(|root| step.source_path.starts_with(root));
        let dest_dir = match step.source_path.parent() {
            Some(folder) if in_gallery => folder.to_path_buf(),
            _ => t.gallery.month_dir(job.created_at),
        };
        let mut final_name = format!("{} ({}x).png", step.source_stem, step.target_scale);
        let mut final_path = dest_dir.join(&final_name);
        if final_path.exists() {
            for n in 2..=999 {
                final_name = format!("{} ({}x) ({n}).png", step.source_stem, step.target_scale);
                final_path = dest_dir.join(&final_name);
                if !final_path.exists() {
                    break;
                }
            }
        }
        let created = Timestamp::from_millisecond(self.deps.clock.now_ms())
            .map(|at| at.to_string())
            .unwrap_or_default();
        let label = AiLabel {
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            model: step.upscaler_name.clone(),
            revision: String::new(),
            id: output_id.clone(),
            created,
        };
        let label_path = out_png.clone();
        let labeled =
            tokio::task::spawn_blocking(move || label_file(&label_path, "image/png", &label))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
        if let Err(e) = labeled {
            tracing::warn!(run = %run_id, "upscaled output could not be labelled: {e}");
            let err = AppError::new(
                "studio_upscale_failed",
                "Could not label the enlarged picture.",
                "Try again.",
                e,
            );
            self.end_run(job, Ending::failed(err, Some(false)), Some(started))
                .await;
            return;
        }
        let saved = async {
            tokio::fs::create_dir_all(&dest_dir).await?;
            tokio::fs::copy(&out_png, &final_path).await
        }
        .await;
        if let Err(e) = saved {
            let err = AppError::new(
                "studio_upscale_failed",
                "Could not save the enlarged picture.",
                "Check free disk space and try again.",
                e.to_string(),
            );
            self.end_run(job, Ending::failed(err, Some(false)), Some(started))
                .await;
            return;
        }
        let size_bytes = tokio::fs::metadata(&final_path)
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        let thumb = self
            .thumbnail(&t.gallery, &output_id, &final_path, "image/png")
            .await;
        let row = store::NewCreationOutput {
            id: output_id,
            run_id: run_id.clone(),
            idx: 0,
            mime: "image/png".to_owned(),
            size_bytes,
            width: Some(final_w),
            height: Some(final_h),
            duration_ms: None,
            seed: None,
            path: final_path.display().to_string(),
            thumb_path: thumb.as_ref().map(|t| t.display().to_string()),
            created_at: self.deps.clock.now_ms(),
        };
        if let Err(e) = self.deps.store.insert_creation_output(row).await {
            tracing::warn!(run = %run_id, "upscaled output row insert failed: {e}");
            let _ = tokio::fs::remove_file(&final_path).await;
            if let Some(thumb) = &thumb {
                let _ = tokio::fs::remove_file(thumb).await;
            }
            self.end_run(
                job,
                Ending::failed(errors::upscale_failed(), Some(false)),
                Some(started),
            )
            .await;
            return;
        }
        let elapsed = u64::try_from(clock.elapsed().as_millis()).unwrap_or(u64::MAX);
        let _ = self
            .deps
            .store
            .update_creation_run(
                &run_id,
                store::CreationPatch {
                    elapsed_ms: Some(Some(elapsed)),
                    ..Default::default()
                },
            )
            .await;
        self.finish(job, &t.gallery, Some(0.0), Some(started)).await;
    }
}

impl StudioManager {
    /// Reads one run by id (0.7.0 C6).
    pub async fn get_run(&self, run_id: &str) -> AppResult<Option<RunDto>> {
        let seq = self.inner.next_seq();
        let Some(run) = self.inner.deps.store.get_creation_run(run_id).await? else {
            return Ok(None);
        };
        Ok(Some(self.inner.dto_of(&run, seq)))
    }

    /// Returns the latest whole forming preview PNG bytes for running local job `run_id` (0.7.0 C9.1).
    pub fn run_preview(&self, run_id: &str) -> AppResult<Vec<u8>> {
        let live = self
            .inner
            .local_live
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        live.get(run_id)
            .and_then(|l| l.preview_bytes.clone())
            .ok_or_else(errors::no_preview)
    }

    /// Queues a local ESRGAN Make-bigger run for gallery picture `output_id` (0.7.0 C9.4b).
    pub async fn start_upscale(
        &self,
        output_id: &str,
        scale: u8,
        upscaler_id: Option<&str>,
        models_dir: &Path,
    ) -> AppResult<RunDto> {
        let lane = self
            .inner
            .deps
            .local
            .as_ref()
            .ok_or_else(errors::no_local_engine)?;
        let out = self
            .inner
            .deps
            .store
            .get_creation_output(output_id)
            .await?
            .ok_or_else(|| {
                AppError::new(
                    "studio_output_missing",
                    "That picture is no longer in the gallery.",
                    String::new(),
                    output_id.to_owned(),
                )
            })?;
        if !out.mime.starts_with("image/") {
            return Err(AppError::new(
                "studio_bad_upscale",
                "Make bigger works on pictures only.",
                String::new(),
                out.mime,
            ));
        }
        let gallery = self.inner.gallery();
        let Some(src_path) = recorded_picture(&gallery, &out.path) else {
            return Err(AppError::new(
                "studio_output_missing",
                "That picture file is no longer on disk.",
                String::new(),
                out.path,
            ));
        };
        let (in_w, in_h) = match (out.width, out.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
            _ => image::image_dimensions(&src_path).map_err(|_| errors::upscale_failed())?,
        };
        let installed = self.inner.deps.store.list_gen_upscalers().await?;
        // Unless one is named, only an upscaler whose file is here is picked.
        let usable: Vec<_> = installed
            .iter()
            .filter(|u| contain_existing_file(models_dir, &u.file).is_some())
            .cloned()
            .collect();
        let pick_from = if upscaler_id.is_some() {
            &installed
        } else {
            &usable
        };
        let chosen = crate::studio::upscalers::pick_upscaler(pick_from, scale, upscaler_id)
            .ok_or_else(errors::no_upscaler)?;
        let net_scale = chosen.scale;
        // What *2 times* would use instead, asked for with no upscaler named.
        let net_for_2x = crate::studio::upscalers::pick_upscaler(&usable, 2, None).map(|u| u.scale);
        crate::studio::upscalers::validate_upscale_dimensions(
            in_w, in_h, scale, net_scale, net_for_2x,
        )?;
        let Some(upscaler_path) = contain_existing_file(models_dir, &chosen.file) else {
            return Err(errors::no_upscaler());
        };
        let source_stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("picture")
            .to_owned();
        let run_id = uuid::Uuid::new_v4().to_string();
        let created_at = self.inner.deps.clock.now_ms();
        let endpoint = this_computer();
        let params = json!({
            "mode": "upscale",
            "scale": scale,
            "sourceOutput": output_id,
            "sourceName": source_stem,
            "upscaler": chosen.id,
        });
        let run = store::NewCreationRun {
            id: run_id.clone(),
            kind: store::CreationKind::Image,
            runs_on: store::RunsOn::Local,
            provider_id: None,
            provider_name: endpoint.name.clone(),
            provider_host: endpoint.host.clone(),
            model: chosen.id.clone(),
            model_label: chosen.name.clone(),
            prompt: format!("Making {source_stem} {scale} times bigger"),
            // The shape every run's settings are recorded in (`run_dto_of`).
            params: json!({"params": params, "extra": {}, "routing": null}),
            refs: serde_json::Value::Array(Vec::new()),
            estimate_usd: Some(0.0),
            gen_model_id: None,
            engine_build: lane.provider.engine_build(),
            device: None,
            created_at,
        };
        let audit_row = store::AuditEntry {
            ts: Some(created_at),
            chat_id: None,
            server: "studio".to_owned(),
            tool: "upscale".to_owned(),
            arguments: params,
            preview: format!(
                "Made {source_stem} {scale} times bigger with {}",
                chosen.name
            ),
            risk: "normal".to_owned(),
            decision: store::AuditDecision::AllowedWithoutPrompt,
            decided_by: "user".to_owned(),
            note: None,
            parent_audit_id: None,
            result: None,
        };
        let provider: Arc<dyn MediaProvider> = lane.provider.clone();
        let job = Job {
            run_id: run_id.clone(),
            created_at,
            kind: MediaKind::Image,
            lane: LaneKey::Local,
            provider,
            endpoint,
            seed: None,
            audit_id: None,
            step: Step::Upscale(Box::new(UpscaleStep {
                source_path: src_path,
                source_stem,
                in_w,
                in_h,
                target_scale: scale,
                upscaler_id: chosen.id,
                upscaler_name: chosen.name,
                upscaler_path,
                net_scale,
            })),
        };
        let job = self
            .inner
            .insert_and_audit(run, audit_row, job, store::CreationPatch::default())
            .await?;
        let dto = self.inner.enqueue(job).await?;
        Ok(dto)
    }
}

/// Acquires the graphics card for a local upscale run, recomputing `StudioNeed` on every
/// iteration so `Card::JudgeAgain` observes updated hardware and chat VRAM state instead of
/// spinning on a stale `judged_with`.
async fn acquire_upscale_card<F, Fut>(
    hardware: &dyn crate::studio::deps::LocalHardware,
    mut ask: F,
) -> Card
where
    F: FnMut(StudioNeed) -> Fut,
    Fut: std::future::Future<Output = Card>,
{
    loop {
        let (target, _, _) = hardware.target().await;
        let need = StudioNeed {
            alongside: false,
            after_unload: true,
            processor_ok: true,
            shared_memory: matches!(target, models::fit::Target::AppleUnified { .. }),
            judged_with: hardware.chat_device_bytes(),
        };
        let card = ask(need).await;
        if !matches!(card, Card::JudgeAgain) {
            return card;
        }
    }
}

/// Kills engine job `remote_id`'s whole tree and removes its folder.
pub(super) async fn stop_engine(
    provider: &dyn crate::studio::local::LocalProvider,
    remote_id: &str,
) {
    if let Err(e) = provider.cancel(remote_id).await {
        tracing::warn!("a local Studio run's engine was not stopped: {e}");
    }
}

/// Applies one `runtime::sd::RunEvent` to a local upscale run's live status.
/// Returns `true` for urgent transitions (`Stalled`, `Retrying`) that should emit right away.
fn apply_upscale_event(status: &mut LocalRunStatus, ev: runtime::sd::RunEvent) -> bool {
    match ev {
        runtime::sd::RunEvent::Progress(progress) => {
            status.progress = Some(progress);
            status.stalled = false;
            false
        }
        runtime::sd::RunEvent::Stalled => {
            status.stalled = true;
            true
        }
        runtime::sd::RunEvent::Retrying(_) => {
            status.retrying = true;
            status.stalled = false;
            true
        }
    }
}

/// The picture file a gallery row records as `recorded`, wherever its gallery folder is now: a
/// result keeps its whole path when Settings → Studio moves the gallery, so its own gallery
/// folder (`<gallery>/YYYY-MM/<file>`) is the one it must be in ([`contain_existing_file`]).
fn recorded_picture(gallery: &crate::studio::gallery::Gallery, recorded: &str) -> Option<PathBuf> {
    let path = Path::new(recorded);
    let kept_in = if path.is_absolute() {
        path.parent()?.parent()?
    } else {
        gallery.root()
    };
    contain_existing_file(kept_in, recorded)
}

/// The file `raw` names in the folder `root` (a relative one is joined to it), canonical but
/// never in Windows' `\\?\` form, which the engine and the file manager may refuse; `None`
/// when it is not a regular file, or leaves the folder.
fn contain_existing_file(root: &Path, raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.contains('\0') {
        return None;
    }
    let p = Path::new(raw);
    if p.components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return None;
    }
    let candidate = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    let meta = std::fs::symlink_metadata(&candidate).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let canon_root = dunce::canonicalize(root).ok()?;
    let canon_file = dunce::canonicalize(&candidate).ok()?;
    if !canon_file.starts_with(&canon_root) {
        return None;
    }
    Some(canon_file)
}

#[cfg(test)]
mod upscale_event_tests {
    use super::*;

    fn blank_status() -> LocalRunStatus {
        LocalRunStatus {
            progress: None,
            stalled: false,
            retrying: false,
            outputs: 0,
            failure: None,
        }
    }

    #[test]
    fn upscale_events_update_live_status_and_flag_urgent_transitions() {
        let mut status = blank_status();
        assert!(apply_upscale_event(
            &mut status,
            runtime::sd::RunEvent::Stalled
        ));
        assert!(status.stalled);

        let progress = LocalProgress {
            stage: LocalStage::Drawing,
            step: 1,
            steps: 4,
            picture: 1,
            pictures: 1,
            pass: 1,
            passes: 1,
            elapsed_ms: 120,
            sec_per_step: Some(0.12),
        };
        assert!(!apply_upscale_event(
            &mut status,
            runtime::sd::RunEvent::Progress(progress.clone())
        ));
        assert!(!status.stalled);
        assert_eq!(status.progress, Some(progress));

        assert!(apply_upscale_event(
            &mut status,
            runtime::sd::RunEvent::Stalled
        ));
        assert!(status.stalled);

        assert!(apply_upscale_event(
            &mut status,
            runtime::sd::RunEvent::Retrying(runtime::sd::failure::SdFailure::OutOfMemory)
        ));
        assert!(status.retrying);
        assert!(!status.stalled);
    }

    #[test]
    fn contain_existing_file_rejects_traversal_and_outside_paths() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path().join("gallery");
        let outside = dir.path().join("outside.png");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&outside, b"outside").unwrap();
        let inside = root.join("ok.png");
        std::fs::write(&inside, b"inside").unwrap();

        assert!(contain_existing_file(&root, "ok.png").is_some());
        assert!(contain_existing_file(&root, "../outside.png").is_none());
        assert!(contain_existing_file(&root, &outside.to_string_lossy()).is_none());
        #[cfg(unix)]
        {
            let link = root.join("link.png");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            assert!(contain_existing_file(&root, "link.png").is_none());
        }
    }

    #[tokio::test]
    async fn upscale_card_loop_refreshes_need_on_judge_again() {
        use std::sync::Mutex;

        struct ChangingHardware {
            state: Mutex<(models::fit::Target, Option<u64>)>,
        }

        #[async_trait::async_trait]
        impl crate::studio::deps::LocalHardware for ChangingHardware {
            async fn target(&self) -> (models::fit::Target, String, Option<String>) {
                let target = self
                    .state
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .0
                    .clone();
                (target, "vulkan".into(), None)
            }

            async fn device_total_bytes(&self) -> Option<u64> {
                Some(16 * 1024 * 1024 * 1024)
            }

            fn chat_device_bytes(&self) -> Option<u64> {
                self.state.lock().unwrap_or_else(PoisonError::into_inner).1
            }

            fn logical_cores(&self) -> usize {
                8
            }
        }

        let hw = ChangingHardware {
            state: Mutex::new((
                models::fit::Target::Gpu {
                    name: "GPU".into(),
                    free_bytes: 16 * 1024 * 1024 * 1024,
                    ram_free_bytes: Some(32 * 1024 * 1024 * 1024),
                },
                None,
            )),
        };
        let mut seen = Vec::new();
        let card = acquire_upscale_card(&hw, |need| {
            let attempt = seen.len();
            seen.push(need);
            let next = if attempt == 0 {
                *hw.state.lock().unwrap_or_else(PoisonError::into_inner) = (
                    models::fit::Target::AppleUnified {
                        working_set_bytes: 24 * 1024 * 1024 * 1024,
                        ram_free_bytes: Some(32 * 1024 * 1024 * 1024),
                    },
                    Some(5 * 1024 * 1024 * 1024),
                );
                Card::JudgeAgain
            } else {
                Card::Granted(Grant::Alongside, Box::new(()))
            };
            async move { next }
        })
        .await;
        assert!(matches!(card, Card::Granted(Grant::Alongside, _)));
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].judged_with, None);
        assert!(!seen[0].shared_memory);
        assert_eq!(seen[1].judged_with, Some(5 * 1024 * 1024 * 1024));
        assert!(seen[1].shared_memory);
    }
}
