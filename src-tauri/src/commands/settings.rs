use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;
use ts_rs::TS;

use super::St;
use crate::domain::Chat;
use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRule {
    pub id: String,
    pub tool: String,
    pub pattern: String,
    #[ts(optional)]
    pub project_id: Option<String>,
    #[ts(optional)]
    pub project_name: Option<String>,
}

#[tauri::command(async)]
pub fn list_approval_rules(state: St<'_>) -> AppResult<Vec<ApprovalRule>> {
    state.db.list_approval_rules()
}

#[tauri::command(async)]
pub fn delete_approval_rule(state: St<'_>, id: String) -> AppResult<()> {
    state.db.delete_approval_rule(&id)
}

#[tauri::command(async)]
pub fn list_archived_chats(state: St<'_>) -> AppResult<Vec<Chat>> {
    state.db.list_archived_chats()
}

#[tauri::command(async)]
pub fn unarchive_chat(state: St<'_>, id: String) -> AppResult<Chat> {
    state.db.unarchive_chat(&id)?;
    state.db.get_chat(&id)
}

#[tauri::command]
pub fn data_dir(state: St<'_>) -> String {
    state.data_dir.to_string_lossy().into_owned()
}

#[tauri::command(async)]
pub fn open_data_dir(app: AppHandle, state: St<'_>) -> AppResult<()> {
    app.opener()
        .open_path(state.data_dir.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::internal(format!("Couldn't open the folder: {e}")))
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub chat_id: String,
    pub chat_title: String,
    pub message_id: String,
    pub snippet: String,
    pub created_at: i64,
}

#[tauri::command(async)]
pub fn search_messages(state: St<'_>, query: String) -> AppResult<Vec<SearchHit>> {
    let q = query.trim().to_lowercase();
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    state.db.search_message_text(&q, 20)
}

pub fn snippet_around(text: &str, lower_query: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let at = lower.find(lower_query)?;
    let char_at = lower[..at].chars().count();
    let chars: Vec<char> = text.chars().collect();
    let start = char_at.saturating_sub(60);
    let end = (char_at + lower_query.chars().count() + 100).min(chars.len());
    let mut s: String = chars[start..end]
        .iter()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if start > 0 {
        s = format!("…{s}");
    }
    if end < chars.len() {
        s.push('…');
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippets_center_on_the_match() {
        let text = format!("{} needle here {}", "a ".repeat(80), "b ".repeat(80));
        let s = snippet_around(&text, "needle").unwrap();
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("needle here"));
        assert_eq!(
            snippet_around("Hello Wörld", "wörld").unwrap(),
            "Hello Wörld"
        );
        assert!(snippet_around("nothing", "zzz").is_none());
    }
}
