use reqwest::Client;
use serde_json::{Value, json};

use super::{
    ChatRequest, EventTx, ProviderConfig, StopReason, StreamEvent, ToolSpec, WireMessage, WirePart,
    parse_tool_json, send,
};
use crate::error::AppResult;
use crate::util::new_id;

const OPEN: &str = "<tool_call>";
const CLOSE: &str = "</tool_call>";

pub fn rejects_tools(message: &str) -> bool {
    let m = message.to_ascii_lowercase();
    [
        "does not support tools",
        "does not support tool",
        "tool use is not supported",
        "support tool use",
        "tools are not supported",
        "tools is not supported",
        "function calling is not supported",
        "does not support function calling",
    ]
    .iter()
    .any(|k| m.contains(k))
}

fn guide(tools: &[ToolSpec]) -> String {
    let mut s = String::from(
        "\n\n<tool_use>\nYou can use tools. To call one, write exactly this, with valid JSON on one line, and then stop \
         writing:\n<tool_call>{\"name\": \"tool_name\", \"arguments\": {\"key\": \"value\"}}</tool_call>\nYou may write several \
         tool_call blocks in a row when the calls don't depend on each other. The results come back in the next \
         message inside <tool_response> tags. Never write a tool_response yourself, and never describe a call you \
         did not make. When you need no tool, answer normally.\n\nTools:\n",
    );
    for t in tools {
        s.push_str(&format!(
            "- {}: {}\n  {}\n",
            t.name, t.description, t.schema
        ));
    }
    s.push_str("</tool_use>");
    s
}

fn as_text(req: &ChatRequest) -> ChatRequest {
    let messages = req
        .messages
        .iter()
        .map(|m| WireMessage {
            role: m.role,
            parts: m
                .parts
                .iter()
                .map(|p| match p {
                    WirePart::ToolCall { name, input, .. } => WirePart::Text(format!(
                        "{OPEN}{}{CLOSE}",
                        json!({ "name": name, "arguments": input })
                    )),
                    WirePart::ToolResult {
                        name,
                        content,
                        is_error,
                        ..
                    } => WirePart::Text(format!(
                        "<tool_response name=\"{name}\"{}>\n{content}\n</tool_response>",
                        if *is_error { " failed=\"true\"" } else { "" }
                    )),
                    other => other.clone(),
                })
                .collect(),
        })
        .map(join_text)
        .collect();
    ChatRequest {
        system: format!("{}{}", req.system, guide(&req.tools)),
        messages,
        tools: Vec::new(),
        ..req.clone()
    }
}

fn join_text(m: WireMessage) -> WireMessage {
    let mut parts: Vec<WirePart> = Vec::new();
    for p in m.parts {
        if let (Some(WirePart::Text(last)), WirePart::Text(next)) = (parts.last_mut(), &p) {
            last.push('\n');
            last.push_str(next);
        } else {
            parts.push(p);
        }
    }
    WireMessage {
        role: m.role,
        parts,
    }
}

#[derive(Default)]
struct Splitter {
    pending: String,
    calls: usize,
    done: bool,
}

#[derive(Debug, PartialEq)]
enum Piece {
    Text(String),
    Call { name: String, input: Value },
}

impl Splitter {
    fn feed(&mut self, chunk: &str) -> Vec<Piece> {
        if self.done {
            return Vec::new();
        }
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.pending.find(OPEN) else {
                let keep = partial_tag(&self.pending);
                let ready: String = self.pending.drain(..self.pending.len() - keep).collect();
                self.push_text(ready, &mut out);
                return out;
            };
            let before: String = self.pending.drain(..start).collect();
            self.push_text(before, &mut out);
            if self.done {
                return out;
            }
            let Some(end) = self.pending.find(CLOSE) else {
                return out;
            };
            let body = self.pending[OPEN.len()..end].to_string();
            self.pending.drain(..end + CLOSE.len());
            self.push_call(&body, &mut out);
        }
    }

    fn finish(&mut self) -> Vec<Piece> {
        let rest = std::mem::take(&mut self.pending);
        let mut out = Vec::new();
        match rest.strip_prefix(OPEN) {
            _ if self.done => {}
            Some(body) => self.push_call(body, &mut out),
            None => self.push_text(rest, &mut out),
        }
        out
    }

    fn push_text(&mut self, text: String, out: &mut Vec<Piece>) {
        if self.calls > 0 {
            if !text.trim().is_empty() {
                self.done = true;
            }
        } else if !text.is_empty() {
            out.push(Piece::Text(text));
        }
    }

    fn push_call(&mut self, body: &str, out: &mut Vec<Piece>) {
        let body = body
            .trim()
            .trim_start_matches("```json")
            .trim_matches('`')
            .trim();
        let v = parse_tool_json(body);
        let input = match v.get("arguments").or_else(|| v.get("parameters")) {
            Some(Value::String(s)) => parse_tool_json(s),
            Some(other) => other.clone(),
            None => json!({}),
        };
        match v.get("name").and_then(Value::as_str) {
            Some(name) => {
                self.calls += 1;
                out.push(Piece::Call {
                    name: name.to_string(),
                    input,
                });
            }
            None => out.push(Piece::Text(format!("{OPEN}{body}{CLOSE}"))),
        }
    }
}

fn partial_tag(s: &str) -> usize {
    (1..OPEN.len())
        .rev()
        .find(|n| {
            s.len() >= *n && s.is_char_boundary(s.len() - n) && OPEN.starts_with(&s[s.len() - n..])
        })
        .unwrap_or(0)
}

