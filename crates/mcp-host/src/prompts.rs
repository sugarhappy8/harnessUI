//! External MCP server prompts and text resources (0.6.5 C5.4a).
//!
//! Only external servers that explicitly declared `prompts` or `resources` capabilities are
//! queried; built-in servers are never asked. Every text string returned is stripped of
//! disallowed control and invisible formatting characters and capped in size before anything
//! above the host sees it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use rmcp::model::{
    ContentBlock, GetPromptRequestParams, GetPromptResponse, PaginatedRequestParams,
    ReadResourceRequestParams, ReadResourceResponse, ResourceContents, Role,
};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;
use tracing::warn;

use crate::connection::{Connection, describe_service_error};
use crate::error::HostError;
use crate::host::Host;

/// Timeout applied to each MCP prompt/resource request.
pub const PROMPT_CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Maximum pagination rounds when listing prompts or resources from one server.
pub const MAX_LIST_PAGES: usize = 3;
/// Maximum prompts or resources kept per server.
pub const MAX_ITEMS_PER_SERVER: usize = 200;
/// Maximum UTF-8 byte length of a previewed prompt or resource text.
pub const MAX_PREVIEW_BYTES: usize = 64 * 1024;
/// Maximum character length of cleaned names and titles in listings.
pub const MAX_LIST_NAME_CHARS: usize = 200;
/// Maximum character length of cleaned descriptions in listings.
pub const MAX_LIST_DESCRIPTION_CHARS: usize = 500;
/// Maximum number of arguments accepted for `prompts/get`.
pub const MAX_PROMPT_ARGS: usize = 20;
/// Maximum characters per argument value in `prompts/get`.
pub const MAX_PROMPT_ARG_CHARS: usize = 4_000;

/// One argument accepted by an external MCP server's prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptArg {
    /// Argument name expected by the server.
    pub name: String,
    /// Cleaned, capped human description, if the server gave one.
    pub description: Option<String>,
    /// Whether the server marks this argument required.
    pub required: bool,
}

/// One prompt offered by a running external MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPrompt {
    /// Name of the external server offering this prompt.
    pub server: String,
    /// Prompt identifier used in `prompts/get`.
    pub name: String,
    /// Optional human title, cleaned and capped.
    pub title: Option<String>,
    /// Optional human description, cleaned and capped.
    pub description: Option<String>,
    /// Declared prompt arguments.
    pub arguments: Vec<McpPromptArg>,
}

/// Cleaned, bounded text returned by `prompts/get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpPromptResult {
    /// Name of the external server.
    pub server: String,
    /// Prompt name that was retrieved.
    pub name: String,
    /// Optional description returned alongside the messages, cleaned and capped.
    pub description: Option<String>,
    /// Rendered plain text of the prompt's messages, cleaned and capped at [`MAX_PREVIEW_BYTES`].
    pub text: String,
    /// True if `text` was cut at [`MAX_PREVIEW_BYTES`].
    pub truncated: bool,
}

/// One text-capable resource listed by a running external MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResource {
    /// Name of the external server offering this resource.
    pub server: String,
    /// Resource URI used in `resources/read`.
    pub uri: String,
    /// Resource name, cleaned and capped.
    pub name: String,
    /// Optional human title, cleaned and capped.
    pub title: Option<String>,
    /// Optional human description, cleaned and capped.
    pub description: Option<String>,
    /// Optional MIME type reported by the server, cleaned and capped.
    pub mime_type: Option<String>,
}

/// Cleaned, bounded text returned by `resources/read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpResourceResult {
    /// Name of the external server.
    pub server: String,
    /// Resource URI that was read.
    pub uri: String,
    /// Plain text content, cleaned and capped at [`MAX_PREVIEW_BYTES`].
    pub text: String,
    /// True if `text` was cut at [`MAX_PREVIEW_BYTES`].
    pub truncated: bool,
}

fn is_forbidden_char(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || matches!(
            c as u32,
            0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0xFEFF
        )
}

/// Removes disallowed control characters and invisible formatting characters while keeping
/// newlines (`\n`) and tabs (`\t`). Normalises `\r\n` to `\n`.
pub fn clean_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n");
    normalized
        .chars()
        .filter(|&c| !is_forbidden_char(c))
        .collect()
}

