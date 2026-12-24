import type { CustomMetadata } from "./discover";

export type DownloadMode = "video" | "audio" | "image";

export type DownloadStatus =
  | "queued"
  | "downloading"
  | "processing"
  | "pending_sync"
  | "finished"
  | "skipped"
  | "cancelled"
  | "error";

export type DownloadTarget = "local" | "remote";

export interface DownloadItem {
  id: string;
  url: string;
  title: string;
  thumbnail: string | null;
  mode: DownloadMode;
  quality: string;
  percent: number;
  speed: string;
  eta: string;
  status: DownloadStatus;
  isRemote: boolean;
  fromRemoteClient?: boolean;
  remoteHost?: string;
  outputPath?: string;
  filename?: string;
  errorMsg?: string;
  skippedReason?: string;
  customMetadata?: CustomMetadata;
  createdAt: number;
}

export interface DownloadProgressEvent {
  id: string;
  percent: number;
  speed: string;
  eta: string;
  status: DownloadStatus;
  output_path?: string | null;
  filename?: string | null;
  error_message?: string | null;
  skipped_reason?: string | null;
}

export interface StartDownloadArgs {
  id: string;
  url: string;
  title: string;
  outputDir: string;
  mode: DownloadMode;
  quality: string;
  thumbnailUrl: string | null;
  customArtist?: string;
  customTitle?: string;
  customAlbum?: string;
}

export type QueueFilter = "all" | "active" | "completed" | "errors";
