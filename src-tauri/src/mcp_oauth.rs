//! Tauri OAuth 2.1 sign-in flow and keychain token provider for hosted MCP servers (0.7.0 C19).
//!
//! Security invariants:
//! - Every command enforces `only_main_window`.
//! - Tokens live exclusively in the OS keychain (`mcp.oauth:<server_id>`), never in SQLite,
//!   logs, or IPC events.
//! - The `mcp-sign-in` event carries only `{ serverId, state, host, error }`, never a token or code.
//! - Sign-out deletes the keychain entry FIRST before best-effort RFC 7009 revocation.
//! - Deleting an MCP server signs it out first.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use mcp_host::oauth::{
    CALLBACK_TIMEOUT, CallbackListener, NetOAuthHttp, OAuthError, OAuthTokenProvider,
    OAuthTokenRecord, PkceState, build_authorize_url, discover, exchange_code, is_expiring,
    refresh_token, register_client, revoke_best_effort, secret_key, token_matches_resource,
    validate_browser_url,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

/// Event emitted to `main` during OAuth sign-in transitions (never carries tokens or codes).
pub const MCP_SIGN_IN_EVENT: &str = "mcp-sign-in";

/// Safe progress/status event sent to Settings -> MCP servers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSignInEventDto {
    pub server_id: i64,
    /// `"waiting" | "signedIn" | "failed" | "cancelled" | "timedOut"`
    pub state: String,
    pub host: Option<String>,
    pub error: Option<String>,
}

/// Tracks active sign-in flows by `server_id` so Cancel or a second Sign in stops the earlier one.
#[derive(Default)]
pub struct McpOAuthFlows {
    active: Mutex<HashMap<i64, Flow>>,
    /// The id of the newest flow.
    last_id: AtomicU64,
}

/// One running sign-in. Tokens cannot be told apart, so each flow has a number.
struct Flow {
    id: u64,
    cancel: CancellationToken,
}

impl McpOAuthFlows {
    /// Registers a sign-in and returns its number and what cancels it.
    fn begin(&self, server_id: i64) -> (u64, CancellationToken) {
        let id = self.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        let cancel = CancellationToken::new();
        let flow = Flow {
            id,
            cancel: cancel.clone(),
        };
        if let Ok(mut map) = self.active.lock()
            && let Some(prev) = map.insert(server_id, flow)
        {
            prev.cancel.cancel();
        }
        (id, cancel)
    }

    pub(crate) fn cancel(&self, server_id: i64) -> bool {
        if let Ok(mut map) = self.active.lock()
            && let Some(prev) = map.remove(&server_id)
        {
            prev.cancel.cancel();
            return true;
        }
        false
    }

    /// Flow `id` ended. `false` when it was no longer registered: it was cancelled, or a
    /// newer sign-in took its place (which stays registered).
    fn finish(&self, server_id: i64, id: u64) -> bool {
        if let Ok(mut map) = self.active.lock()
            && map.get(&server_id).is_some_and(|cur| cur.id == id)
        {
            map.remove(&server_id);
            return true;
        }
        false
    }
}

/// What `work` gives, or `None` as soon as `cancel` is cancelled.
async fn unless_cancelled<T>(
    cancel: &CancellationToken,
    work: impl Future<Output = T>,
) -> Option<T> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => None,
        done = work => Some(done),
    }
}

/// Keychain-backed [`OAuthTokenProvider`] used by `mcp_host::Host` for HTTP MCP servers.
pub struct AppOAuthProvider {
    store: store::Store,
    secrets: Arc<dyn store::secrets::SecretStore>,
    http: NetOAuthHttp,
}

impl AppOAuthProvider {
    pub fn new(
        store: store::Store,
        secrets: Arc<dyn store::secrets::SecretStore>,
        user_agent: String,
    ) -> Self {
        Self {
            store,
            secrets,
            http: NetOAuthHttp::new(user_agent),
        }
    }
}

