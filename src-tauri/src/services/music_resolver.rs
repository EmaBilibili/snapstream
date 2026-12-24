use std::time::Duration;

use scraper::{Html, Selector};
use url::Url;

use crate::config::{MAX_OG_HTML_BYTES, MUSIC_RESOLVER_TIMEOUT_SECS};
use crate::error::{AppError, AppResult};
use crate::models::{MediaMetadata, PlaylistEntry};
use crate::services::ytdlp::format_duration_string;

const MAX_RESOLVED_TRACKS: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MusicPlatformTarget {
    SpotifyTrack(String),
    SpotifyAlbum(String),
    SpotifyPlaylist(String),
    AppleMusicTrack(String),
    AppleMusicAlbum(String),
    AppleMusicPlaylist { id: String, raw_url: String },
    DeezerAlbum(String),
    DeezerPlaylist(String),
}

#[derive(Debug, Clone)]
pub struct ResolvedSingleTrack {
    pub search_url: String,
    pub artist: Option<String>,
    pub title: String,
    pub duration_secs: Option<f64>,
}

fn resolver_user_agent() -> String {
    format!(
        "SnapStream/{} (+https://github.com/EmaBilibili/snapstream)",
        env!("CARGO_PKG_VERSION")
    )
}

/// Builds the canonical `ytmsearch1:<artist> - <title>` search target for a resolved track.
pub fn build_ytm_search_url(artist: Option<&str>, title: &str) -> String {
    let clean_title = title.trim();
    match artist.map(str::trim).filter(|a| !a.is_empty()) {
        Some(a) => format!("ytmsearch1:{a} - {clean_title}"),
        None => format!("ytmsearch1:{clean_title}"),
    }
}

/// Detects Spotify (`open.spotify.com`) and Apple Music (`music.apple.com`) URLs.
pub fn parse_music_url(raw_url: &str) -> Option<MusicPlatformTarget> {
    let parsed = Url::parse(raw_url.trim()).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();

    if host == "open.spotify.com" {
        let mut segments: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();

        // Strip optional locale prefix `/intl-es/`, `/intl-pt/`, etc.
        if segments
            .first()
            .is_some_and(|s| s.to_ascii_lowercase().starts_with("intl-"))
        {
            segments.remove(0);
        }
        // Strip optional `/embed/` prefix
        if segments
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case("embed"))
        {
            segments.remove(0);
        }

        if segments.len() >= 2 {
            let kind = segments[0].to_ascii_lowercase();
            let id = segments[1].trim();
            if is_valid_spotify_id(id) {
                return match kind.as_str() {
                    "track" => Some(MusicPlatformTarget::SpotifyTrack(id.to_string())),
                    "album" => Some(MusicPlatformTarget::SpotifyAlbum(id.to_string())),
                    "playlist" => Some(MusicPlatformTarget::SpotifyPlaylist(id.to_string())),
                    _ => None,
                };
            }
        }
        return None;
    }

    if host == "music.apple.com" || host == "itunes.apple.com" {
        let segments: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();

        // Check `?i=<trackId>` override first (Apple Music single track inside an album URL)
        let query_track_id = parsed
            .query_pairs()
            .find(|(k, _)| k == "i")
            .map(|(_, v)| v.trim().to_string())
            .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()));

        if let Some(track_id) = query_track_id {
            return Some(MusicPlatformTarget::AppleMusicTrack(track_id));
        }

        // Typical path: /<country>/<kind>/<slug>/<id> or /<country>/<kind>/<id>
        for (idx, seg) in segments.iter().enumerate() {
            let kind = seg.to_ascii_lowercase();
            if matches!(kind.as_str(), "song" | "album" | "playlist") {
                let id_seg = segments.last().copied()?;
                if idx == segments.len() - 1 {
                    return None;
                }
                let clean_id = id_seg.strip_prefix("id").unwrap_or(id_seg);
                match kind.as_str() {
                    "song"
                        if !clean_id.is_empty() && clean_id.chars().all(|c| c.is_ascii_digit()) =>
                    {
                        return Some(MusicPlatformTarget::AppleMusicTrack(clean_id.to_string()));
                    }
                    "album"
                        if !clean_id.is_empty() && clean_id.chars().all(|c| c.is_ascii_digit()) =>
                    {
                        return Some(MusicPlatformTarget::AppleMusicAlbum(clean_id.to_string()));
                    }
                    "playlist" if !id_seg.is_empty() => {
                        return Some(MusicPlatformTarget::AppleMusicPlaylist {
                            id: id_seg.to_string(),
                            raw_url: parsed.to_string(),
                        });
                    }
                    _ => return None,
                }
            }
        }
    }

    if host == "www.deezer.com" || host == "deezer.com" {
        let segments: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
        for (idx, seg) in segments.iter().enumerate() {
            let kind = seg.to_ascii_lowercase();
            if matches!(kind.as_str(), "album" | "playlist") {
                if let Some(id_seg) = segments.get(idx + 1) {
                    let clean_id = id_seg.trim();
                    if !clean_id.is_empty()
                        && clean_id.len() <= 24
                        && clean_id.bytes().all(|b| b.is_ascii_digit())
                    {
                        return match kind.as_str() {
                            "album" => Some(MusicPlatformTarget::DeezerAlbum(clean_id.to_string())),
                            "playlist" => {
                                Some(MusicPlatformTarget::DeezerPlaylist(clean_id.to_string()))
                            }
                            _ => None,
                        };
                    }
                }
            }
        }
    }

    None
}

