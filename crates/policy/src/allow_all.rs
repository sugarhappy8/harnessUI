//! Allow all (0.0.4): what still asks while a chat is in Allow all.
//!
//! [`crate::evaluate`] reads two facts a describer puts on an action: `keep_asking` (the
//! action asks whatever the mode) and `network` (the action asks once untrusted content
//! has entered the turn, D9). This module decides those facts for command lines
//! ([`command_facts`]), for the labels of web page buttons ([`web_label`]) and for
//! external tools ([`external`]); [`crate::files::keep_asking`] decides them for file
//! writes. The computer and git describers set them from what they already know.
//!
//! The rules, as the user is shown them:
//!
//! 1. Deleting: a delete program whatever its flags (`rm`, `unlink`, `rmdir`, `shred`,
//!    `del`, `erase`, `rd`, `Remove-Item` and its aliases, `git rm`, `git clean`,
//!    `find -delete`), and leaving a file empty (`> file`, `'' > file`, `Set-Content file
//!    ''`, `New-Item -Force`, the null device copied over a file; see [`empties_a_file`]).
//! 2. Discarding or destroying work or the system: `git reset --hard`, a forced push,
//!    disk and system programs, registry edits, elevation.
//! 3. A command that cannot be fully broken down (redirections, variables, command
//!    substitution, subshells, `eval`, `Invoke-Expression`, wrappers, inline interpreter
//!    code) when its text holds a delete or destroy word from rules 1 and 2 or a
//!    file-removal call of a common language. Without such a word it is allowed.
//! 4. Sensitive places: a `.git` folder, shell start-up files, git and ssh
//!    configuration, autostart locations.
//! 5. Publishing: `git push` and commands that publish or deploy.
//! 8. After untrusted content entered the turn: a command that names a network program,
//!    or that cannot be fully broken down and can hide what it runs
//!    ([`may_hide_or_reach`]). A line that only has a glob, a redirection to a file or a
//!    variable as an argument still shows every program it runs, and is judged by them.
//! 9. (0.0.6) A coding assistant (Claude Code, Codex and the like) or a token that turns
//!    off one's permission checks ([`crate::command::coding_apps`]): it asks in Ask first
//!    and Allow all, runs in Full access (D11 as amended for 0.0.6), and counts as reaching
//!    the network. Sensitive places (rule 4) include their settings.
//!
//! Like the terminal classifier it builds on, this is a guard against accidents and
//! obvious abuse, not a security boundary. It reads the command line. What a script file
//! or a program does once it runs cannot be seen from here.

use crate::command::{
    DELETES, ELEVATION, GIT_KNOWN, Parsed, SYSTEM, Shell, SimpleCommand, WRAPPERS, has_inline_flag,
    is_read_only, parse_lenient, program_name, rg_runs_pre, sort_runs_program,
};
use crate::engine::KeepAsking;
use crate::files::{WriteKind, always_ask_reason};
use crate::path::Flavor;

/// What Allow all needs to know about one command line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandFacts {
    /// Why the command still asks in Allow all, if it does, with a sentence that names
    /// what was found.
    pub keep_asking: Option<(KeepAsking, String)>,
    /// The command names a network program or cannot be fully broken down.
    pub network: bool,
    /// [0.6.5 E3.8a] Narrower than `network`: the command explicitly names a network
    /// program, a git network subcommand, or a package install/download command.
    pub internet: bool,
    /// The command could not be fully broken down (its text was scanned for words).
    pub opaque: bool,
    /// 0.0.6: why the command starts a coding assistant or turns off one's permission
    /// checks ([`crate::command::coding_apps`]). Such a command asks in Ask first and Allow
    /// all, runs in Full access (D11 as amended for 0.0.6), and counts as reaching the
    /// network.
    pub coding_app: Option<String>,
}

/// Programs that delete or empty files, beyond [`DELETES`]. That list also decides what a
/// grant can cover in Ask mode, so it stays as it is. PowerShell's `clc` and `cli` are in
/// [`text_commands::CLEAR_ALIASES`].
const MORE_DELETES: &[&str] = &[
    "truncate",
    "clear-content",
    "clear-item",
    "clear-recyclebin",
    "rimraf",
    "deltree",
    "rmtrash",
    "trash-put",
    "sdelete",
];

/// Programs that change how the system works, beyond [`SYSTEM`].
const MORE_SYSTEM: &[&str] = &["netsh", "set-mppreference", "set-executionpolicy", "fsutil"];

/// Programs that run another program, beyond [`WRAPPERS`]. Package runners such as `npx`
/// are not here: `npx vitest run` is a plain test run, and what they are handed is read
/// like any other program's arguments (`npx rimraf dist` asks).
pub(crate) const MORE_WRAPPERS: &[&str] = &[
    "busybox",
    "toybox",
    "forfiles",
    "wsl",
    "invoke-item",
    "ii",
    "mshta",
    "wscript",
    "cscript",
    "rundll32",
    "regsvr32",
    "msiexec",
    "wmic",
];

/// Delete verbs. As an argument of its own they are handed to another program
/// (`cargo clean`, `kubectl delete pod x`, `npm uninstall x`); in a command that cannot be
/// broken down they count wherever they stand as a word.
const DELETE_VERBS: &[&str] = &[
    "delete",
    "remove",
    "purge",
    "prune",
    "clean",
    "distclean",
    "uninstall",
    "destroy",
    "rmtree",
    "drop",
];

/// Delete verbs that count as the name of a flag: `--delete`, `-delete`, `/purge`,
/// `--remove-orphans`. Program names such as `rm` do not: `docker run --rm` deletes no file.
const DELETE_FLAGS: &[&str] = &[
    "delete", "remove", "purge", "prune", "erase", "wipe", "clean",
];

/// Words that publish in the user's name when handed to a program: `npm publish`,
/// `docker push`, `firebase deploy`.
const PUBLISH_VERBS: &[&str] = &["publish", "deploy", "upload", "push"];

/// Programs that talk to other machines (rule 8).
const NETWORK_PROGRAMS: &[&str] = &[
    "curl",
    "wget",
    "invoke-webrequest",
    "iwr",
    "irm",
    "invoke-restmethod",
    "nc",
    "ncat",
    "netcat",
    "socat",
    "ssh",
    "scp",
    "sftp",
    "ftp",
    "tftp",
    "lftp",
    "telnet",
    "rsync",
    "start-bitstransfer",
    "bitsadmin",
    "certutil",
    "gh",
    "aws",
    "az",
    "gcloud",
    "smbclient",
    "nslookup",
    "dig",
    "ping",
    "resolve-dnsname",
    "test-netconnection",
    "tnc",
    "test-connection",
    "sendmail",
    "mail",
    "send-mailmessage",
];

/// Git subcommands that talk to another machine.
const GIT_NETWORK: &[&str] = &["push", "fetch", "pull", "clone", "ls-remote", "submodule"];

/// File-removal calls of common languages, as they appear in inline code. Matched
/// anywhere in the lower-cased text.
const REMOVAL_CALLS: &[&str] = &[
    "os.remove",
    "os.unlink",
    "os.rmdir",
    "removedirs",
    "shutil.rmtree",
    "rmtree",
    "fs.rm",
    "fs.unlink",
    "rimraf",
    "file.delete",
    "directory.delete",
    "files.delete",
    "fileutils.rm",
    "unlink(",
    "unlinksync",
    ".rm(",
    "rmsync",
    ".rmdir(",
    "rmdirsync",
    ".delete(",
    "deletefile",
    "rm_rf",
    "removeall",
    "remove_file",
    "remove_dir",
    "emptydir",
    "send2trash",
    "truncate(",
    "truncatesync",
    "ftruncate",
];

