//! Confinement for one child: the folders it may change, the paths it may never change, and
//! whether it has the network (docs/dev/0.5.0/added/confinement.md 3.4 and 3.5).
//!
//! A caller describes it with a [`Confinement`] and stores it on the spec with
//! [`SpawnSpec::confine`](crate::spawn::SpawnSpec::confine). Every entry point of the spawn
//! helper that can return an error ([`spawn`](crate::spawn::spawn), `spawn_with_fds`,
//! `spawn_with_handles` and [`try_command_wrap`](crate::spawn::try_command_wrap)) passes the
//! spec through one rewrite step before anything starts:
//!
//! - **macOS:** the program becomes `/usr/bin/sandbox-exec -p <profile> -D W0=<folder> ...
//!   -- <program> <arguments>`. The profile denies everything by default and is fixed text:
//!   folders reach it only as parameters, so no folder name can change it. `sandbox-exec`
//!   replaces itself with the program, so the process id, the process group and kill-on-close
//!   stay as for any other child.
//! - **Every other system:** a confined spec fails with [`io::ErrorKind::Unsupported`] and
//!   nothing starts.
//!
//! [`command_wrap`](crate::spawn::command_wrap) cannot return an error, so it refuses a
//! confined spec. The layer never runs a confined spec unconfined, and never runs the
//! self-test itself: callers ask [`confinement_available`] and decide what to do where it
//! fails.

use std::borrow::Cow;
#[cfg(any(target_os = "macos", test))]
use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
#[cfg(any(target_os = "macos", test))]
use std::path::{Component, Path};
#[cfg(any(target_os = "macos", test))]
use std::sync::{Mutex, PoisonError};
#[cfg(any(target_os = "macos", test))]
use std::time::{Duration, Instant};

use crate::spawn::SpawnSpec;

#[cfg(any(target_os = "macos", test))]
mod macos;
#[cfg(windows)]
mod windows;

/// What a confined child may change, and whether it has the network.
///
/// The caller lists every folder; the layer adds only the device files every program needs
/// (`/dev/null`, `/dev/tty`, `/dev/zero`, `/dev/fd/*`, pseudo-terminals). Reading stays as
/// for any other child.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Confinement {
    /// Folders the child may change (with everything inside them). A folder that does not
    /// exist when the child starts is left out, and so is a relative path. A link is
    /// followed: the folder it leads to becomes writable, so list only folders the person
    /// chose, never a path a command could have made.
    pub write: Vec<PathBuf>,
    /// Folders and files the child may never change, also inside a write folder, and never
    /// move by renaming a folder above them. A path that does not exist yet is still closed,
    /// so the child cannot make it either (nor the folders on the way to it). A link is
    /// closed itself and where it leads, and a link on the way to the path that lies in a
    /// write folder cannot be changed. Each must be an absolute path; one that cannot be
    /// placed (relative, `..` in the part not made yet, a loop of links) stops the spawn.
    pub never_write: Vec<PathBuf>,
    /// Whether the child has the network.
    pub network: Network,
}

/// Whether a confined child has the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Network {
    /// No connections at all: not to the internet, not to 127.0.0.1, not to local sockets
    /// (and so no name lookups, which go through one); no listening either.
    #[default]
    Off,
    /// Connections, listening and name lookups as for an unconfined child.
    On,
}

/// Why [`confinement_available`] says confinement cannot be relied on.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unavailable {
    /// This system has no confinement for commands (Windows until E3.5, Linux).
    #[error("commands cannot be confined on this system")]
    NotOnThisSystem,
    /// The self-test ran and failed: confinement could not start, did not hold, or hung.
    #[error("the confinement self-test failed: {0}")]
    SelfTestFailed(String),
}

/// Whether confined children can be relied on: the self-test.
///
/// On macOS it runs `/usr/bin/true` and a `zsh -f` that writes one word into a fresh
/// temporary folder, both confined to that folder (with one never-write file in it) with the
/// real profile and no network, through the same rewrite step as every confined spawn, each
/// with a 5-second limit. Ok when both end with 0 and the word arrived. An Ok is kept for the
/// app's life; a failure for one minute, after which the next call tries again. The first
/// call can take a few seconds: from async code call it through `spawn_blocking`. Elsewhere
/// it answers [`Unavailable::NotOnThisSystem`].
pub fn confinement_available() -> Result<(), Unavailable> {
    #[cfg(target_os = "macos")]
    {
        static MEMORY: Mutex<Memory> = Mutex::new(Memory::new());
        remembered(&MEMORY, &SystemClock, || {
            macos::self_test(
                &macos::profile,
                &macos::real_probes(),
                macos::SELF_TEST_LIMIT,
            )
        })
    }
    #[cfg(windows)]
    {
        windows::available()
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Err(Unavailable::NotOnThisSystem)
    }
}

/// The one rewrite step, called at the top of every spawn entry point that can return an
/// error. A spec without a confinement passes through unchanged; a confined one comes back as
/// the `sandbox-exec` command on macOS (no longer marked confined, so it is never applied
/// twice), and as an [`io::ErrorKind::Unsupported`] error everywhere else, before anything
/// starts.
pub(crate) fn rewrite(spec: &SpawnSpec) -> io::Result<Cow<'_, SpawnSpec>> {
    let Some(confinement) = spec.confinement.as_deref() else {
        return Ok(Cow::Borrowed(spec));
    };
    #[cfg(target_os = "macos")]
    {
        macos::rewrite(spec, confinement, &macos::profile).map(Cow::Owned)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = confinement;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "commands cannot be confined on this system, so this one was not started",
        ))
    }
}

