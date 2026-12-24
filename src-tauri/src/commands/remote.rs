use tauri::State;

use crate::error::AppResult;
use crate::models::{
    ArtistPreferencesView, DiscoverFeed, MediaMetadata, PingResponse, RemoteDownloadPayload,
    RemoteDownloadQueued, RemoteDownloadStatus, RemoteTrackExistStatus, SearchResult,
    TrackItemQuery,
};
use crate::services::remote_client;
use crate::state::AppState;

#[tauri::command]
pub async fn ping_remote_server(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    timeout_ms: Option<u64>,
) -> AppResult<PingResponse> {
    remote_client::ping_remote(&state.http_client, &pc_ip, token.as_deref(), timeout_ms).await
}

#[tauri::command]
pub async fn send_remote_download(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    item: RemoteDownloadPayload,
) -> AppResult<RemoteDownloadQueued> {
    remote_client::send_remote_download(&state.http_client, &pc_ip, token.as_deref(), item).await
}

#[tauri::command]
pub async fn get_remote_downloads(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
) -> AppResult<Vec<RemoteDownloadStatus>> {
    remote_client::get_remote_downloads(&state.http_client, &pc_ip, token.as_deref()).await
}

#[tauri::command]
pub async fn cancel_remote_download(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    id: String,
) -> AppResult<bool> {
    remote_client::cancel_remote_download(&state.http_client, &pc_ip, token.as_deref(), &id).await
}

#[tauri::command]
pub async fn get_remote_media_info(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    url: String,
) -> AppResult<MediaMetadata> {
    remote_client::get_remote_media_info(&state.http_client, &pc_ip, token.as_deref(), &url).await
}

#[tauri::command]
pub async fn search_remote_music(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    query: String,
) -> AppResult<Vec<SearchResult>> {
    remote_client::search_remote_music(&state.http_client, &pc_ip, token.as_deref(), &query).await
}

#[tauri::command]
pub async fn check_remote_tracks_exist(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    tracks: Vec<TrackItemQuery>,
) -> AppResult<Vec<RemoteTrackExistStatus>> {
    remote_client::check_remote_tracks_exist(&state.http_client, &pc_ip, token.as_deref(), tracks)
        .await
}

#[tauri::command]
pub async fn remote_get_discover_feed(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    country: Option<String>,
    force_refresh: Option<bool>,
    playlist_page: Option<u32>,
    playlist_category: Option<String>,
) -> AppResult<DiscoverFeed> {
    remote_client::remote_get_discover_feed(
        &state.http_client,
        &pc_ip,
        token.as_deref(),
        country.as_deref(),
        force_refresh.unwrap_or(false),
        playlist_page,
        playlist_category.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn remote_get_discover_playlist(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    playlist_id: String,
    title: Option<String>,
    thumbnail: Option<String>,
) -> AppResult<MediaMetadata> {
    remote_client::remote_get_discover_playlist(
        &state.http_client,
        &pc_ip,
        token.as_deref(),
        &playlist_id,
        title.as_deref(),
        thumbnail.as_deref(),
    )
    .await
}

#[tauri::command]
pub async fn remote_update_discover_artists(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    action: String,
    artist: String,
) -> AppResult<ArtistPreferencesView> {
    remote_client::remote_update_discover_artists(
        &state.http_client,
        &pc_ip,
        token.as_deref(),
        &action,
        &artist,
    )
    .await
}

#[tauri::command]
pub async fn remote_update_discover_dismiss(
    state: State<'_, AppState>,
    pc_ip: String,
    token: Option<String>,
    action: String,
    item_id: String,
) -> AppResult<Vec<String>> {
    remote_client::remote_update_discover_dismiss(
        &state.http_client,
        &pc_ip,
        token.as_deref(),
        &action,
        &item_id,
    )
    .await
}
