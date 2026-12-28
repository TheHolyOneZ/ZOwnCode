use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::Serialize;
use tokio::io::AsyncReadExt;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::providers::claude_code as cc;

const LIMIT: Duration = Duration::from_secs(20);
const MOST: u64 = 32 * 1024;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WidgetOutput {
    pub text: String,
    pub code: Option<i32>,
    #[ts(type = "number")]
    pub ms: u64,
}

#[cfg(unix)]
fn shell(line: &str) -> tokio::process::Command {
    let mut cmd = cc::command(Path::new("sh"));
    cmd.arg("-c").arg(line);
    cmd
}

#[cfg(windows)]
fn shell(line: &str) -> tokio::process::Command {
    let mut cmd = cc::command(Path::new("cmd"));
    cmd.raw_arg(format!("/S /C \"{line}\""));
    cmd
}

#[tauri::command]
pub async fn run_widget(command: String, folder: Option<String>) -> AppResult<WidgetOutput> {
    if command.trim().is_empty() {
        return Err(AppError::invalid("Type a command first."));
    }
    let mut cmd = shell(&command);
    cmd.env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = folder
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .or_else(cc::home)
    {
        cmd.current_dir(dir);
    }
    let start = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::invalid(format!("Couldn't run it: {e}")))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let read = async {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let first = async {
            if let Some(o) = out {
                let _ = o.take(MOST).read_to_end(&mut a).await;
            }
        };
        let second = async {
            if let Some(e) = err {
                let _ = e.take(MOST).read_to_end(&mut b).await;
            }
        };
        tokio::join!(first, second);
        (a, b, child.wait().await.ok().and_then(|s| s.code()))
    };
    let result = tokio::time::timeout(LIMIT, read).await;
    let Ok((out, err, code)) = result else {
        cc::kill_tree(&child);
        return Err(AppError::invalid(format!(
            "It took longer than {} seconds, so it was stopped.",
            LIMIT.as_secs()
        )));
    };
    let text = String::from_utf8_lossy(if out.is_empty() { &err } else { &out });
    Ok(WidgetOutput {
        text: text.trim_end().to_string(),
        code,
        ms: start.elapsed().as_millis() as u64,
    })
}
