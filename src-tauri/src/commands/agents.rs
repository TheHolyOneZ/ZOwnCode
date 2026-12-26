use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::St;
use crate::acp::{self, AgentInfo, Config, options, registry};
use crate::db::providers::ProviderRow;
use crate::domain::ProviderKind;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::mcp::split_command;
use crate::state::AppState;

const SIGN_IN_LIMIT: Duration = Duration::from_secs(600);

static SIGN_IN: Mutex<Option<CancellationToken>> = Mutex::new(None);

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewAgent {
    #[ts(optional)]
    pub registry_id: Option<String>,
    #[serde(default)]
    pub installed: bool,
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub command: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentPatch {
    #[ts(optional)]
    pub name: Option<String>,
    #[ts(optional)]
    pub command: Option<String>,
    #[ts(optional)]
    pub env: Option<BTreeMap<String, Option<String>>>,
    #[ts(optional)]
    pub share_mcp: Option<bool>,
}

fn agent_ids(state: &AppState) -> AppResult<Vec<String>> {
    Ok(state
        .db
        .list_providers()?
        .into_iter()
        .filter(|p| p.kind == ProviderKind::Acp)
        .map(|p| p.id)
        .collect())
}

fn row(id: &str, name: &str, config: &Config) -> ProviderRow {
    ProviderRow {
        id: id.to_string(),
        kind: ProviderKind::Acp,
        name: name.to_string(),
        base_url: acp::quoted(&config.program, &config.args),
        headers: Vec::new(),
        enabled: true,
    }
}

fn parse_command(line: &str) -> AppResult<(String, Vec<String>)> {
    let mut words = split_command(line).into_iter();
    let program = words
        .next()
        .ok_or_else(|| AppError::invalid("Enter the command that starts the agent."))?;
    Ok((program, words.collect()))
}

fn progress<'a>(app: &'a AppHandle, id: &'a str) -> impl Fn(&str, Option<u8>) + 'a {
    move |text, percent| {
        emit(
            app,
            AgentEvent::AgentProgress {
                id: id.to_string(),
                text: text.to_string(),
                percent,
            },
        );
    }
}

#[tauri::command]
pub async fn agent_catalog(state: St<'_>, refresh: bool) -> AppResult<Vec<registry::AgentListing>> {
    let added: Vec<String> = agent_ids(&state)?
        .iter()
        .filter_map(|id| acp::load(&state, id).ok()?.registry_id)
        .collect();
    registry::list(&state, refresh, &added).await
}

#[tauri::command(async)]
pub fn list_agents(state: St<'_>) -> AppResult<Vec<AgentInfo>> {
    Ok(agent_ids(&state)?
        .iter()
        .filter_map(|id| acp::info(&state, id).ok())
        .collect())
}

#[tauri::command]
pub async fn add_agent(app: AppHandle, state: St<'_>, input: NewAgent) -> AppResult<AgentInfo> {
    let (id, name, config) = match &input.registry_id {
        Some(rid) => {
            let (entry, icon) = registry::entry(&state, rid).await?;
            let found = if input.installed {
                Some(entry.on_this_computer().ok_or_else(|| {
                    AppError::not_found(format!("{} isn't on this computer any more.", entry.name))
                })?)
            } else {
                None
            };
            let managed = found.is_none();
            let start = match found {
                Some(f) => f,
                None => registry::install(&state, &entry, progress(&app, rid)).await?,
            };
            let config = Config {
                registry_id: Some(rid.clone()),
                version: managed.then(|| entry.version.clone()),
                managed,
                program: start.program,
                args: start.args,
                env: start.env,
                icon,
                ..Default::default()
            };
            (format!("agent-{rid}"), entry.name, config)
        }
        None => {
            let (program, args) = parse_command(input.command.as_deref().unwrap_or_default())?;
            let name = input
                .name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .unwrap_or("Custom agent")
                .to_string();
            let config = Config {
                program,
                args,
                ..Default::default()
            };
            (format!("agent-{}", crate::util::new_id()), name, config)
        }
    };
    let existed = state.db.get_provider(&id).is_ok();
    state.agents.restart(&id).await;
    let old = acp::load(&state, &id).ok();
    let config = Config {
        share_mcp: old.as_ref().is_some_and(|o| o.share_mcp),
        chosen: old.map(|o| o.chosen).unwrap_or_default(),
        ..config
    };
    state.db.upsert_provider(&row(&id, &name, &config))?;
    acp::store(&state, &id, &config)?;
    if !input.env.is_empty() {
        acp::set_env(&state, &id, &input.env)?;
    }
    if let Some(rid) = &input.registry_id {
        progress(&app, rid)("Starting", None);
    }
    if let Err(e) = acp::probe(&state, &id).await {
        state.agents.restart(&id).await;
        if !existed {
            forget(&state, &id)?;
            state.db.delete_provider(&id)?;
        }
        return Err(e);
    }
    emit(&app, AgentEvent::ModelsChanged {});
    acp::info(&state, &id)
}

pub fn forget(state: &AppState, id: &str) -> AppResult<()> {
    let config = acp::load(state, id).ok();
    state.secrets.delete(id)?;
    state.db.delete_setting(&format!("agent:{id}"))?;
    if let Some(rid) = config.filter(|c| c.managed).and_then(|c| c.registry_id) {
        registry::remove(state, &rid);
    }
    Ok(())
}

#[tauri::command]
pub async fn save_agent(
    app: AppHandle,
    state: St<'_>,
    provider_id: String,
    patch: AgentPatch,
) -> AppResult<AgentInfo> {
    let mut config = acp::load(&state, &provider_id)?;
    let old_name = state.db.get_provider(&provider_id)?.name;
    let mut restart = false;
    if let Some(line) = &patch.command
        && *line != acp::quoted(&config.program, &config.args)
    {
        (config.program, config.args) = parse_command(line)?;
        config.managed = false;
        restart = true;
    }
    if let Some(share) = patch.share_mcp {
        config.share_mcp = share;
        if let Some(c) = state.agents.live(&provider_id) {
            c.stop();
        }
    }
    let name = patch
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&old_name);
    state
        .db
        .upsert_provider(&row(&provider_id, name, &config))?;
    acp::store(&state, &provider_id, &config)?;
    if let Some(env) = &patch.env {
        let env = acp::merge_env(&state, &provider_id, env);
        acp::set_env(&state, &provider_id, &env)?;
        restart = true;
    }
    if restart {
        state.agents.restart(&provider_id).await;
        acp::probe(&state, &provider_id).await?;
        emit(&app, AgentEvent::ModelsChanged {});
    }
    acp::info(&state, &provider_id)
}

