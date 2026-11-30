# Voice engine recon: llama.cpp v1.1.0 / b12774 (171527522610996f5f0acf12334e185156ca8f44)

Paths. SRC = /tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/llama-up/lc (source checkout).
ENG = /tmp/claude-0/-home-user/f8f6f1ef-33e4-57b5-aed7-1e790c206f77/scratchpad/v3/engine (scripts, JSON dumps, WAVs, server logs).
BIN = /home/user/harnessUI/.cache/llama-linux/llama-server, `--version` prints `1.1.0-dev (build 12774, commit 171527522)`.
Everything below was read from source or run against BIN on 4 CPU cores while another build was using the CPU, so every timing is rough.

## 1. The `/tts` endpoint at b12774

### 1.1 Routes (exist, plus OpenAI aliases)
- `SRC/tools/server/server.cpp:192-194`: `POST /tts`, `POST /v1/audio/speech`, `POST /audio/speech`. All three answered 200 in my runs (`/v1/audio/speech`, `/audio/speech`, `/tts`).
- Handler: `SRC/tools/server/server-context.cpp:7028` (`handle_tts_impl`). Body parse: `server-context.cpp:5707` (`parse_tts_body`, string-typed multipart fields get numeric types back). Schema and defaults: `SRC/tools/server/server-schema.cpp:537-598`. OpenAI conversion: `SRC/tools/server/server-chat.cpp:785` (`convert_speech_to_tts`). Docs: `SRC/tools/server/README.md:859-914` (/tts), `:1679-1706` (/v1/audio/speech), `SRC/docs/multimodal/tts.md` (per model).

### 1.2 `/tts` request fields (JSON body, or multipart with a `speaker_ref` file part)
| Field | Meaning / default (source) |
|---|---|
| `input` (alias `prompt`) | text, required, non-empty (`server-context.cpp:7039`) |
| `lang` | language code; default `--tts-lang` (`:7052`) |
| `voice` | one of `GET /props` `voices`; default `--tts-voice`, or none if a speaker ref is given (`:7055`) |
| `raw_prompt` | bool, default false. Skips the model's `tts` chat template (text normalisation, phonemes). New. (`:7056`) |
| `speaker_ref` (multipart file) or `speaker_ref_b64` | reference clip; file wins if both (`:7109-7131`) |
| `speaker_ref_text` | transcript of the clip, used by Qwen3-TTS, Fish S2 Pro, Drama 3. New. (`:7074`) |
| `seed` | default server `--seed`, which is -1 = random (README line "-1 = random, the default"; schema `server-schema.cpp:594`) |
| `n_predict` (alias `max_tokens`) | audio frames; schema default -1 = "the model's own limit", which is 512 for most pipelines (`mtmd-helper-gen.cpp:115`) and 0 = model stops itself for several (`mtmd-helper.h:348`, `server-context.cpp:3692`, `mtmd-helper.h:473-476`). |
| `repeat_penalty` | default 1.05 (`server-schema.cpp:589`) |
| `top_k`, `top_p`, `temperature` | 0 / 0.0 / -1 = not given, model defaults (`server-schema.cpp:591-593`). `temperature` is new. |
| `speed`, `loudness` | new. Models that do not support them answer 400 for any non-default value. |
| `cfg_scale`, `flow_steps` | new. Only YuE2, MiniMax Music 3, VoxCPM2 (`mtmd-helper-gen.cpp:3933,4581,5043`); others 400. |
| `response_format` | `wav` (default), `pcm` (float32 LE), `pcm16` (new, signed 16-bit LE) (`server-context.cpp:7040-7041,7076,7143-7150`) |
| `stream` | bool |

Voice and speaker ref together: 400 `"voice" and "speaker_ref" cannot be used together` (`:7119`).

### 1.3 Response formats (verified by running Soprano 1.1)
- `wav`: `Content-Type: audio/wav`, 16-bit PCM mono. Soprano header: fmt=1, ch=1, 32000 Hz, 16 bit, no float. Not float32.
- `pcm`: `Content-Type: audio/pcm;rate=32000;encoding=float;bits=32`, raw float32 LE, 335872 bytes for 2.624 s (peak amplitude 0.62). Stereo models add `;channels=2`.
- `pcm16`: `Content-Type: audio/pcm;rate=32000;encoding=signed-int;bits=16`.
- `/v1/audio/speech` with `response_format: pcm` returns pcm16 (`audio/pcm;rate=32000;encoding=signed-int;bits=16`); only `wav` and `pcm` accepted, `mp3` gives 400 `Only 'wav' and 'pcm' response_format are supported for speech`; `stream_format: audio` streams, `sse` gives 400; `instructions` is ignored with a log warning (`server-chat.cpp:785-815`). Sample rate is the model's, not resampled to 24 kHz. `voice` may be `{"id": "..."}`.