/// Calls that turn encoded text back into something to run.
const DECODERS: &[&str] = &[
    "frombase64string",
    "b64decode",
    "base64decode",
    "decodebase64",
    "atob(",
];

/// For an interpreter or shell: the letters of the short flags that take code to run
/// (`python -c`, `perl -e`, `bash -c`). Flags can be bundled (`bash -lc`, `perl -pe`), so a
/// bundle that holds one of the letters counts. `None` for any other program.
fn code_flags(name: &str) -> Option<&'static str> {
    Some(match name {
        "sh" | "bash" | "zsh" | "dash" | "fish" | "ksh" | "ash" | "csh" | "tcsh" => "c",
        "py" => "c",
        n if n.starts_with("python") || n.starts_with("pypy") => "c",
        "node" | "nodejs" => "ep",
        "bun" | "deno" | "osascript" | "r" | "rscript" => "e",
        n if n.starts_with("ruby") || n.starts_with("perl") || n.starts_with("lua") => "e",
        n if n.starts_with("php") => "rbe",
        "pwsh" | "powershell" => "",
        _ => return None,
    })
}

/// Whether an interpreter called with flags only, and these flags, runs no code handed to
/// it: it prints its version or its help, or (Node.js) runs the test files it finds, which
/// is running files like any `npm test`. Every flag must be one of these; anything else
/// keeps the line unread.
fn takes_no_code(name: &str, args: &[String]) -> bool {
    if args.is_empty() {
        return false;
    }
    let informs = args
        .iter()
        .all(|a| matches!(a.as_str(), "--version" | "--help"));
    let node_tests = matches!(name, "node" | "nodejs")
        && args.iter().any(|a| a == "--test")
        && args
            .iter()
            .all(|a| a == "--test" || a.starts_with("--test-"));
    informs || node_tests
}

/// Whether an interpreter is started as a small web server (`python -m http.server`,
/// `php -S`).
fn serves_files(name: &str, args: &[String]) -> bool {
    let python = name == "py" || name.starts_with("python") || name.starts_with("pypy");
    (python
        && args
            .windows(2)
            .any(|w| w[0] == "-m" && matches!(w[1].as_str(), "http.server" | "simplehttpserver")))
        || (name.starts_with("php") && args.iter().any(|a| a == "-s"))
}

/// [0.6.5 E3.8a] Whether a simple command installs or downloads packages from the
/// internet. Single list shared by confinement and any future package-install checks.
pub fn installs_packages(name: &str, args: &[String]) -> bool {
    fn first_subcommand<'a>(
        slice: &'a [String],
        value_flags: &[&str],
        skip_plus: bool,
    ) -> Option<(usize, &'a str)> {
        let mut i = 0;
        while i < slice.len() {
            let a = slice[i].as_str();
            if a == "--" {
                return None;
            }
            if skip_plus && a.starts_with('+') {
                i += 1;
                continue;
            }
            if value_flags.contains(&a) {
                i += 2;
                continue;
            }
            if a.starts_with('-') {
                i += 1;
                continue;
            }
            return Some((i, a));
        }
        None
    }
    const NPM_VALUE_FLAGS: &[&str] = &[
        "-w",
        "--workspace",
        "--prefix",
        "-c",
        "--cache",
        "--registry",
        "--userconfig",
        "--loglevel",
        "--color",
        "--script-shell",
        "--node-options",
    ];
    const PNPM_VALUE_FLAGS: &[&str] = &[
        "-c",
        "--dir",
        "-f",
        "--filter",
        "--workspace-dir",
        "--config",
        "--store-dir",
        "--registry",
        "--loglevel",
        "--color",
    ];
    const YARN_VALUE_FLAGS: &[&str] = &[
        "--cwd",
        "--modules-folder",
        "--cache-folder",
        "--registry",
        "--mutex",
    ];
    const BUN_VALUE_FLAGS: &[&str] = &["--cwd", "-c", "--config", "--env-file", "--backend"];
    const CARGO_VALUE_FLAGS: &[&str] = &[
        "-z",
        "--config",
        "--color",
        "-c",
        "--target-dir",
        "--manifest-path",
        "--explain",
    ];
    const UV_VALUE_FLAGS: &[&str] = &[
        "--directory",
        "--project",
        "--cache-dir",
        "--config-file",
        "--color",
        "--python",
        "-p",
    ];
    const PIP_VALUE_FLAGS: &[&str] = &[
        "-i",
        "--index-url",
        "--extra-index-url",
        "--proxy",
        "--cache-dir",
        "--python",
        "--trusted-host",
        "--retries",
        "--timeout",
        "--exists-action",
        "--log",
        "--root-user-action",
    ];
    const PIPX_VALUE_FLAGS: &[&str] = &["--python", "--spec", "--index-url", "--pip-args"];
    match name {
        "npx" | "bunx" | "uvx" => true,
        "npm" | "pnpm" | "yarn" | "bun" => {
            let flags = match name {
                "npm" => NPM_VALUE_FLAGS,
                "pnpm" => PNPM_VALUE_FLAGS,
                "yarn" => YARN_VALUE_FLAGS,
                _ => BUN_VALUE_FLAGS,
            };
            let Some((at, sub)) = first_subcommand(args, flags, false) else {
                // `yarn` on its own is `yarn install`.
                return name == "yarn"
                    && !args
                        .iter()
                        .any(|a| matches!(a.as_str(), "--version" | "-v" | "--help" | "-h"));
            };
            matches!(sub, "install" | "i" | "add" | "ci")
                || match name {
                    "npm" => {
                        matches!(
                            sub,
                            "update"
                                | "up"
                                | "upgrade"
                                | "exec"
                                | "x"
                                | "install-test"
                                | "it"
                                | "install-ci-test"
                                | "cit"
                        ) || (matches!(sub, "create" | "init")
                            // `npm init vite` downloads what it runs; `npm init -y` only
                            // writes package.json.
                            && first_subcommand(&args[at + 1..], flags, false).is_some())
                    }
                    "pnpm" => matches!(
                        sub,
                        "dlx" | "update" | "up" | "upgrade" | "create" | "install-test" | "it"
                    ),
                    "yarn" => matches!(sub, "dlx" | "up" | "upgrade" | "create"),
                    _ => matches!(sub, "update" | "upgrade" | "x" | "create" | "init"),
                }
        }
        "pipx" => first_subcommand(args, PIPX_VALUE_FLAGS, false)
            .is_some_and(|(_, s)| matches!(s, "install" | "run")),
        "uv" => {
            let Some((idx, sub)) = first_subcommand(args, UV_VALUE_FLAGS, false) else {
                return false;
            };
            let next =
                || first_subcommand(&args[idx + 1..], UV_VALUE_FLAGS, false).map(|(_, next)| next);
            match sub {
                "add" | "sync" | "lock" => true,
                "pip" => next() == Some("install"),
                "tool" => matches!(next(), Some("install" | "run")),
                _ => false,
            }
        }
        "cargo" => first_subcommand(args, CARGO_VALUE_FLAGS, true)
            .is_some_and(|(_, s)| matches!(s, "install" | "fetch")),
        "go" => first_subcommand(args, &["-c"], false)
            .is_some_and(|(_, s)| matches!(s, "get" | "install")),
        "gem" | "brew" => first_subcommand(args, &[], false).is_some_and(|(_, s)| s == "install"),
        n if n == "pip" || n == "pip3" || n.starts_with("pip3.") => {
            first_subcommand(args, PIP_VALUE_FLAGS, false).is_some_and(|(_, s)| s == "install")
        }
        n if n == "py" || n.starts_with("python") || n.starts_with("pypy") => {
            if let Some(pos) = args
                .windows(2)
                .position(|w| w[0] == "-m" && (w[1] == "pip" || w[1] == "pip3"))
            {
                first_subcommand(&args[pos + 2..], PIP_VALUE_FLAGS, false)
                    .is_some_and(|(_, s)| s == "install")
            } else {
                false
            }
        }
        _ => false,
    }
}

