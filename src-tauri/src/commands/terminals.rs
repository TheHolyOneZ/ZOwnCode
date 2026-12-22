use std::path::PathBuf;

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager};

use super::St;
use crate::desktop::Desktop;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use crate::terminals::{Start, TerminalInfo};

fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn folder(state: &AppState, chat_id: Option<&str>, project_id: Option<&str>) -> AppResult<PathBuf> {
    let Some(id) = project_id else {
        return Ok(home());
    };
    let project = state.db.projects_at(&[id.to_string()], chat_id).pop();
    let path = PathBuf::from(
        project
            .ok_or_else(|| AppError::not_found("This project is no longer in ZOwnCode."))?
            .path,
    );
    if path.is_dir() {
        Ok(path)
    } else {
        Err(AppError::not_found("This project's folder is missing."))
    }
}

#[tauri::command]
pub fn list_terminals(state: St<'_>) -> Vec<TerminalInfo> {
    state.terminals.list()
}

#[tauri::command(async)]
pub fn open_terminal(
    app: AppHandle,
    state: St<'_>,
    chat_id: Option<String>,
    project_id: Option<String>,
    cols: u16,
    rows: u16,
) -> AppResult<TerminalInfo> {
    let cwd = folder(&state, chat_id.as_deref(), project_id.as_deref())?;
    let start = Start {
        chat: chat_id,
        command: None,
        cwd,
        by_agent: false,
        shell: app.state::<Desktop>().settings().terminal_shell,
        cols,
        rows,
    };
    Ok(state.terminals.start(&app, start)?.info())
}

#[tauri::command(async)]
pub fn rerun_terminal(
    app: AppHandle,
    state: St<'_>,
    id: String,
    cols: u16,
    rows: u16,
) -> AppResult<TerminalInfo> {
    let old = state.terminals.get(&id)?;
    if old.exit().is_none() {
        return Err(AppError::invalid("This terminal is still running."));
    }
    let start = Start {
        chat: old.chat.clone(),
        command: old.command.clone(),
        cwd: PathBuf::from(old.info().cwd),
        by_agent: old.by_agent,
        shell: app.state::<Desktop>().settings().terminal_shell,
        cols,
        rows,
    };
    let new = state.terminals.start(&app, start)?.info();
    state.terminals.close(&app, &id);
    Ok(new)
}

#[tauri::command]
pub async fn attach_terminal(
    state: St<'_>,
    id: String,
    view: u32,
    output: Channel<InvokeResponseBody>,
) -> AppResult<u64> {
    state.terminals.attach(&id, view, output)
}

#[tauri::command]
pub fn detach_terminal(state: St<'_>, id: String, view: u32, seen: u64) {
    state.terminals.detach(&id, view, seen);
}

#[tauri::command]
pub fn terminal_seen(state: St<'_>, id: String, view: u32, bytes: u64) {
    state.terminals.seen(&id, view, bytes);
}

#[tauri::command]
pub fn write_terminal(state: St<'_>, id: String, data: String) -> AppResult<()> {
    state.terminals.get(&id)?.write(data.as_bytes())
}

#[tauri::command]
pub fn resize_terminal(state: St<'_>, id: String, cols: u16, rows: u16) {
    state.terminals.resize(&id, cols, rows);
}

#[tauri::command]
pub fn stop_terminal(state: St<'_>, id: String) -> AppResult<()> {
    state.terminals.get(&id)?.stop();
    Ok(())
}

#[tauri::command]
pub fn close_terminal(app: AppHandle, state: St<'_>, id: String) {
    state.terminals.close(&app, &id);
}
