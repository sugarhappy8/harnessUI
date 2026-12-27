//! Scheduled tasks (0.7.0 C14): repeating prompts that run on local wall-clock time while
//! harnessUI is open.
//!
//! Security invariants:
//! - Runs are started exclusively by Rust; `TurnOptions.scheduled` never crosses IPC.
//! - Each run creates a fresh chat marked `startedBy: "schedule"` and placed in Ask first.
//! - Missed slots (>10 minutes late) are recorded as `missed` and never catch up on their own.
//! - Duplicate wall-clock slots are prevented by the `schedule_runs_once` unique index.

use std::path::Path;
use std::time::Duration;

use jiff::Zoned;
use jiff::civil::{Date, DateTime, Time, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::json;
use store::{
    ChatId, NewSchedule, RecordRunOutcome, Schedule, SchedulePatch, ScheduleRule, ScheduleRuleKind,
    ScheduleRun, ScheduleRunKind, ScheduleRunState,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Event sent to the main window whenever schedules or their runs change.
pub const SCHEDULES_CHANGED: &str = "schedules-changed";

/// Background poll cadence.
const TICK_EVERY: Duration = Duration::from_secs(30);

/// A due slot older than this is marked missed rather than started automatically.
pub const MISSED_AFTER_SECS: i64 = 10 * 60;

/// DTO returned by `schedules_list`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSummaryDto {
    pub id: i64,
    pub name: String,
    pub source_chat_id: Option<i64>,
    pub prompt: String,
    pub model_ref: String,
    pub working_folder: Option<String>,
    pub rule: ScheduleRule,
    pub paused: bool,
    pub last_run_at: Option<String>,
    pub created_at: i64,
    pub last_run: Option<ScheduleRunDto>,
    pub missed_run: Option<ScheduleRunDto>,
}

/// DTO for a single run row.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRunDto {
    pub id: i64,
    pub schedule_id: i64,
    pub kind: String,
    pub due_at: String,
    pub chat_id: Option<i64>,
    pub state: String,
    pub reason: Option<String>,
    pub unloaded_other: bool,
    pub created_at: i64,
}

impl From<ScheduleRun> for ScheduleRunDto {
    fn from(r: ScheduleRun) -> Self {
        Self {
            id: r.id,
            schedule_id: r.schedule_id,
            kind: r.kind.as_str().to_string(),
            due_at: r.due_at,
            chat_id: r.chat_id.map(|c| c.0),
            state: r.state.as_str().to_string(),
            reason: r.reason,
            unloaded_other: r.unloaded_other,
            created_at: r.created_at,
        }
    }
}

/// Input accepted by `schedule_save`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleSaveInput {
    /// When `Some`, updates an existing schedule's name, prompt, and rule.
    pub id: Option<i64>,
    /// Required when creating (`id == None`): Rust snapshots model, tools, folder, and prompt from it.
    pub source_chat_id: Option<i64>,
    pub name: String,
    pub prompt: String,
    pub rule: ScheduleRule,
}

/// Return shape of `schedule_run_now`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduleRunNowDto {
    pub chat_id: i64,
}

/// A resolved local wall-clock due slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueSlot {
    /// Key stored in `schedule_runs.due_at`: `"YYYY-MM-DDTHH:MM"`.
    pub key: String,
    /// Exact Unix timestamp (ms) of that slot in the caller's timezone.
    pub timestamp_ms: i64,
}

fn rule_matches_date(rule: &ScheduleRule, date: Date) -> bool {
    match rule.kind {
        ScheduleRuleKind::Daily => true,
        ScheduleRuleKind::Weekdays => {
            !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
        }
        ScheduleRuleKind::Weekly => {
            let wd = match date.weekday() {
                Weekday::Monday => 0,
                Weekday::Tuesday => 1,
                Weekday::Wednesday => 2,
                Weekday::Thursday => 3,
                Weekday::Friday => 4,
                Weekday::Saturday => 5,
                Weekday::Sunday => 6,
            };
            rule.weekday == Some(wd)
        }
    }
}

