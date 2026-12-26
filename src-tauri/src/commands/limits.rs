use super::St;
use crate::agent::failover::{self, LimitRules};
use crate::domain::ModelRef;
use crate::error::AppResult;

#[tauri::command(async)]
pub fn limit_rules(state: St<'_>) -> LimitRules {
    failover::rules(&state)
}

#[tauri::command]
pub fn set_limit_rules(state: St<'_>, rules: LimitRules) -> AppResult<LimitRules> {
    failover::set_rules(&state, rules)
}

#[tauri::command(async)]
pub fn stand_in(state: St<'_>, model: ModelRef) -> Option<ModelRef> {
    failover::stand_in(&state, &model)
}
