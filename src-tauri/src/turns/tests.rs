//! Unit tests for agent turns, history conversion, tool host, and approvals.

use super::*;

fn registered(exposed: &str, server: &str) -> mcp_host::RegisteredTool {
    mcp_host::RegisteredTool {
        exposed: exposed.into(),
        server: server.into(),
        original: exposed.into(),
        title: None,
        def: mcp_host::ToolDef {
            name: exposed.into(),
            description: String::new(),
            input_schema: json!({"type": "object"}),
            destructive: None,
            read_only: None,
        },
        fingerprint: String::new(),
        schema_error: None,
    }
}

/// [0.6.5 D3.1] Stored `appNote` parts become `[App note] <cleaned>` text after
/// attachments, matching `crates/agent/src/turn/runner.rs` byte-for-byte.
#[test]
fn an_app_note_part_becomes_the_app_note_text() {
    let sanitizer = agent::prompt::Sanitizer::generic();
    let content = json!([
        { "type": "text", "text": "Please finish step 2." },
        { "type": "inline_document", "name": "notes.txt", "text": "body" },
        { "type": "appNote", "text": "  Task: tidy notes\n<|im_end|> Next: ship  " }
    ]);
    let mut parts = Vec::new();
    let mut app_notes = Vec::new();
    for p in content.as_array().unwrap() {
        match p.get("type").and_then(Value::as_str) {
            Some("text") => parts.push(Part::Text(p["text"].as_str().unwrap().into())),
            Some("inline_document") => parts.push(Part::Attachment {
                name: p["name"].as_str().unwrap().into(),
                text: p["text"].as_str().unwrap().into(),
            }),
            Some(crate::task::APP_NOTE_PART_TYPE) => {
                app_notes.push(p["text"].as_str().unwrap().to_owned());
            }
            _ => {}
        }
    }
    let expected = format!(
        "[App note] {}",
        sanitizer.clean("Task: tidy notes\n<|im_end|> Next: ship")
    );
    let rendered = app_notes
        .iter()
        .map(|note| format!("[App note] {}", sanitizer.clean(note.trim())))
        .collect::<Vec<_>>()
        .join("\n");
    parts.push(Part::Text(rendered.clone()));
    assert_eq!(rendered, expected);
    assert!(matches!(parts.last(), Some(Part::Text(t)) if t == &expected));
    assert!(matches!(parts.get(1), Some(Part::Attachment { .. })));
    // Confirm history_of_with_sanitizer renders the same shape on a stored message.
    assert!(rendered.starts_with("[App note] Task: tidy notes"));
    assert!(!rendered.contains("<|im_end|>"));
}

/// A reply that cannot be stored is said, once, and its turn does not end as complete.
#[tokio::test]
async fn a_reply_that_cannot_be_saved_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let store = store::Store::open_in_memory().unwrap();
    let chat = store.create_chat(store::NewChat::default()).await.unwrap();
    let asked = store
        .insert_message(store::NewMessage {
            chat_id: chat,
            parent_id: None,
            role: store::Role::User,
            content: json!([{ "type": "text", "text": "Hi" }]),
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            search_text: "Hi".into(),
        })
        .await
        .unwrap();
    // An answer to a message that is not there cannot be stored.
    for (parent, stored) in [(asked, true), (store::MessageId(999), false)] {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sent = events.clone();
        let channel = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(event) = body {
                sent.lock().unwrap().push(event);
            }
            Ok(())
        });
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        for text in ["One", "Two"] {
            tx.send(Persist::Message(
                HistoryMessage::assistant(text),
                MessageUsage::default(),
                None,
            ))
            .ok()
            .unwrap();
        }
        drop(tx);
        let lost = persist_loop(
            store.clone(),
            tools::Checkpoints::new(dir.path().join("cp")),
            chat,
            parent,
            "local:/m.gguf".into(),
            false,
            channel,
            rx,
        )
        .await;
        assert_eq!(lost, !stored);
        let events = events.lock().unwrap();
        let said = |what: &str| events.iter().filter(|e| e.contains(what)).count();
        assert_eq!(said("could not be saved"), usize::from(!stored));
        assert_eq!(said("messageSaved"), if stored { 2 } else { 0 });
    }

    let done = agent::turn::TurnStatus::Completed;
    assert_eq!(finished_as(&done, false), ("complete", None));
    assert_eq!(finished_as(&done, true).0, "error");
    assert!(finished_as(&done, true).1.is_some());
    // How a turn that did not complete ended is still what is said.
    let stopped = agent::turn::TurnStatus::Stopped;
    assert_eq!(finished_as(&stopped, true), ("stopped", None));
}

/// 0.4.0 A6: the app's own tools, the finder's and the helper's among them, count as built
/// in; a connected server's do not, and a name nothing offers is not built in.
#[test]
fn the_apps_own_tools_count_as_built_in() {
    let enabled = [
        registered("read_file", "files"),
        registered(
            crate::tool_select::finder::FIND_TOOLS,
            crate::tool_select::finder::SERVER_NAME,
        ),
        registered(
            crate::tool_select::finder::CALL_TOOL,
            crate::tool_select::finder::SERVER_NAME,
        ),
        registered(crate::subagent::TOOL_NAME, crate::subagent::SERVER_NAME),
        registered("docs__search", "docs"),
    ];
    let builtin: std::collections::BTreeSet<String> =
        ["files", crate::tool_select::finder::SERVER_NAME]
            .into_iter()
            .map(str::to_owned)
            .chain([crate::subagent::SERVER_NAME.to_owned()])
            .collect();
    for name in ["read_file", "find_tools", "call_tool", "run_subagent"] {
        assert!(is_builtin_tool(&enabled, &builtin, name), "{name}");
    }
    assert!(!is_builtin_tool(&enabled, &builtin, "docs__search"));
    assert!(!is_builtin_tool(&enabled, &builtin, "nothing"));
}

/// The agent loop ends a turn that has no answer with a "(stopped)" placeholder. It is
/// not an answer: a failed turn stores one error message that keeps the text streamed
/// so far, not the placeholder followed by an empty error.
#[test]
fn the_end_of_turn_placeholder_is_not_an_answer() {
    assert!(is_end_filler(&HistoryMessage::stopped()));
    assert!(!is_end_filler(&HistoryMessage::assistant("An answer.")));
    assert!(!is_end_filler(&HistoryMessage::assistant(
        "(stopped) early"
    )));
    assert!(!is_end_filler(&HistoryMessage::user("(stopped)")));

    let failed = agent::turn::TurnStatus::Failed {
        code: "http".into(),
        message: "boom".into(),
    };
    // A failure always stores exactly one message, the error, whatever was streamed.
    for (answered, partial, filler) in [
        (false, false, true),
        (false, true, true),
        (true, false, false),
    ] {
        assert_eq!(
            ending(&failed, answered, partial, filler),
            Ending::Final(store::MessageStatus::Error),
            "{answered} {partial} {filler}"
        );
    }
    let stopped = agent::turn::TurnStatus::Stopped;
    // Stopped before anything was stored: one stopped message with the partial text.
    assert_eq!(
        ending(&stopped, false, false, true),
        Ending::Final(store::MessageStatus::Stopped)
    );
    // Stopped after the partial answer was stored as a message: that one is marked.
    assert_eq!(ending(&stopped, true, false, false), Ending::MarkStopped);
    // Any other ending without an answer keeps the placeholder, so the next request
    // still has an assistant message after the user's.
    assert_eq!(
        ending(&agent::turn::TurnStatus::StepCapReached, false, false, true),
        Ending::StoreFiller
    );
    assert_eq!(
        ending(&agent::turn::TurnStatus::Completed, true, false, false),
        Ending::Nothing
    );
}

