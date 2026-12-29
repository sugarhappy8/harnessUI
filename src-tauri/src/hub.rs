//! Model manager commands (ARCHITECTURE.md 11): Hugging Face search and detail,
//! downloads, installed models, hardware detection, the fit check, the catalog and
//! first run.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use models::catalog::{Catalog, Entry, Suggestion, first_run};
use models::download::FileSpec;
use models::fit::{FitInput, Target};
use models::hf::{HfClient, HfConfig, HfError, SearchPage, SearchQuery};
use models::summary::ModelSummary;
use serde::Serialize;
use store::{ModelInput, ModelSource};
use tauri::{AppHandle, Manager, State};

use crate::downloads::{DownloadGroupDto, DownloadManager, GroupMeta};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

mod compare;
// 0.3.0 (V9): Voice's search reads its files through the same session cache.
pub(crate) use compare::{
    Hub, Installed, LiveHub, catalog_click_convention_of, catalog_name_of, catalog_temperature_of,
    is_commit, remember_up_to,
};
// 0.3.0 (F7): what the runner makes of one file, from the file's own first bytes.
pub(crate) mod file_check;
// 0.3.0 (F7): what a repository's page says of its model and its files before a click.
mod page;
pub(crate) use page::installed_verdict;
use page::{known_checks, page_checks};
// 0.3.0 (V9): and under the same remembered rate limit and wait.
pub(crate) use page::{FILE_CHECK_WAIT, RATE_LIMIT, RateLimit};
pub(crate) use page::{page_kind, template_flags};
// 0.0.7 (P2): which image file a load uses, ones that could not be read, downloading one.
pub mod image_file;
// 0.6.0 (D1.4b–D1.4c): MTP speed-up files (mtp-*.gguf), unreadable stamps, downloading one.
pub mod speedup_file;

const HF_TOKEN_KEY: &str = "hf-token";
const SETTING_MODELS_DIR: &str = "modelsDir";
const SETTING_HF_ENDPOINT: &str = "hfEndpoint";
const SETTING_FIRST_RUN_DONE: &str = "firstRunDone";
const SETTING_CATALOG: &str = "catalog";
/// Bytes read from the start of a GGUF to get its parameters before download.
const HEAD_BYTES: u64 = 6 * 1024 * 1024;

pub(crate) fn hf_error(e: HfError) -> AppError {
    let (code, message, next) = match &e {
        HfError::NeedsToken => (
            "hf_needs_token",
            "This model is gated.",
            "Add a Hugging Face token in Settings → Hugging Face.",
        ),
        HfError::NeedsTerms => (
            "hf_needs_terms",
            "You have not accepted this model's terms.",
            "Open the model page on Hugging Face and accept its terms.",
        ),
        HfError::NotFound => (
            "hf_not_found",
            "That repository was not found, or it is private.",
            "Check the name.",
        ),
        HfError::FileNotFound => (
            "hf_file_not_found",
            "That file is not in the repository.",
            "Open the model again.",
        ),
        HfError::RateLimited(_) => (
            "hf_rate_limited",
            "Hugging Face is limiting requests from this network.",
            "Wait a minute, then try again.",
        ),
        HfError::InvalidToken => (
            "hf_invalid_token",
            "The Hugging Face token is not valid.",
            "Paste a new token.",
        ),
        HfError::Network(_) => (
            "network",
            "Hugging Face could not be reached.",
            "Check your connection. Everything else in the app works offline.",
        ),
        HfError::BlockedHost(_) => (
            "blocked_host",
            "The download was redirected to a host the app does not trust.",
            "Report this; Hugging Face may have changed its download servers.",
        ),
        _ => (
            "hf_error",
            "Hugging Face returned an unexpected answer.",
            "Try again later.",
        ),
    };
    AppError::new(code, message, next, e.to_string())
}

/// The Hub client with the user's token (official endpoint only) and mirror setting,
/// noted in the contact list under `reason`.
pub async fn hf_client_for(app: &AppHandle, reason: net::Reason) -> AppResult<HfClient> {
    let state = app.state::<AppState>();
    let endpoint: Option<String> = state.store.get_setting(SETTING_HF_ENDPOINT).await?;
    let token = state.secrets.get(HF_TOKEN_KEY).ok().flatten();
    let info = app.package_info();
    HfClient::new(HfConfig {
        endpoint: endpoint.unwrap_or_else(|| models::hf::OFFICIAL_ENDPOINT.to_string()),
        token,
        user_agent: format!("{}/{}", info.name, info.version),
        reason,
    })
    .map_err(hf_error)
}

/// The Hub client with the user's token (official endpoint only) and mirror setting.
pub async fn hf_client(app: &AppHandle) -> AppResult<HfClient> {
    hf_client_for(app, net::Reason::ModelSearchAndDownload).await
}

/// The models folder: the setting, or `<home>/<app name>/models` (12).
pub async fn models_dir(app: &AppHandle) -> PathBuf {
    let state = app.state::<AppState>();
    if let Ok(Some(dir)) = state.store.get_setting::<String>(SETTING_MODELS_DIR).await {
        return PathBuf::from(dir);
    }
    let home = app.path().home_dir().unwrap_or_else(|_| PathBuf::from("."));
    home.join(app.package_info().name.clone()).join("models")
}

// ---- Hardware and fit -------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareDto {
    pub target: String,
    pub gpu_name: Option<String>,
    pub gpu_free_bytes: Option<u64>,
    pub ram_total_bytes: Option<u64>,
    pub ram_available_bytes: Option<u64>,
    pub usable_bytes: u64,
    pub backend: Option<String>,
    /// A Mac with an Intel processor: models run on the CPU there (see `detect`), which
    /// the first-run screen says in those words instead of "no supported GPU found".
    pub intel_mac: bool,
}

pub(crate) async fn detect(state: &AppState) -> (Target, HardwareDto) {
    let ram = models::hardware::system_memory();
    let backends = state.runtime.backends(false).await;
    let mib = 1024 * 1024;
    for kind in [
        runtime::BackendKind::Metal,
        runtime::BackendKind::Vulkan,
        runtime::BackendKind::Cuda,
        runtime::BackendKind::Rocm,
    ] {
        // A Mac with an Intel processor runs models on the CPU unless Metal is picked by
        // hand, so its suggestion is sized for system memory, not for the GPU.
        // TODO(M9): size it for the GPU when the user has picked Metal on such a Mac.
        if kind == runtime::BackendKind::Metal && crate::runtime_manager::auto_prefers_cpu() {
            continue;
        }
        let Some((b, p)) = backends
            .iter()
            .find(|(b, p)| b.kind == kind && p.is_usable())
        else {
            continue;
        };
        let Some(d) = runtime::pick_device(&p.devices) else {
            continue;
        };
        let free = d.free_mib.saturating_mul(mib);
        let (target, label) = if kind == runtime::BackendKind::Metal {
            (
                Target::AppleUnified {
                    working_set_bytes: free,
                    // 0.0.7 review: the saved copies of a long chat take this memory.
                    ram_free_bytes: ram.map(|m| m.available_bytes),
                },
                "apple",
            )
        } else {
            (
                Target::Gpu {
                    name: d.description.clone(),
                    free_bytes: free,
                    // 0.0.7 review m5: unknown stays unknown, not 0.
                    ram_free_bytes: ram.map(|m| m.available_bytes),
                },
                "gpu",
            )
        };
        let usable = match &target {
            Target::AppleUnified {
                working_set_bytes, ..
            } => *working_set_bytes,
            Target::Gpu { free_bytes, .. } => *free_bytes,
            Target::Cpu { .. } => 0,
        };
        return (
            target,
            HardwareDto {
                target: label.into(),
                gpu_name: Some(d.description.clone()),
                gpu_free_bytes: Some(free),
                ram_total_bytes: ram.map(|m| m.total_bytes),
                ram_available_bytes: ram.map(|m| m.available_bytes),
                usable_bytes: usable,
                backend: Some(b.kind.as_str().to_string()),
                intel_mac: false,
            },
        );
    }
    cpu_hardware(
        ram.map(|m| m.total_bytes),
        ram.map(|m| m.available_bytes),
        crate::runtime_manager::auto_prefers_cpu(),
    )
}

/// What is reported when models run on the CPU: no usable GPU, or a Mac with an Intel
/// processor (`intel_mac`), where the CPU is used even though there is one.
fn cpu_hardware(
    ram_total: Option<u64>,
    ram_available: Option<u64>,
    intel_mac: bool,
) -> (Target, HardwareDto) {
    let ram_free = ram_available.unwrap_or(0);
    (
        Target::Cpu {
            ram_free_bytes: ram_free,
        },
        HardwareDto {
            target: "cpu".into(),
            gpu_name: None,
            gpu_free_bytes: None,
            ram_total_bytes: ram_total,
            ram_available_bytes: ram_available,
            usable_bytes: ram_free.saturating_sub(models::fit::RAM_RESERVE_BYTES),
            backend: Some("cpu".into()),
            intel_mac,
        },
    )
}

#[tauri::command]
pub async fn hardware_info(state: State<'_, AppState>) -> AppResult<HardwareDto> {
    Ok(detect(&state).await.1)
}

// ---- Search and detail ------------------------------------------------------

/// One search result for the chat's Browse: the listing's summary and, when the listing gives
/// a parameter count, an estimated size and fit verdict (0.4.0). The estimate is never read
/// from a file; the repository page has the exact ones.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultView {
    #[serde(flatten)]
    pub summary: models::hf::RepoSummary,
    pub estimate: Option<models::SearchEstimate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPageView {
    pub items: Vec<SearchResultView>,
    pub next: Option<String>,
}

/// Adds the estimates. A model this version can't open yet gets none (the same rule as the
/// repository page: no verdict for what cannot load).
fn view_page(page: SearchPage, target: &Target) -> SearchPageView {
    SearchPageView {
        items: page
            .items
            .into_iter()
            .map(|summary| {
                let estimate = match (&summary.unknown_architecture, summary.parameters) {
                    (None, Some(p)) => models::search_estimate(p, target),
                    _ => None,
                };
                SearchResultView { summary, estimate }
            })
            .collect(),
        next: page.next,
    }
}

#[tauri::command]
pub async fn hub_search(
    app: AppHandle,
    state: State<'_, AppState>,
    query: SearchQuery,
) -> AppResult<SearchPageView> {
    let page = hf_client(&app)
        .await?
        .search(&query)
        .await
        .map_err(hf_error)?;
    let (target, _) = detect(&state).await;
    Ok(view_page(page, &target))
}

