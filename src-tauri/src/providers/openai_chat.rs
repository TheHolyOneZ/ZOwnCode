use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use reqwest::Client;
use serde_json::{Value, json};

use super::profiles::{self, Draft, per_million};
use super::{
    ChatRequest, EventTx, ProviderConfig, QUICK, StopReason, StreamEvent, WireMessage, WirePart,
    WireRole, cut_short, for_each_sse, parse_tool_json, send, send_with_retry,
};
use crate::domain::{Effort, ModelInfo, ModelPrice, ProviderKind, Usage};
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Quirks {
    no_effort: bool,
    no_replay: bool,
    no_stream_options: bool,
    no_cache: bool,
    completion_tokens: bool,
    no_max_tokens: bool,
}

type QuirkKey = (String, String);

static QUIRKS: LazyLock<Mutex<HashMap<QuirkKey, Quirks>>> = LazyLock::new(Default::default);

impl Quirks {
    fn load(key: &QuirkKey) -> Self {
        QUIRKS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .copied()
            .unwrap_or_default()
    }

    fn save(self, key: QuirkKey) {
        QUIRKS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, self);
    }

    fn relax(&mut self, message: &str) -> bool {
        let m = message.to_ascii_lowercase();
        if !(m.starts_with("400") || m.starts_with("422")) {
            return false;
        }
        let has = |words: &[&str]| words.iter().any(|w| m.contains(w));
        let flag = if !self.completion_tokens && has(&["max_completion_tokens"]) {
            &mut self.completion_tokens
        } else if !self.no_stream_options && has(&["stream_options", "include_usage"]) {
            &mut self.no_stream_options
        } else if !self.no_cache && has(&["cache_control"]) {
            &mut self.no_cache
        } else if !self.no_replay && has(&["reasoning_content", "reasoning_details"]) {
            &mut self.no_replay
        } else if !self.no_effort && has(&["reasoning", "effort", "thinking", "template_kwargs"]) {
            &mut self.no_effort
        } else if !self.no_max_tokens && has(&["max_tokens"]) && !has(&["context"]) {
            &mut self.no_max_tokens
        } else {
            return false;
        };
        *flag = true;
        true
    }
}

fn current_turn(messages: &[WireMessage]) -> usize {
    messages
        .iter()
        .rposition(|m| {
            m.role == WireRole::User && m.parts.iter().any(|p| matches!(p, WirePart::Text(_)))
        })
        .unwrap_or(0)
}

fn replay_reasoning(parts: &[WirePart], msg: &mut Value) {
    let mut details = Vec::new();
    for p in parts {
        let (text, opaque) = match p {
            WirePart::Thinking { text, opaque } => (text.as_str(), opaque),
            WirePart::ToolCall { opaque, .. } => ("", opaque),
            _ => continue,
        };
        let Some(o) = opaque else { continue };
        if let Some(list) = o["details"].as_array() {
            details.extend(list.iter().cloned());
        } else if let Some(field) = o["field"].as_str() {
            let so_far = msg[field].as_str().unwrap_or("");
            msg[field] = json!(format!("{so_far}{text}"));
        }
    }
    if !details.is_empty() {
        msg["reasoning_details"] = json!(details);
    }
}

