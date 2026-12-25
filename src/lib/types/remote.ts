import type { DownloadMode, DownloadStatus } from "./download";

export type NetworkInterfaceKind = "lan" | "tailscale" | "other";

export type NetworkPreset = "auto" | "local" | "public" | "tailscale";

export type ActiveRouteKind = "lan" | "public" | "tailscale";

export interface ServerConfigView {
  remote_download_dir: string | null;
  effective_remote_dir: string;
  remote_video_dir: string | null;
  effective_remote_video_dir: string;
  public_url: string | null;
  navidrome_url: string | null;
  navidrome_user: string | null;
  has_navidrome_password: boolean;
  navidrome_configured: boolean;
  sponsorblock_enabled: boolean;
  fetch_lyrics: boolean;
  desktop_notifications: boolean;
  discover_country: string;
  followed_artists: string[];
  muted_artists: string[];
  dismissed_discover_ids?: string[];
  max_concurrent_downloads: number;
  rate_limit: string | null;
  organize_by_artist_album: boolean;
  apply_replaygain: boolean;
  cookies_browser?: string | null;
}

export interface SaveServerConfigArgs {
  remoteDownloadDir?: string | null;
  remoteVideoDir?: string | null;
  publicUrl?: string | null;
  navidromeUrl?: string | null;
  navidromeUser?: string | null;
  navidromePassword?: string | null;
  sponsorblockEnabled?: boolean;
  fetchLyrics?: boolean;
  desktopNotifications?: boolean;
  discoverCountry?: string;
  maxConcurrentDownloads?: number;
  rateLimit?: string | null;
  organizeByArtistAlbum?: boolean;
  applyReplaygain?: boolean;
  cookiesBrowser?: string;
}

export interface NavidromeScanResult {
  ok: boolean;
  message: string;
}

export interface NetworkInterfaceInfo {
  name: string;
  ip: string;
  kind: NetworkInterfaceKind;
}

export interface ServerInfo {
  ip: string;
  ips: NetworkInterfaceInfo[];
  port: number;
  token: string;
  running: boolean;
  version: string;
  default_remote_dir: string;
}

export interface PingResponse {
  status: string;
  app: string;
  version: string;
  auth_required: boolean;
  authenticated: boolean;
}

export interface RemoteDownloadPayload {
  id?: string;
  url: string;
  title: string;
  mode: DownloadMode;
  quality: string;
  thumbnail: string | null;
  custom_artist?: string | null;
  custom_title?: string | null;
  custom_album?: string | null;
}

export interface RemoteDownloadAccepted {
  id: string;
  status: string;
}

export interface RemoteDownloadStatus {
  id: string;
  title: string;
  url: string;
  mode: DownloadMode;
  quality: string;
  thumbnail: string | null;
  percent: number;
  speed: string;
  eta: string;
  status: DownloadStatus;
  output_path: string | null;
  error_message: string | null;
  skipped_reason: string | null;
}