/// Reads an [`OAuthTokenRecord`] from the keychain for `server_id`.
pub fn load_record(
    secrets: &dyn store::secrets::SecretStore,
    server_id: i64,
) -> Option<OAuthTokenRecord> {
    let raw = secrets.get(&secret_key(server_id)).ok().flatten()?;
    serde_json::from_str(&raw).ok()
}

/// Returns whether a server currently has an OAuth credential stored in the keychain.
pub fn is_signed_in(secrets: &dyn store::secrets::SecretStore, server_id: i64) -> bool {
    load_record(secrets, server_id).is_some()
}

fn save_record(
    secrets: &dyn store::secrets::SecretStore,
    server_id: i64,
    record: &OAuthTokenRecord,
) -> AppResult<()> {
    let raw = serde_json::to_string(record).map_err(AppError::internal)?;
    secrets
        .set(&secret_key(server_id), &raw)
        .map_err(|e| AppError::internal(format!("Could not save sign-in to the keychain: {e}")))
}

/// Saves what a sign-in brought, unless it was cancelled or its server removed meanwhile: then
/// nothing is kept and `false` comes back. The server is looked for after the save: one
/// removed from there on deletes the entry itself ([`sign_out_server`]).
async fn save_signed_in(
    store: &store::Store,
    secrets: &dyn store::secrets::SecretStore,
    server_id: i64,
    record: &OAuthTokenRecord,
    cancel: &CancellationToken,
) -> AppResult<bool> {
    if cancel.is_cancelled() {
        return Ok(false);
    }
    save_record(secrets, server_id, record)?;
    let row = store.get_mcp_server(store::McpServerId(server_id)).await;
    if matches!(row, Ok(None)) {
        let _ = secrets.delete(&secret_key(server_id));
        return Ok(false);
    }
    Ok(true)
}

#[async_trait]
impl OAuthTokenProvider for AppOAuthProvider {
    async fn bearer_for(
        &self,
        server_name: &str,
        server_url: &str,
        force_refresh: bool,
    ) -> Option<String> {
        let rows = self.store.list_mcp_servers().await.ok()?;
        let row = rows.into_iter().find(|r| r.name == server_name)?;
        let record = load_record(self.secrets.as_ref(), row.id.0)?;
        // M4: token sent ONLY to its own resource URL.
        if !token_matches_resource(&record, server_url) {
            return None;
        }
        let now_ms = jiff::Timestamp::now().as_millisecond();
        if !force_refresh && !is_expiring(&record, now_ms) {
            return Some(record.access_token);
        }
        // Refresh silently before expiry or once on 401.
        match refresh_token(&self.http, &record, now_ms).await {
            Ok(refreshed) => {
                let _ = save_record(self.secrets.as_ref(), row.id.0, &refreshed);
                Some(refreshed.access_token)
            }
            Err(_) => None,
        }
    }
}

/// Signs a server out: deletes the keychain entry FIRST (M10), then runs best-effort RFC 7009
/// revocation (M11) to the authorization server's own https host.
pub async fn sign_out_server(
    secrets: &dyn store::secrets::SecretStore,
    server_id: i64,
    user_agent: &str,
) {
    let record = load_record(secrets, server_id);
    // Step 1 & 2: Delete from keychain BEFORE any network call (M10).
    let _ = secrets.delete(&secret_key(server_id));
    // Step 3: Best-effort RFC 7009 revocation.
    if let Some(rec) = record {
        let http = NetOAuthHttp::new(user_agent.to_string());
        let _ = revoke_best_effort(&http, &rec).await;
    }
}

fn emit_sign_in(
    app: &AppHandle,
    server_id: i64,
    state: &str,
    host: Option<String>,
    error: Option<String>,
) {
    let _ = app.emit_to(
        crate::MAIN_WINDOW,
        MCP_SIGN_IN_EVENT,
        McpSignInEventDto {
            server_id,
            state: state.to_string(),
            host,
            error,
        },
    );
}

