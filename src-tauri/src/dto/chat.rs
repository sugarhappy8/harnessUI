//! Chat, message, tool-call, and reply-change DTOs.

use serde::{Deserialize, Serialize};
use store::{ChatId, MessageId, ProjectId};

use crate::error::AppError;
use crate::load_settings::ThinkingLimit;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSummaryDto {
    pub id: ChatId,
    pub title: String,
    pub updated_at: i64,
    pub snippet: Option<String>,
    pub pinned_at: Option<i64>,
    pub project_id: Option<ProjectId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// [1.1.0 V1] The chat is archived: the list leaves it out unless it is asked for.
    pub archived: bool,
}

/// [1.1.0 V1] What the models have written, from `chat_usage_stats`. Every number is counted on
/// this computer from its own chats.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUsageStatsDto {
    /// Messages the models wrote: a reply that used tools is one for each step.
    pub replies: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub thinking_ms: u64,
    /// The model that wrote most first.
    pub models: Vec<ChatModelUsageDto>,
}

/// [1.1.0 V1] One model's row of [`ChatUsageStatsDto`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatModelUsageDto {
    /// `None` for the replies that do not say which model wrote them.
    pub model_ref: Option<String>,
    pub replies: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub thinking_ms: u64,
    /// Unix ms.
    pub last_used_at: i64,
    /// Weighted by how long each reply took; `None` when no reply recorded its speed.
    pub tokens_per_second: Option<f64>,
}