/// The folders of a [`Confinement`] as the profile gets them.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Resolved {
    /// The write folders that exist, by their real paths, without duplicates.
    pub write: Vec<PathBuf>,
    /// The never-write paths by their real paths: where each one is (its folder's real path
    /// plus its name, also for a link or a path not made yet), for a link every link after it
    /// and where the last one leads, and every link on the way that lies in a write folder.
    /// Without duplicates.
    pub never_write: Vec<PathBuf>,
    /// Every folder above a never-write path, up to but not including the root: none of them
    /// may be made, renamed, removed, replaced, mounted on or unmounted, or the never-write
    /// path would move out from under its rule with everything in it (their times and mode
    /// stay writable). Without duplicates.
    pub parents: Vec<PathBuf>,
}

/// How many links one path may lead through before it counts as a loop (the system's own
/// limit is 32).
#[cfg(any(target_os = "macos", test))]
const MAX_LINKS: usize = 40;

/// Resolves a [`Confinement`]'s folders. A never-write path that cannot be placed (a
/// relative path, `..` in the part that does not exist yet, a loop of links) is an
/// [`io::ErrorKind::InvalidInput`] error: it is never dropped.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn resolve(confinement: &Confinement) -> io::Result<Resolved> {
    let mut out = Resolved::default();
    for folder in &confinement.write {
        // Leaving one out only takes access away.
        if !folder.is_absolute() {
            continue;
        }
        if let Ok(real) = std::fs::canonicalize(folder) {
            push_unique(&mut out.write, sandbox_spelling(real));
        }
    }
    for path in &confinement.never_write {
        for form in never_write_forms(path, &out.write)? {
            for parent in form.ancestors().skip(1) {
                if parent.parent().is_none() {
                    break;
                }
                push_unique(&mut out.parents, parent.to_path_buf());
            }
            push_unique(&mut out.never_write, form);
        }
    }
    Ok(out)
}

/// Everything that keeps a never-write path what it is: where it is (its folder's real path
/// plus its name, so a path not made yet is closed before it exists), and for a link the link
/// itself, every link after it and where the last one leads, made yet or not. Every link the
/// system follows on the way to any of them that lies in a write folder is closed too:
/// pointed somewhere else, it would take the path's name with it. (Outside the write folders
/// nothing can change a link.)
#[cfg(any(target_os = "macos", test))]
fn never_write_forms(path: &Path, write: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
    if !path.is_absolute() {
        return Err(unplaceable(path, "it is not an absolute path"));
    }
    let mut walk = Walk {
        origin: path,
        write,
        forms: Vec::new(),
        links_left: MAX_LINKS,
    };
    walk.links_on_the_way(path)?;
    let mut current = place(path)?;
    loop {
        push_unique(&mut walk.forms, current.clone());
        if !is_link(&current) {
            break;
        }
        walk.follow_one()?;
        let next = walk.target_of(&current)?;
        current = place(&next)?;
    }
    // The name as it is on disk, if the caller wrote it in another case.
    if let Ok(real) = std::fs::canonicalize(path) {
        push_unique(&mut walk.forms, sandbox_spelling(real));
    }
    Ok(walk.forms)
}

/// What resolving one never-write path collects, and how many more links it may follow
/// before it counts as a loop.
#[cfg(any(target_os = "macos", test))]
struct Walk<'a> {
    /// The never-write path, for the error.
    origin: &'a Path,
    /// The write folders, by their real paths.
    write: &'a [PathBuf],
    /// The paths to close so far.
    forms: Vec<PathBuf>,
    /// How many more links it may follow.
    links_left: usize,
}

#[cfg(any(target_os = "macos", test))]
impl Walk<'_> {
    /// Counts one link followed; too many is a loop.
    fn follow_one(&mut self) -> io::Result<()> {
        self.links_left = self
            .links_left
            .checked_sub(1)
            .ok_or_else(|| unplaceable(self.origin, "it leads through too many links"))?;
        Ok(())
    }

    /// Closes the links on the way to `path` that lie in a write folder: each folder above it
    /// that is a link, with every link that one leads through, on and on.
    fn links_on_the_way(&mut self, path: &Path) -> io::Result<()> {
        for folder in path.ancestors().skip(1) {
            if folder.parent().is_none() {
                break;
            }
            if is_link(folder) {
                let mut current = place(folder)?;
                while is_link(&current) {
                    self.follow_one()?;
                    if self.write.iter().any(|open| current.starts_with(open)) {
                        push_unique(&mut self.forms, current.clone());
                    }
                    let next = self.target_of(&current)?;
                    current = place(&next)?;
                }
            }
        }
        Ok(())
    }

    /// Where the link at `link` points, after closing the links on the way there.
    fn target_of(&mut self, link: &Path) -> io::Result<PathBuf> {
        let target = std::fs::read_link(link)?;
        let next = match link.parent() {
            Some(parent) => parent.join(target),
            None => target,
        };
        self.links_on_the_way(&next)?;
        Ok(next)
    }
}

/// Where `path` is, without following it if it is a link: its folder's real path plus its
/// name.
#[cfg(any(target_os = "macos", test))]
fn place(path: &Path) -> io::Result<PathBuf> {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => Ok(real_path_or_nearest(parent)?.join(name)),
        // The root, or a path that ends in `..`.
        _ => real_path_or_nearest(path),
    }
}

#[cfg(any(target_os = "macos", test))]
fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

