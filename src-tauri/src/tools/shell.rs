use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio_util::sync::CancellationToken;

use super::guard::Roots;
use super::safebox::SafeBox;
use super::{Outcome, str_arg};
use crate::domain::ToolMeta;
use crate::error::{AppError, AppResult, ErrorKind};

const HEAD_BYTES: usize = 8 * 1024;
const TAIL_BYTES: usize = 24 * 1024;

#[derive(Default)]
struct Capture {
    head: String,
    tail: String,
    dropped: usize,
}

impl Capture {
    fn push(&mut self, s: &str) {
        if self.head.len() < HEAD_BYTES {
            self.head.push_str(s);
            return;
        }
        self.tail.push_str(s);
        if self.tail.len() > TAIL_BYTES * 2 {
            let cut = self.tail.len() - TAIL_BYTES;
            let cut = self.tail.ceil_char_boundary(cut);
            self.dropped += cut;
            self.tail.drain(..cut);
        }
    }

    fn finish(self) -> String {
        if self.dropped == 0 {
            return format!("{}{}", self.head, self.tail);
        }
        format!(
            "{}\n… [{} bytes of output omitted] …\n{}",
            self.head, self.dropped, self.tail
        )
    }
}

pub fn strip_ansi(s: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)|\x1b[()][A-Za-z0-9]",
        )
        .unwrap()
    });
    RE.replace_all(s, "").into_owned()
}

pub const QUIET_ENV: [(&str, &str); 6] = [
    ("NO_COLOR", "1"),
    ("CLICOLOR", "0"),
    ("FORCE_COLOR", "0"),
    ("GIT_PAGER", "cat"),
    ("PAGER", "cat"),
    ("GIT_TERMINAL_PROMPT", "0"),
];

pub fn program(name: &str, args: &[String]) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(name);
    c.args(args);
    if let Some(path) = crate::shellenv::path() {
        c.env("PATH", path);
    }
    #[cfg(windows)]
    c.creation_flags(0x0800_0000 | 0x0000_0200);
    #[cfg(not(windows))]
    c.process_group(0);
    c
}

#[cfg(windows)]
pub fn windows_shell() -> &'static str {
    if which("pwsh") {
        "pwsh"
    } else {
        "powershell.exe"
    }
}

pub fn shell_line(command: &str) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        let args = [
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; {command}"),
        ];
        (windows_shell().into(), args.map(str::to_owned).to_vec())
    }
    #[cfg(not(windows))]
    {
        let sh = bash().unwrap_or("/bin/sh");
        (sh.into(), vec!["-c".into(), command.into()])
    }
}

#[cfg(not(windows))]
fn bash() -> Option<&'static str> {
    static BASH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    BASH.get_or_init(|| {
        std::iter::once(std::path::PathBuf::from("/bin"))
            .chain(crate::shellenv::dirs())
            .map(|d| d.join("bash"))
            .find(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned())
    })
    .as_deref()
}

pub fn command_shell() -> &'static str {
    #[cfg(windows)]
    {
        if windows_shell() == "pwsh" {
            "PowerShell 7"
        } else {
            "Windows PowerShell 5.1 (it has no && or ||, so separate commands with ;)"
        }
    }
    #[cfg(not(windows))]
    {
        if bash().is_some() { "bash" } else { "sh" }
    }
}

pub fn leaked_env() -> &'static [&'static str] {
    if std::env::var_os("APPDIR").is_none() {
        return &[];
    }
    &[
        "LD_LIBRARY_PATH",
        "LD_PRELOAD",
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "GDK_PIXBUF_MODULE_FILE",
        "GIO_EXTRA_MODULES",
        "GSETTINGS_SCHEMA_DIR",
        "GTK_DATA_PREFIX",
        "GTK_EXE_PREFIX",
        "GTK_IM_MODULE_FILE",
        "GTK_PATH",
        "GTK_THEME",
        "PYTHONHOME",
        "PYTHONPATH",
    ]
}

pub fn shell_command(command: &str) -> tokio::process::Command {
    let (sh, args) = shell_line(command);
    let mut c = program(&sh, &args);
    for name in leaked_env() {
        c.env_remove(name);
    }
    c
}

