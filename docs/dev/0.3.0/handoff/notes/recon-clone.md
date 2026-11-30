# Voice cloning in llama-server b12774 (v1.1.0-dev): real runs

Paths. CLONE = /tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/engine/clone (scripts t_*.py, lib/h.py, start.sh, all WAVs `A_*`, `B_*`, `C_*`, `ref_*`, logs `srv_*.log`, props/models JSON, `out_*.txt`).
Launch: app argument set with `-t 2` first (A, B), later `-t 1` (B1, C, C2); env `LLAMA_API_KEY=testkey`; port 18960; one server at a time. Every server I started is stopped (`pgrep llama-server` empty).
**All timings are rough**: the 4-core machine was shared with builds (load average 5 to 22 most of the time). The same request varied 5x between runs. Treat speeds as upper bounds on time, not measurements of the engine.

## Summary table

| | A. Chatterbox Turbo (Q8_0 + F16) | B. Qwen3-TTS 1.7B Base (Q4_K_M + Q8_0) | C. Chatterbox Multilingual (Q8_0 + F16) |
|---|---|---|---|
| Loads (y/n) | y, 1.0 s warm cache, RSS 1790 MB | y, 5.3 s warm (`-t 1`: 12 s), RSS 2707 MB | y with `-np 1`, 12.8 s (`-t 1`), RSS 2209 MB. Docs are out of date |
| Clones (y/n, sure?) | y, sure (f0 of output matches the reference voice, 2 refs differ) | y, sure (same test), speaker-embedding only | y, sure (same test) |
| Built-in voices | `["default"]` | none | `["default"]` |
| Sample rate | 24000 Hz mono 16-bit | 24000 Hz mono 16-bit | 24000 Hz mono 16-bit |
| Frame rate | 25 Hz (n_predict 60/120/240 gave 2.52/4.92/9.72 s, i.e. frames+3) | 12.5 Hz (60/120/240 gave exactly 4.8/9.6/19.2 s) | 25 Hz (task id step 80 for 3.2 s) |
| Default max per request | 512 frames = 20.48 s (+0.12), cut silently mid-speech | 512 frames = 40.96 s, cut silently (verified: 1174 chars gave exactly 40.96 s, ends in speech) | not measured (same 512 default in source) |
| Real-time factor `-t 2`, cloning, loaded machine | 0.18 to 0.22 (3 s of audio in 13 to 16 s); best default voice 0.34 | 0.05 to 0.28; typical 0.2 | 0.03 to 0.05 at `-t 1` (4.7 s in 127 s at load 15+) |
| Streaming real (y/n) | n | y, in windows of 72 frames (5.76 s) | not run |
| Cancel on disconnect (y/n) | y | y | not run |

## Flags a model needed beyond `-m` and `--mmproj`
- None for A and B. The app's full set (`--host --port --no-webui --no-slots --offline --jinja --cors-origins none --no-context-shift -c 4096 -np 1 --device none -ngl 0 --fit off -t N`) was accepted unchanged. `-c 4096` was not capped (n_ctx_train 8196 for A, 32768 for B, 131072 for C).
- C: `-np 1` loaded and ran. The log shows `kv_unified = 'true'` (A and B show `'false'`), and each request logs two `embeddings required` lines (the second CFG sequence). So the source reading (`common.cpp` doubles `n_seq_max`) holds: no extra flag, and docs `tts.md:159` ("llama-server does not support it") are stale for this build.
- Repeating `-t` only warns `DEPRECATED: argument '-t' specified multiple times`, last one wins (used by my wrapper; the app should pass it once).
- Client must send a normal `Host: 127.0.0.1:<port>` header: a raw request with `Host: x` was refused by the CORS check (`rejected cross-origin request`). Python http.client / curl are fine.

