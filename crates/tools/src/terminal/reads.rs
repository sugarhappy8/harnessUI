//! What a read-only command reads: which of its words can name a file or a folder, and the
//! folder the words after a `cd` in the same line are relative to.
//!
//! Read-only programs are granted per program (`Scope::ReadOnlyProgram`) because the paths
//! they are given are held to the approved folders. So a word is left out here only when the
//! program cannot read it as a path (a search pattern, a delimiter, the text of an `echo`);
//! where that is not certain, such as next to an option this file does not know, it is kept.

use std::path::{Component, Path, PathBuf};

use policy::command::{SimpleCommand, is_read_only, program_name};

/// Folders one line can be in that are followed at most.
const MAX_FOLDERS: usize = 32;

/// Options whose `--name=value` is text in every read-only program that has them.
const TEXT_OPTIONS: &[&str] = &[
    "abbrev",
    "after",
    "author",
    "before",
    "block-size",
    "color",
    "committer",
    "date",
    "decorate",
    "delimiter",
    "diff-filter",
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
    "max-count",
    "max-depth",
    "output-delimiter",
    "pretty",
    "printf",
    "regexp",
    "replace",
    "since",
    "src-prefix",
    "stat",
    "unified",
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

const HEAD: Options = Options {
    flags: "0123456789qvz",
    text: "cn",
    file: "",
    long_flags: "quiet silent verbose zero-terminated",
    long_text: "bytes lines",
    long_file: "",
    pattern: false,
};

const TAIL: Options = Options {
    flags: "0123456789Ffqrvz",
    text: "bcn",
    ..HEAD
};

/// (`-I` is left out: what follows its letter is its value.)
const DATE: Options = Options {
    flags: "Rjnu",
    text: "dsv",
    file: "fr",
    long_flags: "rfc-email universal utc",
    long_text: "date set",
    long_file: "file reference",
    pattern: false,
};

impl Options {
    /// The words that name files, or `None` when an option is not known.
    fn files<'a>(&self, args: &[&'a str]) -> Option<Vec<&'a str>> {
        let (mut files, operands) = self.values_and_operands(args)?;
        files.extend(operands);
        Some(files)
    }

    /// The files that options name, and the operands without the pattern.
    fn values_and_operands<'a>(&self, args: &[&'a str]) -> Option<(Vec<&'a str>, Vec<&'a str>)> {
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
        Some((files, operands.split_off(skip.min(operands.len()))))
    }
}

fn listed(names: &str, name: &str) -> bool {
    names.split(' ').any(|n| n == name)
}

/// The words of a read-only command that it can read as a path, as far as [`looks_like_path`]
/// or a file of that name confirms it. `line` is the whole command line, `windows` the
/// system's path rules. `lost` says that the folder the command runs in is not known, so that
/// no file can confirm a name: the names git looks up only in its repository are then left out.
pub(super) fn path_words<'a>(
    cmd: &'a SimpleCommand,
    line: &str,
    powershell: bool,
    windows: bool,
    lost: bool,
) -> Vec<&'a str> {
    let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
    let known = match program_name(&cmd.program).as_str() {
        "head" => HEAD.files(&args),
        "tail" => TAIL.files(&args),
        "echo" | "printf" | "tr" | "basename" | "dirname" | "get-date" => Some(Vec::new()),
        "which" if !powershell => Some(Vec::new()),
        // The operand is a time, or `+` and how to print it.
        "date" if !powershell => DATE.values_and_operands(&args).map(|(files, _)| files),
        // They look a name up where programs are.
        "where" | "whereis" | "get-command" | "gcm" if args.iter().all(|a| is_plain_name(a)) => {
            Some(Vec::new())
        }
        "grep" | "egrep" | "fgrep" => GREP.files(&args),
        "rg" => RG.files(&args),
        "cut" => CUT.files(&args),
        // (In PowerShell `sort` is Sort-Object.)
        "sort" if !powershell => SORT.files(&args),
        "select-string" | "sls" if !quotes_a_dash(line) => select_string(&args),
        "find" if !powershell => Some(find(&args)),
        "git" => Some(git(&args, windows, lost)),
        _ => None,
    };
    known.unwrap_or_else(|| any_program(&args))
}

