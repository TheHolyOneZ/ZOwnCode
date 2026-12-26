use rusqlite::{OptionalExtension, params};

use super::Db;
use crate::domain::{Message, Role, Usage};
use crate::error::AppResult;

pub(super) struct Row<'a> {
    message: &'a Message,
    parts: String,
    usage: Option<String>,
}

impl<'a> Row<'a> {
    pub fn of(message: &'a Message) -> AppResult<Self> {
        Ok(Self {
            message,
            parts: serde_json::to_string(&message.parts)?,
            usage: message
                .usage
                .as_ref()
                .map(|u| serde_json::to_string(u).unwrap_or_default()),
        })
    }

    pub fn write(&self, conn: &rusqlite::Connection) -> AppResult<()> {
        let m = self.message;
        conn.prepare_cached(
            "INSERT INTO messages(id, chat_id, role, parts, model, provider_id, usage, created_at, duration_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET parts = excluded.parts, usage = excluded.usage,
                                           model = excluded.model, provider_id = excluded.provider_id,
                                           duration_ms = excluded.duration_ms",
        )?
        .execute(params![
            m.id,
            m.chat_id,
            m.role.as_str(),
            self.parts,
            m.model,
            m.provider_id,
            self.usage,
            m.created_at,
            m.duration_ms
        ])?;
        Ok(())
    }
}

fn bare(r: &rusqlite::Row) -> rusqlite::Result<(Message, String)> {
    let role: String = r.get("role")?;
    let usage: Option<String> = r.get("usage")?;
    let message = Message {
        id: r.get("id")?,
        chat_id: r.get("chat_id")?,
        role: if role == "user" {
            Role::User
        } else {
            Role::Assistant
        },
        parts: Vec::new(),
        model: r.get("model")?,
        provider_id: r.get("provider_id")?,
        usage: usage.and_then(|u| serde_json::from_str(&u).ok()),
        created_at: r.get("created_at")?,
        duration_ms: r.get("duration_ms")?,
    };
    Ok((message, r.get("parts")?))
}

fn filled((mut message, parts): (Message, String)) -> Message {
    message.parts = serde_json::from_str(&parts).unwrap_or_default();
    message
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Message> {
    bare(r).map(filled)
}

impl Db {
    pub fn usage_since(&self, since_ms: i64) -> AppResult<Vec<(String, i64, Usage)>> {
        self.settle_messages();
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT provider_id, created_at, usage FROM messages
             WHERE created_at >= ?1 AND usage IS NOT NULL AND provider_id IS NOT NULL",
        )?;
        let rows = stmt
            .query_map([since_ms], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|(p, at, u)| Some((p, at, serde_json::from_str::<Usage>(&u).ok()?)))
            .collect())
    }

    pub fn list_messages(&self, chat_id: &str) -> AppResult<Vec<Message>> {
        self.settle_messages();
        let rows = {
            let conn = self.reader();
            let mut stmt = conn
                .prepare("SELECT * FROM messages WHERE chat_id = ?1 ORDER BY created_at, rowid")?;
            stmt.query_map([chat_id], bare)?
                .collect::<Result<Vec<_>, _>>()?
        };
        Ok(rows.into_iter().map(filled).collect())
    }

    pub fn message(&self, id: &str) -> AppResult<Message> {
        self.settle_messages();
        let found = self
            .reader()
            .query_row("SELECT * FROM messages WHERE id = ?1", [id], bare)?;
        Ok(filled(found))
    }

    pub fn first_request(&self, chat_id: &str) -> AppResult<Option<Message>> {
        self.settle_messages();
        let found = self
            .reader()
            .query_row(
                "SELECT * FROM messages WHERE chat_id = ?1 AND role = 'user' ORDER BY created_at, rowid LIMIT 1",
                [chat_id],
                row,
            )
            .optional()?;
        Ok(found)
    }

    pub fn last_request(&self, chat_id: &str) -> AppResult<Option<Message>> {
        Ok(self
            .list_messages(chat_id)?
            .into_iter()
            .rfind(|m| m.role == crate::domain::Role::User))
    }

    pub fn last_reply(&self, chat_id: &str) -> AppResult<Option<String>> {
        self.settle_messages();
        let found = self
            .reader()
            .query_row(
                "SELECT * FROM messages WHERE chat_id = ?1 AND role = 'assistant' ORDER BY created_at DESC, rowid DESC LIMIT 1",
                [chat_id],
                row,
            )
            .optional()?;
        Ok(found.and_then(|m| {
            m.parts.into_iter().rev().find_map(|p| match p {
                crate::domain::Part::Text { text } if !text.trim().is_empty() => Some(text),
                _ => None,
            })
        }))
    }

    pub fn upsert_message(&self, m: &Message) -> AppResult<()> {
        let row = Row::of(m)?;
        let conn = self.conn();
        row.write(&conn)?;
        self.forget_waiting(&m.id);
        Ok(())
    }

    pub fn search_message_text(
        &self,
        lower_query: &str,
        limit: usize,
    ) -> AppResult<Vec<crate::commands::settings::SearchHit>> {
        use crate::commands::settings::{SearchHit, snippet_around};
        let pattern = format!(
            "%{}%",
            lower_query
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        self.settle_messages();
        let rows: Vec<(String, String, String, String, i64)> = {
            let conn = self.reader();
            let mut stmt = conn.prepare(
                "SELECT m.id, m.chat_id, m.parts, c.title, m.created_at FROM messages m
                 JOIN chats c ON c.id = m.chat_id
                 WHERE c.archived = 0 AND lower(m.parts) LIKE ?1 ESCAPE '\\'
                 ORDER BY m.created_at DESC LIMIT 400",
            )?;
            stmt.query_map([&pattern], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })?
            .collect::<Result<_, _>>()?
        };
        let mut hits = Vec::new();
        for (id, chat_id, parts, title, created_at) in rows {
            let Ok(parts) = serde_json::from_str::<Vec<crate::domain::Part>>(&parts) else {
                continue;
            };
            let text = parts
                .iter()
                .filter_map(|p| {
                    if let crate::domain::Part::Text { text } = p {
                        Some(text.as_str())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(snippet) = snippet_around(&text, lower_query) {
                hits.push(SearchHit {
                    chat_id,
                    chat_title: title,
                    message_id: id,
                    snippet,
                    created_at,
                });
                if hits.len() >= limit {
                    break;
                }
            }
        }
        Ok(hits)
    }

    pub fn mentions_file(&self, file: &str) -> AppResult<bool> {
        self.settle_messages();
        Ok(self.reader().query_row(
            "SELECT EXISTS(SELECT 1 FROM messages WHERE instr(parts, ?1) > 0)",
            [file],
            |r| r.get(0),
        )?)
    }

    pub fn delete_messages_from(&self, chat_id: &str, created_at: i64) -> AppResult<()> {
        self.delete_messages_after(chat_id, created_at - 1)
    }

    pub fn delete_messages_after(&self, chat_id: &str, created_at: i64) -> AppResult<()> {
        self.settle_messages();
        self.conn().execute(
            "DELETE FROM messages WHERE chat_id = ?1 AND created_at > ?2",
            params![chat_id, created_at],
        )?;
        self.conn().execute(
            "UPDATE chats SET summary = NULL, summary_upto = NULL WHERE id = ?1 AND summary_upto >= ?2",
            params![chat_id, created_at],
        )?;
        Ok(())
    }
}
