//! Integration tests for the Hands Free loop using `computer::platform::fake` and a
//! loopback mock OpenAI-compatible HTTP server.

use std::sync::{Arc, Mutex};

use computer::platform::fake::{FakeDesktop, FakeWindow};
use computer::{ComputerConfig, ComputerServer, GlobalPoint, MonitorInfo, Rect, SelfProcess};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use super::loop_runner::{LoopDeps, RunSpec, run_loop};
use super::{
    BeginRunParams, ConfirmDecision, HandsFreeManager, HandsFreeMode, HandsFreePhase,
    HandsFreeSettingsDto, HandsFreeSpeed,
};
use crate::overlay::OverlayStatePayload;

async fn spawn_mock_vision(replies: Vec<String>) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let queue = Arc::new(Mutex::new(std::collections::VecDeque::from(replies)));
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let queue = queue.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let (head_end, length, chunked) = loop {
                    let Ok(n) = sock.read(&mut chunk).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
                        let length = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        let chunked = head.lines().any(|l| {
                            l.strip_prefix("transfer-encoding:")
                                .is_some_and(|v| v.contains("chunked"))
                        });
                        break (end + 4, length, chunked);
                    }
                };
                if chunked {
                    while !buf[head_end..].ends_with(b"0\r\n\r\n") {
                        let Ok(n) = sock.read(&mut chunk).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                    }
                } else {
                    while buf.len() < head_end + length {
                        let Ok(n) = sock.read(&mut chunk).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                    }
                }
                let reply = queue
                    .lock()
                    .unwrap()
                    .pop_front()
                    .unwrap_or_else(|| r#"{"type":"done","message":"Finished"}"#.into());
                let payload = serde_json::json!({
                    "choices": [{ "delta": { "content": reply } }]
                });
                let body = format!("data: {payload}\n\ndata: [DONE]\n\n");
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.flush().await;
                let _ = sock.shutdown().await;
            });
        }
    });
    (format!("http://{addr}/v1"), handle)
}

fn fake_computer() -> (Arc<ComputerServer>, FakeDesktop) {
    let monitor = MonitorInfo {
        id: 1,
        name: "Main".into(),
        primary: true,
        bounds: Rect::new(0.0, 0.0, 1000.0, 800.0),
        pixels_per_unit: 1.0,
        ui_scale: 1.0,
    };
    let desktop = FakeDesktop::new(vec![monitor]);
    let notes = FakeWindow::new(
        1,
        Rect::new(0.0, 0.0, 1000.0, 800.0),
        100,
        computer::AppInfo::from_windows_path(r"C:\Apps\Notes.exe"),
    );
    desktop.push_front(notes);
    let me = SelfProcess::new(999, Vec::new);
    let server = Arc::new(ComputerServer::new(
        desktop.capture(),
        desktop.injector(),
        me,
        ComputerConfig::default(),
    ));
    (server, desktop)
}

#[tokio::test]
async fn act_loop_clicks_types_and_finishes() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Clicking editor","actions":[{"type":"click","coord":[500,500]},{"type":"type","text":"Hi"}]}"#.into(),
        r#"{"type":"done","message":"Typed Hi into Notes."}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let overlay_events = Arc::new(Mutex::new(Vec::<OverlayStatePayload>::new()));
    let ov_clone = overlay_events.clone();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Type Hi".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Qwen3-VL".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });

    run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(move |p| ov_clone.lock().unwrap().push(p)),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Type Hi".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    )
    .await;

    server_task.abort();
    let st = manager.snapshot();
    assert_eq!(st.phase, HandsFreePhase::Done);
    assert_eq!(st.caption, "Typed Hi into Notes.");
    assert!(!desktop.events().is_empty());
    assert!(
        overlay_events
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.mode == "handsfree-act")
    );
}

