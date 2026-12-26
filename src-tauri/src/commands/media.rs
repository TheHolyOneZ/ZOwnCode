use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use ts_rs::TS;

use super::St;
use crate::db::creations::Creation;
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::local::hardware;
use crate::local::jobs::{self, Job, JobState};
use crate::local::store;
use crate::media::follow::{self, MediaHelper};
use crate::media::recipes::{self, RecipeView};
use crate::media::studio::{self, StudioModel};
use crate::media::{self, MediaChoice, MediaModel};

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StudioView {
    pub model: StudioModel,
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MediaOverview {
    pub supported: bool,
    pub recipes: Vec<RecipeView>,
    pub installed: Vec<StudioView>,
    pub models: Vec<MediaModel>,
    pub choice: MediaChoice,
    pub helper: MediaHelper,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub helper_name: Option<String>,
}

#[tauri::command]
pub async fn media_overview(state: St<'_>) -> AppResult<MediaOverview> {
    let hw = tauri::async_runtime::spawn_blocking(hardware::look)
        .await
        .map_err(|e| AppError::internal(e.to_string()))?;
    Ok(MediaOverview {
        supported: studio::supported(),
        recipes: recipes::ALL.iter().map(|r| r.view(&hw)).collect(),
        installed: studio::list(&state.db)
            .into_iter()
            .map(|m| StudioView {
                missing: m.check().is_err(),
                model: m,
            })
            .collect(),
        models: media::models(&state),
        choice: media::choice(&state),
        helper: follow::setting(&state),
        helper_name: follow::helper(&state).map(|m| m.label),
    })
}

#[tauri::command(async)]
pub fn media_set_helper(state: St<'_>, helper: MediaHelper) -> AppResult<()> {
    follow::set(&state, &helper)
}

#[tauri::command]
pub async fn media_warm_helper(state: St<'_>) -> AppResult<()> {
    follow::warm(&state).await;
    Ok(())
}

#[tauri::command]
pub fn media_skip_helper(chat_id: String) {
    follow::skip(&chat_id);
}

#[tauri::command(async)]
pub fn media_recent(state: St<'_>) -> AppResult<Vec<Creation>> {
    let folder = media::folder(&state);
    Ok(state
        .db
        .creations(60)?
        .into_iter()
        .filter(|c| folder.join(&c.file).is_file())
        .take(24)
        .collect())
}

#[tauri::command]
pub async fn media_install(
    app: AppHandle,
    state: St<'_>,
    id: String,
    version: String,
    folder: String,
) -> AppResult<()> {
    let recipe =
        recipes::find(&id).ok_or_else(|| AppError::not_found("This model isn't known."))?;
    let v = recipe
        .versions
        .iter()
        .find(|v| v.name == version)
        .ok_or_else(|| AppError::not_found("This version isn't known."))?;
    let root = PathBuf::from(&folder);
    if !root.is_absolute() {
        return Err(AppError::invalid("Choose a folder on one of your disks."));
    }
    let files = futures_util::future::try_join_all(
        recipe
            .pieces(v)
            .into_iter()
            .map(|p| store::remote_file(&state.http, p.repo, p.path)),
    )
    .await?;
    let job = Job {
        id: jobs::media_id(&id),
        repo: v.main.repo.into(),
        label: recipe.name.into(),
        variant: version,
        folder: root.join(studio::FOLDER).to_string_lossy().into_owned(),
        total: files.iter().map(|f| f.size).sum(),
        files,
        eyes: None,
        media: Some(recipe.kind),
        state: JobState::Waiting,
        done: 0,
        speed: 0,
        error: None,
    };
    jobs::add(&state, &app, job)?;
    state.db.set_setting(super::local::FOLDER, &folder)
}

#[tauri::command(async)]
pub fn media_remove(app: AppHandle, state: St<'_>, id: String) -> AppResult<()> {
    studio::remove(&state.db, &id)?;
    emit(&app, AgentEvent::ModelsChanged {});
    Ok(())
}

#[tauri::command(async)]
pub fn media_model_reveal(app: AppHandle, state: St<'_>, id: String) -> AppResult<()> {
    let model = studio::find(&state.db, &id)?;
    model.check()?;
    let first = model.files.first().map(String::as_str).unwrap_or_default();
    show(&app, &Path::new(&model.folder).join(first))
}

fn show(app: &AppHandle, path: &Path) -> AppResult<()> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| AppError::internal(format!("Couldn't open the file manager: {e}")))
}

#[tauri::command]
pub async fn media_read(state: St<'_>, file: String) -> AppResult<tauri::ipc::Response> {
    let path = media::path_of(&state, &file)?;
    Ok(tauri::ipc::Response::new(tokio::fs::read(path).await?))
}

#[tauri::command(async)]
pub fn media_reveal(app: AppHandle, state: St<'_>, file: String) -> AppResult<()> {
    show(&app, &media::path_of(&state, &file)?)
}

#[tauri::command(async)]
pub fn media_open(app: AppHandle, state: St<'_>, file: String) -> AppResult<()> {
    let path = media::path_of(&state, &file)?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| AppError::internal(format!("Couldn't open it: {e}")))
}

#[tauri::command]
pub async fn media_save(app: AppHandle, state: St<'_>, file: String) -> AppResult<Option<String>> {
    let from = media::path_of(&state, &file)?;
    let ending = from
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let picked = app
        .dialog()
        .file()
        .set_title("Save a copy")
        .set_file_name(&file)
        .add_filter(ending.to_uppercase(), &[ending.as_str()])
        .blocking_save_file()
        .and_then(|f| f.into_path().ok());
    let Some(mut to) = picked else {
        return Ok(None);
    };
    if to.extension().is_none() {
        to.set_extension(&ending);
    }
    copy(&from, &to).await?;
    Ok(Some(to.to_string_lossy().into_owned()))
}

async fn copy(from: &Path, to: &Path) -> AppResult<()> {
    tokio::fs::copy(from, to)
        .await
        .map(|_| ())
        .map_err(|e| AppError::denied(format!("Couldn't save {}: {e}", to.display())))
}

fn free_name(dir: &Path, file: &str) -> PathBuf {
    let (stem, ending) = file.rsplit_once('.').unwrap_or((file, ""));
    let plain = dir.join(file);
    if !plain.exists() {
        return plain;
    }
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}.{ending}")))
        .find(|p| !p.exists())
        .unwrap_or(plain)
}

#[tauri::command]
pub async fn media_to_project(
    app: AppHandle,
    state: St<'_>,
    chat_id: String,
    file: String,
    project_id: String,
) -> AppResult<String> {
    let from = media::path_of(&state, &file)?;
    let project = state.db.get_project(&project_id)?;
    let root = PathBuf::from(&project.path);
    let dir = ["public", "assets", "static", "images"]
        .iter()
        .map(|d| root.join(d))
        .find(|d| d.is_dir())
        .unwrap_or_else(|| root.clone());
    let to = free_name(&dir, &file);
    copy(&from, &to).await?;
    let bytes = tokio::fs::read(&to).await?;
    if let Some(reply) = state
        .db
        .list_messages(&chat_id)?
        .iter()
        .rfind(|m| m.role == crate::domain::Role::Assistant)
    {
        state.db.add_checkpoint(
            &chat_id,
            &reply.id,
            &crate::util::new_id(),
            &to.to_string_lossy(),
            None,
            &bytes,
        )?;
    }
    emit(&app, AgentEvent::FilesChanged { chat_id });
    Ok(to
        .strip_prefix(&root)
        .unwrap_or(&to)
        .to_string_lossy()
        .replace('\\', "/"))
}
