//! What a read-only command reads: which of its words can name a file or a folder, and the
//! folder the words after a `cd` in the same line are relative to.
//!
//! Read-only programs are granted per program (`Scope::ReadOnlyProgram`) because the paths
//! they are given are held to the approved folders. So a word is left out here only when the
//! program cannot read it as a path (a search pattern, a delimiter, the text of an `echo`);
//! where that is not certain, such as next to an option this file does not know, it is kept.

use std::path::{Component, Path, PathBuf};

use policy::command::{SimpleCommand, program_name};

/// Folders one line can be in that are followed at most.
const MAX_FOLDERS: usize = 32;

/// Options whose `--name=value` is text in every read-only program that has them.
const TEXT_OPTIONS: &[&str] = &[
    "after",
    "author",
    "before",
    "committer",
    "date",
    "delimiter",
    "dst-prefix",
    "exclude",
    "exclude-dir",
    "field-separator",
    "format",
    "glob",
    "grep",
    "iglob",
    "include",
    "label",
    "line-prefix",
    "output-delimiter",
    "pretty",
    "printf",
    "regexp",
    "replace",
    "since",
    "src-prefix",
    "until",
    "word-diff-regex",
];

/// The options of a program, to tell its words apart. An option that is not listed makes
/// every word count as a path.
struct Options {
    /// Short options without a value; the long ones are listed with spaces between them.
    flags: &'static str,
    /// Short options whose value is text, and those whose value is a file.
    text: &'static str,
    file: &'static str,
    long_flags: &'static str,
    long_text: &'static str,
    long_file: &'static str,
    /// The first operand is a pattern, unless an option gives one: `-e`, `-f`, `--regexp`,
    /// `--file`.
    pattern: bool,
}

const GREP: Options = Options {
    flags: "0123456789EFGHILPRTUVZabchilnoqrsuvwxyz",
    text: "ABCDdem",
    file: "f",
    long_flags: "basic-regexp binary byte-offset color colour count dereference-recursive \
        extended-regexp files-with-matches files-without-match fixed-strings \
        ignore-case initial-tab invert-match line-buffered line-number line-regexp \
        no-filename no-ignore-case no-messages null null-data only-matching perl-regexp \
        quiet recursive silent text with-filename word-regexp",
    // (`--context` is left out: only BSD grep takes it without a value.)
    long_text: "after-context before-context binary-files devices directories exclude \
        exclude-dir include label max-count regexp",
    long_file: "exclude-from file",
    pattern: true,
};

const RG: Options = Options {
    flags: "0FHILNPSUVabchilnopqsuvwxz.",
    text: "ABCEMTdegjmrt",
    file: "f",
    // (`--files` and `--type-list` are left out: with them there is no pattern.)
    long_flags: "byte-offset case-sensitive column count count-matches crlf files-with-matches \
        files-without-match fixed-strings follow heading hidden ignore-case \
        invert-match json line-number line-regexp multiline multiline-dotall no-config \
        no-filename no-heading no-ignore no-ignore-vcs no-line-number no-messages null \
        one-file-system only-matching passthru pcre2 pretty quiet smart-case stats text \
        trim unrestricted vimgrep with-filename word-regexp",
    long_text: "after-context before-context color colors context context-separator encoding \
        engine glob iglob max-columns max-count max-depth max-filesize regexp replace \
        sort sortr threads type type-add type-not",
    long_file: "file ignore-file",
    pattern: true,
};

const CUT: Options = Options {
    flags: "nswz",
    text: "bcdf",
    file: "",
    long_flags: "complement only-delimited zero-terminated",
    long_text: "bytes characters delimiter fields output-delimiter",
    long_file: "",
    pattern: false,
};

const SORT: Options = Options {
    flags: "CMRVbcdfghimnrsuz",
    text: "Skt",
    file: "T",
    long_flags: "check dictionary-order general-numeric-sort human-numeric-sort ignore-case \
        ignore-leading-blanks ignore-nonprinting merge month-sort numeric-sort \
        random-sort reverse stable unique version-sort zero-terminated",
    long_text: "batch-size buffer-size field-separator key parallel",
    long_file: "files0-from random-source temporary-directory",
    pattern: false,
};

