use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use super::St;
use crate::domain::{Chat, ModelInfo, ModelRef, Project, ProviderInfo};
use crate::error::AppResult;

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,
}

#[tauri::command]
pub fn app_info(app: AppHandle) -> AppResult<AppInfo> {
    let data_dir = app.path().app_data_dir()?;
    Ok(AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        data_dir: data_dir.to_string_lossy().into_owned(),
    })
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub projects: Vec<Project>,
    pub chats: Vec<Chat>,
    pub providers: Vec<ProviderInfo>,
    pub models: Vec<ModelInfo>,
    pub default_model: Option<ModelRef>,
}

#[tauri::command(async)]
pub fn bootstrap(state: St<'_>) -> AppResult<Bootstrap> {
    let mut chats = state.db.list_chats()?;
    for c in &mut chats {
        c.status = state.runs.status(&c.id);
    }
    Ok(Bootstrap {
        projects: state.db.list_projects()?,
        chats,
        providers: super::providers::provider_infos(&state)?,
        models: state.db.list_models()?,
        default_model: state.db.get_setting("default_model")?,
    })
}

#[tauri::command]
pub fn set_default_model(state: St<'_>, model: ModelRef) -> AppResult<()> {
    state.db.set_setting("default_model", &model)
}
