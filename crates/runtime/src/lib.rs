//! Process creation and the llama.cpp runtime manager.
//!
//! This crate owns every child process the app starts (ARCHITECTURE.md 4.1) and the
//! lifecycle of `llama-server` (ARCHITECTURE.md 7):
//!
//! - [`spawn`](mod@spawn): the only module allowed to create processes. Every child lands in a Job
//!   Object with kill-on-close (Windows) or leads its own process group (Unix), starts with
//!   a scrubbed environment and never opens a console window.
//! - [`spawn_confine`]: what a confined child may change and whether it has the network
//!   (`sandbox-exec` with a deny-by-default profile on macOS; refused elsewhere), and the
//!   self-test [`confinement_available`].
//! - [`registry`]: a file of child PIDs used at the next launch to kill children that
//!   survived a crash of the previous run.
//! - [`reaper`]: the macOS crash-safety helper process (a no-op on Windows).
//! - [`llama`]: the pinned build ([`llama::lock`]), backend discovery and probing, launch
//!   arguments, the managed-child protocol, failure classification, `/props`, the
//!   server lifecycle with its restart and step-down policy, and speech from a voice model
//!   ([`llama::tts`]).
//! - [`sd`]: the pinned stable-diffusion.cpp build that makes Studio's local pictures and
//!   videos ([`sd::lock`]).
//!
//! The crate does not depend on Tauri, so all of this compiles and tests on any OS.

#![warn(missing_docs)]

pub mod llama;
pub mod packs;
pub mod reaper;
pub mod registry;
pub mod sd;
pub mod spawn;
pub mod spawn_confine;

pub use llama::asr::{AsrError, clean_transcript, transcribe};
pub use llama::backend::{
    Backend, BackendKind, BackendSource, RuntimeLayout, VULKAN_FALLBACK_DIR, VULKAN_RUNTIME_FILE,
    discover,
};
pub use llama::chat_formats::{BUILTIN_TEMPLATES, is_builtin_template};
pub use llama::devices::{
    Device, ProbeError, ProbeResult, backend_of, parse_list_devices, pick_device, probe,
    probe_with_env,
};
pub use llama::embed::{EMBED_BATCH_MAX, EmbedError, embed, rerank};
pub use llama::failure::{LoadFailure, classify, classify_load};
pub use llama::fit_params::{
    FIT_PARAMS_TIMEOUT, FitParamsError, MeasureConfig, MeasureLayers, build_measure_args,
    measurable, measure, parse_measure_output,
};
pub use llama::launch::{
    EmbedPooling, ExpertsOnCpu, FineLaunch, FlashAttn, GpuUse, LaunchConfig, MODEL_ALIAS, RpcSplit,
    ServerRole, Speculation, build_args, build_env, free_loopback_port, random_api_key,
};
pub use llama::lock::{LlamaLock, PackFile, PackSpec};
pub use llama::props::{Modalities, Props, TemplateCaps};
pub use llama::protocol::{
    ChildState, LogEvent, LogInfo, MemoryReport, MemoryRow, MemoryRowKind, parse_child_line,
    scan_log_line,
};
pub use llama::rpc::{
    RPC_READY_TIMEOUT, RpcServer, cache_bytes as rpc_cache_bytes, clear_cache as clear_rpc_cache,
    rpc_cache_dir, rpc_server_path, trim_cache as trim_rpc_cache,
};
pub use llama::server::{
    Candidate, RunningServer, ServerEvent, ServerState, StartError, StartSpec, Supervisor,
    SupervisorExit, start, step_down,
};
pub use llama::stage::LoadStage;
pub use llama::tts::{SpeechInfo, TtsError, TtsRequest, speak, speech_info};
pub use reaper::{ReaperClient, reaper_main};
pub use registry::{ChildRegistry, process_alive};
// `RunEvent` stays at `sd::RunEvent`: the root name would read as Tauri's `RunEvent` in the app.
pub use sd::args::SdJob;
pub use sd::engine::Engine;
pub use sd::failure::SdFailure;
pub use sd::progress::LocalProgress;
pub use sd::run::run_job;
pub use spawn::{
    EnvSpec, ManagedChild, SpawnSpec, StdioMode, command_wrap, resolve_program, spawn,
    try_command_wrap,
};
pub use spawn_confine::{Confinement, Network, Unavailable, confinement_available};
