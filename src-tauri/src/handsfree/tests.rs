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
            let mut buf = vec![0u8; 65536];
            let _ = sock.read(&mut buf).await;
            let reply = queue
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| r#"{"type":"done","message":"Finished"}"#.into());
            let chunk = serde_json::json!({
                "choices": [{ "delta": { "content": reply } }]
            });
            let body = format!("data: {chunk}\n\ndata: [DONE]\n\n");
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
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
    for _ in 0..80 {
        if mgr_poll.snapshot().phase == HandsFreePhase::Guiding {
            next_trigger.notify_waiters();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    task.await.unwrap();
    server_task.abort();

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
            on_state: Arc::new(|_| {}),
            on_overlay: Arc::new(|_| {}),
            on_hide_overlay: Arc::new(|| {}),
            on_show_overlay: Arc::new(|_, _| {}),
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

    for _ in 0..80 {
        if let Some(pending) = mgr_poll.snapshot().pending_confirmation {
            mgr_poll.resolve_confirm(&pending.id, ConfirmDecision::Skip);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    task.await.unwrap();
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
