//! Pinned instructions (0.0.4): short texts the user keeps in front of the model, for one
//! chat or for every chat. They follow the system prompt in every request of a turn
//! (`agent::prompt`), so trimming and summarising never remove them.
//!
//! What must hold:
//!
//! - A pin is an instruction from the user, and only the user makes or changes one: the
//!   commands below, which are granted to the main window alone and check that it is the
//!   caller. They take the text the user typed in the Context tab. No tool reaches this
//!   module (there is no tool for pins), nothing the model writes is read here, and no
//!   other module writes a pin (a test reads the sources to keep it so).
//! - A pin changes the prompt and nothing else. Its text is stored and sent; the app never
//!   reads it for meaning. Whatever it says, approvals, grants, approved folders and tool
//!   switches stay as they are (`crates/store/src/pinned.rs` writes to one table).
//! - Pins are plain text in the app's database. The Context tab says not to put passwords
//!   or keys in one. Pin text is never logged.
//! - Limits live in the store: 20 pins that apply to a chat, 1,000 characters each, none
//!   empty. A refusal comes back as the store's own sentence.
//! - Pins are never dropped to make a request fit. A turn whose pins take more than their
//!   share of the context does not start (`pinned_do_not_fit`, with the numbers).
//! - A helper started by `run_subagent` gets the chat's pins like the chat's system
//!   prompt: `turns::run` sets them before it copies the turn's input for helpers.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Event to the main window: pins changed. The payload is the chat whose own pins
/// changed, or `null` when pins for every chat did. It carries no text; the window reads
/// the list again.
const CHANGED: &str = "pinned-changed";

/// One pin, as the Context tab or Project dialog shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDto {
    pub id: i64,
    /// The instruction. The user's own text: shown as plain text.
    pub text: String,
    /// Which chats this pin applies to: `"chat"`, `"project"`, or `"everyChat"`.
    pub scope: store::PinScope,
}

/// The pins that apply to a chat (every-chat, project, then chat's own) or a project's own pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinsDto {
    pub pins: Vec<PinDto>,
    /// The most pins that may apply to one chat.
    pub max: usize,
    /// The most characters a pin may have.
    pub max_chars: usize,
}

impl From<store::Pin> for PinDto {
    fn from(pin: store::Pin) -> Self {
        Self {
            scope: pin.scope(),
            id: pin.id,
            text: pin.text,
        }
    }
}

/// Exactly one target: a chat or a project (never both, never neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PinTarget {
    Chat(i64),
    Project(i64),
}

impl PinTarget {
    fn from_options(chat_id: Option<i64>, project_id: Option<i64>) -> AppResult<Self> {
        match (chat_id, project_id) {
            (Some(c), None) => Ok(Self::Chat(c)),
            (None, Some(p)) => Ok(Self::Project(p)),
            _ => Err(AppError::bad_request(
                "Pass either chatId or projectId, not both.",
            )),
        }
    }
}

/// A store error as the Context tab shows it. A refusal (an empty or over-long pin, too
/// many pins) is the store's own sentence and is not written to the log: it can name a
/// chat, and it is not a fault of the app.
fn shown(error: store::StoreError) -> AppError {
    match error {
        store::StoreError::InvalidInput(message) => AppError {
            code: "pinned_refused".into(),
            message,
            next_step: String::new(),
            details: String::new(),
        },
        store::StoreError::NotFound { what: "chat", .. } => {
            AppError::bad_request("That chat no longer exists.")
        }
        store::StoreError::NotFound {
            what: "project", ..
        } => AppError::bad_request("That project no longer exists."),
        store::StoreError::NotFound {
            what: "message", ..
        } => AppError::bad_request("Only a message you wrote in this chat can be pinned."),
        store::StoreError::NotFound { .. } => AppError::not_found("pinned instruction"),
        other => other.into(),
    }
}

/// Only the main window may change a pin (the capability files grant these commands to
/// it alone; this is the same rule checked again where the change is made).
fn only_main_window(label: &str) -> AppResult<()> {
    if label == crate::MAIN_WINDOW {
        Ok(())
    } else {
        Err(AppError::bad_request(
            "Only the main window can read or change pinned instructions.",
        ))
    }
}

async fn listing(store: &store::Store, chat_id: i64) -> AppResult<PinsDto> {
    listing_for(store, PinTarget::Chat(chat_id)).await
}

