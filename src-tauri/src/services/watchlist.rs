use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{WATCHLIST_FILENAME, WATCHLIST_MAX_ENQUEUE_PER_RUN, WATCHLIST_MAX_SEEN_IDS};
use crate::error::{AppError, AppResult};
use crate::models::{CustomDownloadMetadata, PlaylistEntry, WatchlistItem, WatchlistSyncResult};
use crate::services::events::ProgressSink;
use crate::services::security::{validate_audio_format, validate_media_url};
use crate::services::{downloader, library, ytdlp};
use crate::state::{write_secret_file_atomic, AppState};

static WATCHLIST_IO_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn io_lock() -> &'static Mutex<()> {
    WATCHLIST_IO_LOCK.get_or_init(|| Mutex::new(()))
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn load_watchlist_unlocked(app_data_dir: Option<&Path>) -> Vec<WatchlistItem> {
    let Some(dir) = app_data_dir else {
        return Vec::new();
    };
    let path = dir.join(WATCHLIST_FILENAME);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<WatchlistItem>>(&raw).unwrap_or_default()
}

fn save_watchlist_unlocked(app_data_dir: Option<&Path>, items: &[WatchlistItem]) -> AppResult<()> {
    let Some(dir) = app_data_dir else {
        return Ok(());
    };
    let json = serde_json::to_vec_pretty(items)
        .map_err(|e| AppError::Internal(format!("Error serializando watchlist.json: {e}")))?;
    write_secret_file_atomic(dir, WATCHLIST_FILENAME, &json)
        .map_err(|e| AppError::Io(format!("Error guardando watchlist.json: {e}")))
}

pub fn list_watchlist(state: &AppState) -> AppResult<Vec<WatchlistItem>> {
    let _guard = io_lock()
        .lock()
        .map_err(|_| AppError::Internal("Watchlist lock envenenado".to_string()))?;
    Ok(load_watchlist_unlocked(state.app_data_dir.as_deref()))
}

pub fn add_watchlist_item(
    state: &AppState,
    url: String,
    title: Option<String>,
    format: Option<String>,
    interval_hours: Option<u32>,
) -> AppResult<WatchlistItem> {
    let validated_url = validate_media_url(&url)?.to_string();
    let audio_format = validate_audio_format(format.as_deref().unwrap_or("opus"))?;
    let clamped_interval = interval_hours.unwrap_or(12).clamp(1, 168);

    let clean_title = title
        .map(|t| {
            t.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .chars()
                .take(160)
                .collect::<String>()
        })
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| validated_url.clone());

    let _guard = io_lock()
        .lock()
        .map_err(|_| AppError::Internal("Watchlist lock envenenado".to_string()))?;
    let mut items = load_watchlist_unlocked(state.app_data_dir.as_deref());

    if let Some(existing) = items
        .iter()
        .find(|i| i.url.eq_ignore_ascii_case(&validated_url))
    {
        return Ok(existing.clone());
    }

    if items.len() >= 100 {
        return Err(AppError::InvalidInput(
            "Límite de playlists en Watchlist alcanzado (100)".to_string(),
        ));
    }

    let item = WatchlistItem {
        id: format!("wl_{}", uuid::Uuid::new_v4().simple()),
        url: validated_url,
        title: clean_title,
        format: audio_format,
        enabled: true,
        interval_hours: clamped_interval,
        last_checked_at: None,
        last_added_count: 0,
        seen_track_ids: Vec::new(),
    };
    items.push(item.clone());
    save_watchlist_unlocked(state.app_data_dir.as_deref(), &items)?;
    Ok(item)
}

pub fn remove_watchlist_item(state: &AppState, id: &str) -> AppResult<bool> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    let _guard = io_lock()
        .lock()
        .map_err(|_| AppError::Internal("Watchlist lock envenenado".to_string()))?;
    let mut items = load_watchlist_unlocked(state.app_data_dir.as_deref());
    let before = items.len();
    items.retain(|i| i.id != trimmed);
    let removed = items.len() != before;
    if removed {
        save_watchlist_unlocked(state.app_data_dir.as_deref(), &items)?;
    }
    Ok(removed)
}

