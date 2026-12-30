use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::ChildStdin;
use tokio::sync::{oneshot, watch};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::tools::shell;

const START: Duration = Duration::from_secs(60);
const WARM: Duration = Duration::from_secs(5);
const ANSWER: Duration = Duration::from_secs(8);
const SETTLE: Duration = Duration::from_millis(350);
const IDLE: Duration = Duration::from_secs(10 * 60);
const IDLE_UNWATCHED: Duration = Duration::from_secs(2 * 60);
const SETUP: Duration = Duration::from_secs(10 * 60);
const MAX_FRAME: usize = 64 * 1024 * 1024;
const MAX_FILE: usize = 1024 * 1024;
const TRIES: u32 = 2;

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    exts: &'static [(&'static str, &'static str)],
    roots: &'static [&'static str],
    outermost: bool,
    needs: &'static [&'static str],
    programs: &'static [(&'static str, &'static [&'static str])],
    options: &'static str,
    watches: bool,
}

const KINDS: &[Kind] = &[
    Kind {
        id: "typescript",
        name: "TypeScript",
        exts: &[
            ("ts", "typescript"),
            ("mts", "typescript"),
            ("cts", "typescript"),
            ("tsx", "typescriptreact"),
            ("js", "javascript"),
            ("mjs", "javascript"),
            ("cjs", "javascript"),
            ("jsx", "javascriptreact"),
        ],
        roots: &["tsconfig.json", "jsconfig.json", "package.json"],
        outermost: false,
        needs: &["tsconfig.json", "jsconfig.json"],
        programs: &[
            ("tsc", &["--lsp", "--stdio"]),
            ("tsgo", &["--lsp", "--stdio"]),
            ("typescript-language-server", &["--stdio"]),
        ],
        options: "",
        watches: false,
    },
    Kind {
        id: "python",
        name: "Python",
        exts: &[("py", "python"), ("pyi", "python")],
        roots: &[
            "pyproject.toml",
            "setup.py",
            "setup.cfg",
            "requirements.txt",
        ],
        outermost: false,
        needs: &[],
        programs: &[
            ("basedpyright-langserver", &["--stdio"]),
            ("pyright-langserver", &["--stdio"]),
            ("ty", &["server"]),
            ("pylsp", &[]),
        ],
        options: "",
        watches: true,
    },
    Kind {
        id: "rust",
        name: "Rust",
        exts: &[("rs", "rust")],
        roots: &["Cargo.toml"],
        outermost: true,
        needs: &["Cargo.toml"],
        programs: &[("rust-analyzer", &[])],
        options: r#"{"checkOnSave":false,"cachePriming":{"enable":false}}"#,
        watches: true,
    },
    Kind {
        id: "go",
        name: "Go",
        exts: &[("go", "go")],
        roots: &["go.work", "go.mod"],
        outermost: true,
        needs: &["go.work", "go.mod"],
        programs: &[("gopls", &[])],
        options: "",
        watches: false,
    },
    Kind {
        id: "clang",
        name: "C and C++",
        exts: &[
            ("c", "c"),
            ("h", "cpp"),
            ("cc", "cpp"),
            ("cpp", "cpp"),
            ("cxx", "cpp"),
            ("hpp", "cpp"),
        ],
        roots: &["compile_commands.json", "compile_flags.txt", ".clangd"],
        outermost: false,
        needs: &[
            "compile_commands.json",
            "build/compile_commands.json",
            "compile_flags.txt",
        ],
        programs: &[("clangd", &["--log=error"])],
        options: "",
        watches: true,
    },
    Kind {
        id: "zig",
        name: "Zig",
        exts: &[("zig", "zig")],
        roots: &["build.zig"],
        outermost: true,
        needs: &[],
        programs: &[("zls", &[])],
        options: "",
        watches: true,
    },
    Kind {
        id: "dart",
        name: "Dart",
        exts: &[("dart", "dart")],
        roots: &["pubspec.yaml"],
        outermost: false,
        needs: &["pubspec.yaml"],
        programs: &[("dart", &["language-server"])],
        options: "",
        watches: true,
    },
    Kind {
        id: "swift",
        name: "Swift",
        exts: &[("swift", "swift")],
        roots: &["Package.swift"],
        outermost: true,
        needs: &["Package.swift"],
        programs: &[("sourcekit-lsp", &[])],
        options: "",
        watches: true,
    },
];

fn kind_of(path: &Path) -> Option<(&'static Kind, &'static str)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    KINDS.iter().find_map(|k| {
        k.exts
            .iter()
            .find(|(e, _)| *e == ext)
            .map(|(_, language)| (k, *language))
    })
}