/// What was found in one command line.
#[derive(Default)]
struct Found {
    delete: Option<String>,
    destroy: Option<String>,
    hidden: Option<String>,
    publish: Option<String>,
    sensitive: Option<String>,
    network: bool,
    internet: bool,
    opaque: bool,
    coding_app: Option<String>,
}

impl Found {
    fn note(&mut self, kind: KeepAsking, why: impl FnOnce() -> String) {
        let slot = match kind {
            KeepAsking::Delete => &mut self.delete,
            KeepAsking::Destroy => &mut self.destroy,
            KeepAsking::Hidden => &mut self.hidden,
            KeepAsking::Publish => &mut self.publish,
            _ => &mut self.sensitive,
        };
        if slot.is_none() {
            *slot = Some(why());
        }
    }

    fn any(&self) -> bool {
        self.delete.is_some()
            || self.destroy.is_some()
            || self.hidden.is_some()
            || self.publish.is_some()
            || self.sensitive.is_some()
    }

    fn finish(self) -> CommandFacts {
        let keep_asking = None
            .or(self.delete.map(|why| (KeepAsking::Delete, why)))
            .or(self.destroy.map(|why| (KeepAsking::Destroy, why)))
            .or(self.hidden.map(|why| (KeepAsking::Hidden, why)))
            .or(self.publish.map(|why| (KeepAsking::Publish, why)))
            .or(self.sensitive.map(|why| (KeepAsking::Sensitive, why)));
        CommandFacts {
            keep_asking,
            network: self.network,
            internet: self.internet,
            opaque: self.opaque,
            coding_app: self.coding_app,
        }
    }
}

/// The Allow-all facts of a command line. `strict` is what [`crate::command::parse`]
/// made of it.
pub fn command_facts(shell: Shell, line: &str, strict: &Parsed) -> CommandFacts {
    // The text is read as the POSIX shell reads it: two lines joined by a backslash are
    // one (as `parse` reads them).
    let joined;
    let line = if shell == Shell::Posix {
        joined = crate::command::join_lines(line);
        joined.as_ref()
    } else {
        line
    };
    // For this mode a PowerShell double-quoted string with nothing to expand is the
    // literal it is; on Windows almost every quoted argument is written that way.
    let lenient;
    let parsed = match (strict, shell) {
        (Parsed::Complex { .. }, Shell::PowerShell) => {
            lenient = parse_lenient(shell, line);
            &lenient
        }
        _ => strict,
    };
    let mut found = Found::default();
    let mut only_reads = false;
    // Whether the line may hide a program or reach another machine (rule 8).
    let hides;
    match parsed {
        Parsed::Plain(commands) => {
            for command in commands {
                simple(shell, command, &mut found);
            }
            if let [only] = commands.as_slice()
                && program_name(&only.program) == "out-file"
            {
                found.note(KeepAsking::Delete, || {
                    "Out-File with nothing piped into it leaves the file empty".into()
                });
            }
            only_reads = commands.iter().all(is_read_only);
            // A wrapper, inline code, `find -exec`: what runs is not on the line.
            hides = found.opaque;
        }
        Parsed::Complex { reason } => {
            found.opaque = true;
            // A program told to run a command of its own hides it here too.
            let mut runs_one = false;
            if shell == Shell::Posix {
                for command in crate::command::posix_commands(line) {
                    if own_command::runs_one(&program_name(&command.program), &command.args) {
                        runs_one = true;
                        found.note(KeepAsking::Hidden, || runs_its_own(&command.program));
                    }
                }
            }
            hides = runs_one || could_not_be_read(reason) || may_hide_or_reach(shell, line);
        }
    }
    if found.opaque {
        // Rule 3: the text is all there is to go by.
        scan(shell, line, &mut found);
    }
    if hides {
        // Rule 8: it may reach the network.
        found.network = true;
    }
    // Rule 9 (0.0.6): a coding assistant, or a token that turns off its permission checks.
    // It works online with the user's account and can change files on its own, so it asks
    // and counts as reaching the network.
    if let Some(why) = crate::command::coding_apps::find(line, parsed) {
        found.network = true;
        found.note(KeepAsking::Hidden, || why.clone());
        found.coding_app = Some(why);
    }
    if !only_reads && !found.any() {
        sensitive_place(line, &mut found);
    }
    found.finish()
}

fn runs_its_own(program: &str) -> String {
    format!("{program} is told to run another command, which this line does not show")
}

