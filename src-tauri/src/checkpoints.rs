//! "Undo file changes" (0.4.0 B1): puts back what a reply changed in files, from the copies
//! the app kept before each change (`tools::checkpoint`).

use serde::Serialize;
use tauri::State;

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use store::{ChatId, MessageId};

/// What an undo did, as the webview shows it (src/lib/types.ts `UndoReport`).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UndoReportDto {
    pub restored: Vec<String>,
    pub removed: Vec<String>,
    pub skipped: Vec<SkippedDto>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkippedDto {
    pub path: String,
    /// `changedSince`, `noCopy`, `copyMissing`, `alreadyUndone` or `failed`.
    pub why: &'static str,
    pub detail: Option<String>,
}

impl From<tools::checkpoint::UndoReport> for UndoReportDto {
    fn from(r: tools::checkpoint::UndoReport) -> Self {
        use tools::checkpoint::SkipWhy;
        let see = |s: &str| policy::sanitize::visible(s);
        Self {
            restored: r.restored.iter().map(|p| see(p)).collect(),
            removed: r.removed.iter().map(|p| see(p)).collect(),
            skipped: r
                .skipped
                .into_iter()
                .map(|s| {
                    let (why, detail) = match s.why {
                        SkipWhy::ChangedSince => ("changedSince", None),
                        SkipWhy::NoCopy => ("noCopy", None),
                        SkipWhy::CopyMissing => ("copyMissing", None),
                        SkipWhy::AlreadyUndone => ("alreadyUndone", None),
                        SkipWhy::Failed(d) => ("failed", Some(see(&d))),
                    };
                    SkippedDto {
                        path: see(&s.path),
                        why,
                        detail,
                    }
                })
                .collect(),
        }
    }
}

/// Puts back the files the reply that starts with `first_message_id` changed. A file the
/// person changed afterwards is left alone; a file the reply made goes to the Trash.
#[tauri::command]
pub async fn undo_reply_changes(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    chat_id: ChatId,
    first_message_id: MessageId,
) -> AppResult<UndoReportDto> {
    crate::commands::only_main_window(window.label())?;
    if state.generation.running_chat().is_some() {
        return Err(AppError::bad_request(
            "A reply is being written. Undo its file changes when it has finished.",
        ));
    }
    let message = state
        .store
        .get_message(first_message_id)
        .await?
        .filter(|m| m.chat_id == chat_id)
        .ok_or_else(|| AppError::not_found("message"))?;
    let cp = state.checkpoints.clone();
    let report = tokio::task::spawn_blocking(move || {
        cp.undo(chat_id.0, message.id.0, &tools::Disposal::Trash)
    })
    .await
    .map_err(|e| AppError::bad_request(e.to_string()))?;
    Ok(report.into())
}

/// Puts back the files undone by [`undo_reply_changes`] that are still exactly as Undo left
/// them (0.6.5 B8.2). Refused while a reply is being written.
#[tauri::command]
pub async fn redo_reply_changes(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    chat_id: ChatId,
    first_message_id: MessageId,
) -> AppResult<UndoReportDto> {
    crate::commands::only_main_window(window.label())?;
    if state.generation.running_chat().is_some() {
        return Err(AppError::bad_request(
            "A reply is being written. Redo its file changes when it has finished.",
        ));
    }
    let message = state
        .store
        .get_message(first_message_id)
        .await?
        .filter(|m| m.chat_id == chat_id)
        .ok_or_else(|| AppError::not_found("message"))?;
    let cp = state.checkpoints.clone();
    let report = tokio::task::spawn_blocking(move || {
        cp.redo(chat_id.0, message.id.0, &tools::Disposal::Trash)
    })
    .await
    .map_err(|e| AppError::bad_request(e.to_string()))?;
    Ok(report.into())
}

