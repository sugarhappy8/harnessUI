# Known defects and unfinished features at v0.2.2 (harnessUI)

Method: read-only code reading at /home/user/harnessUI (HEAD fb3936e, "Release 0.2.2"). Nothing was built or run.
"Verified" = the code at this tree shows it. Sizes: S < 50 lines, M a few files, L a subsystem.
Paths are relative to /home/user/harnessUI.

## Totals

D1-D17 (17 claims, D17 has 4 sub-claims): 16 still true, 0 not a defect, 1 partly undetermined (D8 runtime effect).
Extra items found in sources A/B/C/E/F: 14 more (see table rows X1-X14).
Overall: 30 still true, 1 not a defect (SECURITY.md contact placeholder), 3 could not determine.

## Table (ranked by user impact)

| # | Item | Status | Effect on screen | Size | Needs owner? |
|---|------|--------|------------------|------|--------------|
| 1 | D11 No minimum-app-version guard on the signed catalog; 0.2.0/0.2.1 refuse the whole companion table when sequence is raised | TRUE | Old installs lose every "extra file" (Studio shows "No file yet", Download dead) after one catalog refresh | M | YES (re-sign, publish plan) |
| 2 | D3 File with no kind and no task tag shows Download, refused only on click | TRUE | A Download button that cannot work | S | no |
| 3 | D2 Failed header offers "Try again" for a load that cannot succeed | TRUE | A button that repeats a certain failure | S | no |
| 4 | D4 / X1 Compare reads only the smallest file; helper => "Not checked" for a good repo (and fit sized from the helper) | TRUE | Wrong statement about a good repository | S | no |
| 5 | D6 Installed row of a speech / early-layout file reads normal until load | TRUE | "Use" enabled, then load fails | S-M | no |
| 6 | X2 Repo whose smallest file is fine but another file is an early layout: no box, click refuses | TRUE | Download offered for a file that is refused after click | M | no |
| 7 | D5 "tools" badge dropped on many chat repos (header read stops before chat template; listing ignored) | TRUE (mechanism); 61% figure not in repo | Page says no tools support when the model has it | S | no |
| 8 | D12 Third-party notices lack cpp-httplib, BoringSSL, miniaudio, subprocess, xxhash | TRUE | Licence-notice omission in a shipped installer | S-M | decide scope |
| 9 | D9 stabilityai-ai-community licence link is a ComfyUI repackager README | TRUE | Licence shown before download links to the wrong text | S + re-sign | YES (catalog signing) |
| 10 | D10 Companion pins from third-party re-uploads of gated repos | TRUE | Provenance/licence risk; not visible on screen | M | YES (policy) |
| 11 | D1 Model opened from disk, or row saved without kind, not dimmed in picker | TRUE | Pick refused with right words after click | S | no |
| 12 | D8 LongCat Image Edit + GGUF text encoder gets no vision projector | TRUE (recipe has no slot); runtime failure not run | Edit with reference image probably fails or ignores image | M | no |
| 13 | D15 Studio page: raw badge text in summary; several choices share one file name | TRUE (unchanged since 0.2.1); "No file yet" half was fixed in 0.2.2 | Odd text; indistinguishable choices | S | no |
| 14 | D16a Ideogram 4 needs a second model file the person chooses | TRUE | Cannot be set up by one Download | M | no |
| 15 | D16b Bare SD 1.x/2.x/SDXS UNet cannot be set up | TRUE | Dead end with an honest sentence | M (SD1/SDXS), L-ish (SD2) | no |
| 16 | D14 Flaky Studio test reads fake engine counter right after status change | TRUE | CI flake only | S | no |
| 17 | D13 HF replies not gzip (search page ~0.8 MB) | TRUE | Slower chat search | S-M | no |
| 18 | D7 "It is a “kind” model" wrong article for vowel kinds | TRUE | Grammar slip | S | no |
| 19 | X3 Inkling 2 on Vulkan/CUDA: memory figure omits stand-in buffer at long chats | TRUE (stated limit) | "Fits" may be too hopeful | M | no |
| 20 | X4 KV memory not ported for DSA/indexer architectures (counted as full length) | TRUE | Memory figure too high for those models | L | no |
| 21 | D17 Adapters (ControlNet, IP-Adapter, PhotoMaker), upscalers not offered | STILL A LIMIT | Not offered | L | no |
| 22 | D17 Masks only as black-and-white pictures | STILL A LIMIT | No in-app mask painting | L | no |
| 23 | D17 Sharded models cannot run | STILL A LIMIT; engine reads safetensors index | Refused | M (cheapest lift) | no |
| 24 | D17 Lumina 2, LTX-Video 0.9, HunyuanVideo 1, SVD, HiDream-I1 can't run | STILL A LIMIT (engine) | Refused | n/a | no |
| 25 | X5 README stale: Status paragraph, release-link caveats for 0.0.8/0.0.7 | TRUE | Wrong statement in README | S | no |
| 26 | X6 Browser: one profile for every chat; DNS-rebinding not caught; GET form in new tab; SW cache navigation | TRUE (documented TODO(M6)) | Security gaps | M each | decide |
| 27 | X7 Windows `launch_pipe` compile-checked from Linux only | COULD NOT DETERMINE | Browser launch on Windows | owner test | YES |
| 28 | X8 Preview "connection hint" leak (`<link rel=preconnect>` by script) | TRUE (documented) | Server name can leave from a preview | M-L | decide |
| 29 | X9 strace checker gaps (AF_UNSPEC exempt etc.) | TRUE (AF_UNSPEC confirmed; others not rechecked) | CI guard evadable | S each | no |
| 30 | X10 New runner / CUDA / ROCm not tried on real hardware; no real Inkling 2 run | TRUE | Unknown | n/a | YES (owner machines) |
| 31 | X11 Windows picture drop untried; Apple Developer ID; 0.1.0 benchmark checklist | COULD NOT DETERMINE (owner state) | - | n/a | YES |
| 32 | X12 Intel Mac Metal suggestion sized for RAM (TODO(M9)) | TRUE | Suggestion conservative | S | no |
| 33 | X13 Small TODOs: task note stored with message, evals tool-call variant, macOS monitor names, fractional clicks, English-only intent labels | TRUE | Polish | S each | no |
| 34 | X14 0.1.0 "kept for later" list (partial results charged, moderation wording, export refuses whole tree, module cycles) | TRUE (spot-checked: moderation keyword matching at studio/errors.rs:404, openai.rs:86; `file_uses` only used in tests) | Minor | S each | no |
| - | F SECURITY.md contact line placeholder | NOT A DEFECT | Now says use GitHub "Report a vulnerability" | - | check repo setting |

