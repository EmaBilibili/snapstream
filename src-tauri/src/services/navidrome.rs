use std::sync::atomic::Ordering;
use std::time::Duration;

use md5::{Digest, Md5};
use url::Url;

use crate::config::{NAVIDROME_SCAN_DEBOUNCE_SECS, NAVIDROME_SCAN_TIMEOUT_SECS};
use crate::error::{AppError, AppResult};
use crate::models::NavidromeScanResult;
use crate::state::AppState;

const SUBSONIC_API_VERSION: &str = "1.16.1";
const SUBSONIC_CLIENT_NAME: &str = "SnapStream";

/// Validates a Navidrome base URL (must be http:// or https:// with a host).
pub fn validate_navidrome_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            "La URL de Navidrome está vacía".to_string(),
        ));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|e| AppError::InvalidInput(format!("URL de Navidrome no válida: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::InvalidInput(
            "La URL de Navidrome debe comenzar con http:// o https://".to_string(),
        ));
    }
    if parsed.host_str().is_none() {
        return Err(AppError::InvalidInput(
            "La URL de Navidrome no contiene un host válido".to_string(),
        ));
    }
    Ok(parsed)
}

/// Builds a Subsonic `startScan.view` URL using salted MD5 token authentication.
pub fn build_start_scan_url(
    base_url: &str,
    user: &str,
    password: &str,
    salt: &str,
) -> AppResult<Url> {
    let base = validate_navidrome_url(base_url)?;
    let trimmed_user = user.trim();
    if trimmed_user.is_empty() {
        return Err(AppError::InvalidInput(
            "El usuario de Navidrome está vacío".to_string(),
        ));
    }
    if password.is_empty() {
        return Err(AppError::InvalidInput(
            "La contraseña de Navidrome está vacía".to_string(),
        ));
    }
    if salt.is_empty() {
        return Err(AppError::InvalidInput(
            "El salt de autenticación está vacío".to_string(),
        ));
    }

    let token_input = format!("{password}{salt}");
    let digest = Md5::digest(token_input.as_bytes());
    let token_hex = format!("{digest:x}");

    let endpoint = format!(
        "{}/rest/startScan.view",
        base.as_str().trim_end_matches('/')
    );
    let mut url = Url::parse(&endpoint)
        .map_err(|e| AppError::InvalidInput(format!("Endpoint de Navidrome no válido: {e}")))?;
    url.query_pairs_mut()
        .append_pair("u", trimmed_user)
        .append_pair("t", &token_hex)
        .append_pair("s", salt)
        .append_pair("v", SUBSONIC_API_VERSION)
        .append_pair("c", SUBSONIC_CLIENT_NAME)
        .append_pair("f", "json");

    Ok(url)
}

/// Triggers an immediate library scan on the configured Navidrome instance.
pub async fn trigger_scan(state: &AppState) -> AppResult<NavidromeScanResult> {
    let Some((base_url, user, password)) = state.effective_navidrome_credentials() else {
        return Ok(NavidromeScanResult {
            ok: false,
            message: "Navidrome no está configurado".to_string(),
        });
    };

    let salt_full = uuid::Uuid::new_v4().simple().to_string();
    let salt = &salt_full[..12];
    let target = build_start_scan_url(&base_url, &user, &password, salt)?;

    let resp = state
        .http_client
        .get(target)
        .timeout(Duration::from_secs(NAVIDROME_SCAN_TIMEOUT_SECS))
        .send()
        .await?;

    let status = resp.status();
    if !status.is_success() {
        return Ok(NavidromeScanResult {
            ok: false,
            message: format!("Navidrome respondió con HTTP {status}"),
        });
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| AppError::Network(format!("Respuesta no válida de Navidrome: {e}")))?;

    let subsonic = &body["subsonic-response"];
    if subsonic["status"].as_str() == Some("ok") {
        let count = subsonic["scanStatus"]["count"].as_u64();
        let message = match count {
            Some(c) => format!("Escaneo de Navidrome iniciado ({c} pistas indexadas)"),
            None => "Escaneo de Navidrome iniciado correctamente".to_string(),
        };
        Ok(NavidromeScanResult { ok: true, message })
    } else {
        let err_msg = subsonic["error"]["message"]
            .as_str()
            .unwrap_or("Error desconocido de la API Subsonic");
        Ok(NavidromeScanResult {
            ok: false,
            message: format!("Navidrome rechazó el escaneo: {err_msg}"),
        })
    }
}

/// Schedules a 2-second debounced Navidrome scan so playlist batches trigger a single scan.
pub fn schedule_debounced_scan(state: AppState) {
    let seq = state.navidrome_scan_seq.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(NAVIDROME_SCAN_DEBOUNCE_SECS)).await;
        if state.navidrome_scan_seq.load(Ordering::SeqCst) != seq {
            return;
        }
        if !state.is_navidrome_configured() {
            return;
        }
        let _ = trigger_scan(&state).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_start_scan_url_uses_salted_md5_and_subsonic_params() {
        // md5("secretpass" + "abc123") = md5("secretpassabc123")
        let expected_token = format!("{:x}", Md5::digest(b"secretpassabc123"));
        let url = build_start_scan_url("http://127.0.0.1:4533/", "admin", "secretpass", "abc123")
            .unwrap();

        assert_eq!(url.scheme(), "http");
        assert_eq!(url.host_str(), Some("127.0.0.1"));
        assert_eq!(url.port(), Some(4533));
        assert_eq!(url.path(), "/rest/startScan.view");

        let params: std::collections::HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        assert_eq!(params.get("u").map(String::as_str), Some("admin"));
        assert_eq!(
            params.get("t").map(String::as_str),
            Some(expected_token.as_str())
        );
        assert_eq!(params.get("s").map(String::as_str), Some("abc123"));
        assert_eq!(params.get("v").map(String::as_str), Some("1.16.1"));
        assert_eq!(params.get("c").map(String::as_str), Some("SnapStream"));
        assert_eq!(params.get("f").map(String::as_str), Some("json"));
    }

    #[test]
    fn build_start_scan_url_preserves_subpath_and_rejects_bad_schemes() {
        let url =
            build_start_scan_url("https://music.example.com/navidrome/", "u", "p", "s").unwrap();
        assert_eq!(url.path(), "/navidrome/rest/startScan.view");

        assert!(build_start_scan_url("ftp://127.0.0.1:4533", "u", "p", "s").is_err());
        assert!(build_start_scan_url("file:///etc/passwd", "u", "p", "s").is_err());
        assert!(build_start_scan_url("not-a-url", "u", "p", "s").is_err());
        assert!(build_start_scan_url("http://127.0.0.1:4533", "", "p", "s").is_err());
    }
}
