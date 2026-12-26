use std::sync::Arc;

use serde::Deserialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use crate::db::providers::ProviderRow;
use crate::domain::{ModelInfo, ModelOverride, ProviderInfo, ProviderKind};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::providers;
use crate::state::AppState;
use crate::util::now_ms;

const STALE_AFTER: i64 = 24 * 60 * 60 * 1000;
const PLAN_STALE_AFTER: i64 = 60 * 60 * 1000;
const LIST_FORMAT: u32 = 3;

pub fn provider_infos(state: &AppState) -> AppResult<Vec<ProviderInfo>> {
    Ok(state
        .db
        .list_providers()?
        .into_iter()
        .map(|p| ProviderInfo {
            has_key: state.secrets.get(&p.id).is_some_and(|k| !k.is_empty()),
            id: p.id,
            kind: p.kind,
            name: p.name,
            base_url: p.base_url,
            enabled: p.enabled,
        })
        .collect())
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInput {
    #[ts(optional)]
    pub id: Option<String>,
    pub kind: ProviderKind,
    pub name: String,
    #[ts(optional)]
    pub base_url: Option<String>,
    #[ts(optional)]
    pub api_key: Option<String>,
    #[ts(optional)]
    pub enabled: Option<bool>,
}

#[tauri::command(async)]
pub fn save_provider(state: St<'_>, input: ProviderInput) -> AppResult<ProviderInfo> {
    let id = input.id.clone().unwrap_or_else(|| match input.kind {
        ProviderKind::OpenaiCompat => crate::util::new_id(),
        k => k.as_str().to_string(),
    });
    if input.kind == ProviderKind::Acp {
        return Err(AppError::invalid("Set agents up under Agents."));
    }
    let base_url = input
        .base_url
        .clone()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| input.kind.default_base_url().to_string())
        .trim()
        .trim_end_matches('/')
        .to_string();
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        return Err(AppError::invalid(
            "The base URL must start with http:// or https://",
        ));
    }
    state.db.upsert_provider(&ProviderRow {
        id: id.clone(),
        kind: input.kind,
        name: if input.name.trim().is_empty() {
            input.kind.as_str().to_string()
        } else {
            input.name.trim().to_string()
        },
        base_url,
        headers: Vec::new(),
        enabled: input.enabled.unwrap_or(true),
    })?;
    match input.api_key.as_deref().map(str::trim) {
        Some("") => state.secrets.delete(&id)?,
        Some(key) => state.secrets.set(&id, key)?,
        None => {}
    }
    crate::agent::failover::rested(&id);
    provider_infos(&state)?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| AppError::not_found("provider"))
}

#[tauri::command(async)]
pub fn delete_provider(state: St<'_>, id: String) -> AppResult<()> {
    if state
        .db
        .get_provider(&id)
        .is_ok_and(|p| p.kind == ProviderKind::Acp)
    {
        if let Some(c) = state.agents.live(&id) {
            c.stop();
        }
        super::agents::forget(&state, &id)?;
    }
    state.secrets.delete(&id)?;
    if id == providers::claude_code::PROVIDER_ID {
        providers::claude_code::shutdown();
    }
    if id == providers::codex::PROVIDER_ID {
        providers::codex::shutdown();
    }
    state.db.delete_provider(&id)
}

#[tauri::command]
pub async fn refresh_models(state: St<'_>, provider_id: String) -> AppResult<Vec<ModelInfo>> {
    reload_models(&state, &provider_id, true).await?;
    state.db.list_models()
}

fn refreshed_key(provider_id: &str) -> String {
    format!("models_refreshed:{provider_id}")
}

pub(super) async fn reload_models(
    state: &AppState,
    provider_id: &str,
    replace_with_none: bool,
) -> AppResult<()> {
    let cfg = state.provider_config(provider_id)?;
    if cfg.kind == ProviderKind::Acp {
        crate::acp::probe(state, provider_id).await?;
        return Ok(());
    }
    let models = providers::list_models(&state.http, &cfg).await?;
    if models.is_empty() && !replace_with_none {
        return Err(AppError::provider("the list came back empty"));
    }
    state.db.replace_models(provider_id, &models)?;
    state
        .db
        .set_setting(&refreshed_key(provider_id), &(LIST_FORMAT, now_ms()))
}

pub async fn refresh_stale(state: Arc<AppState>, app: AppHandle) {
    let rows = state.db.list_providers().unwrap_or_default();
    let mut changed = false;
    for row in rows.into_iter().filter(|r| r.enabled) {
        if matches!(row.kind, ProviderKind::Acp | ProviderKind::Local) {
            continue;
        }
        let needs_key = matches!(
            row.kind,
            ProviderKind::Anthropic | ProviderKind::Openai | ProviderKind::Gemini
        );
        if needs_key && state.secrets.get(&row.id).is_none_or(|k| k.is_empty()) {
            continue;
        }
        let limit = match row.kind {
            ProviderKind::ClaudeCode | ProviderKind::Codex => PLAN_STALE_AFTER,
            _ => STALE_AFTER,
        };
        let fresh = state
            .db
            .get_setting::<(u32, i64)>(&refreshed_key(&row.id))
            .ok()
            .flatten()
            .is_some_and(|(format, at)| format == LIST_FORMAT && now_ms() - at < limit);
        if fresh {
            continue;
        }
        match reload_models(&state, &row.id, false).await {
            Ok(()) => changed = true,
            Err(e) => log::info!("model list of {} not refreshed: {}", row.id, e.message),
        }
    }
    if changed {
        emit(&app, AgentEvent::ModelsChanged {});
    }
}

#[tauri::command(async)]
pub fn set_model_override(
    state: St<'_>,
    provider_id: String,
    model_id: String,
    custom: Option<ModelOverride>,
) -> AppResult<Vec<ModelInfo>> {
    if let Some(c) = &custom
        && (c.context_window.is_some_and(|n| n < 2_048) || c.max_output.is_some_and(|n| n < 256))
    {
        return Err(AppError::invalid(
            "Use at least 2,048 tokens for the context and 256 for the reply.",
        ));
    }
    state
        .db
        .set_model_override(&provider_id, &model_id, custom.as_ref())?;
    state.db.list_models()
}

#[tauri::command(async)]
pub fn list_models(state: St<'_>) -> AppResult<Vec<ModelInfo>> {
    state.db.list_models()
}

#[tauri::command]
pub fn set_model_favorite(
    state: St<'_>,
    provider_id: String,
    model_id: String,
    favorite: bool,
) -> AppResult<()> {
    state
        .db
        .set_model_favorite(&provider_id, &model_id, favorite)
}
