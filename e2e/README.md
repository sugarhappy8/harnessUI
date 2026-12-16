# End-to-end tests

These drive the real app (a debug build) through
[`tauri-driver`](https://crates.io/crates/tauri-driver) and WebKitGTK's WebDriver on
Linux. They use only the Python standard library.

They complement, not replace, the manual checklists in each milestone summary: Linux is
a development platform only, so window behaviour, keychains, GPUs and installers are
tested on Windows and macOS by hand.

## Setup (Linux)

```bash
sudo apt-get install -y webkit2gtk-driver xvfb xdotool
```

```bash
cargo install tauri-driver --locked
```

```bash
python3 scripts/fetch_llama.py linux
```

```bash
python3 scripts/fetch_test_model.py
```

## Run

Start the Vite dev server (debug builds load the UI from it), build the app, then run a
scenario under a virtual display:

```bash
npm run dev
```

```bash
cargo build -p app
```

```bash
xvfb-run -a python3 -I e2e/m1_chat.py
```

Environment variables: `APP_BIN` (default `target/debug/app`), `TEST_GGUF`,
`APP_DEV_LLAMA_DIR` (default `.cache/llama-linux`), `E2E_OUT` (screenshots and logs).
Each run uses a fresh temporary home folder, so it never touches your own app data.

## Run the pull-request set

To start the Vite dev server, run the pull-request scenarios (`scripted_agent.py`, `m1_chat.py`,
`m8_offline.py`) one after another under a virtual display, and stop the dev server cleanly:

```bash
xvfb-run -a python3 -I e2e/run_set.py pr
```

`APP_BIN`, `TEST_GGUF`, `APP_DEV_LLAMA_DIR`, and `E2E_OUT` are passed through (each scenario
gets its own subfolder under `E2E_OUT`).

## Windows smoke test

`e2e/smoke_windows.py` checks that the real Windows window opens, is not blank (checks `#root`
children and verifies the screenshot is not one flat colour), loads `TEST_GGUF` on the processor,
gets a reply to `"Say hi"`, and opens and closes Settings.

Install a matching `msedgedriver.exe` whose major version matches the installed WebView2 runtime
(shown in **Windows Settings → Apps**; set `MSEDGEDRIVER` or put it on `PATH`). `smoke_windows.py`
launches the app with WebView2 remote debugging and attaches `msedgedriver.exe` directly via
`debuggerAddress`. Because Windows resolves the app's data folder via the
system known-folder API and ignores `HOME`/`XDG_*`, `smoke_windows.py` refuses to start (exit 2)
when `%LOCALAPPDATA%\io.github.sugarhappy8.harnessui` already exists unless you back it up first
and pass `--i-have-a-backup`:

```powershell
python -I e2e\smoke_windows.py --i-have-a-backup
```

`fake_sd/sd-cli` stands in for the Studio engine (stable-diffusion.cpp's `sd-cli`) where a
scenario passes its folder as `APP_DEV_SD_DIR`: it refuses an argument the pinned build does
not know, answers `--list-devices`, reads `--prompt-file`, prints the pinned build's output
from `crates/runtime/tests/fixtures/` and writes a tiny PNG for each picture, as the Rust
tests' fake engine does in mode `ok` (`runtime::sd::testing`). It makes pictures only. Its flag list is exactly `runtime::sd::args::FLAGS` (a Rust test checks), and when `$HOME/fake-sd-record` exists it records each start there (`argv-<n>.json`, `prompt-<n>.txt`), as the engine's environment keeps `HOME` and nothing else of the app's.

Writing scenarios: `click_button(label)` clicks the first visible button whose text contains
the label. A model's name is on the menu's own button and on the welcome screen as well as
in the menu, so pick a model with `click_menu_item(name)`.

## Hand checks

Some things no test can see: the Mac window, Talk with a real microphone, computer use with
real clicks, and the Windows-only checks. They are listed, one checkbox per line, in
[HAND-CHECKS.md](HAND-CHECKS.md). Work through it by hand before each release, and put the
result in the release pull request.

## Scenarios

| Script | Covers |
|---|---|
| `m0_close.py` | Closing the main window quits the app (no hidden copy left running), and it starts again. Needs `xdotool` |
| `m1_chat.py` | First run, loading a GGUF, the same model picked again while it loads, another model picked while one loads, picking a model with no chat open, streaming, regenerate and versions, edit-and-resend, stop, search, rename, delete, an OpenAI-compatible endpoint |
| `m2_models.py` | Hugging Face search, a real download with verification, installed models, a vision model with its projector |
| `m3_agent.py` | A tool-calling turn: Allow once, Allow this tool in this chat then a call under the grant, Deny, Stop with a card open, audit rows |
| `m5_skills.py` | Creating a skill in the editor, the strict validator, the model loading it without a card, disable and delete |
| `m6_browser.py` | The browser tool registered and off by default, the browser found, Settings → Browser |
| `scripted_agent.py` | No model needed: a fake endpoint with scripted replies (text, thinking, tool calls, HTTP errors, dropped and unfinished streams). Markdown safety, every settings page, per-chat folders and working folder, skill loading and unloading, terminal and git cards (a push URL's token never shown), failed turns (one error message, partial text kept, fitting advice), stop, regenerate, edit-and-resend, switching or deleting a chat mid-reply, recovered tool calls, forgetting grants, MCP config refusals, subagents (off in a new chat, switched on in the Tools panel; the helper's fresh history and tool list, its approval card and audit rows, nothing of it stored in the chat or counted in its context; a nested call refused; Stop during the helper), the step limit (refused values, the wrap-up request, the notice with Continue, which takes no click during its input delay, the setting in Settings → General) |
| `smoke_windows.py` | 0.6.0 (E7.2): Windows WebView2 smoke test via `msedgedriver.exe` remote-debugging attach (installed-data guard, blank-window PNG and `#root` check, skip first run, load `TEST_GGUF` on CPU, send `"Say hi /no_think"`, open and close Settings) |
| `m9_model_check.py` | 0.0.4: "Check this model" with the real test model: every setting listed with a mark per probe (passing is not required), temporary folders gone, audit rows with no chat, nothing written outside the temporary folders; then a benchmark ended early with "End the benchmark", which must stop within a few seconds and save the partial run |
| `m8_offline.py` | Start, a local chat and every settings page with all proxies pointing at a recorder that refuses everything: no outbound request. With `--namespace` (`xvfb-run -a unshare -rnm python3 -I e2e/m8_offline.py --namespace`; on Ubuntu 24.04 run `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` first), brings `lo` up, bind-mounts a `resolv.conf` pointing at `e2e/dns_recorder.py` on `127.0.0.1:53`, and fails if any DNS question other than `localhost` is asked. 0.1.0: Studio from the sidebar (both tabs, Get models, Settings → Studio again), then FLUX.2 klein 4B installed as tiny files and a picture made on this computer by the stand-in engine `fake_sd/sd-cli` (passed as `APP_DEV_SD_DIR`), still without a request. 0.2.0: then a tiny SDXL file the catalog does not list and a LoRA (`c_generic_model_with_a_lora`): chosen in the model sheet, the LoRA attached at strength 0.8, one picture made, and the engine's recorded arguments (`-m`, `--lora-model-dir`, `--steps 20`, `--cfg-scale 5`, no `--diffusion-model`) and prompt file (ending in the LoRA's tag) checked |
| `m12_studio.py` | 0.1.0 Studio against a mock OpenRouter (the recorded lists, one picture, a video job that waits until the app restarts): "On this computer" first and this computer's empty state; an OpenRouter endpoint added in Settings → Endpoints (Test fetches the lists); Ctrl+G; FLUX 3 Image's price fetched when picked; a 1K picture without a question; a 4 s video after "Make this video?"; the app restarted while it waits (the key, kept in memory on Linux, saved again; *Get it anyway*; one create in all); Save as with the settings off, then Delete; three Studio audit rows without the prompt; the daily limit in place of Create. Needs `xdotool` (the native save dialog) |
| `m10_model_settings.py` | 0.0.6: one model's load settings with the real test model: Automatic on a fresh install and the 0.0.4 upgrade rule, unsaved choices previewed, a saved context, Save memory and Keep in memory reaching llama-server's command line, Apply and restart, Reload, Unload, the backend check waiting for a busy model |
| `m11_fine_control.py` | 0.0.6: Fine control with the real test model on the processor: the picture before loading, llama.cpp's own measurement for an unsaved draft (cached, nothing saved, no process left), Fine control choices at load, the usage line |

`scripted_agent.py` also has one scenario per 0.0.4 feature. `PROBES=name,name` runs only
those (for example `PROBES=mentions xvfb-run -a python3 -I e2e/scripted_agent.py`). Step 1
added `allow-all`, `artifacts`, `search` and `tool-selection`; steps 2 and 3 added:

| Scenario | Covers |
|---|---|
| `tool-errors-output` | An ambiguous `edit_file` asks as a read and returns the match list as data, the second call with `occurrence` edits; a 6,000-line `read_file` is shortened with the "Shortened" line; `read_output` with grep runs without a card; `get_tool_output` refuses another chat; the card's *Full output* opens the saved text |
| `task-state` | `update_task` sets goal and steps; a `write_file` appears under changed files; Pause stops a streamed reply; the task survives a reload; Resume takes no click during its input delay, then sends the continue message with the task note once; an ordinary follow-up carries no note; an edit through the command refreshes the tab |
| `mentions` | `@add` lists the definition in `calc.py`; sending it puts the definition lines with path and line range in the request; the chip survives a reload; a path outside the approved folders is refused by both commands and by `send_message` |
| `pinned` | Pins for this chat and for every chat typed in the Context tab; the exact block, once, after the system prompt; another chat gets only the every-chat pin; pins survive a reload |
| `context-inspector` | What the fake endpoint receives equals what the inspector showed just before (system message, tools in order, messages, task note); two inspections change no database row |
| `capability-check` | The model check's confirmation, two settings by three probes, the saved profile (and `set_setting` refusing its key), audit rows with no chat, temporary folders removed, `temperature: 0.2` in a chat turn and none after Forget; a benchmark run through *Settings → Diagnostics*, saved, listed and loaded |

0.0.6 added one scenario per feature (some need `TEST_GGUF`; `share-webp` also needs a
vision model in `TEST_VISION_GGUF` and is skipped without one):

| Scenario | Covers |
|---|---|
| `model-settings` | Settings for this model from the picker's gear and from Installed, the ready line, the busy question while a reply streams (Cancel, Restart when it ends), Unload and Load |
| `chat-memory` | A long chat on a small context is summarised: the notes, the line with Show summary (also after a reload), a failed summary, a long document cut with a note |
| `compare-models` | Models → Compare offline and through a stand-in for Hugging Face: suggestions, catalog and installed columns, Compare at, file choice, four at most, rate limit and gated answers |
| `share-proxy`, `other-apps` | Other apps using the model: the proxy's checks before the key, all four APIs with the real model, audit rows, the Other apps page (switch, key, warning, setup cards) |
| `share-webp`, `webp-picture` | WebP pictures turned into JPEG or PNG, from the composer and through the sharing proxy; broken and oversized ones refused in plain words |
| `coding-apps` | Fake `claude` and `codex` on `PATH`: the group off in a new chat, the card, Deny runs nothing, Allow once runs the fake with the task on standard input |
| `folder-chip`, `header-layout` | The folder chip and its menu, escaped paths, Full access; the header from 720 to 1,440 pixels wide |
| `model-list` | A downloaded model in the chat's model list without loading it; two copies of one name |
| `fine-control` | The usage line, Where the model goes and Fine control in Settings for this model |
| `reverse-settings`, `reverse-tools`, `reverse-describe`, `reverse-engineering` | Settings → Reverse engineering (nothing downloaded), the Tools panel group and dropped program files, the approval gate for rea's tools, and a whole turn with a fake rea (`e2e/fake_rea.py`) |

The scenarios with a model use Qwen3 0.6B, which sometimes answers without calling the
tool it was asked to use; those steps ask again up to three times.

Studio's before/after screenshots come from a separate browser harness, not these tests: see
[`preview/README.md`](preview/README.md).