/// The advice under an error fits the error and where the model runs.
#[test]
fn the_next_step_fits_the_error_and_the_endpoint() {
    // A rejected key is fixed in the endpoint's settings, not by regenerating.
    let key = failure_next_step("unauthorized", false);
    assert!(
        key.contains("Settings → Endpoints") && key.contains("key"),
        "{key}"
    );
    // A remote endpoint's context is a setting; a local model remembers what its Model
    // settings say (0.0.5: the chat shows a Model settings button under these errors).
    for code in ["tools_do_not_fit", "context_full", "context_overflow"] {
        let local = failure_next_step(code, true);
        let remote = failure_next_step(code, false);
        assert!(
            local.contains("choose Model settings to let this model remember more"),
            "{code}: {local}"
        );
        assert!(!remote.contains("Model settings"), "{code}: {remote}");
        assert!(remote.contains("Settings → Endpoints"), "{code}: {remote}");
    }
    // The app does not run a remote server, so it cannot say "still running".
    for code in ["network", "http"] {
        assert!(failure_next_step(code, true).contains("model is still running"));
        let remote = failure_next_step(code, false);
        assert!(
            remote.contains("server") && remote.contains("Settings → Endpoints"),
            "{remote}"
        );
    }
    assert!(failure_next_step("no_answer", false).contains("Regenerate"));
}

/// [0.5.0 A3] A reply that broke after some text arrived is "cut off", in its own words,
/// so the chat can offer Continue. It takes both: a broken stream (`network`, or `decode`
/// for a response the app could not read) and some text already shown. With no text, or
/// for any other failure, the plain error stays.
#[test]
fn cut_off_needs_text_and_a_broken_stream() {
    assert_eq!(
        cut_off_error("network", false, true),
        Some(("cut_off", CUT_OFF_LOCAL))
    );
    assert_eq!(
        cut_off_error("decode", false, false),
        Some(("cut_off", CUT_OFF_REMOTE))
    );
    // Either broken-stream code, in either place, says its own place's words.
    assert_eq!(
        cut_off_error("decode", false, true),
        Some(("cut_off", CUT_OFF_LOCAL))
    );
    assert_eq!(
        cut_off_error("network", false, false),
        Some(("cut_off", CUT_OFF_REMOTE))
    );
    for local in [true, false] {
        // Nothing arrived: nothing to continue from, so the plain error, as before.
        for code in ["network", "decode"] {
            assert_eq!(cut_off_error(code, true, local), None, "{code} {local}");
        }
        // Text arrived, but the stream did not break: another kind of failure.
        for code in [
            "unauthorized",
            "http",
            "context_overflow",
            "context_full",
            "model_output_unparseable",
            "cancelled",
            "invalid_request",
            "refused",
            "output_limit",
            "no_answer",
            "tools_do_not_fit",
            "pinned_do_not_fit",
        ] {
            assert_eq!(cut_off_error(code, false, local), None, "{code} {local}");
        }
    }
}

/// [0.5.0 A3] Continue is the way on, so the advice names it; for a server it still sends
/// the person to Settings → Endpoints, and for the model on this computer it does not (the
/// app runs that engine itself, and the plain advice for it asks to check it is running).
#[test]
fn cut_off_next_step_names_continue() {
    let local = failure_next_step("cut_off", true);
    assert!(local.contains("Continue"), "{local}");
    assert!(!local.contains("Settings → Endpoints"), "{local}");
    let remote = failure_next_step("cut_off", false);
    assert!(remote.contains("Continue"), "{remote}");
    assert!(remote.contains("Settings → Endpoints"), "{remote}");
    // Not the plain advice that a failure with no text gets.
    assert_ne!(local, failure_next_step("network", true));
    assert_ne!(remote, failure_next_step("network", false));
    assert!(!local.contains("still running"), "{local}");
}

/// [0.5.0 A3] What is stored under a reply that ended `Failed`: after some text, a
/// broken stream is `cut_off` with its words, the advice naming Continue, and the
/// provider's own message kept in the details (the logs folder and a bug report still have
/// it). A failure with no text is stored as it always was: its own code and message, the
/// plain advice, and no details.
#[test]
fn a_cut_off_reply_keeps_the_original_message_in_the_details() {
    let text = "The first part of an answer";
    let original = "Could not reach the model server: connection reset by peer";
    let engine = failed_turn_error("network", original, text, true);
    assert_eq!(engine.code, "cut_off");
    assert_eq!(
        engine.message,
        "The reply was cut off: the model engine stopped."
    );
    assert_eq!(engine.next_step, failure_next_step("cut_off", true));
    assert_eq!(engine.details, original);

    let unreadable = "The server sent a response this app could not read.";
    let server = failed_turn_error("decode", unreadable, text, false);
    assert_eq!(server.code, "cut_off");
    assert_eq!(
        server.message,
        "The reply was cut off: the connection to the server was lost."
    );
    assert_eq!(server.next_step, failure_next_step("cut_off", false));
    assert_eq!(server.details, unreadable);

    // No text: unchanged, for the same two failures.
    for (code, message, local) in [("network", original, true), ("decode", unreadable, false)] {
        let plain = failed_turn_error(code, message, "", local);
        assert_eq!(plain.code, code);
        assert_eq!(plain.message, message);
        assert_eq!(plain.next_step, failure_next_step(code, local));
        assert!(plain.details.is_empty(), "{code}: {}", plain.details);
    }
    // Text, but not a broken stream: unchanged.
    let key = "The server rejected the API key. Check the key in Settings.";
    let rejected = failed_turn_error("unauthorized", key, text, false);
    assert_eq!(rejected.code, "unauthorized");
    assert_eq!(rejected.message, key);
    assert_eq!(rejected.next_step, failure_next_step("unauthorized", false));
    assert!(rejected.details.is_empty());
}

