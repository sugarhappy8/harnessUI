//! Folder and index management commands for Ask my folder (0.6.5 C1.6c):
//! `library_add_folder`, `library_remove_folder`, `library_files`, `library_delete_index`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use store::{DEFAULT_LIBRARY_ID, LibraryDocState, LibraryFileFilter, MAX_LIBRARY_FILES_PAGE};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use super::commands::LibraryRuntime;
use super::read::check_folder_rules;
use super::{AddFolderResult, LibraryFile};
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Pure folder-add logic testable without a window or native dialog.
pub(crate) async fn add_folder_checked(
    store: &store::Store,
    runtime: Option<&LibraryRuntime>,
    library_id: i64,
    picked: &Path,
    is_broad: bool,
    forbidden: &[PathBuf],
) -> AppResult<AddFolderResult> {
    if store.get_library(library_id).await?.is_none() {
        return Err(AppError::not_found("library"));
    }
    let canonical = dunce::canonicalize(picked).unwrap_or_else(|_| picked.to_path_buf());
    let existing: Vec<PathBuf> = store
        .list_library_folders(library_id)
        .await?
        .into_iter()
        .map(|f| PathBuf::from(f.path))
        .collect();
    if let Err(refusal) = check_folder_rules(&canonical, is_broad, forbidden, &existing) {
        return Ok(AddFolderResult {
            added: false,
            refused: Some(refusal.as_code().to_owned()),
        });
    }
    store
        .add_library_folder(library_id, canonical.display().to_string())
        .await?;
    if let Some(rt) = runtime {
        rt.generations.bump(library_id);
        rt.queue.rescan_now();
    }
    tracing::info!(library_id, "added a folder to the library");
    Ok(AddFolderResult {
        added: true,
        refused: None,
    })
}

/// Opens a native folder picker from Rust and adds the chosen folder to `library_id`
/// (default library 1 when omitted). Returns `None` if the user cancels the picker.
#[tauri::command]
pub async fn library_add_folder(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
    library_id: Option<i64>,
) -> AppResult<Option<AddFolderResult>> {
    only_main_window(window.label())?;
    let lib_id = library_id.unwrap_or(DEFAULT_LIBRARY_ID);
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Add a folder to your library")
        .pick_folder(move |p| {
            let _ = tx.send(p);
        });
    let Some(picked) = rx.await.ok().flatten() else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|e| AppError::internal(e.to_string()))?;
    let is_broad = crate::permissions::is_broad(&app, &path);
    let forbidden: Vec<PathBuf> = crate::permissions::forbidden_for_tools(&app)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let res = add_folder_checked(
        &state.store,
        Some(runtime.inner().as_ref()),
        lib_id,
        &path,
        is_broad,
        &forbidden,
    )
    .await?;
    Ok(Some(res))
}

/// Removes one folder and all of its indexed passages (secure delete + FTS5 optimize + WAL truncate).
#[tauri::command]
pub async fn library_remove_folder(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
    folder_id: i64,
) -> AppResult<()> {
    only_main_window(window.label())?;
    let removed = state.store.remove_library_folder(folder_id).await?;
    if removed {
        runtime.generations.bump_all();
        runtime.search.evict_all();
        runtime.queue.wake();
        tracing::info!(folder_id, "removed a folder from the library");
    }
    Ok(())
}

/// Lists skipped or failed files for `library_id` (capped at 200 per page).
#[tauri::command]
pub async fn library_files(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    library_id: Option<i64>,
    filter: String,
    offset: u32,
    limit: u32,
) -> AppResult<Vec<LibraryFile>> {
    only_main_window(window.label())?;
    let lib_id = library_id.unwrap_or(DEFAULT_LIBRARY_ID);
    let doc_state = match filter.as_str() {
        "skipped" => LibraryDocState::Skipped,
        "failed" => LibraryDocState::Failed,
        _ => {
            return Err(AppError::bad_request(
                "filter must be \"skipped\" or \"failed\".",
            ));
        }
    };
    let capped = limit.clamp(1, MAX_LIBRARY_FILES_PAGE);
    let (rows, _total) = state
        .store
        .list_library_files(
            lib_id,
            LibraryFileFilter {
                folder_id: None,
                state: Some(doc_state),
            },
            offset,
            capped,
        )
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let folder_name = Path::new(&r.folder_path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or(r.folder_path);
            LibraryFile {
                doc_id: r.doc_id,
                folder_name,
                rel_path: r.rel_path,
                kind: r.kind.as_str().to_owned(),
                state: r.state.as_str().to_owned(),
                reason: r.reason.map(|x| x.as_str().to_owned()),
            }
        })
        .collect())
}

/// Deletes every indexed passage across all libraries (keeping folders, resetting files to
/// pending, wiping FTS5, checkpointing WAL, and compacting freed pages).
#[tauri::command]
pub async fn library_delete_index(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
) -> AppResult<()> {
    only_main_window(window.label())?;
    state.store.delete_library_index().await?;
    runtime.generations.bump_all();
    runtime.search.evict_all();
    runtime.queue.rescan_now();
    tracing::info!("deleted the entire library index");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[tokio::test]
    async fn add_folder_refuses_broad_own_and_overlap_and_accepts_good() {
        let dir = TempDir::new().unwrap();
        let app_data = dir.path().join("app");
        let docs = dir.path().join("docs");
        let nested = docs.join("sub");
        std::fs::create_dir_all(&app_data).unwrap();
        std::fs::create_dir_all(&nested).unwrap();

        let store = store::Store::open_in_memory().unwrap();
        let r1 = add_folder_checked(&store, None, DEFAULT_LIBRARY_ID, &docs, true, &[])
            .await
            .unwrap();
        assert_eq!(
            r1,
            AddFolderResult {
                added: false,
                refused: Some("broad".into())
            }
        );

        let r2 = add_folder_checked(
            &store,
            None,
            DEFAULT_LIBRARY_ID,
            &app_data,
            false,
            std::slice::from_ref(&app_data),
        )
        .await
        .unwrap();
        assert_eq!(r2.refused.as_deref(), Some("own"));

        let r3 = add_folder_checked(&store, None, DEFAULT_LIBRARY_ID, &docs, false, &[app_data])
            .await
            .unwrap();
        assert!(r3.added && r3.refused.is_none());

        let r4 = add_folder_checked(&store, None, DEFAULT_LIBRARY_ID, &nested, false, &[])
            .await
            .unwrap();
        assert_eq!(r4.refused.as_deref(), Some("overlap"));
    }

    #[test]
    fn library_folder_commands_are_wired_and_main_window_only() {
        let src = include_str!("folders.rs");
        let commands_list = include_str!("../../commands.list");
        let main_cap = include_str!("../../capabilities/main.json");
        let lib_rs = include_str!("../lib.rs");

        for cmd in [
            "library_add_folder",
            "library_remove_folder",
            "library_files",
            "library_delete_index",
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
                lib_rs.contains(&format!("library::folders::{cmd}")),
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
