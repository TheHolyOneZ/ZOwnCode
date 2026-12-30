use serde_json::{Value, json};

use super::{Outcome, spec, str_arg};
use crate::db::Db;
use crate::domain::{Chat, Message, Part, Role, ToolMeta, ToolStatus};
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;
use crate::util::now_ms;

pub fn is_chat_tool(name: &str) -> bool {
    matches!(name, "project_chats" | "read_chat")
}

pub fn specs() -> Vec<ToolSpec> {
    vec![
        spec(
            "project_chats",
            "List the other chats in the attached projects: their titles, when they were last active and what \
             they're about. Use it when earlier work in this project may matter, e.g. to see what another chat \
             changed before building on it. Pass a query to find chats that mention something.",
            json!({"type": "object", "properties": {
                "query": {"type": "string", "description": "Only chats whose messages or title mention this."},
                "limit": {"type": "integer", "description": "How many chats to list (default 15, max 40)."}
            }}),
        ),
        spec(
            "read_chat",
            "Read another chat from the attached projects: what was asked, what was answered, and which files \
             were edited or commands run. Defaults to the last 20 messages.",
            json!({"type": "object", "required": ["chat"], "properties": {
                "chat": {"type": "string", "description": "The chat's id or title (from project_chats or the project chat list)."},
                "last": {"type": "integer", "description": "How many of the latest messages to read (default 20, max 80)."}
            }}),
        ),
    ]
}

pub fn siblings(db: &Db, current: &Chat) -> Vec<Chat> {
    if current.project_ids.is_empty() {
        return Vec::new();
    }
    db.list_chats()
        .unwrap_or_default()
        .into_iter()
        .filter(|c| {
            c.id != current.id
                && c.project_ids
                    .iter()
                    .any(|p| current.project_ids.contains(p))
        })
        .collect()
}

pub fn run(db: &Db, current: &Chat, name: &str, input: &Value) -> AppResult<Outcome> {
    let output = match name {
        "project_chats" => list(db, current, input)?,
        "read_chat" => read(db, current, input)?,
        _ => return Err(AppError::invalid(format!("Unknown tool {name}"))),
    };
    Ok(Outcome { output, meta: None })
}

fn list(db: &Db, current: &Chat, input: &Value) -> AppResult<String> {
    let mut chats = siblings(db, current);
    if current.project_ids.is_empty() {
        return Ok("No project is attached to this chat, so there are no project chats.".into());
    }
    let limit = input
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(15)
        .clamp(1, 40) as usize;
    if let Some(q) = str_arg(input, "query")
        .map(str::trim)
        .filter(|q| !q.is_empty())
    {
        let lower = q.to_lowercase();
        let hits = db.search_message_text(&lower, 200).unwrap_or_default();
        chats.retain(|c| {
            c.title.to_lowercase().contains(&lower) || hits.iter().any(|h| h.chat_id == c.id)
        });
    }
    if chats.is_empty() {
        return Ok("No other chats in these projects match.".into());
    }
    let projects = project_names(db);
    let mut out = String::new();
    for c in chats.iter().take(limit) {
        let messages = db.list_messages(&c.id).unwrap_or_default();
        let gist = c
            .summary
            .as_deref()
            .map(first_line)
            .or_else(|| {
                messages
                    .iter()
                    .find(|m| m.role == Role::User)
                    .map(|m| first_line(&text_of(m)))
            })
            .unwrap_or_default();
        let names: Vec<&str> = c
            .project_ids
            .iter()
            .filter_map(|id| {
                projects
                    .iter()
                    .find(|(p, _)| p == id)
                    .map(|(_, n)| n.as_str())
            })
            .collect();
        out.push_str(&format!(
            "- \"{}\" (id {}; {}; {} messages; active {})\n  {}\n",
            c.title,
            c.id,
            names.join(", "),
            messages.len(),
            ago(c.updated_at),
            truncate(&gist, 160)
        ));
    }
    if chats.len() > limit {
        out.push_str(&format!("…and {} more.\n", chats.len() - limit));
    }
    Ok(out)
}

fn read(db: &Db, current: &Chat, input: &Value) -> AppResult<String> {
    let wanted = str_arg(input, "chat")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::invalid("chat is required."))?;
    let chats = siblings(db, current);
    let lower = wanted.to_lowercase();
    let chat = chats
        .iter()
        .find(|c| c.id == wanted)
        .or_else(|| chats.iter().find(|c| c.title.to_lowercase() == lower))
        .or_else(|| {
            chats
                .iter()
                .find(|c| c.title.to_lowercase().contains(&lower))
        })
        .ok_or_else(|| {
            AppError::not_found(format!(
                "No chat called \"{wanted}\" in the attached projects. Use project_chats to see them."
            ))
        })?;
    let last = input
        .get("last")
        .and_then(Value::as_u64)
        .unwrap_or(20)
        .clamp(1, 80) as usize;
    let messages = db.list_messages(&chat.id)?;
    let skip = messages.len().saturating_sub(last);
    let mut out = format!("Chat \"{}\" ({} messages", chat.title, messages.len());
    if skip > 0 {
        out.push_str(&format!(", showing the last {last}"));
    }
    out.push_str(")\n");
    if let Some(summary) = chat.summary.as_deref().filter(|_| skip > 0) {
        out.push_str(&format!(
            "\nSummary of earlier messages:\n{}\n",
            summary.trim()
        ));
    }
    for m in &messages[skip..] {
        out.push('\n');
        out.push_str(&transcript(m));
    }
    Ok(out)
}

