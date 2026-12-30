use tauri::AppHandle;

use super::St;
use crate::error::AppResult;
use crate::planned::{self, PlannedTask};

#[tauri::command(async)]
pub fn list_planned(state: St<'_>) -> AppResult<Vec<PlannedTask>> {
    state.db.list_planned()
}

#[tauri::command(async)]
pub fn save_planned(app: AppHandle, state: St<'_>, task: PlannedTask) -> AppResult<PlannedTask> {
    planned::save(&state, &app, task)
}

#[tauri::command(async)]
pub fn delete_planned(app: AppHandle, state: St<'_>, id: String) -> AppResult<()> {
    planned::remove(&state, &app, &id)
}

#[tauri::command]
pub async fn run_planned(app: AppHandle, state: St<'_>, id: String) -> AppResult<String> {
    planned::run_now(state.inner(), &app, &id).await
}