fn emit(tx: &EventTx, pieces: Vec<Piece>) -> AppResult<()> {
    for p in pieces {
        match p {
            Piece::Text(t) => {
                send(tx, StreamEvent::Text(t))?;
            }
            Piece::Call { name, input } => {
                let id = new_id();
                send(
                    tx,
                    StreamEvent::ToolStart {
                        id: id.clone(),
                        name,
                    },
                )?;
                send(
                    tx,
                    StreamEvent::ToolEnd {
                        id,
                        input,
                        opaque: None,
                    },
                )?;
            }
        }
    }
    Ok(())
}

pub async fn stream(
    http: &Client,
    cfg: &ProviderConfig,
    req: &ChatRequest,
    tx: EventTx,
) -> AppResult<()> {
    let plain = as_text(req);
    let (inner, mut events) = tokio::sync::mpsc::unbounded_channel();
    let forward = async {
        let mut splitter = Splitter::default();
        while let Some(ev) = events.recv().await {
            match ev {
                StreamEvent::Text(t) => emit(&tx, splitter.feed(&t))?,
                StreamEvent::Stop(stop) => {
                    emit(&tx, splitter.finish())?;
                    let stop = if splitter.calls > 0 && stop == StopReason::EndTurn {
                        StopReason::ToolUse
                    } else {
                        stop
                    };
                    send(&tx, StreamEvent::Stop(stop))?;
                }
                other => {
                    send(&tx, other)?;
                }
            }
        }
        AppResult::Ok(())
    };
    let (sent, forwarded) = tokio::join!(super::dispatch(http, cfg, &plain, inner), forward);
    sent.and(forwarded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::WireRole;

    fn run(chunks: &[&str]) -> (Vec<Piece>, usize) {
        let mut s = Splitter::default();
        let mut out = Vec::new();
        for c in chunks {
            out.extend(s.feed(c));
        }
        out.extend(s.finish());
        (out, s.calls)
    }

    #[test]
    fn finds_calls_split_across_chunks() {
        let (out, calls) = run(&[
            "Let me look. <tool",
            "_call>{\"name\": \"read_file\", \"argu",
            "ments\": {\"path\": \"a.rs\"}}</tool_call>\n<tool_call>",
            "{\"name\":\"glob\",\"arguments\":{\"pattern\":\"*\"}}</tool_call>",
        ]);
        assert_eq!(calls, 2);
        assert_eq!(out[0], Piece::Text("Let me look. ".into()));
        assert_eq!(
            out[1],
            Piece::Call {
                name: "read_file".into(),
                input: json!({"path": "a.rs"})
            }
        );
    }

    #[test]
    fn drops_invented_results_and_survives_a_missing_end() {
        let (out, _) = run(&[
            "<tool_call>{\"name\":\"glob\",\"arguments\":{}}</tool_call>\n<tool_response>made up</tool_response><tool_call>{\"name\":\"x\"}</tool_call>",
        ]);
        assert_eq!(out.len(), 1);
        let (out, calls) =
            run(&["<tool_call>{\"name\":\"glob\",\"arguments\":{\"pattern\":\"*\"}}"]);
        assert_eq!((out.len(), calls), (1, 1));
    }

    #[test]
    fn leaves_ordinary_text_alone() {
        let (out, calls) = run(&["a < b, <tool", "s> are <b>nice</b>"]);
        assert_eq!(calls, 0);
        let text: String = out
            .iter()
            .map(|p| match p {
                Piece::Text(t) => t.as_str(),
                _ => "",
            })
            .collect();
        assert_eq!(text, "a < b, <tools> are <b>nice</b>");
    }

    #[test]
    fn recognizes_refusals_of_tools() {
        assert!(rejects_tools(
            "400 registry.ollama.ai/library/gemma2:2b does not support tools"
        ));
        assert!(rejects_tools(
            "404 No endpoints found that support tool use."
        ));
        assert!(!rejects_tools("400 invalid tool schema"));
    }

    #[test]
    fn history_becomes_plain_text() {
        let req = ChatRequest {
            model: "m".into(),
            system: "sys".into(),
            messages: vec![
                WireMessage {
                    role: WireRole::Assistant,
                    parts: vec![
                        WirePart::Text("ok".into()),
                        WirePart::ToolCall {
                            id: "1".into(),
                            name: "glob".into(),
                            input: json!({"pattern": "*"}),
                            opaque: None,
                        },
                    ],
                },
                WireMessage {
                    role: WireRole::User,
                    parts: vec![WirePart::ToolResult {
                        call_id: "1".into(),
                        name: "glob".into(),
                        content: "a.rs".into(),
                        is_error: false,
                    }],
                },
            ],
            tools: vec![ToolSpec {
                name: "glob".into(),
                description: "Find files".into(),
                schema: json!({"type": "object"}),
            }],
            effort: crate::domain::Effort::Off,
            max_tokens: 100,
            context_window: 32_768,
            custom_window: false,
            text_tools: true,
            session: None,
        };
        let plain = as_text(&req);
        assert!(plain.tools.is_empty() && plain.system.contains("- glob: Find files"));
        assert!(
            matches!(&plain.messages[0].parts[..], [WirePart::Text(t)] if t.starts_with("ok\n<tool_call>"))
        );
        assert!(matches!(&plain.messages[1].parts[0], WirePart::Text(t) if t.contains("a.rs")));
    }
}
