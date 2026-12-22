use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tauri::AppHandle;

use super::St;
use crate::domain::{Chat, RunStatus};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::state::AppState;
use crate::worktrees::{self, Moved, OwnCopy, Worktree};

fn idle(state: &AppState, chat_id: &str) -> AppResult<Chat> {
    if state.runs.busy(chat_id) || state.runs.status(chat_id) != RunStatus::Idle {
        return Err(AppError::invalid("Wait for this chat to finish first."));
    }
    state.db.get_chat(chat_id)
}

fn changed(state: &AppState, app: &AppHandle, chat_id: String) {
    state.lsp.stop_unwatched();
    emit(app, AgentEvent::FilesChanged { chat_id });
}

pub async fn let_go(state: &Arc<AppState>, app: &AppHandle, list: Vec<Worktree>) -> Vec<String> {
    for w in &list {
        for _ in 0..50 {
            if !state.runs.busy(&w.chat_id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        state.terminals.close_inside(app, Path::new(&w.root));
        state.lsp.stop(Some(Path::new(&w.root)));
    }
    worktrees::release_all(state, list).await
}

#[tauri::command(async)]
pub fn list_own_copies(state: St<'_>) -> AppResult<Vec<OwnCopy>> {
    Ok(state
        .db
        .list_worktrees()?
        .iter()
        .map(OwnCopy::from)
        .collect())
}

#[tauri::command]
pub async fn own_copy_problem(
    state: St<'_>,
    project_ids: Vec<String>,
) -> AppResult<Option<String>> {
    for id in &project_ids {
        if let Err(e) = worktrees::possible(&state.db.get_project(id)?).await {
            return Ok(Some(e.message));
        }
    }
    Ok(None)
}

#[tauri::command]
pub async fn start_own_copy(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
) -> AppResult<Vec<OwnCopy>> {
    let chat = idle(&state, &chat_id)?;
    let made = worktrees::start(&state, &chat, &chat.title).await?;
    changed(&state, &app, chat_id);
    Ok(made)
}

#[tauri::command]
pub async fn leave_own_copy(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
) -> AppResult<Vec<String>> {
    idle(&state, &chat_id)?;
    let list = state.db.chat_worktrees(&chat_id)?;
    let kept = let_go(state.inner(), &app, list).await;
    changed(&state, &app, chat_id);
    Ok(kept)
}

#[tauri::command]
pub async fn bring_changes(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<Moved> {
    idle(&state, &chat_id)?;
    let moved = worktrees::bring(&state, &chat_id).await?;
    changed(&state, &app, chat_id);
    Ok(moved)
}

#[tauri::command]
pub async fn undo_bring_changes(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<()> {
    idle(&state, &chat_id)?;
    worktrees::undo_bring(&state, &chat_id).await?;
    changed(&state, &app, chat_id);
    Ok(())
}

#[tauri::command]
pub async fn update_own_copy(app: AppHandle, state: St<'_>, chat_id: String) -> AppResult<Moved> {
    idle(&state, &chat_id)?;
    let moved = worktrees::refresh(&state, &chat_id).await?;
    changed(&state, &app, chat_id);
    Ok(moved)
}

#[tauri::command]
pub async fn project_news(state: St<'_>, chat_id: String) -> AppResult<u32> {
    worktrees::news(&state, &chat_id).await
}
