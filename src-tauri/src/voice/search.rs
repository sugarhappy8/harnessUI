//! Voice models from Hugging Face (0.3.0, design 6.3 "Search and detail"): the search
//! (`voice_search`), a repository's page (`voice_repo`) and its download (`voice_download_repo`).
//!
//! - **Verdicts.** A search result's verdict comes from its smallest mmproj's first 64 KiB
//!   (`HfClient::fetch_head`, `gguf::read_prefix`, `voice::judge_mmproj`); a repository's page
//!   reads every mmproj the same way. The reads follow the repository page's file checks (F7):
//!   what this session read before answers first (kept by repository, commit and file), at
//!   most [`READS_AT_ONCE`] are asked at a time, none after one shared wait, and none while
//!   Hugging Face limits this network (`hub::RATE_LIMIT`, which a refusal sets). A read that
//!   was not asked or not answered in time leaves the verdict unknown; a refusal (a gated
//!   repository, a file not there) or bytes that are no header say it could not be read. Of a
//!   file not named an mmproj, bytes that are no header say it is no speech part.
//! - **Gated repositories** are not read without a token: a result's verdict stays unknown and
//!   a page says it could not be read, with `gated` set, so the webview shows the gate line
//!   with *Open Settings* (Task F4's state).
//! - **Pairs.** A page pairs each single-file backbone (`models::classify`) with each mmproj
//!   whose own header has a speech part Voice runs, sized against this computer's memory as the
//!   voice engine sizes a model ([`fit`]), and picks the smallest pair that fits comfortably
//!   with the first speech mmproj.
//! - **Download.** One `DownloadManager` group of the two files, pinned to the page's commit and
//!   each file's size and SHA-256, as a suggested model's (`models::plan_group`).

use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use models::RepoFile;
use models::hf::{Gated, HfClient, HfError, RepoDetail, VoiceSearchHit};
use models::voice::{CantRun, VoiceVerdict};
use sha2::{Digest, Sha256};
use store::VoiceSource;
use tauri::{AppHandle, Manager, State};

use super::dto::{PairFit, VoicePair, VoiceRepoDetail, VoiceSearchResult};
use super::errors;
use super::models::{PlannedDownload, VoiceGroup, VoiceGroupPart, files_in_use, plan_group};
use crate::commands::only_main_window;
use crate::downloads::DownloadManager;
use crate::error::{AppError, AppResult};
use crate::hub::file_check::FIRST_BYTES;
use crate::hub::{
    FILE_CHECK_WAIT, Hub as _, LiveHub, RATE_LIMIT, RateLimit, UsedFile, hf_error, is_commit,
    remember_up_to,
};
use crate::state::AppState;

/// How many mmproj headers are read at a time.
pub const READS_AT_ONCE: usize = 4;

/// Verdicts remembered at most; the oldest goes first.
const VERDICTS_MAX: usize = 1024;

/// Each mmproj's verdict read in this session, by endpoint, token, repository, commit and file
/// (`LiveHub::key`): a file at a commit never changes. In memory only.
static VERDICTS: LazyLock<
    Mutex<std::collections::HashMap<String, (std::time::Instant, VoiceVerdict)>>,
> = LazyLock::new(Default::default);

// ---- commands ----------------------------------------------------------------------------------

/// Voice models on Hugging Face for `text` (all of them for empty text), at most 30, each with
/// the verdict its smallest mmproj's header gives, when it was read in time.
#[tauri::command]
pub async fn voice_search(
    window: tauri::WebviewWindow,
    app: AppHandle,
    text: String,
) -> AppResult<Vec<VoiceSearchResult>> {
    only_main_window(window.label())?;
    let client = crate::hub::hf_client_for(&app, net::Reason::Voice).await?;
    search(&client, &RATE_LIMIT, &text, FILE_CHECK_WAIT)
        .await
        .map_err(hf_error)
}