Could not determine (3): X7, X11, and whether private vulnerability reporting is switched on for the GitHub repo (settles F; needs the repo's Security settings). D8's runtime effect also needs one real run of sd-cli.

---

## Section per item

### 1. D11 No minimum-app-version guard (catalog sequence) - TRUE, M
Evidence:
- `crates/models/src/catalog.rs:483`: a refreshed catalog is accepted when `catalog.sequence > current_sequence`; nothing else gates it. No `min_app`/`minAppVersion` anywhere (grep of crates, src-tauri, catalog, scripts).
- `catalog/models.json`: `sequence` is 5 at v0.2.0, v0.2.1 and v0.2.2 (via `git show`), but the companions grew from 22 files (0.2.0/0.2.1) to 71 files plus `notCovered` (0.2.2).
- In 0.2.0 (`git show de75219:crates/models/src/sd/companions.rs:322`) a companion whose path does not end in `.safetensors/.sft/.gguf` makes the whole table `Err`. The 0.2.2 table has tokenizer files that are `.json` (gpt-oss, LLaDA, Ling, MOSS tokenizers). Then `crates/models/src/gen_catalog.rs:821` (same in 0.2.0) does `unwrap_or_else(... CompanionTable::default())`, i.e. an empty table.
Effect: an app on 0.2.0/0.2.1 that refreshes to a catalog with sequence 6 shows "No file yet" for every companion and Download cannot start.
Fix: add a `minApp` (or per-schema `minAppVersion`) field to the signed catalog and make `verify_refresh` skip a catalog whose minimum is above the running version (helps from 0.2.3 on only); for 0.2.0/0.2.1, publish the new catalog at a new filename/URL (the release workflow attaches `models.json` + `.minisig`; `README.md:190`) and keep the old file for them, or keep sequence 5 content-compatible (no `.json` tokenizer files in the table old apps read). Owner decision: which route, and re-signing with the updater key.

### 2. D3 File with no kind and no task tag shows Download until clicked - TRUE, S
Evidence: `crates/models/src/arch.rs:83-111` `page_architecture`: with header, listing and task all empty, `name=None`, `supported=None`, `why=None`, so the page shows Download. `src-tauri/src/hub.rs:1094-1103` `download_refusal` then refuses on click ("This file does not say what kind of model it is").
Effect: Download that always ends in a refusal.
Fix: when the smallest file's header was read and had no kind and neither listing nor task names one, return a new "unknown kind" state (supported = Some(false), why = None) so the page shows the existing `CANT_OPEN.noKind` words and no Download (they exist: `src/lib/words.ts:~320`). Distinguish "header not read (offline)" from "read, no kind".

### 3. D2 "Try again" after a load that cannot succeed - TRUE, S
Evidence: `src/components/RuntimeIndicator.tsx:410-451`: in `failed` state the button shows whenever `runtime.modelPath` exists (:439-448), whatever the cause. `runtime.error` carries `code: "load_failed"` for every load failure (`src-tauri/src/runtime_manager.rs:1547`, `models_cmd.rs:219`), so the webview cannot tell `ModelFileInvalid`/`UnknownArchitecture` (`crates/runtime/src/llama/failure.rs:26-30`, `may_succeed_on_another_backend` false) from a retryable one.
Effect: for an early-layout upload or a kind the runner lacks (dev engine/ROCm paths), the header offers a repeat that fails the same way.
Fix: put the `LoadFailure` code (it is already a serde tag) into the status DTO or `ErrorInfo.details`, and hide "Try again" for `model_file_invalid` and `unknown_architecture`. Leave "Model settings…".

### 4. D4 / X1 Compare reads only the smallest file - TRUE, S
Evidence: `src-tauri/src/hub/compare.rs:1145-1148` picks the smallest variant; `:1194` reads that header only; `file_facts` (`:732-762`) judges `engine_knows` from it alone (no kind => false) and never calls `arch::page_architecture` with listing and task as the repo page does (`hub.rs:380-389`). Same smallest-header is also used for the fit (`:1197-1199`), so a helper's KV shape sizes the verdict.
Effect: "Not checked. This file does not say what kind of model it is." (`words.ts:367`) for a good repository.
Fix: read the header of the chosen file (the click judges that file anyway), falling back to the smallest only for a hint; or pass header+listing+task through `page_architecture` and treat a no-kind header as not-read.

### 5. D6 Installed row of a speech/early-layout file reads fine - TRUE, S-M
Evidence: `src-tauri/src/hub.rs:1062-1065`: `architecture_supported` = `is_supported(stored.architecture)`; no `not_for_chat` check, and `StoredSummary` (`hub.rs:701-760`) has no `older_layout`. Kokoro/zonos3/moshi/tiny-voca are in the runner's list (CHANGELOG 0.2.2), so they read as supported. The settings dialog does read the file live (`models_cmd.rs:341-372`), so the two screens disagree. `hub.rs` also ignores `dev_engine` here.
Fix: S: in `installed_models` apply `models::arch::not_for_chat(stored.architecture)` and send `cantOpenWhy`. M: also store `older_layout` at install and backfill on first list (read headers lazily, once).

### 6. X2 A repo whose smallest file is fine and another is an early layout - TRUE, M
Evidence: ARCHITECTURE.md:995 "Not done" last clause; `hub.rs:380-389` judges `with_layout(summary.older_layout)` of the smallest file only; the click refuses (`hub.rs:1110`).
Fix: after the repository listing, read the header prefix of each variant lazily when the person selects it (per-variant `older_layout` flag in the page DTO) and grey that row; or on select, call `download_refusal` as a dry run.

### 7. D5 Missing "tools" badge - TRUE (mechanism), S
Evidence: `src-tauri/src/hub.rs:33` `HEAD_BYTES = 6 MiB`; `read_prefix` is lenient (`crates/models/src/gguf.rs:147`), so a prefix cut before `tokenizer.chat_template` gives `ModelSummary.has_chat_template=false`, `template_tools=false` (`crates/models/src/summary.rs:135-178`). `hub.rs:399-404` then prefers the summary: `summary.map_or(detail.template_tools, |s| s.template_tools)` and ignores Hugging Face's own listing (`hf.rs:1366-1372`, full `gguf.chat_template`). `has_chat_template` is written but never read anywhere (grep). Same for `template_thinking` (:402) and `compare.rs:753`.
The "about 61%" figure is not in the repo; I could not verify the number, only the mechanism.
Fix: use the summary's flags only when `s.has_chat_template`; else use `detail.template_*`. Same in compare.rs file_facts.

### 8. D12 Third-party notices - TRUE, S-M
Evidence: `THIRD-PARTY-NOTICES.md` (generated by `scripts/notices.py`, entries at :111-138) has llama.cpp, stable-diffusion.cpp, ggml, libwebp, libwebm, Oniguruma, utf8proc, nlohmann json, miniz, zip, darts-clone, stb, LLVM OpenMP, Vulkan RT, libgit2, zlib, OpenSSL (macOS), VC++ runtime. No cpp-httplib, miniaudio, subprocess.h, xxhash; BoringSSL appears only inside ring's licence text (:13833+). `strings` on the cached Linux build (`.cache/llama-linux/libllama-common.so`) shows 7,694 `httplib` symbols, so cpp-httplib is built in. I could not inspect the Windows zip (only the Linux archive is cached), so BoringSSL's presence in that build is from the claim, not checked here.
Fix: add the licence files (from the llama.cpp b12774 tree `licenses/` or LICENSE-* files) to `third_party/licenses/` and entries in `scripts/notices.py`; regenerate; `--check` in CI already guards drift. Confirm the exact list against the Windows zip's own contents.

### 9. D9 Licence link - TRUE, S + re-sign
Evidence: `catalog/models.json:1411-1413`: `"url": "https://huggingface.co/Comfy-Org/stable-diffusion-3.5/blob/934251d…/README.md"` for "Stability AI Community License Agreement"; `crates/models/src/sd/companions.rs:908-918` pins that URL and a SHA-256 of `<repo>@<commit>:<id>` (not of the text).
Fix: point at Stability's own licence text (e.g. their repo's LICENSE.md at a pinned revision) and bundle the text like apache-2.0 so the SHA-256 is of real content; update the test; bump `sequence`; re-sign (owner key). See item 1 before bumping.

