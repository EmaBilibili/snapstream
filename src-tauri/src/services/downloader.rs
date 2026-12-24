use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter};

use crate::config::MAX_IMAGE_BYTES;
use crate::error::{AppError, AppResult};
use crate::models::{DownloadProgress, RemoteDownloadStatus};
use crate::platform::shell::resolve_output_dir;
use crate::services::security::{
    normalize_social_url, resolve_and_validate_public_url, sanitize_filename_segment,
    validate_media_url, validate_public_http_url,
};
use crate::services::ytdlp::run_ytdlp_download;
use crate::state::{ActiveDownloadHandle, AppState};

#[allow(clippy::too_many_arguments)]
pub fn spawn_download_task(
    app: AppHandle,
    state: AppState,
    id: String,
    url: String,
    title: Option<String>,
    output_dir: String,
    mode: String,
    quality: String,
    thumbnail_url: Option<String>,
    track_in_remote: bool,
) -> AppResult<String> {
    let trimmed_id = id.trim().to_string();
    if trimmed_id.is_empty() {
        return Err(AppError::InvalidInput(
            "El identificador de descarga está vacío".to_string(),
        ));
    }

    let normalized_url = normalize_social_url(&url);
    let validated_url = validate_media_url(&normalized_url)?.to_string();
    let resolved_dir = resolve_output_dir(&output_dir)?;

    let normalized_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "video" | "audio" | "image" => mode.trim().to_ascii_lowercase(),
        other => {
            return Err(AppError::InvalidInput(format!(
                "Modo de descarga no soportado: {other}"
            )));
        }
    };

    if track_in_remote {
        let initial_entry = RemoteDownloadStatus {
            id: trimmed_id.clone(),
            title: title
                .clone()
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| validated_url.clone()),
            url: validated_url.clone(),
            mode: normalized_mode.clone(),
            quality: quality.clone(),
            thumbnail: thumbnail_url.clone(),
            percent: 0.0,
            speed: "En cola...".to_string(),
            eta: String::new(),
            status: "queued".to_string(),
            output_path: None,
            error_message: None,
            skipped_reason: None,
        };
        state.record_remote_download(initial_entry.clone());
        let _ = app.emit("remote-download-queued", &initial_entry);
    }

    let handle = state.register_download(&trimmed_id);
    crate::platform::tray::refresh_tray_status(&app, &state);
    let task_id = trimmed_id.clone();

    tauri::async_runtime::spawn(async move {
        let finished_audio = Arc::new(AtomicBool::new(false));
        let finished_audio_flag = finished_audio.clone();
        let emit_mode = normalized_mode.clone();
        let emit_progress = |progress: DownloadProgress| {
            if emit_mode == "audio" && progress.status == "finished" {
                finished_audio_flag.store(true, Ordering::SeqCst);
            }
            state.update_download_status(&progress);
            let _ = app.emit("download-progress", progress);
        };

        emit_progress(DownloadProgress::queued(task_id.clone()));

        let permit = tokio::select! {
            _ = handle.token.cancelled() => {
                emit_progress(DownloadProgress::cancelled(task_id.clone()));
                state.unregister_download(&task_id);
                crate::platform::tray::refresh_tray_status(&app, &state);
                return;
            }
            p = state.download_semaphore.clone().acquire_owned() => {
                match p {
                    Ok(permit) => permit,
                    Err(_) => {
                        emit_progress(DownloadProgress::error(
                            task_id.clone(),
                            "Cola de descargas cerrada".to_string(),
                        ));
                        state.unregister_download(&task_id);
                        crate::platform::tray::refresh_tray_status(&app, &state);
                        return;
                    }
                }
            }
        };

        if handle.token.is_cancelled() {
            emit_progress(DownloadProgress::cancelled(task_id.clone()));
            drop(permit);
            state.unregister_download(&task_id);
            crate::platform::tray::refresh_tray_status(&app, &state);
            return;
        }

        if normalized_mode == "image" {
            download_image(
                &state,
                task_id.clone(),
                validated_url,
                thumbnail_url,
                resolved_dir,
                handle.clone(),
                emit_progress,
            )
            .await;
        } else {
            run_ytdlp_download(
                &state,
                task_id.clone(),
                validated_url,
                resolved_dir,
                normalized_mode,
                quality,
                handle.clone(),
                emit_progress,
            )
            .await;
        }

        drop(permit);
        state.unregister_download(&task_id);
        crate::platform::tray::refresh_tray_status(&app, &state);

        if finished_audio.load(Ordering::SeqCst) {
            crate::services::navidrome::schedule_debounced_scan(state.clone());
        }
    });

    Ok(trimmed_id)
}