## 1. Load, `/props`, `/v1/models` (all three)
- `modalities` = `{"vision":false,"video":false,"audio":true}` for A, B and C. `audio` is true here because the mmproj has an audio INPUT encoder (the speaker encoder); it was false for Soprano/Kokoro/tiny-voca. So `modalities.audio == true` together with `output_modalities == ["audio"]` is a usable "can clone" signal (consistent with section 3 of recon-engine.md: `*_spkenc`).
- `/v1/models` `architecture`: `input_modalities ["text","audio"]`, `output_modalities ["audio"]` for all three.
- `voices`: A `["default"]`, C `["default"]`, B key absent.
- RSS after load / after requests: A 1790 / 2310 to 2350 MB; B 2707 / 4835 MB (4.3 to 4.5 GB later); C 2209 / 2150 to 2330 MB.
- `n_ctx_train`: A 8196, B 32768, C 131072. Props saved: CLONE/props_A.json, props_B.json, props_C.json, models_*.json.
- Load times were with the files in page cache (just downloaded); cold load after the machine restart was 53 s for C with `-t 1`.

## 2. Plain speech, no reference
- A: no `voice`: 200, log `no voice given, speaking with "default"`. `voice:"default"` byte-identical to no voice. WAV: fmt 1, 1 ch, 24000, 16 bit, 2.96 s for the 10-word test sentence, f0 233 Hz (female-like). seed 1 twice identical, seed 2 differs. Unknown voice: 400 `unknown voice "nope", see "voices" in GET /props`.
- B: no voice list. Log `no speaker reference provided, the model may behave randomly`. Random voice: seed 1 f0 100 Hz (male-like), seed 2 f0 203 Hz (female-like), different lengths; same seed identical. `voice:"nope"` is silently ignored (200, same bytes as no voice).
- C: same as A (voice `default`, f0 150 Hz for seed 1, 160 for seed 2); unknown voice 400. 3.2 s.

## 3. Cloning (10 s, 24 kHz mono 16-bit references `ref_f_10s.wav` female af_heart f0 205.5 Hz, `ref_m_10s.wav` male bm_george f0 143.4 Hz; same text, seed 1)
| | b64 female | multipart female | b64 male | b64 female again |
|---|---|---|---|---|
| A | 200, 2.92 s, f0 203.7 | byte-identical to b64 | 200, 3.28 s, f0 128.8 | byte-identical |
| B | 200, 3.76 s, f0 208.2 | byte-identical | 200, 3.68 s, f0 139.8 | byte-identical |
| C | 200, 4.68 s, f0 212.3 | byte-identical | 200, 4.24 s, f0 144.9 | byte-identical |
- Female and male outputs differ in bytes and in pitch by 60 to 80 Hz, in the direction of the reference. Same reference + same seed = byte-identical output (deterministic) in all three. Multipart `speaker_ref` file part equals `speaker_ref_b64` bit for bit.
- WAV header: RIFF size and data size exact for a non-streamed request (e.g. A 0x22b14 / 0x22af0).
- `voice` + reference together: not re-tested here (400 per source and recon-engine.md).

## 4. Reference limits
Setup: A and B with the same text, `-t 2`, loaded machine.
- A, accepted for all: 1 s, 3 s, 5 s, 10 s, 20 s, 40 s, and 44.1 kHz stereo (output stays 24 kHz mono). No log line about trimming. Quality: with 1 s and 3 s references the model did not stop and ran to the frame limit (20.6 s of output for a 10-word sentence); with 5, 10, 20, 40 s it stopped at 2.9 to 3.7 s. So for Chatterbox Turbo use at least about 5 s. Output f0: 1 s 250, 3 s 216, 5 s 210, 10 s 204, 20 s 215, 40 s 199 Hz (reference 205).
- A extra wall cost of the reference (n_predict=1, loaded machine): 1 s 1.2 s, 5 s 4.4 s, 10 s 10.3 s, 20 s 14.1 s, 40 s 20.1 s. It grows with reference length, about 0.5 s per second of reference, so keep references near 10 s.
- B, accepted for all: 1, 3, 5, 10, 20, 40 s and 44.1 kHz stereo, outputs 3.0 to 3.8 s (n_predict 150 cap). No trimming line. No visible wall-time trend (noise dominated). Source: the ICL path would skip clips over 30 s (`qwen3tts_max_ref_seconds`), but that path is not available (see 5).
- Corrupt input: empty base64 string = treated as no reference (200, identical to plain speech). Truncated header (30 bytes), 44-byte header only, garbage bytes: 400 `{"error":{"code":400,"message":"failed to decode \"speaker_ref\"","type":"invalid_request_error"}}`; log `Unable to read WAV audio file from buffer`, `ffprobe failed for '<buffer>'`, `failed to decode buffer as either image/audio/video`.
- C: only the 10 s reference was run (C long references and 1 s not run).