/// Repository `repo`'s page in *Get models*: its verdict, its pairs of files sized against this
/// computer, the pair picked, its licence and the installed model made from it.
#[tauri::command]
pub async fn voice_repo(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    repo: String,
) -> AppResult<VoiceRepoDetail> {
    only_main_window(window.label())?;
    let client = crate::hub::hf_client_for(&app, net::Reason::Voice).await?;
    let memory = models::hardware::system_memory().map(|m| m.total_bytes);
    repo_detail(
        &client,
        &RATE_LIMIT,
        &state.store,
        &repo,
        memory,
        FILE_CHECK_WAIT,
    )
    .await
}

/// Starts the download of `backbone` and `mmproj` of `repo` at `revision` (the commit its page
/// showed): one group, refused before it starts when it will not fit. Answers the download
/// group; the model joins the list when both files are checked and Voice can run it
/// (`voice-models-changed`).
#[tauri::command]
pub async fn voice_download_repo(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    repo: String,
    revision: String,
    backbone: String,
    mmproj: String,
) -> AppResult<String> {
    only_main_window(window.label())?;
    let client = crate::hub::hf_client_for(&app, net::Reason::Voice).await?;
    let models_dir = crate::hub::models_dir(&app).await;
    super::models::make_models_dir(&models_dir).await?;
    let used = files_in_use(&state.store, &models_dir).await?;
    let planned = plan_repo_download(
        &client,
        &RATE_LIMIT,
        &models_dir,
        &used,
        &Pick {
            repo: &repo,
            revision: &revision,
            backbone: &backbone,
            mmproj: &mmproj,
        },
    )
    .await?;
    let downloads = app.state::<Arc<DownloadManager>>().inner().clone();
    downloads.start(&app, planned.meta, planned.files).await
}

// ---- reading an mmproj's verdict ---------------------------------------------------------------

/// A verdict that says the files could not be read.
fn not_read() -> VoiceVerdict {
    VoiceVerdict::CantRun {
        reason: CantRun::NotRead,
        projector: None,
    }
}

/// A verdict that says there is no speech part.
fn no_speech_part() -> VoiceVerdict {
    VoiceVerdict::CantRun {
        reason: CantRun::NoSpeechPart,
        projector: None,
    }
}

/// A verdict this session read before for `file` of `repo` at `commit`.
fn cached_verdict(live: &LiveHub, repo: &str, commit: &str, file: &str) -> Option<VoiceVerdict> {
    let key = live.key(repo, &["voice", commit, file])?;
    let verdicts = VERDICTS.lock().ok()?;
    verdicts.get(&key).map(|(_, v)| v.clone())
}

/// The verdict of mmproj `file` of `repo` at `commit` from its first [`FIRST_BYTES`]
/// (`voice::judge_mmproj`): bytes that are no header could not be read. Kept for the session
/// when `commit` is a commit.
async fn read_verdict(
    client: &HfClient,
    live: &LiveHub,
    repo: &str,
    commit: &str,
    file: &str,
) -> Result<VoiceVerdict, HfError> {
    if let Some(verdict) = cached_verdict(live, repo, commit, file) {
        return Ok(verdict);
    }
    let bytes = client.fetch_head(repo, commit, file, FIRST_BYTES).await?;
    let verdict = match models::gguf::read_prefix(&bytes) {
        Ok(header) => models::voice::judge_mmproj(&header),
        Err(_) => not_read(),
    };
    if is_commit(commit)
        && let Some(key) = live.key(repo, &["voice", commit, file])
        && let Ok(mut verdicts) = VERDICTS.lock()
    {
        remember_up_to(&mut verdicts, key, verdict.clone(), VERDICTS_MAX);
    }
    Ok(verdict)
}

