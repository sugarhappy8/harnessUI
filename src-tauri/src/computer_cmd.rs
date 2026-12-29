//! Computer use in the app (ARCHITECTURE.md 9.3 "Computer use", 13.3, D7): the native
//! server on Windows and macOS, the indicator while it acts, per-model coordinate
//! profiles, the macOS permission checks, and Stop.
//!
//! The tools are offered for every model that can see images, with nothing to set up: how
//! the model writes screen positions is worked out from its name
//! ([`computer::auto_profile`]), and the user can choose another convention per model in
//! Settings → Computer use (9.3, "Model conventions"). What keeps computer use safe is
//! unchanged and is not here: the tools are off in a chat until the user switches them on,
//! every kind of input asks per application, and the indicator and the stop hotkey must
//! be working before any input is sent.
//!
//! While computer use acts, the main window steps aside (0.0.7, [`aside`]).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

mod aside;
pub use aside::{
    approval_needed, card_approved, handsfree_ended, handsfree_started, minimise_on_request,
    stop_requested, stopped, turn_ended, turn_started,
};

/// The computer server, when this OS has one.
#[derive(Default)]
pub struct ComputerHandle(pub Option<Arc<computer::ComputerServer>>);

/// Setting key prefix for a model's profile: `computerProfile:<model ref>`.
fn profile_key(model_ref: &str) -> String {
    format!("computerProfile:{model_ref}")
}

/// The convention the user chose for a model in Settings → Computer use. A model without
/// one runs with the automatic profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredProfile {
    pub profile: computer::ModelProfile,
    /// Older versions kept computer use off for a model until this was ticked, so a
    /// profile stored with `false` was never in use (often the form's untouched default)
    /// and does not count as a choice. Every save now writes `true`; a missing field is a
    /// choice too.
    #[serde(default = "yes")]
    pub confirmed: bool,
}

fn yes() -> bool {
    true
}

/// The profile computer use runs with for a model, and where it came from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChosenProfile {
    pub profile: computer::ModelProfile,
    /// The user chose it in Settings; otherwise it is the automatic one.
    pub by_user: bool,
    /// What the model's name says, whether or not it is in use.
    pub auto: computer::AutoProfile,
}

/// [0.6.5 E9.2] Map a catalog click convention to the computer crate's coordinate convention.
pub(crate) fn map_catalog_convention(c: models::catalog::ClickConvention) -> computer::Convention {
    match c {
        models::catalog::ClickConvention::Pixels => computer::Convention::Pixels,
        models::catalog::ClickConvention::Grid1000 => computer::Convention::Grid1000,
        models::catalog::ClickConvention::Box1000 => computer::Convention::Box1000,
        models::catalog::ClickConvention::Box1000Yx => computer::Convention::Box1000Yx,
    }
}

/// The user's saved choice when there is one, else the catalog's grid, else the name rules.
fn choose(
    stored: Option<StoredProfile>,
    model_ref: &str,
    catalog: Option<computer::Convention>,
) -> ChosenProfile {
    let auto = computer::auto_profile_with(model_ref, catalog);
    match stored.filter(|s| s.confirmed) {
        Some(s) => ChosenProfile {
            profile: s.profile,
            by_user: true,
            auto,
        },
        None => ChosenProfile {
            profile: auto.profile,
            by_user: false,
            auto,
        },
    }
}

/// [0.6.5 E9.2] Look up the catalog's measured click convention for a `local:<path>` model.
/// Remote models have no catalog entry and return `None` (falling back to name rules).
async fn catalog_convention_for(
    store: &store::Store,
    model_ref: &str,
) -> Option<computer::Convention> {
    let path = model_ref.strip_prefix("local:")?;
    let rows = store.list_models().await.ok()?;
    let target = std::fs::canonicalize(path).ok();
    let row = rows.iter().find(|r| {
        r.path == path
            || target
                .as_ref()
                .is_some_and(|t| std::fs::canonicalize(&r.path).ok().as_ref() == Some(t))
    })?;
    let catalog = crate::hub::current_catalog_in_store(store).await;
    let rec = crate::hub::Installed::from_record(row);
    crate::hub::catalog_click_convention_of(&catalog, &rec).map(map_catalog_convention)
}