/// `python3`, `Get-Item`, `g++`; not an option, a pattern or a path.
fn is_plain_name(word: &str) -> bool {
    word.starts_with(|c: char| c.is_ascii_alphanumeric())
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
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

/// `find`: the value of a test on names is a pattern, and that of some others a number or a
/// letter.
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
        "-maxdepth",
        "-mindepth",
        "-mmin",
        "-mtime",
        "-size",
        "-type",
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
fn git<'a>(args: &[&'a str], windows: bool, lost: bool) -> Vec<&'a str> {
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
    let looked_up = |i: usize, word: &str| lost && looked_up_by_git(args, at, i, word, windows);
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
        } else if i != at && !in_repository(word) && !looked_up(i, word) {
            out.push(word);
        }
    }
    out
}

/// Whether git takes operand `i`, `word`, for a revision or a path in its repository, and
/// never opens a file of that name itself. The subcommand is at `at`.
fn looked_up_by_git(args: &[&str], at: usize, i: usize, word: &str, windows: bool) -> bool {
    // `main`, `HEAD~1`, `origin/main..HEAD`: not `/x`, `./x`, `~/x`, `a/../x` or `D:x`.
    let named = !word.starts_with('/')
        && !looks_like_path(&word.replace('/', ""), windows)
        && !word.split('/').any(|part| part == "..");
    if i <= at || !named {
        return false;
    }
    let rest = &args[at + 1..];
    match args[at] {
        "log" | "show" | "shortlog" | "describe" | "rev-parse" | "status" => true,
        // `--contents <file>`, `-S <file>`, `-X <file>`
        "blame" | "ls-files" => {
            let before = args[i - 1];
            !before.starts_with('-') || before == "--" || before.contains('=')
        }
        // Two files outside a repository are compared as they are.
        "diff" if rest.iter().any(|a| a.starts_with("--no-in")) => false,
        "diff" => {
            let options = rest.iter().position(|a| *a == "--").unwrap_or(rest.len());
            let operands = rest
                .iter()
                .enumerate()
                .filter(|(at, a)| *at > options || !a.starts_with('-') || **a == "-")
                .count();
            operands == 1 || matches!(word.split(['~', '^']).next(), Some("HEAD" | "@"))
        }
        _ => false,
    }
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

/// What a command does to the folder of the shell that runs it.
#[derive(Debug, PartialEq, Eq)]
enum Change<'a> {
    To(&'a str),
    Home,
    /// The folder before the last change: `cd -`.
    Previous,
    /// A folder the line put on the stack: `popd`.
    Back,
    /// It cannot be told: also for a command that can run a `cd` inside this shell, or set
    /// what a later `cd` goes by.
    Unknown,
}

fn folder_change(cmd: &SimpleCommand, powershell: bool) -> Option<Change<'_>> {
    if powershell {
        powershell_change(cmd)
    } else {
        posix_change(&cmd.program, &cmd.args)
    }
}

