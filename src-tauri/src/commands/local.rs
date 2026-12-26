use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use super::St;
use crate::error::{AppError, AppResult};
use crate::events::{AgentEvent, emit};
use crate::local::engine::{self, Backend};
use crate::local::hardware::{self, Fit, Hardware, Place};
use crate::local::jobs::{self, Job, JobState};
use crate::local::library::{self, Installed};
use crate::local::store::{self, StoreDetail, StoreModel, StoreSort};
use crate::local::{PROVIDER_ID, gguf};
use crate::state::AppState;
use crate::util::now_ms;

pub const FOLDER: &str = "local.folder";

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalModelView {
    pub model: Installed,
    pub missing: bool,
    pub loaded: bool,
    pub window: u64,
    pub needs: u64,
    pub fit: Fit,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalOverview {
    pub hardware: Hardware,
    #[ts(optional)]
    pub engine: Option<String>,
    #[ts(optional)]
    pub backend: Option<Backend>,
    pub backends: Vec<Backend>,
    pub models: Vec<LocalModelView>,
    pub jobs: Vec<Job>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalPlaces {
    pub places: Vec<Place>,
    #[ts(optional)]
    pub chosen: Option<String>,
}

async fn apart<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| AppError::internal(e.to_string()))
}

async fn overview(state: &Arc<AppState>) -> AppResult<LocalOverview> {
    let hw = apart(hardware::look).await?;
    let loaded = engine::loaded(state).await;
    let known = state.db.list_models()?;
    let models = library::list(&state.db)
        .into_iter()
        .map(|m| {
            let window = known
                .iter()
                .find(|k| k.provider_id == PROVIDER_ID && k.model_id == m.id)
                .map_or_else(|| m.usual_window(&hw), |k| k.context_window as u64);
            let needs = m.needs(window);
            LocalModelView {
                missing: m.check().is_err(),
                loaded: loaded.contains(&m.id),
                fit: hw.fit(needs),
                needs,
                window,
                model: m,
            }
        })
        .collect();
    Ok(LocalOverview {
        engine: engine::version(state),
        backend: engine::chosen(state, &hw).ok(),
        backends: engine::options(&hw),
        hardware: hw,
        models,
        jobs: jobs::list(),
    })
}

#[tauri::command]
pub async fn local_overview(state: St<'_>) -> AppResult<LocalOverview> {
    overview(&state).await
}

fn place_at(dir: &Path) -> Place {
    Place {
        name: dir
            .file_name()
            .map_or_else(|| dir.to_string_lossy(), |n| n.to_string_lossy())
            .into_owned(),
        free: hardware::free_at(dir).unwrap_or(0),
        total: 0,
        solid: true,
        removable: false,
        system: false,
        folder: dir.to_string_lossy().into_owned(),
    }
}

#[tauri::command]
pub async fn local_places(state: St<'_>) -> AppResult<LocalPlaces> {
    let chosen: Option<String> = state.db.get_setting(FOLDER)?;
    let last = chosen.clone();
    let places = apart(move || {
        let mut all = hardware::places();
        if let Some(folder) = last.filter(|f| !all.iter().any(|p| &p.folder == f)) {
            all.push(place_at(Path::new(&folder)));
        }
        all
    })
    .await?;
    Ok(LocalPlaces { places, chosen })
}

#[tauri::command]
pub async fn local_pick_folder(app: AppHandle) -> AppResult<Option<Place>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Where should models be saved?")
        .blocking_pick_folder()
        .and_then(|f| f.into_path().ok());
    let Some(dir) = picked else { return Ok(None) };
    apart(move || Some(place_at(&dir))).await
}

#[tauri::command]
pub async fn store_search(
    state: St<'_>,
    query: String,
    sort: StoreSort,
    everyone: bool,
) -> AppResult<Vec<StoreModel>> {
    let hw = apart(hardware::look).await?;
    store::search(&state.http, &hw, &query, sort, everyone).await
}

#[tauri::command]
pub async fn store_detail(state: St<'_>, id: String) -> AppResult<StoreDetail> {
    let hw = apart(hardware::look).await?;
    store::detail(&state.http, &hw, &id).await
}

