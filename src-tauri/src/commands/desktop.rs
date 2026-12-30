use serde::Serialize;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

use super::St;
use crate::desktop::entries::{self, CommandState, FolderMenuState};
use crate::desktop::open::GoTo;
use crate::desktop::phone::{self, PhoneChange, PhoneState};
use crate::desktop::shortcut::{self, ShortcutState};
use crate::desktop::{self, Desktop, DesktopSettings};
use crate::error::{AppError, AppResult};
use crate::terminals::{self, ShellChoice};

#[derive(Debug, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct DesktopState {
    pub settings: DesktopSettings,
    pub tray_shown: bool,
    pub shortcut: ShortcutState,
    pub suggested_shortcut: String,
    pub command: CommandState,
    pub folder_menu: FolderMenuState,
    pub shells: Vec<ShellChoice>,
}

fn read(app: &AppHandle) -> DesktopState {
    let desktop = app.state::<Desktop>();
    DesktopState {
        settings: desktop.settings(),
        tray_shown: desktop.tray.shown(),
        shortcut: desktop.shortcut.state(),
        suggested_shortcut: shortcut::SUGGESTED.into(),
        command: entries::command_state(),
        folder_menu: entries::folder_menu_state(),
        shells: terminals::shells(),
    }
}

#[tauri::command(async)]
pub fn desktop_state(app: AppHandle) -> DesktopState {
    read(&app)
}

#[tauri::command(async)]
pub fn save_desktop_settings(
    app: AppHandle,
    state: St<'_>,
    settings: DesktopSettings,
) -> AppResult<DesktopState> {
    desktop::save(&app, &state, settings)?;
    Ok(read(&app))
}

#[tauri::command]
pub fn set_later(app: AppHandle, chats: usize) {
    app.state::<Desktop>().set_later(chats);
}

#[tauri::command(async)]
pub fn set_terminal_command(app: AppHandle, on: bool) -> AppResult<DesktopState> {
    entries::set_command(on)?;
    Ok(read(&app))
}

#[tauri::command(async)]
pub fn set_folder_menu(app: AppHandle, on: bool) -> AppResult<DesktopState> {
    if on && entries::folder_menu_state().places.is_empty() {
        return Err(AppError::invalid(
            "None of the supported file managers is installed.",
        ));
    }
    entries::set_folder_menu(on)?;
    Ok(read(&app))
}

#[tauri::command]
pub fn take_requests(desktop: tauri::State<'_, Desktop>) -> Vec<GoTo> {
    desktop.take_requests()
}

#[tauri::command(async)]
pub fn phone_state(app: AppHandle) -> PhoneState {
    phone::read(&app)
}

#[tauri::command(async)]
pub fn change_phone(app: AppHandle, change: PhoneChange) -> AppResult<PhoneState> {
    phone::change(&app, change)
}

#[tauri::command(async)]
pub fn new_phone_code(app: AppHandle) -> AppResult<PhoneState> {
    phone::new_code(&app)
}

#[tauri::command]
pub async fn test_phone(app: AppHandle) -> AppResult<()> {
    phone::test(&app).await
}

#[tauri::command]
pub fn phone_here(app: AppHandle) {
    phone::here(&app);
}
