# 0.5.0 D1: faster replies (speculative decoding)

Part of D1 in [design.md](design.md) ("D1 step 1"). This page starts with what the pinned engine does, read from its source and tried on the real server (D1.0b). D1.2 adds the measurement commands and the owner's tables below it, and D1.3 adds the section on the speed-up file (step 2). Nothing here changes what the app does: OD-35 keeps its safe default, which is off, with no speed-up file fetched unless a person switches it on.

## 1. What the pinned engine does (D1.0b)

**The build.** llama.cpp commit `171527522610996f5f0acf12334e185156ca8f44` (b12774, v1.1.0). `llama-server --version` on this Mac prints `version: 1.1.0 (build 1, commit 1715275)`. Every file name below is a path in that commit's tree (kept here in `.cache/llama/llama.cpp-171527522610`, not in git), and every line number belongs to it. A newer build (D2) moves them.

**How each statement was checked.** "Read" means the source. "Ran" means the pinned `llama-server` of this Mac (`.cache/llama-mac/llama-server`, the universal binary) was started on 2026-12-11 on the processor and asked for replies on loopback. The flags are the ones `build_args` (`crates/runtime/src/llama/launch.rs`) writes for "card use off", typed in by hand because the app itself was not started: `--host 127.0.0.1 --port <a free port> --no-webui --no-slots --offline --jinja --cors-origins none --no-context-shift --video-ffmpeg-dir no-ffmpeg -a harnessui-local -m <the model file> -c 4096 -np 1 --ctx-checkpoints 8 --device none -ngl 0 --fit off --cache-ram 128` (the numbers after `-c` and `--cache-ram` were chosen small for these runs), plus the `--spec-type` and `-md` flags under test. The model was Qwen3 0.6B Q8_0, which has no MTP layers. No speed was measured, because the Mac was busy with other builds, so nothing here is a number for D1.2.

**Not checked.**

- A model that has MTP layers. None is on this Mac, so what (b) says about a file that has them is read from the source and not run.
- Any build but b12774. The ROCm download is its own, newer upstream build (b1390, llama.cpp commit `15fcfc735`, 43 commits after b12774; see the 0.2.2 entry "The model runner is llama.cpp v1.1.0" in CHANGELOG.md, and ARCHITECTURE.md 7.1). So every answer and every line number here is for b12774. ARCHITECTURE.md 7.1 says that between the two no code under `common/`, `tools/server` or `tools/mtmd` changed (a server README and a server test did), but `src/` (the NextN checks in (b)) was not compared, and nothing here was run on that build.
- The way the app starts the server. It sets `LLAMA_SERVER_ROUTER_PORT` and `LLAMA_API_KEY` in the environment (`ROUTER_PORT_ENV`, `API_KEY_ENV` and `build_env_on` in `crates/runtime/src/llama/launch.rs`), which puts the server in managed-child mode: load stages on stdout, and exit when stdin closes. The hand runs did not set them, so the stdout line for the speed-up file's load stage (`spec_model`) was never seen. The recorded stderr of that mode (`server_stderr_cpu.txt` and `stderr_image_file_broken.txt` in `crates/runtime/tests/fixtures/`) has the same line prefix as the hand runs, and a failed load ends the same way, with "exiting due to model loading error".
- The PC, Windows and Vulkan.

### (a) Does a request field choose speculation? No