/// Programs are compared as written: `/usr/bin/cd` and `CD` are programs of their own, which
/// leave the shell where it is.
fn posix_change<'a>(program: &str, args: &'a [String]) -> Option<Change<'a>> {
    match program {
        "popd" => return Some(Change::Back),
        "cd" | "chdir" | "pushd" => {}
        "command" | "builtin" | "noglob" | "nocorrect" | "time" | "-" => {
            let at = args.iter().position(|a| !a.starts_with('-'))?;
            // `command -v name` only says what the name is.
            let asks = program == "command" && args[..at].iter().any(|a| a.contains(['v', 'V']));
            return (!asks)
                .then(|| posix_change(&args[at], &args[at + 1..]))
                .flatten();
        }
        "." | "source" | "eval" | "trap" | "alias" | "read" | "mapfile" | "readarray"
        | "getopts" | "let" | "vared" | "export" | "declare" | "typeset" | "local" | "readonly"
        | "shopt" | "setopt" | "unsetopt" | "emulate" | "enable" | "disable" | "autoload"
        | "functions" | "zmodload" | "zparseopts" | "fc" | "integer" | "float" | "getln"
        | "private" | "zformat" | "zstyle"
        // Loops of zsh with a command as their body: `repeat 2 cd ..`.
        | "repeat" | "foreach" => return Some(Change::Unknown),
        // `printf -v CDPATH /etc`
        "printf" | "print" if args.iter().any(|a| a.starts_with('-') && a.contains('v')) => {
            return Some(Change::Unknown);
        }
        "set" if !args.iter().all(|a| sets_no_folder(a)) => return Some(Change::Unknown),
        _ => return None,
    }
    let at = args
        .iter()
        .position(|a| !matches!(a.as_str(), "--" | "-P" | "-L"))
        .unwrap_or(args.len());
    Some(match &args[at..] {
        [] if program == "pushd" => Change::Back,
        [] => Change::Home,
        [one] => one_folder(one),
        _ => Change::Unknown,
    })
}

/// `set -euo pipefail`: options that only say when the shell stops and what it prints.
fn sets_no_folder(arg: &str) -> bool {
    arg == "pipefail"
        || arg.strip_prefix(['-', '+']).is_some_and(|flags| {
            !flags.is_empty() && flags.chars().all(|c| matches!(c, 'e' | 'u' | 'x' | 'o'))
        })
}

fn powershell_change(cmd: &SimpleCommand) -> Option<Change<'_>> {
    const TO: &[&str] = &[
        "cd",
        "chdir",
        "sl",
        "set-location",
        "pushd",
        "push-location",
    ];
    const BACK: &[&str] = &["popd", "pop-location"];
    const UNKNOWN: &[&str] = &[
        ".",
        "cd\\",
        "cd~",
        "iex",
        "invoke-expression",
        "icm",
        "invoke-command",
        "ipmo",
        "import-module",
        "ipal",
        "import-alias",
        "sal",
        "set-alias",
        "nal",
        "new-alias",
        "ndr",
        "new-psdrive",
    ];
    let name = cmd.program.to_ascii_lowercase();
    let name = name.as_str();
    if name == "cd.." {
        return Some(Change::To(".."));
    }
    if BACK.contains(&name) {
        return Some(Change::Back);
    }
    if !TO.contains(&name) {
        // A script runs in the shell itself, `D:` goes to that drive, and the name of a
        // command can come after its module's.
        let base = program_name(name);
        let base = base.as_str();
        let unknown = UNKNOWN.contains(&name)
            || name.ends_with(".ps1")
            || name.ends_with(':')
            || TO.contains(&base)
            || BACK.contains(&base)
            || UNKNOWN.contains(&base)
            // `New-Item Alias:x`, `Set-Item Function:x`
            || cmd.args.iter().any(|a| {
                let a = a.to_ascii_lowercase();
                a.contains("alias:") || a.contains("function:")
            });
        return unknown.then_some(Change::Unknown);
    }
    let named = |a: &&String| {
        ["-path", "-literalpath"].contains(&a.to_ascii_lowercase().trim_end_matches(':'))
    };
    let rest: Vec<&str> = cmd
        .args
        .iter()
        .skip_while(named)
        .map(String::as_str)
        .collect();
    Some(match rest.as_slice() {
        [] if name.starts_with("push") => Change::Back,
        [one] => {
            // A pattern goes to the folder it matches; `D:` and `Env:` are not folders here.
            let tail = match one.as_bytes() {
                [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic() => &one[2..],
                _ => one,
            };
            if tail.contains([':', '*', '?', '[', '`']) {
                Change::Unknown
            } else {
                one_folder(one)
            }
        }
        _ => Change::Unknown,
    })
}

fn one_folder(word: &str) -> Change<'_> {
    match word {
        "-" => Change::Previous,
        _ if word.starts_with(['-', '+']) => Change::Unknown,
        _ => Change::To(word),
    }
}

