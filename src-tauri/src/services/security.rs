use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

use crate::config::{
    ALLOWED_AUDIO_FORMATS, ALLOWED_COOKIES_BROWSERS, ALLOWED_DISCOVER_COUNTRIES,
    ALLOWED_PLAYLIST_CATEGORIES,
};
use crate::error::{AppError, AppResult};

/// Normalizes social/media URLs safely using `url::Url`.
/// Converts `music.youtube.com` host to `www.youtube.com` without mutating paths or queries.
pub fn normalize_social_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Ok(mut parsed) = Url::parse(trimmed) {
        if parsed
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case("music.youtube.com"))
        {
            let _ = parsed.set_host(Some("www.youtube.com"));
            return parsed.to_string();
        }
        return parsed.to_string();
    }
    trimmed.to_string()
}

/// Validates a user-supplied URL for yt-dlp / media processing (`http`/`https` only,
/// no leading `-`, no control characters).
pub fn validate_media_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("La URL está vacía".to_string()));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::SecurityViolation(
            "La URL no puede comenzar con '-'".to_string(),
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(AppError::SecurityViolation(
            "La URL contiene caracteres de control no permitidos".to_string(),
        ));
    }

    let parsed =
        Url::parse(trimmed).map_err(|e| AppError::InvalidInput(format!("URL no válida: {e}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::SecurityViolation(format!(
                "Esquema de URL no permitido: {other}"
            )));
        }
    }

    if parsed.host_str().is_none_or(|h| h.is_empty()) {
        return Err(AppError::InvalidInput(
            "La URL no contiene un host válido".to_string(),
        ));
    }

    Ok(parsed)
}

/// Validates a download target: accepts either a standard `http`/`https` media URL
/// or an internal YouTube Music search specifier (`ytmsearch1:<query>` / `ytsearch1:<query>`).
pub fn validate_download_target(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput("La URL está vacía".to_string()));
    }
    if trimmed.starts_with('-') {
        return Err(AppError::SecurityViolation(
            "La URL no puede comenzar con '-'".to_string(),
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(AppError::SecurityViolation(
            "La URL contiene caracteres de control no permitidos".to_string(),
        ));
    }

    for prefix in ["ytmsearch1:", "ytsearch1:"] {
        if let Some(query) = trimmed.strip_prefix(prefix) {
            let clean_query = query.trim();
            if clean_query.is_empty() {
                return Err(AppError::InvalidInput(
                    "La consulta de búsqueda de pista está vacía".to_string(),
                ));
            }
            if clean_query.len() > 300 {
                return Err(AppError::InvalidInput(
                    "La consulta de búsqueda excede el límite permitido".to_string(),
                ));
            }
            return Ok(format!("{prefix}{clean_query}"));
        }
    }

    Ok(validate_media_url(trimmed)?.to_string())
}

/// Checks whether an IP address is loopback, private, link-local, unspecified, multicast, or CGNAT.
pub fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_blocked_ipv4(v4),
        IpAddr::V6(v6) => is_blocked_ipv6(v6),
    }
}

fn is_blocked_ipv4(ip: Ipv4Addr) -> bool {
    let octets = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || octets[0] == 0
        // Shared address space / CGNAT (100.64.0.0/10)
        || (octets[0] == 100 && (64..=127).contains(&octets[1]))
}

fn is_blocked_ipv6(ip: Ipv6Addr) -> bool {
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_blocked_ipv4(mapped);
    }
    let segments = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        // Unique local addresses (fc00::/7)
        || (segments[0] & 0xfe00) == 0xfc00
        // Link-local unicast (fe80::/10)
        || (segments[0] & 0xffc0) == 0xfe80
}

