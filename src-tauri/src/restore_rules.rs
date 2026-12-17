//! App-level policy rules passed to [`store::restore::reconcile`] during backup restore
//! (0.6.5 C2.5g).
//!
//! Only plain UI preferences listed in [`RESTORE_KEYS`] are carried over from a backup, and
//! every `${secret:...}` placeholder (including unclosed runs) is stripped from non-identical
//! restored MCP server configs so a backup can never read a keychain entry saved on this
//! computer.

use serde_json::Value;

use crate::settings;

/// The subset of `set_setting`'s plain keys allowed to come back from a backup.
///
/// Intentionally excluded: `defaultSystemPrompt` (steers every new chat), `stepsPerTurn` and
/// `sameCallLimit` (control how far the model may go in one reply), and `renamedServers`
/// (only ever cleared).
pub const RESTORE_KEYS: &[&str] = &[
    "theme",
    settings::REMOTE_CONTEXT_LENGTH,
    settings::NOTIFICATIONS,
];

/// Whether a backup setting `(key, value_json)` may replace this computer's value.
pub fn plain_setting_ok(key: &str, value_json: &str) -> bool {
    if !RESTORE_KEYS.contains(&key) {
        return false;
    }
    let Ok(val) = serde_json::from_str::<Value>(value_json) else {
        return false;
    };
    match key {
        "theme" => matches!(val.as_str(), Some("system" | "light" | "dark")),
        settings::REMOTE_CONTEXT_LENGTH => settings::parse_remote_context(&val).is_some(),
        settings::NOTIFICATIONS => val.is_boolean(),
        _ => false,
    }
}

/// Strips every `${secret:...}` run (including unclosed `${secret:` prefixes through the end
/// of the string) from every string value inside `config_json`.
///
/// Returns `None` when the parsed config contains no `${secret:` prefix anywhere; returns
/// `Some("{}")` when `config_json` does not parse as JSON.
pub fn strip_secrets(config_json: &str) -> Option<String> {
    let Ok(mut val) = serde_json::from_str::<Value>(config_json) else {
        return Some("{}".to_owned());
    };
    let mut changed = false;
    strip_value(&mut val, &mut changed);
    if !changed {
        return None;
    }
    Some(serde_json::to_string(&val).unwrap_or_else(|_| "{}".to_owned()))
}

fn strip_value(val: &mut Value, changed: &mut bool) {
    match val {
        Value::String(s) => {
            if let Some(cleaned) = strip_str(s) {
                *s = cleaned;
                *changed = true;
            }
        }
        Value::Array(arr) => {
            for item in arr {
                strip_value(item, changed);
            }
        }
        Value::Object(map) => {
            for v in map.values_mut() {
                strip_value(v, changed);
            }
        }
        _ => {}
    }
}

