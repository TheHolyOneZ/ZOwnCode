use serde_json::{Value, json};

use super::{Outcome, spec, str_arg};
use crate::db::Db;
use crate::db::memories::{NewMemory, handle};
use crate::domain::{Memory, MemoryAction, MemoryScope, MemoryStatus, Project, ToolMeta};
use crate::error::{AppError, AppResult};
use crate::providers::ToolSpec;

const MAX_LEN: usize = 600;
const PROMPT_BUDGET: usize = 6000;

pub fn is_memory_tool(name: &str) -> bool {
    matches!(
        name,
        "memory_save" | "memory_update" | "memory_delete" | "memory_search"
    )
}

pub fn changes_memories(name: &str) -> bool {
    matches!(name, "memory_save" | "memory_update" | "memory_delete")
}

pub fn specs(has_projects: bool) -> Vec<ToolSpec> {
    let scope_help = if has_projects {
        "\"user\" for facts about the person (preferences, habits, background); \"project\" for facts about an attached project (conventions, architecture, decisions)."
    } else {
        "Use \"user\". Project memories need an attached project."
    };
    vec![
        spec(
            "memory_save",
            "Remember a durable fact for future chats. Save preferences, conventions and decisions the user would \
             otherwise have to repeat. One fact per call, one or two sentences, written so it makes sense on its own \
             later. Never save secrets, credentials or one-off task details.",
            json!({"type": "object", "required": ["content"], "properties": {
                "content": {"type": "string", "description": "The fact, e.g. \"Prefers pnpm over npm.\""},
                "scope": {"type": "string", "enum": ["user", "project"], "description": scope_help},
                "project": {"type": "string", "description": "Project name, when more than one is attached."}
            }}),
        ),
        spec(
            "memory_update",
            "Correct or refine a memory you already have, using its id from the memory list. Prefer this over saving a near-duplicate.",
            json!({"type": "object", "required": ["id", "content"], "properties": {
                "id": {"type": "string"},
                "content": {"type": "string"}
            }}),
        ),
        spec(
            "memory_delete",
            "Forget a memory that is wrong or no longer true, using its id from the memory list.",
            json!({"type": "object", "required": ["id"], "properties": {"id": {"type": "string"}}}),
        ),
        spec(
            "memory_search",
            "Search all memories by keywords, including ones not shown in your memory list.",
            json!({"type": "object", "required": ["query"], "properties": {"query": {"type": "string"}}}),
        ),
    ]
}

fn check_content(raw: Option<&str>) -> AppResult<String> {
    let content = raw.map(str::trim).unwrap_or_default();
    if content.is_empty() {
        return Err(AppError::invalid("content is required."));
    }
    if content.chars().count() > MAX_LEN {
        return Err(AppError::invalid(format!(
            "That's too long for a memory ({} characters, max {MAX_LEN}). Save one short fact.",
            content.chars().count()
        )));
    }
    Ok(content.to_string())
}

fn meta(m: &Memory, action: MemoryAction) -> Option<ToolMeta> {
    Some(ToolMeta::Memory {
        id: m.id.clone(),
        content: m.content.clone(),
        scope: m.scope,
        project_id: m.project_id.clone(),
        action,
    })
}

