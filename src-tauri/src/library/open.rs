//! Opening/revealing cited library files and downloading/removing library models (0.6.5 C1.6d):
//! `library_open_file`, `library_show_in_folder`, `library_model_download`, `library_model_remove`.
//!
//! Security: no path ever comes from the webview. `library_open_file` and
//! `library_show_in_folder` look up `(chat_id, n)` in `sources`, verify it is a library source
//! whose document still sits inside a current library folder via `PathSandbox` with one of the
//! four supported extensions, and only then invoke `tauri_plugin_opener`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use policy::path::{Flavor, PathSandbox, RealFs, volume_case};
use store::{ChatId, SourceKind};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use super::commands::LibraryRuntime;
use super::models::{self, ModelWhich};
use super::read::doc_kind_for;
use crate::commands::only_main_window;
use crate::downloads::DownloadManager;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Parses `doc_id` from a library source URL `library:<doc_id>#<ordinal>`.
fn parse_library_doc_id(url: &str) -> Option<i64> {
    let rest = url.strip_prefix("library:")?;
    let id_str = rest.split('#').next()?;
    id_str.parse::<i64>().ok()
}

/// Resolves and verifies the on-disk path for library source `(chat_id, n)`.
/// Refuses web sources, missing documents, paths outside current library folders, symlinks
/// escaping the sandbox, and unsupported file extensions (T5).
pub(crate) async fn resolve_openable_source_file(
    store: &store::Store,
    forbidden: &[PathBuf],
    chat_id: i64,
    n: u32,
) -> AppResult<PathBuf> {
    let source = store
        .get_source(ChatId(chat_id), n)
        .await?
        .ok_or_else(|| AppError::not_found("source"))?;
    if source.kind != SourceKind::Library {
        return Err(AppError::bad_request(
            "Only library sources can be opened as local files.",
        ));
    }

    // Look up doc_id via stored chunk_id first, falling back to `library:<doc_id>#<ordinal>`.
    let doc_id = if let Some(cid) = source.chunk_id
        && let Some(chunk) = store.get_library_chunk(cid).await?
    {
        chunk.doc_id
    } else {
        parse_library_doc_id(&source.url).ok_or_else(|| AppError::not_found("library file"))?
    };

    let loc = store.library_doc_location(doc_id).await?.ok_or_else(|| {
        AppError::bad_request("That file is no longer in any of your library folders.")
    })?;

    // Re-verify the folder is still a registered library folder.
    let all_folders = store.all_library_folders().await?;
    let roots: Vec<PathBuf> = all_folders
        .iter()
        .filter(|f| f.library_id == loc.library_id)
        .map(|f| PathBuf::from(&f.path))
        .collect();
    if !all_folders.iter().any(|f| f.id == loc.folder_id) {
        return Err(AppError::bad_request(
            "That folder is no longer in your library.",
        ));
    }

    let mut candidate = PathBuf::from(&loc.folder_path);
    for seg in loc.rel_path.split('/').filter(|s| !s.is_empty()) {
        if seg == "." || seg == ".." {
            return Err(AppError::bad_request("That file path is invalid."));
        }
        candidate.push(seg);
    }

    let meta = std::fs::symlink_metadata(&candidate)
        .map_err(|_| AppError::bad_request("That file could not be found on this computer."))?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err(AppError::bad_request(
            "That path is not a regular file inside your library.",
        ));
    }

    let approved: Vec<String> = roots
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let forb: Vec<String> = forbidden
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let (sandbox, _skipped) = PathSandbox::new(Flavor::native(), &approved, &forb, &RealFs, &|p| {
        volume_case(p)
    });
    let cand_str = candidate
        .to_str()
        .ok_or_else(|| AppError::bad_request("That file path is invalid."))?;
    let checked = sandbox.check(cand_str, None, &RealFs).map_err(|_| {
        AppError::bad_request("That file is no longer inside a current library folder.")
    })?;
    if !checked.exists {
        return Err(AppError::bad_request(
            "That file could not be found on this computer.",
        ));
    }
    sandbox.recheck(&checked, &RealFs).map_err(|_| {
        AppError::bad_request("That file is no longer inside a current library folder.")
    })?;
    let safe_path = PathBuf::from(checked.canonical);

    if doc_kind_for(&safe_path).is_none() {
        return Err(AppError::bad_request(
            "Only PDF, Word (.docx), Markdown, and text files can be opened from the library.",
        ));
    }
    Ok(safe_path)
}

