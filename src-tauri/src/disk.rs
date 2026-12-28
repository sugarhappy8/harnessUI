//! Settings → Models and disk (0.7.0 B19): one overview of every local model's disk use,
//! free space, last-used timestamp, shared files, outside-folder imports, and leftovers.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::dictate::engine::DictateEngine;
use crate::error::AppResult;
use crate::state::AppState;
use crate::voice::dto::EngineState;
use crate::voice::engine::VoiceEngine;

/// Maximum directory recursion depth (matches `hub::dir_size`).
const WALK_MAX_DEPTH: u32 = 6;

/// Which category a disk group belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiskKind {
    Chat,
    Pictures,
    Voice,
    Speech,
}

/// Complete overview returned by `disk_overview`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskOverviewDto {
    pub models_dir: String,
    pub free_bytes: Option<u64>,
    /// Total bytes of every regular file under `models_dir`, counted once.
    pub total_bytes: u64,
    /// Bytes under `models_dir` not referenced by any installed model (the library's too),
    /// LoRA, or upscaler.
    pub other_bytes: u64,
    /// Always four groups in order: chat, pictures, voice, speech.
    pub groups: Vec<DiskGroupDto>,
}

/// One category in the disk overview.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskGroupDto {
    pub kind: DiskKind,
    /// Deduplicated bytes of this group's files inside `models_dir`.
    pub bytes: u64,
    pub items: Vec<DiskItemDto>,
}

/// One model, LoRA, or upscaler row in a disk group.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskItemDto {
    /// Identifier passed to the owning section's remove command (chat: `i64` as text).
    pub id: String,
    /// Display name matching the owning section.
    pub name: String,
    /// Sum of this item's own files (shared files count in each item's row).
    pub size_bytes: u64,
    /// True when at least one file of this item is also used by another item.
    pub shared: bool,
    /// True when all of this item's existing files lie outside `models_dir`.
    pub outside: bool,
    /// Most recent use in Unix ms (`None` = never used or not recorded).
    pub last_used_at: Option<i64>,
    /// False for speech-to-text, LoRAs, and upscalers (no per-use timestamp recorded).
    pub last_use_recorded: bool,
    /// True when the model is currently loaded by its engine.
    pub in_use: bool,
    /// True for LoRA rows under `pictures`.
    pub lora: bool,
    /// True for ESRGAN upscaler rows under `pictures`.
    pub upscaler: bool,
}

/// Pure input item before canonical-path deduplication.
struct RawItem {
    group: DiskKind,
    id: String,
    name: String,
    files: Vec<PathBuf>,
    fallback_size: u64,
    last_used_at: Option<i64>,
    last_use_recorded: bool,
    in_use: bool,
    lora: bool,
    upscaler: bool,
}

fn canonical_or_self(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Walks `dir` up to `WALK_MAX_DEPTH`, returning `(canonical_path -> size_bytes)` for regular files.
fn walk_files(dir: &Path, depth: u32, out: &mut HashMap<PathBuf, u64>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let path = entry.path();
        if meta.is_file() {
            out.insert(canonical_or_self(&path), meta.len());
        } else if meta.is_dir() && !meta.file_type().is_symlink() {
            walk_files(&path, depth - 1, out);
        }
    }
}

/// Parses an RFC 3339 timestamp string (as stored in `voice_clips.created_at`) to Unix ms.
pub(crate) fn parse_voice_timestamp_ms(ts: &str) -> Option<i64> {
    ts.parse::<jiff::Timestamp>()
        .ok()
        .map(jiff::Timestamp::as_millisecond)
}

fn gen_model_files(m: &store::GenModel) -> Vec<PathBuf> {
    m.parts
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p.get("file")?.as_str())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// An upscaler's file on disk: its row names it relative to the models folder.
fn upscaler_file(models_dir: &Path, file: &str) -> PathBuf {
    // An absolute path replaces the folder when joined to it.
    models_dir.join(file)
}

