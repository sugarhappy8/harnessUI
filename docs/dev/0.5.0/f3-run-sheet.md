# 0.5.0 F3: the catalog run sheet

Written for the owner. It says what to type on the Windows PC and on the MacBook so that the catalog's chat models can be marked as tested, and it holds the table where you write down what happened. Nothing here changes the app or the catalog: you run a script that already exists (`scripts/catalog_test.py`) and keep the files it prints. Claude Code then writes the marks into `catalog/models.json` from those files (task F3.4).

In short: (1) on the PC, get the pinned engine, find the card's name and run the eight models of part 1; (2) on the MacBook, run the same eight with the engine inside the installed app; (3) if you have a night to spare, run the six big models of part 2 on the PC; (4) put every result file in one folder, fill in the table at the end, and tell Claude Code to do F3.4.

## What one run does

For one catalog entry, `scripts/catalog_test.py`:

1. downloads the model's file from Hugging Face, at the commit the catalog pins, and checks its SHA-256 (no account and no token are needed: every model in the catalog is a public download);
2. starts the pinned `llama-server` on the graphics device you name with `--device`, or on the processor if you name none;
3. checks that the model's chat template turns every kind of message the agent loop sends into a prompt (the model gives no answer for this check);
4. makes one real tool call: the model must ask for the weather tool, get a result, and answer from it.

Progress goes to the screen. A run that passes ends with the line `PASS`, and only then prints a short result on the normal output. The commands below send that output to a file. A passing result looks like this (the date and the hardware line will be yours):

```json
{
  "entry": "granite-4.2-3b-q4km",
  "templateShapes": true,
  "toolRoundTrip": true,
  "tested": {
    "llamaBuild": "b12774",
    "date": "2026-12-12",
    "hardware": "Windows AMD64 Vulkan0"
  }
}
```

**A run that fails prints nothing there, so its result file is empty.** The helper that writes the marks (`scripts/catalog_apply_tested.py`, task F3.1) counts an empty or unreadable file as a failure. So when a run ends for a reason that is not the model's (you stopped it by mistake, the computer went to sleep, the network dropped), run that entry again; if you will not, delete its empty file. Otherwise the entry counts as failed.

These runs do not test: the speech, voice and Studio entries; pictures sent to a model (the picture-reading part of a model is not downloaded); how fast or how good a model is; or any other graphics engine than Vulkan on the PC and Metal on the Mac.

## What to run where

An entry is marked as tested only if it passed on every computer you tried it on. An entry you did not run stays untested, and the pull request lists it with your reason, so write the reason in the table's Note column.

**Part 1: the eight models of the 8, 12 and 16 GB tiers, on the PC and on the Mac.** `gemma-4-12b-qat` is listed in two tiers; it is run once. Run them in this order: the first alone, to prove the setup, then the other seven.

| Entry | Tier | Download |
|---|---|---|
| `granite-4.2-3b-q4km` | 8 GB | 2.2 GB |
| `qwen3.5-4b-q4km` | 8 GB | 2.7 GB |
| `gemma-4-e4b-q40` | 8 GB | 4.6 GB |
| `granite-4.2-8b-q4km` | 12 GB | 5.3 GB |
| `qwen3.5-9b-q4km` | 12 GB | 5.7 GB |
| `gemma-4-12b-qat` | 12 GB and 16 GB | 7.0 GB |
| `ministral-3-14b-q4km` | 16 GB | 8.2 GB |
| `gpt-oss-20b-mxfp4` | 16 GB | 12.1 GB |

**Part 2: the six models of the 24 and 32 GB tiers, on the PC only.** They are meant for computers with 24 or 32 GB, so only one of them fits the PC's 16 GB card, and none fits the Mac. They are slow and large: run them overnight, or skip them. A skipped entry stays untested; that is allowed, and its Note says "not run". Run them with `--ctx 4096`.

The script puts every layer of the model on the device you name, so the file has to fit in the card's free memory with some room to spare. In the sample list of step 2 under "Windows PC" the card has 15419 MiB free; only the first file below is small enough. The other five are bigger than that, so they run on the processor (no `--device`): the test does not use the card at all, and each of their marks says `CPU`. The engine counts in MiB, so the table gives the size in MiB too: compare it with the free memory on your own card's line.

