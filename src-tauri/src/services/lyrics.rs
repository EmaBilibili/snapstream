use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::sync::Mutex;
use url::Url;

use crate::config::{LRCLIB_MIN_SPACING_MS, LRCLIB_TIMEOUT_SECS};

const LRCLIB_GET_URL: &str = "https://lrclib.net/api/get";
const LRCLIB_SEARCH_URL: &str = "https://lrclib.net/api/search";
const DURATION_MATCH_TOLERANCE_SECS: f64 = 5.0;

static LAST_LRCLIB_CALL: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

#[derive(Debug, Clone, Deserialize)]
pub struct LrclibRecord {
    #[serde(rename = "trackName", default)]
    pub track_name: Option<String>,
    #[serde(rename = "artistName", default)]
    pub artist_name: Option<String>,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub instrumental: Option<bool>,
    #[serde(rename = "syncedLyrics", default)]
    pub synced_lyrics: Option<String>,
    #[serde(rename = "plainLyrics", default)]
    pub plain_lyrics: Option<String>,
}

fn lrclib_user_agent() -> String {
    format!(
        "SnapStream/{} (https://github.com/EmaBilibili/snapstream)",
        env!("CARGO_PKG_VERSION")
    )
}

async fn wait_for_rate_slot() {
    let mutex = LAST_LRCLIB_CALL.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().await;
    let min_gap = Duration::from_millis(LRCLIB_MIN_SPACING_MS);
    if let Some(last) = *guard {
        let elapsed = last.elapsed();
        if elapsed < min_gap {
            tokio::time::sleep(min_gap - elapsed).await;
        }
    }
    *guard = Some(Instant::now());
}

/// Derives the sibling `.lrc` path next to a downloaded audio file (`<stem>.lrc`).
pub fn lrc_path_for_audio(audio_path: &Path) -> Option<PathBuf> {
    let stem = audio_path.file_stem()?.to_str()?;
    if stem.trim().is_empty() {
        return None;
    }
    Some(audio_path.with_extension("lrc"))
}

/// Strips parenthetical/bracketed video/audio noise tags and trailing ` - Topic` from metadata
/// before querying LRCLIB.
pub fn normalize_lyrics_segment(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let mut stripped = String::with_capacity(trimmed.len());
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    for ch in trimmed.chars() {
        match ch {
            '(' => {
                paren_depth += 1;
                continue;
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                continue;
            }
            '[' => {
                bracket_depth += 1;
                continue;
            }
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                continue;
            }
            _ => {}
        }
        if paren_depth == 0 && bracket_depth == 0 {
            stripped.push(ch);
        }
    }

    let cleaned = stripped.split_whitespace().collect::<Vec<_>>().join(" ");

    strip_topic_suffix(&cleaned)
}

fn strip_topic_suffix(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    for suffix in [" - topic", " – topic", " — topic"] {
        if lower.ends_with(suffix) {
            let cut = s.len().saturating_sub(suffix.len());
            if s.is_char_boundary(cut) {
                return s[..cut].trim().to_string();
            }
        }
    }
    s.trim().to_string()
}

/// Splits a `"Artist - Title"` string into `(artist, title)` normalized for LRCLIB queries.
pub fn split_artist_title(raw: &str) -> Option<(String, String)> {
    for sep in [" - ", " – ", " — "] {
        if let Some((left, right)) = raw.split_once(sep) {
            let artist = normalize_lyrics_segment(left);
            let title = normalize_lyrics_segment(right);
            if !artist.is_empty() && !title.is_empty() {
                return Some((artist, title));
            }
        }
    }
    None
}

/// Extracts `(artist, title)` from explicit overrides, audio filename stem, or fallback title.
pub fn resolve_artist_title(
    audio_path: &Path,
    artist_hint: Option<&str>,
    title_hint: Option<&str>,
) -> Option<(String, String)> {
    let clean_artist_hint = artist_hint
        .map(normalize_lyrics_segment)
        .filter(|s| !s.is_empty());
    let clean_title_hint = title_hint
        .map(normalize_lyrics_segment)
        .filter(|s| !s.is_empty());

    if let (Some(a), Some(t)) = (clean_artist_hint.clone(), clean_title_hint.clone()) {
        return Some((a, t));
    }

    if let Some(stem) = audio_path.file_stem().and_then(|s| s.to_str()) {
        if let Some((a, t)) = split_artist_title(stem) {
            return Some((clean_artist_hint.unwrap_or(a), t));
        }
    }

    if let Some(raw_title) = title_hint {
        if let Some((a, t)) = split_artist_title(raw_title) {
            return Some((clean_artist_hint.unwrap_or(a), t));
        }
    }

    let fallback_title = clean_title_hint.or_else(|| {
        audio_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(normalize_lyrics_segment)
            .filter(|s| !s.is_empty())
    })?;

    Some((clean_artist_hint.unwrap_or_default(), fallback_title))
}

