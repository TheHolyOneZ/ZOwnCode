use rusqlite::params;

use super::Db;
use crate::domain::{Message, Part, Role, ToolStatus};
use crate::error::AppResult;

pub const INTERRUPTED: &str =
    "ZOwnCode closed before this reply was finished. Everything up to this point is saved.";

pub fn settle(message: &mut Message) {
    for p in &mut message.parts {
        match p {
            Part::Tool { call }
                if matches!(
                    call.status,
                    ToolStatus::Streaming | ToolStatus::Running | ToolStatus::PendingApproval
                ) =>
            {
                call.status = ToolStatus::Error;
                call.error = Some("Stopped before it finished.".into());
            }
            Part::Thinking { streaming, .. } => *streaming = None,
            _ => {}
        }
    }
}

impl Db {
    pub fn set_active_run(&self, m: &Message) -> AppResult<()> {
        self.conn().execute(
            "INSERT INTO active_runs(chat_id, message_id, model, provider_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(chat_id) DO UPDATE SET message_id = excluded.message_id, model = excluded.model,
                                                provider_id = excluded.provider_id, created_at = excluded.created_at",
            params![m.chat_id, m.id, m.model, m.provider_id, m.created_at],
        )?;
        Ok(())
    }

    pub fn clear_active_run(&self, chat_id: &str) -> AppResult<()> {
        self.conn()
            .execute("DELETE FROM active_runs WHERE chat_id = ?1", [chat_id])?;
        Ok(())
    }

    pub fn recover_runs(&self) -> AppResult<usize> {
        let open: Vec<Message> = {
            let conn = self.reader();
            let mut stmt = conn.prepare(
                "SELECT chat_id, message_id, model, provider_id, created_at FROM active_runs",
            )?;
            stmt.query_map([], |r| {
                Ok(Message {
                    chat_id: r.get(0)?,
                    id: r.get(1)?,
                    role: Role::Assistant,
                    parts: Vec::new(),
                    model: r.get(2)?,
                    provider_id: r.get(3)?,
                    usage: None,
                    created_at: r.get(4)?,
                    duration_ms: None,
                })
            })?
            .collect::<Result<_, _>>()?
        };
        for empty in &open {
            let mut message = self
                .list_messages(&empty.chat_id)?
                .into_iter()
                .find(|m| m.id == empty.id)
                .unwrap_or_else(|| empty.clone());
            settle(&mut message);
            message.parts.push(Part::Error {
                message: INTERRUPTED.into(),
            });
            self.upsert_message(&message)?;
            self.clear_active_run(&empty.chat_id)?;
        }
        Ok(open.len())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::domain::{ApprovalMode, Chat, ChatMode, Effort, ModelRef, RunStatus, ToolCall};

    pub fn chat(id: &str) -> Chat {
        Chat {
            id: id.into(),
            title: "t".into(),
            project_ids: Vec::new(),
            model: ModelRef {
                provider_id: "p".into(),
                model_id: "m".into(),
            },
            effort: Effort::Medium,
            approval_mode: ApprovalMode::Ask,
            mode: ChatMode::Agent,
            architect_config: None,
            pinned: false,
            media: false,
            updated_at: 0,
            status: RunStatus::Idle,
            summary: None,
            summary_upto: None,
        }
    }

    fn reply(chat_id: &str, id: &str) -> Message {
        Message {
            id: id.into(),
            chat_id: chat_id.into(),
            role: Role::Assistant,
            parts: Vec::new(),
            model: Some("m".into()),
            provider_id: Some("p".into()),
            usage: None,
            created_at: 5,
            duration_ms: None,
        }
    }

    #[test]
    fn the_time_a_reply_took_is_kept() {
        let db = Db::memory().unwrap();
        db.insert_chat(&chat("c")).unwrap();
        let mut message = reply("c", "a");
        db.upsert_message(&message).unwrap();
        assert_eq!(db.list_messages("c").unwrap()[0].duration_ms, None);
        message.duration_ms = Some(252_000);
        db.upsert_message(&message).unwrap();
        assert_eq!(db.list_messages("c").unwrap()[0].duration_ms, Some(252_000));
    }

    #[test]
    fn unfinished_replies_are_settled_once() {
        let db = Db::memory().unwrap();
        for id in ["empty", "partial", "done"] {
            db.insert_chat(&chat(id)).unwrap();
        }
        db.set_active_run(&reply("empty", "a")).unwrap();
        let mut partial = reply("partial", "b");
        db.set_active_run(&partial).unwrap();
        partial.parts = vec![
            Part::Text {
                text: "Looking".into(),
            },
            Part::Tool {
                call: ToolCall {
                    id: "1".into(),
                    name: "run_command".into(),
                    input: serde_json::json!({}),
                    status: ToolStatus::Running,
                    output: None,
                    error: None,
                    duration_ms: None,
                    meta: None,
                    checks: None,
                    opaque: None,
                    cut: None,
                },
            },
        ];
        db.upsert_message(&partial).unwrap();
        db.set_active_run(&reply("done", "c")).unwrap();
        db.clear_active_run("done").unwrap();

        assert_eq!(db.recover_runs().unwrap(), 2);
        let first = db.list_messages("empty").unwrap();
        assert!(
            matches!(first[0].parts.as_slice(), [Part::Error { message }] if message == INTERRUPTED)
        );
        let second = db.list_messages("partial").unwrap();
        assert_eq!(second[0].parts.len(), 3);
        assert!(
            matches!(&second[0].parts[1], Part::Tool { call } if call.status == ToolStatus::Error)
        );
        assert!(db.list_messages("done").unwrap().is_empty());
        assert_eq!(db.recover_runs().unwrap(), 0);
        assert_eq!(db.list_messages("partial").unwrap()[0].parts.len(), 3);
    }
}