fn strip_str(input: &str) -> Option<String> {
    let prefix = mcp_host::secrets::PLACEHOLDER_PREFIX;
    if !input.contains(prefix) {
        return None;
    }
    let mut current = input.to_owned();
    // Loop until fixed point so crafted nested runs like `${se${secret:a}cret:b}` cannot
    // re-form a placeholder after a single pass.
    while current.contains(prefix) {
        let mut out = String::with_capacity(current.len());
        let mut rest = current.as_str();
        while let Some(idx) = rest.find(prefix) {
            out.push_str(&rest[..idx]);
            let after = &rest[idx + prefix.len()..];
            if let Some(close) = after.find('}') {
                rest = &after[close + 1..];
            } else {
                // Unclosed placeholder: strip through end of string.
                rest = "";
                break;
            }
        }
        out.push_str(rest);
        current = out;
    }
    Some(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_restore_keys_with_good_values_pass() {
        assert!(plain_setting_ok("theme", r#""system""#));
        assert!(plain_setting_ok("theme", r#""light""#));
        assert!(plain_setting_ok("theme", r#""dark""#));
        assert!(!plain_setting_ok("theme", r#""neon""#));
        assert!(!plain_setting_ok("theme", "123"));

        assert!(plain_setting_ok(settings::REMOTE_CONTEXT_LENGTH, "16384"));
        assert!(!plain_setting_ok(settings::REMOTE_CONTEXT_LENGTH, "null"));
        assert!(!plain_setting_ok(settings::REMOTE_CONTEXT_LENGTH, "0"));
        assert!(!plain_setting_ok(
            settings::REMOTE_CONTEXT_LENGTH,
            r#""bad""#
        ));

        assert!(plain_setting_ok(settings::NOTIFICATIONS, "true"));
        assert!(plain_setting_ok(settings::NOTIFICATIONS, "false"));
        assert!(!plain_setting_ok(settings::NOTIFICATIONS, "1"));

        // Excluded policy / prompt / runtime keys always fail.
        for forbidden in [
            settings::DEFAULT_SYSTEM_PROMPT,
            settings::STEPS_PER_TURN,
            settings::SAME_CALL_LIMIT,
            crate::mcp_cmd::RENAMED_SERVERS,
            "approvalMode",
            "voicePrefs",
            "studioPrefs",
            "unknownKey",
        ] {
            assert!(
                !plain_setting_ok(forbidden, r#""anything""#),
                "forbidden key {forbidden} must not pass"
            );
            assert!(!plain_setting_ok(forbidden, "true"));
            assert!(!plain_setting_ok(forbidden, "10"));
        }
    }

    #[test]
    fn restore_keys_are_on_the_plain_list() {
        let src = include_str!("models_cmd.rs");
        let after = src
            .split_once("const ALLOWED: &[&str] = &[")
            .expect("ALLOWED list in models_cmd.rs")
            .1;
        let block = after
            .split_once("];")
            .expect("closing bracket of ALLOWED")
            .0;
        assert!(block.contains("\"theme\""));
        assert!(block.contains("settings::REMOTE_CONTEXT_LENGTH"));
        assert!(block.contains("settings::NOTIFICATIONS"));

        for excluded in [
            settings::DEFAULT_SYSTEM_PROMPT,
            settings::STEPS_PER_TURN,
            settings::SAME_CALL_LIMIT,
            crate::mcp_cmd::RENAMED_SERVERS,
        ] {
            assert!(
                !RESTORE_KEYS.contains(&excluded),
                "{excluded} must stay out of RESTORE_KEYS"
            );
        }
    }

    #[test]
    fn strip_secrets_leaves_no_placeholder_anywhere() {
        let clean_cfg = r#"{"command":"npx","args":["server"],"env":{"PORT":"8080"}}"#;
        assert_eq!(strip_secrets(clean_cfg), None);

        let dirty = serde_json::json!({
            "url": "https://api.example.com?token=${secret:other.token}",
            "headers": {
                "Authorization": "Bearer ${secret:other.auth}",
                "X-Unclosed": "prefix-${secret:other.dangling",
                "X-Nested": "${se${secret:inner}cret:outer}"
            },
            "args": ["--key", "${secret:a.b}", ["nested", "${secret:c.d}"]],
            "env": {
                "API_KEY": "${secret:e.f}"
            }
        })
        .to_string();

        let stripped = strip_secrets(&dirty).expect("dirty config must be rewritten");
        let parsed: Value = serde_json::from_str(&stripped).expect("valid json");
        fn assert_clean(v: &Value) {
            match v {
                Value::String(s) => {
                    assert!(
                        !mcp_host::secrets::has_placeholder(s),
                        "placeholder remained in {s:?}"
                    );
                    assert!(
                        !s.contains(mcp_host::secrets::PLACEHOLDER_PREFIX),
                        "prefix remained in {s:?}"
                    );
                }
                Value::Array(a) => a.iter().for_each(assert_clean),
                Value::Object(o) => o.values().for_each(assert_clean),
                _ => {}
            }
        }
        assert_clean(&parsed);
    }

    #[test]
    fn a_config_that_does_not_parse_becomes_empty() {
        assert_eq!(strip_secrets("not valid json {{{"), Some("{}".to_owned()));
    }
}
