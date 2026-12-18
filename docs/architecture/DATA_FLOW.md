# Data Flow & Execution Paths

Documents end-to-end runtime execution paths across the React frontend, Zustand stores, Tauri IPC, Rust services, external runtimes, SQLite persistence, and event streams.

---

## 1. Chat Turn with Streaming, Tool Approval & Audit

```mermaid
sequenceDiagram
    participant User
    participant Comp as Composer / ChatView
    participant Store as src/store/app.ts
    participant IPC as src/lib/ipc.ts
    participant Host as src-tauri (chat.rs / turns.rs)
    participant Agent as crates/agent + policy + tools
    participant DB as crates/store (SQLite WAL)

    User->>Comp: Type prompt / attach files & Send
    Comp->>Store: sendMessage(draft)
    Store->>IPC: sendMessage(chatId, text, attachments, onEvent Channel)
    IPC->>Host: chat::send_message
    Host->>DB: Insert user message + attachments
    Host->>Host: turns::run() -> turns/history.rs builds HistoryMessage[]
    Host->>Agent: runner::run_turn(input, ToolHost, PolicyGate, Approver)
    loop Token & Reasoning Streaming
        Agent-->>Host: TurnEvent::Delta / ReasoningDelta
        Host-->>Store: Channel TurnStreamEvent
        Store-->>Comp: Reactive streaming bubble update
    end
    opt Tool Call Requested
        Agent->>Host: PolicyGate::decide(call) via crates/policy
        alt Approval Required
            Host-->>Store: Event approval-needed (random Rust approvalId)
            Store-->>Comp: Render ApprovalCard
            User->>Comp: Click Allow once / Allow for chat / Deny
            Comp->>IPC: resolveApproval(approvalId, decision)
            IPC->>Host: turns::resolve_approval (clamp_approval_for_card)
        end
        Host->>Agent: Execute via crates/tools or crates/mcp-host
        Host->>DB: Write audit_log_v2 + tool_outputs
    end
    Host->>DB: Persist assistant message + usage stats + checkpoints
    Host-->>Store: TurnStreamEvent::Done
    Store-->>Comp: Finalized message & undo bar
```

---

## 2. Local Model Search, Download & Runtime Load

1. **Search:** `src/components/ModelPicker.tsx` or `src/components/models/Browse.tsx` → `ipc.hfSearch` → `src-tauri/src/hub.rs` → `crates/models` + `crates/net` (logs host in contact ledger) → returns repo cards + GGUF hardware verdicts (`crates/models::fit`).
2. **Download:** User selects a variant in `RepoDetail.tsx` → `src/store/downloads.ts` → `ipc.startDownload` → `src-tauri/src/downloads.rs`:
   - `downloads/disk.rs::check_room` verifies free disk space + 1 GiB safety margin accounting for concurrent downloads.
   - Persists download rows in SQLite `downloads`.
   - Streams bytes via `crates/net` with resume support and emits `download-progress` events.
   - On completion, registers model in SQLite `models` and emits completion update.
3. **Load:** `ModelPicker.tsx` → `src/store/app.ts::selectModel` → `ipc.loadLocalModel` → `src-tauri/src/models_cmd.rs` → `runtime_manager.rs`:
   - Resolves per-model settings (`load_settings.rs`) and VRAM availability (`gpu_lease.rs`, `offload.rs`).
   - `crates/runtime` spawns confined `llama-server` on loopback, streams `runtime-load-stage` events (`starting`, `loading`, `ready`, or structured `LoadFailure`).
   - Frontend updates `RuntimeIndicator.tsx` and enables sending.

---

## 3. Local Studio Generation & GPU Lease Handoff

1. User submits prompt/references in `src/components/studio/Composer.tsx` → `src/store/studio.ts` → `ipc.studioStartRun` → `src-tauri/src/studio/commands.rs`.
2. `src-tauri/src/studio/manager.rs` creates a row in SQLite `creation_runs` and requests VRAM via `src-tauri/src/gpu_lease.rs`.
3. Depending on the user's GPU policy (`StudioSettings`), `gpu_lease.rs` either runs alongside the chat model or temporarily unloads the chat model and restores it when Studio finishes.
4. `crates/runtime` runs `sd-cli` (or `crates/agent/src/media` calls an opt-in cloud endpoint through `crates/net`), writes output files to disk and `creation_outputs`, and emits progress events to `src/store/studioResults.ts` → `StudioGallery.tsx`.

---

## 4. Voice, Dictation & Talk Mode

- **Voice clips:** `VoiceView` → `src/store/voice.ts` → `src-tauri/src/voice/commands.rs` → local loopback TTS engine (`crates/runtime` + `crates/voice`) → saves WAV/clip metadata to SQLite `voice_clips` and plays locally.
- **Dictation:** `MicButton.tsx` → `src/store/dictate.ts` → `src-tauri/src/dictate/commands.rs` → local ASR engine → streams live transcript back into `Composer.tsx` draft.
- **Talk mode:** `src/store/talk.ts` orchestrates `dictate` (listening/hearing) → `app.ts` (chat turn) → `readAloud.ts` (local TTS playback) in a state machine with barge-in / Esc cancel and approval pause (`waiting` state whenever a tool asks for confirmation).

---

## 5. My Computers (Connect) Remote Inference

1. **Pairing:** Host computer calls `connect_pair_open` (`src-tauri/src/connect/commands.rs`) → `crates/connect` generates a short-lived SPAKE2 pairing code + advertises blinded mDNS service (or connects via opt-in relay).
2. **Tunnel:** Client enters code → SPAKE2 mutual authentication derives persistent peer identity stored in OS keychain → opens encrypted QUIC/TLS 1.3 tunnel via `iroh`.
3. **Remote turn:** Selecting a remote computer's model routes `turns.rs` inference streaming through the authenticated tunnel; remote computer executes `llama-server` locally and streams tokens back over the encrypted channel.
