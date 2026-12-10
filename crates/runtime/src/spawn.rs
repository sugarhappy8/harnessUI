//! The one place in the codebase that creates processes (ARCHITECTURE.md 4.1).
//!
//! Every child is built here on top of `process-wrap`, the same crate rmcp accepts for
//! stdio MCP servers, so llama-server, tool commands, workers and MCP servers share one
//! spawn path:
//!
//! - **Windows:** the child is created suspended (`CREATE_SUSPENDED` is added by
//!   process-wrap) with `CREATE_NO_WINDOW`, assigned to its own Job Object and resumed.
//!   Because [`KillOnDrop`] is also wrapped, process-wrap sets
//!   `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: when the app exits for any reason the OS closes
//!   the only job handle and kills the whole tree. The app itself is never put in a job.
//! - **Unix:** the child leads its own process group, so [`ManagedChild::start_kill`]
//!   signals the whole tree. On macOS the [`crate::reaper`] covers a crash of the app; if a
//!   reaper is installed with [`crate::reaper::ReaperClient::install_global`], every group
//!   started here is registered with it automatically.
//!
//! The child environment is always cleared first and rebuilt from an [`EnvSpec`]
//! allowlist, so variables such as `LLAMA_ARG_*`, `GGML_BACKEND_PATH` or `HF_TOKEN` in the
//! app's own environment never reach a child unless a caller names them.
//!
//! A spec can also carry a [`Confinement`] ([`SpawnSpec::confine`]): which folders the child
//! may change and whether it has the network. Every entry point here that can return an
//! error applies it through [`crate::spawn_confine`] before anything starts, and refuses the
//! spec where the system cannot confine it; [`command_wrap`] cannot return an error, so it
//! refuses a confined spec (use [`try_command_wrap`]).
//!
//! `scripts/check-spawn.sh` and the workspace clippy rule reject process creation anywhere
//! else in the codebase.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};

use process_wrap::tokio::{ChildWrapper, CommandWrap, CommandWrapper, KillOnDrop};
#[cfg(windows)]
use process_wrap::tokio::{CreationFlags, JobObject};
#[cfg(unix)]
use process_wrap::tokio::{ProcessGroup, ProcessSession};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout};

use crate::spawn_confine::{self, Confinement};

/// Variables [`EnvSpec::minimal`] passes through from the app's environment on Windows.
pub const WINDOWS_ENV_ALLOWLIST: &[&str] = &[
    "APPDATA",
    "HOMEDRIVE",
    "HOMEPATH",
    "LOCALAPPDATA",
    "PATH",
    "PATHEXT",
    "PROCESSOR_ARCHITECTURE",
    "SYSTEMDRIVE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "USERNAME",
    "USERPROFILE",
    "PROGRAMFILES",
    "COMSPEC",
    "WINDIR",
];

/// Variables [`EnvSpec::minimal`] passes through from the app's environment on Unix.
pub const UNIX_ENV_ALLOWLIST: &[&str] = &[
    "HOME", "LOGNAME", "PATH", "SHELL", "TERM", "USER", "TMPDIR", "LANG",
];

/// The environment a child starts with.
///
/// The child environment is always cleared first. Then every variable named in
/// [`inherit`](Self::inherit) that exists in the app's environment is copied, and finally
/// every pair in [`set`](Self::set) is applied, replacing an inherited value of the same
/// name. Names compare case-insensitively on Windows, as the OS does.
///
/// `Debug` prints the names of the variables that are set but not their values, which
/// carry secrets (the llama-server API key, MCP server keys from the keychain).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct EnvSpec {
    /// Names of variables copied from the app's environment when present.
    pub inherit: Vec<String>,
    /// Variables set explicitly, applied after the inherited ones.
    pub set: Vec<(String, String)>,
}

impl std::fmt::Debug for EnvSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let set: Vec<(&str, &str)> = self
            .set
            .iter()
            .map(|(name, _)| (name.as_str(), "<redacted>"))
            .collect();
        f.debug_struct("EnvSpec")
            .field("inherit", &self.inherit)
            .field("set", &set)
            .finish()
    }
}

impl EnvSpec {
    /// The platform allowlist: [`WINDOWS_ENV_ALLOWLIST`] or [`UNIX_ENV_ALLOWLIST`], nothing set.
    pub fn minimal() -> Self {
        let list = if cfg!(windows) {
            WINDOWS_ENV_ALLOWLIST
        } else {
            UNIX_ENV_ALLOWLIST
        };
        Self {
            inherit: list.iter().map(|name| (*name).to_owned()).collect(),
            set: Vec::new(),
        }
    }

    /// No variables at all.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Adds an explicit variable; a later `set` of the same name wins.
    pub fn set(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.set.push((key.into(), value.into()));
        self
    }

    /// Adds a variable to copy from the app's environment when present.
    pub fn inherit(mut self, key: impl Into<String>) -> Self {
        self.inherit.push(key.into());
        self
    }

    /// The exact environment a child gets, resolved against the app's environment.
    pub fn resolve(&self) -> Vec<(OsString, OsString)> {
        self.resolve_from(std::env::vars_os())
    }

    /// The exact environment a child gets, resolved against `parent` instead of the app's
    /// own environment. Used by tests and by [`resolve`](Self::resolve).
    pub fn resolve_from<I>(&self, parent: I) -> Vec<(OsString, OsString)>
    where
        I: IntoIterator<Item = (OsString, OsString)>,
    {
        let parent: Vec<(OsString, OsString)> = parent.into_iter().collect();
        let mut out: Vec<(OsString, OsString)> = Vec::new();
        for wanted in &self.inherit {
            if out.iter().any(|(name, _)| same_name(name, wanted)) {
                continue;
            }
            if let Some((name, value)) = parent.iter().find(|(name, _)| same_name(name, wanted)) {
                out.push((name.clone(), value.clone()));
            }
        }
        for (key, value) in &self.set {
            out.retain(|(name, _)| !same_name(name, key));
            out.push((OsString::from(key), OsString::from(value)));
        }
        out
    }
}

pub(crate) fn same_name(actual: &OsStr, wanted: &str) -> bool {
    if cfg!(windows) {
        actual
            .to_str()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(wanted))
    } else {
        actual == OsStr::new(wanted)
    }
}

/// What a child's stdin, stdout or stderr is connected to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StdioMode {
    /// The null device.
    Null,
    /// A pipe the app reads from or writes to; take it with the `take_*` methods.
    Piped,
}

