use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};

use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

use crate::config::{
    MAX_PLAYLIST_ENTRIES, MAX_SEARCH_RESULTS, PROGRESS_THROTTLE_MS, YTDLP_DOWNLOAD_TIMEOUT_SECS,
    YTDLP_INACTIVITY_TIMEOUT_SECS, YTDLP_INFO_TIMEOUT_SECS, YTDLP_PLAYLIST_MAX_TIMEOUT_SECS,
    YTDLP_SEARCH_TIMEOUT_SECS,
};
use crate::error::{AppError, AppResult};
use crate::models::{
    CustomDownloadMetadata, DownloadProgress, MediaMetadata, PlaylistEntry, SearchResult,
};
use crate::platform::process::{configure_tokio_command, kill_process_tree, JobObjectGuard};
use crate::services::binaries::{
    find_ffmpeg, find_ytdlp, get_browser_cookie_arg, has_node_runtime,
};
use crate::services::metadata::extract_og_metadata;
use crate::services::security::{
    is_explicit_playlist_url, is_private_youtube_playlist, is_youtube_host, normalize_social_url,
    sanitize_custom_metadata_field, sanitize_filename_segment, validate_audio_format,
    validate_cookies_browser, validate_media_url, validate_rate_limit,
};
use crate::state::{ActiveDownloadHandle, AppState};

#[derive(Debug, PartialEq)]
pub enum ParsedYtdlpLine {
    PlaylistItem {
        current: u32,
        total: u32,
    },
    Destination(String),
    AlreadyDownloaded(Option<String>),
    Progress {
        percent: f32,
        speed: String,
        eta: String,
    },
    Stage(String),
    Processing,
    Other,
}

/// Computes overall playlist completion percent (`0.0..=99.5`) given 1-based item index `current`,
/// `total` items, and `track_pct` (`0.0..=100.0`) of the active item.
pub fn compute_playlist_percent(current: u32, total: u32, track_pct: f32) -> f32 {
    if total == 0 {
        return track_pct.clamp(0.0, 99.5);
    }
    let clamped_track = track_pct.clamp(0.0, 100.0);
    let completed_before = current.saturating_sub(1) as f32;
    (((completed_before + (clamped_track / 100.0)) / (total as f32)) * 100.0).clamp(0.0, 99.5)
}

/// Returns true if `stderr` indicates `yt-dlp --cookies-from-browser` failed to read or decrypt
/// the browser cookie database (e.g. locked SQLite DB, missing profile, DPAPI/keyring error).
pub fn is_cookie_db_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("could not find")
        || lower.contains("cookie")
        || lower.contains("dpapi")
        || lower.contains("keyring")
        || lower.contains("failed to decrypt")
}

fn is_finalized_destination_line(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.starts_with("[ExtractAudio] Destination:")
        || trimmed.starts_with("[Merger] Merging formats into")
}

fn stage_for_finalized_destination(line: &str) -> Option<&'static str> {
    let trimmed = line.trim();
    if trimmed.starts_with("[ExtractAudio]") {
        Some("Convirtiendo audio...")
    } else if trimmed.starts_with("[Merger]") {
        Some("Uniendo pistas...")
    } else {
        None
    }
}

/// Parses a single stdout line emitted by `yt-dlp --newline`.
pub fn parse_ytdlp_line(line: &str) -> ParsedYtdlpLine {
    let trimmed = line.trim();

    if let Some(rest) = trimmed
        .strip_prefix("[download] Downloading item ")
        .or_else(|| trimmed.strip_prefix("[download] Downloading video "))
    {
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if parts.len() >= 3 && parts[1] == "of" {
            if let (Ok(current), Ok(total)) = (parts[0].parse::<u32>(), parts[2].parse::<u32>()) {
                if total > 0 {
                    return ParsedYtdlpLine::PlaylistItem { current, total };
                }
            }
        }
    }

    if let Some(rest) = trimmed.strip_prefix("[ExtractAudio] Destination:") {
        let dest = rest.trim().trim_matches('"').to_string();
        if !dest.is_empty() {
            return ParsedYtdlpLine::Destination(dest);
        }
        return ParsedYtdlpLine::Stage("Convirtiendo audio...".to_string());
    }

    if let Some(rest) = trimmed.strip_prefix("[Merger] Merging formats into") {
        let dest = rest.trim().trim_matches('"').to_string();
        if !dest.is_empty() {
            return ParsedYtdlpLine::Destination(dest);
        }
        return ParsedYtdlpLine::Stage("Uniendo pistas...".to_string());
    }

    if trimmed.contains("has already been downloaded")
        || trimmed.contains("already in target format")
    {
        let file = trimmed.find("[download] ").and_then(|idx| {
            let rest = &trimmed[idx + 11..];
            rest.find(" has already been downloaded")
                .map(|end_idx| rest[..end_idx].trim().to_string())
        });
        return ParsedYtdlpLine::AlreadyDownloaded(file);
    }

    if let Some(idx) = trimmed.find("[download] Destination:") {
        let dest = trimmed[idx + "[download] Destination:".len()..].trim();
        if !dest.is_empty() {
            return ParsedYtdlpLine::Destination(dest.to_string());
        }
    }

    if trimmed.starts_with("[download]") {
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let mut percent = None;
        let mut speed = String::new();
        let mut eta = String::new();

        for (i, p) in parts.iter().enumerate() {
            if let Some(num) = p.strip_suffix('%') {
                if let Ok(val) = num.parse::<f32>() {
                    percent = Some(val.clamp(0.0, 100.0));
                }
            } else if *p == "at" && i + 1 < parts.len() {
                speed = parts[i + 1].to_string();
            } else if *p == "ETA" && i + 1 < parts.len() {
                eta = parts[i + 1].to_string();
            }
        }

        if let Some(p) = percent {
            return ParsedYtdlpLine::Progress {
                percent: p,
                speed,
                eta,
            };
        }
    }

    if trimmed.starts_with("[ExtractAudio]") {
        return ParsedYtdlpLine::Stage("Convirtiendo audio...".to_string());
    }
    if trimmed.starts_with("[ThumbnailsConvertor]") || trimmed.starts_with("[EmbedThumbnail]") {
        return ParsedYtdlpLine::Stage("Carátula 1:1...".to_string());
    }
    if trimmed.starts_with("[Metadata]") || trimmed.starts_with("[ModifyChapters]") {
        return ParsedYtdlpLine::Stage("Metadatos...".to_string());
    }
    if trimmed.starts_with("[Merger]") {
        return ParsedYtdlpLine::Stage("Uniendo pistas...".to_string());
    }
    if trimmed.starts_with("[SponsorBlock]") {
        return ParsedYtdlpLine::Stage("SponsorBlock...".to_string());
    }
    if trimmed.starts_with("[youtube]")
        || trimmed.starts_with("[youtube:tab]")
        || trimmed.starts_with("[info]")
        || trimmed.contains("Extracting URL")
    {
        return ParsedYtdlpLine::Stage("Analizando pista...".to_string());
    }

    ParsedYtdlpLine::Other
}

/// Decodes raw stdout/stderr bytes lossily (handles Windows CP1252 / Latin-1 without aborting).
pub fn decode_lossy_line(bytes: &[u8]) -> String {
    let mut end = bytes.len();
    while end > 0 && (bytes[end - 1] == b'\n' || bytes[end - 1] == b'\r') {
        end -= 1;
    }
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

pub fn format_duration_string(seconds: Option<f64>) -> Option<String> {
    let secs = seconds?;
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        Some(format!("{h}:{m:02}:{s:02}"))
    } else {
        Some(format!("{m}:{s:02}"))
    }
}

fn require_ytdlp(state: &AppState) -> AppResult<PathBuf> {
    find_ytdlp(state.app_data_dir.as_deref(), state.resource_dir.as_deref()).ok_or_else(|| {
        AppError::NotFound(
            "yt-dlp no está disponible. Usa el botón de actualizar yt-dlp en la configuración."
                .to_string(),
        )
    })
}