/// `exit`, `exit 1`: nothing after it runs. (With other words some shells go on.)
fn exits(cmd: &SimpleCommand) -> bool {
    cmd.program == "exit"
        && match cmd.args.as_slice() {
            [] => true,
            [code] => !code.is_empty() && code.bytes().all(|b| b.is_ascii_digit()),
            _ => false,
        }
}

/// Whether a command surely leaves the folders that are on the disk where they are.
fn changes_no_folder(cmd: &SimpleCommand) -> bool {
    !cmd.program.contains(['/', '\\'])
        && (is_read_only(cmd)
            || matches!(
                cmd.program.as_str(),
                "true"
                    | "false"
                    | ":"
                    | "test"
                    | "["
                    | "exit"
                    | "set"
                    | "mkdir"
                    | "touch"
                    | "sleep"
            ))
}

/// A folder the shell can be in.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    folder: PathBuf,
    /// Whether the line changed the folder on the way here. Before that `cd -` goes to
    /// wherever the shell that started the app was before.
    moved: bool,
}

/// The folders the commands of a line can run in, followed through its `cd`s: never fewer
/// than the shell can really be in. Usually one; more where a `cd` may not have run, may
/// have failed, or ran in a shell of its own.
///
/// The shell runs `a && b || c` from left to right: `&&` goes on only after success, `||`
/// only after failure, and what is skipped leaves both the folder and the outcome as they
/// were. So the folders after a success and those after a failure are kept apart.
pub(super) struct Folders {
    operators: Option<Vec<Joined>>,
    powershell: bool,
    home: Option<PathBuf>,
    /// Folders a `cd` to a plain name looks in as well.
    cdpath: Vec<PathBuf>,
    /// Where the command (or pipeline) reached last can run.
    at: Vec<Place>,
    current: Vec<PathBuf>,
    /// It is reached only when a `cd` fails that cannot: nothing is known to come after it.
    dead: bool,
    /// Where the shell can be after it is skipped: with success, and with failure.
    skipped_ok: Vec<Place>,
    skipped_failed: Vec<Place>,
    /// Where the shell can be after the last command, by its outcome.
    ok: Vec<Place>,
    failed: Vec<Place>,
    seen: Vec<PathBuf>,
    /// An earlier command may have moved or deleted a folder.
    touched: bool,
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
        let start = vec![Place {
            folder: PathBuf::from(cwd),
            moved: false,
        }];
        // PowerShell takes these for quotes as well, `operators` does not.
        let other_quotes = powershell && line.contains(|c| ('\u{2018}'..='\u{201e}').contains(&c));
        let cdpath = match std::env::var_os("CDPATH") {
            Some(folders) if !powershell => std::env::split_paths(&folders).collect(),
            _ => Vec::new(),
        };
        Self {
            // A command in the background leaves the line's folder open.
            operators: (operators.len() + 1 == commands
                && !other_quotes
                && !operators.contains(&Joined::Background))
            .then_some(operators),
            powershell,
            home,
            cdpath,
            current: vec![PathBuf::from(cwd)],
            dead: false,
            skipped_ok: Vec::new(),
            skipped_failed: Vec::new(),
            ok: start.clone(),
            failed: start.clone(),
            at: start,
            seen: vec![PathBuf::from(cwd)],
            touched: false,
            lost: false,
        }
    }

    /// The folders a relative path is resolved against; none when they are not known.
    pub(super) fn current(&self) -> &[PathBuf] {
        if self.lost { &[] } else { &self.current }
    }

    /// Goes on to command `i` of the line.
    pub(super) fn reach(&mut self, i: usize) {
        let (ok, failed) = (self.ok.clone(), self.failed.clone());
        let next = match self.before(i) {
            Some(Joined::And) => {
                self.skipped_ok = Vec::new();
                self.skipped_failed = failed;
                Some(ok)
            }
            Some(Joined::Or) => {
                self.skipped_ok = ok;
                self.skipped_failed = Vec::new();
                Some(failed)
            }
            Some(Joined::Then) => {
                self.skipped_ok = Vec::new();
                self.skipped_failed = Vec::new();
                let mut either = failed;
                add(&mut either, ok);
                Some(either)
            }
            // The next part of the same pipeline.
            Some(Joined::Pipe | Joined::Background) | None => None,
        };
        if let Some(next) = next {
            self.dead = next.is_empty();
            // Even then its paths are checked, from where the failed `cd` leaves the shell.
            if !self.dead {
                self.at = next;
            }
        }
        self.current.clear();
        add(&mut self.current, self.at.iter().map(|p| p.folder.clone()));
    }

    /// Notes what command `i` does to the folder.
    pub(super) fn follow(&mut self, i: usize, cmd: &SimpleCommand) {
        let change = folder_change(cmd, self.powershell);
        if self.powershell {
            // `echo .. | Push-Location` goes to the folder it is piped.
            let piped = i > 0 && matches!(self.before(i), None | Some(Joined::Pipe));
            self.lost |= piped && change.is_some();
        }
        let harmless = change.is_some() || changes_no_folder(cmd);
        // Each part of a pipeline can have a shell of its own, or be this one.
        let own_shell = self.operators.is_none()
            || self.before(i) == Some(Joined::Pipe)
            || self.before(i + 1) == Some(Joined::Pipe);
        let (mut ok, mut failed) = match change {
            _ if exits(cmd) && !own_shell => (Vec::new(), Vec::new()),
            Some(change) => self.changed(cmd, change),
            None => (self.at.clone(), self.at.clone()),
        };
        self.touched |= !harmless;
        if own_shell {
            add(&mut self.at, ok);
            add(&mut self.at, failed);
            (ok, failed) = (self.at.clone(), self.at.clone());
        }
        if self.dead {
            (ok, failed) = (Vec::new(), Vec::new());
        }
        self.ok = self.skipped_ok.clone();
        add(&mut self.ok, ok);
        self.failed = self.skipped_failed.clone();
        add(&mut self.failed, failed);
        self.lost |= self.seen.len() > MAX_FOLDERS;
    }

    /// Where a command that changes the folder leaves the shell when it succeeds and when it
    /// fails.
    fn changed(&mut self, cmd: &SimpleCommand, change: Change<'_>) -> (Vec<Place>, Vec<Place>) {
        let stays = self.at.clone();
        let to = match change {
            Change::To(to) => to.to_string(),
            Change::Home => match &self.home {
                Some(home) => home.display().to_string(),
                None => {
                    self.lost = true;
                    return (stays.clone(), stays);
                }
            },
            Change::Back | Change::Previous => {
                self.lost |= change == Change::Previous && stays.iter().any(|p| !p.moved);
                let back = self.seen.iter().map(|folder| Place {
                    folder: folder.clone(),
                    moved: true,
                });
                return (back.collect(), stays);
            }
            Change::Unknown => {
                self.lost = true;
                return (stays.clone(), stays);
            }
        };
        let to = match (to.strip_prefix('~'), &self.home) {
            (Some(rest), Some(home))
                if self.powershell && (rest.is_empty() || rest.starts_with(['/', '\\'])) =>
            {
                format!("{}{rest}", home.display())
            }
            _ => to,
        };
        let mut exists = true;
        let mut reached: Vec<PathBuf> = Vec::new();
        for Place { folder: from, .. } in &stays {
            let written = from.join(&to);
            let folder = resolved(&written);
            // A shell takes `..` away before it follows links, or (`cd -P`) after.
            for way in [&folder, &written] {
                match enterable(way) {
                    Some(real) => add(&mut reached, [real]),
                    None => exists = false,
                }
            }
            add(&mut reached, [folder]);
            // `./a` and `../a` are not looked for there; `.a` is.
            if !matches!(to.split('/').next(), Some("" | "." | "..")) {
                let others = self.cdpath.iter().map(|dir| from.join(dir).join(&to));
                add(&mut reached, others.filter_map(|dir| enterable(&dir)));
            }
        }
        add(&mut self.seen, reached.iter().cloned());
        let mut ok: Vec<Place> = Vec::new();
        // Behind `time` or `command` it may be another program with that name.
        let prefixed = !self.powershell && !matches!(&*cmd.program, "cd" | "chdir" | "pushd");
        if prefixed {
            add(&mut ok, stays.iter().cloned());
        }
        add(
            &mut ok,
            reached.into_iter().map(|folder| Place {
                folder,
                moved: true,
            }),
        );
        // `pushd` and `chdir` are not in every POSIX shell.
        let certain = exists && !self.touched && (self.powershell || cmd.program == "cd");
        (ok, if certain { Vec::new() } else { stays })
    }

    fn before(&self, i: usize) -> Option<Joined> {
        self.operators.as_ref()?.get(i.checked_sub(1)?).copied()
    }
}

