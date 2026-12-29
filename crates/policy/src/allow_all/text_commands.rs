//! Commands in a line that is read as text (rule 3). [`super::scan`] looks for words; what
//! some commands do depends on where a word stands: `git restore .` discards work and
//! `npm run restore` does not, `format D:` erases a disk and `npm run format` does not.
//! This splits the text into its commands and judges those by their words.
//!
//! The text is read without regard to quotes, so that a command inside them is found too
//! (`bash -c 'git restore .'`), and in one pass, whatever is nested in it.

use super::{Found, MORE_WRAPPERS, git};
use crate::command::{ELEVATION, Shell, SimpleCommand, WRAPPERS, program_name};
use crate::engine::KeepAsking;

/// PowerShell's short names for `Clear-Content` and `Clear-Item`. Only the bare word in a
/// program's place counts, and only in PowerShell: `cli` is also a common name for a
/// folder, a package and a program.
pub(super) const CLEAR_ALIASES: &[&str] = &["clc", "cli"];

/// Shells: they run a command they are handed on the line or on standard input.
const SHELLS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "ash",
    "csh",
    "tcsh",
    "cmd",
    "pwsh",
    "powershell",
];

/// Programs that run the command line they are given.
const RUN_TEXT: &[&str] = &[
    "iex",
    "invoke-expression",
    "eval",
    "start-process",
    "saps",
    "start",
    "invoke-command",
    "icm",
];

/// PowerShell commands that give a name to a program or a command line, to be run by that
/// name later (`sal wipe clc; wipe notes.txt`).
const NAMING: &[&str] = &[
    "set-alias",
    "new-alias",
    "sal",
    "nal",
    "set-variable",
    "new-variable",
    "sv",
    "nv",
    "set",
];

/// Notes what the commands in `text` delete or destroy.
pub(super) fn note(shell: Shell, text: &str, found: &mut Found) {
    let lower = text.to_lowercase();
    let powershell =
        shell == Shell::PowerShell || lower.contains("pwsh") || lower.contains("powershell");
    note_as_read(shell, text, &lower, powershell, found);
    if powershell && shell == Shell::Posix {
        // What PowerShell is handed follows its own rules (`pwsh -c '... | %{clc $_}'`).
        note_as_read(Shell::PowerShell, text, &lower, true, found);
    }
}