async fn run_ytdlp_capture(
    ytdlp_path: &Path,
    args: &[String],
    timeout_secs: u64,
) -> AppResult<(bool, Vec<u8>, Vec<u8>)> {
    let mut cmd = Command::new(ytdlp_path);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    configure_tokio_command(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Process(format!("Error iniciando yt-dlp: {e}")))?;

    let pid = child.id();
    let _job = pid.and_then(JobObjectGuard::assign_pid);

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let read_all = async move {
        let out_fut = async {
            let mut buf = Vec::new();
            if let Some(ref mut s) = stdout_pipe {
                let _ = s.read_to_end(&mut buf).await;
            }
            buf
        };
        let err_fut = async {
            let mut buf = Vec::new();
            if let Some(ref mut s) = stderr_pipe {
                let _ = s.read_to_end(&mut buf).await;
            }
            buf
        };
        tokio::join!(out_fut, err_fut)
    };

    let result = tokio::time::timeout(Duration::from_secs(timeout_secs), async {
        let (stdout, stderr) = read_all.await;
        let status = child
            .wait()
            .await
            .map_err(|e| AppError::Process(format!("Error esperando a yt-dlp: {e}")))?;
        Ok::<_, AppError>((status.success(), stdout, stderr))
    })
    .await;

    match result {
        Ok(inner) => inner,
        Err(_) => {
            if let Some(p) = pid {
                kill_process_tree(p);
            }
            let _ = child.kill().await;
            Err(AppError::Timeout(
                "Tiempo de espera agotado ejecutando yt-dlp".to_string(),
            ))
        }
    }
}

fn parse_search_json_line(line: &str, require_youtube_ie: bool) -> Option<SearchResult> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    if require_youtube_ie && v["ie_key"].as_str() != Some("Youtube") {
        return None;
    }

    let id = v["id"].as_str()?.trim().to_string();
    if id.is_empty() {
        return None;
    }

    let title = v["title"].as_str().unwrap_or("Sin título").to_string();
    let uploader = v["uploader"]
        .as_str()
        .or_else(|| v["channel"].as_str())
        .map(ToString::to_string);
    let duration = v["duration"].as_f64();
    let duration_string = v["duration_string"]
        .as_str()
        .map(ToString::to_string)
        .or_else(|| format_duration_string(duration));
    let thumbnail = v["thumbnail"]
        .as_str()
        .map(ToString::to_string)
        .or_else(|| {
            v["thumbnails"].as_array().and_then(|arr| {
                arr.last()
                    .and_then(|t| t["url"].as_str().map(ToString::to_string))
            })
        })
        .or_else(|| Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")));

    let url = v["webpage_url"]
        .as_str()
        .or_else(|| v["url"].as_str())
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("https://www.youtube.com/watch?v={id}"));

    Some(SearchResult {
        id,
        title,
        uploader,
        duration,
        duration_string,
        thumbnail,
        url,
    })
}

fn parse_media_metadata_json(v: &serde_json::Value, fallback_url: &str) -> MediaMetadata {
    let is_playlist = v.get("_type").and_then(|t| t.as_str()) == Some("playlist");
    let title = v["title"].as_str().unwrap_or("Sin título").to_string();
    let mut thumbnail = v["thumbnail"].as_str().map(ToString::to_string);
    let duration = v["duration"].as_f64();
    let duration_string = v["duration_string"]
        .as_str()
        .map(ToString::to_string)
        .or_else(|| format_duration_string(duration));
    let uploader = v["uploader"]
        .as_str()
        .or_else(|| v["channel"].as_str())
        .map(ToString::to_string);
    let extractor = v["extractor"]
        .as_str()
        .or_else(|| v["extractor_key"].as_str())
        .map(ToString::to_string);
    let parent_is_youtube = is_youtube_host(fallback_url)
        || v["extractor_key"]
            .as_str()
            .is_some_and(|e| e.to_ascii_lowercase().contains("youtube"));

    let mut entries = Vec::new();
    if is_playlist {
        if let Some(raw_entries) = v["entries"].as_array() {
            if thumbnail.is_none() {
                thumbnail = raw_entries
                    .iter()
                    .filter(|e| !e.is_null())
                    .find_map(|first| {
                        first["thumbnail"]
                            .as_str()
                            .map(ToString::to_string)
                            .or_else(|| {
                                first["thumbnails"].as_array().and_then(|thumbs| {
                                    thumbs
                                        .last()
                                        .and_then(|th| th["url"].as_str().map(ToString::to_string))
                                })
                            })
                    });
            }

            for e in raw_entries
                .iter()
                .filter(|e| !e.is_null())
                .take(MAX_PLAYLIST_ENTRIES)
            {
                let entry_id = e["id"].as_str().map(ToString::to_string);
                let direct_url = e["webpage_url"]
                    .as_str()
                    .or_else(|| e["url"].as_str())
                    .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                    .map(ToString::to_string);

                let entry_is_youtube = parent_is_youtube
                    || e["ie_key"]
                        .as_str()
                        .is_some_and(|k| k.to_ascii_lowercase().contains("youtube"));

                let entry_url = if let Some(u) = direct_url {
                    u
                } else if entry_is_youtube {
                    if let Some(ref id) = entry_id {
                        if !id.is_empty() {
                            format!("https://www.youtube.com/watch?v={id}")
                        } else {
                            fallback_url.to_string()
                        }
                    } else {
                        fallback_url.to_string()
                    }
                } else {
                    fallback_url.to_string()
                };

                let entry_duration = e["duration"].as_f64();
                let entry_duration_string = e["duration_string"]
                    .as_str()
                    .map(ToString::to_string)
                    .or_else(|| format_duration_string(entry_duration));
                let entry_uploader = e["uploader"]
                    .as_str()
                    .or_else(|| e["channel"].as_str())
                    .map(ToString::to_string);
                let entry_thumb = e["thumbnail"]
                    .as_str()
                    .map(ToString::to_string)
                    .or_else(|| {
                        e["thumbnails"].as_array().and_then(|thumbs| {
                            thumbs
                                .last()
                                .and_then(|th| th["url"].as_str().map(ToString::to_string))
                        })
                    });
                let entry_title = e["title"].as_str().unwrap_or("Pista").to_string();

                entries.push(PlaylistEntry {
                    id: entry_id,
                    title: entry_title,
                    url: entry_url,
                    duration: entry_duration,
                    duration_string: entry_duration_string,
                    uploader: entry_uploader,
                    thumbnail: entry_thumb,
                });
            }
        }
    }

    MediaMetadata {
        title,
        thumbnail,
        duration,
        duration_string,
        uploader,
        extractor,
        is_playlist,
        is_direct_image: false,
        entries,
    }
}

pub async fn get_media_info(state: &AppState, raw_url: &str) -> AppResult<MediaMetadata> {
    let normalized = normalize_social_url(raw_url);
    let validated = validate_media_url(&normalized)?;
    let clean_url = validated.to_string();

    if let Some(resolved) =
        crate::services::music_resolver::resolve_music_url(&state.http_client, &clean_url).await?
    {
        return Ok(resolved);
    }

    let ytdlp_path = require_ytdlp(state)?;

    let mut base_args = vec![
        "--dump-single-json".to_string(),
        "--flat-playlist".to_string(),
        "--ignore-errors".to_string(),
        "--no-warnings".to_string(),
        "--playlist-end".to_string(),
        MAX_PLAYLIST_ENTRIES.to_string(),
    ];

    if has_node_runtime() {
        base_args.push("--js-runtimes".to_string());
        base_args.push("node".to_string());
    }

    let is_yt = is_youtube_host(&clean_url);
    let is_private_playlist = is_private_youtube_playlist(&clean_url);
    let configured_cookies = state.server_config().cookies_browser;
    let cookies_disabled = configured_cookies
        .as_deref()
        .is_some_and(|b| b.trim().eq_ignore_ascii_case("none"));
    let explicit_browser = if is_yt && !cookies_disabled {
        configured_cookies
            .as_deref()
            .and_then(|b| validate_cookies_browser(b).ok().flatten())
            .filter(|b| b != "none")
    } else {
        None
    };
    let browser_cookie = if !is_yt || cookies_disabled {
        None
    } else if explicit_browser.is_some() {
        explicit_browser.clone()
    } else {
        get_browser_cookie_arg()
    };

    let build_args = |browser: Option<&str>| -> Vec<String> {
        let mut args = base_args.clone();
        if let Some(b) = browser {
            args.push("--cookies-from-browser".to_string());
            args.push(b.to_string());
        }
        args.push("--".to_string());
        args.push(clean_url.clone());
        args
    };

    let has_valid_json = |stdout: &[u8]| -> bool {
        let s = String::from_utf8_lossy(stdout);
        let trimmed = s.trim();
        !trimmed.is_empty() && serde_json::from_str::<serde_json::Value>(trimmed).is_ok()
    };

    let mut result = None;
    let prefer_cookies_first = explicit_browser.is_some() || is_private_playlist;

    if prefer_cookies_first {
        if let Some(ref browser) = browser_cookie {
            if let Ok(out) = run_ytdlp_capture(
                &ytdlp_path,
                &build_args(Some(browser)),
                YTDLP_INFO_TIMEOUT_SECS,
            )
            .await
            {
                if out.0 || has_valid_json(&out.1) {
                    result = Some(out.1);
                }
            }
        }
    }

    if result.is_none() {
        if let Ok(out) =
            run_ytdlp_capture(&ytdlp_path, &build_args(None), YTDLP_INFO_TIMEOUT_SECS).await
        {
            if out.0 || has_valid_json(&out.1) {
                result = Some(out.1);
            }
        }
    }

    if result.is_none() && !prefer_cookies_first {
        if let Some(ref browser) = browser_cookie {
            if let Ok(out) = run_ytdlp_capture(
                &ytdlp_path,
                &build_args(Some(browser)),
                YTDLP_INFO_TIMEOUT_SECS,
            )
            .await
            {
                if out.0 || has_valid_json(&out.1) {
                    result = Some(out.1);
                }
            }
        }
    }

    if let Some(stdout) = result {
        let json_str = String::from_utf8_lossy(&stdout);
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_str) {
            return Ok(parse_media_metadata_json(&v, &clean_url));
        }
    }

    if let Some(og) = extract_og_metadata(&state.http_client, &clean_url).await {
        return Ok(og);
    }

    Err(AppError::Process(
        "No se pudo obtener información del enlace. Verifica si es público.".to_string(),
    ))
}

