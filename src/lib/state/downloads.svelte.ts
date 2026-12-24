import {
  cancelDownload as cancelLocalDownloadIpc,
  cancelRemoteDownload as cancelRemoteDownloadIpc,
  getRemoteDownloads,
  listenDownloadProgress,
  listenRemoteDownloadQueued,
  listLocalRemoteDownloads,
  openPathInFileManager,
  sendRemoteDownload as sendRemoteDownloadIpc,
  startDownload as startLocalDownloadIpc
} from "$lib/ipc/client";
import type {
  CustomMetadata,
  DownloadItem,
  DownloadMode,
  DownloadProgressEvent,
  DownloadStatus,
  DownloadTarget,
  PlaylistEntry,
  QueueFilter,
  RemoteDownloadStatus
} from "$lib/types";
import { extractErrorMessage, isNetworkOrTimeoutError, truncateText } from "$lib/utils/format";
import { readStorageJson, removeStorage, writeStorageJson } from "$lib/utils/storage";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { settings } from "./settings.svelte";
import { toast } from "./toast.svelte";

const HISTORY_KEY = "snapstream_history_v2";
const LEGACY_HISTORY_KEY = "snapstream_history";
const OUTBOX_KEY = "snapstream_outbox_v1";
const MAX_HISTORY_ITEMS = 60;

const LAN_POLL_MS = 1500;
const REMOTE_POLL_MS = 4000;
const MAX_POLL_BACKOFF_MS = 25_000;
const OUTBOX_BACKOFF_MS = [3_000, 8_000, 20_000, 45_000, 120_000, 300_000] as const;

const VALID_STATUSES: ReadonlySet<string> = new Set([
  "queued",
  "downloading",
  "processing",
  "pending_sync",
  "finished",
  "skipped",
  "cancelled",
  "error"
]);

export interface OutboxEntry {
  id: string;
  url: string;
  title: string;
  thumbnail: string | null;
  mode: DownloadMode;
  quality: string;
  customMetadata?: CustomMetadata;
  attempts: number;
  nextRetryAt: number;
  createdAt: number;
}

function sanitizeCustomMetadata(raw?: CustomMetadata | null): CustomMetadata | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const artist = typeof raw.artist === "string" ? raw.artist.trim() : "";
  const title = typeof raw.title === "string" ? raw.title.trim() : "";
  const album = typeof raw.album === "string" ? raw.album.trim() : "";
  if (!artist && !title && !album) return undefined;
  const result: CustomMetadata = {};
  if (artist) result.artist = artist;
  if (title) result.title = title;
  if (album) result.album = album;
  return result;
}

export function isActiveStatus(status: DownloadStatus): boolean {
  return status === "queued" || status === "downloading" || status === "processing";
}

function isPinnedStatus(status: DownloadStatus): boolean {
  return isActiveStatus(status) || status === "pending_sync";
}

function backoffDelay(attempts: number): number {
  const idx = Math.min(Math.max(0, attempts - 1), OUTBOX_BACKOFF_MS.length - 1);
  return OUTBOX_BACKOFF_MS[idx];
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
    raw.status && VALID_STATUSES.has(raw.status) ? raw.status : "error";

  const mode: DownloadMode =
    raw.mode === "audio" || raw.mode === "image" || raw.mode === "video" ? raw.mode : "audio";

  return {
    id: raw.id,
    url: raw.url,
    title: raw.title,
    thumbnail: raw.thumbnail ?? null,
    mode,
    quality: raw.quality ?? (mode === "audio" ? "opus" : "best"),
    percent: typeof raw.percent === "number" ? raw.percent : 0,
    speed: raw.speed ?? "",
    eta: raw.eta ?? "",
    status,
    isRemote: Boolean(raw.isRemote),
    fromRemoteClient: Boolean(raw.fromRemoteClient),
    remoteHost: raw.remoteHost,
    outputPath: raw.outputPath,
    filename: raw.filename,
    errorMsg: raw.errorMsg,
    skippedReason: raw.skippedReason,
    customMetadata: sanitizeCustomMetadata(raw.customMetadata),
    createdAt: typeof raw.createdAt === "number" ? raw.createdAt : Date.now()
  };
}

