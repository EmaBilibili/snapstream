import {
  checkEnvironment,
  getDefaultDownloadDir,
  getServerInfo,
  pingRemoteServer,
  regenerateServerToken,
  updateYtdlp as updateYtdlpIpc
} from "$lib/ipc/client";
import type {
  DownloadTarget,
  EnvironmentInfo,
  NetworkPreset,
  ServerInfo
} from "$lib/types";
import { extractErrorMessage } from "$lib/utils/format";
import { readStorage, writeStorage } from "$lib/utils/storage";
import { toast } from "./toast.svelte";

const KEYS = {
  dir: "snapstream_dir",
  target: "snapstream_download_target",
  localIp: "snapstream_local_ip",
  tailscaleIp: "snapstream_tailscale_ip",
  preset: "snapstream_network_preset",
  remoteIp: "snapstream_remote_ip",
  remoteToken: "snapstream_remote_token"
} as const;

class SettingsStore {
  downloadDir = $state("");
  downloadTarget = $state<DownloadTarget>("local");
  remoteLocalIp = $state("");
  remoteTailscaleIp = $state("");
  remoteNetworkPreset = $state<NetworkPreset>("local");
  remotePcIp = $state("");
  remoteToken = $state("");
  remoteConnected = $state<boolean | null>(null);
  remoteAuthRequired = $state<boolean>(false);
  remoteAuthenticated = $state<boolean>(true);
  remoteVersion = $state<string | null>(null);
  isTestingRemote = $state(false);

  environment = $state<EnvironmentInfo | null>(null);
  isUpdatingYtdlp = $state(false);
  serverInfo = $state<ServerInfo | null>(null);
  isRegeneratingToken = $state(false);

  private remoteTestSeq = 0;

  get hasRemoteConfig(): boolean {
    return this.remotePcIp.trim().length > 0;
  }

  get activePresetLabel(): string {
    return this.remoteNetworkPreset === "tailscale" ? "Tailscale" : "LAN";
  }

  loadFromStorage(): void {
    const savedDir = readStorage(KEYS.dir);
    if (savedDir && !savedDir.startsWith("~")) {
      this.downloadDir = savedDir;
    }

    const savedTarget = readStorage(KEYS.target);
    if (savedTarget === "local" || savedTarget === "remote") {
      this.downloadTarget = savedTarget;
    }

    this.remoteLocalIp = readStorage(KEYS.localIp) ?? "";
    this.remoteTailscaleIp = readStorage(KEYS.tailscaleIp) ?? "";

    const savedPreset = readStorage(KEYS.preset);
    if (savedPreset === "local" || savedPreset === "tailscale") {
      this.remoteNetworkPreset = savedPreset;
    }

    const savedIp = readStorage(KEYS.remoteIp) ?? "";
    if (savedIp) {
      this.remotePcIp = savedIp;
    } else {
      this.remotePcIp =
        this.remoteNetworkPreset === "tailscale"
          ? this.remoteTailscaleIp
          : this.remoteLocalIp;
    }

    this.remoteToken = readStorage(KEYS.remoteToken) ?? "";
  }

  async init(): Promise<void> {
    this.loadFromStorage();

    // Always resolve real OS downloads directory if unset
    if (!this.downloadDir) {
      try {
        const dir = await getDefaultDownloadDir();
        if (dir) {
          this.downloadDir = dir;
        }
      } catch {
        // Leave empty until user picks or backend resolves
      }
    }

    await Promise.allSettled([this.refreshEnvironment(), this.refreshServerInfo()]);

    if (this.remotePcIp.trim()) {
      void this.testRemoteConnection(this.remotePcIp, this.remoteToken, true);
    }
  }

  async refreshEnvironment(): Promise<void> {
    try {
      this.environment = await checkEnvironment();
    } catch {
      // Ignore in non-Tauri browser preview
    }
  }

  async refreshServerInfo(): Promise<void> {
    try {
      this.serverInfo = await getServerInfo();
    } catch {
      // Ignore in non-Tauri browser preview
    }
  }

  async runYtdlpUpdate(): Promise<void> {
    if (this.isUpdatingYtdlp) return;
    this.isUpdatingYtdlp = true;
    try {
      const result = await updateYtdlpIpc();
      toast.success(result.message || (result.updated ? "yt-dlp actualizado" : "yt-dlp ya está al día"));
      await this.refreshEnvironment();
    } catch (err: unknown) {
      toast.error(`Error actualizando yt-dlp: ${extractErrorMessage(err)}`);
    } finally {
      this.isUpdatingYtdlp = false;
    }
  }