pub fn toggle_watchlist_item(
    state: &AppState,
    id: &str,
    enabled: bool,
) -> AppResult<WatchlistItem> {
    let trimmed = id.trim();
    let _guard = io_lock()
        .lock()
        .map_err(|_| AppError::Internal("Watchlist lock envenenado".to_string()))?;
    let mut items = load_watchlist_unlocked(state.app_data_dir.as_deref());
    let item = items
        .iter_mut()
        .find(|i| i.id == trimmed)
        .ok_or_else(|| AppError::NotFound("Elemento de Watchlist no encontrado".to_string()))?;
    item.enabled = enabled;
    let updated = item.clone();
    save_watchlist_unlocked(state.app_data_dir.as_deref(), &items)?;
    Ok(updated)
}

/// Derives a stable deduplication key for a playlist track entry.
pub fn watchlist_entry_key(entry: &PlaylistEntry) -> String {
    if let Some(id) = entry.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        return format!("id:{id}");
    }
    let url = entry.url.trim();
    if !url.is_empty() {
        return format!("url:{}", url.to_lowercase());
    }
    let uploader = entry.uploader.as_deref().unwrap_or_default();
    format!(
        "title:{}|{}",
        library::clean_string(uploader),
        library::clean_string(&entry.title)
    )
}

/// Computes which playlist tracks should be enqueued on a Watchlist sync run.
/// Skips tracks already present in `seen_track_ids` OR already matching local audio stems,
/// and caps newly enqueued tracks at `max_enqueue`.
/// Returns `(entries_to_enqueue, keys_to_mark_seen, skipped_count)`.
pub fn compute_watchlist_diff(
    entries: &[PlaylistEntry],
    seen_track_ids: &[String],
    existing_stems: &[(String, String)],
    max_enqueue: usize,
) -> (Vec<PlaylistEntry>, Vec<String>, usize) {
    let mut seen_set: HashSet<String> = seen_track_ids.iter().cloned().collect();
    let mut to_enqueue: Vec<PlaylistEntry> = Vec::new();
    let mut keys_to_mark_seen: Vec<String> = Vec::new();
    let mut skipped_count: usize = 0;

    for entry in entries {
        let key = watchlist_entry_key(entry);
        if seen_set.contains(&key) {
            skipped_count += 1;
            continue;
        }

        if library::match_track_against_files(
            &entry.title,
            entry.uploader.as_deref(),
            existing_stems,
        )
        .is_some()
        {
            seen_set.insert(key.clone());
            keys_to_mark_seen.push(key);
            skipped_count += 1;
            continue;
        }

        if to_enqueue.len() < max_enqueue {
            seen_set.insert(key.clone());
            keys_to_mark_seen.push(key);
            to_enqueue.push(entry.clone());
        } else {
            // Do not mark uncapped overflow tracks as seen so the next sync picks them up.
            skipped_count += 1;
        }
    }

    (to_enqueue, keys_to_mark_seen, skipped_count)
}

fn append_seen_ids_capped(target: &mut Vec<String>, additions: Vec<String>) {
    let mut existing: HashSet<String> = target.iter().cloned().collect();
    for key in additions {
        if existing.insert(key.clone()) {
            target.push(key);
        }
    }
    if target.len() > WATCHLIST_MAX_SEEN_IDS {
        let excess = target.len() - WATCHLIST_MAX_SEEN_IDS;
        target.drain(0..excess);
    }
}

