use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use ts_rs::TS;

use super::{McpServer, State, split_command};
use crate::error::ErrorKind;
use crate::state::AppState;
use crate::util::now_ms;

const SETTING: &str = "mcp.seen";
pub const EVENT: &str = "mcp://seen";
const LOOK_UP_AGAIN: i64 = 6 * 3600 * 1000;
const LOOK_UP_LIMIT: Duration = Duration::from_secs(15);
const CALM: Duration = Duration::from_millis(400);
const NAMED: usize = 3;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct Seen {
    print: String,
    tools: Vec<String>,
    changed_at: Option<i64>,
    change: Option<String>,
    used_at: Option<i64>,
    used_tool: Option<String>,
    calls: u32,
    version: Option<String>,
    package: Option<String>,
    latest: Option<String>,
    latest_at: Option<i64>,
    looked_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum McpHealth {
    On,
    Idle,
    Starting,
    Failed,
    SignIn,
    Off,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct McpSeen {
    pub id: String,
    pub name: String,
    pub remote: bool,
    pub health: McpHealth,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    pub tools: Vec<String>,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<i64>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<String>,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_at: Option<i64>,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_at: Option<i64>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_tool: Option<String>,
    pub calls: u32,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<String>,
    #[ts(optional, type = "number")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_at: Option<i64>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newest: Option<bool>,
}

static ALL: LazyLock<Mutex<HashMap<String, Seen>>> = LazyLock::new(Mutex::default);
static NEWS: LazyLock<Notify> = LazyLock::new(Notify::new);

fn all() -> MutexGuard<'static, HashMap<String, Seen>> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn told(id: &str, change: impl FnOnce(&mut Seen)) {
    let mut a = all();
    let s = a.entry(id.to_string()).or_default();
    let before = s.clone();
    change(s);
    if *s != before {
        NEWS.notify_one();
    }
}

pub fn news() {
    NEWS.notify_one();
}

fn names(list: &[&String]) -> String {
    let shown: Vec<&str> = list.iter().take(NAMED).map(|s| s.as_str()).collect();
    match list.len().saturating_sub(NAMED) {
        0 => shown.join(", "),
        n => format!("{} and {n} more", shown.join(", ")),
    }
}

fn difference(before: &[String], now: &[String]) -> String {
    let fresh: Vec<&String> = now.iter().filter(|t| !before.contains(t)).collect();
    let gone: Vec<&String> = before.iter().filter(|t| !now.contains(t)).collect();
    match (fresh.is_empty(), gone.is_empty()) {
        (true, true) => "Descriptions or inputs changed".into(),
        (false, true) => format!("New: {}", names(&fresh)),
        (true, false) => format!("Gone: {}", names(&gone)),
        _ => format!("New: {}. Gone: {}", names(&fresh), names(&gone)),
    }
}

pub fn listed(id: &str, raw: &[Value], version: Option<String>) {
    let text: Vec<String> = raw.iter().map(Value::to_string).collect();
    let print = crate::db::checkpoints::hash(text.join("\n").as_bytes());
    let now: Vec<String> = raw
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_owned))
        .collect();
    told(id, |s| {
        if s.print != print && !s.print.is_empty() {
            s.changed_at = Some(now_ms());
            s.change = Some(difference(&s.tools, &now));
        }
        s.print = print;
        s.tools = now;
        s.version = version.filter(|v| !v.trim().is_empty());
    });
}

pub fn used(id: &str, tool: &str) {
    told(id, |s| {
        s.used_at = Some(now_ms());
        s.used_tool = Some(tool.to_string());
        s.calls += 1;
    });
}

pub fn start(state: Arc<AppState>, app: AppHandle) {
    if let Ok(Some(kept)) = state.db.get_setting::<HashMap<String, Seen>>(SETTING) {
        let mut a = all();
        for (id, s) in kept {
            a.entry(id).or_insert(s);
        }
    }
    tauri::async_runtime::spawn(follow(state.clone()));
    tauri::async_runtime::spawn(async move {
        loop {
            NEWS.notified().await;
            tokio::time::sleep(CALM).await;
            let now = all().clone();
            if let Err(e) = state.db.set_setting(SETTING, &now) {
                log::warn!("tool history not saved: {}", e.message);
            }
            let _ = app.emit(EVENT, ());
        }
    });
}