pub async fn search_music(state: &AppState, raw_query: &str) -> AppResult<Vec<SearchResult>> {
    let clean_query = raw_query.trim();
    if clean_query.is_empty() {
        return Ok(Vec::new());
    }
    if clean_query.chars().any(char::is_control) {
        return Err(AppError::InvalidInput(
            "La búsqueda contiene caracteres no válidos".to_string(),
        ));
    }

    let ytdlp_path = require_ytdlp(state)?;
    let has_node = has_node_runtime();
    let encoded_query = utf8_percent_encode(clean_query, NON_ALPHANUMERIC).to_string();
    let yt_music_url = format!("https://music.youtube.com/search?q={encoded_query}");

    let mut ytm_args = vec![
        "--dump-json".to_string(),
        "--flat-playlist".to_string(),
        "--no-warnings".to_string(),
        "--playlist-end".to_string(),
        MAX_SEARCH_RESULTS.to_string(),
    ];
    if has_node {
        ytm_args.push("--js-runtimes".to_string());
        ytm_args.push("node".to_string());
    }
    ytm_args.push("--".to_string());
    ytm_args.push(yt_music_url);

    let mut results = Vec::new();
    if let Ok((true, stdout, _)) =
        run_ytdlp_capture(&ytdlp_path, &ytm_args, YTDLP_SEARCH_TIMEOUT_SECS).await
    {
        let stdout_str = String::from_utf8_lossy(&stdout);
        for line in stdout_str.lines() {
            if let Some(item) = parse_search_json_line(line, true) {
                results.push(item);
                if results.len() >= MAX_SEARCH_RESULTS {
                    break;
                }
            }
        }
    }

    if !results.is_empty() {
        return Ok(results);
    }

    let search_arg = format!("ytsearch{MAX_SEARCH_RESULTS}:{clean_query}");
    let mut general_args = vec![
        "--dump-json".to_string(),
        "--flat-playlist".to_string(),
        "--no-warnings".to_string(),
        "--playlist-end".to_string(),
        MAX_SEARCH_RESULTS.to_string(),
    ];
    if has_node {
        general_args.push("--js-runtimes".to_string());
        general_args.push("node".to_string());
    }
    general_args.push("--".to_string());
    general_args.push(search_arg);

    let (ok, stdout, stderr) =
        run_ytdlp_capture(&ytdlp_path, &general_args, YTDLP_SEARCH_TIMEOUT_SECS).await?;
    if !ok {
        let err_str = decode_lossy_line(&stderr);
        return Err(AppError::Process(format!(
            "Fallo en la búsqueda: {err_str}"
        )));
    }

    let stdout_str = String::from_utf8_lossy(&stdout);
    for line in stdout_str.lines() {
        if let Some(item) = parse_search_json_line(line, false) {
            results.push(item);
            if results.len() >= MAX_SEARCH_RESULTS {
                break;
            }
        }
    }

    Ok(results)
}

pub fn diagnose_ytdlp_error(stderr: &str) -> String {
    if stderr.contains("Private video")
        || stderr.contains("This playlist is private")
        || stderr.contains("playlist type is unviewable")
        || stderr.contains("Sign in if you've been granted access")
        || stderr.contains("Sign in if you’ve been granted access")
    {
        "Video o playlist privada — cambiá la visibilidad a 'No listada'/Pública o elegí tu navegador en Servidor LAN → Cookies".to_string()
    } else if stderr.contains("Sign in to confirm your age")
        || stderr.contains("inappropriate for some users")
    {
        "Restricción de edad (+18) — elegí tu navegador con sesión iniciada en Servidor LAN → Cookies".to_string()
    } else if stderr.contains("confirm you're not a bot")
        || stderr.contains("confirm you’re not a bot")
    {
        "YouTube solicitó verificación anti-bot — reintentá en unos minutos o configurá cookies del navegador".to_string()
    } else if stderr.contains("not available in your country")
        || stderr.contains("not made this video available in your country")
        || stderr.contains("blocked in your country")
    {
        "Bloqueo regional por derechos de autor".to_string()
    } else if stderr.contains("HTTP Error 429") || stderr.contains("Too Many Requests") {
        "Límite temporal de peticiones de YouTube (reintentar en breve)".to_string()
    } else if stderr.contains("Video unavailable")
        || stderr.contains("This video is not available")
        || stderr.contains("This video has been removed")
    {
        "Video eliminado o no disponible en YouTube".to_string()
    } else {
        stderr
            .lines()
            .rev()
            .find(|l| l.contains("ERROR:"))
            .map(|l| l.replace("ERROR:", "").trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Fallo en la descarga con yt-dlp".to_string())
    }
}

pub const SQUARE_COVER_PPA: &str =
    r#"ThumbnailsConvertor:-vf "crop='if(gt(iw,ih),ih,iw)':'if(gt(iw,ih),ih,iw)'""#;

pub const ARTIST_TOPIC_CLEANUP_REGEX: &str = r"(?i)\s*-\s*Topic$";

pub const TITLE_BRACKET_NOISE_REGEX: &str = r"(?i)\s*[\(\[]\s*(?:official\s*(?:music\s*video|lyric\s*video|visualizer|audio|video)|audio\s*official|video\s*oficial|audio\s*oficial|visualizer\s*oficial|official\s*hd\s*video|lyric\s*video|video\s*lyric|lyrics?|letra(?:\s*oficial)?|sub\.?\s*espa[ñn]ol|subtitulado(?:\s*al\s*espa[ñn]ol)?|en\s*espa[ñn]ol|visualizer|remastered(?:\s*\d{4})?|video|audio|4k|hd|hq)\s*[\)\]]";

pub const TITLE_TRAILING_NOISE_REGEX: &str = r"(?i)(?:(?:\s*[-–—\|/]\s*|\s+)(?:official\s*(?:music\s*video|lyric\s*video|visualizer|audio|video)|audio\s*official|video\s*oficial|audio\s*oficial|visualizer\s*oficial|lyric\s*video|video\s*lyric|sub\.?\s*espa[ñn]ol|subtitulado(?:\s*al\s*espa[ñn]ol)?)|\s*[-–—\|/]\s*(?:letra(?:\s*oficial)?|lyrics?))\s*$";

fn is_ytdlp_temp_format_file(lower_name: &str) -> bool {
    let Some(stem) = lower_name
        .strip_suffix(".mp4")
        .or_else(|| lower_name.strip_suffix(".webm"))
        .or_else(|| lower_name.strip_suffix(".m4a"))
    else {
        return false;
    };
    let Some((_, suffix)) = stem.rsplit_once(".f") else {
        return false;
    };
    (2..=4).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_digit())
}

fn is_cleanable_artifact_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    // Never delete playlists/manifests (.m3u8) under any circumstance.
    if lower.ends_with(".m3u8") {
        return false;
    }
    lower.ends_with(".part")
        || lower.contains(".part-frag")
        || lower.ends_with(".ytdl")
        || lower.ends_with(".webp")
        || is_ytdlp_temp_format_file(&lower)
}

