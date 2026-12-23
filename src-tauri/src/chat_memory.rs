//! Saved chat KV-cache snapshots on disk (0.7.0 D3.3–D3.5).
//!
//! Security & integrity invariants:
//! - Opt-in (`chatMemoryEnabled`, false by default; never in the webview `set_setting` allow-list).
//! - Snapshots live in `<app_local_data_dir>/chat-memory/`, outside any approved folder so the
//!   agent's path sandbox always refuses it.
//! - Filenames are computed solely by Rust as `c<chat_id>-<16 lower hex>.bin` from a SHA-256
//!   fingerprint of every layout-defining input (model filename + size, engine build, context,
//!   Save memory, device kind, speculation). Names read from disk are never passed to llama-server.
//! - Every snapshot records `{ file, bytes, sha256, tokens, savedAtMs }` in `chatMemory:<chat_id>`
//!   and is verified for exact byte length and SHA-256 before restore; tampered or mismatched files
//!   are deleted and never restored.
//! - Total disk usage is capped at 4 GiB (oldest first). Deleting a chat deletes its snapshot.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};

use crate::error::{AppError, AppResult};
use crate::state::{AppState, BusyKind};

/// Setting key storing whether saved chat KV snapshots are enabled (false by default).
pub const ENABLED_SETTING: &str = "chatMemoryEnabled";
/// Settings key prefix storing per-chat snapshot metadata (`chatMemory:<chat_id>`).
pub const RECORD_PREFIX: &str = "chatMemory:";
/// Directory inside `app_local_data_dir` holding snapshot `.bin` files.
pub const DIR_NAME: &str = "chat-memory";
/// Minimum prompt token count before a chat qualifies for on-disk KV saving.
pub const MIN_PROMPT_TOKENS: u64 = 4_096;
/// Minimum elapsed milliseconds between automatic saves of the same chat (1 minute).
pub const MIN_SAVE_INTERVAL_MS: i64 = 60_000;
/// Maximum total bytes kept in `<local_data>/chat-memory/` (4 GiB).
pub const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Everything that affects llama.cpp's KV cache binary layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotKey {
    pub model_name: String,
    pub model_size_bytes: u64,
    pub engine_build: String,
    pub ctx: u32,
    pub save_memory: bool,
    pub device_kind: String,
    pub speculation: String,
}

impl SnapshotKey {
    /// Deterministic 16-hex-character layout tag derived from SHA-256 of all fields.
    pub fn fingerprint16(&self) -> String {
        let mut h = Sha256::new();
        for part in [
            self.model_name.as_str(),
            &self.model_size_bytes.to_string(),
            self.engine_build.as_str(),
            &self.ctx.to_string(),
            if self.save_memory { "1" } else { "0" },
            self.device_kind.as_str(),
            self.speculation.as_str(),
        ] {
            h.update((part.len() as u64).to_le_bytes());
            h.update(part.as_bytes());
        }
        let digest = h.finalize();
        digest[..8].iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Computes the safe snapshot filename `c<chat_id>-<16hex>.bin`.
    pub fn filename(&self, chat_id: i64) -> String {
        format!("c{chat_id}-{}.bin", self.fingerprint16())
    }
}

/// Validates that `name` strictly matches `c<digits>-<16 lower hex>.bin` with no path separators.
pub fn is_valid_filename(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('c') else {
        return false;
    };
    let Some(body) = rest.strip_suffix(".bin") else {
        return false;
    };
    let Some((id_part, hex_part)) = body.split_once('-') else {
        return false;
    };
    !id_part.is_empty()
        && id_part.bytes().all(|b| b.is_ascii_digit())
        && hex_part.len() == 16
        && hex_part
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Metadata stored in `settings` under `chatMemory:<chat_id>`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ChatMemoryRecord {
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
    pub tokens: u64,
    pub saved_at_ms: i64,
}

/// Status DTO returned to Settings -> Local models.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMemoryStatusDto {
    pub enabled: bool,
    pub used_bytes: u64,
    pub snapshot_count: usize,
    pub max_bytes: u64,
}

/// In-memory coordination tracking the active loaded model's snapshot key, last restored chat,
/// and per-chat save throttle timestamps.
#[derive(Default)]
pub struct ChatMemoryState {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    load_gen: u64,
    active_key: Option<SnapshotKey>,
    last_restored: Option<(u64, i64)>,
    last_active_chat: Option<(i64, u64)>,
    last_saved_ms: HashMap<i64, i64>,
}

impl ChatMemoryState {
    /// Records the layout key of a newly loaded local model and resets single-restore tracking.
    pub fn on_model_loaded(&self, key: SnapshotKey) {
        if let Ok(mut g) = self.inner.lock() {
            g.load_gen = g.load_gen.wrapping_add(1);
            g.active_key = Some(key);
            g.last_restored = None;
            g.last_active_chat = None;
        }
    }

