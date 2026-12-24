use std::time::Duration;

use reqwest::RequestBuilder;
use url::Url;

use crate::config::{REMOTE_PING_TIMEOUT_SECS, REMOTE_REQUEST_TIMEOUT_SECS, SERVER_PORT};
use crate::error::{AppError, AppResult};
use crate::models::{
    ArtistPreferencesView, DiscoverFeed, MediaMetadata, PingResponse, RemoteDownloadPayload,
    RemoteDownloadQueued, RemoteDownloadStatus, RemoteTrackExistStatus, SearchResult,
    TrackItemQuery,
};

const AUTO_HTTPS_SUFFIXES: &[&str] = &[
    ".trycloudflare.com",
    ".ts.net",
    ".net",
    ".com",
    ".org",
    ".app",
    ".com.ar",
    ".ar",
    ".dev",
    ".xyz",
    ".io",
    ".me",
    ".co",
    ".tv",
    ".gg",
];

/// Resolves a user-supplied PC address (IP, hostname, host:port, or full URL) into a valid `Url`.
pub fn resolve_remote_url(raw: &str, endpoint: &str) -> AppResult<Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            "La dirección de la PC remota está vacía".to_string(),
        ));
    }

    let endpoint_clean = endpoint.trim_start_matches('/');
    let lower = trimmed.to_ascii_lowercase();

    let base_str = if lower.starts_with("http://") || lower.starts_with("https://") {
        trimmed.to_string()
    } else if AUTO_HTTPS_SUFFIXES.iter().any(|s| lower.ends_with(s)) {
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
    timeout_ms: Option<u64>,
) -> AppResult<PingResponse> {
    let target = resolve_remote_url(pc_ip, "api/ping")?;
    let effective_timeout = Duration::from_millis(
        timeout_ms
            .unwrap_or(REMOTE_PING_TIMEOUT_SECS * 1000)
            .clamp(300, 15_000),
    );
    let resp = with_auth(client.get(target.clone()).timeout(effective_timeout), token)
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

pub async fn remote_get_discover_feed(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    country: Option<&str>,
    force_refresh: bool,
    playlist_page: Option<u32>,
    playlist_category: Option<&str>,
) -> AppResult<DiscoverFeed> {
    let mut target = resolve_remote_url(pc_ip, "api/discover")?;
    {
        let mut pairs = target.query_pairs_mut();
        if let Some(c) = country.map(str::trim).filter(|s| !s.is_empty()) {
            pairs.append_pair("country", c);
        }
        if force_refresh {
            pairs.append_pair("refresh", "1");
        }
        if let Some(page) = playlist_page {
            pairs.append_pair("playlist_page", &page.to_string());
        }
        if let Some(cat) = playlist_category.map(str::trim).filter(|s| !s.is_empty()) {
            pairs.append_pair("playlist_category", cat);
        }
    }

    let resp = with_auth(
        client
            .get(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS + 15)),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error obteniendo Descubrir desde la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<DiscoverFeed>()
        .await
        .map_err(|e| AppError::Network(format!("Respuesta de Descubrir remota no válida: {e}")))
}

pub async fn remote_get_discover_playlist(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    playlist_id: &str,
    title: Option<&str>,
    thumbnail: Option<&str>,
) -> AppResult<MediaMetadata> {
    let mut target = resolve_remote_url(pc_ip, "api/discover/playlist")?;
    {
        let mut pairs = target.query_pairs_mut();
        pairs.append_pair("id", playlist_id.trim());
        if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
            pairs.append_pair("title", t);
        }
        if let Some(th) = thumbnail.map(str::trim).filter(|s| !s.is_empty()) {
            pairs.append_pair("thumbnail", th);
        }
    }

    let resp = with_auth(
        client
            .get(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS)),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error obteniendo playlist remota: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<MediaMetadata>()
        .await
        .map_err(|e| AppError::Network(format!("Playlist remota no válida: {e}")))
}

pub async fn remote_update_discover_artists(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    action: &str,
    artist: &str,
) -> AppResult<ArtistPreferencesView> {
    let target = resolve_remote_url(pc_ip, "api/discover/artists")?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS))
            .json(&serde_json::json!({ "action": action, "artist": artist })),
        token,
    )
    .send()
    .await
    .map_err(|e| AppError::Network(format!("Error actualizando artistas en la PC: {e}")))?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    resp.json::<ArtistPreferencesView>()
        .await
        .map_err(|e| AppError::Network(format!("Respuesta de artistas remota no válida: {e}")))
}

pub async fn remote_update_discover_dismiss(
    client: &reqwest::Client,
    pc_ip: &str,
    token: Option<&str>,
    action: &str,
    item_id: &str,
) -> AppResult<Vec<String>> {
    let target = resolve_remote_url(pc_ip, "api/discover/dismiss")?;
    let resp = with_auth(
        client
            .post(target)
            .timeout(Duration::from_secs(REMOTE_REQUEST_TIMEOUT_SECS))
            .json(&serde_json::json!({ "action": action, "item_id": item_id })),
        token,
    )
    .send()
    .await
    .map_err(|e| {
        AppError::Network(format!(
            "Error actualizando elementos ocultos en la PC: {e}"
        ))
    })?;

    if !resp.status().is_success() {
        return Err(handle_error_response(resp).await);
    }

    #[derive(serde::Deserialize)]
    struct DismissResponse {
        dismissed_ids: Vec<String>,
    }

    resp.json::<DismissResponse>()
        .await
        .map(|r| r.dismissed_ids)
        .map_err(|e| {
            AppError::Network(format!(
                "Respuesta de elementos ocultos remota no válida: {e}"
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_remote_url_supports_expanded_https_suffixes_and_explicit_http() {
        for host in [
            "snap.ejemplo.com.ar",
            "music.mi-dominio.ar",
            "api.snap.dev",
            "node.home.xyz",
            "box.snap.io",
            "my.trycloudflare.com",
            "pc.tail.ts.net",
            "app.snap.me",
            "s.snap.co",
            "s.snap.tv",
            "s.snap.gg",
        ] {
            let url = resolve_remote_url(host, "api/ping").unwrap();
            assert_eq!(url.scheme(), "https", "expected https for {host}");
            assert_eq!(url.path(), "/api/ping");
        }

        let explicit_http =
            resolve_remote_url("http://snap.ejemplo.com.ar:8080", "api/ping").unwrap();
        assert_eq!(
            explicit_http.as_str(),
            "http://snap.ejemplo.com.ar:8080/api/ping"
        );

        let ipv4 = resolve_remote_url("192.168.1.50", "api/ping").unwrap();
        assert_eq!(ipv4.as_str(), "http://192.168.1.50:48792/api/ping");
    }
}
