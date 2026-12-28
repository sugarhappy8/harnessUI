//! Quick ask IPC commands callable from `quickask` (and `main`; 0.7.0 C15.2c).
//!
//! Security invariants:
//! - Every command enforces `only_windows(label, &[MAIN_WINDOW, QUICKASK_WINDOW])`.
//! - Clipboard text is read in Rust only when requested (`quickask_peek` or `include_copied`).
//! - Questions and clipboard text are never logged.
//! - Turns run strictly on the loaded local model with `TurnOptions { tools_off: true, .. }`.
//! - `quickask_continue` refuses any chat whose `startedBy` is not `"quickAsk"`.

use serde::Serialize;
use serde_json::json;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::error::{AppError, AppResult};
use crate::quickask::{OPEN_CHAT_EVENT, QUICKASK_WINDOW};
use crate::state::AppState;
use crate::turns::TurnStreamEvent;

const MAX_QUESTION_CHARS: usize = 20_000;
const MAX_COPIED_CHARS: usize = 20_000;
const PEEK_PREVIEW_CHARS: usize = 200;

fn check_window(label: &str) -> AppResult<()> {
    crate::commands::only_windows(label, &[crate::MAIN_WINDOW, QUICKASK_WINDOW])
}

/// Preview of plain clipboard text shown inside Quick ask before sending.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPeekDto {
    pub chars: usize,
    pub preview: String,
}

/// Result of `quickask_ask`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAskResultDto {
    pub chat_id: i64,
}

/// Builds the user message text for Quick ask, appending copied clipboard text in a safe
/// backtick fence when `copied` is provided (0.7.0 C15.2c).
pub(crate) fn compose_quickask_prompt(question: &str, copied: Option<&str>) -> String {
    let q = question.trim();
    let Some(raw) = copied.map(str::trim).filter(|s| !s.is_empty()) else {
        return q.to_string();
    };
    let clipped: String = raw.chars().take(MAX_COPIED_CHARS).collect();
    let fence = crate::chat::safe_backtick_fence(&clipped);
    format!("{q}\n\nCopied text:\n{fence}\n{clipped}\n{fence}")
}