#[tauri::command]
pub async fn hub_search_next(
    app: AppHandle,
    state: State<'_, AppState>,
    next: String,
) -> AppResult<SearchPageView> {
    let page = hf_client(&app)
        .await?
        .search_next(&next)
        .await
        .map_err(hf_error)?;
    let (target, _) = detect(&state).await;
    Ok(view_page(page, &target))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantView {
    pub label: String,
    pub files: Vec<models::RepoFile>,
    pub total_size: u64,
    pub bits: Option<f32>,
    pub fit: Option<models::FitResult>,
    pub installed: bool,
    pub has_checksum: bool,
    /// 0.3.0 (F7): what this file's own first bytes say: what the click on Download would find.
    /// Set when the page is made only where it is known without a request ([`known_checks`]);
    /// `None` otherwise, and the webview asks `hub_file_checks` for the rest once the page
    /// shows (the row says "Checking…", then the verdict or "Not checked yet"). The click
    /// reads the file first in any case.
    pub check: Option<file_check::FileCheck>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoView {
    pub id: String,
    pub commit: String,
    pub gated: models::hf::Gated,
    pub license: Option<String>,
    pub architecture: Option<String>,
    pub architecture_supported: Option<bool>,
    /// Set with `architecture_supported == Some(false)` when no newer version would change it
    /// (a picture, video or speech model): the page says what it is, not that a newer version
    /// may open it.
    pub cant_open_why: Option<models::arch::Why>,
    pub context_length: Option<u64>,
    pub parameters: Option<u64>,
    pub template_tools: bool,
    pub template_thinking: bool,
    pub projector: Option<models::RepoFile>,
    pub variants: Vec<VariantView>,
    pub incomplete: Vec<String>,
    pub card: Option<String>,
    pub fit_context: u64,
}

#[tauri::command]
pub async fn hub_repo(
    app: AppHandle,
    state: State<'_, AppState>,
    repo_id: String,
    ctx: Option<u64>,
) -> AppResult<RepoView> {
    let client = hf_client(&app).await?;
    let detail = RATE_LIMIT
        .noted(client.repo(&repo_id, None).await)
        .map_err(hf_error)?;
    // 0.0.6: the comparison reuses this listing and header instead of asking again. 0.3.0
    // (F7): so do the checks of the page's files, which ask for it at its commit.
    let live = LiveHub::new(Some(client.clone()));
    let listed = Arc::new(detail.clone());
    live.remember_listing(None, listed.clone());
    live.remember_listing(Some(&detail.commit), listed);
    let classified = models::classify(&detail.files);
    let fit_context = ctx
        .unwrap_or(u64::from(
            crate::load_settings::browse_fit_ctx(&state).await,
        ))
        .max(512);

    // Read the header of the smallest variant to get the model's real parameters (once
    // per commit in a session: headers at a commit never change).
    let smallest = classified
        .variants
        .iter()
        .min_by_key(|v| v.total_size)
        .map(|v| v.first_file().path.clone());
    let head = async {
        match &smallest {
            Some(file) => RATE_LIMIT
                .noted(live.head(&detail.id, &detail.commit, file).await)
                .ok()
                .map(|s| (*s).clone()),
            None => None,
        }
    };
    let (summary, card) = tokio::join!(head, client.model_card(&detail.id, &detail.commit));
    let card = RATE_LIMIT.noted(card).ok();
    // 0.3.0 (F7): each row says what the click on it would find where that is known without a
    // request: the smallest file's header was read at length, and other files may have been
    // read earlier in this session. The page does not wait for the rest: the webview asks for
    // them once it shows (`hub_file_checks`).
    // A kind the pinned list lacks is judged as the load judges it (Task RW3).
    let newer = newer_kinds_now(&state).await;
    let files: Vec<&str> = classified
        .variants
        .iter()
        .map(|v| v.first_file().path.as_str())
        .collect();
    let mut checks: std::collections::HashMap<&str, Option<file_check::FileCheck>> = files
        .iter()
        .copied()
        .zip(known_checks(
            &live,
            &detail.id,
            &detail.commit,
            &files,
            newer,
        ))
        .collect();
    if let (Some(file), Some(summary)) = (&smallest, &summary) {
        // The smallest file's header was read at length: judged from it, no second read.
        let check = file_check::Kind::of_summary(summary).and_then(|kind| kind.check(newer));
        checks.insert(file.as_str(), check);
    }
    let (target, _) = detect(&state).await;
    let dir = models_dir(&app).await;
    let projector = classified.projectors.first().cloned();
    // An installed file is judged as its Compare column judges it (compare-fit-minors).
    let on_computer: Vec<compare::Installed> = state
        .store
        .list_models()
        .await?
        .iter()
        .map(compare::Installed::from_record)
        .collect();
    let fit_ctx = u32::try_from(fit_context).unwrap_or(u32::MAX);

    let mut variants = Vec::new();
    for v in &classified.variants {
        let estimate = summary.as_ref().map(|s| {
            // Every field is set today; the update keeps this call site unchanged when
            // fields are added (0.0.6 WP1b).
            #[allow(clippy::needless_update)]
            let input = FitInput {
                weights_bytes: v.total_size,
                projector_bytes: projector.as_ref().map_or(0, |p| p.size),
                // f16, as a load with the default settings stores it (0.0.7 P1: short-
                // memory layers counted at their window).
                kv: s.kv_size(models::summary::KvCacheType::F16),
                vocab_size: s.vocab_size.unwrap_or(0),
                ctx: fit_context,
                max_ctx: s
                    .context_length
                    .or(detail.gguf.as_ref().and_then(|g| g.context_length)),
                ..Default::default()
            };
            models::check(&input, &target)
        });
        let fit = compare::variant_fit(
            &on_computer,
            &StatePlans(&state),
            &detail.id,
            v,
            fit_ctx,
            estimate,
        )
        .await;
        let installed = variant_installed(&on_computer, &dir, &detail.id, v);
        variants.push(VariantView {
            label: v.label.clone(),
            files: v.files.clone(),
            total_size: v.total_size,
            bits: v.bits,
            fit,
            installed,
            has_checksum: v.files.iter().all(|f| f.sha256.is_some()),
            check: checks.get(v.first_file().path.as_str()).copied().flatten(),
        });
    }
    let judged = page_kind(summary.as_ref(), &detail, newer);
    let (template_tools, template_thinking) = template_flags(
        summary.as_ref(),
        (detail.template_tools, detail.template_thinking),
    );
    Ok(RepoView {
        architecture_supported: judged.supported,
        cant_open_why: judged.why,
        architecture: judged.name,
        context_length: summary
            .as_ref()
            .and_then(|s| s.context_length)
            .or(detail.gguf.as_ref().and_then(|g| g.context_length)),
        parameters: detail.gguf.as_ref().and_then(|g| g.parameters),
        template_tools,
        template_thinking,
        id: detail.id,
        commit: detail.commit,
        gated: detail.gated,
        license: detail.license,
        projector,
        variants,
        incomplete: classified.incomplete,
        card,
        fit_context,
    })
}

/// Whether a file of a repository's page is installed: by Compare's rule, wherever it is (in
/// the folder used before "Change folder", in a place of its own) while its file is there, or
/// at its place in the models folder now. A row stays when its file goes (an old folder
/// deleted, a drive unplugged): the file can then be downloaded again.
fn variant_installed(
    on_computer: &[compare::Installed],
    models_dir: &Path,
    repo: &str,
    v: &models::Variant,
) -> bool {
    let first = &v.first_file().path;
    let shas: Vec<Option<&str>> = v.files.iter().map(|f| f.sha256.as_deref()).collect();
    on_computer
        .iter()
        .any(|m| compare::installed_is(m, repo, first, &shas) && file_is_there(m))
        || at_its_place(on_computer, models_dir, repo, first)
}

/// Whether an installed model's file is still where its row says.
fn file_is_there(m: &compare::Installed) -> bool {
    Path::new(&m.path).is_file()
}

/// Whether an installed model is where a download of `repo`'s file `file` goes.
fn at_its_place(
    on_computer: &[compare::Installed],
    models_dir: &Path,
    repo: &str,
    file: &str,
) -> bool {
    models::download::destination(models_dir, repo, file).is_ok_and(|dest| {
        let dest = dest.display().to_string();
        on_computer.iter().any(|m| m.path == dest)
    })
}

/// 0.3.0 (F7): what the click on Download would find for each file of a repository's page, by
/// the path of each row's first file, read after the page shows so that it never waits for
/// them: the webview asks once the page shows and fills its rows in with the answer.
/// `revision` is the commit the page showed. A file not read (in time, past the page's share,
/// or while Hugging Face limits this network) has no verdict: its row says "Not checked yet".
#[tauri::command]
pub async fn hub_file_checks(
    window: tauri::WebviewWindow,
    app: AppHandle,
    repo_id: String,
    revision: String,
) -> AppResult<std::collections::BTreeMap<String, Option<file_check::FileCheck>>> {
    crate::commands::only_main_window(window.label())?;
    if !compare::is_commit(&revision) {
        return Err(AppError::bad_request(
            "The files of a page are checked at the commit it showed.",
        ));
    }
    let live = LiveHub::new(Some(hf_client(&app).await?));
    let newer = newer_kinds_now(&app.state::<AppState>()).await;
    page_checks(
        &live,
        &RATE_LIMIT,
        &repo_id,
        &revision,
        newer,
        FILE_CHECK_WAIT,
    )
    .await
    .map_err(hf_error)
}

// ---- Token ------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenStatus {
    pub saved: bool,
    pub account: Option<String>,
}

#[tauri::command]
pub async fn hub_token_status(state: State<'_, AppState>) -> AppResult<TokenStatus> {
    Ok(TokenStatus {
        saved: state.secrets.get(HF_TOKEN_KEY).ok().flatten().is_some(),
        account: None,
    })
}

/// Checks the token with Hugging Face, then stores it in the keychain.
#[tauri::command]
pub async fn hub_set_token(
    app: AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> AppResult<String> {
    let token = token.trim().to_string();
    if token.is_empty()
        || token.len() > 512
        || token.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(AppError::bad_request(
            "That does not look like a Hugging Face token.",
        ));
    }
    let info = app.package_info();
    let client = HfClient::new(HfConfig {
        endpoint: models::hf::OFFICIAL_ENDPOINT.into(),
        token: Some(token.clone()),
        user_agent: format!("{}/{}", info.name, info.version),
        reason: net::Reason::ModelSearchAndDownload,
    })
    .map_err(hf_error)?;
    let account = client.whoami().await.map_err(hf_error)?;
    state.secrets.set(HF_TOKEN_KEY, &token).map_err(|e| {
        AppError::new(
            "keychain",
            "The token could not be saved to the system keychain.",
            "Unlock the keychain and try again.",
            e.to_string(),
        )
    })?;
    Ok(account)
}

/// The mirror endpoint, or `None` for huggingface.co.
#[tauri::command]
pub async fn get_hf_endpoint(state: State<'_, AppState>) -> AppResult<Option<String>> {
    Ok(state.store.get_setting(SETTING_HF_ENDPOINT).await?)
}

/// Sets or clears the mirror. It must be https; the token is never sent to it.
#[tauri::command]
pub async fn set_hf_endpoint(
    state: State<'_, AppState>,
    endpoint: Option<String>,
) -> AppResult<()> {
    match endpoint
        .map(|e| e.trim().trim_end_matches('/').to_string())
        .filter(|e| !e.is_empty())
    {
        None => {
            state.store.delete_setting(SETTING_HF_ENDPOINT).await?;
        }
        Some(e) => {
            let url = url::Url::parse(&e)
                .map_err(|_| AppError::bad_request("The mirror address is not a valid URL."))?;
            if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() {
                return Err(AppError::bad_request(
                    "The mirror must be an https:// address without a user name.",
                ));
            }
            state.store.set_setting(SETTING_HF_ENDPOINT, &e).await?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn hub_clear_token(state: State<'_, AppState>) -> AppResult<()> {
    clear_token(state.secrets.as_ref())
}

/// Removes the token from the keychain. A token that is not there is removed already; an error
/// is a keychain that refused, and then the token is still there and still used.
fn clear_token(secrets: &dyn store::secrets::SecretStore) -> AppResult<()> {
    secrets.delete(HF_TOKEN_KEY).map_err(|e| {
        AppError::new(
            "keychain",
            "The token could not be removed from the system keychain, so it is still saved.",
            "Unlock the keychain and try again.",
            e.to_string(),
        )
    })
}

// ---- Downloads ----------------------------------------------------------------

pub(crate) fn file_spec(repo: &str, commit: &str, f: &models::RepoFile) -> FileSpec {
    FileSpec {
        repo: repo.into(),
        commit: commit.into(),
        path: f.path.clone(),
        size: f.size,
        sha256: f.sha256.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
async fn start_group(
    app: &AppHandle,
    repo: &str,
    commit: &str,
    label: &str,
    model_files: &[models::RepoFile],
    projector: Option<&models::RepoFile>,
    catalog_id: Option<String>,
    facts: Option<(crate::dto::HubFacts, Option<u64>)>,
    image_files: Option<Vec<models::RepoFile>>,
    speedup_files: Option<Vec<models::RepoFile>>,
) -> AppResult<String> {
    let dir = models_dir(app).await;
    std::fs::create_dir_all(&dir).map_err(|e| {
        AppError::new(
            "models_dir",
            "The models folder could not be created.",
            "Choose another folder in Models → Installed.",
            e.to_string(),
        )
    })?;
    // 0.1.0: a file there that an installed picture or video model (0.3.0: or voice model)
    // uses at another revision is never replaced: this file then goes to a place of its own.
    let state = app.state::<AppState>();
    let mut used = gen_files_used(
        &state.store.list_gen_models().await?,
        &state.store.list_gen_loras().await?,
        None,
    );
    // 0.3.0: nor one a voice model uses.
    used.extend(crate::voice::models::voice_files_used(&state.store, &dir).await?);
    // 0.4.0: nor one the speech model uses.
    used.extend(crate::dictate::models::dictate_files_used(&state.store).await?);
    let mut files = Vec::new();
    for f in model_files.iter().chain(projector) {
        let dest = download_destination(&dir, repo, &f.path, commit, f.sha256.as_deref(), &used)
            .map_err(hf_error)?;
        files.push((file_spec(repo, commit, f), dest));
    }
    let meta = GroupMeta {
        repo: repo.into(),
        commit: commit.into(),
        label: label.into(),
        model_files: model_files.iter().map(|f| f.path.clone()).collect(),
        projector: projector.map(|p| p.path.clone()),
        catalog_id,
        parameters: facts.as_ref().and_then(|(_, p)| *p),
        hub: facts.map(|(h, _)| h),
        image_file_for: None,
        speedup_file_for: None,
        image_files,
        speedup_files,
        generator: None,
        file_only: false,
        lora: None,
        voice: None,
        upscaler: None,
    };
    let manager = app.state::<Arc<DownloadManager>>().inner().clone();
    manager.start(app, meta, files).await
}

#[tauri::command]
pub async fn download_start(
    app: AppHandle,
    repo_id: String,
    commit: String,
    label: String,
    with_projector: bool,
) -> AppResult<String> {
    let client = hf_client(&app).await?;
    // Re-read the listing at the pinned commit so sizes and hashes come from the Hub.
    let detail = client
        .repo(&repo_id, Some(&commit))
        .await
        .map_err(hf_error)?;
    let classified = models::classify(&detail.files);
    let variant = classified
        .variants
        .iter()
        .find(|v| v.label == label)
        .ok_or_else(|| AppError::not_found("model file"))?;
    // The click judges the file: its own header is the exact witness, where the page judged by
    // the smallest file's and the listing's. A header that cannot be read (offline, rate
    // limited) says nothing, and the load will still check it. A kind the pinned list lacks
    // is judged as the load judges it (Task RW3).
    let live = LiveHub::new(Some(client.clone()));
    let newer = newer_kinds_now(&app.state::<AppState>()).await;
    if let Ok(head) = live
        .head(&detail.id, &detail.commit, &variant.first_file().path)
        .await
        && let Some(refusal) = download_refusal(&head, newer)
    {
        return Err(refusal);
    }
    // The repository's image file that goes with the chosen model (0.0.7: a repository
    // may hold several models' image files), as Installed offers it.
    let projector = if with_projector {
        variant
            .files
            .first()
            .and_then(|f| image_file::best_for(&classified.projectors, &f.path))
    } else {
        None
    };
    // 0.0.6: what the uploader lists, saved with the model for comparing it offline.
    let facts = (
        compare::hub_facts(
            &detail,
            client
                .page_url(&detail.id)
                .unwrap_or_else(|| format!("{}/{}", models::hf::OFFICIAL_ENDPOINT, detail.id)),
        ),
        detail.gguf.as_ref().and_then(|g| g.parameters),
    );
    // 0.0.7 (P2 review M2): the repository's image files, saved with the model so Installed
    // can offer one later without asking Hugging Face.
    let image_files = Some(classified.projectors.clone());
    // 0.6.0 (D1.4b): save the repository's mtp- speed-up files for offline offering (never
    // downloaded automatically, OD-35).
    let speedup_files = (!classified.speedups.is_empty()).then_some(classified.speedups.clone());
    start_group(
        &app,
        &detail.id,
        &detail.commit,
        &label,
        &variant.files,
        projector.as_ref(),
        None,
        Some(facts),
        image_files,
        speedup_files,
    )
    .await
}

#[tauri::command]
pub async fn download_catalog_entry(app: AppHandle, entry_id: String) -> AppResult<String> {
    let catalog = current_catalog(&app).await;
    let entry = catalog
        .models
        .get(&entry_id)
        .ok_or_else(|| AppError::not_found("catalog entry"))?;
    // 0.0.6: the uploader's facts, saved with the model for comparing it offline: from
    // this session's cache, else one listing request at the pinned commit. The download
    // goes ahead without them when that fails; the catalog id is saved either way.
    let live = LiveHub::new(hf_client(&app).await.ok());
    let facts = compare::catalog_download_facts(&live, entry).await;
    // 0.0.7 (P2 review M2): the catalog names the image file that goes with the model.
    let image_files = Some(entry.mmproj.iter().cloned().collect());
    // 0.6.0 (D1.4b): save the catalog entry's offered speed-up file without downloading it.
    let speedup_files = entry.speedup.clone().map(|s| vec![s]);
    start_group(
        &app,
        &entry.repo,
        &entry.revision,
        &entry.quant,
        &entry.files,
        entry.mmproj.as_ref(),
        Some(entry_id),
        facts,
        image_files,
        speedup_files,
    )
    .await
}

#[tauri::command]
pub async fn download_pause(app: AppHandle, group_id: String) -> AppResult<()> {
    app.state::<Arc<DownloadManager>>().pause(&group_id);
    Ok(())
}

#[tauri::command]
pub async fn download_resume(app: AppHandle, group_id: String) -> AppResult<()> {
    let m = app.state::<Arc<DownloadManager>>().inner().clone();
    m.resume(&app, &group_id).await
}

#[tauri::command]
pub async fn download_cancel(app: AppHandle, group_id: String) -> AppResult<()> {
    let m = app.state::<Arc<DownloadManager>>().inner().clone();
    m.cancel(&app, &group_id).await
}

#[tauri::command]
pub async fn list_downloads(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<DownloadGroupDto>> {
    app.state::<Arc<DownloadManager>>().list(&state).await
}

// ---- Installed models ---------------------------------------------------------

/// The app's JSON stored in `models.gguf_summary`.
#[derive(Debug, Clone, Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(super) struct StoredSummary {
    #[serde(default)]
    architecture: Option<String>,
    #[serde(default)]
    quantization: Option<String>,
    #[serde(default)]
    size_label: Option<String>,
    #[serde(default)]
    context_length: Option<u64>,
    #[serde(default)]
    template_tools: bool,
    #[serde(default)]
    template_thinking: bool,
    #[serde(default)]
    is_moe: bool,
    #[serde(default)]
    projector: Option<String>,
    // ---- 0.0.6 item 4: for comparing installed models offline. Absent in rows saved
    // before; each is left out of the JSON when unknown.
    /// For a mixture of experts: how many experts it has and uses for each token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expert_count: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expert_used_count: Option<u64>,
    /// The parameter count Hugging Face gave when it was downloaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parameters: Option<u64>,
    /// The catalog entry it was downloaded from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) catalog_id: Option<String>,
    /// The file's path in its Hugging Face repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repo_file: Option<String>,
    /// What the uploader listed when it was downloaded (already made safe to show).
    #[serde(
        default,
        deserialize_with = "lenient_hub",
        skip_serializing_if = "Option::is_none"
    )]
    hub: Option<crate::dto::HubFacts>,
    /// 0.0.7 (P2): image files that could not be read with this model (path, size and
    /// modification time), left out of its loads until they change or another one is
    /// downloaded (`image_file`). Absent in rows saved before, and when there are none; a
    /// list this version cannot read is dropped on its own, like `hub`.
    #[serde(
        default,
        deserialize_with = "lenient_stamps",
        skip_serializing_if = "Vec::is_empty"
    )]
    unreadable_projectors: Vec<image_file::FileStamp>,
    /// 0.0.7 (P6b review m4): the image file the app downloaded for this model itself (with
    /// it, or by "Download the image file"), the only one Delete may remove. Absent for one
    /// found next to the model, in rows saved before, and for imports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    downloaded_projector: Option<String>,
    /// The other image files the app downloaded for this model: an earlier one (another was
    /// downloaded after it), or one taken over from a model that was deleted while this one
    /// used it. Delete removes them too. Absent when there are none, and in rows saved before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    other_downloaded_projectors: Vec<String>,
    /// 0.0.7 (P2 review m4): the model's embedding length from its header, which an image
    /// file next to it must match to be its own (`image_file::candidates`). Absent in rows
    /// saved before; filled in when a load asks which image file to use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    embedding_length: Option<u64>,
    /// 0.0.7 (P2 review M2): the image files of its Hugging Face repository as the app last
    /// saw them (when it was downloaded, or when Installed looked), best first: what
    /// "Download the image file" offers without asking Hugging Face. Absent when the app
    /// never saw them (downloaded before 0.0.7, an import); empty when there were none.
    #[serde(
        default,
        deserialize_with = "lenient_files",
        skip_serializing_if = "Option::is_none"
    )]
    repo_image_files: Option<Vec<models::RepoFile>>,
    /// 0.0.7 (P2 review M1): the SHA-256 its repository published for the image file in
    /// `projector`, when the app downloaded that one, so Installed can tell whether
    /// downloading it again could help when it cannot be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    projector_sha256: Option<String>,
    /// 0.6.0 (D1.4b): the repository's `mtp-*.gguf` speed-up files saved at download time,
    /// offered offline when a person switches Faster replies on.
    #[serde(
        default,
        deserialize_with = "lenient_vec_files",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(super) speedup: Vec<models::RepoFile>,
    /// 0.6.0 (D1.4c): speed-up files that could not be read with this model, skipped on
    /// later loads until they change or the user forgets the stamp.
    #[serde(
        default,
        deserialize_with = "lenient_stamps",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(super) unreadable_speedups: Vec<image_file::FileStamp>,
    /// 0.6.0 (D1.4b): the speed-up file the app downloaded for this model itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) downloaded_speedup: Option<String>,
    /// 0.6.0 (D1.4b): the SHA-256 published for the downloaded speed-up file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) speedup_sha256: Option<String>,
}

impl StoredSummary {
    /// Every image file the app downloaded for this model, the newest first.
    fn downloaded_images(&self) -> impl Iterator<Item = &String> {
        self.downloaded_projector
            .iter()
            .chain(&self.other_downloaded_projectors)
    }

    /// Records that the app downloaded `image` for this model, and keeps the ones before it.
    fn add_downloaded_image(&mut self, image: String) {
        self.other_downloaded_projectors.retain(|i| *i != image);
        if let Some(before) = self.downloaded_projector.replace(image.clone())
            && before != image
        {
            self.other_downloaded_projectors.insert(0, before);
        }
    }
}

/// Reads the saved image files of a repository leniently (see [`lenient_hub`]).
fn lenient_files<'de, D>(d: D) -> Result<Option<Vec<models::RepoFile>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = <Option<serde_json::Value> as serde::Deserialize>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
}

/// Reads a saved list of `RepoFile` entries leniently, falling back to an empty list.
fn lenient_vec_files<'de, D>(d: D) -> Result<Vec<models::RepoFile>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = <Option<serde_json::Value> as serde::Deserialize>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

/// Reads the image files remembered as unreadable leniently (see [`lenient_hub`]).
fn lenient_stamps<'de, D>(d: D) -> Result<Vec<image_file::FileStamp>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = <Option<serde_json::Value> as serde::Deserialize>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default())
}

/// Reads saved uploader facts leniently: facts this version cannot read (a field missing
/// or of another type, written by a later version or edited by hand) are dropped on their
/// own, instead of making the whole saved value unreadable (the model's summary in
/// `gguf_summary`, a download group's [`GroupMeta`]).
pub(crate) fn lenient_hub<'de, D>(d: D) -> Result<Option<crate::dto::HubFacts>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = <Option<serde_json::Value> as serde::Deserialize>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
}

/// What a download knows about a model besides its file (0.0.6 item 4), saved with it.
#[derive(Debug, Clone, Default)]
pub struct SavedFacts {
    pub catalog_id: Option<String>,
    pub repo_file: Option<String>,
    pub hub: Option<crate::dto::HubFacts>,
    pub parameters: Option<u64>,
    /// 0.0.7 (P2 review M2): the repository's image files when it was downloaded.
    pub image_files: Option<Vec<models::RepoFile>>,
    /// 0.0.7 (P2 review M1): the SHA-256 published for the image file downloaded with it.
    pub projector_sha256: Option<String>,
    /// 0.6.0 (D1.4b): the repository's `mtp-*.gguf` speed-up files when it was downloaded.
    pub speedup_files: Option<Vec<models::RepoFile>>,
}

impl SavedFacts {
    fn is_empty(&self) -> bool {
        self.catalog_id.is_none()
            && self.repo_file.is_none()
            && self.hub.is_none()
            && self.parameters.is_none()
            && self.image_files.is_none()
            && self.projector_sha256.is_none()
            && self.speedup_files.is_none()
    }
}

/// Adds a model file to the installed list, reading its header for the badges.
#[allow(clippy::too_many_arguments)]
pub async fn register_installed(
    state: &AppState,
    path: &Path,
    repo: Option<String>,
    size: u64,
    sha256: Option<String>,
    projector: Option<String>,
    source: ModelSource,
    saved: SavedFacts,
) -> AppResult<store::ModelId> {
    register_installed_in(
        &state.store,
        path,
        repo,
        size,
        sha256,
        projector,
        source,
        saved,
    )
    .await
}

/// A file the import cannot read as a GGUF model, and why (`detail`).
fn not_gguf(detail: impl std::fmt::Display) -> AppError {
    AppError::new(
        "not_gguf",
        "This file is not a GGUF model the app can read.",
        "Pick a .gguf file.",
        detail.to_string(),
    )
}

