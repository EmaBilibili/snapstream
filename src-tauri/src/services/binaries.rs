use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::process::Command;

use crate::config::YTDLP_UPDATE_TIMEOUT_SECS;
use crate::error::{AppError, AppResult};
use crate::models::UpdateYtdlpResult;
use crate::platform::process::configure_tokio_command;
use crate::state::AppState;

const EXE_SUFFIX: &str = std::env::consts::EXE_SUFFIX;
const YTDLP_SHA256SUMS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
#[cfg(windows)]
const WINDOWS_FFMPEG_ZIP_URL: &str =
    "https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";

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

/// Computes the lowercase hex SHA-256 digest of a byte slice.
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    format!("{digest:x}")
}

/// Parses a standard `SHA2-256SUMS` manifest and returns the 64-char lowercase hex hash
/// matching `expected_filename` (supporting both `<hash>  <name>` and `<hash> *<name>`).
pub fn parse_sha256_sums(sums_text: &str, expected_filename: &str) -> Option<String> {
    for line in sums_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let file = parts
            .next()?
            .trim()
            .trim_start_matches('*')
            .trim_start_matches("./");
        if file == expected_filename
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Verifies `bytes` against `expected_filename`'s entry in `SHA2-256SUMS`.
pub fn verify_sha256_bytes(
    bytes: &[u8],
    sums_text: &str,
    expected_filename: &str,
) -> AppResult<()> {
    let expected = parse_sha256_sums(sums_text, expected_filename).ok_or_else(|| {
        AppError::SecurityViolation(format!(
            "No se encontró el hash SHA-256 para '{expected_filename}' en SHA2-256SUMS"
        ))
    })?;
    let actual = compute_sha256_hex(bytes);
    if !crate::state::constant_time_eq(&actual, &expected) {
        return Err(AppError::SecurityViolation(format!(
            "Verificación SHA-256 fallida para '{expected_filename}': esperado {expected}, obtenido {actual}"
        )));
    }
    Ok(())
}

/// Downloads the official standalone `yt-dlp` binary for the current OS into
/// `<app_data_dir>/bin/yt-dlp[.exe]` atomically over HTTPS after SHA-256 verification.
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

    let (asset_name, download_url) = standalone_ytdlp_asset()?;
    let bin_dir = base_dir.join("bin");
    tokio::fs::create_dir_all(&bin_dir)
        .await
        .map_err(|e| AppError::Io(format!("No se pudo crear {}: {e}", bin_dir.display())))?;

    let dest_path = bin_dir.join(ytdlp_filename());
    let tmp_path = bin_dir.join(format!("{}.tmp", ytdlp_filename()));
    let user_agent = format!("SnapStream/{}", env!("CARGO_PKG_VERSION"));

    let sums_resp = tokio::time::timeout(
        Duration::from_secs(30),
        client
            .get(YTDLP_SHA256SUMS_URL)
            .header("User-Agent", &user_agent)
            .send(),
    )
    .await
    .map_err(|_| {
        AppError::Timeout("Tiempo de espera agotado descargando SHA2-256SUMS".to_string())
    })?
    .map_err(|e| AppError::Network(format!("Error descargando SHA2-256SUMS de yt-dlp: {e}")))?;

    if !sums_resp.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub respondió con HTTP {} al descargar SHA2-256SUMS",
            sums_resp.status()
        )));
    }

    let sums_text = tokio::time::timeout(Duration::from_secs(30), sums_resp.text())
        .await
        .map_err(|_| {
            AppError::Timeout("Tiempo de espera agotado leyendo SHA2-256SUMS".to_string())
        })?
        .map_err(|e| AppError::Network(format!("Error leyendo SHA2-256SUMS: {e}")))?;

    let resp = tokio::time::timeout(
        Duration::from_secs(YTDLP_UPDATE_TIMEOUT_SECS),
        client
            .get(download_url)
            .header("User-Agent", &user_agent)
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

    verify_sha256_bytes(&bytes, &sums_text, asset_name)?;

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
        Some(v) => format!("yt-dlp actualizado y verificado (SHA-256) a la versión {v}"),
        None => "yt-dlp descargado y verificado correctamente".to_string(),
    };

    Ok(UpdateYtdlpResult {
        updated: true,
        version,
        message,
    })
}

