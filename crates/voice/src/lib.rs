//! Voice's own code that needs no network and no engine (0.3.0;
//! `docs/dev/0.3.0/voice-design.md` sections 6.4, 6.5 and 6.9).
//!
//! - [`text`]: a clip's text cut into the pieces the voice engine speaks, one request each,
//!   with the voice of each "Name:" line.
//! - [`wav`]: the sound the engine gives back, read, joined with silence between the pieces
//!   and written as a WAV file that carries the AI label.
//! - [`decode`]: a person's recording (MP3, WAV, FLAC, Ogg Vorbis or M4A) read into sound in
//!   one channel at 24 kHz.
//! - [`mod@reference`]: the clearest speech in those recordings, found and joined into the
//!   short reference recording a voice is made from, and the statement a person agrees to
//!   first.
//!
//! Every function but one takes text, bytes or samples and gives text, bytes or samples
//! back. [`decode::decode_file`] is the one that reads a file. Nothing writes a file, opens
//! a connection or starts a process. The two dependencies are Symphonia, which reads sound
//! files, and rubato, which changes a sound's rate.

#![warn(missing_docs)]

pub mod decode;
pub mod reference;
pub mod text;
pub mod wav;