#[tauri::command]
pub async fn local_install(
    app: AppHandle,
    state: St<'_>,
    repo: String,
    variant: String,
    folder: String,
    eyes: bool,
) -> AppResult<()> {
    let hw = apart(hardware::look).await?;
    engine::chosen(&state, &hw)?;
    let found = store::detail(&state.http, &hw, &repo).await?;
    let v = found
        .variants
        .into_iter()
        .find(|v| v.name == variant)
        .ok_or_else(|| AppError::not_found("This version isn't online anymore."))?;
    let root = PathBuf::from(&folder);
    if !root.is_absolute() {
        return Err(AppError::invalid("Choose a folder on one of your disks."));
    }
    let eyes = found.eyes.filter(|_| eyes);
    let id = library::slug(&repo, &v.name);
    let job = Job {
        folder: root.join(&id).to_string_lossy().into_owned(),
        label: found.model.name,
        total: v.size + eyes.as_ref().map_or(0, |e| e.size),
        variant: v.name,
        files: v.files,
        state: JobState::Waiting,
        done: 0,
        speed: 0,
        error: None,
        media: None,
        eyes,
        repo,
        id,
    };
    jobs::add(&state, &app, job)?;
    state.db.set_setting(FOLDER, &folder)
}

#[tauri::command]
pub fn local_pause(app: AppHandle, state: St<'_>, id: String) {
    jobs::pause(&state, &app, &id);
}

#[tauri::command]
pub fn local_resume(app: AppHandle, state: St<'_>, id: String) {
    jobs::resume(&state, &app, &id);
}

#[tauri::command]
pub async fn local_cancel(app: AppHandle, state: St<'_>, id: String) -> AppResult<()> {
    jobs::cancel(&state, &app, &id).await;
    Ok(())
}

#[tauri::command]
pub async fn local_remove(app: AppHandle, state: St<'_>, id: String) -> AppResult<LocalOverview> {
    if engine::loaded(&state).await.contains(&id) {
        engine::stop().await;
    }
    library::remove(&state, &id)?;
    emit(&app, AgentEvent::ModelsChanged {});
    overview(&state).await
}

#[tauri::command]
pub async fn local_add_file(app: AppHandle, state: St<'_>) -> AppResult<Option<LocalOverview>> {
    let picked = app
        .dialog()
        .file()
        .set_title("Choose a model file")
        .add_filter("Models", &["gguf"])
        .blocking_pick_file()
        .and_then(|f| f.into_path().ok());
    let Some(file) = picked else { return Ok(None) };
    let path = file.clone();
    let head = apart(move || gguf::open(&path)).await??;
    let name = file
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if head.arch == "clip" || name.to_ascii_lowercase().starts_with("mmproj") {
        return Err(AppError::invalid(
            "This file only holds a model's eyes. Choose the model's main file.",
        ));
    }
    library::add(
        &state,
        Installed {
            id: library::slug(&name, "file"),
            label: library::pretty(&name),
            repo: String::new(),
            variant: String::new(),
            folder: file
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            files: vec![
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            ],
            eyes: None,
            size: std::fs::metadata(&file)?.len(),
            max_context: head.context,
            per_token: head.bytes_per_token(),
            thinks: head.thinks(),
            tools: head.calls_tools(),
            own_file: true,
            added_at: now_ms(),
        },
    )?;
    if engine::version(&state).is_none() {
        engine::install(&state, false, &CancellationToken::new(), &mut |_, _| {}).await?;
    }
    emit(&app, AgentEvent::ModelsChanged {});
    overview(&state).await.map(Some)
}

#[tauri::command]
pub async fn local_find(app: AppHandle, state: St<'_>, folder: String) -> AppResult<LocalOverview> {
    library::rediscover(&state, Path::new(&folder))?;
    crate::media::studio::rediscover(&state.db, Path::new(&folder))?;
    emit(&app, AgentEvent::ModelsChanged {});
    overview(&state).await
}

#[tauri::command]
pub async fn local_unload(state: St<'_>) -> AppResult<LocalOverview> {
    engine::stop().await;
    overview(&state).await
}

#[tauri::command]
pub async fn local_backend(state: St<'_>, backend: Backend) -> AppResult<LocalOverview> {
    engine::choose(&state, backend)?;
    engine::install(&state, false, &CancellationToken::new(), &mut |_, _| {}).await?;
    overview(&state).await
}

#[tauri::command]
pub async fn local_update_engine(state: St<'_>) -> AppResult<LocalOverview> {
    engine::install(&state, true, &CancellationToken::new(), &mut |_, _| {}).await?;
    overview(&state).await
}

#[tauri::command(async)]
pub fn local_reveal(app: AppHandle, state: St<'_>, id: String) -> AppResult<()> {
    let model = library::find(&state.db, &id)?;
    model.check()?;
    app.opener()
        .reveal_item_in_dir(model.path())
        .map_err(|e| AppError::internal(format!("Couldn't open the file manager: {e}")))
}
