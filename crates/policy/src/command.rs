//! The terminal classifier (ARCHITECTURE.md 13.3, decision D5). It fails closed.
//!
//! Commands are parsed with real grammars (tree-sitter bash for zsh/bash, tree-sitter
//! PowerShell). A command can be covered by a grant only if it parses without errors
//! into a plain sequence of simple commands made of literal words. Anything else —
//! redirections, variables, command substitution, subshells, globs, the call operator,
//! script blocks — asks every time.
//!
//! This is a guard against accidents and obvious abuse, not a security boundary: there
//! is no OS sandbox in v1, and the UI says so when the terminal is turned on.

use tree_sitter::{Node, Parser};

use crate::engine::KeepAsking;

pub mod coding_apps;

/// Which grammar to parse with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// zsh on macOS, parsed with the bash grammar (zsh-only syntax is rejected).
    Posix,
    /// Windows PowerShell 5.1 or PowerShell 7.
    PowerShell,
}

/// One simple command: the program as written and its literal arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimpleCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// The parse result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    /// A plain sequence (`;`, `&&`, `||`, `|`) of simple commands of literal words.
    Plain(Vec<SimpleCommand>),
    /// Anything else; `reason` is shown on the card.
    Complex { reason: String },
}

/// What policy needs to know about a command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub parsed: Parsed,
    /// Set when the command always asks, whatever was granted.
    pub always_ask: Option<String>,
    /// Every simple command is on the read-only list.
    pub read_only: bool,
    /// Allow all (0.0.4): why the command still asks while its chat is in Allow all, if it
    /// does, with a sentence that names what was found.
    pub keep_asking: Option<(KeepAsking, String)>,
    /// Allow all (0.0.4): the command names a network program or cannot be fully broken
    /// down, so it asks once untrusted content has entered the turn.
    pub network: bool,
    /// [0.6.5 E3.8a] Narrower than `network`: the command names a network program, git
    /// network subcommand, or package install/download and therefore asks for internet
    /// access when confined.
    pub internet: bool,
}

const BASH_KINDS: &[&str] = &[
    "program",
    "list",
    "pipeline",
    "command",
    "command_name",
    "word",
    "string",
    "string_content",
    "raw_string",
    "number",
];
const BASH_TOKENS: &[&str] = &["&&", "||", ";", "|", "\"", "'", "\n"];

const PS_KINDS: &[&str] = &[
    "program",
    "statement_list",
    "pipeline",
    "pipeline_chain",
    "command",
    "command_name",
    "command_elements",
    "command_argument_sep",
    "command_parameter",
    "generic_token",
    "empty_statement",
    "array_literal_expression",
    "unary_expression",
    "string_literal",
    "verbatim_string_characters",
];
const PS_TOKENS: &[&str] = &[";", "|", "&&", "||", " ", "\n"];
/// A PowerShell double-quoted string: never a plain word for [`parse`].
const PS_EXPANDABLE: &str = "expandable_string_literal";

fn complex(reason: impl Into<String>) -> Parsed {
    Parsed::Complex {
        reason: reason.into(),
    }
}

/// Parses `line` with the grammar for `shell`.
pub fn parse(shell: Shell, line: &str) -> Parsed {
    parse_with(shell, line, false)
}

/// Like [`parse`], but a PowerShell double-quoted string with nothing to expand (no `$`,
/// no backtick) counts as the literal it is. Only the Allow-all classification uses this
/// (`crate::allow_all`): what a grant can cover is still decided by [`parse`].
pub(crate) fn parse_lenient(shell: Shell, line: &str) -> Parsed {
    parse_with(shell, line, true)
}

/// The line as the POSIX shell reads it before it splits words: a backslash at the end of
/// a line joins the two lines (`c\<newline>laude` is `claude`), also inside double quotes,
/// but not inside single quotes or a comment. The grammar reads that backslash as a space
/// between words, which is not what the shell runs (review of 0.0.6, round 2).
pub(crate) fn join_lines(line: &str) -> std::borrow::Cow<'_, str> {
    #[derive(PartialEq)]
    enum In {
        Plain,
        Single,
        AnsiC,
        Double,
        Comment,
    }
    if !line.contains("\\\n") {
        return std::borrow::Cow::Borrowed(line);
    }
    let mut out = String::with_capacity(line.len());
    let mut state = In::Plain;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match state {
            In::Single => {
                out.push(c);
                if c == '\'' {
                    state = In::Plain;
                }
            }
            In::AnsiC => {
                out.push(c);
                if c == '\\' {
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                } else if c == '\'' {
                    state = In::Plain;
                }
            }
            In::Comment => {
                out.push(c);
                if c == '\n' {
                    state = In::Plain;
                }
            }
            In::Plain | In::Double => {
                if c == '\\' {
                    match chars.next() {
                        Some('\n') => {}
                        Some(next) => {
                            out.push(c);
                            out.push(next);
                        }
                        None => out.push(c),
                    }
                    continue;
                }
                if state == In::Double {
                    if c == '"' {
                        state = In::Plain;
                    }
                } else {
                    let word_starts = out
                        .chars()
                        .next_back()
                        .is_none_or(|p| p.is_whitespace() || ";&|()<>".contains(p));
                    match c {
                        '\'' if out.ends_with('$') => state = In::AnsiC,
                        '\'' => state = In::Single,
                        '"' => state = In::Double,
                        '#' if word_starts => state = In::Comment,
                        _ => {}
                    }
                }
                out.push(c);
            }
        }
    }
    std::borrow::Cow::Owned(out)
}

