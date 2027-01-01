# Navigating HarnessUI Codebase

Authoritative navigation entry point for human developers and AI coding agents working on HarnessUI.
Read this file first before scanning unrelated files or modifying production code.
For machine-readable module/command/store lookup, see [docs/architecture/codebase-index.json](docs/architecture/codebase-index.json) (regenerated with `python3 -I scripts/gen_codebase_index.py`).

---

## 1. Repository Overview

| Path | Purpose |
| --- | --- |
| `src/` | React 19 + TypeScript + Tailwind CSS v4 frontend (UI components, Zustand stores, IPC wrappers, UI copy, Vitest tests). |
| `src-tauri/` | Tauri v2 desktop host crate (`app`): `AppState`, 464 Tauri IPC commands, turn orchestration, download manager, Quick Ask, Scheduled tasks, Studio/Voice/Connect/Library/Projects/Backup hosts, window lifecycle, CSP, and OS packaging. |
| `crates/` | 15 focused internal Rust crates forming a strictly acyclic dependency DAG (zero circular crate dependencies). |
| `docs/architecture/` | Structured architectural documentation (11 focused guides + generated `codebase-index.json`). |
| `docs/` | Feature guides (`mcp-guide.md`, `skills-guide.md`, `relay-guide.md`), specs (`SPEC.md`, `MILESTONES.md`), and per-release dev notes (`docs/dev/`). |
| `e2e/` | Playwright end-to-end tests, scripted real-app agent suite (`e2e/scripted_agent.py`), and mocked browser preview harness (`e2e/preview/`). |
| `scripts/` | Build/release/CI scripts, documentation truth verifier (`docs_test.py`), codebase indexer (`gen_codebase_index.py`), architecture validator (`check_architecture.py`), and boundary checks (`check-net.sh`, `check-spawn.sh`). |
| `.github/workflows/` | CI (`ci.yml`), release builds (`release.yml`), and reverse-engineering toolchain workflows (`reverse.yml`). |

### Internal Rust Crates (`crates/*` + `src-tauri`)

| Crate | Layer | Responsibility |
| --- | --- | --- |
| `crates/net` | L0 (Leaf) | Single outbound HTTP client boundary and in-memory network contact ledger (enforced by `scripts/check-net.sh`). |
| `crates/policy` | L0 (Leaf) | Permission evaluation, path confinement/sandbox, command rules, Allow-all/Full-access policy, and coding-app rules. |
| `crates/store` | L0 (Leaf) | SQLite persistence actor (WAL mode), migrations (`schema.rs`), FTS5 search, schedules, upscalers, audiobooks, Studio Remix projects/ingredients/clips (`remix.rs`), backup/restore verification, and OS keychain secret storage. |
| `crates/usage` | L0 (Leaf) | OS-specific live GPU, VRAM, CPU, and RAM telemetry readers. |
| `crates/voice` | L0 (Leaf) | Audio decoding (buffered & streaming), resampling, waveform utilities, and voice-model normalization helpers. |
| `crates/connect` | L0 (Leaf) | "My computers": SPAKE2 pairing, encrypted QUIC/TLS 1.3 tunnels (`iroh`), blinded mDNS discovery, opt-in relay transport, media transport (`ALPN_MEDIA`), and LAN-only RPC memory tunnel (`ALPN_RPC`). |
| `crates/models` | L1 (`net`) | GGUF header inspection, hardware fit estimation, Hugging Face Hub client, model catalog, and Studio local model recipes/LoRAs/ESRGAN upscalers. |
| `crates/runtime` | L1 (`net`) | Local inference process supervision (`llama-server`, `ggml-rpc-server`, `sd-cli`, ASR/TTS), GPU/backend probing, and macOS Seatbelt spawn confinement (`scripts/check-spawn.sh`). |
| `crates/search` | L1 (`net`) | Built-in web search and webpage fetching/cleaning through `crates/net`. |
| `crates/mcp-host` | L2 (`net`, `policy`, `runtime`) | External MCP server lifecycle, stdio/HTTP transports, OAuth 2.1 sign-in (`oauth.rs`), schema validation, prompts, and resources. |
| `crates/computer` | L3 (`mcp-host`, `policy`) | Opt-in screen capture, Retina fractional coordinate grid mapping, and input automation. |
| `crates/tools` | L3 (`mcp-host`, `policy`, `runtime`) | Built-in agent tool servers: files, terminal, git (CLI + libgit2 fallback), skills, artifacts, PDF/chapter splitting (`chapters.rs`), and library passage search. |
| `crates/agent` | L3 (`mcp-host`, `net`, `policy`, `runtime`) | Agent turn loop runner, streaming LLM clients (OpenAI/Anthropic/Ollama/llama.cpp), tool-call parsing, prompt assembly, compaction, and media providers. |
| `crates/browser` | L3 (`mcp-host`, `net`, `policy`, `runtime`) | Opt-in Chromium/CDP browser session automation, page extraction, and profile handling. |
| `crates/reverse` | L3 (`mcp-host`, `models`, `net`, `policy`, `runtime`) | Opt-in read-only binary inspection toolchain (`rea`, `kuna`, Ghidra) and cross-platform disk-space helper (`diskspace`). |
| `src-tauri` (`app`) | L4 (Host) | Tauri composition root wiring all 15 crates into `AppState`, IPC commands, event emitters, and OS integration. |

