//! Projects commands (0.6.5 C3.3a).
//!
//! Projects group chats with a shared folder approval, project-scoped pinned instructions,
//! a default model, tool defaults for new chats, and (in Wave 4 / C3.9) an optional own
//! local library. All commands are restricted to the main window and emit `"projects-changed"`.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::dto::ChatDto;
use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Main-window event fired whenever projects change.
pub const PROJECTS_CHANGED: &str = "projects-changed";

/// Project representation sent to the webview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    pub id: i64,
    pub name: String,
    pub folder: Option<String>,
    pub default_model_ref: Option<String>,
    pub folded: bool,
    pub chats: u64,
    pub library_id: Option<i64>,
}

impl From<store::Project> for ProjectDto {
    fn from(p: store::Project) -> Self {
        Self {
            id: p.id.0,
            name: p.name,
            folder: p.folder,
            default_model_ref: p.default_model_ref,
            folded: p.folded,
            chats: p.chats,
            library_id: p.library_id,
        }
    }
}

/// Patch accepted by `update_project`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPatchDto {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_opt")]
    pub default_model_ref: Option<Option<String>>,
    pub folded: Option<bool>,
    /// [0.6.5 C3.9] Toggles whether this project has its own library (wired in Wave 4).
    pub own_library: Option<bool>,
}

fn deserialize_double_opt<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Some(Option::<String>::deserialize(deserializer)?))
}

fn emit_changed(app: &AppHandle) {
    let _ = app.emit_to(crate::MAIN_WINDOW, PROJECTS_CHANGED, ());
}

fn map_store_err(err: store::StoreError) -> AppError {
    match err {
        store::StoreError::InvalidInput(msg) => AppError::bad_request(msg),
        store::StoreError::NotFound { what, .. } => AppError::not_found(what),
        other => other.into(),
    }
}

