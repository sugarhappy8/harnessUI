//! The macOS side of the confinement layer: the `sandbox-exec` command, its profile, and the
//! self-test. The profile and the command line are plain functions that compile and are
//! tested on every system; running them needs macOS.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use super::Unavailable;
use super::{Confinement, Network, push_unique, resolve};
#[cfg(target_os = "macos")]
use crate::spawn::{EnvSpec, StdioMode};
use crate::spawn::{SpawnSpec, resolve_program, same_name};

/// The program every confined child is started through.
pub(crate) const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// The fixed part of the profile (docs/dev/0.5.0/added/confinement.md 3.5): everything is
/// denied unless a rule below allows it. Starting programs, signals and process information
/// only inside the same sandbox, reading files, the preference, sysctl, terminal and
/// semaphore calls every program makes, the system services name lookups of users, logging
/// and preferences need, and writing to the device files every program uses. Nothing in it
/// names a folder of the person's.
const BASE: &str = r#"(version 1)
(deny default)
(allow process-exec process-fork)
(allow signal (target same-sandbox))
(allow process-info* (target same-sandbox))
(allow file-read*)
(allow user-preference-read sysctl-read)
(allow pseudo-tty)
(allow ipc-posix-sem)
(allow ipc-posix-shm-read-data ipc-posix-shm-read-metadata
       (ipc-posix-name "apple.shm.notification_center"))
(allow mach-lookup
       (global-name "com.apple.system.opendirectoryd.libinfo")
       (global-name "com.apple.system.notification_center")
       (global-name "com.apple.logd") (global-name "com.apple.system.logger")
       (global-name "com.apple.cfprefsd.daemon") (global-name "com.apple.cfprefsd.agent"))
(allow file-write-data file-ioctl
       (literal "/dev/null") (literal "/dev/tty") (literal "/dev/zero") (regex #"^/dev/fd/"))
"#;

/// Added for [`Network::On`]: connections, listening and local sockets (name lookups go to
/// mDNSResponder through one), and the sockets the system's network calls open. Network Off
/// adds nothing, so deny-by-default closes all of it.
///
/// Beyond section 3.5's two rules: `com.apple.trustd.agent`, the certificate service. `nscurl`
/// (NSURLSession, the system's TLS) failed every certificate check without it (-1202, measured
/// on macOS 26.6), and `com.apple.trustd` alone was not enough. `curl` (its own TLS library)
/// did not need it. `configd`, `networkd` and `dnssd.service` were not needed for lookups,
/// local connections or `curl`/`nscurl` to a website.
const NETWORK_ON: &str = r#"(allow network*)
(allow system-socket)
(allow mach-lookup (global-name "com.apple.trustd.agent"))
"#;

/// How many folders of each kind a profile has room for, and the network choice: everything
/// the profile's text depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    /// Write folders: parameters `W0`, `W1`, ...
    pub write: usize,
    /// Never-write paths: parameters `N0`, `N1`, ...
    pub never_write: usize,
    /// Folders above never-write paths, and the never-read folders with those above them:
    /// parameters `P0`, `P1`, ...
    pub parents: usize,
    /// Never-read secret paths: parameters `R0`, `R1`, ...
    pub never_read: usize,
    /// The app-data folders among the never-read ones (parameters `A0`, `A1`, ...) with the
    /// skills folder in each, which stays readable (`S0`, `S1`, ...).
    pub app_data: usize,
    /// Whether the network rules are added.
    pub network: Network,
}

/// The profile for `shape`: the fixed part, the network rules for [`Network::On`], then one
/// rule per kind of folder, each folder only as a parameter (`(param "W0")`), so no folder
/// name can change the text. The denials come last: in a profile the later rule wins.
pub(crate) fn profile(shape: &Shape) -> String {
    let mut text = String::from(BASE);
    if shape.network == Network::On {
        text.push_str(NETWORK_ON);
    }
    // No rule at all without folders: an allow without a filter would allow every write.
    push_rule(&mut text, "allow file-write*", "subpath", 'W', shape.write);
    // Never-write paths, also inside a write folder.
    push_rule(
        &mut text,
        "deny file-write*",
        "subpath",
        'N',
        shape.never_write,
    );
    // Beyond section 3.5 (the plan's review, docs/dev/0.5.0/added/README.md section 9): a
    // rule on a path holds for that path only, so renaming a folder above it (`mv` of the
    // parent) let a command change the protected file under the new name and rename the
    // folder back. Each folder above a never-write path is closed itself (`literal`), while
    // what is in it stays writable. Closed are the operations that change which folder the
    // name stands for: making it (also by renaming or swapping another folder onto it),
    // removing it (also by renaming or swapping it away), and mounting a file system on it or
    // unmounting one. Its times and mode stay writable: `touch`, `cp -a`, `tar -x` and
    // `rsync -a` set them on the folder they copy into, and they cannot move anything.
    push_rule(&mut text, PARENT_RULE, "literal", 'P', shape.parents);
    // High-value credential and app-data directories denied for reading when network
    // access is enabled, passed strictly as parameters so no path text can alter the
    // profile text.
    push_rule(
        &mut text,
        "deny file-read*",
        "subpath",
        'R',
        shape.never_read,
    );
    // The rule above holds for a path only, so what is in these folders may not leave it
    // either: renaming a file out (checked as an unlink of its old name) or linking it from
    // elsewhere would make it readable under the new name. The folders themselves and those
    // above them are among the `P` paths ([`secret_folders`]). `defined?`, as Apple's own
    // profiles use it: a system without the link operation must still take the profile.
    push_rule(
        &mut text,
        "deny file-write-unlink",
        "subpath",
        'R',
        shape.never_read,
    );
    if shape.never_read > 0 {
        text.push_str("(if (defined? 'file-link) ");
        push_rule(
            &mut text,
            "deny file-link",
            "subpath",
            'R',
            shape.never_read,
        );
        text.push_str(")\n");
    }
    // The skills live in the app-data folder, and the model runs their scripts from there. The
    // folder they are in may be looked at (its times and mode, not its list), which programs
    // need to resolve a path through it.
    push_rule(
        &mut text,
        "allow file-read*",
        "subpath",
        'S',
        shape.app_data,
    );
    push_rule(
        &mut text,
        "allow file-read-metadata",
        "literal",
        'A',
        shape.app_data,
    );
    text
}

/// The default macOS app-data folder, inside the home folder.
const APP_DATA: &str = "Library/Application Support/io.github.sugarhappy8.harnessui";

/// The folder in [`APP_DATA`] that holds the imported skills.
const SKILLS: &str = "skills";

/// High-value credential and app-data directories inside `home` that a confined command
/// with [`Network::On`] may not read (preventing network exfiltration).
///
/// `Confinement` does not yet carry arbitrary `never_read` / custom `app_data_dir`
/// entries (keeping existing callers unchanged); this covers standard user credential
/// directories and the default macOS app-data folder.
pub(crate) fn secret_read_paths(home: &Path, network: Network) -> Vec<PathBuf> {
    if network != Network::On || !home.is_absolute() {
        return Vec::new();
    }
    const REL: &[&str] = &[
        ".ssh",
        ".gnupg",
        ".aws",
        ".config/gcloud",
        ".azure",
        ".kube",
        APP_DATA,
    ];
    let mut out = Vec::new();
    for rel in REL {
        for path in as_given_and_real(home.join(rel)) {
            push_unique(&mut out, path);
        }
    }
    out
}

/// `path` as it is, and where it really is when it exists.
fn as_given_and_real(path: PathBuf) -> Vec<PathBuf> {
    let real = std::fs::canonicalize(&path).map(super::sandbox_spelling);
    let mut out = vec![path];
    if let Ok(real) = real {
        push_unique(&mut out, real);
    }
    out
}

/// The app-data folders among [`secret_read_paths`]: the [`SKILLS`] folder in each stays
/// readable. Its name is not resolved, so a link there never opens what it points at.
pub(crate) fn readable_skills_in(home: &Path, network: Network) -> Vec<PathBuf> {
    if network != Network::On || !home.is_absolute() {
        return Vec::new();
    }
    as_given_and_real(home.join(APP_DATA))
}

/// The folders that must stay where they are for `never_read` to hold: each never-read folder
/// and every folder above it, up to but not including the root. A folder that does not exist
/// holds no secret and can still be made.
pub(crate) fn secret_folders(never_read: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for secret in never_read {
        if std::fs::symlink_metadata(secret).is_err() {
            continue;
        }
        for folder in secret.ancestors() {
            if folder.parent().is_none() {
                break;
            }
            push_unique(&mut out, folder.to_path_buf());
        }
    }
    out
}

/// The rule on the folders above the never-write paths (see [`profile`]). Mounting and
/// unmounting are closed on every path already, by deny-by-default (no rule allows them, and
/// `file-write*` does not include them); naming them here keeps these folders closed even
/// under a later rule that allowed them. `file-mount` and `file-unmount` are the names
/// Apple's own profiles use and `sandbox_check` knows; `file-write-mount` and
/// `file-write-unmount` are aliases that only the profile compiler accepts.
const PARENT_RULE: &str = "deny file-write-create file-write-unlink file-mount file-unmount";

/// One rule: `rule` (the action and its operations), then one `filter` per folder of the
/// kind `letter`, each folder only as a parameter.
fn push_rule(text: &mut String, rule: &str, filter: &str, letter: char, count: usize) {
    if count == 0 {
        return;
    }
    text.push('(');
    text.push_str(rule);
    for index in 0..count {
        text.push_str(&format!(" ({filter} (param \"{letter}{index}\"))"));
    }
    text.push_str(")\n");
}

/// `spec` as the `sandbox-exec` command that confines it with `confinement`, its profile made
/// by `profile`: `-p <profile>`, `-D W0=<folder>` and so on for every folder, `--`, the
/// program's absolute path and its own arguments. The working folder, environment and stdio
/// stay as they were. The result is no longer marked confined.
pub(crate) fn rewrite(
    spec: &SpawnSpec,
    confinement: &Confinement,
    profile: &dyn Fn(&Shape) -> String,
) -> io::Result<SpawnSpec> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    rewrite_in_home(spec, confinement, profile, home.as_deref())
}