---

## 2. Feature-to-Code Mapping

| Feature | Frontend Entry & Components | Stores | Tauri IPC & Rust Host | Core Crates & Data Types | Persistence & Security | Primary Tests |
| --- | --- | --- | --- | --- | --- | --- |
| **Chat, Turns, Quick Ask & Schedules** | `src/components/ChatView.tsx`, `src/components/chat/ChatParts.tsx`, `src/components/chat/ChatFindBar.tsx`, `src/components/Composer.tsx`, `src/components/composer/attachments.ts`, `src/components/MessageItem.tsx`, `src/components/Sidebar.tsx`, `src/components/CommandPalette.tsx`, `src/components/useChatSearch.ts`, `src/components/Welcome.tsx`, `src/components/EmptyState.tsx`, `src/components/CompareAnswers.tsx`, `src/components/RepeatDialog.tsx`, `src/quickask/QuickAsk.tsx` | `src/store/app.ts`, `src/store/drafts.ts`, `src/store/header.ts`, `src/store/compareAnswers.ts` | `src-tauri/src/chat.rs`, `src-tauri/src/turns.rs`, `src-tauri/src/turns/history.rs`, `src-tauri/src/attachments.rs`, `src-tauri/src/carry_over.rs`, `src-tauri/src/chat_fork.rs`, `src-tauri/src/chat_export.rs`, `src-tauri/src/chat_memory.rs`, `src-tauri/src/checkpoints.rs`, `src-tauri/src/pinned.rs`, `src-tauri/src/schedule.rs`, `src-tauri/src/quickask.rs`, `src-tauri/src/quickask_cmd.rs` | `crates/agent`, `crates/store`, `src-tauri/src/dto/chat.rs`, `src/lib/types/chat.ts`, `src/lib/branchFrom.ts` | SQLite `chats`, `messages`, `messages_fts`, `summaries`, `attachments`, `schedules`, `schedule_runs`; approvals in `src-tauri/src/approvals.rs`; Quick Ask scoped capability `src-tauri/capabilities/quickask.json` | `src/components/ChatView*.test.tsx`, `src/components/CommandPalette.test.tsx`, `src/components/EmptyState.test.tsx`, `src/store/app*.test.ts`, `src-tauri/src/turns/tests.rs` |
| **Local Models, HF Search & Runtime** | `src/components/ModelPicker.tsx`, `src/components/ModelsDialog.tsx`, `src/components/models/{Browse,Installed,Compare,Downloads,RepoDetail,RecommendedCard}.tsx`, `src/components/ModelSettings.tsx`, `src/components/RuntimeIndicator.tsx` | `src/store/app.ts`, `src/store/compare.ts`, `src/store/downloads.ts`, `src/store/modelChange.ts` | `src-tauri/src/models_cmd.rs`, `src-tauri/src/hub.rs`, `src-tauri/src/downloads.rs`, `src-tauri/src/downloads/disk.rs`, `src-tauri/src/runtime_manager.rs`, `src-tauri/src/load_settings.rs`, `src-tauri/src/model_options.rs`, `src-tauri/src/offload.rs` | `crates/models`, `crates/runtime`, `crates/usage`, `src-tauri/src/dto/{runtime,compare}.rs`, `src/lib/types/{models,runtime}.ts` | SQLite `models`, `downloads`, `settings`; GGUF validation in `crates/models`, disk check in `downloads/disk.rs`, spawn confinement in `crates/runtime` | `src/components/ModelPicker*.test.tsx`, `src/components/models/Browse*.test.tsx`, `src-tauri/src/downloads/tests.rs` |
| **Cloud & LAN Providers (Endpoints)** | `src/components/settings/Endpoints.tsx`, `src/components/ModelPicker.tsx`, `src/components/PlaceMark.tsx` | `src/store/app.ts` | `src-tauri/src/providers.rs`, `src-tauri/src/model_options.rs` | `crates/agent`, `crates/net`, `src-tauri/src/dto/runtime.rs` | SQLite `providers`; API keys in OS keychain (`crates/store/src/secrets.rs`); cloud badge via `cloud_host` | `src/components/ProvidersSettings*.test.tsx`, `crates/agent` tests |
| **Agent Tools, Approvals, MCP & Skills** | `src/components/ToolsPanel.tsx`, `src/components/ApprovalCard.tsx`, `src/components/AllowAllButton.tsx`, `src/components/ToolCallCard.tsx`, `src/components/ToolGroup.tsx`, `src/components/PermissionsSettings.tsx`, `src/components/McpSettings.tsx`, `src/components/SkillsSettings.tsx` | `src/store/app.ts`, `src/store/terminalConfinement.ts` | `src-tauri/src/approvals.rs`, `src-tauri/src/permissions.rs`, `src-tauri/src/tool_catalog.rs`, `src-tauri/src/tool_select.rs`, `src-tauri/src/toolset.rs`, `src-tauri/src/mcp_cmd.rs`, `src-tauri/src/mcp_oauth.rs`, `src-tauri/src/mcp_prompts.rs`, `src-tauri/src/skills_cmd.rs`, `src-tauri/src/git_cmd.rs` | `crates/policy`, `crates/tools`, `crates/mcp-host` (`oauth.rs`), `src/lib/types/tools.ts` | SQLite `approved_folders`, `mcp_servers`, `mcp_tool_prefs`, `skills`, `audit_log_v2`, `audit_erase_ticket`; policy enforced in `crates/policy`, OAuth tokens in keychain, Rust-only approval IDs | `crates/policy`, `crates/mcp-host`, `crates/tools/src/git/fallback_tests.rs`, `src/components/ToolsPanel*.test.tsx` |
| **Studio (Pictures, Video, Remix & Chat Media)** | `src/components/studio/{StudioView,Composer,Grid,Viewer,ViewerFrame,GetModels,ModelDetail,ModelSheet,MaskPainter}.tsx`, `src/components/studio/remix/{RemixView,IngredientsBin,ScenePlayer,SceneTimeline,RemixComposer,GalleryPickerDialog,RenameBox,BibleQuestion}.tsx`, `src/components/MediaRunCard.tsx`, `src/components/settings/StudioSettings.tsx` | `src/store/studio.ts`, `src/store/studioLocal.ts`, `src/store/studioResults.ts`, `src/store/studioRun.ts`, `src/store/remix.ts` | `src-tauri/src/studio/*` (`remix.rs`), `src-tauri/src/media_tools.rs`, `src-tauri/src/gpu_lease.rs` | `crates/models/src/sd/*`, `crates/runtime`, `crates/agent/src/media/*`, `crates/store/src/remix.rs`, `src-tauri/src/dto/{studio_runs,studio_models}.rs` | SQLite `creation_runs`, `creation_outputs`, `gen_models_v4`, `gen_loras`, `gen_upscalers`, `license_acceptances`, `remix_projects`, `remix_ingredients`, `remix_clips`; GPU lease, safe scene export, magic-byte media ref validation & cloud spending cap in `src-tauri/src/studio/` | `src/store/studio*.test.ts`, `src/components/studio/*.test.tsx`, `src/components/studio/remix/{RemixView,RemixEdits}.test.tsx`, `src/components/MediaRunCard.test.tsx`, `src-tauri/src/studio/` tests, `crates/store/src/remix.rs` |
| **Voice, Books, Read Aloud, Dictation & Talk** | `src/components/voice/*` (`ReadDocument.tsx`, `Transcribe.tsx`, `VoiceFolderWarning.tsx`), `src/components/talk/*`, `src/components/MicButton.tsx`, `src/components/AudioChip.tsx`, `src/components/settings/VoiceSettings.tsx` | `src/store/voice.ts`, `src/store/books.ts`, `src/store/transcribe.ts`, `src/store/dictate.ts`, `src/store/readAloud.ts`, `src/store/talk.ts` | `src-tauri/src/voice/*` (`books.rs`, `book_export.rs`, `owner.rs`), `src-tauri/src/dictate/*` (`file.rs`, `subtitles.rs`, `quit.rs`), `src-tauri/src/mic_permission.rs`, `src-tauri/src/hotkey.rs` | `crates/voice`, `crates/runtime`, `crates/tools/src/chapters.rs` | SQLite `voice_models`, `voices`, `voice_clips`, `voice_books`, `voice_book_chapters`, `voice_book_parts`; loopback-only engine, explicit voice-cloning consent, recordings never touch disk | `src/store/voice.test.ts`, `src/store/talk*.test.ts`, `src/store/dictate.test.ts`, `src/components/settings/VoiceSettings.test.tsx` |
| **My Computers (Connect, CN3 Media & CN4 Memory)** | `src/components/connect/*`, `src/components/settings/MyComputers.tsx`, `src/components/SettingsDialog.tsx` | `src/store/connect.ts` | `src-tauri/src/connect/*` (`media_host.rs`, `memory.rs`) | `crates/connect` (`media.rs`, `rpc.rs`), `crates/runtime/src/llama/rpc.rs`, `src/lib/types/connect.ts` | Keychain identity/peer keys, `settings`; SPAKE2 pairing, QUIC/TLS 1.3 (`iroh`), blinded mDNS, opt-in relay, LAN-only loopback `ggml-rpc-server` (16 GiB symlink-safe cache), Read aloud over `ALPN_MEDIA` | `crates/connect/tests/{media,rpc}_loopback.rs`, `src-tauri/src/connect/` tests, `src/components/connect/Connect.test.tsx` |
| **Projects, Prompts & Library** | `src/components/ProjectDialog.tsx`, `src/components/settings/LibrarySettings.tsx`, `src/components/settings/SavedPrompts.tsx`, `src/components/SlashMenu.tsx`, `src/components/CommandPalette.tsx` | `src/store/projects.ts`, `src/store/app.ts`, `src/store/startPersona.ts` | `src-tauri/src/projects.rs`, `src-tauri/src/saved_prompts.rs`, `src-tauri/src/library/*` | `crates/store`, `crates/tools`, `src/lib/types/library.ts` | SQLite `projects`, `libraries`, `library_folders`, `library_docs`, `library_chunks`, `library_chunks_fts`; folder scope checks | `src/lib/library.wire.test.ts`, `src-tauri/src/library/` tests |
| **Browser, Computer, Search & Reverse** | `src/components/BrowserSettings.tsx`, `src/components/ComputerSettings.tsx`, `src/components/SearchSettings.tsx`, `src/components/settings/Reverse.tsx`, `src/components/composer/reverseWorkflows.ts` | `src/store/app.ts` | `src-tauri/src/browser_cmd.rs`, `src-tauri/src/computer_cmd.rs`, `src-tauri/src/search_cmd.rs`, `src-tauri/src/reverse_cmd.rs`, `src-tauri/src/reverse_drop.rs`, `src-tauri/src/overlay.rs` | `crates/browser`, `crates/computer`, `crates/search`, `crates/reverse` (`crates/reverse/src/guide.rs`) | Opt-in toggles in `settings`; always-ask/approval gates + `crates/net` + `crates/policy` | `crates/browser`, `crates/computer`, `crates/search`, `crates/reverse` |
| **Hands Free (v0.8.5+)** | `src/handsfree/HandsFreePill.tsx`, `src/handsfree/HandsFreeModelsTray.tsx`, `src/handsfree/useHandsFreeVoice.ts`, `src/handsfree/useHandsFreeSpeech.ts`, `src/handsfree/main.tsx`, `src/overlay/OverlayStage.tsx`, `src/components/settings/HandsFreeSettings.tsx`, `src/components/Sidebar.tsx`, `src/components/CommandPalette.tsx` | `src/store/handsfree.ts` | `src-tauri/src/handsfree/{mod,parser,prompt,window,loop_runner,commands,voice}.rs`, `src-tauri/src/overlay.rs`, `src-tauri/src/hotkey.rs`, `src-tauri/src/dictate/live.rs` | `crates/computer/src/server_handsfree.rs`, `crates/computer/src/image_ops.rs`, `crates/computer/src/profile.rs`, `src/lib/dictate/devices.ts`, `src/lib/types/handsfree.ts`, `src/lib/words/handsfree.ts` | Scoped capability `src-tauri/capabilities/handsfree.json`; mic-only policy in `windows.rs` + loopback avoidance in `src/lib/dictate/devices.ts`; `InputGuard`, self-app/pill refusal, sensitive-app confirmation, mouse-takeover auto-pause, Double-Esc + global Stop hotkey | `crates/computer/src/server_handsfree.rs`, `src-tauri/src/handsfree/tests.rs`, `src/handsfree/HandsFreePill.test.tsx`, `src/handsfree/useHandsFreeSpeech.test.ts`, `src/lib/dictate/devices.test.ts`, `src/overlay/OverlayStage.test.tsx`, `src/components/settings/HandsFreeSettings.test.tsx` |
| **Settings, Storage, Audit, Backup & Diagnostics** | `src/components/SettingsDialog.tsx`, `src/components/settings/{SettingsPage,parts}.tsx` and `src/components/settings/{icons,styles}.ts` (shared by every page), `src/components/settings/DiskSettings.tsx`, `src/components/settings/QuickAskSettings.tsx`, `src/components/settings/ScheduleSettings.tsx`, `src/components/settings/UsageStats.tsx` (Diagnostics: usage and speed by model), `src/components/BackupRestore.tsx`, `src/components/PermissionsSettings.tsx`, `src/components/NetworkContacts.tsx`, `src/components/AppNotices.tsx` | `src/store/app.ts` | `src-tauri/src/settings.rs`, `src-tauri/src/disk.rs`, `src-tauri/src/backup/*`, `src-tauri/src/daily_copy.rs`, `src-tauri/src/restore_rules.rs`, `src-tauri/src/diagnostics.rs`, `src-tauri/src/logging.rs`, `src-tauri/src/start_notice.rs`, `src-tauri/src/updates.rs`, `src-tauri/src/chat.rs` (`chat_usage_stats`) | `crates/store/src/restore_check.rs`, `crates/store/src/chat_usage.rs`, `crates/net` | SQLite `settings`, `audit_log_v2`, `audit_erase_ticket`; backup schema/trigger verification before restore; audit redaction on chat delete | `src/components/SettingsDialog.test.tsx`, `src/components/settings/DiskSettings.test.tsx`, `src/components/settings/UsageStats.test.tsx`, `crates/store/src/restore_check.rs`, `src-tauri/src/backup/` |

