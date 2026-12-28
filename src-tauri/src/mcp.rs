use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex as Lock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, ContentBlock,
    Implementation, ProtocolVersion, ResourceContents,
};
use rmcp::service::{
    ClientInitializeError, ClientLifecycleMode, NotificationContext, RunningService, ServiceError,
    serve_client_with_lifecycle,
};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::auth::{AuthClient, AuthError};
use rmcp::transport::streamable_http_client::{
    AuthRequiredError, HttpStatusError, InsufficientScopeError,
    StreamableHttpClientTransportConfig, StreamableHttpError,
};
use rmcp::{ClientHandler, RoleClient};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, broadcast};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::error::{AppError, AppResult, ErrorKind};
use crate::providers::claude_code as cc;
use crate::secrets::Secrets;

pub mod access;
pub mod share;
pub mod track;

pub const SETTING: &str = "mcp.servers";
pub const ALL: &str = "";
const START_LIMIT: Duration = Duration::from_secs(40);
const LIST_LIMIT: Duration = Duration::from_secs(30);
const CALL_LIMIT: Duration = Duration::from_secs(600);
const LIST_AGAIN: Duration = Duration::from_secs(30);
const RETRY_AFTER: Duration = Duration::from_secs(60);
const PAGES: usize = 20;
const LOOKED_AT: usize = 200;

static CHANGES: LazyLock<broadcast::Sender<String>> = LazyLock::new(|| broadcast::channel(64).0);

pub fn changes() -> broadcast::Receiver<String> {
    CHANGES.subscribe()
}

pub fn changed(id: &str) {
    let _ = CHANGES.send(id.to_string());
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, PartialEq)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, TS, PartialEq)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub name: String,
    pub description: String,
    #[ts(type = "Record<string, unknown>")]
    pub input_schema: Value,
}

pub fn split_command(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => {
                quote = Some(c);
                has = true;
            }
            (None, '\\')
                if chars
                    .peek()
                    .is_some_and(|n| n.is_whitespace() || *n == '"' || *n == '\'') =>
            {
                cur.push(chars.next().unwrap_or_default());
                has = true;
            }
            (None, c) if c.is_whitespace() => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (_, c) => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

pub fn tool_name(server: &str, tool: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect()
    };
    let full = format!("mcp__{}__{}", clean(server).to_lowercase(), clean(tool));
    full.chars().take(64).collect()
}

pub fn free_name(wanted: String, taken: impl Fn(&str) -> bool) -> String {
    if !taken(&wanted) {
        return wanted;
    }
    let short: String = wanted.chars().take(60).collect();
    (2..)
        .map(|n| format!("{short}_{n}"))
        .find(|n| !taken(n))
        .unwrap_or(wanted)
}

struct Listener {
    info: ClientConfig,
    id: String,
    changed: Arc<AtomicBool>,
}

impl ClientHandler for Listener {
    fn get_info(&self) -> ClientConfig {
        self.info.clone()
    }

    fn on_tool_list_changed(
        &self,
        _: NotificationContext<RoleClient>,
    ) -> impl Future<Output = ()> + Send + '_ {
        self.changed.store(true, Ordering::SeqCst);
        changed(&self.id);
        std::future::ready(())
    }
}

fn listener(server: &McpServer, changed: &Arc<AtomicBool>) -> Listener {
    Listener {
        id: server.id.clone(),
        info: ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new("ZOwnCode", env!("CARGO_PKG_VERSION")),
        ),
        changed: changed.clone(),
    }
}

type Service = RunningService<RoleClient, Listener>;

pub struct Client {
    id: String,
    name: String,
    service: Service,
    child: Lock<Option<Child>>,
    said: Said,
    changed: Arc<AtomicBool>,
    tools: Lock<Listed>,
    made_of: Vec<(PathBuf, SystemTime)>,
    since: SystemTime,
}

struct Listed {
    tools: Arc<Vec<McpTool>>,
    raw: Arc<Vec<Value>>,
    at: Instant,
}

