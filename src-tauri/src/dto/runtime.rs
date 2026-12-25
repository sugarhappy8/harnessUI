//! Local runtime, backend, device, provider, and diagnostics DTOs.

use serde::{Deserialize, Serialize};
use store::ProviderId;

use super::chat::MessageDto;
use super::compare::Placement;
use crate::error::AppError;
use crate::load_settings::{ContextSource, GpuUse, ThinkingLimit};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeStateDto {
    Stopped,
    Starting,
    Ready,
    Stopping,
    Failed,
}

/// [0.6.5 D3.2] Why a local model was unloaded.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UnloadReasonDto {
    User,
    Idle { minutes: u32 },
}

/// [0.6.5 D6.2] Incremental messages appended after `after_id` on the current branch.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessagesAfterDto {
    pub messages: Vec<MessageDto>,
    pub parent_sibling_ids: Vec<store::MessageId>,
}

/// Live state of splitting a local chat model across two paired computers.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SplitStateDto {
    Connecting,
    Active,
    Fallback,
}

/// Why a model load fell back to this computer instead of splitting with a peer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SplitFallbackReasonDto {
    Unreachable,
    ModelLoaded,
    NotAllowed,
    NotSharing,
    EngineMismatch,
    Busy,
    Failed,
}

/// Auto-balanced split allocation status reported alongside [`RuntimeStatusDto`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SplitStatusDto {
    pub state: SplitStateDto,
    pub peer_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_percent: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_free_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_free_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_reason: Option<SplitFallbackReasonDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatusDto {
    pub state: RuntimeStateDto,
    pub backend: Option<String>,
    pub device: Option<String>,
    pub model_path: Option<String>,
    pub model_name: Option<String>,
    pub progress: Option<f32>,
    pub stage: Option<String>,
    pub n_ctx: Option<u32>,
    pub supports_tools: bool,
    /// The template accepts reasoning in earlier assistant messages.
    pub preserve_reasoning: bool,
    /// The model's chat template can think (from its GGUF header).
    pub thinking: bool,
    /// Tokens/s of the short generation timed after the load.
    pub speed_tps: Option<f64>,
    /// A GPU backend generated far below expectation ("loaded but slow", 7.4).
    pub slow: bool,
    pub vision: bool,
    pub offloaded_layers: Option<u32>,
    pub total_layers: Option<u32>,
    pub error: Option<AppError>,
    /// 0.3.0 (F7): after a failed load, why it failed as a typed value (`error` has the
    /// words), so the chat header can tell a failure that a second try cannot pass (a file
    /// the runner could not read, a kind it does not know) from one it may. `None` when
    /// nothing failed, and for a failure without a reason of this kind.
    pub load_failure: Option<runtime::LoadFailure>,
    /// 0.0.5: where the load is, as a typed value (the plain words are in
    /// `src/lib/words.ts`). `stage` above keeps the old text until the webview switches.
    pub load_stage: Option<runtime::LoadStage>,
    /// 0.0.5: what the current load had to change to start (step-downs and retries), in
    /// order. Empty when it loaded as asked. Kept after Ready, for the slow-state lines.
    pub adjustments: Vec<runtime::LoadStage>,
    /// 0.0.5: why the loaded context is the size it is, for the ready line (D1). `None`
    /// until WP1b's resolver fills it.
    pub ctx_source: Option<ContextSource>,
    /// 0.0.5: the loaded copy uses older settings than the ones saved now (D3: "Settings
    /// changed. Restart the model to use them.").
    pub settings_changed: bool,
    /// 0.0.5: a change of what is loaded waits for the model to be free (D3 "Restart when
    /// it ends"): a reload (`reload_local_model`), a load of another model
    /// (`load_local_model`) or an unload (`unload_model`), each called with `when_idle`.
    /// Shown as "Restarts when the reply ends · Cancel"; `cancel_pending_reload` cancels
    /// it. The status still describes the model loaded now.
    pub reload_waiting: bool,
    /// 0.1.0: a load waits while a local Studio job holds the graphics card ("Studio is
    /// using the graphics card. The chat model loads when it finishes · Stop Studio job").
    /// The status still describes the model loaded now (none, after Studio unloaded it).
    pub waiting_for_studio: bool,
    /// 0.0.5: the model the user unloaded (`unload_model`), for "Unloaded to free memory ·
    /// Load". Cleared by the next load and by any other unload (removing the model or its
    /// backend). `None` until WP1b sets it.
    pub unloaded_path: Option<String>,
    /// [0.6.5 D3.2] Why the model in `unloaded_path` was unloaded (`User` or `Idle { minutes }`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unload_reason: Option<UnloadReasonDto>,
    /// 0.0.6 item 6 (WP10d): where the loaded model went, from the ready line's memory
    /// report (`offload::placement_from_report`). `None` until the report arrives (about
    /// when the model is ready); cleared by each load and each retry.
    pub placement: Option<Placement>,
    /// Auto-balanced two-computer model split state while connecting, loading, ready, or after fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<SplitStatusDto>,
}

