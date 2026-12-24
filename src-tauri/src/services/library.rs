use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use walkdir::WalkDir;

use crate::config::AUDIO_EXTENSIONS;
use crate::error::{AppError, AppResult};
use crate::models::{
    CleanLibraryResult, HygieneArtifact, HygieneDuplicate, LibraryHygieneReport, TrackExistStatus,
    TrackItemQuery,
};
use crate::platform::shell::{default_download_dir, expand_tilde};

/// Normalizes a track title or filename stem for fuzzy library matching.
/// Uses Unicode `to_lowercase()` and depth-counting for nested `(...)` and `[...]`.
pub fn clean_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    for c in s.chars() {
        match c {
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

        if paren_depth > 0 || bracket_depth > 0 {
            continue;
        }

        if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
        } else {
            out.push(' ');
        }
    }

    const NOISE_WORDS: &[&str] = &[
        "official",
        "video",
        "audio",
        "lyric",
        "lyrics",
        "remastered",
        "topic",
        "4k",
        "hd",
        "music",
        "oficial",
        "feat",
        "ft",
        "full",
    ];

    out.split_whitespace()
        .filter(|w| !NOISE_WORDS.contains(w))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Matches a track title/uploader against pre-cleaned `(full_path, cleaned_stem)` entries.
/// Enforces minimum length >= 4 on substring comparisons to avoid spurious matches on short stems.
pub fn match_track_against_files(
    title: &str,
    uploader: Option<&str>,
    file_stems: &[(String, String)],
) -> Option<String> {
    let clean_title = clean_string(title);
    if clean_title.is_empty() {
        return None;
    }

    let clean_uploader = uploader.map(clean_string).unwrap_or_default();
    let combined = if !clean_uploader.is_empty() {
        format!("{clean_uploader} {clean_title}")
    } else {
        clean_title.clone()
    };

    // 1. Exact normalized match
    for (orig, cfile) in file_stems {
        if *cfile == clean_title || *cfile == combined {
            return Some(orig.clone());
        }
    }

    // 2. Substring match with minimum length guard on both sides
    for (orig, cfile) in file_stems {
        if cfile.chars().count() < 4 {
            continue;
        }
        if clean_title.chars().count() >= 4
            && (cfile.contains(&clean_title) || clean_title.contains(cfile))
        {
            return Some(orig.clone());
        }
        if !clean_uploader.is_empty()
            && combined.chars().count() >= 5
            && (cfile.contains(&combined) || combined.contains(cfile))
        {
            return Some(orig.clone());
        }
    }

    // 3. Token overlap match (all significant title tokens present in filename stem)
    let title_tokens: Vec<&str> = clean_title
        .split_whitespace()
        .filter(|t| t.chars().count() > 2)
        .collect();
    if title_tokens.len() >= 2 {
        for (orig, cfile) in file_stems {
            let f_tokens: HashSet<&str> = cfile.split_whitespace().collect();
            if title_tokens.iter().all(|t| f_tokens.contains(t)) {
                return Some(orig.clone());
            }
        }
    }

    None
}

pub fn default_library_dirs(target_dir: Option<&str>) -> Vec<PathBuf> {
    let mut dirs_to_check: Vec<PathBuf> = Vec::new();

    let push_unique = |list: &mut Vec<PathBuf>, p: PathBuf| {
        if p.is_dir() && !list.contains(&p) {
            list.push(p);
        }
    };

    if let Some(d) = target_dir {
        let trimmed = d.trim();
        if !trimmed.is_empty() {
            push_unique(&mut dirs_to_check, expand_tilde(trimmed));
        }
    }

    if let Some(music_dir) = dirs::audio_dir() {
        push_unique(&mut dirs_to_check, music_dir);
    }
    push_unique(&mut dirs_to_check, default_download_dir());

    if let Some(home) = dirs::home_dir() {
        push_unique(&mut dirs_to_check, home.join("navidrome").join("music"));
    }

    dirs_to_check
}

pub fn scan_audio_stems(dirs_to_check: &[PathBuf]) -> Vec<(String, String)> {
    let mut file_stems = Vec::new();
    let mut seen_paths = HashSet::new();

    for dir in dirs_to_check {
        for entry in WalkDir::new(dir)
            .follow_links(false)
            .max_depth(6)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            if !seen_paths.insert(path_str.clone()) {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                let cfile = clean_string(stem);
                if !cfile.is_empty() {
                    file_stems.push((path_str, cfile));
                }
            }
        }
    }

    file_stems
}