impl StdioMode {
    fn to_stdio(self) -> Stdio {
        match self {
            Self::Null => Stdio::null(),
            Self::Piped => Stdio::piped(),
        }
    }
}

/// Everything needed to start one child.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpawnSpec {
    /// The program to run. Pass an absolute path (see [`resolve_program`]); a bare name is
    /// looked up by the OS in the child's `PATH`.
    pub program: PathBuf,
    /// Arguments, passed as separate strings and never through a shell.
    pub args: Vec<OsString>,
    /// Working directory. Always an app-controlled or approved folder: llama.cpp loads
    /// backend libraries from the current directory too (ARCHITECTURE.md 7.3).
    pub cwd: PathBuf,
    /// The child's environment; it starts cleared.
    pub env: EnvSpec,
    /// Where stdin comes from.
    pub stdin: StdioMode,
    /// Where stdout goes.
    pub stdout: StdioMode,
    /// Where stderr goes.
    pub stderr: StdioMode,
    /// What the child may change and whether it has the network; `None` runs it with the
    /// user's own rights, as every child ran before confinement. Boxed, so every spec without
    /// one stays as small as before (specs are held inside other types, such as the MCP host's
    /// server targets). See [`SpawnSpec::confine`].
    pub confinement: Option<Box<Confinement>>,
}

impl SpawnSpec {
    /// A spec with no arguments, the [`EnvSpec::minimal`] environment, stdin from the null
    /// device, stdout and stderr piped, and no confinement.
    pub fn new(program: impl Into<PathBuf>, cwd: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: cwd.into(),
            env: EnvSpec::minimal(),
            stdin: StdioMode::Null,
            stdout: StdioMode::Piped,
            stderr: StdioMode::Piped,
            confinement: None,
        }
    }

    /// Confines the child: it may change only the folders in `confinement.write`, never the
    /// paths in `confinement.never_write` (not even inside a write folder), and has the
    /// network only with [`Network::On`](crate::spawn_confine::Network::On). Replaces an
    /// earlier confinement.
    ///
    /// The spawn entry points that can return an error apply it before anything starts; on a
    /// system that cannot confine they fail with [`io::ErrorKind::Unsupported`] and start
    /// nothing. They never run a confined spec unconfined, and they do not run the self-test:
    /// ask [`crate::spawn_confine::confinement_available`] first where it matters.
    pub fn confine(mut self, confinement: Confinement) -> Self {
        self.confinement = Some(Box::new(confinement));
        self
    }

    /// Appends one argument.
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Appends several arguments.
    pub fn args<I, A>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = A>,
        A: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Replaces the environment.
    pub fn env(mut self, env: EnvSpec) -> Self {
        self.env = env;
        self
    }

    /// Sets where stdin comes from.
    pub fn stdin(mut self, mode: StdioMode) -> Self {
        self.stdin = mode;
        self
    }

    /// Sets where stdout goes.
    pub fn stdout(mut self, mode: StdioMode) -> Self {
        self.stdout = mode;
        self
    }

    /// Sets where stderr goes.
    pub fn stderr(mut self, mode: StdioMode) -> Self {
        self.stderr = mode;
        self
    }
}

/// How the child is detached from the app's own process group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detach {
    /// Leader of a new process group (Unix). Every ordinary child.
    Group,
    /// Leader of a new session (Unix). Only the reaper, so a terminal's signals and the
    /// app's own group never reach it.
    #[cfg_attr(not(unix), allow(dead_code))]
    Session,
}

#[derive(Clone, Copy, Debug)]
struct Options {
    detach: Detach,
    kill_on_drop: bool,
    register_with_reaper: bool,
    /// Windows: take the shared side of the inheritance gate while the process is created,
    /// so a child never inherits pipe handles meant for another one (see
    /// [`spawn_with_handles`]). Off only for the spawn that holds the exclusive side.
    #[cfg_attr(not(windows), allow(dead_code))]
    inherit_gate: bool,
}

impl Options {
    const CHILD: Self = Self {
        detach: Detach::Group,
        kill_on_drop: true,
        register_with_reaper: true,
        inherit_gate: true,
    };
}

/// Builds the wrapped command for `spec` without starting it: environment cleared and
/// rebuilt, working directory set, stdio configured, and the platform wrappers applied
/// (Windows: `CREATE_NO_WINDOW`, Job Object, kill-on-drop; Unix: process-group leader,
/// kill-on-drop).
///
/// This is what the MCP host hands to rmcp's `TokioChildProcess`, so external servers get
/// the same containment as every other child.
///
/// It cannot return an error, so it refuses a confined spec instead of dropping the
/// confinement: a debug build panics, and a release build returns a command that fails to
/// start with [`io::ErrorKind::Unsupported`]. Use [`try_command_wrap`] for a confined spec.
pub fn command_wrap(spec: &SpawnSpec) -> CommandWrap {
    debug_assert!(
        spec.confinement.is_none(),
        "command_wrap was given a confined spec; try_command_wrap applies the confinement"
    );
    if spec.confinement.is_some() {
        return refusing_wrap(&io::Error::new(
            io::ErrorKind::Unsupported,
            "a confined command can only be built with try_command_wrap",
        ));
    }
    build(spec, Options::CHILD)
}

/// [`command_wrap`] for any spec: a confined spec is applied as by [`spawn`] (on macOS the
/// command becomes `sandbox-exec` with the profile), or the error is returned where it cannot
/// be (every other system: [`io::ErrorKind::Unsupported`]).
pub fn try_command_wrap(spec: &SpawnSpec) -> io::Result<CommandWrap> {
    let spec = spawn_confine::rewrite(spec)?;
    Ok(build(&spec, Options::CHILD))
}

/// The command [`command_wrap`] hands out for a confined spec in a release build: it never
/// starts. Its spawn fails with `error` before any process is created, and even taken out of
/// its wrapper the command has no program to run (an empty name), so the spec's program
/// cannot run unconfined through it.
pub(crate) fn refusing_wrap(error: &io::Error) -> CommandWrap {
    let mut wrap = CommandWrap::with_new("", |command| {
        command
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    });
    wrap.wrap(Refuse {
        kind: error.kind(),
        message: error.to_string(),
    });
    wrap
}

/// Fails a spawn before any process is created (see [`refusing_wrap`]).
#[derive(Debug)]
struct Refuse {
    kind: io::ErrorKind,
    message: String,
}

impl CommandWrapper for Refuse {
    fn pre_spawn(
        &mut self,
        _command: &mut tokio::process::Command,
        _core: &CommandWrap,
    ) -> io::Result<()> {
        Err(io::Error::new(self.kind, self.message.clone()))
    }
}