| Entry | Tier | Download | In MiB | Run on |
|---|---|---|---|---|
| `gemma-4-26b-a4b-qat` | 24 GB | 14.4 GB | 13770 | the card |
| `qwen3.8-27b-udq4km` | 24 GB | 16.5 GB | 15702 | the processor |
| `granite-4.2-30b-q4km` | 24 GB | 17.7 GB | 16900 | the processor |
| `gemma-4-31b-qat` | 32 GB | 17.7 GB | 16833 | the processor |
| `qwen3.6-35b-a3b-q4km` | 32 GB | 20.5 GB | 19591 | the processor |
| `qwen3.8-27b-udq6k` | 32 GB | 22.0 GB | 20965 | the processor |

A processor run holds the whole file in the computer's memory (RAM), next to everything else that is open, and the biggest file is 22.0 GB: close other programs for part 2. Step 6 under "Windows PC" has the commands, and the command that runs the first model again on the processor if the card runs out of memory.

Disk: part 1 downloads about 48 GB on each computer. Part 2 adds about 109 GB on the PC. Put the models folder on a big drive; a stopped download carries on where it stopped when you run the same command again.

## Before you start, on both computers

- Use one checkout of the 0.5.0 branch on each computer and do not switch branches until you are done: the script reads the model list from `catalog/models.json` and the engine's build from `llama.lock.json` in the checkout it runs from, and writes that build into every result.
- Run every command from the repository folder (the one that holds `Cargo.toml`). Folder names without spaces work best.
- Quit harnessUI and other big programs, so the model has the memory to itself. Keep the computer plugged in and awake for the whole run: on the PC, switch sleep off while plugged in (Settings > System > Power & battery, a page called just Power on a desktop); on the Mac, open a second Terminal window and run `caffeinate -i`, and leave it open (press `control` and `C` together there when you are done).
- Two folders, outside the repository: one for the downloads (here `D:\catalog-test` and `~/catalog-test`) and one for the result files (here `D:\catalog-results` and `~/catalog-results`). Always give `--models-dir` yourself, and never point it at `~/harnessUI` or at any other folder harnessUI uses for its models or data: the script puts the downloads there, and a `server.log` with the engine's own messages from the latest run, which each run overwrites. `D:` is only an example; use any drive with enough room.
- Check that the script lists the catalog (15 lines: 14 entries, with `gemma-4-12b-qat` twice):

```
python scripts\catalog_test.py --list
```

On the Mac type `python3` in place of `python` and `/` in place of `\`.

## Windows PC (PowerShell)

1. Get the pinned engine, once. This unpacks the Vulkan and processor build named in `llama.lock.json` (`b12774` today) into `src-tauri\resources\llama\main\`, after checking its SHA-256, and replaces whatever was in that folder. If it says it could not find the Visual C++ runtime DLLs, install the build tools named under Prerequisites in README.md, "Build from source", and run it again.

```powershell
python scripts\fetch_llama.py windows
```

2. Find the card's device name. The engine prints one line per graphics device:

```powershell
.\src-tauri\resources\llama\main\llama-server.exe --list-devices
```

On a PC with an RX 9070 XT and the processor's built-in graphics, recorded on 11 November 2026, the list read as below. Use the name in front of "AMD Radeon RX 9070 XT" (here `Vulkan0`) as `--device`. The other line is the built-in graphics: do not use it. Read your own list, because the numbers can differ. If it says `(none)`, or no line names the RX 9070 XT, stop here: the engine cannot see the card, so every run below would fail or run on the processor.

```
Available devices:
  Vulkan0: AMD Radeon RX 9070 XT (16304 MiB, 15419 MiB free)
  Vulkan1: AMD Radeon(TM) Graphics (16224 MiB, 15412 MiB free)