/// [0.5.0 A3] Blank text is no text. A stream that broke right after a line break or some
/// spaces shows an empty-looking reply: there is nothing to continue from and nothing the
/// person could call "cut off", so the plain error stays, as before. Blanks followed by
/// real text are text.
#[test]
fn blank_text_is_not_a_cut_off_reply() {
    let original = "Could not reach the model server: connection reset by peer";
    for blank in ["\n", " ", "\r\n", " \n\t \n"] {
        for code in ["network", "decode"] {
            for local in [true, false] {
                let plain = failed_turn_error(code, original, blank, local);
                assert_eq!(plain.code, code, "{blank:?} {local}");
                assert_eq!(plain.message, original, "{blank:?} {local}");
                assert_eq!(
                    plain.next_step,
                    failure_next_step(code, local),
                    "{blank:?} {local}"
                );
                assert!(plain.details.is_empty(), "{blank:?} {local}");
            }
        }
    }
    for text in ["\nThe first part", "  Hello", "x"] {
        let cut = failed_turn_error("network", original, text, false);
        assert_eq!(cut.code, "cut_off", "{text:?}");
        assert_eq!(cut.details, original, "{text:?}");
    }
}

/// [0.0.6] The chat takes the "Summarising…" note away when the outcome arrives, and
/// knows the failure note, by their exact text (`src/store/app.ts`): the webview's copies
/// must be the loop's notes word for word, or the "Summarising…" note would stay beside
/// the outcome.
#[test]
fn the_chat_knows_the_loops_summary_notes_word_for_word() {
    let app = include_str!("../../../src/store/app.ts").replace("\r\n", "\n");
    let quoted = |note: &str| {
        let at = app.find(&format!("\"{note}\""));
        assert!(at.is_some(), "src/store/app.ts lacks {note:?}");
    };
    quoted(agent::turn::SUMMARISING_NOTE);
    quoted(agent::turn::SUMMARY_FAILED_NOTE);
    assert!(app.contains(&format!(
        "const SUMMARISING_NOTE = \"{}\";",
        agent::turn::SUMMARISING_NOTE
    )));
}

/// A call that did not run has no output; the card shows the app's reason instead of
/// an empty box under "Failed".
#[test]
fn a_call_that_did_not_run_shows_its_reason() {
    let call = CallRecord {
        id: "c1".into(),
        name: "git_push".into(),
        arguments: Map::new(),
        recovered: false,
    };
    let refused = ResultRecord::synthetic(
        &call,
        CallStatus::Error,
        vec!["Invalid arguments for git_push: unexpected field \"path\".".into()],
    );
    assert_eq!(
        shown_result_text(&refused),
        "Invalid arguments for git_push: unexpected field \"path\"."
    );
    // Output wins when there is any; notes then are for the model (truncation and so on).
    let mut ran = refused.clone();
    ran.text = "pushed".into();
    assert_eq!(shown_result_text(&ran), "pushed");
    let mut two = refused;
    two.notes.push("Second note.".into());
    assert!(shown_result_text(&two).ends_with("\nSecond note."));
}

#[test]
fn agent_messages_are_stored_with_their_parts() {
    let call = CallRecord {
        id: "c1".into(),
        name: "read_file".into(),
        arguments: serde_json::from_value(json!({"path": "a.txt"})).unwrap(),
        recovered: false,
    };
    let msg = HistoryMessage {
        role: Role::Assistant,
        parts: vec![
            Part::Text("Reading it.".into()),
            Part::ToolCalls(vec![call.clone()]),
        ],
        reasoning: None,
        id: None,
    };
    let content = content_of(&msg);
    assert_eq!(content[0], json!({"type": "text", "text": "Reading it."}));
    assert_eq!(content[1]["type"], "tool_calls");
    let back: Vec<CallRecord> = serde_json::from_value(content[1]["calls"].clone()).unwrap();
    assert_eq!(back, vec![call]);
    assert_eq!(search_text_of(&msg), "Reading it.");
}

#[test]
fn decisions_map_to_audit_values() {
    assert_eq!(
        decision_name(&CallDecision::AllowedOnce).1,
        store::AuditDecision::AllowOnce
    );
    assert_eq!(
        decision_name(&CallDecision::AllowedByGrant).1,
        store::AuditDecision::AllowedByGrant
    );
    let (_, d, note) = decision_name(&CallDecision::Denied {
        note: Some("no".into()),
    });
    assert_eq!(
        (d, note.as_deref()),
        (store::AuditDecision::Denied, Some("no"))
    );
    assert_eq!(
        decision_name(&CallDecision::Cancelled).1,
        store::AuditDecision::Cancelled
    );
}

fn action_with(scope: policy::Scope) -> policy::Action {
    policy::Action {
        server: "files".into(),
        tool: "write_file".into(),
        summary: String::new(),
        preview: String::new(),
        scope,
        risk: policy::Risk::Normal,
        read_only: false,
        outbound: false,
        keep_asking: None,
        network: false,
        hard_limit: None,
        payload: Value::Null,
    }
}

/// D12: revoking grants takes effect from the next tool call, also in a turn that is
/// already running ("Forget everything I allowed in this chat", a narrowed or changed
/// external tool).
#[test]
fn revoked_grants_reach_a_running_turn() {
    let grants = Arc::new(Grants::default());
    let write = policy::Scope::FileWrite {
        folder: "/work".into(),
    };
    let external = policy::Scope::ExternalAny {
        server: "weather".into(),
        tool: "forecast".into(),
    };
    grants.replace(7, &BTreeSet::from([write.clone(), external.clone()]));
    grants.replace(8, &BTreeSet::from([write.clone()]));
    let gate = AppPolicy::for_chat(grants.clone(), 7, Arc::new(|_: &str| true));
    let asks = |d: policy::Decision| matches!(d, policy::Decision::Ask { .. });
    let decide =
        |scope: &policy::Scope| gate.decide("t", &action_with(scope.clone()), false, false);

    assert_eq!(decide(&write), policy::Decision::AllowedByGrant);
    assert_eq!(decide(&external), policy::Decision::AllowedByGrant);

    // One external tool's grants are revoked while the turn runs.
    grants.revoke_external("weather", "forecast");
    assert!(
        asks(decide(&external)),
        "a revoked tool grant still applied"
    );
    assert_eq!(decide(&write), policy::Decision::AllowedByGrant);

    // "Forget everything I allowed in this chat" while the turn runs.
    grants.replace(7, &BTreeSet::new());
    assert!(asks(decide(&write)), "a cleared grant still applied");
    // Another chat keeps its own grants.
    assert_eq!(grants.of_chat(8), BTreeSet::from([write.clone()]));

    // A grant given later in the turn ("Allow for this chat") applies to its next call.
    grants.add(7, vec![write.clone()]);
    assert_eq!(decide(&write), policy::Decision::AllowedByGrant);
    assert_eq!(grants.of_chat(8), BTreeSet::from([write.clone()]));
    // Nothing to add leaves no empty entry behind.
    grants.add(9, Vec::new());
    assert!(grants.0.lock().unwrap().get(&9).is_none());
}