fn build(spec: &SpawnSpec, options: Options) -> CommandWrap {
    // Every entry point applies a confinement first (spawn_confine::rewrite). A confined spec
    // here would run unconfined, so an entry point that forgot the step gets a command that
    // never starts, in debug and release builds alike.
    if spec.confinement.is_some() {
        return refusing_wrap(&io::Error::new(
            io::ErrorKind::Unsupported,
            "a confined command reached the spawn helper without its confinement applied, so \
             it was not started",
        ));
    }
    let env = spec.env.resolve();
    let mut wrap = CommandWrap::with_new(&spec.program, |command| {
        command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(env)
            .stdin(spec.stdin.to_stdio())
            .stdout(spec.stdout.to_stdio())
            .stderr(spec.stderr.to_stdio());
    });
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        let _ = options.detach;
        wrap.wrap(CreationFlags(CREATE_NO_WINDOW));
        wrap.wrap(JobObject);
        if options.inherit_gate {
            wrap.wrap(inherit_gate::Gate::default());
        }
    }
    #[cfg(unix)]
    {
        match options.detach {
            Detach::Group => {
                wrap.wrap(ProcessGroup::leader());
            }
            Detach::Session => {
                wrap.wrap(ProcessSession);
            }
        }
        let limit = descriptor_limit();
        // SAFETY: the closure runs in the forked child before exec and only calls fcntl (and
        // close_range on Linux), which are async-signal-safe; it allocates nothing. It is
        // registered first, so descriptors a later hook dup2s (spawn_with_fds) stay open.
        unsafe {
            wrap.command_mut().pre_exec(move || {
                close_on_exec_from(3, limit);
                Ok(())
            });
        }
    }
    if options.kill_on_drop {
        // On Windows this is also what makes process-wrap set JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE.
        wrap.wrap(KillOnDrop);
    }
    wrap
}

/// The highest descriptor number to sweep in [`close_on_exec_from`], read before the fork.
#[cfg(unix)]
fn descriptor_limit() -> i32 {
    // SAFETY: sysconf only reads a limit.
    let n = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) };
    // macOS answers -1 for an unlimited soft limit; the kernel still caps each process.
    if n <= 0 {
        1 << 16
    } else {
        n.min(1 << 20) as i32
    }
}

/// Marks every descriptor from `first` up close-on-exec, in a forked child just before
/// exec, so the new program gets only stdio and what is dup2'd after this runs.
///
/// Every descriptor std creates is close-on-exec, but on macOS std cannot create pipes and
/// sockets that way atomically (no `pipe2`, no `SOCK_CLOEXEC`): one created by another
/// thread at the moment of the fork would otherwise reach the child (an MCP server, the
/// browser), and so would anything a C library opened without `O_CLOEXEC`.
#[cfg(unix)]
fn close_on_exec_from(first: i32, limit: i32) {
    #[cfg(target_os = "linux")]
    {
        // Linux 5.11+: one call for the whole range.
        const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;
        // SAFETY: a system call with integer arguments only.
        let done = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                first as libc::c_uint,
                libc::c_uint::MAX,
                CLOSE_RANGE_CLOEXEC,
            )
        } == 0;
        if done {
            return;
        }
    }
    mark_close_on_exec(first, limit);
}

