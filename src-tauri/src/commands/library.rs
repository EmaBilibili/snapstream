use crate::error::AppResult;
use crate::models::{TrackExistStatus, TrackItemQuery};
use crate::platform::shell;
use crate::services::library;

#[tauri::command]
pub async fn open_path_in_file_manager(path: String) -> AppResult<()> {
    tokio::task::spawn_blocking(move || shell::open_in_file_manager(&path))
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Error abriendo ruta: {e}")))?
}

#[tauri::command]
pub async fn check_tracks_exist(
    target_dir: Option<String>,
    tracks: Vec<TrackItemQuery>,
) -> AppResult<Vec<TrackExistStatus>> {
    library::check_tracks_exist(target_dir, tracks).await
}