fn is_valid_spotify_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric())
}

fn clean_whitespace(raw: &str) -> String {
    raw.replace('\u{00a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn upgrade_apple_artwork(url: &str) -> String {
    url.replace("100x100bb", "600x600bb")
        .replace("100x100-", "600x600-")
}

/// Parses Spotify's embed HTML (`<script id="__NEXT_DATA__">`) into `MediaMetadata`.
pub fn parse_spotify_embed_html(html: &str, is_track: bool) -> AppResult<MediaMetadata> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("script#__NEXT_DATA__")
        .map_err(|_| AppError::Internal("Selector __NEXT_DATA__ inválido".to_string()))?;

    let json_text = doc
        .select(&sel)
        .next()
        .map(|el| el.text().collect::<String>())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            AppError::Process("No se encontraron metadatos __NEXT_DATA__ en Spotify".to_string())
        })?;

    let root: serde_json::Value = serde_json::from_str(&json_text)
        .map_err(|e| AppError::Process(format!("Error parseando __NEXT_DATA__ de Spotify: {e}")))?;

    let entity = &root["props"]["pageProps"]["state"]["data"]["entity"];
    if entity.is_null() {
        return Err(AppError::Process(
            "Respuesta de Spotify sin datos de entidad".to_string(),
        ));
    }

    let title = entity["name"]
        .as_str()
        .or_else(|| entity["title"].as_str())
        .map(clean_whitespace)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Pista de Spotify".to_string());

    let artists = extract_spotify_artists(entity);
    let thumbnail = extract_spotify_cover(entity);

    if is_track {
        let duration = entity["duration"].as_f64().map(|ms| ms / 1000.0);
        let duration_string = format_duration_string(duration);

        return Ok(MediaMetadata {
            title,
            thumbnail,
            duration,
            duration_string,
            uploader: artists,
            extractor: Some("Spotify".to_string()),
            is_playlist: false,
            is_direct_image: false,
            entries: Vec::new(),
        });
    }

    let mut entries = Vec::new();
    if let Some(track_list) = entity["trackList"].as_array() {
        for (idx, item) in track_list.iter().take(MAX_RESOLVED_TRACKS).enumerate() {
            let track_title = item["title"]
                .as_str()
                .or_else(|| item["name"].as_str())
                .map(clean_whitespace)
                .filter(|s| !s.is_empty());
            let Some(track_title) = track_title else {
                continue;
            };

            let track_artist = item["subtitle"]
                .as_str()
                .map(clean_whitespace)
                .filter(|s| !s.is_empty())
                .or_else(|| extract_spotify_artists(item))
                .or_else(|| artists.clone());

            let duration = item["duration"].as_f64().map(|ms| ms / 1000.0);
            let duration_string = format_duration_string(duration);
            let id = item["uid"]
                .as_str()
                .or_else(|| item["uri"].as_str())
                .map(ToString::to_string)
                .or_else(|| Some(format!("sp_{idx}")));

            entries.push(PlaylistEntry {
                id,
                url: build_ytm_search_url(track_artist.as_deref(), &track_title),
                title: track_title,
                duration,
                duration_string,
                uploader: track_artist,
                thumbnail: thumbnail.clone(),
            });
        }
    }

    Ok(MediaMetadata {
        title,
        thumbnail,
        duration: None,
        duration_string: None,
        uploader: artists,
        extractor: Some("Spotify".to_string()),
        is_playlist: true,
        is_direct_image: false,
        entries,
    })
}