## 5. `speaker_ref_text` (Qwen3-TTS)
- Not needed, and with these files it does nothing. Same 9.3 s reference (`ref_f_s2.wav`, transcript known), same seed: none, true transcript, wrong transcript, empty, multipart true: all 3.36 s and **byte-identical** (sha 01ac663b5dbb8f97).
- Log, only when a non-empty text is sent: `mtmd_helper_gen_audio: no reference codes (mmproj without reference encoder, or clip too long), cloning from the speaker embedding only`.
- Cause: the Q8_0 mmproj has no `a.gen.enc.*` tensors (checked: tensor-name strings in the header; the bf16 mmproj in the repo, first 8 MB, has none either), so `has_ref_encoder()` is false and the ICL mode (continue the reference speech) is unavailable. Result: no stray words from a wrong text, because the text is never used. A converted mmproj with the speech-tokenizer encoder would be needed for it.

## 6. `lang`
- A: ignored entirely (en, english, fr, zh, xx, EN, en-US all byte-identical, 200).
- B: accepted `zh en de it pt es ja ko fr ru` and the full names (`english`, `german`, ...; the vocab has `<|codec_language_chinese|>`, english, french, german, italian, japanese, korean, portuguese, russian, spanish). Case-sensitive and strict: `xx`, `EN`, `en-US` give **500** `failed to process TTS prompt` (log `unknown language 'xx'`). Default when absent = english (output identical to `lang:"en"`). Different `lang` changes the output (en 3.76 s, fr 3.36, zh 3.04, de 3.28 identical to `german`, ja 3.76). French sentence: fr 4.08 s, en 4.00 s, absent = en bytes. I cannot listen, so intelligibility of French is not verified.
- C: all of `fr`, `en`, none, `de`, `german`, `ja` returned 200 with different audio per language (French sentence fr 4.44 s, en 5.40, none 6.00; English sentence fr 3.56, de 4.12, german 6.00 (differs from `de`), ja 5.04). `de` and `german` gave different bytes, unlike B, so the names are not aliases here. Unknown language code (`xx`) not tested on C.