### 1.4 Streaming (verified on Soprano and Kokoro)
- `stream:true` returns `200`, `Transfer-Encoding: chunked`, `X-Accel-Buffering: no`, same Content-Type as the non-stream case.
- For Soprano the whole clip arrived at once: curl `time_starttransfer` equalled `time_total` (2.47 s / 2.47 s and 0.463 s / 0.465 s), and a Python reader saw all chunks at the same instant. Kokoro: ttfb 2.904 s, total 2.904 s. So no incremental audio for these two. The WAV header of that streamed Soprano clip carried the real sizes (RIFF 0x5e024, data 0x5e000) rather than 0xFFFFFFFF. README says models that really stream write 0xFFFFFFFF (`README.md:891`); I did not run one that does.
- stream pcm of the 6.016 s sentence pair: 770048 bytes.

### 1.5 Error shapes (all JSON `{"error":{"code":N,"message":"...","type":"..."}}`)
| Case | Result |
|---|---|
| empty or missing `input` | 400 `"input" must be a non-empty string`, `invalid_request_error` |
| malformed JSON | 400 `[json.exception.parse_error.101] parse error ...` |
| wrong or missing API key | 401 `{"error":{"message":"Invalid API Key","type":"authentication_error","code":401}}` |
| `speaker_ref_b64` not base64 | 400 `"speaker_ref_b64" is not valid base64` |
| `speaker_ref_b64` on a model without voice encoder (Soprano) | 400 `this model has no voice encoder, "speaker_ref" cannot be used` |
| `speed: 1.5` or `cfg_scale: 2` on Soprano | 400 `invalid TTS input: the model may not support "speed", "loudness", "cfg_scale" or "flow_steps", see the server log` |
| unknown `voice` on a model WITH voices (Kokoro) | 400 `unknown voice "nope", see "voices" in GET /props` |
| unknown `voice` on a model WITHOUT voices (Soprano) | 200, voice silently ignored |
| `top_p: 5` | 200, not rejected |
| `lang: "fr"` on Soprano | 200, ignored |
| `n_predict: 5` | 200, truncated audio (16 KB) |
| no `--mmproj` / not a speech model | 501 `this server does not support audio generation`, `not_supported_error` (verified with Soprano backbone alone) |
| `/v1/chat/completions` on a TTS-only model | 501 `this server does not support chat/completions` |

A model with predefined voices and no `voice` given speaks with the first voice and logs `no voice given, speaking with "af_heart"`. Without a reference or voice, the server logs `no speaker reference provided, the model may behave randomly` (Soprano logs this every call; it is harmless there).

### 1.6 What `GET /props` reports (CHANGES the design)
- `modalities` is `{"vision":false,"video":false,"audio":false}` for Soprano, Kokoro and tiny-voca. `modalities.audio` means audio INPUT (`server-context.cpp:5666-5670`, `has_inp_audio`), not speech output. The design says `modalities.audio` says whether the model can speak. That is wrong at b12774. Evidence: `ENG/props_soprano.json`, `props_kokoro.json`, `props_tinyvoca.json`.
- The speech-output signal is `GET /v1/models` -> `data[0].architecture.output_modalities` equal to `["audio"]` (TTS-only; verified for Soprano, Kokoro, tiny-voca) while the same server without the mmproj shows `["text"]`. README `:1385` documents the `audio` value. `/health` is 200 either way, so a missing mmproj is only caught by this field or by the 501 on `/tts`.
- `voices` is a top-level array in `/props`, present only when the model has predefined voices (`server-context.cpp:5690`). Kokoro: 54 names (`af_heart, af_alloy, ... zm_yunyang`); tiny-voca: `["M2","F2"]`; Soprano: key absent. Voices are not in GGUF KV metadata (the mmproj KV holds only `clip.gen.audio.default_voice` for Kokoro, tiny-voca, ZONOS3), so `/props` after load is the only source.
- `/props` also gave `model_alias`, `build_info: "b12774-171527522"`, `total_slots`, `model_path`, `chat_template` (big), no sample rate. Sample rate is only in the audio Content-Type or WAV header.
- `/v1/models` `meta.n_ctx` shows the capped context (Soprano 1024, Kokoro/tiny-voca 512).