```

3. Make the two folders:

```powershell
New-Item -ItemType Directory -Force D:\catalog-test, D:\catalog-results | Out-Null
```

4. Run the first model of part 1 alone. If your card was not `Vulkan0`, change that word in every command below.

```powershell
cmd /c "python scripts\catalog_test.py --entry granite-4.2-3b-q4km --server src-tauri\resources\llama\main\llama-server.exe --device Vulkan0 --ctx 8192 --models-dir D:\catalog-test > D:\catalog-results\granite-4.2-3b-q4km.windows.json"
```

The command starts with `cmd /c` on purpose. Windows PowerShell 5.1, the one that comes with Windows 11, writes a file made with `>` as UTF-16 text. The helper reads that too, but plain text opens in any program, and Command Prompt's `>` writes plain text, so the commands go through it. (PowerShell 7 writes plain text either way, and the command works the same there.)

When it ends, check three things: the last line on the screen is `PASS`; the file `D:\catalog-results\granite-4.2-3b-q4km.windows.json` is not empty and its `hardware` line reads `Windows AMD64 Vulkan0`; and `D:\catalog-test\server.log` (the engine's own messages from the latest run) has a line like `offloaded 33/33 layers to GPU`, the two numbers equal (the number differs from model to model). If the run reached `template shapes` or `tool-call round trip`, the setup works, whatever the verdict was.

5. Run the other seven of part 1:

```powershell
foreach ($id in 'qwen3.5-4b-q4km','gemma-4-e4b-q40','granite-4.2-8b-q4km','qwen3.5-9b-q4km','gemma-4-12b-qat','ministral-3-14b-q4km','gpt-oss-20b-mxfp4') {
  cmd /c "python scripts\catalog_test.py --entry $id --server src-tauri\resources\llama\main\llama-server.exe --device Vulkan0 --ctx 8192 --models-dir D:\catalog-test > D:\catalog-results\${id}.windows.json"
}
```

6. Optional, overnight: part 2. First the one model that goes on the card (use the device name you chose in step 4):

```powershell
cmd /c "python scripts\catalog_test.py --entry gemma-4-26b-a4b-qat --server src-tauri\resources\llama\main\llama-server.exe --device Vulkan0 --ctx 4096 --models-dir D:\catalog-test > D:\catalog-results\gemma-4-26b-a4b-qat.windows.json"
```

If it stops because the card ran out of memory (the last line on the screen is `llama-server exited; see server.log`, and the end of `D:\catalog-test\server.log` speaks of memory or of an allocation that failed), run it again on the processor with this command, which has no `--device`. It writes over the empty file, and its mark says `CPU` in place of `Vulkan0`, which is true. Any other ending is explained under "When a run fails".

```powershell
cmd /c "python scripts\catalog_test.py --entry gemma-4-26b-a4b-qat --server src-tauri\resources\llama\main\llama-server.exe --ctx 4096 --models-dir D:\catalog-test > D:\catalog-results\gemma-4-26b-a4b-qat.windows.json"
```

Then the other five, which go on the processor (no `--device`):

```powershell
foreach ($id in 'qwen3.8-27b-udq4km','granite-4.2-30b-q4km','gemma-4-31b-qat','qwen3.6-35b-a3b-q4km','qwen3.8-27b-udq6k') {
  cmd /c "python scripts\catalog_test.py --entry $id --server src-tauri\resources\llama\main\llama-server.exe --ctx 4096 --models-dir D:\catalog-test > D:\catalog-results\${id}.windows.json"
}
```

On the processor a big model can be too slow for the script, which waits about 15 minutes for the engine to start and 10 minutes for each answer. When the script gives up, the last line shows which wait ran out: `HTTP Error 503` right after the line `template shapes` means the engine was still loading the model, and `timed out` after the line `tool-call round trip` means an answer took too long. "When a run fails" has both. Either is the script giving up, not necessarily the model failing: write what you saw in the Note.

## MacBook (Terminal)

1. The engine inside the installed app is the same pinned build, so nothing needs compiling. Look for it, ask it for its graphics device, and ask for its build:

```bash
ls /Applications/harnessUI.app/Contents/MacOS/
/Applications/harnessUI.app/Contents/MacOS/llama-server --list-devices
/Applications/harnessUI.app/Contents/MacOS/llama-server --version
```

The first shows `app`, `llama-fit-params`, `llama-server` and `sd-cli`. The second shows the Mac's graphics as `MTL0`, for example (checked on the M5 MacBook with 16 GB on 10 December 2026, with the engine of the installed 0.4.1); ignore the `BLAS` line:

```
Available devices:
  MTL0: Apple M5 (12124 MiB, 12123 MiB free)
  BLAS: Accelerate (0 MiB, 0 MiB free)
