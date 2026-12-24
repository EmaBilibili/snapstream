use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use url::Url;

use crate::config::{
    DISCOVER_CACHE_TTL_SECS, DISCOVER_RADAR_MAX_ARTISTS, DISCOVER_RADAR_SPACING_MS,
    DISCOVER_RADAR_WINDOW_DAYS, DISCOVER_UPSTREAM_TIMEOUT_SECS,
};
use crate::error::{AppError, AppResult};
use crate::models::{
    ArtistPreferencesView, DiscoverAlbum, DiscoverFeed, DiscoverPlaylist, DiscoverTrack,
    MediaMetadata, PlaylistEntry, RadarRelease,
};
use crate::services::library;
use crate::services::music_resolver::build_ytm_search_url;
use crate::services::security::{validate_discover_country, validate_numeric_id};
use crate::services::ytdlp::format_duration_string;
use crate::state::AppState;

const MAX_DEEZER_PLAYLIST_TRACKS: usize = 100;

fn discover_user_agent() -> String {
    format!(
        "SnapStream/{} (+https://github.com/EmaBilibili/snapstream)",
        env!("CARGO_PKG_VERSION")
    )
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Converts a Gregorian calendar date (`year-month-day`) into days since 1970-01-01
/// using Howard Hinnant's civil-from-days formula (no external date crate needed).
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Parses an ISO-8601 date prefix (`YYYY-MM-DD...`) into `(normalized_date, days_since_epoch)`.
pub fn parse_iso_date_days(raw: &str) -> Option<(String, i64)> {
    let trimmed = raw.trim();
    if trimmed.len() < 10 {
        return None;
    }
    let date_part = &trimmed[..10];
    let bytes = date_part.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = date_part[0..4].parse().ok()?;
    let month: i64 = date_part[5..7].parse().ok()?;
    let day: i64 = date_part[8..10].parse().ok()?;
    let days = days_from_civil(year, month, day)?;
    Some((date_part.to_string(), days))
}

fn upgrade_apple_artwork(url: &str) -> String {
    url.replace("100x100bb", "600x600bb")
        .replace("100x100-", "600x600-")
        .replace("/100x100", "/600x600")
}

// ---------- Apple Music RSS DTOs ----------

#[derive(Debug, Deserialize)]
struct AppleRssEnvelope {
    feed: Option<AppleRssFeed>,
}

#[derive(Debug, Deserialize)]
struct AppleRssFeed {
    #[serde(default)]
    results: Vec<AppleRssItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AppleRssItem {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    artist_name: String,
    #[serde(default)]
    artwork_url100: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
}

pub fn parse_apple_rss_songs(json_body: &str) -> AppResult<Vec<DiscoverTrack>> {
    let parsed: AppleRssEnvelope = serde_json::from_str(json_body)
        .map_err(|e| AppError::Network(format!("Error parseando Apple Music RSS songs: {e}")))?;
    let items = parsed.feed.map(|f| f.results).unwrap_or_default();

    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.into_iter().enumerate() {
        let title = item.name.trim().to_string();
        let artist = item.artist_name.trim().to_string();
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        let id = if item.id.trim().is_empty() {
            format!("apple_song_{idx}")
        } else {
            item.id.trim().to_string()
        };
        let download_url = build_ytm_search_url(Some(&artist), &title);
        out.push(DiscoverTrack {
            id,
            title,
            artist,
            album: None,
            thumbnail: item.artwork_url100.map(|u| upgrade_apple_artwork(&u)),
            duration: None,
            duration_string: None,
            preview_url: None,
            external_url: item.url,
            download_url,
            source: "apple_music".to_string(),
            rank: (idx + 1) as u32,
            in_library: false,
        });
    }
    Ok(out)
}

pub fn parse_apple_rss_albums(json_body: &str) -> AppResult<Vec<DiscoverAlbum>> {
    let parsed: AppleRssEnvelope = serde_json::from_str(json_body)
        .map_err(|e| AppError::Network(format!("Error parseando Apple Music RSS albums: {e}")))?;
    let items = parsed.feed.map(|f| f.results).unwrap_or_default();

    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.into_iter().enumerate() {
        let title = item.name.trim().to_string();
        let artist = item.artist_name.trim().to_string();
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        let id = if item.id.trim().is_empty() {
            format!("apple_album_{idx}")
        } else {
            item.id.trim().to_string()
        };
        let url = item
            .url
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| build_ytm_search_url(Some(&artist), &title));
        out.push(DiscoverAlbum {
            id,
            title,
            artist,
            thumbnail: item.artwork_url100.map(|u| upgrade_apple_artwork(&u)),
            release_date: item.release_date,
            track_count: None,
            url,
            source: "apple_music".to_string(),
            rank: (idx + 1) as u32,
            in_library: false,
        });
    }
    Ok(out)
}

// ---------- Deezer Chart & Playlist DTOs ----------

#[derive(Debug, Deserialize)]
struct DeezerChartEnvelope {
    tracks: Option<DeezerList<DeezerTrackItem>>,
    albums: Option<DeezerList<DeezerAlbumItem>>,
    playlists: Option<DeezerList<DeezerPlaylistItem>>,
}

#[derive(Debug, Deserialize)]
struct DeezerList<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct DeezerArtistRef {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumRef {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    cover_xl: Option<String>,
    #[serde(default)]
    cover_big: Option<String>,
    #[serde(default)]
    cover_medium: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerTrackItem {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    duration: Option<u64>,
    #[serde(default)]
    preview: Option<String>,
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    artist: Option<DeezerArtistRef>,
    #[serde(default)]
    album: Option<DeezerAlbumRef>,
}

#[derive(Debug, Deserialize)]
struct DeezerAlbumItem {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    cover_xl: Option<String>,
    #[serde(default)]
    cover_big: Option<String>,
    #[serde(default)]
    cover_medium: Option<String>,
    #[serde(default)]
    nb_tracks: Option<u32>,
    #[serde(default)]
    artist: Option<DeezerArtistRef>,
}

#[derive(Debug, Deserialize)]
struct DeezerUserRef {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DeezerPlaylistItem {
    id: u64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    nb_tracks: Option<u32>,
    #[serde(default)]
    picture_xl: Option<String>,
    #[serde(default)]
    picture_big: Option<String>,
    #[serde(default)]
    picture_medium: Option<String>,
    #[serde(default)]
    user: Option<DeezerUserRef>,
}

#[derive(Debug, Deserialize)]
struct DeezerPlaylistTracksResponse {
    #[serde(default)]
    data: Vec<DeezerTrackItem>,
}

pub fn parse_deezer_chart(
    json_body: &str,
) -> AppResult<(
    Vec<DiscoverTrack>,
    Vec<DiscoverAlbum>,
    Vec<DiscoverPlaylist>,
)> {
    let parsed: DeezerChartEnvelope = serde_json::from_str(json_body)
        .map_err(|e| AppError::Network(format!("Error parseando Deezer Chart: {e}")))?;

    let mut songs = Vec::new();
    if let Some(list) = parsed.tracks {
        for (idx, item) in list.data.into_iter().enumerate() {
            let title = item.title.trim().to_string();
            let artist = item
                .artist
                .map(|a| a.name.trim().to_string())
                .unwrap_or_default();
            if title.is_empty() || artist.is_empty() {
                continue;
            }
            let duration = item.duration.map(|d| d as f64);
            let duration_string = format_duration_string(duration);
            let album_title = item.album.as_ref().and_then(|a| a.title.clone());
            let thumb = item.album.and_then(|a| {
                a.cover_xl
                    .or(a.cover_big)
                    .or(a.cover_medium)
                    .filter(|s| !s.trim().is_empty())
            });
            let download_url = build_ytm_search_url(Some(&artist), &title);
            songs.push(DiscoverTrack {
                id: item.id.to_string(),
                title,
                artist,
                album: album_title,
                thumbnail: thumb,
                duration,
                duration_string,
                preview_url: item.preview.filter(|s| !s.trim().is_empty()),
                external_url: item.link.filter(|s| !s.trim().is_empty()),
                download_url,
                source: "deezer".to_string(),
                rank: (idx + 1) as u32,
                in_library: false,
            });
        }
    }

    let mut albums = Vec::new();
    if let Some(list) = parsed.albums {
        for (idx, item) in list.data.into_iter().enumerate() {
            let title = item.title.trim().to_string();
            let artist = item
                .artist
                .map(|a| a.name.trim().to_string())
                .unwrap_or_default();
            if title.is_empty() || artist.is_empty() {
                continue;
            }
            let thumb = item
                .cover_xl
                .or(item.cover_big)
                .or(item.cover_medium)
                .filter(|s| !s.trim().is_empty());
            let url = item
                .link
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("https://www.deezer.com/album/{}", item.id));
            albums.push(DiscoverAlbum {
                id: item.id.to_string(),
                title,
                artist,
                thumbnail: thumb,
                release_date: None,
                track_count: item.nb_tracks,
                url,
                source: "deezer".to_string(),
                rank: (idx + 1) as u32,
                in_library: false,
            });
        }
    }

    let mut playlists = Vec::new();
    if let Some(list) = parsed.playlists {
        for item in list.data {
            let title = item.title.trim().to_string();
            if title.is_empty() {
                continue;
            }
            let thumb = item
                .picture_xl
                .or(item.picture_big)
                .or(item.picture_medium)
                .filter(|s| !s.trim().is_empty());
            let creator = item
                .user
                .and_then(|u| u.name)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            playlists.push(DiscoverPlaylist {
                id: item.id.to_string(),
                title,
                creator,
                thumbnail: thumb,
                track_count: item.nb_tracks.unwrap_or(0),
                source: "deezer".to_string(),
            });
        }
    }

    Ok((songs, albums, playlists))
}

pub fn parse_deezer_playlist_tracks(
    json_body: &str,
    title_hint: Option<&str>,
    thumb_hint: Option<&str>,
) -> AppResult<MediaMetadata> {
    let parsed: DeezerPlaylistTracksResponse = serde_json::from_str(json_body)
        .map_err(|e| AppError::Network(format!("Error parseando playlist de Deezer: {e}")))?;

    let mut entries: Vec<PlaylistEntry> = Vec::new();
    let mut fallback_thumb: Option<String> = None;

    for item in parsed.data.into_iter().take(MAX_DEEZER_PLAYLIST_TRACKS) {
        let title = item.title.trim().to_string();
        if title.is_empty() {
            continue;
        }
        let artist = item
            .artist
            .map(|a| a.name.trim().to_string())
            .filter(|a| !a.is_empty());
        let duration = item.duration.map(|d| d as f64);
        let duration_string = format_duration_string(duration);
        let thumb = item.album.and_then(|a| {
            a.cover_big
                .or(a.cover_medium)
                .or(a.cover_xl)
                .filter(|s| !s.trim().is_empty())
        });
        if fallback_thumb.is_none() {
            fallback_thumb = thumb.clone();
        }
        let url = build_ytm_search_url(artist.as_deref(), &title);
        entries.push(PlaylistEntry {
            id: Some(item.id.to_string()),
            title,
            url,
            duration,
            duration_string,
            uploader: artist,
            thumbnail: thumb,
        });
    }

    let title = title_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Playlist Deezer")
        .to_string();
    let thumbnail = thumb_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or(fallback_thumb);

    Ok(MediaMetadata {
        title,
        thumbnail,
        duration: None,
        duration_string: None,
        uploader: Some("Deezer".to_string()),
        extractor: Some("Deezer".to_string()),
        is_playlist: true,
        is_direct_image: false,
        entries,
    })
}

// ---------- iTunes Radar DTOs ----------

#[derive(Debug, Deserialize)]
struct ItunesSearchResponse {
    #[serde(default)]
    results: Vec<ItunesAlbumResult>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ItunesAlbumResult {
    #[serde(default)]
    collection_id: Option<u64>,
    #[serde(default)]
    collection_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    artwork_url100: Option<String>,
    #[serde(default)]
    collection_view_url: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    track_count: Option<u32>,
}

fn artist_matches_query(queried: &str, candidate: &str) -> bool {
    let q = library::clean_string(queried);
    let c = library::clean_string(candidate);
    if q.is_empty() || c.is_empty() {
        return false;
    }
    if q == c {
        return true;
    }
    if q.chars().count() >= 3 && (c.contains(&q) || q.contains(&c)) {
        return true;
    }
    false
}

/// Parses iTunes Search album results for one queried artist, filtering to artist matches
/// released within the last `window_days` days relative to `now_days_since_epoch`.
pub fn parse_itunes_radar_results(
    json_body: &str,
    queried_artist: &str,
    from_followed: bool,
    now_days_since_epoch: i64,
    window_days: i64,
) -> AppResult<Vec<RadarRelease>> {
    let parsed: ItunesSearchResponse = serde_json::from_str(json_body)
        .map_err(|e| AppError::Network(format!("Error parseando iTunes Search: {e}")))?;

    let mut releases = Vec::new();
    for item in parsed.results {
        let Some(raw_title) = item.collection_name else {
            continue;
        };
        let Some(raw_artist) = item.artist_name else {
            continue;
        };
        let title = raw_title.trim().to_string();
        let artist = raw_artist.trim().to_string();
        if title.is_empty() || artist.is_empty() {
            continue;
        }
        if !artist_matches_query(queried_artist, &artist) {
            continue;
        }
        let Some(raw_date) = item.release_date.as_deref() else {
            continue;
        };
        let Some((iso_date, rel_days)) = parse_iso_date_days(raw_date) else {
            continue;
        };
        let age_days = now_days_since_epoch - rel_days;
        // Include releases from the last `window_days` days (and up to 7 days upcoming pre-releases)
        if age_days > window_days || age_days < -7 {
            continue;
        }

        let track_count = item.track_count.unwrap_or(1);
        let lower_title = title.to_ascii_lowercase();
        let kind = if track_count <= 3 || lower_title.ends_with("- single") {
            "single".to_string()
        } else {
            "album".to_string()
        };

        let clean_title = title
            .strip_suffix(" - Single")
            .or_else(|| title.strip_suffix(" - EP"))
            .unwrap_or(&title)
            .trim()
            .to_string();
        let download_url = build_ytm_search_url(Some(&artist), &clean_title);
        let album_url = item
            .collection_view_url
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| download_url.clone());
        let id = item
            .collection_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| {
                format!(
                    "{}_{}",
                    library::clean_string(&artist),
                    library::clean_string(&clean_title)
                )
            });

        releases.push(RadarRelease {
            id,
            title,
            artist,
            thumbnail: item.artwork_url100.map(|u| upgrade_apple_artwork(&u)),
            release_date: iso_date,
            track_count,
            kind,
            album_url,
            download_url,
            in_library: false,
            from_followed,
        });
    }

    Ok(releases)
}

// ---------- Disk Cache ----------

fn cache_filename(country: &str) -> String {
    format!("discover_cache_{country}.json")
}

fn load_cached_feed(app_data_dir: Option<&Path>, country: &str) -> Option<DiscoverFeed> {
    let dir = app_data_dir?;
    let path = dir.join(cache_filename(country));
    let raw = std::fs::read_to_string(path).ok()?;
    let feed = serde_json::from_str::<DiscoverFeed>(&raw).ok()?;
    let now = unix_now_secs();
    if now.saturating_sub(feed.fetched_at) <= DISCOVER_CACHE_TTL_SECS {
        Some(feed)
    } else {
        None
    }
}

fn save_cached_feed(app_data_dir: Option<&Path>, country: &str, feed: &DiscoverFeed) {
    let Some(dir) = app_data_dir else {
        return;
    };
    if let Ok(json) = serde_json::to_vec(feed) {
        let _ = crate::state::write_secret_file_atomic(dir, &cache_filename(country), &json);
    }
}

/// Invalidates all cached Discover feeds (called after artist follow/unfollow/mute/unmute).
pub fn invalidate_discover_cache(app_data_dir: Option<&Path>) {
    let Some(dir) = app_data_dir else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with("discover_cache_") && name_str.ends_with(".json") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

// ---------- Upstream Fetching ----------

async fn fetch_text_with_timeout(client: &reqwest::Client, url: &str) -> AppResult<String> {
    let resp = client
        .get(url)
        .timeout(Duration::from_secs(DISCOVER_UPSTREAM_TIMEOUT_SECS))
        .header("User-Agent", discover_user_agent())
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Error consultando {url}: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "Upstream respondió HTTP {} para {url}",
            resp.status()
        )));
    }

    resp.text()
        .await
        .map_err(|e| AppError::Network(format!("Error leyendo respuesta de {url}: {e}")))
}

