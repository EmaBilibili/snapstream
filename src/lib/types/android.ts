export interface SnapStreamAndroidBridge {
  consumePendingShare(): string;
  consumePendingPairingUri(): string;
}

export interface AndroidSharePayload {
  url: string;
  text: string;
}

declare global {
  interface Window {
    __SNAPSTREAM_ANDROID__?: SnapStreamAndroidBridge;
  }
}
