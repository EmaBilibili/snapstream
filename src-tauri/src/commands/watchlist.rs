use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::error::AppResult;
use crate::models::{WatchlistItem, WatchlistSyncResult};
use crate::services::events::{ProgressSink, TauriProgressSink};
use crate::services::watchlist;
use crate::state::AppState;

#[tauri::command]
pub fn list_watchlist(state: State<'_, AppState>) -> AppResult<Vec<WatchlistItem>> {
    watchlist::list_watchlist(&state)
}

#[tauri::command]
pub fn add_watchlist_item(
    state: State<'_, AppState>,
    url: String,
    title: Option<String>,
    format: Option<String>,
    interval_hours: Option<u32>,
) -> AppResult<WatchlistItem> {
    watchlist::add_watchlist_item(&state, url, title, format, interval_hours)
}

#[tauri::command]
pub fn remove_watchlist_item(state: State<'_, AppState>, id: String) -> AppResult<bool> {
    watchlist::remove_watchlist_item(&state, &id)
}

#[tauri::command]
pub fn toggle_watchlist_item(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> AppResult<WatchlistItem> {
    watchlist::toggle_watchlist_item(&state, &id, enabled)
}

#[tauri::command]
pub async fn sync_watchlist_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> AppResult<WatchlistSyncResult> {
    let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgressSink::new(app));
    watchlist::sync_watchlist_item(&state, sink, &id).await
}