impl Options {
    /// The words that name files, or `None` when an option is not known.
    fn files<'a>(&self, args: &[&'a str]) -> Option<Vec<&'a str>> {
        let mut files = Vec::new();
        let mut operands = Vec::new();
        let mut pattern_given = false;
        let mut words = args.iter().copied();
        while let Some(word) = words.next() {
            if word == "--" {
                operands.extend(words.by_ref());
            } else if let Some(long) = word.strip_prefix("--") {
                let (name, value) = match long.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (long, None),
                };
                pattern_given |= matches!(name, "regexp" | "file");
                if listed(self.long_flags, name) {
                    continue;
                }
                let file = listed(self.long_file, name);
                if !file && !listed(self.long_text, name) {
                    return None;
                }
                let value = value.or_else(|| words.next());
                if file {
                    files.extend(value);
                }
            } else if word.len() > 1 && word.starts_with('-') {
                for (i, c) in word.char_indices().skip(1) {
                    if self.flags.contains(c) {
                        continue;
                    }
                    let file = self.file.contains(c);
                    if !file && !self.text.contains(c) {
                        return None;
                    }
                    pattern_given |= matches!(c, 'e' | 'f');
                    let rest = &word[i + c.len_utf8()..];
                    let value = if rest.is_empty() {
                        words.next()
                    } else {
                        Some(rest)
                    };
                    if file {
                        files.extend(value);
                    }
                    break;
                }
            } else {
                operands.push(word);
            }
        }
        let skip = usize::from(self.pattern && !pattern_given);
        files.extend(operands.into_iter().skip(skip));
        Some(files)
    }
}

fn listed(names: &str, name: &str) -> bool {
    names.split(' ').any(|n| n == name)
}

/// The words of a read-only command that it can read as a path, as far as [`looks_like_path`]
/// or a file of that name confirms it. `line` is the whole command line, `windows` the
/// system's path rules.
pub(super) fn path_words<'a>(
    cmd: &'a SimpleCommand,
    line: &str,
    powershell: bool,
    windows: bool,
) -> Vec<&'a str> {
    let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
    let known = match program_name(&cmd.program).as_str() {
        "echo" | "printf" | "tr" | "basename" | "dirname" | "get-date" => Some(Vec::new()),
        "which" if !powershell => Some(Vec::new()),
        "grep" | "egrep" | "fgrep" => GREP.files(&args),
        "rg" => RG.files(&args),
        "cut" => CUT.files(&args),
        // (In PowerShell `sort` is Sort-Object.)
        "sort" if !powershell => SORT.files(&args),
        "select-string" | "sls" if !quotes_a_dash(line) => select_string(&args),
        "find" if !powershell => Some(find(&args)),
        "git" => Some(git(&args, windows)),
        _ => None,
    };
    known.unwrap_or_else(|| any_program(&args))
}

/// Every operand, and what is attached to an option.
fn any_program<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut options = true;
    for &word in args {
        if options && word == "--" {
            options = false;
        } else if options && word.starts_with('-') {
            out.extend(attached(word));
        } else {
            out.push(word);
        }
    }
    out
}

/// The path attached to an option: `--git-dir=/x`, `-f/x`, `-nf/x`, `-Path:C:\x`.
fn attached(option: &str) -> Option<&str> {
    if let Some(long) = option.strip_prefix("--") {
        let (name, value) = long.split_once('=')?;
        return (!TEXT_OPTIONS.contains(&name)).then_some(value);
    }
    if let Some((name, value)) = option[1..].split_once(':')
        && name.len() > 1
        && name.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return Some(value);
    }
    option.find(['/', '\\', '~']).map(|i| &option[i..])
}

/// `find`: the value of a test on names is a pattern.
fn find<'a>(args: &[&'a str]) -> Vec<&'a str> {
    const TEXT: &[&str] = &[
        "-name",
        "-iname",
        "-path",
        "-ipath",
        "-wholename",
        "-iwholename",
        "-regex",
        "-iregex",
        "-lname",
        "-ilname",
        "-printf",
    ];
    let mut out = Vec::new();
    let mut words = args.iter().copied();
    while let Some(word) = words.next() {
        if TEXT.contains(&word) {
            words.next();
        } else if word.starts_with('-') {
            out.extend(attached(word));
        } else {
            out.push(word);
        }
    }
    out
}