### 10. D10 Third-party re-uploads of gated repos - TRUE, M
Evidence (companion `repo` list in `catalog/models.json`, section `companions.files`): `adamo1139/stable-diffusion-3.5-medium-ungated` (sd3-vae, labelled Stability community licence; an "ungated" copy of a gated repo), `Comfy-Org/stable-diffusion-3.5` (clip-g), `lodestones/Chroma` (ae-flux1, labelled apache-2.0; a FLUX VAE copy), `comfyanonymous/flux_text_encoders`, `unsloth/gemma-3-12b-it-GGUF` (Gemma terms), `PrunaAI/P-Image-OSS-Comfy`, `mradermacher/Qwen3-0.6B-Base-GGUF`, `fszontagh/LLaDA-Image*`. design.md:24,87 states the intent was "ungated sources".
Effect: not on screen; the licence label may not match the file's true origin terms (ae-flux1 especially).
Fix: owner decides the policy (accept re-uploads with a recorded origin, or pin the originals with the token path). Code side: add an `origin` field to each companion and show it next to the licence.

### 11. D1 Picker does not dim an opened-from-disk or kind-less row - TRUE, S
Evidence: `src-tauri/src/model_options.rs:141-157` `mark_cant_open` skips an entry whose path is not in `kinds` (`:150`); `kinds` is built from `m.gguf_summary["architecture"]` (`:451-458`), so a file never registered, or a row without architecture, is not in it. Choosing still refuses with the right words (`models_cmd.rs:200-231`).
Fix: for local entries not in `kinds`, read the header once (cache by path+mtime) and mark.