fn root_of(kind: &Kind, project: &Path, file: &Path) -> PathBuf {
    let mut found = None;
    for dir in file.ancestors().skip(1) {
        if !dir.starts_with(project) {
            break;
        }
        if kind.roots.iter().any(|m| dir.join(m).exists()) {
            found = Some(dir.to_path_buf());
            if !kind.outermost {
                break;
            }
        }
    }
    found.unwrap_or_else(|| project.to_path_buf())
}

fn program(dir: &Path, name: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(windows) {
        ["exe", "cmd", "bat"]
            .iter()
            .map(|e| format!("{name}.{e}"))
            .collect()
    } else {
        vec![name.to_string()]
    };
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

fn speaks_lsp(root: &Path, project: &Path) -> bool {
    root.ancestors()
        .take_while(|d| d.starts_with(project))
        .find_map(|d| std::fs::read(d.join("node_modules/typescript/package.json")).ok())
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| {
            v["version"]
                .as_str()?
                .split('.')
                .next()?
                .parse::<u32>()
                .ok()
        })
        .is_some_and(|major| major >= 7)
}

struct Found {
    program: PathBuf,
    args: &'static [&'static str],
}

fn look_up(kind: &Kind, root: &Path, project: &Path) -> Option<Found> {
    if !kind.needs.is_empty() && !kind.needs.iter().any(|n| root.join(n).exists()) {
        return None;
    }
    let mut dirs: Vec<PathBuf> = root
        .ancestors()
        .take_while(|d| d.starts_with(project))
        .flat_map(|d| {
            [
                d.join("node_modules/.bin"),
                d.join(".venv/bin"),
                d.join(".venv/Scripts"),
            ]
        })
        .collect();
    dirs.extend(crate::providers::claude_code::path_dirs(&["go/bin"]));
    kind.programs.iter().find_map(|(name, args)| {
        if *name == "tsc" && !speaks_lsp(root, project) {
            return None;
        }
        dirs.iter()
            .find_map(|d| program(d, name))
            .map(|program| Found { program, args })
    })
}

pub fn uri(path: &Path) -> String {
    url::Url::from_file_path(path).map_or_else(|()| String::new(), |u| u.to_string())
}

fn same_file(uri: &str, path: &Path) -> bool {
    url::Url::parse(uri)
        .ok()
        .and_then(|u| u.to_file_path().ok())
        .is_some_and(|p| p == path)
}

type Reply = Result<Value, (i64, String)>;

#[derive(Default)]
struct Heard {
    seen: u64,
    pushed: HashMap<String, (u64, Option<i64>, Vec<Value>)>,
}

struct Server {
    kind: &'static Kind,
    root: PathBuf,
    pid: Option<u32>,
    to: tokio::sync::Mutex<ChildStdin>,
    pending: Mutex<HashMap<u64, oneshot::Sender<Reply>>>,
    next: AtomicU64,
    heard: Mutex<Heard>,
    news: watch::Sender<u64>,
    ready: watch::Sender<bool>,
    gone: CancellationToken,
    pull: std::sync::atomic::AtomicBool,
    doc: tokio::sync::Mutex<Option<PathBuf>>,
    version: AtomicI64,
    used: Mutex<Instant>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if !self.gone.is_cancelled() {
            shell::kill_now(self.pid);
        }
    }
}

async fn frame(from: &mut (impl AsyncBufRead + Unpin)) -> std::io::Result<Option<Vec<u8>>> {
    let mut size = 0;
    let mut line = String::new();
    loop {
        line.clear();
        if from.read_line(&mut line).await? == 0 {
            return Ok(None);
        }
        let text = line.trim_end();
        if text.is_empty() {
            if size == 0 {
                continue;
            }
            break;
        }
        if let Some((name, value)) = text.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            size = value.trim().parse().unwrap_or(0);
        }
    }
    if size > MAX_FRAME {
        return Err(std::io::Error::other("message too large"));
    }
    let mut body = vec![0; size];
    from.read_exact(&mut body).await?;
    Ok(Some(body))
}