pub fn check_tracks_in_dirs(
    dirs_to_check: &[PathBuf],
    tracks: Vec<TrackItemQuery>,
) -> Vec<TrackExistStatus> {
    let file_stems = scan_audio_stems(dirs_to_check);
    tracks
        .into_iter()
        .map(|item| {
            let matched =
                match_track_against_files(&item.title, item.uploader.as_deref(), &file_stems);
            TrackExistStatus {
                id: item.id,
                exists: matched.is_some(),
                matched_file: matched,
            }
        })
        .collect()
}

pub async fn check_tracks_exist(
    target_dir: Option<String>,
    tracks: Vec<TrackItemQuery>,
) -> AppResult<Vec<TrackExistStatus>> {
    tokio::task::spawn_blocking(move || {
        let dirs = default_library_dirs(target_dir.as_deref());
        check_tracks_in_dirs(&dirs, tracks)
    })
    .await
    .map_err(|e| AppError::Internal(format!("Error escaneando biblioteca: {e}")))
}

/// Checks if a single target file exists in a specific directory (used for test/helpers).
#[allow(dead_code)]
pub fn is_valid_library_dir(path: &Path) -> bool {
    path.is_dir()
}

fn strip_topic_suffix_artist(raw: &str) -> &str {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    for suffix in [" - topic", " – topic", " — topic"] {
        if lower.ends_with(suffix) {
            let cut = trimmed.len().saturating_sub(suffix.len());
            if trimmed.is_char_boundary(cut) {
                return trimmed[..cut].trim();
            }
        }
    }
    trimmed
}

fn is_generic_artist_noise(lower: &str) -> bool {
    matches!(
        lower,
        "" | "unknown"
            | "unknown artist"
            | "various"
            | "various artists"
            | "va"
            | "v.a"
            | "v.a."
            | "artista desconocido"
            | "desconocido"
            | "sin artista"
            | "untitled"
            | "audio"
            | "music"
            | "track"
            | "none"
            | "null"
            | "podcast"
    )
}

/// Extracts the most frequent artists in local audio directories by parsing `"Artist - Title"`
/// filename stems, cleaning `- Topic` suffixes, skipping generic noise, counting case-insensitively,
/// and preserving the most common display casing.
pub fn extract_top_library_artists(dirs_to_check: &[PathBuf], limit: usize) -> Vec<String> {
    if limit == 0 {
        return Vec::new();
    }

    let mut seen_paths: HashSet<String> = HashSet::new();
    // lowercase_key -> (total_count, display_variant -> variant_count)
    let mut counts: HashMap<String, (usize, HashMap<String, usize>)> = HashMap::new();

    for dir in dirs_to_check {
        if !dir.is_dir() {
            continue;
        }
        for entry in WalkDir::new(dir)
            .follow_links(false)
            .max_depth(6)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !AUDIO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                continue;
            }
            let path_str = path.to_string_lossy().to_string();
            if !seen_paths.insert(path_str) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };

            let artist_part = [" - ", " – ", " — "]
                .iter()
                .find_map(|sep| stem.split_once(sep).map(|(left, _)| left));
            let Some(raw_artist) = artist_part else {
                continue;
            };

            let cleaned = strip_topic_suffix_artist(raw_artist)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if cleaned.chars().count() < 2 {
                continue;
            }

            let key = cleaned.to_lowercase();
            if is_generic_artist_noise(&key) {
                continue;
            }

            let entry_slot = counts.entry(key).or_insert_with(|| (0, HashMap::new()));
            entry_slot.0 += 1;
            *entry_slot.1.entry(cleaned).or_insert(0) += 1;
        }
    }

    let mut ranked: Vec<(String, usize, String)> = counts
        .into_iter()
        .map(|(key, (total, variants))| {
            let display = variants
                .into_iter()
                .max_by(|(name_a, count_a), (name_b, count_b)| {
                    count_a.cmp(count_b).then_with(|| name_b.cmp(name_a))
                })
                .map(|(name, _)| name)
                .unwrap_or_else(|| key.clone());
            (key, total, display)
        })
        .collect();

    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, display)| display)
        .collect()
}

fn is_protected_playlist_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u8"))
}

fn classify_hygiene_artifact(filename: &str) -> Option<&'static str> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".m3u8") {
        return None;
    }
    if lower.ends_with(".part") || lower.contains(".part-frag") {
        return Some("part");
    }
    if lower.ends_with(".ytdl") {
        return Some("ytdl");
    }
    if lower.ends_with(".webp") {
        return Some("webp");
    }
    if let Some(stem) = lower
        .strip_suffix(".mp4")
        .or_else(|| lower.strip_suffix(".webm"))
        .or_else(|| lower.strip_suffix(".m4a"))
    {
        if let Some((_, suffix)) = stem.rsplit_once(".f") {
            if (2..=4).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_digit()) {
                return Some("temp_format");
            }
        }
    }
    None
}

