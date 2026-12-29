//! Forgiving universal parser for compact JSON actions returned by any local or remote
//! vision model (Qwen3-VL, Qwen2.5-VL, Gemma 3/4, Llama 3.2 Vision, Holo, InternVL, etc.).

use serde_json::Value;

/// Maximum micro-actions executed in a single batched model step (e.g. click + type + Enter).
pub const MAX_BATCH_ACTIONS: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub enum ParsedAction {
    Click {
        coord: Vec<f64>,
        double: bool,
        right: bool,
        modifiers: Vec<String>,
    },
    Move {
        coord: Vec<f64>,
    },
    Drag {
        from: Vec<f64>,
        to: Vec<f64>,
    },
    Scroll {
        coord: Vec<f64>,
        direction: String,
        amount: i32,
    },
    Type {
        text: String,
    },
    Key {
        keys: String,
        repeat: u32,
    },
    Wait {
        ms: u64,
    },
    Annotate {
        coord: Vec<f64>,
        label: String,
        style: String,
    },
    Done {
        message: String,
    },
    AskUser {
        question: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedStep {
    pub caption: Option<String>,
    pub confirm: bool,
    pub confirm_reason: Option<String>,
    pub actions: Vec<ParsedAction>,
}

/// Strips `<think>...</think>`, `<thinking>...</thinking>`, `<thought>...</thought>`, and
/// `<|thought|>...<|/thought|>` reasoning blocks (including unclosed trailing tags and orphan
/// prefilled closing tags) so braces inside reasoning never break JSON extraction.
fn strip_thinking(raw: &str) -> String {
    let mut s = raw.to_string();
    for (open, close) in [
        ("<think>", "</think>"),
        ("<thinking>", "</thinking>"),
        ("<thought>", "</thought>"),
        ("<|thought|>", "<|/thought|>"),
    ] {
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(start) = lower.find(open) else {
                break;
            };
            let after_open = start + open.len();
            if let Some(rel_end) = lower[after_open..].find(close) {
                let end = after_open + rel_end + close.len();
                s.replace_range(start..end, " ");
            } else {
                s.truncate(start);
                break;
            }
        }
        // Handle prefilled reasoning where only the closing tag appears in the completion.
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(close_pos) = lower.find(close) else {
                break;
            };
            let end = close_pos + close.len();
            s.replace_range(0..end, " ");
        }
    }
    s
}

/// Extracts all balanced top-level JSON objects `{ ... }` from model output, stripping thinking
/// tags, markdown code fences, and trailing commas. Recovers past stray unclosed `{` in prose.
pub fn extract_json_objects(raw: &str) -> Vec<String> {
    let no_think = strip_thinking(raw);
    let stripped = strip_fences(&no_think);
    let mut objects = Vec::new();
    let mut scan_from = 0usize;

    while scan_from < stripped.len() {
        let mut start = None;
        let mut depth = 0usize;
        let mut in_str = false;
        let mut escape = false;
        let mut progressed = false;

        for (rel_idx, ch) in stripped[scan_from..].char_indices() {
            let idx = scan_from + rel_idx;
            if start.is_none() {
                if ch == '{' {
                    start = Some(idx);
                    depth = 1;
                }
                continue;
            }
            if in_str {
                if escape {
                    escape = false;
                } else if ch == '\\' {
                    escape = true;
                } else if ch == '"' {
                    in_str = false;
                }
                continue;
            }
            match ch {
                '"' => in_str = true,
                '{' => depth += 1,
                '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0
                        && let Some(s) = start.take()
                    {
                        objects.push(remove_trailing_commas(&stripped[s..=idx]));
                        scan_from = idx + ch.len_utf8();
                        progressed = true;
                        break;
                    }
                }
                _ => {}
            }
        }

        if progressed {
            continue;
        }
        if let Some(unclosed) = start {
            // Skip past the stray unclosed '{' and keep scanning for valid JSON objects.
            scan_from = unclosed + '{'.len_utf8();
        } else {
            break;
        }
    }
    objects
}

