//! Rust half of the Connect Part 1 wire contract check (connect-p1.md 3.11, CN1.9).
//!
//! Verifies `src/components/connect/contract.json` against:
//! - all 17 commands in `commands.rs` (each guarded by `only_main_window` first, no logging),
//! - `src-tauri/commands.list`, `src-tauri/capabilities/main.json`, and `src-tauri/src/lib.rs`,
//! - all 3 event names,
//! - every enum variant and DTO JSON field shape,
//! - every numeric limit constant in `crates/connect/src/limits.rs`.

use serde_json::{Value, json};

use super::dto::*;

fn contract() -> Value {
    serde_json::from_str(include_str!(
        "../../../src/components/connect/contract.json"
    ))
    .expect("valid connect contract.json")
}

#[test]
fn every_connect_command_is_guarded_registered_listed_and_permitted() {
    let c = contract();
    let commands_obj = c["commands"].as_object().expect("commands object");
    assert_eq!(commands_obj.len(), 20);

    let cmd_src = include_str!("commands.rs");
    let handlers: Vec<&str> = cmd_src.split("#[tauri::command]").skip(1).collect();
    assert_eq!(handlers.len(), 20);
    for h in &handlers {
        let body = h.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(
            first, "crate::commands::only_main_window(window.label())?;",
            "command must check only_main_window first:\n{h}"
        );
        // No command may log its arguments (QR secrets / 6-digit codes).
        assert!(
            !h.contains("tracing::"),
            "command must not log arguments:\n{h}"
        );
        assert!(
            !h.contains("println!"),
            "command must not print arguments:\n{h}"
        );
    }

    let list = include_str!("../../commands.list");
    let caps = include_str!("../../capabilities/main.json");
    let lib_src = include_str!("../lib.rs");

    for name in commands_obj.keys() {
        assert!(
            cmd_src.contains(&format!("pub async fn {name}(")),
            "missing handler {name} in connect/commands.rs"
        );
        assert!(
            list.lines().any(|l| l.trim() == name),
            "missing {name} in src-tauri/commands.list"
        );
        let perm = format!("\"allow-{}\"", name.replace('_', "-"));
        assert!(
            caps.contains(&perm),
            "missing {perm} in src-tauri/capabilities/main.json"
        );
        assert!(
            lib_src.contains(&format!("connect::commands::{name}")),
            "missing connect::commands::{name} in lib.rs generate_handler!"
        );
    }
}

