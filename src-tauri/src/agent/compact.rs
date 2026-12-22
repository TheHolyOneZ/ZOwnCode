use std::sync::Arc;

use tauri::AppHandle;

use super::side;
use crate::domain::{Message, Part, ProviderKind, Role};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::providers::{self, WireMessage, WirePart};
use crate::state::AppState;

pub fn estimate_tokens(system: &str, wire: &[WireMessage]) -> usize {
    let parts = wire.iter().flat_map(|m| &m.parts).map(part_chars);
    (system.len() + parts.sum::<usize>()) / 4
}

pub fn part_chars(part: &WirePart) -> usize {
    match part {
        WirePart::Text(t) => t.len(),
        WirePart::Thinking { text, .. } => text.len(),
        WirePart::ToolCall { input, .. } => input.to_string().len() + 40,
        WirePart::ToolResult { content, .. } => content.len() + 20,
        WirePart::Image { .. } => 6000,
    }
}

fn transcript(messages: &[Message]) -> String {
    let mut out = String::new();
    for m in messages {
        let who = if m.role == Role::User {
            "User"
        } else {
            "Assistant"
        };
        for p in &m.parts {
            match p {
                Part::Text { text } => out.push_str(&format!("{who}: {}\n\n", text.trim())),
                Part::File { path, .. } => out.push_str(&format!("{who} attached {path}\n")),
                Part::Step { title, .. } => out.push_str(&format!("[workflow step: {title}]\n")),
                Part::Media { kind, file, .. } => {
                    out.push_str(&format!("[ZOwnCode made a {}: {file}]\n", kind.word()))
                }
                Part::Tool { call } => {
                    let input = call.input.to_string();
                    let input: String = input.chars().take(300).collect();
                    out.push_str(&format!("[tool {} {input}]\n", call.name));
                    if let Some(o) = &call.output {
                        let o: String = o.chars().take(500).collect();
                        out.push_str(&format!("[result] {o}\n"));
                    }
                    if let Some(e) = &call.error {
                        out.push_str(&format!("[error] {e}\n"));
                    }
                }
                _ => {}
            }
        }
    }
    if out.len() > 120_000 {
        let cut = out.len() - 120_000;
        let cut = out.ceil_char_boundary(cut);
        out = out[cut..].to_string();
    }
    out
}

const SYSTEM: &str = "You compress a conversation between a user and their coding assistant so the assistant can \
continue it with much less context. Write a summary that keeps everything needed to carry on:
- the user's goals and requirements, including preferences they stated
- decisions made and why
- files created or changed, with exact paths and the gist of each change
- commands run and their outcomes, especially failures still unresolved
- the current state: what is done, what is in progress, and the next step
Keep identifiers, paths, names and numbers exact. Use short headed sections and bullets. No preamble.";

pub async fn compact(
    state: &Arc<AppState>,
    app: &AppHandle,
    chat_id: &str,
    keep: usize,
    focus: Option<&str>,
) -> AppResult<bool> {
    let chat = state.db.get_chat(chat_id)?;
    if state
        .db
        .get_provider(&chat.model.provider_id)
        .is_ok_and(|p| p.kind == ProviderKind::Acp)
    {
        return Err(AppError::invalid(
            "This agent looks after its own context, so there is nothing to compact here.",
        ));
    }
    let messages = state.db.list_messages(chat_id)?;
    let fresh: Vec<&Message> = messages
        .iter()
        .filter(|m| chat.summary_upto.is_none_or(|u| m.created_at > u))
        .collect();
    if fresh.len() <= keep + 1 {
        return Ok(false);
    }
    let mut split = fresh.len() - keep;
    while split > 0 && fresh[split].role != Role::User {
        split -= 1;
    }
    if split == 0 {
        return Ok(false);
    }
    let older: Vec<Message> = fresh[..split].iter().map(|m| (*m).clone()).collect();
    let upto = older.last().map(|m| m.created_at).unwrap_or(0);

    let mut input = String::new();
    if let Some(prev) = &chat.summary {
        input.push_str(&format!(
            "Summary of the conversation before this part:\n{prev}\n\n"
        ));
    }
    input.push_str("Conversation to summarize:\n\n");
    input.push_str(&transcript(&older));
    if let Some(focus) = focus.map(str::trim).filter(|f| !f.is_empty()) {
        input.push_str(&format!(
            "\nThe user asks you to keep this in particular: {focus}\n"
        ));
    }

    let model = super::failover::available(state, &chat.model);
    let cfg = state.provider_config(&model.provider_id)?;
    let req = side::request(state, &cfg, &model.model_id, SYSTEM, input, 4_000);
    let summary = providers::complete_text(&state.http, &cfg, &req)
        .await
        .map_err(|e| {
            AppError::new(
                e.kind,
                format!("Couldn't compact the conversation: {}", e.message),
            )
        })?;
    let summary = summary.trim();
    if summary.is_empty() {
        return Ok(false);
    }
    state.db.set_chat_summary(chat_id, summary, upto)?;
    let mut updated = state.db.get_chat(chat_id)?;
    updated.status = state.runs.status(chat_id);
    emit(app, AgentEvent::ChatUpdated { chat: updated });
    Ok(true)
}