async fn listing_for(store: &store::Store, target: PinTarget) -> AppResult<PinsDto> {
    let pins = match target {
        PinTarget::Chat(chat_id) => store
            .pins_for_chat(store::ChatId(chat_id))
            .await
            .map_err(shown)?,
        PinTarget::Project(project_id) => store
            .pins_for_project(store::ProjectId(project_id))
            .await
            .map_err(shown)?,
    };
    Ok(PinsDto {
        pins: pins.into_iter().map(PinDto::from).collect(),
        max: store::MAX_PINS_PER_CHAT,
        max_chars: store::MAX_PIN_CHARS,
    })
}

/// [0.4.0 A3] Gives the chat `to` the pins that were written for the chat `from` only, in
/// their order (a pin for every chat applies to it by itself). The text is the user's own, as
/// stored: nothing but the user's pins is copied, and only for a chat the user continued.
pub(crate) async fn copy_chat_pins(
    store: &store::Store,
    from: store::ChatId,
    to: store::ChatId,
) -> AppResult<()> {
    for pin in store.pins_for_chat(from).await.map_err(shown)? {
        if pin.chat_id.is_some() {
            store.add_pin(to, false, pin.text).await.map_err(shown)?;
        }
    }
    Ok(())
}

/// A pin written for the tests of other modules, which may not name the store's writers.
#[cfg(test)]
pub(crate) async fn pin_for_test(
    store: &store::Store,
    chat: store::ChatId,
    every_chat: bool,
    text: &str,
) {
    store
        .add_pin(chat, every_chat, text.to_owned())
        .await
        .unwrap();
}

/// [`pin_for_test`] for a project's own pin.
#[cfg(test)]
pub(crate) async fn project_pin_for_test(
    store: &store::Store,
    project: store::ProjectId,
    text: &str,
) {
    store
        .add_project_pin(project, text.to_owned())
        .await
        .unwrap();
}

/// Tells the main window that pins changed: for one chat, or (`None`) for every chat.
fn tell_window(app: &AppHandle, chat_id: Option<i64>) {
    let _ = app.emit_to(crate::MAIN_WINDOW, CHANGED, chat_id);
}

/// The pinned instructions a turn in this chat carries, in order: those for every chat,
/// then the chat's own.
///
/// Fails closed: if the database cannot be read, the turn does not start (nothing has been
/// sent yet), rather than going on without instructions the user relies on. For a real
/// turn (`turn` true) the end-of-turn clean-up (`computer_cmd::end_turn`) is done here on
/// that path, because the caller returns at once; the Context tab's preview (`turn` false)
/// began nothing and changes nothing.
pub async fn for_turn(
    app: &AppHandle,
    chat_id: store::ChatId,
    turn: bool,
) -> AppResult<Vec<String>> {
    let state = app.state::<AppState>();
    let pins = texts(state.store.pins_for_chat(chat_id).await);
    if pins.is_err() && turn {
        crate::computer_cmd::end_turn(app);
    }
    pins
}

/// The texts of the pins read for a turn, or the refusal that stops the turn.
fn texts(read: Result<Vec<store::Pin>, store::StoreError>) -> AppResult<Vec<String>> {
    match read {
        Ok(pins) => Ok(pins.into_iter().map(|pin| pin.text).collect()),
        Err(e) => Err(AppError::new(
            "pinned_unreadable",
            "The app could not read this chat's pinned instructions, so nothing was sent.",
            "Try again. If it keeps happening, restart the app.",
            e.to_string(),
        )),
    }
}

/// The advice under a turn that did not start because the pins do not fit
/// (`pinned_do_not_fit`). `local` is true for the app's own model server; the app does not
/// choose a remote endpoint's context size.
pub fn next_step(local: bool) -> &'static str {
    if local {
        "Remove or shorten pinned instructions in the Context tab, or choose Model settings to let this model remember more."
    } else {
        "Remove or shorten pinned instructions in the Context tab. If the server's model has a larger context, set it in Settings → Endpoints."
    }
}

/// The pins that apply to a chat.
#[tauri::command]
pub async fn list_pins(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    chat_id: Option<i64>,
    project_id: Option<i64>,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    let target = PinTarget::from_options(chat_id, project_id)?;
    listing_for(&state.store, target).await
}

