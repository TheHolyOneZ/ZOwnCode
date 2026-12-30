use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::image::Image;
use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tokio::sync::Notify;

use super::{Desktop, open};
use crate::domain::RunStatus;
use crate::state::AppState;

const ID: &str = "main";
const MOST: usize = 8;
const TITLE_CHARS: usize = 44;
const ICON: Image<'static> = tauri::include_image!("icons/64x64.png");
const AMBER: [u8; 3] = [0xf2, 0xb2, 0x4c];

#[derive(Default)]
pub struct Tray {
    changed: Notify,
    shown: AtomicBool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct View {
    waiting: Vec<(String, String)>,
    working: Vec<(String, String)>,
}

impl View {
    fn read(state: &AppState) -> Self {
        let mut active = state.runs.active();
        active.sort_by(|a, b| a.0.cmp(&b.0));
        let mut view = Self::default();
        for (id, status) in active {
            let title = state.db.get_chat(&id).map(|c| c.title).unwrap_or_default();
            let entry = (id, label(&title));
            if status == RunStatus::Waiting {
                view.waiting.push(entry);
            } else {
                view.working.push(entry);
            }
        }
        view
    }

    fn summary(&self) -> String {
        let chats = |n: usize, one: &str, many: &str| match n {
            1 => format!("1 chat {one}"),
            n => format!("{n} chats {many}"),
        };
        match (self.waiting.len(), self.working.len()) {
            (0, 0) => "ZOwnCode".into(),
            (0, n) => format!("ZOwnCode: {}", chats(n, "is working", "are working")),
            (n, _) => format!("ZOwnCode: {}", chats(n, "needs you", "need you")),
        }
    }
}

fn label(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if title.is_empty() { "New chat" } else { &title };
    let text = if title.chars().count() > TITLE_CHARS {
        let cut: String = title.chars().take(TITLE_CHARS).collect();
        format!("{}…", cut.trim_end())
    } else {
        title.to_string()
    };
    text.replace('&', "&&")
}

fn with_dot(icon: &Image<'_>, color: [u8; 3]) -> Image<'static> {
    let (w, h) = (icon.width(), icon.height());
    let mut rgba = icon.rgba().to_vec();
    let size = w.min(h) as f32;
    let (radius, gap) = (size * 0.2, size * 0.06);
    let (cx, cy) = (w as f32 - radius - 0.5, h as f32 - radius - 0.5);
    for y in 0..h {
        for x in 0..w {
            let away = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            let at = ((y * w + x) * 4) as usize;
            let cut = (radius + gap - away + 0.5).clamp(0.0, 1.0);
            let dot = (radius - away + 0.5).clamp(0.0, 1.0);
            let under = f32::from(rgba[at + 3]) * (1.0 - cut);
            let alpha = 255.0 * dot + under * (1.0 - dot);
            for (i, c) in color.iter().enumerate() {
                let old = f32::from(rgba[at + i]);
                rgba[at + i] = (f32::from(*c) * dot + old * (1.0 - dot)) as u8;
            }
            rgba[at + 3] = alpha as u8;
        }
    }
    Image::new_owned(rgba, w, h)
}

fn menu(app: &AppHandle, view: &View) -> tauri::Result<Menu<Wry>> {
    let mut menu = MenuBuilder::new(app)
        .text("open", "Open ZOwnCode")
        .text("new", "New chat")
        .separator();
    let mut left = MOST;
    for (heading, entries) in [("Needs you", &view.waiting), ("Working", &view.working)] {
        if entries.is_empty() || left == 0 {
            continue;
        }
        let heading = MenuItemBuilder::new(heading).enabled(false).build(app)?;
        menu = menu.item(&heading);
        for (id, title) in entries.iter().take(left) {
            menu = menu.text(format!("chat:{id}"), title);
        }
        left = left.saturating_sub(entries.len());
    }
    if view == &View::default() {
        let idle = MenuItemBuilder::new("Nothing running")
            .enabled(false)
            .build(app)?;
        menu = menu.item(&idle);
    }
    let quit = match view.waiting.len() + view.working.len() {
        0 => "Quit ZOwnCode".to_string(),
        1 => "Quit and stop 1 chat".to_string(),
        n => format!("Quit and stop {n} chats"),
    };
    menu.separator()
        .text("settings", "Settings")
        .text("quit", quit)
        .build()
}

fn picked(app: &AppHandle, id: &str) {
    let to = match id {
        "open" => None,
        "new" => Some(open::GoTo::NewChat { text: None }),
        "settings" => Some(open::GoTo::Settings {}),
        "quit" => return app.exit(0),
        _ => match id.strip_prefix("chat:") {
            Some(chat) => Some(open::GoTo::Chat {
                chat_id: chat.to_string(),
            }),
            None => return,
        },
    };
    if let Some(to) = to {
        open::send(app, to);
    }
    super::show(app, None);
}

fn build(app: &AppHandle, view: &View) -> tauri::Result<()> {
    TrayIconBuilder::with_id(ID)
        .icon(ICON)
        .title("ZOwnCode")
        .tooltip(view.summary())
        .menu(&menu(app, view)?)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| picked(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && !cfg!(target_os = "macos")
            {
                super::show(tray.app_handle(), None);
            }
        })
        .build(app)?;
    Ok(())
}

fn update(app: &AppHandle, view: &View) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id(ID) {
        tray.set_menu(Some(menu(app, view)?))?;
        tray.set_tooltip(Some(view.summary()))?;
        tray.set_icon(Some(if view.waiting.is_empty() {
            ICON
        } else {
            with_dot(&ICON, AMBER)
        }))?;
    }
    if let Some(window) = app.get_webview_window(super::MAIN) {
        let count = view.waiting.len() as i64;
        let _ = window.set_badge_count((count > 0).then_some(count));
    }
    Ok(())
}

