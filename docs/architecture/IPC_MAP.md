# Tauri IPC & Event Contract Map

All frontend-to-backend calls pass through the single typed wrapper [src/lib/ipc.ts](../../src/lib/ipc.ts) and execute `#[tauri::command]` handlers registered in [src-tauri/src/lib.rs](../../src-tauri/src/lib.rs).
The exact live catalog of all **464 commands** is auto-extracted into [codebase-index.json](codebase-index.json).

## 1. Command Groups by Domain

| Domain | Rust Host Modules | Command Count | Representative Commands |
| --- | --- | ---: | --- |
| **Chat, Turns, Quick Ask, Schedules & Artifacts** | `chat.rs`, `turns.rs`, `attachments.rs`, `carry_over.rs`, `chat_fork.rs`, `chat_export.rs`, `chat_memory.rs`, `checkpoints.rs`, `pinned.rs`, `saved_prompts.rs`, `context_cmd.rs`, `mentions.rs`, `artifacts.rs`, `outputs.rs`, `task.rs`, `schedule.rs`, `quickask_cmd.rs` | 81 | `list_chats`, `create_chat`, `set_chat_archived`, `chat_usage_stats`, `fork_chat`, `send_message`, `undo_reply_changes`, `export_chat_html`, `list_artifacts`, `list_schedules`, `quickask_send` |
| **Hands Free (v0.8.5)** | `handsfree/commands.rs` | 27 | `handsfree_status`, `handsfree_open`, `handsfree_start_task`, `handsfree_steer`, `handsfree_pause`, `handsfree_resume`, `handsfree_next_guide`, `handsfree_stop`, `handsfree_confirm_action`, `handsfree_list_vision_models`, `handsfree_load_vision_model`, `handsfree_voice_start`, `handsfree_settings`, `handsfree_set_hotkey` |
| **Local Models, Hub & Runtime** | `models_cmd.rs`, `hub.rs`, `hub/{image_file,speedup_file}.rs`, `packs_cmd.rs`, `engine_speed.rs`, `evals/commands.rs`, `usage_cmd.rs` | 64 | `runtime_status`, `load_local_model`, `unload_model`, `offload_measure`, `hub_search`, `hub_repo`, `hardware_info`, `start_download`, `list_packs`, `usage_now` |
| **Providers & Local Share** | `providers.rs`, `share/mod.rs` | 10 | `list_providers`, `save_provider`, `test_provider`, `share_status`, `set_share_enabled` |
| **Tools, Permissions, MCP & Skills** | `approvals.rs`, `permissions.rs`, `tool_select.rs`, `toolset.rs`, `tools_refused.rs`, `mcp_cmd.rs`, `mcp_oauth.rs`, `mcp_prompts.rs`, `skills_cmd.rs`, `git_cmd.rs`, `outside_agent.rs`, `kill.rs` | 68 | `get_approval_mode`, `approve_folder`, `list_audit`, `list_mcp_servers`, `mcp_sign_in`, `list_skills`, `git_info`, `get_terminal_confinement`, `kill_command` |
| **Studio (Pictures, Video & Remix)** | `studio/{commands,engine_cmd,local_cmd,loras,remix,setup_cmd,upscalers}.rs` | 70 | `studio_models`, `studio_runs`, `studio_start_run`, `studio_add_media_ref`, `studio_remix_list_projects`, `studio_remix_export_scene`, `studio_engine_status`, `studio_local_search`, `studio_loras`, `studio_upscalers`, `studio_setup_plan` |
| **Voice & Dictation** | `voice/{commands,import,models,search,voices}.rs`, `dictate/commands.rs`, `hotkey.rs` | 62 | `voice_engine_status`, `voice_clip_start`, `voice_books`, `voice_folder_owner`, `voice_use_folder_here`, `dictate_status`, `dictate_transcribe_file`, `set_stop_hotkey` |
| **My Computers (Connect)** | `connect/commands.rs` | 20 | `connect_status`, `set_connect_sharing`, `connect_pair_open`, `set_connect_relay`, `connect_list_engines`, `connect_clear_rpc_cache` |
| **Projects & Library** | `projects.rs`, `library/{commands,folders,libraries,open}.rs` | 20 | `list_projects`, `create_project`, `library_status`, `library_add_folder`, `library_rescan` |
| **Specialist Tools** | `browser_cmd.rs`, `computer_cmd.rs`, `overlay.rs`, `search_cmd.rs`, `reverse_cmd.rs`, `reverse_drop.rs` | 28 | `browser_status`, `computer_status`, `test_clicks`, `get_search_settings`, `reverse_status`, `overlay_stop` |
| **Settings, Storage, Backup & System** | `commands.rs`, `disk.rs`, `backup/{format,restore,write}.rs`, `logging.rs`, `start_notice.rs`, `updates.rs`, `webview_net.rs` | 14 | `app_info`, `disk_overview`, `list_network_contacts`, `backup_overview`, `backup_create`, `backup_inspect`, `backup_restore`, `take_start_notices`, `check_for_update`, `open_logs_folder` |

## 2. Streaming Channels & Window Events

- **Tauri `Channel<TurnStreamEvent>`** (`src-tauri/src/turns.rs`): Per-turn ordered stream for text deltas, reasoning deltas, tool-call start/status/results, token usage, and final completion/error frames.
- **Window Events** (subscribed via `src/lib/listen.ts`):
  - `runtime-status` / `runtime-load-stage` — local inference engine lifecycle & load progress
  - `download-progress` — download group bytes, speed, ETA, and terminal state
  - `approval-needed` — pending tool approval card with Rust-generated random `approvalId`
  - `studio-*` — local/cloud Studio generation progress, outputs, and engine downloads
  - `voice-*` / `dictate-*` — TTS clip progress, live dictation partial/final transcripts
  - `connect-*` — LAN discovery updates, peer online/offline state, pairing events
  - `library-*` — background folder scan & chunk indexing progress

## 3. Wire DTO Organization

Rust DTOs live under [src-tauri/src/dto.rs](../../src-tauri/src/dto.rs) (facade) and its cohesive submodules:
- `src-tauri/src/dto/chat.rs` — chats, messages, tool calls, reply-change diffs
- `src-tauri/src/dto/runtime.rs` — runtime status, unload reasons, backends, devices, providers, load settings
- `src-tauri/src/dto/compare.rs` — compare runs, layer placement, offload previews
- `src-tauri/src/dto/studio_runs.rs` — Studio runs, outputs, ETAs, engine status
- `src-tauri/src/dto/studio_models.rs` — Studio hardware strip, licences, local recipes, LoRAs, setup plans
- `src-tauri/src/dto/tests.rs` — backwards-compatibility deserialization tests (0.0.4 / 0.0.5 / 0.4.1 JSON shapes)

Matching TypeScript definitions live under [src/lib/types.ts](../../src/lib/types.ts) → `src/lib/types/{common,chat,runtime,models,tools,connect,library}.ts`.