fn strip_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix("```") {
        let body = after_open
            .find('\n')
            .map(|i| &after_open[i + 1..])
            .unwrap_or(after_open);
        if let Some(end) = body.rfind("```") {
            return body[..end].trim();
        }
        return body.trim();
    }
    trimmed
}

fn remove_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut in_str = false;
    let mut escape = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if in_str {
            out.push(ch);
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if ch == '"' {
            in_str = true;
            out.push(ch);
            i += 1;
            continue;
        }
        if ch == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn parse_num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        .filter(|n| n.is_finite())
}

fn read_coord(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<Vec<f64>> {
    for k in keys {
        if let Some(v) = obj.get(*k) {
            if let Some(arr) = v.as_array() {
                let nums: Option<Vec<f64>> = arr.iter().map(parse_num).collect();
                if let Some(nums) = nums
                    && (nums.len() == 2 || nums.len() == 4)
                {
                    return Some(nums);
                }
            } else if let Some(inner) = v.as_object() {
                if let (Some(x), Some(y)) = (
                    inner.get("x").and_then(parse_num),
                    inner.get("y").and_then(parse_num),
                ) {
                    return Some(vec![x, y]);
                }
            } else if let Some(s) = v.as_str() {
                let nums: Option<Vec<f64>> = s
                    .trim()
                    .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')')
                    .split([',', ' '])
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(|p| p.parse::<f64>().ok().filter(|n| n.is_finite()))
                    .collect();
                if let Some(nums) = nums
                    && (nums.len() == 2 || nums.len() == 4)
                {
                    return Some(nums);
                }
            }
        }
    }
    if let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
        obj.get("x1").and_then(parse_num),
        obj.get("y1").and_then(parse_num),
        obj.get("x2").and_then(parse_num),
        obj.get("y2").and_then(parse_num),
    ) {
        return Some(vec![x1, y1, x2, y2]);
    }
    if let (Some(x), Some(y)) = (
        obj.get("x").and_then(parse_num),
        obj.get("y").and_then(parse_num),
    ) {
        return Some(vec![x, y]);
    }
    None
}

fn read_str<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for k in keys {
        if let Some(s) = obj.get(*k).and_then(Value::as_str)
            && !s.trim().is_empty()
        {
            return Some(s.trim());
        }
    }
    None
}

