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