fn audio_format_priority(ext: &str) -> u8 {
    match ext {
        "flac" => 5,
        "wav" => 4,
        "opus" => 3,
        "m4a" => 2,
        "ogg" => 1,
        "mp3" => 0,
        _ => 0,
    }
}

struct AudioCandidate {
    path: String,
    parent: PathBuf,
    filename: String,
    ext: String,
    size_bytes: u64,
    modified: SystemTime,
}

/// Scans a single library directory for leftover download artifacts and duplicate audio formats.
/// Invariant: `.m3u8` playlist files are counted as protected and NEVER returned as artifacts or duplicates.
pub fn scan_library_hygiene_in_dir(base_dir: &Path) -> AppResult<LibraryHygieneReport> {
    if !base_dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "La carpeta de biblioteca no existe: {}",
            base_dir.display()
        )));
    }

    let mut total_audio_files: usize = 0;
    let mut protected_playlists: usize = 0;
    let mut artifacts: Vec<HygieneArtifact> = Vec::new();
    let mut audio_groups: HashMap<String, Vec<AudioCandidate>> = HashMap::new();

    for entry in WalkDir::new(base_dir)
        .follow_links(false)
        .max_depth(6)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if is_protected_playlist_path(path) {
            protected_playlists += 1;
            continue;
        }

        let Some(filename) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let size_bytes = meta.len();

        if let Some(kind) = classify_hygiene_artifact(filename) {
            artifacts.push(HygieneArtifact {
                path: path.to_string_lossy().to_string(),
                filename: filename.to_string(),
                kind: kind.to_string(),
                size_bytes,
            });
            continue;
        }

        let Some(ext_raw) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let ext = ext_raw.to_ascii_lowercase();
        if !AUDIO_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }

        total_audio_files += 1;
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let norm = clean_string(stem);
        if norm.chars().count() < 4 {
            continue;
        }

        audio_groups.entry(norm).or_default().push(AudioCandidate {
            path: path.to_string_lossy().to_string(),
            parent: path.parent().unwrap_or(base_dir).to_path_buf(),
            filename: filename.to_string(),
            ext,
            size_bytes,
            modified: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        });
    }

    let mut duplicates: Vec<HygieneDuplicate> = Vec::new();
    for (normalized_stem, mut group) in audio_groups {
        if group.len() < 2 {
            continue;
        }
        group.sort_by(|a, b| {
            audio_format_priority(&b.ext)
                .cmp(&audio_format_priority(&a.ext))
                .then_with(|| b.modified.cmp(&a.modified))
                .then_with(|| b.size_bytes.cmp(&a.size_bytes))
                .then_with(|| a.path.cmp(&b.path))
        });

        let keep = &group[0];
        for cand in group.iter().skip(1) {
            // Flag when formats differ (e.g., .opus vs .mp3) OR both live in the same folder.
            if cand.ext != keep.ext || cand.parent == keep.parent {
                duplicates.push(HygieneDuplicate {
                    normalized_stem: normalized_stem.clone(),
                    keep_path: keep.path.clone(),
                    keep_filename: keep.filename.clone(),
                    keep_ext: keep.ext.clone(),
                    remove_path: cand.path.clone(),
                    remove_filename: cand.filename.clone(),
                    remove_ext: cand.ext.clone(),
                    size_bytes: cand.size_bytes,
                });
            }
        }
    }

    artifacts.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.filename.cmp(&b.filename))
    });
    duplicates.sort_by(|a, b| {
        b.size_bytes
            .cmp(&a.size_bytes)
            .then_with(|| a.remove_filename.cmp(&b.remove_filename))
    });

    let total_reclaimable_bytes = artifacts.iter().map(|a| a.size_bytes).sum::<u64>()
        + duplicates.iter().map(|d| d.size_bytes).sum::<u64>();

    Ok(LibraryHygieneReport {
        scanned_dir: base_dir.to_string_lossy().to_string(),
        total_audio_files,
        protected_playlists,
        artifacts,
        duplicates,
        total_reclaimable_bytes,
    })
}

pub async fn scan_library_hygiene(base_dir: PathBuf) -> AppResult<LibraryHygieneReport> {
    tokio::task::spawn_blocking(move || scan_library_hygiene_in_dir(&base_dir))
        .await
        .map_err(|e| AppError::Internal(format!("Error inspeccionando biblioteca: {e}")))?
}

