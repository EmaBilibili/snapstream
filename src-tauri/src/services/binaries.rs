use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

use crate::config::YTDLP_UPDATE_TIMEOUT_SECS;
use crate::error::{AppError, AppResult};
use crate::models::UpdateYtdlpResult;
use crate::platform::process::configure_tokio_command;

const EXE_SUFFIX: &str = std::env::consts::EXE_SUFFIX;

fn ytdlp_filename() -> String {
    format!("yt-dlp{EXE_SUFFIX}")
}

fn target_triple() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "x86_64-unknown-linux-gnu"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "aarch64-unknown-linux-gnu"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "x86_64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "aarch64-pc-windows-msvc"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "aarch64-apple-darwin"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "x86_64-apple-darwin"
    }
    #[cfg(not(any(
        all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(
            target_os = "windows",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(
            target_os = "macos",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
    )))]
    {
        "unknown"
    }
}

fn is_usable_binary(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.len() > 1024
}

/// Resolves the best available `yt-dlp` binary path in priority order:
/// 1. `<app_data_dir>/bin/yt-dlp[.exe]` (user-updated standalone binary)
/// 2. Relative to current executable (with and without Tauri target triple)
/// 3. `<resource_dir>/binaries/...`
/// 4. System `PATH` via `which`
/// 5. `~/.local/bin/yt-dlp[.exe]`
/// 6. Dev workspace `binaries/` fallback
pub fn find_ytdlp(app_data_dir: Option<&Path>, resource_dir: Option<&Path>) -> Option<PathBuf> {
    let plain = ytdlp_filename();
    let tripled = format!("yt-dlp-{}{EXE_SUFFIX}", target_triple());

    if let Some(data_dir) = app_data_dir {
        let candidate = data_dir.join("bin").join(&plain);
        if is_usable_binary(&candidate) {
            return Some(candidate);
        }
    }

    if let Ok(mut exe_dir) = std::env::current_exe() {
        exe_dir.pop();
        for rel in [
            exe_dir.join(&plain),
            exe_dir.join(&tripled),
            exe_dir.join("binaries").join(&plain),
            exe_dir.join("binaries").join(&tripled),
        ] {
            if is_usable_binary(&rel) {
                return Some(rel);
            }
        }
    }

    if let Some(res_dir) = resource_dir {
        for rel in [
            res_dir.join(&plain),
            res_dir.join(&tripled),
            res_dir.join("binaries").join(&plain),
            res_dir.join("binaries").join(&tripled),
        ] {
            if is_usable_binary(&rel) {
                return Some(rel);
            }
        }
    }

    if let Ok(p) = which::which("yt-dlp") {
        if is_usable_binary(&p) {
            return Some(p);
        }
    }

    if let Some(home) = dirs::home_dir() {
        let local_bin = home.join(".local").join("bin").join(&plain);
        if is_usable_binary(&local_bin) {
            return Some(local_bin);
        }
    }

    [
        PathBuf::from("binaries").join(&tripled),
        PathBuf::from("binaries").join(&plain),
        PathBuf::from("src-tauri/binaries").join(&tripled),
        PathBuf::from("src-tauri/binaries").join(&plain),
    ]
    .into_iter()
    .find(|dev_path| is_usable_binary(dev_path))
}

