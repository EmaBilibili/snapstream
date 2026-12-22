use tauri::State;

use crate::error::AppResult;
use crate::models::{MediaMetadata, SearchResult};
use crate::services::ytdlp;
use crate::state::AppState;

#[tauri::command]
pub async fn get_media_info(state: State<'_, AppState>, url: String) -> AppResult<MediaMetadata> {
    ytdlp::get_media_info(&state, &url).await
}

#[tauri::command]
pub async fn search_music(
    state: State<'_, AppState>,
    query: String,
) -> AppResult<Vec<SearchResult>> {
    ytdlp::search_music(&state, &query).await
}
