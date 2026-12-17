//! Agent turns in the app (ARCHITECTURE.md 6.1, 8, 13.3–13.7): connects the agent loop
//! to the MCP host, the policy engine, approval cards, the store and the audit log.
//!
//! - Policy state is read-only to the loop. Grants change only when the user answers a
//!   card with "Allow for this chat" (here, in Rust), never through a tool.
//! - An approval is resolved by a random id created in Rust and sent only to the main
//!   window.
//! - Every tool call gets one audit row.
//! - `run_subagent` runs here, not in a tool server: [`AppTools`] starts a helper turn
//!   (`subagent.rs`) with this chat's tools minus that one, behind a policy gate, an
//!   approver and an audit trail built for the same chat, so a helper's calls are decided,
//!   shown and logged exactly like the turn's own.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use agent::history::{CallRecord, CallStatus, HistoryMessage, Part, ResultRecord};
use agent::turn::{
    Approval, ApprovalRequest, Approver, CallDecision, PolicyGate, ToolHost, TurnEvent, TurnSink,
};
use agent::{Role, ToolInfo};
use async_trait::async_trait;
use mcp_host::{CallContext, ChatContext, Described, ToolOutput};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager};
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

// ---- Storage format ---------------------------------------------------------------
//
// Message content is a JSON array of parts:
//   {"type":"text","text"}            {"type":"image","attachment_id"}
//   {"type":"document","attachment_id","name"}
//   {"type":"tool_calls","calls":[CallRecord]}
//   {"type":"tool_result","result":ResultRecord}

/// Stored content for an agent message (images from tool results are kept inline).
pub fn content_of(msg: &HistoryMessage) -> Value {
    let parts: Vec<Value> = msg
        .parts
        .iter()
        .map(|p| match p {
            Part::Text(t) => json!({"type": "text", "text": t}),
            Part::Image { mime, data_base64 } => {
                json!({"type": "inline_image", "mime": mime, "data": data_base64})
            }
            Part::ToolCalls(calls) => json!({"type": "tool_calls", "calls": calls}),
            Part::ToolResult(r) => json!({"type": "tool_result", "result": r}),
            Part::Attachment { name, text } => {
                json!({"type": "inline_document", "name": name, "text": text})
            }
        })
        .collect();
    Value::Array(parts)
}

/// The searchable text of a message.
pub fn search_text_of(msg: &HistoryMessage) -> String {
    msg.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text(t) => Some(t.clone()),
            Part::ToolResult(r) => Some(r.text.chars().take(2000).collect()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn role_of(r: store::Role) -> Role {
    match r {
        store::Role::System => Role::System,
        store::Role::User => Role::User,
        store::Role::Assistant => Role::Assistant,
        store::Role::Tool => Role::Tool,
    }
}

pub fn store_role(r: Role) -> store::Role {
    match r {
        Role::System => store::Role::System,
        Role::User => store::Role::User,
        Role::Assistant => store::Role::Assistant,
        Role::Tool => store::Role::Tool,
    }
}

/// Loads the chat path as agent history (attachments resolved to their data), sanitising any
/// stored `appNote` parts with `sanitizer` identically to `agent::turn::runner` (0.6.5 D3.1).
pub async fn history_of_with_sanitizer(
    state: &AppState,
    messages: &[store::Message],
    sanitizer: &agent::prompt::Sanitizer,
) -> AppResult<Vec<HistoryMessage>> {
    let mut out = Vec::new();
    for m in messages {
        let mut parts = Vec::new();
        let mut app_notes: Vec<String> = Vec::new();
        if let Some(arr) = m.content.as_array() {
            for p in arr {
                match p.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(t) = p.get("text").and_then(Value::as_str) {
                            parts.push(Part::Text(t.to_string()));
                        }
                    }
                    Some("image") => {
                        if let Some(id) = p.get("attachment_id").and_then(Value::as_i64) {
                            match crate::attachments::load_base64(state, id).await {
                                Ok((mime, data_base64)) => {
                                    parts.push(Part::Image { mime, data_base64 })
                                }
                                Err(_) => parts.push(Part::Text(
                                    "[an attached image is no longer available]".into(),
                                )),
                            }
                        }
                    }
                    Some("document") => {
                        if let Some(id) = p.get("attachment_id").and_then(Value::as_i64) {
                            let name = p
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("document")
                                .to_string();
                            let text = state
                                .store
                                .get_attachment(store::AttachmentId(id))
                                .await?
                                .and_then(|a| a.extracted_text)
                                .unwrap_or_default();
                            parts.push(Part::Attachment { name, text });
                        }
                    }
                    Some("inline_image") => {
                        let (Some(mime), Some(data)) = (
                            p.get("mime").and_then(Value::as_str),
                            p.get("data").and_then(Value::as_str),
                        ) else {
                            continue;
                        };
                        parts.push(Part::Image {
                            mime: mime.into(),
                            data_base64: data.into(),
                        });
                    }
                    Some("inline_document") => {
                        let name = p
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("document")
                            .to_string();
                        let text = p
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        parts.push(Part::Attachment { name, text });
                    }
                    Some("tool_calls") => {
                        if let Ok(calls) = serde_json::from_value::<Vec<CallRecord>>(
                            p.get("calls").cloned().unwrap_or_default(),
                        ) {
                            parts.push(Part::ToolCalls(calls));
                        }
                    }
                    Some("tool_result") => {
                        if let Ok(r) = serde_json::from_value::<ResultRecord>(
                            p.get("result").cloned().unwrap_or_default(),
                        ) {
                            parts.push(Part::ToolResult(r));
                        }
                    }
                    Some(crate::task::APP_NOTE_PART_TYPE) => {
                        if let Some(text) = p.get("text").and_then(Value::as_str)
                            && !text.trim().is_empty()
                        {
                            app_notes.push(text.to_owned());
                        }
                    }
                    _ => {}
                }
            }
        } else if let Some(t) = m.content.as_str() {
            parts.push(Part::Text(t.to_string()));
        }
        // [0.6.5 D3.1] Stored app notes appear after attachments, rendered identically to
        // `crates/agent/src/turn/runner.rs` so the request bytes stay unchanged across turns.
        if !app_notes.is_empty() {
            let rendered = app_notes
                .iter()
                .map(|note| format!("[App note] {}", sanitizer.clean(note.trim())))
                .collect::<Vec<_>>()
                .join("\n");
            parts.push(Part::Text(rendered));
        }
        // [0.0.6 pictures] a WebP picture stored by an earlier version becomes JPEG or PNG.
        crate::attachments::stored_pictures_for_model(&mut parts).await;
        out.push(HistoryMessage {
            role: role_of(m.role),
            parts,
            reasoning: m.reasoning.clone(),
            id: Some(m.id.0),
        });
    }
    Ok(out)
}

/// Loads the chat path as agent history using the generic sanitiser.
#[allow(dead_code)]
pub async fn history_of(
    state: &AppState,
    messages: &[store::Message],
) -> AppResult<Vec<HistoryMessage>> {
    history_of_with_sanitizer(state, messages, &agent::prompt::Sanitizer::generic()).await
}

// ---- Per-chat tool state ---------------------------------------------------------

/// What a chat has switched on, stored in `chats.tool_prefs`.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatTools {
    /// Tools switched on (exposed names). `None` = the defaults for a new chat.
    #[serde(default)]
    pub enabled: Option<Vec<String>>,
    /// Thinking off for this chat (when the model can think). Default on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thinking_off: bool,
    /// [0.0.4 profile] The user switched thinking on or off in this chat, so a model's
    /// tested settings (`evals::profile`) do not change it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thinking_chosen: bool,
    /// [0.6.0 C18] Per-chat thinking level (`short`, `medium`, `long`); left out when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking_level: Option<agent::ThinkingLimit>,
    /// [0.0.4 tool selection] Tools the model has been shown in this chat (`tool_select.rs`):
    /// once shown, a tool stays in the list for the chat, so the list only grows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shown: Vec<String>,
    /// [0.0.4 tool selection] Tools the model found or ran through `call_tool` since the
    /// last turn started; the next turn shows them when there is room.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<String>,
    /// [0.6.0 E4.2] Use the saved browser profile on disk for this chat instead of a
    /// memory-only browser context. Default false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub browser_keep_signins: bool,
}

/// "Allow for this chat" grants, per chat. They live in memory only: they end when the
/// app quits or the user revokes them (D12), and are never written to disk.
///
/// This is the only copy: the policy gate of a running turn reads it on every decision.
#[derive(Default)]
pub struct Grants(Mutex<HashMap<i64, BTreeSet<policy::Scope>>>);

impl Grants {
    /// One chat's grants.
    pub fn of_chat(&self, chat: i64) -> BTreeSet<policy::Scope> {
        self.0
            .lock()
            .ok()
            .and_then(|g| g.get(&chat).cloned())
            .unwrap_or_default()
    }

    /// Replaces one chat's grants.
    pub fn replace(&self, chat: i64, grants: &BTreeSet<policy::Scope>) {
        if let Ok(mut g) = self.0.lock() {
            if grants.is_empty() {
                g.remove(&chat);
            } else {
                g.insert(chat, grants.clone());
            }
        }
    }

    /// Adds grants to one chat.
    pub fn add(&self, chat: i64, scopes: Vec<policy::Scope>) {
        if scopes.is_empty() {
            return;
        }
        if let Ok(mut g) = self.0.lock() {
            g.entry(chat).or_default().extend(scopes);
        }
    }

    /// Removes every grant for one external tool, in every chat.
    pub fn revoke_external(&self, server: &str, tool: &str) {
        if let Ok(mut all) = self.0.lock() {
            for grants in all.values_mut() {
                grants.retain(|g| {
                    !matches!(g,
                        policy::Scope::ExternalExact { server: s, tool: t, .. } | policy::Scope::ExternalAny { server: s, tool: t }
                        if s == server && t == tool)
                });
            }
        }
    }
}

/// Replaces this chat's grants.
pub async fn save_grants(
    state: &AppState,
    chat: i64,
    grants: &BTreeSet<policy::Scope>,
) -> AppResult<()> {
    state.grants.replace(chat, grants);
    Ok(())
}

/// Removes every grant for one external tool, in every chat.
pub fn revoke_external_tool(state: &AppState, server: &str, tool: &str) {
    state.grants.revoke_external(server, tool);
}

// ---- Approvals ----------------------------------------------------------------------

/// Cards waiting for an answer, by the random id sent to the main window.
#[derive(Default)]
pub struct PendingApprovals(Mutex<HashMap<String, PendingCard>>);

/// A card waiting for an answer, and which buttons it offered.
pub struct PendingCard {
    tx: tokio::sync::oneshot::Sender<Approval>,
    grantable: bool,
    /// [0.6.5 E3.8b] Whether the card offered "Allow once with internet".
    needs_internet: bool,
    /// [0.0.7 P6] What the window was sent, so a window that reloads while the card waits
    /// gets it again ([`pending_approvals`]); `seq` keeps the cards in the order they came.
    dto: ApprovalDto,
    seq: usize,
}

/// [0.0.7 P6] Numbers the cards in the order they came.
static CARD_SEQ: AtomicUsize = AtomicUsize::new(0);