fn extract_spotify_artists(entity: &serde_json::Value) -> Option<String> {
    if let Some(arr) = entity["artists"].as_array() {
        let names: Vec<String> = arr
            .iter()
            .filter_map(|a| a["name"].as_str().map(clean_whitespace))
            .filter(|s| !s.is_empty())
            .collect();
        if !names.is_empty() {
            return Some(names.join(", "));
        }
    }

    entity["subtitle"]
        .as_str()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty())
}

fn extract_spotify_cover(entity: &serde_json::Value) -> Option<String> {
    if let Some(sources) = entity["coverArt"]["sources"].as_array() {
        if let Some(best) = sources
            .iter()
            .filter_map(|s| {
                let url = s["url"].as_str()?;
                let width = s["width"].as_u64().unwrap_or(0);
                Some((width, url))
            })
            .max_by_key(|(w, _)| *w)
        {
            return Some(best.1.to_string());
        }
    }

    if let Some(images) = entity["visualIdentity"]["image"].as_array() {
        if let Some(best) = images
            .iter()
            .filter_map(|img| {
                let url = img["url"].as_str()?;
                let height = img["maxHeight"].as_u64().unwrap_or(0);
                Some((height, url))
            })
            .max_by_key(|(h, _)| *h)
        {
            return Some(best.1.to_string());
        }
    }

    None
}