/// Best-effort cleanup of temporary `yt-dlp` artifacts modified during a cancelled/timed-out job.
/// Strictly limited to `.part`, `.ytdl`, `.f[0-9]{2,4}.(mp4|webm|m4a)`, and orphan `.webp` files;
/// never removes `.m3u8` or completed audio/video outputs.
pub fn cleanup_job_artifacts(output_dir: &Path, started_at: SystemTime) {
    let Ok(entries) = std::fs::read_dir(output_dir) else {
        return;
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        if !is_cleanable_artifact_name(name_str) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if modified >= started_at {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DownloadOptions {
    pub sponsorblock_enabled: bool,
    pub rate_limit: Option<String>,
    pub organize_by_artist_album: bool,
    pub custom_metadata: CustomDownloadMetadata,
    pub cookies_browser: Option<String>,
}

fn escape_ytdlp_template_literal(s: &str) -> String {
    s.replace('%', "%%")
}

fn escape_ytdlp_parse_metadata_from(s: &str) -> String {
    // Prefix with `%(snapstream_lit|)s` (evaluates to empty string) so single-word ASCII
    // literals like "Duki" or "Bocanada" are never rewritten by `MetadataParserPP.field_to_template`
    // into `%(Duki)s` -> "NA". Only `:` and `%` need escaping in yt-dlp's FROM template.
    let escaped = s.replace('%', "%%").replace(':', r"\:");
    format!("%(snapstream_lit|)s{escaped}")
}

pub fn build_download_args(
    target_url: &str,
    output_dir: &Path,
    mode: &str,
    quality: &str,
    audio_format: Option<&str>,
    ffmpeg_path: Option<&Path>,
    sponsorblock_enabled: bool,
) -> Vec<String> {
    build_download_args_with_options(
        target_url,
        output_dir,
        mode,
        quality,
        audio_format,
        ffmpeg_path,
        &DownloadOptions {
            sponsorblock_enabled,
            ..Default::default()
        },
    )
}

pub fn build_download_args_with_options(
    target_url: &str,
    output_dir: &Path,
    mode: &str,
    quality: &str,
    audio_format: Option<&str>,
    ffmpeg_path: Option<&Path>,
    options: &DownloadOptions,
) -> Vec<String> {
    let custom_artist = sanitize_custom_metadata_field(options.custom_metadata.artist.as_deref());
    let custom_title = sanitize_custom_metadata_field(options.custom_metadata.title.as_deref());
    let custom_album = sanitize_custom_metadata_field(options.custom_metadata.album.as_deref());

    let output_path = if mode == "audio" {
        if options.organize_by_artist_album {
            let artist_seg = custom_artist
                .as_deref()
                .map(|a| escape_ytdlp_template_literal(&sanitize_filename_segment(a)))
                .unwrap_or_else(|| "%(artist,uploader|Unknown Artist)s".to_string());
            let album_seg = custom_album
                .as_deref()
                .map(|a| escape_ytdlp_template_literal(&sanitize_filename_segment(a)))
                .unwrap_or_else(|| "%(album|Singles)s".to_string());
            let title_seg = custom_title
                .as_deref()
                .map(|t| {
                    format!(
                        "{}.%(ext)s",
                        escape_ytdlp_template_literal(&sanitize_filename_segment(t))
                    )
                })
                .unwrap_or_else(|| "%(title)s.%(ext)s".to_string());
            output_dir.join(artist_seg).join(album_seg).join(title_seg)
        } else {
            let filename_tpl = match (custom_artist.as_deref(), custom_title.as_deref()) {
                (Some(a), Some(t)) => format!(
                    "{} - {}.%(ext)s",
                    escape_ytdlp_template_literal(&sanitize_filename_segment(a)),
                    escape_ytdlp_template_literal(&sanitize_filename_segment(t)),
                ),
                (Some(a), None) => format!(
                    "{} - %(title)s.%(ext)s",
                    escape_ytdlp_template_literal(&sanitize_filename_segment(a)),
                ),
                (None, Some(t)) => format!(
                    "%(artist,uploader)s - {}.%(ext)s",
                    escape_ytdlp_template_literal(&sanitize_filename_segment(t)),
                ),
                (None, None) => "%(artist,uploader)s - %(title)s.%(ext)s".to_string(),
            };
            output_dir.join(filename_tpl)
        }
    } else if let Some(ref t) = custom_title {
        output_dir.join(format!(
            "{}.%(ext)s",
            escape_ytdlp_template_literal(&sanitize_filename_segment(t))
        ))
    } else {
        output_dir.join("%(title)s.%(ext)s")
    };
    let output_template = output_path.to_string_lossy().to_string();

    let mut args = vec![
        "--newline".to_string(),
        "-o".to_string(),
        output_template,
        "--no-overwrites".to_string(),
        "--no-mtime".to_string(),
        "--socket-timeout".to_string(),
        "15".to_string(),
        "--retries".to_string(),
        "3".to_string(),
    ];

    if let Some(ref raw_limit) = options.rate_limit {
        if let Ok(Some(valid_limit)) = validate_rate_limit(raw_limit) {
            args.push("--limit-rate".to_string());
            args.push(valid_limit);
        }
    }

    if let Some(ffmpeg) = ffmpeg_path {
        let ffmpeg_loc = ffmpeg.parent().unwrap_or(ffmpeg);
        args.push("--ffmpeg-location".to_string());
        args.push(ffmpeg_loc.to_string_lossy().to_string());
    }

    if has_node_runtime() {
        args.push("--js-runtimes".to_string());
        args.push("node".to_string());
    }

    if is_youtube_host(target_url) {
        let effective_browser = match options.cookies_browser.as_deref().map(str::trim) {
            Some(b) if b.eq_ignore_ascii_case("none") => None,
            Some(b) if !b.is_empty() && !b.eq_ignore_ascii_case("auto") => {
                validate_cookies_browser(b).ok().flatten()
            }
            _ => {
                if is_private_youtube_playlist(target_url) {
                    get_browser_cookie_arg()
                } else {
                    None
                }
            }
        };
        if let Some(browser) = effective_browser {
            args.push("--cookies-from-browser".to_string());
            args.push(browser);
        }
    }

    if is_explicit_playlist_url(target_url) {
        args.push("--yes-playlist".to_string());
        args.push("--ignore-errors".to_string());
        args.push("--playlist-end".to_string());
        args.push(MAX_PLAYLIST_ENTRIES.to_string());
    } else {
        args.push("--no-playlist".to_string());
    }

    if mode == "audio" {
        let fmt = audio_format.unwrap_or("mp3");
        let audio_quality = if fmt == "mp3" { "320K" } else { "0" };
        args.extend([
            "-x".to_string(),
            "--audio-format".to_string(),
            fmt.to_string(),
            "--audio-quality".to_string(),
            audio_quality.to_string(),
            "--embed-metadata".to_string(),
            "--embed-thumbnail".to_string(),
            // Force FFmpegThumbnailsConvertorPP to always run (even on native .jpg thumbnails)
            // so the 1:1 center square crop runs reliably for Opus, MP3, M4A, and FLAC.
            "--convert-thumbnails".to_string(),
            "jpg>png/jpg".to_string(),
            "--ppa".to_string(),
            SQUARE_COVER_PPA.to_string(),
        ]);
        if options.sponsorblock_enabled {
            args.extend([
                "--sponsorblock-remove".to_string(),
                "music_offtopic".to_string(),
            ]);
        }
        args.extend([
            "--parse-metadata".to_string(),
            "%(artist,uploader,channel)s:%(artist)s".to_string(),
            "--replace-in-metadata".to_string(),
            "title".to_string(),
            TITLE_BRACKET_NOISE_REGEX.to_string(),
            String::new(),
            "--replace-in-metadata".to_string(),
            "title".to_string(),
            TITLE_TRAILING_NOISE_REGEX.to_string(),
            String::new(),
            "--replace-in-metadata".to_string(),
            "title".to_string(),
            r"(?i)^(.+?)\s*[-–—]\s*\1\s*[-–—]\s*".to_string(),
            r"\1 - ".to_string(),
            "--parse-metadata".to_string(),
            r"%(title)s:(?P<artist>.+?)\s+[-–—]\s+(?P<title>.+)".to_string(),
            "--replace-in-metadata".to_string(),
            "artist".to_string(),
            ARTIST_TOPIC_CLEANUP_REGEX.to_string(),
            String::new(),
            "--replace-in-metadata".to_string(),
            "title".to_string(),
            r"^\s+|\s+$".to_string(),
            String::new(),
            "--replace-in-metadata".to_string(),
            "artist".to_string(),
            r"^\s+|\s+$".to_string(),
            String::new(),
            "--parse-metadata".to_string(),
            "%(album,title)s:%(album)s".to_string(),
        ]);

        // User-supplied pre-download metadata overrides applied last so they always win.
        if let Some(ref artist) = custom_artist {
            args.push("--parse-metadata".to_string());
            args.push(format!(
                "{}:%(artist)s",
                escape_ytdlp_parse_metadata_from(artist)
            ));
        }
        if let Some(ref title) = custom_title {
            args.push("--parse-metadata".to_string());
            args.push(format!(
                "{}:%(title)s",
                escape_ytdlp_parse_metadata_from(title)
            ));
        }
        if let Some(ref album) = custom_album {
            args.push("--parse-metadata".to_string());
            args.push(format!(
                "{}:%(album)s",
                escape_ytdlp_parse_metadata_from(album)
            ));
        }
    } else {
        let format_selector = match quality {
            "4k" | "2160p" => "bestvideo[height<=2160]+bestaudio/best[height<=2160]/best",
            "1440p" => "bestvideo[height<=1440]+bestaudio/best[height<=1440]/best",
            "1080p" => "bestvideo[height<=1080]+bestaudio/best[height<=1080]/best",
            "720p" => "bestvideo[height<=720]+bestaudio/best[height<=720]/best",
            "480p" => "bestvideo[height<=480]+bestaudio/best[height<=480]/best",
            _ => "bestvideo+bestaudio/best",
        };
        args.extend([
            "-f".to_string(),
            format_selector.to_string(),
            "--merge-output-format".to_string(),
            "mp4".to_string(),
        ]);
    }

    let effective_target = if let Some(q) = target_url.strip_prefix("ytmsearch1:") {
        format!("ytsearch1:{}", q.trim())
    } else {
        target_url.to_string()
    };

    args.push("--".to_string());
    args.push(effective_target);
    args
}

#[allow(clippy::too_many_arguments)]
pub async fn run_ytdlp_download<F>(
    state: &AppState,
    download_id: String,
    clean_url: String,
    output_dir: PathBuf,
    mode: String,
    quality: String,
    custom_metadata: CustomDownloadMetadata,
    handle: ActiveDownloadHandle,
    mut emit: F,
) where
    F: FnMut(DownloadProgress) + Send,
{
    let ytdlp_path = match require_ytdlp(state) {
        Ok(p) => p,
        Err(e) => {
            emit(DownloadProgress::error(download_id, e.to_string()));
            return;
        }
    };

    let audio_format = if mode == "audio" {
        match validate_audio_format(&quality) {
            Ok(f) => Some(f),
            Err(e) => {
                emit(DownloadProgress::error(download_id, e.to_string()));
                return;
            }
        }
    } else {
        None
    };

    if handle.token.is_cancelled() {
        emit(DownloadProgress::cancelled(download_id));
        return;
    }

    let ffmpeg_path = find_ffmpeg(state.app_data_dir.as_deref(), state.resource_dir.as_deref());
    let job_started_at = SystemTime::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or(SystemTime::UNIX_EPOCH);

    let cfg = state.server_config();
    let mut attempt_options = DownloadOptions {
        sponsorblock_enabled: cfg.sponsorblock_enabled,
        rate_limit: cfg.rate_limit,
        organize_by_artist_album: cfg.organize_by_artist_album,
        custom_metadata,
        cookies_browser: cfg.cookies_browser,
    };

    let is_playlist_url = is_explicit_playlist_url(&clean_url);
    let inactivity_duration = Duration::from_secs(YTDLP_INACTIVITY_TIMEOUT_SECS);
    let max_duration = Duration::from_secs(if is_playlist_url {
        YTDLP_PLAYLIST_MAX_TIMEOUT_SECS
    } else {
        YTDLP_DOWNLOAD_TIMEOUT_SECS
    });

    for attempt in 0..=1u8 {
        if handle.token.is_cancelled() {
            emit(DownloadProgress::cancelled(download_id));
            return;
        }

        let args = build_download_args_with_options(
            &clean_url,
            &output_dir,
            &mode,
            &quality,
            audio_format.as_deref(),
            ffmpeg_path.as_deref(),
            &attempt_options,
        );
        let used_cookies = args.iter().any(|a| a == "--cookies-from-browser");

        let mut cmd = Command::new(&ytdlp_path);
        cmd.args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        configure_tokio_command(&mut cmd);

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                emit(DownloadProgress::error(
                    download_id,
                    format!("Error iniciando yt-dlp: {e}"),
                ));
                return;
            }
        };

        let pid = child.id();
        handle.set_pid(pid);
        let _job = pid.and_then(JobObjectGuard::assign_pid);

        let stderr_task = child.stderr.take().map(|stderr| {
            tokio::spawn(async move {
                let mut reader = BufReader::new(stderr);
                let mut buf = Vec::new();
                let mut lines = Vec::new();
                let mut error_lines: usize = 0;
                loop {
                    buf.clear();
                    match reader.read_until(b'\n', &mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            let line = decode_lossy_line(&buf);
                            if line.contains("ERROR:") {
                                error_lines = error_lines.saturating_add(1);
                            }
                            if lines.len() < 200 {
                                lines.push(line);
                            } else {
                                lines.remove(0);
                                lines.push(line);
                            }
                        }
                    }
                }
                (lines.join("\n"), error_lines)
            })
        });

        let mut final_file: Option<String> = None;
        let mut already_downloaded = false;
        let mut playlist_current: u32 = 0;
        let mut playlist_total: u32 = 0;
        let mut completed_items: usize = 0;
        let mut freshly_downloaded_items: usize = 0;
        let mut current_item_counted = false;
        let mut current_item_has_download_dest = false;
        let mut current_item_reached_100 = false;
        let mut current_track_pct: f32 = 0.0;
        let mut last_emitted_stage: Option<(u32, String)> = None;
        let mut last_emit = Instant::now() - Duration::from_millis(PROGRESS_THROTTLE_MS);
        let mut cancelled = false;
        let mut timed_out = false;
        let inactivity_deadline = tokio::time::sleep(inactivity_duration);
        let max_deadline = tokio::time::sleep(max_duration);
        tokio::pin!(inactivity_deadline);
        tokio::pin!(max_deadline);

        if let Some(stdout) = child.stdout.take() {
            let mut reader = BufReader::new(stdout);
            let mut buf = Vec::new();

            loop {
                buf.clear();
                tokio::select! {
                    _ = handle.token.cancelled() => {
                        cancelled = true;
                        break;
                    }
                    _ = &mut inactivity_deadline => {
                        timed_out = true;
                        break;
                    }
                    _ = &mut max_deadline => {
                        timed_out = true;
                        break;
                    }
                    read_res = reader.read_until(b'\n', &mut buf) => {
                        match read_res {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {
                                inactivity_deadline
                                    .as_mut()
                                    .reset(tokio::time::Instant::now() + inactivity_duration);
                                let line = decode_lossy_line(&buf);
                                match parse_ytdlp_line(&line) {
                                    ParsedYtdlpLine::PlaylistItem { current, total } => {
                                        if !current_item_counted
                                            && current_item_has_download_dest
                                            && current_item_reached_100
                                        {
                                            completed_items = completed_items.saturating_add(1);
                                            freshly_downloaded_items =
                                                freshly_downloaded_items.saturating_add(1);
                                        }
                                        playlist_current = current;
                                        playlist_total = total;
                                        current_item_counted = false;
                                        current_item_has_download_dest = false;
                                        current_item_reached_100 = false;
                                        current_track_pct = 0.0;
                                        last_emitted_stage = None;

                                        if playlist_total > 1 {
                                            let stage = "Analizando pista...".to_string();
                                            let overall_pct = compute_playlist_percent(
                                                playlist_current,
                                                playlist_total,
                                                0.0,
                                            );
                                            last_emitted_stage =
                                                Some((playlist_current, stage.clone()));
                                            emit(DownloadProgress::processing_stage(
                                                download_id.clone(),
                                                overall_pct,
                                                format!(
                                                    "Pista {playlist_current}/{playlist_total} · {stage}"
                                                ),
                                            ));
                                        }
                                    }
                                    ParsedYtdlpLine::Destination(dest) => {
                                        final_file = Some(dest);
                                        if is_finalized_destination_line(&line) {
                                            if !current_item_counted {
                                                completed_items =
                                                    completed_items.saturating_add(1);
                                                freshly_downloaded_items =
                                                    freshly_downloaded_items.saturating_add(1);
                                                current_item_counted = true;
                                            }
                                            if let Some(stage_str) =
                                                stage_for_finalized_destination(&line)
                                            {
                                                let stage = stage_str.to_string();
                                                if last_emitted_stage.as_ref()
                                                    != Some(&(playlist_current, stage.clone()))
                                                {
                                                    last_emitted_stage =
                                                        Some((playlist_current, stage.clone()));
                                                    if playlist_total > 1 {
                                                        let cur = playlist_current.max(1);
                                                        let overall_pct = compute_playlist_percent(
                                                            cur,
                                                            playlist_total,
                                                            current_track_pct.max(96.0),
                                                        );
                                                        emit(DownloadProgress::processing_stage(
                                                            download_id.clone(),
                                                            overall_pct,
                                                            format!(
                                                                "Pista {cur}/{playlist_total} · {stage}"
                                                            ),
                                                        ));
                                                    } else {
                                                        emit(DownloadProgress::processing_stage(
                                                            download_id.clone(),
                                                            96.0,
                                                            stage,
                                                        ));
                                                    }
                                                }
                                            }
                                        } else {
                                            current_item_has_download_dest = true;
                                        }
                                    }
                                    ParsedYtdlpLine::AlreadyDownloaded(file) => {
                                        already_downloaded = true;
                                        if file.is_some() {
                                            final_file = file;
                                        }
                                        if !current_item_counted {
                                            completed_items = completed_items.saturating_add(1);
                                            current_item_counted = true;
                                        }
                                    }
                                    ParsedYtdlpLine::Progress { percent, speed, eta } => {
                                        current_track_pct = percent;
                                        if percent >= 100.0 {
                                            current_item_reached_100 = true;
                                        }
                                        last_emitted_stage = None;
                                        let now = Instant::now();
                                        if percent >= 100.0
                                            || now.duration_since(last_emit)
                                                >= Duration::from_millis(PROGRESS_THROTTLE_MS)
                                        {
                                            last_emit = now;
                                            if playlist_total > 1 {
                                                let cur = playlist_current.max(1);
                                                let overall_pct = compute_playlist_percent(
                                                    cur,
                                                    playlist_total,
                                                    percent,
                                                );
                                                let speed_label = if speed.is_empty() {
                                                    format!("Pista {cur}/{playlist_total}")
                                                } else {
                                                    format!(
                                                        "Pista {cur}/{playlist_total} · {speed}"
                                                    )
                                                };
                                                emit(DownloadProgress::downloading(
                                                    download_id.clone(),
                                                    overall_pct,
                                                    speed_label,
                                                    eta,
                                                ));
                                            } else {
                                                emit(DownloadProgress::downloading(
                                                    download_id.clone(),
                                                    percent,
                                                    speed,
                                                    eta,
                                                ));
                                            }
                                        }
                                    }
                                    ParsedYtdlpLine::Stage(stage) => {
                                        if last_emitted_stage.as_ref()
                                            != Some(&(playlist_current, stage.clone()))
                                        {
                                            last_emitted_stage =
                                                Some((playlist_current, stage.clone()));
                                            if playlist_total > 1 {
                                                let cur = playlist_current.max(1);
                                                let overall_pct = compute_playlist_percent(
                                                    cur,
                                                    playlist_total,
                                                    current_track_pct,
                                                );
                                                emit(DownloadProgress::processing_stage(
                                                    download_id.clone(),
                                                    overall_pct,
                                                    format!(
                                                        "Pista {cur}/{playlist_total} · {stage}"
                                                    ),
                                                ));
                                            } else {
                                                let pct = if stage == "Analizando pista..."
                                                    && current_track_pct <= 0.0
                                                {
                                                    0.0
                                                } else {
                                                    96.0
                                                };
                                                emit(DownloadProgress::processing_stage(
                                                    download_id.clone(),
                                                    pct,
                                                    stage,
                                                ));
                                            }
                                        }
                                    }
                                    ParsedYtdlpLine::Processing => {
                                        if playlist_total > 1 {
                                            let cur = playlist_current.max(1);
                                            let overall_pct = compute_playlist_percent(
                                                cur,
                                                playlist_total,
                                                current_track_pct,
                                            );
                                            emit(DownloadProgress::processing_stage(
                                                download_id.clone(),
                                                overall_pct,
                                                format!(
                                                    "Pista {cur}/{playlist_total} · Procesando..."
                                                ),
                                            ));
                                        } else {
                                            emit(DownloadProgress::processing_stage(
                                                download_id.clone(),
                                                96.0,
                                                "Procesando...".to_string(),
                                            ));
                                        }
                                    }
                                    ParsedYtdlpLine::Other => {}
                                }
                            }
                        }
                    }
                }
            }
        }

        if cancelled || timed_out {
            if let Some(p) = pid {
                kill_process_tree(p);
            }
            let _ = child.kill().await;
            let _ = child.wait().await;
            handle.set_pid(None);
            if let Some(t) = stderr_task {
                t.abort();
            }
            cleanup_job_artifacts(&output_dir, job_started_at);
            if cancelled {
                emit(DownloadProgress::cancelled(download_id));
            } else {
                emit(DownloadProgress::error(
                    download_id,
                    "Tiempo de espera agotado durante la descarga".to_string(),
                ));
            }
            return;
        }

        if !current_item_counted && current_item_has_download_dest && current_item_reached_100 {
            completed_items = completed_items.saturating_add(1);
            freshly_downloaded_items = freshly_downloaded_items.saturating_add(1);
        }
        if playlist_total > 0 {
            completed_items = completed_items.min(playlist_total as usize);
        }

        let exit_status = tokio::select! {
            _ = handle.token.cancelled() => {
                if let Some(p) = pid {
                    kill_process_tree(p);
                }
                let _ = child.kill().await;
                let _ = child.wait().await;
                handle.set_pid(None);
                if let Some(t) = stderr_task {
                    t.abort();
                }
                cleanup_job_artifacts(&output_dir, job_started_at);
                emit(DownloadProgress::cancelled(download_id));
                return;
            }
            st = child.wait() => st,
        };

        handle.set_pid(None);

        let (last_stderr, stderr_error_lines) = match stderr_task {
            Some(task) => task.await.unwrap_or_default(),
            None => (String::new(), 0),
        };

        if exit_status.is_ok_and(|s| s.success()) {
            if playlist_total > 1 {
                if already_downloaded && freshly_downloaded_items == 0 {
                    emit(DownloadProgress::skipped(
                        download_id,
                        Some(output_dir.to_string_lossy().to_string()),
                        "Las pistas de la playlist ya existen en la carpeta de destino".to_string(),
                    ));
                } else if stderr_error_lines > 0
                    && completed_items > 0
                    && completed_items < playlist_total as usize
                {
                    let failed = (playlist_total as usize).saturating_sub(completed_items);
                    emit(DownloadProgress::finished(
                        download_id,
                        output_dir.to_string_lossy().to_string(),
                        Some(format!(
                            "{completed_items}/{playlist_total} pistas descargadas ({failed} omitidas)"
                        )),
                    ));
                } else {
                    let summary = if completed_items > 0 {
                        Some(format!(
                            "{completed_items}/{playlist_total} pistas descargadas"
                        ))
                    } else {
                        final_file
                            .as_deref()
                            .and_then(|p| Path::new(p).file_name())
                            .map(|n| n.to_string_lossy().to_string())
                    };
                    emit(DownloadProgress::finished(
                        download_id,
                        output_dir.to_string_lossy().to_string(),
                        summary,
                    ));
                }
            } else if already_downloaded {
                emit(DownloadProgress::skipped(
                    download_id,
                    final_file.or_else(|| Some(output_dir.to_string_lossy().to_string())),
                    "El archivo ya existe en la carpeta de destino".to_string(),
                ));
            } else {
                let out_path =
                    final_file.unwrap_or_else(|| output_dir.to_string_lossy().to_string());
                let filename = Path::new(&out_path)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string());
                emit(DownloadProgress::finished(download_id, out_path, filename));
            }
            return;
        }

        if attempt == 0 && used_cookies && completed_items == 0 && is_cookie_db_error(&last_stderr)
        {
            attempt_options.cookies_browser = Some("none".to_string());
            continue;
        }

        if playlist_total > 1 && completed_items > 0 {
            let missing = (playlist_total as usize).saturating_sub(completed_items);
            let failed = if missing > 0 {
                missing
            } else {
                stderr_error_lines.max(1)
            };
            emit(DownloadProgress::finished(
                download_id,
                output_dir.to_string_lossy().to_string(),
                Some(format!(
                    "{completed_items}/{playlist_total} pistas descargadas ({failed} omitidas)"
                )),
            ));
            return;
        }

        emit(DownloadProgress::error(
            download_id,
            diagnose_ytdlp_error(&last_stderr),
        ));
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ytdlp_stdout_variants() {
        assert_eq!(
            parse_ytdlp_line("[download]  42.5% of 10.00MiB at 2.50MiB/s ETA 00:02"),
            ParsedYtdlpLine::Progress {
                percent: 42.5,
                speed: "2.50MiB/s".to_string(),
                eta: "00:02".to_string(),
            }
        );

        assert_eq!(
            parse_ytdlp_line("[download] Destination: /tmp/song.webm"),
            ParsedYtdlpLine::Destination("/tmp/song.webm".to_string())
        );

        assert_eq!(
            parse_ytdlp_line("[ExtractAudio] Destination: /tmp/song.mp3"),
            ParsedYtdlpLine::Destination("/tmp/song.mp3".to_string())
        );

        assert_eq!(
            parse_ytdlp_line("[Merger] Merging formats into \"/tmp/video.mp4\""),
            ParsedYtdlpLine::Destination("/tmp/video.mp4".to_string())
        );

        assert_eq!(
            parse_ytdlp_line("[download] /tmp/existing.mp3 has already been downloaded"),
            ParsedYtdlpLine::AlreadyDownloaded(Some("/tmp/existing.mp3".to_string()))
        );

        assert_eq!(
            parse_ytdlp_line("[ExtractAudio] Extracting audio"),
            ParsedYtdlpLine::Stage("Convirtiendo audio...".to_string())
        );
    }

    #[test]
    fn parses_playlist_items_and_postprocessing_stages() {
        assert_eq!(
            parse_ytdlp_line("[download] Downloading item 1 of 82"),
            ParsedYtdlpLine::PlaylistItem {
                current: 1,
                total: 82,
            }
        );
        assert_eq!(
            parse_ytdlp_line("[download] Downloading video 14 of 50"),
            ParsedYtdlpLine::PlaylistItem {
                current: 14,
                total: 50,
            }
        );
        assert_eq!(
            parse_ytdlp_line("[youtube] Extracting URL: https://www.youtube.com/watch?v=abc"),
            ParsedYtdlpLine::Stage("Analizando pista...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[info] abc: Downloading 1 format(s): 251"),
            ParsedYtdlpLine::Stage("Analizando pista...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[generic] Extracting URL: https://example.com/v"),
            ParsedYtdlpLine::Stage("Analizando pista...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[ExtractAudio] Converting audio"),
            ParsedYtdlpLine::Stage("Convirtiendo audio...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[ThumbnailsConvertor] Converting thumbnail \"a.webp\" to png"),
            ParsedYtdlpLine::Stage("Carátula 1:1...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[EmbedThumbnail] mutagen: Adding thumbnail to \"a.opus\""),
            ParsedYtdlpLine::Stage("Carátula 1:1...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[Metadata] Adding metadata to \"a.opus\""),
            ParsedYtdlpLine::Stage("Metadatos...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[ModifyChapters] Removing chapters"),
            ParsedYtdlpLine::Stage("Metadatos...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[Merger] Merging formats"),
            ParsedYtdlpLine::Stage("Uniendo pistas...".to_string())
        );
        assert_eq!(
            parse_ytdlp_line("[SponsorBlock] Fetching SponsorBlock segments"),
            ParsedYtdlpLine::Stage("SponsorBlock...".to_string())
        );
    }

    #[test]
    fn computes_overall_playlist_percent_accurately() {
        assert!((compute_playlist_percent(1, 82, 0.0) - 0.0).abs() < 0.01);
        assert!((compute_playlist_percent(1, 82, 50.0) - (0.5 / 82.0 * 100.0)).abs() < 0.01);
        assert!((compute_playlist_percent(41, 82, 100.0) - 50.0).abs() < 0.01);
        assert!((compute_playlist_percent(82, 82, 100.0) - 99.5).abs() < 0.01);
        assert!((compute_playlist_percent(2, 4, 50.0) - 37.5).abs() < 0.01);
    }

    #[test]
    fn diagnoses_private_age_bot_unavailable_geo_and_429_separately() {
        let priv_msg = diagnose_ytdlp_error("ERROR: [youtube] abc: Private video. Sign in if you've been granted access to this video");
        assert!(priv_msg.contains("Video o playlist privada"));
        assert!(!priv_msg.contains("+18"));
        assert!(!priv_msg.contains("anti-bot"));

        let priv_pl = diagnose_ytdlp_error("ERROR: [youtube:tab] PL123: This playlist is private.");
        assert!(priv_pl.contains("Video o playlist privada"));

        let unviewable_pl =
            diagnose_ytdlp_error("ERROR: [youtube:tab] PL123: The playlist type is unviewable.");
        assert!(unviewable_pl.contains("Video o playlist privada"));

        let age_msg = diagnose_ytdlp_error(
            "ERROR: [youtube] xyz: Sign in to confirm your age. This video may be inappropriate for some users.",
        );
        assert!(age_msg.contains("Restricción de edad (+18)"));
        assert!(!age_msg.contains("privada"));
        assert!(!age_msg.contains("anti-bot"));

        let bot_msg = diagnose_ytdlp_error(
            "ERROR: [youtube] xyz: Sign in to confirm you're not a bot. Use --cookies-from-browser",
        );
        assert!(bot_msg.contains("verificación anti-bot"));
        assert!(!bot_msg.contains("+18"));
        assert!(!bot_msg.contains("privada"));

        let bot_curly = diagnose_ytdlp_error("ERROR: Sign in to confirm you’re not a bot");
        assert!(bot_curly.contains("verificación anti-bot"));

        let unavail = diagnose_ytdlp_error("ERROR: [youtube] xyz: Video unavailable");
        assert_eq!(unavail, "Video eliminado o no disponible en YouTube");

        let geo = diagnose_ytdlp_error(
            "ERROR: [youtube] xyz: Video unavailable. The uploader has not made this video available in your country",
        );
        assert_eq!(geo, "Bloqueo regional por derechos de autor");

        let rate = diagnose_ytdlp_error(
            "ERROR: unable to download video data: HTTP Error 429: Too Many Requests",
        );
        assert!(rate.contains("Límite temporal"));
    }

    #[test]
    fn detects_cookie_db_errors_for_fallback_retry() {
        assert!(is_cookie_db_error(
            "ERROR: could not find firefox cookies database"
        ));
        assert!(is_cookie_db_error("ERROR: Failed to decrypt with DPAPI"));
        assert!(is_cookie_db_error("ERROR: SecretStorage keyring locked"));
        assert!(is_cookie_db_error(
            "ERROR: Could not copy Chrome cookie database"
        ));
        assert!(!is_cookie_db_error(
            "ERROR: [youtube] abc: Video unavailable"
        ));
    }

    #[test]
    fn build_args_adds_ignore_errors_for_playlists_and_respects_cookies_browser() {
        let pl_args = build_download_args(
            "https://www.youtube.com/playlist?list=PL1234567890",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            false,
        );
        assert!(pl_args.contains(&"--yes-playlist".to_string()));
        assert!(pl_args.contains(&"--ignore-errors".to_string()));

        let single_args = build_download_args(
            "https://www.youtube.com/watch?v=abc123",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            false,
        );
        assert!(single_args.contains(&"--no-playlist".to_string()));
        assert!(!single_args.contains(&"--ignore-errors".to_string()));

        // Explicit browser adds --cookies-from-browser for YouTube URLs
        let with_firefox = build_download_args_with_options(
            "https://www.youtube.com/watch?v=abc123",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            &DownloadOptions {
                cookies_browser: Some("firefox".to_string()),
                ..Default::default()
            },
        );
        let cb_idx = with_firefox
            .iter()
            .position(|a| a == "--cookies-from-browser")
            .unwrap();
        assert_eq!(with_firefox[cb_idx + 1], "firefox");

        // Explicit "none" disables cookies even on private playlists
        let disabled_wl = build_download_args_with_options(
            "https://www.youtube.com/playlist?list=WL",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            &DownloadOptions {
                cookies_browser: Some("none".to_string()),
                ..Default::default()
            },
        );
        assert!(!disabled_wl.contains(&"--cookies-from-browser".to_string()));

        // Non-YouTube URLs do not receive --cookies-from-browser
        let non_yt = build_download_args_with_options(
            "https://vimeo.com/123456",
            Path::new("/tmp/videos"),
            "video",
            "1080p",
            None,
            None,
            &DownloadOptions {
                cookies_browser: Some("firefox".to_string()),
                ..Default::default()
            },
        );
        assert!(!non_yt.contains(&"--cookies-from-browser".to_string()));
    }

    #[test]
    fn parse_media_metadata_skips_null_entries_from_ignore_errors() {
        let payload = serde_json::json!({
            "_type": "playlist",
            "title": "Mi Playlist 82",
            "entries": [
                null,
                {
                    "id": "abc123",
                    "title": "Track 1",
                    "uploader": "Artist",
                    "duration": 185.0,
                    "thumbnail": "https://i.ytimg.com/vi/abc123/hqdefault.jpg"
                },
                null,
                {
                    "id": "def456",
                    "title": "Track 2"
                }
            ]
        });
        let meta =
            parse_media_metadata_json(&payload, "https://www.youtube.com/playlist?list=PL12345");
        assert!(meta.is_playlist);
        assert_eq!(meta.entries.len(), 2);
        assert_eq!(meta.entries[0].title, "Track 1");
        assert_eq!(meta.entries[1].title, "Track 2");
        assert_eq!(
            meta.thumbnail.as_deref(),
            Some("https://i.ytimg.com/vi/abc123/hqdefault.jpg")
        );
    }

    #[test]
    fn decodes_cp1252_and_crlf_without_panicking() {
        // "Canción" in Windows-1252 (0xf3 = ó) followed by CRLF
        let raw = b"[download] Destination: C:\\Music\\Canci\xf3n.mp3\r\n";
        let decoded = decode_lossy_line(raw);
        assert!(decoded.starts_with("[download] Destination: C:\\Music\\Canci"));
        assert!(decoded.ends_with("n.mp3"));
        assert!(!decoded.contains('\r'));
        assert!(!decoded.contains('\n'));
    }

    #[test]
    fn build_args_always_includes_double_dash_terminator_and_wl_playlist() {
        let args = build_download_args(
            "https://www.youtube.com/playlist?list=WL",
            Path::new("/tmp/music"),
            "audio",
            "mp3",
            Some("mp3"),
            Some(Path::new("/usr/bin/ffmpeg")),
            false,
        );
        let sep_idx = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(
            args[sep_idx + 1],
            "https://www.youtube.com/playlist?list=WL"
        );
        let ff_idx = args.iter().position(|a| a == "--ffmpeg-location").unwrap();
        assert_eq!(args[ff_idx + 1], "/usr/bin");
        assert!(args.contains(&"--yes-playlist".to_string()));
        assert!(args.contains(&"--no-mtime".to_string()));
        let timeout_idx = args.iter().position(|a| a == "--socket-timeout").unwrap();
        assert_eq!(args[timeout_idx + 1], "15");
        let retries_idx = args.iter().position(|a| a == "--retries").unwrap();
        assert_eq!(args[retries_idx + 1], "3");
        let q_idx = args.iter().position(|a| a == "--audio-quality").unwrap();
        assert_eq!(args[q_idx + 1], "320K");
        assert!(!args.contains(&"--sponsorblock-remove".to_string()));
        assert!(args.contains(&"--convert-thumbnails".to_string()));
        assert!(args.contains(&"--playlist-end".to_string()));
    }

    #[test]
    fn build_args_opt_in_sponsorblock_and_opus_quality() {
        let args = build_download_args(
            "https://www.youtube.com/watch?v=abc123",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            true,
        );
        let sb_idx = args
            .iter()
            .position(|a| a == "--sponsorblock-remove")
            .unwrap();
        assert_eq!(args[sb_idx + 1], "music_offtopic");
        let q_idx = args.iter().position(|a| a == "--audio-quality").unwrap();
        assert_eq!(args[q_idx + 1], "0");
        assert!(args.contains(&"--no-mtime".to_string()));
    }

    #[test]
    fn build_args_audio_enforces_square_crop_topic_strip_and_noise_cleanup() {
        let args = build_download_args(
            "https://www.youtube.com/watch?v=abc123",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            false,
        );

        let conv_idx = args
            .iter()
            .position(|a| a == "--convert-thumbnails")
            .unwrap();
        assert_eq!(args[conv_idx + 1], "jpg>png/jpg");

        let ppa_idx = args.iter().position(|a| a == "--ppa").unwrap();
        assert_eq!(args[ppa_idx + 1], SQUARE_COVER_PPA);
        assert!(args[ppa_idx + 1].contains("ThumbnailsConvertor:"));
        assert!(args[ppa_idx + 1].contains("crop='if(gt(iw,ih),ih,iw)':'if(gt(iw,ih),ih,iw)'"));

        // Verify "- Topic" removal rule on artist metadata
        let has_topic_strip = args.windows(4).any(|w| {
            w[0] == "--replace-in-metadata"
                && w[1] == "artist"
                && w[2] == ARTIST_TOPIC_CLEANUP_REGEX
                && w[3].is_empty()
        });
        assert!(has_topic_strip, "expected artist - Topic cleanup rule");

        // Verify broadened title noise regexes cover Audio Official, Visualizer, Sub Español, Letra, Lyric Video
        assert!(args.contains(&TITLE_BRACKET_NOISE_REGEX.to_string()));
        assert!(args.contains(&TITLE_TRAILING_NOISE_REGEX.to_string()));
        assert!(TITLE_BRACKET_NOISE_REGEX.contains("audio\\s*official"));
        assert!(TITLE_BRACKET_NOISE_REGEX.contains("visualizer"));
        assert!(TITLE_BRACKET_NOISE_REGEX.contains("espa[ñn]ol"));
        assert!(TITLE_BRACKET_NOISE_REGEX.contains("letra"));
        assert!(TITLE_BRACKET_NOISE_REGEX.contains("lyric\\s*video"));

        // Verify artist-title dedup and split rules exist
        assert!(args.contains(&r"(?i)^(.+?)\s*[-–—]\s*\1\s*[-–—]\s*".to_string()));
        assert!(args.contains(&r"%(title)s:(?P<artist>.+?)\s+[-–—]\s+(?P<title>.+)".to_string()));
    }

    #[test]
    fn cleanup_job_artifacts_removes_temp_files_and_never_deletes_m3u8_or_final_audio() {
        let tmp =
            std::env::temp_dir().join(format!("snapstream_cleanup_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        let started_at = SystemTime::now()
            .checked_sub(Duration::from_secs(2))
            .unwrap_or(SystemTime::UNIX_EPOCH);

        let should_delete = [
            "Artist - Track.opus.part",
            "Artist - Track.f251.webm.part-Frag3",
            "Artist - Track.opus.ytdl",
            "Artist - Track.f251.webm",
            "Artist - Track.f137.mp4",
            "Artist - Track.f140.m4a",
            "Artist - Track.webp",
        ];
        let should_keep = [
            "playlist.m3u8",
            "stream.f251.m3u8",
            "Artist - Finished.opus",
            "Artist - Finished.mp3",
            "Artist - Finished.flac",
            "My Video.mp4",
        ];

        for name in should_delete.iter().chain(should_keep.iter()) {
            std::fs::write(tmp.join(name), b"test").unwrap();
        }

        cleanup_job_artifacts(&tmp, started_at);

        for name in should_delete {
            assert!(
                !tmp.join(name).exists(),
                "expected temporary artifact to be removed: {name}"
            );
        }
        for name in should_keep {
            assert!(
                tmp.join(name).exists(),
                "expected protected/completed file to remain intact: {name}"
            );
        }

        // Files strictly older than `started_at` must not be touched
        let future_started_at = SystemTime::now() + Duration::from_secs(60);
        let preexisting_webp = tmp.join("existing_cover.webp");
        std::fs::write(&preexisting_webp, b"cover").unwrap();
        cleanup_job_artifacts(&tmp, future_started_at);
        assert!(preexisting_webp.exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn build_args_with_tier3_options_handles_rate_limit_subfolders_and_custom_metadata() {
        let opts = DownloadOptions {
            sponsorblock_enabled: false,
            rate_limit: Some("5m".to_string()),
            organize_by_artist_album: true,
            custom_metadata: CustomDownloadMetadata {
                artist: Some("Duki\n".to_string()),
                title: Some("Part 1: 100% Live\r\0".to_string()),
                album: Some("Bocanada".to_string()),
            },
            cookies_browser: None,
        };
        let args = build_download_args_with_options(
            "https://www.youtube.com/watch?v=abc123",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            &opts,
        );

        let rl_idx = args.iter().position(|a| a == "--limit-rate").unwrap();
        assert_eq!(args[rl_idx + 1], "5M");

        let out_idx = args.iter().position(|a| a == "-o").unwrap();
        let out_tpl = &args[out_idx + 1];
        assert!(out_tpl.contains("Duki"));
        assert!(out_tpl.contains("Bocanada"));
        assert!(out_tpl.contains("100%% Live"));

        assert!(args.contains(&"%(snapstream_lit|)sDuki:%(artist)s".to_string()));
        assert!(args.contains(&r"%(snapstream_lit|)sPart 1\: 100%% Live:%(title)s".to_string()));
        assert!(args.contains(&"%(snapstream_lit|)sBocanada:%(album)s".to_string()));

        // Verify default organize_by_artist_album=false keeps flat output path
        let flat_args = build_download_args_with_options(
            "https://www.youtube.com/watch?v=abc123",
            Path::new("/tmp/music"),
            "audio",
            "opus",
            Some("opus"),
            None,
            &DownloadOptions::default(),
        );
        let flat_out_idx = flat_args.iter().position(|a| a == "-o").unwrap();
        assert!(flat_args[flat_out_idx + 1].ends_with("%(artist,uploader)s - %(title)s.%(ext)s"));
        assert!(!flat_args.contains(&"--limit-rate".to_string()));
    }
}
