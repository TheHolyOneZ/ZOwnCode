use rusqlite::{OptionalExtension, params};

use super::Db;
use crate::error::AppResult;
use crate::util::now_ms;
use crate::workflows::{StepState, Workflow, WorkflowRun, WorkflowStatus, built_in};

const CLOSED: &str = "ZOwnCode was closed while this step was running.";

impl Db {
    pub fn list_workflows(&self) -> AppResult<Vec<Workflow>> {
        let saved: Vec<Workflow> = {
            let conn = self.reader();
            let mut stmt = conn.prepare("SELECT data FROM workflows ORDER BY created_at")?;
            stmt.query_map([], |r| r.get::<_, String>(0))?
                .filter_map(Result::ok)
                .filter_map(|raw| serde_json::from_str(&raw).ok())
                .collect()
        };
        let own = saved.iter().filter(|w: &&Workflow| !w.built_in).cloned();
        let mut list: Vec<Workflow> = built_in()
            .into_iter()
            .map(|w| saved.iter().find(|s| s.id == w.id).cloned().unwrap_or(w))
            .collect();
        list.extend(own);
        Ok(list)
    }

    pub fn save_workflow(&self, w: &Workflow) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO workflows(id, data, created_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![w.id, serde_json::to_string(w)?, now_ms()],
        )?;
        Ok(())
    }

    pub fn delete_workflow(&self, id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM workflows WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn workflow_run(&self, chat_id: &str) -> AppResult<Option<WorkflowRun>> {
        let raw: Option<String> = self
            .reader()
            .query_row(
                "SELECT data FROM workflow_runs WHERE chat_id = ?1",
                [chat_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|r| serde_json::from_str(&r).ok()))
    }

    pub fn list_workflow_runs(&self) -> AppResult<Vec<WorkflowRun>> {
        let conn = self.reader();
        let mut stmt = conn.prepare("SELECT data FROM workflow_runs")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows
            .filter_map(Result::ok)
            .filter_map(|raw| serde_json::from_str(&raw).ok())
            .collect())
    }

    pub fn save_workflow_run(&self, run: &WorkflowRun) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO workflow_runs(chat_id, data) VALUES (?1, ?2)
             ON CONFLICT(chat_id) DO UPDATE SET data = excluded.data",
            params![run.chat_id, serde_json::to_string(run)?],
        )?;
        Ok(())
    }

    pub fn delete_workflow_run(&self, chat_id: &str) -> AppResult<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM workflow_runs WHERE chat_id = ?1", [chat_id])?
            > 0)
    }

    pub fn recover_workflow_runs(&self) -> AppResult<usize> {
        let mut open = 0;
        for mut run in self.list_workflow_runs()? {
            if run.status != WorkflowStatus::Running {
                continue;
            }
            open += 1;
            run.status = WorkflowStatus::Stopped;
            run.note = Some(CLOSED.into());
            for s in &mut run.steps {
                if s.state == StepState::Running {
                    s.state = StepState::Pending;
                }
            }
            self.save_workflow_run(&run)?;
        }
        Ok(open)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_built_in_workflows_replace_the_original_until_reset() {
        let db = Db::memory().unwrap();
        let count = built_in().len();
        let mut first = db.list_workflows().unwrap().remove(0);
        first.name = "Mine".into();
        first.edited = true;
        db.save_workflow(&first).unwrap();
        let mut own = first.clone();
        own.id = "own".into();
        own.built_in = false;
        db.save_workflow(&own).unwrap();

        let list = db.list_workflows().unwrap();
        assert_eq!(list.len(), count + 1);
        assert_eq!(list[0].name, "Mine");
        assert_eq!(list[count].id, "own");

        db.delete_workflow(&first.id).unwrap();
        assert_eq!(db.list_workflows().unwrap()[0].name, built_in()[0].name);
    }

    #[test]
    fn running_workflows_are_stopped_after_a_restart() {
        let db = Db::memory().unwrap();
        db.conn()
            .execute(
                "INSERT INTO chats(id, title, provider_id, model_id, effort, approval_mode, created_at, updated_at)
                 VALUES ('c', 't', 'p', 'm', 'low', 'ask', 0, 0)",
                [],
            )
            .unwrap();
        let mut run = WorkflowRun::new("c", &built_in()[0], "m", 1);
        run.steps[0].state = StepState::Running;
        db.save_workflow_run(&run).unwrap();
        assert_eq!(db.recover_workflow_runs().unwrap(), 1);
        let after = db.workflow_run("c").unwrap().unwrap();
        assert_eq!(after.status, WorkflowStatus::Stopped);
        assert_eq!(after.steps[0].state, StepState::Pending);
        assert_eq!(db.recover_workflow_runs().unwrap(), 0);
        db.delete_chat("c").unwrap();
        assert!(db.workflow_run("c").unwrap().is_none());
    }
}