- Read: every request body is turned into settings by `eval_llama_cmpl_schema` (`tools/server/server-schema.cpp:486-518`, called from `tools/server/server-context.cpp:5348`). It starts from the launch settings (`params.speculative = params_base.speculative`, `server-schema.cpp:495`) and then reads only the fields the schema lists. The schema's block of speculative fields (`speculative.n_max`, `.n_min`, `.p_min`, `.type`, `.ngram_size_n`, `.ngram_size_m`, `.ngram_min_hits`) is cut out with `#if 0`, under the comment "to keep things simple, we disable speculative parameter adjustments for now" (`server-schema.cpp:195-229`).
- Read: `tools/server/server-task.cpp` only writes `speculative.types` into the settings JSON that a request reports (`:81` and `:140`, in `task_params::to_json`). It parses nothing.
- Ran, no `--spec-type`: `/completion` and `/v1/chat/completions` were sent bodies with `speculative.type`, `speculative.types`, a nested `speculative` object, `spec_type` and `spec-type` (set to `ngram-mod`), and with `speculative.n_max`, `n_min` and `p_min`. Every one answered HTTP 200 with no drafts: no `draft_n` in `timings`, no acceptance line, and `speculative.types` still `none` wherever the answer reports it.
- Ran, started with `--spec-type ngram-mod`: a `/completion` body with `"speculative.type": "none"`, and another with `"speculative.types": "none"`, did not switch it off. So an unknown or ignored field is dropped in both directions and never refused: a request cannot turn speculation on, and cannot turn it off.
- So speculation is chosen by the launch flags and never by a request, and it is the same for every request of that launch. The flags are `--spec-type TYPES` (environment variable `LLAMA_ARG_SPEC_TYPE`) and, when `--spec-type` is left at its default, `-md FILE`: the engine can pick `draft-mtp` from the draft file (see (b)). `--spec-type` adds to the default `none` (`common/arg.cpp:4344-4353`), which is why a request reports `none,ngram-mod`.
- The README lists more values than the planning notes quote (`tools/server/README.md:282`): `none`, `draft-simple`, `draft-eagle3`, `draft-mtp`, `draft-dflash`, `draft-dspark`, `draft-dflash2`, `draft-lilicorr`, `ngram-simple`, `ngram-map-k`, `ngram-map-k4v`, `ngram-mod`, `ngram-cache`. `ngram-mod` and its defaults are as the notes say: `--spec-ngram-mod-n-min` 48, `--spec-ngram-mod-n-max` 64, `--spec-ngram-mod-n-match` 24 (`README.md:283-285`, `common/common.h:375-380`). The real `--help` of the pinned build, recorded by D1.0 in `crates/runtime/tests/fixtures/llama_server_help.txt` (the `--spec-type`, `--spec-draft-model` and `--spec-ngram-mod-*` entries), prints the same list and the same defaults, so the README and the binary agree.

Where speculation is reported, and where it is not:

- A `/completion` answer carries `generation_settings` with `"speculative.types"` (Ran: `none` without the flag, `none,ngram-mod` with it). A `/v1/chat/completions` answer has no `generation_settings`. There, and anywhere, the proof that drafting happened is `timings.draft_n` (see (c)).
- `/metrics` answers HTTP 501 (Ran), because the app does not pass `--metrics`.
- `/props` always says `"speculative.types":"none"`, even when the server was started with `--spec-type ngram-mod` (Ran). `get_res_props` builds its default settings from a fresh `task_params` and copies only the sampling part (`server-context.cpp:5647-5655`). So `crates/runtime/tests/fixtures/props.json` says nothing about the launch flags, and a contract test must not wait for `ngram-mod` in `/props`.

### (b) Does `--spec-type draft-mtp` need `-md mtp-*.gguf`? Yes when the main file has no MTP layers, no when it has them

