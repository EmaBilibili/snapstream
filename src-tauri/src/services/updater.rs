use std::time::Duration;

use crate::config::{GITHUB_API_TIMEOUT_SECS, GITHUB_REPO};
use crate::error::{AppError, AppResult};
use crate::models::ReleaseInfo;

/// Parses a GitHub Releases API JSON payload into `ReleaseInfo` without fabricating URLs.
pub fn parse_release_json(json: &serde_json::Value) -> ReleaseInfo {
    let tag_name = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let name = json
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(&tag_name)
        .to_string();
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let body = json
        .get("body")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("https://github.com/{GITHUB_REPO}/releases"));

    let mut apk_url = None;
    let mut appimage_url = None;
    let mut deb_url = None;
    let mut rpm_url = None;
    let mut exe_url = None;
    let mut msi_url = None;

    if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
        for asset in assets {
            let (Some(asset_name), Some(download_url)) = (
                asset.get("name").and_then(|n| n.as_str()),
                asset.get("browser_download_url").and_then(|u| u.as_str()),
            ) else {
                continue;
            };
            let lower = asset_name.to_ascii_lowercase();
            if lower.ends_with(".apk") {
                apk_url = Some(download_url.to_string());
            } else if lower.ends_with(".appimage") {
                appimage_url = Some(download_url.to_string());
            } else if lower.ends_with(".deb") {
                deb_url = Some(download_url.to_string());
            } else if lower.ends_with(".rpm") {
                rpm_url = Some(download_url.to_string());
            } else if lower.ends_with(".exe") {
                exe_url = Some(download_url.to_string());
            } else if lower.ends_with(".msi") {
                msi_url = Some(download_url.to_string());
            }
        }
    }

    ReleaseInfo {
        tag_name,
        name,
        published_at,
        body,
        html_url,
        apk_url,
        appimage_url,
        deb_url,
        rpm_url,
        exe_url,
        msi_url,
    }
}

/// Extracts the release tag from a GitHub `/releases/tag/<tag>` redirect URL.
pub fn parse_tag_from_release_url(url: &str) -> Option<String> {
    let (_, after) = url.split_once("/releases/tag/")?;
    let trimmed = after
        .split(['?', '#'])
        .next()
        .unwrap_or(after)
        .trim_end_matches('/')
        .trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

async fn fetch_latest_release_via_web_fallback(client: &reqwest::Client) -> AppResult<ReleaseInfo> {
    let latest_url = format!("https://github.com/{GITHUB_REPO}/releases/latest");
    let res = client
        .get(&latest_url)
        .timeout(Duration::from_secs(GITHUB_API_TIMEOUT_SECS))
        .header(
            "User-Agent",
            format!("snapstream-app/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Error conectando con GitHub Releases: {e}")))?;

    if !res.status().is_success() {
        return Err(AppError::Network(format!(
            "GitHub Releases respondió con código {}",
            res.status()
        )));
    }

    let final_url = res.url().as_str().to_string();
    let tag_name = parse_tag_from_release_url(&final_url).ok_or_else(|| {
        AppError::Network("No se pudo determinar la última versión desde GitHub".to_string())
    })?;

    let candidate_apk =
        format!("https://github.com/{GITHUB_REPO}/releases/download/{tag_name}/SnapStream-arm64-v8a-release.apk");
    let apk_url = match client
        .head(&candidate_apk)
        .timeout(Duration::from_secs(8))
        .header(
            "User-Agent",
            format!("snapstream-app/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
    {
        Ok(head_res) if head_res.status().is_success() => Some(candidate_apk),
        _ => None,
    };

    Ok(ReleaseInfo {
        name: format!("SnapStream {tag_name}"),
        html_url: format!("https://github.com/{GITHUB_REPO}/releases/tag/{tag_name}"),
        tag_name,
        published_at: None,
        body: None,
        apk_url,
        appimage_url: None,
        deb_url: None,
        rpm_url: None,
        exe_url: None,
        msi_url: None,
    })
}

pub async fn fetch_latest_release(client: &reqwest::Client) -> AppResult<ReleaseInfo> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let res = client
        .get(&url)
        .timeout(Duration::from_secs(GITHUB_API_TIMEOUT_SECS))
        .header(
            "User-Agent",
            format!("snapstream-app/{}", env!("CARGO_PKG_VERSION")),
        )
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Error conectando con GitHub Releases: {e}")))?;

    let status = res.status();
    if status == reqwest::StatusCode::FORBIDDEN
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
    {
        return fetch_latest_release_via_web_fallback(client).await;
    }

    if !status.is_success() {
        return Err(AppError::Network(format!(
            "GitHub API respondió con código {status}"
        )));
    }

    let json: serde_json::Value = res
        .json()
        .await
        .map_err(|e| AppError::Network(format!("Error parseando respuesta de GitHub: {e}")))?;

    Ok(parse_release_json(&json))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_assets_without_fabricating_apk() {
        let json = serde_json::json!({
            "tag_name": "v0.2.0",
            "name": "SnapStream 0.2.0",
            "published_at": "2026-01-01T00:00:00Z",
            "body": "Release notes",
            "html_url": "https://github.com/EmaBilibili/snapstream/releases/tag/v0.2.0",
            "assets": [
                { "name": "SnapStream.AppImage", "browser_download_url": "https://example.com/a.AppImage" },
                { "name": "SnapStream.deb", "browser_download_url": "https://example.com/a.deb" },
                { "name": "SnapStream.rpm", "browser_download_url": "https://example.com/a.rpm" },
                { "name": "SnapStream-setup.exe", "browser_download_url": "https://example.com/a.exe" },
                { "name": "SnapStream.msi", "browser_download_url": "https://example.com/a.msi" }
            ]
        });

        let info = parse_release_json(&json);
        assert_eq!(info.tag_name, "v0.2.0");
        assert!(info.apk_url.is_none());
        assert_eq!(
            info.appimage_url.as_deref(),
            Some("https://example.com/a.AppImage")
        );
        assert_eq!(info.deb_url.as_deref(), Some("https://example.com/a.deb"));
        assert_eq!(info.rpm_url.as_deref(), Some("https://example.com/a.rpm"));
        assert_eq!(info.exe_url.as_deref(), Some("https://example.com/a.exe"));
        assert_eq!(info.msi_url.as_deref(), Some("https://example.com/a.msi"));
    }

    #[test]
    fn parses_tag_from_github_release_redirect_url() {
        assert_eq!(
            parse_tag_from_release_url(
                "https://github.com/EmaBilibili/snapstream/releases/tag/v0.6.3"
            )
            .as_deref(),
            Some("v0.6.3")
        );
        assert_eq!(
            parse_tag_from_release_url(
                "https://github.com/EmaBilibili/snapstream/releases/tag/v0.6.4/"
            )
            .as_deref(),
            Some("v0.6.4")
        );
        assert_eq!(
            parse_tag_from_release_url(
                "https://github.com/EmaBilibili/snapstream/releases/tag/v1.0.0?foo=bar#top"
            )
            .as_deref(),
            Some("v1.0.0")
        );
        assert!(parse_tag_from_release_url(
            "https://github.com/EmaBilibili/snapstream/releases/latest"
        )
        .is_none());
        assert!(parse_tag_from_release_url(
            "https://github.com/EmaBilibili/snapstream/releases/tag/"
        )
        .is_none());
    }
}
