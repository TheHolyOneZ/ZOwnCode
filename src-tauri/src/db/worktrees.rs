use rusqlite::params;

use super::Db;
use crate::domain::{Chat, Project};
use crate::error::AppResult;
use crate::worktrees::Worktree;

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Worktree> {
    Ok(Worktree {
        chat_id: r.get("chat_id")?,
        project_id: r.get("project_id")?,
        repo: r.get("repo")?,
        root: r.get("root")?,
        path: r.get("path")?,
        branch: r.get("branch")?,
        base: r.get("base")?,
        created_at: r.get("created_at")?,
    })
}

impl Db {
    pub fn list_worktrees(&self) -> AppResult<Vec<Worktree>> {
        let conn = self.reader();
        let mut stmt = conn.prepare("SELECT * FROM worktrees ORDER BY created_at")?;
        let rows = stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn chat_worktrees(&self, chat_id: &str) -> AppResult<Vec<Worktree>> {
        let conn = self.reader();
        let mut stmt =
            conn.prepare("SELECT * FROM worktrees WHERE chat_id = ?1 ORDER BY created_at")?;
        let rows = stmt
            .query_map([chat_id], row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn save_worktree(&self, w: &Worktree) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO worktrees(chat_id, project_id, repo, root, path, branch, base, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(chat_id, project_id) DO UPDATE SET base = excluded.base",
            params![
                w.chat_id,
                w.project_id,
                w.repo,
                w.root,
                w.path,
                w.branch,
                w.base,
                w.created_at
            ],
        )?;
        Ok(())
    }

    pub fn drop_worktree(&self, w: &Worktree) -> AppResult<()> {
        let conn = self.conn();
        conn.execute(
            "DELETE FROM worktrees WHERE chat_id = ?1 AND project_id = ?2",
            [&w.chat_id, &w.project_id],
        )?;
        conn.execute(
            "DELETE FROM checkpoints WHERE chat_id = ?1 AND substr(path, 1, length(?2) + 1) IN (?2 || '/', ?2 || '\\')",
            [&w.chat_id, &w.root],
        )?;
        Ok(())
    }

    pub fn projects_at(&self, ids: &[String], chat_id: Option<&str>) -> Vec<Project> {
        let copies = chat_id
            .and_then(|c| self.chat_worktrees(c).ok())
            .unwrap_or_default();
        ids.iter()
            .filter_map(|id| self.get_project(id).ok())
            .map(|mut p| {
                if let Some(w) = copies.iter().find(|w| w.project_id == p.id) {
                    p.path.clone_from(&w.path);
                }
                p
            })
            .collect()
    }

    pub fn projects_for(&self, chat: &Chat) -> Vec<Project> {
        self.projects_at(&chat.project_ids, Some(&chat.id))
    }
}
