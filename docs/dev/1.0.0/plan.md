# harnessUI 1.0.0 - plan

Baseline: `v0.6.0` (`7408f96`, Connect Part 1 LAN model sharing, single network door `crates/net`,
pinned `llama.cpp` `b12977` and `stable-diffusion.cpp` `master-1247-bb5af6a`, Apple silicon only on
macOS).

This file tracks the items slated for **1.0.0**, including the remaining 1.0 items carried forward
from [../0.5.0/added/README.md](../0.5.0/added/README.md) and new 1.0 additions.

---

## 1. Carried-forward 1.0 items (already designed in `docs/dev/0.5.0/added/`)

| Item | Area | Design notes | Status after 0.6.0 |
|---|---|---|---|
| **CONNECT Part 3 — Media over the link** (`CN3.1`–`CN3.12`) | Connect | [connect-later.md](../0.5.0/added/connect-later.md#4-part-3-studio-and-voice-over-the-link) | Unblocked (Part 1 shipped in 0.6.0). Studio and Voice read-aloud over a paired computer; `CN3.3` & `CN3.11` wait on `OD-11f`. |
| **D9 — New picture families** (`D9.1a`–`D9.1c`, `D9.3`–`D9.9`) | Engine / Studio | [engine.md](../0.5.0/added/engine.md) | Unblocked by 0.6.0's `stable-diffusion.cpp` upgrade (`OD-33` resolved). |
| **F2 — Second owner pass** | Release / QA | [languages-ci.md](../0.5.0/added/languages-ci.md) | Full end-to-end owner verification pass across Windows and Apple silicon macOS ahead of 1.0. |

*(Related Connect items slated outside 1.0 unless pulled in: **CONNECT Part 2 (away-from-home
relay)** in [connect-later.md](../0.5.0/added/connect-later.md) and **C20 (chat sync)**.)*

---

## 2. CN4 — Split one local model across two paired computers (Pooled GPU memory)

Added at the owner's request (2026-12-16).

### 2.1 What the person gets
- When a local chat model is too big to fit in one computer's graphics memory (for example, a
  27B–35B model that does not fit on a 16 GB GPU alone), the person can tick **"Use `<computer>`'s
  memory too"** in *Settings for this model* (or from the memory-fit notice when loading).
- harnessUI splits the model's layers across **this computer's GPU** and a **paired computer's GPU
  or unified memory** on the same home or office network — including mixed platforms (such as a
  Windows PC with Vulkan/ROCm/CUDA and an Apple silicon Mac with Metal).
- On the helper computer, sharing must be turned on and **"Let paired computers borrow GPU memory"**
  enabled for that device (off by default). While a split model is loaded, the helper shows the
  existing **UsingBar** (*"Memory borrowed by `<name>` — Stop"*) so the helper can end it in one
  click.
- Nothing opens an unauthenticated port on the network: all layer traffic rides inside the existing
  encrypted QUIC `crates/connect` tunnel between paired computers.

### 2.2 Architecture and app rules
Every app invariant holds (works offline on LAN, no account, no telemetry, data stays on the
owner's computers, encrypted end-to-end, single network door in `crates/net`, strict process
cleanup via `crates/runtime` reaper):