/// [`register_installed`] on a store. Registering a file again without saved facts (an
/// import of a downloaded file) keeps the facts saved before, as long as the file still
/// has the same size: it stays the download it was, with its repository and SHA-256.
#[allow(clippy::too_many_arguments)]
async fn register_installed_in(
    store: &store::Store,
    path: &Path,
    repo: Option<String>,
    size: u64,
    sha256: Option<String>,
    projector: Option<String>,
    source: ModelSource,
    saved: SavedFacts,
) -> AppResult<store::ModelId> {
    let header = models::read_file(path).map_err(not_gguf)?;
    let s = ModelSummary::from_header(&header);
    if s.is_projector {
        return Err(AppError::bad_request(
            "This is the image file of a model, not a model. Import the model file next to it instead.",
        ));
    }
    let path_text = path.display().to_string();
    // Registered again without saved facts (an import of a downloaded file) and the same
    // size: what was saved with it stays, and so do the image files that could not be read
    // with it (0.0.7). A download (which brings its own facts and image file) starts anew.
    let old = store.model_by_path(&path_text).await?;
    let same_file = old
        .as_ref()
        .filter(|old| saved.is_empty() && old.size_bytes == size);
    let (repo, sha256, source) = match same_file {
        Some(old) if source == ModelSource::Import => (
            repo.or_else(|| old.repo.clone()),
            sha256.or_else(|| old.sha256.clone()),
            old.source,
        ),
        _ => (repo, sha256, source),
    };
    let was: StoredSummary = old
        .as_ref()
        .and_then(|old| serde_json::from_value(old.gguf_summary.clone()).ok())
        .unwrap_or_default();
    // The image files the app downloaded for this model stay its own while they are there,
    // however it is registered again, so Delete still removes them.
    let mut downloaded_images = was
        .downloaded_images()
        .filter(|image| Path::new(image).is_file())
        .cloned();
    let (downloaded_projector, other_downloaded_projectors) =
        (downloaded_images.next(), downloaded_images.collect());
    // And so does the speed-up file it downloaded, unless another file was put in the model's
    // place and imported: a load would use it with a model it is not for.
    let downloaded_speedup = was.downloaded_speedup.clone().filter(|file| {
        same_file.is_some() || (source == ModelSource::Download && Path::new(file).is_file())
    });
    let speedup_sha256 = downloaded_speedup
        .as_ref()
        .and_then(|_| was.speedup_sha256.clone());
    let before = same_file.is_some().then_some(was);
    let unreadable = before
        .as_ref()
        .map(|b| b.unreadable_projectors.clone())
        .unwrap_or_default();
    let unreadable_speedups = before
        .as_ref()
        .map(|b| b.unreadable_speedups.clone())
        .unwrap_or_default();
    let before_projector = before.as_ref().and_then(|b| b.projector.clone());
    let saved = match before {
        Some(before) => SavedFacts {
            catalog_id: before.catalog_id,
            repo_file: before.repo_file,
            hub: before.hub,
            parameters: before.parameters,
            image_files: before.repo_image_files,
            projector_sha256: before.projector_sha256,
            speedup_files: (!before.speedup.is_empty()).then_some(before.speedup),
        },
        None => saved,
    };
    let embedding_length = (s.embedding_length > 0).then_some(s.embedding_length);
    // An image file next to the model that is its own, the best precision first (0.0.7: one
    // that could not be read with it is skipped).
    let found = projector.is_none();
    let projector = projector.or_else(|| {
        image_file::choose(
            None,
            &image_file::candidates(path, embedding_length),
            &unreadable,
            image_file::FileStamp::of,
        )
        .path
    });
    // What the repository published goes with the image file it was for only.
    let projector_sha256 = if found && projector != before_projector {
        None
    } else {
        saved.projector_sha256
    };
    let stored = StoredSummary {
        is_moe: s.is_moe(),
        architecture: Some(s.architecture),
        quantization: s.quantization,
        size_label: s.size_label,
        context_length: s.context_length,
        template_tools: s.template_tools,
        template_thinking: s.template_thinking,
        projector,
        expert_count: s.expert_count,
        expert_used_count: s.expert_used_count,
        parameters: saved.parameters,
        catalog_id: saved.catalog_id,
        repo_file: saved.repo_file,
        hub: saved.hub,
        unreadable_projectors: unreadable,
        // A download that brings an image file adds it (`note_downloaded_image`).
        downloaded_projector,
        other_downloaded_projectors,
        embedding_length,
        repo_image_files: saved.image_files,
        projector_sha256,
        speedup: saved.speedup_files.unwrap_or_default(),
        unreadable_speedups,
        downloaded_speedup,
        speedup_sha256,
    };
    let id = store
        .upsert_model(ModelInput {
            path: path_text,
            repo,
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            size_bytes: size,
            sha256,
            gguf_summary: serde_json::to_value(&stored).unwrap_or_default(),
            source,
        })
        .await?;
    Ok(id)
}

