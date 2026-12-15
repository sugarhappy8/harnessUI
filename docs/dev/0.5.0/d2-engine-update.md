# D2: Updating Both Engines (llama.cpp v1.1.1 / b12977 & stable-diffusion.cpp master-1247-bb5af6a)

**Status:** Approved by owner (OD-33 = YES) and implemented in 0.6.0.
**Design target:** `docs/dev/0.5.0/added/engine.md` §3 (D2.1–D2.5).

## 1. Selected Builds

### llama.cpp
- **Previous pin:** `v1.1.0` (`b12774`, commit `171527522610c324a722a1b43e7c6496b2eb6cc5`), ROCm `lemonade-b1390` (upstream commit `15fcfc735399...`).
- **New pin:** **`v1.1.1`** (`b12977`, commit `1579b02545274244eb159d204218d8dfab37baf0`).
  - Checked via `git ls-remote --tags https://github.com/ggml-org/llama.cpp` and HTTP HEAD verification (`python3 scripts/fetch_llama.py verify-packs`):
    - Windows Vulkan + CPU: `llama-b12977-bin-win-vulkan-x64.zip` (43,435,989 bytes, SHA-256 `6772ff4e3555df95958a2d2f6a206b7f07c4be76e92d0795ef6b8685c3774bb1`)
    - Windows CUDA 13.5: `llama-b12977-bin-win-cuda-13.5-x64.zip` (234,761,095 bytes, SHA-256 `dd2c43dd365a8b0101e9917e6499d04a06403c4e24432a35733223b56c6976c4`) + `cudart-llama-bin-win-cuda-13.5-x64.zip` (426,314,199 bytes, SHA-256 `4ec99e9b4a0730b731963c4855499a11b208f7da3b0f47c1365dd722854dc825`, total 0.66 GB)
    - Linux dev CPU: `llama-b12977-bin-ubuntu-x64.tar.gz` (23,770,604 bytes, SHA-256 `35bf2a4835853463078986b687f000433d9d2524c28791df18f62a9d614f07d5`)
    - macOS: Apple silicon (`macos-aarch64`) static build from commit `1579b02545274244eb159d204218d8dfab37baf0`. Intel macOS (`macos-x86_64`) dropped in 0.6.0 per OD-34 / F7.
  - **ROCm pack:** updated to **`lemonade-b1409`** (`llama-b1409-windows-rocm-gfx120X-x64.zip`, 711,023,061 bytes / 0.71 GB, SHA-256 `5619cb7b4be5c015a09241c0fa1158d52dafc4395e62a094fbedd3cbdbe111be`, verified against upstream `checksums.txt`, upstream llama.cpp commit `17cc84664dc95481dbd1dd3bf207a67a81261269`).
    - Why ROCm moved too: `v1.1.1` (`b12977`) added 3 architectures (`clef-omni`, `minicpm5_moe`, `ergo`, total 185 in `catalog/llama-architectures.txt`). `lemonade-b1390` lacked them, failing `crates/models/src/arch.rs::the_rocm_download_knows_every_architecture_the_list_claims`. `lemonade-b1409` knows all 185 architectures plus 3 more (188 total in `catalog/llama-architectures-rocm.txt`), keeping the ROCm superset invariant intact.

### stable-diffusion.cpp
- **Previous pin:** `master-1106-532d2c1` (build 1106, commit `532d2c15c430a785a712b2d94281f04e733008a4`).
- **New pin:** **`master-1247-bb5af6a`** (build 1247, commit `bb5af6a8ae0eb55b76586a1b0874e11dfdd701b3`).
  - Submodules: `ggml` moved to `5db9ef67837ac4595b7d1470ef8070bf6c69b0f3`; `thirdparty/libwebp` (`0c9546f7efc61eac7f79ae115c3f99c91c21c443`) and `thirdparty/libwebm` (`5bf12267eea773a32fcf4949de52b0add158a8d5`) unchanged.
  - Windows Vulkan pack (`studio-vulkan`, folder `sd-1247`): `sd-master-bb5af6a-bin-win-vulkan-x64.zip` (32,690,540 bytes, SHA-256 `e7eb629d08ba95cb8352e4262e6c11f9151db61631c83619287dc916ca7cb59e`).
  - Past `master-1206`, so `sd-server` now ships `--api-key-file`, `--cors-origins`, and `--no-media-view` ready for future D4 work.

## 2. Security Audit

### llama.cpp (`b12774` -> `b12977` / `v1.1.1`)
- **Launch flags (`crates/runtime/src/llama/launch.rs`):** Diffed genuine `llama-server --help` from `b12977` against `b12774`. Every single flag passed by `build_args` (`--host`, `--port`, `--no-webui`, `--no-slots`, `--offline`, `--jinja`, `--cors-origins none`, `--no-context-shift`, `--video-ffmpeg-dir no-ffmpeg`, `-a`, `-m`, `--mmproj`, `-c`, `-np`, `--ctx-checkpoints`, `--device`, `-ngl`, `--fit`, `-fitt`, `--cpu-moe`, `--n-cpu-moe`, `-nkvo`, `-t`, `-fa`, `-ctk`, `-ctv`, `-lm`, `--cache-ram`, `--reasoning-budget`, `--spec-type`, `-md`) is unchanged in spelling and semantics; only the version header line moved from `v1.1.0` to `v1.1.1`. Verified by `llama::launch::tests::every_flag_is_in_the_help_text` and `llama::lock::tests::the_help_fixture_names_the_locked_build`.
- **Host / CORS / Managed-child exposure:** `--cors-origins none` and managed-child browser-header rejection (`Browser requests must go through the router`) remain active.
- **Environment scrubbing (`crates/runtime/src/spawn.rs`):** Continues to scrub all `LLAMA_ARG_*` and `GGML_BACKEND_PATH` variables and set `GGML_NO_BACKTRACE=1`.
- **Build-time network safety (`macos-aarch64`):** `cmake_flags` keep `-DLLAMA_BUILD_UI=OFF`, `-DLLAMA_USE_PREBUILT_UI=OFF`, `-DBUILD_SHARED_LIBS=OFF`, `-DGGML_METAL_EMBED_LIBRARY=ON`, `-DGGML_NATIVE=OFF`, `-DLLAMA_BUILD_IS_DEV=OFF`. No build option fetches external assets.

