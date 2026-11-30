### Task V8: Making a voice from audio

**Spec:** design 6.4 and 6.9. Maps: code map 10.2 (deny, notices), 4.6 (the spawn rule).

**Files:**
- Create: `crates/voice/src/{decode.rs, reference.rs}`, `src-tauri/src/voice/voices.rs`. Modify: `crates/voice/Cargo.toml` (`symphonia` with only the mp3, wav, flac, ogg and vorbis features, `rubato`), `Cargo.lock`, `THIRD-PARTY-NOTICES.md` (by `python3 scripts/notices.py`), `src-tauri/src/voice/{commands.rs, dto.rs, errors.rs}`, `src-tauri/src/lib.rs`, `src-tauri/commands.list`, `src-tauri/capabilities/main.json`.

**Interfaces (produces):**
```rust
// decode.rs
pub const REFERENCE_RATE: u32 = 24_000;
pub struct Decoded { pub samples: Vec<f32> /* mono, 24 kHz */, pub seconds: f64 }
pub enum DecodeError { Unreadable, TooShort, TooLong, TooBig }
pub fn decode_file(path: &Path) -> Result<Decoded, DecodeError>;   // at most 500 MB on disk, at most 30 minutes
// reference.rs
pub const MAX_REFERENCE_SECONDS: f64 = 20.0; pub const MIN_SPEECH_SECONDS: f64 = 10.0; pub const GAP_SECONDS: f64 = 0.2;
pub struct Part { pub file: usize, pub start: f64, pub end: f64 }
pub fn peaks(samples: &[f32], points: usize) -> Vec<f32>;
pub fn speech_seconds(samples: &[f32]) -> f64;
pub fn pick(files: &[&[f32]]) -> Vec<Part>;                         // the clearest stretches, at most MAX_REFERENCE_SECONDS in total
pub fn build(files: &[&[f32]], parts: &[Part]) -> Vec<i16>;         // joined with gaps, trimmed of silence at both ends, peak-normalised to -1 dBFS
pub const CONSENT_VERSION: u32 = 1;
pub const CONSENT_TEXT: &str = "This is my voice, or I have the speaker's permission to clone it. I won't use it to pretend to be someone or to deceive people.";
pub const CONSENT_WARNING: &str = "Cloning a public figure, or anyone who has not agreed, is not allowed.";
```
Commands: `voice_consent`, `voice_voices`, `voice_reference_analyze`, `voice_reference_preview`, `voice_create_voice`, `voice_rename_voice`, `voice_delete_voice`, `voice_voice_reference`.

**Required behaviour:**
1. `pick` scores 0.5-second windows by loudness, penalises silence and clipping (samples at or near full scale), and prefers long unbroken speech; it returns parts in time order, none shorter than 1 second. On a made-up signal (speech-like noise bursts between silences, one burst clipped) it picks the clean bursts and not the clipped one or the silence.
2. `voice_reference_analyze` decodes each path (off the async runtime's worker threads), returns a file's `error` in plain words when it cannot be read and goes on with the others, sets `problem` when the speech totals under 10 seconds, and returns `name` as the file's name only (never the folder).
3. `voice_create_voice` checks the name (1 to 40 characters, no colon, unique without regard to case), requires `consentVersion == CONSENT_VERSION`, builds the reference, writes `<Voice folder>/voices/<id>/reference.wav` (24 kHz mono 16-bit, with the AI label), and stores the row of design 6.4. The source files are hashed for the record; their paths and names are not stored.
4. Rename keeps the rules of the name. Delete removes the folder the app made and the row.
5. `cargo deny check` passes with the new crates, and the notices file is regenerated.

- [ ] **Step 1: failing tests:** decode a WAV, an MP3-free set built in the test (write a WAV and a FLAC-free fallback: test MP3, FLAC and OGG only if small fixtures can be made without a new dependency; otherwise test WAV fully and say so), resample 44.1 kHz stereo to 24 kHz mono within tolerance, the limits, `pick` and `build` on made-up audio, every name rule, consent missing, the stored row carries no path.
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (also `python3 scripts/notices.py --check` and, if `cargo-deny` is installed, `cargo deny check licenses`).

