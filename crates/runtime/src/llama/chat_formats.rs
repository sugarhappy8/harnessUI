//! Checked built-in `--chat-template` names accepted by the pinned `llama-server` under
//! `--jinja` (0.6.5 C23).
//!
//! See `docs/dev/0.5.0/c23-chat-format.md` for why only names verified to expand cleanly
//! under `--jinja` appear in [`BUILTIN_TEMPLATES`].

/// Built-in chat format names that harnessUI offers for manual override.
///
/// Only compiled names from this list ever reach `--chat-template`; free text and file
/// paths are never passed to `llama-server`.
pub const BUILTIN_TEMPLATES: &[&str] = &["chatml"];

/// Returns `true` iff `name` is one of [`BUILTIN_TEMPLATES`].
pub fn is_builtin_template(name: &str) -> bool {
    BUILTIN_TEMPLATES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every compiled built-in template name must exist in the pinned engine's `--help` list
    /// so an engine upgrade that renames or drops a template fails loudly here.
    #[test]
    fn the_list_matches_the_pinned_help() {
        let help = include_str!("../../tests/fixtures/llama_server_help.txt");
        let after = help
            .split_once("--chat-template JINJA_TEMPLATE")
            .expect("--chat-template entry in llama_server_help.txt")
            .1;
        let list_section = after
            .split_once("list of built-in templates:")
            .expect("list of built-in templates heading")
            .1
            .split_once("(env: LLAMA_ARG_CHAT_TEMPLATE)")
            .expect("end of built-in templates list")
            .0;
        let help_names: Vec<&str> = list_section
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        assert!(!BUILTIN_TEMPLATES.is_empty());
        for &name in BUILTIN_TEMPLATES {
            assert!(
                help_names.contains(&name),
                "built-in template {name:?} is not in llama_server_help.txt"
            );
        }
    }
}
