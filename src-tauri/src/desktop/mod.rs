pub mod awake;
#[cfg(target_os = "linux")]
mod bus;
pub mod entries;
pub mod notify;
pub mod open;
pub mod phone;
#[cfg(target_os = "linux")]
pub mod pull;
pub mod shortcut;
pub mod speed;
pub mod tray;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use ts_rs::TS;

use crate::domain::ToolStatus;
use crate::error::AppResult;
use crate::events::AgentEvent;
use crate::state::AppState;

pub const CHANGED: &str = "desktop://changed";
pub const MAIN: &str = "main";
pub const OTHER: &str = "w-";
const GONE: &str = "window://gone";
const KEY: &str = "desktop";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum OnClose {
    Quit,
    WhileWorking,
    Always,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, rename_all = "camelCase")]
#[ts(export)]
pub struct DesktopSettings {
    pub on_close: OnClose,
    pub tray: bool,
    pub notify_waiting: bool,
    pub notify_done: bool,
    pub keep_awake: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal_shell: Option<String>,
}

impl Default for DesktopSettings {
    fn default() -> Self {
        Self {
            on_close: if cfg!(target_os = "macos") {
                OnClose::Always
            } else {
                OnClose::WhileWorking
            },
            tray: true,
            notify_waiting: true,
            notify_done: true,
            keep_awake: true,
            shortcut: None,
            terminal_shell: None,
        }
    }
}

