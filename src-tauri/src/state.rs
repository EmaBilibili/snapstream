use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::config::{MAX_CONCURRENT_DOWNLOADS, SERVER_PORT, SERVER_TOKEN_FILENAME};
use crate::models::{DownloadProgress, RemoteDownloadStatus};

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
    pub server_running: Arc<AtomicBool>,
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

        Self {
            http_client,
            download_semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS)),
            active_downloads: Arc::new(Mutex::new(HashMap::new())),
            remote_downloads: Arc::new(Mutex::new(VecDeque::new())),
            server_token: Arc::new(Mutex::new(token)),
            server_running: Arc::new(AtomicBool::new(false)),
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
    std::fs::create_dir_all(app_data_dir)?;
    let path = app_data_dir.join(SERVER_TOKEN_FILENAME);
    let tmp_path = app_data_dir.join(format!("{SERVER_TOKEN_FILENAME}.tmp"));
    std::fs::write(&tmp_path, token)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp_path, &path)?;
    Ok(())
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
    use super::build_webpki_http_client;

    #[test]
    fn android_webpki_http_client_builds_without_platform_verifier_panic() {
        let _client = build_webpki_http_client();
    }
}