    /// Clears the active model key when the local model unloads.
    pub fn on_model_unloaded(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.active_key = None;
            g.last_restored = None;
            g.last_active_chat = None;
        }
    }

    /// Returns the most recently active chat and its prompt tokens, if any.
    pub fn last_active_chat(&self) -> Option<(i64, u64)> {
        self.inner.lock().ok().and_then(|g| g.last_active_chat)
    }

    /// Returns `(load_gen, active_key)` if a local model is currently loaded.
    fn current_key(&self) -> Option<(u64, SnapshotKey)> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.active_key.clone().map(|k| (g.load_gen, k)))
    }
}

/// Returns `<app_local_data_dir>/chat-memory`.
pub fn dir_for(app: &AppHandle) -> AppResult<PathBuf> {
    let base = app
        .path()
        .app_local_data_dir()
        .map_err(|e| AppError::internal(format!("could not locate app local data folder: {e}")))?;
    Ok(base.join(DIR_NAME))
}

/// Returns whether saved chat KV snapshots are enabled in settings.
pub async fn is_enabled(store: &store::Store) -> bool {
    store
        .get_setting::<bool>(ENABLED_SETTING)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// Returns the folder to pass to `--slot-save-path` when enabled, creating it if needed.
pub async fn slot_dir_if_enabled(app: &AppHandle, store: &store::Store) -> Option<PathBuf> {
    if !is_enabled(store).await {
        return None;
    }
    let dir = dir_for(app).ok()?;
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    Some(dir)
}

/// Computes lowercase hex SHA-256 and byte length of `path`.
pub fn hash_file(path: &Path) -> std::io::Result<(u64, String)> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        hasher.update(&buf[..n]);
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((total, hex))
}

/// Verifies a snapshot file against its stored record before restore.
pub fn verify_snapshot_file(
    dir: &Path,
    expected_filename: &str,
    record: &ChatMemoryRecord,
) -> bool {
    if record.file != expected_filename || !is_valid_filename(&record.file) {
        return false;
    }
    let path = dir.join(&record.file);
    let Ok((bytes, sha256)) = hash_file(&path) else {
        return false;
    };
    bytes == record.bytes && sha256 == record.sha256
}

fn record_key(chat_id: i64) -> String {
    format!("{RECORD_PREFIX}{chat_id}")
}

/// Sums total bytes and snapshot count across all valid `.bin` files in `dir`.
fn measure_dir(dir: &Path) -> (u64, usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut bytes = 0u64;
    let mut count = 0usize;
    for entry in rd.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !is_valid_filename(&name) {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            bytes = bytes.saturating_add(meta.len());
            count += 1;
        }
    }
    (bytes, count)
}

