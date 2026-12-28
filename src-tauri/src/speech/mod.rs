mod cut;
mod mic;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex as Lock, PoisonError};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::Value;
use tokio::net::TcpStream;
use tokio::process::Child;
use tokio::sync::{Mutex, mpsc};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::local::download::{self, Wanted};
use crate::local::engine::{self, Asset};
use crate::state::AppState;
use mic::{Heard, RATE};

const VERSION: &str = "v2.0.4";
const RELEASES: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";
const MODEL: &str = "https://huggingface.co/csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8/resolve/1b9656b62082e659d631466eedad15e7fa75b2e0";
const PROGRAM: &str = "sherpa-onnx-offline-websocket-server";
const START_LIMIT: Duration = Duration::from_secs(60);
const ANSWER_LIMIT: Duration = Duration::from_secs(60);
const REST_AFTER: Duration = Duration::from_secs(240);
const LEVEL_EVERY: Duration = Duration::from_millis(60);
const LONGEST: Duration = Duration::from_secs(15 * 60);
const CHUNK: usize = 64 * 1024;

const PARTS: [(&str, u64, &str); 4] = [
    (
        "encoder.int8.onnx",
        653_312_901,
        "75746d7d8c3c386eb12e4a853f97bc821c577f2635aba078777ed3466c5dfd2f",
    ),
    (
        "decoder.int8.onnx",
        11_845_274,
        "0222a86147299d4dee90edf95b6d13827edb42ad8b7c9cf0b2582f030937c0b5",
    ),
    (
        "joiner.int8.onnx",
        6_355_277,
        "cbd02f3696e9944970111fb439d9c3fd365a80374565f13f2b9c7007d253fc98",
    ),
    ("tokens.txt", 93_939, TOKENS),
];
const TOKENS: &str = "d58544679ea4bc6ac563d1f545eb7d474bd6cfa467f0a6e2c1dc1c7d37e3c35d";

