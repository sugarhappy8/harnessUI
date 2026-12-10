# Added to 0.5.0: confined commands, sealed previews, exact clicks

Real confinement for terminal commands and benchmarks, preview pages without network, and
computer-use clicks on a Retina screen.

- Task: PLAN-confinement | T4 | critical-builder | opus | mode: DESIGN ONLY
- Written 2026-12-10 on the build Mac (Apple M5, 16 GB, macOS 26.6, build 25G72), and revised the
  same day after the plan review (PASS WITH FIXES). Every "today" line cites the plan lane's commit
  `18d896e`. `claude/0.5.0` has since moved to `3df1512` (F3.3 merged); of the files cited here only
  `crates/models/src/catalog.rs`, `ARCHITECTURE.md`, `CHANGELOG.md` and `SECURITY.md` changed, and
  where their lines moved, the `3df1512` line is given too.
- Items: E3 (the Mac parts, plus E3.5 for Windows in brief), E5, E9. The kit's index
  (00-OVERVIEW section (f), which wins over the item tables) files them under 0.8.0, and E3.5 under
  Later. The owner wants the whole kit in one release, so everything planned here is part of 0.5.0.
- Tasks: `.cache/added/confinement.json` (24 entries, orders 1400-1423).
- Kit text: `build-kit/sections/E-reliability-safety.md` (E3, E5, E9), `build-kit/sections/F-owner.md`
  (OD-14a, OD-14b), `build-kit/00-OVERVIEW.md` (sections (e) and (f), Shared work, the Appendix).
- Probes for this design ran on this Mac in a throwaway folder under the session scratchpad: nothing
  in the repo, no app started, one DNS lookup of example.com. The plan's reviewer re-ran the profile
  of 3.5 and a few more checks; section 3.3 has both, marked.

## 1. Summary

| Item | Tasks | Longest chain inside the item | Item time (chain x 1.2) | Gate | Built now |
|---|---|---|---|---|---|
| E3, Mac (layer, door tests, terminal, benchmarks, internet for one command, card, switch, docs) | 9 | E3.2a 7 h, E3.4 4.5 h, E3.8b 4.5 h, E3.7 1 h = 17 h (E3.2a, E3.4, E3.3, E3.7 is also 17 h) | 20.4 h | safe default (OD-14b as refined by E3's own table, OD-14a, and three new questions: E3-loopback, E3-caches, E3-protected) | 9 of 9 |
| E3.5, Windows | 1 | 7 h, after E3.7 | E3 with it: 28.8 h | ask before starting (E3 decision 3); the Windows PC; marked skip_over_24h on its own | 0 of 1 |
| E5 (refusing proxy; Windows, Linux, macOS routes; words; probe; docs) | 7 | E5.1 4.5 h, E5.4 4.5 h, E5.5 3 h, E5.7 1 h = 13 h | 15.6 h | safe default (E5 macOS 13 question, E5 WebRTC) | 7 of 7 |
| E9 (fractional clicks, screen names, catalog grid, click test, docs) | 7 | E9.2 1.5 h, E9.3 5 h, E9.5 2.5 h, E9.7 1 h = 10 h | 12 h | safe default (E9 decision 2); E9.6 waits on the owner's runs | 6 of 7 |

No item that is built now is over 24 hours, so nothing built is skipped for time. The one
exception is E3.5, which is not built anyway: added after E3.7 it would take E3 to 28.8 h, so its
entry carries the skip flag (3.18). E3 is the closest: 20.4 h, 3.6 h under the line. If one task on its longest path comes out one size larger (M to L, 2.5 h more), E3 is
23.4 h and still fits; if two do, it is 26.4 h and would fall under the skip rule. The owner should
know the margin is that size.

What changed in the revision: E3.2 and E3.8 are each split in two, so the door and tool tests run
beside the terminal work and the policy step runs beside the layer, and the benchmark wiring moved
from E3.4 to E3.3. The sum of E3's estimates went up (29 h to 36 h); its longest chain went down
(19.5 h to 17 h) because work left that path, not because any estimate shrank. Section 3.18 has the
reasons.

E3.1 (the kit's design sub-task) is this document. Its tool table is section 3.3, measured on this
Mac; E3.2a and E3.2b turn the rest of it into tests. There is no separate E3.1 task.

## 2. Shared rules

### 2.1 Decisions without an OD number

Three questions live only in the kit's item tables (00-OVERVIEW section (e) says they become OD-46
onward in F-owner.md when first acted on). This plan does not edit F-owner.md. It names them, and
four new questions this design raises, like this:

| Label used here | Question | Safe default built |
|---|---|---|
| `E3-decision-3` | Windows: may the app add an access entry for confined programs to a project folder? | Not built: ask the owner before E3.5 starts; when built, ask once per folder and never touch an unapproved folder |
| `E3-loopback` (new) | May a confined command without internet still use local ports (127.0.0.1)? | No: local ports are closed like the internet; allowing internet for one command opens both |
| `E3-caches` (new) | May confined commands write the package caches (npm, pip, cargo, go, yarn, pnpm, bun)? | Only a command the person allowed online, and only the listed cache folders |
| `E3-protected` (new) | Outside Full access, may a confined command change shell start-up files, ssh, gpg and git settings, the coding apps' settings or login items in the home folder when one of their folders is approved (for example `~/.config`)? | No: they are never-write outside Full access; the file tools still change them after a card, as today; Full access and the unconfined switch open them |
| `E5-macOS13` | macOS 13 has no proxy setting for a web view: raise the minimum, or keep 13.3 with a Known limit? | Keep 13.3; macOS 14 and later get the fix through a run-time check; macOS 13 keeps the Known limit |
| `E5-webrtc` (new) | May the Mac app turn off WebRTC in its web views through WebKit's private peer-connection setting, guarded by a run-time check? | Yes when the check finds it; otherwise macOS keeps the old "open" words |
| `E9-decision-2` | The click test sends a picture to the chosen model; a model on another service gets it | The test never sends a screenshot: it sends app-made pictures, and asks once before they go to another service; the command itself refuses a model on another service without that answer |
| `E9-decision-1` (kit E9 table; 00-OVERVIEW lists no OD row for it) | Which screens the hand checks use | The owner's MacBook (Retina) and the PC's monitor, written as hand checks; nothing waits on them to build |

The main session adds the kit's three (E3 decision 3, E5's macOS 13 question, E9 decision 2) to
F-owner.md as OD-46 onward when it first acts on them, and the four new ones after them.

### 2.2 OD-14b: which default wins

F-owner.md's OD-14b row gives the safe default "benchmarks in a throwaway folder only; the terminal
stays unconfined". The same file says (F-owner.md:585) that the E-section's own write-up may refine
the defaults of OD-14a and OD-14b, and that the write-up's table then wins. E3's table answers the
same question (confinement that differs between the Mac and Windows) with "yes, with the
differences listed in Settings and SECURITY.md". So this plan builds Mac confinement for benchmarks
and for the terminal, on by default, with a switch to turn it off. This is the first owner question
in section 7: the owner can still choose "benchmarks only".

### 2.3 App rules

- Works offline, no account, no telemetry: nothing here contacts anything. The refusing proxy
  (E5) never connects out. The click test (E9) talks only to the model the person chose, and asks
  first when that model is on another service.
- Data stays on the computer: confinement closes ways a command could send data out (network,
  DNS, local sockets). The proxy's log lines stay in the app's log.
- Secrets in the keychain: a confined command cannot reach the keychain service at all (measured,
  section 3.3; tested in E3.2b). No new secret is stored.
- Recordings: not touched.

### 2.4 What this Mac cannot do, for all three items

- Windows: the PC is not reachable. Windows code is written and unit-tested here where it is a pure
  function; anything that needs WebView2, an AppContainer or real Windows input is the owner's.
- Linux: the e2e scenarios run only on Linux under xvfb and tauri-driver, and CI does not run them
  (BUILD-ENV.md:264). On this Mac they cannot run.
- The real app: builders never run the dev app here, because it would share the installed app's
  data folder (plan.md "Global constraints"). Real-window checks are the owner's.
- Real models: the owner's models folder is not a test path; checks that need a real model's
  answers (benchmark scores, click-test hit rates) are the owner's.

## 3. E3. Terminal commands and benchmarks held in by the system

### 3.1 What the user gets

- On the Mac, a terminal command the model runs can change files only in the chat's folders and
  the temporary folders. It can never change the app's own folders (database, settings, logs,
  install folder, saved-key folders) or the skill folders, even when one of them sits inside a
  project folder, and outside Full access it never changes shell start-up files, ssh, gpg and git
  settings, the coding apps' settings or login items. It reaches the internet only when the person
  allows it for that one command.
- A benchmark's checks and the model's commands in a benchmark can change only the run's folder
  and the run's temporary folder, and never go online.
- When confinement stops a command, the tool result says so in plain words, and says what to do.
- Settings → Permissions gains a switch to run terminal commands unconfined (off). While it is on,
  every chat header shows "Unconfined" in red next to the mode.
- On Windows and Linux nothing changes in 0.5.0, and Settings says so on those systems.

### 3.2 Today

- A command runs with the user's full rights (`SECURITY.md:259-295`, "The terminal is not a
  sandbox"). The terminal's header (`crates/tools/src/terminal.rs:1-24`) lists the shells and the
  environment rules and nothing that limits a command. `TerminalShell` (`:58`) is PowerShell 5.1
  with `-EncodedCommand` on Windows, `/bin/zsh -lc` on the Mac and `/bin/sh -c` elsewhere.
  `TerminalConfig` (`:93-100`) holds the shell, the start-up environment and the pass-through
  list. The spawn is at `:857-863`: `runtime::SpawnSpec::new(&program, cwd).args(args).env(self.env())`,
  then `runtime::spawn(spec)`.
- The spawn helper (`crates/runtime/src/spawn.rs:1-22`) gives a child two things: it ends with the
  app (Job Object on Windows, process group on Unix) and it starts from an empty environment plus
  an allowlist. `SpawnSpec` is at `:182`. `build` (`:300`) returns a `CommandWrap`, not a `Result`,
  and `command_wrap` (`:296-298`, used for MCP servers at `crates/mcp-host/src/stdio.rs:503`) hands
  that builder out, so a step that can fail must sit where an error can be returned: `spawn_with`
  (`:673`, behind `spawn` at `:409`), and `spawn_with_fds` (`:449`) and `spawn_with_handles`
  (`:525`), which call `build` themselves.
- No sandbox exists anywhere. "sandbox-exec" appears only as a program name in the policy's list of
  programs that run other programs (`crates/policy/src/command/coding_apps.rs:181`).
- `scripts/check-spawn.sh` allows process creation only in files whose path starts with
  `crates/runtime/src/spawn`, and forbids `dlopen`, `LoadLibrary` and the like elsewhere (not
  `dlsym`).
- The folders a describer knows: `ChatContext` (`crates/mcp-host/src/builtin.rs:111-135`) has the
  approved folders, the working folder, the forbidden folders (app data, logs, install folder,
  browser profiles, saved-key folders: `src-tauri/src/permissions.rs:130-152`), the skill folders,
  the skill roots ("the terminal is not limited by this", `builtin.rs:123-127`) and `full_access`
  ("the approved folders are the whole computer", `:130-134`). The terminal checks the working
  folder against approved plus skill folders (`terminal.rs:173-184`).
- Approving a folder that holds one of the app's folders, or sits inside one, is refused
  (`src-tauri/src/permissions.rs:189-197`, `overlaps` `:155-157`). The home folder holds the app's
  data, its logs and `~/Library/Keychains` (`AppDirs` `:74-97`, `key_stores` `:108-128`), so on
  the Mac neither it nor any folder above it can be approved. Folders inside the home folder, such
  as `~/.config`, `~/.ssh`, `~/.claude` or `~/Library/LaunchAgents`, can each be approved (the
  broad-folder warning, `is_broad` `:55-71`, does not cover them).
- File writes to shell start-up files, git and ssh settings, the coding apps' settings and
  autostart folders always ask (`crates/policy/src/files.rs`: the lists `:11-51`,
  `always_ask_reason` `:63-127`), and keep asking in Allow all (`keep_asking` `:132`). A command
  that only writes them from inside a script is not seen by these rules.
- The network flag of a command: `Verdict::network` (`crates/policy/src/command.rs:54-56`) is set
  for the network programs (`crates/policy/src/allow_all.rs:128-166`: curl, wget, ssh, rsync, gh,
  ...), for git's network subcommands (`:168`), and for any line that cannot be fully broken down.
  Package installs (`npm install`, `pip install`) do not set it; A2.2 (waiting on OD-3) would add
  them as `installs_packages`.
- The policy engine (`crates/policy/src/engine.rs:284-379`): Full access returns at once after
  hard limits (`:306-308`); coding apps ask next (`:309-320`); skills and app data are allowed only
  when their risk is `Normal` (`:324-330`); Allow all asks only for `keep_asking` actions and for
  `network` actions after untrusted content (`:334-348`); Ask first reads grants. `Risk` has two
  values, Normal and AlwaysAsk (`engine.rs:9-17`), compared with `==` only, never matched in full.
