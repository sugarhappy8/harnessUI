//! Projects (0.6.5 C3): named groups of chats that share an approved folder, pinned
//! instructions, a default model, tool defaults for new chats, and optionally a local
//! library (C3.9).

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Store;
use crate::chats::{ChatSummary, NewChat, ensure_chat, tool_prefs_text};
use crate::error::StoreError;
use crate::ids::{
    ChatId, JsonColumn, ProjectId, json_text, now_ms, sql_limit, sql_opt_text, update_columns,
};
use crate::library::DEFAULT_LIBRARY_ID;
use crate::pinned::{MAX_PINS_PER_CHAT, count_for_every_chat, count_for_project, count_own};

/// Maximum number of projects allowed in the store.
pub const MAX_PROJECTS: usize = 100;
/// Maximum characters in a project name.
pub const MAX_PROJECT_NAME_CHARS: usize = 80;

/// A row of `projects`, together with its count of non-archived chats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Row id.
    pub id: ProjectId,
    /// Display name (1..=80 characters).
    pub name: String,
    /// Project working folder, if approved.
    pub folder: Option<String>,
    /// Default model for new chats in this project.
    pub default_model_ref: Option<String>,
    /// Default tool preferences copied into new chats in this project.
    pub tool_prefs: Value,
    /// Ordering position (creation order).
    pub position: i64,
    /// Whether the project's chat list is collapsed in the sidebar.
    pub folded: bool,
    /// Own local library id (C3.9), or `None` to use Your library (id 1).
    pub library_id: Option<i64>,
    /// Number of non-archived chats currently in this project.
    pub chats: u64,
    /// Unix ms when created.
    pub created_at: i64,
    /// Unix ms when last updated.
    pub updated_at: i64,
}

/// Patch input for [`Store::update_project`]. `None` leaves a field unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectPatch {
    /// New name (trimmed, 1..=80 chars).
    pub name: Option<String>,
    /// New default model (`Some(None)` clears it).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::ids::double_option"
    )]
    pub default_model_ref: Option<Option<String>>,
    /// Collapse or expand in the sidebar.
    pub folded: Option<bool>,
}

const PROJECT_SELECT: &str = "SELECT p.id, p.name, p.folder, p.default_model_ref, p.tool_prefs, \
    p.position, p.folded, p.library_id, \
    (SELECT count(*) FROM chats c WHERE c.project_id = p.id AND c.archived = 0) AS chats, \
    p.created_at, p.updated_at FROM projects p";

fn project_from_row(r: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get(0)?,
        name: r.get(1)?,
        folder: r.get(2)?,
        default_model_ref: r.get(3)?,
        tool_prefs: r.get::<_, JsonColumn>(4)?.0,
        position: r.get(5)?,
        folded: r.get(6)?,
        library_id: r.get(7)?,
        chats: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

/// Fails with `NotFound` unless `project` exists.
pub(crate) fn ensure_project(conn: &Connection, id: ProjectId) -> Result<(), StoreError> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(StoreError::not_found("project", id.0))
    }
}

fn clean_project_name(name: &str) -> Result<String, StoreError> {
    let trimmed = name.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err(StoreError::InvalidInput(
            "A project name cannot be empty.".into(),
        ));
    }
    if count > MAX_PROJECT_NAME_CHARS {
        return Err(StoreError::InvalidInput(format!(
            "A project name can have at most {MAX_PROJECT_NAME_CHARS} characters."
        )));
    }
    Ok(trimmed.to_owned())
}

