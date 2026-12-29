//! Local log files (ARCHITECTURE.md 15). Nothing is sent anywhere. Logs never
//! contain message text, API keys or file contents; commands log what happened,
//! not what was said.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::error::{AppError, AppResult};

/// Keeps the background log writer alive for the life of the process.
static GUARD: OnceLock<tracing_appender::non_blocking::WorkerGuard> = OnceLock::new();

/// Number of daily log files kept.
const KEEP_FILES: usize = 7;

/// Maximum bytes in `crash.log` before it is truncated on the next panic.
const MAX_CRASH_LOG_BYTES: u64 = 1024 * 1024;
/// Maximum characters kept from a scrubbed panic message.
const MAX_PANIC_MSG_CHARS: usize = 300;
const CRASH_MARKER_FILE: &str = "last-crash";
const CRASH_LOG_FILE: &str = "crash.log";

/// Marker written synchronously by the panic hook and cleared on clean exit (0.6.5 A1.6).
/// Never holds the panic message or any path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashMarker {
    pub at: String,
    pub version: String,
}

/// Managed state holding the crash marker taken from the previous run (consumed once).
#[derive(Default)]
pub struct PreviousCrash(Mutex<Option<CrashMarker>>);

impl PreviousCrash {
    pub fn new(marker: Option<CrashMarker>) -> Self {
        Self(Mutex::new(marker))
    }

    pub fn take(&self) -> Option<CrashMarker> {
        self.0.lock().ok().and_then(|mut g| g.take())
    }
}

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