/// Validates that a URL uses `http`/`https` and does not target localhost, loopback,
/// RFC1918 private ranges, link-local/IMDS, or unspecified addresses (SSRF protection).
pub fn validate_public_http_url(raw: &str) -> AppResult<Url> {
    let parsed = validate_media_url(raw)?;

    match parsed.host() {
        Some(Host::Domain(domain)) => {
            let lower = domain.trim_end_matches('.').to_ascii_lowercase();
            if lower == "localhost"
                || lower.ends_with(".localhost")
                || lower.ends_with(".local")
                || lower.ends_with(".internal")
            {
                return Err(AppError::SecurityViolation(
                    "No se permite acceder a hosts locales o internos".to_string(),
                ));
            }
        }
        Some(Host::Ipv4(v4)) => {
            if is_blocked_ipv4(v4) {
                return Err(AppError::SecurityViolation(
                    "No se permite acceder a direcciones IP privadas o locales".to_string(),
                ));
            }
        }
        Some(Host::Ipv6(v6)) => {
            if is_blocked_ipv6(v6) {
                return Err(AppError::SecurityViolation(
                    "No se permite acceder a direcciones IP privadas o locales".to_string(),
                ));
            }
        }
        None => {
            return Err(AppError::InvalidInput(
                "La URL no contiene un host válido".to_string(),
            ));
        }
    }

    Ok(parsed)
}

/// Resolves DNS for a public HTTP URL and verifies none of the resolved IPs are internal/private.
pub async fn resolve_and_validate_public_url(raw: &str) -> AppResult<Url> {
    let parsed = validate_public_http_url(raw)?;
    if let (Some(Host::Domain(domain)), Some(port)) =
        (parsed.host(), parsed.port_or_known_default())
    {
        let addrs = tokio::net::lookup_host((domain, port))
            .await
            .map_err(|e| AppError::Network(format!("No se pudo resolver el host: {e}")))?;
        let mut saw_any = false;
        for addr in addrs {
            saw_any = true;
            if is_blocked_ip(addr.ip()) {
                return Err(AppError::SecurityViolation(
                    "El dominio resuelve a una dirección IP privada o local".to_string(),
                ));
            }
        }
        if !saw_any {
            return Err(AppError::Network(
                "No se encontraron direcciones IP para el dominio".to_string(),
            ));
        }
    }
    Ok(parsed)
}

/// Returns true if the URL's host belongs to YouTube / YouTube Music / youtu.be.
pub fn is_youtube_host(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    lower == "youtu.be"
        || lower == "youtube.com"
        || lower.ends_with(".youtube.com")
        || lower == "youtube-nocookie.com"
        || lower.ends_with(".youtube-nocookie.com")
}

/// Returns true if the URL is a private YouTube playlist (`list=LM`, `LL`, or `WL`).
pub fn is_private_youtube_playlist(raw: &str) -> bool {
    if !is_youtube_host(raw) {
        return false;
    }
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    parsed
        .query_pairs()
        .any(|(k, v)| k == "list" && matches!(v.as_ref(), "LM" | "LL" | "WL"))
}

/// Returns true if the URL explicitly targets a playlist page or private YouTube list.
pub fn is_explicit_playlist_url(raw: &str) -> bool {
    if is_private_youtube_playlist(raw) {
        return true;
    }
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    let has_list = parsed
        .query_pairs()
        .any(|(k, v)| k == "list" && !v.is_empty());
    has_list && parsed.path().contains("/playlist")
}

/// Validates an audio format against the strict allowlist.
pub fn validate_audio_format(raw: &str) -> AppResult<String> {
    let candidate = raw.trim().to_ascii_lowercase();
    let effective = if candidate.is_empty() {
        "mp3".to_string()
    } else {
        candidate
    };
    if ALLOWED_AUDIO_FORMATS.contains(&effective.as_str()) {
        Ok(effective)
    } else {
        Err(AppError::InvalidInput(format!(
            "Formato de audio no permitido: {effective}"
        )))
    }
}

/// Sanitizes an arbitrary identifier or title into a safe single filename segment
/// free of path separators, traversal sequences, control chars, and Windows reserved names.
pub fn sanitize_filename_segment(raw: &str) -> String {
    let filtered: String = raw
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\0'
                )
            {
                '_'
            } else {
                c
            }
        })
        .collect();

    let collapsed = filtered.replace("..", "_");
    let trimmed = collapsed.trim().trim_matches(|c| c == '.' || c == ' ');
    let limited: String = trimmed.chars().take(120).collect();
    let final_trimmed = limited.trim_matches(|c| c == '.' || c == ' ');

    if final_trimmed.is_empty() || final_trimmed.chars().all(|c| c == '_') {
        return "file".to_string();
    }

    let upper = final_trimmed.to_ascii_uppercase();
    let base_upper = upper.split('.').next().unwrap_or(&upper);
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&base_upper) {
        format!("_{final_trimmed}")
    } else {
        final_trimmed.to_string()
    }
}