function sanitizeOutboxEntry(raw: Partial<OutboxEntry>): OutboxEntry | null {
  if (!raw.id || !raw.url || !raw.title) return null;
  const mode: DownloadMode =
    raw.mode === "audio" || raw.mode === "image" || raw.mode === "video" ? raw.mode : "audio";
  return {
    id: raw.id,
    url: raw.url,
    title: raw.title,
    thumbnail: raw.thumbnail ?? null,
    mode,
    quality: raw.quality ?? (mode === "audio" ? "opus" : "best"),
    customMetadata: sanitizeCustomMetadata(raw.customMetadata),
    attempts: typeof raw.attempts === "number" && raw.attempts >= 0 ? raw.attempts : 0,
    nextRetryAt: typeof raw.nextRetryAt === "number" ? raw.nextRetryAt : Date.now(),
    createdAt: typeof raw.createdAt === "number" ? raw.createdAt : Date.now()
  };
}

class DownloadsStore {
  items = $state<DownloadItem[]>([]);
  outbox = $state<OutboxEntry[]>([]);
  filter = $state<QueueFilter>("all");
  isSendingRemote = $state(false);
  isFlushingOutbox = $state(false);
  isRetryingFailed = $state(false);

  private unlistenProgress: UnlistenFn | null = null;
  private unlistenRemoteQueued: UnlistenFn | null = null;
  private remotePollTimer: ReturnType<typeof setTimeout> | null = null;
  private outboxTimer: ReturnType<typeof setTimeout> | null = null;
  private isPollingRemote = false;
  private consecutivePollErrors = 0;
  private listenersAttached = false;
  private onTrackFinishedCallback: ((key: string, matchedFile?: string | null) => void) | null =
    null;

  activeItems = $derived(this.items.filter((item) => isActiveStatus(item.status)));
  pendingSyncItems = $derived(this.items.filter((item) => item.status === "pending_sync"));
  activeCount = $derived(this.activeItems.length);
  pendingSyncCount = $derived(this.pendingSyncItems.length);
  completedCount = $derived(
    this.items.filter((item) => item.status === "finished" || item.status === "skipped").length
  );
  errorCount = $derived(
    this.items.filter((item) => item.status === "error" || item.status === "cancelled").length
  );
  failedCount = $derived(this.items.filter((item) => item.status === "error").length);

  filteredItems = $derived.by(() => {
    switch (this.filter) {
      case "active":
        return this.items.filter((i) => isPinnedStatus(i.status));
      case "completed":
        return this.items.filter((i) => i.status === "finished" || i.status === "skipped");
      case "errors":
        return this.items.filter((i) => i.status === "error" || i.status === "cancelled");
      default:
        return this.items;
    }
  });

  private readonly handleOnline = (): void => {
    settings.invalidateRemoteRoute();
    if (this.outbox.length > 0) {
      void this.flushOutboxNow(true);
    }
    this.scheduleRemotePoll(0);
  };

  private readonly handleVisibilityChange = (): void => {
    if (typeof document === "undefined") return;
    if (document.hidden) {
      this.stopRemotePolling();
      return;
    }
    if (this.outbox.length > 0) {
      void this.flushOutboxNow(true);
    }
    this.consecutivePollErrors = 0;
    this.scheduleRemotePoll(0);
  };

  setOnTrackFinished(cb: (key: string, matchedFile?: string | null) => void): void {
    this.onTrackFinishedCallback = cb;
  }

  private loadOutbox(): void {
    const raw = readStorageJson<Partial<OutboxEntry>[]>(OUTBOX_KEY, []);
    const entries: OutboxEntry[] = [];
    for (const entry of raw) {
      const clean = sanitizeOutboxEntry(entry);
      if (clean) entries.push(clean);
    }
    this.outbox = entries;
  }

  private saveOutbox(): void {
    if (this.outbox.length === 0) {
      removeStorage(OUTBOX_KEY);
    } else {
      writeStorageJson(OUTBOX_KEY, this.outbox);
    }
  }

  private enqueueOutbox(entry: OutboxEntry): void {
    const filtered = this.outbox.filter((e) => e.id !== entry.id);
    this.outbox = [...filtered, entry];
    this.saveOutbox();
    this.scheduleOutboxRetry();
  }

  private removeFromOutbox(id: string): void {
    const before = this.outbox.length;
    this.outbox = this.outbox.filter((e) => e.id !== id);
    if (this.outbox.length !== before) {
      this.saveOutbox();
    }
    if (this.outbox.length === 0) {
      this.stopOutboxTimer();
    }
  }

