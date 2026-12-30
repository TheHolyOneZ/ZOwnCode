use serde::Serialize;
use ts_rs::TS;

use super::St;
use crate::error::AppResult;
use crate::tools::safebox::{self, SafeBoxSettings};

pub const SETTING: &str = "check_code";
pub const DECLINED: &str = "check_code_declined";
pub const RULE: &str = "check_code";

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct CheckSettings {
    pub enabled: bool,
    pub allowed: Vec<String>,
    pub declined: Vec<String>,
}

#[tauri::command(async)]
pub fn code_checks(state: St<'_>) -> AppResult<CheckSettings> {
    Ok(CheckSettings {
        enabled: state.db.get_setting(SETTING)?.unwrap_or(true),
        allowed: state
            .db
            .list_approval_rules()?
            .into_iter()
            .filter(|r| r.tool == RULE)
            .filter_map(|r| r.project_id)
            .collect(),
        declined: state.db.get_setting(DECLINED)?.unwrap_or_default(),
    })
}

#[tauri::command(async)]
pub fn set_code_checks(state: St<'_>, enabled: bool) -> AppResult<()> {
    state.db.set_setting(SETTING, &enabled)?;
    if enabled {
        state.db.set_setting(DECLINED, &Vec::<String>::new())?;
        state.lsp.forget_offers();
    } else {
        state.lsp.stop(None);
    }
    Ok(())
}

#[tauri::command(async)]
pub fn allow_code_checks(state: St<'_>, project_id: String, allow: bool) -> AppResult<()> {
    let project = state.db.get_project(&project_id)?;
    let mut declined: Vec<String> = state.db.get_setting(DECLINED)?.unwrap_or_default();
    declined.retain(|p| *p != project.id);
    if allow {
        let ids = std::slice::from_ref(&project.id);
        if state.db.approval_prefixes(ids, RULE)?.is_empty() {
            state
                .db
                .add_approval_rule(Some(&project.id), RULE, &project.name)?;
        }
    } else {
        declined.push(project.id);
    }
    state.db.set_setting(DECLINED, &declined)
}

#[derive(Debug, Clone, serde::Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SafeBoxState {
    pub possible: bool,
    pub settings: SafeBoxSettings,
}

#[tauri::command(async)]
pub fn safe_box(state: St<'_>) -> SafeBoxState {
    SafeBoxState {
        possible: safebox::supported(),
        settings: safebox::settings(&state.db),
    }
}

#[tauri::command(async)]
pub fn set_safe_box(state: St<'_>, settings: SafeBoxSettings) -> AppResult<()> {
    safebox::save(&state.db, &settings)
}