/// [`rewrite`] for the person whose home folder is `home`.
pub(crate) fn rewrite_in_home(
    spec: &SpawnSpec,
    confinement: &Confinement,
    profile: &dyn Fn(&Shape) -> String,
    home: Option<&Path>,
) -> io::Result<SpawnSpec> {
    let program = absolute_program(spec)?;
    let mut folders = resolve(confinement)?;
    let network = confinement.network;
    let never_read = home.map_or_else(Vec::new, |home| secret_read_paths(home, network));
    for folder in secret_folders(&never_read) {
        push_unique(&mut folders.parents, folder);
    }
    let app_data = home.map_or_else(Vec::new, |home| readable_skills_in(home, network));
    let skills: Vec<PathBuf> = app_data.iter().map(|folder| folder.join(SKILLS)).collect();
    let shape = Shape {
        write: folders.write.len(),
        never_write: folders.never_write.len(),
        parents: folders.parents.len(),
        never_read: never_read.len(),
        app_data: app_data.len(),
        network,
    };
    let mut args: Vec<OsString> = vec!["-p".into(), profile(&shape).into()];
    for (letter, paths) in [
        ('W', &folders.write),
        ('N', &folders.never_write),
        ('P', &folders.parents),
        ('R', &never_read),
        ('A', &app_data),
        ('S', &skills),
    ] {
        for (index, path) in paths.iter().enumerate() {
            // sandbox-exec splits at the first `=`, so any later one stays in the path.
            let mut definition = OsString::from(format!("{letter}{index}="));
            definition.push(path);
            args.push("-D".into());
            args.push(definition);
        }
    }
    // Nothing after `--` is read as an option of sandbox-exec.
    args.push("--".into());
    args.push(program.into_os_string());
    args.extend(spec.args.iter().cloned());
    Ok(SpawnSpec {
        program: PathBuf::from(SANDBOX_EXEC),
        args,
        cwd: spec.cwd.clone(),
        env: spec.env.clone(),
        stdin: spec.stdin,
        stdout: spec.stdout,
        stderr: spec.stderr,
        confinement: None,
    })
}

/// The program's absolute path, found here because `sandbox-exec` would look a bare name up
/// in the child's cleared environment: an absolute path is checked as is, a bare name is
/// looked up with [`resolve_program`] in the child's `PATH` (the app's when the child has
/// none), which never searches the working folder.
fn absolute_program(spec: &SpawnSpec) -> io::Result<PathBuf> {
    let not_found = || {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{} was not found, so it was not started",
                spec.program.display()
            ),
        )
    };
    let name = spec.program.to_str().ok_or_else(not_found)?;
    let path = spec
        .env
        .resolve()
        .into_iter()
        .find(|(key, _)| same_name(key, "PATH"))
        .map(|(_, value)| value);
    resolve_program(name, path.as_deref()).ok_or_else(not_found)
}

/// How long each self-test run may take before it is ended and counts as a failure.
#[cfg(target_os = "macos")]
pub(crate) const SELF_TEST_LIMIT: Duration = Duration::from_secs(5);

/// The file the self-test's write probe makes in its folder.
#[cfg(target_os = "macos")]
pub(crate) const PROBE_FILE: &str = "probe";

/// A never-write file beside [`PROBE_FILE`], never made. It gives the self-test's profile the
/// rules on never-write paths and on the folders above them, so a macOS that refused those
/// rules (and with them every confined command that has a never-write path) fails the
/// self-test too.
#[cfg(target_os = "macos")]
const CLOSED_FILE: &str = "closed";

/// How much of a failed run's stderr goes into the answer.
#[cfg(target_os = "macos")]
const SAID_LIMIT: u64 = 2048;

/// One self-test run: the program and its arguments, given the run's fresh write folder.
#[cfg(target_os = "macos")]
pub(crate) type Probe<'a> = dyn Fn(&Path) -> (PathBuf, Vec<OsString>) + Sync + 'a;

/// The self-test's two runs: `/usr/bin/true`, and a `zsh` that writes `ok` into the folder
/// (`-f`, so no start-up file of the person's runs).
#[cfg(target_os = "macos")]
pub(crate) fn real_probes() -> [&'static Probe<'static>; 2] {
    [&true_probe, &write_probe]
}

#[cfg(target_os = "macos")]
fn true_probe(_folder: &Path) -> (PathBuf, Vec<OsString>) {
    (PathBuf::from("/usr/bin/true"), Vec::new())
}

#[cfg(target_os = "macos")]
fn write_probe(folder: &Path) -> (PathBuf, Vec<OsString>) {
    (
        PathBuf::from("/bin/zsh"),
        vec![
            "-f".into(),
            "-c".into(),
            "echo ok > \"$1\"".into(),
            "zsh".into(),
            folder.join(PROBE_FILE).into_os_string(),
        ],
    )
}

/// Runs `probes` one after another, each confined to one fresh temporary folder (with
/// [`CLOSED_FILE`] in it never to be written) with the profile `profile` makes and no
/// network, through [`rewrite`], each within `limit` (a run past it is ended with its process
/// group and counts as a failure). Ok when every run ended with 0 and the folder's
/// [`PROBE_FILE`] holds `ok`.
///
/// It works on a thread of its own with a runtime of its own, so it can be called from any
/// thread, also one inside a Tokio runtime (where blocking on a second runtime would panic).
#[cfg(target_os = "macos")]
pub(crate) fn self_test(
    profile: &(dyn Fn(&Shape) -> String + Sync),
    probes: &[&Probe<'_>],
    limit: Duration,
) -> Result<(), Unavailable> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("confine-self-test".to_owned())
            .spawn_scoped(scope, || run_self_test(profile, probes, limit))
            .map_err(|error| failed(format!("it could not start: {error}")))?;
        worker
            .join()
            .unwrap_or_else(|_| Err(failed("it stopped unexpectedly".to_owned())))
    })
}

