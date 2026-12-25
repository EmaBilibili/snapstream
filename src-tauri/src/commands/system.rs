use tauri::{AppHandle, Manager, State};

use crate::error::AppResult;
use crate::models::{
    EnvironmentInfo, NavidromeScanResult, ReleaseInfo, ServerConfigPatch, ServerConfigView,
    ServerInfo, UpdateYtdlpResult,
};
use crate::platform::shell;
use crate::server::{get_primary_local_ip, list_local_ips};
use crate::services::{binaries, navidrome, updater};
use crate::state::AppState;

fn current_os_name() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(not(any(
        target_os = "linux",
        target_os = "windows",
        target_os = "macos",
        target_os = "android"
    )))]
    {
        std::env::consts::OS
    }
}

#[tauri::command]
pub fn get_default_download_dir(app: AppHandle) -> String {
    if let Ok(dir) = app.path().download_dir() {
        return dir.to_string_lossy().to_string();
    }
    shell::default_download_dir().to_string_lossy().to_string()
}

#[tauri::command]
pub async fn check_environment(state: State<'_, AppState>) -> AppResult<EnvironmentInfo> {
    let app_data = state.app_data_dir.clone();
    let res_dir = state.resource_dir.clone();

    let (ytdlp_opt, ffmpeg_opt) = tokio::task::spawn_blocking(move || {
        let y = binaries::find_ytdlp(app_data.as_deref(), res_dir.as_deref());
        let f = binaries::find_ffmpeg(app_data.as_deref(), res_dir.as_deref());
        (y, f)
    })
    .await
    .map_err(|e| crate::error::AppError::Internal(format!("Error comprobando entorno: {e}")))?;

    let ytdlp_version = match ytdlp_opt.as_deref() {
        Some(p) => binaries::get_ytdlp_version(p).await,
        None => None,
    };

    Ok(EnvironmentInfo {
        os: current_os_name().to_string(),
        ytdlp_found: ytdlp_opt.is_some(),
        ytdlp_path: ytdlp_opt.map(|p| p.to_string_lossy().to_string()),
        ytdlp_version,
        ffmpeg_found: ffmpeg_opt.is_some(),
        ffmpeg_path: ffmpeg_opt.map(|p| p.to_string_lossy().to_string()),
        server_running: state.is_server_running(),
        server_port: state.server_port,
    })
}

#[tauri::command]
pub async fn update_ytdlp(state: State<'_, AppState>) -> AppResult<UpdateYtdlpResult> {
    binaries::update_ytdlp(&state.http_client, state.app_data_dir.as_deref()).await
}

#[tauri::command]
pub async fn install_ffmpeg(state: State<'_, AppState>) -> AppResult<String> {
    binaries::install_ffmpeg(&state).await
}