/// The descriptor-by-descriptor form of [`close_on_exec_from`] (macOS, older Linux).
#[cfg(unix)]
fn mark_close_on_exec(first: i32, limit: i32) {
    for fd in first..limit {
        // SAFETY: fcntl on a descriptor number; an unused number fails with EBADF.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
}

/// Starts a child described by `spec`. Must be called inside a Tokio runtime.
///
/// The returned [`ManagedChild`] kills the child's whole tree when dropped.
pub fn spawn(spec: SpawnSpec) -> io::Result<ManagedChild> {
    spawn_with(&spec, Options::CHILD)
}

/// Starts the reaper: leader of its own session, not killed when the handle drops and not
/// registered with itself.
#[cfg(unix)]
pub(crate) fn spawn_reaper(spec: &SpawnSpec) -> io::Result<ManagedChild> {
    spawn_with(
        spec,
        Options {
            detach: Detach::Session,
            kill_on_drop: false,
            register_with_reaper: false,
            inherit_gate: true,
        },
    )
}

/// A pipe end handed to a child at a fixed descriptor number, besides stdin, stdout and
/// stderr (Unix). Chrome's `--remote-debugging-pipe`, for example, reads commands from
/// fd 3 and writes replies to fd 4.
#[cfg(unix)]
#[derive(Debug)]
pub struct InheritedFd {
    /// The descriptor number the child sees. Must be 3 or higher, and unique.
    pub child_fd: i32,
    /// The app's end to hand over. The app's copy is closed once the child has started.
    pub fd: std::os::fd::OwnedFd,
}

/// Starts a child like [`spawn`] and additionally hands it `fds` at the descriptor numbers
/// they name (Unix).
///
/// Every other descriptor of the app stays closed in the child: every child marks all its
/// descriptors from 3 up close-on-exec before exec ([`close_on_exec_from`]), the dup2s
/// here run after that, and each one handed over is first moved above the target numbers
/// so two mappings can never overwrite each other. The app's copies are closed when this
/// returns, so the app sees end-of-file when the child exits.
#[cfg(unix)]
pub fn spawn_with_fds(spec: SpawnSpec, fds: Vec<InheritedFd>) -> io::Result<ManagedChild> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

    // A confinement is applied (or refused) before anything else; a refusal closes `fds`.
    let spec = spawn_confine::rewrite(&spec)?;
    let mut seen = Vec::new();
    for entry in &fds {
        if entry.child_fd < 3 || seen.contains(&entry.child_fd) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "inherited descriptor {} must be 3 or higher and unique",
                    entry.child_fd
                ),
            ));
        }
        seen.push(entry.child_fd);
    }
    let floor = seen.iter().copied().max().unwrap_or(2) + 1;
    // Copies above every target number, close-on-exec in the app, so no other child the
    // app starts meanwhile inherits them and a dup2 below never clobbers a source.
    let mut moved: Vec<(OwnedFd, i32)> = Vec::with_capacity(fds.len());
    for entry in &fds {
        // SAFETY: F_DUPFD_CLOEXEC only creates a new descriptor referring to the same open
        // file; the source stays owned by `entry`.
        let raw = unsafe { libc::fcntl(entry.fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, floor) };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` was just returned by fcntl and is owned by nothing else.
        moved.push((unsafe { OwnedFd::from_raw_fd(raw) }, entry.child_fd));
    }
    drop(fds);
    let pairs: Vec<(i32, i32)> = moved
        .iter()
        .map(|(fd, target)| (fd.as_raw_fd(), *target))
        .collect();

    init_parent_error_mode();
    // The app's copies (`moved`) stay open across attempts; a failed attempt leaves no
    // child, so each retry builds a new command over the same descriptors.
    let inner = retry_busy(|| {
        let mut wrap = build(&spec, Options::CHILD);
        let pairs = pairs.clone();
        // SAFETY: the closure runs in the forked child before exec. It only calls dup2,
        // which is async-signal-safe, and reads `pairs`, which was allocated before the
        // fork; it allocates nothing. dup2 clears close-on-exec on the new descriptor, so
        // exactly the target numbers survive the exec.
        unsafe {
            wrap.command_mut().pre_exec(move || {
                for &(source, target) in &pairs {
                    if libc::dup2(source, target) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        wrap.spawn()
    })?;
    let child = finish_spawn(inner, Options::CHILD);
    // The app's copies of the child's ends close here.
    drop(moved);
    Ok(child)
}

/// Starts a child like [`spawn`] and lets it inherit `handles` (Windows). The caller
/// tells the child the handle values, for example on its command line (Chrome's
/// `--remote-debugging-io-pipes=<read>,<write>`).
///
/// `std` creates every child with handle inheritance on, so any inheritable handle in
/// the app would reach every child started at the same moment. The handles are therefore
/// made inheritable only while the exclusive side of a process-wide gate is held; every
/// other spawn in this module, and every command built by [`command_wrap`], holds the
/// shared side while its process is created. The handles are closed in the app before
/// the gate opens again. Processes the app does not create through this module (the
/// webview's own) are outside the gate.
#[cfg(windows)]
pub fn spawn_with_handles(
    spec: SpawnSpec,
    handles: Vec<std::os::windows::io::OwnedHandle>,
) -> io::Result<ManagedChild> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{
        HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation,
    };

    // A confinement is applied (or refused) before anything else; a refusal closes `handles`.
    let spec = spawn_confine::rewrite(&spec)?;
    init_parent_error_mode();
    let options = Options {
        inherit_gate: false,
        ..Options::CHILD
    };
    let mut wrap = build(&spec, options);
    let gate = inherit_gate::Exclusive::acquire();
    for handle in &handles {
        // SAFETY: the handle is owned by `handles` and stays open for the whole call.
        unsafe {
            SetHandleInformation(
                HANDLE(handle.as_raw_handle()),
                HANDLE_FLAG_INHERIT.0,
                HANDLE_FLAG_INHERIT,
            )
        }
        .map_err(io::Error::other)?;
    }
    let spawned = wrap.spawn();
    for handle in &handles {
        // SAFETY: as above. Clearing the flag before closing keeps the window minimal
        // even if a close were delayed.
        let _ = unsafe {
            SetHandleInformation(
                HANDLE(handle.as_raw_handle()),
                HANDLE_FLAG_INHERIT.0,
                HANDLE_FLAGS(0),
            )
        };
    }
    drop(handles);
    drop(gate);
    Ok(finish_spawn(spawned?, options))
}

/// The process-wide gate for handle inheritance on Windows (see [`spawn_with_handles`]).
#[cfg(windows)]
mod inherit_gate {
    use std::sync::{Condvar, Mutex, MutexGuard};

    use process_wrap::tokio::{CommandWrap, CommandWrapper};

    struct State {
        shared: usize,
        exclusive: bool,
    }

    static STATE: Mutex<State> = Mutex::new(State {
        shared: 0,
        exclusive: false,
    });
    static CHANGED: Condvar = Condvar::new();

    fn lock() -> MutexGuard<'static, State> {
        STATE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Held while an ordinary child is created.
    #[derive(Debug)]
    pub(super) struct Shared(());

    impl Shared {
        pub(super) fn acquire() -> Self {
            let mut state = lock();
            while state.exclusive {
                state = CHANGED
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            state.shared += 1;
            Self(())
        }
    }

    impl Drop for Shared {
        fn drop(&mut self) {
            let mut state = lock();
            state.shared = state.shared.saturating_sub(1);
            CHANGED.notify_all();
        }
    }

    /// Held while handles are inheritable for one child.
    #[derive(Debug)]
    pub(super) struct Exclusive(());

    impl Exclusive {
        pub(super) fn acquire() -> Self {
            let mut state = lock();
            while state.exclusive || state.shared > 0 {
                state = CHANGED
                    .wait(state)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            state.exclusive = true;
            Self(())
        }
    }

    impl Drop for Exclusive {
        fn drop(&mut self) {
            let mut state = lock();
            state.exclusive = false;
            CHANGED.notify_all();
        }
    }

    /// Wrapper that holds [`Shared`] from just before the process is created until just
    /// after, also for commands spawned by other crates from [`super::command_wrap`].
    /// If the spawn fails, the guard is released when the command is dropped.
    #[derive(Debug, Default)]
    pub(super) struct Gate {
        held: Option<Shared>,
    }

    impl CommandWrapper for Gate {
        fn pre_spawn(
            &mut self,
            _command: &mut tokio::process::Command,
            _core: &CommandWrap,
        ) -> std::io::Result<()> {
            self.held = Some(Shared::acquire());
            Ok(())
        }

        fn post_spawn(
            &mut self,
            _command: &mut tokio::process::Command,
            _child: &mut tokio::process::Child,
            _core: &CommandWrap,
        ) -> std::io::Result<()> {
            self.held = None;
            Ok(())
        }
    }
}

fn spawn_with(spec: &SpawnSpec, options: Options) -> io::Result<ManagedChild> {
    // A confinement is applied (or refused) before anything starts.
    let spec = spawn_confine::rewrite(spec)?;
    init_parent_error_mode();
    // A fresh command per attempt; nothing is registered until an attempt has succeeded.
    let inner = retry_busy(|| build(&spec, options).spawn())?;
    Ok(finish_spawn(inner, options))
}

/// How many more times a spawn that fails with "text file busy" is tried.
const BUSY_RETRIES: u32 = 5;
/// The wait between two such tries.
const BUSY_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// Whether `error` is ETXTBSY: the program file is still open for writing somewhere.
/// Windows has no such error.
fn is_busy(error: &io::Error) -> bool {
    #[cfg(unix)]
    {
        error.kind() == io::ErrorKind::ExecutableFileBusy
            || error.raw_os_error() == Some(libc::ETXTBSY)
    }
    #[cfg(not(unix))]
    {
        let _ = error;
        false
    }
}

/// Runs `attempt` (one spawn), and runs it again up to [`BUSY_RETRIES`] more times,
/// [`BUSY_WAIT`] apart, while it fails with ETXTBSY; any other error, or the last ETXTBSY,
/// is returned as it is.
///
/// The race: a program file that was just written (an engine the app downloaded) is
/// busy to exec for as long as any process holds a write descriptor to it, and a child
/// forked meanwhile by another thread holds a copy until its own exec, a few
/// milliseconds. The wait is a plain `std::thread::sleep`: the spawn is synchronous
/// anyway and the window is short.
fn retry_busy<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut retries = 0;
    loop {
        match attempt() {
            Err(error) if is_busy(&error) && retries < BUSY_RETRIES => {
                retries += 1;
                std::thread::sleep(BUSY_WAIT);
            }
            other => return other,
        }
    }
}

/// Wraps a freshly started child and registers it with the reaper when asked to.
fn finish_spawn(inner: Box<dyn ChildWrapper>, options: Options) -> ManagedChild {
    let pid = inner.id();
    let child = ManagedChild {
        inner,
        pid,
        kill_on_drop: options.kill_on_drop,
        finished: false,
        #[cfg(unix)]
        reaper_pgid: None,
    };
    #[cfg(unix)]
    let child = {
        let mut child = child;
        if options.register_with_reaper {
            child.register_with_reaper();
        }
        child
    };
    #[cfg(not(unix))]
    let _ = options.register_with_reaper;
    child
}

/// Sets the Windows error mode of the app process once, so that a child whose DLL is
/// missing exits with `STATUS_DLL_NOT_FOUND` instead of raising a modal system dialog.
///
/// Children inherit the error mode. The flags are `SEM_FAILCRITICALERRORS |
/// SEM_NOOPENFILEERRORBOX`, added to whatever mode the process already had. [`spawn`]
/// calls this before the first child starts; the app may also call it early at startup.
/// It does nothing on other platforms.
pub fn init_parent_error_mode() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            use windows::Win32::System::Diagnostics::Debug::{
                GetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetErrorMode,
                THREAD_ERROR_MODE,
            };
            let wanted = SEM_FAILCRITICALERRORS.0 | SEM_NOOPENFILEERRORBOX.0;
            // SAFETY: GetErrorMode only reads and SetErrorMode only changes this process's
            // error-mode flags. Reading first keeps every flag the process already had, with
            // no moment in which they are dropped.
            unsafe {
                let previous = GetErrorMode();
                SetErrorMode(THREAD_ERROR_MODE(previous | wanted));
            }
        });
    }
}

