use tauri::Emitter;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::Manager;

use crate::models::{DownloadProgress, RemoteDownloadStatus};
use crate::state::AppState;

/// Abstraction over event/UI notifications so the downloader and embedded HTTP server
/// work cleanly in both Tauri GUI mode and `--headless` daemon mode.
pub trait ProgressSink: Send + Sync {
    fn emit_progress(&self, progress: &DownloadProgress);
    fn emit_remote_queued(&self, status: &RemoteDownloadStatus);
    fn refresh_tray(&self, state: &AppState);
    fn notify_download_finished(
        &self,
        state: &AppState,
        title: &str,
        success: bool,
        error: Option<&str>,
    );
}

/// Tauri-backed implementation that emits frontend events, refreshes the desktop system tray,
/// and sends native OS notifications when the main window is hidden or minimized.
pub struct TauriProgressSink {
    app: tauri::AppHandle,
}

impl TauriProgressSink {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl ProgressSink for TauriProgressSink {
    fn emit_progress(&self, progress: &DownloadProgress) {
        let _ = self.app.emit("download-progress", progress);
    }

    fn emit_remote_queued(&self, status: &RemoteDownloadStatus) {
        let _ = self.app.emit("remote-download-queued", status);
    }

    fn refresh_tray(&self, state: &AppState) {
        crate::platform::tray::refresh_tray_status(&self.app, state);
    }

    fn notify_download_finished(
        &self,
        state: &AppState,
        title: &str,
        success: bool,
        error: Option<&str>,
    ) {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            if !state.server_config().desktop_notifications {
                return;
            }

            let window_inactive = match self.app.get_webview_window("main") {
                Some(window) => {
                    let visible = window.is_visible().unwrap_or(true);
                    let minimized = window.is_minimized().unwrap_or(false);
                    !visible || minimized
                }
                None => true,
            };

            if !window_inactive {
                return;
            }

            use tauri_plugin_notification::NotificationExt;
            let (heading, body) = if success {
                ("Descarga completada", title.to_string())
            } else {
                let detail = error.unwrap_or("Error desconocido");
                ("Error en la descarga", format!("{title} — {detail}"))
            };

            let _ = self
                .app
                .notification()
                .builder()
                .title(heading)
                .body(body)
                .show();
        }

        #[cfg(any(target_os = "android", target_os = "ios"))]
        let _ = (state, title, success, error);
    }
}

/// Headless daemon implementation that logs download milestones to stderr with zero GUI/GTK usage.
pub struct HeadlessProgressSink;

impl ProgressSink for HeadlessProgressSink {
    fn emit_progress(&self, progress: &DownloadProgress) {
        match progress.status.as_str() {
            "queued" => {
                eprintln!("[SnapStream] En cola: {}", progress.id);
            }
            "finished" => {
                let out = progress.output_path.as_deref().unwrap_or("(sin ruta)");
                eprintln!("[SnapStream] Descarga finalizada [{}]: {out}", progress.id);
            }
            "skipped" => {
                let reason = progress.skipped_reason.as_deref().unwrap_or("ya existe");
                eprintln!("[SnapStream] Omitida [{}]: {reason}", progress.id);
            }
            "cancelled" => {
                eprintln!("[SnapStream] Cancelada [{}]", progress.id);
            }
            "error" => {
                let err = progress
                    .error_message
                    .as_deref()
                    .unwrap_or("Error desconocido");
                eprintln!("[SnapStream] Error [{}]: {err}", progress.id);
            }
            _ => {}
        }
    }

    fn emit_remote_queued(&self, status: &RemoteDownloadStatus) {
        eprintln!(
            "[SnapStream] Descarga remota encolada [{}]: {} ({}/{})",
            status.id, status.title, status.mode, status.quality
        );
    }

    fn refresh_tray(&self, _state: &AppState) {}

    fn notify_download_finished(
        &self,
        _state: &AppState,
        title: &str,
        success: bool,
        error: Option<&str>,
    ) {
        if success {
            eprintln!("[SnapStream] Completada: {title}");
        } else {
            eprintln!(
                "[SnapStream] Falló '{title}': {}",
                error.unwrap_or("Error desconocido")
            );
        }
    }
}