## 7. Length
- A: 589-char text: default 20.6 s (515 frames), n_predict 60/120/240 gave 2.52/4.92/9.72 s (frames + 3 at 25 Hz), 1500 gave 32.44 s (ended by itself). Default output ends mid-speech (last 100 ms still has speech), no log message about the limit.
- B: n_predict 60/120/240 gave 4.80/9.60/19.20 s (12.5 Hz exactly). 589 chars: default and 1500 both 30.88 s (model's own end). 1174 chars: default 40.96 s = 512 frames, tail rms 989 to 1816 so cut mid-speech, silently. So the default cap is 512 frames (40.96 s) and a longer text is cut without notice. The app must split text itself (sentence chunks) or pass `n_predict`.
- C: not measured.
- A and B accepted n_predict 1500 without error. Context 4096 was enough for 20 to 41 s.

## 8. Streaming (`stream: true`)
- A: `Transfer-Encoding: chunked`. pcm16: headers and all bytes at the same instant at the end (18.94 s total, 7 chunks). wav: a 44-byte header chunk at 5.14 s, then all audio at 20.19 s. WAV header sizes are `0xFFFFFFFF` (RIFF and data). Not real streaming.
- B: real, in windows of 72 frames = 5.76 s (`window_frames = 72`): pcm16 first 276,480 bytes (5.76 s) in one burst, rest 92,160 bytes later; wav: 44-byte header first (3.7 s), then bursts. WAV sizes 0xFFFFFFFF. Time to first audio is about the time for 72 frames plus encoding, then about every 5.76 s of audio. Machine load made the absolute times meaningless (152 s and 349 s).
- Content-Type: `audio/pcm;rate=24000;encoding=signed-int;bits=16` or `audio/wav`. C not run.

## 9. Cancel (client closes the connection)
- A, closed at 2 s (during the reference encode): log `stop: cancel task`; generation did not start after the encode; CPU 0 after about 3 s. Closed at 25 s (during generation): `cancel task` then `release` within 0.15 s, CPU fell to 0 within 2 s, next request accepted and completed normally.
- B, closed at 10 s: cancel logged at about +4.5 s, released 1 s later, CPU 0, next request fine. A client timeout also produced `stop: cancel task` in the log.
- So cancel = close the HTTP connection; the slot frees within about a second (during encode of the reference it waits until the encode ends, up to about 10 s for a 10 s reference). C not run.

## 10. Two requests with `-np 1`
- A and B: the second is queued (no 503, no error), runs after the first, and gives the same bytes as when run alone. `/health` answered 200 in 0.00 s while generating. C not run.

## 11. Speed (10-word sentence, 10 s reference), rough
- A `-t 2`: default voice 8.6 to 9.2 s for 2.96 s audio (RTF 0.34); clone 13.4 to 14.5 s for 2.92 s (RTF 0.22). Fixed cost for a 10 s reference about 8 s (n_predict=1 took 7.9 s), generation then about 0.06 s per frame.
- B `-t 2`: clone 3.76 s of audio in 12.7 to 22 s (RTF 0.17 to 0.3) on a moderately loaded machine; 60 s to 75 s when load average was 10. `-t 1` at load 9: n_predict=1 20.5 s, full 3.76 s clip 29.3 s.
- C `-t 1` at load 11 to 20: n_predict=1 50 s, 60 frames (2.4 s) 92 s; full requests 94 to 250 s for 3.5 to 6 s of audio. Real-time factor 0.02 to 0.05. This is the slowest, and unmeasured on a quiet machine.
- Contention made every number noisy; the only safe conclusions: A is the fastest of the three (0.2 to 0.3), B about the same at 12.5 Hz, C (CFG, 2 sequences) clearly slower.

## 12. Chatterbox Multilingual through `/tts`
Loads and speaks with the app's args and `-np 1`; plain speech, voices `["default"]`, cloning, seed determinism, 400 on unknown voice, `lang` all worked (sections 2, 3, 6). No error or special log line. The docs sentence that the server cannot run it is wrong at b12774.

## `/v1/audio/speech` and references
It accepts a reference. `convert_speech_to_tts` copies every body field, so `speaker_ref_b64` in JSON and a multipart `speaker_ref` file both work: output byte-identical to `/tts` for A and B (same sha). `response_format: pcm` there gives pcm16 (`audio/pcm;rate=24000;encoding=signed-int;bits=16`). Not run on C.

## Open (not done)
- C: streaming, cancel, concurrency, reference limits, long text and frame cap, any clean timing. Not run because the machine was saturated and then the session was cut off.
- Clean timings for A, B, C on a quiet machine, and `-t 1` versus `-t 2` for A and B comparison (B was tried with `-t 1`: no clear gain at load 9).
- Intelligibility of any output (no ASR here; I only measured duration and pitch).

## Files
Models in /home/user/harnessUI/.cache/models/voice/ (sha256 of all six verified against recon-engine.md section 5):
- chatterbox-turbo-Q8_0.gguf 481791712; mmproj-chatterbox-turbo-F16.gguf 555371392
- Qwen3-TTS-12Hz-1.7B-Base-Q4_K_M.gguf 1035965280; mmproj-Qwen3-TTS-12Hz-1.7B-Base-Q8_0.gguf 446422912
- chatterbox-Q8_0.gguf 558520640; mmproj-chatterbox-F16.gguf 595185120
- (earlier) Kokoro 61774240 + 208456512, Soprano 84921216 + 60821216, tiny-voca 12169280 + 13641888
Deletable afterwards if disk is needed (about 5.7 GB free now): the Chatterbox Multilingual pair (1.15 GB, only needed to confirm it works; now confirmed), and either Chatterbox Turbo pair (1.04 GB) or Qwen3-TTS pair (1.48 GB) depending on which model the app ships. Kokoro/Soprano/tiny-voca are small. Scratch WAVs in CLONE are about 100 MB-scale and can go too (`ref_*_full.wav` 4 MB).