fn list_projects(conn: &Connection) -> Result<Vec<Project>, StoreError> {
    let sql = format!("{PROJECT_SELECT} ORDER BY p.position ASC, p.id ASC");
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map([], project_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn get_project(conn: &Connection, id: ProjectId) -> Result<Option<Project>, StoreError> {
    let sql = format!("{PROJECT_SELECT} WHERE p.id = ?1");
    Ok(conn.query_row(&sql, [id], project_from_row).optional()?)
}

fn create_project(conn: &mut Connection, name: &str) -> Result<Project, StoreError> {
    let name = clean_project_name(name)?;
    let tx = conn.transaction()?;
    let count: i64 = tx.query_row("SELECT count(*) FROM projects", [], |r| r.get(0))?;
    if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_PROJECTS {
        return Err(StoreError::InvalidInput(format!(
            "You can have at most {MAX_PROJECTS} projects. Delete one first."
        )));
    }
    let position: i64 = tx.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM projects",
        [],
        |r| r.get(0),
    )?;
    let now = now_ms();
    tx.execute(
        "INSERT INTO projects (name, position, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![name, position, now],
    )?;
    let id = ProjectId(tx.last_insert_rowid());
    let project = get_project(&tx, id)?.ok_or_else(|| StoreError::not_found("project", id.0))?;
    tx.commit()?;
    Ok(project)
}

fn update_project(
    conn: &mut Connection,
    id: ProjectId,
    patch: ProjectPatch,
) -> Result<Project, StoreError> {
    let tx = conn.transaction()?;
    let current = get_project(&tx, id)?.ok_or_else(|| StoreError::not_found("project", id.0))?;
    let mut sets = Vec::new();
    let renamed = match patch.name {
        Some(raw) => {
            let cleaned = clean_project_name(&raw)?;
            sets.push(("name", SqlValue::Text(cleaned.clone())));
            Some(cleaned)
        }
        None => None,
    };
    if let Some(model) = patch.default_model_ref {
        sets.push(("default_model_ref", sql_opt_text(model)));
    }
    if let Some(folded) = patch.folded {
        sets.push(("folded", SqlValue::Integer(i64::from(folded))));
    }
    if !sets.is_empty() {
        sets.push(("updated_at", SqlValue::Integer(now_ms())));
        update_columns(&tx, "projects", "id", id.0, sets)?;
    }
    if let (Some(new_name), Some(library_id)) = (renamed, current.library_id) {
        tx.execute(
            "UPDATE libraries SET name = ?1 WHERE id = ?2",
            params![new_name, library_id],
        )?;
    }
    let updated = get_project(&tx, id)?.ok_or_else(|| StoreError::not_found("project", id.0))?;
    tx.commit()?;
    Ok(updated)
}

fn set_project_tool_prefs(
    conn: &Connection,
    id: ProjectId,
    tool_prefs: Value,
) -> Result<(), StoreError> {
    if !tool_prefs.is_object() {
        return Err(StoreError::InvalidInput(
            "tool_prefs must be a JSON object".into(),
        ));
    }
    let sets = vec![
        ("tool_prefs", SqlValue::Text(json_text(&tool_prefs)?)),
        ("updated_at", SqlValue::Integer(now_ms())),
    ];
    if update_columns(conn, "projects", "id", id.0, sets)? == 0 {
        return Err(StoreError::not_found("project", id.0));
    }
    Ok(())
}

/// Returns whether `path` is approved for `chat` given its current `project_id` (or when
/// ignoring a project about to be deleted via `ignoring_project`).
fn is_folder_approved_for_chat(
    conn: &Connection,
    chat: ChatId,
    path: &str,
    ignoring_project: Option<ProjectId>,
) -> Result<bool, StoreError> {
    let approved: bool = conn.query_row(
        "SELECT EXISTS( \
            SELECT 1 FROM approved_folders f \
            WHERE f.path = ?1 \
              AND ( \
                  (f.chat_id IS NULL AND f.project_id IS NULL) \
                  OR f.chat_id = ?2 \
                  OR (f.project_id IS NOT NULL \
                      AND f.project_id IS NOT ?3 \
                      AND f.project_id = (SELECT project_id FROM chats WHERE id = ?2)) \
              ) \
        )",
        params![path, chat, ignoring_project],
        |r| r.get(0),
    )?;
    Ok(approved)
}

/// Clears `working_folder` on any chat of `project` whose folder is no longer approved.
fn clear_unapproved_working_folders_in_project(
    conn: &Connection,
    project: ProjectId,
    ignoring_project: Option<ProjectId>,
) -> Result<(), StoreError> {
    let rows: Vec<(ChatId, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, working_folder FROM chats \
             WHERE project_id = ?1 AND working_folder IS NOT NULL",
        )?;
        let iter = stmt.query_map([project], |r| Ok((r.get(0)?, r.get(1)?)))?;
        iter.collect::<Result<_, _>>()?
    };
    for (chat_id, folder) in rows {
        if !is_folder_approved_for_chat(conn, chat_id, &folder, ignoring_project)? {
            conn.execute(
                "UPDATE chats SET working_folder = NULL WHERE id = ?1",
                [chat_id],
            )?;
        }
    }
    Ok(())
}