fn standalone_ytdlp_asset() -> AppResult<(&'static str, &'static str)> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Ok((
            "yt-dlp_linux",
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux",
        ))
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Ok((
            "yt-dlp_linux_aarch64",
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64",
        ))
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Ok((
            "yt-dlp.exe",
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
        ))
    }
    #[cfg(all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        Ok((
            "yt-dlp_macos",
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos",
        ))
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

/// Extracts `ffmpeg.exe` and `ffprobe.exe` safely from a downloaded Windows FFmpeg ZIP archive
/// into `bin_dir`, ignoring any directory traversal or unrelated files.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn extract_ffmpeg_from_zip(zip_path: &Path, bin_dir: &Path) -> AppResult<(PathBuf, PathBuf)> {
    std::fs::create_dir_all(bin_dir)
        .map_err(|e| AppError::Io(format!("No se pudo crear {}: {e}", bin_dir.display())))?;

    let file = std::fs::File::open(zip_path)
        .map_err(|e| AppError::Io(format!("No se pudo abrir el ZIP de FFmpeg: {e}")))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| AppError::Process(format!("Archivo ZIP de FFmpeg inválido: {e}")))?;

    let mut extracted_ffmpeg: Option<PathBuf> = None;
    let mut extracted_ffprobe: Option<PathBuf> = None;

    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| AppError::Process(format!("Error leyendo entrada del ZIP: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = enclosed.file_name().and_then(|n| n.to_str()) else {
            continue;
        };

        let target_name = if file_name.eq_ignore_ascii_case("ffmpeg.exe") {
            "ffmpeg.exe"
        } else if file_name.eq_ignore_ascii_case("ffprobe.exe") {
            "ffprobe.exe"
        } else {
            continue;
        };

        let tmp_dest = bin_dir.join(format!("{target_name}.tmp"));
        let final_dest = bin_dir.join(target_name);
        let mut out = std::fs::File::create(&tmp_dest)
            .map_err(|e| AppError::Io(format!("No se pudo crear {target_name}: {e}")))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|e| AppError::Io(format!("Error extrayendo {target_name}: {e}")))?;
        drop(out);

        std::fs::rename(&tmp_dest, &final_dest).map_err(|e| {
            let _ = std::fs::remove_file(&tmp_dest);
            AppError::Io(format!("No se pudo instalar {target_name}: {e}"))
        })?;

        if target_name == "ffmpeg.exe" {
            extracted_ffmpeg = Some(final_dest);
        } else {
            extracted_ffprobe = Some(final_dest);
        }

        if extracted_ffmpeg.is_some() && extracted_ffprobe.is_some() {
            break;
        }
    }

    let ffmpeg = extracted_ffmpeg.ok_or_else(|| {
        AppError::Process("El paquete ZIP descargado no contenía ffmpeg.exe".to_string())
    })?;
    let ffprobe = extracted_ffprobe.ok_or_else(|| {
        AppError::Process("El paquete ZIP descargado no contenía ffprobe.exe".to_string())
    })?;

    Ok((ffmpeg, ffprobe))
}