#[derive(Default)]
pub struct Desktop {
    settings: Mutex<DesktopSettings>,
    waiting: Mutex<Vec<open::GoTo>>,
    pub shown: notify::Shown,
    pub tray: tray::Tray,
    pub shortcut: shortcut::Slot,
    pub awake: awake::Awake,
    pub phone: phone::Phone,
    pub planned: AtomicUsize,
    pub planned_awake: AtomicBool,
    later: AtomicUsize,
    told: AtomicBool,
    stepped_back: AtomicBool,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Desktop {
    pub fn settings(&self) -> DesktopSettings {
        held(&self.settings).clone()
    }

    pub fn later(&self) -> usize {
        self.later.load(Ordering::Relaxed)
    }

    pub fn set_later(&self, chats: usize) {
        self.later.store(chats, Ordering::Relaxed);
        self.awake.poke();
    }

    pub fn take_requests(&self) -> Vec<open::GoTo> {
        std::mem::take(&mut *held(&self.waiting))
    }
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn tilde(path: &str) -> String {
    let Some(home) = home().filter(|h| h.components().count() > 1) else {
        return path.to_string();
    };
    match Path::new(path).strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => path.to_string(),
    }
}

pub fn own_program() -> PathBuf {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .or_else(|| std::env::current_exe().ok())
        .unwrap_or_else(|| "zowncode".into())
}

pub fn installed() -> bool {
    let program = own_program();
    let mut parents = program.ancestors().skip(1).filter_map(Path::file_name);
    !matches!(
        (parents.next(), parents.next()),
        (Some(kind), Some(target)) if target == "target" && (kind == "debug" || kind == "release")
    )
}

#[cfg(target_os = "linux")]
fn icon_path(app: &AppHandle) -> Option<String> {
    let file = app
        .path()
        .app_cache_dir()
        .ok()?
        .join("notification-icon.png");
    let bytes: &[u8] = include_bytes!("../../icons/128x128.png");
    if std::fs::metadata(&file).map_or(0, |m| m.len()) != bytes.len() as u64 {
        std::fs::create_dir_all(file.parent()?).ok()?;
        std::fs::write(&file, bytes).ok()?;
    }
    Some(file.to_string_lossy().into_owned())
}

pub fn changed(app: &AppHandle) {
    let _ = app.emit(CHANGED, ());
}

pub fn in_front(app: &AppHandle) -> bool {
    app.webview_windows()
        .values()
        .any(|w| w.is_focused().unwrap_or(false))
}

fn others(app: &AppHandle, but: &str) -> usize {
    app.webview_windows()
        .keys()
        .filter(|l| l.starts_with(OTHER) && *l != but)
        .count()
}

pub fn others_open(app: &AppHandle) -> bool {
    if others(app, "") == 0 {
        return false;
    }
    if let Some(window) = app.get_webview_window(MAIN) {
        let _ = window.hide();
    }
    if let Some(desktop) = app.try_state::<Desktop>() {
        desktop.stepped_back.store(true, Ordering::Relaxed);
    }
    true
}

pub fn one_less(app: &AppHandle, label: &str) {
    let _ = app.emit(GONE, label);
    let Some(desktop) = app.try_state::<Desktop>() else {
        return;
    };
    let alone = others(app, label) == 0 && desktop.stepped_back.load(Ordering::Relaxed);
    if alone && !keeps_running(app) {
        app.exit(0);
    }
}

pub fn show(app: &AppHandle, token: Option<&str>) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    #[cfg(target_os = "linux")]
    if let Some(token) = token {
        use_token(app, token);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = token;
    if let Some(desktop) = app.try_state::<Desktop>() {
        desktop.stepped_back.store(false, Ordering::Relaxed);
    }
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

#[cfg(target_os = "linux")]
fn use_token(app: &AppHandle, token: &str) {
    use gtk::glib::prelude::{Cast, ObjectExt};
    use gtk::glib::translate::ToGlibPtr;

    let Ok(token) = std::ffi::CString::new(token) else {
        return;
    };
    let _ = app.run_on_main_thread(move || {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        if display.type_().name() != "GdkWaylandDisplay" {
            return;
        }
        let display: *mut gtk::gdk::ffi::GdkDisplay =
            display.upcast_ref::<gtk::gdk::Display>().to_glib_none().0;
        unsafe {
            gdk_wayland_sys::gdk_wayland_display_set_startup_notification_id(
                display.cast(),
                token.as_ptr(),
            );
        }
    });
}

fn put_away(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    if app.state::<Desktop>().tray.shown() || cfg!(target_os = "macos") {
        let _ = window.hide();
    } else {
        let _ = window.minimize();
    }
}

pub fn toggle(app: &AppHandle, token: Option<&str>) {
    if in_front(app) {
        put_away(app);
    } else {
        show(app, token);
        open::send(app, open::GoTo::Composer {});
    }
}

pub fn keeps_running(app: &AppHandle) -> bool {
    let (Some(desktop), Some(state)) =
        (app.try_state::<Desktop>(), app.try_state::<Arc<AppState>>())
    else {
        return false;
    };
    let working = state.runs.active().len() + crate::agent::native::parked();
    let later = desktop.later();
    let planned = desktop.planned.load(Ordering::Relaxed);
    let keep = match desktop.settings().on_close {
        OnClose::Quit => false,
        OnClose::WhileWorking => working + later + planned > 0,
        OnClose::Always => true,
    };
    if !keep {
        return false;
    }
    put_away(app);
    if working + later + planned > 0 && !desktop.told.swap(true, Ordering::Relaxed) {
        let chats = match (working, later) {
            (0, 0) if planned == 1 => "1 planned task is waiting for its time.".to_string(),
            (0, 0) => format!("{planned} planned tasks are waiting for their time."),
            (0, 1) => "1 chat goes on later.".to_string(),
            (0, n) => format!("{n} chats go on later."),
            (1, _) => "1 chat is still working.".to_string(),
            (n, _) => format!("{n} chats are still working."),
        };
        let how = if desktop.tray.shown() {
            "To quit, use the tray icon."
        } else {
            "The window is minimized."
        };
        notify::say(app, "ZOwnCode keeps running", &format!("{chats} {how}"));
    }
    true
}

pub fn focused(app: &AppHandle) {
    if let Some(desktop) = app.try_state::<Desktop>() {
        desktop.shown.close_all();
    }
}

pub fn watch(app: &AppHandle, event: &AgentEvent) {
    let Some(desktop) = app.try_state::<Desktop>() else {
        return;
    };
    match event {
        AgentEvent::ToolUpdated { chat_id, call, .. } => {
            if call.status == ToolStatus::PendingApproval {
                notify::wants_you(app, chat_id, call);
                phone::asks(app, chat_id, call);
            } else {
                desktop.shown.close(&call.id);
                phone::settled(app, &call.id);
            }
        }
        AgentEvent::RunStarted { chat_id, .. } | AgentEvent::RunContinued { chat_id, .. } => {
            desktop.shown.close(&notify::chat_key(chat_id));
            desktop.tray.poke();
            desktop.awake.poke();
        }
        AgentEvent::RunFinished {
            chat_id,
            error,
            later,
            ..
        } => {
            notify::finished(app, chat_id, error.as_deref());
            if later.is_none() {
                phone::done(app, chat_id, error.as_deref());
            }
            desktop.tray.poke();
            desktop.awake.poke();
        }
        AgentEvent::StatusChanged { .. } => {
            desktop.tray.poke();
            desktop.awake.poke();
        }
        AgentEvent::ChatUpdated { .. } => desktop.tray.poke(),
        _ => {}
    }
}

pub fn start(app: &AppHandle, state: &AppState) {
    let settings = match state.db.get_setting::<DesktopSettings>(KEY) {
        Ok(found) => found.unwrap_or_default(),
        Err(e) => {
            log::warn!("could not read the desktop settings: {}", e.message);
            DesktopSettings::default()
        }
    };
    let desktop = app.state::<Desktop>();
    let keys = settings.shortcut.clone();
    *held(&desktop.settings) = settings;
    if let Some(window) = app.get_webview_window(MAIN) {
        speed::match_the_display(&window);
    }
    tray::follow(app);
    awake::follow(app);
    phone::start(app, state);
    if keys.is_some() {
        shortcut::apply(app, &desktop.shortcut, keys.as_deref());
    }
    let args: Vec<String> = std::env::args().collect();
    open::handle(app, &args, &std::env::current_dir().unwrap_or_default());
    if !cfg!(debug_assertions) {
        std::thread::spawn(entries::refresh);
    }
}

#[cfg(target_os = "linux")]
fn forget_shortcut(app: &AppHandle) {
    let settings = {
        let desktop = app.state::<Desktop>();
        let mut held = held(&desktop.settings);
        held.shortcut = None;
        held.clone()
    };
    if let Err(e) = app
        .state::<std::sync::Arc<AppState>>()
        .db
        .set_setting(KEY, &settings)
    {
        log::warn!("could not save the desktop settings: {}", e.message);
    }
}

pub fn save(app: &AppHandle, state: &AppState, settings: DesktopSettings) -> AppResult<()> {
    if let Some(keys) = &settings.shortcut {
        shortcut::check(keys)?;
    }
    if let Some(shell) = &settings.terminal_shell {
        crate::terminals::known_shell(shell)?;
    }
    state.db.set_setting(KEY, &settings)?;
    let desktop = app.state::<Desktop>();
    let old = std::mem::replace(&mut *held(&desktop.settings), settings.clone());
    if old.shortcut != settings.shortcut {
        shortcut::apply(app, &desktop.shortcut, settings.shortcut.as_deref());
    }
    desktop.tray.poke();
    desktop.awake.poke();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_older_versions_still_load() {
        let s: DesktopSettings =
            serde_json::from_str(r#"{"tray":false,"somethingNew":1}"#).unwrap();
        assert!(!s.tray && s.notify_waiting && s.notify_done);
        assert_eq!(s.shortcut, None);
    }

    #[test]
    fn home_is_written_short() {
        let home = home().unwrap();
        assert_eq!(tilde(&home.to_string_lossy()), "~");
        assert_eq!(tilde("/somewhere/else"), "/somewhere/else");
        let inside = home.join("a").join("b");
        assert!(tilde(&inside.to_string_lossy()).starts_with('~'));
    }
}
