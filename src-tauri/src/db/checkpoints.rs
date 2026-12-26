use std::path::PathBuf;

use rusqlite::{OptionalExtension, params};
use sha2::{Digest, Sha256};

use super::Db;
use crate::error::AppResult;
use crate::tools::snapshot::Change;
use crate::util::{new_id, now_ms};

pub fn hash(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

pub struct Original {
    pub path: String,
    pub before: Option<Vec<u8>>,
    pub exec: bool,
}

fn original(r: &rusqlite::Row<'_>) -> rusqlite::Result<Original> {
    Ok(Original {
        path: r.get(0)?,
        before: r.get(1)?,
        exec: r.get(2)?,
    })
}

impl Db {
    pub fn add_checkpoint(
        &self,
        chat_id: &str,
        message_id: &str,
        call_id: &str,
        path: &str,
        before: Option<&[u8]>,
        after: &[u8],
    ) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO checkpoints(id, chat_id, message_id, call_id, path, before, after_hash, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![new_id(), chat_id, message_id, call_id, path, before, hash(after), now_ms()],
        )?;
        Ok(())
    }

    pub fn add_command_checkpoints(
        &self,
        chat_id: &str,
        message_id: &str,
        call_id: &str,
        changes: &[Change],
        since: i64,
    ) -> AppResult<Vec<PathBuf>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let now = now_ms();
        let mut saved = Vec::new();
        {
            let mut touched = tx.prepare(
                "SELECT EXISTS(SELECT 1 FROM checkpoints WHERE created_at >= ?1 AND path = ?2)",
            )?;
            let mut add = tx.prepare(
                "INSERT INTO checkpoints(id, chat_id, message_id, call_id, path, before, after_hash, created_at, exec)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for c in changes {
                let path = c.path.to_string_lossy();
                if touched.query_row(params![since, path], |r| r.get::<_, bool>(0))? {
                    continue;
                }
                add.execute(params![
                    new_id(),
                    chat_id,
                    message_id,
                    call_id,
                    path,
                    c.before,
                    hash(c.after.as_deref().unwrap_or_default()),
                    now,
                    c.exec
                ])?;
                saved.push(c.path.clone());
            }
        }
        tx.commit()?;
        Ok(saved)
    }

    pub fn changed_paths(&self, chat_id: &str) -> AppResult<Vec<PathBuf>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT path FROM checkpoints WHERE chat_id = ?1 GROUP BY path ORDER BY MAX(created_at)",
        )?;
        let rows = stmt
            .query_map([chat_id], |r| r.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows.into_iter().map(PathBuf::from).collect())
    }

    pub fn chat_originals(&self, chat_id: &str) -> AppResult<Vec<Original>> {
        self.originals_since(chat_id, 0)
    }

    pub fn originals_since(&self, chat_id: &str, since: i64) -> AppResult<Vec<Original>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT path, before, exec FROM checkpoints c
             WHERE chat_id = ?1 AND created_at = (
                SELECT MIN(created_at) FROM checkpoints
                WHERE chat_id = ?1 AND path = c.path AND created_at >= ?2)
             GROUP BY path ORDER BY MIN(created_at)",
        )?;
        let rows = stmt
            .query_map(params![chat_id, since], original)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn original(&self, chat_id: &str, path: &str) -> AppResult<Option<Original>> {
        Ok(self
            .reader()
            .query_row(
                "SELECT path, before, exec FROM checkpoints WHERE chat_id = ?1 AND path = ?2 ORDER BY created_at LIMIT 1",
                params![chat_id, path],
                original,
            )
            .optional()?)
    }

    pub fn last_hash(&self, chat_id: &str, path: &str) -> AppResult<Option<String>> {
        Ok(self
            .reader()
            .query_row(
                "SELECT after_hash FROM checkpoints WHERE chat_id = ?1 AND path = ?2 ORDER BY created_at DESC, rowid DESC LIMIT 1",
                params![chat_id, path],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn clear_checkpoints_since(&self, chat_id: &str, since: i64) -> AppResult<()> {
        self.conn().execute(
            "DELETE FROM checkpoints WHERE chat_id = ?1 AND created_at >= ?2",
            params![chat_id, since],
        )?;
        Ok(())
    }

    pub fn clear_checkpoints(&self, chat_id: &str, path: Option<&str>) -> AppResult<()> {
        match path {
            Some(p) => self.conn().execute(
                "DELETE FROM checkpoints WHERE chat_id = ?1 AND path = ?2",
                params![chat_id, p],
            )?,
            None => self
                .conn()
                .execute("DELETE FROM checkpoints WHERE chat_id = ?1", [chat_id])?,
        };
        Ok(())
    }

    pub fn approval_prefixes(&self, project_ids: &[String], tool: &str) -> AppResult<Vec<String>> {
        let conn = self.reader();
        let mut stmt =
            conn.prepare("SELECT project_id, pattern FROM approval_rules WHERE tool = ?1")?;
        let rows = stmt
            .query_map([tool], |r| {
                Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?))
            })?
            .filter_map(Result::ok)
            .filter(|(pid, _)| pid.as_ref().is_none_or(|p| project_ids.contains(p)))
            .map(|(_, pat)| pat)
            .collect();
        Ok(rows)
    }

    pub fn list_approval_rules(&self) -> AppResult<Vec<crate::commands::settings::ApprovalRule>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(
            "SELECT r.id, r.tool, r.pattern, r.project_id, p.name FROM approval_rules r
             LEFT JOIN projects p ON p.id = r.project_id ORDER BY r.tool, r.pattern",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(crate::commands::settings::ApprovalRule {
                    id: r.get(0)?,
                    tool: r.get(1)?,
                    pattern: r.get(2)?,
                    project_id: r.get(3)?,
                    project_name: r.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_approval_rule(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM approval_rules WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn add_approval_rule(
        &self,
        project_id: Option<&str>,
        tool: &str,
        pattern: &str,
    ) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO approval_rules(id, project_id, tool, pattern, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![new_id(), project_id, tool, pattern, now_ms()],
        )?;
        Ok(())
    }
}