fn app_user_agent(app: &AppHandle) -> String {
    format!("{}/{}", app.package_info().name, app.package_info().version)
}

/// The address a sign-in is for. One with a `${secret:…}` in it is refused: the token would
/// belong to an address that is never connected to, and with the secret filled in it would be
/// sent to the authorization server and shown in the browser.
fn sign_in_url(cfg: &mcp_host::ServerConfig) -> AppResult<Url> {
    let mcp_host::ServerConfig::Http { url, .. } = cfg else {
        return Err(AppError::bad_request(
            "Sign-in is only for hosted HTTP MCP servers.",
        ));
    };
    if mcp_host::secrets::has_placeholder(url) {
        return Err(AppError::bad_request(
            "Sign-in is not available for a server whose address contains a saved secret. Move the secret to a header, or remove it from the address.",
        ));
    }
    Url::parse(url).map_err(|_| AppError::bad_request("This server's address is not a valid URL."))
}

#[tauri::command]
pub async fn mcp_sign_in(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    flows: State<'_, McpOAuthFlows>,
    server_id: i64,
) -> AppResult<String> {
    crate::commands::only_main_window(window.label())?;
    let row = state
        .store
        .list_mcp_servers()
        .await?
        .into_iter()
        .find(|r| r.id.0 == server_id)
        .ok_or_else(|| AppError::not_found("MCP server"))?;
    let cfg: mcp_host::ServerConfig =
        serde_json::from_value(row.config.clone()).map_err(AppError::internal)?;
    let mcp_url = sign_in_url(&cfg)?;
    let http = NetOAuthHttp::new(app_user_agent(&app));
    let discovered = discover(&http, &mcp_url)
        .await
        .map_err(|e| AppError::bad_request(e.to_string()))?;
    let host = discovered.auth_host.clone();

    let listener = CallbackListener::bind()
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    let redirect_uri = listener.redirect_uri();
    let (client_id, client_secret) = register_client(&http, &discovered, &redirect_uri)
        .await
        .map_err(|e| AppError::bad_request(e.to_string()))?;
    let pkce = PkceState::generate();
    let auth_url = build_authorize_url(&discovered, &client_id, &redirect_uri, &pkce)
        .map_err(|e| AppError::bad_request(e.to_string()))?;
    validate_browser_url(&auth_url, &host).map_err(|e| AppError::bad_request(e.to_string()))?;

    let (flow, cancel) = flows.begin(server_id);
    emit_sign_in(&app, server_id, "waiting", Some(host.clone()), None);

    if let Err(err) = app.opener().open_url(auth_url.as_str(), None::<&str>) {
        flows.finish(server_id, flow);
        let msg = format!("Could not open your browser for sign-in: {err}");
        emit_sign_in(
            &app,
            server_id,
            "failed",
            Some(host.clone()),
            Some(msg.clone()),
        );
        return Err(AppError::internal(msg));
    }

    let app_bg = app.clone();
    let secrets = state.secrets.clone();
    let store = state.store.clone();
    let host_ref = state.host.clone();
    let server_name = row.name.clone();
    let host_bg = host.clone();
    tauri::async_runtime::spawn(async move {
        let waited = listener
            .wait_for_code(&pkce.state, CALLBACK_TIMEOUT, cancel.clone())
            .await;
        let (mut ended, error) = match waited {
            Ok(code) => {
                let now_ms = jiff::Timestamp::now().as_millisecond();
                let exchange = exchange_code(
                    &http,
                    &discovered,
                    &client_id,
                    client_secret.as_deref(),
                    &redirect_uri,
                    &code,
                    &pkce.verifier,
                    now_ms,
                );
                match unless_cancelled(&cancel, exchange).await {
                    None => ("cancelled", None),
                    Some(Ok(record)) => {
                        let saved =
                            save_signed_in(&store, secrets.as_ref(), server_id, &record, &cancel);
                        match saved.await {
                            Ok(true) => ("signedIn", None),
                            Ok(false) => ("cancelled", None),
                            Err(err) => ("failed", Some(err.message)),
                        }
                    }
                    Some(Err(err)) => ("failed", Some(err.to_string())),
                }
            }
            Err(OAuthError::Cancelled) => ("cancelled", None),
            Err(OAuthError::TimedOut) => ("timedOut", Some(OAuthError::TimedOut.to_string())),
            Err(err) => ("failed", Some(err.to_string())),
        };
        // Only now is the flow over: until its token is saved, Cancel stops it.
        let still_wanted = app_bg
            .try_state::<McpOAuthFlows>()
            .is_none_or(|flows| flows.finish(server_id, flow));
        if ended == "signedIn" && !still_wanted {
            // Cancelled between the save and here.
            let _ = secrets.delete(&secret_key(server_id));
            ended = "cancelled";
        }
        let signed_in = ended == "signedIn";
        if signed_in {
            let _ = host_ref.restart(&server_name).await;
        }
        emit_sign_in(&app_bg, server_id, ended, Some(host_bg), error);
        if signed_in {
            let _ = app_bg.emit_to(crate::MAIN_WINDOW, "mcp-changed", server_name);
        }
    });

    Ok(host)
}