/// Cleans a single-line listing label/description and caps it to `max_chars` Unicode scalar
/// values.
pub fn clean_meta(raw: &str, max_chars: usize) -> String {
    clean_text(raw)
        .chars()
        .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
        .take(max_chars)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Truncates `text` to at most `max_bytes` UTF-8 bytes on a character boundary, returning
/// `(text, truncated)`.
pub fn truncate_bytes(text: String, max_bytes: usize) -> (String, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text;
    out.truncate(end);
    (out, true)
}

async fn list_server_prompts(server: String, conn: Arc<Connection>) -> Vec<McpPrompt> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_LIST_PAGES {
        let params = PaginatedRequestParams::default().with_cursor(cursor.take());
        let page = match tokio::time::timeout(
            PROMPT_CALL_TIMEOUT,
            conn.service.list_prompts(Some(params)),
        )
        .await
        {
            Ok(Ok(page)) => page,
            Ok(Err(_)) => {
                warn!(server = %server, "MCP prompts/list failed");
                break;
            }
            Err(_) => {
                warn!(server = %server, "MCP prompts/list timed out");
                break;
            }
        };
        for prompt in page.prompts {
            if out.len() >= MAX_ITEMS_PER_SERVER {
                return out;
            }
            let raw_name = clean_meta(&prompt.name, MAX_LIST_NAME_CHARS);
            if raw_name.is_empty() {
                continue;
            }
            let title = prompt
                .title
                .as_deref()
                .map(|t| clean_meta(t, MAX_LIST_NAME_CHARS))
                .filter(|t| !t.is_empty());
            let description = prompt
                .description
                .as_deref()
                .map(|d| clean_meta(d, MAX_LIST_DESCRIPTION_CHARS))
                .filter(|d| !d.is_empty());
            let arguments = prompt
                .arguments
                .unwrap_or_default()
                .into_iter()
                .take(MAX_PROMPT_ARGS)
                .filter_map(|arg| {
                    let arg_name = clean_meta(&arg.name, MAX_LIST_NAME_CHARS);
                    if arg_name.is_empty() {
                        return None;
                    }
                    let arg_desc = arg
                        .description
                        .as_deref()
                        .map(|d| clean_meta(d, MAX_LIST_DESCRIPTION_CHARS))
                        .filter(|d| !d.is_empty());
                    Some(McpPromptArg {
                        name: arg_name,
                        description: arg_desc,
                        required: arg.required.unwrap_or(false),
                    })
                })
                .collect();
            out.push(McpPrompt {
                server: server.clone(),
                name: raw_name,
                title,
                description,
                arguments,
            });
        }
        match page.next_cursor {
            Some(next) if !next.is_empty() => cursor = Some(next),
            _ => break,
        }
    }
    out
}

async fn list_server_resources(server: String, conn: Arc<Connection>) -> Vec<McpResource> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_LIST_PAGES {
        let params = PaginatedRequestParams::default().with_cursor(cursor.take());
        let page = match tokio::time::timeout(
            PROMPT_CALL_TIMEOUT,
            conn.service.list_resources(Some(params)),
        )
        .await
        {
            Ok(Ok(page)) => page,
            Ok(Err(_)) => {
                warn!(server = %server, "MCP resources/list failed");
                break;
            }
            Err(_) => {
                warn!(server = %server, "MCP resources/list timed out");
                break;
            }
        };
        for resource in page.resources {
            if out.len() >= MAX_ITEMS_PER_SERVER {
                return out;
            }
            let uri = clean_text(&resource.uri).trim().to_owned();
            if uri.is_empty() {
                continue;
            }
            let name = clean_meta(&resource.name, MAX_LIST_NAME_CHARS);
            let title = resource
                .title
                .as_deref()
                .map(|t| clean_meta(t, MAX_LIST_NAME_CHARS))
                .filter(|t| !t.is_empty());
            let description = resource
                .description
                .as_deref()
                .map(|d| clean_meta(d, MAX_LIST_DESCRIPTION_CHARS))
                .filter(|d| !d.is_empty());
            let mime_type = resource
                .mime_type
                .as_deref()
                .map(|m| clean_meta(m, MAX_LIST_NAME_CHARS))
                .filter(|m| !m.is_empty());
            out.push(McpResource {
                server: server.clone(),
                uri,
                name: if name.is_empty() {
                    clean_meta(&resource.uri, MAX_LIST_NAME_CHARS)
                } else {
                    name
                },
                title,
                description,
                mime_type,
            });
        }
        match page.next_cursor {
            Some(next) if !next.is_empty() => cursor = Some(next),
            _ => break,
        }
    }
    out
}

fn no_answer(server: &str) -> HostError {
    HostError::Call(format!(
        "Server \"{server}\" did not answer within {} seconds.",
        PROMPT_CALL_TIMEOUT.as_secs()
    ))
}

impl Host {
    /// Lists prompts from all ready external MCP servers that declared the `prompts`
    /// capability. Slow or failing servers are omitted after [`PROMPT_CALL_TIMEOUT`].
    pub async fn prompts(&self) -> Vec<McpPrompt> {
        let externals = self.ready_externals().await;
        let mut set = JoinSet::new();
        for (idx, (server, conn)) in externals.into_iter().enumerate() {
            if !conn.has_prompts() {
                continue;
            }
            set.spawn(async move { (idx, list_server_prompts(server, conn).await) });
        }
        let mut collected: Vec<(usize, Vec<McpPrompt>)> = Vec::new();
        while let Some(res) = set.join_next().await {
            if let Ok(item) = res {
                collected.push(item);
            }
        }
        collected.sort_by_key(|(idx, _)| *idx);
        collected.into_iter().flat_map(|(_, v)| v).collect()
    }