impl PendingCard {
    fn new(tx: tokio::sync::oneshot::Sender<Approval>, dto: ApprovalDto) -> Self {
        Self {
            tx,
            grantable: dto.card == policy::CardKind::Grantable,
            needs_internet: dto.reason == policy::AskReason::NeedsInternet,
            dto,
            seq: CARD_SEQ.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl PendingApprovals {
    /// [0.0.7 P6] The cards waiting for an answer, oldest first, as the window was sent them.
    pub fn cards(&self) -> Vec<ApprovalDto> {
        let Ok(m) = self.0.lock() else {
            return Vec::new();
        };
        let mut cards: Vec<&PendingCard> = m.values().collect();
        cards.sort_by_key(|c| c.seq);
        cards.into_iter().map(|c| c.dto.clone()).collect()
    }
}

/// [0.0.7 P6] The approval cards waiting for an answer, oldest first. A window that reloaded
/// while a card waited gets it here: the card's own event went to the window before, and
/// without it the turn waited until Stop.
#[tauri::command]
pub fn pending_approvals(
    window: tauri::WebviewWindow,
    pending: tauri::State<'_, PendingApprovals>,
) -> AppResult<Vec<ApprovalDto>> {
    crate::commands::only_main_window(window.label())?;
    Ok(pending.cards())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalDto {
    pub id: String,
    pub chat_id: i64,
    pub call_id: String,
    pub server: String,
    pub tool: String,
    pub summary: String,
    pub preview: String,
    pub card: policy::CardKind,
    pub reason: policy::AskReason,
    /// [0.0.4 allow all] Why this action asks whatever the chat's mode, for the card's
    /// reason line. `None` for an action that Allow all would let through.
    pub keep_asking: Option<policy::KeepAsking>,
}

/// Stop: every card still waiting (including ones the browser raised outside a call) is
/// answered as cancelled.
pub fn cancel_all_pending(app: &AppHandle) {
    let cards: Vec<PendingCard> = app
        .state::<PendingApprovals>()
        .0
        .lock()
        .map(|mut m| m.drain().map(|(_, c)| c).collect())
        .unwrap_or_default();
    for card in cards {
        let _ = card.tx.send(Approval::Cancelled);
    }
}

/// [0.6.5 E3.8b] Parse a decision string from the main window and downgrade answers that
/// the pending card did not offer (`allowForChat` on once-only cards, `allowInternetOnce`
/// on cards whose reason is not `needsInternet`).
fn clamp_approval_for_card(
    decision: &str,
    note: Option<String>,
    grantable: bool,
    needs_internet: bool,
) -> AppResult<Approval> {
    let approval = match decision {
        "allowOnce" => Approval::AllowOnce,
        "allowForChat" => Approval::AllowForChat,
        "allowInternetOnce" => Approval::AllowInternetOnce,
        "deny" => Approval::Deny {
            note: note.map(|n| n.chars().take(2000).collect()),
        },
        _ => return Err(AppError::bad_request("Unknown decision.")),
    };
    if approval == Approval::AllowForChat && !grantable {
        return Ok(Approval::AllowOnce);
    }
    if approval == Approval::AllowInternetOnce && !needs_internet {
        return Ok(Approval::AllowOnce);
    }
    Ok(approval)
}

/// Answers a card. Only the main window can call this, and only with an id Rust made.
#[tauri::command]
pub async fn resolve_approval(
    app: AppHandle,
    id: String,
    decision: String,
    note: Option<String>,
) -> AppResult<()> {
    // Validate decision text before removing the card so an unknown decision doesn't drop it.
    if !matches!(
        decision.as_str(),
        "allowOnce" | "allowForChat" | "allowInternetOnce" | "deny"
    ) {
        return Err(AppError::bad_request("Unknown decision."));
    }
    let pending = app.state::<PendingApprovals>();
    let card = pending.0.lock().ok().and_then(|mut m| m.remove(&id));
    match card {
        Some(card) => {
            let approval =
                clamp_approval_for_card(&decision, note, card.grantable, card.needs_internet)?;
            let _ = card.tx.send(approval);
            Ok(())
        }
        None => Err(AppError::new(
            "approval_expired",
            "That approval is no longer waiting.",
            "Nothing to do.",
            String::new(),
        )),
    }
}

/// Removes a card's pending entry and tells the window to close it, however `ask` ends.
struct CardGuard {
    app: AppHandle,
    id: String,
}

impl Drop for CardGuard {
    fn drop(&mut self) {
        if let Ok(mut m) = self.app.state::<PendingApprovals>().0.lock() {
            m.remove(&self.id);
        }
        crate::attention::approvals_changed(&self.app);
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, "approval-closed", self.id.clone());
    }
}

struct AppApprover {
    app: AppHandle,
    chat_id: i64,
    cancel: CancellationToken,
    /// Set for a helper's approver: the id of the `run_subagent` call the helper works
    /// for. Its cards say they come from a subagent and belong to that call's tool card.
    helper_of: Option<String>,
}

/// An always-ask card raised while a call is running (ARCHITECTURE.md 13.3, "Approvals
/// raised during a call"), e.g. a navigation the browser holds. Allow once / Deny only;
/// Deny, Stop and a timeout all refuse. Writes its own audit row.
pub struct DuringCall {
    pub chat_id: i64,
    pub server: String,
    pub tool: String,
    pub summary: String,
    pub preview: String,
}

pub async fn ask_during_call(
    app: &AppHandle,
    held: DuringCall,
    cancel: CancellationToken,
    timeout: std::time::Duration,
) -> bool {
    let DuringCall {
        chat_id,
        server,
        tool,
        summary,
        preview,
    } = held;
    // A navigation held while a helper works in this chat came from the helper: the card
    // and the audit row say so.
    let helper = crate::subagent::running_in(chat_id);
    let id = uuid::Uuid::new_v4().to_string();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let dto = ApprovalDto {
        id: id.clone(),
        chat_id,
        call_id: String::new(),
        server: server.clone(),
        tool: tool.clone(),
        summary: match helper {
            Some(_) => crate::subagent::card_summary(&summary),
            None => summary.clone(),
        },
        preview: preview.clone(),
        card: policy::CardKind::OnceOnly,
        reason: policy::AskReason::AlwaysAsk,
        keep_asking: None,
    };
    if let Ok(mut m) = app.state::<PendingApprovals>().0.lock() {
        m.insert(id.clone(), PendingCard::new(tx, dto.clone()));
    }
    crate::attention::approvals_changed(app);
    // [0.0.7] A main window that stepped aside for computer use comes back for the card.
    crate::computer_cmd::approval_needed(app, chat_id);
    let _ = app.emit_to(crate::MAIN_WINDOW, "approval-request", dto);
    let guard = CardGuard {
        app: app.clone(),
        id,
    };
    let answer = tokio::select! {
        r = rx => r.unwrap_or(Approval::Cancelled),
        _ = cancel.cancelled() => Approval::Cancelled,
        _ = tokio::time::sleep(timeout) => Approval::Cancelled,
    };
    drop(guard);
    let allowed = matches!(
        answer,
        Approval::AllowOnce | Approval::AllowForChat | Approval::AllowInternetOnce
    );
    let (decision, decided_by, note) = match &answer {
        Approval::AllowOnce | Approval::AllowForChat | Approval::AllowInternetOnce => {
            (store::AuditDecision::AllowOnce, "user", None)
        }
        Approval::Deny { note } => (store::AuditDecision::Denied, "user", note.clone()),
        Approval::Cancelled => (store::AuditDecision::Cancelled, "stop", None),
    };
    let state = app.state::<AppState>();
    let mut entry = store::AuditEntry {
        ts: None,
        chat_id: Some(store::ChatId(chat_id)),
        server,
        tool,
        arguments: json!({ "held": summary }),
        preview: preview.chars().take(20_000).collect(),
        risk: "alwaysAsk".into(),
        decision,
        decided_by: decided_by.into(),
        note,
        parent_audit_id: None,
        result: None,
    };
    if let Some(row) = helper {
        crate::subagent::mark_audit(&mut entry, row);
    }
    let _ = state.store.append_audit(entry).await;
    allowed
}

#[async_trait]
impl Approver for AppApprover {
    async fn ask(&self, req: ApprovalRequest) -> Approval {
        let id = uuid::Uuid::new_v4().to_string();
        let (tx, rx) = tokio::sync::oneshot::channel();
        let (call_id, summary) = match &self.helper_of {
            Some(parent_call) => (
                parent_call.clone(),
                crate::subagent::card_summary(&req.action.summary),
            ),
            None => (req.call_id.clone(), req.action.summary.clone()),
        };
        let dto = ApprovalDto {
            id: id.clone(),
            chat_id: self.chat_id,
            call_id,
            server: req.action.server.clone(),
            // [0.0.4 tool selection] A call made through `call_tool` shows the card of the
            // tool it runs: the action is that tool's, and so is the name.
            tool: crate::tool_select::finder::real_tool(&req.tool, Some(&req.action)),
            summary,
            preview: req.action.preview.clone(),
            card: req.card,
            reason: req.reason,
            keep_asking: req.action.keep_asking,
        };
        if let Ok(mut m) = self.app.state::<PendingApprovals>().0.lock() {
            m.insert(id.clone(), PendingCard::new(tx, dto.clone()));
        }
        crate::attention::approvals_changed(&self.app);
        // [0.0.7] A main window that stepped aside for computer use comes back for the card.
        crate::computer_cmd::approval_needed(&self.app, self.chat_id);
        let _ = self
            .app
            .emit_to(crate::MAIN_WINDOW, "approval-request", dto);
        // The loop may drop this future (Stop): the guard still closes the card.
        let guard = CardGuard {
            app: self.app.clone(),
            id,
        };
        let answer = tokio::select! {
            r = rx => r.unwrap_or(Approval::Cancelled),
            _ = self.cancel.cancelled() => Approval::Cancelled,
        };
        drop(guard);
        // [0.0.7] Computer input the user just allowed on its card may step aside at once.
        if matches!(
            answer,
            Approval::AllowOnce | Approval::AllowForChat | Approval::AllowInternetOnce
        ) {
            crate::computer_cmd::card_approved(self.chat_id, &req.action);
        }
        if answer == Approval::AllowForChat && req.card == policy::CardKind::Grantable {
            let scopes = match &req.action.scope {
                policy::Scope::Commands { parts } => parts.clone(),
                s => vec![s.clone()],
            };
            // Added under the lock, so a "Forget" at the same moment is not undone. The
            // policy gate reads the app state, so this applies to the turn's next call.
            self.app
                .state::<AppState>()
                .grants
                .add(self.chat_id, scopes);
        }
        answer
    }
}

/// The policy gate of one turn. It reads the chat's grants from the app state on every
/// decision and keeps no copy, so a grant given during the turn applies to its next call,
/// and "Forget everything I allowed in this chat" or a revoked tool apply at once, also in
/// a turn that is already running (D12).
struct AppPolicy {
    grants: Arc<Grants>,
    chat_id: i64,
    ready: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    /// What the turn's other pieces need to know about its calls (see [`TurnShared`]).
    shared: Arc<TurnShared>,
}

impl AppPolicy {
    fn for_chat(
        grants: Arc<Grants>,
        chat_id: i64,
        ready: Arc<dyn Fn(&str) -> bool + Send + Sync>,
    ) -> Self {
        Self {
            grants,
            chat_id,
            ready,
            shared: Arc::default(),
        }
    }

    fn sharing(mut self, shared: Arc<TurnShared>) -> Self {
        self.shared = shared;
        self
    }
}

/// What the pieces of one turn (policy gate, tool host, sink) tell each other. Calls run
/// one at a time, so "the current call" is well defined.
#[derive(Default)]
struct TurnShared {
    /// Untrusted content has entered the turn (D9), as the loop last told the policy gate.
    untrusted: AtomicBool,
    /// The `run_subagent` call being decided was recovered from text (8.3).
    subagent_recovered: AtomicBool,
    /// The id of the call being processed.
    current_call: Mutex<String>,
    /// The audit row already written for the running `run_subagent` call, by call id. Its
    /// result is filled in when the call finishes (instead of a second row).
    open_audit: Mutex<Option<(String, store::AuditId)>>,
}

impl TurnShared {
    fn current_call(&self) -> String {
        self.current_call
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default()
    }

    /// What a helper started now inherits from the turn.
    fn inherited(&self) -> crate::subagent::Inherited {
        crate::subagent::Inherited {
            untrusted: self.untrusted.load(Ordering::Relaxed),
            recovered: self.subagent_recovered.load(Ordering::Relaxed),
        }
    }

    /// The audit row opened for `call_id`, if any. Taken once.
    fn take_open_audit(&self, call_id: &str) -> Option<store::AuditId> {
        let mut open = self.open_audit.lock().ok()?;
        match open.take() {
            Some((id, row)) if id == call_id => Some(row),
            other => {
                *open = other;
                None
            }
        }
    }
}

impl PolicyGate for AppPolicy {
    fn decide(
        &self,
        tool: &str,
        action: &policy::Action,
        recovered: bool,
        untrusted_in_turn: bool,
    ) -> policy::Decision {
        // A helper started by this turn starts where the turn is: with untrusted content
        // already read, and from a call written as text, its actions ask as the turn's
        // own would (D9, 8.3).
        if untrusted_in_turn {
            self.shared.untrusted.store(true, Ordering::Relaxed);
        }
        if crate::subagent::is_action(action) {
            self.shared
                .subagent_recovered
                .store(recovered, Ordering::Relaxed);
        }
        // The chat's approval mode goes into the turn context here (Allow all, 0.0.4; Full
        // access, 0.0.5).
        let mode = crate::approvals::for_decision(self.chat_id, untrusted_in_turn);
        let turn = policy::TurnContext {
            // Only enabled tools are offered; a call to anything else never gets here.
            tool_enabled: true,
            server_ready: (self.ready)(tool),
            recovered_from_text: recovered,
            untrusted_in_turn,
            // Read on every decision, like the grants below: a switch of the chat's mode
            // reaches a turn that is already running, and a helper's gate (built for the
            // same chat) is in the same mode.
            allow_all: mode == crate::approvals::ApprovalMode::AllowAll,
            full_access: mode == crate::approvals::ApprovalMode::FullAccess,
        };
        let grants = self.grants.of_chat(self.chat_id);
        policy::evaluate(action, &turn, &grants)
    }
}

// ---- Tool host ---------------------------------------------------------------------

struct AppTools {
    host: mcp_host::Host,
    enabled: Vec<mcp_host::RegisteredTool>,
    chat: ChatContext,
    result_cap: Arc<AtomicUsize>,
    prefs: HashMap<String, mcp_host::ToolPrefs>,
    progress: Option<mcp_host::ProgressFn>,
    /// What `run_subagent` needs to start a helper. `None` in a helper's own tool host: a
    /// helper cannot start another.
    helper: Option<HelperSetup>,
    /// The app, for the hooks that store or track what a call did.
    app: AppHandle,
    /// Tools that are on in the chat but not shown to the model this turn (adaptive tool
    /// selection, `tool_select.rs`): `find_tools` lists them and `call_tool` runs them.
    hidden: Vec<mcp_host::RegisteredTool>,
    /// Shared with the policy gate and the sink: the id of the call in progress.
    shared: Arc<TurnShared>,
    /// 0.4.0 A6: true in the chat's own tool host, whose calls the Kill button can end one by
    /// one. A helper's call ids come from its own model and can collide, so it is false there.
    killable: bool,
    /// [0.0.5 full access] What the tools reach while the chat is in Full access
    /// (`approvals::whole_computer`), worked out the first time it is needed in the turn:
    /// looking at every drive is not free, and a chat that is not in Full access never does.
    whole_computer: Arc<std::sync::OnceLock<Vec<String>>>,
    /// The home folder, for `whole_computer`.
    home: Option<std::path::PathBuf>,
}

/// What a helper takes over from the turn that starts it (see `subagent.rs`).
struct HelperSetup {
    app: AppHandle,
    client: agent::OpenAiClient,
    sanitizer: agent::Sanitizer,
    /// The turn's input without its history: system prompt, preamble, skills, model
    /// capabilities and request template.
    input: agent::turn::TurnInput,
    channel: Channel<TurnStreamEvent>,
    persist: tokio::sync::mpsc::UnboundedSender<Persist>,
    grants: Arc<Grants>,
    shared: Arc<TurnShared>,
}

impl AppTools {
    /// Runs one `run_subagent` call: a helper turn in the same chat, with the chat's
    /// tools minus this one, behind the same policy gate, grants, approval cards and
    /// audit log. `cancel` is the call's token, so Stop ends the helper and whatever it
    /// is running.
    async fn run_subagent(
        &self,
        setup: &HelperSetup,
        args: &Map<String, Value>,
        action: &policy::Action,
        cancel: CancellationToken,
    ) -> ToolOutput {
        let state = setup.app.state::<AppState>();
        let chat_id = self.chat.chat_id;
        let call_id = setup.shared.current_call();
        // The call's audit row is written before the helper starts, so the rows of the
        // helper's own calls can point at it; its result is filled in when it finishes.
        let row = state
            .store
            .append_audit(store::AuditEntry {
                ts: None,
                chat_id: Some(store::ChatId(chat_id)),
                server: action.server.clone(),
                tool: action.tool.clone(),
                arguments: Value::Object(args.clone()),
                preview: action.preview.chars().take(20_000).collect(),
                risk: format!("{:?}", action.risk).to_lowercase(),
                decision: store::AuditDecision::AllowedWithoutPrompt,
                decided_by: "policy".into(),
                note: None,
                parent_audit_id: None,
                result: None,
            })
            .await;
        let row = match row {
            Ok(row) => {
                if let Ok(mut open) = setup.shared.open_audit.lock() {
                    *open = Some((call_id.clone(), row));
                }
                Some(row)
            }
            Err(e) => {
                tracing::error!("could not write the audit log: {e}");
                None
            }
        };
        let _running = crate::subagent::enter(chat_id, row);

        // The helper's own budget sets its per-result cap; the turn's stays as it is.
        let result_cap = Arc::new(AtomicUsize::new(self.result_cap.load(Ordering::Relaxed)));
        let tools = AppTools {
            host: self.host.clone(),
            enabled: self
                .enabled
                .iter()
                .filter(|t| crate::subagent::offered_to_helper(t))
                .cloned()
                .collect(),
            chat: self.chat.clone(),
            result_cap: result_cap.clone(),
            prefs: self.prefs.clone(),
            // The card shows one short line per call of the helper, not each tool's output.
            progress: None,
            helper: None,
            app: setup.app.clone(),
            hidden: self
                .hidden
                .iter()
                .filter(|t| crate::subagent::offered_to_helper(t))
                .cloned()
                .collect(),
            shared: Arc::default(),
            whole_computer: self.whole_computer.clone(),
            home: self.home.clone(),
            killable: false,
        };
        let ready_host = self.host.clone();
        let policy = AppPolicy::for_chat(
            setup.grants.clone(),
            chat_id,
            Arc::new(move |tool: &str| ready_host.tool_ready(tool)),
        );
        let approver = AppApprover {
            app: setup.app.clone(),
            chat_id,
            cancel: cancel.clone(),
            helper_of: Some(call_id.clone()),
        };
        let mut input = setup.input.clone();
        // Skills loaded in the chat so far, also during this turn: `load_skill` answers
        // "already loaded" for them, so their text must be in the helper's system message.
        input.loaded_skills = state
            .skills
            .loaded_in(chat_id)
            .into_iter()
            .map(|s| agent::prompt::LoadedSkill {
                name: s.name.clone(),
                text: s.body.clone(),
            })
            .collect();
        let channel = setup.channel.clone();
        let persist = setup.persist.clone();
        let helper = crate::subagent::Helper {
            chat_id,
            client: setup.client.clone(),
            sanitizer: setup.sanitizer.clone(),
            tools: Arc::new(tools),
            policy: Arc::new(policy),
            approver: Arc::new(approver),
            input,
            inherited: setup.shared.inherited(),
            progress: Arc::new(move |text: String| {
                let _ = channel.send(TurnStreamEvent::ToolProgress {
                    call_id: call_id.clone(),
                    text: text.chars().take(4000).collect(),
                });
            }),
            audit: Arc::new(move |entry: store::AuditEntry| {
                let _ = persist.send(Persist::Audit(Box::new(entry)));
            }),
            parent_audit: row,
            result_cap,
        };
        crate::subagent::run(helper, args, cancel).await
    }

    /// The chat's tool context for a call made now. [0.0.5 full access] In Full access the
    /// tools reach the whole computer; the mode is read for every call, so switching it off
    /// narrows the folders again at once, in a turn that is running too.
    fn chat_now(&self) -> ChatContext {
        let mut chat = self.chat.clone();
        chat.result_cap_tokens = self.result_cap.load(Ordering::Relaxed);
        if crate::approvals::modes().full_access(chat.chat_id) {
            let whole = self
                .whole_computer
                .get_or_init(|| crate::approvals::whole_computer(self.home.as_deref()));
            crate::approvals::widen(&mut chat, whole);
        }
        chat
    }

    /// [0.0.4 tool selection] This turn's tools as `find_tools` and `call_tool` see them:
    /// what the model has in its list, and what is on in the chat but kept back.
    fn routing(&self) -> crate::tool_select::finder::Routing<'_> {
        crate::tool_select::finder::Routing {
            host: &self.host,
            shown: &self.enabled,
            hidden: &self.hidden,
        }
    }
}

/// 0.4.0 A6: whether the tool the model calls `name` belongs to a built-in server.
fn is_builtin_tool(
    enabled: &[mcp_host::RegisteredTool],
    builtin_servers: &std::collections::BTreeSet<String>,
    name: &str,
) -> bool {
    enabled
        .iter()
        .find(|t| t.exposed == name)
        .is_some_and(|t| builtin_servers.contains(&t.server))
}

#[async_trait]
impl ToolHost for AppTools {
    fn tools(&self) -> Vec<ToolInfo> {
        tool_infos(&self.enabled)
    }
    fn kept_back(&self) -> Vec<ToolInfo> {
        // [0.0.7] Only checked by the loop, for the tool list (`ToolHost::kept_back`).
        tool_infos(&self.hidden)
    }
    fn validate(&self, name: &str, args: &Value) -> Result<(), Vec<String>> {
        // [0.0.4 tool selection] A `call_tool` call is checked as the tool it names, against
        // that tool's own schema; every other call exactly as before.
        self.routing().validate(name, args)
    }
    fn llama_schema(&self, name: &str) -> Option<Value> {
        self.host.llama_schema(name)
    }
    fn is_builtin(&self, name: &str) -> bool {
        // 0.4.0 A6: `find_tools`, `call_tool` and `run_subagent` are tools of built-in servers
        // too, so a request made again with the built-in tools only keeps them.
        is_builtin_tool(
            &self.enabled,
            &crate::tool_catalog::builtin_servers(&self.host),
            name,
        )
    }
    async fn describe(&self, name: &str, args: &Map<String, Value>) -> Described {
        let chat = self.chat_now();
        // [0.0.4 tool selection] A `call_tool` call is described as the tool it names, by
        // that tool's own describer and with the user's switches for that tool, so the
        // gate, the approval card and the audit row see the real action. Every other call
        // is described exactly as before.
        self.routing()
            .describe(name, args, &chat, &self.prefs)
            .await
    }
    async fn execute(
        &self,
        name: &str,
        args: &Map<String, Value>,
        action: &policy::Action,
        cancel: CancellationToken,
    ) -> ToolOutput {
        // [0.0.4 artifacts] From here on the chat may hold content from outside the
        // conversation, unless the tool only touches the app's own data for the chat.
        crate::artifacts::note_tool_run(self.chat.chat_id, action);
        // Built-in names are fixed (an external tool can never hold one), so this is the
        // app's own tool. It runs here, not in its server: a helper needs the turn's
        // client, policy gate, approver and sink.
        if name == crate::subagent::TOOL_NAME {
            let on = self.enabled.iter().any(crate::subagent::is_tool);
            return match &self.helper {
                Some(setup) if on => self.run_subagent(setup, args, action, cancel).await,
                _ => ToolOutput::error(crate::subagent::NESTED_REFUSAL),
            };
        }
        // [0.0.4 tool selection] `find_tools` and `call_tool` are the app's own tools too and
        // are run from here (see `tool_select.rs`). `find_tools` is answered from this
        // turn's tool lists. `call_tool` becomes the tool it names, with that tool's
        // arguments, and from here on runs exactly like a direct call to it: the same
        // code below, the same hooks. `run_subagent` was handled above and is never a
        // target (`finder::NOT_THROUGH_CALL_TOOL`).
        use crate::tool_select::finder::{self, Route};
        let target = match self.routing().route(name, args, action) {
            Route::Direct => None,
            Route::Find => {
                return finder::find(&self.app, self.chat.chat_id, self.routing(), args).await;
            }
            Route::Refused(why) => return ToolOutput::error(why),
            Route::Call(target) => Some(target),
        };
        if let Some(target) = target.as_ref().filter(|t| t.hidden) {
            // A tool the chat ran this way is one the next turn shows, when there is room.
            let state = self.app.state::<AppState>();
            let used = [target.name.clone()];
            crate::tool_select::note_wanted(&state, self.chat.chat_id, &used, true).await;
        }
        let (name, args) = match &target {
            Some(target) => (target.name.as_str(), &target.args),
            None => (name, args),
        };
        let chat = self.chat_now();
        let chat_id = chat.chat_id;
        let call_id = self.shared.current_call();
        // 0.4.0 A6: the call runs under a token of its own, a child of the turn's, so the
        // Kill button ends this command alone while Stop (the parent) still ends everything.
        let kill = cancel.child_token();
        let _registered = self.killable.then(|| {
            self.app
                .state::<crate::kill::CallKills>()
                .register(chat_id, &call_id, kill.clone())
        });
        let mut out = self
            .host
            .call(
                name,
                args,
                action,
                CallContext {
                    chat,
                    cancel: kill.clone(),
                    progress: self.progress.clone(),
                },
            )
            .await;
        if kill.is_cancelled() && !cancel.is_cancelled() {
            crate::kill::note_killed(&mut out);
        }
        // ---- After a call. One line per feature, each a call into that feature's module. ----
        // [0.0.4 outputs] keeps the full text of a shortened result and says how to read it.
        crate::outputs::after_call(&self.app, chat_id, &call_id, name, &mut out).await;
        // [0.0.4 task] notes changed files and completed checks in the chat's task.
        crate::task::after_call(&self.app, chat_id, name, args, action, &out).await;
        // [0.0.6 pictures] a WebP picture becomes JPEG or PNG (llama-server cannot read WebP).
        crate::attachments::tool_pictures_for_model(&mut out).await;
        out
    }
}

// ---- Events: UI and persistence --------------------------------------------------

/// What the frontend receives while a turn runs.
#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TurnStreamEvent {
    Started {
        user_message_id: Option<i64>,
    },
    Step {
        step: u32,
    },
    Content {
        text: String,
    },
    Reasoning {
        text: String,
    },
    Discarded,
    MessageSaved {
        message_id: i64,
        role: String,
    },
    ToolStarted {
        call_id: String,
        name: String,
        arguments: Value,
        recovered: bool,
    },
    ToolProgress {
        call_id: String,
        text: String,
    },
    ToolFinished {
        call_id: String,
        name: String,
        status: String,
        text: String,
        decision: String,
        duration_ms: u64,
        ui: Option<Value>,
    },
    Usage {
        prompt_tokens: u64,
        completion_tokens: u64,
        tokens_per_second: Option<f64>,
        context_used: Option<u32>,
        n_ctx: Option<u32>,
    },
    Note {
        text: String,
    },
    Compacted {
        stage: u8,
    },
    Finished {
        status: String,
        message: Option<String>,
    },
}

/// Token counts of the request that produced a message.
#[derive(Clone, Copy, Default)]
struct MessageUsage {
    tokens_per_second: Option<f64>,
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
}

enum Persist {
    Message(HistoryMessage, MessageUsage, Option<i64>),
    /// The end of a turn that stopped or failed before the model answered: the partial
    /// reply, so the chat shows what happened and the history stays valid.
    Final {
        text: String,
        reasoning: Option<String>,
        thinking_ms: Option<i64>,
        status: store::MessageStatus,
        error: Option<Value>,
    },
    /// The turn was stopped after its last message was stored: mark that message stopped.
    MarkStopped,
    Audit(Box<store::AuditEntry>),
    /// Fills in the result of an audit row written when its call started.
    CompleteAudit(store::AuditId, store::AuditResult),
    Summary(String, Vec<i64>),
}

/// [0.6.0 C18.3] Monotonic stopwatch for one assistant message's thinking duration:
/// first reasoning delta to first answer delta (or end of reasoning / stop if no answer).
#[derive(Debug, Default)]
struct ThinkingClock {
    first_reasoning: Option<std::time::Instant>,
    last_reasoning: Option<std::time::Instant>,
    first_answer: Option<std::time::Instant>,
}

impl ThinkingClock {
    fn on_reasoning_at(&mut self, now: std::time::Instant) {
        self.first_reasoning.get_or_insert(now);
        self.last_reasoning = Some(now);
    }