async fn follow(state: Arc<AppState>) {
    use tokio::sync::broadcast::error::RecvError;
    let mut changes = super::changes();
    loop {
        let id = match changes.recv().await {
            Ok(id) => id,
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        let running = super::share::saved(&state)
            .into_iter()
            .find(|s| s.id == id && matches!(state.mcp.state(s), State::Ready(_)));
        if let Some(server) = running {
            let _ = state.mcp.client(&server).await;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Package {
    Npm(String, Option<String>),
    Pypi(String, Option<String>),
}

fn npm(word: &str) -> Package {
    match word.rsplit_once('@') {
        Some((name, v)) if !name.is_empty() => Package::Npm(name.into(), Some(v.into())),
        _ => Package::Npm(word.into(), None),
    }
}

fn pypi(word: &str) -> Package {
    let (word, pin) = match word.split_once("==").or_else(|| word.split_once('@')) {
        Some((name, v)) => (name, Some(v.to_string())),
        None => (word, None),
    };
    let name = word.split(['[', '<', '>', '~', '!']).next().unwrap_or(word);
    Package::Pypi(name.trim().into(), pin)
}

fn package(command: &str) -> Option<Package> {
    let words = split_command(command);
    let first = PathBuf::from(words.first()?);
    let program = first.file_stem()?.to_str()?.to_ascii_lowercase();
    let mut rest = words[1..].iter().map(String::as_str);
    let python = match program.as_str() {
        "npx" | "bunx" | "pnpx" => false,
        "uvx" => true,
        "pnpm" | "yarn" => {
            rest.find(|w| *w == "dlx")?;
            false
        }
        "npm" | "bun" => {
            rest.find(|w| matches!(*w, "exec" | "x"))?;
            false
        }
        "pipx" => {
            rest.find(|w| *w == "run")?;
            true
        }
        "uv" => {
            rest.find(|w| *w == "tool")?;
            rest.find(|w| *w == "run")?;
            true
        }
        _ => return None,
    };
    let mut wanted = None;
    while let Some(w) = rest.next() {
        if matches!(w, "-p" | "--package" | "--from" | "--spec") {
            wanted = rest.next();
            break;
        }
        if let Some((_, v)) = w
            .split_once('=')
            .filter(|(k, _)| matches!(*k, "--package" | "--from"))
        {
            wanted = Some(v);
            break;
        }
        if matches!(w, "--python" | "--with" | "--index" | "--registry") {
            rest.next();
        } else if !w.starts_with('-') {
            wanted = Some(w);
            break;
        }
    }
    let word = wanted.filter(|w| !w.contains("://") && !w.starts_with(['.', '/', '~']))?;
    Some(if python { pypi(word) } else { npm(word) })
}

fn in_npx_cache(name: &str) -> Option<String> {
    let home = crate::providers::claude_code::home()?;
    let root = std::env::var_os("npm_config_cache")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            if cfg!(windows) {
                home.join("AppData/Local/npm-cache")
            } else {
                home.join(".npm")
            }
        });
    std::fs::read_dir(root.join("_npx"))
        .ok()?
        .flatten()
        .filter_map(|d| {
            let file = d
                .path()
                .join("node_modules")
                .join(name)
                .join("package.json");
            let at = file.metadata().ok()?.modified().ok()?;
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).ok()?).ok()?;
            Some((at, v["version"].as_str()?.to_string()))
        })
        .max_by_key(|(at, _)| *at)
        .map(|(_, v)| v)
}

fn exact(pin: &Option<String>) -> Option<String> {
    pin.clone()
        .filter(|p| p.starts_with(|c: char| c.is_ascii_digit()) && p.contains('.'))
}

fn installed(server: &McpServer, said: Option<&String>) -> Option<String> {
    match package(&server.command).filter(|_| server.url.is_none()) {
        Some(Package::Npm(name, pin)) => exact(&pin).or_else(|| in_npx_cache(&name)),
        Some(Package::Pypi(_, pin)) => exact(&pin),
        None => said.cloned(),
    }
}

fn date(v: &Value) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|t| t.timestamp_millis())
}

