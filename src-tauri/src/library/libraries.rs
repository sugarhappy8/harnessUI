//! Project-owned library lifecycle commands (`library_create`, `library_delete`) and shared
//! `delete_library` helper used by `projects.rs` (0.6.5 C1.6e, C3.9).

use std::sync::Arc;

use store::DEFAULT_LIBRARY_ID;
use tauri::{AppHandle, Manager, State};

use super::CreatedLibrary;
use super::commands::LibraryRuntime;
use crate::commands::only_main_window;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Securely deletes library `id` (never library 1), evicts its cached vectors, bumps
/// generations, and wakes the background queue. Called by both `library_delete` and
/// `projects.rs` when deleting a project or switching a project back to the shared library.
pub(crate) async fn delete_library(
    store: &store::Store,
    runtime: Option<&LibraryRuntime>,
    id: i64,
) -> AppResult<()> {
    if id == DEFAULT_LIBRARY_ID {
        return Err(AppError::bad_request(
            "The default library cannot be deleted.",
        ));
    }
    store.delete_library(id).await.map_err(|e| match e {
        store::StoreError::NotFound { what, .. } => AppError::not_found(what),
        store::StoreError::InvalidInput(msg) => AppError::bad_request(msg),
        other => other.into(),
    })?;
    if let Some(rt) = runtime {
        rt.generations.bump(id);
        rt.search.evict(id);
        rt.queue.wake();
    }
    tracing::info!(library_id = id, "deleted library");
    Ok(())
}

/// Helper for `projects.rs` when an `AppHandle` is available.
pub(crate) async fn delete_library_for_app(
    app: &AppHandle,
    store: &store::Store,
    id: i64,
) -> AppResult<()> {
    let rt = app.try_state::<Arc<LibraryRuntime>>();
    delete_library(store, rt.as_deref().map(Arc::as_ref), id).await
}

/// Creates a new named library (1..=80 characters) and returns `{ id }`.
#[tauri::command]
pub async fn library_create(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    name: String,
) -> AppResult<CreatedLibrary> {
    only_main_window(window.label())?;
    let id = state
        .store
        .create_library(name)
        .await
        .map_err(|e| match e {
            store::StoreError::InvalidInput(msg) => AppError::bad_request(msg),
            other => other.into(),
        })?;
    tracing::info!(library_id = id, "created library");
    Ok(CreatedLibrary { id })
}

/// Deletes library `library_id` (refusing library 1 or unknown ids).
#[tauri::command]
pub async fn library_delete(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    runtime: State<'_, Arc<LibraryRuntime>>,
    library_id: i64,
) -> AppResult<()> {
    only_main_window(window.label())?;
    delete_library(&state.store, Some(runtime.inner().as_ref()), library_id).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn delete_library_refuses_default_and_missing_and_removes_created() {
        let store = store::Store::open_in_memory().unwrap();
        assert!(
            delete_library(&store, None, DEFAULT_LIBRARY_ID)
                .await
                .is_err()
        );
        assert!(delete_library(&store, None, 9999).await.is_err());
        let id = store.create_library("Book".into()).await.unwrap();
        delete_library(&store, None, id).await.unwrap();
        assert!(store.get_library(id).await.unwrap().is_none());
    }

    #[test]
    fn library_lifecycle_commands_are_wired_and_main_window_only() {
        let src = include_str!("libraries.rs");
        let commands_list = include_str!("../../commands.list");
        let main_cap = include_str!("../../capabilities/main.json");
        let lib_rs = include_str!("../lib.rs");

        for cmd in ["library_create", "library_delete"] {
            assert!(
                commands_list.lines().any(|l| l.trim() == cmd),
                "{cmd} missing from commands.list"
            );
            assert!(
                main_cap.contains(&format!("\"allow-{}\"", cmd.replace('_', "-"))),
                "{cmd} missing from capabilities/main.json"
            );
            assert!(
                lib_rs.contains(&format!("library::libraries::{cmd}")),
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