  private stopOutboxTimer(): void {
    if (this.outboxTimer !== null) {
      clearTimeout(this.outboxTimer);
      this.outboxTimer = null;
    }
  }

  private scheduleOutboxRetry(): void {
    this.stopOutboxTimer();
    if (this.outbox.length === 0) return;

    const earliest = this.outbox.reduce(
      (min, entry) => Math.min(min, entry.nextRetryAt),
      Number.POSITIVE_INFINITY
    );
    const delayMs = Math.max(500, earliest - Date.now());
    this.outboxTimer = setTimeout(() => {
      this.outboxTimer = null;
      void this.flushOutboxNow(false);
    }, delayMs);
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
    this.loadOutbox();

    // Ensure every outbox entry has a visible pending_sync card
    const existingIds = new Set(this.items.map((i) => i.id));
    const missingCards: DownloadItem[] = [];
    for (const entry of this.outbox) {
      if (!existingIds.has(entry.id)) {
        missingCards.push({
          id: entry.id,
          url: entry.url,
          title: entry.title,
          thumbnail: entry.thumbnail,
          mode: entry.mode,
          quality: entry.quality,
          percent: 0,
          speed: "Esperando red",
          eta: "",
          status: "pending_sync",
          isRemote: true,
          remoteHost: settings.preferredDisplayHost || undefined,
          createdAt: entry.createdAt
        });
      }
    }
    if (missingCards.length > 0) {
      this.items = [...missingCards, ...this.items];
      recoveredCount += missingCards.length;
    }

    if (recoveredCount > 0) {
      this.saveHistory();
    }

    this.syncRemotePolling();
    if (this.outbox.length > 0) {
      this.scheduleOutboxRetry();
    }
  }

  private saveHistory(): void {
    // Always preserve active and pending_sync items when trimming completed history
    const pinned = this.items.filter((i) => isPinnedStatus(i.status));
    const inactive = this.items.filter((i) => !isPinnedStatus(i.status));
    const remainingBudget = Math.max(0, MAX_HISTORY_ITEMS - pinned.length);
    const trimmed = [...pinned, ...inactive.slice(0, remainingBudget)];
    writeStorageJson(HISTORY_KEY, trimmed);
  }