/// Finds `name` the way a shell would: in `path` (or the app's `PATH` when `None`), and on
/// Windows with the extensions in `PATHEXT`, so `npx` resolves to `npx.cmd`.
///
/// An absolute `name` is checked as is (with `PATHEXT` on Windows). A relative name with a
/// directory part is refused, and the current directory is never searched, not even
/// through an empty or relative `PATH` entry such as `.`: a program planted in a cloned
/// repository must not shadow a system one.
pub fn resolve_program(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    if name.is_empty() || name.contains('\0') {
        return None;
    }
    let candidate = Path::new(name);
    if candidate.is_absolute() {
        return which::which_global(candidate).ok();
    }
    if candidate.components().count() > 1 {
        return None;
    }
    let search = absolute_search_path(&match path {
        Some(path) => path.to_os_string(),
        None => std::env::var_os("PATH")?,
    })?;
    which::which_in_global(name, Some(search)).ok()?.next()
}

/// `path` with every entry that is not absolute removed. `which` resolves a relative entry
/// (including the empty entry, which Unix shells read as `.`) against the current
/// directory. `None` when no absolute entry is left.
fn absolute_search_path(path: &OsStr) -> Option<OsString> {
    let absolute: Vec<PathBuf> = std::env::split_paths(path)
        .filter(|entry| entry.is_absolute())
        .collect();
    if absolute.is_empty() {
        return None;
    }
    std::env::join_paths(absolute).ok()
}

/// A running child and its process tree.
///
/// Dropping it kills the whole tree (the Job Object on Windows, the process group on Unix)
/// unless the child has already exited and, on Unix, its group is empty.
#[derive(Debug)]
pub struct ManagedChild {
    inner: Box<dyn ChildWrapper>,
    pid: Option<u32>,
    kill_on_drop: bool,
    /// The leader has been reaped and nothing is left to kill. On Unix the group id may be
    /// reused after this, so no signal is sent to it again.
    finished: bool,
    /// Group registered with the global reaper, to unregister once it is gone.
    #[cfg(unix)]
    reaper_pgid: Option<u32>,
}

impl ManagedChild {
    /// The child's process id. On Unix this is also its process-group id.
    pub fn id(&self) -> Option<u32> {
        self.pid
    }

