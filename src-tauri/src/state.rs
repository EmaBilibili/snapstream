use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::config::{
    MAX_CONCURRENT_DOWNLOADS, SERVER_CONFIG_FILENAME, SERVER_PORT, SERVER_TOKEN_FILENAME,
};
use crate::error::{AppError, AppResult};
use crate::models::{
    DownloadProgress, RemoteDownloadStatus, ServerConfig, ServerConfigPatch, ServerConfigView,
};
use crate::platform::shell::{default_download_dir, expand_tilde, has_uri_scheme};

const MAX_TRACKED_REMOTE_DOWNLOADS: usize = 200;

/// Handle to cancel an active download and optionally kill its child process tree.
#[derive(Clone)]
pub struct ActiveDownloadHandle {
    pub token: CancellationToken,
    pub pid: Arc<Mutex<Option<u32>>>,
}

impl ActiveDownloadHandle {
    pub fn new() -> Self {
        Self {
            token: CancellationToken::new(),
            pid: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_pid(&self, pid: Option<u32>) {
        if let Ok(mut guard) = self.pid.lock() {
            *guard = pid;
        }
    }

    pub fn cancel(&self) {
        self.token.cancel();
        if let Ok(guard) = self.pid.lock() {
            if let Some(pid) = *guard {
                crate::platform::process::kill_process_tree(pid);
            }
        }
    }
}

impl Default for ActiveDownloadHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct AppState {
    pub http_client: reqwest::Client,
    pub download_semaphore: Arc<Semaphore>,
    pub active_downloads: Arc<Mutex<HashMap<String, ActiveDownloadHandle>>>,
    pub remote_downloads: Arc<Mutex<VecDeque<RemoteDownloadStatus>>>,
    pub server_token: Arc<Mutex<String>>,
    pub server_config: Arc<Mutex<ServerConfig>>,
    pub navidrome_scan_seq: Arc<AtomicU64>,
    pub server_running: Arc<AtomicBool>,
    pub has_tray: Arc<AtomicBool>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub tray_status_item: Arc<Mutex<Option<tauri::menu::MenuItem<tauri::Wry>>>>,
    pub server_port: u16,
    pub shutdown_token: CancellationToken,
    pub app_data_dir: Option<PathBuf>,
    pub resource_dir: Option<PathBuf>,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
fn build_webpki_http_client() -> reqwest::Client {
    let root_store =
        rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut tls_config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("rustls default protocol versions must be valid")
        .with_root_certificates(root_store)
        .with_no_client_auth();
    tls_config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];

    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .tls_backend_preconfigured(tls_config)
        .build()
        .expect("webpki-roots reqwest client must build cleanly")
}

fn build_http_client() -> reqwest::Client {
    #[cfg(target_os = "android")]
    {
        build_webpki_http_client()
    }
    #[cfg(not(target_os = "android"))]
    {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    }
}

impl AppState {
    pub fn new(app_data_dir: Option<PathBuf>, resource_dir: Option<PathBuf>) -> Self {
        let http_client = build_http_client();

        let token = load_or_create_token(app_data_dir.as_deref());
        let server_config = load_server_config(app_data_dir.as_deref());

        Self {
            http_client,
            download_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS)),
            active_downloads: Arc::new(Mutex::new(HashMap::new())),
            remote_downloads: Arc::new(Mutex::new(VecDeque::new())),
            server_token: Arc::new(Mutex::new(token)),
            server_config: Arc::new(Mutex::new(server_config)),
            navidrome_scan_seq: Arc::new(AtomicU64::new(0)),
            server_running: Arc::new(AtomicBool::new(false)),
            has_tray: Arc::new(AtomicBool::new(false)),
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            tray_status_item: Arc::new(Mutex::new(None)),
            server_port: SERVER_PORT,
            shutdown_token: CancellationToken::new(),
            app_data_dir,
            resource_dir,
        }
    }

