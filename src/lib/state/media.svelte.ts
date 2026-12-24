import {
  checkRemoteTracksExist,
  checkTracksExist,
  getMediaInfo,
  getRemoteMediaInfo,
  searchMusic,
  searchRemoteMusic
} from "$lib/ipc/client";
import type {
  CustomMetadata,
  DownloadMode,
  LibraryEntryState,
  MediaMetadata,
  PlaylistEntry,
  SearchResult,
  TrackQuery
} from "$lib/types";
import {
  extractErrorMessage,
  isHttpUrl,
  isLikelyImageUrl,
  isMusicPlatformUrl,
  isNetworkOrTimeoutError
} from "$lib/utils/format";
import { readStorage, writeStorage } from "$lib/utils/storage";
import { downloads } from "./downloads.svelte";
import { settings } from "./settings.svelte";
import { toast } from "./toast.svelte";

const MODE_KEY = "snapstream_mode";
const AUDIO_FORMAT_KEY = "snapstream_audio_format";
const VALID_AUDIO_FORMATS = new Set(["opus", "m4a", "mp3", "flac", "wav"]);

function readInitialMode(): DownloadMode {
  const saved = readStorage(MODE_KEY);
  if (saved === "audio" || saved === "video" || saved === "image") {
    return saved;
  }
  return "audio";
}

function readInitialAudioFormat(): string {
  const saved = readStorage(AUDIO_FORMAT_KEY);
  if (saved && VALID_AUDIO_FORMATS.has(saved)) {
    return saved;
  }
  return "opus";
}

function defaultQualityForMode(mode: DownloadMode, audioFormat: string): string {
  if (mode === "audio") return audioFormat;
  if (mode === "image") return "original";
  return "best";
}

function entryKey(entry: PlaylistEntry): string {
  return entry.url || entry.id || entry.title;
}

function searchKey(item: SearchResult): string {
  return item.url || item.id;
}

function isAndroidDevice(): boolean {
  if (settings.environment?.os === "android") return true;
  return typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);
}

const initialMode = readInitialMode();
const initialAudioFormat = readInitialAudioFormat();

class MediaStore {
  urlInput = $state("");
  searchQuery = $state("");
  selectedMode = $state<DownloadMode>(initialMode);
  selectedQuality = $state(defaultQualityForMode(initialMode, initialAudioFormat));
  preferredAudioFormat = $state<string>(initialAudioFormat);

  currentPreview = $state<MediaMetadata | null>(null);
  isLoadingInfo = $state(false);
  inspectError = $state("");

  searchResults = $state<SearchResult[]>([]);
  isSearching = $state(false);
  searchError = $state("");

  // Strictly scoped per active inspection/search and keyed by stable URL/ID
  existingMap = $state<Record<string, LibraryEntryState>>({});
  isCheckingLibrary = $state(false);

  // Playlist drawer, track selection and batch dispatch
  showPlaylistDrawer = $state(false);
  playlistFilter = $state("");
  selectedTrackKeys = $state<string[]>([]);
  isBatchDispatching = $state(false);
  batchSent = $state(0);
  batchTotal = $state(0);
  private cancelBatchFlag = false;

  // Pre-download single audio metadata overrides
  customArtist = $state("");
  customTitle = $state("");
  customAlbum = $state("");

  private inspectSeq = 0;
  private searchSeq = 0;
  private librarySeq = 0;
  private onPlaylistDispatchedCallback: (() => void) | null = null;
  private onContextClearedCallback: (() => void) | null = null;

  setOnPlaylistDispatched(cb: () => void): void {
    this.onPlaylistDispatchedCallback = cb;
  }

  setOnContextCleared(cb: () => void): void {
    this.onContextClearedCallback = cb;
  }

  // Derived helpers
  isSingleInLibrary = $derived.by(() => {
    if (!this.currentPreview || this.currentPreview.is_playlist) return false;
    const key = this.urlInput.trim();
    return Boolean(key && this.existingMap[key]?.exists);
  });

  playlistExistingCount = $derived.by(() => {
    if (!this.currentPreview?.is_playlist) return 0;
    let count = 0;
    for (const entry of this.currentPreview.entries) {
      if (this.existingMap[entryKey(entry)]?.exists) count += 1;
    }
    return count;
  });

  playlistPendingEntries = $derived.by(() => {
    if (!this.currentPreview?.is_playlist) return [];
    return this.currentPreview.entries.filter((entry) => !this.existingMap[entryKey(entry)]?.exists);
  });

