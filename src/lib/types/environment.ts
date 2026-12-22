export type PlatformOs = "linux" | "windows" | "macos" | "android";

export interface EnvironmentInfo {
  os: PlatformOs;
  ytdlp_found: boolean;
  ytdlp_path: string | null;
  ytdlp_version: string | null;
  ffmpeg_found: boolean;
  ffmpeg_path: string | null;
  server_running: boolean;
  server_port: number;
}

export interface YtdlpUpdateResult {
  updated: boolean;
  version: string | null;
  message: string;
}