/// Builds the full `DiskOverviewDto` from walked files and raw items (pure, testable).
/// `library_files` are in use by the library: no row shows them, and they are not leftovers.
fn build_overview(
    models_dir: &Path,
    free_bytes: Option<u64>,
    walked: &HashMap<PathBuf, u64>,
    raw_items: Vec<RawItem>,
    library_files: &[String],
) -> DiskOverviewDto {
    let canonical_root = canonical_or_self(models_dir);
    let total_bytes: u64 = walked.values().copied().sum();

    // Canonicalize each item's unique file set and count how many items reference each file.
    let mut file_ref_counts: HashMap<PathBuf, usize> = HashMap::new();
    let mut item_files: Vec<Vec<PathBuf>> = Vec::with_capacity(raw_items.len());
    for item in &raw_items {
        let mut seen = HashSet::new();
        let mut uniq = Vec::new();
        for f in &item.files {
            let c = canonical_or_self(f);
            if seen.insert(c.clone()) {
                *file_ref_counts.entry(c.clone()).or_insert(0) += 1;
                uniq.push(c);
            }
        }
        item_files.push(uniq);
    }

    let mut all_referenced_inside: HashSet<PathBuf> = HashSet::new();
    let mut group_inside: [HashSet<PathBuf>; 4] = Default::default();
    let mut group_items: [Vec<DiskItemDto>; 4] = Default::default();

    let kind_idx = |k: DiskKind| match k {
        DiskKind::Chat => 0,
        DiskKind::Pictures => 1,
        DiskKind::Voice => 2,
        DiskKind::Speech => 3,
    };

    for (item, files) in raw_items.into_iter().zip(item_files) {
        let idx = kind_idx(item.group);
        let mut measured_size = 0u64;
        let mut any_found = false;
        let mut any_inside = false;
        let mut shared = false;

        for f in &files {
            if file_ref_counts.get(f).copied().unwrap_or(0) > 1 {
                shared = true;
            }
            if let Some(&sz) = walked.get(f) {
                any_found = true;
                any_inside = true;
                measured_size = measured_size.saturating_add(sz);
                all_referenced_inside.insert(f.clone());
                group_inside[idx].insert(f.clone());
            } else if let Ok(meta) = std::fs::metadata(f)
                && meta.is_file()
            {
                any_found = true;
                measured_size = measured_size.saturating_add(meta.len());
                if f.starts_with(&canonical_root) {
                    any_inside = true;
                }
            } else if f.starts_with(&canonical_root) {
                any_inside = true;
            }
        }

        let size_bytes = if any_found {
            measured_size
        } else {
            item.fallback_size
        };
        let outside = !files.is_empty() && !any_inside;

        group_items[idx].push(DiskItemDto {
            id: item.id,
            name: item.name,
            size_bytes,
            shared,
            outside,
            last_used_at: item.last_used_at,
            last_use_recorded: item.last_use_recorded,
            in_use: item.in_use,
            lora: item.lora,
            upscaler: item.upscaler,
        });
    }

    all_referenced_inside.extend(
        library_files
            .iter()
            .map(|file| canonical_or_self(Path::new(file))),
    );
    let referenced_bytes: u64 = all_referenced_inside
        .iter()
        .filter_map(|p| walked.get(p).copied())
        .sum();
    let other_bytes = total_bytes.saturating_sub(referenced_bytes);

    let kinds = [
        DiskKind::Chat,
        DiskKind::Pictures,
        DiskKind::Voice,
        DiskKind::Speech,
    ];
    let groups = kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| {
            let bytes: u64 = group_inside[i]
                .iter()
                .filter_map(|p| walked.get(p).copied())
                .sum();
            let mut items = std::mem::take(&mut group_items[i]);
            items.sort_by(|a, b| {
                b.size_bytes
                    .cmp(&a.size_bytes)
                    .then_with(|| a.name.cmp(&b.name))
            });
            DiskGroupDto { kind, bytes, items }
        })
        .collect();

    DiskOverviewDto {
        models_dir: models_dir.display().to_string(),
        free_bytes,
        total_bytes,
        other_bytes,
        groups,
    }
}

