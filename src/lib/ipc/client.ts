import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import type {
  DownloadProgressEvent,
  EnvironmentInfo,
  MediaMetadata,
  NavidromeScanResult,
  PingResponse,
  PlatformOs,
  ReleaseInfo,
  RemoteDownloadAccepted,
  RemoteDownloadPayload,
  RemoteDownloadStatus,
  SaveServerConfigArgs,
  SearchResult,
  ServerConfigView,
  ServerInfo,
  StartDownloadArgs,
  TrackExistStatus,
  TrackQuery,
  YtdlpUpdateResult
} from "$lib/types";
import { extractErrorMessage } from "$lib/utils/format";

export class IpcError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "IpcError";
    this.code = code;
  }
}

function normalizeError(err: unknown): IpcError {
  if (err instanceof IpcError) return err;
  if (typeof err === "object" && err !== null) {
    const rec = err as Record<string, unknown>;
    if (typeof rec.message === "string") {
      const code = typeof rec.code === "string" ? rec.code : "IPC_ERROR";
      return new IpcError(code, rec.message);
    }
  }
  return new IpcError("IPC_ERROR", extractErrorMessage(err));
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err: unknown) {
    throw normalizeError(err);
  }
}

/** 1. Real OS default download directory */
export function getDefaultDownloadDir(): Promise<string> {
  return call<string>("get_default_download_dir");
}

/** 2. Inspect host OS, yt-dlp, ffmpeg, and LAN server status */
export function checkEnvironment(): Promise<EnvironmentInfo> {
  return call<EnvironmentInfo>("check_environment");
}

/** 3. Update standalone yt-dlp binary inside app data dir */
export function updateYtdlp(): Promise<YtdlpUpdateResult> {
  return call<YtdlpUpdateResult>("update_ytdlp");
}

/** 4. Inspect single media URL or playlist */
export function getMediaInfo(url: string): Promise<MediaMetadata> {
  return call<MediaMetadata>("get_media_info", { url });
}

/** 5. Search YouTube Music tracks */
export function searchMusic(query: string): Promise<SearchResult[]> {
  return call<SearchResult[]>("search_music", { query });
}

/** 6. Start a local download job */
export function startDownload(args: StartDownloadArgs): Promise<string> {
  return call<string>("start_download", {
    id: args.id,
    url: args.url,
    title: args.title,
    outputDir: args.outputDir,
    mode: args.mode,
    quality: args.quality,
    thumbnailUrl: args.thumbnailUrl
  });
}

/** 7. Cancel an active local download job */
export function cancelDownload(id: string): Promise<boolean> {
  return call<boolean>("cancel_download", { id });
}

/** 8. Open file or folder in native OS file manager */
export function openPathInFileManager(path: string): Promise<void> {
  return call<void>("open_path_in_file_manager", { path });
}

/** 9. Check whether tracks already exist in a local directory */
export function checkTracksExist(
  targetDir: string,
  tracks: TrackQuery[]
): Promise<TrackExistStatus[]> {
  return call<TrackExistStatus[]>("check_tracks_exist", { targetDir, tracks });
}

/** 10. Fetch local LAN/Tailscale HTTP server info and token */
export function getServerInfo(): Promise<ServerInfo> {
  return call<ServerInfo>("get_server_info");
}

/** 11. Rotate the local server Bearer authentication token */
export function regenerateServerToken(): Promise<string> {
  return call<string>("regenerate_server_token");
}

/** 12. Ping a remote SnapStream PC instance */
export function pingRemoteServer(
  pcIp: string,
  token?: string,
  timeoutMs?: number
): Promise<PingResponse> {
  const args: Record<string, unknown> = { pcIp };
  if (token && token.trim()) args.token = token.trim();
  if (typeof timeoutMs === "number" && Number.isFinite(timeoutMs) && timeoutMs > 0) {
    args.timeoutMs = Math.round(timeoutMs);
  }
  return call<PingResponse>("ping_remote_server", args);
}

/** 13. Queue a download job on a remote SnapStream PC */
export function sendRemoteDownload(
  pcIp: string,
  item: RemoteDownloadPayload,
  token?: string
): Promise<RemoteDownloadAccepted> {
  const args: Record<string, unknown> = { pcIp, item };
  if (token && token.trim()) args.token = token.trim();
  return call<RemoteDownloadAccepted>("send_remote_download", args);
}

/** 14. Poll active/recent download statuses on a remote PC */
export function getRemoteDownloads(
  pcIp: string,
  token?: string
): Promise<RemoteDownloadStatus[]> {
  const args: Record<string, unknown> = { pcIp };
  if (token && token.trim()) args.token = token.trim();
  return call<RemoteDownloadStatus[]>("get_remote_downloads", args);
}

/** 15. Cancel an active download job on a remote PC */
export function cancelRemoteDownload(
  pcIp: string,
  id: string,
  token?: string
): Promise<boolean> {
  const args: Record<string, unknown> = { pcIp, id };
  if (token && token.trim()) args.token = token.trim();
  return call<boolean>("cancel_remote_download", args);
}

/** 16. Inspect a media URL through a remote PC */
export function getRemoteMediaInfo(
  pcIp: string,
  url: string,
  token?: string
): Promise<MediaMetadata> {
  const args: Record<string, unknown> = { pcIp, url };
  if (token && token.trim()) args.token = token.trim();
  return call<MediaMetadata>("get_remote_media_info", args);
}

