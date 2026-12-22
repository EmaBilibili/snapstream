import {
  cancelDownload as cancelLocalDownloadIpc,
  cancelRemoteDownload as cancelRemoteDownloadIpc,
  getRemoteDownloads,
  listenDownloadProgress,
  openPathInFileManager,
  sendRemoteDownload as sendRemoteDownloadIpc,
  startDownload as startLocalDownloadIpc
} from "$lib/ipc/client";
import type {
  DownloadItem,
  DownloadMode,
  DownloadProgressEvent,
  DownloadStatus,
  QueueFilter
} from "$lib/types";
import { extractErrorMessage, truncateText } from "$lib/utils/format";
import { readStorageJson, removeStorage, writeStorageJson } from "$lib/utils/storage";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { settings } from "./settings.svelte";
import { toast } from "./toast.svelte";

const HISTORY_KEY = "snapstream_history_v2";
const LEGACY_HISTORY_KEY = "snapstream_history";
const MAX_HISTORY_ITEMS = 60;
const REMOTE_POLL_MS = 1200;

export function isActiveStatus(status: DownloadStatus): boolean {
  return status === "queued" || status === "downloading" || status === "processing";
}

function generateId(prefix: string): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `${prefix}_${Date.now()}_${rand}`;
}

function sanitizeStoredItem(raw: Partial<DownloadItem>): DownloadItem | null {
  if (!raw.id || !raw.url || !raw.title) return null;
  const status: DownloadStatus =
    raw.status &&
    ["queued", "downloading", "processing", "finished", "skipped", "cancelled", "error"].includes(
      raw.status
    )
      ? raw.status
      : "error";

  const mode: DownloadMode =
    raw.mode === "audio" || raw.mode === "image" || raw.mode === "video" ? raw.mode : "audio";

  return {
    id: raw.id,
    url: raw.url,
    title: raw.title,
    thumbnail: raw.thumbnail ?? null,
    mode,
    quality: raw.quality ?? (mode === "audio" ? "mp3" : "best"),
    percent: typeof raw.percent === "number" ? raw.percent : 0,
    speed: raw.speed ?? "",
    eta: raw.eta ?? "",
    status,
    isRemote: Boolean(raw.isRemote),
    remoteHost: raw.remoteHost,
    outputPath: raw.outputPath,
    filename: raw.filename,
    errorMsg: raw.errorMsg,
    skippedReason: raw.skippedReason,
    createdAt: typeof raw.createdAt === "number" ? raw.createdAt : Date.now()
  };
}

class DownloadsStore {
  items = $state<DownloadItem[]>([]);
  filter = $state<QueueFilter>("all");
  isSendingRemote = $state(false);

  private unlistenProgress: UnlistenFn | null = null;
  private remotePollTimer: ReturnType<typeof setInterval> | null = null;
  private isPollingRemote = false;
  private onTrackFinishedCallback: ((key: string, matchedFile?: string | null) => void) | null =
    null;

  activeItems = $derived(this.items.filter((item) => isActiveStatus(item.status)));
  activeCount = $derived(this.activeItems.length);
  completedCount = $derived(
    this.items.filter((item) => item.status === "finished" || item.status === "skipped").length
  );
  errorCount = $derived(
    this.items.filter((item) => item.status === "error" || item.status === "cancelled").length
  );

  filteredItems = $derived.by(() => {
    switch (this.filter) {
      case "active":
        return this.items.filter((i) => isActiveStatus(i.status));
      case "completed":
        return this.items.filter((i) => i.status === "finished" || i.status === "skipped");
      case "errors":
        return this.items.filter((i) => i.status === "error" || i.status === "cancelled");
      default:
        return this.items;
    }
  });

  setOnTrackFinished(cb: (key: string, matchedFile?: string | null) => void): void {
    this.onTrackFinishedCallback = cb;
  }

  private loadHistory(): void {
    const rawList =
      readStorageJson<Partial<DownloadItem>[]>(HISTORY_KEY, []) ||
      readStorageJson<Partial<DownloadItem>[]>(LEGACY_HISTORY_KEY, []);

    const recovered: DownloadItem[] = [];
    let recoveredCount = 0;

    for (const entry of rawList) {
      const item = sanitizeStoredItem(entry);
      if (!item) continue;
      // Recover stuck active local downloads left over from a previous session
      if (!item.isRemote && isActiveStatus(item.status)) {
        item.status = "error";
        item.speed = "";
        item.eta = "";
        item.errorMsg = "Interrumpida al cerrar la aplicación";
        recoveredCount += 1;
      }
      recovered.push(item);
    }

    this.items = recovered;
    if (recoveredCount > 0) {
      this.saveHistory();
    }
    this.syncRemotePolling();
  }

