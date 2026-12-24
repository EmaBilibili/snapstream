pub mod commands;
pub mod config;
pub mod error;
pub mod models;
pub mod platform;
pub mod server;
pub mod services;
pub mod state;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use std::sync::Arc;

use tauri::Manager;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::services::events::{HeadlessProgressSink, ProgressSink, TauriProgressSink};
use crate::state::AppState;

/// Resolves the desktop app data directory matching Tauri's `app.path().app_data_dir()`
/// (`<data_dir>/com.emabilibili.snapstream`), with `SNAPSTREAM_DATA_DIR` override.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn resolve_headless_data_dir() -> Option<std::path::PathBuf> {
    if let Ok(raw) = std::env::var("SNAPSTREAM_DATA_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Some(crate::platform::shell::expand_tilde(trimmed));
        }
    }
    dirs::data_dir().map(|d| d.join("com.emabilibili.snapstream"))
}

/// Runs SnapStream in pure headless daemon mode (no GTK/WebKit/GUI initialization),
/// serving the authenticated HTTP remote API on `0.0.0.0:48792` until SIGINT/SIGTERM.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn run_headless() -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Error creando runtime Tokio: {e}"))?;
    tauri::async_runtime::set(rt.handle().clone());

    rt.block_on(async {
        let app_data_dir = resolve_headless_data_dir();
        let state = AppState::new(app_data_dir.clone(), None);
        let port = state.server_port;
        let addr = std::net::SocketAddr::from(([0, 0, 0, 0], port));

        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| format!("No se pudo enlazar en {addr}: {e}"))?;

        eprintln!(
            "SnapStream v{} headless listening on 0.0.0.0:{port}",
            env!("CARGO_PKG_VERSION")
        );
        if let Some(ref dir) = app_data_dir {
            eprintln!("[SnapStream] Data dir: {}", dir.display());
        }
        eprintln!(
            "[SnapStream] Music dir: {}",
            state.effective_remote_download_dir().display()
        );

        let shutdown_token = state.shutdown_token.clone();
        let signal_task = tokio::spawn(async move {
            #[cfg(unix)]
            {
                use tokio::signal::unix::{signal, SignalKind};
                let mut sigterm = signal(SignalKind::terminate()).ok();
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = async {
                        if let Some(ref mut s) = sigterm {
                            s.recv().await;
                        } else {
                            std::future::pending::<()>().await;
                        }
                    } => {}
                }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
            }
            eprintln!("[SnapStream] Señal de apagado recibida, cerrando...");
            shutdown_token.cancel();
        });

        let sink: Arc<dyn ProgressSink> = Arc::new(HeadlessProgressSink);
        crate::services::watchlist::start_watchlist_scheduler(sink.clone(), state.clone());
        crate::server::serve_with_listener(listener, sink, state.clone()).await;

        signal_task.abort();
        state.cancel_all_downloads();
        state.set_server_running(false);
        eprintln!("[SnapStream] Servidor headless detenido correctamente.");
        Ok(())
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();

    // Gate single-instance out of `cfg(test)` so Windows `snapstream_lib` unit test binaries
    // (which lack tauri-build's Common Controls v6 manifest) do not link `SetWindowSubclass`
    // from comctl32.dll and crash with 0xc0000139 (STATUS_ENTRYPOINT_NOT_FOUND).
    #[cfg(all(not(any(target_os = "android", target_os = "ios")), not(test)))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    }

    builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init());

    #[cfg(not(test))]
    {
        builder = builder.plugin(tauri_plugin_dialog::init());
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_autostart::init(
                tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                Some(vec!["--minimized"]),
            ))
            .plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .setup(|app| {
            let app_data_dir = app.path().app_data_dir().ok();
            let resource_dir = app.path().resource_dir().ok();
            let state = AppState::new(app_data_dir, resource_dir);
            app.manage(state.clone());

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                #[cfg(not(test))]
                let has_tray = crate::platform::tray::setup_tray(app, &state).unwrap_or(false);
                #[cfg(test)]
                let has_tray = false;
                state.set_has_tray(has_tray);

                let handle = app.handle().clone();
                let sink: Arc<dyn ProgressSink> = Arc::new(TauriProgressSink::new(handle));
                crate::services::watchlist::start_watchlist_scheduler(sink.clone(), state.clone());
                crate::server::start_embedded_server(sink, state.clone());

                let start_minimized = std::env::args()
                    .any(|arg| arg == "--minimized" || arg == "--background" || arg == "--tray");

                if let Some(window) = app.get_webview_window("main") {
                    if start_minimized {
                        if has_tray {
                            let _ = window.hide();
                        } else {
                            let _ = window.show();
                            let _ = window.minimize();
                        }
                    } else {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let has_tray = window
                    .app_handle()
                    .try_state::<AppState>()
                    .map(|s| s.has_tray())
                    .unwrap_or(false);
                if has_tray {
                    api.prevent_close();
                    let _ = window.hide();
                } else if let Some(state) = window.app_handle().try_state::<AppState>() {
                    state.shutdown_token.cancel();
                    state.cancel_all_downloads();
                    state.set_server_running(false);
                }
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_default_download_dir,
            commands::check_environment,
            commands::update_ytdlp,
            commands::install_ffmpeg,
            commands::get_media_info,
            commands::search_music,
            commands::start_download,
            commands::cancel_download,
            commands::list_local_remote_downloads,
            commands::open_path_in_file_manager,
            commands::check_tracks_exist,
            commands::scan_library_hygiene,
            commands::clean_library_items,
            commands::get_discover_feed,
            commands::get_discover_playlist,
            commands::update_discover_artists,
            commands::update_discover_dismiss,
            commands::list_watchlist,
            commands::add_watchlist_item,
            commands::remove_watchlist_item,
            commands::toggle_watchlist_item,
            commands::sync_watchlist_item,
            commands::get_server_info,
            commands::get_server_config,
            commands::save_server_config,
            commands::trigger_navidrome_scan,
            commands::regenerate_server_token,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
            commands::ping_remote_server,
            commands::send_remote_download,
            commands::get_remote_downloads,
            commands::cancel_remote_download,
            commands::get_remote_media_info,
            commands::search_remote_music,
            commands::check_remote_tracks_exist,
            commands::remote_get_discover_feed,
            commands::remote_get_discover_playlist,
            commands::remote_update_discover_artists,
            commands::remote_update_discover_dismiss,
            commands::check_latest_release,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