fn delete_project(conn: &mut Connection, id: ProjectId) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    ensure_project(&tx, id)?;
    clear_unapproved_working_folders_in_project(&tx, id, Some(id))?;
    tx.execute("DELETE FROM projects WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

fn set_chat_project(
    conn: &mut Connection,
    chat: ChatId,
    project: Option<ProjectId>,
) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    let (current_project, current_folder): (Option<ProjectId>, Option<String>) = tx
        .query_row(
            "SELECT project_id, working_folder FROM chats WHERE id = ?1",
            [chat],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| StoreError::not_found("chat", chat.0))?;

    if let Some(proj) = project {
        ensure_project(&tx, proj)?;
    }
    if current_project == project {
        tx.commit()?;
        return Ok(());
    }

    if let Some(proj) = project {
        let total = count_for_every_chat(&tx)?
            + count_for_project(&tx, proj, None)?
            + count_own(&tx, chat, None)?;
        if total > MAX_PINS_PER_CHAT {
            return Err(StoreError::InvalidInput(format!(
                "This chat would have more than {MAX_PINS_PER_CHAT} pinned instructions in this \
                 project. Remove one first."
            )));
        }
    }

    tx.execute(
        "UPDATE chats SET project_id = ?1 WHERE id = ?2",
        params![project, chat],
    )?;

    let mut folder = current_folder;
    if let Some(ref wf) = folder
        && !is_folder_approved_for_chat(&tx, chat, wf, None)?
    {
        tx.execute(
            "UPDATE chats SET working_folder = NULL WHERE id = ?1",
            [chat],
        )?;
        folder = None;
    }

    if folder.is_none()
        && let Some(proj) = project
    {
        let project_folder: Option<String> = tx.query_row(
            "SELECT p.folder FROM projects p \
             WHERE p.id = ?1 AND p.folder IS NOT NULL \
               AND EXISTS(SELECT 1 FROM approved_folders f WHERE f.project_id = p.id AND f.path = p.folder)",
            [proj],
            |r| r.get(0),
        ).optional()?.flatten();
        if let Some(pf) = project_folder {
            tx.execute(
                "UPDATE chats SET working_folder = ?1 WHERE id = ?2",
                params![pf, chat],
            )?;
        }
    }

    tx.commit()?;
    Ok(())
}

fn set_project_folder(
    conn: &mut Connection,
    id: ProjectId,
    path: String,
) -> Result<Project, StoreError> {
    if path.is_empty() {
        return Err(StoreError::InvalidInput("folder path is empty".into()));
    }
    let tx = conn.transaction()?;
    ensure_project(&tx, id)?;
    let now = now_ms();
    tx.execute("DELETE FROM approved_folders WHERE project_id = ?1", [id])?;
    tx.execute(
        "INSERT INTO approved_folders (path, chat_id, project_id, created_at) \
         VALUES (?1, NULL, ?2, ?3)",
        params![path, id, now],
    )?;
    tx.execute(
        "UPDATE projects SET folder = ?1, updated_at = ?2 WHERE id = ?3",
        params![path, now, id],
    )?;
    clear_unapproved_working_folders_in_project(&tx, id, None)?;
    let project = get_project(&tx, id)?.ok_or_else(|| StoreError::not_found("project", id.0))?;
    tx.commit()?;
    Ok(project)
}