---

## 3. Task-Oriented Navigation

1. **Adding a feature:** Pick the owning domain in Section 2 → add types in `src-tauri/src/dto/*.rs` and `src/lib/types/*.rs` → implement logic in the matching `crates/*` crate and wire IPC in `src-tauri/src/<feature>.rs` + `src-tauri/src/lib.rs` (`generate_handler!`) → add typed wrapper in `src/lib/ipc.ts` → add UI copy in `src/lib/words/*.ts` → build React components and store actions → add unit tests + update `NAVIGATING_CODE.md` / `docs/architecture/`.
2. **Fixing a bug:** Locate the visible copy in `src/lib/words/*.ts` or component in `src/components/` → trace the `ipc.*` call in `src/lib/ipc.ts` → jump to the matching `#[tauri::command]` in `src-tauri/src/` → follow into `crates/*` → write a regression test before or alongside the fix.
3. **Changing the interface:** Edit shared tokens/animations in `src/styles.css` (mind `src/styles.test.ts` contrast and accessibility guards), primitives in `src/components/ui/`, domain copy in `src/lib/words/*.ts`, and feature views in `src/components/`. Verify visually with `npm run preview:serve`.
4. **Adding a model provider:** Add client/streaming adapter in `crates/agent/src/` (routing HTTP strictly through `crates/net`) → expose provider kind and validation in `src-tauri/src/providers.rs` and `src-tauri/src/model_options.rs` → wire Settings UI in `src/components/settings/Endpoints.tsx` and types in `src/lib/types/runtime.ts`.
5. **Modifying inference behavior:** Edit turn loop, request templates, prompt assembly, or compaction in `crates/agent/src/` (`turn/runner.rs`, `prompt.rs`) → edit local llama.cpp arguments, context sizing, or GPU offload in `crates/runtime/src/` and `src-tauri/src/load_settings.rs` / `src-tauri/src/runtime_manager.rs` / `src-tauri/src/turns.rs`.
6. **Implementing a new agent tool:** Implement the tool server/handler in `crates/tools/src/` (or dedicated crate) → classify risk, path/command rules, and default approval posture in `crates/policy/src/` → register in `src-tauri/src/toolset.rs` and `src-tauri/src/tool_catalog.rs` → add plain display label in `src/lib/words/chat.ts` (`TOOL_NAMES`).
7. **Modifying permission enforcement:** Update policy rules in `crates/policy/src/` (never in TypeScript!) → update per-chat grants / approval card clamping in `src-tauri/src/turns.rs` and `src-tauri/src/approvals.rs` → update audit logging in `crates/store` → verify with `cargo test -p policy` and `src-tauri/src/turns/tests.rs`.
8. **Changing database schemas:** Add a strictly forward-only migration step in `crates/store/src/schema.rs` → update actor methods in `crates/store/src/actor.rs` (and `restore_check.rs` if backup validation needs new tables/columns) → add migration round-trip tests preserving existing user databases → update `docs/architecture/DATABASE_SCHEMA.md`.
9. **Adding a model engine:** Add binary resolution, spawn arguments, and health probing in `crates/runtime/src/` (all spawns must go through `crates/runtime` per `scripts/check-spawn.sh`) → register pack/download metadata in `src-tauri/src/packs_cmd.rs` and `src-tauri/src/downloads.rs` → coordinate VRAM sharing in `src-tauri/src/gpu_lease.rs`.
10. **Modifying voice functionality:** Edit DSP/audio helpers in `crates/voice/src/`, local TTS/ASR engine lifecycle in `src-tauri/src/voice/*` and `src-tauri/src/dictate/*`, frontend stores in `src/store/{voice,dictate,readAloud,talk}.ts`, and UI in `src/components/voice/` + `src/components/talk/`. Keep loopback-only and consent guarantees intact (`scripts/docs_test.py`).
11. **Improving remote connectivity:** Edit protocol/pairing/tunneling/mDNS/relay in `crates/connect/src/` → edit Tauri host bridge and remote inference proxy in `src-tauri/src/connect/*` → edit frontend store `src/store/connect.ts` and UI `src/components/connect/*`.
12. **Adding Studio capabilities:** Add local model recipe/inspection in `crates/models/src/sd/` or cloud media adapter in `crates/agent/src/media/` → wire orchestration & GPU leasing in `src-tauri/src/studio/*` and `src-tauri/src/dto/studio_*.rs` → update `src/store/studio*.ts` and `src/components/studio/*`.
13. **Changing application settings:** Add setting key/default/validation in `src-tauri/src/settings.rs` (persisted in SQLite `settings` table) → expose typed DTO in `src-tauri/src/dto/` and `src/lib/types/` → add IPC getter/setter in `src/lib/ipc.ts` → add UI section in `src/components/SettingsDialog.tsx` and copy in `src/lib/words/settings.ts`.
14. **Adding automated tests:** Co-locate frontend unit tests beside components/stores (`*.test.ts(x)`, run with `npx vitest run <path>`), Rust unit tests in `#[cfg(test)] mod tests;` or `<module>/tests.rs` (`cargo test -p <crate>`), doc/architecture invariants in `scripts/docs_test.py` and `scripts/check_architecture_test.py`, and full-app flows in `e2e/`.

