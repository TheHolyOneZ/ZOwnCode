use rusqlite::{OptionalExtension, Row, params};

use super::Db;
use crate::domain::{Memory, MemoryScope, MemoryStatus};
use crate::error::{AppError, AppResult};
use crate::util::{new_id, now_ms};

const COLS: &str =
    "id, scope, project_id, content, pinned, source_chat_id, status, created_at, updated_at";

fn row(r: &Row) -> rusqlite::Result<Memory> {
    let scope: String = r.get(1)?;
    let status: String = r.get(6)?;
    Ok(Memory {
        id: r.get(0)?,
        scope: if scope == "project" {
            MemoryScope::Project
        } else {
            MemoryScope::User
        },
        project_id: r.get(2)?,
        content: r.get(3)?,
        pinned: r.get(4)?,
        source_chat_id: r.get(5)?,
        status: if status == "suggested" {
            MemoryStatus::Suggested
        } else {
            MemoryStatus::Active
        },
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

fn scope_str(s: MemoryScope) -> &'static str {
    match s {
        MemoryScope::User => "user",
        MemoryScope::Project => "project",
    }
}

fn status_str(s: MemoryStatus) -> &'static str {
    match s {
        MemoryStatus::Active => "active",
        MemoryStatus::Suggested => "suggested",
    }
}

pub fn handle(id: &str) -> &str {
    &id[id.len().saturating_sub(8)..]
}

fn fts_query(q: &str) -> Option<String> {
    let words: Vec<String> = q
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
        .filter(|w| w.chars().count() > 1)
        .take(12)
        .map(|w| format!("\"{}\"", w.replace('"', "")))
        .collect();
    (!words.is_empty()).then(|| words.join(" OR "))
}

pub struct NewMemory<'a> {
    pub scope: MemoryScope,
    pub project_id: Option<&'a str>,
    pub content: &'a str,
    pub source_chat_id: Option<&'a str>,
    pub status: MemoryStatus,
}

impl Db {
    pub fn list_memories(&self) -> AppResult<Vec<Memory>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM memories ORDER BY pinned DESC, updated_at DESC"
        ))?;
        let rows = stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_memory(&self, id: &str) -> AppResult<Memory> {
        Ok(self.reader().query_row(
            &format!("SELECT {COLS} FROM memories WHERE id = ?1"),
            [id],
            row,
        )?)
    }

    pub fn find_memory(&self, id_or_handle: &str) -> AppResult<Memory> {
        let key = id_or_handle
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')');
        if key.len() < 6 {
            return Err(AppError::invalid(
                "Give the memory's id as shown in the memory list.",
            ));
        }
        let conn = self.reader();
        if let Some(m) = conn
            .query_row(
                &format!("SELECT {COLS} FROM memories WHERE id = ?1"),
                [key],
                row,
            )
            .optional()?
        {
            return Ok(m);
        }
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM memories WHERE id LIKE '%' || ?1 LIMIT 2"
        ))?;
        let found = stmt.query_map([key], row)?.collect::<Result<Vec<_>, _>>()?;
        match found.len() {
            1 => Ok(found.into_iter().next().unwrap()),
            0 => Err(AppError::not_found(format!("No memory with id {key}."))),
            _ => Err(AppError::invalid(format!(
                "More than one memory matches {key}; use the full id."
            ))),
        }
    }

    pub fn insert_memory(&self, m: NewMemory) -> AppResult<Memory> {
        let id = new_id();
        let now = now_ms();
        self.conn().execute(
            "INSERT INTO memories(id, scope, project_id, content, pinned, source_chat_id, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?7)",
            params![id, scope_str(m.scope), m.project_id, m.content.trim(), m.source_chat_id, status_str(m.status), now],
        )?;
        self.get_memory(&id)
    }

    pub fn update_memory(&self, m: &Memory) -> AppResult<Memory> {
        let n = self.conn().execute(
            "UPDATE memories SET scope = ?2, project_id = ?3, content = ?4, pinned = ?5, status = ?6, updated_at = ?7
             WHERE id = ?1",
            params![
                m.id,
                scope_str(m.scope),
                if m.scope == MemoryScope::Project { m.project_id.as_deref() } else { None },
                m.content.trim(),
                m.pinned,
                status_str(m.status),
                now_ms()
            ],
        )?;
        if n == 0 {
            return Err(AppError::not_found("That memory no longer exists."));
        }
        self.get_memory(&m.id)
    }

    pub fn delete_memory(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM memories WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn memories_for(&self, project_ids: &[String]) -> AppResult<Vec<Memory>> {
        Ok(self
            .list_memories()?
            .into_iter()
            .filter(|m| m.status == MemoryStatus::Active && applies(m, project_ids))
            .collect())
    }

    pub fn search_memories(
        &self,
        query: &str,
        project_ids: &[String],
        limit: usize,
    ) -> AppResult<Vec<Memory>> {
        let Some(q) = fts_query(query) else {
            return Ok(Vec::new());
        };
        let conn = self.reader();
        let cols = COLS
            .split(", ")
            .map(|c| format!("m.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut stmt = conn.prepare(&format!(
            "SELECT {cols} FROM memories_fts f JOIN memories m ON m.rowid = f.rowid
             WHERE memories_fts MATCH ?1 AND m.status = 'active'
             ORDER BY bm25(memories_fts) LIMIT 200"
        ))?;
        let rows = stmt.query_map([q], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .filter(|m| applies(m, project_ids))
            .take(limit)
            .collect())
    }
}