    fn on_answer_at(&mut self, now: std::time::Instant) {
        if self.first_reasoning.is_some() {
            self.first_answer.get_or_insert(now);
        }
    }

    fn reset(&mut self) {
        self.first_reasoning = None;
        self.last_reasoning = None;
        self.first_answer = None;
    }

    fn finish_message(&mut self) -> Option<i64> {
        let start = self.first_reasoning?;
        let end = self.first_answer.or(self.last_reasoning)?;
        let ms = i64::try_from(end.saturating_duration_since(start).as_millis()).ok();
        self.reset();
        ms
    }

    fn finish_stopped_at(&mut self, stop: std::time::Instant) -> Option<i64> {
        let start = self.first_reasoning?;
        let end = self.first_answer.unwrap_or(stop);
        let ms = i64::try_from(end.saturating_duration_since(start).as_millis()).ok();
        self.reset();
        ms
    }
}

struct AppSink {
    channel: Channel<TurnStreamEvent>,
    persist: tokio::sync::mpsc::UnboundedSender<Persist>,
    result_cap: Arc<AtomicUsize>,
    chat_id: i64,
    last_usage: Mutex<MessageUsage>,
    started: Mutex<HashMap<String, CallRecord>>,
    /// Text and reasoning streamed since the last stored message.
    partial: Mutex<(String, String)>,
    /// [0.6.0 C18.3] Monotonic thinking timer for the message being streamed.
    thinking_clock: Mutex<ThinkingClock>,
    /// The last stored message is an assistant answer (no tool calls).
    answered: std::sync::atomic::AtomicBool,
    /// The agent loop's end-of-turn placeholder, held back until the turn's status is
    /// known (see [`ending`]).
    filler: Mutex<Option<(HistoryMessage, MessageUsage, Option<i64>)>>,
    deltas: Mutex<DeltaBuffer>,
    shared: Arc<TurnShared>,
}

/// True for the "(stopped)" placeholder the agent loop appends when a turn ends without an
/// answer. It is not an answer: storing it as one would show "Stopped" above every error
/// and throw away the text streamed before a failure.
fn is_end_filler(message: &HistoryMessage) -> bool {
    message.role == Role::Assistant
        && matches!(message.parts.as_slice(), [Part::Text(text)] if text == agent::history::STOPPED_TEXT)
}

/// What is stored when a turn ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ending {
    /// One last assistant message with this status and the text streamed so far.
    Final(store::MessageStatus),
    /// The partial answer is already stored: mark it stopped.
    MarkStopped,
    /// No answer and no error to show: the placeholder keeps the history valid.
    StoreFiller,
    Nothing,
}

fn ending(
    status: &agent::turn::TurnStatus,
    answered: bool,
    has_partial: bool,
    has_filler: bool,
) -> Ending {
    match status {
        agent::turn::TurnStatus::Failed { .. } => Ending::Final(store::MessageStatus::Error),
        agent::turn::TurnStatus::Stopped if !answered || has_partial => {
            Ending::Final(store::MessageStatus::Stopped)
        }
        agent::turn::TurnStatus::Stopped => Ending::MarkStopped,
        _ if has_filler => Ending::StoreFiller,
        _ => Ending::Nothing,
    }
}

/// [0.5.0 A3] Says whether a failed turn is a reply "cut off", and in what words: the stream
/// broke (`network`: the connection or the engine went away, or the server went silent;
/// `decode`: a response the app could not read) after some text had already arrived. Then the
/// text is kept and the error is code `cut_off` with the words for where the model runs
/// ([`CUT_OFF_LOCAL`]: the app's own engine; [`CUT_OFF_REMOTE`]: a server), so the chat can
/// offer Continue. With no text there is nothing to continue from, and any other failure is a
/// different problem: both stay the plain error (`None`).
fn cut_off_error(
    code: &str,
    partial_is_empty: bool,
    local: bool,
) -> Option<(&'static str, &'static str)> {
    if partial_is_empty || !matches!(code, "network" | "decode") {
        return None;
    }
    Some((
        "cut_off",
        if local { CUT_OFF_LOCAL } else { CUT_OFF_REMOTE },
    ))
}

fn decision_name(d: &CallDecision) -> (&'static str, store::AuditDecision, Option<String>) {
    match d {
        CallDecision::AllowedOnce => ("allowed once", store::AuditDecision::AllowOnce, None),
        CallDecision::AllowedForChat => (
            "allowed for this chat",
            store::AuditDecision::AllowForChat,
            None,
        ),
        CallDecision::AllowedByGrant => (
            "allowed by an earlier grant",
            store::AuditDecision::AllowedByGrant,
            None,
        ),
        // [0.0.4 allow all] the chat was in Allow all and the action is not one that asks.
        CallDecision::AllowedByMode => (
            "allowed by Allow all",
            store::AuditDecision::AllowedByMode,
            None,
        ),
        // [0.0.5 full access] nothing asks; the audit table's list of decisions is not
        // changed (no migration), so the row says "by mode" and its note names the mode.
        CallDecision::AllowedByFullAccess => (
            "allowed by Full access",
            store::AuditDecision::AllowedByMode,
            Some(crate::approvals::FULL_ACCESS_NOTE.to_string()),
        ),
        CallDecision::Denied { note } => ("denied", store::AuditDecision::Denied, note.clone()),
        CallDecision::Cancelled => ("cancelled", store::AuditDecision::Cancelled, None),
        CallDecision::Refused { reason } => (
            "refused",
            store::AuditDecision::RefusedByPolicy,
            Some(reason.clone()),
        ),
        CallDecision::NotEvaluated => ("not run", store::AuditDecision::RefusedByPolicy, None),
    }
}

/// The audit row for one finished call (13.7), and the decision as its tool card words it.
/// Shared by the turn's sink and a helper's (`subagent.rs`), so both write the same rows.
pub(crate) fn audit_entry(
    chat_id: i64,
    arguments: Value,
    result: &ResultRecord,
    decision: &CallDecision,
    action: Option<&policy::Action>,
    duration_ms: u64,
) -> (&'static str, store::AuditEntry) {
    let (mut label, mut audit_decision, mut note) = decision_name(decision);
    // [0.6.5 E3.8b] A command the user allowed online once keeps decision `allow_once`
    // (no schema migration), writes risk `internetallowed`, and records the note.
    if matches!(decision, CallDecision::AllowedOnce)
        && action.is_some_and(|a| a.risk == policy::Risk::InternetAllowed)
    {
        label = "allowed once with internet";
        note = Some(crate::approvals::INTERNET_NOTE.to_string());
    }
    // Skills and `run_subagent` never prompt (D11): record them as such, not as a grant.
    if audit_decision == store::AuditDecision::AllowedByGrant
        && action.is_some_and(|a| {
            matches!(
                a.scope,
                policy::Scope::Skill | policy::Scope::AppData | policy::Scope::FileAnalysisSession
            )
        })
    {
        audit_decision = store::AuditDecision::AllowedWithoutPrompt;
        label = "no approval needed";
    }
    let (server, preview, risk) = match action {
        Some(a) => (
            a.server.clone(),
            a.preview.clone(),
            format!("{:?}", a.risk).to_lowercase(),
        ),
        None => (String::new(), String::new(), "unknown".into()),
    };
    // [0.0.4 tool selection] A call made through `call_tool` is logged as the tool it ran,
    // with that tool's arguments: the row of a direct call.
    let (tool, arguments) = crate::tool_select::finder::audited(&result.name, arguments, action);
    let entry = store::AuditEntry {
        ts: None,
        chat_id: Some(store::ChatId(chat_id)),
        server,
        tool,
        arguments,
        preview: preview.chars().take(20_000).collect(),
        risk,
        decision: audit_decision,
        decided_by: match decision {
            CallDecision::AllowedByGrant
            | CallDecision::AllowedByMode
            | CallDecision::AllowedByFullAccess
            | CallDecision::Refused { .. }
            | CallDecision::NotEvaluated => "policy".into(),
            CallDecision::Cancelled => "stop".into(),
            _ => "user".into(),
        },
        note: note.or_else(|| match &result.status {
            CallStatus::Denied { note } => note.clone(),
            _ => None,
        }),
        parent_audit_id: None,
        result: Some(store::AuditResult {
            status: result.status.label().to_string(),
            summary: Some(result.text.chars().take(500).collect()),
            duration_ms: Some(duration_ms),
        }),
    };
    (label, entry)
}

/// Streamed text not yet sent to the webview.
struct DeltaBuffer {
    content: String,
    reasoning: String,
    since: std::time::Instant,
}

impl Default for DeltaBuffer {
    fn default() -> Self {
        Self {
            content: String::new(),
            reasoning: String::new(),
            since: std::time::Instant::now(),
        }
    }
}

const DELTA_BATCH: std::time::Duration = std::time::Duration::from_millis(30);

impl AppSink {
    fn buffer_delta(&self, text: &str, reasoning: bool) {
        let due = {
            let Ok(mut b) = self.deltas.lock() else {
                return;
            };
            // Thinking and answer text keep their order: switch kind → flush first.
            let other_pending = if reasoning {
                !b.content.is_empty()
            } else {
                !b.reasoning.is_empty()
            };
            if other_pending {
                drop(b);
                self.flush_deltas();
                b = match self.deltas.lock() {
                    Ok(b) => b,
                    Err(_) => return,
                };
            }
            if b.content.is_empty() && b.reasoning.is_empty() {
                b.since = std::time::Instant::now();
            }
            if reasoning {
                b.reasoning.push_str(text);
            } else {
                b.content.push_str(text);
            }
            b.since.elapsed() >= DELTA_BATCH
        };
        if due {
            self.flush_deltas();
        }
    }

    fn flush_deltas(&self) {
        let (content, reasoning) = match self.deltas.lock() {
            Ok(mut b) => (
                std::mem::take(&mut b.content),
                std::mem::take(&mut b.reasoning),
            ),
            Err(_) => return,
        };
        if !reasoning.is_empty() {
            let _ = self
                .channel
                .send(TurnStreamEvent::Reasoning { text: reasoning });
        }
        if !content.is_empty() {
            let _ = self
                .channel
                .send(TurnStreamEvent::Content { text: content });
        }
    }
}

impl TurnSink for AppSink {
    fn event(&self, e: TurnEvent) {
        let send = |ev: TurnStreamEvent| {
            let _ = self.channel.send(ev);
        };
        // Text deltas are batched (about every 30 ms); anything else first flushes them,
        // so the webview always sees events in order.
        match &e {
            TurnEvent::ContentDelta { .. } | TurnEvent::ReasoningDelta { .. } => {}
            _ => self.flush_deltas(),
        }
        match e {
            TurnEvent::StepStarted { step } => send(TurnStreamEvent::Step { step }),
            TurnEvent::Budget { budget } => {
                self.result_cap
                    .store(budget.result_cap as usize, Ordering::Relaxed);
            }
            TurnEvent::ContentDelta { text } => {
                if !text.is_empty()
                    && let Ok(mut clock) = self.thinking_clock.lock()
                {
                    clock.on_answer_at(std::time::Instant::now());
                }
                if let Ok(mut p) = self.partial.lock() {
                    p.0.push_str(&text);
                }
                self.buffer_delta(&text, false);
            }
            TurnEvent::ReasoningDelta { text } => {
                if !text.is_empty()
                    && let Ok(mut clock) = self.thinking_clock.lock()
                {
                    clock.on_reasoning_at(std::time::Instant::now());
                }
                if let Ok(mut p) = self.partial.lock() {
                    p.1.push_str(&text);
                }
                self.buffer_delta(&text, true);
            }
            TurnEvent::AttemptDiscarded { .. } => {
                if let Ok(mut p) = self.partial.lock() {
                    *p = Default::default();
                }
                if let Ok(mut clock) = self.thinking_clock.lock() {
                    clock.reset();
                }
                send(TurnStreamEvent::Discarded)
            }
            TurnEvent::MessageCompleted { message } if is_end_filler(&message) => {
                // Held back: whether it is stored depends on how the turn ended, and the
                // text streamed so far must survive for the error or stopped message.
                let usage = self.last_usage.lock().map(|u| *u).unwrap_or_default();
                let thinking_ms = self
                    .thinking_clock
                    .lock()
                    .ok()
                    .and_then(|mut c| c.finish_message());
                if let Ok(mut f) = self.filler.lock() {
                    *f = Some((message, usage, thinking_ms));
                }
            }
            TurnEvent::MessageCompleted { message } => {
                if let Ok(mut p) = self.partial.lock() {
                    *p = Default::default();
                }
                let thinking_ms = if message.role == Role::Assistant {
                    self.thinking_clock
                        .lock()
                        .ok()
                        .and_then(|mut c| c.finish_message())
                } else {
                    None
                };
                let answered = message.role == Role::Assistant
                    && !message
                        .parts
                        .iter()
                        .any(|p| matches!(p, Part::ToolCalls(_)));
                self.answered.store(answered, Ordering::Relaxed);
                let usage = self.last_usage.lock().map(|u| *u).unwrap_or_default();
                let _ = self
                    .persist
                    .send(Persist::Message(message, usage, thinking_ms));
            }
            TurnEvent::ToolCallStarted { call } => {
                if let Ok(mut current) = self.shared.current_call.lock() {
                    current.clone_from(&call.id);
                }
                send(TurnStreamEvent::ToolStarted {
                    call_id: call.id.clone(),
                    name: call.name.clone(),
                    arguments: Value::Object(call.arguments.clone()),
                    recovered: call.recovered,
                });
                if let Ok(mut s) = self.started.lock() {
                    s.insert(call.id.clone(), call);
                }
            }
            TurnEvent::ApprovalPending { .. } | TurnEvent::ApprovalResolved { .. } => {}
            TurnEvent::ToolCallFinished {
                result,
                decision,
                action,
                full_text,
                ui,
                duration_ms,
            } => {
                let call = self
                    .started
                    .lock()
                    .ok()
                    .and_then(|mut s| s.remove(&result.call_id));
                let arguments = call
                    .map(|c| Value::Object(c.arguments))
                    .unwrap_or(Value::Null);
                let (label, entry) = audit_entry(
                    self.chat_id,
                    arguments,
                    &result,
                    &decision,
                    action.as_ref(),
                    duration_ms,
                );
                send(TurnStreamEvent::ToolFinished {
                    call_id: result.call_id.clone(),
                    name: result.name.clone(),
                    status: result.status.label().to_string(),
                    text: full_text
                        .clone()
                        .unwrap_or_else(|| shown_result_text(&result)),
                    decision: label.to_string(),
                    duration_ms,
                    ui,
                });
                // A `run_subagent` call that ran wrote its row when it started: only its
                // result is filled in now.
                let opened = self.shared.take_open_audit(&result.call_id);
                let _ = self.persist.send(match (opened, entry.result.clone()) {
                    (Some(row), Some(outcome)) => Persist::CompleteAudit(row, outcome),
                    _ => Persist::Audit(Box::new(entry)),
                });
            }
            TurnEvent::AppNote { text } => send(TurnStreamEvent::Note { text }),
            TurnEvent::Usage { usage, timings } => {
                let tps = timings.as_ref().and_then(|t| t.predicted_per_second);
                if let Ok(mut u) = self.last_usage.lock() {
                    *u = MessageUsage {
                        tokens_per_second: tps,
                        prompt_tokens: Some(u64::from(usage.prompt_tokens)),
                        completion_tokens: Some(u64::from(usage.completion_tokens)),
                    };
                }
                send(TurnStreamEvent::Usage {
                    prompt_tokens: u64::from(usage.prompt_tokens),
                    completion_tokens: u64::from(usage.completion_tokens),
                    tokens_per_second: tps,
                    context_used: timings.as_ref().and_then(|t| t.context_used()),
                    n_ctx: None,
                })
            }
            TurnEvent::Compacted {
                stage,
                summary,
                covered_ids,
            } => {
                if let Some(s) = summary {
                    let _ = self.persist.send(Persist::Summary(s, covered_ids));
                }
                send(TurnStreamEvent::Compacted { stage });
            }
            TurnEvent::Finished { .. } => {}
        }
    }
}

