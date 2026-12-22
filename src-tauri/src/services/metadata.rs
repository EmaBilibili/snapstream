use std::time::Duration;

use scraper::{Html, Selector};

use crate::config::{MAX_OG_HTML_BYTES, OG_FETCH_TIMEOUT_SECS};
use crate::models::MediaMetadata;
use crate::services::security::{resolve_and_validate_public_url, validate_public_http_url};

/// Extracts OpenGraph metadata from a public HTTP/HTTPS page with SSRF guards,
/// a 10s timeout, and a 2 MB response size cap.
pub async fn extract_og_metadata(client: &reqwest::Client, url: &str) -> Option<MediaMetadata> {
    let safe_url = resolve_and_validate_public_url(url).await.ok()?;

    let mut resp = client
        .get(safe_url.as_str())
        .timeout(Duration::from_secs(OG_FETCH_TIMEOUT_SECS))
        .header(
            "User-Agent",
            format!(
                "SnapStream/{} (+https://github.com/EmaBilibili/snapstream)",
                env!("CARGO_PKG_VERSION")
            ),
        )
        .send()
        .await
        .ok()?;

    // Re-check final URL after any redirects against SSRF rules.
    validate_public_http_url(resp.url().as_str()).ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    if content_type.starts_with("image/") {
        let filename = resp
            .url()
            .path_segments()
            .and_then(|mut s| s.next_back())
            .filter(|s| !s.is_empty())
            .unwrap_or("Imagen")
            .to_string();
        return Some(MediaMetadata {
            title: filename,
            thumbnail: Some(resp.url().to_string()),
            duration: None,
            duration_string: None,
            uploader: None,
            extractor: Some("direct-image".to_string()),
            is_playlist: false,
            is_direct_image: true,
            entries: Vec::new(),
        });
    }

    if !content_type.is_empty() && !content_type.contains("html") && !content_type.contains("xml") {
        return None;
    }

    let mut buf = Vec::new();
    while let Ok(Some(chunk)) = resp.chunk().await {
        if buf.len() + chunk.len() > MAX_OG_HTML_BYTES {
            let remaining = MAX_OG_HTML_BYTES.saturating_sub(buf.len());
            buf.extend_from_slice(&chunk[..remaining]);
            break;
        }
        buf.extend_from_slice(&chunk);
    }

    let html = String::from_utf8_lossy(&buf);
    let document = Html::parse_document(&html);

    let title_sel = Selector::parse("meta[property='og:title']").ok()?;
    let img_sel = Selector::parse("meta[property='og:image']").ok()?;
    let video_sel = Selector::parse("meta[property='og:video']").ok()?;
    let site_sel = Selector::parse("meta[property='og:site_name']").ok()?;

    let title = document
        .select(&title_sel)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Recurso Multimedia")
        .to_string();

    let thumbnail = document
        .select(&img_sel)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty() && validate_public_http_url(s).is_ok())
        .map(ToString::to_string);

    let has_video = document.select(&video_sel).next().is_some();
    let uploader = document
        .select(&site_sel)
        .next()
        .and_then(|el| el.value().attr("content"))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    Some(MediaMetadata {
        title,
        thumbnail,
        duration: None,
        duration_string: None,
        uploader,
        extractor: Some("opengraph".to_string()),
        is_playlist: false,
        is_direct_image: !has_video,
        entries: Vec::new(),
    })
}