/// Enforces `max_bytes` across `chatMemory:*` records, deleting oldest snapshots first.
pub async fn enforce_cap(dir: &Path, store: &store::Store, max_bytes: u64) -> AppResult<()> {
    let rows = store.settings_with_prefix(RECORD_PREFIX).await?;
    let mut entries: Vec<(String, ChatMemoryRecord)> = Vec::new();
    let mut total = 0u64;
    for (key, val) in rows {
        let Ok(rec) = serde_json::from_value::<ChatMemoryRecord>(val) else {
            let _ = store.delete_setting(&key).await;
            continue;
        };
        if !is_valid_filename(&rec.file) || !dir.join(&rec.file).is_file() {
            let _ = store.delete_setting(&key).await;
            continue;
        }
        total = total.saturating_add(rec.bytes);
        entries.push((key, rec));
    }
    if total <= max_bytes {
        return Ok(());
    }
    // Evict oldest first.
    entries.sort_by_key(|(_, rec)| rec.saved_at_ms);
    for (key, rec) in entries {
        if total <= max_bytes {
            break;
        }
        let _ = std::fs::remove_file(dir.join(&rec.file));
        let _ = store.delete_setting(&key).await;
        total = total.saturating_sub(rec.bytes);
    }
    Ok(())
}

/// Calls llama-server's loopback `/slots/0?action=<save|restore>` with the per-launch key.
async fn call_slot_action(
    base_url: &str,
    api_key: &str,
    action: &str,
    filename: &str,
) -> Result<(), String> {
    if !is_valid_filename(filename) {
        return Err("invalid snapshot filename".to_string());
    }
    let client = net::loopback()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let url = format!("{}/slots/0?action={action}", base_url.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .header("authorization", format!("Bearer {api_key}"))
        .json(&serde_json::json!({ "filename": filename }))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("slot {action} returned HTTP {}", resp.status()));
    }
    Ok(())
}

/// Restores a verified KV snapshot for `chat_id` once after a model load or chat switch.
pub async fn restore_if_ready(app: &AppHandle, state: &AppState, chat_id: i64) {
    let Some(mem) = app.try_state::<ChatMemoryState>() else {
        return;
    };
    if !is_enabled(&state.store).await {
        return;
    }
    let Some((load_gen, key)) = mem.current_key() else {
        return;
    };
    {
        let Ok(mut g) = mem.inner.lock() else {
            return;
        };
        if g.last_restored == Some((load_gen, chat_id)) {
            return;
        }
        g.last_restored = Some((load_gen, chat_id));
    }
    let Ok(dir) = dir_for(app) else {
        return;
    };
    let expected = key.filename(chat_id);
    let rec_key = record_key(chat_id);
    let Ok(Some(record)) = state.store.get_setting::<ChatMemoryRecord>(&rec_key).await else {
        return;
    };
    if !verify_snapshot_file(&dir, &expected, &record) {
        // Delete tampered or stale file and clear record so it is never restored.
        if is_valid_filename(&record.file) {
            let _ = std::fs::remove_file(dir.join(&record.file));
        }
        let _ = state.store.delete_setting(&rec_key).await;
        return;
    }
    let Some((base_url, api_key, _, _)) = state.runtime.endpoint().await else {
        return;
    };
    let _busy = state.model_busy.hold(BusyKind::ModelCheck);
    if let Err(err) = call_slot_action(&base_url, &api_key, "restore", &expected).await {
        tracing::debug!("chat memory restore skipped for chat {chat_id}: {err}");
    }
}