/// The profile for a model: every model has one.
pub async fn profile_for(state: &AppState, model_ref: &str) -> ChosenProfile {
    // A setting that cannot be read is treated as no choice.
    let stored = state
        .store
        .get_setting(&profile_key(model_ref))
        .await
        .ok()
        .flatten();
    let catalog = catalog_convention_for(&state.store, model_ref).await;
    choose(stored, model_ref, catalog)
}

/// Shown on the Computer group in the Tools panel for a model without vision. A local model
/// sees images only through its image file (0.0.7: say how to get one, for a model that has
/// one; most models have none, P2 review m7).
pub const NO_VISION: &str = "This model was loaded without an image file, so it can't see the screen. If it has one, download it in Models → Installed; otherwise pick a model with the vision badge.";

/// Why the computer tools cannot be offered for a chat's model, if they cannot.
///
/// One reason is left: the model cannot see the screenshots. That is known for the local
/// model that is loaded (`loaded_path`, `loaded_vision`); a local model that is not loaded
/// yet and a remote model may well be able to see, so they are not refused here. On an
/// OS without computer use the server is never registered, so there are no tools to mark.
pub fn unavailable_reason(
    model_ref: &str,
    loaded_path: Option<&str>,
    loaded_vision: bool,
) -> Option<&'static str> {
    let path = model_ref.strip_prefix("local:")?;
    (loaded_path == Some(path) && !loaded_vision).then_some(NO_VISION)
}

/// Runs closures on the app's main thread (enigo and AppKit need it).
#[cfg(any(target_os = "windows", target_os = "macos"))]
struct TauriMainThread(AppHandle);

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl computer::MainThread for TauriMainThread {
    fn run(&self, f: Box<dyn FnOnce() + Send>) {
        if let Err(e) = self.0.run_on_main_thread(f) {
            tracing::warn!("could not run on the main thread: {e}");
        }
    }
}

/// This process's descendants (the WebView2 processes on Windows), so input is never
/// sent to their windows.
#[cfg(windows)]
fn child_pids() -> Vec<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let me = std::process::id();
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    // SAFETY: a process snapshot read with the documented first/next loop; the handle is
    // closed afterwards.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return Vec::new();
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                pairs.push((entry.th32ProcessID, entry.th32ParentProcessID));
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    let mut out = Vec::new();
    let mut frontier = vec![me];
    while let Some(parent) = frontier.pop() {
        for &(pid, ppid) in &pairs {
            if ppid == parent && pid != me && !out.contains(&pid) {
                out.push(pid);
                frontier.push(pid);
            }
        }
    }
    out
}

#[cfg(not(windows))]
fn child_pids() -> Vec<u32> {
    Vec::new()
}

/// Protected app floating windows (the indicator Stop button and the Hands Free pill),
/// in global input coordinates (physical pixels on Windows, points on macOS): input there is
/// refused.
fn indicator_rects(app: &AppHandle) -> Vec<computer::Rect> {
    let mut rects = Vec::new();
    for label in [
        crate::overlay::INDICATOR_WINDOW,
        crate::handsfree::HANDSFREE_WINDOW,
    ] {
        let Some(w) = app.get_webview_window(label) else {
            continue;
        };
        if !w.is_visible().unwrap_or(false) {
            continue;
        }
        let (Ok(pos), Ok(size)) = (w.outer_position(), w.outer_size()) else {
            continue;
        };
        let scale = if cfg!(target_os = "macos") {
            w.scale_factor().unwrap_or(1.0)
        } else {
            1.0
        };
        rects.push(computer::Rect::new(
            f64::from(pos.x) / scale,
            f64::from(pos.y) / scale,
            f64::from(size.width) / scale,
            f64::from(size.height) / scale,
        ));
    }
    rects
}

/// The overlay's window number (macOS), which the injector must look through.
#[cfg(target_os = "macos")]
fn overlay_window_numbers(app: &AppHandle) -> Vec<u64> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    let Some(w) = app.get_webview_window(crate::OVERLAY_WINDOW) else {
        return Vec::new();
    };
    let Ok(ptr) = w.ns_window() else {
        return Vec::new();
    };
    if ptr.is_null() {
        return Vec::new();
    }
    // SAFETY: `ptr` is this app's live NSWindow; `windowNumber` is a read-only property
    // that may be read from any thread.
    let number: isize = unsafe { msg_send![ptr as *mut AnyObject, windowNumber] };
    u64::try_from(number).map(|n| vec![n]).unwrap_or_default()
}

