//! Saved prompts and personas (0.6.5 C5.2).
//!
//! Stored in the `savedPrompts1` setting (never exposed through the generic `set_setting`
//! command). Validated on both save and load: malformed rows are skipped on load without
//! rewriting the setting, and tools from a stopped or still-starting server are preserved in
//! storage while omitted from the live view until the server returns.

use std::collections::HashSet;
use std::sync::Arc;

use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};

use crate::dto::ChatDto;
use crate::error::{AppError, AppResult};
use crate::mcp_cmd::ToolDto;
use crate::state::AppState;

/// Setting key storing the saved prompt list. Never added to `models_cmd::ALLOWED`.
pub const SAVED_PROMPTS_KEY: &str = "savedPrompts1";
/// Maximum saved prompts stored.
pub const MAX_SAVED_PROMPTS: usize = 100;
/// Maximum characters in a saved prompt name.
pub const MAX_NAME_CHARS: usize = 60;
/// Maximum characters in a saved prompt body.
pub const MAX_TEXT_CHARS: usize = 8_000;
/// Maximum characters in a persona's system instructions.
pub const MAX_INSTRUCTIONS_CHARS: usize = 4_000;
/// Maximum distinct `{blank}` placeholders in a saved prompt.
pub const MAX_BLANKS: usize = 5;
/// Maximum characters in one blank placeholder name.
pub const MAX_BLANK_NAME_CHARS: usize = 30;

const BAD_BRACE_MSG: &str = "An opening brace { needs a matching } with 1 to 30 letters, digits or spaces. Write {{ for a literal brace.";
const TOO_MANY_BLANKS_MSG: &str = "A saved prompt can have at most 5 blanks.";
const MODEL_GONE_MSG: &str =
    "That model is no longer available. Edit the saved prompt to pick another model.";

/// One saved prompt (or persona, when `model_ref` or `system_prompt` is set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPrompt {
    pub id: String,
    pub name: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_ref: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter_key: Option<String>,
}

/// Blank parser error codes matching `src/components/settings/blanks-cases.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlankError {
    BadBrace,
    TooManyBlanks,
}

impl BlankError {
    fn message(self) -> &'static str {
        match self {
            Self::BadBrace => BAD_BRACE_MSG,
            Self::TooManyBlanks => TOO_MANY_BLANKS_MSG,
        }
    }
}

fn is_blank_name_char(c: char) -> bool {
    c == ' ' || c.is_alphanumeric()
}

/// Extracts distinct `{name}` blanks in order of first appearance, matching `blanks.ts`.
pub fn parse_blanks(text: &str) -> Result<Vec<String>, BlankError> {
    let chars: Vec<char> = text.chars().collect();
    let mut blanks = Vec::new();
    let mut seen = HashSet::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '{' {
            if chars.get(i + 1) == Some(&'{') {
                i += 2;
                continue;
            }
            let mut end = i + 1;
            while end < chars.len() && chars[end] != '}' {
                end += 1;
            }
            if end >= chars.len() {
                return Err(BlankError::BadBrace);
            }
            let slice = &chars[i + 1..end];
            let name: String = slice.iter().collect();
            if slice.is_empty()
                || slice.len() > MAX_BLANK_NAME_CHARS
                || name.trim().is_empty()
                || !slice.iter().all(|&c| is_blank_name_char(c))
            {
                return Err(BlankError::BadBrace);
            }
            if seen.insert(name.clone()) {
                blanks.push(name);
                if blanks.len() > MAX_BLANKS {
                    return Err(BlankError::TooManyBlanks);
                }
            }
            i = end + 1;
            continue;
        }
        if ch == '}' && chars.get(i + 1) == Some(&'}') {
            i += 2;
            continue;
        }
        i += 1;
    }
    Ok(blanks)
}