/// Parses an iTunes Lookup API JSON response (`https://itunes.apple.com/lookup?id=...&entity=song`).
pub fn parse_apple_itunes_lookup(
    body: &str,
    expect_single_track: bool,
) -> AppResult<MediaMetadata> {
    let root: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| AppError::Process(format!("Error parseando respuesta de Apple Music: {e}")))?;

    let results = root["results"]
        .as_array()
        .filter(|arr| !arr.is_empty())
        .ok_or_else(|| {
            AppError::NotFound(
                "No se encontró contenido en Apple Music para ese enlace".to_string(),
            )
        })?;

    let tracks: Vec<&serde_json::Value> = results
        .iter()
        .filter(|r| {
            r["wrapperType"].as_str() == Some("track") || r["kind"].as_str() == Some("song")
        })
        .collect();

    if expect_single_track || (tracks.len() == 1 && results.len() == 1) {
        let track = tracks.first().copied().unwrap_or(&results[0]);
        let title = track["trackName"]
            .as_str()
            .or_else(|| track["collectionName"].as_str())
            .map(clean_whitespace)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Pista de Apple Music".to_string());
        let artist = track["artistName"]
            .as_str()
            .map(clean_whitespace)
            .filter(|s| !s.is_empty());
        let duration = track["trackTimeMillis"].as_f64().map(|ms| ms / 1000.0);
        let duration_string = format_duration_string(duration);
        let thumbnail = track["artworkUrl100"]
            .as_str()
            .or_else(|| track["artworkUrl60"].as_str())
            .map(upgrade_apple_artwork);

        return Ok(MediaMetadata {
            title,
            thumbnail,
            duration,
            duration_string,
            uploader: artist,
            extractor: Some("Apple Music".to_string()),
            is_playlist: false,
            is_direct_image: false,
            entries: Vec::new(),
        });
    }

    let collection = results
        .iter()
        .find(|r| r["wrapperType"].as_str() == Some("collection"))
        .unwrap_or(&results[0]);

    let album_title = collection["collectionName"]
        .as_str()
        .or_else(|| collection["trackName"].as_str())
        .map(clean_whitespace)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Álbum de Apple Music".to_string());
    let album_artist = collection["artistName"]
        .as_str()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty());
    let album_thumb = collection["artworkUrl100"]
        .as_str()
        .or_else(|| collection["artworkUrl60"].as_str())
        .map(upgrade_apple_artwork);

    let mut entries = Vec::new();
    for (idx, item) in tracks.into_iter().take(MAX_RESOLVED_TRACKS).enumerate() {
        let Some(track_title) = item["trackName"]
            .as_str()
            .map(clean_whitespace)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let track_artist = item["artistName"]
            .as_str()
            .map(clean_whitespace)
            .filter(|s| !s.is_empty())
            .or_else(|| album_artist.clone());
        let duration = item["trackTimeMillis"].as_f64().map(|ms| ms / 1000.0);
        let duration_string = format_duration_string(duration);
        let thumb = item["artworkUrl100"]
            .as_str()
            .map(upgrade_apple_artwork)
            .or_else(|| album_thumb.clone());
        let id = item["trackId"]
            .as_u64()
            .map(|n| n.to_string())
            .or_else(|| Some(format!("am_{idx}")));

        entries.push(PlaylistEntry {
            id,
            url: build_ytm_search_url(track_artist.as_deref(), &track_title),
            title: track_title,
            duration,
            duration_string,
            uploader: track_artist,
            thumbnail: thumb,
        });
    }

    Ok(MediaMetadata {
        title: album_title,
        thumbnail: album_thumb,
        duration: None,
        duration_string: None,
        uploader: album_artist,
        extractor: Some("Apple Music".to_string()),
        is_playlist: true,
        is_direct_image: false,
        entries,
    })
}

async fn fetch_text_limited(client: &reqwest::Client, url: &str) -> AppResult<String> {
    let mut resp = client
        .get(url)
        .timeout(Duration::from_secs(MUSIC_RESOLVER_TIMEOUT_SECS))
        .header(reqwest::header::USER_AGENT, resolver_user_agent())
        .header(reqwest::header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
        .send()
        .await
        .map_err(|e| AppError::Network(format!("Error consultando servicio de música: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::Network(format!(
            "El servicio de música respondió con HTTP {}",
            resp.status()
        )));
    }

    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| AppError::Network(format!("Error leyendo respuesta musical: {e}")))?
    {
        if buf.len() + chunk.len() > MAX_OG_HTML_BYTES {
            let remaining = MAX_OG_HTML_BYTES.saturating_sub(buf.len());
            buf.extend_from_slice(&chunk[..remaining]);
            break;
        }
        buf.extend_from_slice(&chunk);
    }

    Ok(String::from_utf8_lossy(&buf).into_owned())
}