fn parse_with(shell: Shell, line: &str, lenient: bool) -> Parsed {
    if line.trim().is_empty() {
        return complex("the command is empty");
    }
    if line.len() > 16 * 1024 {
        return complex("the command is too long to check");
    }
    // The POSIX shell reads a carriage return as part of a word, and a backslash before
    // one as no join at all; the grammar reads both as a space between words, which can
    // hide a command on the next line.
    if shell == Shell::Posix && line.contains('\r') {
        return complex("the command contains a carriage return");
    }
    let joined;
    let line = if shell == Shell::Posix {
        joined = join_lines(line);
        joined.as_ref()
    } else {
        line
    };
    let mut parser = Parser::new();
    let lang: tree_sitter::Language = match shell {
        Shell::Posix => tree_sitter_bash::LANGUAGE.into(),
        Shell::PowerShell => tree_sitter_powershell::LANGUAGE.into(),
    };
    if parser.set_language(&lang).is_err() {
        return complex("the shell grammar could not be loaded");
    }
    let Some(tree) = parser.parse(line, None) else {
        return complex("the command could not be parsed");
    };
    let root = tree.root_node();
    if root.has_error() {
        return complex("the command could not be fully parsed");
    }
    match shell {
        Shell::Posix => posix(root, line),
        Shell::PowerShell => powershell(root, line, lenient),
    }
}

fn text<'a>(n: Node, src: &'a str) -> &'a str {
    &src[n.byte_range()]
}

/// Checks every node against the allowlist.
fn all_allowed(n: Node, src: &str, kinds: &[&str], tokens: &[&str]) -> Result<(), String> {
    if n.is_error() || n.is_missing() {
        return Err("the command could not be fully parsed".into());
    }
    let k = n.kind();
    let ok = if n.is_named() {
        kinds.contains(&k)
    } else {
        tokens.contains(&k) || tokens.contains(&text(n, src))
    };
    if !ok {
        return Err(describe_kind(k));
    }
    let mut c = n.walk();
    for ch in n.children(&mut c) {
        all_allowed(ch, src, kinds, tokens)?;
    }
    Ok(())
}

fn describe_kind(k: &str) -> String {
    let what = match k {
        "redirected_statement"
        | "file_redirect"
        | "heredoc_redirect"
        | "herestring_redirect"
        | "redirection" => "a redirection",
        "simple_expansion" | "expansion" | "variable" | "variable_name" => "a variable",
        "command_substitution" | "sub_expression" | "process_substitution" => {
            "command substitution"
        }
        "subshell" | "script_block" | "compound_statement" => "a subshell or script block",
        "command_invokation_operator" => "the call operator",
        "concatenation" => "joined words",
        "function_definition" | "function_statement" => "a function definition",
        "if_statement" | "while_statement" | "for_statement" | "case_statement"
        | "foreach_statement" => "a control structure",
        "variable_assignment" | "assignment_expression" => "a variable assignment",
        "expandable_string_literal" => "a string that expands variables",
        "comment" => "a comment",
        _ => return format!("shell syntax the checker does not allow ({k})"),
    };
    format!("the command uses {what}")
}

/// A literal word: no globs, expansions, escapes or home-directory tilde.
fn literal_word(w: &str) -> Option<String> {
    if w.is_empty()
        || w.starts_with('~')
        || w.contains(['*', '?', '[', '$', '`', '\\', '{', '}', '!'])
    {
        return None;
    }
    Some(w.to_string())
}

