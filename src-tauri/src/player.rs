use std::collections::HashMap;
use std::io::SeekFrom;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::providers::claude_code as cc;

const HEAD_LIMIT: u64 = 16 * 1024;
const HEAD_TIME: Duration = Duration::from_secs(10);
const PROBE_TIME: Duration = Duration::from_secs(8);
const MAX_TO_CONVERT: u64 = 8 * 1024 * 1024 * 1024;
const VIDEO: [&str; 10] = [
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "ogv", "mpg", "mpeg", "wmv",
];
const SOUND: [&str; 9] = [
    "mp3", "m4a", "aac", "wav", "flac", "ogg", "oga", "opus", "weba",
];

pub fn plays(path: &Path) -> Option<bool> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        e if VIDEO.contains(&e) => Some(true),
        e if SOUND.contains(&e) => Some(false),
        _ => None,
    }
}

fn kind_of(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "ogv" => "video/ogg",
        "mpg" | "mpeg" => "video/mpeg",
        "wmv" => "video/x-ms-wmv",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "aac" => "audio/aac",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "weba" => "audio/webm",
        _ => "application/octet-stream",
    }
}

#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct MediaAbout {
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub artist: Option<String>,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Playable {
    pub url: String,
    pub video: bool,
    pub can_convert: bool,
}

struct Shared {
    path: PathBuf,
    users: usize,
    made: Option<PathBuf>,
    stop: CancellationToken,
}

#[derive(Default)]
struct Server {
    port: tokio::sync::OnceCell<u16>,
    files: Mutex<HashMap<String, Shared>>,
}

static SERVER: LazyLock<Arc<Server>> = LazyLock::new(Arc::default);

fn files() -> MutexGuard<'static, HashMap<String, Shared>> {
    SERVER.files.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key_of(path: &Path) -> Option<String> {
    files()
        .iter()
        .find(|(_, f)| f.path == path)
        .map(|(k, _)| k.clone())
}

async fn port() -> AppResult<u16> {
    SERVER
        .port
        .get_or_try_init(|| async {
            let listener = TcpListener::bind("127.0.0.1:0").await?;
            let port = listener.local_addr()?.port();
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    tokio::spawn(async move {
                        let _ = answer(stream, port).await;
                    });
                }
            });
            Ok::<_, AppError>(port)
        })
        .await
        .copied()
}

fn address(port: u16, key: &str) -> String {
    format!("http://127.0.0.1:{port}/{key}")
}

pub async fn open(path: &Path) -> AppResult<Playable> {
    let path = dunce::canonicalize(path)
        .map_err(|_| AppError::not_found(format!("{} is not there anymore.", path.display())))?;
    let video = plays(&path).ok_or_else(|| AppError::invalid("This file can't be played here."))?;
    let port = port().await?;
    let key = key_of(&path).unwrap_or_else(|| {
        format!("{}{}", crate::util::new_id(), crate::util::new_id()).replace('-', "")
    });
    files()
        .entry(key.clone())
        .or_insert_with(|| Shared {
            path,
            users: 0,
            made: None,
            stop: CancellationToken::new(),
        })
        .users += 1;
    Ok(Playable {
        url: address(port, &key),
        video,
        can_convert: tool("ffmpeg").is_some(),
    })
}

pub fn close(url: &str) {
    let key = url.rsplit('/').next().unwrap_or_default();
    let mut all = files();
    let Some(f) = all.get_mut(key) else { return };
    f.users = f.users.saturating_sub(1);
    if f.users == 0
        && let Some(f) = all.remove(key)
    {
        f.stop.cancel();
        if let Some(made) = f.made {
            let _ = std::fs::remove_file(made);
        }
    }
}

pub fn shutdown() {
    for (_, f) in files().drain() {
        f.stop.cancel();
        if let Some(made) = f.made {
            let _ = std::fs::remove_file(made);
        }
    }
}

fn tool(name: &str) -> Option<PathBuf> {
    cc::locate_bin("", name, &[])
}