/// Resolves the `ffmpeg` binary path across PATH and common install locations.
pub fn find_ffmpeg(app_data_dir: Option<&Path>, resource_dir: Option<&Path>) -> Option<PathBuf> {
    let plain = format!("ffmpeg{EXE_SUFFIX}");

    if let Some(data_dir) = app_data_dir {
        let candidate = data_dir.join("bin").join(&plain);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Ok(mut exe_dir) = std::env::current_exe() {
        exe_dir.pop();
        for rel in [exe_dir.join(&plain), exe_dir.join("binaries").join(&plain)] {
            if rel.is_file() {
                return Some(rel);
            }
        }
    }

    if let Some(res_dir) = resource_dir {
        for rel in [res_dir.join(&plain), res_dir.join("binaries").join(&plain)] {
            if rel.is_file() {
                return Some(rel);
            }
        }
    }

    if let Ok(p) = which::which("ffmpeg") {
        return Some(p);
    }

    if let Some(home) = dirs::home_dir() {
        let local_bin = home.join(".local").join("bin").join(&plain);
        if local_bin.is_file() {
            return Some(local_bin);
        }
    }

    None
}

/// Checks the installed `yt-dlp` version with a short timeout.
pub async fn get_ytdlp_version(path: &Path) -> Option<String> {
    let mut cmd = Command::new(path);
    cmd.arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    configure_tokio_command(&mut cmd);

    let output = tokio::time::timeout(Duration::from_secs(5), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

/// Downloads the official standalone `yt-dlp` binary for the current OS into
/// `<app_data_dir>/bin/yt-dlp[.exe]` atomically over HTTPS.
pub async fn update_ytdlp(
    client: &reqwest::Client,
    app_data_dir: Option<&Path>,
) -> AppResult<UpdateYtdlpResult> {
    let base_dir = app_data_dir
        .map(Path::to_path_buf)
        .or_else(|| dirs::data_local_dir().map(|d| d.join("snapstream")))
        .ok_or_else(|| {
            AppError::Io("No se pudo determinar la carpeta de datos de la app".to_string())
        })?;

    let download_url = standalone_ytdlp_url()?;
    let bin_dir = base_dir.join("bin");
    tokio::fs::create_dir_all(&bin_dir)
        .await
        .map_err(|e| AppError::Io(format!("No se pudo crear {}: {e}", bin_dir.display())))?;

    let dest_path = bin_dir.join(ytdlp_filename());
    let tmp_path = bin_dir.join(format!("{}.tmp", ytdlp_filename()));

    let resp = tokio::time::timeout(
        Duration::from_secs(YTDLP_UPDATE_TIMEOUT_SECS),
        client
            .get(download_url)
            .header(
                "User-Agent",
                format!("SnapStream/{}", env!("CARGO_PKG_VERSION")),
            )
            .send(),
    )
    .await
    .map_err(|_| AppError::Timeout("Tiempo de espera agotado descargando yt-dlp".to_string()))?
    .map_err(|e| AppError::Network(format!("Error descargando yt-dlp: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub respondió con HTTP {} al descargar yt-dlp",
            resp.status()
        )));
    }

    let bytes = tokio::time::timeout(Duration::from_secs(YTDLP_UPDATE_TIMEOUT_SECS), resp.bytes())
        .await
        .map_err(|_| AppError::Timeout("Tiempo de espera agotado leyendo yt-dlp".to_string()))?
        .map_err(|e| AppError::Network(format!("Error leyendo binario de yt-dlp: {e}")))?;

    if bytes.len() < 100_000 {
        return Err(AppError::Network(
            "El archivo descargado de yt-dlp parece incompleto".to_string(),
        ));
    }

    tokio::fs::write(&tmp_path, &bytes)
        .await
        .map_err(|e| AppError::Io(format!("No se pudo escribir archivo temporal: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o755))
            .await
            .map_err(|e| AppError::Io(format!("No se pudo marcar yt-dlp como ejecutable: {e}")))?;
    }

    tokio::fs::rename(&tmp_path, &dest_path)
        .await
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp_path);
            AppError::Io(format!("No se pudo instalar yt-dlp: {e}"))
        })?;

    let version = get_ytdlp_version(&dest_path).await;
    let message = match &version {
        Some(v) => format!("yt-dlp actualizado correctamente a la versión {v}"),
        None => "yt-dlp descargado correctamente".to_string(),
    };

    Ok(UpdateYtdlpResult {
        updated: true,
        version,
        message,
    })
}

fn standalone_ytdlp_url() -> AppResult<&'static str> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Ok("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux")
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Ok("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64")
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Ok("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe")
    }
    #[cfg(all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        Ok("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos")
    }
    #[cfg(not(any(
        all(
            target_os = "linux",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
        all(target_os = "windows", target_arch = "x86_64"),
        all(
            target_os = "macos",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ),
    )))]
    {
        Err(AppError::Process(
            "Actualización automática de yt-dlp no soportada en esta plataforma".to_string(),
        ))
    }
}

/// Discovers an installed desktop browser suitable for yt-dlp `--cookies-from-browser`.
pub fn get_browser_cookie_arg() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let mut checks: Vec<(&str, PathBuf)> = Vec::new();
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            let pf = PathBuf::from(pf);
            checks.push((
                "brave",
                pf.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ));
            checks.push(("chrome", pf.join(r"Google\Chrome\Application\chrome.exe")));
            checks.push(("firefox", pf.join(r"Mozilla Firefox\firefox.exe")));
            checks.push(("edge", pf.join(r"Microsoft\Edge\Application\msedge.exe")));
        }
        if let Some(pf86) = std::env::var_os("ProgramFiles(x86)") {
            let pf86 = PathBuf::from(pf86);
            checks.push(("edge", pf86.join(r"Microsoft\Edge\Application\msedge.exe")));
            checks.push(("chrome", pf86.join(r"Google\Chrome\Application\chrome.exe")));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            checks.push(("vivaldi", local.join(r"Vivaldi\Application\vivaldi.exe")));
            checks.push(("opera", local.join(r"Programs\Opera\opera.exe")));
            checks.push((
                "brave",
                local.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"),
            ));
        }
        for (browser, path) in checks {
            if path.is_file() {
                return Some(browser.to_string());
            }
        }
        for (bin, browser) in [
            ("brave", "brave"),
            ("chrome", "chrome"),
            ("msedge", "edge"),
            ("firefox", "firefox"),
            ("vivaldi", "vivaldi"),
            ("opera", "opera"),
        ] {
            if which::which(bin).is_ok() {
                return Some(browser.to_string());
            }
        }
        return None;
    }

    #[cfg(all(
        not(target_os = "windows"),
        not(any(target_os = "android", target_os = "ios"))
    ))]
    {
        let candidates = [
            ("brave", "brave"),
            ("brave-browser", "brave"),
            ("google-chrome", "chrome"),
            ("google-chrome-stable", "chrome"),
            ("chromium", "chromium"),
            ("firefox", "firefox"),
            ("zen-browser", "firefox"),
            ("vivaldi", "vivaldi"),
            ("opera", "opera"),
            ("microsoft-edge", "edge"),
            ("msedge", "edge"),
        ];
        for (bin, browser_name) in candidates {
            if which::which(bin).is_ok() {
                return Some(browser_name.to_string());
            }
        }
        #[cfg(target_os = "macos")]
        {
            let mac_apps = [
                ("/Applications/Brave Browser.app", "brave"),
                ("/Applications/Google Chrome.app", "chrome"),
                ("/Applications/Firefox.app", "firefox"),
                ("/Applications/Microsoft Edge.app", "edge"),
                ("/Applications/Vivaldi.app", "vivaldi"),
                ("/Applications/Safari.app", "safari"),
            ];
            for (path, browser) in mac_apps {
                if Path::new(path).exists() {
                    return Some(browser.to_string());
                }
            }
        }
        None
    }

    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        None
    }
}

/// Checks whether Node.js is available for yt-dlp JS signature runtime.
pub fn has_node_runtime() -> bool {
    which::which("node").is_ok()
}
