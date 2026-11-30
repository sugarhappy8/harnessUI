# Task V4 report: talking to the engine, and a test against the real one

Status: **DONE_WITH_CONCERNS** (everything asked is built and green on Linux; the concerns are below, the first two matter for the next tasks).

- Worktree: `/home/user/hu-r5`, branch `wt/r5`
- BASE: `ab484afc03e5a9aa8ac9d59d2532f4de4774da23`
- HEAD: `a8c0520c369e64757abfee74d0c7fa3be41c3202`
- Working tree clean. Nothing pushed, amended or rebased.

Commits (BASE..HEAD, oldest first):

| Commit | What |
|---|---|
| `4f72424` | Add the speech client for llama-server to the runtime crate (`tts.rs`, `mod.rs`, `lib.rs`) |
| `4f26885` | Add a contract test that starts a small voice model in the real llama-server and makes it speak (`llama_voice.rs`, `crates/runtime/Cargo.toml`, `Cargo.lock`) |
| `48979c3` | Add the script that fetches the pinned test voice model, and fetch, cache and export it in CI (`fetch_test_voice.py`, its test, `ci.yml`) |
| `3f83b35` | Name the voice contract test and its model in the llama.cpp bump list (`ARCHITECTURE.md` 7.1 step 10, `docs_test.py`) |
| `f4d1722` | Give the voice contract test's sentence a fixed seed |
| `a8c0520` | Record how slow speech gets on a busy processor without a thread count |

## 1. Public items, as written

All in `crates/runtime/src/llama/tts.rs` (`runtime::llama::tts`), and re-exported at the crate root (`runtime::{SpeechInfo, TtsError, TtsRequest, speak, speech_info}`).

```rust
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpeechInfo { pub speaks: bool, pub voices: Vec<String> }

pub async fn speech_info(base_url: &str, api_key: &str) -> Result<SpeechInfo, TtsError>;

#[derive(Clone, Default, PartialEq, Eq)]          // Debug is written by hand, see below
pub struct TtsRequest {
    pub input: String,
    pub lang: Option<String>,
    pub voice: Option<String>,
    pub speaker_ref_wav: Option<Vec<u8>>,
    pub speaker_ref_text: Option<String>,
    pub seed: Option<i64>,
    pub n_predict: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TtsError {
    Http { status: u16, message: String },   // "llama-server answered HTTP {status}: {message}"
    NotSpeech,                               // "the model llama-server loaded cannot speak"
    Io(String),                              // "the request to llama-server failed: {0}"
    Cancelled,                               // "the request to llama-server was cancelled"
}

pub async fn speak(base_url: &str, api_key: &str, request: &TtsRequest, timeout: Duration)
    -> Result<Vec<u8>, TtsError>;
```

Behaviour a caller can rely on:

