use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::path::Path;

use crate::error::{AppError, AppResult};

/// Expands leading `~`, `~/`, or `~\` to the current user's home directory.
pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Returns true if `raw` starts with a URI scheme (e.g., `file://`, `http://`),
/// while allowing Windows drive letters like `C:\`.
pub fn has_uri_scheme(raw: &str) -> bool {
    let trimmed = raw.trim();
    if let Some(idx) = trimmed.find("://") {
        let prefix = &trimmed[..idx];
        return !prefix.is_empty()
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    }
    // Reject schemes like `javascript:` or `mailto:` without confusing `C:\`
    if let Some(colon_idx) = trimmed.find(':') {
        let prefix = &trimmed[..colon_idx];
        if prefix.len() > 1
            && prefix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn strip_verbatim_prefix(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    stripped.replace('/', "\\")
}

/// Validates and reveals a local file or directory in the OS file manager.
pub fn open_in_file_manager(raw_path: &str) -> AppResult<()> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("La ruta está vacía".to_string()));
    }
    if has_uri_scheme(trimmed) {
        return Err(AppError::SecurityViolation(
            "No se permiten esquemas URI al abrir rutas locales".to_string(),
        ));
    }

    let expanded = expand_tilde(trimmed);
    if !expanded.exists() {
        return Err(AppError::NotFound(format!(
            "La ruta no existe: {}",
            expanded.display()
        )));
    }

    let canonical = std::fs::canonicalize(&expanded)
        .map_err(|e| AppError::Io(format!("No se pudo resolver la ruta: {e}")))?;

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let win_path = strip_verbatim_prefix(&canonical);
        let mut cmd = Command::new("explorer.exe");
        cmd.creation_flags(crate::platform::process::CREATE_NO_WINDOW);
        if canonical.is_file() {
            cmd.arg(format!("/select,{win_path}"));
        } else {
            cmd.arg(&win_path);
        }
        cmd.spawn()
            .map_err(|e| AppError::Process(format!("No se pudo abrir el Explorador: {e}")))?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        if canonical.is_file() {
            if let Ok(file_url) = url::Url::from_file_path(&canonical) {
                let uri_arg = format!("array:string:{}", file_url);
                let mut dbus_cmd = Command::new("dbus-send");
                crate::platform::process::sanitize_appimage_env_std(&mut dbus_cmd);
                let dbus_ok = dbus_cmd
                    .args([
                        "--session",
                        "--print-reply",
                        "--dest=org.freedesktop.FileManager1",
                        "--type=method_call",
                        "/org/freedesktop/FileManager1",
                        "org.freedesktop.FileManager1.ShowItems",
                        &uri_arg,
                        "string:",
                    ])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if dbus_ok {
                    return Ok(());
                }
            }
        }

        let target_dir = if canonical.is_file() {
            canonical.parent().unwrap_or(&canonical)
        } else {
            canonical.as_path()
        };

        let mut xdg_cmd = Command::new("xdg-open");
        crate::platform::process::sanitize_appimage_env_std(&mut xdg_cmd);
        xdg_cmd
            .arg(target_dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| {
                AppError::Process(format!("No se pudo abrir el gestor de archivos: {e}"))
            })?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        if canonical.is_file() {
            cmd.arg("-R");
        }
        cmd.arg(&canonical);
        cmd.spawn()
            .map_err(|e| AppError::Process(format!("No se pudo abrir Finder: {e}")))?;
        Ok(())
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = canonical;
        Err(AppError::Process(
            "Abrir archivos no está soportado en esta plataforma".to_string(),
        ))
    }
}

/// Ensures a directory path exists and returns its canonical `PathBuf`.
pub fn resolve_output_dir(raw_dir: &str) -> AppResult<PathBuf> {
    let trimmed = raw_dir.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            "La carpeta de destino está vacía".to_string(),
        ));
    }
    if has_uri_scheme(trimmed) {
        return Err(AppError::SecurityViolation(
            "No se permiten esquemas URI como carpeta de destino".to_string(),
        ));
    }

    let expanded = expand_tilde(trimmed);
    std::fs::create_dir_all(&expanded)
        .map_err(|e| AppError::Io(format!("No se pudo crear la carpeta de destino: {e}")))?;
    std::fs::canonicalize(&expanded)
        .map_err(|e| AppError::Io(format!("No se pudo resolver la carpeta de destino: {e}")))
}

/// Returns the default OS downloads directory.
pub fn default_download_dir() -> PathBuf {
    if let Some(dl) = dirs::download_dir() {
        return dl;
    }
    if let Some(home) = dirs::home_dir() {
        return home.join("Downloads");
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}