fn remove_project_folder(conn: &mut Connection, id: ProjectId) -> Result<Project, StoreError> {
    let tx = conn.transaction()?;
    ensure_project(&tx, id)?;
    let now = now_ms();
    tx.execute("DELETE FROM approved_folders WHERE project_id = ?1", [id])?;
    tx.execute(
        "UPDATE projects SET folder = NULL, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    clear_unapproved_working_folders_in_project(&tx, id, None)?;
    let project = get_project(&tx, id)?.ok_or_else(|| StoreError::not_found("project", id.0))?;
    tx.commit()?;
    Ok(project)
}

/// `tool_prefs` are the chat's own tools; `None` gives it the project's.
fn create_chat_in_project(
    conn: &mut Connection,
    project_id: ProjectId,
    new: NewChat,
    tool_prefs: Option<&Value>,
) -> Result<ChatId, StoreError> {
    let tx = conn.transaction()?;
    let project = get_project(&tx, project_id)?
        .ok_or_else(|| StoreError::not_found("project", project_id.0))?;
    let model_ref = project.default_model_ref.or(new.model_ref);
    let working_folder = match project.folder {
        Some(ref pf) => {
            let approved: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM approved_folders WHERE project_id = ?1 AND path = ?2)",
                params![project_id, pf],
                |r| r.get(0),
            )?;
            if approved { Some(pf.clone()) } else { None }
        }
        None => None,
    };
    let tool_prefs_json = match tool_prefs {
        Some(own) => tool_prefs_text(own)?,
        None => json_text(&project.tool_prefs)?,
    };
    let now = now_ms();
    tx.execute(
        "INSERT INTO chats (title, model_ref, system_prompt, tool_prefs, working_folder, \
         project_id, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            new.title,
            model_ref,
            new.system_prompt,
            tool_prefs_json,
            working_folder,
            project_id,
            now
        ],
    )?;
    let id = ChatId(tx.last_insert_rowid());
    tx.commit()?;
    Ok(id)
}