/// Pins what the user typed, for a chat (in any of the three scopes) or for a project.
#[tauri::command]
pub async fn add_pin(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: Option<i64>,
    project_id: Option<i64>,
    text: String,
    scope: Option<store::PinScope>,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    let target = PinTarget::from_options(chat_id, project_id)?;
    match target {
        PinTarget::Chat(cid) => {
            let scope = scope.unwrap_or(store::PinScope::Chat);
            state
                .store
                .add_pin_scoped(store::ChatId(cid), scope, text)
                .await
                .map_err(shown)?;
            tracing::info!(
                chat_id = cid,
                ?scope,
                "an instruction was pinned by the user"
            );
            tell_window(&app, (scope == store::PinScope::Chat).then_some(cid));
        }
        PinTarget::Project(pid) => {
            if let Some(s) = scope
                && s != store::PinScope::Project
            {
                return Err(AppError::bad_request(
                    "Project pins must use the project scope.",
                ));
            }
            state
                .store
                .add_project_pin(store::ProjectId(pid), text)
                .await
                .map_err(shown)?;
            tracing::info!(
                project_id = pid,
                "a project instruction was pinned by the user"
            );
            tell_window(&app, None);
        }
    }
    listing_for(&state.store, target).await
}

/// Pins one of the user's own messages for this chat. Takes the message's id only: the text
/// is read from the database, and the store refuses a message that is not the user's or
/// not in this chat, so nothing but the user's own stored words can become a pin. Returns
/// the chat's pins.
#[tauri::command]
pub async fn pin_message(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    message_id: i64,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    state
        .store
        .pin_message(store::ChatId(chat_id), message_id)
        .await
        .map_err(shown)?;
    tracing::info!(chat_id, "a message was pinned by the user");
    tell_window(&app, Some(chat_id));
    listing(&state.store, chat_id).await
}

/// Replaces a pin's text with what the user typed. Returns the target's pins.
#[tauri::command]
pub async fn edit_pin(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: Option<i64>,
    project_id: Option<i64>,
    id: i64,
    text: String,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    let target = PinTarget::from_options(chat_id, project_id)?;
    let pin = match target {
        PinTarget::Chat(cid) => state
            .store
            .edit_pin(store::ChatId(cid), id, text)
            .await
            .map_err(shown)?,
        PinTarget::Project(pid) => state
            .store
            .edit_project_pin(store::ProjectId(pid), id, text)
            .await
            .map_err(shown)?,
    };
    tell_window(&app, pin.chat_id.map(|chat| chat.0));
    listing_for(&state.store, target).await
}

/// Removes a pin. Returns the target's pins.
#[tauri::command]
pub async fn remove_pin(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: Option<i64>,
    project_id: Option<i64>,
    id: i64,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    let target = PinTarget::from_options(chat_id, project_id)?;
    match target {
        PinTarget::Chat(cid) => state
            .store
            .remove_pin(store::ChatId(cid), id)
            .await
            .map_err(shown)?,
        PinTarget::Project(pid) => state
            .store
            .remove_project_pin(store::ProjectId(pid), id)
            .await
            .map_err(shown)?,
    }
    // Which kind it was is gone with it: every list is read again.
    tell_window(&app, None);
    listing_for(&state.store, target).await
}

/// Moves a pin one place up or down among the pins of its kind. Returns the target's pins.
#[tauri::command]
pub async fn move_pin(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: Option<i64>,
    project_id: Option<i64>,
    id: i64,
    up: bool,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    let target = PinTarget::from_options(chat_id, project_id)?;
    match target {
        PinTarget::Chat(cid) => state
            .store
            .move_pin(store::ChatId(cid), id, up)
            .await
            .map_err(shown)?,
        PinTarget::Project(pid) => state
            .store
            .move_project_pin(store::ProjectId(pid), id, up)
            .await
            .map_err(shown)?,
    }
    tell_window(&app, None);
    listing_for(&state.store, target).await
}

/// Changes a pin's scope among This chat, This project, and Every chat. Chat-only.
#[tauri::command]
pub async fn set_pin_scope(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    chat_id: i64,
    id: i64,
    scope: store::PinScope,
) -> AppResult<PinsDto> {
    only_main_window(window.label())?;
    state
        .store
        .set_pin_scope_to(store::ChatId(chat_id), id, scope)
        .await
        .map_err(shown)?;
    tell_window(&app, None);
    listing(&state.store, chat_id).await
}

#[cfg(test)]
mod tests;