async fn fetch_radar_releases(
    client: &reqwest::Client,
    country: &str,
    followed_artists: &[String],
    detected_artists: &[String],
    muted_artists: &[String],
) -> (Vec<RadarRelease>, Option<String>) {
    let muted_set: HashSet<String> = muted_artists.iter().map(|a| a.to_lowercase()).collect();
    let mut targets: Vec<(String, bool)> = Vec::new();
    let mut seen_norm: HashSet<String> = HashSet::new();

    for artist in followed_artists {
        let norm = artist.to_lowercase();
        if !muted_set.contains(&norm) && seen_norm.insert(norm) {
            targets.push((artist.clone(), true));
        }
    }
    for artist in detected_artists {
        let norm = artist.to_lowercase();
        if !muted_set.contains(&norm) && seen_norm.insert(norm) {
            targets.push((artist.clone(), false));
        }
    }
    targets.truncate(DISCOVER_RADAR_MAX_ARTISTS);

    if targets.is_empty() {
        return (Vec::new(), None);
    }

    let now_days = (unix_now_secs() / 86_400) as i64;
    let mut all_releases: Vec<RadarRelease> = Vec::new();
    let mut dedup_ids: HashSet<String> = HashSet::new();
    let mut dedup_keys: HashSet<String> = HashSet::new();
    let mut failures = 0usize;

    for (idx, (artist, from_followed)) in targets.into_iter().enumerate() {
        if idx > 0 {
            tokio::time::sleep(Duration::from_millis(DISCOVER_RADAR_SPACING_MS)).await;
        }
        let Ok(url) = Url::parse_with_params(
            "https://itunes.apple.com/search",
            &[
                ("term", artist.as_str()),
                ("country", country),
                ("media", "music"),
                ("entity", "album"),
                ("limit", "5"),
            ],
        ) else {
            continue;
        };

        match fetch_text_with_timeout(client, url.as_str()).await {
            Ok(body) => {
                if let Ok(parsed) = parse_itunes_radar_results(
                    &body,
                    &artist,
                    from_followed,
                    now_days,
                    DISCOVER_RADAR_WINDOW_DAYS,
                ) {
                    for rel in parsed {
                        let norm_key = format!(
                            "{}|{}",
                            library::clean_string(&rel.artist),
                            library::clean_string(&rel.title)
                        );
                        if dedup_ids.insert(rel.id.clone()) && dedup_keys.insert(norm_key) {
                            all_releases.push(rel);
                        }
                    }
                }
            }
            Err(_) => {
                failures += 1;
            }
        }
    }

    all_releases.sort_by(|a, b| {
        b.release_date
            .cmp(&a.release_date)
            .then_with(|| a.artist.to_lowercase().cmp(&b.artist.to_lowercase()))
    });

    let warning = if failures > 0 && all_releases.is_empty() {
        Some("No se pudo consultar el Radar de lanzamientos (iTunes Search).".to_string())
    } else {
        None
    };

    (all_releases, warning)
}

