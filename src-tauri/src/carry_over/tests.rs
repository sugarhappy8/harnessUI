use serde_json::json;

use super::*;
use crate::chat::text_content;

const SUMMARY: &str = "Goal: finish the report.\nWhat is left: the charts.";

async fn old_chat(store: &store::Store, title: &str) -> store::Chat {
    let id = store
        .create_chat(store::NewChat {
            title: title.to_owned(),
            model_ref: Some("local:/models/a.gguf".into()),
            system_prompt: Some("Answer briefly.".into()),
        })
        .await
        .unwrap();
    store
        .update_chat(
            id,
            store::ChatPatch {
                tool_prefs: Some(json!({ "thinkingOff": true })),
                working_folder: Some(Some("/work".into())),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let first = store
        .insert_message(store::NewMessage {
            chat_id: id,
            parent_id: None,
            role: store::Role::User,
            content: text_content("hello"),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: "hello".into(),
        })
        .await
        .unwrap();
    store
        .insert_message(store::NewMessage {
            chat_id: id,
            parent_id: Some(first),
            role: store::Role::Assistant,
            content: text_content("hi"),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: "hi".into(),
        })
        .await
        .unwrap();
    store.get_chat(id).await.unwrap().unwrap()
}

async fn with_pins_and_task(store: &store::Store, old: &store::Chat) {
    let pin = crate::pinned::pin_for_test;
    pin(store, old.id, false, "Use metric units.").await;
    pin(store, old.id, true, "Be polite.").await;
    pin(store, old.id, false, "Cite sources.").await;
    let id = old.id;
    store
        .change_task(id, move |slot| {
            let mut task = store::Task::new(id);
            task.state.goal = "Finish the report".into();
            task.state.steps = vec![store::TaskStep {
                text: "Write charts".into(),
                status: store::StepStatus::default(),
            }];
            task.state.user.goal = true;
            task.state.user.changed = vec!["goal".into()];
            task.state.user.paused = true;
            *slot = Some(task);
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn the_new_chat_gets_the_model_prompt_pins_and_task() {
    let store = store::Store::open_in_memory().unwrap();
    let old = old_chat(&store, "Report").await;
    with_pins_and_task(&store, &old).await;
    let new = carry_over(&store, &old, SUMMARY.into()).await.unwrap();
    assert_ne!(new.id, old.id);
    assert_eq!(new.title, "Report (continued)");
    assert_eq!(new.model_ref, old.model_ref);
    assert_eq!(new.system_prompt, old.system_prompt);
    assert_eq!(new.tool_prefs, old.tool_prefs);
    assert_eq!(new.working_folder, old.working_folder);
    // Only the chat's own pins are copied, in order; "every chat" ones apply by themselves.
    let own: Vec<String> = store
        .pins_for_chat(new.id)
        .await
        .unwrap()
        .into_iter()
        .filter(|p| p.chat_id.is_some())
        .map(|p| p.text)
        .collect();
    assert_eq!(own, ["Use metric units.", "Cite sources."]);
    // The task, with what "changed since the model last saw it" reset.
    let task = store.get_task(new.id).await.unwrap().unwrap();
    assert_eq!(task.chat_id, new.id);
    assert_eq!(task.state.goal, "Finish the report");
    assert_eq!(task.state.steps.len(), 1);
    assert!(task.state.user.goal);
    assert!(task.state.user.changed.is_empty());
    assert!(!task.state.user.paused);
    // One root message and the summary that stands for it.
    let anchor = new.leaf_message_id.expect("the anchor is the leaf");
    let found = store
        .latest_summary_on_path(new.id, &[anchor])
        .await
        .unwrap()
        .expect("a summary");
    assert_eq!(found.text, SUMMARY);
    assert_eq!(found.last_message_id, anchor);
    let path = store.path_to(new.id, anchor).await.unwrap();
    assert_eq!(path.len(), 1);
    assert_eq!(
        path[0].search_text,
        "This chat carries on from \u{201c}Report\u{201d}. The earlier messages were summarised."
    );
    assert_eq!(path[0].role, store::Role::User);
}

#[tokio::test]
async fn the_new_chat_was_not_started_by_a_schedule() {
    let store = store::Store::open_in_memory().unwrap();
    let mut old = old_chat(&store, "Report").await;
    let prefs = crate::turns::ChatTools {
        started_by: Some("schedule".into()),
        ..serde_json::from_value(old.tool_prefs.clone()).unwrap()
    };
    old.tool_prefs = serde_json::to_value(prefs).unwrap();
    let new = carry_over(&store, &old, SUMMARY.into()).await.unwrap();
    let prefs: crate::turns::ChatTools = serde_json::from_value(new.tool_prefs).unwrap();
    assert_eq!(prefs.started_by, None);
    assert!(prefs.thinking_off, "the switches are kept");
}

/// The new chat has the old chat's tools from the moment there is a new chat. Written later, an
/// app that quit in between would leave a chat with the usual tools, or its project's, which may
/// be more than these.
#[tokio::test]
async fn the_new_chat_is_never_there_without_the_old_chats_tools() {
    for in_project in [false, true] {
        let store = store::Store::open_in_memory().unwrap();
        let mut old = old_chat(&store, "Report").await;
        if in_project {
            let project = store.create_project("Proj".into()).await.unwrap();
            let more = json!({ "enabled": ["read_file", "run_command"] });
            store
                .set_project_tool_prefs(project.id, more)
                .await
                .unwrap();
            store
                .set_chat_project(old.id, Some(project.id))
                .await
                .unwrap();
            old = store.get_chat(old.id).await.unwrap().unwrap();
            assert_eq!(old.project_id, Some(project.id));
        }
        old.tool_prefs = json!({ "enabled": ["read_file"], "startedBy": "schedule" });

        let work = carry_over(&store, &old, SUMMARY.into());
        let (new, seen) = crate::chat::chats_at_each_step(&store, work).await;
        new.unwrap();
        let tools: Vec<&serde_json::Value> = seen
            .iter()
            .filter(|chat| chat.id != old.id)
            .map(|chat| &chat.tool_prefs)
            .collect();
        assert!(!tools.is_empty(), "the new chat was seen being made");
        let own = json!({ "enabled": ["read_file"] });
        assert!(
            tools.iter().all(|t| **t == own),
            "in a project: {in_project}, {tools:?}"
        );
    }
}

#[tokio::test]
async fn the_old_chat_is_left_untouched() {
    let store = store::Store::open_in_memory().unwrap();
    let old = old_chat(&store, "Report").await;
    with_pins_and_task(&store, &old).await;
    let pins_before = store.pins_for_chat(old.id).await.unwrap();
    let task_before = store.get_task(old.id).await.unwrap();
    carry_over(&store, &old, SUMMARY.into()).await.unwrap();
    assert_eq!(store.get_chat(old.id).await.unwrap().unwrap(), old);
    assert_eq!(store.pins_for_chat(old.id).await.unwrap(), pins_before);
    assert_eq!(store.get_task(old.id).await.unwrap(), task_before);
    let leaf = old.leaf_message_id.unwrap();
    assert!(
        store
            .latest_summary_on_path(old.id, &[leaf])
            .await
            .unwrap()
            .is_none()
    );
    assert_eq!(store.path_to(old.id, leaf).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_failure_after_the_chat_is_made_leaves_no_chat() {
    let store = store::Store::open_in_memory().unwrap();
    let mut old = old_chat(&store, "Report").await;
    // The project's pin leaves no room for the last of the chat's own, which is found out only
    // once the new chat exists.
    for _ in 0..store::MAX_PINS_PER_CHAT {
        crate::pinned::pin_for_test(&store, old.id, false, "Use metric units.").await;
    }
    let project = store.create_project("Proj".into()).await.unwrap();
    crate::pinned::project_pin_for_test(&store, project.id, "Be polite.").await;
    old.project_id = Some(project.id);
    let work = carry_over(&store, &old, SUMMARY.into());
    let (new, seen) = crate::chat::chats_at_each_step(&store, work).await;
    assert!(new.is_err());
    assert!(seen.iter().any(|chat| chat.id != old.id), "it was made");
    // Tool switches must be an object: with this one the store makes no chat at all.
    old.tool_prefs = json!(5);
    assert!(carry_over(&store, &old, SUMMARY.into()).await.is_err());
    let chats = store
        .list_chats(store::ListChats {
            query: None,
            limit: 0,
            offset: 0,
            include_archived: true,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].id, old.id);
}

#[test]
fn the_title_is_cut_to_48_characters_on_a_character_boundary() {
    assert_eq!(continued_title("Report"), "Report (continued)");
    assert_eq!(continued_title(NEW_CHAT_TITLE), NEW_CHAT_TITLE);
    let long = "\u{1F600}".repeat(60);
    let cut = continued_title(&long);
    assert_eq!(cut.chars().count(), 48);
    assert!(cut.chars().all(|c| c == '\u{1F600}'));
    let accents = format!("{}{}", "\u{e9}".repeat(40), "x".repeat(40));
    assert_eq!(continued_title(&accents).chars().count(), 48);
}

#[test]
fn the_command_takes_its_slot_before_anything_slow() {
    // A checkout on Windows ends its lines in "\r\n".
    let source = include_str!("../carry_over.rs").replace("\r\n", "\n");
    let body = source
        .split_once("pub async fn continue_in_new_chat(")
        .unwrap()
        .1;
    let body = body.split_once("\n}\n").unwrap().0;
    let (before, after) = body
        .split_once("TurnSlot::take(")
        .expect("the command takes the slot");
    assert!(!before.contains(".await"));
    assert!(after.contains("agent::summarise_chat("));
}

#[test]
fn the_note_names_the_old_chat_and_shows_hidden_characters() {
    assert_eq!(
        continued_note("a\u{202E}b"),
        "This chat carries on from \u{201c}a\\u{202E}b\u{201d}. The earlier messages were summarised."
    );
}

#[test]
fn the_anchor_is_marked_as_an_app_note_with_the_old_title() {
    let content = anchor_content("a\u{202E}b");
    assert_eq!(
        crate::chat::carried_from_of(&content).as_deref(),
        Some("a\\u{202E}b")
    );
    // The stored text is the same sentence, for the chat's search.
    assert_eq!(crate::chat::text_of(&content), continued_note("a\u{202E}b"));
    // A message the person wrote is never one.
    assert_eq!(crate::chat::carried_from_of(&text_content("hi")), None);
}

#[tokio::test]
async fn the_new_chats_first_message_says_where_it_comes_from() {
    let store = store::Store::open_in_memory().unwrap();
    let old = old_chat(&store, "Report").await;
    let new = carry_over(&store, &old, SUMMARY.into()).await.unwrap();
    let anchor = new.leaf_message_id.unwrap();
    let path = store.path_to(new.id, anchor).await.unwrap();
    assert_eq!(
        crate::chat::carried_from_of(&path[0].content).as_deref(),
        Some("Report")
    );
}

#[test]
fn the_note_is_worded_the_same_in_the_chat_screen() {
    // The chat shows `CHAT_WORDS.carriedNote(title)`; the stored sentence is its twin.
    let words = include_str!("../../../src/lib/words/chat.ts").replace("\r\n", "\n");
    let stored = continued_note("TITLE");
    let template = stored.replace("TITLE", "${title}");
    assert!(words.contains(&template), "{template}");
}

#[test]
fn a_stop_is_quiet_and_other_failures_say_what_to_do_next() {
    use agent::turn::TurnStatus;
    let stopped = summary_error(&TurnStatus::Stopped, true);
    assert_eq!(stopped.code, "cancelled");
    let failed = TurnStatus::Failed {
        code: "context_full".into(),
        message: "full".into(),
    };
    let local = summary_error(&failed, true);
    assert_eq!(local.code, "summary_failed");
    assert_eq!(local.message, "Could not summarise this chat.");
    assert!(local.next_step.contains("Model settings"));
    let endpoint = summary_error(&failed, false);
    assert_eq!(endpoint.code, "summary_failed");
    assert_eq!(endpoint.next_step, "Start a new chat instead.");
    // Any status that is not a summary ends the same way.
    assert_eq!(
        summary_error(&TurnStatus::MistakeBudget, false).code,
        "summary_failed"
    );
}

#[tokio::test]
async fn finishing_gives_the_slot_back_on_every_way_out() {
    use agent::turn::TurnStatus;
    let store = store::Store::open_in_memory().unwrap();
    let old = old_chat(&store, "Report").await;
    let generation = crate::state::Generation::default();
    let count = || async {
        store
            .list_chats(store::ListChats {
                query: None,
                limit: 0,
                offset: 0,
                include_archived: true,
                ..Default::default()
            })
            .await
            .unwrap()
            .len()
    };
    // The slot is held while the summary is written.
    let slot = TurnSlot::take(&generation, old.id, None).unwrap();
    assert_eq!(
        TurnSlot::take(&generation, old.id, None)
            .err()
            .unwrap()
            .code,
        "busy"
    );
    let done = finish(&store, slot, &old, Ok(SUMMARY.into()), true)
        .await
        .unwrap();
    assert_eq!(done.chat.title, "Report (continued)");
    assert_eq!(generation.running_chat(), None);
    assert_eq!(count().await, 2);
    // Stop: no chat is made, the slot is given back, the error is the quiet one.
    let slot = TurnSlot::take(&generation, old.id, None).unwrap();
    let err = finish(&store, slot, &old, Err(TurnStatus::Stopped), true)
        .await
        .err()
        .unwrap();
    assert_eq!(err.code, "cancelled");
    assert_eq!(generation.running_chat(), None);
    // The model failed: the same.
    let slot = TurnSlot::take(&generation, old.id, None).unwrap();
    let err = finish(
        &store,
        slot,
        &old,
        Err(TurnStatus::Failed {
            code: "no_answer".into(),
            message: String::new(),
        }),
        false,
    )
    .await
    .err()
    .unwrap();
    assert_eq!(err.code, "summary_failed");
    assert_eq!(generation.running_chat(), None);
    assert_eq!(count().await, 2);
}