#[tauri::command]
pub fn get_server_info(state: State<'_, AppState>) -> ServerInfo {
    let ip = get_primary_local_ip();
    let ips = list_local_ips();
    let default_remote_dir = state
        .effective_remote_download_dir()
        .to_string_lossy()
        .to_string();

    ServerInfo {
        ip,
        ips,
        port: state.server_port,
        token: state.get_server_token(),
        running: state.is_server_running(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        default_remote_dir,
    }
}

#[tauri::command]
pub fn get_server_config(state: State<'_, AppState>) -> ServerConfigView {
    state.server_config_view()
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn save_server_config(
    state: State<'_, AppState>,
    remote_download_dir: Option<String>,
    remote_video_dir: Option<String>,
    public_url: Option<String>,
    navidrome_url: Option<String>,
    navidrome_user: Option<String>,
    navidrome_password: Option<String>,
    sponsorblock_enabled: Option<bool>,
    fetch_lyrics: Option<bool>,
    desktop_notifications: Option<bool>,
    discover_country: Option<String>,
    max_concurrent_downloads: Option<u8>,
    rate_limit: Option<String>,
    organize_by_artist_album: Option<bool>,
    apply_replaygain: Option<bool>,
    cookies_browser: Option<String>,
) -> AppResult<ServerConfigView> {
    state.update_server_config(ServerConfigPatch {
        remote_download_dir,
        remote_video_dir,
        public_url,
        navidrome_url,
        navidrome_user,
        navidrome_password,
        sponsorblock_enabled,
        fetch_lyrics,
        desktop_notifications,
        discover_country,
        max_concurrent_downloads,
        rate_limit,
        organize_by_artist_album,
        apply_replaygain,
        cookies_browser,
    })
}

#[tauri::command]
pub async fn trigger_navidrome_scan(state: State<'_, AppState>) -> AppResult<NavidromeScanResult> {
    navidrome::trigger_scan(&state).await
}

#[tauri::command]
pub fn regenerate_server_token(state: State<'_, AppState>) -> String {
    state.regenerate_server_token()
}

#[tauri::command]
pub async fn check_latest_release(state: State<'_, AppState>) -> AppResult<ReleaseInfo> {
    updater::fetch_latest_release(&state.http_client).await
}

#[cfg(target_os = "linux")]
fn linux_appimage_path() -> Option<String> {
    std::env::var("APPIMAGE")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

#[cfg(target_os = "linux")]
fn linux_autostart_desktop_path() -> AppResult<std::path::PathBuf> {
    let config_root = dirs::config_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .ok_or_else(|| {
            crate::error::AppError::Io(
                "No se pudo determinar la carpeta ~/.config/autostart".to_string(),
            )
        })?;
    Ok(config_root.join("autostart").join("SnapStream.desktop"))
}

#[cfg(target_os = "linux")]
fn build_linux_appimage_desktop_entry(appimage_path: &str) -> String {
    let escaped = appimage_path.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=SnapStream\n\
         Comment=Cross-platform media downloader and remote music manager\n\
         Exec=\"{escaped}\" --minimized\n\
         Icon=snapstream\n\
         Terminal=false\n\
         Categories=AudioVideo;Audio;Video;Network;\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

#[tauri::command]
pub fn get_autostart_enabled(app: AppHandle) -> AppResult<bool> {
    #[cfg(target_os = "linux")]
    {
        if linux_appimage_path().is_some() {
            let desktop_path = linux_autostart_desktop_path()?;
            if !desktop_path.is_file() {
                return Ok(false);
            }
            let content = std::fs::read_to_string(&desktop_path).unwrap_or_default();
            let hidden = content
                .lines()
                .any(|line| line.trim().eq_ignore_ascii_case("Hidden=true"));
            return Ok(!hidden);
        }
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch()
            .is_enabled()
            .map_err(|e| crate::error::AppError::Internal(format!("Error leyendo autostart: {e}")))
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch()
            .is_enabled()
            .map_err(|e| crate::error::AppError::Internal(format!("Error leyendo autostart: {e}")))
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = app;
        Ok(false)
    }
}

#[tauri::command]
pub fn set_autostart_enabled(app: AppHandle, enabled: bool) -> AppResult<bool> {
    #[cfg(target_os = "linux")]
    {
        if let Some(appimage) = linux_appimage_path() {
            let desktop_path = linux_autostart_desktop_path()?;
            if enabled {
                if let Some(parent) = desktop_path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| {
                        crate::error::AppError::Io(format!(
                            "No se pudo crear ~/.config/autostart: {e}"
                        ))
                    })?;
                }
                let entry = build_linux_appimage_desktop_entry(&appimage);
                std::fs::write(&desktop_path, entry).map_err(|e| {
                    crate::error::AppError::Io(format!(
                        "No se pudo escribir SnapStream.desktop: {e}"
                    ))
                })?;
                return Ok(true);
            } else {
                if desktop_path.exists() {
                    std::fs::remove_file(&desktop_path).map_err(|e| {
                        crate::error::AppError::Io(format!(
                            "No se pudo eliminar SnapStream.desktop: {e}"
                        ))
                    })?;
                }
                use tauri_plugin_autostart::ManagerExt;
                let _ = app.autolaunch().disable();
                return Ok(false);
            }
        }
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        if enabled {
            manager.enable().map_err(|e| {
                crate::error::AppError::Internal(format!("No se pudo activar autostart: {e}"))
            })?;
        } else {
            manager.disable().map_err(|e| {
                crate::error::AppError::Internal(format!("No se pudo desactivar autostart: {e}"))
            })?;
        }
        manager.is_enabled().map_err(|e| {
            crate::error::AppError::Internal(format!("Error verificando autostart: {e}"))
        })
    }

    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        let manager = app.autolaunch();
        if enabled {
            manager.enable().map_err(|e| {
                crate::error::AppError::Internal(format!("No se pudo activar autostart: {e}"))
            })?;
        } else {
            manager.disable().map_err(|e| {
                crate::error::AppError::Internal(format!("No se pudo desactivar autostart: {e}"))
            })?;
        }
        manager.is_enabled().map_err(|e| {
            crate::error::AppError::Internal(format!("Error verificando autostart: {e}"))
        })
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        let _ = (app, enabled);
        Ok(false)
    }
}