---

## 4. Cross-Subsystem Execution Paths

### Path A — Sending a Chat Message with Tool Approval
1. **User action:** Submits message in `src/components/Composer.tsx` (attachments parsed via `src/components/composer/attachments.ts`).
2. **State store:** `src/store/app.ts` creates/selects chat, opens a Tauri `Channel`, and invokes `ipc.sendMessage(...)` in `src/lib/ipc.ts`.
3. **IPC command:** `src-tauri/src/chat.rs` persists the user message in `crates/store` and starts `src-tauri/src/turns.rs::run`.
4. **Rust service & runtime:** `turns.rs` builds `HistoryMessage` via `turns/history.rs`, acquires local runtime (`runtime_manager.rs`) or cloud/remote client (`crates/agent`), and runs `crates/agent::turn::runner`.
5. **Tool & security gate:** When the model requests a tool call, `turns.rs` evaluates `crates/policy` → if approval is required, creates a Rust-generated random approval ID, emits an approval event to the main window, and awaits `resolve_approval`. Approved calls run via `crates/tools` or `crates/mcp-host` and write a row to `audit_log_v2`.
6. **Persistence & stream update:** Assistant text, reasoning, tool calls, and results stream back over `Channel` (`TurnStreamEvent`) → `src/store/app.ts` updates reactive state → `src/components/ChatView.tsx` and `src/components/MessageItem.tsx` render updates.

