import {
  checkLatestRelease,
  checkNativeUpdate,
  getAppVersion,
  relaunchApp,
  type NativeUpdateHandle
} from "$lib/ipc/client";
import type { NativeUpdateState, PlatformOs, ReleaseInfo } from "$lib/types";
import { extractErrorMessage } from "$lib/utils/format";
import { isNewerVersion } from "$lib/utils/semver";
import { toast } from "./toast.svelte";

export interface RecommendedAsset {
  label: string;
  url: string;
  kind: "apk" | "appimage" | "deb" | "rpm" | "exe" | "msi" | "release";
}

class UpdaterStore {
  currentVersion = $state("0.6.4");
  latestRelease = $state<ReleaseInfo | null>(null);
  isChecking = $state(false);
  updateError = $state<string | null>(null);
  showModal = $state(false);
  private resolvedOsState = $state<PlatformOs | undefined>(undefined);

  nativeState = $state<NativeUpdateState>({
    available: false,
    downloading: false,
    installing: false,
    progress: 0,
    error: null
  });

  private nativeHandle: NativeUpdateHandle | null = null;

  hasUpdate = $derived.by(() => {
    if (this.nativeState.available) return true;
    if (!this.latestRelease) return false;
    return (
      isNewerVersion(this.latestRelease.tag_name, this.currentVersion) &&
      this.isReleaseReadyForOs(this.resolvedOsState, this.latestRelease)
    );
  });

  async init(): Promise<void> {
    this.currentVersion = await getAppVersion();
  }

  private resolveOs(os?: PlatformOs): PlatformOs | undefined {
    if (os) return os;
    if (typeof navigator !== "undefined" && /android/i.test(navigator.userAgent)) {
      return "android";
    }
    return undefined;
  }

  isReleaseReadyForOs(os: PlatformOs | undefined, release: ReleaseInfo): boolean {
    const resolvedOs = this.resolveOs(os);
    if (resolvedOs === "android") {
      return Boolean(release.apk_url);
    }
    return true;
  }

  getRecommendedAsset(os: PlatformOs | undefined, release: ReleaseInfo): RecommendedAsset {
    const resolvedOs = this.resolveOs(os);
    if (resolvedOs === "android" && release.apk_url) {
      return { label: "Descargar APK (Android)", url: release.apk_url, kind: "apk" };
    }
    if (resolvedOs === "windows") {
      if (release.exe_url) {
        return { label: "Descargar instalador (.exe)", url: release.exe_url, kind: "exe" };
      }
      if (release.msi_url) {
        return { label: "Descargar instalador (.msi)", url: release.msi_url, kind: "msi" };
      }
    }
    if (resolvedOs === "linux") {
      if (release.appimage_url) {
        return { label: "Descargar AppImage (Linux)", url: release.appimage_url, kind: "appimage" };
      }
      if (release.deb_url) {
        return { label: "Descargar paquete .deb", url: release.deb_url, kind: "deb" };
      }
      if (release.rpm_url) {
        return { label: "Descargar paquete .rpm", url: release.rpm_url, kind: "rpm" };
      }
    }
    return { label: "Abrir en GitHub Releases", url: release.html_url, kind: "release" };
  }

  getSecondaryAssets(release: ReleaseInfo, primaryUrl: string): RecommendedAsset[] {
    const candidates: RecommendedAsset[] = [];
    if (release.appimage_url && release.appimage_url !== primaryUrl) {
      candidates.push({ label: "Linux AppImage", url: release.appimage_url, kind: "appimage" });
    }
    if (release.deb_url && release.deb_url !== primaryUrl) {
      candidates.push({ label: "Linux .deb", url: release.deb_url, kind: "deb" });
    }
    if (release.rpm_url && release.rpm_url !== primaryUrl) {
      candidates.push({ label: "Linux .rpm", url: release.rpm_url, kind: "rpm" });
    }
    if (release.exe_url && release.exe_url !== primaryUrl) {
      candidates.push({ label: "Windows .exe", url: release.exe_url, kind: "exe" });
    }
    if (release.msi_url && release.msi_url !== primaryUrl) {
      candidates.push({ label: "Windows .msi", url: release.msi_url, kind: "msi" });
    }
    if (release.apk_url && release.apk_url !== primaryUrl) {
      candidates.push({ label: "Android APK", url: release.apk_url, kind: "apk" });
    }
    return candidates;
  }

  async check(openModal = true, os?: PlatformOs): Promise<void> {
    if (this.isChecking) return;
    this.isChecking = true;
    this.updateError = null;
    this.resolvedOsState = this.resolveOs(os);

    try {
      const [nativeResult, releaseResult] = await Promise.allSettled([
        checkNativeUpdate(this.resolvedOsState),
        checkLatestRelease()
      ]);

      if (nativeResult.status === "fulfilled" && nativeResult.value) {
        this.nativeHandle = nativeResult.value;
        this.nativeState = {
          available: true,
          version: nativeResult.value.version,
          body: nativeResult.value.body,
          date: nativeResult.value.date,
          downloading: false,
          installing: false,
          progress: 0,
          error: null
        };
      } else {
        this.nativeHandle = null;
        this.nativeState = {
          available: false,
          downloading: false,
          installing: false,
          progress: 0,
          error: null
        };
      }

      if (releaseResult.status === "fulfilled") {
        this.latestRelease = releaseResult.value;
      } else if (!this.nativeState.available) {
        this.updateError = extractErrorMessage(releaseResult.reason);
      }

      if (this.latestRelease || this.nativeState.available) {
        if (openModal) {
          this.showModal = true;
        } else if (this.hasUpdate) {
          toast.info("Nueva versión de SnapStream disponible");
        }
      } else {
        toast.warning("No se pudo comprobar actualizaciones");
        if (openModal) this.showModal = true;
      }
    } finally {
      this.isChecking = false;
    }
  }

  async installNativeUpdate(): Promise<void> {
    if (!this.nativeHandle || this.nativeState.downloading || this.nativeState.installing) return;
    this.nativeState = {
      ...this.nativeState,
      downloading: true,
      installing: false,
      progress: 0,
      error: null
    };

    try {
      await this.nativeHandle.downloadAndInstall((percent) => {
        this.nativeState = { ...this.nativeState, progress: percent };
      });
      this.nativeState = {
        ...this.nativeState,
        downloading: false,
        installing: true,
        progress: 100
      };
      toast.success("Actualización instalada. Reiniciando…");
      const relaunched = await relaunchApp();
      if (!relaunched) {
        this.nativeState = {
          ...this.nativeState,
          installing: false,
          error: "Actualización instalada. Reinicia SnapStream manualmente para aplicarla."
        };
      }
    } catch (err: unknown) {
      const msg = extractErrorMessage(err);
      this.nativeState = {
        ...this.nativeState,
        downloading: false,
        installing: false,
        error: msg
      };
      toast.error(`Error instalando actualización: ${msg}`);
    }
  }

  closeModal(): void {
    this.showModal = false;
  }
}

export const updater = new UpdaterStore();
