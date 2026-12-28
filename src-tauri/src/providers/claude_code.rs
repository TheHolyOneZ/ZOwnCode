use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::mpsc;
use ts_rs::TS;

use super::{
    ChatRequest, EventTx, ProviderConfig, StopReason, StreamEvent, ToolSpec, WireMessage, WirePart,
    WireRole, parse_tool_json, send,
};
use crate::domain::{Effort, ModelCaps, ModelInfo, PlanUsage, ProviderKind, Usage, UsageWindow};
use crate::error::{AppError, AppResult};

pub const PROVIDER_ID: &str = "claude_code";
pub const DEFAULT_COMMAND: &str = "claude";
pub const BRIDGE_FLAG: &str = "--tool-bridge";
pub const PROFILE_KEY: &str = "profile";
const PROFILE_ENV: &str = "CLAUDE_CONFIG_DIR";

pub fn usage_key(provider_id: &str) -> String {
    format!("plan.usage.{provider_id}")
}
pub(crate) const SERVER: &str = "zowncode";
const TOOL_PREFIX: &str = "mcp__zowncode__";
pub(crate) const APPROVE_TOOL: &str = "approve";
pub(crate) const ADDR_ENV: &str = "ZOWNCODE_BRIDGE_ADDR";
pub(crate) const TOKEN_ENV: &str = "ZOWNCODE_BRIDGE_TOKEN";
const IDLE_TTL: Duration = Duration::from_secs(600);
const MAX_IDLE: usize = 2;
const SILENCE_LIMIT: Duration = Duration::from_secs(900);
const TOOL_HANDOFF_LIMIT: Duration = Duration::from_secs(120);
const UPDATE_LIMIT: Duration = Duration::from_secs(600);
const HANDOFF_GRACE: Duration = Duration::from_millis(350);
const ARRIVAL_LIMIT: Duration = Duration::from_millis(1500);
const HISTORY_BUDGET: usize = 400_000;
const HISTORY_RESULT_CAP: usize = 2_000;
pub(crate) const RESULT_CHARS: usize = 400_000;

const NESTED_ENV: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_PID",
    "CLAUDE_EFFORT",
];

type Version = [u32; 3];

const MODELS: &[(&str, &str, Version)] = &[
    ("opus", "claude-opus-5-6", [2, 1, 354]),
    ("sonnet", "claude-sonnet-5-6", [2, 1, 354]),
    ("fable", "claude-fable-5-2", [2, 1, 321]),
    ("haiku", "claude-haiku-5-5", [2, 1, 293]),
];

pub fn real_id(model: &str) -> &str {
    MODELS
        .iter()
        .find(|(alias, ..)| *alias == model)
        .map_or(model, |(_, id, _)| id)
}

static WORKDIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(data_dir: &Path) {
    let root = data_dir.join("claude-code");
    let _ = std::fs::remove_dir_all(root.join("sessions"));
    let _ = WORKDIR.set(root);
}

pub(crate) fn workdir() -> PathBuf {
    WORKDIR
        .get()
        .cloned()
        .unwrap_or_else(|| std::env::temp_dir().join("zowncode-claude-code"))
}

pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn locate(configured: &str) -> Option<PathBuf> {
    locate_bin(
        configured,
        DEFAULT_COMMAND,
        &[".claude/local", ".claude/bin"],
    )
}

pub(crate) fn path_dirs(extra: &[&str]) -> Vec<PathBuf> {
    let mut dirs = crate::shellenv::dirs();
    if let Some(h) = home() {
        for rel in [
            ".local/bin",
            ".npm-global/bin",
            ".bun/bin",
            ".volta/bin",
            ".cargo/bin",
        ]
        .iter()
        .chain(extra)
        {
            dirs.push(h.join(rel));
        }
    }
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
    } else {
        dirs.extend(
            ["/usr/local/bin", "/opt/homebrew/bin", "/usr/bin"]
                .iter()
                .map(PathBuf::from),
        );
    }
    dirs
}

pub(crate) fn locate_bin(configured: &str, name: &str, extra: &[&str]) -> Option<PathBuf> {
    let configured = configured.trim();
    if !configured.is_empty() && configured != name {
        let p = PathBuf::from(configured);
        if p.is_file() {
            return Some(p);
        }
    }
    let names: Vec<String> = if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|ext| format!("{name}.{ext}"))
            .collect()
    } else {
        vec![name.to_string()]
    };
    path_dirs(extra)
        .iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

#[derive(Debug, Clone, Default)]
pub struct Account {
    pub command: String,
    pub profile: Option<PathBuf>,
}

impl Account {
    pub fn of(cfg: &ProviderConfig) -> Self {
        Self {
            command: cfg.base_url.clone(),
            profile: cfg
                .headers
                .iter()
                .find(|(k, _)| k == PROFILE_KEY)
                .map(|(_, v)| PathBuf::from(v)),
        }
    }
}

pub(crate) fn claude(bin: &Path, account: &Account) -> Command {
    let mut c = command(bin);
    if let Some(dir) = &account.profile {
        c.env(PROFILE_ENV, dir);
    }
    c
}

pub(crate) fn kill_tree(child: &Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = child;
}

