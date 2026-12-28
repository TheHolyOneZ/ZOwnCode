use std::collections::HashMap;

use reqwest::Client;
use serde_json::{Value, json};

use super::catalog;
use super::profiles::{self, Draft};
use super::{
    ChatRequest, EventTx, ProviderConfig, QUICK, StopReason, StreamEvent, WireMessage, WirePart,
    WireRole, cut_short, for_each_sse, parse_tool_json, send, send_with_retry,
};
use crate::domain::{Effort, ModelInfo, Usage};
use crate::error::{AppError, AppResult};

fn convert_input(messages: &[WireMessage]) -> Vec<Value> {
    let mut items = Vec::new();
    for m in messages {
        let mut content = Vec::new();
        let flush = |content: &mut Vec<Value>, items: &mut Vec<Value>, role: WireRole| {
            if !content.is_empty() {
                let role = if role == WireRole::User {
                    "user"
                } else {
                    "assistant"
                };
                items.push(json!({ "role": role, "content": std::mem::take(content) }));
            }
        };
        for p in &m.parts {
            match p {
                WirePart::Text(t) if !t.is_empty() => {
                    let ty = if m.role == WireRole::User {
                        "input_text"
                    } else {
                        "output_text"
                    };
                    content.push(json!({ "type": ty, "text": t }));
                }
                WirePart::Image { media_type, data } => content.push(json!({
                    "type": "input_image", "image_url": format!("data:{media_type};base64,{data}")
                })),
                WirePart::Thinking {
                    opaque: Some(o), ..
                } if o.get("encrypted_content").is_some() => {
                    flush(&mut content, &mut items, m.role);
                    items.push(json!({
                        "type": "reasoning",
                        "id": o["id"],
                        "summary": o.get("summary").cloned().unwrap_or(json!([])),
                        "encrypted_content": o["encrypted_content"],
                    }));
                }
                WirePart::ToolCall {
                    id, name, input, ..
                } => {
                    flush(&mut content, &mut items, m.role);
                    items.push(json!({
                        "type": "function_call",
                        "call_id": id,
                        "name": name,
                        "arguments": input.to_string(),
                    }));
                }
                WirePart::ToolResult {
                    call_id,
                    content: c,
                    ..
                } => {
                    flush(&mut content, &mut items, m.role);
                    items.push(
                        json!({ "type": "function_call_output", "call_id": call_id, "output": c }),
                    );
                }
                _ => {}
            }
        }
        flush(&mut content, &mut items, m.role);
    }
    items
}

fn effort_level(model: &str, effort: Effort) -> Option<&'static str> {
    match profiles::exact("openai", model).map(|p| &p.reasoning) {
        Some(None) => None,
        Some(Some(levels)) => Some(profiles::wire_level(levels, effort).unwrap_or("medium")),
        None if catalog::openai_is_reasoning(model) => Some(match effort {
            Effort::Off | Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High | Effort::Xhigh | Effort::Max => "high",
        }),
        None => None,
    }
}

pub fn build_body(req: &ChatRequest) -> Value {
    let mut body = json!({
        "model": req.model,
        "input": convert_input(&req.messages),
        "stream": true,
        "store": false,
        "max_output_tokens": req.max_tokens,
    });
    if !req.system.is_empty() {
        body["instructions"] = json!(req.system);
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| json!({ "type": "function", "name": t.name, "description": t.description, "parameters": t.schema, "strict": false }))
            .collect();
    }
    if let Some(level) = effort_level(&req.model, req.effort) {
        body["reasoning"] = json!({ "effort": level, "summary": "auto" });
        body["include"] = json!(["reasoning.encrypted_content"]);
    }
    body
}