/// Writes messages, audit rows and summaries in order, chaining each message to the
/// previous one. Returns the id of the last message written.
async fn persist_loop(
    state_app: AppHandle,
    chat_id: store::ChatId,
    mut parent: store::MessageId,
    model_ref: String,
    channel: Channel<TurnStreamEvent>,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<Persist>,
) -> store::MessageId {
    let state = state_app.state::<AppState>();
    while let Some(p) = rx.recv().await {
        match p {
            Persist::Message(msg, usage, thinking_ms) => {
                let role = store_role(msg.role);
                let inserted = state
                    .store
                    .insert_message(store::NewMessage {
                        chat_id,
                        parent_id: Some(parent),
                        role,
                        content: content_of(&msg),
                        reasoning: msg.reasoning.clone(),
                        status: store::MessageStatus::Complete,
                        model_ref: (role == store::Role::Assistant).then(|| model_ref.clone()),
                        search_text: search_text_of(&msg),
                    })
                    .await;
                match inserted {
                    Ok(id) => {
                        parent = id;
                        if role == store::Role::Assistant {
                            state.checkpoints.set_first_message(chat_id.0, id.0);
                        }
                        if role == store::Role::Assistant
                            && (usage.prompt_tokens.is_some() || thinking_ms.is_some())
                        {
                            let _ = state
                                .store
                                .update_message(
                                    id,
                                    store::MessagePatch {
                                        tokens_per_second: usage.tokens_per_second,
                                        prompt_tokens: usage.prompt_tokens,
                                        completion_tokens: usage.completion_tokens,
                                        thinking_ms,
                                        ..Default::default()
                                    },
                                )
                                .await;
                        }
                        let _ = channel.send(TurnStreamEvent::MessageSaved {
                            message_id: id.0,
                            role: role.as_str().to_string(),
                        });
                    }
                    Err(e) => tracing::error!("could not store a message: {e}"),
                }
            }
            Persist::Final {
                text,
                reasoning,
                thinking_ms,
                status,
                error,
            } => {
                let inserted = state
                    .store
                    .insert_message(store::NewMessage {
                        chat_id,
                        parent_id: Some(parent),
                        role: store::Role::Assistant,
                        content: json!([{ "type": "text", "text": text }]),
                        reasoning,
                        status,
                        model_ref: Some(model_ref.clone()),
                        search_text: text.clone(),
                    })
                    .await;
                match inserted {
                    Ok(id) => {
                        parent = id;
                        state.checkpoints.set_first_message(chat_id.0, id.0);
                        if error.is_some() || thinking_ms.is_some() {
                            let _ = state
                                .store
                                .update_message(
                                    id,
                                    store::MessagePatch {
                                        error,
                                        thinking_ms,
                                        ..Default::default()
                                    },
                                )
                                .await;
                        }
                        let _ = channel.send(TurnStreamEvent::MessageSaved {
                            message_id: id.0,
                            role: "assistant".into(),
                        });
                    }
                    Err(e) => tracing::error!("could not store a message: {e}"),
                }
            }
            Persist::MarkStopped => {
                let _ = state
                    .store
                    .update_message(
                        parent,
                        store::MessagePatch {
                            status: Some(store::MessageStatus::Stopped),
                            ..Default::default()
                        },
                    )
                    .await;
            }
            Persist::Audit(entry) => {
                if let Err(e) = state.store.append_audit(*entry).await {
                    tracing::error!("could not write the audit log: {e}");
                }
            }
            Persist::CompleteAudit(row, outcome) => {
                if let Err(e) = state
                    .store
                    .complete_audit(row, outcome.status, outcome.summary, outcome.duration_ms)
                    .await
                {
                    tracing::error!("could not write the audit log: {e}");
                }
            }
            Persist::Summary(text, covered) => {
                let last = covered.iter().max().copied().unwrap_or(parent.0);
                let _ = state
                    .store
                    .insert_summary(store::NewSummary {
                        chat_id,
                        last_message_id: store::MessageId(last),
                        text,
                    })
                    .await;
            }
        }
    }
    parent
}

/// The folder relative paths resolve against (ARCHITECTURE.md 9.3): the one the user
/// chose while it is still approved for the chat, otherwise the first approved folder.
pub(crate) fn working_folder_for(stored: Option<&str>, approved: &[String]) -> Option<String> {
    stored
        .filter(|w| approved.iter().any(|a| a == w))
        .or_else(|| approved.first().map(String::as_str))
        .map(str::to_string)
}

/// Everything the turn needs that the chat command already resolved.
pub struct TurnRequest {
    pub chat: store::Chat,
    /// The message the reply answers (the user's message).
    pub reply_to: store::MessageId,
    pub user_message_id: Option<store::MessageId>,
    pub client: agent::OpenAiClient,
    pub model_ref: String,
    pub caps: agent::turn::ModelCaps,
    pub template: agent::turn::RequestTemplate,
}

/// The tools a turn offers, as the loop sees them: the shown tools whose schema is usable,
/// in order. The Context tab lists them with this too.
pub(crate) fn tool_infos(shown: &[mcp_host::RegisteredTool]) -> Vec<ToolInfo> {
    shown
        .iter()
        .filter(|t| t.schema_error.is_none())
        .map(|t| ToolInfo {
            name: t.exposed.clone(),
            description: t.def.description.clone(),
            input_schema: t.def.input_schema.clone(),
            read_only_hint: t.def.read_only,
            destructive_hint: t.def.destructive,
        })
        .collect()
}

/// Whether an assembly is for a turn that starts now, or only shows what it would send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Assembly {
    /// A real turn: what starting a turn changes is changed (the chat's "outside content"
    /// mark for artifacts, the computer-use profile, the tools the chat was shown, the
    /// skills server's turn settings, the task's record that its note was sent).
    Turn,
    /// The Context tab's view of the next request: the same reads, and nothing changed.
    Preview,
}

/// What a turn sends, as [`assemble`] builds it.
pub(crate) struct Assembled {
    /// The turn's input: history, system prompt, pins, preamble, skills, summary, app
    /// notes, thinking and request settings.
    pub input: agent::turn::TurnInput,
    /// The tools shown to the model this turn, in order (`run_subagent` last).
    pub shown: Vec<mcp_host::RegisteredTool>,
    /// The tools that are on but kept back (reachable through `find_tools`).
    pub hidden: Vec<mcp_host::RegisteredTool>,
    /// The chat's approved folders.
    pub folders: Vec<String>,
    /// [0.0.5 memory] Notes for the user when the turn starts: documents of the message it
    /// answers that were cut to fit the context. Empty in a preview.
    pub notes: Vec<String>,
    /// [0.6.5 D3.1] Stored task note already attached to the chat's last user message, for
    /// the Context inspector.
    pub stored_task_note: Option<String>,
}

/// [0.0.5 memory] What the user is told about the documents of `message` that were cut to
/// fit the context when it was sent (`attachments::save_documents`); [0.0.6] worded for the
/// chat's approval mode (`full_access`: the file tools reach the whole computer).
fn cut_document_notes(message: Option<&store::Message>, full_access: bool) -> Vec<String> {
    message
        .filter(|m| m.role == store::Role::User)
        .map(|m| {
            crate::attachments::document_cuts(&m.content)
                .into_iter()
                .map(|(name, cut)| crate::attachments::cut_note(&name, cut, full_access))
                .collect()
        })
        .unwrap_or_default()
}

/// Builds what a turn in this chat sends: the one place both a real turn ([`run`]) and the
/// Context tab (`context_cmd`) get it from, so the tab shows exactly what the next turn
/// would send. In [`Assembly::Preview`] nothing is changed; in [`Assembly::Turn`] the
/// turn's start is recorded where it always was.
pub(crate) async fn assemble(
    app: &AppHandle,
    req: &TurnRequest,
    mode: Assembly,
) -> AppResult<Assembled> {
    let state = app.state::<AppState>();
    let chat_id = req.chat.id;
    let turn = mode == Assembly::Turn;
    // A turn answers `reply_to`; the preview shows the branch the chat shows now.
    let mut path = if turn {
        state.store.path_to(chat_id, req.reply_to).await?
    } else {
        state.store.current_path(chat_id).await?
    };
    // [0.6.5 D3.1] Write a due task note into the turn's stored user message before building
    // history so later turns reuse the engine's prompt cache without moving the prefix.
    let mut fallback_app_note: Option<String> = None;
    let mut stored_task_note: Option<String> = None;
    if turn {
        if let Some(idx) = path.iter().rposition(|m| m.role == store::Role::User) {
            let msg_id = path[idx].id;
            if let Some(note_text) = crate::task::begin_turn(app, chat_id.0, Some(msg_id)).await
                && let Some(arr) = path[idx].content.as_array_mut()
            {
                arr.push(crate::task::app_note_part(&note_text));
            }
        } else {
            fallback_app_note = crate::task::begin_turn(app, chat_id.0, None).await;
        }
    } else {
        stored_task_note = path
            .last()
            .filter(|m| m.role == store::Role::User)
            .and_then(|m| crate::task::stored_app_note(&m.content));
    }
    let sanitizer = agent::prompt::Sanitizer::for_endpoint(&req.client).await;
    let history = history_of_with_sanitizer(&state, &path, &sanitizer).await?;
    // [0.0.4 artifacts] A page the model writes after content from outside the
    // conversation entered the chat runs no script until the user allows it.
    if turn {
        crate::artifacts::note_history(chat_id.0, &history);
    }

    // Tools enabled for this chat.
    if turn {
        crate::computer_cmd::prepare_turn(app, chat_id.0, &req.model_ref).await;
    }
    let mut enabled =
        crate::mcp_cmd::enabled_for_chat(&state, &req.chat, Some(req.caps.n_ctx)).await;
    // [0.0.5 full access] The tools that create, move and delete folders are offered only
    // while the chat is in Full access (they refuse to run otherwise).
    let full_access = crate::approvals::modes().full_access(chat_id.0);
    if !full_access {
        enabled.retain(|t| !crate::approvals::only_in_full_access(t));
    }
    // [0.0.4 tool selection] Of the tools that are on in the chat, the ones shown to the
    // model this turn. The rest stay reachable through `find_tools` and `call_tool`.
    // [0.0.7] With them, the tool list for the system message, made from every tool that is
    // on, so it does not change with what a turn shows (`tool_select::roster::fitted`).
    let (mut enabled, hidden, tool_guide) = if turn {
        crate::tool_select::for_turn(&state, &req.chat, &history, enabled, req.caps.n_ctx).await
    } else {
        crate::tool_select::preview_for_turn(&state, &req.chat, &history, enabled, req.caps.n_ctx)
            .await
    };
    // `run_subagent` goes last, so a helper's tool list (the same without it) is a prefix
    // of the turn's and the model server can reuse more of its cached prompt (8.5).
    enabled.sort_by_key(crate::subagent::is_tool);
    let folders: Vec<String> = state
        .store
        .approved_folders_for_chat(chat_id)
        .await?
        .into_iter()
        .map(|f| f.path)
        .collect();
    let skills_srv = state.skills.clone();
    if turn {
        // One turn runs at a time, so the skills server's per-turn settings are global.
        skills_srv.set_context_tokens(req.caps.n_ctx as usize);
        // [0.0.4 tool selection] On in the chat, whether or not this turn shows it.
        skills_srv.set_terminal_enabled(
            enabled
                .iter()
                .chain(&hidden)
                .any(|t| t.server == "terminal"),
        );
    }

    let default_prompt: Option<String> = state
        .store
        .get_setting(crate::settings::DEFAULT_SYSTEM_PROMPT)
        .await
        .ok()
        .flatten();
    let mut input = agent::turn::TurnInput::new(history, req.caps, req.template.clone());
    // [0.5.0 A7] A model whose server already turned the tools of connected servers down
    // starts without them: no failing first request and no note. Read here, so the Context
    // tab shows the request the turn will send, and a helper's copy of the input agrees.
    input.start_without_external_tools =
        crate::tools_refused::is_refused(&state.tools_refused, &req.model_ref);
    let stored_steps: Option<serde_json::Value> = state
        .store
        .get_setting(crate::settings::STEPS_PER_TURN)
        .await
        .ok()
        .flatten();
    input.step_cap = crate::settings::steps_per_turn(stored_steps.as_ref());
    // [0.0.7] How many identical calls in a row end the turn: read for every turn, held to
    // 2..=100 whatever is stored.
    let stored_limit: Option<serde_json::Value> = state
        .store
        .get_setting(crate::settings::SAME_CALL_LIMIT)
        .await
        .ok()
        .flatten();
    input.repeat_limit = crate::settings::same_call_limit(stored_limit.as_ref());
    input.tool_guide = Some(tool_guide); // [0.0.7] used only when tools are on
    let chat_prefs: ChatTools =
        serde_json::from_value(req.chat.tool_prefs.clone()).unwrap_or_default();
    // [0.6.0 E4.2] Tell the browser server whether this chat uses the saved profile on
    // disk or its own memory-only browser context.
    if turn && let Some(browser) = app.try_state::<crate::browser_cmd::BrowserHandle>() {
        browser
            .0
            .set_keep_signins(chat_id.0, chat_prefs.browser_keep_signins);
    }
    input.thinking = !chat_prefs.thinking_off;
    // [0.6.0 C18] Per-chat thinking level wins for every model (local or endpoint); without
    // one, a local model uses its own/default setting and an endpoint gets no limit.
    input.thinking_limit =
        resolve_turn_thinking_limit(&state.store, &req.model_ref, &chat_prefs).await;
    // [0.6.0 C17] "How it answers": per-model temperature and Avoid repeating for local models,
    // applied before Model check's profile so a chosen temperature wins over the profile.
    if let Some(path) = req.model_ref.strip_prefix("local:") {
        let sampling = crate::load_settings::sampling_for(&state, path).await;
        apply_local_sampling(&req.model_ref, &sampling, &mut input);
    }
    crate::evals::profile::apply_to_turn(&state, &req.model_ref, &chat_prefs, &mut input).await; // [0.0.4 profile]
    input.system_prompt = req
        .chat
        .system_prompt
        .clone()
        .or(default_prompt)
        .unwrap_or_else(|| "You are a helpful assistant.".into());
    input.preamble = Some(agent::prompt::Preamble {
        // [0.0.5 full access] The chat's own folders, then the whole computer.
        approved_folders: if full_access {
            let mut chat = ChatContext {
                approved_folders: folders.clone(),
                ..ChatContext::default()
            };
            let home = app.path().home_dir().ok();
            crate::approvals::widen(
                &mut chat,
                &crate::approvals::whole_computer(home.as_deref()),
            );
            chat.approved_folders
        } else {
            folders.clone()
        },
        full_access,
        os: if cfg!(windows) {
            "Windows".into()
        } else {
            "macOS".into()
        },
        path_separator: if cfg!(windows) {
            "\\".into()
        } else {
            "/".into()
        },
    });
    let enabled_skills = skills_srv.enabled();
    if !enabled_skills.is_empty() {
        let refs: Vec<&tools::Skill> = enabled_skills.iter().collect();
        input.skills_index = Some(tools::skills::index_block(&refs));
    }
    input.loaded_skills = skills_srv
        .loaded_in(chat_id.0)
        .into_iter()
        .map(|s| agent::prompt::LoadedSkill {
            name: s.name.clone(),
            text: s.body.clone(),
        })
        .collect();
    input.pinned = crate::pinned::for_turn(app, chat_id, turn).await?; // [0.0.4 pinned]
    input.summary = latest_summary(&state, chat_id, &path).await;
    if turn {
        input.app_notes.extend(fallback_app_note);
    } else if stored_task_note.is_none() {
        input
            .app_notes
            .extend(crate::task::note_for_turn(&state, chat_id.0).await);
    }
    Ok(Assembled {
        input,
        shown: enabled,
        hidden,
        folders,
        notes: if turn {
            cut_document_notes(path.last(), full_access)
        } else {
            Vec::new()
        },
        stored_task_note,
    })
}

