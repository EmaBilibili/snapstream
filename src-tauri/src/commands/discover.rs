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
) -> AppResult<DiscoverFeed> {
    discover::get_discover_feed(&state, country, force_refresh.unwrap_or(false)).await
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