- **`speech_info`**: `GET /v1/models`, then `GET /props`, both with the bearer key, each with a 5 second limit (the same as the `/props` call of a start). `speaks` is true only when `data[0].architecture.output_modalities` contains `"audio"`; `/props` `modalities.audio` is never read. `voices` is `/props` → `voices` (strings only, empty names dropped); no `voices` key is an empty list, not an error. A wrong key is `Http { status: 401, message: "Invalid API Key" }`. A reply that is not JSON is `Io("unexpected JSON from /v1/models: …")`.
- **`speak`**: `POST {base_url}/tts`. Without a reference clip the body is JSON: `input`, `response_format: "wav"`, and only the optional fields that are `Some`. With `speaker_ref_wav` the body is `multipart/form-data`: the same fields as text parts (numbers as decimal text; the server gives them their types back), then the clip as the file part `speaker_ref` (file name `reference.wav`, type `audio/wav`). The multipart body is written by hand, as `crates/agent/src/media/multipart.rs` does, so no dependency or reqwest feature was added. Returns the reply's bytes as they came (the WAV file). `voice` together with a reference clip is not guarded: the server's 400 comes back.
- **Errors**: status 501 from `/tts` is `NotSpeech`. Any other non-2xx is `Http { status, message }`, where `message` is the server's JSON `error.message`; if the body is not that JSON, the body's own text; if it is empty, the status's name ("Found") or "no message". At most 600 characters, cut with `…`. A timeout is `Io("the request timed out")`. Other transport failures are `Io(<reqwest's error chain without the address>)`, for example `error sending request: client error (Connect): tcp connect error: Connection refused (os error 111)`.
- **`Cancelled`** is never returned by this module (no cancel token: the brief's signature has none). It exists for callers that drop the future. Dropping the future closes the connection; a unit test proves that on the client side.
- **Limits**: the sound reply is refused above 128 MiB (`Io("the reply is larger than 128 MiB")`), `/v1/models` and `/props` above 8 MiB, and only the first 64 KiB of an error reply are read.
- **`Debug` of `TtsRequest`** shows `input`, `speaker_ref_wav` and `speaker_ref_text` by size only (`input: <19 characters>`, `speaker_ref_wav: Some(<3 bytes>)`), so a logged request never carries what the person wrote or recorded.
- A new client is built for each call through `loopback_client_builder()` (no proxy, no redirects) with the timeout the caller passes.

## 2. The open question: does `server::start` accept a speech server as it is?

**Yes. Nothing was refused and nothing in `server.rs` or `launch.rs` was changed.**

- `/props` of a speech server (Soprano with its mmproj) has `default_generation_settings.n_ctx = 1024` (the `-c 2048` asked for is capped to the model's trained context), so the `n_ctx == 0` check in `parse_props` passes.
- `model_path` names the backbone file, so `same_model_file` passes.
- There is no chat-template probe in `start`; `/health` is 200.
- Evidence: in the red run (client not written yet) both tests got past `start` and failed only at `speech_info: Io("not written yet")`. Then four green runs with the app's unchanged argument set (no `-t`), one with `-t 2` and eight with `-t 1` added. The test asserts `server.props().n_ctx == 1024`.
- The same holds for the backbone alone (no mmproj): `start` succeeds, the server looks healthy, and only `/v1/models` (`output_modalities: ["text"]`) and the 501 of `/tts` say it cannot speak.

Because `start` was not changed, the existing `TEST_GGUF` contract tests were not re-run (they skip without `TEST_GGUF`; all runtime unit tests of `server.rs` pass unchanged).

## 3. The real-server test

`crates/runtime/tests/llama_voice.rs`, two tests, started through `runtime::start` with `LaunchConfig { mmproj, device: None, gpu: GpuUse::Off, cache_ram_mib: 128, fine.threads: Some(1), ..LaunchConfig::new(backbone, 2048, port, key) }`:

1. `a_voice_model_starts_through_the_apps_start_and_speaks`: start succeeds and `n_ctx == 1024`; `speech_info == { speaks: true, voices: [] }`; `speak("Hello, this is a test.", seed 1)` parses with `voice::wav::parse` as 32000 Hz, 0.5 to 10 s, with a sample above 1000; the same with `n_predict: 5` is shorter than 0.5 s and shorter than the sentence; empty `input` is `Http{400}` with `"input" must be a non-empty string`; a wrong key is `Http{401}` "Invalid API Key" for `speak` and for `speech_info`; a request with a reference clip (multipart) is `Http{400}` containing "no voice encoder", which proves the real server parsed the hand-written form, read `input` and found the file part.
2. `without_its_speech_file_the_same_model_does_not_speak`: `speech_info == { speaks: false, voices: [] }` and `speak` is `Err(NotSpeech)`.

Output at HEAD (machine load average 26 on 4 cores):

```
llama_voice: 32000 Hz, 1.60 s of sound in 102444 bytes, answered in 1.0 s
test without_its_speech_file_the_same_model_does_not_speak ... ok
test a_voice_model_starts_through_the_apps_start_and_speaks ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 17.44s
```

With seed 1 the sound is the same every run: 1.60 s, 102444 bytes (four runs). The request took 0.5, 0.5, 0.5 and 1.0 s.

### Measured: the thread count decides everything on a busy processor

Same machine (4 cores, load average 14 to 23 from other agents' builds and another llama-server), same sentence:

| Launch | Request time | Sound |
|---|---|---|
| app's flags, no `-t` (llama.cpp's own count) | 137.7 s, 92.1 s, 279.7 s, 414.6 s | 1.41 to 1.98 s |
| `-t 2` | 4.5 s | 1.54 s |
| `-t 1` | 1.7, 0.6, 2.2, 0.9, 0.5, 0.5, 0.5, 1.0 s | 1.47 to 1.66 s |

So the test gives its servers one processor thread (`FineLaunch::threads`, an existing field; no new launch field was needed). With the default count the test passed four times but took 3 to 9 minutes, and its slowest request used 415 s of the 600 s limit. I recorded the numbers in the test's header and in `tts.rs`'s module notes. I measured the effect, not the cause.

Not measured: an idle machine (never available). The engine notes' quiet run was 0.46 s for 6 s of sound with the default count.

## 4. Failing first, then passing

**Unit tests, before the code** (`cargo test -p runtime --lib tts::`, bodies returned `Io("not written yet")`):

```
test result: FAILED. 1 passed; 17 failed; 0 ignored; 0 measured; 332 filtered out
  left: Err(Io("not written yet"))   right: Err(NotSpeech)
  left: Err(Io("not written yet"))   right: Err(Http { status: 400, message: "\"input\" must be a non-empty string" })
  left: Null                         right: Object {"input": String("Hello."), "response_format": String("wav")}
  left: "test"                       right: "harbour"
  assertion failed: speaks(&models(MODELS_SPEAKING))