impl From<store::ChatUsageStats> for ChatUsageStatsDto {
    fn from(s: store::ChatUsageStats) -> Self {
        Self {
            replies: s.replies,
            prompt_tokens: s.prompt_tokens,
            completion_tokens: s.completion_tokens,
            thinking_ms: s.thinking_ms,
            models: s
                .models
                .into_iter()
                .map(|m| ChatModelUsageDto {
                    model_ref: m.model_ref,
                    replies: m.replies,
                    prompt_tokens: m.prompt_tokens,
                    completion_tokens: m.completion_tokens,
                    thinking_ms: m.thinking_ms,
                    last_used_at: m.last_used_at,
                    tokens_per_second: m.tokens_per_second,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatDto {
    pub id: ChatId,
    pub title: String,
    pub model_ref: Option<String>,
    pub system_prompt: Option<String>,
    pub leaf_message_id: Option<MessageId>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Thinking is on for this chat (when the model can think).
    pub thinking: bool,
    /// [0.6.0 C18] Per-chat thinking level (`short`, `medium`, `long`); `None` follows the
    /// model's own setting (or is Off when `thinking` is false).
    pub thinking_level: Option<ThinkingLimit>,
    /// The folder the user chose for relative paths; `None` means the first approved
    /// folder. A turn uses it only while it is still approved for the chat.
    pub working_folder: Option<String>,
    /// [0.0.7 P5] Where the chat's messages go when its model is on an endpoint on the
    /// internet (the header's "Cloud" mark): the endpoint's host. `None` for a model on this
    /// computer or the local network.
    pub cloud_host: Option<String>,
    /// [0.0.7 P5] The chat's model is on an endpoint whose thinking the app switches
    /// (Claude), so the header offers Thinking on and off for it.
    pub endpoint_thinking: bool,
    /// [0.0.7 P5] ...but the model's thinking cannot stop, so "off" asks it to think little
    /// (the header says "Low").
    pub endpoint_thinking_low: bool,
    /// [0.6.0 E4.2] Whether this chat uses the saved browser profile instead of its own
    /// memory-only browser context.
    pub browser_keep_signins: bool,
    /// [0.6.0 CN1.8b] Paired computer mark when this chat's model runs on another of the
    /// owner's computers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<ChatComputerMarkDto>,
    /// [0.6.5 C3] The project this chat belongs to, if any.
    pub project_id: Option<ProjectId>,
    /// [1.1.0 V1] The chat is archived: the list leaves it out unless it is asked for.
    pub archived: bool,
}

/// [0.6.0 CN1.8b] The paired computer running a chat's model (for the chat header chip).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatComputerMarkDto {
    pub name: String,
    pub route: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: MessageId,
    pub parent_id: Option<MessageId>,
    pub role: String,
    pub text: String,
    pub reasoning: Option<String>,
    /// [0.6.0 C18] How long the model thought before answering, in ms (`None` for older
    /// replies or replies without reasoning).
    pub thinking_ms: Option<i64>,
    pub status: String,
    pub model_ref: Option<String>,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
    pub tokens_per_second: Option<f64>,
    pub error: Option<AppError>,
    pub created_at: i64,
    pub sibling_ids: Vec<MessageId>,
    /// Attached images, shown through `get_attachment`.
    pub image_ids: Vec<i64>,
    /// Attached text and PDF files.
    pub documents: Vec<DocumentRef>,
    /// Tool calls the model made in this message.
    pub tool_calls: Vec<ToolCallDto>,
    /// For a tool message: the result.
    pub tool_result: Option<ToolResultDto>,
    /// For a user message: the files and definitions it mentioned (shown as chips).
    #[serde(default)]
    pub mentions: Vec<crate::mentions::MentionRef>,
    /// [0.4.0 A3] The first line of a chat made by "Summarise and continue in a new chat": the
    /// title of the chat it carries on from. The chat shows it as a note of the app, not as a
    /// message the person wrote.
    pub carried_from: Option<String>,
    /// [0.4.0 B1] For the first message of a reply that changed files: what it changed, for
    /// the "Undo file changes" row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<ReplyChangesDto>,
}

/// [0.4.0 B1] What a reply did to files (`tools::checkpoint`). Paths are shown with
/// invisible characters made visible, like the paths on approval cards.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyChangesDto {
    pub files: Vec<ChangedFileDto>,
    pub others: Vec<OtherChangeDto>,
    pub undone: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFileDto {
    pub path: String,
    pub name: String,
    /// `created`, `edited` or `deleted`.
    pub change: &'static str,
    /// A copy exists, so the file can be put back.
    pub copy: bool,
    pub trashed: bool,
    pub undone: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherChangeDto {
    /// `folderDeleted` or `moved`.
    pub kind: &'static str,
    pub path: String,
    pub to: Option<String>,
}

impl From<tools::checkpoint::ReplyChanges> for ReplyChangesDto {
    fn from(r: tools::checkpoint::ReplyChanges) -> Self {
        use tools::checkpoint::{Change, OtherKind};
        let see = |s: &str| policy::sanitize::visible(s);
        Self {
            files: r
                .files
                .into_iter()
                .map(|f| ChangedFileDto {
                    path: see(&f.path),
                    name: see(&f.name),
                    change: match f.change {
                        Change::Created => "created",
                        Change::Edited => "edited",
                        Change::Deleted => "deleted",
                    },
                    copy: f.copy,
                    trashed: f.trashed,
                    undone: f.undone,
                })
                .collect(),
            others: r
                .others
                .into_iter()
                .map(|o| OtherChangeDto {
                    kind: match o.kind {
                        OtherKind::FolderDeleted => "folderDeleted",
                        OtherKind::Moved => "moved",
                    },
                    path: see(&o.path),
                    to: o.to.as_deref().map(see),
                })
                .collect(),
            undone: r.undone,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallDto {
    pub id: String,
    pub name: String,
    pub arguments: serde_json::Value,
    pub recovered: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolResultDto {
    pub call_id: String,
    pub name: String,
    pub status: String,
    pub text: String,
    pub image_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatDetailDto {
    pub chat: ChatDto,
    pub messages: Vec<MessageDto>,
    /// [0.0.5 memory] The summary the model gets instead of the earlier messages of the
    /// shown branch, if there is one.
    pub summary: Option<EarlierSummaryDto>,
}

/// [0.0.5 memory] A summary of earlier messages, for the line the chat draws under the last
/// message it stands for ("Above this line, the model sees a summary instead of the
/// messages. Show summary").
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EarlierSummaryDto {
    /// The newest message it stands for; every message above it on the branch is covered.
    pub last_message_id: store::MessageId,
    /// What the model wrote. Model output: the chat shows it as plain text, never markup.
    pub text: String,
}
