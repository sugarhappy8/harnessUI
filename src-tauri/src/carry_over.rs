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
//!   Approved folders and Allow all are NOT copied: the new chat asks again.
//! - The old chat is not changed. A new chat that cannot be finished is deleted, so no
//!   half-made chat is left.

use serde::Serialize;
use tauri::State;

use crate::chat::{NEW_CHAT_TITLE, TurnSlot, chat_dto, text_content, visible_summary};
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

/// The new chat's first line, shown above the divider that stands for the summary.
fn continued_note(old_title: &str) -> String {
    let title = visible_summary(old_title);
    format!(
        "This chat carries on from \u{201c}{title}\u{201d}. The earlier messages were summarised."
    )
}

/// Makes the new chat from `old` and the written `summary`: steps 5 to 8 of the command.
/// A failure after the chat exists deletes it again.
async fn carry_over(
    store: &store::Store,
    old: &store::Chat,
    summary: String,
) -> AppResult<store::Chat> {
    let new = store
        .create_chat(store::NewChat {
            title: continued_title(&old.title),
            model_ref: old.model_ref.clone(),
            system_prompt: old.system_prompt.clone(),
        })
        .await?;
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
                tool_prefs: Some(old.tool_prefs.clone()),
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
            content: text_content(&note),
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
    for pin in store.pins_for_chat(old.id).await? {
        if pin.chat_id.is_some() {
            store.add_pin(new, false, pin.text).await?;
        }
    }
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
    let req = TurnRequest {
        reply_to: chat.leaf_message_id.unwrap_or(store::MessageId(0)),
        chat,
        user_message_id: None,
        client: target.client,
        model_ref: target.model_ref,
        caps,
        template,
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
    let summary = match written {
        Ok(text) => text,
        Err(agent::turn::TurnStatus::Stopped) => {
            return Err(AppError::new("cancelled", "Stopped.", "", String::new()));
        }
        Err(other) => {
            let next = if target.local {
                "Start a new chat instead, or let this model remember more in Model settings."
            } else {
                "Start a new chat instead."
            };
            return Err(AppError::new(
                "summary_failed",
                "Could not summarise this chat.",
                next,
                format!("{other:?}"),
            ));
        }
    };
    let new = carry_over(&state.store, &req.chat, summary).await?;
    drop(slot);
    Ok(ContinuedChatDto {
        chat: chat_dto(&new),
    })
}