/// Reads and removes `<data>/last-crash` if present (0.6.5 A1.6).
pub fn take_previous_crash(data_dir: &Path) -> Option<CrashMarker> {
    let path = data_dir.join(CRASH_MARKER_FILE);
    let bytes = std::fs::read(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    serde_json::from_slice(&bytes).ok()
}

/// Removes `<data>/last-crash` on clean exit so a caught panic leaves no notice.
pub fn clear_crash_marker(data_dir: &Path) {
    let _ = std::fs::remove_file(data_dir.join(CRASH_MARKER_FILE));
}

struct ScrubPatterns {
    url: Regex,
    win_path: Regex,
    unc_path: Regex,
    home_path: Regex,
    posix_path: Regex,
    prefixed_key: Regex,
    long_token: Regex,
    quoted_double: Regex,
    quoted_single: Regex,
    quoted_tick: Regex,
}

fn scrub_patterns() -> &'static ScrubPatterns {
    static PATTERNS: OnceLock<ScrubPatterns> = OnceLock::new();
    // What a path goes on with. Its folders, each up to the next separator: a word, or words
    // with spaces between them ("John Smith\", but not past a colon). Then the last name, up to
    // the next space, or with up to four more words when they end in a file extension.
    const REST: &str = concat!(
        r#"(?:(?:[^\s\\/'"`<>|]+|[^\s\\/'"`<>|:]+(?: +[^\s\\/'"`<>|:]+)* *)[\\/]+)*"#,
        r#"(?:[^\s\\/'"`<>|:]+(?: +[^\s\\/'"`<>|:]+){0,4}\.[A-Za-z0-9]{1,8}\b)?[^\s'"`<>|]*"#,
    );
    let path = |start: &str| Regex::new(&format!("{start}{REST}")).unwrap();
    PATTERNS.get_or_init(|| ScrubPatterns {
        url: Regex::new(r"(?i)\b[a-z][a-z0-9+.-]*://\S+").unwrap(),
        win_path: path(r"\b[A-Za-z]:[\\/]+"),
        unc_path: path(r#"\\\\+[^\s\\'"`<>|]"#),
        home_path: path(r"~[\\/]+"),
        posix_path: path(r#"(^|[\s'"`(=:,])/[^\s/'"`<>|]+/+"#),
        prefixed_key: Regex::new(
            r"(?i)\b(?:sk|pk|rk|hf|ghp|gho|ghs|github_pat|xox[a-z])[-_][A-Za-z0-9_-]{6,}",
        )
        .unwrap(),
        long_token: Regex::new(r"\b[A-Za-z0-9_-]{32,}\b").unwrap(),
        quoted_double: Regex::new(r#""[^"]{40,}""#).unwrap(),
        quoted_single: Regex::new(r"'[^']{40,}'").unwrap(),
        quoted_tick: Regex::new(r"`[^`]{40,}`").unwrap(),
    })
}

/// Scrubs URLs, file paths, key-shaped tokens, and long quoted strings from panic text
/// (Rust mirror of `src/lib/crash.ts`), cutting the result to 300 characters.
pub fn scrub_panic_text(text: &str) -> String {
    let p = scrub_patterns();
    let sample: String = text.chars().take(MAX_PANIC_MSG_CHARS * 4).collect();
    let mut out = p.url.replace_all(&sample, "…").into_owned();
    out = p.win_path.replace_all(&out, "…").into_owned();
    out = p.unc_path.replace_all(&out, "…").into_owned();
    out = p.home_path.replace_all(&out, "…").into_owned();
    out = p.posix_path.replace_all(&out, "${1}…").into_owned();
    out = p.prefixed_key.replace_all(&out, "…").into_owned();
    out = p
        .long_token
        .replace_all(&out, |caps: &regex::Captures<'_>| {
            let matched = &caps[0];
            if matched.chars().any(|c| c.is_ascii_digit()) {
                "…".to_string()
            } else {
                matched.to_string()
            }
        })
        .into_owned();
    out = p.quoted_double.replace_all(&out, "\"…\"").into_owned();
    out = p.quoted_single.replace_all(&out, "'…'").into_owned();
    out = p.quoted_tick.replace_all(&out, "`…`").into_owned();
    let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let count = flat.chars().count();
    if count > MAX_PANIC_MSG_CHARS {
        let prefix: String = flat.chars().take(MAX_PANIC_MSG_CHARS - 1).collect();
        format!("{prefix}…")
    } else {
        flat
    }
}

/// Shortens a panic source file path so no home directory or build username leaks:
/// cargo registry paths keep the crate folder onward; other absolute paths keep their last
/// three path segments.
pub fn shorten_location_file(file: &str) -> String {
    let normalized = file.replace('\\', "/");
    if let Some(idx) = normalized.find("/registry/src/") {
        let after = &normalized[idx + "/registry/src/".len()..];
        if let Some((_, rest)) = after.split_once('/') {
            return rest.to_owned();
        }
        return after.to_owned();
    }
    let is_abs =
        normalized.starts_with('/') || (normalized.len() >= 3 && normalized.as_bytes()[1] == b':');
    if !is_abs {
        return normalized;
    }
    let parts: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
    let keep = parts.len().min(3);
    parts[parts.len() - keep..].join("/")
}

fn write_panic_record(
    log_dir: &Path,
    data_dir: &Path,
    version: &str,
    info: &std::panic::PanicHookInfo<'_>,
) {
    let raw_msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
        *s
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.as_str()
    } else {
        "panic payload was not a string"
    };
    let msg = scrub_panic_text(raw_msg);
    let loc = info
        .location()
        .map(|l| {
            format!(
                "{}:{}:{}",
                shorten_location_file(l.file()),
                l.line(),
                l.column()
            )
        })
        .unwrap_or_else(|| "unknown".into());
    let thread_name = std::thread::current()
        .name()
        .map(scrub_panic_text)
        .unwrap_or_else(|| "unnamed".into());
    let now = jiff::Timestamp::now().to_string();

    tracing::error!(target: "panic", thread = %thread_name, location = %loc, message = %msg, "panic");

    // Synchronously append one scrubbed line to `<log_dir>/crash.log` (truncate if > 1 MiB).
    let _ = std::fs::create_dir_all(log_dir);
    let crash_log = log_dir.join(CRASH_LOG_FILE);
    let truncate = std::fs::metadata(&crash_log)
        .map(|m| m.len() > MAX_CRASH_LOG_BYTES)
        .unwrap_or(false);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(truncate)
        .append(!truncate)
        .open(&crash_log)
    {
        let _ = writeln!(file, "{now} [v{version}] [{thread_name}] ({loc}): {msg}");
        let _ = file.sync_all();
    }

    // Atomically write `<data_dir>/last-crash` with timestamp and version only (never message).
    let _ = std::fs::create_dir_all(data_dir);
    let marker = CrashMarker {
        at: now,
        version: version.to_owned(),
    };
    if let Ok(bytes) = serde_json::to_vec(&marker) {
        let target = data_dir.join(CRASH_MARKER_FILE);
        let tmp = data_dir.join(format!("{CRASH_MARKER_FILE}.tmp.{}", std::process::id()));
        if let Ok(mut f) = std::fs::File::create(&tmp)
            && f.write_all(&bytes).is_ok()
            && f.sync_all().is_ok()
        {
            let _ = std::fs::rename(&tmp, &target);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// Installs the process panic hook (chaining to the previous hook). Never panics.
pub fn install_panic_hook(log_dir: PathBuf, data_dir: PathBuf, version: String) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            write_panic_record(&log_dir, &data_dir, &version, info);
        }));
        prev(info);
    }));
}