fn note_as_read(shell: Shell, text: &str, lower: &str, powershell: bool, found: &mut Found) {
    let cmd = names_cmd(lower);
    let commands: Vec<(Vec<String>, Vec<usize>, bool)> = commands(shell, text)
        .into_iter()
        .map(|words| {
            let (programs, wrapped) = programs(&words);
            (words, programs, wrapped)
        })
        .collect();
    // Something on the line runs a text that stands elsewhere on it: a shell that runs what
    // it reads (`echo git restore . | sh`), or a variable that is run (`iex $c`, `& $c`).
    // Any word may be a program then.
    let fed = (powershell && calls_a_value(lower))
        || commands.iter().any(|(words, programs, _)| {
            programs.iter().any(|&at| {
                let name = program_name(&words[at]);
                let shell = SHELLS.contains(&name.as_str());
                let runs_text = RUN_TEXT.contains(&name.as_str());
                match words[at + 1..].iter().find(|w| !is_option(w)) {
                    None => shell || matches!(name.as_str(), "iex" | "invoke-expression"),
                    Some(first) => (shell || runs_text) && is_variable(first),
                }
            })
        });
    for (words, programs, wrapped) in &commands {
        let names_a_program = powershell && names_a_program(words, programs);
        // `if exist x format %d`, `for %d in (...) do format %d`, `wmic process call create`:
        // the program stands behind a condition or a list.
        let any_place = names_a_program
            || (cmd && words.iter().any(|w| is_word(w, "if") || is_word(w, "for")))
            || words.iter().any(|w| program_name(w) == "wmic");
        if let Some(word) = formats_a_volume(words, cmd) {
            found.note(KeepAsking::Destroy, || {
                format!("the command contains \"{word}\" with a drive, which erases a disk")
            });
        }
        for (at, word) in words.iter().enumerate() {
            let own_place = programs.contains(&at);
            // What is glued to the word before it: `cmd /cformat D:`, `$c='format D:'`,
            // `--exec='git restore .'`.
            let handed = cmd
                .then(|| cmd_switch(word))
                .flatten()
                .filter(|rest| !rest.is_empty());
            let value = handed.or_else(|| word.rsplit_once(['=', '+']).map(|(_, value)| value));
            // An option's value is as often a name or a path (`--filter=cli`).
            let of_option = word.starts_with('-');
            // `.exe` names a program wherever it stands, also at the end of a quoted path
            // with a space in it.
            let lower = word.to_ascii_lowercase();
            let exe = lower.ends_with(".exe");
            if let Some(rest) = handed {
                super::scan_text(&rest.to_lowercase(), found);
            }
            let sure = fed || any_place || exe || lower.ends_with(".com");
            if (is_format(word, cmd) && (own_place || sure))
                || value.is_some_and(|v| {
                    is_format(v, cmd)
                        && !(of_option && v.contains('/'))
                        && (sure
                            || handed.is_some()
                            || !only_a_value(shell, text, words, programs, at))
                })
            {
                found.note(KeepAsking::Destroy, || {
                    format!("the command runs \"{word}\", which erases a disk")
                });
            }
            if powershell
                && ((is_clear(word) && (own_place || fed || names_a_program))
                    || (!of_option && value.is_some_and(is_clear)))
            {
                found.note(KeepAsking::Delete, || {
                    format!("the command runs \"{word}\", which deletes")
                });
            }
            // After a wrapper the place is less sure (`flock /tmp/lock git restore .`).
            let may_run = own_place || fed || *wrapped || any_place || value.is_some() || exe;
            if !may_run {
                continue;
            }
            let name = program_name(value.unwrap_or(word));
            if name == "git" {
                // Up to the next one, so that each word is read once.
                let rest = &words[at + 1..];
                let end = rest.iter().position(|w| program_name(w) == "git");
                note_git(word, &rest[..end.unwrap_or(rest.len())], found);
            } else if (name == "robocopy" || (cmd && lower.starts_with("robocopy/")))
                && words[at..].iter().any(|a| {
                    let a = a.to_ascii_lowercase();
                    a.ends_with("/mir") || a.ends_with("/purge")
                })
            {
                found.note(KeepAsking::Delete, || {
                    "robocopy with /MIR or /PURGE deletes files in the destination".into()
                });
            }
        }
    }
}

/// Whether the Windows command shell is on the line, which reads its words in its own way.
fn names_cmd(lower: &str) -> bool {
    lower.contains("cmd") || lower.contains("comspec")
}

fn is_word(word: &str, plain: &str) -> bool {
    word.eq_ignore_ascii_case(plain)
}

/// A word without what may stand glued in front of a program (`@format D:` in cmd).
fn unmarked(word: &str) -> &str {
    word.trim_start_matches(['@', '!'])
}

/// The disk program. cmd also takes an option glued to it (`format/q D:`).
fn is_format(word: &str, cmd: bool) -> bool {
    let word = unmarked(word);
    program_name(word) == "format"
        || (cmd
            && word
                .split_once('/')
                .is_some_and(|(program, _)| program_name(program) == "format"))
}

/// Whether `--target=format` or `TARGET=format` at `at` only hands a program the name: nothing
/// on the line runs what such an option or setting holds. The quotes are looked up in `text`,
/// as a quoted value can be a whole command (`--then='format $d'`).
fn only_a_value(shell: Shell, text: &str, words: &[String], programs: &[usize], at: usize) -> bool {
    const RUN: &[&str] = &[
        "alias",
        "cmd",
        "command",
        "eval",
        "exec",
        "executable",
        "execute",
        "filename",
        "filepath",
        "program",
        "run",
        "shell",
    ];
    let word = &words[at];
    let Some((name, value)) = word.split_once('=') else {
        return false;
    };
    let plain = name.trim_start_matches('-').to_ascii_lowercase();
    if RUN.iter().any(|run| plain.ends_with(run)) {
        return false;
    }
    if name.starts_with('-') {
        // `-c=`, `-x=` run something in more than one program.
        return plain.len() > 1
            && (text.contains(word)
                || ['\'', '"']
                    .iter()
                    .any(|q| text.contains(&format!("{name}={q}{value}{q}"))));
    }
    let identifier = plain.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && plain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    // A setting belongs to a program of its own command. In PowerShell it is one only behind
    // the program: `@{FilePath='format'}` is a table.
    let given = match shell {
        Shell::Posix => !programs.is_empty(),
        Shell::PowerShell => programs.first().is_some_and(|&program| program < at),
    };
    let names =
        |&program: &usize| matches!(program_name(&words[program]).as_str(), "alias" | "doskey");
    let lower = text.to_ascii_lowercase();
    // `C=format; $C $d`, also by a name in another variable: `${!X}`, in zsh `${(P)X}`.
    let used = ["${!".to_string(), "${(".to_string()]
        .into_iter()
        .chain(["$", "${", "env:", "%"].map(|mark| format!("{mark}{plain}")))
        .any(|use_of| lower.contains(&use_of));
    identifier
        && given
        && !names_cmd(&lower)
        && !programs.iter().any(names)
        && !used
        && text.contains(word)
}