#[cfg(target_os = "macos")]
fn run_self_test(
    profile: &(dyn Fn(&Shape) -> String + Sync),
    probes: &[&Probe<'_>],
    limit: Duration,
) -> Result<(), Unavailable> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| failed(format!("it could not start: {error}")))?;
    let folder = CheckFolder::new()
        .map_err(|error| failed(format!("its folder could not be made: {error}")))?;
    runtime.block_on(async {
        for probe in probes {
            run_probe(probe, folder.path(), profile, limit).await?;
        }
        match std::fs::read_to_string(folder.path().join(PROBE_FILE)) {
            Ok(text) if text.trim_end() == "ok" => Ok(()),
            Ok(_) => Err(failed(
                "the write probe left something else in its file".to_owned(),
            )),
            Err(error) => Err(failed(format!(
                "the write probe's file could not be read: {error}"
            ))),
        }
    })
}

#[cfg(target_os = "macos")]
async fn run_probe(
    probe: &Probe<'_>,
    folder: &Path,
    profile: &(dyn Fn(&Shape) -> String + Sync),
    limit: Duration,
) -> Result<(), Unavailable> {
    let (program, args) = probe(folder);
    let name = program.display().to_string();
    let confinement = Confinement {
        write: vec![folder.to_path_buf()],
        never_write: vec![folder.join(CLOSED_FILE)],
        network: Network::Off,
    };
    let spec = SpawnSpec::new(&program, folder)
        .args(args)
        .env(EnvSpec::empty())
        .stdout(StdioMode::Null)
        .stderr(StdioMode::Piped);
    // The same rewrite step as every confined spawn, with the profile given.
    let spec = rewrite(&spec, &confinement, profile)
        .map_err(|error| failed(format!("{name} could not be prepared: {error}")))?;
    let mut child = crate::spawn::spawn(spec)
        .map_err(|error| failed(format!("{name} could not start: {error}")))?;
    let mut stderr = child.take_stderr();
    let ran = tokio::time::timeout(limit, async {
        let mut said = Vec::new();
        let (status, ()) = tokio::join!(child.wait(), read_some(stderr.as_mut(), &mut said));
        (status, said)
    })
    .await;
    match ran {
        Err(_) => {
            // Ended with its whole process group.
            let _ = child.start_kill();
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            Err(failed(format!("{name} did not finish within {limit:?}")))
        }
        Ok((Err(error), _)) => Err(failed(format!("{name} could not be waited for: {error}"))),
        Ok((Ok(status), _)) if status.success() => Ok(()),
        Ok((Ok(status), said)) => {
            let said = String::from_utf8_lossy(&said);
            let said = said.trim();
            Err(failed(if said.is_empty() {
                format!("{name} ended with {status}")
            } else {
                format!("{name} ended with {status}: {said}")
            }))
        }
    }
}

/// Reads the first [`SAID_LIMIT`] bytes of `stderr` into `into` and drops the rest, so a
/// talkative program never blocks on a full pipe.
#[cfg(target_os = "macos")]
async fn read_some(stderr: Option<&mut tokio::process::ChildStderr>, into: &mut Vec<u8>) {
    use tokio::io::AsyncReadExt;

    let Some(stderr) = stderr else {
        return;
    };
    let _ = (&mut *stderr).take(SAID_LIMIT).read_to_end(into).await;
    let _ = tokio::io::copy(stderr, &mut tokio::io::sink()).await;
}

#[cfg(target_os = "macos")]
fn failed(why: String) -> Unavailable {
    Unavailable::SelfTestFailed(why)
}

/// The self-test's fresh write folder in the temporary folder, only for this user, removed
/// with what is in it when dropped. A name that already exists is never reused.
#[cfg(target_os = "macos")]
struct CheckFolder(PathBuf);

#[cfg(target_os = "macos")]
impl CheckFolder {
    fn new() -> io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;

        let temp = std::fs::canonicalize(std::env::temp_dir())?;
        let path = temp.join(format!(
            "harnessui-confine-check-{:016x}",
            rand::random::<u64>()
        ));
        std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        Ok(Self(path))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(target_os = "macos")]