pub(crate) fn command(bin: &Path) -> Command {
    let mut c = Command::new(bin);
    if let Some(path) = crate::shellenv::path() {
        c.env("PATH", path);
    }
    if std::env::var_os("CLAUDECODE").is_some() {
        c.env_remove(PROFILE_ENV);
    }
    for k in NESTED_ENV {
        c.env_remove(k);
    }
    #[cfg(windows)]
    c.creation_flags(0x0800_0000);
    c
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewerModels {
    pub models: Vec<String>,
    pub version: String,
}

fn newer_models(installed: &str) -> Option<NewerModels> {
    let mut parts = installed.split(['.', '-', '+']).map(str::parse::<u32>);
    let mut next = || parts.next()?.ok();
    let have: Version = [next()?, next()?, next()?];
    let unknown: Vec<_> = MODELS.iter().filter(|(.., since)| *since > have).collect();
    let [a, b, c] = unknown.iter().map(|(.., since)| since).max()?;
    Some(NewerModels {
        models: unknown
            .iter()
            .map(|(_, id, _)| super::catalog::pretty_label(id).replace("Claude ", ""))
            .collect(),
        version: format!("{a}.{b}.{c}"),
    })
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountStatus {
    pub installed: bool,
    pub connected: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<PlanUsage>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newer: Option<NewerModels>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub signed_in: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

pub(crate) async fn capture(mut cmd: Command, args: &[&str]) -> Option<String> {
    let run = cmd
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(30), run)
        .await
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some(if text.trim().is_empty() {
        String::from_utf8_lossy(&out.stderr).into_owned()
    } else {
        text
    })
}

async fn version(bin: &Path) -> Option<String> {
    capture(command(bin), &["--version"])
        .await?
        .split_whitespace()
        .next()
        .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        .map(str::to_owned)
}

fn last_words(text: &str) -> Option<String> {
    static COLORS: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\x1b\[[0-9;?]*[A-Za-z]").unwrap());
    COLORS
        .replace_all(text, "")
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .map(|l| l.chars().take(300).collect())
}

pub async fn update(account: &Account) -> AppResult<()> {
    let bin = locate(&account.command)
        .ok_or_else(|| AppError::provider("Claude Code isn't installed on this computer."))?;
    let before = version(&bin).await;
    shutdown();
    let run = command(&bin)
        .arg("update")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(UPDATE_LIMIT, run)
        .await
        .map_err(|_| {
            AppError::provider(
                "The update took too long. Run “claude update” in a terminal instead.",
            )
        })?
        .map_err(|e| AppError::provider(format!("Couldn't start Claude Code: {e}")))?;
    let bin = locate(&account.command).unwrap_or(bin);
    let after = version(&bin).await;
    if after.is_some() && after != before {
        return Ok(());
    }
    let said = last_words(&String::from_utf8_lossy(&out.stderr))
        .or_else(|| last_words(&String::from_utf8_lossy(&out.stdout)))
        .map(|l| format!(" It said: {l}"))
        .unwrap_or_default();
    Err(AppError::provider(format!(
        "Claude Code is still at {}.{said} You can also run “claude update” in a terminal.",
        after.or(before).as_deref().unwrap_or("the old version"),
    )))
}

pub async fn status(account: &Account) -> AccountStatus {
    let Some(bin) = locate(&account.command) else {
        return AccountStatus::default();
    };
    let mut st = AccountStatus {
        installed: true,
        path: Some(bin.to_string_lossy().into_owned()),
        ..Default::default()
    };
    let (version, auth) = tokio::join!(
        version(&bin),
        capture(claude(&bin, account), &["auth", "status", "--json"])
    );
    st.newer = version.as_deref().and_then(newer_models);
    st.version = version;
    if let Some(v) = auth.and_then(|a| serde_json::from_str::<Value>(a.trim()).ok()) {
        let text = |k: &str| {
            v[k].as_str()
                .filter(|s| !s.is_empty() && *s != "none")
                .map(str::to_owned)
        };
        st.signed_in = v["loggedIn"].as_bool().unwrap_or(false);
        st.method = text("authMethod");
        st.plan = text("subscriptionType").or_else(|| text("planTier"));
        st.email = text("email");
    }
    st
}

fn reset_time(text: &str, now: chrono::DateTime<chrono::Local>) -> Option<i64> {
    use chrono::{Datelike, NaiveDate, TimeZone};

    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let (date, time) = match text.split_once(", ") {
        Some((d, t)) => (Some(d), t),
        None => (None, text),
    };
    let time = time.trim().to_lowercase();
    let (clock, late) = match (time.strip_suffix("am"), time.strip_suffix("pm")) {
        (Some(c), _) => (c, false),
        (_, Some(c)) => (c, true),
        _ => return None,
    };
    let (h, m) = clock.trim().split_once(':').unwrap_or((clock.trim(), "0"));
    let hour = h.parse::<u32>().ok().filter(|h| (1..=12).contains(h))? % 12;
    let hour = if late { hour + 12 } else { hour };
    let minute = m.parse::<u32>().ok()?;
    let at = |day: NaiveDate| {
        chrono::Local
            .from_local_datetime(&day.and_hms_opt(hour, minute, 0)?)
            .earliest()
    };
    let found = match date {
        Some(date) => {
            let (month, day) = date.trim().split_once(' ')?;
            let month = month.get(..3)?.to_lowercase();
            let month = MONTHS.iter().position(|x| *x == month)? as u32 + 1;
            let day = day.trim().parse::<u32>().ok()?;
            let this = at(NaiveDate::from_ymd_opt(now.year(), month, day)?)?;
            if this < now - chrono::Duration::days(60) {
                at(NaiveDate::from_ymd_opt(now.year() + 1, month, day)?)?
            } else {
                this
            }
        }
        None => {
            let today = at(now.date_naive())?;
            if today < now {
                at(now.date_naive().succ_opt()?)?
            } else {
                today
            }
        }
    };
    Some(found.timestamp())
}

pub fn parse_usage(text: &str) -> Vec<UsageWindow> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some(rest) = line.trim().strip_prefix("Current ") else {
            continue;
        };
        let Some((name, tail)) = rest.split_once(':') else {
            continue;
        };
        let Some((pct, after)) = tail.split_once('%') else {
            continue;
        };
        let Ok(used) = pct.trim().parse::<f64>() else {
            continue;
        };
        let name = name.trim();
        let label = match name {
            "session" => "This session".to_string(),
            "week" | "week (all models)" => "This week".to_string(),
            other => match other
                .strip_prefix("week (")
                .and_then(|m| m.strip_suffix(')'))
            {
                Some(model) => format!("This week, {model}"),
                None => {
                    let mut c = other.chars();
                    c.next()
                        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                        .unwrap_or_default()
                }
            },
        };
        let resets = after.split_once("resets ").map(|(_, r)| {
            let r = r.trim();
            match r.rfind(" (") {
                Some(at) if r.ends_with(')') => r[..at].to_string(),
                _ => r.to_string(),
            }
        });
        let resets = resets.filter(|r| !r.is_empty());
        out.push(UsageWindow {
            label,
            used: (used / 100.0).clamp(0.0, 1.0),
            resets_at: resets
                .as_deref()
                .and_then(|r| reset_time(r, chrono::Local::now())),
            resets,
        });
    }
    out
}

pub async fn usage(account: &Account) -> Option<PlanUsage> {
    let bin = locate(&account.command)?;
    let cwd = workdir().join("workspace");
    std::fs::create_dir_all(&cwd).ok()?;
    let mut cmd = claude(&bin, account);
    cmd.current_dir(&cwd);
    let raw = capture(
        cmd,
        &[
            "-p",
            "/usage",
            "--output-format",
            "json",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--tools",
            "",
        ],
    )
    .await?;
    let v: Value = serde_json::from_str(raw.trim()).ok()?;
    let windows = parse_usage(v["result"].as_str()?);
    (!windows.is_empty()).then(|| PlanUsage::from_windows(windows))
}

pub async fn logout(account: &Account) {
    if let Some(bin) = locate(&account.command) {
        let _ = capture(claude(&bin, account), &["auth", "logout"]).await;
    }
}

static LOGIN: LazyLock<Mutex<Option<tokio_util::sync::CancellationToken>>> =
    LazyLock::new(Mutex::default);

pub fn cancel_login() {
    if let Some(t) = LOGIN.lock().unwrap_or_else(|p| p.into_inner()).take() {
        t.cancel();
    }
}

pub async fn login_as(account: &Account, email: Option<&str>) -> AppResult<()> {
    let bin = locate(&account.command)
        .ok_or_else(|| AppError::provider("Claude Code isn't installed on this computer."))?;
    if let Some(dir) = &account.profile {
        std::fs::create_dir_all(dir)?;
    }
    cancel_login();
    let cancel = tokio_util::sync::CancellationToken::new();
    *LOGIN.lock().unwrap_or_else(|p| p.into_inner()) = Some(cancel.clone());
    let mut child = claude(&bin, account)
        .args(["auth", "login", "--claudeai"])
        .args(email.map(|e| vec!["--email", e]).unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| AppError::provider(format!("Couldn't start Claude Code: {e}")))?;
    let _held = child.stdin.take();
    tokio::select! {
        _ = child.wait() => {}
        _ = cancel.cancelled() => {}
        _ = tokio::time::sleep(Duration::from_secs(600)) => {}
    }
    let _ = child.start_kill();
    Ok(())
}

const USUAL_WINDOW: i64 = 400_000;
const SMALLEST_WINDOW: i64 = 100_000;

pub(crate) fn set_window(cmd: &mut Command, window: i64) {
    cmd.env(
        "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
        window.max(SMALLEST_WINDOW).to_string(),
    );
}

pub fn models() -> Vec<ModelInfo> {
    MODELS
        .iter()
        .map(|(id, current, _)| ModelInfo {
            provider_id: PROVIDER_ID.into(),
            provider_kind: ProviderKind::ClaudeCode,
            model_id: (*id).into(),
            label: super::catalog::pretty_label(current),
            context_window: super::catalog::claude_context(current).min(USUAL_WINDOW),
            max_context: Some(super::catalog::claude_context(current)),
            max_output: None,
            caps: ModelCaps {
                tools: true,
                thinking: true,
                vision: true,
            },
            efforts: super::catalog::claude_efforts(current)
                .into_iter()
                .filter(|e| *e != Effort::Off)
                .collect(),
            price: None,
            custom: None,
            favorite: false,
            older: false,
        })
        .collect()
}

fn offered_model(v: &Value) -> Option<ModelInfo> {
    let id = v["value"].as_str().filter(|s| *s != "default")?;
    let real = v["resolvedModel"].as_str().unwrap_or(id);
    let shown = v["displayName"].as_str().unwrap_or("").trim();
    let label = if !shown.chars().any(|c| c.is_ascii_digit()) {
        super::catalog::pretty_label(real)
    } else if shown.starts_with("Claude") {
        shown.to_string()
    } else {
        format!("Claude {shown}")
    };
    let efforts: Vec<Effort> = v["supportedEffortLevels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| serde_json::from_value(e.clone()).ok())
        .collect();
    let long = super::catalog::claude_context(real);
    let on_request = matches!(
        super::catalog::pretty_label(real).as_str(),
        "Claude Opus 4.6" | "Claude Sonnet 4.6"
    );
    let whole = if on_request && !id.contains("[1m]") {
        200_000
    } else {
        long
    };
    Some(ModelInfo {
        provider_id: PROVIDER_ID.into(),
        provider_kind: ProviderKind::ClaudeCode,
        model_id: id.into(),
        label,
        context_window: whole.min(USUAL_WINDOW),
        max_context: Some(whole),
        max_output: None,
        caps: ModelCaps {
            tools: true,
            thinking: !efforts.is_empty() || v["supportsThinkingOff"].as_bool().unwrap_or(false),
            vision: true,
        },
        efforts,
        price: None,
        custom: None,
        favorite: false,
        older: v["overflow"].as_bool().unwrap_or(false),
    })
}

async fn offered(account: &Account) -> Option<Vec<ModelInfo>> {
    let bin = locate(&account.command)?;
    let cwd = workdir().join("workspace");
    std::fs::create_dir_all(&cwd).ok()?;
    let mut child = claude(&bin, account)
        .args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--tools",
            "",
        ])
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let mut lines = BufReader::new(child.stdout.take()?).lines();
    let ask = json!({
        "type": "control_request",
        "request_id": "models",
        "request": { "subtype": "initialize" }
    });
    stdin.write_all(format!("{ask}\n").as_bytes()).await.ok()?;
    stdin.flush().await.ok()?;
    let read = async {
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if v["type"] == "control_response" {
                let list = v["response"]["response"]["models"].as_array()?;
                return Some(list.iter().filter_map(offered_model).collect::<Vec<_>>());
            }
        }
        None
    };
    let found = tokio::time::timeout(Duration::from_secs(25), read)
        .await
        .ok()
        .flatten();
    drop(stdin);
    let _ = child.start_kill();
    found.filter(|m| !m.is_empty())
}

