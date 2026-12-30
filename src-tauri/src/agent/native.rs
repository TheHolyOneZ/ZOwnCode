mod acp;
pub mod bring;
mod live;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::AppHandle;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::approvals::Decision;
use super::builder::MessageBuilder;
use super::inbox::Waiting;
use super::turn::on_event;
use super::{RunMode, context, keep, save, undo, update_call};
use crate::domain::{
    ApprovalMode, AskedQuestion, Chat, FileDiff, Message, ModelInfo, PlanStatus, PlanUsage,
    Project, ProviderKind, QuestionOption, Role, RunStatus, ToolMeta, ToolStatus, Usage,
};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::events::{AgentEvent, emit};
use crate::mcp::share::{self, Offer};
use crate::providers::claude_code::{self as cc, Account};
use crate::providers::{
    ProviderConfig, StopReason, StreamEvent, WireMessage, WirePart, codex as cx,
};
use crate::state::AppState;
use crate::tools::{
    self, safebox,
    snapshot::{Change, Shot, only_looks},
};
use live::Live;

const ASK: &str = "AskUserQuestion";
const PLAN: &str = "ExitPlanMode";
const OUTPUT_CAP: usize = 60_000;
const NO_ANSWER: &str = "No answer. Decide yourself.";
const MISSING_SESSION: &str = "No conversation found";
const COMPARE_LIMIT: Duration = Duration::from_secs(10);
const UNREAD_LIMIT: Duration = Duration::from_secs(45);
const WIND_DOWN: Duration = Duration::from_secs(3);

pub use live::{let_go, look_again, shutdown, watching};

pub fn parked() -> usize {
    live::count()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Record {
    provider: String,
    session: String,
    cwd: String,
    upto: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    fork: bool,
}

fn key(chat_id: &str) -> String {
    format!("native.session.{chat_id}")
}

pub fn forget(state: &AppState, chat_id: &str) {
    live::let_go(chat_id);
    let _ = state.db.delete_setting(&key(chat_id));
}

fn known(saved: Option<Value>) -> Vec<Record> {
    let list = match saved {
        Some(v @ Value::Array(_)) => serde_json::from_value(v).ok(),
        Some(v) => serde_json::from_value(v).ok().map(|r| vec![r]),
        None => None,
    };
    list.unwrap_or_default()
}

fn records(state: &AppState, chat_id: &str) -> Vec<Record> {
    known(state.db.get_setting(&key(chat_id)).ok().flatten())
}

fn others(state: &AppState, chat_id: &str, provider: &str) -> Vec<Record> {
    let mut list = records(state, chat_id);
    list.retain(|r| r.provider != provider);
    list
}

fn stopped() -> AppError {
    AppError::new(ErrorKind::Cancelled, "Stopped")
}

fn clip(s: &str) -> String {
    if s.len() <= OUTPUT_CAP {
        return s.to_string();
    }
    let cut = s.floor_char_boundary(OUTPUT_CAP);
    format!("{}\n… (cut, {} more bytes)", &s[..cut], s.len() - cut)
}

fn claude_name(raw: &str) -> &str {
    match raw {
        "Read" => "read_file",
        "Write" => "write_file",
        "Edit" | "MultiEdit" | "NotebookEdit" => "edit_file",
        "Bash" => "run_command",
        "Glob" => "glob",
        "Grep" => "grep",
        "LS" => "list_dir",
        "WebFetch" => "web_fetch",
        "WebSearch" => "web_search",
        "TodoWrite" => "todo_write",
        "Task" | "Agent" => "agent",
        "Skill" => "skill",
        ASK => "ask_user",
        PLAN => "native_plan",
        "EnterPlanMode" => "enter_plan",
        other => other,
    }
}

fn asked(input: &Value) -> Vec<AskedQuestion> {
    let text = |v: &Value| {
        v.as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    input["questions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|q| {
            Some(AskedQuestion {
                question: text(&q["question"])?,
                header: text(&q["header"]),
                options: q["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|o| {
                        Some(QuestionOption {
                            label: text(&o["label"])?,
                            description: text(&o["description"]),
                        })
                    })
                    .collect(),
                multiple: q["multiSelect"].as_bool().unwrap_or(false),
                answer: None,
            })
        })
        .collect()
}

fn with_answers(input: &Value, list: &[AskedQuestion]) -> Value {
    let answers: serde_json::Map<String, Value> = list
        .iter()
        .filter_map(|q| Some((q.question.clone(), json!(q.answer.as_ref()?))))
        .collect();
    let mut out = input.clone();
    out["answers"] = Value::Object(answers);
    out
}

fn edits_file(raw: &str) -> bool {
    matches!(raw, "Write" | "Edit" | "MultiEdit" | "NotebookEdit")
}

fn file_of(input: &Value) -> Option<String> {
    ["file_path", "notebook_path", "path"]
        .iter()
        .find_map(|k| input[*k].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn todo_status(s: &str) -> &'static str {
    match s {
        "completed" | "done" => "done",
        "in_progress" => "in_progress",
        _ => "pending",
    }
}

fn normalize(raw: &str, input: &Value) -> Value {
    let mut out = input.as_object().cloned().unwrap_or_default();
    match claude_name(raw) {
        "grep" | "glob" => {
            if let Some(p) = out.remove("path") {
                out.insert("in".into(), p);
            }
        }
        "todo_write" => {
            let todos: Vec<Value> = input["todos"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| {
                    json!({
                        "text": t["content"].as_str().or_else(|| t["text"].as_str()).unwrap_or_default(),
                        "status": todo_status(t["status"].as_str().unwrap_or_default()),
                    })
                })
                .collect();
            out.insert("todos".into(), json!(todos));
        }
        "skill" => {
            if let Some(s) = input["skill"].as_str() {
                out.insert("name".into(), json!(s));
            }
        }
        "agent" => {
            let what = input["description"]
                .as_str()
                .or_else(|| input["subagent_type"].as_str())
                .unwrap_or_default();
            out.insert("name".into(), json!(what));
        }
        _ => {
            if let Some(p) = file_of(input) {
                out.insert("path".into(), json!(p));
            }
        }
    }
    Value::Object(out)
}

fn proposed(raw: &str, current: Option<&str>, input: &Value) -> Option<String> {
    let base = current.unwrap_or_default().to_string();
    let replace = |text: String, e: &Value| -> String {
        let old = e["old_string"].as_str().unwrap_or_default();
        let new = e["new_string"].as_str().unwrap_or_default();
        if old.is_empty() {
            return format!("{text}{new}");
        }
        if e["replace_all"].as_bool().unwrap_or(false) {
            text.replace(old, new)
        } else {
            text.replacen(old, new, 1)
        }
    };
    match raw {
        "Write" => input["content"].as_str().map(str::to_owned),
        "Edit" => Some(replace(base, input)),
        "MultiEdit" => Some(
            input["edits"]
                .as_array()
                .into_iter()
                .flatten()
                .fold(base, replace),
        ),
        _ => None,
    }
}

fn diff_meta(path: &str, before: Option<&[u8]>, after: &[u8]) -> ToolMeta {
    let old = before.map(String::from_utf8_lossy).unwrap_or_default();
    let new = String::from_utf8_lossy(after);
    let d = tools::diff::diff(&old, &new);
    ToolMeta::Diff {
        path: path.to_string(),
        added: d.added,
        removed: d.removed,
        lines: d.lines,
        created: before.is_none().then_some(true),
        outside: None,
    }
}

fn exit_code(text: &str) -> Option<i32> {
    text.strip_prefix("Exit code ")?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

fn unwrap_shell(command: &str) -> String {
    for lead in ["-lc ", "-c "] {
        if let Some(at) = command.find(lead) {
            let rest = command[at + lead.len()..].trim();
            let inner = rest
                .strip_prefix('\'')
                .and_then(|r| r.strip_suffix('\''))
                .or_else(|| rest.strip_prefix('"').and_then(|r| r.strip_suffix('"')));
            if let Some(inner) = inner {
                return inner.replace("'\\''", "'");
            }
        }
    }
    command.to_string()
}

fn relative(cwd: &Path, path: &str) -> String {
    Path::new(path)
        .strip_prefix(cwd)
        .ok()
        .map(|r| r.to_string_lossy().into_owned())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| path.to_string())
}

fn private_dir() -> AppResult<(String, PathBuf)> {
    let token = format!("{}{}", crate::util::new_id(), crate::util::new_id()).replace('-', "");
    let dir = cc::workdir().join("sessions").join(&token[..24]);
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok((token, dir))
}

struct Proc {
    child: Child,
    stdin: Option<ChildStdin>,
    events: mpsc::UnboundedReceiver<Value>,
    stderr: Arc<Mutex<String>>,
    token: String,
    dir: PathBuf,
}

impl Drop for Proc {
    fn drop(&mut self) {
        cc::kill_tree(&self.child);
        if let Some(hub) = cc::HUB.get() {
            hub.bridges
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&self.token);
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Proc {
    fn spawn(
        mut cmd: tokio::process::Command,
        token: String,
        dir: PathBuf,
        tool: &str,
    ) -> AppResult<Self> {
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::provider(format!("Couldn't start {tool}: {e}")))?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::internal("no stdout"))?;
        let stderr = Arc::new(Mutex::new(String::new()));
        if let Some(err) = child.stderr.take() {
            let tail = stderr.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    log::debug!("native cli: {l}");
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
        let (tx, events) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Ok(v) = serde_json::from_str::<Value>(&line)
                    && tx.send(v).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            events,
            stderr,
            token,
            dir,
        })
    }

    async fn write(&mut self, text: &str, close: bool) -> AppResult<()> {
        if let Some(stdin) = self.stdin.as_mut() {
            let sent = async {
                stdin.write_all(text.as_bytes()).await?;
                stdin.write_all(b"\n").await?;
                stdin.flush().await
            };
            if sent.await.is_err() {
                return Err(self.exit_error("The tool"));
            }
        }
        if close {
            self.stdin = None;
        }
        Ok(())
    }

    fn tail(&self) -> String {
        self.stderr
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn exit_error(&self, tool: &str) -> AppError {
        let tail = self.tail();
        match tail.lines().rev().find(|l| !l.trim().is_empty()) {
            Some(d) => AppError::provider(format!("{tool} stopped unexpectedly: {}", d.trim())),
            None => AppError::provider(format!("{tool} stopped unexpectedly.")),
        }
    }
}

struct Native<'a> {
    state: &'a Arc<AppState>,
    app: &'a AppHandle,
    chat: &'a Chat,
    cfg: ProviderConfig,
    cancel: &'a CancellationToken,
    cwd: PathBuf,
    extra: Vec<PathBuf>,
    before: HashMap<String, (String, Option<Vec<u8>>)>,
    shots: HashMap<String, tokio::task::JoinHandle<Vec<Shot>>>,
    apart: HashMap<String, tokio::task::JoinHandle<tools::outside::Watched>>,
    trail: Vec<Shot>,
    started: HashMap<String, Instant>,
    always: HashSet<String>,
    record: Record,
    compared: (
        mpsc::UnboundedSender<Compared>,
        mpsc::UnboundedReceiver<Compared>,
    ),
    comparing: usize,
    lent: HashMap<String, String>,
    skill_tool: Option<String>,
    inside: Option<Arc<safebox::SafeBox>>,
}

