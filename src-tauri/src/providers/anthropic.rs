use std::collections::HashMap;

use reqwest::Client;
use serde_json::{Value, json};

use super::catalog::{self, ClaudeThinking};
use super::profiles::Draft;
use super::{
    ChatRequest, EventTx, ProviderConfig, QUICK, StopReason, StreamEvent, WireMessage, WirePart,
    WireRole, cut_short, for_each_sse, parse_tool_json, send, send_with_retry,
};
use crate::domain::{Effort, ModelInfo, Usage};
use crate::error::{AppError, AppResult};

pub(super) const VERSION: &str = "2023-06-01";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
const BINDING_BETA: &str = "thinking-binding-controls-2026-08-01";

fn effort_str(e: Effort) -> &'static str {
    match e {
        Effort::Off | Effort::Low => "low",
        Effort::Medium => "medium",
        Effort::High => "high",
        Effort::Xhigh => "xhigh",
        Effort::Max => "max",
    }
}

fn thinking_config(
    model: &str,
    effort: Effort,
    max_tokens: u32,
) -> (Option<Value>, Option<&'static str>) {
    let summarized = json!({ "type": "adaptive", "display": "summarized" });
    match catalog::claude_thinking(model) {
        ClaudeThinking::AlwaysOn => (Some(summarized), Some(effort_str(effort))),
        ClaudeThinking::BetweenTools => {
            if effort == Effort::Off {
                (Some(json!({ "type": "between_tools" })), Some("low"))
            } else {
                (Some(summarized), Some(effort_str(effort)))
            }
        }
        ClaudeThinking::Adaptive => {
            if effort == Effort::Off {
                (Some(json!({ "type": "disabled" })), None)
            } else {
                (Some(summarized), Some(effort_str(effort)))
            }
        }
        ClaudeThinking::Budget => {
            let budget = match effort {
                Effort::Off => return (None, None),
                Effort::Low => 2048,
                Effort::Medium => 8192,
                Effort::High => 16_384,
                Effort::Xhigh | Effort::Max => 32_000,
            }
            .min(max_tokens / 2);
            if budget < 1024 {
                return (None, None);
            }
            (
                Some(json!({ "type": "enabled", "budget_tokens": budget })),
                None,
            )
        }
    }
}

fn convert_messages(messages: &[WireMessage], thinking: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        let mut content = Vec::new();
        for p in &m.parts {
            match p {
                WirePart::Text(t) if !t.trim().is_empty() => {
                    content.push(json!({ "type": "text", "text": t }))
                }
                WirePart::Text(_) => {}
                WirePart::Image { media_type, data } => content.push(json!({
                    "type": "image",
                    "source": { "type": "base64", "media_type": media_type, "data": data }
                })),
                WirePart::Thinking { .. } if !thinking => {}
                WirePart::Thinking { text, opaque } => {
                    let Some(o) = opaque else { continue };
                    if o.get("type").and_then(Value::as_str) == Some("redacted_thinking") {
                        content.push(json!({ "type": "redacted_thinking", "data": o["data"] }));
                    } else if let Some(sig) = o.get("signature").and_then(Value::as_str) {
                        content.push(json!({ "type": "thinking", "thinking": text, "signature": sig }));
                    }
                }
                WirePart::ToolCall { id, name, input, .. } => content.push(json!({
                    "type": "tool_use", "id": id, "name": name, "input": input
                })),
                WirePart::ToolResult { call_id, content: c, is_error, .. } => content.push(json!({
                    "type": "tool_result", "tool_use_id": call_id, "content": c, "is_error": is_error
                })),
            }
        }
        if content.is_empty() {
            continue;
        }
        let role = if m.role == WireRole::User {
            "user"
        } else {
            "assistant"
        };
        out.push(json!({ "role": role, "content": content }));
    }
    out
}

#[derive(Debug, Clone, Copy, Default)]
struct Extras {
    fallbacks: bool,
    binding: bool,
    without_thinking: bool,
}

impl Extras {
    fn betas(self) -> String {
        let mut out = Vec::new();
        if self.fallbacks {
            out.push(FALLBACK_BETA);
        }
        if self.binding {
            out.push(BINDING_BETA);
        }
        out.join(",")
    }

    fn relax(&mut self, message: &str) -> bool {
        let m = message.to_ascii_lowercase();
        if self.fallbacks && m.contains("fallback") {
            self.fallbacks = false;
        } else if self.binding && (m.contains("block_binding") || m.contains(BINDING_BETA)) {
            self.binding = false;
        } else if !self.without_thinking && m.contains("signature") && m.contains("thinking") {
            self.without_thinking = true;
        } else {
            return false;
        }
        true
    }
}