fn applies(m: &Memory, project_ids: &[String]) -> bool {
    match m.scope {
        MemoryScope::User => true,
        MemoryScope::Project => m
            .project_id
            .as_ref()
            .is_some_and(|p| project_ids.contains(p)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::Project;

    fn project(db: &Db) -> String {
        let p = Project {
            id: new_id(),
            name: "demo".into(),
            path: "/tmp/demo-memories".into(),
            hue: 200,
            instructions: String::new(),
            icon: None,
            cover_at: None,
            pinned: false,
            last_opened: 0,
            away_at: 0,
        };
        db.insert_project(&p).unwrap();
        p.id
    }

    #[test]
    fn scopes_search_and_handles() {
        let db = Db::memory().unwrap();
        let pid = project(&db);
        let user = db
            .insert_memory(NewMemory {
                scope: MemoryScope::User,
                project_id: None,
                content: "Prefers pnpm over npm",
                source_chat_id: None,
                status: MemoryStatus::Active,
            })
            .unwrap();
        db.insert_memory(NewMemory {
            scope: MemoryScope::Project,
            project_id: Some(&pid),
            content: "Tests run with cargo nextest",
            source_chat_id: None,
            status: MemoryStatus::Active,
        })
        .unwrap();
        db.insert_memory(NewMemory {
            scope: MemoryScope::User,
            project_id: None,
            content: "Likes tabs",
            source_chat_id: None,
            status: MemoryStatus::Suggested,
        })
        .unwrap();

        assert_eq!(db.memories_for(&[]).unwrap().len(), 1);
        assert_eq!(
            db.memories_for(std::slice::from_ref(&pid)).unwrap().len(),
            2
        );

        let hits = db
            .search_memories("which package manager, pnpm?", &[], 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert!(db.search_memories("nextest", &[], 5).unwrap().is_empty());
        assert_eq!(db.search_memories("nextest", &[pid], 5).unwrap().len(), 1);
        assert!(db.search_memories("\"pnpm\" AND (", &[], 5).is_ok());

        assert_eq!(db.find_memory(handle(&user.id)).unwrap().id, user.id);

        let mut edited = user.clone();
        edited.content = "Prefers pnpm, never yarn".into();
        db.update_memory(&edited).unwrap();
        assert_eq!(db.search_memories("yarn", &[], 5).unwrap().len(), 1);
        db.delete_memory(&user.id).unwrap();
        assert!(db.search_memories("yarn", &[], 5).unwrap().is_empty());
    }
}