### Path B — Searching, Downloading, and Loading a Local Model
`src/components/ModelPicker.tsx` / `src/components/models/Browse.tsx` → `ipc.hfSearch` / `ipc.hfRepoFiles` → `src-tauri/src/hub.rs` → `crates/models` + `crates/net` → user starts download → `src/store/downloads.ts` → `src-tauri/src/downloads.rs` (checks free space in `downloads/disk.rs`, writes resumable files, persists progress in SQLite `downloads` + `models`, emits `download-progress`) → user selects model → `src-tauri/src/runtime_manager.rs` + `load_settings.rs` → `crates/runtime` spawns confined `llama-server` → emits `runtime-status` → `src/store/app.ts` + `RuntimeIndicator.tsx`.

### Path C — Local Studio Image/Video Generation & GPU Lease
`src/components/studio/Composer.tsx` → `src/store/studio.ts` → `src-tauri/src/studio/*` → checks `src-tauri/src/gpu_lease.rs` (pauses/unloads chat model if configured and VRAM is needed) → `crates/runtime` spawns `sd-cli` → persists outputs to SQLite `creation_runs` / `creation_outputs` and disk → emits progress events → `src/store/studioResults.ts` + `StudioGallery.tsx`.

---

## 5. Security-Sensitive Locations

> **CRITICAL:** Never bypass Rust backend validation, policy checks, or approval clamping from TypeScript or tool outputs.

