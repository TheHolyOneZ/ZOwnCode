pub mod anthropic;
pub mod catalog;
pub mod claude_code;
pub mod codex;
pub mod gemini;
pub mod logins;
pub mod ollama;
pub mod openai_chat;
pub mod openai_responses;
pub mod profiles;
pub mod search;
pub mod text_tools;

#[cfg(test)]
pub mod golden;

use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{Client, RequestBuilder, Response, StatusCode};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::domain::{Effort, ModelInfo, PlanUsage, ProviderKind, Usage};
use crate::error::{AppError, AppResult};

#[derive(Clone)]
pub struct ProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub base_url: String,
    pub api_key: Option<String>,
    pub headers: Vec<(String, String)>,
}

impl ProviderConfig {
    pub fn url(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }

    pub fn is_local(&self) -> bool {
        url::Url::parse(&self.base_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
            .is_some_and(|h| {
                let h = h.trim_matches(['[', ']']);
                h == "localhost"
                    || h.ends_with(".local")
                    || h.parse::<std::net::IpAddr>().is_ok_and(|ip| match ip {
                        std::net::IpAddr::V4(v) => v.is_loopback() || v.is_private(),
                        std::net::IpAddr::V6(v) => v.is_loopback() || v.is_unique_local(),
                    })
            })
    }

    pub fn silence_limit(&self) -> Duration {
        Duration::from_secs(match self.kind {
            _ if self.is_local() => 900,
            ProviderKind::Openai | ProviderKind::OpenaiCompat => 600,
            _ => 300,
        })
    }

    pub fn with_headers(&self, mut rb: RequestBuilder) -> RequestBuilder {
        for (k, v) in &self.headers {
            rb = rb.header(k, v);
        }
        rb
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireRole {
    User,
    Assistant,
}

#[derive(Debug, Clone)]
pub enum WirePart {
    Text(String),
    Image {
        media_type: String,
        data: String,
    },
    Thinking {
        text: String,
        opaque: Option<Value>,
    },
    ToolCall {
        id: String,
        name: String,
        input: Value,
        opaque: Option<Value>,
    },
    ToolResult {
        call_id: String,
        name: String,
        content: String,
        is_error: bool,
    },
}

#[derive(Debug, Clone)]
pub struct WireMessage {
    pub role: WireRole,
    pub parts: Vec<WirePart>,
}

impl WireMessage {
    pub fn user(text: &str) -> Self {
        Self {
            role: WireRole::User,
            parts: vec![WirePart::Text(text.to_string())],
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

#[derive(Debug, Clone)]
pub struct ChatRequest {
    pub model: String,
    pub system: String,
    pub messages: Vec<WireMessage>,
    pub tools: Vec<ToolSpec>,
    pub effort: Effort,
    pub max_tokens: u32,
    pub context_window: i64,
    pub custom_window: bool,
    pub text_tools: bool,
    pub session: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StopReason {
    EndTurn,
    ToolUse,
    MaxTokens,
    Refusal(Option<String>),
    Other(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    Text(String),
    Thinking(String),
    ThinkingEnd {
        opaque: Option<Value>,
    },
    ToolStart {
        id: String,
        name: String,
    },
    ToolDelta {
        id: String,
        json: String,
    },
    ToolEnd {
        id: String,
        input: Value,
        opaque: Option<Value>,
    },
    ToolRejected {
        id: String,
        message: String,
    },
    Usage(Usage),
    Model(String),
    NoTools,
    Limits(PlanUsage),
    Stop(StopReason),
}

pub type EventTx = UnboundedSender<StreamEvent>;

pub async fn stream(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    if req.tools.is_empty() {
        return dispatch(http, cfg, req, tx).await;
    }
    if req.text_tools {
        return text_tools::stream(http, cfg, req, tx).await;
    }
    match dispatch(http, cfg, req, tx.clone()).await {
        Err(e) if text_tools::rejects_tools(&e.message) => {
            log::warn!("{} has no tool support, using text instead", req.model);
            send(&tx, StreamEvent::NoTools)?;
            text_tools::stream(http, cfg, req, tx).await
        }
        other => other,
    }
}

async fn dispatch(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    match cfg.kind {
        ProviderKind::Anthropic => anthropic::stream(http, cfg, req, tx).await,
        ProviderKind::Openai => openai_responses::stream(http, cfg, req, tx).await,
        ProviderKind::Gemini => gemini::stream(http, cfg, req, tx).await,
        ProviderKind::OpenaiCompat => openai_chat::stream(http, cfg, req, tx).await,
        ProviderKind::Ollama => ollama::stream(http, cfg, req, tx).await,
        ProviderKind::Local => crate::local::stream(http, cfg, req, tx).await,
        ProviderKind::ClaudeCode => claude_code::stream(cfg, req, tx).await,
        ProviderKind::Codex => codex::stream(cfg, req, tx).await,
        ProviderKind::Acp => Err(AppError::invalid(
            "This model belongs to an agent that runs by itself, so it can't be used for this.",
        )),
    }
}

pub async fn list_models(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<ModelInfo>> {
    let mut models = match cfg.kind {
        ProviderKind::Anthropic => anthropic::list_models(http, cfg).await,
        ProviderKind::Openai => openai_responses::list_models(http, cfg).await,
        ProviderKind::Gemini => gemini::list_models(http, cfg).await,
        ProviderKind::OpenaiCompat => openai_chat::list_models(http, cfg).await,
        ProviderKind::Ollama => ollama::list_models(http, cfg).await,
        ProviderKind::Local => crate::local::list_models(),
        ProviderKind::ClaudeCode => claude_code::list_models(cfg).await,
        ProviderKind::Codex => codex::list_models(cfg).await,
        ProviderKind::Acp => Ok(Vec::new()),
    }?;
    for m in &mut models {
        m.provider_id = cfg.id.clone();
    }
    Ok(models)
}

pub async fn complete_text(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
) -> AppResult<String> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let fut = stream(http, cfg, req, tx);
    let collect = async {
        let mut out = String::new();
        while let Some(ev) = rx.recv().await {
            if let StreamEvent::Text(t) = ev {
                out.push_str(&t);
            }
        }
        out
    };
    let (res, text) = tokio::join!(fut, collect);
    res?;
    Ok(text)
}

pub const QUICK: Duration = Duration::from_secs(30);

fn silent(limit: Duration) -> AppError {
    AppError::network(format!(
        "The provider sent nothing for {} minutes, so this reply was stopped.",
        (limit.as_secs() / 60).max(1)
    ))
}

pub fn cut_short() -> AppError {
    AppError::network("The connection closed before the reply was finished.")
}

pub async fn send_with_retry(
    limit: Duration,
    make: impl Fn() -> RequestBuilder,
) -> AppResult<Response> {
    let mut attempt = 0u32;
    loop {
        let Ok(res) = tokio::time::timeout(limit, make().send()).await else {
            return Err(if limit <= QUICK {
                AppError::network("The provider took too long to respond.")
            } else {
                silent(limit)
            });
        };
        match res {
            Ok(r) if r.status().is_success() => return Ok(r),
            Ok(r) => {
                let status = r.status();
                let retryable = status == StatusCode::TOO_MANY_REQUESTS
                    || status.as_u16() == 529
                    || status.is_server_error();
                if retryable && attempt < 3 {
                    let wait = r
                        .headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(|s| Duration::from_millis((s * 1000.0) as u64))
                        .unwrap_or_else(|| Duration::from_millis(800 * 2u64.pow(attempt)));
                    attempt += 1;
                    tokio::time::sleep(wait.min(Duration::from_secs(30))).await;
                    continue;
                }
                return Err(http_error(r).await);
            }
            Err(e) if attempt < 2 && (e.is_connect() || e.is_timeout()) => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(600 * 2u64.pow(attempt))).await;
            }
            Err(e) => return Err(AppError::provider(describe_reqwest(&e))),
        }
    }
}

fn describe_reqwest(e: &reqwest::Error) -> String {
    if e.is_connect() {
        format!(
            "Could not connect to {}. Is the server running?",
            e.url().map(|u| u.as_str()).unwrap_or("the provider")
        )
    } else if e.is_timeout() {
        "The provider took too long to respond.".into()
    } else {
        e.to_string()
    }
}

pub async fn http_error(r: Response) -> AppError {
    let status = r.status();
    let body = r.text().await.unwrap_or_default();
    let detail = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/error/message")
                .or_else(|| v.pointer("/error"))
                .or_else(|| v.pointer("/message"))
                .and_then(|m| m.as_str().map(str::to_owned))
        })
        .unwrap_or_else(|| body.chars().take(400).collect());
    let message = format!("{} {}", status.as_u16(), detail.trim());
    if matches!(status.as_u16(), 402 | 429) {
        return AppError::new(crate::error::ErrorKind::Limit, message);
    }
    AppError::refused(message)
}

pub async fn for_each_sse(
    resp: Response,
    limit: Duration,
    mut on_event: impl FnMut(&str, &str) -> AppResult<bool>,
) -> AppResult<bool> {
    use eventsource_stream::Eventsource;
    let mut events = resp.bytes_stream().eventsource();
    while let Some(ev) = tokio::time::timeout(limit, events.next())
        .await
        .map_err(|_| silent(limit))?
    {
        let ev = ev.map_err(|e| AppError::network(format!("The connection broke: {e}")))?;
        if !on_event(&ev.event, &ev.data)? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub async fn for_each_ndjson(
    resp: Response,
    limit: Duration,
    mut on_line: impl FnMut(Value) -> AppResult<bool>,
) -> AppResult<bool> {
    let mut stream = resp.bytes_stream();
    let mut buf = Vec::<u8>::new();
    let mut scanned = 0;
    let mut handle = |raw: &[u8]| -> AppResult<bool> {
        let line = String::from_utf8_lossy(raw);
        let line = line.trim();
        if line.is_empty() {
            return Ok(true);
        }
        let v: Value = serde_json::from_str(line)
            .map_err(|e| AppError::provider(format!("bad stream line: {e}")))?;
        on_line(v)
    };
    while let Some(chunk) = tokio::time::timeout(limit, stream.next())
        .await
        .map_err(|_| silent(limit))?
    {
        let chunk = chunk.map_err(|e| AppError::network(format!("The connection broke: {e}")))?;
        buf.extend_from_slice(&chunk);
        while let Some(pos) = buf[scanned..].iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=scanned + pos).collect();
            scanned = 0;
            if !handle(&line)? {
                return Ok(true);
            }
        }
        scanned = buf.len();
    }
    Ok(!handle(&buf)?)
}

pub fn parse_tool_json(raw: &str) -> Value {
    if raw.trim().is_empty() {
        return Value::Object(Default::default());
    }
    serde_json::from_str(raw).unwrap_or_else(|_| serde_json::json!({ "__invalid_json": raw }))
}

pub fn send(tx: &EventTx, ev: StreamEvent) -> AppResult<bool> {
    Ok(tx.send(ev).is_ok())
}
