use reqwest::Client;
use serde_json::{Value, json};

use super::catalog;
use super::profiles::{self, Draft};
use super::{
    ChatRequest, EventTx, ProviderConfig, QUICK, StopReason, StreamEvent, WireMessage, WirePart,
    WireRole, cut_short, for_each_sse, send, send_with_retry,
};
use crate::domain::{Effort, ModelInfo, Usage};
use crate::error::{AppError, AppResult};
use crate::util::new_id;

fn convert_contents(messages: &[WireMessage]) -> Vec<Value> {
    let mut out = Vec::new();
    for m in messages {
        let mut parts = Vec::new();
        for p in &m.parts {
            match p {
                WirePart::Text(t) if !t.is_empty() => parts.push(json!({ "text": t })),
                WirePart::Image { media_type, data } => {
                    parts.push(json!({ "inlineData": { "mimeType": media_type, "data": data } }))
                }
                WirePart::ToolCall { name, input, opaque, .. } => {
                    let mut part = json!({ "functionCall": { "name": name, "args": input } });
                    if let Some(sig) = opaque.as_ref().and_then(|o| o.get("thoughtSignature")) {
                        part["thoughtSignature"] = sig.clone();
                    }
                    parts.push(part);
                }
                WirePart::ToolResult { name, content, is_error, .. } => parts.push(json!({
                    "functionResponse": {
                        "name": name,
                        "response": if *is_error { json!({ "error": content }) } else { json!({ "content": content }) }
                    }
                })),
                _ => {}
            }
        }
        if parts.is_empty() {
            continue;
        }
        let role = if m.role == WireRole::User {
            "user"
        } else {
            "model"
        };
        out.push(json!({ "role": role, "parts": parts }));
    }
    out
}

fn thinking_config(model: &str, effort: Effort) -> Value {
    if catalog::gemini_uses_budget(model) {
        let budget = match effort {
            Effort::Off => 0,
            Effort::Low => 1024,
            Effort::Medium => 8192,
            Effort::High => 24_576,
            Effort::Xhigh | Effort::Max => 32_768,
        };
        let budget = if model.contains("pro") {
            budget.max(128)
        } else {
            budget
        };
        json!({ "includeThoughts": budget > 0, "thinkingBudget": budget })
    } else {
        let level = profiles::exact("google", model)
            .and_then(|p| p.reasoning.as_ref())
            .and_then(|levels| profiles::wire_level(levels, effort))
            .unwrap_or(if effort <= Effort::Medium {
                "low"
            } else {
                "high"
            });
        json!({ "includeThoughts": true, "thinkingLevel": level })
    }
}

pub fn build_body(req: &ChatRequest) -> Value {
    let mut body = json!({
        "contents": convert_contents(&req.messages),
        "generationConfig": {
            "maxOutputTokens": req.max_tokens,
            "thinkingConfig": thinking_config(&req.model, req.effort),
        },
    });
    if !req.system.is_empty() {
        body["systemInstruction"] = json!({ "parts": [{ "text": req.system }] });
    }
    if !req.tools.is_empty() {
        body["tools"] = json!([{
            "functionDeclarations": req.tools.iter().map(|t| json!({
                "name": t.name,
                "description": t.description,
                "parametersJsonSchema": t.schema,
            })).collect::<Vec<_>>()
        }]);
    }
    body
}

