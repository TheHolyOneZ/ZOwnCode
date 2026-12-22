use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::download::{self, Speed, Wanted};
use super::library::{self, Installed};
use super::store::{self, RemoteFile};
use super::{engine, gguf, hardware};
use crate::domain::MediaKind;
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::media::studio::{self, StudioModel};
use crate::state::AppState;
use crate::util::now_ms;

pub const EVENT: &str = "local://jobs";
const SETTING: &str = "local.jobs";
const SPARE: u64 = 1 << 30;
const MEDIA: &str = "media:";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum JobState {
    Waiting,
    Engine,
    Downloading,
    Paused,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Job {
    pub id: String,
    pub repo: String,
    pub label: String,
    pub variant: String,
    pub folder: String,
    pub files: Vec<RemoteFile>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eyes: Option<RemoteFile>,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<MediaKind>,
    pub state: JobState,
    pub done: u64,
    pub total: u64,
    pub speed: u64,
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Default)]
struct Board {
    jobs: Vec<Job>,
    running: Option<(String, CancellationToken)>,
}

static BOARD: LazyLock<Mutex<Board>> = LazyLock::new(Mutex::default);

fn board() -> std::sync::MutexGuard<'static, Board> {
    BOARD.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn media_id(recipe: &str) -> String {
    format!("{MEDIA}{recipe}")
}

fn recipe_of(job: &str) -> &str {
    job.strip_prefix(MEDIA).unwrap_or(job)
}

fn installed(state: &AppState, job: &Job) -> bool {
    if job.media.is_some() {
        studio::find(&state.db, recipe_of(&job.id)).is_ok_and(|m| m.check().is_ok())
    } else {
        library::find(&state.db, &job.id).is_ok_and(|m| m.check().is_ok())
    }
}

pub fn list() -> Vec<Job> {
    board().jobs.clone()
}

fn tell(app: &AppHandle) {
    let _ = app.emit(EVENT, list());
}

fn keep(state: &AppState) {
    if let Err(e) = state.db.set_setting(SETTING, &list()) {
        log::warn!("downloads not saved: {}", e.message);
    }
}

fn change(id: &str, f: impl FnOnce(&mut Job)) {
    if let Some(j) = board().jobs.iter_mut().find(|j| j.id == id) {
        f(j);
    }
}

pub fn restore(state: &Arc<AppState>, app: &AppHandle) {
    let mut old: Vec<Job> = state
        .db
        .get_setting(SETTING)
        .ok()
        .flatten()
        .unwrap_or_default();
    if old.is_empty() {
        return;
    }
    for j in &mut old {
        j.speed = 0;
        if matches!(j.state, JobState::Engine | JobState::Downloading) {
            j.state = JobState::Waiting;
        }
    }
    board().jobs = old;
    work(state, app);
}

pub fn file_name(path: &str) -> AppResult<String> {
    let name = path.rsplit('/').next().unwrap_or("");
    let lower = name.to_ascii_lowercase();
    let fine = (lower.ends_with(".gguf") || lower.ends_with(".safetensors"))
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || "\\/:*?\"<>|".contains(c));
    if fine {
        Ok(name.to_string())
    } else {
        Err(AppError::invalid(
            "This model has a file name that can't be saved here.",
        ))
    }
}

pub fn check_folder(folder: &Path, needed: u64) -> AppResult<()> {
    std::fs::create_dir_all(folder)
        .map_err(|e| AppError::denied(format!("Couldn't create {}: {e}", folder.display())))?;
    let probe = folder.join(".zowncode-check");
    std::fs::write(&probe, b"ok")
        .map_err(|e| AppError::denied(format!("Can't write to {}: {e}", folder.display())))?;
    let _ = std::fs::remove_file(probe);
    if let Some(free) = hardware::free_at(folder)
        && free < needed + SPARE
    {
        return Err(AppError::invalid(format!(
            "There isn't enough space: this needs {:.1} GB and {:.1} GB are free.",
            (needed + SPARE) as f64 / 1e9,
            free as f64 / 1e9
        )));
    }
    Ok(())
}