    /// Retrieves a prompt from one external MCP server, cleaning and capping its text at
    /// [`MAX_PREVIEW_BYTES`]. Refuses built-in/unknown servers, oversized arguments, and
    /// multi-round `input_required` responses.
    pub async fn get_prompt(
        &self,
        server: &str,
        name: &str,
        args: BTreeMap<String, String>,
    ) -> Result<McpPromptResult, HostError> {
        if args.len() > MAX_PROMPT_ARGS {
            return Err(HostError::Call(format!(
                "A prompt can take at most {MAX_PROMPT_ARGS} arguments."
            )));
        }
        for (key, value) in &args {
            if value.chars().count() > MAX_PROMPT_ARG_CHARS {
                return Err(HostError::Call(format!(
                    "Argument \"{}\" is longer than {MAX_PROMPT_ARG_CHARS} characters.",
                    clean_meta(key, 60)
                )));
            }
        }
        let (mut conn, mut start) = self.external_connection(server).await?;
        if !conn.has_prompts() {
            return Err(HostError::Call(format!(
                "Server \"{server}\" does not offer prompts."
            )));
        }
        let mut params = GetPromptRequestParams::new(name);
        if !args.is_empty() {
            let mut map = serde_json::Map::with_capacity(args.len());
            for (k, v) in args {
                map.insert(k, serde_json::Value::String(v));
            }
            params = params.with_arguments(map);
        }
        let mut renewed = false;
        let response = loop {
            let answer = tokio::time::timeout(
                PROMPT_CALL_TIMEOUT,
                conn.service.get_prompt_once(params.clone()),
            )
            .await
            .map_err(|_| no_answer(server))?;
            match answer {
                Ok(response) => break response,
                Err(e) => {
                    if self.reconnect_and_resend(server, &conn, start, &e, renewed) {
                        renewed = true;
                        (conn, start) = self.external_connection(server).await?;
                        continue;
                    }
                    return Err(HostError::Call(format!(
                        "Could not read prompt from \"{server}\": {}",
                        describe_service_error(&e)
                    )));
                }
            }
        };

        let result = match response {
            GetPromptResponse::Complete(r) => r,
            GetPromptResponse::InputRequired(_) => {
                return Err(HostError::Call(
                    "This prompt asked for more input while running, which is not supported."
                        .into(),
                ));
            }
            _ => {
                return Err(HostError::Call(
                    "The server returned an unsupported prompt response.".into(),
                ));
            }
        };

        let mut parts = Vec::with_capacity(result.messages.len());
        for msg in result.messages {
            let role = match msg.role {
                Role::User => "user",
                Role::Assistant => "assistant",
            };
            let body = match msg.content {
                ContentBlock::Text(t) => clean_text(&t.text),
                ContentBlock::Image(_) => "[Image omitted: prompts attach text only]".to_owned(),
                ContentBlock::Audio(_) => "[Audio omitted: prompts attach text only]".to_owned(),
                ContentBlock::Resource(_) | ContentBlock::ResourceLink(_) => {
                    "[Embedded resource omitted: prompts attach text only]".to_owned()
                }
                _ => "[Non-text content omitted]".to_owned(),
            };
            parts.push(format!("{role}: {body}"));
        }
        let joined = parts.join("\n\n");
        let (text, truncated) = truncate_bytes(joined, MAX_PREVIEW_BYTES);
        let description = result
            .description
            .as_deref()
            .map(|d| clean_meta(d, MAX_LIST_DESCRIPTION_CHARS))
            .filter(|d| !d.is_empty());

        Ok(McpPromptResult {
            server: server.to_owned(),
            name: clean_meta(name, MAX_LIST_NAME_CHARS),
            description,
            text,
            truncated,
        })
    }

