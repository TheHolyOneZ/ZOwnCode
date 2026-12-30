use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::Serialize;
use ts_rs::TS;

use super::St;
use crate::error::AppResult;
use crate::preview::{PREVIEWS, needs_a_build};
use crate::relay::RELAYS;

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
    RELAYS.close(port);
}

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Visited {
    pub port: u16,
    pub origin: String,
    pub base: String,
    pub page: String,
}

#[tauri::command]
pub async fn visit_page(address: String) -> AppResult<Visited> {
    let v = RELAYS.visit(&address).await?;
    Ok(Visited {
        port: v.port,
        origin: v.origin,
        base: v.base,
        page: v.page,
    })
}

#[tauri::command(async)]
pub fn preview_typed(path: String, text: Option<String>) {
    PREVIEWS.typed(Path::new(&path), text);
}

const USUAL_PORTS: [u16; 14] = [
    5173, 3000, 4321, 8080, 4200, 5174, 3001, 8000, 5500, 1234, 4173, 8081, 9000, 5000,
];
const ANSWERS_IN: Duration = Duration::from_millis(900);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct RunningPage {
    pub address: String,
    pub title: String,
    pub yours: bool,
}

fn title_of(page: &str) -> String {
    static TITLE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("a valid pattern"));
    TITLE
        .captures(page)
        .map(|c| c[1].split_whitespace().collect::<Vec<_>>().join(" "))
        .map(|t| t.chars().take(80).collect())
        .unwrap_or_default()
}

async fn answers(client: reqwest::Client, port: u16, yours: bool) -> Option<RunningPage> {
    let address = format!("http://localhost:{port}/");
    let reply = client
        .get(&address)
        .header("accept", "text/html")
        .send()
        .await
        .ok()?;
    let html = reply
        .headers()
        .get("content-type")?
        .to_str()
        .ok()?
        .starts_with("text/html");
    if !html || reply.content_length().is_some_and(|n| n > 2_000_000) {
        return None;
    }
    let text = reply.text().await.unwrap_or_default();
    Some(RunningPage {
        address,
        title: title_of(&text),
        yours,
    })
}

#[tauri::command]
pub async fn running_pages(state: St<'_>) -> AppResult<Vec<RunningPage>> {
    let mut ports: Vec<(u16, bool)> = state
        .terminals
        .ports_shown()
        .into_iter()
        .map(|p| (p, true))
        .collect();
    for port in USUAL_PORTS {
        if !ports.iter().any(|(p, _)| *p == port) {
            ports.push((port, false));
        }
    }
    let client = reqwest::Client::builder()
        .timeout(ANSWERS_IN)
        .no_proxy()
        .build()
        .map_err(|e| crate::error::AppError::internal(e.to_string()))?;
    let asked = ports
        .into_iter()
        .filter(|(p, _)| !RELAYS.owns(*p) && !PREVIEWS.owns(*p))
        .map(|(port, yours)| answers(client.clone(), port, yours));
    Ok(futures_util::future::join_all(asked)
        .await
        .into_iter()
        .flatten()
        .collect())
}