/// `git`: what it searches for is text, and on Windows `HEAD:src/a.ts` is a file in the
/// repository, not a path.
fn git<'a>(args: &[&'a str], windows: bool) -> Vec<&'a str> {
    // The subcommand comes after `-C <dir>` and the like (as in `policy::command`).
    let mut at = 0;
    while args.get(at).is_some_and(|a| a.starts_with('-')) {
        at += match args[at] {
            "-C" | "--git-dir" | "--work-tree" | "--namespace" => 2,
            _ => 1,
        };
    }
    let sub = args.get(at).copied().unwrap_or("");
    // These read files only through the repository, so a wrong guess about which option a
    // word belongs to reaches nothing.
    let history = matches!(sub, "log" | "show" | "shortlog");
    let in_repository = |word: &str| {
        windows
            && word.split_once(':').is_some_and(|(revision, path)| {
                revision.len() != 1
                    && !revision.contains('\\')
                    && !revision.starts_with(['.', '/', '~'])
                    && !path.contains("..")
            })
    };
    let mut out = Vec::new();
    let mut options = true;
    let mut words = args.iter().copied().enumerate();
    while let Some((i, word)) = words.next() {
        let own = options && i > at;
        if options && word == "--" {
            options = false;
        } else if own
            && history
            && matches!(
                word,
                "-S" | "-G" | "-L" | "--grep" | "--author" | "--committer"
            )
        {
            words.next();
        } else if own
            && (word.starts_with("-G")
                || word.starts_with("-L")
                || (word.starts_with("-S") && sub != "blame"))
        {
            // `-S/api/users`; for `git blame`, `-S` names a file.
        } else if options && word.starts_with('-') {
            out.extend(attached(word));
        } else if i != at && !in_repository(word) {
            out.push(word);
        }
    }
    out
}

/// Whether a quoted word of a PowerShell line starts with a dash: such a word is text where
/// the same word without quotes is a parameter, and the parsed command no longer tells.
fn quotes_a_dash(line: &str) -> bool {
    let mut quote = false;
    line.chars().any(|c| {
        let found = quote && matches!(c, '-' | '\u{2013}' | '\u{2014}' | '\u{2015}');
        quote = matches!(c, '\'' | '"' | '\u{2018}'..='\u{201e}');
        found
    })
}

/// `Select-String [-Pattern] <text> [[-Path] <files>]`, or `None` when a parameter is not
/// known (also when it is cut short).
fn select_string<'a>(args: &[&'a str]) -> Option<Vec<&'a str>> {
    let mut files = Vec::new();
    let mut operands = Vec::new();
    let mut pattern_given = false;
    let mut words = args.iter().copied();
    while let Some(word) = words.next() {
        let Some(name) = word.strip_prefix('-') else {
            operands.push(word);
            continue;
        };
        let name = name.to_ascii_lowercase();
        match name.trim_end_matches(':') {
            "pattern" => {
                pattern_given = true;
                words.next();
            }
            "include" | "exclude" | "encoding" | "context" | "culture" | "erroraction" | "ea" => {
                words.next();
            }
            "path" | "literalpath" | "pspath" => files.extend(words.next()),
            "allmatches" | "casesensitive" | "list" | "notmatch" | "quiet" | "simplematch"
            | "raw" | "noemphasis"
                if !name.ends_with(':') => {}
            _ => return None,
        }
    }
    files.extend(operands.into_iter().skip(usize::from(!pattern_given)));
    Some(files)
}

/// Whether a word is written as a path rather than as a plain name.
pub(super) fn looks_like_path(word: &str, windows: bool) -> bool {
    let bytes = word.as_bytes();
    word.contains(['/', '\\'])
        || word.starts_with(['.', '~'])
        // `D:secret.txt`, `D:`
        || (windows && bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
}

/// What stands between two commands of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joined {
    And,
    Or,
    /// `;` or a new line.
    Then,
    Pipe,
    Background,
}

/// The operators of a line of plain commands (`Parsed::Plain`: no escapes, no comments).
fn operators(line: &str) -> Vec<Joined> {
    let mut out = Vec::new();
    let mut quote = None;
    let mut seen_word = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        let op = match c {
            '\'' | '"' => {
                quote = Some(c);
                seen_word = true;
                continue;
            }
            // Two lines joined into one.
            '\\' if chars.peek() == Some(&'\n') => {
                chars.next();
                continue;
            }
            '&' if chars.next_if_eq(&'&').is_some() => Joined::And,
            '|' if chars.next_if_eq(&'|').is_some() => Joined::Or,
            '|' => {
                chars.next_if_eq(&'&');
                Joined::Pipe
            }
            '&' => Joined::Background,
            ';' | '\n' => Joined::Then,
            c => {
                seen_word |= !c.is_whitespace();
                continue;
            }
        };
        if seen_word {
            out.push(op);
            seen_word = false;
        }
    }
    if !seen_word {
        out.pop();
    }
    out
}

