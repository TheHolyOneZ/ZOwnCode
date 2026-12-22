use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use super::context::Section;
use super::setup::Setup;
use super::{Earlier, budget, phase_for};
use crate::domain::{Chat, ChatMode, Part, ProviderKind, Role};
use crate::error::AppResult;
use crate::providers::{WireMessage, WirePart, WireRole};
use crate::state::AppState;

const LISTED: usize = 5;
const WORTH_LISTING: usize = 400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ContextKind {
    Instructions,
    Tools,
    Servers,
    Rules,
    Skills,
    Memories,
    Summary,
    Messages,
    Thinking,
    Files,
    Results,
}

const ORDER: &[ContextKind] = &[
    ContextKind::Instructions,
    ContextKind::Tools,
    ContextKind::Servers,
    ContextKind::Rules,
    ContextKind::Skills,
    ContextKind::Memories,
    ContextKind::Summary,
    ContextKind::Messages,
    ContextKind::Thinking,
    ContextKind::Files,
    ContextKind::Results,
];

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextGroup {
    pub kind: ContextKind,
    pub tokens: u64,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextItem {
    pub label: String,
    pub detail: String,
    pub tokens: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ContextReport {
    pub used: u64,
    pub measured: bool,
    #[ts(optional)]
    pub compacts_at: Option<u64>,
    pub groups: Vec<ContextGroup>,
    pub largest: Vec<ContextItem>,
    pub can_compact: bool,
}

#[derive(Default)]
struct Tally {
    groups: Vec<(ContextKind, usize, u32)>,
    items: Vec<ContextItem>,
}

impl Tally {
    fn add(&mut self, kind: ContextKind, chars: usize) {
        if chars == 0 {
            return;
        }
        match self.groups.iter_mut().find(|(k, ..)| *k == kind) {
            Some((_, size, count)) => {
                *size += chars;
                *count += 1;
            }
            None => self.groups.push((kind, chars, 1)),
        }
    }

    fn item(&mut self, label: String, detail: String, chars: usize) {
        if chars / 4 >= WORTH_LISTING {
            self.items.push(ContextItem {
                label,
                detail,
                tokens: (chars / 4) as u64,
            });
        }
    }

    fn history(&mut self, wire: &[WireMessage]) {
        let mut about = std::collections::HashMap::new();
        for m in wire {
            for p in &m.parts {
                let chars = super::compact::part_chars(p);
                match p {
                    WirePart::Text(t) if t.starts_with("<conversation_summary>") => {
                        self.add(ContextKind::Summary, chars)
                    }
                    WirePart::Text(t) if t.starts_with("<file path=\"") => {
                        self.add(ContextKind::Files, chars);
                        let path = t["<file path=\"".len()..].split('"').next().unwrap_or("");
                        self.item("Attached file".into(), path.into(), chars);
                    }
                    WirePart::Text(t) => {
                        self.add(ContextKind::Messages, chars);
                        let who = if m.role == WireRole::User {
                            "Your message"
                        } else {
                            "Reply"
                        };
                        self.item(who.into(), first_words(t), chars);
                    }
                    WirePart::Thinking { .. } => self.add(ContextKind::Thinking, chars),
                    WirePart::Image { .. } => self.add(ContextKind::Files, chars),
                    WirePart::ToolCall {
                        id, name, input, ..
                    } => {
                        about.insert(id.clone(), subject(input));
                        self.add(ContextKind::Results, chars);
                        self.item(name.clone(), subject(input), chars);
                    }
                    WirePart::ToolResult { call_id, name, .. } => {
                        self.add(ContextKind::Results, chars);
                        let detail = about.get(call_id).cloned().unwrap_or_default();
                        self.item(name.clone(), detail, chars);
                    }
                }
            }
        }
    }

    fn finish(mut self, measured: Option<u64>) -> (u64, Vec<ContextGroup>, Vec<ContextItem>) {
        let guess: u64 = self.groups.iter().map(|(_, c, _)| (*c / 4) as u64).sum();
        let used = measured.unwrap_or(guess);
        let scale = |tokens: u64| {
            if guess == 0 {
                tokens
            } else {
                (tokens as f64 * used as f64 / guess as f64).round() as u64
            }
        };
        let groups = ORDER
            .iter()
            .filter_map(|kind| self.groups.iter().find(|(k, ..)| k == kind))
            .map(|(kind, chars, count)| ContextGroup {
                kind: *kind,
                tokens: scale((*chars / 4) as u64),
                count: *count,
            })
            .collect();
        self.items.sort_by_key(|i| std::cmp::Reverse(i.tokens));
        self.items.truncate(LISTED);
        for i in &mut self.items {
            i.tokens = scale(i.tokens);
        }
        (used, groups, self.items)
    }
}

fn first_words(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let short: String = line.trim().chars().take(60).collect();
    if short.len() < line.trim().len() {
        format!("{}…", short.trim_end())
    } else {
        short
    }
}

fn subject(input: &serde_json::Value) -> String {
    ["path", "command", "pattern", "query", "url", "name", "task"]
        .iter()
        .find_map(|k| input[*k].as_str())
        .map(first_words)
        .unwrap_or_default()
}

pub async fn report(state: &Arc<AppState>, chat: &Chat) -> AppResult<ContextReport> {
    let messages = state.db.list_messages(&chat.id).unwrap_or_default();
    let last = messages.iter().rev().find_map(|m| {
        (m.role == Role::Assistant
            && m.provider_id.as_deref() == Some(chat.model.provider_id.as_str()))
        .then(|| m.usage.as_ref()?.context_tokens)
        .flatten()
        .map(|n| (m.created_at, n))
    });
    let measured = last
        .filter(|(at, _)| chat.summary_upto.is_none_or(|u| *at > u))
        .map(|(_, n)| n);
    let phase = phase_for(state, &chat.model, chat.effort)?;
    let agent = phase.cfg.kind == ProviderKind::Acp;
    if agent || chat.mode == ChatMode::Native {
        return Ok(ContextReport {
            used: measured.unwrap_or(0),
            measured: measured.is_some(),
            compacts_at: None,
            groups: Vec::new(),
            largest: Vec::new(),
            can_compact: false,
        });
    }
    let setup = Setup::gather(state, chat, &phase).await;
    let (sections, tools, more) = setup.now(chat);
    let mut tally = Tally::default();
    for (section, text) in &sections {
        tally.add(
            match section {
                Section::Base => ContextKind::Instructions,
                Section::Rules => ContextKind::Rules,
                Section::Skills => ContextKind::Skills,
                Section::Memories => ContextKind::Memories,
            },
            text.len(),
        );
    }
    for t in &tools {
        let chars = t.name.len() + t.description.len() + t.schema.to_string().len();
        let kind = if setup.is_server_tool(&t.name) {
            ContextKind::Servers
        } else {
            ContextKind::Tools
        };
        tally.add(kind, chars);
    }
    tally.add(ContextKind::Servers, more.len());
    let earlier = Earlier::load(state, chat, &setup.skills, None, "", &phase.cfg.id);
    if let Ok(earlier) = &earlier {
        tally.history(&earlier.messages);
    }
    let (used, groups, largest) = tally.finish(measured);
    let turns = messages
        .iter()
        .filter(|m| chat.summary_upto.is_none_or(|u| m.created_at > u))
        .filter(|m| !m.parts.iter().all(|p| matches!(p, Part::Error { .. })))
        .count();
    Ok(ContextReport {
        used,
        measured: measured.is_some(),
        compacts_at: Some(budget::compacts_at(phase.context_window, phase.max_output) as u64),
        groups,
        largest,
        can_compact: turns > 3,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_add_up_to_what_the_provider_counted() {
        let mut t = Tally::default();
        t.add(ContextKind::Tools, 4_000);
        t.history(&[
            WireMessage {
                role: WireRole::User,
                parts: vec![
                    WirePart::Text("hello ".repeat(400)),
                    WirePart::Text(format!("<file path=\"a.rs\">\n{}", "x".repeat(8_000))),
                ],
            },
            WireMessage {
                role: WireRole::User,
                parts: vec![WirePart::ToolResult {
                    call_id: "1".into(),
                    name: "read_file".into(),
                    content: "y".repeat(12_000),
                    is_error: false,
                }],
            },
        ]);
        let (used, groups, largest) = t.finish(Some(20_000));
        assert_eq!(used, 20_000);
        let sum: u64 = groups.iter().map(|g| g.tokens).sum();
        assert!(sum.abs_diff(20_000) < 10, "{sum}");
        assert_eq!(largest[0].label, "read_file");
        assert_eq!(largest[1].detail, "a.rs");
        assert_eq!(
            groups.iter().map(|g| g.kind).collect::<Vec<_>>(),
            [
                ContextKind::Tools,
                ContextKind::Messages,
                ContextKind::Files,
                ContextKind::Results
            ]
        );
    }
}
