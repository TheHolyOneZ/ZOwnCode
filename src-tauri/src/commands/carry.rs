use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, WebviewWindow, ipc::Channel};
use ts_rs::TS;

use super::St;
use crate::error::{AppError, AppResult};
use crate::player::{self, MediaAbout, Playable};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, Deserialize, TS, PartialEq, Eq)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum Clash {
    Ask,
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Default, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PlaceResult {
    pub done: Vec<Placed>,
    pub taken: Vec<String>,
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn other_name(folder: &Path, from: &Path) -> PathBuf {
    let whole = name_of(from);
    let (stem, ext) = match whole.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !from.is_dir() => (s.to_string(), format!(".{e}")),
        _ => (whole, String::new()),
    };
    (2..)
        .map(|n| folder.join(format!("{stem} {n}{ext}")))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or_else(|| folder.join(format!("{stem}{ext}")))
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = from.symlink_metadata()?.file_type();
    if kind.is_dir() {
        std::fs::create_dir(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        return Ok(());
    }
    #[cfg(unix)]
    if kind.is_symlink() {
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
    }
    std::fs::copy(from, to).map(|_| ())
}

fn bring(from: &Path, to: &Path, moves: bool) -> AppResult<()> {
    if moves && std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(e) = copy_all(from, to) {
        let _ = if to.is_dir() {
            std::fs::remove_dir_all(to)
        } else {
            std::fs::remove_file(to)
        };
        return Err(AppError::invalid(format!(
            "{} couldn't be copied: {e}",
            name_of(from)
        )));
    }
    if moves {
        trash::delete(from).map_err(|e| {
            AppError::invalid(format!(
                "{} was copied, but the old one is still there: {e}",
                name_of(from)
            ))
        })?;
    }
    Ok(())
}

fn place(
    state: &AppState,
    paths: &[String],
    folder: &str,
    moves: bool,
    clash: Clash,
) -> AppResult<PlaceResult> {
    let folder = dunce::canonicalize(folder)
        .ok()
        .filter(|f| f.is_dir())
        .ok_or_else(|| AppError::not_found("That folder isn't there anymore."))?;
    let mut out = PlaceResult::default();
    for path in paths {
        let from = PathBuf::from(path);
        if from.symlink_metadata().is_err() {
            return Err(AppError::not_found(format!("{path} isn't there anymore.")));
        }
        let real = from
            .parent()
            .and_then(|p| dunce::canonicalize(p).ok())
            .map_or_else(
                || from.clone(),
                |p| p.join(from.file_name().unwrap_or_default()),
            );
        if folder.starts_with(&real) {
            return Err(AppError::invalid(format!(
                "{} can't go into itself.",
                name_of(&real)
            )));
        }
        let here = real.parent() == Some(folder.as_path());
        if here && moves {
            continue;
        }
        if moves {
            super::files::may_go(state, &real)?;
        }
        let mut to = folder.join(real.file_name().unwrap_or_default());
        if to.symlink_metadata().is_ok() {
            match clash {
                _ if here => to = other_name(&folder, &real),
                Clash::Ask => {
                    out.taken.push(path.clone());
                    continue;
                }
                Clash::Skip => continue,
                Clash::KeepBoth => to = other_name(&folder, &real),
                Clash::Replace => {
                    super::files::may_go(state, &to)?;
                    trash::delete(&to).map_err(|e| {
                        AppError::invalid(format!(
                            "{} couldn't be moved to the trash: {e}",
                            name_of(&to)
                        ))
                    })?;
                }
            }
        }
        bring(&real, &to, moves)?;
        out.done.push(Placed {
            from: real.to_string_lossy().into_owned(),
            to: to.to_string_lossy().into_owned(),
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn place_entries(
    state: St<'_>,
    paths: Vec<String>,
    folder: String,
    moves: bool,
    clash: Clash,
) -> AppResult<PlaceResult> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || place(&state, &paths, &folder, moves, clash))
        .await
        .map_err(|e| AppError::internal(e.to_string()))?
}

const PICTURE: &[u8] = include_bytes!("../../icons/32x32.png");

#[tauri::command]
pub async fn drag_out(
    app: AppHandle,
    window: WebviewWindow,
    paths: Vec<String>,
    done: Channel<bool>,
) -> AppResult<()> {
    let files: Vec<PathBuf> = paths
        .iter()
        .filter_map(|p| dunce::canonicalize(p).ok())
        .collect();
    if files.is_empty() {
        return Err(AppError::not_found("This file isn't there anymore."));
    }
    let (say, heard) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || pull(&window, files, done, say))
        .map_err(|e| AppError::internal(e.to_string()))?;
    heard
        .await
        .unwrap_or_else(|_| Err("The window is gone.".into()))
        .map_err(|e| AppError::internal(format!("Couldn't drag this file: {e}")))
}

type Started = tokio::sync::oneshot::Sender<Result<(), String>>;

#[cfg(target_os = "linux")]
fn pull(window: &WebviewWindow, files: Vec<PathBuf>, done: Channel<bool>, say: Started) {
    let _ = window.with_webview(move |page| {
        let page = page.inner();
        gtk::glib::idle_add_local_once(move || {
            let ended = move |nowhere| {
                let _ = done.send(nowhere);
            };
            let _ = say.send(crate::desktop::pull::start(&page, &files, PICTURE, ended));
        });
    });
}

#[cfg(not(target_os = "linux"))]
fn pull(window: &WebviewWindow, files: Vec<PathBuf>, done: Channel<bool>, say: Started) {
    let own = window.clone();
    let ended = move |result: drag::DragResult, at: drag::CursorPosition| {
        let outside = || {
            let (at, size) = (own.outer_position().ok()?, own.outer_size().ok()?);
            Some((
                at.x..at.x + size.width as i32,
                at.y..at.y + size.height as i32,
            ))
        };
        let away = outside().is_some_and(|(x, y)| !x.contains(&at.x) || !y.contains(&at.y));
        let _ = done.send(away && !matches!(result, drag::DragResult::Dropped));
    };
    let item = drag::DragItem::Files(files);
    let image = drag::Image::Raw(PICTURE.to_vec());
    let started = drag::start_drag(window, item, image, ended, drag::Options::default());
    let _ = say.send(started.map_err(|e| e.to_string()));
}

#[tauri::command]
pub async fn play_file(path: String) -> AppResult<Playable> {
    player::open(Path::new(&path)).await
}

#[tauri::command]
pub fn stop_playing(url: String) {
    player::close(&url);
}

#[tauri::command]
pub async fn about_media(path: String) -> MediaAbout {
    player::about(Path::new(&path)).await
}

#[tauri::command]
pub async fn convert_media(url: String, progress: Channel<f64>) -> AppResult<String> {
    player::convert(&url, |share| {
        let _ = progress.send(share);
    })
    .await
}
