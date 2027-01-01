//! Chats, the message tree and history search.
//!
//! Messages form a tree through `parent_id`, so regenerate and edit-and-resend add a sibling
//! and keep the earlier branch (ARCHITECTURE.md section 8.2). `chats.leaf_message_id` marks
//! the branch the user is looking at; [`Store::current_path`] walks from it to the root.
//! The history invariant (every tool call has one result, no empty or trailing assistant
//! message) is enforced by the agent loop when it builds a request, not by this crate:
//! content is stored opaque.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Store;
use crate::error::StoreError;
use crate::ids::{
    ChatId, JsonColumn, MessageId, ProjectId, json_text, now_ms, sql_enum, sql_limit, sql_opt_text,
    sql_u64, update_columns,
};

sql_enum!(
    /// Who wrote a message.
    Role, "role" {
        /// The system prompt.
        System => "system",
        /// The person using the app.
        User => "user",
        /// The model.
        Assistant => "assistant",
        /// A tool result.
        Tool => "tool",
    }
);

sql_enum!(
    /// Lifecycle of a message.
    MessageStatus, "message status" {
        /// Tokens are still arriving.
        Streaming => "streaming",
        /// Finished normally.
        Complete => "complete",
        /// The user pressed Stop.
        Stopped => "stopped",
        /// Generation failed; see [`Message::error`].
        Error => "error",
    }
);

/// Input for [`Store::create_chat`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewChat {
    /// Display title.
    pub title: String,
    /// The model (or provider model) this chat uses, if chosen.
    pub model_ref: Option<String>,
    /// Per-chat system prompt; `None` uses the global default.
    pub system_prompt: Option<String>,
}

/// A row of `chats`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    /// Row id.
    pub id: ChatId,
    /// Display title.
    pub title: String,
    /// The model this chat uses.
    pub model_ref: Option<String>,
    /// Per-chat system prompt.
    pub system_prompt: Option<String>,
    /// Tip of the branch being shown; `None` for a chat with no messages.
    pub leaf_message_id: Option<MessageId>,
    /// Per-chat tool toggles (a JSON object, shape owned by the agent crate).
    pub tool_prefs: Value,
    /// Working folder for file and terminal tools.
    pub working_folder: Option<String>,
    /// Unix ms.
    pub created_at: i64,
    /// Unix ms of the last activity: creation or the newest message.
    pub updated_at: i64,
    /// Hidden from the default chat list.
    pub archived: bool,
    /// Unix ms when the chat was pinned to the top of the list, or `None`.
    pub pinned_at: Option<i64>,
    /// The project this chat belongs to, if any.
    pub project_id: Option<ProjectId>,
}

/// Input for [`Store::list_chats`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListChats {
    /// Search text: the words between its white space, in any order. A chat is found when its
    /// title holds every word, or one of its messages does. A word is a substring, in any case:
    /// full-text trigram search for 3 or more characters, a plain check for 1–2 characters.
    pub query: Option<String>,
    /// Maximum rows; 0 means no limit.
    pub limit: u32,
    /// Rows to skip.
    pub offset: u32,
    /// Include archived chats.
    pub include_archived: bool,
    /// Only archived chats, whatever `include_archived` says (1.1.0 V1).
    #[serde(default)]
    pub only_archived: bool,
    /// Only the chats of this project; `None` lists the chats of every project and of none.
    #[serde(default)]
    pub project_id: Option<ProjectId>,
}

/// One row of [`Store::list_chats`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSummary {
    /// Row id.
    pub id: ChatId,
    /// Display title.
    pub title: String,
    /// Unix ms of the last activity.
    pub updated_at: i64,
    /// Plain text around the match in the newest matching message (no markup; the UI
    /// highlights the query itself). `None` without a query or for a title-only match.
    pub snippet: Option<String>,
    /// Unix ms when the chat was pinned, or `None`.
    pub pinned_at: Option<i64>,
    /// The project this chat belongs to, if any.
    pub project_id: Option<ProjectId>,
    /// Optional origin tag from `tool_prefs.startedBy` (`"schedule"` or `"quickAsk"`).
    pub started_by: Option<String>,
    /// Hidden from the default chat list (1.1.0 V1).
    #[serde(default)]
    pub archived: bool,
}

/// Result of [`Store::messages_after_on_path`] (0.6.5 D6.2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessagesAfter {
    /// Messages strictly after `after_id` on the current path, oldest first.
    pub messages: Vec<Message>,
    /// Sibling ids for every message in `messages`.
    pub siblings: HashMap<MessageId, Vec<MessageId>>,
    /// Updated sibling ids for `after_id` itself.
    pub parent_sibling_ids: Vec<MessageId>,
}

/// Input for [`Store::update_chat`]. `None` leaves a field unchanged; for nullable columns
/// `Some(None)` clears it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatPatch {
    /// New model.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::ids::double_option"
    )]
    pub model_ref: Option<Option<String>>,
    /// New system prompt.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::ids::double_option"
    )]
    pub system_prompt: Option<Option<String>>,
    /// New tool toggles; must be a JSON object.
    pub tool_prefs: Option<Value>,
    /// New working folder.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::ids::double_option"
    )]
    pub working_folder: Option<Option<String>>,
    /// Archive or unarchive.
    pub archived: Option<bool>,
}

/// Input for [`Store::insert_message`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewMessage {
    /// The chat it belongs to.
    pub chat_id: ChatId,
    /// The message it answers; `None` for a root. Must be in the same chat.
    pub parent_id: Option<MessageId>,
    /// Author.
    pub role: Role,
    /// Array of content parts, stored as given.
    pub content: Value,
    /// Thinking text, if any.
    pub reasoning: Option<String>,
    /// Initial status (`Streaming` for a reply that is being generated).
    pub status: MessageStatus,
    /// The model that wrote it.
    pub model_ref: Option<String>,
    /// Plain-text projection indexed for history search.
    pub search_text: String,
}

/// Input for [`Store::update_message`]. `None` leaves a field unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MessagePatch {
    /// New content parts.
    pub content: Option<Value>,
    /// New thinking text.
    pub reasoning: Option<String>,
    /// New status.
    pub status: Option<MessageStatus>,
    /// Prompt token count reported by the server.
    pub prompt_tokens: Option<u64>,
    /// Completion token count reported by the server.
    pub completion_tokens: Option<u64>,
    /// Generation speed.
    pub tokens_per_second: Option<f64>,
    /// 0.5.0 C18.2: how long the model thought before it answered, in milliseconds; zero
    /// or more.
    pub thinking_ms: Option<i64>,
    /// Structured error for a failed message.
    pub error: Option<Value>,
    /// New plain-text projection for search.
    pub search_text: Option<String>,
}

/// A row of `messages`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// Row id.
    pub id: MessageId,
    /// The chat it belongs to.
    pub chat_id: ChatId,
    /// The message it answers.
    pub parent_id: Option<MessageId>,
    /// Author.
    pub role: Role,
    /// Array of content parts, as stored.
    pub content: Value,
    /// Thinking text.
    pub reasoning: Option<String>,
    /// Lifecycle state.
    pub status: MessageStatus,
    /// The model that wrote it.
    pub model_ref: Option<String>,
    /// Prompt token count.
    pub prompt_tokens: Option<u64>,
    /// Completion token count.
    pub completion_tokens: Option<u64>,
    /// Generation speed.
    pub tokens_per_second: Option<f64>,
    /// 0.5.0 C18.2: how long the model thought before it answered, in milliseconds. `None`
    /// when nobody timed it: a message written before 0.5.0, one with no thinking, and the
    /// person's own.
    pub thinking_ms: Option<i64>,
    /// Structured error.
    pub error: Option<Value>,
    /// Plain-text projection used for search.
    pub search_text: String,
    /// Unix ms.
    pub created_at: i64,
}

const CHAT_COLUMNS: &str = "id, title, model_ref, system_prompt, leaf_message_id, tool_prefs, \
     working_folder, created_at, updated_at, archived, pinned_at, project_id";

const MESSAGE_COLUMNS: &str = "m.id, m.chat_id, m.parent_id, m.role, m.content, m.reasoning, \
     m.status, m.model_ref, m.prompt_tokens, m.completion_tokens, m.tokens_per_second, m.error, \
     m.search_text, m.created_at, m.thinking_ms";

fn chat_from_row(row: &Row<'_>) -> rusqlite::Result<Chat> {
    Ok(Chat {
        id: row.get(0)?,
        title: row.get(1)?,
        model_ref: row.get(2)?,
        system_prompt: row.get(3)?,
        leaf_message_id: row.get(4)?,
        tool_prefs: row.get::<_, JsonColumn>(5)?.0,
        working_folder: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        archived: row.get(9)?,
        pinned_at: row.get(10)?,
        project_id: row.get(11)?,
    })
}

fn message_from_row(row: &Row<'_>) -> rusqlite::Result<Message> {
    Ok(Message {
        id: row.get(0)?,
        chat_id: row.get(1)?,
        parent_id: row.get(2)?,
        role: row.get(3)?,
        content: row.get::<_, JsonColumn>(4)?.0,
        reasoning: row.get(5)?,
        status: row.get(6)?,
        model_ref: row.get(7)?,
        prompt_tokens: row.get(8)?,
        completion_tokens: row.get(9)?,
        tokens_per_second: row.get(10)?,
        thinking_ms: row.get(14)?,
        error: row.get::<_, Option<JsonColumn>>(11)?.map(|j| j.0),
        search_text: row.get(12)?,
        created_at: row.get(13)?,
    })
}

/// Returns the chat a message belongs to, or `NotFound`.
pub(crate) fn message_chat(conn: &Connection, id: MessageId) -> Result<ChatId, StoreError> {
    conn.query_row("SELECT chat_id FROM messages WHERE id = ?1", [id], |r| {
        r.get(0)
    })
    .optional()?
    .ok_or_else(|| StoreError::not_found("message", id.0))
}

/// Fails with `NotFound` unless the chat exists.
pub(crate) fn ensure_chat(conn: &Connection, id: ChatId) -> Result<(), StoreError> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM chats WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if exists {
        Ok(())
    } else {
        Err(StoreError::not_found("chat", id.0))
    }
}

/// Fails unless `message` exists and belongs to `chat`.
pub(crate) fn ensure_message_in_chat(
    conn: &Connection,
    chat: ChatId,
    message: MessageId,
) -> Result<(), StoreError> {
    let owner = message_chat(conn, message)?;
    if owner == chat {
        Ok(())
    } else {
        Err(StoreError::InvalidInput(format!(
            "message {message} belongs to chat {owner}, not chat {chat}"
        )))
    }
}

fn create_chat(conn: &Connection, new: NewChat, tool_prefs: &Value) -> Result<ChatId, StoreError> {
    let prefs = tool_prefs_text(tool_prefs)?;
    let now = now_ms();
    conn.execute(
        "INSERT INTO chats (title, model_ref, system_prompt, tool_prefs, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![new.title, new.model_ref, new.system_prompt, prefs, now],
    )?;
    Ok(ChatId(conn.last_insert_rowid()))
}