/// Validates a `yt-dlp --limit-rate` value (`^[0-9]{1,5}[KMGkmg]?$`).
/// Empty/whitespace returns `Ok(None)`. Rejects `0` or malformed values cleanly.
pub fn validate_rate_limit(raw: &str) -> AppResult<Option<String>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let bytes = trimmed.as_bytes();
    let last = *bytes.last().unwrap_or(&0);
    let (digits, suffix) = if matches!(last, b'K' | b'M' | b'G' | b'k' | b'm' | b'g') {
        (
            &trimmed[..trimmed.len() - 1],
            Some(last.to_ascii_uppercase() as char),
        )
    } else {
        (trimmed, None)
    };

    if digits.is_empty() || digits.len() > 5 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AppError::InvalidInput(
            "Límite de velocidad inválido. Usa formato como 500K, 5M o 100000.".to_string(),
        ));
    }

    let numeric: u32 = digits.parse().unwrap_or(0);
    if numeric == 0 {
        return Err(AppError::InvalidInput(
            "El límite de velocidad debe ser mayor a 0.".to_string(),
        ));
    }

    let normalized = match suffix {
        Some(s) => format!("{numeric}{s}"),
        None => numeric.to_string(),
    };
    Ok(Some(normalized))
}

/// Validates a Discover country code against the supported allowlist (`ar`, `us`, `es`, `mx`, `co`, `cl`, `br`, `gb`).
pub fn validate_discover_country(raw: &str) -> AppResult<String> {
    let lower = raw.trim().to_ascii_lowercase();
    if ALLOWED_DISCOVER_COUNTRIES.contains(&lower.as_str()) {
        Ok(lower)
    } else {
        Err(AppError::InvalidInput(format!(
            "País no soportado para Descubrir: {raw}"
        )))
    }
}

/// Validates a Discover playlist category against the strict allowlist
/// (`all`, `argentina`, `latino`, `rock`, `urbano`, `pop`, `electronica`, `chill`).
pub fn validate_playlist_category(raw: &str) -> AppResult<String> {
    let lower = raw.trim().to_ascii_lowercase();
    if ALLOWED_PLAYLIST_CATEGORIES.contains(&lower.as_str()) {
        Ok(lower)
    } else {
        Err(AppError::InvalidInput(format!(
            "Categoría de playlists no soportada: {raw}"
        )))
    }
}

/// Validates a Deezer numeric resource ID (strictly ASCII digits, 1..=24 chars).
pub fn validate_numeric_id(raw: &str, label: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 24 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(AppError::InvalidInput(format!(
            "Identificador de {label} no válido"
        )));
    }
    Ok(trimmed.to_string())
}

/// Validates an optional browser name for `yt-dlp --cookies-from-browser`.
/// - `""` or `"auto"` -> `Ok(None)` (default: auto-detect only for private playlists)
/// - `"none"` -> `Ok(Some("none"))` (explicitly disabled)
/// - allowlisted browser (`chrome`, `chromium`, `brave`, `firefox`, `edge`, `vivaldi`, `opera`) -> `Ok(Some(browser))`
pub fn validate_cookies_browser(raw: &str) -> AppResult<Option<String>> {
    if raw.chars().any(char::is_control) {
        return Err(AppError::InvalidInput(format!(
            "Navegador de cookies no soportado: {raw}"
        )));
    }
    let lower = raw.trim().to_ascii_lowercase();
    if lower.is_empty() || lower == "auto" {
        return Ok(None);
    }
    if lower == "none" {
        return Ok(Some("none".to_string()));
    }
    if ALLOWED_COOKIES_BROWSERS.contains(&lower.as_str()) {
        Ok(Some(lower))
    } else {
        Err(AppError::InvalidInput(format!(
            "Navegador de cookies no soportado: {raw}"
        )))
    }
}

