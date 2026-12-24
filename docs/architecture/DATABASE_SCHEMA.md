# Database Schema & Persistence Architecture

All persistent structured state lives in a single SQLite database managed exclusively by **`crates/store`** (`crates/store/src/actor.rs` and `crates/store/src/schema.rs`).

## 1. Concurrency & Durability Model

- **Actor pattern (`crates/store/src/actor.rs`):** A dedicated background thread owns the `rusqlite::Connection` and processes typed request messages over an async channel, preventing SQLite lock contention on Tokio worker threads.
- **WAL mode & foreign keys:** Enabled on database open for safe concurrent reads and crash-resilient writes.
- **Secrets separation (`crates/store/src/secrets.rs`):** API keys, Git tokens, Hugging Face tokens, Search keys, and Connect keys are **never** stored in SQLite; they live in the operating system keychain.
- **Automatic backups & safe restore:**
  - `src-tauri/src/daily_copy.rs` creates upgrade/daily safety copies.
  - `src-tauri/src/backup/*` packages portable backups.
  - `crates/store/src/restore_check.rs` + `src-tauri/src/restore_rules.rs` validate restored SQLite files (rejecting rogue triggers, views, virtual tables, or non-app tables) before swapping them into place.

## 2. Production Tables (`crates/store/src/schema.rs`)

| Domain | Tables | Purpose |
| --- | --- | --- |
| **Chat & Branching** | `chats`, `messages`, `messages_fts` (FTS5), `summaries`, `attachments`, `pinned_instructions`, `projects`, `schedules`, `schedule_runs` | Conversation metadata, branching message tree (`parent_id` + `leaf_message_id`), full-text search index, compaction summaries, inline/file attachments, pinned instructions, project grouping, and scheduled task definitions & run history. |
| **Tools, Artifacts & Audit** | `tool_calls`, `tool_outputs`, `approved_folders`, `mcp_servers`, `mcp_tool_prefs`, `skills`, `artifacts`, `artifact_versions`, `sources`, `tasks`, `audit_log` (legacy), `audit_log_v2`, `audit_erase_ticket` | Tool execution records, offloaded large outputs, approved folder grants, external MCP configs & tool preferences, imported skills, versioned artifacts, web search citations, task checklists, tamper-resistant/chat-redacted audit trail, and audit retention/erasure tickets. |
| **Models, Downloads & Providers** | `models`, `downloads`, `providers`, `settings` | Installed GGUF model metadata & per-model settings, resumable download group/file rows, cloud/LAN provider endpoints, and key-value application settings. |
| **Studio (Local, Cloud & Remix)** | `creation_runs`, `creation_outputs`, `gen_models` (legacy), `gen_models_v4`, `gen_loras`, `gen_upscalers`, `license_acceptances`, `remix_projects`, `remix_ingredients`, `remix_clips` | Image/video run history, generated output paths/metadata, local Studio model recipes, installed LoRAs, ESRGAN upscalers, recorded upstream licence acceptances, and Studio Remix filmmaking projects, reusable ingredients, and SceneBuilder timeline clips (migration #16). |
| **Voice** | `voice_models`, `voices`, `voice_clips`, `voice_books`, `voice_book_chapters`, `voice_book_parts` | Installed local TTS/ASR models, consented custom/built-in voices, generated audio clips, and chaptered long-text audiobooks. |
| **Library ("Ask My Folder")** | `libraries`, `library_folders`, `library_docs`, `library_chunks`, `library_chunks_fts` (FTS5) | Named document libraries, watched folders, indexed document metadata/hashes, chunked text passages, and FTS5 passage retrieval index. |

## 3. Migration Rules

1. **Forward-only migrations:** `migrate_to_latest` in `crates/store/src/schema.rs` upgrades older databases in place without losing existing chats, models, settings, or audit history.
2. **Never destructively drop user data** during a migration; when evolving a table shape (e.g., `audit_log` → `audit_log_v2`, `gen_models` → `gen_models_v4`), copy existing rows forward inside a transaction.
3. **Update backup verification:** Whenever adding a table or virtual table in `schema.rs`, review `crates/store/src/restore_check.rs` and `src-tauri/src/restore_rules.rs` so legitimate backups restore cleanly while rejecting hostile schemas.
4. **Test migrations:** Add round-trip and upgrade tests in `crates/store` covering opening a previous-version database and migrating to the latest version.
