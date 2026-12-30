use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{BufReader, Lines};
use tokio::net::tcp::OwnedReadHalf;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::{McpServer, SETTING, changes, free_name};
use crate::domain::Chat;
use crate::error::{AppResult, ErrorKind};
use crate::providers::claude_code::{self as cc, Hub};
use crate::state::AppState;

const HELLO_LIMIT: Duration = Duration::from_secs(8);
const TOOLS_LIMIT: Duration = Duration::from_secs(20);
const SETTLE: Duration = Duration::from_millis(200);
const AGAIN: [u64; 5] = [3, 8, 20, 45, 90];
const SKILLS_OF: &str = "skills-of:";
const SKILLS_NAME: &str = "Skills";
pub const SKILL_TOOL: &str = "use_skill";

#[derive(Debug)]
pub struct Ask {
    pub server: String,
    pub tool: String,
    pub args: Value,
    pub answer: oneshot::Sender<Result<(), String>>,
}

pub type Gate = mpsc::UnboundedSender<Ask>;

#[derive(Clone)]
pub struct Pass {
    state: Arc<AppState>,
    server: String,
    gate: Option<Gate>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub token: String,
}

#[derive(Default)]
struct Passes {
    all: HashMap<String, Pass>,
    usual: HashMap<String, String>,
}

static PASSES: LazyLock<Mutex<Passes>> = LazyLock::new(Mutex::default);

fn passes() -> MutexGuard<'static, Passes> {
    PASSES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn pass(token: &str) -> Option<Pass> {
    passes().all.get(token).cloned()
}

fn new_token() -> String {
    format!("{}{}", crate::util::new_id(), crate::util::new_id()).replace('-', "")
}

