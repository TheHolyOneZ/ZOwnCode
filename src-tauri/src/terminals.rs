use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use regex::Regex;
use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Emitter};
use tokio::sync::{Notify, watch};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::tools::safebox::SafeBox;
use crate::tools::shell;
use crate::util::now_ms;

pub const TERMINAL_EVENT: &str = "terminal://event";

const KEEP: usize = 1024 * 1024;
const CHUNK: usize = 64 * 1024;
const UNREAD: u64 = 512 * 1024;
const FRAME: Duration = Duration::from_millis(8);
const RUNNING_PER_CHAT: usize = 8;
const FINISHED_PER_CHAT: usize = 6;

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TerminalInfo {
    pub id: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    pub title: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    pub cwd: String,
    pub by_agent: bool,
    pub running: bool,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    pub started_at: i64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum TerminalEvent {
    Changed { terminal: TerminalInfo },
    Closed { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Attached {
    pub from: u64,
    pub known: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exit {
    pub code: Option<i32>,
}

#[derive(Default)]
struct Ring {
    bytes: Vec<u8>,
    start: u64,
}

impl Ring {
    fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    fn push(&mut self, new: &[u8]) {
        self.bytes.extend_from_slice(new);
        if self.bytes.len() > KEEP * 2 {
            let cut = self.bytes.len() - KEEP;
            let cut = self.bytes[cut..]
                .iter()
                .take(4096)
                .position(|b| *b == b'\n')
                .map_or(cut, |n| cut + n + 1);
            self.bytes.drain(..cut);
            self.start += cut as u64;
        }
    }

    fn from(&self, at: u64, most: usize) -> (bool, Vec<u8>, u64) {
        let lost = at < self.start;
        let from = (at.max(self.start) - self.start) as usize;
        let from = from.min(self.bytes.len());
        let to = self.bytes.len().min(from.saturating_add(most));
        (lost, self.bytes[from..to].to_vec(), self.start + to as u64)
    }
}

struct View {
    from: u64,
    known: u64,
    sent: Arc<Mutex<(u64, u64)>>,
    seen: Arc<AtomicU64>,
    wake: Arc<Notify>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for View {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub struct Terminal {
    pub id: String,
    pub chat: Option<String>,
    pub by_agent: bool,
    pub command: Option<String>,
    title: String,
    cwd: PathBuf,
    started_at: i64,
    pid: Option<u32>,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    input: Mutex<Option<std::sync::mpsc::Sender<Vec<u8>>>>,
    ring: Mutex<Ring>,
    grew: watch::Sender<u64>,
    exit: watch::Sender<Option<Exit>>,
    views: Mutex<HashMap<u32, View>>,
    read_to: AtomicU64,
    shown_to: AtomicU64,
    told: AtomicBool,
    quiet: AtomicBool,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Start {
    pub chat: Option<String>,
    pub command: Option<String>,
    pub cwd: PathBuf,
    pub by_agent: bool,
    pub shell: Option<String>,
    pub inside: Option<Arc<SafeBox>>,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ShellChoice {
    pub path: String,
    pub name: String,
}

#[cfg(windows)]
pub fn shells() -> Vec<ShellChoice> {
    let dir = |name: &str, rest: &str| std::env::var_os(name).map(|d| Path::new(&d).join(rest));
    let on_path = |name: &str| {
        crate::shellenv::dirs()
            .into_iter()
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    };
    let system = "System32\\WindowsPowerShell\\v1.0\\powershell.exe";
    [
        ("PowerShell 7", on_path("pwsh.exe")),
        ("Windows PowerShell", dir("SystemRoot", system)),
        ("Command Prompt", dir("SystemRoot", "System32\\cmd.exe")),
        ("Git Bash", dir("ProgramFiles", "Git\\bin\\bash.exe")),
        ("WSL", dir("SystemRoot", "System32\\wsl.exe")),
    ]
    .into_iter()
    .filter_map(|(name, path)| {
        let path = path.filter(|p| p.is_file())?;
        Some(ShellChoice {
            path: path.to_string_lossy().into_owned(),
            name: name.into(),
        })
    })
    .collect()
}

#[cfg(not(windows))]
pub fn shells() -> Vec<ShellChoice> {
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    listed_shells(&listed, &crate::shellenv::login_shell(), Path::is_file)
}

#[cfg(not(windows))]
fn listed_shells(listed: &str, login: &Path, there: impl Fn(&Path) -> bool) -> Vec<ShellChoice> {
    let mut found: Vec<ShellChoice> = Vec::new();
    let lines = listed
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('/'))
        .map(Path::new);
    for path in std::iter::once(login).chain(lines) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let hidden = matches!(&*name, "git-shell" | "nologin" | "false" | "rbash");
        let screen = matches!(&*name, "tmux" | "screen" | "systemd-home-fallback-shell");
        if hidden || screen || found.iter().any(|s| s.name == name) || !there(path) {
            continue;
        }
        found.push(ShellChoice {
            path: path.to_string_lossy().into_owned(),
            name: name.into_owned(),
        });
    }
    found
}

pub fn known_shell(path: &str) -> AppResult<()> {
    if shells().iter().any(|s| s.path == path) {
        Ok(())
    } else {
        Err(AppError::invalid("That shell isn't installed any more."))
    }
}

fn user_shell(chosen: Option<&str>) -> (String, Vec<String>) {
    let chosen = chosen.filter(|s| Path::new(s).is_file());
    #[cfg(windows)]
    {
        let shell = chosen.unwrap_or_else(|| shell::windows_shell()).to_string();
        let name = shell.to_ascii_lowercase();
        let args: &[&str] = if name.contains("pwsh") || name.contains("powershell") {
            &["-NoLogo"]
        } else if name.ends_with("bash.exe") {
            &["--login", "-i"]
        } else {
            &[]
        };
        (shell, args.iter().map(|a| (*a).to_string()).collect())
    }
    #[cfg(not(windows))]
    {
        let shell = chosen.map_or_else(
            || {
                crate::shellenv::login_shell()
                    .to_string_lossy()
                    .into_owned()
            },
            str::to_owned,
        );
        let login = cfg!(target_os = "macos");
        (shell, if login { vec!["-l".into()] } else { vec![] })
    }
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 500),
        cols: cols.clamp(10, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}

impl Terminal {
    fn start(id: String, s: Start) -> AppResult<Arc<Self>> {
        let failed =
            |e: anyhow::Error| AppError::internal(format!("Could not open a terminal: {e}"));
        let pair = native_pty_system()
            .openpty(size(s.cols, s.rows))
            .map_err(failed)?;
        let (program, args) = match &s.command {
            Some(c) => shell::shell_line(c),
            None => user_shell(s.shell.as_deref()),
        };
        let (program, args) = match &s.inside {
            Some(b) => b.line(program, args),
            None => (program, args),
        };
        let mut cmd = CommandBuilder::new(&program);
        cmd.args(&args);
        cmd.cwd(&s.cwd);
        for name in shell::leaked_env() {
            cmd.env_remove(name);
        }
        if let Some(path) = crate::shellenv::path() {
            cmd.env("PATH", path);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "ZOwnCode");
        cmd.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        if s.command.is_some() {
            cmd.env("PAGER", "cat");
            cmd.env("GIT_PAGER", "cat");
        }
        let slave = pair.slave;
        let mut child = match &s.inside {
            Some(b) => b.within(move || slave.spawn_command(cmd))?,
            None => slave.spawn_command(cmd),
        }
        .map_err(failed)?;
        let mut reader = pair.master.try_clone_reader().map_err(failed)?;
        let mut writer = pair.master.take_writer().map_err(failed)?;
        let (input, typed) = std::sync::mpsc::channel::<Vec<u8>>();
        let title = match &s.command {
            Some(c) => c.lines().next().unwrap_or_default().trim().to_string(),
            None => Path::new(&program)
                .file_stem()
                .map_or_else(|| program.clone(), |n| n.to_string_lossy().into_owned()),
        };
        let terminal = Arc::new(Self {
            id,
            chat: s.chat,
            by_agent: s.by_agent,
            title,
            command: s.command,
            cwd: s.cwd,
            started_at: now_ms(),
            pid: child.process_id(),
            master: Mutex::new(Some(pair.master)),
            input: Mutex::new(Some(input)),
            ring: Mutex::default(),
            grew: watch::Sender::new(0),
            exit: watch::Sender::new(None),
            views: Mutex::default(),
            read_to: AtomicU64::new(0),
            shown_to: AtomicU64::new(0),
            told: AtomicBool::new(false),
            quiet: AtomicBool::new(false),
        });

        std::thread::spawn(move || {
            while let Ok(bytes) = typed.recv() {
                if writer
                    .write_all(&bytes)
                    .and_then(|()| writer.flush())
                    .is_err()
                {
                    return;
                }
            }
        });
        let (over, drained) = std::sync::mpsc::channel::<()>();
        let screen = terminal.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0_u8; 32 * 1024];
            let mut first = cfg!(windows);
            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let mut new = buf[..n].to_vec();
                if first && let Some(at) = find(&new, b"\x1b[6n") {
                    first = false;
                    new.drain(at..at + 4);
                    let _ = screen.write(b"\x1b[1;1R");
                }
                let end = {
                    let mut ring = held(&screen.ring);
                    ring.push(&new);
                    ring.end()
                };
                screen.grew.send_replace(end);
            }
            let _ = over.send(());
        });
        let ending = terminal.clone();
        std::thread::spawn(move || {
            let code = child
                .wait()
                .ok()
                .filter(|s| s.signal().is_none())
                .map(|s| s.exit_code() as i32);
            let _ = drained.recv_timeout(Duration::from_millis(300));
            *held(&ending.input) = None;
            if cfg!(windows) {
                *held(&ending.master) = None;
            }
            ending.exit.send_replace(Some(Exit { code }));
        });
        Ok(terminal)
    }

    pub fn info(&self) -> TerminalInfo {
        let exit = *self.exit.borrow();
        TerminalInfo {
            id: self.id.clone(),
            chat_id: self.chat.clone(),
            title: self.title.clone(),
            command: self.command.clone(),
            cwd: self.cwd.to_string_lossy().into_owned(),
            by_agent: self.by_agent,
            running: exit.is_none(),
            exit_code: exit.and_then(|e| e.code),
            started_at: self.started_at,
        }
    }

    pub fn exit(&self) -> Option<Exit> {
        *self.exit.borrow()
    }

    pub fn write(&self, bytes: &[u8]) -> AppResult<()> {
        held(&self.input)
            .as_ref()
            .and_then(|i| i.send(bytes.to_vec()).ok())
            .ok_or_else(|| AppError::invalid("This terminal has already finished."))
    }

    fn resize(&self, cols: u16, rows: u16) {
        if let Some(master) = held(&self.master).as_ref()
            && let Err(e) = master.resize(size(cols, rows))
        {
            log::debug!("terminal {} kept its size: {e}", self.id);
        }
    }

    pub fn stop(&self) {
        if self.exit().is_none() {
            shell::kill_tree(self.pid);
        }
    }

    fn attach(
        self: &Arc<Self>,
        view: u32,
        after: Option<u64>,
        to: Channel<InvokeResponseBody>,
    ) -> Attached {
        let (from, known) = {
            let ring = held(&self.ring);
            let start = after.unwrap_or(ring.start).min(ring.end());
            let known = if self.command.is_some() {
                ring.end()
            } else {
                self.shown_to.load(Ordering::Relaxed)
            };
            (start, known.clamp(start, ring.end()))
        };
        let seen = Arc::new(AtomicU64::new(0));
        let wake = Arc::new(Notify::new());
        let place = Arc::new(Mutex::new((0_u64, from)));
        let (me, seen_by_task, woken) = (self.clone(), seen.clone(), wake.clone());
        let told = place.clone();
        let task = tokio::spawn(async move {
            let mut grew = me.grew.subscribe();
            let mut at = from;
            let mut sent = 0_u64;
            loop {
                if sent.saturating_sub(seen_by_task.load(Ordering::Relaxed)) > UNREAD {
                    woken.notified().await;
                    continue;
                }
                grew.borrow_and_update();
                let most = match known.checked_sub(at) {
                    Some(left @ 1..) => CHUNK.min(left as usize),
                    _ => CHUNK,
                };
                let (lost, bytes, next) = held(&me.ring).from(at, most);
                if bytes.is_empty() {
                    if grew.changed().await.is_err() {
                        return;
                    }
                    continue;
                }
                if lost && to.send(InvokeResponseBody::Raw(Vec::new())).is_err() {
                    return;
                }
                at = next;
                sent += bytes.len() as u64;
                *held(&told) = (sent, at);
                me.shown_to.fetch_max(next, Ordering::Relaxed);
                if to.send(InvokeResponseBody::Raw(bytes)).is_err() {
                    return;
                }
                tokio::time::sleep(FRAME).await;
            }
        });
        held(&self.views).insert(
            view,
            View {
                from,
                known,
                sent: place,
                seen,
                wake,
                task,
            },
        );
        Attached { from, known }
    }

    fn detach(&self, view: u32, seen: u64) -> Option<u64> {
        let mut views = held(&self.views);
        let v = views.remove(&view)?;
        if views.is_empty() {
            let shown = v.known.max(v.from + seen);
            self.shown_to.fetch_min(shown, Ordering::Relaxed);
        }
        let (sent, at) = *held(&v.sent);
        Some(at.saturating_sub(sent.saturating_sub(seen)))
    }

    pub async fn quiet(&self, most: Duration, until: Option<&regex::Regex>) -> bool {
        let from = self.read_to.load(Ordering::Relaxed);
        let mut grew = self.grew.subscribe();
        let mut exit = self.exit.subscribe();
        let deadline = tokio::time::sleep(most);
        tokio::pin!(deadline);
        loop {
            let end = *grew.borrow_and_update();
            if exit.borrow_and_update().is_some() {
                return true;
            }
            if let Some(re) = until {
                let bytes = held(&self.ring).from(from, usize::MAX).1;
                if re.is_match(&plain(&bytes)) {
                    return true;
                }
            }
            let still = tokio::time::sleep(Duration::from_millis(900));
            tokio::select! {
                _ = &mut deadline => return false,
                _ = exit.changed() => {}
                r = grew.changed() => {
                    if r.is_err() {
                        return true;
                    }
                    if until.is_some() {
                        tokio::time::sleep(Duration::from_millis(60)).await;
                    }
                }
                _ = still, if until.is_none() && end > from => return true,
            }
        }
    }

    pub fn unread(&self, most: usize) -> String {
        let (lost, bytes, end) =
            held(&self.ring).from(self.read_to.load(Ordering::Relaxed), usize::MAX);
        self.read_to.store(end, Ordering::Relaxed);
        let text = plain(&bytes);
        let text = text.trim_matches('\n');
        if text.len() <= most && !lost {
            return text.to_string();
        }
        let at = text.ceil_char_boundary(text.len().saturating_sub(most));
        format!("… [earlier output left out]\n{}", &text[at..])
    }

    pub async fn ended(&self) {
        let mut exit = self.exit.subscribe();
        let _ = exit.wait_for(Option::is_some).await;
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn hush(&self) {
        self.quiet.store(true, Ordering::Relaxed);
    }

    pub fn has_news(&self) -> bool {
        !self.told.load(Ordering::Relaxed) && !self.quiet.load(Ordering::Relaxed)
    }

    pub fn state(&self) -> String {
        match self.exit() {
            None => "running".into(),
            Some(Exit { code: Some(c) }) => format!("exited with code {c}"),
            Some(_) => "stopped".into(),
        }
    }
}

fn find(all: &[u8], part: &[u8]) -> Option<usize> {
    all.windows(part.len()).position(|w| w == part)
}

pub fn plain(bytes: &[u8]) -> String {
    let text = shell::strip_ansi(&String::from_utf8_lossy(bytes)).replace("\r\n", "\n");
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.split('\n') {
        let line = line
            .rsplit('\r')
            .find(|part| !part.trim().is_empty())
            .unwrap_or("");
        let mut clean = String::with_capacity(line.len());
        for c in line.chars() {
            match c {
                '\u{8}' => {
                    clean.pop();
                }
                '\t' => clean.push(c),
                c if c.is_control() => {}
                c => clean.push(c),
            }
        }
        let clean = clean.trim_end();
        blank = if clean.is_empty() { blank + 1 } else { 0 };
        if blank > 2 {
            continue;
        }
        if !out.is_empty() || !clean.is_empty() {
            out.push_str(clean);
            out.push('\n');
        }
    }
    out.pop();
    out
}

#[derive(Default)]
pub struct Terminals {
    all: Mutex<Vec<Arc<Terminal>>>,
    next: AtomicU64,
}

impl Terminals {
    pub fn list(&self) -> Vec<TerminalInfo> {
        held(&self.all).iter().map(|t| t.info()).collect()
    }

    pub fn get(&self, id: &str) -> AppResult<Arc<Terminal>> {
        held(&self.all)
            .iter()
            .find(|t| t.id == id)
            .cloned()
            .ok_or_else(|| AppError::not_found("That terminal is closed."))
    }

    pub fn of_agent(&self, chat: &str) -> Vec<Arc<Terminal>> {
        held(&self.all)
            .iter()
            .filter(|t| t.by_agent && t.chat.as_deref() == Some(chat))
            .cloned()
            .collect()
    }

    pub fn start(&self, app: &AppHandle, s: Start) -> AppResult<Arc<Terminal>> {
        if s.by_agent
            && let Some(chat) = &s.chat
        {
            let mine = self.of_agent(chat);
            if mine.iter().filter(|t| t.exit().is_none()).count() >= RUNNING_PER_CHAT {
                return Err(AppError::invalid(format!(
                    "{RUNNING_PER_CHAT} background commands are already running in this chat. Stop one first."
                )));
            }
            let done: Vec<_> = mine.iter().filter(|t| t.exit().is_some()).collect();
            let extra = done.len().saturating_sub(FINISHED_PER_CHAT);
            for old in &done[..extra] {
                self.close(app, &old.id);
            }
        }
        let id = format!("t{}", self.next.fetch_add(1, Ordering::Relaxed) + 1);
        let terminal = Terminal::start(id, s)?;
        held(&self.all).push(terminal.clone());
        announce(
            app,
            TerminalEvent::Changed {
                terminal: terminal.info(),
            },
        );
        let (app, watched) = (app.clone(), terminal.clone());
        tauri::async_runtime::spawn(async move {
            let mut exit = watched.exit.subscribe();
            let _ = exit.wait_for(Option::is_some).await;
            announce(
                &app,
                TerminalEvent::Changed {
                    terminal: watched.info(),
                },
            );
        });
        Ok(terminal)
    }

    pub fn attach(
        &self,
        id: &str,
        view: u32,
        after: Option<u64>,
        to: Channel<InvokeResponseBody>,
    ) -> AppResult<Attached> {
        Ok(self.get(id)?.attach(view, after, to))
    }

    pub fn detach(&self, id: &str, view: u32, seen: u64) -> Option<u64> {
        self.get(id).ok()?.detach(view, seen)
    }

    pub fn seen(&self, id: &str, view: u32, bytes: u64) {
        if let Ok(t) = self.get(id)
            && let Some(v) = held(&t.views).get(&view)
        {
            v.seen.store(bytes, Ordering::Relaxed);
            v.wake.notify_one();
        }
    }

    pub fn ports_shown(&self) -> Vec<u16> {
        static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"https?://(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\]):(\d{2,5})")
                .expect("a valid pattern")
        });
        let running: Vec<Arc<Terminal>> = held(&self.all)
            .iter()
            .filter(|t| t.exit().is_none())
            .cloned()
            .collect();
        let mut ports = Vec::new();
        for t in running.iter().rev() {
            let (_, bytes, _) = held(&t.ring).from(0, usize::MAX);
            for found in ADDRESS.captures_iter(&plain(&bytes)) {
                if let Ok(port) = found[1].parse::<u16>()
                    && !ports.contains(&port)
                {
                    ports.push(port);
                }
            }
        }
        ports
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) {
        if let Ok(t) = self.get(id) {
            t.resize(cols, rows);
        }
    }

    pub fn close(&self, app: &AppHandle, id: &str) {
        let gone = {
            let mut all = held(&self.all);
            all.iter().position(|t| t.id == id).map(|at| all.remove(at))
        };
        if let Some(t) = gone {
            t.hush();
            t.stop();
            held(&t.views).clear();
            announce(app, TerminalEvent::Closed { id: id.to_string() });
        }
    }

    pub fn close_chat(&self, app: &AppHandle, chat: &str) {
        let ids: Vec<String> = held(&self.all)
            .iter()
            .filter(|t| t.chat.as_deref() == Some(chat))
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.close(app, &id);
        }
    }

    pub fn close_inside(&self, app: &AppHandle, folder: &std::path::Path) {
        let ids: Vec<String> = held(&self.all)
            .iter()
            .filter(|t| std::path::Path::new(&t.info().cwd).starts_with(folder))
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.close(app, &id);
        }
    }

    pub fn news(&self, chat: &str) -> Vec<String> {
        self.of_agent(chat)
            .iter()
            .filter(|t| t.exit().is_some() && !t.told.swap(true, Ordering::Relaxed))
            .map(|t| {
                format!(
                    "[background command {} (`{}`) {}]",
                    t.id,
                    t.title,
                    t.state()
                )
            })
            .collect()
    }

    pub fn told(&self, t: &Terminal) {
        if t.exit().is_some() {
            t.told.store(true, Ordering::Relaxed);
        }
    }

    pub fn shutdown(&self) {
        for t in held(&self.all).drain(..) {
            if t.exit().is_none() {
                shell::kill_now(t.pid);
            }
        }
    }
}

