use std::time::Duration;

use reqwest::Client;
use serde::Serialize;
use serde_json::{Value, json};
use ts_rs::TS;

use super::catalog;
use super::profiles::Draft;
use super::{
    ChatRequest, EventTx, ProviderConfig, StopReason, StreamEvent, WireMessage, WirePart, WireRole,
    cut_short, for_each_ndjson, http_error, send, send_with_retry,
};
use crate::domain::{Effort, ModelInfo, Usage};
use crate::error::{AppError, AppResult};
use crate::util::new_id;

const DEFAULT_NUM_CTX: i64 = 32_768;

fn convert_messages(system: &str, messages: &[WireMessage]) -> Vec<Value> {
    let mut out = Vec::new();
    if !system.is_empty() {
        out.push(json!({ "role": "system", "content": system }));
    }
    for m in messages {
        let mut text = String::new();
        let mut images = Vec::new();
        let mut thinking = String::new();
        let mut calls = Vec::new();
        let mut results = Vec::new();
        for p in &m.parts {
            match p {
                WirePart::Text(t) => text.push_str(t),
                WirePart::Image { data, .. } => images.push(json!(data)),
                WirePart::Thinking { text: t, .. } => thinking.push_str(t),
                WirePart::ToolCall { name, input, .. } => {
                    calls.push(json!({ "function": { "name": name, "arguments": input } }))
                }
                WirePart::ToolResult { name, content, .. } => {
                    results.push(json!({ "role": "tool", "tool_name": name, "content": content }))
                }
            }
        }
        match m.role {
            WireRole::User => {
                out.extend(results);
                if !text.is_empty() || !images.is_empty() {
                    let mut msg = json!({ "role": "user", "content": text });
                    if !images.is_empty() {
                        msg["images"] = json!(images);
                    }
                    out.push(msg);
                }
            }
            WireRole::Assistant => {
                let mut msg = json!({ "role": "assistant", "content": text });
                if !thinking.is_empty() {
                    msg["thinking"] = json!(thinking);
                }
                if !calls.is_empty() {
                    msg["tool_calls"] = json!(calls);
                }
                out.push(msg);
            }
        }
    }
    out
}

fn think_value(model: &str, effort: Effort) -> Value {
    if effort == Effort::Off {
        return json!(false);
    }
    if model.starts_with("gpt-oss") {
        return json!(match effort {
            Effort::Low => "low",
            Effort::High | Effort::Xhigh | Effort::Max => "high",
            _ => "medium",
        });
    }
    json!(true)
}

pub fn build_body(req: &ChatRequest, thinking_capable: bool) -> Value {
    let mut body = json!({
        "model": req.model,
        "messages": convert_messages(&req.system, &req.messages),
        "stream": true,
        "options": { "num_ctx": req.context_window },
    });
    if thinking_capable {
        body["think"] = think_value(&req.model, req.effort);
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
            .collect();
    }
    body
}

pub async fn stream(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    let caps = show(http, cfg, &req.model)
        .await
        .map(|s| s.capabilities)
        .unwrap_or_default();
    let body = build_body(req, caps.iter().any(|c| c == "thinking"));
    let url = cfg.url("api/chat");
    let resp = send_with_retry(cfg.silence_limit(), || {
        cfg.with_headers(http.post(&url).json(&body))
    })
    .await?;

    let mut in_thought = false;
    let mut saw_tool = false;
    let ended = for_each_ndjson(resp, cfg.silence_limit(), |v| {
        if let Some(err) = v["error"].as_str() {
            return Err(AppError::provider(format!("Ollama: {err}")));
        }
        let msg = &v["message"];
        if let Some(t) = msg["thinking"].as_str().filter(|t| !t.is_empty()) {
            in_thought = true;
            if !send(&tx, StreamEvent::Thinking(t.into()))? {
                return Ok(false);
            }
        }
        let content = msg["content"].as_str().unwrap_or("");
        let calls = msg["tool_calls"].as_array().cloned().unwrap_or_default();
        if in_thought && (!content.is_empty() || !calls.is_empty() || v["done"] == true) {
            in_thought = false;
            send(&tx, StreamEvent::ThinkingEnd { opaque: None })?;
        }
        if !content.is_empty() && !send(&tx, StreamEvent::Text(content.into()))? {
            return Ok(false);
        }
        for c in calls {
            saw_tool = true;
            let id = c["id"].as_str().map(str::to_owned).unwrap_or_else(new_id);
            let f = &c["function"];
            send(
                &tx,
                StreamEvent::ToolStart {
                    id: id.clone(),
                    name: f["name"].as_str().unwrap_or("").into(),
                },
            )?;
            let input = match &f["arguments"] {
                Value::String(s) => super::parse_tool_json(s),
                other => other.clone(),
            };
            send(
                &tx,
                StreamEvent::ToolEnd {
                    id,
                    input,
                    opaque: None,
                },
            )?;
        }
        if v["done"] == true {
            send(
                &tx,
                StreamEvent::Usage(Usage {
                    input_tokens: v["prompt_eval_count"].as_u64().unwrap_or(0),
                    output_tokens: v["eval_count"].as_u64().unwrap_or(0),
                    ..Default::default()
                }),
            )?;
            let stop = match v["done_reason"].as_str() {
                Some("length") => StopReason::MaxTokens,
                _ if saw_tool => StopReason::ToolUse,
                _ => StopReason::EndTurn,
            };
            send(&tx, StreamEvent::Stop(stop))?;
            return Ok(false);
        }
        Ok(true)
    })
    .await?;
    if ended { Ok(()) } else { Err(cut_short()) }
}