#[test]
fn connect_events_enums_and_limits_match_contract_json() {
    let c = contract();
    let events = c["events"].as_object().unwrap();
    assert_eq!(events.len(), 3);
    assert!(events.contains_key(EVENT_STATUS));
    assert!(events.contains_key(EVENT_PAIR_REQUEST));
    assert!(events.contains_key(EVENT_PAIR_RESULT));

    let check_enum = |key: &str, values: Vec<Value>| {
        let expected: Vec<Value> = c["enums"][key].as_array().unwrap().clone();
        assert_eq!(values, expected, "enum mismatch for {key}");
    };

    check_enum(
        "ConnectRelayKind",
        vec![
            serde_json::to_value(ConnectRelayKindDto::Off).unwrap(),
            serde_json::to_value(ConnectRelayKindDto::N0).unwrap(),
            serde_json::to_value(ConnectRelayKindDto::Own).unwrap(),
        ],
    );
    check_enum(
        "ConnectRelayRegion",
        vec![
            serde_json::to_value(ConnectRelayRegionDto::Use1).unwrap(),
            serde_json::to_value(ConnectRelayRegionDto::Usw1).unwrap(),
            serde_json::to_value(ConnectRelayRegionDto::Euc1).unwrap(),
            serde_json::to_value(ConnectRelayRegionDto::Aps1).unwrap(),
        ],
    );
    check_enum(
        "ConnectRelayState",
        vec![
            serde_json::to_value(ConnectRelayStateDto::Off).unwrap(),
            serde_json::to_value(ConnectRelayStateDto::Connecting).unwrap(),
            serde_json::to_value(ConnectRelayStateDto::Ready).unwrap(),
            serde_json::to_value(ConnectRelayStateDto::Failed).unwrap(),
        ],
    );
    check_enum(
        "ConnectRelayFailure",
        vec![
            serde_json::to_value(ConnectRelayFailureDto::RelayUnreachable).unwrap(),
            serde_json::to_value(ConnectRelayFailureDto::RelayRefused).unwrap(),
            serde_json::to_value(ConnectRelayFailureDto::RelayCertificate).unwrap(),
            serde_json::to_value(ConnectRelayFailureDto::RelayBadAddress).unwrap(),
        ],
    );
    check_enum(
        "ConnectRoute",
        vec![
            serde_json::to_value(ConnectRouteDto::Lan).unwrap(),
            serde_json::to_value(ConnectRouteDto::Direct).unwrap(),
            serde_json::to_value(ConnectRouteDto::Relay).unwrap(),
        ],
    );
    check_enum(
        "ConnectStateKind",
        vec![
            serde_json::to_value(ConnectStateKindDto::Off).unwrap(),
            serde_json::to_value(ConnectStateKindDto::Ready).unwrap(),
            serde_json::to_value(ConnectStateKindDto::Blocked).unwrap(),
        ],
    );
    check_enum(
        "ConnectBlockedReason",
        vec![
            serde_json::to_value(ConnectBlockedReasonDto::LocalNetwork).unwrap(),
            serde_json::to_value(ConnectBlockedReasonDto::PublicProfile).unwrap(),
            serde_json::to_value(ConnectBlockedReasonDto::Firewall).unwrap(),
        ],
    );
    check_enum(
        "ConnectLinkState",
        vec![
            serde_json::to_value(ConnectLinkStateDto::Off).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::Connecting).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::Connected).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::Unreachable).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::NotSharing).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::NotAllowed).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::Removed).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::Newer).unwrap(),
            serde_json::to_value(ConnectLinkStateDto::Older).unwrap(),
        ],
    );
    check_enum(
        "ConnectPairReason",
        vec![
            serde_json::to_value(ConnectPairReasonDto::Expired).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::Wrong).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::Used).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::Declined).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::TimedOut).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::TooManyTries).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::TooManyCodes).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::NotGenuine).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::Unreachable).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::NewerCode).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::TooManyComputers).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::Keychain).unwrap(),
            serde_json::to_value(ConnectPairReasonDto::RelayNeeded).unwrap(),
        ],
    );

    let limits = &c["limits"];
    assert_eq!(
        limits["maxPairedDevices"],
        json!(connect::limits::MAX_PAIRED_DEVICES)
    );
    assert_eq!(
        limits["maxDeviceNameChars"],
        json!(connect::limits::MAX_DEVICE_NAME_CHARS)
    );
    assert_eq!(
        limits["maxQrTextChars"],
        json!(connect::limits::QR_TEXT_MAX)
    );
    assert_eq!(limits["relayUrlMax"], json!(connect::limits::RELAY_URL_MAX));
    assert_eq!(
        limits["scanMaxWidth"],
        json!(connect::limits::SCAN_MAX_WIDTH)
    );
    assert_eq!(
        limits["scanMaxHeight"],
        json!(connect::limits::SCAN_MAX_HEIGHT)
    );
    assert_eq!(limits["scanMaxFps"], json!(connect::limits::SCAN_MAX_FPS));
    assert_eq!(
        limits["pairWindowSecs"],
        json!(connect::limits::PAIR_WINDOW_SECS)
    );
    assert_eq!(
        limits["defaultAutoStopMinutes"],
        json!(connect::limits::DEFAULT_AUTO_STOP_MINUTES)
    );
}