pub(super) fn model_path(model: &str) -> String {
    if model.starts_with("models/") {
        model.to_string()
    } else {
        format!("models/{model}")
    }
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
        .ok_or_else(|| AppError::provider("Add a Gemini API key in Settings → Providers."))?;
    let body = build_body(req);
    let url = cfg.url(&format!(
        "{}:streamGenerateContent?alt=sse",
        model_path(&req.model)
    ));
    let resp = send_with_retry(cfg.silence_limit(), || {
        cfg.with_headers(http.post(&url).header("x-goog-api-key", &key).json(&body))
    })
    .await?;

    let mut in_thought = false;
    let mut saw_tool = false;
    let mut usage = Usage::default();
    let mut finish: Option<String> = None;

    for_each_sse(resp, cfg.silence_limit(), |_e, data| {
        if data.is_empty() {
            return Ok(true);
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| AppError::provider(format!("bad event: {e}")))?;
        if let Some(err) = v.get("error") {
            return Err(AppError::refused(format!(
                "Gemini: {}",
                err["message"].as_str().unwrap_or("error")
            )));
        }
        let cand = &v["candidates"][0];
        for part in cand["content"]["parts"].as_array().into_iter().flatten() {
            if let Some(fc) = part.get("functionCall") {
                if in_thought {
                    in_thought = false;
                    send(&tx, StreamEvent::ThinkingEnd { opaque: None })?;
                }
                saw_tool = true;
                let id = fc["id"].as_str().map(str::to_owned).unwrap_or_else(new_id);
                let name = fc["name"].as_str().unwrap_or("").to_string();
                send(
                    &tx,
                    StreamEvent::ToolStart {
                        id: id.clone(),
                        name,
                    },
                )?;
                let opaque = part
                    .get("thoughtSignature")
                    .map(|s| json!({ "thoughtSignature": s }));
                if !send(
                    &tx,
                    StreamEvent::ToolEnd {
                        id,
                        input: fc["args"].clone(),
                        opaque,
                    },
                )? {
                    return Ok(false);
                }
            } else if let Some(text) = part.get("text").and_then(Value::as_str) {
                let thought = part["thought"].as_bool().unwrap_or(false);
                if thought {
                    in_thought = true;
                    if !send(&tx, StreamEvent::Thinking(text.into()))? {
                        return Ok(false);
                    }
                } else {
                    if in_thought {
                        in_thought = false;
                        send(&tx, StreamEvent::ThinkingEnd { opaque: None })?;
                    }
                    if !send(&tx, StreamEvent::Text(text.into()))? {
                        return Ok(false);
                    }
                }
            }
        }
        if let Some(f) = cand["finishReason"].as_str() {
            finish = Some(f.to_string());
        }
        if let Some(u) = v.get("usageMetadata") {
            let cached = u["cachedContentTokenCount"].as_u64().unwrap_or(0);
            usage = Usage {
                input_tokens: u["promptTokenCount"]
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_sub(cached),
                output_tokens: u["candidatesTokenCount"].as_u64().unwrap_or(0)
                    + u["thoughtsTokenCount"].as_u64().unwrap_or(0),
                cache_read_tokens: cached,
                cache_write_tokens: 0,
                context_tokens: None,
                logged: None,
            };
        }
        Ok(true)
    })
    .await?;
    if finish.is_none() {
        return Err(cut_short());
    }

    if in_thought {
        send(&tx, StreamEvent::ThinkingEnd { opaque: None })?;
    }
    send(&tx, StreamEvent::Usage(usage))?;
    let stop = match finish.as_deref() {
        Some("MAX_TOKENS") => StopReason::MaxTokens,
        Some("SAFETY") | Some("PROHIBITED_CONTENT") | Some("BLOCKLIST") => {
            StopReason::Refusal(None)
        }
        _ if saw_tool => StopReason::ToolUse,
        _ => StopReason::EndTurn,
    };
    send(&tx, StreamEvent::Stop(stop))?;
    Ok(())
}

pub async fn list_models(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<ModelInfo>> {
    let key = cfg
        .api_key
        .clone()
        .ok_or_else(|| AppError::provider("Add a Gemini API key first."))?;
    let url = cfg.url("models?pageSize=200");
    let resp = send_with_retry(QUICK, || {
        cfg.with_headers(http.get(&url).header("x-goog-api-key", &key))
    })
    .await?;
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let models = v["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| {
            m["supportedGenerationMethods"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == "generateContent"))
        })
        .filter_map(|m| {
            let id = m["name"]
                .as_str()?
                .trim_start_matches("models/")
                .to_string();
            if !(id.starts_with("gemini") || id.starts_with("gemma"))
                || id.contains("embedding")
                || id.contains("tts")
                || id.contains("image")
                || id.contains("live")
            {
                return None;
            }
            let thinking = m["thinking"]
                .as_bool()
                .unwrap_or(id.contains("2.5") || id.contains("gemini-3"));
            let known = profiles::exact("google", &id).is_some();
            Some(
                Draft {
                    label: m["displayName"].as_str().map(str::to_owned),
                    context: m["inputTokenLimit"].as_i64().or(Some(1_000_000)),
                    output: m["outputTokenLimit"].as_i64(),
                    vision: (!known).then_some(true),
                    efforts: (!known || catalog::gemini_uses_budget(&id))
                        .then(|| catalog::gemini_efforts(&id, thinking)),
                    id,
                    ..Default::default()
                }
                .finish(cfg),
            )
        })
        .collect();
    Ok(models)
}