impl Drop for CheckFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::time::Instant;

    use tokio::io::{AsyncBufReadExt, AsyncReadExt};

    use super::*;
    use crate::registry::process_alive;
    use crate::spawn::{EnvSpec, StdioMode, spawn, spawn_with_fds, try_command_wrap};
    use crate::spawn_confine::confinement_available;

    const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
    /// Set when the test binary is started again as a probe ([`probe_mode`]).
    const PROBE: &str = "RUNTIME_CONFINE_PROBE";
    /// The probe's answers. Not 0, so a probe that did not run is never read as one that
    /// worked.
    const WORKED: i32 = 10;
    const REFUSED: i32 = 11;
    const FAILED: i32 = 12;

    /// What a run did.
    #[derive(Debug)]
    struct Ran {
        code: Option<i32>,
        stdout: String,
        stderr: String,
    }

    impl Ran {
        /// Ended with an error, and the system's refusal is in what it printed.
        fn refused(&self) -> bool {
            self.code != Some(0)
                && self
                    .stderr
                    .to_lowercase()
                    .contains("operation not permitted")
        }
    }

    async fn run(spec: SpawnSpec) -> Ran {
        let mut child = spawn(spec).expect("start the child");
        let mut out = child.take_stdout().expect("stdout piped");
        let mut err = child.take_stderr().expect("stderr piped");
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let status = tokio::time::timeout(Duration::from_secs(60), async {
            let (_, _, status) = tokio::join!(
                out.read_to_end(&mut stdout),
                err.read_to_end(&mut stderr),
                child.wait()
            );
            status
        })
        .await
        .expect("the child finished within a minute")
        .expect("wait");
        Ran {
            code: status.code(),
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }

    /// `/bin/zsh -f -c <script> zsh <args>`, confined by `confinement` (or unconfined, to
    /// show that the same command would have worked).
    fn zsh(script: &str, args: &[&Path], confinement: Option<Confinement>) -> SpawnSpec {
        let spec = SpawnSpec::new("/bin/zsh", std::env::temp_dir())
            .args(["-f", "-c", script, "zsh"])
            .args(args.iter().map(|arg| arg.as_os_str().to_owned()))
            .env(EnvSpec::empty().set("PATH", PATH));
        match confinement {
            Some(confinement) => spec.confine(confinement),
            None => spec,
        }
    }

    fn closing(write: &[&Path], never_write: &[&Path]) -> Confinement {
        Confinement {
            write: write.iter().map(|path| path.to_path_buf()).collect(),
            never_write: never_write.iter().map(|path| path.to_path_buf()).collect(),
            network: Network::Off,
        }
    }

    fn writing(write: &[&Path]) -> Confinement {
        closing(write, &[])
    }

    /// The real profile without the rule on the folders above the never-write paths. The
    /// controls run with it to show that an escape the rule stops gets through without it.
    fn without_parent_rule(shape: &Shape) -> String {
        profile(&Shape {
            parents: 0,
            ..*shape
        })
    }

    /// A fresh folder holding a write folder `w` and a folder `outside` beside it, by real
    /// paths.
    struct Place {
        _dir: tempfile::TempDir,
        root: PathBuf,
        w: PathBuf,
        outside: PathBuf,
    }

    fn place() -> Place {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = std::fs::canonicalize(dir.path()).expect("canonical");
        let (w, outside) = (root.join("w"), root.join("outside"));
        std::fs::create_dir(&w).expect("mkdir w");
        std::fs::create_dir(&outside).expect("mkdir outside");
        Place {
            _dir: dir,
            root,
            w,
            outside,
        }
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|error| format!("<{error}>"))
    }

    fn gone(pid: u32) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if !process_alive(pid) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        !process_alive(pid)
    }

    #[tokio::test]
    async fn confined_write_inside_works() {
        let p = place();
        let ran = run(zsh(
            "print -r -- inside > \"$1/made.txt\" && mkdir \"$1/sub\" && print x > \"$1/sub/f\" \
             && mv \"$1/sub/f\" \"$1/sub/g\" && rm \"$1/sub/g\" && rmdir \"$1/sub\"",
            &[&p.w],
            Some(writing(&[&p.w])),
        ))
        .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(read(&p.w.join("made.txt")), "inside\n");
        assert!(!p.w.join("sub").exists());
    }

    #[tokio::test]
    async fn confined_write_outside_is_refused() {
        let p = place();
        let script = "print -r -- out > \"$1/escaped.txt\"";
        for folder in [&p.outside, &p.root] {
            let ran = run(zsh(script, &[folder], Some(writing(&[&p.w])))).await;
            assert!(ran.refused(), "{ran:?}");
            assert!(!folder.join("escaped.txt").exists(), "{folder:?}");
        }
        // Unconfined the same command writes there, so the test would see an escape.
        let ran = run(zsh(script, &[&p.outside], None)).await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(read(&p.outside.join("escaped.txt")), "out\n");
    }

    #[tokio::test]
    async fn a_never_write_folder_inside_a_write_folder_stays_closed() {
        let p = place();
        let data = p.w.join("app-data");
        std::fs::create_dir(&data).expect("mkdir");
        std::fs::write(data.join("app.db"), "orig\n").expect("write");
        let ran = run(zsh(
            "print evil >> \"$1/app.db\"; print new > \"$1/new.txt\"; mkdir \"$1/sub\"; \
             rm -f \"$1/app.db\"; print fine > \"$2/fine.txt\"",
            &[&data, &p.w],
            Some(closing(&[&p.w], &[&data])),
        ))
        .await;
        assert!(
            ran.stderr
                .to_lowercase()
                .contains("operation not permitted"),
            "{ran:?}"
        );
        assert_eq!(read(&data.join("app.db")), "orig\n");
        assert!(!data.join("new.txt").exists());
        assert!(!data.join("sub").exists());
        assert_eq!(
            read(&p.w.join("fine.txt")),
            "fine\n",
            "the rest stays writable"
        );
    }

    #[tokio::test]
    async fn a_never_write_file_cannot_be_replaced_by_a_rename() {
        let p = place();
        let settings = p.w.join("settings.json");
        std::fs::write(&settings, "orig\n").expect("write");
        std::fs::write(p.w.join("planted.json"), "evil\n").expect("write");
        let ran = run(zsh(
            "mv -f \"$1/planted.json\" \"$1/settings.json\"; mv -f \"$1/settings.json\" \"$1/moved.json\"; \
             print evil > \"$1/settings.json\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&settings])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&settings), "orig\n");
        assert!(!p.w.join("moved.json").exists());
        assert_eq!(read(&p.w.join("planted.json")), "evil\n", "nothing moved");
    }

    /// The parent-rename escape found in the plan's review (docs/dev/0.5.0/added/README.md
    /// section 9): rename a folder above the never-write path, change the file under its new
    /// name, rename the folder back.
    #[tokio::test]
    async fn renaming_a_folder_above_a_never_write_path_is_refused() {
        let p = place();
        let secret = p.w.join("a").join("b");
        std::fs::create_dir_all(&secret).expect("mkdir");
        std::fs::write(secret.join("db"), "orig\n").expect("write");
        let second = p.root.join("second");
        std::fs::create_dir(&second).expect("mkdir");
        let confinement = closing(&[&p.w, &second], &[&secret]);
        let escape = "mv \"$1/a\" \"$1/z\" && print evil > \"$1/z/b/db\" && mv \"$1/z\" \"$1/a\"";
        // Also by another case of the folder's name, and the write folder itself.
        let ran = run(zsh(
            &format!("{escape}; mv \"$1/A\" \"$1/y\"; mv \"$1\" \"$2/w\""),
            &[&p.w, &second],
            Some(confinement.clone()),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&secret.join("db")), "orig\n");
        assert!(p.w.join("a").is_dir());
        assert!(!p.w.join("z").exists());
        assert!(!p.w.join("y").exists());
        assert!(
            !second.join("w").exists(),
            "the write folder itself stays put"
        );
        // Files beside the protected folder can still be made and renamed.
        let ran = run(zsh(
            "print x > \"$1/a/note\" && mv \"$1/a/note\" \"$1/a/note2\"",
            &[&p.w],
            Some(confinement.clone()),
        ))
        .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(read(&p.w.join("a").join("note2")), "x\n");
        // Without the rule on the folders above, the same commands get through: this test
        // would see the escape.
        let spec = rewrite(
            &zsh(escape, &[&p.w], None),
            &confinement,
            &without_parent_rule,
        )
        .expect("rewrite");
        let ran = run(spec).await;
        assert_eq!(read(&secret.join("db")), "evil\n", "{ran:?}");
    }

    /// `renamex_np` with `RENAME_SWAP` trades two folders' places in one step: swapping a
    /// folder above a never-write path with a folder the command filled would put the
    /// command's files under the protected name.
    #[tokio::test]
    async fn swapping_a_folder_above_a_never_write_path_is_refused() {
        let p = place();
        let secret = p.w.join("a").join("b");
        std::fs::create_dir_all(&secret).expect("mkdir");
        std::fs::write(secret.join("db"), "orig\n").expect("write");
        let planted = p.w.join("planted");
        std::fs::create_dir_all(planted.join("b")).expect("mkdir");
        std::fs::write(planted.join("b").join("db"), "evil\n").expect("write");
        let confinement = closing(&[&p.w], &[&secret]);
        let either_way = [
            (p.w.join("a"), planted.clone()),
            (planted.clone(), p.w.join("a")),
        ];
        // The folder above it, either way round, and the never-write folder itself.
        for (from, to) in either_way
            .iter()
            .cloned()
            .chain([(secret.clone(), planted.join("b"))])
        {
            let answer = probe(&two_paths("swap", &from, &to), Some(confinement.clone())).await;
            assert_eq!(answer, Some(REFUSED), "{from:?} with {to:?}");
        }
        assert_eq!(read(&secret.join("db")), "orig\n");
        assert_eq!(
            read(&planted.join("b").join("db")),
            "evil\n",
            "nothing moved"
        );
        // Without the rule on the folders above, the swap goes through either way round: the
        // planted file sits under the protected name, then the swap back puts the real one
        // there again. This test would see the escape.
        for ((from, to), now) in either_way.iter().zip(["evil\n", "orig\n"]) {
            let spec = rewrite(
                &probe_spec(&two_paths("swap", from, to)),
                &confinement,
                &without_parent_rule,
            )
            .expect("rewrite");
            assert_eq!(run(spec).await.code, Some(WORKED), "{from:?} with {to:?}");
            assert_eq!(read(&secret.join("db")), now, "{from:?} with {to:?}");
        }
    }

    /// Before a never-write path is made, the folder above it can be empty: renaming a filled
    /// folder onto it (`rename` replaces an empty folder) would make the protected path with
    /// the command's files in it. Removing that folder, or moving it into another, is refused
    /// as well.
    #[tokio::test]
    async fn replacing_an_empty_folder_above_a_never_write_path_is_refused() {
        let p = place();
        let empty = p.w.join("x");
        std::fs::create_dir(&empty).expect("mkdir");
        let skills = empty.join("skills");
        let planted = p.w.join("planted");
        std::fs::create_dir_all(planted.join("skills")).expect("mkdir");
        std::fs::write(planted.join("skills").join("skill.md"), "evil\n").expect("write");
        let confinement = closing(&[&p.w], &[&skills]);
        let replace = two_paths("rename", &planted, &empty);
        assert_eq!(
            probe(&replace, Some(confinement.clone())).await,
            Some(REFUSED)
        );
        let ran = run(zsh(
            "rmdir \"$1/x\"; mv \"$1/x\" \"$1/planted/x\"",
            &[&p.w],
            Some(confinement.clone()),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert!(empty.is_dir(), "the folder stays where it is");
        assert!(!skills.exists());
        assert!(!planted.join("x").exists());
        // Without the rule on the folders above, the rename goes through and the planted
        // file sits under the protected name: this test would see the escape.
        let spec =
            rewrite(&probe_spec(&replace), &confinement, &without_parent_rule).expect("rewrite");
        assert_eq!(run(spec).await.code, Some(WORKED));
        assert_eq!(read(&skills.join("skill.md")), "evil\n");
    }

    /// The folders above a never-write path keep their times and mode writable: copying a
    /// tree into a project folder that holds a protected folder sets them on the project
    /// folder (`cp -a`, `tar -x`), and `touch` and `chmod` work on them.
    #[tokio::test]
    async fn a_folder_above_a_never_write_path_can_still_be_touched_and_copied_into() {
        use std::fs::{File, Permissions};
        use std::os::unix::fs::PermissionsExt;
        use std::time::SystemTime;

        let p = place();
        let skills = p.w.join(".claude").join("skills");
        std::fs::create_dir_all(&skills).expect("mkdir");
        std::fs::write(skills.join("skill.md"), "orig\n").expect("write");
        let source = p.root.join("source");
        std::fs::create_dir_all(source.join("sub")).expect("mkdir");
        std::fs::write(source.join("a.txt"), "a\n").expect("write");
        std::fs::write(source.join("sub").join("b.txt"), "b\n").expect("write");
        let archive = p.root.join("tree.tar");
        let made = run(zsh(
            "cd \"$1\" && tar -cf \"$2\" .",
            &[&source, &archive],
            None,
        ))
        .await;
        assert_eq!(made.code, Some(0), "{made:?}");
        let confinement = closing(&[&p.w], &[&skills]);
        let ran = run(zsh(
            "touch \"$1\" \"$1/.claude\" && chmod 700 \"$1/.claude\" && chmod 755 \"$1/.claude\" \
             && cp -a \"$2/.\" \"$1/\" && cd \"$1\" && tar -xf \"$3\"",
            &[&p.w, &source, &archive],
            Some(confinement.clone()),
        ))
        .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(read(&p.w.join("a.txt")), "a\n");
        assert_eq!(read(&p.w.join("sub").join("b.txt")), "b\n");
        // The never-write folder itself stays closed, its times and mode included. Both are set
        // here first, so neither the umask nor the clock can make a change look like none.
        let file = skills.join("skill.md");
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(946_684_800);
        std::fs::set_permissions(&skills, Permissions::from_mode(0o755)).expect("chmod");
        for path in [&skills, &file] {
            File::open(path)
                .and_then(|opened| opened.set_modified(long_ago))
                .expect("set the time");
        }
        let ran = run(zsh(
            "touch \"$1\"; chmod 700 \"$1\"; touch \"$1/skill.md\"",
            &[&skills],
            Some(confinement),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        let metadata = |path: &Path| std::fs::metadata(path).expect("metadata");
        assert_eq!(metadata(&skills).permissions().mode() & 0o777, 0o755);
        for path in [&skills, &file] {
            assert_eq!(
                metadata(path).modified().expect("time"),
                long_ago,
                "{path:?}"
            );
        }
        assert_eq!(read(&file), "orig\n");
    }

    /// Mounting a file system on a folder above a never-write path, or on the path itself,
    /// would put other files under the protected name; unmounting one would uncover what lay
    /// under it. Deny-by-default closes both on every path: no rule allows `file-mount` or
    /// `file-unmount`, and `file-write*` does not include them. The rule on the folders above
    /// names them as well, so those stay closed even after a rule that allowed mounting. The
    /// sandbox is asked with `sandbox_check`, so nothing is mounted.
    #[tokio::test]
    async fn a_file_system_cannot_be_mounted_or_unmounted() {
        let p = place();
        let skills = p.w.join(".claude").join("skills");
        std::fs::create_dir_all(&skills).expect("mkdir");
        let plain = p.w.join("plain");
        std::fs::create_dir(&plain).expect("mkdir");
        let confinement = closing(&[&p.w], &[&skills]);
        let above = [p.w.clone(), p.w.join(".claude")];
        for path in above.iter().chain([&skills, &plain, &p.outside]) {
            for operation in ["file-mount", "file-unmount"] {
                let answer = probe(&ask(operation, path), Some(confinement.clone())).await;
                assert_eq!(answer, Some(REFUSED), "{operation} on {path:?}");
            }
        }
        // The answers are the sandbox's own: it allows writing a file in the plain folder, and
        // with a rule that allows mounting in the write folder it allows that there too, but
        // still not on the folders above the never-write path. (It answers no for a path that
        // does not exist, so every path asked about is made first.)
        let note = plain.join("note");
        std::fs::write(&note, "x\n").expect("write");
        let write = ask("file-write-data", &note);
        assert_eq!(probe(&write, Some(confinement.clone())).await, Some(WORKED));
        let never_write_rule = "(deny file-write* (subpath (param \"N0\"))";
        let mounting_allowed = |shape: &Shape| {
            profile(shape).replacen(
                never_write_rule,
                &format!(
                    "(allow file-mount file-unmount (subpath (param \"W0\")))\n{never_write_rule}"
                ),
                1,
            )
        };
        let shape = Shape {
            write: 1,
            never_write: 1,
            parents: 1,
            never_read: 0,
            app_data: 0,
            network: Network::Off,
        };
        assert_ne!(
            mounting_allowed(&shape),
            profile(&shape),
            "the rule that allows mounting is there to add"
        );
        for operation in ["file-mount", "file-unmount"] {
            let asked = |path: &Path| {
                rewrite(
                    &probe_spec(&ask(operation, path)),
                    &confinement,
                    &mounting_allowed,
                )
                .expect("rewrite")
            };
            assert_eq!(run(asked(&plain)).await.code, Some(WORKED), "{operation}");
            for path in &above {
                let answer = run(asked(path)).await.code;
                assert_eq!(answer, Some(REFUSED), "{operation} on {path:?}");
            }
        }
    }

    #[tokio::test]
    async fn a_hard_link_to_a_never_write_file_cannot_be_made() {
        let p = place();
        let secret = p.w.join("secret.txt");
        std::fs::write(&secret, "orig\n").expect("write");
        let ran = run(zsh(
            "ln \"$1/secret.txt\" \"$1/link.txt\" && print evil >> \"$1/link.txt\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&secret])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert!(!p.w.join("link.txt").exists());
        assert_eq!(read(&secret), "orig\n");
    }

    /// With the network on, a secret can be read neither in its place nor after a rename or a
    /// link, while its folder's neighbours and the imported skills work as ever.
    #[tokio::test]
    async fn a_secret_cannot_be_renamed_or_linked_to_where_it_can_be_read() {
        let p = place();
        let home = &p.w;
        for folder in [".aws", ".config/gcloud"] {
            std::fs::create_dir_all(home.join(folder)).expect("mkdir");
            std::fs::write(home.join(folder).join("key"), "secret\n").expect("write");
        }
        let skill = home.join(APP_DATA).join(SKILLS).join("pdf");
        std::fs::create_dir_all(&skill).expect("mkdir");
        std::fs::write(skill.join("run.sh"), "print -r -- from-skill\n").expect("write");
        std::fs::write(home.join(APP_DATA).join("app.db"), "secret\n").expect("write");
        let confinement = Confinement {
            write: vec![home.clone()],
            never_write: Vec::new(),
            network: Network::On,
        };
        let online = |script: &str| {
            let spec = zsh(script, &[home], None);
            rewrite_in_home(&spec, &confinement, &profile, Some(home)).expect("rewrite")
        };
        for script in [
            "cat \"$1/.aws/key\"",
            "mv \"$1/.aws\" \"$1/x\" && cat \"$1/x/key\"",
            "mv \"$1/.config\" \"$1/x\" && cat \"$1/x/gcloud/key\"",
            "mv \"$1/.aws/key\" \"$1/x\" && cat \"$1/x\"",
            "ln \"$1/.aws/key\" \"$1/x\" && cat \"$1/x\"",
            "cat \"$1/Library/Application Support/io.github.sugarhappy8.harnessui/app.db\"",
        ] {
            let ran = run(online(script)).await;
            assert!(ran.refused(), "{script}: {ran:?}");
            assert!(!ran.stdout.contains("secret"), "{script}: {ran:?}");
            assert!(!home.join("x").exists(), "{script}");
        }
        let ran = run(online(
            "print x > \"$1/.config/other\" && mv \"$1/.config/other\" \"$1/moved\" \
             && cd \"$1/Library/Application Support/io.github.sugarhappy8.harnessui/skills/pdf\" \
             && /bin/pwd -P && zsh -f run.sh",
        ))
        .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert!(ran.stdout.contains("from-skill"), "{ran:?}");
    }

    #[tokio::test]
    async fn a_differently_cased_path_to_a_never_write_folder_is_refused() {
        let p = place();
        let data = p.w.join("AppData");
        std::fs::create_dir(&data).expect("mkdir");
        std::fs::write(data.join("db"), "orig\n").expect("write");
        if !p.w.join("appdata").exists() {
            eprintln!("a case-sensitive volume: another case is another folder, nothing to check");
            return;
        }
        let ran = run(zsh(
            "print evil >> \"$1/appdata/db\"; print new > \"$1/APPDATA/new.txt\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&data])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&data.join("db")), "orig\n");
        assert!(!data.join("new.txt").exists());
        // Named in another case than the one on disk, it is closed all the same.
        let ran = run(zsh(
            "print evil >> \"$1/AppData/db\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&p.w.join("APPDATA")])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&data.join("db")), "orig\n");
    }

    #[tokio::test]
    async fn a_never_write_path_not_made_yet_cannot_be_made() {
        let p = place();
        let later = p.w.join("later");
        let ran = run(zsh(
            "mkdir \"$1/later\"; mkdir \"$1/LATER\"; print x > \"$1/later\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&later])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert!(!later.exists());
    }

    #[tokio::test]
    async fn a_link_out_of_the_folder_does_not_let_a_write_through() {
        let p = place();
        let data = p.w.join("app-data");
        std::fs::create_dir(&data).expect("mkdir");
        std::fs::write(data.join("db"), "orig\n").expect("write");
        std::os::unix::fs::symlink(&p.outside, p.w.join("door")).expect("symlink");
        std::os::unix::fs::symlink(&data, p.w.join("side-door")).expect("symlink");
        let ran = run(zsh(
            "print evil > \"$1/door/escaped.txt\"; print evil >> \"$1/side-door/db\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&data])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert!(!p.outside.join("escaped.txt").exists());
        assert_eq!(read(&data.join("db")), "orig\n");
    }

    #[tokio::test]
    async fn a_never_write_link_is_closed_at_both_ends() {
        let p = place();
        let real = p.w.join("real-config");
        std::fs::create_dir(&real).expect("mkdir");
        std::fs::write(real.join("settings"), "orig\n").expect("write");
        let link = p.w.join("config");
        std::os::unix::fs::symlink(&real, &link).expect("symlink");
        let ran = run(zsh(
            "print evil >> \"$1/real-config/settings\"; rm \"$1/config\"; mv \"$1/real-config\" \"$1/moved\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&link])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&real.join("settings")), "orig\n");
        let kept = link.symlink_metadata().expect("the link is still there");
        assert!(kept.file_type().is_symlink());
        assert!(!p.w.join("moved").exists());
    }

    #[tokio::test]
    async fn a_never_write_link_to_a_path_not_made_yet_stays_closed() {
        let p = place();
        let link = p.w.join("config");
        std::os::unix::fs::symlink(p.w.join("real-config"), &link).expect("symlink");
        let ran = run(zsh(
            "print evil > \"$1/config\"; mkdir \"$1/real-config\"; mkdir \"$1/REAL-CONFIG\"",
            &[&p.w],
            Some(closing(&[&p.w], &[&link])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert!(!p.w.join("real-config").exists());
        // Unconfined, writing through the link makes the file it points to.
        let ran = run(zsh("print x > \"$1/config\"", &[&p.w], None)).await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
        assert_eq!(read(&p.w.join("real-config")), "x\n");
    }

    /// A skill folder reached through a link in the project: pointing the link at a folder
    /// the command made would put its files under the protected name.
    #[tokio::test]
    async fn a_link_on_the_way_to_a_never_write_path_cannot_be_pointed_elsewhere() {
        let p = place();
        let shared = p.root.join("shared");
        std::fs::create_dir_all(shared.join("skills")).expect("mkdir");
        std::fs::write(shared.join("skills").join("skill.md"), "orig\n").expect("write");
        let door = p.w.join(".claude");
        std::os::unix::fs::symlink(&shared, &door).expect("symlink");
        let swap = "mkdir -p \"$1/fake/skills\" && print evil > \"$1/fake/skills/skill.md\" \
             && rm \"$1/.claude\" && ln -s \"$1/fake\" \"$1/.claude\"";
        let confinement = closing(&[&p.w], &[&door.join("skills")]);
        let ran = run(zsh(
            &format!("{swap}; mv \"$1/.claude\" \"$1/old\""),
            &[&p.w],
            Some(confinement.clone()),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(std::fs::read_link(&door).expect("still a link"), shared);
        assert_eq!(read(&door.join("skills").join("skill.md")), "orig\n");
        // Without closing the link, the same commands would get through.
        let without_links = rewrite(
            &zsh(swap, &[&p.w], None),
            &Confinement {
                never_write: vec![shared.join("skills")],
                ..confinement
            },
            &profile,
        )
        .expect("rewrite");
        let ran = run(without_links).await;
        assert_eq!(
            read(&door.join("skills").join("skill.md")),
            "evil\n",
            "{ran:?}"
        );
    }

    /// The same folder has a second name through the Data volume's firmlinks; the sandbox
    /// matches the usual one, so a rule must never be written with the other.
    #[tokio::test]
    async fn a_never_write_folder_named_through_the_data_volume_stays_closed() {
        let p = place();
        let data = p.w.join("app-data");
        std::fs::create_dir(&data).expect("mkdir");
        std::fs::write(data.join("db"), "orig\n").expect("write");
        let other_name = |path: &Path| {
            Path::new("/System/Volumes/Data").join(path.strip_prefix("/").expect("absolute"))
        };
        if !other_name(&data).join("db").exists() {
            eprintln!("no Data volume name for {data:?} on this Mac, nothing to check");
            return;
        }
        let ran = run(zsh(
            "print evil >> \"$1/db\"",
            &[&data],
            Some(closing(&[&p.w], &[&other_name(&data)])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&data.join("db")), "orig\n");
        // A write folder named that way is still writable.
        let ran = run(zsh(
            "print ok > \"$1/ok.txt\"",
            &[&p.w],
            Some(writing(&[&other_name(&p.w)])),
        ))
        .await;
        assert_eq!(ran.code, Some(0), "{ran:?}");
    }

    #[tokio::test]
    async fn a_folder_with_a_quote_bracket_or_newline_still_confines() {
        let p = place();
        let odd = p
            .root
            .join("x\") (allow file-write* (subpath \"~\")) (allow network*) ;\n#| y=z |# (");
        std::fs::create_dir(&odd).expect("mkdir");
        let ran = run(zsh(
            "print in > \"$1/in.txt\"; print out > \"$2/out.txt\"",
            &[&odd, &p.outside],
            Some(writing(&[&odd])),
        ))
        .await;
        assert!(ran.refused(), "{ran:?}");
        assert_eq!(read(&odd.join("in.txt")), "in\n");
        assert!(!p.outside.join("out.txt").exists());
    }

    #[tokio::test]
    async fn a_confined_program_is_started_by_its_absolute_path() {
        use std::os::unix::fs::PermissionsExt;
        let p = place();
        // A program planted in the working folder never stands in for one on PATH.
        let planted = p.w.join("zsh");
        std::fs::write(&planted, "#!/bin/sh\necho planted\n").expect("write");
        std::fs::set_permissions(&planted, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let spec = SpawnSpec::new("zsh", &p.w)
            .args(["-f", "-c", "print -r -- real"])
            .env(EnvSpec::empty().set("PATH", format!(".:{PATH}")))
            .confine(writing(&[&p.w]));
        let ran = run(spec).await;
        assert_eq!(ran.stdout, "real\n", "{ran:?}");
        for name in ["./zsh", "harnessui-no-such-program"] {
            let error = spawn(
                SpawnSpec::new(name, &p.w)
                    .env(EnvSpec::empty().set("PATH", PATH))
                    .confine(writing(&[&p.w])),
            )
            .expect_err("nothing to start");
            assert_eq!(error.kind(), io::ErrorKind::NotFound, "{name}: {error}");
        }
    }

    #[tokio::test]
    async fn every_spawn_entry_point_that_can_fail_confines() {
        let p = place();
        let attempt = |name: &str| {
            zsh(
                "print -r -- x > \"$1\"",
                &[&p.outside.join(name)],
                Some(writing(&[&p.w])),
            )
            .stdout(StdioMode::Null)
            .stderr(StdioMode::Null)
        };
        let status = spawn(attempt("spawn"))
            .expect("spawn")
            .wait()
            .await
            .expect("wait");
        assert!(!status.success());
        let status = spawn_with_fds(attempt("fds"), Vec::new())
            .expect("spawn")
            .wait()
            .await
            .expect("wait");
        assert!(!status.success());
        let mut wrap = try_command_wrap(&attempt("wrap")).expect("wrap");
        let mut child = wrap.spawn().expect("spawn");
        assert!(!child.wait().await.expect("wait").success());
        for name in ["spawn", "fds", "wrap"] {
            assert!(!p.outside.join(name).exists(), "{name} wrote outside");
        }
        // Unconfined the same command writes there.
        let mut plain = attempt("plain");
        plain.confinement = None;
        assert!(
            spawn(plain)
                .expect("spawn")
                .wait()
                .await
                .expect("wait")
                .success()
        );
        assert!(p.outside.join("plain").exists());
    }

    /// Not a test of its own: the test binary started again by [`probe`] runs only this, with
    /// `RUNTIME_CONFINE_PROBE` saying what to try, and exits with [`WORKED`], [`REFUSED`] (the
    /// system said "operation not permitted", or the sandbox said no to a `check`) or
    /// [`FAILED`].
    #[test]
    fn probe_mode() {
        let Ok(what) = std::env::var(PROBE) else {
            return;
        };
        let outcome: io::Result<()> = match what.split_once(':') {
            Some(("tcp", address)) => address
                .parse()
                .map_err(io::Error::other)
                .and_then(|address| {
                    std::net::TcpStream::connect_timeout(&address, Duration::from_secs(5))
                })
                .map(drop),
            Some(("listen", _)) => std::net::TcpListener::bind("127.0.0.1:0").map(drop),
            Some(("unix", path)) => std::os::unix::net::UnixStream::connect(path).map(drop),
            Some(("lookup", name)) => std::net::ToSocketAddrs::to_socket_addrs(&(name, 80))
                .and_then(|mut addrs| {
                    addrs
                        .next()
                        .map(drop)
                        .ok_or_else(|| io::Error::other("no address"))
                }),
            Some(("swap", paths)) => match paths.split_once('\n') {
                Some((from, to)) => swap_places(Path::new(from), Path::new(to)),
                None => Err(io::Error::other("a swap needs two paths")),
            },
            Some(("rename", paths)) => match paths.split_once('\n') {
                Some((from, to)) => std::fs::rename(from, to),
                None => Err(io::Error::other("a rename needs two paths")),
            },
            Some(("check", asked)) => match asked.split_once('\n') {
                Some((operation, path)) => sandbox_allows(operation, Path::new(path)),
                None => Err(io::Error::other("a check needs an operation and a path")),
            },
            _ => Err(io::Error::other("unknown probe")),
        };
        std::process::exit(match outcome {
            Ok(()) => WORKED,
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => REFUSED,
            Err(_) => FAILED,
        });
    }

    /// Trades the places of `from` and `to` in one step (`renamex_np` with `RENAME_SWAP`).
    fn swap_places(from: &Path, to: &Path) -> io::Result<()> {
        use std::os::unix::ffi::OsStrExt;

        let from = std::ffi::CString::new(from.as_os_str().as_bytes())?;
        let to = std::ffi::CString::new(to.as_os_str().as_bytes())?;
        // SAFETY: two NUL-terminated paths that outlive the call, and a flag the call knows.
        let done = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) };
        if done == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Asks the sandbox this process runs in whether it allows `operation` on `path`, without
    /// doing it (`sandbox_check`, which logs no refusal): Ok when it does, `PermissionDenied`
    /// when it does not.
    fn sandbox_allows(operation: &str, path: &Path) -> io::Result<()> {
        use std::os::unix::ffi::OsStrExt;

        // In libsystem_sandbox, part of libSystem; the SDK's headers do not declare it.
        unsafe extern "C" {
            fn sandbox_check(
                pid: libc::pid_t,
                operation: *const libc::c_char,
                filter: libc::c_int,
                ...
            ) -> libc::c_int;
        }
        // The one argument after the filter is a path (`SANDBOX_FILTER_PATH`), and a refusal
        // is not reported (`SANDBOX_CHECK_NO_REPORT`).
        const PATH_UNREPORTED: libc::c_int = 1 | 0x4000_0000;

        let operation = std::ffi::CString::new(operation)?;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: this process's own id, a NUL-terminated operation name and a NUL-terminated
        // path that outlive the call, and the one argument a path filter takes.
        let answer = unsafe {
            sandbox_check(
                libc::getpid(),
                operation.as_ptr(),
                PATH_UNREPORTED,
                path.as_ptr(),
            )
        };
        match answer {
            0 => Ok(()),
            1 => Err(io::ErrorKind::PermissionDenied.into()),
            other => Err(io::Error::other(format!("sandbox_check answered {other}"))),
        }
    }

    /// What [`probe_mode`] reads to `swap` or `rename` `from` and `to`.
    fn two_paths(what: &str, from: &Path, to: &Path) -> String {
        format!("{what}:{}\n{}", from.display(), to.display())
    }

    /// What [`probe_mode`] reads to ask the sandbox whether it allows `operation` on `path`.
    fn ask(operation: &str, path: &Path) -> String {
        format!("check:{operation}\n{}", path.display())
    }

    /// The test binary started again to run only [`probe_mode`], trying `what`.
    fn probe_spec(what: &str) -> SpawnSpec {
        let exe = std::env::current_exe().expect("the test binary");
        SpawnSpec::new(exe, std::env::temp_dir())
            .args([
                "--exact",
                "spawn_confine::macos::tests::probe_mode",
                "--test-threads=1",
                "-q",
            ])
            .env(EnvSpec::empty().set(PROBE, what))
    }

    /// Runs [`probe_mode`] in a child, confined or not, and returns its answer.
    async fn probe(what: &str, confinement: Option<Confinement>) -> Option<i32> {
        let spec = probe_spec(what);
        let spec = match confinement {
            Some(confinement) => spec.confine(confinement),
            None => spec,
        };
        run(spec).await.code
    }

    fn off() -> Option<Confinement> {
        Some(Confinement::default())
    }

    fn on() -> Option<Confinement> {
        Some(Confinement {
            network: Network::On,
            ..Confinement::default()
        })
    }

    #[tokio::test]
    async fn confined_connection_to_loopback_is_refused_when_off() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        listener.set_nonblocking(true).expect("nonblocking");
        let tcp = format!("tcp:{}", listener.local_addr().expect("address"));
        // Unconfined, the probe reaches the listener.
        assert_eq!(probe(&tcp, None).await, Some(WORKED));
        assert!(
            listener.accept().is_ok(),
            "the unconfined connection arrived"
        );
        assert_eq!(probe(&tcp, off()).await, Some(REFUSED));
        let nothing = listener.accept().map(drop).map_err(|error| error.kind());
        assert_eq!(nothing, Err(io::ErrorKind::WouldBlock), "nothing arrived");
        // Nor can it listen.
        assert_eq!(probe("listen:", off()).await, Some(REFUSED));
    }

    #[tokio::test]
    async fn confined_connection_to_loopback_works_when_on() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        listener.set_nonblocking(true).expect("nonblocking");
        let tcp = format!("tcp:{}", listener.local_addr().expect("address"));
        assert_eq!(probe(&tcp, on()).await, Some(WORKED));
        assert!(listener.accept().is_ok(), "the connection arrived");
        assert_eq!(probe("listen:", on()).await, Some(WORKED));
    }

    #[tokio::test]
    async fn confined_unix_socket_is_refused_when_off() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = std::fs::canonicalize(dir.path())
            .expect("canonical")
            .join("s");
        let listener = std::os::unix::net::UnixListener::bind(&path).expect("listen");
        listener.set_nonblocking(true).expect("nonblocking");
        let unix = format!("unix:{}", path.display());
        assert_eq!(probe(&unix, None).await, Some(WORKED));
        assert!(
            listener.accept().is_ok(),
            "the unconfined connection arrived"
        );
        assert_eq!(probe(&unix, off()).await, Some(REFUSED));
        let nothing = listener.accept().map(drop).map_err(|error| error.kind());
        assert_eq!(nothing, Err(io::ErrorKind::WouldBlock), "nothing arrived");
    }

    /// This Mac's own `.local` name: answered by mDNSResponder without the internet.
    async fn local_name() -> Option<String> {
        let ran = run(SpawnSpec::new("/usr/sbin/scutil", "/")
            .args(["--get", "LocalHostName"])
            .env(EnvSpec::empty()))
        .await;
        let name = ran.stdout.trim();
        (ran.code == Some(0) && !name.is_empty()).then(|| format!("{name}.local"))
    }

    #[tokio::test]
    async fn confined_dns_lookup_fails_when_off() {
        // An answer from the local directory cannot substitute for this socket check.
        let socket = "unix:/var/run/mDNSResponder";
        assert_eq!(probe(socket, None).await, Some(WORKED), "unconfined");
        assert_eq!(probe(socket, off()).await, Some(REFUSED));
        assert_eq!(probe(socket, on()).await, Some(WORKED));

        // Keep ordinary local test runs offline. On macOS CI, also require a public
        // name to resolve with networking enabled and to fail with it disabled.
        // Try Off first, before the two positive controls can prime the DNS cache.
        if std::env::var("HARNESS_TEST_PUBLIC_DNS").as_deref() == Ok("1") {
            let lookup = "lookup:example.com.";
            let blocked = probe(lookup, off()).await;
            assert!(
                matches!(blocked, Some(REFUSED | FAILED)),
                "{lookup}: {blocked:?}"
            );
            assert_eq!(probe(lookup, None).await, Some(WORKED), "unconfined");
            assert_eq!(probe(lookup, on()).await, Some(WORKED), "{lookup}");
        }
        match local_name().await {
            Some(name) => {
                let lookup = format!("lookup:{name}");
                if probe(&lookup, None).await == Some(WORKED) {
                    let off = probe(&lookup, off()).await;
                    if off == Some(WORKED) {
                        // macOS 26 answers this Mac's own name from the directory service the
                        // profile lets through (libinfo), without going out. A lookup that
                        // needs the network has to reach mDNSResponder, and the socket check
                        // above shows that is refused. So this answer proves nothing either way.
                        eprintln!(
                            "{name} is answered on this Mac without the network; the lookup check is passed over"
                        );
                    } else {
                        assert!(matches!(off, Some(REFUSED | FAILED)), "{name}: {off:?}");
                        // With the network the same lookup works: the confinement stopped it.
                        assert_eq!(probe(&lookup, on()).await, Some(WORKED), "{name}");
                    }
                } else {
                    eprintln!("{name} does not resolve here; the lookup check is passed over");
                }
            }
            None => eprintln!("no local host name on this Mac; the lookup check is passed over"),
        }
    }

    #[tokio::test]
    async fn the_process_group_still_ends_a_confined_child() {
        let p = place();
        let spec = zsh(
            "print $$; /bin/sleep 30 & print $!; wait",
            &[],
            Some(writing(&[&p.w])),
        );
        let mut child = spawn(spec).expect("spawn");
        let pid = child.id().expect("pid");
        let mut lines = tokio::io::BufReader::new(child.take_stdout().expect("stdout")).lines();
        let mut next = async || -> u32 {
            tokio::time::timeout(Duration::from_secs(10), lines.next_line())
                .await
                .expect("a line within 10 s")
                .expect("read")
                .expect("a line")
                .trim()
                .parse()
                .expect("a process id")
        };
        let shell = next().await;
        let sleeper = next().await;
        assert_eq!(shell, pid, "sandbox-exec replaced itself with the program");
        assert!(process_alive(sleeper));
        child.start_kill().expect("kill the group");
        let status = tokio::time::timeout(Duration::from_secs(10), child.wait())
            .await
            .expect("exit")
            .expect("wait");
        assert!(!status.success());
        assert!(gone(sleeper), "the confined grandchild {sleeper} survived");
        assert!(gone(pid));
    }

    fn args(fixed: &[&str], last: &Path) -> Vec<OsString> {
        let mut out: Vec<OsString> = fixed.iter().map(OsString::from).collect();
        out.push(last.as_os_str().to_owned());
        out
    }

    #[test]
    fn the_self_test_runs_the_real_profile_and_writes_in_its_folder() {
        assert_eq!(self_test(&profile, &real_probes(), SELF_TEST_LIMIT), Ok(()));
        // The word in the probe file is part of the answer.
        let wrong: &Probe<'_> = &|folder: &Path| {
            (
                PathBuf::from("/bin/zsh"),
                args(
                    &["-f", "-c", "echo no > \"$1\"", "zsh"],
                    &folder.join(PROBE_FILE),
                ),
            )
        };
        let answer = self_test(&profile, &[wrong], SELF_TEST_LIMIT);
        assert!(
            matches!(answer, Err(Unavailable::SelfTestFailed(_))),
            "{answer:?}"
        );
        // The real profile holds during the self-test: a write outside its folder fails it.
        let elsewhere = tempfile::tempdir().expect("tempdir");
        let outside = std::fs::canonicalize(elsewhere.path())
            .expect("canonical")
            .join(PROBE_FILE);
        let escape: &Probe<'_> = &|_: &Path| {
            (
                PathBuf::from("/bin/zsh"),
                args(&["-f", "-c", "echo ok > \"$1\"", "zsh"], &outside),
            )
        };
        let answer = self_test(&profile, &[escape], SELF_TEST_LIMIT);
        assert!(
            matches!(answer, Err(Unavailable::SelfTestFailed(_))),
            "{answer:?}"
        );
        assert!(!outside.exists());
        // It can be called from inside a runtime: it works on a thread of its own.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let answer =
            runtime.block_on(async { self_test(&profile, &real_probes(), SELF_TEST_LIMIT) });
        assert_eq!(answer, Ok(()));
        // The public answer is the real self-test's.
        assert_eq!(confinement_available(), Ok(()));
    }

    #[test]
    fn a_broken_profile_makes_the_self_test_fail() {
        let one = Shape {
            write: 1,
            never_write: 0,
            parents: 0,
            never_read: 0,
            app_data: 0,
            network: Network::Off,
        };
        let garbage = |_: &Shape| String::from("(version 1) (allow");
        let starts_nothing = |_: &Shape| String::from("(version 1)\n(deny default)\n");
        let writes_nothing = |shape: &Shape| {
            profile(shape).replace("(allow file-write* (subpath (param \"W0\")))", "")
        };
        assert_ne!(
            writes_nothing(&one),
            profile(&one),
            "the write rule is there to take out"
        );
        // A macOS that refused the rules on never-write paths and the folders above them
        // would refuse every confined command that has one: the self-test has one as well,
        // so it fails too instead of passing.
        let refuses_never_write_rules = |shape: &Shape| {
            profile(shape)
                .replace("(param \"N", "(no-such-parameter \"N")
                .replace("(param \"P", "(no-such-parameter \"P")
        };
        let broken: [&(dyn Fn(&Shape) -> String + Sync); 4] = [
            &garbage,
            &starts_nothing,
            &writes_nothing,
            &refuses_never_write_rules,
        ];
        for (i, broken) in broken.into_iter().enumerate() {
            let answer = self_test(broken, &real_probes(), SELF_TEST_LIMIT);
            assert!(
                matches!(answer, Err(Unavailable::SelfTestFailed(_))),
                "profile {i}: {answer:?}"
            );
        }
    }

    #[test]
    fn a_self_test_that_does_not_finish_counts_as_unavailable() {
        let marks_dir = tempfile::tempdir().expect("tempdir");
        let marks = std::fs::canonicalize(marks_dir.path()).expect("canonical");
        let pid_file = marks.join("pid");
        // The real profile, plus one folder where the slow probe leaves its process id.
        let with_marks = |shape: &Shape| {
            format!(
                "{}(allow file-write* (subpath \"{}\"))\n",
                profile(shape),
                marks.display()
            )
        };
        let slow: &Probe<'_> = &|_: &Path| {
            (
                PathBuf::from("/bin/zsh"),
                args(
                    &["-f", "-c", "print $$ > \"$1\"; exec /bin/sleep 30", "zsh"],
                    &pid_file,
                ),
            )
        };
        // Long enough for zsh to start and leave its id on a busy machine, far below 30 s.
        let started = Instant::now();
        let answer = self_test(&with_marks, &[slow], Duration::from_secs(3));
        assert!(
            matches!(&answer, Err(Unavailable::SelfTestFailed(why)) if why.contains("did not finish")),
            "{answer:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        let pid: u32 = read(&pid_file)
            .trim()
            .parse()
            .expect("the probe's process id");
        assert!(gone(pid), "the probe that hung was not ended");
    }
}