  async rotateServerToken(): Promise<void> {
    if (this.isRegeneratingToken) return;
    this.isRegeneratingToken = true;
    try {
      const newToken = await regenerateServerToken();
      if (this.serverInfo) {
        this.serverInfo = { ...this.serverInfo, token: newToken };
      }
      toast.success("Token de servidor regenerado");
    } catch (err: unknown) {
      toast.error(`No se pudo regenerar el token: ${extractErrorMessage(err)}`);
    } finally {
      this.isRegeneratingToken = false;
    }
  }

  setDownloadDir(dir: string): void {
    const clean = dir.trim();
    if (!clean) return;
    this.downloadDir = clean;
    writeStorage(KEYS.dir, clean);
  }

  setTarget(target: DownloadTarget): boolean {
    this.downloadTarget = target;
    writeStorage(KEYS.target, target);
    return target === "remote" && !this.remotePcIp.trim();
  }

  selectPreset(preset: NetworkPreset): void {
    this.remoteNetworkPreset = preset;
    const ip = preset === "tailscale" ? this.remoteTailscaleIp.trim() : this.remoteLocalIp.trim();
    this.remotePcIp = ip;
    writeStorage(KEYS.preset, preset);
    writeStorage(KEYS.remoteIp, ip);
    if (ip) {
      void this.testRemoteConnection(ip, this.remoteToken);
    } else {
      this.remoteConnected = null;
    }
  }

  saveRemoteConfig(config: {
    localIp: string;
    tailscaleIp: string;
    preset: NetworkPreset;
    token: string;
  }): void {
    const localIp = config.localIp.trim().replace(/\/+$/, "");
    const tailscaleIp = config.tailscaleIp.trim().replace(/\/+$/, "");
    const token = config.token.trim();
    const activeIp = config.preset === "tailscale" ? tailscaleIp : localIp;

    this.remoteLocalIp = localIp;
    this.remoteTailscaleIp = tailscaleIp;
    this.remoteNetworkPreset = config.preset;
    this.remotePcIp = activeIp;
    this.remoteToken = token;

    writeStorage(KEYS.localIp, localIp);
    writeStorage(KEYS.tailscaleIp, tailscaleIp);
    writeStorage(KEYS.preset, config.preset);
    writeStorage(KEYS.remoteIp, activeIp);
    writeStorage(KEYS.remoteToken, token);

    if (activeIp) {
      this.downloadTarget = "remote";
      writeStorage(KEYS.target, "remote");
      toast.success(
        `Guardado: ${config.preset === "tailscale" ? "Tailscale" : "LAN"} (${activeIp})`
      );
      void this.testRemoteConnection(activeIp, token);
    } else {
      this.remoteConnected = null;
      toast.info("Configuración remota guardada");
    }
  }

  async testRemoteConnection(
    ipToTest?: string,
    tokenToTest?: string,
    silent = false
  ): Promise<{ ok: boolean; authRequired: boolean; authenticated: boolean; version?: string; error?: string }> {
    const rawIp = (ipToTest ?? this.remotePcIp).trim().replace(/\/+$/, "");
    if (!rawIp) {
      if (!silent) toast.warning("Ingresa una dirección IP o dominio primero");
      return { ok: false, authRequired: false, authenticated: false, error: "IP vacía" };
    }
    const token = (tokenToTest ?? this.remoteToken).trim() || undefined;
    const reqId = ++this.remoteTestSeq;
    this.isTestingRemote = true;
    try {
      const res = await pingRemoteServer(rawIp, token);
      if (reqId !== this.remoteTestSeq) {
        return {
          ok: true,
          authRequired: res.auth_required,
          authenticated: res.authenticated,
          version: res.version
        };
      }
      this.remoteConnected = true;
      this.remoteAuthRequired = res.auth_required;
      this.remoteAuthenticated = res.authenticated;
      this.remoteVersion = res.version;

      if (!silent) {
        if (res.auth_required && !res.authenticated) {
          toast.warning(`Conectado a ${rawIp}, pero el token Bearer no es válido`);
        } else {
          toast.success(`Conectado a ${rawIp} (SnapStream v${res.version})`);
        }
      }
      return {
        ok: true,
        authRequired: res.auth_required,
        authenticated: res.authenticated,
        version: res.version
      };
    } catch (err: unknown) {
      const msg = extractErrorMessage(err);
      if (reqId === this.remoteTestSeq) {
        this.remoteConnected = false;
        this.remoteVersion = null;
      }
      if (!silent) {
        toast.error(`Error conectando a ${rawIp}: ${msg}`);
      }
      return { ok: false, authRequired: false, authenticated: false, error: msg };
    } finally {
      if (reqId === this.remoteTestSeq) {
        this.isTestingRemote = false;
      }
    }
  }
}

export const settings = new SettingsStore();