/// Opens the folder that holds the app's logs, diagnostics reports and tool server logs
/// in the file manager (ARCHITECTURE.md 12). Main window only (0.6.5 A1.6).
#[tauri::command]
pub async fn open_logs_folder(window: tauri::WebviewWindow, app: AppHandle) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tempfile::TempDir;

    static HOOK_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn scrub_removes_paths_addresses_keys_and_long_quotes() {
        let raw = concat!(
            "failed at https://api.example.com/v1?key=secret ",
            "file C:\\Users\\alice\\notes.txt and \\\\srv\\share\\doc.md ",
            "and /Users/alice/private/secret.rs and ~/Documents/tax.pdf ",
            "with sk-1234567890abcdef and \"",
            "01234567890123456789012345678901234567890123456789",
            "\""
        );
        let cleaned = scrub_panic_text(raw);
        for secret in [
            "api.example.com",
            "alice",
            "notes.txt",
            "share",
            "tax.pdf",
            "sk-1234567890abcdef",
            "0123456789012345678901234567890123456789",
        ] {
            assert!(
                !cleaned.contains(secret),
                "{cleaned:?} still holds {secret}"
            );
        }
        assert!(cleaned.chars().count() <= MAX_PANIC_MSG_CHARS);
    }

    /// The same cases are in src/lib/crash.test.ts.
    #[test]
    fn scrub_removes_paths_with_spaces_whole() {
        for path in [
            r"C:\Users\John Smith\Documents\Tax 2025\notes.txt",
            r"C:\\Users\\John Smith\\Documents\\Tax 2025\\notes.txt",
            r"C:\Users\John Smith\Tax return 2025.pdf",
            r"\\server\John Smith\Tax 2025\notes.txt",
            "/Users/john/Library/Application Support/Tax 2025/notes.txt",
            "/Volumes/John Smith/Tax 2025/my notes.txt",
            "~/John Smith/Tax 2025/notes.txt",
            "/home/john:smith/Tax 2025/notes.txt",
        ] {
            assert_eq!(
                scrub_panic_text(&format!("could not open {path} now")),
                "could not open … now",
                "{path}"
            );
            assert_eq!(
                scrub_panic_text(&format!(
                    "could not open {path}: No such file, or/and folder"
                )),
                "could not open … No such file, or/and folder",
                "{path}"
            );
        }
        // What is no path stays.
        for text in [
            "read / write / delete",
            "half/half and 3 / 4",
            r"a\b and c\d",
        ] {
            assert_eq!(scrub_panic_text(text), text);
        }
    }

    #[test]
    fn a_panic_writes_the_marker_and_one_scrubbed_line() {
        let _guard = HOOK_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = TempDir::new().expect("dir");
        let log_dir = dir.path().join("logs");
        let data_dir = dir.path().join("data");
        let saved = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        install_panic_hook(log_dir.clone(), data_dir.clone(), "0.6.5".into());

        let joined = std::thread::spawn(|| {
            panic!("boom at /Users/alice/secret/file.txt with sk-abcdef123456");
        })
        .join();
        assert!(joined.is_err());

        std::panic::set_hook(saved);

        let log_text = std::fs::read_to_string(log_dir.join(CRASH_LOG_FILE)).expect("crash.log");
        assert_eq!(log_text.lines().count(), 1, "{log_text:?}");
        assert!(!log_text.contains("alice"), "{log_text:?}");
        assert!(!log_text.contains("sk-abcdef123456"), "{log_text:?}");

        let raw_marker =
            std::fs::read_to_string(data_dir.join(CRASH_MARKER_FILE)).expect("last-crash");
        assert!(!raw_marker.contains("boom"), "{raw_marker:?}");
        let marker = take_previous_crash(&data_dir).expect("marker");
        assert_eq!(marker.version, "0.6.5");
        assert!(take_previous_crash(&data_dir).is_none());
    }

    #[test]
    fn a_caught_panic_leaves_no_marker_after_a_clean_exit() {
        let dir = TempDir::new().expect("dir");
        let marker = CrashMarker {
            at: "2026-12-16T00:00:00Z".into(),
            version: "0.6.5".into(),
        };
        std::fs::write(
            dir.path().join(CRASH_MARKER_FILE),
            serde_json::to_vec(&marker).unwrap(),
        )
        .unwrap();
        clear_crash_marker(dir.path());
        assert!(take_previous_crash(dir.path()).is_none());
    }

    #[test]
    fn the_previous_crash_is_taken_once() {
        let state = PreviousCrash::new(Some(CrashMarker {
            at: "2026-12-16T00:00:00Z".into(),
            version: "0.6.5".into(),
        }));
        assert!(state.take().is_some());
        assert!(state.take().is_none());
    }

    #[test]
    fn a_registry_path_keeps_only_the_crate_part() {
        assert_eq!(
            shorten_location_file(
                "/Users/alice/.cargo/registry/src/index.crates.io-6f17d22bba15001f/tokio-1.54.1/src/task.rs"
            ),
            "tokio-1.54.1/src/task.rs"
        );
        assert_eq!(
            shorten_location_file("/Users/alice/dev/harnessUI/src-tauri/src/lib.rs"),
            "src-tauri/src/lib.rs"
        );
    }

    #[test]
    fn the_hook_is_installed_only_in_setup() {
        let main_rs = include_str!("main.rs");
        assert!(!main_rs.contains("install_panic_hook"));
        let lib_rs = include_str!("lib.rs");
        assert!(lib_rs.contains("install_panic_hook"));
    }

    #[test]
    fn the_test_crash_switch_is_debug_only() {
        let lib_rs = include_str!("lib.rs");
        let idx = lib_rs
            .find("HARNESS_TEST_CRASH")
            .expect("test crash switch");
        let before = &lib_rs[idx.saturating_sub(120)..idx];
        assert!(
            before.contains("debug_assertions"),
            "HARNESS_TEST_CRASH must be gated by #[cfg(debug_assertions)]"
        );
    }

    #[test]
    fn the_release_profile_still_unwinds() {
        let cargo = include_str!("../../Cargo.toml");
        assert!(!cargo.contains("panic = \"abort\""));
    }

    #[test]
    fn open_logs_folder_is_for_the_main_window_only() {
        assert!(crate::commands::only_main_window("overlay").is_err());
        assert!(crate::commands::only_main_window(crate::MAIN_WINDOW).is_ok());
    }
}