  private saveHistory(): void {
    // Always preserve active items when trimming completed history
    const active = this.items.filter((i) => isActiveStatus(i.status));
    const inactive = this.items.filter((i) => !isActiveStatus(i.status));
    const remainingBudget = Math.max(0, MAX_HISTORY_ITEMS - active.length);
    const trimmed = [...active, ...inactive.slice(0, remainingBudget)];
    writeStorageJson(HISTORY_KEY, trimmed);
  }

  async init(): Promise<void> {
    this.loadHistory();
    try {
      this.unlistenProgress = await listenDownloadProgress((payload) => {
        this.applyProgressEvent(payload);
      });
    } catch {
      // Ignore in non-Tauri browser preview
    }
  }

  destroy(): void {
    if (this.unlistenProgress) {
      this.unlistenProgress();
      this.unlistenProgress = null;
    }
    this.stopRemotePolling();
  }

  getLatestForUrl(url: string, mode: DownloadMode): DownloadItem | undefined {
    return this.items.find((d) => d.url === url && d.mode === mode);
  }

  private applyProgressEvent(payload: DownloadProgressEvent): void {
    const idx = this.items.findIndex((d) => d.id === payload.id);
    if (idx === -1) return;

    const current = this.items[idx];
    const next: DownloadItem = {
      ...current,
      percent: typeof payload.percent === "number" ? payload.percent : current.percent,
      speed: payload.speed ?? current.speed,
      eta: payload.eta ?? current.eta,
      status: payload.status,
      outputPath: payload.output_path ?? current.outputPath,
      filename: payload.filename ?? current.filename,
      errorMsg:
        payload.error_message ??
        (payload.status === "error" ? (payload.filename ?? current.errorMsg) : current.errorMsg),
      skippedReason: payload.skipped_reason ?? current.skippedReason
    };

    const updated = [...this.items];
    updated[idx] = next;
    this.items = updated;

    if (payload.status === "finished" || payload.status === "skipped") {
      this.saveHistory();
      this.onTrackFinishedCallback?.(next.url, next.outputPath);
      const label = truncateText(next.title, 34);
      if (payload.status === "skipped") {
        toast.info(`Omitida (ya en biblioteca): ${label}`);
      } else {
        toast.success(`Descarga completada: ${label}`);
      }
    } else if (payload.status === "error") {
      this.saveHistory();
      toast.error(next.errorMsg || `Error descargando ${truncateText(next.title, 30)}`);
    } else if (payload.status === "cancelled") {
      this.saveHistory();
      toast.info(`Cancelada: ${truncateText(next.title, 32)}`);
    }
  }

  async startLocal(params: {
    url: string;
    title: string;
    thumbnail: string | null;
    mode: DownloadMode;
    quality: string;
    silent?: boolean;
  }): Promise<DownloadItem> {
    const id = generateId("dl");
    const newItem: DownloadItem = {
      id,
      url: params.url,
      title: params.title,
      thumbnail: params.thumbnail,
      mode: params.mode,
      quality: params.quality,
      percent: 0,
      speed: "",
      eta: "",
      status: "queued",
      isRemote: false,
      createdAt: Date.now()
    };

    this.items = [newItem, ...this.items];
    this.saveHistory();
    if (!params.silent) {
      toast.info(`En cola: ${truncateText(params.title, 34)}`);
    }

    try {
      await startLocalDownloadIpc({
        id,
        url: params.url,
        title: params.title,
        outputDir: settings.downloadDir,
        mode: params.mode,
        quality: params.quality,
        thumbnailUrl: params.thumbnail
      });
    } catch (err: unknown) {
      const msg = extractErrorMessage(err);
      this.patchItem(id, { status: "error", errorMsg: msg, speed: "", eta: "" });
      this.saveHistory();
      toast.error(`Error al iniciar: ${msg}`);
    }

    return newItem;
  }

