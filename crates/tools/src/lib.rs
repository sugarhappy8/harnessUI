//! Built-in tool servers. See ARCHITECTURE.md sections 5 and 9.3.
//!
//! Each server implements `mcp_host::BuiltinServer`: `describe` turns arguments into a
//! policy action with a preview (no side effects) and `call` runs the approved action,
//! re-checking it immediately before any side effect.

pub mod chapters;
pub mod checkpoint;
pub mod docx;
pub mod errors;
pub mod files;
pub mod git;
mod git_fallback;
mod git_worker;
pub mod pdf;
pub mod shorten;
mod skill_guard;
pub mod skills;
pub mod symbols;
pub mod terminal;

pub use checkpoint::Checkpoints;
pub use files::{Disposal, FilesServer};
pub use git::{GitBackend, GitConfig, GitServer, TokenSource};
pub use skills::{Skill, SkillsServer};
pub use terminal::{
    ConfinementCheck, TerminalConfig, TerminalConfinement, TerminalServer, TerminalShell,
    UNCONFINED_SWITCH_NAME, process_env,
};