fn get_chat(conn: &Connection, id: ChatId) -> Result<Option<Chat>, StoreError> {
    let sql = format!("SELECT {CHAT_COLUMNS} FROM chats WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], chat_from_row).optional()?)
}

fn list_chats(conn: &Connection, req: ListChats) -> Result<Vec<ChatSummary>, StoreError> {
    let limit = sql_limit(req.limit);
    let offset = i64::from(req.offset);
    let query = req
        .query
        .as_deref()
        .map(|q| q.replace('\0', ""))
        .map(|q| q.trim().to_owned())
        .filter(|q| !q.is_empty());
    // Which side of the archive to list; `None` is both.
    let archived = match (req.only_archived, req.include_archived) {
        (true, _) => Some(true),
        (false, true) => None,
        (false, false) => Some(false),
    };

    let Some(query) = query else {
        let mut stmt = conn.prepare_cached(
            "SELECT id, title, updated_at, pinned_at, project_id, \
             json_extract(tool_prefs, '$.startedBy'), archived FROM chats \
             WHERE (:archived IS NULL OR archived = :archived) AND (:project IS NULL OR project_id = :project) \
             ORDER BY (pinned_at IS NULL), pinned_at DESC, updated_at DESC, id DESC \
             LIMIT :limit OFFSET :offset",
        )?;
        let rows = stmt.query_map(
            named_params! {
                ":archived": archived,
                ":project": req.project_id,
                ":limit": limit,
                ":offset": offset,
            },
            |r| {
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
            },
        )?;
        return Ok(rows.collect::<Result<_, _>>()?);
    };

    let (index, rest) = search_words(&query);
    let hits = if index.is_some() {
        "SELECT m.chat_id AS chat_id, MAX(m.id) AS message_id \
         FROM messages_fts JOIN messages m ON m.id = messages_fts.rowid \
         WHERE messages_fts MATCH :index \
           AND (:rest = '' OR contains_words_ci(m.search_text, :rest)) \
         GROUP BY m.chat_id"
    } else {
        "SELECT m.chat_id AS chat_id, MAX(m.id) AS message_id \
         FROM messages m \
         WHERE :index IS NULL AND contains_words_ci(m.search_text, :rest) GROUP BY m.chat_id"
    };
    let sql = format!(
        "WITH hits AS ({hits}) \
         SELECT c.id, c.title, c.updated_at, hm.search_text, c.pinned_at, c.project_id, \
         json_extract(c.tool_prefs, '$.startedBy'), c.archived \
         FROM chats c \
         LEFT JOIN hits h ON h.chat_id = c.id \
         LEFT JOIN messages hm ON hm.id = h.message_id \
         WHERE (contains_words_ci(c.title, :query) OR h.chat_id IS NOT NULL) \
           AND (:archived IS NULL OR c.archived = :archived) \
           AND (:project IS NULL OR c.project_id = :project) \
         ORDER BY c.updated_at DESC, c.id DESC LIMIT :limit OFFSET :offset"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        named_params! {
            ":index": index,
            ":rest": rest,
            ":query": query,
            ":archived": archived,
            ":project": req.project_id,
            ":limit": limit,
            ":offset": offset,
        },
        |r| {
            let text: Option<String> = r.get(3)?;
            Ok(ChatSummary {
                id: r.get(0)?,
                title: r.get(1)?,
                updated_at: r.get(2)?,
                snippet: text.map(|t| search_snippet(&t, &query)),
                pinned_at: r.get(4)?,
                project_id: r.get(5)?,
                started_by: r.get(6)?,
                archived: r.get(7)?,
            })
        },
    )?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// How many chats there are: the ones `list_chats` returns without a search (archived chats only
/// when `include_archived`).
fn count_chats(conn: &Connection, include_archived: bool) -> Result<u64, StoreError> {
    let sql = if include_archived {
        "SELECT count(*) FROM chats"
    } else {
        "SELECT count(*) FROM chats WHERE archived = 0"
    };
    Ok(conn.query_row(sql, [], |r| r.get(0))?)
}

fn count_archived_chats(conn: &Connection) -> Result<u64, StoreError> {
    let sql = "SELECT count(*) FROM chats WHERE archived = 1";
    Ok(conn.query_row(sql, [], |r| r.get(0))?)
}

/// The most words of one search that are looked up in the index: more do not narrow it down, and
/// each one costs a lookup.
const MAX_INDEX_WORDS: usize = 32;

/// How `query` is looked for: the FTS5 search for its longest words, and its other words, parted
/// by a space, that must also be in the messages it finds. A word typed twice, in any case, counts
/// once.
///
/// FTS5 trigram matches nothing for fewer than 3 characters, so shorter words are never in the
/// index search; `None` is a search of short words only, which scans. With no other words the
/// text of the messages found is not read at all, which is most of the time a search of a common
/// word takes.
fn search_words(query: &str) -> (Option<String>, String) {
    let mut seen = HashSet::new();
    let (mut indexed, mut rest): (Vec<&str>, Vec<&str>) = query
        .split_whitespace()
        .filter(|word| seen.insert(lowered(word)))
        .partition(|word| word.chars().count() >= 3);
    indexed.sort_by_key(|word| Reverse(word.chars().count()));
    rest.extend(indexed.drain(MAX_INDEX_WORDS.min(indexed.len())..));
    let phrases: Vec<String> = indexed.iter().map(|word| fts_phrase(word)).collect();
    let index = (!phrases.is_empty()).then(|| phrases.join(" AND "));
    (index, rest.join(" "))
}

/// Quotes user text as one FTS5 phrase, so operators and punctuation are literal.
fn fts_phrase(query: &str) -> String {
    format!("\"{}\"", query.replace('"', "\"\""))
}

/// Byte offset of the first case-insensitive occurrence of `needle` in `hay`.
fn find_case_insensitive(hay: &str, needle: &str) -> Option<usize> {
    find_lowered(hay, &lowered(needle))
}

/// `text` in lower case, for [`find_lowered`].
pub(crate) fn lowered(text: &str) -> Vec<char> {
    text.chars().flat_map(lowered_char).collect()
}

/// `c` in lower case, and as one letter with every other one that the FTS5 trigram index takes
/// for the same: what the index finds, [`find_lowered`] must find too. The index has its own
/// table for that, with a few letters that `to_lowercase` leaves alone, and it passes over a NUL.
fn lowered_char(c: char) -> impl Iterator<Item = char> {
    c.to_lowercase().filter(|c| *c != '\0').map(|c| match c {
        'µ' => 'μ',
        'ſ' => 's',
        'ẛ' => 'ṡ',
        'ς' => 'σ',
        'ϐ' => 'β',
        'ϑ' => 'θ',
        'ϕ' => 'φ',
        'ϖ' => 'π',
        'ϰ' => 'κ',
        'ϱ' => 'ρ',
        'ϵ' => 'ε',
        '\u{345}' | '\u{1fbe}' => 'ι',
        '\u{fffe}' | '\u{ffff}' => '\u{fffd}',
        c => c,
    })
}

/// Byte offset of the first occurrence in `hay`, in any case, of `needle` (from [`lowered`]).
pub(crate) fn find_lowered(hay: &str, needle: &[char]) -> Option<usize> {
    let Some(&first) = needle.first() else {
        return Some(0);
    };
    let at = hay.char_indices().find(|&(i, c)| {
        // Most letters are not the first one of `needle`: the plain ones are passed over quickly.
        if c.is_ascii() && c.to_ascii_lowercase() != first {
            return false;
        }
        let mut rest = hay[i..].chars().flat_map(lowered_char);
        needle.iter().all(|n| rest.next() == Some(*n))
    });
    at.map(|(i, _)| i)
}

/// Up to about 100 characters of `text` around the first match of `query`, on one line.
pub(crate) fn snippet(text: &str, query: &str) -> String {
    const BEFORE: usize = 30;
    const TOTAL: usize = 100;
    let at = find_case_insensitive(text, query).unwrap_or(0);
    let start = text[..at]
        .char_indices()
        .rev()
        .nth(BEFORE - 1)
        .map_or(0, |(i, _)| i);
    let end = text[start..]
        .char_indices()
        .nth(TOTAL)
        .map_or(text.len(), |(i, _)| start + i);
    let mut out = String::with_capacity(end - start + 8);
    if start > 0 {
        out.push('…');
    }
    let mut last_space = false;
    for c in text[start..end].chars() {
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(c);
            last_space = false;
        }
    }
    if end < text.len() {
        out.push('…');
    }
    out
}

/// [`snippet`] for a search of several words: around the whole search when `text` has it as it
/// was typed, else around the first of its words that `text` has.
fn search_snippet(text: &str, query: &str) -> String {
    let around = std::iter::once(query)
        .chain(query.split_whitespace())
        .find(|part| find_case_insensitive(text, part).is_some());
    snippet(text, around.unwrap_or(query))
}

fn rename_chat(conn: &Connection, id: ChatId, title: String) -> Result<(), StoreError> {
    let n = conn.execute(
        "UPDATE chats SET title = ?1 WHERE id = ?2",
        params![title, id],
    )?;
    if n == 0 {
        Err(StoreError::not_found("chat", id.0))
    } else {
        Ok(())
    }
}

/// Pins or unpins a chat without changing `updated_at` (0.6.5 B13.2). Pinning an already
/// pinned chat keeps its first pin timestamp.
fn set_chat_pinned(
    conn: &Connection,
    id: ChatId,
    pinned: bool,
    now: i64,
) -> Result<(), StoreError> {
    let n = if pinned {
        conn.execute(
            "UPDATE chats SET pinned_at = COALESCE(pinned_at, ?1) WHERE id = ?2",
            params![now, id],
        )?
    } else {
        conn.execute("UPDATE chats SET pinned_at = NULL WHERE id = ?1", [id])?
    };
    if n == 0 {
        Err(StoreError::not_found("chat", id.0))
    } else {
        Ok(())
    }
}

fn delete_chat(conn: &mut Connection, id: ChatId) -> Result<Vec<String>, StoreError> {
    let tx = conn.transaction()?;
    let paths: Vec<String> = {
        let mut stmt =
            tx.prepare("SELECT DISTINCT bytes_path FROM attachments WHERE chat_id = ?1")?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    // Deleting a message cascades to its replies, one level of recursion for each, and SQLite
    // stops at 1000 levels: without parents, the messages go one by one instead.
    tx.execute(
        "UPDATE messages SET parent_id = NULL WHERE chat_id = ?1 AND parent_id IS NOT NULL",
        [id],
    )?;
    let n = tx.execute("DELETE FROM chats WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(StoreError::not_found("chat", id.0));
    }
    crate::audit::redact_chat_audit(&tx, id, now_ms())?;
    let mut orphaned = Vec::new();
    for path in paths {
        let still_used: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM attachments WHERE bytes_path = ?1)",
            [&path],
            |r| r.get(0),
        )?;
        if !still_used {
            orphaned.push(path);
        }
    }
    tx.commit()?;
    Ok(orphaned)
}

/// A chat's `tool_prefs` as stored; refused unless they are a JSON object.
pub(crate) fn tool_prefs_text(prefs: &Value) -> Result<String, StoreError> {
    if !prefs.is_object() {
        return Err(StoreError::InvalidInput(
            "tool_prefs must be a JSON object".into(),
        ));
    }
    Ok(json_text(prefs)?)
}

fn update_chat(conn: &Connection, id: ChatId, patch: ChatPatch) -> Result<(), StoreError> {
    let mut sets = Vec::new();
    if let Some(v) = patch.model_ref {
        sets.push(("model_ref", sql_opt_text(v)));
    }
    if let Some(v) = patch.system_prompt {
        sets.push(("system_prompt", sql_opt_text(v)));
    }
    if let Some(v) = patch.tool_prefs {
        sets.push(("tool_prefs", SqlValue::Text(tool_prefs_text(&v)?)));
    }
    if let Some(v) = patch.working_folder {
        sets.push(("working_folder", sql_opt_text(v)));
    }
    if let Some(v) = patch.archived {
        sets.push(("archived", SqlValue::Integer(i64::from(v))));
    }
    if sets.is_empty() {
        return ensure_chat(conn, id);
    }
    if update_columns(conn, "chats", "id", id.0, sets)? == 0 {
        return Err(StoreError::not_found("chat", id.0));
    }
    Ok(())
}

fn set_leaf(conn: &Connection, chat: ChatId, message: MessageId) -> Result<(), StoreError> {
    ensure_chat(conn, chat)?;
    ensure_message_in_chat(conn, chat, message)?;
    conn.execute(
        "UPDATE chats SET leaf_message_id = ?1 WHERE id = ?2",
        params![message, chat],
    )?;
    Ok(())
}

/// Inserts a message written at `created_at`, or now, and makes it the chat's leaf. The chat is
/// used now either way.
fn insert_message(
    conn: &mut Connection,
    new: NewMessage,
    created_at: Option<i64>,
) -> Result<MessageId, StoreError> {
    let tx = conn.transaction()?;
    ensure_chat(&tx, new.chat_id)?;
    if let Some(parent) = new.parent_id {
        ensure_message_in_chat(&tx, new.chat_id, parent)?;
    }
    let now = now_ms();
    tx.execute(
        "INSERT INTO messages (chat_id, parent_id, role, content, reasoning, status, model_ref, \
         search_text, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            new.chat_id,
            new.parent_id,
            new.role,
            json_text(&new.content)?,
            new.reasoning,
            new.status,
            new.model_ref,
            new.search_text,
            created_at.unwrap_or(now)
        ],
    )?;
    let id = MessageId(tx.last_insert_rowid());
    tx.execute(
        "UPDATE chats SET updated_at = max(updated_at, ?1), leaf_message_id = ?2 WHERE id = ?3",
        params![now, id, new.chat_id],
    )?;
    tx.commit()?;
    Ok(id)
}

