//! The llama.cpp runtime: the pinned build, backends, probing, launch and lifecycle
//! (ARCHITECTURE.md 7).
//!
//! Every assumption about llama-server's command line, log lines, managed-child protocol
//! and HTTP fields lives in this module, so a bump of the pin in `llama.lock.json` has one
//! place to re-check (ARCHITECTURE.md 7.1, "No interface guarantee").

pub mod asr;
pub mod asr_live;
pub mod backend;
pub mod chat_formats;
pub mod devices;
pub mod embed;
pub mod failure;
pub mod fit_params;
pub mod launch;
pub mod lock;
pub mod props;
pub mod protocol;
pub mod rpc;
pub mod server;
pub mod stage;
pub mod tts;

/// Crate-visible, not private: the Studio engine's runner (`crate::sd`) reads `sd-cli` with
/// `LineReader::splitting_cr`.
pub(crate) mod lines;