async fn probe(path: &Path) -> Option<Value> {
    let mut cmd = cc::command(&tool("ffprobe")?);
    cmd.args([
        "-v",
        "quiet",
        "-print_format",
        "json",
        "-show_format",
        "-show_streams",
    ])
    .arg(path)
    .stdin(Stdio::null())
    .kill_on_drop(true);
    let out = tokio::time::timeout(PROBE_TIME, cmd.output())
        .await
        .ok()?
        .ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

fn number(v: &Value) -> Option<f64> {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| v.as_f64())
}

fn stream<'a>(v: &'a Value, kind: &str) -> Option<&'a Value> {
    v["streams"]
        .as_array()?
        .iter()
        .find(|s| s["codec_type"] == kind && s["disposition"]["attached_pic"] != 1)
}

pub async fn about(path: &Path) -> MediaAbout {
    let Some(v) = probe(path).await else {
        return MediaAbout::default();
    };
    let tag = |name: &str| {
        let tags = v["format"]["tags"].as_object()?;
        let (_, value) = tags.iter().find(|(k, _)| k.eq_ignore_ascii_case(name))?;
        value
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let mut details = Vec::new();
    if let Some(s) = stream(&v, "video") {
        if let (Some(w), Some(h)) = (s["width"].as_u64(), s["height"].as_u64()) {
            details.push(format!("{w} × {h}"));
        }
        let rate = s["avg_frame_rate"].as_str().and_then(|r| {
            let (a, b) = r.split_once('/')?;
            let (a, b) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
            (b > 0.0 && a > 0.0).then_some(a / b)
        });
        if let Some(rate) = rate {
            details.push(format!("{} fps", (rate * 100.0).round() / 100.0));
        }
        if let Some(name) = s["codec_name"].as_str() {
            details.push(name.to_uppercase());
        }
    }
    if let Some(s) = stream(&v, "audio") {
        if let Some(name) = s["codec_name"].as_str() {
            details.push(name.to_uppercase());
        }
        if let Some(rate) = number(&s["sample_rate"]) {
            details.push(format!("{} kHz", rate / 1000.0));
        }
    }
    if let Some(rate) = number(&v["format"]["bit_rate"]) {
        details.push(format!("{} kbit/s", (rate / 1000.0).round()));
    }
    MediaAbout {
        title: tag("title"),
        artist: tag("artist"),
        details,
    }
}

pub async fn convert(url: &str, tell: impl Fn(f64)) -> AppResult<String> {
    let key = url.rsplit('/').next().unwrap_or_default().to_string();
    let (path, stop, made) = files()
        .get(&key)
        .map(|f| (f.path.clone(), f.stop.clone(), f.made.clone()))
        .ok_or_else(|| AppError::not_found("This file was closed."))?;
    if made.is_some() {
        return Ok(address(port().await?, &key));
    }
    let bin = tool("ffmpeg").ok_or_else(|| {
        AppError::invalid("This format needs ffmpeg, and it isn't installed on this computer.")
    })?;
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_TO_CONVERT) {
        return Err(AppError::invalid("This file is too large to convert here."));
    }
    let info = probe(&path).await.unwrap_or_default();
    let length = number(&info["format"]["duration"]).unwrap_or(0.0);
    let codec = |kind: &str| {
        stream(&info, kind)
            .and_then(|s| s["codec_name"].as_str())
            .unwrap_or_default()
            .to_string()
    };
    let video = plays(&path) == Some(true) && !codec("video").is_empty();
    let to = std::env::temp_dir().join(format!(
        "zowncode-play-{key}.{}",
        if video { "mp4" } else { "m4a" }
    ));
    let mut cmd = cc::command(&bin);
    cmd.args(["-y", "-v", "error", "-nostdin", "-progress", "pipe:1", "-i"])
        .arg(&path);
    if video {
        cmd.args(["-map", "0:v:0", "-map", "0:a:0?", "-c:v"]);
        if codec("video") == "h264" {
            cmd.arg("copy");
        } else {
            cmd.args([
                "libx264", "-preset", "veryfast", "-crf", "21", "-pix_fmt", "yuv420p",
            ]);
        }
    } else {
        cmd.args(["-map", "0:a:0", "-vn"]);
    }
    if matches!(codec("audio").as_str(), "aac" | "mp3") {
        cmd.args(["-c:a", "copy"]);
    } else {
        cmd.args(["-c:a", "aac", "-b:a", "192k"]);
    }
    cmd.args(["-sn", "-dn", "-movflags", "+faststart"])
        .arg(&to)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::invalid(format!("Couldn't start ffmpeg: {e}")))?;
    let out = child.stdout.take();
    let work = async {
        if let Some(out) = out {
            let mut lines = BufReader::new(out).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let done = l
                    .strip_prefix("out_time_us=")
                    .and_then(|t| t.parse::<f64>().ok());
                if let Some(done) = done.filter(|_| length > 0.0) {
                    tell((done / 1_000_000.0 / length).clamp(0.0, 1.0));
                }
            }
        }
        child.wait().await
    };
    let done = tokio::select! {
        r = work => r.is_ok_and(|s| s.success()),
        _ = stop.cancelled() => false,
    };
    let kept = done
        && files()
            .get_mut(&key)
            .map(|f| f.made = Some(to.clone()))
            .is_some();
    if !kept {
        let _ = std::fs::remove_file(&to);
        return Err(AppError::invalid("This file couldn't be converted."));
    }
    Ok(address(port().await?, &key))
}