  private isAndroidClient(): boolean {
    if (settings.environment?.os === "android") return true;
    return typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);
  }

  private remoteStatusToLocalItem(entry: RemoteDownloadStatus): DownloadItem {
    return {
      id: entry.id,
      url: entry.url,
      title: entry.title,
      thumbnail: entry.thumbnail,
      mode: entry.mode,
      quality: entry.quality,
      percent: typeof entry.percent === "number" ? entry.percent : 0,
      speed: entry.speed ?? "",
      eta: entry.eta ?? "",
      status: entry.status,
      isRemote: false,
      fromRemoteClient: true,
      outputPath: entry.output_path ?? undefined,
      errorMsg: entry.error_message ?? undefined,
      skippedReason: entry.skipped_reason ?? undefined,
      createdAt: Date.now()
    };
  }

  private upsertIncomingRemoteJob(entry: RemoteDownloadStatus, notify: boolean): void {
    const idx = this.items.findIndex((d) => d.id === entry.id);
    if (idx !== -1) {
      const current = this.items[idx];
      const updated = [...this.items];
      updated[idx] = {
        ...current,
        percent: typeof entry.percent === "number" ? entry.percent : current.percent,
        speed: entry.speed ?? current.speed,
        eta: entry.eta ?? current.eta,
        status: entry.status,
        isRemote: false,
        fromRemoteClient: true,
        outputPath: entry.output_path ?? current.outputPath,
        errorMsg: entry.error_message ?? current.errorMsg,
        skippedReason: entry.skipped_reason ?? current.skippedReason
      };
      this.items = updated;
      this.saveHistory();
      return;
    }

    const mapped = this.remoteStatusToLocalItem(entry);
    this.items = [mapped, ...this.items];
    this.saveHistory();
    if (notify) {
      toast.info(`Descarga remota recibida: ${truncateText(entry.title, 32)}`);
    }
  }

  private async hydrateLocalRemoteDownloads(): Promise<void> {
    if (this.isAndroidClient()) return;
    try {
      const incoming = await listLocalRemoteDownloads();
      if (!incoming || incoming.length === 0) return;

      const byId = new Map<string, RemoteDownloadStatus>(incoming.map((r) => [r.id, r]));
      let changed = false;

      const updatedExisting = this.items.map((item) => {
        const live = byId.get(item.id);
        if (!live) return item;
        byId.delete(item.id);
        changed = true;
        return {
          ...item,
          percent: typeof live.percent === "number" ? live.percent : item.percent,
          speed: live.speed ?? item.speed,
          eta: live.eta ?? item.eta,
          status: live.status,
          isRemote: false,
          fromRemoteClient: true,
          outputPath: live.output_path ?? item.outputPath,
          errorMsg: live.error_message ?? item.errorMsg,
          skippedReason: live.skipped_reason ?? item.skippedReason
        };
      });

      const missing: DownloadItem[] = [];
      for (const entry of incoming) {
        if (byId.has(entry.id)) {
          missing.push(this.remoteStatusToLocalItem(entry));
        }
      }

      if (missing.length > 0 || changed) {
        this.items = [...missing, ...updatedExisting];
        this.saveHistory();
      }
    } catch {
      // Ignore in non-Tauri browser preview or if server isn't running
    }
  }

  async init(): Promise<void> {
    this.loadHistory();
    if (!this.listenersAttached && typeof window !== "undefined") {
      window.addEventListener("online", this.handleOnline);
      if (typeof document !== "undefined") {
        document.addEventListener("visibilitychange", this.handleVisibilityChange);
      }
      this.listenersAttached = true;
    }
    try {
      this.unlistenProgress = await listenDownloadProgress((payload) => {
        this.applyProgressEvent(payload);
      });
    } catch {
      // Ignore in non-Tauri browser preview
    }
    if (!this.isAndroidClient()) {
      try {
        this.unlistenRemoteQueued = await listenRemoteDownloadQueued((item) => {
          this.upsertIncomingRemoteJob(item, true);
        });
      } catch {
        // Ignore in non-Tauri browser preview
      }
      await this.hydrateLocalRemoteDownloads();
    }
  }

  destroy(): void {
    if (this.unlistenProgress) {
      this.unlistenProgress();
      this.unlistenProgress = null;
    }
    if (this.unlistenRemoteQueued) {
      this.unlistenRemoteQueued();
      this.unlistenRemoteQueued = null;
    }
    if (this.listenersAttached && typeof window !== "undefined") {
      window.removeEventListener("online", this.handleOnline);
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", this.handleVisibilityChange);
      }
      this.listenersAttached = false;
    }
    this.stopRemotePolling();
    this.stopOutboxTimer();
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
    customMetadata?: CustomMetadata;
    silent?: boolean;
  }): Promise<DownloadItem> {
    const id = generateId("dl");
    const customMetadata = sanitizeCustomMetadata(params.customMetadata);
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
      customMetadata,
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
        thumbnailUrl: params.thumbnail,
        customArtist: customMetadata?.artist,
        customTitle: customMetadata?.title,
        customAlbum: customMetadata?.album
      });
    } catch (err: unknown) {
      const msg = extractErrorMessage(err);
      this.patchItem(id, { status: "error", errorMsg: msg, speed: "", eta: "" });
      this.saveHistory();
      toast.error(`Error al iniciar: ${msg}`);
    }

    return newItem;
  }

  private queuePendingSync(
    id: string,
    params: {
      url: string;
      title: string;
      thumbnail: string | null;
      mode: DownloadMode;
      quality: string;
      customMetadata?: CustomMetadata;
    },
    attempts: number,
    silent?: boolean
  ): void {
    const nextRetryAt = Date.now() + backoffDelay(attempts);
    this.patchItem(id, {
      status: "pending_sync",
      speed: "Esperando red",
      eta: "",
      errorMsg: undefined
    });
    this.enqueueOutbox({
      id,
      url: params.url,
      title: params.title,
      thumbnail: params.thumbnail,
      mode: params.mode,
      quality: params.quality,
      customMetadata: sanitizeCustomMetadata(params.customMetadata),
      attempts,
      nextRetryAt,
      createdAt: Date.now()
    });
    this.saveHistory();
    if (!silent) {
      toast.info(`Sin red: "${truncateText(params.title, 28)}" guardada para sincronizar`);
    }
  }

  async startRemote(params: {
    url: string;
    title: string;
    thumbnail: string | null;
    mode: DownloadMode;
    quality: string;
    customMetadata?: CustomMetadata;
    pcIp?: string;
    silent?: boolean;
  }): Promise<{ ok: boolean; needsConfig?: boolean; queuedOffline?: boolean }> {
    if (!params.pcIp?.trim() && !settings.hasRemoteConfig) {
      toast.warning("Configura la IP o dominio de tu PC remota primero");
      return { ok: false, needsConfig: true };
    }

    const tempId = generateId("remote");
    const customMetadata = sanitizeCustomMetadata(params.customMetadata);
    const displayHost =
      params.pcIp?.trim().replace(/\/+$/, "") || settings.preferredDisplayHost || undefined;
    const token = settings.remoteToken.trim() || undefined;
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
      remoteHost: displayHost,
      customMetadata,
      createdAt: Date.now()
    };

    this.items = [draftItem, ...this.items];
    this.saveHistory();

    try {
      let host =
        params.pcIp?.trim().replace(/\/+$/, "") || (await settings.resolveActiveRemoteHost());

      if (!host) {
        this.queuePendingSync(tempId, params, 1, params.silent);
        return { ok: false, queuedOffline: true };
      }

      const payload = {
        id: tempId,
        url: params.url,
        title: params.title,
        mode: params.mode,
        quality: params.quality,
        thumbnail: params.thumbnail,
        custom_artist: customMetadata?.artist ?? null,
        custom_title: customMetadata?.title ?? null,
        custom_album: customMetadata?.album ?? null
      };

      try {
        const accepted = await sendRemoteDownloadIpc(host, payload, token);
        this.patchItem(tempId, {
          id: accepted?.id || tempId,
          status: "queued",
          speed: "Remoto",
          eta: "",
          remoteHost: host,
          errorMsg: undefined
        });
        this.consecutivePollErrors = 0;
        this.saveHistory();
        this.syncRemotePolling();
        if (!params.silent) {
          toast.success(`Enviado a PC (${host}): ${truncateText(params.title, 30)}`);
        }
        return { ok: true };
      } catch (err: unknown) {
        if (isNetworkOrTimeoutError(err) && !params.pcIp?.trim() && settings.remoteNetworkPreset === "auto") {
          settings.invalidateRemoteRoute();
          const retryHost = await settings.resolveActiveRemoteHost(true);
          if (retryHost && retryHost !== host) {
            host = retryHost;
            const accepted = await sendRemoteDownloadIpc(host, payload, token);
            this.patchItem(tempId, {
              id: accepted?.id || tempId,
              status: "queued",
              speed: "Remoto",
              eta: "",
              remoteHost: host,
              errorMsg: undefined
            });
            this.consecutivePollErrors = 0;
            this.saveHistory();
            this.syncRemotePolling();
            if (!params.silent) {
              toast.success(`Enviado a PC (${host}): ${truncateText(params.title, 30)}`);
            }
            return { ok: true };
          }
        }
        throw err;
      }
    } catch (err: unknown) {
      if (isNetworkOrTimeoutError(err)) {
        settings.invalidateRemoteRoute();
        this.queuePendingSync(tempId, params, 1, params.silent);
        return { ok: false, queuedOffline: true };
      }
      const msg = extractErrorMessage(err);
      this.patchItem(tempId, { status: "error", errorMsg: msg, speed: "", eta: "" });
      this.saveHistory();
      toast.error(`Error enviando a PC: ${msg}`);
      return { ok: false };
    } finally {
      this.isSendingRemote = false;
    }
  }

  private async dispatchExistingOutboxEntry(entry: OutboxEntry, host: string): Promise<"synced" | "network-error" | "fatal-error"> {
    const token = settings.remoteToken.trim() || undefined;
    try {
      const accepted = await sendRemoteDownloadIpc(
        host,
        {
          id: entry.id,
          url: entry.url,
          title: entry.title,
          mode: entry.mode,
          quality: entry.quality,
          thumbnail: entry.thumbnail,
          custom_artist: entry.customMetadata?.artist ?? null,
          custom_title: entry.customMetadata?.title ?? null,
          custom_album: entry.customMetadata?.album ?? null
        },
        token
      );
      this.removeFromOutbox(entry.id);
      this.patchItem(entry.id, {
        id: accepted?.id || entry.id,
        status: "queued",
        speed: "Remoto",
        eta: "",
        remoteHost: host,
        errorMsg: undefined
      });
      this.consecutivePollErrors = 0;
      this.saveHistory();
      this.syncRemotePolling();
      return "synced";
    } catch (err: unknown) {
      if (isNetworkOrTimeoutError(err)) {
        const nextAttempts = entry.attempts + 1;
        this.enqueueOutbox({
          ...entry,
          attempts: nextAttempts,
          nextRetryAt: Date.now() + backoffDelay(nextAttempts)
        });
        settings.invalidateRemoteRoute();
        return "network-error";
      }
      const msg = extractErrorMessage(err);
      this.removeFromOutbox(entry.id);
      this.patchItem(entry.id, {
        status: "error",
        errorMsg: msg,
        speed: "",
        eta: ""
      });
      this.saveHistory();
      toast.error(`Error sincronizando "${truncateText(entry.title, 26)}": ${msg}`);
      return "fatal-error";
    }
  }

  async flushOutboxNow(forceProbe = true): Promise<void> {
    if (this.isFlushingOutbox || this.outbox.length === 0) return;
    if (!settings.hasRemoteConfig) return;

    this.isFlushingOutbox = true;
    this.stopOutboxTimer();

    try {
      const host = await settings.resolveActiveRemoteHost(forceProbe);
      if (!host) {
        const bumped = this.outbox.map((entry) => {
          const nextAttempts = entry.attempts + 1;
          return {
            ...entry,
            attempts: nextAttempts,
            nextRetryAt: Date.now() + backoffDelay(nextAttempts)
          };
        });
        this.outbox = bumped;
        this.saveOutbox();
        if (forceProbe) {
          toast.warning("La PC remota sigue inaccesible. Se reintentará automáticamente.");
        }
        return;
      }

      const snapshot = [...this.outbox].sort((a, b) => a.createdAt - b.createdAt);
      let syncedCount = 0;
      for (const entry of snapshot) {
        const outcome = await this.dispatchExistingOutboxEntry(entry, host);
        if (outcome === "synced") {
          syncedCount += 1;
        } else if (outcome === "network-error") {
          break;
        }
      }

      if (syncedCount > 0) {
        toast.success(
          syncedCount === 1
            ? `1 descarga sincronizada con PC (${host})`
            : `${syncedCount} descargas sincronizadas con PC (${host})`
        );
      }
    } finally {
      this.isFlushingOutbox = false;
      if (this.outbox.length > 0) {
        this.scheduleOutboxRetry();
      }
    }
  }

  async cancel(id: string): Promise<void> {
    const item = this.items.find((d) => d.id === id);
    if (!item) return;

    if (item.status === "pending_sync") {
      this.removeFromOutbox(id);
      this.patchItem(id, { status: "cancelled", speed: "", eta: "" });
      this.saveHistory();
      toast.info(`Cancelada (pendiente de red): ${truncateText(item.title, 28)}`);
      return;
    }

    if (!isActiveStatus(item.status)) return;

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
          this.removeFromOutbox(id);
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
    if (item.isRemote && item.status === "pending_sync") {
      const entry = this.outbox.find((e) => e.id === item.id) ?? {
        id: item.id,
        url: item.url,
        title: item.title,
        thumbnail: item.thumbnail,
        mode: item.mode,
        quality: item.quality,
        attempts: 1,
        nextRetryAt: Date.now(),
        createdAt: item.createdAt
      };
      const host = await settings.resolveActiveRemoteHost(true);
      if (!host) {
        const nextAttempts = entry.attempts + 1;
        this.enqueueOutbox({
          ...entry,
          attempts: nextAttempts,
          nextRetryAt: Date.now() + backoffDelay(nextAttempts)
        });
        toast.warning("Sin conexión con la PC remota. Se mantiene en espera.");
        return;
      }
      const outcome = await this.dispatchExistingOutboxEntry(entry, host);
      if (outcome === "synced") {
        toast.success(`Sincronizada con PC (${host}): ${truncateText(item.title, 28)}`);
      } else if (outcome === "network-error") {
        toast.warning("Error de red al reintentar. Se reintentará automáticamente.");
      }
      return;
    }

    if (item.isRemote) {
      await this.startRemote({
        url: item.url,
        title: item.title,
        thumbnail: item.thumbnail,
        mode: item.mode,
        quality: item.quality,
        customMetadata: item.customMetadata
      });
    } else {
      await this.startLocal({
        url: item.url,
        title: item.title,
        thumbnail: item.thumbnail,
        mode: item.mode,
        quality: item.quality,
        customMetadata: item.customMetadata
      });
    }
  }

  async enqueueDownload(params: {
    url: string;
    title: string;
    thumbnail?: string | null;
    mode: DownloadMode;
    quality: string;
    customMetadata?: CustomMetadata;
    target?: DownloadTarget;
    pcIp?: string;
    silent?: boolean;
  }): Promise<{ ok: boolean; needsConfig?: boolean; queuedOffline?: boolean }> {
    const resolvedTarget = params.target ?? settings.downloadTarget;
    const thumbnail = params.thumbnail ?? null;

    if (resolvedTarget === "remote") {
      return this.startRemote({
        url: params.url,
        title: params.title,
        thumbnail,
        mode: params.mode,
        quality: params.quality,
        customMetadata: params.customMetadata,
        pcIp: params.pcIp,
        silent: params.silent
      });
    }

    await this.startLocal({
      url: params.url,
      title: params.title,
      thumbnail,
      mode: params.mode,
      quality: params.quality,
      customMetadata: params.customMetadata,
      silent: params.silent
    });
    return { ok: true };
  }

  async enqueuePlaylist(
    entries: PlaylistEntry[],
    options: {
      mode: DownloadMode;
      quality: string;
      fallbackThumbnail?: string | null;
      target?: DownloadTarget;
      onNeedsRemoteConfig?: () => void;
      onProgress?: (sent: number, total: number) => void;
      shouldCancel?: () => boolean;
    }
  ): Promise<{ sent: number; queuedOffline: number; cancelled: boolean }> {
    let sent = 0;
    let queuedOffline = 0;
    let cancelled = false;
    const total = entries.length;
    const target = options.target ?? settings.downloadTarget;

    for (const entry of entries) {
      if (options.shouldCancel?.()) {
        cancelled = true;
        break;
      }
      const res = await this.enqueueDownload({
        url: entry.url,
        title: entry.title,
        thumbnail: entry.thumbnail ?? options.fallbackThumbnail ?? null,
        mode: options.mode,
        quality: options.quality,
        target,
        silent: true
      });
      if (!res.ok && res.needsConfig) {
        options.onNeedsRemoteConfig?.();
        cancelled = true;
        break;
      }
      if (res.queuedOffline) queuedOffline += 1;
      sent += 1;
      options.onProgress?.(sent, total);
      await new Promise<void>((resolve) => setTimeout(resolve, 80));
    }

    return { sent, queuedOffline, cancelled };
  }

  async retryAllFailed(): Promise<number> {
    if (this.isRetryingFailed) return 0;
    const failedItems = this.items.filter((item) => item.status === "error");
    if (failedItems.length === 0) return 0;

    this.isRetryingFailed = true;
    let retried = 0;
    try {
      const failedIds = new Set(failedItems.map((i) => i.id));
      this.items = this.items.filter((item) => !failedIds.has(item.id));
      this.saveHistory();

      for (const item of failedItems) {
        const res = await this.enqueueDownload({
          url: item.url,
          title: item.title,
          thumbnail: item.thumbnail,
          mode: item.mode,
          quality: item.quality,
          customMetadata: item.customMetadata,
          target: item.isRemote ? "remote" : "local",
          silent: true
        });
        if (res.ok || res.queuedOffline) {
          retried += 1;
        }
        await new Promise<void>((resolve) => setTimeout(resolve, 40));
      }

      if (retried > 0) {
        toast.info(
          retried === 1
            ? "Reintentando 1 descarga fallida"
            : `Reintentando ${retried} descargas fallidas`
        );
      }
      return retried;
    } finally {
      this.isRetryingFailed = false;
    }
  }

  remove(id: string): void {
    const item = this.items.find((d) => d.id === id);
    this.removeFromOutbox(id);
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
    this.items = this.items.filter((d) => isPinnedStatus(d.status));
    if (this.items.length !== before) {
      this.saveHistory();
      toast.info("Historial completado limpiado");
    }
  }

  clearAll(): void {
    const activeToCancel = this.items.filter((d) => isActiveStatus(d.status));
    for (const item of activeToCancel) {
      if (item.isRemote) {
        const host = item.remoteHost || settings.remotePcIp.trim();
        if (host) {
          void cancelRemoteDownloadIpc(
            host,
            item.id,
            settings.remoteToken.trim() || undefined
          ).catch(() => {
            // Best-effort cancellation before clearing queue
          });
        }
      } else {
        void cancelLocalDownloadIpc(item.id).catch(() => {
          // Best-effort cancellation before clearing queue
        });
      }
    }
    this.items = [];
    this.outbox = [];
    removeStorage(HISTORY_KEY);
    removeStorage(LEGACY_HISTORY_KEY);
    removeStorage(OUTBOX_KEY);
    this.stopRemotePolling();
    this.stopOutboxTimer();
    toast.info(
      activeToCancel.length > 0
        ? "Descargas activas canceladas y cola vaciada"
        : "Cola vaciada"
    );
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

  private getNextPollDelayMs(): number {
    const baseMs = settings.activeRouteKind === "lan" ? LAN_POLL_MS : REMOTE_POLL_MS;
    if (this.consecutivePollErrors <= 0) return baseMs;
    return Math.min(MAX_POLL_BACKOFF_MS, baseMs * Math.pow(2, this.consecutivePollErrors));
  }

  private scheduleRemotePoll(delayMs?: number): void {
    this.stopRemotePolling();
    const hasActiveRemote = this.items.some((i) => i.isRemote && isActiveStatus(i.status));
    if (!hasActiveRemote) return;
    if (typeof document !== "undefined" && document.hidden) return;

    const waitMs = delayMs ?? this.getNextPollDelayMs();
    this.remotePollTimer = setTimeout(() => {
      this.remotePollTimer = null;
      void this.pollRemoteStatuses();
    }, waitMs);
  }

  private syncRemotePolling(): void {
    const hasActiveRemote = this.items.some((i) => i.isRemote && isActiveStatus(i.status));
    if (!hasActiveRemote) {
      this.consecutivePollErrors = 0;
      this.stopRemotePolling();
      return;
    }
    if (this.remotePollTimer === null && !this.isPollingRemote) {
      this.scheduleRemotePoll();
    }
  }

  private stopRemotePolling(): void {
    if (this.remotePollTimer !== null) {
      clearTimeout(this.remotePollTimer);
      this.remotePollTimer = null;
    }
  }

  private async pollRemoteStatuses(): Promise<void> {
    if (this.isPollingRemote) return;
    if (typeof document !== "undefined" && document.hidden) {
      this.stopRemotePolling();
      return;
    }
    const activeRemote = this.items.filter((i) => i.isRemote && isActiveStatus(i.status));
    if (activeRemote.length === 0) {
      this.consecutivePollErrors = 0;
      this.stopRemotePolling();
      return;
    }

    // If auto-failover is active and previous polls failed, try resolving a live route first
    let activeResolvedHost = "";
    if (this.consecutivePollErrors > 0 && settings.remoteNetworkPreset === "auto") {
      activeResolvedHost = await settings.resolveActiveRemoteHost(true);
    }

    const hosts = Array.from(
      new Set(
        activeRemote
          .map((i) => (activeResolvedHost || i.remoteHost || settings.remotePcIp).trim())
          .filter((h) => h.length > 0)
      )
    );

    if (hosts.length === 0) {
      this.scheduleRemotePoll();
      return;
    }

    this.isPollingRemote = true;
    let hadError = false;
    try {
      const token = settings.remoteToken.trim() || undefined;
      for (const host of hosts) {
        try {
          const remoteList = await getRemoteDownloads(host, token);
          let changed = false;
          const byId = new Map(remoteList.map((r) => [r.id, r]));

          const nextItems = this.items.map((item) => {
            if (!item.isRemote || !isActiveStatus(item.status)) return item;
            const itemHost = (item.remoteHost || settings.remotePcIp).trim();
            if (itemHost !== host && !activeResolvedHost) return item;
            const match = byId.get(item.id);
            if (!match) return item;

            const wasActive = isActiveStatus(item.status);
            const updated: DownloadItem = {
              ...item,
              remoteHost: host,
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
              updated.speed !== item.speed ||
              updated.remoteHost !== item.remoteHost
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
          hadError = true;
          settings.invalidateRemoteRoute();
        }
      }

      if (hadError) {
        this.consecutivePollErrors = Math.min(this.consecutivePollErrors + 1, 6);
      } else {
        this.consecutivePollErrors = 0;
      }
    } finally {
      this.isPollingRemote = false;
      this.syncRemotePolling();
    }
  }
}

export const downloads = new DownloadsStore();