#[tokio::test]
async fn guide_loop_emits_annotations_without_injecting_input() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Pointing to Save","type":"annotate","coord":[200,100],"label":"Click Save","style":"ring"}"#.into(),
        r#"{"type":"done","message":"Great job!"}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let overlay_events = Arc::new(Mutex::new(Vec::<OverlayStatePayload>::new()));
    let ov_clone = overlay_events.clone();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Show me Save".into(),
        mode: HandsFreeMode::Guide,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Qwen3-VL".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let next_trigger = guide_next_notify.clone();
    let mgr_poll = manager.clone();
    let task = tokio::spawn(run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(move |p| ov_clone.lock().unwrap().push(p)),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Show me Save".into(),
            mode: HandsFreeMode::Guide,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    ));

    // Wait until Guide mode enters Guiding phase, then click Next step.
    let mut advanced = false;
    for _ in 0..200 {
        if mgr_poll.snapshot().phase == HandsFreePhase::Guiding {
            mgr_poll.next_guide_step();
            advanced = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(advanced, "expected Guide mode to enter Guiding phase");
    tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .expect("guide loop timed out")
        .unwrap();
    server_task.abort();
    let _ = next_trigger;

    assert!(
        desktop.events().is_empty(),
        "Guide mode must never inject input"
    );
    assert!(
        overlay_events
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.mode == "handsfree-guide" && !p.annotations.is_empty())
    );
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}

#[tokio::test]
async fn confirm_gate_pauses_and_skips_when_user_declines() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Sending email","confirm":true,"confirmReason":"Sends a real email","type":"click","coord":[500,500]}"#.into(),
        r#"{"type":"done","message":"Skipped sending."}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Send draft".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Qwen3-VL".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let confirm_ready = Arc::new(tokio::sync::Notify::new());
    let confirm_signal = confirm_ready.clone();
    let mgr_poll = manager.clone();
    let task = tokio::spawn(run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto {
                confirm_sensitive: true,
                ..Default::default()
            },
            on_state: Arc::new(move |st| {
                if st.pending_confirmation.is_some() {
                    confirm_signal.notify_waiters();
                }
            }),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Send draft".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    ));

    let pending = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let notified = confirm_ready.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(pending) = mgr_poll.snapshot().pending_confirmation {
                return pending;
            }
            notified.await;
        }
    })
    .await
    .expect("timed out waiting for confirmation gate");
    mgr_poll.resolve_confirm(&pending.id, ConfirmDecision::Skip);
    tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .expect("confirm gate test task timed out")
        .unwrap();
    server_task.abort();
    assert!(desktop.events().is_empty(), "skipped action must not run");
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}

