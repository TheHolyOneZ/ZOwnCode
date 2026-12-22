pub mod conn;
pub mod options;
pub mod registry;
pub mod terminal;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

use crate::domain::{ModelCaps, ModelInfo, ProviderKind};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::mcp::{self, McpServer};
use crate::providers::claude_code as cc;
use crate::providers::profiles;
use crate::state::AppState;
use conn::{Abilities, Conn, Incoming, Launch};
use options::{AgentCommand, AgentOption};

pub const DEFAULT_MODEL: &str = "default";
const SETUP_LIMIT: Duration = Duration::from_secs(120);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub registry_id: Option<String>,
    pub version: Option<String>,
    pub managed: bool,
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub icon: Option<String>,
    pub share_mcp: bool,
    pub needs_sign_in: bool,
    pub unasked: bool,
    pub options: Vec<AgentOption>,
    pub commands: Vec<AgentCommand>,
    pub chosen: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentSignIn {
    pub id: String,
    pub name: String,
    pub description: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentInfo {
    pub provider_id: String,
    pub name: String,
    pub command: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub registry_id: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub managed: bool,
    pub share_mcp: bool,
    pub env_names: Vec<String>,
    pub needs_sign_in: bool,
    pub unasked: bool,
    pub can_sign_out: bool,
    pub sign_in: Vec<AgentSignIn>,
    pub options: Vec<AgentOption>,
    pub commands: Vec<AgentCommand>,
}

fn key(provider_id: &str) -> String {
    format!("agent:{provider_id}")
}

pub fn chat_key(chat_id: &str) -> String {
    format!("agent.chat:{chat_id}")
}

pub fn load(state: &AppState, provider_id: &str) -> AppResult<Config> {
    state
        .db
        .get_setting(&key(provider_id))?
        .ok_or_else(|| AppError::not_found("This agent isn't set up any more."))
}

pub fn store(state: &AppState, provider_id: &str, config: &Config) -> AppResult<()> {
    state.db.set_setting(&key(provider_id), config)
}

pub fn change(state: &AppState, provider_id: &str, f: impl FnOnce(&mut Config)) -> AppResult<bool> {
    let mut c = load(state, provider_id)?;
    let before = serde_json::to_value(&c)?;
    f(&mut c);
    if serde_json::to_value(&c)? == before {
        return Ok(false);
    }
    store(state, provider_id, &c)?;
    Ok(true)
}

pub fn quoted(program: &str, args: &[String]) -> String {
    std::iter::once(program)
        .chain(args.iter().map(String::as_str))
        .map(|a| {
            if a.is_empty() || a.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn own_env(state: &AppState, provider_id: &str) -> BTreeMap<String, String> {
    state
        .secrets
        .get(provider_id)
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn set_env(
    state: &AppState,
    provider_id: &str,
    env: &BTreeMap<String, String>,
) -> AppResult<()> {
    if env.is_empty() {
        return state.secrets.delete(provider_id);
    }
    state.secrets.set(provider_id, &serde_json::to_string(env)?)
}

pub fn merge_env(
    state: &AppState,
    provider_id: &str,
    wanted: &BTreeMap<String, Option<String>>,
) -> BTreeMap<String, String> {
    let have = own_env(state, provider_id);
    wanted
        .iter()
        .filter_map(|(k, v)| {
            let v = v.clone().or_else(|| have.get(k).cloned())?;
            Some((k.trim().to_string(), v))
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

fn asking_env(config: &Config) -> BTreeMap<String, String> {
    const RULES: &str =
        r#"{"permission":{"edit":"ask","bash":"ask","webfetch":"ask","external_directory":"ask"}}"#;
    let stem = Path::new(&config.program)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());
    let pair = match config.registry_id.as_deref().or(stem.as_deref()) {
        Some("opencode") => ("OPENCODE_CONFIG_CONTENT", RULES),
        Some("kilo") => ("KILO_CONFIG_CONTENT", RULES),
        Some("goose") => ("GOOSE_MODE", "approve"),
        _ => return BTreeMap::new(),
    };
    BTreeMap::from([(pair.0.to_string(), pair.1.to_string())])
}

fn launch(state: &AppState, provider_id: &str, name: &str, config: &Config) -> AppResult<Launch> {
    let program = if Path::new(&config.program).is_absolute() {
        Some(PathBuf::from(&config.program)).filter(|p| p.is_file())
    } else {
        cc::locate_bin("", &config.program, &[])
    }
    .ok_or_else(|| {
        AppError::provider(format!(
            "{name} isn't on this computer any more ({} is missing). Open Settings, then Agents, to set it up again.",
            config.program
        ))
    })?;
    let mut env = asking_env(config);
    env.extend(config.env.clone());
    env.extend(own_env(state, provider_id));
    Ok(Launch {
        name: name.to_string(),
        program,
        args: config.args.clone(),
        env: env.into_iter().collect(),
        cwd: state.data_dir.join("agents").join("workspace"),
    })
}

pub async fn connect(state: &AppState, provider_id: &str) -> AppResult<(Arc<Conn>, Config)> {
    let config = load(state, provider_id)?;
    let name = state.db.get_provider(provider_id)?.name;
    let launch = launch(state, provider_id, &name, &config)?;
    let conn = state.agents.conn(provider_id, launch).await?;
    if conn.can.version.is_some() && conn.can.version != config.version && !config.managed {
        let _ = change(state, provider_id, |c| c.version = conn.can.version.clone());
    }
    Ok((conn, config))
}

pub fn shared_servers(state: &AppState, config: &Config, remote: bool) -> Vec<Value> {
    if !config.share_mcp {
        return Vec::new();
    }
    let servers: Vec<McpServer> = state
        .db
        .get_setting(mcp::SETTING)
        .ok()
        .flatten()
        .unwrap_or_default();
    servers
        .iter()
        .filter(|s| s.enabled)
        .filter_map(|s| {
            if let Some(url) = &s.url {
                let headers: Vec<Value> = mcp::access::Access::load(&state.secrets, &s.id)
                    .all()
                    .map(|(k, v)| json!({ "name": k, "value": v }))
                    .collect();
                return remote.then(
                    || json!({ "type": "http", "name": s.name, "url": url, "headers": headers }),
                );
            }
            let mut words = mcp::split_command(&s.command).into_iter();
            let program = words.next()?;
            let program = if Path::new(&program).is_absolute() {
                PathBuf::from(program)
            } else {
                cc::locate_bin("", &program, &[])?
            };
            let env: Vec<Value> = s
                .env
                .iter()
                .map(|(k, v)| json!({ "name": k, "value": v }))
                .collect();
            Some(json!({
                "name": s.name,
                "command": program.to_string_lossy(),
                "args": words.collect::<Vec<_>>(),
                "env": env,
            }))
        })
        .collect()
}

pub async fn begin(
    conn: &Conn,
    cwd: &Path,
    extra: &[PathBuf],
    servers: Vec<Value>,
) -> AppResult<(String, Value)> {
    let mut params = json!({ "cwd": cwd.to_string_lossy(), "mcpServers": servers });
    if conn.can.extra_dirs && !extra.is_empty() {
        params["additionalDirectories"] = json!(
            extra
                .iter()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
        );
    }
    let setup = conn
        .request_within("session/new", params, SETUP_LIMIT)
        .await?;
    match setup["sessionId"].as_str() {
        Some(id) if !id.is_empty() => Ok((id.to_string(), setup)),
        _ => Err(AppError::provider(format!(
            "{} didn't open a session.",
            conn.launch.name
        ))),
    }
}

pub async fn reopen(
    conn: &Conn,
    session: &str,
    cwd: &Path,
    extra: &[PathBuf],
    servers: Vec<Value>,
) -> AppResult<Value> {
    let method = if conn.can.resume {
        "session/resume"
    } else if conn.can.load {
        "session/load"
    } else {
        return Err(AppError::not_found("This agent can't reopen a session."));
    };
    let mut params = json!({
        "sessionId": session, "cwd": cwd.to_string_lossy(), "mcpServers": servers
    });
    if conn.can.extra_dirs && !extra.is_empty() {
        params["additionalDirectories"] = json!(
            extra
                .iter()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
        );
    }
    conn.request_within(method, params, SETUP_LIMIT).await
}

pub fn models(
    provider_id: &str,
    name: &str,
    vision: bool,
    options: &[AgentOption],
) -> Vec<ModelInfo> {
    let info = |id: &str, label: &str| {
        let known = profiles::similar(id).or_else(|| profiles::similar(label));
        ModelInfo {
            provider_id: provider_id.to_string(),
            provider_kind: ProviderKind::Acp,
            model_id: id.to_string(),
            label: label.to_string(),
            context_window: known.map_or(0, |p| p.context),
            max_output: None,
            caps: ModelCaps {
                tools: true,
                thinking: false,
                vision,
            },
            efforts: Vec::new(),
            price: None,
            custom: None,
            favorite: false,
            older: false,
            max_context: None,
        }
    };
    let listed: Vec<ModelInfo> = options
        .iter()
        .find(|o| options::is_model(o))
        .into_iter()
        .flat_map(|o| &o.choices)
        .map(|c| info(&c.value, &c.name))
        .collect();
    if listed.is_empty() {
        vec![info(DEFAULT_MODEL, name)]
    } else {
        listed
    }
}

pub fn keep_models(
    state: &AppState,
    provider_id: &str,
    vision: bool,
    options: &[AgentOption],
) -> AppResult<bool> {
    let name = state.db.get_provider(provider_id)?.name;
    let next = models(provider_id, &name, vision, options);
    let have: Vec<(String, String)> = state
        .db
        .list_models()?
        .into_iter()
        .filter(|m| m.provider_id == provider_id)
        .map(|m| (m.model_id, m.label))
        .collect();
    let same = have.len() == next.len()
        && have
            .iter()
            .zip(&next)
            .all(|(a, b)| a.0 == b.model_id && a.1 == b.label);
    if same {
        return Ok(false);
    }
    state.db.replace_models(provider_id, &next)?;
    Ok(true)
}

pub async fn probe(state: &AppState, provider_id: &str) -> AppResult<Abilities> {
    let (conn, config) = connect(state, provider_id).await?;
    let cwd = conn.launch.cwd.clone();
    let opened = begin(&conn, &cwd, &[], Vec::new()).await;
    let (session, setup) = match opened {
        Ok(x) => x,
        Err(e) if e.kind == ErrorKind::Auth => {
            change(state, provider_id, |c| c.needs_sign_in = true)?;
            if config.options.is_empty() {
                keep_models(state, provider_id, conn.can.image, &[])?;
            }
            return Ok(conn.can.clone());
        }
        Err(e) => return Err(e),
    };
    let options = options::read(&setup);
    let mut commands = Vec::new();
    let mut inbox = conn.listen(&session);
    let wait = tokio::time::sleep(Duration::from_millis(700));
    tokio::pin!(wait);
    let mut early = std::mem::take(&mut inbox.early).into_iter();
    loop {
        let item = match early.next() {
            Some(i) => Some(i),
            None => tokio::select! {
                i = inbox.rx.recv() => i,
                _ = &mut wait => None,
            },
        };
        match item {
            Some(Incoming::Update(u)) if u["sessionUpdate"] == "available_commands_update" => {
                commands = options::commands(&u);
                break;
            }
            Some(_) => {}
            None => break,
        }
    }
    drop(inbox);
    let name = "probe";
    conn.set_session(
        name,
        conn::Session {
            id: session,
            ..Default::default()
        },
    );
    conn.drop_session(name);
    change(state, provider_id, |c| {
        c.needs_sign_in = false;
        c.unasked = false;
        c.options = options.clone();
        if !commands.is_empty() {
            c.commands = commands;
        }
    })?;
    keep_models(state, provider_id, conn.can.image, &options)?;
    Ok(conn.can.clone())
}

pub fn info(state: &AppState, provider_id: &str) -> AppResult<AgentInfo> {
    let config = load(state, provider_id)?;
    let row = state.db.get_provider(provider_id)?;
    let can = state
        .agents
        .live(provider_id)
        .map(|c| c.can.clone())
        .unwrap_or_default();
    let latest = config
        .registry_id
        .as_deref()
        .filter(|_| config.managed)
        .and_then(|id| registry::latest(state, id));
    Ok(AgentInfo {
        provider_id: provider_id.to_string(),
        name: row.name,
        command: quoted(&config.program, &config.args),
        update: latest.filter(|v| Some(v) != config.version.as_ref()),
        registry_id: config.registry_id,
        version: config.version,
        icon: config.icon,
        managed: config.managed,
        share_mcp: config.share_mcp,
        env_names: own_env(state, provider_id).into_keys().collect(),
        needs_sign_in: config.needs_sign_in,
        unasked: config.unasked,
        can_sign_out: can.logout,
        sign_in: can
            .sign_in
            .into_iter()
            .map(|s| AgentSignIn {
                command: s.terminal.map(|extra| {
                    let args: Vec<String> = config.args.iter().cloned().chain(extra).collect();
                    quoted(&config.program, &args)
                }),
                id: s.id,
                name: s.name,
                description: s.description,
            })
            .collect(),
        options: config
            .options
            .into_iter()
            .filter(|o| !options::is_model(o))
            .collect(),
        commands: config.commands,
    })
}

pub fn chosen(
    state: &AppState,
    provider_id: &str,
    chat_id: Option<&str>,
) -> BTreeMap<String, String> {
    let own = chat_id.and_then(|id| state.db.get_setting(&chat_key(id)).ok().flatten());
    own.unwrap_or_else(|| {
        load(state, provider_id)
            .map(|c| c.chosen)
            .unwrap_or_default()
    })
}

pub fn announce(
    state: &AppState,
    app: &tauri::AppHandle,
    provider_id: &str,
    chat_id: Option<&str>,
) {
    if let Ok(agent) = info(state, provider_id) {
        emit(
            app,
            AgentEvent::AgentChanged {
                chosen: chosen(state, provider_id, chat_id),
                chat_id: chat_id.map(str::to_owned),
                agent,
            },
        );
    }
}