/// Formats a local civil date + hour/minute as `"YYYY-MM-DDTHH:MM"`.
pub fn format_due_key(date: Date, hour: u8, minute: u8) -> String {
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}",
        date.year(),
        date.month(),
        date.day(),
        hour,
        minute
    )
}

/// Finds the most recent due slot for `rule` at or before `now` and strictly after `created_at_ms`.
///
/// Uses `jiff` compatible spring-forward semantics so a nonexistent wall-clock time on a DST
/// transition day moves forward by the gap rather than skipping or crashing.
pub fn latest_due_before(rule: &ScheduleRule, created_at_ms: i64, now: &Zoned) -> Option<DueSlot> {
    let (hour, minute) = store::parse_hm(&rule.time).ok()?;
    let target_time = Time::new(hour as i8, minute as i8, 0, 0).ok()?;
    let now_ms = now.timestamp().as_millisecond();
    let tz = now.time_zone().clone();
    let mut date = now.date();
    // Look back up to 8 calendar days to cover weekly schedules and timezone shifts.
    for _ in 0..=8 {
        if rule_matches_date(rule, date) {
            let civil = DateTime::from_parts(date, target_time);
            if let Ok(zoned) = tz.to_zoned(civil) {
                let ts_ms = zoned.timestamp().as_millisecond();
                if ts_ms <= now_ms && ts_ms > created_at_ms {
                    return Some(DueSlot {
                        key: format_due_key(date, hour, minute),
                        timestamp_ms: ts_ms,
                    });
                }
            }
        }
        date = date.yesterday().ok()?;
    }
    None
}

fn emit_changed(app: &AppHandle) {
    let _ = app.emit_to(crate::MAIN_WINDOW, SCHEDULES_CHANGED, ());
}

/// Starts the background 30-second schedule loop after cleaning up any interrupted runs.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        if let Ok(n) = state.store.mark_interrupted_schedule_runs().await
            && n > 0
        {
            emit_changed(&app);
        }
        let mut interval = tokio::time::interval(TICK_EVERY);
        loop {
            interval.tick().await;
            tick_once(&app).await;
        }
    });
}

async fn tick_once(app: &AppHandle) {
    let state = app.state::<AppState>();
    let Ok(schedules) = state.store.list_schedules().await else {
        return;
    };
    let now = Zoned::now();
    let now_ms = now.timestamp().as_millisecond();
    for sched in schedules {
        if sched.paused {
            continue;
        }
        let Some(slot) = latest_due_before(&sched.rule, sched.created_at, &now) else {
            continue;
        };
        if state
            .store
            .has_scheduled_run_for(sched.id, slot.key.clone())
            .await
            .unwrap_or(true)
        {
            continue;
        }
        let age_secs = (now_ms - slot.timestamp_ms) / 1000;
        if age_secs > MISSED_AFTER_SECS {
            let reason = if state.generation.running_chat().is_some() {
                "busy"
            } else {
                "closed"
            };
            if let Ok(RecordRunOutcome::Recorded(_)) = state
                .store
                .record_schedule_run(
                    sched.id,
                    ScheduleRunKind::Scheduled,
                    slot.key,
                    ScheduleRunState::Missed,
                    Some(reason.to_string()),
                )
                .await
            {
                emit_changed(app);
            }
            continue;
        }
        // Within the 10-minute window: if a reply is already running, wait for the next tick.
        if state.generation.running_chat().is_some() {
            continue;
        }
        let app_clone = app.clone();
        let sched_clone = sched.clone();
        let due_key = slot.key;
        tauri::async_runtime::spawn(async move {
            let _ = execute_run(
                &app_clone,
                &sched_clone,
                ScheduleRunKind::Scheduled,
                due_key,
            )
            .await;
        });
        // Start at most one scheduled run per tick (one turn at a time).
        break;
    }
}