/// Selects synced lyrics when present, falling back to plain lyrics.
/// Returns `None` for instrumental tracks or empty lyric fields.
pub fn pick_best_lyrics(record: &LrclibRecord) -> Option<String> {
    if record.instrumental == Some(true) {
        return None;
    }
    if let Some(synced) = record
        .synced_lyrics
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(synced.to_string());
    }
    record
        .plain_lyrics
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

/// Picks the best lyrics match from a `/api/search` result list, preferring candidates
/// within ±5 seconds of `target_duration` and preferring synced over plain lyrics.
pub fn select_best_search_match(
    records: &[LrclibRecord],
    target_duration: Option<f64>,
) -> Option<String> {
    let mut best_score: Option<(u8, i64)> = None;
    let mut best_text: Option<String> = None;

    for record in records {
        let Some(text) = pick_best_lyrics(record) else {
            continue;
        };
        let is_synced = record
            .synced_lyrics
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

        let (duration_bucket, duration_delta_ms) = match (target_duration, record.duration) {
            (Some(target), Some(actual)) if target.is_finite() && actual.is_finite() => {
                let diff = (target - actual).abs();
                let bucket = if diff <= DURATION_MATCH_TOLERANCE_SECS {
                    0u8
                } else {
                    1u8
                };
                (bucket, (diff * 1000.0).round() as i64)
            }
            _ => (1u8, i64::MAX / 2),
        };

        // Lower tuple is better:
        // tier 0: within ±5s AND synced
        // tier 1: within ±5s AND plain
        // tier 2: outside ±5s (or unknown duration) AND synced
        // tier 3: outside ±5s (or unknown duration) AND plain
        let tier = duration_bucket * 2 + u8::from(!is_synced);
        let score = (tier, duration_delta_ms);

        if best_score.is_none_or(|cur| score < cur) {
            best_score = Some(score);
            best_text = Some(text);
        }
    }

    best_text
}

/// Queries LRCLIB and saves `<audio_stem>.lrc` next to `audio_path` if it does not already exist.
/// Strictly non-fatal: logs warnings to stderr and returns `false` on any network/parse/IO issue.
pub async fn fetch_and_save_lrc(
    client: &reqwest::Client,
    audio_path: &Path,
    artist_hint: Option<&str>,
    title_hint: Option<&str>,
    duration_secs: Option<f64>,
) -> bool {
    let Some(lrc_path) = lrc_path_for_audio(audio_path) else {
        return false;
    };

    if lrc_path.exists() {
        return false;
    }

    let Some((artist, title)) = resolve_artist_title(audio_path, artist_hint, title_hint) else {
        return false;
    };

    if title.is_empty() {
        return false;
    }

    let lyrics = match query_lrclib(client, &artist, &title, duration_secs).await {
        Some(text) => text,
        None => return false,
    };

    if lrc_path.exists() {
        return false;
    }

    match tokio::fs::write(&lrc_path, lyrics.as_bytes()).await {
        Ok(()) => true,
        Err(e) => {
            eprintln!(
                "[SnapStream Lyrics] No se pudo guardar {}: {e}",
                lrc_path.display()
            );
            false
        }
    }
}

