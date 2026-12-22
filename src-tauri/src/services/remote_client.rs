use std::time::Duration;

use reqwest::RequestBuilder;
use url::Url;

use crate::config::{REMOTE_PING_TIMEOUT_SECS, REMOTE_REQUEST_TIMEOUT_SECS, SERVER_PORT};
use crate::error::{AppError, AppResult};
use crate::models::{
    MediaMetadata, PingResponse, RemoteDownloadPayload, RemoteDownloadQueued, RemoteDownloadStatus,
    RemoteTrackExistStatus, SearchResult, TrackItemQuery,
};

/// Resolves a user-supplied PC address (IP, hostname, host:port, or full URL) into a valid `Url`.
pub fn resolve_remote_url(raw: &str, endpoint: &str) -> AppResult<Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            "La dirección de la PC remota está vacía".to_string(),
        ));
    }

    let endpoint_clean = endpoint.trim_start_matches('/');

    let base_str = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.ends_with(".trycloudflare.com")
        || trimmed.ends_with(".ts.net")
        || trimmed.ends_with(".net")
        || trimmed.ends_with(".com")
        || trimmed.ends_with(".org")
        || trimmed.ends_with(".app")
    {
        format!("https://{trimmed}")
    } else {
        format!("http://{trimmed}")
    };

    let mut base = Url::parse(&base_str)
        .map_err(|e| AppError::InvalidInput(format!("Dirección remota no válida: {e}")))?;

    if !matches!(base.scheme(), "http" | "https") {
        return Err(AppError::SecurityViolation(
            "Solo se permiten direcciones http:// o https://".to_string(),
        ));
    }

    if base.scheme() == "http" && base.port().is_none() {
        let _ = base.set_port(Some(SERVER_PORT));
    }

    let joined = format!("{}/{}", base.as_str().trim_end_matches('/'), endpoint_clean);
    Url::parse(&joined)
        .map_err(|e| AppError::InvalidInput(format!("Endpoint remoto no válido: {e}")))
}

fn with_auth(req: RequestBuilder, token: Option<&str>) -> RequestBuilder {
    if let Some(t) = token.map(str::trim).filter(|s| !s.is_empty()) {
        req.bearer_auth(t)
    } else {
        req
    }
}

async fn handle_error_response(resp: reqwest::Response) -> AppError {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let message = serde_json::from_str::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| {
            v.get("message")
                .or_else(|| v.get("error"))
                .and_then(|m| m.as_str())
                .map(ToString::to_string)
        })
        .unwrap_or_else(|| {
            if body.trim().is_empty() {
                format!("HTTP {status}")
            } else {
                body
            }
        });

    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        AppError::Unauthorized(format!("Autorización requerida por la PC: {message}"))
    } else {
        AppError::Network(format!("PC respondió con error ({status}): {message}"))
    }
}

pub async fn ping_remote(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
) -> AppResult<PingResponse> {
    let target = resolve_remote_url(pc_ip, "api/ping")?;
    let resp = with_auth(
        client
            .get(target.clone())
            .timeout(Duration::from_secs(REMOTE_PING_TIMEOUT_SECS)),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("No se pudo conectar a la PC ({target}): {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<PingResponse>()
        .await
        .map_err(|e| AppError::Network(format!("Respuesta de ping no válida: {e}")))
}

pub async fn send_remote_download(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    item: RemoteDownloadPayload,
) -> AppResult<RemoteDownloadQueued> {
    let target = resolve_remote_url(pc_ip, "api/download")?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS))
            .json(&item),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error enviando orden a la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<RemoteDownloadQueued>()
        .await
        .map_err(|e| AppError::Network(format!("Respuesta no válida al encolar descarga: {e}")))
}

pub async fn get_remote_downloads(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
) -> AppResult<Vec<RemoteDownloadStatus>> {
    let target = resolve_remote_url(pc_ip, "api/downloads")?;
    let resp = with_auth(
        client
            .get(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS)),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error obteniendo descargas de la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<Vec<RemoteDownloadStatus>>()
        .await
        .map_err(|e| AppError::Network(format!("Lista de descargas remota no válida: {e}")))
}

pub async fn cancel_remote_download(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    id: &str,
) -> AppResult<bool> {
    let encoded_id = percent_encoding::utf8_percent_encode(id, percent_encoding::NON_ALPHANUMERIC);
    let target = resolve_remote_url(pc_ip, &format!("api/downloads/{encoded_id}/cancel"))?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS)),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error cancelando descarga remota: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Network(format!("Respuesta no válida al cancelar: {e}")))?;

    Ok(val
        .get("cancelled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false))
}

pub async fn get_remote_media_info(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    url: &str,
) -> AppResult<MediaMetadata> {
    let target = resolve_remote_url(pc_ip, "api/info")?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS + 15))
            .json(&serde_json::json!({ "url": url })),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error conectando a la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<MediaMetadata>()
        .await
        .map_err(|e| AppError::Network(format!("Error procesando metadata remota: {e}")))
}

pub async fn search_remote_music(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    query: &str,
) -> AppResult<Vec<SearchResult>> {
    let target = resolve_remote_url(pc_ip, "api/search")?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS + 15))
            .json(&serde_json::json!({ "query": query })),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error buscando en la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<Vec<SearchResult>>()
        .await
        .map_err(|e| AppError::Network(format!("Error procesando resultados remotos: {e}")))
}

pub async fn check_remote_tracks_exist(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    tracks: Vec<TrackItemQuery>,
) -> AppResult<Vec<RemoteTrackExistStatus>> {
    let target = resolve_remote_url(pc_ip, "api/check_tracks")?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS))
            .json(&serde_json::json!({ "tracks": tracks })),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error consultando biblioteca de la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<Vec<RemoteTrackExistStatus>>()
        .await
        .map_err(|e| AppError::Network(format!("Error procesando verificación de la PC: {e}")))
}