/// Sanitizes an optional custom metadata field (`custom_artist`, `custom_title`, `custom_album`):
/// strips `\r`, `\n`, `\0` and control chars, trims whitespace, and enforces <= 180 chars.
pub fn sanitize_custom_metadata_field(raw: Option<&str>) -> Option<String> {
    let input = raw?;
    let cleaned: String = input
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0') && !c.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    let limited: String = trimmed.chars().take(180).collect();
    let final_trimmed = limited.trim();
    if final_trimmed.is_empty() {
        None
    } else {
        Some(final_trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_public_and_blocks_ssrf_urls() {
        assert!(validate_public_http_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_ok());
        assert!(validate_public_http_url("http://example.com/image.jpg").is_ok());

        assert!(validate_public_http_url("http://localhost:8080/secret").is_err());
        assert!(validate_public_http_url("http://127.0.0.1/api").is_err());
        assert!(validate_public_http_url("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(validate_public_http_url("http://10.0.0.5/internal").is_err());
        assert!(validate_public_http_url("http://192.168.1.1/router").is_err());
        assert!(validate_public_http_url("http://172.16.0.1/internal").is_err());
        assert!(validate_public_http_url("http://0.0.0.0/").is_err());
        assert!(validate_public_http_url("http://[::1]/").is_err());
        assert!(validate_public_http_url("http://[::ffff:127.0.0.1]/").is_err());
        assert!(validate_public_http_url("file:///etc/passwd").is_err());
        assert!(validate_public_http_url("--exec=id").is_err());
        assert!(validate_public_http_url("https://example.com/\nfoo").is_err());
    }

    #[test]
    fn sanitizes_filenames_and_blocks_traversal() {
        assert_eq!(
            sanitize_filename_segment("../../etc/passwd"),
            "____etc_passwd"
        );
        assert_eq!(sanitize_filename_segment("CON"), "_CON");
        assert_eq!(sanitize_filename_segment("track:1?.mp3"), "track_1_.mp3");
        assert_eq!(sanitize_filename_segment("..."), "file");
        assert_eq!(sanitize_filename_segment("  hello  "), "hello");
    }

    #[test]
    fn validates_audio_format_allowlist() {
        assert_eq!(validate_audio_format("").unwrap(), "mp3");
        assert_eq!(validate_audio_format("FLAC").unwrap(), "flac");
        assert_eq!(validate_audio_format("opus").unwrap(), "opus");
        assert!(validate_audio_format("--exec").is_err());
        assert!(validate_audio_format("mp3;rm -rf /").is_err());
    }

    #[test]
    fn youtube_host_and_private_playlist_detection() {
        assert!(is_youtube_host("https://www.youtube.com/watch?v=abc"));
        assert!(is_youtube_host(
            "https://music.youtube.com/playlist?list=WL"
        ));
        assert!(is_youtube_host("https://youtu.be/abc"));
        assert!(!is_youtube_host("https://evil-youtube.com/watch?v=abc"));
        assert!(is_private_youtube_playlist(
            "https://www.youtube.com/playlist?list=WL"
        ));
        assert!(is_private_youtube_playlist(
            "https://music.youtube.com/playlist?list=LM"
        ));
        assert!(!is_private_youtube_playlist(
            "https://example.com/playlist?list=WL"
        ));
        assert_eq!(
            normalize_social_url("https://music.youtube.com/watch?v=123&x=music.youtube.com"),
            "https://www.youtube.com/watch?v=123&x=music.youtube.com"
        );
    }

    #[test]
    fn validates_download_targets_including_ytmsearch1() {
        assert_eq!(
            validate_download_target("ytmsearch1:Daft Punk - Instant Crush").unwrap(),
            "ytmsearch1:Daft Punk - Instant Crush"
        );
        assert_eq!(
            validate_download_target("ytsearch1:Kavinsky - Nightcall").unwrap(),
            "ytsearch1:Kavinsky - Nightcall"
        );
        assert!(validate_download_target("ytmsearch1:   ").is_err());
        assert!(validate_download_target("ytmsearch1:bad\nquery").is_err());
        assert!(validate_download_target("file:///etc/passwd").is_err());
        assert!(validate_download_target("--exec").is_err());
    }

    #[test]
    fn validates_rate_limit_strictly() {
        assert_eq!(validate_rate_limit("").unwrap(), None);
        assert_eq!(validate_rate_limit("   ").unwrap(), None);
        assert_eq!(
            validate_rate_limit("500k").unwrap().as_deref(),
            Some("500K")
        );
        assert_eq!(validate_rate_limit("5M").unwrap().as_deref(), Some("5M"));
        assert_eq!(validate_rate_limit("2g").unwrap().as_deref(), Some("2G"));
        assert_eq!(
            validate_rate_limit("50000").unwrap().as_deref(),
            Some("50000")
        );

        assert!(validate_rate_limit("0").is_err());
        assert!(validate_rate_limit("0M").is_err());
        assert!(validate_rate_limit("5T").is_err());
        assert!(validate_rate_limit("123456M").is_err());
        assert!(validate_rate_limit("-5M").is_err());
        assert!(validate_rate_limit("5M;id").is_err());
        assert!(validate_rate_limit("abc").is_err());
    }

    #[test]
    fn sanitizes_custom_metadata_fields() {
        assert_eq!(
            sanitize_custom_metadata_field(Some("  Daft\r\nPunk\0  ")).as_deref(),
            Some("DaftPunk")
        );
        assert_eq!(sanitize_custom_metadata_field(Some("   \n\r\0  ")), None);
        assert_eq!(sanitize_custom_metadata_field(None), None);

        let long = "a".repeat(250);
        assert_eq!(
            sanitize_custom_metadata_field(Some(&long)).unwrap().len(),
            180
        );
    }

    #[test]
    fn validates_discover_country_and_numeric_id() {
        assert_eq!(validate_discover_country("AR").unwrap(), "ar");
        assert_eq!(validate_discover_country("us").unwrap(), "us");
        assert!(validate_discover_country("xx").is_err());
        assert!(validate_discover_country("../etc").is_err());

        assert_eq!(
            validate_numeric_id("3155776842", "playlist").unwrap(),
            "3155776842"
        );
        assert!(validate_numeric_id("abc123", "playlist").is_err());
        assert!(validate_numeric_id("123/../../etc", "playlist").is_err());
        assert!(validate_numeric_id("", "playlist").is_err());
    }

    #[test]
    fn validates_playlist_category_allowlist_and_blocks_traversal() {
        for cat in [
            "all",
            "ARGENTINA",
            " latino ",
            "Rock",
            "urbano",
            "pop",
            "electronica",
            "chill",
        ] {
            let normalized = validate_playlist_category(cat).unwrap();
            assert_eq!(normalized, cat.trim().to_ascii_lowercase());
        }

        for bad in [
            "",
            "../etc/passwd",
            "all/../../x",
            "rock;id",
            "metal",
            "all\0",
        ] {
            assert!(
                validate_playlist_category(bad).is_err(),
                "expected error for invalid category: {bad:?}"
            );
        }
    }

    #[test]
    fn validates_cookies_browser_allowlist_strictly() {
        assert_eq!(validate_cookies_browser("").unwrap(), None);
        assert_eq!(validate_cookies_browser("   ").unwrap(), None);
        assert_eq!(validate_cookies_browser("auto").unwrap(), None);
        assert_eq!(validate_cookies_browser("AUTO").unwrap(), None);
        assert_eq!(
            validate_cookies_browser("none").unwrap().as_deref(),
            Some("none")
        );
        assert_eq!(
            validate_cookies_browser(" NONE ").unwrap().as_deref(),
            Some("none")
        );

        for browser in [
            "chrome", "chromium", "brave", "firefox", "edge", "vivaldi", "opera",
        ] {
            assert_eq!(
                validate_cookies_browser(&browser.to_ascii_uppercase())
                    .unwrap()
                    .as_deref(),
                Some(browser)
            );
        }

        for bad in [
            "safari",
            "firefox:profile",
            "chrome;rm -rf /",
            "--exec=id",
            "../firefox",
            "brave\n",
            "ie",
        ] {
            assert!(
                validate_cookies_browser(bad).is_err(),
                "expected error for invalid cookies_browser: {bad:?}"
            );
        }
    }
}
