//! Repeating scheduled prompts and their run history (0.7.0 C14).
//!
//! Each schedule snapshots the chat configuration (model, tool prefs, working folder,
//! system prompt) at creation time so deleting the source chat never breaks the schedule.
//! Scheduled runs are keyed by local wall-clock `due_at` (`YYYY-MM-DDTHH:MM`) with a
//! unique partial index so DST changes, clock setbacks, or restarts never run the same
//! due slot twice.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Store;
use crate::error::StoreError;
use crate::ids::{ChatId, JsonColumn, json_text, now_ms, sql_enum};

/// Maximum number of schedules allowed in the store.
pub const MAX_SCHEDULES: usize = 50;

/// Maximum number of run rows retained per schedule.
pub const MAX_RUNS_PER_SCHEDULE: usize = 100;

/// Maximum length of a schedule name (characters).
pub const MAX_SCHEDULE_NAME_CHARS: usize = 200;

/// Maximum length of a schedule prompt (characters).
pub const MAX_SCHEDULE_PROMPT_CHARS: usize = 20_000;

sql_enum!(
    /// Whether a run was triggered by the schedule clock or clicked manually ("Run now").
    ScheduleRunKind, "schedule run kind" {
        /// Triggered automatically at a due wall-clock slot.
        Scheduled => "scheduled",
        /// Triggered manually via Run now.
        Manual => "manual",
    }
);

sql_enum!(
    /// Outcome state of one scheduled run.
    ScheduleRunState, "schedule run state" {
        /// Turn started and has not finished yet.
        Started => "started",
        /// Turn finished (normally, stopped, or errored — details in `reason`).
        Done => "done",
        /// The due slot was more than 10 minutes past when the app checked.
        Missed => "missed",
        /// The schedule could not run (e.g., model missing or failed to load).
        Skipped => "skipped",
    }
);

/// How often a schedule repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScheduleRuleKind {
    /// Every day at `time`.
    Daily,
    /// Monday through Friday at `time`.
    Weekdays,
    /// Once per week on `weekday` (0 = Monday ..= 6 = Sunday) at `time`.
    Weekly,
}

/// The repeat rule stored as JSON in `schedules.rule`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRule {
    /// Repetition cadence.
    pub kind: ScheduleRuleKind,
    /// Day of week for `Weekly` (0 = Monday ..= 6 = Sunday); ignored otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekday: Option<u8>,
    /// Local wall-clock time as `"HH:MM"` (`00:00`..=`23:59`).
    pub time: String,
}

/// One row of `schedules`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    /// Primary key.
    pub id: i64,
    /// Display name.
    pub name: String,
    /// The chat this schedule was created from, if it still exists.
    pub source_chat_id: Option<ChatId>,
    /// The prompt sent when the schedule fires.
    pub prompt: String,
    /// Model reference snapshotted at creation time.
    pub model_ref: String,
    /// Tool preferences JSON snapshotted at creation time.
    pub tool_prefs: Value,
    /// Optional working folder snapshotted at creation time.
    pub working_folder: Option<String>,
    /// Optional system prompt snapshotted at creation time.
    pub system_prompt: Option<String>,
    /// Parsed repeat rule.
    pub rule: ScheduleRule,
    /// Whether the schedule is paused.
    pub paused: bool,
    /// Local wall-clock time (`YYYY-MM-DDTHH:MM`) of the latest finished run, if any.
    pub last_run_at: Option<String>,
    /// Since when the rule counts (Unix ms): the schedule was created, its rule changed or it
    /// was resumed. No time before it is due or missed.
    pub created_at: i64,
}

/// Input for [`Store::create_schedule`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewSchedule {
    /// Display name (1..=200 chars).
    pub name: String,
    /// Source chat id (optional).
    pub source_chat_id: Option<ChatId>,
    /// Prompt to send (1..=20,000 chars).
    pub prompt: String,
    /// Model reference.
    pub model_ref: String,
    /// Tool preferences JSON object.
    pub tool_prefs: Value,
    /// Optional working folder.
    pub working_folder: Option<String>,
    /// Optional system prompt.
    pub system_prompt: Option<String>,
    /// Repeat rule.
    pub rule: ScheduleRule,
    /// Whether to create paused.
    pub paused: bool,
}