pub fn add(state: &Arc<AppState>, app: &AppHandle, job: Job) -> AppResult<()> {
    for f in job.files.iter().chain(&job.eyes) {
        file_name(&f.path)?;
    }
    if installed(state, &job) {
        return Err(AppError::invalid("This model is already installed."));
    }
    let here: u64 = job
        .files
        .iter()
        .chain(&job.eyes)
        .filter_map(|f| {
            let to = Path::new(&job.folder).join(file_name(&f.path).ok()?);
            std::fs::metadata(download::partial(&to))
                .or_else(|_| std::fs::metadata(to))
                .ok()
        })
        .map(|m| m.len())
        .sum();
    check_folder(Path::new(&job.folder), job.total.saturating_sub(here))?;
    {
        let mut b = board();
        if b.jobs.iter().any(|j| j.id == job.id) {
            return Err(AppError::invalid("This model is already downloading."));
        }
        b.jobs.push(job);
    }
    keep(state);
    tell(app);
    work(state, app);
    Ok(())
}

pub fn pause(state: &AppState, app: &AppHandle, id: &str) {
    {
        let mut b = board();
        if let Some(j) = b.jobs.iter_mut().find(|j| j.id == id) {
            j.state = JobState::Paused;
            j.speed = 0;
        }
        if let Some((running, stop)) = &b.running
            && running == id
        {
            stop.cancel();
        }
    }
    keep(state);
    tell(app);
}

pub fn resume(state: &Arc<AppState>, app: &AppHandle, id: &str) {
    change(id, |j| {
        j.state = JobState::Waiting;
        j.error = None;
    });
    keep(state);
    tell(app);
    work(state, app);
}