pub async fn sync_watchlist_item(
    state: &AppState,
    sink: Arc<dyn ProgressSink>,
    id: &str,
) -> AppResult<WatchlistSyncResult> {
    let trimmed_id = id.trim().to_string();
    let item = {
        let _guard = io_lock()
            .lock()
            .map_err(|_| AppError::Internal("Watchlist lock envenenado".to_string()))?;
        load_watchlist_unlocked(state.app_data_dir.as_deref())
            .into_iter()
            .find(|i| i.id == trimmed_id)
            .ok_or_else(|| AppError::NotFound("Elemento de Watchlist no encontrado".to_string()))?
    };

    let meta = ytdlp::get_media_info(state, &item.url).await?;
    let output_dir = state.effective_remote_download_dir();
    let dirs_to_check = library::default_library_dirs(Some(&output_dir.to_string_lossy()));

    let existing_stems =
        tokio::task::spawn_blocking(move || library::scan_audio_stems(&dirs_to_check))
            .await
            .map_err(|e| AppError::Internal(format!("Error escaneando biblioteca: {e}")))?;

    let entries: Vec<PlaylistEntry> = if meta.is_playlist && !meta.entries.is_empty() {
        meta.entries.clone()
    } else {
        vec![PlaylistEntry {
            id: None,
            title: meta.title.clone(),
            url: item.url.clone(),
            duration: meta.duration,
            duration_string: meta.duration_string.clone(),
            uploader: meta.uploader.clone(),
            thumbnail: meta.thumbnail.clone(),
        }]
    };

    let (to_enqueue, new_seen_keys, skipped_count) = compute_watchlist_diff(
        &entries,
        &item.seen_track_ids,
        &existing_stems,
        WATCHLIST_MAX_ENQUEUE_PER_RUN,
    );

    let output_dir_str = output_dir.to_string_lossy().to_string();
    let mut added_count = 0usize;
    for entry in to_enqueue {
        let download_id = format!("wl_{}_{}", item.id, uuid::Uuid::new_v4().simple());
        let display_title = match entry.uploader.as_deref() {
            Some(u) if !u.trim().is_empty() => format!("{} - {}", u.trim(), entry.title),
            _ => entry.title.clone(),
        };
        if downloader::spawn_download_task(
            sink.clone(),
            state.clone(),
            download_id,
            entry.url,
            Some(display_title),
            output_dir_str.clone(),
            "audio".to_string(),
            item.format.clone(),
            entry.thumbnail,
            true,
            CustomDownloadMetadata::default(),
        )
        .is_ok()
        {
            added_count += 1;
        }
    }

    let now = unix_now_secs();
    let updated_item = {
        let _guard = io_lock()
            .lock()
            .map_err(|_| AppError::Internal("Watchlist lock envenenado".to_string()))?;
        let mut items = load_watchlist_unlocked(state.app_data_dir.as_deref());
        let slot = items
            .iter_mut()
            .find(|i| i.id == trimmed_id)
            .ok_or_else(|| AppError::NotFound("Elemento de Watchlist no encontrado".to_string()))?;

        if slot.title == slot.url && !meta.title.trim().is_empty() {
            slot.title = meta.title.trim().to_string();
        }
        append_seen_ids_capped(&mut slot.seen_track_ids, new_seen_keys);
        slot.last_checked_at = Some(now);
        slot.last_added_count = added_count;
        let cloned = slot.clone();
        save_watchlist_unlocked(state.app_data_dir.as_deref(), &items)?;
        cloned
    };

    Ok(WatchlistSyncResult {
        item: updated_item,
        added_count,
        skipped_count,
    })
}

/// Returns true if an enabled Watchlist item's `interval_hours` has elapsed since `last_checked_at`.
pub fn is_item_due(item: &WatchlistItem, now_secs: u64) -> bool {
    if !item.enabled {
        return false;
    }
    let interval_secs = u64::from(item.interval_hours.clamp(1, 168)) * 3600;
    match item.last_checked_at {
        None => true,
        Some(last) => now_secs.saturating_sub(last) >= interval_secs,
    }
}