/// Whether the overlay is on the active Space (macOS); asks the main thread, waits 1 s.
#[cfg(target_os = "macos")]
fn overlay_on_active_space(app: &AppHandle) -> Option<bool> {
    let w = app.get_webview_window(crate::OVERLAY_WINDOW)?;
    let addr = w.ns_window().ok()? as usize;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        // SAFETY: the overlay is one of this app's live NSWindows; this runs on the main thread.
        let on = unsafe { computer::window_is_on_active_space(addr as *mut std::ffi::c_void) };
        let _ = tx.send(on);
    })
    .ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(1))
        .ok()
        .flatten()
}

/// For a chat no turn has prepared ([`prepare_turn`] sets the real one): the profile of an
/// unknown model.
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
fn unprepared_profile() -> computer::ModelProfile {
    computer::auto_profile("").profile
}

/// Builds the native server (Windows and macOS); `None` elsewhere or when the platform
/// layer cannot start.
pub fn build(app: &AppHandle) -> Option<Arc<computer::ComputerServer>> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let rects_app = app.clone();
        #[allow(unused_mut)]
        let mut me = computer::SelfProcess::current(child_pids)
            .with_protected_rects(move || indicator_rects(&rects_app));
        #[cfg(target_os = "macos")]
        {
            let overlay_app = app.clone();
            me = me.with_click_through_windows(move || overlay_window_numbers(&overlay_app));
        }
        let ready_app = app.clone();
        let hf_ready_app = app.clone();
        let config = computer::ComputerConfig {
            default_profile: unprepared_profile(),
            ready_check: Some(Arc::new(move |monitor| {
                ready(&ready_app, monitor.map(|m| m.bounds))
            })),
            handsfree_ready_check: Some(Arc::new(move |_| handsfree_ready(&hf_ready_app))),
            step_aside: Some(step_aside(app)),
        };
        match computer::ComputerServer::native(Arc::new(TauriMainThread(app.clone())), me, config) {
            Ok(server) => Some(Arc::new(server)),
            Err(e) => {
                tracing::warn!("computer use is unavailable: {e}");
                None
            }
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, indicator_rects, child_pids);
        None
    }
}

/// How the main window steps aside before approved input it is in the way of (9.3,
/// "Stepping aside"): it minimises itself; [`aside`] brings it back.
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
fn step_aside(app: &AppHandle) -> computer::StepAside {
    let aside_app = app.clone();
    computer::StepAside {
        app_name: app
            .config()
            .product_name
            .clone()
            .unwrap_or_else(|| "harnessUI".into()),
        minimise: Arc::new(move |chat, cancel| aside::before_input(&aside_app, chat, cancel)),
        approved_on_card: Arc::new(aside::take_card_approval),
    }
}

/// Before every input action: the indicator is up, on the monitor with `bounds` when the action
/// is on one, and the stop hotkey works (9.3).
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
fn ready(app: &AppHandle, bounds: Option<computer::Rect>) -> Result<(), String> {
    if app.state::<crate::hotkey::Hotkey>().accelerator().is_none() {
        return Err("the stop hotkey is not registered, so computer use is off; choose a hotkey in Settings → Permissions".into());
    }
    if !crate::overlay::ensure_shown(app, bounds) {
        return Err("the \"AI is controlling this computer\" indicator could not be shown, so computer use is off".into());
    }
    #[cfg(target_os = "macos")]
    if overlay_on_active_space(app) == Some(false) {
        return Err("the \"AI is controlling this computer\" indicator is not visible on the current Space, so computer use is off".into());
    }
    Ok(())
}

/// Before every Hands Free input action: verify a Stop path is available (global Stop hotkey
/// or visible Hands Free pill with Stop button + Double-Esc) and (on macOS) the overlay is
/// visible on the active Space, without showing the classic `indicator` window.
#[cfg_attr(not(any(target_os = "windows", target_os = "macos")), allow(dead_code))]
fn handsfree_ready(app: &AppHandle) -> Result<(), String> {
    let hotkey_ok = app.state::<crate::hotkey::Hotkey>().accelerator().is_some();
    let pill_visible = app
        .get_webview_window(crate::handsfree::HANDSFREE_WINDOW)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if !hotkey_ok && !pill_visible {
        return Err("stop_hotkey_unavailable: the stop hotkey is not registered and the Hands Free pill is not visible; choose a hotkey in Settings → Permissions or open Hands Free".into());
    }
    #[cfg(target_os = "macos")]
    {
        let visible = app
            .get_webview_window(crate::OVERLAY_WINDOW)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !visible {
            let _ = crate::overlay::show_handsfree(app, None, crate::handsfree::HandsFreeMode::Act);
        }
        let visible_now = app
            .get_webview_window(crate::OVERLAY_WINDOW)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        if !visible_now || overlay_on_active_space(app) == Some(false) {
            return Err("the Hands Free overlay is not visible on the current Space, so Hands Free cannot act".into());
        }
    }
    Ok(())
}