struct Compared {
    message: String,
    call: String,
    count: usize,
    files: Vec<FileDiff>,
}

impl Native<'_> {
    fn offers(&mut self, gate: Option<&share::Gate>, taken: &[String]) -> Vec<Offer> {
        let servers = share::for_chat(self.state, self.chat);
        let offers = share::offers(self.state, &servers, gate, |n| taken.iter().any(|t| t == n));
        self.lent = offers
            .iter()
            .zip(&servers)
            .map(|(o, s)| (o.name.clone(), s.name.clone()))
            .collect();
        self.skill_tool = offers
            .iter()
            .find(|o| share::has_skills(&o.id))
            .map(|o| format!("mcp__{}__{}", o.name, share::SKILL_TOOL));
        offers
    }

    fn rule_of(&self, raw: &str) -> Option<String> {
        let (server, tool) = raw.strip_prefix("mcp__")?.split_once("__")?;
        Some(format!("{}/{tool}", self.lent.get(server)?))
    }

    fn always_allowed(&self, rule: &str) -> bool {
        self.state
            .db
            .approval_prefixes(&self.chat.project_ids, "mcp")
            .is_ok_and(|all| all.iter().any(|r| r == rule))
    }

    async fn allow_tool(&mut self, b: &mut MessageBuilder, ask: share::Ask) {
        let rule = format!("{}/{}", ask.server, ask.tool);
        if self.always_allowed(&rule) {
            let _ = ask.answer.send(Ok(()));
            return;
        }
        let known = b.msg.parts.iter().rev().find_map(|p| match p {
            crate::domain::Part::Tool { call }
                if call.status == ToolStatus::Running
                    && matches!(&call.meta, Some(ToolMeta::Mcp { tool, .. }) if *tool == ask.tool) =>
            {
                Some(call.id.clone())
            }
            _ => None,
        });
        let own = known.is_none();
        let id = known.unwrap_or_else(|| {
            let id = format!("ask_{}", crate::util::new_id().replace('-', ""));
            let name = format!("mcp__{}__{}", ask.server, ask.tool);
            self.open(b, &id, &name, ask.args.clone());
            id
        });
        let meta = ToolMeta::Mcp {
            server: ask.server.clone(),
            tool: ask.tool.clone(),
        };
        let said = match self.decide(b, &id, Some(meta)).await {
            None => Err("The user stopped the run.".to_string()),
            Some(Decision::Deny { note }) => {
                let text = denied(note);
                update_call(self.app, b, &id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some(text.clone());
                });
                Err(text)
            }
            Some(d) => {
                if matches!(d, Decision::AlwaysAllow) {
                    let _ = self.state.db.add_approval_rule(None, "mcp", &rule);
                }
                update_call(self.app, b, &id, |c| c.status = ToolStatus::Running);
                if own {
                    self.finish(b, &id, "", false, None);
                }
                Ok(())
            }
        };
        let _ = ask.answer.send(said);
        keep(self.state, b);
    }

    fn own_window(&self) -> Option<i64> {
        self.state
            .db
            .list_models()
            .ok()?
            .into_iter()
            .find(|m| {
                m.provider_id == self.chat.model.provider_id
                    && m.model_id == self.chat.model.model_id
            })
            .filter(ModelInfo::has_own_window)
            .map(|m| m.context_window)
    }

    fn ev(&self, b: &mut MessageBuilder, ev: StreamEvent) -> Option<StopReason> {
        on_event(
            self.state,
            self.app,
            &self.cfg.id,
            &self.chat.model.model_id,
            b,
            ev,
        )
    }

    fn remember(&mut self, session: &str, upto: &str) {
        if session.is_empty() {
            return;
        }
        self.record.session = session.to_string();
        self.record.upto = upto.to_string();
        let mut list = others(self.state, &self.chat.id, &self.record.provider);
        list.push(self.record.clone());
        let _ = self.state.db.set_setting(&key(&self.chat.id), &list);
    }

    fn keep_place(&mut self, b: &MessageBuilder) {
        if !b.msg.parts.is_empty() || self.record.session.is_empty() {
            return;
        }
        let last = self
            .state
            .db
            .list_messages(&self.chat.id)
            .ok()
            .and_then(|l| l.into_iter().rfind(|m| m.role == Role::Assistant));
        if let Some(m) = last {
            let session = self.record.session.clone();
            self.remember(&session, &m.id);
        }
    }

    fn run_status(&self, status: RunStatus) {
        self.state.runs.set_status(&self.chat.id, status);
        emit(
            self.app,
            AgentEvent::StatusChanged {
                chat_id: self.chat.id.clone(),
                status,
            },
        );
    }

    fn shown(&self, path: &str) -> String {
        relative(&self.cwd, path)
    }

    fn resolve(&self, path: &str) -> PathBuf {
        let p = Path::new(path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.cwd.join(p)
        }
    }

    fn snapshot(&mut self, id: &str, path: &str) {
        if self.before.contains_key(id) {
            return;
        }
        let full = self.resolve(path);
        let bytes = std::fs::read(&full).ok();
        self.before
            .insert(id.to_string(), (full.to_string_lossy().into_owned(), bytes));
    }

    fn open(&mut self, b: &mut MessageBuilder, id: &str, name: &str, mut input: Value) {
        if let Some(p) = input["path"].as_str().map(|p| self.shown(p)) {
            input["path"] = json!(p);
        }
        if b.tool_mut(id).is_none() {
            self.ev(
                b,
                StreamEvent::ToolStart {
                    id: id.to_string(),
                    name: name.to_string(),
                },
            );
        }
        if name == "run_command"
            && !self.apart.contains_key(id)
            && let Some(command) = input["command"].as_str().filter(|c| !c.is_empty())
        {
            self.watch_outside(id, command);
        }
        if name == "run_command"
            && self.trail.is_empty()
            && !self.shots.contains_key(id)
            && let Some(command) = input["command"].as_str().filter(|c| !c.is_empty())
        {
            self.watch_files(id, command);
        }
        self.ev(
            b,
            StreamEvent::ToolEnd {
                id: id.to_string(),
                input,
                opaque: None,
            },
        );
        self.started
            .entry(id.to_string())
            .or_insert_with(Instant::now);
    }

    fn roots(&self) -> Vec<PathBuf> {
        std::iter::once(&self.cwd)
            .chain(&self.extra)
            .cloned()
            .collect()
    }

    async fn follow(&mut self, message: &str, calls: &[(String, PathBuf)]) -> Vec<Change> {
        let ids = [self.chat.id.as_str(), message];
        undo::follow(self.state, self.app, ids, &mut self.trail, calls).await
    }

    fn watch_files(&mut self, id: &str, command: &str) {
        let roots = self.roots();
        let (state, command) = (self.state.clone(), command.to_string());
        let task = tokio::spawn(async move { undo::before(&state, &roots, &command).await });
        if let Some(old) = self.shots.insert(id.to_string(), task) {
            old.abort();
        }
    }

    fn watch_outside(&mut self, id: &str, command: &str) {
        let (command, cwd, roots) = (command.to_string(), self.cwd.clone(), self.roots());
        let task =
            tokio::spawn(async move { tools::outside::before(&command, &cwd, &roots).await });
        if let Some(old) = self.apart.insert(id.to_string(), task) {
            old.abort();
        }
    }

    async fn files_watched(&mut self, id: &str, command: &str) {
        self.watch_files(id, command);
        self.watch_outside(id, command);
        if let Some(task) = self.apart.remove(id) {
            let seen = task.await.unwrap_or_default();
            self.apart
                .insert(id.to_string(), tokio::spawn(async move { seen }));
        }
        if let Some(task) = self.shots.remove(id) {
            let shots = task.await.unwrap_or_default();
            self.shots
                .insert(id.to_string(), tokio::spawn(async move { shots }));
        }
    }

    fn save_changes(&mut self, message_id: &str, id: &str) {
        let (task, apart) = (self.shots.remove(id), self.apart.remove(id));
        if task.is_none() && apart.is_none() {
            return;
        }
        let (state, app) = (self.state.clone(), self.app.clone());
        let (chat, message, call) = (self.chat.id.clone(), message_id.to_string(), id.to_string());
        let (cwd, tell) = (self.cwd.clone(), self.compared.0.clone());
        self.comparing += 1;
        tokio::spawn(async move {
            let apart = match apart {
                Some(task) => tools::outside::after(task.await.unwrap_or_default()).await,
                None => Vec::new(),
            };
            let shots = match task {
                Some(task) => task.await.unwrap_or_default(),
                None => Vec::new(),
            };
            let changes = undo::after(&state, &app, [&chat, &message, &call], &shots).await;
            let mut files = undo::diffs(&changes, |p| relative(&cwd, &p.to_string_lossy()));
            files.extend(undo::outside_diffs(&apart));
            let _ = tell.send(Compared {
                message,
                call,
                count: changes.len() + apart.len(),
                files,
            });
        });
    }

    fn show_changes(&mut self, b: &mut MessageBuilder, c: Compared) {
        self.comparing = self.comparing.saturating_sub(1);
        if c.count == 0 {
            return;
        }
        if b.msg.id == c.message {
            update_call(self.app, b, &c.call, |call| {
                undo::put_in(&mut call.meta, c.count, c.files);
            });
            return;
        }
        let earlier = self
            .state
            .db
            .list_messages(&self.chat.id)
            .ok()
            .and_then(|l| l.into_iter().find(|m| m.id == c.message));
        let Some(message) = earlier else { return };
        let mut old = MessageBuilder::new(message);
        if old.tool_mut(&c.call).is_some() {
            update_call(self.app, &mut old, &c.call, |call| {
                undo::put_in(&mut call.meta, c.count, c.files);
            });
            keep(self.state, &mut old);
        }
    }

    fn show_ready_changes(&mut self, b: &mut MessageBuilder) {
        while let Ok(c) = self.compared.1.try_recv() {
            self.show_changes(b, c);
        }
    }

    async fn show_last_changes(&mut self, b: &mut MessageBuilder) {
        let end = tokio::time::Instant::now() + COMPARE_LIMIT;
        while self.comparing > 0 {
            match tokio::time::timeout_at(end, self.compared.1.recv()).await {
                Ok(Some(c)) => self.show_changes(b, c),
                _ => break,
            }
        }
    }

    fn command_meta(&self, command: &str) -> ToolMeta {
        let lead = format!("cd {} && ", self.cwd.to_string_lossy());
        let quoted = format!("cd \"{}\" && ", self.cwd.to_string_lossy());
        let command = command
            .strip_prefix(&lead)
            .or_else(|| command.strip_prefix(&quoted))
            .unwrap_or(command);
        ToolMeta::Command {
            command: crate::util::reveal(command).into_owned(),
            cwd: self.cwd.to_string_lossy().into_owned(),
            exit_code: None,
            changed: None,
            terminal: None,
            files: None,
        }
    }

    fn finish(
        &mut self,
        b: &mut MessageBuilder,
        id: &str,
        text: &str,
        failed: bool,
        code: Option<i32>,
    ) {
        let ms = self
            .started
            .remove(id)
            .map(|t| t.elapsed().as_millis() as u64);
        self.save_changes(&b.msg.id, id);
        let mut meta = None;
        if let Some((path, before)) = self.before.remove(id) {
            let now = std::fs::read(&path).ok();
            let changed = now != before;
            let after = now.unwrap_or_default();
            if changed {
                let _ = self.state.db.add_checkpoint(
                    &self.chat.id,
                    &b.msg.id,
                    id,
                    &path,
                    before.as_deref(),
                    &after,
                );
                emit(
                    self.app,
                    AgentEvent::FilesChanged {
                        chat_id: self.chat.id.clone(),
                    },
                );
                let mut diff = diff_meta(&self.shown(&path), before.as_deref(), &after);
                if let ToolMeta::Diff { outside, .. } = &mut diff
                    && !self.roots().iter().any(|r| Path::new(&path).starts_with(r))
                {
                    *outside = Some(true);
                }
                meta = Some(diff);
            }
        }
        update_call(self.app, b, id, |c| {
            if c.status == ToolStatus::Denied {
                return;
            }
            c.duration_ms = ms;
            if let Some(ToolMeta::Command { exit_code, .. }) = &mut c.meta {
                *exit_code = code.or(Some(if failed { 1 } else { 0 }));
            }
            let command = matches!(c.meta, Some(ToolMeta::Command { .. }));
            if failed && !command {
                c.status = ToolStatus::Error;
                c.error = Some(clip(text.trim()));
            } else {
                c.status = ToolStatus::Done;
                c.output = Some(clip(text));
            }
            if c.name == "read_file"
                && !failed
                && let Some(path) = c.input["path"].as_str()
            {
                c.meta = Some(ToolMeta::Read {
                    path: path.to_string(),
                    lines: text.lines().count() as u32,
                });
            }
            if let Some(m) = meta {
                c.meta = Some(m);
            }
        });
    }

    fn command_allowed(&self, command: &str) -> bool {
        let cmd = command.trim();
        if tools::dangerous(cmd) || tools::is_compound(cmd) {
            return false;
        }
        self.state
            .db
            .approval_prefixes(&self.chat.project_ids, "run_command")
            .unwrap_or_default()
            .iter()
            .any(|pre| !pre.is_empty() && (cmd == pre || cmd.starts_with(&format!("{pre} "))))
    }

    fn allow_command(&self, command: &str) {
        let prefix = tools::command_prefix(command);
        if !prefix.is_empty() {
            let project = self.chat.project_ids.first().map(String::as_str);
            let _ = self
                .state
                .db
                .add_approval_rule(project, "run_command", &prefix);
        }
    }

    async fn decide(
        &mut self,
        b: &mut MessageBuilder,
        id: &str,
        meta: Option<ToolMeta>,
    ) -> Option<Decision> {
        update_call(self.app, b, id, |c| {
            c.status = ToolStatus::PendingApproval;
            if meta.is_some() {
                c.meta = meta;
            }
        });
        keep(self.state, b);
        self.run_status(RunStatus::Waiting);
        let rx = self.state.approvals.wait(id);
        tokio::select! {
            d = rx => {
                self.run_status(RunStatus::Running);
                Some(d.unwrap_or(Decision::Deny { note: None }))
            }
            _ = self.cancel.cancelled() => {
                self.state.approvals.forget(id);
                update_call(self.app, b, id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some("The run was stopped before this was approved.".into());
                });
                None
            }
        }
    }

    async fn questions(
        &mut self,
        b: &mut MessageBuilder,
        id: &str,
        input: &Value,
    ) -> AppResult<Value> {
        let mut list = asked(input);
        if list.is_empty() {
            return Ok(json!({ "behavior": "allow", "updatedInput": input }));
        }
        let meta = ToolMeta::Questions { list: list.clone() };
        let given = match self.decide(b, id, Some(meta)).await.ok_or_else(stopped)? {
            Decision::Answers { list } => Ok(list),
            Decision::Answer { text } => Ok(vec![text]),
            Decision::Deny { note } => Err(note),
            Decision::Approve | Decision::AlwaysAllow => Err(None),
        };
        let given = given.and_then(|list| {
            let some = list.iter().any(|a| !a.trim().is_empty());
            if some { Ok(list) } else { Err(None) }
        });
        Ok(match given {
            Ok(answers) => {
                for (q, a) in list.iter_mut().zip(answers) {
                    q.answer = Some(a.trim().to_string()).filter(|a| !a.is_empty());
                }
                for q in &mut list {
                    q.answer.get_or_insert_with(|| NO_ANSWER.into());
                }
                let reply = with_answers(input, &list);
                update_call(self.app, b, id, |c| {
                    c.status = ToolStatus::Running;
                    c.meta = Some(ToolMeta::Questions { list });
                });
                json!({ "behavior": "allow", "updatedInput": reply })
            }
            Err(note) => {
                let note = note.filter(|n| !n.trim().is_empty());
                let message = match &note {
                    Some(n) => format!(
                        "The user didn't pick from the options, but answered in their own words: {n}"
                    ),
                    None => "The user skipped this. Go with the most sensible option, say in one line what you \
                             assumed, and continue."
                        .into(),
                };
                update_call(self.app, b, id, |c| {
                    c.status = ToolStatus::Denied;
                    c.output = note;
                });
                json!({ "behavior": "deny", "message": message })
            }
        })
    }

    async fn plan(&mut self, b: &mut MessageBuilder, id: &str, input: &Value) -> AppResult<Value> {
        let path = input["planFilePath"].as_str().unwrap_or_default();
        let text = match input["plan"].as_str().filter(|p| !p.trim().is_empty()) {
            Some(p) => p.to_string(),
            None => std::fs::read_to_string(path).unwrap_or_default(),
        };
        update_call(self.app, b, id, |c| {
            c.input = json!({ "plan": text, "file": path });
        });
        let proposed = ToolMeta::Plan {
            status: PlanStatus::Proposed,
        };
        let decision = self
            .decide(b, id, Some(proposed))
            .await
            .ok_or_else(stopped)?;
        let note = match decision {
            Decision::Deny { note } => note,
            Decision::Answer { text } => Some(text),
            _ => {
                update_call(self.app, b, id, |c| {
                    c.status = ToolStatus::Running;
                    c.meta = Some(ToolMeta::Plan {
                        status: PlanStatus::Approved,
                    });
                });
                return Ok(json!({ "behavior": "allow", "updatedInput": input }));
            }
        };
        let note = note.filter(|n| !n.trim().is_empty());
        let message = match &note {
            Some(n) => format!(
                "The user doesn't want to start with this plan yet. Stay in plan mode and change it. They said: {n}"
            ),
            None => "The user doesn't want to start with this plan yet. Stay in plan mode and ask what they'd like \
                     to change."
                .into(),
        };
        update_call(self.app, b, id, |c| {
            c.status = ToolStatus::Denied;
            c.error = note;
        });
        Ok(json!({ "behavior": "deny", "message": message }))
    }

    async fn permission(
        &mut self,
        b: &mut MessageBuilder,
        bridge: &cc::Bridge,
        rpc: Value,
        args: Value,
    ) -> AppResult<()> {
        let raw = args["tool_name"].as_str().unwrap_or_default().to_string();
        let input = args["input"].clone();
        let allow = json!({ "behavior": "allow", "updatedInput": input }).to_string();
        let command = input["command"].as_str().unwrap_or_default().to_string();
        let rule = self.rule_of(&raw);
        if self.always.contains(&raw)
            || self.skill_tool.as_ref() == Some(&raw)
            || (raw == "Bash" && self.command_allowed(&command))
            || rule.as_ref().is_some_and(|r| self.always_allowed(r))
        {
            if raw == "Bash"
                && let Some(id) = args["tool_use_id"].as_str()
            {
                self.files_watched(id, &command).await;
            }
            bridge.reply(&rpc, &allow);
            return Ok(());
        }
        let id = args["tool_use_id"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| format!("ask_{}", crate::util::new_id().replace('-', "")));
        if edits_file(&raw)
            && let Some(p) = file_of(&input)
        {
            self.snapshot(&id, &p);
        }
        if b.tool_mut(&id)
            .is_none_or(|c| c.status == ToolStatus::Streaming)
        {
            self.open(b, &id, claude_name(&raw), normalize(&raw, &input));
        }
        if raw == ASK || raw == PLAN {
            let reply = if raw == ASK {
                self.questions(b, &id, &input).await
            } else {
                self.plan(b, &id, &input).await
            };
            let said = reply.as_ref().map_or_else(
                |_| json!({ "behavior": "deny", "message": "The user stopped the run." }),
                Value::clone,
            );
            bridge.reply(&rpc, &said.to_string());
            keep(self.state, b);
            return reply.map(|_| ());
        }
        let preview = match raw.as_str() {
            "Bash" => Some(self.command_meta(&command)),
            "WebFetch" => input["url"].as_str().map(|u| ToolMeta::Fetch {
                url: u.to_string(),
                title: None,
                status: None,
            }),
            r if edits_file(r) => file_of(&input).and_then(|p| {
                let full = self.resolve(&p);
                let current = std::fs::read(&full).ok();
                let text = current.as_deref().map(String::from_utf8_lossy);
                proposed(r, text.as_deref(), &input).map(|new| {
                    diff_meta(
                        &self.shown(&full.to_string_lossy()),
                        current.as_deref(),
                        new.as_bytes(),
                    )
                })
            }),
            r => r.strip_prefix("mcp__").and_then(|rest| {
                rest.split_once("__").map(|(server, tool)| ToolMeta::Mcp {
                    server: self
                        .lent
                        .get(server)
                        .cloned()
                        .unwrap_or_else(|| server.to_string()),
                    tool: tool.to_string(),
                })
            }),
        };
        let Some(decision) = self.decide(b, &id, preview).await else {
            bridge.reply(
                &rpc,
                &json!({ "behavior": "deny", "message": "The user stopped the run." }).to_string(),
            );
            return Err(stopped());
        };
        match decision {
            Decision::Deny { note } => {
                let msg = denied(note);
                update_call(self.app, b, &id, |c| {
                    c.status = ToolStatus::Denied;
                    c.error = Some(msg.clone());
                });
                self.before.remove(&id);
                bridge.reply(
                    &rpc,
                    &json!({ "behavior": "deny", "message": msg }).to_string(),
                );
            }
            d => {
                if matches!(d, Decision::AlwaysAllow) {
                    if raw == "Bash" {
                        self.allow_command(&command);
                    } else if let Some(rule) = &rule {
                        let _ = self.state.db.add_approval_rule(None, "mcp", rule);
                    } else {
                        self.always.insert(raw.clone());
                    }
                }
                update_call(self.app, b, &id, |c| c.status = ToolStatus::Running);
                if raw == "Bash" {
                    self.files_watched(&id, &command).await;
                }
                bridge.reply(&rpc, &allow);
            }
        }
        keep(self.state, b);
        Ok(())
    }
}

