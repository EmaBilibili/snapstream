use std::net::IpAddr;
use std::sync::Arc;

use http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    AUTHORIZATION, CONTENT_TYPE, ORIGIN, RETRY_AFTER, VARY,
};
use http::{HeaderValue, Method, Request, Response, StatusCode};
use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::body::Incoming;

use crate::config::{ALLOWED_CORS_ORIGINS, MAX_REQUEST_BODY_BYTES};
use crate::error::AppError;
use crate::models::{
    CustomDownloadMetadata, PingResponse, RemoteDownloadPayload, RemoteDownloadQueued,
    RemoteTrackExistStatus, TrackItemQuery,
};
use crate::server::rate_limit::{resolve_client_ip, AuthRateLimiter};
use crate::services::events::ProgressSink;
use crate::services::{discover, downloader, library, navidrome, updater, ytdlp};
use crate::state::{constant_time_eq, AppState};

pub type HttpBody = Full<Bytes>;

/// Checks whether the incoming `Origin` header is on the strict CORS allowlist.
pub fn allowed_cors_origin(origin: Option<&str>) -> Option<&str> {
    let raw = origin?.trim();
    ALLOWED_CORS_ORIGINS.iter().copied().find(|o| *o == raw)
}

/// Validates an `Authorization: Bearer <token>` header against the active server token.
pub fn is_authorized(auth_header: Option<&str>, expected_token: &str) -> bool {
    let Some(header) = auth_header else {
        return false;
    };
    let Some(provided) = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
    else {
        return false;
    };
    let provided = provided.trim();
    !provided.is_empty() && !expected_token.is_empty() && constant_time_eq(provided, expected_token)
}

fn attach_cors(resp: &mut Response<HttpBody>, allowed_origin: Option<&str>) {
    let headers = resp.headers_mut();
    if let Some(origin) = allowed_origin {
        if let Ok(val) = HeaderValue::from_str(origin) {
            headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, val);
            headers.insert(VARY, HeaderValue::from_static("Origin"));
        }
    }
}

fn build_json_response<T: serde::Serialize>(
    status: StatusCode,
    payload: &T,
    allowed_origin: Option<&str>,
) -> Response<HttpBody> {
    let bytes = serde_json::to_vec(payload).unwrap_or_else(|_| {
        br#"{"code":"internal_error","message":"Serialization failed"}"#.to_vec()
    });
    let mut resp = Response::new(Full::new(Bytes::from(bytes)));
    *resp.status_mut() = status;
    resp.headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    attach_cors(&mut resp, allowed_origin);
    resp
}