| Boundary | Authoritative Files | Invariant |
| --- | --- | --- |
| **Permission & Sandbox Policy** | `crates/policy/src/*`, `src-tauri/src/permissions.rs` | All path confinement, command allow/deny rules, Allow-all restrictions, and Full-access boundaries are evaluated in Rust. |
| **Approval Resolution & Clamping** | `src-tauri/src/approvals.rs`, `src-tauri/src/turns.rs` | Approval IDs are random Rust tokens; `clamp_approval_for_card` prevents forged scope escalation (e.g. `allowInternetOnce` on non-internet cards). |
| **Single Network Client Boundary** | `crates/net/src/*`, `scripts/check-net.sh` | All outbound HTTP must route through `crates/net` so every host contact is logged in the in-memory ledger and respects proxy/offline rules. |
| **Process Spawn & Confinement** | `crates/runtime/src/*`, `scripts/check-spawn.sh` | Process spawning is restricted to sanctioned modules; macOS Seatbelt confinement applies to child tool/inference processes. |
| **Webview CSP & Navigation Guard** | `src-tauri/tauri.conf.json`, `src-tauri/src/webview_net.rs`, `src-tauri/src/navigation.rs` | Restricts webview navigation, outbound fetches, and script execution (`src/lib/trustedTypes.ts`). |
| **Prompt Injection & Tag Sanitization** | `crates/agent/src/prompt.rs` | Tool outputs, attachments, skills, and summaries are sanitized/defanged before entering model prompts. |
| **Secrets & Keychain Storage** | `crates/store/src/secrets.rs`, `src-tauri/src/providers.rs` | API keys and Connect identity keys are stored in OS keychain, never logged or returned in plaintext DTOs. |
| **SQLite Restore Verification** | `crates/store/src/restore_check.rs`, `src-tauri/src/restore_rules.rs` | Restored backup databases are inspected against schema/trigger/view tampering before replacing live data. |
| **Voice Loopback & Consent** | `src-tauri/src/voice/*`, `src-tauri/src/mic_permission.rs` | Local voice engines bind loopback only; voice cloning requires explicit recorded consent; audio never leaves the machine. |
| **Connect Crypto & Relay Opt-In** | `crates/connect/src/*`, `src-tauri/src/connect/*` | SPAKE2 pairing + QUIC/TLS 1.3 end-to-end encryption; relays are opt-in and never see plaintext prompts/replies. |