/// Runs one scheduled or manual task in Rust, creating its chat and executing with `scheduled: true`.
async fn execute_run(
    app: &AppHandle,
    sched: &Schedule,
    kind: ScheduleRunKind,
    due_at: String,
) -> AppResult<ChatId> {
    let state = app.state::<AppState>();
    if state.generation.running_chat().is_some() {
        return Err(AppError::new(
            "busy",
            "A reply is already being generated.",
            "Wait for it to finish or press Stop.",
            String::new(),
        ));
    }

    let run_id = match state
        .store
        .record_schedule_run(sched.id, kind, due_at, ScheduleRunState::Started, None)
        .await?
    {
        RecordRunOutcome::Recorded(id) => id,
        RecordRunOutcome::AlreadyHandled => {
            return Err(AppError::bad_request("This scheduled slot already ran."));
        }
    };
    emit_changed(app);

    // Ensure model is available and loaded (tracking whether another local model was unloaded).
    let mut unloaded_other = false;
    if let Some(path) = sched.model_ref.strip_prefix("local:") {
        if !Path::new(path).is_file() {
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some("model_missing".into()),
                    false,
                )
                .await;
            emit_changed(app);
            return Err(AppError::bad_request(
                "The model file for this scheduled task is missing.",
            ));
        }
        let current_loaded = state.runtime.status().model_path;
        if current_loaded.as_deref() != Some(path) {
            if current_loaded.is_some() {
                unloaded_other = true;
            }
            if let Err(err) =
                crate::models_cmd::load_local_model_inner(&state, path.to_string(), None, None)
                    .await
            {
                let _ = state
                    .store
                    .finish_schedule_run(
                        run_id,
                        ScheduleRunState::Skipped,
                        Some(err.code.clone()),
                        unloaded_other,
                    )
                    .await;
                emit_changed(app);
                return Err(err);
            }
        }
    }

    let target = match crate::chat::target_for(&state, Some(&sched.model_ref), false).await {
        Ok(t) => t,
        Err(err) => {
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some(err.code.clone()),
                    unloaded_other,
                )
                .await;
            emit_changed(app);
            return Err(err);
        }
    };

    // Create the new chat with snapshotted settings and `startedBy: "schedule"`.
    let chat_id = match state
        .store
        .create_chat(store::NewChat {
            title: sched.name.clone(),
            model_ref: Some(sched.model_ref.clone()),
            system_prompt: sched.system_prompt.clone(),
        })
        .await
    {
        Ok(id) => id,
        Err(err) => {
            let app_err = AppError::from(err);
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some(app_err.code.clone()),
                    unloaded_other,
                )
                .await;
            emit_changed(app);
            return Err(app_err);
        }
    };

    let mut prefs: crate::turns::ChatTools =
        serde_json::from_value(sched.tool_prefs.clone()).unwrap_or_default();
    prefs.started_by = Some("schedule".into());
    let prefs_val =
        serde_json::to_value(&prefs).unwrap_or_else(|_| json!({ "startedBy": "schedule" }));
    let _ = state
        .store
        .update_chat(
            chat_id,
            store::ChatPatch {
                tool_prefs: Some(prefs_val),
                working_folder: sched.working_folder.clone().map(Some),
                ..Default::default()
            },
        )
        .await;

    // Copy per-chat approved folders BEFORE setting project membership so `set_chat_project`
    // sees the working folder as approved and does not clear it to NULL.
    if let Some(src_id) = sched.source_chat_id {
        if let Ok(folders) = state.store.approved_folders_for_chat(src_id).await {
            for f in folders {
                if f.chat_id == Some(src_id) {
                    let _ = state.store.add_approved_folder(f.path, Some(chat_id)).await;
                }
            }
        }
        if let Ok(Some(src_chat)) = state.store.get_chat(src_id).await
            && let Some(pid) = src_chat.project_id
        {
            let _ = state.store.set_chat_project(chat_id, Some(pid)).await;
        }
    }

    // Put the chat in Ask first regardless of the global default.
    crate::approvals::ask_first(chat_id.0);

    // Take the reply slot; if another turn raced in, delete the freshly created chat.
    let slot = match crate::chat::TurnSlot::take(&state.generation, chat_id, Some(app)) {
        Ok(s) => s,
        Err(err) => {
            let _ = state.store.delete_chat(chat_id).await;
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some("busy".into()),
                    unloaded_other,
                )
                .await;
            emit_changed(app);
            return Err(err);
        }
    };

    let user_msg_id = match state
        .store
        .insert_message(store::NewMessage {
            chat_id,
            parent_id: None,
            role: store::Role::User,
            content: json!([{ "type": "text", "text": sched.prompt }]),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: sched.prompt.clone(),
        })
        .await
    {
        Ok(id) => id,
        Err(err) => {
            let app_err = AppError::from(err);
            drop(slot);
            let _ = state.store.delete_chat(chat_id).await;
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some(app_err.code.clone()),
                    unloaded_other,
                )
                .await;
            emit_changed(app);
            return Err(app_err);
        }
    };
    let _ = state.store.set_schedule_run_chat(run_id, chat_id).await;
    emit_changed(app);

    let chat = match state.store.get_chat(chat_id).await {
        Ok(Some(c)) => c,
        Ok(None) => {
            let app_err = AppError::not_found("chat");
            drop(slot);
            let _ = state.store.delete_chat(chat_id).await;
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some(app_err.code.clone()),
                    unloaded_other,
                )
                .await;
            emit_changed(app);
            return Err(app_err);
        }
        Err(err) => {
            let app_err = AppError::from(err);
            drop(slot);
            let _ = state.store.delete_chat(chat_id).await;
            let _ = state
                .store
                .finish_schedule_run(
                    run_id,
                    ScheduleRunState::Skipped,
                    Some(app_err.code.clone()),
                    unloaded_other,
                )
                .await;
            emit_changed(app);
            return Err(app_err);
        }
    };
    let drop_channel: Channel<crate::turns::TurnStreamEvent> = Channel::new(|_| Ok(()));
    let cancel = slot.cancel.clone();
    let res = crate::chat::generate_with_options(
        app,
        &state,
        &chat,
        user_msg_id,
        Some(user_msg_id),
        target,
        crate::turns::TurnOptions {
            tools_off: false,
            keep_leaf: false,
            scheduled: true,
        },
        drop_channel,
        slot,
    )
    .await;

    let reason = match &res {
        Ok(()) if cancel.is_cancelled() => Some("stopped".into()),
        Ok(()) => None,
        Err(e) => Some(e.code.clone()),
    };
    let _ = state
        .store
        .finish_schedule_run(run_id, ScheduleRunState::Done, reason, unloaded_other)
        .await;
    emit_changed(app);
    crate::attention::notify(app, crate::attention::Notice::Scheduled);
    Ok(chat_id)
}

