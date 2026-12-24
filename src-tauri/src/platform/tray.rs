#[cfg(all(not(any(target_os = "android", target_os = "ios")), not(test)))]
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Manager,
};

use crate::state::AppState;

#[cfg(all(not(any(target_os = "android", target_os = "ios")), not(test)))]
pub const MAIN_TRAY_ID: &str = "main-tray";

pub fn format_tray_status(running: bool, port: u16, active_downloads: usize) -> String {
    if running {
        let label = if active_downloads == 1 {
            "activa"
        } else {
            "activas"
        };
        format!("SnapStream · :{port} · {active_downloads} {label}")
    } else {
        "SnapStream · Servidor detenido".to_string()
    }
}

#[cfg(all(not(any(target_os = "android", target_os = "ios")), not(test)))]
pub fn refresh_tray_status(app: &AppHandle, state: &AppState) {
    let text = format_tray_status(
        state.is_server_running(),
        state.server_port,
        state.active_download_count(),
    );
    if let Some(tray) = app.tray_by_id(MAIN_TRAY_ID) {
        let _ = tray.set_tooltip(Some(text.as_str()));
    }
    state.update_tray_status_text(&text);
}

#[cfg(any(target_os = "android", target_os = "ios", test))]
pub fn refresh_tray_status(_app: &tauri::AppHandle, _state: &AppState) {}

#[cfg(target_os = "linux")]
pub fn is_appindicator_available() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        const LIBS: &[&str] = &[
            "libayatana-appindicator3.so.1",
            "libappindicator3.so.1",
            "libayatana-appindicator3.so",
            "libappindicator3.so",
        ];
        for name in LIBS {
            // SAFETY: Loading well-known system AppIndicator shared libraries read-only
            // to probe tray icon support before Tauri initializes GTK status icons.
            // We intentionally check `is_ok()` without invoking any foreign symbols.
            if unsafe { libloading::Library::new(name) }.is_ok() {
                return true;
            }
        }
        false
    })
}

#[cfg(all(
    not(target_os = "linux"),
    not(any(target_os = "android", target_os = "ios"))
))]
pub fn is_appindicator_available() -> bool {
    true
}

#[cfg(all(not(any(target_os = "android", target_os = "ios")), not(test)))]
pub fn setup_tray(app: &mut App, state: &AppState) -> Result<bool, Box<dyn std::error::Error>> {
    let has_tray = is_appindicator_available();
    if !has_tray {
        eprintln!(
            "[SnapStream] Bandeja del sistema no disponible: instala libayatana-appindicator3 \
             (por ejemplo, en Debian/Ubuntu: libayatana-appindicator3-1; en Fedora: \
             libayatana-appindicator-gtk3; en Arch: libayatana-appindicator)."
        );
        return Ok(false);
    }

    let initial_status = format_tray_status(
        state.is_server_running(),
        state.server_port,
        state.active_download_count(),
    );

    let status_item = MenuItem::with_id(app, "status", &initial_status, false, None::<&str>)?;
    let sep_top = PredefinedMenuItem::separator(app)?;
    let open_music_i = MenuItem::with_id(
        app,
        "open_music",
        "Abrir carpeta de música",
        true,
        None::<&str>,
    )?;
    let scan_navidrome_i = MenuItem::with_id(
        app,
        "scan_navidrome",
        "Escanear Navidrome",
        true,
        None::<&str>,
    )?;
    let sep_mid = PredefinedMenuItem::separator(app)?;
    let show_i = MenuItem::with_id(app, "show", "Abrir SnapStream", true, None::<&str>)?;
    let hide_i = MenuItem::with_id(app, "hide", "Ocultar a la bandeja", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Salir por completo", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &sep_top,
            &open_music_i,
            &scan_navidrome_i,
            &sep_mid,
            &show_i,
            &hide_i,
            &quit_i,
        ],
    )?;

    state.set_tray_status_item(status_item);

    let mut tray_builder = TrayIconBuilder::with_id(MAIN_TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(&initial_status)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open_music" => {
                if let Some(state) = app.try_state::<AppState>() {
                    let dir = state.effective_remote_download_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    let dir_str = dir.to_string_lossy().to_string();
                    std::thread::spawn(move || {
                        let _ = crate::platform::shell::open_in_file_manager(&dir_str);
                    });
                }
            }
            "scan_navidrome" => {
                if let Some(state) = app.try_state::<AppState>() {
                    let st = state.inner().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = crate::services::navidrome::trigger_scan(&st).await;
                    });
                }
            }
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            "hide" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.shutdown_token.cancel();
                    state.cancel_all_downloads();
                    state.set_server_running(false);
                    refresh_tray_status(app, &state);
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    if window.is_visible().unwrap_or(false) {
                        let _ = window.hide();
                    } else {
                        let _ = window.show();
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    let _ = tray_builder.build(app)?;
    refresh_tray_status(app.handle(), state);
    Ok(true)
}