/// Editable fields for [`Store::update_schedule`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchedulePatch {
    /// Updated display name (1..=200 chars).
    pub name: String,
    /// Updated prompt (1..=20,000 chars).
    pub prompt: String,
    /// Updated repeat rule.
    pub rule: ScheduleRule,
}

/// One row of `schedule_runs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRun {
    /// Primary key.
    pub id: i64,
    /// Owning schedule id.
    pub schedule_id: i64,
    /// Scheduled or manual.
    pub kind: ScheduleRunKind,
    /// Local wall-clock slot key (`YYYY-MM-DDTHH:MM`).
    pub due_at: String,
    /// Chat created by the run, if any.
    pub chat_id: Option<ChatId>,
    /// Current or final state.
    pub state: ScheduleRunState,
    /// Optional short reason (e.g. `"missed"`, `"stopped"`, `"interrupted"`, error code).
    pub reason: Option<String>,
    /// True when the run unloaded another local model to load its own.
    pub unloaded_other: bool,
    /// Creation timestamp (Unix ms).
    pub created_at: i64,
}

/// Outcome of [`Store::record_schedule_run`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordRunOutcome {
    /// A new run row was inserted with this id.
    Recorded(i64),
    /// A scheduled run for `(schedule_id, due_at)` already existed.
    AlreadyHandled,
}

/// Validates a `"HH:MM"` 24-hour wall-clock time string.
pub fn parse_hm(time: &str) -> Result<(u8, u8), StoreError> {
    let Some((h_str, m_str)) = time.split_once(':') else {
        return Err(StoreError::InvalidInput(format!(
            "invalid schedule time {time:?}; expected HH:MM"
        )));
    };
    if h_str.len() != 2 || m_str.len() != 2 {
        return Err(StoreError::InvalidInput(format!(
            "invalid schedule time {time:?}; expected HH:MM"
        )));
    }
    let hour: u8 = h_str
        .parse()
        .map_err(|_| StoreError::InvalidInput(format!("invalid schedule hour in {time:?}")))?;
    let minute: u8 = m_str
        .parse()
        .map_err(|_| StoreError::InvalidInput(format!("invalid schedule minute in {time:?}")))?;
    if hour > 23 || minute > 59 {
        return Err(StoreError::InvalidInput(format!(
            "schedule time {time:?} out of range"
        )));
    }
    Ok((hour, minute))
}

/// Validates schedule name, prompt, and rule fields.
pub fn validate_schedule(
    name: &str,
    prompt: &str,
    rule: &ScheduleRule,
) -> Result<ScheduleRule, StoreError> {
    let name_len = name.trim().chars().count();
    if name_len == 0 || name_len > MAX_SCHEDULE_NAME_CHARS {
        return Err(StoreError::InvalidInput(format!(
            "schedule name must be 1..={MAX_SCHEDULE_NAME_CHARS} characters"
        )));
    }
    let prompt_len = prompt.trim().chars().count();
    if prompt_len == 0 || prompt_len > MAX_SCHEDULE_PROMPT_CHARS {
        return Err(StoreError::InvalidInput(format!(
            "schedule prompt must be 1..={MAX_SCHEDULE_PROMPT_CHARS} characters"
        )));
    }
    parse_hm(&rule.time)?;
    let weekday = match rule.kind {
        ScheduleRuleKind::Weekly => {
            let Some(wd) = rule.weekday else {
                return Err(StoreError::InvalidInput(
                    "weekly schedule requires weekday 0..=6".into(),
                ));
            };
            if wd > 6 {
                return Err(StoreError::InvalidInput(format!(
                    "weekly schedule weekday {wd} out of range 0..=6"
                )));
            }
            Some(wd)
        }
        ScheduleRuleKind::Daily | ScheduleRuleKind::Weekdays => None,
    };
    Ok(ScheduleRule {
        kind: rule.kind,
        weekday,
        time: rule.time.clone(),
    })
}

