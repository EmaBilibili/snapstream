export type DiscoverCountryCode = "ar" | "us" | "es" | "mx" | "co" | "cl" | "br" | "gb";

export type DiscoverArtistAction = "follow" | "unfollow" | "mute" | "unmute";

export type DiscoverDismissAction = "dismiss" | "undismiss" | "clear";

export type DiscoverPlaylistCategory =
  | "all"
  | "argentina"
  | "latino"
  | "rock"
  | "urbano"
  | "pop"
  | "electronica"
  | "chill";

export interface DiscoverTrack {
  id: string;
  title: string;
  artist: string;
  album: string | null;
  thumbnail: string | null;
  duration: number | null;
  duration_string: string | null;
  preview_url: string | null;
  external_url: string | null;
  download_url: string;
  source: string;
  rank: number;
  in_library: boolean;
}

export interface DiscoverAlbum {
  id: string;
  title: string;
  artist: string;
  thumbnail: string | null;
  release_date: string | null;
  track_count: number | null;
  url: string;
  source: string;
  rank: number;
  in_library: boolean;
}

export interface DiscoverPlaylist {
  id: string;
  title: string;
  creator: string | null;
  thumbnail: string | null;
  track_count: number;
  source: string;
  in_library?: boolean;
}

export interface RadarRelease {
  id: string;
  title: string;
  artist: string;
  thumbnail: string | null;
  release_date: string;
  track_count: number;
  kind: "single" | "album";
  album_url: string;
  download_url: string;
  in_library: boolean;
  from_followed: boolean;
  is_related_artist?: boolean;
  related_to?: string | null;
}

export interface ArtistPreferencesView {
  followed_artists: string[];
  muted_artists: string[];
  detected_artists: string[];
}

export interface DiscoverFeed {
  country: string;
  fetched_at: number;
  from_cache: boolean;
  country_songs: DiscoverTrack[];
  country_albums: DiscoverAlbum[];
  global_songs: DiscoverTrack[];
  global_albums: DiscoverAlbum[];
  famous_playlists: DiscoverPlaylist[];
  radar_releases: RadarRelease[];
  artists: ArtistPreferencesView;
  warnings: string[];
  dismissed_ids: string[];
  playlist_page: number;
  playlist_category: string;
}

export interface HygieneArtifact {
  path: string;
  filename: string;
  kind: "part" | "ytdl" | "temp_format" | "webp";
  size_bytes: number;
}

export interface HygieneDuplicate {
  normalized_stem: string;
  keep_path: string;
  keep_filename: string;
  keep_ext: string;
  remove_path: string;
  remove_filename: string;
  remove_ext: string;
  size_bytes: number;
}

export interface LibraryHygieneReport {
  scanned_dir: string;
  total_audio_files: number;
  protected_playlists: number;
  artifacts: HygieneArtifact[];
  duplicates: HygieneDuplicate[];
  total_reclaimable_bytes: number;
}

export interface CleanLibraryResult {
  deleted_count: number;
  freed_bytes: number;
  skipped: string[];
}

export interface WatchlistItem {
  id: string;
  url: string;
  title: string;
  format: string;
  enabled: boolean;
  interval_hours: number;
  last_checked_at: number | null;
  last_added_count: number;
  seen_track_ids: string[];
}

export interface WatchlistSyncResult {
  item: WatchlistItem;
  added_count: number;
  skipped_count: number;
}

export interface CustomMetadata {
  artist?: string;
  title?: string;
  album?: string;
}