/// Called when a turn starts: tells the server how the chat's model writes positions.
pub async fn prepare_turn(app: &AppHandle, chat_id: i64, model_ref: &str) {
    let Some(server) = app.state::<ComputerHandle>().0.clone() else {
        return;
    };
    let state = app.state::<AppState>();
    let chosen = profile_for(&state, model_ref).await;
    tracing::debug!(
        convention = ?chosen.profile.convention,
        by_user = chosen.by_user,
        family = ?chosen.auto.family,
        "computer use profile for this turn"
    );
    server.set_profile(chat_id, chosen.profile);
}

/// Called when a turn ends: hides the indicator and releases anything still held.
pub fn end_turn(app: &AppHandle) {
    if let Some(server) = app.state::<ComputerHandle>().0.clone() {
        server.release_all();
    }
    crate::overlay::hide(app);
}

/// Stop (hotkey, Stop button, indicator): releases every key and button the injector holds.
pub fn release_all(app: &AppHandle) {
    if let Some(handle) = app.try_state::<ComputerHandle>()
        && let Some(server) = handle.0.clone()
    {
        server.release_all();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComputerStatus {
    /// This OS has computer use and its platform layer started.
    pub available: bool,
    /// macOS: Screen Recording and Accessibility are granted (always true elsewhere).
    pub screen_recording: bool,
    pub accessibility: bool,
    pub screen_recording_url: &'static str,
    pub accessibility_url: &'static str,
    /// How the asked-about model writes positions (`None` when no model was named).
    pub profile: Option<ProfileStatus>,
}

/// A model's coordinate convention, for Settings → Computer use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileStatus {
    /// What computer use runs with for this model.
    pub convention: computer::Convention,
    /// It is the automatic pick; false when the user chose one.
    pub automatic: bool,
    /// What Automatic picks for this model.
    pub auto_convention: computer::Convention,
    /// The model's name was not recognised, so the automatic pick is a best guess.
    pub auto_guess: bool,
}

impl From<ChosenProfile> for ProfileStatus {
    fn from(c: ChosenProfile) -> Self {
        Self {
            convention: c.profile.convention,
            automatic: !c.by_user,
            auto_convention: c.auto.profile.convention,
            auto_guess: c.auto.is_guess(),
        }
    }
}

#[tauri::command]
pub async fn computer_status(
    app: AppHandle,
    state: State<'_, AppState>,
    model_ref: Option<String>,
) -> AppResult<ComputerStatus> {
    #[cfg(target_os = "macos")]
    let (screen_recording, accessibility) = (
        computer::screen_recording_granted(),
        computer::accessibility_granted(),
    );
    #[cfg(not(target_os = "macos"))]
    let (screen_recording, accessibility) = (true, true);
    let profile = match model_ref {
        Some(m) if !m.trim().is_empty() => Some(profile_for(&state, &m).await.into()),
        _ => None,
    };
    Ok(ComputerStatus {
        available: app.state::<ComputerHandle>().0.is_some(),
        screen_recording,
        accessibility,
        screen_recording_url: computer::MACOS_SCREEN_RECORDING_URL,
        accessibility_url: computer::MACOS_ACCESSIBILITY_URL,
        profile,
    })
}

/// Saves the convention the user chose for a model, or with no convention goes back to
/// Automatic (the choice is forgotten).
#[tauri::command]
pub async fn set_computer_profile(
    state: State<'_, AppState>,
    model_ref: String,
    convention: Option<computer::Convention>,
) -> AppResult<()> {
    if model_ref.trim().is_empty() {
        return Err(AppError::bad_request("No model is selected."));
    }
    let key = profile_key(&model_ref);
    match convention {
        Some(c) => {
            state
                .store
                .set_setting(&key, &chosen_by_user(&model_ref, c))
                .await?;
        }
        None => {
            state.store.delete_setting(&key).await?;
        }
    }
    Ok(())
}

/// What is saved when the user picks a convention for a model.
fn chosen_by_user(model_ref: &str, convention: computer::Convention) -> StoredProfile {
    StoredProfile {
        profile: computer::auto_profile(model_ref).with_convention(convention),
        confirmed: true,
    }
}

/// [0.6.5 E9.3] Refuse click tests when computer use is unavailable, the model is remote
/// without explicit user confirmation, or the model has no vision capability.
fn validate_click_test_gate(
    available: bool,
    model_ref: &str,
    confirmed_remote: bool,
    has_vision: Option<bool>,
) -> AppResult<()> {
    if !available {
        return Err(AppError::bad_request(
            "Computer use is not available on this system.",
        ));
    }
    if model_ref.trim().is_empty() {
        return Err(AppError::bad_request("No model is selected."));
    }
    if model_ref.starts_with("remote:") && !confirmed_remote {
        return Err(AppError::bad_request(
            "Confirm before sending test pictures to another service.",
        ));
    }
    if has_vision == Some(false) {
        return Err(AppError::bad_request(NO_VISION));
    }
    Ok(())
}

/// [0.6.5 E9.3] Runs one synthetic click-test round against `model` on `monitor` without
/// capturing the screen or sending any pointer input (no injector exists in this path).
async fn run_click_test_round(
    model: &crate::evals::harness::Model,
    monitor: &computer::MonitorInfo,
    resize_rule: computer::ResizeRule,
    seed: u64,
) -> AppResult<computer::ClickTestRound> {
    use base64::Engine;
    use futures_util::StreamExt;

    if !model.caps.vision {
        return Err(AppError::bad_request(NO_VISION));
    }
    let pic =
        computer::generate_ring_image(monitor, resize_rule, seed).map_err(AppError::internal)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&pic.png);
    let image = agent::ImageUrl::from_base64("image/png", &b64).map_err(AppError::internal)?;
    let def = computer::click_tool_def();

    let mut req = agent::ChatRequest::new(
        model.template.model.clone(),
        vec![agent::ChatMessage::user(vec![
            agent::ContentPart::text(computer::CLICK_TEST_PROMPT),
            agent::ContentPart::image(image),
        ])],
    );
    req.tools = vec![agent::ToolSpec::function(
        def.name,
        def.description,
        def.input_schema,
    )];
    req.tool_choice = Some(agent::ToolChoice::Auto);
    req.extra = model.template.extra.clone();
    // Only the click is wanted: a thinking model would spend the answer on its thoughts.
    if model.caps.local && model.caps.thinking {
        req.set_chat_template_kwarg("enable_thinking", false.into());
    }
    // One that thinks all the same, or whose thinking is not known here, gets the room for it.
    req.max_tokens = Some(if model.caps.local && !model.caps.thinking {
        256
    } else {
        2048
    });

    let cancel = tokio_util::sync::CancellationToken::new();
    let stream = model
        .client
        .stream_chat(&req, cancel)
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    futures_util::pin_mut!(stream);
    let mut acc = agent::ToolCallAccumulator::new();
    while let Some(ev) = stream.next().await {
        match ev {
            Ok(agent::StreamEvent::Done) => break,
            Ok(ev) => acc.push(&ev),
            Err(e) => return Err(AppError::internal(e.to_string())),
        }
    }
    let coord = acc.finish().into_iter().next().and_then(|call| {
        let args = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(
            &call.call.function.arguments,
        )
        .ok()?;
        computer::parse_click_coord(&args)
    });
    Ok(computer::score_click_answer(
        coord.as_deref(),
        monitor,
        pic.image_size,
        &pic.ring,
    ))
}