fn build() -> Option<(&'static str, u64, &'static str)> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => (
            "linux-x64-shared-no-tts",
            41_877_951,
            "cfcec5d93bf52bd3d4653fe766a6cf6018ca2986563a4245617b9353c1eb1327",
        ),
        ("linux", "aarch64") => (
            "linux-aarch64-shared-cpu",
            43_867_763,
            "e17a7c8a8871863f7d6ea5521d33b1ac9700dbf5ee131772834fbe17a1eced4e",
        ),
        ("macos", _) => (
            "osx-universal2-shared-no-tts",
            63_946_322,
            "45b7e718e7cc33421b1f19351578b8fbe74badc7672e58eb1f61314254c93a0d",
        ),
        ("windows", "x86_64") => (
            "win-x64-shared-MT-Release-no-tts",
            32_427_158,
            "156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8",
        ),
        ("windows", "aarch64") => (
            "win-arm64-shared-MT-Release-no-tts",
            30_531_720,
            "ccf41308d53f7ffea7b17a8c41d8e0022b81be7500f80ed53b5bc01659414912",
        ),
        _ => return None,
    })
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct SpeechStatus {
    pub supported: bool,
    pub ready: bool,
    pub loading: bool,
    #[ts(type = "number")]
    pub size: u64,
    #[ts(type = "number")]
    pub have: u64,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SpeechEvent {
    Level { value: f32 },
    Working { left: u32 },
    Text { text: String },
    Done {},
    Failed { message: String },
}

fn folder(state: &AppState) -> PathBuf {
    engine::home(state).join("speech")
}

fn model_folder(state: &AppState) -> PathBuf {
    folder(state).join("parakeet-v3")
}

fn engine_folder(state: &AppState) -> PathBuf {
    folder(state).join(format!("engine-{}", VERSION.trim_start_matches('v')))
}

fn length(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

fn program(state: &AppState) -> Option<PathBuf> {
    engine::program_in(&engine_folder(state), PROGRAM)
}

fn model_ready(state: &AppState) -> bool {
    let dir = model_folder(state);
    PARTS
        .iter()
        .all(|(name, size, _)| length(&dir.join(name)) == *size)
}

static LOADING: LazyLock<Lock<Option<CancellationToken>>> = LazyLock::new(Lock::default);
static RUNNING: LazyLock<Lock<Option<CancellationToken>>> = LazyLock::new(Lock::default);
static SERVER: LazyLock<Mutex<Option<Server>>> = LazyLock::new(Mutex::default);

fn held<T>(m: &Lock<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn status(state: &AppState) -> SpeechStatus {
    let engine = build();
    let dir = model_folder(state);
    let have: u64 = PARTS
        .iter()
        .map(|(name, ..)| {
            let file = dir.join(name);
            length(&file).max(length(&download::partial(&file)))
        })
        .sum();
    let there = program(state).is_some();
    let program = engine.map_or(0, |(_, size, _)| size);
    SpeechStatus {
        supported: engine.is_some(),
        ready: there && model_ready(state),
        loading: held(&LOADING).is_some(),
        size: PARTS.iter().map(|(_, size, _)| size).sum::<u64>() + program,
        have: have + if there { program } else { 0 },
    }
}

pub async fn install(
    state: &Arc<AppState>,
    progress: impl Fn(u64, u64) + Send + Sync,
) -> AppResult<()> {
    let (name, engine_size, sum) = build().ok_or_else(|| {
        AppError::invalid("Voice input doesn't run on this kind of computer yet.")
    })?;
    let cancel = CancellationToken::new();
    {
        let mut now = held(&LOADING);
        if now.is_some() {
            return Err(AppError::invalid("This is already being downloaded."));
        }
        *now = Some(cancel.clone());
    }
    let work = async {
        let whole = status(state).size;
        crate::local::jobs::check_folder(engine::home(state).as_path(), whole)?;
        let mut before = 0;
        if program(state).is_none() {
            let file = format!("sherpa-onnx-{VERSION}-{name}.tar.bz2");
            let asset = Asset {
                url: format!("{RELEASES}/{VERSION}/{file}"),
                name: file,
                size: engine_size,
                sha256: Some(sum.to_string()),
            };
            std::fs::create_dir_all(folder(state))?;
            engine::unpack(
                &state.http,
                &[asset],
                &engine_folder(state),
                PROGRAM,
                &cancel,
                &mut |n, _| progress(n, whole),
            )
            .await?;
        }
        before += engine_size;
        for (name, size, sum) in PARTS {
            let want = Wanted {
                url: format!("{MODEL}/{name}"),
                to: model_folder(state).join(name),
                size,
                sha256: (!sum.is_empty()).then(|| sum.to_string()),
            };
            download::fetch(&state.http, &want, &cancel, &mut |n| {
                progress(before + n, whole)
            })
            .await?;
            before += size;
        }
        Ok(())
    };
    let done = work.await;
    *held(&LOADING) = None;
    done
}

pub fn stop_install() {
    if let Some(c) = &*held(&LOADING) {
        c.cancel();
    }
}

pub async fn remove(state: &AppState) -> AppResult<()> {
    stop_install();
    cancel();
    *SERVER.lock().await = None;
    let dir = folder(state);
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
    }
    Ok(())
}

struct Server {
    _child: Child,
    port: u16,
    used: Instant,
}

async fn start(state: &AppState) -> AppResult<Server> {
    let program = program(state)
        .filter(|_| model_ready(state))
        .ok_or_else(|| AppError::not_found("Voice input isn't set up yet."))?;
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let dir = model_folder(state);
    let threads = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 6));
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let mut cmd = crate::providers::claude_code::command(&program);
    cmd.current_dir(folder(state))
        .arg(format!("--port={port}"))
        .arg("--num-work-threads=1")
        .arg("--num-io-threads=1")
        .arg(format!("--num-threads={threads}"))
        .arg("--max-batch-size=1")
        .arg("--max-utterance-length=60")
        .arg(format!("--encoder={}", file("encoder.int8.onnx")))
        .arg(format!("--decoder={}", file("decoder.int8.onnx")))
        .arg(format!("--joiner={}", file("joiner.int8.onnx")))
        .arg(format!("--tokens={}", file("tokens.txt")))
        .arg("--model-type=nemo_transducer")
        .arg("--log-file=speech.log")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if cfg!(target_os = "linux")
        && let Some(lib) = program
            .parent()
            .and_then(Path::parent)
            .map(|p| p.join("lib"))
    {
        cmd.env("LD_LIBRARY_PATH", lib);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::provider(format!("Voice input couldn't start: {e}")))?;
    let end = Instant::now() + START_LIMIT;
    loop {
        if let Ok(Some(code)) = child.try_wait() {
            return Err(AppError::provider(format!(
                "Voice input stopped right away ({code})."
            )));
        }
        if TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            break;
        }
        if Instant::now() > end {
            return Err(AppError::provider("Voice input took too long to start."));
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    Ok(Server {
        _child: child,
        port,
        used: Instant::now(),
    })
}

async fn ready(state: &AppState) -> AppResult<u16> {
    let mut server = SERVER.lock().await;
    let gone = server
        .as_mut()
        .is_some_and(|s| !matches!(s._child.try_wait(), Ok(None)));
    if gone {
        *server = None;
    }
    if server.is_none() {
        *server = Some(start(state).await?);
        tokio::spawn(rest());
    }
    let s = server
        .as_mut()
        .ok_or_else(|| AppError::internal("no speech engine"))?;
    s.used = Instant::now();
    Ok(s.port)
}

async fn rest() {
    loop {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut server = SERVER.lock().await;
        match &*server {
            Some(s) if s.used.elapsed() > REST_AFTER && held(&RUNNING).is_none() => {
                *server = None;
                return;
            }
            Some(_) => {}
            None => return,
        }
    }
}

fn words(reply: &str) -> String {
    let text = serde_json::from_str::<Value>(reply)
        .ok()
        .and_then(|v| v["text"].as_str().map(str::to_owned))
        .unwrap_or_else(|| reply.to_string());
    text.trim().to_string()
}

async fn write_down(state: &AppState, sound: &[f32]) -> AppResult<String> {
    let port = ready(state).await?;
    let failed = |e: &dyn std::fmt::Display| AppError::provider(format!("Voice input failed: {e}"));
    let work = async {
        let stream = TcpStream::connect(("127.0.0.1", port)).await?;
        let (mut line, _) =
            tokio_tungstenite::client_async(format!("ws://127.0.0.1:{port}/"), stream)
                .await
                .map_err(|e| failed(&e))?;
        let mut bytes = Vec::with_capacity(8 + sound.len() * 4);
        bytes.extend_from_slice(&(RATE as i32).to_le_bytes());
        bytes.extend_from_slice(&((sound.len() * 4) as i32).to_le_bytes());
        for s in sound {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        for part in bytes.chunks(CHUNK) {
            line.send(Message::binary(part.to_vec()))
                .await
                .map_err(|e| failed(&e))?;
        }
        while let Some(m) = line.next().await {
            match m.map_err(|e| failed(&e))? {
                Message::Text(t) => {
                    let _ = line.send(Message::text("Done")).await;
                    return Ok(words(t.as_str()));
                }
                Message::Binary(b) => {
                    let _ = line.send(Message::text("Done")).await;
                    return Ok(words(&String::from_utf8_lossy(&b)));
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
        Err(AppError::provider("Voice input gave no answer."))
    };
    tokio::time::timeout(ANSWER_LIMIT, work)
        .await
        .unwrap_or_else(|_| Err(AppError::provider("Voice input took too long.")))
}

enum Next {
    Sound(Vec<f32>),
    End,
}

static ENDING: LazyLock<Lock<Option<CancellationToken>>> = LazyLock::new(Lock::default);

pub async fn listen(
    state: Arc<AppState>,
    tell: impl Fn(SpeechEvent) + Clone + Send + Sync + 'static,
) -> AppResult<()> {
    if !status(&state).ready {
        return Err(AppError::not_found("Voice input isn't set up yet."));
    }
    let (cancel, ending) = (CancellationToken::new(), CancellationToken::new());
    if let Some(old) = held(&RUNNING).replace(cancel.clone()) {
        old.cancel();
    }
    *held(&ENDING) = Some(ending.clone());
    let (hear, mut heard) = mpsc::unbounded_channel();
    let mic = match mic::open(hear).await {
        Ok(m) => m,
        Err(e) => {
            *held(&RUNNING) = None;
            return Err(e);
        }
    };
    let (queue, mut todo) = mpsc::unbounded_channel::<Next>();
    let left = Arc::new(std::sync::atomic::AtomicU32::new(0));

    let (say, waiting, over) = (tell.clone(), left.clone(), cancel.clone());
    let writer = state.clone();
    tokio::spawn(async move {
        use std::sync::atomic::Ordering::SeqCst;
        let warm = writer.clone();
        let warmed = tokio::spawn(async move { ready(&warm).await.map(|_| ()) });
        if let Ok(Err(e)) = warmed.await {
            say(SpeechEvent::Failed { message: e.message });
            over.cancel();
        }
        loop {
            let next = tokio::select! {
                _ = over.cancelled() => break,
                n = todo.recv() => n,
            };
            let Some(Next::Sound(sound)) = next else {
                break;
            };
            let result = tokio::select! {
                _ = over.cancelled() => break,
                r = write_down(&writer, &sound) => r,
            };
            let left = waiting.fetch_sub(1, SeqCst) - 1;
            match result {
                Ok(text) if text.is_empty() => {}
                Ok(text) => say(SpeechEvent::Text { text }),
                Err(e) => {
                    say(SpeechEvent::Failed { message: e.message });
                    break;
                }
            }
            say(SpeechEvent::Working { left });
        }
        over.cancel();
        let mut now = held(&RUNNING);
        if now.as_ref().is_some_and(CancellationToken::is_cancelled) {
            *now = None;
        }
        drop(now);
        say(SpeechEvent::Done {});
    });

    tokio::spawn(async move {
        use std::sync::atomic::Ordering::SeqCst;
        let _mic = mic;
        let mut cutter = cut::Cutter::default();
        let mut told = Instant::now();
        let end = tokio::time::Instant::now() + LONGEST;
        let send = |sound: Vec<f32>| {
            let n = left.fetch_add(1, SeqCst) + 1;
            tell(SpeechEvent::Working { left: n });
            let _ = queue.send(Next::Sound(sound));
        };
        loop {
            let got = tokio::select! {
                _ = cancel.cancelled() => return,
                _ = ending.cancelled() => break,
                _ = tokio::time::sleep_until(end) => break,
                h = heard.recv() => h,
            };
            match got {
                Some(Heard::Sound(s)) => {
                    cutter.push(&s).into_iter().for_each(&send);
                    if told.elapsed() >= LEVEL_EVERY {
                        told = Instant::now();
                        tell(SpeechEvent::Level {
                            value: cutter.level,
                        });
                    }
                }
                Some(Heard::Gone(why)) => {
                    tell(SpeechEvent::Failed {
                        message: format!("The microphone stopped: {why}"),
                    });
                    break;
                }
                None => break,
            }
        }
        while let Ok(Heard::Sound(s)) = heard.try_recv() {
            cutter.push(&s).into_iter().for_each(&send);
        }
        if let Some(s) = cutter.finish() {
            send(s);
        }
        let _ = queue.send(Next::End);
    });
    Ok(())
}

pub fn finish() {
    if let Some(c) = held(&ENDING).take() {
        c.cancel();
    }
}

pub fn cancel() {
    if let Some(c) = held(&RUNNING).take() {
        c.cancel();
    }
}

pub fn shutdown() {
    cancel();
    if let Ok(mut s) = SERVER.try_lock() {
        *s = None;
    }
}
