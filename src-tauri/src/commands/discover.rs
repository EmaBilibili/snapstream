use tauri::State;

use crate::error::AppResult;
use crate::models::{ArtistPreferencesView, DiscoverFeed, MediaMetadata};
use crate::services::discover;
use crate::state::AppState;

#[tauri::command]
pub async fn get_discover_feed(
    state: State<'_, AppState>,
    country: Option<String>,
    force_refresh: Option<bool>,
    playlist_page: Option<u32>,
    playlist_category: Option<String>,
) -> AppResult<DiscoverFeed> {
    discover::get_discover_feed(
        &state,
        country,
        force_refresh.unwrap_or(false),
        playlist_page,
        playlist_category,
    )
    .await
}

#[tauri::command]
pub async fn get_discover_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    title: Option<String>,
    thumbnail: Option<String>,
) -> AppResult<MediaMetadata> {
    discover::get_discover_playlist(
        &state.http_client,
        &playlist_id,
        title.as_deref(),
        thumbnail.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn update_discover_artists(
    state: State<'_, AppState>,
    action: String,
    artist: String,
) -> AppResult<ArtistPreferencesView> {
    discover::update_discover_artists(&state, &action, &artist).await
}

#[tauri::command]
pub async fn update_discover_dismiss(
    state: State<'_, AppState>,
    action: String,
    item_id: String,
) -> AppResult<Vec<String>> {
    state.update_discover_dismiss(&action, &item_id)
}