impl Server {
    async fn start(kind: &'static Kind, root: PathBuf, found: Found) -> AppResult<Arc<Self>> {
        let args: Vec<String> = found.args.iter().map(|a| a.to_string()).collect();
        let script = cfg!(windows)
            && found
                .program
                .extension()
                .is_some_and(|e| !e.eq_ignore_ascii_case("exe"));
        let name = found.program.to_string_lossy().into_owned();
        let mut cmd = if script {
            let mut all = vec!["/C".to_string(), name.clone()];
            all.extend(args);
            shell::program("cmd", &all)
        } else {
            shell::program(&name, &args)
        };
        for name in shell::leaked_env() {
            cmd.env_remove(name);
        }
        let mut child = cmd
            .current_dir(&root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let missing = || AppError::internal("the language server has no pipes");
        let to = child.stdin.take().ok_or_else(missing)?;
        let mut from = BufReader::new(child.stdout.take().ok_or_else(missing)?);
        let server = Arc::new(Self {
            kind,
            pid: child.id(),
            to: tokio::sync::Mutex::new(to),
            pending: Mutex::default(),
            next: AtomicU64::new(1),
            heard: Mutex::default(),
            news: watch::Sender::new(0),
            ready: watch::Sender::new(false),
            gone: CancellationToken::new(),
            pull: false.into(),
            doc: tokio::sync::Mutex::new(None),
            version: AtomicI64::new(0),
            used: Mutex::new(Instant::now()),
            root,
        });
        let (weak, gone) = (Arc::downgrade(&server), server.gone.clone());
        tokio::spawn(async move {
            while let Ok(Some(body)) = frame(&mut from).await {
                let Some(server) = weak.upgrade() else { break };
                if let Ok(m) = serde_json::from_slice::<Value>(&body) {
                    server.hear(m);
                }
            }
            let _ = child.start_kill();
            let _ = child.wait().await;
            gone.cancel();
            if let Some(server) = weak.upgrade() {
                held(&server.pending).clear();
            }
        });
        server.greet().await?;
        Ok(server)
    }

    async fn greet(self: &Arc<Self>) -> AppResult<()> {
        let folder = json!({ "uri": uri(&self.root), "name": "project" });
        let options: Value = serde_json::from_str(self.kind.options).unwrap_or(Value::Null);
        let hello = json!({
            "processId": std::process::id(),
            "clientInfo": { "name": "ZOwnCode", "version": env!("CARGO_PKG_VERSION") },
            "rootUri": folder["uri"],
            "workspaceFolders": [folder],
            "initializationOptions": options,
            "capabilities": {
                "general": { "positionEncodings": ["utf-16"] },
                "window": { "workDoneProgress": true },
                "workspace": { "configuration": true, "workspaceFolders": true },
                "textDocument": {
                    "synchronization": { "didSave": true },
                    "publishDiagnostics": { "versionSupport": true },
                    "diagnostic": {},
                    "definition": { "linkSupport": true },
                    "references": {}
                },
                "experimental": { "serverStatusNotification": true }
            }
        });
        let answer = self.ask("initialize", hello, START).await?;
        self.pull.store(
            !answer["capabilities"]["diagnosticProvider"].is_null(),
            Ordering::Relaxed,
        );
        self.tell("initialized", json!({})).await?;
        if self.kind.id != "rust" {
            self.ready.send_replace(true);
        }
        Ok(())
    }

    async fn send(&self, message: Value) -> AppResult<()> {
        let body = serde_json::to_vec(&message)?;
        let mut to = self.to.lock().await;
        let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        frame.extend_from_slice(&body);
        to.write_all(&frame).await?;
        to.flush().await?;
        Ok(())
    }

    async fn tell(&self, method: &str, params: Value) -> AppResult<()> {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
            .await
    }

    async fn ask(&self, method: &str, params: Value, most: Duration) -> AppResult<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        held(&self.pending).insert(id, tx);
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await?;
        let gone = || AppError::internal(format!("{} checks stopped working", self.kind.name));
        let reply = tokio::select! {
            r = tokio::time::timeout(most, rx) => r,
            _ = self.gone.cancelled() => return Err(gone()),
        };
        match reply {
            Ok(Ok(Ok(v))) => Ok(v),
            Ok(Ok(Err((code, message)))) => Err(AppError::invalid(format!("{message} ({code})"))),
            Ok(Err(_)) => Err(gone()),
            Err(_) => {
                held(&self.pending).remove(&id);
                let _ = self.tell("$/cancelRequest", json!({ "id": id })).await;
                Err(AppError::invalid(format!(
                    "{} checks took too long",
                    self.kind.name
                )))
            }
        }
    }