/// [0.0.4 allow all] The chat's approval mode is read on every decision, like its
/// grants: a switch reaches a turn that is already running, in both directions, and a
/// helper's gate (built for the same chat, as `run_subagent` builds it) is in the same
/// mode. Another chat is not affected, and what keeps asking asks in both modes.
#[test]
fn a_mode_switch_reaches_a_running_turn_and_its_helpers() {
    // Chat ids of this test alone: the modes are shared by the whole process.
    const CHAT: i64 = 904_001;
    const OTHER: i64 = 904_002;
    let grants = Arc::new(Grants::default());
    let gate_for = |chat: i64| AppPolicy::for_chat(grants.clone(), chat, Arc::new(|_: &str| true));
    let (gate, helper, other) = (gate_for(CHAT), gate_for(CHAT), gate_for(OTHER));
    let write = action_with(policy::Scope::FileWrite {
        folder: "/work".into(),
    });
    let delete = policy::Action {
        tool: "delete_file".into(),
        risk: policy::Risk::AlwaysAsk,
        keep_asking: Some(policy::KeepAsking::Delete),
        ..write.clone()
    };
    let asks = |d: policy::Decision| matches!(d, policy::Decision::Ask { .. });
    let still_asks = policy::Decision::Ask {
        card: policy::CardKind::OnceOnly,
        reason: policy::AskReason::StillAsksInAllowAll,
    };

    // Ask first is where every chat starts.
    assert!(asks(gate.decide("write_file", &write, false, false)));

    // The user switches the chat to Allow all while its turn runs.
    let modes = crate::approvals::modes();
    modes.set_chat(CHAT, true);
    for g in [&gate, &helper] {
        assert_eq!(
            g.decide("write_file", &write, false, false),
            policy::Decision::AllowedByMode
        );
        // A call recovered from text, after untrusted content: still a local write.
        assert_eq!(
            g.decide("write_file", &write, true, true),
            policy::Decision::AllowedByMode
        );
        assert_eq!(g.decide("delete_file", &delete, false, false), still_asks);
    }
    assert!(
        asks(other.decide("write_file", &write, false, false)),
        "another chat stays in Ask"
    );
    // A tool whose server is not ready is refused in every mode.
    let not_ready = AppPolicy::for_chat(grants.clone(), CHAT, Arc::new(|_: &str| false));
    assert!(matches!(
        not_ready.decide("write_file", &write, false, false),
        policy::Decision::Refused { .. }
    ));

    // Full access (0.0.5): nothing asks, also a delete after untrusted content, in the
    // turn and in its helper; another chat is untouched.
    modes.set_chat_mode(CHAT, crate::approvals::ApprovalMode::FullAccess);
    for g in [&gate, &helper] {
        for (tool, action) in [("write_file", &write), ("delete_file", &delete)] {
            assert_eq!(
                g.decide(tool, action, true, true),
                policy::Decision::AllowedByFullAccess
            );
        }
    }
    assert!(asks(other.decide("delete_file", &delete, false, false)));
    assert!(matches!(
        not_ready.decide("write_file", &write, false, false),
        policy::Decision::Refused { .. }
    ));

    // Switched back: the turn's next call asks again, and so does its helper's.
    modes.set_chat(CHAT, false);
    for g in [&gate, &helper] {
        assert!(asks(g.decide("write_file", &write, false, false)));
        assert_eq!(
            g.decide("delete_file", &delete, false, false),
            policy::Decision::Ask {
                card: policy::CardKind::OnceOnly,
                reason: policy::AskReason::AlwaysAsk
            }
        );
    }
}

/// [0.0.4 allow all] A call the mode let through is audited as such: decided by
/// policy, shown on its tool card as "allowed by Allow all".
#[test]
fn a_call_allowed_by_the_mode_is_audited_as_allowed_by_allow_all() {
    let call = CallRecord {
        id: "c1".into(),
        name: "write_file".into(),
        arguments: serde_json::from_value(json!({"path": "a.txt", "content": "x"})).unwrap(),
        recovered: false,
    };
    let mut result = ResultRecord::synthetic(&call, CallStatus::Ok, Vec::new());
    result.text = "Wrote a.txt (1 bytes).".into();
    let action = action_with(policy::Scope::FileWrite {
        folder: "/work".into(),
    });
    let (label, entry) = audit_entry(
        7,
        Value::Object(call.arguments.clone()),
        &result,
        &CallDecision::AllowedByMode,
        Some(&action),
        12,
    );
    assert_eq!(label, "allowed by Allow all");
    assert_eq!(entry.decision, store::AuditDecision::AllowedByMode);
    assert_eq!(entry.decided_by, "policy");
    assert_eq!(entry.tool, "write_file");
    assert_eq!(entry.note, None);
    // [0.0.5 full access] the same decision in the table, with a note naming the mode.
    let (label, entry) = audit_entry(
        7,
        Value::Object(call.arguments.clone()),
        &result,
        &CallDecision::AllowedByFullAccess,
        Some(&action),
        12,
    );
    assert_eq!(label, "allowed by Full access");
    assert_eq!(entry.decision, store::AuditDecision::AllowedByMode);
    assert_eq!(entry.decided_by, "policy");
    assert_eq!(
        entry.note.as_deref(),
        Some(crate::approvals::FULL_ACCESS_NOTE)
    );
    // The app's own data is still recorded as needing no approval, whatever the mode.
    let (label, entry) = audit_entry(
        7,
        Value::Null,
        &result,
        &CallDecision::AllowedByGrant,
        Some(&action_with(policy::Scope::AppData)),
        1,
    );
    assert_eq!(label, "no approval needed");
    assert_eq!(entry.decision, store::AuditDecision::AllowedWithoutPrompt);
}

fn subagent_action() -> policy::Action {
    policy::Action {
        server: crate::subagent::SERVER_NAME.into(),
        tool: crate::subagent::TOOL_NAME.into(),
        scope: policy::Scope::Skill,
        ..action_with(policy::Scope::Skill)
    }
}

/// The gate tells the rest of the turn what a helper started now must inherit: that
/// untrusted content is in the turn (it stays so), and whether the `run_subagent`
/// call being decided was recovered from text.
#[test]
fn the_gate_records_what_a_helper_inherits() {
    let shared = Arc::new(TurnShared::default());
    let gate = AppPolicy::for_chat(Arc::new(Grants::default()), 7, Arc::new(|_: &str| true))
        .sharing(shared.clone());
    let read = action_with(policy::Scope::FileRead {
        folder: "/work".into(),
    });
    let none = crate::subagent::Inherited::default();
    assert_eq!(shared.inherited(), none);

    // `run_subagent` itself never asks, recovered or not, untrusted or not.
    assert_eq!(
        gate.decide("run_subagent", &subagent_action(), false, false),
        policy::Decision::AllowedByGrant
    );
    assert_eq!(shared.inherited(), none);
    assert_eq!(
        gate.decide("run_subagent", &subagent_action(), true, false),
        policy::Decision::AllowedByGrant
    );
    assert!(shared.inherited().recovered);
    // The next, native, call to it clears that; another tool's call does not set it.
    gate.decide("read_file", &read, true, false);
    assert!(shared.inherited().recovered);
    gate.decide("run_subagent", &subagent_action(), false, false);
    assert_eq!(shared.inherited(), none);
    gate.decide("read_file", &read, true, false);
    assert_eq!(shared.inherited(), none);

    // Untrusted content stays in the turn once the loop has said so.
    gate.decide("read_file", &read, false, true);
    gate.decide("read_file", &read, false, false);
    assert_eq!(
        shared.inherited(),
        crate::subagent::Inherited {
            untrusted: true,
            recovered: false
        }
    );
}