pub async fn list_models(cfg: &ProviderConfig) -> AppResult<Vec<ModelInfo>> {
    offered(&Account::of(cfg)).await.ok_or_else(|| {
        AppError::provider(
            "Claude Code didn't return a model list. Check that it is signed in, then try again.",
        )
    })
}

pub(crate) fn effort_arg(e: Effort) -> &'static str {
    match e {
        Effort::Off | Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
        Effort::Xhigh => "xhigh",
        Effort::Max => "max",
    }
}

#[derive(Default)]
struct BridgeState {
    out: Option<mpsc::UnboundedSender<String>>,
    parked: HashMap<String, Value>,
    ready: HashMap<String, (String, bool)>,
    announced: Vec<(String, String, Value)>,
    claimed: HashSet<String>,
    orphans: Vec<(Value, String, Value)>,
}

pub(crate) struct Bridge {
    pub(crate) tools: Vec<ToolSpec>,
    state: Mutex<BridgeState>,
    arrived: mpsc::UnboundedSender<String>,
    direct: Option<mpsc::UnboundedSender<(Value, Value)>>,
}

fn settle(st: &mut BridgeState, id: &str, rpc_id: Value) {
    st.claimed.insert(id.to_string());
    match st.ready.remove(id) {
        Some((content, is_error)) => {
            if let Some(out) = &st.out {
                let _ = out.send(tool_reply(&rpc_id, &content, is_error));
            }
        }
        None => {
            st.parked.insert(id.to_string(), rpc_id);
        }
    }
}

pub(crate) fn tool_reply(id: &Value, content: &str, is_error: bool) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "content": [{ "type": "text", "text": content }], "isError": is_error }
    })
    .to_string()
}

impl Bridge {
    fn lock(&self) -> std::sync::MutexGuard<'_, BridgeState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub(crate) fn new(tools: Vec<ToolSpec>, arrived: mpsc::UnboundedSender<String>) -> Self {
        Self {
            tools,
            state: Mutex::default(),
            arrived,
            direct: None,
        }
    }

    pub(crate) fn approvals(direct: mpsc::UnboundedSender<(Value, Value)>) -> Self {
        let (arrived, _) = mpsc::unbounded_channel();
        Self {
            tools: vec![ToolSpec {
                name: APPROVE_TOOL.into(),
                description: "Asks the person using ZOwnCode whether a tool may run.".into(),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "tool_name": { "type": "string" },
                        "input": { "type": "object" },
                        "tool_use_id": { "type": "string" }
                    },
                    "required": ["tool_name", "input"]
                }),
            }],
            state: Mutex::default(),
            arrived,
            direct: Some(direct),
        }
    }

    pub(crate) fn reply(&self, rpc_id: &Value, text: &str) {
        if let Some(out) = &self.lock().out {
            let _ = out.send(tool_reply(rpc_id, text, false));
        }
    }

    pub(crate) fn announce(&self, id: &str, name: &str, input: &Value) {
        let mut st = self.lock();
        let waiting = st
            .orphans
            .iter()
            .position(|(_, n, args)| n == name && args == input);
        match waiting {
            Some(at) => {
                let (rpc_id, _, _) = st.orphans.remove(at);
                settle(&mut st, id, rpc_id);
                drop(st);
                let _ = self.arrived.send(id.to_string());
            }
            None => st
                .announced
                .push((id.to_string(), name.to_string(), input.clone())),
        }
    }

    pub(crate) fn resolve(&self, tool_use_id: &str, content: String, is_error: bool) {
        let mut st = self.lock();
        match st.parked.remove(tool_use_id) {
            Some(rpc_id) => {
                if let Some(out) = &st.out {
                    let _ = out.send(tool_reply(&rpc_id, &content, is_error));
                }
            }
            None => {
                st.ready
                    .insert(tool_use_id.to_string(), (content, is_error));
            }
        }
    }

    fn incoming(&self, rpc_id: Value, params: &Value) {
        let name = params["name"].as_str().unwrap_or_default();
        let args = match params.get("arguments") {
            Some(a) if !a.is_null() => a.clone(),
            _ => json!({}),
        };
        if let Some(direct) = &self.direct {
            let _ = direct.send((rpc_id, args));
            return;
        }
        let mut st = self.lock();
        let id = params["_meta"]["claudecode/toolUseId"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| {
                st.announced
                    .iter()
                    .find(|(id, n, input)| n == name && *input == args && !st.claimed.contains(id))
                    .map(|(id, _, _)| id.clone())
            });
        let Some(id) = id else {
            st.orphans.push((rpc_id, name.to_string(), args));
            return;
        };
        settle(&mut st, &id, rpc_id);
        drop(st);
        let _ = self.arrived.send(id);
    }

    fn handle(&self, line: &str) -> Option<String> {
        let v: Value = serde_json::from_str(line).ok()?;
        let id = v.get("id").filter(|i| !i.is_null())?.clone();
        let ok = |result: Value| {
            Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
        };
        match v["method"].as_str().unwrap_or_default() {
            "initialize" => ok(json!({
                "protocolVersion": v["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") }
            })),
            "ping" => ok(json!({})),
            "tools/list" => ok(json!({
                "tools": self.tools.iter().map(|t| json!({
                    "name": t.name,
                    "description": t.description,
                    "inputSchema": t.schema,
                    "_meta": { "anthropic/maxResultSizeChars": RESULT_CHARS },
                })).collect::<Vec<_>>()
            })),
            "tools/call" => {
                self.incoming(id, &v["params"]);
                None
            }
            _ => Some(
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": "Method not found" }
                })
                .to_string(),
            ),
        }
    }
}

pub(crate) struct Hub {
    pub(crate) addr: String,
    pub(crate) bridges: Mutex<HashMap<String, Arc<Bridge>>>,
}

pub(crate) static HUB: tokio::sync::OnceCell<Arc<Hub>> = tokio::sync::OnceCell::const_new();

pub(crate) async fn hub() -> AppResult<Arc<Hub>> {
    HUB.get_or_try_init(|| async {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let hub = Arc::new(Hub {
            addr: listener.local_addr()?.to_string(),
            bridges: Mutex::default(),
        });
        let accept = hub.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(accept.clone(), stream));
            }
        });
        Ok::<_, AppError>(hub)
    })
    .await
    .cloned()
}