  async startRemote(params: {
    url: string;
    title: string;
    thumbnail: string | null;
    mode: DownloadMode;
    quality: string;
    pcIp?: string;
    silent?: boolean;
  }): Promise<{ ok: boolean; needsConfig?: boolean }> {
    const host = (params.pcIp ?? settings.remotePcIp).trim().replace(/\/+$/, "");
    if (!host) {
      toast.warning("Configura la IP de tu PC remota primero");
      return { ok: false, needsConfig: true };
    }

    const token = settings.remoteToken.trim() || undefined;
    const tempId = generateId("remote");
    this.isSendingRemote = true;

    const draftItem: DownloadItem = {
      id: tempId,
      url: params.url,
      title: params.title,
      thumbnail: params.thumbnail,
      mode: params.mode,
      quality: params.quality,
      percent: 0,
      speed: "Remoto",
      eta: "",
      status: "queued",
      isRemote: true,
      remoteHost: host,
      createdAt: Date.now()
    };

    this.items = [draftItem, ...this.items];
    this.saveHistory();

    try {
      const accepted = await sendRemoteDownloadIpc(
        host,
        {
          id: tempId,
          url: params.url,
          title: params.title,
          mode: params.mode,
          quality: params.quality,
          thumbnail: params.thumbnail
        },
        token
      );
      if (accepted?.id && accepted.id !== tempId) {
        this.patchItem(tempId, { id: accepted.id, status: "queued" });
      }
      this.saveHistory();
      this.syncRemotePolling();
      if (!params.silent) {
        toast.success(`Enviado a PC (${host}): ${truncateText(params.title, 30)}`);
      }
      return { ok: true };
    } catch (err: unknown) {
      const msg = extractErrorMessage(err);
      this.patchItem(tempId, { status: "error", errorMsg: msg, speed: "", eta: "" });
      this.saveHistory();
      toast.error(`Error enviando a PC: ${msg}`);
      return { ok: false };
    } finally {
      this.isSendingRemote = false;
    }
  }

  async cancel(id: string): Promise<void> {
    const item = this.items.find((d) => d.id === id);
    if (!item || !isActiveStatus(item.status)) return;

    try {
      if (item.isRemote) {
        const host = item.remoteHost || settings.remotePcIp.trim();
        if (!host) {
          toast.error("No se conoce el host remoto para cancelar");
          return;
        }
        const ok = await cancelRemoteDownloadIpc(
          host,
          item.id,
          settings.remoteToken.trim() || undefined
        );
        if (ok) {
          this.patchItem(id, { status: "cancelled", speed: "", eta: "" });
          this.saveHistory();
          this.syncRemotePolling();
          toast.info(`Cancelada en PC: ${truncateText(item.title, 30)}`);
        } else {
          toast.warning("La tarea remota ya no está activa");
        }
      } else {
        const ok = await cancelLocalDownloadIpc(item.id);
        if (ok) {
          this.patchItem(id, { status: "cancelled", speed: "", eta: "" });
          this.saveHistory();
          toast.info(`Cancelada: ${truncateText(item.title, 30)}`);
        } else {
          toast.warning("La tarea ya no se encuentra en ejecución");
        }
      }
    } catch (err: unknown) {
      toast.error(`No se pudo cancelar: ${extractErrorMessage(err)}`);
    }
  }

  async retry(item: DownloadItem): Promise<void> {
    if (item.isRemote) {
      await this.startRemote({
        url: item.url,
        title: item.title,
        thumbnail: item.thumbnail,
        mode: item.mode,
        quality: item.quality,
        pcIp: item.remoteHost || settings.remotePcIp
      });
    } else {
      await this.startLocal({
        url: item.url,
        title: item.title,
        thumbnail: item.thumbnail,
        mode: item.mode,
        quality: item.quality
      });
    }
  }

  remove(id: string): void {
    const item = this.items.find((d) => d.id === id);
    if (!item) return;
    if (isActiveStatus(item.status)) {
      void this.cancel(id);
    }
    this.items = this.items.filter((d) => d.id !== id);
    this.saveHistory();
    this.syncRemotePolling();
  }

  clearCompleted(): void {
    const before = this.items.length;
    this.items = this.items.filter((d) => isActiveStatus(d.status));
    if (this.items.length !== before) {
      this.saveHistory();
      toast.info("Historial completado limpiado");
    }
  }