fn range(header: &str, size: u64) -> Option<(u64, u64)> {
    let (from, to) = header.strip_prefix("bytes=")?.split_once('-')?;
    let last = size.checked_sub(1)?;
    let (from, to) = match (from.parse::<u64>(), to.parse::<u64>()) {
        (Ok(a), Ok(b)) => (a, b.min(last)),
        (Ok(a), Err(_)) => (a, last),
        (Err(_), Ok(n)) => (size.saturating_sub(n), last),
        _ => return None,
    };
    (from <= to).then_some((from, to))
}

async fn answer(mut stream: TcpStream, port: u16) -> std::io::Result<()> {
    let mut first = String::new();
    let (mut host, mut wanted) = (String::new(), String::new());
    let read = async {
        let mut lines = BufReader::new((&mut stream).take(HEAD_LIMIT)).lines();
        while let Some(line) = lines.next_line().await? {
            if line.is_empty() {
                break;
            }
            if first.is_empty() {
                first = line;
                continue;
            }
            if let Some((name, value)) = line.split_once(':') {
                match name.trim().to_ascii_lowercase().as_str() {
                    "host" => host = value.trim().to_string(),
                    "range" => wanted = value.trim().to_string(),
                    _ => {}
                }
            }
        }
        Ok::<_, std::io::Error>(())
    };
    tokio::time::timeout(HEAD_TIME, read)
        .await
        .unwrap_or(Ok(()))?;
    let mut words = first.split(' ');
    let (method, target) = (
        words.next().unwrap_or_default(),
        words.next().unwrap_or_default(),
    );
    let key = target
        .trim_start_matches('/')
        .split('?')
        .next()
        .unwrap_or_default();
    let path = files()
        .get(key)
        .map(|f| f.made.clone().unwrap_or_else(|| f.path.clone()));
    let ours = host == format!("127.0.0.1:{port}");
    let open = match path.filter(|_| ours && matches!(method, "GET" | "HEAD")) {
        Some(p) => tokio::fs::File::open(&p).await.ok().map(|f| (p, f)),
        None => None,
    };
    let Some((path, mut file)) = open else {
        let text = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        stream.write_all(text.as_bytes()).await?;
        return stream.shutdown().await;
    };
    let size = file.metadata().await?.len();
    let part = range(&wanted, size);
    let (from, to) = part.unwrap_or((0, size.saturating_sub(1)));
    let length = if size == 0 { 0 } else { to - from + 1 };
    let mut head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        if part.is_some() {
            "206 Partial Content"
        } else {
            "200 OK"
        },
        kind_of(&path),
    );
    if part.is_some() {
        head.push_str(&format!("Content-Range: bytes {from}-{to}/{size}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    if method == "GET" {
        file.seek(SeekFrom::Start(from)).await?;
        tokio::io::copy(&mut file.take(length), &mut stream).await?;
    }
    stream.shutdown().await
}
