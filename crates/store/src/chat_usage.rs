//! What the models have written, counted from the chats on this computer (1.1.0 V1): replies,
//! tokens, thinking time and speed, in all and for each model.
//!
//! Everything is read from the columns `messages` already has; nothing is written and nothing
//! is counted anywhere else.

use rusqlite::{Connection, named_params};
use serde::{Deserialize, Serialize};

use crate::Store;
use crate::error::StoreError;
use crate::ids::now_ms;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Result of [`Store::chat_usage_stats`]: the totals, and a row for each model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChatUsageStats {
    /// Replies: messages a model wrote. A reply that used tools is one for each step, because
    /// each step is a message with its own numbers.
    pub replies: u64,
    /// Tokens the models read.
    pub prompt_tokens: u64,
    /// Tokens the models wrote.
    pub completion_tokens: u64,
    /// How long the models thought before they answered, in milliseconds.
    pub thinking_ms: u64,
    /// One row for each model, the one that wrote most first.
    pub models: Vec<ModelUsage>,
}

/// One model's part of [`ChatUsageStats`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelUsage {
    /// The model as its replies name it; `None` for the replies that name none.
    pub model_ref: Option<String>,
    /// Replies it wrote.
    pub replies: u64,
    /// Tokens it read.
    pub prompt_tokens: u64,
    /// Tokens it wrote.
    pub completion_tokens: u64,
    /// How long it thought, in milliseconds.
    pub thinking_ms: u64,
    /// When it last wrote a reply (Unix ms).
    pub last_used_at: i64,
    /// Its speed: the tokens of the replies that have a speed, over the time those tokens took.
    /// `None` when no reply has both.
    pub tokens_per_second: Option<f64>,
}

fn chat_usage_stats(conn: &Connection, since: i64) -> Result<ChatUsageStats, StoreError> {
    let mut stmt = conn.prepare(
        "SELECT NULLIF(model_ref, '') AS model, count(*), \
         coalesce(sum(prompt_tokens), 0), coalesce(sum(completion_tokens), 0) AS written, \
         coalesce(sum(thinking_ms), 0), max(created_at), \
         sum(completion_tokens) FILTER (WHERE completion_tokens > 0 AND tokens_per_second > 0) \
         / sum(completion_tokens / tokens_per_second) \
           FILTER (WHERE completion_tokens > 0 AND tokens_per_second > 0) \
         FROM messages WHERE role = 'assistant' AND created_at >= :since \
         GROUP BY model ORDER BY written DESC, count(*) DESC, model",
    )?;
    let rows = stmt.query_map(named_params! { ":since": since }, |r| {
        Ok(ModelUsage {
            model_ref: r.get(0)?,
            replies: r.get(1)?,
            prompt_tokens: r.get(2)?,
            completion_tokens: r.get(3)?,
            thinking_ms: r.get(4)?,
            last_used_at: r.get(5)?,
            tokens_per_second: r.get(6)?,
        })
    })?;
    let mut stats = ChatUsageStats::default();
    for row in rows {
        let row = row?;
        stats.replies += row.replies;
        stats.prompt_tokens += row.prompt_tokens;
        stats.completion_tokens += row.completion_tokens;
        stats.thinking_ms += row.thinking_ms;
        stats.models.push(row);
    }
    Ok(stats)
}

impl Store {
    /// What the models wrote in the last `since_days` days (each 24 hours, up to now), or ever
    /// when it is `None`. Archived chats count; deleted ones are gone.
    pub async fn chat_usage_stats(
        &self,
        since_days: Option<u32>,
    ) -> Result<ChatUsageStats, StoreError> {
        self.chat_usage_stats_at(since_days, now_ms()).await
    }

