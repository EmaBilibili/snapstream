use tauri::State;

use crate::error::AppResult;
use crate::models::{
    MediaMetadata, PingResponse, RemoteDownloadPayload, RemoteDownloadQueued, RemoteDownloadStatus,
    RemoteTrackExistStatus, SearchResult, TrackItemQuery,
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