/// Saves a chat's KV snapshot after a reply (>4,096 prompt tokens, throttled to 1/min unless `force`).
pub async fn save_if_eligible(
    app: &AppHandle,
    state: &AppState,
    chat_id: i64,
    prompt_tokens: u64,
    force: bool,
) {
    let Some(mem) = app.try_state::<ChatMemoryState>() else {
        return;
    };
    if prompt_tokens < MIN_PROMPT_TOKENS || !is_enabled(&state.store).await {
        return;
    }
    let Some((_, key)) = mem.current_key() else {
        return;
    };
    let now_ms = jiff::Timestamp::now().as_millisecond();
    {
        let Ok(mut g) = mem.inner.lock() else {
            return;
        };
        g.last_active_chat = Some((chat_id, prompt_tokens));
        if !force
            && let Some(&prev) = g.last_saved_ms.get(&chat_id)
            && now_ms.saturating_sub(prev) < MIN_SAVE_INTERVAL_MS
        {
            return;
        }
        g.last_saved_ms.insert(chat_id, now_ms);
    }
    let Ok(dir) = dir_for(app) else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Some((base_url, api_key, _, _)) = state.runtime.endpoint().await else {
        return;
    };
    let filename = key.filename(chat_id);
    let _busy = state.model_busy.hold(BusyKind::ModelCheck);
    if let Err(err) = call_slot_action(&base_url, &api_key, "save", &filename).await {
        tracing::debug!("chat memory save skipped for chat {chat_id}: {err}");
        return;
    }
    let path = dir.join(&filename);
    let Ok((bytes, sha256)) = hash_file(&path) else {
        return;
    };
    let rec_key = record_key(chat_id);
    // Remove an older file for the same chat if its fingerprint changed.
    if let Ok(Some(old)) = state.store.get_setting::<ChatMemoryRecord>(&rec_key).await
        && old.file != filename
        && is_valid_filename(&old.file)
    {
        let _ = std::fs::remove_file(dir.join(&old.file));
    }
    let record = ChatMemoryRecord {
        file: filename,
        bytes,
        sha256,
        tokens: prompt_tokens,
        saved_at_ms: now_ms,
    };
    let _ = state.store.set_setting(&rec_key, &record).await;
    let _ = enforce_cap(&dir, &state.store, MAX_TOTAL_BYTES).await;
}

/// Saves the currently active long chat (if any) before an unload or shutdown.
pub async fn save_active_before_unload(app: &AppHandle, state: &AppState) {
    let Some(mem) = app.try_state::<ChatMemoryState>() else {
        return;
    };
    if let Some((chat_id, tokens)) = mem.last_active_chat() {
        save_if_eligible(app, state, chat_id, tokens, true).await;
    }
}

/// Removes the saved KV snapshot for `chat_id` when that chat is deleted.
pub async fn delete_chat_snapshot(app: &AppHandle, store: &store::Store, chat_id: i64) {
    let rec_key = record_key(chat_id);
    if let Ok(Some(rec)) = store.get_setting::<ChatMemoryRecord>(&rec_key).await
        && let Ok(dir) = dir_for(app)
        && is_valid_filename(&rec.file)
    {
        let _ = std::fs::remove_file(dir.join(&rec.file));
    }
    let _ = store.delete_setting(&rec_key).await;
    if let Some(mem) = app.try_state::<ChatMemoryState>()
        && let Ok(mut g) = mem.inner.lock()
    {
        g.last_saved_ms.remove(&chat_id);
        if g.last_active_chat.is_some_and(|(id, _)| id == chat_id) {
            g.last_active_chat = None;
        }
    }
}

async fn current_status(app: &AppHandle, store: &store::Store) -> AppResult<ChatMemoryStatusDto> {
    let enabled = is_enabled(store).await;
    let dir = dir_for(app)?;
    let (used_bytes, snapshot_count) = measure_dir(&dir);
    Ok(ChatMemoryStatusDto {
        enabled,
        used_bytes,
        snapshot_count,
        max_bytes: MAX_TOTAL_BYTES,
    })
}