/// Opens the cited library source `(chat_id, n)` in the system default application.
#[tauri::command]
pub async fn library_open_file(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    n: u32,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let forbidden: Vec<PathBuf> = crate::permissions::forbidden_for_tools(&app)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let path = resolve_openable_source_file(&state.store, &forbidden, chat_id, n).await?;
    app.opener()
        .open_path(path.display().to_string(), None::<&str>)
        .map_err(|e| AppError::internal(e.to_string()))
}

/// Reveals the cited library source `(chat_id, n)` in Finder / Explorer / file manager.
#[tauri::command]
pub async fn library_show_in_folder(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    n: u32,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let forbidden: Vec<PathBuf> = crate::permissions::forbidden_for_tools(&app)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let path = resolve_openable_source_file(&state.store, &forbidden, chat_id, n).await?;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| AppError::internal(e.to_string()))
}

/// Starts downloading the catalog's offered library embedding or reranker model, after checking
/// available disk space. Returns the download group id.
#[tauri::command]
pub async fn library_model_download(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    which: String,
) -> AppResult<String> {
    only_main_window(window.label())?;
    let kind = ModelWhich::parse(&which)
        .ok_or_else(|| AppError::bad_request("which must be \"embed\" or \"rerank\"."))?;
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    crate::voice::models::make_models_dir(&models_dir).await?;
    let used = crate::voice::models::files_in_use(&state.store, &models_dir).await?;

    let (meta, files) = match kind {
        ModelWhich::Embed => {
            let entry = models::offered_embed(&catalog)
                .ok_or_else(|| AppError::not_found("library embedding model"))?;
            models::plan_single_download(
                &entry.repo,
                &entry.revision,
                &entry.name,
                &entry.file,
                &models_dir,
                &used,
            )?
        }
        ModelWhich::Rerank => {
            let entry = models::offered_reranker(&catalog)
                .ok_or_else(|| AppError::not_found("library reranker model"))?;
            models::plan_single_download(
                &entry.repo,
                &entry.revision,
                &entry.name,
                &entry.file,
                &models_dir,
                &used,
            )?
        }
    };

    let remaining = crate::dictate::models::remaining_bytes(&files);
    if reverse::diskspace::free_bytes(&models_dir).is_some_and(|free| remaining > free) {
        return Err(crate::studio::errors::disk_too_small(remaining));
    }
    let downloads = app.state::<Arc<DownloadManager>>().inner().clone();
    downloads.start(&app, meta, files).await
}

/// Stops the matching library engine and removes its downloaded model file and setting.
#[tauri::command]
pub async fn library_model_remove(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
    which: String,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let kind = ModelWhich::parse(&which)
        .ok_or_else(|| AppError::bad_request("which must be \"embed\" or \"rerank\"."))?;
    let engine = match kind {
        ModelWhich::Embed => &runtime.engines.embed,
        ModelWhich::Rerank => &runtime.engines.rerank,
    };
    // Held until the file is gone, so the indexing queue does not open it again.
    let held = engine.hold_starts();
    engine.stop().await;
    let catalog = crate::hub::current_catalog(&app).await;
    let models_dir = crate::hub::models_dir(&app).await;
    let removed = models::remove_installed(&state.store, &models_dir, &catalog, kind).await;
    drop(held);
    // Also when the file could not be removed: the queue stopped with the engine.
    runtime.queue.wake();
    removed
}

