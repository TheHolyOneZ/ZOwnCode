use tauri::ipc::Channel;

use super::St;
use crate::error::AppResult;
use crate::speech::{self, SpeechEvent, SpeechStatus};

#[tauri::command(async)]
pub fn speech_status(state: St<'_>) -> SpeechStatus {
    speech::status(&state)
}

#[tauri::command]
pub async fn install_speech(state: St<'_>, progress: Channel<(u64, u64)>) -> AppResult<()> {
    speech::install(state.inner(), |done, whole| {
        let _ = progress.send((done, whole));
    })
    .await
}

#[tauri::command]
pub fn stop_speech_install() {
    speech::stop_install();
}

#[tauri::command]
pub async fn remove_speech(state: St<'_>) -> AppResult<()> {
    speech::remove(&state).await
}

#[tauri::command]
pub async fn start_speech(state: St<'_>, events: Channel<SpeechEvent>) -> AppResult<()> {
    speech::listen(state.inner().clone(), move |e| {
        let _ = events.send(e);
    })
    .await
}

#[tauri::command]
pub fn finish_speech() {
    speech::finish();
}

#[tauri::command]
pub fn cancel_speech() {
    speech::cancel();
}
