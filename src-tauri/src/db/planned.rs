use rusqlite::params;

use super::Db;
use crate::error::AppResult;
use crate::planned::PlannedTask;
use crate::util::now_ms;

impl Db {
    pub fn list_planned(&self) -> AppResult<Vec<PlannedTask>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT data FROM planned ORDER BY created_at, id")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows
            .filter_map(Result::ok)
            .filter_map(|raw| serde_json::from_str(&raw).ok())
            .collect())
    }

    pub fn put_planned(&self, task: &PlannedTask) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO planned(id, data, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![task.id, serde_json::to_string(task)?, now_ms()],
        )?;
        Ok(())
    }

    pub fn delete_planned(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM planned WHERE id = ?1", [id])?;
        Ok(())
    }
}