async fn fetch_spotify_oembed_fallback(
    client: &reqwest::Client,
    track_id: &str,
) -> AppResult<MediaMetadata> {
    let mut oembed_url = Url::parse("https://open.spotify.com/oembed")
        .map_err(|e| AppError::Internal(e.to_string()))?;
    oembed_url
        .query_pairs_mut()
        .append_pair("url", &format!("https://open.spotify.com/track/{track_id}"));

    let text = fetch_text_limited(client, oembed_url.as_str()).await?;
    let val: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| AppError::Process(format!("Error parseando oEmbed de Spotify: {e}")))?;

    let title = val["title"]
        .as_str()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::Process("Spotify oEmbed no devolvió título de la pista".to_string())
        })?;
    let thumbnail = val["thumbnail_url"].as_str().map(ToString::to_string);
    let uploader = val["author_name"]
        .as_str()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty());

    Ok(MediaMetadata {
        title,
        thumbnail,
        duration: None,
        duration_string: None,
        uploader,
        extractor: Some("Spotify".to_string()),
        is_playlist: false,
        is_direct_image: false,
        entries: Vec::new(),
    })
}

async fn resolve_apple_playlist_page(
    client: &reqwest::Client,
    raw_url: &str,
) -> AppResult<MediaMetadata> {
    let html = fetch_text_limited(client, raw_url).await?;
    let doc = Html::parse_document(&html);

    let ld_sel = Selector::parse("script[type='application/ld+json']").ok();
    if let Some(sel) = ld_sel {
        for script in doc.select(&sel) {
            let raw_json = script.text().collect::<String>();
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw_json) {
                if let Some(tracks_arr) = val["track"].as_array() {
                    let playlist_title = val["name"]
                        .as_str()
                        .map(clean_whitespace)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Playlist de Apple Music".to_string());
                    let thumb = val["image"].as_str().map(upgrade_apple_artwork);
                    let mut entries = Vec::new();
                    for (idx, tr) in tracks_arr.iter().take(MAX_RESOLVED_TRACKS).enumerate() {
                        let Some(track_name) = tr["name"]
                            .as_str()
                            .map(clean_whitespace)
                            .filter(|s| !s.is_empty())
                        else {
                            continue;
                        };
                        let artist = tr["byArtist"]
                            .as_array()
                            .and_then(|arr| arr.first())
                            .and_then(|a| a["name"].as_str())
                            .or_else(|| tr["byArtist"]["name"].as_str())
                            .map(clean_whitespace)
                            .filter(|s| !s.is_empty());
                        entries.push(PlaylistEntry {
                            id: Some(format!("amp_{idx}")),
                            url: build_ytm_search_url(artist.as_deref(), &track_name),
                            title: track_name,
                            duration: None,
                            duration_string: None,
                            uploader: artist,
                            thumbnail: thumb.clone(),
                        });
                    }
                    if !entries.is_empty() {
                        return Ok(MediaMetadata {
                            title: playlist_title,
                            thumbnail: thumb,
                            duration: None,
                            duration_string: None,
                            uploader: Some("Apple Music".to_string()),
                            extractor: Some("Apple Music".to_string()),
                            is_playlist: true,
                            is_direct_image: false,
                            entries,
                        });
                    }
                }
            }
        }
    }

    Err(AppError::Process(
        "No se pudieron extraer las pistas de esta playlist de Apple Music".to_string(),
    ))
}