### stable-diffusion.cpp (`master-1106-532d2c1` -> `master-1247-bb5af6a`)
- **Windows zip contents & PE import check:** Real PE import table parsed from `sd-master-bb5af6a-bin-win-vulkan-x64.zip` (27 entries total, 21 kept by `keep_files`).
  - `sd-cli.exe` newly imports Windows system DLLs `WS2_32.dll` and `CRYPT32.dll` (both already in `is_windows_system_dll` in `crates/runtime/src/sd/lock.rs`).
  - `stable-diffusion.dll` newly imports `libwebpdemux.dll` (already matched by `keep_files` glob `"libwebp*.dll"`).
  - `sd-server.exe`, `start-server.bat`, `start-server.sh` remain dropped from the extracted pack.
  - All `windows_imports` invariants verified by `crates/runtime/src/sd/lock.rs` tests and `scripts/fetch_sd_test.py`.
- **`sd-cli` flags (`crates/runtime/src/sd/args.rs`):** Checked against the genuine `sd_help.txt` recorded from `master-1247-bb5af6a` (`sd::args::tests::every_flag_is_in_the_help_text`).
- **macOS build flags (`macos-aarch64`):** Static build with `-DSD_METAL=ON`, `-DGGML_METAL=ON`, `-DGGML_METAL_EMBED_LIBRARY=ON`, `-DSD_SERVER_BUILD_FRONTEND=OFF`, `-DCMAKE_OSX_DEPLOYMENT_TARGET=13.3`.

## 3. Threats and Failures

- **New upstream defaults:** Mitigated by diffing `--help` output verbatim and keeping explicit overrides for `--host`, `--no-webui`, `--no-slots`, `--offline`, `--cors-origins none`, `--video-ffmpeg-dir no-ffmpeg`, and `-np 1`.
- **Missing Windows runtime DLLs:** Mitigated by parsing the real PE import tables of every kept binary in the Windows zip into `sd.lock.json` (`windows_imports`) and enforcing coverage via `runtime::sd::lock` unit tests.
- **ROCm architecture drift:** Mitigated by bumping ROCm to `lemonade-b1409` and enforcing the superset check in `crates/models/src/arch.rs`.
- **Upgrading existing installs:** Each pack folder carries the build number (`cuda-b12977`, `rocm-b1409`, `sd-1247`), so older packs are surfaced cleanly as "from an older version of the app" with a one-click removal button instead of loading mismatched DLLs.

## 4. Owner Decisions & Steps

- **OD-33:** Approved by owner (go for both engine upgrades in 0.6.0).
- **D2.2–D2.4 (implemented on branch `0.6.0`):**
  - D2.2 (T3): Updated `llama.lock.json`, `catalog/llama-architectures*.txt`, `crates/runtime/tests/fixtures/llama_server_help.txt`, `crates/runtime/src/llama/{lock,launch}.rs`, and ran verification checks.
  - D2.3 (T3): Updated `sd.lock.json`, `crates/runtime/tests/fixtures/{sd_win_pack_listing,sd_help,sd_fixtures_build}.txt`, `catalog/sd-recipes.json`, `crates/runtime/src/sd/lock.rs`, and `scripts/notices.py` / `THIRD-PARTY-NOTICES.md`.
  - D2.4 (T1): Updated `ARCHITECTURE.md` §§1.1, 2, 7.1, 7.3, 7.9, 7.10, 16, `README.md`, `scripts/docs_test.py`, and `CHANGELOG.md`.

## 5. Owner Hardware Verification Sheet (D2.5)

This Linux build environment cannot test Metal on Apple silicon, Windows Vulkan/CUDA/ROCm packs, or full-size models. Before tagging the final release, verify on real hardware and record in `docs/dev/0.5.0/measurements.md`:

1. **M5 Mac (Metal):** Time one FLUX.3 Klein picture from pressing *Create* until it shows on `master-1106-532d2c1` vs `master-1247-bb5af6a`, keeping prompt, seed, and size identical.
2. **Windows PC (Vulkan):** Note the speed shown after loading Qwen 3.8 27B and time one long answer on `b12774` vs `b12977`.
3. **Windows PC:** Start loading a large model and press *Stop* mid-load; confirm the load ends within a few seconds.
4. **Windows PC:** Load Inkling 2 fully on the graphics card with a long context; confirm it loads and answers and that the fit estimate is within automatic step-down range.
5. **Both machines:** Generate one Studio picture with the Windows Vulkan pack (`sd-1247`); on the Mac get one chat reply, generate one Voice clip, and run one speech-to-text recording.
