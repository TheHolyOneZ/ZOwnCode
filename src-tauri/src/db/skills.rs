use rusqlite::{OptionalExtension, Row, params};

use super::Db;
use crate::domain::{Skill, SkillSourceKind};
use crate::error::AppResult;
use crate::util::{new_id, now_ms};

fn kind_str(k: SkillSourceKind) -> &'static str {
    match k {
        SkillSourceKind::Folder => "folder",
        SkillSourceKind::Zip => "zip",
        SkillSourceKind::Github => "github",
        SkillSourceKind::Claude => "claude",
    }
}

fn kind_from(s: &str) -> SkillSourceKind {
    match s {
        "zip" => SkillSourceKind::Zip,
        "github" => SkillSourceKind::Github,
        "claude" => SkillSourceKind::Claude,
        _ => SkillSourceKind::Folder,
    }
}

const COLS: &str = "id, name, description, dir, source, source_ref, enabled, hash, installed_at";

fn row(r: &Row) -> rusqlite::Result<Skill> {
    let source: String = r.get(4)?;
    let hash: String = r.get(7)?;
    Ok(Skill {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        dir: r.get(3)?,
        source: kind_from(&source),
        source_ref: r.get(5)?,
        enabled: r.get(6)?,
        has_scripts: hash.ends_with(":s"),
        installed_at: r.get(8)?,
    })
}

pub struct NewSkill<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub dir: &'a str,
    pub source: SkillSourceKind,
    pub source_ref: Option<&'a str>,
    pub hash: &'a str,
    pub has_scripts: bool,
}

impl Db {
    pub fn list_skills(&self) -> AppResult<Vec<Skill>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(&format!("SELECT {COLS} FROM skills ORDER BY name"))?;
        let rows = stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_skill(&self, id: &str) -> AppResult<Skill> {
        Ok(self.reader().query_row(
            &format!("SELECT {COLS} FROM skills WHERE id = ?1"),
            [id],
            row,
        )?)
    }

    pub fn find_skill(&self, name: &str) -> AppResult<Option<Skill>> {
        Ok(self
            .reader()
            .query_row(
                &format!("SELECT {COLS} FROM skills WHERE name = ?1"),
                [name],
                row,
            )
            .optional()?)
    }

    pub fn upsert_skill(&self, s: NewSkill) -> AppResult<Skill> {
        let hash = format!("{}:{}", s.hash, if s.has_scripts { "s" } else { "-" });
        let id = self
            .find_skill(s.name)?
            .map(|x| x.id)
            .unwrap_or_else(new_id);
        self.conn().execute(
            "INSERT INTO skills(id, name, description, dir, source, source_ref, enabled, hash, installed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8)
             ON CONFLICT(name) DO UPDATE SET description = ?3, dir = ?4, source = ?5, source_ref = ?6,
               hash = ?7, installed_at = ?8",
            params![id, s.name, s.description, s.dir, kind_str(s.source), s.source_ref, hash, now_ms()],
        )?;
        self.get_skill(&id)
    }

    pub fn set_skill_enabled(&self, id: &str, enabled: bool) -> AppResult<()> {
        self.conn().execute(
            "UPDATE skills SET enabled = ?2 WHERE id = ?1",
            params![id, enabled],
        )?;
        Ok(())
    }

    pub fn delete_skill(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM skills WHERE id = ?1", [id])?;
        Ok(())
    }
}
