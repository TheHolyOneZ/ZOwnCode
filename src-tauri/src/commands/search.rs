use serde::Serialize;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::St;
use crate::domain::SearchResult;
use crate::error::AppResult;
use crate::tools::websearch::{self as search, SETTING, SearchEngine, SearchSettings, Source};

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SearchState {
    pub settings: SearchSettings,
    pub with_key: Vec<SearchEngine>,
}

#[tauri::command(async)]
pub fn search_settings(state: St<'_>) -> AppResult<SearchState> {
    Ok(SearchState {
        settings: state.db.get_setting(SETTING)?.unwrap_or_default(),
        with_key: [
            SearchEngine::Brave,
            SearchEngine::Tavily,
            SearchEngine::Exa,
            SearchEngine::Ollama,
        ]
        .into_iter()
        .filter(|e| {
            state
                .secrets
                .get(&e.secret())
                .is_some_and(|k| !k.is_empty())
        })
        .collect(),
    })
}

#[tauri::command]
pub fn save_search_settings(state: St<'_>, settings: SearchSettings) -> AppResult<()> {
    state.db.set_setting(SETTING, &settings)
}

#[tauri::command(async)]
pub fn set_search_key(state: St<'_>, engine: SearchEngine, key: Option<String>) -> AppResult<()> {
    match key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(key) => state.secrets.set(&engine.secret(), key),
        None => state.secrets.delete(&engine.secret()),
    }
}

#[tauri::command]
pub async fn test_search(
    state: St<'_>,
    engine: SearchEngine,
    url: String,
) -> AppResult<Vec<SearchResult>> {
    let source = Source::engine(&state, engine, &url)?;
    let plan =
        search::plan(&serde_json::json!({ "query": "Rust programming language", "count": 3 }))?;
    let found = search::run(&state.http, &source, &plan, None, &CancellationToken::new()).await?;
    match found.meta {
        Some(crate::domain::ToolMeta::Search { results, .. }) => Ok(results),
        _ => Ok(Vec::new()),
    }
}