/// Keeps `Path` referenced cleanly.
#[allow(dead_code)]
fn _is_allowed_ext(path: &Path) -> bool {
    doc_kind_for(path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use store::{DEFAULT_LIBRARY_ID, LibraryDocKind, NewLibraryChunk, NewSource};
    use tempfile::TempDir;

    #[tokio::test]
    async fn library_open_file_refuses_a_path_no_longer_in_a_library_folder() {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("docs");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("report.txt");
        std::fs::write(&file, "hello").unwrap();

        let store = store::Store::open_in_memory().unwrap();
        let chat_id = store.create_chat(store::NewChat::default()).await.unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, folder.display().to_string())
            .await
            .unwrap();
        let (doc_id, _) = store
            .upsert_library_doc(f.id, "report.txt".into(), LibraryDocKind::Txt, 5, 1, false)
            .await
            .unwrap();
        store
            .replace_library_chunks(
                doc_id,
                vec![NewLibraryChunk {
                    ordinal: 0,
                    page: None,
                    text: "hello".into(),
                    vector: vec![0; 36],
                }],
                5,
                1,
            )
            .await
            .unwrap();
        let srcs = store
            .record_sources(
                chat_id,
                "hello".into(),
                vec![NewSource {
                    url: format!("library:{doc_id}#0"),
                    title: "report.txt".into(),
                    site: "docs".into(),
                    excerpt: "hello".into(),
                    kind: SourceKind::Library,
                    chunk_id: None,
                    ..NewSource::default()
                }],
            )
            .await
            .unwrap();

        // While folder is registered, resolves cleanly.
        let resolved = resolve_openable_source_file(&store, &[], chat_id.0, srcs[0].n)
            .await
            .expect("resolves");
        assert_eq!(resolved, dunce::canonicalize(&file).unwrap());

        // Once folder is removed from the library, opening is refused.
        store.remove_library_folder(f.id).await.unwrap();
        assert!(
            resolve_openable_source_file(&store, &[], chat_id.0, srcs[0].n)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn open_file_refuses_another_kind_of_file() {
        let dir = TempDir::new().unwrap();
        let folder = dir.path().join("docs");
        std::fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("run.sh");
        std::fs::write(&exe, "#!/bin/sh\necho hi").unwrap();

        let store = store::Store::open_in_memory().unwrap();
        let chat_id = store.create_chat(store::NewChat::default()).await.unwrap();
        let f = store
            .add_library_folder(DEFAULT_LIBRARY_ID, folder.display().to_string())
            .await
            .unwrap();
        let (doc_id, _) = store
            .upsert_library_doc(f.id, "run.sh".into(), LibraryDocKind::Txt, 16, 1, false)
            .await
            .unwrap();
        let srcs = store
            .record_sources(
                chat_id,
                "run".into(),
                vec![NewSource {
                    url: format!("library:{doc_id}#0"),
                    title: "run.sh".into(),
                    site: "docs".into(),
                    excerpt: "hi".into(),
                    kind: SourceKind::Library,
                    ..NewSource::default()
                }],
            )
            .await
            .unwrap();
        assert!(
            resolve_openable_source_file(&store, &[], chat_id.0, srcs[0].n)
                .await
                .is_err()
        );
    }

    #[test]
    fn library_open_and_model_commands_are_wired_and_main_window_only() {
        let src = include_str!("open.rs");
        let commands_list = include_str!("../../commands.list");
        let main_cap = include_str!("../../capabilities/main.json");
        let lib_rs = include_str!("../lib.rs");

        for cmd in [
            "library_open_file",
            "library_show_in_folder",
            "library_model_download",
            "library_model_remove",
        ] {
            assert!(
                commands_list.lines().any(|l| l.trim() == cmd),
                "{cmd} missing from commands.list"
            );
            assert!(
                main_cap.contains(&format!("\"allow-{}\"", cmd.replace('_', "-"))),
                "{cmd} missing from capabilities/main.json"
            );
            assert!(
                lib_rs.contains(&format!("library::open::{cmd}")),
                "{cmd} missing from generate_handler!"
            );
            let fn_pos = src
                .find(&format!("pub async fn {cmd}"))
                .unwrap_or_else(|| panic!("{cmd} definition missing"));
            let body = &src[fn_pos..(fn_pos + 600).min(src.len())];
            assert!(
                body.contains("only_main_window(window.label())?;"),
                "{cmd} must check only_main_window first"
            );
        }
    }
}
