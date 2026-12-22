//! Session, pairing, removal, auto-stop, and remote-load audit rows under `my-computers`
//! (CN1.7b, CN1.13, CN1.14).
//!
//! Never records keys, pairing codes, QR secrets, file paths, or chat message text.

use connect::identity::DeviceId;
use connect::route::Route;
use serde_json::json;

use crate::share::proxy::AUDIT_SERVER_PEERS;

async fn write_completed(
    store: &store::Store,
    tool: &str,
    arguments: serde_json::Value,
    preview: String,
    decided_by: &str,
) {
    let entry = store::AuditEntry {
        ts: None,
        chat_id: None,
        server: AUDIT_SERVER_PEERS.into(),
        tool: tool.into(),
        arguments,
        preview,
        risk: "normal".into(),
        decision: store::AuditDecision::AllowedWithoutPrompt,
        decided_by: decided_by.into(),
        note: None,
        parent_audit_id: None,
        result: None,
    };
    if let Ok(id) = store.append_audit(entry).await {
        let _ = store.complete_audit(id, "ok".into(), None, Some(0)).await;
    }
}

/// Records a paired computer connecting to or disconnecting from this host.
pub async fn record_session(
    store: &store::Store,
    peer: DeviceId,
    name: &str,
    route: Route,
    connected: bool,
) {
    let tool = if connected { "connect" } else { "disconnect" };
    let verb = if connected {
        "connected"
    } else {
        "disconnected"
    };
    let preview = format!("{name} {verb} {}.", route.audit_phrase());
    write_completed(
        store,
        tool,
        json!({
            "computer": name,
            "device": peer.short_hex(),
            "route": route.as_str(),
        }),
        preview,
        "pairing",
    )
    .await;
}

/// Records a completed pairing on either computer (never logs codes, secrets, or keys).
pub async fn record_paired(store: &store::Store, peer: DeviceId, name: &str, role: &str) {
    let preview = format!("Paired with {name}.");
    write_completed(
        store,
        "pair",
        json!({
            "computer": name,
            "device": peer.short_hex(),
            "role": role,
        }),
        preview,
        "user",
    )
    .await;
}

/// Records removal of a paired computer.
pub async fn record_removed(store: &store::Store, peer_short: &str, name: &str) {
    let preview = format!("Removed paired computer {name}.");
    write_completed(
        store,
        "remove",
        json!({
            "computer": name,
            "device": peer_short,
        }),
        preview,
        "user",
    )
    .await;
}

/// Records that sharing switched off automatically after `minutes` without use.
pub async fn record_auto_stop(store: &store::Store, minutes: u32) {
    let preview = crate::connect::words::AUTO_STOPPED_NOTICE.to_owned();
    write_completed(
        store,
        "auto_stop",
        json!({ "autoStopMinutes": minutes }),
        preview,
        "auto-stop",
    )
    .await;
}

/// Records a remote model load request from a paired computer (OD-11d): names the guest and the
/// display name of the model, never any file path or load key.
pub async fn record_remote_load(
    store: &store::Store,
    peer: DeviceId,
    guest_name: &str,
    model_name: &str,
) {
    let preview = crate::connect::words::loaded_notice(guest_name, model_name);
    write_completed(
        store,
        "load",
        json!({
            "computer": guest_name,
            "device": peer.short_hex(),
            "model": model_name,
        }),
        preview,
        "pairing",
    )
    .await;
}

/// Records one ended memory-lending session (CN4): seconds and bytes only.
pub async fn record_lend_memory(
    store: &store::Store,
    report: &connect::rpc::RpcReport,
    name: &str,
) {
    let minutes = (report.seconds / 60.0).round() as u64;
    let preview = format!("{name} used this computer's memory for {minutes} min.");
    write_completed(
        store,
        "lend-memory",
        json!({
            "computer": name,
            "device": report.peer.short_hex(),
            "bytesIn": report.bytes_in,
            "bytesOut": report.bytes_out,
            "seconds": report.seconds.round() as u64,
        }),
        preview,
        "pairing",
    )
    .await;
}

/// Records one media job a paired computer ran here (CN3): the job kind, sizes, seconds and
/// outcome; never the text, the prompt or the audio.
pub async fn record_media_job(
    store: &store::Store,
    report: &connect::media::MediaReport,
    name: &str,
) {
    let outcome = match &report.outcome {
        connect::media::MediaOutcome::Done => "done".to_owned(),
        connect::media::MediaOutcome::Refused(code) => format!("refused: {code}"),
        connect::media::MediaOutcome::Failed(code) => format!("failed: {code}"),
        connect::media::MediaOutcome::Cancelled => "cancelled".to_owned(),
    };
    let preview = format!("{name} used this computer for {} ({outcome}).", report.tool);
    write_completed(
        store,
        report.tool,
        json!({
            "computer": name,
            "device": report.peer.short_hex(),
            "route": report.route.as_str(),
            "bytesIn": report.bytes_in,
            "bytesOut": report.bytes_out,
            "seconds": report.seconds.round() as u64,
            "outcome": outcome,
        }),
        preview,
        "pairing",
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use connect::identity::DeviceKey;

    #[tokio::test]
    async fn session_rows_never_hold_keys_codes_or_message_text() {
        let store = store::Store::open_in_memory().unwrap();
        let peer = DeviceKey::generate().device_id();
        let secret_key = "SUPER_SECRET_PAIR_KEY_BASE64";
        let secret_code = "482917";
        let secret_msg = "my private diary message";

        record_paired(&store, peer, "MacBook Air", "host").await;
        record_session(&store, peer, "MacBook Air", Route::Lan, true).await;
        record_remote_load(&store, peer, "MacBook Air", "Qwen3 32B").await;
        record_session(&store, peer, "MacBook Air", Route::Lan, false).await;
        record_auto_stop(&store, 1440).await;
        record_removed(&store, &peer.short_hex(), "MacBook Air").await;

        let rows = store
            .list_audit(store::AuditQuery {
                server: Some(AUDIT_SERVER_PEERS.into()),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(rows.len(), 6);
        for row in &rows {
            assert_eq!(row.server, AUDIT_SERVER_PEERS);
            let combined = format!(
                "{} {} {} {:?}",
                row.tool, row.arguments, row.preview, row.result_summary
            );
            assert!(!combined.contains(secret_key));
            assert!(!combined.contains(secret_code));
            assert!(!combined.contains(secret_msg));
            assert!(!combined.contains(&peer.to_hex()), "full device id leaked");
            assert!(!combined.contains('/'), "file path leaked: {combined}");
        }
        assert!(
            rows.iter()
                .any(|r| r.tool == "load" && r.arguments.to_string().contains("Qwen3 32B"))
        );
        assert!(rows.iter().any(|r| r.tool == "auto_stop"));
    }
}