/// What one speech part's header says when it is read by `deadline`: `None` when its turn comes
/// after the wait or while Hugging Face limits this network (not asked), or when it was not
/// answered in time, or the network failed; [`CantRun::NotRead`] when Hugging Face refused it
/// (a gated repository, a file not there) or its bytes are no header. With `other_name` (a file
/// not named an mmproj, [`fallback_speech_candidates`]) bytes that are no header are no speech
/// part. A refusal for too many requests is remembered (`limit`), as the repository page's file
/// checks do.
async fn verdict_by(
    client: &HfClient,
    live: &LiveHub,
    limit: &RateLimit,
    (repo, commit, file): (&str, &str, &str),
    other_name: bool,
    deadline: tokio::time::Instant,
) -> Option<VoiceVerdict> {
    let as_read = |verdict: VoiceVerdict| {
        if other_name && verdict == not_read() {
            no_speech_part()
        } else {
            verdict
        }
    };
    if let Some(verdict) = cached_verdict(live, repo, commit, file) {
        return Some(as_read(verdict));
    }
    let now = tokio::time::Instant::now();
    if now >= deadline || limit.limits(now) {
        return None;
    }
    let read = tokio::time::timeout_at(deadline, read_verdict(client, live, repo, commit, file))
        .await
        .ok()?;
    match limit.noted(read) {
        Ok(verdict) => Some(as_read(verdict)),
        Err(
            HfError::NeedsToken | HfError::NeedsTerms | HfError::NotFound | HfError::FileNotFound,
        ) => Some(not_read()),
        Err(_) => None,
    }
}

/// Whether a repository's files may be read: not a gated one without a token (Hugging Face
/// would refuse every read).
fn may_read(client: &HfClient, gated: Gated) -> bool {
    gated == Gated::No || client.has_token()
}

// ---- search ------------------------------------------------------------------------------------

/// The body of `voice_search`: the hits of `HfClient::search_voice` for `text`, each with the
/// verdict of its smallest mmproj ([`smallest_mmproj`]), read within one `wait` for them all.
/// A repository with no mmproj has no speech part; a gated one is not read without a token.
/// The search itself is asked even under a remembered rate limit, as the repository page is.
pub(crate) async fn search(
    client: &HfClient,
    limit: &RateLimit,
    text: &str,
    wait: Duration,
) -> Result<Vec<VoiceSearchResult>, HfError> {
    use futures_util::StreamExt as _;
    let hits = limit.noted(client.search_voice(text).await)?;
    let live = LiveHub::new(Some(client.clone()));
    let deadline = tokio::time::Instant::now() + wait;
    let reads: Vec<_> = hits
        .iter()
        .map(|hit| search_verdict(client, &live, limit, hit, deadline))
        .collect();
    let verdicts: Vec<Option<VoiceVerdict>> = futures_util::stream::iter(reads)
        .buffered(READS_AT_ONCE)
        .collect()
        .await;
    Ok(hits
        .into_iter()
        .zip(verdicts)
        .map(|(hit, verdict)| VoiceSearchResult {
            gated: hit.summary.gated != Gated::No,
            repo: hit.summary.id,
            downloads: hit.summary.downloads,
            likes: hit.summary.likes,
            updated: hit.summary.last_modified,
            licence: hit.summary.license,
            verdict,
        })
        .collect())
}

/// Up to this many non-mmproj-named `.gguf` files under [`FALLBACK_SPEECH_MAX_BYTES`] are header-
/// inspected when a repository has no file named `mmproj` (0.7.0 C11).
const FALLBACK_SPEECH_PROBES: usize = 4;
const FALLBACK_SPEECH_MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Candidate `.gguf` files that may be a speech part not named `mmproj`: requires at least two
/// `.gguf` files in the repo (a voice model pairs a backbone with a speech part), smaller than
/// 4 GiB, smallest first, capped at [`FALLBACK_SPEECH_PROBES`].
fn fallback_speech_candidates(files: &[RepoFile]) -> Vec<RepoFile> {
    let total_ggufs = files
        .iter()
        .filter(|f| f.path.to_ascii_lowercase().ends_with(".gguf"))
        .count();
    if total_ggufs < 2 {
        return Vec::new();
    }
    let mut ggufs: Vec<RepoFile> = files
        .iter()
        .filter(|f| {
            f.path.to_ascii_lowercase().ends_with(".gguf")
                && f.size < FALLBACK_SPEECH_MAX_BYTES
                && !f.path.to_ascii_lowercase().contains("mmproj")
        })
        .cloned()
        .collect();
    ggufs.sort_by_key(|f| (f.size, f.path.clone()));
    ggufs.truncate(FALLBACK_SPEECH_PROBES);
    ggufs
}

