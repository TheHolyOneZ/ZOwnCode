use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Child;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::download::{self, Wanted};
use super::hardware::{GpuMaker, Hardware};
use super::library::{self, Installed};
use crate::error::{AppError, AppResult};
use crate::providers::claude_code as cc;
use crate::state::AppState;
use crate::util::now_ms;

const RELEASES: &str = "https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=8";
const SETTING: &str = "local.engine";
const BACKEND: &str = "local.backend";
const FRESH: i64 = 14 * 24 * 60 * 60 * 1000;
const IDLE_SECS: u32 = 600;
pub const TOO_OLD: &str = "This model is newer than the installed engine.";
const LOAD_LIMIT: Duration = Duration::from_secs(900);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Backend {
    Vulkan,
    Cuda,
    Rocm,
    Metal,
    Cpu,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Engine {
    tag: String,
    backend: Backend,
    program: PathBuf,
    at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

struct Running {
    child: Child,
    url: String,
    key: String,
    preset: String,
    program: PathBuf,
}

static RUNNING: LazyLock<Mutex<Option<Running>>> = LazyLock::new(Mutex::default);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub fn choices(hw: &Hardware, os: &str, arch: &str) -> Vec<Backend> {
    if os == "macos" {
        return if arch == "aarch64" {
            vec![Backend::Metal]
        } else {
            Vec::new()
        };
    }
    let Some(gpu) = &hw.gpu else {
        return vec![Backend::Cpu];
    };
    let mut out = vec![Backend::Vulkan];
    match gpu.maker {
        GpuMaker::Nvidia if arch == "x86_64" => out.push(Backend::Cuda),
        GpuMaker::Amd if arch == "x86_64" && os == "windows" => out.push(Backend::Rocm),
        _ => {}
    }
    out.push(Backend::Cpu);
    out
}

pub fn options(hw: &Hardware) -> Vec<Backend> {
    choices(hw, std::env::consts::OS, std::env::consts::ARCH)
}

pub fn chosen(state: &AppState, hw: &Hardware) -> AppResult<Backend> {
    let list = options(hw);
    let wish = state.db.get_setting::<Backend>(BACKEND).ok().flatten();
    wish.filter(|b| list.contains(b))
        .or_else(|| list.first().copied())
        .ok_or_else(|| {
            AppError::invalid(
                "Local models need a Mac with an Apple chip. On this Mac you can use Ollama instead.",
            )
        })
}

pub fn choose(state: &AppState, backend: Backend) -> AppResult<()> {
    state.db.set_setting(BACKEND, &backend)
}

pub fn pick(assets: &[Asset], backend: Backend, os: &str, arch: &str) -> Option<Vec<Asset>> {
    let cpu = match arch {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    let (system, end) = match os {
        "windows" => ("win", "zip"),
        "macos" => ("macos", "tar.gz"),
        _ => ("ubuntu", "tar.gz"),
    };
    let named = |start: &str, middle: &str| {
        let tail = format!("-{cpu}.{end}");
        let mut hits: Vec<&Asset> = assets
            .iter()
            .filter(|a| {
                a.name.starts_with(start) && a.name.contains(middle) && a.name.ends_with(&tail)
            })
            .collect();
        hits.sort_by(|a, b| a.name.cmp(&b.name));
        hits.first().map(|a| (*a).clone())
    };
    let exact = |middle: &str| {
        let tail = format!("-bin-{system}{middle}-{cpu}.{end}");
        assets
            .iter()
            .find(|a| a.name.starts_with("llama-") && a.name.ends_with(&tail))
            .cloned()
    };
    match backend {
        Backend::Metal => exact("").map(|a| vec![a]),
        Backend::Vulkan => exact("-vulkan").map(|a| vec![a]),
        Backend::Cpu if os == "windows" => exact("-cpu").map(|a| vec![a]),
        Backend::Cpu => exact("").map(|a| vec![a]),
        Backend::Rocm => named("llama-", &format!("-bin-{system}-rocm-")).map(|a| vec![a]),
        Backend::Cuda => {
            let main = named("llama-", &format!("-bin-{system}-cuda-"))?;
            let at = main.name.find("-cuda-")?;
            let libs = assets
                .iter()
                .find(|a| a.name.starts_with("cudart-") && a.name.ends_with(&main.name[at..]))?;
            Some(vec![main.clone(), libs.clone()])
        }
    }
}

pub fn assets(release: &Value) -> Vec<Asset> {
    release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| {
            let url = a["browser_download_url"].as_str()?;
            if !url.starts_with("https://github.com/") {
                return None;
            }
            Some(Asset {
                name: a["name"].as_str()?.into(),
                url: url.into(),
                size: a["size"].as_u64().unwrap_or(0),
                sha256: a["digest"]
                    .as_str()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(str::to_owned),
            })
        })
        .collect()
}

pub async fn releases(http: &reqwest::Client, url: &str) -> AppResult<Vec<Value>> {
    let offline = || {
        AppError::network("Couldn't reach GitHub, where the engine comes from. Try again later.")
    };
    let reply = http
        .get(url)
        .header("accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(25))
        .send()
        .await
        .map_err(|_| offline())?;
    if !reply.status().is_success() {
        return Err(offline());
    }
    reply.json().await.map_err(|_| offline())
}

fn installed(state: &AppState) -> Option<Engine> {
    kept(state, SETTING)
}

fn kept(state: &AppState, setting: &str) -> Option<Engine> {
    state
        .db
        .get_setting::<Engine>(setting)
        .ok()
        .flatten()
        .filter(|e| e.program.is_file())
}

pub fn version(state: &AppState) -> Option<String> {
    installed(state).map(|e| e.tag)
}

pub fn home(state: &AppState) -> PathBuf {
    state.data_dir.join("engines")
}

pub fn program_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    ignore::WalkBuilder::new(dir)
        .standard_filters(false)
        .max_depth(Some(4))
        .build()
        .flatten()
        .map(ignore::DirEntry::into_path)
        .find(|p| p.is_file() && p.file_name().is_some_and(|n| n == file.as_str()))
}

pub async fn unpack(
    http: &reqwest::Client,
    parts: &[Asset],
    dir: &Path,
    program: &str,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> AppResult<PathBuf> {
    let whole: u64 = parts.iter().map(|a| a.size).sum();
    let fresh = dir.with_extension("new");
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh)?;
    let mut before = 0;
    for a in parts {
        let want = Wanted {
            url: a.url.clone(),
            to: fresh.join(&a.name),
            size: a.size,
            sha256: a.sha256.clone(),
        };
        download::fetch(http, &want, cancel, &mut |n| progress(before + n, whole)).await?;
        before += a.size;
        let (name, file, into) = (a.name.clone(), want.to.clone(), fresh.clone());
        tokio::task::spawn_blocking(move || -> AppResult<()> {
            crate::acp::registry::extract(&name, &file, &into, &file)?;
            let _ = std::fs::remove_file(&file);
            Ok(())
        })
        .await
        .map_err(|e| AppError::internal(e.to_string()))??;
    }
    let found = program_in(&fresh, program)
        .ok_or_else(|| AppError::provider("The engine's download is missing its program."))?;
    let inner = found
        .strip_prefix(&fresh)
        .map_err(|e| AppError::internal(e.to_string()))?
        .to_path_buf();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&found, std::fs::Permissions::from_mode(0o755))?;
    }
    if parts.len() > 1
        && let Some(home) = found.parent()
    {
        gather(&fresh, home)?;
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::rename(&fresh, dir)?;
    Ok(dir.join(inner))
}

fn gather(from: &Path, to: &Path) -> AppResult<()> {
    let files: Vec<PathBuf> = ignore::WalkBuilder::new(from)
        .standard_filters(false)
        .build()
        .flatten()
        .map(ignore::DirEntry::into_path)
        .filter(|p| !p.is_dir() && p.parent() != Some(to))
        .collect();
    for f in files {
        if let Some(name) = f.file_name()
            && !to.join(name).exists()
        {
            std::fs::rename(&f, to.join(name))?;
        }
    }
    Ok(())
}

type Pick = fn(&[Asset], Backend, &str, &str) -> Option<Vec<Asset>>;

pub struct Source {
    pub setting: &'static str,
    pub releases: &'static str,
    pub prefix: &'static str,
    pub program: &'static str,
    pub pick: Pick,
}

const TALK: Source = Source {
    setting: SETTING,
    releases: RELEASES,
    prefix: "llama",
    program: "llama-server",
    pick,
};

pub async fn install(
    state: &Arc<AppState>,
    renew: bool,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> AppResult<()> {
    let backend = chosen(state, &super::hardware::look())?;
    install_from(state, &TALK, backend, renew, cancel, progress).await
}

pub fn installed_from(state: &AppState, source: &Source) -> Option<PathBuf> {
    kept(state, source.setting).map(|e| e.program)
}

pub fn backend_from(state: &AppState, source: &Source) -> Option<Backend> {
    kept(state, source.setting).map(|e| e.backend)
}

pub async fn install_from(
    state: &Arc<AppState>,
    source: &Source,
    backend: Backend,
    renew: bool,
    cancel: &CancellationToken,
    progress: &mut (dyn FnMut(u64, u64) + Send),
) -> AppResult<()> {
    let have = kept(state, source.setting).filter(|e| e.backend == backend);
    if let Some(e) = &have
        && !renew
        && now_ms() - e.at < FRESH
    {
        return Ok(());
    }
    let list = match releases(&state.http, source.releases).await {
        Ok(l) => l,
        Err(_) if have.is_some() && !renew => return Ok(()),
        Err(e) => return Err(e),
    };
    let found = list.iter().find_map(|r| {
        let parts = (source.pick)(
            &assets(r),
            backend,
            std::env::consts::OS,
            std::env::consts::ARCH,
        )?;
        Some((r["tag_name"].as_str()?.to_string(), parts))
    });
    let Some((tag, parts)) = found else {
        return Err(AppError::invalid(
            "There is no engine for this kind of computer yet.",
        ));
    };
    if let Some(mut e) = have.clone().filter(|e| e.tag == tag) {
        e.at = now_ms();
        return state.db.set_setting(source.setting, &e);
    }
    let kind = serde_json::to_value(backend)?;
    let safe: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    let dir = home(state).join(format!(
        "{}-{safe}-{}",
        source.prefix,
        kind.as_str().unwrap_or("x")
    ));
    if source.setting == SETTING {
        stop().await;
    }
    let program = unpack(&state.http, &parts, &dir, source.program, cancel, progress).await?;
    if let Some(old) = kept(state, source.setting).filter(|o| !o.program.starts_with(&dir))
        && let Ok(inside) = old.program.strip_prefix(home(state))
        && let Some(top) = inside.components().next()
    {
        let _ = std::fs::remove_dir_all(home(state).join(top));
    }
    state.db.set_setting(
        source.setting,
        &Engine {
            tag,
            backend,
            program,
            at: now_ms(),
        },
    )
}

fn preset(models: &[Installed], window: impl Fn(&str) -> i64) -> String {
    let mut out = format!("version = 1\n\n[*]\nsleep-idle-seconds = {IDLE_SECS}\n");
    for m in models.iter().filter(|m| m.path().is_file()) {
        out.push_str(&format!(
            "\n[{}]\nmodel = {}\nc = {}\n",
            m.id,
            m.path().display(),
            window(&m.id)
        ));
        if let Some(eyes) = &m.eyes {
            out.push_str(&format!(
                "mmproj = {}\n",
                Path::new(&m.folder).join(eyes).display()
            ));
        }
    }
    out
}

fn current_preset(state: &AppState) -> String {
    let known = state.db.list_models().unwrap_or_default();
    preset(&library::list(&state.db), |id| {
        known
            .iter()
            .find(|m| m.provider_id == super::PROVIDER_ID && m.model_id == id)
            .map_or(16_384, |m| m.context_window)
    })
}

fn pid_file(state: &AppState) -> PathBuf {
    home(state).join("engine.pid")
}

pub fn clear_leftover(state: &AppState) {
    let file = pid_file(state);
    let Some(pid) = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
    else {
        return;
    };
    let _ = std::fs::remove_file(&file);
    let pid = sysinfo::Pid::from_u32(pid);
    let Ok(mut sys) = sysinfo::System::new() else {
        return;
    };
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
    );
    let ours = dunce::canonicalize(home(state)).ok();
    if let Some(p) = sys.process(pid)
        && let (Some(exe), Some(ours)) = (p.exe(), ours)
        && exe.starts_with(ours)
    {
        log::info!("stopping a model engine left over from an earlier session");
        if p.kill_with(sysinfo::Signal::Term).is_none() {
            p.kill();
        }
    }
}

fn alive(r: &mut Running) -> bool {
    matches!(r.child.try_wait(), Ok(None))
}

pub async fn ready(state: &Arc<AppState>) -> AppResult<(String, String)> {
    let mut slot = RUNNING.lock().await;
    let engine = installed(state).ok_or_else(|| {
        AppError::not_found("The engine for local models is missing. Open Models and install it.")
    })?;
    let wanted = current_preset(state);
    let file = home(state).join("models.ini");
    if let Some(r) = slot.as_mut()
        && alive(r)
        && r.program == engine.program
    {
        if r.preset != wanted {
            cc::write_private(&file, &wanted)?;
            call(state, &r.url, &r.key, "models?reload=1", None).await?;
            r.preset = wanted;
        }
        return Ok((r.url.clone(), r.key.clone()));
    }
    if let Some(old) = slot.take() {
        end(old).await;
    }
    clear_leftover(state);
    cc::write_private(&file, &wanted)?;
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let key = uuid::Uuid::new_v4().simple().to_string();
    let key_file = home(state).join("key");
    cc::write_private(&key_file, &key)?;
    let log = std::fs::File::create(log_file(state))?;
    let mut cmd = cc::command(&engine.program);
    cmd.args(["--host", "127.0.0.1", "--port", &port.to_string()])
        .args(["--models-max", "1", "--no-ui"])
        .arg("--api-key-file")
        .arg(&key_file)
        .arg("--models-preset")
        .arg(&file)
        .env("LLAMA_CACHE", home(state).join("cache"))
        .current_dir(home(state))
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .kill_on_drop(true);
    let child = cmd
        .spawn()
        .map_err(|e| AppError::provider(format!("The engine couldn't be started: {e}")))?;
    if let Some(pid) = child.id() {
        std::fs::write(pid_file(state), pid.to_string())?;
    }
    let mut fresh = Running {
        child,
        url: format!("http://127.0.0.1:{port}"),
        key,
        preset: wanted,
        program: engine.program,
    };
    let started = Instant::now();
    loop {
        if call(state, &fresh.url, &fresh.key, "health", None)
            .await
            .is_ok()
        {
            break;
        }
        if !alive(&mut fresh) || started.elapsed() > Duration::from_secs(30) {
            end(fresh).await;
            return Err(AppError::provider(why(state).unwrap_or_else(|| {
                "The engine for local models didn't start. Try installing it again under Models."
                    .into()
            })));
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    let out = (fresh.url.clone(), fresh.key.clone());
    *slot = Some(fresh);
    Ok(out)
}

async fn call(
    state: &AppState,
    url: &str,
    key: &str,
    path: &str,
    body: Option<Value>,
) -> AppResult<Value> {
    let address = format!("{url}/{path}");
    let ask = match &body {
        Some(b) => state.http.post(address).json(b),
        None => state.http.get(address),
    };
    let reply = ask
        .bearer_auth(key)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::network(e.without_url().to_string()))?;
    let good = reply.status().is_success();
    let v: Value = reply.json().await.unwrap_or(Value::Null);
    if good {
        return Ok(v);
    }
    Err(AppError::provider(
        v["error"]["message"]
            .as_str()
            .unwrap_or("The engine refused the request.")
            .to_string(),
    ))
}

async fn status(state: &AppState, url: &str, key: &str, model: &str) -> AppResult<Value> {
    let v = call(state, url, key, "models", None).await?;
    Ok(v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|m| m["id"] == model)
        .map(|m| m["status"].clone())
        .unwrap_or(Value::Null))
}

pub async fn is_loaded(state: &Arc<AppState>, model: &str) -> bool {
    let place = {
        let mut slot = RUNNING.lock().await;
        let wanted = current_preset(state);
        slot.as_mut()
            .filter(|r| r.preset == wanted)
            .map(|r| (r.url.clone(), r.key.clone()))
    };
    let Some((url, key)) = place else {
        return false;
    };
    status(state, &url, &key, model)
        .await
        .is_ok_and(|s| s["value"] == "loaded")
}

pub async fn loaded(state: &Arc<AppState>) -> Vec<String> {
    let place = RUNNING
        .lock()
        .await
        .as_ref()
        .map(|r| (r.url.clone(), r.key.clone()));
    let Some((url, key)) = place else {
        return Vec::new();
    };
    let Ok(v) = call(state, &url, &key, "models", None).await else {
        return Vec::new();
    };
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["status"]["value"] == "loaded" || m["status"]["value"] == "loading")
        .filter_map(|m| m["id"].as_str().map(str::to_owned))
        .collect()
}