async fn serve(hub: Arc<Hub>, stream: TcpStream) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let Ok(Some(token)) = lines.next_line().await else {
        return;
    };
    let bridge = hub
        .bridges
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(token.trim())
        .cloned();
    let shared = crate::mcp::share::pass(token.trim());
    if bridge.is_none() && shared.is_none() {
        return;
    }
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if write.write_all(line.as_bytes()).await.is_err()
                || write.write_all(b"\n").await.is_err()
                || write.flush().await.is_err()
            {
                break;
            }
        }
    });
    if let Some(pass) = shared {
        crate::mcp::share::serve(pass, lines, out_tx).await;
    } else if let Some(bridge) = bridge {
        bridge.lock().out = Some(out_tx.clone());
        while let Ok(Some(line)) = lines.next_line().await {
            if let Some(reply) = bridge.handle(&line) {
                let _ = out_tx.send(reply);
            }
        }
        bridge.lock().out = None;
    }
    writer.abort();
}

pub fn bridge_main() {
    use std::io::{BufRead, Write};
    let (Ok(addr), Ok(token)) = (std::env::var(ADDR_ENV), std::env::var(TOKEN_ENV)) else {
        eprintln!("zowncode tool bridge: not started by ZOwnCode");
        std::process::exit(2);
    };
    let Ok(mut up) = std::net::TcpStream::connect(&addr) else {
        eprintln!("zowncode tool bridge: ZOwnCode is not reachable");
        std::process::exit(1);
    };
    let _ = up.set_nodelay(true);
    if writeln!(up, "{token}").is_err() {
        std::process::exit(1);
    }
    let Ok(down) = up.try_clone() else {
        std::process::exit(1);
    };
    std::thread::spawn(move || {
        let mut out = std::io::stdout().lock();
        for line in std::io::BufReader::new(down).lines() {
            let Ok(line) = line else { break };
            if writeln!(out, "{line}").is_err() || out.flush().is_err() {
                break;
            }
        }
        std::process::exit(0);
    });
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if writeln!(up, "{line}").is_err() {
            break;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    Idle,
    AwaitingTools(Vec<String>),
}

struct Session {
    _child: Child,
    stdin: ChildStdin,
    events: mpsc::UnboundedReceiver<Value>,
    arrivals: mpsc::UnboundedReceiver<String>,
    _arrived: mpsc::UnboundedSender<String>,
    backlog: Vec<String>,
    stderr: Arc<Mutex<String>>,
    bridge: Option<Arc<Bridge>>,
    token: String,
    dir: PathBuf,
    config: [u8; 32],
    seen: usize,
    seen_hash: [u8; 32],
    phase: Phase,
    delivered: HashSet<String>,
    held: VecDeque<Value>,
    last_used: Instant,
}

impl Drop for Session {
    fn drop(&mut self) {
        kill_tree(&self._child);
        if let Some(hub) = HUB.get() {
            hub.bridges
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&self.token);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

static SESSIONS: LazyLock<Mutex<HashMap<String, Session>>> = LazyLock::new(Mutex::default);

fn sessions() -> std::sync::MutexGuard<'static, HashMap<String, Session>> {
    SESSIONS.lock().unwrap_or_else(|p| p.into_inner())
}

fn sweep() {
    let mut dead = Vec::new();
    {
        let mut map = sessions();
        let expired: Vec<String> = map
            .iter()
            .filter(|(_, s)| s.last_used.elapsed() > IDLE_TTL)
            .map(|(k, _)| k.clone())
            .collect();
        for k in expired {
            dead.extend(map.remove(&k));
        }
        while map.len() > MAX_IDLE {
            let Some(oldest) = map
                .iter()
                .min_by_key(|(_, s)| s.last_used)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            dead.extend(map.remove(&oldest));
        }
    }
    drop(dead);
}

pub fn end_run(chat_id: &str) {
    let stale = {
        let mut map = sessions();
        match map.get(chat_id) {
            Some(s) if s.phase != Phase::Idle => map.remove(chat_id),
            _ => None,
        }
    };
    drop(stale);
}

pub fn forget(chat_id: &str) {
    let gone = sessions().remove(chat_id);
    drop(gone);
}

pub fn shutdown() {
    let all: Vec<Session> = sessions().drain().map(|(_, s)| s).collect();
    drop(all);
}

fn digest(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    h.finalize().into()
}

fn config_hash(cfg: &ProviderConfig, req: &ChatRequest) -> [u8; 32] {
    let tools: String = req
        .tools
        .iter()
        .map(|t| format!("{}\u{1}{}\u{1}{}\u{2}", t.name, t.description, t.schema))
        .collect();
    let profile = Account::of(cfg)
        .profile
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    digest(&[
        cfg.id.as_bytes(),
        profile.as_bytes(),
        cfg.base_url.as_bytes(),
        req.model.as_bytes(),
        effort_arg(req.effort).as_bytes(),
        &if req.custom_window {
            req.context_window
        } else {
            0
        }
        .to_le_bytes(),
        req.system.as_bytes(),
        tools.as_bytes(),
    ])
}

fn messages_hash(messages: &[WireMessage]) -> [u8; 32] {
    let mut h = Sha256::new();
    let mut put = |tag: u8, bytes: &[u8]| {
        h.update([tag]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    };
    for m in messages {
        put(if m.role == WireRole::User { 1 } else { 2 }, &[]);
        for p in &m.parts {
            match p {
                WirePart::Text(t) => put(3, t.as_bytes()),
                WirePart::Image { data, .. } => put(4, data.as_bytes()),
                WirePart::Thinking { text, .. } => put(5, text.as_bytes()),
                WirePart::ToolCall { id, name, .. } => {
                    put(6, id.as_bytes());
                    put(7, name.as_bytes());
                }
                WirePart::ToolResult {
                    call_id, content, ..
                } => {
                    put(8, call_id.as_bytes());
                    put(9, content.as_bytes());
                }
            }
        }
    }
    h.finalize().into()
}

fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    format!("{}…", &s[..s.floor_char_boundary(max)])
}

pub(crate) fn render_history(messages: &[WireMessage]) -> String {
    let mut blocks: Vec<String> = Vec::new();
    for m in messages {
        let mut body = String::new();
        for p in &m.parts {
            match p {
                WirePart::Text(t) => {
                    body.push_str(t.trim());
                    body.push('\n');
                }
                WirePart::Image { .. } => body.push_str("[an image the user attached]\n"),
                WirePart::Thinking { .. } => {}
                WirePart::ToolCall { name, input, .. } => {
                    body.push_str(&format!(
                        "[called {name} with {}]\n",
                        clip(&input.to_string(), 600)
                    ));
                }
                WirePart::ToolResult {
                    name,
                    content,
                    is_error,
                    ..
                } => {
                    body.push_str(&format!(
                        "[{name} {}: {}]\n",
                        if *is_error { "failed" } else { "returned" },
                        clip(content.trim(), HISTORY_RESULT_CAP)
                    ));
                }
            }
        }
        if body.trim().is_empty() {
            continue;
        }
        let only_results = m
            .parts
            .iter()
            .all(|p| matches!(p, WirePart::ToolResult { .. }));
        let who = match m.role {
            WireRole::User if only_results => "Tool results",
            WireRole::User => "User",
            WireRole::Assistant => "You",
        };
        blocks.push(format!("{who}:\n{}", body.trim_end()));
    }
    let mut total = 0;
    let mut kept: Vec<&String> = Vec::new();
    for b in blocks.iter().rev() {
        total += b.len();
        if total > HISTORY_BUDGET && !kept.is_empty() {
            kept.push(&blocks[0]);
            break;
        }
        kept.push(b);
    }
    kept.reverse();
    kept.iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(crate) fn content_blocks(msg: &WireMessage) -> Vec<Value> {
    msg.parts
        .iter()
        .filter_map(|p| match p {
            WirePart::Text(t) if !t.is_empty() => Some(json!({ "type": "text", "text": t })),
            WirePart::Image { media_type, data } => Some(json!({
                "type": "image",
                "source": { "type": "base64", "media_type": media_type, "data": data }
            })),
            _ => None,
        })
        .collect()
}

fn opening_blocks(messages: &[WireMessage]) -> Vec<Value> {
    let speaks = |m: &WireMessage| {
        m.role == WireRole::User
            && m.parts
                .iter()
                .any(|p| matches!(p, WirePart::Text(_) | WirePart::Image { .. }))
    };
    let (prior, current) = match messages.split_last() {
        Some((last, rest)) if speaks(last) => (rest, Some(last)),
        _ => (messages, None),
    };
    let mut blocks = Vec::new();
    let history = render_history(prior);
    if !history.is_empty() {
        blocks.push(json!({
            "type": "text",
            "text": format!(
                "<conversation_history>\nThis conversation began earlier. What was said and done so far, oldest first:\n\n{history}\n</conversation_history>"
            )
        }));
    }
    match current {
        Some(m) => blocks.extend(content_blocks(m)),
        None => blocks.push(json!({
            "type": "text",
            "text": "Continue from where the conversation above left off."
        })),
    }
    blocks
}

pub(crate) fn said_between(messages: &[WireMessage]) -> Option<&WireMessage> {
    let last = messages.last()?;
    let speaks = last.role == WireRole::User
        && last
            .parts
            .iter()
            .all(|p| matches!(p, WirePart::Text(_) | WirePart::Image { .. }));
    (speaks && !last.parts.is_empty()).then_some(last)
}

pub(crate) fn user_line(blocks: Vec<Value>) -> String {
    json!({ "type": "user", "message": { "role": "user", "content": blocks } }).to_string()
}

pub(crate) fn user_line_as(id: &str, blocks: Vec<Value>) -> String {
    json!({
        "type": "user",
        "uuid": id,
        "message": { "role": "user", "content": blocks }
    })
    .to_string()
}

pub(crate) fn write_private(path: &Path, content: &str) -> AppResult<()> {
    std::fs::write(path, content)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub(crate) fn bridge_env(hub: &Hub, token: &str) -> Vec<(String, String)> {
    let mut env = vec![
        (ADDR_ENV.to_string(), hub.addr.clone()),
        (TOKEN_ENV.to_string(), token.to_string()),
    ];
    for k in ["LD_LIBRARY_PATH", "APPDIR", "APPIMAGE"] {
        if let Ok(v) = std::env::var(k) {
            env.push((k.to_string(), v));
        }
    }
    env
}

pub(crate) fn bridge_entry(hub: &Hub, token: &str) -> AppResult<Value> {
    let env: serde_json::Map<String, Value> = bridge_env(hub, token)
        .into_iter()
        .map(|(k, v)| (k, json!(v)))
        .collect();
    Ok(json!({
        "type": "stdio",
        "command": std::env::current_exe()?.to_string_lossy(),
        "args": [BRIDGE_FLAG],
        "env": env,
    }))
}

pub(crate) fn bridge_config(hub: &Hub, token: &str) -> AppResult<Value> {
    Ok(json!({ "mcpServers": { SERVER: bridge_entry(hub, token)? } }))
}

impl Session {
    async fn start(cfg: &ProviderConfig, req: &ChatRequest) -> AppResult<Session> {
        let account = Account::of(cfg);
        let bin = locate(&account.command).ok_or_else(|| {
            AppError::provider(
                "Claude Code isn't installed on this computer. Install it, sign in with your Claude plan, then try again.",
            )
        })?;
        let root = workdir();
        let cwd = root.join("workspace");
        let token = format!("{}{}", crate::util::new_id(), crate::util::new_id()).replace('-', "");
        let dir = root.join("sessions").join(&token[..24]);
        std::fs::create_dir_all(&cwd)?;
        std::fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }

        let mut system = req.system.clone();
        if !req.tools.is_empty() {
            system.push_str(&format!(
                "\n\nTool names: every tool named in these instructions is exposed to you with the prefix {TOOL_PREFIX} \
                 (read_file is {TOOL_PREFIX}read_file). They are your only tools."
            ));
        }
        let system_path = dir.join("system.md");
        write_private(&system_path, &system)?;
        let settings_path = dir.join("settings.json");
        write_private(&settings_path, r#"{"showThinkingSummaries":true}"#)?;

        let (arrived_tx, arrivals) = mpsc::unbounded_channel();
        let mut cmd = claude(&bin, &account);
        cmd.args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--no-session-persistence",
            "--disable-slash-commands",
            "--strict-mcp-config",
            "--setting-sources",
            "user",
            "--tools",
            "",
            "--effort",
            effort_arg(req.effort),
        ]);
        cmd.arg("--system-prompt-file").arg(&system_path);
        cmd.arg("--settings").arg(&settings_path);
        if req.model != "default" {
            cmd.args(["--model", &req.model]);
        }
        if req.custom_window {
            set_window(&mut cmd, req.context_window);
        }

        let bridge = if req.tools.is_empty() {
            None
        } else {
            let hub = hub().await?;
            let bridge = Arc::new(Bridge::new(req.tools.clone(), arrived_tx.clone()));
            hub.bridges
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(token.clone(), bridge.clone());
            let mcp = bridge_config(&hub, &token)?;
            let mcp_path = dir.join("mcp.json");
            write_private(&mcp_path, &mcp.to_string())?;
            cmd.arg("--mcp-config").arg(&mcp_path);
            cmd.args(["--allowedTools", &format!("mcp__{SERVER}")]);
            Some(bridge)
        };

        cmd.current_dir(&cwd)
            .env("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "0")
            .env("CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS", "0")
            .env_remove("CLAUDE_AUTO_BACKGROUND_TASKS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::provider(format!("Couldn't start Claude Code: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::internal("no stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::internal("no stdout"))?;
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(stderr) = child.stderr.take() {
            let tail = stderr_tail.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    log::debug!("claude code: {l}");
                    let mut t = tail.lock().unwrap_or_else(|p| p.into_inner());
                    t.push_str(&l);
                    t.push('\n');
                    if t.len() > 4000 {
                        let cut = t.ceil_char_boundary(t.len() - 2000);
                        t.drain(..cut);
                    }
                }
            });
        }
        let (ev_tx, events) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && ev_tx.send(v).is_err()
                {
                    break;
                }
            }
        });

        Ok(Session {
            _child: child,
            stdin,
            events,
            arrivals,
            _arrived: arrived_tx,
            backlog: Vec::new(),
            stderr: stderr_tail,
            bridge,
            token,
            dir,
            config: config_hash(cfg, req),
            seen: 0,
            seen_hash: [0; 32],
            phase: Phase::Idle,
            delivered: HashSet::new(),
            held: VecDeque::new(),
            last_used: Instant::now(),
        })
    }

    async fn say_between(&mut self, blocks: Vec<Value>) -> AppResult<()> {
        let id = crate::util::new_id();
        let line = user_line_as(&id, blocks);
        let sent = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.write_all(b"\n").await?;
            self.stdin.flush().await
        };
        sent.await.map_err(|_| self.exit_error())?;
        let arrived = async {
            while let Some(v) = self.events.recv().await {
                let known = v["type"] == "command_lifecycle" && v["command_uuid"] == id.as_str();
                self.held.push_back(v);
                if known {
                    break;
                }
            }
        };
        let _ = tokio::time::timeout(ARRIVAL_LIMIT, arrived).await;
        Ok(())
    }

    async fn say(&mut self, blocks: Vec<Value>) -> AppResult<()> {
        let line = user_line(blocks);
        let sent = async {
            self.stdin.write_all(line.as_bytes()).await?;
            self.stdin.write_all(b"\n").await?;
            self.stdin.flush().await
        };
        sent.await.map_err(|_| self.exit_error())
    }

    fn exit_error(&self) -> AppError {
        let tail = self
            .stderr
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let detail = tail.lines().rev().find(|l| !l.trim().is_empty());
        AppError::provider(match detail {
            Some(d) => format!("Claude Code stopped unexpectedly: {}", d.trim()),
            None => "Claude Code stopped unexpectedly.".into(),
        })
    }

    fn continues(&self, req: &ChatRequest) -> Option<Vec<(String, String, bool)>> {
        match &self.phase {
            Phase::AwaitingTools(ids) => {
                let mut found = Vec::new();
                for id in ids {
                    let hit = req.messages.iter().rev().find_map(|m| {
                        m.parts.iter().find_map(|p| match p {
                            WirePart::ToolResult {
                                call_id,
                                content,
                                is_error,
                                ..
                            } if call_id == id => Some((id.clone(), content.clone(), *is_error)),
                            _ => None,
                        })
                    })?;
                    found.push(hit);
                }
                Some(found)
            }
            Phase::Idle => {
                let n = req.messages.len();
                let last = req.messages.last()?;
                let fits = n == self.seen + 2
                    && last.role == WireRole::User
                    && !content_blocks(last).is_empty()
                    && messages_hash(&req.messages[..self.seen]) == self.seen_hash;
                fits.then(Vec::new)
            }
        }
    }
}