fn convert_messages(system: &str, messages: &[WireMessage], replay: bool) -> Vec<Value> {
    let turn = current_turn(messages);
    let mut out = Vec::new();
    if !system.is_empty() {
        out.push(json!({ "role": "system", "content": system }));
    }
    for (i, m) in messages.iter().enumerate() {
        match m.role {
            WireRole::User => {
                let mut content = Vec::new();
                for p in &m.parts {
                    match p {
                        WirePart::ToolResult { call_id, content: c, .. } => {
                            out.push(json!({ "role": "tool", "tool_call_id": call_id, "content": c }))
                        }
                        WirePart::Text(t) if !t.is_empty() => content.push(json!({ "type": "text", "text": t })),
                        WirePart::Image { media_type, data } => content.push(json!({
                            "type": "image_url", "image_url": { "url": format!("data:{media_type};base64,{data}") }
                        })),
                        _ => {}
                    }
                }
                if !content.is_empty() {
                    if content.len() == 1 && content[0]["type"] == "text" {
                        out.push(json!({ "role": "user", "content": content[0]["text"] }));
                    } else {
                        out.push(json!({ "role": "user", "content": content }));
                    }
                }
            }
            WireRole::Assistant => {
                let text: String = m
                    .parts
                    .iter()
                    .filter_map(|p| {
                        if let WirePart::Text(t) = p {
                            Some(t.as_str())
                        } else {
                            None
                        }
                    })
                    .collect();
                let calls: Vec<Value> = m
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        WirePart::ToolCall { id, name, input, .. } => Some(json!({
                            "id": id, "type": "function", "function": { "name": name, "arguments": input.to_string() }
                        })),
                        _ => None,
                    })
                    .collect();
                let mut msg = json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text) } });
                if !calls.is_empty() {
                    msg["tool_calls"] = json!(calls);
                    if replay && i > turn {
                        replay_reasoning(&m.parts, &mut msg);
                    }
                }
                out.push(msg);
            }
        }
    }
    out
}

fn set_effort(body: &mut Value, cfg: &ProviderConfig, req: &ChatRequest) {
    if cfg.kind == ProviderKind::Local {
        body["chat_template_kwargs"] = if req.model.starts_with("gpt-oss") {
            json!({ "reasoning_effort": req.effort.as_str() })
        } else {
            json!({ "enable_thinking": req.effort != Effort::Off })
        };
        return;
    }
    let vendor = profiles::vendor(cfg);
    let on = req.effort != Effort::Off;
    if vendor == Some("openrouter") {
        body["reasoning"] = if on {
            json!({ "effort": req.effort.as_str() })
        } else {
            json!({ "enabled": false })
        };
        return;
    }
    let Some(profile) = profiles::find(cfg, &req.model) else {
        if on {
            body["reasoning_effort"] = json!(match req.effort {
                Effort::Low => "low",
                Effort::Medium => "medium",
                _ => "high",
            });
        }
        return;
    };
    let Some(levels) = &profile.reasoning else {
        return;
    };
    if let Some(level) = profiles::wire_level(levels, req.effort) {
        body["reasoning_effort"] = json!(level);
    }
    if !levels.iter().any(|l| l == "toggle") {
        return;
    }
    match vendor {
        Some("deepseek" | "zai" | "moonshotai") => {
            body["thinking"] = json!({ "type": if on { "enabled" } else { "disabled" } });
        }
        Some("togetherai") => body["reasoning"] = json!({ "enabled": on }),
        Some("alibaba") => body["enable_thinking"] = json!(on),
        None | Some("nvidia") => body["chat_template_kwargs"] = json!({ "enable_thinking": on }),
        Some(_) => {}
    }
}

fn build_body(cfg: &ProviderConfig, req: &ChatRequest, quirks: Quirks) -> Value {
    let mut body = json!({
        "model": req.model,
        "messages": convert_messages(&req.system, &req.messages, !quirks.no_replay),
        "stream": true,
    });
    if !quirks.no_stream_options {
        body["stream_options"] = json!({ "include_usage": true });
    }
    if quirks.completion_tokens || profiles::vendor(cfg) == Some("openai") {
        body["max_completion_tokens"] = json!(req.max_tokens);
    } else if !quirks.no_max_tokens {
        body["max_tokens"] = json!(req.max_tokens);
    }
    if !req.tools.is_empty() {
        body["tools"] = req
            .tools
            .iter()
            .map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
            .collect();
    }
    if !quirks.no_effort {
        set_effort(&mut body, cfg, req);
    }
    if !quirks.no_cache
        && profiles::vendor(cfg) == Some("openrouter")
        && req.model.starts_with("anthropic/")
    {
        body["cache_control"] = json!({ "type": "ephemeral" });
    }
    body
}

#[derive(Default)]
struct Reasoning {
    open: bool,
    field: Option<&'static str>,
    details: Vec<Value>,
}