    /// Takes the child's stdin pipe, if it was [`StdioMode::Piped`] and not taken yet.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.inner.stdin().take()
    }

    /// Takes the child's stdout pipe, if it was [`StdioMode::Piped`] and not taken yet.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.inner.stdout().take()
    }

    /// Takes the child's stderr pipe, if it was [`StdioMode::Piped`] and not taken yet.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.inner.stderr().take()
    }

    /// Waits for the child to exit and returns its status. On Windows this also waits until
    /// every other process in the job has exited.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        let status = self.inner.wait().await?;
        self.after_exit();
        Ok(status)
    }

    /// Returns the exit status if the child has exited, without waiting.
    pub fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.try_wait_leader()?;
        if status.is_some() {
            self.after_exit();
        }
        Ok(status)
    }

    /// Polls the leader without waiting.
    ///
    /// On Unix this goes to the native Tokio child rather than process-wrap's process-group
    /// wrapper: the wrapper reaps the leader with a raw `waitpid`, so Tokio and std never
    /// learn that it exited, and Tokio's kill-on-drop later sends `SIGKILL` to that PID,
    /// which by then may belong to an unrelated process. Reaped through std, the status is
    /// recorded and every later kill of the leader is a no-op. Nothing else needs reaping:
    /// the leader is the only process in its group that is this process's child.
    #[cfg(unix)]
    fn try_wait_leader(&mut self) -> io::Result<Option<ExitStatus>> {
        // SAFETY: polling the native child keeps the wrappers' invariants. The process-group
        // wrapper only caches the status it reaped itself, and its `wait` starts with the
        // native child's `wait`, which returns the status std recorded here.
        match unsafe { self.inner.as_mut().try_inner_child_mut() } {
            Some(native) => native.try_wait(),
            None => self.inner.try_wait(),
        }
    }

    /// Polls the leader (and, through the Job Object, the rest of the tree) without waiting.
    #[cfg(not(unix))]
    fn try_wait_leader(&mut self) -> io::Result<Option<ExitStatus>> {
        self.inner.try_wait()
    }

    /// Kills the whole tree without waiting: `TerminateJobObject` on Windows, `SIGKILL` to
    /// the process group on Unix. Killing a tree that is already gone succeeds.
    pub fn start_kill(&mut self) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        ignore_gone(self.inner.start_kill())
    }

    /// Kills the whole tree and waits for the child to exit.
    pub async fn kill(&mut self) -> io::Result<()> {
        self.start_kill()?;
        self.wait().await.map(|_| ())
    }

    /// Sends `signal` (for example `libc::SIGTERM`) to the child's whole process group.
    /// Signalling a group that is already gone succeeds.
    #[cfg(unix)]
    pub fn signal(&self, signal: i32) -> io::Result<()> {
        if self.finished {
            return Ok(());
        }
        ignore_gone(self.inner.signal(signal))
    }

    fn after_exit(&mut self) {
        #[cfg(unix)]
        {
            let gone = self.pid.is_none_or(|pgid| !group_alive(pgid));
            if gone {
                self.finished = true;
                self.unregister_from_reaper();
            }
        }
        #[cfg(not(unix))]
        {
            // The job handle is unique to this child, so terminating it later can never hit
            // an unrelated process; nothing to track here.
        }
    }

    #[cfg(unix)]
    fn register_with_reaper(&mut self) {
        let (Some(reaper), Some(pgid)) = (crate::reaper::global(), self.pid) else {
            return;
        };
        match reaper.register(pgid) {
            Ok(()) => self.reaper_pgid = Some(pgid),
            Err(error) => {
                tracing::warn!(pgid, %error, "could not register child group with the reaper");
            }
        }
    }

    fn unregister_from_reaper(&mut self) {
        #[cfg(unix)]
        if let (Some(pgid), Some(reaper)) = (self.reaper_pgid.take(), crate::reaper::global())
            && let Err(error) = reaper.unregister(pgid)
        {
            tracing::warn!(pgid, %error, "could not unregister child group from the reaper");
        }
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        if self.kill_on_drop
            && !self.finished
            && let Err(error) = ignore_gone(self.inner.start_kill())
        {
            tracing::warn!(pid = ?self.pid, %error, "could not kill child tree on drop");
        }
        self.unregister_from_reaper();
    }
}

/// Maps "no such process" (the tree already exited) to success.
fn ignore_gone(result: io::Result<()>) -> io::Result<()> {
    match result {
        #[cfg(unix)]
        Err(error) if error.raw_os_error() == Some(libc::ESRCH) => Ok(()),
        other => other,
    }
}