#[tauri::command]
pub async fn check_agent(
    app: AppHandle,
    state: St<'_>,
    provider_id: String,
) -> AppResult<AgentInfo> {
    acp::probe(&state, &provider_id).await?;
    emit(&app, AgentEvent::ModelsChanged {});
    acp::info(&state, &provider_id)
}

#[tauri::command]
pub async fn update_agent(
    app: AppHandle,
    state: St<'_>,
    provider_id: String,
) -> AppResult<AgentInfo> {
    let config = acp::load(&state, &provider_id)?;
    let rid = config
        .registry_id
        .clone()
        .filter(|_| config.managed)
        .ok_or_else(|| AppError::invalid("This agent updates itself."))?;
    let (entry, icon) = registry::entry(&state, &rid).await?;
    state.agents.restart(&provider_id).await;
    let start = registry::install(&state, &entry, progress(&app, &rid)).await?;
    acp::change(&state, &provider_id, |c| {
        c.version = Some(entry.version.clone());
        c.program = start.program;
        c.args = start.args;
        c.env = start.env;
        c.icon = icon.or(c.icon.take());
    })?;
    check_agent(app, state, provider_id).await
}

#[tauri::command]
pub async fn agent_sign_in(
    app: AppHandle,
    state: St<'_>,
    provider_id: String,
    method_id: String,
) -> AppResult<AgentInfo> {
    let cancel = CancellationToken::new();
    if let Ok(mut slot) = SIGN_IN.lock()
        && let Some(old) = slot.replace(cancel.clone())
    {
        old.cancel();
    }
    let (conn, _) = acp::connect(&state, &provider_id).await?;
    let result = tokio::select! {
        r = conn.request_within("authenticate", serde_json::json!({ "methodId": method_id }), SIGN_IN_LIMIT) => r,
        _ = cancel.cancelled() => {
            state.agents.restart(&provider_id).await;
            return Err(AppError::new(ErrorKind::Cancelled, "Sign-in cancelled."));
        }
    };
    result?;
    let info = check_agent(app, state, provider_id).await?;
    if info.needs_sign_in {
        return Err(AppError::provider(format!(
            "{} still says you aren't signed in.",
            info.name
        )));
    }
    Ok(info)
}