### 1.7 Flags
- Speech needs `-m backbone.gguf --mmproj mmproj.gguf`. There is no `--tts`, no vocoder flag. Without `--mmproj` the server starts, `/health` is 200, the model looks like a text model, `/tts` is 501 (verified).
- The app's complete `build_args` set (launch.rs:433-509: `--host --port --no-webui --no-slots --offline --jinja --cors-origins none --no-context-shift --video-ffmpeg-dir no-ffmpeg -a -m --mmproj -c -np 1 --ctx-checkpoints --device none -ngl 0 --fit off --cache-ram`, with `LLAMA_API_KEY`) was run on Soprano 1.1 and Kokoro: server loaded, `/health` 200 after 3 s (Soprano) and 2 s (Kokoro), `/tts` worked. I did not find a flag that must NOT be passed (nothing was refused). Observations:
  - `-c 4096` is accepted but capped to the model's training context with a warning: `the slot context (4096) exceeds the training context of the model (1024) - capping` (Soprano), 512 for Kokoro and tiny-voca. Log line `speculative decoding not supported by this context` appears for Kokoro, harmless.
  - Not tested: `-fa on -ctk q8_0 -ctv q8_0` (the app's save-memory mode), `-lm mmap+mlock`, `-t`, any GPU placement. Source note: YuE2 refuses a smaller `-c` than its 24576 training context (`mtmd-helper-gen.cpp:3940-3951`) and its doc says the KV cache must be F16; that is the only family-specific context check in `check_context()`. Not relevant to the families the app plans to offer.
  - Server flags that now exist: `--tts-lang`, `--tts-voice` (per-request defaults; `common/arg.cpp:4522-4537`, server+tts examples). `--tts-speaker-file` and `--tts-speaker-text` are `llama-tts` only, so the server needs `speaker_ref` per request.
  - `--jinja` was on in every run; I did not test without it. The `tts` prompt is rendered by `common_chat_get_tts_prompt` from the GGUF's `tokenizer.chat_template.tts` (Kokoro, tiny-voca, ZONOS3, LFM3-Audio have one; Soprano does not).

## 2. Speech model families at b12774

Source of the list: `SRC/docs/multimodal/tts.md:7-21`, projector names `SRC/tools/mtmd/mtmd-impl.h:614-640` and `:717-741`, pipelines `SRC/tools/mtmd/mtmd-helper-gen.cpp:5595-5630` (`make_pipeline`), conversion `SRC/conversion/*.py`.

| Family | Projector types (mmproj) | Backbone `general.architecture` | Clones | Built-in voices | Languages | Via llama-server `/tts` |
|---|---|---|---|---|---|---|
| Qwen3-TTS 12Hz 1.7B Base | `qwen3tts_gen` + `qwen3tts_spkenc` | `qwen3tts` | yes | none | zh en de it pt es ja ko fr ru | yes (doc); not run |
| Chatterbox Turbo | `chatterbox` + `chatterbox_spkenc` | `gpt2` | yes, optional | `default` (doc) | English | yes (doc); not run |
| Chatterbox Multilingual V3 | same | `llama`, with `llama.classifier_free_guidance = true` (header of `ggml-org/chatterbox-GGUF`) | yes | `default` | 23 | doc says server does not support it yet (`tts.md:159`). See 2.3. Not run. |
| Soprano 1.1 80M | `soprano` | `qwen3` (tokenizer pre `soprano`) | no | none (one fixed voice) | English | yes, verified |
| Pocket TTS | `pockettts_gen` (+ `pockettts_spkenc` with cloning weights) | `pockettts` | cloning weights only | in no-cloning weights | set by weights | yes (doc); not run, no ggml-org GGUF |
| LFM3-Audio | `lfm3a_gen` (+ `lfm3a` input) | `lfm3` | no | `female`, `male` | 19 (`ar da de el en en-gb es fi fr he it ja ko nl pl pt sv tr zh`) | yes (doc); not run |
| Kokoro 82M | `kokoro` | `kokoro` | no | 54 (verified in `/props`) | voices exist for en-US, en-GB, es, fr, hi, it, pt-BR, ja, zh, but text-to-phonemes is English only; other languages need `raw_prompt:true` with phonemes you make (espeak-ng) | yes, verified |
| tiny-voca | `tiny_voca` | `tiny-voca` | no | `M2`, `F2` (verified) | English | yes, verified |
| ZONOS3 Mini | `zonos3_gen` + `zonos3_spkenc` | `zonos3` | yes (first 60 s of the clip) | predefined set, default `Savannah_en-American_F_1` | GGUF tag lists 43 languages; the `tts` template normalises numbers for en fr de es it pt ja zh | yes (doc); not run (about 2.0 GB) |
| Fish Audio S2 Pro | `fish_s2_gen` + `fish_s2_spkenc` | not checked | yes | none | text language | doc; not run |
| Drama 3 (35B MoE) | `drama3_gen` (+ `fish_s2_spkenc`) | not checked | yes | speaker tags `<|speaker:N|>` | text language | doc; not run |
| VoxCPM2 | `voxcpm2_gen` + `voxcpm2_spkenc` | not checked | yes | none | doc | doc; not run |
| YuE2, MiniMax Music 3 | `yue2_gen`, `minimax_music3_gen` | not checked | n/a | n/a | songs, not speech | out of scope |
| Hibiki (Moshi family) | `moshi` (input) + `moshi_gen` | `moshi` | n/a | n/a | FR speech to EN speech | realtime endpoint only (`tts.md:373`); not a `/tts` use |

Existing ggml-org repos (HF `pipeline_tag`): ZONOS3-Mini-GGUF, tiny-voca-GGUF, VoxCPM2-GGUF, hibiki-1b-GGUF and hibiki-2b-GGUF (audio-to-audio), Kokoro-82M-GGUF, YuE2-3B-GGUF, s2-pro-GGUF, MiniMax-Music3-GGUF, drama-3-GGUF, Soprano-1.1-80M-GGUF, chatterbox-GGUF, chatterbox-turbo-GGUF, Qwen3-TTS-12Hz-1.7B-Base-GGUF (no pipeline tag, no README).

### 2.1 The four new architecture names in catalog/llama-architectures.txt
- `kokoro`: Kokoro 82M TTS. Backbone is an ALBERT-style phoneme text model (12 shared layers, ctx 512, 5.8M params); the mmproj holds the acoustic stack and vocoder. Speakable through `/tts`, verified (24 kHz mono 16-bit, 3.25 s of speech for "Hello, this is a short test of the voice engine.").
- `tiny-voca`: 1.6M-parameter English TTS (n4ze3m/tiny-voca, phoneme encoder + mmproj synthesiser). Speakable, verified (24 kHz mono, 3.221 s clip, voice F2).
- `zonos3`: Zyphra ZONOS3 Mini, hybrid DeltaNet/attention MoE backbone, 44.1 kHz audio (doc). Speakable per docs, with voice cloning; not run.
- `moshi`: Kyutai Moshi family, used here for Hibiki (full duplex speech-to-speech translation). Not speakable via `/tts`; docs say realtime endpoint only (`tts.md:373`, `SRC/tools/server/server-realtime.cpp`). The mmproj sets `clip.has_audio_encoder` with `clip.audio.projector_type = moshi` AND `clip.has_gen_audio_encoder` with `moshi_gen` (`conversion/moshi.py:266-279`), so a verdict that only tests `clip.has_gen_audio_encoder` would wrongly call it a speaker.
- Also new in the list and relevant: `qwen3tts` and `pockettts` (in the old pin too).

### 2.2 How each is recognised from GGUF metadata
See section 3 and the real dumps in section 6. For the new four: backbone `general.architecture` is the name above; the mmproj has `general.architecture = clip`, `general.type = mmproj`, `clip.has_gen_audio_encoder = true`, `clip.gen.audio.projector_type` = `kokoro`, `tiny_voca`, `zonos3_gen`, `moshi_gen` (underscore for tiny_voca, hyphen in the backbone arch).

### 2.3 Chatterbox Multilingual (classifier-free guidance)
- Docs still say: "the multilingual variant runs classifier-free guidance with a second sequence. llama-tts sets this up by itself, but llama-server does not support it yet" (`SRC/docs/multimodal/tts.md:159`).
- Source reading, NOT tested: `common/common.cpp:1321-1325` now doubles `n_seq_max` and forces a unified KV for any model with `classifier_free_guidance`, and the chatterbox pipeline only demands a paired sequence (`mtmd-helper-gen.cpp:2381-2391`: needs `seq_id < n_seq_max/2`). With `-np 1` that condition holds (n_seq_max becomes 2). So the gate that made it impossible on the server may be gone, but the docs have not been updated. I did not download the 1.15 GB pair (`ggml-org/chatterbox-GGUF` rev a5c19d4a1377a265a3488d13d9ef53314cc06e81: `chatterbox-Q8_0.gguf` 558520640 bytes sha256 8fb23a4008577f4fab96083b04da83789934624b0675aafeb7ed72c2bfa5f8d5, `mmproj-chatterbox-F16.gguf` 595185120 bytes sha256 e2bc7506753d8f4ad6f66afe8fb27fdea4256c9a88a37386303e97e0c4a9f492), so I cannot say it works. Treat as unsupported until a test shows otherwise.

### 2.4 Pocket TTS community GGUFs (design says usable)
`Serveurperso/pocket-tts-GGUF` (rev b5a0115aee9658c110d747debb03edd548c4b9c7, licence cc-by-4.0) is a set for the separate `pockettts.cpp` engine. Real headers (ENG/hdr/pocket_*.json): `pocket-tts-english-Q8_0.gguf` has `general.architecture = pocket-tts` (hyphen) and the voices file has `pocket-tts-voices`; there is no mmproj. llama.cpp's architecture name is `pockettts` (`SRC/src/llama-arch.cpp:180`, and `catalog/llama-architectures.txt` has `pockettts`, not `pocket-tts`). So by name these files are not loadable by llama-server. I did not load one in BIN to see the exact error.

## 3. How a voice model is recognised (real keys, verified in `SRC/tools/mtmd/mtmd-impl.h` and in real headers)

Key names (`mtmd-impl.h:36,38,87,106`; `mtmd-model.cpp:88-89`, `:135-160`):
- `clip.has_audio_encoder` (bool, audio INPUT encoder)
- `clip.has_gen_audio_encoder` (bool, speech OUTPUT)
- `clip.audio.projector_type`, `clip.gen.audio.projector_type` (string)
- `clip.projector_type` is also read first as a fallback (`mtmd-model.cpp:136`), but none of the speech mmprojs I dumped use it.
- optional: `clip.gen.audio.model_variant` (ZONOS3: `keep2_plain`), `clip.gen.audio.default_voice`, `clip.gen.audio.sampling.{temp,top_k,penalty_repeat,penalty_last_n}`.
- `general.architecture = clip` and `general.type = mmproj` in every mmproj dumped.

Rules that held for all six real mmprojs and match the design:
- Speaks: mmproj with `clip.has_gen_audio_encoder = true`; `clip.gen.audio.projector_type` names the family.
- Clones: `clip.has_audio_encoder = true` and `clip.audio.projector_type` ends `_spkenc` (qwen3tts_spkenc, chatterbox_spkenc, zonos3_spkenc verified). Do NOT use `clip.has_audio_encoder` alone: Moshi/Hibiki and the input-only audio mmprojs (LFM3, Gemma, Voxtral, ...) set it too.
- Backbone `general.architecture` does not identify a voice model: `qwen3` (Soprano) and `gpt2` (Chatterbox Turbo) are ordinary text architectures; `llama` for Chatterbox Multilingual. Dedicated names: `qwen3tts`, `kokoro`, `tiny-voca`, `zonos3`, `pockettts`.
- Two files are still needed for every family: the conversion scripts always produce a TextModel plus an MmprojModel (`conversion/soprano.py:51`, `kokoro.py:333`, `tiny_voca.py:356`, `zonos3.py:340`, `chatterbox.py:304`, `qwen3tts.py`, `pockettts.py`), and a backbone alone gives 501 on `/tts` (verified). No single-file family found.
- Header reading: KV block of each real mmproj ends between byte 763 and 1918, so an 8 MiB ranged read is more than enough. Backbone KV blocks do NOT fit a small read in general: Kokoro 38,510,773 bytes (pronunciation dictionary), tiny-voca 5,751,344, Qwen3-TTS 6,011,858, Chatterbox Turbo 2,145,142. `general.architecture` is the first KV in all dumps, so it is safe to read from a short prefix, but a generic parser must tolerate truncation (mine marks `truncated_in_8MiB`; Kokoro's 8 MiB read parsed 38 of 52 keys).

## 4. Real run: Soprano 1.1 80M

Repo `ggml-org/Soprano-1.1-80M-GGUF`, rev `29f9f7b1871033ff9f35aa08cc6c44d2f324809a`. Files (git-ignored, `git check-ignore` hit `.gitignore:10:/.cache`):

| Path | Size | sha256 (matches HF API lfs.oid) |
|---|---|---|
| /home/user/harnessUI/.cache/models/voice/Soprano-1.1-80M-Q8_0.gguf | 84921216 | 749b45e4cfecdde096d15def0ad9311453dcaff2ad44685278281e1d0d48bb2a |
| /home/user/harnessUI/.cache/models/voice/mmproj-Soprano-1.1-80M-F16.gguf | 60821216 | 6ffe378cf5a89512bcd78d87f1b0bbcc95f76afdddaab44896bc11f144c08286 |

Also downloaded (extra, same folder, hashes verified against the API): `Kokoro-82M-F32.gguf` 61774240 (be19298184f1a2577eb20e4689f1e2b315cbf474c39e113f192991fef3c85c6e), `mmproj-Kokoro-82M-F16.gguf` 208456512 (071d20f53b7c5d64b08a24bff5dfb77c2ea0df843a7c6c2356998a735ec6929d), `tiny-voca-F32.gguf` 12169280 (6cc38fe1a32ac312d906da6549a142de8cb6a2d0d1f10e63966a8f7c49be72cc), `mmproj-tiny-voca-F32.gguf` 13641888 (c70b6ba351335bb72bdd1ae42412f64490816c3accaec2a2c2990fbcfc33c48c).

Run: BIN with the app's args plus `LLAMA_API_KEY=testkey`, port 18931, `/health` 200 after 3 s (load log: model loaded 1.9 s). `GET /props` saved at ENG/props_soprano.json.
- `POST /tts {"input":"Hello, this is a short test of the voice engine.","seed":1}` gave `audio/wav`, 167980 bytes, saved ENG/soprano.wav. Header: RIFF/WAVE, PCM (format 1), 1 channel, 32000 Hz, 16 bit, data 167936 bytes = 2.624 s.
- Wall time varied a lot because of the other build on the CPU: 11.9 s (first request), 12.4 s, 6.6 s (pcm), 4.5 s (pcm16, short text), 2.47 s and 0.46 s for a 6.0 s clip streamed. The design's 13.6x real time is consistent with the fastest runs (6.0 s of audio in 0.46 s is about 13x); the slow ones are contention, not the engine. Treat as unmeasured.
- `response_format: pcm`: 335872 bytes, `Content-Type: audio/pcm;rate=32000;encoding=float;bits=32` (saved ENG/soprano.pcm). `pcm16`: 69632 bytes, signed-int 16 bit.
- `stream: true`: 200 chunked, whole audio delivered in one burst (see 1.4); ENG/soprano_stream.wav (385068 bytes, 6.016 s) and soprano_stream.pcm.
- Server killed afterwards (`pgrep llama-server` empty). Kokoro and tiny-voca runs were also killed.
- Also saved: ENG/kokoro.wav, tv.wav, k_bm.wav, k_speed.wav, k_fr.wav and the server logs srv*.log.

## 5. Catalog pins

All repos below exist, none gated, rev = 40-hex of `main` from `https://huggingface.co/api/models/<repo>` (`sha`). Tree data: ENG/tree_*.json, ENG/info_*.json.

### 5.1 The three suggested models (file sizes unchanged from the design)
| Repo | Rev of main | File | Bytes | sha256 |
|---|---|---|---|---|
| ggml-org/Qwen3-TTS-12Hz-1.7B-Base-GGUF | ca27d74bc954b73dadab5b71ca265d87fc861a7c | Qwen3-TTS-12Hz-1.7B-Base-Q4_K_M.gguf | 1035965280 | 8d18c94acb2addd042f97da63c98be144eafa76d0d9495177eab65130cf85129 |
| | | mmproj-Qwen3-TTS-12Hz-1.7B-Base-Q8_0.gguf | 446422912 | 6fd65188839bcd6ecc91b277ad471e22a0edfada4699a0fe82f1165c18cfcce2 |
| ggml-org/chatterbox-turbo-GGUF | 66f0393558d0ac1e0337e23a4d15f26e8eca0e12 | chatterbox-turbo-Q8_0.gguf | 481791712 | c3b93d3c65327ef5affbdf6c7975475782bb29bc70357c7e863e2d564cadf70f |
| | | mmproj-chatterbox-turbo-F16.gguf | 555371392 | de86b2ead959ba7ffc487ac2ba278e99aed0ef3b5bd04f083352b36c9b86738f |
| ggml-org/Soprano-1.1-80M-GGUF | 29f9f7b1871033ff9f35aa08cc6c44d2f324809a | Soprano-1.1-80M-Q8_0.gguf | 84921216 | 749b45e4cfecdde096d15def0ad9311453dcaff2ad44685278281e1d0d48bb2a |
| | | mmproj-Soprano-1.1-80M-F16.gguf | 60821216 | 6ffe378cf5a89512bcd78d87f1b0bbcc95f76afdddaab44896bc11f144c08286 |

Other files in those repos: Qwen3-TTS has Q8_0 (1847874400, ac7931aeb2e7aad1a6ed6602d353a5679c9d096b18ce8204ac730a8408d572e1) and bf16 backbones and a bf16 mmproj; Chatterbox Turbo has BF16 backbone; Soprano has F32 backbone (319015808). Each repo also holds `convert.log` and, for the two newer ones, `.src_sha`.

Licences:
- Soprano: `apache-2.0` (model card front matter; base_model `ekwek/Soprano-1.1-80M`).
- Chatterbox Turbo: `mit` (front matter; base_model `ResembleAI/chatterbox-turbo`).
- Qwen3-TTS GGUF repo: the repo has NO README (`raw/main/README.md` is 404) and no licence in the API. The backbone GGUF header says `general.license = apache-2.0`, and the upstream `Qwen/Qwen3-TTS-12Hz-1.7B-Base` card says `apache-2.0`. So the licence is known from the GGUF and upstream, not from the repo's card.
- Last modified (HF): Qwen3-TTS 2026-08-03, Chatterbox Turbo 2026-11-05, Soprano 2026-11-16. The design's note that Chatterbox Turbo upstream was retired in August 2026 I could not check; the ggml-org repo is still there.

### 5.2 A better small default? Kokoro (and tiny-voca) are speakable and verified
| Repo | Rev | File | Bytes | sha256 | Licence |
|---|---|---|---|---|---|
| ggml-org/Kokoro-82M-GGUF | ed4a98eab16351c7d803ff011e88267a5b036666 | Kokoro-82M-F32.gguf | 61774240 | be19298184f1a2577eb20e4689f1e2b315cbf474c39e113f192991fef3c85c6e | apache-2.0 (card) |
| | | mmproj-Kokoro-82M-F16.gguf | 208456512 | 071d20f53b7c5d64b08a24bff5dfb77c2ea0df843a7c6c2356998a735ec6929d | |
| ggml-org/tiny-voca-GGUF | cd50a37f77b8b75923624e1d70f9ea202fe4e969 | tiny-voca-F32.gguf | 12169280 | 6cc38fe1a32ac312d906da6549a142de8cb6a2d0d1f10e63966a8f7c49be72cc | apache-2.0 (card) |
| | | mmproj-tiny-voca-F32.gguf | 13641888 | c70b6ba351335bb72bdd1ae42412f64490816c3accaec2a2c2990fbcfc33c48c | |
| ggml-org/ZONOS3-Mini-GGUF (not downloaded) | 932e429e3c75b5eda8325bf9c21f6c3d2b3059e2 | ZONOS3-Mini-Q8_0.gguf | 854726208 | 60568efc88e2f9231f4f5c061e246421f575986642d72ab9ae68f77d6cf76be4 | apache-2.0 (card) |
| | | mmproj-ZONOS3-Mini-F32.gguf | 1142502880 | aeeb92325b4b6927bef656390b78e1246148065f947d8b59c2663557a809414d | |

- Kokoro: about 270 MB total, 54 built-in voices, no cloning, 24 kHz, English text only for text-to-phonemes. Measured 3.25 s of speech in 2.0 s wall on a contended CPU (about 1.6x real time at worst; Soprano's best was about 13x). Context is 512 tokens; the template splits text over 510 phonemes at sentence ends (doc). Kokoro only has an F32 backbone; the mmproj F16 is the only mmproj.
- tiny-voca: 26 MB, 2 voices, English. I ran it once, not timed.
- Whether Kokoro is a "better" default is a judgement: it gives a choice of voices at 270 MB with one set of weights, Soprano gives one voice at 146 MB and is much faster. Facts above are what I can back.
- Kokoro and tiny-voca both need the voice (or the first voice default) from `/props` and have no cloning, so Create with a reference clip still needs Qwen3-TTS, Chatterbox Turbo or ZONOS3.

## 6. Real mmproj header dumps

Parser: ENG/ggufhdr.py, run with `python3 -I`. Ranged GET of the first 8 MiB (`curl -r 0-8388607`) of each pinned file at its rev; JSON dumps in ENG/hdr/. Arrays are summarised (`len`, first 8), strings over 160 chars truncated. Key subset below (full dumps have every KV).

| File | `general.type` | `general.architecture` | `clip.has_audio_encoder` | `clip.audio.projector_type` | `clip.has_gen_audio_encoder` | `clip.gen.audio.projector_type` | other speech keys | KV bytes |
|---|---|---|---|---|---|---|---|---|
| mmproj_qwen3tts.json (Q8_0, file_type 7) | mmproj | clip | true | `qwen3tts_spkenc` | true | `qwen3tts_gen` | audio.num_mel_bins 128; gen.audio.embedding_length 1024, block_count 5, head_count 16, head_count_kv 8; no general.name | 1235 |
| mmproj_chatterbox_turbo.json (F16, file_type 1) | mmproj | clip | true | `chatterbox_spkenc` | true | `chatterbox` | audio.num_mel_bins 80, block_count 0; gen.audio.block_count 6, head_count 8; general.name chatterbox-turbo | 1300 |
| mmproj_soprano.json (F16) | mmproj | clip | absent | absent | true | `soprano` | gen.audio.projection_dim 512, embedding_length 768, feed_forward_length 2304, block_count 8 | 763 |
| mmproj_kokoro.json (F16) | mmproj | clip | absent | absent | true | `kokoro` | gen.audio.default_voice `af_heart`, block_count 3, projection_dim 768 | 1123 |
| mmproj_tiny_voca.json (F32, file_type 0) | mmproj | clip | absent | absent | true | `tiny_voca` | gen.audio.default_voice `M2`, block_count 5 | 1124 |
| mmproj_zonos3.json (F32) | mmproj | clip | true | `zonos3_spkenc` | true | `zonos3_gen` | gen.audio.model_variant `keep2_plain`, default_voice `Savannah_en-American_F_1`, audio.num_mel_bins 80 | 1918 |

Verdict consequences from real data:
- Soprano, Kokoro and tiny-voca have no `clip.has_audio_encoder` key at all (absent, not false): the code must treat a missing key as false.
- `clip.audio.projector_type` is absent when there is no input encoder; Chatterbox Turbo's `chatterbox_spkenc` shows cloning is optional (it also has a built-in voice).
- Number types: `clip.*.layer_norm_epsilon` is float32 (values like 9.999999747378752e-06); `general.file_type` uint32 (1 = F16, 7 = Q8_0, 0 = F32).

Backbone headers (ENG/hdr/backbone_*.json, `backbone_kokoro_fullfile.json` from the local complete file):
| File | `general.architecture` | `general.type` | other |
|---|---|---|---|
| Qwen3-TTS Q4_K_M | qwen3tts | model | `general.license` apache-2.0, `qwen3tts.context_length` 32768, file_type 15, no general.name |
| Chatterbox Turbo Q8_0 | gpt2 | model | license mit, `gpt2.context_length` 8196, tokenizer pre `gpt-2` |
| Soprano Q8_0 | qwen3 | model | license apache-2.0, `qwen3.context_length` 1024, tokenizer pre `soprano` |
| Kokoro F32 | kokoro | model | `kokoro.context_length` 512, has `tokenizer.chat_template.tts` |
| tiny-voca F32 | tiny-voca | model | `tiny-voca.context_length` 512, has `tokenizer.chat_template.tts` |
| ZONOS3 Q8_0 | zonos3 | model | `general.languages` 43 entries, `zonos3.context_length` 32768, has `tts` template |
| Chatterbox Multilingual Q8_0 | llama | model | `llama.classifier_free_guidance = true`, block_count 30 |

## 7. Table: design section 5 says / b12774 does

| # | Design section 5 / 6.2 says | b12774 does |
|---|---|---|
| 1 | engine pinned at `b12110` | b12774, commit 171527522610996f5f0acf12334e185156ca8f44, `--version` 1.1.0-dev build 12774 |
| 2 | `POST /tts` only | `/tts` plus OpenAI aliases `POST /v1/audio/speech` and `/audio/speech` (wav and pcm only, pcm there means signed 16-bit; mp3 and sse rejected with 400) |
| 3 | `GET /props` -> `modalities.audio` says whether the loaded model can speak | WRONG: `modalities.audio` is audio input and is false for Soprano, Kokoro, tiny-voca. Speech output is `GET /v1/models` `architecture.output_modalities == ["audio"]`; `/health` and `/props` look healthy even with no mmproj, where `/tts` is 501 |
| 4 | `voices` from `GET /props` | still true; key only exists when the model has voices (Kokoro 54, tiny-voca 2, none for Soprano). Voice names are not in GGUF KV |
| 5 | fields: input, lang, voice, speaker_ref(_b64), seed, n_predict, repeat_penalty, top_k, top_p, response_format, stream | all still there, plus `raw_prompt`, `speaker_ref_text`, `temperature`, `speed`, `loudness`, `cfg_scale`, `flow_steps`, aliases `prompt` and `max_tokens` |
| 6 | `n_predict` default 512 | schema default -1 = model's own limit, 512 for most pipelines, unlimited (model stops itself) for some |
| 7 | `response_format` wav or pcm; pcm = float32 mono, rate in Content-Type | wav, pcm, pcm16 (new). Content-Type is `audio/pcm;rate=R;encoding=float;bits=32` (+ `;channels=N` if stereo) or `encoding=signed-int;bits=16`. WAV from Soprano is 16-bit integer PCM mono 32 kHz |
| 8 | predefined voice and speaker_ref cannot be combined | still: 400 with `"voice" and "speaker_ref" cannot be used together` |
| 9 | unknown voice | 400 on a model with voices; silently ignored (200) on a model without voices. A model with voices and no `voice` uses the first voice |
| 10 | streaming: Qwen3-TTS first audio at 12.4 s of 16.2 s, Chatterbox none until end | Soprano and Kokoro verified: chunked response but the whole audio arrives in one burst (ttfb equals total). Header sizes exact there. Qwen3-TTS and Chatterbox streaming not re-measured |
| 11 | families: Qwen3-TTS, Chatterbox Turbo, Soprano, Pocket TTS, LFM3-Audio; Chatterbox Multilingual unsupported | adds Kokoro, tiny-voca, ZONOS3, Fish Audio S2 Pro, Drama 3 (35B), VoxCPM2 (speech), YuE2 and MiniMax Music 3 (songs), Hibiki (realtime only, not `/tts`) |
| 12 | architectures `kokoro`, `zonos3`, `moshi`, `tiny-voca` not discussed | kokoro, tiny-voca verified speakable and recognisable; zonos3 speaks per docs (not run); `moshi` is Hibiki, realtime endpoint only |
| 13 | Chatterbox Multilingual "needs CFG, not on the server" | docs unchanged (`tts.md:159`) but `common/common.cpp:1321-1325` now doubles `n_seq_max` for CFG models, so `-np 1` may pass the pipeline's check. Not tested (1.15 GB). Treat as unsupported until tested |
| 14 | Pocket TTS ready GGUF `Serveurperso/pocket-tts-GGUF` | those files have architecture `pocket-tts` (not llama.cpp's `pockettts`), and no mmproj: they are for pockettts.cpp, not llama-server (by name, not run). No ggml-org Pocket TTS repo found |
| 15 | voice model = backbone + mmproj; `clip.has_gen_audio_encoder`, `clip.gen.audio.projector_type`, clones via `clip.has_audio_encoder` + `_spkenc` | confirmed on six real mmprojs. Add: keys can be absent (not false); `moshi` mmproj has `clip.has_audio_encoder` without being a cloner; no single-file family exists; a backbone alone gives a text-looking server with `/tts` 501 |
| 16 | backbone arch is qwen3tts, qwen3 (Soprano), gpt2 (Chatterbox) | confirmed; add kokoro, tiny-voca, zonos3, pockettts, and `llama` (Chatterbox Multilingual) |
| 17 | `-c` etc. per `build_args` | whole app arg set accepted by both Soprano and Kokoro. `-c` is capped to training context (Soprano 1024, Kokoro/tiny-voca 512) with a warning. No flag had to be removed (save-memory KV quant, `-t`, GPU placement not tested) |
| 18 | file sizes: Qwen3-TTS Q4_K_M 1,035,965,280 and Q8_0 mmproj 446,422,912; Chatterbox Q8_0 481,791,712 and F16 555,371,392; Soprano 84,921,216 and 60,821,216 | all unchanged and exact; sha256 now recorded in section 5 |
| 19 | Soprano 32 kHz, 13.6x real time | 32 kHz confirmed (mono 16-bit WAV). Speed: 6 s of audio in 0.46 s in the quietest run; other runs slower from CPU contention, not re-measured cleanly |
| 20 | Qwen3-TTS licence Apache-2.0 | no licence in the repo (no README); Apache-2.0 from the GGUF header and upstream card |
| 21 | Chatterbox Turbo "upstream retired August 2026" | not checkable here; ggml-org repo present, modified 2026-11-05 |

## 8. Not verified
- Qwen3-TTS, Chatterbox Turbo, ZONOS3, LFM3-Audio, Pocket TTS, Fish S2, Drama 3, VoxCPM2: never loaded, so their `/props` voices, cloning behaviour, speeds and streaming behaviour are from docs and source only.
- Chatterbox Multilingual on llama-server (see 2.3).
- Whether Pocket TTS community GGUFs produce a load error in BIN (judged only from the architecture string).
- Streaming on a model that really streams (README's `0xFFFFFFFF` header claim).
- Everything GPU: Vulkan, CUDA and Metal placement, `--device` values other than `none`, memory fit.
- `/props` `modalities.audio` for the cloning models (qwen3tts, chatterbox, zonos3). Source suggests it is true when the mmproj has an audio input encoder (`allow_audio`), not run.
- Behaviour without `--jinja`, and with the save-memory KV quant flags.
- Clean timings: the CPU was shared throughout.
