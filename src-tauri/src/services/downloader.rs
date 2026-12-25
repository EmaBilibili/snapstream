use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::process::Command;

use crate::config::{MAX_IMAGE_BYTES, RSGAIN_TIMEOUT_SECS};
use crate::error::{AppError, AppResult};
use crate::models::{CustomDownloadMetadata, DownloadProgress, RemoteDownloadStatus};
use crate::platform::process::{configure_tokio_command, kill_process_tree, JobObjectGuard};
use crate::platform::shell::resolve_output_dir;
use crate::services::events::ProgressSink;
use crate::services::lyrics;
use crate::services::music_resolver;
use crate::services::security::{
    normalize_social_url, resolve_and_validate_public_url, sanitize_custom_metadata_field,
    sanitize_filename_segment, validate_download_target, validate_public_http_url,
};
use crate::services::ytdlp::{run_ytdlp_download, search_music};
use crate::state::{ActiveDownloadHandle, AppState};

#[allow(clippy::too_many_arguments)]
pub fn spawn_download_task(
    sink: Arc<dyn ProgressSink>,
    state: AppState,
    id: String,
    url: String,
    title: Option<String>,
    output_dir: String,
    mode: String,
    quality: String,
    thumbnail_url: Option<String>,
    track_in_remote: bool,
    custom_metadata: CustomDownloadMetadata,
) -> AppResult<String> {
    let trimmed_id = id.trim().to_string();
    if trimmed_id.is_empty() {
        return Err(AppError::InvalidInput(
            "El identificador de descarga está vacío".to_string(),
        ));
    }

    let normalized_url = normalize_social_url(&url);
    let validated_url = validate_download_target(&normalized_url)?;
    let resolved_dir = resolve_output_dir(&output_dir)?;

    let normalized_mode = match mode.trim().to_ascii_lowercase().as_str() {
        "video" | "audio" | "image" => mode.trim().to_ascii_lowercase(),
        other => {
            return Err(AppError::InvalidInput(format!(
                "Modo de descarga no soportado: {other}"
            )));
        }
    };

    let initial_title = title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| validated_url.clone());

    if track_in_remote {
        let initial_entry = RemoteDownloadStatus {
            id: trimmed_id.clone(),
            title: initial_title.clone(),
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
        sink.emit_remote_queued(&initial_entry);
    }

    let handle = state.register_download(&trimmed_id);
    sink.refresh_tray(&state);
    let task_id = trimmed_id.clone();

    tokio::spawn(async move {
        let finished_flag = Arc::new(AtomicBool::new(false));
        let finished_audio = Arc::new(AtomicBool::new(false));
        let deferred_audio_finished: Arc<Mutex<Option<DownloadProgress>>> =
            Arc::new(Mutex::new(None));
        let final_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));

        let finished_flag_cb = finished_flag.clone();
        let finished_audio_cb = finished_audio.clone();
        let deferred_audio_finished_cb = deferred_audio_finished.clone();
        let final_error_cb = final_error.clone();
        let emit_mode = normalized_mode.clone();
        let emit_sink = sink.clone();
        let emit_state = state.clone();

        let mut emit_progress = move |progress: DownloadProgress| {
            if progress.status == "finished" {
                finished_flag_cb.store(true, Ordering::SeqCst);
                if emit_mode == "audio" {
                    finished_audio_cb.store(true, Ordering::SeqCst);
                    if let Ok(mut guard) = deferred_audio_finished_cb.lock() {
                        *guard = Some(progress);
                    }
                    return;
                }
            } else if progress.status == "error" {
                if let Ok(mut guard) = final_error_cb.lock() {
                    *guard = progress.error_message.clone();
                }
            }
            emit_state.update_download_status(&progress);
            emit_sink.emit_progress(&progress);
        };

        emit_progress(DownloadProgress::queued(task_id.clone()));

        let permit = tokio::select! {
            _ = handle.token.cancelled() => {
                emit_progress(DownloadProgress::cancelled(task_id.clone()));
                state.unregister_download(&task_id);
                sink.refresh_tray(&state);
                return;
            }
            p = state.current_download_semaphore().acquire_owned() => {
                match p {
                    Ok(permit) => permit,
                    Err(_) => {
                        emit_progress(DownloadProgress::error(
                            task_id.clone(),
                            "Cola de descargas cerrada".to_string(),
                        ));
                        state.unregister_download(&task_id);
                        sink.refresh_tray(&state);
                        return;
                    }
                }
            }
        };

        if handle.token.is_cancelled() {
            emit_progress(DownloadProgress::cancelled(task_id.clone()));
            drop(permit);
            state.unregister_download(&task_id);
            sink.refresh_tray(&state);
            return;
        }

        let mut effective_url = validated_url.clone();
        let mut resolved_artist: Option<String> = None;
        let mut resolved_title: Option<String> = title.filter(|t| !t.trim().is_empty());
        let mut resolved_duration: Option<f64> = None;

        // Resolve direct Spotify / Apple Music single-track URLs on the fly
        if normalized_mode != "image" {
            match music_resolver::resolve_single_track_for_download(
                &state.http_client,
                &effective_url,
            )
            .await
            {
                Ok(Some(track)) => {
                    effective_url = track.search_url;
                    resolved_artist = track.artist;
                    resolved_title = Some(track.title);
                    resolved_duration = track.duration_secs;
                }
                Ok(None) => {}
                Err(e) => {
                    emit_progress(DownloadProgress::error(task_id.clone(), e.to_string()));
                    drop(permit);
                    state.unregister_download(&task_id);
                    sink.refresh_tray(&state);
                    sink.notify_download_finished(
                        &state,
                        &initial_title,
                        false,
                        Some(&e.to_string()),
                    );
                    return;
                }
            }
        }

        // Convert `ytmsearch1:<query>` into the top YouTube Music match (fallback `ytsearch1:`)
        if normalized_mode != "image" {
            if let Some(search_query) = effective_url.strip_prefix("ytmsearch1:") {
                let clean_q = search_query.trim().to_string();
                if resolved_artist.is_none() {
                    if let Some((a, t)) = lyrics::split_artist_title(&clean_q) {
                        resolved_artist = Some(a);
                        if resolved_title.is_none() {
                            resolved_title = Some(t);
                        }
                    }
                }

                effective_url = match search_music(&state, &clean_q).await {
                    Ok(results) if !results.is_empty() => results[0].url.clone(),
                    _ => format!("ytsearch1:{clean_q}"),
                };
            }
        }

        let sanitized_custom = CustomDownloadMetadata {
            artist: sanitize_custom_metadata_field(custom_metadata.artist.as_deref()),
            title: sanitize_custom_metadata_field(custom_metadata.title.as_deref()),
            album: sanitize_custom_metadata_field(custom_metadata.album.as_deref()),
        };

        if let Some(ref ca) = sanitized_custom.artist {
            resolved_artist = Some(ca.clone());
        }
        if let Some(ref ct) = sanitized_custom.title {
            resolved_title = Some(ct.clone());
        }

        let display_title = match (&resolved_artist, &resolved_title) {
            (Some(a), Some(t))
                if !a.is_empty() && !t.to_lowercase().contains(&a.to_lowercase()) =>
            {
                format!("{a} - {t}")
            }
            (_, Some(t)) => t.clone(),
            _ => initial_title.clone(),
        };

        if normalized_mode == "image" {
            download_image(
                &state,
                task_id.clone(),
                effective_url,
                thumbnail_url,
                resolved_dir,
                handle.clone(),
                &mut emit_progress,
            )
            .await;
        } else {
            run_ytdlp_download(
                &state,
                task_id.clone(),
                effective_url,
                resolved_dir,
                normalized_mode,
                quality,
                sanitized_custom,
                handle.clone(),
                &mut emit_progress,
            )
            .await;
        }

        drop(permit);

        if finished_audio.load(Ordering::SeqCst) {
            let final_audio_progress = deferred_audio_finished
                .lock()
                .ok()
                .and_then(|mut g| g.take());
            let cfg = state.server_config();
            if let Some(path_str) = final_audio_progress
                .as_ref()
                .and_then(|p| p.output_path.as_deref())
            {
                let path = Path::new(path_str);
                if path.is_file() {
                    if cfg.apply_replaygain {
                        emit_progress(DownloadProgress::processing_stage(
                            task_id.clone(),
                            98.0,
                            "Aplicando ReplayGain...".to_string(),
                        ));
                        apply_replaygain_if_available(path).await;
                    }
                    if cfg.fetch_lyrics {
                        emit_progress(DownloadProgress::processing_stage(
                            task_id.clone(),
                            98.0,
                            "Buscando letra .lrc...".to_string(),
                        ));
                        let _ = lyrics::fetch_and_save_lrc(
                            &state.http_client,
                            path,
                            resolved_artist.as_deref(),
                            resolved_title.as_deref(),
                            resolved_duration,
                        )
                        .await;
                    }
                }
            }
            if let Some(final_progress) = final_audio_progress {
                state.update_download_status(&final_progress);
                sink.emit_progress(&final_progress);
            }
            crate::services::navidrome::schedule_debounced_scan(state.clone());
        }

        state.unregister_download(&task_id);
        sink.refresh_tray(&state);

        if finished_flag.load(Ordering::SeqCst) {
            sink.notify_download_finished(&state, &display_title, true, None);
        } else if let Some(err_msg) = final_error.lock().ok().and_then(|g| g.clone()) {
            sink.notify_download_finished(&state, &display_title, false, Some(&err_msg));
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

/// Runs `rsgain custom -s i <path>` with a strict 15-second timeout if `rsgain` is installed.
/// Strictly non-fatal: if `rsgain` is absent, fails, or times out, the completed download is untouched.
async fn apply_replaygain_if_available(audio_path: &Path) {
    let Ok(rsgain_bin) = which::which("rsgain") else {
        return;
    };
    let canonical = std::fs::canonicalize(audio_path).unwrap_or_else(|_| audio_path.to_path_buf());
    if canonical.to_str().is_some_and(|s| s.starts_with('-')) {
        return;
    }

    let mut cmd = Command::new(rsgain_bin);
    cmd.args(["custom", "-s", "i"])
        .arg(&canonical)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    configure_tokio_command(&mut cmd);

    let Ok(mut child) = cmd.spawn() else {
        return;
    };
    let pid = child.id();
    let _job = pid.and_then(JobObjectGuard::assign_pid);

    if tokio::time::timeout(Duration::from_secs(RSGAIN_TIMEOUT_SECS), child.wait())
        .await
        .is_err()
    {
        if let Some(p) = pid {
            kill_process_tree(p);
        }
        let _ = child.kill().await;
    }
}