- Read: with `draft-mtp` and no `-md`, the server makes the MTP context from the target model itself. `common_speculative_init_result` takes its `else if (spec_mtp)` branch, logs "creating MTP draft context against the target model" and calls `llama_init_from_model` on the target with the MTP context type (`common/speculative.cpp:3278-3290`). `draft-mtp` also makes the main model load its MTP tensors (`mparams.load_mtp`, `common/common.cpp:1725`); without it they are skipped (`src/llama-model.cpp:4347-4349`).
- Read: the layers have to be in that file. `llama_init_from_model` refuses an MTP context for a model whose `n_layer_nextn` is 0, or whose NextN count really stands for a router layer (`src/llama-context.cpp:4574-4579`, "context type MTP requested but model doesn't contain MTP layers"). The server then ends the load with "failed to create MTP context" (`server-context.cpp:1375-1378`) and "exiting due to model loading error", exit code 1 (`tools/server/server.cpp:745-750`). It is a failed start, not a slow one.
- Read: with `-md FILE` the server loads FILE as a second model and makes the MTP context on that model, handing it the main context as `ctx_other` (`common/speculative.cpp:3256` and `:3259-3277`). That branch is tried first, so `-md` is used even when the main file has the layers. FILE must hold MTP layers itself. A FILE that does not load as a model is "failed to load draft model" (`server-context.cpp:1370-1373`), and one that loads but has no MTP layers is "failed to create MTP context" (`:1375-1378`); both are a failed start.
- Read: a file has MTP layers when its key `<arch>.nextn_predict_layers` is above 0 (`src/llama-arch.cpp:259`, read at `src/llama-model.cpp:1603`) and the NextN tensors are in it. The engine's own auto-detection, which the next bullet describes, looks for the tensor `blk.<block_count-1>.nextn.eh_proj.weight` (`common/speculative.cpp:3001`). A file without its first trunk layer is MTP-only, and one without the first NextN layer is trunk-only (`src/llama-model.cpp:4337-4345`).
- Read: `-md FILE` on its own can also choose `draft-mtp`. When `--spec-type` is left at its default (the list is exactly `none`, `common/arg.cpp:335-337`) and a draft file is named, the server reads the file's header, and if the file holds that NextN tensor it sets the type to `draft-mtp` itself (`common/arg.cpp:579-586`, calling `common_speculative_types_from_gguf`, `common/speculative.cpp:2981-3014`; a file whose architecture is `dflash` is taken for `draft-dflash` the same way, `:3008-3013`, and the app uses no such file). So `-md FILE` alone selects `draft-mtp` when FILE carries the layers. This runs whenever the server loads a model, not only with `-hf`: `common_models_handler_apply` (`common/arg.cpp:469`) is called from `tools/server/server.cpp:701-715`, and the `llama-server` program (`tools/server/main.cpp:3-4`) calls `server_run` with the default options, which leave `resolve_model` on (`server.cpp:46` and `:888`; only the copy inside `llama-cli` turns it off, `:897`). It reads only the first split of a sharded file (the comment at `common/arg.cpp:580`), so a sharded draft file needs an explicit `--spec-type`. The app should therefore always pass `--spec-type draft-mtp` itself when it passes `-md`, and never `-md` alone.
- Ran, Qwen3 0.6B (no MTP layers) as the main file and again as `-md`, with no `--spec-type`: the server started, logged "loading draft model", answered, and reported `speculative.types` as `none`, with no `draft_n` in `timings`. So a file without the tensor is loaded as a draft model and nothing is drafted. The other way, a file that has the tensor, is read only.
- Read: which kind of file a repository ships is the publisher's choice, made when the model is converted. The converter has two flags, `--mtp` (write the MTP head alone, to a file named `mtp-<name>.gguf`) and `--no-nextn` (leave the layers out of the main file) (`convert_hf_to_gguf.py:121-126`, applied at `:305-312`), and they work for the model families that set `supports_mtp_export` (`conversion/base.py:122-123`). With neither flag the layers go into the main file. For Qwen the code is one mixin, `_QwenMtpMixin` (`conversion/qwen.py:297`, "Shared MTP wiring for Qwen3-Next and Qwen3.5/3.6 text variants"; the Qwen3-Next converter uses it at `:392`, and the Qwen3.5 text converters get it through `_LinearAttentionVReorderBase`, `:483`). In it `--no-nextn` drops the `mtp.` tensors (`:344-346`), `--mtp` keeps only them and the shared embedding and output tensors (`:360-367`), the count is written as `nextn_predict_layers` (`:369-374`) and the side file is named `mtp-<name>.gguf` (`:380-387`). Upstream's own downloader treats an `mtp-` file as a sidecar and passes it as the draft file only for launches with `-hf` (`common/download.cpp:698`, `common/arg.cpp:653-658`). The app launches with `-m`, so it has to pass `-md` itself.
- Read: with no `-md` the MTP context runs on the main weights, so there is no extra file for the fit to count (`common/common.cpp:1264`, `shares_model = !has_draft`). With `-md` there is.
- Ran, Qwen3 0.6B (it has no MTP layers), `--spec-type draft-mtp` and no `-md`: the load stopped with exit code 1 about 1.5 s after the start, with these lines (the path shortened):

  ```
  I common_speculative_init_result: creating MTP draft context against the target model '<path>/Qwen3-0.6B-Q8_0.gguf'
  W llama_init_from_model: context type MTP requested but model doesn't contain MTP layers
  E common_speculative_init_result: failed to create MTP context
  E srv    load_model: failed to create MTP context
  E srv  server_run_i: exiting due to model loading error
  ```

  With `-md` pointing at the same file: "loading draft model", then the same warning and errors, exit code 1 about 3 s after the start.
- Not checked: a file that does have MTP layers (none is on this Mac, and no catalog entry names an `mtp-` file yet). That leaves `--spec-type draft-mtp` with such a file, with and without `-md`, and `-md` alone choosing `draft-mtp` from it, read and not run. Also not checked: a main file that declares `nextn_predict_layers` above 0 but holds no NextN tensors, where the refusal at `llama-context.cpp:4575` would not fire. D1.3 has to run all of these against real catalog files before `Mtp { file: None }` is trusted.