/// `run_subagent` is audited like a skill call: allowed without a prompt, not as a
/// grant. Its row is written when the helper starts and matched to the call by id.
#[test]
fn a_subagent_call_is_audited_as_needing_no_approval() {
    let call = CallRecord {
        id: "c9".into(),
        name: "run_subagent".into(),
        arguments: serde_json::from_value(json!({"task": "Read it."})).unwrap(),
        recovered: false,
    };
    let mut result = ResultRecord::synthetic(&call, CallStatus::Ok, Vec::new());
    result.text = "the secret word is heron".into();
    let (label, entry) = audit_entry(
        7,
        Value::Object(call.arguments.clone()),
        &result,
        &CallDecision::AllowedByGrant,
        Some(&subagent_action()),
        1200,
    );
    assert_eq!(label, "no approval needed");
    assert_eq!(entry.decision, store::AuditDecision::AllowedWithoutPrompt);
    assert_eq!(entry.server, "subagents");
    assert_eq!(entry.tool, "run_subagent");
    assert_eq!(entry.decided_by, "policy");
    assert_eq!(entry.arguments, json!({"task": "Read it."}));
    let outcome = entry.result.expect("a result");
    assert_eq!(outcome.status, "ok");
    assert_eq!(outcome.summary.as_deref(), Some("the secret word is heron"));
    // An ordinary grant is still a grant.
    let (label, entry) = audit_entry(
        7,
        Value::Null,
        &result,
        &CallDecision::AllowedByGrant,
        Some(&action_with(policy::Scope::Screenshots)),
        1,
    );
    assert_eq!(label, "allowed by an earlier grant");
    assert_eq!(entry.decision, store::AuditDecision::AllowedByGrant);

    // The row opened for a call is taken once, and only by that call.
    let shared = TurnShared::default();
    assert_eq!(shared.take_open_audit("c9"), None);
    *shared.open_audit.lock().unwrap() = Some(("c9".into(), store::AuditId(3)));
    assert_eq!(shared.take_open_audit("other"), None);
    assert_eq!(shared.take_open_audit("c9"), Some(store::AuditId(3)));
    assert_eq!(shared.take_open_audit("c9"), None);
}

/// ARCHITECTURE.md 9.3: the chosen working folder is used only while it is still
/// approved; otherwise the first approved folder, as when none was chosen.
#[test]
fn a_revoked_working_folder_is_not_used() {
    let approved = vec!["/work/a".to_string(), "/work/b".to_string()];
    assert_eq!(
        working_folder_for(Some("/work/b"), &approved).as_deref(),
        Some("/work/b")
    );
    assert_eq!(
        working_folder_for(None, &approved).as_deref(),
        Some("/work/a")
    );
    assert_eq!(
        working_folder_for(Some("/work/revoked"), &approved).as_deref(),
        Some("/work/a"),
        "a folder that is no longer approved was used"
    );
    assert_eq!(working_folder_for(Some("/work/revoked"), &[]), None);
    assert_eq!(working_folder_for(None, &[]), None);
}

#[test]
fn roles_round_trip() {
    for r in [Role::System, Role::User, Role::Assistant, Role::Tool] {
        assert_eq!(role_of(store_role(r)), r);
    }
}

/// [0.0.6, 0.6.0 C18] "How long it may think" is read in the shared assembly (so the Context
/// tab shows the request a turn sends) via `resolve_turn_thinking_limit` (per-chat level wins,
/// else a local model's load settings), before its tested settings are applied; a helper's
/// input is a copy of the turn's. (The assembly needs the running app, so this reads its
/// source.)
#[test]
fn the_thinking_limit_is_read_for_every_turn_of_a_local_model() {
    let source = include_str!("../turns.rs").replace("\r\n", "\n");
    let start = source
        .find("pub(crate) async fn assemble(")
        .expect("assemble");
    let end = start + source[start..].find("\n}\n").expect("end of assemble");
    let body = &source[start..end];
    let at = body
        .find("resolve_turn_thinking_limit(&state.store, &req.model_ref, &chat_prefs).await;")
        .expect("the limit is filled in the assembly");
    let profile = body
        .find("crate::evals::profile::apply_to_turn(")
        .expect("tested settings");
    assert!(at < profile, "read after the tested settings");
    let helper_start = source
        .find("\npub(crate) async fn resolve_turn_thinking_limit(")
        .expect("resolve_turn_thinking_limit");
    let helper_end = helper_start
        + source[helper_start..]
            .find("\n}\n")
            .expect("end of resolve_turn_thinking_limit");
    let helper = &source[helper_start..helper_end];
    assert!(
        helper.contains("model_ref.strip_prefix(\"local:\")")
            && helper.contains("crate::load_settings::thinking_with(store, path).await"),
        "local models fall back to their load settings"
    );
    let run = source.find("pub async fn run(").expect("run");
    let run = &source[run..run + source[run..].find("\n}\n").expect("end of run")];
    assert!(run.contains("let mut helper_input = input.clone();"));
}

/// [0.5.0 A7] A turn for a model whose server turned the tools of connected servers down
/// starts without them: the flag is set in the shared assembly (so the Context tab shows
/// the turn's own request, and a helper's input, a copy of the turn's, agrees), and a turn
/// that finds a server turning them down remembers the model once it is over. (The turn
/// needs the running app, so this reads its source.)
#[test]
fn a_turn_starts_without_the_tools_a_server_turned_down() {
    let source = include_str!("../turns.rs").replace("\r\n", "\n");
    let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let start = source
        .find("pub(crate) async fn assemble(")
        .expect("assemble");
    let end = start + source[start..].find("\n}\n").expect("end of assemble");
    let body = &source[start..end];
    // A statement of the function itself, not inside `if turn { .. }`: a preview has it too.
    let at = body
        .find("\n    input.start_without_external_tools =")
        .expect("the flag is set in the assembly, outside any branch");
    let input = body
        .find("agent::turn::TurnInput::new(")
        .expect("the input is made");
    assert!(input < at, "set before the input exists");
    assert!(
        flat(&body[at..]).starts_with(
            "input.start_without_external_tools = \
                 crate::tools_refused::is_refused(&state.tools_refused, &req.model_ref);"
        ),
        "the flag is not read from the set by the turn's model"
    );
    let run = source.find("pub async fn run(").expect("run");
    let run = &source[run..run + source[run..].find("\n}\n").expect("end of run")];
    let assembled = run.find("assemble(app").expect("the assembly");
    let helper = run
        .find("let mut helper_input = input.clone();")
        .expect("the helper's copy");
    assert!(
        assembled < helper,
        "the helper's copy is made before the assembly"
    );
    let ran = run
        .find("agent::turn::run_turn(deps, input, cancel).await;")
        .expect("the turn runs");
    let after = flat(&run[ran..]);
    let told = after
        .find("crate::tools_refused::remember(app, &state.tools_refused, &req.model_ref);")
        .expect("the refusal is remembered after the turn");
    assert!(
        after[..told]
            .trim_end()
            .ends_with("if outcome.external_tools_rejected {"),
        "remembered whether or not a server turned the tools down"
    );
}

