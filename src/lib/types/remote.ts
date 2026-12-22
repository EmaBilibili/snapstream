import type { DownloadMode, DownloadStatus } from "./download";

export type NetworkInterfaceKind = "lan" | "tailscale" | "other";

export type NetworkPreset = "local" | "tailscale";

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
