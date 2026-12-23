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
    active: Mutex<HashMap<i64, CancellationToken>>,
}

impl McpOAuthFlows {
    fn begin(&self, server_id: i64) -> CancellationToken {
        let token = CancellationToken::new();
        if let Ok(mut map) = self.active.lock()
            && let Some(prev) = map.insert(server_id, token.clone())
        {
            prev.cancel();
        }
        token
    }

    fn cancel(&self, server_id: i64) -> bool {
        if let Ok(mut map) = self.active.lock()
            && let Some(prev) = map.remove(&server_id)
        {
            prev.cancel();
            return true;
        }
        false
    }

    fn finish(&self, server_id: i64, token: &CancellationToken) {
        if let Ok(mut map) = self.active.lock()
            && map
                .get(&server_id)
                .is_some_and(|cur| std::ptr::eq(cur, token) || cur.is_cancelled())
        {
            map.remove(&server_id);
        }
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
    let raw_url = match &cfg {
        mcp_host::ServerConfig::Http { url, .. } => url.clone(),
        _ => {
            return Err(AppError::bad_request(
                "Sign-in is only for hosted HTTP MCP servers.",
            ));
        }
    };
    let mcp_url = Url::parse(&raw_url)
        .map_err(|_| AppError::bad_request("This server's address is not a valid URL."))?;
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

    let cancel = flows.begin(server_id);
    emit_sign_in(&app, server_id, "waiting", Some(host.clone()), None);

    if let Err(err) = app.opener().open_url(auth_url.as_str(), None::<&str>) {
        flows.finish(server_id, &cancel);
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
    let host_ref = state.host.clone();
    let server_name = row.name.clone();
    let host_bg = host.clone();
    tauri::async_runtime::spawn(async move {
        let res = listener
            .wait_for_code(&pkce.state, CALLBACK_TIMEOUT, cancel.clone())
            .await;
        if let Some(f) = app_bg.try_state::<McpOAuthFlows>() {
            f.finish(server_id, &cancel);
        }
        match res {
            Ok(code) => {
                let now_ms = jiff::Timestamp::now().as_millisecond();
                match exchange_code(
                    &http,
                    &discovered,
                    &client_id,
                    client_secret.as_deref(),
                    &redirect_uri,
                    &code,
                    &pkce.verifier,
                    now_ms,
                )
                .await
                {
                    Ok(record) => {
                        if let Err(err) = save_record(secrets.as_ref(), server_id, &record) {
                            emit_sign_in(
                                &app_bg,
                                server_id,
                                "failed",
                                Some(host_bg),
                                Some(err.message),
                            );
                            return;
                        }
                        let _ = host_ref.restart(&server_name).await;
                        emit_sign_in(&app_bg, server_id, "signedIn", Some(host_bg), None);
                        let _ = app_bg.emit_to(crate::MAIN_WINDOW, "mcp-changed", server_name);
                    }
                    Err(err) => {
                        emit_sign_in(
                            &app_bg,
                            server_id,
                            "failed",
                            Some(host_bg),
                            Some(err.to_string()),
                        );
                    }
                }
            }
            Err(OAuthError::Cancelled) => {
                emit_sign_in(&app_bg, server_id, "cancelled", Some(host_bg), None);
            }
            Err(OAuthError::TimedOut) => {
                emit_sign_in(
                    &app_bg,
                    server_id,
                    "timedOut",
                    Some(host_bg),
                    Some(OAuthError::TimedOut.to_string()),
                );
            }
            Err(err) => {
                emit_sign_in(
                    &app_bg,
                    server_id,
                    "failed",
                    Some(host_bg),
                    Some(err.to_string()),
                );
            }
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