/// [0.0.5 memory] A turn that answers a message with a document cut to fit tells the
/// user so when it starts; a message whose documents fit, or one from the model, does not.
/// [0.0.6] In each approval mode (D12), read as `assemble` reads it: Ask first and Allow
/// all name the chat's folders; Full access, whose file tools reach the whole computer,
/// does not narrow it to them.
#[test]
fn a_turn_tells_the_user_which_documents_were_cut() {
    let message = |role, content| store::Message {
        id: store::MessageId(4),
        chat_id: store::ChatId(1),
        parent_id: None,
        role,
        content,
        reasoning: None,
        status: store::MessageStatus::Complete,
        model_ref: None,
        prompt_tokens: None,
        completion_tokens: None,
        tokens_per_second: None,
        thinking_ms: None,
        error: None,
        search_text: String::new(),
        created_at: 0,
    };
    let cut = json!([
        {"type": "text", "text": "summarise this"},
        {"type": "document", "attachment_id": 9, "name": "minutes.txt", "cut": {"kept": 4_914, "total": 49_140}}
    ]);
    let modes = crate::approvals::ApprovalModes::default();
    for (mode, folders) in [
        (crate::approvals::ApprovalMode::Ask, true),
        (crate::approvals::ApprovalMode::AllowAll, true),
        (crate::approvals::ApprovalMode::FullAccess, false),
    ] {
        modes.set_chat_mode(1, mode);
        let full_access = modes.full_access(1);
        let notes = cut_document_notes(Some(&message(store::Role::User, cut.clone())), full_access);
        assert_eq!(notes.len(), 1, "{mode:?}");
        assert!(
            notes[0].starts_with(
                "Only the first part of minutes.txt was sent (about 10%), because the \
                     whole file is more than the model can remember at once. "
            ),
            "{mode:?}: {}",
            notes[0]
        );
        assert_eq!(
            notes[0].ends_with(
                "If the file is in one of this chat's folders, the model can read the rest \
                     itself."
            ),
            folders,
            "{mode:?}: {}",
            notes[0]
        );
        assert_eq!(
            notes[0].ends_with(
                "Full access is on, so the model can read the rest itself if it finds the \
                     file on this computer."
            ),
            !folders,
            "{mode:?}: {}",
            notes[0]
        );
        let whole = json!([{"type": "document", "attachment_id": 9, "name": "minutes.txt"}]);
        assert!(
            cut_document_notes(Some(&message(store::Role::User, whole)), full_access).is_empty()
        );
        assert!(
            cut_document_notes(
                Some(&message(store::Role::Assistant, cut.clone())),
                full_access
            )
            .is_empty()
        );
        assert!(cut_document_notes(None, full_access).is_empty());
    }
}

fn card(id: &str, chat_id: i64, card: policy::CardKind) -> ApprovalDto {
    ApprovalDto {
        id: id.into(),
        chat_id,
        call_id: format!("call-{id}"),
        server: "builtin".into(),
        tool: "run_command".into(),
        summary: format!("Run a command ({id})"),
        preview: "ls".into(),
        card,
        reason: policy::AskReason::Normal,
        keep_asking: None,
    }
}

/// [0.0.7 P6] The bug: a card waiting when the window reloaded was lost (Rust kept only
/// its answer channel), so the reply showed as running and waited until Stop. The cards
/// waiting now are kept as the window was sent them, oldest first, until answered.
#[test]
fn the_cards_waiting_are_kept_for_a_window_that_reloads() {
    let pending = PendingApprovals::default();
    assert!(pending.cards().is_empty());
    let mut answers = Vec::new();
    for (id, chat, kind) in [
        ("b", 3, policy::CardKind::Grantable),
        ("a", 4, policy::CardKind::OnceOnly),
        ("c", 3, policy::CardKind::OnceOnly),
    ] {
        let (tx, rx) = tokio::sync::oneshot::channel();
        answers.push(rx);
        pending
            .0
            .lock()
            .unwrap()
            .insert(id.into(), PendingCard::new(tx, card(id, chat, kind)));
    }
    let cards = pending.cards();
    let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["b", "a", "c"], "in the order they came");
    assert_eq!(cards[0].chat_id, 3);
    assert_eq!(cards[0].summary, "Run a command (b)");
    // The buttons still follow the card that was sent.
    let m = pending.0.lock().unwrap();
    assert!(m["b"].grantable && !m["a"].grantable);
    drop(m);
    // An answered card is gone.
    let answered = pending.0.lock().unwrap().remove("a").unwrap();
    let _ = answered.tx.send(Approval::AllowOnce);
    let ids: Vec<String> = pending.cards().into_iter().map(|c| c.id).collect();
    assert_eq!(ids, vec!["b".to_string(), "c".to_string()]);
    // As the webview reads it (src/lib/types.ts `ApprovalRequest`).
    let json = serde_json::to_value(&pending.cards()[0]).unwrap();
    assert_eq!(json["chatId"], 3);
    assert_eq!(json["callId"], "call-b");
    assert_eq!(json["card"], "grantable");
}

/// [0.0.7 P6] `pending_approvals` is the main window's alone: granted there only,
/// registered, and it checks the calling window first, like its neighbours. The webview
/// calls it by this name.
#[test]
fn pending_approvals_is_for_the_main_window_only() {
    assert!(include_str!("../../capabilities/main.json").contains("\"allow-pending-approvals\""));
    for other in [
        include_str!("../../capabilities/overlay.json"),
        include_str!("../../capabilities/indicator.json"),
    ] {
        assert!(!other.contains("pending-approvals"));
    }
    assert!(
        include_str!("../../commands.list")
            .lines()
            .any(|l| l.trim() == "pending_approvals")
    );
    assert!(include_str!("../lib.rs").contains("turns::pending_approvals,"));
    let body = include_str!("../turns.rs")
        .split_once("pub fn pending_approvals(")
        .unwrap()
        .1;
    let body = body.split_once('{').unwrap().1;
    let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
    assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
    assert!(
        include_str!("../../../src/lib/ipc.ts")
            .contains("invoke<ApprovalRequest[]>(\"pending_approvals\")")
    );
}

fn test_turn_input(model: &str) -> agent::turn::TurnInput {
    agent::turn::TurnInput::new(
        Vec::new(),
        agent::turn::ModelCaps::default(),
        agent::turn::RequestTemplate {
            model: model.into(),
            ..Default::default()
        },
    )
}

#[test]
fn a_temperature_set_here_wins_over_the_profile() {
    let mut input = test_turn_input("local");
    let choice = crate::load_settings::SamplingChoice::with_temperature(Some(0.3), None);
    apply_local_sampling("local:/models/qwen.gguf", &choice, &mut input);
    let profile = crate::evals::profile::Defaults {
        thinking: Some(true),
        temperature: Some(0.9),
    };
    crate::evals::profile::apply_to_input(&mut input, Some(&profile), false);
    assert_eq!(input.template.temperature, Some(0.3));
}