/// Returns a complete deduplicated disk-usage breakdown across Chat, Studio, Voice, and Speech
/// models for Settings → Models and disk (0.7.0 B19).
#[tauri::command]
pub async fn disk_overview(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<DiskOverviewDto> {
    crate::commands::only_main_window(window.label())?;
    let models_dir = crate::hub::models_dir(&app).await;

    let runtime_status = state.runtime.status();
    let loaded_chat_path = matches!(
        runtime_status.state,
        crate::dto::RuntimeStateDto::Ready | crate::dto::RuntimeStateDto::Starting
    )
    .then_some(runtime_status.model_path)
    .flatten()
    .map(|p| canonical_or_self(Path::new(&p)));

    let loaded_voice_id = app.try_state::<Arc<VoiceEngine>>().and_then(|v| {
        let st = v.status();
        matches!(st.state, EngineState::Ready | EngineState::Starting)
            .then_some(st.model_id)
            .flatten()
    });
    let dictate_loaded = app
        .try_state::<Arc<DictateEngine>>()
        .is_some_and(|d| d.is_loaded());

    // Fetch store records + last-used timestamps.
    let chat_models = state.store.list_models().await?;
    let chat_last = state.store.chat_model_last_used().await?;
    let gen_models = state.store.list_gen_models().await?;
    let gen_last = state.store.gen_model_last_used().await?;
    let loras = state.store.list_gen_loras().await?;
    let upscalers = state.store.list_gen_upscalers().await?;
    let voice_models = state.store.voice_models().await?;
    let voice_last = state.store.voice_model_last_used().await?;
    let dictate_model = crate::dictate::models::recorded(&state.store).await?;

    let library_files = crate::library::models::library_model_paths(&state.store).await?;

    // Map canonical chat model paths to their latest assistant timestamp.
    let mut chat_last_canon: HashMap<PathBuf, i64> = HashMap::new();
    for (model_ref, ts) in &chat_last {
        if let Some(p) = model_ref.strip_prefix("local:") {
            let c = canonical_or_self(Path::new(p));
            chat_last_canon
                .entry(c)
                .and_modify(|cur| *cur = (*cur).max(*ts))
                .or_insert(*ts);
        }
    }

    let mut raw_items = Vec::new();

    for m in chat_models {
        let canon = canonical_or_self(Path::new(&m.path));
        let last_used_at = chat_last
            .get(&format!("local:{}", m.path))
            .copied()
            .or_else(|| chat_last_canon.get(&canon).copied());
        let in_use = loaded_chat_path.as_ref().is_some_and(|l| l == &canon);
        let name = m
            .repo
            .as_deref()
            .map(|r| format!("{r} · {}", m.file_name))
            .unwrap_or_else(|| m.file_name.clone());
        raw_items.push(RawItem {
            group: DiskKind::Chat,
            id: m.id.0.to_string(),
            name,
            files: crate::hub::files_used(&m),
            fallback_size: m.size_bytes,
            last_used_at,
            last_use_recorded: true,
            in_use,
            lora: false,
            upscaler: false,
        });
    }

    for gm in gen_models {
        let last_used_at = gen_last.get(&gm.id).copied();
        raw_items.push(RawItem {
            group: DiskKind::Pictures,
            id: gm.id.clone(),
            name: gm.name.clone(),
            files: gen_model_files(&gm),
            fallback_size: gm.size_bytes,
            last_used_at,
            last_use_recorded: true,
            in_use: false,
            lora: false,
            upscaler: false,
        });
    }

    for lora in loras {
        raw_items.push(RawItem {
            group: DiskKind::Pictures,
            id: lora.id,
            name: lora.name,
            files: vec![PathBuf::from(lora.file)],
            fallback_size: lora.size_bytes,
            last_used_at: None,
            last_use_recorded: false,
            in_use: false,
            lora: true,
            upscaler: false,
        });
    }

    for up in upscalers {
        raw_items.push(RawItem {
            group: DiskKind::Pictures,
            id: up.id,
            name: up.name,
            files: vec![upscaler_file(&models_dir, &up.file)],
            fallback_size: up.size_bytes,
            last_used_at: None,
            last_use_recorded: false,
            in_use: false,
            lora: false,
            upscaler: true,
        });
    }

    for vm in voice_models {
        let last_used_at = voice_last
            .get(&vm.id)
            .and_then(|s| parse_voice_timestamp_ms(s));
        let in_use = loaded_voice_id.as_deref() == Some(vm.id.as_str());
        let files = vec![
            crate::voice::engine::file_path(&models_dir, &vm.backbone),
            crate::voice::engine::file_path(&models_dir, &vm.mmproj),
        ];
        raw_items.push(RawItem {
            group: DiskKind::Voice,
            id: vm.id,
            name: vm.name,
            files,
            fallback_size: vm.size_bytes,
            last_used_at,
            last_use_recorded: true,
            in_use,
            lora: false,
            upscaler: false,
        });
    }

    if let Some(dm) = dictate_model {
        raw_items.push(RawItem {
            group: DiskKind::Speech,
            id: dm.catalog_id,
            name: dm.name,
            files: vec![
                PathBuf::from(&dm.backbone.path),
                PathBuf::from(&dm.mmproj.path),
            ],
            fallback_size: dm.backbone.size.saturating_add(dm.mmproj.size),
            last_used_at: None,
            last_use_recorded: false,
            in_use: dictate_loaded,
            lora: false,
            upscaler: false,
        });
    }

    let dir_for_walk = models_dir.clone();
    let overview = tauri::async_runtime::spawn_blocking(move || {
        let mut walked = HashMap::new();
        walk_files(&dir_for_walk, WALK_MAX_DEPTH, &mut walked);
        let free = reverse::diskspace::free_bytes(&dir_for_walk);
        build_overview(&dir_for_walk, free, &walked, raw_items, &library_files)
    })
    .await
    .map_err(|e| crate::error::AppError::internal(e.to_string()))?;

    Ok(overview)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_bytes(path: &Path, len: usize) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(path, vec![0u8; len]).unwrap();
    }

    fn walk(dir: &Path) -> HashMap<PathBuf, u64> {
        let mut out = HashMap::new();
        walk_files(dir, WALK_MAX_DEPTH, &mut out);
        out
    }

    #[test]
    fn a_shared_file_is_counted_once_in_the_total() {
        let tmp = tempfile::tempdir().unwrap();
        let enc = tmp.path().join("t5.gguf");
        let a = tmp.path().join("flux-a.gguf");
        let b = tmp.path().join("flux-b.gguf");
        write_bytes(&enc, 500);
        write_bytes(&a, 1000);
        write_bytes(&b, 1200);

        let walked = walk(tmp.path());
        let ov = build_overview(
            tmp.path(),
            Some(9999),
            &walked,
            vec![
                RawItem {
                    group: DiskKind::Pictures,
                    id: "a".into(),
                    name: "Flux A".into(),
                    files: vec![a, enc.clone()],
                    fallback_size: 1500,
                    last_used_at: Some(10),
                    last_use_recorded: true,
                    in_use: false,
                    lora: false,
                    upscaler: false,
                },
                RawItem {
                    group: DiskKind::Pictures,
                    id: "b".into(),
                    name: "Flux B".into(),
                    files: vec![b, enc],
                    fallback_size: 1700,
                    last_used_at: None,
                    last_use_recorded: true,
                    in_use: false,
                    lora: false,
                    upscaler: false,
                },
            ],
            &[],
        );

        assert_eq!(ov.total_bytes, 2700);
        assert_eq!(ov.other_bytes, 0);
        let pics = ov
            .groups
            .iter()
            .find(|g| g.kind == DiskKind::Pictures)
            .unwrap();
        assert_eq!(pics.bytes, 2700);
        assert!(pics.items.iter().all(|i| i.shared));
    }

    #[test]
    fn other_bytes_is_the_folder_less_the_models() {
        let tmp = tempfile::tempdir().unwrap();
        let model = tmp.path().join("chat.gguf");
        let partial = tmp.path().join("dl.partial");
        write_bytes(&model, 800);
        write_bytes(&partial, 300);

        let walked = walk(tmp.path());
        let ov = build_overview(
            tmp.path(),
            None,
            &walked,
            vec![RawItem {
                group: DiskKind::Chat,
                id: "1".into(),
                name: "chat.gguf".into(),
                files: vec![model],
                fallback_size: 800,
                last_used_at: None,
                last_use_recorded: true,
                in_use: false,
                lora: false,
                upscaler: false,
            }],
            &[],
        );

        assert_eq!(ov.total_bytes, 1100);
        assert_eq!(ov.other_bytes, 300);
    }

    /// The image file and the speed-up file of a chat model are named on its row
    /// (`hub::StoredSummary`), and count as its own.
    #[test]
    fn a_chat_models_image_and_speedup_files_are_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let model = tmp.path().join("m/vision.gguf");
        let image = tmp.path().join("shared/mmproj-vision.gguf");
        let speedup = tmp.path().join("m/mtp-vision.gguf");
        write_bytes(&model, 800);
        write_bytes(&image, 300);
        write_bytes(&speedup, 50);
        let row = store::ModelRecord {
            id: store::ModelId(1),
            path: model.display().to_string(),
            repo: None,
            file_name: "vision.gguf".into(),
            size_bytes: 800,
            sha256: None,
            gguf_summary: serde_json::json!({
                "projector": image,
                "downloadedSpeedup": speedup,
            }),
            added_at: 0,
            source: store::ModelSource::Import,
        };

        let ov = build_overview(
            tmp.path(),
            None,
            &walk(tmp.path()),
            vec![RawItem {
                group: DiskKind::Chat,
                id: "1".into(),
                name: "vision.gguf".into(),
                files: crate::hub::files_used(&row),
                fallback_size: 800,
                last_used_at: None,
                last_use_recorded: true,
                in_use: false,
                lora: false,
                upscaler: false,
            }],
            &[],
        );
        let chat = ov.groups.iter().find(|g| g.kind == DiskKind::Chat).unwrap();
        assert_eq!(chat.items[0].size_bytes, 1150);
        assert_eq!(ov.other_bytes, 0);
    }

    #[test]
    fn an_upscaler_is_found_in_the_models_folder_and_library_models_are_not_leftovers() {
        let tmp = tempfile::tempdir().unwrap();
        write_bytes(&tmp.path().join("@upscalers/x4.safetensors"), 60);
        let embed = tmp.path().join("library/embed.gguf");
        write_bytes(&embed, 300);
        write_bytes(&tmp.path().join("dl.partial"), 7);
        let elsewhere = tmp.path().join("other/x2.safetensors");
        assert_eq!(
            upscaler_file(tmp.path(), &elsewhere.to_string_lossy()),
            elsewhere
        );

        let ov = build_overview(
            tmp.path(),
            None,
            &walk(tmp.path()),
            vec![RawItem {
                group: DiskKind::Pictures,
                id: "up".into(),
                name: "x4".into(),
                files: vec![upscaler_file(tmp.path(), "@upscalers/x4.safetensors")],
                fallback_size: 60,
                last_used_at: None,
                last_use_recorded: false,
                in_use: false,
                lora: false,
                upscaler: true,
            }],
            &[embed.display().to_string()],
        );
        let pics = ov
            .groups
            .iter()
            .find(|g| g.kind == DiskKind::Pictures)
            .unwrap();
        assert_eq!(pics.bytes, 60);
        assert!(!pics.items[0].outside);
        assert_eq!(ov.other_bytes, 7);
    }

    #[test]
    fn a_model_outside_the_folder_is_not_in_the_total() {
        let models_dir = tempfile::tempdir().unwrap();
        let outside_dir = tempfile::tempdir().unwrap();
        let ext = outside_dir.path().join("imported.gguf");
        write_bytes(&ext, 1500);

        let walked = walk(models_dir.path());
        let ov = build_overview(
            models_dir.path(),
            None,
            &walked,
            vec![RawItem {
                group: DiskKind::Chat,
                id: "7".into(),
                name: "imported.gguf".into(),
                files: vec![ext],
                fallback_size: 1500,
                last_used_at: None,
                last_use_recorded: true,
                in_use: false,
                lora: false,
                upscaler: false,
            }],
            &[],
        );

        assert_eq!(ov.total_bytes, 0);
        let chat = ov.groups.iter().find(|g| g.kind == DiskKind::Chat).unwrap();
        assert_eq!(chat.bytes, 0);
        assert_eq!(chat.items.len(), 1);
        assert!(chat.items[0].outside);
        assert_eq!(chat.items[0].size_bytes, 1500);
    }

    #[test]
    fn speech_last_use_is_not_recorded_and_voice_times_parse() {
        assert_eq!(
            parse_voice_timestamp_ms("2026-12-10T08:00:00Z"),
            Some(1_796_889_600_000)
        );
        assert_eq!(parse_voice_timestamp_ms("not-a-time"), None);

        let tmp = tempfile::tempdir().unwrap();
        let walked = walk(tmp.path());
        let ov = build_overview(
            tmp.path(),
            None,
            &walked,
            vec![RawItem {
                group: DiskKind::Speech,
                id: "asr".into(),
                name: "Qwen3 ASR".into(),
                files: vec![],
                fallback_size: 100,
                last_used_at: None,
                last_use_recorded: false,
                in_use: true,
                lora: false,
                upscaler: false,
            }],
            &[],
        );
        let speech = ov
            .groups
            .iter()
            .find(|g| g.kind == DiskKind::Speech)
            .unwrap();
        assert!(!speech.items[0].last_use_recorded);
        assert!(speech.items[0].in_use);
    }

    #[test]
    fn an_empty_folder_gives_four_empty_groups() {
        let tmp = tempfile::tempdir().unwrap();
        let ov = build_overview(tmp.path(), Some(42), &HashMap::new(), vec![], &[]);
        assert_eq!(ov.groups.len(), 4);
        assert_eq!(ov.total_bytes, 0);
        assert_eq!(ov.other_bytes, 0);
        assert!(ov.groups.iter().all(|g| g.items.is_empty() && g.bytes == 0));
    }
}
