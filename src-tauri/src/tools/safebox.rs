use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::db::Db;
use crate::domain::{ApprovalMode, Chat};
use crate::error::AppResult;
use crate::state::AppState;

const KEY: &str = "safebox";

const CACHES: [&str; 22] = [
    ".cache",
    ".npm",
    ".yarn",
    ".bun/install",
    ".deno",
    ".cargo/registry",
    ".cargo/git",
    ".cargo/.package-cache",
    ".cargo/.package-cache-mutate",
    ".cargo/.global-cache",
    ".rustup/tmp",
    ".local/share/pnpm",
    ".local/state",
    ".gradle",
    ".m2",
    ".nuget",
    ".pub-cache",
    ".composer",
    ".conda/pkgs",
    "go/pkg",
    "Library/Caches",
    "Library/pnpm",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct SafeBoxSettings {
    pub on: bool,
    pub folders: Vec<String>,
}

pub fn settings(db: &Db) -> SafeBoxSettings {
    db.get_setting(KEY).ok().flatten().unwrap_or_default()
}

pub fn save(db: &Db, s: &SafeBoxSettings) -> AppResult<()> {
    db.set_setting(KEY, s)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafeBox {
    write: Vec<PathBuf>,
}

fn home() -> Option<PathBuf> {
    crate::providers::claude_code::home()
}

fn git_folder(root: &Path) -> Option<PathBuf> {
    let at = root
        .ancestors()
        .map(|p| p.join(".git"))
        .find(|p| p.exists())?;
    if at.is_dir() {
        return Some(at);
    }
    let text = std::fs::read_to_string(&at).ok()?;
    let told = PathBuf::from(text.strip_prefix("gitdir:")?.trim());
    let full = if told.is_absolute() {
        told
    } else {
        at.parent()?.join(told)
    };
    let full = dunce::canonicalize(full).ok()?;
    let main = full
        .ancestors()
        .find(|p| p.file_name().is_some_and(|n| n == ".git"));
    Some(main.unwrap_or(&full).to_path_buf())
}

impl SafeBox {
    pub fn new(roots: &[PathBuf], more: &[PathBuf]) -> Self {
        let mut write: Vec<PathBuf> = Vec::new();
        let mut add = |p: PathBuf| {
            if let Ok(p) = dunce::canonicalize(p)
                && !write.contains(&p)
            {
                write.push(p);
            }
        };
        for r in roots {
            add(r.clone());
            if let Some(git) = git_folder(r) {
                add(git);
            }
        }
        more.iter().cloned().for_each(&mut add);
        add(std::env::temp_dir());
        for p in ["/tmp", "/var/tmp", "/dev", "/private/var/folders"] {
            add(p.into());
        }
        if let Some(h) = home() {
            CACHES.iter().for_each(|c| add(h.join(c)));
        }
        Self { write }
    }

    pub fn also(mut self, more: impl IntoIterator<Item = PathBuf>) -> Self {
        for p in more {
            if let Ok(p) = dunce::canonicalize(p)
                && !self.write.contains(&p)
            {
                self.write.push(p);
            }
        }
        self
    }

    pub fn note() -> &'static str {
        "The user keeps this chat inside its project. Commands can read everywhere, but they can only write in the project, in temporary folders and in the usual caches. Writing anywhere else fails with \"Permission denied\", and sudo doesn't work. Don't try to get around it. If the task really needs another folder, say which one: the user can allow it under Settings > Behavior."
    }

    pub fn explain(output: &str) -> Option<&'static str> {
        [
            "Permission denied",
            "permission denied",
            "EACCES",
            "Operation not permitted",
            "no new privileges",
        ]
        .iter()
        .any(|w| output.contains(w))
        .then_some(
            "\n(This chat is kept inside its project, so writing elsewhere isn't possible. If it's really needed, tell the user which folder to allow under Settings > Behavior.)",
        )
    }
}

pub fn for_chat(state: &AppState, chat: &Chat) -> Option<Arc<SafeBox>> {
    if chat.approval_mode != ApprovalMode::FullAuto || !supported() {
        return None;
    }
    let s = settings(&state.db);
    if !s.on {
        return None;
    }
    let roots: Vec<PathBuf> = state
        .db
        .projects_for(chat)
        .into_iter()
        .map(|p| p.path.into())
        .collect();
    let more: Vec<PathBuf> = s.folders.iter().map(PathBuf::from).collect();
    Some(Arc::new(SafeBox::new(&roots, &more)))
}

#[cfg(target_os = "linux")]
mod system {
    use std::io;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use super::SafeBox;

    const CREATE: libc::c_long = 444;
    const ADD: libc::c_long = 445;
    const RESTRICT: libc::c_long = 446;
    const VERSION: u32 = 1;
    const BELOW: libc::c_int = 1;
    const WRITE_FILE: u64 = 1 << 1;
    const TRUNCATE: u64 = 1 << 14;
    const CHANGES: u64 = 0b1_1111_1111_0010 | WRITE_FILE;
    const REFER: u64 = 1 << 13;

