use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use super::options::{AgentCommand, AgentOption};
use super::terminal::Terminal;
use crate::error::{AppError, AppResult, ErrorKind};
use crate::providers::claude_code as cc;
use crate::tools::shell;

const PROTOCOL: u64 = 1;
const START_LIMIT: Duration = Duration::from_secs(180);
const IDLE_LIMIT: Duration = Duration::from_secs(600);
const MAX_LINE: usize = 64 * 1024 * 1024;
const STDERR_KEEP: usize = 8_000;
const EARLY_CAP: usize = 256;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub name: String,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub cwd: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Ask {
    pub id: Value,
    pub method: String,
    pub params: Value,
}

#[derive(Debug, Clone)]
pub enum Incoming {
    Update(Value),
    Ask(Ask),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SignIn {
    pub id: String,
    pub name: String,
    pub description: String,
    pub terminal: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub struct Abilities {
    pub version: Option<String>,
    pub load: bool,
    pub resume: bool,
    pub close: bool,
    pub image: bool,
    pub embedded: bool,
    pub logout: bool,
    pub extra_dirs: bool,
    pub remote_tools: bool,
    pub sign_in: Vec<SignIn>,
}

impl Abilities {
    fn read(v: &Value) -> Self {
        let caps = &v["agentCapabilities"];
        let session = &caps["sessionCapabilities"];
        let has = |v: &Value| !v.is_null() && *v != Value::Bool(false);
        Self {
            version: v["agentInfo"]["version"].as_str().map(str::to_owned),
            load: caps["loadSession"].as_bool().unwrap_or(false),
            resume: has(&session["resume"]),
            close: has(&session["close"]),
            image: caps["promptCapabilities"]["image"].as_bool() == Some(true),
            embedded: caps["promptCapabilities"]["embeddedContext"].as_bool() == Some(true),
            logout: has(&caps["auth"]["logout"]),
            extra_dirs: has(&session["additionalDirectories"]),
            remote_tools: caps["mcpCapabilities"]["http"].as_bool() == Some(true),
            sign_in: v["authMethods"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| {
                    let id = m["id"].as_str()?.to_string();
                    Some(SignIn {
                        name: m["name"].as_str().unwrap_or(&id).to_string(),
                        description: m["description"].as_str().unwrap_or_default().to_string(),
                        terminal: (m["type"] == "terminal").then(|| {
                            m["args"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|a| a.as_str().map(str::to_owned))
                                .collect()
                        }),
                        id,
                    })
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Session {
    pub id: String,
    pub cwd: PathBuf,
    pub options: Vec<AgentOption>,
    pub commands: Vec<AgentCommand>,
    pub terminals: HashMap<String, Arc<Terminal>>,
}

type Reply = Result<Value, RpcError>;

#[derive(Debug, Clone)]
struct RpcError {
    code: i64,
    message: String,
}

#[derive(Default)]
struct Routes {
    open: HashMap<String, mpsc::UnboundedSender<Incoming>>,
    early: HashMap<String, Vec<Incoming>>,
}

#[derive(Default)]
struct Shared {
    pending: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    routes: Mutex<Routes>,
    stderr: Mutex<String>,
    closed: CancellationToken,
    stop: CancellationToken,
}

pub struct Conn {
    pub launch: Launch,
    pub can: Abilities,
    sessions: Mutex<HashMap<String, Session>>,
    out: mpsc::UnboundedSender<String>,
    shared: Arc<Shared>,
    next: AtomicU64,
    used: Mutex<Instant>,
    pid: Option<u32>,
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.shared.stop.cancel();
    }
}

fn explain(e: &Value) -> RpcError {
    let mut message = e["message"]
        .as_str()
        .unwrap_or("The request failed.")
        .trim()
        .to_string();
    let data = &e["data"];
    let more = data
        .as_str()
        .or_else(|| data["details"].as_str())
        .or_else(|| data["message"].as_str())
        .or_else(|| data["error"].as_str())
        .map(str::trim)
        .filter(|d| !d.is_empty() && !message.contains(d));
    if let Some(more) = more {
        message = format!("{}: {more}", message.trim_end_matches('.'));
    }
    RpcError {
        code: e["code"].as_i64().unwrap_or(-32603),
        message,
    }
}

async fn read_line(r: &mut (impl AsyncBufRead + Unpin), buf: &mut Vec<u8>) -> Option<bool> {
    buf.clear();
    let mut whole = true;
    loop {
        let chunk = r.fill_buf().await.ok()?;
        if chunk.is_empty() {
            return (!buf.is_empty()).then_some(whole);
        }
        let end = chunk.iter().position(|b| *b == b'\n');
        let take = end.map_or(chunk.len(), |i| i + 1);
        if buf.len() + take > MAX_LINE {
            whole = false;
            buf.clear();
        }
        if whole {
            buf.extend_from_slice(&chunk[..take]);
        }
        r.consume(take);
        if end.is_some() {
            return Some(whole);
        }
    }
}

impl Shared {
    fn deliver(&self, session: &str, item: Incoming) -> Result<(), Incoming> {
        let mut routes = lock(&self.routes);
        if let Some(tx) = routes.open.get(session) {
            return tx.send(item).map_err(|e| e.0);
        }
        if matches!(item, Incoming::Ask(_)) {
            return Err(item);
        }
        let waiting = routes.early.entry(session.to_string()).or_default();
        if waiting.len() < EARLY_CAP {
            waiting.push(item);
        }
        Ok(())
    }

    fn receive(&self, mut v: Value, out: &mpsc::UnboundedSender<String>) {
        let Some(method) = v["method"].as_str().map(str::to_owned) else {
            let Some(id) = v["id"].as_u64() else { return };
            let Some(tx) = lock(&self.pending).remove(&id) else {
                return;
            };
            let _ = tx.send(match v.get("error") {
                Some(e) if !e.is_null() => Err(explain(e)),
                _ => Ok(v["result"].take()),
            });
            return;
        };
        let params = v["params"].take();
        let session = params["sessionId"].as_str().unwrap_or_default().to_string();
        let id = v["id"].take();
        if id.is_null() {
            if method == "session/update" {
                let _ = self.deliver(&session, Incoming::Update(params["update"].clone()));
            }
            return;
        }
        if let Err(Incoming::Ask(ask)) =
            self.deliver(&session, Incoming::Ask(Ask { id, method, params }))
        {
            let reply = match ask.method.as_str() {
                "session/request_permission" => {
                    json!({ "result": { "outcome": { "outcome": "cancelled" } } })
                }
                "elicitation/create" => json!({ "result": { "action": "cancel" } }),
                _ => json!({ "error": { "code": -32002, "message": "Resource not found" } }),
            };
            let mut line = json!({ "jsonrpc": "2.0", "id": ask.id });
            if let (Some(line), Some(reply)) = (line.as_object_mut(), reply.as_object()) {
                line.extend(reply.clone());
            }
            let _ = out.send(line.to_string());
        }
    }

    fn close(&self) {
        self.closed.cancel();
        lock(&self.pending).clear();
        let mut routes = lock(&self.routes);
        routes.open.clear();
        routes.early.clear();
    }
}

impl Conn {
    pub async fn start(launch: Launch) -> AppResult<Arc<Self>> {
        std::fs::create_dir_all(&launch.cwd)?;
        let mut cmd = cc::command(&launch.program);
        cmd.args(&launch.args)
            .envs(launch.env.iter().map(|(k, v)| (k, v)))
            .current_dir(&launch.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::provider(format!("Couldn't start {}: {e}", launch.name)))?;
        let missing = || AppError::internal("the agent has no input or output");
        let mut stdin = child.stdin.take().ok_or_else(missing)?;
        let stdout = child.stdout.take().ok_or_else(missing)?;
        let stderr = child.stderr.take().ok_or_else(missing)?;
        let pid = child.id();
        let shared = Arc::new(Shared::default());
        let (out, mut lines) = mpsc::unbounded_channel::<String>();

        tokio::spawn(async move {
            while let Some(mut line) = lines.recv().await {
                line.push('\n');
                if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
        });

        let errors = shared.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr);
            let mut buf = Vec::new();
            while read_line(&mut lines, &mut buf).await.is_some() {
                let text = shell::strip_ansi(&String::from_utf8_lossy(&buf));
                log::debug!("agent: {}", text.trim_end());
                let mut keep = lock(&errors.stderr);
                keep.push_str(&text);
                if keep.len() > STDERR_KEEP {
                    let cut = keep.ceil_char_boundary(keep.len() - STDERR_KEEP / 2);
                    keep.drain(..cut);
                }
            }
        });

        let reader = shared.clone();
        let answers = out.clone();
        let reading = tokio::spawn(async move {
            let mut lines = BufReader::with_capacity(64 * 1024, stdout);
            let mut buf = Vec::new();
            while let Some(whole) = read_line(&mut lines, &mut buf).await {
                if !whole {
                    log::warn!("skipped a message from the agent that was too large");
                } else if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
                    reader.receive(v, &answers);
                }
            }
        });

        let life = shared.clone();
        tokio::spawn(async move {
            tokio::select! {
                _ = child.wait() => {
                    let _ = tokio::time::timeout(Duration::from_secs(2), reading).await;
                }
                _ = life.stop.cancelled() => {
                    shell::kill_tree(pid);
                    let _ = tokio::time::timeout(Duration::from_secs(3), child.wait()).await;
                }
            }
            life.close();
        });

        let mut conn = Self {
            launch,
            can: Abilities::default(),
            sessions: Mutex::default(),
            out,
            shared,
            next: AtomicU64::new(1),
            used: Mutex::new(Instant::now()),
            pid,
        };
        let hello = conn
            .request_within("initialize", hello(), START_LIMIT)
            .await?;
        if hello["protocolVersion"]
            .as_u64()
            .is_some_and(|v| v != PROTOCOL)
        {
            return Err(AppError::provider(format!(
                "{} uses a newer version of the agent protocol than ZOwnCode knows. Check for a ZOwnCode update.",
                conn.launch.name
            )));
        }
        conn.can = Abilities::read(&hello);
        let conn = Arc::new(conn);
        tokio::spawn(rest_when_idle(Arc::downgrade(&conn)));
        Ok(conn)
    }

    pub fn is_closed(&self) -> bool {
        self.shared.closed.is_cancelled()
    }

    pub async fn closed(&self) {
        self.shared.closed.cancelled().await;
    }

    pub fn stop(&self) {
        self.shared.stop.cancel();
    }

    pub fn stop_now(&self) {
        shell::kill_now(self.pid);
    }

    pub fn touch(&self) {
        *lock(&self.used) = Instant::now();
    }

    pub fn exit_error(&self) -> AppError {
        let tail = lock(&self.shared.stderr).clone();
        let last = tail
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("at ") && *l != "}");
        AppError::provider(match last {
            Some(l) => format!("{} stopped unexpectedly: {l}", self.launch.name),
            None => format!("{} stopped unexpectedly.", self.launch.name),
        })
    }

    fn send(&self, v: Value) {
        let _ = self.out.send(v.to_string());
    }

    pub async fn request(&self, method: &str, params: Value) -> AppResult<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.shared.pending).insert(id, tx);
        if self.is_closed() {
            lock(&self.shared.pending).remove(&id);
            return Err(self.exit_error());
        }
        self.touch();
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        match rx.await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(self.failure(e)),
            Err(_) => Err(self.exit_error()),
        }
    }

    pub async fn request_within(
        &self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> AppResult<Value> {
        tokio::time::timeout(limit, self.request(method, params))
            .await
            .unwrap_or_else(|_| {
                Err(AppError::provider(format!(
                    "{} didn't answer in time.",
                    self.launch.name
                )))
            })
    }

    fn failure(&self, e: RpcError) -> AppError {
        match e.code {
            -32000 => AppError::new(
                ErrorKind::Auth,
                format!(
                    "{} needs you to sign in. Open Settings, then Agents.",
                    self.launch.name
                ),
            ),
            -32002 => AppError::not_found(e.message),
            _ => AppError::refused(e.message),
        }
    }

    pub fn notify(&self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    pub fn reply(&self, id: &Value, result: Value) {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    pub fn refuse(&self, id: &Value, code: i64, message: &str) {
        self.send(json!({
            "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message }
        }));
    }

    pub fn listen(self: &Arc<Self>, session: &str) -> Listener {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut routes = lock(&self.shared.routes);
        let early = routes.early.remove(session).unwrap_or_default();
        if !self.is_closed() {
            routes.open.insert(session.to_string(), tx);
        }
        drop(routes);
        Listener {
            conn: self.clone(),
            session: session.to_string(),
            early,
            rx,
        }
    }

    pub fn session(&self, chat_id: &str) -> Option<Session> {
        lock(&self.sessions).get(chat_id).cloned()
    }

    pub fn set_session(&self, chat_id: &str, session: Session) {
        lock(&self.sessions).insert(chat_id.to_string(), session);
    }

    pub fn change_session<T>(&self, chat_id: &str, f: impl FnOnce(&mut Session) -> T) -> Option<T> {
        lock(&self.sessions).get_mut(chat_id).map(f)
    }

    pub fn drop_session(&self, chat_id: &str) {
        let Some(old) = lock(&self.sessions).remove(chat_id) else {
            return;
        };
        for t in old.terminals.values() {
            t.kill();
        }
        if self.can.close && !self.is_closed() {
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            self.send(json!({
                "jsonrpc": "2.0", "id": id, "method": "session/close",
                "params": { "sessionId": old.id }
            }));
        }
    }
}

pub struct Listener {
    conn: Arc<Conn>,
    session: String,
    pub early: Vec<Incoming>,
    pub rx: mpsc::UnboundedReceiver<Incoming>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        lock(&self.conn.shared.routes).open.remove(&self.session);
        self.conn.touch();
    }
}

async fn rest_when_idle(conn: std::sync::Weak<Conn>) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let Some(conn) = conn.upgrade() else { return };
        if conn.is_closed() {
            return;
        }
        let busy = !lock(&conn.shared.routes).open.is_empty()
            || !lock(&conn.shared.pending).is_empty()
            || lock(&conn.sessions)
                .values()
                .any(|s| s.terminals.values().any(|t| t.running()));
        if !busy && lock(&conn.used).elapsed() > IDLE_LIMIT {
            log::info!("{} was idle, so it was closed", conn.launch.name);
            conn.stop();
            return;
        }
    }
}

