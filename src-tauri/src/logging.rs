//! Local log files (ARCHITECTURE.md 15). Nothing is sent anywhere. Logs never
//! contain message text, API keys or file contents; commands log what happened,
//! not what was said.

use std::sync::OnceLock;

use tauri::{AppHandle, Manager};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::error::{AppError, AppResult};

/// Keeps the background log writer alive for the life of the process.
static GUARD: OnceLock<tracing_appender::non_blocking::WorkerGuard> = OnceLock::new();

/// Number of daily log files kept.
const KEEP_FILES: usize = 7;

pub fn init(app: &AppHandle) {
    let filter = if cfg!(debug_assertions) {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
    } else {
        EnvFilter::new("info")
    };
    // process-wrap records the whole Command, environment included (the llama-server
    // key, MCP secrets), in debug-level spans. Never let those through.
    let filter = match "process_wrap=info".parse() {
        Ok(directive) => filter.add_directive(directive),
        Err(_) => filter,
    };
    // rmcp logs transport errors whose text can hold the request URL after secret
    // placeholders were resolved (query-string keys). The host reports failures itself.
    let filter = match "rmcp=off".parse() {
        Ok(directive) => filter.add_directive(directive),
        Err(_) => filter,
    };
    let file_layer = app.path().app_log_dir().ok().and_then(|dir| {
        std::fs::create_dir_all(&dir).ok()?;
        let appender = tracing_appender::rolling::Builder::new()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("app")
            .filename_suffix("log")
            .max_log_files(KEEP_FILES)
            .build(&dir)
            .ok()?;
        let (writer, guard) = tracing_appender::non_blocking(appender);
        let _ = GUARD.set(guard);
        Some(
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(writer),
        )
    });
    let stderr_layer = cfg!(debug_assertions)
        .then(|| tracing_subscriber::fmt::layer().with_writer(std::io::stderr));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init();
}

/// Opens the folder that holds the app's logs, diagnostics reports and tool server logs
/// in the file manager (ARCHITECTURE.md 12).
#[tauri::command]
pub async fn open_logs_folder(app: AppHandle) -> AppResult<()> {
    open_logs_dir(&app)
}

/// 0.5.0 A1.2: the body of [`open_logs_folder`], also used by the start-up box
/// (startup_failure.rs), which appears before any window exists.
pub fn open_logs_dir(app: &AppHandle) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let dir = app
        .path()
        .app_log_dir()
        .map_err(|e| AppError::internal(e.to_string()))?;
    std::fs::create_dir_all(&dir).map_err(AppError::internal)?;
    app.opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|e| AppError::internal(e.to_string()))
}