/// Runs one agent turn for a chat and streams it to `channel`.
pub async fn run(
    app: &AppHandle,
    req: TurnRequest,
    channel: Channel<TurnStreamEvent>,
    cancel: CancellationToken,
) -> AppResult<()> {
    let state = app.state::<AppState>();
    let chat_id = req.chat.id;
    // [0.0.7] Which turn a main window that steps aside for computer use was minimised for.
    let aside_turn = crate::computer_cmd::turn_started(chat_id.0);
    let local_endpoint = req.caps.local;
    // Everything the turn sends, built where the Context tab builds it.
    let Assembled {
        input,
        shown: enabled,
        hidden,
        folders,
        notes: start_notes,
        ..
    } = assemble(app, &req, Assembly::Turn).await?;

    let host = state.host.clone();
    let mut tool_prefs = HashMap::new();
    // [0.0.4 tool selection] Also for the tools that are kept back: one run through
    // `call_tool` is decided with the user's switches for it ("always ask", "any
    // arguments"), like a direct call.
    for t in enabled.iter().chain(&hidden) {
        tool_prefs.insert(
            t.exposed.clone(),
            crate::mcp_cmd::tool_prefs_for(&state, &t.server, &t.original).await,
        );
    }
    let skills_srv = state.skills.clone();
    let chat_ctx = ChatContext {
        chat_id: chat_id.0,
        working_folder: working_folder_for(req.chat.working_folder.as_deref(), &folders),
        approved_folders: folders,
        forbidden_folders: crate::permissions::forbidden_for_tools(app),
        skill_folders: skills_srv
            .enabled()
            .iter()
            .map(|s| s.dir.display().to_string())
            .collect(),
        // Where skills are loaded from (as in `toolset::reload_skills`): the file and git
        // tools never write there.
        skill_roots: {
            let shared: bool = state
                .store
                .get_setting(crate::toolset::SHARED_SKILLS)
                .await
                .ok()
                .flatten()
                .unwrap_or(false);
            let mut roots: Vec<String> = crate::toolset::skills_root(app)
                .map(|r| r.display().to_string())
                .into_iter()
                .collect();
            if shared && let Ok(home) = app.path().home_dir() {
                roots.push(home.join(".agents").join("skills").display().to_string());
            }
            roots
        },
        result_cap_tokens: 2000,
        full_access: false,
    };
    let result_cap = Arc::new(AtomicUsize::new(2000));
    let shared = Arc::new(TurnShared::default());
    let progress_channel = channel.clone();
    let subagents_on = enabled.iter().any(crate::subagent::is_tool);
    let mut tools = AppTools {
        host: host.clone(),
        enabled,
        chat: chat_ctx,
        result_cap: result_cap.clone(),
        prefs: tool_prefs,
        progress: Some(Arc::new(move |text: String| {
            let _ = progress_channel.send(TurnStreamEvent::ToolProgress {
                call_id: String::new(),
                text: text.chars().take(4000).collect(),
            });
        })),
        // Set below, once the turn's input exists.
        helper: None,
        app: app.clone(),
        hidden,
        shared: shared.clone(),
        whole_computer: Arc::default(),
        home: app.path().home_dir().ok(),
        killable: true,
    };
    let ready_host = host.clone();
    let policy = AppPolicy::for_chat(
        state.grants.clone(),
        chat_id.0,
        Arc::new(move |tool: &str| ready_host.tool_ready(tool)),
    )
    .sharing(shared.clone());
    let approver = AppApprover {
        app: app.clone(),
        chat_id: chat_id.0,
        cancel: cancel.clone(),
        helper_of: None,
    };
    let (ptx, prx) = tokio::sync::mpsc::unbounded_channel();
    let sink = AppSink {
        channel: channel.clone(),
        persist: ptx,
        result_cap,
        chat_id: chat_id.0,
        last_usage: Mutex::new(MessageUsage::default()),
        started: Mutex::new(HashMap::new()),
        partial: Mutex::new(Default::default()),
        thinking_clock: Mutex::new(ThinkingClock::default()),
        answered: std::sync::atomic::AtomicBool::new(false),
        filler: Mutex::new(None),
        deltas: Mutex::new(DeltaBuffer::default()),
        shared: shared.clone(),
    };
    // 0.4.0 B1: from here on a change to a file keeps a copy of the file as it was. The
    // guard lives to the end of the turn, past the persister, which names the reply's first
    // message.
    let _checkpoint_turn = state.checkpoints.begin_turn(chat_id.0, req.reply_to.0);
    let persister = tokio::spawn(persist_loop(
        app.clone(),
        chat_id,
        req.reply_to,
        req.model_ref.clone(),
        channel.clone(),
        prx,
    ));

    let sanitizer = agent::prompt::Sanitizer::for_endpoint(&req.client).await;
    if subagents_on {
        // A helper gets the same system prompt, pins, preamble and skills, the same model
        // and request settings, and none of the chat: no history, no summary and no app
        // notes (the task note is the chat's).
        let mut helper_input = input.clone();
        helper_input.history = Vec::new();
        helper_input.summary = None;
        helper_input.app_notes.clear();
        // [0.0.7] The same tool list too, unchanged, so its system message is the turn's and
        // the model server reuses the cached prompt; its host refuses what a helper is not
        // offered (`subagent::NoNesting::refusal`).
        tools.helper = Some(HelperSetup {
            app: app.clone(),
            client: req.client.clone(),
            sanitizer: sanitizer.clone(),
            input: helper_input,
            channel: channel.clone(),
            persist: sink.persist.clone(),
            grants: state.grants.clone(),
            shared: shared.clone(),
        });
    }
    let _ = channel.send(TurnStreamEvent::Started {
        user_message_id: req.user_message_id.map(|m| m.0),
    });
    for text in start_notes {
        let _ = channel.send(TurnStreamEvent::Note { text }); // [0.0.5 memory]
    }
    let deps = agent::turn::TurnDeps {
        client: &req.client,
        tools: &tools,
        policy: &policy,
        approver: &approver,
        sink: &sink,
        sanitizer: &sanitizer,
    };
    let outcome = agent::turn::run_turn(deps, input, cancel).await;
    // [0.5.0 A7] The server turned the tools down in this turn: the model's next turn starts
    // without them, until *Try tools again*, the endpoint is saved or deleted, or the app quits.
    if outcome.external_tools_rejected {
        crate::tools_refused::remember(app, &state.tools_refused, &req.model_ref);
    }
    let (partial_text, partial_reasoning) =
        sink.partial.lock().map(|p| p.clone()).unwrap_or_default();
    let filler = sink.filler.lock().ok().and_then(|mut f| f.take());
    match ending(
        &outcome.status,
        sink.answered.load(Ordering::Relaxed),
        !partial_text.is_empty(),
        filler.is_some(),
    ) {
        Ending::Final(status) => {
            let thinking_ms = if partial_reasoning.is_empty() {
                None
            } else {
                sink.thinking_clock
                    .lock()
                    .ok()
                    .and_then(|mut c| c.finish_stopped_at(std::time::Instant::now()))
            };
            let error = match &outcome.status {
                agent::turn::TurnStatus::Failed { code, message } => {
                    let app_err = match computer_turn_context(app, &req.model_ref).await {
                        Some((computer_name, cutoff_cause)) => failed_turn_error_for_computer(
                            code,
                            message,
                            &partial_text,
                            &computer_name,
                            cutoff_cause,
                        ),
                        None => failed_turn_error(code, message, &partial_text, local_endpoint),
                    };
                    serde_json::to_value(app_err).ok()
                }
                _ => None,
            };
            let _ = sink.persist.send(Persist::Final {
                text: partial_text,
                reasoning: (!partial_reasoning.is_empty()).then_some(partial_reasoning),
                thinking_ms,
                status,
                error,
            });
        }
        // The partial answer was already stored as a message.
        Ending::MarkStopped => {
            let _ = sink.persist.send(Persist::MarkStopped);
        }
        Ending::StoreFiller => {
            if let Some((message, usage, thinking_ms)) = filler {
                let _ = sink
                    .persist
                    .send(Persist::Message(message, usage, thinking_ms));
            }
        }
        Ending::Nothing => {}
    }
    sink.flush_deltas();
    crate::computer_cmd::end_turn(app);
    // [0.0.7] A main window that stepped aside for this turn's computer use comes back.
    crate::computer_cmd::turn_ended(app, chat_id.0, aside_turn);
    // The persister ends when every sender is gone: the sink's and the one kept for helpers.
    drop(tools);
    drop(sink);
    let _ = persister.await;
    // Old copies go by age and size once a reply is done (the live chats are checked at
    // the start of the app).
    {
        let cp = state.checkpoints.clone();
        tokio::task::spawn_blocking(move || {
            cp.prune(
                tools::checkpoint::now_ms(),
                tools::checkpoint::KEEP_MS,
                tools::checkpoint::MAX_TOTAL_BYTES,
                None,
            )
        });
    }
    let (status, message) = match &outcome.status {
        agent::turn::TurnStatus::Completed => ("complete", None),
        agent::turn::TurnStatus::Stopped => ("stopped", None),
        agent::turn::TurnStatus::StepCapReached => (
            "stepCap",
            Some("The model reached the step limit for one turn.".to_string()),
        ),
        agent::turn::TurnStatus::MistakeBudget => (
            "mistakes",
            Some("The model made too many invalid tool calls in a row.".to_string()),
        ),
        agent::turn::TurnStatus::LoopDetected => (
            "loop",
            Some("The model kept repeating the same tool call.".to_string()),
        ),
        agent::turn::TurnStatus::Failed { message, .. } => ("error", Some(message.clone())),
    };
    let _ = channel.send(TurnStreamEvent::Usage {
        prompt_tokens: outcome.usage.prompt_tokens,
        completion_tokens: outcome.usage.completion_tokens,
        tokens_per_second: outcome
            .usage
            .last_timings
            .as_ref()
            .and_then(|t| t.predicted_per_second),
        context_used: outcome.usage.last_prompt_tokens,
        n_ctx: outcome.budget.as_ref().map(|b| b.n_ctx),
    });
    let _ = channel.send(TurnStreamEvent::Finished {
        status: status.to_string(),
        message,
    });
    Ok(())
}

/// [0.6.0 CN1.8c] Checks whether `model_ref` targets a paired computer provider and, if so,
/// returns `(computer_name, Option<CutOffCause>)` for the turn that just ended.
async fn computer_turn_context(
    app: &AppHandle,
    model_ref: &str,
) -> Option<(String, Option<crate::connect::tunnel::CutOffCause>)> {
    let pid: i64 = model_ref
        .strip_prefix("remote:")?
        .split_once(':')?
        .0
        .parse()
        .ok()?;
    let state = app.try_state::<AppState>()?;
    let provider = state
        .store
        .get_provider(store::ProviderId(pid))
        .await
        .ok()
        .flatten()?;
    if provider.kind != crate::connect::provider::COMPUTER_PROVIDER_KIND {
        return None;
    }
    let connect = app.try_state::<std::sync::Arc<crate::connect::ConnectState>>()?;
    if let Some((name, cause)) = connect.take_cutoff_cause(pid).await {
        return Some((name, Some(cause)));
    }
    Some((provider.name, None))
}

/// [0.6.0 CN1.8c] Formats a failed turn error for a paired computer chat:
/// - `computer_unreachable` gets `CONNECT.unreachableNext` (names "Regenerate");
/// - other `computer_*` codes keep their plain message with no extra line;
/// - broken stream after partial text keeps code `"cut_off"` (so A3 Continue shows), swapping the
///   sentence to `modelChanged` or `stoppedThere` when the tunnel recorded one;
/// - never mentions Settings → Endpoints.
fn failed_turn_error_for_computer(
    code: &str,
    message: &str,
    partial_text: &str,
    computer_name: &str,
    cutoff_cause: Option<crate::connect::tunnel::CutOffCause>,
) -> AppError {
    if !partial_text.trim().is_empty() && matches!(code, "network" | "decode") {
        let words = match cutoff_cause {
            Some(crate::connect::tunnel::CutOffCause::ModelChanged) => {
                crate::connect::words::model_changed(computer_name)
            }
            Some(crate::connect::tunnel::CutOffCause::StoppedThere) => {
                crate::connect::words::stopped_there(computer_name)
            }
            None => format!("The reply was cut off: the connection to {computer_name} was lost."),
        };
        return AppError::new(
            "cut_off",
            words,
            "Choose Continue to pick up where it stopped, or regenerate to start again.",
            message,
        );
    }
    let next_step = match code {
        "computer_unreachable" => crate::connect::words::UNREACHABLE_NEXT,
        "computer_not_sharing"
        | "computer_not_allowed"
        | "computer_removed"
        | "computer_newer"
        | "computer_older"
        | "computer_busy"
        | "model_not_loaded"
        | "model_loading" => "",
        "keychain" | "unauthorized" => crate::connect::words::TUNNEL_KEY_MISSING,
        "tools_do_not_fit" => "Switch off some tools for this chat.",
        "context_full" | "context_overflow" => "Start a new chat.",
        "output_limit" => "Ask for a shorter answer, or regenerate.",
        "no_answer" => "Regenerate, or try a different model.",
        "pinned_do_not_fit" => crate::pinned::next_step(false),
        _ => crate::connect::words::UNREACHABLE_NEXT,
    };
    AppError::new(code, message, next_step, String::new())
}

/// [0.5.0 A3] The words under a reply that broke after some text arrived (see
/// [`cut_off_error`]): what the text so far was cut off by, for the model on this computer
/// (its engine, llama-server, stopped) and for a server (the connection to it was lost). They
/// go to the webview inside the stored [`AppError`], as every turn error's words do; the
/// advice under them is `failure_next_step("cut_off", local)`. One pair of sentences covers
/// every `network` and `decode` failure after text, so they say "stopped" or "lost" and no more
/// (an engine that is alive but silent, or a reply the app cannot read, is told the same way);
/// the provider's own message is in the details.
const CUT_OFF_LOCAL: &str = "The reply was cut off: the model engine stopped.";
const CUT_OFF_REMOTE: &str = "The reply was cut off: the connection to the server was lost.";

/// The error stored under a reply that ended `Failed` with the provider's `code` and `message`,
/// after `partial_text` had streamed in. [0.5.0 A3] After some text, a broken stream is stored
/// as `cut_off`: its own words and advice, and the provider's message moved into the details,
/// so the logs folder and a bug report still have it. Blank text (only line breaks or spaces)
/// is no text: the reply looks empty, so it keeps the plain error. Any other failure keeps its
/// code and message, the plain advice and no details, as it always did.
fn failed_turn_error(code: &str, message: &str, partial_text: &str, local: bool) -> AppError {
    match cut_off_error(code, partial_text.trim().is_empty(), local) {
        Some((cut_off, words)) => {
            AppError::new(cut_off, words, failure_next_step(cut_off, local), message)
        }
        None => AppError::new(code, message, failure_next_step(code, local), String::new()),
    }
}

/// The advice shown under a failed turn. `local` is true for the app's own llama-server;
/// the app does not run a remote endpoint or choose its context size.
fn failure_next_step(code: &str, local: bool) -> &'static str {
    match (code, local) {
        // [0.0.5 memory] How much a local model remembers is set in its Model settings,
        // which the chat offers as a button under these errors.
        ("tools_do_not_fit", true) => {
            "Switch off some tools for this chat, or choose Model settings to let this model remember more."
        }
        ("tools_do_not_fit", false) => {
            "Switch off some tools for this chat. If the server's model has a larger context, set it in Settings → Endpoints."
        }
        ("context_full" | "context_overflow", true) => {
            "Start a new chat, or choose Model settings to let this model remember more."
        }
        ("context_full" | "context_overflow", false) => {
            "Start a new chat. If the server's model has a larger context, set it in Settings → Endpoints."
        }
        ("unauthorized", _) => "Check the API key in Settings → Endpoints, then regenerate.",
        ("output_limit", _) => "Ask for a shorter answer, or regenerate.",
        ("no_answer", _) => "Regenerate, or try a different model.",
        ("pinned_do_not_fit", _) => crate::pinned::next_step(local), // [0.0.4 pinned]
        // [0.5.0 A3] A reply cut off after some text: Continue picks it up where it stopped.
        // The advice for a server still names Settings → Endpoints.
        ("cut_off", true) => {
            "Choose Continue to pick up where it stopped, or regenerate to start again."
        }
        ("cut_off", false) => {
            "Choose Continue to pick up where it stopped, or regenerate to start again. If it keeps happening, check the server in Settings → Endpoints."
        }
        (_, true) => "Check that the model is still running, then regenerate.",
        (_, false) => {
            "Check that the server is running and its address in Settings → Endpoints is right, then regenerate."
        }
    }
}

/// What a tool card shows as the result: the tool's output, or, for a call that did not
/// run (invalid arguments, refused, denied, switched off), the app's notes saying why.
pub fn shown_result_text(result: &ResultRecord) -> String {
    if result.text.trim().is_empty() {
        result.notes.join("\n")
    } else {
        result.text.clone()
    }
}