    /// [`Store::chat_usage_stats`] as of an explicit time (Unix ms).
    pub async fn chat_usage_stats_at(
        &self,
        since_days: Option<u32>,
        now: i64,
    ) -> Result<ChatUsageStats, StoreError> {
        let since = since_days.map_or(i64::MIN, |days| {
            now.saturating_sub(i64::from(days) * DAY_MS)
        });
        self.call(move |c| chat_usage_stats(c, since)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChatId, ChatPatch, MessagePatch, MessageStatus, NewChat, NewMessage, Role};
    use serde_json::json;

    /// What a reply recorded: tokens read, tokens written, tokens per second, thinking time.
    type Recorded = (Option<u64>, Option<u64>, Option<f64>, Option<i64>);
    const NOTHING: Recorded = (None, None, None, None);

    async fn message(
        store: &Store,
        chat: ChatId,
        role: Role,
        model: Option<&str>,
        at: i64,
        (prompt_tokens, completion_tokens, tokens_per_second, thinking_ms): Recorded,
    ) {
        let id = store
            .insert_message(NewMessage {
                chat_id: chat,
                parent_id: None,
                role,
                content: json!([]),
                reasoning: None,
                status: MessageStatus::Complete,
                model_ref: model.map(str::to_owned),
                search_text: String::new(),
            })
            .await
            .expect("message");
        store
            .update_message(
                id,
                MessagePatch {
                    prompt_tokens,
                    completion_tokens,
                    tokens_per_second,
                    thinking_ms,
                    ..MessagePatch::default()
                },
            )
            .await
            .expect("numbers");
        store
            .call(move |conn| {
                Ok(conn.execute(
                    "UPDATE messages SET created_at = ?1 WHERE id = ?2",
                    (at, id),
                )?)
            })
            .await
            .expect("time");
    }

    async fn new_chat(store: &Store) -> ChatId {
        store.create_chat(NewChat::default()).await.expect("chat")
    }

    #[tokio::test]
    async fn no_replies_is_all_zero() {
        let store = Store::open_in_memory().expect("open");
        for days in [None, Some(0), Some(7), Some(u32::MAX)] {
            assert_eq!(
                store.chat_usage_stats(days).await.expect("empty"),
                ChatUsageStats::default()
            );
        }
        // What a person wrote is not a reply, whatever its row holds.
        let c = new_chat(&store).await;
        let numbers = (Some(5), Some(5), Some(5.0), Some(5));
        for role in [Role::User, Role::System, Role::Tool] {
            message(&store, c, role, Some("a"), 1, numbers).await;
        }
        assert_eq!(
            store.chat_usage_stats(None).await.expect("no replies"),
            ChatUsageStats::default()
        );
    }

    /// One short, fast reply does not outweigh a long, slow one: 1000 tokens at 10 a second and
    /// 10 tokens at 100 a second are 1010 tokens in 100.1 seconds.
    #[tokio::test]
    async fn the_speed_is_weighted_by_the_time_the_tokens_took() {
        let store = Store::open_in_memory().expect("open");
        let c = new_chat(&store).await;
        for numbers in [
            (Some(20), Some(1000), Some(10.0), Some(1500)),
            (Some(30), Some(10), Some(100.0), None),
            // Counted, but with no speed or no tokens they say nothing about the speed.
            (Some(1), Some(500), None, None),
            (Some(1), Some(500), Some(0.0), None),
            (Some(1), None, Some(900.0), None),
            (Some(1), Some(0), Some(900.0), None),
            (None, None, None, Some(500)),
            NOTHING,
        ] {
            message(&store, c, Role::Assistant, Some("a"), 7, numbers).await;
        }
        let stats = store.chat_usage_stats(None).await.expect("stats");
        assert_eq!(stats.replies, 8);
        assert_eq!(stats.prompt_tokens, 54);
        assert_eq!(stats.completion_tokens, 2010);
        assert_eq!(stats.thinking_ms, 2000);
        let [row] = &stats.models[..] else {
            panic!("one model: {stats:?}");
        };
        assert_eq!(
            (row.replies, row.prompt_tokens, row.completion_tokens),
            (8, 54, 2010)
        );
        assert_eq!((row.thinking_ms, row.last_used_at), (2000, 7));
        let speed = row.tokens_per_second.expect("a speed");
        assert!((speed - 1010.0 / 100.1).abs() < 1e-9, "{speed}");
    }

    #[tokio::test]
    async fn each_model_has_a_row_and_the_rows_add_up() {
        let store = Store::open_in_memory().expect("open");
        let c = new_chat(&store).await;
        let archived = new_chat(&store).await;
        let some = |n| (Some(n), Some(n), Some(10.0), Some(1));
        message(&store, c, Role::Assistant, Some("small"), 5, some(10)).await;
        message(&store, c, Role::Assistant, Some("small"), 3, some(10)).await;
        message(&store, archived, Role::Assistant, Some("big"), 4, some(90)).await;
        message(&store, c, Role::Assistant, Some("silent"), 9, NOTHING).await;
        // No name and an empty name are the same row.
        message(&store, c, Role::Assistant, None, 1, some(1)).await;
        message(&store, c, Role::Assistant, Some(""), 2, some(1)).await;
        store
            .update_chat(
                archived,
                ChatPatch {
                    archived: Some(true),
                    ..ChatPatch::default()
                },
            )
            .await
            .expect("archive");

        let stats = store.chat_usage_stats(None).await.expect("stats");
        let rows: Vec<_> = stats
            .models
            .iter()
            .map(|m| {
                (
                    m.model_ref.as_deref(),
                    m.replies,
                    m.completion_tokens,
                    m.last_used_at,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (Some("big"), 1, 90, 4),
                (Some("small"), 2, 20, 5),
                (None, 2, 2, 2),
                (Some("silent"), 1, 0, 9),
            ]
        );
        assert_eq!(stats.models[3].tokens_per_second, None);
        assert_eq!(stats.replies, 6);
        assert_eq!(stats.completion_tokens, 112);
        assert_eq!(stats.thinking_ms, 5);
    }

    /// A day is 24 hours back from now, and its first millisecond is in.
    #[tokio::test]
    async fn since_days_counts_from_the_first_millisecond() {
        let store = Store::open_in_memory().expect("open");
        let c = new_chat(&store).await;
        let now = 100 * DAY_MS;
        for at in [
            now,
            now - 7 * DAY_MS,
            now - 7 * DAY_MS - 1,
            now - 30 * DAY_MS,
            1,
        ] {
            message(&store, c, Role::Assistant, Some("a"), at, NOTHING).await;
        }
        for (days, replies) in [
            (Some(0), 1),
            (Some(6), 1),
            (Some(7), 2),
            (Some(8), 3),
            (Some(30), 4),
            (Some(u32::MAX), 5),
            (None, 5),
        ] {
            let stats = store.chat_usage_stats_at(days, now).await.expect("stats");
            assert_eq!(stats.replies, replies, "{days:?}");
        }
    }
}