  clearAll(): void {
    this.items = [];
    removeStorage(HISTORY_KEY);
    removeStorage(LEGACY_HISTORY_KEY);
    this.stopRemotePolling();
    toast.info("Cola vaciada");
  }

  async openItem(item: DownloadItem): Promise<void> {
    if (item.isRemote) {
      toast.info("Este archivo está almacenado en tu PC remota");
      return;
    }
    const target = item.outputPath || settings.downloadDir;
    if (!target) {
      toast.warning("No hay una ruta disponible para abrir");
      return;
    }
    try {
      await openPathInFileManager(target);
    } catch (err: unknown) {
      toast.error(`No se pudo abrir la ubicación: ${extractErrorMessage(err)}`);
    }
  }

  private patchItem(id: string, patch: Partial<DownloadItem>): void {
    const idx = this.items.findIndex((d) => d.id === id);
    if (idx === -1) return;
    const updated = [...this.items];
    updated[idx] = { ...updated[idx], ...patch };
    this.items = updated;
  }

  private syncRemotePolling(): void {
    const hasActiveRemote = this.items.some((i) => i.isRemote && isActiveStatus(i.status));
    if (hasActiveRemote && this.remotePollTimer === null) {
      this.remotePollTimer = setInterval(() => {
        void this.pollRemoteStatuses();
      }, REMOTE_POLL_MS);
    } else if (!hasActiveRemote && this.remotePollTimer !== null) {
      this.stopRemotePolling();
    }
  }

  private stopRemotePolling(): void {
    if (this.remotePollTimer !== null) {
      clearInterval(this.remotePollTimer);
      this.remotePollTimer = null;
    }
  }

  private async pollRemoteStatuses(): Promise<void> {
    if (this.isPollingRemote) return;
    const activeRemote = this.items.filter((i) => i.isRemote && isActiveStatus(i.status));
    if (activeRemote.length === 0) {
      this.stopRemotePolling();
      return;
    }

    const hosts = Array.from(
      new Set(
        activeRemote
          .map((i) => (i.remoteHost || settings.remotePcIp).trim())
          .filter((h) => h.length > 0)
      )
    );

    if (hosts.length === 0) return;

    this.isPollingRemote = true;
    try {
      const token = settings.remoteToken.trim() || undefined;
      for (const host of hosts) {
        try {
          const remoteList = await getRemoteDownloads(host, token);
          let changed = false;
          const byId = new Map(remoteList.map((r) => [r.id, r]));

          const nextItems = this.items.map((item) => {
            if (!item.isRemote) return item;
            if ((item.remoteHost || settings.remotePcIp).trim() !== host) return item;
            const match = byId.get(item.id);
            if (!match) return item;

            const wasActive = isActiveStatus(item.status);
            const updated: DownloadItem = {
              ...item,
              percent: match.percent,
              speed: match.speed,
              eta: match.eta,
              status: match.status,
              outputPath: match.output_path ?? item.outputPath,
              errorMsg: match.error_message ?? item.errorMsg,
              skippedReason: match.skipped_reason ?? item.skippedReason
            };

            if (
              updated.status !== item.status ||
              Math.abs(updated.percent - item.percent) >= 0.5 ||
              updated.speed !== item.speed
            ) {
              changed = true;
            }

            if (wasActive && !isActiveStatus(updated.status)) {
              const short = truncateText(updated.title, 32);
              if (updated.status === "finished") {
                this.onTrackFinishedCallback?.(updated.url, updated.outputPath);
                toast.success(`Completada en PC: ${short}`);
              } else if (updated.status === "skipped") {
                this.onTrackFinishedCallback?.(updated.url, updated.outputPath);
                toast.info(`Omitida en PC: ${short}`);
              } else if (updated.status === "error") {
                toast.error(`Error en PC: ${updated.errorMsg || short}`);
              } else if (updated.status === "cancelled") {
                toast.info(`Cancelada en PC: ${short}`);
              }
            }

            return updated;
          });

          if (changed) {
            this.items = nextItems;
            this.saveHistory();
          }
        } catch {
          // Transient poll failure: keep polling silently until host responds or user cancels
        }
      }
    } finally {
      this.isPollingRemote = false;
      this.syncRemotePolling();
    }
  }
}

export const downloads = new DownloadsStore();