```

The third must name the same commit as the repository's pin, because the script writes the pin's build into every result. The first command below prints `commit` and seven characters of the engine's commit, the second prints the first seven characters of the pinned one. They must be the same (`1715275` today). If they differ, the installed app has another engine: use "If the app's engine will not do" below.

```bash
/Applications/harnessUI.app/Contents/MacOS/llama-server --version 2>&1 | grep -o 'commit [0-9a-f]*'
python3 -c "import json; print(json.load(open('llama.lock.json'))['llama_cpp']['commit'][:7])"
```

2. Check that Python runs as an Apple silicon program; the result's `hardware` line is made from it. It must print `arm64`:

```bash
python3 -c "import platform; print(platform.machine())"
```

3. Make the two folders:

```bash
mkdir -p ~/catalog-test ~/catalog-results
```

4. Run the first model of part 1 alone, then check as on the PC: `PASS`, a file that is not empty with `hardware` reading `Darwin arm64 MTL0`, and `~/catalog-test/server.log` with a line like `offloaded 33/33 layers to GPU`, the two numbers equal.

```bash
python3 scripts/catalog_test.py --entry granite-4.2-3b-q4km --server /Applications/harnessUI.app/Contents/MacOS/llama-server --device MTL0 --ctx 8192 --models-dir ~/catalog-test > ~/catalog-results/granite-4.2-3b-q4km.mac.json
```

5. Run the other seven of part 1:

```bash
for id in qwen3.5-4b-q4km gemma-4-e4b-q40 granite-4.2-8b-q4km qwen3.5-9b-q4km gemma-4-12b-qat ministral-3-14b-q4km gpt-oss-20b-mxfp4; do
  python3 scripts/catalog_test.py --entry "$id" --server /Applications/harnessUI.app/Contents/MacOS/llama-server --device MTL0 --ctx 8192 --models-dir ~/catalog-test > ~/catalog-results/"$id".mac.json