#[derive(Debug, Default)]
pub struct ShowInfo {
    pub capabilities: Vec<String>,
    pub context_length: Option<i64>,
}

pub async fn show(http: &Client, cfg: &ProviderConfig, model: &str) -> AppResult<ShowInfo> {
    let resp = http
        .post(cfg.url("api/show"))
        .json(&json!({ "model": model }))
        .send()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(http_error(resp).await);
    }
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let capabilities = v["capabilities"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| c.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let context_length = v["model_info"].as_object().and_then(|o| {
        o.iter()
            .find(|(k, _)| k.ends_with(".context_length"))
            .and_then(|(_, v)| v.as_i64())
    });
    Ok(ShowInfo {
        capabilities,
        context_length,
    })
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalModel {
    pub name: String,
    pub size: i64,
    pub parameter_size: String,
    pub quantization: String,
    pub family: String,
    pub modified_at: String,
    pub capabilities: Vec<String>,
    pub context_length: Option<i64>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RunningModel {
    pub name: String,
    pub size_vram: i64,
    pub expires_at: String,
}

pub async fn local_models(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<LocalModel>> {
    let resp = http
        .get(cfg.url("api/tags"))
        .send()
        .await
        .map_err(|_| AppError::provider("Ollama is not running."))?;
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let mut out = Vec::new();
    for m in v["models"].as_array().into_iter().flatten() {
        let name = m["name"].as_str().unwrap_or("").to_string();
        let info = show(http, cfg, &name).await.unwrap_or_default();
        out.push(LocalModel {
            size: m["size"].as_i64().unwrap_or(0),
            parameter_size: m["details"]["parameter_size"].as_str().unwrap_or("").into(),
            quantization: m["details"]["quantization_level"]
                .as_str()
                .unwrap_or("")
                .into(),
            family: m["details"]["family"].as_str().unwrap_or("").into(),
            modified_at: m["modified_at"].as_str().unwrap_or("").into(),
            capabilities: info.capabilities,
            context_length: info.context_length,
            name,
        });
    }
    Ok(out)
}

pub async fn warm(http: &Client, cfg: &ProviderConfig, model: &str, context: i64) {
    let done = http
        .post(cfg.url("api/chat"))
        .timeout(Duration::from_secs(120))
        .json(&json!({ "model": model, "messages": [], "options": { "num_ctx": context } }))
        .send()
        .await;
    if let Err(e) = done {
        log::debug!("{model} isn't loaded ahead: {e}");
    }
}

pub async fn unload(http: &Client, cfg: &ProviderConfig, model: &str) {
    let done = http
        .post(cfg.url("api/generate"))
        .timeout(Duration::from_secs(20))
        .json(&json!({ "model": model, "keep_alive": 0 }))
        .send()
        .await;
    if let Err(e) = done {
        log::debug!("{model} stays loaded: {e}");
    }
}

pub async fn running(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<RunningModel>> {
    let resp = http
        .get(cfg.url("api/ps"))
        .send()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    Ok(v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| RunningModel {
            name: m["name"].as_str().unwrap_or("").into(),
            size_vram: m["size_vram"].as_i64().unwrap_or(0),
            expires_at: m["expires_at"].as_str().unwrap_or("").into(),
        })
        .collect())
}

pub async fn version(http: &Client, cfg: &ProviderConfig) -> Option<String> {
    let resp = http
        .get(cfg.url("api/version"))
        .timeout(std::time::Duration::from_millis(1500))
        .send()
        .await
        .ok()?;
    let v: Value = resp.json().await.ok()?;
    v["version"].as_str().map(str::to_owned)
}

pub async fn pull(
    http: &Client,
    cfg: &ProviderConfig,
    model: &str,
    mut progress: impl FnMut(&str, u64, u64),
) -> AppResult<()> {
    let resp = http
        .post(cfg.url("api/pull"))
        .json(&json!({ "model": model, "stream": true }))
        .send()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(http_error(resp).await);
    }
    for_each_ndjson(resp, Duration::from_secs(300), |v| {
        if let Some(err) = v["error"].as_str() {
            return Err(AppError::provider(err.to_string()));
        }
        progress(
            v["status"].as_str().unwrap_or(""),
            v["completed"].as_u64().unwrap_or(0),
            v["total"].as_u64().unwrap_or(0),
        );
        Ok(true)
    })
    .await?;
    Ok(())
}

pub async fn delete(http: &Client, cfg: &ProviderConfig, model: &str) -> AppResult<()> {
    let resp = http
        .delete(cfg.url("api/delete"))
        .json(&json!({ "model": model }))
        .send()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    if !resp.status().is_success() {
        return Err(http_error(resp).await);
    }
    Ok(())
}

pub async fn list_models(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<ModelInfo>> {
    Ok(local_models(http, cfg)
        .await?
        .into_iter()
        .filter(|m| m.capabilities.is_empty() || m.capabilities.iter().any(|c| c == "completion"))
        .map(|m| {
            let has = |c: &str| m.capabilities.iter().any(|x| x == c);
            let thinking = has("thinking");
            Draft {
                label: Some(catalog::pretty_label(&m.name)),
                context: Some(
                    m.context_length
                        .unwrap_or(DEFAULT_NUM_CTX)
                        .min(DEFAULT_NUM_CTX),
                ),
                max_context: m.context_length,
                tools: Some(has("tools")),
                vision: Some(has("vision")),
                efforts: Some(catalog::ollama_efforts(&m.name, thinking)),
                id: m.name,
                ..Default::default()
            }
            .finish(cfg)
        })
        .collect())
}