fn is_clear(word: &str) -> bool {
    CLEAR_ALIASES.contains(&unmarked(word).to_ascii_lowercase().as_str())
}

/// The word `format` with a drive or one of its own options behind it, wherever it stands:
/// `perl -e 'system "format D:"'`. No other program called so is given those.
fn formats_a_volume(words: &[String], cmd: bool) -> Option<&str> {
    let mut parts = words.iter().flat_map(|w| w.split(['=', '+']));
    let name = parts.find(|part| is_format(part, cmd))?;
    parts
        .any(|part| {
            let part = part.trim_end_matches(['\\', '/']).to_ascii_lowercase();
            let drive = part.len() == 2
                && part.ends_with(':')
                && part.starts_with(|c: char| c.is_ascii_alphabetic());
            drive
                || matches!(part.as_str(), "/q" | "/y" | "/x")
                || part.starts_with("/fs:")
                || part.starts_with("\\\\?\\volume")
        })
        .then_some(name)
}

/// What is glued to the `/c`, `/k` or `/r` in a word of cmd's options, which may be glued
/// to each other too: `del` for `/cdel`, nothing for `/s/c`. Git Bash writes `//c`.
fn cmd_switch(word: &str) -> Option<&str> {
    let mut rest = word
        .strip_prefix('/')
        .filter(|rest| rest.starts_with('/'))
        .unwrap_or(word);
    loop {
        rest = rest.strip_prefix('/')?;
        let after = rest.get(1..)?;
        if rest.starts_with(['c', 'C', 'k', 'K', 'r', 'R']) {
            return Some(after);
        }
        let next = after.find('/')?;
        if next > 0 && !after.starts_with(':') {
            return None;
        }
        rest = &after[next..];
    }
}

/// `$c`, `${c}`, `$env:C`, `$_.Line`, `%c%`; not a path that starts with one.
fn is_variable(word: &str) -> bool {
    word.starts_with(['$', '%']) && !word.contains(['/', '\\'])
}

/// Whether PowerShell runs a value: `& $c`, `&(gcm clc)`, `. $c`, `[scriptblock]::Create($c)`.
fn calls_a_value(lower: &str) -> bool {
    lower.contains("]::create(")
        || lower.char_indices().any(|(at, c)| {
            let before = lower[..at].chars().next_back();
            let calls = match c {
                '&' => !matches!(before, Some('&' | '>')),
                '.' => before.is_none_or(|b| b.is_whitespace() || ";{(|&".contains(b)),
                _ => false,
            };
            calls
                && lower[at + 1..]
                    .trim_start_matches(|c: char| c.is_whitespace() || c == '"')
                    .starts_with(['$', '('])
        })
}

/// Whether one PowerShell command gives a program another name ([`NAMING`],
/// `Set-Item alias:wipe clc`).
fn names_a_program(words: &[String], programs: &[usize]) -> bool {
    programs
        .iter()
        .any(|&at| NAMING.contains(&program_name(&words[at]).as_str()))
        || words.iter().any(|w| {
            let w = w.to_ascii_lowercase();
            ["alias:", "variable:", "function:", "env:"]
                .iter()
                .any(|drive| w.starts_with(drive))
        })
}

/// What `git` with these words discards, deletes, publishes or configures. Only that: the
/// line as a whole decides whether it can reach the network ([`super::may_hide_or_reach`]).
fn note_git(program: &str, args: &[String], found: &mut Found) {
    let command = SimpleCommand {
        program: program.to_string(),
        args: args.to_vec(),
    };
    let lower: Vec<String> = args.iter().map(|a| a.to_ascii_lowercase()).collect();
    let mut of_git = Found::default();
    git(&command, &lower, &mut of_git);
    for (kind, why) in [
        (KeepAsking::Delete, of_git.delete),
        (KeepAsking::Destroy, of_git.destroy),
        (KeepAsking::Publish, of_git.publish),
        (KeepAsking::Sensitive, of_git.sensitive),
    ] {
        if let Some(why) = why {
            found.note(kind, || why);
        }
    }
}