fn extension_from_content_type(ct: &str) -> &'static str {
    if ct.contains("png") {
        "png"
    } else if ct.contains("webp") {
        "webp"
    } else if ct.contains("gif") {
        "gif"
    } else if ct.contains("avif") {
        "avif"
    } else if ct.contains("bmp") {
        "bmp"
    } else {
        "jpg"
    }
}

async fn download_image<F>(
    state: &AppState,
    download_id: String,
    page_url: String,
    thumbnail_url: Option<String>,
    output_dir: PathBuf,
    handle: ActiveDownloadHandle,
    mut emit: F,
) where
    F: FnMut(DownloadProgress) + Send,
{
    let target_url = thumbnail_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or(page_url);

    let safe_url = match resolve_and_validate_public_url(&target_url).await {
        Ok(u) => u,
        Err(e) => {
            emit(DownloadProgress::error(download_id, e.to_string()));
            return;
        }
    };

    emit(DownloadProgress::downloading(
        download_id.clone(),
        10.0,
        "Conectando...".to_string(),
        String::new(),
    ));

    let resp_res = tokio::select! {
        _ = handle.token.cancelled() => {
            emit(DownloadProgress::cancelled(download_id));
            return;
        }
        res = state
            .http_client
            .get(safe_url.as_str())
            .timeout(Duration::from_secs(60))
            .header("User-Agent", format!("SnapStream/{}", env!("CARGO_PKG_VERSION")))
            .send() => res,
    };

    let mut resp = match resp_res {
        Ok(r) => r,
        Err(e) => {
            emit(DownloadProgress::error(
                download_id,
                format!("Error descargando imagen: {e}"),
            ));
            return;
        }
    };

    // Re-check final URL after any redirects against SSRF rules.
    if let Err(e) = validate_public_http_url(resp.url().as_str()) {
        emit(DownloadProgress::error(download_id, e.to_string()));
        return;
    }

    if !resp.status().is_success() {
        emit(DownloadProgress::error(
            download_id,
            format!("El servidor respondió con HTTP {}", resp.status()),
        ));
        return;
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if !content_type.starts_with("image/") {
        emit(DownloadProgress::error(
            download_id,
            format!("La URL no devolvió una imagen válida (Content-Type: {content_type})"),
        ));
        return;
    }

    if let Some(len) = resp.content_length() {
        if len as usize > MAX_IMAGE_BYTES {
            emit(DownloadProgress::error(
                download_id,
                "La imagen excede el límite máximo permitido de 50 MB".to_string(),
            ));
            return;
        }
    }

    let total_bytes = resp.content_length();
    let mut data: Vec<u8> = Vec::new();
    let mut last_percent = 10.0_f32;

    loop {
        let chunk_res = tokio::select! {
            _ = handle.token.cancelled() => {
                emit(DownloadProgress::cancelled(download_id));
                return;
            }
            c = resp.chunk() => c,
        };

        match chunk_res {
            Ok(Some(chunk)) => {
                if data.len() + chunk.len() > MAX_IMAGE_BYTES {
                    emit(DownloadProgress::error(
                        download_id,
                        "La imagen excede el límite máximo permitido de 50 MB".to_string(),
                    ));
                    return;
                }
                data.extend_from_slice(&chunk);
                if let Some(total) = total_bytes {
                    if total > 0 {
                        let pct = ((data.len() as f64 / total as f64) * 90.0 + 10.0)
                            .clamp(10.0, 99.0) as f32;
                        if pct - last_percent >= 5.0 {
                            last_percent = pct;
                            emit(DownloadProgress::downloading(
                                download_id.clone(),
                                pct,
                                format!("{} KB", data.len() / 1024),
                                String::new(),
                            ));
                        }
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                emit(DownloadProgress::error(
                    download_id,
                    format!("Error leyendo datos de la imagen: {e}"),
                ));
                return;
            }
        }
    }

    let safe_id = sanitize_filename_segment(&download_id);
    let ext = extension_from_content_type(&content_type);
    let filename = format!("snapstream_img_{safe_id}.{ext}");
    let out_path = output_dir.join(&filename);

    if let Err(e) = tokio::fs::write(&out_path, &data).await {
        emit(DownloadProgress::error(
            download_id,
            format!("Error guardando la imagen: {e}"),
        ));
        return;
    }

    emit(DownloadProgress::finished(
        download_id,
        out_path.to_string_lossy().to_string(),
        Some(filename),
    ));
}