1. **Engine backend (`llama.cpp` `ggml-rpc`):**
   - Uses `llama.cpp`'s built-in `rpc-server` on the helper computer and `llama-server --rpc
     127.0.0.1:<local_tunnel_port>` (with `--split-mode layer` and `-fit` / `--tensor-split`) on
     the host computer.
   - Upstream `rpc-server` has **no built-in encryption or authentication**. Therefore `rpc-server`
     must **always bind strictly to `127.0.0.1:<ephemeral_port>`** and never to `0.0.0.0` or a LAN
     interface.
   - Both computers must run the exact same `llama.cpp` RPC protocol version. Both machines running
     the same harnessUI release (same `llama.lock.json` pin) guarantees protocol compatibility; the
     Connect handshake advertises the local `llama.cpp` tag (`b12977`, etc.) and fails closed with
     a plain-English *"Update both computers to the same version of harnessUI"* message on mismatch.
2. **Encrypted QUIC tunnel (`crates/connect`):**
   - Adds a dedicated ALPN `harnessui/rpc/1` on the existing `iroh` QUIC endpoint (reusing paired
     Ed25519 keys, Gatekeeper device allow-list, and LAN-only / non-relay guard — **split models
     are LAN-only and refused over a relay**).
   - Host side opens a per-session loopback TCP listener (`127.0.0.1:0`) and forwards each TCP
     stream over a bidirectional QUIC stream (`harnessui/rpc/1`) to the helper's loopback
     `rpc-server`.
   - Every borrowed-memory session writes audit rows under server `my-computers` (start, stop,
     bytes transferred, peer device name — never prompts or replies).
3. **Bounded local weight cache on the helper (`rpc-server -c`):**
   - Without caching, `llama-server` transfers the helper's share of weights (~10–12 GB) over the
     LAN on every load.
   - Running `rpc-server` with a dedicated, app-managed cache folder (`-c`, capped by a configurable
     disk budget with LRU eviction and a *Clear shared cache* button) avoids re-sending weights on
     reload.
4. **Memory fit and backend selection:**
   - The host queries the paired helper's reported available GPU/unified memory over the Connect
     control channel and adds it to the model fit check (`crates/models/src/layers.rs` /
     `llama-fit-params`), showing a clear breakdown (e.g. *"14 GB on this PC + 10 GB on M5 Mac"*).
   - Helper refuses to start `rpc-server` if the helper already has a local chat/Studio model loaded
     (unless the helper opts in to unloading its idle model), preventing OOM crashes on the helper.
5. **Process safety and failure handling:**
   - `rpc-server` is spawned through `crates/runtime`'s safe spawn & process-reaper path
     (`scripts/check-spawn.sh` clean), with idle auto-stop and optional keep-awake matching Connect
     Part 1 (`src-tauri/src/connect/awake.rs`).
   - If the helper disconnects, sleeps, or clicks **Stop**, the host detects the closed QUIC stream
     immediately, stops `llama-server` cleanly, and shows a clear recovery message (offer to reload
     on this computer alone or switch models) with no hung UI or orphaned process.

### 2.3 Build tasks

- **CN4.0 — Protocol & engine verification (design + spike)** — T3, S. Depends: none.
  - Verify exact `ggml-rpc` flags, `-c` cache flag, device-selection flags, and wire compatibility
    in the pinned `llama.cpp` source (`llama.lock.json`).
  - Confirm whether upstream Windows release zips include `ggml-rpc.dll` / `rpc-server.exe` or
    whether Windows needs a dedicated build/optional pack.
- **CN4.1 — Enable `GGML_RPC` in pinned engine builds** — T3, M. Depends: `CN4.0`.
  - macOS (`llama.lock.json` + `scripts/fetch_llama.py`): add `-DGGML_RPC=ON` and build/bundle
    `rpc-server` alongside `llama-server` and `llama-fit-params`, keeping `check-macos-app` (arm64
    only, system libraries only) green.
  - Windows (`llama.lock.json` + `scripts/fetch_llama.py`): ship `ggml-rpc` + `rpc-server.exe`
    (bundled if within the 150 MB NSIS budget, or as a pinned downloadable pack under the same
    SHA-256 verification path).
  - Add contract test verifying `llama-server --rpc 127.0.0.1:<port>` starts and serves a tiny
    GGUF split against a local loopback `rpc-server`.
- **CN4.2 — QUIC loopback TCP tunnel (`harnessui/rpc/1`)** — T4, M. Depends: `CN4.0`.
  - Extend `crates/connect` with ALPN `harnessui/rpc/1`, per-peer `allow_memory_pool` gate,
    protocol/engine version handshake check, LAN-only enforcement (never routed through a relay),
    and full-duplex loopback TCP <-> QUIC stream forwarding with clean cancellation.
  - Loopback and failure tests in `crates/connect/tests/` (unpaired peer refused, disabled switch
    refused, engine version mismatch refused, mid-stream drop tears down cleanly with zero leaked
    sockets).
- **CN4.3 — Helper `rpc-server` supervisor, weight cache & audit** — T4, M. Depends: `CN4.1`, `CN4.2`.
  - Add helper supervisor under `src-tauri/src/connect/`: spawns `rpc-server` bound strictly to
    `127.0.0.1:0`, enforces memory budget and local-model conflict guard, manages bounded cache
    directory with size cap + clear command, hooks into `awake.rs` and idle timeout, emits
    `UsingBar` events, and logs audit rows under `my-computers`.
  - Unit tests verifying `127.0.0.1`-only bind args, instant Stop kills process tree, and cache
    eviction respects cap.
- **CN4.4 — Host `--rpc` launch & combined VRAM fit check** — T3, M. Depends: `CN4.1`, `CN4.2`, `CN4.3`.
  - Wire `--rpc 127.0.0.1:<tunnel_port>` and layer split ratio into `crates/runtime` launch config.
  - Extend fit estimation and *Model settings* DTOs to show combined GPU memory when a paired
    helper with memory-pooling enabled is online.
  - Handle helper disconnect cleanly (stop turn + stop `llama-server` + actionable error notice).
- **CN4.5 — UI, words, and contract updates** — T2, M. Depends: `CN4.3`, `CN4.4`.
  - *Settings → My computers*: per-device **"Let this computer borrow GPU memory"** toggle (off by
    default), cache size cap + **Clear shared cache** button.
  - *Settings for this model* & memory-fit prompt: **"Pool memory with `<computer>`"** picker with
    combined memory readout and plain-English Ethernet-recommended note.
  - *UsingBar* on helper: distinct wording (*"GPU memory borrowed by `<name>`"*) + instant **Stop**.
  - All copy in `src/lib/words.ts`, Tauri command wiring across all required places, `contract.json`
    + preview mocks + Light/Dark screenshots at `1200x800`, `1024x768`, and `720x480`.
- **CN4.6 — Security sweep, docs & two-computer hardware pass** — T3, M. Depends: `CN4.5`.
  - Update `ARCHITECTURE.md`, `SECURITY.md`, `docs/dev/0.5.0/connect-security-checklist.md` (or a
    1.0 addendum), and `CHANGELOG.md` (including honest *Known limits*).
  - Owner hardware checklist (M5 16 GB Mac + Windows 32 GB / RX 9070 XT):
    1. Load a 27B–35B Q4 GGUF split across RX 9070 XT (Vulkan/ROCm) + M5 Mac (Metal) over wired
       Ethernet; record cold load time, warm cached load time, prompt tok/s, and generation tok/s.
    2. Repeat over Wi-Fi and verify the UI latency/load-time guidance matches reality.
    3. Click **Stop** on the helper mid-reply; verify `rpc-server` exits immediately, host recovers
       cleanly with no orphan `llama-server`, and audit rows appear on both computers.
    4. Verify version-mismatch refusal and unpaired-device refusal.

### 2.4 Owner decisions needed before building CN4
- **OD-11k (Windows packaging):** Bundle `ggml-rpc` + `rpc-server.exe` in the main Windows
  installer if it stays under the 150 MB installer budget, or deliver it as an optional downloadable
  engine pack (like CUDA/ROCm)?
- **OD-11l (Helper cache limit):** Default max disk budget for the helper's `rpc-server` weight
  cache (suggested safe default: **16 GB**, cleared with one button, or **0 / off** by default).
- **OD-11m (Local model conflict on helper):** When the helper already has a local model loaded,
  refuse memory pooling with a clear message (safe default) rather than auto-unloading the helper's
  loaded model.

### 2.5 Honest limits (to carry into `CHANGELOG.md` and `SECURITY.md`)
- **Bigger models, not 2× speed on small models:** Layer splitting runs sequentially across the two
  computers (host layers then helper layers). Models that already fit on one GPU are faster on that
  single GPU; pooling's value is keeping larger models (e.g. 27B–35B on two 16 GB machines) on GPU
  instead of spilling to slow system RAM/CPU.
- **Wired Ethernet strongly recommended:** Over Wi-Fi, initial weight transfer (10+ GB before
  caching) and per-token network round-trips add noticeable latency, especially for long prompts.
- **LAN only:** Split-model RPC never traverses a relay (even if Connect Part 2 relay is enabled).
- **Same app version on both computers:** `llama.cpp`'s RPC wire protocol is version-specific; both
  computers must run the same harnessUI version.
- **No mid-reply failover:** If the helper computer sleeps, loses Wi-Fi, or clicks Stop, the
  current reply stops and the model must be reloaded.
