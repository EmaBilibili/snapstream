export interface ReleaseInfo {
  tag_name: string;
  name: string;
  published_at?: string | null;
  body: string | null;
  html_url: string;
  apk_url: string | null;
  appimage_url: string | null;
  deb_url: string | null;
  rpm_url: string | null;
  exe_url: string | null;
  msi_url: string | null;
}

export interface NativeUpdateState {
  available: boolean;
  version?: string;
  body?: string;
  date?: string;
  downloading: boolean;
  installing: boolean;
  progress: number;
  error: string | null;
}