impl Tray {
    pub fn poke(&self) {
        self.changed.notify_one();
    }

    pub fn shown(&self) -> bool {
        self.shown.load(Ordering::Relaxed)
    }
}

pub fn follow(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let desktop = app.state::<Desktop>();
        let state = app.state::<Arc<AppState>>().inner().clone();
        let mut last = View::default();
        let mut tried = false;
        loop {
            let wanted = desktop.settings().tray;
            if !wanted {
                tried = false;
            }
            if wanted && !desktop.tray.shown() && !tried {
                tried = true;
                match here(&app, &last).await {
                    Ok(there) => desktop.tray.shown.store(there, Ordering::Relaxed),
                    Err(e) => log::warn!("no tray icon: {e}"),
                }
                super::changed(&app);
            } else if !wanted && desktop.tray.shown() {
                desktop.tray.shown.store(false, Ordering::Relaxed);
                drop(app.remove_tray_by_id(ID));
                super::changed(&app);
            }
            desktop.tray.changed.notified().await;
            tokio::time::sleep(Duration::from_millis(150)).await;
            let view = View::read(&state);
            if view != last {
                if let Err(e) = update(&app, &view) {
                    log::warn!("could not update the tray icon: {e}");
                }
                last = view;
            }
        }
    });
}

async fn here(app: &AppHandle, view: &View) -> tauri::Result<bool> {
    #[cfg(target_os = "linux")]
    if !super::bus::has_tray().await {
        log::info!("this desktop has no tray");
        return Ok(false);
    }
    build(app, view)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_matters_most() {
        let entry = |n: &str| (n.to_string(), n.to_string());
        let mut view = View::default();
        assert_eq!(view.summary(), "ZOwnCode");
        view.working = vec![entry("a"), entry("b")];
        assert_eq!(view.summary(), "ZOwnCode: 2 chats are working");
        view.waiting = vec![entry("c")];
        assert_eq!(view.summary(), "ZOwnCode: 1 chat needs you");
    }

    #[test]
    fn titles_fit_a_menu() {
        assert_eq!(label("  a\n b "), "a b");
        assert_eq!(label(""), "New chat");
        assert_eq!(label("R&D"), "R&&D");
        assert_eq!(label(&"x".repeat(80)).chars().count(), TITLE_CHARS + 1);
    }

    #[test]
    fn the_dot_sits_in_the_corner() {
        let plain = Image::new_owned(vec![10; 32 * 32 * 4], 32, 32);
        let dotted = with_dot(&plain, AMBER);
        let px = |x: usize, y: usize| dotted.rgba()[(y * 32 + x) * 4..][..4].to_vec();
        assert_eq!(px(2, 2), [10, 10, 10, 10]);
        assert_eq!(px(25, 25), [AMBER[0], AMBER[1], AMBER[2], 255]);
        assert_eq!(px(18, 25)[3], 0);
    }
}
