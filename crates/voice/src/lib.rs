//! Voice's own code that needs no file, no network and no engine (0.3.0;
//! `docs/dev/0.3.0/voice-design.md` sections 6.5 and 6.9).
//!
//! - [`text`]: a clip's text cut into the pieces the voice engine speaks, one request each,
//!   with the voice of each "Name:" line.
//! - [`wav`]: the sound the engine gives back, read, joined with silence between the pieces
//!   and written as a WAV file that carries the AI label.
//!
//! Every function here takes text or bytes and gives text or bytes back. Nothing reads a
//! file, opens a connection or starts a process, and the crate has no dependency.

#![warn(missing_docs)]

pub mod text;
pub mod wav;