- An `Approval` (`crates/agent/src/turn/mod.rs:239-254`) is Allow once, Allow for this chat, Deny or
  Cancelled; it is never stored (the app's sinks ignore `ApprovalResolved`, `src-tauri/src/turns.rs:1430`).
  The runner describes the call (`crates/agent/src/turn/runner.rs:1890-1898`), asks, turns a "for
  this chat" answer on a once-only card into Allow once (`:1948-1956`), matches the answer in full
  (`:1961-1990`), hands the same `action` to the tool (`:2002`) and keeps it in `Processed.action`
  (`:2072`), which reaches the audit row. `resolve_approval` (`src-tauri/src/turns.rs:373-409`)
  parses the decision text and makes the same downgrade (`:392-398`); the pending card keeps the
  card it sent, reason included (`PendingCard` `:294-315`, `ApprovalDto.reason` `:352`). A second
  full match on the answer is in `ask_during_call` (`:500-506`); two `matches!` checks on it are
  not full matches, so the compiler would not point at them (`:499` in `ask_during_call`, and
  `:575`, where computer input steps aside after an allow).
- The audit row (`audit_entry`, `src-tauri/src/turns.rs:1221-1283`): the decision comes from a fixed
  list (`crates/store/src/schema.rs:135-137`), so a new decision value would need a schema step;
  `arguments` is the model's own call, through `tool_select::finder::audited` (`:1252`); the risk
  is the action's risk as text (`:1246`, also `:779`); the note is free text, and Full access
  already uses it to say what let a call through without a new decision value (`:1203-1207`,
  `FULL_ACCESS_NOTE` in `src-tauri/src/approvals.rs:51`).
- `Action` (`engine.rs:154-188`) has no `Default` and is built as a struct literal in about thirty
  files, so a new field would touch every one of them. A tool's `call` receives the approved
  `Action` (`terminal.rs:816-829` reads `action.payload`); `CallContext` is built in 51 places.
- The terminal describer sets `Risk::AlwaysAsk` for an always-ask command and puts "Always asks:
  <why>." at the top of the preview (`terminal.rs:779-797`).
- Benchmarks: a fresh folder under the system temporary folder (`src-tauri/src/evals/workspace.rs:1-8`,
  `create` `:24`), the verification files in a second temporary folder (`create_private` `:40`),
  the command allow-list (`src-tauri/src/evals/sandbox.rs:433`), and the checks through
  `run_program` (`src-tauri/src/evals/verify.rs:520`; called for the check script at `:342`, for a
  syntax check of the model's files at `:478`, and for the toolchain probe `<program> --version` at
  `:61`, which runs at setup, `src-tauri/src/evals/commands.rs:488` and `:544`), whose header says
  the script "is not confined" (`verify.rs:13`). The run's `Setup` already carries the
  forbidden folders (`src-tauri/src/evals/bench.rs:174-183`), and the model's terminal is a clone of
  the start-up terminal (`bench.rs:203`). Run folders left by a crash are swept from the temporary
  folder, and only from there (`workspace.rs:191-234`).
- Settings live in a key/value table with JSON values (`crates/store/src/schema.rs:250-254`). The
  terminal's pass-through list is the model to copy: a key (`src-tauri/src/toolset.rs:191`), a
  get and a set command that rebuilds the terminal server (`toolset.rs:142-187`), read at start
  (`src-tauri/src/lib.rs:572-576`).
- Docs: `SECURITY.md:259-295` "The terminal is not a sandbox". `CHANGELOG.md:513` (`:521` at
  `3df1512`; 0.0.4 Known limits) says a benchmark is not a sandbox (the kit cites `:502`).
- Already right: Full access shows in the danger colour in the header and under the box
  (`src/components/AllowAllButton.tsx:30-42`, hints `:44-49`, header button `:128-139`).

### 3.3 Measured on this Mac (the E3.1 tool table)

`/usr/bin/sandbox-exec` is present on macOS 26.6. Its manual page calls it deprecated, but it runs.
Two kinds of profile were tried.

**A. The kit's profile: allow everything, then deny writes, IP connections.**

| Check | Result |
|---|---|
| Write inside the project folder | works |
| Write outside it | refused ("Operation not permitted") |
| An app-data folder inside the project, denied by a later rule | refused (later rules win) |
| A symbolic link in the project pointing outside | write refused |
| Making a new hard link to a file outside | refused |
| A hard link that already existed in the project | **the outside file changes** (Known limit) |
| `mv` a file out of the project | refused |
| TCP to 127.0.0.1 with `(deny network-outbound (remote ip))` | refused (loopback too) |
| DNS lookup of example.com with unix sockets allowed | **resolves**: mDNSResponder's socket carries the name out |
| DNS with every outbound connection denied | fails |
| `launchctl submit` from inside | refused by launchd |
| LaunchServices (`lsappinfo front`) | **answers**; closed only when its service names are denied |

Allow-by-default leaves doors open: DNS through a local socket is a way to carry data out, and
LaunchServices, Apple events and other system services can start programs outside the sandbox (a
`.command` file opened in Terminal runs unconfined).

**B. Deny by default, with a short measured allowlist (the profile in 3.5).**

| Tool | Result |
|---|---|
| `/bin/zsh -lc 'echo'` (the terminal's own shell) | works |
| git: `--version`, `init`, `add`, `commit`, `status` | works |
| Python 3: a script with `tempfile` and a `multiprocessing` pool of 2 | works (an earlier hang was the probe's own mistake: a pool cannot find a function defined in `-c` code on macOS; from a script file it works confined and unconfined) |
| Node: write a file; a child process with an IPC channel | works |
| npm: `--version`, `init -y` | works |
| cargo and rustc through rustup: `--version`; `cargo new` and `cargo build` with no dependencies and the target folder in the project | works |
| clang: compile and run a C file (SDKROOT set), `xcrun --show-sdk-path` | works with only the per-user temporary folder writable |
| Write into the per-user cache folder (`getconf DARWIN_USER_CACHE_DIR`) | refused, as designed |
| `security find-generic-password` (keychain) | not reachable |
| `pbcopy` (clipboard) | fails |
| DNS lookup | fails |
| Reviewer, the profile of 3.5 as written: `osascript -e 'return 1'` | runs: a script that stays in its own process sends no Apple event, so this is not a door |
| Reviewer: `launchctl print system`, `launchctl print gui/<uid>` | answer: reading launchd is not a door |
| Reviewer: `launchctl bootstrap gui/<uid>` of an inert plist in the write folder | refused (exit 5); E3.2b's test first checks that the same plist is accepted unconfined, then removes it |

The services the door tests look up, read from `/System/Library/LaunchDaemons` and
`/System/Library/LaunchAgents` on macOS 26.6: Apple events `com.apple.coreservices.appleevents`;
LaunchServices `com.apple.coreservices.launchservicesd`, `com.apple.lsd.open`, `com.apple.lsd.openurl`;
login items `com.apple.coreservices.sharedfilelistd.xpc`; keychain `com.apple.SecurityServer`;
clipboard `com.apple.pasteboard.1`.

Not measured here, left to E3.2b's tests and the owner: pip, npm, cargo and go with dependencies to
fetch (they need the internet allowance), `cargo build` offline with registry dependencies (cargo
takes a lock file in its home folder), Swift (module cache), Docker's CLI (its socket is closed on
purpose), git over https with a saved password, PowerShell modules (Windows).

**Decision: deny by default.** It closes the system-service doors by default instead of listing
them one by one. If E3.2b's tool tests show an everyday tool that cannot be made to work with a
narrow allowance, the fallback is the kit's allow-by-default profile plus explicit denials of every
outbound connection (unix sockets included), Apple events, the LaunchServices service names, the
keychain service and the clipboard; the T4 reviewer must agree to the fallback, and SECURITY.md
must name the doors it leaves.

### 3.4 The confinement layer (E3.2a)

New files whose names start with `spawn`, so `check-spawn.sh` allows them:
`crates/runtime/src/spawn_confine.rs`, `crates/runtime/src/spawn_confine/macos.rs`,
`crates/runtime/src/spawn_confine/windows.rs`.

- `Confinement { write: Vec<PathBuf>, never_write: Vec<PathBuf>, network: Network }`,
  `enum Network { Off, On }`. The caller lists every folder: the layer adds only the device files
  every program needs (`/dev/null`, `/dev/tty`, `/dev/zero`, `/dev/fd/*`, pseudo-terminals).
- `SpawnSpec::confine(Confinement) -> SpawnSpec` stores it.
- The rewrite is one step called at the top of `spawn_with` (behind `spawn`), `spawn_with_fds`
  and `spawn_with_handles`, where an error can be returned: on macOS the program becomes
  `/usr/bin/sandbox-exec` with `-p <profile>`, one `-D NAME=value` per folder, then the program's
  absolute path (resolved before, because the environment is cleared) and its arguments. Elsewhere
  a confined spec returns `io::ErrorKind::Unsupported` and nothing starts. `command_wrap` refuses a
  confined spec (it returns the same error through a new `try_command_wrap`, or panics in debug
  builds if one is passed): it must never drop a confinement silently. The rewrite step does not
  call `confinement_available()`; the callers decide what to do where confinement is missing.
  As built (E3.2a): the parameters are `W0`, `W1`, ... for the write folders, `N0`, ... for the
  never-write paths and `P0`, ... for the folders above them, and a `--` comes before the program,
  so nothing after it is read as an option of `sandbox-exec`. In a release build `command_wrap`
  hands out a command that never starts. The private `build` behind every entry point does the
  same with a spec that is still confined, in every build, so an entry point that forgot the
  rewrite step cannot run it unconfined.
- `sandbox-exec` replaces itself with the program (same process id), so the process group and
  kill-on-close keep working; a test proves it.
- Paths: canonical real paths (`/var` becomes `/private/var`, `/tmp` becomes `/private/tmp`, links
  resolved), duplicates removed. A write folder that does not exist is left out. A never-write
  path (folder or file) that does not exist yet is kept by its canonical parent plus its name, so a
  folder or file made later is still closed. As built (E3.2a), also:
  - The Data volume's second names (`/System/Volumes/Data/...`) are turned back into the usual
    ones. The sandbox matches the usual name: measured on macOS 26.6, a never-write rule written
    with the other name let writes through.
  - A never-write link is closed itself, with every link after it and where the last one leads
    (made yet or not). Every link the system follows on the way to any of them that lies in a
    write folder is closed too, so none can be pointed somewhere else.
  - A never-write path that cannot be placed (relative, `..` in the part not made yet, a loop of
    links) stops the spawn; it is never dropped.
- Folders above a never-write path (the review's point in README.md section 9; built in E3.2a): a
  rule on a path holds for that path only, so renaming a folder above it moved the protected file
  out from under its rule. Every folder above a never-write path, up to the root (not included),
  gets a `P` parameter and the rule in 3.5. It refuses making the folder, removing it, renaming or
  swapping it away (`renamex_np` with `RENAME_SWAP` included), and renaming or swapping another
  folder onto it; measured on macOS 26.6, a rename is checked as an unlink of its source and a
  create of its target (and an unlink of a target that exists). The folder's times and mode stay
  writable, so `touch`, `cp -a`, `tar -x` and `rsync -a` into a project folder that holds a
  protected folder work; they cannot move anything. Without the rule, the rename and the swap (one
  way round or the other) put a planted folder under the protected name; the tests' controls show
  it.
- Mounting a file system on a path, or unmounting one, is closed twice. Deny by default closes it
  on every path, never-write paths included: no rule allows `file-mount` or `file-unmount`, and
  `file-write*` does not include them (measured on macOS 26.6 by asking the sandbox with
  `sandbox_check`, so nothing was mounted). The rule on the folders above names them again, so
  those stay closed even under a later rule that allowed mounting. It uses `file-mount` and
  `file-unmount`, the names Apple's own profiles use and `sandbox_check` knows; `file-write-mount`
  and `file-write-unmount` are aliases that only the profile compiler accepts.
- The profile's text depends only on how many folders there are, never on their names: folders
  reach it only as parameters (`(param "W0")`), so a folder name with a quote, a bracket or a new
  line cannot change it. A test checks exactly that.
- `confinement_available() -> Result<(), Unavailable>`, the self-test. On macOS it runs two
  programs through the same rewrite step, under the real profile of 3.5 with Network Off and one
  fresh temporary write folder: `/usr/bin/true`, and `/bin/zsh -f -c 'echo ok > "$1"' zsh <folder>/probe`
  (`-f` so no start-up file of the person's runs). It is Ok when both exit with 0 and the file
  holds `ok`. Each run has a 5-second limit; a run past it is killed and counts as a failure, so a
  macOS that renames a service the profile needs, and makes programs hang, is caught here instead
  of in every command. An Ok is kept for the app's life; an Err is kept for one minute, then the
  next call tries again, so a moment of heavy load does not switch commands off until a restart.
  The logic sits in a function that takes the profile, the programs, the limit and a clock, so
  tests can pass a broken profile, a slow program and a fake clock. On Windows (until E3.5) and
  Linux it answers "not on this system". As built (E3.2a): the folder also holds one never-write
  file, `closed` (never made), beside the probe's file, so the profile the self-test runs has the
  rules on never-write paths and on the folders above them too, and a macOS that refused those
  rules fails the self-test. A crash during the self-test can leave its folder behind
  (`harnessui-confine-check-<16 hex digits>` in the temporary folder, readable only by this
  user), empty or holding the `probe` file.
- The layer never runs a confined spec unconfined by itself.

### 3.5 The Mac profile

Measured starting point (profile B in 3.3, written for this design and re-run as written by the
plan's reviewer; E3.2b may only add narrow allowances that a test needs, each with a comment saying
which tool needed it):

```scheme
(version 1)
(deny default)
(allow process-exec process-fork)
(allow signal (target same-sandbox))
(allow process-info* (target same-sandbox))
(allow file-read*)                      ; reading stays as today
(allow user-preference-read sysctl-read)
(allow pseudo-tty)
(allow ipc-posix-sem)
(allow ipc-posix-shm-read-data ipc-posix-shm-read-metadata
       (ipc-posix-name "apple.shm.notification_center"))
(allow mach-lookup
       (global-name "com.apple.system.opendirectoryd.libinfo")
       (global-name "com.apple.system.notification_center")
       (global-name "com.apple.logd") (global-name "com.apple.system.logger")
       (global-name "com.apple.cfprefsd.daemon") (global-name "com.apple.cfprefsd.agent"))
(allow file-write-data file-ioctl
       (literal "/dev/null") (literal "/dev/tty") (literal "/dev/zero") (regex #"^/dev/fd/"))
(allow file-write* (subpath (param "W0")) (subpath (param "W1")) ...)   ; one per write folder
(deny file-write* (subpath (param "N0")) (subpath (param "N1")) ...)    ; after the allows: wins
(deny file-write-create file-write-unlink file-mount file-unmount
      (literal (param "P0")) (literal (param "P1")) ...)  ; folders above them (3.4), on one line
```

The text as built is in `crates/runtime/src/spawn_confine/macos.rs` (`BASE`, `NETWORK_ON`,
`PARENT_RULE`, `profile`); each rule with folders is one line there, and a rule with no folders is
left out.

- Network Off: no network rule at all. Deny by default then closes IP connections (loopback
  included), binding and listening, outbound unix sockets (Docker, ssh-agent, mDNSResponder, so no
  DNS) and the system's network services.
- Network On adds `(allow network*)`, `(allow system-socket)` and the services name lookups and
  TLS need. Candidates to measure in E3.2a: `com.apple.SystemConfiguration.configd`,
  `com.apple.trustd`, `com.apple.trustd.agent`, `com.apple.networkd`, `com.apple.dnssd.service`.
  The tests use only local listeners; the real internet is the owner's hand check. Measured in
  E3.2a: only `com.apple.trustd.agent` is added. `nscurl` (the system's TLS) failed every
  certificate check without it (-1202), and `com.apple.trustd` alone was not enough; `curl` did
  not need it. `configd`, `networkd` and `dnssd.service` were not needed for name lookups, local
  connections or `curl` and `nscurl` to a website.
- Never allowed, in either mode: LaunchServices, Apple events, the login items list, the keychain
  service (`com.apple.SecurityServer`), the clipboard, launchd job loading, authorization services.
  Deny by default does this. E3.2b proves the important ones without launching anything, sending
  an Apple event or raising a privacy prompt, whether the door turns out open or closed: the
  service lookups of 3.3 from inside a confined probe, `lsappinfo front` (read only), and
  `launchctl bootstrap` of an inert plist.

### 3.6 Which folders a command may change

| Caller | write | never_write | network |
|---|---|---|---|
| Terminal, Ask first or Allow all | the chat's approved folders (global plus the chat's own; the working folder is one of them), the per-user temporary folder (`std::env::temp_dir()`, canonical), `/private/tmp` | the chat's forbidden folders, the skill roots, the protected places of the home folder | Off, or On for one command the person allowed |
| Terminal, Full access | the whole computer (`/`; in Full access the approved folders are the whole computer, `builtin.rs:130-134`) | the forbidden folders, the skill roots | On (Full access never asks, so it cannot ask for the internet) |
| Benchmark terminal (the model's commands) | the run's folder, the run's temporary folder | the run's forbidden folders | always Off |
| Benchmark checks (`run_program`) | the run's folder, the run's temporary folder | the forbidden folders | always Off |

- Skill folders that are not inside an approved folder are readable, not writable: a skill added
  there would be loaded and run later.
- The protected places of the home folder (`E3-protected`): a new
  `policy::files::protected_home_places(home)` builds them from the lists the file policy already
  uses for always-ask writes (`crates/policy/src/files.rs:11-51`), so the two cannot drift apart:
  the shell start-up files in the home folder (`.zshrc`, `.zprofile`, `.zshenv`, `.zlogin`,
  `.bashrc`, `.bash_profile`, `.profile` and the rest of that list), `.config/fish`,
  `.config/powershell`, `.gitconfig`, `.git-credentials`, `.netrc`, `.config/git`, `.ssh`, `.gnupg`,
  `.claude`, `.claude.json`, `.codex`, `.mcp.json`, `.config/autostart`, `Library/LaunchAgents` and
  `Library/LaunchDaemons`: every place on those lists except `.git`, placed in the home folder. The
  home folder is the terminal's start-up `HOME`, canonical. They matter when an approved folder contains one of them (for example `~/.config` or
  `~/.ssh`); the home folder itself can never be approved (3.2). In Full access, and with the
  unconfined switch on, commands can change them, as the file tools can in Full access; SECURITY.md
  says so. A project's own `.git`, `.claude` or `.mcp.json` stays writable (git needs `.git`); that
  is the "planted file" Known limit in 3.14.
- Package caches (`E3-caches`): not writable by default. For a command the person allowed online,
  these folders under the home folder become writable too: `.npm`, `.cache/pip`,
  `Library/Caches/pip`, `.cargo/registry`, `.cargo/git`, `go/pkg/mod`, `Library/Caches/go-build`,
  `.cache/yarn`, `Library/Caches/Yarn`, `Library/pnpm/store`, `.bun/install/cache`. A fixed list in
  the code, each one a separate parameter. Writing them is how installs work; the risk is a
  poisoned cache that a later unconfined install trusts, and the person has just said yes to that
  one command.
- A benchmark run gets its own temporary folder, made like the run's folder (a random name with
  the prefix `harness-tmp-`, removed with the run, known to the left-over sweep), and `TMPDIR`
  points at it. E3.4 gives the terminal a "benchmark" rule that takes this folder; E3.3 makes the
  folder for each run and gives it to the model's terminal and to the checks.
- The benchmark's verification folder moves to a fixed private parent,
  `<temp>/harnessui-private/harness-verify-<random>`, and that parent joins the forbidden folders
  (`permissions.rs:130-152`). So no chat's command can change a running benchmark's check, and no
  file tool can open it, the run's own model included. The left-over sweep (`workspace.rs:191-234`)
  also looks there. One side effect: approving the per-user temporary folder itself is then
  refused, because it holds a forbidden folder (`/private/tmp` is a different folder and is not
  affected).

### 3.7 Internet for one command (E3.8a, E3.8b, E3.9)

- **The fact (E3.8a).** The policy crate gains a narrow `internet` fact for a command line (in
  `allow_all.rs` `command_facts`, copied into `Verdict`): set for the network programs, git's
  network subcommands, and package installs and downloads (npm, pnpm, yarn and bun install, add
  and ci; npx, pnpm dlx, yarn dlx, bunx; pip, pip3 and `python -m pip` install; uv pip install,
  uv add, uvx; pipx install and run; cargo install and fetch; go get and install; gem install;
  brew install). It is narrower than `network`, which also covers lines that cannot be broken
  down; those still run confined without internet. This is one list in one place; if OD-3 brings
  A2.2 in, A2.2's `installs_packages` reads the same list.
- **The mark (E3.8a).** `Risk` (`engine.rs:9-17`) gains two values instead of `Action` gaining
  fields (a new field would touch the thirty-odd files that build an `Action`; a new risk value
  touches none of them, nothing matches `Risk` in full, and the audit already stores the risk as
  text):
  - `NeedsInternet`, set by the terminal's describer only when confinement applies to this call
    (chat rule, not Full access, switch off, a system that confines) and the fact is set or
    `internet` is true;
  - `InternetAllowed`, the runner's mark after the person's answer.
- **The engine (E3.8a).** A new step right after the Full access return (`engine.rs:306-308`) and
  before everything else, coding apps included: `NeedsInternet` (and a stray `InternetAllowed`)
  asks with a once-only card and the new reason `AskReason::NeedsInternet` (serialised
  `needsInternet`). Grants never cover the internet, and Allow all asks too. A once-only card never
  weakens a command that would have asked anyway (an always-ask wrapper, a coding app, a command
  that keeps asking in Allow all); its card just carries the internet choice. Skills and app data
  stay unaffected: their step allows only a `Normal` risk (`:324-330`).
- **The model can say so (E3.8b).** `run_command` gains an optional boolean `internet` ("the
  command needs the internet"). The tool's description tells the model that commands run confined
  and how to ask.
- **The answer (E3.8b).** `Approval::AllowInternetOnce` (decision text `allowInternetOnce`).
  `resolve_approval` accepts it only for a card whose reason is `needsInternet` (it reads the
  reason from the pending card's `dto`); anywhere else it becomes Allow once, as a forged "for this
  chat" does today. The runner checks again, with the reason it has in hand: an `AllowInternetOnce`
  answer on a card of any other reason counts as Allow once. Allow once on an internet card runs
  the command confined without internet. No grant is recorded. Both full matches on `Approval`
  (`runner.rs:1961-1990`, `turns.rs:500-506`) handle the new value; the compiler finds them. The
  two `matches!` checks it does not find are handled by hand: `turns.rs:575` counts the new value
  as an allow; `turns.rs:499` is in `ask_during_call`, whose cards are never internet cards, so
  the value reaches it already turned into Allow once by `resolve_approval`.
- **The runner (E3.8b).** Right after a describer returns (`runner.rs:1892`), the runner turns any
  `InternetAllowed` into `NeedsInternet`, so no describer can hand it out; a test proves it. After
  an `AllowInternetOnce` answer it sets the action's risk to `InternetAllowed`; that same action
  goes to the tool (`:2002`) and to the audit row (`:2072`). The terminal's `call` uses
  `Network::On` when the risk is `InternetAllowed` or the chat is in Full access, and then adds the
  cache folders of 3.6.
- **The audit row (E3.8b).** The decision stays `allow_once` (no new value, so no schema step), and
  `arguments` stays exactly what the model sent: the model's `internet: true` is a request, not a
  grant, and the install list can raise the card without it. What the person granted is written by
  the app in the two places it owns: the risk column (`internetallowed` after Allow once with
  internet, `needsinternet` after plain Allow once; `turns.rs:1246` writes the action's risk) and
  the note `Internet allowed for this command` (a constant `INTERNET_NOTE` next to
  `FULL_ACCESS_NOTE`, `src-tauri/src/approvals.rs:51`, set in `audit_entry` when the risk is
  `InternetAllowed`; the same pattern as Full access, `turns.rs:1203-1207`). The tool card's
  decision label for that call reads "allowed once with internet". The audit view shows a note in
  brackets after the decision, as it does for a denial's note
  (`src/components/PermissionsSettings.tsx:358-359`), so it needs no change.
- **Always-ask and internet together.** The describer can set one risk value, so a command that is
  always-ask and wants the internet gets `NeedsInternet`. Its card is once-only either way, and the
  row still shows the always-ask reason: the describer keeps "Always asks: <why>." at the top of
  the preview (`terminal.rs:779-781`), and the audit stores the preview. A test checks both.
- **Existing tests (E3.8b).** On the Mac a network command in Allow all now meets the internet
  card where it used to run, or asked for another reason. The tests that expect the old path
  (`crates/tools/tests/allow_all.rs`) keep testing it with the off rule, which still exists (the
  switch, Windows, Linux), and each gains a twin for the confined path. None is deleted or
  loosened.
- **The card (E3.9).** For reason `needsInternet` the card shows three buttons: Allow once (no
  internet), Allow once with internet, Deny; and one line saying the permission is for this one
  command. Subagent cards use the same card.

### 3.8 The three approval modes

| Mode | What runs without a card | Files a command may change | Internet |
|---|---|---|---|
| Ask first | as today | approved folders, temporary folders; never the app's folders, skill roots or protected places | asks every time it is wanted; never by grant |
| Allow all | as today, except commands that want the internet | the same | asks every time it is wanted |
| Full access | everything (OD-14a: a saved Full access start mode still applies at launch) | everything except the app's own folders and skill roots (protected places included) | on |
| Any mode, "Run terminal commands unconfined" on | as the mode says | everything | as today |

This is a visible change in Allow all: `npm install` used to run without a card and now asks once
for the internet. [design.md, A2](../design.md#a2-allow-all-after-the-model-has-read-outside-content)
is the related Allow all work; [A10](../design.md#a10-talk-in-a-chat-set-to-allow-all-or-full-access)
already keeps Talk away from approvals, so Talk never answers the internet card either.

### 3.9 Benchmarks (E3.3; the benchmark rule in E3.4)

- E3.4 gives the terminal three rules: chat (the default), benchmark (write the approved folders,
  which in a run are the run's folder, plus the run's temporary folder it is given; internet
  never), and off (the switch). E3.8b makes the benchmark rule answer an `internet: true` argument
  with a plain refusal.
- E3.3 does the benchmark side: for each run it makes the run's temporary folder, gives the model's
  cloned terminal (`bench.rs:203`) the benchmark rule with that folder and `TMPDIR`, and confines
  `run_program` (`verify.rs:520`) for the check script (`:342`) and the syntax check (`:478`):
  write the run's folder and the run's temporary folder, never write the forbidden folders, network
  Off. The toolchain probe (`:61`) runs a fixed `--version` of a program found on `PATH` at setup,
  before any model command, and stays as it is. E3.3 also moves the verification folder under the
  private parent and teaches the sweep both new places.
- On a system without confinement (Windows, Linux) benchmarks run as today, the confirmation's
  words stay, and the Known limit stays for those systems.
- On a Mac where `confinement_available()` fails, a check is not run; its result gives the reason
  "this Mac could not confine the check" through the existing failure path (`outcome(check, Err(..))`,
  as `verify.rs:328` does for a check that could not be written).

### 3.10 The switch and the header mark (E3.6)

- Setting key `terminalUnconfined` (JSON boolean, missing means false) in the settings table: no
  schema step. Global, never per chat. Only the main window can change it, through
  `set_terminal_unconfined(on)`, which saves it and rebuilds the terminal server as
  `set_terminal_pass_through` does (`toolset.rs:154-187`). `get_terminal_confinement()` returns
  `{ available, unconfined }`. A confined command cannot change it (the database is in a
  never-write folder). E3.4 adds the key and reads it at start; E3.6 adds the commands and the UI.
- Settings → Permissions, next to "Terminal environment" (`src/components/PermissionsSettings.tsx:195-239`):
  a switch with a help line and the "can still read your files" note. On Windows and Linux the
  switch is not shown; one line says commands are not confined on this system.
- The header: while the switch is on, a red "Unconfined" mark next to the mode button in every chat
  (in `AllowAllButton.tsx`, the danger look of Full access, a lock-open icon). At 720x480, where the
  header shortens labels, the icon stays with its red colour, `aria-label` and tooltip; the word
  shows when there is room. It must never be hidden in a menu (plan.md review focus 3 lists the
  marks that must always show; this joins them).
- The flag reaches the header through a small store read once at start and updated by the Settings
  switch (the setting changes nowhere else).

### 3.11 Windows and Linux in 0.5.0

The terminal checks `confinement_available()`. On Windows and Linux it runs commands as today, and
the tool description says commands are not confined there. On a Mac where it fails and the switch
is off, a command is refused with: "This Mac could not start its sandbox for commands, so the
command did not run. To run commands as before, turn on Run terminal commands unconfined in
Settings → Permissions." A Mac never falls back to unconfined by itself.

### 3.12 Words

`src/lib/words.ts`, block `// 0.5.0 (E3.6, E3.9): confined terminal commands`. Written for this
plan:

```ts
export const CONFINE = {
  switchLabel: "Run terminal commands unconfined",
  switchHelp:
    "When this is off, a command can change files only in this chat's folders and the temporary folders, and goes online only when you allow it for that command. When it is on, commands can change any of your files and use the internet. Turn it on only for a tool that does not work confined.",
  readsNote: "Confined commands can still read your files.",
  notOnThisSystem: "On this system terminal commands are not confined: they can change any of your files and use the internet.",
  badge: "Unconfined",
  badgeTitle: "Terminal commands can change any of your files and go online without asking.",
  cardNote: "This command wants to go online. The permission is for this one command.",
  allowWithInternet: "Allow once with internet",
} as const;
```

Words in Rust, for the model and shown in the tool card (`crates/tools/src/terminal.rs`):

- Added when a confined command ended with a failure and its output names a refused write ("Operation
  not permitted") or a refused connection or name lookup: "The command ran confined: it may change
  files only in this chat's folders and the temporary folders, never the app's own folders, skill
  folders, shell start-up files, ssh, gpg or git settings, or login items, and it had no internet.
  If it needs the internet, call run_command again with internet set to true; the user will be
  asked. To change one of those protected files, use the file tools, which ask the user. If it
  must change files elsewhere, tell the user: they can turn on Run terminal commands unconfined in
  Settings → Permissions."
- The refusal of 3.11, and for the benchmark rule "Commands in a benchmark never have the internet."
- The tool description gains one sentence saying the same up front, only where confinement
  applies, so the model can ask before it fails.
- In `src-tauri`: the audit note `Internet allowed for this command` and the tool card's decision
  label "allowed once with internet" (3.7), next to the existing note and labels
  (`decision_name`, `turns.rs:1182-1216`; `approvals.rs:51`).

These are a third documented exception to the words rule (plan.md "Global constraints" names two:
A1.2's start-up box and the errors.rs messages): text a tool returns to the model, its description,
and the audit's own note and label. They are Rust because the model and the audit read them with no
webview in between, as every tool's results are today (for example `terminal.rs:847-849`). The
switch's name is one Rust constant, `UNCONFINED_SWITCH_NAME`, used by every sentence that names
it. Guards: a Rust test that the sentences contain no "Ctrl+" and name the switch only through the
constant (E3.4), and a test in `scripts/docs_test.py` that the constant equals
`CONFINE.switchLabel` (E3.6, which adds that word), so the two cannot drift.

### 3.13 Screens

- Settings → Permissions with the switch off and on; the header with "Unconfined" next to each of
  the three modes; the internet card. Each at 1200x800, 1024x768 and 720x480, light and dark, with
  `--strict`, before (a worktree of main) and after.
- At 720x480: the header keeps the mode and the mark visible; the card's three buttons wrap to two
  lines rather than overflow.

### 3.14 Threats and failures

| Threat or failure | Answer |
|---|---|
| A command writes outside the chat's folders (the home folder, the Desktop, `~/Library/LaunchAgents` when it is not approved) | Deny by default plus write folders: `confined_write_outside_is_refused`, `a_launch_agent_cannot_be_planted` |
| A command plants persistence inside an approved folder: shell start-up files, ssh or gpg keys, git settings, the coding apps' settings, login items | The home folder itself can never be approved (`permissions.rs:189-197`), but `~/.config`, `~/.ssh`, `~/.claude` or `~/Library/LaunchAgents` can; the protected places are never-write outside Full access, even inside an approved folder: `protected_home_places_stay_closed_even_inside_an_approved_folder`, `a_never_write_file_cannot_be_replaced_by_a_rename`, `every_home_level_always_ask_place_is_protected`. In Full access and with the switch on, commands can change them (`full_access_can_change_protected_places`); SECURITY.md says so (E3.7) |
| A command changes the app's database, settings or logs (to turn the switch on, or approve itself), also through a project folder that holds the app folder, a link, or a path in other letter case | Never-write rules after the allows: `a_never_write_folder_inside_a_write_folder_stays_closed`, `a_link_out_of_the_folder_does_not_let_a_write_through`, `a_differently_cased_path_to_a_never_write_folder_is_refused`; terminal `a_confined_command_cannot_write_the_app_data_folder` |
| A command plants a skill that is loaded later | Skill roots are never-write: `a_confined_command_cannot_write_a_skill_root` |
| A command moves a protected path out from under its rule: it renames, removes, replaces or swaps a folder above it, mounts a file system on one, or points a link on the way somewhere else (E3.2a) | The folders above a never-write path are closed against those, and links on the way that lie in a write folder are never-write (3.4): `renaming_a_folder_above_a_never_write_path_is_refused`, `swapping_a_folder_above_a_never_write_path_is_refused`, `replacing_an_empty_folder_above_a_never_write_path_is_refused`, `a_link_on_the_way_to_a_never_write_path_cannot_be_pointed_elsewhere`; their times and mode stay writable: `a_folder_above_a_never_write_path_can_still_be_touched_and_copied_into`. Mounting and unmounting are closed on every path by deny by default, and on the folders above again by the rule: `a_file_system_cannot_be_mounted_or_unmounted`, which asks the sandbox with `sandbox_check`, so nothing is mounted |
| Escape through another process: Apple events to Terminal, `open`, login items, launchd jobs | Deny by default closes the Apple events, LaunchServices and login-items services and job loading: `an_apple_event_cannot_leave_a_confined_command`, `launch_services_cannot_be_reached_from_a_confined_command`, `the_login_items_list_cannot_be_changed_from_a_confined_command`, `launchctl_bootstrap_of_a_plist_in_the_project_is_refused`. Each is safe if the door is open: nothing is launched, no event is sent, no prompt appears, and the inert plist is removed by a guard. An in-process `osascript -e 'return 1'` still runs (measured); it reaches no other program |
| Data carried out without the internet: DNS through mDNSResponder, Docker's or ssh-agent's socket, a local proxy on 127.0.0.1 | Network Off closes all of them: `confined_dns_lookup_fails_when_off`, `confined_unix_socket_is_refused_when_off`, `confined_connection_to_loopback_is_refused_when_off` |
| A confined command reads a secret from the keychain or the clipboard | Their services are closed: `the_keychain_and_the_clipboard_are_out_of_reach` |
| Profile injection through a folder name | Parameters only: `a_folder_with_a_quote_bracket_or_newline_cannot_change_the_profile`, `the_mac_profile_names_folders_only_through_parameters` |
| sandbox-exec missing, broken, or hanging on a future macOS (a service the profile needs is renamed) | The self-test runs the real profile with a write, with a time limit; the Mac refuses commands instead of running them unconfined: `the_self_test_runs_the_real_profile_and_writes_in_its_folder`, `a_broken_profile_makes_the_self_test_fail`, `a_self_test_that_does_not_finish_counts_as_unavailable`, `a_failed_self_test_is_tried_again_after_a_minute`; terminal `when_the_mac_cannot_confine_commands_are_refused_not_run_unconfined` |
| A confined spec reaches a system without support, or a spawn entry point that forgot the rewrite step | `unsupported_system_refuses_instead_of_running_unconfined`, `command_wrap_never_drops_a_confinement`; as built (E3.2a) also `every_spawn_entry_point_that_can_fail_confines` and `build_never_starts_a_confined_spec_that_skipped_the_rewrite` |
| A confined child outlives the app | `sandbox-exec` keeps the process id: `the_process_group_still_ends_a_confined_child` |
| A forged "allowInternetOnce" for a card that did not offer it | Turned into Allow once in the app and again in the runner: `turns::tests::internet_answer_on_a_card_without_internet_is_allow_once`, `an_internet_answer_on_another_card_counts_as_allow_once` |
| A grant ("Allow for this chat") or Allow all lets a command online | The internet step runs before grants and Allow all: `engine::tests::a_grant_never_covers_the_internet`, `allow_all_asks_for_the_internet` |
| The model sets `internet: true` to go online unasked | It only makes the card appear: `terminal::tests::the_internet_argument_asks_and_never_grants` |
| A describer hands out the internet | Only the runner marks `InternetAllowed`, and it turns a describer's `InternetAllowed` back into `NeedsInternet` before the engine runs: `describe_never_allows_the_internet`, `a_describer_cannot_hand_out_internet_allowed`, `a_stray_internet_allowed_risk_still_asks` |
| Marking a command as wanting the internet weakens its card, or hides that it always asks | The internet card is once-only, like an always-ask card, and the preview keeps "Always asks": `an_internet_card_never_weakens_an_always_ask_command`, `an_always_ask_command_that_wants_the_internet_keeps_its_always_asks_line` |
| The audit log misstates what the person granted (the model's `internet` argument read as a grant) | `arguments` stays the model's; the grant is in the app-written risk and note: `the_audit_row_says_what_the_person_granted_not_what_the_model_asked` |
| A chat's command changes a running benchmark's check | The verification folder moves under a forbidden parent: `the_verify_folder_is_out_of_reach_of_confined_commands` |
| A check writes outside its run folder or goes online | `a_check_cannot_write_outside_its_folder`, `a_check_cannot_reach_the_network` |
| A crash leaves run folders in the new places | The sweep knows the temporary-folder prefix and the private parent: `temporary_run_folders_are_swept_like_run_folders`, `leftovers_in_the_private_folder_are_removed` |
| A chat's command changes a running benchmark's working folder (it sits in the writable temporary folder) | Open, written as a Known limit: it can spoil that run's score, not the check, whose files are in the never-write private folder |
| A hard link that already existed in a project | Open, written as a Known limit (measured, 3.3) |
| Reading private files (SSH keys, `.env`) | Open by design (reading stays as today); with network Off nothing can be sent out unless the person allows the internet for that command; the keychain is closed (measured and tested) |
| Planting a file the person later runs unconfined (a project's `package.json` script, a Makefile, its `.git/hooks`, `.claude` or `.mcp.json`) | Open, written as a Known limit; the app's own git tool already turns repository hooks off (`core.hooksPath` set to the null device, `crates/tools/src/git.rs:323-327`) |
| A coding app (claude, codex) started with `run_command` cannot write its own folders when confined | Open, written as a Known limit; the app's own hand-off to Claude Code and Codex starts them through the spawn helper, not the terminal (`src-tauri/src/outside_agent.rs:1459`), and is not confined, like MCP servers and the other programs the app starts |
| Crash halfway through saving the switch | The setting is one row; a failed save leaves confinement on; a failed terminal rebuild keeps the old (confined) server |
| An older app reads the new data | It ignores `terminalUnconfined` and was unconfined anyway; audit rows written by 0.5.0 hold the risk words `needsinternet` and `internetallowed` and a note, which an older app shows as plain text; `Approval` is never stored |
| An attacker on the same network | Nothing listens; E3 adds no network surface |

### 3.15 Owner decisions

| Decision | Options | Safe default built |
|---|---|---|
| OD-14b (F-owner.md:542) | (a) benchmarks first, then the Mac terminal, Windows after; (b) none. F-owner's safe default: benchmarks only, terminal unconfined; E3's own table, which wins (F-owner.md:585): yes, with the differences listed | Mac benchmarks and Mac terminal commands confined, on by default, with the unconfined switch; Windows and Linux unchanged and said so (2.2). Owner question 1 |
| `E3-loopback` (new) | (a) local ports closed unless the internet is allowed for that command; (b) local ports always open | (a). Owner question 2 |
| `E3-caches` (new) | (a) package caches writable only for a command allowed online; (b) always writable; (c) never writable | (a). Owner question 3 |
| `E3-protected` (new) | (a) the protected places of the home folder are never-write outside Full access; (b) they follow the approved folders like any file | (a). Owner question 4 |
| OD-14a (F-owner.md:541) | (a) a saved Full access start mode still applies after a restart, as today; (b) ask again at launch | (a); confinement stays on in Full access unless the switch is on. Owner question 5 asks whether that is what Full access should mean |
| `E3-decision-3` (kit E3 table) | (a) ask once per folder before adding an access entry (the kit's default); (b) no Windows confinement | Neither is built: E3.5 waits for the owner. Owner question 6 |

### 3.16 Tests

- E3.2a, `crates/runtime/src/spawn_confine.rs` (pure, every system):
  `the_mac_profile_allows_writes_only_in_the_given_folders`, `the_never_write_folders_come_after_the_write_folders`,
  `the_mac_profile_has_no_network_rule_when_off`, `the_mac_profile_names_folders_only_through_parameters`,
  `a_folder_with_a_quote_bracket_or_newline_cannot_change_the_profile`,
  `missing_write_folders_are_left_out_and_missing_never_write_folders_are_kept`,
  `unsupported_system_refuses_instead_of_running_unconfined` (not macOS), `command_wrap_never_drops_a_confinement`,
  `a_failed_self_test_is_tried_again_after_a_minute` (fake clock).
- E3.2a, macOS only, real `sandbox-exec` in temporary folders: `confined_write_inside_works`,
  `confined_write_outside_is_refused`, `a_never_write_folder_inside_a_write_folder_stays_closed`,
  `a_never_write_file_cannot_be_replaced_by_a_rename`, `a_differently_cased_path_to_a_never_write_folder_is_refused`,
  `a_link_out_of_the_folder_does_not_let_a_write_through`, `confined_connection_to_loopback_is_refused_when_off`,
  `confined_connection_to_loopback_works_when_on`, `confined_dns_lookup_fails_when_off`,
  `confined_unix_socket_is_refused_when_off`, `the_self_test_runs_the_real_profile_and_writes_in_its_folder`,
  `a_broken_profile_makes_the_self_test_fail`, `a_self_test_that_does_not_finish_counts_as_unavailable`,
  `the_process_group_still_ends_a_confined_child`.
- Added while building E3.2a, macOS only, real: `renaming_a_folder_above_a_never_write_path_is_refused`,
  `swapping_a_folder_above_a_never_write_path_is_refused`,
  `replacing_an_empty_folder_above_a_never_write_path_is_refused`,
  `a_folder_above_a_never_write_path_can_still_be_touched_and_copied_into`,
  `a_file_system_cannot_be_mounted_or_unmounted`,
  `a_hard_link_to_a_never_write_file_cannot_be_made`, `a_never_write_path_not_made_yet_cannot_be_made`,
  `a_never_write_link_is_closed_at_both_ends`, `a_never_write_link_to_a_path_not_made_yet_stays_closed`,
  `a_link_on_the_way_to_a_never_write_path_cannot_be_pointed_elsewhere`,
  `a_never_write_folder_named_through_the_data_volume_stays_closed`,
  `a_folder_with_a_quote_bracket_or_newline_still_confines`, `a_confined_program_is_started_by_its_absolute_path`,
  `every_spawn_entry_point_that_can_fail_confines`; in `crates/runtime/src/spawn.rs` (every system):
  `build_never_starts_a_confined_spec_that_skipped_the_rewrite`.
- E3.2b, macOS only, real (each safe whether its door is open or closed): `a_launch_agent_cannot_be_planted`,
  `an_apple_event_cannot_leave_a_confined_command`, `launch_services_cannot_be_reached_from_a_confined_command`,
  `the_login_items_list_cannot_be_changed_from_a_confined_command`, `the_keychain_and_the_clipboard_are_out_of_reach`,
  `launchctl_bootstrap_of_a_plist_in_the_project_is_refused`, `everyday_tools_still_work_confined` (zsh, git,
  Python with a process pool from a script file, Node with a child process, npm, cargo, clang; a
  missing tool prints why and is passed over). The lookup tests use the test binary itself, run
  confined in a probe mode that calls `bootstrap_look_up`; unconfined, the same probe finds each
  service first (calibration), and a name missing on the running macOS is printed and passed over.
- E3.4: `crates/policy/src/files.rs` `every_home_level_always_ask_place_is_protected`,
  `a_plain_file_in_the_home_folder_is_not_protected`; `crates/tools/src/terminal.rs`
  `a_confined_command_cannot_write_outside_the_project`, `a_confined_command_cannot_write_the_app_data_folder`,
  `a_confined_command_cannot_write_a_skill_root`, `protected_home_places_stay_closed_even_inside_an_approved_folder`,
  `full_access_writes_outside_but_never_the_app_folders`, `full_access_can_change_protected_places`,
  `unconfined_switch_runs_the_command_as_before`, `the_benchmark_rule_writes_only_its_run_folder_and_temp_folder`,
  `the_benchmark_terminal_never_gets_the_internet`, `a_refused_write_adds_the_confinement_words`,
  `the_confinement_words_name_the_switch_and_hold_no_ctrl`,
  `when_the_mac_cannot_confine_commands_are_refused_not_run_unconfined`, `systems_without_confinement_run_as_before`.
- E3.3, `src-tauri/src/evals`: `a_check_cannot_write_outside_its_folder`, `a_check_cannot_reach_the_network`,
  `the_verify_folder_is_out_of_reach_of_confined_commands`, `a_check_on_a_mac_that_cannot_confine_is_not_run`,
  `a_benchmark_run_gives_its_terminal_the_benchmark_rule_and_its_own_temp_folder`,
  `temporary_run_folders_are_swept_like_run_folders`, `leftovers_in_the_private_folder_are_removed`.
- E3.8a, `crates/policy`: `commands_that_need_the_internet_are_marked` (git clone, npm install, pip install,
  curl, cargo install), `npm_test_and_cargo_build_are_not_marked`, `a_line_that_cannot_be_broken_down_is_not_marked_for_the_internet`;
  engine `a_command_that_needs_the_internet_asks_once_only`, `a_grant_never_covers_the_internet`,
  `allow_all_asks_for_the_internet`, `full_access_never_asks_for_the_internet`,
  `an_internet_card_never_weakens_an_always_ask_command`, `a_stray_internet_allowed_risk_still_asks`.
- E3.8b: `crates/agent/tests/turn_loop.rs` `a_describer_cannot_hand_out_internet_allowed`,
  `allow_internet_once_hands_the_tool_internet_allowed`, `an_internet_answer_on_another_card_counts_as_allow_once`;
  `crates/tools/src/terminal.rs` `the_internet_argument_asks_and_never_grants`, `describe_never_allows_the_internet`,
  `an_allowed_command_gets_the_network_and_the_caches`, `an_always_ask_command_that_wants_the_internet_keeps_its_always_asks_line`,
  `the_benchmark_terminal_refuses_the_internet_argument`; `src-tauri/src/turns.rs`
  `internet_answer_on_a_card_without_internet_is_allow_once`,
  `the_audit_row_says_what_the_person_granted_not_what_the_model_asked` (the model sends `internet: true`:
  Allow once gives risk `needsinternet` and no note, Allow once with internet gives risk
  `internetallowed` and the note; `arguments` is the same in both; a card the install list raised
  without the argument, answered with internet, gives `internetallowed` and the note).
- E3.9, Vitest: `ApprovalCard.test.tsx` "an internet card offers Allow once, Allow once with internet
  and Deny", "an internet card sends allowInternetOnce", "other cards are unchanged"; `ipc.test.ts` case.
- E3.6: Vitest `PermissionsSettings.test.tsx` "the unconfined switch is off by default and says what
  it allows", "on a system without confinement the switch is replaced by one line";
  `AllowAllButton.test.tsx` "shows Unconfined in red while commands run unconfined", "keeps the mark
  at a narrow width"; `toolset.rs` `the_unconfined_switch_is_saved_and_rebuilds_the_terminal`;
  `ipc.test.ts` cases; `scripts/docs_test.py` `test_terminal_words_quote_the_settings_label`.
- E3.7: `scripts/docs_test.py` `test_security_terminal_section_names_each_system` (the Mac, Windows,
  Linux, and what Full access may change).
- Preview screens: as in 3.13.

### 3.17 What this Mac cannot check; owner steps

This Mac runs every macOS test for real. It cannot check Windows, Linux, the real internet, the
real app or benchmark scores with a real model. Owner steps, in order:

1. Mac, a chat with a project folder: ask the model to run `touch ~/Desktop/e3-test.txt` (refused,
   with the confinement words), then `touch ./e3-test.txt` (works).
2. A chat that also has `~/.ssh` approved, in Ask first: `touch ~/.ssh/e3-test` is refused with the
   words. If it is not, delete the file and tell the main session.
3. Same chat: `curl -I https://example.com` shows the internet card. Allow once: it fails offline
   with the words. Ask again, Allow once with internet: it works. Settings → Permissions → the
   audit log shows that row as allow once with the note "Internet allowed for this command".
4. Allow all, a small Node project: `npm install` asks for the internet once, then installs.
5. Full access: `touch ~/Desktop/e3-full.txt` works; a write into the app's data folder is refused.
6. Settings → Permissions: turn on Run terminal commands unconfined; "Unconfined" shows in red
   next to the mode in every chat, also in a 720x480 window; step 1 now works; turn it off again.
7. Benchmarks: run the set with one local model on 0.4.1 and on this build; compare the scores. A
   task that drops points to a folder its check needs.
8. Windows PC: a command in a chat and a benchmark still run as before.

### 3.18 Steps, chain and skip decision

| Id | Task | Tier, agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|
| E3.2a | The confinement layer and the Mac profile: writes, network, the self-test | T4 critical-builder | L | 7 | - |
| E3.2b | The system-service doors and the everyday tools as tests, with any narrow allowance a tool needs | T4 critical-builder | M | 4.5 | E3.2a (both edit `spawn_confine/macos.rs`) |
| E3.4 | Terminal commands confined on the Mac (no internet yet): the three rules, the protected places, the words, the switch read at start | T4 critical-builder | M | 4.5 | E3.2a |
| E3.3 | Benchmarks confined: the checks, the model's terminal in a run, the run's temporary folder, the verification folder out of reach | T4 critical-builder | M | 4.5 | E3.4 (the benchmark rule) |
| E3.8a | Internet for one command, the policy part: the fact, two risk values, the engine step | T4 critical-builder | M | 4.5 | - |
| E3.8b | Internet for one command, the answer: Allow once with internet through the runner to the terminal, and the audit | T4 critical-builder | M | 4.5 | E3.4 (both edit `terminal.rs` and `crates/tools/tests/allow_all.rs`), E3.8a; outside: A7.1, A3.1, E10.5 |
| E3.9 | The internet card: the third button and its words | T2 builder | M | 2.5 | - (names fixed in 3.7) |
| E3.6 | The unconfined switch, its two commands, the header mark | T2 builder | M | 2.5 | E3.4 (both edit `toolset.rs`); outside: B1.1, B4.3 |
| E3.7 | Docs | T1 small-task | S | 1 | E3.2b, E3.3, E3.6, E3.8b, E3.9; outside the item: E5.7 (`SECURITY.md`), E9.7 (`docs/MILESTONES.md`) |
| E3.5 | Windows AppContainer (not built) | T4 critical-builder | L | 7 | E3.2a, E3.6, E3.7, E3.8b; outside the item: E5.7 (`SECURITY.md`) |

- Chains: E3.2a → E3.4 → E3.8b → E3.7 = 17 h; E3.2a → E3.4 → E3.3 → E3.7 = 17 h;
  E3.2a → E3.4 → E3.6 → E3.7 = 15 h; E3.2a → E3.2b → E3.7 = 12.5 h; E3.8a → E3.8b → E3.7 = 10 h;
  E3.9 → E3.7 = 3.5 h.
- Item time: 17 x 1.2 = **20.4 h**: under 24 h, not skipped. Margin 3.6 h (section 1).
- Why this split:
  - E3.2 in the first round held the layer, the profile and every real test (about twenty-five).
    With the self-test now running the real profile and the door tests rebuilt so they are safe on
    the build Mac, it was over a T4 L, so the door and tool-table tests became E3.2b. E3.2b edits
    only `macos.rs` (tests and, if a tool needs one, an allowance), so it runs beside E3.4, which
    needs only E3.2a's API.
  - E3.8 held the policy fact and engine step, the agent's answer, the runner, the terminal, the
    app's answer handling and the audit, at the top of a T4 L. The policy part touches only
    `crates/policy` and is reviewable alone, so it is E3.8a and can be built while E3.2a is; E3.8b
    is the rest. Their sum (9 h) is more than the single L it replaces (7 h).
  - The benchmark wiring (`bench.rs`, the run's temporary folder in `workspace.rs`) moved from E3.4
    to E3.3, which already edits those files, so E3.4 stays an M after gaining the protected places
    of 3.6. E3.3 now holds every benchmark change and depends on E3.4 only for the benchmark rule.
  - E3.9 depends on nothing because the reason and decision names are fixed in 3.7; it is inert
    until E3.8b sends that reason.
  - E3.7 comes after E5.7 and E9.7 (they share `SECURITY.md` and `docs/MILESTONES.md`). The other
    order would hold E5 and E9 back behind E3's longest chain; this one costs E3 nothing, since
    E5.7 and E9.7 finish (13 h and 10 h) before E3.7 can start (16 h).
- E3.5 is not part of this item's time and is not built now: it waits on the owner's answer and
  the PC. If the owner says yes, it comes after E3.7, and the chain becomes E3.2a → E3.4 → E3.8b →
  E3.7 → E3.5 = 24 h, 28.8 h with the factor, over the 24-hour rule. Its JSON entry therefore
  carries `skip_over_24h: true` on its own (the other E3 tasks keep false, since E3 without it is
  20.4 h), so a yes needs the owner's word on the time too, not only a flipped build flag.

### 3.19 E3.5: Windows, in brief (not built)

- One AppContainer profile for the app (`CreateAppContainerProfile`), no capabilities, so no
  network; a process starts inside it through `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`, inside
  the existing Job Object. Loopback is closed to AppContainers by default, which matches
  `E3-loopback`.
- A folder becomes writable only through an access entry for the container's SID
  (`SetNamedSecurityInfoW`), added after a question for that folder (`E3-decision-3`), listed in
  Settings → Permissions with Remove access. The temporary folder is the container's own.
- Internet for one command: that process gets the `internetClient` capability. The never-write
  rule holds because the app's folders never get an entry; the protected places of the home folder
  get no entry either.
- `crates/runtime/Cargo.toml` (`:39-43`) gains `Win32_Security`, `Win32_Security_Isolation`,
  `Win32_Security_Authorization`. A low-integrity token alone was rejected: it blocks writes but
  not the network.
- To measure on the PC: PowerShell 5.1 inside a container (module loading, profiles), git, npm,
  Python, and what breaks.
- Words (for when it is built): a folder question ("Let confined commands change files in
  <folder>?") with one paragraph saying Windows needs an entry in the folder's security settings
  and that nothing else in the folder changes, Allow, and Remove access.
- Benchmarks on Windows use the same container.

## 4. E5. Previews without a way out

### 4.1 What the user gets

On Windows, Linux and macOS 14 or later, a script in an artifact preview (after Run scripts) can no
longer reach any other computer: no request, no name lookup from a connection hint, no WebRTC. The
Run scripts note says so on those systems and keeps today's warning where it is not true (macOS 13,
or a run where the app could not open its local port).

### 4.2 Today

- The app strips connection hints from a preview's HTML (`CONNECTION_HINTS`,
  `src-tauri/src/artifacts/protocol.rs:426`, `without_connection_hints` `:441`), with a TODO at
  `:437` saying it needs the web view to have no network route. A script can add hints back, or use
  WebRTC. The preview's own rules are strict otherwise (`content_security_policy` `:237-253`:
  `connect-src 'none'`, `frame-src 'none'`, `form-action 'none'`).
- `CHANGELOG.md:511` (`:519` at `3df1512`) lists the leak as a Known limit (the kit cites `:500`);
  `ARCHITECTURE.md:1412` (`:1414` at `3df1512`) states it.
- The artifact scheme is registered at `src-tauri/src/lib.rs:138`; the frame is allowed by the main
  CSP (`src-tauri/tauri.conf.json:59`).
- Windows: every window gets `WEBVIEW2_ARGS` (`lib.rs:93`), applied in the loop over all windows in
  `create_windows` (`:822-873`, call at `:852`). wry adds a proxy argument only when the app passes
  no arguments of its own (wry 0.57.2 `src/webview2/mod.rs:309-342`), so Tauri's `proxy_url` would
  be ignored there.
- macOS: Tauri's `proxy_url` needs wry's `mac-proxy` feature, which links
  `nw_proxy_config_create_http_connect` directly (wry 0.57.2 `src/wkwebview/proxy.rs:17-24`), a
  macOS 14 symbol; the app's minimum is 13.3 (`tauri.conf.json:102`). wry uses the default
  `WKWebsiteDataStore` unless a window is private or has its own store (`src/wkwebview/mod.rs:270-290`),
  and this app sets neither (`lib.rs:835-853`). The computer crate already checks the macOS version
  at run time with `objc2::available!(macos = 14.0)` (`crates/computer/src/platform/macos.rs:895`).
- The Run scripts words are inline in `HeldNotice` (`src/components/workbench/ArtifactsTab.tsx:145-159`).
- The e2e artifacts probe is at `e2e/scripted_agent.py:1889`.

### 4.3 How it works

**E5.1, the refusing proxy.** `src-tauri/src/webview_net.rs` (new):

- Binds `127.0.0.1:0` in the setup hook before `create_windows` (`lib.rs:714`), keeps the listener
  for the app's life (owning the port means no other program can take it and get the traffic), and
  stores the port and a counter in managed state.
- For each connection: read at most 8 KiB of the first request line within 5 seconds, answer
  `HTTP/1.1 403 Forbidden` with `Connection: close`, close. Never connect anywhere. At most 64
  connections at once; more are closed at once.
- Logs `webview network attempt refused: <host>` at info level, the host only (no path, no query),
  cut at 253 characters, at most 20 lines a minute, then a count. The host can carry data a script
  put in it; it stays in the app's local log.
- If binding fails: log it, start without the proxy, and the status stays "open" for that run.
- `route_set()`: each system's task marks that the web views really use the proxy; the status is
  "sealed" only when the proxy runs and the route is set.

**E5.2, Windows.** `WEBVIEW2_ARGS` becomes `fn webview2_args(port: Option<u16>) -> String`: today's
three switches, plus `--proxy-server=http://127.0.0.1:<port>` and
`--force-webrtc-ip-handling-policy=disable_non_proxied_udp` when there is a port. Every window gets
the same string (they share one WebView2 environment; different strings stop the second window).
Chromium sends loopback and `*.localhost` around a proxy, and the app's own pages are served by an
in-process handler, so they keep working; the owner's check confirms it. `--host-resolver-rules`
is left out: it can only be added after a Windows check passes with it, and none can run from here.

**E5.3, Linux** (development and tests): `proxy_url` on every window in `create_windows` under
`#[cfg(target_os = "linux")]`, through a small helper `proxy_url_for(port)` that is tested on every
system.

**E5.4, macOS 14 and later.** `src-tauri/src/webview_net/macos.rs` (new), called in the setup hook
before `create_windows`, on the main thread:

- If `WKWebsiteDataStore` responds to `setProxyConfigurations:` and `objc2::available!(macos = 14.0)`
  says yes, look up `nw_proxy_config_create_http_connect` and `nw_endpoint_create_host` with
  `dlsym(RTLD_DEFAULT, ...)` (Network.framework is already loaded through WebKit; nothing is
  opened, so `check-spawn.sh`'s ban on `dlopen` holds, and the T4 reviewer confirms the spirit),
  build a configuration for `127.0.0.1:<port>`, and set it on the default data store, which every
  window uses. If any step is missing, nothing is set and the status stays "open".
- WebRTC: an HTTP proxy does not carry UDP. If the live `WKPreferences` of the main web view
  responds to the private `_setPeerConnectionEnabled:`, call it with NO (`E5-webrtc`); the route is
  marked set only when both the proxy and this step succeeded. The owner's hand check confirms that
  a peer connection to a local UDP port sends nothing.
- macOS 13: nothing changes; the Known limit stays (`E5-macOS13`).

**E5.5, the words.** A new command `preview_network_status() -> { sealed: bool }` (main window
only). `HeldNotice` uses `RUN_SCRIPTS.sealed` or `RUN_SCRIPTS.open`, moved into `words.ts`; the last
sentence ("run the scripts if you trust what the model read") stays in both.

**E5.6, the probe.** `@probe("artifact_network")` next to `@probe("artifacts")`: an artifact with a
`preconnect` hint, a `dns-prefetch` hint, a script that adds a third hint, an image from a web
address and a peer connection to a STUN server, all on names under `.invalid`; scripts allowed;
after two seconds it reads the app log for the proxy's refusals and E6.5's DNS recorder for any
lookup of those names (none allowed). Linux only. The builder writes it and checks that the file
compiles (`python3 -I -m py_compile e2e/scripted_agent.py`); nobody can run it on this Mac, and CI
does not run e2e, so the PR says "not run: needs Linux". The owner runs it on WSL on the PC, or
E7.3-ci (the languages and CI area's draft workflow step, waiting on OD-45) runs it once the owner
says yes.

**E5.7, docs.** CHANGELOG (0.5.0 Fixed, Known limits per system), ARCHITECTURE 13.2 (a "no network
route" line), 13.6 (the web views' route goes to a local proxy that refuses everything; keep the
table form E6.1's test reads, see section 6) and the limit per system (`:1414` at `3df1512`),
SECURITY.md "The webview" (`:616-627`).

### 4.4 Words

`src/lib/words.ts`, block `// 0.5.0 (E5.5): the Run scripts note`, written for this plan:

```ts
export const RUN_SCRIPTS = {
  /** The proxy runs and this system's web views use it. */
  sealed:
    "The model wrote this page after reading files, web pages or tool results in this chat, so its scripts are off. Scripts in a preview stay inside the app: the window has no way to reach the internet, so they cannot send anything out. Run the scripts if you trust what the model read.",
  /** macOS 13, or a run where the app could not open its local port. */
  open:
    "The model wrote this page after reading files, web pages or tool results in this chat, so its scripts are off. A script in a preview cannot load anything or read your files, but it can connect to a server, and the server's name can carry a little data out. Run the scripts if you trust what the model read.",
} as const;
```

The open text is today's text, moved. At 720x480 the note wraps in the narrow panel; nothing else
changes on screen.

### 4.5 Threats and failures

| Threat or failure | Answer |
|---|---|
| A preview script sends data out through fetch, an image, a socket or a hint | Every web request goes to the refusing proxy: `the_proxy_refuses_and_counts_a_connect`, `the_proxy_refuses_a_plain_get`; on Linux the probe `artifact_network` (run by the owner or E7.3-ci) |
| A name lookup leaks before the proxy | With a fixed proxy the engines hand the name to the proxy; the probe checks with E6.5's recorder (Linux); Windows and Mac by hand |
| WebRTC sends UDP around the proxy | Windows: the WebRTC switch; Linux: WebKitGTK ships with WebRTC off (the probe confirms); Mac: E5.4's guarded switch, or the open words |
| Another program takes a dead port and receives the traffic | The app owns the port for its life: `the_proxy_listens_on_loopback_only` |
| A local program abuses the proxy | It gets 403; reads are capped and timed; connections are capped: `a_slow_or_huge_request_is_cut_off`, `many_connections_at_once_are_capped` |
| The proxy itself connects out | `the_proxy_never_opens_an_outbound_connection` (a test listener sees nothing) |
| The port cannot be opened | The app starts without it and says "open": `a_proxy_that_cannot_bind_does_not_stop_the_app` |
| A blank window on Windows (0.2.1) | Same arguments for every window: `every_window_gets_the_same_arguments`; the owner's Windows check is a release gate |
| The app no longer starts on macOS 13 | No macOS 14 symbol is linked: `without_the_proxy_api_the_app_starts_and_reports_open`; a macOS 13 Mac, if one can be borrowed |
| The log grows without end, or keeps a path or query | Host only, rate-limited: `the_log_line_names_the_host_only_and_is_rate_limited` |
| An attacker on the same network | The listener is on 127.0.0.1 only (`the_proxy_listens_on_loopback_only`) |
| Crash halfway, an older app | Nothing is stored |

### 4.6 Tests

- `src-tauri/src/webview_net.rs`: `the_proxy_refuses_and_counts_a_connect`, `the_proxy_refuses_a_plain_get`,
  `the_proxy_never_opens_an_outbound_connection`, `a_proxy_that_cannot_bind_does_not_stop_the_app`,
  `the_proxy_listens_on_loopback_only`, `a_slow_or_huge_request_is_cut_off`,
  `many_connections_at_once_are_capped`, `the_log_line_names_the_host_only_and_is_rate_limited`,
  `the_status_is_open_until_a_route_is_set`.
- `src-tauri/src/lib.rs`: `webview2_arguments_carry_the_proxy_and_the_webrtc_rule`,
  `webview2_arguments_keep_the_crash_and_smartscreen_switches`, `without_a_proxy_the_arguments_are_todays`,
  `every_window_gets_the_same_arguments`, `linux_windows_get_the_proxy_url`.
- `src-tauri/src/webview_net/macos.rs` (macOS): `the_version_check_picks_the_proxy_path_on_14_and_later`,
  `the_network_symbols_are_found_on_this_mac`, `the_proxy_endpoint_is_loopback_and_our_port`,
  `without_the_proxy_api_the_app_starts_and_reports_open`.
- Vitest `src/components/workbench/ArtifactsTab.test.tsx` (B21.2 creates it): "the Run scripts note
  says the preview cannot reach the internet when the app says so"; "the note keeps the warning
  when the route is open". `ipc.test.ts` case for the new command.
- e2e: `PROBES=artifact_network xvfb-run -a python3 -I e2e/scripted_agent.py` (Linux only; written and
  compiled here, run by the owner or E7.3-ci).

### 4.7 What this Mac cannot check; owner steps

This Mac runs the proxy tests, the argument tests and the macOS symbol tests. It cannot run
WebView2, WebKitGTK, the e2e probe or the real app. Owner steps:

1. Windows PC, before the release (a gate for E5.2): `npm run tauri dev` and a release build. The
   window is full, a chat works, an artifact preview draws, Settings opens. Make an artifact with
   the probe page of 4.3, allow scripts, then in PowerShell
   `Get-NetTCPConnection -OwningProcess (Get-Process msedgewebview2).Id`: only 127.0.0.1. If the
   window is blank or a preview does not draw, E5.2's commit is reverted on its own and the Windows
   Known limit stays.
2. Mac (macOS 26): the same page; `lsof -i -n -P | grep -i -E 'webkit|harness'` shows nothing but
   127.0.0.1; with `nc -u -l 3478` running and a peer connection to `stun:127.0.0.1:3478` in the
   page, nothing arrives. If something arrives, tell the main session: macOS goes back to the open
   words.
3. A Mac on macOS 13, if one can be borrowed: the app starts, and the note shows the open words.
4. Linux, E5.6's probe: the owner runs it on WSL on the PC
   (`PROBES=artifact_network xvfb-run -a python3 -I e2e/scripted_agent.py`, with E6.5's recorder as
   `e2e/README.md` says), or E7.3-ci runs it in CI once the owner says yes to OD-45. Until one of
   them has, neither the PR nor CHANGELOG says it ran.

### 4.8 Steps, chain and skip decision

| Id | Task | Tier, agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|
| E5.1 | The refusing proxy, started before the windows | T4 critical-builder | M | 4.5 | - |
| E5.2 | Windows: every window's WebView2 through the proxy | T4 critical-builder | M | 4.5 | E5.1 |
| E5.3 | Linux: every window's proxy URL | T3 heavy-builder | M (the kit says S; the anchors have no T3 S figure, so it is planned and counted as a T3 M) | 3 | E5.1 |
| E5.4 | macOS 14 and later: the data store through the proxy; WebRTC off | T4 critical-builder | M | 4.5 | E5.1; outside: C2.1 (`src-tauri/Cargo.toml`, `Cargo.lock`) |
| E5.5 | The Run scripts words and the status command | T3 heavy-builder | M | 3 | E5.4 (both edit `webview_net.rs`); outside: B21.2 |
| E5.6 | The e2e probe | T3 heavy-builder | M | 3 | E5.1, E5.3; outside: E6.5 (network-safety area, named by the kit's Shared work table), A3.1 and B2.1 (`e2e/scripted_agent.py`), E7.4 (`e2e/README.md`) |
| E5.7 | Docs | T1 small-task | S | 1 | E5.2, E5.3, E5.5; outside: E6.6 (ARCHITECTURE 13.6), A1.3, A2.1, A8.2, A10, C2.3 (`SECURITY.md`) |

- Chains: E5.1 → E5.4 → E5.5 → E5.7 = 13 h (the longest); E5.1 → E5.3 → E5.6 = 10.5 h;
  E5.1 → E5.2 → E5.7 = 10 h.
- Item time: 13 x 1.2 = **15.6 h**: not skipped.

### 4.9 Owner decisions

| Decision | Options | Safe default built |
|---|---|---|
| `E5-macOS13` (kit E5 table; 00-OVERVIEW section (e)) | (a) keep macOS 13.3 as the minimum: the fix on 14 and later through a run-time check, a Known limit on 13; (b) raise the minimum to 14 | (a). Owner question 8 |
| `E5-webrtc` (new) | (a) turn WebRTC off through WebKit's private peer-connection setting where a run-time check finds it; (b) no private setting: macOS keeps the open words | (a): if the check fails nothing breaks and the open words stay. Owner question 9 |
| The Windows window check (not a decision; a release gate) | (a) the release waits for the owner's check of E5.2; (b) E5.2 is left out and the Windows Known limit stays | (a), with E5.2 as its own commit so it can be reverted alone. Owner question 7 |

## 5. E9. Clicks that land on a Retina screen, and a click test

### 5.1 What the user gets

On a Mac, computer use clicks at the exact point it worked out, half points included. Settings →
Computer use gains Test the clicks: five app-made pictures with a red ring go to the chosen model,
the app scores where it would have clicked under each grid, and offers to use a better grid. The
mouse never moves. Screens on a Mac carry their real names. The catalog can name a model's grid.

### 5.2 Today

- The grid is guessed from the model's name: `Convention` (`crates/computer/src/profile.rs:36-51`;
  serialised in camelCase, so the last one is `box1000Yx`), `FAMILIES` (`:304`), `UNKNOWN_CONVENTION`
  (`:391`, the 0-1000 grid), `auto_profile` (`:475-495`).
- The person can already choose a grid per model in Settings → Computer use: setting key
  `computerProfile:<model ref>` (`src-tauri/src/computer_cmd.rs:33-35`), `StoredProfile` (`:38-50`),
  `choose` (`:66-82`: the user's choice, else the name rule), `set_computer_profile` (`:419-440`),
  the radio list (`src/components/ComputerSettings.tsx:11-16`, saved by `choose` at `:67-75`).
- Mac clicks go through enigo at whole points: `enigo_event` (`crates/computer/src/platform/macos.rs:524`,
  the move at `:533-541`, TODO at `:537`) uses `GlobalPoint::device()`, which rounds down
  (`crates/computer/src/geometry.rs:25-40`). The kit calls the type `Point`; it is `GlobalPoint`.
  The crate already has `objc2-core-graphics` with `CGEvent` and `CGEventSource`
  (`crates/computer/Cargo.toml:56`); its `objc2-app-kit` features do not include `NSScreen` (`:57`).
- Screen names are a TODO (`macos.rs:873`): "Built-in display" or "Display N". `run_on_main` exists
  (`macos.rs:76`, `:353`).
- Screenshots leave out the app's own windows, the overlay included (`src-tauri/src/overlay.rs:1-6`;
  `macos.rs:894` passes the app's process ids as excluded). A ring drawn in the overlay window, as
  the kit proposes, would never appear in the screenshot the model gets.
- The catalog entry has no grid field (`crates/models/src/catalog.rs:172-237`, `:180-245` at
  `3df1512` after F3.3), and no `deny_unknown_fields`, so older apps ignore a new field (`:200` and
  `:760`, `:208` and `:876` at `3df1512`). The bundled catalog is sequence 5 (`catalog/models.json:3`).
- Model refs name the place: `local:<path>` or `remote:<id>:<model>` (`src-tauri/src/chat.rs:861`).
  A model can be reached for one request through `evals::commands::model_for`
  (`src-tauri/src/evals/commands.rs:99`, private to that module), which the benchmarks use for
  local and remote models. The computer server's monitor list is private too
  (`crates/computer/src/server.rs:438`).
- Geometry helpers: `MonitorInfo::pixel_size` (`geometry.rs:105`), `model_to_fraction` (`:219`),
  `fraction_to_global` (`:278`); picture helpers in `crates/computer/src/image_ops.rs` (`resize`
  `:8`, `encode_png` `:93`).

### 5.3 How it works

**E9.1, fractional points.** `GlobalPoint::points(self) -> (f64, f64)` next to `device()`. On the
Mac, mouse moves, presses and releases are built as `CGEvent` mouse events at the exact point and
posted to the HID event tap; keys and scrolling stay on enigo. What enigo did must carry over:
a move with a button held is a drag event of that button; a press soon after a press at the same
place counts as a double click (the click-state field), within the system's double-click
interval; a press or release uses the last point moved to. Building the event is a separate
function that the tests call without posting anything. Windows keeps whole pixels.

**E9.4, screen names.** `NSScreen.localizedName` (macOS 10.15 and later), matched by the screen's
`NSScreenNumber`, read on the main thread through `run_on_main` with the existing timeout. Control
characters are removed and the name is cut at 64 characters (a screen's name reaches the model).
On failure or timeout the old names stay. `objc2-app-kit` gains the `NSScreen` feature (an existing
dependency; `cargo deny check` anyway).

**E9.2, the catalog's grid.** `Entry.click_convention: Option<ClickConvention>` in
`crates/models/src/catalog.rs`, read leniently: missing, null or an unknown word all mean "none"
and never fail the catalog. The words are the app's own: `pixels`, `grid1000`, `box1000`,
`box1000Yx` (the kit writes `box1000yx`; the app's JSON spelling wins, and the reader also accepts
the lower-case form). The order becomes: the person's choice (Settings, or Use this grid from the
test), then the catalog, then the name rule, then the guess. The catalog step happens in `choose`
(`computer_cmd.rs:66-82`): for a local model, the catalog entry that is exactly the installed file
(the same match the models page uses, `entry_for_installed` at `src-tauri/src/hub/compare.rs:293`);
a remote model has no entry. The computer crate gets `auto_profile_with(model, catalog: Option<Convention>)`;
Settings' "Automatic" line then shows the catalog's grid without a guess mark. No values are
written into `catalog/models.json` here (E9.6 does that with the owner's measurements).

**E9.3, the click test.** A new command `test_clicks(model_ref, round, confirmed_remote)` runs one
round:

1. Refuse if computer use is not available on this system, or the model cannot see pictures
   (`NO_VISION`, `computer_cmd.rs:98`), or the model is on another service (`remote:`) and
   `confirmed_remote` is false. The last one keeps "nothing leaves without the person's word" true
   in Rust, not only in the Settings card; the card sends `true` only after the person says Send.
2. Make the picture in memory (`crates/computer/src/click_test.rs`, new): the size of the primary
   screen in pixels (through a new public `primary_monitor()` on the computer server), a plain
   light background with a few grey shapes, and a red ring 24 points across (scaled by the
   screen's pixels per point) at a random place at least two rings from the edges. Nothing is
   captured from the screen and nothing is drawn on it: this answers both the overlay problem in
   5.2 and `E9-decision-2`.
3. Resize it with the model's resize rule, exactly as a screenshot would be, and encode it as PNG.
4. Send one request through the model's client (`model_for`): the picture, the words "Click the
   centre of the red ring.", and the computer tool's definition offered, with no instruction about
   grids, so the model answers in its own. Nothing is registered to run the tool: the reply's first
   tool call is read as data only.
5. Read its numbers with the same parsing the computer server uses; for each convention, map them
   with `model_to_fraction` and `fraction_to_global` and check the point is inside the ring (box
   conventions need four numbers).
6. Return `{ answered, hits: { pixels, grid1000, box1000, box1000Yx } }`. No input is ever sent:
   the code holds no injector, and a test with the fake platform checks that nothing was sent.

**E9.5, the Settings card.** In `ComputerSettings.tsx`: Test the clicks; for a model on another
service, one question before the first round naming that service and saying the pictures show only
a ring on a plain background; five rounds in a row with "Round n of 5"; the result per grid; when a
grid beat the one in use, Use this grid for <model>, which calls the existing
`set_computer_profile`. A cancel button stops between rounds. The result is not stored.

**E9.6, measured values.** After the owner's runs, the grid per model goes into
`catalog/models.json` (only for models measured), with the owner's catalog round (F3.4, sequence 6;
the hosted copy is signed by the owner, so the values must be in before that signature).

**E9.7, docs.** CHANGELOG (Fixed: exact clicks on a Retina Mac; Added: Test the clicks; Known
limits: measured only with the owner's models and screens), ARCHITECTURE 9.3 (the order of grids,
fractional points on the Mac), the known issue at `docs/MILESTONES.md:268-272`, README's
computer-use lines.

### 5.4 Words

`src/lib/words.ts`, block `// 0.5.0 (E9.5): Settings → Computer use → Test the clicks`, written for
this plan:

```ts
export const CLICK_TEST = {
  button: "Test the clicks",
  help: "Shows the model five pictures with a red ring and asks it to click the centre. Only the pictures go to the model: the mouse does not move and nothing is clicked.",
  askRemote: (service: string) =>
    `The five test pictures will be sent to ${service}. They show a red ring on a plain background, nothing from your screen.`,
  send: "Send",
  cancel: "Cancel",
  round: (n: number) => `Round ${n} of 5`,
  noAnswer: "The model did not answer with a click.",
  result: (hits: number, grid: string) => `${hits} of 5 rings hit using ${grid}.`,
  better: (grid: string) => `With ${grid} it would hit more.`,
  use: (model: string) => `Use this grid for ${model}`,
} as const;
```

The result names each grid with the label the radio list already shows (`CONVENTIONS`,
`src/components/ComputerSettings.tsx:11-16`), so the test and the choice use the same words. At
720x480 the Settings dialog scrolls; the result lines wrap; the button stays with its card.

### 5.5 Threats and failures

| Threat or failure | Answer |
|---|---|
| The test moves the mouse or clicks | No injector in the code path: `click_test_never_sends_input` |
| Screen contents leave the computer | No capture at all; the picture is made by the app: `the_test_picture_is_made_not_captured` |
| Pictures go to another service without warning | One question first (`E9-decision-2`), and the command refuses a `remote:` model without the answer: Vitest "asks before sending the pictures to another service", "sends confirmedRemote only after Send"; Rust `a_remote_model_is_refused_without_the_persons_word` |
| A hostile or broken answer (huge, negative, missing, not numbers) | The server's parsing and limits; a bad answer is "no click": `click_test_scores_each_convention`, `a_bad_answer_hits_nothing` |
| Drag or double click breaks when enigo leaves the pointer path | Tests on the built events: `a_move_with_the_left_button_held_is_a_drag`, `a_second_click_soon_after_counts_as_a_double_click`; hand check |
| A main-thread hang while reading screen names | `run_on_main` with its timeout; the old names on failure: `screen_name_falls_back_when_none` |
| A screen name carries text meant for the model | Cleaned and capped: `a_screen_name_is_cleaned_and_capped` |
| A refreshed catalog has a bad grid word | Read as none, the catalog still loads: `an_unknown_click_convention_is_ignored_not_an_error` |
| An older app reads the new catalog field | It ignores unknown fields (`catalog.rs:208`, `:876` at `3df1512`) |
| An attacker on the same network | Nothing listens; the only request goes to the chosen model |

### 5.6 Tests

- `crates/computer/src/geometry.rs`: `points_keep_the_fraction`.
- `crates/computer/src/platform/macos.rs` (macOS): `a_half_point_click_is_not_rounded`,
  `a_move_with_the_left_button_held_is_a_drag`, `a_second_click_soon_after_counts_as_a_double_click`,
  `screen_name_falls_back_when_none`, `a_screen_name_is_cleaned_and_capped`.
- `crates/models/src/catalog.rs`: `click_convention_reads_and_may_be_missing_or_null`,
  `an_unknown_click_convention_is_ignored_not_an_error`, `the_lower_case_spelling_is_accepted`.
- `crates/computer/src/profile.rs`: `the_catalog_convention_wins_over_the_name`; `computer_cmd`:
  `a_users_choice_wins_over_the_catalog`, `a_remote_model_uses_the_name_rules`.
- `crates/computer/src/click_test.rs`: `the_test_picture_is_made_not_captured`,
  `the_ring_stays_away_from_the_edges`, `click_test_scores_each_convention`, `a_bad_answer_hits_nothing`;
  `src-tauri`: `click_test_never_sends_input`, `a_model_without_vision_is_refused`,
  `a_remote_model_is_refused_without_the_persons_word`.
- Vitest `src/components/ComputerSettings.test.tsx`: "Test the clicks reports hits and offers a
  better grid", "asks before sending the pictures to another service", "sends confirmedRemote only
  after Send", "a local model starts at once"; `ipc.test.ts` case.
- Preview screens: the card before, during and after a test, three sizes, light and dark (fake data
  from E10.2).

### 5.7 What this Mac cannot check; owner steps

This Mac runs every test above, the macOS ones included. It cannot post real clicks in a test, run
real models from the owner's folder, or reach the PC. Owner steps:

1. MacBook (Retina): ask a model to click the close button of a TextEdit window ten times, before
   and after E9.1, and count the hits. Drag a file in Finder and double-click a folder through
   computer use: both still work.
2. MacBook: Test the clicks with each picture-reading model you have; write down the hits and the
   grid. With a model on another service, the question comes first.
3. Windows PC: the test at the monitor's usual scaling and once at 150%.
4. With an external screen on the Mac: computer use names it by its real name.
5. Send the grids to the main session for E9.6.

### 5.8 Steps, chain and skip decision

| Id | Task | Tier, agent | Effort | Hours | Depends on |
|---|---|---|---|---|---|
| E9.1 | Mac clicks at the exact point, with drags and double clicks kept | T3 heavy-builder | M (the kit says S; no T3 S figure, so it is planned and counted as a T3 M; keeping enigo's drag and double-click behaviour is more than an S) | 3 | - |
| E9.4 | Real screen names on the Mac | T2 builder | S | 1.5 | E9.1 (both edit `macos.rs`); outside the item: E5.4 (both may change `Cargo.lock`) |
| E9.2 | The catalog's grid and the new order | T2 builder | S | 1.5 | outside: F3.3 (`catalog.rs`; in `claude/0.5.0` at `3df1512`) |
| E9.3 | The click test command | T3 heavy-builder | L | 5 | E9.2 (both edit `computer_cmd.rs`) |
| E9.5 | The Settings card | T2 builder | M | 2.5 | E9.3; outside: B20.3, E10.2 |
| E9.7 | Docs | T1 small-task | S | 1 | E9.1, E9.4, E9.5; outside: B1.1, B1.2, C2.3, E8.3, E10.5 (`docs/MILESTONES.md`) |
| E9.6 | Measured grids into the catalog (waits on the owner) | T1 small-task | S | 1 | E9.2, E9.5; outside: F3.4 |

- Chains: E9.2 → E9.3 → E9.5 → E9.7 = 10 h (the longest); E9.1 → E9.4 → E9.7 = 5.5 h.
- Item time: 10 x 1.2 = **12 h**: not skipped.

### 5.9 Owner decisions

| Decision | Options | Safe default built |
|---|---|---|
| `E9-decision-2` (kit E9 table; 00-OVERVIEW section (e)) | (a) the kit's way: a ring drawn on the screen and a screenshot sent, with the same question computer use asks for another service; (b) pictures the app makes, never the screen, with one question before they go to another service | (b): it also works where (a) cannot, because screenshots leave out the app's own windows (5.2). Owner question 10 |
| `E9-decision-1` (kit E9 table) | The owner's screens for the hand checks | The MacBook and the PC's monitor, as hand checks; E9.6 waits for the results. Owner question 11 |

## 6. Links to other areas

- E5.6 needs E6.5's DNS recorder (`e2e/dns_recorder.py`), planned in
  [network-safety.md, 2.7](network-safety.md#27-dns-in-the-offline-test-e65); the kit's Shared work
  table names it. E7.3-ci (languages and CI area, waiting on OD-45) reuses E5.1's refusing proxy.
  Neither E5.6 nor E6.5's namespace run can run on this Mac; the owner (WSL) or E7.3-ci runs them.
- E5.7 edits ARCHITECTURE 13.6 after E6.6 ([design.md, E6.6](../design.md#e66-architecturemd-136-claims-one-network-module))
  and E6.1 (network-safety area, whose test reads 13.6's table in both directions): add the web
  views' route as a row in the same form.
- E5.5 adds a case to `ArtifactsTab.test.tsx`, which B21.2 creates ([design.md, B21](../design.md#b21-the-show-chats-tooltip-and-the-panels-open-artifact)).
- E3.6 puts the Unconfined mark in the header after B1.1 and B4.3 change it
  ([design.md, B1](../design.md#b1-in-a-small-window-the-header-takes-a-quarter-of-the-screen),
  [B4](../design.md#b4-message-box-three-look-alike-round-buttons-talk-has-no-word)).
- E3.8a, E3.8b and A2.2 (waiting on OD-3) both add command facts in `crates/policy` and touch
  `terminal.rs` and `turns.rs`; if OD-3 brings A2.2 into this release, the second one rebases and
  A2.2's install list reads E3.8a's.
- E9.2 edits `catalog.rs` after F3.3 (merged); E9.6 goes with F3.4's catalog round (sequence 6,
  signed by the owner).
- E9.5 uses E10.2's fake Computer use data in the preview harness
  ([design.md, E10](../design.md#e101-e102-e105-small-code-items)); E9.5 edits `ComputerSettings.tsx`
  after B20.3.
- The languages and CI area's C22.3, C22.2b2, C22.2b10 and C22.2b13 depend on E3.6, E3.9, E5.5
  and E9.5; those ids are unchanged in this revision (only E3.2 and E3.8 were split, and nothing
  outside this plan depended on them). Their orders (1020 to 1160) are lower than these tasks'
  (1405 to 1417), so they must be scheduled by `depends_on`, not by order.
- Hand checks for E5.2 (Windows) and E9 (real clicks) belong in E7.4's `e2e/HAND-CHECKS.md`
  ([design.md, E7.4](../design.md#e74-the-checklist-kept-by-hand)).

**Files other tasks also edit.** Orders are numbered per area (other areas use 1000 to 1635) and
interleave with these, so an order says nothing about which lane goes first. Base 0.5.0 tasks
(`tasks-all.json`) that edit the same non-shared files are in each task's `depends_on`. Other
areas' tasks cannot be put there (the kit does not name them), so they are listed here, taken from
every area's JSON: the main session must not run two of these lanes on the same file at once, and
decides who folds. "(waits)" marks a task that is not built now.

- `crates/agent/src/turn/mod.rs` (E3.8b): A7.1 (base, in `depends_on`), C17.1a (automation).
- `crates/agent/src/turn/runner.rs` (E3.8b): A7.1, E10.5 (base, in `depends_on`), CN1.8c (connect-p1, waits).
- `crates/agent/tests/turn_loop.rs` (E3.8b): A7.1 (base), C1.6 (ask-my-folder), C14.3a (automation).
- `src-tauri/src/turns.rs` (E3.8b): A3.1, A7.1 (base, in `depends_on`), A2.2 (base, waits),
  C17.1a, C18.1a, C18.3, C10.2, C14.3a and C14.3b (automation), D3.1, D3.4 (engine; D3.4 waits), E4.2
  (network-safety), CN1.8c (connect-p1, waits).
- `src-tauri/src/approvals.rs` (E3.8b): C14.3a and C14.3b (automation).
- `crates/policy/src/engine.rs` (E3.8a): C1.6 (ask-my-folder), C14.3a (automation), C6.2
  (make-and-voice), A2.2 (base, waits); `crates/policy/src/allow_all/tests.rs` (E3.8a): C14.3a,
  A2.2 (waits); `allow_all.rs` and `command.rs` (E3.8a): A2.2 (waits).
- `crates/tools/src/terminal.rs` (E3.4, E3.8b, E3.5): A2.2 (base, waits).
- `crates/tools/tests/allow_all.rs` (E3.4, E3.8b): A2.2 (base, waits), C14.3a (automation).
- `src-tauri/src/toolset.rs` (E3.4, E3.6, E3.5): C1.6b (ask-my-folder), C6.3 (make-and-voice).
- `crates/runtime/src/lib.rs` (E3.2a): C1.4 (ask-my-folder).
- `src-tauri/src/permissions.rs` (E3.3): C1.5 (ask-my-folder), C3.2a, C3.3a (projects-prompts),
  E2.6 (network-safety, waits).
- `src/components/ApprovalCard.tsx` and its test (E3.9): B9.2 (chat-ui), C1.7b (ask-my-folder),
  C14.3b (automation), C6.4b (make-and-voice), C22.2b8 (languages-ci, the component only), A2.3
  (base, waits on OD-3).
- `src/components/PermissionsSettings.tsx` (E3.6, E3.5): C14.3b (automation), C22.3, C22.2b1
  (languages-ci), E2.5, E2.6 (network-safety; E2.6 waits), C3.4a (projects-prompts), B16.1, B16.2,
  B16.3 (screens); its test also B16.5 (screens).
- `src/components/AllowAllButton.tsx` (E3.6): B1.1, B4.3 (base, in `depends_on`), C22.2b8 (languages-ci).
- `src/components/ComputerSettings.tsx` (E9.5): B20.3 (base, in `depends_on`), C22.2b1
  (languages-ci), B16.2, B16.3 (screens).
- `src/components/workbench/ArtifactsTab.tsx` (E5.5): B21.2 (base, in `depends_on`), C16.1
  (automation), C22.2b6 (languages-ci), B16.6a (screens).
- `src-tauri/Cargo.toml` (E5.4): C2.1 (base, in `depends_on`), C2.5a (backup-undo), E6.1
  (network-safety), C5b.4b (projects-prompts), C13.3 (studio), CN1.1 (connect-p1, waits), C21.6b
  (make-and-voice, waits). `Cargo.lock` (E5.4, E9.4): C2.1 (base) and about twenty tasks of other
  areas that add dependencies (each area's JSON lists them).
- `crates/models/src/catalog.rs` (E9.2, E9.6): F3.3 (base, merged), F3.4 (base, waits), C1.4b
  (ask-my-folder), C17.2 (automation), D1.4a, D1.4d (engine). `crates/computer/src/profile.rs`
  (E9.2): D2.2 (engine, waits). `catalog/models.json` (E9.6): F3.4 (base, waits), C17.2
  (automation), D1.4d (engine), C7.2 (studio), and C1.11, D8.2a, C7.4, F3.8 (waits).
- `e2e/scripted_agent.py` (E5.6): A3.1, B1.1, B3.1, B2.1 (base; A3.1 and B2.1 in `depends_on`,
  B2.1 comes after the other two), C1.7 (ask-my-folder), C18.1b, C10.1 (automation), C6.3
  (make-and-voice), C5.3a, C3.4c (projects-prompts), B15.1, B15.3, B16.3, B16.4a, B16.4b, B16.5
  (screens), B4.4.1 and CN1.10 (waits). `e2e/README.md` (E5.6): E7.4 (base, in `depends_on`),
  E7.1a, E7.2 (languages-ci), C6.3 (make-and-voice), E6.5 (network-safety, in `depends_on`).
- `SECURITY.md` (E3.7, E5.7, E3.5): A1.3, A2.1, A8.2, A10, C2.3 (base, in E5.7's `depends_on`,
  which E3.7 follows), A2.2 (waits), and about forty tasks of other areas (each area's JSON).
- `docs/MILESTONES.md` (E3.7, E9.7): B1.1, B1.2, C2.3, E8.3, E10.5 (base, in E9.7's `depends_on`,
  which E3.7 follows), C1.8, A1.8, C2.7, B8.5, B11.4, E8.1b, C3.5 (other areas), and F4.4,
  E10.5-live, E7.5, E8.4, F7.1b (waits).
- No other task edits `crates/runtime/src/spawn.rs`, the new `spawn_confine` files, `src-tauri/src/evals/*`,
  `crates/policy/src/files.rs`, `src-tauri/src/webview_net*`, `crates/computer/src/{geometry,server,click_test}.rs`,
  `crates/computer/src/platform/macos.rs`, `crates/computer/Cargo.toml` or `src-tauri/src/computer_cmd*`.

## 7. Questions for the owner

1. OD-14b: F-owner's safe default leaves the terminal unconfined; E3's own table, which F-owner says
   wins, says yes. This plan builds Mac terminal confinement, on by default, with a switch to turn
   it off. Say "benchmarks only" if you want the terminal left as it is: E3.4 would then shrink to
   the benchmark rule, and E3.6, E3.8a, E3.8b and E3.9 would not be built.
2. `E3-loopback`: without the internet allowance, a confined command also cannot use local ports,
   so a test suite or a dev server that listens on 127.0.0.1 needs the same one-command allowance.
   Should local ports be open without asking? Default: no.
3. `E3-caches`: package caches are writable only for a command you allowed online. Should they be
   writable always (faster offline builds, but a command could plant cache entries)? Default: no.
4. `E3-protected`: outside Full access, confined commands never change shell start-up files, ssh,
   gpg and git settings, the coding apps' settings or login items, even in a folder you approved
   such as `~/.config`; the file tools still change them after a card. Default: yes, keep them
   closed.
5. Full access with confinement on: commands can change anything except the app's own folders and
   the skill folders (your shell start-up files and login items included), and can go online
   without asking. Is that what you want Full access to mean?
6. E3.5 (Windows confinement): may the app add an access entry for confined programs to a project
   folder after asking (`E3-decision-3`)? It also needs the Windows PC. Nothing is built until you
   answer. Note the time rule: E3.5 (7 h) after the Mac work makes E3's chain 24 h, 28.8 h with the
   factor, which is over 24 hours, so a yes also needs your word that E3 may take that long.
7. E5.2 changes how every window starts on Windows and cannot be tried from here. The release should
   wait for your Windows check (4.7 step 1); otherwise E5.2 is left out and the Known limit stays on
   Windows.
8. `E5-macOS13`: keep macOS 13.3 as the minimum with a Known limit (default), or raise it to 14?
9. `E5-webrtc`: the Mac app would turn off WebRTC in its web views through a private WebKit setting,
   only where a run-time check finds it. If you do not want a private setting used, macOS keeps the
   old warning.
10. `E9-decision-2`: the click test sends app-made pictures, never a screenshot, and asks once before
    they go to another service. Is that enough?
11. E9.6 waits on your click-test runs on the MacBook and the PC.
12. The main session should add E3 decision 3, E5's macOS 13 question and E9 decision 2 to
    F-owner.md as OD-46 onward, then `E3-loopback`, `E3-caches`, `E3-protected` and `E5-webrtc`.

For your information, not a question: E3's estimate is 20.4 h against your 24-hour rule. One task
on its longest path coming out a size larger still fits; two would not, and E3 would then be
skipped for time.