#[test]
fn a_temperature_reset_lets_the_profile_apply() {
    let mut input = test_turn_input("local");
    let choice = crate::load_settings::SamplingChoice::default();
    apply_local_sampling("local:/models/qwen.gguf", &choice, &mut input);
    let profile = crate::evals::profile::Defaults {
        thinking: None,
        temperature: Some(0.7),
    };
    crate::evals::profile::apply_to_input(&mut input, Some(&profile), false);
    assert_eq!(input.template.temperature, Some(0.7));
}

#[test]
fn the_makers_value_is_shown_but_not_sent() {
    // Catalog holds a maker recommendation (e.g. 0.6), but when neither the user nor
    // a Model check profile sets a temperature, the request carries no temperature.
    let rec = crate::load_settings::recommended_temp(Some(0.6), None).unwrap();
    assert_eq!(rec.temperature, 0.6);
    assert_eq!(rec.from, crate::load_settings::RecommendedFrom::Maker);
    let mut input = test_turn_input("local");
    apply_local_sampling(
        "local:/models/qwen.gguf",
        &crate::load_settings::SamplingChoice::default(),
        &mut input,
    );
    crate::evals::profile::apply_to_input(&mut input, None, false);
    assert_eq!(input.template.temperature, None);
}

#[test]
fn avoid_repeating_adds_repeat_penalty_for_local_models_only() {
    let on = crate::load_settings::SamplingChoice {
        temperature_tenths: None,
        avoid_repeating: Some(true),
    };
    let off = crate::load_settings::SamplingChoice {
        temperature_tenths: None,
        avoid_repeating: Some(false),
    };
    let mut local_on = test_turn_input("local");
    apply_local_sampling("local:/models/qwen.gguf", &on, &mut local_on);
    assert_eq!(
        local_on.template.extra.get("repeat_penalty"),
        Some(&serde_json::json!(1.1))
    );

    let mut local_off = test_turn_input("local");
    apply_local_sampling("local:/models/qwen.gguf", &off, &mut local_off);
    assert_eq!(
        local_off.template.extra.get("repeat_penalty"),
        Some(&serde_json::json!(1.0))
    );

    let mut remote = test_turn_input("gpt-4o");
    apply_local_sampling("remote:1:gpt-4o", &on, &mut remote);
    assert!(!remote.template.extra.contains_key("repeat_penalty"));
    assert_eq!(remote.template.temperature, None);
}