impl Reasoning {
    fn absorb(&mut self, delta: &Value) -> Option<String> {
        for d in delta["reasoning_details"].as_array().into_iter().flatten() {
            self.add_detail(d);
        }
        ["reasoning_content", "reasoning"]
            .into_iter()
            .find_map(|f| {
                let text = delta[f].as_str().filter(|t| !t.is_empty())?;
                self.field = Some(f);
                Some(text.to_string())
            })
    }

    fn add_detail(&mut self, d: &Value) {
        if let Some(last) = self.details.last_mut()
            && last["type"] == d["type"]
            && last["index"] == d["index"]
            && d["type"] != "reasoning.encrypted"
        {
            for key in ["text", "summary"] {
                if let Some(more) = d[key].as_str() {
                    let so_far = last[key].as_str().unwrap_or("");
                    last[key] = json!(format!("{so_far}{more}"));
                }
            }
            for key in ["signature", "id", "format"] {
                if !d[key].is_null() {
                    last[key] = d[key].clone();
                }
            }
            return;
        }
        self.details.push(d.clone());
    }

    fn take(&mut self) -> Option<Value> {
        let field = self.field.take();
        if !self.details.is_empty() {
            return Some(json!({ "details": std::mem::take(&mut self.details) }));
        }
        field.map(|f| json!({ "field": f }))
    }