async fn newest(http: &reqwest::Client, p: &Package) -> Option<(String, Option<i64>)> {
    let get = |url: String, accept: &'static str| async move {
        let ask = http
            .get(url)
            .header("Accept", accept)
            .timeout(LOOK_UP_LIMIT);
        ask.send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json::<Value>()
            .await
            .ok()
    };
    match p {
        Package::Npm(name, _) => {
            let url = format!("https://registry.npmjs.org/{}", name.replace('/', "%2F"));
            let v = get(url, "application/vnd.npm.install-v1+json").await?;
            Some((
                v["dist-tags"]["latest"].as_str()?.into(),
                date(&v["modified"]),
            ))
        }
        Package::Pypi(name, _) => {
            let url = format!("https://pypi.org/pypi/{name}/json");
            let v = get(url, "application/json").await?;
            Some((
                v["info"]["version"].as_str()?.into(),
                date(&v["urls"][0]["upload_time_iso_8601"]),
            ))
        }
    }
}

pub fn look_up(state: &Arc<AppState>, servers: &[McpServer], again: bool) {
    for s in servers.iter().filter(|s| s.enabled && s.url.is_none()) {
        let Some(p) = package(&s.command) else {
            continue;
        };
        let (Package::Npm(name, _) | Package::Pypi(name, _)) = &p;
        let fresh = all().get(&s.id).is_some_and(|x| {
            x.package.as_deref() == Some(name)
                && x.looked_at.is_some_and(|at| now_ms() - at < LOOK_UP_AGAIN)
        });
        if fresh && !again {
            continue;
        }
        let (http, id, name) = (state.http.clone(), s.id.clone(), name.clone());
        tokio::spawn(async move {
            let found = newest(&http, &p).await;
            told(&id, |s| {
                if s.package.as_ref() != Some(&name) {
                    s.latest = None;
                    s.latest_at = None;
                }
                s.package = Some(name);
                s.looked_at = Some(now_ms());
                if let Some((version, at)) = found {
                    s.latest = Some(version);
                    s.latest_at = at;
                }
            });
        });
    }
}

fn ms(t: SystemTime) -> Option<i64> {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

fn is_newest(have: Option<&str>, latest: Option<&str>) -> Option<bool> {
    let (have, latest) = (have?, latest?);
    let early = have.contains('-') || have.contains(|c: char| c.is_ascii_alphabetic());
    (have == latest)
        .then_some(true)
        .or((!early).then_some(false))
}

pub fn overview(state: &AppState) -> Vec<McpSeen> {
    let seen = all().clone();
    super::share::saved(state)
        .into_iter()
        .map(|s| {
            let k = seen.get(&s.id).cloned().unwrap_or_default();
            let (health, problem, since) = match (s.enabled, state.mcp.state(&s)) {
                (false, _) => (McpHealth::Off, None, None),
                (_, State::Ready(at)) => (McpHealth::On, None, ms(at)),
                (_, State::Starting) => (McpHealth::Starting, None, None),
                (_, State::Empty) => (McpHealth::Idle, None, None),
                (_, State::Failed(e)) if e.kind == ErrorKind::Auth => {
                    (McpHealth::SignIn, Some(e.message), None)
                }
                (_, State::Failed(e)) => (McpHealth::Failed, Some(e.message), None),
            };
            let version = installed(&s, k.version.as_ref());
            let package = package(&s.command).filter(|_| s.url.is_none());
            let known = package.is_some();
            let latest = k.latest.filter(|_| known);
            McpSeen {
                remote: s.url.is_some(),
                health,
                problem,
                since,
                files_at: if known {
                    None
                } else {
                    super::sources(&s)
                        .into_iter()
                        .filter_map(|(_, at)| ms(at))
                        .max()
                },
                newest: is_newest(version.as_deref(), latest.as_deref()),
                tools: k.tools,
                changed_at: k.changed_at,
                change: k.change,
                used_at: k.used_at,
                used_tool: k.used_tool,
                calls: k.calls,
                version,
                latest,
                latest_at: k.latest_at.filter(|_| known),
                id: s.id,
                name: s.name,
            }
        })
        .collect()
}

pub fn forget(id: &str) {
    if all().remove(id).is_some() {
        NEWS.notify_one();
    }
}