/// `-x`, `--long`, `/c`.
fn is_option(word: &str) -> bool {
    word.starts_with('-')
        || word
            .strip_prefix('/')
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphabetic()))
}

/// Where in one command's words the program may stand, and whether a program that runs
/// another one is among them. The program is the first word past keywords and settings
/// (`FOO=1`); after a program that runs another one, or a program in a variable, also the
/// first plain word past options and numbers. The word right after an option may be the
/// option's value, so then the next one counts too.
fn programs(words: &[String]) -> (Vec<usize>, bool) {
    let mut out = Vec::new();
    let mut wrapped = false;
    // Whether the program's place is still ahead.
    let mut ahead = true;
    let mut after_option = false;
    let has = |word: &str| words.iter().any(|w| w == word);
    let git = has("git");
    let (submodule, bisect, rebase) = (
        git && has("submodule"),
        git && has("bisect"),
        git && has("rebase"),
    );
    for (at, word) in words.iter().enumerate() {
        let lower = word.to_ascii_lowercase();
        // `find -exec`, and the subcommands of git that run a command.
        let runs_next = match lower.as_str() {
            "-exec" | "-execdir" | "-ok" | "-okdir" => true,
            "foreach" => submodule,
            "run" => bisect,
            "-x" | "--exec" => rebase,
            _ => false,
        };
        if runs_next {
            (ahead, wrapped, after_option) = (true, true, false);
            continue;
        }
        if !ahead {
            continue;
        }
        // `/s/c`: the last of them hands over the command.
        if lower.len() > 2 && cmd_switch(&lower) == Some("") {
            after_option = false;
            continue;
        }
        if is_option(&lower) {
            // `-c`, `-lc`, `-Command`, `/c`: what follows is the command itself.
            let hands_command = matches!(
                lower.as_str(),
                "/c" | "/k" | "/r" | "-command" | "--command"
            ) || (!lower.starts_with("--") && lower.ends_with('c'));
            after_option = !hands_command && !lower.contains('=');
            continue;
        }
        if lower.contains('=')
            || lower.starts_with(|c: char| c.is_ascii_digit())
            || matches!(
                lower.as_str(),
                "then"
                    | "do"
                    | "else"
                    | "elif"
                    | "if"
                    | "while"
                    | "until"
                    | "!"
                    | "."
                    | "call"
                    | "param"
                    | "return"
            )
        {
            after_option = false;
            continue;
        }
        out.push(at);
        let name = program_name(&lower);
        let name = name.as_str();
        if lower.starts_with('$')
            || WRAPPERS.contains(&name)
            || MORE_WRAPPERS.contains(&name)
            || ELEVATION.contains(&name)
            || SHELLS.contains(&name)
        {
            wrapped = true;
            after_option = false;
        } else if !std::mem::take(&mut after_option) {
            ahead = false;
        }
    }
    (out, wrapped)
}