What this means for D1.1 and D1.3: `Speculation::Mtp { file: None }` (plain `--spec-type draft-mtp`) is right only for a model whose main file carries the layers. With a main file that has none, the engine does not start at all, and `-md <mtp file>` is what lets it start. So a speed-up file that cannot be used is a failed start with exit code 1, not a quiet fallback. `-md` must only ever come with `--spec-type draft-mtp` named next to it, as D1.1's planned argument lists have it (`args_are_exact_for_every_speculation`), so the engine's own choice from a draft file never decides for the app; `Speculation::None` and `Ngram` name no `-md`, and then there is no file for the engine to read. The two error lines D1.4c's failure path reads do not say whether a file was given. "failed to create MTP context" is logged the same way with and without `-md` (Ran, both). "failed to load draft model" can only come with `-md`, because the server prints it only when a draft file was named (`has_draft`, `server-context.cpp:1370-1373`). Ran, with `--spec-type draft-mtp` and a text file named `.gguf` as `-md`: that line twice (from `common_speculative_init_result` and from `load_model`), exit code 1, and no MTP-context line. The INFO line before them does tell the two apart: "loading draft model '<file>'" with `-md`, "creating MTP draft context against the target model" without. For `Mtp { file: None }` there is no file to remember as unreadable, so D1.3 has to decide what the app does when a model it took for MTP-ready turns out not to be.

### (c) The line that reports acceptance

It is written by `server_slot::print_timings` (`tools/server/server-context.cpp:769-825`). The format string is on line 818 (the call is lines 817-819):

```
"draft acceptance = %0.5f (%5d accepted / %5d generated), mean len = %5.2f\n"
```

As it appears on stderr (Ran, `--spec-type ngram-mod`, a reply that repeats text from the prompt):

```
0.02.945.608 I slot print_timing: id  0 | task 0 | draft acceptance = 0.64143 (  161 accepted /   251 generated), mean len = 41.25
```

What a parser can rely on:

- Level and place: it is an INFO line (verbosity 3), so it shows at the default verbosity, and INFO lines go to stderr (`common/log.h:24-32` and `:124`, `common/log.cpp:94-104`). The app passes no `-lv`, `--log-disable`, `--log-prefix` or `--log-colors` (`build_args` has none of them; the recorded help text shows `--log-colors` defaulting to `auto`).
- Prefix: the elapsed time `M.SS.mmm.uuu`, the level letter, then `slot print_timing: id  0 | task N | `. The prefix is on by default (`common/common.cpp:412-413`), so a pattern must find `draft acceptance = ` anywhere in the line and not at its start. There are no colour codes when stderr is a pipe (Ran: none in the capture). The recorded stderr of a managed start, `crates/runtime/tests/fixtures/server_stderr_cpu.txt`, has the same prefix.
- Pattern: the counts are space-padded (`%5d`, and `%5.2f` for the mean), so `draft acceptance = ([0-9.]+) \(\s*([0-9]+) accepted /\s*([0-9]+) generated\), mean len =\s*([0-9.]+)`. The ratio is accepted divided by generated (`:804`). "Generated" is the number of tokens the drafter proposed (`:3904`), not the reply's length. "Mean len" is 1 plus accepted divided by the checks the main model made (`:805`).
- When: once for each finished request, streamed or not (Ran), from `print_timings()` at `:4877` (a plain last token) or `:5021` (the last token of a drafted step). The task's last log line follows it, `slot      release: id  0 | task N | stop processing: n_tokens = ...` (`:675`), and then the counters are zeroed (`reset()`, `:463` and `:694`). So the numbers are the request's own, not the run's.
- Only when drafts were made: the line sits inside `if (n_draft_total > 0)` (`:803`). Without `--spec-type` there is never a line, and with it there is none for a request on which nothing was drafted (Ran: the lighthouse story, asked for the first time, gave no line and no `draft_n`). A test has to read "no line" as zero drafts, not as a failure.
- The same two counts are in the HTTP answer: `timings.draft_n` (proposed) and `timings.draft_n_accepted` (accepted), next to `predicted_per_second` (`tools/server/server-common.cpp:147-168`), again only when drafts were made. Ran: present on `/completion`, on `/v1/chat/completions` and on the last chunk of a streamed answer. They need no log parsing.
- The line is logged before the answer is sent (`print_timings()` then `send_final_response()`, `:4877-4878` and `:5021-5022`), but the log is written by a background thread (`common/log.cpp:344`), so it can reach stderr a moment after a client has the whole answer. A reader that wants to be sure waits for the `stop processing` line of the same task id, which comes after it.
- Not shown at the default verbosity: `acc per pos` (`:820`), the per-method `statistics` line (`common/speculative.cpp:3749`) and the start-up line "speculative decoding context initialized" (`server-context.cpp:1533`) are trace level and need `-lv 4`. The `/metrics` draft totals (`server-task.cpp:1605-1615`) need `--metrics`, which the app does not pass and which is off by default (recorded help text).

### Also found while reading (for D1.1 and D1.2)