/// The real path of a folder a shell can go to now.
fn enterable(folder: &Path) -> Option<PathBuf> {
    // Looking up `.` in it takes the same permission as going there.
    let there = std::fs::metadata(folder.join(".")).is_ok_and(|m| m.is_dir());
    there.then(|| dunce::canonicalize(folder).ok()).flatten()
}

fn add<T: PartialEq>(to: &mut Vec<T>, new: impl IntoIterator<Item = T>) {
    for item in new {
        if !to.contains(&item) {
            to.push(item);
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
        words_in(line, powershell, windows, false)
    }

    fn words_in(line: &str, powershell: bool, windows: bool, lost: bool) -> Vec<String> {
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
        path_words(&cmd, line, powershell, windows, lost)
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
            ("tail -n 20", vec![]),
            ("head -5 -c 3 /etc/a", vec!["/etc/a"]),
            ("tail --pid 3 /etc/a", vec!["3", "/etc/a"]),
            ("diff --from-file=/etc/x a.txt", vec!["/etc/x", "a.txt"]),
            ("file -f/etc/x", vec!["/etc/x"]),
            ("file -bf~/x", vec!["~/x"]),
            ("ls -la", vec![]),
            ("ls --color=never", vec![]),
            ("find /etc -maxdepth 2 -type f", vec!["/etc"]),
            ("date +%F", vec![]),
            ("date -u -d yesterday +%F/%T", vec![]),
            ("date -uf /etc/x +%F", vec!["/etc/x"]),
            ("date --reference /etc/x", vec!["/etc/x"]),
            ("date -Ins -f /etc/x", vec!["/etc/x"]),
            ("whereis python3 g++", vec![]),
            ("whereis -B sub -f x", vec!["sub", "x"]),
            ("where sub:x", vec!["sub:x"]),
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
    fn a_revision_needs_no_folder() {
        for (line, expected) in [
            ("git diff HEAD~1", vec![]),
            ("git diff --stat origin/main..HEAD", vec![]),
            ("git diff HEAD~2 HEAD", vec![]),
            ("git log --oneline -n 5 main", vec![]),
            ("git show --stat abc123 -- src/a.ts", vec![]),
            ("git rev-parse --short HEAD", vec![]),
            ("git describe --tags v1.0", vec![]),
            ("git blame HEAD~1 -- a.rs", vec![]),
            // Files, or what can be one.
            ("git diff a.txt b.txt", vec!["a.txt", "b.txt"]),
            ("git diff a.txt -- b.txt", vec!["a.txt", "b.txt"]),
            ("git diff a.txt -", vec!["a.txt"]),
            ("git diff HEAD~1 a.txt", vec!["a.txt"]),
            ("git diff --no-index HEAD a.txt", vec!["HEAD", "a.txt"]),
            ("git diff ../a.txt", vec!["../a.txt"]),
            ("git log -- a/../../b", vec!["a/../../b"]),
            ("git show /etc/x ./a ~/b", vec!["/etc/x", "./a", "~/b"]),
            ("git blame --contents a.txt b.rs", vec!["a.txt"]),
            ("git blame -S a.txt b.rs", vec!["a.txt"]),
            ("git blame --contents=a.txt b.rs", vec!["a.txt"]),
            ("git ls-files -X a.txt", vec!["a.txt"]),
            ("git -C sub --git-dir x log main", vec!["sub", "x"]),
            ("cat HEAD", vec!["HEAD"]),
        ] {
            assert_eq!(words_in(line, false, false, true), expected, "{line}");
            assert_eq!(words_in(line, true, true, true), expected, "{line}");
        }
        assert_eq!(words_in("git log D:x", true, true, true), ["D:x"]);
        // Where the folder is known, a file of that name is looked for.
        assert_eq!(words("git diff HEAD~1", false, false), ["HEAD~1"]);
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
        followed(root, root, line)
    }

    fn followed(root: &Path, cwd: &Path, line: &str) -> Option<Vec<String>> {
        let policy::command::Parsed::Plain(cmds) =
            policy::command::parse(policy::command::Shell::Posix, line)
        else {
            panic!("{line}");
        };
        let folders = Folders::new(line, cmds.len(), &cwd.display().to_string(), false, None);
        last_of(root, &cmds, folders)
    }

    fn last_of(root: &Path, cmds: &[SimpleCommand], mut folders: Folders) -> Option<Vec<String>> {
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
                        // (Written with `/` on every system.)
                        .map_or("outside".into(), |p| {
                            p.display().to_string().replace('\\', "/")
                        })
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
            // `(a || b) && c`: what `||` skips leaves the folder as it was.
            ("ls || cd a && cat x", vec!["", "a"]),
            ("cd a || cd b && cat x", vec!["a"]),
            ("cd n || cd a && cat x", vec!["n", "a"]),
            ("mkdir n && cd n || cd a && cat x", vec!["n", "a"]),
            ("ls || cd a | ls && cat x", vec!["", "a"]),
            ("cd a && cd n || cat x", vec!["a"]),
            // After it a folder may be gone, and the `cd` fail.
            ("mv a z; cd a; cat x", vec!["", "a"]),
            ("npm run build\ncd a\ncat x", vec!["", "a"]),
            ("npm run build && cd a && cat x", vec!["a"]),
            ("mkdir -p a; cd a; cat x", vec!["a"]),
            // Other programs that have such a name.
            ("/usr/bin/cd a; cat x", vec![""]),
            ("command cd a; cat x", vec!["", "a"]),
            ("chdir a; cat x", vec!["", "a"]),
        ] {
            assert_eq!(
                last(&root, line).unwrap_or_default(),
                expected,
                "{line}: {:?}",
                operators(line)
            );
        }
        assert_eq!(last(&root, "cd && cat x"), None);
        for line in [
            "cd a b && cat x",
            // To wherever the shell was before this line.
            "cd - && cat x",
            "cd a | ls; cd - && cat x",
            // What runs a `cd` in this shell, or changes how one works.
            "source x; cat x",
            "eval 'cd ..'; cat x",
            "repeat 2 cd ..; cat x",
            "enable -n cd; cd a; cat x",
            "set -P; cd a; cat x",
            "read CDPATH; cd a; cat x",
            "printf -v CDPATH /; cd a; cat x",
        ] {
            assert_eq!(last(&root, line), None, "{line}");
        }
        assert!(last(&root, "set -euo pipefail; cd a; cat x").is_some());
    }

    #[test]
    fn a_folder_found_through_cdpath_counts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        for folder in ["w/a", "other/a", "other/.b"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for (line, expected) in [
            ("cd a && cat x", vec!["w/a", "other/a"]),
            ("cd .b && cat x", vec!["w/.b", "other/.b"]),
            ("cd ./a && cat x", vec!["w/a"]),
        ] {
            let policy::command::Parsed::Plain(cmds) =
                policy::command::parse(policy::command::Shell::Posix, line)
            else {
                panic!("{line}");
            };
            let cwd = root.join("w").display().to_string();
            let mut folders = Folders::new(line, cmds.len(), &cwd, false, None);
            folders.cdpath = vec![root.join("other")];
            assert_eq!(last_of(&root, &cmds, folders).unwrap(), expected, "{line}");
        }
    }

    #[test]
    fn a_powershell_line_is_followed_too() {
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("a")).unwrap();
        for (line, expected) in [
            ("cd a; cat x", Some(vec!["a"])),
            ("Set-Location a | ls; cat x", Some(vec!["", "a"])),
            ("Push-Location a; Pop-Location; cat x", Some(vec!["a", ""])),
            ("echo .. | Push-Location; cat x", None),
            ("Import-Alias x; cat x", None),
        ] {
            let policy::command::Parsed::Plain(cmds) =
                policy::command::parse(policy::command::Shell::PowerShell, line)
            else {
                panic!("{line}");
            };
            let cwd = root.display().to_string();
            let folders = Folders::new(line, cmds.len(), &cwd, true, None);
            let expected = expected.map(|e| e.into_iter().map(String::from).collect());
            assert_eq!(last_of(&root, &cmds, folders), expected, "{line}");
        }
    }

    /// Every short line of folder changes, run by the real shells: where one ends up is always
    /// among the folders the check goes by.
    #[cfg(unix)]
    #[allow(clippy::disallowed_methods)] // a test of the shell's own output
    #[test]
    fn a_real_shell_is_never_outside_the_followed_folders() {
        const OPERATORS: &[&str] = &[" && ", " || ", "; ", " | "];
        let dir = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("w/a/b")).unwrap();
        std::fs::create_dir_all(root.join("far/deep")).unwrap();
        std::os::unix::fs::symlink(root.join("far/deep"), root.join("w/link")).unwrap();
        let every = [
            "true", "false", "cd a", "cd b", "cd ..", "cd n", "cd link", "cd -P ..", "cd -",
            "popd", "pushd a", "exit 1",
        ];
        let few = ["false", "cd a", "cd ..", "cd n"];
        let mut lines = Vec::new();
        let mut longer = |words: &[&str], commands: usize| {
            let mut starts = vec![String::new()];
            for _ in 0..commands {
                starts = starts
                    .iter()
                    .flat_map(|start| words.iter().map(move |word| format!("{start}{word}")))
                    .flat_map(|line| OPERATORS.iter().map(move |op| format!("{line}{op}")))
                    .collect();
            }
            lines.extend(starts);
        };
        longer(&every, 2);
        longer(&few, 3);
        let cwd = root.join("w");
        let script: String = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                format!("echo '#{i}'; ( {line}echo \"@$PWD\" ) 2>/dev/null </dev/null\n")
            })
            .collect();
        let file = root.join("lines.sh");
        std::fs::write(&file, script).unwrap();
        for shell in ["/bin/bash", "/bin/zsh", "/bin/sh"] {
            if !Path::new(shell).exists() {
                continue;
            }
            let out = std::process::Command::new(shell) // spawn-ok: test
                .arg(&file)
                .current_dir(&cwd)
                .env_remove("CDPATH")
                .env_remove("PWD")
                .env("OLDPWD", root.join("far"))
                .output()
                .unwrap();
            let out = String::from_utf8(out.stdout).unwrap();
            let mut line = "";
            let mut ran = 0;
            for said in out.lines() {
                if let Some(i) = said.strip_prefix('#') {
                    line = &lines[i.parse::<usize>().unwrap()];
                    continue;
                }
                // (`cd -` and `popd` print folders of their own.)
                let Some(said) = said.strip_prefix('@') else {
                    continue;
                };
                ran += 1;
                let line = format!("{line}pwd");
                let Some(folders) = followed(&root, &cwd, &line) else {
                    continue;
                };
                let real = dunce::canonicalize(said).unwrap();
                let found = folders.iter().any(|f| match f.as_str() {
                    "outside" => !real.starts_with(&root),
                    f => dunce::canonicalize(root.join(f)).is_ok_and(|f| f == real),
                });
                assert!(found, "{shell}: {line}: {said} is not in {folders:?}");
            }
            assert!(ran > lines.len() / 3, "{shell}: {ran}");
        }
    }
}