    fn hear(self: &Arc<Self>, m: Value) {
        let method = m["method"].as_str();
        match (method, m.get("id")) {
            (Some(method), Some(id)) => {
                let result = match method {
                    "workspace/configuration" => {
                        let n = m["params"]["items"].as_array().map_or(0, Vec::len);
                        json!(vec![Value::Null; n])
                    }
                    "workspace/workspaceFolders" => {
                        json!([{ "uri": uri(&self.root), "name": "project" }])
                    }
                    _ => Value::Null,
                };
                let (server, answer) = (
                    self.clone(),
                    json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                );
                tokio::spawn(async move {
                    let _ = server.send(answer).await;
                });
            }
            (Some("textDocument/publishDiagnostics"), None) => {
                let p = &m["params"];
                let Some(uri) = p["uri"].as_str() else { return };
                let seen = {
                    let mut heard = held(&self.heard);
                    heard.seen += 1;
                    let seen = heard.seen;
                    heard.pushed.insert(
                        uri.to_string(),
                        (
                            seen,
                            p["version"].as_i64(),
                            p["diagnostics"].as_array().cloned().unwrap_or_default(),
                        ),
                    );
                    seen
                };
                self.news.send_replace(seen);
            }
            (Some("experimental/serverStatus"), None) => {
                if let Some(quiet) = m["params"]["quiescent"].as_bool() {
                    self.ready.send_replace(quiet);
                }
            }
            (None, Some(id)) => {
                if let Some(tx) = id.as_u64().and_then(|id| held(&self.pending).remove(&id)) {
                    let _ = tx.send(match m.get("error") {
                        Some(e) => Err((
                            e["code"].as_i64().unwrap_or(0),
                            e["message"].as_str().unwrap_or("error").to_string(),
                        )),
                        None => Ok(m["result"].clone()),
                    });
                }
            }
            _ => {}
        }
    }

    async fn check(&self, path: &Path, language: &str, before: Option<&str>) -> AppResult<Checks> {
        let text = std::fs::read_to_string(path)?;
        if text.len() > MAX_FILE {
            return Ok(Checks::default());
        }
        let mut doc = self.doc.lock().await;
        *held(&self.used) = Instant::now();
        let found = self.look(&mut doc, path, language, &text).await?;
        let mut checks = Checks {
            fresh: found,
            older: 0,
        };
        if let Some(before) = before.filter(|b| !checks.fresh.is_empty() && b.len() <= MAX_FILE) {
            let old = self.look(&mut doc, path, language, before).await?;
            self.show(&mut doc, path, language, &text).await?;
            checks.leave_out(&old);
        }
        *held(&self.used) = Instant::now();
        Ok(checks)
    }

    async fn places(
        &self,
        path: &Path,
        language: &str,
        text: &str,
        at: (u32, u32),
        uses: bool,
    ) -> AppResult<Vec<Spot>> {
        let mut doc = self.doc.lock().await;
        *held(&self.used) = Instant::now();
        self.show(&mut doc, path, language, text).await?;
        let mut ask = json!({
            "textDocument": { "uri": uri(path) },
            "position": { "line": at.0.saturating_sub(1), "character": at.1.saturating_sub(1) }
        });
        let method = if uses {
            ask["context"] = json!({ "includeDeclaration": true });
            "textDocument/references"
        } else {
            "textDocument/definition"
        };
        Ok(spots(&self.ask(method, ask, ANSWER).await?))
    }

    async fn show(
        &self,
        doc: &mut Option<PathBuf>,
        path: &Path,
        language: &str,
        text: &str,
    ) -> AppResult<i64> {
        let address = uri(path);
        let version = self.version.fetch_add(1, Ordering::Relaxed) + 1;
        if doc.as_deref() == Some(path) {
            self.tell(
                "textDocument/didChange",
                json!({
                    "textDocument": { "uri": address, "version": version },
                    "contentChanges": [{ "text": text }]
                }),
            )
            .await?;
            return Ok(version);
        }
        if let Some(old) = doc.take() {
            self.tell(
                "textDocument/didClose",
                json!({ "textDocument": { "uri": uri(&old) } }),
            )
            .await?;
        }
        self.tell(
            "textDocument/didOpen",
            json!({ "textDocument": {
                "uri": address, "languageId": language, "version": version, "text": text
            } }),
        )
        .await?;
        *doc = Some(path.to_path_buf());
        Ok(version)
    }

