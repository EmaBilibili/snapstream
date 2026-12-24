import {
  checkEnvironment,
  getAutostartEnabled,
  getDefaultDownloadDir,
  getServerConfig,
  getServerInfo,
  installFfmpeg as installFfmpegIpc,
  pingRemoteServer,
  regenerateServerToken,
  saveServerConfig as saveServerConfigIpc,
  setAutostartEnabled,
  triggerNavidromeScan,
  updateYtdlp as updateYtdlpIpc
} from "$lib/ipc/client";
import type {
  ActiveRouteKind,
  DownloadTarget,
  EnvironmentInfo,
  NetworkPreset,
  SaveServerConfigArgs,
  ServerConfigView,
  ServerInfo
} from "$lib/types";
import { extractErrorMessage } from "$lib/utils/format";
import { readStorage, writeStorage } from "$lib/utils/storage";
import { toast } from "./toast.svelte";

const KEYS = {
  dir: "snapstream_dir",
  target: "snapstream_download_target",
  localIp: "snapstream_local_ip",
  publicUrl: "snapstream_public_url",
  tailscaleIp: "snapstream_tailscale_ip",
  preset: "snapstream_network_preset",
  remoteIp: "snapstream_remote_ip",
  remoteToken: "snapstream_remote_token",
  autoSendShare: "snapstream_auto_send_share"
} as const;

const ROUTE_CACHE_TTL_MS = 30_000;

interface RouteCandidate {
  kind: ActiveRouteKind;
  host: string;
  timeoutMs: number;
}

function normalizeHost(raw: string): string {
  return raw.trim().replace(/\/+$/, "");
}

function isNetworkPreset(value: string | null): value is NetworkPreset {
  return value === "auto" || value === "local" || value === "public" || value === "tailscale";
}

class SettingsStore {
  downloadDir = $state("");
  downloadTarget = $state<DownloadTarget>("local");
  remoteLocalIp = $state("");
  remotePublicUrl = $state("");
  remoteTailscaleIp = $state("");
  remoteNetworkPreset = $state<NetworkPreset>("auto");
  remotePcIp = $state("");
  activeRouteKind = $state<ActiveRouteKind | null>(null);
  remoteToken = $state("");
  remoteConnected = $state<boolean | null>(null);
  remoteAuthRequired = $state<boolean>(false);
  remoteAuthenticated = $state<boolean>(true);
  remoteVersion = $state<string | null>(null);
  isTestingRemote = $state(false);

  environment = $state<EnvironmentInfo | null>(null);
  isUpdatingYtdlp = $state(false);
  isInstallingFfmpeg = $state(false);
  serverInfo = $state<ServerInfo | null>(null);
  isRegeneratingToken = $state(false);

  serverConfig = $state<ServerConfigView | null>(null);
  isSavingServerConfig = $state(false);
  isScanningNavidrome = $state(false);
  autostartEnabled = $state(false);
  isTogglingAutostart = $state(false);
  private _autoSendSharedUrl = $state(false);

  get autoSendSharedUrl(): boolean {
    return this._autoSendSharedUrl;
  }

  set autoSendSharedUrl(value: boolean) {
    const next = Boolean(value);
    this._autoSendSharedUrl = next;
    writeStorage(KEYS.autoSendShare, next ? "1" : "0");
  }

  private remoteTestSeq = 0;
  private routeCacheHost = "";
  private routeCacheKind: ActiveRouteKind | null = null;
  private routeCacheExpiresAt = 0;
  private resolveInFlight: Promise<string> | null = null;

  get hasRemoteConfig(): boolean {
    return Boolean(
      this.remoteLocalIp.trim() ||
        this.remotePublicUrl.trim() ||
        this.remoteTailscaleIp.trim() ||
        this.remotePcIp.trim()
    );
  }

  get activePresetLabel(): string {
    if (this.remoteNetworkPreset === "auto") {
      if (this.activeRouteKind === "lan") return "Auto · LAN";
      if (this.activeRouteKind === "public") return "Auto · HTTPS";
      if (this.activeRouteKind === "tailscale") return "Auto · Tailscale";
      return "Automático";
    }
    if (this.remoteNetworkPreset === "public") return "HTTPS";
    if (this.remoteNetworkPreset === "tailscale") return "Tailscale";
    return "LAN";
  }

  get activeRouteBadgeLabel(): string | null {
    if (this.activeRouteKind === "lan") return "LAN";
    if (this.activeRouteKind === "public") return "HTTPS";
    if (this.activeRouteKind === "tailscale") return "Tailscale";
    if (this.remoteNetworkPreset === "local") return "LAN";
    if (this.remoteNetworkPreset === "public") return "HTTPS";
    if (this.remoteNetworkPreset === "tailscale") return "Tailscale";
    return null;
  }