/// One search result's verdict ([`search`]).
async fn search_verdict(
    client: &HfClient,
    live: &LiveHub,
    limit: &RateLimit,
    hit: &VoiceSearchHit,
    deadline: tokio::time::Instant,
) -> Option<VoiceVerdict> {
    if let Some(mmproj) = smallest_mmproj(&hit.files) {
        if !may_read(client, hit.summary.gated) {
            return None;
        }
        let commit = hit.commit.as_deref().unwrap_or("main");
        return verdict_by(
            client,
            live,
            limit,
            (&hit.summary.id, commit, &mmproj.path),
            false,
            deadline,
        )
        .await;
    }
    // 0.7.0 C11: when no file is named mmproj, inspect up to 4 small `.gguf` headers in case
    // the speech part uses another name. Only when each was read and none is one is there none.
    let candidates = fallback_speech_candidates(&hit.files);
    if candidates.is_empty() {
        return Some(no_speech_part());
    }
    if !may_read(client, hit.summary.gated) {
        return None;
    }
    let commit = hit.commit.as_deref().unwrap_or("main");
    let (mut unanswered, mut refused) = (false, false);
    for cand in candidates {
        match verdict_by(
            client,
            live,
            limit,
            (&hit.summary.id, commit, &cand.path),
            true,
            deadline,
        )
        .await
        {
            None => unanswered = true,
            Some(VoiceVerdict::CantRun {
                reason: CantRun::NotRead,
                ..
            }) => refused = true,
            Some(VoiceVerdict::CantRun {
                reason: CantRun::NoSpeechPart,
                ..
            }) => {}
            Some(verdict) => return Some(verdict),
        }
    }
    if unanswered {
        None
    } else if refused {
        Some(not_read())
    } else {
        Some(no_speech_part())
    }
}

/// A repository's smallest mmproj (`models::classify`'s projectors): by size when the listing
/// gave sizes, else by the bits per weight its name says (a search answer gives no sizes; the
/// verdict is the same in every copy of one speech part), then by path.
fn smallest_mmproj(files: &[RepoFile]) -> Option<RepoFile> {
    models::classify(files)
        .projectors
        .into_iter()
        .min_by_key(|f| {
            let bits = models::quant_label(&f.path)
                .and_then(|label| models::files::bits_per_weight(&label))
                .unwrap_or(16.0);
            (f.size, (bits * 100.0) as u32, f.path.clone())
        })
}

// ---- a repository's page -----------------------------------------------------------------------

/// The body of `voice_repo`: `repo`'s listing (remembered for the session), each of its
/// mmprojs' verdicts ([`mmproj_verdicts`]), its pairs sized against `memory` (the computer's
/// total memory, when known), the pair picked ([`chosen`]), its licence, and on each pair the
/// installed model made from it ([`name_installed`]). A gated repository is not read without a token: it says it could not be read,
/// with `gated` set.
pub(crate) async fn repo_detail(
    client: &HfClient,
    limit: &RateLimit,
    store: &store::Store,
    repo: &str,
    memory: Option<u64>,
    wait: Duration,
) -> AppResult<VoiceRepoDetail> {
    let live = LiveHub::new(Some(client.clone()));
    let detail = limit
        .noted(live.listing(repo, None).await)
        .map_err(hf_error)?;
    // The download asks for it at its commit: it answers from the session.
    live.remember_listing(Some(&detail.commit), detail.clone());
    let classified = models::classify(&detail.files);
    // 0.7.0 C11: if no file is named `mmproj`, probe up to 4 small GGUF files (< 4 GiB) so
    // speech parts under another name are discovered by header.
    let using_fallback = classified.projectors.is_empty();
    let projectors = if using_fallback {
        fallback_speech_candidates(&detail.files)
    } else {
        classified.projectors.clone()
    };
    let verdicts = mmproj_verdicts(
        client,
        &live,
        limit,
        &detail,
        &projectors,
        using_fallback,
        wait,
    )
    .await;
    let discovered_speech_paths: std::collections::HashSet<&str> = projectors
        .iter()
        .zip(&verdicts)
        .filter_map(|(f, v)| match v {
            Some(VoiceVerdict::Works { .. }) => Some(f.path.as_str()),
            _ => None,
        })
        .collect();
    let backbones: Vec<&models::Variant> = classified
        .variants
        .iter()
        .filter(|v| {
            !v.is_split() && !discovered_speech_paths.contains(v.first_file().path.as_str())
        })
        .collect();
    let verdict = repo_verdict(&verdicts, !backbones.is_empty());
    let speech: Vec<(&RepoFile, &VoiceVerdict)> = projectors
        .iter()
        .zip(&verdicts)
        .filter_map(|(file, verdict)| match verdict {
            Some(v @ VoiceVerdict::Works { .. }) => Some((file, v)),
            _ => None,
        })
        .collect();
    let mut pairs = pairs(&backbones, &speech, memory);
    let chosen = chosen(&pairs, speech.first().map(|(f, _)| f.path.as_str()));
    name_installed(store, &detail.id, &mut pairs).await?;
    Ok(VoiceRepoDetail {
        repo: detail.id.clone(),
        revision: detail.commit.clone(),
        verdict,
        licence: Some(crate::studio::local_cmd::licence_dto(
            &models::gen_search::repo_licence(&detail),
        )),
        gated: detail.gated != Gated::No,
        pairs,
        chosen,
    })
}

