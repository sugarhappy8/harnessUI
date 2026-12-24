# HarnessUI Architecture Overview

> Complements root [ARCHITECTURE.md](../../ARCHITECTURE.md) (which defines product invariants verified by `scripts/docs_test.py`). This document provides the subsystem-by-subsystem engineering guide for human developers and AI coding agents.

## System Topology

HarnessUI is a local-first desktop AI workbench built on **Tauri v2**, a **16-crate Rust workspace** (`crates/*` + `src-tauri`), and a **React 19 + TypeScript + Tailwind CSS v4** frontend (`src/`).

```mermaid
flowchart TB
    UI["React 19 Frontend (src/components, src/store)"]
    IPC["Typed IPC Boundary (src/lib/ipc.ts + Tauri Channel/Events)"]
    HOST["Tauri Desktop Host (src-tauri / app crate, 433 IPC commands)"]

    subgraph L3["Layer 2–3: Agent, Tools & Feature Crates"]
        AGENT["crates/agent"]
        TOOLS["crates/tools"]
        MCP["crates/mcp-host"]
        BROW["crates/browser"]
        COMP["crates/computer"]
        REV["crates/reverse"]
    end

    subgraph L1["Layer 1: Runtime, Models & Search"]
        MODELS["crates/models"]
        RT["crates/runtime"]
        SEARCH["crates/search"]
    end

    subgraph L0["Layer 0: Foundation Leaf Crates"]
        NET["crates/net"]
        POL["crates/policy"]
        STORE["crates/store (SQLite WAL + Keychain)"]
        USAGE["crates/usage"]
        VOICE["crates/voice"]
        CONN["crates/connect"]
    end

    UI --> IPC --> HOST
    HOST --> AGENT & TOOLS & MCP & BROW & COMP & REV
    HOST --> MODELS & RT & SEARCH
    HOST --> NET & POL & STORE & USAGE & VOICE & CONN
    AGENT --> MCP & NET & POL & RT
    TOOLS --> MCP & POL & RT
    BROW --> MCP & NET & POL & RT
    COMP --> MCP & POL
    REV --> MCP & MODELS & NET & POL & RT
    MCP --> NET & POL & RT
    MODELS & RT & SEARCH --> NET
```

## Major Subsystems

### 1. Chat & Agent Turns
- **Purpose:** Conversations, branching message trees, streaming inference, tool execution, prompt assembly, compaction, undo checkpoints, Compare answers, Quick Ask, Scheduled tasks, KV cache persistence, and export.
- **Public interfaces:** `src-tauri/src/{chat,turns,attachments,carry_over,chat_export,chat_memory,checkpoints,pinned,saved_prompts,schedule,quickask_cmd}.rs`, `src-tauri/src/dto/chat.rs`, `src/lib/ipc.ts`, `src/store/{app,drafts,header,compareAnswers}.ts`.
- **Important files:** `crates/agent/src/turn/runner.rs`, `crates/agent/src/prompt.rs`, `src-tauri/src/turns.rs`, `src-tauri/src/turns/history.rs`, `src/components/{ChatView,Composer,MessageItem,CompareAnswers,RepeatDialog}.tsx`, `src/components/chat/ChatParts.tsx`, `src/components/composer/attachments.ts`, `src/quickask/QuickAsk.tsx`.
- **State ownership:** SQLite (`crates/store`) owns persisted chats/messages/branches/schedules; `AppState` owns active turn cancellation tokens and pending approvals; `src/store/app.ts` and `src/store/drafts.ts` own ephemeral UI and draft state.
- **Error handling & security:** `AppError` maps structured error codes + plain recovery hints; tool outputs/attachments are defanged in `crates/agent/src/prompt.rs`; every tool call passes `crates/policy` + Rust-owned approval cards (`src-tauri/src/approvals.rs`).