/// The words of every command in `text`: quotes and escapes taken away, redirections and
/// their targets left out. A command goes on after a substitution inside it
/// (`git checkout $(cat ref) -- x`). A comma separates words, so that a list of them in
/// code or PowerShell reads as a command (`['git', 'restore', '.']`).
fn commands(shell: Shell, text: &str) -> Vec<Vec<String>> {
    let powershell = shell == Shell::PowerShell;
    let cmd = names_cmd(&text.to_lowercase());
    // A comment, up to the end of the line: a backtick at its end does not go on.
    let mut comment = false;
    let mut reader = Reader::default();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // `cmd /c"format D:"`: the command starts at the quote.
            '\'' | '"' if cmd && cmd_switch(&reader.word) == Some("") => reader.end_word(),
            '\'' | '"' | '^' => {}
            '\\' if shell == Shell::Posix => {}
            '`' if powershell => match chars.peek() {
                // At the end of a line: the command goes on on the next one.
                Some('\r' | '\n') if !comment => {
                    if chars.next() == Some('\r') {
                        chars.next_if_eq(&'\n');
                    }
                    reader.end_word();
                }
                // A backtick itself, which escapes nothing.
                Some('`') => {
                    chars.next();
                }
                _ => {}
            },
            // `<# ... #>` stands between words; what it says is read like the rest.
            '<' if powershell && chars.peek() == Some(&'#') => {
                chars.next();
                reader.open('<');
            }
            '#' if powershell && chars.peek() == Some(&'>') => {
                chars.next();
                if reader.open.last().is_some_and(|(mark, _)| *mark == '<') {
                    reader.close();
                } else {
                    reader.end_command();
                }
            }
            '`' => {
                if reader.open.last().is_some_and(|(mark, _)| *mark == '`') {
                    reader.close();
                } else {
                    reader.open('`');
                }
            }
            '(' => reader.open('('),
            ')' => reader.close(),
            // `&>`: the redirection that follows says the rest.
            '&' if chars.peek() == Some(&'>') => {}
            ';' | '\n' | '|' | '&' | '[' | ']' => {
                comment &= c != '\n';
                reader.end_command();
            }
            // A comment, or what is written like one inside quotes.
            '#' if reader.word.is_empty() => {
                comment = true;
                reader.end_command();
            }
            // `xargs -I {}`: a word, not a block.
            '{' if (reader.word.is_empty() || powershell) && chars.peek() == Some(&'}') => {
                chars.next();
                reader.word.push_str("{}");
            }
            // A block, but not `stash@{0}` or `${name}`.
            '{' if reader.word.is_empty() => reader.end_command(),
            // PowerShell takes a block glued to the word before it (`%{clc $_}`, `else{ls}`).
            '{' if powershell
                && !reader.word.ends_with('$')
                && !reader
                    .word
                    .strip_suffix('@')
                    .is_some_and(|name| name.ends_with(|c: char| c.is_alphanumeric())) =>
            {
                reader.end_command();
            }
            '}' if !reader.word.contains('{') => reader.end_command(),
            '>' | '<' => {
                // The number of the stream belongs to the redirection.
                if reader.word == "*" || reader.word.chars().all(|c| c.is_ascii_digit()) {
                    reader.word.clear();
                }
                reader.end_word();
                let mut sign = String::from(c);
                while let Some(next) = chars.next_if(|c| matches!(c, '>' | '<' | '&' | '|')) {
                    sign.push(next);
                }
                // `sh <<< 'git restore .'`: the text is what the shell runs, not a file.
                reader.skip = sign != "<<<";
            }
            c if c.is_whitespace() || c == ',' => reader.end_word(),
            c => reader.word.push(c),
        }
    }
    while !reader.open.is_empty() {
        reader.close();
    }
    reader.end_command();
    reader.done
}

#[derive(Default)]
struct Reader {
    word: String,
    words: Vec<String>,
    /// The next word is where a redirection goes.
    skip: bool,
    /// The commands that go on once a `(` or a backtick is closed.
    open: Vec<(char, Vec<String>)>,
    done: Vec<Vec<String>>,
}

impl Reader {
    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let word = std::mem::take(&mut self.word);
        if !std::mem::take(&mut self.skip) {
            self.words.push(word);
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        self.skip = false;
        if !self.words.is_empty() {
            self.done.push(std::mem::take(&mut self.words));
        }
    }

    fn open(&mut self, mark: char) {
        if mark == '`' {
            // What the substitution gives, as `$(` leaves its `$`.
            self.word.push('$');
        }
        self.end_word();
        self.skip = false;
        self.open.push((mark, std::mem::take(&mut self.words)));
    }