/// One simple command of literal words.
fn simple(shell: Shell, command: &SimpleCommand, found: &mut Found) {
    let name = program_name(&command.program);
    let name = name.as_str();
    let program = &command.program;
    let args: Vec<String> = command
        .args
        .iter()
        .map(|a| a.to_ascii_lowercase())
        .collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    if NETWORK_PROGRAMS.contains(&name) {
        found.network = true;
        found.internet = true;
    }
    if installs_packages(name, &args) {
        found.internet = true;
    }
    // Rules 1 and 2: the program itself.
    let clears = shell == Shell::PowerShell
        && text_commands::CLEAR_ALIASES.contains(&program.to_ascii_lowercase().as_str());
    if DELETES.contains(&name) || MORE_DELETES.contains(&name) || clears {
        found.note(KeepAsking::Delete, || format!("{program} deletes files"));
        return;
    }
    if ELEVATION.contains(&name) {
        found.note(KeepAsking::Destroy, || {
            format!("{program} runs a command with elevated rights")
        });
        return;
    }
    if SYSTEM.contains(&name) || MORE_SYSTEM.contains(&name) || name.starts_with("mkfs") {
        found.note(KeepAsking::Destroy, || {
            format!("{program} changes the disk or the system")
        });
        return;
    }
    if name.starts_with("remove-") || name.starts_with("uninstall-") {
        found.note(KeepAsking::Delete, || format!("{program} removes things"));
        return;
    }
    if name == "find" {
        if has("-delete") {
            found.note(KeepAsking::Delete, || "find -delete deletes files".into());
        }
        if args
            .iter()
            .any(|a| matches!(a.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir"))
        {
            found.opaque = true;
        }
        for (idx, arg) in args.iter().enumerate() {
            if matches!(arg.as_str(), "-fprint" | "-fprint0" | "-fprintf" | "-fls")
                && let Some(target) = command.args.get(idx + 1)
            {
                sensitive_place(target, found);
            }
        }
        return;
    }
    if (name == "rg" && rg_runs_pre(&args)) || (name == "sort" && sort_runs_program(&args)) {
        found.opaque = true;
    }
    if name == "git" {
        git(command, &args, found);
        return;
    }
    // Rule 3: a program that runs another command, or code given on the command line.
    if WRAPPERS.contains(&name) || MORE_WRAPPERS.contains(&name) {
        found.opaque = true;
        return;
    }
    // A program told, in a small language or an option of its own, to run a command. The
    // words of that command can be put together inside it, so no reading of this line
    // shows them: it hides what it runs.
    if own_command::runs_one(name, &command.args) {
        found.opaque = true;
        found.note(KeepAsking::Hidden, || runs_its_own(program));
        return;
    }
    // A web server started from the command line listens on the network.
    if serves_files(name, &args) {
        found.network = true;
    }
    if has_inline_flag(name, &command.args, &args) {
        found.opaque = true;
    }
    if let Some(letters) = code_flags(name) {
        // Code on the command line, also in a bundle of short flags.
        let bundled = args.iter().any(|a| {
            a.starts_with('-') && !a.starts_with("--") && a.contains(|c| letters.contains(c))
        });
        // No file to run: the code comes from standard input (`… | sh`), unless the
        // flags ask for something that takes no code at all.
        let no_file = !args.iter().any(|a| !a.starts_with('-')) && !takes_no_code(name, &args);
        if bundled || no_file {
            found.opaque = true;
        }
        if matches!(name, "powershell" | "pwsh") {
            powershell_host(program, &args, found);
        }
    }
    if name == "robocopy" && args.iter().any(|a| matches!(a.as_str(), "/mir" | "/purge")) {
        found.note(KeepAsking::Delete, || {
            "robocopy with /MIR or /PURGE deletes files in the destination".into()
        });
    }
    // Rule 1: commands that leave a file empty or delete what they packed.
    if matches!(name, "new-item" | "ni") {
        let forced = args
            .iter()
            .any(|a| a.len() >= 2 && "-force".starts_with(a.as_str()));
        let not_a_file = args.iter().any(|a| {
            matches!(
                a.as_str(),
                "directory" | "container" | "junction" | "symboliclink" | "hardlink"
            )
        });
        if forced && !not_a_file {
            found.note(KeepAsking::Delete, || {
                "New-Item -Force replaces an existing file with an empty one".into()
            });
        }
    }
    if name == "set-content" && command.args.iter().any(String::is_empty) {
        found.note(KeepAsking::Delete, || {
            "Set-Content with an empty value leaves the file empty".into()
        });
    }
    if name == "zip"
        && command.args.iter().any(|a| {
            a == "--move" || (a.starts_with('-') && !a.starts_with("--") && a.contains('m'))
        })
    {
        found.note(KeepAsking::Delete, || {
            "zip -m deletes the files it packs".into()
        });
    }
    if matches!(name, "7z" | "7za" | "7zr") && has("-sdel") {
        found.note(KeepAsking::Delete, || {
            "7z -sdel deletes the files it packs".into()
        });
    }
    if is_read_only(command) {
        return;
    }
    // A delete, publish or network word handed to this program as an argument of its own.
    for (arg, exact) in args.iter().zip(&command.args) {
        if arg.contains(char::is_whitespace) {
            // Several words in one argument: a command or code for the program to run
            // (`ssh host "rm -rf x"`, `forfiles /c "cmd /c del @path"`).
            scan(shell, exact, found);
            if arg
                .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
                .any(|word| NETWORK_PROGRAMS.contains(&strip_extension(word)))
                || arg.contains("://")
            {
                found.network = true;
            }
            continue;
        }
        if let Some(flag) = flag_name(arg) {
            if DELETE_FLAGS.iter().any(|verb| names_verb(flag, verb)) {
                found.note(KeepAsking::Delete, || {
                    format!("{program} is given {arg}, which deletes")
                });
            }
            continue;
        }
        let word = arg.as_str();
        // A delete program may be named by its path (`npx ./node_modules/.bin/rimraf`).
        let base = program_name(word);
        if DELETES.contains(&base.as_str())
            || MORE_DELETES.contains(&base.as_str())
            || DELETE_VERBS.contains(&word)
        {
            found.note(KeepAsking::Delete, || {
                format!("{program} is given \"{arg}\", which deletes")
            });
        } else if matches!(word, "/dev/null" | "nul") {
            found.note(KeepAsking::Delete, || {
                format!("{program} is given {arg}, which discards or empties a file")
            });
        } else if PUBLISH_VERBS.contains(&word) {
            found.note(KeepAsking::Publish, || {
                format!("{program} {arg} publishes in your name")
            });
            found.network = true;
        } else if NETWORK_PROGRAMS.contains(&base.as_str())
            || word.contains("://")
            // A Windows share on another machine.
            || word.starts_with("\\\\")
        {
            found.network = true;
        }
    }
}

/// `--delete` → `delete`, `/purge` → `purge`; `None` for anything that is not a flag.
fn flag_name(arg: &str) -> Option<&str> {
    if let Some(rest) = arg.strip_prefix('-') {
        let rest = rest.trim_start_matches('-');
        return (!rest.is_empty()).then_some(rest);
    }
    // A Windows switch: one slash and a word, not a path.
    let rest = arg.strip_prefix('/')?;
    (!rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphabetic())).then_some(rest)
}

/// Whether a flag's name is `verb` or starts with it as a word (`delete-after`,
/// `remove-orphans`, `delete=1`).
fn names_verb(flag: &str, verb: &str) -> bool {
    flag.strip_prefix(verb)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '=', ':']))
}

/// `powershell` or `pwsh` as a program: an encoded command hides what runs; a command
/// given as text is not broken down here.
fn powershell_host(program: &str, args: &[String], found: &mut Found) {
    let mut runs_file = false;
    for arg in args {
        let Some(flag) = arg.strip_prefix('-') else {
            continue;
        };
        if flag.is_empty() {
            continue;
        }
        if flag == "ec" || "encodedcommand".starts_with(flag) {
            found.note(KeepAsking::Hidden, || {
                format!("{program} is given an encoded command, which hides what it runs")
            });
            found.opaque = true;
        } else if "command".starts_with(flag) {
            found.opaque = true;
        } else if "file".starts_with(flag) {
            runs_file = true;
        }
    }
    // Without -File, the first argument is the command to run.
    if !runs_file {
        found.opaque = true;
    }
}