    pub fn get_server_token(&self) -> String {
        self.server_token
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn regenerate_server_token(&self) -> String {
        let new_token = uuid::Uuid::new_v4().to_string().replace('-', "");
        if let Ok(mut guard) = self.server_token.lock() {
            *guard = new_token.clone();
        }
        if let Some(dir) = self.app_data_dir.as_deref() {
            let _ = persist_token(dir, &new_token);
        }
        new_token
    }

    pub fn is_server_running(&self) -> bool {
        self.server_running.load(Ordering::SeqCst)
    }

    pub fn set_server_running(&self, running: bool) {
        self.server_running.store(running, Ordering::SeqCst);
    }

    pub fn has_tray(&self) -> bool {
        self.has_tray.load(Ordering::SeqCst)
    }

    pub fn set_has_tray(&self, value: bool) {
        self.has_tray.store(value, Ordering::SeqCst);
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn set_tray_status_item(&self, item: tauri::menu::MenuItem<tauri::Wry>) {
        if let Ok(mut guard) = self.tray_status_item.lock() {
            *guard = Some(item);
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn update_tray_status_text(&self, text: &str) {
        if let Ok(guard) = self.tray_status_item.lock() {
            if let Some(item) = guard.as_ref() {
                let _ = item.set_text(text);
            }
        }
    }

    pub fn active_download_count(&self) -> usize {
        self.active_downloads
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0)
    }

    pub fn register_download(&self, id: &str) -> ActiveDownloadHandle {
        let handle = ActiveDownloadHandle::new();
        if let Ok(mut guard) = self.active_downloads.lock() {
            guard.insert(id.to_string(), handle.clone());
        }
        handle
    }

    pub fn unregister_download(&self, id: &str) {
        if let Ok(mut guard) = self.active_downloads.lock() {
            guard.remove(id);
        }
    }

    pub fn cancel_download(&self, id: &str) -> bool {
        let handle = self
            .active_downloads
            .lock()
            .ok()
            .and_then(|guard| guard.get(id).cloned());
        if let Some(h) = handle {
            h.cancel();
            true
        } else {
            false
        }
    }

    pub fn cancel_all_downloads(&self) {
        let handles: Vec<ActiveDownloadHandle> = self
            .active_downloads
            .lock()
            .map(|guard| guard.values().cloned().collect())
            .unwrap_or_default();
        for h in handles {
            h.cancel();
        }
    }

    pub fn record_remote_download(&self, entry: RemoteDownloadStatus) {
        if let Ok(mut guard) = self.remote_downloads.lock() {
            guard.retain(|item| item.id != entry.id);
            guard.push_front(entry);
            while guard.len() > MAX_TRACKED_REMOTE_DOWNLOADS {
                if let Some(pos) = guard.iter().rposition(|d| {
                    matches!(
                        d.status.as_str(),
                        "finished" | "skipped" | "cancelled" | "error"
                    )
                }) {
                    guard.remove(pos);
                } else {
                    guard.pop_back();
                }
            }
        }
    }

    pub fn update_download_status(&self, progress: &DownloadProgress) {
        if let Ok(mut guard) = self.remote_downloads.lock() {
            if let Some(item) = guard.iter_mut().find(|d| d.id == progress.id) {
                item.percent = progress.percent;
                item.speed = progress.speed.clone();
                item.eta = progress.eta.clone();
                item.status = progress.status.clone();
                if progress.output_path.is_some() {
                    item.output_path = progress.output_path.clone();
                }
                if progress.error_message.is_some() {
                    item.error_message = progress.error_message.clone();
                }
                if progress.skipped_reason.is_some() {
                    item.skipped_reason = progress.skipped_reason.clone();
                }
            }
        }
    }

    pub fn list_remote_downloads(&self) -> Vec<RemoteDownloadStatus> {
        self.remote_downloads
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Returns existing status when a download ID is already active, finished, or skipped.
    /// Allows retries for `"error"` and `"cancelled"` entries.
    pub fn find_existing_download_status(&self, id: &str) -> Option<String> {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            return None;
        }
        self.remote_downloads.lock().ok().and_then(|guard| {
            guard.iter().find_map(|item| {
                if item.id == trimmed
                    && matches!(
                        item.status.as_str(),
                        "queued" | "downloading" | "processing" | "finished" | "skipped"
                    )
                {
                    Some(item.status.clone())
                } else {
                    None
                }
            })
        })
    }

    pub fn effective_remote_download_dir(&self) -> PathBuf {
        let configured = self
            .server_config
            .lock()
            .ok()
            .and_then(|c| c.remote_download_dir.clone());
        let env_dir = env_non_empty("SNAPSTREAM_REMOTE_DIR");
        let navidrome_music = dirs::home_dir().map(|h| h.join("navidrome").join("music"));
        resolve_effective_remote_dir(
            configured.as_deref(),
            env_dir.as_deref(),
            navidrome_music.as_deref(),
            default_download_dir(),
        )
    }

    pub fn effective_remote_video_dir(&self) -> PathBuf {
        let configured = self
            .server_config
            .lock()
            .ok()
            .and_then(|c| c.remote_video_dir.clone());
        resolve_effective_remote_video_dir(configured.as_deref(), default_download_dir())
    }

    pub fn effective_navidrome_credentials(&self) -> Option<(String, String, String)> {
        let cfg = self.server_config.lock().ok()?.clone();
        let url = env_non_empty("SNAPSTREAM_NAVIDROME_URL")
            .or(cfg.navidrome_url)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let user = env_non_empty("SNAPSTREAM_NAVIDROME_USER")
            .or(cfg.navidrome_user)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let password = env_non_empty("SNAPSTREAM_NAVIDROME_PASSWORD")
            .or(cfg.navidrome_password)
            .filter(|s| !s.is_empty())?;
        Some((url, user, password))
    }

    pub fn is_navidrome_configured(&self) -> bool {
        self.effective_navidrome_credentials().is_some()
    }

    pub fn is_sponsorblock_enabled(&self) -> bool {
        self.server_config
            .lock()
            .map(|c| c.sponsorblock_enabled)
            .unwrap_or(false)
    }

    pub fn server_config(&self) -> ServerConfig {
        self.server_config
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default()
    }

    pub fn server_config_view(&self) -> ServerConfigView {
        let cfg = self
            .server_config
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        let remote_download_dir =
            env_non_empty("SNAPSTREAM_REMOTE_DIR").or(cfg.remote_download_dir);
        let navidrome_url = env_non_empty("SNAPSTREAM_NAVIDROME_URL").or(cfg.navidrome_url);
        let navidrome_user = env_non_empty("SNAPSTREAM_NAVIDROME_USER").or(cfg.navidrome_user);
        let has_navidrome_password = env_non_empty("SNAPSTREAM_NAVIDROME_PASSWORD")
            .or(cfg.navidrome_password)
            .is_some_and(|p| !p.is_empty());
        let navidrome_configured = navidrome_url
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            && navidrome_user
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            && has_navidrome_password;

        ServerConfigView {
            remote_download_dir,
            effective_remote_dir: self
                .effective_remote_download_dir()
                .to_string_lossy()
                .to_string(),
            remote_video_dir: cfg.remote_video_dir,
            effective_remote_video_dir: self
                .effective_remote_video_dir()
                .to_string_lossy()
                .to_string(),
            public_url: cfg.public_url,
            navidrome_url,
            navidrome_user,
            has_navidrome_password,
            navidrome_configured,
            sponsorblock_enabled: cfg.sponsorblock_enabled,
            fetch_lyrics: cfg.fetch_lyrics,
            desktop_notifications: cfg.desktop_notifications,
        }
    }

    pub fn update_server_config(&self, patch: ServerConfigPatch) -> AppResult<ServerConfigView> {
        let mut next = self
            .server_config
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();

        if let Some(dir) = patch.remote_download_dir {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                next.remote_download_dir = None;
            } else {
                if has_uri_scheme(trimmed) {
                    return Err(AppError::SecurityViolation(
                        "No se permiten esquemas URI como carpeta remota".to_string(),
                    ));
                }
                next.remote_download_dir = Some(trimmed.to_string());
            }
        }

        if let Some(dir) = patch.remote_video_dir {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                next.remote_video_dir = None;
            } else {
                if has_uri_scheme(trimmed) {
                    return Err(AppError::SecurityViolation(
                        "No se permiten esquemas URI como carpeta remota de videos".to_string(),
                    ));
                }
                next.remote_video_dir = Some(trimmed.to_string());
            }
        }

        if let Some(url) = patch.public_url {
            let trimmed = url.trim().trim_end_matches('/');
            if trimmed.is_empty() {
                next.public_url = None;
            } else {
                let parsed = url::Url::parse(trimmed)
                    .map_err(|e| AppError::InvalidInput(format!("URL pública no válida: {e}")))?;
                if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
                    return Err(AppError::InvalidInput(
                        "La URL pública debe comenzar con http:// o https:// y contener un host válido"
                            .to_string(),
                    ));
                }
                next.public_url = Some(parsed.as_str().trim_end_matches('/').to_string());
            }
        }

        if let Some(url) = patch.navidrome_url {
            let trimmed = url.trim().trim_end_matches('/');
            if trimmed.is_empty() {
                next.navidrome_url = None;
            } else {
                let validated = crate::services::navidrome::validate_navidrome_url(trimmed)?;
                next.navidrome_url = Some(validated.as_str().trim_end_matches('/').to_string());
            }
        }

        if let Some(user) = patch.navidrome_user {
            let trimmed = user.trim();
            next.navidrome_user = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }

        // Preserve existing password on None, clear on Some(""), update otherwise.
        if let Some(password) = patch.navidrome_password {
            next.navidrome_password = if password.is_empty() {
                None
            } else {
                Some(password)
            };
        }

        if let Some(enabled) = patch.sponsorblock_enabled {
            next.sponsorblock_enabled = enabled;
        }

        if let Some(fetch_lyrics) = patch.fetch_lyrics {
            next.fetch_lyrics = fetch_lyrics;
        }

        if let Some(desktop_notifications) = patch.desktop_notifications {
            next.desktop_notifications = desktop_notifications;
        }

        if let Some(dir) = self.app_data_dir.as_deref() {
            persist_server_config(dir, &next)
                .map_err(|e| AppError::Io(format!("Error guardando server_config.json: {e}")))?;
        }

        if let Ok(mut guard) = self.server_config.lock() {
            *guard = next;
        }

        Ok(self.server_config_view())
    }
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn resolve_effective_remote_dir(
    configured: Option<&str>,
    env_override: Option<&str>,
    navidrome_music_dir: Option<&Path>,
    fallback: PathBuf,
) -> PathBuf {
    if let Some(dir) = env_override
        .or(configured)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return expand_tilde(dir);
    }
    if let Some(nav_dir) = navidrome_music_dir {
        if nav_dir.is_dir() {
            return nav_dir.to_path_buf();
        }
    }
    fallback
}