type Said = Arc<Lock<VecDeque<String>>>;

fn last_words(said: &Said) -> String {
    let lines = said.lock().unwrap_or_else(PoisonError::into_inner);
    let text = lines
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        String::new()
    } else {
        format!(" It said:\n{text}")
    }
}

impl Client {
    async fn start(server: &McpServer, secrets: &Arc<Secrets>) -> AppResult<Client> {
        match &server.url {
            Some(url) => Self::over_http(server, url, secrets).await,
            None => match Self::over_stdio(server, true).await {
                Err((e, true)) => Self::over_stdio(server, false).await.map_err(|_| e),
                other => other.map_err(|(e, _)| e),
            },
        }
    }

    async fn over_stdio(server: &McpServer, usual: bool) -> Result<Client, (AppError, bool)> {
        let said = Said::default();
        let (mut child, program) = spawn(server, &said).map_err(|e| (e, false))?;
        let (Some(stdout), Some(stdin)) = (child.stdout.take(), child.stdin.take()) else {
            return Err((
                AppError::internal("The server has no input or output."),
                false,
            ));
        };
        let changed = Arc::<AtomicBool>::default();
        let mode = if usual {
            ClientLifecycleMode::Initialize
        } else {
            ClientLifecycleMode::Discover {
                preferred_versions: vec![ProtocolVersion::LATEST],
            }
        };
        let start = serve_client_with_lifecycle(listener(server, &changed), (stdout, stdin), mode);
        let service = match tokio::time::timeout(START_LIMIT, start).await {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                let _ = tokio::time::timeout(Duration::from_millis(300), child.wait()).await;
                let answered = matches!(
                    e,
                    ClientInitializeError::JsonRpcError(_)
                        | ClientInitializeError::NoCompatibleProtocolVersion { .. }
                );
                let text = match &e {
                    ClientInitializeError::JsonRpcError(d) => {
                        format!("{} refused to connect: {}", server.name, d.message)
                    }
                    ClientInitializeError::ConnectionClosed(_) => {
                        format!("{program} stopped right away.{}", last_words(&said))
                    }
                    _ => format!(
                        "{program} didn't answer like an MCP server.{}",
                        last_words(&said)
                    ),
                };
                return Err((AppError::invalid(text), answered));
            }
            Err(_) => {
                return Err((
                    AppError::network(format!(
                        "{program} didn't answer within {} seconds.{}",
                        START_LIMIT.as_secs(),
                        last_words(&said)
                    )),
                    false,
                ));
            }
        };
        Self::ready(server, service, Some(child), said, changed)
            .await
            .map_err(|e| (e, false))
    }

    async fn over_http(server: &McpServer, url: &str, secrets: &Arc<Secrets>) -> AppResult<Client> {
        let url = access::address(url)?;
        let access = access::Access::load(secrets, &server.id);
        let own_key = access.bearer().is_some() || access.has("authorization");
        let mut config = StreamableHttpClientTransportConfig::with_uri(url.as_str())
            .custom_headers(access.plain_headers()?);
        if let Some(token) = access.bearer() {
            config = config.auth_header(token);
        }
        let http = access::http()?;
        let changed = Arc::<AtomicBool>::default();
        let mode = ClientLifecycleMode::Auto {
            preferred_versions: vec![ProtocolVersion::LATEST],
            legacy_version: Some(ProtocolVersion::LATEST_WITH_INITIALIZE),
        };
        let start = async {
            if own_key {
                let transport = StreamableHttpClientTransport::with_client(http, config);
                Ok(serve_client_with_lifecycle(listener(server, &changed), transport, mode).await)
            } else {
                let manager = access::manager(server, &url, secrets).await?;
                let transport = StreamableHttpClientTransport::with_client(
                    AuthClient::new(http, manager),
                    config,
                );
                Ok::<_, AppError>(
                    serve_client_with_lifecycle(listener(server, &changed), transport, mode).await,
                )
            }
        };
        let service = match tokio::time::timeout(START_LIMIT, start).await {
            Ok(result) => result?.map_err(|e| {
                if e.is_authorization_required() {
                    needs_sign_in(&server.name, own_key)
                } else {
                    explain(&server.name, &e)
                }
            })?,
            Err(_) => {
                return Err(AppError::network(format!(
                    "{} didn't answer within {} seconds.",
                    server.name,
                    START_LIMIT.as_secs()
                )));
            }
        };
        Self::ready(server, service, None, Said::default(), changed).await
    }

    async fn ready(
        server: &McpServer,
        service: Service,
        child: Option<Child>,
        said: Said,
        changed: Arc<AtomicBool>,
    ) -> AppResult<Client> {
        let client = Client {
            id: server.id.clone(),
            name: server.name.clone(),
            service,
            child: Lock::new(child),
            said,
            changed,
            tools: Lock::new(Listed {
                tools: Arc::default(),
                raw: Arc::default(),
                at: Instant::now(),
            }),
            made_of: sources(server),
            since: SystemTime::now(),
        };
        client.list().await?;
        Ok(client)
    }

    pub fn tools(&self) -> Arc<Vec<McpTool>> {
        self.tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .tools
            .clone()
    }

    pub fn raw_tools(&self) -> Arc<Vec<Value>> {
        self.tools
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .raw
            .clone()
    }

    pub fn instructions(&self) -> Option<String> {
        self.service.peer_info()?.instructions.clone()
    }

    fn gone(&self) -> bool {
        self.service.is_closed()
            || self.service.peer().is_transport_closed()
            || self
                .made_of
                .iter()
                .any(|(p, at)| modified(p).is_some_and(|now| now != *at))
    }

    fn list_is_old(&self) -> bool {
        self.changed.load(Ordering::SeqCst)
            || self
                .tools
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .at
                .elapsed()
                > LIST_AGAIN
    }

    async fn list(&self) -> AppResult<()> {
        self.changed.store(false, Ordering::SeqCst);
        let offers_tools = self
            .service
            .peer_info()
            .is_none_or(|i| i.capabilities.tools.is_some());
        let found = if offers_tools {
            tokio::time::timeout(
                LIST_LIMIT,
                self.service.list_all_tools_with_max_pages(PAGES),
            )
            .await
            .map_err(|_| {
                AppError::network(format!("{} didn't list its tools in time.", self.name))
            })?
            .map_err(|e| self.failed(&e))?
            .items
        } else {
            Vec::new()
        };
        let raw: Vec<Value> = found
            .iter()
            .filter_map(|t| serde_json::to_value(t).ok())
            .collect();
        let before = self.raw_tools();
        let tools = found
            .into_iter()
            .map(|t| McpTool {
                name: t.name.into_owned(),
                description: t
                    .description
                    .or(t.title.map(Into::into))
                    .unwrap_or_default()
                    .into_owned(),
                input_schema: Value::Object((*t.input_schema).clone()),
            })
            .collect();
        let version = self
            .service
            .peer_info()
            .and_then(|i| Some(i.server_info.as_ref()?.version.clone()));
        track::listed(&self.id, &raw, version);
        let differs = !before.is_empty() && *before != raw;
        *self.tools.lock().unwrap_or_else(PoisonError::into_inner) = Listed {
            tools: Arc::new(tools),
            raw: Arc::new(raw),
            at: Instant::now(),
        };
        if differs {
            changed(&self.id);
        }
        Ok(())
    }

    fn failed(&self, e: &ServiceError) -> AppError {
        match e {
            ServiceError::McpError(d) => AppError::invalid(d.message.to_string()),
            ServiceError::TransportClosed => {
                AppError::internal(format!("{} stopped.{}", self.name, last_words(&self.said)))
            }
            ServiceError::Cancelled { .. } => AppError::new(ErrorKind::Cancelled, "Stopped"),
            ServiceError::InputRequiredRoundsExceeded { .. } => AppError::invalid(format!(
                "{} asked for input that ZOwnCode can't give it.",
                self.name
            )),
            other => explain(&self.name, other),
        }
    }

    async fn ask(
        &self,
        tool: &str,
        args: Value,
        cancel: &CancellationToken,
    ) -> AppResult<CallToolResult> {
        track::used(&self.id, tool);
        let mut params = CallToolRequestParams::new(tool.to_string());
        if let Value::Object(map) = args {
            params = params.with_arguments(map);
        }
        tokio::select! {
            r = tokio::time::timeout(CALL_LIMIT, self.service.call_tool(params)) => r
                .map_err(|_| AppError::invalid(format!(
                    "{tool} didn't finish within {} minutes.", CALL_LIMIT.as_secs() / 60
                )))?
                .map_err(|e| self.failed(&e)),
            _ = cancel.cancelled() => Err(AppError::new(ErrorKind::Cancelled, "Stopped")),
        }
    }

    pub async fn call_raw(
        &self,
        tool: &str,
        args: Value,
        cancel: &CancellationToken,
    ) -> AppResult<Value> {
        Ok(serde_json::to_value(self.ask(tool, args, cancel).await?)?)
    }

    pub async fn call(
        &self,
        tool: &str,
        args: Value,
        cancel: &CancellationToken,
    ) -> AppResult<(String, bool)> {
        let result = self.ask(tool, args, cancel).await?;
        let mut out: Vec<String> = result.content.iter().map(plain).collect();
        out.retain(|t| !t.is_empty());
        if out.is_empty()
            && let Some(s) = &result.structured_content
        {
            out.push(s.to_string());
        }
        Ok((out.join("\n"), result.is_error.unwrap_or(false)))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        if let Some(mut child) = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = child.start_kill();
        }
    }
}