```

(The one that passed is the `Display` text of the errors, which the skeleton already had.)

**Contract test, before the code** (real server; both starts succeeded):

```
thread 'a_voice_model_starts_as_the_app_starts_it_and_speaks' panicked at crates/runtime/tests/llama_voice.rs:165:46:
speech info: Io("not written yet")
thread 'without_its_speech_file_the_same_model_does_not_speak' panicked at crates/runtime/tests/llama_voice.rs:276:46:
speech info: Io("not written yet")
test result: FAILED. 0 passed; 2 failed
```

**Script test, before the script**: `ModuleNotFoundError: No module named 'fetch_test_voice'`; with the script and before `ci.yml`: `Ran 12 tests … FAILED (failures=3)` (the three workflow checks). **Docs test, before the doc**: `Ran 85 tests … FAILED (failures=1)` (step 10 did not name `--test llama_voice`).

**After**: unit `test result: ok. 19 passed; 0 failed` (two tests were added after the red run: the size limits, and the fixtures were replaced with the real server's replies); contract as in section 3; script `Ran 12 tests … OK`; docs `Ran 85 tests … OK`.

Unit tests use a tiny local HTTP stub on a loopback port (as `tests/loopback_client.rs` does). They cover: the JSON body; the multipart body byte for byte; a boundary that occurs in a part is never used; the bearer key and no browser headers; 400, 401, 500 and 501 mapping; no redirect followed; nothing listening and no answer in time are `Io`; dropping the future closes the connection; reply size limits; `speech_info` asks `/v1/models` then `/props`; `modalities.audio: true` does not make a text model speak. The `/v1/models` fixtures are the real replies of b12774 for Soprano with and without its mmproj, captured from a server I started and stopped myself.

## 5. Checks at HEAD

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy -p runtime --all-targets -- -D warnings` | `Finished`, no warnings |
| `cargo test -p runtime` without the variables | exit 0. lib `351 passed`; fit_params 4, llama_capture 1, llama_endpoints 5, llama_server 17, llama_voice `2 passed` with `skipping …: set LLAMA_SERVER_BIN, TEST_VOICE_GGUF and TEST_VOICE_MMPROJ to run it` for each; loopback_client 1, sd_contract 4, spawn 9; `0 failed` everywhere |
| `cargo test -p runtime` with `LLAMA_SERVER_BIN`, `TEST_VOICE_GGUF`, `TEST_VOICE_MMPROJ` (no `TEST_GGUF`) | exit 0. Same counts; llama_voice `2 passed … finished in 17.44s` against the real server |
| `python3 -I scripts/fetch_test_voice_test.py` | `Ran 12 tests … OK` |
| `python3 -I scripts/docs_test.py` | `Ran 85 tests … OK` |
| `python3 -I scripts/setup_updater_test.py`, `release_notes_test.py` (they read `ci.yml`) | `Ran 29 tests … OK`, `Ran 15 tests … OK` |
| `bash scripts/check-spawn.sh` | `spawn check passed` |
| `ci.yml` parsed with PyYAML | valid; 4 jobs, the new lines are where intended. I found no workflow linter in the repository or on this machine (no actionlint). |
| `scripts/fetch_test_voice.py` for real, into a scratch folder | fetched both files (146 MB) in 3.5 s, sizes and SHA-256 matched, printed the two lines. Run again with the proxy pointed at a dead port: 0.4 s, nothing fetched, same two lines. The pins also match the files in `/home/user/harnessUI/.cache/models/voice` (read only). |
| `python3 scripts/notices.py --check` | **not usable here**: it reports "out of date" because this worktree has no `node_modules`. Regenerating changed only npm texts (3230 lines removed, no Rust line), and I restored the file. The one lock change is a workspace dev-dependency, which that script does not list. |

`-p voice` was not built on its own: the `voice` crate is unchanged (clippy checked it as a dependency).

## 6. CI changes, job by job (`.github/workflows/ci.yml`)

**`checks` (Linux)**
- New step `python3 -I scripts/fetch_test_voice_test.py`, with the other script tests.
- Cache step: `'scripts/fetch_test_voice.py'` added to the `hashFiles(...)` of the key, so new pins miss the old cache. No new path: the files go to `.cache/models/voice`, inside the already cached `.cache/models`. Step renamed "…and the test models".
- Fetch step: one line after the `TEST_GGUF` line: `python3 scripts/fetch_test_voice.py .cache/models/voice >> "$GITHUB_ENV"` (the script prints the two `NAME=path` lines itself).