  filteredPlaylistEntries = $derived.by(() => {
    if (!this.currentPreview?.is_playlist) return [];
    const q = this.playlistFilter.trim().toLowerCase();
    if (!q) return this.currentPreview.entries;
    return this.currentPreview.entries.filter(
      (e) =>
        e.title.toLowerCase().includes(q) ||
        (e.uploader && e.uploader.toLowerCase().includes(q))
    );
  });

  private selectedTrackSet = $derived(new Set(this.selectedTrackKeys));

  selectedPlaylistEntries = $derived.by(() => {
    if (!this.currentPreview?.is_playlist) return [];
    return this.currentPreview.entries.filter((entry) =>
      this.selectedTrackSet.has(entryKey(entry))
    );
  });

  selectedPlaylistCount = $derived(this.selectedPlaylistEntries.length);

  isTrackSelected(entry: PlaylistEntry): boolean {
    return this.selectedTrackSet.has(entryKey(entry));
  }

  toggleTrackSelection(entry: PlaylistEntry): void {
    const key = entryKey(entry);
    if (this.selectedTrackSet.has(key)) {
      this.selectedTrackKeys = this.selectedTrackKeys.filter((k) => k !== key);
    } else {
      this.selectedTrackKeys = [...this.selectedTrackKeys, key];
    }
  }

  selectAllTracks(): void {
    if (!this.currentPreview?.is_playlist) return;
    this.selectedTrackKeys = this.currentPreview.entries.map((entry) => entryKey(entry));
  }

  selectNoTracks(): void {
    this.selectedTrackKeys = [];
  }

  isEntryInLibrary(entry: PlaylistEntry): LibraryEntryState | undefined {
    return this.existingMap[entryKey(entry)];
  }

  isSearchItemInLibrary(item: SearchResult): LibraryEntryState | undefined {
    return this.existingMap[searchKey(item)];
  }

  markFinishedByUrl(url: string, matchedFile?: string | null): void {
    if (!url) return;
    this.existingMap = {
      ...this.existingMap,
      [url]: { exists: true, matched_file: matchedFile ?? null }
    };
  }

  setMode(mode: DownloadMode): void {
    this.selectedMode = mode;
    writeStorage(MODE_KEY, mode);
    if (mode === "audio") this.selectedQuality = this.preferredAudioFormat;
    else if (mode === "image") this.selectedQuality = "original";
    else this.selectedQuality = "best";
  }

  setQuality(quality: string): void {
    this.selectedQuality = quality;
    if (this.selectedMode === "audio" && VALID_AUDIO_FORMATS.has(quality)) {
      this.preferredAudioFormat = quality;
      writeStorage(AUDIO_FORMAT_KEY, quality);
    }
  }

  hasCustomMetadataChanges = $derived.by(() => {
    const preview = this.currentPreview;
    if (!preview || preview.is_playlist || preview.is_direct_image) return false;
    const defaultArtist = (preview.uploader ?? "").trim();
    const defaultTitle = (preview.title ?? "").trim();
    return (
      this.customArtist.trim() !== defaultArtist ||
      this.customTitle.trim() !== defaultTitle ||
      this.customAlbum.trim().length > 0
    );
  });

  resetCustomMetadata(preview: MediaMetadata | null = this.currentPreview): void {
    if (!preview || preview.is_playlist || preview.is_direct_image) {
      this.customArtist = "";
      this.customTitle = "";
      this.customAlbum = "";
      return;
    }
    this.customArtist = preview.uploader ?? "";
    this.customTitle = preview.title ?? "";
    this.customAlbum = "";
  }

  getEffectiveCustomMetadata(): CustomMetadata | undefined {
    const preview = this.currentPreview;
    if (
      this.selectedMode !== "audio" ||
      !preview ||
      preview.is_playlist ||
      preview.is_direct_image
    ) {
      return undefined;
    }
    const defaultArtist = (preview.uploader ?? "").trim();
    const defaultTitle = (preview.title ?? "").trim();
    const artist = this.customArtist.trim();
    const title = this.customTitle.trim();
    const album = this.customAlbum.trim();

    const overrides: CustomMetadata = {};
    if (artist && artist !== defaultArtist) overrides.artist = artist;
    if (title && title !== defaultTitle) overrides.title = title;
    if (album) overrides.album = album;

    if (!overrides.artist && !overrides.title && !overrides.album) {
      return undefined;
    }
    return overrides;
  }