fn denied(note: Option<String>) -> String {
    match note.filter(|n| !n.trim().is_empty()) {
        Some(n) => format!("The user denied this action and said: {n}"),
        None => {
            "The user denied this action. Ask what they'd like instead, or try another approach."
                .into()
        }
    }
}

enum Blk {
    Thinking,
    Tool {
        id: String,
        raw: String,
        json: String,
    },
}

fn find_path(json: &str) -> Option<String> {
    for k in ["\"file_path\"", "\"notebook_path\""] {
        let at = json.find(k)? + k.len();
        let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
        let rest = rest.strip_prefix('"')?;
        let mut end = None;
        let mut esc = false;
        for (i, ch) in rest.char_indices() {
            match ch {
                '\\' if !esc => esc = true,
                '"' if !esc => {
                    end = Some(i);
                    break;
                }
                _ => esc = false,
            }
        }
        if let Some(end) = end {
            return serde_json::from_str::<String>(&format!("\"{}\"", &rest[..end])).ok();
        }
    }
    None
}

fn approval_mode(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Ask => "default",
        ApprovalMode::AutoEdit => "acceptEdits",
        ApprovalMode::FullAuto => "bypassPermissions",
    }
}

fn inside_for(
    state: &AppState,
    chat: &Chat,
    cfg: &ProviderConfig,
) -> Option<Arc<safebox::SafeBox>> {
    let b = safebox::for_chat(state, chat)?;
    let home = cc::home().unwrap_or_default();
    let own = match cfg.kind {
        ProviderKind::ClaudeCode => vec![
            home.join(".claude"),
            home.join(".claude.json"),
            home.join(".local/share/claude"),
        ],
        ProviderKind::Codex => vec![home.join(".codex")],
        _ => Vec::new(),
    };
    let more = own
        .into_iter()
        .chain(Account::of(cfg).profile)
        .chain([cc::workdir()]);
    Some(Arc::new(b.as_ref().clone().also(more)))
}