fn posix(root: Node, src: &str) -> Parsed {
    if let Err(why) = all_allowed(root, src, BASH_KINDS, BASH_TOKENS) {
        return complex(why);
    }
    let mut commands = Vec::new();
    let mut stack = vec![root];
    let mut found: Vec<Node> = Vec::new();
    while let Some(n) = stack.pop() {
        if n.kind() == "command" {
            found.push(n);
            continue;
        }
        let mut c = n.walk();
        let kids: Vec<Node> = n.children(&mut c).collect();
        stack.extend(kids.into_iter().rev());
    }
    for cmd in found {
        let mut words = Vec::new();
        let mut c = cmd.walk();
        for ch in cmd.named_children(&mut c) {
            let w = match ch.kind() {
                "command_name" => {
                    let mut cc = ch.walk();
                    let inner: Vec<Node> = ch.named_children(&mut cc).collect();
                    match inner.as_slice() {
                        [only] if only.kind() == "word" => literal_word(text(*only, src)),
                        _ => None,
                    }
                }
                "word" | "number" => literal_word(text(ch, src)),
                "raw_string" => {
                    let t = text(ch, src);
                    Some(
                        t.trim_start_matches('\'')
                            .trim_end_matches('\'')
                            .to_string(),
                    )
                }
                "string" => {
                    // Only plain content between double quotes.
                    let mut sc = ch.walk();
                    let parts: Vec<Node> = ch.named_children(&mut sc).collect();
                    if parts.iter().all(|p| p.kind() == "string_content") {
                        let t: String = parts.iter().map(|p| text(*p, src)).collect();
                        if t.contains(['$', '`', '\\']) {
                            None
                        } else {
                            Some(t)
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            };
            match w {
                Some(w) => words.push(w),
                None => {
                    return complex(format!(
                        "the word \"{}\" is not a plain literal",
                        text(ch, src)
                    ));
                }
            }
        }
        let Some((program, args)) = words.split_first() else {
            return complex("a command has no program");
        };
        commands.push(SimpleCommand {
            program: program.clone(),
            args: args.to_vec(),
        });
    }
    if commands.is_empty() {
        return complex("no command found");
    }
    Parsed::Plain(commands)
}

/// Every simple command in a line that is not plain ([`Parsed::Complex`]), also inside a
/// loop, a subshell or a substitution: its words with their quotes taken away, and `0` in
/// place of what the shell puts in (a variable, a substitution). Only for looking for what
/// asks (`crate::allow_all`), never for what a grant can cover. Nothing for a line that
/// cannot be read.
pub(crate) fn posix_commands(line: &str) -> Vec<SimpleCommand> {
    if line.len() > 16 * 1024 {
        return Vec::new();
    }
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_bash::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser
        .parse(line, None)
        .filter(|tree| !tree.root_node().has_error())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(n) = stack.pop() {
        let mut c = n.walk();
        let kids: Vec<Node> = n.named_children(&mut c).collect();
        if n.kind() == "command" {
            let mut words = kids
                .iter()
                .filter(|k| {
                    !matches!(
                        k.kind(),
                        "variable_assignment"
                            | "file_redirect"
                            | "heredoc_redirect"
                            | "herestring_redirect"
                    )
                })
                .map(|k| word_as_read(*k, line));
            if let Some(program) = words.next() {
                out.push(SimpleCommand {
                    program,
                    args: words.collect(),
                });
            }
        }
        stack.extend(kids);
    }
    out
}

/// One word of a command for [`posix_commands`].
fn word_as_read(n: Node, src: &str) -> String {
    let unescaped = |t: &str| t.replace("\\\n", "").replace('\\', "");
    let t = text(n, src);
    match n.kind() {
        "command_name" | "concatenation" => {
            let mut c = n.walk();
            n.named_children(&mut c)
                .map(|k| word_as_read(k, src))
                .collect()
        }
        "word" | "number" | "extglob_pattern" => unescaped(t),
        "raw_string" => t.trim_matches('\'').to_string(),
        "ansi_c_string" => t.trim_start_matches('$').trim_matches('\'').to_string(),
        "string" => {
            let mut out = String::new();
            let mut at = n.start_byte() + 1;
            let mut c = n.walk();
            for k in n.named_children(&mut c) {
                if k.kind() != "string_content" {
                    out.push_str(src.get(at..k.start_byte()).unwrap_or_default());
                    out.push('0');
                    at = k.end_byte();
                }
            }
            out.push_str(
                src.get(at..n.end_byte().saturating_sub(1))
                    .unwrap_or_default(),
            );
            // Inside double quotes a backslash only escapes these.
            for (escaped, plain) in [("\\\"", "\""), ("\\$", "$"), ("\\`", "`")] {
                out = out.replace(escaped, plain);
            }
            out
        }
        _ => "0".to_string(),
    }
}

fn powershell(root: Node, src: &str, lenient: bool) -> Parsed {
    let checked = if lenient {
        let mut kinds = PS_KINDS.to_vec();
        kinds.push(PS_EXPANDABLE);
        all_allowed(root, src, &kinds, PS_TOKENS)
    } else {
        all_allowed(root, src, PS_KINDS, PS_TOKENS)
    };
    if let Err(why) = checked {
        return complex(why);
    }
    let mut found: Vec<Node> = Vec::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.kind() == "command" {
            found.push(n);
            continue;
        }
        let mut c = n.walk();
        let kids: Vec<Node> = n.children(&mut c).collect();
        stack.extend(kids.into_iter().rev());
    }
    let mut commands = Vec::new();
    for cmd in found {
        let mut program = None;
        let mut args = Vec::new();
        let mut c = cmd.walk();
        for ch in cmd.named_children(&mut c) {
            match ch.kind() {
                "command_name" => {
                    let t = text(ch, src);
                    if t.contains(['$', '`', '(', '@', '{']) {
                        return complex(format!("the command name \"{t}\" is not a plain word"));
                    }
                    program = Some(t.to_string());
                }
                "command_elements" => {
                    let mut ec = ch.walk();
                    for el in ch.named_children(&mut ec) {
                        let t = text(el, src);
                        let w = match el.kind() {
                            "command_argument_sep" => continue,
                            "command_parameter" | "generic_token" => {
                                if t.contains(['$', '`', '(', '@', '{', '*', '?', '[']) {
                                    None
                                } else {
                                    Some(t.to_string())
                                }
                            }
                            "array_literal_expression" => quoted(el, src, lenient),
                            _ => None,
                        };
                        match w {
                            Some(w) => args.push(w),
                            None => {
                                return complex(format!(
                                    "the argument \"{t}\" is not a plain literal"
                                ));
                            }
                        }
                    }
                }
                _ => return complex(describe_kind(ch.kind())),
            }
        }
        let Some(program) = program else {
            return complex("a command has no program");
        };
        commands.push(SimpleCommand { program, args });
    }
    if commands.is_empty() {
        return complex("no command found");
    }
    Parsed::Plain(commands)
}

/// `'text'` wrapped as array_literal_expression > unary_expression > string_literal. With
/// `lenient`, also `"text"` that holds nothing to expand.
fn quoted(n: Node, src: &str, lenient: bool) -> Option<String> {
    let mut cur = n;
    for want in ["unary_expression", "string_literal"] {
        let mut c = cur.walk();
        let kids: Vec<Node> = cur.named_children(&mut c).collect();
        match kids.as_slice() {
            [only] if only.kind() == want => cur = *only,
            _ => return None,
        }
    }
    let mut c = cur.walk();
    let kids: Vec<Node> = cur.named_children(&mut c).collect();
    let [leaf] = kids.as_slice() else {
        return None;
    };
    let t = text(*leaf, src);
    match leaf.kind() {
        "verbatim_string_characters" => Some(
            t.trim_start_matches('\'')
                .trim_end_matches('\'')
                .replace("''", "'"),
        ),
        PS_EXPANDABLE if lenient => {
            // A plain literal only: nothing inside it (a variable, a sub-expression), and
            // no `$` or backtick in its text.
            let inner = t.strip_prefix('"')?.strip_suffix('"')?;
            if leaf.named_child_count() > 0 || inner.contains(['$', '`']) {
                return None;
            }
            Some(inner.replace("\"\"", "\""))
        }
        _ => None,
    }
}

/// The program's base name, lower-cased, without a Windows extension.
pub fn program_name(program: &str) -> String {
    let base = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".com", ".ps1"] {
        if let Some(stripped) = base.strip_suffix(ext) {
            return stripped.to_string();
        }
    }
    base
}

pub(crate) const DELETES: &[&str] = &[
    "rm",
    "unlink",
    "rmdir",
    "shred",
    "del",
    "erase",
    "rd",
    "remove-item",
    "ri",
    "srm",
    "trash",
    "wipe",
];
pub(crate) const ELEVATION: &[&str] = &["sudo", "doas", "su", "runas", "pkexec", "gsudo"];
pub(crate) const SYSTEM: &[&str] = &[
    "format",
    "diskpart",
    "dd",
    "shutdown",
    "reboot",
    "halt",
    "poweroff",
    "reg",
    "regedit",
    "bcdedit",
    "fdisk",
    "parted",
    "diskutil",
    "format-volume",
    "clear-disk",
    "initialize-disk",
    "restart-computer",
    "stop-computer",
    "set-itemproperty",
    "new-itemproperty",
    "remove-itemproperty",
    "launchctl",
    "systemctl",
    "schtasks",
    "crontab",
    "chown",
    "csrutil",
    "sc",
    "takeown",
    "icacls",
    "cipher",
    "vssadmin",
    "wbadmin",
];
pub(crate) const WRAPPERS: &[&str] = &[
    "env",
    "xargs",
    "nohup",
    "nice",
    "ionice",
    "timeout",
    "time",
    "watch",
    "exec",
    "eval",
    "cmd",
    "start-process",
    "saps",
    "start",
    "invoke-expression",
    "iex",
    "invoke-command",
    "icm",
    "command",
    "builtin",
    "busybox",
    "script",
    "stdbuf",
    "setsid",
    "chroot",
    "flock",
    "parallel",
    "caffeinate",
    "open",
];
/// Interpreter → flags that take inline code.
pub(crate) const INLINE: &[(&str, &[&str])] = &[
    ("python", &["-c"]),
    ("python3", &["-c"]),
    ("py", &["-c"]),
    ("node", &["-e", "--eval", "-p", "--print", "--command"]),
    ("deno", &["eval"]),
    ("bun", &["-e", "--eval", "--command"]),
    ("ruby", &["-e"]),
    ("perl", &["-e", "-E"]),
    ("php", &["-r"]),
    ("bash", &["-c", "--command"]),
    ("sh", &["-c", "--command"]),
    ("zsh", &["-c", "--command"]),
    ("fish", &["-c", "--command"]),
    ("dash", &["-c", "--command"]),
    (
        "pwsh",
        &[
            "-c",
            "-command",
            "--command",
            "-encodedcommand",
            "-ec",
            "-e",
        ],
    ),
    (
        "powershell",
        &[
            "-c",
            "-command",
            "--command",
            "-encodedcommand",
            "-ec",
            "-e",
        ],
    ),
    ("osascript", &["-e"]),
    ("lua", &["-e"]),
    ("r", &["-e"]),
    ("rscript", &["-e"]),
];

/// Whether `name` is called with an inline-code flag, including `--flag=...`, attached
/// short forms (`-e...`, `-p...`), and bundled short flags (`bash -lc`, `sh -ec`).
pub(crate) fn has_inline_flag(name: &str, args: &[String], args_lower: &[String]) -> bool {
    INLINE.iter().any(|(interp, flags)| {
        let is_interp = name == *interp
            || name.starts_with(&format!("{interp}3"))
            || name.starts_with(&format!("{interp}2"));
        if !is_interp {
            return false;
        }
        let is_powershell = matches!(*interp, "pwsh" | "powershell");
        flags.iter().any(|flag| {
            args.iter()
                .zip(args_lower.iter())
                .take_while(|(_, lower)| *lower != "--")
                .any(|(raw, lower)| {
                    if is_powershell {
                        lower == flag
                            || lower
                                .strip_prefix(flag)
                                .is_some_and(|rest| rest.starts_with([':', '=']))
                    } else if flag.starts_with("--") {
                        lower == flag
                            || lower
                                .strip_prefix(flag)
                                .is_some_and(|rest| rest.starts_with('='))
                    } else if flag.len() == 2 && flag.starts_with('-') {
                        let ch = flag.as_bytes()[1] as char;
                        raw.starts_with('-') && !raw.starts_with("--") && raw[1..].contains(ch)
                    } else {
                        lower == flag
                    }
                })
        })
    })
}

/// Whether `arg` is the long option `full` (with or without `=value`), written out or cut
/// short. GNU programs accept any abbreviation that fits one option only; `min` is the
/// shortest one that does.
pub(crate) fn is_long_option(arg: &str, full: &str, min: &str) -> bool {
    let name = arg.split_once('=').map_or(arg, |(name, _)| name);
    name.starts_with(min) && full.starts_with(name)
}

pub(crate) fn sort_runs_program(args_lower: &[String]) -> bool {
    args_lower
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| a.starts_with("--compress-p") || is_long_option(a, "--compress-program", "--co"))
}

