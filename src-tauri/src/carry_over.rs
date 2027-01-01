//! [0.4.0 A3] "Summarise and continue in a new chat": what a chat that is too long even after
//! the app's own summarising offers.
//!
//! What must hold:
//!
//! - The summary is written by the chat's own model through the same client as a turn
//!   (`agent::summarise_chat`, the loop's stage 2 with no tools and no pinned text in its
//!   requests). Nothing new leaves the computer.
//! - The command holds the chat's [`TurnSlot`] while it works, taken before anything slow, so
//!   the Stop button stops it and no reply starts in that chat meanwhile.
//! - The new chat gets the old chat's model, system prompt, tool switches and working folder,
//!   its own pinned instructions (an "every chat" pin applies to it by itself) and its task.
//!   Approved folders and Allow all are NOT copied: the new chat asks again. The tool switches
//!   are written in the same insert as the chat, so an app that quits before the rest is copied
//!   never leaves a chat with the usual tools.
//! - The old chat is not changed. A new chat that cannot be finished is deleted, so no
//!   half-made chat is left.

use serde::Serialize;
use tauri::State;

use crate::chat::{NEW_CHAT_TITLE, TurnSlot, chat_dto, visible_summary};
use crate::commands::only_main_window;
use crate::dto::ChatDto;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::turns::{Assembly, TurnRequest};

#[cfg(test)]
mod tests;

/// The longest title the app makes from a message (as `send_message` does).
const TITLE_CHARS: usize = 48;
const CONTINUED: &str = " (continued)";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContinuedChatDto {
    pub chat: ChatDto,
}

/// The new chat's title: the old one with " (continued)", cut to 48 characters (never half a
/// character); a chat still named "New chat" keeps that name.
fn continued_title(old: &str) -> String {
    if old == NEW_CHAT_TITLE {
        return old.to_owned();
    }
    format!("{old}{CONTINUED}")
        .chars()
        .take(TITLE_CHARS)
        .collect()
}

/// The old chat's title as the new chat's first line names it (hidden characters shown).
fn carried_from(old_title: &str) -> String {
    visible_summary(old_title)
}

/// The new chat's first line, shown above the divider that stands for the summary. Stored as
/// text for the chat's search (and any reader that knows no better); the chat shows it as an
/// app note worded by `CHAT_WORDS.carriedNote` (src/lib/words.ts), never as something the
/// person said: the message carries `carried_from`, the title it names (see `anchor_content`).
fn continued_note(old_title: &str) -> String {
    let title = carried_from(old_title);
    format!(
        "This chat carries on from \u{201c}{title}\u{201d}. The earlier messages were summarised."
    )
}

/// The anchor message's content: its text, marked with the chat it carries on from.
fn anchor_content(old_title: &str) -> serde_json::Value {
    serde_json::json!([{
        "type": "text",
        "text": continued_note(old_title),
        "carried_from": carried_from(old_title),
    }])
}

/// Makes the new chat from `old` and the written `summary`: steps 5 to 8 of the command.
/// A failure after the chat exists deletes it again.
async fn carry_over(
    store: &store::Store,
    old: &store::Chat,
    summary: String,
) -> AppResult<store::Chat> {
    let new_chat = store::NewChat {
        title: continued_title(&old.title),
        model_ref: old.model_ref.clone(),
        system_prompt: old.system_prompt.clone(),
    };
    // The person starts the new chat, whatever started the old one (a schedule, Quick ask).
    let mut tool_prefs = old.tool_prefs.clone();
    if let Some(prefs) = tool_prefs.as_object_mut() {
        prefs.remove("startedBy");
    }
    let new = match old.project_id {
        Some(project_id) => {
            store
                .create_chat_in_project_with_tools(project_id, new_chat, tool_prefs)
                .await?
        }
        None => store.create_chat_with_tools(new_chat, tool_prefs).await?,
    };
    match fill(store, old, new, summary).await {
        Ok(()) => store
            .get_chat(new)
            .await?
            .ok_or_else(|| AppError::not_found("chat")),
        Err(e) => {
            let _ = store.delete_chat(new).await;
            Err(e)
        }
    }
}