/// Whether any process is left in process group `pgid`.
#[cfg(unix)]
pub(crate) fn group_alive(pgid: u32) -> bool {
    let Ok(pgid) = libc::pid_t::try_from(pgid) else {
        return false;
    };
    if pgid <= 1 {
        return false;
    }
    // SAFETY: signal 0 performs only the existence and permission check; nothing is sent.
    let rc = unsafe { libc::killpg(pgid, 0) };
    rc == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(k, v)| (OsString::from(k), OsString::from(v)))
            .collect()
    }

    #[test]
    fn minimal_lists_the_platform_allowlist() {
        let spec = EnvSpec::minimal();
        assert!(spec.inherit.iter().any(|name| name == "PATH"));
        assert!(spec.set.is_empty());
        if cfg!(windows) {
            assert!(spec.inherit.iter().any(|name| name == "SYSTEMROOT"));
        } else {
            assert!(spec.inherit.iter().any(|name| name == "HOME"));
        }
    }

    #[test]
    fn resolve_keeps_only_allowlisted_and_set_variables() {
        let parent = os(&[
            ("PATH", "/usr/bin"),
            ("HOME", "/home/u"),
            ("HF_TOKEN", "secret"),
            ("LLAMA_ARG_TOOLS", "all"),
            ("GGML_BACKEND_PATH", "/tmp/evil.so"),
        ]);
        let env = EnvSpec::empty()
            .inherit("PATH")
            .inherit("HOME")
            .set("A", "1");
        let resolved = env.resolve_from(parent);
        assert_eq!(
            resolved,
            os(&[("PATH", "/usr/bin"), ("HOME", "/home/u"), ("A", "1")])
        );
    }

    #[test]
    fn set_overrides_inherited_and_earlier_set() {
        let parent = os(&[("PATH", "/usr/bin")]);
        let env = EnvSpec::empty()
            .inherit("PATH")
            .set("PATH", "/opt")
            .set("X", "1")
            .set("X", "2");
        let resolved = env.resolve_from(parent);
        assert_eq!(resolved, os(&[("PATH", "/opt"), ("X", "2")]));
    }

    #[test]
    fn missing_inherited_variables_are_skipped_and_duplicates_collapse() {
        let env = EnvSpec::empty()
            .inherit("NOPE")
            .inherit("PATH")
            .inherit("PATH");
        let resolved = env.resolve_from(os(&[("PATH", "p")]));
        assert_eq!(resolved, os(&[("PATH", "p")]));
    }

    #[test]
    fn debug_output_names_variables_but_hides_values() {
        let spec = SpawnSpec::new("/bin/prog", "/tmp")
            .env(EnvSpec::minimal().set("LLAMA_API_KEY", "very-secret-key"));
        let shown = format!("{spec:?}");
        assert!(!shown.contains("very-secret-key"), "{shown}");
        assert!(shown.contains("LLAMA_API_KEY"), "{shown}");
        assert!(shown.contains("PATH"), "{shown}");
    }

    #[test]
    fn empty_env_resolves_to_nothing() {
        assert!(
            EnvSpec::empty()
                .resolve_from(os(&[("PATH", "p")]))
                .is_empty()
        );
    }

    #[cfg(windows)]
    #[test]
    fn names_compare_case_insensitively_on_windows() {
        let env = EnvSpec::empty().inherit("PATH");
        assert_eq!(
            env.resolve_from(os(&[("Path", "C:\\x")])),
            os(&[("Path", "C:\\x")])
        );
    }

    #[cfg(unix)]
    #[test]
    fn names_compare_case_sensitively_on_unix() {
        let env = EnvSpec::empty().inherit("PATH");
        assert!(env.resolve_from(os(&[("Path", "/x")])).is_empty());
    }

    #[test]
    fn spawn_spec_builder_sets_fields() {
        let spec = SpawnSpec::new("/bin/prog", "/tmp")
            .arg("a")
            .args(["b", "c"])
            .env(EnvSpec::empty())
            .stdin(StdioMode::Piped)
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null);
        assert_eq!(spec.program, PathBuf::from("/bin/prog"));
        assert_eq!(
            spec.args,
            vec![
                OsString::from("a"),
                OsString::from("b"),
                OsString::from("c")
            ]
        );
        assert_eq!(spec.cwd, PathBuf::from("/tmp"));
        assert_eq!(spec.env, EnvSpec::empty());
        assert_eq!(spec.stdin, StdioMode::Piped);
        assert_eq!(spec.stdout, StdioMode::Null);
        assert_eq!(spec.stderr, StdioMode::Null);
    }

    #[test]
    fn spawn_spec_defaults() {
        let spec = SpawnSpec::new("p", "d");
        assert_eq!(spec.env, EnvSpec::minimal());
        assert_eq!(spec.stdin, StdioMode::Null);
        assert_eq!(spec.stdout, StdioMode::Piped);
        assert_eq!(spec.stderr, StdioMode::Piped);
        assert_eq!(spec.confinement, None);
    }

    /// Every entry point applies a confinement before `build`; one that reached it unapplied
    /// (an entry point that forgot the rewrite step) must never run unconfined, in a debug
    /// build or a release build: it gets a command that never starts this program.
    #[test]
    fn build_never_starts_a_confined_spec_that_skipped_the_rewrite() {
        let spec = SpawnSpec::new("harnessui-never-started", ".").confine(Confinement::default());
        let mut wrap = build(&spec, Options::CHILD);
        assert_ne!(
            wrap.command().as_std().get_program(),
            spec.program.as_os_str()
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let error = runtime
            .block_on(async { wrap.spawn().err() })
            .expect("refused");
        assert_eq!(error.kind(), io::ErrorKind::Unsupported, "{error}");
        // The same spec without the confinement is built as asked.
        let mut plain = spec.clone();
        plain.confinement = None;
        let wrap = build(&plain, Options::CHILD);
        assert_eq!(
            wrap.command().as_std().get_program(),
            plain.program.as_os_str()
        );
    }

    #[test]
    fn resolve_program_rejects_relative_paths_and_empty_names() {
        assert_eq!(resolve_program("", None), None);
        assert_eq!(
            resolve_program("sub/prog", Some(OsStr::new("/usr/bin"))),
            None
        );
        assert_eq!(
            resolve_program("./prog", Some(OsStr::new("/usr/bin"))),
            None
        );
        assert_eq!(resolve_program("a\0b", None), None);
    }

    #[cfg(unix)]
    #[test]
    fn resolve_program_searches_the_given_path_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("my-tool");
        std::fs::write(&exe, "#!/bin/sh\n").expect("write");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let found = resolve_program("my-tool", Some(dir.path().as_os_str()));
        assert_eq!(found.as_deref(), Some(exe.as_path()));
        assert_eq!(
            resolve_program("my-tool", Some(OsStr::new("/nonexistent-dir"))),
            None
        );
        assert_eq!(
            resolve_program(exe.to_str().expect("utf8"), None).as_deref(),
            Some(exe.as_path())
        );
        assert!(resolve_program("sh", None).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn resolve_program_ignores_relative_path_entries() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("planted-tool");
        std::fs::write(&exe, "#!/bin/sh\n").expect("write");
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        // The same directory, spelled relative to the current directory: `which` would
        // find the program through it.
        let cwd = std::env::current_dir().expect("cwd");
        let ups = cwd.components().count().saturating_sub(1);
        let relative: PathBuf = std::iter::repeat_n("..", ups)
            .collect::<PathBuf>()
            .join(dir.path().strip_prefix("/").expect("absolute tempdir"));
        assert!(relative.join("planted-tool").is_file(), "{relative:?}");
        let search = std::env::join_paths([relative.as_path(), Path::new("")]).expect("join");
        assert_eq!(resolve_program("planted-tool", Some(&search)), None);
        // With the absolute spelling added, it is found there and only there.
        let search = std::env::join_paths([relative.as_path(), dir.path()]).expect("join");
        assert_eq!(
            resolve_program("planted-tool", Some(&search)).as_deref(),
            Some(exe.as_path())
        );
    }

    #[test]
    fn absolute_search_path_keeps_only_absolute_entries() {
        let root = if cfg!(windows) { r"C:\bin" } else { "/bin" };
        let joined =
            std::env::join_paths([Path::new(""), Path::new("."), Path::new(root)]).expect("join");
        let kept = absolute_search_path(&joined).expect("one entry left");
        assert_eq!(
            std::env::split_paths(&kept).collect::<Vec<_>>(),
            vec![PathBuf::from(root)]
        );
        let relative_only = std::env::join_paths([".", "sub"]).expect("join");
        assert_eq!(absolute_search_path(&relative_only), None);
    }

    #[test]
    fn command_wrap_applies_the_platform_wrappers() {
        let wrap = command_wrap(&SpawnSpec::new("prog", "."));
        assert!(wrap.has_wrap::<KillOnDrop>());
        #[cfg(unix)]
        {
            assert!(wrap.has_wrap::<ProcessGroup>());
            assert!(!wrap.has_wrap::<ProcessSession>());
        }
        #[cfg(windows)]
        {
            assert!(wrap.has_wrap::<JobObject>());
            assert!(wrap.has_wrap::<CreationFlags>());
        }
        let command = wrap.command().as_std();
        assert_eq!(command.get_current_dir(), Some(Path::new(".")));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn try_wait_leaves_the_exit_status_with_std() {
        let sh = resolve_program("sh", None).expect("sh on PATH");
        let spec = SpawnSpec::new(sh, std::env::temp_dir())
            .args(["-c", "exit 3"])
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null);
        let mut child = spawn(spec).expect("spawn sh");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().expect("try_wait") {
                break status;
            }
            assert!(std::time::Instant::now() < deadline, "sh did not exit");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        };
        assert_eq!(status.code(), Some(3));
        // std recorded the status, so a later kill of the leader (Tokio's kill-on-drop)
        // can never signal a reused PID.
        // SAFETY: only reads the native child's recorded status.
        let native = unsafe { child.inner.as_mut().try_inner_child_mut() }.expect("native child");
        assert_eq!(
            native
                .try_wait()
                .expect("std knows the child")
                .map(|s| s.code()),
            Some(Some(3))
        );
        assert_eq!(child.wait().await.expect("wait").code(), Some(3));
        assert_eq!(
            child.try_wait().expect("again").map(|s| s.code()),
            Some(Some(3))
        );
        assert!(child.finished, "the empty group is never signalled again");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn spawn_with_fds_hands_over_exactly_the_named_descriptors() {
        use std::io::{Read, Write};
        let sh = resolve_program("sh", None).expect("sh on PATH");
        // fd 3 is the child's input, fd 4 its output, as Chrome's pipe mode uses them.
        let (child_in, mut app_out) = std::io::pipe().expect("pipe");
        let (mut app_in, child_out) = std::io::pipe().expect("pipe");
        let spec = SpawnSpec::new(sh, std::env::temp_dir())
            .args([
                "-c",
                "read line <&3; echo \"got $line\" >&4; [ -e /dev/fd/5 ] && echo leaked >&4; exit 0",
            ])
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null);
        let mut child = spawn_with_fds(
            spec,
            vec![
                InheritedFd {
                    child_fd: 3,
                    fd: child_in.into(),
                },
                InheritedFd {
                    child_fd: 4,
                    fd: child_out.into(),
                },
            ],
        )
        .expect("spawn with fds");
        app_out.write_all(b"ping\n").expect("write");
        drop(app_out);
        let status = child.wait().await.expect("wait");
        assert!(status.success());
        let mut got = String::new();
        // The app's copy of the child's write end was closed by spawn_with_fds, so this
        // read ends at the child's exit instead of hanging.
        app_in.read_to_string(&mut got).expect("read");
        assert_eq!(got, "got ping\n");
    }

    /// A descriptor left inheritable in the app (a library that opened a file without
    /// `O_CLOEXEC`, or one caught between `pipe()` and `fcntl()` on macOS, where std cannot
    /// create pipes and sockets close-on-exec atomically) never reaches a child.
    #[cfg(unix)]
    #[tokio::test]
    async fn children_never_inherit_descriptors_left_open_on_exec() {
        use std::os::fd::AsRawFd;
        let (r, _w) = std::io::pipe().expect("pipe");
        let fd = r.as_raw_fd();
        // SAFETY: clears the close-on-exec flag of a descriptor this test owns.
        assert_eq!(unsafe { libc::fcntl(fd, libc::F_SETFD, 0) }, 0);
        let sh = resolve_program("sh", None).expect("sh on PATH");
        let script = format!("if [ -e /dev/fd/{fd} ]; then exit 7; fi; exit 0");
        let spec = SpawnSpec::new(sh, std::env::temp_dir())
            .args(["-c", script.as_str()])
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null);
        let status = spawn(spec).expect("spawn").wait().await.expect("wait");
        assert_eq!(status.code(), Some(0), "descriptor {fd} reached the child");
        drop(r);
    }

    /// The loop macOS uses (Linux normally takes close_range), run in this process.
    #[cfg(unix)]
    #[test]
    fn the_descriptor_loop_marks_close_on_exec() {
        use std::os::fd::AsRawFd;
        let (r, _w) = std::io::pipe().expect("pipe");
        let fd = r.as_raw_fd();
        // SAFETY: flag changes on a descriptor this test owns.
        unsafe {
            assert_eq!(libc::fcntl(fd, libc::F_SETFD, 0), 0);
            mark_close_on_exec(fd, fd + 1);
            assert_ne!(libc::fcntl(fd, libc::F_GETFD) & libc::FD_CLOEXEC, 0);
        }
        assert!(descriptor_limit() > fd);
    }

    #[cfg(unix)]
    #[test]
    fn spawn_with_fds_rejects_stdio_numbers_and_duplicates() {
        let (r, w) = std::io::pipe().expect("pipe");
        let error = spawn_with_fds(
            SpawnSpec::new("/bin/true", "/"),
            vec![InheritedFd {
                child_fd: 1,
                fd: r.into(),
            }],
        )
        .expect_err("fd 1 is refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        let (r2, _w2) = std::io::pipe().expect("pipe");
        let error = spawn_with_fds(
            SpawnSpec::new("/bin/true", "/"),
            vec![
                InheritedFd {
                    child_fd: 3,
                    fd: w.into(),
                },
                InheritedFd {
                    child_fd: 3,
                    fd: r2.into(),
                },
            ],
        )
        .expect_err("duplicates are refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[cfg(unix)]
    #[test]
    fn group_alive_rejects_reserved_ids() {
        assert!(!group_alive(0));
        assert!(!group_alive(1));
        assert!(!group_alive(u32::MAX));
    }

    #[cfg(unix)]
    fn busy() -> io::Error {
        io::Error::from_raw_os_error(libc::ETXTBSY)
    }

    #[cfg(unix)]
    #[test]
    fn a_busy_spawn_is_tried_again_until_it_works() {
        let mut calls = 0;
        let result = retry_busy(|| {
            calls += 1;
            if calls <= 2 { Err(busy()) } else { Ok(calls) }
        });
        assert_eq!(result.expect("third try works"), 3);
    }

    #[cfg(unix)]
    #[test]
    fn a_spawn_that_stays_busy_is_tried_six_times_then_fails() {
        let mut calls = 0;
        let started = std::time::Instant::now();
        let error = retry_busy::<()>(|| {
            calls += 1;
            Err(busy())
        })
        .expect_err("still busy");
        assert_eq!(calls, 1 + BUSY_RETRIES);
        assert!(is_busy(&error));
        assert!(started.elapsed() >= BUSY_WAIT * BUSY_RETRIES);
    }

    #[cfg(unix)]
    #[test]
    fn other_spawn_errors_are_not_tried_again() {
        let mut calls = 0;
        let error = retry_busy::<()>(|| {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::NotFound))
        })
        .expect_err("not found");
        assert_eq!(calls, 1);
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    /// The test holds the script open for writing, which makes exec fail with ETXTBSY,
    /// and lets go after 30 ms: the spawn waits it out.
    #[cfg(unix)]
    #[tokio::test]
    async fn spawn_waits_for_a_program_still_open_for_writing() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let script = dir.path().join("engine.sh");
        let mut file = std::fs::File::create(&script).expect("create");
        file.write_all(b"#!/bin/sh\nexit 4\n").expect("write");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let closer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            drop(file);
        });
        let spec = SpawnSpec::new(&script, dir.path())
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null);
        let status = spawn(spec).expect("spawn").wait().await.expect("wait");
        assert_eq!(status.code(), Some(4));
        closer.join().expect("closer");
    }
}