/// The verdict of each of `projectors` of `detail`, in their order: what this session read
/// before, then the rest read [`READS_AT_ONCE`] at a time within one `wait` ([`verdict_by`]).
/// `None` for one not read. None is read in a gated repository without a token. `other_name`:
/// they are not named mmprojs.
async fn mmproj_verdicts(
    client: &HfClient,
    live: &LiveHub,
    limit: &RateLimit,
    detail: &RepoDetail,
    projectors: &[RepoFile],
    other_name: bool,
    wait: Duration,
) -> Vec<Option<VoiceVerdict>> {
    use futures_util::StreamExt as _;
    if !may_read(client, detail.gated) {
        return vec![None; projectors.len()];
    }
    let deadline = tokio::time::Instant::now() + wait;
    let reads: Vec<_> = projectors
        .iter()
        .map(|file| {
            verdict_by(
                client,
                live,
                limit,
                (&detail.id, &detail.commit, &file.path),
                other_name,
                deadline,
            )
        })
        .collect();
    futures_util::stream::iter(reads)
        .buffered(READS_AT_ONCE)
        .collect()
        .await
}

/// A repository's verdict from its mmprojs' (`None`: not read) and whether it has a
/// single-file backbone: it works with the first speech mmproj that Voice runs and a backbone;
/// with such an mmproj and no backbone it has no model file; else, when an mmproj was not read,
/// it could not be read; else the first speech part Voice does not run says why (songs, live
/// conversation only, a newer version); else it has no speech part.
fn repo_verdict(verdicts: &[Option<VoiceVerdict>], has_backbone: bool) -> VoiceVerdict {
    let works = verdicts
        .iter()
        .flatten()
        .find(|v| matches!(v, VoiceVerdict::Works { .. }));
    if let Some(works) = works {
        return match works {
            VoiceVerdict::Works { family, .. } if !has_backbone => VoiceVerdict::CantRun {
                reason: CantRun::NoBackbone,
                projector: Some(family.clone()),
            },
            works => works.clone(),
        };
    }
    if verdicts.iter().any(Option::is_none) {
        return not_read();
    }
    verdicts
        .iter()
        .flatten()
        .find(|v| {
            matches!(
                v,
                VoiceVerdict::CantRun {
                    reason: CantRun::Songs | CantRun::LiveOnly | CantRun::NewerEngine,
                    ..
                }
            )
        })
        .or_else(|| {
            verdicts.iter().flatten().find(|v| {
                matches!(
                    v,
                    VoiceVerdict::CantRun {
                        reason: CantRun::NotRead,
                        ..
                    }
                )
            })
        })
        .cloned()
        .unwrap_or(VoiceVerdict::CantRun {
            reason: CantRun::NoSpeechPart,
            projector: None,
        })
}

