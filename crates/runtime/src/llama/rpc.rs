//! The memory helper for a model split across two paired computers (1.0.0 plan 2.2, CN4).
//!
//! The helper computer runs the pinned build's `ggml-rpc-server`, which serves its graphics
//! card (or memory) to one `llama-server` elsewhere. That server has no encryption and no
//! authentication, so it is only ever started on `127.0.0.1`; `crates/connect`'s RPC door
//! carries its TCP streams inside the paired, encrypted QUIC connection.
//!
//! - [`rpc_server_args`]: `-H 127.0.0.1 -p <port> -c [-d <device>]`. `-c` keeps uploaded
//!   tensors in a local cache so the next load of the same model sends far less; the cache
//!   lives in the app's own folder through `LLAMA_CACHE` (`<LLAMA_CACHE>/rpc`), never
//!   `~/.cache/llama.cpp`. `-d` names the one device to lend: without it the helper serves
//!   every device it finds and the borrower uses the first, which can be the integrated GPU.
//! - [`rpc_server_env`]: the backend's scrubbed environment plus `LLAMA_CACHE`; nothing else of
//!   the app's environment (`LLAMA_ARG_*`, other `GGML_*`) reaches it.
//!   `HIP_VISIBLE_DEVICES` for ROCm, as for llama-server.
//! - [`RpcServer::start`]: starts it through [`crate::spawn`] (killed with the app, reaped) and
//!   waits until its port answers.
//! - [`cache_bytes`], [`trim_cache`], [`clear_cache`]: the cache folder, kept under the user's
//!   cap, oldest first. Symbolic links are never followed or removed through.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::backend::Backend;
use super::launch::HIP_VISIBLE_DEVICES_ENV;
use super::server::Candidate;
use crate::spawn::{EnvSpec, ManagedChild, SpawnSpec, StdioMode};

/// The folder inside `LLAMA_CACHE` the pinned build keeps RPC tensors in
/// (`tools/rpc/rpc-server.cpp`: `fs_get_cache_directory() + "rpc"`).
pub const RPC_CACHE_SUBDIR: &str = "rpc";

/// The environment variable the pinned build reads its cache root from.
pub const LLAMA_CACHE_ENV: &str = "LLAMA_CACHE";

/// How long [`RpcServer::start`] waits for the port to answer.
pub const RPC_READY_TIMEOUT: Duration = Duration::from_secs(20);

/// File name of the memory helper on this platform (plain on macOS, where Tauri strips the
/// target triple from `externalBin` names).
pub fn rpc_server_file_name() -> &'static str {
    if cfg!(windows) {
        "ggml-rpc-server.exe"
    } else {
        "ggml-rpc-server"
    }
}

/// The memory helper inside `backend`'s runtime folder, when it is there.
pub fn rpc_server_path(backend: &Backend) -> Option<PathBuf> {
    let path = backend.dir.join(rpc_server_file_name());
    path.is_file().then_some(path)
}

/// The arguments: loopback only, the given port, the tensor cache on, and only `device` lent
/// when one is named.
pub fn rpc_server_args(port: u16, device: Option<&str>) -> Vec<String> {
    let mut args = vec![
        "-H".to_owned(),
        Ipv4Addr::LOCALHOST.to_string(),
        "-p".to_owned(),
        port.to_string(),
        "-c".to_owned(),
    ];
    if let Some(device) = device {
        args.extend(["-d".to_owned(), device.to_owned()]);
    }
    args
}

/// The environment: `backend`'s scrubbed base plus `LLAMA_CACHE=<cache_root>`, and
/// `HIP_VISIBLE_DEVICES` when given.
pub fn rpc_server_env(
    backend: &Backend,
    cache_root: &Path,
    hip_visible_devices: Option<&str>,
) -> EnvSpec {
    let env = backend
        .base_env()
        .set(LLAMA_CACHE_ENV, cache_root.to_string_lossy().into_owned());
    match hip_visible_devices {
        Some(devices) => env.set(HIP_VISIBLE_DEVICES_ENV, devices.to_owned()),
        None => env,
    }
}

/// The folder the helper writes its tensors to under `cache_root`.
pub fn rpc_cache_dir(cache_root: &Path) -> PathBuf {
    cache_root.join(RPC_CACHE_SUBDIR)
}

/// A running memory helper. Dropping it kills the process.
#[derive(Debug)]
pub struct RpcServer {
    child: ManagedChild,
    port: u16,
}