  clearUrl(): void {
    this.inspectSeq += 1;
    this.librarySeq += 1;
    this.urlInput = "";
    this.currentPreview = null;
    this.inspectError = "";
    this.isLoadingInfo = false;
    this.showPlaylistDrawer = false;
    this.playlistFilter = "";
    this.selectedTrackKeys = [];
    this.existingMap = {};
    this.resetCustomMetadata(null);
    this.onContextClearedCallback?.();
  }

  loadExternalPlaylist(
    metadata: MediaMetadata,
    sourceUrl = "",
    options?: { preserveDiscoverContext?: boolean }
  ): void {
    if (!options?.preserveDiscoverContext) {
      this.onContextClearedCallback?.();
    }
    this.inspectSeq += 1;
    this.librarySeq += 1;
    this.urlInput = sourceUrl || metadata.title;
    this.currentPreview = metadata;
    this.inspectError = "";
    this.isLoadingInfo = false;
    this.playlistFilter = "";
    this.existingMap = {};
    this.resetCustomMetadata(null);
    this.setMode("audio");
    if (metadata.is_playlist && metadata.entries.length > 0) {
      this.selectedTrackKeys = metadata.entries.map((entry) => entryKey(entry));
      this.showPlaylistDrawer = true;
      void this.checkLibraryForPlaylist(metadata.entries);
    } else {
      this.selectedTrackKeys = [];
      this.showPlaylistDrawer = false;
    }
  }

  clearSearch(): void {
    this.searchSeq += 1;
    this.searchQuery = "";
    this.searchResults = [];
    this.searchError = "";
    this.isSearching = false;
  }

  private async runRemoteWithFailover<T>(
    action: (host: string, token: string | undefined) => Promise<T>
  ): Promise<T> {
    if (!settings.hasRemoteConfig) {
      throw new Error("Configura la dirección de tu PC remota primero.");
    }

    const token = settings.remoteToken.trim() || undefined;
    const host = await settings.resolveActiveRemoteHost();
    if (!host) {
      throw new Error(
        "No se pudo conectar con la PC remota. Verifica tu red local, HTTPS público o Tailscale."
      );
    }

    try {
      return await action(host, token);
    } catch (err: unknown) {
      if (isNetworkOrTimeoutError(err) && settings.remoteNetworkPreset === "auto") {
        settings.invalidateRemoteRoute();
        const retryHost = await settings.resolveActiveRemoteHost(true);
        if (retryHost) {
          return await action(retryHost, token);
        }
        throw new Error(
          "Sin conexión con la PC remota tras probar LAN, HTTPS y Tailscale."
        );
      }
      throw err;
    }
  }

  async inspectUrl(
    overrideUrl?: string,
    options?: { openDrawer?: boolean; preserveDiscoverContext?: boolean }
  ): Promise<"inspected" | "redirect-search" | "empty" | "error"> {
    if (!options?.preserveDiscoverContext) {
      this.onContextClearedCallback?.();
    }
    if (overrideUrl !== undefined) {
      this.urlInput = overrideUrl;
    }
    const raw = this.urlInput.trim();
    if (!raw) {
      this.clearUrl();
      return "empty";
    }

    if (!isHttpUrl(raw)) {
      this.searchQuery = raw;
      void this.search(raw);
      return "redirect-search";
    }

    const reqId = ++this.inspectSeq;
    // Reset preview, drawer, error, and previous dedupe state so playlists never poison each other
    this.inspectError = "";
    this.currentPreview = null;
    this.showPlaylistDrawer = false;
    this.playlistFilter = "";
    this.selectedTrackKeys = [];
    this.existingMap = {};
    this.resetCustomMetadata(null);
    this.isLoadingInfo = true;

    try {
      let data: MediaMetadata;

      if (settings.downloadTarget === "remote") {
        data = await this.runRemoteWithFailover((host, token) =>
          getRemoteMediaInfo(host, raw, token)
        );
      } else if (isAndroidDevice()) {
        throw new Error(
          "En Android las inspecciones deben enviarse a tu PC remota. Activa Destino → Remoto."
        );
      } else {
        data = await getMediaInfo(raw);
      }

      if (reqId !== this.inspectSeq) return "inspected";

      this.currentPreview = data;
      this.resetCustomMetadata(data);
      if (data.is_direct_image || isLikelyImageUrl(raw)) {
        this.setMode("image");
      } else if (isMusicPlatformUrl(raw)) {
        this.setMode("audio");
      }

      if (data.is_playlist && data.entries.length > 0) {
        this.selectedTrackKeys = data.entries.map((entry) => entryKey(entry));
        if (options?.openDrawer) {
          this.showPlaylistDrawer = true;
        }
        void this.checkLibraryForPlaylist(data.entries);
      } else if (!data.is_playlist) {
        void this.checkLibrary([{ id: raw, title: data.title, uploader: data.uploader }]);
      }

      return "inspected";
    } catch (err: unknown) {
      if (reqId !== this.inspectSeq) return "error";
      this.inspectError = extractErrorMessage(err);
      return "error";
    } finally {
      if (reqId === this.inspectSeq) {
        this.isLoadingInfo = false;
      }
    }
  }