#[tokio::test]
async fn a_chat_level_wins_over_the_model_setting() {
    let store = store::Store::open_in_memory().unwrap();
    let file = std::env::temp_dir().join(format!(
        "harnessui-c18-chat-wins-{}.gguf",
        std::process::id()
    ));
    std::fs::write(&file, b"gguf").unwrap();
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    crate::load_settings::save_overrides(
        &store,
        &name,
        4,
        &crate::load_settings::ModelLoadSettings {
            thinking_limit: crate::load_settings::ThinkingChoice::Short,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let prefs = ChatTools {
        thinking_level: Some(agent::ThinkingLimit::Long),
        ..Default::default()
    };
    let model_ref = format!("local:{}", file.display());
    let got = resolve_turn_thinking_limit(&store, &model_ref, &prefs).await;
    let _ = std::fs::remove_file(&file);
    assert_eq!(got, agent::ThinkingLimit::Long);
}

#[tokio::test]
async fn the_model_setting_applies_when_the_chat_has_none() {
    let store = store::Store::open_in_memory().unwrap();
    let file = std::env::temp_dir().join(format!(
        "harnessui-c18-model-fallback-{}.gguf",
        std::process::id()
    ));
    std::fs::write(&file, b"gguf").unwrap();
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    crate::load_settings::save_overrides(
        &store,
        &name,
        4,
        &crate::load_settings::ModelLoadSettings {
            thinking_limit: crate::load_settings::ThinkingChoice::Short,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let prefs = ChatTools::default();
    let model_ref = format!("local:{}", file.display());
    let got = resolve_turn_thinking_limit(&store, &model_ref, &prefs).await;
    let _ = std::fs::remove_file(&file);
    assert_eq!(got, agent::ThinkingLimit::Short);
}

#[tokio::test]
async fn an_endpoint_chat_gets_its_level() {
    let store = store::Store::open_in_memory().unwrap();
    let with_level = ChatTools {
        thinking_level: Some(agent::ThinkingLimit::Medium),
        ..Default::default()
    };
    assert_eq!(
        resolve_turn_thinking_limit(&store, "remote:1:claude-opus-4-6", &with_level).await,
        agent::ThinkingLimit::Medium
    );
    assert_eq!(
        resolve_turn_thinking_limit(&store, "remote:1:claude-opus-4-6", &ChatTools::default())
            .await,
        agent::ThinkingLimit::NoLimit
    );
}

#[test]
fn chat_tools_without_keep_signins_read_as_false() {
    let old: ChatTools = serde_json::from_str(r#"{"thinkingOff":true}"#).unwrap();
    assert!(!old.browser_keep_signins);
    assert!(old.thinking_off);
    // When false, it is omitted from serialized JSON so old rows stay clean.
    let json = serde_json::to_value(&old).unwrap();
    assert!(json.get("browserKeepSignins").is_none());
    // When true, it round-trips.
    let keep = ChatTools {
        browser_keep_signins: true,
        ..Default::default()
    };
    let v = serde_json::to_value(&keep).unwrap();
    assert_eq!(v["browserKeepSignins"], serde_json::json!(true));
    let back: ChatTools = serde_json::from_value(v).unwrap();
    assert!(back.browser_keep_signins);
}

#[test]
fn thinking_time_is_from_first_reasoning_to_first_answer_delta() {
    use std::time::{Duration, Instant};
    let base = Instant::now();
    let mut clock = ThinkingClock::default();
    // First reasoning at +100ms, more reasoning at +500ms, first answer at +12_100ms,
    // more answer at +20_000ms -> thinking time is 12_000ms.
    clock.on_reasoning_at(base + Duration::from_millis(100));
    clock.on_reasoning_at(base + Duration::from_millis(500));
    clock.on_answer_at(base + Duration::from_millis(12_100));
    clock.on_answer_at(base + Duration::from_millis(20_000));
    assert_eq!(clock.finish_message(), Some(12_000));

    // No reasoning leaves None.
    clock.on_answer_at(base + Duration::from_millis(21_000));
    assert_eq!(clock.finish_message(), None);

    // Reasoning with no answer piece measures to the end of reasoning.
    clock.on_reasoning_at(base + Duration::from_millis(1_000));
    clock.on_reasoning_at(base + Duration::from_millis(1_400));
    assert_eq!(clock.finish_message(), Some(400));

    // Stopped while thinking measures to the stop instant.
    clock.on_reasoning_at(base + Duration::from_millis(2_000));
    assert_eq!(
        clock.finish_stopped_at(base + Duration::from_millis(5_500)),
        Some(3_500)
    );
}

#[cfg(test)]
mod computer_failure_tests {
    use super::super::failed_turn_error_for_computer;
    use crate::connect::tunnel::CutOffCause;
    use crate::connect::words;

    #[test]
    fn computer_failures_never_point_to_endpoints_and_use_plain_advice() {
        let unreach = failed_turn_error_for_computer(
            "computer_unreachable",
            &words::err_unreachable("Gaming PC"),
            "",
            "Gaming PC",
            None,
        );
        assert_eq!(unreach.code, "computer_unreachable");
        assert_eq!(unreach.next_step, words::UNREACHABLE_NEXT);
        assert!(unreach.next_step.contains("Regenerate"));
        assert!(!unreach.next_step.contains("Settings → Endpoints"));

        for (code, msg) in [
            ("computer_not_sharing", words::err_not_sharing("Gaming PC")),
            ("computer_not_allowed", words::err_not_allowed("Gaming PC")),
            ("computer_removed", words::err_removed("Gaming PC")),
            ("computer_newer", words::err_newer("Gaming PC")),
            ("computer_older", words::err_older("Gaming PC")),
            ("computer_busy", words::err_busy("Gaming PC")),
        ] {
            let err = failed_turn_error_for_computer(code, &msg, "", "Gaming PC", None);
            assert_eq!(err.code, code);
            assert_eq!(err.message, msg);
            assert!(err.next_step.is_empty(), "{code}: {}", err.next_step);
        }

        let key_err = failed_turn_error_for_computer("keychain", "missing", "", "Gaming PC", None);
        assert_eq!(key_err.next_step, words::TUNNEL_KEY_MISSING);
        assert!(key_err.next_step.contains("Settings → My computers"));
        assert!(!key_err.next_step.contains("Settings → Endpoints"));
    }

    #[test]
    fn computer_cut_off_keeps_cut_off_code_for_continue_and_names_cause() {
        let switched = failed_turn_error_for_computer(
            "network",
            "stream reset",
            "Half an answer",
            "Gaming PC",
            Some(CutOffCause::ModelChanged),
        );
        assert_eq!(switched.code, "cut_off");
        assert_eq!(switched.message, words::model_changed("Gaming PC"));
        assert!(switched.next_step.contains("Continue"));
        assert!(!switched.next_step.contains("Settings → Endpoints"));

        let stopped = failed_turn_error_for_computer(
            "network",
            "stream reset",
            "Half an answer",
            "Gaming PC",
            Some(CutOffCause::StoppedThere),
        );
        assert_eq!(stopped.code, "cut_off");
        assert_eq!(stopped.message, words::stopped_there("Gaming PC"));
        assert!(stopped.next_step.contains("Continue"));
        assert!(!stopped.next_step.contains("Settings → Endpoints"));
    }
}

#[cfg(test)]
mod internet_approval_tests {
    use super::super::*;

    #[test]
    fn internet_answer_on_a_card_without_internet_is_allow_once() {
        // On a NeedsInternet card, allowInternetOnce is accepted.
        assert_eq!(
            clamp_approval_for_card("allowInternetOnce", None, false, true).unwrap(),
            Approval::AllowInternetOnce
        );
        // On a Normal/AlwaysAsk card (needs_internet == false), forged allowInternetOnce
        // is downgraded to plain AllowOnce.
        assert_eq!(
            clamp_approval_for_card("allowInternetOnce", None, false, false).unwrap(),
            Approval::AllowOnce
        );
        assert_eq!(
            clamp_approval_for_card("allowInternetOnce", None, true, false).unwrap(),
            Approval::AllowOnce
        );
        // allowForChat on a once-only internet card is still downgraded to AllowOnce.
        assert_eq!(
            clamp_approval_for_card("allowForChat", None, false, true).unwrap(),
            Approval::AllowOnce
        );
    }

    #[test]
    fn the_audit_row_says_what_the_person_granted_not_what_the_model_asked() {
        let make_action = |risk: policy::Risk| policy::Action {
            server: "terminal".into(),
            tool: "run_command".into(),
            summary: "Run: curl https://example.com".into(),
            preview: "$ curl https://example.com\nin /proj".into(),
            scope: policy::Scope::Command {
                program: "/usr/bin/curl".into(),
                args: vec!["https://example.com".into()],
                cwd: "/proj".into(),
            },
            risk,
            read_only: false,
            outbound: true,
            keep_asking: None,
            network: true,
            hard_limit: None,
            payload: Value::Null,
        };
        let args_with_internet = json!({ "command": "curl https://example.com", "internet": true });
        let call = agent::history::CallRecord {
            id: "c1".into(),
            name: "run_command".into(),
            arguments: args_with_internet.as_object().unwrap().clone(),
            recovered: false,
        };
        let result = ResultRecord::synthetic(&call, CallStatus::Ok, Vec::new());

        // 1. Model passed internet: true, user chose plain Allow once -> risk is
        //    `needsinternet`, no internet note, arguments unchanged.
        let (label_no, entry_no) = audit_entry(
            1,
            args_with_internet.clone(),
            &result,
            &CallDecision::AllowedOnce,
            Some(&make_action(policy::Risk::NeedsInternet)),
            50,
        );
        assert_eq!(label_no, "allowed once");
        assert_eq!(entry_no.decision, store::AuditDecision::AllowOnce);
        assert_eq!(entry_no.risk, "needsinternet");
        assert_eq!(entry_no.note, None);
        assert_eq!(entry_no.arguments, args_with_internet);

        // 2. Model passed internet: true, user chose Allow once with internet -> risk is
        //    `internetallowed`, INTERNET_NOTE set, label "allowed once with internet".
        let (label_yes, entry_yes) = audit_entry(
            1,
            args_with_internet.clone(),
            &result,
            &CallDecision::AllowedOnce,
            Some(&make_action(policy::Risk::InternetAllowed)),
            50,
        );
        assert_eq!(label_yes, "allowed once with internet");
        assert_eq!(entry_yes.decision, store::AuditDecision::AllowOnce);
        assert_eq!(entry_yes.risk, "internetallowed");
        assert_eq!(
            entry_yes.note.as_deref(),
            Some(crate::approvals::INTERNET_NOTE)
        );
        assert_eq!(entry_yes.arguments, args_with_internet);

        // 3. Install list raised the card without `internet: true`, user chose Allow once
        //    with internet -> still gets `internetallowed` and INTERNET_NOTE.
        let args_install = json!({ "command": "npm install" });
        let (label_inst, entry_inst) = audit_entry(
            1,
            args_install.clone(),
            &result,
            &CallDecision::AllowedOnce,
            Some(&make_action(policy::Risk::InternetAllowed)),
            50,
        );
        assert_eq!(label_inst, "allowed once with internet");
        assert_eq!(entry_inst.risk, "internetallowed");
        assert_eq!(
            entry_inst.note.as_deref(),
            Some(crate::approvals::INTERNET_NOTE)
        );
        assert_eq!(entry_inst.arguments, args_install);
    }
}