pub fn saved(state: &AppState) -> Vec<McpServer> {
    state
        .db
        .get_setting(SETTING)
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn chosen(state: &AppState, extra: &HashSet<String>) -> Vec<McpServer> {
    let mut list = saved(state);
    list.retain(|s| s.enabled || extra.contains(&s.id));
    list
}

pub fn for_chat(state: &AppState, chat: &Chat) -> Vec<McpServer> {
    let mut list = chosen(
        state,
        &state.db.active_tools(&chat.id, &chat.project_ids).mcp,
    );
    if !skills_for(state, chat).is_empty() {
        list.push(McpServer {
            id: format!("{SKILLS_OF}{}", chat.id),
            name: SKILLS_NAME.into(),
            command: String::new(),
            env: HashMap::new(),
            url: None,
            client_id: None,
            enabled: true,
        });
    }
    list
}

fn skills_for(state: &AppState, chat: &Chat) -> Vec<(String, String)> {
    let mut skills = crate::skills::for_chat(&state.db, chat);
    if skills.is_empty() {
        return skills;
    }
    let provider = &chat.model.provider_id;
    if let Ok(row) = state.db.get_provider(provider) {
        let paths = crate::agent::project_paths(state, chat);
        let known = crate::skills::typed::Where::of(state, provider, paths).known_to(row.kind);
        skills.retain(|(name, _)| !known.contains(name));
    }
    skills
}

pub fn has_skills(server: &str) -> bool {
    server.starts_with(SKILLS_OF)
}

fn skill_list(skills: &[(String, String)]) -> String {
    skills
        .iter()
        .map(|(name, about)| format!("- {name}: {}\n", about.trim()))
        .collect()
}

fn skill_help(skills: &[(String, String)]) -> String {
    format!(
        "Skills are instructions the user has added to ZOwnCode for certain kinds of tasks. Before you start a task that one of them covers, load it with {SKILL_TOOL} and follow it. Available skills:\n{}",
        skill_list(skills)
    )
}

fn skill_tool(skills: &[(String, String)]) -> Value {
    let names: Vec<&str> = skills.iter().map(|(n, _)| n.as_str()).collect();
    json!({
        "name": SKILL_TOOL,
        "title": "Use a skill",
        "description": skill_help(skills),
        "inputSchema": {
            "type": "object",
            "required": ["name"],
            "properties": { "name": { "type": "string", "enum": names, "description": "The skill's name" } }
        },
        "annotations": { "readOnlyHint": true, "openWorldHint": false },
        "_meta": { "anthropic/alwaysLoad": true }
    })
}

fn plain_name(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(40)
        .collect();
    match clean.trim_matches('_') {
        "" => "tools".into(),
        s => s.replace("__", "_"),
    }
}

pub fn offers(
    state: &Arc<AppState>,
    servers: &[McpServer],
    gate: Option<&Gate>,
    taken: impl Fn(&str) -> bool,
) -> Vec<Offer> {
    let mut names: Vec<String> = Vec::new();
    let mut p = passes();
    servers
        .iter()
        .map(|s| {
            let name = free_name(plain_name(&s.name), |n| {
                n == cc::SERVER || taken(n) || names.iter().any(|x| x == n)
            });
            names.push(name.clone());
            let gate = gate.filter(|_| !has_skills(&s.id));
            let known = p.usual.get(&s.id).filter(|_| gate.is_none()).cloned();
            let token = known.unwrap_or_else(|| {
                let token = new_token();
                let pass = Pass {
                    state: state.clone(),
                    server: s.id.clone(),
                    gate: gate.cloned(),
                };
                p.all.insert(token.clone(), pass);
                if gate.is_none() {
                    p.usual.insert(s.id.clone(), token.clone());
                }
                token
            });
            Offer {
                id: s.id.clone(),
                name,
                token,
            }
        })
        .collect()
}

pub struct Lent(Vec<String>);

impl Lent {
    pub fn new(offers: &[Offer]) -> Self {
        Self(offers.iter().map(|o| o.token.clone()).collect())
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        let mut p = passes();
        for t in &self.0 {
            p.all.remove(t);
        }
    }
}

pub fn entries(hub: &Hub, offers: &[Offer]) -> AppResult<Value> {
    let mut map = serde_json::Map::new();
    for o in offers {
        map.insert(o.name.clone(), cc::bridge_entry(hub, &o.token)?);
    }
    Ok(Value::Object(map))
}

pub fn warm(
    state: &Arc<AppState>,
    servers: Vec<McpServer>,
    tell: impl Fn(String) + Send + 'static,
) {
    let state = state.clone();
    let mut servers = servers;
    servers.retain(|s| !has_skills(&s.id));
    tokio::spawn(async move {
        let all = servers.iter().map(|s| state.mcp.client(s));
        for (s, r) in servers
            .iter()
            .zip(futures_util::future::join_all(all).await)
        {
            if let Err(e) = r {
                log::warn!("MCP server {} unavailable: {}", s.name, e.message);
                tell(if e.kind == ErrorKind::Auth {
                    format!(
                        "{} needs you to sign in again. Open Settings, then Tools.",
                        s.name
                    )
                } else {
                    format!("The {} tools aren't available right now.", s.name)
                });
            }
        }
    });
}

fn answer(id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

fn problem(id: &Value, text: &str) -> String {
    answer(
        id,
        json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
    )
}

fn print_of(tools: &[Value]) -> u64 {
    let mut h = DefaultHasher::new();
    for t in tools {
        t.to_string().hash(&mut h);
    }
    h.finish()
}

struct Line {
    pass: Pass,
    out: mpsc::UnboundedSender<String>,
    told: Mutex<Option<u64>>,
    calls: Mutex<HashMap<String, CancellationToken>>,
    over: CancellationToken,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Line {
    fn skills(&self) -> Option<Vec<(String, String)>> {
        let state = &self.pass.state;
        let chat = self.pass.server.strip_prefix(SKILLS_OF)?;
        Some(
            state
                .db
                .get_chat(chat)
                .map(|c| skills_for(state, &c))
                .unwrap_or_default(),
        )
    }

    fn server(&self) -> Option<McpServer> {
        saved(&self.pass.state)
            .into_iter()
            .find(|s| s.id == self.pass.server)
    }

    async fn tools(&self) -> Option<Arc<Vec<Value>>> {
        if let Some(skills) = self.skills() {
            let tool = (!skills.is_empty()).then(|| skill_tool(&skills));
            return Some(Arc::new(tool.into_iter().collect()));
        }
        let Some(server) = self.server() else {
            return Some(Arc::default());
        };
        self.pass
            .state
            .mcp
            .client(&server)
            .await
            .ok()
            .map(|c| c.raw_tools())
    }

    async fn hello(&self, id: Value, params: Value) {
        let server = self.server();
        let skills = self.skills();
        let said = match &server {
            _ if skills.is_some() => skills.as_deref().map(skill_help),
            Some(s) => tokio::time::timeout(HELLO_LIMIT, self.pass.state.mcp.client(s))
                .await
                .ok()
                .and_then(Result::ok)
                .and_then(|c| c.instructions()),
            None => None,
        };
        let mut result = json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": { "listChanged": true } },
            "serverInfo": {
                "name": match server {
                    Some(s) => s.name,
                    None if skills.is_some() => SKILLS_NAME.into(),
                    None => "tools".into(),
                },
                "version": env!("CARGO_PKG_VERSION"),
            }
        });
        if let Some(text) = said {
            result["instructions"] = json!(text);
        }
        let _ = self.out.send(answer(&id, result));
    }

    async fn list(self: Arc<Self>, id: Value) {
        let found = tokio::time::timeout(TOOLS_LIMIT, self.tools())
            .await
            .ok()
            .flatten();
        let missing = found.is_none();
        let tools = found.unwrap_or_default();
        *held(&self.told) = Some(print_of(&tools));
        let _ = self.out.send(answer(&id, json!({ "tools": *tools })));
        if missing {
            self.keep_trying().await;
        }
    }

    async fn keep_trying(&self) {
        for wait in AGAIN {
            tokio::select! {
                _ = self.over.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
            }
            if self.look().await {
                return;
            }
        }
    }

    async fn look(&self) -> bool {
        let Some(tools) = self.tools().await else {
            return false;
        };
        let now = print_of(&tools);
        let told = held(&self.told).replace(now);
        if told.is_some_and(|t| t != now) {
            let _ = self.out.send(
                json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" })
                    .to_string(),
            );
        }
        true
    }

    async fn call(&self, id: Value, params: Value, cancel: CancellationToken) {
        let tool = params["name"].as_str().unwrap_or_default().to_string();
        let args = match &params["arguments"] {
            Value::Null => json!({}),
            a => a.clone(),
        };
        if let Some(skills) = self.skills() {
            let reply = match crate::tools::skill::run(&self.pass.state.db, &skills, &args) {
                Ok(done) => answer(
                    &id,
                    json!({ "content": [{ "type": "text", "text": done.output }] }),
                ),
                Err(e) => problem(&id, &e.message),
            };
            let _ = self.out.send(reply);
            return;
        }
        let Some(server) = self.server() else {
            let _ = self
                .out
                .send(problem(&id, "These tools were removed from ZOwnCode."));
            return;
        };
        if let Some(gate) = &self.pass.gate {
            tokio::time::sleep(SETTLE).await;
            let (say, heard) = oneshot::channel();
            let ask = Ask {
                server: server.name.clone(),
                tool: tool.clone(),
                args: args.clone(),
                answer: say,
            };
            let refused = match gate.send(ask) {
                Ok(()) => heard
                    .await
                    .unwrap_or_else(|_| Err("The run was stopped.".into()))
                    .err(),
                Err(_) => Some("The run was stopped.".into()),
            };
            if let Some(why) = refused {
                let _ = self.out.send(problem(&id, &why));
                return;
            }
        }
        let mcp = &self.pass.state.mcp;
        let done = async {
            mcp.client(&server)
                .await?
                .call_raw(&tool, args, &cancel)
                .await
        };
        let reply = match done.await {
            Ok(result) => answer(&id, result),
            Err(e) => {
                if matches!(e.kind, ErrorKind::Network | ErrorKind::Internal) {
                    mcp.drop_server(&server.id);
                }
                problem(&id, &e.message)
            }
        };
        let _ = self.out.send(reply);
    }

    fn handle(self: &Arc<Self>, text: &str) {
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            return;
        };
        let id = v["id"].clone();
        let params = v["params"].clone();
        let me = self.clone();
        match v["method"].as_str().unwrap_or_default() {
            "initialize" => drop(tokio::spawn(async move { me.hello(id, params).await })),
            "ping" => drop(self.out.send(answer(&id, json!({})))),
            "tools/list" => drop(tokio::spawn(me.list(id))),
            "tools/call" => {
                let cancel = self.over.child_token();
                held(&self.calls).insert(id.to_string(), cancel.clone());
                tokio::spawn(async move {
                    let key = id.to_string();
                    me.call(id, params, cancel).await;
                    held(&me.calls).remove(&key);
                });
            }
            "notifications/cancelled" => {
                if let Some(c) = held(&self.calls).remove(&params["requestId"].to_string()) {
                    c.cancel();
                }
            }
            _ if !id.is_null() => {
                let error = json!({ "code": -32601, "message": "Method not found" });
                let _ = self
                    .out
                    .send(json!({ "jsonrpc": "2.0", "id": id, "error": error }).to_string());
            }
            _ => {}
        }
    }
}

pub async fn serve(
    pass: Pass,
    mut lines: Lines<BufReader<OwnedReadHalf>>,
    out: mpsc::UnboundedSender<String>,
) {
    let over = CancellationToken::new();
    let _end = over.clone().drop_guard();
    let line = Arc::new(Line {
        pass,
        out,
        told: Mutex::default(),
        calls: Mutex::default(),
        over,
    });
    let mut news = changes();
    loop {
        tokio::select! {
            read = lines.next_line() => match read {
                Ok(Some(text)) => line.handle(&text),
                _ => return,
            },
            what = news.recv() => {
                use tokio::sync::broadcast::error::RecvError;
                match what {
                    Ok(id)
                        if id != line.pass.server
                            && !(id == super::ALL && has_skills(&line.pass.server)) => {}
                    Ok(_) | Err(RecvError::Lagged(_)) => {
                        let me = line.clone();
                        tokio::spawn(async move { me.look().await });
                    }
                    Err(RecvError::Closed) => return,
                }
            }
        }
    }
}