/// [0.6.5 E9.3] Runs one round of Settings → Computer use → Test the clicks.
/// Generates a synthetic red-ring image in memory (never a screenshot), asks the model to
/// click it with no grid hint, scores the answer against all four conventions, and never
/// moves or clicks the mouse.
#[tauri::command]
pub async fn test_clicks(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    computer: State<'_, ComputerHandle>,
    model_ref: String,
    round: u32,
    confirmed_remote: bool,
) -> AppResult<computer::ClickTestRound> {
    crate::commands::only_main_window(window.label())?;
    validate_click_test_gate(computer.0.is_some(), &model_ref, confirmed_remote, None)?;
    let server = computer
        .0
        .as_ref()
        .ok_or_else(|| AppError::bad_request("Computer use is not available on this system."))?;
    let (model, _) = crate::evals::commands::model_for(&state, &model_ref).await?;
    validate_click_test_gate(true, &model_ref, confirmed_remote, Some(model.caps.vision))?;
    let monitor = server.primary_monitor().await.map_err(AppError::internal)?;
    let chosen = profile_for(&state, &model_ref).await;
    let seed = rand::random::<u64>() ^ u64::from(round).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    run_click_test_round(&model, &monitor, chosen.profile.resize, seed).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use computer::Convention;

    const TARS: &str =
        "local:/home/u/models/Mungert/UI-TARS-1.5-7B-GGUF/UI-TARS-1.5-7B-q4_k_m.gguf";
    const UNKNOWN: &str = "local:/home/u/models/someone/new-vision-model.gguf";

    /// The owner's decision of 2026-11-11: computer use needs no per-model setup. A model
    /// nobody set anything up for has a profile, picked from its name.
    #[test]
    fn every_model_has_a_profile_without_any_setup() {
        let known = choose(None, TARS, None);
        assert!(!known.by_user);
        assert_eq!(known.profile.convention, Convention::Pixels);
        assert_eq!(known.profile, computer::auto_profile(TARS).profile);
        assert!(!known.auto.is_guess());

        let guess = choose(None, UNKNOWN, None);
        assert!(!guess.by_user);
        assert_eq!(guess.profile.convention, Convention::Grid1000);
        assert!(guess.auto.is_guess());

        let remote = choose(None, "remote:3:qwen2.5-vl-7b", None);
        assert_eq!(remote.profile.convention, Convention::Pixels);
    }

    /// Profiles saved by older versions are still read, and one counts whether or not its
    /// confirmation box was ticked: saving it was the user's choice.
    #[test]
    fn a_profile_saved_by_an_older_version_counts_only_if_it_was_in_use() {
        let old = |confirmed: &str| -> StoredProfile {
            serde_json::from_str(&format!(
                r#"{{"profile":{{"convention":"box1000","resize":{{"type":"smart","align":28,"minPixels":6272,"maxPixels":3211264,"longestEdge":0,"roundHalfEven":true}}}},"confirmed":{confirmed}}}"#
            ))
            .unwrap()
        };
        // Ticked in the old version: the user's choice, used as stored.
        let chosen = choose(Some(old("true")), TARS, None);
        assert!(chosen.by_user);
        assert_eq!(chosen.profile.convention, Convention::Box1000);
        assert_eq!(
            chosen.profile.resize,
            computer::ResizeRule::Smart(computer::SmartResize::qwen2_vl(8, 4096))
        );
        // What Automatic would pick is still reported next to it.
        assert_eq!(chosen.auto.profile.convention, Convention::Pixels);
        // Never ticked: it was not in use (often the form's untouched default), so the
        // automatic profile applies.
        let chosen = choose(Some(old("false")), TARS, None);
        assert!(!chosen.by_user);
        assert_eq!(chosen.profile.convention, Convention::Pixels);
        // The field may be missing altogether: that is a choice.
        let bare: StoredProfile = serde_json::from_str(
            r#"{"profile":{"convention":"grid1000","resize":{"type":"original"}}}"#,
        )
        .unwrap();
        let chosen = choose(Some(bare), TARS, None);
        assert!(chosen.by_user);
        assert_eq!(chosen.profile.convention, Convention::Grid1000);
    }

    #[test]
    fn what_settings_shows_for_a_model() {
        assert_eq!(
            ProfileStatus::from(choose(None, TARS, None)),
            ProfileStatus {
                convention: Convention::Pixels,
                automatic: true,
                auto_convention: Convention::Pixels,
                auto_guess: false,
            }
        );
        assert_eq!(
            ProfileStatus::from(choose(None, UNKNOWN, None)),
            ProfileStatus {
                convention: Convention::Grid1000,
                automatic: true,
                auto_convention: Convention::Grid1000,
                auto_guess: true,
            }
        );
        // The user's choice, as `set_computer_profile` saves it and a later read finds it.
        let saved = serde_json::to_string(&chosen_by_user(UNKNOWN, Convention::Pixels)).unwrap();
        let read: StoredProfile = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            read.profile,
            computer::auto_profile(UNKNOWN).with_convention(Convention::Pixels)
        );
        assert_eq!(
            ProfileStatus::from(choose(Some(read), UNKNOWN, None)),
            ProfileStatus {
                convention: Convention::Pixels,
                automatic: false,
                auto_convention: Convention::Grid1000,
                auto_guess: true,
            }
        );
        // An older version reading the saved choice still finds it confirmed.
        assert!(saved.contains(r#""confirmed":true"#), "{saved}");
        // The frontend's field names.
        let json = serde_json::to_value(ProfileStatus::from(choose(None, UNKNOWN, None))).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "convention": "grid1000",
                "automatic": true,
                "autoConvention": "grid1000",
                "autoGuess": true,
            })
        );
    }

    /// The one reason left for the Computer group to be unavailable: the loaded local
    /// model cannot see. There is no "set it up first" any more.
    #[test]
    fn the_tools_are_unavailable_only_for_a_model_that_cannot_see() {
        let path = "/home/u/models/someone/text-only.gguf";
        let local = format!("local:{path}");
        // Loaded, without vision.
        assert_eq!(
            unavailable_reason(&local, Some(path), false),
            Some(NO_VISION)
        );
        // Loaded with vision: available, with no profile saved by anyone.
        assert_eq!(unavailable_reason(&local, Some(path), true), None);
        // Not loaded yet, or another model is loaded: it may be able to see.
        assert_eq!(unavailable_reason(&local, None, false), None);
        assert_eq!(unavailable_reason(&local, Some("/other.gguf"), false), None);
        // Remote models are not refused here.
        assert_eq!(
            unavailable_reason("remote:3:some-model", Some(path), false),
            None
        );
        assert_eq!(unavailable_reason("remote:3:some-model", None, false), None);
        assert_eq!(
            NO_VISION,
            "This model was loaded without an image file, so it can't see the screen. If it has one, download it in Models → Installed; otherwise pick a model with the vision badge."
        );
    }

    /// [0.6.5 E9.2] Priority order: user choice > catalog > name rules > guess.
    #[test]
    fn a_users_choice_wins_over_the_catalog() {
        // Without a user choice, catalog beats the name rules and clears the guess flag.
        let from_cat = choose(None, UNKNOWN, Some(Convention::Box1000Yx));
        assert!(!from_cat.by_user);
        assert_eq!(from_cat.profile.convention, Convention::Box1000Yx);
        assert!(!from_cat.auto.is_guess());

        // With a user choice, the user's choice wins over the catalog while `auto` still
        // reports the catalog's grid.
        let user = chosen_by_user(UNKNOWN, Convention::Pixels);
        let chosen = choose(Some(user), UNKNOWN, Some(Convention::Box1000Yx));
        assert!(chosen.by_user);
        assert_eq!(chosen.profile.convention, Convention::Pixels);
        assert_eq!(chosen.auto.profile.convention, Convention::Box1000Yx);
        assert!(!chosen.auto.is_guess());
    }

    /// [0.6.5 E9.2] A remote model has no catalog entry and falls back to name rules.
    #[tokio::test]
    async fn a_remote_model_uses_the_name_rules() {
        let dir = tempfile::tempdir().unwrap();
        let store = store::Store::open(&dir.path().join("app.db"))
            .await
            .unwrap();
        assert_eq!(
            catalog_convention_for(&store, "remote:1:qwen2.5-vl-7b").await,
            None
        );
        let remote = choose(None, "remote:1:qwen2.5-vl-7b", None);
        assert_eq!(remote.profile.convention, Convention::Pixels);
        assert!(!remote.auto.is_guess());
    }

    /// [0.6.5 E9.3] Click test never sends input and never captures the screen; it runs
    /// purely against a synthetic image and returns scored hits from the model's tool call.
    #[tokio::test]
    async fn click_test_never_sends_input() {
        use crate::evals::testing::{Endpoint, Say, model};

        let mon = computer::MonitorInfo {
            id: 1,
            name: "Built-in Retina Display".into(),
            bounds: computer::Rect::new(0.0, 0.0, 1440.0, 900.0),
            pixels_per_unit: 2.0,
            ui_scale: 2.0,
            primary: true,
        };
        let seed = 42u64;
        let pic =
            computer::generate_ring_image(&mon, computer::ResizeRule::Original, seed).unwrap();
        let (fx, fy) = pic.ring.center_fraction;
        let gx = (fx * 1000.0).round();
        let gy = (fy * 1000.0).round();
        let endpoint = Endpoint::playing(vec![Say::Calls(vec![(
            computer::TOOL_CLICK.to_string(),
            serde_json::json!({ "coordinate": [gx, gy] }),
        )])])
        .await;
        let mut m = model(&endpoint);
        m.caps.vision = true;

        let res = run_click_test_round(&m, &mon, computer::ResizeRule::Original, seed)
            .await
            .unwrap();
        assert!(res.answered);
        assert!(res.hits.grid1000, "expected grid1000 hit: {res:?}");
        // Verify the request sent a PNG data URI and no grid instruction, and no injector ran.
        let reqs = endpoint.requests();
        assert_eq!(reqs.len(), 1);
        let req_text = reqs[0].to_string();
        assert!(req_text.contains("data:image/png;base64,"));
        assert!(req_text.contains(computer::CLICK_TEST_PROMPT));
    }

    /// A thinking model is asked not to think, and has the room when it does all the same: its
    /// thoughts would use up the few tokens of a click, and it would count as no answer.
    #[tokio::test]
    async fn a_thinking_model_has_room_to_answer_the_click_test() {
        use crate::evals::testing::{Endpoint, model};

        let mon = computer::MonitorInfo {
            id: 1,
            name: "Display 1".into(),
            bounds: computer::Rect::new(0.0, 0.0, 1280.0, 720.0),
            pixels_per_unit: 1.0,
            ui_scale: 1.0,
            primary: true,
        };
        let ask = async |local: bool, thinking: bool| {
            let endpoint = Endpoint::playing(vec![]).await;
            let mut m = model(&endpoint);
            m.caps.vision = true;
            m.caps.local = local;
            m.caps.thinking = thinking;
            run_click_test_round(&m, &mon, computer::ResizeRule::Original, 1)
                .await
                .unwrap();
            endpoint.requests().remove(0)
        };
        let thinks = ask(true, true).await;
        assert_eq!(thinks["chat_template_kwargs"]["enable_thinking"], false);
        assert_eq!(thinks["max_tokens"], 2048);
        let plain = ask(true, false).await;
        assert!(plain.get("chat_template_kwargs").is_none());
        assert_eq!(plain["max_tokens"], 256);
        // Another service's model: the template word means nothing to it.
        let remote = ask(false, true).await;
        assert!(remote.get("chat_template_kwargs").is_none());
        assert_eq!(remote["max_tokens"], 2048);
    }

    /// [0.6.5 E9.3] A model without vision is refused with `NO_VISION`.
    #[tokio::test]
    async fn a_model_without_vision_is_refused() {
        use crate::evals::testing::{Endpoint, model};

        let err = validate_click_test_gate(true, TARS, false, Some(false)).unwrap_err();
        assert_eq!(err.message, NO_VISION);

        let mon = computer::MonitorInfo {
            id: 1,
            name: "Display 1".into(),
            bounds: computer::Rect::new(0.0, 0.0, 1280.0, 720.0),
            pixels_per_unit: 1.0,
            ui_scale: 1.0,
            primary: true,
        };
        let endpoint = Endpoint::playing(vec![]).await;
        let mut m = model(&endpoint);
        m.caps.vision = false;
        let err = run_click_test_round(&m, &mon, computer::ResizeRule::Original, 1)
            .await
            .unwrap_err();
        assert_eq!(err.message, NO_VISION);
        assert!(endpoint.requests().is_empty());
    }

    /// [0.6.5 E9.3] A remote model is refused unless `confirmed_remote` is true.
    #[test]
    fn a_remote_model_is_refused_without_the_persons_word() {
        let err = validate_click_test_gate(true, "remote:2:gpt-4o", false, Some(true)).unwrap_err();
        assert!(
            err.message.contains("another service"),
            "unexpected refusal: {}",
            err.message
        );
        assert!(validate_click_test_gate(true, "remote:2:gpt-4o", true, Some(true)).is_ok());
        // Local models need no remote confirmation.
        assert!(validate_click_test_gate(true, TARS, false, Some(true)).is_ok());
    }
}