  get preferredDisplayHost(): string {
    return (
      normalizeHost(this.remotePcIp) ||
      normalizeHost(this.remoteLocalIp) ||
      normalizeHost(this.remotePublicUrl) ||
      normalizeHost(this.remoteTailscaleIp)
    );
  }

  private getDirectHostForPreset(preset: Exclude<NetworkPreset, "auto">): string {
    if (preset === "public") return normalizeHost(this.remotePublicUrl);
    if (preset === "tailscale") return normalizeHost(this.remoteTailscaleIp);
    return normalizeHost(this.remoteLocalIp);
  }

  private getAutoCandidates(): RouteCandidate[] {
    const candidates: RouteCandidate[] = [];
    const lan = normalizeHost(this.remoteLocalIp);
    const pub = normalizeHost(this.remotePublicUrl);
    const ts = normalizeHost(this.remoteTailscaleIp);

    if (lan) candidates.push({ kind: "lan", host: lan, timeoutMs: 800 });
    if (pub) candidates.push({ kind: "public", host: pub, timeoutMs: 3500 });
    if (ts) candidates.push({ kind: "tailscale", host: ts, timeoutMs: 4000 });

    if (candidates.length === 0) {
      const legacy = normalizeHost(this.remotePcIp);
      if (legacy) {
        const kind: ActiveRouteKind = legacy.toLowerCase().startsWith("https://")
          ? "public"
          : "lan";
        candidates.push({
          kind,
          host: legacy,
          timeoutMs: kind === "public" ? 3500 : 1500
        });
      }
    }

    return candidates;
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
    this.remotePublicUrl = readStorage(KEYS.publicUrl) ?? "";
    this.remoteTailscaleIp = readStorage(KEYS.tailscaleIp) ?? "";

    const savedPreset = readStorage(KEYS.preset);
    if (isNetworkPreset(savedPreset)) {
      this.remoteNetworkPreset = savedPreset;
    } else {
      this.remoteNetworkPreset = "auto";
    }

    const savedIp = normalizeHost(readStorage(KEYS.remoteIp) ?? "");
    if (this.remoteNetworkPreset === "auto") {
      this.remotePcIp =
        savedIp ||
        normalizeHost(this.remoteLocalIp) ||
        normalizeHost(this.remotePublicUrl) ||
        normalizeHost(this.remoteTailscaleIp);
      this.activeRouteKind = null;
    } else {
      const direct = this.getDirectHostForPreset(this.remoteNetworkPreset);
      this.remotePcIp = direct || savedIp;
      this.activeRouteKind =
        this.remoteNetworkPreset === "local" ? "lan" : this.remoteNetworkPreset;
    }

    this.remoteToken = readStorage(KEYS.remoteToken) ?? "";
    const savedAutoSend = readStorage(KEYS.autoSendShare);
    this._autoSendSharedUrl = savedAutoSend === "1" || savedAutoSend === "true";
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

    await Promise.allSettled([
      this.refreshEnvironment(),
      this.refreshServerInfo(),
      this.refreshServerConfig(),
      this.refreshAutostart()
    ]);

    if (this.hasRemoteConfig) {
      if (this.remoteNetworkPreset === "auto") {
        void this.resolveActiveRemoteHost(true);
      } else if (this.remotePcIp.trim()) {
        void this.testRemoteConnection(this.remotePcIp, this.remoteToken, true);
      }
    }
  }

  invalidateRemoteRoute(): void {
    this.routeCacheHost = "";
    this.routeCacheKind = null;
    this.routeCacheExpiresAt = 0;
  }