    fn close(&mut self, tx: &EventTx) -> AppResult<()> {
        if self.open {
            self.open = false;
            let opaque = self.take();
            send(tx, StreamEvent::ThinkingEnd { opaque })?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct ThinkSplitter {
    inside: bool,
    pending: String,
}

pub enum Piece {
    Text(String),
    Think(String),
    ThinkEnd,
}

impl ThinkSplitter {
    pub fn feed(&mut self, chunk: &str) -> Vec<Piece> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        loop {
            let tag = if self.inside { "</think>" } else { "<think>" };
            if let Some(i) = self.pending.find(tag) {
                let before: String = self.pending.drain(..i).collect();
                self.pending.drain(..tag.len());
                if !before.is_empty() {
                    out.push(if self.inside {
                        Piece::Think(before)
                    } else {
                        Piece::Text(before)
                    });
                }
                if self.inside {
                    out.push(Piece::ThinkEnd);
                }
                self.inside = !self.inside;
                continue;
            }
            let keep = (1..tag.len())
                .rev()
                .find(|n| {
                    self.pending.len() >= *n
                        && tag.starts_with(&self.pending[self.pending.len() - n..])
                })
                .filter(|n| self.pending.is_char_boundary(self.pending.len() - n))
                .unwrap_or(0);
            let emit: String = self.pending.drain(..self.pending.len() - keep).collect();
            if !emit.is_empty() {
                out.push(if self.inside {
                    Piece::Think(emit)
                } else {
                    Piece::Text(emit)
                });
            }
            break;
        }
        out
    }

    pub fn finish(&mut self) -> Vec<Piece> {
        let rest = std::mem::take(&mut self.pending);
        let mut out = Vec::new();
        if !rest.is_empty() {
            out.push(if self.inside {
                Piece::Think(rest)
            } else {
                Piece::Text(rest)
            });
        }
        if self.inside {
            out.push(Piece::ThinkEnd);
            self.inside = false;
        }
        out
    }
}

pub async fn stream(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    let url = cfg.url("chat/completions");
    let key = cfg.api_key.clone();
    let quirk_key = (cfg.base_url.clone(), req.model.clone());
    let mut quirks = Quirks::load(&quirk_key);
    let resp = loop {
        let body = build_body(cfg, req, quirks);
        let result = send_with_retry(cfg.silence_limit(), || {
            let mut rb = http.post(&url).json(&body);
            if let Some(k) = &key {
                rb = rb.bearer_auth(k);
            }
            cfg.with_headers(rb)
        })
        .await;
        match result {
            Err(e) if quirks.relax(&e.message) => {
                log::warn!("request adjusted after an error: {}", e.message);
            }
            Err(e) => return Err(e),
            Ok(resp) => {
                quirks.save(quirk_key);
                break resp;
            }
        }
    };

    let mut splitter = ThinkSplitter::default();
    let mut reasoning = Reasoning::default();
    let mut tools: BTreeMap<u64, (String, String, String)> = BTreeMap::new();
    let mut finish: Option<String> = None;
    let mut usage = Usage::default();

    let emit = |tx: &EventTx, pieces: Vec<Piece>, reasoning: &mut Reasoning| -> AppResult<bool> {
        for p in pieces {
            let ok = match p {
                Piece::Text(t) => {
                    reasoning.close(tx)?;
                    send(tx, StreamEvent::Text(t))?
                }
                Piece::Think(t) => {
                    reasoning.open = true;
                    send(tx, StreamEvent::Thinking(t))?
                }
                Piece::ThinkEnd => {
                    reasoning.close(tx)?;
                    true
                }
            };
            if !ok {
                return Ok(false);
            }
        }
        Ok(true)
    };

    let mut produced = false;
    let ended = for_each_sse(resp, cfg.silence_limit(), |_e, data| {
        if data.is_empty() {
            return Ok(true);
        }
        if data == "[DONE]" {
            return Ok(false);
        }
        let v: Value = serde_json::from_str(data)
            .map_err(|e| AppError::provider(format!("bad event: {e}")))?;
        if let Some(err) = v.get("error") {
            let text = err["message"]
                .as_str()
                .or_else(|| err.as_str())
                .unwrap_or("The provider reported an error.")
                .to_string();
            return Err(match err["code"].as_u64() {
                Some(408 | 429 | 500..=599) => AppError::network(text),
                Some(402) => AppError::new(crate::error::ErrorKind::Limit, text),
                _ => AppError::refused(text),
            });
        }
        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            let cached = u["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .or_else(|| u["prompt_cache_hit_tokens"].as_u64())
                .unwrap_or(0);
            usage = Usage {
                input_tokens: u["prompt_tokens"]
                    .as_u64()
                    .unwrap_or(0)
                    .saturating_sub(cached),
                output_tokens: u["completion_tokens"].as_u64().unwrap_or(0),
                cache_read_tokens: cached,
                cache_write_tokens: 0,
                context_tokens: None,
                logged: None,
            };
        }
        let choice = &v["choices"][0];
        let d = &choice["delta"];
        produced |=
            d["content"].as_str().is_some_and(|c| !c.is_empty()) || d["tool_calls"].is_array();
        if let Some(r) = reasoning.absorb(d) {
            reasoning.open = true;
            if !send(&tx, StreamEvent::Thinking(r))? {
                return Ok(false);
            }
        }
        if let Some(c) = d["content"].as_str().filter(|c| !c.is_empty()) {
            let pieces = splitter.feed(c);
            if !emit(&tx, pieces, &mut reasoning)? {
                return Ok(false);
            }
        }
        for tc in d["tool_calls"].as_array().into_iter().flatten() {
            let idx = tc["index"].as_u64().unwrap_or_else(|| {
                let id = tc["id"].as_str().filter(|s| !s.is_empty());
                match tools.last_key_value() {
                    Some((last, call)) if id.is_some_and(|id| id != call.0) => last + 1,
                    Some((last, _)) => *last,
                    None => 0,
                }
            });
            let entry = tools
                .entry(idx)
                .or_insert_with(|| (String::new(), String::new(), String::new()));
            if let Some(id) = tc["id"].as_str().filter(|s| !s.is_empty()) {
                entry.0 = id.into();
            }
            if let Some(name) = tc["function"]["name"]
                .as_str()
                .filter(|s| !s.is_empty() && entry.1.is_empty())
            {
                entry.1 = name.into();
                reasoning.close(&tx)?;
                if entry.0.is_empty() {
                    entry.0 = crate::util::new_id();
                }
                send(
                    &tx,
                    StreamEvent::ToolStart {
                        id: entry.0.clone(),
                        name: entry.1.clone(),
                    },
                )?;
            }
            if let Some(args) = tc["function"]["arguments"]
                .as_str()
                .filter(|s| !s.is_empty())
            {
                entry.2.push_str(args);
                send(
                    &tx,
                    StreamEvent::ToolDelta {
                        id: entry.0.clone(),
                        json: args.into(),
                    },
                )?;
            }
        }
        if let Some(f) = choice["finish_reason"].as_str() {
            finish = Some(f.to_string());
        }
        Ok(true)
    })
    .await?;
    if !ended && finish.is_none() && !produced {
        return Err(cut_short());
    }

    let rest = splitter.finish();
    emit(&tx, rest, &mut reasoning)?;
    reasoning.close(&tx)?;
    let mut late = reasoning.take().filter(|o| o["details"].is_array());
    let saw_tool = !tools.is_empty();
    for (_, (id, _name, args)) in tools {
        send(
            &tx,
            StreamEvent::ToolEnd {
                id,
                input: parse_tool_json(&args),
                opaque: late.take(),
            },
        )?;
    }
    send(&tx, StreamEvent::Usage(usage))?;
    let stop = match finish.as_deref() {
        Some("length") => StopReason::MaxTokens,
        Some("content_filter") => StopReason::Refusal(None),
        _ if saw_tool => StopReason::ToolUse,
        _ => StopReason::EndTurn,
    };
    send(&tx, StreamEvent::Stop(stop))?;
    Ok(())
}

pub async fn list_models(http: &Client, cfg: &ProviderConfig) -> AppResult<Vec<ModelInfo>> {
    let url = cfg.url("models");
    let key = cfg.api_key.clone();
    let resp = send_with_retry(QUICK, || {
        let mut rb = http.get(&url);
        if let Some(k) = &key {
            rb = rb.bearer_auth(k);
        }
        cfg.with_headers(rb)
    })
    .await?;
    let v: Value = resp
        .json()
        .await
        .map_err(|e| AppError::provider(e.to_string()))?;
    let mut drafts: Vec<Draft> = v
        .as_array()
        .or_else(|| v["data"].as_array())
        .into_iter()
        .flatten()
        .filter_map(parse_model)
        .collect();
    if cfg.is_local() && drafts.iter().any(|d| d.context.is_none()) {
        local_details(http, cfg, &mut drafts).await;
    }
    Ok(drafts.into_iter().map(|d| d.finish(cfg)).collect())
}

fn is_chat_model(id: &str, m: &Value) -> bool {
    let lower = id.to_ascii_lowercase();
    let other = [
        "embed",
        "whisper",
        "tts",
        "rerank",
        "moderation",
        "transcribe",
    ];
    if other.iter().any(|k| lower.contains(k)) || m["active"] == false {
        return false;
    }
    if m["capabilities"]["completion_chat"] == false {
        return false;
    }
    if let Some(kind) = m["type"].as_str()
        && [
            "embedding",
            "embeddings",
            "image",
            "audio",
            "video",
            "rerank",
            "moderation",
            "transcribe",
        ]
        .contains(&kind)
    {
        return false;
    }
    m["architecture"]["output_modalities"]
        .as_array()
        .is_none_or(|o| o.iter().any(|x| x == "text"))
}

fn parse_model(m: &Value) -> Option<Draft> {
    let id = m["id"].as_str()?.to_string();
    if !is_chat_model(&id, m) {
        return None;
    }
    let number = |keys: &[&str]| keys.iter().find_map(|k| m.pointer(k)?.as_i64());
    let flag = |keys: &[&str]| keys.iter().find_map(|k| m.pointer(k)?.as_bool());
    let list = |key: &str| {
        m.pointer(key)
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>())
    };
    let params = list("/supported_parameters").filter(|p| !p.is_empty());
    let efforts = m.get("reasoning").filter(|r| r.is_object()).map(|r| {
        let mut levels: Vec<String> = r["supported_efforts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(str::to_owned))
            .collect();
        if r["mandatory"] == false {
            levels.push("toggle".into());
        }
        if !levels
            .iter()
            .any(|l| !matches!(l.as_str(), "toggle" | "none"))
        {
            levels.extend(["low", "medium", "high"].map(str::to_owned));
        }
        profiles::levels_to_efforts(&levels)
    });
    let no_reasoning = params
        .as_ref()
        .is_some_and(|p| !p.contains(&"reasoning") && !p.contains(&"reasoning_effort"));
    Some(Draft {
        max_context: None,
        label: m["name"]
            .as_str()
            .or_else(|| m["display_name"].as_str())
            .filter(|n| !n.is_empty() && *n != id)
            .map(str::to_owned),
        context: number(&[
            "/context_length",
            "/context_window",
            "/max_model_len",
            "/max_context_length",
            "/meta/n_ctx",
        ]),
        output: number(&[
            "/top_provider/max_completion_tokens",
            "/max_completion_tokens",
            "/max_output_length",
            "/max_output_tokens",
        ]),
        tools: params
            .as_ref()
            .map(|p| p.contains(&"tools"))
            .or_else(|| flag(&["/capabilities/function_calling", "/supports_tools"])),
        vision: list("/architecture/input_modalities")
            .or_else(|| list("/input_modalities"))
            .map(|i| i.contains(&"image"))
            .or_else(|| {
                flag(&[
                    "/capabilities/vision",
                    "/supports_image_in",
                    "/supports_vision",
                    "/supports_image_input",
                ])
            }),
        efforts: efforts.or_else(|| no_reasoning.then(|| vec![Effort::Off])),
        price: price(&m["pricing"]),
        id,
    })
}

fn price(p: &Value) -> Option<ModelPrice> {
    if let (Some(input), Some(output)) = (per_million(&p["prompt"]), per_million(&p["completion"]))
    {
        return Some(ModelPrice {
            input,
            output,
            cache_read: per_million(&p["input_cache_read"]),
            cache_write: per_million(&p["input_cache_write"]),
        });
    }
    let (input, output) = (p["input"].as_f64()?, p["output"].as_f64()?);
    (input + output > 0.0).then_some(ModelPrice {
        input,
        output,
        cache_read: p["cached_input"].as_f64().filter(|c| *c > 0.0),
        cache_write: None,
    })
}

async fn local_json(http: &Client, cfg: &ProviderConfig, path: &str) -> Option<Value> {
    let mut url = url::Url::parse(&cfg.base_url).ok()?;
    url.set_path(path);
    let mut rb = http.get(url).timeout(Duration::from_secs(3));
    if let Some(k) = &cfg.api_key {
        rb = rb.bearer_auth(k);
    }
    let resp = rb.send().await.ok()?.error_for_status().ok()?;
    resp.json().await.ok()
}

async fn local_details(http: &Client, cfg: &ProviderConfig, drafts: &mut Vec<Draft>) {
    if let Some(v) = local_json(http, cfg, "/api/v0/models").await {
        let known: HashMap<&str, &Value> = v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| Some((m["id"].as_str()?, m)))
            .collect();
        drafts.retain(|d| {
            known
                .get(d.id.as_str())
                .is_none_or(|m| m["type"] != "embeddings")
        });
        for d in drafts.iter_mut() {
            let Some(m) = known.get(d.id.as_str()) else {
                continue;
            };
            d.context = m["loaded_context_length"]
                .as_i64()
                .or_else(|| m["max_context_length"].as_i64())
                .or(d.context);
            d.vision = m["type"].as_str().map(|t| t == "vlm").or(d.vision);
            d.tools = m["capabilities"]
                .as_array()
                .map(|c| c.iter().any(|x| x == "tool_use"))
                .or(d.tools);
        }
        if !known.is_empty() {
            return;
        }
    }
    if let Some(v) = local_json(http, cfg, "/props").await {
        for d in drafts.iter_mut() {
            d.context = v["default_generation_settings"]["n_ctx"]
                .as_i64()
                .or(d.context);
            d.vision = v["modalities"]["vision"].as_bool().or(d.vision);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(chunks: &[&str]) -> (String, String) {
        let mut s = ThinkSplitter::default();
        let mut text = String::new();
        let mut think = String::new();
        let mut pieces = Vec::new();
        for c in chunks {
            pieces.extend(s.feed(c));
        }
        pieces.extend(s.finish());
        for p in pieces {
            match p {
                Piece::Text(t) => text.push_str(&t),
                Piece::Think(t) => think.push_str(&t),
                Piece::ThinkEnd => think.push('|'),
            }
        }
        (text, think)
    }

    #[test]
    fn splits_think_tags_across_chunks() {
        let (text, think) = collect(&["<thi", "nk>reason", "ing</th", "ink>answer"]);
        assert_eq!(think, "reasoning|");
        assert_eq!(text, "answer");
    }

    #[test]
    fn passes_plain_text() {
        let (text, think) = collect(&["a < b and ", "c <t"]);
        assert_eq!(text, "a < b and c <t");
        assert!(think.is_empty());
    }

    fn cfg(url: &str) -> ProviderConfig {
        ProviderConfig {
            id: "p".into(),
            kind: crate::domain::ProviderKind::OpenaiCompat,
            base_url: url.into(),
            api_key: None,
            headers: Vec::new(),
        }
    }

    fn request(model: &str, effort: Effort, messages: Vec<WireMessage>) -> ChatRequest {
        ChatRequest {
            model: model.into(),
            system: String::new(),
            messages,
            tools: Vec::new(),
            effort,
            max_tokens: 1000,
            context_window: 32_768,
            custom_window: false,
            text_tools: false,
            session: None,
        }
    }

    fn body(url: &str, model: &str, effort: Effort) -> Value {
        build_body(
            &cfg(url),
            &request(model, effort, Vec::new()),
            Quirks::default(),
        )
    }

    #[test]
    fn thinking_is_asked_for_the_way_each_provider_wants() {
        let b = body("https://openrouter.ai/api/v1", "x/y", Effort::Xhigh);
        assert_eq!(b["reasoning"]["effort"], "xhigh");
        assert!(b.get("cache_control").is_none());
        let b = body(
            "https://openrouter.ai/api/v1",
            "anthropic/claude",
            Effort::Off,
        );
        assert_eq!(b["reasoning"]["enabled"], false);
        assert_eq!(b["cache_control"]["type"], "ephemeral");

        let deepseek = "https://api.deepseek.com/v1";
        let b = body(deepseek, "deepseek-v4-pro", Effort::Off);
        assert_eq!(b["thinking"]["type"], "disabled");
        assert!(b.get("reasoning_effort").is_none());
        let b = body(deepseek, "deepseek-v4-pro", Effort::Max);
        assert_eq!(b["thinking"]["type"], "enabled");
        assert_eq!(b["reasoning_effort"], "max");

        let groq = "https://api.groq.com/openai/v1";
        let b = body(groq, "openai/gpt-oss-120b", Effort::Medium);
        assert_eq!(b["reasoning_effort"], "medium");
        let b = body(groq, "allam-2-7b", Effort::Medium);
        assert!(b.get("reasoning_effort").is_none());

        let b = body("http://localhost:9/v1", "my-model", Effort::Max);
        assert_eq!(b["reasoning_effort"], "high");
        assert_eq!(b["max_tokens"], 1000);
        let b = body("https://api.openai.com/v1", "gpt-5.5", Effort::Low);
        assert_eq!(b["max_completion_tokens"], 1000);
    }

    #[test]
    fn rejected_fields_are_left_out_on_the_next_try() {
        let mut q = Quirks::default();
        assert!(!q.relax("500 max_tokens"));
        assert!(!q.relax("400 max_tokens is too large for the maximum context length"));
        assert!(q.relax(
            "400 Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens' instead."
        ));
        assert!(q.relax("422 stream_options: extra fields not permitted"));
        assert!(q.relax("400 property 'reasoning_effort' is unsupported"));
        assert!(!q.relax("400 property 'reasoning_effort' is unsupported"));
        let b = build_body(
            &cfg("http://localhost:9/v1"),
            &request("m", Effort::High, Vec::new()),
            q,
        );
        assert_eq!(b["max_completion_tokens"], 1000);
        for gone in ["max_tokens", "stream_options", "reasoning_effort"] {
            assert!(b.get(gone).is_none(), "{gone}");
        }
    }

    #[test]
    fn reasoning_goes_back_only_within_the_current_turn() {
        let user = |t: &str| WireMessage {
            role: WireRole::User,
            parts: vec![WirePart::Text(t.into())],
        };
        let turn = |opaque: Value| WireMessage {
            role: WireRole::Assistant,
            parts: vec![
                WirePart::Thinking {
                    text: "because".into(),
                    opaque: Some(opaque),
                },
                WirePart::ToolCall {
                    id: "1".into(),
                    name: "glob".into(),
                    input: json!({}),
                    opaque: None,
                },
            ],
        };
        let messages = [
            user("one"),
            turn(json!({ "field": "reasoning_content" })),
            user("two"),
            turn(json!({ "field": "reasoning_content" })),
            turn(json!({ "details": [{ "type": "reasoning.text", "text": "x" }] })),
        ];
        let out = convert_messages("", &messages, true);
        assert!(out[1].get("reasoning_content").is_none());
        assert_eq!(out[3]["reasoning_content"], "because");
        assert_eq!(out[4]["reasoning_details"][0]["text"], "x");
        let out = convert_messages("", &messages, false);
        assert!(out[3].get("reasoning_content").is_none());
    }

    #[test]
    fn reasoning_details_are_joined() {
        let mut r = Reasoning::default();
        let first = json!({ "reasoning": "a", "reasoning_details": [
            { "type": "reasoning.text", "index": 0, "text": "a", "signature": null }] });
        let second = json!({ "reasoning_details": [
            { "type": "reasoning.text", "index": 0, "text": "b", "signature": "sig" },
            { "type": "reasoning.encrypted", "index": 1, "data": "zz" }] });
        assert_eq!(r.absorb(&first).as_deref(), Some("a"));
        assert_eq!(r.absorb(&second), None);
        let details = &r.take().unwrap()["details"];
        assert_eq!(details.as_array().unwrap().len(), 2);
        assert_eq!(details[0]["text"], "ab");
        assert_eq!(details[0]["signature"], "sig");
    }

    #[test]
    fn model_lists_from_different_servers() {
        let or = parse_model(&json!({
            "id": "a/b", "name": "A: B", "context_length": 200000,
            "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["text"] },
            "pricing": { "prompt": "0.000001", "completion": "0.000005", "input_cache_read": "0.0000001" },
            "supported_parameters": ["tools", "reasoning"],
            "top_provider": { "max_completion_tokens": 64000 },
            "reasoning": { "mandatory": true, "supported_efforts": ["high", "low"] }
        }))
        .unwrap();
        assert_eq!((or.context, or.output), (Some(200_000), Some(64_000)));
        assert_eq!((or.tools, or.vision), (Some(true), Some(true)));
        assert_eq!(or.efforts, Some(vec![Effort::Low, Effort::High]));
        let p = or.price.unwrap();
        assert_eq!((p.input, p.output, p.cache_read), (1.0, 5.0, Some(0.1)));

        let mistral = parse_model(&json!({
            "id": "m", "max_context_length": 131072,
            "capabilities": { "completion_chat": true, "function_calling": false, "vision": true }
        }))
        .unwrap();
        assert_eq!((mistral.tools, mistral.vision), (Some(false), Some(true)));
        let vllm = parse_model(&json!({ "id": "m", "max_model_len": 8192 })).unwrap();
        assert_eq!(vllm.context, Some(8192));

        for hidden in [
            json!({ "id": "whisper-large" }),
            json!({ "id": "x", "active": false }),
            json!({ "id": "x", "type": "image" }),
            json!({ "id": "x", "architecture": { "output_modalities": ["image"] } }),
        ] {
            assert!(parse_model(&hidden).is_none());
        }
    }
}
