use tauri::State;

use crate::error::AppResult;
use crate::models::{CleanLibraryResult, LibraryHygieneReport, TrackExistStatus, TrackItemQuery};
use crate::platform::shell;
use crate::services::{library, navidrome};
use crate::state::AppState;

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

fn resolve_hygiene_dir(state: &AppState, target_dir: Option<String>) -> std::path::PathBuf {
    target_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| shell::expand_tilde(&s))
        .unwrap_or_else(|| state.effective_remote_download_dir())
}

#[tauri::command]
pub async fn scan_library_hygiene(
    state: State<'_, AppState>,
    target_dir: Option<String>,
) -> AppResult<LibraryHygieneReport> {
    let dir = resolve_hygiene_dir(&state, target_dir);
    library::scan_library_hygiene(dir).await
}

#[tauri::command]
pub async fn clean_library_items(
    state: State<'_, AppState>,
    target_dir: Option<String>,
    paths: Vec<String>,
) -> AppResult<CleanLibraryResult> {
    let dir = resolve_hygiene_dir(&state, target_dir);
    let (result, removed_audio) = library::clean_library_items(dir, paths).await?;
    if removed_audio {
        navidrome::schedule_debounced_scan(state.inner().clone());
    }
    Ok(result)
}