fn resolve_effective_remote_video_dir(configured: Option<&str>, fallback: PathBuf) -> PathBuf {
    if let Some(dir) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        return expand_tilde(dir);
    }
    fallback
}

fn load_server_config(app_data_dir: Option<&Path>) -> ServerConfig {
    let Some(dir) = app_data_dir else {
        return ServerConfig::default();
    };
    let path = dir.join(SERVER_CONFIG_FILENAME);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return ServerConfig::default();
    };
    serde_json::from_str::<ServerConfig>(&raw).unwrap_or_default()
}

/// Atomically writes a secret file inside `app_data_dir`, enforcing `0o700` on the directory
/// and creating the temp file directly with `0o600` permissions on Unix before renaming.
fn write_secret_file_atomic(
    app_data_dir: &Path,
    filename: &str,
    contents: &[u8],
) -> std::io::Result<()> {
    std::fs::create_dir_all(app_data_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(app_data_dir, std::fs::Permissions::from_mode(0o700))?;
    }

    let path = app_data_dir.join(filename);
    let tmp_path = app_data_dir.join(format!("{filename}.tmp"));
    let _ = std::fs::remove_file(&tmp_path);

    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }

    let mut file = opts.open(&tmp_path)?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);

    std::fs::rename(&tmp_path, &path)?;
    Ok(())
}