### 2. Local Runtime, Model Hub & Downloads
- **Purpose:** Hugging Face search, GGUF header inspection, hardware fit/offload estimation, resumable verified downloads, engine pack management, and supervised `llama-server` / `ggml-rpc-server` lifecycle.
- **Public interfaces:** `src-tauri/src/{models_cmd,hub,downloads,runtime_manager,load_settings,model_options,offload,packs_cmd,engine_speed,model_speed}.rs`, `src-tauri/src/dto/{runtime,compare}.rs`.
- **Important files:** `crates/models/src/`, `crates/runtime/src/` (`llama/rpc.rs`), `crates/usage/src/`, `src-tauri/src/downloads.rs`, `src-tauri/src/downloads/disk.rs`, `src/components/{ModelPicker,ModelsDialog,ModelSettings}.tsx`, `src/components/models/*`.
- **State ownership:** `DownloadManager` owns live transfer tasks and SQLite `downloads`/`models` rows; `runtime_manager.rs` owns the active `llama-server` process and `gpu_lease.rs` coordinates VRAM handoff with Studio and Voice.
- **Security:** Disk-room verification with 1 GiB margin (`downloads/disk.rs`), GGUF structure validation (`crates/models`), single HTTP client (`crates/net`), and confined subprocess spawning (`crates/runtime`).

### 3. Agent Tools, Permissions, MCP & Skills
- **Purpose:** Built-in tools (files, terminal, git with libgit2 fallback, skills, artifacts, library search), external MCP server hosting with OAuth 2.1 browser sign-in, permission/sandbox policy, and audit logging with retention/erasure.
- **Public interfaces:** `src-tauri/src/{approvals,permissions,tool_catalog,tool_select,toolset,mcp_cmd,mcp_oauth,mcp_prompts,skills_cmd,git_cmd,artifacts,disk}.rs`.
- **Important files:** `crates/policy/src/`, `crates/tools/src/` (including `git.rs` + `git/fallback_tests.rs`, `chapters.rs`), `crates/mcp-host/src/` (`oauth.rs`).
- **State ownership:** `crates/store` owns approved folders, MCP server definitions, skills, `audit_log_v2`, and `audit_erase_ticket`; `turns.rs::Grants` owns per-chat session approvals; `PendingApprovals` owns in-flight approval promises.
- **Security:** Policy is strictly read-only to the agent loop; approval resolution is clamped in Rust (`clamp_approval_for_card`); git hooks are disabled and push always asks; MCP OAuth tokens are stored in OS keychain only.

### 4. Studio (Local & Cloud Media Generation + Remix Workbench)
- **Purpose:** Image, image-edit (with Mask Painter & Live Preview), ESRGAN upscaling, video generation (including native stereo audio, omni-reference video/audio, VACE motion remix, and S2V audio-driven video across 22 curated open-weights models grouped by Power & Quality), opt-in cloud endpoints (OpenRouter, OpenAI, Ideogram 4), the persistent Google Flow–style **Studio Remix** filmmaking workbench (projects, Visual Bible, Ingredients Bin, ScenePlayer, SceneBuilder timeline, Extend/Jump To/Remix/Trim, safe folder export), chat media tools (`media_tools.rs`), gallery browsing, lightbox viewer, and cloud spending caps.
- **Public interfaces:** `src-tauri/src/studio/{commands,engine_cmd,local_cmd,loras,remix,setup_cmd,upscalers}.rs`, `src-tauri/src/media_tools.rs`, `src-tauri/src/dto/{studio_runs,studio_models}.rs`.
- **Important files:** `src-tauri/src/studio/manager.rs`, `src-tauri/src/studio/remix.rs`, `src-tauri/src/studio/errors.rs`, `src-tauri/src/gpu_lease.rs`, `crates/models/src/sd/*`, `crates/agent/src/media/*`, `crates/store/src/remix.rs`, `src/store/{studio,studioLocal,studioResults,studioRun,remix}.ts`, `src/components/studio/*` (`MaskPainter.tsx`, `remix/*`), `src/components/MediaRunCard.tsx`.
- **State ownership:** SQLite `creation_runs`, `creation_outputs`, `gen_models_v4`, `gen_loras`, `gen_upscalers`, `license_acceptances`, `remix_projects`, `remix_ingredients`, `remix_clips`; `src-tauri/src/studio/manager.rs` owns job queue and engine execution.

