pub mod commands;
pub mod config;
pub mod error;
pub mod models;
pub mod platform;
pub mod server;
pub mod services;
pub mod state;

use tauri::Manager;

use crate::state::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir().ok();
            let resource_dir = app.path().resource_dir().ok();
            let state = AppState::new(app_data_dir, resource_dir);
            app.manage(state.clone());

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let handle = app.handle().clone();
                crate::server::start_embedded_server(handle, state.clone());

                let has_tray = crate::platform::tray::setup_tray(app, &state).unwrap_or(false);

                if std::env::args()
                    .any(|arg| arg == "--minimized" || arg == "--background" || arg == "--tray")
                {
                    if let Some(window) = app.get_webview_window("main") {
                        if has_tray {
                            let _ = window.hide();
                        } else {
                            let _ = window.minimize();
                        }
                    }
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if crate::platform::tray::is_appindicator_available() {
                    let _ = window.hide();
                } else {
                    let _ = window.minimize();
                }
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_default_download_dir,
            commands::check_environment,
            commands::update_ytdlp,
            commands::get_media_info,
            commands::search_music,
            commands::start_download,
            commands::cancel_download,
            commands::open_path_in_file_manager,
            commands::check_tracks_exist,
            commands::get_server_info,
            commands::get_server_config,
            commands::save_server_config,
            commands::trigger_navidrome_scan,
            commands::regenerate_server_token,
            commands::ping_remote_server,
            commands::send_remote_download,
            commands::get_remote_downloads,
            commands::cancel_remote_download,
            commands::get_remote_media_info,
            commands::search_remote_music,
            commands::check_remote_tracks_exist,
            commands::check_latest_release,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