/// Spawns the desktop/headless background Watchlist scheduler (wakes every 30 minutes,
/// cleanly cancelled via `state.shutdown_token`).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn start_watchlist_scheduler(sink: Arc<dyn ProgressSink>, state: AppState) {
    use crate::config::WATCHLIST_POLL_INTERVAL_SECS;
    use std::time::Duration;

    let shutdown = state.shutdown_token.clone();
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(WATCHLIST_POLL_INTERVAL_SECS));
        // Skip the immediate first tick so app startup stays snappy; first check runs after 30 min.
        interval.tick().await;

        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                _ = interval.tick() => {
                    let now = unix_now_secs();
                    let due_ids: Vec<String> = list_watchlist(&state)
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|item| is_item_due(item, now))
                        .map(|item| item.id)
                        .collect();

                    for id in due_ids {
                        if shutdown.is_cancelled() {
                            break;
                        }
                        let _ = sync_watchlist_item(&state, sink.clone(), &id).await;
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(id: &str, title: &str, artist: &str) -> PlaylistEntry {
        PlaylistEntry {
            id: Some(id.to_string()),
            title: title.to_string(),
            url: format!("https://www.youtube.com/watch?v={id}"),
            duration: Some(200.0),
            duration_string: Some("3:20".to_string()),
            uploader: Some(artist.to_string()),
            thumbnail: None,
        }
    }

    #[test]
    fn watchlist_diff_skips_seen_and_existing_library_and_caps_run() {
        let entries = vec![
            make_entry("track_seen", "Old Seen Track", "Artist A"),
            make_entry("track_in_lib", "Dancing With Myself", "Billy Idol"),
            make_entry("track_new_1", "Brand New Song 1", "Daft Punk"),
            make_entry("track_new_2", "Brand New Song 2", "Daft Punk"),
            make_entry("track_new_3", "Brand New Song 3", "Daft Punk"),
        ];
        let seen = vec!["id:track_seen".to_string()];
        let stems = vec![(
            "/music/Billy Idol - Dancing With Myself.opus".to_string(),
            library::clean_string("Billy Idol - Dancing With Myself"),
        )];

        // Cap at 2 per run
        let (enqueue, mark_seen, skipped) = compute_watchlist_diff(&entries, &seen, &stems, 2);
        assert_eq!(enqueue.len(), 2);
        assert_eq!(enqueue[0].id.as_deref(), Some("track_new_1"));
        assert_eq!(enqueue[1].id.as_deref(), Some("track_new_2"));
        // track_in_lib + track_new_1 + track_new_2 are marked seen; track_new_3 stays pending
        assert!(mark_seen.contains(&"id:track_in_lib".to_string()));
        assert!(mark_seen.contains(&"id:track_new_1".to_string()));
        assert!(mark_seen.contains(&"id:track_new_2".to_string()));
        assert!(!mark_seen.contains(&"id:track_new_3".to_string()));
        assert_eq!(skipped, 3); // track_seen + track_in_lib + capped track_new_3
    }

    #[test]
    fn watchlist_crud_persists_with_0600_and_enforces_due_logic() {
        let tmp = std::env::temp_dir().join(format!("snapstream_wl_test_{}", uuid::Uuid::new_v4()));
        let state = AppState::new(Some(tmp.clone()), None);

        let item = add_watchlist_item(
            &state,
            "https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M".to_string(),
            Some("Today's Top Hits".to_string()),
            Some("opus".to_string()),
            Some(6),
        )
        .unwrap();
        assert_eq!(item.format, "opus");
        assert_eq!(item.interval_hours, 6);
        assert!(item.enabled);
        assert!(is_item_due(&item, 10_000));

        let toggled = toggle_watchlist_item(&state, &item.id, false).unwrap();
        assert!(!toggled.enabled);
        assert!(!is_item_due(&toggled, 999_999));

        assert_eq!(list_watchlist(&state).unwrap().len(), 1);
        assert!(remove_watchlist_item(&state, &item.id).unwrap());
        assert!(list_watchlist(&state).unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
