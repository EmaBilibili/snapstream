#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, Manager,
};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::state::AppState;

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

#[cfg(not(any(target_os = "android", target_os = "ios")))]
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

    let show_i = MenuItem::with_id(app, "show", "Abrir SnapStream", true, None::<&str>)?;
    let hide_i = MenuItem::with_id(app, "hide", "Ocultar a la bandeja", true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", "Salir por completo", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_i, &hide_i, &quit_i])?;

    let tooltip = if state.is_server_running() {
        format!("SnapStream - Servidor Activo (:{})", state.server_port)
    } else {
        "SnapStream - Servidor Inactivo".to_string()
    };

    let mut tray_builder = TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(tooltip)
        .on_menu_event(|app, event| match event.id.as_ref() {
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
    Ok(true)
}