impl RpcServer {
    /// Starts `program` (the memory helper of `backend`) on `127.0.0.1:<port>` with its cache
    /// under `cache_root`, and waits up to `ready` for the port to accept a connection. Fails
    /// when it exits first or never answers. It lends whichever device it finds first; use
    /// [`start_on`](Self::start_on) to choose.
    pub async fn start(
        backend: &Backend,
        program: &Path,
        port: u16,
        cache_root: &Path,
        ready: Duration,
    ) -> io::Result<Self> {
        let lent = Candidate {
            backend: backend.clone(),
            device: None,
            hip_visible_devices: None,
        };
        Self::start_on(&lent, program, port, cache_root, ready).await
    }

    /// [`start`](Self::start), lending exactly the device of `lent` (named as for
    /// llama-server's `--device`, with the same `HIP_VISIBLE_DEVICES`), or the first one the
    /// helper finds when it names none.
    pub async fn start_on(
        lent: &Candidate,
        program: &Path,
        port: u16,
        cache_root: &Path,
        ready: Duration,
    ) -> io::Result<Self> {
        let hip = lent.hip_visible_devices.as_deref();
        std::fs::create_dir_all(rpc_cache_dir(cache_root))?;
        let spec = SpawnSpec::new(program, &lent.backend.dir)
            .args(rpc_server_args(port, lent.device.as_deref()))
            .env(rpc_server_env(&lent.backend, cache_root, hip))
            .stdin(StdioMode::Null)
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null);
        let mut child = crate::spawn::spawn(spec)?;
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let deadline = Instant::now() + ready;
        loop {
            if let Some(status) = child.try_wait()? {
                return Err(io::Error::other(format!(
                    "the memory helper ended before it was ready ({status})"
                )));
            }
            if tokio::net::TcpStream::connect(addr).await.is_ok() {
                return Ok(Self { child, port });
            }
            if Instant::now() >= deadline {
                let _ = child.kill().await;
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the memory helper did not answer in time",
                ));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The loopback port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Whether the process is still running.
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Stops the process and waits for it to end.
    pub async fn stop(mut self) {
        let _ = self.child.kill().await;
    }
}

/// One cached file: its path, size and last change.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedFile {
    path: PathBuf,
    bytes: u64,
    changed: SystemTime,
}

/// The regular files directly inside `dir` (the pinned build writes a flat folder of
/// `<hash>.rpc` files). Links and folders are skipped, never followed.
fn cached_files(dir: &Path) -> io::Result<Vec<CachedFile>> {
    let mut out = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        // `symlink_metadata`: a link is reported as a link, not as what it points at.
        let meta = std::fs::symlink_metadata(entry.path())?;
        if !meta.file_type().is_file() {
            continue;
        }
        out.push(CachedFile {
            path: entry.path(),
            bytes: meta.len(),
            changed: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        });
    }
    Ok(out)
}

/// How many bytes the cache folder `dir` holds (regular files only).
pub fn cache_bytes(dir: &Path) -> io::Result<u64> {
    Ok(cached_files(dir)?.iter().map(|f| f.bytes).sum())
}

/// Removes the oldest files in `dir` until it holds at most `cap` bytes. Returns the bytes
/// removed.
pub fn trim_cache(dir: &Path, cap: u64) -> io::Result<u64> {
    let mut files = cached_files(dir)?;
    let mut total: u64 = files.iter().map(|f| f.bytes).sum();
    files.sort_by(|a, b| a.changed.cmp(&b.changed).then_with(|| a.path.cmp(&b.path)));
    let mut removed = 0;
    for file in files {
        if total <= cap {
            break;
        }
        std::fs::remove_file(&file.path)?;
        total = total.saturating_sub(file.bytes);
        removed += file.bytes;
    }
    Ok(removed)
}