/// The real path of the absolute `path`, also when its end does not exist yet: the part that
/// exists is resolved as the system resolves it (links followed, names as they are on disk),
/// and the rest is added as given. A link to a path not made yet is followed as well, so the
/// rule lands where a write through the link would. `..` in the part that does not exist
/// cannot be placed.
#[cfg(any(target_os = "macos", test))]
fn real_path_or_nearest(path: &Path) -> io::Result<PathBuf> {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        // The nearest folder at or above `path` that resolves, and the names below it.
        let mut tail: Vec<OsString> = Vec::new();
        let mut base = path.as_path();
        let real = loop {
            if let Ok(real) = std::fs::canonicalize(base) {
                break sandbox_spelling(real);
            }
            match (base.components().next_back(), base.parent()) {
                (Some(Component::Normal(name)), Some(parent)) => {
                    tail.push(name.to_owned());
                    base = parent;
                }
                _ => {
                    return Err(unplaceable(
                        &path,
                        "a part of it that does not exist is `..`",
                    ));
                }
            }
        };
        tail.reverse();
        let Some(first) = tail.first() else {
            return Ok(real);
        };
        let next = real.join(first);
        match std::fs::symlink_metadata(&next) {
            Ok(meta) if meta.file_type().is_symlink() => {
                // A link to a path not made yet: go on from where it points.
                let mut led = real.join(std::fs::read_link(&next)?);
                led.extend(&tail[1..]);
                path = led;
            }
            _ => {
                let mut out = real;
                out.extend(&tail);
                return Ok(out);
            }
        }
    }
    Err(unplaceable(&path, "it leads through too many links"))
}

#[cfg(any(target_os = "macos", test))]
fn unplaceable(path: &Path, why: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "the never-write path {} cannot be placed: {why}",
            path.display()
        ),
    )
}

#[cfg(any(target_os = "macos", test))]
fn push_unique(list: &mut Vec<PathBuf>, path: PathBuf) {
    if !list.contains(&path) {
        list.push(path);
    }
}

/// `real` by the name the sandbox matches. Most of the Data volume can also be reached under
/// `/System/Volumes/Data` (its firmlinks); the sandbox matches the usual name, so a rule
/// written with the other one would not hold (measured on macOS 26.6: a never-write rule on
/// `/System/Volumes/Data/Users/...` let writes to `/Users/...` through).
#[cfg(target_os = "macos")]
fn sandbox_spelling(real: PathBuf) -> PathBuf {
    use std::os::unix::fs::MetadataExt;

    let Ok(rest) = real.strip_prefix("/System/Volumes/Data") else {
        return real;
    };
    let usual = Path::new("/").join(rest);
    let same = match (std::fs::metadata(&real), std::fs::metadata(&usual)) {
        (Ok(data), Ok(usual)) => data.dev() == usual.dev() && data.ino() == usual.ino(),
        _ => false,
    };
    if same { usual } else { real }
}

#[cfg(all(test, not(target_os = "macos")))]
fn sandbox_spelling(real: PathBuf) -> PathBuf {
    real
}

/// How long a failed self-test answer is kept before the next call tries again.
#[cfg(any(target_os = "macos", test))]
const RETRY_AFTER: Duration = Duration::from_secs(60);

/// A clock for the self-test's memory, so a test can move time.
#[cfg(any(target_os = "macos", test))]
pub(crate) trait Clock {
    /// Now.
    fn now(&self) -> Instant;
}

#[cfg(target_os = "macos")]
struct SystemClock;

#[cfg(target_os = "macos")]
impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// What the last self-test answered, and when.
#[cfg(any(target_os = "macos", test))]
#[derive(Debug)]
pub(crate) struct Memory {
    last: Option<(Instant, Result<(), Unavailable>)>,
}

#[cfg(any(target_os = "macos", test))]
impl Memory {
    /// Nothing tried yet.
    pub(crate) const fn new() -> Self {
        Self { last: None }
    }
}