fn plain(block: &ContentBlock) -> String {
    match block {
        ContentBlock::Text(t) => t.text.clone(),
        ContentBlock::Image(_) => "[image]".into(),
        ContentBlock::Audio(_) => "[audio]".into(),
        ContentBlock::ResourceLink(r) => format!("{} ({})", r.name, r.uri),
        ContentBlock::Resource(r) => match &r.resource {
            ResourceContents::TextResourceContents { text, .. } => text.clone(),
            ResourceContents::BlobResourceContents { uri, .. } => format!("[file {uri}]"),
            _ => "[resource]".into(),
        },
        _ => String::new(),
    }
}

fn modified(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn sources(server: &McpServer) -> Vec<(PathBuf, SystemTime)> {
    if server.url.is_some() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = Vec::new();
    for word in split_command(&server.command) {
        let path = PathBuf::from(&word);
        if !path.is_absolute() || !path.is_file() {
            continue;
        }
        let beside = path
            .extension()
            .and_then(|kind| {
                let dir = std::fs::read_dir(path.parent()?).ok()?;
                Some(
                    dir.filter_map(Result::ok)
                        .take(LOOKED_AT)
                        .map(|e| e.path())
                        .filter(|p| p.extension() == Some(kind) && p.is_file())
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        files.push(path);
        files.extend(beside);
    }
    files.sort();
    files.dedup();
    files
        .into_iter()
        .filter_map(|p| modified(&p).map(|at| (p, at)))
        .collect()
}

fn needs_sign_in(name: &str, own_key: bool) -> AppError {
    AppError::new(
        ErrorKind::Auth,
        if own_key {
            format!("{name} didn't accept the access key.")
        } else {
            format!("{name} needs you to sign in.")
        },
    )
}

fn refused(name: &str, status: u16) -> AppError {
    match status {
        404 | 405 => AppError::invalid(format!(
            "There is no MCP server at this address (HTTP {status})."
        )),
        401 | 403 => AppError::new(
            ErrorKind::Auth,
            format!("{name} refused access (HTTP {status})."),
        ),
        _ => AppError::network(format!("{name} answered with HTTP {status}.")),
    }
}

fn explain(name: &str, e: &(dyn std::error::Error + 'static)) -> AppError {
    match e.downcast_ref() {
        Some(ClientInitializeError::LegacyFallbackFailed { fallback, .. }) => {
            return explain(name, fallback.as_ref());
        }
        Some(ClientInitializeError::TransportError { error, .. }) => {
            return explain(name, error.error.as_ref());
        }
        _ => {}
    }
    let mut at = Some(e);
    let mut last = e.to_string();
    while let Some(cause) = at {
        if cause.is::<AuthRequiredError>()
            || cause.is::<InsufficientScopeError>()
            || matches!(
                cause.downcast_ref::<AuthError>(),
                Some(AuthError::AuthorizationRequired | AuthError::TokenRefreshRejected(_))
            )
        {
            return needs_sign_in(name, false);
        }
        if let Some(h) = cause.downcast_ref::<HttpStatusError>() {
            return refused(name, h.status);
        }
        if let Some(StreamableHttpError::UnexpectedServerResponse(text)) =
            cause.downcast_ref::<StreamableHttpError<reqwest::Error>>()
            && let Some(status) = text
                .strip_prefix("HTTP ")
                .and_then(|t| t.get(..3))
                .and_then(|t| t.parse().ok())
        {
            return refused(name, status);
        }
        last = cause.to_string();
        at = cause.source();
    }
    let last: String = last.chars().take(300).collect();
    AppError::network(format!("Couldn't reach {name}: {last}"))
}

fn spawn(server: &McpServer, said: &Said) -> AppResult<(Child, String)> {
    let parts = split_command(&server.command);
    let (program, args) = parts
        .split_first()
        .ok_or_else(|| AppError::invalid("The server's command is empty."))?;
    let found = cc::locate_bin("", program, &[]);
    let mut cmd = match &found {
        Some(path) => {
            let mut c = Command::new(path);
            c.args(args);
            c
        }
        None if cfg!(windows) => {
            let mut c = Command::new("cmd");
            c.arg("/C").arg(program).args(args);
            c
        }
        None => {
            let mut c = Command::new(program);
            c.args(args);
            c
        }
    };
    if let Ok(path) = std::env::join_paths(cc::path_dirs(&[])) {
        cmd.env("PATH", path);
    }
    cmd.envs(&server.env)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().map_err(|e| {
        AppError::invalid(if e.kind() == std::io::ErrorKind::NotFound {
            format!("{program} isn't installed, or it isn't on the PATH.")
        } else {
            format!("Couldn't start {program}: {e}")
        })
    })?;
    if let Some(stderr) = child.stderr.take() {
        let name = server.name.clone();
        let said = said.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                log::debug!("mcp {name}: {l}");
                let mut kept = said.lock().unwrap_or_else(PoisonError::into_inner);
                if kept.len() >= 6 {
                    kept.pop_front();
                }
                kept.push_back(l.chars().take(300).collect());
            }
        });
    }
    Ok((child, program.clone()))
}

enum Slot {
    Empty,
    Ready(McpServer, Arc<Client>),
    Failed(McpServer, Instant, AppError),
}

pub enum State {
    Empty,
    Starting,
    Ready(SystemTime),
    Failed(AppError),
}

pub struct Manager {
    secrets: Arc<Secrets>,
    slots: Lock<HashMap<String, Arc<Mutex<Slot>>>>,
    signing_in: Lock<Option<CancellationToken>>,
}

impl Manager {
    pub fn new(secrets: Arc<Secrets>) -> Self {
        Self {
            secrets,
            slots: Lock::default(),
            signing_in: Lock::default(),
        }
    }

    fn slot(&self, id: &str) -> Arc<Mutex<Slot>> {
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(Slot::Empty)))
            .clone()
    }

    pub async fn client(&self, server: &McpServer) -> AppResult<Arc<Client>> {
        let slot = self.slot(&server.id);
        let secrets = self.secrets.clone();
        let server = server.clone();
        let work = tokio::spawn(async move {
            let mut slot = slot.lock().await;
            match &*slot {
                Slot::Ready(cfg, c) if *cfg == server && !c.gone() => {
                    if !c.list_is_old() || c.list().await.is_ok() {
                        return Ok(c.clone());
                    }
                }
                Slot::Failed(cfg, at, e) if *cfg == server && at.elapsed() < RETRY_AFTER => {
                    return Err(e.clone());
                }
                _ => {}
            }
            match Client::start(&server, &secrets).await {
                Ok(client) => {
                    let client = Arc::new(client);
                    let id = server.id.clone();
                    let known = !matches!(*slot, Slot::Empty);
                    *slot = Slot::Ready(server, client.clone());
                    if known {
                        changed(&id);
                    }
                    Ok(client)
                }
                Err(e) => {
                    track::news();
                    *slot = Slot::Failed(server, Instant::now(), e.clone());
                    Err(e)
                }
            }
        });
        work.await
            .unwrap_or_else(|e| Err(AppError::internal(e.to_string())))
    }

    pub fn state(&self, server: &McpServer) -> State {
        let slot = self.slot(&server.id);
        let Ok(slot) = slot.try_lock() else {
            return State::Starting;
        };
        match &*slot {
            Slot::Ready(cfg, c) if cfg == server && !c.gone() => State::Ready(c.since),
            Slot::Failed(cfg, _, e) if cfg == server => State::Failed(e.clone()),
            _ => State::Empty,
        }
    }

    pub fn drop_server(&self, id: &str) {
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
    }

    pub fn stop(&self) {
        self.cancel_sign_in();
        self.slots
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    pub fn cancel_sign_in(&self) {
        if let Some(c) = self
            .signing_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            c.cancel();
        }
    }

    pub async fn sign_in(
        &self,
        server: &McpServer,
        open: impl FnOnce(&str) -> AppResult<()>,
    ) -> AppResult<()> {
        self.cancel_sign_in();
        let cancel = CancellationToken::new();
        *self
            .signing_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(cancel.clone());
        self.drop_server(&server.id);
        access::sign_in(server, &self.secrets, open, &cancel).await
    }

    #[cfg(test)]
    fn secrets(&self) -> &Arc<Secrets> {
        &self.secrets
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn splits_command_lines() {
        assert_eq!(
            split_command("npx -y @mcp/server-github"),
            vec!["npx", "-y", "@mcp/server-github"]
        );
        assert_eq!(
            split_command(r#"python3 "my server.py" --flag 'a b'"#),
            vec!["python3", "my server.py", "--flag", "a b"]
        );
        assert_eq!(split_command("  "), Vec::<String>::new());
    }

    struct Folder(std::path::PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn manager() -> (Manager, Folder) {
        let dir = std::env::temp_dir().join(crate::util::new_id());
        std::fs::create_dir_all(&dir).unwrap();
        (
            Manager::new(Arc::new(Secrets::in_file(dir.clone()))),
            Folder(dir),
        )
    }

    struct Remote(std::process::Child, u16);

    impl Drop for Remote {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Remote {
        fn start() -> Option<Self> {
            use std::io::BufRead;
            let python = if cfg!(windows) { "python" } else { "python3" };
            let mut child = std::process::Command::new(python)
                .arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/mcp_http.py"
                ))
                .arg("0")
                .stdout(std::process::Stdio::piped())
                .spawn()
                .ok()?;
            let mut line = String::new();
            std::io::BufReader::new(child.stdout.take()?)
                .read_line(&mut line)
                .ok()?;
            let port = line.trim().parse().ok()?;
            Some(Self(child, port))
        }

        fn server(&self, kind: &str) -> McpServer {
            McpServer {
                id: kind.into(),
                name: kind.into(),
                command: String::new(),
                env: HashMap::new(),
                url: Some(format!("http://127.0.0.1:{}/{kind}/mcp", self.1)),
                client_id: None,
                enabled: true,
            }
        }

        async fn count(&self, what: &str) -> u64 {
            let v: Value = reqwest::get(format!("http://127.0.0.1:{}/count", self.1))
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            v[what].as_u64().unwrap()
        }
    }

    async fn adds(client: &Client) {
        let none = CancellationToken::new();
        assert_eq!(
            client
                .call("add", json!({"a": 2, "b": 3}), &none)
                .await
                .unwrap(),
            ("5".into(), false)
        );
    }

    fn browser(page: &str) -> AppResult<()> {
        let page = page.to_string();
        tokio::spawn(async move { reqwest::get(page).await.unwrap().text().await });
        Ok(())
    }

    #[tokio::test]
    async fn reaches_new_and_old_remote_servers() {
        let Some(remote) = Remote::start() else {
            return;
        };
        let (mgr, _dir) = manager();
        for kind in ["new", "old"] {
            let client = mgr.client(&remote.server(kind)).await.unwrap();
            assert_eq!(client.tools().len(), 2, "{kind}");
            adds(&client).await;
            assert_eq!(
                client
                    .call("fail", json!({}), &CancellationToken::new())
                    .await
                    .unwrap(),
                ("it broke".into(), true)
            );
        }
        let mut nothing = remote.server("new");
        nothing.id = "nothing".into();
        nothing.url = Some(format!("http://127.0.0.1:{}/elsewhere", remote.1));
        let err = mgr.client(&nothing).await.err().unwrap();
        assert!(err.message.contains("no MCP server"), "{}", err.message);
    }

    #[tokio::test]
    async fn sends_an_access_key() {
        let Some(remote) = Remote::start() else {
            return;
        };
        let (mgr, _dir) = manager();
        let server = remote.server("key");
        let save = |pairs: &[(&str, &str)]| {
            let map = pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            access::save_headers(mgr.secrets(), "key", &map).unwrap();
            mgr.drop_server("key");
        };
        save(&[("Authorization", "Bearer wrong"), ("X-Team", "blue")]);
        let err = mgr.client(&server).await.err().unwrap();
        assert_eq!(err.kind, ErrorKind::Auth, "{}", err.message);
        save(&[("Authorization", "Bearer letmein"), ("X-Team", "blue")]);
        adds(&mgr.client(&server).await.unwrap()).await;
        assert_eq!(
            access::status(mgr.secrets(), "key").headers,
            ["Authorization", "X-Team"]
        );
        assert!(
            access::save_headers(
                mgr.secrets(),
                "key",
                &HashMap::from([("bad name".to_string(), "x".to_string())])
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn signs_in_and_renews_tokens() {
        let Some(remote) = Remote::start() else {
            return;
        };
        let (mgr, dir) = manager();
        let server = remote.server("auth");
        let err = mgr.client(&server).await.err().unwrap();
        assert_eq!(err.kind, ErrorKind::Auth, "{}", err.message);
        mgr.sign_in(&server, browser).await.unwrap();
        let client = mgr.client(&server).await.unwrap();
        for _ in 0..6 {
            adds(&client).await;
        }
        assert!(remote.count("refreshed").await >= 1);

        let later = Manager::new(Arc::new(Secrets::in_file(dir.0.clone())));
        adds(&later.client(&server).await.unwrap()).await;
        assert_eq!(remote.count("signed_in").await, 1);

        access::sign_out(later.secrets(), "auth").unwrap();
        later.drop_server("auth");
        let err = later.client(&server).await.err().unwrap();
        assert_eq!(err.kind, ErrorKind::Auth, "{}", err.message);
    }

    #[tokio::test]
    async fn signs_in_with_an_own_app() {
        let Some(remote) = Remote::start() else {
            return;
        };
        let (mgr, _dir) = manager();
        let mut server = remote.server("closed");
        let err = mgr.sign_in(&server, browser).await.unwrap_err();
        assert!(err.message.contains("client ID"), "{}", err.message);
        server.client_id = Some("own-app".into());
        access::save_app_secret(mgr.secrets(), "closed", "app-secret").unwrap();
        mgr.sign_in(&server, browser).await.unwrap();
        let client = mgr.client(&server).await.unwrap();
        for _ in 0..4 {
            adds(&client).await;
        }
        assert!(remote.count("refreshed").await >= 1);
    }

    #[tokio::test]
    async fn a_sign_in_can_be_stopped_and_ignores_strangers() {
        let Some(remote) = Remote::start() else {
            return;
        };
        let (mgr, _dir) = manager();
        let server = remote.server("auth");
        let open = |page: &str| {
            let page = url::Url::parse(page).unwrap();
            let back = page
                .query_pairs()
                .find(|(k, _)| k == "redirect_uri")
                .unwrap()
                .1
                .into_owned();
            tokio::spawn(async move {
                let res = reqwest::get(format!("{back}?code=x&state=guess"))
                    .await
                    .unwrap();
                assert_eq!(res.status(), 404);
            });
            Ok(())
        };
        let (result, ()) = tokio::join!(mgr.sign_in(&server, open), async {
            tokio::time::sleep(Duration::from_millis(900)).await;
            mgr.cancel_sign_in();
        });
        assert_eq!(result.unwrap_err().kind, ErrorKind::Cancelled);
    }

    #[test]
    fn remote_addresses_need_https() {
        assert!(access::address("https://mcp.example.com/mcp").is_ok());
        assert!(access::address("http://localhost:3000/mcp").is_ok());
        assert!(access::address("http://192.168.1.4/mcp").is_ok());
        assert!(access::address("http://mcp.example.com/mcp").is_err());
        assert!(access::address("file:///etc/passwd").is_err());
        assert!(access::address("nonsense").is_err());
    }

    #[tokio::test]
    async fn talks_to_a_real_server() {
        let python = if cfg!(windows) { "python" } else { "python3" };
        if std::process::Command::new(python)
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mcp_echo.py");
        let server = McpServer {
            id: "t".into(),
            name: "echo".into(),
            command: format!("{python} \"{script}\""),
            env: HashMap::new(),
            url: None,
            client_id: None,
            enabled: true,
        };
        let (mgr, _dir) = manager();
        let client = mgr.client(&server).await.unwrap();
        assert_eq!(
            client
                .tools()
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<_>>(),
            vec!["add", "fail", "slow"]
        );
        let none = CancellationToken::new();
        assert_eq!(
            client
                .call("add", json!({"a": 2, "b": 3}), &none)
                .await
                .unwrap(),
            ("5".into(), false)
        );
        assert_eq!(
            client.call("fail", json!({}), &none).await.unwrap(),
            ("it broke".into(), true)
        );
        let stop = CancellationToken::new();
        let trigger = stop.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            trigger.cancel();
        });
        let started = std::time::Instant::now();
        let err = client.call("slow", json!({}), &stop).await.unwrap_err();
        assert_eq!(err.kind, ErrorKind::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(
            client
                .call("add", json!({"a": 1, "b": 1}), &none)
                .await
                .unwrap(),
            ("2".into(), false)
        );
        assert!(Arc::ptr_eq(&client, &mgr.client(&server).await.unwrap()));

        client
            .child
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .start_kill()
            .unwrap();
        for _ in 0..50 {
            if client.gone() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let revived = mgr.client(&server).await.unwrap();
        assert!(!Arc::ptr_eq(&client, &revived));
        assert_eq!(
            revived
                .call("add", json!({"a": 4, "b": 4}), &none)
                .await
                .unwrap(),
            ("8".into(), false)
        );

        let broken = McpServer {
            id: "broken".into(),
            command: "zowncode-no-such-program".into(),
            ..server
        };
        assert!(mgr.client(&broken).await.is_err());
        assert!(mgr.client(&broken).await.is_err());
    }

    #[test]
    fn tool_names_fit_provider_rules() {
        assert_eq!(
            tool_name("GitHub Tools", "create_issue"),
            "mcp__github_tools__create_issue"
        );
        let long = tool_name("x", &"y".repeat(100));
        assert!(long.len() <= 64);
        let other = free_name(long.clone(), |n| n == long);
        assert!(other.len() <= 64 && other != long && other.ends_with("_2"));
    }
}
