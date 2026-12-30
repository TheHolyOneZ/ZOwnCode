use std::sync::Arc;
use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager};
use tokio::sync::Notify;

use super::Desktop;
use crate::domain::RunStatus;
use crate::state::AppState;

const WHY: &str = "An agent is working";

#[derive(Default)]
pub struct Awake {
    changed: Notify,
}

impl Awake {
    pub fn poke(&self) {
        self.changed.notify_one();
    }
}

fn wanted(app: &AppHandle) -> bool {
    let desktop = app.state::<Desktop>();
    if !desktop.settings().keep_awake {
        return false;
    }
    desktop.later() > 0
        || desktop.planned_awake.load(Ordering::Relaxed)
        || app
            .state::<Arc<AppState>>()
            .runs
            .active()
            .iter()
            .any(|(_, s)| *s == RunStatus::Running)
}

pub fn follow(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut hold: Option<Hold> = None;
        loop {
            let want = wanted(&app);
            if want && hold.is_none() {
                hold = Hold::take().await;
                if hold.is_none() {
                    log::info!("this system can't be kept awake");
                    return;
                }
            } else if !want && let Some(h) = hold.take() {
                h.release().await;
            }
            app.state::<Desktop>().awake.changed.notified().await;
        }
    });
}

#[cfg(target_os = "linux")]
enum Hold {
    Session {
        service: &'static Service,
        cookie: u32,
    },
    Login {
        _until_dropped: zbus::OwnedFd,
    },
}

#[cfg(target_os = "linux")]
struct Service {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
    release: &'static str,
}

#[cfg(target_os = "linux")]
static POWER: Service = Service {
    name: "org.freedesktop.PowerManagement",
    path: "/org/freedesktop/PowerManagement/Inhibit",
    interface: "org.freedesktop.PowerManagement.Inhibit",
    release: "UnInhibit",
};

#[cfg(target_os = "linux")]
static GNOME: Service = Service {
    name: "org.gnome.SessionManager",
    path: "/org/gnome/SessionManager",
    interface: "org.gnome.SessionManager",
    release: "Uninhibit",
};

#[cfg(target_os = "linux")]
impl Hold {
    async fn take() -> Option<Self> {
        if let Ok(conn) = super::bus::session().await {
            let asked = conn
                .call_method(
                    Some(POWER.name),
                    POWER.path,
                    Some(POWER.interface),
                    "Inhibit",
                    &("ZOwnCode", WHY),
                )
                .await;
            if let Ok(cookie) = asked.and_then(|r| r.body().deserialize::<u32>()) {
                return Some(Self::Session {
                    service: &POWER,
                    cookie,
                });
            }
            let asked = conn
                .call_method(
                    Some(GNOME.name),
                    GNOME.path,
                    Some(GNOME.interface),
                    "Inhibit",
                    &("ZOwnCode", 0u32, WHY, 4u32),
                )
                .await;
            if let Ok(cookie) = asked.and_then(|r| r.body().deserialize::<u32>()) {
                return Some(Self::Session {
                    service: &GNOME,
                    cookie,
                });
            }
        }
        let conn = zbus::Connection::system().await.ok()?;
        let reply = conn
            .call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "Inhibit",
                &("idle", "ZOwnCode", WHY, "block"),
            )
            .await
            .ok()?;
        let fd = reply.body().deserialize::<zbus::OwnedFd>().ok()?;
        Some(Self::Login { _until_dropped: fd })
    }

    async fn release(self) {
        let Self::Session { service, cookie } = self else {
            return;
        };
        if let Ok(conn) = super::bus::session().await {
            let _ = conn
                .call_method(
                    Some(service.name),
                    service.path,
                    Some(service.interface),
                    service.release,
                    &(cookie,),
                )
                .await;
        }
    }
}

#[cfg(target_os = "macos")]
struct Hold(tokio::process::Child);

#[cfg(target_os = "macos")]
impl Hold {
    async fn take() -> Option<Self> {
        log::debug!("{WHY}");
        tokio::process::Command::new("/usr/bin/caffeinate")
            .args(["-i", "-w", &std::process::id().to_string()])
            .kill_on_drop(true)
            .spawn()
            .ok()
            .map(Self)
    }

    async fn release(mut self) {
        let _ = self.0.kill().await;
    }
}

#[cfg(windows)]
struct Hold(std::sync::mpsc::Sender<()>);

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
}

#[cfg(windows)]
impl Hold {
    async fn take() -> Option<Self> {
        const CONTINUOUS: u32 = 0x8000_0000;
        const SYSTEM_REQUIRED: u32 = 0x0000_0001;
        log::debug!("{WHY}");
        let (done, wait) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            unsafe { SetThreadExecutionState(CONTINUOUS | SYSTEM_REQUIRED) };
            let _ = wait.recv();
            unsafe { SetThreadExecutionState(CONTINUOUS) };
        });
        Some(Self(done))
    }

    async fn release(self) {
        let _ = self.0.send(());
    }
}