fn list_project_chats(
    conn: &Connection,
    project_id: ProjectId,
    limit: u32,
    offset: u32,
) -> Result<Vec<ChatSummary>, StoreError> {
    ensure_project(conn, project_id)?;
    let limit = sql_limit(limit);
    let offset = i64::from(offset);
    let mut stmt = conn.prepare_cached(
        "SELECT id, title, updated_at, pinned_at, project_id, \
         json_extract(tool_prefs, '$.startedBy'), archived FROM chats \
         WHERE project_id = ?1 AND archived = 0 \
         ORDER BY updated_at DESC, id DESC LIMIT ?2 OFFSET ?3",
    )?;
    let rows = stmt.query_map(params![project_id, limit, offset], |r| {
        Ok(ChatSummary {
            id: r.get(0)?,
            title: r.get(1)?,
            updated_at: r.get(2)?,
            snippet: None,
            pinned_at: r.get(3)?,
            project_id: r.get(4)?,
            started_by: r.get(5)?,
            archived: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn library_for_chat(conn: &Connection, chat: ChatId) -> Result<i64, StoreError> {
    ensure_chat(conn, chat)?;
    let lib_id: Option<i64> = conn
        .query_row(
            "SELECT p.library_id FROM chats c \
             LEFT JOIN projects p ON p.id = c.project_id \
             WHERE c.id = ?1",
            [chat],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    Ok(lib_id.unwrap_or(DEFAULT_LIBRARY_ID))
}

fn create_project_library(conn: &mut Connection, id: ProjectId) -> Result<i64, StoreError> {
    let tx = conn.transaction()?;
    let (name, existing): (String, Option<i64>) = tx
        .query_row(
            "SELECT name, library_id FROM projects WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| StoreError::not_found("project", id.0))?;
    if let Some(lib_id) = existing {
        tx.commit()?;
        return Ok(lib_id);
    }
    let now = now_ms();
    tx.execute(
        "INSERT INTO libraries (name, created_at) VALUES (?1, ?2)",
        params![name, now],
    )?;
    let lib_id = tx.last_insert_rowid();
    tx.execute(
        "UPDATE projects SET library_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![lib_id, now, id],
    )?;
    tx.commit()?;
    Ok(lib_id)
}

impl Store {
    /// Lists all projects in creation order with their non-archived chat counts.
    pub async fn list_projects(&self) -> Result<Vec<Project>, StoreError> {
        self.call(|c| list_projects(c)).await
    }

    /// Returns one project, or `None` if it does not exist.
    pub async fn get_project(&self, id: ProjectId) -> Result<Option<Project>, StoreError> {
        self.call(move |c| get_project(c, id)).await
    }

    /// Creates a new project with a trimmed name (1..=80 characters, at most 100 projects).
    pub async fn create_project(&self, name: String) -> Result<Project, StoreError> {
        self.call(move |c| create_project(c, &name)).await
    }

    /// Updates a project's name, default model, or folded state. Renaming also renames its
    /// own library in the same transaction when one is attached.
    pub async fn update_project(
        &self,
        id: ProjectId,
        patch: ProjectPatch,
    ) -> Result<Project, StoreError> {
        self.call(move |c| update_project(c, id, patch)).await
    }

    /// Replaces a project's `tool_prefs` JSON object (copied into new chats created in the
    /// project; never mutates existing chats).
    pub async fn set_project_tool_prefs(
        &self,
        id: ProjectId,
        tool_prefs: Value,
    ) -> Result<(), StoreError> {
        self.call(move |c| set_project_tool_prefs(c, id, tool_prefs))
            .await
    }

    /// Deletes a project, removing its pins and approved folder while keeping its chats
    /// (clearing any working folder that is no longer approved).
    pub async fn delete_project(&self, id: ProjectId) -> Result<(), StoreError> {
        self.call(move |c| delete_project(c, id)).await
    }

    /// Moves a chat into `project` or out of its project (`None`). Respects the 20-pin limit
    /// and updates `working_folder` atomically.
    pub async fn set_chat_project(
        &self,
        chat_id: ChatId,
        project_id: Option<ProjectId>,
    ) -> Result<(), StoreError> {
        self.call(move |c| set_chat_project(c, chat_id, project_id))
            .await
    }

    /// Sets and approves a project's folder in one transaction.
    pub async fn set_project_folder(
        &self,
        id: ProjectId,
        path: String,
    ) -> Result<Project, StoreError> {
        self.call(move |c| set_project_folder(c, id, path)).await
    }

    /// Removes a project's folder approval and clears working folders of its chats that are
    /// no longer approved.
    pub async fn remove_project_folder(&self, id: ProjectId) -> Result<Project, StoreError> {
        self.call(move |c| remove_project_folder(c, id)).await
    }

    /// Creates a new chat inside `project_id`, applying the project's default model, tool
    /// preferences, and approved folder.
    pub async fn create_chat_in_project(
        &self,
        project_id: ProjectId,
        new: NewChat,
    ) -> Result<ChatId, StoreError> {
        self.call(move |c| create_chat_in_project(c, project_id, new, None))
            .await
    }

    /// [`Store::create_chat_in_project`] with the chat's own `tool_prefs` (a JSON object) in place
    /// of the project's. They are written with the row, as by [`Store::create_chat_with_tools`].
    pub async fn create_chat_in_project_with_tools(
        &self,
        project_id: ProjectId,
        new: NewChat,
        tool_prefs: Value,
    ) -> Result<ChatId, StoreError> {
        self.call(move |c| create_chat_in_project(c, project_id, new, Some(&tool_prefs)))
            .await
    }

    /// Lists non-archived chats inside `project_id`, newest first (for "Show all").
    pub async fn list_project_chats(
        &self,
        project_id: ProjectId,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<ChatSummary>, StoreError> {
        self.call(move |c| list_project_chats(c, project_id, limit, offset))
            .await
    }

    /// Returns the library id `chat_id` should search: its project's own library if set,
    /// otherwise [`DEFAULT_LIBRARY_ID`] (1).
    pub async fn library_for_chat(&self, chat_id: ChatId) -> Result<i64, StoreError> {
        self.call(move |c| library_for_chat(c, chat_id)).await
    }

    /// Creates a dedicated library for `project_id` in one transaction, or returns the
    /// existing one if it already has one (0.6.5 C3.9).
    pub async fn create_project_library(&self, id: ProjectId) -> Result<i64, StoreError> {
        self.call(move |c| create_project_library(c, id)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn a_project_folder_is_not_global() {
        let store = Store::open_in_memory().expect("open");
        let p = store.create_project("Book".into()).await.expect("project");
        store
            .set_project_folder(p.id, "/tmp/book".into())
            .await
            .expect("folder");
        let inside = store
            .create_chat_in_project(p.id, NewChat::default())
            .await
            .expect("inside");
        let outside = store
            .create_chat(NewChat::default())
            .await
            .expect("outside");

        let in_folders: Vec<String> = store
            .approved_folders_for_chat(inside)
            .await
            .expect("in")
            .into_iter()
            .map(|f| f.path)
            .collect();
        let out_folders: Vec<String> = store
            .approved_folders_for_chat(outside)
            .await
            .expect("out")
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(in_folders, vec!["/tmp/book"]);
        assert!(out_folders.is_empty());
        assert!(
            store
                .global_approved_folders()
                .await
                .expect("global")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn a_project_folder_without_its_approval_is_not_copied() {
        let store = Store::open_in_memory().expect("open");
        let p = store.create_project("Book".into()).await.expect("project");
        store
            .set_project_folder(p.id, "/tmp/book".into())
            .await
            .expect("folder");
        let folders = store.list_approved_folders().await.expect("list");
        store
            .remove_approved_folder(folders[0].id)
            .await
            .expect("remove row directly");
        let chat_id = store
            .create_chat_in_project(p.id, NewChat::default())
            .await
            .expect("chat");
        let chat = store.get_chat(chat_id).await.expect("get").expect("chat");
        assert_eq!(chat.working_folder, None);
    }

    /// A chat in a project with tools of its own gets them in the one write that makes it, in
    /// place of the project's: there is no second write that could fail and leave it with more.
    /// The rest of what the project gives a new chat stays.
    #[tokio::test]
    async fn a_project_chat_with_its_own_tools_is_made_in_one_write() {
        let store = Store::open_in_memory().expect("open");
        let p = store.create_project("Book".into()).await.expect("project");
        store
            .set_project_tool_prefs(p.id, json!({ "enabled": ["read_file", "run_command"] }))
            .await
            .expect("prefs");
        store
            .set_project_folder(p.id, "/tmp/book".into())
            .await
            .expect("folder");
        let patch = ProjectPatch {
            default_model_ref: Some(Some("project-model".into())),
            ..Default::default()
        };
        store.update_project(p.id, patch).await.expect("model");
        store
            .call(|c| {
                c.execute_batch(
                    "CREATE TRIGGER no_update BEFORE UPDATE ON chats \
                     BEGIN SELECT RAISE(ABORT, 'no second write'); END;",
                )?;
                Ok(())
            })
            .await
            .expect("trigger");

        let new = || NewChat {
            title: "Chapter".into(),
            model_ref: Some("own-model".into()),
            system_prompt: Some("be brief".into()),
        };
        let prefs = json!({ "enabled": ["read_file"] });
        let id = store
            .create_chat_in_project_with_tools(p.id, new(), prefs.clone())
            .await
            .expect("create");
        let chat = store.get_chat(id).await.expect("get").expect("exists");
        assert_eq!(chat.tool_prefs, prefs);
        assert_eq!(chat.project_id, Some(p.id));
        assert_eq!(chat.title, "Chapter");
        assert_eq!(chat.system_prompt.as_deref(), Some("be brief"));
        assert_eq!(chat.model_ref.as_deref(), Some("project-model"));
        assert_eq!(chat.working_folder.as_deref(), Some("/tmp/book"));

        // A choice that cannot be kept makes no chat at all.
        for bad in [json!(null), json!([]), json!("all")] {
            let err = store
                .create_chat_in_project_with_tools(p.id, new(), bad.clone())
                .await
                .expect_err("refused");
            assert!(matches!(err, StoreError::InvalidInput(_)), "{bad}: {err}");
        }
        assert_eq!(store.count_chats(true).await.expect("count"), 1);
    }

    #[tokio::test]
    async fn removing_the_project_folder_clears_working_folders() {
        let store = Store::open_in_memory().expect("open");
        let p = store.create_project("Book".into()).await.expect("project");
        store
            .set_project_folder(p.id, "/tmp/book".into())
            .await
            .expect("folder");
        let chat_id = store
            .create_chat_in_project(p.id, NewChat::default())
            .await
            .expect("chat");
        store
            .remove_project_folder(p.id)
            .await
            .expect("remove folder");
        let chat = store.get_chat(chat_id).await.unwrap().unwrap();
        assert_eq!(chat.working_folder, None);
        let proj = store.get_project(p.id).await.unwrap().unwrap();
        assert_eq!(proj.folder, None);
    }

    #[tokio::test]
    async fn library_for_chat_and_project_library_lifecycle() {
        let store = Store::open_in_memory().expect("open");
        let p = store.create_project("Book".into()).await.expect("project");
        let c = store
            .create_chat_in_project(p.id, NewChat::default())
            .await
            .expect("chat");
        let outside = store
            .create_chat(NewChat::default())
            .await
            .expect("outside");

        assert_eq!(store.library_for_chat(c).await.unwrap(), DEFAULT_LIBRARY_ID);
        assert_eq!(
            store.library_for_chat(outside).await.unwrap(),
            DEFAULT_LIBRARY_ID
        );

        let lib_id = store.create_project_library(p.id).await.expect("lib");
        assert_ne!(lib_id, DEFAULT_LIBRARY_ID);
        // Idempotent
        assert_eq!(store.create_project_library(p.id).await.unwrap(), lib_id);
        assert_eq!(store.library_for_chat(c).await.unwrap(), lib_id);
        assert_eq!(
            store.library_for_chat(outside).await.unwrap(),
            DEFAULT_LIBRARY_ID
        );

        // Moving chat out reverts to library 1
        store.set_chat_project(c, None).await.expect("move out");
        assert_eq!(store.library_for_chat(c).await.unwrap(), DEFAULT_LIBRARY_ID);

        // Renaming project renames its library
        store
            .update_project(
                p.id,
                ProjectPatch {
                    name: Some("Novel".into()),
                    ..Default::default()
                },
            )
            .await
            .expect("rename");
        let lib = store.get_library(lib_id).await.unwrap().unwrap();
        assert_eq!(lib.name, "Novel");

        // Deleting the library sets projects.library_id to NULL (ON DELETE SET NULL)
        store.delete_library(lib_id).await.expect("delete lib");
        let proj = store.get_project(p.id).await.unwrap().unwrap();
        assert_eq!(proj.library_id, None);
        store.set_chat_project(c, Some(p.id)).await.unwrap();
        assert_eq!(store.library_for_chat(c).await.unwrap(), DEFAULT_LIBRARY_ID);
    }

    #[tokio::test]
    async fn show_all_lists_a_projects_chats_past_the_limit() {
        let store = Store::open_in_memory().expect("open");
        let p = store.create_project("Book".into()).await.expect("project");
        store
            .set_project_tool_prefs(p.id, json!({ "enabled": ["read_file"] }))
            .await
            .expect("prefs");
        for i in 0..7 {
            store
                .create_chat_in_project(
                    p.id,
                    NewChat {
                        title: format!("Chat {i}"),
                        ..Default::default()
                    },
                )
                .await
                .expect("chat");
        }
        let first_five = store.list_project_chats(p.id, 5, 0).await.unwrap();
        let all = store.list_project_chats(p.id, 0, 0).await.unwrap();
        assert_eq!(first_five.len(), 5);
        assert_eq!(all.len(), 7);
        let proj = store.get_project(p.id).await.unwrap().unwrap();
        assert_eq!(proj.chats, 7);
    }
}