/// The image file (projector) a load of an installed model uses, under any spelling of
/// its path (a link, a mapped drive: 0.0.6 item 8, `model_options::installed_row`). 0.0.7:
/// the one recorded on its row while it is there and could be read, else one next to the
/// model file, so a file put there later is used ([`image_file::choose`]). A model that is
/// not on the Installed list has none.
pub async fn projector_for(state: &AppState, model_path: &str) -> Option<String> {
    image_file::choice_for(&state.store, model_path).await.path
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledModelDto {
    pub id: i64,
    pub path: String,
    pub repo: Option<String>,
    pub file_name: String,
    pub size_bytes: u64,
    pub source: String,
    /// The image file the next load uses (0.0.7: as a load chooses it, `image_file`): the
    /// one recorded while it is there and could be read, else one next to the model file.
    pub projector_path: Option<String>,
    pub summary: Option<serde_json::Value>,
    pub architecture_supported: Option<bool>,
    /// 0.3.0 (F7): set with `architecture_supported == Some(false)` when no newer version
    /// would change it (a speech or picture model, a file in an early layout): the row says
    /// what the model's page says, not that a newer version may open it.
    pub cant_open_why: Option<models::arch::Why>,
    /// The path the model loaded or loading now was loaded with, when it is this row's
    /// file under any spelling (a link, a mapped drive), so Delete asks before unloading it
    /// (0.0.6 item 8). Sent only then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loaded_as: Option<String>,
    /// 0.0.7 (P2): its image file could not be read, and no other usable one is there, so
    /// it loads without image input (Installed says so and offers another one).
    pub image_file_unreadable: bool,
    /// 0.0.7 (P2 review M2): what its repository offers as its image file, from what was
    /// saved when it was downloaded; `None` when not known (no repository, or downloaded
    /// before 0.0.7: Installed offers to look). No request is made for it.
    pub image_file_offer: Option<image_file::Offer>,
    /// 0.0.7 (P6b review): for a download, what Delete with files removes from disk: the
    /// bytes of its files and of the image file the app downloaded for it, inside the models
    /// folder ([`removal_plan_with`]), and how many of its files stay because they are
    /// outside it. Zero for an imported model (Delete only takes it off the list).
    pub delete_bytes: u64,
    pub kept_outside: usize,
    /// 0.0.7 (P6b round 2): the one file Delete leaves outside the models folder is the image
    /// file, and how many files it leaves because another installed model uses them.
    pub only_image_outside: bool,
    pub kept_in_use: usize,
    /// 0.6.0 (D1.4b): usable speed-up file (`mtp-*.gguf`) on disk beside this model, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speedup_path: Option<String>,
    /// 0.6.0 (D1.4b): offered `mtp-*.gguf` speed-up file from saved listing or catalog.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speedup_offer: Option<speedup_file::SpeedupOffer>,
    /// 0.6.0 (D1.4c): true when the model's speed-up file on disk is remembered as unreadable.
    pub speedup_unreadable: bool,
    /// 0.6.0 (D5.2a): measured reply and prompt speeds per engine on this computer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub measured_speed: Option<crate::model_speed::MeasuredSpeedDto>,
}

#[tauri::command]
pub async fn list_installed_models(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Vec<InstalledModelDto>> {
    let status = state.runtime.status();
    let loaded = matches!(
        status.state,
        crate::dto::RuntimeStateDto::Ready | crate::dto::RuntimeStateDto::Starting
    )
    .then_some(status.model_path)
    .flatten();
    let all = state.store.list_models().await?;
    let models_dir = models_dir(&app).await;
    let in_use = InUse::of(&all);
    let gen_files = app_model_files(&state.store, &models_dir).await?;
    let catalog = current_catalog(&app).await;
    let defaults = crate::load_settings::read_defaults(&state.store)
        .await
        .settings;
    let probed = state.runtime.probed_backends();
    // 0.3.0 (F7): what each file's own first bytes say about its kind and layout, read once
    // in a session and off this thread; the list never waits for a slow disk.
    let kinds = file_check::local_kinds(
        all.iter().map(|m| m.path.clone()).collect(),
        file_check::LIST_WAIT,
    )
    .await;
    // A kind the pinned list lacks: judged as the load judges it (Task RW2).
    let newer = newer_kinds_now(&state).await;
    let mut out = Vec::new();
    for m in all {
        let mut stored: StoredSummary =
            serde_json::from_value(m.gguf_summary.clone()).unwrap_or_default();
        let file = kinds.get(&m.path);
        let (architecture_supported, cant_open_why) =
            installed_verdict(stored.architecture.as_deref(), file, newer);
        // A row saved without its kind names the one its file gives, for the row's words.
        if stored.architecture.is_none() {
            stored.architecture = file.map(|kind| kind.name.clone());
        }
        let preview = match m.source {
            ModelSource::Download => delete_preview(&m, &models_dir, |f| {
                in_use.by_other_than(m.id, f) || used_elsewhere(&[], &gen_files, f)
            }),
            ModelSource::Import => DeletePreview::default(),
        };
        let image = image_file::choice_of_row(&m.path, &stored);
        let cat_speedup =
            speedup_file::catalog_entry_for(&catalog, &m, &stored).and_then(|e| e.speedup.as_ref());
        let speedup = speedup_file::choice_of_row(&m.path, &m.file_name, &stored, cat_speedup);
        let (speed_name, speed_size) = speed_key(&m);
        let measured_speed = crate::model_speed::read_for_model(
            &state.store,
            &speed_name,
            speed_size,
            &defaults,
            probed.as_deref(),
            speedup.path.is_some(),
        )
        .await;
        out.push(InstalledModelDto {
            id: m.id.0,
            path: m.path.clone(),
            repo: m.repo.clone(),
            file_name: m.file_name.clone(),
            size_bytes: m.size_bytes,
            source: match m.source {
                ModelSource::Download => "download".into(),
                ModelSource::Import => "import".into(),
            },
            projector_path: image.path,
            architecture_supported,
            cant_open_why,
            summary: stored
                .architecture
                .is_some()
                .then(|| serde_json::to_value(&stored).unwrap_or_default()),
            loaded_as: loaded
                .clone()
                .filter(|l| crate::model_options::same_file(l, &m.path)),
            image_file_unreadable: image.left_out,
            image_file_offer: image_file::saved_offer(m.repo.as_deref(), &m.path, &stored),
            delete_bytes: preview.bytes,
            kept_outside: preview.outside,
            only_image_outside: preview.only_image_outside,
            kept_in_use: preview.in_use,
            speedup_path: speedup.path,
            speedup_offer: speedup.offer,
            speedup_unreadable: speedup.unreadable,
            measured_speed,
        });
    }
    Ok(out)
}

/// The file name and size the measured speeds and own settings of `m` are saved under
/// ([`crate::load_settings::file_identity`]): those of the file that is loaded, which for a split
/// model is its first part, never the total its row keeps. The row's own when it is not there.
fn speed_key(m: &store::ModelRecord) -> (String, u64) {
    crate::load_settings::file_identity(Path::new(&m.path))
        .unwrap_or_else(|| (m.file_name.clone(), m.size_bytes))
}

/// Whether a development runtime directory is in use (`APP_DEV_LLAMA_DIR`): its engine may know
/// more kinds than the list of the pinned build does.
pub(crate) fn dev_engine() -> bool {
    std::env::var_os(runtime::llama::backend::DEV_OVERRIDE_ENV).is_some_and(|v| !v.is_empty())
}

/// Whether a kind the pinned build's list lacks may open, for the lists that have no load plan
/// (the chat's model list, Models → Installed): [`file_check::newer_kinds_may_open`] for the
/// backend a load with the saved defaults starts on (`load_settings::start_backend`), from the
/// backend probes made so far (`probed`), so a list never waits for a probe (Task RW2).
pub(crate) async fn newer_kinds_for_lists(
    store: &store::Store,
    probed: Option<&[(runtime::Backend, runtime::ProbeResult)]>,
) -> bool {
    let defaults = crate::load_settings::read_defaults(store).await.settings;
    file_check::newer_kinds_may_open(
        dev_engine(),
        crate::load_settings::start_backend(&defaults, probed),
    )
}

/// [`newer_kinds_for_lists`] with the app's saved defaults and the backend probes made so far:
/// the value every judge of a kind the pinned list lacks uses, from the chat's model list and
/// Installed to a repository's page, its Download click and Compare (Task RW3).
async fn newer_kinds_now(state: &AppState) -> bool {
    newer_kinds_for_lists(&state.store, state.runtime.probed_backends().as_deref()).await
}

/// Why a file must not be downloaded as a chat model, from its own header (the exact witness):
/// nothing is downloaded for what the chat cannot open. `None`: it may be. The words are the
/// page's (`CANT_OPEN` in `words.ts`), each with "Nothing was downloaded". Where a kind the
/// list lacks may open (`newer_kinds`: [`newer_kinds_for_lists`], the engine a load starts on,
/// ROCm or a development engine, may know it), it is let through.
///
/// The judge is `file_check`'s, the one an Installed row and the chat's model list ask too, so
/// what they say of a file is what this click does. A header that names no kind is refused
/// here: it was read at length, and nothing in it says what the file is.
pub(crate) fn download_refusal(s: &ModelSummary, newer_kinds: bool) -> Option<AppError> {
    use file_check::FileCheck;
    let Some(kind) = file_check::Kind::of_summary(s) else {
        return Some(AppError::new(
            "cant_open",
            "This file does not say what kind of model it is, so this version can't open it.",
            "Pick another file. Nothing was downloaded.",
            String::new(),
        ));
    };
    match kind.check(newer_kinds)? {
        FileCheck::Opens => None,
        FileCheck::Speech => Some(crate::studio::errors::speech_model()),
        FileCheck::Voice => Some(crate::studio::errors::voice_model()),
        FileCheck::Picture => Some(crate::studio::errors::picture_model()),
        FileCheck::Layout => {
            let mut e = early_layout_refusal();
            e.next_step.push_str(" Nothing was downloaded.");
            Some(e)
        }
        FileCheck::UnknownKind => Some(AppError::new(
            "cant_open",
            "This version can't open this model yet.",
            "Check for updates, or pick another model. Nothing was downloaded.",
            kind.name,
        )),
    }
}

/// A file in an early layout (an early Inkling 2 upload): an update does not change it.
pub(crate) fn early_layout_refusal() -> AppError {
    AppError::new(
        "cant_open",
        "This file is in an early layout this version can't read.",
        "Its maker uploaded it before the format was final, so an update won't change that. Look for a newer upload of the same model.",
        String::new(),
    )
}

/// 0.1.0 Studio: why a file cannot join the chat list as a model: it is a picture or video
/// model, by its architecture (when it names one) or its own tensor table (most such files
/// name none), or a speech or sound model, by its architecture (the runner opens some of
/// those, and the chat then fails on its first message); 0.3.0: one Voice runs says so.
pub(crate) fn diffusion_import_refusal(
    arch: Option<&str>,
    shapes: &[models::TensorShape],
) -> Option<AppError> {
    match arch.and_then(models::arch::speech_why) {
        Some(models::arch::Why::Voice) => return Some(crate::studio::errors::voice_model()),
        Some(_) => return Some(crate::studio::errors::speech_model()),
        None => {}
    }
    (arch.is_some_and(models::arch::is_diffusion)
        || models::gen_search::looks_like_diffusion(shapes))
    .then(crate::studio::errors::picture_model)
}

/// [`diffusion_import_refusal`] for the file at `path`. A file that names no architecture
/// and whose tensor table does not read is refused as not a model the app can read: nothing
/// says it is a chat model, and a picture model's table can hold what the reader refuses
/// (a tensor of five dimensions).
fn refuse_picture_model(path: &Path) -> AppResult<()> {
    let header = models::read_file(path).ok();
    if header.as_ref().is_some_and(models::summary::early_layout) {
        return Err(early_layout_refusal());
    }
    let arch = header.and_then(|h| h.architecture().map(str::to_string));
    let shapes = match models::read_tensor_shapes(path) {
        Ok(shapes) => shapes,
        Err(e) if arch.is_none() => return Err(not_gguf(e)),
        Err(_) => Vec::new(),
    };
    match diffusion_import_refusal(arch.as_deref(), &shapes) {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// The model file an import of `picked` adds, and the size of the whole model: for any part of
/// a split model its first part, which is the one that loads and names the model, and the size
/// of all its parts. A split model with parts missing is refused: it could never load.
fn import_target(picked: &Path) -> AppResult<(PathBuf, u64)> {
    let size_of = |file: &Path| {
        std::fs::metadata(file).map(|m| m.len()).map_err(|e| {
            AppError::new(
                "model_missing",
                "The file could not be read.",
                "Pick it again.",
                e.to_string(),
            )
        })
    };
    let own = size_of(picked)?;
    let parts = shard_siblings(picked);
    if parts.len() < 2 || !parts.iter().any(|p| p == picked) {
        return Ok((picked.to_path_buf(), own));
    }
    let missing = parts.iter().filter(|p| !p.is_file()).count();
    if missing > 0 {
        return Err(AppError::new(
            "model_missing",
            format!(
                "This model is split into {} files, and {missing} of them {} not in this folder.",
                parts.len(),
                if missing == 1 { "is" } else { "are" }
            ),
            "Put all its files in one folder, then pick the first one.",
            picked.display().to_string(),
        ));
    }
    let mut size = 0;
    for part in &parts {
        size += size_of(part)?;
    }
    Ok((parts[0].clone(), size))
}

#[tauri::command]
pub async fn import_model(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> AppResult<InstalledModelDto> {
    let p = PathBuf::from(&path);
    if p.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
        != Some("gguf")
    {
        return Err(AppError::bad_request("Pick a .gguf model file."));
    }
    let (p, size) = import_target(&p)?;
    let path = p.display().to_string();
    refuse_picture_model(&p)?;
    register_installed(
        &state,
        &p,
        None,
        size,
        None,
        None,
        ModelSource::Import,
        SavedFacts::default(),
    )
    .await?;
    crate::settings::remember_local_model(&state, &path).await;
    list_installed_models(app, state)
        .await?
        .into_iter()
        .find(|m| m.path == path)
        .ok_or_else(|| AppError::internal("the imported model was not saved"))
}

/// Takes a model off the Installed list; for a download with `delete_files`, its files go
/// too ([`removal_plan_with`]). Returns a note for the user when files were left in place.
///
/// 0.0.7 (P6): what goes from disk is worked out before anything is unloaded, and a model
/// whose file is gone, or outside the models folder (a folder used before "Change folder"),
/// still leaves the list: before, it stayed there for good.
#[tauri::command]
pub async fn delete_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    delete_files: bool,
) -> AppResult<Option<String>> {
    let Some(rec) = state.store.get_model(store::ModelId(id)).await? else {
        return Err(AppError::not_found("model"));
    };
    // P6b review m1: an image file still downloading for it is cancelled first, and that
    // download has stopped before anything goes, so its file is not left behind.
    let downloads = app.state::<Arc<DownloadManager>>().inner().clone();
    let cancel = async {
        downloads
            .cancel_image_files_for(&app, &rec.path)
            .await
            .map_err(|e| {
                if e.code == "download_stopping" {
                    AppError::new(
                        "download_stopping",
                        "This model's image file download is still stopping.",
                        "Wait a moment, then delete it again.",
                        String::new(),
                    )
                } else {
                    e
                }
            })
    };
    let runtime = &state.runtime;
    let note = delete_installed(
        &state.store,
        rec.id,
        delete_files,
        &models_dir(&app).await,
        cancel,
        // The same file loaded under another spelling (a link, a mapped drive) is unloaded
        // too, so its files are never deleted while llama-server has them open (0.0.6 item 8).
        |now: &store::ModelRecord| {
            runtime
                .status()
                .model_path
                .is_some_and(|p| crate::model_options::same_file(&p, &now.path))
                .then(|| runtime.unload())
        },
    )
    .await?;
    state.runtime.forget_unloaded(&rec.path);
    Ok(note)
}

/// What [`delete_model`] does with the model `id` (0.0.7, P6b round 2): cancels an image file
/// still downloading for it and waits for that download to stop (`cancel_downloads`), then
/// takes the row as it is now and removes it ([`remove_installed`]), unloading the model
/// first when `unload` gives a way to.
async fn delete_installed<F: std::future::Future<Output = ()>>(
    store: &store::Store,
    id: store::ModelId,
    delete_files: bool,
    models_dir: &Path,
    cancel_downloads: impl std::future::Future<Output = AppResult<()>>,
    unload: impl FnOnce(&store::ModelRecord) -> Option<F>,
) -> AppResult<Option<String>> {
    cancel_downloads.await?;
    // Read after the wait: the image file's download may have recorded its file on the row
    // meanwhile (P6b round 2), and then that file goes too.
    let Some(rec) = store.get_model(id).await? else {
        return Ok(None);
    };
    remove_installed(store, &rec, delete_files, models_dir, unload(&rec)).await
}

/// What [`delete_model`] does with the row `rec` (0.0.7, P6): works out what goes from disk
/// ([`removal_plan_with`], for a download with `delete_files`: never a file another chat model
/// or an installed picture or video model uses, [`used_elsewhere`]), then unloads the model
/// (`unload`, when it is the one loaded), deletes those files and forgets the row. It never
/// refuses: the note names a file that could not be deleted. An image file the app downloaded
/// for it that stays because another downloaded model uses it is that model's from now on, so
/// the last of them takes it along.
async fn remove_installed(
    store: &store::Store,
    rec: &store::ModelRecord,
    delete_files: bool,
    models_dir: &Path,
    unload: Option<impl std::future::Future<Output = ()>>,
) -> AppResult<Option<String>> {
    let mut others: Vec<store::ModelRecord> = Vec::new();
    let removal = if delete_files && rec.source == ModelSource::Download {
        others = store
            .list_models()
            .await?
            .into_iter()
            .filter(|m| m.id != rec.id)
            .collect();
        let gen_files = app_model_files(store, models_dir).await?;
        removal_plan_with(rec, models_dir, |f| used_elsewhere(&others, &gen_files, f))
    } else {
        Removal::default()
    };
    if let Some(unload) = unload {
        unload.await;
    }
    let stayed = remove_files(&removal.delete, |f| std::fs::remove_file(f)).await;
    for image in removal
        .images
        .iter()
        .filter(|i| removal.in_use.contains(*i))
    {
        let heir = others.iter().find(|m| {
            m.source == ModelSource::Download && used_by_installed(std::slice::from_ref(m), image)
        });
        if let Some(heir) = heir {
            note_downloaded_image(store, &heir.path, image).await?;
        }
    }
    store.delete_model(rec.id).await?;
    crate::model_options::forget(store, &rec.path).await; // [0.0.6 item 8, WP8]
    Ok(delete_note(&removal, &stayed))
}

/// How often Delete tries a file: on Windows a virus scanner or the indexer may hold it open
/// for a moment.
const REMOVE_TRIES: u32 = if cfg!(windows) { 5 } else { 1 };

/// Deletes `files` with `remove` and returns the ones that are still there because it failed.
async fn remove_files(
    files: &[PathBuf],
    remove: impl Fn(&Path) -> std::io::Result<()>,
) -> Vec<PathBuf> {
    let mut stayed = Vec::new();
    for file in files {
        let mut tried = 0;
        loop {
            tried += 1;
            match remove(file) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) if tried < REMOVE_TRIES => {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
                Err(e) => {
                    tracing::warn!("a deleted model's file could not be removed: {e}");
                    stayed.push(file.clone());
                    break;
                }
            }
        }
    }
    stayed
}

/// What Delete removes from disk for a downloaded model (0.0.7, P6).
#[derive(Debug, Default, PartialEq, Eq)]
struct Removal {
    /// Files to delete.
    delete: Vec<PathBuf>,
    /// Files left in place because they are outside the models folder.
    outside: Vec<PathBuf>,
    /// The image files the plan looked at.
    images: Vec<PathBuf>,
    /// 0.0.7 (P6b round 2): files left in place because another installed model uses them.
    in_use: Vec<PathBuf>,
}

/// What Delete with files would do for a downloaded model, for its question (0.0.7, P6b).
#[derive(Debug, Default, PartialEq, Eq)]
struct DeletePreview {
    /// The bytes it removes from disk.
    bytes: u64,
    /// How many files it leaves because they are outside the models folder.
    outside: usize,
    /// The one file it leaves outside the models folder is the image file.
    only_image_outside: bool,
    /// How many files it leaves because another installed model uses them.
    in_use: usize,
}

/// What Delete with files would remove for the downloaded model `rec` ([`removal_plan_with`]),
/// for its question: the bytes, and how many files would stay because they are outside the
/// models folder. `in_use` tells a file another installed model uses ([`InUse`]).
fn delete_preview(
    rec: &store::ModelRecord,
    models_dir: &Path,
    in_use: impl Fn(&Path) -> bool,
) -> DeletePreview {
    let plan = removal_plan_with(rec, models_dir, in_use);
    let bytes = plan
        .delete
        .iter()
        .filter_map(|f| std::fs::metadata(f).ok())
        .map(|m| m.len())
        .sum();
    DeletePreview {
        bytes,
        outside: plan.outside.len(),
        only_image_outside: only_image_outside(&plan),
        in_use: plan.in_use.len(),
    }
}

/// Whether the one file Delete leaves outside the models folder is the image file.
fn only_image_outside(removal: &Removal) -> bool {
    removal.outside.len() == 1 && removal.images.contains(&removal.outside[0])
}

/// 0.0.7 (P6b review): the files the installed models use, as [`used_by_installed`] finds
/// them, looked up once for the whole list, so the list can say what Delete would remove
/// for each model without reading every other model's folder again.
struct InUse(std::collections::HashMap<String, Vec<store::ModelId>>);

impl InUse {
    fn of(models: &[store::ModelRecord]) -> Self {
        let mut map: std::collections::HashMap<String, Vec<store::ModelId>> =
            std::collections::HashMap::new();
        for m in models {
            for f in files_used(m) {
                if let Some(key) = file_key(&f) {
                    map.entry(key).or_default().push(m.id);
                }
            }
        }
        Self(map)
    }

    /// Whether a model other than `id` uses `file`.
    fn by_other_than(&self, id: store::ModelId, file: &Path) -> bool {
        file_key(file)
            .and_then(|key| self.0.get(&key))
            .is_some_and(|ids| ids.iter().any(|i| *i != id))
    }
}

/// How this system tells a file that is there: its real path, spelled as
/// [`crate::model_options::same_file`] compares them (case ignored on Windows and macOS).
fn file_key(file: &Path) -> Option<String> {
    crate::model_options::locate(&file.display().to_string())
        .map(|real| crate::model_options::PathRule::this_system().key(&real))
}

/// 0.0.7 (P6b review m4): records that the app downloaded `image` for the installed model at
/// `model_path` itself, so Delete may remove it with the model. Nothing happens for a model
/// that is not on the list.
pub(crate) async fn note_downloaded_image(
    store: &store::Store,
    model_path: &str,
    image: &Path,
) -> AppResult<()> {
    let Some(rec) = store.model_by_path(model_path).await? else {
        return Ok(());
    };
    let mut stored: StoredSummary =
        serde_json::from_value(rec.gguf_summary.clone()).unwrap_or_default();
    stored.add_downloaded_image(image.display().to_string());
    store
        .upsert_model(ModelInput {
            path: rec.path,
            repo: rec.repo,
            file_name: rec.file_name,
            size_bytes: rec.size_bytes,
            sha256: rec.sha256,
            gguf_summary: serde_json::to_value(&stored).unwrap_or_default(),
            source: rec.source,
        })
        .await?;
    Ok(())
}

/// [`removal_plan_with`] keeping the files the chat models in `others` use (two models of
/// one repository can share one image file).
#[cfg(test)]
fn removal_plan(
    rec: &store::ModelRecord,
    models_dir: &Path,
    others: &[store::ModelRecord],
) -> Removal {
    removal_plan_with(rec, models_dir, |f| used_by_installed(others, f))
}

/// The files Delete removes for the downloaded model `rec`: every shard of a split model
/// and the image file the app downloaded for it (P6b review m4: never one only found next
/// to it, `StoredSummary::downloaded_projector`). Only files inside the models folder are
/// deleted (the rest is left in place and said so), and none that something else uses
/// (`in_use`: another installed chat model, as two models of one repository can share one
/// image file, or a picture or video model, [`used_elsewhere`]). A file already gone is left
/// out, so the model just leaves the list.
fn removal_plan_with(
    rec: &store::ModelRecord,
    models_dir: &Path,
    in_use: impl Fn(&Path) -> bool,
) -> Removal {
    let stored: StoredSummary =
        serde_json::from_value(rec.gguf_summary.clone()).unwrap_or_default();
    let dir = dunce::canonicalize(models_dir).ok();
    let mut files = shard_siblings(Path::new(&rec.path));
    let mut out = Removal {
        images: stored.downloaded_images().map(PathBuf::from).collect(),
        ..Removal::default()
    };
    files.extend(out.images.iter().cloned());
    files.extend(stored.downloaded_speedup.map(PathBuf::from));
    for file in files {
        let Ok(real) = dunce::canonicalize(&file) else {
            continue;
        };
        if !real.is_file() || out.delete.contains(&file) {
            continue;
        }
        if in_use(&file) {
            if !out.in_use.contains(&file) {
                out.in_use.push(file);
            }
        } else if dir
            .as_ref()
            .is_some_and(|d| crate::downloads::inside_folder(&real, d))
        {
            out.delete.push(file);
        } else if !out.outside.contains(&file) {
            out.outside.push(file);
        }
    }
    out
}

/// What Delete says when files stayed on disk: the ones it could not delete (`stayed`), and the
/// ones it left where they are ([`kept_note`]).
fn delete_note(removal: &Removal, stayed: &[PathBuf]) -> Option<String> {
    let kept = kept_note(removal);
    if stayed.is_empty() {
        return kept;
    }
    let paths: Vec<String> = stayed.iter().map(|f| f.display().to_string()).collect();
    let (what, them) = if stayed.len() == 1 {
        ("this file", "it")
    } else {
        ("these files", "them")
    };
    let mut note = format!(
        "Removed from the list, but {what} could not be deleted: {}. Another app may be using {them}. Close it, then delete {them} yourself.",
        paths.join(", ")
    );
    if let Some(rest) = kept
        .as_deref()
        .and_then(|k| k.strip_prefix("Removed from the list."))
    {
        note.push_str(rest);
    }
    Some(note)
}

/// What Delete says when it left files in place because they are outside the models folder:
/// the model's file or files, or only its image file.
fn kept_note(removal: &Removal) -> Option<String> {
    let note = match removal.outside.len() {
        0 => return None,
        1 if only_image_outside(removal) => {
            "Removed from the list. Its image file is outside the models folder, so it was left where it is."
        }
        1 => {
            "Removed from the list. Its file is outside the models folder, so it was left where it is."
        }
        _ => {
            "Removed from the list. Its files are outside the models folder, so they were left where they are."
        }
    };
    Some(note.into())
}

/// What Delete with files may not remove from a chat model (0.1.0 Studio): a file another
/// installed chat model uses ([`used_by_installed`], `others`), or any part file of an
/// installed picture or video model (`gen_files`, as [`app_model_files`] gives them; FLUX.2
/// klein's text encoder is the same file as a common chat download), or (0.3.0) either file
/// of a voice model, which [`app_model_files`] lists too. Paths are compared as
/// [`crate::model_options::same_file`] does.
pub(crate) fn used_elsewhere(
    others: &[store::ModelRecord],
    gen_files: &BTreeSet<String>,
    file: &Path,
) -> bool {
    let spelled = file.display().to_string();
    used_by_installed(others, file)
        || gen_files
            .iter()
            .any(|g| crate::model_options::same_file(g, &spelled))
}

/// The files of the installed models that are not chat models (0.3.0): every part file of a
/// picture or video model (`Store::gen_model_files`) and both files of every voice model, each
/// where it is (`voice::models::voice_model_paths`): what every delete in the models folder
/// counts as in use beside the chat models' files ([`used_elsewhere`]'s `gen_files`).
pub(crate) async fn app_model_files(
    store: &store::Store,
    models_dir: &Path,
) -> AppResult<BTreeSet<String>> {
    let mut files = store.gen_model_files().await?;
    files.extend(crate::voice::models::voice_model_paths(store, models_dir).await?);
    // 0.4.0: and both files of the speech model.
    files.extend(crate::dictate::models::dictate_model_paths(store).await?);
    // 0.6.5 C1: and the library embedding and reranker models.
    files.extend(crate::library::models::library_model_paths(store).await?);
    Ok(files)
}

/// 0.1.0: a file an installed model uses, with the SHA-256 recorded for it (`None` when none
/// is recorded).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UsedFile {
    pub path: String,
    pub sha256: Option<String>,
}

/// 0.1.0: the files the installed chat models use ([`files_used`]): each model's file with
/// the SHA-256 recorded on its row, and its other shards and image files with none.
pub(crate) fn chat_files_used(models: &[store::ModelRecord]) -> Vec<UsedFile> {
    models
        .iter()
        .flat_map(|m| {
            files_used(m).into_iter().map(move |file| {
                let path = file.display().to_string();
                let sha256 = crate::model_options::same_file(&path, &m.path)
                    .then(|| m.sha256.clone())
                    .flatten();
                UsedFile { path, sha256 }
            })
        })
        .collect()
}

/// 0.1.0: the part files of the installed picture and video models, other than model
/// `except` (the one being downloaded again), each with the SHA-256 its part records; and
/// (0.2.0, Task S10) every LoRA's file with its SHA-256, so no download is renamed over one.
pub(crate) fn gen_files_used(
    models: &[store::GenModel],
    loras: &[store::GenLora],
    except: Option<&str>,
) -> Vec<UsedFile> {
    let parts = models
        .iter()
        .filter(|m| Some(m.id.as_str()) != except)
        .flat_map(|m| m.parts.as_array().cloned().unwrap_or_default())
        .filter_map(|part| {
            Some(UsedFile {
                path: part.get("file")?.as_str()?.to_owned(),
                sha256: part
                    .get("sha256")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned),
            })
        });
    let lora_files = loras.iter().map(|l| UsedFile {
        path: l.file.clone(),
        sha256: Some(l.sha256.clone()),
    });
    parts.chain(lora_files).collect()
}

/// 0.1.0: where a download of `repo`'s file `path` at revision `commit`, pinned to SHA-256
/// `pinned`, goes: `<models>/<owner>/<repo>/<path>` ([`models::download::destination`]),
/// unless a file is already there that an installed model in `used` uses with another
/// SHA-256 (or with none recorded, or the download pins none, so they cannot be told the
/// same): then `<models>/<owner>/<repo>/@<commit, 12 characters>/<path>`, a file of its own. A
/// download renames its file over its destination once it is checked, so it never replaces a
/// file another installed model uses; deletion and [`used_elsewhere`] treat that place as
/// another file.
pub(crate) fn download_destination(
    models_dir: &Path,
    repo: &str,
    path: &str,
    commit: &str,
    pinned: Option<&str>,
    used: &[UsedFile],
) -> Result<PathBuf, HfError> {
    let dest = models::download::destination(models_dir, repo, path)?;
    let spelled = dest.display().to_string();
    let another = used
        .iter()
        .filter(|u| crate::model_options::same_file(&u.path, &spelled))
        .any(|u| match (pinned, u.sha256.as_deref()) {
            (Some(pinned), Some(recorded)) => !pinned.eq_ignore_ascii_case(recorded),
            _ => true,
        });
    if !another || !dest.is_file() {
        return Ok(dest);
    }
    let tag: String = commit.chars().take(12).collect();
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(HfError::InvalidName(commit.to_owned()));
    }
    let (owner, name) = models::hf::validate_repo_id(repo)?;
    let mut own = models_dir.join(owner).join(name).join(format!("@{tag}"));
    for segment in models::hf::validate_repo_path(path)? {
        own.push(segment);
    }
    Ok(own)
}

/// 0.0.7 (P6): whether `file` is a file of a model on the Installed list (any shard of it),
/// or an image file one of them uses: the one recorded on its row, or one next to it (a load
/// finds those, [`image_file::beside`]). Downloads can share such files: two models of one
/// repository can share one image file.
pub(crate) fn used_by_installed(models: &[store::ModelRecord], file: &Path) -> bool {
    let file = file.display().to_string();
    models.iter().any(|m| {
        files_used(m)
            .iter()
            .any(|p| crate::model_options::same_file(&p.display().to_string(), &file))
    })
}

/// The files the installed model `m` uses ([`used_by_installed`]): every shard, the image
/// file recorded on its row and the ones next to it.
pub(crate) fn files_used(m: &store::ModelRecord) -> Vec<PathBuf> {
    let model = Path::new(&m.path);
    let stored: StoredSummary = serde_json::from_value(m.gguf_summary.clone()).unwrap_or_default();
    let mut files = shard_siblings(model);
    files.extend(stored.projector.map(PathBuf::from));
    files.extend(stored.downloaded_speedup.map(PathBuf::from));
    files.extend(image_file::beside(model));
    files
}

/// All shards of a split model (`-00001-of-00003.gguf`), or just the file. 0.0.7 (P6b
/// review): spelled as the file is (`-OF-`, `.GGUF`), so on a system whose names keep case
/// every part is found; comparing paths ([`crate::model_options::same_file`]) ignores case
/// only where the system does.
pub(crate) fn shard_siblings(path: &Path) -> Vec<PathBuf> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let re = regex::Regex::new(r"(?i)^(.+)-(\d{5})(-of-)(\d{5})(\.gguf)$").expect("valid regex");
    let Some(c) = re.captures(&name) else {
        return vec![path.to_path_buf()];
    };
    let total: u32 = c[4].parse().unwrap_or(1);
    let (base, of, ext) = (&c[1], &c[3], &c[5]);
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (1..=total)
        .map(|n| dir.join(format!("{base}-{n:05}{of}{total:05}{ext}")))
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsageDto {
    pub models_dir: String,
    pub total_bytes: u64,
}