#[cfg(windows)]
fn which(exe: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(format!("{exe}.exe")).exists()))
        .unwrap_or(false)
}

pub fn kill_now(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid {
        unsafe {
            libc::killpg(pid as i32, libc::SIGKILL);
        }
    }
    #[cfg(windows)]
    kill_tree(pid);
}

pub fn kill_tree(pid: Option<u32>) {
    let Some(pid) = pid else { return };
    #[cfg(unix)]
    unsafe {
        libc::killpg(pid as i32, libc::SIGTERM);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            libc::killpg(pid as i32, libc::SIGKILL);
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .creation_flags(0x0800_0000)
            .status();
    }
}

async fn pump(
    mut reader: impl AsyncRead + Unpin,
    sink: Arc<Mutex<Capture>>,
    live: Arc<Mutex<String>>,
) {
    let mut buf = vec![0_u8; 16 * 1024];
    let mut held: Vec<u8> = Vec::new();
    loop {
        let n = match reader.read(&mut buf).await {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => 0,
        };
        held.extend_from_slice(&buf[..n]);
        let ready = if n == 0 { held.len() } else { whole(&held) };
        if ready > 0 {
            let text = String::from_utf8_lossy(&held[..ready]).replace("\r\n", "\n");
            held.drain(..ready);
            if let Ok(mut c) = sink.lock() {
                c.push(&text);
            }
            if let Ok(mut l) = live.lock() {
                l.push_str(&text);
            }
        }
        if n == 0 {
            return;
        }
    }
}

fn whole(bytes: &[u8]) -> usize {
    let mut end = bytes.len();
    for back in 1..=bytes.len().min(3) {
        let at = bytes.len() - back;
        let needed = match bytes[at] {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            0x80..=0xbf => continue,
            _ => 1,
        };
        if needed > back {
            end = at;
        }
        break;
    }
    if end > 0 && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    end
}

pub struct CommandPlan {
    pub command: String,
    pub cwd: std::path::PathBuf,
    pub cwd_display: String,
    pub timeout: Duration,
    pub background: bool,
}