  async search(overrideQuery?: string): Promise<void> {
    if (overrideQuery !== undefined) {
      this.searchQuery = overrideQuery;
    }
    const q = this.searchQuery.trim();
    if (!q) return;

    const reqId = ++this.searchSeq;
    this.searchError = "";
    this.searchResults = [];
    this.existingMap = {};
    this.isSearching = true;

    try {
      let results: SearchResult[];

      if (settings.downloadTarget === "remote") {
        results = await this.runRemoteWithFailover((host, token) =>
          searchRemoteMusic(host, q, token)
        );
      } else if (isAndroidDevice()) {
        throw new Error(
          "En Android la búsqueda debe enviarse a tu PC remota. Activa Destino → Remoto."
        );
      } else {
        results = await searchMusic(q);
      }

      if (reqId !== this.searchSeq) return;

      this.searchResults = results;
      if (results.length === 0) {
        this.searchError = `No se encontraron resultados para "${q}".`;
      } else {
        void this.checkLibrary(
          results.map((r) => ({
            id: searchKey(r),
            title: r.title,
            uploader: r.uploader
          }))
        );
      }
    } catch (err: unknown) {
      if (reqId !== this.searchSeq) return;
      this.searchError = extractErrorMessage(err);
    } finally {
      if (reqId === this.searchSeq) {
        this.isSearching = false;
      }
    }
  }

  async recheckCurrentLibrary(): Promise<void> {
    if (this.currentPreview) {
      if (this.currentPreview.is_playlist && this.currentPreview.entries.length > 0) {
        await this.checkLibraryForPlaylist(this.currentPreview.entries);
      } else if (this.urlInput.trim()) {
        await this.checkLibrary([
          {
            id: this.urlInput.trim(),
            title: this.currentPreview.title,
            uploader: this.currentPreview.uploader
          }
        ]);
      }
    }
    if (this.searchResults.length > 0) {
      await this.checkLibrary(
        this.searchResults.map((r) => ({
          id: searchKey(r),
          title: r.title,
          uploader: r.uploader
        }))
      );
    }
  }

  private async checkLibraryForPlaylist(entries: PlaylistEntry[]): Promise<void> {
    await this.checkLibrary(
      entries.map((entry) => ({
        id: entryKey(entry),
        title: entry.title,
        uploader: entry.uploader
      }))
    );
  }

  private async checkLibrary(tracks: TrackQuery[]): Promise<void> {
    if (tracks.length === 0) return;
    const reqId = ++this.librarySeq;
    this.isCheckingLibrary = true;

    try {
      const token = settings.remoteToken.trim() || undefined;
      let results;

      if (settings.downloadTarget === "remote") {
        if (!settings.hasRemoteConfig) return;
        const host = await settings.resolveActiveRemoteHost();
        if (!host) return;
        results = await checkRemoteTracksExist(host, tracks, token);
      } else if (settings.downloadDir) {
        results = await checkTracksExist(settings.downloadDir, tracks);
      } else {
        return;
      }

      if (reqId !== this.librarySeq) return;

      const next: Record<string, LibraryEntryState> = { ...this.existingMap };
      for (const r of results) {
        next[r.id] = { exists: r.exists, matched_file: r.matched_file ?? null };
      }
      this.existingMap = next;
    } catch {
      // Non-fatal: dedupe badge check simply stays empty
    } finally {
      if (reqId === this.librarySeq) {
        this.isCheckingLibrary = false;
      }
    }
  }

  cancelBatch(): void {
    this.cancelBatchFlag = true;
  }

