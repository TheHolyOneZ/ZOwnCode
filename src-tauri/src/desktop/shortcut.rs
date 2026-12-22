use std::sync::Mutex;

use serde::Serialize;
use tauri::AppHandle;
#[cfg(target_os = "linux")]
use tauri::Manager;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::held;
use crate::error::{AppError, AppResult};

pub const SUGGESTED: &str = if cfg!(target_os = "macos") {
    "Super+Alt+KeyZ"
} else {
    "Ctrl+Alt+KeyZ"
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ShortcutState {
    pub by_system: bool,
    pub on: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Default)]
pub struct Slot {
    state: Mutex<ShortcutState>,
    stop: Mutex<Option<CancellationToken>>,
}

impl Slot {
    pub fn state(&self) -> ShortcutState {
        ShortcutState {
            by_system: by_system(),
            ..held(&self.state).clone()
        }
    }

    fn set(&self, state: ShortcutState) {
        *held(&self.state) = state;
    }
}

fn by_system() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland"))
}

pub fn check(keys: &str) -> AppResult<()> {
    let hotkey: global_hotkey::hotkey::HotKey = keys
        .parse()
        .map_err(|_| AppError::invalid("Those keys can't be used as a shortcut."))?;
    let strong = global_hotkey::hotkey::Modifiers::SHIFT.complement();
    let function = keys
        .rsplit('+')
        .next()
        .is_some_and(|k| k.len() > 1 && k.starts_with('F') && k[1..].parse::<u8>().is_ok());
    if !function && !hotkey.mods.intersects(strong) {
        return Err(AppError::invalid(
            "Add Ctrl, Alt or the system key, so that normal typing still works.",
        ));
    }
    Ok(())
}

pub fn apply(app: &AppHandle, slot: &Slot, keys: Option<&str>) {
    if let Some(stop) = held(&slot.stop).take() {
        stop.cancel();
    }
    slot.set(ShortcutState::default());
    #[cfg(target_os = "linux")]
    if by_system() {
        if let Some(keys) = keys {
            let stop = CancellationToken::new();
            *held(&slot.stop) = Some(stop.clone());
            let (app, keys) = (app.clone(), keys.to_string());
            tauri::async_runtime::spawn(async move {
                let ended = tokio::select! {
                    r = portal::listen(&app, &keys) => r,
                    _ = stop.cancelled() => return,
                };
                if let Err(e) = ended {
                    log::warn!("global shortcut: {e}");
                    if e.is::<portal::Refused>() {
                        super::forget_shortcut(&app);
                    }
                    let slot = &app.state::<super::Desktop>().shortcut;
                    slot.set(ShortcutState {
                        problem: Some(e.to_string()),
                        ..ShortcutState::default()
                    });
                    super::changed(&app);
                }
            });
        } else {
            tauri::async_runtime::spawn(portal::close());
        }
        return;
    }
    direct::set(app, keys.map(str::to_owned));
}

mod direct {
    use std::cell::RefCell;

    use global_hotkey::hotkey::HotKey;
    use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use tauri::Manager;

    use super::*;

    thread_local! {
        static MANAGER: RefCell<Option<(GlobalHotKeyManager, Option<HotKey>)>> =
            const { RefCell::new(None) };
    }