const SCHEDULE_COLS: &str = "id, name, source_chat_id, prompt, model_ref, tool_prefs, \
    working_folder, system_prompt, rule, paused, last_run_at, created_at";

const RUN_COLS: &str =
    "id, schedule_id, kind, due_at, chat_id, state, reason, unloaded_other, created_at";

fn schedule_from_row(r: &Row<'_>) -> rusqlite::Result<Schedule> {
    let rule_raw: String = r.get(8)?;
    let rule: ScheduleRule = serde_json::from_str(&rule_raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let paused: i64 = r.get(9)?;
    Ok(Schedule {
        id: r.get(0)?,
        name: r.get(1)?,
        source_chat_id: r.get(2)?,
        prompt: r.get(3)?,
        model_ref: r.get(4)?,
        tool_prefs: r.get::<_, JsonColumn>(5)?.0,
        working_folder: r.get(6)?,
        system_prompt: r.get(7)?,
        rule,
        paused: paused != 0,
        last_run_at: r.get(10)?,
        created_at: r.get(11)?,
    })
}

fn run_from_row(r: &Row<'_>) -> rusqlite::Result<ScheduleRun> {
    let unloaded: i64 = r.get(7)?;
    Ok(ScheduleRun {
        id: r.get(0)?,
        schedule_id: r.get(1)?,
        kind: r.get(2)?,
        due_at: r.get(3)?,
        chat_id: r.get(4)?,
        state: r.get(5)?,
        reason: r.get(6)?,
        unloaded_other: unloaded != 0,
        created_at: r.get(8)?,
    })
}

fn get_schedule(conn: &Connection, id: i64) -> Result<Option<Schedule>, StoreError> {
    let sql = format!("SELECT {SCHEDULE_COLS} FROM schedules WHERE id = ?1");
    Ok(conn.query_row(&sql, [id], schedule_from_row).optional()?)
}

fn list_schedules(conn: &Connection) -> Result<Vec<Schedule>, StoreError> {
    let sql = format!("SELECT {SCHEDULE_COLS} FROM schedules ORDER BY paused ASC, id DESC");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], schedule_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn create_schedule(conn: &Connection, new: NewSchedule) -> Result<Schedule, StoreError> {
    let rule = validate_schedule(&new.name, &new.prompt, &new.rule)?;
    if new.model_ref.trim().is_empty() {
        return Err(StoreError::InvalidInput(
            "model_ref must not be empty".into(),
        ));
    }
    if !new.tool_prefs.is_object() {
        return Err(StoreError::InvalidInput(
            "tool_prefs must be a JSON object".into(),
        ));
    }
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM schedules", [], |r| r.get(0))?;
    if count >= MAX_SCHEDULES as i64 {
        return Err(StoreError::InvalidInput(format!(
            "at most {MAX_SCHEDULES} schedules are allowed"
        )));
    }
    let now = now_ms();
    let rule_json = serde_json::to_string(&rule)?;
    let prefs_json = json_text(&new.tool_prefs)?;
    conn.execute(
        "INSERT INTO schedules (name, source_chat_id, prompt, model_ref, tool_prefs, \
         working_folder, system_prompt, rule, paused, last_run_at, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10)",
        params![
            new.name.trim(),
            new.source_chat_id,
            new.prompt.trim(),
            new.model_ref,
            prefs_json,
            new.working_folder,
            new.system_prompt,
            rule_json,
            i64::from(new.paused),
            now,
        ],
    )?;
    let id = conn.last_insert_rowid();
    get_schedule(conn, id)?.ok_or_else(|| StoreError::not_found("schedule", id))
}

fn update_schedule(
    conn: &Connection,
    id: i64,
    patch: SchedulePatch,
) -> Result<Schedule, StoreError> {
    let rule = validate_schedule(&patch.name, &patch.prompt, &patch.rule)?;
    let rule_json = serde_json::to_string(&rule)?;
    let n = conn.execute(
        // A new rule counts from now: its earlier times never existed, so none was missed.
        "UPDATE schedules SET name = ?1, prompt = ?2, rule = ?3, \
         created_at = CASE WHEN rule = ?3 THEN created_at ELSE ?4 END WHERE id = ?5",
        params![
            patch.name.trim(),
            patch.prompt.trim(),
            rule_json,
            now_ms(),
            id
        ],
    )?;
    if n == 0 {
        return Err(StoreError::not_found("schedule", id));
    }
    get_schedule(conn, id)?.ok_or_else(|| StoreError::not_found("schedule", id))
}

fn set_paused(conn: &Connection, id: i64, paused: bool) -> Result<Schedule, StoreError> {
    let n = conn.execute(
        // Resuming counts from now: the times that passed while it was paused were not missed.
        "UPDATE schedules SET paused = ?1, \
         created_at = CASE WHEN paused = 1 AND ?1 = 0 THEN ?2 ELSE created_at END WHERE id = ?3",
        params![i64::from(paused), now_ms(), id],
    )?;
    if n == 0 {
        return Err(StoreError::not_found("schedule", id));
    }
    get_schedule(conn, id)?.ok_or_else(|| StoreError::not_found("schedule", id))
}

fn delete_schedule(conn: &Connection, id: i64) -> Result<bool, StoreError> {
    let n = conn.execute("DELETE FROM schedules WHERE id = ?1", [id])?;
    Ok(n > 0)
}

fn prune_runs(conn: &Connection, schedule_id: i64) -> Result<(), StoreError> {
    conn.execute(
        "DELETE FROM schedule_runs WHERE schedule_id = ?1 AND id NOT IN ( \
            SELECT id FROM schedule_runs WHERE schedule_id = ?1 ORDER BY id DESC LIMIT ?2 \
         )",
        params![schedule_id, MAX_RUNS_PER_SCHEDULE as i64],
    )?;
    Ok(())
}

fn record_run(
    conn: &Connection,
    schedule_id: i64,
    kind: ScheduleRunKind,
    due_at: String,
    state: ScheduleRunState,
    reason: Option<String>,
) -> Result<RecordRunOutcome, StoreError> {
    let now = now_ms();
    match conn.execute(
        "INSERT INTO schedule_runs (schedule_id, kind, due_at, chat_id, state, reason, \
         unloaded_other, created_at) VALUES (?1, ?2, ?3, NULL, ?4, ?5, 0, ?6)",
        params![schedule_id, kind, due_at, state, reason, now],
    ) {
        Ok(_) => {
            let id = conn.last_insert_rowid();
            prune_runs(conn, schedule_id)?;
            Ok(RecordRunOutcome::Recorded(id))
        }
        Err(err) if StoreError::is_unique_violation(&err) => Ok(RecordRunOutcome::AlreadyHandled),
        Err(err) => Err(err.into()),
    }
}

fn set_run_chat(conn: &Connection, run_id: i64, chat_id: ChatId) -> Result<(), StoreError> {
    let n = conn.execute(
        "UPDATE schedule_runs SET chat_id = ?1 WHERE id = ?2",
        params![chat_id, run_id],
    )?;
    if n == 0 {
        return Err(StoreError::not_found("schedule run", run_id));
    }
    Ok(())
}

fn finish_run(
    conn: &mut Connection,
    run_id: i64,
    state: ScheduleRunState,
    reason: Option<String>,
    unloaded_other: bool,
) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    let meta: Option<(i64, String)> = tx
        .query_row(
            "SELECT schedule_id, due_at FROM schedule_runs WHERE id = ?1",
            [run_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((schedule_id, due_at)) = meta else {
        return Err(StoreError::not_found("schedule run", run_id));
    };
    tx.execute(
        "UPDATE schedule_runs SET state = ?1, reason = ?2, unloaded_other = ?3 WHERE id = ?4",
        params![state, reason, i64::from(unloaded_other), run_id],
    )?;
    if state == ScheduleRunState::Done {
        tx.execute(
            "UPDATE schedules SET last_run_at = ?1 WHERE id = ?2",
            params![due_at, schedule_id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

fn list_runs(
    conn: &Connection,
    schedule_id: i64,
    limit: u32,
) -> Result<Vec<ScheduleRun>, StoreError> {
    let sql = format!(
        "SELECT {RUN_COLS} FROM schedule_runs WHERE schedule_id = ?1 ORDER BY id DESC LIMIT ?2"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![schedule_id, i64::from(limit.max(1))], run_from_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn latest_run(conn: &Connection, schedule_id: i64) -> Result<Option<ScheduleRun>, StoreError> {
    let sql = format!(
        "SELECT {RUN_COLS} FROM schedule_runs WHERE schedule_id = ?1 ORDER BY id DESC LIMIT 1"
    );
    Ok(conn
        .query_row(&sql, [schedule_id], run_from_row)
        .optional()?)
}

fn newest_missed_since_done(
    conn: &Connection,
    schedule_id: i64,
) -> Result<Option<ScheduleRun>, StoreError> {
    let last_done_id: i64 = conn.query_row(
        "SELECT COALESCE(MAX(id), 0) FROM schedule_runs \
             WHERE schedule_id = ?1 AND state = 'done'",
        [schedule_id],
        |r| r.get(0),
    )?;
    let sql = format!(
        "SELECT {RUN_COLS} FROM schedule_runs \
         WHERE schedule_id = ?1 AND state = 'missed' AND id > ?2 \
         ORDER BY id DESC LIMIT 1"
    );
    Ok(conn
        .query_row(&sql, params![schedule_id, last_done_id], run_from_row)
        .optional()?)
}

fn mark_interrupted_runs(conn: &Connection) -> Result<u64, StoreError> {
    let n = conn.execute(
        "UPDATE schedule_runs SET state = 'done', reason = 'interrupted' WHERE state = 'started'",
        [],
    )?;
    Ok(n as u64)
}

fn has_scheduled_run_for(
    conn: &Connection,
    schedule_id: i64,
    due_at: &str,
) -> Result<bool, StoreError> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM schedule_runs \
         WHERE schedule_id = ?1 AND kind = 'scheduled' AND due_at = ?2)",
        params![schedule_id, due_at],
        |r| r.get(0),
    )?;
    Ok(exists)
}

impl Store {
    /// Lists all schedules, active first then newest first.
    pub async fn list_schedules(&self) -> Result<Vec<Schedule>, StoreError> {
        self.call(|c| list_schedules(c)).await
    }

    /// Reads one schedule by id.
    pub async fn get_schedule(&self, id: i64) -> Result<Option<Schedule>, StoreError> {
        self.call(move |c| get_schedule(c, id)).await
    }

    /// Creates a new schedule.
    pub async fn create_schedule(&self, new: NewSchedule) -> Result<Schedule, StoreError> {
        self.call(move |c| create_schedule(c, new)).await
    }

    /// Updates editable fields on an existing schedule.
    pub async fn update_schedule(
        &self,
        id: i64,
        patch: SchedulePatch,
    ) -> Result<Schedule, StoreError> {
        self.call(move |c| update_schedule(c, id, patch)).await
    }

    /// Pauses or resumes a schedule.
    pub async fn set_schedule_paused(&self, id: i64, paused: bool) -> Result<Schedule, StoreError> {
        self.call(move |c| set_paused(c, id, paused)).await
    }

    /// Deletes a schedule and its run history (chats created by runs are kept).
    pub async fn delete_schedule(&self, id: i64) -> Result<bool, StoreError> {
        self.call(move |c| delete_schedule(c, id)).await
    }

    /// Records a run attempt. For `Scheduled` runs, a duplicate `(schedule_id, due_at)`
    /// returns [`RecordRunOutcome::AlreadyHandled`] instead of an error.
    pub async fn record_schedule_run(
        &self,
        schedule_id: i64,
        kind: ScheduleRunKind,
        due_at: String,
        state: ScheduleRunState,
        reason: Option<String>,
    ) -> Result<RecordRunOutcome, StoreError> {
        self.call(move |c| record_run(c, schedule_id, kind, due_at, state, reason))
            .await
    }

    /// Links a recorded run to the chat it created.
    pub async fn set_schedule_run_chat(
        &self,
        run_id: i64,
        chat_id: ChatId,
    ) -> Result<(), StoreError> {
        self.call(move |c| set_run_chat(c, run_id, chat_id)).await
    }

    /// Marks a run as finished (`done` or `skipped`), updating `schedules.last_run_at`
    /// when `state == ScheduleRunState::Done`.
    pub async fn finish_schedule_run(
        &self,
        run_id: i64,
        state: ScheduleRunState,
        reason: Option<String>,
        unloaded_other: bool,
    ) -> Result<(), StoreError> {
        self.call(move |c| finish_run(c, run_id, state, reason, unloaded_other))
            .await
    }

    /// Lists the newest runs for a schedule, newest first.
    pub async fn list_schedule_runs(
        &self,
        schedule_id: i64,
        limit: u32,
    ) -> Result<Vec<ScheduleRun>, StoreError> {
        self.call(move |c| list_runs(c, schedule_id, limit)).await
    }

    /// Returns the most recent run for a schedule, if any.
    pub async fn latest_schedule_run(
        &self,
        schedule_id: i64,
    ) -> Result<Option<ScheduleRun>, StoreError> {
        self.call(move |c| latest_run(c, schedule_id)).await
    }

    /// Returns the newest `missed` run that occurred after the latest `done` run.
    pub async fn newest_missed_schedule_run(
        &self,
        schedule_id: i64,
    ) -> Result<Option<ScheduleRun>, StoreError> {
        self.call(move |c| newest_missed_since_done(c, schedule_id))
            .await
    }

    /// Marks any leftover `started` runs from a previous app session as `done` (`interrupted`).
    pub async fn mark_interrupted_schedule_runs(&self) -> Result<u64, StoreError> {
        self.call(|c| mark_interrupted_runs(c)).await
    }

    /// True if a scheduled run already exists for `(schedule_id, due_at)`.
    pub async fn has_scheduled_run_for(
        &self,
        schedule_id: i64,
        due_at: String,
    ) -> Result<bool, StoreError> {
        self.call(move |c| has_scheduled_run_for(c, schedule_id, &due_at))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(source_chat_id: Option<ChatId>) -> NewSchedule {
        NewSchedule {
            name: "Morning check".into(),
            source_chat_id,
            prompt: "Summarise today's changes".into(),
            model_ref: "local:/models/qwen.gguf".into(),
            tool_prefs: json!({ "disabled": [] }),
            working_folder: Some("/work".into()),
            system_prompt: Some("Be concise.".into()),
            rule: ScheduleRule {
                kind: ScheduleRuleKind::Weekdays,
                weekday: None,
                time: "08:30".into(),
            },
            paused: false,
        }
    }

    #[tokio::test]
    async fn schedule_crud_unique_due_slot_and_missed_tracking() {
        let store = Store::open_in_memory().expect("open");
        let chat = store
            .create_chat(crate::chats::NewChat {
                title: "Source".into(),
                ..Default::default()
            })
            .await
            .expect("chat");

        let sched = store
            .create_schedule(sample(Some(chat)))
            .await
            .expect("create");
        assert!(!sched.paused);
        assert_eq!(sched.rule.time, "08:30");

        let updated = store
            .update_schedule(
                sched.id,
                SchedulePatch {
                    name: "Weekly review".into(),
                    prompt: "Review open tasks".into(),
                    rule: ScheduleRule {
                        kind: ScheduleRuleKind::Weekly,
                        weekday: Some(0),
                        time: "09:00".into(),
                    },
                },
            )
            .await
            .expect("update");
        assert_eq!(updated.name, "Weekly review");
        assert_eq!(updated.rule.weekday, Some(0));

        // First scheduled record for due_at succeeds; second returns AlreadyHandled.
        let r1 = store
            .record_schedule_run(
                sched.id,
                ScheduleRunKind::Scheduled,
                "2026-12-10T09:00".into(),
                ScheduleRunState::Started,
                None,
            )
            .await
            .expect("record 1");
        let run_id = match r1 {
            RecordRunOutcome::Recorded(id) => id,
            RecordRunOutcome::AlreadyHandled => panic!("expected new run"),
        };
        assert_eq!(
            store
                .record_schedule_run(
                    sched.id,
                    ScheduleRunKind::Scheduled,
                    "2026-12-10T09:00".into(),
                    ScheduleRunState::Missed,
                    Some("closed".into()),
                )
                .await
                .expect("record dup"),
            RecordRunOutcome::AlreadyHandled
        );

        // Startup interruption turns leftover 'started' into 'done' with reason 'interrupted'.
        assert_eq!(
            store
                .mark_interrupted_schedule_runs()
                .await
                .expect("interrupted"),
            1
        );
        let latest = store
            .latest_schedule_run(sched.id)
            .await
            .expect("latest")
            .expect("row");
        assert_eq!(latest.id, run_id);
        assert_eq!(latest.state, ScheduleRunState::Done);
        assert_eq!(latest.reason.as_deref(), Some("interrupted"));

        // A subsequent missed run is surfaced by newest_missed_schedule_run until a done run clears it.
        let m1 = store
            .record_schedule_run(
                sched.id,
                ScheduleRunKind::Scheduled,
                "2026-12-11T09:00".into(),
                ScheduleRunState::Missed,
                Some("closed".into()),
            )
            .await
            .expect("missed");
        assert!(matches!(m1, RecordRunOutcome::Recorded(_)));
        let missed = store
            .newest_missed_schedule_run(sched.id)
            .await
            .expect("missed lookup")
            .expect("missed row");
        assert_eq!(missed.due_at, "2026-12-11T09:00");

        // A manual run at the same due_at is allowed and marks last_run_at when finished.
        let manual_id = match store
            .record_schedule_run(
                sched.id,
                ScheduleRunKind::Manual,
                "2026-12-11T09:00".into(),
                ScheduleRunState::Started,
                None,
            )
            .await
            .expect("manual")
        {
            RecordRunOutcome::Recorded(id) => id,
            RecordRunOutcome::AlreadyHandled => panic!("manual runs are never deduplicated"),
        };
        store
            .finish_schedule_run(manual_id, ScheduleRunState::Done, None, true)
            .await
            .expect("finish");
        assert!(
            store
                .newest_missed_schedule_run(sched.id)
                .await
                .expect("missed after done")
                .is_none()
        );
        let refreshed = store
            .get_schedule(sched.id)
            .await
            .expect("get")
            .expect("row");
        assert_eq!(refreshed.last_run_at.as_deref(), Some("2026-12-11T09:00"));

        // Deleting the source chat keeps the schedule with source_chat_id = NULL.
        store.delete_chat(chat).await.expect("delete chat");
        let after_del = store
            .get_schedule(sched.id)
            .await
            .expect("get")
            .expect("still present");
        assert_eq!(after_del.source_chat_id, None);
    }

    /// The rule counts from its last change and from the last resume, so times before that
    /// are neither run nor reported as missed.
    #[tokio::test]
    async fn a_new_rule_or_a_resume_starts_counting_from_now() {
        let store = Store::open_in_memory().expect("open");
        let sched = store.create_schedule(sample(None)).await.expect("create");
        let id = sched.id;
        let age = async || {
            store
                .call(move |c| {
                    c.execute("UPDATE schedules SET created_at = 5 WHERE id = ?1", [id])?;
                    Ok(())
                })
                .await
                .expect("age");
        };
        let patch = |name: &str, time: &str| SchedulePatch {
            name: name.into(),
            prompt: sched.prompt.clone(),
            rule: ScheduleRule {
                time: time.into(),
                ..sched.rule.clone()
            },
        };

        age().await;
        let same_rule = store
            .update_schedule(id, patch("Renamed", "08:30"))
            .await
            .expect("rename");
        assert_eq!(same_rule.created_at, 5, "the rule is the same");
        let new_rule = store
            .update_schedule(id, patch("Renamed", "08:00"))
            .await
            .expect("new time");
        assert!(new_rule.created_at >= sched.created_at);

        age().await;
        let not_paused = store.set_schedule_paused(id, false).await.expect("no-op");
        assert_eq!(not_paused.created_at, 5, "it was not paused");
        let paused = store.set_schedule_paused(id, true).await.expect("pause");
        assert_eq!(paused.created_at, 5);
        let resumed = store.set_schedule_paused(id, false).await.expect("resume");
        assert!(resumed.created_at >= sched.created_at);
    }
}