/// Safely removes user-confirmed paths inside `base_dir`.
/// Strictly rejects any path outside canonical `base_dir` and unconditionally rejects `.m3u8` files.
/// Returns `(CleanLibraryResult, removed_any_audio)`.
pub fn clean_library_items_in_dir(
    base_dir: &Path,
    paths: Vec<String>,
) -> AppResult<(CleanLibraryResult, bool)> {
    let canon_base = std::fs::canonicalize(base_dir).map_err(|e| {
        AppError::NotFound(format!(
            "No se pudo resolver la carpeta de biblioteca ({}): {e}",
            base_dir.display()
        ))
    })?;
    if !canon_base.is_dir() {
        return Err(AppError::InvalidInput(
            "La ruta base de biblioteca no es una carpeta válida".to_string(),
        ));
    }

    let mut deleted_count: usize = 0;
    let mut freed_bytes: u64 = 0;
    let mut skipped: Vec<String> = Vec::new();
    let mut removed_any_audio = false;
    let mut seen: HashSet<PathBuf> = HashSet::new();

    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let candidate = Path::new(trimmed);

        // Unconditional protection of `.m3u8` playlists before any filesystem lookup.
        if is_protected_playlist_path(candidate) {
            skipped.push(trimmed.to_string());
            continue;
        }

        let Ok(canon_target) = std::fs::canonicalize(candidate) else {
            skipped.push(trimmed.to_string());
            continue;
        };

        // Re-check canonical target for `.m3u8` (prevents symlink bypass) and base_dir containment.
        if is_protected_playlist_path(&canon_target)
            || !canon_target.starts_with(&canon_base)
            || canon_target == canon_base
            || !canon_target.is_file()
        {
            skipped.push(trimmed.to_string());
            continue;
        }

        if !seen.insert(canon_target.clone()) {
            continue;
        }

        let size = std::fs::metadata(&canon_target)
            .map(|m| m.len())
            .unwrap_or(0);
        let is_audio = canon_target
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()));

        match std::fs::remove_file(&canon_target) {
            Ok(()) => {
                deleted_count += 1;
                freed_bytes = freed_bytes.saturating_add(size);
                if is_audio {
                    removed_any_audio = true;
                }
            }
            Err(_) => {
                skipped.push(trimmed.to_string());
            }
        }
    }

    Ok((
        CleanLibraryResult {
            deleted_count,
            freed_bytes,
            skipped,
        },
        removed_any_audio,
    ))
}

