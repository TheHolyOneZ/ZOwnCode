use std::path::{Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::error::AppResult;
use crate::preview::{PREVIEWS, needs_a_build};

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub port: u16,
    pub origin: String,
    pub page: String,
    pub root: String,
    pub needs_build: bool,
}

#[tauri::command]
pub async fn open_preview(path: String, folder: Option<String>) -> AppResult<Preview> {
    let file = PathBuf::from(path);
    let o = PREVIEWS
        .open(&file, folder.as_deref().map(Path::new))
        .await?;
    let text = tokio::fs::read_to_string(&file).await.unwrap_or_default();
    Ok(Preview {
        port: o.port,
        origin: format!("http://127.0.0.1:{}", o.port),
        page: o.page,
        root: o.root.to_string_lossy().into_owned(),
        needs_build: needs_a_build(&text),
    })
}

#[tauri::command]
pub fn close_preview(port: u16) {
    PREVIEWS.close(port);
}

#[tauri::command(async)]
pub fn preview_typed(path: String, text: Option<String>) {
    PREVIEWS.typed(Path::new(&path), text);
}