fn claude_key(n: &Native<'_>) -> String {
    json!([
        n.cfg.id,
        n.cfg.base_url,
        n.cfg.headers,
        n.cwd,
        n.extra,
        n.chat.model.model_id,
        cc::effort_arg(n.chat.effort),
        n.own_window(),
        n.inside.as_ref().map(|b| format!("{b:?}")),
    ])
    .to_string()
}

async fn start_claude(n: &Native<'_>, resume: Option<&str>) -> AppResult<Live> {
    let account = Account::of(&n.cfg);
    let bin = cc::locate(&account.command).ok_or_else(|| {
        AppError::provider(
            "Claude Code isn't installed on this computer. Install it, sign in with your Claude plan, then try again.",
        )
    })?;
    let (token, dir) = private_dir()?;
    let (asks_tx, asks) = mpsc::unbounded_channel();
    let hub = cc::hub().await?;
    let bridge = Arc::new(cc::Bridge::approvals(asks_tx));
    hub.bridges
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(token.clone(), bridge.clone());
    let mcp_path = dir.join("mcp.json");
    cc::write_private(&mcp_path, &cc::bridge_config(&hub, &token)?.to_string())?;
    let settings_path = dir.join("settings.json");
    let skills = dunce::simplified(&n.state.data_dir.join("skills"))
        .to_string_lossy()
        .replace('\\', "/")
        .replace(':', "");
    let settings = json!({
        "showThinkingSummaries": true,
        "permissions": { "allow": [format!("Read(//{}/**)", skills.trim_start_matches('/'))] },
    });
    cc::write_private(&settings_path, &settings.to_string())?;

    let forks = resume.filter(|id| {
        records(n.state, &n.chat.id)
            .iter()
            .any(|r| r.fork && r.session == *id)
    });
    let session = match resume {
        Some(id) if forks.is_none() => id.to_string(),
        _ => uuid::Uuid::now_v7().to_string(),
    };
    let mut cmd = cc::claude(&bin, &account);
    cmd.args([
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--replay-user-messages",
        "--permission-mode",
        approval_mode(n.chat.approval_mode),
        "--permission-prompt-tool",
        &format!("mcp__{}__{}", cc::SERVER, cc::APPROVE_TOOL),
        "--effort",
        cc::effort_arg(n.chat.effort),
    ]);
    cmd.arg("--mcp-config").arg(&mcp_path);
    cmd.arg("--settings").arg(&settings_path);
    if n.chat.model.model_id != "default" {
        cmd.args(["--model", &n.chat.model.model_id]);
    }
    if let Some(window) = n.own_window() {
        cc::set_window(&mut cmd, window);
    }
    match resume {
        Some(id) if forks.is_some() => {
            cmd.args(["--resume", id, "--fork-session", "--session-id", &session])
        }
        Some(id) => cmd.args(["--resume", id]),
        None => cmd.args(["--session-id", &session]),
    };
    for d in &n.extra {
        cmd.arg("--add-dir").arg(d);
    }
    if n.inside.is_some() {
        cmd.args(["--append-system-prompt", safebox::SafeBox::note()]);
    }
    cmd.current_dir(&n.cwd)
        .env("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "0")
        .env("CLAUDE_CODE_MCP_AUTO_BACKGROUND_MS", "0")
        .env("MCP_TOOL_TIMEOUT", "86400000");
    if let Some(b) = &n.inside {
        cmd = b.around(cmd)?;
    }
    Ok(Live {
        p: Proc::spawn(cmd, token, dir, "Claude Code")?,
        asks,
        bridge,
        session,
        key: claude_key(n),
        approval: n.chat.approval_mode,
        chat: n.chat.clone(),
        tasks: Vec::new(),
        timers: 0,
        alarm: false,
        acks: false,
        stirred: false,
        early: Default::default(),
        unread: Vec::new(),
        own: None,
        withdrawn: HashMap::new(),
        shared: Vec::new(),
    })
}

async fn claude(
    n: &mut Native<'_>,
    b: &mut MessageBuilder,
    blocks: Option<Vec<Value>>,
    resume: Option<&str>,
) -> AppResult<()> {
    let mut l = match (live::take(&n.chat.id).await, &blocks) {
        (Some(l), None) => l,
        (None, None) => return Ok(()),
        (Some(l), Some(_)) if l.key == claude_key(n) && resume == Some(l.session.as_str()) => l,
        (other, Some(_)) => {
            if let Some(other) = other {
                live::end(other).await;
            }
            start_claude(n, resume).await?
        }
    };
    if l.approval != n.chat.approval_mode {
        let mode = approval_mode(n.chat.approval_mode);
        l.control(json!({ "subtype": "set_permission_mode", "mode": mode }))
            .await?;
        l.approval = n.chat.approval_mode;
    }
    l.chat = n.chat.clone();
    let offers = n.offers(None, &[]);
    l.lend(offers, blocks.is_some()).await?;
    let result = converse(n, b, &mut l, blocks).await;
    n.show_last_changes(b).await;
    match &result {
        Ok(()) if l.waits() || l.stirred => live::park(n.state, n.app, l),
        Ok(()) => {
            l.p.write("", true).await.ok();
        }
        Err(e) if e.kind == ErrorKind::Cancelled && l.waits() && l.hold_still().await => {
            live::park(n.state, n.app, l);
        }
        Err(_) => live::end(l).await,
    }
    result
}

#[derive(Default)]
struct Turn {
    open: HashMap<u64, Blk>,
    usage: Usage,
    stop: Option<StopReason>,
    produced: bool,
    synthetic: Option<String>,
    cut: bool,
}

async fn converse(
    n: &mut Native<'_>,
    b: &mut MessageBuilder,
    l: &mut Live,
    blocks: Option<Vec<Value>>,
) -> AppResult<()> {
    let session = l.session.clone();
    l.stirred = false;
    match blocks {
        Some(blocks) => {
            let id = crate::util::new_id();
            l.p.write(&cc::user_line_as(&id, blocks), false).await?;
            l.own = Some(id);
        }
        None => l.alarm = false,
    }
    n.remember(&session, &b.msg.id);

    let mut heard = n.state.inbox.listen();
    let mut news = crate::mcp::changes();
    let mut limits: Option<PlanUsage> = None;
    let mut unread_until: Option<tokio::time::Instant> = None;
    let Turn {
        mut open,
        mut usage,
        mut stop,
        mut produced,
        mut synthetic,
        mut cut,
    } = Turn::default();
    loop {
        let until = unread_until.unwrap_or_else(tokio::time::Instant::now);
        let next = l.early.pop_front();
        let v = tokio::select! {
            biased;
            _ = n.cancel.cancelled() => return Err(stopped()),
            ask = l.asks.recv() => {
                if let Some((rpc, args)) = ask {
                    if let Some(v) = next {
                        l.early.push_front(v);
                    }
                    let bridge = l.bridge.clone();
                    n.permission(b, &bridge, rpc, args).await?;
                }
                continue;
            }
            v = std::future::ready(next.clone().unwrap_or_default()), if next.is_some() => v,
            Ok(()) = heard.changed() => {
                let chat = n.chat.id.clone();
                for id in n.state.inbox.called_back(&chat) {
                    l.withdraw(&id).await?;
                }
                for w in n.state.inbox.take(&chat) {
                    l.hand(w, &n.cfg.id).await?;
                }
                continue;
            }
            Ok(id) = news.recv() => {
                if id == crate::mcp::ALL {
                    let offers = n.offers(None, &[]);
                    l.lend(offers, false).await?;
                }
                continue;
            }
            Some(c) = n.compared.1.recv() => {
                n.show_changes(b, c);
                continue;
            }
            _ = tokio::time::sleep_until(until), if unread_until.is_some() => {
                return Err(AppError::provider(
                    "Claude Code took the message but never answered it. Send it again.",
                ));
            }
            ev = l.p.events.recv() => match ev {
                Some(v) => v,
                None => {
                    let tail = l.p.tail();
                    if tail.contains(MISSING_SESSION) {
                        return Err(AppError::provider(MISSING_SESSION));
                    }
                    return Err(l.p.exit_error("Claude Code"));
                }
            },
        };
        if live::opens_turn(&v) {
            unread_until = None;
        }
        l.learn(&v);
        let read = match v["type"].as_str().unwrap_or_default() {
            "command_lifecycle" => {
                l.acks = true;
                v["command_uuid"]
                    .as_str()
                    .filter(|_| v["state"] == "started")
            }
            "user" if v["isReplay"] == true => v["uuid"].as_str(),
            "control_response" => {
                l.answered(&v);
                continue;
            }
            _ => None,
        };
        if let Some(id) = read
            && let Some(w) = l.read(id)
        {
            super::step_in(n.state, n.app, b, vec![w]);
            n.remember(&session, &b.msg.id);
        }
        if !v["parent_tool_use_id"].is_null() || v["isReplay"] == true {
            continue;
        }
        match v["type"].as_str().unwrap_or_default() {
            "stream_event" => {
                let e = &v["event"];
                match e["type"].as_str().unwrap_or_default() {
                    "message_start" => {
                        cut = false;
                        let u = &e["message"]["usage"];
                        usage = Usage {
                            input_tokens: u["input_tokens"].as_u64().unwrap_or(0),
                            cache_read_tokens: u["cache_read_input_tokens"].as_u64().unwrap_or(0),
                            cache_write_tokens: u["cache_creation_input_tokens"]
                                .as_u64()
                                .unwrap_or(0),
                            output_tokens: 0,
                            context_tokens: None,
                            logged: Some(true),
                        };
                    }
                    "content_block_start" => {
                        let idx = e["index"].as_u64().unwrap_or(0);
                        let cb = &e["content_block"];
                        match cb["type"].as_str().unwrap_or_default() {
                            "thinking" | "redacted_thinking" => {
                                open.insert(idx, Blk::Thinking);
                                n.ev(b, StreamEvent::Thinking(String::new()));
                            }
                            "tool_use" | "server_tool_use" => {
                                let id = cb["id"].as_str().unwrap_or_default().to_string();
                                let raw = cb["name"].as_str().unwrap_or_default().to_string();
                                n.ev(
                                    b,
                                    StreamEvent::ToolStart {
                                        id: id.clone(),
                                        name: claude_name(&raw).to_string(),
                                    },
                                );
                                open.insert(
                                    idx,
                                    Blk::Tool {
                                        id,
                                        raw,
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
                        match d["type"].as_str().unwrap_or_default() {
                            "text_delta" => {
                                let t = d["text"].as_str().unwrap_or_default();
                                if !t.is_empty() {
                                    produced = true;
                                    n.ev(b, StreamEvent::Text(t.into()));
                                }
                            }
                            "thinking_delta" => {
                                let t = d["thinking"].as_str().unwrap_or_default();
                                if !t.is_empty() {
                                    n.ev(b, StreamEvent::Thinking(t.into()));
                                }
                            }
                            "input_json_delta" => {
                                let part = d["partial_json"].as_str().unwrap_or_default();
                                let mut snap = None;
                                if let Some(Blk::Tool { id, raw, json }) = open.get_mut(&idx) {
                                    json.push_str(part);
                                    if edits_file(raw) && !n.before.contains_key(id.as_str()) {
                                        snap = find_path(json).map(|p| (id.clone(), p));
                                    }
                                    let id = id.clone();
                                    n.ev(
                                        b,
                                        StreamEvent::ToolDelta {
                                            id,
                                            json: part.into(),
                                        },
                                    );
                                }
                                if let Some((id, path)) = snap {
                                    n.snapshot(&id, &path);
                                }
                            }
                            _ => {}
                        }
                    }
                    "content_block_stop" => {
                        let idx = e["index"].as_u64().unwrap_or(0);
                        match open.remove(&idx) {
                            Some(Blk::Thinking) => {
                                n.ev(b, StreamEvent::ThinkingEnd { opaque: None });
                            }
                            Some(Blk::Tool { id, raw, json }) => {
                                produced = true;
                                let input = crate::providers::parse_tool_json(&json);
                                l.used_tool(&raw, &input);
                                if edits_file(&raw)
                                    && let Some(path) = file_of(&input)
                                {
                                    n.snapshot(&id, &path);
                                }
                                n.open(b, &id, claude_name(&raw), normalize(&raw, &input));
                                if raw == "Bash" {
                                    let meta = n.command_meta(
                                        input["command"].as_str().unwrap_or_default(),
                                    );
                                    update_call(n.app, b, &id, |c| c.meta = Some(meta));
                                }
                            }
                            None => {}
                        }
                    }
                    "message_delta" => {
                        if let Some(out) = e["usage"]["output_tokens"].as_u64() {
                            usage.output_tokens = out;
                        }
                        if let Some(reason) = e["delta"]["stop_reason"].as_str() {
                            stop = Some(match reason {
                                "max_tokens" => StopReason::MaxTokens,
                                "refusal" => StopReason::Refusal(
                                    e["delta"]["stop_details"]["explanation"]
                                        .as_str()
                                        .map(str::to_owned),
                                ),
                                "tool_use" => StopReason::ToolUse,
                                _ => StopReason::EndTurn,
                            });
                            n.ev(b, StreamEvent::Usage(usage.clone()));
                        }
                    }
                    _ => {}
                }
            }
            "user" => {
                let extra = &v["tool_use_result"];
                for item in v["message"]["content"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|i| i["type"] == "tool_result")
                {
                    let id = item["tool_use_id"].as_str().unwrap_or_default().to_string();
                    let mut text = match &item["content"] {
                        Value::String(t) => t.clone(),
                        Value::Array(a) => a
                            .iter()
                            .filter_map(|c| c["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                    let failed = item["is_error"].as_bool().unwrap_or(false);
                    let mut code = None;
                    if extra["stdout"].is_string() {
                        let out = extra["stdout"].as_str().unwrap_or_default();
                        let err = extra["stderr"].as_str().unwrap_or_default();
                        text = match (out.is_empty(), err.is_empty()) {
                            (_, true) => out.to_string(),
                            (true, false) => err.to_string(),
                            _ => format!("{out}\n{err}"),
                        };
                    } else if failed {
                        code = exit_code(&text);
                    }
                    n.finish(b, &id, &text, failed, code);
                }
                keep(n.state, b);
            }
            "assistant" => {
                if let Some((text, failed)) = cc::synthetic(&v) {
                    synthetic = Some(text);
                    cut = failed;
                }
            }
            "system" => {
                if v["subtype"] == "init" {
                    if let Some(id) = v["session_id"].as_str() {
                        let upto = b.msg.id.clone();
                        n.remember(id, &upto);
                    }
                    if let Some(model) = v["model"].as_str().filter(|m| m.starts_with("claude-")) {
                        n.ev(b, StreamEvent::Model(model.to_string()));
                    }
                }
            }
            "rate_limit_event" => {
                let l = cc::plan_usage(&v["rate_limit_info"]);
                n.ev(b, StreamEvent::Limits(l.clone()));
                limits = Some(l);
            }
            "result" => {
                let failed = v["is_error"].as_bool().unwrap_or(false);
                if failed || cut || (synthetic.is_some() && !produced) {
                    let text = v["result"]
                        .as_str()
                        .filter(|t| !t.trim().is_empty() && !cut)
                        .map(str::to_owned)
                        .or(synthetic)
                        .or_else(|| {
                            v["errors"]
                                .as_array()
                                .and_then(|a| a.first())
                                .and_then(|e| e.as_str())
                                .map(str::to_owned)
                        })
                        .unwrap_or_else(|| "The request failed.".into());
                    if text.contains(MISSING_SESSION) {
                        return Err(AppError::provider(MISSING_SESSION));
                    }
                    return Err(cc::failed(&text, limits.as_ref()));
                }
                match stop {
                    Some(StopReason::Refusal(d)) => b.push_error(match d {
                        Some(d) => format!("The model declined this request: {d}"),
                        None => "The model declined this request.".into(),
                    }),
                    Some(StopReason::MaxTokens) => b.push_error(
                        "The reply hit the model's output limit and was cut off.".into(),
                    ),
                    _ => {}
                }
                if l.acks && (l.own.is_some() || !l.unread.is_empty()) {
                    unread_until = Some(tokio::time::Instant::now() + UNREAD_LIMIT);
                    Turn {
                        open,
                        usage,
                        stop,
                        produced,
                        synthetic,
                        cut,
                    } = Turn::default();
                    continue;
                }
                return Ok(());
            }
            _ => {}
        }
    }
}

fn codex_sandbox(mode: ApprovalMode) -> &'static str {
    match mode {
        ApprovalMode::Ask => "read-only",
        ApprovalMode::AutoEdit => "workspace-write",
        ApprovalMode::FullAuto => "danger-full-access",
    }
}

async fn codex(
    n: &mut Native<'_>,
    b: &mut MessageBuilder,
    text: String,
    images: Vec<(String, String)>,
    resume: Option<&str>,
) -> AppResult<Vec<Waiting>> {
    let account = Account::of(&n.cfg);
    let bin = cx::locate(&account.command).ok_or_else(|| {
        AppError::provider(
            "Codex isn't installed on this computer. Install it, sign in with ChatGPT, then try again.",
        )
    })?;
    let (token, dir) = private_dir()?;
    let mut cmd = cx::codex(&bin, &account);
    cmd.args([
        "exec",
        "--json",
        "--skip-git-repo-check",
        "--color",
        "never",
    ]);
    cmd.args(["--sandbox", codex_sandbox(n.chat.approval_mode)]);
    cmd.arg("-C").arg(&n.cwd);
    for d in &n.extra {
        cmd.arg("--add-dir").arg(d);
    }
    if n.chat.model.model_id != "default" {
        cmd.args(["-m", &n.chat.model.model_id]);
    }
    if let Some(window) = n.own_window() {
        cx::set_window(&mut cmd, window);
    }
    cmd.arg("-c").arg(format!(
        "model_reasoning_effort={}",
        cx::toml_str(cx::effort_arg(n.chat.effort))
    ));
    cmd.arg("-c")
        .arg(format!("model_reasoning_summary={}", cx::toml_str("auto")));
    let (gate, mut asks) = mpsc::unbounded_channel();
    let gated = n.chat.approval_mode != ApprovalMode::FullAuto;
    let offers = n.offers(gated.then_some(&gate), &cx::own_servers(&account));
    let _lent = gated.then(|| share::Lent::new(&offers));
    drop(gate);
    if !offers.is_empty() {
        let hub = cc::hub().await?;
        for o in &offers {
            for (key, value) in cx::server_settings(&o.name, &hub, &o.token)? {
                cmd.arg("-c").arg(format!("{key}={value}"));
            }
        }
    }
    use base64::Engine;
    for (i, (media, data)) in images.iter().enumerate() {
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) else {
            continue;
        };
        let path = dir.join(format!("image-{i}.{}", cx::image_ext(media)));
        std::fs::write(&path, bytes)?;
        cmd.arg("-i").arg(&path);
    }
    if let Some(id) = resume {
        cmd.args(["resume", id]);
    }
    cmd.arg("-");
    cmd.current_dir(&n.cwd);
    if n.chat.approval_mode != ApprovalMode::Ask {
        n.trail = n.state.snapshots.take_all(&n.roots()).await;
    }
    let counted = resume.and_then(|id| cx::tally(&account, id));
    let mut thread = resume.map(str::to_owned);
    if let Some(b) = &n.inside {
        cmd = b.around(cmd)?;
    }
    let mut p = Proc::spawn(cmd, token, dir, "Codex")?;
    p.write(&text, true).await?;

    let mut spoke = false;
    let mut last_error: Option<String> = None;
    let mut busy: HashSet<String> = HashSet::new();
    let mut heard = n.state.inbox.listen();
    let mut free = false;
    loop {
        if free && busy.is_empty() && thread.is_some() && n.state.inbox.waits(&n.chat.id) {
            wind_down(&mut p).await;
            n.show_last_changes(b).await;
            return Ok(n.state.inbox.take(&n.chat.id));
        }
        let v = tokio::select! {
            biased;
            _ = n.cancel.cancelled() => return Err(stopped()),
            Ok(()) = heard.changed() => continue,
            Some(c) = n.compared.1.recv() => {
                n.show_changes(b, c);
                continue;
            }
            ev = p.events.recv() => match ev {
                Some(v) => v,
                None => {
                    if let Some(e) = last_error.take() {
                        return Err(cx::failed(&e));
                    }
                    let tail = p.tail();
                    if resume.is_some() && (tail.contains("No session") || tail.contains("not found")) {
                        return Err(AppError::provider(MISSING_SESSION));
                    }
                    return Err(p.exit_error("Codex"));
                }
            },
            Some(ask) = asks.recv() => {
                n.allow_tool(b, ask).await;
                continue;
            }
        };
        let item = &v["item"];
        let key = item["id"].as_str().unwrap_or_default().to_string();
        let acts = matches!(
            item["type"].as_str(),
            Some("command_execution" | "file_change" | "mcp_tool_call" | "web_search")
        );
        match v["type"].as_str() {
            Some("item.started") if acts => {
                busy.insert(key.clone());
                free = false;
            }
            Some("item.completed") => {
                busy.remove(&key);
                free = acts;
            }
            _ => {}
        }
        match (
            v["type"].as_str().unwrap_or_default(),
            item["type"].as_str().unwrap_or_default(),
        ) {
            ("thread.started", _) => {
                if let Some(id) = v["thread_id"].as_str() {
                    let upto = b.msg.id.clone();
                    n.remember(id, &upto);
                    thread = Some(id.to_string());
                }
            }
            ("item.completed", "agent_message") => {
                let t = item["text"].as_str().unwrap_or_default();
                if !t.is_empty() {
                    let lead = if spoke { "\n\n" } else { "" };
                    n.ev(b, StreamEvent::Text(format!("{lead}{t}")));
                    spoke = true;
                }
            }
            ("item.completed", "reasoning") => {
                let t = item["text"].as_str().unwrap_or_default().trim();
                if !t.is_empty() {
                    n.ev(b, StreamEvent::Thinking(t.to_string()));
                    n.ev(b, StreamEvent::ThinkingEnd { opaque: None });
                }
            }
            ("item.started", "command_execution") => {
                spoke = false;
                let command = unwrap_shell(item["command"].as_str().unwrap_or_default());
                n.open(b, &key, "run_command", json!({ "command": command }));
                let meta = n.command_meta(&command);
                update_call(n.app, b, &key, |c| c.meta = Some(meta));
            }
            ("item.completed", "command_execution") => {
                if b.tool_mut(&key).is_none() {
                    let command = unwrap_shell(item["command"].as_str().unwrap_or_default());
                    n.open(b, &key, "run_command", json!({ "command": command }));
                    let meta = n.command_meta(&command);
                    update_call(n.app, b, &key, |c| c.meta = Some(meta));
                }
                let code = item["exit_code"].as_i64().map(|c| c as i32);
                let out = item["aggregated_output"].as_str().unwrap_or_default();
                let mut changes = Vec::new();
                if !only_looks(item["command"].as_str().unwrap_or_default()) {
                    let message = b.msg.id.clone();
                    changes = n.follow(&message, &[(key.clone(), PathBuf::new())]).await;
                }
                let failed = item["status"] != "completed" || code.is_some_and(|c| c != 0);
                n.finish(b, &key, out, failed, code);
                if !changes.is_empty() {
                    let files = undo::diffs(&changes, |p| n.shown(&p.to_string_lossy()));
                    update_call(n.app, b, &key, |c| {
                        undo::put_in(&mut c.meta, changes.len(), files);
                    });
                }
            }
            ("item.started", "file_change") | ("item.completed", "file_change") => {
                let done = v["type"] == "item.completed";
                let mut changed = Vec::new();
                if done {
                    let calls: Vec<(String, PathBuf)> = item["changes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .enumerate()
                        .map(|(i, ch)| {
                            let path = n.resolve(ch["path"].as_str().unwrap_or_default());
                            (format!("{key}:{i}"), path)
                        })
                        .collect();
                    let message = b.msg.id.clone();
                    changed = n.follow(&message, &calls).await;
                }
                for (i, ch) in item["changes"].as_array().into_iter().flatten().enumerate() {
                    let id = format!("{key}:{i}");
                    let path = ch["path"].as_str().unwrap_or_default().to_string();
                    if b.tool_mut(&id).is_none() {
                        n.snapshot(&id, &path);
                        let name = if ch["kind"] == "add" {
                            "write_file"
                        } else {
                            "edit_file"
                        };
                        n.open(b, &id, name, json!({ "path": path, "kind": ch["kind"] }));
                    }
                    if done {
                        let failed = item["status"] != "completed";
                        let full = n.resolve(&path);
                        let own = changed.iter().find(|c| c.path == full);
                        if own.is_some() {
                            n.before.remove(&id);
                        }
                        n.finish(b, &id, "", failed, None);
                        if let Some(c) = own {
                            let after = c.after.as_deref().unwrap_or_default();
                            let meta = diff_meta(&n.shown(&path), c.before.as_deref(), after);
                            update_call(n.app, b, &id, |call| call.meta = Some(meta));
                        }
                    }
                }
                spoke = false;
            }
            ("item.started", "mcp_tool_call") | ("item.completed", "mcp_tool_call") => {
                if b.tool_mut(&key).is_none() {
                    let name = format!(
                        "mcp__{}__{}",
                        item["server"].as_str().unwrap_or_default(),
                        item["tool"].as_str().unwrap_or_default()
                    );
                    let input = match &item["arguments"] {
                        Value::Null => json!({}),
                        a => a.clone(),
                    };
                    n.open(b, &key, &name, input);
                    let server = item["server"].as_str().unwrap_or_default();
                    let meta = ToolMeta::Mcp {
                        server: n
                            .lent
                            .get(server)
                            .map_or(server, String::as_str)
                            .to_string(),
                        tool: item["tool"].as_str().unwrap_or_default().to_string(),
                    };
                    update_call(n.app, b, &key, |c| c.meta = Some(meta));
                }
                if v["type"] == "item.completed" {
                    let err = item["error"]["message"].as_str();
                    let out = item["result"]["content"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|c| c["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    n.finish(b, &key, err.unwrap_or(&out), err.is_some(), None);
                }
                spoke = false;
            }
            ("item.started", "web_search") | ("item.completed", "web_search") => {
                if b.tool_mut(&key).is_none() {
                    n.open(b, &key, "web_search", json!({ "query": item["query"] }));
                }
                if v["type"] == "item.completed" {
                    n.finish(b, &key, "", false, None);
                }
                spoke = false;
            }
            (_, "todo_list") => {
                let todos: Vec<Value> = item["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|t| {
                        json!({
                            "text": t["text"].as_str().unwrap_or_default(),
                            "status": if t["completed"].as_bool().unwrap_or(false) { "done" } else { "pending" },
                        })
                    })
                    .collect();
                n.open(b, &key, "todo_write", json!({ "todos": todos }));
                n.finish(b, &key, "", false, None);
            }
            ("item.completed", "error") => {
                last_error = item["message"].as_str().map(str::to_owned);
            }
            ("error", _) => {
                last_error = v["message"].as_str().map(str::to_owned);
            }
            ("turn.failed", _) => {
                let message = v["error"]["message"]
                    .as_str()
                    .map(str::to_owned)
                    .or(last_error)
                    .unwrap_or_else(|| "The request failed.".into());
                return Err(cx::failed(&message));
            }
            ("turn.completed", _) => {
                let total = cx::usage_of(&v["usage"]);
                let now = match &thread {
                    Some(id) => cx::tally_at(&account, id, &total).await,
                    None => None,
                };
                let before = counted.map(|t| t.total).unwrap_or_default();
                let used = Usage {
                    input_tokens: total.input_tokens.saturating_sub(before.input_tokens),
                    output_tokens: total.output_tokens.saturating_sub(before.output_tokens),
                    cache_read_tokens: total
                        .cache_read_tokens
                        .saturating_sub(before.cache_read_tokens),
                    cache_write_tokens: 0,
                    context_tokens: now.map(|t| t.context),
                    logged: Some(true),
                };
                n.ev(b, StreamEvent::Usage(used));
                n.show_last_changes(b).await;
                return Ok(Vec::new());
            }
            _ => {}
        }
    }
}

async fn wind_down(p: &mut Proc) {
    #[cfg(unix)]
    if let Some(pid) = p.child.id() {
        unsafe {
            libc::kill(pid as i32, libc::SIGINT);
        }
    }
    let _ = tokio::time::timeout(WIND_DOWN, p.child.wait()).await;
}

fn last_step(b: &MessageBuilder) -> Option<String> {
    let call = b.msg.parts.iter().rev().find_map(|p| match p {
        crate::domain::Part::Tool { call } => Some(call),
        _ => None,
    })?;
    let on = ["command", "path", "query"]
        .iter()
        .find_map(|k| call.input[*k].as_str())
        .unwrap_or(&call.name);
    Some(clip(on.lines().next().unwrap_or_default()))
}

fn between_steps(done: Option<String>, text: &str) -> String {
    let done = done
        .filter(|d| !d.is_empty())
        .map(|d| format!(" The last step you finished: {d}"))
        .unwrap_or_default();
    format!(
        "{text}\n\n(I wrote this while you were working, so you were paused between two steps.{done} Take the message \
         above into account and carry on with what you were doing, unless it says otherwise.)"
    )
}

fn earlier_note(prior: &[WireMessage]) -> Option<String> {
    if prior.is_empty() {
        return None;
    }
    Some(format!(
        "<earlier_conversation>\n{}\n</earlier_conversation>\n\nThat is the conversation so far in this chat, from before this session. Carry on from it; the request follows.\n\n",
        cc::render_history(prior).trim()
    ))
}

fn missed_note(missed: &[WireMessage]) -> Option<String> {
    if missed.is_empty() {
        return None;
    }
    Some(format!(
        "<meanwhile>\n{}\n</meanwhile>\n\nThat happened in this chat since your last reply, done by another model. The request follows.\n\n",
        cc::render_history(missed).trim()
    ))
}

struct Past {
    prior: Vec<WireMessage>,
    missed: Vec<WireMessage>,
    resume: Option<String>,
    place: Option<String>,
}

impl Past {
    fn new(
        before: &[Message],
        provider_id: &str,
        held: Option<Record>,
        place: Option<String>,
    ) -> Self {
        let known = held.and_then(|r| {
            let at = before.iter().position(|m| m.id == r.upto)?;
            Some((r.session, at))
        });
        Self {
            prior: context::to_wire(before, provider_id),
            missed: known
                .as_ref()
                .map(|(_, at)| context::to_wire(&before[at + 1..], provider_id))
                .unwrap_or_default(),
            resume: known.map(|(session, _)| session),
            place,
        }
    }

    fn note(&self, resumed: bool) -> Option<String> {
        if resumed {
            return missed_note(&self.missed);
        }
        let place = self.place.as_ref().map(|p| format!("{p}\n\n"));
        match (place, earlier_note(&self.prior)) {
            (Some(a), Some(b)) => Some(a + &b),
            (a, b) => a.or(b),
        }
    }
}

pub(super) async fn run(
    state: &Arc<AppState>,
    app: &AppHandle,
    chat: &Chat,
    b: &mut MessageBuilder,
    cancel: &CancellationToken,
    mode: &RunMode,
) -> AppResult<()> {
    let cfg = state.provider_config(&chat.model.provider_id)?;
    if !cfg.kind.runs_itself() {
        return Err(AppError::invalid(
            "Native mode runs an installed agent. Pick one of its models, or switch this chat to another mode.",
        ));
    }
    crate::commands::plans::ensure_identity(state, &cfg.id).await?;
    let projects: Vec<Project> = state.db.projects_for(chat);
    let mut dirs = projects
        .iter()
        .map(|p| PathBuf::from(&p.path))
        .filter(|p| p.is_dir());
    let cwd = match dirs.next() {
        Some(d) => d,
        None => {
            let d = cc::workdir().join("workspace");
            std::fs::create_dir_all(&d)?;
            d
        }
    };
    let extra: Vec<PathBuf> = dirs.collect();
    let history: Vec<Message> = state
        .db
        .list_messages(&chat.id)?
        .into_iter()
        .filter(|m| m.id != b.msg.id)
        .collect();
    let start = history
        .iter()
        .rposition(|m| m.role == Role::Assistant)
        .map_or(0, |i| i + 1);
    let (before, asked) = history.split_at(start);
    let carried = [Message {
        id: String::new(),
        chat_id: chat.id.clone(),
        role: Role::User,
        parts: vec![crate::domain::Part::Text {
            text: super::failover::carry_text(state, chat, &b.msg).into(),
        }],
        model: None,
        provider_id: None,
        usage: None,
        created_at: 0,
        duration_ms: None,
    }];
    let asked = if asked.is_empty() && !before.is_empty() {
        &carried[..]
    } else {
        asked
    };
    let cwd_s = cwd.to_string_lossy().into_owned();
    let held = records(state, &chat.id)
        .into_iter()
        .find(|r| r.provider == cfg.id && r.cwd == cwd_s && !r.session.is_empty());
    let inside = inside_for(state, chat, &cfg);
    let place = [
        crate::worktrees::prompt_note(state, chat),
        crate::planned::prompt_note(state, chat),
        (inside.is_some() && cfg.kind != ProviderKind::ClaudeCode)
            .then(|| safebox::SafeBox::note().to_string()),
    ]
    .into_iter()
    .flatten()
    .reduce(|a, b| format!("{a}\n\n{b}"));
    let past = Past::new(before, &cfg.id, held, place);
    let Some(last) = context::to_wire(asked, &cfg.id).pop() else {
        return Err(AppError::invalid("Message is empty."));
    };
    b.msg.model = Some(chat.model.model_id.clone());
    b.msg.provider_id = Some(cfg.id.clone());
    let mut n = Native {
        state,
        app,
        chat,
        record: Record {
            provider: cfg.id.clone(),
            cwd: cwd_s,
            ..Default::default()
        },
        cfg,
        cancel,
        cwd,
        extra,
        before: HashMap::new(),
        shots: HashMap::new(),
        apart: HashMap::new(),
        trail: Vec::new(),
        started: HashMap::new(),
        always: HashSet::new(),
        compared: mpsc::unbounded_channel(),
        comparing: 0,
        lent: HashMap::new(),
        skill_tool: None,
        inside,
    };
    if matches!(mode, RunMode::Wake) {
        let result = match n.cfg.kind {
            ProviderKind::ClaudeCode => claude(&mut n, b, None, None).await,
            _ => Ok(()),
        };
        n.keep_place(b);
        return result;
    }
    if n.cfg.kind == ProviderKind::Acp {
        let result = acp::run(&mut n, b, asked, &past).await;
        if !b.msg.parts.is_empty() {
            save(state, app, b);
        }
        return result;
    }
    let (to, id) = (app.clone(), chat.id.clone());
    share::warm(state, share::for_chat(state, chat), move |text| {
        super::turn::notice(&to, &id, Some(text));
    });
    let mut attempt = past.resume.clone();
    let mut steered: Option<(String, WireMessage)> = None;
    loop {
        let note = past.note(attempt.is_some());
        let result = match n.cfg.kind {
            ProviderKind::ClaudeCode => {
                let mut blocks = cc::content_blocks(&last);
                if let Some(note) = note {
                    blocks.insert(0, json!({ "type": "text", "text": note }));
                }
                claude(&mut n, b, Some(blocks), attempt.as_deref())
                    .await
                    .map(|_| Vec::new())
            }
            _ => {
                let (lead, said) = match &steered {
                    Some((_, m)) => (String::new(), m),
                    None => (note.unwrap_or_default(), &last),
                };
                let (text, images) = spoken(said);
                let text = match &steered {
                    Some((done, _)) => between_steps(Some(done.clone()), text.trim()),
                    None => lead + &text,
                };
                codex(&mut n, b, text, images, attempt.as_deref()).await
            }
        };
        match result {
            Err(e)
                if attempt.is_some() && e.message == MISSING_SESSION && b.msg.parts.is_empty() =>
            {
                attempt = None;
                let left = others(state, &chat.id, &n.cfg.id);
                let _ = state.db.set_setting(&key(&chat.id), &left);
            }
            Err(e) if e.message == MISSING_SESSION => {
                return Err(AppError::provider(
                    "The earlier session for this chat is gone. Send the message again to start a new one.",
                ));
            }
            Ok(waiting) if !waiting.is_empty() => {
                let done = last_step(b).unwrap_or_default();
                let asked: Vec<Message> = waiting.iter().map(|w| w.message.clone()).collect();
                super::step_in(state, app, b, waiting);
                let session = n.record.session.clone();
                n.remember(&session, &b.msg.id);
                attempt = Some(session);
                let Some(said) = context::to_wire(&asked, &n.cfg.id).pop() else {
                    return Ok(());
                };
                steered = Some((done, said));
            }
            other => {
                if !b.msg.parts.is_empty() {
                    save(state, app, b);
                }
                n.keep_place(b);
                return other.map(|_| ());
            }
        }
    }
}

fn spoken(m: &WireMessage) -> (String, Vec<(String, String)>) {
    let mut text = String::new();
    let mut images = Vec::new();
    for part in &m.parts {
        match part {
            WirePart::Text(t) => {
                text.push_str(t);
                text.push('\n');
            }
            WirePart::Image { media_type, data } => {
                images.push((media_type.clone(), data.clone()));
            }
            _ => {}
        }
    }
    (text, images)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_inputs_map_to_zowncode_tools() {
        assert_eq!(claude_name("Bash"), "run_command");
        assert_eq!(claude_name("MultiEdit"), "edit_file");
        assert_eq!(claude_name("mcp__x__y"), "mcp__x__y");
        let v = normalize("Read", &json!({ "file_path": "/a/b.rs" }));
        assert_eq!(v["path"], "/a/b.rs");
        let v = normalize("Grep", &json!({ "pattern": "fn", "path": "src" }));
        assert!(v.get("path").is_none());
        assert_eq!(v["in"], "src");
        let v = normalize(
            "TodoWrite",
            &json!({ "todos": [{ "content": "a", "status": "in_progress", "activeForm": "A" }] }),
        );
        assert_eq!(v["todos"][0]["text"], "a");
        assert_eq!(v["todos"][0]["status"], "in_progress");
    }

    #[test]
    fn file_path_is_found_in_partial_json() {
        assert_eq!(
            find_path(r#"{"file_path": "/x/y.txt", "old_"#).as_deref(),
            Some("/x/y.txt")
        );
        assert_eq!(find_path(r#"{"file_path": "/x/y"#), None);
        assert_eq!(
            find_path(r#"{"file_path":"C:\\a\\b"}"#).as_deref(),
            Some("C:\\a\\b")
        );
    }

    #[test]
    fn proposed_edits_apply() {
        let input = json!({ "old_string": "a", "new_string": "b" });
        assert_eq!(
            proposed("Edit", Some("aaa"), &input).as_deref(),
            Some("baa")
        );
        let input = json!({ "edits": [
            { "old_string": "a", "new_string": "b", "replace_all": true },
            { "old_string": "bb", "new_string": "c" }
        ]});
        assert_eq!(
            proposed("MultiEdit", Some("aaa"), &input).as_deref(),
            Some("cb")
        );
        assert_eq!(
            proposed("Write", None, &json!({ "content": "x" })).as_deref(),
            Some("x")
        );
    }

    #[test]
    fn shell_wrappers_are_removed() {
        assert_eq!(
            unwrap_shell("/usr/bin/bash -lc 'cat hello.txt'"),
            "cat hello.txt"
        );
        assert_eq!(unwrap_shell("ls -la"), "ls -la");
        assert_eq!(exit_code("Exit code 2\nboom"), Some(2));
        assert_eq!(
            relative(Path::new("/p/proj"), "/p/proj/src/a.rs"),
            "src/a.rs"
        );
        assert_eq!(
            relative(Path::new("/p/proj"), "/elsewhere/a.rs"),
            "/elsewhere/a.rs"
        );
    }

    #[test]
    fn sessions_are_kept_per_account() {
        let one = json!({ "provider": "a", "session": "s1", "cwd": "/x", "upto": "m1" });
        assert_eq!(known(Some(one.clone())).len(), 1);
        let two = json!([one, { "provider": "b", "session": "s2", "cwd": "/x", "upto": "m2" }]);
        let list = known(Some(two));
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].session, "s2");
        assert!(known(None).is_empty());
        assert!(known(Some(json!("broken"))).is_empty());
    }

    #[test]
    fn a_message_between_two_steps_says_where_it_landed() {
        let said = between_steps(Some("npm test".into()), "use tabs");
        assert!(said.starts_with("use tabs\n\n("));
        assert!(said.contains("The last step you finished: npm test"));
        assert!(!between_steps(Some(String::new()), "x").contains("last step"));
    }
}