#[tauri::command]
pub async fn chat_memory_status(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ChatMemoryStatusDto> {
    crate::commands::only_main_window(window.label())?;
    current_status(&app, &state.store).await
}

#[tauri::command]
pub async fn set_chat_memory_enabled(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppResult<ChatMemoryStatusDto> {
    crate::commands::only_main_window(window.label())?;
    state.store.set_setting(ENABLED_SETTING, &enabled).await?;
    current_status(&app, &state.store).await
}

#[tauri::command]
pub async fn clear_chat_memory(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ChatMemoryStatusDto> {
    crate::commands::only_main_window(window.label())?;
    let dir = dir_for(&app)?;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name();
            if is_valid_filename(&name.to_string_lossy()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    if let Ok(rows) = state.store.settings_with_prefix(RECORD_PREFIX).await {
        for (key, _) in rows {
            let _ = state.store.delete_setting(&key).await;
        }
    }
    if let Some(mem) = app.try_state::<ChatMemoryState>()
        && let Ok(mut g) = mem.inner.lock()
    {
        g.last_saved_ms.clear();
        g.last_restored = None;
    }
    current_status(&app, &state.store).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_key() -> SnapshotKey {
        SnapshotKey {
            model_name: "qwen3-8b-q4_k_m.gguf".into(),
            model_size_bytes: 5_000_000_000,
            engine_build: "b12977".into(),
            ctx: 16384,
            save_memory: false,
            device_kind: "metal".into(),
            speculation: "none".into(),
        }
    }

    #[test]
    fn filename_validation_rejects_traversal_and_accepts_generated_names() {
        let name = sample_key().filename(42);
        assert!(is_valid_filename(&name), "{name}");
        assert!(!is_valid_filename("../c42-0123456789abcdef.bin"));
        assert!(!is_valid_filename("c42-0123456789ABCDEF.bin"));
        assert!(!is_valid_filename("c42-0123.bin"));
        assert!(!is_valid_filename("other.bin"));
    }

    #[test]
    fn fingerprint_changes_for_every_layout_field() {
        let base = sample_key();
        let base_tag = base.fingerprint16();
        let mut variants = vec![
            SnapshotKey {
                model_name: "other.gguf".into(),
                ..base.clone()
            },
            SnapshotKey {
                model_size_bytes: 5_000_000_001,
                ..base.clone()
            },
            SnapshotKey {
                engine_build: "b13000".into(),
                ..base.clone()
            },
            SnapshotKey {
                ctx: 32768,
                ..base.clone()
            },
            SnapshotKey {
                save_memory: true,
                ..base.clone()
            },
            SnapshotKey {
                device_kind: "vulkan".into(),
                ..base.clone()
            },
            SnapshotKey {
                speculation: "ngram".into(),
                ..base.clone()
            },
        ];
        for v in variants.drain(..) {
            assert_ne!(v.fingerprint16(), base_tag);
        }
    }

    #[test]
    fn verify_snapshot_rejects_tampered_file() {
        let dir = std::env::temp_dir().join(format!("cm-tamper-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let name = sample_key().filename(7);
        let path = dir.join(&name);
        std::fs::write(&path, b"genuine kv bytes").unwrap();
        let (bytes, sha256) = hash_file(&path).unwrap();
        let rec = ChatMemoryRecord {
            file: name.clone(),
            bytes,
            sha256,
            tokens: 5000,
            saved_at_ms: 1000,
        };
        assert!(verify_snapshot_file(&dir, &name, &rec));

        // Tamper 1 byte -> must fail verification.
        std::fs::write(&path, b"tampered kv byte").unwrap();
        assert!(!verify_snapshot_file(&dir, &name, &rec));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn enforce_cap_evicts_oldest_snapshots_first() {
        let dir = std::env::temp_dir().join(format!("cm-cap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = store::Store::open_in_memory().unwrap();
        let key = sample_key();

        for (chat_id, ts) in [(1i64, 100i64), (2, 200), (3, 300)] {
            let fname = key.filename(chat_id);
            let path = dir.join(&fname);
            std::fs::write(&path, vec![chat_id as u8; 100]).unwrap();
            let (bytes, sha256) = hash_file(&path).unwrap();
            let rec = ChatMemoryRecord {
                file: fname,
                bytes,
                sha256,
                tokens: 5000,
                saved_at_ms: ts,
            };
            store.set_setting(&record_key(chat_id), &rec).await.unwrap();
        }

        // Cap at 200 bytes -> chat 1 (oldest) must be evicted; chats 2 and 3 remain.
        enforce_cap(&dir, &store, 200).await.unwrap();
        assert!(!dir.join(key.filename(1)).exists());
        assert!(dir.join(key.filename(2)).exists());
        assert!(dir.join(key.filename(3)).exists());
        assert!(
            store
                .get_setting::<ChatMemoryRecord>(&record_key(1))
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .get_setting::<ChatMemoryRecord>(&record_key(2))
                .await
                .unwrap()
                .is_some()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