pub async fn cancel(state: &AppState, app: &AppHandle, id: &str) {
    pause(state, app, id);
    for _ in 0..100 {
        if board().running.as_ref().is_none_or(|(r, _)| r != id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let gone = {
        let mut b = board();
        let at = b.jobs.iter().position(|j| j.id == id);
        at.map(|i| b.jobs.remove(i))
    };
    if let Some(j) = gone {
        let folder = PathBuf::from(&j.folder);
        for f in j.files.iter().chain(&j.eyes) {
            if let Ok(name) = file_name(&f.path) {
                let _ = std::fs::remove_file(download::partial(&folder.join(&name)));
                let wanted = j.media.is_some()
                    && (studio::shared(&state.db, &j.folder, &name, "")
                        || list().iter().any(|o| {
                            o.folder == j.folder && o.files.iter().any(|x| x.path == f.path)
                        }));
                if !wanted {
                    let _ = std::fs::remove_file(folder.join(name));
                }
            }
        }
        let _ = std::fs::remove_dir(folder);
    }
    keep(state);
    tell(app);
}

fn work(state: &Arc<AppState>, app: &AppHandle) {
    let next = {
        let mut b = board();
        if b.running.is_some() {
            return;
        }
        let Some(id) = b
            .jobs
            .iter()
            .find(|j| j.state == JobState::Waiting)
            .map(|j| j.id.clone())
        else {
            return;
        };
        let stop = CancellationToken::new();
        b.running = Some((id.clone(), stop.clone()));
        (id, stop)
    };
    let (state, app) = (state.clone(), app.clone());
    tauri::async_runtime::spawn(async move {
        let (id, stop) = next;
        let done = run(&state, &app, &id, &stop).await;
        {
            let mut b = board();
            b.running = None;
            match &done {
                Ok(()) => b.jobs.retain(|j| j.id != id),
                Err(e) if !stop.is_cancelled() => {
                    if let Some(j) = b.jobs.iter_mut().find(|j| j.id == id) {
                        j.state = JobState::Failed;
                        j.speed = 0;
                        j.error = Some(e.message.clone());
                    }
                }
                Err(_) => {}
            }
        }
        if let Err(e) = &done {
            log::info!("model download ended: {}", e.message);
        }
        keep(&state);
        tell(&app);
        if done.is_ok() {
            emit(&app, AgentEvent::ModelsChanged {});
        }
        work(&state, &app);
    });
}

async fn run(
    state: &Arc<AppState>,
    app: &AppHandle,
    id: &str,
    stop: &CancellationToken,
) -> AppResult<()> {
    let job = list()
        .into_iter()
        .find(|j| j.id == id)
        .ok_or_else(download::stopped)?;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut report = |f: &mut dyn FnMut(&mut Job), now: bool| {
        if now || last.elapsed() > Duration::from_millis(250) {
            last = Instant::now();
            change(id, f);
            tell(app);
        }
    };
    let whole = job.total;
    let mut engine_report = |done, total| {
        report(
            &mut |j| {
                j.state = JobState::Engine;
                j.done = done;
                j.total = total;
            },
            done == total,
        );
    };
    if job.media.is_some() {
        studio::install_engine(state, stop, &mut engine_report).await?;
    } else {
        engine::install(state, false, stop, &mut engine_report).await?;
    }
    report(
        &mut |j| {
            j.state = JobState::Downloading;
            j.total = whole;
        },
        true,
    );
    let folder = PathBuf::from(&job.folder);
    let mut speed = Speed::new();
    let mut before = 0;
    let mut names = Vec::new();
    for f in job.files.iter().chain(&job.eyes) {
        let name = file_name(&f.path)?;
        let want = Wanted {
            url: store::file_url(f.repo.as_deref().unwrap_or(&job.repo), &f.path),
            to: folder.join(&name),
            size: f.size,
            sha256: f.sha256.clone(),
        };
        download::fetch(&state.http, &want, stop, &mut |n| {
            let rate = speed.at(before + n);
            report(
                &mut |j| {
                    j.done = before + n;
                    j.speed = rate;
                },
                false,
            );
        })
        .await?;
        before += f.size;
        names.push(name);
    }
    if let Some(kind) = job.media {
        return studio::add(
            &state.db,
            StudioModel {
                id: recipe_of(&job.id).to_string(),
                label: job.label.clone(),
                kind,
                version: job.variant.clone(),
                folder: job.folder.clone(),
                files: names,
                size: job.total,
                added_at: now_ms(),
            },
        );
    }
    let eyes = job.eyes.as_ref().and_then(|_| names.pop());
    let first = folder.join(names.first().ok_or_else(download::stopped)?);
    let head = tokio::task::spawn_blocking(move || gguf::open(&first))
        .await
        .map_err(|e| AppError::internal(e.to_string()))??;
    library::add(
        state,
        Installed {
            id: job.id.clone(),
            label: job.label.clone(),
            repo: job.repo.clone(),
            variant: job.variant.clone(),
            folder: job.folder.clone(),
            files: names,
            eyes,
            size: job.total,
            max_context: head.context,
            per_token: head.bytes_per_token(),
            thinks: head.thinks(),
            tools: head.calls_tools(),
            own_file: false,
            added_at: now_ms(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_file_names_are_saved() {
        assert_eq!(
            file_name("UD-Q4/m-00001-of-00002.gguf").unwrap(),
            "m-00001-of-00002.gguf"
        );
        for bad in [
            "x/..",
            "a/..\\b.gguf",
            "C:m.gguf",
            "run.sh",
            ".gguf",
            "",
            "a/\u{7}.gguf",
        ] {
            assert!(file_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_folder_is_made_and_space_is_checked() {
        let dir = std::env::temp_dir().join(format!("zown-job-{}", crate::util::new_id()));
        let deep = dir.join("ZOwnCode").join("Models").join("x");
        check_folder(&deep, 10).unwrap();
        assert!(deep.is_dir() && std::fs::read_dir(&deep).unwrap().next().is_none());
        let e = check_folder(&deep, u64::MAX / 4).unwrap_err();
        assert!(e.message.contains("enough space"), "{}", e.message);
        let _ = std::fs::remove_dir_all(dir);
    }
}