fn dir_size(dir: &Path, depth: u32) -> u64 {
    if depth > 6 {
        return 0;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    rd.filter_map(|e| e.ok())
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path(), depth + 1),
            Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

#[tauri::command]
pub async fn disk_usage(app: AppHandle) -> AppResult<DiskUsageDto> {
    let dir = models_dir(&app).await;
    let d2 = dir.clone();
    let total = tokio::task::spawn_blocking(move || dir_size(&d2, 0))
        .await
        .unwrap_or(0);
    Ok(DiskUsageDto {
        models_dir: dir.display().to_string(),
        total_bytes: total,
    })
}

#[tauri::command]
pub async fn set_models_dir(state: State<'_, AppState>, path: String) -> AppResult<()> {
    check_writable_folder(Path::new(&path))?;
    state.store.set_setting(SETTING_MODELS_DIR, &path).await?;
    Ok(())
}

/// Checks a folder the user picked to keep files in (the models folder, Studio's gallery):
/// it exists and the app can write a file in it (an empty `.write-test`, removed again).
pub(crate) fn check_writable_folder(path: &Path) -> AppResult<()> {
    if !path.is_dir() {
        return Err(AppError::bad_request("Pick an existing folder."));
    }
    let probe = path.join(".write-test");
    std::fs::write(&probe, b"").map_err(|e| {
        AppError::new(
            "models_dir",
            "The app cannot write to that folder.",
            "Pick a folder you own.",
            e.to_string(),
        )
    })?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

// ---- Catalog and first run ------------------------------------------------------

/// This build's version, which a catalog's `minAppVersion` is compared with (0.5.0).
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub(crate) async fn current_catalog_in_store(store: &store::Store) -> Catalog {
    let stored = store
        .get_setting::<String>(SETTING_CATALOG)
        .await
        .ok()
        .flatten();
    pick_catalog(stored.as_deref(), Catalog::bundled(), APP_VERSION)
}

pub(crate) async fn current_catalog(app: &AppHandle) -> Catalog {
    let state = app.state::<AppState>();
    current_catalog_in_store(&state.store).await
}

/// The catalog to use: the one a Refresh stored (`stored`) while it reads, is newer than the
/// bundled one and is made for an app of version `app_version` or an older one, else the
/// bundled one. 0.5.0: the last rule keeps a stored copy that Refresh would now refuse from
/// being used, as after going back to an older build, or when a build from before 0.5.0
/// (which ignores `minAppVersion`) stored it.
fn pick_catalog(stored: Option<&str>, bundled: Catalog, app_version: &str) -> Catalog {
    match stored.map(Catalog::parse) {
        Some(Ok(c))
            if c.sequence > bundled.sequence && c.check_app_version(app_version).is_ok() =>
        {
            c
        }
        _ => bundled,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestionDto {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub quant: String,
    pub capabilities: Vec<String>,
    pub license: String,
    /// The publisher's own words from the model card (a quote of at most two sentences),
    /// trimmed; None when the catalog has none or it is blank.
    pub summary: Option<String>,
    /// Catalog `goodAt` keys (fixed vocabulary, in order); the webview has words for each.
    pub good_at: Vec<String>,
    pub total_bytes: u64,
    pub memory_needed: u64,
    pub recommended_ctx: u64,
    pub tier_gb: u64,
    pub fits: bool,
    pub tested: bool,
    pub installed: bool,
}

/// One first-run suggestion as the webview gets it; pure, so it can be tested without a store.
pub(crate) fn suggestion_dto(s: &Suggestion, e: &Entry, installed: bool) -> SuggestionDto {
    SuggestionDto {
        id: s.id.clone(),
        name: e.name.clone(),
        repo: e.repo.clone(),
        quant: e.quant.clone(),
        capabilities: e.capabilities.clone(),
        license: e.license.spdx.clone(),
        summary: e
            .summary
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string),
        good_at: e.good_at.clone(),
        total_bytes: e.total_bytes(),
        memory_needed: s.memory_needed,
        recommended_ctx: s.recommended_ctx,
        tier_gb: s.tier_gb,
        fits: s.fits,
        tested: s.tested,
        installed,
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirstRunDto {
    pub done: bool,
    pub hardware: HardwareDto,
    pub pick: Option<String>,
    pub suggestions: Vec<SuggestionDto>,
    pub catalog_sequence: u64,
    pub refresh_disabled_reason: Option<String>,
}

#[tauri::command]
pub async fn first_run_info(app: AppHandle, state: State<'_, AppState>) -> AppResult<FirstRunDto> {
    let done: bool = state
        .store
        .get_setting(SETTING_FIRST_RUN_DONE)
        .await?
        .unwrap_or(false);
    // Someone who already has chats or models has effectively finished first run.
    let on_computer: Vec<compare::Installed> = state
        .store
        .list_models()
        .await?
        .iter()
        .map(compare::Installed::from_record)
        .collect();
    let has_models = !on_computer.is_empty();
    let catalog = current_catalog(&app).await;
    let (_, hardware) = detect(&state).await;
    let picked = first_run(&catalog, hardware.usable_bytes);
    let dir = models_dir(&app).await;
    let mut suggestions = Vec::new();
    for s in picked.suggestions {
        let Some(e) = catalog.models.get(&s.id) else {
            continue;
        };
        let installed = on_computer
            .iter()
            .any(|m| compare::installed_is_entry(m, &s.id, e) && file_is_there(m))
            || at_its_place(&on_computer, &dir, &e.repo, &e.files[0].path);
        suggestions.push(suggestion_dto(&s, e, installed));
    }
    Ok(FirstRunDto {
        done: done || has_models,
        hardware,
        pick: picked.pick,
        suggestions,
        catalog_sequence: catalog.sequence,
        refresh_disabled_reason: updater_key(&app).is_none().then(|| {
            "Refresh needs the updater signing key, which has not been set up yet.".to_string()
        }),
    })
}

#[tauri::command]
pub async fn complete_first_run(state: State<'_, AppState>) -> AppResult<()> {
    state
        .store
        .set_setting(SETTING_FIRST_RUN_DONE, &true)
        .await?;
    Ok(())
}

/// The updater's public key from the app config, if one is configured.
fn updater_key(app: &AppHandle) -> Option<String> {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|u| u.get("pubkey"))
        .and_then(|k| k.as_str())
        .filter(|k| !k.trim().is_empty())
        .map(str::to_string)
}

/// Downloads `models.json` and its signature from this repo's latest release and
/// accepts it only if it verifies against the updater key and is newer.
#[tauri::command]
pub async fn refresh_catalog(app: AppHandle, state: State<'_, AppState>) -> AppResult<u64> {
    let Some(key) = updater_key(&app) else {
        return Err(AppError::new(
            "refresh_disabled",
            "Catalog refresh is not available in this build.",
            "It needs the updater signing key, which has not been set up yet.",
            String::new(),
        ));
    };
    let base = "https://github.com/sugarhappy8/harnessUI/releases/latest/download";
    let client = net::client(net::Reason::CatalogRefresh)
        .user_agent(format!(
            "{}/{}",
            app.package_info().name,
            app.package_info().version
        ))
        .build()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let fetch = |url: String| {
        let client = client.clone();
        async move {
            let resp = client.get(&url).send().await.map_err(|e| {
                AppError::new(
                    "network",
                    "The catalog could not be downloaded.",
                    "Check your connection.",
                    e.without_url().to_string(),
                )
            })?;
            if !resp.status().is_success() {
                return Err(AppError::new(
                    "catalog_missing",
                    "No newer catalog was found.",
                    "Try again later.",
                    resp.status().to_string(),
                ));
            }
            resp.text()
                .await
                .map_err(|e| AppError::internal(e.without_url().to_string()))
        }
    };
    let json = fetch(format!("{base}/models.json")).await?;
    let sig = fetch(format!("{base}/models.json.minisig")).await?;
    let current = current_catalog(&app).await.sequence;
    let catalog =
        match models::catalog::verify_refresh(&json, &sig, Some(&key), current, APP_VERSION) {
            Ok(c) => c,
            Err(e) => return refused_refresh(e, current),
        };
    state.store.set_setting(SETTING_CATALOG, &json).await?;
    Ok(catalog.sequence)
}

/// What Refresh catalog answers when [`models::catalog::verify_refresh`] refuses a download
/// (and nothing is stored): the current sequence when the release's catalog is the one this
/// build has, else the error the Settings section shows.
fn refused_refresh(e: models::catalog::CatalogError, current: u64) -> AppResult<u64> {
    use models::catalog::CatalogError;
    match e {
        // The release's catalog is the one this build already has: up to date, not an error.
        CatalogError::NotNewer => Ok(current),
        // 0.5.0: its minAppVersion names a newer harnessUI than this one.
        CatalogError::NeedsNewerApp(_) => Err(AppError::new(
            "catalog_needs_newer_app",
            "This catalog needs a newer harnessUI.",
            "Update harnessUI, then try Refresh catalog again.",
            e.to_string(),
        )),
        e => Err(AppError::new(
            "catalog_rejected",
            "The downloaded catalog was rejected.",
            "Nothing changed; the current catalog stays.",
            e.to_string(),
        )),
    }
}

// ---- Comparison (0.0.6 item 4, WP4a; the rules are in `compare`) ---------------------

/// The size a comparison is checked at: the one asked for, or the defaults' size (as the
/// repository page uses it).
async fn compare_ctx(state: &AppState, ctx: Option<u32>) -> u32 {
    match ctx {
        Some(c) => compare::clamp_ctx(c),
        None => compare::clamp_ctx(crate::load_settings::browse_fit_ctx(state).await),
    }
}

/// How a load of an installed model would go now, with its own settings (the plan Installed
/// and Settings for this model judge), made when a column, a suggestion or a repository
/// page shows the file, never for every installed model (compare-fit-minors).
struct StatePlans<'a>(&'a AppState);

impl compare::Plans for StatePlans<'_> {
    async fn plan(&self, path: &str) -> Option<crate::load_settings::Plan> {
        Some(crate::load_settings::plan(self.0, path, None).await)
    }
}

/// What a comparison needs from this computer: the catalog, the installed models (a plan
/// for each is made only when it is shown), the hardware and the user's results.
async fn compare_known<'a>(
    app: &AppHandle,
    state: &'a AppState,
) -> AppResult<compare::Known<StatePlans<'a>>> {
    let catalog = current_catalog(app).await;
    let installed: Vec<compare::Installed> = state
        .store
        .list_models()
        .await?
        .iter()
        .map(compare::Installed::from_record)
        .collect();
    let (target, hardware) = detect(state).await;
    let profiles = crate::evals::commands::list_profiles(&state.store).await;
    let app2 = app.clone();
    // Benchmark runs are files; each with the size its model file has now.
    let bench = tokio::task::spawn_blocking(move || {
        crate::evals::commands::saved_bench_runs(&app2)
            .into_iter()
            .map(|run| {
                let size = run
                    .model_ref
                    .strip_prefix("local:")
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len());
                (run, size)
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    Ok(compare::Known {
        catalog,
        installed,
        target,
        usable_bytes: hardware.usable_bytes,
        results: compare::local_results(&profiles, &bench),
        plans: StatePlans(state),
        newer_kinds: newer_kinds_now(state).await,
    })
}

/// The catalog's entries for Suggested models, best for this computer first, each with
/// one fit verdict at `ctx` (`None`: the defaults' size) when it is known without the
/// network, its installed path and the user's results. Fetches nothing.
#[tauri::command]
pub async fn catalog_list(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    ctx: Option<u32>,
) -> AppResult<Vec<crate::dto::CatalogListEntry>> {
    crate::commands::only_main_window(window.label())?;
    let ctx = compare_ctx(&state, ctx).await;
    let known = compare_known(&app, &state).await?;
    let hub = LiveHub::new(hf_client(&app).await.ok());
    Ok(compare::catalog_list(&hub, &known, ctx).await)
}

/// Facts for each model to compare, in the order given, with one fit verdict per item at
/// `ctx` (`None`: the defaults' size). At most four items; never fetches more than the one
/// repository of each item. What cannot be found is named in each item's `problem`.
#[tauri::command]
pub async fn compare_facts(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    items: Vec<crate::dto::CompareItem>,
    ctx: Option<u32>,
) -> AppResult<Vec<crate::dto::CompareFacts>> {
    crate::commands::only_main_window(window.label())?;
    check_compare_items(&items)?;
    let ctx = compare_ctx(&state, ctx).await;
    let known = compare_known(&app, &state).await?;
    let hub = LiveHub::new(hf_client(&app).await.ok());
    let mut out = Vec::with_capacity(items.len());
    // One at a time: gentler on Hugging Face's limits than all at once.
    for item in items {
        out.push(compare::facts_for(&hub, &known, item, ctx).await);
    }
    Ok(out)
}

/// A comparison holds at most [`compare::COMPARE_LIMIT`] models.
fn check_compare_items(items: &[crate::dto::CompareItem]) -> AppResult<()> {
    if items.len() > compare::COMPARE_LIMIT {
        return Err(AppError::bad_request(
            "You can compare up to 4 models. Remove one first.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(
        id: &str,
        parameters: Option<u64>,
        unknown: Option<&str>,
    ) -> models::hf::RepoSummary {
        models::hf::RepoSummary {
            id: id.into(),
            downloads: 10,
            likes: 1,
            gated: models::hf::Gated::No,
            license: None,
            last_modified: None,
            pipeline_tag: None,
            not_for_all_audiences: false,
            unknown_architecture: unknown.map(str::to_string),
            parameters,
        }
    }

    #[test]
    fn a_search_page_gets_an_estimate_only_where_the_listing_has_a_count() {
        let target = Target::Cpu {
            ram_free_bytes: 64_000_000_000,
        };
        let page = SearchPage {
            items: vec![
                summary("o/with", Some(7_000_000_000), None),
                summary("o/without", None, None),
            ],
            next: None,
        };
        let v = serde_json::to_value(view_page(page, &target)).unwrap();
        assert!(v["items"][0]["estimate"]["sizeBytes"].is_u64());
        assert_eq!(v["items"][0]["estimate"]["verdict"], "green");
        assert_eq!(v["items"][0]["id"], "o/with");
        assert_eq!(v["items"][0]["downloads"], 10);
        assert!(v["items"][1]["estimate"].is_null());
    }

    #[test]
    fn a_kind_this_version_cannot_open_gets_no_estimate() {
        let target = Target::Cpu {
            ram_free_bytes: 64_000_000_000,
        };
        let page = SearchPage {
            items: vec![summary("o/new", Some(7_000_000_000), Some("futurearch"))],
            next: None,
        };
        let view = view_page(page, &target);
        assert!(view.items[0].estimate.is_none());
    }

    /// First run sends each entry's summary and goodAt to the screen.
    #[test]
    fn first_run_suggestion_carries_the_summary_and_good_at() {
        let c = Catalog::bundled();
        let picked = first_run(&c, 64 * 1_000_000_000);
        let s = picked.suggestions.first().expect("a suggestion");
        let e = c.models.get(&s.id).expect("its entry");
        let dto = suggestion_dto(s, e, false);
        assert_eq!(dto.good_at, e.good_at);
        assert!(!dto.good_at.is_empty());
        assert_eq!(dto.summary.as_deref(), e.summary.as_deref().map(str::trim));
        assert!(dto.summary.is_some());
        let v = serde_json::to_value(&dto).unwrap();
        assert!(v["goodAt"].is_array());
        assert!(v["summary"].is_string());
    }

    // ---- 0.5.0 (F3): a catalog made for a newer app ---------------------------------------

    // The models crate's second test key and a catalog it signed, for harnessUI 99.0.0
    // (crates/models/tests/fixtures/catalog/README.md).
    const MIN_PUBKEY: &str =
        include_str!("../../crates/models/tests/fixtures/catalog/min-app-version.pub");
    const NEEDS_NEWER: &str =
        include_str!("../../crates/models/tests/fixtures/catalog/needs-newer-app.json");
    const NEEDS_NEWER_SIG: &str =
        include_str!("../../crates/models/tests/fixtures/catalog/needs-newer-app.json.minisig");

    /// Refresh catalog says so when the release's catalog is made for a newer harnessUI, apart
    /// from a catalog refused for any other reason, and the catalog this build already has is
    /// still "up to date", not an error. A refusal stores nothing: `refresh_catalog` returns it
    /// before the store is written.
    #[test]
    fn refresh_catalog_reports_a_catalog_that_needs_a_newer_app() {
        use models::catalog::{CatalogError, verify_refresh};
        let refused = verify_refresh(NEEDS_NEWER, NEEDS_NEWER_SIG, Some(MIN_PUBKEY), 6, "0.5.0")
            .expect_err("a catalog for harnessUI 99.0.0");
        let e = refused_refresh(refused, 6).expect_err("an error to show");
        assert_eq!(
            (e.code.as_str(), e.message.as_str(), e.next_step.as_str()),
            (
                "catalog_needs_newer_app",
                "This catalog needs a newer harnessUI.",
                "Update harnessUI, then try Refresh catalog again."
            )
        );
        assert!(e.details.contains("99.0.0"), "{}", e.details);
        // This build refuses it too.
        let refused = verify_refresh(
            NEEDS_NEWER,
            NEEDS_NEWER_SIG,
            Some(MIN_PUBKEY),
            6,
            APP_VERSION,
        )
        .expect_err("a catalog for harnessUI 99.0.0");
        assert_eq!(
            refused_refresh(refused, 6).unwrap_err().code,
            "catalog_needs_newer_app"
        );
        // The button the next step names is the one the message shows under (its label, read
        // with the file's line breaks and indents as single spaces).
        const DIALOG: &str = include_str!("../../src/components/SettingsDialog.tsx");
        let dialog = DIALOG.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            dialog.contains("/> Refresh catalog </button>"),
            "SettingsDialog.tsx: the button the next step names is no longer \"Refresh catalog\""
        );
        // Any other refusal is still "rejected"; an unreadable minAppVersion among them.
        for other in [
            CatalogError::BadSignature,
            CatalogError::NoKey,
            CatalogError::Parse("expected value".into()),
            CatalogError::Invalid("minAppVersion \"banana\" is not a version like 1.2.3".into()),
        ] {
            let what = other.to_string();
            let e = refused_refresh(other, 6).unwrap_err();
            assert_eq!(e.code, "catalog_rejected", "{what}");
            assert_eq!(e.details, what);
        }
        assert_eq!(refused_refresh(CatalogError::NotNewer, 6).unwrap(), 6);
    }

    /// A catalog kept from an earlier Refresh is used only while it is newer than the bundled
    /// one and made for this app or an older one. After going back to an older build, or when
    /// a build from before 0.5.0 (which ignores minAppVersion) kept it, the bundled catalog is
    /// used instead: one that would be refused by Refresh is never used either.
    #[test]
    fn a_stored_catalog_made_for_a_newer_app_is_not_used() {
        let bundled = Catalog::bundled().sequence;
        let newer = bundled + 1;
        let stored = |sequence: u64, min: Option<serde_json::Value>| {
            let mut v: serde_json::Value = serde_json::from_str(models::catalog::BUNDLED).unwrap();
            v["sequence"] = sequence.into();
            if let Some(min) = min {
                v["minAppVersion"] = min;
            }
            v.to_string()
        };
        let used = |json: Option<String>, app: &str| {
            pick_catalog(json.as_deref(), Catalog::bundled(), app).sequence
        };
        // As before: the stored one only when it reads and is newer.
        assert_eq!(used(None, "0.5.0"), bundled);
        assert_eq!(used(Some("not a catalog".into()), "0.5.0"), bundled);
        assert_eq!(used(Some(stored(bundled, None)), "0.5.0"), bundled);
        assert_eq!(used(Some(stored(newer, None)), "0.5.0"), newer);
        // Made for this app or an older one.
        for min in ["0.5.0", "0.4.1", "0.0.1"] {
            assert_eq!(
                used(Some(stored(newer, Some(min.into()))), "0.5.0"),
                newer,
                "{min}"
            );
        }
        assert_eq!(
            used(Some(stored(newer, Some(APP_VERSION.into()))), APP_VERSION),
            newer
        );
        // Made for a newer app, or naming something that is not a version: not used.
        for min in [
            serde_json::json!("0.5.1"),
            serde_json::json!("0.10.0"),
            serde_json::json!("99.0.0"),
            serde_json::json!("banana"),
            serde_json::json!(5),
        ] {
            assert_eq!(
                used(Some(stored(newer, Some(min.clone()))), "0.5.0"),
                bundled,
                "{min}"
            );
        }
    }

    #[test]
    fn a_blank_summary_is_left_out() {
        let c = Catalog::bundled();
        let picked = first_run(&c, 64 * 1_000_000_000);
        let s = &picked.suggestions[0];
        let mut e = c.models.get(&s.id).unwrap().clone();
        e.summary = Some("  \n".into());
        assert_eq!(suggestion_dto(s, &e, false).summary, None);
        e.summary = None;
        assert_eq!(suggestion_dto(s, &e, false).summary, None);
    }

    /// Guards the refactor: every field the screen had before still comes through.
    #[test]
    fn first_run_suggestion_keeps_what_it_had() {
        let c = Catalog::bundled();
        let picked = first_run(&c, 64 * 1_000_000_000);
        let s = &picked.suggestions[0];
        let e = c.models.get(&s.id).unwrap();
        let dto = suggestion_dto(s, e, true);
        assert_eq!(dto.id, s.id);
        assert_eq!(dto.name, e.name);
        assert_eq!(dto.quant, e.quant);
        assert_eq!(dto.license, e.license.spdx);
        assert_eq!(dto.total_bytes, e.total_bytes());
        assert_eq!(dto.memory_needed, s.memory_needed);
        assert_eq!(dto.fits, s.fits);
        assert!(!dto.tested);
        assert!(dto.installed);
        assert!(!suggestion_dto(s, e, false).installed);
    }

    fn table(fixture: &str) -> Vec<models::TensorShape> {
        models::gguf::testing::shapes(fixture)
    }

    /// A gated model's next step names the Settings page the token goes on.
    #[test]
    fn a_gated_model_sends_the_user_to_the_hugging_face_page() {
        let e = hf_error(HfError::NeedsToken);
        assert_eq!(
            (e.code.as_str(), e.message.as_str(), e.next_step.as_str()),
            (
                "hf_needs_token",
                "This model is gated.",
                "Add a Hugging Face token in Settings → Hugging Face."
            )
        );
    }

    /// The string values of the block `export const <name> = { … }` in the webview's words,
    /// by key.
    fn words_block(name: &str) -> Vec<(&'static str, &'static str)> {
        const WORDS_FILES: &[(&str, &str)] = &[
            ("words.ts", include_str!("../../src/lib/words.ts")),
            ("runtime.ts", include_str!("../../src/lib/words/runtime.ts")),
            (
                "hardware.ts",
                include_str!("../../src/lib/words/hardware.ts"),
            ),
            ("studio.ts", include_str!("../../src/lib/words/studio.ts")),
            ("models.ts", include_str!("../../src/lib/words/models.ts")),
            ("voice.ts", include_str!("../../src/lib/words/voice.ts")),
            ("chat.ts", include_str!("../../src/lib/words/chat.ts")),
            ("connect.ts", include_str!("../../src/lib/words/connect.ts")),
            (
                "settings.ts",
                include_str!("../../src/lib/words/settings.ts"),
            ),
            (
                "handsfree.ts",
                include_str!("../../src/lib/words/handsfree.ts"),
            ),
        ];
        let words_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/words");
        for entry in std::fs::read_dir(&words_dir).expect("src/lib/words dir") {
            let path = entry.expect("words dir entry").path();
            if path.extension().is_some_and(|e| e == "ts") {
                let file_name = path.file_name().unwrap().to_str().unwrap();
                assert!(
                    WORDS_FILES.iter().any(|(name, _)| *name == file_name),
                    "src/lib/words/{file_name} is missing from hub::tests::words_block WORDS_FILES"
                );
            }
        }
        let start = format!("export const {name} = {{");
        let block = WORDS_FILES
            .iter()
            .find_map(|(_, src)| src.split_once(&start).map(|(_, rest)| rest))
            .unwrap_or_else(|| panic!("words.ts modules have no {name}"));
        let block = block.split_once("\n}").expect("the block's end").0;
        block
            .lines()
            .filter_map(|line| {
                let (key, value) = line.trim().split_once(": \"")?;
                let is_key = key.chars().all(|c| c.is_alphanumeric() || c == '_');
                is_key.then_some((key, value.split_once('"')?.0))
            })
            .collect()
    }

    /// The pages the Settings dialog has, read from `sections.ts` (the single list of tabs
    /// `SettingsDialog.tsx` renders from) and checked against `SettingsDialog.tsx`'s panels.
    fn settings_pages() -> Vec<&'static str> {
        const DIALOG: &str = include_str!("../../src/components/SettingsDialog.tsx");
        const SECTIONS: &str = include_str!("../../src/components/settings/sections.ts");
        let list = SECTIONS
            .split_once("export const SETTINGS_SECTIONS")
            .expect("sections.ts has SETTINGS_SECTIONS")
            .1
            .split_once("\n];")
            .expect("SETTINGS_SECTIONS ends")
            .0;
        let pages: Vec<&str> = list
            .lines()
            .filter_map(|line| {
                let raw = line.trim().strip_prefix("label: ")?.strip_suffix(',')?;
                if let Some(quoted) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
                    Some(quoted)
                } else {
                    let (block, field) = raw
                        .split_once('.')
                        .unwrap_or_else(|| panic!("a section's label: {raw}"));
                    Some(
                        words_block(block)
                            .into_iter()
                            .find_map(|(k, v)| (k == field).then_some(v))
                            .unwrap_or_else(|| panic!("{block} has no {field}")),
                    )
                }
            })
            .collect();
        // Every section in `sections.ts` has a panel in `SettingsDialog.tsx` and vice versa.
        assert_eq!(
            pages.len(),
            DIALOG.matches("<Tabs.Content value=\"").count()
        );
        assert!(DIALOG.contains("<Tabs.Trigger key={s.value} value={s.value}"));
        assert!(pages.contains(&"General") && pages.contains(&"Hugging Face"));
        assert!(pages.contains(&"Studio") && pages.contains(&"Voice"));
        pages
    }

    /// Every `.rs` file under `dir`.
    fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                rust_files(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }

    /// Wherever the app's text sends the user to a page of Settings, as
    /// "Settings → Hugging Face" does, there is a page of that name: one of the Settings
    /// dialog's, or a section of Studio's side panel, which is called Settings too. A message
    /// never names a page that is not there. This reads the Rust sources, where every error's
    /// text is written, so a comment that names a page is held to the same list.
    #[test]
    fn every_settings_page_the_text_names_exists() {
        let mut pages = settings_pages();
        // Studio's side panel: a model's files are chosen in its Files section.
        let panel = words_block("STUDIO_PANEL");
        assert!(panel.contains(&("title", "Settings")));
        pages.extend(
            panel
                .into_iter()
                .filter(|(key, _)| *key != "title")
                .map(|(_, section)| section),
        );
        // Another program's settings are not this app's (macOS's System Settings).
        const NOT_THIS_APP: [&str; 1] = ["System "];
        // Written in two pieces so that this file's own lines are not read as mentions.
        let arrows = ["\u{2192}", "->"].map(|arrow| format!("Settings {arrow}"));

        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        rust_files(&manifest.join("src"), &mut files);
        rust_files(&manifest.join("../crates"), &mut files);
        let mut mentions = 0;
        let mut wrong = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap();
            for arrow in &arrows {
                for (at, _) in text.match_indices(arrow.as_str()) {
                    let before = &text[..at];
                    // A name that only ends in "Settings" (a type's, a component's).
                    let part_of_a_name =
                        before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
                    if part_of_a_name || NOT_THIS_APP.iter().any(|p| before.ends_with(p)) {
                        continue;
                    }
                    mentions += 1;
                    // The page's name follows the arrow, on the next line of a comment or of
                    // a string when the line was full.
                    let rest = text[at + arrow.len()..]
                        .trim_start_matches(|c: char| c.is_whitespace() || "/!*\\".contains(c));
                    let named = pages.iter().any(|page| {
                        rest.strip_prefix(page)
                            .is_some_and(|after| !after.starts_with(char::is_alphanumeric))
                    });
                    if !named {
                        let line = before.matches('\n').count() + 1;
                        let words: String = rest.chars().take(30).collect();
                        wrong.push(format!(
                            "{}:{line}: {arrow} {}",
                            file.strip_prefix(manifest).unwrap_or(file).display(),
                            words.lines().next().unwrap_or_default()
                        ));
                    }
                }
            }
        }
        // The sources were found and read.
        assert!(
            mentions > 50,
            "{mentions} mentions in {} files",
            files.len()
        );
        assert!(
            wrong.is_empty(),
            "No page of Settings has these names (the pages there are: {}):\n{}",
            pages.join(", "),
            wrong.join("\n")
        );
    }

    /// 0.1.0 Studio: a picture or video model never joins the chat list, whether its file
    /// names an architecture or (leejet's files) has no metadata at all.
    #[test]
    fn importing_a_picture_model_says_add_it_in_studio() {
        let e = diffusion_import_refusal(Some("flux"), &[]).unwrap();
        assert_eq!(e.code, "picture_model");
        assert_eq!(e.message, "This is a picture or video model.");
        assert_eq!(e.next_step, "Add it in Studio → Get models.");
        assert!(diffusion_import_refusal(None, &table("klein4b-tensors.txt")).is_some());
        assert!(diffusion_import_refusal(Some("qwen3"), &table("qwen3-4b-tensors.txt")).is_none());
        assert!(diffusion_import_refusal(None, &[]).is_none());
    }

    /// A speech or sound model is not a chat model either, and the runner opens some of them
    /// (Kokoro, Moshi): the chat would load it and fail on the first message.
    #[test]
    fn importing_a_speech_model_says_it_can_not_chat() {
        for arch in ["whisper", "moshi", "qwen3-tts"] {
            let e = diffusion_import_refusal(Some(arch), &[]).unwrap();
            assert_eq!(e.code, "speech_model", "{arch}");
            assert_eq!(e.message, "This is a speech or sound model.");
            assert_eq!(
                e.next_step,
                "It can't chat, and nothing in this app uses it."
            );
        }
    }

    /// 0.3.0 Voice: a speech model of a family Voice runs says where it goes instead.
    #[test]
    fn importing_a_voice_model_says_get_it_in_voice() {
        for arch in ["kokoro", "tiny-voca", "qwen3tts", "pockettts"] {
            let e = diffusion_import_refusal(Some(arch), &[]).unwrap();
            assert_eq!(
                (e.code.as_str(), e.message.as_str(), e.next_step.as_str()),
                ("voice_model", "This is a voice model.", "Get it in Voice."),
                "{arch}"
            );
        }
    }

    fn summary_of(bytes: Vec<u8>) -> ModelSummary {
        ModelSummary::from_header(&models::gguf::read_prefix(&bytes).unwrap())
    }

    fn header_of(arch: &str) -> models::gguf::testing::Writer {
        models::gguf::testing::Writer::new()
            .str("general.architecture", arch)
            .u32(&format!("{arch}.block_count"), 8)
    }

    /// The click judges the file by its own header: what the chat cannot open is not
    /// downloaded, in the page's words, and the model that opens is let through.
    #[test]
    fn the_click_judges_the_file_by_its_own_header() {
        let refusal = |w: models::gguf::testing::Writer, dev: bool| {
            download_refusal(&summary_of(w.build()), dev)
        };
        // A model that opens.
        assert!(refusal(header_of("qwen3"), false).is_none());
        assert!(refusal(header_of("inkling2_loop"), false).is_none());
        // A kind the runner does not know: an update may help; nothing is downloaded.
        let e = refusal(header_of("futurearch"), false).unwrap();
        assert_eq!(e.message, "This version can't open this model yet.");
        assert_eq!(
            e.next_step,
            "Check for updates, or pick another model. Nothing was downloaded."
        );
        // A development engine may know it.
        assert!(refusal(header_of("futurearch"), true).is_none());
        // A file with no kind (a patch file, a picture file with no metadata) cannot open, and
        // no update changes what it is.
        let e = refusal(
            models::gguf::testing::Writer::new().u32("general.file_type", 15),
            false,
        )
        .unwrap();
        assert_eq!(
            e.message,
            "This file does not say what kind of model it is, so this version can't open it."
        );
        assert_eq!(e.next_step, "Pick another file. Nothing was downloaded.");
        // Not for chat: the same words as the page's box and the import's refusal.
        assert_eq!(
            refusal(header_of("kokoro"), false).unwrap().code,
            "voice_model"
        );
        assert_eq!(
            refusal(header_of("whisper"), false).unwrap().code,
            "speech_model"
        );
        assert_eq!(
            refusal(header_of("flux"), true).unwrap().code,
            "picture_model"
        );
    }

    /// The engine knows the name `inkling2`; the early uploads of it still fail to load
    /// (5 repositories, about 65,000 downloads, were offered after the bump as 9 to 17 GB
    /// downloads that would have failed afterwards). The click refuses them, with the reason
    /// and no promise of an update, and so does an import.
    #[test]
    fn an_early_inkling_two_file_is_refused_with_its_own_words() {
        let early = header_of("inkling2")
            .u32("inkling2.num_loops", 2)
            .u32("inkling2.loop.core_start", 6)
            .u32("inkling2.loop.core_end", 18)
            .build();
        let e = download_refusal(&summary_of(early.clone()), false).unwrap();
        assert_eq!(
            e.message,
            "This file is in an early layout this version can't read."
        );
        assert!(e.next_step.contains("won't change that"), "{}", e.next_step);
        assert!(e.next_step.contains("newer upload"), "{}", e.next_step);
        assert!(
            e.next_step.ends_with("Nothing was downloaded."),
            "{}",
            e.next_step
        );
        // Even a development engine: the file's own keys are what v1.1.0 does not read.
        assert!(download_refusal(&summary_of(early.clone()), true).is_some());
        // The settled looped format, and a plain Inkling 2, are fine.
        let settled = header_of("inkling2_loop").u32("inkling2_loop.loop.start", 6);
        assert!(download_refusal(&summary_of(settled.build()), false).is_none());
        assert!(download_refusal(&summary_of(header_of("inkling2").build()), false).is_none());

        let dir = scratch();
        let file = dir.0.join("early.gguf");
        std::fs::write(&file, &early).unwrap();
        assert_eq!(refuse_picture_model(&file).unwrap_err().code, "cant_open");
    }

    /// The import reads the file's own architecture and tensor table.
    #[test]
    fn the_import_check_reads_the_file() {
        let dir = scratch();
        let picture = dir.0.join("flux-2-klein-4b-Q4_0.gguf");
        std::fs::write(
            &picture,
            models::gguf::testing::diffusion_gguf("klein4b-tensors.txt"),
        )
        .unwrap();
        assert_eq!(
            refuse_picture_model(&picture).unwrap_err().code,
            "picture_model"
        );
        let chat = dir.0.join("chat.gguf");
        std::fs::write(
            &chat,
            models::gguf::testing::Writer::new()
                .str("general.architecture", "qwen3")
                .tensor("token_embd.weight", 64)
                .tensor("blk.0.attn_q.weight", 64)
                .build(),
        )
        .unwrap();
        assert!(refuse_picture_model(&chat).is_ok());
        let named = dir.0.join("named.gguf");
        std::fs::write(
            &named,
            models::gguf::testing::Writer::new()
                .str("general.architecture", "wan")
                .tensor("blk.0.attn_q.weight", 64)
                .build(),
        )
        .unwrap();
        assert!(refuse_picture_model(&named).is_err());
        // Not a GGUF: refused in the import's own words.
        let text = dir.0.join("notes.gguf");
        std::fs::write(&text, "not a model").unwrap();
        assert_eq!(refuse_picture_model(&text).unwrap_err().code, "not_gguf");
    }

    /// A file with no architecture whose tensor table the reader refuses (a picture model's
    /// five-dimensional patch embedding) never joins the chat list; with an architecture,
    /// the architecture decides.
    #[test]
    fn a_file_with_no_architecture_and_an_unreadable_table_is_refused() {
        let dir = scratch();
        let table = || {
            models::gguf::testing::Writer::new()
                .shaped_tensor("blk.0.attn_q.weight", &[64, 64])
                .shaped_tensor("patch_embedding.weight", &[2, 2, 1, 48, 1536])
        };
        let bare = dir.0.join("model.gguf");
        std::fs::write(&bare, table().build()).unwrap();
        assert!(models::read_file(&bare).unwrap().architecture().is_none());
        assert!(models::read_tensor_shapes(&bare).is_err());
        let e = refuse_picture_model(&bare).unwrap_err();
        assert_eq!(e.code, "not_gguf");
        assert_eq!(e.message, "This file is not a GGUF model the app can read.");
        let chat = dir.0.join("chat.gguf");
        std::fs::write(&chat, table().str("general.architecture", "qwen3").build()).unwrap();
        assert!(refuse_picture_model(&chat).is_ok());
        let wan = dir.0.join("wan.gguf");
        std::fs::write(&wan, table().str("general.architecture", "wan").build()).unwrap();
        assert_eq!(
            refuse_picture_model(&wan).unwrap_err().code,
            "picture_model"
        );
    }

    /// More than four models is refused before anything is read.
    #[test]
    fn a_comparison_holds_at_most_four_models() {
        use crate::dto::CompareItem;
        let item = |n: usize| CompareItem::Catalog {
            catalog_id: format!("id-{n}"),
        };
        let four: Vec<CompareItem> = (0..4).map(item).collect();
        assert!(check_compare_items(&four).is_ok());
        assert!(check_compare_items(&[]).is_ok());
        let five: Vec<CompareItem> = (0..5).map(item).collect();
        let err = check_compare_items(&five).unwrap_err();
        assert_eq!(err.code, "bad_request");
        assert!(err.message.contains("up to 4"), "{}", err.message);
    }

    /// Both comparison commands, and the checks of a repository page's files (0.3.0 F7), check
    /// the calling window first.
    #[test]
    fn these_commands_check_the_window_first() {
        let source = include_str!("hub.rs");
        for name in ["catalog_list", "compare_facts", "hub_file_checks"] {
            let start = source
                .find(&format!("pub async fn {name}("))
                .unwrap_or_else(|| panic!("{name}"));
            let body = &source[start..];
            let body = &body[body.find(") -> ").unwrap()..];
            let first = body[body.find('{').unwrap() + 1..].trim_start();
            assert!(
                first.starts_with("crate::commands::only_main_window(window.label())?;"),
                "{name}"
            );
        }
    }

    /// Saved facts survive in `gguf_summary`; a row saved before 0.0.6 still reads.
    #[test]
    fn stored_summary_old_and_new() {
        let old: StoredSummary = serde_json::from_value(serde_json::json!({
            "architecture": "sample", "quantization": "Q4_K_M", "contextLength": 32768,
            "templateTools": true, "isMoe": false, "projector": null
        }))
        .unwrap();
        assert_eq!(old.architecture.as_deref(), Some("sample"));
        assert!(old.hub.is_none() && old.catalog_id.is_none() && old.parameters.is_none());
        // Unknown facts are left out of what is saved.
        let json = serde_json::to_value(&old).unwrap();
        for key in ["hub", "catalogId", "repoFile", "parameters", "expertCount"] {
            assert!(json.get(key).is_none(), "{key}");
        }
    }

    /// [0.6.0 D1.4b] A row saved before 0.6.0 reads with empty speed-up fields and omits them.
    #[test]
    fn old_stored_summary_reads_with_no_speedup() {
        let old: StoredSummary = serde_json::from_value(serde_json::json!({
            "architecture": "qwen3", "quantization": "Q4_K_M", "contextLength": 40960,
            "templateTools": true, "isMoe": false, "projector": null
        }))
        .unwrap();
        assert!(old.speedup.is_empty());
        assert!(old.unreadable_speedups.is_empty());
        assert!(old.downloaded_speedup.is_none());
        assert!(old.speedup_sha256.is_none());
        let json = serde_json::to_value(&old).unwrap();
        for key in [
            "speedup",
            "unreadableSpeedups",
            "downloadedSpeedup",
            "speedupSha256",
        ] {
            assert!(json.get(key).is_none(), "{key}");
        }
    }

    /// Saved uploader facts that this version cannot read (a field missing, written by a
    /// later version or edited by hand) are dropped on their own: the rest of the saved
    /// summary (the Installed badges, the catalog id) stays.
    #[test]
    fn a_saved_hub_this_version_cannot_read_loses_only_itself() {
        let hub = serde_json::json!({
            "repo": "example-quants/Sample-7B-GGUF", "author": "example-quants",
            "pipelineTag": null, "baseModel": null, "languages": [], "license": null,
            "tags": [], "downloads": 1, "likes": 2, "lastModified": null, "gated": false,
            "cardUrl": "https://huggingface.co/example-quants/Sample-7B-GGUF"
        });
        let summary = |hub: serde_json::Value| {
            serde_json::json!({
                "architecture": "sample", "quantization": "Q4_K_M", "isMoe": true,
                "catalogId": "sample-7b-q4km", "repoFile": "Sample-7B-Q4_K_M.gguf",
                "hub": hub
            })
        };
        let whole: StoredSummary = serde_json::from_value(summary(hub.clone())).unwrap();
        assert_eq!(whole.hub.as_ref().map(|h| h.downloads), Some(Some(1)));

        let mut partial = hub.clone();
        partial.as_object_mut().unwrap().remove("cardUrl");
        let mut wrong_type = hub.clone();
        wrong_type["tags"] = serde_json::json!("code");
        for bad in [
            partial,
            wrong_type,
            serde_json::json!("text"),
            serde_json::Value::Null,
        ] {
            let s: StoredSummary = serde_json::from_value(summary(bad.clone()))
                .unwrap_or_else(|e| panic!("{bad}: {e}"));
            assert!(s.hub.is_none(), "{bad}");
            assert_eq!(s.architecture.as_deref(), Some("sample"));
            assert_eq!(s.quantization.as_deref(), Some("Q4_K_M"));
            assert!(s.is_moe);
            assert_eq!(s.catalog_id.as_deref(), Some("sample-7b-q4km"));
            assert_eq!(s.repo_file.as_deref(), Some("Sample-7B-Q4_K_M.gguf"));
        }
    }

    /// The first-run screen reads `intelMac` to say "Intel Mac: models run on the
    /// processor" instead of "No supported GPU found".
    #[test]
    fn cpu_hardware_says_when_it_is_an_intel_mac() {
        let gb = 1_000_000_000u64;
        let (target, dto) = cpu_hardware(Some(16 * gb), Some(12 * gb), true);
        assert!(matches!(target, Target::Cpu { ram_free_bytes } if ram_free_bytes == 12 * gb));
        let json = serde_json::to_value(&dto).unwrap();
        assert_eq!(json["target"], "cpu");
        assert_eq!(json["intelMac"], true);
        assert_eq!(json["backend"], "cpu");
        assert_eq!(json["ramAvailableBytes"], 12 * gb);
        assert_eq!(
            dto.usable_bytes,
            12 * gb - models::fit::RAM_RESERVE_BYTES.min(12 * gb)
        );

        // Any other computer without a usable GPU, and one whose memory could not be read.
        let (_, other) = cpu_hardware(None, None, false);
        assert!(!other.intel_mac);
        assert_eq!(other.usable_bytes, 0);
        assert_eq!(serde_json::to_value(&other).unwrap()["intelMac"], false);
    }

    /// A model on the Installed list at `path`, downloaded, with `projector` recorded as the
    /// image file the app downloaded for it.
    fn downloaded(id: i64, path: &Path, projector: Option<&Path>) -> store::ModelRecord {
        let image = projector.map(|p| p.display().to_string());
        with_summary(
            id,
            path,
            StoredSummary {
                architecture: Some("sample".into()),
                projector: image.clone(),
                downloaded_projector: image,
                ..Default::default()
            },
        )
    }

    /// A downloaded model at `path` whose recorded image file was found next to it, not
    /// downloaded by the app.
    fn found_image(id: i64, path: &Path, image: &Path) -> store::ModelRecord {
        with_summary(
            id,
            path,
            StoredSummary {
                architecture: Some("sample".into()),
                projector: Some(image.display().to_string()),
                ..Default::default()
            },
        )
    }

    fn with_summary(id: i64, path: &Path, stored: StoredSummary) -> store::ModelRecord {
        store::ModelRecord {
            id: store::ModelId(id),
            path: path.display().to_string(),
            repo: Some("example-quants/Sample-7B-GGUF".into()),
            file_name: String::new(),
            size_bytes: 1,
            sha256: None,
            gguf_summary: serde_json::to_value(stored).unwrap(),
            added_at: 0,
            source: ModelSource::Download,
        }
    }

    /// A folder of its own for one test, removed when it is dropped.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> Scratch {
        let dir = std::env::temp_dir().join(format!("delete-model-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    /// 0.0.7 (P6): Delete removes a downloaded model's files inside the models folder: every
    /// shard and, new, the image file downloaded with it, unless another installed model
    /// uses that image file (recorded, or next to it: two models of one repository share
    /// one). The bug: a model whose file was gone, or in a folder used before "Change folder",
    /// could never leave the list ("Only files inside the models folder are deleted"). Now
    /// files already gone are left out, so the model just leaves the list, and files outside
    /// the models folder are left where they are, and the note says so.
    #[test]
    fn what_delete_removes_from_disk() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("example-quants/Sample-7B-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let shard1 = repo.join("Sample-7B-Q8_0-00001-of-00002.gguf");
        let shard2 = repo.join("Sample-7B-Q8_0-00002-of-00002.gguf");
        let image = repo.join("mmproj-Sample-F16.gguf");
        for f in [&shard1, &shard2, &image] {
            std::fs::write(f, b"gguf").unwrap();
        }
        let q8 = downloaded(1, &shard1, Some(image.as_path()));
        let plan = removal_plan(&q8, &models, &[]);
        assert_eq!(
            plan.delete,
            vec![shard1.clone(), shard2.clone(), image.clone()]
        );
        assert!(plan.outside.is_empty());
        assert_eq!(kept_note(&plan), None);

        // Another model of the repository uses the image file: recorded, or found next to it.
        let q4 = repo.join("Sample-7B-Q4_K_M.gguf");
        std::fs::write(&q4, b"gguf").unwrap();
        for other in [
            downloaded(2, &q4, Some(image.as_path())),
            downloaded(2, &q4, None),
        ] {
            assert_eq!(
                removal_plan(&q8, &models, &[other]).delete,
                vec![shard1.clone(), shard2.clone()]
            );
        }

        // Its files are gone already: nothing to delete and nothing to say; it leaves the list.
        let gone_image = repo.join("mmproj-Gone-F16.gguf");
        let gone = downloaded(
            3,
            &repo.join("Gone-Q4_K_M.gguf"),
            Some(gone_image.as_path()),
        );
        let plan = removal_plan(&gone, &models, &[]);
        assert_eq!((plan.delete.len(), plan.outside.len()), (0, 0));
        assert_eq!(kept_note(&plan), None);

        // In a folder used before "Change folder": left in place, and said so.
        let old = root.0.join("old-models/example-quants/Old-GGUF");
        std::fs::create_dir_all(&old).unwrap();
        let old_model = old.join("Old-Q4_K_M.gguf");
        let old_image = old.join("mmproj-Old-F16.gguf");
        std::fs::write(&old_model, b"gguf").unwrap();
        std::fs::write(&old_image, b"gguf").unwrap();
        let plan = removal_plan(
            &downloaded(4, &old_model, Some(old_image.as_path())),
            &models,
            &[],
        );
        assert!(plan.delete.is_empty());
        assert_eq!(plan.outside, vec![old_model.clone(), old_image.clone()]);
        assert_eq!(
            kept_note(&plan).as_deref(),
            Some(
                "Removed from the list. Its files are outside the models folder, so they were left where they are."
            )
        );
        let plan = removal_plan(&downloaded(4, &old_model, None), &models, &[]);
        assert_eq!(
            kept_note(&plan).as_deref(),
            Some(
                "Removed from the list. Its file is outside the models folder, so it was left where it is."
            )
        );
        // A models folder that is not there any more holds nothing to delete.
        let plan = removal_plan(&q8, &root.0.join("no-such-folder"), &[]);
        assert!(plan.delete.is_empty());
        assert_eq!(plan.outside.len(), 3);
    }

    /// P6b review m4: Delete removes only an image file the app downloaded for the model. One
    /// found next to it (put there by hand, or by another app) and recorded at registration or
    /// at a load stays.
    #[test]
    fn delete_keeps_an_image_file_the_app_did_not_download() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("example-quants/Sample-7B-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let model = repo.join("Sample-7B-Q4_K_M.gguf");
        let image = repo.join("mmproj-Sample-F16.gguf");
        std::fs::write(&model, b"gguf").unwrap();
        std::fs::write(&image, b"gguf").unwrap();
        let plan = removal_plan(&found_image(1, &model, &image), &models, &[]);
        assert_eq!(plan.delete, vec![model.clone()]);
        assert!(plan.outside.is_empty());
        let plan = removal_plan(&downloaded(1, &model, Some(image.as_path())), &models, &[]);
        assert_eq!(plan.delete, vec![model.clone(), image.clone()]);
        // Only the downloaded image file outside the models folder: the note says so.
        let elsewhere = root.0.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let far_image = elsewhere.join("mmproj-Sample-F16.gguf");
        std::fs::write(&far_image, b"gguf").unwrap();
        let plan = removal_plan(
            &downloaded(1, &model, Some(far_image.as_path())),
            &models,
            &[],
        );
        assert_eq!(plan.delete, vec![model.clone()]);
        assert_eq!(
            kept_note(&plan).as_deref(),
            Some(
                "Removed from the list. Its image file is outside the models folder, so it was left where it is."
            )
        );
    }

    /// P6b review nit: a split model whose names are spelled `-OF-` and `.GGUF` keeps that
    /// spelling, so Delete finds every part and a cancelled download sees them as in use.
    #[test]
    fn a_split_model_keeps_the_spelling_of_its_names() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("example-quants/Big-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let first = repo.join("Big-Q4_K_M-00001-OF-00002.GGUF");
        let second = repo.join("Big-Q4_K_M-00002-OF-00002.GGUF");
        std::fs::write(&first, b"gguf").unwrap();
        std::fs::write(&second, b"gguf").unwrap();
        assert_eq!(shard_siblings(&first), vec![first.clone(), second.clone()]);
        let big = downloaded(1, &first, None);
        assert_eq!(
            removal_plan(&big, &models, &[]).delete,
            vec![first.clone(), second.clone()]
        );
        assert!(used_by_installed(&[big], &second));
    }

    /// P6b review nit: Delete's question counts what really goes: every part and the image
    /// file the app downloaded, inside the models folder, unless another installed model uses
    /// it, and how many files stay because they are outside it. P6b round 2: and whether the
    /// one file left outside is the image file, and how many stay because another model on
    /// the list uses them (so the question never says "no longer on disk" for those).
    #[test]
    fn the_delete_question_counts_what_goes() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("example-quants/Sample-7B-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let model = repo.join("Sample-7B-Q4_K_M.gguf");
        let image = repo.join("mmproj-Sample-F16.gguf");
        std::fs::write(&model, vec![0u8; 1000]).unwrap();
        std::fs::write(&image, vec![0u8; 300]).unwrap();
        let rec = downloaded(1, &model, Some(image.as_path()));
        let alone = InUse::of(std::slice::from_ref(&rec));
        let preview = |rec: &store::ModelRecord, in_use: &InUse| {
            delete_preview(rec, &models, |f| in_use.by_other_than(rec.id, f))
        };
        let goes = |bytes: u64| DeletePreview {
            bytes,
            ..DeletePreview::default()
        };
        let stays = |outside: usize, only_image_outside: bool, in_use: usize| DeletePreview {
            bytes: 0,
            outside,
            only_image_outside,
            in_use,
        };
        assert_eq!(preview(&rec, &alone), goes(1300));

        // Another model of the repository uses the image file (found next to it): it stays,
        // as Delete leaves it (`used_by_installed`).
        let q8 = repo.join("Sample-7B-Q8_0.gguf");
        std::fs::write(&q8, vec![0u8; 2000]).unwrap();
        let other = downloaded(2, &q8, None);
        let both = InUse::of(&[rec.clone(), other.clone()]);
        assert!(used_by_installed(std::slice::from_ref(&other), &image));
        assert_eq!(
            preview(&rec, &both),
            DeletePreview {
                in_use: 1,
                ..goes(1000)
            }
        );
        assert_eq!(
            removal_plan(&rec, &models, std::slice::from_ref(&other)).delete,
            vec![model.clone()]
        );

        let old = root.0.join("old-models");
        std::fs::create_dir_all(&old).unwrap();
        let away = old.join("Old-Q4_K_M.gguf");
        let away_image = old.join("mmproj-Old-F16.gguf");
        std::fs::write(&away, vec![0u8; 500]).unwrap();
        std::fs::write(&away_image, vec![0u8; 50]).unwrap();
        let none = InUse::of(&[]);
        assert_eq!(
            preview(&downloaded(3, &away, None), &none),
            stays(1, false, 0)
        );
        assert_eq!(
            preview(&downloaded(3, &away, Some(away_image.as_path())), &none),
            stays(2, false, 0)
        );
        let gone = repo.join("Gone-Q4_K_M.gguf");
        assert_eq!(
            preview(&downloaded(4, &gone, None), &none),
            stays(0, false, 0)
        );
        // Its file is gone and its image file is outside: the question says the image file,
        // as the note after Delete does.
        assert_eq!(
            preview(&downloaded(4, &gone, Some(away_image.as_path())), &none),
            stays(1, true, 0)
        );
        // Another entry of the list is a part of the same split model: its files stay.
        let first = repo.join("Big-Q2_K-00001-of-00002.gguf");
        let second = repo.join("Big-Q2_K-00002-of-00002.gguf");
        std::fs::write(&first, vec![0u8; 10]).unwrap();
        std::fs::write(&second, vec![0u8; 10]).unwrap();
        let split = downloaded(5, &first, None);
        let part = downloaded(6, &second, None);
        let listed = InUse::of(&[split.clone(), part]);
        assert_eq!(preview(&split, &listed), stays(0, false, 2));
    }

    /// P6b round 2 (verification K2): Delete waits for the image file's download to stop, and
    /// that download can record its image file on the model's row meanwhile; Delete then plans
    /// with the row as it is now, so the image file goes with the model. Before, it planned
    /// with the row it read before the wait, and the image file stayed behind.
    #[tokio::test]
    async fn delete_takes_the_row_as_it_is_after_waiting_for_the_image_download() {
        let root = scratch();
        let models = root.0.join("models");
        let folder = models.join("k/K-GGUF");
        std::fs::create_dir_all(&folder).unwrap();
        let model = folder.join("K-Q4.gguf");
        let image = folder.join("mmproj-K-F16.gguf");
        std::fs::write(&model, b"gguf").unwrap();
        std::fs::write(&image, b"gguf").unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let rec = on_the_list(&store, &downloaded(0, &model, None)).await;
        let finished_meanwhile = async { note_downloaded_image(&store, &rec.path, &image).await };
        let note = delete_installed(&store, rec.id, true, &models, finished_meanwhile, |_| {
            None::<std::future::Ready<()>>
        })
        .await
        .unwrap();
        assert_eq!(note, None);
        assert!(!model.exists());
        assert!(
            !image.exists(),
            "the image file recorded meanwhile goes too"
        );
        assert!(store.get_model(rec.id).await.unwrap().is_none());
    }

    /// Finding local-shared-path-revision-overwrite: a chat download at another commit of a
    /// file an installed picture model uses under another SHA-256 (FLUX.2 klein's text encoder)
    /// goes to a place of its own, never renamed over the picture model's part; the same file
    /// is shared. The chat models' files carry the SHA-256 their rows record.
    #[test]
    fn a_download_never_replaces_another_installed_models_file_of_another_revision() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = "unsloth/Qwen3-4B-GGUF";
        let file = "Qwen3-4B-Q4_K_M.gguf";
        let shared = models.join("unsloth").join("Qwen3-4B-GGUF").join(file);
        std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
        std::fs::write(&shared, b"gguf").unwrap();
        let (old, new) = ("a".repeat(64), "b".repeat(64));
        let commit = "0123456789abcdef0123456789abcdef01234567";
        let klein = store::GenModel {
            id: "flux2-klein-4b-q4".into(),
            catalog_id: Some("flux2-klein-4b-q4".into()),
            name: "FLUX.2 klein 4B".into(),
            kind: "image".into(),
            family: "flux2-klein-4b".into(),
            recipe_id: Some("flux2-klein-4b".into()),
            parts: serde_json::json!([
                {"role": "llm", "file": shared.display().to_string(), "sha256": old}
            ]),
            size_bytes: 4,
            source: store::GenSource::Catalog,
            added_at: 1,
        };
        let used = gen_files_used(std::slice::from_ref(&klein), &[], None);
        assert_eq!(
            used,
            [UsedFile {
                path: shared.display().to_string(),
                sha256: Some(old.clone())
            }]
        );
        let own = download_destination(&models, repo, file, commit, Some(&new), &used).unwrap();
        assert_eq!(
            own,
            models
                .join("unsloth")
                .join("Qwen3-4B-GGUF")
                .join("@0123456789ab")
                .join(file)
        );
        assert!(!used_elsewhere(
            &[],
            &BTreeSet::from([shared.display().to_string()]),
            &own
        ));
        // The same file, the model itself being downloaded again, or nothing using it: its
        // usual place.
        assert_eq!(
            download_destination(&models, repo, file, commit, Some(&old), &used).unwrap(),
            shared
        );
        assert!(gen_files_used(std::slice::from_ref(&klein), &[], Some(&klein.id)).is_empty());
        // 0.2.0 (Task S10): a LoRA's file counts too, with its SHA-256, whichever model is
        // downloaded again.
        let lora = store::GenLora {
            id: "local:cd".into(),
            name: "pixel art ü".into(),
            file: models
                .join("@loras")
                .join("local")
                .join("pixel art ü.safetensors")
                .display()
                .to_string(),
            rel_name: "local/pixel art ü".into(),
            repo: None,
            revision: None,
            path: None,
            size_bytes: 4,
            sha256: "c".repeat(64),
            base_hint: Some("sdxl".into()),
            format: store::LoraFileFormat::Kohya,
            source: store::LoraSource::Import,
            added_at: 1,
        };
        assert_eq!(
            gen_files_used(
                std::slice::from_ref(&klein),
                std::slice::from_ref(&lora),
                Some(&klein.id)
            ),
            [UsedFile {
                path: lora.file.clone(),
                sha256: Some("c".repeat(64))
            }]
        );
        assert_eq!(
            download_destination(&models, repo, file, commit, Some(&new), &[]).unwrap(),
            shared
        );
        // A commit that cannot name a folder is refused rather than written anywhere.
        assert!(download_destination(&models, repo, file, "../x", Some(&new), &used).is_err());

        // A chat model's file with the SHA-256 its row records; its image file with none.
        let image = shared.with_file_name("mmproj-F16.gguf");
        let mut chat = downloaded(1, &shared, Some(&image));
        chat.sha256 = Some(new.clone());
        let files = chat_files_used(std::slice::from_ref(&chat));
        assert!(files.contains(&UsedFile {
            path: shared.display().to_string(),
            sha256: Some(new.clone())
        }));
        assert!(files.contains(&UsedFile {
            path: image.display().to_string(),
            sha256: None
        }));
    }

    /// 0.1.0 Studio: FLUX.2 klein's text encoder is the same file as a common chat download
    /// (Qwen3-4B). Delete with files of that chat model keeps it while a picture or video model
    /// uses it, and the question's count leaves it out; once none does, it goes.
    #[tokio::test]
    async fn deleting_a_chat_model_keeps_a_file_a_picture_model_uses() {
        let gen_files =
            BTreeSet::from(["/m/unsloth/Qwen3-4B-GGUF/Qwen3-4B-Q4_K_M.gguf".to_string()]);
        assert!(used_elsewhere(
            &[],
            &gen_files,
            Path::new("/m/unsloth/Qwen3-4B-GGUF/Qwen3-4B-Q4_K_M.gguf")
        ));
        assert!(!used_elsewhere(
            &[],
            &gen_files,
            Path::new("/m/unsloth/Qwen3-4B-GGUF/Qwen3-4B-Q8_0.gguf")
        ));

        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("unsloth").join("Qwen3-4B-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let encoder = repo.join("Qwen3-4B-Q4_K_M.gguf");
        std::fs::write(&encoder, vec![0u8; 700]).unwrap();
        let chat = downloaded(1, &encoder, None);
        let gen_files = BTreeSet::from([encoder.display().to_string()]);
        let plan = removal_plan_with(&chat, &models, |f| used_elsewhere(&[], &gen_files, f));
        assert!(plan.delete.is_empty());
        assert_eq!(plan.in_use, vec![encoder.clone()]);
        assert_eq!(
            delete_preview(&chat, &models, |f| used_elsewhere(&[], &gen_files, f)),
            DeletePreview {
                in_use: 1,
                ..DeletePreview::default()
            }
        );
        // Another chat model using it still counts.
        let other = downloaded(2, &encoder, None);
        assert!(used_elsewhere(
            std::slice::from_ref(&other),
            &BTreeSet::new(),
            &encoder
        ));

        // Through Delete: FLUX.2 klein is installed, so the file stays.
        let store = store::Store::open_in_memory().unwrap();
        let klein = store::NewGenModel {
            id: "flux2-klein-4b-q4".into(),
            catalog_id: Some("flux2-klein-4b-q4".into()),
            name: "FLUX.2 klein 4B".into(),
            kind: "image".into(),
            family: "flux2-klein-4b".into(),
            recipe_id: Some("flux2-klein-4b".into()),
            parts: serde_json::json!([{"role": "llm", "file": encoder.display().to_string()}]),
            size_bytes: 700,
            source: store::GenSource::Catalog,
        };
        store.insert_gen_model(klein).await.unwrap();
        let none = || None::<std::future::Ready<()>>;
        let rec = on_the_list(&store, &chat).await;
        remove_installed(&store, &rec, true, &models, none())
            .await
            .unwrap();
        assert!(encoder.exists(), "klein still uses it");
        assert!(store.get_model(rec.id).await.unwrap().is_none());

        // Once no picture or video model uses it, it goes with the chat model.
        store.delete_gen_model("flux2-klein-4b-q4").await.unwrap();
        let rec = on_the_list(&store, &chat).await;
        remove_installed(&store, &rec, true, &models, none())
            .await
            .unwrap();
        assert!(!encoder.exists());
    }

    /// 0.3.0 Voice: a voice model's file can be a chat download's file too, in the same repo
    /// folder. Delete with files of the chat model keeps it while the voice model is installed;
    /// once it is not, the file goes with the chat model.
    #[tokio::test]
    async fn deleting_a_chat_model_keeps_a_file_a_voice_model_uses() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("ggml-org").join("Kokoro-82M-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let shared = repo.join("Kokoro-82M-F32.gguf");
        std::fs::write(&shared, vec![0u8; 700]).unwrap();
        let chat = downloaded(1, &shared, None);
        let store = store::Store::open_in_memory().unwrap();
        let file = |path: &str| store::VoiceFile {
            path: path.to_owned(),
            size: 700,
            sha256: "a".repeat(64),
            local: false,
        };
        store
            .insert_voice_model(crate::voice::models::tests::row(
                "catalog:kokoro-82m-f32",
                file("ggml-org/Kokoro-82M-GGUF/Kokoro-82M-F32.gguf"),
                file("ggml-org/Kokoro-82M-GGUF/mmproj-Kokoro-82M-F16.gguf"),
            ))
            .await
            .unwrap();
        let none = || None::<std::future::Ready<()>>;
        let rec = on_the_list(&store, &chat).await;
        remove_installed(&store, &rec, true, &models, none())
            .await
            .unwrap();
        assert!(shared.exists(), "the voice model still uses it");
        assert!(store.get_model(rec.id).await.unwrap().is_none());

        store
            .delete_voice_model("catalog:kokoro-82m-f32")
            .await
            .unwrap();
        let rec = on_the_list(&store, &chat).await;
        remove_installed(&store, &rec, true, &models, none())
            .await
            .unwrap();
        assert!(!shared.exists());
    }

    /// Two quants of one repository share the image file the first one's download brought:
    /// deleted one after the other, the last takes the image file along. Before, it stayed on
    /// disk for good, with nothing listing it.
    #[tokio::test]
    async fn the_last_model_that_uses_a_downloaded_image_file_takes_it_along() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("example-quants/Sample-7B-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let (q4, q8) = (repo.join("S-Q4_K_M.gguf"), repo.join("S-Q8_0.gguf"));
        let image = repo.join("mmproj-S-F16.gguf");
        for f in [&q4, &q8, &image] {
            std::fs::write(f, b"gguf").unwrap();
        }
        let store = store::Store::open_in_memory().unwrap();
        let none = || None::<std::future::Ready<()>>;
        let first = on_the_list(&store, &downloaded(0, &q4, Some(image.as_path()))).await;
        let second = on_the_list(&store, &found_image(0, &q8, &image)).await;
        remove_installed(&store, &first, true, &models, none())
            .await
            .unwrap();
        assert!(image.exists() && !q4.exists());
        let second = store.get_model(second.id).await.unwrap().unwrap();
        remove_installed(&store, &second, true, &models, none())
            .await
            .unwrap();
        assert!(!image.exists() && !q8.exists());

        // A second image file downloaded for one model: Delete removes both.
        let other = repo.join("mmproj-S-BF16.gguf");
        for f in [&q4, &image, &other] {
            std::fs::write(f, b"gguf").unwrap();
        }
        let rec = on_the_list(&store, &downloaded(0, &q4, Some(image.as_path()))).await;
        note_downloaded_image(&store, &rec.path, &other)
            .await
            .unwrap();
        note_downloaded_image(&store, &rec.path, &other)
            .await
            .unwrap();
        let rec = store.get_model(rec.id).await.unwrap().unwrap();
        assert_eq!(
            removal_plan(&rec, &models, &[]).delete,
            vec![q4, other, image]
        );
    }

    /// A file that could not be deleted is named, instead of leaving it on disk without a word.
    /// One that is gone already is no failure.
    #[tokio::test]
    async fn delete_names_a_file_it_could_not_remove() {
        let held = PathBuf::from("/m/a/Held.gguf");
        let files = [held.clone(), "/m/a/Gone.gguf".into(), "/m/a/Ok.gguf".into()];
        let stayed = remove_files(&files, |f| {
            if f.ends_with("Held.gguf") {
                Err(std::io::ErrorKind::PermissionDenied.into())
            } else if f.ends_with("Gone.gguf") {
                Err(std::io::ErrorKind::NotFound.into())
            } else {
                Ok(())
            }
        })
        .await;
        assert_eq!(stayed, vec![held.clone()]);
        assert_eq!(
            delete_note(&Removal::default(), &stayed).as_deref(),
            Some(
                "Removed from the list, but this file could not be deleted: /m/a/Held.gguf. Another app may be using it. Close it, then delete it yourself."
            )
        );
        let outside = Removal {
            outside: vec!["/old/B.gguf".into()],
            ..Removal::default()
        };
        assert!(delete_note(&outside, &stayed).unwrap().ends_with(
            "delete it yourself. Its file is outside the models folder, so it was left where it is."
        ));
        assert_eq!(delete_note(&outside, &[]), kept_note(&outside));
        assert_eq!(delete_note(&Removal::default(), &[]), None);
    }

    /// Any part of a split model imports the model: its first part, with the size of all of
    /// them. One with parts missing could never load, so it is refused.
    #[test]
    fn any_part_of_a_split_model_imports_the_whole_model() {
        let root = scratch();
        let part = |n: u32| root.0.join(format!("Big-Q4-0000{n}-of-00003.gguf"));
        for n in 1..=3u32 {
            std::fs::write(part(n), vec![0u8; 10 * n as usize]).unwrap();
        }
        assert_eq!(import_target(&part(1)).unwrap(), (part(1), 60));
        assert_eq!(import_target(&part(2)).unwrap(), (part(1), 60));
        std::fs::remove_file(part(1)).unwrap();
        let e = import_target(&part(2)).unwrap_err();
        assert_eq!(e.code, "model_missing");
        assert_eq!(
            e.message,
            "This model is split into 3 files, and 1 of them is not in this folder."
        );
        let whole = root.0.join("Whole.gguf");
        std::fs::write(&whole, vec![0u8; 7]).unwrap();
        assert_eq!(import_target(&whole).unwrap(), (whole, 7));
        assert_eq!(
            import_target(&root.0.join("No.gguf")).unwrap_err().code,
            "model_missing"
        );
    }

    /// The measured speed of a split model is saved under its first part's size, not under the
    /// total its row keeps: Installed looks it up the same way.
    #[test]
    fn a_split_models_speed_is_looked_up_by_its_first_part() {
        let root = scratch();
        let first = root.0.join("Big-Q4-00001-of-00002.gguf");
        std::fs::write(&first, vec![0u8; 12]).unwrap();
        let mut rec = downloaded(1, &first, None);
        rec.size_bytes = 40;
        assert_eq!(
            Some(speed_key(&rec)),
            crate::load_settings::file_identity(&first)
        );
        assert_eq!(speed_key(&rec).1, 12);
        std::fs::remove_file(&first).unwrap();
        assert_eq!(speed_key(&rec), (rec.file_name.clone(), 40));
    }

    /// A repository's page knows its file is installed after "Change folder", and in a place of
    /// its own (`@<commit>`), as Compare does.
    #[test]
    fn the_page_knows_an_installed_file_wherever_it_is() {
        let repo = "example-quants/Sample-7B-GGUF";
        let v = models::Variant {
            label: "Q4_K_M".into(),
            files: vec![models::RepoFile {
                path: "S-Q4_K_M.gguf".into(),
                size: 1,
                sha256: Some("ab".repeat(32)),
            }],
            total_size: 1,
            bits: None,
        };
        let root = scratch();
        let now = &root.0.join("new");
        let put = |path: PathBuf| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"x").unwrap();
            path
        };
        let at = |path: &Path, sha: Option<String>, file: Option<&str>| {
            let mut rec = with_summary(
                1,
                path,
                StoredSummary {
                    repo_file: file.map(str::to_owned),
                    ..Default::default()
                },
            );
            rec.sha256 = sha;
            [compare::Installed::from_record(&rec)]
        };
        let folder = root.0.join("old").join("example-quants/Sample-7B-GGUF");
        let old = &put(folder.join("S-Q4_K_M.gguf"));
        let same = Some("ab".repeat(32));
        assert!(variant_installed(
            &at(old, same.clone(), None),
            now,
            repo,
            &v
        ));
        let own = &put(now.join("example-quants/Sample-7B-GGUF/@0123/S-Q4_K_M.gguf"));
        let known = at(own, None, Some("S-Q4_K_M.gguf"));
        assert!(variant_installed(&known, now, repo, &v));
        // Another revision of the file elsewhere is another file.
        let another = at(old, Some("cd".repeat(32)), Some("S-Q4_K_M.gguf"));
        assert!(!variant_installed(&another, now, repo, &v));
        // At its place in the folder used now, as before.
        let dest = models::download::destination(now, repo, "S-Q4_K_M.gguf").unwrap();
        let here = at(&dest, Some("cd".repeat(32)), None);
        assert!(variant_installed(&here, now, repo, &v));
        assert!(!variant_installed(&[], now, repo, &v));
        // Its file gone from the old folder, it can be downloaded again; another row's file
        // for it still counts.
        std::fs::remove_file(old).unwrap();
        let [gone] = at(old, same, None);
        assert!(!variant_installed(
            std::slice::from_ref(&gone),
            now,
            repo,
            &v
        ));
        let [kept] = known;
        assert!(variant_installed(&[gone, kept], now, repo, &v));
    }

    /// A keychain that refuses to remove the token says so: it is still saved and still sent.
    #[test]
    fn a_token_the_keychain_keeps_is_not_reported_as_removed() {
        use store::secrets::{SecretError, SecretStore};
        struct Locked;
        impl SecretStore for Locked {
            fn get(&self, _: &str) -> Result<Option<String>, SecretError> {
                Ok(Some("hf_x".into()))
            }
            fn set(&self, _: &str, _: &str) -> Result<(), SecretError> {
                Ok(())
            }
            fn delete(&self, _: &str) -> Result<(), SecretError> {
                Err(SecretError::TooLong("locked".into()))
            }
        }
        assert_eq!(clear_token(&Locked).unwrap_err().code, "keychain");
        assert!(clear_token(&store::MemorySecretStore::new()).is_ok());
    }

    async fn on_the_list(store: &store::Store, rec: &store::ModelRecord) -> store::ModelRecord {
        store
            .upsert_model(ModelInput {
                path: rec.path.clone(),
                repo: rec.repo.clone(),
                file_name: rec.file_name.clone(),
                size_bytes: rec.size_bytes,
                sha256: rec.sha256.clone(),
                gguf_summary: rec.gguf_summary.clone(),
                source: rec.source,
            })
            .await
            .unwrap();
        store.model_by_path(&rec.path).await.unwrap().unwrap()
    }

    /// 0.0.7 (P6): a model always leaves the list. Its files go only after the model was
    /// unloaded; a model whose file is gone, or in a folder used before "Change folder", is
    /// taken off the list (before, Delete refused, after it had unloaded the model).
    #[tokio::test]
    async fn a_model_always_leaves_the_list_and_is_unloaded_before_its_files_go() {
        let root = scratch();
        let models = root.0.join("models");
        let repo = models.join("example-quants/Sample-7B-GGUF");
        std::fs::create_dir_all(&repo).unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let none = || None::<std::future::Ready<()>>;

        // Its file is gone.
        let gone = on_the_list(&store, &downloaded(0, &repo.join("Gone.gguf"), None)).await;
        assert_eq!(
            remove_installed(&store, &gone, true, &models, none())
                .await
                .unwrap(),
            None
        );
        assert!(store.get_model(gone.id).await.unwrap().is_none());

        // In an old folder: kept there, and said so.
        let old = root.0.join("old-models");
        std::fs::create_dir_all(&old).unwrap();
        let away_file = old.join("Old-Q4_K_M.gguf");
        std::fs::write(&away_file, b"gguf").unwrap();
        let away = on_the_list(&store, &downloaded(0, &away_file, None)).await;
        let note = remove_installed(&store, &away, true, &models, none())
            .await
            .unwrap();
        assert!(note.unwrap().contains("outside the models folder"));
        assert!(away_file.exists());
        assert!(store.get_model(away.id).await.unwrap().is_none());

        // Loaded: unloaded while its files are still there, then they go.
        let model = repo.join("Sample-7B-Q4_K_M.gguf");
        std::fs::write(&model, b"gguf").unwrap();
        let loaded = on_the_list(&store, &downloaded(0, &model, None)).await;
        let there_at_unload = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let seen = there_at_unload.clone();
        let file = model.clone();
        let unload = async move {
            seen.store(file.exists(), std::sync::atomic::Ordering::SeqCst);
        };
        remove_installed(&store, &loaded, true, &models, Some(unload))
            .await
            .unwrap();
        assert!(there_at_unload.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!model.exists());
        assert!(store.get_model(loaded.id).await.unwrap().is_none());
    }
}