pub(crate) fn failed(text: &str, limits: Option<&PlanUsage>) -> AppError {
    AppError::refused(friendly(text, limits))
}

fn friendly(text: &str, limits: Option<&PlanUsage>) -> String {
    let lower = text.to_lowercase();
    if lower.contains("/login")
        || lower.contains("not logged in")
        || lower.contains("authentication")
    {
        return "Claude Code isn't signed in for this account. Open Settings, then Providers, and sign in again.".into();
    }
    if crate::agent::failover::says_limit(text) || limits.is_some_and(|l| l.status == "rejected") {
        return "This Claude account has reached its plan's usage limit. Switch to another account or model, or wait for it to reset.".into();
    }
    format!("Claude Code: {}", text.trim())
}

pub(crate) fn synthetic(v: &Value) -> Option<(String, bool)> {
    if v["message"]["model"] != "<synthetic>" {
        return None;
    }
    let text: String = v["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if text.trim().is_empty() {
        return None;
    }
    let failed = v["error"].is_string()
        || v["isApiErrorMessage"] == true
        || crate::agent::failover::says_limit(&text);
    Some((text, failed))
}

pub(crate) fn plan_usage(info: &Value) -> PlanUsage {
    let label = |k: &str| match k {
        "five_hour" => Some("This session"),
        "seven_day" => Some("This week"),
        _ => None,
    };
    let mut windows: Vec<UsageWindow> = Vec::new();
    if let Some(map) = info["unifiedWindows"].as_object() {
        for (k, w) in map {
            if let (Some(l), Some(used)) = (label(k), w["utilization"].as_f64()) {
                windows.push(UsageWindow {
                    label: l.into(),
                    used,
                    resets_at: w["resetsAt"].as_i64(),
                    resets: None,
                });
            }
        }
    }
    if let (Some(l), Some(used)) = (
        info["rateLimitType"].as_str().and_then(label),
        info["utilization"].as_f64(),
    ) && !windows.iter().any(|w| w.label == l)
    {
        windows.push(UsageWindow {
            label: l.into(),
            used,
            resets_at: info["resetsAt"].as_i64(),
            resets: None,
        });
    }
    windows.sort_by_key(|w| w.label != "This session");
    PlanUsage {
        status: info["status"].as_str().unwrap_or("allowed").to_string(),
        windows,
        checked_at: crate::util::now_ms(),
    }
}