/// Returns a unified diff for one text file changed by the reply starting at
/// `first_message_id` (0.6.5 B8.4).
#[tauri::command]
pub async fn reply_change_diff(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    chat_id: ChatId,
    first_message_id: MessageId,
    path: String,
) -> AppResult<String> {
    crate::commands::only_main_window(window.label())?;
    let message = state
        .store
        .get_message(first_message_id)
        .await?
        .filter(|m| m.chat_id == chat_id)
        .ok_or_else(|| AppError::not_found("message"))?;
    let cp = state.checkpoints.clone();
    let diff = tokio::task::spawn_blocking(move || cp.diff(chat_id.0, message.id.0, &path))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    diff.map_err(|err| {
        use tools::checkpoint::DiffError;
        match err {
            DiffError::NotInReply => AppError::new(
                "diff_not_in_reply",
                "That file was not changed in this reply.",
                String::new(),
                String::new(),
            ),
            DiffError::NoCopy => AppError::new(
                "diff_no_copy",
                "No copy of this file was kept, so its changes can't be shown.",
                String::new(),
                String::new(),
            ),
            DiffError::ChangedSince => AppError::new(
                "diff_changed_since",
                "This file changed after the reply, so its changes can't be shown.",
                String::new(),
                String::new(),
            ),
            DiffError::NotText => AppError::new(
                "diff_not_text",
                "This file is not text, so its changes can't be shown.",
                String::new(),
                String::new(),
            ),
            DiffError::TooLarge => AppError::new(
                "diff_too_large",
                "This file is too large to show its changes.",
                String::new(),
                String::new(),
            ),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The command is the main window's alone: granted there only, registered, and it
    /// checks the calling window first.
    #[test]
    fn undo_reply_changes_is_for_the_main_window_only() {
        assert!(include_str!("../capabilities/main.json").contains("\"allow-undo-reply-changes\""));
        for other in [
            include_str!("../capabilities/overlay.json"),
            include_str!("../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("undo-reply-changes"));
        }
        assert!(
            include_str!("../commands.list")
                .lines()
                .any(|l| l.trim() == "undo_reply_changes")
        );
        assert!(include_str!("lib.rs").contains("checkpoints::undo_reply_changes,"));
        let body = include_str!("checkpoints.rs")
            .split_once("pub async fn undo_reply_changes(")
            .unwrap()
            .1;
        let body = body.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }

    #[test]
    fn redo_reply_changes_is_for_the_main_window_only() {
        assert!(include_str!("../capabilities/main.json").contains("\"allow-redo-reply-changes\""));
        for other in [
            include_str!("../capabilities/overlay.json"),
            include_str!("../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("redo-reply-changes"));
        }
        assert!(
            include_str!("../commands.list")
                .lines()
                .any(|l| l.trim() == "redo_reply_changes")
        );
        assert!(include_str!("lib.rs").contains("checkpoints::redo_reply_changes,"));
        let body = include_str!("checkpoints.rs")
            .split_once("pub async fn redo_reply_changes(")
            .unwrap()
            .1;
        let body = body.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }

    #[test]
    fn reply_change_diff_is_for_the_main_window_only() {
        assert!(include_str!("../capabilities/main.json").contains("\"allow-reply-change-diff\""));
        for other in [
            include_str!("../capabilities/overlay.json"),
            include_str!("../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("reply-change-diff"));
        }
        assert!(
            include_str!("../commands.list")
                .lines()
                .any(|l| l.trim() == "reply_change_diff")
        );
        assert!(include_str!("lib.rs").contains("checkpoints::reply_change_diff,"));
        let body = include_str!("checkpoints.rs")
            .split_once("pub async fn reply_change_diff(")
            .unwrap()
            .1;
        let body = body.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    }

    #[test]
    fn undo_is_refused_while_a_reply_is_written() {
        let body = include_str!("checkpoints.rs")
            .split_once("pub async fn undo_reply_changes(")
            .unwrap()
            .1;
        assert!(body.contains("state.generation.running_chat().is_some()"));
    }

    #[test]
    fn redo_is_refused_while_a_reply_is_written() {
        let body = include_str!("checkpoints.rs")
            .split_once("pub async fn redo_reply_changes(")
            .unwrap()
            .1;
        assert!(body.contains("state.generation.running_chat().is_some()"));
    }

    #[test]
    fn the_report_dto_uses_the_webview_names() {
        let r = tools::checkpoint::UndoReport {
            restored: vec!["a".into()],
            removed: vec![],
            skipped: vec![tools::checkpoint::Skipped {
                path: "b".into(),
                why: tools::checkpoint::SkipWhy::ChangedSince,
            }],
        };
        let v = serde_json::to_value(UndoReportDto::from(r)).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "restored": ["a"],
                "removed": [],
                "skipped": [{"path": "b", "why": "changedSince", "detail": null}]
            })
        );
    }

    #[test]
    fn the_changes_dto_uses_the_webview_names() {
        let r = tools::checkpoint::ReplyChanges {
            first_message_id: 3,
            files: vec![tools::checkpoint::ChangedFile {
                path: "/x/a.txt".into(),
                name: "a.txt".into(),
                change: tools::checkpoint::Change::Edited,
                copy: true,
                trashed: false,
                undone: false,
            }],
            others: vec![tools::checkpoint::OtherChange {
                kind: tools::checkpoint::OtherKind::FolderDeleted,
                path: "/x/old".into(),
                to: None,
            }],
            undone: false,
        };
        let v = serde_json::to_value(crate::dto::ReplyChangesDto::from(r)).unwrap();
        assert_eq!(v["files"][0]["change"], "edited");
        assert_eq!(v["files"][0]["name"], "a.txt");
        assert_eq!(v["others"][0]["kind"], "folderDeleted");
        assert_eq!(v["undone"], false);
    }
}