**`build` (Windows and macOS matrix)**
- Cache step: the same addition to the key's `hashFiles(...)`; step renamed "…and the test models".
- "Contract-test environment" step: the same fetch line after the `TEST_GGUF` line.

**`ghidra-digest`, `intel-mac`**: unchanged (neither sets `TEST_GGUF` or runs cargo tests).

`release.yml` and `llama.lock.json` are untouched.

`scripts/fetch_test_voice_test.py` and `scripts/docs_test.py` now check these lines, so removing one fails a test.

## 7. Files outside the brief's list

- `Cargo.lock`: one line (`"voice"` in `runtime`'s dependency list), the consequence of the dev-dependency the brief asks for.
- `crates/runtime/Cargo.toml`: the dev-dependency itself (the brief names it in the text but not in the file list).
- Nothing else. No fixture file was added (the captured replies are inline in the unit tests). `launch.rs` and `server.rs` are unchanged.

## 8. Decisions I made that the brief did not spell out

1. **One processor thread in the contract test** (section 3). It is the one difference from the app's default launch. Remove `fine.threads` from `app_server` to get the default back; the test then still passes but takes minutes on a busy machine.
2. **Fixed seed (1) for the test sentence.** The brief's `speak("Hello, this is a test.")` has no seed. With the server's random seed the clip varied from 1.41 to 1.98 s; a rare clip that runs to the frame limit (over 10 s) would fail the test now and then. The default body (no optional field) is still sent to the real server in the empty-input and wrong-key requests.
3. **Extra contract checks**: `n_predict` shortens the sound, and a reference clip reaches the server as a file. Both are cheap (5 frames; a refusal).
4. **The CI fetch fails the job when it fails.** `python3 … >> "$GITHUB_ENV"` exits non-zero on a failed download or checksum.
5. **`fetch_test_voice.py` refuses no redirect and no host, exactly like `fetch_test_model.py`**, which refuses none either (plain `urllib.request.urlopen`, `User-Agent: app-ci/1`, 300 s). Integrity rests on the pinned revision in the address plus size and SHA-256 before the file gets its name. Hugging Face redirects these downloads to its storage host, so refusing redirects would break both scripts.
6. **`.cache/models/voice` as the folder** (the script's default and what CI passes), which is where the files already are in the main checkout.
7. **`speech_info` always asks both endpoints**, also when the model does not speak.

## 9. Concerns

1. **Thread count on the processor (for the task that builds the voice engine).** With llama.cpp's default thread count, a voice server on a busy processor was about 40 to 800 times slower than with `-t 1` (table in section 3: 92 to 415 s against 0.5 to 2.2 s). The design puts Voice on the processor exactly when other work is running. Whoever builds the engine should set `LaunchConfig.fine.threads` for processor runs and choose `speak`'s timeout knowing this. Which count is best on an idle machine was not measured.
2. **Windows and macOS were not run.** The contract test and the unit tests are written without `/` paths or Unix calls, but the first CI run is the first real check there. In particular, a real mmproj loading with `--device none` on the macOS (Metal) build is new to CI, and seed 1 may give a different (still fixed) clip on another processor; if it falls outside 0.5 to 10 s there, it fails every time and another seed is needed.
3. **The neighbour's fetch fails softly, by accident.** `echo "TEST_GGUF=$(python3 scripts/fetch_test_model.py …)" >> "$GITHUB_ENV"` does not fail the step when the script fails (the exit status is `echo`'s): `TEST_GGUF` becomes empty and every chat contract test skips as a pass. I did not change that line; mine fails the job. Worth a decision.
4. **One-time cache miss.** Both cache keys change with this commit, so the next CI run rebuilds what they hold (on macOS: llama.cpp and sd-cli from source).
5. **`README.md` line 148** still names only `LLAMA_SERVER_BIN` and `TEST_GGUF` for the contract tests. It is outside my file list.
6. **Not checked here**: whether closing the connection makes the server stop working on the request (the brief leaves that to Task V7); `speak` with a model that really clones (only the refusal path ran, against Soprano); `voices` from a real model that has some (unit-tested with Tiny Voca's list from the engine notes).

## 10. Housekeeping

- I started two `llama-server` processes by hand to capture `/v1/models` (ports 18977 and 18978, model files in my scratch folder) and stopped exactly those two after checking their command lines. The other agent's server (port 18960) was never touched. Every other server was started and stopped by the tests.
- One mistake on the way: a scripted edit failed half-way and I ran the unchanged test (default thread count) once more in the background; I stopped that run. It produced the 414.6 s figure and nothing else.
- The 146 MB I fetched into the scratch folder is deleted. Logs of the runs are in `/tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v4/`.
