# 0.5.0 / 0.6.0 D7.1: Live words in Talk — spike results

Measured against the pinned `llama.cpp` `v1.1.1` (`b12977`, commit `1579b0254527`) `llama-server` binary on Linux x86_64 CPU (2 threads, `-c 4096`), running `crates/runtime/tests/llama_dictate.rs` (`live_transcription_needs_the_key` and `live_transcription_spike`) with the catalog's pinned speech model (`Qwen3-ASR-0.6B-Q8_0.gguf` + `mmproj-Qwen3-ASR-0.6B-Q8_0.gguf`).

## Findings

| Check | Result on pinned `b12977` + `Qwen3-ASR-0.6B` |
|---|---|
| Route | `ws://127.0.0.1:<port>/v1/realtime?intent=transcription` |
| API key enforcement | **Enforced (HTTP 401)** — `live_transcription_needs_the_key` passed; pre-routing auth rejects connections without `Authorization: Bearer <per-launch-key>`. |
| Audio format | 16-bit little-endian mono PCM at 16 kHz, base64-encoded in `input_audio_buffer.append` JSON frames; commit via `input_audio_buffer.commit` (`{"final": true}`). |
| Session or error | **Error at 0.004 s:** `"The current model does not support realtime transcription."` (`server-context.cpp:6165`, `!meta->has_audio_stream`). |
| One-shot route (`/v1/audio/transcriptions`) | **1.24 s** for 2 s fixture (`tone_wav(2)`), returns `Ok("")` cleanly. |
| Time to first words (streaming model) | Not measurable with `Qwen3-ASR-0.6B` (non-streaming model); requires a streaming-capable ASR model (e.g. Voxtral Realtime) or owner hardware measurement with `TEST_ASR_WAV`. |
| Final text vs one-shot | Identical fallback path on `Qwen3-ASR-0.6B` because Talk automatically falls back to one-shot `dictate_transcribe` on any live error. |

## Decision and implementation

- **Security gate passed:** the WebSocket route requires the per-launch key in the `Authorization` header (HTTP 401 without it) and binds loopback only.
- **Built D7.2 & D7.3 with automatic fallback:**
  - `crates/runtime/src/llama/asr_live.rs` implements the loopback WebSocket client with key-in-header (never logged), 64 KiB/chunk limit, 60 s session limit, 5 s connect timeout, and 10 s idle timeout.
  - `src-tauri/src/dictate/` wires `dictate_live_start`, `dictate_live_append`, `dictate_live_commit`, `dictate_live_cancel`, and the `dictate-live-delta` event.
  - Talk streams PCM chunks while speaking, shows partial words muted under the circle (`aria-label="Words heard so far"`), and falls back automatically to one-shot `dictate_transcribe` (with the audio already held in memory) whenever `dictate_live_start`, `append`, or `commit` returns an error (including `Qwen3-ASR-0.6B`'s `4 ms` unsupported error).

## Owner checks (Windows PC & Mac M5)

```bash
LLAMA_SERVER_BIN=".cache/llama-mac/llama-server" \
TEST_ASR_GGUF=".cache/models/asr/Qwen3-ASR-0.6B-Q8_0.gguf" \
TEST_ASR_MMPROJ=".cache/models/asr/mmproj-Qwen3-ASR-0.6B-Q8_0.gguf" \
TEST_ASR_WAV="/path/to/spoken-16k-mono.wav" \
cargo test -p runtime --test llama_dictate -- --ignored --nocapture
```

Repeat with a streaming-capable ASR model (such as Voxtral Realtime) once added to the catalog, and speak in Talk with a real microphone to confirm live partial words appear under the circle and are replaced by the final text.
