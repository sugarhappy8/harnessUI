use serde_json::json;

use super::*;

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
    store
        .add_pin(old.id, false, "Use metric units.".into())
        .await
        .unwrap();
    store
        .add_pin(old.id, true, "Be polite.".into())
        .await
        .unwrap();
    store
        .add_pin(old.id, false, "Cite sources.".into())
        .await
        .unwrap();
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
    // Tool switches must be an object: the store refuses this one once the chat exists.
    old.tool_prefs = json!(5);
    assert!(carry_over(&store, &old, SUMMARY.into()).await.is_err());
    let chats = store
        .list_chats(store::ListChats {
            query: None,
            limit: 0,
            offset: 0,
            include_archived: true,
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