pub async fn clean_library_items(
    base_dir: PathBuf,
    paths: Vec<String>,
) -> AppResult<(CleanLibraryResult, bool)> {
    tokio::task::spawn_blocking(move || clean_library_items_in_dir(&base_dir, paths))
        .await
        .map_err(|e| AppError::Internal(format!("Error limpiando biblioteca: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_string_handles_unicode_and_nested_brackets() {
        assert_eq!(
            clean_string("Canción (Official (HD) Video) [Lyrics]"),
            "canción"
        );
        assert_eq!(
            clean_string("Übermensch - Café (Oficial)"),
            "übermensch café"
        );
        assert_eq!(clean_string("Track [Remix [2026]] (4K Audio)"), "track");
    }

    #[test]
    fn match_track_respects_min_length_guard() {
        let stems = vec![
            ("/music/a.mp3".to_string(), "a".to_string()),
            ("/music/ab.mp3".to_string(), "ab".to_string()),
            (
                "/music/artist/Billy Idol - Dancing With Myself.mp3".to_string(),
                clean_string("Billy Idol - Dancing With Myself"),
            ),
            (
                "/music/Moonlight.flac".to_string(),
                clean_string("Moonlight"),
            ),
        ];

        // Short filename stems must NOT falsely match unrelated long titles
        assert!(match_track_against_files("A Beautiful Day", None, &stems).is_none());
        assert!(match_track_against_files("Absolutely Fabulous", None, &stems).is_none());

        // Real matches succeed
        assert_eq!(
            match_track_against_files(
                "Dancing With Myself (Official Music Video)",
                Some("Billy Idol"),
                &stems
            )
            .as_deref(),
            Some("/music/artist/Billy Idol - Dancing With Myself.mp3")
        );
        assert_eq!(
            match_track_against_files("Moonlight", Some("Artist"), &stems).as_deref(),
            Some("/music/Moonlight.flac")
        );
    }

    #[test]
    fn recursive_walkdir_finds_nested_tracks() {
        let tmp =
            std::env::temp_dir().join(format!("snapstream_lib_test_{}", uuid::Uuid::new_v4()));
        let nested = tmp.join("Artist").join("Album");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("Artist - Great Song.flac"), b"fake").unwrap();
        std::fs::write(nested.join("notes.txt"), b"ignore").unwrap();

        let tracks = vec![
            TrackItemQuery {
                id: "1".into(),
                title: "Great Song (Official Audio)".into(),
                uploader: Some("Artist".into()),
            },
            TrackItemQuery {
                id: "2".into(),
                title: "Nonexistent Track 99999".into(),
                uploader: None,
            },
        ];

        let res = check_tracks_in_dirs(std::slice::from_ref(&tmp), tracks);
        let _ = std::fs::remove_dir_all(&tmp);

        assert_eq!(res.len(), 2);
        assert!(res[0].exists);
        assert!(res[0]
            .matched_file
            .as_deref()
            .unwrap()
            .ends_with("Artist - Great Song.flac"));
        assert!(!res[1].exists);
        assert!(res[1].matched_file.is_none());
    }

    #[test]
    fn extract_top_library_artists_cleans_topic_skips_noise_and_ranks_by_frequency() {
        let tmp =
            std::env::temp_dir().join(format!("snapstream_artists_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        let files = [
            "Daft Punk - Topic - Instant Crush.opus",
            "Daft Punk - Around The World.opus",
            "daft punk - Harder Better Faster Stronger.mp3",
            "Gustavo Cerati - Crimen.flac",
            "Gustavo Cerati - Puente.opus",
            "Unknown - Mystery Track.mp3",
            "Various Artists - Compilation Song.opus",
            "NoSeparatorJustTitle.opus",
            "playlist.m3u8",
        ];
        for f in files {
            std::fs::write(tmp.join(f), b"audio").unwrap();
        }

        let top = extract_top_library_artists(std::slice::from_ref(&tmp), 5);
        let _ = std::fs::remove_dir_all(&tmp);

        assert_eq!(
            top,
            vec!["Daft Punk".to_string(), "Gustavo Cerati".to_string()]
        );
    }

    #[test]
    fn hygiene_scan_and_clean_protect_m3u8_and_block_path_traversal() {
        let root =
            std::env::temp_dir().join(format!("snapstream_hygiene_test_{}", uuid::Uuid::new_v4()));
        let music_dir = root.join("music");
        std::fs::create_dir_all(&music_dir).unwrap();

        let outside_file = root.join("outside_secret.mp3");
        std::fs::write(&outside_file, b"do not touch").unwrap();

        let playlist = music_dir.join("favoritas.m3u8");
        std::fs::write(&playlist, b"#EXTM3U\nArtist - Song.opus\n").unwrap();

        let keep_opus = music_dir.join("Daft Punk - Instant Crush.opus");
        let dup_mp3 = music_dir.join("Daft Punk - Instant Crush.mp3");
        let part_file = music_dir.join("Broken.opus.part");
        let webp_file = music_dir.join("StrayCover.webp");
        let temp_fmt = music_dir.join("Temp.f251.webm");

        std::fs::write(&keep_opus, b"opus-data-12345").unwrap();
        std::fs::write(&dup_mp3, b"mp3-data").unwrap();
        std::fs::write(&part_file, b"part").unwrap();
        std::fs::write(&webp_file, b"webp").unwrap();
        std::fs::write(&temp_fmt, b"webm").unwrap();

        let report = scan_library_hygiene_in_dir(&music_dir).unwrap();
        assert_eq!(report.total_audio_files, 2);
        assert_eq!(report.protected_playlists, 1);
        assert_eq!(report.artifacts.len(), 3);
        assert_eq!(report.duplicates.len(), 1);
        assert_eq!(report.duplicates[0].keep_ext, "opus");
        assert_eq!(report.duplicates[0].remove_ext, "mp3");
        assert!(report
            .artifacts
            .iter()
            .all(|a| !a.filename.ends_with(".m3u8")));

        // Attempt to clean valid items PLUS protected `.m3u8` PLUS traversal path outside `music_dir`
        let traversal = music_dir.join("..").join("outside_secret.mp3");
        let (clean, removed_audio) = clean_library_items_in_dir(
            &music_dir,
            vec![
                part_file.to_string_lossy().to_string(),
                dup_mp3.to_string_lossy().to_string(),
                playlist.to_string_lossy().to_string(),
                traversal.to_string_lossy().to_string(),
            ],
        )
        .unwrap();

        assert!(removed_audio);
        assert_eq!(clean.deleted_count, 2);
        assert_eq!(clean.skipped.len(), 2);
        assert!(!part_file.exists());
        assert!(!dup_mp3.exists());
        assert!(keep_opus.exists());
        assert!(playlist.exists(), ".m3u8 must NEVER be deleted");
        assert!(
            outside_file.exists(),
            "file outside base_dir must NEVER be deleted"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