fn announce(app: &AppHandle, ev: TerminalEvent) {
    if let Err(e) = app.emit(TERMINAL_EVENT, ev) {
        log::warn!("failed to announce a terminal: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn offers_each_shell_once_with_the_login_shell_first() {
        let listed = "# shells\n/bin/sh\n/bin/bash\n/usr/bin/bash\n/usr/bin/git-shell\n/usr/bin/tmux\n/usr/bin/gone\n/usr/bin/fish\n";
        let names: Vec<String> =
            listed_shells(listed, Path::new("/usr/bin/fish"), |p| !p.ends_with("gone"))
                .into_iter()
                .map(|s| s.path)
                .collect();
        assert_eq!(names, ["/usr/bin/fish", "/bin/sh", "/bin/bash"]);
    }

    #[test]
    fn output_is_turned_into_plain_text() {
        let raw = b"\x1b[32mok\x1b[0m\r\n10%\r50%\r100%\r\n\x1b]0;title\x07a\x08b\x1b[2K\r\n\r\n\r\n\r\n\r\nend\r\n";
        assert_eq!(plain(raw), "ok\n100%\nb\n\n\nend\n");
        assert_eq!(plain(b"half \xf0\x9f"), "half \u{fffd}");
    }

    #[test]
    fn the_ring_keeps_the_end_and_says_what_was_lost() {
        let mut r = Ring::default();
        let line = [b'x'; 1023];
        for _ in 0..3000 {
            r.push(&line);
            r.push(b"\n");
        }
        assert!(r.bytes.len() <= KEEP * 2 && r.start % 1024 == 0);
        assert_eq!(r.end(), 3000 * 1024);
        let (lost, bytes, next) = r.from(0, 10);
        assert!(lost && bytes == b"xxxxxxxxxx" && next == r.start + 10);
        assert_eq!(r.from(r.end(), 10), (false, Vec::new(), r.end()));
    }

    #[cfg(unix)]
    fn run(command: &str) -> Arc<Terminal> {
        Terminal::start(
            "t1".into(),
            Start {
                chat: Some("c".into()),
                command: Some(command.into()),
                cwd: std::env::temp_dir(),
                by_agent: true,
                shell: None,
                inside: None,
                cols: 80,
                rows: 24,
            },
        )
        .unwrap()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn only_output_shown_before_counts_as_a_repeat() {
        let start = Start {
            chat: None,
            command: None,
            cwd: std::env::temp_dir(),
            by_agent: false,
            shell: Some("/bin/sh".into()),
            inside: None,
            cols: 80,
            rows: 24,
        };
        let t = Terminal::start("t2".into(), start).unwrap();
        t.write(b"unset HISTFILE; echo o''ne\n").unwrap();
        let one = regex::Regex::new("one").unwrap();
        assert!(t.quiet(Duration::from_secs(5), Some(&one)).await);

        let view = |to: &Arc<AtomicU64>| {
            let to = to.clone();
            Channel::new(move |body| {
                if let InvokeResponseBody::Raw(b) = body {
                    to.fetch_add(b.len() as u64, Ordering::Relaxed);
                }
                Ok(())
            })
        };
        let got = Arc::new(AtomicU64::new(0));
        let repeats = |a: Attached| a.known - a.from;
        assert_eq!(repeats(t.attach(1, None, view(&got))), 0);
        tokio::time::sleep(Duration::from_millis(200)).await;
        let all = got.load(Ordering::Relaxed);
        assert_eq!(all, held(&t.ring).end());

        t.detach(1, all - 2);
        assert_eq!(repeats(t.attach(2, None, view(&got))), all - 2);
        t.detach(2, 0);
        assert_eq!(repeats(t.attach(3, None, view(&got))), all - 2);
        tokio::time::sleep(Duration::from_millis(200)).await;
        t.detach(3, all);
        assert_eq!(repeats(t.attach(4, None, view(&got))), all);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(t.detach(4, all), Some(all));

        let more = Arc::new(AtomicU64::new(0));
        let again = t.attach(5, Some(all), view(&more));
        assert_eq!((again.from, repeats(again)), (all, 0));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(more.load(Ordering::Relaxed), 0);
        t.write(b"echo t''wo\n").unwrap();
        let two = regex::Regex::new("two").unwrap();
        assert!(t.quiet(Duration::from_secs(5), Some(&two)).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(all + more.load(Ordering::Relaxed), held(&t.ring).end());
        t.stop();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_gets_a_real_terminal_and_reports_its_end() {
        let t = run("test -t 1 && echo tty $COLUMNS; stty size; exit 3");
        assert!(t.quiet(Duration::from_secs(5), None).await);
        t.exit.subscribe().wait_for(Option::is_some).await.unwrap();
        assert_eq!(t.unread(1000), "tty\n24 80");
        assert_eq!(t.unread(1000), "");
        assert_eq!(t.state(), "exited with code 3");
        assert!(t.write(b"x").is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn waits_for_a_line_answers_and_stops_the_whole_tree() {
        let t = run("echo starting; read name; echo hello $name; (sleep 60; echo late) & wait");
        assert!(t.quiet(Duration::from_secs(5), None).await);
        assert_eq!(t.unread(1000), "starting");
        t.write(b"zo\r").unwrap();
        let re = regex::Regex::new("hello z").unwrap();
        assert!(t.quiet(Duration::from_secs(5), Some(&re)).await);
        assert!(t.unread(1000).ends_with("hello zo"));
        assert!(!t.quiet(Duration::from_millis(200), Some(&re)).await);
        t.stop();
        let ended = tokio::time::timeout(Duration::from_secs(4), async {
            t.exit.subscribe().wait_for(Option::is_some).await.is_ok()
        });
        assert!(ended.await.unwrap());
        assert_eq!(t.state(), "stopped");
    }
}
