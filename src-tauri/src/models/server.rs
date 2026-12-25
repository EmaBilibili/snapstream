use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkIpInfo {
    pub name: String,
    pub ip: String,
    pub kind: String, // "lan" | "tailscale" | "other"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerInfo {
    pub ip: String,
    pub ips: Vec<NetworkIpInfo>,
    pub port: u16,
    pub token: String,
    pub running: bool,
    pub version: String,
    pub default_remote_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PingResponse {
    pub status: String,
    pub app: String,
    pub version: String,
    pub auth_required: bool,
    pub authenticated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentInfo {
    pub os: String,
    pub ytdlp_found: bool,
    pub ytdlp_path: Option<String>,
    pub ytdlp_version: Option<String>,
    pub ffmpeg_found: bool,
    pub ffmpeg_path: Option<String>,
    pub server_running: bool,
    pub server_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateYtdlpResult {
    pub updated: bool,
    pub version: Option<String>,
    pub message: String,
}

fn default_true() -> bool {
    true
}

fn default_discover_country() -> String {
    "ar".to_string()
}

fn default_max_concurrent_downloads() -> u8 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default)]
    pub remote_download_dir: Option<String>,
    #[serde(default)]
    pub remote_video_dir: Option<String>,
    #[serde(default)]
    pub public_url: Option<String>,
    #[serde(default)]
    pub navidrome_url: Option<String>,
    #[serde(default)]
    pub navidrome_user: Option<String>,
    #[serde(default)]
    pub navidrome_password: Option<String>,
    #[serde(default)]
    pub sponsorblock_enabled: bool,
    #[serde(default = "default_true")]
    pub fetch_lyrics: bool,
    #[serde(default = "default_true")]
    pub desktop_notifications: bool,
    #[serde(default = "default_discover_country")]
    pub discover_country: String,
    #[serde(default)]
    pub followed_artists: Vec<String>,
    #[serde(default)]
    pub muted_artists: Vec<String>,
    #[serde(default)]
    pub dismissed_discover_ids: Vec<String>,
    #[serde(default = "default_max_concurrent_downloads")]
    pub max_concurrent_downloads: u8,
    #[serde(default)]
    pub rate_limit: Option<String>,
    #[serde(default)]
    pub organize_by_artist_album: bool,
    #[serde(default)]
    pub apply_replaygain: bool,
    #[serde(default)]
    pub cookies_browser: Option<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            remote_download_dir: None,
            remote_video_dir: None,
            public_url: None,
            navidrome_url: None,
            navidrome_user: None,
            navidrome_password: None,
            sponsorblock_enabled: false,
            fetch_lyrics: true,
            desktop_notifications: true,
            discover_country: default_discover_country(),
            followed_artists: Vec::new(),
            muted_artists: Vec::new(),
            dismissed_discover_ids: Vec::new(),
            max_concurrent_downloads: default_max_concurrent_downloads(),
            rate_limit: None,
            organize_by_artist_album: false,
            apply_replaygain: false,
            cookies_browser: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfigView {
    pub remote_download_dir: Option<String>,
    pub effective_remote_dir: String,
    pub remote_video_dir: Option<String>,
    pub effective_remote_video_dir: String,
    pub public_url: Option<String>,
    pub navidrome_url: Option<String>,
    pub navidrome_user: Option<String>,
    pub has_navidrome_password: bool,
    pub navidrome_configured: bool,
    pub sponsorblock_enabled: bool,
    pub fetch_lyrics: bool,
    pub desktop_notifications: bool,
    pub discover_country: String,
    pub followed_artists: Vec<String>,
    pub muted_artists: Vec<String>,
    pub dismissed_discover_ids: Vec<String>,
    pub max_concurrent_downloads: u8,
    pub rate_limit: Option<String>,
    pub organize_by_artist_album: bool,
    pub apply_replaygain: bool,
    #[serde(default)]
    pub cookies_browser: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ServerConfigPatch {
    #[serde(default)]
    pub remote_download_dir: Option<String>,
    #[serde(default)]
    pub remote_video_dir: Option<String>,
    #[serde(default)]
    pub public_url: Option<String>,
    #[serde(default)]
    pub navidrome_url: Option<String>,
    #[serde(default)]
    pub navidrome_user: Option<String>,
    #[serde(default)]
    pub navidrome_password: Option<String>,
    #[serde(default)]
    pub sponsorblock_enabled: Option<bool>,
    #[serde(default)]
    pub fetch_lyrics: Option<bool>,
    #[serde(default)]
    pub desktop_notifications: Option<bool>,
    #[serde(default)]
    pub discover_country: Option<String>,
    #[serde(default)]
    pub max_concurrent_downloads: Option<u8>,
    #[serde(default)]
    pub rate_limit: Option<String>,
    #[serde(default)]
    pub organize_by_artist_album: Option<bool>,
    #[serde(default)]
    pub apply_replaygain: Option<bool>,
    #[serde(default)]
    pub cookies_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavidromeScanResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: String,
    pub published_at: Option<String>,
    pub body: Option<String>,
    pub html_url: String,
    pub apk_url: Option<String>,
    pub appimage_url: Option<String>,
    pub deb_url: Option<String>,
    pub rpm_url: Option<String>,
    pub exe_url: Option<String>,
    pub msi_url: Option<String>,
}