    async fn look(
        &self,
        doc: &mut Option<PathBuf>,
        path: &Path,
        language: &str,
        text: &str,
    ) -> AppResult<Vec<Problem>> {
        let before = held(&self.heard).seen;
        let version = self.show(doc, path, language, text).await?;
        if !self.pull.load(Ordering::Relaxed) {
            return Ok(errors(&self.pushed(path, version, before).await?));
        }
        let mut tries = 0;
        loop {
            let asked = self
                .ask(
                    "textDocument/diagnostic",
                    json!({ "textDocument": { "uri": uri(path) } }),
                    ANSWER,
                )
                .await;
            match asked {
                Ok(v) => {
                    return Ok(errors(v["items"].as_array().map_or(&[], Vec::as_slice)));
                }
                Err(e) if e.message.ends_with("(-32802)") && tries < 3 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn pushed(&self, path: &Path, version: i64, before: u64) -> AppResult<Vec<Value>> {
        let mut news = self.news.subscribe();
        let deadline = tokio::time::sleep(ANSWER);
        tokio::pin!(deadline);
        loop {
            news.borrow_and_update();
            let found = held(&self.heard)
                .pushed
                .iter()
                .find(|(u, (seen, v, _))| {
                    *seen > before && v.is_none_or(|v| v >= version) && same_file(u, path)
                })
                .map(|(_, (_, _, items))| items.clone());
            tokio::select! {
                _ = &mut deadline => {
                    return found.ok_or_else(|| {
                        AppError::invalid(format!("{} checks took too long", self.kind.name))
                    });
                }
                _ = self.gone.cancelled() => {
                    return Err(AppError::internal(format!("{} checks stopped working", self.kind.name)));
                }
                _ = news.changed() => {}
                _ = tokio::time::sleep(SETTLE), if found.is_some() => {
                    return Ok(found.unwrap_or_default());
                }
            }
        }
    }

    async fn touched(&self, paths: &[(PathBuf, u8)]) {
        let changes: Vec<Value> = paths
            .iter()
            .filter(|(p, _)| p.starts_with(&self.root))
            .map(|(p, how)| json!({ "uri": uri(p), "type": how }))
            .collect();
        if !changes.is_empty() {
            let _ = self
                .tell(
                    "workspace/didChangeWatchedFiles",
                    json!({ "changes": changes }),
                )
                .await;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    pub path: PathBuf,
    pub line: u32,
    pub column: u32,
}

fn spots(answer: &Value) -> Vec<Spot> {
    let one = |v: &Value| {
        let address = v["targetUri"].as_str().or(v["uri"].as_str())?;
        let range = [&v["targetSelectionRange"], &v["targetRange"], &v["range"]]
            .into_iter()
            .find(|r| r.is_object())?;
        let n = |k: &str| range["start"][k].as_u64().unwrap_or(0) as u32 + 1;
        Some(Spot {
            path: url::Url::parse(address).ok()?.to_file_path().ok()?,
            line: n("line"),
            column: n("character"),
        })
    };
    let mut out: Vec<Spot> = Vec::new();
    let list = answer
        .as_array()
        .map_or_else(|| std::slice::from_ref(answer), Vec::as_slice);
    for s in list.iter().filter_map(one) {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

fn errors(items: &[Value]) -> Vec<Problem> {
    let mut out: Vec<Problem> = items
        .iter()
        .filter(|d| d["severity"].as_u64().unwrap_or(1) == 1)
        .map(|d| {
            let at = &d["range"]["start"];
            let number = |k: &str| at[k].as_u64().unwrap_or(0) as u32 + 1;
            Problem {
                path: String::new(),
                line: number("line"),
                column: number("character"),
                message: d["message"]
                    .as_str()
                    .or_else(|| d["message"]["value"].as_str())
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
                code: match &d["code"] {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                },
            }
        })
        .collect();
    out.sort_by_key(|p| (p.line, p.column));
    out.dedup();
    out
}

#[derive(Debug, Default)]
pub struct Checks {
    pub fresh: Vec<Problem>,
    pub older: u32,
}

impl Checks {
    pub fn leave_out(&mut self, old: &[Problem]) {
        let mut known: Vec<&Problem> = old.iter().collect();
        self.fresh.retain(|p| {
            let same = known
                .iter()
                .position(|o| o.message == p.message && o.code == p.code);
            if let Some(i) = same {
                known.swap_remove(i);
                self.older += 1;
            }
            same.is_none()
        });
    }
}

pub enum Checked {
    Done(&'static str, Checks),
    Warming,
    Unavailable,
}

enum Slot {
    Starting(watch::Receiver<bool>),
    Up(Arc<Server>),
    Failed(u32),
}

type Waiting = (String, PathBuf, PathBuf);

#[derive(Default, Clone)]
pub struct Manager {
    slots: Arc<Mutex<HashMap<(PathBuf, &'static str), Slot>>>,
    janitor: Arc<std::sync::OnceLock<()>>,
    waiting: Arc<Mutex<HashMap<String, Vec<Waiting>>>>,
    offered: Arc<Mutex<HashSet<String>>>,
}

impl Manager {
    pub fn offers(&self, project: &Path, file: &Path) -> Option<&'static str> {
        let (kind, _) = kind_of(file)?;
        let root = root_of(kind, project, file);
        if let Some(Slot::Failed(n)) = held(&self.slots).get(&(root.clone(), kind.id))
            && *n >= TRIES
        {
            return None;
        }
        look_up(kind, &root, project).map(|_| kind.name)
    }

    fn server(
        &self,
        kind: &'static Kind,
        root: &Path,
        project: &Path,
    ) -> Option<watch::Receiver<bool>> {
        let key = (root.to_path_buf(), kind.id);
        let mut slots = held(&self.slots);
        let tries = match slots.get(&key) {
            Some(Slot::Starting(rx)) => return Some(rx.clone()),
            Some(Slot::Up(s)) if !s.gone.is_cancelled() => return Some(s.ready.subscribe()),
            Some(Slot::Up(_)) => 1,
            Some(Slot::Failed(n)) if *n >= TRIES => return None,
            Some(Slot::Failed(n)) => *n,
            None => 0,
        };
        let found = look_up(kind, root, project)?;
        let (tx, rx) = watch::channel(false);
        slots.insert(key.clone(), Slot::Starting(rx.clone()));
        drop(slots);
        let all = self.slots.clone();
        let root = root.to_path_buf();
        tokio::spawn(async move {
            let label = found.program.display().to_string();
            match Server::start(kind, root, found).await {
                Ok(server) => {
                    log::info!("{} checks started with {label}", kind.name);
                    let mut ready = server.ready.subscribe();
                    held(&all).insert(key, Slot::Up(server));
                    let _ = tokio::time::timeout(SETUP, ready.wait_for(|r| *r)).await;
                    tx.send_replace(true);
                }
                Err(e) => {
                    log::info!("{} checks are not available: {}", kind.name, e.message);
                    held(&all).insert(key, Slot::Failed(tries + 1));
                }
            }
        });
        self.tidy();
        Some(rx)
    }

    fn tidy(&self) {
        let slots = Arc::downgrade(&self.slots);
        self.janitor.get_or_init(|| {
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(Duration::from_secs(60)).await;
                    let Some(slots) = slots.upgrade() else { return };
                    held(&slots).retain(|_, s| match s {
                        Slot::Up(s) => {
                            let most = if s.kind.watches { IDLE } else { IDLE_UNWATCHED };
                            held(&s.used).elapsed() < most && !s.gone.is_cancelled()
                        }
                        _ => true,
                    });
                }
            });
        });
    }

    pub async fn check(
        &self,
        project: &Path,
        file: &Path,
        before: Option<&str>,
        patient: bool,
    ) -> Checked {
        let Some((kind, language)) = kind_of(file) else {
            return Checked::Unavailable;
        };
        let root = root_of(kind, project, file);
        let Some(mut ready) = self.server(kind, &root, project) else {
            return Checked::Unavailable;
        };
        if !*ready.borrow_and_update() {
            if !patient {
                return if ready.has_changed().is_err() {
                    Checked::Unavailable
                } else {
                    Checked::Warming
                };
            }
            match tokio::time::timeout(WARM, ready.wait_for(|r| *r)).await {
                Ok(Ok(_)) => {}
                Ok(Err(_)) => return Checked::Unavailable,
                Err(_) => return Checked::Warming,
            }
        }
        let server = match held(&self.slots).get(&(root, kind.id)) {
            Some(Slot::Up(s)) => s.clone(),
            _ => return Checked::Unavailable,
        };
        match server.check(file, language, before).await {
            Ok(checks) => Checked::Done(kind.name, checks),
            Err(e) => {
                log::info!("no check for {}: {}", file.display(), e.message);
                Checked::Unavailable
            }
        }
    }

    pub async fn places(
        &self,
        project: &Path,
        file: &Path,
        text: &str,
        at: (u32, u32),
        uses: bool,
    ) -> Option<(&'static str, Vec<Spot>)> {
        let (kind, language) = kind_of(file)?;
        if text.len() > MAX_FILE {
            return None;
        }
        let root = root_of(kind, project, file);
        let mut ready = self.server(kind, &root, project)?;
        if !*ready.borrow_and_update() {
            tokio::time::timeout(WARM, ready.wait_for(|r| *r))
                .await
                .ok()?
                .ok()?;
        }
        let server = match held(&self.slots).get(&(root, kind.id)) {
            Some(Slot::Up(s)) => s.clone(),
            _ => return None,
        };
        match server.places(file, language, text, at, uses).await {
            Ok(list) => Some((kind.name, list)),
            Err(e) => {
                log::info!("no jump for {}: {}", file.display(), e.message);
                None
            }
        }
    }

    pub async fn touched(&self, paths: &[(PathBuf, u8)]) {
        let up: Vec<Arc<Server>> = held(&self.slots)
            .values()
            .filter_map(|s| match s {
                Slot::Up(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        for server in up {
            server.touched(paths).await;
        }
    }

    pub fn stop(&self, project: Option<&Path>) {
        held(&self.slots).retain(|(root, _), _| project.is_some_and(|p| !root.starts_with(p)));
    }

    pub fn remember(&self, chat: &str, call: &str, project: &Path, file: &Path) {
        let mut waiting = held(&self.waiting);
        let list = waiting.entry(chat.to_string()).or_default();
        list.retain(|(_, _, f)| f != file);
        list.push((call.to_string(), project.to_path_buf(), file.to_path_buf()));
    }

    pub fn remembered(&self, chat: &str) -> Vec<(String, PathBuf, PathBuf)> {
        let mut waiting = held(&self.waiting);
        let Some(list) = waiting.get_mut(chat) else {
            return Vec::new();
        };
        let slots = held(&self.slots);
        let (now, later) = list.drain(..).partition(|(_, project, file)| {
            kind_of(file).is_none_or(|(kind, _)| {
                match slots.get(&(root_of(kind, project, file), kind.id)) {
                    Some(Slot::Starting(_)) => false,
                    Some(Slot::Up(s)) => *s.ready.borrow(),
                    _ => true,
                }
            })
        });
        *list = later;
        if list.is_empty() {
            waiting.remove(chat);
        }
        now
    }

    pub fn first_offer(&self, project_id: &str) -> bool {
        held(&self.offered).insert(project_id.to_string())
    }

    pub fn forget_offers(&self) {
        held(&self.offered).clear();
    }

    pub fn stop_unwatched(&self) {
        held(&self.slots).retain(|_, s| !matches!(s, Slot::Up(s) if !s.kind.watches));
    }
}

pub fn syntax(path: &Path, text: &str) -> Vec<Problem> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let one = |line: usize, column: usize, message: String| {
        vec![Problem {
            path: String::new(),
            line: line.max(1) as u32,
            column: column.max(1) as u32,
            message,
            code: None,
        }]
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    match ext {
        "json" if !commented_json(path, &name) && !text.trim().is_empty() => {
            match serde_json::from_str::<serde::de::IgnoredAny>(text) {
                Err(e) => {
                    let message = e.to_string();
                    let message = message.split(" at line ").next().unwrap_or(&message);
                    one(e.line(), e.column(), message.to_string())
                }
                Ok(_) => Vec::new(),
            }
        }
        "toml" => match toml::from_str::<toml::Table>(text) {
            Err(e) => {
                let at = e.span().map_or(0, |s| s.start.min(text.len()));
                let before = &text[..text.floor_char_boundary(at)];
                let line = before.matches('\n').count() + 1;
                let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
                one(line, column, e.message().to_string())
            }
            Ok(_) => Vec::new(),
        },
        "yaml" | "yml" if !text.contains("{{") && !text.contains("{%") => {
            for doc in serde_yaml_ng::Deserializer::from_str(text) {
                if let Err(e) = serde::de::IgnoredAny::deserialize(doc) {
                    let at = e.location();
                    let message = e.to_string();
                    let message = message.split(" at line ").next().unwrap_or(&message);
                    return one(
                        at.as_ref().map_or(1, |l| l.line()),
                        at.as_ref().map_or(1, |l| l.column()),
                        message.to_string(),
                    );
                }
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn commented_json(path: &Path, name: &str) -> bool {
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    name.starts_with("tsconfig")
        || name.starts_with("jsconfig")
        || name.starts_with('.')
        || matches!(folder, ".vscode" | ".devcontainer" | ".zed")
        || matches!(
            name,
            "biome.json" | "deno.json" | "turbo.json" | "wrangler.json" | "api-extractor.json"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn place(files: &[(&str, &str)]) -> Place {
        let dir = std::env::temp_dir().join(format!("zown-lsp-{}", crate::util::new_id()));
        for (name, text) in files {
            let path = dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        Place(dunce::canonicalize(dir).unwrap())
    }

    #[test]
    fn plain_files_are_checked_without_a_server() {
        let at = |name: &str, text: &str| {
            syntax(Path::new(name), text)
                .first()
                .map(|p| (p.line, p.column))
        };
        assert_eq!(at("package.json", "{\n  \"a\": 1,\n}"), Some((3, 1)));
        assert_eq!(at("package.json", "{\"a\": [1, 2]}"), None);
        assert_eq!(at("tsconfig.json", "{ // ok\n}"), None);
        assert_eq!(at("Cargo.toml", "[a]\nb = \nc = 1"), Some((2, 5)));
        assert_eq!(at("Cargo.toml", "[a]\nb = 1"), None);
        assert!(at("ci.yml", "a: 1\nb: [1, 2\nc: 3\n").is_some());
        assert_eq!(at("ci.yml", "a: 1\n---\nb: 2\n"), None);
        assert_eq!(at("chart.yaml", "a: {{ .Values.x }}\n"), None);
    }

    #[test]
    fn finds_the_right_folder_and_program() {
        let p = place(&[
            ("Cargo.toml", "[workspace]"),
            ("crates/a/Cargo.toml", "[package]"),
            ("crates/a/src/lib.rs", ""),
            ("web/tsconfig.json", "{}"),
            ("web/src/a.ts", ""),
            (
                "web/node_modules/typescript/package.json",
                r#"{"version":"5.9.2"}"#,
            ),
            ("web/node_modules/.bin/tsc", ""),
        ]);
        let (rust, _) = kind_of(Path::new("x.rs")).unwrap();
        assert_eq!(root_of(rust, &p.0, &p.0.join("crates/a/src/lib.rs")), p.0);
        let (ts, language) = kind_of(Path::new("x.TSX")).unwrap();
        assert_eq!(language, "typescriptreact");
        let web = root_of(ts, &p.0, &p.0.join("web/src/a.ts"));
        assert_eq!(web, p.0.join("web"));
        assert!(!speaks_lsp(&web, &p.0));
        std::fs::write(
            p.0.join("web/node_modules/typescript/package.json"),
            r#"{"version":"7.0.2"}"#,
        )
        .unwrap();
        assert!(speaks_lsp(&web, &p.0));
        assert!(kind_of(Path::new("notes.md")).is_none());
    }

    #[cfg(unix)]
    async fn with_stand_in(push: bool) {
        use std::os::unix::fs::PermissionsExt;
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mock_lsp.py");
        let flag = if push { " --push" } else { "" };
        let p = place(&[
            ("pyproject.toml", ""),
            ("a.py", "fine\n"),
            ("b.py", "x = BAD\nok\ny = BAD\n"),
            (
                ".venv/bin/basedpyright-langserver",
                &format!("#!/bin/sh\nexec python3 -I '{script}'{flag}\n"),
            ),
        ]);
        let bin = p.0.join(".venv/bin/basedpyright-langserver");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let m = Manager::default();
        assert_eq!(m.offers(&p.0, &p.0.join("a.py")), Some("Python"));
        let check = async |name: &str| match m.check(&p.0, &p.0.join(name), None, true).await {
            Checked::Done(_, c) => c.fresh.iter().map(|p| (p.line, p.column)).collect(),
            Checked::Warming => vec![(0, 1)],
            Checked::Unavailable => vec![(0, 2)],
        };
        assert_eq!(check("b.py").await, vec![(1, 5), (3, 5)]);
        assert_eq!(check("a.py").await, vec![]);
        std::fs::write(p.0.join("a.py"), "BAD").unwrap();
        assert_eq!(check("a.py").await, vec![(1, 1)]);
        std::fs::write(p.0.join("a.py"), "\nBAD\nBAD").unwrap();
        match m.check(&p.0, &p.0.join("a.py"), Some("BAD"), true).await {
            Checked::Done(name, c) => {
                assert_eq!((name, c.older, c.fresh.len()), ("Python", 1, 1));
                assert_eq!(c.fresh[0].line, 3);
            }
            _ => panic!("no check"),
        }
        m.stop(Some(&p.0));
        assert!(held(&m.slots).is_empty());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn asks_a_server_for_errors() {
        with_stand_in(false).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn waits_for_errors_a_server_sends_by_itself() {
        with_stand_in(true).await;
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_broken_server_is_given_up() {
        use std::os::unix::fs::PermissionsExt;
        let p = place(&[
            ("go.mod", ""),
            ("a.go", ""),
            (".venv/bin/gopls", "#!/bin/sh\nexit 1\n"),
        ]);
        let bin = p.0.join(".venv/bin/gopls");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let m = Manager::default();
        let file = p.0.join("a.go");
        for _ in 0..TRIES {
            assert!(matches!(
                m.check(&p.0, &file, None, true).await,
                Checked::Unavailable
            ));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(m.offers(&p.0, &file), None);
    }
}