#[tauri::command]
pub fn agent_cancel_sign_in() {
    if let Ok(mut slot) = SIGN_IN.lock()
        && let Some(c) = slot.take()
    {
        c.cancel();
    }
}

#[tauri::command]
pub async fn agent_sign_out(
    app: AppHandle,
    state: St<'_>,
    provider_id: String,
) -> AppResult<AgentInfo> {
    let (conn, _) = acp::connect(&state, &provider_id).await?;
    conn.request_within("logout", serde_json::json!({}), Duration::from_secs(60))
        .await?;
    state.agents.restart(&provider_id).await;
    check_agent(app, state, provider_id).await
}

#[tauri::command(async)]
pub fn agent_choices(
    state: St<'_>,
    provider_id: String,
    chat_id: Option<String>,
) -> AppResult<BTreeMap<String, String>> {
    Ok(acp::chosen(&state, &provider_id, chat_id.as_deref()))
}

#[tauri::command]
pub async fn choose_agent_option(
    app: AppHandle,
    state: St<'_>,
    provider_id: String,
    chat_id: Option<String>,
    option_id: String,
    value: String,
) -> AppResult<BTreeMap<String, String>> {
    let config = acp::load(&state, &provider_id)?;
    let option = config
        .options
        .iter()
        .find(|o| o.id == option_id && options::accepts(o, &value))
        .ok_or_else(|| AppError::invalid("The agent doesn't offer that setting any more."))?;
    let live = chat_id
        .as_deref()
        .and_then(|chat| Some((chat, state.agents.live(&provider_id)?)))
        .and_then(|(chat, conn)| Some((chat, conn.session(chat)?, conn)));
    if let Some((chat, session, conn)) = live
        && let Some(o) = session.options.iter().find(|o| o.id == option_id)
        && o.value != value
    {
        let (method, params) = options::change(&session.id, o, &value);
        let reply = conn
            .request_within(method, params, Duration::from_secs(30))
            .await?;
        let next = options::after_change(&session.options, &reply, &option_id, &value);
        conn.change_session(chat, |s| s.options = next.clone());
        acp::change(&state, &provider_id, |c| c.options = next)?;
    }
    let mut chosen = acp::chosen(&state, &provider_id, chat_id.as_deref());
    chosen.insert(option_id.clone(), value.clone());
    if let Some(chat) = &chat_id {
        state.db.set_setting(&acp::chat_key(chat), &chosen)?;
    }
    if chat_id.is_none() || option.category.as_deref() != Some("mode") {
        acp::change(&state, &provider_id, |c| {
            c.chosen.insert(option_id, value);
        })?;
    }
    acp::announce(&state, &app, &provider_id, chat_id.as_deref());
    Ok(chosen)
}