fn library_dirs_for_state(state: &AppState) -> Vec<PathBuf> {
    let primary = state.effective_remote_download_dir();
    library::default_library_dirs(Some(&primary.to_string_lossy()))
}

fn mark_feed_library_matches(feed: &mut DiscoverFeed, stems: &[(String, String)]) {
    for song in &mut feed.country_songs {
        song.in_library =
            library::match_track_against_files(&song.title, Some(&song.artist), stems).is_some();
    }
    for album in &mut feed.country_albums {
        album.in_library =
            library::match_track_against_files(&album.title, Some(&album.artist), stems).is_some();
    }
    for song in &mut feed.global_songs {
        song.in_library =
            library::match_track_against_files(&song.title, Some(&song.artist), stems).is_some();
    }
    for album in &mut feed.global_albums {
        album.in_library =
            library::match_track_against_files(&album.title, Some(&album.artist), stems).is_some();
    }
    for rel in &mut feed.radar_releases {
        let clean_title = rel
            .title
            .strip_suffix(" - Single")
            .or_else(|| rel.title.strip_suffix(" - EP"))
            .unwrap_or(&rel.title);
        rel.in_library =
            library::match_track_against_files(clean_title, Some(&rel.artist), stems).is_some();
    }
}

pub async fn get_discover_feed(
    state: &AppState,
    country_override: Option<String>,
    force_refresh: bool,
) -> AppResult<DiscoverFeed> {
    let cfg = state.server_config();
    let country = match country_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(c) => validate_discover_country(c)?,
        None => {
            validate_discover_country(&cfg.discover_country).unwrap_or_else(|_| "ar".to_string())
        }
    };

    let dirs = library_dirs_for_state(state);
    let (stems, detected_artists) = tokio::task::spawn_blocking(move || {
        let stems = library::scan_audio_stems(&dirs);
        let artists = library::extract_top_library_artists(&dirs, 20);
        (stems, artists)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Error leyendo biblioteca local: {e}")))?;

    let artists_view = ArtistPreferencesView {
        followed_artists: cfg.followed_artists.clone(),
        muted_artists: cfg.muted_artists.clone(),
        detected_artists: detected_artists.clone(),
    };

    if !force_refresh {
        if let Some(mut cached) = load_cached_feed(state.app_data_dir.as_deref(), &country) {
            cached.from_cache = true;
            cached.artists = artists_view;
            mark_feed_library_matches(&mut cached, &stems);
            return Ok(cached);
        }
    }

    let apple_songs_url = format!(
        "https://rss.marketingtools.apple.com/api/v2/{country}/music/most-played/25/songs.json"
    );
    let apple_albums_url = format!(
        "https://rss.marketingtools.apple.com/api/v2/{country}/music/most-played/25/albums.json"
    );
    let deezer_chart_url = "https://api.deezer.com/chart/0?limit=25";

    let client = &state.http_client;
    let (apple_songs_res, apple_albums_res, deezer_res, radar_res) = tokio::join!(
        fetch_text_with_timeout(client, &apple_songs_url),
        fetch_text_with_timeout(client, &apple_albums_url),
        fetch_text_with_timeout(client, deezer_chart_url),
        fetch_radar_releases(
            client,
            &country,
            &cfg.followed_artists,
            &detected_artists,
            &cfg.muted_artists,
        )
    );

    let mut warnings: Vec<String> = Vec::new();

    let country_songs = match apple_songs_res.and_then(|b| parse_apple_rss_songs(&b)) {
        Ok(list) => list,
        Err(_) => {
            warnings.push(format!(
                "No se pudieron cargar las canciones tendencia ({})",
                country.to_uppercase()
            ));
            Vec::new()
        }
    };

    let country_albums = match apple_albums_res.and_then(|b| parse_apple_rss_albums(&b)) {
        Ok(list) => list,
        Err(_) => {
            warnings.push(format!(
                "No se pudieron cargar los álbumes tendencia ({})",
                country.to_uppercase()
            ));
            Vec::new()
        }
    };

    let (global_songs, global_albums, famous_playlists) =
        match deezer_res.and_then(|b| parse_deezer_chart(&b)) {
            Ok(tuple) => tuple,
            Err(_) => {
                warnings.push(
                    "No se pudieron cargar los éxitos globales y playlists de Deezer.".to_string(),
                );
                (Vec::new(), Vec::new(), Vec::new())
            }
        };

    let (radar_releases, radar_warn) = radar_res;
    if let Some(w) = radar_warn {
        warnings.push(w);
    }

    let mut feed = DiscoverFeed {
        country: country.clone(),
        fetched_at: unix_now_secs(),
        from_cache: false,
        country_songs,
        country_albums,
        global_songs,
        global_albums,
        famous_playlists,
        radar_releases,
        artists: artists_view,
        warnings,
    };

    mark_feed_library_matches(&mut feed, &stems);

    // Only cache when at least one upstream returned useful data.
    if !feed.country_songs.is_empty()
        || !feed.global_songs.is_empty()
        || !feed.famous_playlists.is_empty()
    {
        save_cached_feed(state.app_data_dir.as_deref(), &country, &feed);
    }

    Ok(feed)
}

pub async fn get_discover_playlist(
    client: &reqwest::Client,
    playlist_id: &str,
    title_hint: Option<&str>,
    thumb_hint: Option<&str>,
) -> AppResult<MediaMetadata> {
    let clean_id = validate_numeric_id(playlist_id, "playlist")?;
    let url = format!(
        "https://api.deezer.com/playlist/{clean_id}/tracks?limit={MAX_DEEZER_PLAYLIST_TRACKS}"
    );
    let body = fetch_text_with_timeout(client, &url).await?;
    parse_deezer_playlist_tracks(&body, title_hint, thumb_hint)
}

pub async fn update_discover_artists(
    state: &AppState,
    action: &str,
    artist: &str,
) -> AppResult<ArtistPreferencesView> {
    let (followed_artists, muted_artists) = state.update_artist_lists(action, artist)?;
    invalidate_discover_cache(state.app_data_dir.as_deref());

    let dirs = library_dirs_for_state(state);
    let detected_artists =
        tokio::task::spawn_blocking(move || library::extract_top_library_artists(&dirs, 20))
            .await
            .unwrap_or_default();

    Ok(ArtistPreferencesView {
        followed_artists,
        muted_artists,
        detected_artists,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_apple_music_rss_songs_and_albums() {
        let songs_json = r#"{
            "feed": {
                "results": [
                    {
                        "id": "1730001",
                        "name": "Bicho de Ciudad",
                        "artistName": "Los Piojos",
                        "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg",
                        "url": "https://music.apple.com/ar/song/1730001"
                    }
                ]
            }
        }"#;
        let songs = parse_apple_rss_songs(songs_json).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].artist, "Los Piojos");
        assert_eq!(
            songs[0].download_url,
            "ytmsearch1:Los Piojos - Bicho de Ciudad"
        );
        assert_eq!(
            songs[0].thumbnail.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/600x600bb.jpg")
        );
        assert_eq!(songs[0].source, "apple_music");
        assert_eq!(songs[0].rank, 1);

        let albums_json = r#"{
            "feed": {
                "results": [
                    {
                        "id": "999",
                        "name": "Bocanada",
                        "artistName": "Gustavo Cerati",
                        "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg",
                        "url": "https://music.apple.com/ar/album/bocanada/999",
                        "releaseDate": "1999-06-28"
                    }
                ]
            }
        }"#;
        let albums = parse_apple_rss_albums(albums_json).unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].title, "Bocanada");
        assert_eq!(albums[0].release_date.as_deref(), Some("1999-06-28"));
    }

    #[test]
    fn parses_deezer_global_chart_and_playlist_tracks() {
        let chart_json = r#"{
            "tracks": {
                "data": [
                    {
                        "id": 101,
                        "title": "Instant Crush",
                        "duration": 337,
                        "preview": "https://cdns-preview.dzcdn.net/stream/c-101.mp3",
                        "link": "https://www.deezer.com/track/101",
                        "artist": { "name": "Daft Punk" },
                        "album": { "title": "Random Access Memories", "cover_big": "https://img/big.jpg" }
                    }
                ]
            },
            "albums": {
                "data": [
                    {
                        "id": 202,
                        "title": "Discovery",
                        "cover_big": "https://img/disc.jpg",
                        "nb_tracks": 14,
                        "artist": { "name": "Daft Punk" }
                    }
                ]
            },
            "playlists": {
                "data": [
                    {
                        "id": 3155776842,
                        "title": "Top Worldwide",
                        "nb_tracks": 100,
                        "picture_big": "https://img/top.jpg",
                        "user": { "name": "Deezer Charts" }
                    }
                ]
            }
        }"#;

        let (songs, albums, playlists) = parse_deezer_chart(chart_json).unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(
            songs[0].download_url,
            "ytmsearch1:Daft Punk - Instant Crush"
        );
        assert_eq!(songs[0].duration_string.as_deref(), Some("5:37"));
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].url, "https://www.deezer.com/album/202");
        assert_eq!(playlists.len(), 1);
        assert_eq!(playlists[0].id, "3155776842");
        assert_eq!(playlists[0].creator.as_deref(), Some("Deezer Charts"));

        let playlist_json = r#"{
            "data": [
                {
                    "id": 555,
                    "title": "Nightcall",
                    "duration": 258,
                    "artist": { "name": "Kavinsky" },
                    "album": { "cover_big": "https://img/k.jpg" }
                }
            ]
        }"#;
        let meta =
            parse_deezer_playlist_tracks(playlist_json, Some("Top Worldwide"), None).unwrap();
        assert!(meta.is_playlist);
        assert_eq!(meta.extractor.as_deref(), Some("Deezer"));
        assert_eq!(meta.entries.len(), 1);
        assert_eq!(meta.entries[0].url, "ytmsearch1:Kavinsky - Nightcall");
    }

    #[test]
    fn parses_itunes_radar_and_filters_by_artist_and_60_day_window() {
        let now_days = days_from_civil(2026, 6, 15).unwrap();
        let itunes_json = r#"{
            "results": [
                {
                    "collectionId": 1,
                    "collectionName": "Nuevo Tema - Single",
                    "artistName": "Duki",
                    "artworkUrl100": "https://img/100x100bb.jpg",
                    "collectionViewUrl": "https://music.apple.com/ar/album/1",
                    "releaseDate": "2026-06-01T07:00:00Z",
                    "trackCount": 1
                },
                {
                    "collectionId": 2,
                    "collectionName": "Disco Viejo",
                    "artistName": "Duki",
                    "artworkUrl100": "https://img/100x100bb.jpg",
                    "collectionViewUrl": "https://music.apple.com/ar/album/2",
                    "releaseDate": "2024-01-10T07:00:00Z",
                    "trackCount": 12
                },
                {
                    "collectionId": 3,
                    "collectionName": "Unrelated Compilation",
                    "artistName": "Various Artists",
                    "artworkUrl100": "https://img/100x100bb.jpg",
                    "collectionViewUrl": "https://music.apple.com/ar/album/3",
                    "releaseDate": "2026-06-10T07:00:00Z",
                    "trackCount": 20
                }
            ]
        }"#;

        let releases = parse_itunes_radar_results(itunes_json, "Duki", true, now_days, 60).unwrap();
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].id, "1");
        assert_eq!(releases[0].kind, "single");
        assert_eq!(releases[0].release_date, "2026-06-01");
        assert_eq!(releases[0].download_url, "ytmsearch1:Duki - Nuevo Tema");
        assert!(releases[0].from_followed);
    }
}