/// Resolves a Spotify or Apple Music URL into `MediaMetadata`.
/// Returns `Ok(None)` if `raw_url` is not a Spotify or Apple Music URL.
pub async fn resolve_music_url(
    client: &reqwest::Client,
    raw_url: &str,
) -> AppResult<Option<MediaMetadata>> {
    let Some(target) = parse_music_url(raw_url) else {
        return Ok(None);
    };

    let metadata = match target {
        MusicPlatformTarget::SpotifyTrack(id) => {
            let embed_url = format!("https://open.spotify.com/embed/track/{id}");
            match fetch_text_limited(client, &embed_url)
                .await
                .and_then(|html| parse_spotify_embed_html(&html, true))
            {
                Ok(meta) => meta,
                Err(_) => fetch_spotify_oembed_fallback(client, &id).await?,
            }
        }
        MusicPlatformTarget::SpotifyAlbum(id) => {
            let embed_url = format!("https://open.spotify.com/embed/album/{id}");
            let html = fetch_text_limited(client, &embed_url).await?;
            parse_spotify_embed_html(&html, false)?
        }
        MusicPlatformTarget::SpotifyPlaylist(id) => {
            let embed_url = format!("https://open.spotify.com/embed/playlist/{id}");
            let html = fetch_text_limited(client, &embed_url).await?;
            parse_spotify_embed_html(&html, false)?
        }
        MusicPlatformTarget::AppleMusicTrack(id) => {
            let lookup_url = format!("https://itunes.apple.com/lookup?id={id}&entity=song");
            let body = fetch_text_limited(client, &lookup_url).await?;
            parse_apple_itunes_lookup(&body, true)?
        }
        MusicPlatformTarget::AppleMusicAlbum(id) => {
            let lookup_url = format!("https://itunes.apple.com/lookup?id={id}&entity=song");
            let body = fetch_text_limited(client, &lookup_url).await?;
            parse_apple_itunes_lookup(&body, false)?
        }
        MusicPlatformTarget::AppleMusicPlaylist { raw_url, .. } => {
            resolve_apple_playlist_page(client, &raw_url).await?
        }
        MusicPlatformTarget::DeezerAlbum(id) => {
            let api_url = format!("https://api.deezer.com/album/{id}");
            let body = fetch_text_limited(client, &api_url).await?;
            parse_deezer_album_json(&body)?
        }
        MusicPlatformTarget::DeezerPlaylist(id) => {
            crate::services::discover::get_discover_playlist(client, &id, None, None).await?
        }
    };

    Ok(Some(metadata))
}

/// Resolves a direct single-track Spotify or Apple Music URL on-the-fly for 1-tap downloads.
/// Returns `Ok(None)` for non-music-platform URLs.
pub async fn resolve_single_track_for_download(
    client: &reqwest::Client,
    raw_url: &str,
) -> AppResult<Option<ResolvedSingleTrack>> {
    let Some(target) = parse_music_url(raw_url) else {
        return Ok(None);
    };

    match target {
        MusicPlatformTarget::SpotifyTrack(_) | MusicPlatformTarget::AppleMusicTrack(_) => {
            let Some(meta) = resolve_music_url(client, raw_url).await? else {
                return Ok(None);
            };
            let search_url = build_ytm_search_url(meta.uploader.as_deref(), &meta.title);
            Ok(Some(ResolvedSingleTrack {
                search_url,
                artist: meta.uploader,
                title: meta.title,
                duration_secs: meta.duration,
            }))
        }
        MusicPlatformTarget::SpotifyAlbum(_)
        | MusicPlatformTarget::SpotifyPlaylist(_)
        | MusicPlatformTarget::AppleMusicAlbum(_)
        | MusicPlatformTarget::AppleMusicPlaylist { .. }
        | MusicPlatformTarget::DeezerAlbum(_)
        | MusicPlatformTarget::DeezerPlaylist(_) => Err(AppError::InvalidInput(
            "Inspecciona primero el álbum o playlist para elegir y encolar sus pistas.".to_string(),
        )),
    }
}

