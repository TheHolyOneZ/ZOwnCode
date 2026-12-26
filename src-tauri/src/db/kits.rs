use std::collections::HashSet;

use rusqlite::{Row, params};

use super::Db;
use crate::domain::{ChatTools, Kit};
use crate::error::AppResult;
use crate::util::{new_id, now_ms};

const COLS: &str = "id, name, description, skills, mcp, instructions, created_at";

fn list(raw: String) -> Vec<String> {
    serde_json::from_str(&raw).unwrap_or_default()
}

fn row(r: &Row) -> rusqlite::Result<Kit> {
    Ok(Kit {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        skills: list(r.get(3)?),
        mcp: list(r.get(4)?),
        instructions: r.get(5)?,
        created_at: r.get(6)?,
    })
}

pub fn chat_tools_key(chat_id: &str) -> String {
    format!("chat.tools.{chat_id}")
}

#[derive(Debug, Default)]
pub struct Active {
    pub skills: HashSet<String>,
    pub dropped: HashSet<String>,
    pub mcp: HashSet<String>,
    pub instructions: Vec<(String, String)>,
}

impl Db {
    pub fn list_kits(&self) -> AppResult<Vec<Kit>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(&format!(
            "SELECT {COLS} FROM kits ORDER BY name COLLATE NOCASE"
        ))?;
        let rows = stmt.query_map([], row)?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn save_kit(&self, kit: &Kit) -> AppResult<Kit> {
        let mut kit = kit.clone();
        if kit.id.is_empty() {
            kit.id = new_id();
            kit.created_at = now_ms();
        }
        self.conn().execute(
            "INSERT INTO kits (id, name, description, skills, mcp, instructions, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET name = ?2, description = ?3, skills = ?4, mcp = ?5, instructions = ?6",
            params![
                kit.id,
                kit.name.trim(),
                kit.description.trim(),
                serde_json::to_string(&kit.skills)?,
                serde_json::to_string(&kit.mcp)?,
                kit.instructions,
                kit.created_at,
            ],
        )?;
        Ok(kit)
    }

    pub fn delete_kit(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM kits WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn project_kits(&self, project_id: &str) -> AppResult<Vec<String>> {
        let conn = self.reader();
        let mut stmt = conn.prepare("SELECT kit_id FROM project_kits WHERE project_id = ?1")?;
        let rows = stmt.query_map([project_id], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(Result::ok).collect())
    }

    pub fn set_project_kits(&self, project_id: &str, kit_ids: &[String]) -> AppResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM project_kits WHERE project_id = ?1",
            [project_id],
        )?;
        for k in kit_ids {
            tx.execute(
                "INSERT OR IGNORE INTO project_kits (project_id, kit_id) VALUES (?1, ?2)",
                params![project_id, k],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn active_tools(&self, chat_id: &str, project_ids: &[String]) -> Active {
        let mut out = Active::default();
        let kits = self.list_kits().unwrap_or_default();
        let mut seen = HashSet::new();
        for pid in project_ids {
            for kid in self.project_kits(pid).unwrap_or_default() {
                if !seen.insert(kid.clone()) {
                    continue;
                }
                if let Some(k) = kits.iter().find(|k| k.id == kid) {
                    out.skills.extend(k.skills.iter().cloned());
                    out.mcp.extend(k.mcp.iter().cloned());
                    if !k.instructions.trim().is_empty() {
                        out.instructions
                            .push((format!("Kit {}", k.name), k.instructions.clone()));
                    }
                }
            }
        }
        let tools: ChatTools = self
            .get_setting(&chat_tools_key(chat_id))
            .ok()
            .flatten()
            .unwrap_or_default();
        out.skills.extend(tools.add.iter().cloned());
        for d in &tools.drop {
            out.skills.remove(d);
        }
        out.dropped = tools.drop.into_iter().collect();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kits_combine_with_chat_overrides() {
        let db = Db::memory().unwrap();
        db.conn()
            .execute(
                "INSERT INTO projects (id, name, path, hue, created_at, last_opened) VALUES ('p', 'P', '/p', 0, 0, 0)",
                [],
            )
            .unwrap();
        let web = db
            .save_kit(&Kit {
                id: String::new(),
                name: "Web".into(),
                description: String::new(),
                skills: vec!["react".into(), "gsap".into()],
                mcp: vec!["browser".into()],
                instructions: "Use TSX.".into(),
                created_at: 0,
            })
            .unwrap();
        db.set_project_kits("p", std::slice::from_ref(&web.id))
            .unwrap();
        db.set_setting(
            &chat_tools_key("c"),
            &ChatTools {
                add: vec!["sql".into()],
                drop: vec!["gsap".into()],
            },
        )
        .unwrap();
        let a = db.active_tools("c", &["p".into()]);
        assert!(a.skills.contains("react") && a.skills.contains("sql"));
        assert!(!a.skills.contains("gsap") && a.dropped.contains("gsap"));
        assert!(a.mcp.contains("browser"));
        assert_eq!(a.instructions.len(), 1);
        db.delete_kit(&web.id).unwrap();
        assert!(db.project_kits("p").unwrap().is_empty());
    }
}