/// Each of `backbones` with each of `speech` (the mmprojs whose headers say Voice runs them, in
/// `models::classify`'s order), smallest first, each sized against `memory` ([`fit`]). The
/// label is the backbone's quantization, with the mmproj's when there is more than one.
fn pairs(
    backbones: &[&models::Variant],
    speech: &[(&RepoFile, &VoiceVerdict)],
    memory: Option<u64>,
) -> Vec<VoicePair> {
    let mut out = Vec::new();
    for backbone in backbones {
        for (mmproj, _) in speech {
            let size_bytes = backbone.total_size.saturating_add(mmproj.size);
            let label = if speech.len() > 1 {
                let part =
                    models::quant_label(&mmproj.path).unwrap_or_else(|| file_stem(&mmproj.path));
                format!("{} · {part}", backbone.label)
            } else {
                backbone.label.clone()
            };
            out.push(VoicePair {
                backbone: backbone.first_file().path.clone(),
                mmproj: mmproj.path.clone(),
                size_bytes,
                label,
                fit: fit(size_bytes, memory),
                installed_id: None,
            });
        }
    }
    // Stable: pairs of one size keep the mmprojs' order.
    out.sort_by_key(|p| p.size_bytes);
    out
}

/// How a model whose two files take `files_bytes` fits a computer with `memory` bytes in all,
/// by the voice engine's own size of a running model (`engine::card_need`: three times its
/// files and 512 MiB): comfortably when that and the fit check's spare fit the memory less what
/// the fit check keeps for the system and other apps (`models::fit`), tight when it fits the
/// memory at all, else too big; unknown when the computer did not say.
pub(crate) fn fit(files_bytes: u64, memory: Option<u64>) -> PairFit {
    let Some(memory) = memory else {
        return PairFit::Unknown;
    };
    let need = super::engine::card_need(files_bytes);
    let room = memory.saturating_sub(models::fit::RAM_RESERVE_BYTES);
    if need.saturating_add(models::fit::SPARE_BYTES) <= room {
        PairFit::Comfortable
    } else if need <= memory {
        PairFit::Tight
    } else {
        PairFit::TooBig
    }
}

/// The pair picked for this computer among `pairs` (smallest first): the smallest that fits
/// comfortably with the first speech mmproj (`first`), else the smallest with it that fits
/// tightly, else the smallest with it. `None` when there are no pairs.
fn chosen(pairs: &[VoicePair], first: Option<&str>) -> Option<usize> {
    let first = first?;
    let with_first = || {
        pairs
            .iter()
            .enumerate()
            .filter(move |(_, p)| p.mmproj == first)
    };
    with_first()
        .find(|(_, p)| p.fit == PairFit::Comfortable)
        .or_else(|| with_first().find(|(_, p)| p.fit == PairFit::Tight))
        .or_else(|| with_first().next())
        .map(|(i, _)| i)
}

/// Names on each of `pairs` of `repo` the installed model made from exactly it (Task WW1): its
/// id is the pair's [`repo_model_id`], so a model of the repository made of other files names
/// no pair, and each pair not installed keeps its Download.
async fn name_installed(
    store: &store::Store,
    repo: &str,
    pairs: &mut [VoicePair],
) -> AppResult<()> {
    let rows = store.voice_models().await?;
    for pair in pairs {
        let id = repo_model_id(repo, &pair.backbone, &pair.mmproj);
        pair.installed_id = rows.iter().any(|row| row.id == id).then_some(id);
    }
    Ok(())
}

// ---- download ----------------------------------------------------------------------------------

/// The id of the installed model a searched pair becomes: `repo:` and the first 16 hex of the
/// SHA-256 of the repository (lower case), the backbone and the mmproj. A later revision of the
/// same pair replaces it.
pub(crate) fn repo_model_id(repo: &str, backbone: &str, mmproj: &str) -> String {
    let digest = Sha256::digest(format!(
        "{}\n{backbone}\n{mmproj}",
        repo.to_ascii_lowercase()
    ));
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("repo:{hex}")
}

/// What `voice_download_repo` downloads: two files of a repository at a commit.
pub(crate) struct Pick<'a> {
    pub repo: &'a str,
    pub revision: &'a str,
    pub backbone: &'a str,
    pub mmproj: &'a str,
}