async fn fill(
    store: &store::Store,
    old: &store::Chat,
    new: store::ChatId,
    summary: String,
) -> AppResult<()> {
    store
        .update_chat(
            new,
            store::ChatPatch {
                // [0.6.5 C3.3b] Keep the model that wrote the summary even if the project's
                // default model is different.
                model_ref: Some(old.model_ref.clone()),
                working_folder: Some(old.working_folder.clone()),
                ..Default::default()
            },
        )
        .await?;
    // The summary must name a message of its own chat, so the new chat starts with one line
    // that says where it comes from; the divider under it is where the summary takes over.
    let note = continued_note(&old.title);
    let anchor = store
        .insert_message(store::NewMessage {
            chat_id: new,
            parent_id: None,
            role: store::Role::User,
            content: anchor_content(&old.title),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: note,
        })
        .await?;
    store
        .insert_summary(store::NewSummary {
            chat_id: new,
            last_message_id: anchor,
            text: summary,
        })
        .await?;
    crate::pinned::copy_chat_pins(store, old.id, new).await?;
    if let Some(task) = store.get_task(old.id).await? {
        store
            .change_task(new, move |slot| {
                // What the user changed, paused or marked done "since the model last saw it"
                // is about the old chat's turns: it does not fire in the new chat. Whose
                // words the goal and the steps are stays.
                let user = store::UserMarks {
                    changed: Vec::new(),
                    paused: false,
                    done: false,
                    ..task.state.user.clone()
                };
                *slot = Some(store::Task {
                    chat_id: new,
                    status: task.status,
                    updated_at: crate::task::now_ms(),
                    state: store::TaskState { user, ..task.state },
                });
            })
            .await?;
    }
    Ok(())
}

/// Summarises the chat with its own model and starts a new chat from the summary.
#[tauri::command]
pub async fn continue_in_new_chat(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    chat_id: store::ChatId,
) -> AppResult<ContinuedChatDto> {
    only_main_window(window.label())?;
    let slot = TurnSlot::take(&state.generation, chat_id, Some(&app))?;
    let chat = state
        .store
        .get_chat(chat_id)
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    let target = crate::chat::target_for(&state, chat.model_ref.as_deref(), false).await?;
    let (caps, template) = crate::chat::turn_settings(&state, &target);
    // The summary is written with the model of this chat: it counts as using it, like a reply.
    let _busy = crate::runtime_manager::use_local_model(
        &state,
        &target.model_ref,
        crate::state::BusyKind::ChatTurn,
        &slot.cancel,
    );
    let req = TurnRequest {
        reply_to: chat.leaf_message_id.unwrap_or(store::MessageId(0)),
        chat,
        user_message_id: None,
        client: target.client,
        model_ref: target.model_ref,
        caps,
        template,
        options: Default::default(),
    };
    let assembled = crate::turns::assemble(&app, &req, Assembly::Preview).await?;
    let mut input = assembled.input;
    input.app_notes.clear();
    let sanitizer = agent::prompt::Sanitizer::for_endpoint(&req.client).await;
    // No tool is described, listed or run to write a summary.
    let listed = crate::context_cmd::Listed {
        infos: Vec::new(),
        kept_back: Vec::new(),
        host: state.host.clone(),
    };
    let written =
        agent::summarise_chat(&req.client, &listed, &sanitizer, input, slot.cancel.clone()).await;
    finish(&state.store, slot, &req.chat, written, target.local).await
}

/// What a summary that could not be written says: `cancelled` for the Stop button (the chat
/// goes quiet), else `summary_failed` with the way on that fits the chat's model (a local
/// model can be given more memory; one on an endpoint cannot).
fn summary_error(status: &agent::turn::TurnStatus, local: bool) -> AppError {
    if matches!(status, agent::turn::TurnStatus::Stopped) {
        return AppError::new("cancelled", "Stopped.", "", String::new());
    }
    let next = if local {
        "Start a new chat instead, or let this model remember more in Model settings."
    } else {
        "Start a new chat instead."
    };
    AppError::new(
        "summary_failed",
        "Could not summarise this chat.",
        next,
        format!("{status:?}"),
    )
}

/// The end of the command: the written summary (or why there is none) becomes the new chat.
/// The chat's slot is held to the end, so no reply starts in the old chat until the new chat
/// exists (or the command failed), and is given back on every way out.
async fn finish(
    store: &store::Store,
    slot: TurnSlot<'_>,
    old: &store::Chat,
    written: Result<String, agent::turn::TurnStatus>,
    local: bool,
) -> AppResult<ContinuedChatDto> {
    let summary = written.map_err(|status| summary_error(&status, local))?;
    let new = carry_over(store, old, summary).await?;
    drop(slot);
    Ok(ContinuedChatDto {
        chat: chat_dto(&new),
    })
}
