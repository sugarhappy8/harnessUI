//! Conversion between stored SQLite chat messages and agent turn history.

use agent::Role;
use agent::history::{CallRecord, HistoryMessage, Part, ResultRecord};
use serde_json::{Value, json};

use crate::error::AppResult;
use crate::state::AppState;

// ---- Storage format ---------------------------------------------------------------
//
// Message content is a JSON array of parts:
//   {"type":"text","text"}            {"type":"image","attachment_id"}
//   {"type":"document","attachment_id","name"}
//   {"type":"tool_calls","calls":[CallRecord]}
//   {"type":"tool_result","result":ResultRecord}

/// Stored content for an agent message (images from tool results are kept inline).
pub fn content_of(msg: &HistoryMessage) -> Value {
    let parts: Vec<Value> = msg
        .parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "text", "text": t}),
            Part::Image { mime, data_base64 } => {
                json!({"type": "inline_image", "mime": mime, "data": data_base64})
            }
            Part::ToolCalls(calls) => json!({"type": "tool_calls", "calls": calls}),
            Part::ToolResult(r) => json!({"type": "tool_result", "result": r}),
            Part::Attachment { name, text } => {
                json!({"type": "inline_document", "name": name, "text": text})
            }
        })
        .collect();
    Value::Array(parts)
}

/// The searchable text of a message.
pub fn search_text_of(msg: &HistoryMessage) -> String {
    msg.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text(t) => Some(t.clone()),
            Part::ToolResult(r) => Some(r.text.chars().take(2000).collect()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn role_of(r: store::Role) -> Role {
    match r {
        store::Role::System => Role::System,
        store::Role::User => Role::User,
        store::Role::Assistant => Role::Assistant,
        store::Role::Tool => Role::Tool,
    }
}

pub fn store_role(r: Role) -> store::Role {
    match r {
        Role::System => store::Role::System,
        Role::User => store::Role::User,
        Role::Assistant => store::Role::Assistant,
        Role::Tool => store::Role::Tool,
    }
}

/// Loads the chat path as agent history (attachments resolved to their data), sanitising any
/// stored `appNote` parts with `sanitizer` identically to `agent::turn::runner` (0.6.5 D3.1).
pub async fn history_of_with_sanitizer(
    state: &AppState,
    messages: &[store::Message],
    sanitizer: &agent::prompt::Sanitizer,
) -> AppResult<Vec<HistoryMessage>> {
    let mut out = Vec::new();
    for m in messages {
        let mut parts = Vec::new();
        let mut app_notes: Vec<String> = Vec::new();
        if let Some(arr) = m.content.as_array() {
            for p in arr {
                match p.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(t) = p.get("text").and_then(Value::as_str) {
                            parts.push(Part::Text(t.to_string()));
                        }
                    }
                    Some("image") => {
                        if let Some(id) = p.get("attachment_id").and_then(Value::as_i64) {
                            match crate::attachments::load_base64(state, id).await {
                                Ok((mime, data_base64)) => {
                                    parts.push(Part::Image { mime, data_base64 })
                                }
                                Err(_) => parts.push(Part::Text(
                                    "[an attached image is no longer available]".into(),
                                )),
                            }
                        }
                    }
                    Some("document") => {
                        if let Some(id) = p.get("attachment_id").and_then(Value::as_i64) {
                            let name = p
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("document")
                                .to_string();
                            let text = state
                                .store
                                .get_attachment(store::AttachmentId(id))
                                .await?
                                .and_then(|a| a.extracted_text)
                                .unwrap_or_default();
                            parts.push(Part::Attachment { name, text });
                        }
                    }
                    Some("inline_image") => {
                        let (Some(mime), Some(data)) = (
                            p.get("mime").and_then(Value::as_str),
                            p.get("data").and_then(Value::as_str),
                        ) else {
                            continue;
                        };
                        parts.push(Part::Image {
                            mime: mime.into(),
                            data_base64: data.into(),
                        });
                    }
                    Some("inline_document") => {
                        let name = p
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("document")
                            .to_string();
                        let text = p
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        parts.push(Part::Attachment { name, text });
                    }
                    Some("tool_calls") => {
                        if let Ok(calls) = serde_json::from_value::<Vec<CallRecord>>(
                            p.get("calls").cloned().unwrap_or_default(),
                        ) {
                            parts.push(Part::ToolCalls(calls));
                        }
                    }
                    Some("tool_result") => {
                        if let Ok(r) = serde_json::from_value::<ResultRecord>(
                            p.get("result").cloned().unwrap_or_default(),
                        ) {
                            parts.push(Part::ToolResult(r));
                        }
                    }
                    Some(crate::task::APP_NOTE_PART_TYPE) => {
                        if let Some(text) = p.get("text").and_then(Value::as_str)
                            && !text.trim().is_empty()
                        {
                            app_notes.push(text.to_owned());
                        }
                    }
                    _ => {}
                }
            }
        } else if let Some(t) = m.content.as_str() {
            parts.push(Part::Text(t.to_string()));
        }
        // [0.6.5 D3.1] Stored app notes appear after attachments, rendered identically to
        // `crates/agent/src/turn/runner.rs` so the request bytes stay unchanged across turns.
        if !app_notes.is_empty() {
            let rendered = app_notes
                .iter()
                .map(|note| format!("[App note] {}", sanitizer.clean(note.trim())))
                .collect::<Vec<_>>()
                .join("\n");
            parts.push(Part::Text(rendered));
        }
        // [0.0.6 pictures] a WebP picture stored by an earlier version becomes JPEG or PNG.
        crate::attachments::stored_pictures_for_model(&mut parts).await;
        out.push(HistoryMessage {
            role: role_of(m.role),
            parts,
            reasoning: m.reasoning.clone(),
            id: Some(m.id.0),
        });
    }
    Ok(out)
}

/// Loads the chat path as agent history using the generic sanitiser.
#[allow(dead_code)]
pub async fn history_of(
    state: &AppState,
    messages: &[store::Message],
) -> AppResult<Vec<HistoryMessage>> {
    history_of_with_sanitizer(state, messages, &agent::prompt::Sanitizer::generic()).await
}