- Started is not on. Two cases run without speculation and only log it: a main context that has no memory or fails the engine's two-token probe (`common_context_can_seq_rm`, `common/common.cpp:1589-1620`), which logs the warning "speculative decoding not supported by this context" (`server-context.cpp:1499-1501`), and a failed set-up, which logs the error "failed to initialize speculative decoding context" (`:1517-1526`). With the app's flags the server stays up in both. Only a synthetic-acceptance option, an upstream test aid that the app never passes, turns them into a failed start (`:1522-1524` and `:1540-1543`). A context that can only remove a whole sequence is not excluded either: it speculates by saving checkpoints (`:1503-1505`; read, not run on such a model). Nothing at the default verbosity says that speculation is on, so a test proves it with `timings.draft_n` or the acceptance line.
- The n-gram table is shared by all requests of one server process. `begin()` adds the prompt's n-grams without clearing the table first, and generated text is added as it grows. The table is cleared only when it is more than a quarter full (checked at the end of `begin()`) or after five low-acceptance checks in a row (`common/speculative.cpp:2602-2628`, `:2648-2654` and `:2704-2729`). Ran: Qwen3 0.6B, temperature 0, `cache_prompt: false`, the same story request three times on one server: the first had no drafts, the second 64 accepted of 128 proposed, the third 90 of 176. So the second and third run of a prompt are not independent of the first, which matters for a median of three on one server.

## 2. Measuring n-gram speed (D1.2)

The ignored benchmark [`crates/runtime/tests/spec_speed.rs`](../../../crates/runtime/tests/spec_speed.rs) compares plain `llama-server` (`Speculation::None`) against `--spec-type ngram-mod` (`Speculation::Ngram`) on two workloads: a plain fresh-writing prompt and a rewrite of the ~1,500-word fixture [`crates/runtime/tests/fixtures/spec_passage.txt`](../../../crates/runtime/tests/fixtures/spec_passage.txt). Because `ngram-mod` keeps its n-gram table across requests inside one server process (section 1), `spec_speed.rs` starts a fresh `llama-server` for every measured run and reports the median of 3 independent runs (`SPEC_RUNS=3`, `SPEC_MAX_TOKENS=256`, `temperature=0`, `cache_prompt=false`).

### Commands

**Windows PC (RX 9070 XT, Vulkan) — PowerShell:**

```powershell
$env:LLAMA_SERVER_BIN = "$PWD\src-tauri\resources\llama\main\llama-server.exe"
$env:TEST_GGUF        = "$HOME\harnessUI\models\<your-model>.gguf"
$env:SPEC_BACKEND     = "vulkan"
cargo test -p runtime --test spec_speed -- --ignored --nocapture
```

**Mac (Apple Silicon M5, Metal) — zsh:**

```bash
LLAMA_SERVER_BIN=".cache/llama-mac/llama-server" \
TEST_GGUF="$HOME/harnessUI/models/<your-model>.gguf" \
SPEC_BACKEND=metal \
cargo test -p runtime --test spec_speed -- --ignored --nocapture
```

Optional overrides: `SPEC_RUNS=3`, `SPEC_MAX_TOKENS=256`, `SPEC_CTX=8192`, `SPEC_GPU_USE=all|off`.

### Owner results (to be pasted after running on quiet hardware)

**Windows PC — RX 9070 XT (Vulkan), model: _TBD_**

| Workload | Plain (tok/s) | `ngram-mod` (tok/s) | Speedup | Predicted (plain / ngram) | Draft acceptance (`ngram-mod`) |
|---|---:|---:|---:|---:|---:|
| Plain prompt | _TBD_ | _TBD_ | _TBD_ | _TBD_ | _TBD_ |
| Rewrite 1,500-word passage | _TBD_ | _TBD_ | _TBD_ | _TBD_ | _TBD_ |

**Mac — M5 (Metal), model: _TBD_**

| Workload | Plain (tok/s) | `ngram-mod` (tok/s) | Speedup | Predicted (plain / ngram) | Draft acceptance (`ngram-mod`) |
|---|---:|---:|---:|---:|---:|
| Plain prompt | _TBD_ | _TBD_ | _TBD_ | _TBD_ | _TBD_ |
| Rewrite 1,500-word passage | _TBD_ | _TBD_ | _TBD_ | _TBD_ | _TBD_ |

### Decision rule (OD-35)

- **Default On** only if `ngram-mod` is **at least +15% faster** on the 1,500-word rewrite workload on **both** the RX 9070 XT (Vulkan) and the M5 (Metal), **and never slower** (`>= 0.0%`) on the plain prompt on either machine.
- **Otherwise:** keep *Faster replies* **Off by default** (or leave it out) and record the measured numbers in `CHANGELOG.md`.