/// What the box starts with, for a box that was not listening yet when it was opened.
#[tauri::command]
pub async fn quickask_opened_state(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> AppResult<crate::quickask::QuickAskOpenedPayload> {
    check_window(window.label())?;
    Ok(crate::quickask::opened_state(&app).await)
}

/// Reads plain clipboard text in Rust and returns its length and first 200 characters.
#[tauri::command]
pub async fn quickask_peek(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> AppResult<ClipboardPeekDto> {
    check_window(window.label())?;
    let text = app.clipboard().read_text().unwrap_or_default();
    let chars = text.chars().count();
    let preview: String = text.chars().take(PEEK_PREVIEW_CHARS).collect();
    Ok(ClipboardPeekDto { chars, preview })
}

/// Asks the currently loaded local model a question with tools off, creating a real chat
/// tagged `startedBy: "quickAsk"` and streaming the answer over `on_event`.
#[tauri::command]
pub async fn quickask_ask(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    question: String,
    include_copied: bool,
    on_event: Channel<TurnStreamEvent>,
) -> AppResult<QuickAskResultDto> {
    check_window(window.label())?;
    let trimmed = question.trim();
    if trimmed.is_empty() {
        return Err(AppError::bad_request("Type a question first."));
    }
    if trimmed.chars().count() > MAX_QUESTION_CHARS {
        return Err(AppError::bad_request(
            "That's too long for quick ask. Keep it under 20,000 characters.",
        ));
    }
    // Check busy BEFORE creating any chat so a busy slot leaves no orphan row.
    if state.generation.running_chat().is_some() {
        return Err(AppError::new(
            "busy",
            "A reply is already being generated.",
            "Wait for it to finish or press Stop.",
            String::new(),
        ));
    }

    let status = state.runtime.status();
    let model_path = matches!(status.state, crate::dto::RuntimeStateDto::Ready)
        .then_some(status.model_path)
        .flatten()
        .ok_or_else(|| {
            AppError::new(
                "model_not_loaded",
                "No chat model is loaded right now.",
                "Open harnessUI and load a local model first.",
                String::new(),
            )
        })?;
    let model_ref = format!("local:{model_path}");
    let target = crate::chat::target_for(&state, Some(&model_ref), false).await?;

    let copied = if include_copied {
        app.clipboard().read_text().ok()
    } else {
        None
    };
    let full_prompt = compose_quickask_prompt(trimmed, copied.as_deref());
    let title: String = trimmed.chars().take(60).collect();

    let chat_id = state
        .store
        .create_chat(store::NewChat {
            title,
            model_ref: Some(model_ref.clone()),
            system_prompt: None,
        })
        .await?;
    let prefs_val = serde_json::to_value(crate::turns::ChatTools {
        started_by: Some("quickAsk".into()),
        ..Default::default()
    })
    .unwrap_or_else(|_| json!({ "startedBy": "quickAsk" }));
    let _ = state
        .store
        .update_chat(
            chat_id,
            store::ChatPatch {
                tool_prefs: Some(prefs_val),
                ..Default::default()
            },
        )
        .await;

    let slot = match crate::chat::TurnSlot::take(&state.generation, chat_id, Some(&app)) {
        Ok(s) => s,
        Err(err) => {
            let _ = state.store.delete_chat(chat_id).await;
            return Err(err);
        }
    };

    let user_msg_id = state
        .store
        .insert_message(store::NewMessage {
            chat_id,
            parent_id: None,
            role: store::Role::User,
            content: json!([{ "type": "text", "text": full_prompt }]),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: full_prompt,
        })
        .await?;

    let chat = state
        .store
        .get_chat(chat_id)
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    let res = crate::chat::generate_with_options(
        &app,
        &state,
        &chat,
        user_msg_id,
        Some(user_msg_id),
        target,
        crate::turns::TurnOptions {
            tools_off: true,
            keep_leaf: false,
            scheduled: false,
        },
        on_event,
        slot,
    )
    .await;
    res?;
    Ok(QuickAskResultDto { chat_id: chat_id.0 })
}

/// Stops an in-flight Quick ask turn.
#[tauri::command]
pub async fn quickask_stop(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<()> {
    check_window(window.label())?;
    state.generation.cancel();
    Ok(())
}

/// Opens a Quick ask chat in the main window and hides the floating box.
/// Refuses any chat whose `startedBy` is not `"quickAsk"`.
#[tauri::command]
pub async fn quickask_continue(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
) -> AppResult<()> {
    check_window(window.label())?;
    let chat = state
        .store
        .get_chat(store::ChatId(chat_id))
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    let prefs: crate::turns::ChatTools =
        serde_json::from_value(chat.tool_prefs).unwrap_or_default();
    if prefs.started_by.as_deref() != Some("quickAsk") {
        return Err(AppError::bad_request(
            "Quick ask can only open chats it started.",
        ));
    }
    if let Some(main) = app.get_webview_window(crate::MAIN_WINDOW) {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
    let _ = app.emit_to(crate::MAIN_WINDOW, OPEN_CHAT_EVENT, chat_id);
    crate::quickask::hide(&app);
    Ok(())
}

/// Hides the Quick ask floating box (or brings the main window forward when `open_main` is set).
#[tauri::command]
pub async fn quickask_hide(
    window: tauri::WebviewWindow,
    app: AppHandle,
    open_main: Option<bool>,
) -> AppResult<()> {
    check_window(window.label())?;
    crate::quickask::hide(&app);
    if open_main.unwrap_or(false)
        && let Some(main) = app.get_webview_window(crate::MAIN_WINDOW)
    {
        let _ = main.unminimize();
        let _ = main.show();
        let _ = main.set_focus();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_prompt_fences_clipboard_with_longer_backticks() {
        let out = compose_quickask_prompt("Explain this", Some("Use ```rust\ncode\n```"));
        assert!(out.contains("````\nUse ```rust"));
        assert!(out.ends_with("````"));
    }

    #[test]
    fn compose_prompt_without_clipboard_returns_trimmed_question() {
        assert_eq!(compose_quickask_prompt("  Hi?  ", None), "Hi?");
        assert_eq!(compose_quickask_prompt("Hi?", Some("   ")), "Hi?");
    }
}
