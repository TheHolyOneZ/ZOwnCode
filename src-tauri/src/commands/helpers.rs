use super::St;
use crate::agent::helpers::SETTING;
use crate::domain::ModelRef;
use crate::error::AppResult;

#[tauri::command(async)]
pub fn helper_model(state: St<'_>) -> AppResult<Option<ModelRef>> {
    Ok(state.db.get_setting::<Option<ModelRef>>(SETTING)?.flatten())
}

#[tauri::command]
pub fn set_helper_model(state: St<'_>, model: Option<ModelRef>) -> AppResult<()> {
    state.db.set_setting(SETTING, &model)
}