fn parse_one_action(val: &Value) -> Option<ParsedAction> {
    let obj = val.as_object()?;
    let kind = read_str(obj, &["type", "action", "tool", "name"])?
        .to_ascii_lowercase()
        .replace('-', "_");
    match kind.as_str() {
        "click" | "left_click" | "tap" => {
            let coord = read_coord(
                obj,
                &["coord", "coordinate", "pos", "point", "box", "box_2d"],
            )?;
            let button = read_str(obj, &["button"])
                .unwrap_or("left")
                .to_ascii_lowercase();
            let clicks = obj.get("clicks").and_then(Value::as_u64).unwrap_or(1);
            let modifiers = obj
                .get("modifiers")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| s.trim().to_ascii_lowercase())
                        .collect()
                })
                .unwrap_or_default();
            Some(ParsedAction::Click {
                coord,
                double: clicks >= 2,
                right: button == "right",
                modifiers,
            })
        }
        "double_click" | "dblclick" => {
            let coord = read_coord(
                obj,
                &["coord", "coordinate", "pos", "point", "box", "box_2d"],
            )?;
            Some(ParsedAction::Click {
                coord,
                double: true,
                right: false,
                modifiers: vec![],
            })
        }
        "right_click" | "context_click" => {
            let coord = read_coord(
                obj,
                &["coord", "coordinate", "pos", "point", "box", "box_2d"],
            )?;
            Some(ParsedAction::Click {
                coord,
                double: false,
                right: true,
                modifiers: vec![],
            })
        }
        "move" | "hover" | "mouse_move" => {
            let coord = read_coord(
                obj,
                &["coord", "coordinate", "pos", "point", "box", "box_2d"],
            )?;
            Some(ParsedAction::Move { coord })
        }
        "drag" => {
            let from = read_coord(obj, &["from", "start", "from_coord"])?;
            let to = read_coord(obj, &["to", "end", "to_coord"])?;
            Some(ParsedAction::Drag { from, to })
        }
        "scroll" => {
            let coord = read_coord(
                obj,
                &["coord", "coordinate", "pos", "point", "box", "box_2d"],
            )
            .unwrap_or_else(|| vec![500.0, 500.0]);
            let direction = read_str(obj, &["direction", "dir"])
                .unwrap_or("down")
                .to_ascii_lowercase();
            let amount = obj
                .get("amount")
                .and_then(Value::as_i64)
                .unwrap_or(3)
                .clamp(1, 20) as i32;
            Some(ParsedAction::Scroll {
                coord,
                direction,
                amount,
            })
        }
        "type" | "write" | "input" => {
            let text = obj.get("text").and_then(Value::as_str)?.to_string();
            if text.is_empty() {
                return None;
            }
            Some(ParsedAction::Type { text })
        }
        "key" | "hotkey" | "press" | "shortcut" => {
            let keys = read_str(obj, &["keys", "key", "combo"])?.to_string();
            let repeat = obj
                .get("repeat")
                .and_then(Value::as_u64)
                .unwrap_or(1)
                .clamp(1, 20) as u32;
            Some(ParsedAction::Key { keys, repeat })
        }
        "wait" | "sleep" => {
            let ms = obj
                .get("ms")
                .and_then(Value::as_u64)
                .unwrap_or(400)
                .clamp(50, 3000);
            Some(ParsedAction::Wait { ms })
        }
        "annotate" | "highlight" | "point" | "guide" => {
            let coord = read_coord(
                obj,
                &["coord", "coordinate", "pos", "point", "box", "box_2d"],
            )?;
            let label = read_str(obj, &["label", "note", "text", "message"])
                .unwrap_or("Click here")
                .to_string();
            let style = read_str(obj, &["style", "kind"])
                .unwrap_or(if coord.len() == 4 { "box" } else { "ring" })
                .to_ascii_lowercase();
            Some(ParsedAction::Annotate {
                coord,
                label,
                style,
            })
        }
        "done" | "finish" | "complete" => {
            let message = read_str(obj, &["message", "text", "summary", "reason"])
                .unwrap_or("All done!")
                .to_string();
            Some(ParsedAction::Done { message })
        }
        "ask_user" | "ask" | "question" => {
            let question = read_str(obj, &["question", "message", "text"])
                .unwrap_or("Could you clarify what you'd like next?")
                .to_string();
            Some(ParsedAction::AskUser { question })
        }
        _ => None,
    }
}

/// Truncates `s` cleanly at a whitespace boundary so spoken captions never end mid-word.
pub fn truncate_words(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars).collect();
    if let Some(pos) = prefix.rfind(char::is_whitespace)
        && pos > 0
    {
        return prefix[..pos].trim_end().to_string();
    }
    prefix
}

/// Scales fractional `[0.0..=1.0]` normalized coordinates up to `0..=1000` for grid/box
/// conventions when at least one value is strictly inside `(0.0, 1.0)`.
pub fn normalize_coord_for_convention(coord: &[f64], convention: computer::Convention) -> Vec<f64> {
    if matches!(
        convention,
        computer::Convention::Grid1000
            | computer::Convention::Box1000
            | computer::Convention::Box1000Yx
    ) && !coord.is_empty()
        && coord.iter().all(|v| (0.0..=1.0).contains(v))
        && coord.iter().any(|v| *v > 0.0 && *v < 1.0)
    {
        coord.iter().map(|v| v * 1000.0).collect()
    } else {
        coord.to_vec()
    }
}