#[test]
fn connect_dto_json_shapes_match_camel_case_contract() {
    let status = ConnectStatusDto {
        sharing: true,
        name: "Gaming PC".into(),
        allow_remote_load: false,
        auto_stop_minutes: 1440,
        keep_awake: false,
        state: ConnectStateKindDto::Ready,
        blocked_reason: None,
        relay: ConnectRelayDto {
            kind: ConnectRelayKindDto::N0,
            region: Some(ConnectRelayRegionDto::Euc1),
            url: None,
            state: ConnectRelayStateDto::Ready,
            failure: None,
        },
        this_id: Some("b".repeat(64)),
        local_free_memory_bytes: Some(16 * 1024 * 1024 * 1024),
        devices: vec![DeviceDto {
            id: "a".repeat(64),
            name: "MacBook Air".into(),
            paired_at: "2026-12-15T00:00:00Z".into(),
            can_use_mine: true,
            i_use_theirs: false,
            lend_memory: false,
            borrow_memory: false,
            relay: Some("https://euc1-1.relay.n0.iroh.link".into()),
            link: DeviceLinkDto {
                state: ConnectLinkStateDto::Connected,
                route: Some(ConnectRouteDto::Lan),
                model: Some(ConnectLoadedModelDto {
                    name: "Qwen3 32B".into(),
                    ctx: 32768,
                }),
                loading: false,
                busy_here: false,
                queue: 1,
                can_load: Some(vec![ConnectLoadableModelDto {
                    key: "KEY123".into(),
                    name: "Qwen3 32B".into(),
                    size_gb: 19.2,
                }]),
                free_memory_bytes: Some(12 * 1024 * 1024 * 1024),
            },
        }],
        window: Some(PairWindowDto {
            qr: QrMatrixDto {
                size: 21,
                cells: "1".repeat(441),
            },
            text: "HUI1-ABCDEF".into(),
            code: "123 456".into(),
            expires_at: 1_900_000_000,
        }),
        using_now: vec![UsingNowDto {
            name: "MacBook Air".into(),
        }],
        first_notice_seen: true,
        relay_notice_seen: true,
    };
    let val = serde_json::to_value(&status).unwrap();
    assert_eq!(val["allowRemoteLoad"], json!(false));
    assert_eq!(val["autoStopMinutes"], json!(1440));
    assert_eq!(val["keepAwake"], json!(false));
    assert_eq!(val["firstNoticeSeen"], json!(true));
    assert_eq!(val["relayNoticeSeen"], json!(true));
    assert_eq!(val["thisId"], json!("b".repeat(64)));
    assert_eq!(
        val["localFreeMemoryBytes"],
        json!(16u64 * 1024 * 1024 * 1024)
    );
    assert_eq!(val["relay"]["kind"], json!("n0"));
    assert_eq!(val["relay"]["region"], json!("euc1"));
    assert_eq!(val["relay"]["state"], json!("ready"));
    assert_eq!(val["devices"][0]["pairedAt"], json!("2026-12-15T00:00:00Z"));
    assert_eq!(val["devices"][0]["canUseMine"], json!(true));
    assert_eq!(val["devices"][0]["iUseTheirs"], json!(false));
    assert_eq!(
        val["devices"][0]["relay"],
        json!("https://euc1-1.relay.n0.iroh.link")
    );
    assert_eq!(val["devices"][0]["link"]["busyHere"], json!(false));
    assert_eq!(
        val["devices"][0]["link"]["canLoad"][0]["sizeGb"],
        json!(19.2)
    );
    assert_eq!(
        val["devices"][0]["link"]["freeMemoryBytes"],
        json!(12u64 * 1024 * 1024 * 1024)
    );
    assert_eq!(val["window"]["text"], json!("HUI1-ABCDEF"));
    assert_eq!(val["window"]["expiresAt"], json!(1_900_000_000));
    assert_eq!(val["usingNow"][0]["name"], json!("MacBook Air"));
}