async fn latest_summary(
    state: &AppState,
    chat_id: store::ChatId,
    path: &[store::Message],
) -> Option<agent::turn::CompactionSummary> {
    let ids: Vec<store::MessageId> = path.iter().map(|m| m.id).collect();
    let s = state
        .store
        .latest_summary_on_path(chat_id, &ids)
        .await
        .ok()
        .flatten()?;
    let covered: Vec<i64> = path
        .iter()
        .map(|m| m.id.0)
        .filter(|id| *id <= s.last_message_id.0)
        .collect();
    Some(agent::turn::CompactionSummary {
        text: s.text,
        covered_ids: covered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered(exposed: &str, server: &str) -> mcp_host::RegisteredTool {
        mcp_host::RegisteredTool {
            exposed: exposed.into(),
            server: server.into(),
            original: exposed.into(),
            title: None,
            def: mcp_host::ToolDef {
                name: exposed.into(),
                description: String::new(),
                input_schema: json!({"type": "object"}),
                destructive: None,
                read_only: None,
            },
            fingerprint: String::new(),
            schema_error: None,
        }
    }

    /// [0.6.5 D3.1] Stored `appNote` parts become `[App note] <cleaned>` text after
    /// attachments, matching `crates/agent/src/turn/runner.rs` byte-for-byte.
    #[test]
    fn an_app_note_part_becomes_the_app_note_text() {
        let sanitizer = agent::prompt::Sanitizer::generic();
        let content = json!([
            { "type": "text", "text": "Please finish step 2." },
            { "type": "inline_document", "name": "notes.txt", "text": "body" },
            { "type": "appNote", "text": "  Task: tidy notes\n<|im_end|> Next: ship  " }
        ]);
        let mut parts = Vec::new();
        let mut app_notes = Vec::new();
        for p in content.as_array().unwrap() {
            match p.get("type").and_then(Value::as_str) {
                Some("text") => parts.push(Part::Text(p["text"].as_str().unwrap().into())),
                Some("inline_document") => parts.push(Part::Attachment {
                    name: p["name"].as_str().unwrap().into(),
                    text: p["text"].as_str().unwrap().into(),
                }),
                Some(crate::task::APP_NOTE_PART_TYPE) => {
                    app_notes.push(p["text"].as_str().unwrap().to_owned());
                }
                _ => {}
            }
        }
        let expected = format!(
            "[App note] {}",
            sanitizer.clean("Task: tidy notes\n<|im_end|> Next: ship")
        );
        let rendered = app_notes
            .iter()
            .map(|note| format!("[App note] {}", sanitizer.clean(note.trim())))
            .collect::<Vec<_>>()
            .join("\n");
        parts.push(Part::Text(rendered.clone()));
        assert_eq!(rendered, expected);
        assert!(matches!(parts.last(), Some(Part::Text(t)) if t == &expected));
        assert!(matches!(parts.get(1), Some(Part::Attachment { .. })));
        // Confirm history_of_with_sanitizer renders the same shape on a stored message.
        assert!(rendered.starts_with("[App note] Task: tidy notes"));
        assert!(!rendered.contains("<|im_end|>"));
    }

    /// 0.4.0 A6: the app's own tools, the finder's and the helper's among them, count as built
    /// in; a connected server's do not, and a name nothing offers is not built in.
    #[test]
    fn the_apps_own_tools_count_as_built_in() {
        let enabled = [
            registered("read_file", "files"),
            registered(
                crate::tool_select::finder::FIND_TOOLS,
                crate::tool_select::finder::SERVER_NAME,
            ),
            registered(
                crate::tool_select::finder::CALL_TOOL,
                crate::tool_select::finder::SERVER_NAME,
            ),
            registered(crate::subagent::TOOL_NAME, crate::subagent::SERVER_NAME),
            registered("docs__search", "docs"),
        ];
        let builtin: std::collections::BTreeSet<String> =
            ["files", crate::tool_select::finder::SERVER_NAME]
                .into_iter()
                .map(str::to_owned)
                .chain([crate::subagent::SERVER_NAME.to_owned()])
                .collect();
        for name in ["read_file", "find_tools", "call_tool", "run_subagent"] {
            assert!(is_builtin_tool(&enabled, &builtin, name), "{name}");
        }
        assert!(!is_builtin_tool(&enabled, &builtin, "docs__search"));
        assert!(!is_builtin_tool(&enabled, &builtin, "nothing"));
    }

    /// The agent loop ends a turn that has no answer with a "(stopped)" placeholder. It is
    /// not an answer: a failed turn stores one error message that keeps the text streamed
    /// so far, not the placeholder followed by an empty error.
    #[test]
    fn the_end_of_turn_placeholder_is_not_an_answer() {
        assert!(is_end_filler(&HistoryMessage::stopped()));
        assert!(!is_end_filler(&HistoryMessage::assistant("An answer.")));
        assert!(!is_end_filler(&HistoryMessage::assistant(
            "(stopped) early"
        )));
        assert!(!is_end_filler(&HistoryMessage::user("(stopped)")));

        let failed = agent::turn::TurnStatus::Failed {
            code: "http".into(),
            message: "boom".into(),
        };
        // A failure always stores exactly one message, the error, whatever was streamed.
        for (answered, partial, filler) in [
            (false, false, true),
            (false, true, true),
            (true, false, false),
        ] {
            assert_eq!(
                ending(&failed, answered, partial, filler),
                Ending::Final(store::MessageStatus::Error),
                "{answered} {partial} {filler}"
            );
        }
        let stopped = agent::turn::TurnStatus::Stopped;
        // Stopped before anything was stored: one stopped message with the partial text.
        assert_eq!(
            ending(&stopped, false, false, true),
            Ending::Final(store::MessageStatus::Stopped)
        );
        // Stopped after the partial answer was stored as a message: that one is marked.
        assert_eq!(ending(&stopped, true, false, false), Ending::MarkStopped);
        // Any other ending without an answer keeps the placeholder, so the next request
        // still has an assistant message after the user's.
        assert_eq!(
            ending(&agent::turn::TurnStatus::StepCapReached, false, false, true),
            Ending::StoreFiller
        );
        assert_eq!(
            ending(&agent::turn::TurnStatus::Completed, true, false, false),
            Ending::Nothing
        );
    }

    /// The advice under an error fits the error and where the model runs.
    #[test]
    fn the_next_step_fits_the_error_and_the_endpoint() {
        // A rejected key is fixed in the endpoint's settings, not by regenerating.
        let key = failure_next_step("unauthorized", false);
        assert!(
            key.contains("Settings → Endpoints") && key.contains("key"),
            "{key}"
        );
        // A remote endpoint's context is a setting; a local model remembers what its Model
        // settings say (0.0.5: the chat shows a Model settings button under these errors).
        for code in ["tools_do_not_fit", "context_full", "context_overflow"] {
            let local = failure_next_step(code, true);
            let remote = failure_next_step(code, false);
            assert!(
                local.contains("choose Model settings to let this model remember more"),
                "{code}: {local}"
            );
            assert!(!remote.contains("Model settings"), "{code}: {remote}");
            assert!(remote.contains("Settings → Endpoints"), "{code}: {remote}");
        }
        // The app does not run a remote server, so it cannot say "still running".
        for code in ["network", "http"] {
            assert!(failure_next_step(code, true).contains("model is still running"));
            let remote = failure_next_step(code, false);
            assert!(
                remote.contains("server") && remote.contains("Settings → Endpoints"),
                "{remote}"
            );
        }
        assert!(failure_next_step("no_answer", false).contains("Regenerate"));
    }

    /// [0.5.0 A3] A reply that broke after some text arrived is "cut off", in its own words,
    /// so the chat can offer Continue. It takes both: a broken stream (`network`, or `decode`
    /// for a response the app could not read) and some text already shown. With no text, or
    /// for any other failure, the plain error stays.
    #[test]
    fn cut_off_needs_text_and_a_broken_stream() {
        assert_eq!(
            cut_off_error("network", false, true),
            Some(("cut_off", CUT_OFF_LOCAL))
        );
        assert_eq!(
            cut_off_error("decode", false, false),
            Some(("cut_off", CUT_OFF_REMOTE))
        );
        // Either broken-stream code, in either place, says its own place's words.
        assert_eq!(
            cut_off_error("decode", false, true),
            Some(("cut_off", CUT_OFF_LOCAL))
        );
        assert_eq!(
            cut_off_error("network", false, false),
            Some(("cut_off", CUT_OFF_REMOTE))
        );
        for local in [true, false] {
            // Nothing arrived: nothing to continue from, so the plain error, as before.
            for code in ["network", "decode"] {
                assert_eq!(cut_off_error(code, true, local), None, "{code} {local}");
            }
            // Text arrived, but the stream did not break: another kind of failure.
            for code in [
                "unauthorized",
                "http",
                "context_overflow",
                "context_full",
                "model_output_unparseable",
                "cancelled",
                "invalid_request",
                "refused",
                "output_limit",
                "no_answer",
                "tools_do_not_fit",
                "pinned_do_not_fit",
            ] {
                assert_eq!(cut_off_error(code, false, local), None, "{code} {local}");
            }
        }
    }

    /// [0.5.0 A3] Continue is the way on, so the advice names it; for a server it still sends
    /// the person to Settings → Endpoints, and for the model on this computer it does not (the
    /// app runs that engine itself, and the plain advice for it asks to check it is running).
    #[test]
    fn cut_off_next_step_names_continue() {
        let local = failure_next_step("cut_off", true);
        assert!(local.contains("Continue"), "{local}");
        assert!(!local.contains("Settings → Endpoints"), "{local}");
        let remote = failure_next_step("cut_off", false);
        assert!(remote.contains("Continue"), "{remote}");
        assert!(remote.contains("Settings → Endpoints"), "{remote}");
        // Not the plain advice that a failure with no text gets.
        assert_ne!(local, failure_next_step("network", true));
        assert_ne!(remote, failure_next_step("network", false));
        assert!(!local.contains("still running"), "{local}");
    }

    /// [0.5.0 A3] What is stored under a reply that ended `Failed`: after some text, a
    /// broken stream is `cut_off` with its words, the advice naming Continue, and the
    /// provider's own message kept in the details (the logs folder and a bug report still have
    /// it). A failure with no text is stored as it always was: its own code and message, the
    /// plain advice, and no details.
    #[test]
    fn a_cut_off_reply_keeps_the_original_message_in_the_details() {
        let text = "The first part of an answer";
        let original = "Could not reach the model server: connection reset by peer";
        let engine = failed_turn_error("network", original, text, true);
        assert_eq!(engine.code, "cut_off");
        assert_eq!(
            engine.message,
            "The reply was cut off: the model engine stopped."
        );
        assert_eq!(engine.next_step, failure_next_step("cut_off", true));
        assert_eq!(engine.details, original);

        let unreadable = "The server sent a response this app could not read.";
        let server = failed_turn_error("decode", unreadable, text, false);
        assert_eq!(server.code, "cut_off");
        assert_eq!(
            server.message,
            "The reply was cut off: the connection to the server was lost."
        );
        assert_eq!(server.next_step, failure_next_step("cut_off", false));
        assert_eq!(server.details, unreadable);

        // No text: unchanged, for the same two failures.
        for (code, message, local) in [("network", original, true), ("decode", unreadable, false)] {
            let plain = failed_turn_error(code, message, "", local);
            assert_eq!(plain.code, code);
            assert_eq!(plain.message, message);
            assert_eq!(plain.next_step, failure_next_step(code, local));
            assert!(plain.details.is_empty(), "{code}: {}", plain.details);
        }
        // Text, but not a broken stream: unchanged.
        let key = "The server rejected the API key. Check the key in Settings.";
        let rejected = failed_turn_error("unauthorized", key, text, false);
        assert_eq!(rejected.code, "unauthorized");
        assert_eq!(rejected.message, key);
        assert_eq!(rejected.next_step, failure_next_step("unauthorized", false));
        assert!(rejected.details.is_empty());
    }

    /// [0.5.0 A3] Blank text is no text. A stream that broke right after a line break or some
    /// spaces shows an empty-looking reply: there is nothing to continue from and nothing the
    /// person could call "cut off", so the plain error stays, as before. Blanks followed by
    /// real text are text.
    #[test]
    fn blank_text_is_not_a_cut_off_reply() {
        let original = "Could not reach the model server: connection reset by peer";
        for blank in ["\n", " ", "\r\n", " \n\t \n"] {
            for code in ["network", "decode"] {
                for local in [true, false] {
                    let plain = failed_turn_error(code, original, blank, local);
                    assert_eq!(plain.code, code, "{blank:?} {local}");
                    assert_eq!(plain.message, original, "{blank:?} {local}");
                    assert_eq!(
                        plain.next_step,
                        failure_next_step(code, local),
                        "{blank:?} {local}"
                    );
                    assert!(plain.details.is_empty(), "{blank:?} {local}");
                }
            }
        }
        for text in ["\nThe first part", "  Hello", "x"] {
            let cut = failed_turn_error("network", original, text, false);
            assert_eq!(cut.code, "cut_off", "{text:?}");
            assert_eq!(cut.details, original, "{text:?}");
        }
    }

    /// [0.0.6] The chat takes the "Summarising…" note away when the outcome arrives, and
    /// knows the failure note, by their exact text (`src/store/app.ts`): the webview's copies
    /// must be the loop's notes word for word, or the "Summarising…" note would stay beside
    /// the outcome.
    #[test]
    fn the_chat_knows_the_loops_summary_notes_word_for_word() {
        let app = include_str!("../../src/store/app.ts").replace("\r\n", "\n");
        let quoted = |note: &str| {
            let at = app.find(&format!("\"{note}\""));
            assert!(at.is_some(), "src/store/app.ts lacks {note:?}");
        };
        quoted(agent::turn::SUMMARISING_NOTE);
        quoted(agent::turn::SUMMARY_FAILED_NOTE);
        assert!(app.contains(&format!(
            "const SUMMARISING_NOTE = \"{}\";",
            agent::turn::SUMMARISING_NOTE
        )));
    }

    /// A call that did not run has no output; the card shows the app's reason instead of
    /// an empty box under "Failed".
    #[test]
    fn a_call_that_did_not_run_shows_its_reason() {
        let call = CallRecord {
            id: "c1".into(),
            name: "git_push".into(),
            arguments: Map::new(),
            recovered: false,
        };
        let refused = ResultRecord::synthetic(
            &call,
            CallStatus::Error,
            vec!["Invalid arguments for git_push: unexpected field \"path\".".into()],
        );
        assert_eq!(
            shown_result_text(&refused),
            "Invalid arguments for git_push: unexpected field \"path\"."
        );
        // Output wins when there is any; notes then are for the model (truncation and so on).
        let mut ran = refused.clone();
        ran.text = "pushed".into();
        assert_eq!(shown_result_text(&ran), "pushed");
        let mut two = refused;
        two.notes.push("Second note.".into());
        assert!(shown_result_text(&two).ends_with("\nSecond note."));
    }

    #[test]
    fn agent_messages_are_stored_with_their_parts() {
        let call = CallRecord {
            id: "c1".into(),
            name: "read_file".into(),
            arguments: serde_json::from_value(json!({"path": "a.txt"})).unwrap(),
            recovered: false,
        };
        let msg = HistoryMessage {
            role: Role::Assistant,
            parts: vec![
                Part::Text("Reading it.".into()),
                Part::ToolCalls(vec![call.clone()]),
            ],
            reasoning: None,
            id: None,
        };
        let content = content_of(&msg);
        assert_eq!(content[0], json!({"type": "text", "text": "Reading it."}));
        assert_eq!(content[1]["type"], "tool_calls");
        let back: Vec<CallRecord> = serde_json::from_value(content[1]["calls"].clone()).unwrap();
        assert_eq!(back, vec![call]);
        assert_eq!(search_text_of(&msg), "Reading it.");
    }

    #[test]
    fn decisions_map_to_audit_values() {
        assert_eq!(
            decision_name(&CallDecision::AllowedOnce).1,
            store::AuditDecision::AllowOnce
        );
        assert_eq!(
            decision_name(&CallDecision::AllowedByGrant).1,
            store::AuditDecision::AllowedByGrant
        );
        let (_, d, note) = decision_name(&CallDecision::Denied {
            note: Some("no".into()),
        });
        assert_eq!(
            (d, note.as_deref()),
            (store::AuditDecision::Denied, Some("no"))
        );
        assert_eq!(
            decision_name(&CallDecision::Cancelled).1,
            store::AuditDecision::Cancelled
        );
    }

    fn action_with(scope: policy::Scope) -> policy::Action {
        policy::Action {
            server: "files".into(),
            tool: "write_file".into(),
            summary: String::new(),
            preview: String::new(),
            scope,
            risk: policy::Risk::Normal,
            read_only: false,
            outbound: false,
            keep_asking: None,
            network: false,
            hard_limit: None,
            payload: Value::Null,
        }
    }

    /// D12: revoking grants takes effect from the next tool call, also in a turn that is
    /// already running ("Forget everything I allowed in this chat", a narrowed or changed
    /// external tool).
    #[test]
    fn revoked_grants_reach_a_running_turn() {
        let grants = Arc::new(Grants::default());
        let write = policy::Scope::FileWrite {
            folder: "/work".into(),
        };
        let external = policy::Scope::ExternalAny {
            server: "weather".into(),
            tool: "forecast".into(),
        };
        grants.replace(7, &BTreeSet::from([write.clone(), external.clone()]));
        grants.replace(8, &BTreeSet::from([write.clone()]));
        let gate = AppPolicy::for_chat(grants.clone(), 7, Arc::new(|_: &str| true));
        let asks = |d: policy::Decision| matches!(d, policy::Decision::Ask { .. });
        let decide =
            |scope: &policy::Scope| gate.decide("t", &action_with(scope.clone()), false, false);

        assert_eq!(decide(&write), policy::Decision::AllowedByGrant);
        assert_eq!(decide(&external), policy::Decision::AllowedByGrant);

        // One external tool's grants are revoked while the turn runs.
        grants.revoke_external("weather", "forecast");
        assert!(
            asks(decide(&external)),
            "a revoked tool grant still applied"
        );
        assert_eq!(decide(&write), policy::Decision::AllowedByGrant);

        // "Forget everything I allowed in this chat" while the turn runs.
        grants.replace(7, &BTreeSet::new());
        assert!(asks(decide(&write)), "a cleared grant still applied");
        // Another chat keeps its own grants.
        assert_eq!(grants.of_chat(8), BTreeSet::from([write.clone()]));

        // A grant given later in the turn ("Allow for this chat") applies to its next call.
        grants.add(7, vec![write.clone()]);
        assert_eq!(decide(&write), policy::Decision::AllowedByGrant);
        assert_eq!(grants.of_chat(8), BTreeSet::from([write.clone()]));
        // Nothing to add leaves no empty entry behind.
        grants.add(9, Vec::new());
        assert!(grants.0.lock().unwrap().get(&9).is_none());
    }

    /// [0.0.4 allow all] The chat's approval mode is read on every decision, like its
    /// grants: a switch reaches a turn that is already running, in both directions, and a
    /// helper's gate (built for the same chat, as `run_subagent` builds it) is in the same
    /// mode. Another chat is not affected, and what keeps asking asks in both modes.
    #[test]
    fn a_mode_switch_reaches_a_running_turn_and_its_helpers() {
        // Chat ids of this test alone: the modes are shared by the whole process.
        const CHAT: i64 = 904_001;
        const OTHER: i64 = 904_002;
        let grants = Arc::new(Grants::default());
        let gate_for =
            |chat: i64| AppPolicy::for_chat(grants.clone(), chat, Arc::new(|_: &str| true));
        let (gate, helper, other) = (gate_for(CHAT), gate_for(CHAT), gate_for(OTHER));
        let write = action_with(policy::Scope::FileWrite {
            folder: "/work".into(),
        });
        let delete = policy::Action {
            tool: "delete_file".into(),
            risk: policy::Risk::AlwaysAsk,
            keep_asking: Some(policy::KeepAsking::Delete),
            ..write.clone()
        };
        let asks = |d: policy::Decision| matches!(d, policy::Decision::Ask { .. });
        let still_asks = policy::Decision::Ask {
            card: policy::CardKind::OnceOnly,
            reason: policy::AskReason::StillAsksInAllowAll,
        };

        // Ask first is where every chat starts.
        assert!(asks(gate.decide("write_file", &write, false, false)));

        // The user switches the chat to Allow all while its turn runs.
        let modes = crate::approvals::modes();
        modes.set_chat(CHAT, true);
        for g in [&gate, &helper] {
            assert_eq!(
                g.decide("write_file", &write, false, false),
                policy::Decision::AllowedByMode
            );
            // A call recovered from text, after untrusted content: still a local write.
            assert_eq!(
                g.decide("write_file", &write, true, true),
                policy::Decision::AllowedByMode
            );
            assert_eq!(g.decide("delete_file", &delete, false, false), still_asks);
        }
        assert!(
            asks(other.decide("write_file", &write, false, false)),
            "another chat stays in Ask"
        );
        // A tool whose server is not ready is refused in every mode.
        let not_ready = AppPolicy::for_chat(grants.clone(), CHAT, Arc::new(|_: &str| false));
        assert!(matches!(
            not_ready.decide("write_file", &write, false, false),
            policy::Decision::Refused { .. }
        ));

        // Full access (0.0.5): nothing asks, also a delete after untrusted content, in the
        // turn and in its helper; another chat is untouched.
        modes.set_chat_mode(CHAT, crate::approvals::ApprovalMode::FullAccess);
        for g in [&gate, &helper] {
            for (tool, action) in [("write_file", &write), ("delete_file", &delete)] {
                assert_eq!(
                    g.decide(tool, action, true, true),
                    policy::Decision::AllowedByFullAccess
                );
            }
        }
        assert!(asks(other.decide("delete_file", &delete, false, false)));
        assert!(matches!(
            not_ready.decide("write_file", &write, false, false),
            policy::Decision::Refused { .. }
        ));

        // Switched back: the turn's next call asks again, and so does its helper's.
        modes.set_chat(CHAT, false);
        for g in [&gate, &helper] {
            assert!(asks(g.decide("write_file", &write, false, false)));
            assert_eq!(
                g.decide("delete_file", &delete, false, false),
                policy::Decision::Ask {
                    card: policy::CardKind::OnceOnly,
                    reason: policy::AskReason::AlwaysAsk
                }
            );
        }
    }

    /// [0.0.4 allow all] A call the mode let through is audited as such: decided by
    /// policy, shown on its tool card as "allowed by Allow all".
    #[test]
    fn a_call_allowed_by_the_mode_is_audited_as_allowed_by_allow_all() {
        let call = CallRecord {
            id: "c1".into(),
            name: "write_file".into(),
            arguments: serde_json::from_value(json!({"path": "a.txt", "content": "x"})).unwrap(),
            recovered: false,
        };
        let mut result = ResultRecord::synthetic(&call, CallStatus::Ok, Vec::new());
        result.text = "Wrote a.txt (1 bytes).".into();
        let action = action_with(policy::Scope::FileWrite {
            folder: "/work".into(),
        });
        let (label, entry) = audit_entry(
            7,
            Value::Object(call.arguments.clone()),
            &result,
            &CallDecision::AllowedByMode,
            Some(&action),
            12,
        );
        assert_eq!(label, "allowed by Allow all");
        assert_eq!(entry.decision, store::AuditDecision::AllowedByMode);
        assert_eq!(entry.decided_by, "policy");
        assert_eq!(entry.tool, "write_file");
        assert_eq!(entry.note, None);
        // [0.0.5 full access] the same decision in the table, with a note naming the mode.
        let (label, entry) = audit_entry(
            7,
            Value::Object(call.arguments.clone()),
            &result,
            &CallDecision::AllowedByFullAccess,
            Some(&action),
            12,
        );
        assert_eq!(label, "allowed by Full access");
        assert_eq!(entry.decision, store::AuditDecision::AllowedByMode);
        assert_eq!(entry.decided_by, "policy");
        assert_eq!(
            entry.note.as_deref(),
            Some(crate::approvals::FULL_ACCESS_NOTE)
        );
        // The app's own data is still recorded as needing no approval, whatever the mode.
        let (label, entry) = audit_entry(
            7,
            Value::Null,
            &result,
            &CallDecision::AllowedByGrant,
            Some(&action_with(policy::Scope::AppData)),
            1,
        );
        assert_eq!(label, "no approval needed");
        assert_eq!(entry.decision, store::AuditDecision::AllowedWithoutPrompt);
    }

    fn subagent_action() -> policy::Action {
        policy::Action {
            server: crate::subagent::SERVER_NAME.into(),
            tool: crate::subagent::TOOL_NAME.into(),
            scope: policy::Scope::Skill,
            ..action_with(policy::Scope::Skill)
        }
    }

    /// The gate tells the rest of the turn what a helper started now must inherit: that
    /// untrusted content is in the turn (it stays so), and whether the `run_subagent`
    /// call being decided was recovered from text.
    #[test]
    fn the_gate_records_what_a_helper_inherits() {
        let shared = Arc::new(TurnShared::default());
        let gate = AppPolicy::for_chat(Arc::new(Grants::default()), 7, Arc::new(|_: &str| true))
            .sharing(shared.clone());
        let read = action_with(policy::Scope::FileRead {
            folder: "/work".into(),
        });
        let none = crate::subagent::Inherited::default();
        assert_eq!(shared.inherited(), none);

        // `run_subagent` itself never asks, recovered or not, untrusted or not.
        assert_eq!(
            gate.decide("run_subagent", &subagent_action(), false, false),
            policy::Decision::AllowedByGrant
        );
        assert_eq!(shared.inherited(), none);
        assert_eq!(
            gate.decide("run_subagent", &subagent_action(), true, false),
            policy::Decision::AllowedByGrant
        );
        assert!(shared.inherited().recovered);
        // The next, native, call to it clears that; another tool's call does not set it.
        gate.decide("read_file", &read, true, false);
        assert!(shared.inherited().recovered);
        gate.decide("run_subagent", &subagent_action(), false, false);
        assert_eq!(shared.inherited(), none);
        gate.decide("read_file", &read, true, false);
        assert_eq!(shared.inherited(), none);

        // Untrusted content stays in the turn once the loop has said so.
        gate.decide("read_file", &read, false, true);
        gate.decide("read_file", &read, false, false);
        assert_eq!(
            shared.inherited(),
            crate::subagent::Inherited {
                untrusted: true,
                recovered: false
            }
        );
    }

    /// `run_subagent` is audited like a skill call: allowed without a prompt, not as a
    /// grant. Its row is written when the helper starts and matched to the call by id.
    #[test]
    fn a_subagent_call_is_audited_as_needing_no_approval() {
        let call = CallRecord {
            id: "c9".into(),
            name: "run_subagent".into(),
            arguments: serde_json::from_value(json!({"task": "Read it."})).unwrap(),
            recovered: false,
        };
        let mut result = ResultRecord::synthetic(&call, CallStatus::Ok, Vec::new());
        result.text = "the secret word is heron".into();
        let (label, entry) = audit_entry(
            7,
            Value::Object(call.arguments.clone()),
            &result,
            &CallDecision::AllowedByGrant,
            Some(&subagent_action()),
            1200,
        );
        assert_eq!(label, "no approval needed");
        assert_eq!(entry.decision, store::AuditDecision::AllowedWithoutPrompt);
        assert_eq!(entry.server, "subagents");
        assert_eq!(entry.tool, "run_subagent");
        assert_eq!(entry.decided_by, "policy");
        assert_eq!(entry.arguments, json!({"task": "Read it."}));
        let outcome = entry.result.expect("a result");
        assert_eq!(outcome.status, "ok");
        assert_eq!(outcome.summary.as_deref(), Some("the secret word is heron"));
        // An ordinary grant is still a grant.
        let (label, entry) = audit_entry(
            7,
            Value::Null,
            &result,
            &CallDecision::AllowedByGrant,
            Some(&action_with(policy::Scope::Screenshots)),
            1,
        );
        assert_eq!(label, "allowed by an earlier grant");
        assert_eq!(entry.decision, store::AuditDecision::AllowedByGrant);

        // The row opened for a call is taken once, and only by that call.
        let shared = TurnShared::default();
        assert_eq!(shared.take_open_audit("c9"), None);
        *shared.open_audit.lock().unwrap() = Some(("c9".into(), store::AuditId(3)));
        assert_eq!(shared.take_open_audit("other"), None);
        assert_eq!(shared.take_open_audit("c9"), Some(store::AuditId(3)));
        assert_eq!(shared.take_open_audit("c9"), None);
    }

    /// ARCHITECTURE.md 9.3: the chosen working folder is used only while it is still
    /// approved; otherwise the first approved folder, as when none was chosen.
    #[test]
    fn a_revoked_working_folder_is_not_used() {
        let approved = vec!["/work/a".to_string(), "/work/b".to_string()];
        assert_eq!(
            working_folder_for(Some("/work/b"), &approved).as_deref(),
            Some("/work/b")
        );
        assert_eq!(
            working_folder_for(None, &approved).as_deref(),
            Some("/work/a")
        );
        assert_eq!(
            working_folder_for(Some("/work/revoked"), &approved).as_deref(),
            Some("/work/a"),
            "a folder that is no longer approved was used"
        );
        assert_eq!(working_folder_for(Some("/work/revoked"), &[]), None);
        assert_eq!(working_folder_for(None, &[]), None);
    }

    #[test]
    fn roles_round_trip() {
        for r in [Role::System, Role::User, Role::Assistant, Role::Tool] {
            assert_eq!(role_of(store_role(r)), r);
        }
    }

    /// [0.0.6, 0.6.0 C18] "How long it may think" is read in the shared assembly (so the Context
    /// tab shows the request a turn sends) via `resolve_turn_thinking_limit` (per-chat level wins,
    /// else a local model's load settings), before its tested settings are applied; a helper's
    /// input is a copy of the turn's. (The assembly needs the running app, so this reads its
    /// source.)
    #[test]
    fn the_thinking_limit_is_read_for_every_turn_of_a_local_model() {
        let source = include_str!("turns.rs").replace("\r\n", "\n");
        let start = source
            .find("pub(crate) async fn assemble(")
            .expect("assemble");
        let end = start + source[start..].find("\n}\n").expect("end of assemble");
        let body = &source[start..end];
        let at = body
            .find("resolve_turn_thinking_limit(&state.store, &req.model_ref, &chat_prefs).await;")
            .expect("the limit is filled in the assembly");
        let profile = body
            .find("crate::evals::profile::apply_to_turn(")
            .expect("tested settings");
        assert!(at < profile, "read after the tested settings");
        let helper_start = source
            .find("\npub(crate) async fn resolve_turn_thinking_limit(")
            .expect("resolve_turn_thinking_limit");
        let helper_end = helper_start
            + source[helper_start..]
                .find("\n}\n")
                .expect("end of resolve_turn_thinking_limit");
        let helper = &source[helper_start..helper_end];
        assert!(
            helper.contains("model_ref.strip_prefix(\"local:\")")
                && helper.contains("crate::load_settings::thinking_with(store, path).await"),
            "local models fall back to their load settings"
        );
        let run = source.find("pub async fn run(").expect("run");
        let run = &source[run..run + source[run..].find("\n}\n").expect("end of run")];
        assert!(run.contains("let mut helper_input = input.clone();"));
    }

    /// [0.5.0 A7] A turn for a model whose server turned the tools of connected servers down
    /// starts without them: the flag is set in the shared assembly (so the Context tab shows
    /// the turn's own request, and a helper's input, a copy of the turn's, agrees), and a turn
    /// that finds a server turning them down remembers the model once it is over. (The turn
    /// needs the running app, so this reads its source.)
    #[test]
    fn a_turn_starts_without_the_tools_a_server_turned_down() {
        let source = include_str!("turns.rs").replace("\r\n", "\n");
        let flat = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let start = source
            .find("pub(crate) async fn assemble(")
            .expect("assemble");
        let end = start + source[start..].find("\n}\n").expect("end of assemble");
        let body = &source[start..end];
        // A statement of the function itself, not inside `if turn { .. }`: a preview has it too.
        let at = body
            .find("\n    input.start_without_external_tools =")
            .expect("the flag is set in the assembly, outside any branch");
        let input = body
            .find("agent::turn::TurnInput::new(")
            .expect("the input is made");
        assert!(input < at, "set before the input exists");
        assert!(
            flat(&body[at..]).starts_with(
                "input.start_without_external_tools = \
                 crate::tools_refused::is_refused(&state.tools_refused, &req.model_ref);"
            ),
            "the flag is not read from the set by the turn's model"
        );
        let run = source.find("pub async fn run(").expect("run");
        let run = &source[run..run + source[run..].find("\n}\n").expect("end of run")];
        let assembled = run.find("assemble(app").expect("the assembly");
        let helper = run
            .find("let mut helper_input = input.clone();")
            .expect("the helper's copy");
        assert!(
            assembled < helper,
            "the helper's copy is made before the assembly"
        );
        let ran = run
            .find("agent::turn::run_turn(deps, input, cancel).await;")
            .expect("the turn runs");
        let after = flat(&run[ran..]);
        let told = after
            .find("crate::tools_refused::remember(app, &state.tools_refused, &req.model_ref);")
            .expect("the refusal is remembered after the turn");
        assert!(
            after[..told]
                .trim_end()
                .ends_with("if outcome.external_tools_rejected {"),
            "remembered whether or not a server turned the tools down"
        );
    }

    /// [0.0.5 memory] A turn that answers a message with a document cut to fit tells the
    /// user so when it starts; a message whose documents fit, or one from the model, does not.
    /// [0.0.6] In each approval mode (D12), read as `assemble` reads it: Ask first and Allow
    /// all name the chat's folders; Full access, whose file tools reach the whole computer,
    /// does not narrow it to them.
    #[test]
    fn a_turn_tells_the_user_which_documents_were_cut() {
        let message = |role, content| store::Message {
            id: store::MessageId(4),
            chat_id: store::ChatId(1),
            parent_id: None,
            role,
            content,
            reasoning: None,
            status: store::MessageStatus::Complete,
            model_ref: None,
            prompt_tokens: None,
            completion_tokens: None,
            tokens_per_second: None,
            thinking_ms: None,
            error: None,
            search_text: String::new(),
            created_at: 0,
        };
        let cut = json!([
            {"type": "text", "text": "summarise this"},
            {"type": "document", "attachment_id": 9, "name": "minutes.txt", "cut": {"kept": 4_914, "total": 49_140}}
        ]);
        let modes = crate::approvals::ApprovalModes::default();
        for (mode, folders) in [
            (crate::approvals::ApprovalMode::Ask, true),
            (crate::approvals::ApprovalMode::AllowAll, true),
            (crate::approvals::ApprovalMode::FullAccess, false),
        ] {
            modes.set_chat_mode(1, mode);
            let full_access = modes.full_access(1);
            let notes =
                cut_document_notes(Some(&message(store::Role::User, cut.clone())), full_access);
            assert_eq!(notes.len(), 1, "{mode:?}");
            assert!(
                notes[0].starts_with(
                    "Only the first part of minutes.txt was sent (about 10%), because the \
                     whole file is more than the model can remember at once. "
                ),
                "{mode:?}: {}",
                notes[0]
            );
            assert_eq!(
                notes[0].ends_with(
                    "If the file is in one of this chat's folders, the model can read the rest \
                     itself."
                ),
                folders,
                "{mode:?}: {}",
                notes[0]
            );
            assert_eq!(
                notes[0].ends_with(
                    "Full access is on, so the model can read the rest itself if it finds the \
                     file on this computer."
                ),
                !folders,
                "{mode:?}: {}",
                notes[0]
            );
            let whole = json!([{"type": "document", "attachment_id": 9, "name": "minutes.txt"}]);
            assert!(
                cut_document_notes(Some(&message(store::Role::User, whole)), full_access)
                    .is_empty()
            );
            assert!(
                cut_document_notes(
                    Some(&message(store::Role::Assistant, cut.clone())),
                    full_access
                )
                .is_empty()
            );
            assert!(cut_document_notes(None, full_access).is_empty());
        }
    }

    fn card(id: &str, chat_id: i64, card: policy::CardKind) -> ApprovalDto {
        ApprovalDto {
            id: id.into(),
            chat_id,
            call_id: format!("call-{id}"),
            server: "builtin".into(),
            tool: "run_command".into(),
            summary: format!("Run a command ({id})"),
            preview: "ls".into(),
            card,
            reason: policy::AskReason::Normal,
            keep_asking: None,
        }
    }

    /// [0.0.7 P6] The bug: a card waiting when the window reloaded was lost (Rust kept only
    /// its answer channel), so the reply showed as running and waited until Stop. The cards
    /// waiting now are kept as the window was sent them, oldest first, until answered.
    #[test]
    fn the_cards_waiting_are_kept_for_a_window_that_reloads() {
        let pending = PendingApprovals::default();
        assert!(pending.cards().is_empty());
        let mut answers = Vec::new();
        for (id, chat, kind) in [
            ("b", 3, policy::CardKind::Grantable),
            ("a", 4, policy::CardKind::OnceOnly),
            ("c", 3, policy::CardKind::OnceOnly),
        ] {
            let (tx, rx) = tokio::sync::oneshot::channel();
            answers.push(rx);
            pending
                .0
                .lock()
                .unwrap()
                .insert(id.into(), PendingCard::new(tx, card(id, chat, kind)));
        }
        let cards = pending.cards();
        let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "c"], "in the order they came");
        assert_eq!(cards[0].chat_id, 3);
        assert_eq!(cards[0].summary, "Run a command (b)");
        // The buttons still follow the card that was sent.
        let m = pending.0.lock().unwrap();
        assert!(m["b"].grantable && !m["a"].grantable);
        drop(m);
        // An answered card is gone.
        let answered = pending.0.lock().unwrap().remove("a").unwrap();
        let _ = answered.tx.send(Approval::AllowOnce);
        let ids: Vec<String> = pending.cards().into_iter().map(|c| c.id).collect();
        assert_eq!(ids, vec!["b".to_string(), "c".to_string()]);
        // As the webview reads it (src/lib/types.ts `ApprovalRequest`).
        let json = serde_json::to_value(&pending.cards()[0]).unwrap();
        assert_eq!(json["chatId"], 3);
        assert_eq!(json["callId"], "call-b");
        assert_eq!(json["card"], "grantable");
    }

    /// [0.0.7 P6] `pending_approvals` is the main window's alone: granted there only,
    /// registered, and it checks the calling window first, like its neighbours. The webview
    /// calls it by this name.
    #[test]
    fn pending_approvals_is_for_the_main_window_only() {
        assert!(include_str!("../capabilities/main.json").contains("\"allow-pending-approvals\""));
        for other in [
            include_str!("../capabilities/overlay.json"),
            include_str!("../capabilities/indicator.json"),
        ] {
            assert!(!other.contains("pending-approvals"));
        }
        assert!(
            include_str!("../commands.list")
                .lines()
                .any(|l| l.trim() == "pending_approvals")
        );
        assert!(include_str!("lib.rs").contains("turns::pending_approvals,"));
        let body = include_str!("turns.rs")
            .split_once("pub fn pending_approvals(")
            .unwrap()
            .1;
        let body = body.split_once('{').unwrap().1;
        let first = body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap();
        assert_eq!(first, "crate::commands::only_main_window(window.label())?;");
        assert!(
            include_str!("../../src/lib/ipc.ts")
                .contains("invoke<ApprovalRequest[]>(\"pending_approvals\")")
        );
    }

    fn test_turn_input(model: &str) -> agent::turn::TurnInput {
        agent::turn::TurnInput::new(
            Vec::new(),
            agent::turn::ModelCaps::default(),
            agent::turn::RequestTemplate {
                model: model.into(),
                ..Default::default()
            },
        )
    }

    #[test]
    fn a_temperature_set_here_wins_over_the_profile() {
        let mut input = test_turn_input("local");
        let choice = crate::load_settings::SamplingChoice::with_temperature(Some(0.3), None);
        apply_local_sampling("local:/models/qwen.gguf", &choice, &mut input);
        let profile = crate::evals::profile::Defaults {
            thinking: Some(true),
            temperature: Some(0.9),
        };
        crate::evals::profile::apply_to_input(&mut input, Some(&profile), false);
        assert_eq!(input.template.temperature, Some(0.3));
    }

    #[test]
    fn a_temperature_reset_lets_the_profile_apply() {
        let mut input = test_turn_input("local");
        let choice = crate::load_settings::SamplingChoice::default();
        apply_local_sampling("local:/models/qwen.gguf", &choice, &mut input);
        let profile = crate::evals::profile::Defaults {
            thinking: None,
            temperature: Some(0.7),
        };
        crate::evals::profile::apply_to_input(&mut input, Some(&profile), false);
        assert_eq!(input.template.temperature, Some(0.7));
    }

    #[test]
    fn the_makers_value_is_shown_but_not_sent() {
        // Catalog holds a maker recommendation (e.g. 0.6), but when neither the user nor
        // a Model check profile sets a temperature, the request carries no temperature.
        let rec = crate::load_settings::recommended_temp(Some(0.6), None).unwrap();
        assert_eq!(rec.temperature, 0.6);
        assert_eq!(rec.from, crate::load_settings::RecommendedFrom::Maker);
        let mut input = test_turn_input("local");
        apply_local_sampling(
            "local:/models/qwen.gguf",
            &crate::load_settings::SamplingChoice::default(),
            &mut input,
        );
        crate::evals::profile::apply_to_input(&mut input, None, false);
        assert_eq!(input.template.temperature, None);
    }

    #[test]
    fn avoid_repeating_adds_repeat_penalty_for_local_models_only() {
        let on = crate::load_settings::SamplingChoice {
            temperature_tenths: None,
            avoid_repeating: Some(true),
        };
        let off = crate::load_settings::SamplingChoice {
            temperature_tenths: None,
            avoid_repeating: Some(false),
        };
        let mut local_on = test_turn_input("local");
        apply_local_sampling("local:/models/qwen.gguf", &on, &mut local_on);
        assert_eq!(
            local_on.template.extra.get("repeat_penalty"),
            Some(&serde_json::json!(1.1))
        );

        let mut local_off = test_turn_input("local");
        apply_local_sampling("local:/models/qwen.gguf", &off, &mut local_off);
        assert_eq!(
            local_off.template.extra.get("repeat_penalty"),
            Some(&serde_json::json!(1.0))
        );

        let mut remote = test_turn_input("gpt-4o");
        apply_local_sampling("remote:1:gpt-4o", &on, &mut remote);
        assert!(!remote.template.extra.contains_key("repeat_penalty"));
        assert_eq!(remote.template.temperature, None);
    }

    #[tokio::test]
    async fn a_chat_level_wins_over_the_model_setting() {
        let store = store::Store::open_in_memory().unwrap();
        let file = std::env::temp_dir().join(format!(
            "harnessui-c18-chat-wins-{}.gguf",
            std::process::id()
        ));
        std::fs::write(&file, b"gguf").unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        crate::load_settings::save_overrides(
            &store,
            &name,
            4,
            &crate::load_settings::ModelLoadSettings {
                thinking_limit: crate::load_settings::ThinkingChoice::Short,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let prefs = ChatTools {
            thinking_level: Some(agent::ThinkingLimit::Long),
            ..Default::default()
        };
        let model_ref = format!("local:{}", file.display());
        let got = resolve_turn_thinking_limit(&store, &model_ref, &prefs).await;
        let _ = std::fs::remove_file(&file);
        assert_eq!(got, agent::ThinkingLimit::Long);
    }

    #[tokio::test]
    async fn the_model_setting_applies_when_the_chat_has_none() {
        let store = store::Store::open_in_memory().unwrap();
        let file = std::env::temp_dir().join(format!(
            "harnessui-c18-model-fallback-{}.gguf",
            std::process::id()
        ));
        std::fs::write(&file, b"gguf").unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        crate::load_settings::save_overrides(
            &store,
            &name,
            4,
            &crate::load_settings::ModelLoadSettings {
                thinking_limit: crate::load_settings::ThinkingChoice::Short,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let prefs = ChatTools::default();
        let model_ref = format!("local:{}", file.display());
        let got = resolve_turn_thinking_limit(&store, &model_ref, &prefs).await;
        let _ = std::fs::remove_file(&file);
        assert_eq!(got, agent::ThinkingLimit::Short);
    }

    #[tokio::test]
    async fn an_endpoint_chat_gets_its_level() {
        let store = store::Store::open_in_memory().unwrap();
        let with_level = ChatTools {
            thinking_level: Some(agent::ThinkingLimit::Medium),
            ..Default::default()
        };
        assert_eq!(
            resolve_turn_thinking_limit(&store, "remote:1:claude-opus-4-6", &with_level).await,
            agent::ThinkingLimit::Medium
        );
        assert_eq!(
            resolve_turn_thinking_limit(&store, "remote:1:claude-opus-4-6", &ChatTools::default())
                .await,
            agent::ThinkingLimit::NoLimit
        );
    }

    #[test]
    fn chat_tools_without_keep_signins_read_as_false() {
        let old: ChatTools = serde_json::from_str(r#"{"thinkingOff":true}"#).unwrap();
        assert!(!old.browser_keep_signins);
        assert!(old.thinking_off);
        // When false, it is omitted from serialized JSON so old rows stay clean.
        let json = serde_json::to_value(&old).unwrap();
        assert!(json.get("browserKeepSignins").is_none());
        // When true, it round-trips.
        let keep = ChatTools {
            browser_keep_signins: true,
            ..Default::default()
        };
        let v = serde_json::to_value(&keep).unwrap();
        assert_eq!(v["browserKeepSignins"], serde_json::json!(true));
        let back: ChatTools = serde_json::from_value(v).unwrap();
        assert!(back.browser_keep_signins);
    }

    #[test]
    fn thinking_time_is_from_first_reasoning_to_first_answer_delta() {
        use std::time::{Duration, Instant};
        let base = Instant::now();
        let mut clock = ThinkingClock::default();
        // First reasoning at +100ms, more reasoning at +500ms, first answer at +12_100ms,
        // more answer at +20_000ms -> thinking time is 12_000ms.
        clock.on_reasoning_at(base + Duration::from_millis(100));
        clock.on_reasoning_at(base + Duration::from_millis(500));
        clock.on_answer_at(base + Duration::from_millis(12_100));
        clock.on_answer_at(base + Duration::from_millis(20_000));
        assert_eq!(clock.finish_message(), Some(12_000));

        // No reasoning leaves None.
        clock.on_answer_at(base + Duration::from_millis(21_000));
        assert_eq!(clock.finish_message(), None);

        // Reasoning with no answer piece measures to the end of reasoning.
        clock.on_reasoning_at(base + Duration::from_millis(1_000));
        clock.on_reasoning_at(base + Duration::from_millis(1_400));
        assert_eq!(clock.finish_message(), Some(400));

        // Stopped while thinking measures to the stop instant.
        clock.on_reasoning_at(base + Duration::from_millis(2_000));
        assert_eq!(
            clock.finish_stopped_at(base + Duration::from_millis(5_500)),
            Some(3_500)
        );
    }
}

/// [0.6.0 C18] Resolves the turn's thinking limit: the chat's own level wins for every
/// model (local or endpoint); without one, a local model uses its per-model/default setting
/// and an endpoint gets no limit.
pub(crate) async fn resolve_turn_thinking_limit(
    store: &store::Store,
    model_ref: &str,
    chat_prefs: &ChatTools,
) -> agent::ThinkingLimit {
    if let Some(level) = chat_prefs
        .thinking_level
        .filter(|l| *l != agent::ThinkingLimit::NoLimit)
    {
        return level;
    }
    if let Some(path) = model_ref.strip_prefix("local:") {
        crate::load_settings::thinking_with(store, path).await
    } else {
        agent::ThinkingLimit::NoLimit
    }
}

/// [0.6.0 C17] Applies the local model's per-model sampling choice ("How it answers")
/// to the turn's request template, before Model check's profile runs.
///
/// - Temperature: written before `evals::profile::apply_to_turn` so the user's choice
///   wins over a profile; when unset, the profile (or nothing) applies.
/// - Avoid repeating: sets `extra["repeat_penalty"]` to `1.1` (on) or `1.0` (off) for
///   local models only.
pub(crate) fn apply_local_sampling(
    model_ref: &str,
    choice: &crate::load_settings::SamplingChoice,
    input: &mut agent::turn::TurnInput,
) {
    if !model_ref.starts_with("local:") {
        return;
    }
    if let Some(temp) = choice.temperature() {
        input.template.temperature = Some(temp);
    }
    if let Some(avoid) = choice.avoid_repeating {
        let penalty = if avoid { 1.1 } else { 1.0 };
        input
            .template
            .extra
            .insert("repeat_penalty".to_string(), serde_json::json!(penalty));
    }
}

#[cfg(test)]
mod computer_failure_tests {
    use super::failed_turn_error_for_computer;
    use crate::connect::tunnel::CutOffCause;
    use crate::connect::words;

    #[test]
    fn computer_failures_never_point_to_endpoints_and_use_plain_advice() {
        let unreach = failed_turn_error_for_computer(
            "computer_unreachable",
            &words::err_unreachable("Gaming PC"),
            "",
            "Gaming PC",
            None,
        );
        assert_eq!(unreach.code, "computer_unreachable");
        assert_eq!(unreach.next_step, words::UNREACHABLE_NEXT);
        assert!(unreach.next_step.contains("Regenerate"));
        assert!(!unreach.next_step.contains("Settings → Endpoints"));

        for (code, msg) in [
            ("computer_not_sharing", words::err_not_sharing("Gaming PC")),
            ("computer_not_allowed", words::err_not_allowed("Gaming PC")),
            ("computer_removed", words::err_removed("Gaming PC")),
            ("computer_newer", words::err_newer("Gaming PC")),
            ("computer_older", words::err_older("Gaming PC")),
            ("computer_busy", words::err_busy("Gaming PC")),
        ] {
            let err = failed_turn_error_for_computer(code, &msg, "", "Gaming PC", None);
            assert_eq!(err.code, code);
            assert_eq!(err.message, msg);
            assert!(err.next_step.is_empty(), "{code}: {}", err.next_step);
        }

        let key_err = failed_turn_error_for_computer("keychain", "missing", "", "Gaming PC", None);
        assert_eq!(key_err.next_step, words::TUNNEL_KEY_MISSING);
        assert!(key_err.next_step.contains("Settings → My computers"));
        assert!(!key_err.next_step.contains("Settings → Endpoints"));
    }

    #[test]
    fn computer_cut_off_keeps_cut_off_code_for_continue_and_names_cause() {
        let switched = failed_turn_error_for_computer(
            "network",
            "stream reset",
            "Half an answer",
            "Gaming PC",
            Some(CutOffCause::ModelChanged),
        );
        assert_eq!(switched.code, "cut_off");
        assert_eq!(switched.message, words::model_changed("Gaming PC"));
        assert!(switched.next_step.contains("Continue"));
        assert!(!switched.next_step.contains("Settings → Endpoints"));

        let stopped = failed_turn_error_for_computer(
            "network",
            "stream reset",
            "Half an answer",
            "Gaming PC",
            Some(CutOffCause::StoppedThere),
        );
        assert_eq!(stopped.code, "cut_off");
        assert_eq!(stopped.message, words::stopped_there("Gaming PC"));
        assert!(stopped.next_step.contains("Continue"));
        assert!(!stopped.next_step.contains("Settings → Endpoints"));
    }
}

#[cfg(test)]
mod internet_approval_tests {
    use super::*;

    #[test]
    fn internet_answer_on_a_card_without_internet_is_allow_once() {
        // On a NeedsInternet card, allowInternetOnce is accepted.
        assert_eq!(
            clamp_approval_for_card("allowInternetOnce", None, false, true).unwrap(),
            Approval::AllowInternetOnce
        );
        // On a Normal/AlwaysAsk card (needs_internet == false), forged allowInternetOnce
        // is downgraded to plain AllowOnce.
        assert_eq!(
            clamp_approval_for_card("allowInternetOnce", None, false, false).unwrap(),
            Approval::AllowOnce
        );
        assert_eq!(
            clamp_approval_for_card("allowInternetOnce", None, true, false).unwrap(),
            Approval::AllowOnce
        );
        // allowForChat on a once-only internet card is still downgraded to AllowOnce.
        assert_eq!(
            clamp_approval_for_card("allowForChat", None, false, true).unwrap(),
            Approval::AllowOnce
        );
    }

    #[test]
    fn the_audit_row_says_what_the_person_granted_not_what_the_model_asked() {
        let make_action = |risk: policy::Risk| policy::Action {
            server: "terminal".into(),
            tool: "run_command".into(),
            summary: "Run: curl https://example.com".into(),
            preview: "$ curl https://example.com\nin /proj".into(),
            scope: policy::Scope::Command {
                program: "/usr/bin/curl".into(),
                args: vec!["https://example.com".into()],
                cwd: "/proj".into(),
            },
            risk,
            read_only: false,
            outbound: true,
            keep_asking: None,
            network: true,
            hard_limit: None,
            payload: Value::Null,
        };
        let args_with_internet = json!({ "command": "curl https://example.com", "internet": true });
        let call = agent::history::CallRecord {
            id: "c1".into(),
            name: "run_command".into(),
            arguments: args_with_internet.as_object().unwrap().clone(),
            recovered: false,
        };
        let result = ResultRecord::synthetic(&call, CallStatus::Ok, Vec::new());

        // 1. Model passed internet: true, user chose plain Allow once -> risk is
        //    `needsinternet`, no internet note, arguments unchanged.
        let (label_no, entry_no) = audit_entry(
            1,
            args_with_internet.clone(),
            &result,
            &CallDecision::AllowedOnce,
            Some(&make_action(policy::Risk::NeedsInternet)),
            50,
        );
        assert_eq!(label_no, "allowed once");
        assert_eq!(entry_no.decision, store::AuditDecision::AllowOnce);
        assert_eq!(entry_no.risk, "needsinternet");
        assert_eq!(entry_no.note, None);
        assert_eq!(entry_no.arguments, args_with_internet);

        // 2. Model passed internet: true, user chose Allow once with internet -> risk is
        //    `internetallowed`, INTERNET_NOTE set, label "allowed once with internet".
        let (label_yes, entry_yes) = audit_entry(
            1,
            args_with_internet.clone(),
            &result,
            &CallDecision::AllowedOnce,
            Some(&make_action(policy::Risk::InternetAllowed)),
            50,
        );
        assert_eq!(label_yes, "allowed once with internet");
        assert_eq!(entry_yes.decision, store::AuditDecision::AllowOnce);
        assert_eq!(entry_yes.risk, "internetallowed");
        assert_eq!(
            entry_yes.note.as_deref(),
            Some(crate::approvals::INTERNET_NOTE)
        );
        assert_eq!(entry_yes.arguments, args_with_internet);

        // 3. Install list raised the card without `internet: true`, user chose Allow once
        //    with internet -> still gets `internetallowed` and INTERNET_NOTE.
        let args_install = json!({ "command": "npm install" });
        let (label_inst, entry_inst) = audit_entry(
            1,
            args_install.clone(),
            &result,
            &CallDecision::AllowedOnce,
            Some(&make_action(policy::Risk::InternetAllowed)),
            50,
        );
        assert_eq!(label_inst, "allowed once with internet");
        assert_eq!(entry_inst.risk, "internetallowed");
        assert_eq!(
            entry_inst.note.as_deref(),
            Some(crate::approvals::INTERNET_NOTE)
        );
        assert_eq!(entry_inst.arguments, args_install);
    }
}
