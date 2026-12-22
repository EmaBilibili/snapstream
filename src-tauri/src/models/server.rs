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