fn generate_id() -> String {
    let mut bytes = [0u8; 6];
    rand::rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(3 + 12);
    out.push_str("sp_");
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn valid_id(id: &str) -> bool {
    let Some(hex) = id.strip_prefix("sp_") else {
        return false;
    };
    hex.len() == 12 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The five built-in starter prompts written on first use or on Restore starters.
fn starter_prompts() -> Vec<SavedPrompt> {
    let specs: &[(&str, &str, &str)] = &[
        (
            "summarise",
            "Summarise",
            "Summarise the main points clearly in a short bulleted list:\n\n",
        ),
        (
            "proofread",
            "Proofread",
            "Proofread the text below for grammar, clarity and tone. Keep my meaning and list the changes you made:\n\n",
        ),
        (
            "explain_simply",
            "Explain simply",
            "Explain this in plain, everyday language with a concrete example:\n\n",
        ),
        (
            "translate",
            "Translate",
            "Translate the text below into {language}, keeping the original meaning and tone:\n\n",
        ),
        (
            "review_code",
            "Review my code",
            "Review the code below for bugs, edge cases and clarity. Suggest concrete fixes:\n\n",
        ),
    ];
    specs
        .iter()
        .map(|&(key, name, text)| SavedPrompt {
            id: generate_id(),
            name: name.to_owned(),
            text: text.to_owned(),
            model_ref: None,
            system_prompt: None,
            tools: None,
            starter_key: Some(key.to_owned()),
        })
        .collect()
}

fn clean_prompt_fields(prompt: &SavedPrompt) -> Result<SavedPrompt, AppError> {
    let name = prompt.name.trim().to_owned();
    let name_len = name.chars().count();
    if name_len == 0 || name_len > MAX_NAME_CHARS {
        return Err(AppError::bad_request(format!(
            "A saved prompt name must be between 1 and {MAX_NAME_CHARS} characters."
        )));
    }
    let text_len = prompt.text.chars().count();
    if prompt.text.trim().is_empty() || text_len > MAX_TEXT_CHARS {
        return Err(AppError::bad_request(format!(
            "A saved prompt text must be between 1 and {MAX_TEXT_CHARS} characters."
        )));
    }
    parse_blanks(&prompt.text).map_err(|e| AppError::bad_request(e.message()))?;

    let system_prompt = match prompt.system_prompt.as_deref() {
        Some(s) if !s.trim().is_empty() => {
            if s.chars().count() > MAX_INSTRUCTIONS_CHARS {
                return Err(AppError::bad_request(format!(
                    "Instructions can have at most {MAX_INSTRUCTIONS_CHARS} characters."
                )));
            }
            Some(s.to_owned())
        }
        _ => None,
    };

    let model_ref = prompt
        .model_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let tools = prompt.tools.as_ref().map(|list| {
        let mut seen = HashSet::new();
        list.iter()
            .filter(|t| seen.insert((*t).clone()))
            .cloned()
            .collect::<Vec<_>>()
    });

    Ok(SavedPrompt {
        id: prompt.id.clone(),
        name,
        text: prompt.text.clone(),
        model_ref,
        system_prompt,
        tools,
        starter_key: prompt.starter_key.clone(),
    })
}

/// Reads the raw stored entries from `savedPrompts1` without writing anything back.
/// Returns `Ok(None)` when the setting has never been written (first use).
async fn read_raw(store: &store::Store) -> AppResult<Option<Vec<SavedPrompt>>> {
    let Some(val) = store.get_setting::<Value>(SAVED_PROMPTS_KEY).await? else {
        return Ok(None);
    };
    let Some(arr) = val.as_array() else {
        tracing::warn!("savedPrompts1 setting is not an array; ignoring malformed value");
        return Ok(Some(Vec::new()));
    };
    let mut out = Vec::with_capacity(arr.len().min(MAX_SAVED_PROMPTS));
    let mut seen_ids = HashSet::new();
    let mut seen_names = HashSet::new();
    for (idx, item) in arr.iter().enumerate() {
        if out.len() >= MAX_SAVED_PROMPTS {
            break;
        }
        let parsed: SavedPrompt = match serde_json::from_value(item.clone()) {
            Ok(p) => p,
            Err(_) => {
                tracing::warn!(index = idx, "skipping malformed saved prompt entry");
                continue;
            }
        };
        if !valid_id(&parsed.id) || !seen_ids.insert(parsed.id.clone()) {
            tracing::warn!(
                index = idx,
                "skipping saved prompt with invalid or duplicate id"
            );
            continue;
        }
        let Ok(cleaned) = clean_prompt_fields(&parsed) else {
            tracing::warn!(index = idx, "skipping saved prompt that failed validation");
            continue;
        };
        let lower = cleaned.name.to_lowercase();
        if !seen_names.insert(lower) {
            tracing::warn!(index = idx, "skipping saved prompt with duplicate name");
            continue;
        }
        out.push(cleaned);
    }
    Ok(Some(out))
}

/// Ensures the setting is initialized (writes the 5 starters only when the key is absent).
async fn load_or_seed_stored(store: &store::Store) -> AppResult<Vec<SavedPrompt>> {
    match read_raw(store).await? {
        Some(list) => Ok(list),
        None => {
            let starters = starter_prompts();
            store.set_setting(SAVED_PROMPTS_KEY, &starters).await?;
            Ok(starters)
        }
    }
}

/// Filters a prompt's tool names to those currently offered by the app for UI display
/// without modifying the stored list.
fn filter_view_tools(prompts: Vec<SavedPrompt>, switches: &HashSet<String>) -> Vec<SavedPrompt> {
    prompts
        .into_iter()
        .map(|mut p| {
            if let Some(tools) = p.tools {
                let kept: Vec<String> =
                    tools.into_iter().filter(|t| switches.contains(t)).collect();
                p.tools = Some(kept);
            }
            p
        })
        .collect()
}

pub(crate) async fn list_in(
    store: &store::Store,
    host: &mcp_host::Host,
) -> AppResult<Vec<SavedPrompt>> {
    let stored = load_or_seed_stored(store).await?;
    let switches: HashSet<String> = crate::mcp_cmd::tool_switches_of(host).into_iter().collect();
    Ok(filter_view_tools(stored, &switches))
}

pub(crate) async fn save_in(
    store: &store::Store,
    host: &mcp_host::Host,
    listed_models: Option<&HashSet<String>>,
    mut input: SavedPrompt,
) -> AppResult<SavedPrompt> {
    let mut stored = load_or_seed_stored(store).await?;
    let is_new = input.id.trim().is_empty();
    if is_new {
        if stored.len() >= MAX_SAVED_PROMPTS {
            return Err(AppError::bad_request(format!(
                "You can have at most {MAX_SAVED_PROMPTS} saved prompts. Delete one first."
            )));
        }
        input.id = generate_id();
    } else if !valid_id(&input.id) {
        return Err(AppError::bad_request("That saved prompt id is not valid."));
    }

    let mut cleaned = clean_prompt_fields(&input)?;

    if let Some(ref model_ref) = cleaned.model_ref
        && let Some(listed) = listed_models
        && !listed.contains(model_ref)
    {
        return Err(AppError::bad_request(MODEL_GONE_MSG));
    }

    let existing_pos = stored.iter().position(|p| p.id == cleaned.id);
    if !is_new && existing_pos.is_none() {
        return Err(AppError::not_found("saved prompt"));
    }

    let lower = cleaned.name.to_lowercase();
    if stored
        .iter()
        .enumerate()
        .any(|(idx, p)| Some(idx) != existing_pos && p.name.to_lowercase() == lower)
    {
        return Err(AppError::bad_request(
            "A saved prompt with that name already exists.",
        ));
    }

    // Preserve tools that are offered now OR were already stored on this prompt (e.g. a
    // stopped or still-starting MCP server's tools).
    let live_switches: HashSet<String> =
        crate::mcp_cmd::tool_switches_of(host).into_iter().collect();
    let prev_tools: HashSet<String> = existing_pos
        .and_then(|idx| stored[idx].tools.as_ref())
        .map(|list| list.iter().cloned().collect())
        .unwrap_or_default();

    if let Some(tools) = cleaned.tools {
        let mut kept = Vec::new();
        for t in tools {
            if live_switches.contains(&t) || prev_tools.contains(&t) {
                kept.push(t);
            }
        }
        // Also retain previously stored stopped-server tools that were hidden from the UI
        // view when the user edited this prompt, as long as the prompt still specifies tools.
        for old in prev_tools {
            if !live_switches.contains(&old) && !kept.contains(&old) {
                kept.push(old);
            }
        }
        cleaned.tools = Some(kept);
    }

    // Replace only this prompt in the stored list; every other prompt stays untouched as stored.
    match existing_pos {
        Some(idx) => stored[idx] = cleaned.clone(),
        None => stored.push(cleaned.clone()),
    }
    store.set_setting(SAVED_PROMPTS_KEY, &stored).await?;

    let mut returned = cleaned;
    if let Some(tools) = returned.tools {
        returned.tools = Some(
            tools
                .into_iter()
                .filter(|t| live_switches.contains(t))
                .collect(),
        );
    }
    Ok(returned)
}

pub(crate) async fn delete_in(store: &store::Store, id: &str) -> AppResult<()> {
    let mut stored = load_or_seed_stored(store).await?;
    let before = stored.len();
    stored.retain(|p| p.id != id);
    if stored.len() == before {
        return Err(AppError::not_found("saved prompt"));
    }
    store.set_setting(SAVED_PROMPTS_KEY, &stored).await?;
    Ok(())
}

pub(crate) async fn restore_starters_in(
    store: &store::Store,
    host: &mcp_host::Host,
) -> AppResult<Vec<SavedPrompt>> {
    let mut stored: Vec<SavedPrompt> = read_raw(store).await?.unwrap_or_default();
    let existing_keys: HashSet<String> = stored
        .iter()
        .filter_map(|p| p.starter_key.clone())
        .collect();
    let mut existing_names: HashSet<String> =
        stored.iter().map(|p| p.name.to_lowercase()).collect();
    for starter in starter_prompts() {
        if stored.len() >= MAX_SAVED_PROMPTS {
            break;
        }
        if let Some(ref key) = starter.starter_key
            && existing_keys.contains(key)
        {
            continue;
        }
        if existing_names.contains(&starter.name.to_lowercase()) {
            continue;
        }
        existing_names.insert(starter.name.to_lowercase());
        stored.push(starter);
    }
    store.set_setting(SAVED_PROMPTS_KEY, &stored).await?;
    let switches: HashSet<String> = crate::mcp_cmd::tool_switches_of(host).into_iter().collect();
    Ok(filter_view_tools(stored, &switches))
}

/// A new chat with the prompt's model, instructions and exactly its tools. `fallback_model`, the
/// one a new chat would take now, takes the place of a model the prompt does not name.
///
/// [1.1.0 V6] It also takes the place of a model that is gone (not in `listed_models`), so the
/// chat starts all the same; the answer's model tells the window so. As in `create_chat`, the
/// fallback is not looked up, and without one the chat has no model until the person picks one.
/// The gone model itself is never taken as the fallback. When the models could not be read
/// (`None`), nothing is known to be gone and the prompt keeps its model.
pub(crate) async fn start_chat_in(
    store: &store::Store,
    host: &mcp_host::Host,
    listed_models: Option<&HashSet<String>>,
    id: &str,
    fallback_model: Option<String>,
) -> AppResult<ChatDto> {
    let stored = load_or_seed_stored(store).await?;
    let prompt = stored
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| AppError::not_found("saved prompt"))?;

    let model_ref = match prompt.model_ref {
        Some(own) if listed_models.is_none_or(|listed| listed.contains(&own)) => Some(own),
        Some(gone) => fallback_model.filter(|model| *model != gone),
        None => fallback_model,
    };
    let new = store::NewChat {
        title: "New chat".to_owned(),
        model_ref,
        system_prompt: prompt.system_prompt,
    };
    let chat_id = match prompt.tools {
        Some(tools) => crate::mcp_cmd::create_chat_with_tools_in(store, host, new, tools).await?,
        None => store.create_chat(new).await?,
    };

    let chat = store
        .get_chat(chat_id)
        .await?
        .ok_or_else(|| AppError::not_found("chat"))?;
    Ok(crate::chat::chat_dto(&chat))
}

#[tauri::command]
pub async fn list_saved_prompts(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<SavedPrompt>> {
    crate::commands::only_main_window(window.label())?;
    list_in(&state.store, &state.host).await
}

#[tauri::command]
pub async fn save_saved_prompt(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    prompt: SavedPrompt,
) -> AppResult<SavedPrompt> {
    crate::commands::only_main_window(window.label())?;
    let listed = if prompt
        .model_ref
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty())
    {
        let connect = app.try_state::<Arc<crate::connect::ConnectState>>();
        Some(crate::models_cmd::listed_model_refs(&state, connect.as_deref()).await?)
    } else {
        None
    };
    save_in(&state.store, &state.host, listed.as_ref(), prompt).await
}

#[tauri::command]
pub async fn delete_saved_prompt(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    delete_in(&state.store, &id).await
}

#[tauri::command]
pub async fn restore_starter_prompts(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<SavedPrompt>> {
    crate::commands::only_main_window(window.label())?;
    restore_starters_in(&state.store, &state.host).await
}

#[tauri::command]
pub async fn list_prompt_tools(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> AppResult<Vec<ToolDto>> {
    crate::commands::only_main_window(window.label())?;
    Ok(crate::mcp_cmd::prompt_tool_list(&state).await)
}

#[tauri::command]
pub async fn start_chat_with_prompt(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    fallback_model_ref: Option<String>,
) -> AppResult<ChatDto> {
    crate::commands::only_main_window(window.label())?;
    let connect = app.try_state::<Arc<crate::connect::ConnectState>>();
    // A new chat starts without reading this list, so a list that cannot be read stops none here.
    let listed = crate::models_cmd::listed_model_refs(&state, connect.as_deref())
        .await
        .inspect_err(|e| tracing::warn!("could not read the models for a saved prompt: {e}"))
        .ok();
    start_chat_in(
        &state.store,
        &state.host,
        listed.as_ref(),
        &id,
        fallback_model_ref.filter(|m| !m.is_empty()),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct FixtureFile {
        cases: Vec<FixtureCase>,
    }

    #[derive(Deserialize)]
    struct FixtureCase {
        name: String,
        text: String,
        ok: bool,
        #[serde(default)]
        blanks: Vec<String>,
        #[serde(default)]
        error: Option<String>,
    }

    fn test_env() -> (tempfile::TempDir, store::Store, mcp_host::Host) {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = store::Store::open_in_memory().expect("open store");
        let host = mcp_host::Host::new(mcp_host::HostOptions::default());
        let checkpoints = tools::Checkpoints::new(dir.path().join("cp"));
        let skills = Arc::new(tools::SkillsServer::new());
        host.add_builtin(Arc::new(tools::FilesServer::for_app(checkpoints)));
        host.add_builtin(skills);
        (dir, store, host)
    }

    #[test]
    fn shared_blanks_fixture_matches_rust_parser() {
        let raw = include_str!("../../src/components/settings/blanks-cases.json");
        let fixture: FixtureFile = serde_json::from_str(raw).expect("parse fixture json");
        for tc in fixture.cases {
            let res = parse_blanks(&tc.text);
            if tc.ok {
                assert_eq!(res, Ok(tc.blanks), "case: {}", tc.name);
            } else {
                let expected = match tc.error.as_deref() {
                    Some("tooManyBlanks") => BlankError::TooManyBlanks,
                    Some("badBrace") => BlankError::BadBrace,
                    other => panic!("unexpected fixture error {other:?} in {}", tc.name),
                };
                assert_eq!(res, Err(expected), "case: {}", tc.name);
            }
        }
    }

    #[tokio::test]
    async fn first_list_seeds_five_starters_and_empty_stays_empty() {
        let (_dir, store, host) = test_env();
        let first = list_in(&store, &host).await.expect("list");
        assert_eq!(first.len(), 5);
        assert!(
            first
                .iter()
                .any(|p| p.name == "Translate" && p.text.contains("{language}"))
        );

        for p in &first {
            delete_in(&store, &p.id).await.expect("delete");
        }
        let empty = list_in(&store, &host).await.expect("list empty");
        assert!(empty.is_empty());

        let restored = restore_starters_in(&store, &host).await.expect("restore");
        assert_eq!(restored.len(), 5);
    }

    #[tokio::test]
    async fn unknown_tools_are_dropped_on_load() {
        let (_dir, store, host) = test_env();
        let bad = vec![SavedPrompt {
            id: "sp_000000000001".into(),
            name: "Custom".into(),
            text: "Hello".into(),
            model_ref: None,
            system_prompt: None,
            tools: Some(vec!["read_file".into(), "ghost_tool".into()]),
            starter_key: None,
        }];
        store
            .set_setting(SAVED_PROMPTS_KEY, &bad)
            .await
            .expect("seed");
        let loaded = list_in(&store, &host).await.expect("list");
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded[0].tools.as_deref(),
            Some(&["read_file".to_owned()][..])
        );
    }

    #[tokio::test]
    async fn a_stopped_servers_tools_stay_in_a_saved_prompt() {
        let (_dir, store, host) = test_env();
        let initial = vec![SavedPrompt {
            id: "sp_000000000001".into(),
            name: "With MCP".into(),
            text: "Check issues".into(),
            model_ref: None,
            system_prompt: None,
            tools: Some(vec!["read_file".into(), "github__list_issues".into()]),
            starter_key: None,
        }];
        store
            .set_setting(SAVED_PROMPTS_KEY, &initial)
            .await
            .expect("seed");

        let view = list_in(&store, &host).await.expect("list");
        assert_eq!(
            view[0].tools.as_deref(),
            Some(&["read_file".to_owned()][..])
        );

        let mut edited = view[0].clone();
        edited.text = "Check open issues".into();
        let saved_view = save_in(&store, &host, None, edited).await.expect("save");
        assert_eq!(
            saved_view.tools.as_deref(),
            Some(&["read_file".to_owned()][..])
        );
        let raw = read_raw(&store).await.expect("raw").expect("some");
        let stored_tools = raw[0].tools.as_ref().expect("tools");
        assert!(stored_tools.contains(&"read_file".to_owned()));
        assert!(stored_tools.contains(&"github__list_issues".to_owned()));
    }

    #[tokio::test]
    async fn saving_one_prompt_keeps_the_others_as_stored() {
        let (_dir, store, host) = test_env();
        let initial = vec![
            SavedPrompt {
                id: "sp_000000000001".into(),
                name: "First".into(),
                text: "First body".into(),
                model_ref: None,
                system_prompt: None,
                tools: Some(vec!["stopped_srv__tool".into()]),
                starter_key: None,
            },
            SavedPrompt {
                id: "sp_000000000002".into(),
                name: "Second".into(),
                text: "Second body".into(),
                model_ref: None,
                system_prompt: None,
                tools: None,
                starter_key: None,
            },
        ];
        store
            .set_setting(SAVED_PROMPTS_KEY, &initial)
            .await
            .expect("seed");

        save_in(
            &store,
            &host,
            None,
            SavedPrompt {
                id: String::new(),
                name: "Third".into(),
                text: "Third body".into(),
                model_ref: None,
                system_prompt: None,
                tools: None,
                starter_key: None,
            },
        )
        .await
        .expect("save third");

        let raw = read_raw(&store).await.expect("raw").expect("some");
        assert_eq!(raw.len(), 3);
        assert_eq!(
            raw[0].tools.as_deref(),
            Some(&["stopped_srv__tool".to_owned()][..])
        );
    }

    /// One stored persona on a model that is gone, with `tools` of its own.
    async fn store_gone_persona(store: &store::Store, tools: Option<&[&str]>) {
        let stored = vec![SavedPrompt {
            id: "sp_000000000001".into(),
            name: "Gone model".into(),
            text: "Hello".into(),
            model_ref: Some(GONE_REF.into()),
            system_prompt: Some("Be brief.".into()),
            tools: tools.map(|list| list.iter().map(|t| (*t).to_owned()).collect()),
            starter_key: None,
        }];
        store
            .set_setting(SAVED_PROMPTS_KEY, &stored)
            .await
            .expect("seed");
    }

    /// The tools `chat` chose; `None` when it follows the usual ones.
    async fn chosen_tools(store: &store::Store, chat: store::ChatId) -> Option<Vec<String>> {
        let chat = store.get_chat(chat).await.expect("get").expect("exists");
        serde_json::from_value::<crate::turns::ChatTools>(chat.tool_prefs)
            .expect("prefs")
            .enabled
    }

    const GONE_REF: &str = "local:/no/such/model.gguf";

    /// [1.1.0 V6] The chat starts all the same, on the model a new chat would take, with the
    /// persona's instructions and exactly its tools ("all tools off" too), whatever the usual ones.
    #[tokio::test]
    async fn start_chat_with_prompt_takes_the_fallback_for_a_model_the_app_does_not_list() {
        let (_dir, store, host) = test_env();
        store
            .set_setting(
                crate::mcp_cmd::DEFAULT_TOOLS,
                &vec!["list_dir".to_owned(), "read_file".to_owned()],
            )
            .await
            .expect("set default tools");
        let now = "local:/now.gguf";
        let listed = HashSet::from([now.to_owned()]);
        for (tools, expected) in [
            (None, None),
            (Some(&[][..]), Some(vec![])),
            (Some(&["read_file"][..]), Some(vec!["read_file".to_owned()])),
        ] {
            store_gone_persona(&store, tools).await;
            let chat = start_chat_in(
                &store,
                &host,
                Some(&listed),
                "sp_000000000001",
                Some(now.into()),
            )
            .await
            .expect("the chat starts");
            assert_eq!(chat.model_ref.as_deref(), Some(now), "{tools:?}");
            assert_eq!(chat.system_prompt.as_deref(), Some("Be brief."));
            assert_eq!(chosen_tools(&store, chat.id).await, expected, "{tools:?}");
        }
    }

    /// The fallback is taken as a new chat takes its model (`create_chat`): not looked up, and with
    /// none the chat has no model yet. Only the gone model itself is never taken again.
    #[tokio::test]
    async fn a_gone_models_fallback_is_taken_as_a_new_chat_takes_its_model() {
        let (_dir, store, host) = test_env();
        store_gone_persona(&store, Some(&[])).await;
        for (fallback, expected) in [
            (None, None),
            (
                Some("local:/not/listed.gguf"),
                Some("local:/not/listed.gguf"),
            ),
            (Some(GONE_REF), None),
        ] {
            let chat = start_chat_in(
                &store,
                &host,
                Some(&HashSet::new()),
                "sp_000000000001",
                fallback.map(str::to_owned),
            )
            .await
            .expect("the chat starts");
            assert_eq!(chat.model_ref.as_deref(), expected, "{fallback:?}");
            assert_eq!(chosen_tools(&store, chat.id).await, Some(vec![]));
        }
    }

    /// When the models cannot be read, none is called gone: the persona keeps its own.
    #[tokio::test]
    async fn a_persona_keeps_its_model_when_the_models_cannot_be_read() {
        let (_dir, store, host) = test_env();
        store_gone_persona(&store, Some(&[])).await;
        let chat = start_chat_in(
            &store,
            &host,
            None,
            "sp_000000000001",
            Some("local:/now.gguf".into()),
        )
        .await
        .expect("the chat starts");
        assert_eq!(chat.model_ref.as_deref(), Some(GONE_REF));
        assert_eq!(chosen_tools(&store, chat.id).await, Some(vec![]));
    }

    #[tokio::test]
    async fn start_chat_with_prompt_leaves_the_global_tool_default_alone() {
        let (_dir, store, host) = test_env();
        store
            .set_setting(crate::mcp_cmd::DEFAULT_TOOLS, &vec!["list_dir".to_owned()])
            .await
            .expect("set default tools");
        let stored = vec![SavedPrompt {
            id: "sp_000000000001".into(),
            name: "Reader".into(),
            text: "Read this".into(),
            model_ref: None,
            system_prompt: Some("Be brief.".into()),
            tools: Some(vec!["read_file".into()]),
            starter_key: None,
        }];
        store
            .set_setting(SAVED_PROMPTS_KEY, &stored)
            .await
            .expect("seed");

        let dto = start_chat_in(
            &store,
            &host,
            Some(&HashSet::new()),
            "sp_000000000001",
            None,
        )
        .await
        .expect("start chat");
        assert_eq!(dto.system_prompt.as_deref(), Some("Be brief."));

        let chat = store
            .get_chat(dto.id)
            .await
            .expect("get chat")
            .expect("exists");
        let prefs: crate::turns::ChatTools =
            serde_json::from_value(chat.tool_prefs).expect("prefs");
        assert_eq!(
            prefs.enabled.as_deref(),
            Some(&["read_file".to_owned()][..])
        );

        let default_tools: Option<Vec<String>> = store
            .get_setting(crate::mcp_cmd::DEFAULT_TOOLS)
            .await
            .expect("get default");
        assert_eq!(default_tools.as_deref(), Some(&["list_dir".to_owned()][..]));
    }

    /// A prompt without a model starts with the one the window gives; its own model wins.
    #[tokio::test]
    async fn a_prompt_without_a_model_takes_the_current_one() {
        let (_dir, store, host) = test_env();
        let prompt = |id: &str, model: Option<&str>| SavedPrompt {
            id: id.into(),
            name: id.into(),
            text: "Read this".into(),
            model_ref: model.map(str::to_owned),
            system_prompt: Some("Be brief.".into()),
            tools: None,
            starter_key: None,
        };
        store
            .set_setting(
                SAVED_PROMPTS_KEY,
                &vec![
                    prompt("sp_000000000001", None),
                    prompt("sp_000000000002", Some("local:/own.gguf")),
                ],
            )
            .await
            .expect("seed");
        let listed = HashSet::from(["local:/own.gguf".to_owned()]);
        for (id, current, expected) in [
            (
                "sp_000000000001",
                Some("local:/now.gguf"),
                Some("local:/now.gguf"),
            ),
            ("sp_000000000001", None, None),
            (
                "sp_000000000002",
                Some("local:/now.gguf"),
                Some("local:/own.gguf"),
            ),
        ] {
            let chat = start_chat_in(&store, &host, Some(&listed), id, current.map(str::to_owned))
                .await
                .expect("start chat");
            assert_eq!(chat.model_ref.as_deref(), expected, "{id} {current:?}");
        }
    }

    #[tokio::test]
    async fn start_chat_with_prompt_turns_on_only_tools_the_app_offers() {
        let (_dir, store, host) = test_env();
        let stored = vec![SavedPrompt {
            id: "sp_000000000001".into(),
            name: "Mixed".into(),
            text: "Hi".into(),
            model_ref: None,
            system_prompt: Some("Check files.".into()),
            tools: Some(vec!["read_file".into(), "made_up_tool".into()]),
            starter_key: None,
        }];
        store
            .set_setting(SAVED_PROMPTS_KEY, &stored)
            .await
            .expect("seed");

        let dto = start_chat_in(
            &store,
            &host,
            Some(&HashSet::new()),
            "sp_000000000001",
            None,
        )
        .await
        .expect("start chat");
        let chat = store
            .get_chat(dto.id)
            .await
            .expect("get chat")
            .expect("exists");
        let prefs: crate::turns::ChatTools =
            serde_json::from_value(chat.tool_prefs).expect("prefs");
        assert_eq!(
            prefs.enabled.as_deref(),
            Some(&["read_file".to_owned()][..])
        );
    }

    #[test]
    fn saved_prompt_commands_are_for_the_main_window_only() {
        assert!(crate::commands::only_main_window(crate::MAIN_WINDOW).is_ok());
        assert!(crate::commands::only_main_window(crate::OVERLAY_WINDOW).is_err());
        assert!(crate::commands::only_main_window("other").is_err());
    }

    #[test]
    fn tool_switches_lists_tools_without_a_chat_and_no_companions() {
        let (_dir, _store, host) = test_env();
        let switches = crate::mcp_cmd::tool_switches_of(&host);
        assert!(switches.contains(&"read_file".to_owned()));
        assert!(!switches.iter().any(|t| t.starts_with("tasks__")));
    }
}