---

## 6. Testing Navigation

| Scope | Command | Location |
| --- | --- | --- |
| Frontend typecheck + lint | `npm run typecheck && npm run lint` | `tsconfig.json`, `eslint.config.*` |
| Frontend unit tests (all) | `npm test` | `src/**/*.test.ts(x)` |
| Single frontend test file | `npx vitest run src/components/ModelPicker.test.tsx` | Co-located with component/store/lib |
| Frontend production bundle | `npm run build` | Vite bundle (`dist/`) |
| Rust formatting & clippy | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings` | Workspace-wide |
| Rust crate unit tests | `cargo test -p <crate>` (e.g. `policy`, `store`, `tools`, `agent`, `models`, `connect`) | `crates/<crate>/src/` |
| Tauri host unit tests | `cargo test -p app --lib` (or filter e.g. `dto::`, `downloads::`, `turns::`) | `src-tauri/src/` |
| Network & spawn boundaries | `bash scripts/check-net.sh && bash scripts/check-spawn.sh` | `scripts/` |
| Docs truth & security invariants | `python3 -I scripts/docs_test.py` | `scripts/docs_test.py` (205 tests) |
| Architecture & index checks | `python3 -I scripts/check_architecture.py && python3 -I scripts/check_architecture_test.py` | `scripts/` |
| Regenerate machine index | `python3 -I scripts/gen_codebase_index.py` | `docs/architecture/codebase-index.json` |
| Mocked UI visual preview | `npm run preview:serve` | `e2e/preview/` |
| Full E2E Playwright suite | `npm run e2e` | `e2e/` |

---

## 7. Documentation Index

- **AI Agent Instructions:** [AGENTS.md](AGENTS.md), [src-tauri/AGENTS.md](src-tauri/AGENTS.md), [crates/AGENTS.md](crates/AGENTS.md), [src/AGENTS.md](src/AGENTS.md)
- **Structured Architecture Suite (`docs/architecture/`):**
  - [ARCHITECTURE.md](docs/architecture/ARCHITECTURE.md) — Subsystem catalog, crate layering, and architectural boundaries (complements root [ARCHITECTURE.md](ARCHITECTURE.md))
  - [FEATURE_MAP.md](docs/architecture/FEATURE_MAP.md) — Complete feature-to-module matrix with status and platform notes
  - [DEPENDENCIES.md](docs/architecture/DEPENDENCIES.md) — Internal crate DAG, frontend import layers, and forbidden dependencies
  - [DATA_FLOW.md](docs/architecture/DATA_FLOW.md) — End-to-end execution and event-streaming flows
  - [SECURITY.md](docs/architecture/SECURITY.md) — Security architecture index (complements root [SECURITY.md](SECURITY.md))
  - [TESTING.md](docs/architecture/TESTING.md) — Test pyramid, harnesses, CI jobs, and verification commands
  - [CONVENTIONS.md](docs/architecture/CONVENTIONS.md) — Module layout, facade/submodule patterns, naming, error handling, and copy rules
  - [UI_MAP.md](docs/architecture/UI_MAP.md) — Screens, dialogs, shared primitives, animations, and state ownership
  - [DESIGN.md](docs/architecture/DESIGN.md) — The look: tokens, surfaces, motion rules, the motion and drawing kit in `src/components/light/`
  - [IPC_MAP.md](docs/architecture/IPC_MAP.md) — Tauri command groups, event channels, and DTO serialization contracts
  - [DATABASE_SCHEMA.md](docs/architecture/DATABASE_SCHEMA.md) — SQLite WAL actor, tables, FTS5 indexes, and migration rules
  - [EXTENSION_GUIDE.md](docs/architecture/EXTENSION_GUIDE.md) — Step-by-step checklists for extending HarnessUI safely
  - [codebase-index.json](docs/architecture/codebase-index.json) — Auto-generated machine-readable repository index
- **Product & User Guides:** [README.md](README.md), [ARCHITECTURE.md](ARCHITECTURE.md), [SECURITY.md](SECURITY.md), [CHANGELOG.md](CHANGELOG.md), [docs/mcp-guide.md](docs/mcp-guide.md), [docs/skills-guide.md](docs/skills-guide.md), [docs/relay-guide.md](docs/relay-guide.md)
