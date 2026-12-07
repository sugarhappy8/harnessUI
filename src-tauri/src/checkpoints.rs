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
    fn undo_is_refused_while_a_reply_is_written() {
        let body = include_str!("checkpoints.rs")
            .split_once("pub async fn undo_reply_changes(")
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