#[tauri::command]
pub async fn list_projects(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<ProjectDto>> {
    crate::commands::only_main_window(window.label())?;
    let list = state.store.list_projects().await.map_err(map_store_err)?;
    Ok(list.into_iter().map(ProjectDto::from).collect())
}

#[tauri::command]
pub async fn create_project(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> AppResult<ProjectDto> {
    crate::commands::only_main_window(window.label())?;
    let created = state
        .store
        .create_project(name)
        .await
        .map_err(map_store_err)?;
    emit_changed(&app);
    Ok(ProjectDto::from(created))
}

#[tauri::command]
pub async fn update_project(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    patch: ProjectPatchDto,
) -> AppResult<ProjectDto> {
    crate::commands::only_main_window(window.label())?;
    let listed = if matches!(patch.default_model_ref, Some(Some(_))) {
        let connect = app.try_state::<Arc<crate::connect::ConnectState>>();
        Some(crate::models_cmd::listed_model_refs(&state, connect.as_deref()).await?)
    } else {
        None
    };
    let prev_lib = state
        .store
        .get_project(store::ProjectId(id))
        .await
        .map_err(map_store_err)?
        .and_then(|p| p.library_id);
    let dropping_own_lib = patch.own_library == Some(false);
    let updated =
        update_project_in(&state.store, listed.as_ref(), store::ProjectId(id), patch).await?;
    if dropping_own_lib
        && let Some(lib_id) = prev_lib
        && let Some(rt) = app.try_state::<Arc<crate::library::commands::LibraryRuntime>>()
    {
        rt.generations.bump(lib_id);
        rt.search.evict(lib_id);
        rt.queue.wake();
    }
    emit_changed(&app);
    Ok(updated)
}

pub(crate) async fn update_project_in(
    store: &store::Store,
    listed_models: Option<&std::collections::HashSet<String>>,
    project_id: store::ProjectId,
    patch: ProjectPatchDto,
) -> AppResult<ProjectDto> {
    if let Some(Some(ref model_ref)) = patch.default_model_ref
        && let Some(listed) = listed_models
        && !listed.contains(model_ref)
    {
        return Err(AppError::bad_request(
            "That model is not in your model list. Choose a listed model.",
        ));
    }
    let store_patch = store::ProjectPatch {
        name: patch.name,
        default_model_ref: patch.default_model_ref,
        folded: patch.folded,
    };
    let mut project = store
        .update_project(project_id, store_patch)
        .await
        .map_err(map_store_err)?;
    if let Some(own) = patch.own_library {
        if own {
            let lib_id = store
                .create_project_library(project_id)
                .await
                .map_err(map_store_err)?;
            project.library_id = Some(lib_id);
        } else if let Some(lib_id) = project.library_id {
            let _ = crate::library::libraries::delete_library(store, None, lib_id).await;
            project = store
                .get_project(project_id)
                .await
                .map_err(map_store_err)?
                .ok_or_else(|| AppError::not_found("project"))?;
        }
    }
    Ok(ProjectDto::from(project))
}

#[tauri::command]
pub async fn delete_project(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    let project_id = store::ProjectId(id);
    if let Some(project) = state
        .store
        .get_project(project_id)
        .await
        .map_err(map_store_err)?
        && let Some(lib_id) = project.library_id
    {
        let _ = crate::library::libraries::delete_library_for_app(&app, &state.store, lib_id).await;
    }
    state
        .store
        .delete_project(project_id)
        .await
        .map_err(map_store_err)?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn set_chat_project(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    project_id: Option<i64>,
) -> AppResult<ChatDto> {
    crate::commands::only_main_window(window.label())?;
    let cid = store::ChatId(chat_id);
    state
        .store
        .set_chat_project(cid, project_id.map(store::ProjectId))
        .await
        .map_err(map_store_err)?;
    emit_changed(&app);
    let chat = state
        .store
        .get_chat(cid)
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    Ok(crate::chat::chat_dto(&chat))
}

#[tauri::command]
pub async fn approve_project_folder(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> AppResult<Option<ProjectDto>> {
    crate::commands::only_main_window(window.label())?;
    let project_id = store::ProjectId(id);
    if state
        .store
        .get_project(project_id)
        .await
        .map_err(map_store_err)?
        .is_none()
    {
        return Err(AppError::not_found("project"));
    }
    let Some(path) = crate::permissions::pick_approvable_folder(&app).await? else {
        return Ok(None);
    };
    let updated = state
        .store
        .set_project_folder(project_id, path.display().to_string())
        .await
        .map_err(map_store_err)?;
    tracing::info!(project_id = id, "project folder approved");
    emit_changed(&app);
    Ok(Some(ProjectDto::from(updated)))
}

#[tauri::command]
pub async fn remove_project_folder(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> AppResult<ProjectDto> {
    crate::commands::only_main_window(window.label())?;
    let updated = state
        .store
        .remove_project_folder(store::ProjectId(id))
        .await
        .map_err(map_store_err)?;
    tracing::info!(project_id = id, "project folder removed");
    emit_changed(&app);
    Ok(ProjectDto::from(updated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[tokio::test]
    async fn update_project_refuses_an_unlisted_model() {
        let store = store::Store::open_in_memory().expect("open store");
        let project = store.create_project("Alpha".into()).await.expect("create");
        let listed = HashSet::new();
        let err = update_project_in(
            &store,
            Some(&listed),
            project.id,
            ProjectPatchDto {
                default_model_ref: Some(Some("local:/not/listed.gguf".into())),
                ..Default::default()
            },
        )
        .await
        .expect_err("must refuse unlisted model");
        assert!(err.message.contains("model list"));
    }

    #[tokio::test]
    async fn update_project_renames_and_toggles_folded() {
        let store = store::Store::open_in_memory().expect("open store");
        let project = store.create_project("Alpha".into()).await.expect("create");
        let updated = update_project_in(
            &store,
            None,
            project.id,
            ProjectPatchDto {
                name: Some("Beta".into()),
                folded: Some(true),
                ..Default::default()
            },
        )
        .await
        .expect("update");
        assert_eq!(updated.name, "Beta");
        assert!(updated.folded);
    }

    #[tokio::test]
    async fn remove_approved_folder_refuses_a_projects_folder() {
        let store = store::Store::open_in_memory().expect("open store");
        let project = store.create_project("Alpha".into()).await.expect("create");
        store
            .set_project_folder(project.id, "/tmp/proj-alpha".into())
            .await
            .expect("set folder");
        let rows = store.list_approved_folders().await.expect("list");
        assert_eq!(rows.len(), 1);
        let err = crate::permissions::remove_approved_folder_inner(&store, rows[0].id)
            .await
            .expect_err("must refuse removing project folder via remove_approved_folder");
        assert!(err.message.contains("project"));
    }
}