pub fn plan(roots: &Roots, input: &Value) -> AppResult<CommandPlan> {
    let command = str_arg(input, "command")
        .ok_or_else(|| AppError::invalid("command is required"))?
        .trim()
        .to_string();
    if command.is_empty() {
        return Err(AppError::invalid("command is empty"));
    }
    let cwd = roots.resolve_read(str_arg(input, "cwd").unwrap_or(""))?;
    if !cwd.is_dir() {
        return Err(AppError::invalid("cwd must be a folder"));
    }
    let secs = input
        .get("timeout_secs")
        .and_then(Value::as_u64)
        .unwrap_or(120)
        .clamp(5, 1800);
    let cwd_display = cwd.to_string_lossy().into_owned();
    Ok(CommandPlan {
        command,
        cwd,
        cwd_display,
        timeout: Duration::from_secs(secs),
        background: input
            .get("background")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

pub fn meta(plan: &CommandPlan, exit_code: Option<i32>) -> ToolMeta {
    ToolMeta::Command {
        command: crate::util::reveal(&plan.command).into_owned(),
        cwd: plan.cwd_display.clone(),
        exit_code,
        changed: None,
        terminal: None,
        files: None,
    }
}

pub async fn run(
    plan: &CommandPlan,
    inside: Option<&SafeBox>,
    cancel: &CancellationToken,
    on_output: impl Fn(String),
) -> AppResult<Outcome> {
    let mut cmd = shell_command(&plan.command);
    cmd.current_dir(&plan.cwd);
    if let Some(b) = inside {
        cmd = b.around(cmd)?;
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .envs(QUIET_ENV)
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::internal(format!("Could not start the shell: {e}")))?;
    let pid = child.id();
    let capture = Arc::new(Mutex::new(Capture::default()));
    let live = Arc::new(Mutex::new(String::new()));
    let out_task = tokio::spawn(pump(
        child.stdout.take().unwrap(),
        capture.clone(),
        live.clone(),
    ));
    let err_task = tokio::spawn(pump(
        child.stderr.take().unwrap(),
        capture.clone(),
        live.clone(),
    ));

    let flush = |live: &Arc<Mutex<String>>| {
        let chunk = live
            .lock()
            .map(|mut l| std::mem::take(&mut *l))
            .unwrap_or_default();
        if !chunk.is_empty() {
            on_output(chunk);
        }
    };

    let deadline = tokio::time::sleep(plan.timeout);
    tokio::pin!(deadline);
    let mut tick = tokio::time::interval(Duration::from_millis(120));
    let status = loop {
        tokio::select! {
            s = child.wait() => break Some(s),
            _ = &mut deadline => {
                kill_tree(pid);
                break None;
            }
            _ = cancel.cancelled() => {
                kill_tree(pid);
                let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
                return Err(AppError::new(ErrorKind::Cancelled, "Stopped"));
            }
            _ = tick.tick() => flush(&live),
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = out_task.await;
        let _ = err_task.await;
    })
    .await;
    flush(&live);

    let text = Arc::try_unwrap(capture)
        .ok()
        .and_then(|m| m.into_inner().ok())
        .unwrap_or_default()
        .finish();
    let text = strip_ansi(&text);
    let (exit_code, footer) = match status {
        Some(Ok(s)) => (
            s.code(),
            match s.code() {
                Some(0) => String::new(),
                Some(c) => format!("\n[exit code {c}]"),
                None => "\n[terminated by a signal]".into(),
            },
        ),
        Some(Err(e)) => (None, format!("\n[failed to wait for process: {e}]")),
        None => (
            None,
            format!(
                "\n[timed out after {}s and was stopped. For something that keeps running, set background.]",
                plan.timeout.as_secs()
            ),
        ),
    };
    let body = if text.trim().is_empty() {
        "(no output)".to_string()
    } else {
        text.trim_end().to_string()
    };
    Ok(Outcome {
        output: format!("{body}{footer}"),
        meta: Some(meta(plan, exit_code)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn roots() -> Roots {
        Roots {
            write: vec![dunce::canonicalize(std::env::temp_dir()).unwrap()],
            read: vec![],
        }
    }

    #[test]
    fn keeps_characters_whole_between_reads() {
        assert_eq!(whole("abc".as_bytes()), 3);
        assert_eq!(whole("aé".as_bytes()), 3);
        assert_eq!(whole(&"aé".as_bytes()[..2]), 1);
        assert_eq!(whole(&"a🙂".as_bytes()[..4]), 1);
        assert_eq!(whole(b"line\r"), 4);
        assert_eq!(whole(&[0xff, 0x80]), 2);
        assert_eq!(whole(b""), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn keeps_reading_after_bytes_that_are_not_text() {
        let p = plan(
            &roots(),
            &json!({"command": "printf 'before\\377\\376\\nafter\\r\\n'; printf 'no newline'"}),
        )
        .unwrap();
        let o = run(&p, None, &CancellationToken::new(), |_| {})
            .await
            .unwrap();
        assert!(o.output.contains("before"), "{}", o.output);
        assert!(o.output.contains("after\nno newline"), "{}", o.output);
    }

    #[tokio::test]
    async fn runs_and_reports_exit_code() {
        let p = plan(&roots(), &json!({"command": "echo hello; exit 3"})).unwrap();
        let o = run(&p, None, &CancellationToken::new(), |_| {})
            .await
            .unwrap();
        assert!(o.output.contains("hello"));
        assert!(matches!(
            o.meta,
            Some(ToolMeta::Command {
                exit_code: Some(3),
                ..
            })
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_kills_process() {
        let p = plan(&roots(), &json!({"command": "sleep 30", "timeout_secs": 5})).unwrap();
        let start = std::time::Instant::now();
        let o = run(
            &CommandPlan {
                timeout: Duration::from_millis(300),
                ..p
            },
            None,
            &CancellationToken::new(),
            |_| {},
        )
        .await
        .unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
        assert!(o.output.contains("timed out"));
    }

    #[test]
    fn strips_ansi() {
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m ok"), "red ok");
    }
}
