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

#[tauri::command]
pub fn save_server_config(
    state: State<'_, AppState>,
    remote_download_dir: Option<String>,
    navidrome_url: Option<String>,
    navidrome_user: Option<String>,
    navidrome_password: Option<String>,
    sponsorblock_enabled: Option<bool>,
) -> AppResult<ServerConfigView> {
    state.update_server_config(ServerConfigPatch {
        remote_download_dir,
        navidrome_url,
        navidrome_user,
        navidrome_password,
        sponsorblock_enabled,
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