/** 17. Search music through a remote PC */
export function searchRemoteMusic(
  pcIp: string,
  query: string,
  token?: string
): Promise<SearchResult[]> {
  const args: Record<string, unknown> = { pcIp, query };
  if (token && token.trim()) args.token = token.trim();
  return call<SearchResult[]>("search_remote_music", args);
}

/** 18. Check whether tracks already exist on a remote PC */
export function checkRemoteTracksExist(
  pcIp: string,
  tracks: TrackQuery[],
  token?: string
): Promise<TrackExistStatus[]> {
  const args: Record<string, unknown> = { pcIp, tracks };
  if (token && token.trim()) args.token = token.trim();
  return call<TrackExistStatus[]>("check_remote_tracks_exist", args);
}

/** 19. Check the latest GitHub Release metadata */
export function checkLatestRelease(): Promise<ReleaseInfo> {
  return call<ReleaseInfo>("check_latest_release");
}

/** 20. Read server destination, Navidrome, and SponsorBlock configuration */
export function getServerConfig(): Promise<ServerConfigView> {
  return call<ServerConfigView>("get_server_config");
}

/** 21. Persist server destination, Navidrome, SponsorBlock, lyrics, and notifications config */
export function saveServerConfig(args: SaveServerConfigArgs): Promise<ServerConfigView> {
  const payload: Record<string, unknown> = {};
  if (args.remoteDownloadDir !== undefined) payload.remoteDownloadDir = args.remoteDownloadDir;
  if (args.remoteVideoDir !== undefined) payload.remoteVideoDir = args.remoteVideoDir;
  if (args.publicUrl !== undefined) payload.publicUrl = args.publicUrl;
  if (args.navidromeUrl !== undefined) payload.navidromeUrl = args.navidromeUrl;
  if (args.navidromeUser !== undefined) payload.navidromeUser = args.navidromeUser;
  if (args.navidromePassword !== undefined) payload.navidromePassword = args.navidromePassword;
  if (args.sponsorblockEnabled !== undefined) payload.sponsorblockEnabled = args.sponsorblockEnabled;
  if (args.fetchLyrics !== undefined) payload.fetchLyrics = args.fetchLyrics;
  if (args.desktopNotifications !== undefined) {
    payload.desktopNotifications = args.desktopNotifications;
  }
  return call<ServerConfigView>("save_server_config", payload);
}

/** 22. Trigger an immediate Navidrome library rescan */
export function triggerNavidromeScan(): Promise<NavidromeScanResult> {
  return call<NavidromeScanResult>("trigger_navidrome_scan");
}

/** 23. Check whether desktop autostart-on-login is enabled */
export function getAutostartEnabled(): Promise<boolean> {
  return call<boolean>("get_autostart_enabled");
}

/** 24. Enable or disable desktop autostart-on-login (starts minimized in tray) */
export function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  return call<boolean>("set_autostart_enabled", { enabled });
}

/** 25. List active and recent remote downloads received by the local embedded server */
export function listLocalRemoteDownloads(): Promise<RemoteDownloadStatus[]> {
  return call<RemoteDownloadStatus[]>("list_local_remote_downloads");
}

/** 26. Auto-install FFmpeg + FFprobe (Windows) or return OS package manager instructions */
export function installFfmpeg(): Promise<string> {
  return call<string>("install_ffmpeg");
}

/** Event subscription: local download progress stream */
export function listenDownloadProgress(
  handler: (event: DownloadProgressEvent) => void
): Promise<UnlistenFn> {
  return listen<DownloadProgressEvent>("download-progress", (evt) => {
    handler(evt.payload);
  });
}

/** Event subscription: incoming remote download queued on local desktop server */
export function listenRemoteDownloadQueued(
  handler: (item: RemoteDownloadStatus) => void
): Promise<UnlistenFn> {
  return listen<RemoteDownloadStatus>("remote-download-queued", (evt) => {
    handler(evt.payload);
  });
}

/** Current application version via Tauri API, falling back for browser preview */
export async function getAppVersion(): Promise<string> {
  try {
    return await getVersion();
  } catch {
    return "0.5.0";
  }
}

export interface NativeUpdateHandle {
  version: string;
  body?: string;
  date?: string;
  downloadAndInstall: (onProgress?: (percent: number) => void) => Promise<void>;
}

/**
 * Gracefully checks the native Tauri desktop updater plugin.
 * Returns null when unsupported (e.g. Android, dev preview, missing signature/endpoint).
 */
export async function checkNativeUpdate(os?: PlatformOs): Promise<NativeUpdateHandle | null> {
  if (os === "android") return null;
  try {
    const updater = await import("@tauri-apps/plugin-updater");
    const update = await updater.check();
    if (!update) return null;

    return {
      version: update.version,
      body: update.body,
      date: update.date,
      downloadAndInstall: async (onProgress?: (percent: number) => void) => {
        let totalBytes = 0;
        let downloadedBytes = 0;
        await update.downloadAndInstall((event) => {
          if (event.event === "Started") {
            totalBytes = event.data.contentLength ?? 0;
            downloadedBytes = 0;
            onProgress?.(0);
          } else if (event.event === "Progress") {
            downloadedBytes += event.data.chunkLength;
            if (totalBytes > 0) {
              onProgress?.(Math.min(100, Math.round((downloadedBytes / totalBytes) * 100)));
            }
          } else if (event.event === "Finished") {
            onProgress?.(100);
          }
        });
      }
    };
  } catch {
    return null;
  }
}

/** Gracefully relaunches the desktop app after installing a native update */
export async function relaunchApp(): Promise<boolean> {
  try {
    const proc = await import("@tauri-apps/plugin-process");
    await proc.relaunch();
    return true;
  } catch {
    return false;
  }
}