fn hello() -> Value {
    json!({
        "protocolVersion": PROTOCOL,
        "clientCapabilities": {
            "fs": { "readTextFile": true, "writeTextFile": true },
            "terminal": true,
            "auth": { "terminal": true },
            "elicitation": { "form": {}, "url": {} },
            "session": { "configOptions": { "boolean": {} }, "notices": {} },
        },
        "clientInfo": {
            "name": "zowncode",
            "title": "ZOwnCode",
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

type Slot = Arc<tokio::sync::Mutex<Option<Arc<Conn>>>>;

#[derive(Default)]
pub struct Manager {
    slots: Mutex<HashMap<String, Slot>>,
}

impl Manager {
    fn slot(&self, id: &str) -> Slot {
        lock(&self.slots).entry(id.to_string()).or_default().clone()
    }

    pub async fn conn(&self, id: &str, launch: Launch) -> AppResult<Arc<Conn>> {
        let slot = self.slot(id);
        let mut slot = slot.lock().await;
        if let Some(c) = &*slot
            && !c.is_closed()
            && c.launch == launch
        {
            c.touch();
            return Ok(c.clone());
        }
        *slot = None;
        let conn = Conn::start(launch).await?;
        *slot = Some(conn.clone());
        Ok(conn)
    }

    pub fn live(&self, id: &str) -> Option<Arc<Conn>> {
        let slot = lock(&self.slots).get(id).cloned()?;
        let slot = slot.try_lock().ok()?;
        slot.clone().filter(|c| !c.is_closed())
    }

    pub async fn restart(&self, id: &str) {
        let slot = self.slot(id);
        if let Some(c) = slot.lock().await.take() {
            c.stop();
        }
    }

    pub fn forget_chat(&self, chat_id: &str) {
        let slots: Vec<Slot> = lock(&self.slots).values().cloned().collect();
        for slot in slots {
            if let Ok(slot) = slot.try_lock()
                && let Some(c) = &*slot
            {
                c.drop_session(chat_id);
            }
        }
    }

    pub fn shutdown(&self) {
        for slot in lock(&self.slots).values() {
            if let Ok(slot) = slot.try_lock()
                && let Some(c) = &*slot
            {
                c.stop_now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acp::{begin, options, reopen};

    fn launch(extra: &[&str]) -> Option<Launch> {
        let python = cc::locate_bin("", if cfg!(windows) { "python" } else { "python3" }, &[])?;
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mock_acp.py");
        Some(Launch {
            name: "Mock".into(),
            program: python,
            args: std::iter::once(script)
                .chain(extra.iter().copied())
                .map(str::to_owned)
                .collect(),
            env: Vec::new(),
            cwd: std::env::temp_dir(),
        })
    }

    async fn collect(inbox: &mut Listener) -> Vec<Value> {
        let mut out = Vec::new();
        for item in std::mem::take(&mut inbox.early) {
            if let Incoming::Update(u) = item {
                out.push(u);
            }
        }
        while let Ok(Some(Incoming::Update(u))) =
            tokio::time::timeout(Duration::from_millis(300), inbox.rx.recv()).await
        {
            out.push(u);
        }
        out
    }

    #[tokio::test]
    async fn talks_to_an_agent() {
        let Some(launch) = launch(&[]) else { return };
        let conn = Conn::start(launch).await.unwrap();
        assert!(conn.can.resume && conn.can.load && conn.can.image && conn.can.logout);
        assert_eq!(conn.can.version.as_deref(), Some("1.2.3"));
        assert_eq!(conn.can.sign_in[1].terminal, Some(vec!["--login".into()]));

        let (id, setup) = begin(&conn, &std::env::temp_dir(), &[], Vec::new())
            .await
            .unwrap();
        assert_eq!(options::read(&setup).len(), 4);
        tokio::time::sleep(Duration::from_millis(150)).await;
        let mut inbox = conn.listen(&id);
        assert!(matches!(
            &inbox.early[0],
            Incoming::Update(u) if options::commands(u).len() == 2
        ));
        let reply = conn
            .request(
                "session/prompt",
                json!({ "sessionId": id, "prompt": [{ "type": "text", "text": "big" }] }),
            )
            .await
            .unwrap();
        assert_eq!(reply["stopReason"], "end_turn");
        let words = collect(&mut inbox)
            .await
            .iter()
            .filter(|u| u["sessionUpdate"] == "agent_message_chunk")
            .count();
        assert_eq!(words, 3000);

        let unknown = conn.request("session/magic", json!({})).await.unwrap_err();
        assert_eq!(unknown.message, "Method not found");
        reopen(&conn, "old-one", &std::env::temp_dir(), &[], Vec::new())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_crash_ends_every_request_with_the_reason() {
        let Some(launch) = launch(&[]) else { return };
        let conn = Conn::start(launch).await.unwrap();
        let (id, _) = begin(&conn, &std::env::temp_dir(), &[], Vec::new())
            .await
            .unwrap();
        let mut inbox = conn.listen(&id);
        let e = conn
            .request(
                "session/prompt",
                json!({ "sessionId": id, "prompt": [{ "type": "text", "text": "crash" }] }),
            )
            .await
            .unwrap_err();
        assert!(e.message.contains("out of beans"), "{}", e.message);
        tokio::time::timeout(Duration::from_secs(3), conn.closed())
            .await
            .unwrap();
        while inbox.rx.recv().await.is_some() {}
        assert!(conn.request("session/new", json!({})).await.is_err());
    }

    #[tokio::test]
    async fn sign_in_is_asked_for_and_settings_are_shared() {
        let Some(launch) = launch(&["--auth"]) else {
            return;
        };
        let m = Manager::default();
        let conn = m.conn("a", launch.clone()).await.unwrap();
        let cwd = std::env::temp_dir();
        let e = begin(&conn, &cwd, &[], Vec::new()).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::Auth);
        conn.request("authenticate", json!({ "methodId": "browser" }))
            .await
            .unwrap();
        assert!(begin(&conn, &cwd, &[], Vec::new()).await.is_ok());

        let again = m.conn("a", launch.clone()).await.unwrap();
        assert!(Arc::ptr_eq(&conn, &again));
        let changed = Launch {
            env: vec![("A".into(), "1".into())],
            ..launch
        };
        let other = m.conn("a", changed).await.unwrap();
        assert!(!Arc::ptr_eq(&conn, &other));
        m.restart("a").await;
        tokio::time::timeout(Duration::from_secs(5), other.closed())
            .await
            .unwrap();
        assert!(m.live("a").is_none());
    }

    #[tokio::test]
    async fn a_wrong_program_is_reported() {
        let e = Conn::start(Launch {
            name: "Echo".into(),
            program: "/bin/echo".into(),
            args: vec!["hello".into()],
            env: Vec::new(),
            cwd: std::env::temp_dir(),
        })
        .await
        .err()
        .unwrap();
        if cfg!(unix) {
            assert!(
                e.message.contains("Echo stopped unexpectedly"),
                "{}",
                e.message
            );
        }
    }
}
