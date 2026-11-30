### Task V4: Talking to the engine, and a test against the real one

**Spec:** design 5 and 6.2. Maps: code map 5.1 to 5.3, 5.5 items 6 and 7, 10.1 (the bump list test), 10.3 (CI); engine facts 1 and 4.

**Files:**
- Create: `crates/runtime/src/llama/tts.rs`, `crates/runtime/tests/llama_voice.rs`, `scripts/fetch_test_voice.py` and `scripts/fetch_test_voice_test.py`. Modify: `crates/runtime/src/llama/mod.rs`, `crates/runtime/src/lib.rs` (re-exports), `crates/runtime/src/llama/launch.rs` only if a speech launch needs a field, `.github/workflows/ci.yml` (fetch step, cache path and key, the env vars on Linux and in the Windows and macOS job), `ARCHITECTURE.md` 7.1 (the bump list names the new test), and whatever `scripts/docs_test.py` pins about that list.

**Interfaces (produces):**
```rust
pub struct SpeechInfo { pub speaks: bool, pub voices: Vec<String> }
pub async fn speech_info(base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError>;   // GET /v1/models (output_modalities has "audio") and GET /props (voices, absent = empty)
pub struct TtsRequest { pub input: String, pub lang: Option<String>, pub voice: Option<String>, pub speaker_ref_wav: Option<Vec<u8>>, pub speaker_ref_text: Option<String>, pub seed: Option<i64>, pub n_predict: Option<i32> }
pub enum TtsError { Http { status: u16, message: String }, NotSpeech /* 501 */, Io(String), Cancelled }
pub async fn speak(base_url: &str, api_key: &str, request: &TtsRequest, timeout: Duration) -> Result<Vec<u8>, TtsError>;   // POST /tts, response_format "wav"; a reference goes as a multipart file part; dropping the future closes the connection
```

**Required behaviour:**
1. Requests go through `loopback_client_builder()` with the bearer key. The server's JSON error message is carried in `Http.message` (it is the engine's text, not the person's).
2. `scripts/fetch_test_voice.py DIR` fetches the two Soprano files pinned by revision, size and SHA-256 (engine facts 5.1), in the style of `scripts/fetch_test_model.py`, and prints the two paths as `TEST_VOICE_GGUF=...` and `TEST_VOICE_MMPROJ=...` lines; a file already there with the right hash is not fetched again.
3. `llama_voice.rs` reads `LLAMA_SERVER_BIN`, `TEST_VOICE_GGUF`, `TEST_VOICE_MMPROJ` and skips with a note when one is unset, like `llama_server.rs`. It starts the server **through `runtime::llama::server::start`** with a `LaunchConfig` whose `mmproj` is set, on the processor, and asserts: the start succeeds (if `server::start` refuses a speech server, fix the cause in the runtime crate and say what it was); `speech_info` says it speaks and has no voices; `speak("Hello, this is a test.")` returns bytes that `voice::wav::parse` reads as 32000 Hz with between 0.5 and 10 seconds of sound and non-silent samples; an empty `input` is `Http{400}`; a wrong key is `Http{401}`; the same server started **without** the mmproj gives `speaks == false` and `speak` gives `NotSpeech`. Add `voice` as a dev-dependency of `runtime` for the parse.
4. CI sets the two variables wherever it sets `TEST_GGUF`, and caches the files.

- [ ] **Step 1: the failing test** (run it locally with `LLAMA_SERVER_BIN=/home/user/harnessUI/.cache/llama-linux/llama-server TEST_VOICE_GGUF=/home/user/harnessUI/.cache/models/voice/Soprano-1.1-80M-Q8_0.gguf TEST_VOICE_MMPROJ=/home/user/harnessUI/.cache/models/voice/mmproj-Soprano-1.1-80M-F16.gguf cargo test -p runtime --test llama_voice`).
- [ ] **Step 2: the code.**
- [ ] **Step 3: checks and commit** (also `python3 -I scripts/fetch_test_voice_test.py` and `python3 -I scripts/docs_test.py`).