/// The body of `voice_download_repo`: the download of `pick` into `models_dir`, planned and not
/// started ([`plan_group`]). The listing at the commit is the page's (remembered for the
/// session), else asked for. Refused when the revision is not a commit, the files are not a
/// single-file backbone and a speech part of it (an mmproj or, with no file named one, one the
/// page finds by its header), a file has no SHA-256, or the speech part's header says Voice
/// can't run it.
pub(crate) async fn plan_repo_download(
    client: &HfClient,
    limit: &RateLimit,
    models_dir: &Path,
    used: &[UsedFile],
    pick: &Pick<'_>,
) -> AppResult<PlannedDownload> {
    models::hf::validate_repo_id(pick.repo).map_err(hf_error)?;
    if !is_commit(pick.revision) {
        return Err(errors::version_not_pinned());
    }
    let live = LiveHub::new(Some(client.clone()));
    let detail = limit
        .noted(live.listing(pick.repo, Some(pick.revision)).await)
        .map_err(hf_error)?;
    let classified = models::classify(&detail.files);
    let backbone = classified
        .variants
        .iter()
        .find(|v| !v.is_split() && v.first_file().path == pick.backbone)
        .ok_or_else(errors::pair_not_in_model)?;
    let other_name = classified.projectors.is_empty();
    let speech_parts = if other_name {
        fallback_speech_candidates(&detail.files)
    } else {
        classified.projectors.clone()
    };
    let mmproj = speech_parts
        .iter()
        .find(|f| f.path == pick.mmproj && f.path != pick.backbone)
        .ok_or_else(errors::pair_not_in_model)?;
    let part = |f: &RepoFile| {
        f.sha256
            .clone()
            .map(|sha256| VoiceGroupPart {
                path: f.path.clone(),
                size: f.size,
                sha256,
            })
            .ok_or_else(errors::no_checksum)
    };
    let (backbone_part, mmproj_part) = (part(backbone.first_file())?, part(mmproj)?);
    let deadline = tokio::time::Instant::now() + FILE_CHECK_WAIT;
    let verdict = verdict_by(
        client,
        &live,
        limit,
        (&detail.id, &detail.commit, &mmproj.path),
        other_name,
        deadline,
    )
    .await;
    // A header that says Voice can't run it is refused now; one not read is checked from disk
    // when the files are in.
    if let Some(VoiceVerdict::CantRun { reason, .. }) = verdict
        && reason != CantRun::NotRead
    {
        return Err(errors::cant_run(reason));
    }
    let licence = models::gen_search::repo_licence(&detail);
    let voice = VoiceGroup {
        voice_model_id: repo_model_id(&detail.id, &backbone_part.path, &mmproj_part.path),
        catalog_id: None,
        name: model_name(&detail.id, &backbone.label),
        languages: detail
            .info
            .languages
            .iter()
            .filter(|l| !l.eq_ignore_ascii_case("multilingual"))
            .cloned()
            .collect(),
        source: VoiceSource::Search,
        repo: detail.id.clone(),
        revision: detail.commit.clone(),
        backbone: backbone_part,
        mmproj: mmproj_part,
        licence_json: Some(serde_json::to_string(&licence).map_err(AppError::internal)?),
    };
    plan_group(voice, models_dir, used)
}

/// A searched model's name: its repository's name without a `GGUF` ending, words apart, and
/// the backbone's quantization (`Kokoro 82M Q8_0`).
pub(crate) fn model_name(repo: &str, label: &str) -> String {
    let name = repo.rsplit('/').next().unwrap_or(repo);
    format!("{} {label}", plain_words(strip_gguf(name)))
}

/// `name` without a `-GGUF`, `_GGUF` or `.GGUF` ending, in any case.
fn strip_gguf(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    for ending in ["-gguf", "_gguf", ".gguf"] {
        if lower.ends_with(ending) {
            return &name[..name.len() - ending.len()];
        }
    }
    name
}

/// `name` with dashes and underscores as spaces, and no doubled or edge spaces.
pub(crate) fn plain_words(name: &str) -> String {
    name.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A file's name without its folders and its `.gguf` ending.
pub(crate) fn file_stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    strip_gguf(name).to_string()
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
