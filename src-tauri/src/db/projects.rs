use super::Db;
use crate::domain::Project;
use crate::error::AppResult;
use crate::util::now_ms;

fn row(r: &rusqlite::Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: r.get("id")?,
        name: r.get("name")?,
        path: r.get("path")?,
        hue: r.get("hue")?,
        instructions: r.get("instructions")?,
        icon: r.get("icon")?,
        cover_at: r.get("cover_at")?,
        pinned: r.get("pinned")?,
        last_opened: r.get("last_opened")?,
        away_at: r.get("away_at")?,
    })
}

const SELECT: &str = "SELECT p.*, c.updated_at AS cover_at FROM projects p
     LEFT JOIN project_covers c ON c.project_id = p.id";

impl Db {
    pub fn list_projects(&self) -> AppResult<Vec<Project>> {
        let conn = self.reader();
        let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY p.last_opened DESC"))?;
        let rows = stmt.query_map([], row)?.collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_project(&self, id: &str) -> AppResult<Project> {
        Ok(self
            .reader()
            .query_row(&format!("{SELECT} WHERE p.id = ?1"), [id], row)?)
    }

    pub fn find_project_by_path(&self, path: &str) -> AppResult<Option<Project>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .reader()
            .query_row(&format!("{SELECT} WHERE p.path = ?1"), [path], row)
            .optional()?)
    }

    pub fn insert_project(&self, p: &Project) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO projects(id, name, path, hue, instructions, icon, created_at, last_opened)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            (
                &p.id,
                &p.name,
                &p.path,
                p.hue,
                &p.instructions,
                &p.icon,
                now_ms(),
                p.last_opened,
            ),
        )?;
        Ok(())
    }

    pub fn update_project(&self, p: &Project) -> AppResult<()> {
        self.conn().execute(
            "UPDATE projects SET name = ?2, hue = ?3, instructions = ?4, icon = ?5, pinned = ?6, away_at = ?7
             WHERE id = ?1",
            (
                &p.id,
                &p.name,
                p.hue,
                &p.instructions,
                &p.icon,
                p.pinned,
                p.away_at,
            ),
        )?;
        Ok(())
    }

    pub fn touch_project(&self, id: &str) -> AppResult<()> {
        self.conn().execute(
            "UPDATE projects SET last_opened = ?2 WHERE id = ?1",
            (id, now_ms()),
        )?;
        Ok(())
    }

    pub fn project_cover(&self, id: &str) -> AppResult<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .reader()
            .query_row(
                "SELECT data FROM project_covers WHERE project_id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_project_cover(&self, id: &str, data: Option<&str>) -> AppResult<()> {
        let conn = self.conn();
        match data {
            Some(d) => conn.execute(
                "INSERT INTO project_covers(project_id, data, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(project_id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
                (id, d, now_ms()),
            )?,
            None => conn.execute("DELETE FROM project_covers WHERE project_id = ?1", [id])?,
        };
        Ok(())
    }

    pub fn delete_project(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM projects WHERE id = ?1", [id])?;
        Ok(())
    }
}
