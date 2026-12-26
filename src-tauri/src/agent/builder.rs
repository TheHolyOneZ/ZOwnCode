use std::collections::HashMap;
use std::time::Instant;

use serde_json::Value;

use crate::domain::{Message, Part, ToolCall, ToolStatus};

pub struct MessageBuilder {
    pub msg: Message,
    started: Instant,
    thinking_since: Option<Instant>,
    tool_json: HashMap<String, String>,
    pub saved_at: Option<Instant>,
    pub context_tokens: Option<u64>,
    pub text_tools: bool,
}

pub struct Mark {
    parts: usize,
    last_text: Option<usize>,
}

impl MessageBuilder {
    pub fn new(msg: Message) -> Self {
        Self {
            msg,
            started: Instant::now(),
            thinking_since: None,
            tool_json: HashMap::new(),
            saved_at: None,
            context_tokens: None,
            text_tools: false,
        }
    }

    pub fn mark(&self) -> Mark {
        Mark {
            parts: self.msg.parts.len(),
            last_text: match self.msg.parts.last() {
                Some(Part::Text { text }) => Some(text.len()),
                _ => None,
            },
        }
    }

    pub fn rollback(&mut self, mark: &Mark) {
        self.msg.parts.truncate(mark.parts);
        if let (Some(len), Some(Part::Text { text })) = (mark.last_text, self.msg.parts.last_mut())
        {
            text.truncate(len);
        }
        self.thinking_since = None;
        self.tool_json.clear();
    }

    pub fn repeats(&self, id: &str) -> usize {
        let calls: Vec<&ToolCall> = self
            .msg
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Tool { call } => Some(call),
                _ => None,
            })
            .collect();
        let Some(at) = calls.iter().position(|c| c.id == id) else {
            return 0;
        };
        calls[..=at]
            .iter()
            .rev()
            .take_while(|c| c.name == calls[at].name && c.input == calls[at].input)
            .count()
    }

    pub fn text(&mut self, t: &str) -> Option<u64> {
        let closed = self.close_thinking(None);
        match self.msg.parts.last_mut() {
            Some(Part::Text { text }) => text.push_str(t),
            _ => self.msg.parts.push(Part::Text {
                text: t.to_string(),
            }),
        }
        closed
    }

    pub fn thinking(&mut self, t: &str) {
        match self.msg.parts.last_mut() {
            Some(Part::Thinking {
                text,
                streaming: Some(true),
                ..
            }) => text.push_str(t),
            _ => {
                self.thinking_since = Some(Instant::now());
                self.msg.parts.push(Part::Thinking {
                    text: t.to_string(),
                    duration_ms: None,
                    streaming: Some(true),
                    opaque: None,
                });
            }
        }
    }

    pub fn close_thinking(&mut self, opaque: Option<Value>) -> Option<u64> {
        let since = self.thinking_since.take()?;
        let ms = since.elapsed().as_millis() as u64;
        for p in self.msg.parts.iter_mut().rev() {
            if let Part::Thinking {
                streaming,
                duration_ms,
                opaque: o,
                ..
            } = p
                && *streaming == Some(true)
            {
                *streaming = None;
                *duration_ms = Some(ms);
                if opaque.is_some() {
                    *o = opaque;
                }
                break;
            }
        }
        Some(ms)
    }

    pub fn thinking_end(&mut self, opaque: Option<Value>) -> Option<u64> {
        if self.thinking_since.is_some() {
            return self.close_thinking(opaque);
        }
        if opaque.is_some() {
            self.msg.parts.push(Part::Thinking {
                text: String::new(),
                duration_ms: Some(0),
                streaming: None,
                opaque,
            });
        }
        None
    }

    pub fn tool_start(&mut self, id: &str, name: &str) -> ToolCall {
        self.close_thinking(None);
        let call = ToolCall {
            id: id.to_string(),
            name: name.to_string(),
            input: Value::Object(Default::default()),
            status: ToolStatus::Streaming,
            output: None,
            error: None,
            duration_ms: None,
            meta: None,
            checks: None,
            opaque: None,
            cut: None,
        };
        self.msg.parts.push(Part::Tool { call: call.clone() });
        call
    }

    pub fn tool_delta(&mut self, id: &str, json: &str) {
        self.tool_json
            .entry(id.to_string())
            .or_default()
            .push_str(json);
    }

    pub fn tool_end(&mut self, id: &str, input: Value, opaque: Option<Value>) -> Option<ToolCall> {
        if self.tool_mut(id).is_none() {
            self.tool_start(
                id,
                input
                    .get("__name")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown"),
            );
        }
        let call = self.tool_mut(id)?;
        call.input = input;
        call.opaque = opaque;
        call.status = ToolStatus::Running;
        Some(call.clone())
    }

    pub fn tool_mut(&mut self, id: &str) -> Option<&mut ToolCall> {
        self.msg.parts.iter_mut().rev().find_map(|p| match p {
            Part::Tool { call } if call.id == id => Some(call),
            _ => None,
        })
    }

    pub fn pending_calls(&self) -> Vec<ToolCall> {
        self.msg
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Tool { call } if call.status == ToolStatus::Running => Some(call.clone()),
                _ => None,
            })
            .collect()
    }

    pub fn seal(&mut self) {
        self.close_thinking(None);
        self.msg.duration_ms = Some(self.started.elapsed().as_millis() as i64);
        for p in &mut self.msg.parts {
            if let Part::Tool { call } = p
                && matches!(
                    call.status,
                    ToolStatus::Streaming | ToolStatus::Running | ToolStatus::PendingApproval
                )
            {
                call.status = ToolStatus::Error;
                call.error = Some("Stopped".into());
            }
        }
    }

    pub fn push_error(&mut self, message: String) {
        self.msg.parts.push(Part::Error { message });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Role;
    use serde_json::json;

    fn builder() -> MessageBuilder {
        MessageBuilder::new(Message {
            id: "m".into(),
            chat_id: "c".into(),
            role: Role::Assistant,
            parts: Vec::new(),
            model: None,
            provider_id: None,
            usage: None,
            created_at: 0,
            duration_ms: None,
        })
    }

    #[test]
    fn rollback_drops_only_the_failed_attempt() {
        let mut b = builder();
        b.text("Kept.");
        let mark = b.mark();
        b.text(" half a sen");
        b.thinking("hm");
        b.tool_start("t", "grep");
        b.rollback(&mark);
        assert!(matches!(b.msg.parts.as_slice(), [Part::Text { text }] if text == "Kept."));
        assert!(b.close_thinking(None).is_none());
    }

    #[test]
    fn a_finished_reply_knows_how_long_it_took() {
        let mut b = builder();
        assert_eq!(b.msg.duration_ms, None);
        std::thread::sleep(std::time::Duration::from_millis(15));
        b.seal();
        assert!(b.msg.duration_ms.is_some_and(|ms| (15..5000).contains(&ms)));
    }

    #[test]
    fn counts_identical_calls_in_a_row() {
        let mut b = builder();
        for (id, pattern) in [("1", "a"), ("2", "b"), ("3", "b"), ("4", "b")] {
            b.tool_start(id, "grep");
            b.tool_end(id, json!({ "pattern": pattern }), None);
        }
        assert_eq!(b.repeats("1"), 1);
        assert_eq!(b.repeats("2"), 1);
        assert_eq!(b.repeats("4"), 3);
        assert_eq!(b.repeats("missing"), 0);
    }
}