/// Where a `cd` leads.
#[derive(Debug, PartialEq, Eq)]
enum Change<'a> {
    To(&'a str),
    Home,
    /// A folder the line was in before (`cd -`, `popd`).
    Back,
    Unknown,
}

fn folder_change(cmd: &SimpleCommand, powershell: bool) -> Option<Change<'_>> {
    let name = program_name(&cmd.program);
    match name.as_str() {
        "popd" | "pop-location" => return Some(Change::Back),
        "cd" | "chdir" | "pushd" => {}
        "set-location" | "sl" | "push-location" if powershell => {}
        _ => return None,
    }
    let skipped = |a: &&String| {
        if powershell {
            ["-path", "-literalpath"].contains(&a.to_ascii_lowercase().trim_end_matches(':'))
        } else {
            ["--", "-P", "-L"].contains(&a.as_str())
        }
    };
    let rest: Vec<&str> = cmd
        .args
        .iter()
        .skip_while(skipped)
        .map(String::as_str)
        .collect();
    Some(match rest.as_slice() {
        [] if name == "pushd" => Change::Back,
        [] if powershell => Change::Unknown,
        [] => Change::Home,
        ["-"] => Change::Back,
        [one] if !one.starts_with(['-', '+']) => Change::To(one),
        _ => Change::Unknown,
    })
}

/// The folders the commands of a line can run in, followed through its `cd`s. Usually one;
/// more where a `cd` may not have run, may have failed, or ran in a shell of its own.
pub(super) struct Folders {
    operators: Option<Vec<Joined>>,
    powershell: bool,
    home: Option<PathBuf>,
    /// While every command since the last `;` or `||` succeeded, and otherwise.
    now: Vec<PathBuf>,
    otherwise: Vec<PathBuf>,
    seen: Vec<PathBuf>,
    /// The folder cannot be told: only full paths can be checked.
    lost: bool,
}

impl Folders {
    pub(super) fn new(
        line: &str,
        commands: usize,
        cwd: &str,
        powershell: bool,
        home: Option<PathBuf>,
    ) -> Self {
        let operators = operators(line);
        let start = vec![PathBuf::from(cwd)];
        Self {
            // A command in the background leaves the line's folder open.
            operators: (operators.len() + 1 == commands
                && !operators.contains(&Joined::Background))
            .then_some(operators),
            powershell,
            home,
            now: start.clone(),
            otherwise: start.clone(),
            seen: start,
            lost: false,
        }
    }

    /// The folders a relative path is resolved against; none when they are not known.
    pub(super) fn current(&self) -> &[PathBuf] {
        if self.lost { &[] } else { &self.now }
    }

    /// Goes on to command `i` of the line.
    pub(super) fn reach(&mut self, i: usize) {
        if self.before(i) == Some(Joined::Then) || self.before(i) == Some(Joined::Or) {
            self.now = self.otherwise.clone();
        }
    }

    /// Notes what command `i` does to the folder.
    pub(super) fn follow(&mut self, i: usize, cmd: &SimpleCommand) {
        let to = match folder_change(cmd, self.powershell) {
            None => return,
            Some(Change::To(to)) => to.to_string(),
            Some(Change::Home) => match &self.home {
                Some(home) => home.display().to_string(),
                None => return self.lost = true,
            },
            Some(Change::Back) => {
                self.now = self.seen.clone();
                self.otherwise = self.seen.clone();
                return;
            }
            Some(Change::Unknown) => return self.lost = true,
        };
        let to = match (to.strip_prefix('~'), &self.home) {
            (Some(rest), Some(home)) if self.powershell => format!("{}{rest}", home.display()),
            _ => to,
        };
        let mut exists = true;
        let mut reached = Vec::new();
        for from in &self.now {
            let folder = resolved(&from.join(&to));
            match dunce::canonicalize(&folder) {
                Ok(real) if real.is_dir() => add(&mut reached, [real]),
                _ => exists = false,
            }
            add(&mut reached, [folder]);
        }
        add(&mut self.seen, reached.iter().cloned());
        let own_shell = self.operators.is_none()
            || self.before(i) == Some(Joined::Pipe)
            || self.before(i + 1) == Some(Joined::Pipe);
        if own_shell {
            add(&mut self.now, reached.iter().cloned());
            add(&mut self.otherwise, reached);
        } else {
            let certain = exists && (i == 0 || self.before(i) == Some(Joined::Then));
            if certain {
                self.otherwise = reached.clone();
            } else {
                add(&mut self.otherwise, self.now.iter().cloned());
                add(&mut self.otherwise, reached.iter().cloned());
            }
            self.now = reached;
        }
        self.lost |= self.seen.len() > MAX_FOLDERS;
    }

