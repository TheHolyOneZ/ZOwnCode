use rusqlite::params;

use super::Db;
use crate::domain::{ApprovalMode, Chat, ChatMode, Effort, ModelRef, RunStatus};
use crate::error::AppResult;
use crate::util::now_ms;

fn row(r: &rusqlite::Row) -> rusqlite::Result<Chat> {
    let effort: String = r.get("effort")?;
    let approval: String = r.get("approval_mode")?;
    let architect_config: Option<String> = r.get("architect_config")?;
    let mode: String = r.get("mode")?;
    Ok(Chat {
        id: r.get("id")?,
        title: r.get("title")?,
        project_ids: Vec::new(),
        model: ModelRef {
            provider_id: r.get("provider_id")?,
            model_id: r.get("model_id")?,
        },
        effort: Effort::parse(&effort),
        approval_mode: ApprovalMode::parse(&approval),
        mode: ChatMode::parse(&mode),
        architect_config: architect_config.and_then(|s| serde_json::from_str(&s).ok()),
        pinned: r.get::<_, i64>("pinned")? != 0,
        media: r.get::<_, i64>("media")? != 0,
        updated_at: r.get("updated_at")?,
        status: RunStatus::Idle,
        summary: r.get("summary")?,
        summary_upto: r.get("summary_upto")?,
    })
}

impl Db {
    pub fn set_chat_summary(&self, id: &str, summary: &str, upto: i64) -> AppResult<()> {
        self.conn().execute(
            "UPDATE chats SET summary = ?2, summary_upto = ?3 WHERE id = ?1",
            params![id, summary, upto],
        )?;
        Ok(())
    }

    fn attach_projects(&self, chats: &mut [Chat]) -> AppResult<()> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare("SELECT project_id FROM chat_projects WHERE chat_id = ?1 ORDER BY position")?;
        for c in chats.iter_mut() {
            c.project_ids = stmt
                .query_map([&c.id], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
        }
        Ok(())
    }

    pub fn list_chats(&self) -> AppResult<Vec<Chat>> {
        let mut chats = {
            let conn = self.reader();
            let mut stmt =
                conn.prepare("SELECT * FROM chats WHERE archived = 0 ORDER BY updated_at DESC")?;
            stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?
        };
        self.attach_projects(&mut chats)?;
        Ok(chats)
    }

    pub fn get_chat(&self, id: &str) -> AppResult<Chat> {
        let chat = self
            .reader()
            .query_row("SELECT * FROM chats WHERE id = ?1", [id], row)?;
        let mut v = [chat];
        self.attach_projects(&mut v)?;
        let [chat] = v;
        Ok(chat)
    }

    pub fn insert_chat(&self, c: &Chat) -> AppResult<()> {
        let now = now_ms();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO chats(id, title, provider_id, model_id, effort, approval_mode, mode,
                               architect_config, pinned, created_at, updated_at, media)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, ?11)",
            params![
                c.id,
                c.title,
                c.model.provider_id,
                c.model.model_id,
                c.effort.as_str(),
                c.approval_mode.as_str(),
                c.mode.as_str(),
                c.architect_config
                    .as_ref()
                    .map(|a| serde_json::to_string(a).unwrap_or_default()),
                c.pinned as i64,
                now,
                c.media as i64
            ],
        )?;
        for (i, pid) in c.project_ids.iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO chat_projects(chat_id, project_id, position) VALUES (?1, ?2, ?3)",
                params![c.id, pid, i as i64],
            )?;
        }
        Ok(())
    }

    pub fn update_chat(&self, c: &Chat) -> AppResult<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE chats SET title = ?2, provider_id = ?3, model_id = ?4, effort = ?5,
                    approval_mode = ?6, mode = ?7, architect_config = ?8, pinned = ?9
             WHERE id = ?1",
            params![
                c.id,
                c.title,
                c.model.provider_id,
                c.model.model_id,
                c.effort.as_str(),
                c.approval_mode.as_str(),
                c.mode.as_str(),
                c.architect_config
                    .as_ref()
                    .map(|a| serde_json::to_string(a).unwrap_or_default()),
                c.pinned as i64
            ],
        )?;
        conn.execute("DELETE FROM chat_projects WHERE chat_id = ?1", [&c.id])?;
        for (i, pid) in c.project_ids.iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO chat_projects(chat_id, project_id, position) VALUES (?1, ?2, ?3)",
                params![c.id, pid, i as i64],
            )?;
        }
        Ok(())
    }

    pub fn touch_chat(&self, id: &str) -> AppResult<i64> {
        let now = now_ms();
        self.conn()
            .execute("UPDATE chats SET updated_at = ?2 WHERE id = ?1", (id, now))?;
        Ok(now)
    }

    pub fn list_archived_chats(&self) -> AppResult<Vec<Chat>> {
        let mut chats = {
            let conn = self.reader();
            let mut stmt =
                conn.prepare("SELECT * FROM chats WHERE archived = 1 ORDER BY updated_at DESC")?;
            stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?
        };
        self.attach_projects(&mut chats)?;
        Ok(chats)
    }

    pub fn unarchive_chat(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("UPDATE chats SET archived = 0 WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn archive_chat(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("UPDATE chats SET archived = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn delete_chat(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM chats WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn empty_chat_ids(&self) -> AppResult<Vec<String>> {
        self.settle_messages();
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT id FROM chats c WHERE archived = 0 AND NOT EXISTS (SELECT 1 FROM messages m WHERE m.chat_id = c.id AND m.role = 'assistant')",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(Result::ok).collect())
    }
}
