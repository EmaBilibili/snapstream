use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverTrack {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub thumbnail: Option<String>,
    pub duration: Option<f64>,
    pub duration_string: Option<String>,
    pub preview_url: Option<String>,
    pub external_url: Option<String>,
    pub download_url: String,
    pub source: String,
    pub rank: u32,
    pub in_library: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverAlbum {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: Option<String>,
    pub release_date: Option<String>,
    pub track_count: Option<u32>,
    pub url: String,
    pub source: String,
    pub rank: u32,
    pub in_library: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverPlaylist {
    pub id: String,
    pub title: String,
    pub creator: Option<String>,
    pub thumbnail: Option<String>,
    pub track_count: u32,
    pub source: String,
    #[serde(default)]
    pub in_library: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadarRelease {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: Option<String>,
    pub release_date: String,
    pub track_count: u32,
    pub kind: String,
    pub album_url: String,
    pub download_url: String,
    pub in_library: bool,
    pub from_followed: bool,
    #[serde(default)]
    pub is_related_artist: bool,
    #[serde(default)]
    pub related_to: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ArtistPreferencesView {
    pub followed_artists: Vec<String>,
    pub muted_artists: Vec<String>,
    pub detected_artists: Vec<String>,
}

fn default_playlist_category() -> String {
    "all".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverFeed {
    pub country: String,
    pub fetched_at: u64,
    pub from_cache: bool,
    pub country_songs: Vec<DiscoverTrack>,
    pub country_albums: Vec<DiscoverAlbum>,
    pub global_songs: Vec<DiscoverTrack>,
    pub global_albums: Vec<DiscoverAlbum>,
    pub famous_playlists: Vec<DiscoverPlaylist>,
    pub radar_releases: Vec<RadarRelease>,
    pub artists: ArtistPreferencesView,
    #[serde(default)]
    pub dismissed_ids: Vec<String>,
    #[serde(default)]
    pub playlist_page: u32,
    #[serde(default = "default_playlist_category")]
    pub playlist_category: String,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HygieneArtifact {
    pub path: String,
    pub filename: String,
    pub kind: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HygieneDuplicate {
    pub normalized_stem: String,
    pub keep_path: String,
    pub keep_filename: String,
    pub keep_ext: String,
    pub remove_path: String,
    pub remove_filename: String,
    pub remove_ext: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryHygieneReport {
    pub scanned_dir: String,
    pub total_audio_files: usize,
    pub protected_playlists: usize,
    pub artifacts: Vec<HygieneArtifact>,
    pub duplicates: Vec<HygieneDuplicate>,
    pub total_reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanLibraryResult {
    pub deleted_count: usize,
    pub freed_bytes: u64,
    pub skipped: Vec<String>,
}

fn default_watchlist_format() -> String {
    "opus".to_string()
}

fn default_watchlist_enabled() -> bool {
    true
}

fn default_watchlist_interval_hours() -> u32 {
    12
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistItem {
    pub id: String,
    pub url: String,
    pub title: String,
    #[serde(default = "default_watchlist_format")]
    pub format: String,
    #[serde(default = "default_watchlist_enabled")]
    pub enabled: bool,
    #[serde(default = "default_watchlist_interval_hours")]
    pub interval_hours: u32,
    #[serde(default)]
    pub last_checked_at: Option<u64>,
    #[serde(default)]
    pub last_added_count: usize,
    #[serde(default)]
    pub seen_track_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistSyncResult {
    pub item: WatchlistItem,
    pub added_count: usize,
    pub skipped_count: usize,
}