fn parse_deezer_album_json(body: &str) -> AppResult<MediaMetadata> {
    let root: serde_json::Value = serde_json::from_str(body)
        .map_err(|e| AppError::Process(format!("Error parseando álbum de Deezer: {e}")))?;
    let title = root["title"]
        .as_str()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Álbum Deezer".to_string());
    let album_artist = root["artist"]["name"]
        .as_str()
        .map(clean_whitespace)
        .filter(|s| !s.is_empty());
    let thumb = root["cover_xl"]
        .as_str()
        .or_else(|| root["cover_big"].as_str())
        .or_else(|| root["cover_medium"].as_str())
        .map(ToString::to_string);

    let mut entries = Vec::new();
    if let Some(arr) = root["tracks"]["data"].as_array() {
        for tr in arr.iter().take(MAX_RESOLVED_TRACKS) {
            let Some(track_title) = tr["title"]
                .as_str()
                .map(clean_whitespace)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let artist = tr["artist"]["name"]
                .as_str()
                .map(clean_whitespace)
                .filter(|s| !s.is_empty())
                .or_else(|| album_artist.clone());
            let duration = tr["duration"].as_f64();
            let duration_string = format_duration_string(duration);
            let id = tr["id"].as_u64().map(|n| n.to_string());
            entries.push(PlaylistEntry {
                id,
                url: build_ytm_search_url(artist.as_deref(), &track_title),
                title: track_title,
                duration,
                duration_string,
                uploader: artist,
                thumbnail: thumb.clone(),
            });
        }
    }

    Ok(MediaMetadata {
        title,
        thumbnail: thumb,
        duration: None,
        duration_string: None,
        uploader: album_artist.or_else(|| Some("Deezer".to_string())),
        extractor: Some("Deezer".to_string()),
        is_playlist: true,
        is_direct_image: false,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_spotify_and_apple_music_urls_including_intl_prefix() {
        assert_eq!(
            parse_music_url("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT?si=abc"),
            Some(MusicPlatformTarget::SpotifyTrack(
                "4cOdK2wGLETKBW3PvgPWqT".to_string()
            ))
        );
        assert_eq!(
            parse_music_url("https://open.spotify.com/intl-es/track/4cOdK2wGLETKBW3PvgPWqT"),
            Some(MusicPlatformTarget::SpotifyTrack(
                "4cOdK2wGLETKBW3PvgPWqT".to_string()
            ))
        );
        assert_eq!(
            parse_music_url("https://open.spotify.com/intl-pt/album/4LH4d3cOWNNsVw41Gqt2kv"),
            Some(MusicPlatformTarget::SpotifyAlbum(
                "4LH4d3cOWNNsVw41Gqt2kv".to_string()
            ))
        );
        assert_eq!(
            parse_music_url("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M"),
            Some(MusicPlatformTarget::SpotifyPlaylist(
                "37i9dQZF1DXcBWIGoYBM5M".to_string()
            ))
        );
        assert_eq!(
            parse_music_url("https://music.apple.com/ar/album/homework/697194953?i=697195787"),
            Some(MusicPlatformTarget::AppleMusicTrack(
                "697195787".to_string()
            ))
        );
        assert_eq!(
            parse_music_url("https://music.apple.com/us/song/around-the-world/697195787"),
            Some(MusicPlatformTarget::AppleMusicTrack(
                "697195787".to_string()
            ))
        );
        assert_eq!(
            parse_music_url("https://music.apple.com/us/album/homework/697194953"),
            Some(MusicPlatformTarget::AppleMusicAlbum(
                "697194953".to_string()
            ))
        );
        assert!(parse_music_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_none());
    }

    #[test]
    fn parses_spotify_next_data_for_track_and_playlist() {
        let track_html = r#"
        <html><body>
        <script id="__NEXT_DATA__" type="application/json">{
            "props": {
                "pageProps": {
                    "state": {
                        "data": {
                            "entity": {
                                "name": "Instant Crush",
                                "duration": 337560,
                                "artists": [
                                    {"name": "Daft Punk"},
                                    {"name": "Julian Casablancas"}
                                ],
                                "coverArt": {
                                    "sources": [
                                        {"url": "https://i.scdn.co/small.jpg", "width": 64},
                                        {"url": "https://i.scdn.co/large.jpg", "width": 640}
                                    ]
                                }
                            }
                        }
                    }
                }
            }
        }</script>
        </body></html>"#;

        let track = parse_spotify_embed_html(track_html, true).unwrap();
        assert_eq!(track.title, "Instant Crush");
        assert_eq!(
            track.uploader.as_deref(),
            Some("Daft Punk, Julian Casablancas")
        );
        assert_eq!(track.extractor.as_deref(), Some("Spotify"));
        assert_eq!(
            track.thumbnail.as_deref(),
            Some("https://i.scdn.co/large.jpg")
        );
        assert!(!track.is_playlist);
        assert_eq!(track.duration_string.as_deref(), Some("5:38"));

        let playlist_html = r#"
        <html><body>
        <script id="__NEXT_DATA__" type="application/json">{
            "props": {
                "pageProps": {
                    "state": {
                        "data": {
                            "entity": {
                                "name": "Synthwave Night",
                                "subtitle": "Ema",
                                "coverArt": {
                                    "sources": [{"url": "https://i.scdn.co/pl.jpg", "width": 300}]
                                },
                                "trackList": [
                                    {
                                        "uid": "t1",
                                        "title": "Nightcall",
                                        "subtitle": "Kavinsky",
                                        "duration": 258000
                                    },
                                    {
                                        "uid": "t2",
                                        "title": "Resonance",
                                        "subtitle": "HOME",
                                        "duration": 212000
                                    }
                                ]
                            }
                        }
                    }
                }
            }
        }</script>
        </body></html>"#;

        let pl = parse_spotify_embed_html(playlist_html, false).unwrap();
        assert!(pl.is_playlist);
        assert_eq!(pl.title, "Synthwave Night");
        assert_eq!(pl.entries.len(), 2);
        assert_eq!(pl.entries[0].url, "ytmsearch1:Kavinsky - Nightcall");
        assert_eq!(pl.entries[1].url, "ytmsearch1:HOME - Resonance");
    }

    #[test]
    fn parses_apple_music_itunes_lookup_for_song_and_album() {
        let album_json = r#"{
            "resultCount": 3,
            "results": [
                {
                    "wrapperType": "collection",
                    "collectionName": "Discovery",
                    "artistName": "Daft Punk",
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg"
                },
                {
                    "wrapperType": "track",
                    "kind": "song",
                    "trackId": 1001,
                    "trackName": "One More Time",
                    "artistName": "Daft Punk",
                    "trackTimeMillis": 320357,
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg"
                },
                {
                    "wrapperType": "track",
                    "kind": "song",
                    "trackId": 1002,
                    "trackName": "Aerodynamic",
                    "artistName": "Daft Punk",
                    "trackTimeMillis": 212547,
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg"
                }
            ]
        }"#;

        let album = parse_apple_itunes_lookup(album_json, false).unwrap();
        assert!(album.is_playlist);
        assert_eq!(album.title, "Discovery");
        assert_eq!(album.extractor.as_deref(), Some("Apple Music"));
        assert_eq!(
            album.thumbnail.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/600x600bb.jpg")
        );
        assert_eq!(album.entries.len(), 2);
        assert_eq!(album.entries[0].url, "ytmsearch1:Daft Punk - One More Time");
        assert_eq!(album.entries[1].url, "ytmsearch1:Daft Punk - Aerodynamic");

        let single_json = r#"{
            "resultCount": 1,
            "results": [
                {
                    "wrapperType": "track",
                    "kind": "song",
                    "trackId": 1001,
                    "trackName": "One More Time",
                    "artistName": "Daft Punk",
                    "trackTimeMillis": 320357,
                    "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg"
                }
            ]
        }"#;

        let single = parse_apple_itunes_lookup(single_json, true).unwrap();
        assert!(!single.is_playlist);
        assert_eq!(single.title, "One More Time");
        assert_eq!(single.uploader.as_deref(), Some("Daft Punk"));
        assert_eq!(single.duration_string.as_deref(), Some("5:20"));
        assert_eq!(
            single.thumbnail.as_deref(),
            Some("https://is1-ssl.mzstatic.com/image/thumb/600x600bb.jpg")
        );
    }
}