enum Block {
    Text,
    Thinking {
        signature: String,
    },
    Tool {
        id: String,
        name: String,
        json: String,
    },
}

#[derive(PartialEq)]
enum Fate {
    Parked,
    SelfAnswered,
}

async fn pump(s: &mut Session, tx: &EventTx) -> AppResult<()> {
    let mut blocks: HashMap<u64, Block> = HashMap::new();
    let mut usage = Usage::default();
    let mut stop = StopReason::EndTurn;
    let mut announced: Vec<String> = Vec::new();
    let mut fates: HashMap<String, Fate> = HashMap::new();
    let mut message_done = false;
    let mut synthetic: Option<String> = None;
    let mut cut = false;
    let mut produced = false;
    let mut limits: Option<PlanUsage> = None;

    let mut grace: Option<Instant> = None;

    for id in std::mem::take(&mut s.backlog) {
        fates.insert(id, Fate::Parked);
    }

    loop {
        let known = announced.iter().all(|id| fates.contains_key(id));
        let parked = announced
            .iter()
            .any(|id| fates.get(id) == Some(&Fate::Parked));
        if message_done && parked {
            let due = *grace.get_or_insert_with(|| Instant::now() + HANDOFF_GRACE);
            if known || Instant::now() >= due {
                let waiting: Vec<String> = announced
                    .iter()
                    .filter(|id| fates.get(*id) != Some(&Fate::SelfAnswered))
                    .cloned()
                    .collect();
                s.phase = Phase::AwaitingTools(waiting);
                send(tx, StreamEvent::Stop(StopReason::ToolUse))?;
                return Ok(());
            }
        } else if message_done && known {
            announced.clear();
            message_done = false;
            grace = None;
        }

        let wait = match grace {
            Some(due) if message_done => due.saturating_duration_since(Instant::now()),
            _ if message_done => TOOL_HANDOFF_LIMIT,
            _ => SILENCE_LIMIT,
        };
        let ev = tokio::select! {
            biased;
            id = s.arrivals.recv() => {
                if let Some(id) = id {
                    fates.insert(id, Fate::Parked);
                }
                continue;
            }
            v = std::future::ready(s.held.pop_front()), if !s.held.is_empty() => Ok(v),
            ev = tokio::time::timeout(wait, s.events.recv()) => ev,
        };
        let v = match ev {
            Err(_) if message_done && grace.is_some() => continue,
            Err(_) => {
                return Err(AppError::provider(
                    "Claude Code stopped responding. Try sending the message again.",
                ));
            }
            Ok(None) => return Err(s.exit_error()),
            Ok(Some(v)) => v,
        };
        if !v["parent_tool_use_id"].is_null() {
            continue;
        }
        match v["type"].as_str().unwrap_or_default() {
            "stream_event" => {
                let e = &v["event"];
                match e["type"].as_str().unwrap_or_default() {
                    "message_start" => {
                        cut = false;
                        for id in announced.drain(..) {
                            fates.entry(id).or_insert(Fate::SelfAnswered);
                        }
                        message_done = false;
                        let u = &e["message"]["usage"];
                        usage = Usage {
                            input_tokens: u["input_tokens"].as_u64().unwrap_or(0),
                            cache_read_tokens: u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                            cache_write_tokens: u["cache_creation_input_tokens"]
                                .as_u64()
                                .unwrap_or(0),
                            output_tokens: 0,
                            context_tokens: None,
                            logged: None,
                        };
                    }
                    "content_block_start" => {
                        let idx = e["index"].as_u64().unwrap_or(0);
                        let cb = &e["content_block"];
                        match cb["type"].as_str().unwrap_or_default() {
                            "text" => {
                                blocks.insert(idx, Block::Text);
                            }
                            "thinking" | "redacted_thinking" => {
                                blocks.insert(
                                    idx,
                                    Block::Thinking {
                                        signature: String::new(),
                                    },
                                );
                                send(tx, StreamEvent::Thinking(String::new()))?;
                            }
                            "tool_use" => {
                                let id = cb["id"].as_str().unwrap_or_default().to_string();
                                let raw = cb["name"].as_str().unwrap_or_default();
                                let name = raw.strip_prefix(TOOL_PREFIX).unwrap_or(raw).to_string();
                                send(
                                    tx,
                                    StreamEvent::ToolStart {
                                        id: id.clone(),
                                        name: name.clone(),
                                    },
                                )?;
                                blocks.insert(
                                    idx,
                                    Block::Tool {
                                        id,
                                        name,
                                        json: String::new(),
                                    },
                                );
                            }
                            _ => {}
                        }
                    }
                    "content_block_delta" => {
                        let idx = e["index"].as_u64().unwrap_or(0);
                        let d = &e["delta"];
                        match (d["type"].as_str().unwrap_or_default(), blocks.get_mut(&idx)) {
                            ("text_delta", _) => {
                                let t = d["text"].as_str().unwrap_or_default();
                                if !t.is_empty() {
                                    produced = true;
                                    send(tx, StreamEvent::Text(t.into()))?;
                                }
                            }
                            ("thinking_delta", _) => {
                                let t = d["thinking"].as_str().unwrap_or_default();
                                if !t.is_empty() {
                                    send(tx, StreamEvent::Thinking(t.into()))?;
                                }
                            }
                            ("signature_delta", Some(Block::Thinking { signature })) => {
                                signature.push_str(d["signature"].as_str().unwrap_or_default());
                            }
                            ("input_json_delta", Some(Block::Tool { id, json, .. })) => {
                                let part = d["partial_json"].as_str().unwrap_or_default();
                                json.push_str(part);
                                send(
                                    tx,
                                    StreamEvent::ToolDelta {
                                        id: id.clone(),
                                        json: part.into(),
                                    },
                                )?;
                            }
                            _ => {}
                        }
                    }
                    "content_block_stop" => {
                        let idx = e["index"].as_u64().unwrap_or(0);
                        match blocks.remove(&idx) {
                            Some(Block::Thinking { .. }) => {
                                send(tx, StreamEvent::ThinkingEnd { opaque: None })?;
                            }
                            Some(Block::Tool { id, name, json }) => {
                                produced = true;
                                let input = parse_tool_json(&json);
                                if let Some(b) = &s.bridge {
                                    b.announce(&id, &name, &input);
                                }
                                announced.push(id.clone());
                                send(
                                    tx,
                                    StreamEvent::ToolEnd {
                                        id,
                                        input,
                                        opaque: None,
                                    },
                                )?;
                            }
                            _ => {}
                        }
                    }
                    "message_delta" => {
                        if let Some(out) = e["usage"]["output_tokens"].as_u64() {
                            usage.output_tokens = out;
                        }
                        if let Some(reason) = e["delta"]["stop_reason"].as_str() {
                            stop = match reason {
                                "end_turn" | "stop_sequence" => StopReason::EndTurn,
                                "tool_use" => StopReason::ToolUse,
                                "max_tokens" => StopReason::MaxTokens,
                                "refusal" => StopReason::Refusal(
                                    e["delta"]["stop_details"]["explanation"]
                                        .as_str()
                                        .or_else(|| e["delta"]["stop_details"]["category"].as_str())
                                        .map(str::to_owned),
                                ),
                                other => StopReason::Other(other.into()),
                            };
                            send(tx, StreamEvent::Usage(usage.clone()))?;
                        }
                    }
                    "message_stop" => {
                        message_done = !announced.is_empty();
                    }
                    _ => {}
                }
            }
            "user" => {
                let Some(items) = v["message"]["content"].as_array() else {
                    continue;
                };
                for item in items.iter().filter(|i| i["type"] == "tool_result") {
                    let id = item["tool_use_id"].as_str().unwrap_or_default().to_string();
                    if s.delivered.contains(&id) || fates.get(&id) == Some(&Fate::Parked) {
                        continue;
                    }
                    let text = match &item["content"] {
                        Value::String(t) => t.clone(),
                        Value::Array(a) => a
                            .iter()
                            .filter_map(|c| c["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                    fates.insert(id.clone(), Fate::SelfAnswered);
                    send(
                        tx,
                        StreamEvent::ToolRejected {
                            id,
                            message: if text.trim().is_empty() {
                                "Claude Code did not run this tool.".into()
                            } else {
                                text
                            },
                        },
                    )?;
                }
            }
            "assistant" => {
                if let Some((text, failed)) = self::synthetic(&v) {
                    synthetic = Some(text);
                    cut = failed;
                }
            }
            "system" => {
                if v["subtype"] == "init"
                    && let Some(model) = v["model"].as_str().filter(|m| m.starts_with("claude-"))
                {
                    send(tx, StreamEvent::Model(model.to_string()))?;
                }
            }
            "rate_limit_event" => {
                let l = plan_usage(&v["rate_limit_info"]);
                send(tx, StreamEvent::Limits(l.clone()))?;
                limits = Some(l);
            }
            "result" => {
                s.phase = Phase::Idle;
                let failed = v["is_error"].as_bool().unwrap_or(false);
                if failed || cut || (synthetic.is_some() && !produced) {
                    let text = v["result"]
                        .as_str()
                        .filter(|t| !t.trim().is_empty() && !cut)
                        .map(str::to_owned)
                        .or(synthetic)
                        .unwrap_or_else(|| "The request failed.".into());
                    return Err(self::failed(&text, limits.as_ref()));
                }
                send(tx, StreamEvent::Stop(stop))?;
                return Ok(());
            }
            _ => {}
        }
    }
}

pub async fn stream(cfg: &ProviderConfig, req: &ChatRequest, tx: EventTx) -> AppResult<()> {
    sweep();
    let config = config_hash(cfg, req);
    let held = req.session.as_ref().and_then(|k| sessions().remove(k));
    let resumed = held.and_then(|s| {
        if s.config != config {
            return None;
        }
        let results = s.continues(req)?;
        Some((s, results))
    });

    let mut session = match resumed {
        Some((mut s, results)) => {
            if results.is_empty() {
                let last = req.messages.last().map(content_blocks).unwrap_or_default();
                s.say(last).await?;
            } else if let Some(bridge) = s.bridge.clone() {
                if let Some(m) = said_between(&req.messages) {
                    s.say_between(content_blocks(m)).await?;
                }
                for (id, content, is_error) in results {
                    s.delivered.insert(id.clone());
                    bridge.resolve(&id, content, is_error);
                }
            }
            s
        }
        None => {
            let mut s = Session::start(cfg, req).await?;
            s.say(opening_blocks(&req.messages)).await?;
            s
        }
    };

    pump(&mut session, &tx).await?;

    while let Ok(id) = session.arrivals.try_recv() {
        session.backlog.push(id);
    }
    session.seen = req.messages.len();
    session.seen_hash = messages_hash(&req.messages);
    session.last_used = Instant::now();
    if let Some(key) = &req.session {
        let replaced = sessions().insert(key.clone(), session);
        drop(replaced);
        tokio::spawn(async {
            tokio::time::sleep(IDLE_TTL + Duration::from_secs(2)).await;
            sweep();
        });
    }
    Ok(())
}

pub async fn whoami(account: &Account) -> Option<String> {
    let bin = locate(&account.command)?;
    let raw = capture(claude(&bin, account), &["auth", "status", "--json"]).await?;
    let v: Value = serde_json::from_str(raw.trim()).ok()?;
    if !v["loggedIn"].as_bool().unwrap_or(false) {
        return None;
    }
    v["email"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> WireMessage {
        WireMessage {
            role: WireRole::User,
            parts: vec![WirePart::Text(text.into())],
        }
    }

    fn assistant(text: &str) -> WireMessage {
        WireMessage {
            role: WireRole::Assistant,
            parts: vec![WirePart::Text(text.into())],
        }
    }

    #[test]
    fn a_custom_window_reaches_claude_code() {
        for (wanted, sent) in [(250_000, "250000"), (40_000, "100000")] {
            let mut cmd = Command::new("claude");
            set_window(&mut cmd, wanted);
            let found = cmd.as_std().get_envs().any(|(k, v)| {
                k == "CLAUDE_CODE_AUTO_COMPACT_WINDOW" && v.is_some_and(|v| v == sent)
            });
            assert!(found, "{wanted}");
        }
    }

    #[test]
    fn first_message_is_sent_as_is() {
        let blocks = opening_blocks(&[user("hello")]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["text"], "hello");
    }

    #[test]
    fn earlier_turns_become_a_history_block() {
        let blocks = opening_blocks(&[
            user("what is in a.txt?"),
            WireMessage {
                role: WireRole::Assistant,
                parts: vec![WirePart::ToolCall {
                    id: "t1".into(),
                    name: "read_file".into(),
                    input: json!({ "path": "a.txt" }),
                    opaque: None,
                }],
            },
            WireMessage {
                role: WireRole::User,
                parts: vec![WirePart::ToolResult {
                    call_id: "t1".into(),
                    name: "read_file".into(),
                    content: "alpha".into(),
                    is_error: false,
                }],
            },
            assistant("It says alpha."),
            user("and b.txt?"),
        ]);
        assert_eq!(blocks.len(), 2);
        let history = blocks[0]["text"].as_str().unwrap();
        assert!(history.contains("User:\nwhat is in a.txt?"));
        assert!(history.contains("[called read_file with {\"path\":\"a.txt\"}]"));
        assert!(history.contains("Tool results:\n[read_file returned: alpha]"));
        assert!(history.contains("You:\nIt says alpha."));
        assert_eq!(blocks[1]["text"], "and b.txt?");
    }

    #[test]
    fn trailing_tool_results_ask_to_continue() {
        let blocks = opening_blocks(&[
            user("go"),
            WireMessage {
                role: WireRole::User,
                parts: vec![WirePart::ToolResult {
                    call_id: "t1".into(),
                    name: "list_dir".into(),
                    content: "a".into(),
                    is_error: false,
                }],
            },
        ]);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[1]["text"].as_str().unwrap().starts_with("Continue"));
    }

    #[test]
    fn bridge_answers_protocol_requests() {
        let (arrived, mut arrivals) = mpsc::unbounded_channel();
        let bridge = Bridge::new(
            vec![ToolSpec {
                name: "read_file".into(),
                description: "Read a file.".into(),
                schema: json!({ "type": "object" }),
            }],
            arrived,
        );
        let (out, mut sent) = mpsc::unbounded_channel();
        bridge.lock().out = Some(out);

        let init: Value = serde_json::from_str(
            &bridge
                .handle(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        assert!(
            bridge
                .handle(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
                .is_none()
        );
        let unknown: Value = serde_json::from_str(
            &bridge
                .handle(r#"{"jsonrpc":"2.0","id":"p","method":"server/discover"}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        let list: Value = serde_json::from_str(
            &bridge
                .handle(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(list["result"]["tools"][0]["name"], "read_file");

        assert!(bridge
            .handle(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_file","arguments":{"path":"a"},"_meta":{"claudecode/toolUseId":"toolu_1"}}}"#)
            .is_none());
        assert_eq!(arrivals.try_recv().unwrap(), "toolu_1");
        assert!(sent.try_recv().is_err());
        bridge.resolve("toolu_1", "contents".into(), false);
        let reply: Value = serde_json::from_str(&sent.try_recv().unwrap()).unwrap();
        assert_eq!(reply["id"], 2);
        assert_eq!(reply["result"]["content"][0]["text"], "contents");
        assert_eq!(reply["result"]["isError"], false);

        bridge.resolve("toolu_2", "early".into(), true);
        bridge.announce("toolu_2", "read_file", &json!({ "path": "b" }));
        assert!(bridge
            .handle(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"read_file","arguments":{"path":"b"}}}"#)
            .is_none());
        let reply: Value = serde_json::from_str(&sent.try_recv().unwrap()).unwrap();
        assert_eq!(reply["id"], 3);
        assert_eq!(reply["result"]["isError"], true);
    }

    #[test]
    fn reads_plan_usage_events() {
        let u = plan_usage(&json!({
            "status": "allowed",
            "unifiedWindows": {
                "seven_day": { "utilization": 0.11, "resetsAt": 900 },
                "five_hour": { "utilization": 0.8, "resetsAt": 100 }
            }
        }));
        assert_eq!(u.windows.len(), 2);
        assert_eq!(u.windows[0].label, "This session");
        assert_eq!(u.windows[0].used, 0.8);
        assert_eq!(u.windows[1].resets_at, Some(900));

        let single = plan_usage(&json!({
            "status": "allowed_warning",
            "rateLimitType": "seven_day",
            "utilization": 0.94,
            "resetsAt": 500
        }));
        assert_eq!(single.windows.len(), 1);
        assert_eq!(single.windows[0].label, "This week");

        let mut kept = u.clone();
        kept.absorb(single);
        assert_eq!(kept.windows.len(), 2);
        assert_eq!(kept.windows[0].used, 0.8);
        assert_eq!(kept.windows[1].used, 0.94);
        assert_eq!(kept.status, "allowed_warning");
    }

    #[test]
    fn reset_times_become_moments() {
        use chrono::TimeZone;
        let at = |y, mo, d, h, m| {
            chrono::Local
                .with_ymd_and_hms(y, mo, d, h, m, 0)
                .earliest()
                .unwrap()
        };
        let now = at(2026, 12, 22, 17, 30);
        let read = |t: &str| reset_time(t, now);
        assert_eq!(
            read("Dec 22, 6pm"),
            Some(at(2026, 12, 22, 18, 0).timestamp())
        );
        assert_eq!(
            read("Dec 28, 12am"),
            Some(at(2026, 12, 28, 0, 0).timestamp())
        );
        assert_eq!(
            read("Dec 23, 3:19am"),
            Some(at(2026, 12, 23, 3, 19).timestamp())
        );
        assert_eq!(read("Jan 2, 12pm"), Some(at(2027, 1, 2, 12, 0).timestamp()));
        assert_eq!(read("5pm"), Some(at(2026, 12, 23, 17, 0).timestamp()));
        assert_eq!(read("6pm"), Some(at(2026, 12, 22, 18, 0).timestamp()));
        assert_eq!(read("soon"), None);
        assert_eq!(read("Foo 3, 6pm"), None);
    }

    #[test]
    fn reads_the_usage_report() {
        let w = parse_usage(
            "You are currently using your subscription to power your Claude Code usage\n\n\
             Current session: 99% used · resets Nov 10, 3:19am (Europe/Berlin)\n\
             Current week (all models): 20% used · resets Nov 15, 11:59pm (Europe/Berlin)\n\
             Current week (Fable): 27% used · resets Nov 15, 11:59pm (Europe/Berlin)\n\n\
             What's contributing to your usage?\n  92%  Start fresh when you switch tasks",
        );
        assert_eq!(w.len(), 3);
        assert_eq!(w[0].label, "This session");
        assert_eq!(w[0].used, 0.99);
        assert_eq!(w[0].resets.as_deref(), Some("Nov 10, 3:19am"));
        assert_eq!(w[1].label, "This week");
        assert_eq!(w[2].label, "This week, Fable");
        assert_eq!(w[2].used, 0.27);
        assert!(parse_usage("You are using an API key.").is_empty());
        assert_eq!(PlanUsage::from_windows(w).status, "allowed_warning");
    }

    #[test]
    fn history_hash_tracks_changes() {
        let a = vec![user("one"), assistant("two")];
        let mut b = a.clone();
        assert_eq!(messages_hash(&a), messages_hash(&b));
        b[1] = assistant("three");
        assert_ne!(messages_hash(&a), messages_hash(&b));
    }

    #[test]
    fn an_old_version_names_what_it_lacks() {
        let lacks = |v: &str| newer_models(v).map(|n| (n.models.join(", "), n.version));
        assert_eq!(
            lacks("2.1.290"),
            Some((
                "Opus 5.6, Sonnet 5.6, Fable 5.2, Haiku 5.5".into(),
                "2.1.354".into()
            ))
        );
        assert_eq!(
            lacks("2.1.352"),
            Some(("Opus 5.6, Sonnet 5.6".into(), "2.1.354".into()))
        );
        for fine in ["2.1.354", "2.1.356", "2.2.0", "3.0.0-beta.1", "unknown", ""] {
            assert_eq!(lacks(fine), None, "{fine}");
        }
    }

    #[test]
    fn the_last_line_is_kept_without_colors() {
        assert_eq!(
            last_words("Checking\n\x1b[31mNo permission\x1b[0m\n\n").as_deref(),
            Some("No permission")
        );
        assert_eq!(last_words("\n"), None);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_update_counts_only_with_a_new_version() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("zown-update-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("claude");
        let script = |on_update: &str| {
            let next = dir.join("next");
            let text = format!(
                "#!/bin/sh\ncd '{}'\ncase \"$1\" in\n--version) echo \"$(cat version) (Claude Code)\";;\nupdate) {on_update};;\nesac\n",
                dir.display()
            );
            std::fs::write(&next, text).unwrap();
            std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::rename(&next, &bin).unwrap();
        };
        std::fs::write(dir.join("version"), "2.1.290").unwrap();
        let account = Account {
            command: bin.to_string_lossy().into_owned(),
            profile: None,
        };
        script("echo 'No write permission' >&2; exit 1");
        let failed = update(&account).await.unwrap_err().message;
        assert!(failed.contains("still at 2.1.290"), "{failed}");
        assert!(failed.contains("No write permission"), "{failed}");
        script("echo 2.1.356 > version");
        update(&account).await.unwrap();
        assert_eq!(version(&bin).await.as_deref(), Some("2.1.356"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
