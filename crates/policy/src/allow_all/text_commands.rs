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

/// Notes what the commands in `text` delete or destroy.
pub(super) fn note(shell: Shell, text: &str, found: &mut Found) {
    let commands: Vec<(Vec<String>, Vec<usize>, bool)> = commands(shell, text)
        .into_iter()
        .map(|words| {
            let (programs, wrapped) = programs(&words);
            (words, programs, wrapped)
        })
        .collect();
    // A shell on the line that runs what it reads (`echo git restore . | sh`): any word may
    // be a program.
    let fed = commands.iter().any(|(words, programs, _)| {
        programs.iter().any(|&at| {
            let name = program_name(&words[at]);
            (SHELLS.contains(&name.as_str())
                || matches!(name.as_str(), "iex" | "invoke-expression"))
                && words[at + 1..].iter().all(|w| is_option(w))
        })
    });
    let lower = text.to_lowercase();
    let powershell =
        shell == Shell::PowerShell || lower.contains("pwsh") || lower.contains("powershell");
    for (words, programs, wrapped) in &commands {
        for (at, word) in words.iter().enumerate() {
            let own_place = programs.contains(&at);
            let name = program_name(word);
            if name == "format" && (own_place || fed) {
                found.note(KeepAsking::Destroy, || {
                    format!("the command runs \"{word}\", which erases a disk")
                });
            }
            if own_place
                && powershell
                && CLEAR_ALIASES.contains(&word.to_ascii_lowercase().as_str())
            {
                found.note(KeepAsking::Delete, || {
                    format!("the command runs \"{word}\", which deletes")
                });
            }
            // After a wrapper the place is less sure (`flock /tmp/lock git restore .`), and
            // a value can be a command line (`--exec='git restore .'`).
            let value = word.rsplit_once('=').map(|(_, value)| program_name(value));
            // `.exe` names a program wherever it stands, also at the end of a quoted path
            // with a space in it.
            let exe = word.to_ascii_lowercase().ends_with(".exe");
            let may_run = own_place || fed || *wrapped || value.is_some() || exe;
            let name = value.unwrap_or(name);
            if !may_run {
                continue;
            }
            if name == "git" {
                // Up to the next one, so that each word is read once.
                let rest = &words[at + 1..];
                let end = rest.iter().position(|w| program_name(w) == "git");
                note_git(word, &rest[..end.unwrap_or(rest.len())], found);
            } else if name == "robocopy"
                && words[at + 1..]
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case("/mir") || a.eq_ignore_ascii_case("/purge"))
            {
                found.note(KeepAsking::Delete, || {
                    "robocopy with /MIR or /PURGE deletes files in the destination".into()
                });
            }
        }
    }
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
                "then" | "do" | "else" | "elif" | "if" | "while" | "until" | "!" | "."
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
    let mut reader = Reader::default();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' | '^' => {}
            '\\' if shell == Shell::Posix => {}
            '`' if shell == Shell::PowerShell => {}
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
            ';' | '\n' | '|' | '&' | '[' | ']' => reader.end_command(),
            // A comment, or what is written like one inside quotes.
            '#' if reader.word.is_empty() => reader.end_command(),
            // `xargs -I {}`: a word, not a block.
            '{' if reader.word.is_empty() && chars.peek() == Some(&'}') => {
                chars.next();
                reader.word.push_str("{}");
            }
            // A block, but not `stash@{0}` or `${name}`.
            '{' if reader.word.is_empty() => reader.end_command(),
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
            "$(", "(", "`", "{", "'", "git ", "env ", "run ", "> ", "a=", "[,",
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