pub async fn load(state: &Arc<AppState>, model: &str) -> AppResult<()> {
    let (url, key) = ready(state).await?;
    let now = status(state, &url, &key, model).await?;
    if now["value"] == "unloaded" {
        call(
            state,
            &url,
            &key,
            "models/load",
            Some(json!({ "model": model })),
        )
        .await?;
    } else if now["value"] == "loaded" || now["value"] == "sleeping" {
        return Ok(());
    }
    let started = Instant::now();
    loop {
        let now = status(state, &url, &key, model).await?;
        match now["value"].as_str() {
            Some("loaded" | "sleeping") => return Ok(()),
            Some("unloaded") if now["failed"] == true => {
                return Err(AppError::provider(why(state).unwrap_or_else(|| {
                    "The model couldn't be loaded. Try a smaller version of it.".into()
                })));
            }
            _ if started.elapsed() > LOAD_LIMIT => {
                return Err(AppError::network("Loading the model took too long."));
            }
            _ => tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
}

fn log_file(state: &AppState) -> PathBuf {
    home(state).join("engine.log")
}

fn why(state: &AppState) -> Option<String> {
    let text = std::fs::read(log_file(state)).ok()?;
    reason(&String::from_utf8_lossy(
        &text[text.len().saturating_sub(24_000)..],
    ))
}

fn reason(log: &str) -> Option<String> {
    let l = log.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    if has(&["unknown model architecture", "unknown architecture"]) {
        return Some(format!(
            "{TOO_OLD} Update the engine under Models, then try again."
        ));
    }
    if has(&[
        "out of memory",
        "outofdevicememory",
        "failed to allocate",
        "unable to allocate",
        "insufficient memory",
    ]) {
        return Some(
            "There isn't enough free memory for this model. Close other programs, choose a smaller limit with /context, or take a smaller version."
                .into(),
        );
    }
    if has(&[
        "invalid magic",
        "tensor 'blk",
        "is corrupted",
        "not within the file bounds",
    ]) {
        return Some("The model file is damaged. Remove it and install it again.".into());
    }
    None
}

pub fn explain(e: AppError) -> AppError {
    let Ok(state) = super::state() else { return e };
    match why(state) {
        Some(reason) if e.message.contains("500") || e.message.contains("load") => {
            AppError::new(e.kind, reason)
        }
        _ => e,
    }
}

async fn end(mut r: Running) {
    if !alive(&mut r) {
        return;
    }
    ask_to_stop(&r.child);
    if tokio::time::timeout(Duration::from_secs(6), r.child.wait())
        .await
        .is_err()
    {
        let _ = r.child.start_kill();
        let _ = r.child.wait().await;
    }
}

fn ask_to_stop(child: &Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id() {
        unsafe { libc::kill(pid as i32, libc::SIGTERM) };
    }
    #[cfg(not(unix))]
    cc::kill_tree(child);
}

pub async fn make_room() {
    if ACTIVE.load(Ordering::SeqCst) == 0 {
        stop().await;
    }
}

pub struct Busy;

impl Busy {
    pub fn start() -> Self {
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

pub async fn stop() {
    let old = RUNNING.lock().await.take();
    if let Some(r) = old {
        end(r).await;
    }
}

pub fn shutdown() {
    tauri::async_runtime::block_on(async {
        let _ = tokio::time::timeout(Duration::from_secs(8), stop()).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::hardware::tests::card;

    const NAMES: &[&str] = &[
        "cudart-llama-b13598-bin-ubuntu-cuda-12.8-x64.tar.gz",
        "cudart-llama-b13598-bin-ubuntu-cuda-13.5-x64.tar.gz",
        "cudart-llama-bin-win-cuda-12.4-x64.zip",
        "cudart-llama-bin-win-cuda-13.5-x64.zip",
        "llama-b13598-bin-macos-arm64.tar.gz",
        "llama-b13598-bin-ubuntu-arm64.tar.gz",
        "llama-b13598-bin-ubuntu-cuda-12.8-x64.tar.gz",
        "llama-b13598-bin-ubuntu-cuda-13.5-x64.tar.gz",
        "llama-b13598-bin-ubuntu-openvino-2026.5.1-x64.tar.gz",
        "llama-b13598-bin-ubuntu-vulkan-arm64.tar.gz",
        "llama-b13598-bin-ubuntu-vulkan-x64.tar.gz",
        "llama-b13598-bin-ubuntu-x64.tar.gz",
        "llama-b13598-bin-win-cpu-x64.zip",
        "llama-b13598-bin-win-cuda-12.4-x64.zip",
        "llama-b13598-bin-win-cuda-13.5-x64.zip",
        "llama-b13598-bin-win-rocm-10.0-x64.zip",
        "llama-b13598-bin-win-vulkan-x64.zip",
        "llama-b13598-ui.tar.gz",
    ];

    #[test]
    fn every_computer_gets_the_right_engine() {
        let all: Vec<Asset> = NAMES
            .iter()
            .map(|n| Asset {
                name: (*n).into(),
                url: String::new(),
                size: 1,
                sha256: None,
            })
            .collect();
        let names = |b, os, arch| {
            pick(&all, b, os, arch)
                .unwrap_or_default()
                .into_iter()
                .map(|a| a.name.replace("llama-b13598-bin-", ""))
                .collect::<Vec<_>>()
        };
        use Backend::*;
        assert_eq!(
            names(Vulkan, "linux", "x86_64"),
            ["ubuntu-vulkan-x64.tar.gz"]
        );
        assert_eq!(
            names(Vulkan, "linux", "aarch64"),
            ["ubuntu-vulkan-arm64.tar.gz"]
        );
        assert_eq!(names(Cpu, "linux", "x86_64"), ["ubuntu-x64.tar.gz"]);
        assert_eq!(names(Cpu, "windows", "x86_64"), ["win-cpu-x64.zip"]);
        assert_eq!(names(Rocm, "windows", "x86_64"), ["win-rocm-10.0-x64.zip"]);
        assert_eq!(names(Metal, "macos", "aarch64"), ["macos-arm64.tar.gz"]);
        assert_eq!(
            names(Cuda, "windows", "x86_64"),
            [
                "win-cuda-12.4-x64.zip",
                "cudart-llama-bin-win-cuda-12.4-x64.zip"
            ]
        );
        assert_eq!(names(Cuda, "linux", "x86_64").len(), 2);
        assert!(names(Rocm, "linux", "x86_64").is_empty());
    }

    #[test]
    fn offers_what_the_card_can_do() {
        let pc = card(12, 32);
        assert_eq!(
            choices(&pc, "linux", "x86_64"),
            [Backend::Vulkan, Backend::Cpu]
        );
        assert_eq!(
            choices(&pc, "windows", "x86_64"),
            [Backend::Vulkan, Backend::Rocm, Backend::Cpu]
        );
        assert!(choices(&pc, "macos", "x86_64").is_empty());
    }

    #[test]
    fn the_preset_lists_what_is_there() {
        let dir = std::env::temp_dir().join(format!("zown-eng-{}", crate::util::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("small.gguf"), "x").unwrap();
        let mut m = library::tests::sample(&dir);
        m.eyes = Some("mmproj.gguf".into());
        let gone = Installed {
            id: "gone".into(),
            files: vec!["gone.gguf".into()],
            ..m.clone()
        };
        let text = preset(&[m, gone], |_| 32_768);
        assert!(text.contains("[small-one-q4_k_m]\nmodel = "));
        assert!(text.contains("small.gguf\nc = 32768\nmmproj = "));
        assert!(!text.contains("gone"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn failures_are_explained() {
        let old = reason("error loading model: unknown model architecture: 'qwen9'").unwrap();
        assert!(old.contains("newer than the installed engine"));
        let full =
            reason("ggml_vulkan: vk::Device::allocateMemory: ErrorOutOfDeviceMemory").unwrap();
        assert!(full.contains("enough free memory"));
        assert!(reason("all good").is_none());
    }
}

#[cfg(test)]
mod live {
    use super::*;
    use crate::domain::{Effort, ModelOverride};
    use crate::providers::StreamEvent;

    #[tokio::test]
    #[ignore = "needs ZOWN_TEST_MODEL (a .gguf file) and ZOWN_TEST_ENGINE (llama-server)"]
    async fn a_real_model_answers() {
        let file = PathBuf::from(std::env::var("ZOWN_TEST_MODEL").unwrap());
        let program = PathBuf::from(std::env::var("ZOWN_TEST_ENGINE").unwrap());
        let root = std::env::temp_dir().join(format!("zown-live-{}", crate::util::new_id()));
        let state = Arc::new(AppState::new(root.clone()).unwrap());
        super::super::init(&state);
        std::fs::create_dir_all(home(&state)).unwrap();
        let head = super::super::gguf::open(&file).unwrap();
        eprintln!(
            "{} {} {} per token {}",
            head.arch,
            head.name,
            head.context,
            head.bytes_per_token()
        );
        assert!(head.context > 0 && head.thinks() && head.calls_tools());
        state
            .db
            .set_setting(
                SETTING,
                &Engine {
                    tag: "test".into(),
                    backend: Backend::Vulkan,
                    program,
                    at: now_ms(),
                },
            )
            .unwrap();
        library::add(
            &state,
            Installed {
                folder: file.parent().unwrap().to_string_lossy().into_owned(),
                files: vec![file.file_name().unwrap().to_string_lossy().into_owned()],
                size: std::fs::metadata(&file).unwrap().len(),
                max_context: head.context,
                per_token: head.bytes_per_token(),
                own_file: true,
                ..library::tests::sample(&root)
            },
        )
        .unwrap();
        let id = "small-one-q4_k_m";
        eprintln!("hardware {:?}", crate::local::hardware::look());
        eprintln!("places {:#?}", crate::local::hardware::places());
        eprintln!(
            "window {}",
            state.db.list_models().unwrap()[0].context_window
        );

        let started = Instant::now();
        load(&state, id).await.unwrap();
        eprintln!("loaded in {:?}", started.elapsed());
        assert!(is_loaded(&state, id).await);
        assert_eq!(loaded(&state).await, [id]);

        for effort in [Effort::Off, Effort::High] {
            let cfg = state.provider_config(super::super::PROVIDER_ID).unwrap();
            let mut req = crate::providers::golden::request(id);
            req.effort = effort;
            req.max_tokens = 400;
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let done = super::super::stream(&state.http, &cfg, &req, tx).await;
            let (mut text, mut thought) = (String::new(), String::new());
            while let Ok(ev) = rx.try_recv() {
                match ev {
                    StreamEvent::Text(t) => text.push_str(&t),
                    StreamEvent::Thinking(t) => thought.push_str(&t),
                    StreamEvent::Usage(u) => eprintln!("{u:?}"),
                    _ => {}
                }
            }
            eprintln!(
                "{effort:?}: {done:?} thought {} text {text:?}",
                thought.len()
            );
            done.unwrap();
            assert_eq!(thought.is_empty(), effort == Effort::Off);
        }

        let custom = ModelOverride {
            context_window: Some(8_192),
            ..Default::default()
        };
        state
            .db
            .set_model_override(super::super::PROVIDER_ID, id, Some(&custom))
            .unwrap();
        assert!(!is_loaded(&state, id).await);
        let started = Instant::now();
        load(&state, id).await.unwrap();
        let (url, key) = ready(&state).await.unwrap();
        let now = status(&state, &url, &key, id).await.unwrap();
        eprintln!("new window after {:?}: {now}", started.elapsed());

        let started = Instant::now();
        stop().await;
        eprintln!("stopped in {:?}", started.elapsed());
        let _ = std::fs::remove_dir_all(root);
    }
}
