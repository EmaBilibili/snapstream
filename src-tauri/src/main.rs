// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if std::env::args().any(|arg| arg == "--headless") {
        if let Err(err) = snapstream_lib::run_headless() {
            eprintln!("[SnapStream] Error fatal en modo headless: {err}");
            std::process::exit(1);
        }
        return;
    }

    snapstream_lib::run()
}