async fn query_lrclib(
    client: &reqwest::Client,
    artist: &str,
    title: &str,
    duration_secs: Option<f64>,
) -> Option<String> {
    let ua = lrclib_user_agent();
    let timeout = Duration::from_secs(LRCLIB_TIMEOUT_SECS);

    // 1. Exact lookup via /api/get when both artist and title are available.
    if !artist.is_empty() {
        if let Ok(mut url) = Url::parse(LRCLIB_GET_URL) {
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("artist_name", artist);
                pairs.append_pair("track_name", title);
                if let Some(d) = duration_secs.filter(|d| d.is_finite() && *d > 0.0) {
                    pairs.append_pair("duration", &d.round().to_string());
                }
            }

            wait_for_rate_slot().await;
            match client
                .get(url)
                .header(reqwest::header::USER_AGENT, &ua)
                .timeout(timeout)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(record) = resp.json::<LrclibRecord>().await {
                        if let Some(found) = pick_best_lyrics(&record) {
                            return Some(found);
                        }
                    }
                }
                Ok(_) => {}
                Err(e) => {
                    eprintln!(
                        "[SnapStream Lyrics] Error en /api/get para '{artist} - {title}': {e}"
                    );
                }
            }
        }
    }

    // 2. Fallback to /api/search?q=...
    let query = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{artist} {title}")
    };

    let Ok(mut search_url) = Url::parse(LRCLIB_SEARCH_URL) else {
        return None;
    };
    search_url.query_pairs_mut().append_pair("q", &query);

    wait_for_rate_slot().await;
    match client
        .get(search_url)
        .header(reqwest::header::USER_AGENT, &ua)
        .timeout(timeout)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(records) = resp.json::<Vec<LrclibRecord>>().await {
                return select_best_search_match(&records, duration_secs);
            }
        }
        Ok(_) => {}
        Err(e) => {
            eprintln!("[SnapStream Lyrics] Error en /api/search para '{query}': {e}");
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_lrc_path_next_to_audio_file() {
        assert_eq!(
            lrc_path_for_audio(Path::new("/music/Daft Punk - Instant Crush.opus")),
            Some(PathBuf::from("/music/Daft Punk - Instant Crush.lrc"))
        );
        assert_eq!(
            lrc_path_for_audio(Path::new("C:\\Music\\Track.mp3")),
            Some(PathBuf::from("C:\\Music\\Track.lrc"))
        );
        assert_eq!(lrc_path_for_audio(Path::new("")), None);
    }

    #[test]
    fn normalizes_metadata_and_splits_artist_title() {
        assert_eq!(normalize_lyrics_segment("Daft Punk - Topic"), "Daft Punk");
        assert_eq!(
            normalize_lyrics_segment("Instant Crush (Official Video) [Lyrics]"),
            "Instant Crush"
        );
        assert_eq!(
            resolve_artist_title(
                Path::new("/music/Daft Punk - Instant Crush (Official Audio).opus"),
                None,
                None
            ),
            Some(("Daft Punk".to_string(), "Instant Crush".to_string()))
        );
    }

    #[test]
    fn parses_lrclib_json_and_prefers_synced_within_duration_tolerance() {
        let raw = r#"[
            {
                "trackName": "Instant Crush",
                "artistName": "Daft Punk",
                "duration": 250.0,
                "instrumental": false,
                "syncedLyrics": "[00:10.00] Wrong duration synced",
                "plainLyrics": "Wrong duration plain"
            },
            {
                "trackName": "Instant Crush",
                "artistName": "Daft Punk",
                "duration": 337.0,
                "instrumental": false,
                "syncedLyrics": null,
                "plainLyrics": "Exact duration plain"
            },
            {
                "trackName": "Instant Crush",
                "artistName": "Daft Punk",
                "duration": 339.0,
                "instrumental": false,
                "syncedLyrics": "[00:15.20] I didn't want to be the one to forget",
                "plainLyrics": "I didn't want to be the one to forget"
            },
            {
                "trackName": "Instant Crush",
                "artistName": "Daft Punk",
                "duration": 337.0,
                "instrumental": true,
                "syncedLyrics": "[00:00.00] Instrumental",
                "plainLyrics": ""
            }
        ]"#;

        let records: Vec<LrclibRecord> = serde_json::from_str(raw).unwrap();
        assert!(pick_best_lyrics(&records[3]).is_none());
        assert_eq!(
            select_best_search_match(&records, Some(337.0)).as_deref(),
            Some("[00:15.20] I didn't want to be the one to forget")
        );

        // Falls back to plainLyrics when syncedLyrics is absent
        let plain_only = vec![records[1].clone()];
        assert_eq!(
            select_best_search_match(&plain_only, Some(337.0)).as_deref(),
            Some("Exact duration plain")
        );
    }
}