    fn before(&self, i: usize) -> Option<Joined> {
        self.operators.as_ref()?.get(i.checked_sub(1)?).copied()
    }
}

fn add(to: &mut Vec<PathBuf>, new: impl IntoIterator<Item = PathBuf>) {
    for path in new {
        if !to.contains(&path) {
            to.push(path);
        }
    }
}

/// `.` and `..` taken away without following links, as a shell's `cd` reads them.
fn resolved(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of `line` checked as paths; the line is split at spaces, `'…'` is one word.
    fn words(line: &str, powershell: bool, windows: bool) -> Vec<String> {
        let mut all = Vec::new();
        let mut word = String::new();
        let mut quoted = false;
        for c in line.chars() {
            match c {
                '\'' => quoted = !quoted,
                ' ' if !quoted => all.push(std::mem::take(&mut word)),
                c => word.push(c),
            }
        }
        all.push(word);
        let cmd = SimpleCommand {
            program: all.remove(0),
            args: all,
        };
        path_words(&cmd, line, powershell, windows)
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn text_is_not_a_path_and_every_file_still_is() {
        for (line, expected) in [
            ("grep -rn /api/users src", vec!["src"]),
            ("grep -A 3 -B2 '/api' src /etc", vec!["src", "/etc"]),
            ("grep --include=/x -5 /api src", vec!["src"]),
            // The pattern is given by an option: every operand is a file.
            ("grep -e /api /etc/passwd", vec!["/etc/passwd"]),
            ("grep -ne/api /etc/passwd", vec!["/etc/passwd"]),
            ("grep /etc/passwd --regexp=root", vec!["/etc/passwd"]),
            ("grep --regexp root /etc/passwd", vec!["/etc/passwd"]),
            ("grep -f /etc/a /etc/b", vec!["/etc/a", "/etc/b"]),
            ("grep -nf/etc/a b", vec!["/etc/a", "b"]),
            ("grep --exclude-from /etc/a /api b", vec!["/etc/a", "b"]),
            ("grep -- -e /etc/passwd", vec!["/etc/passwd"]),
            // Options that are not known, cut short, or differ between systems.
            ("grep --reg=x /etc/passwd", vec!["x", "/etc/passwd"]),
            ("grep --context x /etc/passwd", vec!["x", "/etc/passwd"]),
            ("grep -S x /etc/passwd", vec!["x", "/etc/passwd"]),
            ("rg /v1/ src", vec!["src"]),
            ("rg -g '!/dist' -r /v2/ /v1/ src", vec!["src"]),
            ("rg --files /etc", vec!["/etc"]),
            ("rg --ignore-file /etc/a /v1/ src", vec!["/etc/a", "src"]),
            ("echo /tmp", vec![]),
            ("tr / -", vec![]),
            ("which /usr/bin/python3", vec![]),
            ("cut -d / -f 2 list.txt", vec!["list.txt"]),
            ("cut -d/ -f2 /etc/passwd", vec!["/etc/passwd"]),
            ("sort -t / -k 2 list.txt", vec!["list.txt"]),
            ("sort -T -t /etc/passwd", vec!["-t", "/etc/passwd"]),
            (
                "find /etc -path '*/node_modules/*' -newer /x",
                vec!["/etc", "/x"],
            ),
            ("git log --grep=/api -S /api -- src", vec!["src"]),
            ("git log --grep /api -G/x src/a", vec!["src/a"]),
            ("git blame -S/etc/x -L/fn/,+5 a.rs", vec!["/etc/x", "a.rs"]),
            (
                "git diff --no-index --src-prefix -S /etc/passwd x",
                vec!["/etc/passwd", "x"],
            ),
            (
                "git -C /other --git-dir=/x/.git show HEAD:a",
                vec!["/other", "/x/.git", "HEAD:a"],
            ),
            ("cat -n a.txt -- -x", vec!["a.txt", "-x"]),
            ("diff --from-file=/etc/x a.txt", vec!["/etc/x", "a.txt"]),
            ("file -f/etc/x", vec!["/etc/x"]),
            ("file -bf~/x", vec!["~/x"]),
            ("ls -la", vec![]),
        ] {
            assert_eq!(words(line, false, false), expected, "{line}");
        }
        for (line, expected) in [
            (
                "Select-String -Path src\\app.ts -Pattern '\\bfoo\\b'",
                vec!["src\\app.ts"],
            ),
            ("sls '\\.then\\(.*' src\\a.ts", vec!["src\\a.ts"]),
            ("Select-String -Pattern x -SimpleMatch C:\\a", vec!["C:\\a"]),
            // Here the quoted word is the pattern, so the next one is the file.
            ("sls '-Pattern' C:\\a", vec!["C:\\a"]),
            ("sls -Pat x C:\\a", vec!["x", "C:\\a"]),
            ("rg '\\d+' src", vec!["src"]),
            ("echo 'https://x'", vec![]),
            ("git show HEAD:src/a.ts C:\\a", vec!["C:\\a"]),
            ("git show main:..\\a", vec!["main:..\\a"]),
            ("Get-Content -Path:D:x.txt", vec!["D:x.txt"]),
        ] {
            assert_eq!(words(line, true, true), expected, "{line}");
        }
        assert!(looks_like_path("D:x.txt", true) && looks_like_path("D:", true));
        assert!(!looks_like_path("D:x.txt", false) && !looks_like_path("notes", true));
    }

    #[test]
    fn operators_are_read_outside_quotes() {
        use Joined::*;
        assert_eq!(
            operators("cd 'a;b' && x \"|\" | y || z; w\n\nv;\n"),
            [And, Pipe, Or, Then, Then]
        );
        assert_eq!(operators("a & b &"), [Background]);
        assert_eq!(operators("a && \\\n b"), [And]);
        assert!(operators("a").is_empty() && operators("").is_empty());
    }

    /// The folders of the last command of `line`, relative to the root.
    fn last(root: &Path, line: &str) -> Option<Vec<String>> {
        let policy::command::Parsed::Plain(cmds) =
            policy::command::parse(policy::command::Shell::Posix, line)
        else {
            panic!("{line}");
        };
        let mut folders = Folders::new(line, cmds.len(), &root.display().to_string(), false, None);
        for (i, cmd) in cmds.iter().enumerate() {
            folders.reach(i);
            if i + 1 < cmds.len() {
                folders.follow(i, cmd);
            }
        }
        let current = folders.current();
        (!current.is_empty()).then(|| {
            current
                .iter()
                .map(|p| {
                    p.strip_prefix(root)
                        .map_or("outside".into(), |p| p.display().to_string())
                })
                .collect()
        })
    }

    #[test]
    fn a_folder_change_holds_only_where_it_is_certain() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        for (line, expected) in [
            ("cat x", vec![""]),
            ("cd a && cat x", vec!["a"]),
            ("cd a; cat x", vec!["a"]),
            ("cd a/b && cd .. && cat x | head", vec!["a"]),
            ("cd a || exit; cat x", vec!["a"]),
            ("cd .. && cat x", vec!["outside"]),
            ("cd /usr && cat x", vec!["outside"]),
            // A folder that is not there: the change holds only while everything succeeds.
            ("mkdir n && cd n && cat x", vec!["n"]),
            ("cd n; cat x", vec!["", "n"]),
            // It may not have run, or ran in a shell of its own.
            ("test -d q && cd a; cat x", vec!["", "a"]),
            ("cd a | cat x", vec!["", "a"]),
            ("cd a && cd - && cat x", vec!["", "a"]),
        ] {
            assert_eq!(
                last(&root, line).unwrap_or_default(),
                expected,
                "{line}: {:?}",
                operators(line)
            );
        }
        assert_eq!(last(&root, "cd && cat x"), None);
        assert_eq!(last(&root, "cd a b && cat x"), None);
    }
}