pub async fn stream(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    let key = cfg
        .api_key
        .clone()
        .ok_or_else(|| AppError::provider("Add an OpenAI API key in Settings → Providers."))?;
    let body = build_body(req);
    let url = cfg.url("responses");
    let resp = send_with_retry(cfg.silence_limit(), || {
        cfg.with_headers(http.post(&url).bearer_auth(&key).json(&body))
    })
    .await?;

    let mut calls: HashMap<String, String> = HashMap::new();
    let mut reasoning_open = false;
    let mut saw_tool = false;

    let ended = for_each_sse(resp, cfg.silence_limit(), |_event, data| {
        if data.is_empty() || data == "[DONE]" {
            return Ok(true);
        }
        let v: Value = serde_json::from_str(data).map_err(|e| AppError::provider(format!("bad event: {e}")))?;
        match v["type"].as_str().unwrap_or("") {
            "response.output_item.added" => {
                let item = &v["item"];
                if item["type"] == "function_call" {
                    let call_id = item["call_id"].as_str().unwrap_or("").to_string();
                    calls.insert(item["id"].as_str().unwrap_or("").into(), call_id.clone());
                    saw_tool = true;
                    if !send(&tx, StreamEvent::ToolStart { id: call_id, name: item["name"].as_str().unwrap_or("").into() })? {
                        return Ok(false);
                    }
                }
            }
            "response.output_text.delta" => {
                if !send(&tx, StreamEvent::Text(v["delta"].as_str().unwrap_or("").into()))? {
                    return Ok(false);
                }
            }
            "response.reasoning_summary_text.delta" => {
                reasoning_open = true;
                if !send(&tx, StreamEvent::Thinking(v["delta"].as_str().unwrap_or("").into()))? {
                    return Ok(false);
                }
            }
            "response.reasoning_summary_part.done" => {
                if !send(&tx, StreamEvent::Thinking("\n\n".into()))? {
                    return Ok(false);
                }
            }
            "response.function_call_arguments.delta" => {
                let item_id = v["item_id"].as_str().unwrap_or("");
                if let Some(call_id) = calls.get(item_id)
                    && !send(&tx, StreamEvent::ToolDelta { id: call_id.clone(), json: v["delta"].as_str().unwrap_or("").into() })?
                {
                    return Ok(false);
                }
            }
            "response.output_item.done" => {
                let item = &v["item"];
                match item["type"].as_str().unwrap_or("") {
                    "reasoning" => {
                        if !reasoning_open {
                            send(&tx, StreamEvent::Thinking(String::new()))?;
                        }
                        reasoning_open = false;
                        let opaque = json!({
                            "id": item["id"],
                            "summary": item.get("summary").cloned().unwrap_or(json!([])),
                            "encrypted_content": item.get("encrypted_content").cloned().unwrap_or(Value::Null),
                        });
                        send(&tx, StreamEvent::ThinkingEnd { opaque: Some(opaque) })?;
                    }
                    "function_call" => {
                        let call_id = item["call_id"].as_str().unwrap_or("").to_string();
                        let input = parse_tool_json(item["arguments"].as_str().unwrap_or(""));
                        send(&tx, StreamEvent::ToolEnd { id: call_id, input, opaque: Some(json!({ "item_id": item["id"] })) })?;
                    }
                    _ => {}
                }
            }
            "response.completed" | "response.incomplete" => {
                let r = &v["response"];
                let u = &r["usage"];
                let cached = u["input_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
                send(
                    &tx,
                    StreamEvent::Usage(Usage {
                        input_tokens: u["input_tokens"].as_u64().unwrap_or(0).saturating_sub(cached),
                        output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                        cache_read_tokens: cached,
                        cache_write_tokens: 0,
                        context_tokens: None,
                        logged: None,
                    }),
                )?;
                let stop = if v["type"] == "response.incomplete" {
                    match r["incomplete_details"]["reason"].as_str() {
                        Some("max_output_tokens") => StopReason::MaxTokens,
                        Some("content_filter") => StopReason::Refusal(None),
                        other => StopReason::Other(other.unwrap_or("incomplete").into()),
                    }
                } else if saw_tool {
                    StopReason::ToolUse
                } else {
                    StopReason::EndTurn
                };
                send(&tx, StreamEvent::Stop(stop))?;
                return Ok(false);
            }
            "response.failed" | "error" => {
                let msg = v["response"]["error"]["message"]
                    .as_str()
                    .or_else(|| v["message"].as_str())
                    .or_else(|| v["error"]["message"].as_str())
                    .unwrap_or("request failed");
                return Err(AppError::refused(format!("OpenAI: {msg}")));
            }
            _ => {}
        }
        Ok(true)
    })
    .await?;
    if ended { Ok(()) } else { Err(cut_short()) }
}

pub async fn list_models(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<ModelInfo>> {
    let key = cfg
        .api_key
        .clone()
        .ok_or_else(|| AppError::provider("Add an OpenAI API key first."))?;
    let url = cfg.url("models");
    let resp =
        send_with_retry(QUICK, || cfg.with_headers(http.get(&url).bearer_auth(&key))).await?;
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let mut list: Vec<(i64, ModelInfo)> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m["id"].as_str()?.to_string();
            if !catalog::openai_is_chat_model(&id) {
                return None;
            }
            let known = profiles::exact("openai", &id).is_some();
            Some((
                m["created"].as_i64().unwrap_or(0),
                Draft {
                    context: (!known).then_some(128_000),
                    vision: (!known).then_some(true),
                    efforts: (!known).then(|| catalog::openai_efforts(&id)),
                    id,
                    ..Default::default()
                }
                .finish(cfg),
            ))
        })
        .collect();
    list.sort_by_key(|m| std::cmp::Reverse(m.0));
    Ok(list.into_iter().map(|(_, m)| m).collect())
}