fn update_message(conn: &Connection, id: MessageId, patch: MessagePatch) -> Result<(), StoreError> {
    let mut sets = Vec::new();
    if let Some(v) = patch.content {
        sets.push(("content", SqlValue::Text(json_text(&v)?)));
    }
    if let Some(v) = patch.reasoning {
        sets.push(("reasoning", SqlValue::Text(v)));
    }
    if let Some(v) = patch.status {
        sets.push(("status", SqlValue::Text(v.as_str().to_owned())));
    }
    if let Some(v) = patch.prompt_tokens {
        sets.push(("prompt_tokens", sql_u64("prompt_tokens", v)?));
    }
    if let Some(v) = patch.completion_tokens {
        sets.push(("completion_tokens", sql_u64("completion_tokens", v)?));
    }
    if let Some(v) = patch.tokens_per_second {
        if !v.is_finite() {
            return Err(StoreError::InvalidInput(
                "tokens_per_second must be finite".into(),
            ));
        }
        sets.push(("tokens_per_second", SqlValue::Real(v)));
    }
    if let Some(v) = patch.thinking_ms {
        // The column's CHECK refuses it too; this says why, before anything is written.
        if v < 0 {
            return Err(StoreError::InvalidInput(format!(
                "thinking_ms must not be below zero: {v}"
            )));
        }
        sets.push(("thinking_ms", SqlValue::Integer(v)));
    }
    if let Some(v) = patch.error {
        sets.push(("error", SqlValue::Text(json_text(&v)?)));
    }
    if let Some(v) = patch.search_text {
        sets.push(("search_text", SqlValue::Text(v)));
    }
    if sets.is_empty() {
        return message_chat(conn, id).map(|_| ());
    }
    if update_columns(conn, "messages", "id", id.0, sets)? == 0 {
        return Err(StoreError::not_found("message", id.0));
    }
    Ok(())
}

