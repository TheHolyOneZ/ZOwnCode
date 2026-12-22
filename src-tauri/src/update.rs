use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};
use ts_rs::TS;

use crate::commands::St;
use crate::error::{AppError, AppResult};

const AUTO_CHECK: &str = "updates.auto_check";

#[derive(Default)]
pub struct Pending(Mutex<Option<Update>>);

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    #[ts(optional)]
    pub notes: Option<String>,
    #[ts(optional)]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    #[ts(type = "number")]
    pub downloaded: u64,
    #[ts(optional, type = "number")]
    pub total: Option<u64>,
    pub installing: bool,
}

fn friendly(e: UpdaterError) -> AppError {
    log::warn!("update: {e}");
    let message = match &e {
        UpdaterError::ReleaseNotFound => "No published release was found.".to_string(),
        UpdaterError::Reqwest(_) | UpdaterError::Network(_) => {
            "Couldn't reach the update server. Check your connection and try again.".to_string()
        }
        UpdaterError::Minisign(_)
        | UpdaterError::SignatureUtf8(_)
        | UpdaterError::Base64(_)
        | UpdaterError::MissingSignedVersion
        | UpdaterError::SignedVersionMismatch { .. } => {
            "The update's signature didn't check out, so it wasn't installed.".to_string()
        }
        UpdaterError::TargetNotFound(_) | UpdaterError::TargetsNotFound(_) => {
            "The latest release has no package for this system.".to_string()
        }
        UpdaterError::AuthenticationFailed => {
            "The system password prompt was cancelled, so the update wasn't installed.".to_string()
        }
        _ => format!("Updating failed: {e}"),
    };
    AppError::internal(message)
}

#[tauri::command]
pub async fn check_update(
    app: AppHandle,
    pending: State<'_, Pending>,
) -> AppResult<Option<UpdateInfo>> {
    let update = app
        .updater()
        .map_err(friendly)?
        .check()
        .await
        .map_err(friendly)?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        current_version: u.current_version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
        date: u.raw_json["pub_date"].as_str().map(str::to_owned),
    });
    *pending.0.lock().unwrap_or_else(|p| p.into_inner()) = update;
    Ok(info)
}

#[tauri::command]
pub async fn install_update(app: AppHandle, pending: State<'_, Pending>) -> AppResult<()> {
    let update = pending
        .0
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
        .ok_or_else(|| AppError::invalid("Check for updates first."))?;

    let downloaded = AtomicU64::new(0);
    let mut last_sent = 0u64;
    let result = update
        .download_and_install(
            |chunk, total| {
                let downloaded =
                    downloaded.fetch_add(chunk as u64, Ordering::Relaxed) + chunk as u64;
                if downloaded - last_sent >= 256 * 1024 || Some(downloaded) == total {
                    last_sent = downloaded;
                    let _ = app.emit(
                        "update://progress",
                        UpdateProgress {
                            downloaded,
                            total,
                            installing: false,
                        },
                    );
                }
            },
            || {
                let _ = app.emit(
                    "update://progress",
                    UpdateProgress {
                        downloaded: downloaded.load(Ordering::Relaxed),
                        total: None,
                        installing: true,
                    },
                );
            },
        )
        .await;

    if let Err(e) = result {
        *pending.0.lock().unwrap_or_else(|p| p.into_inner()) = Some(update);
        return Err(friendly(e));
    }
    log::info!("update {} installed, restarting", update.version);
    app.restart()
}

#[tauri::command]
pub fn get_auto_update(state: St<'_>) -> AppResult<bool> {
    Ok(state.db.get_setting::<bool>(AUTO_CHECK)?.unwrap_or(true))
}

#[tauri::command]
pub fn set_auto_update(state: St<'_>, enabled: bool) -> AppResult<()> {
    state.db.set_setting(AUTO_CHECK, &enabled)
}