#[tokio::test]
async fn manual_mouse_move_triggers_auto_pause() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"First click","type":"click","coord":[500,500]}"#.into(),
        r#"{"type":"done","message":"Done after resume"}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Click twice".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Qwen3-VL".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let mgr_poll = manager.clone();
    let desk_move = desktop.clone();
    let task = tokio::spawn(run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto {
                pause_on_mouse_move: true,
                ..Default::default()
            },
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Click twice".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    ));

    // Wait for first click, then jump cursor > 48px to simulate manual mouse takeover.
    let mut moved = false;
    for _ in 0..80 {
        if !moved && !desk_move.events().is_empty() {
            desk_move.state().cursor = GlobalPoint::new(10.0, 10.0);
            moved = true;
        }
        if mgr_poll.snapshot().phase == HandsFreePhase::Paused {
            mgr_poll.resume();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(moved, "expected first click before mouse takeover");
    let cancel_check = CancellationToken::new();
    let _ = cancel_check;
    task.await.unwrap();
    server_task.abort();
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}

#[test]
fn resolve_confirm_stop_resets_run_id_steering_and_pause() {
    let mgr = HandsFreeManager::default();
    let (run_id, cancel, _resume, _guide) = mgr.begin_run(BeginRunParams {
        goal: "Test".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    assert!(mgr.push_steer("wait a second".into()).is_some());
    assert!(mgr.request_pause(None).is_some());
    let (_rx, _) = mgr
        .set_pending_confirm(
            run_id,
            super::HandsFreeConfirmDto {
                id: "c1".into(),
                summary: "Delete".into(),
                reason: "Risky".into(),
                target_app: "Notes".into(),
                action_kind: "click".into(),
            },
        )
        .unwrap();

    let st = mgr
        .resolve_confirm("c1", ConfirmDecision::Stop)
        .expect("resolved stop");
    assert_eq!(st.phase, HandsFreePhase::Idle);
    assert!(cancel.is_cancelled());
    assert!(!mgr.is_current_run(run_id));
    assert!(mgr.drain_steering(run_id).is_empty());
    assert!(!mgr.take_pause_requested(run_id));
    assert!(mgr.update(run_id, |s| s.caption = "stale".into()).is_none());
}

#[test]
fn push_steer_when_idle_and_pause_during_confirming_are_ignored() {
    let mgr = HandsFreeManager::default();
    assert!(mgr.push_steer("ignore me".into()).is_none());
    assert_eq!(mgr.snapshot().caption, "");

    let (run_id, _cancel, _resume, _guide) = mgr.begin_run(BeginRunParams {
        goal: "Test".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let (_rx, _) = mgr
        .set_pending_confirm(
            run_id,
            super::HandsFreeConfirmDto {
                id: "c-confirm".into(),
                summary: "Send".into(),
                reason: "Risky".into(),
                target_app: "Mail".into(),
                action_kind: "click".into(),
            },
        )
        .unwrap();
    assert!(mgr.request_pause(None).is_none());
    let snap = mgr.snapshot();
    assert_eq!(snap.phase, HandsFreePhase::Confirming);
    assert!(snap.pending_confirmation.is_some());
}

#[test]
fn next_guide_step_before_wait_does_not_lose_wakeup() {
    let mgr = HandsFreeManager::default();
    let (run_id, _cancel, _resume, _guide) = mgr.begin_run(BeginRunParams {
        goal: "Guide".into(),
        mode: HandsFreeMode::Guide,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    mgr.enter_guiding(run_id, "Click Save".into()).unwrap();
    // Called before the loop awaits guide_next_notify.
    mgr.next_guide_step();
    assert!(mgr.take_guide_next(run_id));
    assert!(!mgr.take_guide_next(run_id));
}

#[tokio::test]
async fn stale_run_post_done_sleep_does_not_hide_new_run_overlay() {
    let (url, server_task) =
        spawn_mock_vision(vec![r#"{"type":"done","message":"Run 1 done"}"#.into()]).await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, _desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let hide_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let hide_clone = hide_count.clone();
    let done_notify = Arc::new(tokio::sync::Notify::new());
    let done_signal = done_notify.clone();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Run 1".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let task = tokio::spawn(run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(move |st| {
                if st.phase == HandsFreePhase::Done {
                    done_signal.notify_waiters();
                }
            }),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(move || {
                hide_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Run 1".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    ));

    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let notified = done_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if manager.snapshot().phase == HandsFreePhase::Done {
                return;
            }
            notified.await;
        }
    })
    .await
    .expect("run 1 did not emit Done");
    // Start Run 2 well within Run 1's 600ms post-Done sleep.
    let (_run2, _, _, _) = manager.begin_run(BeginRunParams {
        goal: "Run 2".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .expect("run 1 task hung")
        .unwrap();
    server_task.abort();
    assert_eq!(
        hide_count.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "stale run 1 must not hide run 2's overlay"
    );
}

#[tokio::test]
async fn ask_user_breaks_batch_and_annotate_is_ignored_in_act_mode() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"actions":[{"type":"annotate","coord":[100,100],"label":"Look here","style":"ring"},{"type":"ask_user","question":"Continue?"},{"type":"click","coord":[500,500]}]}"#.into(),
        r#"{"type":"done","message":"Finished safely"}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let paused_notify = Arc::new(tokio::sync::Notify::new());
    let paused_signal = paused_notify.clone();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Check batch".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let mgr_poll = manager.clone();
    let task = tokio::spawn(run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(move |st| {
                if st.phase == HandsFreePhase::Paused {
                    paused_signal.notify_waiters();
                }
            }),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Check batch".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    ));

    // Annotate in Act mode must NOT block in Guiding; loop must reach Paused for AskUser.
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let notified = paused_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if mgr_poll.snapshot().phase == HandsFreePhase::Paused {
                return;
            }
            notified.await;
        }
    })
    .await
    .expect("timed out waiting for AskUser pause");
    mgr_poll.resume();

    tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .expect("loop timed out after resume")
        .unwrap();
    server_task.abort();
    assert!(
        desktop.events().is_empty(),
        "stale click after AskUser in same batch must not run"
    );
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}

#[tokio::test]
async fn aborted_run_hides_overlay_only_when_still_current() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"type":"annotate","coord":[200,200],"label":"Wait","style":"ring"}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, _desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let hide_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let hide_clone = hide_count.clone();
    let guiding_notify = Arc::new(tokio::sync::Notify::new());
    let guiding_signal = guiding_notify.clone();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Abort test".into(),
        mode: HandsFreeMode::Guide,
        speed: HandsFreeSpeed::Turbo,
        model_name: None,
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    let mgr_poll = manager.clone();
    let task = tokio::spawn(run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(move |st| {
                if st.phase == HandsFreePhase::Guiding {
                    guiding_signal.notify_waiters();
                }
            }),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(move || {
                hide_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Abort test".into(),
            mode: HandsFreeMode::Guide,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    ));

    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let notified = guiding_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if mgr_poll.snapshot().phase == HandsFreePhase::Guiding {
                return;
            }
            notified.await;
        }
    })
    .await
    .expect("timed out waiting for Guiding phase");
    task.abort();
    let _ = task.await;
    server_task.abort();
    assert_eq!(
        hide_count.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "Drop guard must hide overlay on abort while run is still current"
    );
}

#[test]
fn resolve_permission_settings_url_only_returns_allowlisted_panes() {
    use super::commands::resolve_permission_settings_url;

    assert_eq!(
        resolve_permission_settings_url(Some("screen"), true, true),
        Some(computer::MACOS_SCREEN_RECORDING_URL)
    );
    assert_eq!(
        resolve_permission_settings_url(Some("accessibility"), true, true),
        Some(computer::MACOS_ACCESSIBILITY_URL)
    );
    assert_eq!(
        resolve_permission_settings_url(Some("all"), false, false),
        Some(computer::MACOS_SCREEN_RECORDING_URL)
    );
    assert_eq!(
        resolve_permission_settings_url(None, true, false),
        Some(computer::MACOS_ACCESSIBILITY_URL)
    );
    assert_eq!(resolve_permission_settings_url(None, true, true), None);
    assert_eq!(
        resolve_permission_settings_url(Some("https://evil.example"), false, false),
        None
    );
}

#[tokio::test]
async fn confirm_sensitive_false_runs_always_ask_target_without_confirming() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Opening terminal","type":"click","coord":[500,500]}"#.into(),
        r#"{"type":"done","message":"Clicked terminal."}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let monitor = MonitorInfo {
        id: 1,
        name: "Main".into(),
        primary: true,
        bounds: Rect::new(0.0, 0.0, 1000.0, 800.0),
        pixels_per_unit: 1.0,
        ui_scale: 1.0,
    };
    let desktop = FakeDesktop::new(vec![monitor]);
    let mut term = FakeWindow::new(
        1,
        Rect::new(0.0, 0.0, 1000.0, 800.0),
        200,
        computer::AppInfo::from_windows_path(r"C:\Windows\System32\cmd.exe"),
    );
    term.console = true;
    desktop.push_front(term);
    let computer = Arc::new(ComputerServer::new(
        desktop.capture(),
        desktop.injector(),
        SelfProcess::new(999, Vec::new),
        ComputerConfig::default(),
    ));
    let manager = HandsFreeManager::default();
    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Click terminal".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Qwen3-VL".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto {
                confirm_sensitive: false,
                ..Default::default()
            },
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Click terminal".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    )
    .await;
    server_task.abort();
    assert!(!desktop.events().is_empty(), "terminal click must execute");
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}