fn parse_candidate(json_text: &str) -> Result<ParsedStep, String> {
    let val: Value = serde_json::from_str(json_text)
        .map_err(|e| format!("Could not parse model action JSON: {e}"))?;
    let obj = val
        .as_object()
        .ok_or_else(|| "Model action JSON must be an object.".to_string())?;

    let caption = read_str(obj, &["caption", "status", "note"]).map(|s| truncate_words(s, 160));
    let confirm = obj.get("confirm").and_then(Value::as_bool).unwrap_or(false);
    let confirm_reason = read_str(obj, &["confirmReason", "confirm_reason", "riskReason"])
        .map(|s| truncate_words(s, 180));

    let mut actions = Vec::new();
    if let Some(arr) = obj.get("actions").and_then(Value::as_array) {
        for (idx, item) in arr.iter().take(MAX_BATCH_ACTIONS).enumerate() {
            let act = parse_one_action(item)
                .ok_or_else(|| format!("Invalid action at index {idx} in batched response."))?;
            actions.push(act);
        }
    } else if let Some(single) = obj.get("action").filter(|v| v.is_object()) {
        if let Some(act) = parse_one_action(single) {
            actions.push(act);
        }
    } else if let Some(act) = parse_one_action(&val) {
        actions.push(act);
    }

    if actions.is_empty() {
        return Err("No valid action found in the model's response.".into());
    }

    Ok(ParsedStep {
        caption,
        confirm,
        confirm_reason,
        actions,
    })
}