/// `git`, whose subcommands are known.
fn git(command: &SimpleCommand, args: &[String], found: &mut Found) {
    // The subcommand, after git's own options. Options are case-sensitive: -c sets
    // configuration (which can name programs to run), -C changes folder.
    let mut i = 0;
    while i < command.args.len() {
        let a = command.args[i].as_str();
        if a.starts_with("-c") || a.starts_with("--config-env") || a.starts_with("--exec-path") {
            // What the subcommand itself does still counts (`git -c x=y restore .`).
            found.opaque = true;
            i += if matches!(a, "-c" | "--config-env") {
                2
            } else {
                1
            };
            continue;
        }
        if a == "-C" || a == "--git-dir" || a == "--work-tree" || a == "--namespace" {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        break;
    }
    let sub = args.get(i).map(String::as_str).unwrap_or("");
    let rest = args.get(i + 1..).unwrap_or(&[]);
    let rest_exact = command.args.get(i + 1..).unwrap_or(&[]);
    let has = |flag: &str| rest.iter().any(|a| a == flag);
    if GIT_NETWORK.contains(&sub) {
        found.network = true;
        found.internet = true;
    }
    // Options and subcommands that hand git a command to run.
    let runs_a_command = rest_exact.iter().any(|a| {
        ["--upload-pack", "--receive-pack", "--exec", "--config"]
            .iter()
            .any(|flag| a.starts_with(flag))
            || (a.starts_with("-x") && sub == "rebase")
            || (a.starts_with("-c") && sub == "clone")
            || (a.starts_with("-u") && sub == "clone")
    }) || (sub == "bisect"
        && rest
            .iter()
            .find(|a| !a.starts_with('-'))
            .map(String::as_str)
            == Some("run"))
        || (sub == "submodule" && has("foreach"));
    if runs_a_command {
        found.opaque = true;
    }
    match sub {
        "push" => {
            let forced = rest.iter().any(|a| {
                a.starts_with("--force")
                    || a == "--mirror"
                    || a == "--delete"
                    || a == "--prune"
                    || a.starts_with('+')
                    || a.starts_with(':')
            }) || rest_exact
                .iter()
                .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(['f', 'd']));
            if forced {
                found.note(KeepAsking::Destroy, || {
                    "git push with --force or --delete can discard commits on the other computer"
                        .into()
                });
            } else {
                found.note(KeepAsking::Publish, || {
                    "git push sends commits to another computer".into()
                });
            }
        }
        "clean" => found.note(KeepAsking::Delete, || "git clean deletes files".into()),
        "rm" => found.note(KeepAsking::Delete, || "git rm deletes files".into()),
        "reset" if has("--hard") => found.note(KeepAsking::Destroy, || {
            "git reset --hard discards changes".into()
        }),
        "checkout"
            if has("--force")
                || has("-f")
                || has("--")
                || has(".")
                || checks_out_files(rest_exact) =>
        {
            found.note(KeepAsking::Destroy, || {
                "git checkout of files discards changes that are not committed".into()
            });
        }
        "gc" if rest.iter().any(|a| a.starts_with("--prune")) => {
            found.note(KeepAsking::Destroy, || {
                "git gc --prune removes work that could still be recovered".into()
            });
        }
        "reflog" if matches!(rest.first().map(String::as_str), Some("expire" | "delete")) => {
            found.note(KeepAsking::Destroy, || {
                "git reflog expire and delete remove the record that work can be recovered from"
                    .into()
            });
        }
        "update-ref" if rest_exact.iter().any(|a| a == "-d" || a == "--delete") => {
            found.note(KeepAsking::Destroy, || {
                "git update-ref -d deletes a branch or another reference".into()
            });
        }
        "filter-branch" | "filter-repo" => {
            found.note(KeepAsking::Destroy, || {
                "rewriting history discards the commits it replaces".into()
            });
            // Its filters are commands of their own.
            found.opaque = true;
        }
        "restore" if !staged_only(rest_exact) => found.note(KeepAsking::Destroy, || {
            "git restore discards changes that are not committed".into()
        }),
        "switch" if has("--discard-changes") || has("--force") || has("-f") => {
            found.note(KeepAsking::Destroy, || {
                "git switch with --discard-changes throws away changes that are not committed"
                    .into()
            });
        }
        "stash" if matches!(rest.first().map(String::as_str), Some("drop" | "clear")) => {
            found.note(KeepAsking::Destroy, || {
                "git stash drop and clear discard stashed work".into()
            });
        }
        "branch" if rest_exact.iter().any(|a| a == "-D") || (has("--delete") && has("--force")) => {
            found.note(KeepAsking::Destroy, || {
                "git branch -D deletes a branch that may not be merged".into()
            });
        }
        "worktree" if rest.first().map(String::as_str) == Some("remove") => {
            found.note(KeepAsking::Delete, || {
                "git worktree remove deletes a folder".into()
            });
        }
        "config" if config_writes(rest) => found.note(KeepAsking::Sensitive, || {
            "git config changes git's configuration".into()
        }),
        "" => {}
        other if !GIT_KNOWN.contains(&other) => found.opaque = true,
        _ => {}
    }
}

/// `git checkout <commit> <path>...`: more than one name and no option that makes a
/// branch. It overwrites the files with the commit's version. A single name counts when it
/// looks like a file: git takes it for one unless a branch or commit is called that.
fn checks_out_files(rest: &[String]) -> bool {
    let makes_a_branch = rest.iter().any(|a| {
        matches!(
            a.as_str(),
            "-b" | "-B" | "--orphan" | "-t" | "--track" | "--detach" | "-d"
        )
    });
    let mut names = rest.iter().filter(|a| !a.starts_with('-'));
    !makes_a_branch
        && match (names.next(), names.next()) {
            (Some(only), None) => looks_like_a_file(only),
            (first, _) => first.is_some(),
        }
}

/// Whether the only name given to `git checkout` is a file or folder, not a branch, tag or
/// commit: `./x`, `../x`, `src/`, a pattern (`*.rs`, `:/`), or a last part with an ending
/// that starts with a letter (`src/main.rs`, `.env`). `v1.0`, `release/1.2`, `2.x`,
/// `v2.0.rc1` and `main...topic` are not files.
fn looks_like_a_file(name: &str) -> bool {
    let name = name.replace('\\', "/");
    if ["./", "../", ":"]
        .iter()
        .any(|start| name.starts_with(start))
        || name == ".."
        || name.ends_with('/')
        || name.contains(['*', '?', '['])
    {
        return true;
    }
    if name.contains("..") {
        return false;
    }
    let last = name.rsplit('/').next().unwrap_or(&name);
    let Some((stem, ending)) = last.rsplit_once('.') else {
        return false;
    };
    let version = stem
        .strip_prefix('v')
        .unwrap_or(stem)
        .starts_with(|c: char| c.is_ascii_digit());
    let of_a_version = matches!(
        ending.trim_end_matches(|c: char| c.is_ascii_digit()),
        "rc" | "alpha" | "beta" | "dev" | "pre"
    );
    ending.starts_with(|c: char| c.is_ascii_alphabetic())
        && ending != "x"
        && !(version && of_a_version)
}

/// `git restore` that touches the index only (`--staged` or `-S` without `--worktree`).
fn staged_only(rest: &[String]) -> bool {
    let staged = rest.iter().any(|a| a == "--staged" || a == "-S");
    let worktree = rest.iter().any(|a| a == "--worktree" || a == "-W");
    staged && !worktree
}

/// Whether `git config …` sets or removes a value (as opposed to showing one).
fn config_writes(rest: &[String]) -> bool {
    const READS: &[&str] = &[
        "--get",
        "--get-all",
        "--get-regexp",
        "--get-urlmatch",
        "--list",
        "-l",
        "get",
        "list",
    ];
    const WRITES: &[&str] = &[
        "--add",
        "--unset",
        "--unset-all",
        "--replace-all",
        "--rename-section",
        "--remove-section",
        "--edit",
        "-e",
        "set",
        "unset",
        "edit",
        "rename-section",
        "remove-section",
    ];
    if rest.iter().any(|a| WRITES.contains(&a.as_str())) {
        return true;
    }
    if rest.iter().any(|a| READS.contains(&a.as_str())) {
        return false;
    }
    // `git config name value` sets; `git config name` shows.
    rest.iter().filter(|a| !a.starts_with('-')).count() >= 2
}

/// The program name a token would be: no leading dashes, no Windows extension.
fn strip_extension(token: &str) -> &str {
    for ext in [".exe", ".cmd", ".bat", ".com", ".ps1"] {
        if let Some(stripped) = token.strip_suffix(ext) {
            return stripped;
        }
    }
    token
}