    fn register(app: &AppHandle, keys: Option<&str>) -> Result<(), String> {
        MANAGER.with_borrow_mut(|m| {
            if m.is_none() {
                if keys.is_none() {
                    return Ok(());
                }
                let made = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
                let app = app.clone();
                GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
                    if e.state == HotKeyState::Pressed {
                        super::super::toggle(&app, None);
                    }
                }));
                *m = Some((made, None));
            }
            let Some((manager, current)) = m.as_mut() else {
                return Ok(());
            };
            if let Some(old) = current.take() {
                let _ = manager.unregister(old);
            }
            if let Some(keys) = keys {
                let hotkey: HotKey = keys.parse().map_err(|_| "unknown keys".to_string())?;
                manager.register(hotkey).map_err(|e| e.to_string())?;
                *current = Some(hotkey);
            }
            Ok(())
        })
    }

    pub fn set(app: &AppHandle, keys: Option<String>) {
        let main = app.clone();
        let done = app.run_on_main_thread(move || {
            let result = register(&main, keys.as_deref());
            let Some(desktop) = main.try_state::<super::super::Desktop>() else {
                return;
            };
            desktop.shortcut.set(ShortcutState {
                by_system: false,
                on: keys.is_some() && result.is_ok(),
                shown: None,
                problem: result.err().map(|e| {
                    log::warn!("global shortcut: {e}");
                    "Another program already uses these keys.".to_string()
                }),
            });
            super::super::changed(&main);
        });
        if let Err(e) = done {
            log::warn!("global shortcut: {e}");
        }
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use std::collections::HashMap;

    use futures_util::StreamExt;
    use tauri::Manager;
    use zbus::zvariant::DynamicType;
    use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Variant};

    use super::super::bus::signals;
    use super::*;

    const NAME: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";
    const TOGGLE: &str = "toggle";

    static SESSION: Mutex<Option<OwnedObjectPath>> = Mutex::new(None);

    type Details = HashMap<String, OwnedVariant>;
    type Bound = Vec<(String, Details)>;

    #[derive(Debug, thiserror::Error)]
    #[error("You turned the shortcut down in the system's window.")]
    pub struct Refused;

    fn token() -> String {
        format!("zowncode_{}", crate::util::new_id().replace('-', ""))
    }

    async fn request<B>(
        conn: &Connection,
        method: &str,
        token: &str,
        body: &B,
    ) -> anyhow::Result<Details>
    where
        B: Serialize + DynamicType + Sync,
    {
        let sender = conn
            .unique_name()
            .map(|n| n.trim_start_matches(':').replace('.', "_"))
            .unwrap_or_default();
        let path = format!("{PATH}/request/{sender}/{token}");
        let mut replies = signals(
            conn,
            "org.freedesktop.portal.Request",
            &path,
            Some("Response"),
        )
        .await?;
        conn.call_method(Some(NAME), PATH, Some(SHORTCUTS), method, body)
            .await
            .map_err(|e| {
                log::debug!("{method}: {e}");
                anyhow::anyhow!("Your desktop doesn't offer global shortcuts to apps.")
            })?;
        let reply = replies
            .next()
            .await
            .ok_or_else(|| anyhow::anyhow!("The desktop closed the connection."))??;
        let (code, results): (u32, Details) = reply.body().deserialize()?;
        match code {
            0 => Ok(results),
            1 => Err(Refused.into()),
            _ => anyhow::bail!("The desktop didn't accept the shortcut."),
        }
    }

    fn described(bound: &Bound) -> Option<String> {
        bound
            .iter()
            .find(|(id, _)| id == TOGGLE)
            .and_then(|(_, d)| d.get("trigger_description"))
            .and_then(|v| <&str>::try_from(v).ok())
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
    }

    fn report(app: &AppHandle, shown: Option<String>) {
        app.state::<super::super::Desktop>()
            .shortcut
            .set(ShortcutState {
                by_system: true,
                on: true,
                shown,
                problem: None,
            });
        super::super::changed(app);
    }

    pub async fn close() {
        let Some(session) = held(&SESSION).take() else {
            return;
        };
        if let Ok(conn) = super::super::bus::session().await {
            let _ = conn
                .call_method(
                    Some(NAME),
                    &session,
                    Some("org.freedesktop.portal.Session"),
                    "Close",
                    &(),
                )
                .await;
        }
    }

    pub async fn listen(app: &AppHandle, keys: &str) -> anyhow::Result<()> {
        close().await;
        let conn = super::super::bus::session().await?;
        let nothing: HashMap<&str, Variant<'_>> = HashMap::new();
        if super::super::installed() {
            let known = conn
                .call_method(
                    Some(NAME),
                    PATH,
                    Some("org.freedesktop.host.portal.Registry"),
                    "Register",
                    &("ZOwnCode", &nothing),
                )
                .await;
            if let Err(e) = known {
                log::debug!("could not name the app to the desktop portal: {e}");
            }
        }

        let (ask, name) = (token(), token());
        let options = HashMap::from([
            ("handle_token", Variant::from(ask.as_str())),
            ("session_handle_token", Variant::from(name.as_str())),
        ]);
        let made = request(&conn, "CreateSession", &ask, &(options,)).await?;
        let session = made
            .get("session_handle")
            .and_then(|v| <&str>::try_from(v).ok())
            .ok_or_else(|| anyhow::anyhow!("The desktop gave no session."))?;
        let session: OwnedObjectPath = ObjectPath::try_from(session)?.into();
        *held(&SESSION) = Some(session.clone());

        let mut pressed = signals(&conn, SHORTCUTS, PATH, Some("Activated")).await?;
        let mut moved = signals(&conn, SHORTCUTS, PATH, Some("ShortcutsChanged")).await?;
        let ask = token();
        let wanted = vec![(
            TOGGLE,
            HashMap::from([
                ("description", Variant::from("Show or hide ZOwnCode")),
                ("preferred_trigger", Variant::from(trigger(keys))),
            ]),
        )];
        let options = HashMap::from([("handle_token", Variant::from(ask.as_str()))]);
        let bound = request(
            &conn,
            "BindShortcuts",
            &ask,
            &(&session, wanted, "", options),
        )
        .await?;
        let bound: Bound = bound
            .get("shortcuts")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| v.try_into().ok())
            .unwrap_or_default();
        report(app, described(&bound));

        loop {
            tokio::select! {
                m = pressed.next() => {
                    let Some(m) = m else { return Ok(()) };
                    let (from, id, _, details): (OwnedObjectPath, String, u64, Details) =
                        m?.body().deserialize()?;
                    if from == session && id == TOGGLE {
                        let token = details
                            .get("activation_token")
                            .and_then(|v| <&str>::try_from(v).ok());
                        super::super::toggle(app, token);
                    }
                }
                m = moved.next() => {
                    let Some(m) = m else { return Ok(()) };
                    let (from, bound): (OwnedObjectPath, Bound) = m?.body().deserialize()?;
                    if from == session {
                        report(app, described(&bound));
                    }
                }
            }
        }
    }

    pub fn trigger(keys: &str) -> String {
        keys.split('+')
            .map(|k| match k {
                "Ctrl" | "Control" => "CTRL".to_string(),
                "Alt" => "ALT".into(),
                "Shift" => "SHIFT".into(),
                "Super" | "Meta" => "LOGO".into(),
                "Space" => "space".into(),
                "Enter" => "Return".into(),
                "Backquote" => "grave".into(),
                "Comma" => "comma".into(),
                "Period" => "period".into(),
                "Slash" => "slash".into(),
                "Minus" => "minus".into(),
                "Equal" => "equal".into(),
                _ => {
                    if let Some(letter) = k.strip_prefix("Key") {
                        letter.to_lowercase()
                    } else if let Some(digit) = k.strip_prefix("Digit") {
                        digit.to_string()
                    } else if let Some(arrow) = k.strip_prefix("Arrow") {
                        arrow.to_string()
                    } else {
                        k.to_string()
                    }
                }
            })
            .collect::<Vec<_>>()
            .join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_need_more_than_a_letter() {
        assert!(check(SUGGESTED).is_ok());
        assert!(check("Ctrl+Shift+Space").is_ok());
        assert!(check("F9").is_ok());
        assert!(check("KeyA").is_err());
        assert!(check("Shift+KeyA").is_err());
        assert!(check("Ctrl+Nope").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn speaks_the_desktops_key_names() {
        assert_eq!(portal::trigger("Ctrl+Alt+KeyZ"), "CTRL+ALT+z");
        assert_eq!(portal::trigger("Super+Shift+Digit1"), "LOGO+SHIFT+1");
        assert_eq!(portal::trigger("Ctrl+ArrowUp"), "CTRL+Up");
        assert_eq!(portal::trigger("Alt+Space"), "ALT+space");
    }
}
