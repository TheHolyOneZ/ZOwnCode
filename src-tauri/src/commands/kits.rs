use super::St;
use crate::db::kits::chat_tools_key;
use crate::domain::{ChatTools, Kit};
use crate::error::{AppError, AppResult};

#[tauri::command(async)]
pub fn list_kits(state: St<'_>) -> AppResult<Vec<Kit>> {
    state.db.list_kits()
}

#[tauri::command(async)]
pub fn save_kit(state: St<'_>, kit: Kit) -> AppResult<Kit> {
    if kit.name.trim().is_empty() {
        return Err(AppError::invalid("Give the kit a name."));
    }
    let kit = state.db.save_kit(&kit)?;
    crate::mcp::changed(crate::mcp::ALL);
    Ok(kit)
}

#[tauri::command(async)]
pub fn delete_kit(state: St<'_>, id: String) -> AppResult<()> {
    state.db.delete_kit(&id)
}

#[tauri::command(async)]
pub fn project_kits(state: St<'_>, project_id: String) -> AppResult<Vec<String>> {
    state.db.project_kits(&project_id)
}

#[tauri::command]
pub fn set_project_kits(state: St<'_>, project_id: String, kit_ids: Vec<String>) -> AppResult<()> {
    state.db.set_project_kits(&project_id, &kit_ids)?;
    crate::mcp::changed(crate::mcp::ALL);
    Ok(())
}

#[tauri::command(async)]
pub fn chat_tools(state: St<'_>, chat_id: String) -> AppResult<ChatTools> {
    Ok(state
        .db
        .get_setting(&chat_tools_key(&chat_id))?
        .unwrap_or_default())
}

#[tauri::command]
pub fn set_chat_tools(state: St<'_>, chat_id: String, tools: ChatTools) -> AppResult<()> {
    state.db.set_setting(&chat_tools_key(&chat_id), &tools)?;
    crate::mcp::changed(crate::mcp::ALL);
    Ok(())
}