    /// Lists concrete resources (never templates) from all ready external MCP servers that
    /// declared the `resources` capability, optionally filtered by a case-insensitive query.
    pub async fn resources(&self, query: &str) -> Vec<McpResource> {
        let externals = self.ready_externals().await;
        let mut set = JoinSet::new();
        for (idx, (server, conn)) in externals.into_iter().enumerate() {
            if !conn.has_resources() {
                continue;
            }
            set.spawn(async move { (idx, list_server_resources(server, conn).await) });
        }
        let mut collected: Vec<(usize, Vec<McpResource>)> = Vec::new();
        while let Some(res) = set.join_next().await {
            if let Ok(item) = res {
                collected.push(item);
            }
        }
        collected.sort_by_key(|(idx, _)| *idx);
        let q = query.trim().to_lowercase();
        collected
            .into_iter()
            .flat_map(|(_, v)| v)
            .filter(|r| {
                if q.is_empty() {
                    return true;
                }
                r.name.to_lowercase().contains(&q)
                    || r.uri.to_lowercase().contains(&q)
                    || r.server.to_lowercase().contains(&q)
                    || r.title
                        .as_deref()
                        .is_some_and(|t| t.to_lowercase().contains(&q))
                    || r.description
                        .as_deref()
                        .is_some_and(|d| d.to_lowercase().contains(&q))
            })
            .collect()
    }

    /// Reads one text resource from an external MCP server, cleaning and capping its text at
    /// [`MAX_PREVIEW_BYTES`]. Binary/blob resources without text are refused.
    pub async fn read_resource(
        &self,
        server: &str,
        uri: &str,
    ) -> Result<McpResourceResult, HostError> {
        let (mut conn, mut start) = self.external_connection(server).await?;
        if !conn.has_resources() {
            return Err(HostError::Call(format!(
                "Server \"{server}\" does not offer resources."
            )));
        }
        let mut renewed = false;
        let response = loop {
            let answer = tokio::time::timeout(
                PROMPT_CALL_TIMEOUT,
                conn.service
                    .read_resource_once(ReadResourceRequestParams::new(uri)),
            )
            .await
            .map_err(|_| no_answer(server))?;
            match answer {
                Ok(response) => break response,
                Err(e) => {
                    if self.reconnect_and_resend(server, &conn, start, &e, renewed) {
                        renewed = true;
                        (conn, start) = self.external_connection(server).await?;
                        continue;
                    }
                    return Err(HostError::Call(format!(
                        "Could not read resource from \"{server}\": {}",
                        describe_service_error(&e)
                    )));
                }
            }
        };

        let result = match response {
            ReadResourceResponse::Complete(r) => r,
            ReadResourceResponse::InputRequired(_) => {
                return Err(HostError::Call(
                    "This resource asked for more input while reading, which is not supported."
                        .into(),
                ));
            }
            _ => {
                return Err(HostError::Call(
                    "The server returned an unsupported resource response.".into(),
                ));
            }
        };

        let mut text_parts = Vec::new();
        for content in result.contents {
            if let ResourceContents::TextResourceContents { text, .. } = content {
                text_parts.push(clean_text(&text));
            }
        }
        if text_parts.is_empty() {
            return Err(HostError::Call(
                "That resource is not text and cannot be attached.".into(),
            ));
        }
        let joined = text_parts.join("\n\n");
        let (text, truncated) = truncate_bytes(joined, MAX_PREVIEW_BYTES);
        Ok(McpResourceResult {
            server: server.to_owned(),
            uri: uri.to_owned(),
            text,
            truncated,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invisible_and_control_characters_are_removed() {
        let dirty = "hello\x00\x07\u{200B}\u{200F}\u{202E}\u{2060}\u{2064}\u{FEFF}\tworld\r\nline2";
        assert_eq!(clean_text(dirty), "hello\tworld\nline2");
    }

    #[test]
    fn text_over_64kb_is_cut_and_marked() {
        let big = "é".repeat(40_000); // 80,000 bytes, 2 bytes per char
        let (cut, truncated) = truncate_bytes(big, MAX_PREVIEW_BYTES);
        assert!(truncated);
        assert!(cut.len() <= MAX_PREVIEW_BYTES);
        assert!(cut.is_char_boundary(cut.len()));

        let small = "hello".to_owned();
        let (kept, not_cut) = truncate_bytes(small.clone(), MAX_PREVIEW_BYTES);
        assert!(!not_cut);
        assert_eq!(kept, small);
    }

    #[test]
    fn listing_names_and_descriptions_are_cleaned_and_capped() {
        let name = format!("bad\x01\u{202E}name\n{}", "a".repeat(300));
        let cleaned_name = clean_meta(&name, MAX_LIST_NAME_CHARS);
        assert_eq!(cleaned_name.chars().count(), MAX_LIST_NAME_CHARS);
        assert!(!cleaned_name.contains('\x01'));
        assert!(!cleaned_name.contains('\u{202E}'));
        assert!(!cleaned_name.contains('\n'));

        let desc = format!("desc\u{FEFF}\t{}", "b".repeat(700));
        let cleaned_desc = clean_meta(&desc, MAX_LIST_DESCRIPTION_CHARS);
        assert_eq!(cleaned_desc.chars().count(), MAX_LIST_DESCRIPTION_CHARS);
        assert!(!cleaned_desc.contains('\u{FEFF}'));
        assert!(!cleaned_desc.contains('\t'));
    }
}
