use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;

use crate::error::{AppError, AppResult};
use crate::tools::safebox::SafeBox;
use crate::tools::shell;

const DEFAULT_LIMIT: usize = 1024 * 1024;
const MAX_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exit {
    pub code: Option<i32>,
    pub signal: Option<String>,
}

#[derive(Debug, Default)]
struct Screen {
    text: String,
    cut: bool,
    live: String,
}

#[derive(Debug)]
pub struct Terminal {
    screen: Arc<Mutex<Screen>>,
    done: watch::Receiver<Option<Exit>>,
    pid: Option<u32>,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.kill();
    }
}

async fn pump(mut from: impl AsyncRead + Unpin, screen: Arc<Mutex<Screen>>, limit: usize) {
    let mut chunk = vec![0_u8; 16 * 1024];
    let mut held: Vec<u8> = Vec::new();
    loop {
        let n = match from.read(&mut chunk).await {
            Ok(0) | Err(_) => 0,
            Ok(n) => n,
        };
        held.extend_from_slice(&chunk[..n]);
        let ready = match std::str::from_utf8(&held) {
            Ok(_) => held.len(),
            Err(e) if n > 0 && e.error_len().is_none() => e.valid_up_to(),
            Err(_) => held.len(),
        };
        let text = String::from_utf8_lossy(&held[..ready]).into_owned();
        held.drain(..ready);
        if !text.is_empty() {
            let mut s = screen.lock().unwrap_or_else(PoisonError::into_inner);
            s.text.push_str(&text);
            s.live.push_str(&text);
            if s.text.len() > limit {
                let at = s.text.ceil_char_boundary(s.text.len() - limit);
                s.text.drain(..at);
                s.cut = true;
            }
            if s.live.len() > limit {
                let at = s.live.ceil_char_boundary(s.live.len() - limit);
                s.live.drain(..at);
            }
        }
        if n == 0 {
            return;
        }
    }
}

fn exit_of(status: std::io::Result<std::process::ExitStatus>) -> Exit {
    let Ok(status) = status else {
        return Exit::default();
    };
    #[cfg(unix)]
    let signal = {
        use std::os::unix::process::ExitStatusExt;
        status.signal().map(|n| format!("SIG{n}"))
    };
    #[cfg(not(unix))]
    let signal = None;
    Exit {
        code: status.code(),
        signal,
    }
}

impl Terminal {
    pub fn spawn(
        command: &str,
        args: &[String],
        env: &[(String, String)],
        cwd: &Path,
        limit: Option<usize>,
        inside: Option<&SafeBox>,
    ) -> AppResult<Self> {
        let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1_024, MAX_LIMIT);
        let mut cmd = if args.is_empty() {
            shell::shell_command(command)
        } else {
            shell::program(command, args)
        };
        cmd.current_dir(cwd)
            .envs(shell::QUIET_ENV)
            .envs(env.iter().map(|(k, v)| (k, v)));
        if let Some(b) = inside {
            cmd = b.around(cmd)?;
        }
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .map_err(|e| AppError::invalid(format!("Could not start {command}: {e}")))?;
        let pid = child.id();
        let screen = Arc::new(Mutex::new(Screen::default()));
        let missing = || AppError::internal("the command has no output");
        let out = tokio::spawn(pump(
            child.stdout.take().ok_or_else(missing)?,
            screen.clone(),
            limit,
        ));
        let err = tokio::spawn(pump(
            child.stderr.take().ok_or_else(missing)?,
            screen.clone(),
            limit,
        ));
        let (tx, done) = watch::channel(None);
        tokio::spawn(async move {
            let exit = exit_of(child.wait().await);
            let _ = tokio::time::timeout(Duration::from_millis(500), async {
                let _ = out.await;
                let _ = err.await;
            })
            .await;
            let _ = tx.send(Some(exit));
        });
        Ok(Self { screen, done, pid })
    }

    pub fn running(&self) -> bool {
        self.done.borrow().is_none()
    }

    pub fn exit(&self) -> Option<Exit> {
        self.done.borrow().clone()
    }

    pub fn output(&self) -> (String, bool) {
        let s = self.screen.lock().unwrap_or_else(PoisonError::into_inner);
        (shell::strip_ansi(&s.text), s.cut)
    }

    pub fn take_live(&self) -> String {
        let mut s = self.screen.lock().unwrap_or_else(PoisonError::into_inner);
        let end = s
            .live
            .rfind('\x1b')
            .filter(|at| s.live.len() - at < 32)
            .unwrap_or(s.live.len());
        let rest = s.live.split_off(end);
        let ready = std::mem::replace(&mut s.live, rest);
        drop(s);
        shell::strip_ansi(&ready)
    }

    pub async fn wait(&self) -> Exit {
        let mut done = self.done.clone();
        match done.wait_for(Option::is_some).await {
            Ok(exit) => exit.clone().unwrap_or_default(),
            Err(_) => Exit::default(),
        }
    }

    pub fn kill(&self) {
        if self.running() {
            shell::kill_tree(self.pid);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_the_end_of_long_output_and_the_exit_code() {
        let t = Terminal::spawn(
            "for i in $(seq 1 2000); do echo line $i; done; exit 4",
            &[],
            &[],
            &std::env::temp_dir(),
            Some(2_000),
            None,
        )
        .unwrap();
        assert_eq!(t.wait().await.code, Some(4));
        let (text, cut) = t.output();
        assert!(cut && text.len() <= 2_000 && text.ends_with("line 2000\n"));
    }

    #[tokio::test]
    async fn runs_a_program_with_arguments_as_they_are() {
        let t = Terminal::spawn(
            "printf",
            &["%s".into(), "a b;$HOME ü".into()],
            &[],
            &std::env::temp_dir(),
            None,
            None,
        )
        .unwrap();
        t.wait().await;
        assert_eq!(t.output().0, "a b;$HOME ü");
        assert_eq!(t.take_live(), "a b;$HOME ü");
    }

    #[tokio::test]
    async fn stops_the_whole_command() {
        let t = Terminal::spawn(
            "sleep 30; echo no",
            &[],
            &[],
            &std::env::temp_dir(),
            None,
            None,
        )
        .unwrap();
        t.kill();
        let exit = tokio::time::timeout(Duration::from_secs(4), t.wait())
            .await
            .unwrap();
        assert!(exit.signal.is_some() && !t.running());
    }
}