    fn close(&mut self) {
        self.end_command();
        if let Some((_, words)) = self.open.pop() {
            self.words = words;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(shell: Shell, text: &str) -> Vec<String> {
        commands(shell, text)
            .into_iter()
            .map(|words| words.join(" "))
            .collect()
    }

    #[test]
    fn a_text_is_split_into_its_commands() {
        for (text, expected) in [
            ("git restore . 2>&1", vec!["git restore ."]),
            (
                "git restore . >/dev/null 2>&1 && ls",
                vec!["git restore .", "ls"],
            ),
            (
                "git restore . &> log.txt | tail -n 5",
                vec!["git restore .", "tail -n 5"],
            ),
            ("2>/dev/null git restore a", vec!["git restore a"]),
            ("a 5 > out b", vec!["a 5 b"]),
            ("bash -c 'git restore .'", vec!["bash -c git restore ."]),
            ("bash <<< 'git restore .'", vec!["bash git restore ."]),
            ("(cd d && git restore .)", vec!["cd d", "git restore ."]),
            (
                "git checkout $(cat ref; ls) -- x",
                vec!["cat ref", "ls", "git checkout $ -- x"],
            ),
            (
                "git checkout `cat ref` -- x",
                vec!["cat ref", "git checkout $ -- x"],
            ),
            (
                "if a; then { git x; }; fi",
                vec!["if a", "then", "git x", "fi"],
            ),
            (
                "git stash drop stash@{0} 2>&1",
                vec!["git stash drop stash@{0}"],
            ),
            (
                "xargs -I {} git checkout -- {} ;",
                vec!["xargs -I {} git checkout -- {}"],
            ),
            ("git checkout main # a b", vec!["git checkout main", "a b"]),
            ("g\\it res''tore \".\"", vec!["git restore ."]),
            ("run(['git', 'restore', '.'])", vec!["git restore .", "run"]),
            ("a > ; b", vec!["a", "b"]),
            ("a )) b ((", vec!["a", "b"]),
        ] {
            assert_eq!(read(Shell::Posix, text), expected, "{text:?}");
        }
        assert_eq!(
            read(Shell::PowerShell, "& 'C:\\x\\git.exe' r`estore . 2>$null"),
            ["C:\\x\\git.exe restore ."]
        );
        for (text, expected) in [
            ("gci|%{clc $_}", vec!["gci", "%", "clc $_"]),
            (
                "if($x){ls}else{format D:}",
                vec!["$x", "if", "ls", "else", "format D:"],
            ),
            ("ls ${name} HEAD@{1}", vec!["ls ${name} HEAD@{1}"]),
            ("git checkout `\n  -- $f", vec!["git checkout -- $f"]),
            ("git checkout `\r\n  -- $f", vec!["git checkout -- $f"]),
            ("ls # note `\nclc x", vec!["ls", "note", "clc x"]),
            ("ls ``\nclc x", vec!["ls", "clc x"]),
            ("a <# note #> b", vec!["note", "a b"]),
            ("cmd /c\"format D:\"", vec!["cmd /c format D:"]),
        ] {
            assert_eq!(read(Shell::PowerShell, text), expected, "{text:?}");
        }
    }

    #[test]
    fn a_program_is_told_from_an_argument() {
        for (text, expected) in [
            ("npm run format", vec!["npm"]),
            ("CI=1 npm run format", vec!["npm"]),
            ("env CI=1 npm run format", vec!["env", "npm"]),
            ("timeout 60 npm run format", vec!["timeout", "npm"]),
            ("cmd /d /c npm run format", vec!["cmd", "npm"]),
            ("bash -lc npm run format", vec!["bash", "npm"]),
            (
                "timeout -s KILL 5 format",
                vec!["timeout", "KILL", "format"],
            ),
            ("$TOOL format", vec!["$TOOL", "format"]),
            ("find . -exec format x", vec!["find", "format"]),
            ("then format x", vec!["format"]),
            ("cmd /s/c npm run format", vec!["cmd", "npm"]),
            ("cmd /c call npm run format", vec!["cmd", "npm"]),
        ] {
            let words: Vec<String> = text.split(' ').map(str::to_string).collect();
            let (at, _) = programs(&words);
            let got: Vec<&str> = at.iter().map(|&i| words[i].as_str()).collect();
            assert_eq!(got, expected, "{text:?}");
        }
    }

    /// The line is the model's: a long nested one must not take long or overflow the stack.
    #[test]
    fn nested_text_is_read_in_one_pass() {
        for piece in [
            "$(", "(", "`", "{", "'", "git ", "env ", "run ", "> ", "a=", "[,", "& ", "format ",
            "/c", "+", "&$",
        ] {
            let mut found = Found::default();
            let text = format!("{}git restore .", piece.repeat(16 * 1024 / piece.len()));
            let started = std::time::Instant::now();
            note(Shell::Posix, &text, &mut found);
            assert!(started.elapsed().as_secs() < 5, "{piece:?}");
        }
        let text = format!("env {} restore .", "git ".repeat(4096));
        let mut found = Found::default();
        note(Shell::Posix, &text, &mut found);
        assert!(found.destroy.is_some());
    }
}