/// Rule 3: the words of a command that cannot be fully broken down. Case-insensitive, on
/// word boundaries: a word is a run of letters, digits, `_`, `-` and `.`, so `Remove-Item`
/// and `mkfs.ext4` are one word each and `removed`, `Format-Table` and `rmdir-test` do
/// not match `remove`, `format` and `rmdir`.
fn scan(shell: Shell, line: &str, found: &mut Found) {
    scan_text(&line.to_lowercase(), found);
    // Quotes and escapes inside a word do not change what runs (`r''m`, `r\m`, `d^el`,
    // PowerShell's backtick): the same words are looked for with them taken away.
    let unquoted: String = line
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\' | '`' | '^'))
        .collect();
    scan_text(&unquoted, found);
    // Commands that destroy by what they are given, not by a word of their own.
    text_commands::note(shell, line, found);
    if let Some(why) = empties_a_file(line) {
        found.note(KeepAsking::Delete, || why.into());
    }
}

/// What a command line starts with when it puts out nothing. Longest first.
const NOTHING: &[&str] = &[
    "write-output $null",
    "write-output ''",
    "write-output \"\"",
    "echo -n ''",
    "echo -n \"\"",
    "echo $null",
    "echo -n",
    "echo ''",
    "echo \"\"",
    "printf ''",
    "printf \"\"",
    "$null",
    "true",
    "''",
    "\"\"",
    ":",
    "",
];

/// Programs that write what is piped into them to a file.
const PIPED_WRITERS: &[&str] = &["set-content", "out-file", "tee"];

/// The part of a line before the next `;`, line break, `(`, `{`, `&&` or `||`, for every
/// such part.
fn segments(lower: &str) -> impl Iterator<Item = &str> {
    lower
        .split([';', '\n', '(', '{'])
        .flat_map(|part| part.split("&&"))
        .flat_map(|part| part.split("||"))
}

/// Rule 1 for a command that is read as text: the ways of leaving a file empty.
///
/// - A redirection with nothing in front of it, or with a command that puts out nothing:
///   `> f`, `: > f`, `true > f`, `echo -n > f`, `'' > f`, `$null > f`.
/// - Nothing piped into a program that writes a file: `'' | Set-Content f`.
/// - `Set-Content` or `Out-File` given `$null`.
/// - The null device used as what is copied: `cat /dev/null > f`.
/// - Code that writes an empty string to a file.
///
/// A redirection *to* the null device, an append (`>>`) and a command that puts out
/// something are not such ways.
fn empties_a_file(line: &str) -> Option<&'static str> {
    let lower = line.to_lowercase();
    for segment in segments(&lower) {
        let segment = segment.trim_start();
        for nothing in NOTHING {
            let Some(rest) = segment.strip_prefix(nothing) else {
                continue;
            };
            // `true` and `echo` are whole words: `truecolor` is something else.
            let ends = rest
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric());
            if !ends {
                continue;
            }
            let rest = rest.trim_start();
            let redirects =
                rest.starts_with('>') && !rest.starts_with(">>") && !rest.starts_with(">&");
            if redirects && !goes_nowhere(&rest[1..]) {
                return Some("a redirection with nothing to write leaves the file empty");
            }
            if !nothing.is_empty()
                && let Some(after) = rest.strip_prefix('|')
                && PIPED_WRITERS
                    .iter()
                    .any(|writer| after.trim_start().starts_with(writer))
            {
                return Some("writing nothing to a file leaves it empty");
            }
        }
        // `Set-Content f $null`, `Out-File f -InputObject $null`.
        for writer in ["set-content", "out-file"] {
            if let Some(at) = segment.find(writer)
                && used_as_a_value(&segment[at..], "$null")
            {
                return Some("writing $null to a file leaves it empty");
            }
        }
    }
    if used_as_a_value(&lower, "/dev/null") {
        return Some("the null device copied over a file leaves the file empty");
    }
    // Inline code: `open(p, 'w').write('')`, `writeFileSync(p, '')`, `WriteAllText(p, '')`.
    let squeezed: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squeezed.contains("write")
        && [",'')", ",\"\")", "('')", "(\"\")"]
            .iter()
            .any(|empty| squeezed.contains(empty))
    {
        return Some("writing an empty text to a file leaves it empty");
    }
    None
}

/// Whether what follows a `>` is the null device: output thrown away, not a file.
fn goes_nowhere(target: &str) -> bool {
    let target = target.trim_start();
    ["/dev/null", "$null", "nul"].iter().any(|null| {
        target.strip_prefix(null).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphanumeric())
        })
    })
}

/// Whether `null` stands in `text` as a value: not right after a `>` or a `<`, where it is
/// only where output goes to or input comes from.
fn used_as_a_value(text: &str, null: &str) -> bool {
    let mut from = 0;
    while let Some(found) = text[from..].find(null) {
        let at = from + found;
        from = at + null.len();
        let before = text[..at].trim_end().chars().next_back();
        if !matches!(before, Some('>' | '<')) {
            return true;
        }
    }
    false
}

/// The strict parser's words for a line it could not read at all (as opposed to one it
/// read and found something in that it does not break down). Such a line is not judged
/// by its words.
fn could_not_be_read(reason: &str) -> bool {
    reason.starts_with("the command could not be")
        || reason.starts_with("the command is ")
        || reason.starts_with("the shell grammar")
}

/// Programs and words that run something that is not named on the line, beyond the
/// wrappers: definitions and jobs.
const HIDERS: &[&str] = &[
    "function",
    "start-job",
    "set-alias",
    "new-alias",
    "sal",
    "nal",
    "new-object",
    "add-type",
    "trap",
];

/// Pieces of text that can hide a program or name another machine.
const HIDING_TEXT: &[&str] = &[
    "$(", // command substitution, in both shells
    "`",  // command substitution in sh; the escape character in PowerShell
    "<(", // process substitution
    ">(",
    "/dev/tcp", // bash opens a connection for a redirection to these
    "/dev/udp",
    "://",
    "]::", // a .NET call from PowerShell
    ".invoke(",
    "()", // a function definition in sh; a method call in PowerShell
    "-computername",
    "-encodedcommand",
];

/// Rule 8, for a line that is read as text: whether it can hide what it runs or reach
/// another machine.
///
/// A glob, a redirection to a file, a variable as an argument, a pipe between programs
/// and a loop all keep a line from being broken down into plain commands, but every
/// program still stands in the line by name. This looks for what does hide one: command
/// and process substitution, a variable or a quoted word where a program's name belongs,
/// the call operator, a wrapper or a shell where a program's name belongs, an
/// interpreter that is handed code, .NET calls. And for what reaches another machine by
/// name: the network programs, git's network commands, publishing, an address, a Windows
/// share. Names are looked for as written and with quotes and escapes taken away, as
/// [`scan`] does (`c\url`, `cu''rl`).
///
/// When in doubt it says yes: the price is one more question after untrusted content.
fn may_hide_or_reach(shell: Shell, line: &str) -> bool {
    let lower = line.to_lowercase();
    if HIDING_TEXT.iter().any(|piece| lower.contains(piece)) {
        return true;
    }
    // A share on another machine.
    if shell == Shell::PowerShell && lower.contains("\\\\") {
        return true;
    }
    let unquoted: String = lower
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\' | '^'))
        .collect();
    hides_by_position(shell, &lower)
        || hides_by_position(shell, &unquoted)
        || reaches_by_name(shell, &lower)
        || (shell == Shell::Posix && reaches_by_name(shell, &unquoted))
}

/// POSIX environment variables that inject code or alter which binary/library/startup
/// script runs.
const EXEC_HIJACK_ENV: &[&str] = &[
    "ld_preload",
    "ld_library_path",
    "ld_audit",
    "dyld_insert_libraries",
    "dyld_library_path",
    "dyld_framework_path",
    "dyld_fallback_library_path",
    "node_options",
    "bash_env",
    "env",
    "pythonstartup",
    "pythonpath",
    "rubyopt",
    "rubylib",
    "perl5opt",
    "perl5lib",
    "git_ssh_command",
    "git_ssh",
    "git_exec_path",
    "git_config_global",
    "git_config_system",
    "git_external_diff",
    "git_pager",
    "git_editor",
    "pager",
    "editor",
    "visual",
    "ifs",
    "path",
];

/// What stands where a program's name belongs, in every command of the line.
fn hides_by_position(shell: Shell, lower: &str) -> bool {
    for segment in segments(lower).flat_map(|s| s.split('|')) {
        let mut start = segment.trim_start();
        for keyword in [
            "then ", "do ", "else ", "elif ", "if ", "while ", "until ", "! ",
        ] {
            start = start.strip_prefix(keyword).unwrap_or(start).trim_start();
        }
        // `FOO=1 BAR=2 program`: the settings in front of a program are not its name,
        // unless one of them alters which binary, library, or startup script runs.
        if shell == Shell::Posix {
            while let Some((first, rest)) = start.split_once(char::is_whitespace) {
                let setting = first.split_once('=').filter(|(name, _)| {
                    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                });
                let Some((name, _)) = setting else {
                    break;
                };
                if EXEC_HIJACK_ENV.contains(&name) {
                    return true;
                }
                start = rest.trim_start();
            }
        }
        let hidden = match shell {
            // `$TOOL x`, `"$TOOL" x`, `'cu''rl' x`: not a plain name.
            Shell::Posix => start.starts_with(['$', '"', '\'']),
            // `& $tool`, `. .\script.ps1`, and a member call on a variable.
            Shell::PowerShell => {
                start.starts_with('&')
                    || start.starts_with(". ")
                    || (start.starts_with('$') && start.contains('('))
            }
        };
        if hidden {
            return true;
        }
        // A wrapper, a definition or another shell as the program.
        let word = start.split_whitespace().next().unwrap_or("");
        let name = program_name(word);
        let name = name.as_str();
        if WRAPPERS.contains(&name)
            || MORE_WRAPPERS.contains(&name)
            || HIDERS.contains(&name)
            || matches!(name, "powershell" | "pwsh")
        {
            return true;
        }
    }
    false
}

/// Names that reach another machine, anywhere in the line, and interpreters handed code.
fn reaches_by_name(shell: Shell, lower: &str) -> bool {
    // `$env:NAME` is a variable in PowerShell, not the program `env`.
    let text = if shell == Shell::PowerShell {
        lower.replace("$env:", "$")
    } else {
        lower.to_owned()
    };
    let words: Vec<&str> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .filter(|w| !w.is_empty())
        .map(strip_extension)
        .collect();
    let has = |word: &str| words.contains(&word);
    if words
        .iter()
        .any(|w| NETWORK_PROGRAMS.contains(w) || PUBLISH_VERBS.contains(w) || HIDERS.contains(w))
    {
        return true;
    }
    if has("git") && GIT_NETWORK.iter().any(|sub| has(sub)) {
        return true;
    }
    // A shell or an interpreter that is handed its code: through a pipe, from standard
    // input, or on the command line.
    let interpreter = words.iter().any(|w| code_flags(w).is_some());
    let handed_code = text.contains('|')
        || text.contains('<')
        || words.iter().any(|w| {
            w.strip_prefix('-')
                .is_some_and(|flag| !flag.starts_with('-') && flag.contains(['c', 'e', 'p', 'r']))
                || matches!(*w, "--eval" | "--print")
        });
    interpreter && handed_code
}

fn scan_text(lower: &str, found: &mut Found) {
    for call in REMOVAL_CALLS {
        if lower.contains(call) {
            found.note(KeepAsking::Delete, || {
                format!("the command contains \"{call}\", which deletes files")
            });
        }
    }
    for call in DECODERS {
        if lower.contains(call) {
            found.note(KeepAsking::Hidden, || {
                format!("the command decodes hidden text (\"{call}\") and may run it")
            });
        }
    }
    let (mut git, mut push, mut clean, mut base64, mut decode, mut ps_host) =
        (false, false, false, false, false, false);
    let mut encoded_flag = false;
    for raw in lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .filter(|t| !t.is_empty())
    {
        if raw == "--hard" {
            found.note(KeepAsking::Destroy, || {
                "the command contains \"--hard\" (git reset --hard discards changes)".into()
            });
        }
        // `.format(…)`: a method of something, never a program.
        let method = raw.starts_with('.');
        let token = raw.trim_matches('.');
        if let Some(flag) = token.strip_prefix('-') {
            let flag = flag.trim_start_matches('-');
            if DELETE_FLAGS.iter().any(|verb| names_verb(flag, verb)) {
                found.note(KeepAsking::Delete, || {
                    format!("the command contains \"{token}\", which deletes")
                });
            }
            if matches!(flag, "d" | "decode" | "decodehex") {
                decode = true;
            }
            if flag == "ec" || (!flag.is_empty() && "encodedcommand".starts_with(flag)) {
                encoded_flag = true;
            }
            continue;
        }
        let word = strip_extension(token);
        if DELETES.contains(&word)
            || MORE_DELETES.contains(&word)
            || DELETE_VERBS.contains(&word)
            || word.starts_with("remove-")
            || word.starts_with("uninstall-")
        {
            found.note(KeepAsking::Delete, || {
                format!("the command contains \"{token}\", which deletes")
            });
        }
        // `format` is an ordinary word too (`npm run format`): it counts where a program
        // stands ([`text_commands`]).
        if !method
            && (ELEVATION.contains(&word)
                || (SYSTEM.contains(&word) && word != "format")
                || MORE_SYSTEM.contains(&word)
                || word.starts_with("mkfs"))
        {
            found.note(KeepAsking::Destroy, || {
                format!("the command contains \"{token}\", which changes the disk or the system or runs with elevated rights")
            });
        }
        match word {
            "git" => git = true,
            "push" => push = true,
            "clean" => clean = true,
            "base64" | "certutil" => base64 = true,
            "powershell" | "pwsh" => ps_host = true,
            "publish" | "deploy" | "upload" => found.note(KeepAsking::Publish, || {
                format!("the command contains \"{token}\", which publishes in your name")
            }),
            _ => {}
        }
    }
    if push {
        found.note(KeepAsking::Publish, || {
            "the command contains \"push\", which sends your work to another computer".into()
        });
    }
    if git && clean {
        found.note(KeepAsking::Delete, || "git clean deletes files".into());
    }
    if (base64 && decode) || (ps_host && encoded_flag) {
        found.note(KeepAsking::Hidden, || {
            "the command decodes hidden text and may run it".into()
        });
    }
}

/// Rule 4 for commands: the line names a place that the file tools treat as sensitive
/// (the rules of [`always_ask_reason`]), or PowerShell's profile.
fn sensitive_place(line: &str, found: &mut Found) {
    let lower = line.to_lowercase().replace('\\', "/");
    if lower.contains("$profile") {
        found.note(KeepAsking::Sensitive, || {
            "the command names $PROFILE, PowerShell's start-up file".into()
        });
        return;
    }
    if lower.contains("start menu/programs/startup") || lower.contains("shell:startup") {
        found.note(KeepAsking::Sensitive, || {
            "the command names the Windows Startup folder".into()
        });
        return;
    }
    const FOLDERS: &[&str] = &[
        ".git",
        ".ssh",
        ".gnupg",
        "launchagents",
        "launchdaemons",
        ".claude",
        ".codex",
    ];
    for word in lower.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | ';' | '|' | '&' | '<' | '>' | '(' | ')' | '=' | ',' | '`'
            )
    }) {
        let word = word.trim_end_matches('/');
        if word.is_empty() {
            continue;
        }
        let last = word.rsplit('/').next().unwrap_or(word);
        let why = always_ask_reason(word, WriteKind::Edit, Flavor::Posix).or_else(|| {
            FOLDERS
                .contains(&last)
                .then_some("it is a git, ssh, gpg or autostart folder")
        });
        if let Some(why) = why {
            found.note(KeepAsking::Sensitive, || {
                format!("the command names {word}: {why}")
            });
            return;
        }
    }
}

