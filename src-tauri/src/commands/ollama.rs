use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

use super::St;
use crate::db::providers::ProviderRow;
use crate::domain::ProviderKind;
use crate::error::{AppError, AppResult};
use crate::providers::ProviderConfig;
use crate::providers::ollama::{self, LocalModel, RunningModel};

pub const OLLAMA_ID: &str = "ollama";

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct OllamaStatus {
    pub running: bool,
    pub version: Option<String>,
    pub base_url: String,
    pub models: Vec<LocalModel>,
    pub loaded: Vec<RunningModel>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PullProgress {
    pub model: String,
    pub status: String,
    pub completed: u64,
    pub total: u64,
    pub done: bool,
    #[ts(optional)]
    pub error: Option<String>,
}

fn config(state: &crate::state::AppState) -> ProviderConfig {
    state.provider_config(OLLAMA_ID).unwrap_or(ProviderConfig {
        id: OLLAMA_ID.into(),
        kind: ProviderKind::Ollama,
        base_url: ProviderKind::Ollama.default_base_url().into(),
        api_key: None,
        headers: Vec::new(),
    })
}

pub fn ensure_provider(state: &crate::state::AppState) -> AppResult<()> {
    if state.db.get_provider(OLLAMA_ID).is_err() {
        state.db.upsert_provider(&ProviderRow {
            id: OLLAMA_ID.into(),
            kind: ProviderKind::Ollama,
            name: "Ollama".into(),
            base_url: ProviderKind::Ollama.default_base_url().into(),
            headers: Vec::new(),
            enabled: true,
        })?;
    }
    Ok(())
}

#[tauri::command]
pub async fn ollama_status(state: St<'_>) -> AppResult<OllamaStatus> {
    let cfg = config(&state);
    let version = ollama::version(&state.http, &cfg).await;
    let running = version.is_some();
    let (models, loaded) = if running {
        let models = ollama::local_models(&state.http, &cfg)
            .await
            .unwrap_or_default();
        let loaded = ollama::running(&state.http, &cfg).await.unwrap_or_default();
        if let Ok(infos) = crate::providers::list_models(&state.http, &cfg).await {
            let _ = state.db.replace_models(OLLAMA_ID, &infos);
        }
        (models, loaded)
    } else {
        (Vec::new(), Vec::new())
    };
    Ok(OllamaStatus {
        running,
        version,
        base_url: cfg.base_url,
        models,
        loaded,
    })
}

#[tauri::command]
pub async fn ollama_start(state: St<'_>) -> AppResult<bool> {
    let cfg = config(&state);
    if ollama::version(&state.http, &cfg).await.is_some() {
        return Ok(true);
    }
    let mut cmd = std::process::Command::new("ollama");
    if let Some(path) = crate::shellenv::path() {
        cmd.env("PATH", path);
    }
    cmd.arg("serve")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().map_err(|_| {
        AppError::not_found("Ollama isn't installed. Get it from ollama.com, then try again.")
    })?;
    for _ in 0..20 {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        if ollama::version(&state.http, &cfg).await.is_some() {
            return Ok(true);
        }
    }
    Err(AppError::provider("Ollama didn't start in time."))
}

#[tauri::command]
pub async fn ollama_pull(app: AppHandle, state: St<'_>, model: String) -> AppResult<()> {
    let cfg = config(&state);
    let http = state.http.clone();
    let name = model.trim().to_string();
    let mut last_emit = std::time::Instant::now() - std::time::Duration::from_secs(1);
    let result = ollama::pull(&http, &cfg, &name, |status, completed, total| {
        if last_emit.elapsed().as_millis() > 120 || total == completed {
            last_emit = std::time::Instant::now();
            let _ = app.emit(
                "ollama://pull",
                PullProgress {
                    model: name.clone(),
                    status: status.into(),
                    completed,
                    total,
                    done: false,
                    error: None,
                },
            );
        }
    })
    .await;
    let _ = app.emit(
        "ollama://pull",
        PullProgress {
            model: name.clone(),
            status: if result.is_ok() {
                "success".into()
            } else {
                "error".into()
            },
            completed: 0,
            total: 0,
            done: true,
            error: result.as_ref().err().map(|e| e.message.clone()),
        },
    );
    result?;
    if let Ok(infos) = crate::providers::list_models(&http, &cfg).await {
        let _ = state.db.replace_models(OLLAMA_ID, &infos);
    }
    Ok(())
}

#[tauri::command]
pub async fn ollama_delete(state: St<'_>, model: String) -> AppResult<()> {
    let cfg = config(&state);
    ollama::delete(&state.http, &cfg, &model).await?;
    if let Ok(infos) = crate::providers::list_models(&state.http, &cfg).await {
        let _ = state.db.replace_models(OLLAMA_ID, &infos);
    }
    Ok(())
}