/// Removes every cached file in `dir`. Returns the bytes removed.
pub fn clear_cache(dir: &Path) -> io::Result<u64> {
    trim_cache(dir, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llama::backend::{BackendKind, BackendSource};

    fn backend(dir: &Path) -> Backend {
        Backend {
            kind: BackendKind::Cpu,
            dir: dir.to_path_buf(),
            server: dir.join("llama-server"),
            fit_params: None,
            build: "b12977".into(),
            source: BackendSource::Installed,
        }
    }

    #[test]
    fn the_helper_only_ever_listens_on_loopback() {
        assert_eq!(
            rpc_server_args(50_052, None),
            vec!["-H", "127.0.0.1", "-p", "50052", "-c"]
        );
    }

    /// Without `-d` the helper serves every device and the borrower uses the first one.
    #[test]
    fn only_the_chosen_device_is_lent() {
        assert_eq!(
            rpc_server_args(50_052, Some("Vulkan1")),
            vec!["-H", "127.0.0.1", "-p", "50052", "-c", "-d", "Vulkan1"]
        );
        let dir = tempfile::tempdir().unwrap();
        let hip = |devices: Option<&str>| {
            rpc_server_env(&backend(dir.path()), dir.path(), devices)
                .resolve_from(Vec::new())
                .iter()
                .find(|(key, _)| key == HIP_VISIBLE_DEVICES_ENV)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(hip(Some("1")), Some("1".to_owned()));
        assert_eq!(hip(None), None);
    }

    #[test]
    fn the_cache_lives_in_the_apps_folder_and_nothing_else_leaks() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("connect-rpc");
        let env = rpc_server_env(&backend(dir.path()), &cache, None);
        let resolved = env.resolve_from(vec![
            ("LLAMA_ARG_HOST".into(), "0.0.0.0".into()),
            ("GGML_RPC_DEBUG".into(), "1".into()),
            ("HF_TOKEN".into(), "secret".into()),
        ]);
        let get = |k: &str| {
            resolved
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(
            get(LLAMA_CACHE_ENV),
            Some(cache.to_string_lossy().into_owned())
        );
        assert_eq!(get("GGML_NO_BACKTRACE"), Some("1".into()));
        assert_eq!(get("LLAMA_ARG_HOST"), None);
        assert_eq!(get("GGML_RPC_DEBUG"), None);
        assert_eq!(get("HF_TOKEN"), None);
        assert_eq!(rpc_cache_dir(&cache), cache.join("rpc"));
    }

    #[test]
    fn the_helper_is_found_only_when_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let b = backend(dir.path());
        assert_eq!(rpc_server_path(&b), None);
        std::fs::write(dir.path().join(rpc_server_file_name()), b"bin").unwrap();
        assert_eq!(
            rpc_server_path(&b),
            Some(dir.path().join(rpc_server_file_name()))
        );
    }

    fn write_aged(dir: &Path, name: &str, bytes: usize, age_s: u64) {
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; bytes]).unwrap();
        let when = SystemTime::now() - Duration::from_secs(age_s);
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(when).unwrap();
    }

    #[test]
    fn the_cache_is_trimmed_oldest_first_to_its_cap() {
        let dir = tempfile::tempdir().unwrap();
        write_aged(dir.path(), "a.rpc", 100, 300);
        write_aged(dir.path(), "b.rpc", 100, 200);
        write_aged(dir.path(), "c.rpc", 100, 100);
        assert_eq!(cache_bytes(dir.path()).unwrap(), 300);
        assert_eq!(trim_cache(dir.path(), 150).unwrap(), 200);
        assert!(!dir.path().join("a.rpc").exists());
        assert!(!dir.path().join("b.rpc").exists());
        assert!(dir.path().join("c.rpc").exists());
        assert_eq!(trim_cache(dir.path(), 150).unwrap(), 0);
        assert_eq!(clear_cache(dir.path()).unwrap(), 100);
        assert_eq!(cache_bytes(dir.path()).unwrap(), 0);
    }

    #[test]
    fn a_missing_cache_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let none = dir.path().join("never-made");
        assert_eq!(cache_bytes(&none).unwrap(), 0);
        assert_eq!(clear_cache(&none).unwrap(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn links_in_the_cache_are_never_followed() {
        let outside = tempfile::tempdir().unwrap();
        let precious = outside.path().join("precious.txt");
        std::fs::write(&precious, vec![1u8; 500]).unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(&precious, dir.path().join("evil.rpc")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("evil-dir")).unwrap();
        write_aged(dir.path(), "real.rpc", 10, 10);
        assert_eq!(cache_bytes(dir.path()).unwrap(), 10);
        assert_eq!(clear_cache(dir.path()).unwrap(), 10);
        assert!(precious.exists(), "a file outside the cache was removed");
        assert_eq!(std::fs::read(&precious).unwrap().len(), 500);
    }
}
