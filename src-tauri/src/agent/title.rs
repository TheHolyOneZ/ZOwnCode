use std::sync::Arc;

use tauri::AppHandle;

use super::{DEFAULT_TITLE, side};
use crate::domain::{Chat, Message, Part, ProviderKind};
use crate::events::{AgentEvent, emit};
use crate::providers;
use crate::state::AppState;

fn text_of(message: &Message) -> String {
    let texts: Vec<&str> = message
        .parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    texts.join("\n")
}

fn provisional(request: &str) -> String {
    clean_title(&plain_title(request))
}

pub fn name_after_request(state: &AppState, app: &AppHandle, chat: &mut Chat, request: &Message) {
    let title = provisional(&text_of(request));
    if chat.title != DEFAULT_TITLE || title.is_empty() {
        return;
    }
    chat.title = title;
    if state.db.update_chat(chat).is_ok() {
        let mut chat = chat.clone();
        chat.status = state.runs.status(&chat.id);
        emit(app, AgentEvent::ChatUpdated { chat });
    }
}

fn unnamed(state: &AppState, chat: &Chat) -> bool {
    chat.title == DEFAULT_TITLE
        || state
            .db
            .first_request(&chat.id)
            .is_ok_and(|m| m.is_some_and(|m| provisional(&text_of(&m)) == chat.title))
}

pub async fn generate_title(state: Arc<AppState>, app: AppHandle, chat_id: String) {
    let Ok(chat) = state.db.get_chat(&chat_id) else {
        return;
    };
    if !unnamed(&state, &chat) {
        return;
    }
    let Ok(Some(request)) = state.db.first_request(&chat_id) else {
        return;
    };
    let first_user = text_of(&request);
    if first_user.trim().is_empty() {
        return;
    }
    let model = super::failover::available(&state, &chat.model);
    let Ok(cfg) = state.provider_config(&model.provider_id) else {
        return;
    };
    if cfg.kind == ProviderKind::Acp {
        return suggested(&state, &app, &chat_id, &plain_title(&first_user));
    }
    let snippet: String = first_user.chars().take(1500).collect();
    let req = side::request(
        &state,
        &cfg,
        &model.model_id,
        "You name conversations. Reply with a short title of 2 to 6 words in sentence case that says what the \
         conversation is about. No quotes, no trailing punctuation, nothing else.",
        format!("Conversation opener:\n\n{snippet}"),
        60,
    );
    match providers::complete_text(&state.http, &cfg, &req).await {
        Ok(raw) => suggested(&state, &app, &chat_id, &raw),
        Err(e) => log::warn!("title generation failed: {}", e.message),
    }
}

pub fn suggested(state: &AppState, app: &AppHandle, chat_id: &str, title: &str) {
    let title = clean_title(title);
    let Ok(mut chat) = state.db.get_chat(chat_id) else {
        return;
    };
    if title.is_empty() || !unnamed(state, &chat) {
        return;
    }
    chat.title = title;
    if state.db.update_chat(&chat).is_ok() {
        chat.status = state.runs.status(&chat.id);
        emit(app, AgentEvent::ChatUpdated { chat });
    }
}

fn plain_title(message: &str) -> String {
    let line = message
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let mut out = String::new();
    for word in line.split_whitespace() {
        if out.chars().count() + word.chars().count() > 46 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        line.chars().take(46).collect()
    } else {
        out
    }
}

fn clean_title(raw: &str) -> String {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let t = line
        .trim_matches(|c: char| c == '"' || c == '\'' || c == '*' || c == '#' || c.is_whitespace());
    let t = t.trim_end_matches(['.', '!', '?', ':']);
    t.chars().take(60).collect::<String>().trim().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn titles_are_cleaned() {
        assert_eq!(
            super::clean_title("\"Fix the login bug.\"\n"),
            "Fix the login bug"
        );
        assert_eq!(
            super::plain_title("\nPlease make the settings screen easier to use on small windows"),
            "Please make the settings screen easier to use"
        );
        assert_eq!(
            super::provisional("Two tests fail on the Hamburg table. Can you fix them?"),
            "Two tests fail on the Hamburg table. Can you"
        );
        assert_eq!(super::provisional("  \n"), "");
        assert_eq!(
            super::clean_title("\n## Rust async cancellation"),
            "Rust async cancellation"
        );
    }
}
