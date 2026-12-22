export interface PlaylistEntry {
  id: string | null;
  title: string;
  url: string;
  duration: number | null;
  duration_string: string | null;
  uploader: string | null;
  thumbnail: string | null;
}

export interface MediaMetadata {
  title: string;
  thumbnail: string | null;
  duration: number | null;
  duration_string: string | null;
  uploader: string | null;
  extractor: string | null;
  is_playlist: boolean;
  is_direct_image: boolean;
  entries: PlaylistEntry[];
}

export interface SearchResult {
  id: string;
  title: string;
  uploader: string | null;
  duration: number | null;
  duration_string: string | null;
  thumbnail: string | null;
  url: string;
}

export interface TrackQuery {
  id: string;
  title: string;
  uploader?: string | null;
}

export interface TrackExistStatus {
  id: string;
  exists: boolean;
  matched_file?: string | null;
}

export interface LibraryEntryState {
  exists: boolean;
  matched_file?: string | null;
}