  async dispatchCurrent(onNeedsRemoteConfig: () => void): Promise<void> {
    const raw = this.urlInput.trim();
    if (!raw) return;

    if (!this.currentPreview && (raw.includes("playlist") || raw.includes("list="))) {
      await this.inspectUrl(raw);
    }

    if (this.currentPreview?.is_playlist && this.currentPreview.entries.length > 0) {
      await this.dispatchPlaylistBatch(onNeedsRemoteConfig);
      return;
    }

    const customMetadata = this.getEffectiveCustomMetadata();
    const title = customMetadata?.title || this.currentPreview?.title || "Recurso multimedia";
    const thumbnail = this.currentPreview?.thumbnail ?? null;

    const res = await downloads.enqueueDownload({
      url: raw,
      title,
      thumbnail,
      mode: this.selectedMode,
      quality: this.selectedQuality,
      customMetadata
    });
    if (res.needsConfig) onNeedsRemoteConfig();
  }

  async dispatchPlaylistBatch(
    onNeedsRemoteConfig: () => void,
    explicitEntries?: PlaylistEntry[]
  ): Promise<boolean> {
    if (this.isBatchDispatching || !this.currentPreview) return false;

    if (settings.downloadTarget === "remote" && !settings.hasRemoteConfig) {
      onNeedsRemoteConfig();
      toast.warning("Configura la IP o dominio de tu PC remota primero");
      return false;
    }

    const allEntries = this.currentPreview.entries;
    const chosenEntries = explicitEntries ?? this.selectedPlaylistEntries;
    if (chosenEntries.length === 0) {
      toast.warning("Selecciona al menos una pista para descargar");
      return false;
    }

    const isCustomSubset = chosenEntries.length < allEntries.length;
    const pendingFromChosen = chosenEntries.filter((e) => !this.existingMap[entryKey(e)]?.exists);
    const toDownload =
      pendingFromChosen.length > 0
        ? pendingFromChosen
        : isCustomSubset
          ? chosenEntries
          : [];
    const skipped = chosenEntries.length - toDownload.length;

    if (toDownload.length === 0) {
      toast.success(`Todas las ${allEntries.length} pistas ya están en tu biblioteca`);
      this.onPlaylistDispatchedCallback?.();
      return true;
    }

    this.isBatchDispatching = true;
    this.cancelBatchFlag = false;
    this.batchSent = 0;
    this.batchTotal = toDownload.length;

    const mode = this.selectedMode === "image" ? "audio" : this.selectedMode;
    const quality =
      mode === "audio"
        ? this.selectedQuality === "original"
          ? this.preferredAudioFormat
          : this.selectedQuality
        : this.selectedQuality;

    if (skipped > 0) {
      toast.info(`Omitiendo ${skipped} existentes. Encolando ${toDownload.length} pistas…`);
    } else {
      toast.info(`Encolando ${toDownload.length} pistas seleccionadas…`);
    }

    let dispatched = false;
    try {
      const result = await downloads.enqueuePlaylist(toDownload, {
        mode,
        quality,
        fallbackThumbnail: this.currentPreview.thumbnail ?? null,
        onNeedsRemoteConfig,
        onProgress: (sent) => {
          this.batchSent = sent;
        },
        shouldCancel: () => this.cancelBatchFlag
      });

      if (result.sent > 0) {
        dispatched = true;
        this.onPlaylistDispatchedCallback?.();
      }

      if (result.cancelled) {
        if (this.cancelBatchFlag) {
          toast.info(`Lote cancelado (${result.sent}/${this.batchTotal} enviadas)`);
        }
      } else if (result.sent > 0) {
        if (result.queuedOffline > 0) {
          toast.info(
            `${result.sent} pistas procesadas (${result.queuedOffline} esperando red para sincronizar)`
          );
        } else {
          toast.success(`${result.sent} pistas añadidas a la cola`);
        }
      }
    } finally {
      this.isBatchDispatching = false;
      this.cancelBatchFlag = false;
    }
    return dispatched;
  }

  async downloadSearchItem(
    item: SearchResult,
    mode: "audio" | "video",
    onNeedsRemoteConfig: () => void
  ): Promise<void> {
    const quality = mode === "audio" ? this.preferredAudioFormat : "best";
    if (settings.downloadTarget === "remote") {
      const res = await downloads.startRemote({
        url: item.url,
        title: item.title,
        thumbnail: item.thumbnail,
        mode,
        quality
      });
      if (res.needsConfig) onNeedsRemoteConfig();
      return;
    }
    await downloads.startLocal({
      url: item.url,
      title: item.title,
      thumbnail: item.thumbnail,
      mode,
      quality
    });
  }
}

export const media = new MediaStore();