done
```

The Mac does not run part 2: the graphics side of a 16 GB Mac holds 12124 MiB (the `MTL0` line), and the smallest of the six is 13770 MiB.

**The last model may not fit.** `gpt-oss-20b-mxfp4` is a file of 11549 MiB, which leaves only about 575 MiB of the 12124 MiB for everything else the engine needs. It may fail to load, or make the Mac slow. Close other programs for it. If the engine runs out of memory, or the Mac stalls so that you stop the run yourself (press `control` and `C` together), the model does not fit this Mac: write what happened in the Note. Then you choose what that means for the mark, and the Note says which. Keep the empty file: the entry counts as failed on the Mac and stays untested. Or delete the file: the entry is marked from the PC's run alone, and its mark names only the PC. The first is the safe default.

### If the app's engine will not do

If the installed app's `llama-server` will not start from Terminal, or its commit is not the pin, build the pinned engine instead. This compiles llama.cpp for Apple silicon and for Intel and joins the two, so it is slow; it needs the Xcode Command Line Tools and CMake (README.md, "Build from source", Prerequisites).

```bash
python3 scripts/fetch_llama.py macos
```

Then, in the commands above, put `src-tauri/binaries/llama-server-universal-apple-darwin` where `/Applications/harnessUI.app/Contents/MacOS/llama-server` stands.

## When a run fails

Read the last lines on the screen before you believe an empty file:

| The last line says | What it means | What to do |
|---|---|---|
| a network error, `HTTP Error` or `timed out` while a file downloads (the line above the error shows the file and its size so far) | The connection broke. It says nothing about the model. | Run the same command again; the download carries on. |
| `checksum mismatch` | The file was damaged on the way; the script deleted it. | Run the same command again. |
| `--server must point at llama-server` | The path after `--server` is wrong. | Fix the path. |
| `llama-server exited; see server.log` | The engine did not start or stopped: a wrong `--device` name, no card found, or not enough memory. | Open `server.log` in the models folder; fix the cause and run again. If the model is simply too big for the card or the Mac, write that in the Note. |
| `HTTP Error 503: Service Unavailable` right after the line `template shapes` | The engine was still loading the model when the script stopped waiting for it (it waits about 15 minutes). It says nothing about the model. A big model on the processor, most likely. | Close other programs and run the same command again. If it ends the same way, write in the Note that the engine was still loading after 15 minutes. |
| `AssertionError` | The engine ran and the model failed a check. That is a real result. | Leave the file empty and write the reason in the Note. Do not run it again just to get a pass. |
| `timed out` after the line `tool-call round trip` | The model did not answer within 10 minutes. | A processor run of a big model (part 2): the script gave up, and the model did not necessarily fail; write what you saw in the Note. Anything else: a real result; write it in the Note. |

If you closed the window in the middle of a run, look for a `llama-server` still running (Task Manager on Windows, Activity Monitor on the Mac) and end it.

## After the runs

1. See which files are empty. On the PC: `Get-ChildItem D:\catalog-results | Select-Object Name, Length`; on the Mac: `ls -l ~/catalog-results`. A length of 0 is a failed run. If one of those was not the model's failure (you stopped it by mistake, the computer slept, the network dropped), run it again or delete its file, as said under "What one run does".
2. Copy the Mac's `*.mac.json` files into the PC's `D:\catalog-results` (a USB stick or a shared folder; no cloud service is needed, and the files hold no secret). Do not rename any file: the names are `<entry>.windows.json` and `<entry>.mac.json`.
3. Fill in the table below, one row per entry.
4. Tell Claude Code to do F3.4 with the path of that folder. It writes the marks, and the entries that stay untested are listed with your Notes.
5. You can delete both models folders when you are done.

One more check is yours and comes after F3.4: on each computer, a fresh first run preselects a model, Download works, and the model answers a message and runs one tool. `docs/dev/0.5.0/design.md` names it among the owner's own checks. It is not part of this sheet.

## Results

Write `pass`, `fail` or `not run` in each result cell, and `n/a` where an entry is not meant to run on that computer. Date is the day of the run, as in the result file's `date` line. Note is for the reason: the last line of the error for a `fail`, and why for a `not run`.

| Entry | Windows result | Mac result | Date | Note |
|---|---|---|---|---|
| `granite-4.2-3b-q4km` | | | | |
| `qwen3.5-4b-q4km` | | | | |
| `gemma-4-e4b-q40` | | | | |
| `granite-4.2-8b-q4km` | | | | |
| `qwen3.5-9b-q4km` | | | | |
| `gemma-4-12b-qat` | | | | |
| `ministral-3-14b-q4km` | | | | |
| `gpt-oss-20b-mxfp4` | | | | |
| `gemma-4-26b-a4b-qat` | | n/a | | |
| `qwen3.8-27b-udq4km` | | n/a | | |
| `granite-4.2-30b-q4km` | | n/a | | |
| `gemma-4-31b-qat` | | n/a | | |
| `qwen3.6-35b-a3b-q4km` | | n/a | | |
| `qwen3.8-27b-udq6k` | | n/a | | |

## Good to know

- **Apps older than 0.4.0 cannot use the speech model anyway.** Speaking instead of typing came in 0.4.0, so a 0.3.x app has no microphone button, whatever its catalog says. `docs/dev/0.4.0/owner-notes.md` worried that a 0.3.x app which already has catalog sequence 5 keeps a catalog without the speech model until a release raises the sequence. That needs no action: the speech model matters only to 0.4.0 and later apps, and they get the new catalog when they update, or with *Refresh catalog* once a release carries a higher sequence. The speech model has no test script; the microphone try-out (F1) is its check.