  async resolveActiveRemoteHost(forceProbe = false): Promise<string> {
    if (this.remoteNetworkPreset !== "auto") {
      const direct = this.getDirectHostForPreset(this.remoteNetworkPreset);
      this.remotePcIp = direct;
      this.activeRouteKind =
        this.remoteNetworkPreset === "local" ? "lan" : this.remoteNetworkPreset;
      return direct;
    }

    if (!forceProbe && this.routeCacheHost && Date.now() < this.routeCacheExpiresAt) {
      this.remotePcIp = this.routeCacheHost;
      this.activeRouteKind = this.routeCacheKind;
      return this.routeCacheHost;
    }

    if (this.resolveInFlight) {
      return this.resolveInFlight;
    }

    const candidates = this.getAutoCandidates();
    if (candidates.length === 0) {
      this.invalidateRemoteRoute();
      this.activeRouteKind = null;
      return "";
    }

    const token = this.remoteToken.trim() || undefined;
    const reqId = ++this.remoteTestSeq;
    this.isTestingRemote = true;

    const probePromise = (async (): Promise<string> => {
      try {
        for (const candidate of candidates) {
          try {
            const res = await pingRemoteServer(candidate.host, token, candidate.timeoutMs);
            if (reqId === this.remoteTestSeq) {
              this.remotePcIp = candidate.host;
              this.activeRouteKind = candidate.kind;
              this.remoteConnected = true;
              this.remoteAuthRequired = res.auth_required;
              this.remoteAuthenticated = res.authenticated;
              this.remoteVersion = res.version;
              writeStorage(KEYS.remoteIp, candidate.host);
            }
            this.routeCacheHost = candidate.host;
            this.routeCacheKind = candidate.kind;
            this.routeCacheExpiresAt = Date.now() + ROUTE_CACHE_TTL_MS;
            return candidate.host;
          } catch {
            // Candidate failed or timed out — try next route in priority order
          }
        }

        this.invalidateRemoteRoute();
        if (reqId === this.remoteTestSeq) {
          this.remoteConnected = false;
          this.remoteVersion = null;
          this.activeRouteKind = null;
        }
        return "";
      } finally {
        if (reqId === this.remoteTestSeq) {
          this.isTestingRemote = false;
        }
        this.resolveInFlight = null;
      }
    })();

    this.resolveInFlight = probePromise;
    return probePromise;
  }

  async refreshEnvironment(): Promise<void> {
    try {
      this.environment = await checkEnvironment();
    } catch {
      // Ignore in non-Tauri browser preview
    }
  }

  async checkEnvironment(): Promise<void> {
    return this.refreshEnvironment();
  }

  async refreshServerInfo(): Promise<void> {
    try {
      this.serverInfo = await getServerInfo();
    } catch {
      // Ignore in non-Tauri browser preview
    }
  }

  async refreshServerConfig(): Promise<void> {
    try {
      this.serverConfig = await getServerConfig();
    } catch {
      // Ignore in non-Tauri browser preview
    }
  }

  async refreshAutostart(): Promise<void> {
    if (this.environment?.os === "android") return;
    try {
      this.autostartEnabled = await getAutostartEnabled();
    } catch {
      // Ignore on unsupported platforms or browser preview
    }
  }

  async toggleAutostart(): Promise<void> {
    if (this.isTogglingAutostart || this.environment?.os === "android") return;
    this.isTogglingAutostart = true;
    const next = !this.autostartEnabled;
    try {
      this.autostartEnabled = await setAutostartEnabled(next);
      toast.success(
        this.autostartEnabled
          ? "Inicio automático activado (iniciará minimizado en bandeja)"
          : "Inicio automático desactivado"
      );
    } catch (err: unknown) {
      toast.error(`No se pudo actualizar el inicio automático: ${extractErrorMessage(err)}`);
    } finally {
      this.isTogglingAutostart = false;
    }
  }

  async saveServerConfig(args: SaveServerConfigArgs): Promise<boolean> {
    if (this.isSavingServerConfig) return false;
    this.isSavingServerConfig = true;
    try {
      const updated = await saveServerConfigIpc(args);
      this.serverConfig = updated;
      if (this.serverInfo) {
        this.serverInfo = {
          ...this.serverInfo,
          default_remote_dir: updated.effective_remote_dir
        };
      }
      toast.success("Configuración del servidor guardada");
      return true;
    } catch (err: unknown) {
      toast.error(`Error guardando configuración: ${extractErrorMessage(err)}`);
      return false;
    } finally {
      this.isSavingServerConfig = false;
    }
  }

  async runNavidromeScan(): Promise<boolean> {
    if (this.isScanningNavidrome) return false;
    this.isScanningNavidrome = true;
    try {
      const result = await triggerNavidromeScan();
      if (result.ok) {
        toast.success(result.message || "Escaneo de Navidrome iniciado");
        return true;
      }
      toast.warning(result.message || "Navidrome no pudo iniciar el escaneo");
      return false;
    } catch (err: unknown) {
      toast.error(`Error escaneando Navidrome: ${extractErrorMessage(err)}`);
      return false;
    } finally {
      this.isScanningNavidrome = false;
    }
  }

  async runYtdlpUpdate(): Promise<void> {
    if (this.isUpdatingYtdlp) return;
    this.isUpdatingYtdlp = true;
    try {
      const result = await updateYtdlpIpc();
      toast.success(
        result.message || (result.updated ? "yt-dlp actualizado" : "yt-dlp ya está al día")
      );
      await this.refreshEnvironment();
    } catch (err: unknown) {
      toast.error(`Error actualizando yt-dlp: ${extractErrorMessage(err)}`);
    } finally {
      this.isUpdatingYtdlp = false;
    }
  }