#[tauri::command]
pub async fn mcp_cancel_sign_in(
    window: tauri::WebviewWindow,
    app: AppHandle,
    flows: State<'_, McpOAuthFlows>,
    server_id: i64,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    if flows.cancel(server_id) {
        emit_sign_in(&app, server_id, "cancelled", None, None);
    }
    Ok(())
}

#[tauri::command]
pub async fn mcp_sign_out(
    window: tauri::WebviewWindow,
    app: AppHandle,
    state: State<'_, AppState>,
    flows: State<'_, McpOAuthFlows>,
    server_id: i64,
) -> AppResult<()> {
    crate::commands::only_main_window(window.label())?;
    flows.cancel(server_id);
    let ua = app_user_agent(&app);
    sign_out_server(state.secrets.as_ref(), server_id, &ua).await;
    if let Ok(rows) = state.store.list_mcp_servers().await
        && let Some(row) = rows.into_iter().find(|r| r.id.0 == server_id)
    {
        let _ = state.host.restart(&row.name).await;
        let _ = app.emit_to(crate::MAIN_WINDOW, "mcp-changed", row.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_event_carries_no_token_or_code() {
        let ev = McpSignInEventDto {
            server_id: 4,
            state: "signedIn".into(),
            host: Some("auth.example.com".into()),
            error: None,
        };
        let json = serde_json::to_string(&ev).unwrap();
        let obj: serde_json::Map<String, serde_json::Value> = serde_json::from_str(&json).unwrap();
        assert_eq!(obj.len(), 4);
        assert!(obj.contains_key("serverId"));
        assert!(obj.contains_key("state"));
        assert!(obj.contains_key("host"));
        assert!(obj.contains_key("error"));
        assert!(!json.contains("token"));
        assert!(!json.contains("code"));
    }

    #[test]
    fn a_server_with_a_secret_in_its_address_has_no_sign_in() {
        let url_of = |config: serde_json::Value| {
            sign_in_url(&serde_json::from_value(config).unwrap()).map_err(|e| e.message)
        };
        let plain = url_of(serde_json::json!({"type": "http", "url": "https://mcp.example.com"}));
        assert_eq!(plain.unwrap().as_str(), "https://mcp.example.com/");
        for url in [
            "https://mcp.example.com/${secret:key}/mcp",
            "https://mcp.example.com/mcp?key=${secret:key}",
        ] {
            let refused = url_of(serde_json::json!({ "type": "http", "url": url })).unwrap_err();
            assert!(refused.contains("contains a saved secret"), "{refused}");
        }
        assert!(url_of(serde_json::json!({"type": "stdio", "command": "npx"})).is_err());
    }

    /// A sign-in finished after its server was removed, or after Cancel, keeps no token.
    #[tokio::test]
    async fn a_sign_in_of_a_removed_server_keeps_nothing() {
        let store = store::Store::open_in_memory().unwrap();
        let secrets = store::secrets::MemorySecretStore::default();
        let id = store
            .upsert_mcp_server(store::McpServerInput {
                name: "hosted".into(),
                config: serde_json::json!({}),
                enabled: true,
            })
            .await
            .unwrap();
        let record = OAuthTokenRecord {
            client_id: "c".into(),
            client_secret: None,
            access_token: "a".into(),
            refresh_token: None,
            expires_at_ms: None,
            token_endpoint: "https://auth.example.com/token".into(),
            revocation_endpoint: None,
            resource: "https://mcp.example.com/".into(),
            auth_host: "auth.example.com".into(),
        };
        let save = |id: i64, cancel: CancellationToken| {
            let (store, secrets, record) = (&store, &secrets, &record);
            async move {
                save_signed_in(store, secrets, id, record, &cancel)
                    .await
                    .unwrap()
            }
        };
        let cancelled = CancellationToken::new();
        cancelled.cancel();
        assert!(!save(id.0, cancelled).await);
        assert!(load_record(&secrets, id.0).is_none());
        assert!(save(id.0, CancellationToken::new()).await);
        assert!(load_record(&secrets, id.0).is_some());
        assert!(!save(id.0 + 1, CancellationToken::new()).await);
        assert!(load_record(&secrets, id.0 + 1).is_none());
    }

    /// An ended sign-in is no longer registered, so a later Cancel has nothing to cancel; one
    /// that still runs can be cancelled, and an older one ending leaves the newer registered.
    #[test]
    fn a_flow_is_registered_until_it_ends() {
        let flows = McpOAuthFlows::default();
        let (first, first_cancel) = flows.begin(4);
        assert!(flows.finish(4, first));
        assert!(!flows.cancel(4), "an ended sign-in stayed registered");
        assert!(!first_cancel.is_cancelled());

        let (second, second_cancel) = flows.begin(4);
        let (third, third_cancel) = flows.begin(4);
        assert!(second_cancel.is_cancelled());
        assert!(!flows.finish(4, second));
        assert!(!third_cancel.is_cancelled());
        assert!(flows.cancel(4));
        assert!(third_cancel.is_cancelled());
        assert!(!flows.finish(4, third), "a cancelled sign-in is not wanted");
    }

    /// Cancel ends the exchange of the code for a token, however long the server takes.
    #[tokio::test]
    async fn cancel_stops_the_token_exchange() {
        let cancel = CancellationToken::new();
        assert_eq!(unless_cancelled(&cancel, async { 7 }).await, Some(7));
        let waiting = unless_cancelled(&cancel, std::future::pending::<()>());
        let (ended, ()) = tokio::join!(waiting, async { cancel.cancel() });
        assert_eq!(ended, None);
        assert_eq!(unless_cancelled(&cancel, async { 7 }).await, None);
    }

    #[tokio::test]
    async fn sign_out_deletes_the_entry_even_when_revocation_fails() {
        let secrets = store::secrets::MemorySecretStore::default();
        let rec = OAuthTokenRecord {
            client_id: "c1".into(),
            client_secret: None,
            access_token: "secret-access".into(),
            refresh_token: Some("secret-refresh".into()),
            expires_at_ms: None,
            token_endpoint: "https://auth.invalid/token".into(),
            revocation_endpoint: Some("https://127.0.0.1:1/revoke".into()),
            resource: "https://mcp.example.com".into(),
            auth_host: "auth.invalid".into(),
        };
        save_record(&secrets, 9, &rec).unwrap();
        assert!(is_signed_in(&secrets, 9));
        sign_out_server(&secrets, 9, "harnessUI/0.7.0").await;
        assert!(!is_signed_in(&secrets, 9));
    }
}
