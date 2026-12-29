//! The Tauri IPC commands for Connect: Part 1 (connect-p1.md 3.11, CN1.9) and 0.7.0's
//! `connect_list_engines` (CN3) and `connect_clear_rpc_cache` (CN4).
//!
//! Every command checks `crate::commands::only_main_window(window.label())?` first and never
//! logs its arguments (QR texts carry the pairing secret; codes are pairing secrets).

use std::sync::Arc;

use tauri::State;

use super::ConnectState;
use super::dto::{
    ConnectOptionsPatch, ConnectStatusDto, LoadOnResultDto, NearbyPairComputerDto, PairResultDto,
    PairWindowDto, ScanFrameResultDto,
};
use crate::error::{AppError, AppResult};

#[tauri::command]
pub async fn connect_status(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect.refresh_platform_profile().await;
    Ok(connect.status_dto().await)
}

#[tauri::command]
pub async fn set_connect_sharing(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    on: bool,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect.set_sharing(on).await
}

#[tauri::command]
pub async fn set_connect_name(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    name: String,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect.set_name(&name).await
}

#[tauri::command]
pub async fn set_connect_options(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    allow_remote_load: Option<bool>,
    auto_stop_minutes: Option<u32>,
    keep_awake: Option<bool>,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect
        .set_options(ConnectOptionsPatch {
            allow_remote_load,
            auto_stop_minutes,
            keep_awake,
        })
        .await
}

#[tauri::command]
pub async fn set_connect_relay(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    kind: String,
    region: Option<String>,
    url: Option<String>,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect
        .set_relay(&kind, region.as_deref(), url.as_deref())
        .await
}

#[tauri::command]
pub async fn connect_pair_open(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<PairWindowDto> {
    crate::commands::only_main_window(window.label())?;
    connect.open_pair_window().await
}

/// Ends pairing here. With `window_only`, just the code this computer shows: a dialog closed
/// before its code arrived cleans up late, when a newer one may be pairing as the guest.
#[tauri::command]
pub async fn connect_pair_cancel(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    window_only: Option<bool>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    if window_only == Some(true) {
        connect.cancel_pair_window().await;
    } else {
        connect.cancel_pairing().await;
    }
    Ok(())
}

#[tauri::command]
pub async fn connect_pair_answer(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    accept: bool,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    connect.answer_pair_request(accept);
    Ok(())
}

#[tauri::command]
pub async fn connect_pair_list_nearby(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<Vec<NearbyPairComputerDto>> {
    crate::commands::only_main_window(window.label())?;
    connect.list_nearby().await
}

#[tauri::command]
pub async fn connect_pair_with_code(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    id: String,
    code: String,
) -> AppResult<PairResultDto> {
    crate::commands::only_main_window(window.label())?;
    connect.pair_with_code(&id, &code).await
}

#[tauri::command]
pub async fn connect_pair_with_qr(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    text: String,
) -> AppResult<PairResultDto> {
    crate::commands::only_main_window(window.label())?;
    connect.pair_with_qr(&text).await
}

#[tauri::command]
pub async fn connect_scan_begin(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    connect.scan_gate().begin();
    Ok(())
}

/// Decodes one greyscale camera frame sent as raw IPC body: `u16 LE width`, `u16 LE height`,
/// then `width * height` greyscale bytes (at most 640×480).
#[tauri::command]
pub async fn connect_scan_frame(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    request: tauri::ipc::Request<'_>,
) -> AppResult<ScanFrameResultDto> {
    crate::commands::only_main_window(window.label())?;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(crate::error::AppError::bad_request(
            "Camera frame must be sent as raw bytes.",
        ));
    };
    connect.scan_gate().decode_raw(bytes)
}

#[tauri::command]
pub async fn connect_scan_end(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    connect.scan_gate().end();
    Ok(())
}

#[tauri::command]
pub async fn connect_remove(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    id: String,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect.remove_device(&id).await
}

#[tauri::command]
pub async fn connect_set_device_allowed(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    id: String,
    can_use_mine: Option<bool>,
    i_use_theirs: Option<bool>,
    lend_memory: Option<bool>,
    borrow_memory: Option<bool>,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect
        .set_device_allowed(&id, can_use_mine, i_use_theirs, lend_memory, borrow_memory)
        .await
}

#[tauri::command]
pub async fn connect_stop_now(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect.stop_now().await
}

#[tauri::command]
pub async fn connect_load_on(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    id: String,
    key: String,
) -> AppResult<LoadOnResultDto> {
    crate::commands::only_main_window(window.label())?;
    connect.load_on_computer(&id, key).await
}

/// 0.7.0 CN3: the voice models (names, ids and built-in voices) on paired computer `id`.
#[tauri::command]
pub async fn connect_list_engines(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
    id: String,
) -> AppResult<serde_json::Value> {
    crate::commands::only_main_window(window.label())?;
    connect.list_engines(&id).await
}

/// 0.7.0 CN4: empties the cache of model parts other computers sent to this one; returns the
/// bytes freed. Refused while a computer is using this computer's memory.
#[tauri::command]
pub async fn connect_clear_rpc_cache(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<u64> {
    crate::commands::only_main_window(window.label())?;
    if connect.lending_count().await > 0 {
        return Err(AppError::new(
            "connect_busy",
            "Another computer is using this computer's memory right now.",
            "Try again when it's done.",
            String::new(),
        ));
    }
    let Some(root) = super::memory::rpc_cache_root(&app) else {
        return Ok(0);
    };
    let dir = runtime::rpc_cache_dir(&root);
    tauri::async_runtime::spawn_blocking(move || runtime::clear_rpc_cache(&dir))
        .await
        .map_err(AppError::internal)?
        .map_err(AppError::internal)
}
