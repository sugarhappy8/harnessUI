# 0.4.0: notes for the owner

Things the implementers could not do themselves (CI workflow edits, signing, hardware runs).
Each item says which roadmap item it belongs to.

## B2: speaking instead of typing

### The speech model chosen

- **Qwen3-ASR 0.6B, Q8_0**, from `ggml-org/Qwen3-ASR-0.6B-GGUF` at revision
  `b98bf4381df3b400b929dcaff0dc83b6dafe221b`: `Qwen3-ASR-0.6B-Q8_0.gguf` (804,749,536 bytes) and
  `mmproj-Qwen3-ASR-0.6B-Q8_0.gguf` (214,392,544 bytes), each pinned by SHA-256 in
  `catalog/models.json` (`dictation` section). ggml-org is llama.cpp's own organisation on
  Hugging Face (the lead's decisions prefer the official Qwen or the ggml-org repository), so its
  conversion is made by the project whose engine the app pins. The mmproj's projector type is `qwen3a`, which the pinned build's mtmd has.
- **Licence:** Apache 2.0 (the upstream `Qwen/Qwen3-ASR-0.6B` model card at a pinned revision),
  which reuses the bundled Apache text. Please review the licence wording as you do for the
  voice models.

### The catalog needs signing at release

- The `dictation` section is in the bundled `catalog/models.json`, which the app trusts as it
  is compiled in. `sequence` is unchanged (5). The release workflow signs the catalog as usual;
  nothing else is needed for the bundled copy.
- A catalog served from the releases with the same `sequence` is not taken over the bundled one,
  so an app that already has sequence 5 from 0.3.x keeps its old catalog (with no `dictation`
  section) until a release publishes a higher sequence. If A4 bumps `sequence` and re-signs, the
  speech model rides along; otherwise bump it when you sign 0.4.0 and update the test
  `the_bundled_catalog_has_voices_at_sequence_5` in `crates/models/src/catalog.rs`.

### CI step to add (not done: workflow edits are yours)

Done in 0.5.0: see ci.yml.

The contract test `crates/runtime/tests/llama_dictate.rs` skips while `TEST_ASR_GGUF` and
`TEST_ASR_MMPROJ` are unset. To run it in CI, mirror the voice model's lines in
`.github/workflows/ci.yml`:

- in the job that runs `python3 -I scripts/fetch_test_voice_test.py`, beside it:
  `python3 -I scripts/fetch_test_asr_test.py`;
- in the contract job and the per-target llama job, add `scripts/fetch_test_asr.py` to the cache
  key's `hashFiles(...)` list, and beside the `fetch_test_voice.py` step:
  `python3 scripts/fetch_test_asr.py .cache/models/asr >> "$GITHUB_ENV"` (about 1.02 GB).

### Still to check by hand (needs a microphone)

- Windows 11 (WebView2): the first press with no model says where to get it and asks for no
  permission; after the download, press and hold Ctrl+Shift+Space, speak, let go; the words land
  in the box. The AudioWorklet loads under the page's CSP and Trusted Types (if it does not, the
  microphone line says "The microphone didn't start"). Settings > Privacy & security >
  Microphone switched off gives the "can't use the microphone" line. Esc throws a recording
  away. Attach an MP3 and press *Turn into text*. The engine stops 5 minutes after its last use
  and quitting leaves no `llama-server`.
- macOS 13.3 or later (WKWebView): the system prompt shows the `NSMicrophoneUsageDescription`
  text from `src-tauri/Info.plist`; the ad-hoc-signed bundle records. A Developer ID build with
  the hardened runtime will also need the `com.apple.security.device.audio-input` entitlement.
- The model on the pinned engine was not run here: the contract test and a by-hand dictation
  settle the output format (`clean_transcript`), the context size (`DICTATE_CTX` = 4096) and the
  30-second piece length.
