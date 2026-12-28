use std::collections::HashMap;

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use super::St;
use crate::error::{AppError, AppResult};
use crate::mcp::access::{self, McpAccess};
use crate::mcp::track::{self, McpSeen};
use crate::mcp::{self, McpServer, McpTool, SETTING};

#[tauri::command(async)]
pub fn list_mcp_servers(state: St<'_>) -> AppResult<Vec<McpServer>> {
    Ok(state.db.get_setting(SETTING)?.unwrap_or_default())
}

#[tauri::command]
pub fn save_mcp_servers(state: St<'_>, servers: Vec<McpServer>) -> AppResult<()> {
    let before: Vec<McpServer> = state.db.get_setting(SETTING)?.unwrap_or_default();
    state.db.set_setting(SETTING, &servers)?;
    for old in &before {
        if !servers.iter().any(|s| s == old && s.enabled) {
            state.mcp.drop_server(&old.id);
        }
        if !servers.iter().any(|s| s.id == old.id) {
            track::forget(&old.id);
            access::forget(&state.secrets, &old.id)?;
        }
    }
    let same = |s: &McpServer| before.contains(s);
    for s in servers.iter().filter(|s| !same(s)) {
        mcp::changed(&s.id);
    }
    mcp::changed(mcp::ALL);
    track::news();
    Ok(())
}

#[tauri::command]
pub async fn test_mcp_server(
    state: St<'_>,
    server: McpServer,
    renew: bool,
) -> AppResult<Vec<McpTool>> {
    if renew {
        state.mcp.drop_server(&server.id);
    }
    let client = state.mcp.client(&server).await?;
    if renew {
        mcp::changed(&server.id);
    }
    Ok(client.tools().to_vec())
}

#[tauri::command]
pub async fn mcp_overview(state: St<'_>, look: bool) -> AppResult<Vec<McpSeen>> {
    if look {
        let servers = mcp::share::chosen(&state, &Default::default());
        track::look_up(state.inner(), &servers, false);
        mcp::share::warm(state.inner(), servers, |_| {});
    }
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || track::overview(&state))
        .await
        .map_err(|e| AppError::internal(e.to_string()))
}

#[tauri::command(async)]
pub fn mcp_access(state: St<'_>, id: String) -> McpAccess {
    access::status(&state.secrets, &id)
}

#[tauri::command(async)]
pub fn set_mcp_headers(
    state: St<'_>,
    id: String,
    headers: HashMap<String, String>,
) -> AppResult<McpAccess> {
    access::save_headers(&state.secrets, &id, &headers)?;
    state.mcp.drop_server(&id);
    mcp::changed(&id);
    Ok(access::status(&state.secrets, &id))
}

#[tauri::command(async)]
pub fn set_mcp_app_secret(state: St<'_>, id: String, secret: String) -> AppResult<()> {
    access::save_app_secret(&state.secrets, &id, &secret)
}

#[tauri::command]
pub fn mcp_redirect_address() -> String {
    access::redirect_address()
}

#[tauri::command]
pub async fn sign_in_mcp_server(app: AppHandle, state: St<'_>, server: McpServer) -> AppResult<()> {
    state
        .mcp
        .sign_in(&server, |page| {
            app.opener()
                .open_url(page, None::<&str>)
                .map_err(|e| AppError::internal(format!("Couldn't open your browser: {e}")))
        })
        .await?;
    mcp::changed(&server.id);
    Ok(())
}

#[tauri::command]
pub fn cancel_mcp_sign_in(state: St<'_>) {
    state.mcp.cancel_sign_in();
}

#[tauri::command(async)]
pub fn sign_out_mcp_server(state: St<'_>, id: String) -> AppResult<McpAccess> {
    access::sign_out(&state.secrets, &id)?;
    state.mcp.drop_server(&id);
    mcp::changed(&id);
    Ok(access::status(&state.secrets, &id))
}

#[tauri::command(async)]
pub fn forget_mcp_server(state: St<'_>, id: String) -> AppResult<()> {
    state.mcp.drop_server(&id);
    access::forget(&state.secrets, &id)
}