fn persist_server_config(app_data_dir: &Path, config: &ServerConfig) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(config)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write_secret_file_atomic(app_data_dir, SERVER_CONFIG_FILENAME, &json)
}

fn load_or_create_token(app_data_dir: Option<&Path>) -> String {
    if let Some(dir) = app_data_dir {
        let token_path = dir.join(SERVER_TOKEN_FILENAME);
        if let Ok(existing) = std::fs::read_to_string(&token_path) {
            let trimmed = existing.trim().to_string();
            if trimmed.len() >= 16 {
                return trimmed;
            }
        }
        let generated = uuid::Uuid::new_v4().to_string().replace('-', "");
        let _ = persist_token(dir, &generated);
        return generated;
    }
    uuid::Uuid::new_v4().to_string().replace('-', "")
}

fn persist_token(app_data_dir: &Path, token: &str) -> std::io::Result<()> {
    write_secret_file_atomic(app_data_dir, SERVER_TOKEN_FILENAME, token.as_bytes())
}

/// Constant-time string comparison to avoid timing side-channels on Bearer tokens.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_webpki_http_client_builds_without_platform_verifier_panic() {
        let _client = build_webpki_http_client();
    }

    #[test]
    fn server_config_persists_with_0600_and_preserves_or_clears_password() {
        let tmp =
            std::env::temp_dir().join(format!("snapstream_cfg_test_{}", uuid::Uuid::new_v4()));
        let state = AppState::new(Some(tmp.clone()), None);

        // Save initial config with password, remote_video_dir, and public_url
        let video_dir = tmp.join("videos");
        let view1 = state
            .update_server_config(ServerConfigPatch {
                remote_download_dir: Some(tmp.join("music").to_string_lossy().to_string()),
                remote_video_dir: Some(video_dir.to_string_lossy().to_string()),
                public_url: Some("https://snap.example.com/".to_string()),
                navidrome_url: Some("http://127.0.0.1:4533/".to_string()),
                navidrome_user: Some("admin".to_string()),
                navidrome_password: Some("supersecret".to_string()),
                sponsorblock_enabled: Some(true),
                fetch_lyrics: None,
                desktop_notifications: None,
            })
            .unwrap();

        assert!(view1.has_navidrome_password);
        assert!(view1.navidrome_configured);
        assert!(view1.sponsorblock_enabled);
        assert!(view1.fetch_lyrics);
        assert!(view1.desktop_notifications);
        assert_eq!(
            view1.navidrome_url.as_deref(),
            Some("http://127.0.0.1:4533")
        );
        assert_eq!(
            view1.public_url.as_deref(),
            Some("https://snap.example.com")
        );
        assert_eq!(
            view1.remote_video_dir.as_deref(),
            Some(video_dir.to_string_lossy().as_ref())
        );
        assert_eq!(state.effective_remote_video_dir(), video_dir);

        // Serialized view must NEVER contain the password value or key
        let serialized = serde_json::to_string(&view1).unwrap();
        assert!(!serialized.contains("supersecret"));
        let json_val: serde_json::Value = serde_json::from_str(&serialized).unwrap();
        assert!(json_val.get("navidrome_password").is_none());

        // Verify file and directory permissions on Unix (created directly with 0o600 / 0o700)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir_mode = std::fs::metadata(&tmp).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700);
            let cfg_mode = std::fs::metadata(tmp.join(SERVER_CONFIG_FILENAME))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(cfg_mode, 0o600);
            let tok_mode = std::fs::metadata(tmp.join(SERVER_TOKEN_FILENAME))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(tok_mode, 0o600);
        }

        // Patch with password = None preserves existing password, video dir, and public URL
        let view2 = state
            .update_server_config(ServerConfigPatch {
                navidrome_user: Some("dj".to_string()),
                navidrome_password: None,
                sponsorblock_enabled: Some(false),
                fetch_lyrics: Some(false),
                desktop_notifications: Some(false),
                ..Default::default()
            })
            .unwrap();
        assert!(view2.has_navidrome_password);
        assert!(view2.navidrome_configured);
        assert!(!view2.sponsorblock_enabled);
        assert!(!view2.fetch_lyrics);
        assert!(!view2.desktop_notifications);
        assert_eq!(view2.navidrome_user.as_deref(), Some("dj"));
        assert_eq!(
            view2.public_url.as_deref(),
            Some("https://snap.example.com")
        );

        // Reloading from disk keeps preserved password, remote_video_dir, and public_url
        let reloaded = AppState::new(Some(tmp.clone()), None);
        assert_eq!(
            reloaded.effective_navidrome_credentials().unwrap().2,
            "supersecret"
        );
        assert_eq!(reloaded.effective_remote_video_dir(), video_dir);
        assert_eq!(
            reloaded.server_config_view().public_url.as_deref(),
            Some("https://snap.example.com")
        );

        // Clearing remote_video_dir falls back to default_download_dir()
        let view3 = state
            .update_server_config(ServerConfigPatch {
                remote_video_dir: Some(String::new()),
                public_url: Some(String::new()),
                navidrome_password: Some(String::new()),
                ..Default::default()
            })
            .unwrap();
        assert!(!view3.has_navidrome_password);
        assert!(!view3.navidrome_configured);
        assert!(view3.remote_video_dir.is_none());
        assert!(view3.public_url.is_none());
        assert_eq!(state.effective_remote_video_dir(), default_download_dir());

        // Rejects invalid schemes for public_url and remote_video_dir
        assert!(state
            .update_server_config(ServerConfigPatch {
                public_url: Some("ftp://invalid.example".to_string()),
                ..Default::default()
            })
            .is_err());
        assert!(state
            .update_server_config(ServerConfigPatch {
                remote_video_dir: Some("file:///tmp/evil".to_string()),
                ..Default::default()
            })
            .is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn resolve_effective_remote_dir_follows_precedence() {
        let tmp =
            std::env::temp_dir().join(format!("snapstream_dir_test_{}", uuid::Uuid::new_v4()));
        let nav_dir = tmp.join("nav_music");
        std::fs::create_dir_all(&nav_dir).unwrap();
        let fallback = PathBuf::from("/fallback/downloads");

        // Env override wins over configured and navidrome
        assert_eq!(
            resolve_effective_remote_dir(
                Some("/configured/path"),
                Some("/env/override"),
                Some(&nav_dir),
                fallback.clone()
            ),
            PathBuf::from("/env/override")
        );
        // Configured wins over navidrome
        assert_eq!(
            resolve_effective_remote_dir(
                Some("/configured/path"),
                None,
                Some(&nav_dir),
                fallback.clone()
            ),
            PathBuf::from("/configured/path")
        );
        // Existing navidrome/music wins over fallback
        assert_eq!(
            resolve_effective_remote_dir(None, None, Some(&nav_dir), fallback.clone()),
            nav_dir
        );
        // Missing navidrome/music falls back
        let missing = tmp.join("does_not_exist");
        assert_eq!(
            resolve_effective_remote_dir(None, None, Some(&missing), fallback.clone()),
            fallback
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn find_existing_download_status_skips_active_and_finished_but_allows_retry() {
        let state = AppState::new(None, None);
        let make = |id: &str, status: &str| RemoteDownloadStatus {
            id: id.to_string(),
            title: "Song".to_string(),
            url: "https://example.com".to_string(),
            mode: "audio".to_string(),
            quality: "opus".to_string(),
            thumbnail: None,
            percent: 0.0,
            speed: String::new(),
            eta: String::new(),
            status: status.to_string(),
            output_path: None,
            error_message: None,
            skipped_reason: None,
        };

        for status in ["queued", "downloading", "processing", "finished", "skipped"] {
            let id = format!("id_{status}");
            state.record_remote_download(make(&id, status));
            assert_eq!(
                state.find_existing_download_status(&id).as_deref(),
                Some(status)
            );
        }

        for status in ["error", "cancelled"] {
            let id = format!("id_{status}");
            state.record_remote_download(make(&id, status));
            assert!(state.find_existing_download_status(&id).is_none());
        }

        assert!(state.find_existing_download_status("unknown").is_none());
    }
}