### 5. Voice, Books, Read Aloud, Dictation & Talk Mode
- **Purpose:** Local text-to-speech clip studio, long-text audiobooks, voice cloning with explicit consent, chat Read Aloud (local or over Connect), push-to-talk/live/long-recording file dictation (`.txt`/`.srt`/`.vtt` export), folder ownership guard, and full-duplex Talk mode.
- **Public interfaces:** `src-tauri/src/voice/{commands,import,models,search,voices,books,book_export,owner}.rs`, `src-tauri/src/dictate/{commands,file,subtitles,quit}.rs`, `src-tauri/src/mic_permission.rs`.
- **Important files:** `crates/voice/src/`, `src/store/{voice,books,transcribe,dictate,readAloud,talk}.ts`, `src/components/voice/*`, `src/components/talk/*`, `src/components/MicButton.tsx`.
- **Security:** Local loopback-only engine, explicit consent recording before cloning, AI disclosure metadata, recordings never written to disk (`dictate/` delegates user-requested transcript text export to `artifacts::export_text_file`).

### 6. My Computers (Connect) & Local Share API
- **Purpose:** Encrypted peer-to-peer model sharing between a user's own devices using SPAKE2 pairing, `iroh` QUIC/TLS 1.3 tunnels, blinded mDNS LAN discovery, optional self-hosted/n0 relay, media door for Read aloud across paired computers (`ALPN_MEDIA`), LAN-only pooled graphics memory via loopback `ggml-rpc-server` (`ALPN_RPC`), plus an opt-in local OpenAI-compatible Share server (`src-tauri/src/share/`).
- **Important files:** `crates/connect/src/` (`media.rs`, `rpc.rs`), `crates/runtime/src/llama/rpc.rs`, `src-tauri/src/connect/*` (`media_host.rs`, `memory.rs`), `src/store/connect.ts`, `src/components/connect/*`, `src/components/settings/MyComputers.tsx`.

### 7. Projects, Saved Prompts & Library ("Ask My Folder")
- **Purpose:** Grouping chats with shared folders/instructions (`projects.rs`), reusable templates with fill-in-the-blank variables (`saved_prompts.rs`), and local document chunking/FTS5 passage retrieval (`src-tauri/src/library/*`).

### 8. Optional Specialist Toolchains (Browser, Computer, Search, Reverse)
- **Purpose:** Opt-in Chromium/CDP browser automation (`crates/browser`), screen/input computer use (`crates/computer`), web search/fetch (`crates/search`), and read-only binary reverse engineering (`crates/reverse`).
- **Platform & maturity notes:**
  - **macOS terminal confinement** uses Apple Seatbelt (`sandbox-exec`); **Windows AppContainer confinement** is not yet implemented and surfaces as an explicit platform status in Settings.
  - **Intel macOS (`x86_64-apple-darwin`)** was dropped in 0.6.0 (Apple silicon `aarch64-apple-darwin` only; 0.5.2 was the last Intel build).
  - **Library OCR** for scanned image-only PDFs is not yet implemented (text PDFs, Markdown, Office docs, and code are indexed).
  - **Connect CN3/CN4 limits & hardware checks:** Studio-over-Connect (`studio` asks) and remote speech-to-text / own cloned voices (`transcribe`, OD-11f) are not built in 0.7.0 and are refused with `notOffered`. Pooled graphics memory (`ALPN_RPC`, CN4) is built and loopback-tested on Linux, and awaits two-computer real-hardware testing (Windows RX 9070 XT + Apple Silicon Mac).