/// The answer in `memory` while it holds (an Ok for good, a failure for [`RETRY_AFTER`]), or
/// a new one from `run`, kept with the time `clock` gives when it arrives. The lock is held
/// while `run` works, so callers wait for a running self-test instead of starting another.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn remembered(
    memory: &Mutex<Memory>,
    clock: &dyn Clock,
    run: impl FnOnce() -> Result<(), Unavailable>,
) -> Result<(), Unavailable> {
    let mut memory = memory.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, answer)) = &memory.last
        && (answer.is_ok() || clock.now().saturating_duration_since(*at) < RETRY_AFTER)
    {
        return answer.clone();
    }
    let answer = run();
    memory.last = Some((clock.now(), answer.clone()));
    answer
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::ffi::{OsStr, OsString};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::macos::{self, Shape};
    use super::*;
    use crate::spawn::{EnvSpec, try_command_wrap};

    /// Set when the test binary is started again as a child that only leaves a mark.
    const MARK: &str = "RUNTIME_CONFINE_MARK";

    /// The test binary: an absolute program on every system.
    fn exe() -> PathBuf {
        std::env::current_exe().expect("the test binary")
    }

    fn canonical(path: &Path) -> PathBuf {
        std::fs::canonicalize(path).expect("canonical path")
    }

    fn shape(write: usize, never_write: usize, parents: usize, network: Network) -> Shape {
        Shape {
            write,
            never_write,
            parents,
            never_read: 0,
            app_data: 0,
            network,
        }
    }

    /// The `sandbox-exec` command for `confinement`, through the real rewrite step.
    fn rewritten(confinement: Confinement) -> SpawnSpec {
        let spec = SpawnSpec::new(exe(), std::env::temp_dir()).arg("--the-programs-own-argument");
        macos::rewrite(&spec, &confinement, &macos::profile).expect("rewrite")
    }

    /// The `-D NAME=value` pairs before `--`, in order.
    fn params(spec: &SpawnSpec) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        let mut args = spec.args.iter();
        while let Some(arg) = args.next() {
            if arg == "--" {
                break;
            }
            if arg == "-D" {
                let pair = args.next().expect("a value after -D");
                let pair = pair.to_str().expect("utf-8 parameter");
                let (name, value) = pair.split_once('=').expect("NAME=value");
                out.push((name.to_owned(), PathBuf::from(value)));
            }
        }
        out
    }

    /// The profile text passed with `-p`.
    fn profile_text(spec: &SpawnSpec) -> String {
        let at = spec.args.iter().position(|a| a == "-p").expect("-p");
        spec.args[at + 1]
            .to_str()
            .expect("utf-8 profile")
            .to_owned()
    }

    fn count(spec: &SpawnSpec, prefix: char) -> usize {
        params(spec)
            .iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .count()
    }

    #[test]
    fn the_mac_profile_allows_writes_only_in_the_given_folders() {
        let text = macos::profile(&shape(2, 0, 0, Network::Off));
        assert!(text.contains("(deny default)"), "{text}");
        let allows: Vec<&str> = text
            .lines()
            .filter(|line| line.contains("(allow file-write"))
            .collect();
        assert_eq!(allows.len(), 2, "the device files and the folders:\n{text}");
        assert!(
            allows
                .iter()
                .any(|line| line.starts_with("(allow file-write-data file-ioctl")),
            "{text}"
        );
        assert!(
            text.contains("(allow file-write* (subpath (param \"W0\")) (subpath (param \"W1\")))"),
            "{text}"
        );
        assert!(!text.contains("\"W2\""), "{text}");
        // Without write folders only the device files are writable: never an allow without a
        // folder after it, which would let every write through.
        let none = macos::profile(&shape(0, 0, 0, Network::Off));
        assert!(!none.contains("(allow file-write*"), "{none}");
        assert!(!none.contains("(param"), "{none}");

        // Each folder reaches sandbox-exec as one parameter, by its real path.
        let dir = tempfile::tempdir().expect("tempdir");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir(&a).expect("mkdir");
        std::fs::create_dir(&b).expect("mkdir");
        let spec = rewritten(Confinement {
            write: vec![a.clone(), b.clone()],
            ..Confinement::default()
        });
        assert_eq!(spec.program, Path::new(macos::SANDBOX_EXEC));
        assert_eq!(
            params(&spec),
            vec![
                ("W0".to_owned(), canonical(&a)),
                ("W1".to_owned(), canonical(&b))
            ]
        );
        assert_eq!(
            profile_text(&spec),
            macos::profile(&shape(2, 0, 0, Network::Off))
        );
        // Then the program by its absolute path, and its own arguments, after "--".
        let tail: Vec<&OsStr> = spec
            .args
            .iter()
            .skip_while(|arg| *arg != "--")
            .map(OsString::as_os_str)
            .collect();
        assert_eq!(
            tail,
            vec![
                OsStr::new("--"),
                exe().as_os_str(),
                OsStr::new("--the-programs-own-argument")
            ]
        );
        assert_eq!(spec.confinement, None, "applied once, never twice");
    }

    #[test]
    fn the_never_write_folders_come_after_the_write_folders() {
        for network in [Network::Off, Network::On] {
            let text = macos::profile(&shape(1, 2, 3, network));
            let allow = text
                .find("(allow file-write* (subpath (param \"W0\")))")
                .unwrap_or_else(|| panic!("{text}"));
            let never = text
                .find("(deny file-write* (subpath (param \"N0\")) (subpath (param \"N1\")))")
                .unwrap_or_else(|| panic!("{text}"));
            // The folders above a never-write path cannot be made, removed, renamed, replaced,
            // mounted on or unmounted (by the operation names Apple's own profiles use); their
            // times and mode stay writable (`touch`, `cp -a`, `tar -x` and `rsync -a` set them
            // on the folder they copy into).
            let parents = text
                .find(
                    "(deny file-write-create file-write-unlink file-mount file-unmount \
                     (literal (param \"P0\")) (literal (param \"P1\")) (literal (param \"P2\")))",
                )
                .unwrap_or_else(|| panic!("{text}"));
            assert!(allow < never && never < parents, "{text}");
            // Later rules win: nothing after the never-write rules allows anything again.
            assert!(!text[never..].contains("(allow"), "{text}");
        }

        // A never-write folder inside a write folder, then every folder above it, the write
        // folder included, so none of them can be renamed with the folder inside.
        let dir = tempfile::tempdir().expect("tempdir");
        let project = dir.path().join("project");
        let data = project.join("app-data");
        std::fs::create_dir_all(&data).expect("mkdir");
        let spec = rewritten(Confinement {
            write: vec![project.clone()],
            never_write: vec![data.clone()],
            network: Network::Off,
        });
        let params = params(&spec);
        assert_eq!(params[0], ("W0".to_owned(), canonical(&project)));
        assert_eq!(params[1], ("N0".to_owned(), canonical(&data)));
        let parents: Vec<PathBuf> = params
            .iter()
            .filter(|(name, _)| name.starts_with('P'))
            .map(|(_, path)| path.clone())
            .collect();
        let above: Vec<PathBuf> = canonical(&data)
            .ancestors()
            .skip(1)
            .filter(|folder| folder.parent().is_some())
            .map(Path::to_path_buf)
            .collect();
        assert_eq!(parents, above);
        assert!(parents.contains(&canonical(&project)), "{parents:?}");
        assert_eq!(
            profile_text(&spec),
            macos::profile(&shape(1, 1, parents.len(), Network::Off))
        );
    }

    #[test]
    fn the_mac_profile_has_no_network_rule_when_off() {
        let off = macos::profile(&shape(2, 1, 1, Network::Off));
        for word in ["network", "socket", "trustd", "remote"] {
            assert!(
                !off.contains(word),
                "{word:?} in the Network::Off profile:\n{off}"
            );
        }
        let on = macos::profile(&shape(2, 1, 1, Network::On));
        assert!(on.contains("(allow network*)"), "{on}");
        assert!(on.contains("(allow system-socket)"), "{on}");
        assert!(
            on.contains("(global-name \"com.apple.trustd.agent\")"),
            "{on}"
        );
        // Network::On adds those rules and changes nothing else.
        let added: Vec<&str> = on
            .lines()
            .filter(|line| !off.lines().any(|kept| kept == *line))
            .collect();
        assert!(!added.is_empty());
        assert!(
            added.iter().all(|line| line.contains("network")
                || line.contains("socket")
                || line.contains("trustd")),
            "{added:?}"
        );
        assert_eq!(on.lines().count() - added.len(), off.lines().count());
        // The rewrite passes the choice on.
        assert!(!profile_text(&rewritten(Confinement::default())).contains("network"));
        let on = rewritten(Confinement {
            network: Network::On,
            ..Confinement::default()
        });
        assert!(profile_text(&on).contains("(allow network*)"));
    }

    #[test]
    fn the_mac_profile_names_folders_only_through_parameters() {
        let dir = tempfile::tempdir().expect("tempdir");
        let write = dir.path().join("write-folder-name");
        let never = write.join("never-write-name");
        std::fs::create_dir_all(&never).expect("mkdir");
        let spec = rewritten(Confinement {
            write: vec![write.clone()],
            never_write: vec![never.clone(), dir.path().join("not-made-yet")],
            network: Network::On,
        });
        let text = profile_text(&spec);
        for name in ["write-folder-name", "never-write-name", "not-made-yet"] {
            assert!(!text.contains(name), "{name} in\n{text}");
        }
        let root = canonical(dir.path());
        for path in [dir.path(), root.as_path()] {
            let path = path.to_str().expect("utf-8");
            assert!(!text.contains(path), "{path} in\n{text}");
        }
        // Every path filter is a parameter, apart from the fixed device files.
        for piece in text.split("(subpath ").skip(1) {
            assert!(piece.starts_with("(param \""), "{piece}");
        }
        for piece in text.split("(literal ").skip(1) {
            assert!(
                piece.starts_with("(param \"") || piece.starts_with("\"/dev/"),
                "{piece}"
            );
        }
        for piece in text.split("(regex ").skip(1) {
            assert!(piece.starts_with("#\"^/dev/fd/\""), "{piece}");
        }
        // The text depends only on how many folders there are.
        assert_eq!(
            text,
            macos::profile(&Shape {
                write: count(&spec, 'W'),
                never_write: count(&spec, 'N'),
                parents: count(&spec, 'P'),
                never_read: count(&spec, 'R'),
                app_data: count(&spec, 'A'),
                network: Network::On,
            })
        );
        assert_eq!(count(&spec, 'W'), 1);
    }

    #[test]
    fn the_mac_profile_denies_reading_secret_dirs_when_network_on() {
        let dir = tempfile::tempdir().expect("tempdir");
        let home = dir.path();
        assert!(macos::secret_read_paths(home, Network::Off).is_empty());
        let paths = macos::secret_read_paths(home, Network::On);
        for rel in [
            ".ssh",
            ".gnupg",
            ".aws",
            ".config/gcloud",
            ".azure",
            ".kube",
            "Library/Application Support/io.github.sugarhappy8.harnessui",
        ] {
            assert!(
                paths.contains(&home.join(rel)),
                "missing {rel} in {paths:?}"
            );
        }
        let text = macos::profile(&Shape {
            write: 1,
            never_write: 1,
            parents: 1,
            never_read: paths.len(),
            app_data: 1,
            network: Network::On,
        });
        let allow_read = text.find("(allow file-read*)").expect("allow file-read*");
        let deny_read = text.find("(deny file-read*").expect("deny file-read*");
        assert!(allow_read < deny_read, "{text}");
        // Later rules win: only the skills folder (and the look of the folder it is in) is
        // opened again.
        let allowed: Vec<&str> = text[deny_read..]
            .lines()
            .filter(|line| line.contains("(allow"))
            .collect();
        assert_eq!(
            allowed,
            [
                "(allow file-read* (subpath (param \"S0\")))",
                "(allow file-read-metadata (literal (param \"A0\")))",
            ],
            "{text}"
        );
        assert!(
            !text.contains(".ssh"),
            "paths must be passed via -D: {text}"
        );
        assert!(text.contains("(subpath (param \"R0\"))"), "{text}");
    }

    /// The command for a home folder of its own with the network on, and where it really is.
    fn online_in_home(home: &Path) -> (SpawnSpec, PathBuf) {
        let spec = SpawnSpec::new(exe(), std::env::temp_dir());
        let confinement = Confinement {
            write: vec![PathBuf::from("/")],
            never_write: Vec::new(),
            network: Network::On,
        };
        let spec = macos::rewrite_in_home(&spec, &confinement, &macos::profile, Some(home))
            .expect("rewrite");
        (spec, canonical(home))
    }

    fn values(spec: &SpawnSpec, prefix: char) -> Vec<PathBuf> {
        params(spec)
            .into_iter()
            .filter(|(name, _)| name.starts_with(prefix))
            .map(|(_, path)| path)
            .collect()
    }

    /// Imported skills are in the app-data folder, and their scripts run with the network on
    /// in Full access: that one folder stays readable, never through a link in its place.
    #[test]
    fn the_skills_folder_stays_readable_when_network_on() {
        let dir = tempfile::tempdir().expect("tempdir");
        let app = "Library/Application Support/io.github.sugarhappy8.harnessui";
        let skills = canonical(dir.path()).join(app).join("skills");
        std::fs::create_dir_all(&skills).expect("mkdir");
        let (spec, home) = online_in_home(dir.path());
        assert!(values(&spec, 'R').contains(&home.join(app)));
        assert!(values(&spec, 'A').contains(&home.join(app)));
        assert!(values(&spec, 'S').contains(&skills));
        assert_eq!(count(&spec, 'A'), count(&spec, 'S'));

        #[cfg(unix)]
        {
            let ssh = home.join(".ssh");
            std::fs::create_dir(&ssh).expect("mkdir");
            std::fs::remove_dir(&skills).expect("rmdir");
            std::os::unix::fs::symlink(&ssh, &skills).expect("link");
            let (spec, _) = online_in_home(dir.path());
            assert!(!values(&spec, 'S').contains(&ssh));
        }

        let off = macos::rewrite_in_home(
            &SpawnSpec::new(exe(), std::env::temp_dir()),
            &Confinement::default(),
            &macos::profile,
            Some(dir.path()),
        )
        .expect("rewrite");
        assert!(params(&off).is_empty());
    }

    /// Renaming `~/.aws`, a folder above it or a file in it, or linking to one, would put a
    /// secret under a path the read rule does not cover.
    #[test]
    fn a_secret_folder_cannot_be_moved_out_from_under_the_read_rule() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir(dir.path().join(".aws")).expect("mkdir");
        std::fs::create_dir_all(dir.path().join(".config/gcloud")).expect("mkdir");
        let (spec, home) = online_in_home(dir.path());
        let closed = values(&spec, 'P');
        for folder in [
            home.join(".aws"),
            home.join(".config/gcloud"),
            home.join(".config"),
            home.clone(),
        ] {
            assert!(closed.contains(&folder), "{folder:?} in {closed:?}");
        }
        // One that does not exist can still be made.
        assert!(!closed.contains(&home.join(".ssh")), "{closed:?}");
        assert!(closed.iter().all(|folder| folder.parent().is_some()));

        let text = macos::profile(&Shape {
            write: 1,
            never_write: 0,
            parents: 1,
            never_read: 2,
            app_data: 1,
            network: Network::On,
        });
        let write = text
            .find("(allow file-write* (subpath (param \"W0\")))")
            .unwrap_or_else(|| panic!("{text}"));
        for rule in [
            "(deny file-write-create file-write-unlink file-mount file-unmount \
             (literal (param \"P0\")))",
            "(deny file-write-unlink (subpath (param \"R0\")) (subpath (param \"R1\")))",
            "(if (defined? 'file-link) \
             (deny file-link (subpath (param \"R0\")) (subpath (param \"R1\")))\n)",
        ] {
            let at = text.find(rule).unwrap_or_else(|| panic!("{rule}\n{text}"));
            assert!(write < at, "{text}");
        }
        assert_eq!(
            text.matches('(').count(),
            text.matches(')').count(),
            "{text}"
        );
    }

    #[test]
    fn a_folder_with_a_quote_bracket_or_newline_cannot_change_the_profile() {
        let dir = tempfile::tempdir().expect("tempdir");
        // One name (no separator in it) that tries to close the rule and add its own.
        let odd = "x\") (allow file-write* (subpath \"~\")) (allow network*) ;\n#| y=z |# (";
        // Never-write paths are kept before they exist, so this name need not be a valid
        // file name on every system.
        let plain = rewritten(Confinement {
            never_write: vec![dir.path().join("plain")],
            ..Confinement::default()
        });
        let strange = rewritten(Confinement {
            never_write: vec![dir.path().join(odd)],
            ..Confinement::default()
        });
        assert_eq!(profile_text(&strange), profile_text(&plain));
        assert_eq!(
            strange.args.len(),
            plain.args.len(),
            "the name stays one argument"
        );
        let at = strange.args.iter().position(|a| a == "-D").expect("-D");
        let mut expected = OsString::from("N0=");
        expected.push(canonical(dir.path()).join(odd));
        assert_eq!(strange.args[at + 1], expected);
        // A path whose folders spell a rule that would allow every write: the same text as
        // any path of the same depth.
        let spelled = rewritten(Confinement {
            never_write: vec![
                dir.path()
                    .join("x\")) (allow file-write* (subpath \"")
                    .join("\")) (allow network*) (")
                    .join("y"),
            ],
            ..Confinement::default()
        });
        let same_depth = rewritten(Confinement {
            never_write: vec![dir.path().join("a").join("b").join("c")],
            ..Confinement::default()
        });
        assert_eq!(profile_text(&spelled), profile_text(&same_depth));
        // A write folder with that name, where file names may hold it.
        #[cfg(unix)]
        {
            let folder = dir.path().join(odd);
            std::fs::create_dir(&folder).expect("mkdir");
            let with = rewritten(Confinement {
                write: vec![folder.clone()],
                ..Confinement::default()
            });
            let without = rewritten(Confinement {
                write: vec![dir.path().to_path_buf()],
                ..Confinement::default()
            });
            assert_eq!(profile_text(&with), profile_text(&without));
            assert_eq!(params(&with), vec![("W0".to_owned(), canonical(&folder))]);
        }
    }

    #[test]
    fn missing_write_folders_are_left_out_and_missing_never_write_folders_are_kept() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = canonical(dir.path());
        let w = dir.path().join("w");
        std::fs::create_dir_all(w.join("kept")).expect("mkdir");
        let resolved = resolve(&Confinement {
            write: vec![
                w.clone(),
                dir.path().join("missing"),
                w.join("..").join("w"),
                w.clone(),
                PathBuf::from("relative"),
            ],
            never_write: vec![
                // A folder and a file not made yet, several levels not made yet, one that
                // exists, and that one again.
                w.join("later"),
                w.join("later.txt"),
                w.join("not").join("made").join("yet"),
                w.join("kept"),
                w.join("kept"),
            ],
            network: Network::Off,
        })
        .expect("resolves");
        let rw = root.join("w");
        assert_eq!(resolved.write, vec![rw.clone()]);
        assert_eq!(
            resolved.never_write,
            vec![
                rw.join("later"),
                rw.join("later.txt"),
                rw.join("not").join("made").join("yet"),
                rw.join("kept"),
            ]
        );
        // Every folder above them is closed against renames; the root itself is not listed.
        for parent in [
            rw.clone(),
            rw.join("not"),
            rw.join("not").join("made"),
            root.clone(),
        ] {
            assert!(
                resolved.parents.contains(&parent),
                "{parent:?} in {resolved:?}"
            );
        }
        assert!(
            resolved.parents.iter().all(|p| p.parent().is_some()),
            "{resolved:?}"
        );
        let unique: HashSet<&PathBuf> = resolved.parents.iter().collect();
        assert_eq!(unique.len(), resolved.parents.len(), "{resolved:?}");
        // A never-write path that cannot be placed stops the spawn; it is never dropped.
        let cannot_be_placed = [
            Some(PathBuf::from("relative").join("path")),
            // Windows takes `..` out of a path by its letters before it looks at the disk.
            cfg!(unix).then(|| w.join("not-made").join("..").join("kept")),
        ];
        for path in cannot_be_placed.into_iter().flatten() {
            let error = resolve(&Confinement {
                never_write: vec![path.clone()],
                ..Confinement::default()
            })
            .expect_err("refused");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{path:?}");
        }
        // A link is closed itself and where it leads, also before that is made; a loop of
        // links cannot be placed.
        #[cfg(unix)]
        {
            let dangling = w.join("dangling");
            std::os::unix::fs::symlink(w.join("first"), &dangling).expect("symlink");
            std::os::unix::fs::symlink(w.join("second").join("file"), w.join("first"))
                .expect("symlink");
            let resolved = resolve(&Confinement {
                never_write: vec![dangling.clone()],
                ..Confinement::default()
            })
            .expect("resolves");
            assert_eq!(
                resolved.never_write,
                vec![
                    rw.join("dangling"),
                    rw.join("first"),
                    rw.join("second").join("file")
                ]
            );
            // A link on the way, in a write folder: closed itself, so it cannot be pointed
            // somewhere else. (The system's own links on the way, such as /var on the Mac,
            // lie in no write folder and are left alone: the lists above hold none.)
            let elsewhere = dir.path().join("elsewhere");
            std::fs::create_dir(&elsewhere).expect("mkdir");
            std::os::unix::fs::symlink(&elsewhere, w.join("door")).expect("symlink");
            let resolved = resolve(&Confinement {
                write: vec![w.clone()],
                never_write: vec![w.join("door").join("secret")],
                network: Network::Off,
            })
            .expect("resolves");
            assert_eq!(
                resolved.never_write,
                vec![rw.join("door"), root.join("elsewhere").join("secret")]
            );
            assert!(resolved.parents.contains(&root.join("elsewhere")));
            // A link on the way that leads through another link in a write folder: both are
            // closed, or the second could be pointed somewhere else.
            std::os::unix::fs::symlink(w.join("hop"), w.join("entry")).expect("symlink");
            std::os::unix::fs::symlink(&elsewhere, w.join("hop")).expect("symlink");
            let resolved = resolve(&Confinement {
                write: vec![w.clone()],
                never_write: vec![w.join("entry").join("secret")],
                network: Network::Off,
            })
            .expect("resolves");
            assert_eq!(
                resolved.never_write,
                vec![
                    rw.join("entry"),
                    rw.join("hop"),
                    root.join("elsewhere").join("secret")
                ]
            );
            std::os::unix::fs::symlink(w.join("loop-b"), w.join("loop-a")).expect("symlink");
            std::os::unix::fs::symlink(w.join("loop-a"), w.join("loop-b")).expect("symlink");
            let error = resolve(&Confinement {
                never_write: vec![w.join("loop-a")],
                ..Confinement::default()
            })
            .expect_err("a loop");
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        }
        #[cfg(target_os = "macos")]
        {
            // The Mac's own links: /tmp is /private/tmp and /var is /private/var.
            let resolved = resolve(&Confinement {
                write: vec![PathBuf::from("/tmp")],
                never_write: vec![PathBuf::from("/var/harnessui-not-made-yet")],
                network: Network::Off,
            })
            .expect("resolves");
            assert_eq!(resolved.write, vec![PathBuf::from("/private/tmp")]);
            assert_eq!(
                resolved.never_write,
                vec![PathBuf::from("/private/var/harnessui-not-made-yet")]
            );
        }
    }

    /// Not a test of its own: the test binary started again by [`marker_spec`] runs only this,
    /// with `RUNTIME_CONFINE_MARK` naming a file to make, and exits.
    #[test]
    fn mark_mode() {
        let Some(path) = std::env::var_os(MARK) else {
            return;
        };
        let _ = std::fs::write(path, b"ran");
        std::process::exit(0);
    }

    /// A child that makes `marker` when it runs: the test binary in [`mark_mode`].
    fn marker_spec(marker: &Path) -> SpawnSpec {
        SpawnSpec::new(exe(), std::env::temp_dir())
            .args([
                "--exact",
                "spawn_confine::tests::mark_mode",
                "--test-threads=1",
                "-q",
            ])
            .env(EnvSpec::minimal().set(MARK, marker.to_str().expect("utf-8 path")))
    }

    /// Every spawn entry point that can return an error refuses `spec` with Unsupported.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    fn refused_everywhere(spec: &SpawnSpec) {
        let kind = |result: io::Result<crate::spawn::ManagedChild>| result.err().map(|e| e.kind());
        assert_eq!(
            kind(crate::spawn::spawn(spec.clone())),
            Some(io::ErrorKind::Unsupported)
        );
        #[cfg(unix)]
        assert_eq!(
            kind(crate::spawn::spawn_with_fds(spec.clone(), Vec::new())),
            Some(io::ErrorKind::Unsupported)
        );
        #[cfg(windows)]
        assert_eq!(
            kind(crate::spawn::spawn_with_handles(spec.clone(), Vec::new())),
            Some(io::ErrorKind::Unsupported)
        );
        assert_eq!(
            try_command_wrap(spec).err().map(|e| e.kind()),
            Some(io::ErrorKind::Unsupported)
        );
    }

    #[cfg(not(target_os = "macos"))]
    #[tokio::test]
    async fn unsupported_system_refuses_instead_of_running_unconfined() {
        let dir = tempfile::tempdir().expect("tempdir");
        let marker = dir.path().join("ran");
        let confined = marker_spec(&marker).confine(Confinement {
            write: vec![dir.path().to_path_buf()],
            ..Confinement::default()
        });
        refused_everywhere(&confined);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!marker.exists(), "a confined spec ran unconfined");
        // The same spec without the confinement runs: the test would see one that ran.
        let status = crate::spawn::spawn(marker_spec(&marker))
            .expect("unconfined spawn")
            .wait()
            .await
            .expect("wait");
        assert!(status.success());
        assert!(marker.exists());
        assert_eq!(confinement_available(), Err(Unavailable::NotOnThisSystem));
    }

    #[test]
    fn command_wrap_never_drops_a_confinement() {
        let dir = tempfile::tempdir().expect("tempdir");
        let marker = dir.path().join("ran");
        let spec = marker_spec(&marker).confine(Confinement {
            write: vec![dir.path().to_path_buf()],
            ..Confinement::default()
        });
        // The entry point that can fail applies the confinement, or says why not.
        let wrapped = try_command_wrap(&spec);
        #[cfg(target_os = "macos")]
        {
            let wrap = wrapped.expect("macOS confines");
            let command = wrap.command().as_std();
            assert_eq!(command.get_program(), OsStr::new(macos::SANDBOX_EXEC));
            let args: Vec<&OsStr> = command.get_args().collect();
            assert_eq!(args.first(), Some(&OsStr::new("-p")));
            assert!(args.contains(&exe().as_os_str()), "{args:?}");
        }
        #[cfg(not(target_os = "macos"))]
        assert_eq!(
            wrapped.err().map(|e| e.kind()),
            Some(io::ErrorKind::Unsupported)
        );
        // The one that cannot fail refuses: a debug build panics...
        #[cfg(debug_assertions)]
        {
            let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::spawn::command_wrap(&spec)
            }));
            assert!(caught.is_err(), "command_wrap took a confined spec");
        }
        // ...and a release build hands out a command that never starts this program.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let why = io::Error::from(io::ErrorKind::Unsupported);
        let mut refused = crate::spawn::refusing_wrap(&why);
        assert_ne!(
            refused.command().as_std().get_program(),
            spec.program.as_os_str()
        );
        let error = runtime
            .block_on(async { refused.spawn().err() })
            .expect("refused");
        assert_eq!(error.kind(), io::ErrorKind::Unsupported);
        // Even taken out of its wrapper the command has nothing to run.
        let mut bare = crate::spawn::refusing_wrap(&why).into_command();
        assert!(runtime.block_on(async { bare.spawn().err() }).is_some());
        std::thread::sleep(Duration::from_millis(300));
        assert!(!marker.exists(), "the confined program ran");
    }

    struct FakeClock {
        start: Instant,
        passed: Mutex<Duration>,
    }

    impl FakeClock {
        fn advance(&self, by: Duration) {
            *self.passed.lock().expect("clock") += by;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            self.start + *self.passed.lock().expect("clock")
        }
    }

    #[test]
    fn a_failed_self_test_is_tried_again_after_a_minute() {
        let memory = Mutex::new(Memory::new());
        let clock = FakeClock {
            start: Instant::now(),
            passed: Mutex::new(Duration::ZERO),
        };
        let runs = AtomicUsize::new(0);
        let fail = || {
            runs.fetch_add(1, Ordering::SeqCst);
            Err(Unavailable::SelfTestFailed("the probe hung".to_owned()))
        };
        let pass = || {
            runs.fetch_add(1, Ordering::SeqCst);
            Ok(())
        };
        let failed = Err(Unavailable::SelfTestFailed("the probe hung".to_owned()));
        assert_eq!(remembered(&memory, &clock, fail), failed);
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        // Within the minute the same answer comes back without a new run.
        clock.advance(Duration::from_secs(59));
        assert_eq!(remembered(&memory, &clock, pass), failed);
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        // After it, the next call tries again.
        clock.advance(Duration::from_secs(2));
        assert_eq!(remembered(&memory, &clock, pass), Ok(()));
        assert_eq!(runs.load(Ordering::SeqCst), 2);
        // An Ok is kept for the app's life.
        clock.advance(Duration::from_secs(30 * 24 * 3600));
        assert_eq!(remembered(&memory, &clock, fail), Ok(()));
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }
}