pub fn run(
    db: &Db,
    chat_id: &str,
    projects: &[Project],
    name: &str,
    input: &Value,
) -> AppResult<Outcome> {
    let project_ids: Vec<String> = projects.iter().map(|p| p.id.clone()).collect();
    match name {
        "memory_save" => {
            let content = check_content(str_arg(input, "content"))?;
            let scope = match str_arg(input, "scope") {
                Some("project") => MemoryScope::Project,
                _ => MemoryScope::User,
            };
            let project = match scope {
                MemoryScope::User => None,
                MemoryScope::Project => {
                    let wanted = str_arg(input, "project");
                    let p = match wanted {
                        Some(n) => projects.iter().find(|p| p.name.eq_ignore_ascii_case(n)),
                        None => projects.first(),
                    };
                    Some(p.ok_or_else(|| {
                        AppError::invalid(match wanted {
                            Some(n) => format!("No attached project is called {n}."),
                            None => {
                                "No project is attached, so save this with scope \"user\".".into()
                            }
                        })
                    })?)
                }
            };
            let existing = db.memories_for(&project_ids)?;
            if let Some(dup) = existing
                .iter()
                .find(|m| m.content.eq_ignore_ascii_case(&content))
            {
                return Ok(Outcome {
                    output: format!("Already remembered ({}).", handle(&dup.id)),
                    meta: None,
                });
            }
            let m = db.insert_memory(NewMemory {
                scope,
                project_id: project.map(|p| p.id.as_str()),
                content: &content,
                source_chat_id: Some(chat_id),
                status: MemoryStatus::Active,
            })?;
            Ok(Outcome {
                output: format!("Saved memory ({}).", handle(&m.id)),
                meta: meta(&m, MemoryAction::Saved),
            })
        }
        "memory_update" => {
            let mut m = db.find_memory(str_arg(input, "id").unwrap_or_default())?;
            m.content = check_content(str_arg(input, "content"))?;
            m.status = MemoryStatus::Active;
            let m = db.update_memory(&m)?;
            Ok(Outcome {
                output: format!("Updated memory ({}).", handle(&m.id)),
                meta: meta(&m, MemoryAction::Updated),
            })
        }
        "memory_delete" => {
            let m = db.find_memory(str_arg(input, "id").unwrap_or_default())?;
            db.delete_memory(&m.id)?;
            Ok(Outcome {
                output: format!("Forgot memory ({}).", handle(&m.id)),
                meta: meta(&m, MemoryAction::Deleted),
            })
        }
        "memory_search" => {
            let query = str_arg(input, "query").unwrap_or_default();
            let hits = db.search_memories(query, &project_ids, 20)?;
            let output = if hits.is_empty() {
                "No memories match.".to_string()
            } else {
                hits.iter()
                    .map(|m| line(m, projects))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            Ok(Outcome {
                output,
                meta: Some(ToolMeta::Matches {
                    count: hits.len() as u32,
                    files: 0,
                }),
            })
        }
        other => Err(AppError::invalid(format!("Unknown tool: {other}"))),
    }
}

fn line(m: &Memory, projects: &[Project]) -> String {
    let tag = match (m.scope, &m.project_id) {
        (MemoryScope::Project, Some(pid)) => projects
            .iter()
            .find(|p| &p.id == pid)
            .map(|p| format!(" [project: {}]", p.name))
            .unwrap_or_default(),
        _ => String::new(),
    };
    format!("({}) {}{tag}", handle(&m.id), m.content)
}

pub fn prompt_lines(db: &Db, projects: &[Project]) -> Vec<String> {
    let ids: Vec<String> = projects.iter().map(|p| p.id.clone()).collect();
    let all = db.memories_for(&ids).unwrap_or_default();
    let mut out = Vec::new();
    let mut used = 0;
    for m in &all {
        let l = line(m, projects);
        if used + l.len() > PROMPT_BUDGET && !m.pinned {
            break;
        }
        used += l.len();
        out.push(l);
    }
    if out.len() < all.len() {
        out.push(format!(
            "…and {} older memories. Use memory_search to look them up.",
            all.len() - out.len()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::new_id;

    #[test]
    fn save_dedupe_update_delete() {
        let db = Db::memory().unwrap();
        let p = Project {
            id: new_id(),
            name: "demo".into(),
            path: "/tmp/demo-memory-tool".into(),
            hue: 1,
            instructions: String::new(),
            icon: None,
            cover_at: None,
            pinned: false,
            last_opened: 0,
            away_at: 0,
        };
        db.insert_project(&p).unwrap();
        let projects = vec![p];

        let saved = run(
            &db,
            "c",
            &projects,
            "memory_save",
            &json!({"content": "Uses tabs", "scope": "project"}),
        )
        .unwrap();
        let Some(ToolMeta::Memory { id, scope, .. }) = saved.meta else {
            panic!("no meta")
        };
        assert_eq!(scope, MemoryScope::Project);

        let dup = run(
            &db,
            "c",
            &projects,
            "memory_save",
            &json!({"content": "uses TABS", "scope": "project"}),
        )
        .unwrap();
        assert!(dup.output.starts_with("Already remembered"));

        let lines = prompt_lines(&db, &projects);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("[project: demo]"));
        assert!(prompt_lines(&db, &[]).is_empty());

        run(
            &db,
            "c",
            &projects,
            "memory_update",
            &json!({"id": handle(&id), "content": "Uses 4-space tabs"}),
        )
        .unwrap();
        assert_eq!(db.get_memory(&id).unwrap().content, "Uses 4-space tabs");
        let found = run(
            &db,
            "c",
            &projects,
            "memory_search",
            &json!({"query": "tabs"}),
        )
        .unwrap();
        assert!(found.output.contains(handle(&id)));

        run(&db, "c", &projects, "memory_delete", &json!({"id": id})).unwrap();
        assert!(db.list_memories().unwrap().is_empty());

        assert!(
            run(
                &db,
                "c",
                &[],
                "memory_save",
                &json!({"content": "x y", "scope": "project"})
            )
            .is_err()
        );
        assert!(
            run(
                &db,
                "c",
                &[],
                "memory_save",
                &json!({"content": "a".repeat(700)})
            )
            .is_err()
        );
    }
}
