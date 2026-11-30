### Task V1: Voice text and WAV code

**Spec:** design 6.5 and 6.9. No I/O, no engine.

**Files:**
- Create: `crates/voice/Cargo.toml`, `crates/voice/src/lib.rs`, `crates/voice/src/text.rs`, `crates/voice/src/wav.rs`. Modify: the root `Cargo.toml` (workspace member, and `voice = { path = "crates/voice" }` in the workspace dependencies the way the other crates are listed), `Cargo.lock` (by cargo).

**Interfaces (produces):**
```rust
// text.rs
pub const MAX_PIECE_CHARS: usize = 300;
pub struct Piece { pub text: String, pub voice: Option<usize> /* index into `names` */, pub ends_paragraph: bool }
pub struct Split { pub pieces: Vec<Piece>, pub unknown_names: Vec<String> }
/// `names`: the person's voice names; empty when the model does not clone (then "Name:" lines are plain text).
pub fn split(text: &str, names: &[&str]) -> Split;
// wav.rs
pub const SOFTWARE: &str = "harnessUI";
pub const AI_COMMENT: &str = "Made with an AI voice";
pub struct Pcm { pub rate: u32, pub samples: Vec<i16> }           // mono
pub enum WavError { NotWav, Unsupported(&'static str), Truncated }
pub fn parse(bytes: &[u8]) -> Result<Pcm, WavError>;               // 16-bit PCM, 1 or 2 channels (2 are averaged); tolerates a data size of 0xFFFFFFFF
pub fn write(pcm: &Pcm) -> Vec<u8>;                                // RIFF/WAVE, fmt, LIST/INFO (ISFT = SOFTWARE, ICMT = AI_COMMENT), data
pub fn label(bytes: &[u8]) -> Option<(String, String)>;            // (ISFT, ICMT) of a WAV
pub fn silence(rate: u32, seconds: f32) -> Vec<i16>;
pub const SENTENCE_GAP: f32 = 0.25; pub const PARAGRAPH_GAP: f32 = 0.6;
pub fn join(pieces: &[(Pcm, bool /* ends a paragraph */)]) -> Result<Pcm, WavError>;  // all pieces must share one rate
```

**Rules for `split`:** sentences end at `.`, `!`, `?`, `…` followed by whitespace or the end, and at line breaks; an empty line ends a paragraph. A piece is at most `MAX_PIECE_CHARS` characters (count `char`s): a longer sentence is cut at the last comma or semicolon before the limit, else at the last space, else at the limit. Short neighbouring sentences are **not** merged. A line that, after trimming, starts with one of `names` (case-insensitive) followed by `:` is spoken in that voice without the name; the voice holds until the end of that line only. `unknown_names` lists, once each, the names of lines shaped like `Name: words` (a name of 1 to 40 characters with no colon, starting with a letter) that match no voice, and only when at least one other line did match a voice. Whitespace-only text gives no pieces.

- [ ] **Step 1: failing tests** in each module: every rule above with exact inputs and outputs (for example `split("Hi. Mira: Where were you?\nBob: Here.", &["Mira"])` gives three pieces, the second with `voice: Some(0)` and text `Where were you?`, the third with text `Bob: Here.`, and `unknown_names == ["Bob"]`); a 700-character sentence without commas; Unicode text; `write` then `parse` round-trips samples and rate; `label(write(..))` is `("harnessUI", "Made with an AI voice")`; chunk sizes are even-padded; `join` puts 0.25 s and 0.6 s of zeros between pieces and refuses mixed rates; `parse` of a real file: `/home/user/harnessUI/.cache/models/voice/` holds no WAV, so build fixtures in the test.
- [ ] **Step 2: the code.** No dependency.
- [ ] **Step 3: checks and commit** (`cargo test -p voice`, clippy, fmt).

