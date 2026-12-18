//! Data sent to the webview. Field names are camelCase and match `src/lib/types.ts`.
//!
//! Organized by domain so callers and agents can locate contracts without scanning
//! a single monolithic file:
//! - [`chat`]: chats, messages, tool calls, summaries, and reply changes
//! - [`runtime`]: local engine status, devices, settings, providers, and diagnostics
//! - [`compare`]: model comparison, catalog entries, and memory placement
//! - [`studio_runs`]: Studio generation runs, limits, media models, and engine status
//! - [`studio_models`]: local Studio models, LoRAs, hardware strip, and setup plans

mod chat;
mod compare;
mod runtime;
mod studio_models;
mod studio_runs;

pub use chat::*;
pub use compare::*;
pub use runtime::*;
pub use studio_models::*;
pub use studio_runs::*;

#[cfg(test)]
mod tests;
