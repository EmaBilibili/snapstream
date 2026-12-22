use std::collections::HashSet;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::config::AUDIO_EXTENSIONS;
use crate::error::{AppError, AppResult};
use crate::models::{TrackExistStatus, TrackItemQuery};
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

fn scan_audio_stems(dirs_to_check: &[PathBuf]) -> Vec<(String, String)> {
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
}
