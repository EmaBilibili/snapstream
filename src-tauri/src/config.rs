pub const SERVER_PORT: u16 = 48792;
pub const MAX_SERVER_CONNECTIONS: usize = 64;
pub const MAX_CONCURRENT_DOWNLOADS: usize = 3;
pub const MAX_REQUEST_BODY_BYTES: usize = 1024 * 1024; // 1 MB
pub const MAX_IMAGE_BYTES: usize = 50 * 1024 * 1024; // 50 MB
pub const MAX_OG_HTML_BYTES: usize = 2 * 1024 * 1024; // 2 MB
pub const MAX_FFMPEG_ZIP_BYTES: usize = 250 * 1024 * 1024; // 250 MB
pub const MAX_SEARCH_RESULTS: usize = 8;
pub const MAX_PLAYLIST_ENTRIES: usize = 500;
pub const PROGRESS_THROTTLE_MS: u64 = 120;
pub const YTDLP_INFO_TIMEOUT_SECS: u64 = 45;
pub const YTDLP_SEARCH_TIMEOUT_SECS: u64 = 45;
pub const YTDLP_DOWNLOAD_TIMEOUT_SECS: u64 = 60 * 60; // 1 hour
pub const OG_FETCH_TIMEOUT_SECS: u64 = 10;
pub const LRCLIB_TIMEOUT_SECS: u64 = 5;
pub const LRCLIB_MIN_SPACING_MS: u64 = 250;
pub const MUSIC_RESOLVER_TIMEOUT_SECS: u64 = 12;
pub const REMOTE_PING_TIMEOUT_SECS: u64 = 5;
pub const REMOTE_REQUEST_TIMEOUT_SECS: u64 = 20;
pub const NAVIDROME_SCAN_TIMEOUT_SECS: u64 = 10;
pub const NAVIDROME_SCAN_DEBOUNCE_SECS: u64 = 2;
pub const GITHUB_API_TIMEOUT_SECS: u64 = 10;
pub const YTDLP_UPDATE_TIMEOUT_SECS: u64 = 120;
pub const GITHUB_REPO: &str = "EmaBilibili/snapstream";
pub const SERVER_TOKEN_FILENAME: &str = "server_token";
pub const SERVER_CONFIG_FILENAME: &str = "server_config.json";

pub const ALLOWED_CORS_ORIGINS: &[&str] = &[
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
    "http://localhost:1420",
];

pub const ALLOWED_AUDIO_FORMATS: &[&str] = &["mp3", "m4a", "flac", "opus", "wav", "best"];

pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "m4a", "flac", "opus", "ogg", "wav"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_extensions_excludes_video_containers() {
        assert!(!AUDIO_EXTENSIONS.contains(&"mp4"));
        assert!(!AUDIO_EXTENSIONS.contains(&"webm"));
        for expected in ["mp3", "m4a", "flac", "opus", "ogg", "wav"] {
            assert!(
                AUDIO_EXTENSIONS.contains(&expected),
                "missing expected audio extension: {expected}"
            );
        }
    }
}
