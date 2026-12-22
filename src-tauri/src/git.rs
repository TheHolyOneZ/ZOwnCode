use std::ffi::OsStr;
use std::path::Path;
use std::process::{Output, Stdio};
use std::time::Duration;

use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};

const OWN_SETTINGS: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
];

const CALM: &[&str] = &[
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.quotepath=false",
    "-c",
    "core.longpaths=true",
];

pub struct Call<'a> {
    pub dir: &'a Path,
    pub flags: &'a [String],
    pub env: &'a [(&'a str, &'a OsStr)],
    pub limit: Duration,
}

pub async fn output(call: &Call<'_>, args: &[&str], stdin: Option<Vec<u8>>) -> AppResult<Output> {
    let mut cmd = tokio::process::Command::new("git");
    if let Some(path) = crate::shellenv::path() {
        cmd.env("PATH", path);
    }
    for name in OWN_SETTINGS {
        cmd.env_remove(name);
    }
    cmd.args(call.flags)
        .args(CALM)
        .args(args)
        .current_dir(call.dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C")
        .envs(call.env.iter().copied())
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound && call.dir.is_dir() {
            AppError::invalid("Git isn't installed or isn't on the PATH.")
        } else {
            AppError::from(e)
        }
    })?;
    let input = child.stdin.take();
    let feed = async move {
        if let (Some(mut to), Some(bytes)) = (input, stdin) {
            let _ = to.write_all(&bytes).await;
        }
    };
    let work = async {
        let (_, out) = tokio::join!(feed, child.wait_with_output());
        out
    };
    Ok(tokio::time::timeout(call.limit, work)
        .await
        .map_err(|_| AppError::invalid("git took too long"))??)
}

pub fn problem(args: &[&str], out: &Output) -> AppError {
    AppError::invalid(format!(
        "git {}: {}",
        args.first().unwrap_or(&""),
        String::from_utf8_lossy(&out.stderr).trim()
    ))
}

pub async fn run(call: &Call<'_>, args: &[&str], stdin: Option<Vec<u8>>) -> AppResult<Vec<u8>> {
    let out = output(call, args, stdin).await?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(problem(args, &out))
    }
}

pub fn parts(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
}

pub fn joined(paths: impl IntoIterator<Item = String>) -> Vec<u8> {
    let mut out = Vec::new();
    for p in paths {
        out.extend_from_slice(p.as_bytes());
        out.push(0);
    }
    out
}