/// Appends one JSON part to a message's `content` array without touching `search_text`
/// (0.6.5 D3.1).
fn append_part(conn: &mut Connection, id: MessageId, part: Value) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    let content: Option<JsonColumn> = tx
        .query_row("SELECT content FROM messages WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?;
    let Some(JsonColumn(mut content)) = content else {
        return Err(StoreError::not_found("message", id.0));
    };
    let Some(arr) = content.as_array_mut() else {
        return Err(StoreError::InvalidInput(
            "message content must be a JSON array".into(),
        ));
    };
    arr.push(part);
    tx.execute(
        "UPDATE messages SET content = ?1 WHERE id = ?2",
        params![json_text(&content)?, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn get_message(conn: &Connection, id: MessageId) -> Result<Option<Message>, StoreError> {
    let sql = format!("SELECT {MESSAGE_COLUMNS} FROM messages m WHERE m.id = ?1");
    Ok(conn.query_row(&sql, [id], message_from_row).optional()?)
}

/// Upper bound on tree depth when walking to the root; guards against a corrupted cycle.
const MAX_DEPTH: i64 = 1_000_000;

fn path_to(conn: &Connection, chat: ChatId, leaf: MessageId) -> Result<Vec<Message>, StoreError> {
    ensure_message_in_chat(conn, chat, leaf)?;
    let sql = format!(
        "WITH RECURSIVE path(id, depth) AS ( \
             SELECT ?1, 0 \
             UNION ALL \
             SELECT p.parent_id, path.depth + 1 FROM messages p JOIN path ON p.id = path.id \
             WHERE p.parent_id IS NOT NULL AND path.depth < {MAX_DEPTH} \
         ) \
         SELECT {MESSAGE_COLUMNS} FROM path JOIN messages m ON m.id = path.id \
         WHERE m.chat_id = ?2 ORDER BY path.depth DESC"
    );
    let mut stmt = conn.prepare_cached(&sql)?;
    let rows = stmt.query_map(params![leaf, chat], message_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn current_path(conn: &Connection, chat: ChatId) -> Result<Vec<Message>, StoreError> {
    let leaf: Option<MessageId> = conn
        .query_row(
            "SELECT leaf_message_id FROM chats WHERE id = ?1",
            [chat],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| StoreError::not_found("chat", chat.0))?;
    match leaf {
        Some(leaf) => path_to(conn, chat, leaf),
        None => Ok(Vec::new()),
    }
}

fn children(conn: &Connection, id: MessageId) -> Result<Vec<MessageId>, StoreError> {
    message_chat(conn, id)?;
    let mut stmt =
        conn.prepare_cached("SELECT id FROM messages WHERE parent_id = ?1 ORDER BY id")?;
    let rows = stmt.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn siblings(conn: &Connection, id: MessageId) -> Result<Vec<MessageId>, StoreError> {
    let (chat, parent): (ChatId, Option<MessageId>) = conn
        .query_row(
            "SELECT chat_id, parent_id FROM messages WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| StoreError::not_found("message", id.0))?;
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM messages WHERE chat_id = ?1 AND parent_id IS ?2 ORDER BY id",
    )?;
    let rows = stmt.query_map(params![chat, parent], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Fetches sibling lists for every message on `path` using a single query over `messages`
/// (0.6.5 D6.2).
fn siblings_by_parent(
    conn: &Connection,
    chat: ChatId,
) -> Result<HashMap<Option<MessageId>, Vec<MessageId>>, StoreError> {
    let mut stmt =
        conn.prepare_cached("SELECT parent_id, id FROM messages WHERE chat_id = ?1 ORDER BY id")?;
    let mut grouped: HashMap<Option<MessageId>, Vec<MessageId>> = HashMap::new();
    let rows = stmt.query_map([chat], |r| {
        Ok((r.get::<_, Option<MessageId>>(0)?, r.get::<_, MessageId>(1)?))
    })?;
    for row in rows {
        let (parent, id) = row?;
        grouped.entry(parent).or_default().push(id);
    }
    Ok(grouped)
}

fn siblings_on_path(
    conn: &Connection,
    chat: ChatId,
    leaf: Option<MessageId>,
) -> Result<HashMap<MessageId, Vec<MessageId>>, StoreError> {
    let path = match leaf {
        Some(leaf) => path_to(conn, chat, leaf)?,
        None => current_path(conn, chat)?,
    };
    if path.is_empty() {
        return Ok(HashMap::new());
    }
    let grouped = siblings_by_parent(conn, chat)?;
    let mut out = HashMap::with_capacity(path.len());
    for msg in &path {
        let sibs = grouped.get(&msg.parent_id).cloned().unwrap_or_default();
        out.insert(msg.id, sibs);
    }
    Ok(out)
}

/// Returns messages strictly after `after_id` on `chat`'s current path, along with sibling
/// lists for those messages and for `after_id` itself. Returns `Ok(None)` when `after_id` is
/// not on the chat's current path (so callers know the branch changed).
fn messages_after_on_path(
    conn: &Connection,
    chat: ChatId,
    after_id: MessageId,
) -> Result<Option<MessagesAfter>, StoreError> {
    let path = current_path(conn, chat)?;
    let Some(idx) = path.iter().position(|m| m.id == after_id) else {
        return Ok(None);
    };
    let grouped = siblings_by_parent(conn, chat)?;
    let parent_sibling_ids = grouped
        .get(&path[idx].parent_id)
        .cloned()
        .unwrap_or_default();
    let messages: Vec<Message> = path.into_iter().skip(idx + 1).collect();
    let mut siblings_map = HashMap::with_capacity(messages.len());
    for msg in &messages {
        let sibs = grouped.get(&msg.parent_id).cloned().unwrap_or_default();
        siblings_map.insert(msg.id, sibs);
    }
    Ok(Some(MessagesAfter {
        messages,
        siblings: siblings_map,
        parent_sibling_ids,
    }))
}

impl Store {
    /// Creates a chat and returns its id.
    pub async fn create_chat(&self, new: NewChat) -> Result<ChatId, StoreError> {
        self.call(move |c| create_chat(c, new, &Value::Object(Default::default())))
            .await
    }

    /// [`Store::create_chat`] with the chat's own `tool_prefs` (a JSON object) from the start: they
    /// are written with the row, so there is never a chat without them (1.1.0 V6).
    pub async fn create_chat_with_tools(
        &self,
        new: NewChat,
        tool_prefs: Value,
    ) -> Result<ChatId, StoreError> {
        self.call(move |c| create_chat(c, new, &tool_prefs)).await
    }

    /// Returns the chat, or `None` if it does not exist.
    pub async fn get_chat(&self, id: ChatId) -> Result<Option<Chat>, StoreError> {
        self.call(move |c| get_chat(c, id)).await
    }

    /// Lists chats, pinned first (newest pin first) then most recent activity first,
    /// optionally filtered by a search query (see [`ListChats::query`]).
    pub async fn list_chats(&self, req: ListChats) -> Result<Vec<ChatSummary>, StoreError> {
        self.call(move |c| list_chats(c, req)).await
    }

    /// How many chats there are: the ones [`Store::list_chats`] returns with no search (archived
    /// chats are counted only when `include_archived`).
    pub async fn count_chats(&self, include_archived: bool) -> Result<u64, StoreError> {
        self.call(move |c| count_chats(c, include_archived)).await
    }

    /// How many archived chats there are (1.1.0 V1).
    pub async fn count_archived_chats(&self) -> Result<u64, StoreError> {
        self.call(|c| count_archived_chats(c)).await
    }

    /// Changes a chat's title.
    pub async fn rename_chat(&self, id: ChatId, title: String) -> Result<(), StoreError> {
        self.call(move |c| rename_chat(c, id, title)).await
    }

    /// Pins or unpins a chat without changing its `updated_at` (0.6.5 B13.2).
    pub async fn set_chat_pinned(&self, id: ChatId, pinned: bool) -> Result<(), StoreError> {
        self.set_chat_pinned_at(id, pinned, now_ms()).await
    }

    /// Pins or unpins a chat with an explicit timestamp (Unix ms).
    pub async fn set_chat_pinned_at(
        &self,
        id: ChatId,
        pinned: bool,
        now: i64,
    ) -> Result<(), StoreError> {
        self.call(move |c| set_chat_pinned(c, id, pinned, now))
            .await
    }

    /// Deletes a chat with its messages, tool calls, summaries, attachment rows and
    /// chat-scoped approved folders. Audit rows are kept, with their sensitive details
    /// redacted one-way (0.6.5 E2.2), and deleted space is reclaimed (0.6.5 E2.4).
    ///
    /// Returns the attachment `bytes_path`s that no remaining attachment row refers to, so
    /// the caller can delete those files from the content-addressed folder.
    pub async fn delete_chat(&self, id: ChatId) -> Result<Vec<String>, StoreError> {
        let orphaned = self.call(move |c| delete_chat(c, id)).await?;
        self.compact_after_delete().await;
        Ok(orphaned)
    }

    /// Changes the fields set in `patch`.
    pub async fn update_chat(&self, id: ChatId, patch: ChatPatch) -> Result<(), StoreError> {
        self.call(move |c| update_chat(c, id, patch)).await
    }

    /// Selects the branch ending at `message` (which must belong to the chat).
    pub async fn set_leaf(&self, chat_id: ChatId, message_id: MessageId) -> Result<(), StoreError> {
        self.call(move |c| set_leaf(c, chat_id, message_id)).await
    }

    /// Inserts a message, makes it the chat's leaf and bumps the chat's `updated_at`.
    pub async fn insert_message(&self, new: NewMessage) -> Result<MessageId, StoreError> {
        self.call(move |c| insert_message(c, new, None)).await
    }

    /// [`Store::insert_message`] for a copy of a message into another chat: the copy keeps
    /// `created_at`, when the original was written (Unix ms). The chat itself is used now.
    pub async fn insert_message_copy(
        &self,
        new: NewMessage,
        created_at: i64,
    ) -> Result<MessageId, StoreError> {
        self.call(move |c| insert_message(c, new, Some(created_at)))
            .await
    }

    /// Changes the fields set in `patch` (streaming updates, final token counts, errors).
    pub async fn update_message(
        &self,
        id: MessageId,
        patch: MessagePatch,
    ) -> Result<(), StoreError> {
        self.call(move |c| update_message(c, id, patch)).await
    }

    /// Appends one content part to a message's JSON `content` array without altering
    /// `search_text` (0.6.5 D3.1).
    pub async fn append_part(&self, id: MessageId, part: Value) -> Result<(), StoreError> {
        self.call(move |c| append_part(c, id, part)).await
    }

    /// Returns the message, or `None` if it does not exist.
    pub async fn get_message(&self, id: MessageId) -> Result<Option<Message>, StoreError> {
        self.call(move |c| get_message(c, id)).await
    }

    /// The messages from the root down to `leaf`, following `parent_id`.
    pub async fn path_to(
        &self,
        chat_id: ChatId,
        leaf: MessageId,
    ) -> Result<Vec<Message>, StoreError> {
        self.call(move |c| path_to(c, chat_id, leaf)).await
    }

    /// The branch the chat currently shows (root to `leaf_message_id`); empty for a new chat.
    pub async fn current_path(&self, chat_id: ChatId) -> Result<Vec<Message>, StoreError> {
        self.call(move |c| current_path(c, chat_id)).await
    }

    /// Direct replies to a message, oldest first.
    pub async fn children(&self, message_id: MessageId) -> Result<Vec<MessageId>, StoreError> {
        self.call(move |c| children(c, message_id)).await
    }

    /// The alternatives at this point of the tree: every message in the same chat with the
    /// same parent, including `message_id` itself, oldest first. For root messages these are
    /// the chat's other roots.
    pub async fn siblings(&self, message_id: MessageId) -> Result<Vec<MessageId>, StoreError> {
        self.call(move |c| siblings(c, message_id)).await
    }

    /// Sibling lists for every message on the path ending at `leaf` (or the chat's current
    /// branch when `leaf` is `None`), fetched in one query (0.6.5 D6.2).
    pub async fn siblings_on_path(
        &self,
        chat_id: ChatId,
        leaf: Option<MessageId>,
    ) -> Result<HashMap<MessageId, Vec<MessageId>>, StoreError> {
        self.call(move |c| siblings_on_path(c, chat_id, leaf)).await
    }

    /// Messages strictly after `after_id` on `chat_id`'s current branch, or `None` if
    /// `after_id` is no longer on the current branch (0.6.5 D6.2).
    pub async fn messages_after_on_path(
        &self,
        chat_id: ChatId,
        after_id: MessageId,
    ) -> Result<Option<MessagesAfter>, StoreError> {
        self.call(move |c| messages_after_on_path(c, chat_id, after_id))
            .await
    }

    /// Inserts a message without moving `chats.leaf_message_id` (0.7.0 C10 Compare answers
    /// side by side). Still bumps `chats.updated_at`.
    pub async fn insert_message_keeping_leaf(
        &self,
        new: NewMessage,
    ) -> Result<MessageId, StoreError> {
        self.call(move |c| insert_message_keeping_leaf(c, new))
            .await
    }

    /// Most recent message `created_at` (Unix ms) per non-empty `model_ref` across all chats
    /// (0.7.0 B19 Models and disk).
    pub async fn chat_model_last_used(&self) -> Result<HashMap<String, i64>, StoreError> {
        self.call(|c| chat_model_last_used(c)).await
    }
}

fn insert_message_keeping_leaf(
    conn: &mut Connection,
    new: NewMessage,
) -> Result<MessageId, StoreError> {
    let tx = conn.transaction()?;
    ensure_chat(&tx, new.chat_id)?;
    if let Some(parent) = new.parent_id {
        ensure_message_in_chat(&tx, new.chat_id, parent)?;
    }
    let now = now_ms();
    tx.execute(
        "INSERT INTO messages (chat_id, parent_id, role, content, reasoning, status, model_ref, \
         search_text, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            new.chat_id,
            new.parent_id,
            new.role,
            json_text(&new.content)?,
            new.reasoning,
            new.status,
            new.model_ref,
            new.search_text,
            now
        ],
    )?;
    let id = MessageId(tx.last_insert_rowid());
    tx.execute(
        "UPDATE chats SET updated_at = max(updated_at, ?1) WHERE id = ?2",
        params![now, new.chat_id],
    )?;
    tx.commit()?;
    Ok(id)
}

fn chat_model_last_used(conn: &Connection) -> Result<HashMap<String, i64>, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT model_ref, MAX(created_at) FROM messages \
         WHERE role = 'assistant' AND model_ref IS NOT NULL AND model_ref != '' GROUP BY model_ref",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (model_ref, ts) = row?;
        out.insert(model_ref, ts);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn text(s: &str) -> Value {
        json!([{ "type": "text", "text": s }])
    }

    fn msg(chat: ChatId, parent: Option<MessageId>, role: Role, s: &str) -> NewMessage {
        NewMessage {
            chat_id: chat,
            parent_id: parent,
            role,
            content: text(s),
            reasoning: None,
            status: MessageStatus::Complete,
            model_ref: None,
            search_text: s.to_owned(),
        }
    }

    async fn chat(store: &Store, title: &str) -> ChatId {
        store
            .create_chat(NewChat {
                title: title.into(),
                ..NewChat::default()
            })
            .await
            .expect("create chat")
    }

    fn ids(path: &[Message]) -> Vec<MessageId> {
        path.iter().map(|m| m.id).collect()
    }

    /// [1.1.0 V6] The tools come with the chat, in one write: there is no second write that could
    /// fail and leave a chat with other tools.
    #[tokio::test]
    async fn a_chat_with_a_choice_of_tools_is_made_in_one_write() {
        let store = Store::open_in_memory().expect("open");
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
            title: "Reviewer".into(),
            model_ref: Some("qwen3".into()),
            system_prompt: Some("be brief".into()),
        };
        let prefs = json!({ "enabled": [] });
        let id = store
            .create_chat_with_tools(new(), prefs.clone())
            .await
            .expect("create");
        let c = store.get_chat(id).await.expect("get").expect("exists");
        assert_eq!(c.tool_prefs, prefs);
        assert_eq!(c.title, "Reviewer");
        assert_eq!(c.model_ref.as_deref(), Some("qwen3"));
        assert_eq!(c.system_prompt.as_deref(), Some("be brief"));

        // A choice that cannot be kept makes no chat at all.
        for bad in [json!(null), json!([]), json!("all")] {
            let err = store
                .create_chat_with_tools(new(), bad.clone())
                .await
                .expect_err("refused");
            assert!(matches!(err, StoreError::InvalidInput(_)), "{bad}: {err}");
        }
        assert_eq!(store.count_chats(true).await.expect("count"), 1);
    }

    #[tokio::test]
    async fn chat_crud_round_trip() {
        let store = Store::open_in_memory().expect("open");
        let id = store
            .create_chat(NewChat {
                title: "First".into(),
                model_ref: Some("qwen3".into()),
                system_prompt: Some("be brief".into()),
            })
            .await
            .expect("create");
        let c = store.get_chat(id).await.expect("get").expect("exists");
        assert_eq!(c.title, "First");
        assert_eq!(c.model_ref.as_deref(), Some("qwen3"));
        assert_eq!(c.tool_prefs, json!({}));
        assert!(c.leaf_message_id.is_none());
        assert!(!c.archived);

        store
            .rename_chat(id, "Renamed".into())
            .await
            .expect("rename");
        store
            .update_chat(
                id,
                ChatPatch {
                    model_ref: Some(None),
                    tool_prefs: Some(json!({ "files": true })),
                    working_folder: Some(Some("/tmp/w".into())),
                    ..ChatPatch::default()
                },
            )
            .await
            .expect("patch");
        let c = store.get_chat(id).await.expect("get").expect("exists");
        assert_eq!(c.title, "Renamed");
        assert_eq!(c.model_ref, None);
        assert_eq!(c.system_prompt.as_deref(), Some("be brief"));
        assert_eq!(c.tool_prefs, json!({ "files": true }));
        assert_eq!(c.working_folder.as_deref(), Some("/tmp/w"));

        let err = store
            .update_chat(
                id,
                ChatPatch {
                    tool_prefs: Some(json!([1])),
                    ..ChatPatch::default()
                },
            )
            .await
            .expect_err("array is refused");
        assert!(matches!(err, StoreError::InvalidInput(_)));
        let err = store
            .rename_chat(ChatId(999), "x".into())
            .await
            .expect_err("missing");
        assert!(matches!(
            err,
            StoreError::NotFound {
                what: "chat",
                id: 999
            }
        ));
        assert!(store.get_chat(ChatId(999)).await.expect("get").is_none());
    }

    #[tokio::test]
    async fn branched_tree_regenerate_and_switch() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "tree").await;
        let sys = store
            .insert_message(msg(c, None, Role::System, "sys"))
            .await
            .expect("sys");
        let u1 = store
            .insert_message(msg(c, Some(sys), Role::User, "hello"))
            .await
            .expect("u1");
        let a1 = store
            .insert_message(msg(c, Some(u1), Role::Assistant, "first"))
            .await
            .expect("a1");
        let u2 = store
            .insert_message(msg(c, Some(a1), Role::User, "more"))
            .await
            .expect("u2");
        let a2 = store
            .insert_message(msg(c, Some(u2), Role::Assistant, "second"))
            .await
            .expect("a2");

        // Regenerate the first answer: a sibling of a1 under u1. Leaf follows the new message.
        let a1b = store
            .insert_message(msg(c, Some(u1), Role::Assistant, "first again"))
            .await
            .expect("a1b");
        let current = store.current_path(c).await.expect("current");
        assert_eq!(ids(&current), vec![sys, u1, a1b]);

        // The old branch is intact and reachable.
        let old = store.path_to(c, a2).await.expect("old branch");
        assert_eq!(ids(&old), vec![sys, u1, a1, u2, a2]);
        assert_eq!(old[3].search_text, "more");
        assert_eq!(old[4].content, text("second"));

        assert_eq!(store.siblings(a1).await.expect("siblings"), vec![a1, a1b]);
        assert_eq!(store.siblings(a1b).await.expect("siblings"), vec![a1, a1b]);
        assert_eq!(store.children(u1).await.expect("children"), vec![a1, a1b]);
        assert_eq!(store.siblings(sys).await.expect("root siblings"), vec![sys]);
        assert!(store.children(a2).await.expect("leaf children").is_empty());

        // Switch back to the old branch.
        store.set_leaf(c, a2).await.expect("set leaf");
        assert_eq!(
            ids(&store.current_path(c).await.expect("current")),
            vec![sys, u1, a1, u2, a2]
        );
        assert_eq!(
            store
                .get_chat(c)
                .await
                .expect("get")
                .expect("chat")
                .leaf_message_id,
            Some(a2)
        );
    }

    #[tokio::test]
    async fn cross_chat_parents_and_leaves_are_refused() {
        let store = Store::open_in_memory().expect("open");
        let c1 = chat(&store, "one").await;
        let c2 = chat(&store, "two").await;
        let m1 = store
            .insert_message(msg(c1, None, Role::User, "a"))
            .await
            .expect("m1");
        let err = store
            .insert_message(msg(c2, Some(m1), Role::User, "b"))
            .await
            .expect_err("cross");
        assert!(matches!(err, StoreError::InvalidInput(_)), "{err:?}");
        let err = store.set_leaf(c2, m1).await.expect_err("cross leaf");
        assert!(matches!(err, StoreError::InvalidInput(_)), "{err:?}");
        let err = store.path_to(c2, m1).await.expect_err("cross path");
        assert!(matches!(err, StoreError::InvalidInput(_)), "{err:?}");
        let err = store
            .insert_message(msg(ChatId(77), None, Role::User, "x"))
            .await
            .expect_err("no chat");
        assert!(matches!(err, StoreError::NotFound { what: "chat", .. }));
        let err = store
            .insert_message(msg(c1, Some(MessageId(555)), Role::User, "x"))
            .await
            .expect_err("no parent");
        assert!(matches!(
            err,
            StoreError::NotFound {
                what: "message",
                ..
            }
        ));
        assert!(store.current_path(c2).await.expect("empty").is_empty());
    }

    #[tokio::test]
    async fn update_message_patches_fields() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "u").await;
        let mut new = msg(c, None, Role::Assistant, "");
        new.status = MessageStatus::Streaming;
        let id = store.insert_message(new).await.expect("insert");
        store
            .update_message(
                id,
                MessagePatch {
                    content: Some(text("done")),
                    reasoning: Some("thought".into()),
                    status: Some(MessageStatus::Complete),
                    prompt_tokens: Some(12),
                    completion_tokens: Some(34),
                    tokens_per_second: Some(56.5),
                    search_text: Some("done".into()),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("patch");
        let m = store.get_message(id).await.expect("get").expect("exists");
        assert_eq!(m.content, text("done"));
        assert_eq!(m.reasoning.as_deref(), Some("thought"));
        assert_eq!(m.status, MessageStatus::Complete);
        assert_eq!((m.prompt_tokens, m.completion_tokens), (Some(12), Some(34)));
        assert_eq!(m.tokens_per_second, Some(56.5));
        assert_eq!(m.error, None);

        store
            .update_message(
                id,
                MessagePatch {
                    status: Some(MessageStatus::Error),
                    error: Some(json!({ "kind": "server", "message": "500" })),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("error patch");
        let m = store.get_message(id).await.expect("get").expect("exists");
        assert_eq!(m.status, MessageStatus::Error);
        assert_eq!(m.error, Some(json!({ "kind": "server", "message": "500" })));

        // Search follows the new text, and the index matches the content table.
        let found = store
            .list_chats(ListChats {
                query: Some("done".into()),
                ..ListChats::default()
            })
            .await
            .expect("search");
        assert_eq!(found.len(), 1);
        store
            .update_message(
                id,
                MessagePatch {
                    search_text: Some("replaced wording".into()),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("new search text");
        let old_hits: i64 = store
            .call(|conn| {
                conn.execute(
                    "INSERT INTO messages_fts(messages_fts, rank) VALUES ('integrity-check', 1)",
                    [],
                )?;
                Ok(conn.query_row(
                    "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH '\"done\"'",
                    [],
                    |r| r.get(0),
                )?)
            })
            .await
            .expect("index check");
        assert_eq!(old_hits, 0, "the old text left the index");

        let err = store
            .update_message(
                MessageId(404),
                MessagePatch {
                    status: Some(MessageStatus::Stopped),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect_err("missing");
        assert!(matches!(
            err,
            StoreError::NotFound {
                what: "message",
                id: 404
            }
        ));
        let err = store
            .update_message(
                id,
                MessagePatch {
                    prompt_tokens: Some(u64::MAX),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect_err("too big");
        assert!(matches!(err, StoreError::InvalidInput(_)));
    }

    /// [0.5.0 C18.2] How long a reply thought: `update_message` stores it and every query
    /// that reads messages returns it. A message nobody timed reads `None`; a patch without
    /// it leaves it alone; zero is a time (a moment); a time below zero is refused before
    /// anything of the patch is written; an unknown message is not found.
    #[tokio::test]
    async fn update_message_stores_thinking_ms() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "thought").await;
        let u = store
            .insert_message(msg(c, None, Role::User, "why is the sky blue?"))
            .await
            .expect("question");
        let mut reply = msg(c, Some(u), Role::Assistant, "Light scatters.");
        reply.reasoning = Some("Rayleigh scattering.".into());
        let a = store.insert_message(reply).await.expect("reply");
        let get = |id: MessageId| {
            let store = store.clone();
            async move { store.get_message(id).await.expect("get").expect("exists") }
        };
        assert_eq!(get(a).await.thinking_ms, None, "not timed yet");

        store
            .update_message(
                a,
                MessagePatch {
                    thinking_ms: Some(12_000),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("the time");
        assert_eq!(get(a).await.thinking_ms, Some(12_000));
        assert_eq!(get(u).await.thinking_ms, None, "the question was not timed");
        let times = |path: Vec<Message>| path.iter().map(|m| m.thinking_ms).collect::<Vec<_>>();
        assert_eq!(
            times(store.current_path(c).await.expect("current")),
            [None, Some(12_000)]
        );
        assert_eq!(
            times(store.path_to(c, a).await.expect("path")),
            [None, Some(12_000)]
        );

        // A patch without it leaves it alone.
        store
            .update_message(
                a,
                MessagePatch {
                    status: Some(MessageStatus::Complete),
                    completion_tokens: Some(40),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("other fields");
        assert_eq!(get(a).await.thinking_ms, Some(12_000));

        // Under a second is still a time.
        store
            .update_message(
                a,
                MessagePatch {
                    thinking_ms: Some(0),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("zero");
        assert_eq!(get(a).await.thinking_ms, Some(0));

        // A time below zero is refused, and nothing of its patch is written.
        let err = store
            .update_message(
                a,
                MessagePatch {
                    thinking_ms: Some(-1),
                    status: Some(MessageStatus::Stopped),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect_err("below zero");
        assert!(matches!(err, StoreError::InvalidInput(_)), "{err:?}");
        let kept = get(a).await;
        assert_eq!(
            (kept.thinking_ms, kept.status),
            (Some(0), MessageStatus::Complete)
        );

        let err = store
            .update_message(
                MessageId(404),
                MessagePatch {
                    thinking_ms: Some(5),
                    ..MessagePatch::default()
                },
            )
            .await
            .expect_err("missing");
        assert!(matches!(
            err,
            StoreError::NotFound {
                what: "message",
                id: 404
            }
        ));
    }

    #[tokio::test]
    async fn fts_finds_substrings_including_cjk() {
        let store = Store::open_in_memory().expect("open");
        let tokyo = chat(&store, "Travel").await;
        let other = chat(&store, "Recipes").await;
        store
            .insert_message(msg(tokyo, None, Role::User, "明日は東京タワーに行きます"))
            .await
            .expect("cjk");
        store
            .insert_message(msg(
                other,
                None,
                Role::User,
                "Knead the dough for ten minutes",
            ))
            .await
            .expect("latin");

        let hits = store
            .list_chats(ListChats {
                query: Some("京タワ".into()),
                ..ListChats::default()
            })
            .await
            .expect("cjk search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, tokyo);
        let snip = hits[0].snippet.as_deref().expect("snippet");
        assert!(snip.contains("東京タワー"), "{snip}");

        // Substring inside a word, case-insensitive.
        let hits = store
            .list_chats(ListChats {
                query: Some("NEAD".into()),
                ..ListChats::default()
            })
            .await
            .expect("substring");
        assert_eq!(hits.iter().map(|h| h.id).collect::<Vec<_>>(), vec![other]);

        // FTS syntax characters are literal.
        let none = store
            .list_chats(ListChats {
                query: Some("dough\" OR \"x".into()),
                ..ListChats::default()
            })
            .await
            .expect("quoted");
        assert!(none.is_empty());

        // A title-only match has no snippet.
        let hits = store
            .list_chats(ListChats {
                query: Some("Recip".into()),
                ..ListChats::default()
            })
            .await
            .expect("title");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].snippet, None);
    }

    #[tokio::test]
    async fn short_queries_fall_back_to_like() {
        let store = Store::open_in_memory().expect("open");
        let a = chat(&store, "alpha").await;
        let b = chat(&store, "beta").await;
        store
            .insert_message(msg(a, None, Role::User, "x京y"))
            .await
            .expect("a");
        store
            .insert_message(msg(b, None, Role::User, "go 100% now"))
            .await
            .expect("b");

        let one = store
            .list_chats(ListChats {
                query: Some("京".into()),
                ..ListChats::default()
            })
            .await
            .expect("1 char");
        assert_eq!(one.iter().map(|h| h.id).collect::<Vec<_>>(), vec![a]);
        assert_eq!(one[0].snippet.as_deref(), Some("x京y"));

        let two = store
            .list_chats(ListChats {
                query: Some("0%".into()),
                ..ListChats::default()
            })
            .await
            .expect("2 chars");
        assert_eq!(two.iter().map(|h| h.id).collect::<Vec<_>>(), vec![b]);

        // `%` is literal, not a wildcard: "%" alone matches only the message containing it.
        let pct = store
            .list_chats(ListChats {
                query: Some("%".into()),
                ..ListChats::default()
            })
            .await
            .expect("percent");
        assert_eq!(pct.iter().map(|h| h.id).collect::<Vec<_>>(), vec![b]);

        // Two characters through FTS would match nothing; the scan finds a title too.
        let title = store
            .list_chats(ListChats {
                query: Some("ph".into()),
                ..ListChats::default()
            })
            .await
            .expect("title");
        assert_eq!(title.iter().map(|h| h.id).collect::<Vec<_>>(), vec![a]);
    }

    /// A search inside a project finds that project's chats only: by title, by a word (full
    /// text) and by one or two characters (the scan). Without a project it finds them all.
    #[tokio::test]
    async fn a_search_inside_a_project_finds_only_its_chats() {
        let store = Store::open_in_memory().expect("open");
        let mut projects = Vec::new();
        let mut chats = Vec::new();
        for name in ["Book", "Garden"] {
            let project = store.create_project(name.into()).await.expect("project").id;
            let new = NewChat {
                title: "Budget".into(),
                ..NewChat::default()
            };
            let id = store
                .create_chat_in_project(project, new)
                .await
                .expect("chat");
            store
                .insert_message(msg(id, None, Role::User, "the zebra costs 9%"))
                .await
                .expect("message");
            projects.push(project);
            chats.push(id);
        }
        let outside = chat(&store, "Budget").await;
        store
            .insert_message(msg(outside, None, Role::User, "a zebra at 9%"))
            .await
            .expect("message");

        for query in [Some("budget"), Some("zebra"), Some("9%"), None] {
            let find = |project_id| {
                let store = store.clone();
                async move {
                    let mut ids: Vec<ChatId> = store
                        .list_chats(ListChats {
                            query: query.map(str::to_owned),
                            project_id,
                            ..ListChats::default()
                        })
                        .await
                        .expect("search")
                        .iter()
                        .map(|c| c.id)
                        .collect();
                    ids.sort_by_key(|id| id.0);
                    ids
                }
            };
            assert_eq!(find(Some(projects[0])).await, [chats[0]], "{query:?}");
            assert_eq!(find(Some(projects[1])).await, [chats[1]], "{query:?}");
            assert_eq!(find(None).await, [chats[0], chats[1], outside], "{query:?}");
        }
    }

    /// The chats a search finds, by id.
    async fn search(store: &Store, query: &str) -> Vec<ChatId> {
        listed(
            store,
            ListChats {
                query: Some(query.into()),
                ..ListChats::default()
            },
        )
        .await
    }

    /// The chats a request lists, by id.
    async fn listed(store: &Store, req: ListChats) -> Vec<ChatId> {
        let mut ids: Vec<ChatId> = store
            .list_chats(req.clone())
            .await
            .unwrap_or_else(|e| panic!("{req:?}: {e}"))
            .iter()
            .map(|c| c.id)
            .collect();
        ids.sort_by_key(|id| id.0);
        ids
    }

    /// A chat titled `title` with one message for each of `texts`.
    async fn chat_with(store: &Store, title: &str, texts: &[&str]) -> ChatId {
        let id = chat(store, title).await;
        let mut parent = None;
        for text in texts {
            parent = Some(
                store
                    .insert_message(msg(id, parent, Role::User, text))
                    .await
                    .expect("message"),
            );
        }
        id
    }

    /// [1.1.0 V1] The words of a search can be in any order and in different places of one
    /// message, in any case, and all of them must be there.
    #[tokio::test]
    async fn a_search_finds_several_words_in_any_order() {
        let store = Store::open_in_memory().expect("open");
        let ferry = chat_with(
            &store,
            "Travel",
            &["Take the ferry from Lisbon to Cacilhas at nine"],
        )
        .await;
        let bus = chat_with(&store, "Travel", &["Take the bus from Lisbon to Porto"]).await;

        assert_eq!(search(&store, "ferry lisbon").await, [ferry]);
        assert_eq!(search(&store, "cacilhas FERRY").await, [ferry]);
        assert_eq!(search(&store, "  cacilhas \t\n ferry  ").await, [ferry]);
        assert_eq!(search(&store, "ferry ferry Ferry").await, [ferry]);
        assert_eq!(search(&store, "lisbon take").await, [ferry, bus]);
        assert_eq!(search(&store, "ferry porto").await, []);
        // Part of a word is enough, as it is for one word.
        assert_eq!(search(&store, "isbo cilh").await, [ferry]);
        // The words as they stand in the message are still found.
        assert_eq!(search(&store, "from Lisbon to Porto").await, [bus]);
    }

    /// [1.1.0 V1] One message, or the title, holds every word: words spread over two messages,
    /// or over the title and a message, do not make a match.
    #[tokio::test]
    async fn words_spread_over_two_messages_do_not_match() {
        let store = Store::open_in_memory().expect("open");
        let id = chat_with(
            &store,
            "Autumn trip to Sintra",
            &["Where is the ferry?", "Go to Lisbon first"],
        )
        .await;

        assert_eq!(search(&store, "ferry lisbon").await, []);
        assert_eq!(search(&store, "sintra ferry").await, []);
        assert_eq!(search(&store, "re go").await, [], "short words too");
        assert_eq!(search(&store, "sintra AUTUMN").await, [id]);
        assert_eq!(search(&store, "to sintra").await, [id], "a short word");
        let by_title = store
            .list_chats(ListChats {
                query: Some("sintra autumn".into()),
                ..ListChats::default()
            })
            .await
            .expect("title");
        assert_eq!(by_title[0].snippet, None, "a match in the title only");
    }

    /// [1.1.0 V1] A word of one or two characters is not in the full-text index, but it must be
    /// in the message all the same, with a long word beside it or without one.
    #[tokio::test]
    async fn short_words_are_checked_too() {
        let store = Store::open_in_memory().expect("open");
        let nine = chat_with(&store, "one", &["The ferry leaves AT 9% speed"]).await;
        let soon = chat_with(&store, "two", &["The ferry leaves soon"]).await;
        let other = chat_with(&store, "three", &["go to 京 now, at 9%"]).await;

        assert_eq!(search(&store, "ferry").await, [nine, soon]);
        assert_eq!(search(&store, "ferry at").await, [nine]);
        assert_eq!(search(&store, "9% ferry").await, [nine]);
        assert_eq!(search(&store, "ferry go").await, []);
        assert_eq!(search(&store, "at 9%").await, [nine, other]);
        assert_eq!(search(&store, "京 GO").await, [other]);
        assert_eq!(search(&store, "京 xy").await, []);
    }

    /// [1.1.0 V1] Upper and lower case are the same in every language, an accent is a letter of
    /// its own as it was, and any white space parts words.
    #[tokio::test]
    async fn several_words_in_other_scripts() {
        let store = Store::open_in_memory().expect("open");
        let latin = chat_with(&store, "a", &["Die École liegt über dem Fluß"]).await;
        let cyrillic = chat_with(&store, "b", &["Привет, большой мир"]).await;
        let tokyo = chat_with(&store, "c", &["明日は東京タワーに行きます"]).await;
        let title = chat(&store, "Ünter den LINDEN").await;

        assert_eq!(search(&store, "ÜBER école").await, [latin]);
        assert_eq!(search(&store, "uber ecole").await, []);
        assert_eq!(search(&store, "мир ПРИВЕТ").await, [cyrillic]);
        assert_eq!(search(&store, "京タワ 明日は").await, [tokyo]);
        assert_eq!(search(&store, "行きます\u{3000}東京").await, [tokyo]);
        assert_eq!(search(&store, "linden ünter").await, [title]);
    }

    /// [1.1.0 V1] Nothing typed is read as the index's own syntax, or fails.
    #[tokio::test]
    async fn search_syntax_in_several_words_is_literal() {
        let store = Store::open_in_memory().expect("open");
        let id = chat_with(
            &store,
            "a",
            &["the ferry (slow) said \"yes, NEAR\" -lisbon*"],
        )
        .await;
        chat_with(&store, "b", &["ferry"]).await;

        for literal in [
            "ferry \"yes,",
            "ferry (slow)",
            "near\" ferry",
            "-lisbon* ferry",
            "( \" *",
        ] {
            assert_eq!(search(&store, literal).await, [id], "{literal}");
        }
        for none in [
            "ferry OR zebra",
            "ferry NOT zebra",
            "NEAR(ferry slow)",
            "search_text : ferry",
            "ferry*",
            "^ferry the",
            "\" \" \"\"\" ferry",
            "ferry\0 AND zebra",
        ] {
            assert_eq!(search(&store, none).await, [], "{none}");
        }
    }

    /// [1.1.0 V1] A page of text pasted into the search box is a search of many words, not an
    /// error.
    #[tokio::test]
    async fn a_search_of_thousands_of_words_works() {
        let store = Store::open_in_memory().expect("open");
        let mut words: Vec<String> = (0..3000).map(|n| format!("word{n}")).collect();
        words.extend((0..90).map(|n| n.to_string()));
        let text = words.join(" ");
        let id = chat_with(&store, "long", &[&text]).await;
        words.reverse();
        assert_eq!(search(&store, &words.join(" ")).await, [id]);
        words.push("zebra".into());
        assert_eq!(search(&store, &words.join(" ")).await, []);
    }

    /// [1.1.0 V1] The index is asked for a few words only, the longest, each of them once; every
    /// other word is looked for in the messages it finds.
    #[test]
    fn the_index_is_asked_for_the_longest_words_only() {
        let quoted = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| format!("\"{w}\"")).collect();
            Some(words.join(" AND "))
        };
        assert_eq!(
            search_words("the ferry to the ferry at to"),
            (quoted(&["ferry", "the"]), "to at".to_owned())
        );
        assert_eq!(search_words("at 9% at"), (None, "at 9%".to_owned()));
        assert_eq!(search_words("ferry"), (quoted(&["ferry"]), String::new()));

        // In another case it is the same word, and takes no second place.
        assert_eq!(
            search_words("Ferry AT ferry at FERRY ΤΗΣ της"),
            (quoted(&["Ferry", "ΤΗΣ"]), "AT".to_owned())
        );

        // 40 words, a letter longer each: the 32 longest go to the index, the rest is checked.
        let words: Vec<String> = (3..43).map(|n| "x".repeat(n)).collect();
        let (index, rest) = search_words(&words.join(" "));
        let index = index.expect("long words");
        assert_eq!(index.matches(" AND ").count() + 1, MAX_INDEX_WORDS);
        assert!(index.contains(&format!("\"{}\"", words[8])), "{index}");
        assert!(!index.contains(&format!("\"{}\"", words[7])), "{index}");
        let mut others: Vec<&str> = rest.split(' ').collect();
        others.sort_unstable();
        assert_eq!(others, words[..8]);
    }

    /// [1.1.0 V1] A message that lacks only one of the words of a long search, long or short, is
    /// not found; the one with all of them is.
    #[tokio::test]
    async fn a_long_search_misses_a_message_without_one_of_its_words() {
        let store = Store::open_in_memory().expect("open");
        let mut words: Vec<String> = (0..60).map(|n| format!("lighthouse{n:02}")).collect();
        words.extend(["ferry", "tea", "9%"].map(str::to_owned));
        let all = words.join(" ");
        let whole = chat_with(&store, "whole", &[&all]).await;
        for missing in ["ferry", "tea", "9%", "lighthouse59", "lighthouse00"] {
            let text = all.replace(missing, "-");
            chat_with(&store, missing, &[&text]).await;
        }
        assert_eq!(search(&store, &all).await, [whole]);
        words.reverse();
        assert_eq!(search(&store, &words.join("  ")).await, [whole]);
    }

    /// [1.1.0 V1] A word past the 32 that go to the index is found wherever the index would have
    /// found it: the letters that only the index takes for one are one there too.
    #[tokio::test]
    async fn a_left_over_word_is_found_as_the_index_finds_it() {
        let long: Vec<String> = (0..MAX_INDEX_WORDS)
            .map(|n| format!("lighthouse{n:02}"))
            .collect();
        for (typed, written) in [
            ("ΤΗΣ", "της"),
            ("ΠΩΣ", "πως"),
            ("πως", "ΠΩΣ"),
            ("5µs", "5μs"),
            ("sun", "ſun"),
            ("ferry", "fer\0ry"),
        ] {
            let store = Store::open_in_memory().expect("open");
            let text = format!("{} {written}", long.join(" "));
            let id = chat_with(&store, "a", &[&text]).await;
            for others in [&long[1..], &long[..]] {
                let query = format!("{} {typed}", others.join(" "));
                let found = search(&store, &query).await;
                assert_eq!(found, [id], "{typed} and {} words", others.len());
            }
        }
    }

    /// [1.1.0 V1] The characters up to U+1FFFF but the Chinese and Korean ones and those for
    /// private use: every letter that has a case is among them.
    #[tokio::test]
    async fn letters_that_are_one_in_the_index_are_one_in_the_check() {
        let letters = ('\0'..='\u{33ff}')
            .chain('\u{a000}'..='\u{abff}')
            .chain('\u{f900}'..='\u{1ffff}');
        check_the_letters_of_the_index(letters.collect()).await;
    }

    /// [1.1.0 V1] ...and every character there is. For a new version of SQLite or Rust.
    #[tokio::test]
    #[ignore = "takes about ten seconds; run with --ignored"]
    async fn characters_that_are_one_in_the_index_are_one_in_the_check() {
        check_the_letters_of_the_index(('\0'..=char::MAX).collect()).await;
    }

    /// Puts `letters` through the index of the bundled SQLite: those it takes for the same one,
    /// or leaves out, must be the same, or left out, for `find_lowered`.
    async fn check_the_letters_of_the_index(letters: Vec<char>) {
        let store = Store::open_in_memory().expect("open");
        let mut left_out: HashSet<char> = letters.iter().copied().collect();
        let folded: Vec<(u32, String)> = store
            .call(move |conn| {
                let tx = conn.transaction()?;
                {
                    // One row for each character, which makes one trigram: "ab" and the character.
                    let mut add =
                        tx.prepare("INSERT INTO messages_fts(rowid, search_text) VALUES (?1, ?2)")?;
                    for c in letters {
                        add.execute(params![u32::from(c), format!("ab{c}")])?;
                    }
                }
                tx.execute_batch(
                    "CREATE VIRTUAL TABLE temp.trigrams \
                     USING fts5vocab('main', 'messages_fts', 'instance')",
                )?;
                let mut stmt = tx.prepare("SELECT doc, term FROM temp.trigrams")?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .await
            .expect("trigrams");

        let mut same: HashMap<String, Vec<char>> = HashMap::new();
        for (code, trigram) in folded {
            let c = char::from_u32(code).expect("a character");
            left_out.remove(&c);
            same.entry(trigram).or_default().push(c);
        }
        assert_eq!(same["abσ"].len(), 3, "{:?}", same["abσ"]);

        let mut missed: Vec<String> = left_out
            .iter()
            .filter(|c| find_case_insensitive(&format!("a{c}b"), "ab").is_none())
            .map(|c| format!("{c:?} is left out"))
            .collect();
        for letters in same.values() {
            for other in &letters[1..] {
                let (one, other) = (letters[0].to_string(), other.to_string());
                if find_case_insensitive(&one, &other) != Some(0)
                    || find_case_insensitive(&other, &one) != Some(0)
                {
                    missed.push(format!("{one:?} is {other:?}"));
                }
            }
        }
        missed.sort_unstable();
        assert!(missed.is_empty(), "{missed:#?}");
    }

    /// [1.1.0 V1] A snippet is cut from the text as it was written, also after letters that take
    /// more or fewer bytes in lower case.
    #[test]
    fn a_snippet_is_cut_right_after_letters_that_change_their_length() {
        let before = "\u{212A}\u{212B}İẞſ\u{1FBE}\u{0345}Ⱥϐϵẛ".repeat(20);
        let text = format!("{before} πως {}", "ẞİ".repeat(100));
        assert_eq!(find_case_insensitive(&text, "ΠΩΣ"), text.find("πως"));
        let start = before.char_indices().rev().nth(28).expect("long").0;
        let expected = format!("…{} πως {}…", &before[start..], "ẞİ".repeat(33));
        assert_eq!(snippet(&text, "ΠΩΣ"), expected);
        assert_eq!(search_snippet(&text, "zebra ΠΩΣ"), expected);
    }

    /// [1.1.0 V1] The snippet is of the newest message that holds every word.
    #[tokio::test]
    async fn the_snippet_of_several_words_is_of_a_message_with_all_of_them() {
        let store = Store::open_in_memory().expect("open");
        chat_with(
            &store,
            "a",
            &[
                "old: lisbon by ferry",
                "new: ferry to lisbon",
                "only the ferry",
            ],
        )
        .await;
        let hits = store
            .list_chats(ListChats {
                query: Some("lisbon ferry".into()),
                ..ListChats::default()
            })
            .await
            .expect("search");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].snippet.as_deref(), Some("new: ferry to lisbon"));
    }

    /// [1.1.0 V1] The text around the whole search when it stands in the message as typed, else
    /// around the first word of it.
    #[test]
    fn a_search_snippet_is_around_the_whole_text_or_the_first_word() {
        let pad = "x ".repeat(100);
        let text = format!("needle {pad}thread {pad}Needle Thread {pad}");
        let whole = search_snippet(&text, "needle thread");
        assert!(whole.contains("Needle Thread"), "{whole}");
        let first = search_snippet(&text, "thread needle");
        assert!(first.contains("x thread x"), "{first}");
        assert!(!first.contains("Needle"), "{first}");
        // A word that is not there is passed over.
        let second = search_snippet(&text, "zebra thread");
        assert!(second.contains("x thread x"), "{second}");
        assert_eq!(search_snippet("short", "zzz yyy"), "short");
    }

    /// [1.1.0 V1] A copied message keeps the date it was written; the chat it is copied into is
    /// used now, and shows it, as with any other message.
    #[tokio::test]
    async fn a_copied_message_keeps_its_date() {
        let store = Store::open_in_memory().expect("open");
        let id = chat(&store, "branch").await;
        store
            .call(|conn| Ok(conn.execute("UPDATE chats SET updated_at = 1000", [])?))
            .await
            .expect("age the chat");
        let first = store
            .insert_message_copy(msg(id, None, Role::User, "old ferry"), 500)
            .await
            .expect("copy");
        let second = store
            .insert_message_copy(msg(id, Some(first), Role::Assistant, "old reply"), 600)
            .await
            .expect("copy");
        let path = store.current_path(id).await.expect("path");
        let dates: Vec<_> = path.iter().map(|m| (m.id, m.created_at)).collect();
        assert_eq!(dates, [(first, 500), (second, 600)]);
        let chat = store.get_chat(id).await.expect("get").expect("chat");
        assert!(chat.updated_at > 1000, "{}", chat.updated_at);
        assert_eq!(search(&store, "ferry").await, [id]);
        let nowhere = msg(ChatId(999), None, Role::User, "x");
        assert!(matches!(
            store.insert_message_copy(nowhere, 1).await,
            Err(StoreError::NotFound { .. })
        ));
    }

    /// Archives (or brings back) a chat.
    async fn archive(store: &Store, id: ChatId, archived: bool) {
        store
            .update_chat(
                id,
                ChatPatch {
                    archived: Some(archived),
                    ..ChatPatch::default()
                },
            )
            .await
            .expect("archive");
    }

    /// [1.1.0 V1] The archived chats can be left out, listed with the others, or listed alone:
    /// with and without a search, and in a project and out of it.
    #[tokio::test]
    async fn archived_chats_are_left_out_included_or_listed_alone() {
        let store = Store::open_in_memory().expect("open");
        let project = store
            .create_project("Book".into())
            .await
            .expect("project")
            .id;
        // [here, archived] outside the project, then the same inside it.
        let mut chats = Vec::new();
        for in_project in [false, true] {
            for archived in [false, true] {
                let new = NewChat {
                    title: "Budget plan".into(),
                    ..NewChat::default()
                };
                let id = if in_project {
                    store.create_chat_in_project(project, new).await
                } else {
                    store.create_chat(new).await
                }
                .expect("chat");
                store
                    .insert_message(msg(id, None, Role::User, "the zebra costs 9%"))
                    .await
                    .expect("message");
                if archived {
                    archive(&store, id, true).await;
                }
                chats.push(id);
            }
        }

        for query in [
            None,
            Some("budget"),
            Some("plan budget"),
            Some("zebra"),
            Some("costs zebra 9%"),
            Some("9%"),
        ] {
            let ask = |include_archived, only_archived, project_id| {
                listed(
                    &store,
                    ListChats {
                        query: query.map(str::to_owned),
                        include_archived,
                        only_archived,
                        project_id,
                        ..ListChats::default()
                    },
                )
            };
            let inside = Some(project);
            assert_eq!(ask(false, false, None).await, [chats[0], chats[2]]);
            assert_eq!(ask(true, false, None).await, chats, "{query:?}");
            assert_eq!(ask(false, true, None).await, [chats[1], chats[3]]);
            assert_eq!(ask(false, false, inside).await, [chats[2]], "{query:?}");
            assert_eq!(ask(true, false, inside).await, chats[2..], "{query:?}");
            assert_eq!(ask(false, true, inside).await, [chats[3]], "{query:?}");
            // Archived only wins over archived too.
            assert_eq!(ask(true, true, None).await, [chats[1], chats[3]]);
        }
        assert_eq!(store.count_chats(false).await.expect("count"), 2);
        assert_eq!(store.count_archived_chats().await.expect("archived"), 2);
        store.delete_chat(chats[1]).await.expect("delete");
        assert_eq!(store.count_archived_chats().await.expect("archived"), 1);
        archive(&store, chats[3], false).await;
        assert_eq!(store.count_archived_chats().await.expect("archived"), 0);
    }

    /// [1.1.0 V1] A request written before `only_archived` reads as one without it.
    #[test]
    fn a_list_request_without_only_archived_still_reads() {
        let old: ListChats =
            serde_json::from_str(r#"{"query":null,"limit":5,"offset":0,"include_archived":true}"#)
                .expect("an older request");
        assert!(old.include_archived);
        assert!(!old.only_archived);
    }

    /// [1.1.0 V1] Archiving a chat and bringing it back changes nothing else about it: not when
    /// it was last used, not its pin, not its project. A chat that is not there is an error.
    #[tokio::test]
    async fn archiving_changes_only_the_archive() {
        let store = Store::open_in_memory().expect("open");
        let project = store
            .create_project("Book".into())
            .await
            .expect("project")
            .id;
        let id = store
            .create_chat_in_project(project, NewChat::default())
            .await
            .expect("chat");
        store
            .set_chat_pinned_at(id, true, 5_000)
            .await
            .expect("pin");
        store
            .call(|conn| Ok(conn.execute("UPDATE chats SET updated_at = 1000", [])?))
            .await
            .expect("age the chat");
        let before = store.get_chat(id).await.expect("get").expect("chat");

        archive(&store, id, true).await;
        let after = store.get_chat(id).await.expect("get").expect("chat");
        assert_eq!(
            after,
            Chat {
                archived: true,
                ..before.clone()
            }
        );
        assert_eq!(after.updated_at, 1000);
        assert_eq!(after.pinned_at, Some(5_000));
        archive(&store, id, true).await; // twice is once
        archive(&store, id, false).await;
        assert_eq!(store.get_chat(id).await.expect("get"), Some(before));

        let missing = store
            .update_chat(
                ChatId(999),
                ChatPatch {
                    archived: Some(true),
                    ..ChatPatch::default()
                },
            )
            .await;
        assert!(matches!(
            missing,
            Err(StoreError::NotFound {
                what: "chat",
                id: 999
            })
        ));
    }

    #[tokio::test]
    async fn list_orders_by_activity_and_pages() {
        let store = Store::open_in_memory().expect("open");
        let first = chat(&store, "first").await;
        let second = chat(&store, "second").await;
        let third = chat(&store, "third").await;
        store
            .call(|conn| Ok(conn.execute("UPDATE chats SET updated_at = 1000", [])?))
            .await
            .expect("age chats");
        // New activity in `first` moves it to the top.
        store
            .insert_message(msg(first, None, Role::User, "bump"))
            .await
            .expect("bump");
        let all = store.list_chats(ListChats::default()).await.expect("list");
        assert_eq!(all[0].id, first);
        assert_eq!(all.len(), 3);
        let page = store
            .list_chats(ListChats {
                limit: 1,
                offset: 1,
                ..ListChats::default()
            })
            .await
            .expect("page");
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, all[1].id);

        store
            .update_chat(
                second,
                ChatPatch {
                    archived: Some(true),
                    ..ChatPatch::default()
                },
            )
            .await
            .expect("archive");
        let visible = store.list_chats(ListChats::default()).await.expect("list");
        assert_eq!(visible.len(), 2);
        assert!(!visible.iter().any(|c| c.id == second));
        let everything = store
            .list_chats(ListChats {
                include_archived: true,
                ..ListChats::default()
            })
            .await
            .expect("list all");
        assert_eq!(everything.len(), 3);
        assert!(everything.iter().any(|c| c.id == third));
    }

    /// [0.5.0 A6] The chat list says how many chats there are (the search box shows the number),
    /// and the number is the list's own: archived chats are left out unless asked for.
    #[tokio::test]
    async fn count_chats_counts_unarchived_by_default() {
        let store = Store::open_in_memory().expect("open");
        assert_eq!(store.count_chats(false).await.expect("none yet"), 0);
        assert_eq!(store.count_chats(true).await.expect("none yet, all"), 0);
        let first = chat(&store, "first").await;
        let second = chat(&store, "second").await;
        chat(&store, "third").await;
        store
            .update_chat(
                second,
                ChatPatch {
                    archived: Some(true),
                    ..ChatPatch::default()
                },
            )
            .await
            .expect("archive");
        assert_eq!(store.count_chats(false).await.expect("count"), 2);
        assert_eq!(store.count_chats(true).await.expect("count all"), 3);
        // The same chats the list shows.
        let listed = store.list_chats(ListChats::default()).await.expect("list");
        assert_eq!(listed.len(), 2);
        // It follows a delete.
        store.delete_chat(first).await.expect("delete");
        assert_eq!(store.count_chats(false).await.expect("after delete"), 1);
        assert_eq!(store.count_chats(true).await.expect("after delete, all"), 2);
    }

    #[tokio::test]
    async fn delete_cascades_and_cleans_the_index() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "doomed").await;
        let keep = chat(&store, "kept").await;
        let u = store
            .insert_message(msg(c, None, Role::User, "unique needle text"))
            .await
            .expect("u");
        let a = store
            .insert_message(msg(c, Some(u), Role::Assistant, "reply"))
            .await
            .expect("a");
        store
            .insert_message(msg(keep, None, Role::User, "other"))
            .await
            .expect("keep");
        store
            .call(move |conn| {
                conn.execute(
                    "INSERT INTO tool_calls (message_id, call_id, server, tool, arguments, status, started_at) \
                     VALUES (?1, 'c1', 'files', 'read_file', '{}', 'ok', 0)",
                    [a],
                )?;
                Ok(())
            })
            .await
            .expect("tool call");

        store.delete_chat(c).await.expect("delete");
        assert!(store.get_chat(c).await.expect("get").is_none());
        assert!(store.get_message(u).await.expect("get").is_none());
        let (messages, calls, fts_ok): (i64, i64, bool) = store
            .call(move |conn| {
                let m = conn.query_row(
                    "SELECT count(*) FROM messages WHERE chat_id = ?1",
                    [c],
                    |r| r.get(0),
                )?;
                let t = conn.query_row("SELECT count(*) FROM tool_calls", [], |r| r.get(0))?;
                // rank = 1 also compares the index with the external content table; the
                // plain form only checks the index's internal consistency.
                conn.execute(
                    "INSERT INTO messages_fts(messages_fts, rank) VALUES ('integrity-check', 1)",
                    [],
                )?;
                // No index entry survives for the deleted rows (the join in list_chats
                // would hide a stale one, so look at the index directly).
                let stale: i64 = conn.query_row(
                    "SELECT count(*) FROM messages_fts WHERE messages_fts MATCH '\"needle\"'",
                    [],
                    |r| r.get(0),
                )?;
                Ok((m, t, stale == 0))
            })
            .await
            .expect("counts");
        assert_eq!((messages, calls, fts_ok), (0, 0, true));
        let hits = store
            .list_chats(ListChats {
                query: Some("needle".into()),
                ..ListChats::default()
            })
            .await
            .expect("search");
        assert!(hits.is_empty());
        assert!(matches!(
            store.delete_chat(c).await,
            Err(StoreError::NotFound { .. })
        ));
        assert_eq!(store.current_path(keep).await.expect("kept").len(), 1);
    }

    #[tokio::test]
    async fn a_new_chat_never_inherits_a_deleted_chats_id_or_audit_rows() {
        use crate::audit::{AuditDecision, AuditEntry, AuditQuery};

        let store = Store::open_in_memory().expect("open");
        let old = chat(&store, "old").await;
        let old_msg = store
            .insert_message(msg(old, None, Role::User, "hi"))
            .await
            .expect("message");
        store
            .append_audit(AuditEntry {
                ts: None,
                chat_id: Some(old),
                server: "files".into(),
                tool: "delete_file".into(),
                arguments: json!({ "path": "a" }),
                preview: "Delete a".into(),
                risk: "destructive".into(),
                decision: AuditDecision::AllowOnce,
                decided_by: "user".into(),
                note: None,
                parent_audit_id: None,
                result: None,
            })
            .await
            .expect("audit");
        store.delete_chat(old).await.expect("delete");

        let new = chat(&store, "new").await;
        assert_ne!(new, old, "chat id reused");
        let new_msg = store
            .insert_message(msg(new, None, Role::User, "hello"))
            .await
            .expect("message");
        assert_ne!(new_msg, old_msg, "message id reused");
        // A stale handle from the deleted chat cannot touch the new chat's message.
        assert!(matches!(
            store
                .update_message(
                    old_msg,
                    MessagePatch {
                        status: Some(MessageStatus::Stopped),
                        ..MessagePatch::default()
                    }
                )
                .await,
            Err(StoreError::NotFound { .. })
        ));
        let rows = store
            .list_audit(AuditQuery {
                chat_id: Some(new),
                ..AuditQuery::default()
            })
            .await
            .expect("audit for the new chat");
        assert!(rows.is_empty(), "{rows:?}");
    }

    #[test]
    fn snippet_windows_and_flattens() {
        let long = format!("{}needle{}", "a ".repeat(40), "b\n".repeat(80));
        let s = snippet(&long, "NEEDLE");
        assert!(s.starts_with('…'), "{s}");
        assert!(s.ends_with('…'), "{s}");
        assert!(s.contains("needle"));
        assert!(!s.contains('\n'));
        assert_eq!(snippet("short", "zzz"), "short");
        assert_eq!(snippet("", "x"), "");
        assert_eq!(find_case_insensitive("ÄbC", "äB"), Some(0));
        assert_eq!(find_case_insensitive("xyz", "q"), None);
    }

    #[tokio::test]
    async fn pinned_chats_come_first_newest_pin_first() {
        let store = Store::open_in_memory().expect("open");
        let a = chat(&store, "a").await;
        let b = chat(&store, "b").await;
        let c = chat(&store, "c").await;
        store
            .set_chat_pinned_at(a, true, 1_000)
            .await
            .expect("pin a");
        store
            .set_chat_pinned_at(b, true, 2_000)
            .await
            .expect("pin b");
        // Pinning twice keeps the first timestamp.
        store
            .set_chat_pinned_at(a, true, 9_000)
            .await
            .expect("re-pin a");
        let list = store.list_chats(ListChats::default()).await.expect("list");
        assert_eq!(list.iter().map(|x| x.id).collect::<Vec<_>>(), vec![b, a, c]);
        assert_eq!(list[0].pinned_at, Some(2_000));
        assert_eq!(list[1].pinned_at, Some(1_000));
        assert_eq!(list[2].pinned_at, None);

        store.set_chat_pinned(b, false).await.expect("unpin b");
        let list2 = store.list_chats(ListChats::default()).await.expect("list2");
        assert_eq!(list2[0].id, a);
        assert!(matches!(
            store.set_chat_pinned(ChatId(999), true).await,
            Err(StoreError::NotFound { .. })
        ));
    }

    #[tokio::test]
    async fn pinned_chats_fall_inside_the_limit_and_keep_updated_at() {
        let store = Store::open_in_memory().expect("open");
        let first = chat(&store, "first").await;
        let before = store.get_chat(first).await.unwrap().unwrap().updated_at;
        let _second = chat(&store, "second").await;
        let _third = chat(&store, "third").await;
        store
            .set_chat_pinned_at(first, true, 5_000)
            .await
            .expect("pin");
        assert_eq!(
            store.get_chat(first).await.unwrap().unwrap().updated_at,
            before
        );
        let limited = store
            .list_chats(ListChats {
                limit: 1,
                ..Default::default()
            })
            .await
            .expect("list");
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].id, first);
    }

    #[tokio::test]
    async fn deleting_a_chat_redacts_its_audit_rows_in_the_same_transaction() {
        use crate::audit::{AuditDecision, AuditEntry, AuditQuery};
        let store = Store::open_in_memory().expect("open");
        let a = chat(&store, "a").await;
        let b = chat(&store, "b").await;
        let a_row = store
            .append_audit(AuditEntry {
                ts: None,
                chat_id: Some(a),
                server: "files".into(),
                tool: "read_file".into(),
                arguments: json!({ "path": "/secret/a.txt" }),
                preview: "Read /secret/a.txt".into(),
                risk: "read".into(),
                decision: AuditDecision::AllowOnce,
                decided_by: "user".into(),
                note: Some("my note".into()),
                parent_audit_id: None,
                result: None,
            })
            .await
            .expect("audit a");
        let b_row = store
            .append_audit(AuditEntry {
                ts: None,
                chat_id: Some(b),
                server: "files".into(),
                tool: "read_file".into(),
                arguments: json!({ "path": "/keep/b.txt" }),
                preview: "Read /keep/b.txt".into(),
                risk: "read".into(),
                decision: AuditDecision::AllowOnce,
                decided_by: "user".into(),
                note: None,
                parent_audit_id: None,
                result: None,
            })
            .await
            .expect("audit b");
        store.delete_chat(a).await.expect("delete a");
        // Late completion on a redacted row keeps no result_summary.
        store
            .complete_audit(a_row, "ok".into(), Some("secret result".into()), Some(9))
            .await
            .expect("late complete");
        let got_a = store.get_audit(a_row).await.unwrap().unwrap();
        assert!(got_a.redacted);
        assert_eq!(got_a.arguments["redacted"], json!(true));
        assert_eq!(got_a.preview, "");
        assert_eq!(got_a.note, None);
        assert_eq!(got_a.result_status.as_deref(), Some("ok"));
        assert_eq!(got_a.result_summary, None);

        let got_b = store.get_audit(b_row).await.unwrap().unwrap();
        assert!(!got_b.redacted);
        assert_eq!(got_b.arguments["path"], json!("/keep/b.txt"));
        assert_eq!(
            store
                .list_audit(AuditQuery {
                    chat_id: Some(a),
                    ..Default::default()
                })
                .await
                .unwrap()
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn append_part_updates_content_only() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "c").await;
        let m = store
            .insert_message(msg(c, None, Role::User, "hello"))
            .await
            .expect("msg");
        store
            .append_part(m, json!({ "type": "appNote", "text": "hidden task note" }))
            .await
            .expect("append_part");
        let got = store.get_message(m).await.unwrap().unwrap();
        assert_eq!(got.search_text, "hello");
        assert_eq!(got.content.as_array().unwrap().len(), 2);
        assert_eq!(got.content[1]["type"], json!("appNote"));
    }

    #[tokio::test]
    async fn siblings_on_path_matches_siblings_for_every_message() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "tree").await;
        let r1 = store
            .insert_message(msg(c, None, Role::User, "r1"))
            .await
            .unwrap();
        let _r2 = store
            .insert_message(msg(c, None, Role::User, "r2"))
            .await
            .unwrap();
        let a1 = store
            .insert_message(msg(c, Some(r1), Role::Assistant, "a1"))
            .await
            .unwrap();
        let a2 = store
            .insert_message(msg(c, Some(r1), Role::Assistant, "a2"))
            .await
            .unwrap();
        let u2 = store
            .insert_message(msg(c, Some(a2), Role::User, "u2"))
            .await
            .unwrap();
        store.set_leaf(c, u2).await.unwrap();

        let path = store.current_path(c).await.unwrap();
        let bulk = store.siblings_on_path(c, None).await.unwrap();
        for m in &path {
            assert_eq!(
                bulk.get(&m.id).unwrap(),
                &store.siblings(m.id).await.unwrap()
            );
        }

        let after = store
            .messages_after_on_path(c, r1)
            .await
            .unwrap()
            .expect("on path");
        assert_eq!(
            after.messages.iter().map(|m| m.id).collect::<Vec<_>>(),
            vec![a2, u2]
        );
        assert_eq!(after.siblings.get(&a2).unwrap(), &vec![a1, a2]);

        // Off-path message returns None.
        assert!(store.messages_after_on_path(c, a1).await.unwrap().is_none());
    }

    /// [0.6.5 D6.1] Measures loading a 1,000-message chat with tool steps and 20 branches:
    /// N per-message `siblings` queries vs one bulk `siblings_on_path` query and incremental
    /// `messages_after_on_path`. Ignored by default so normal test runs stay fast.
    #[tokio::test]
    #[ignore = "D6.1 timing measurement; run with --ignored --nocapture"]
    async fn long_chat_timing() {
        let store = Store::open_in_memory().expect("open");
        let c = chat(&store, "long-chat-1000").await;
        let mut parent = None;
        for i in 0..1000 {
            let role = match i % 3 {
                0 => Role::User,
                1 => Role::Assistant,
                _ => Role::Tool,
            };
            let id = store
                .insert_message(msg(c, parent, role, &format!("message {i}")))
                .await
                .unwrap();
            // Seed 20 branches along the thread.
            if i > 0 && i % 50 == 0 {
                let _alt = store
                    .insert_message(msg(c, parent, role, &format!("branch alt {i}")))
                    .await
                    .unwrap();
            }
            parent = Some(id);
        }
        let leaf = parent.unwrap();
        store.set_leaf(c, leaf).await.unwrap();

        let t0 = std::time::Instant::now();
        let path = store.current_path(c).await.unwrap();
        for m in &path {
            let _ = store.siblings(m.id).await.unwrap();
        }
        let per_msg_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = std::time::Instant::now();
        let path2 = store.current_path(c).await.unwrap();
        let bulk = store.siblings_on_path(c, Some(leaf)).await.unwrap();
        let bulk_ms = t1.elapsed().as_secs_f64() * 1000.0;

        let prev_id = path2[path2.len() - 2].id;
        let t2 = std::time::Instant::now();
        let after = store
            .messages_after_on_path(c, prev_id)
            .await
            .unwrap()
            .unwrap();
        let after_ms = t2.elapsed().as_secs_f64() * 1000.0;

        assert_eq!(path.len(), 1000);
        assert_eq!(bulk.len(), 1000);
        assert_eq!(after.messages.len(), 1);
        eprintln!(
            "D6.1 long_chat_timing (1000 msgs, 20 branches): N+1={per_msg_ms:.2}ms, bulk={bulk_ms:.2}ms, after={after_ms:.2}ms"
        );
    }

    /// SQLite stops a cascade after 1000 levels, and every reply is one level below the last.
    #[tokio::test]
    async fn a_chat_with_a_very_long_branch_can_be_deleted() {
        let store = Store::open_in_memory().expect("open");
        let long = chat(&store, "long").await;
        let other = chat(&store, "other").await;
        let kept = store
            .insert_message(msg(other, None, Role::User, "one"))
            .await
            .expect("message");
        let reply = store
            .insert_message(msg(other, Some(kept), Role::Assistant, "two"))
            .await
            .expect("message");
        store
            .call(move |c| {
                let tx = c.transaction()?;
                let mut parent: Option<i64> = None;
                for i in 0..1_500 {
                    tx.execute(
                        "INSERT INTO messages (chat_id, parent_id, role, content, search_text, \
                         created_at) VALUES (?1, ?2, 'user', '[]', 'x', ?3)",
                        params![long, parent, i],
                    )?;
                    parent = Some(tx.last_insert_rowid());
                }
                tx.commit()?;
                Ok(())
            })
            .await
            .expect("messages");

        store.delete_chat(long).await.expect("delete");

        assert!(store.get_chat(long).await.expect("get").is_none());
        let left: Vec<(i64, Option<i64>)> = store
            .call(|c| {
                let mut stmt = c.prepare("SELECT id, parent_id FROM messages ORDER BY id")?;
                let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .await
            .expect("rows");
        assert_eq!(left, [(kept.0, None), (reply.0, Some(kept.0))]);
    }

    #[tokio::test]
    async fn search_ignores_case_in_every_language() {
        let store = Store::open_in_memory().expect("open");
        let russian = chat(&store, "Привет").await;
        let german = chat(&store, "Über uns").await;
        let french = chat(&store, "x").await;
        store
            .insert_message(msg(french, None, Role::User, "un ÉA ici"))
            .await
            .expect("message");
        for (query, expected) in [("привет", russian), ("über", german), ("éa", french)] {
            let found = store
                .list_chats(ListChats {
                    query: Some(query.into()),
                    ..ListChats::default()
                })
                .await
                .expect("search");
            let found: Vec<ChatId> = found.iter().map(|c| c.id).collect();
            assert_eq!(found, [expected], "{query}");
        }
    }
}
