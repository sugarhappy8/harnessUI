//! The 17 Tauri IPC commands for Connect Part 1 (connect-p1.md 3.11, CN1.9).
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
use crate::error::AppResult;

#[tauri::command]
pub async fn connect_status(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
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

#[tauri::command]
pub async fn connect_pair_cancel(
    window: tauri::WebviewWindow,
    connect: State<'_, Arc<ConnectState>>,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    connect.cancel_pair_window().await;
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
) -> AppResult<ConnectStatusDto> {
    crate::commands::only_main_window(window.label())?;
    connect
        .set_device_allowed(&id, can_use_mine, i_use_theirs)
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