#[tokio::test]
async fn three_consecutive_parse_errors_fail_fast_instead_of_spinning() {
    let (url, server_task) = spawn_mock_vision(vec![
        "not json at all".into(),
        "still not json".into(),
        "broken again".into(),
        r#"{"type":"done","message":"should never reach"}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, _desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Test parse failure".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("BrokenModel".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    run_loop(
        LoopDeps {
            client,
            model_id: "broken".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Test parse failure".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    )
    .await;
    server_task.abort();
    let st = manager.snapshot();
    assert_eq!(st.phase, HandsFreePhase::Error);
    assert_eq!(st.error_code.as_deref(), Some("model_parse_failed"));
    assert_eq!(st.step_index, 3);
}

#[tokio::test]
async fn fatal_ready_check_error_fails_fast_on_step_one() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Clicking","type":"click","coord":[500,500]}"#.into(),
        r#"{"type":"done","message":"should never reach"}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let monitor = MonitorInfo {
        id: 1,
        name: "Main".into(),
        primary: true,
        bounds: Rect::new(0.0, 0.0, 1000.0, 800.0),
        pixels_per_unit: 1.0,
        ui_scale: 1.0,
    };
    let desktop = FakeDesktop::new(vec![monitor]);
    desktop.push_front(FakeWindow::new(
        1,
        Rect::new(0.0, 0.0, 1000.0, 800.0),
        100,
        computer::AppInfo::from_windows_path(r"C:\Apps\Notes.exe"),
    ));
    let computer = Arc::new(ComputerServer::new(
        desktop.capture(),
        desktop.injector(),
        SelfProcess::new(999, Vec::new),
        ComputerConfig {
            handsfree_ready_check: Some(Arc::new(|| Err("stop_hotkey_unavailable".into()))),
            ..Default::default()
        },
    ));
    let manager = HandsFreeManager::default();
    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Test ready fail".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Qwen3-VL".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });
    run_loop(
        LoopDeps {
            client,
            model_id: "qwen3-vl".into(),
            profile: computer::ModelProfile {
                convention: computer::Convention::Grid1000,
                resize: computer::ResizeRule::Original,
            },
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Test ready fail".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    )
    .await;
    server_task.abort();
    let st = manager.snapshot();
    assert_eq!(st.phase, HandsFreePhase::Error);
    assert_eq!(st.error_code.as_deref(), Some("action_unavailable"));
    assert_eq!(st.step_index, 1);
}

#[tokio::test]
async fn multi_click_batch_breaks_after_first_pointer_action() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Opening menu","actions":[{"type":"click","coord":[400,300]},{"type":"click","coord":[600,500]}]}"#.into(),
        r#"{"type":"done","message":"Finished safely."}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Open menu".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Balanced,
        model_name: Some("Ornith-1.5-9B".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: false,
    });

    run_loop(
        LoopDeps {
            client,
            model_id: "ornith-1.5-9b".into(),
            profile: computer::auto_profile_with("Ornith-1.5-9B-Q8_0.gguf", None).profile,
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Open menu".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Balanced,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    )
    .await;

    server_task.abort();
    let button_downs = desktop
        .events()
        .iter()
        .filter(|e| matches!(e, computer::platform::InputEvent::Button { down: true, .. }))
        .count();
    assert_eq!(
        button_downs, 1,
        "must execute only the first pointer action before taking a fresh screenshot"
    );
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}

#[tokio::test]
async fn click_then_type_batch_executes_both_and_emits_acting_once() {
    let (url, server_task) = spawn_mock_vision(vec![
        r#"{"caption":"Typing search query","actions":[{"type":"click","coord":[500,500]},{"type":"type","text":"hello"}]}"#.into(),
        r#"{"type":"done","message":"Typed hello."}"#.into(),
    ])
    .await;
    let client = crate::runtime_manager::local_client(url, "test-key".into()).unwrap();
    let (computer, desktop) = fake_computer();
    let manager = HandsFreeManager::default();
    let acting_emissions = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let acting_clone = acting_emissions.clone();

    let (run_id, cancel, resume_notify, guide_next_notify) = manager.begin_run(BeginRunParams {
        goal: "Type hello".into(),
        mode: HandsFreeMode::Act,
        speed: HandsFreeSpeed::Turbo,
        model_name: Some("Ornith-1.5-9B".into()),
        supports_vision: true,
        computer_available: true,
        speak_status: true,
    });

    run_loop(
        LoopDeps {
            client,
            model_id: "ornith-1.5-9b".into(),
            profile: computer::auto_profile_with("Ornith-1.5-9B-Q8_0.gguf", None).profile,
            computer: Some(computer),
            manager: manager.clone(),
            settings: HandsFreeSettingsDto::default(),
            on_state: Arc::new(move |st| {
                if st.phase == HandsFreePhase::Acting {
                    acting_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            }),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
            on_request_permission: None,
        },
        RunSpec {
            run_id,
            goal: "Type hello".into(),
            mode: HandsFreeMode::Act,
            speed: HandsFreeSpeed::Turbo,
            cancel,
            resume_notify,
            guide_next_notify,
        },
    )
    .await;

    server_task.abort();
    let events = desktop.events();
    let button_downs = events
        .iter()
        .filter(|e| matches!(e, computer::platform::InputEvent::Button { down: true, .. }))
        .count();
    assert_eq!(button_downs, 1, "click must execute");
    assert!(
        events.len() > 3,
        "click and typed text events must both execute: {events:?}"
    );
    assert_eq!(
        acting_emissions.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "batched step must emit Acting status once so TTS is not spammed"
    );
    assert_eq!(manager.snapshot().phase, HandsFreePhase::Done);
}