  async runFfmpegInstall(): Promise<void> {
    if (this.isInstallingFfmpeg) return;
    this.isInstallingFfmpeg = true;
    try {
      const msg = await installFfmpegIpc();
      toast.success(msg || "FFmpeg instalado correctamente");
      await this.checkEnvironment();
    } catch (err: unknown) {
      toast.error(extractErrorMessage(err));
    } finally {
      this.isInstallingFfmpeg = false;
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
    return target === "remote" && !this.hasRemoteConfig;
  }

  selectPreset(preset: NetworkPreset): void {
    this.remoteNetworkPreset = preset;
    this.invalidateRemoteRoute();
    writeStorage(KEYS.preset, preset);

    if (preset === "auto") {
      this.activeRouteKind = null;
      if (this.hasRemoteConfig) {
        void this.resolveActiveRemoteHost(true);
      } else {
        this.remoteConnected = null;
      }
      return;
    }

    const ip = this.getDirectHostForPreset(preset);
    this.remotePcIp = ip;
    this.activeRouteKind = preset === "local" ? "lan" : preset;
    writeStorage(KEYS.remoteIp, ip);
    if (ip) {
      void this.testRemoteConnection(ip, this.remoteToken);
    } else {
      this.remoteConnected = null;
    }
  }

  saveRemoteConfig(config: {
    localIp: string;
    publicUrl?: string;
    tailscaleIp: string;
    preset: NetworkPreset;
    token: string;
  }): void {
    const localIp = normalizeHost(config.localIp);
    const publicUrl = normalizeHost(config.publicUrl ?? "");
    const tailscaleIp = normalizeHost(config.tailscaleIp);
    const token = config.token.trim();

    this.remoteLocalIp = localIp;
    this.remotePublicUrl = publicUrl;
    this.remoteTailscaleIp = tailscaleIp;
    this.remoteNetworkPreset = config.preset;
    this.remoteToken = token;
    this.invalidateRemoteRoute();

    const activeIp =
      config.preset === "auto"
        ? localIp || publicUrl || tailscaleIp
        : config.preset === "public"
          ? publicUrl
          : config.preset === "tailscale"
            ? tailscaleIp
            : localIp;

    this.remotePcIp = activeIp;
    this.activeRouteKind =
      config.preset === "auto"
        ? null
        : config.preset === "local"
          ? "lan"
          : config.preset;

    writeStorage(KEYS.localIp, localIp);
    writeStorage(KEYS.publicUrl, publicUrl);
    writeStorage(KEYS.tailscaleIp, tailscaleIp);
    writeStorage(KEYS.preset, config.preset);
    writeStorage(KEYS.remoteIp, activeIp);
    writeStorage(KEYS.remoteToken, token);

    const hasAnyEndpoint = Boolean(localIp || publicUrl || tailscaleIp);
    if (hasAnyEndpoint) {
      this.downloadTarget = "remote";
      writeStorage(KEYS.target, "remote");
      if (config.preset === "auto") {
        toast.success("Guardado en modo Automático (LAN → HTTPS → Tailscale)");
        void this.resolveActiveRemoteHost(true);
      } else {
        const label =
          config.preset === "public"
            ? "HTTPS"
            : config.preset === "tailscale"
              ? "Tailscale"
              : "LAN";
        toast.success(activeIp ? `Guardado: ${label} (${activeIp})` : `Perfil ${label} guardado`);
        if (activeIp) {
          void this.testRemoteConnection(activeIp, token);
        } else {
          this.remoteConnected = null;
        }
      }
    } else {
      this.remoteConnected = null;
      toast.info("Configuración remota guardada");
    }
  }

  async testRemoteConnection(
    ipToTest?: string,
    tokenToTest?: string,
    silent = false,
    timeoutMs?: number
  ): Promise<{
    ok: boolean;
    authRequired: boolean;
    authenticated: boolean;
    version?: string;
    error?: string;
  }> {
    const rawIp = normalizeHost(ipToTest ?? this.remotePcIp);
    if (!rawIp) {
      if (!silent) toast.warning("Ingresa una dirección IP o dominio primero");
      return { ok: false, authRequired: false, authenticated: false, error: "IP vacía" };
    }
    const token = (tokenToTest ?? this.remoteToken).trim() || undefined;
    const reqId = ++this.remoteTestSeq;
    this.isTestingRemote = true;
    try {
      const res = await pingRemoteServer(rawIp, token, timeoutMs);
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