fn sort_writes_output(args_lower: &[String]) -> bool {
    args_lower.iter().take_while(|a| *a != "--").any(|a| {
        a.starts_with("--out")
            || is_long_option(a, "--output", "--o")
            || (a.starts_with('-') && !a.starts_with("--") && a[1..].contains('o'))
    })
}

fn uniq_writes_output(args: &[String]) -> bool {
    let mut positionals = 0usize;
    let mut i = 0;
    let mut after_dd = false;
    while i < args.len() {
        let a = args[i].as_str();
        if !after_dd && a == "--" {
            after_dd = true;
            i += 1;
            continue;
        }
        if !after_dd && a.starts_with('-') && a != "-" {
            if matches!(
                a,
                "-f" | "-s" | "-w" | "--skip-fields" | "--skip-chars" | "--check-chars"
            ) {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        positionals += 1;
        if positionals >= 2 {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `rg` is given a program to run: `--pre` for each file, `--hostname-bin` for the
/// computer's name.
pub(crate) fn rg_runs_pre(args_lower: &[String]) -> bool {
    args_lower.iter().take_while(|a| *a != "--").any(|a| {
        let name = a.split_once('=').map_or(a.as_str(), |(name, _)| name);
        matches!(name, "--pre" | "--hostname-bin")
    })
}

/// Whether `tree` writes a file: `-o FILE`, also in a bundle (`-ao FILE`), or `-R`, which
/// writes a page into every folder at the deepest level. The values of its options are
/// always words of their own.
fn tree_writes_output(args: &[String]) -> bool {
    args.iter()
        .take_while(|a| *a != "--")
        .any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains(['o', 'R']))
}

fn git_writes_output(args_lower: &[String]) -> bool {
    args_lower
        .iter()
        .take_while(|a| *a != "--")
        .any(|a| a == "--output" || a.starts_with("--output="))
}
const GIT_READ: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "rev-parse",
    "ls-files",
    "blame",
    "describe",
    "shortlog",
];
pub(crate) const GIT_KNOWN: &[&str] = &[
    "status",
    "log",
    "diff",
    "show",
    "rev-parse",
    "ls-files",
    "blame",
    "describe",
    "shortlog",
    "add",
    "commit",
    "branch",
    "checkout",
    "switch",
    "restore",
    "merge",
    "rebase",
    "pull",
    "fetch",
    "clone",
    "init",
    "stash",
    "tag",
    "remote",
    "config",
    "cherry-pick",
    "revert",
    "mv",
    "grep",
    "worktree",
    "submodule",
    "bisect",
    "notes",
    "apply",
    "am",
    "format-patch",
    "push",
    "reset",
    "clean",
    "rm",
    "gc",
    "reflog",
];
/// Programs that only read (granted per program; path arguments held to approved folders).
pub(crate) const READ_ONLY: &[&str] = &[
    "ls",
    "dir",
    "cat",
    "type",
    "head",
    "tail",
    "wc",
    "grep",
    "rg",
    "egrep",
    "fgrep",
    "find",
    "pwd",
    "echo",
    "which",
    "where",
    "whereis",
    "file",
    "stat",
    "du",
    "df",
    "tree",
    "sort",
    "uniq",
    "diff",
    "cmp",
    "less",
    "more",
    "get-childitem",
    "gci",
    "get-content",
    "gc",
    "select-string",
    "sls",
    "get-location",
    "gl",
    "test-path",
    "get-item",
    "gi",
    "measure-object",
    "measure",
    "get-command",
    "gcm",
    "resolve-path",
    "rvpa",
    "get-date",
    "whoami",
    "hostname",
    "uname",
    "date",
    "printf",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "cut",
    "tr",
    "nl",
    "md5sum",
    "sha256sum",
    "shasum",
    "get-filehash",
];

/// Why this simple command always asks, if it does.
pub fn always_ask(cmd: &SimpleCommand) -> Option<String> {
    let name = program_name(&cmd.program);
    let args_lower: Vec<String> = cmd.args.iter().map(|a| a.to_ascii_lowercase()).collect();
    if DELETES.contains(&name.as_str()) {
        return Some(format!("{} deletes files", cmd.program));
    }
    if ELEVATION.contains(&name.as_str()) {
        return Some(format!(
            "{} runs a command with elevated rights",
            cmd.program
        ));
    }
    if SYSTEM.contains(&name.as_str()) || name.starts_with("mkfs") {
        return Some(format!("{} changes the disk or the system", cmd.program));
    }
    if WRAPPERS.contains(&name.as_str()) {
        return Some(format!("{} runs another command", cmd.program));
    }
    if name == "find" {
        if args_lower.iter().any(|a| {
            matches!(
                a.as_str(),
                "-delete" | "-exec" | "-execdir" | "-ok" | "-okdir"
            )
        }) {
            return Some("find with -delete or -exec changes or runs things".into());
        }
        if args_lower
            .iter()
            .any(|a| matches!(a.as_str(), "-fprint" | "-fprint0" | "-fprintf" | "-fls"))
        {
            return Some("find with -fprint or -fls writes to a file".into());
        }
    }
    if name == "rg" && rg_runs_pre(&args_lower) {
        return Some("rg with --pre or --hostname-bin runs another command".into());
    }
    if name == "sort" && sort_runs_program(&args_lower) {
        return Some("sort --compress-program runs another command".into());
    }
    if has_inline_flag(&name, &cmd.args, &args_lower) {
        return Some(format!("{} runs inline code", cmd.program));
    }
    if name == "git" {
        // Git's options are case-sensitive: -c sets config (can run programs), -C changes
        // directory.
        let mut i = 0;
        while i < cmd.args.len() {
            let a = cmd.args[i].as_str();
            if a == "-c"
                || (a.starts_with("-c") && a.len() > 2)
                || a.starts_with("--config-env")
                || a.starts_with("--exec-path")
            {
                return Some("git with -c can run arbitrary programs".into());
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
        let sub = args_lower.get(i).map(String::as_str).unwrap_or("");
        match sub {
            "push" => return Some("git push sends commits to another computer".into()),
            "clean" => return Some("git clean deletes files".into()),
            "rm" => return Some("git rm deletes files".into()),
            "reset" if args_lower.iter().any(|a| a == "--hard") => {
                return Some("git reset --hard discards changes".into());
            }
            "" => {}
            s if !GIT_KNOWN.contains(&s) => {
                return Some(format!(
                    "\"git {s}\" may be an alias, which can run any command"
                ));
            }
            _ => {}
        }
    }
    None
}

/// Whether this simple command only reads.
pub fn is_read_only(cmd: &SimpleCommand) -> bool {
    let name = program_name(&cmd.program);
    if always_ask(cmd).is_some() {
        return false;
    }
    let args_lower: Vec<String> = cmd.args.iter().map(|a| a.to_ascii_lowercase()).collect();
    if name == "git" {
        // The subcommand after any -C <dir> / --git-dir <dir> options.
        let mut i = 0;
        while i < cmd.args.len() && cmd.args[i].starts_with('-') {
            i += if matches!(
                cmd.args[i].as_str(),
                "-C" | "--git-dir" | "--work-tree" | "--namespace"
            ) {
                2
            } else {
                1
            };
        }
        let sub_read = cmd
            .args
            .get(i)
            .is_some_and(|s| GIT_READ.contains(&s.as_str()));
        return sub_read
            && !git_writes_output(&args_lower[i.saturating_add(1).min(args_lower.len())..]);
    }
    if name == "sort" && sort_writes_output(&args_lower) {
        return false;
    }
    if name == "uniq" && uniq_writes_output(&cmd.args) {
        return false;
    }
    if name == "rg" && rg_runs_pre(&args_lower) {
        return false;
    }
    if name == "tree" && tree_writes_output(&cmd.args) {
        return false;
    }
    READ_ONLY.contains(&name.as_str())
}

/// Classifies a command line for the policy engine.
pub fn classify(shell: Shell, line: &str) -> Verdict {
    let parsed = parse(shell, line);
    let mode = crate::allow_all::command_facts(shell, line, &parsed);
    match &parsed {
        Parsed::Plain(cmds) => {
            // A coding assistant (0.0.6) always asks, whatever else the line does (in Full
            // access nothing asks, D11 as amended for 0.0.6).
            let always_ask = mode
                .coding_app
                .clone()
                .or_else(|| cmds.iter().find_map(always_ask));
            let read_only = always_ask.is_none() && cmds.iter().all(is_read_only);
            Verdict {
                parsed,
                always_ask,
                read_only,
                keep_asking: mode.keep_asking,
                network: mode.network,
                internet: mode.internet,
            }
        }
        Parsed::Complex { reason } => Verdict {
            always_ask: Some(match &mode.coding_app {
                Some(why) => why.clone(),
                None => format!("{reason}, so it cannot be checked and asks every time"),
            }),
            parsed,
            read_only: false,
            keep_asking: mode.keep_asking,
            network: mode.network,
            internet: mode.internet,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(shell: Shell, line: &str) -> Vec<SimpleCommand> {
        match parse(shell, line) {
            Parsed::Plain(c) => c,
            Parsed::Complex { reason } => panic!("{line:?} was complex: {reason}"),
        }
    }

    fn is_complex(shell: Shell, line: &str) -> bool {
        matches!(parse(shell, line), Parsed::Complex { .. })
    }

    #[test]
    fn plain_posix_sequences() {
        let c = plain(
            Shell::Posix,
            "ls -la /tmp && git status | head -n 3; echo 'a b' \"c d\"",
        );
        let names: Vec<&str> = c.iter().map(|c| c.program.as_str()).collect();
        assert_eq!(names, vec!["ls", "git", "head", "echo"]);
        assert_eq!(c[3].args, vec!["a b", "c d"]);
        assert_eq!(c[2].args, vec!["-n", "3"]);
    }

    #[test]
    fn plain_powershell_sequences() {
        let c = plain(
            Shell::PowerShell,
            "Get-ChildItem -Path C:\\x -Recurse; git status | Select-String 'mod ified'",
        );
        assert_eq!(c[0].program, "Get-ChildItem");
        assert_eq!(c[0].args, vec!["-Path", "C:\\x", "-Recurse"]);
        assert_eq!(c[2].args, vec!["mod ified"]);
    }

    #[test]
    fn anything_not_plain_is_complex() {
        for line in [
            "echo $HOME",
            "echo \"$HOME\"",
            "ls > out.txt",
            "cat < in.txt",
            "echo `whoami`",
            "echo $(whoami)",
            "(cd /tmp && ls)",
            "ls *.rs",
            "ls ~/x",
            "FOO=1 ls",
            "f() { ls; }",
            "if true; then ls; fi",
            "cat <<EOF\nx\nEOF",
            "ls # comment",
            "echo a\\ b",
            "ls {a,b}",
            "",
            "ls &&",
        ] {
            assert!(is_complex(Shell::Posix, line), "{line:?} should be complex");
        }
        for line in [
            "echo $env:PATH",
            "& notepad x",
            "Get-Content x > y",
            "Write-Output \"$x\"",
            "Get-ChildItem | ForEach-Object { $_ }",
            "Invoke-Expression (Get-Content x)",
            "Get-ChildItem *.txt",
            "$a = 1",
            "Get-Item @args",
        ] {
            assert!(
                is_complex(Shell::PowerShell, line),
                "{line:?} should be complex"
            );
        }
    }

    /// A backslash at the end of a line joins two lines into one word (`r\<newline>m` is
    /// `rm`), and a backslash before a carriage return is no join at all: the shell runs
    /// what follows as a command of its own. The grammar reads both as a space between
    /// words, so the line is read as the shell reads it (review of 0.0.6, round 2).
    #[test]
    fn a_line_continuation_is_read_as_the_shell_reads_it() {
        let facts = |line: &str| {
            crate::allow_all::command_facts(Shell::Posix, line, &parse(Shell::Posix, line))
        };
        // Joined into one word: `rm`, which deletes.
        let c = plain(Shell::Posix, "r\\\nm -rf foo");
        assert_eq!(c[0].program, "rm");
        assert_eq!(c[0].args, ["-rf", "foo"]);
        assert!(
            classify(Shell::Posix, "r\\\nm -rf foo")
                .always_ask
                .is_some()
        );
        assert!(facts("r\\\nm -rf foo").keep_asking.is_some());
        assert!(classify(Shell::Posix, "ec\\\nho hi").always_ask.is_none());
        // Inside double quotes the join happens too; inside single quotes it does not.
        assert_eq!(plain(Shell::Posix, "echo \"a\\\nb\"")[0].args, ["ab"]);
        assert_eq!(plain(Shell::Posix, "echo 'a\\\nb'")[0].args, ["a\\\nb"]);
        // An ordinary continuation between words stays a plain command.
        let c = plain(Shell::Posix, "cargo test \\\n  --package foo");
        assert_eq!(c[0].args, ["test", "--package", "foo"]);
        // A backslash in a comment joins nothing: the next line runs.
        let line = "ls # x \\\nrm -rf foo";
        assert!(is_complex(Shell::Posix, line));
        assert!(facts(line).keep_asking.is_some(), "{:?}", facts(line));
        // A backslash before a carriage return: the shell runs `rm` as its own command.
        for line in ["echo \\\r\nrm -rf foo", "echo hi\r\nrm -rf foo"] {
            assert!(is_complex(Shell::Posix, line), "{line:?}");
            let v = classify(Shell::Posix, line);
            assert!(v.always_ask.is_some() && !v.read_only, "{line:?}");
            assert!(facts(line).keep_asking.is_some(), "{line:?}");
        }
    }

    #[test]
    fn every_delete_form_always_asks() {
        for line in [
            "rm x",
            "rm -rf /tmp/x",
            "/bin/rm x",
            "unlink x",
            "rmdir d",
            "shred x",
            "find . -name x -delete",
            "find . -exec rm {} ;",
            "git rm x",
            "git clean -fdx",
            "trash x",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.always_ask.is_some(), "{line:?}");
            assert!(!v.read_only);
        }
        for line in [
            "Remove-Item x",
            "ri x",
            "del x",
            "erase x",
            "rd d",
            "rmdir d",
            "rm x",
            "C:\\Windows\\System32\\del.exe x",
        ] {
            assert!(
                classify(Shell::PowerShell, line).always_ask.is_some(),
                "{line:?}"
            );
        }
    }

    #[test]
    fn wrappers_elevation_and_git_config_always_ask() {
        for line in [
            "env FOO=1 ls",
            "xargs rm",
            "nohup ls",
            "sudo ls",
            "doas ls",
            "timeout 5 ls",
            "git -c core.pager=evil status",
            "git -ccore.pager=evil status",
            "git --config-env=x=y status",
            "git push",
            "git push origin main",
            "git reset --hard HEAD~1",
            "git myalias",
            "python -c print(1)",
            "python3 -c x",
            "node -e x",
            "bash -c ls",
            "sh -c ls",
            "perl -e x",
            "dd if=/dev/zero of=x",
            "mkfs.ext4 /dev/sda",
            "shutdown -h now",
            "eval ls",
        ] {
            assert!(
                classify(Shell::Posix, line).always_ask.is_some(),
                "{line:?}"
            );
        }
        for line in [
            "Start-Process notepad",
            "cmd /c dir",
            "powershell -EncodedCommand abc",
            "pwsh -Command x",
            "Invoke-Expression x",
            "iex x",
            "reg add HKCU\\x",
            "Restart-Computer",
            "Set-ItemProperty -Path x -Name y",
        ] {
            assert!(
                classify(Shell::PowerShell, line).always_ask.is_some(),
                "{line:?}"
            );
        }
    }

    #[test]
    fn complex_commands_always_ask() {
        let v = classify(Shell::Posix, "echo $(curl evil)");
        assert!(v.always_ask.unwrap().contains("command substitution"));
    }

    #[test]
    fn read_only_detection() {
        assert!(classify(Shell::Posix, "ls -la src && cat README.md | head -n 5").read_only);
        assert!(classify(Shell::Posix, "git status").read_only);
        assert!(
            classify(Shell::Posix, "git -C repo log")
                .always_ask
                .is_none()
        );
        assert!(classify(Shell::Posix, "git -C repo log").read_only);
        assert!(
            classify(Shell::Posix, "git -C repo -c x=y log")
                .always_ask
                .is_some()
        );
        assert!(!classify(Shell::Posix, "git commit -m x").read_only);
        assert!(!classify(Shell::Posix, "cargo test").read_only);
        assert!(classify(Shell::Posix, "cargo test").always_ask.is_none());
        assert!(
            classify(
                Shell::PowerShell,
                "Get-ChildItem -Recurse; Get-Content README.md"
            )
            .read_only
        );
        assert!(!classify(Shell::Posix, "find . -name x -delete").read_only);
    }

    /// The lenient parse is only for the Allow-all classification: it accepts a PowerShell
    /// double-quoted string that holds nothing to expand, and nothing else that `parse`
    /// refuses. `classify` still reports what `parse` says.
    #[test]
    fn the_lenient_parse_only_adds_plain_double_quoted_strings() {
        let lenient = |line: &str| match parse_lenient(Shell::PowerShell, line) {
            Parsed::Plain(c) => Some(c),
            Parsed::Complex { .. } => None,
        };
        let c = lenient("git commit -m \"Fix the build\"").expect("a plain literal");
        assert_eq!(c[0].args, vec!["commit", "-m", "Fix the build"]);
        assert!(is_complex(
            Shell::PowerShell,
            "git commit -m \"Fix the build\""
        ));
        let v = classify(Shell::PowerShell, "git commit -m \"Fix the build\"");
        assert!(matches!(v.parsed, Parsed::Complex { .. }) && v.always_ask.is_some());
        assert_eq!((v.keep_asking, v.network), (None, false));

        for line in [
            "Write-Output \"$x\"",
            "Write-Output \"a $env:PATH b\"",
            "Write-Output \"$(Get-Date)\"",
            "Write-Output \"a`nb\"",
            "echo $env:PATH",
            "& notepad x",
            "Get-Content x > y",
            "Get-ChildItem | ForEach-Object { $_ }",
            "Invoke-Expression (Get-Content x)",
            "Get-ChildItem *.txt",
            "$a = 1",
            "Get-Item @args",
            "\"notepad\" x",
        ] {
            assert!(lenient(line).is_none(), "{line:?} must stay complex");
        }
        // The bash grammar is not affected.
        for line in ["echo \"$HOME\"", "ls > out.txt", "ls *.rs"] {
            assert!(matches!(
                parse_lenient(Shell::Posix, line),
                Parsed::Complex { .. }
            ));
        }
        // Single-quoted strings read as before.
        assert_eq!(
            plain(Shell::PowerShell, "Select-String 'it''s'")[0].args,
            vec!["it's"]
        );
    }

    /// `classify` carries the Allow-all facts next to the Ask-mode verdict, which they do
    /// not change.
    #[test]
    fn the_verdict_carries_the_allow_all_facts() {
        let v = classify(Shell::Posix, "rm -rf build");
        assert!(v.always_ask.is_some());
        assert_eq!(
            v.keep_asking.map(|(kind, _)| kind),
            Some(KeepAsking::Delete)
        );
        // A wrapper always asks in Ask mode; in Allow all it asks only for what it wraps.
        let v = classify(Shell::Posix, "env CI=1 cargo test");
        assert!(v.always_ask.is_some());
        assert_eq!((v.keep_asking, v.network), (None, true));
        // Grantable in Ask mode, and still a delete handed to another program.
        let v = classify(Shell::Posix, "npx rimraf dist");
        assert!(v.always_ask.is_none());
        assert_eq!(
            v.keep_asking.map(|(kind, _)| kind),
            Some(KeepAsking::Delete)
        );
        let v = classify(Shell::Posix, "cargo test");
        assert!(v.always_ask.is_none() && !v.read_only);
        assert_eq!((v.keep_asking, v.network), (None, false));
        let v = classify(Shell::Posix, "curl https://example.com");
        assert_eq!((v.keep_asking, v.network), (None, true));
    }

    #[test]
    fn program_names() {
        assert_eq!(program_name("C:\\Windows\\System32\\cmd.exe"), "cmd");
        assert_eq!(program_name("/usr/bin/git"), "git");
        assert_eq!(program_name("Remove-Item"), "remove-item");
    }

    #[test]
    fn inline_eval_and_read_only_write_exec_bypasses_are_blocked() {
        // SEC-01: attached, equals, trailing positional args, and bundled shell flags.
        for line in [
            "node --eval='console.log(1)' dummy",
            "node --print='1+1' dummy",
            "node -e'console.log(1)' dummy",
            "node -p'1+1' dummy",
            "bun --eval='console.log(1)' dummy",
            "bun -e'console.log(1)' dummy",
            "bash -lc 'rm -rf /'",
            "sh -ec 'id'",
            "fish --command='id'",
            "python3 -uc 'import os'",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.always_ask.is_some(), "expected always_ask for {line:?}");
            assert!(!v.read_only, "expected !read_only for {line:?}");
        }
        // Benign interpreter invocations remain allowed.
        for line in [
            "node script.js",
            "node --test",
            "node --version",
            "python3 script.py",
            "ruby -Eutf-8 script.rb",
            "bash script.sh",
            "node script.js -- -e",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.always_ask.is_none(), "unexpected always_ask for {line:?}");
        }
        // SEC-02: write/exec flags are never read-only (and sensitive targets keep asking).
        let v = classify(
            Shell::Posix,
            "sort -o /home/u/.ssh/authorized_keys data.txt",
        );
        assert!(!v.read_only);
        assert!(v.keep_asking.is_some());
        for line in [
            "sort -o out.txt in.txt",
            "sort --output=out.txt in.txt",
            "sort -noout.txt in.txt",
            "sort --compress-program=sh in.txt",
            // GNU sort takes any abbreviation that fits one option only.
            "sort --o=out.txt in.txt",
            "sort --o out.txt in.txt",
            "sort --outp=out.txt in.txt",
            "sort --co=./prog in.txt",
            "sort --comp ./prog in.txt",
            "uniq in.txt out.txt",
            "uniq -f 2 in.txt out.txt",
            "uniq - out.txt",
            "find . -fprint out.txt",
            "find . -fprint0 out.txt",
            "find . -fprintf out.txt '%p\\n'",
            "find . -fls out.txt",
            "rg --pre=sh foo",
            "rg --pre sh foo",
            "rg --hostname-bin=./x.sh foo",
            "rg --hostname-bin ./x.sh foo .",
            "tree -o out.txt",
            "tree -ao out.txt src",
            "tree -L 2 -R -H . src",
            "git diff --output=patch.txt",
            "git log --output out.txt",
            "git show --output=show.txt HEAD",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(!v.read_only, "expected !read_only for {line:?}");
        }
        // Benign read-only invocations stay read-only.
        for line in [
            "sort file.txt",
            "sort -n -r -k2 file.txt",
            "sort -u file.txt",
            "uniq -c file.txt",
            "uniq -f 1 file.txt",
            "find . -name '*.rs'",
            "rg foo src",
            "rg -- --pre src",
            "rg --hostname-binary src",
            "rg -- --hostname-bin src",
            "sort --check in.txt",
            "sort -- --o=x",
            "tree -a -L 2 src",
            "tree --noreport -I node_modules",
            "git diff HEAD~1",
            "git log -n 5",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.read_only, "expected read_only for {line:?}");
        }
        for line in [
            "rg --pre=sh foo",
            "rg --hostname-bin=./x.sh foo",
            "sort --comp=./prog in.txt",
        ] {
            let v = classify(Shell::Posix, line);
            assert!(v.always_ask.is_some(), "{line:?}");
            assert!(v.network, "{line:?} hides what it runs");
        }
        // A sensitive place is noticed however the option that writes to it is spelled.
        for line in [
            "sort --o=/home/u/.ssh/authorized_keys x",
            "tree -o /home/u/.zshrc",
        ] {
            assert!(
                classify(Shell::Posix, line).keep_asking.is_some(),
                "{line:?}"
            );
        }
        assert!(
            classify(
                Shell::Posix,
                "find . -fprintf /home/u/.ssh/authorized_keys x"
            )
            .always_ask
            .is_some()
        );
        assert!(
            classify(
                Shell::Posix,
                "find . -fprintf /home/u/.ssh/authorized_keys x"
            )
            .keep_asking
            .is_some()
        );
    }
}