/// Parses a model completion into a [`ParsedStep`], checking extracted JSON candidates from last
/// to first so prose or reasoning braces earlier in the completion never shadow the real action.
pub fn parse_response(raw: &str) -> Result<ParsedStep, String> {
    let candidates = extract_json_objects(raw);
    if candidates.is_empty() {
        return Err("The model didn't return an action JSON object.".to_string());
    }
    let mut last_err = "No valid action found in the model's response.".to_string();
    for candidate in candidates.into_iter().rev() {
        match parse_candidate(&candidate) {
            Ok(step) => return Ok(step),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_batched_actions_with_trailing_comma() {
        let raw = "Sure! Here is the next step:\n```json\n{\n  \"caption\": \"Searching for flights\",\n  \"actions\": [\n    {\"type\": \"click\", \"coord\": [420, 180],},\n    {\"type\": \"type\", \"text\": \"Tokyo\"},\n    {\"type\": \"key\", \"keys\": \"Enter\"},\n  ]\n}\n```";
        let step = parse_response(raw).unwrap();
        assert_eq!(step.caption.as_deref(), Some("Searching for flights"));
        assert!(!step.confirm);
        assert_eq!(step.actions.len(), 3);
        assert!(
            matches!(&step.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![420.0, 180.0])
        );
        assert!(matches!(&step.actions[1], ParsedAction::Type { text } if text == "Tokyo"));
        assert!(matches!(&step.actions[2], ParsedAction::Key { keys, .. } if keys == "Enter"));
    }

    #[test]
    fn parses_gemma_box_2d_and_confirm_flag() {
        let raw = r#"{"caption":"Deleting draft","confirm":true,"confirmReason":"Removes the selected file","type":"click","box_2d":[100,200,140,260]}"#;
        let step = parse_response(raw).unwrap();
        assert!(step.confirm);
        assert_eq!(
            step.confirm_reason.as_deref(),
            Some("Removes the selected file")
        );
        assert!(matches!(
            &step.actions[0],
            ParsedAction::Click { coord, .. } if coord == &vec![100.0, 200.0, 140.0, 260.0]
        ));
    }

    #[test]
    fn parses_guide_annotate_and_done() {
        let raw = r#"{"caption":"Highlighting Export button","type":"annotate","coord":[810,92],"label":"Click Export here","style":"ring"}"#;
        let step = parse_response(raw).unwrap();
        assert!(matches!(
            &step.actions[0],
            ParsedAction::Annotate { coord, label, style }
                if coord == &vec![810.0, 92.0] && label == "Click Export here" && style == "ring"
        ));

        let done = parse_response(r#"{"type":"done","message":"Saved your file!"}"#).unwrap();
        assert!(
            matches!(&done.actions[0], ParsedAction::Done { message } if message == "Saved your file!")
        );
    }

    #[test]
    fn errors_cleanly_on_non_json() {
        assert!(parse_response("I am not sure what to do.").is_err());
    }

    #[test]
    fn rejects_entire_batch_when_any_action_is_invalid() {
        let bad_first = r#"{"actions":[{"type":"click","coord":[999]},{"type":"type","text":"hello"},{"type":"key","keys":"Enter"}]}"#;
        let err = parse_response(bad_first).unwrap_err();
        assert!(err.contains("index 0"), "unexpected error: {err}");

        let bad_second =
            r#"{"actions":[{"type":"click","coord":[100,200]},{"type":"unknown_tool"}]}"#;
        let err = parse_response(bad_second).unwrap_err();
        assert!(err.contains("index 1"), "unexpected error: {err}");
    }

    #[test]
    fn strips_thinking_tags_and_prefers_valid_last_json() {
        let raw = r#"<think>Maybe {"foo": "bar"} or {"type":"click","coord":[10,20]}</think>
Here is the note {not json}.
{"caption":"Real click","type":"click","coord":["450","300"]}"#;
        let step = parse_response(raw).unwrap();
        assert_eq!(step.caption.as_deref(), Some("Real click"));
        assert!(
            matches!(&step.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![450.0, 300.0])
        );
    }

    #[test]
    fn parses_top_level_xy_and_comma_coord_strings() {
        let xy = r#"{"type":"click","x":320,"y":240}"#;
        let step = parse_response(xy).unwrap();
        assert!(
            matches!(&step.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![320.0, 240.0])
        );

        let csv = r#"{"type":"click","coord":"120, 480"}"#;
        let step = parse_response(csv).unwrap();
        assert!(
            matches!(&step.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![120.0, 480.0])
        );
    }

    #[test]
    fn normalizes_fractional_zero_to_one_coords_for_grid_conventions() {
        assert_eq!(
            normalize_coord_for_convention(&[0.5, 0.25], computer::Convention::Grid1000),
            vec![500.0, 250.0]
        );
        assert_eq!(
            normalize_coord_for_convention(&[0.1, 0.2, 0.4, 0.6], computer::Convention::Box1000Yx),
            vec![100.0, 200.0, 400.0, 600.0]
        );
        // Integer pixel/grid coordinates stay untouched.
        assert_eq!(
            normalize_coord_for_convention(&[500.0, 250.0], computer::Convention::Grid1000),
            vec![500.0, 250.0]
        );
        // Pixels convention never rescales fractional coords.
        assert_eq!(
            normalize_coord_for_convention(&[0.5, 0.25], computer::Convention::Pixels),
            vec![0.5, 0.25]
        );
    }

    #[test]
    fn truncate_words_breaks_cleanly_at_whitespace() {
        assert_eq!(truncate_words("Short caption", 160), "Short caption");
        let clipped = truncate_words("Opening the settings panel carefully right now", 24);
        assert_eq!(clipped, "Opening the settings");
        assert!(!clipped.ends_with(' '));
    }

    #[test]
    fn strips_prefilled_orphan_close_think_and_thinking_blocks() {
        let orphan = r#"checking button {"type":"click","coord":[1,2]}</think>
{"type":"click","coord":[200,300]}"#;
        let step = parse_response(orphan).unwrap();
        assert!(
            matches!(&step.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![200.0, 300.0])
        );

        let thinking = r#"<thinking>draft {"type":"click","coord":[9,9]}</thinking>
{"type":"click","coord":[510,410]}"#;
        let step2 = parse_response(thinking).unwrap();
        assert!(
            matches!(&step2.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![510.0, 410.0])
        );
    }

    #[test]
    fn recovers_json_after_stray_unclosed_brace_in_prose() {
        let raw = r#"Note { prefix {"type":"click","coord":[10,20]}"#;
        let step = parse_response(raw).unwrap();
        assert!(
            matches!(&step.actions[0], ParsedAction::Click { coord, .. } if coord == &vec![10.0, 20.0])
        );
    }
}