### 12. D8 LongCat Image Edit with GGUF text encoder - TRUE (recipe), runtime not run, M
Evidence: the engine recipe `.cache/sd/stable-diffusion.cpp-532d2c15c430/examples/server/recipes/longcat-image-edit.json` has slots diffusion_model, llm, vae, tae and no `llm_vision`; the engine's `docs/models/longcat_image.md:12` says editing with GGUF text encoders needs the mmproj passed with `--llm_vision`. The app fills only recipe slots (`crates/models/src/sd/setup.rs:299-318`); the catalog lists `qwen2.5-vl-7b-mmproj` for `longcat` (companions.files) but it is never used for that recipe.
Fix: in setup, for a recipe with `ref_images` and a GGUF `llm` and no vision slot, add `llm_vision` as an extra slot (like the "text_encoder_slots" rule at setup.rs:322+); check `runtime::sd::args` lets `--llm_vision` through. One real run of sd-cli with and without it settles whether it is needed.

### 13. D15 Studio page oddities (0.2.1 limit) - TRUE, S
Evidence: unchanged between dd9ff79 and HEAD (git diff empty for these):
- raw badge text: `src-tauri/src/studio/local_cmd.rs:558-584` `card_summary` takes the first "prose" paragraph; `is_prose` (:578) only excludes lines starting with `#`, `![`, `<`, `---`, ``` so a `[![License](…)](…)` or `|` table or `>` line is kept and shown (`ModelDetail.tsx:375`).
- shared file names: `src/components/studio/ModelDetail.tsx:149-153` `choiceLabels` falls back to the basename when a quant label repeats, so `fp16/model.safetensors` and `fp8/model.safetensors` read the same.
- "No file yet" while "Works in Studio": fixed in 0.2.2 ("Needs files").
Fix: exclude lines starting with `[`, `|`, `>`, `-`, `*`, `1.` from `is_prose` and strip markdown links; make the label the shortest distinguishing path suffix.

### 14. D16a Ideogram 4 second model file - TRUE, M
Evidence: `catalog/models.json` `companions.notCovered[0]`: recipe `ideogram4`, slot `uncond_diffusion_model`, "Studio can't pick it for you yet". Fix: pick a sibling file in the same repo by name (the unconditional one) in `setup.rs` like the high/low sibling rule (`setup.rs:285-292`); if no sibling, keep today's message.

### 15. D16b Bare SD 1.x/2.x/SDXS UNet - TRUE, M
Evidence: `notCovered` rows for sd1-checkpoint, sd1-inpainting, sd2-*, sd-turbo, sdxs, instruct-pix2pix, slot `clip_l`. SD 1.x's text encoder is OpenAI CLIP ViT-L/14, which `comfyanonymous/flux_text_encoders/clip_l.safetensors` (already pinned, 246 MB) is believed to match, so SD1/SDXS looks liftable (could not determine from code alone that sd-cli accepts it for a UNet-only SD1 file; needs one run). SD 2.x needs OpenCLIP ViT-H (about 2.5 GB, not pinned).
Fix: add `sd1`/`sdxs` to the clip-l `versions` plus `byVersion` default, drop their `notCovered` rows, run once to confirm.

### 16. D14 Flaky test - TRUE, S
Evidence: `src-tauri/src/studio/manager_tests.rs:4903-4912`: `h.wait_status(&first.id, "running")` then `assert_eq!(h.local.starts(), 1)`. In `src-tauri/src/studio/manager/lane.rs:943-956` the run is stored and emitted as Running first and `lane.provider.start_local(...)` (which pushes to `starts`, `manager_tests.rs:4328`) is called at :974. The counter can still be 0. (Same pattern at :5178 and :5240.)
Fix: replace with a bounded poll `h.wait_until(|| h.local.starts() == 1)`.

### 17. D13 HF replies not gzip - TRUE, S-M
Evidence: `Cargo.toml:74` reqwest features lack `gzip`/`deflate`; no Accept-Encoding is set except `identity` for ranged header reads (`crates/models/src/hf.rs:1145`). `async-compression` is not in `Cargo.lock` (only `flate2` transitive), so the feature adds a crate (cargo-deny, notices regen).
Fix: enable `gzip` on the API client only (keep identity on file downloads/ranges), or send `Accept-Encoding: gzip` and decode with `flate2` for the JSON endpoints. Verify the explicit identity header still wins for ranged calls.

### 18. D7 Wrong article - TRUE, S
Evidence: `src/lib/words.ts:312` `before: "It is a “"`; `:370` row text "does not know the “kind” kind of model" is fine, only the body reads "a “inkling2”". Fix: "Its kind is “x”. The model runner …" (also update `words.cantOpen.test.ts`).

### 19. X3 Inkling 2 attention stand-in buffer on Vulkan/CUDA - TRUE (stated in CHANGELOG 0.2.2 limits), M
Evidence: no buffer term for it in `crates/models/src/kv.rs` Inkling section (:54-58, :847). Fix needs a measurement on a real card first. Not changeable without hardware.

### 20. X4 KV not ported for indexer/compressed-cache architectures - TRUE, L
Evidence: ARCHITECTURE.md:1007 "Not ported, still counted as every layer at full length (DeepSeek V3.2 and V4, GLM-DSA, Mistral Large 4, MiniMax M3, …)" and `crates/models/src/kv.rs:78-82`. Effect: over-estimates memory, so "Doesn't fit" may be wrong.

### 21-24. D17 Studio limits - all still limits
- Adapters/upscalers: `crates/models/src/sd/detect.rs:201-229` (ControlNet, PhotoMaker slots), `companions.rs:242` ("an adapter slot" skipped), `matching.rs:353` (`Pid` -> `Refuse(Upscaler)`), `matching.rs:921`. L (needs UI slots, files, download plans).
- Masks: `src/components/studio/InputZones.tsx:12-22` mask zone takes a picture; no painting. L (canvas editor), though a simple brush overlay is M.
- Sharded: `crates/models/src/sd/candidates.rs:338,598` -> `CannotRunReason::Sharded`. The engine reads a safetensors index (`.cache/sd/…/src/model_loader.cpp:208-224`), so passing the folder or `model.safetensors.index.json` with all shards downloaded could work. This is the cheapest lift (M): download all shards, point `--diffusion-model` at the index.
- Lumina 2, LTX-Video 0.9, HunyuanVideo 1, SVD, HiDream-I1: engine limits; not fixable here.

### 25. X5 README stale - TRUE, S
`README.md:9` Status says "testing on real Windows and Mac hardware is the next step ... the first release needs the owner's updater key", `README.md:59` "until 0.0.8 is published the two links … lead to GitHub's Not Found", `README.md:63` "Have 0.0.7 or older?". Versions: README names no 0.2.2 number and package.json/Cargo/tauri.conf are all 0.2.2 (consistent). README does not describe the 0.2.2 "can't open yet" behaviour or llama.cpp v1.1.0 (not a false claim). ARCHITECTURE.md intro (lines 10-14) stops at 0.0.8, but its body is current (pins v1.1.0 at :119, :334).
Fix: rewrite the Status paragraph and delete the pre-0.0.8 caveats.

### 26. X6 Browser TODO(M6)
`crates/browser/src/session.rs:190` one browser/profile for every chat; `netpolicy.rs:265` DNS rebinding; `session.rs:44` GET form in a new tab; `session.rs:1175` service-worker-answered navigation not re-checked; `page.rs:580` visible-frame content listed whole; `intent.rs:97` English-only labels (M8). All real, documented, each M. Owner decides which matter.

### 27. X7 `launch_pipe` on Windows
`crates/browser/src/launch.rs:211` "compile-checked from Linux only". Could not determine whether Windows CI exercises it; settle by running e2e on Windows.

### 28. X8 Preview connection hints
`src-tauri/src/artifacts/protocol.rs:437` TODO(0.0.5); ARCHITECTURE.md:1344. A script in a preview can leak a server name. Needs the webview to have no network route (`lib.rs` window setup). M-L.

### 29. X9 strace checker
`docs/dev/0.1.0/follow-ups.md` list; `scripts/check_strace.py:110` `LOCAL_FAMILIES` exempts `AF_UNSPEC`. Others not rechecked. Nightly `reverse.yml` network namespace is the real guard.

### 30-31. Owner-only
- CHANGELOG 0.2.2 "Not tried on every machine": nobody ran the new runner, CUDA 13.5 or ROCm on real hardware; no real Inkling 2 run.
- follow-ups.md "Owner decisions that remain": Apple Developer membership (signing, notarization, keeping macOS permissions) and "the contact line in SECURITY.md". The latter is done (see F). owner-checklist.md "Before you tag v0.1.0" is long past (0.1.0, 0.1.1, 0.1.2 shipped) but whether the benchmark/legal review were done is not in the repo: could not determine. `catalog/models.json` generator `speed` points: not checked.

### 32-33. Small TODOs (E)
Real markers (13): `crates/browser/src/{page.rs:580,netpolicy.rs:265,intent.rs:97,session.rs:44,190,1175,launch.rs:211}`, `crates/computer/src/platform/macos.rs:537` (fractional-point clicks on Retina), `:873` (monitor names), `src-tauri/src/task/when.rs:71` (store the note with its message), `src-tauri/src/hub.rs:139` (TODO(M9), Intel Mac with Metal picked sized for RAM), `src-tauri/src/evals/probes.rs:98` (text tool-call variant; llama-server has no option), `src-tauri/src/artifacts/protocol.rs:437`.
Not real: `crates/tools/src/symbols/find/tests.rs:102,162` (`todo!()` inside test fixture strings), the `TODO` strings in `files.rs`, `terminal.rs`, `tool_catalog.rs` tests, `scripts/docs_test.py` (the `TODO(lead)` checker itself). `unimplemented!`: none. "not implemented": none.

### 34. 0.1.0 follow-ups leftovers (C)
Items 1-11 of the fix wave are marked "Done in 0.2.0". Still open "Kept for later": partial results ending failed; `Store::file_uses` only used in tests (confirmed: `crates/store/src/gen_loras.rs:429`); moderation keyword matching (`studio/errors.rs:404`, `agent/media/openai.rs:86`); export refusing the whole gallery tree; webview store module cycles; the usage line full path. docs/dev/0.2.0/*.md contain no open "follow-up" section; "painting a mask is a later step" (design.md:405) is item 22.

### F. SECURITY.md contact line - NOT A DEFECT
`SECURITY.md:10-15` directs reporters to GitHub's "Report a vulnerability" on the Security tab; no placeholder text remains. Open: confirm private vulnerability reporting is enabled in the GitHub repository settings (cannot be seen from code).

---
## Not-a-defect list
- SECURITY.md contact placeholder (F), see above.
- 0.2.1 "No file yet while Works in Studio" (half of D15): replaced by "Needs files" in 0.2.2 (CHANGELOG 0.2.2 Changed; ModelDetail.tsx:110, `shownVerdict`).
