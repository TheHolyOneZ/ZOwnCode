use serde::Deserialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use ts_rs::TS;

use crate::desktop;
use crate::error::{AppError, AppResult};

const MOST: usize = 24;

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewWindow {
    #[ts(type = "unknown")]
    pub spec: Value,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub least_width: f64,
    pub least_height: f64,
    #[ts(optional)]
    pub x: Option<f64>,
    #[ts(optional)]
    pub y: Option<f64>,
}

fn trouble(e: impl std::fmt::Display) -> AppError {
    AppError::internal(format!("The window couldn't be opened: {e}"))
}

#[tauri::command]
pub async fn open_window(app: AppHandle, window: NewWindow) -> AppResult<String> {
    if app.webview_windows().len() >= MOST {
        return Err(AppError::invalid(
            "There are very many windows open already. Close some first.",
        ));
    }
    let label = format!("{}{}", desktop::OTHER, crate::util::new_id());
    let mut spec = window.spec;
    spec["id"] = Value::String(label.clone());
    let script = format!(
        "Object.defineProperty(window, '__zown', {{ value: Object.freeze({}) }});",
        serde_json::to_string(&spec)?.replace('<', "\\u003c")
    );
    let mut build = WebviewWindowBuilder::new(&app, &label, WebviewUrl::default())
        .title(window.title)
        .inner_size(window.width, window.height)
        .min_inner_size(window.least_width, window.least_height)
        .initialization_script(script);
    #[cfg(not(target_os = "macos"))]
    {
        build = build.decorations(false).transparent(true).shadow(false);
    }
    #[cfg(target_os = "macos")]
    {
        build = build
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(tauri::LogicalPosition::new(14.0, 20.0));
    }
    build = match (window.x, window.y) {
        (Some(x), Some(y)) => build.position(x, y),
        _ => build.center(),
    };
    let made = build.build().map_err(trouble)?;
    desktop::speed::match_the_display(&made);
    let _ = made.set_focus();
    Ok(label)
}

#[tauri::command]
pub fn focus_window(app: AppHandle, label: String) -> bool {
    let Some(window) = app.get_webview_window(&label) else {
        return false;
    };
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    true
}

#[tauri::command]
pub fn close_window(window: WebviewWindow) -> AppResult<()> {
    window.destroy().map_err(trouble)
}

#[tauri::command]
pub fn set_window_title(window: WebviewWindow, title: String) {
    let _ = window.set_title(&title);
}
