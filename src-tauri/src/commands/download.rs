use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::models::RemoteDownloadStatus;
use crate::services::downloader;
use crate::services::events::{ProgressSink, TauriProgressSink};
use crate::state::AppState;

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    url: String,
    title: Option<String>,
    output_dir: String,
    mode: String,
    quality: String,
    thumbnail_url: Option<String>,
) -> AppResult<String> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgressSink::new(app));
    downloader::spawn_download_task(
        sink,
        state.inner().clone(),
        id,
        url,
        title,
        output_dir,
        mode,
        quality,
        thumbnail_url,
        false,
    )
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    Ok(state.cancel_download(&id))
}

#[tauri::command]
pub fn list_local_remote_downloads(state: State<'_, AppState>) -> Vec<RemoteDownloadStatus> {
    state.list_remote_downloads()
}