fn build_error_response(err: AppError, allowed_origin: Option<&str>) -> Response<HttpBody> {
    let status = match &err {
        AppError::InvalidInput(_) => StatusCode::BAD_REQUEST,
        AppError::SecurityViolation(_) => StatusCode::FORBIDDEN,
        AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
        AppError::NotFound(_) => StatusCode::NOT_FOUND,
        AppError::Timeout(_) => StatusCode::GATEWAY_TIMEOUT,
        AppError::Cancelled(_) => StatusCode::CONFLICT,
        AppError::Process(_) | AppError::Network(_) | AppError::Io(_) | AppError::Internal(_) => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    build_json_response(status, &err, allowed_origin)
}

fn build_empty_response(status: StatusCode, allowed_origin: Option<&str>) -> Response<HttpBody> {
    let mut resp = Response::new(Full::new(Bytes::new()));
    *resp.status_mut() = status;
    attach_cors(&mut resp, allowed_origin);
    resp
}

pub fn timeout_response() -> Response<HttpBody> {
    build_error_response(
        AppError::Timeout("Tiempo de espera agotado procesando la petición".to_string()),
        None,
    )
}

fn build_rate_limited_response(
    retry_after_secs: u64,
    allowed_origin: Option<&str>,
) -> Response<HttpBody> {
    let payload = serde_json::json!({
        "code": "rate_limited",
        "message": "Demasiados intentos de autenticación fallidos. Reintenta más tarde.",
        "retry_after": retry_after_secs,
    });
    let mut resp = build_json_response(StatusCode::TOO_MANY_REQUESTS, &payload, allowed_origin);
    if let Ok(val) = HeaderValue::from_str(&retry_after_secs.to_string()) {
        resp.headers_mut().insert(RETRY_AFTER, val);
    }
    resp
}

fn extract_query_param(query: Option<&str>, key: &str) -> Option<String> {
    let q = query?;
    url::form_urlencoded::parse(q.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
        .filter(|s| !s.trim().is_empty())
}

async fn read_body_limited(body: Incoming) -> Result<Vec<u8>, AppError> {
    let mut buf = Vec::new();
    let mut body = body;
    while let Some(frame_res) = body.frame().await {
        let frame = frame_res
            .map_err(|e| AppError::InvalidInput(format!("Error leyendo el cuerpo HTTP: {e}")))?;
        if let Ok(chunk) = frame.into_data() {
            if buf.len() + chunk.len() > MAX_REQUEST_BODY_BYTES {
                return Err(AppError::InvalidInput(
                    "El cuerpo de la petición excede el límite de 1 MB".to_string(),
                ));
            }
            buf.extend_from_slice(&chunk);
        }
    }
    Ok(buf)
}

fn extract_cancel_id(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/api/downloads/")?;
    let id_part = rest.strip_suffix("/cancel")?;
    if id_part.is_empty() || id_part.contains('/') {
        return None;
    }
    let decoded = percent_encoding::percent_decode_str(id_part)
        .decode_utf8()
        .ok()?
        .into_owned();
    if decoded.trim().is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn resolve_remote_target_dir(state: &AppState, mode: &str) -> std::path::PathBuf {
    if mode.trim().eq_ignore_ascii_case("audio") {
        state.effective_remote_download_dir()
    } else {
        state.effective_remote_video_dir()
    }
}

pub async fn handle_request(
    req: Request<Incoming>,
    peer_ip: IpAddr,
    sink: Arc<dyn ProgressSink>,
    state: AppState,
    rate_limiter: Arc<AuthRateLimiter>,
    trust_proxy: bool,
) -> Response<HttpBody> {
    let origin_header = req.headers().get(ORIGIN).and_then(|v| v.to_str().ok());
    let cors_origin = allowed_cors_origin(origin_header).map(ToString::to_string);
    let cors_ref = cors_origin.as_deref();

    if req.method() == Method::OPTIONS {
        let mut resp = build_empty_response(StatusCode::NO_CONTENT, cors_ref);
        let headers = resp.headers_mut();
        headers.insert(
            ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
        headers.insert(
            ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Content-Type, Authorization"),
        );
        return resp;
    }

    let client_ip = resolve_client_ip(peer_ip, req.headers(), trust_proxy);
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(ToString::to_string);
    let auth_header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);

    if path.starts_with("/api/") {
        if let Some(retry_after) = rate_limiter.check_blocked(client_ip) {
            return build_rate_limited_response(retry_after, cors_ref);
        }
    }

    let expected_token = state.get_server_token();
    let authenticated = is_authorized(auth_header.as_deref(), &expected_token);

    if method == Method::GET && path == "/api/ping" {
        if auth_header.is_some() {
            if authenticated {
                rate_limiter.record_success(client_ip);
            } else {
                rate_limiter.record_failure(client_ip);
            }
        }
        return build_json_response(
            StatusCode::OK,
            &PingResponse {
                status: "ok".to_string(),
                app: "SnapStream".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                auth_required: true,
                authenticated,
            },
            cors_ref,
        );
    }

    if path.starts_with("/api/") {
        if !authenticated {
            rate_limiter.record_failure(client_ip);
            return build_error_response(
                AppError::Unauthorized("Token Bearer inválido o ausente".to_string()),
                cors_ref,
            );
        }
        rate_limiter.record_success(client_ip);
    }

    match (method.clone(), path.as_str()) {
        (Method::GET, "/api/downloads") => {
            let list = state.list_remote_downloads();
            build_json_response(StatusCode::OK, &list, cors_ref)
        }
        (Method::POST, "/api/download") => {
            let body_bytes = match read_body_limited(req.into_body()).await {
                Ok(b) => b,
                Err(e) => {
                    return build_json_response(StatusCode::PAYLOAD_TOO_LARGE, &e, cors_ref);
                }
            };
            let payload: RemoteDownloadPayload = match serde_json::from_slice(&body_bytes) {
                Ok(p) => p,
                Err(_) => {
                    return build_error_response(
                        AppError::InvalidInput("JSON no válido en /api/download".to_string()),
                        cors_ref,
                    );
                }
            };

            let id = payload
                .id
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("remote_{}", uuid::Uuid::new_v4().simple()));

            if let Some(existing_status) = state.find_existing_download_status(&id) {
                return build_json_response(
                    StatusCode::OK,
                    &RemoteDownloadQueued {
                        id,
                        status: existing_status,
                    },
                    cors_ref,
                );
            }

            let target_dir = resolve_remote_target_dir(&state, &payload.mode)
                .to_string_lossy()
                .to_string();

            let custom_meta = CustomDownloadMetadata {
                artist: payload.custom_artist,
                title: payload.custom_title,
                album: payload.custom_album,
            };

            match downloader::spawn_download_task(
                sink,
                state,
                id,
                payload.url,
                payload.title,
                target_dir,
                payload.mode,
                payload.quality,
                payload.thumbnail,
                true,
                custom_meta,
            ) {
                Ok(queued_id) => build_json_response(
                    StatusCode::OK,
                    &RemoteDownloadQueued {
                        id: queued_id,
                        status: "queued".to_string(),
                    },
                    cors_ref,
                ),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::POST, p) if extract_cancel_id(p).is_some() => {
            let Some(id) = extract_cancel_id(p) else {
                return build_error_response(
                    AppError::InvalidInput("ID de descarga inválido".to_string()),
                    cors_ref,
                );
            };
            let cancelled = state.cancel_download(&id);
            build_json_response(
                StatusCode::OK,
                &serde_json::json!({ "id": id, "cancelled": cancelled }),
                cors_ref,
            )
        }
        (Method::POST, "/api/info") | (Method::GET, "/api/info") => {
            let target_url = if method == Method::POST {
                let body_bytes = match read_body_limited(req.into_body()).await {
                    Ok(b) => b,
                    Err(e) => {
                        return build_json_response(StatusCode::PAYLOAD_TOO_LARGE, &e, cors_ref);
                    }
                };
                serde_json::from_slice::<serde_json::Value>(&body_bytes)
                    .ok()
                    .and_then(|v| v["url"].as_str().map(ToString::to_string))
            } else {
                extract_query_param(query.as_deref(), "url")
            };

            let Some(url) = target_url else {
                return build_error_response(
                    AppError::InvalidInput("Falta el parámetro 'url'".to_string()),
                    cors_ref,
                );
            };

            match ytdlp::get_media_info(&state, &url).await {
                Ok(meta) => build_json_response(StatusCode::OK, &meta, cors_ref),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::POST, "/api/search") | (Method::GET, "/api/search") => {
            let target_query = if method == Method::POST {
                let body_bytes = match read_body_limited(req.into_body()).await {
                    Ok(b) => b,
                    Err(e) => {
                        return build_json_response(StatusCode::PAYLOAD_TOO_LARGE, &e, cors_ref);
                    }
                };
                serde_json::from_slice::<serde_json::Value>(&body_bytes)
                    .ok()
                    .and_then(|v| v["query"].as_str().map(ToString::to_string))
            } else {
                extract_query_param(query.as_deref(), "query")
            };

            let Some(q) = target_query else {
                return build_error_response(
                    AppError::InvalidInput("Falta el parámetro 'query'".to_string()),
                    cors_ref,
                );
            };

            match ytdlp::search_music(&state, &q).await {
                Ok(results) => build_json_response(StatusCode::OK, &results, cors_ref),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::POST, "/api/check_tracks") => {
            let body_bytes = match read_body_limited(req.into_body()).await {
                Ok(b) => b,
                Err(e) => {
                    return build_json_response(StatusCode::PAYLOAD_TOO_LARGE, &e, cors_ref);
                }
            };
            let parsed = serde_json::from_slice::<serde_json::Value>(&body_bytes)
                .ok()
                .and_then(|v| v.get("tracks").cloned())
                .and_then(|arr| serde_json::from_value::<Vec<TrackItemQuery>>(arr).ok());

            let Some(tracks) = parsed else {
                return build_error_response(
                    AppError::InvalidInput("JSON no válido en /api/check_tracks".to_string()),
                    cors_ref,
                );
            };

            let target_dir = Some(
                state
                    .effective_remote_download_dir()
                    .to_string_lossy()
                    .to_string(),
            );
            match library::check_tracks_exist(target_dir, tracks).await {
                Ok(results) => {
                    // Never leak local filesystem paths (`matched_file`) over HTTP.
                    let sanitized: Vec<RemoteTrackExistStatus> = results
                        .into_iter()
                        .map(|r| RemoteTrackExistStatus {
                            id: r.id,
                            exists: r.exists,
                        })
                        .collect();
                    build_json_response(StatusCode::OK, &sanitized, cors_ref)
                }
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::POST, "/api/library/rescan") => match navidrome::trigger_scan(&state).await {
            Ok(result) => build_json_response(StatusCode::OK, &result, cors_ref),
            Err(e) => build_error_response(e, cors_ref),
        },
        (Method::GET, "/api/release/latest") => {
            match updater::fetch_latest_release(&state.http_client).await {
                Ok(info) => build_json_response(StatusCode::OK, &info, cors_ref),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::GET, "/api/discover") => {
            let country = extract_query_param(query.as_deref(), "country");
            let force_refresh = extract_query_param(query.as_deref(), "refresh")
                .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true"));
            let playlist_page = extract_query_param(query.as_deref(), "playlist_page")
                .and_then(|v| v.trim().parse::<u32>().ok());
            let playlist_category = extract_query_param(query.as_deref(), "playlist_category");
            match discover::get_discover_feed(
                &state,
                country,
                force_refresh,
                playlist_page,
                playlist_category,
            )
            .await
            {
                Ok(feed) => build_json_response(StatusCode::OK, &feed, cors_ref),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::GET, "/api/discover/playlist") => {
            let Some(playlist_id) = extract_query_param(query.as_deref(), "id") else {
                return build_error_response(
                    AppError::InvalidInput("Falta el parámetro 'id'".to_string()),
                    cors_ref,
                );
            };
            let title = extract_query_param(query.as_deref(), "title");
            let thumbnail = extract_query_param(query.as_deref(), "thumbnail");
            match discover::get_discover_playlist(
                &state.http_client,
                &playlist_id,
                title.as_deref(),
                thumbnail.as_deref(),
            )
            .await
            {
                Ok(meta) => build_json_response(StatusCode::OK, &meta, cors_ref),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::POST, "/api/discover/artists") => {
            let body_bytes = match read_body_limited(req.into_body()).await {
                Ok(b) => b,
                Err(e) => {
                    return build_json_response(StatusCode::PAYLOAD_TOO_LARGE, &e, cors_ref);
                }
            };
            #[derive(serde::Deserialize)]
            struct ArtistActionPayload {
                action: String,
                artist: String,
            }
            let payload: ArtistActionPayload = match serde_json::from_slice(&body_bytes) {
                Ok(p) => p,
                Err(_) => {
                    return build_error_response(
                        AppError::InvalidInput(
                            "JSON no válido en /api/discover/artists".to_string(),
                        ),
                        cors_ref,
                    );
                }
            };
            match discover::update_discover_artists(&state, &payload.action, &payload.artist).await
            {
                Ok(view) => build_json_response(StatusCode::OK, &view, cors_ref),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        (Method::POST, "/api/discover/dismiss") => {
            let body_bytes = match read_body_limited(req.into_body()).await {
                Ok(b) => b,
                Err(e) => {
                    return build_json_response(StatusCode::PAYLOAD_TOO_LARGE, &e, cors_ref);
                }
            };
            #[derive(serde::Deserialize)]
            struct DismissActionPayload {
                action: String,
                #[serde(default)]
                item_id: String,
            }
            let payload: DismissActionPayload = match serde_json::from_slice(&body_bytes) {
                Ok(p) => p,
                Err(_) => {
                    return build_error_response(
                        AppError::InvalidInput(
                            "JSON no válido en /api/discover/dismiss".to_string(),
                        ),
                        cors_ref,
                    );
                }
            };
            match state.update_discover_dismiss(&payload.action, &payload.item_id) {
                Ok(dismissed_ids) => build_json_response(
                    StatusCode::OK,
                    &serde_json::json!({ "dismissed_ids": dismissed_ids }),
                    cors_ref,
                ),
                Err(e) => build_error_response(e, cors_ref),
            }
        }
        _ => build_error_response(
            AppError::NotFound("Ruta no encontrada".to_string()),
            cors_ref,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cors_allows_only_explicit_tauri_and_dev_origins() {
        assert_eq!(
            allowed_cors_origin(Some("tauri://localhost")),
            Some("tauri://localhost")
        );
        assert_eq!(
            allowed_cors_origin(Some("http://tauri.localhost")),
            Some("http://tauri.localhost")
        );
        assert_eq!(
            allowed_cors_origin(Some("https://tauri.localhost")),
            Some("https://tauri.localhost")
        );
        assert_eq!(
            allowed_cors_origin(Some("http://localhost:1420")),
            Some("http://localhost:1420")
        );

        assert!(allowed_cors_origin(Some("https://evil.example")).is_none());
        assert!(allowed_cors_origin(Some("*")).is_none());
        assert!(allowed_cors_origin(Some("http://localhost:3000")).is_none());
        assert!(allowed_cors_origin(None).is_none());
    }

    #[test]
    fn bearer_auth_validates_strictly() {
        let token = "0123456789abcdef0123456789abcdef";
        assert!(is_authorized(Some(&format!("Bearer {token}")), token));
        assert!(!is_authorized(Some("Bearer wrong"), token));
        assert!(!is_authorized(Some("Basic dXNlcjpwYXNz"), token));
        assert!(!is_authorized(Some("Bearer "), token));
        assert!(!is_authorized(None, token));
        assert!(!is_authorized(Some("Bearer anything"), ""));
    }

    #[test]
    fn cancel_route_extracts_and_decodes_id() {
        assert_eq!(
            extract_cancel_id("/api/downloads/abc123/cancel").as_deref(),
            Some("abc123")
        );
        assert_eq!(
            extract_cancel_id("/api/downloads/remote%201/cancel").as_deref(),
            Some("remote 1")
        );
        assert!(extract_cancel_id("/api/downloads//cancel").is_none());
        assert!(extract_cancel_id("/api/downloads/a/b/cancel").is_none());
        assert!(extract_cancel_id("/api/downloads/abc").is_none());
    }

    #[test]
    fn remote_download_routes_audio_and_video_to_separate_directories() {
        let tmp =
            std::env::temp_dir().join(format!("snapstream_route_test_{}", uuid::Uuid::new_v4()));
        let music_dir = tmp.join("music");
        let video_dir = tmp.join("videos");
        let state = AppState::new(Some(tmp.clone()), None);
        state
            .update_server_config(crate::models::ServerConfigPatch {
                remote_download_dir: Some(music_dir.to_string_lossy().to_string()),
                remote_video_dir: Some(video_dir.to_string_lossy().to_string()),
                ..Default::default()
            })
            .unwrap();

        assert_eq!(resolve_remote_target_dir(&state, "audio"), music_dir);
        assert_eq!(resolve_remote_target_dir(&state, "AUDIO"), music_dir);
        assert_eq!(resolve_remote_target_dir(&state, "video"), video_dir);
        assert_eq!(resolve_remote_target_dir(&state, "image"), video_dir);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
