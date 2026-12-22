use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use ts_rs::TS;

use crate::error::{AppError, AppResult};
use crate::providers::claude_code as cc;
use crate::state::AppState;
use crate::util::now_ms;

const URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
const FRESH: i64 = 12 * 60 * 60 * 1000;
const NPM_LIMIT: Duration = Duration::from_secs(900);
const MAX_ICON: usize = 64 * 1024;

const OWN_PLANS: [&str; 2] = ["claude-acp", "codex-acp"];
const DUPLICATES: [&str; 1] = ["opencode-v2"];

const COMMANDS: &[(&str, &str)] = &[
    ("auggie", "auggie"),
    ("bob", "bob"),
    ("cline", "cline"),
    ("codebuddy-code", "codebuddy"),
    ("dimcode", "dimcode"),
    ("factory-droid", "droid"),
    ("gemini", "gemini"),
    ("github-copilot-cli", "copilot"),
    ("grok-build", "grok"),
    ("kimi-code", "kimi"),
    ("qoder", "qodercli"),
    ("qwen-code", "qwen"),
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Package {
    package: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Binary {
    archive: String,
    cmd: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Distribution {
    binary: BTreeMap<String, Binary>,
    npx: Option<Package>,
    uvx: Option<Package>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub website: Option<String>,
    pub repository: Option<String>,
    pub license: Option<String>,
    pub icon: Option<String>,
    distribution: Distribution,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Cache {
    at: i64,
    agents: Vec<Entry>,
    icons: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Serialize, TS, PartialEq)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum AgentSource {
    Npm,
    Download,
    Python,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentListing {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<AgentSource>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    pub added: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub program: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
}

fn platforms() -> Vec<String> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let arch = std::env::consts::ARCH;
    let plain = format!("{os}-{arch}");
    let mut out = vec![plain.clone()];
    if os == "linux" {
        out.push(format!("{plain}-musl"));
    }
    if arch == "aarch64" && os != "linux" {
        out.push(format!("{os}-x86_64"));
    }
    out
}

impl Entry {
    fn binary(&self) -> Option<&Binary> {
        platforms()
            .iter()
            .find_map(|p| self.distribution.binary.get(p))
            .filter(|b| b.archive.starts_with("https://") && !b.cmd.is_empty())
    }

    fn source(&self) -> Option<AgentSource> {
        if self.binary().is_some() {
            Some(AgentSource::Download)
        } else if self.distribution.npx.is_some() {
            Some(AgentSource::Npm)
        } else if self.distribution.uvx.is_some() {
            Some(AgentSource::Python)
        } else {
            None
        }
    }

    fn command_name(&self) -> Option<String> {
        COMMANDS
            .iter()
            .find(|(id, _)| *id == self.id)
            .map(|(_, c)| c.to_string())
            .or_else(|| {
                let cmd = &self.binary()?.cmd;
                let name = cmd.rsplit(['/', '\\']).next()?;
                Some(name.trim_end_matches(".exe").to_string())
            })
            .filter(|c| !c.is_empty() && !c.contains("linux") && !c.contains("darwin"))
    }

    pub fn on_this_computer(&self) -> Option<Installed> {
        let program = cc::locate_bin("", &self.command_name()?, &[".opencode/bin"])?;
        let (args, env) = match (self.binary(), &self.distribution.npx) {
            (Some(b), _) => (b.args.clone(), b.env.clone()),
            (None, Some(p)) => (p.args.clone(), p.env.clone()),
            _ => return None,
        };
        Some(Installed {
            program: program.to_string_lossy().into_owned(),
            args,
            env,
        })
    }

    fn missing(&self) -> Option<String> {
        match self.source() {
            Some(AgentSource::Npm) if cc::locate_bin("", "npm", &[]).is_none() => {
                Some("Needs Node.js".into())
            }
            Some(AgentSource::Python) if cc::locate_bin("", "uvx", &[]).is_none() => {
                Some("Needs uv, the Python tool runner".into())
            }
            Some(_) => None,
            None => Some("Not available for this system".into()),
        }
    }
}

fn root(state: &AppState) -> PathBuf {
    state.data_dir.join("agents")
}

fn cache_path(state: &AppState) -> PathBuf {
    root(state).join("registry.json")
}

fn cached(state: &AppState) -> Option<Cache> {
    serde_json::from_slice(&std::fs::read(cache_path(state)).ok()?).ok()
}

async fn fetch(state: &AppState, old: Option<Cache>) -> AppResult<Cache> {
    #[derive(Deserialize)]
    struct Raw {
        agents: Vec<serde_json::Value>,
    }
    let offline = |e: reqwest::Error| {
        log::info!("agent list: {e}");
        AppError::network("Couldn't load the list of agents. Check your connection and try again.")
    };
    let limit = Duration::from_secs(20);
    let raw: Raw = state
        .http
        .get(URL)
        .timeout(limit)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(offline)?
        .json()
        .await
        .map_err(offline)?;
    let agents: Vec<Entry> = raw
        .agents
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Entry>(v).ok())
        .filter(|a| {
            !a.name.is_empty()
                && plain_name(&a.id)
                && plain_name(&a.version)
                && !OWN_PLANS.contains(&a.id.as_str())
                && !DUPLICATES.contains(&a.id.as_str())
        })
        .collect();
    if agents.is_empty() {
        return Err(AppError::network("The list of agents came back empty."));
    }
    let known = old.map(|c| c.icons).unwrap_or_default();
    let mut icons: BTreeMap<String, String> = BTreeMap::new();
    let mut wanted = Vec::new();
    for a in &agents {
        if let Some(svg) = known.get(&a.id) {
            icons.insert(a.id.clone(), svg.clone());
        } else if let Some(url) = a.icon.clone().filter(|u| u.starts_with("https://")) {
            wanted.push(icon(state.http.clone(), a.id.clone(), url));
        }
    }
    let loaded: Vec<Option<(String, String)>> = futures_util::stream::iter(wanted)
        .buffer_unordered(8)
        .collect()
        .await;
    icons.extend(loaded.into_iter().flatten());
    Ok(Cache {
        at: now_ms(),
        agents,
        icons,
    })
}

async fn icon(http: reqwest::Client, id: String, url: String) -> Option<(String, String)> {
    let reply = http
        .get(url)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .ok()?;
    let svg = reply.error_for_status().ok()?.text().await.ok()?;
    (svg.len() <= MAX_ICON && svg.contains("<svg")).then_some((id, svg))
}

fn plain_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

async fn load(state: &AppState, refresh: bool) -> AppResult<Cache> {
    let old = cached(state);
    if !refresh
        && let Some(c) = &old
        && now_ms() - c.at < FRESH
    {
        return Ok(c.clone());
    }
    match fetch(state, old.clone()).await {
        Ok(c) => {
            std::fs::create_dir_all(root(state))?;
            crate::util::write_atomic(&cache_path(state), &serde_json::to_vec(&c)?)?;
            Ok(c)
        }
        Err(e) => old.filter(|_| !refresh).ok_or(e),
    }
}

pub async fn list(
    state: &AppState,
    refresh: bool,
    added: &[String],
) -> AppResult<Vec<AgentListing>> {
    let cache = load(state, refresh).await?;
    let mut out: Vec<AgentListing> = cache
        .agents
        .iter()
        .map(|a| AgentListing {
            id: a.id.clone(),
            name: a.name.clone(),
            description: a.description.clone(),
            version: a.version.clone(),
            website: a
                .website
                .clone()
                .or_else(|| a.repository.clone())
                .filter(|u| u.starts_with("https://")),
            license: a.license.clone(),
            icon: cache.icons.get(&a.id).cloned(),
            source: a.source(),
            missing: a.missing(),
            found: a.on_this_computer().map(|i| i.program),
            added: added.contains(&a.id),
        })
        .collect();
    out.sort_by_key(|a| (a.found.is_none(), a.name.to_lowercase()));
    Ok(out)
}

pub async fn entry(state: &AppState, id: &str) -> AppResult<(Entry, Option<String>)> {
    let cache = load(state, false).await?;
    let entry = cache
        .agents
        .iter()
        .find(|a| a.id == id)
        .cloned()
        .ok_or_else(|| AppError::not_found("That agent is no longer in the list."))?;
    Ok((entry, cache.icons.get(id).cloned()))
}

pub fn latest(state: &AppState, id: &str) -> Option<String> {
    cached(state)?
        .agents
        .into_iter()
        .find(|a| a.id == id)
        .map(|a| a.version)
}

pub fn remove(state: &AppState, id: &str) {
    if plain_name(id) {
        let _ = std::fs::remove_dir_all(root(state).join(id));
    }
}

pub async fn install(
    state: &AppState,
    entry: &Entry,
    progress: impl Fn(&str, Option<u8>),
) -> AppResult<Installed> {
    if let Some(why) = entry.missing() {
        return Err(AppError::invalid(format!("{}: {why}.", entry.name)));
    }
    let home = root(state).join(&entry.id);
    let target = home.join(&entry.version);
    let done = match entry.source() {
        Some(AgentSource::Python) => {
            let p = entry.distribution.uvx.clone().unwrap_or_default();
            return Ok(Installed {
                program: "uvx".into(),
                args: std::iter::once(p.package).chain(p.args).collect(),
                env: p.env,
            });
        }
        Some(AgentSource::Download) => {
            let b = entry.binary().cloned().unwrap_or_default();
            if !target.join(relative(&b.cmd)?).is_file() {
                let fresh = staging(&home)?;
                let result = unpack(state, &b, &fresh, &progress).await;
                settle(result, &fresh, &target)?;
            }
            Installed {
                program: target
                    .join(relative(&b.cmd)?)
                    .to_string_lossy()
                    .into_owned(),
                args: b.args,
                env: b.env,
            }
        }
        _ => {
            let p = entry.distribution.npx.clone().unwrap_or_default();
            if script(&target, &p.package).is_none() {
                progress("Installing", None);
                let fresh = staging(&home)?;
                let result = npm(&fresh, &p.package).await;
                settle(result, &fresh, &target)?;
            }
            let file = script(&target, &p.package).ok_or_else(|| {
                AppError::provider(format!(
                    "{} installed, but has no command to start.",
                    entry.name
                ))
            })?;
            let path = file.to_string_lossy().into_owned();
            let (program, args) = if is_script(&file) {
                (
                    "node".to_string(),
                    std::iter::once(path).chain(p.args).collect(),
                )
            } else {
                (path, p.args)
            };
            Installed {
                program,
                args,
                env: p.env,
            }
        }
    };
    for old in std::fs::read_dir(&home).into_iter().flatten().flatten() {
        if old.path() != target {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    Ok(done)
}

fn staging(home: &Path) -> AppResult<PathBuf> {
    let dir = home.join(format!("new-{}", crate::util::new_id()));
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn settle(result: AppResult<()>, fresh: &Path, target: &Path) -> AppResult<()> {
    let result = result.and_then(|_| {
        if target.exists() {
            std::fs::remove_dir_all(target)?;
        }
        std::fs::rename(fresh, target)?;
        Ok(())
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(fresh);
    }
    result
}

fn relative(path: &str) -> AppResult<PathBuf> {
    let out: PathBuf = Path::new(path)
        .components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect();
    if out.as_os_str().is_empty() || out.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(AppError::invalid(
            "The agent list has an unsafe file path in it.",
        ));
    }
    Ok(out)
}

async fn unpack(
    state: &AppState,
    b: &Binary,
    into: &Path,
    progress: &impl Fn(&str, Option<u8>),
) -> AppResult<()> {
    let failed =
        |e: reqwest::Error| AppError::network(format!("The download stopped: {}", e.without_url()));
    let reply = state
        .http
        .get(&b.archive)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?;
    let total = reply.content_length().filter(|n| *n > 0);
    let file = into.join(".download");
    let mut out = tokio::io::BufWriter::new(tokio::fs::File::create(&file).await?);
    let mut hash = Sha256::new();
    let mut got = 0_u64;
    let mut shown = None;
    let mut body = reply.bytes_stream();
    loop {
        let next = tokio::time::timeout(Duration::from_secs(60), body.next())
            .await
            .map_err(|_| AppError::network("The download stalled. Try again."))?;
        let Some(chunk) = next else { break };
        let chunk = chunk.map_err(failed)?;
        hash.update(&chunk);
        got += chunk.len() as u64;
        tokio::io::AsyncWriteExt::write_all(&mut out, &chunk).await?;
        let percent = total.map(|t| (got * 100 / t).min(100) as u8);
        if percent != shown {
            shown = percent;
            progress("Downloading", percent);
        }
    }
    tokio::io::AsyncWriteExt::flush(&mut out).await?;
    drop(out);
    if let Some(want) = b.sha256.as_deref().filter(|s| !s.is_empty()) {
        let have: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if !have.eq_ignore_ascii_case(want) {
            return Err(AppError::denied(
                "The downloaded file doesn't match the published checksum, so it wasn't installed.",
            ));
        }
    }
    progress("Unpacking", None);
    let name = b
        .archive
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let cmd = into.join(relative(&b.cmd)?);
    let into = into.to_path_buf();
    tokio::task::spawn_blocking(move || -> AppResult<()> {
        extract(&name, &file, &into, &cmd)?;
        let _ = std::fs::remove_file(&file);
        if !cmd.is_file() {
            return Err(AppError::provider(
                "The download has no agent program in it.",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&cmd, std::fs::Permissions::from_mode(0o755))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| AppError::internal(e.to_string()))?
}

pub(crate) fn extract(name: &str, file: &Path, into: &Path, cmd: &Path) -> AppResult<()> {
    let open = || std::fs::File::open(file).map(std::io::BufReader::new);
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(open()?)
            .map_err(|e| AppError::provider(format!("The download can't be opened: {e}")))?;
        return zip
            .extract(into)
            .map_err(|e| AppError::provider(format!("The download can't be unpacked: {e}")));
    }
    let packed: Box<dyn Read> = if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        Box::new(flate2::read::GzDecoder::new(open()?))
    } else if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") {
        Box::new(bzip2::read::BzDecoder::new(open()?))
    } else if name.ends_with(".tar") {
        Box::new(open()?)
    } else {
        std::fs::copy(file, cmd)?;
        return Ok(());
    };
    tar::Archive::new(packed).unpack(into)?;
    Ok(())
}

async fn npm(dir: &Path, package: &str) -> AppResult<()> {
    let bin = cc::locate_bin("", "npm", &[])
        .ok_or_else(|| AppError::invalid("Install Node.js first, then try again."))?;
    let mut cmd = cc::command(&bin);
    cmd.args([
        "install",
        "--no-audit",
        "--no-fund",
        "--loglevel=error",
        "--prefix",
    ])
    .arg(dir)
    .arg(package)
    .current_dir(dir)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .kill_on_drop(true);
    let out = tokio::time::timeout(NPM_LIMIT, cmd.output())
        .await
        .map_err(|_| AppError::network("The install took too long and was stopped."))??;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let why = text
        .lines()
        .map(|l| l.trim_start_matches("npm error").trim())
        .find(|l| !l.is_empty() && !l.starts_with("code "))
        .unwrap_or("npm reported an error");
    Err(AppError::provider(format!("Couldn't install it: {why}")))
}

fn package_name(package: &str) -> &str {
    match package.rfind('@') {
        Some(at) if at > 0 => &package[..at],
        _ => package,
    }
}

fn script(dir: &Path, package: &str) -> Option<PathBuf> {
    let name = package_name(package);
    let home = dir.join("node_modules").join(name);
    let info: serde_json::Value =
        serde_json::from_slice(&std::fs::read(home.join("package.json")).ok()?).ok()?;
    let short = name.rsplit('/').next().unwrap_or(name);
    let file = match &info["bin"] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Object(m) => m
            .get(short)
            .or_else(|| m.values().next())?
            .as_str()?
            .to_string(),
        _ => return None,
    };
    Some(home.join(relative(&file).ok()?)).filter(|p| p.is_file())
}

fn is_script(file: &Path) -> bool {
    if file
        .extension()
        .is_some_and(|e| ["js", "mjs", "cjs"].iter().any(|x| e == *x))
    {
        return true;
    }
    let mut head = [0_u8; 64];
    let n = std::fs::File::open(file)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    let head = String::from_utf8_lossy(&head[..n]);
    head.starts_with("#!") && head.lines().next().is_some_and(|l| l.contains("node"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths_are_checked() {
        assert_eq!(
            package_name("@google/gemini-cli@0.74.1"),
            "@google/gemini-cli"
        );
        assert_eq!(package_name("cline"), "cline");
        assert!(plain_name("0.13.0+4") && !plain_name("../x") && !plain_name(".."));
        assert_eq!(relative("./dist/run").unwrap(), PathBuf::from("dist/run"));
        assert!(
            relative("../run").is_err() && relative("/bin/sh").is_err() && relative("").is_err()
        );
    }

    #[test]
    fn an_archive_is_unpacked_and_cannot_leave_its_folder() {
        let dir = std::env::temp_dir().join(format!("zown-unpack-{}", crate::util::new_id()));
        std::fs::create_dir_all(dir.join("out")).unwrap();
        let file = dir.join("a.tar.gz");
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            std::fs::File::create(&file).unwrap(),
            flate2::Compression::fast(),
        ));
        let mut add = |name: &str, body: &[u8]| {
            let mut h = tar::Header::new_gnu();
            h.set_size(body.len() as u64);
            h.set_mode(0o644);
            h.as_gnu_mut().unwrap().name[..name.len()].copy_from_slice(name.as_bytes());
            h.set_cksum();
            tar.append(&h, body).unwrap();
        };
        add("bin/agent", b"run");
        add("../escaped", b"no");
        tar.into_inner().unwrap().finish().unwrap();
        extract(
            "a.tar.gz",
            &file,
            &dir.join("out"),
            &dir.join("out/bin/agent"),
        )
        .unwrap();
        assert_eq!(std::fs::read(dir.join("out/bin/agent")).unwrap(), b"run");
        assert!(!dir.join("escaped").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_listing_knows_how_it_installs() {
        let e: Entry = serde_json::from_value(serde_json::json!({
            "id": "gemini", "name": "Gemini CLI", "version": "1.0.0", "authors": ["x"],
            "distribution": { "npx": { "package": "@google/gemini-cli@1.0.0", "args": ["--acp"] } }
        }))
        .unwrap();
        assert_eq!(e.source(), Some(AgentSource::Npm));
        assert_eq!(e.command_name().as_deref(), Some("gemini"));
        let e: Entry = serde_json::from_value(serde_json::json!({
            "id": "x", "name": "X", "version": "1", "distribution": { "binary": { "plan9-mips": {
                "archive": "https://e.com/x.zip", "cmd": "./x" } } }
        }))
        .unwrap();
        assert_eq!(e.source(), None);
        assert!(e.missing().is_some());
    }
}