impl Default for RuntimeStatusDto {
    fn default() -> Self {
        Self {
            state: RuntimeStateDto::Stopped,
            backend: None,
            device: None,
            model_path: None,
            model_name: None,
            progress: None,
            stage: None,
            n_ctx: None,
            supports_tools: false,
            preserve_reasoning: false,
            thinking: false,
            speed_tps: None,
            slow: false,
            vision: false,
            offloaded_layers: None,
            total_layers: None,
            error: None,
            load_failure: None,
            load_stage: None,
            adjustments: Vec::new(),
            ctx_source: None,
            settings_changed: false,
            reload_waiting: false,
            waiting_for_studio: false,
            unloaded_path: None,
            unload_reason: None,
            placement: None,
            split: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDto {
    pub name: String,
    pub description: String,
    pub total_mib: u64,
    pub free_mib: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendDto {
    pub kind: String,
    pub source: String,
    pub build: String,
    pub available: bool,
    pub devices: Vec<DeviceDto>,
    pub error: Option<String>,
}

/// The defaults for all models (settings key `localModel`). 0.0.5 adds the fields after
/// `mmproj`, each `#[serde(default)]`, so the JSON saved by 0.0.4 still reads and the 0.0.4
/// command shape `{ctx, backend, device}` still works. One model's own choices are in
/// [`crate::load_settings::ModelLoadSettings`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelSettings {
    /// The context size in tokens. Kept as it is while `context_auto` is on, so turning
    /// Automatic off again shows the size chosen before.
    pub ctx: u32,
    /// None means Auto.
    pub backend: Option<String>,
    pub device: Option<String>,
    /// Image projector to load with the model. Set per load from the installed-model
    /// record, never stored in the global settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmproj: Option<String>,
    /// 0.0.5: "How much it can remember" is Automatic (D2b). Absent in 0.0.4 JSON, where
    /// it reads as false; the upgrade rule (stored ctx exactly 8,192 and no `contextAuto`
    /// key means Automatic) is WP1b's and needs the raw JSON to tell absent from false.
    #[serde(default)]
    pub context_auto: bool,
    /// 0.0.5: "Use the graphics card" (default All of it, the 0.0.4 behaviour).
    #[serde(default)]
    pub gpu: GpuUse,
    /// 0.0.5: "Save memory" (off by default).
    #[serde(default)]
    pub save_memory: bool,
    /// 0.0.5: "Keep the model in memory" (off by default).
    #[serde(default)]
    pub keep_in_memory: bool,
    /// 0.0.5: "How long it may think" (default: no limit, shown as "Default").
    #[serde(default)]
    pub thinking_limit: ThinkingLimit,
    /// 0.5.0 D1: "Faster replies" for every model that follows the defaults (off by default,
    /// and absent in JSON saved by 0.4.1, which reads as off). The defaults screen has no row
    /// for it: it is a per-model setting.
    #[serde(default)]
    pub faster_replies: bool,
    /// [0.6.5 D3.2] Unload the local chat model after this many quiet minutes (`0` = Never;
    /// allowed: 0, 5, 15, 30, 60).
    #[serde(default)]
    pub unload_after_minutes: u32,
    /// 0.0.5, response only: the size the upgrade rule kept (D2), on the one read that
    /// should show the one-time note under Defaults for all models ("Every model now uses
    /// the size you chose before (N tokens, about M words)…"). Never stored:
    /// `set_local_model_settings` drops it. WP1b fills it; until then always `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upgrade_note: Option<u32>,
}

impl Default for LocalModelSettings {
    fn default() -> Self {
        Self {
            ctx: 8192,
            backend: None,
            device: None,
            mmproj: None,
            context_auto: false,
            gpu: GpuUse::All,
            save_memory: false,
            keep_in_memory: false,
            thinking_limit: ThinkingLimit::NoLimit,
            faster_replies: false,
            unload_after_minutes: 0,
            upgrade_note: None,
        }
    }
}

/// What is using the local model right now (0.0.6 D3): chat turns, model checks and
/// benchmarks, and requests from other apps. The live counter is
/// [`crate::state::BusyCounter`]; this is a snapshot of it (`model_busy`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelBusy {
    /// Chat turns writing a reply.
    pub chat_turns: u32,
    /// Model checks and benchmarks running.
    pub model_checks: u32,
    /// Requests from other apps being answered (WP5a).
    pub other_apps: u32,
    /// [0.6.0 CN1.7] Requests from the owner's paired computers being answered.
    #[serde(default)]
    pub paired_computers: u32,
}

impl ModelBusy {
    /// Nothing is using the model.
    pub fn is_idle(&self) -> bool {
        self.chat_turns == 0
            && self.model_checks == 0
            && self.other_apps == 0
            && self.paired_computers == 0
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDto {
    pub id: ProviderId,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub has_api_key: bool,
    pub enabled: bool,
    /// [0.0.7 P5] The server is on the internet (not this computer or the local network).
    pub cloud: bool,
    /// [0.0.7 P5] The context size chosen for this endpoint; `None` is Automatic.
    pub context_length: Option<u32>,
    /// [0.6.0 CN1.8b] Managed by Settings → My computers; read-only in Settings → Endpoints.
    pub computer: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProvider {
    pub id: Option<ProviderId>,
    pub name: String,
    pub kind: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub clear_api_key: bool,
    /// [0.0.7 P5] The context size chosen for this endpoint; absent or `None` is Automatic.
    #[serde(default)]
    pub context_length: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOptionDto {
    #[serde(rename = "ref")]
    pub reference: String,
    pub label: String,
    pub source: String,
    pub context_length: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReportDto {
    pub text: String,
    pub saved_to: Option<String>,
}