#[tauri::command]
pub async fn schedules_list(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<ScheduleSummaryDto>> {
    crate::commands::only_main_window(window.label())?;
    let schedules = state.store.list_schedules().await?;
    let mut out = Vec::with_capacity(schedules.len());
    for s in schedules {
        let last_run = state
            .store
            .latest_schedule_run(s.id)
            .await?
            .map(ScheduleRunDto::from);
        let missed_run = state
            .store
            .newest_missed_schedule_run(s.id)
            .await?
            .map(ScheduleRunDto::from);
        out.push(ScheduleSummaryDto {
            id: s.id,
            name: s.name,
            source_chat_id: s.source_chat_id.map(|c| c.0),
            prompt: s.prompt,
            model_ref: s.model_ref,
            working_folder: s.working_folder,
            rule: s.rule,
            paused: s.paused,
            last_run_at: s.last_run_at,
            created_at: s.created_at,
            last_run,
            missed_run,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn schedule_save(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    input: ScheduleSaveInput,
) -> AppResult<ScheduleSummaryDto> {
    crate::commands::only_main_window(window.label())?;
    let saved = if let Some(id) = input.id {
        state
            .store
            .update_schedule(
                id,
                SchedulePatch {
                    name: input.name,
                    prompt: input.prompt,
                    rule: input.rule,
                },
            )
            .await?
    } else {
        let Some(src_id) = input.source_chat_id else {
            return Err(AppError::bad_request(
                "Open a chat first before scheduling it.",
            ));
        };
        let chat = state
            .store
            .get_chat(ChatId(src_id))
            .await?
            .ok_or_else(|| AppError::not_found("chat"))?;
        let model_ref = chat.model_ref.ok_or_else(|| {
            AppError::bad_request("Choose a model for this chat before scheduling it.")
        })?;
        state
            .store
            .create_schedule(NewSchedule {
                name: input.name,
                source_chat_id: Some(chat.id),
                prompt: input.prompt,
                model_ref,
                tool_prefs: chat.tool_prefs,
                working_folder: chat.working_folder,
                system_prompt: chat.system_prompt,
                rule: input.rule,
                paused: false,
            })
            .await?
    };
    emit_changed(&app);
    let last_run = state
        .store
        .latest_schedule_run(saved.id)
        .await?
        .map(ScheduleRunDto::from);
    let missed_run = state
        .store
        .newest_missed_schedule_run(saved.id)
        .await?
        .map(ScheduleRunDto::from);
    Ok(ScheduleSummaryDto {
        id: saved.id,
        name: saved.name,
        source_chat_id: saved.source_chat_id.map(|c| c.0),
        prompt: saved.prompt,
        model_ref: saved.model_ref,
        working_folder: saved.working_folder,
        rule: saved.rule,
        paused: saved.paused,
        last_run_at: saved.last_run_at,
        created_at: saved.created_at,
        last_run,
        missed_run,
    })
}

#[tauri::command]
pub async fn schedule_delete(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> AppResult<bool> {
    crate::commands::only_main_window(window.label())?;
    let deleted = state.store.delete_schedule(id).await?;
    emit_changed(&app);
    Ok(deleted)
}

#[tauri::command]
pub async fn schedule_set_paused(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
    paused: bool,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    state.store.set_schedule_paused(id, paused).await?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub async fn schedule_runs(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: i64,
    limit: Option<u32>,
) -> AppResult<Vec<ScheduleRunDto>> {
    crate::commands::only_main_window(window.label())?;
    let lim = limit
        .unwrap_or(20)
        .clamp(1, store::MAX_RUNS_PER_SCHEDULE as u32);
    let runs = state.store.list_schedule_runs(id, lim).await?;
    Ok(runs.into_iter().map(ScheduleRunDto::from).collect())
}

#[tauri::command]
pub async fn schedule_run_now(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: i64,
) -> AppResult<ScheduleRunNowDto> {
    crate::commands::only_main_window(window.label())?;
    let sched = state
        .store
        .get_schedule(id)
        .await?
        .ok_or_else(|| AppError::not_found("schedule"))?;
    let now = Zoned::now();
    let due_key = format_due_key(now.date(), now.hour() as u8, now.minute() as u8);
    let chat_id = execute_run(&app, &sched, ScheduleRunKind::Manual, due_key).await?;
    Ok(ScheduleRunNowDto { chat_id: chat_id.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::tz::TimeZone;

    fn zoned(tz_name: &str, y: i16, mo: i8, d: i8, h: i8, mi: i8) -> Zoned {
        let tz = TimeZone::get(tz_name).expect("tz");
        tz.to_zoned(DateTime::new(y, mo, d, h, mi, 0, 0).expect("dt"))
            .expect("zoned")
    }

    #[test]
    fn daily_rule_finds_latest_due_after_creation() {
        let rule = ScheduleRule {
            kind: ScheduleRuleKind::Daily,
            weekday: None,
            time: "08:00".into(),
        };
        let created = zoned("UTC", 2026, 12, 9, 10, 0)
            .timestamp()
            .as_millisecond();
        let now = zoned("UTC", 2026, 12, 10, 8, 5);
        let slot = latest_due_before(&rule, created, &now).expect("slot");
        assert_eq!(slot.key, "2026-12-10T08:00");

        // Before 08:00 on Dec 10, Dec 9's 08:00 was before creation -> None.
        let before = zoned("UTC", 2026, 12, 10, 7, 59);
        assert!(latest_due_before(&rule, created, &before).is_none());
    }

    #[test]
    fn weekdays_rule_skips_saturday_and_sunday() {
        let rule = ScheduleRule {
            kind: ScheduleRuleKind::Weekdays,
            weekday: None,
            time: "09:00".into(),
        };
        // 2026-12-11 is Friday; 2026-12-13 is Sunday.
        let created = zoned("UTC", 2026, 12, 10, 0, 0)
            .timestamp()
            .as_millisecond();
        let sunday = zoned("UTC", 2026, 12, 13, 12, 0);
        let slot = latest_due_before(&rule, created, &sunday).expect("friday slot");
        assert_eq!(slot.key, "2026-12-11T09:00");
    }

    #[test]
    fn weekly_rule_matches_chosen_weekday_only() {
        let rule = ScheduleRule {
            kind: ScheduleRuleKind::Weekly,
            weekday: Some(0), // Monday
            time: "07:30".into(),
        };
        // 2026-12-14 is Monday.
        let created = zoned("UTC", 2026, 12, 1, 0, 0).timestamp().as_millisecond();
        let wednesday = zoned("UTC", 2026, 12, 16, 10, 0);
        let slot = latest_due_before(&rule, created, &wednesday).expect("monday slot");
        assert_eq!(slot.key, "2026-12-14T07:30");
    }

    #[test]
    fn schedule_save_input_deserializes_frontend_camel_case_payload() {
        let raw = json!({
            "id": null,
            "sourceChatId": 1,
            "name": "Check",
            "prompt": "Hi",
            "rule": { "kind": "weekly", "weekday": 2, "time": "09:30" }
        });
        let input: ScheduleSaveInput = serde_json::from_value(raw).expect("deserialize");
        assert_eq!(input.id, None);
        assert_eq!(input.source_chat_id, Some(1));
        assert_eq!(input.name, "Check");
        assert_eq!(input.prompt, "Hi");
        assert_eq!(input.rule.kind, ScheduleRuleKind::Weekly);
        assert_eq!(input.rule.weekday, Some(2));
        assert_eq!(input.rule.time, "09:30");
    }

    #[tokio::test]
    async fn copying_approved_folders_before_set_chat_project_preserves_working_folder() {
        let s = store::Store::open_in_memory().expect("open");
        let project = s.create_project("Work".into()).await.expect("project");
        let folder = std::env::temp_dir()
            .canonicalize()
            .expect("canonical temp")
            .display()
            .to_string();
        let chat_id = s
            .create_chat(store::NewChat {
                title: "Scheduled".into(),
                ..Default::default()
            })
            .await
            .expect("chat");
        s.update_chat(
            chat_id,
            store::ChatPatch {
                working_folder: Some(Some(folder.clone())),
                ..Default::default()
            },
        )
        .await
        .expect("set working_folder");
        s.add_approved_folder(folder.clone(), Some(chat_id))
            .await
            .expect("approve");
        s.set_chat_project(chat_id, Some(project.id))
            .await
            .expect("assign project");
        let chat = s.get_chat(chat_id).await.expect("get").expect("chat");
        assert_eq!(chat.working_folder.as_deref(), Some(folder.as_str()));
    }
}
