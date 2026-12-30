use rusqlite::params;

use super::Db;
use crate::domain::Part;
use crate::error::AppResult;

const MOST: usize = 120;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Worked {
    pub chat_id: String,
    pub at: i64,
    pub ms: i64,
    pub replies: u32,
}

impl Db {
    pub fn worked_since(&self, since: i64) -> AppResult<Vec<Worked>> {
        self.settle_messages();
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT m.chat_id, MAX(m.created_at), COALESCE(SUM(m.duration_ms), 0), COUNT(*)
             FROM chats c JOIN messages m ON m.chat_id = c.id
             WHERE c.archived = 0 AND c.media = 0 AND c.updated_at >= ?1
               AND m.created_at >= ?1 AND m.role = 'assistant'
             GROUP BY m.chat_id ORDER BY 2 DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![since, MOST as i64], |r| {
                Ok(Worked {
                    chat_id: r.get(0)?,
                    at: r.get(1)?,
                    ms: r.get(2)?,
                    replies: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    pub fn last_words(&self, chat_id: &str, role: &str) -> AppResult<String> {
        let parts: Vec<String> = {
            let conn = self.reader();
            let mut stmt = conn.prepare(
                "SELECT parts FROM messages WHERE chat_id = ?1 AND role = ?2
                 ORDER BY created_at DESC, rowid DESC LIMIT 3",
            )?;
            stmt.query_map(params![chat_id, role], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        Ok(parts
            .iter()
            .find_map(|p| {
                let list: Vec<Part> = serde_json::from_str(p).ok()?;
                list.into_iter().rev().find_map(|p| match p {
                    Part::Text { text } if !text.trim().is_empty() => Some(text),
                    _ => None,
                })
            })
            .unwrap_or_default())
    }

    pub fn files_touched(&self, chat_id: &str, since: i64) -> AppResult<Vec<String>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT path FROM checkpoints WHERE chat_id = ?1 AND created_at >= ?2
             GROUP BY path ORDER BY MIN(exec), MAX(created_at) DESC",
        )?;
        let rows = stmt
            .query_map(params![chat_id, since], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }
}