/// Labels that spend money or send or publish something in the user's name. Matched as
/// whole words or phrases, like the browser's own list (`browser::intent`).
const PUBLISH_LABELS: &[&str] = &[
    "pay",
    "pay now",
    "buy",
    "buy now",
    "purchase",
    "order",
    "place order",
    "checkout",
    "check out",
    "transfer",
    "send",
    "post",
    "publish",
    // Lead's additions, on the same theme.
    "donate",
    "withdraw",
    "subscribe",
    "book",
    "reserve",
    "reply",
    "share",
    "authorize",
    "authorise",
    "approve",
];

/// Labels that destroy something.
const DESTROY_LABELS: &[&str] = &["delete", "remove"];

fn label_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

fn label_has(label: &[String], phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        let words = label_words(phrase);
        label
            .windows(words.len())
            .any(|window| window == words.as_slice())
    })
}

/// Why a click on a web page control with this label still asks in Allow all, if it
/// does: the label says it spends money, destroys something or publishes (rule 5).
/// Ordinary submissions ("Submit", "Confirm", "Search", "Next", "Log in", "Sign up") do
/// not.
pub fn web_label(label: &str) -> Option<KeepAsking> {
    let words = label_words(label);
    if words.is_empty() {
        return None;
    }
    if label_has(&words, DESTROY_LABELS) {
        Some(KeepAsking::Destroy)
    } else if label_has(&words, PUBLISH_LABELS) {
        Some(KeepAsking::Publish)
    } else {
        None
    }
}

