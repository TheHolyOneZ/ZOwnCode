use std::path::Path;

use serde::Serialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use super::changes::put_back;
use crate::agent::{self, chat_roots};
use crate::db::Db;
use crate::db::checkpoints::{Original, hash};
use crate::domain::{Message, Role};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum RewindStep {
    Restore,
    Remove,
    BringBack,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct RewindFile {
    pub path: String,
    pub display: String,
    pub step: RewindStep,
    pub touched: bool,
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct RewindPreview {
    pub files: Vec<RewindFile>,
    pub messages: u32,
}

struct Step {
    original: Original,
    step: RewindStep,
    touched: bool,
}

fn steps(db: &Db, chat_id: &str, since: i64) -> AppResult<Vec<Step>> {
    let mut out = Vec::new();
    for original in db.originals_since(chat_id, since)? {
        let now = std::fs::read(Path::new(&original.path)).ok();
        if now == original.before {
            continue;
        }
        let step = match (&original.before, &now) {
            (None, _) => RewindStep::Remove,
            (Some(_), None) => RewindStep::BringBack,
            (Some(_), Some(_)) => RewindStep::Restore,
        };
        let touched = db
            .last_hash(chat_id, &original.path)?
            .is_some_and(|h| h != hash(now.as_deref().unwrap_or_default()));
        out.push(Step {
            original,
            step,
            touched,
        });
    }
    Ok(out)
}

fn request(state: &AppState, chat_id: &str, message_id: &str) -> AppResult<(Message, u32)> {
    let mut list = state.db.list_messages(chat_id)?;
    let at = list
        .iter()
        .position(|m| m.id == message_id && m.role == Role::User)
        .ok_or_else(|| AppError::not_found("That message is no longer in this chat."))?;
    let after = (list.len() - at) as u32;
    Ok((list.swap_remove(at), after))
}

#[tauri::command(async)]
pub fn rewind_preview(
    state: St<'_>,
    chat_id: String,
    message_id: String,
) -> AppResult<RewindPreview> {
    let (message, messages) = request(&state, &chat_id, &message_id)?;
    let roots = chat_roots(&state.db.projects_for(&state.db.get_chat(&chat_id)?));
    let files = steps(&state.db, &chat_id, message.created_at)?
        .into_iter()
        .map(|s| RewindFile {
            display: roots.display(Path::new(&s.original.path)),
            path: s.original.path,
            step: s.step,
            touched: s.touched,
        })
        .collect();
    Ok(RewindPreview { files, messages })
}

#[tauri::command(async)]
pub fn rewind(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    message_id: String,
    files: bool,
    messages: bool,
) -> AppResult<u32> {
    if state.runs.busy(&chat_id) {
        return Err(AppError::invalid(
            "This chat is still working. Stop it first.",
        ));
    }
    let (message, _) = request(&state, &chat_id, &message_id)?;
    let mut done = 0;
    if files {
        state.lsp.stop_unwatched();
        for s in steps(&state.db, &chat_id, message.created_at)? {
            put_back(&s.original).map_err(|e| {
                AppError::new(
                    e.kind,
                    format!(
                        "{} couldn't be put back: {}. The chat is unchanged.",
                        s.original.path, e.message
                    ),
                )
            })?;
            done += 1;
        }
        state
            .db
            .clear_checkpoints_since(&chat_id, message.created_at)?;
        emit(
            &app,
            AgentEvent::FilesChanged {
                chat_id: chat_id.clone(),
            },
        );
    }
    if messages {
        agent::cut(&state, &app, &chat_id, message.created_at)?;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(db: &Db) -> String {
        db.conn()
            .execute(
                "INSERT INTO chats(id, title, provider_id, model_id, effort, approval_mode, created_at, updated_at)
                 VALUES ('c1', 'T', 'p', 'm', 'medium', 'ask', 1, 1)",
                [],
            )
            .unwrap();
        "c1".into()
    }

    #[test]
    fn files_go_back_to_a_point_in_the_chat() {
        let dir = std::env::temp_dir().join(format!("zown-rewind-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = |n: &str| dir.join(n).to_string_lossy().into_owned();
        let db = Db::memory().unwrap();
        let chat = chat(&db);
        let edit = |n: &str, before: Option<&str>, after: &str| {
            std::fs::write(path(n), after).unwrap();
            db.add_checkpoint(
                &chat,
                "m",
                "c",
                &path(n),
                before.map(str::as_bytes),
                after.as_bytes(),
            )
            .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        };
        edit("a.txt", Some("one"), "two");
        let point = crate::util::now_ms();
        edit("a.txt", Some("two"), "three");
        edit("a.txt", Some("three"), "four");
        edit("new.txt", None, "fresh");
        edit("mine.txt", Some("x"), "y");
        std::fs::write(path("mine.txt"), "changed by hand").unwrap();

        let mut found = steps(&db, &chat, point).unwrap();
        found.sort_by(|a, b| a.original.path.cmp(&b.original.path));
        assert_eq!(
            found
                .iter()
                .map(|s| (s.step, s.touched))
                .collect::<Vec<_>>(),
            [
                (RewindStep::Restore, false),
                (RewindStep::Restore, true),
                (RewindStep::Remove, false),
            ]
        );
        for s in &found {
            put_back(&s.original).unwrap();
        }
        db.clear_checkpoints_since(&chat, point).unwrap();
        assert_eq!(std::fs::read_to_string(path("a.txt")).unwrap(), "two");
        assert!(!Path::new(&path("new.txt")).exists());
        assert!(steps(&db, &chat, point).unwrap().is_empty());
        let left = db.chat_originals(&chat).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].before.as_deref(), Some(b"one".as_slice()));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cutting_into_summarized_messages_drops_the_summary() {
        let db = Db::memory().unwrap();
        let chat = chat(&db);
        db.set_chat_summary(&chat, "short", 50).unwrap();
        db.delete_messages_after(&chat, 60).unwrap();
        assert!(db.get_chat(&chat).unwrap().summary.is_some());
        db.delete_messages_after(&chat, 40).unwrap();
        assert!(db.get_chat(&chat).unwrap().summary.is_none());
    }
}
