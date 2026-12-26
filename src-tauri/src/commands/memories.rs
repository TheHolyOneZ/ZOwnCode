use serde::Deserialize;
use tauri::AppHandle;
use ts_rs::TS;

use super::St;
use crate::agent::suggest;
use crate::db::memories::NewMemory;
use crate::domain::{Memory, MemoryScope, MemoryStatus};
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};

fn changed(app: &AppHandle) {
    emit(app, AgentEvent::MemoriesChanged {});
}

#[tauri::command(async)]
pub fn list_memories(state: St<'_>) -> AppResult<Vec<Memory>> {
    state.db.list_memories()
}

#[derive(Debug, Deserialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInput {
    pub content: String,
    pub scope: MemoryScope,
    #[ts(optional)]
    pub project_id: Option<String>,
}

#[tauri::command(async)]
pub fn create_memory(app: AppHandle, state: St<'_>, input: MemoryInput) -> AppResult<Memory> {
    let content = input.content.trim();
    if content.is_empty() {
        return Err(AppError::invalid("Write what should be remembered."));
    }
    if input.scope == MemoryScope::Project && input.project_id.is_none() {
        return Err(AppError::invalid("Choose a project for a project memory."));
    }
    let m = state.db.insert_memory(NewMemory {
        scope: input.scope,
        project_id: input
            .project_id
            .as_deref()
            .filter(|_| input.scope == MemoryScope::Project),
        content,
        source_chat_id: None,
        status: MemoryStatus::Active,
    })?;
    changed(&app);
    Ok(m)
}

#[tauri::command(async)]
pub fn update_memory(app: AppHandle, state: St<'_>, memory: Memory) -> AppResult<Memory> {
    if memory.content.trim().is_empty() {
        return Err(AppError::invalid(
            "A memory can't be empty. Delete it instead.",
        ));
    }
    let m = state.db.update_memory(&memory)?;
    changed(&app);
    Ok(m)
}

#[tauri::command(async)]
pub fn delete_memory(app: AppHandle, state: St<'_>, id: String) -> AppResult<()> {
    state.db.delete_memory(&id)?;
    changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn get_memory_suggest(state: St<'_>) -> AppResult<bool> {
    Ok(state
        .db
        .get_setting::<bool>(suggest::SETTING)?
        .unwrap_or(false))
}

#[tauri::command]
pub fn set_memory_suggest(state: St<'_>, enabled: bool) -> AppResult<()> {
    state.db.set_setting(suggest::SETTING, &enabled)
}