    #[repr(C)]
    struct Rules {
        access: u64,
    }

    #[repr(C, packed)]
    struct Place {
        access: u64,
        folder: i32,
    }

    fn version() -> i64 {
        unsafe { libc::syscall(CREATE, std::ptr::null::<Rules>(), 0_usize, VERSION) }
    }

    pub fn supported() -> bool {
        version() >= 1
    }

    fn known(version: i64) -> u64 {
        let mut all = CHANGES;
        if version >= 2 {
            all |= REFER;
        }
        if version >= 3 {
            all |= TRUNCATE;
        }
        all
    }

    fn open(path: &Path) -> io::Result<OwnedFd> {
        let name = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        let fd = unsafe { libc::open(name.as_ptr(), libc::O_PATH | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }

    pub fn rules(b: &SafeBox) -> io::Result<OwnedFd> {
        let all = known(version());
        let r = Rules { access: all };
        let fd = unsafe { libc::syscall(CREATE, &raw const r, size_of::<Rules>(), 0_u32) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let rules = unsafe { OwnedFd::from_raw_fd(fd as i32) };
        for path in &b.write {
            let Ok(folder) = open(path) else { continue };
            let access = if path.is_dir() {
                all
            } else {
                all & (WRITE_FILE | TRUNCATE)
            };
            let place = Place {
                access,
                folder: folder.as_raw_fd(),
            };
            let done =
                unsafe { libc::syscall(ADD, rules.as_raw_fd(), BELOW, &raw const place, 0_u32) };
            if done != 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(rules)
    }

    pub fn enter(rules: &OwnedFd) -> io::Result<()> {
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                || libc::syscall(RESTRICT, rules.as_raw_fd(), 0_u32) != 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use system::supported;

#[cfg(target_os = "macos")]
const SEATBELT: &str = "/usr/bin/sandbox-exec";

#[cfg(target_os = "macos")]
pub fn supported() -> bool {
    Path::new(SEATBELT).is_file()
}

#[cfg(windows)]
pub fn supported() -> bool {
    false
}

#[cfg(any(target_os = "macos", test))]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn profile(write: &[PathBuf]) -> String {
    use std::fmt::Write;
    let mut out = String::from("(version 1)(allow default)(deny file-write*)(allow file-write*");
    for p in write {
        let name = p
            .to_string_lossy()
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        let _ = write!(out, "(subpath \"{name}\")");
    }
    out.push(')');
    out
}

#[cfg(not(target_os = "macos"))]
fn trouble(e: impl std::fmt::Display) -> crate::error::AppError {
    crate::error::AppError::internal(format!(
        "This chat should stay inside its project, but that couldn't be set up: {e}"
    ))
}

impl SafeBox {
    #[cfg(target_os = "linux")]
    pub fn around(&self, mut cmd: tokio::process::Command) -> AppResult<tokio::process::Command> {
        let rules = system::rules(self).map_err(trouble)?;
        unsafe {
            cmd.pre_exec(move || system::enter(&rules));
        }
        Ok(cmd)
    }

    #[cfg(target_os = "macos")]
    pub fn around(&self, cmd: tokio::process::Command) -> AppResult<tokio::process::Command> {
        let old = cmd.as_std();
        let mut new = tokio::process::Command::new(SEATBELT);
        new.arg("-p").arg(profile(&self.write));
        new.arg(old.get_program()).args(old.get_args());
        for (k, v) in old.get_envs() {
            match v {
                Some(v) => new.env(k, v),
                None => new.env_remove(k),
            };
        }
        if let Some(dir) = old.get_current_dir() {
            new.current_dir(dir);
        }
        new.process_group(0);
        Ok(new)
    }

    #[cfg(windows)]
    pub fn around(&self, _: tokio::process::Command) -> AppResult<tokio::process::Command> {
        Err(trouble("Windows has nothing for it"))
    }

    #[cfg(not(target_os = "macos"))]
    pub fn line(&self, program: String, args: Vec<String>) -> (String, Vec<String>) {
        (program, args)
    }

    #[cfg(target_os = "macos")]
    pub fn line(&self, program: String, args: Vec<String>) -> (String, Vec<String>) {
        let mut all = vec!["-p".to_string(), profile(&self.write), program];
        all.extend(args);
        (SEATBELT.into(), all)
    }

    #[cfg(target_os = "linux")]
    pub fn within<T: Send>(&self, work: impl FnOnce() -> T + Send) -> AppResult<T> {
        let rules = system::rules(self).map_err(trouble)?;
        std::thread::scope(|s| {
            s.spawn(|| system::enter(&rules).map(|()| work()))
                .join()
                .map_err(|_| trouble("the thread stopped"))?
                .map_err(trouble)
        })
    }

    #[cfg(not(target_os = "linux"))]
    pub fn within<T: Send>(&self, work: impl FnOnce() -> T + Send) -> AppResult<T> {
        Ok(work())
    }
}
