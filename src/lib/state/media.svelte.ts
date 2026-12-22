import {
  checkRemoteTracksExist,
  checkTracksExist,
  getMediaInfo,
  getRemoteMediaInfo,
  searchMusic,
  searchRemoteMusic
} from "$lib/ipc/client";
import type {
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
  isMusicPlatformUrl
} from "$lib/utils/format";
import { downloads } from "./downloads.svelte";
import { settings } from "./settings.svelte";
import { toast } from "./toast.svelte";

function entryKey(entry: PlaylistEntry): string {
  return entry.url || entry.id || entry.title;
}

function searchKey(item: SearchResult): string {
  return item.url || item.id;
}

class MediaStore {
  urlInput = $state("");
  searchQuery = $state("");
  selectedMode = $state<DownloadMode>("video");
  selectedQuality = $state("best");

  currentPreview = $state<MediaMetadata | null>(null);
  isLoadingInfo = $state(false);
  inspectError = $state("");

  searchResults = $state<SearchResult[]>([]);
  isSearching = $state(false);
  searchError = $state("");

  // Strictly scoped per active inspection/search and keyed by stable URL/ID
  existingMap = $state<Record<string, LibraryEntryState>>({});
  isCheckingLibrary = $state(false);

  // Playlist drawer and batch dispatch
  showPlaylistDrawer = $state(false);
  playlistFilter = $state("");
  isBatchDispatching = $state(false);
  batchSent = $state(0);
  batchTotal = $state(0);
  private cancelBatchFlag = false;

  private inspectSeq = 0;
  private searchSeq = 0;
  private librarySeq = 0;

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
    if (mode === "audio") this.selectedQuality = "mp3";
    else if (mode === "image") this.selectedQuality = "original";
    else this.selectedQuality = "best";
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
    this.existingMap = {};
  }

  clearSearch(): void {
    this.searchSeq += 1;
    this.searchQuery = "";
    this.searchResults = [];
    this.searchError = "";
    this.isSearching = false;
  }

  async inspectUrl(overrideUrl?: string): Promise<"inspected" | "redirect-search" | "empty" | "error"> {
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
    this.existingMap = {};
    this.isLoadingInfo = true;

    try {
      let data: MediaMetadata;
      const host = settings.remotePcIp.trim();
      const token = settings.remoteToken.trim() || undefined;

      if (settings.downloadTarget === "remote" && host) {
        try {
          data = await getRemoteMediaInfo(host, raw, token);
        } catch {
          data = await getMediaInfo(raw);
        }
      } else {
        data = await getMediaInfo(raw);
      }

      if (reqId !== this.inspectSeq) return "inspected";

      this.currentPreview = data;
      if (data.is_direct_image || isLikelyImageUrl(raw)) {
        this.setMode("image");
      } else if (isMusicPlatformUrl(raw)) {
        this.setMode("audio");
      }

      if (data.is_playlist && data.entries.length > 0) {
        void this.checkLibraryForPlaylist(data.entries);
      } else if (!data.is_playlist) {
        void this.checkLibrary([
          { id: raw, title: data.title, uploader: data.uploader }
        ]);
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
      const host = settings.remotePcIp.trim();
      const token = settings.remoteToken.trim() || undefined;

      if (settings.downloadTarget === "remote" && host) {
        try {
          results = await searchRemoteMusic(host, q, token);
        } catch {
          results = await searchMusic(q);
        }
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
      const host = settings.remotePcIp.trim();
      const token = settings.remoteToken.trim() || undefined;
      let results;

      if (settings.downloadTarget === "remote" && host) {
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

    if (
      !this.currentPreview &&
      (raw.includes("playlist") || raw.includes("list="))
    ) {
      await this.inspectUrl(raw);
    }

    if (this.currentPreview?.is_playlist && this.currentPreview.entries.length > 0) {
      await this.dispatchPlaylistBatch(onNeedsRemoteConfig);
      return;
    }

    const title = this.currentPreview?.title || "Recurso multimedia";
    const thumbnail = this.currentPreview?.thumbnail ?? null;

    if (settings.downloadTarget === "remote") {
      const res = await downloads.startRemote({
        url: raw,
        title,
        thumbnail,
        mode: this.selectedMode,
        quality: this.selectedQuality
      });
      if (res.needsConfig) onNeedsRemoteConfig();
      return;
    }

    await downloads.startLocal({
      url: raw,
      title,
      thumbnail,
      mode: this.selectedMode,
      quality: this.selectedQuality
    });
  }

  private async dispatchPlaylistBatch(onNeedsRemoteConfig: () => void): Promise<void> {
    if (this.isBatchDispatching || !this.currentPreview) return;

    if (settings.downloadTarget === "remote" && !settings.remotePcIp.trim()) {
      onNeedsRemoteConfig();
      toast.warning("Configura la IP de tu PC remota primero");
      return;
    }

    const allEntries = this.currentPreview.entries;
    const pending = allEntries.filter((e) => !this.existingMap[entryKey(e)]?.exists);
    const skipped = allEntries.length - pending.length;

    if (pending.length === 0) {
      toast.success(`Todas las ${allEntries.length} pistas ya están en tu biblioteca`);
      return;
    }

    this.isBatchDispatching = true;
    this.cancelBatchFlag = false;
    this.batchSent = 0;
    this.batchTotal = pending.length;

    const mode = this.selectedMode === "image" ? "audio" : this.selectedMode;
    const quality = mode === "audio" ? (this.selectedQuality === "original" ? "mp3" : this.selectedQuality) : this.selectedQuality;

    if (skipped > 0) {
      toast.info(`Omitiendo ${skipped} existentes. Encolando ${pending.length} nuevas…`);
    } else {
      toast.info(`Encolando ${pending.length} pistas de la playlist…`);
    }

    try {
      for (const entry of pending) {
        if (this.cancelBatchFlag) {
          toast.info(`Lote cancelado (${this.batchSent}/${this.batchTotal} enviadas)`);
          break;
        }
        const thumb = entry.thumbnail ?? this.currentPreview.thumbnail ?? null;
        if (settings.downloadTarget === "remote") {
          const res = await downloads.startRemote({
            url: entry.url,
            title: entry.title,
            thumbnail: thumb,
            mode,
            quality,
            silent: true
          });
          if (!res.ok && res.needsConfig) {
            onNeedsRemoteConfig();
            break;
          }
        } else {
          await downloads.startLocal({
            url: entry.url,
            title: entry.title,
            thumbnail: thumb,
            mode,
            quality,
            silent: true
          });
        }
        this.batchSent += 1;
        // Brief yield so UI updates cleanly and IPC stays responsive
        await new Promise<void>((resolve) => setTimeout(resolve, 80));
      }
      if (!this.cancelBatchFlag && this.batchSent > 0) {
        toast.success(`${this.batchSent} pistas añadidas a la cola`);
      }
    } finally {
      this.isBatchDispatching = false;
      this.cancelBatchFlag = false;
    }
  }

  async downloadSearchItem(
    item: SearchResult,
    mode: "audio" | "video",
    onNeedsRemoteConfig: () => void
  ): Promise<void> {
    const quality = mode === "audio" ? "mp3" : "best";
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