fn build_body(req: &ChatRequest, extras: Extras) -> Value {
    let (mut thinking, effort) = thinking_config(&req.model, req.effort, req.max_tokens);
    if extras.binding
        && let Some(t) = thinking.as_mut().filter(|t| t["type"] == "adaptive")
    {
        t["block_binding"] = json!({ "prefix_mismatch_behavior": "drop_block" });
    }
    let mut body = json!({
        "model": req.model,
        "max_tokens": req.max_tokens,
        "stream": true,
        "cache_control": { "type": "ephemeral" },
        "messages": convert_messages(&req.messages, !extras.without_thinking),
    });
    if !req.system.is_empty() {
        body["system"] = json!([{ "type": "text", "text": req.system }]);
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "input_schema": t.schema,
                    "eager_input_streaming": true,
                })
            })
            .collect();
    }
    if let Some(t) = thinking {
        body["thinking"] = t;
    }
    if let Some(e) = effort {
        body["output_config"] = json!({ "effort": e });
    }
    if extras.fallbacks {
        body["fallbacks"] = json!("default");
    }
    body
}

pub(super) fn side_body(req: &ChatRequest) -> Value {
    let mut body = build_body(req, Extras::default());
    body["stream"] = json!(false);
    if let Some(b) = body.as_object_mut() {
        b.remove("cache_control");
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
        .ok_or_else(|| AppError::provider("Add an Anthropic API key in Settings → Providers."))?;
    let first_party = cfg.base_url.contains("api.anthropic.com");
    let mut extras = Extras {
        fallbacks: first_party && catalog::claude_supports_fallbacks(&req.model),
        binding: first_party && catalog::claude_binds_thinking(&req.model),
        without_thinking: false,
    };

    let resp = loop {
        let body = build_body(req, extras);
        let betas = extras.betas();
        let url = cfg.url("v1/messages");
        let result = send_with_retry(cfg.silence_limit(), || {
            let mut rb = http
                .post(&url)
                .header("x-api-key", &key)
                .header("anthropic-version", VERSION)
                .json(&body);
            if !betas.is_empty() {
                rb = rb.header("anthropic-beta", &betas);
            }
            cfg.with_headers(rb)
        })
        .await;
        match result {
            Err(e) if extras.relax(&e.message) => {
                log::warn!("request adjusted after an error: {}", e.message);
            }
            other => break other?,
        }
    };

    enum Block {
        Text,
        Thinking { signature: String },
        Redacted { data: String },
        Tool { id: String, json: String },
    }
    let mut blocks: HashMap<u64, Block> = HashMap::new();
    let mut usage = Usage::default();

    let ended = for_each_sse(resp, cfg.silence_limit(), |event, data| {
        if data.is_empty() {
            return Ok(true);
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| AppError::provider(format!("bad event: {e}")))?;
        let kind = if event.is_empty() || event == "message" {
            v["type"].as_str().unwrap_or("")
        } else {
            event
        };
        match kind {
            "message_start" => {
                let u = &v["message"]["usage"];
                usage.input_tokens = u["input_tokens"].as_u64().unwrap_or(0);
                usage.cache_read_tokens = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
                usage.cache_write_tokens = u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
            }
            "content_block_start" => {
                let idx = v["index"].as_u64().unwrap_or(0);
                let cb = &v["content_block"];
                match cb["type"].as_str().unwrap_or("") {
                    "text" => {
                        blocks.insert(idx, Block::Text);
                    }
                    "thinking" => {
                        blocks.insert(
                            idx,
                            Block::Thinking {
                                signature: String::new(),
                            },
                        );
                        if !send(&tx, StreamEvent::Thinking(String::new()))? {
                            return Ok(false);
                        }
                    }
                    "redacted_thinking" => {
                        blocks.insert(
                            idx,
                            Block::Redacted {
                                data: cb["data"].as_str().unwrap_or("").into(),
                            },
                        );
                    }
                    "tool_use" => {
                        let id = cb["id"].as_str().unwrap_or("").to_string();
                        let name = cb["name"].as_str().unwrap_or("").to_string();
                        blocks.insert(
                            idx,
                            Block::Tool {
                                id: id.clone(),
                                json: String::new(),
                            },
                        );
                        if !send(&tx, StreamEvent::ToolStart { id, name })? {
                            return Ok(false);
                        }
                    }
                    _ => {}
                }
            }
            "content_block_delta" => {
                let idx = v["index"].as_u64().unwrap_or(0);
                let d = &v["delta"];
                match (d["type"].as_str().unwrap_or(""), blocks.get_mut(&idx)) {
                    ("text_delta", _) => {
                        if !send(
                            &tx,
                            StreamEvent::Text(d["text"].as_str().unwrap_or("").into()),
                        )? {
                            return Ok(false);
                        }
                    }
                    ("thinking_delta", _) => {
                        if !send(
                            &tx,
                            StreamEvent::Thinking(d["thinking"].as_str().unwrap_or("").into()),
                        )? {
                            return Ok(false);
                        }
                    }
                    ("signature_delta", Some(Block::Thinking { signature })) => {
                        signature.push_str(d["signature"].as_str().unwrap_or(""));
                    }
                    ("input_json_delta", Some(Block::Tool { id, json })) => {
                        let part = d["partial_json"].as_str().unwrap_or("");
                        json.push_str(part);
                        if !send(
                            &tx,
                            StreamEvent::ToolDelta {
                                id: id.clone(),
                                json: part.into(),
                            },
                        )? {
                            return Ok(false);
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let idx = v["index"].as_u64().unwrap_or(0);
                let ok = match blocks.remove(&idx) {
                    Some(Block::Thinking { signature }) => send(
                        &tx,
                        StreamEvent::ThinkingEnd {
                            opaque: (!signature.is_empty())
                                .then(|| json!({ "signature": signature })),
                        },
                    )?,
                    Some(Block::Redacted { data }) => {
                        send(&tx, StreamEvent::Thinking(String::new()))?;
                        send(
                            &tx,
                            StreamEvent::ThinkingEnd {
                                opaque: Some(json!({ "type": "redacted_thinking", "data": data })),
                            },
                        )?
                    }
                    Some(Block::Tool { id, json }) => send(
                        &tx,
                        StreamEvent::ToolEnd {
                            id,
                            input: parse_tool_json(&json),
                            opaque: None,
                        },
                    )?,
                    _ => true,
                };
                if !ok {
                    return Ok(false);
                }
            }
            "message_delta" => {
                if let Some(out) = v["usage"]["output_tokens"].as_u64() {
                    usage.output_tokens = out;
                }
                if let Some(reason) = v["delta"]["stop_reason"].as_str() {
                    let stop = match reason {
                        "end_turn" | "stop_sequence" => StopReason::EndTurn,
                        "tool_use" => StopReason::ToolUse,
                        "max_tokens" | "model_context_window_exceeded" => StopReason::MaxTokens,
                        "refusal" => StopReason::Refusal(
                            v["delta"]["stop_details"]["explanation"]
                                .as_str()
                                .or_else(|| v["delta"]["stop_details"]["category"].as_str())
                                .map(str::to_owned),
                        ),
                        other => StopReason::Other(other.into()),
                    };
                    send(&tx, StreamEvent::Usage(usage.clone()))?;
                    send(&tx, StreamEvent::Stop(stop))?;
                }
            }
            "error" => {
                let msg = v["error"]["message"].as_str().unwrap_or("unknown error");
                let text = format!("Anthropic: {msg}");
                return Err(match v["error"]["type"].as_str() {
                    Some("overloaded_error" | "api_error" | "timeout_error") => {
                        AppError::network(text)
                    }
                    Some("rate_limit_error" | "billing_error") => {
                        AppError::new(crate::error::ErrorKind::Limit, text)
                    }
                    _ => AppError::refused(text),
                });
            }
            "message_stop" => return Ok(false),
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
        .ok_or_else(|| AppError::provider("Add an Anthropic API key first."))?;
    let url = cfg.url("v1/models?limit=100");
    let resp = send_with_retry(QUICK, || {
        cfg.with_headers(
            http.get(&url)
                .header("x-api-key", &key)
                .header("anthropic-version", VERSION),
        )
    })
    .await?;
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let mut models: Vec<ModelInfo> = v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let id = m["id"].as_str()?.to_string();
            let caps = &m["capabilities"];
            let mut efforts = catalog::claude_efforts(&id);
            if let Some(levels) = caps["effort"].as_object() {
                efforts.retain(|e| {
                    *e == Effort::Off
                        || levels
                            .get(e.as_str())
                            .is_none_or(|l| l["supported"] != false)
                });
            }
            Some(
                Draft {
                    label: m["display_name"].as_str().map(str::to_owned),
                    context: m["max_input_tokens"].as_i64().or_else(|| {
                        super::profiles::find(cfg, &id)
                            .is_none()
                            .then(|| catalog::claude_context(&id))
                    }),
                    output: m["max_tokens"].as_i64(),
                    tools: Some(true),
                    vision: caps["image_input"]["supported"].as_bool().or(Some(true)),
                    efforts: Some(efforts),
                    id,
                    ..Default::default()
                }
                .finish(cfg),
            )
        })
        .collect();
    models.dedup_by(|a, b| a.model_id == b.model_id);
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ToolSpec;

    fn req(model: &str, effort: Effort) -> ChatRequest {
        ChatRequest {
            model: model.into(),
            system: "sys".into(),
            messages: vec![
                WireMessage {
                    role: WireRole::User,
                    parts: vec![WirePart::Text("hi".into())],
                },
                WireMessage {
                    role: WireRole::Assistant,
                    parts: vec![
                        WirePart::Thinking {
                            text: "plan".into(),
                            opaque: Some(json!({ "signature": "sig" })),
                        },
                        WirePart::Thinking {
                            text: "no sig".into(),
                            opaque: None,
                        },
                        WirePart::ToolCall {
                            id: "t1".into(),
                            name: "read_file".into(),
                            input: json!({"path": "a"}),
                            opaque: None,
                        },
                    ],
                },
                WireMessage {
                    role: WireRole::User,
                    parts: vec![WirePart::ToolResult {
                        call_id: "t1".into(),
                        name: "read_file".into(),
                        content: "x".into(),
                        is_error: false,
                    }],
                },
            ],
            tools: vec![ToolSpec {
                name: "read_file".into(),
                description: "d".into(),
                schema: json!({"type": "object"}),
            }],
            effort,
            max_tokens: 64_000,
            context_window: 1_000_000,
            custom_window: false,
            text_tools: false,
            session: None,
        }
    }

    #[test]
    fn body_for_opus_5_5() {
        let b = build_body(
            &req("claude-opus-5-5", Effort::Off),
            Extras {
                fallbacks: true,
                binding: true,
                ..Default::default()
            },
        );
        assert_eq!(b["thinking"]["type"], "adaptive");
        assert_eq!(b["thinking"]["display"], "summarized");
        assert_eq!(b["output_config"]["effort"], "low");
        assert_eq!(b["fallbacks"], "default");
        assert_eq!(
            b["thinking"]["block_binding"]["prefix_mismatch_behavior"],
            "drop_block"
        );
        assert!(b.get("temperature").is_none());
        assert_eq!(b["tools"][0]["eager_input_streaming"], true);
        let content = &b["messages"][1]["content"];
        assert_eq!(content.as_array().unwrap().len(), 2);
        assert_eq!(content[0]["signature"], "sig");
        assert_eq!(b["messages"][2]["content"][0]["type"], "tool_result");
    }

    #[test]
    fn body_for_sonnet_off_uses_between_tools() {
        let b = build_body(
            &req("claude-sonnet-5-5", Effort::Off),
            Extras {
                binding: true,
                ..Default::default()
            },
        );
        assert_eq!(b["thinking"], json!({ "type": "between_tools" }));
        assert!(b.get("fallbacks").is_none());
    }

    #[test]
    fn body_for_haiku_4_5_uses_budget() {
        let b = build_body(&req("claude-haiku-4-5", Effort::Medium), Extras::default());
        assert_eq!(b["thinking"]["budget_tokens"], 8192);
        assert!(b.get("output_config").is_none());
        let small = ChatRequest {
            max_tokens: 4096,
            ..req("claude-3-haiku", Effort::High)
        };
        let b = build_body(&small, Extras::default());
        assert_eq!(b["thinking"]["budget_tokens"], 2048);
    }

    #[test]
    fn rejected_extras_are_dropped_one_by_one() {
        let mut x = Extras {
            fallbacks: true,
            binding: true,
            without_thinking: false,
        };
        assert_eq!(x.betas(), format!("{FALLBACK_BETA},{BINDING_BETA}"));
        assert!(x.relax("400 fallbacks: Extra inputs are not permitted"));
        assert!(!x.fallbacks && x.binding);
        assert!(x.relax("400 thinking.adaptive.block_binding: Extra inputs are not permitted"));
        assert!(!x.binding);
        assert!(x.relax(
            "400 messages.5.content.0: Invalid `signature` in `thinking` block. The block is bound to a different conversation."
        ));
        assert!(!x.relax("400 messages.5.content.0: Invalid `signature` in `thinking` block."));
        assert!(!x.relax("500 something else"));
        let b = build_body(&req("claude-opus-5-6", Effort::Max), x);
        let content = b["messages"][1]["content"].as_array().unwrap();
        assert!(content.iter().all(|c| c["type"] != "thinking"));
        assert_eq!(b["output_config"]["effort"], "max");
    }
}