#[cfg(windows)]
async fn get_ffmpeg_version_line(path: &Path) -> Option<String> {
    let mut cmd = Command::new(path);
    cmd.arg("-version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    configure_tokio_command(&mut cmd);

    let output = tokio::time::timeout(Duration::from_secs(8), cmd.output())
        .await
        .ok()?
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Downloads and installs `ffmpeg.exe` + `ffprobe.exe` into `<app_data_dir>/bin/` on Windows.
/// On Linux/macOS returns the existing path or package-manager installation instructions.
pub async fn install_ffmpeg(state: &AppState) -> AppResult<String> {
    #[cfg(windows)]
    {
        use tokio::io::AsyncWriteExt;

        let base_dir = state
            .app_data_dir
            .clone()
            .or_else(|| dirs::data_local_dir().map(|d| d.join("snapstream")))
            .ok_or_else(|| {
                AppError::Io("No se pudo determinar la carpeta de datos de la app".to_string())
            })?;
        let bin_dir = base_dir.join("bin");
        tokio::fs::create_dir_all(&bin_dir)
            .await
            .map_err(|e| AppError::Io(format!("No se pudo crear {}: {e}", bin_dir.display())))?;

        let zip_tmp = bin_dir.join("ffmpeg-download.zip.tmp");
        let _ = tokio::fs::remove_file(&zip_tmp).await;

        let mut resp = tokio::time::timeout(
            Duration::from_secs(60),
            state
                .http_client
                .get(WINDOWS_FFMPEG_ZIP_URL)
                .header(
                    "User-Agent",
                    format!("SnapStream/{}", env!("CARGO_PKG_VERSION")),
                )
                .send(),
        )
        .await
        .map_err(|_| {
            AppError::Timeout("Tiempo de espera agotado conectando para FFmpeg".to_string())
        })?
        .map_err(|e| AppError::Network(format!("Error descargando FFmpeg: {e}")))?;

        if !resp.status().is_success() {
            return Err(AppError::Network(format!(
                "GitHub respondió con HTTP {} al descargar FFmpeg",
                resp.status()
            )));
        }

        if let Some(len) = resp.content_length() {
            if len as usize > crate::config::MAX_FFMPEG_ZIP_BYTES {
                return Err(AppError::SecurityViolation(
                    "El paquete de FFmpeg excede el límite de seguridad de 250 MB".to_string(),
                ));
            }
        }

        let mut file = tokio::fs::File::create(&zip_tmp)
            .await
            .map_err(|e| AppError::Io(format!("No se pudo crear ZIP temporal de FFmpeg: {e}")))?;
        let mut total_written: usize = 0;

        loop {
            let chunk_opt = tokio::time::timeout(Duration::from_secs(120), resp.chunk())
                .await
                .map_err(|_| {
                    let _ = std::fs::remove_file(&zip_tmp);
                    AppError::Timeout("Tiempo de espera agotado descargando FFmpeg".to_string())
                })?
                .map_err(|e| {
                    let _ = std::fs::remove_file(&zip_tmp);
                    AppError::Network(format!("Error leyendo paquete de FFmpeg: {e}"))
                })?;

            let Some(chunk) = chunk_opt else {
                break;
            };
            total_written = total_written.saturating_add(chunk.len());
            if total_written > crate::config::MAX_FFMPEG_ZIP_BYTES {
                drop(file);
                let _ = tokio::fs::remove_file(&zip_tmp).await;
                return Err(AppError::SecurityViolation(
                    "El paquete de FFmpeg excede el límite de seguridad de 250 MB".to_string(),
                ));
            }
            file.write_all(&chunk).await.map_err(|e| {
                let _ = std::fs::remove_file(&zip_tmp);
                AppError::Io(format!("Error escribiendo ZIP de FFmpeg: {e}"))
            })?;
        }

        file.flush()
            .await
            .map_err(|e| AppError::Io(format!("Error finalizando ZIP de FFmpeg: {e}")))?;
        drop(file);

        let zip_for_extract = zip_tmp.clone();
        let bin_for_extract = bin_dir.clone();
        let extract_res = tokio::task::spawn_blocking(move || {
            let res = extract_ffmpeg_from_zip(&zip_for_extract, &bin_for_extract);
            let _ = std::fs::remove_file(&zip_for_extract);
            res
        })
        .await
        .map_err(|e| AppError::Internal(format!("Error extrayendo FFmpeg: {e}")))?;

        let (ffmpeg_path, _ffprobe_path) = extract_res?;
        let version_line = get_ffmpeg_version_line(&ffmpeg_path).await.ok_or_else(|| {
            AppError::Process(
                "FFmpeg se extrajo pero falló la verificación `ffmpeg.exe -version`".to_string(),
            )
        })?;

        Ok(format!(
            "FFmpeg instalado correctamente en {} ({version_line})",
            ffmpeg_path.display()
        ))
    }

    #[cfg(not(windows))]
    {
        if let Some(existing) =
            find_ffmpeg(state.app_data_dir.as_deref(), state.resource_dir.as_deref())
        {
            return Ok(format!(
                "FFmpeg ya está instalado en {}",
                existing.display()
            ));
        }

        Err(AppError::InvalidInput(
            "La instalación automática de FFmpeg solo está disponible en Windows. Instálalo con tu gestor de paquetes: `sudo pacman -S ffmpeg` (Arch), `sudo apt install ffmpeg` (Debian/Ubuntu) o `brew install ffmpeg` (macOS)."
                .to_string(),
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
        None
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sha256_sums_and_verifies_payload_bytes() {
        let payload = b"snapstream-test-binary-payload";
        let expected_hash = compute_sha256_hex(payload);
        let manifest = format!(
            "# yt-dlp checksums\n\
             0000000000000000000000000000000000000000000000000000000000000000  yt-dlp_macos\n\
             {}  yt-dlp_linux\n\
             {} *yt-dlp.exe\n",
            expected_hash.to_ascii_uppercase(),
            expected_hash
        );

        assert_eq!(
            parse_sha256_sums(&manifest, "yt-dlp_linux").as_deref(),
            Some(expected_hash.as_str())
        );
        assert_eq!(
            parse_sha256_sums(&manifest, "yt-dlp.exe").as_deref(),
            Some(expected_hash.as_str())
        );
        assert!(parse_sha256_sums(&manifest, "nonexistent").is_none());

        assert!(verify_sha256_bytes(payload, &manifest, "yt-dlp_linux").is_ok());
        assert!(verify_sha256_bytes(b"tampered", &manifest, "yt-dlp_linux").is_err());
        assert!(verify_sha256_bytes(payload, &manifest, "missing_bin").is_err());
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn extracts_ffmpeg_and_ffprobe_from_zip_and_ignores_unrelated_entries() {
        use std::io::Write;
        use zip::write::SimpleFileOptions;

        let tmp =
            std::env::temp_dir().join(format!("snapstream_zip_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();
        let zip_path = tmp.join("ffmpeg.zip");
        let bin_dir = tmp.join("bin");

        {
            let file = std::fs::File::create(&zip_path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            writer
                .start_file("ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe", opts)
                .unwrap();
            writer.write_all(b"fake-ffmpeg-binary").unwrap();

            writer
                .start_file("ffmpeg-master-latest-win64-gpl/bin/ffprobe.exe", opts)
                .unwrap();
            writer.write_all(b"fake-ffprobe-binary").unwrap();

            writer
                .start_file("ffmpeg-master-latest-win64-gpl/README.txt", opts)
                .unwrap();
            writer.write_all(b"readme").unwrap();

            writer.finish().unwrap();
        }

        let (ffmpeg, ffprobe) = extract_ffmpeg_from_zip(&zip_path, &bin_dir).unwrap();
        assert_eq!(ffmpeg, bin_dir.join("ffmpeg.exe"));
        assert_eq!(ffprobe, bin_dir.join("ffprobe.exe"));
        assert_eq!(std::fs::read(&ffmpeg).unwrap(), b"fake-ffmpeg-binary");
        assert_eq!(std::fs::read(&ffprobe).unwrap(), b"fake-ffprobe-binary");
        assert!(!bin_dir.join("README.txt").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