fn transcript(m: &Message) -> String {
    let who = match m.role {
        Role::User => "User",
        _ => "Assistant",
    };
    let mut lines = Vec::new();
    for p in &m.parts {
        match p {
            Part::Text { text } if !text.trim().is_empty() => lines.push(text.trim().to_string()),
            Part::Tool { call } if call.status == ToolStatus::Done => match &call.meta {
                Some(ToolMeta::Diff {
                    path,
                    added,
                    removed,
                    created,
                    ..
                }) => lines.push(format!(
                    "[{} {path} (+{added} −{removed})]",
                    if created == &Some(true) {
                        "created"
                    } else {
                        "edited"
                    }
                )),
                Some(ToolMeta::Command {
                    command, exit_code, ..
                }) => lines.push(format!(
                    "[ran `{command}`{}]",
                    exit_code.map(|c| format!(", exit {c}")).unwrap_or_default()
                )),
                Some(ToolMeta::Plan { .. }) => {
                    let steps = call.input["steps"]
                        .as_array()
                        .map(|s| {
                            s.iter()
                                .filter_map(Value::as_str)
                                .map(|s| format!("  - {s}"))
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_default();
                    lines.push(format!("[proposed a plan]\n{steps}"));
                }
                Some(ToolMeta::Question {
                    question, answer, ..
                }) => lines.push(format!(
                    "[asked: {question} → {}]",
                    answer.as_deref().unwrap_or("skipped")
                )),
                _ => {}
            },
            _ => {}
        }
    }
    if lines.is_empty() {
        lines.push("(no text)".into());
    }
    format!("{who}: {}\n", lines.join("\n"))
}

fn project_names(db: &Db) -> Vec<(String, String)> {
    db.list_projects()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect()
}

fn text_of(m: &Message) -> String {
    m.parts
        .iter()
        .filter_map(|p| match p {
            Part::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn first_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string()
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max).collect::<String>().trim_end())
}

fn ago(ms: i64) -> String {
    let mins = (now_ms() - ms).max(0) / 60_000;
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        60..=1439 => format!("{} h ago", mins / 60),
        _ => format!("{} days ago", mins / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ApprovalMode, ChatMode, Effort, ModelRef, Project, RunStatus, ToolCall};
    use crate::util::new_id;

    fn chat(db: &Db, title: &str, projects: &[&str]) -> Chat {
        let c = Chat {
            id: new_id(),
            title: title.into(),
            project_ids: projects.iter().map(|s| s.to_string()).collect(),
            model: ModelRef {
                provider_id: "p".into(),
                model_id: "m".into(),
            },
            effort: Effort::Medium,
            approval_mode: ApprovalMode::AutoEdit,
            mode: ChatMode::Agent,
            architect_config: None,
            pinned: false,
            media: false,
            updated_at: now_ms(),
            status: RunStatus::Idle,
            summary: None,
            summary_upto: None,
        };
        db.insert_chat(&c).unwrap();
        c
    }

    fn message(db: &Db, chat: &Chat, role: Role, parts: Vec<Part>) {
        db.upsert_message(&Message {
            id: new_id(),
            chat_id: chat.id.clone(),
            role,
            parts,
            model: None,
            provider_id: None,
            usage: None,
            created_at: now_ms(),
            duration_ms: None,
        })
        .unwrap();
    }

    #[test]
    fn sees_only_chats_in_the_same_project() {
        let db = Db::memory().unwrap();
        for (id, name) in [("pa", "app"), ("pb", "other")] {
            db.insert_project(&Project {
                id: id.into(),
                name: name.into(),
                path: format!("/tmp/zowncode-chat-tools-{id}"),
                hue: 1,
                instructions: String::new(),
                icon: None,
                cover_at: None,
                pinned: false,
                last_opened: 0,
                away_at: 0,
            })
            .unwrap();
        }
        let front = chat(&db, "Frontend login form", &["pa"]);
        let back = chat(&db, "Backend auth endpoint", &["pa"]);
        let elsewhere = chat(&db, "Secret other project", &["pb"]);
        message(
            &db,
            &back,
            Role::User,
            vec![Part::Text {
                text: "Add a POST /login endpoint".into(),
            }],
        );
        message(
            &db,
            &back,
            Role::Assistant,
            vec![
                Part::Text {
                    text: "Added it.".into(),
                },
                Part::Tool {
                    call: ToolCall {
                        id: "t1".into(),
                        name: "edit_file".into(),
                        input: json!({}),
                        status: ToolStatus::Done,
                        output: None,
                        error: None,
                        meta: Some(ToolMeta::Diff {
                            path: "server/auth.rs".into(),
                            added: 12,
                            removed: 1,
                            lines: Vec::new(),
                            created: None,
                            outside: None,
                        }),
                        duration_ms: None,
                        checks: None,
                        opaque: None,
                        cut: None,
                    },
                },
            ],
        );
        message(
            &db,
            &elsewhere,
            Role::User,
            vec![Part::Text {
                text: "login secrets".into(),
            }],
        );

        let listed = list(&db, &front, &json!({})).unwrap();
        assert!(listed.contains("Backend auth endpoint"));
        assert!(listed.contains("Add a POST /login endpoint"));
        assert!(!listed.contains("Secret"));
        let found = list(&db, &front, &json!({"query": "login"})).unwrap();
        assert!(found.contains("Backend") && !found.contains("Secret"));

        let read_back = read(&db, &front, &json!({"chat": "backend auth"})).unwrap();
        assert!(read_back.contains("User: Add a POST /login endpoint"));
        assert!(read_back.contains("[edited server/auth.rs (+12 −1)]"));
        assert!(read(&db, &front, &json!({"chat": elsewhere.id})).is_err());
        assert!(read(&db, &front, &json!({"chat": front.id})).is_err());
    }
}
