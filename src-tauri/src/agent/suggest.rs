use std::sync::Arc;

use serde::Deserialize;
use tauri::AppHandle;

use super::side;
use crate::db::memories::NewMemory;
use crate::domain::{MemoryScope, MemoryStatus, Message, Part, Project, ProviderKind, Role};
use crate::events::{AgentEvent, emit};
use crate::providers;
use crate::state::AppState;

pub const SETTING: &str = "memory.suggest";

const SYSTEM: &str = "You read the latest exchange between a user and their coding assistant and pick out durable \
facts worth remembering in future conversations: the user's preferences, working style and background, and \
conventions or decisions about their project.

Rules:
- Only facts the user stated or clearly confirmed. Never guess.
- Ignore slash commands and skill names (\"/react-bits\"); they are app commands, not facts about the user.
- Skip anything temporary or specific to the current task, anything already in the known list, and anything \
sensitive (secrets, credentials, personal data).
- Write each fact as one short sentence that makes sense on its own later. Start with the verb and leave out \
the subject: \"Prefers 2-space indentation.\" not \"The user prefers 2-space indentation.\"
- Most exchanges contain nothing worth keeping. That is the normal answer.

Reply with JSON only, no prose: {\"memories\": [{\"content\": \"...\", \"scope\": \"user\" or \"project\"}]}. \
At most 3 items. When there is nothing, reply {\"memories\": []}.";

#[derive(Deserialize)]
struct Reply {
    #[serde(default)]
    memories: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    content: String,
    #[serde(default)]
    scope: Option<String>,
}

fn text_of(m: &Message) -> String {
    m.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    format!("{head}…")
}

fn drop_subject(s: &str) -> String {
    let lower = s.to_lowercase();
    for prefix in ["the user ", "user ", "the developer "] {
        if lower.starts_with(prefix) {
            let rest = &s[prefix.len()..];
            let mut c = rest.chars();
            return match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect(),
                None => s.to_string(),
            };
        }
    }
    s.to_string()
}

fn parse(raw: &str) -> Vec<Item> {
    let (Some(a), Some(b)) = (raw.find('{'), raw.rfind('}')) else {
        return Vec::new();
    };
    if b <= a {
        return Vec::new();
    }
    serde_json::from_str::<Reply>(&raw[a..=b])
        .map(|r| r.memories)
        .unwrap_or_default()
}

pub async fn suggest_memories(state: Arc<AppState>, app: AppHandle, chat_id: String) {
    if !state
        .db
        .get_setting::<bool>(SETTING)
        .ok()
        .flatten()
        .unwrap_or(false)
    {
        return;
    }
    let Ok(chat) = state.db.get_chat(&chat_id) else {
        return;
    };
    if state
        .db
        .get_provider(&chat.model.provider_id)
        .is_ok_and(|p| p.kind == ProviderKind::Acp)
    {
        return;
    }
    let Ok(messages) = state.db.list_messages(&chat_id) else {
        return;
    };
    let Some(user_idx) = messages.iter().rposition(|m| m.role == Role::User) else {
        return;
    };
    let user = text_of(&messages[user_idx]);
    let user = match user.split_once(char::is_whitespace) {
        Some((first, rest)) if first.starts_with('/') => rest.to_string(),
        _ => user,
    };
    if user.trim().chars().count() < 12 {
        return;
    }
    let reply = messages[user_idx + 1..]
        .iter()
        .filter(|m| m.role == Role::Assistant)
        .map(text_of)
        .collect::<Vec<_>>()
        .join("\n");

    let projects: Vec<Project> = state.db.projects_for(&chat);
    let known = state.db.memories_for(&chat.project_ids).unwrap_or_default();
    let mut known_text: String = known
        .iter()
        .take(60)
        .map(|m| format!("- {}\n", m.content))
        .collect();
    if known_text.is_empty() {
        known_text = "(none)\n".into();
    }
    let project_line = match projects.first() {
        Some(p) => format!("Project: {}\n\n", p.name),
        None => String::new(),
    };

    let model = super::failover::available(&state, &chat.model);
    let Ok(cfg) = state.provider_config(&model.provider_id) else {
        return;
    };
    let req = side::request(
        &state,
        &cfg,
        &model.model_id,
        SYSTEM,
        format!(
            "{project_line}Known memories:\n{known_text}\nUser:\n{}\n\nAssistant:\n{}",
            clip(&user, 3000),
            clip(&reply, 3000)
        ),
        400,
    );
    let raw = match providers::complete_text(&state.http, &cfg, &req).await {
        Ok(r) => r,
        Err(e) => {
            log::warn!("memory suggestions failed: {}", e.message);
            return;
        }
    };

    let items = parse(&raw);
    log::debug!("memory suggestions: model proposed {}", items.len());
    let mut added = 0;
    for item in items.into_iter().take(3) {
        let content = drop_subject(item.content.trim());
        let content = content.as_str();
        if content.is_empty() || content.chars().count() > 300 {
            continue;
        }
        let exists = state
            .db
            .list_memories()
            .unwrap_or_default()
            .iter()
            .any(|m| m.content.eq_ignore_ascii_case(content));
        if exists {
            continue;
        }
        let project = projects
            .first()
            .filter(|_| item.scope.as_deref() == Some("project"));
        let ok = state.db.insert_memory(NewMemory {
            scope: if project.is_some() {
                MemoryScope::Project
            } else {
                MemoryScope::User
            },
            project_id: project.map(|p| p.id.as_str()),
            content,
            source_chat_id: Some(&chat_id),
            status: MemoryStatus::Suggested,
        });
        if ok.is_ok() {
            added += 1;
        }
    }
    if added > 0 {
        emit(&app, AgentEvent::MemoriesChanged {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wrapped_json() {
        let items = parse(
            "Sure!\n```json\n{\"memories\": [{\"content\": \"Prefers pnpm\", \"scope\": \"user\"}]}\n```",
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].content, "Prefers pnpm");
        assert!(parse("{\"memories\": []}").is_empty());
        assert!(parse("nothing here").is_empty());
        assert!(parse("} broken {").is_empty());
        assert_eq!(
            drop_subject("User prefers 2-space indentation."),
            "Prefers 2-space indentation."
        );
        assert_eq!(drop_subject("The user likes tabs"), "Likes tabs");
        assert_eq!(drop_subject("Prefers pnpm"), "Prefers pnpm");
        assert_eq!(drop_subject("Username is zory"), "Username is zory");
    }
}