/// Why a call of an external tool still asks in Allow all, if it does: its server marks
/// it destructive, or the user marked it always-ask (the two things that make it
/// always-ask in Ask mode, see [`crate::external_risk`]).
pub fn external(destructive_hint: Option<bool>, user_always_ask: bool) -> Option<KeepAsking> {
    (user_always_ask || destructive_hint == Some(true)).then_some(KeepAsking::MarkedDestructive)
}

mod own_command;
mod text_commands;

#[cfg(test)]
mod internet_tests {
    use crate::command::{Shell, classify};

    #[test]
    fn internet_fact_matches_network_programs_git_network_and_package_installs() {
        for line in [
            "curl https://example.com",
            "wget https://example.com/a",
            "git fetch origin",
            "git pull",
            "git push origin main",
            "git clone https://example.com/repo.git",
            "npm install lodash",
            "npm ci",
            "pnpm add vitest",
            "pnpm dlx create-vite",
            "yarn add react",
            "yarn dlx foo",
            "bun install",
            "bunx cowsay hi",
            "npx vitest run",
            "pip install requests",
            "pip3 install httpx",
            "python3 -m pip install pytest",
            "uv pip install ruff",
            "uv add pydantic",
            "uvx ruff check",
            "pipx install black",
            "pipx run black .",
            "cargo install ripgrep",
            "cargo fetch",
            "go get example.com/pkg",
            "go install example.com/cmd@latest",
            "gem install bundler",
            "brew install jq",
            "yarn",
            "yarn --frozen-lockfile",
            "yarn --cwd app",
            "yarn up react",
            "yarn upgrade",
            "yarn create vite",
            "npm update",
            "npm up lodash",
            "npm upgrade",
            "npm install-test",
            "npm exec cowsay hi",
            "npm x cowsay hi",
            "npm create vite@latest app",
            "npm init vite@latest app",
            "pnpm update",
            "pnpm up",
            "pnpm create vite",
            "bun update",
            "bun x cowsay hi",
            "bun create vite app",
            "uv sync",
            "uv lock",
            "uv tool install ruff",
            "uv tool run ruff check",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.internet, "expected internet=true for {line:?}");
        }
        // Local commands and opaque shell lines do NOT set internet (narrower than network).
        for line in [
            "ls -la",
            "cargo test",
            "npm test",
            "git status",
            "git commit -m hi",
            "python3 script.py",
            "echo $(uname)",
            "npm -w pkg test",
            "cargo +nightly test",
            "npm run install",
            "npm run update",
            "npm init -y",
            "yarn --version",
            "yarn -v",
            "yarn --help",
            "yarn test",
            "yarn run upgrade",
            "pnpm exec vitest",
            "bun run update",
            "uv run pytest",
            "uv tool list",
            "uv pip list",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(!v.internet, "expected internet=false for {line:?}");
        }
        // LOW-18: leading value flags and cargo +toolchain.
        for line in [
            "npm -w pkg install",
            "npm --prefix apps/web ci",
            "pnpm -F web add react",
            "yarn --cwd app add lodash",
            "bun --cwd app install",
            "cargo +nightly install ripgrep",
            "cargo +1.80.0 fetch",
            "uv --directory sub pip install ruff",
            "pip --index-url https://example.com install requests",
            "go -C sub get example.com/pkg",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.internet, "expected internet=true for {line:?}");
        }
        // SEC-01 in Allow-all: opaque + scanned even with trailing positional args.
        let v = classify(Shell::Posix, "node --eval='rm -rf /' dummy");
        assert!(v.keep_asking.is_some());
        assert!(v.network);
        // SEC-09: attached git flags and bisect run after flags.
        for line in [
            "git rebase -xid main",
            "git clone -ccore.sshCommand=id https://example.com/r.git",
            "git clone -u/tmp/evil https://example.com/r.git",
            "git bisect --no-checkout run ./check.sh",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.network, "expected network=true (opaque) for {line:?}");
        }
        // SEC-11: execution-hijacking POSIX env prefixes set network=true.
        for line in [
            "LD_PRELOAD=/tmp/evil.so ls *.rs",
            "DYLD_INSERT_LIBRARIES=/tmp/evil.dylib cat a.txt",
            "NODE_OPTIONS=--require=/tmp/evil.js node app.js",
            "BASH_ENV=/tmp/evil.sh bash script.sh",
            "PYTHONSTARTUP=/tmp/evil.py python3 script.py",
            "GIT_SSH_COMMAND=/tmp/evil git status",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.network, "expected network=true for {line:?}");
        }
        assert!(!classify(Shell::Posix, "FOO=1 npm test").network);
    }
}

#[cfg(test)]
mod tests;
