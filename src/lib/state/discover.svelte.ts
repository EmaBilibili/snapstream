import {
  addWatchlistItem,
  getDiscoverFeed,
  getDiscoverPlaylist,
  listWatchlist,
  remoteGetDiscoverFeed,
  remoteGetDiscoverPlaylist,
  remoteUpdateDiscoverArtists,
  remoteUpdateDiscoverDismiss,
  removeWatchlistItem,
  saveServerConfig,
  syncWatchlistItem,
  toggleWatchlistItem,
  updateDiscoverArtists,
  updateDiscoverDismiss
} from "$lib/ipc/client";
import type {
  DiscoverArtistAction,
  DiscoverCountryCode,
  DiscoverDismissAction,
  DiscoverFeed,
  DiscoverPlaylist,
  DiscoverPlaylistCategory,
  MediaMetadata,
  WatchlistItem
} from "$lib/types";
import { extractErrorMessage } from "$lib/utils/format";
import { readStorage, readStorageJson, writeStorage, writeStorageJson } from "$lib/utils/storage";
import { downloads } from "./downloads.svelte";
import { media } from "./media.svelte";
import { settings } from "./settings.svelte";
import { toast } from "./toast.svelte";

const COUNTRY_KEY = "snapstream_discover_country_v1";
const HIDDEN_PLAYLISTS_KEY = "snapstream_discover_hidden_playlists_v1";

export const DISCOVER_PLAYLIST_PAGE_COUNT = 4;

export type DiscoverSubTab = "radar" | "trends" | "playlists" | "watchlist";

export interface DiscoverCountryOption {
  code: DiscoverCountryCode;
  name: string;
  label: string;
}

export interface DiscoverPlaylistCategoryOption {
  id: DiscoverPlaylistCategory;
  label: string;
}

export const DISCOVER_COUNTRIES: readonly DiscoverCountryOption[] = [
  { code: "ar", name: "Argentina", label: "Argentina (AR)" },
  { code: "us", name: "Global / EE.UU.", label: "Global / EE.UU. (US)" },
  { code: "es", name: "España", label: "España (ES)" },
  { code: "mx", name: "México", label: "México (MX)" },
  { code: "co", name: "Colombia", label: "Colombia (CO)" },
  { code: "cl", name: "Chile", label: "Chile (CL)" },
  { code: "br", name: "Brasil", label: "Brasil (BR)" },
  { code: "gb", name: "Reino Unido", label: "Reino Unido (GB)" }
] as const;

export const DISCOVER_PLAYLIST_CATEGORIES: readonly DiscoverPlaylistCategoryOption[] = [
  { id: "all", label: "Todas" },
  { id: "argentina", label: "Argentina" },
  { id: "latino", label: "Latino" },
  { id: "rock", label: "Rock" },
  { id: "urbano", label: "Urbano / Trap" },
  { id: "pop", label: "Pop" },
  { id: "electronica", label: "Electrónica" },
  { id: "chill", label: "Chill / Indie" }
] as const;

const VALID_COUNTRIES: ReadonlySet<string> = new Set(DISCOVER_COUNTRIES.map((c) => c.code));
const VALID_PLAYLIST_CATEGORIES: ReadonlySet<string> = new Set(
  DISCOVER_PLAYLIST_CATEGORIES.map((c) => c.id)
);

function isCountryCode(value: string | null | undefined): value is DiscoverCountryCode {
  return Boolean(value && VALID_COUNTRIES.has(value.toLowerCase()));
}

function isPlaylistCategory(value: string | null | undefined): value is DiscoverPlaylistCategory {
  return Boolean(value && VALID_PLAYLIST_CATEGORIES.has(value.toLowerCase()));
}

function normalizeItemId(value: string): string {
  return value.trim().toLowerCase();
}

function readInitialCountry(): DiscoverCountryCode {
  const saved = readStorage(COUNTRY_KEY);
  if (isCountryCode(saved)) return saved.toLowerCase() as DiscoverCountryCode;
  return "ar";
}

function readInitialHiddenPlaylists(): string[] {
  const raw = readStorageJson<unknown[]>(HIDDEN_PLAYLISTS_KEY, []);
  if (!Array.isArray(raw)) return [];
  return raw.filter((v): v is string => typeof v === "string" && v.trim().length > 0);
}

function isAndroidDevice(): boolean {
  if (settings.environment?.os === "android") return true;
  return typeof navigator !== "undefined" && /android/i.test(navigator.userAgent);
}

class DiscoverStore {
  activeSubTab = $state<DiscoverSubTab>("radar");
  country = $state<DiscoverCountryCode>(readInitialCountry());
  feed = $state<DiscoverFeed | null>(null);
  isLoadingFeed = $state(false);
  feedError = $state("");
  usingRemoteFeed = $state(false);
  openingPlaylistId = $state<string | null>(null);
  isUpdatingArtist = $state(false);

  // Smart Radar & Dismissed Memory
  radarOnlyNew = $state(true);
  dismissedIds = $state<string[]>([]);
  hiddenPlaylistIds = $state<string[]>(readInitialHiddenPlaylists());
  isUpdatingDismiss = $state(false);
  discoverContextItemId = $state<string | null>(null);

  // Rotating, Category-Filtered Famous Playlists
  playlistCategory = $state<DiscoverPlaylistCategory>("all");
  playlistPage = $state<number>(0);

  watchlist = $state<WatchlistItem[]>([]);
  isLoadingWatchlist = $state(false);
  watchlistError = $state("");
  isAddingWatchlist = $state(false);
  syncingWatchlistIds = $state<string[]>([]);
  togglingWatchlistIds = $state<string[]>([]);
  removingWatchlistIds = $state<string[]>([]);

  private feedSeq = 0;
  private dismissSeq = 0;
  private initialized = false;

  selectedCountryOption = $derived(
    DISCOVER_COUNTRIES.find((c) => c.code === this.country) ?? DISCOVER_COUNTRIES[0]
  );

  selectedPlaylistCategoryOption = $derived(
    DISCOVER_PLAYLIST_CATEGORIES.find((c) => c.id === this.playlistCategory) ??
      DISCOVER_PLAYLIST_CATEGORIES[0]
  );

  private dismissedKeySet = $derived(new Set(this.dismissedIds.map(normalizeItemId)));
  private hiddenPlaylistKeySet = $derived(new Set(this.hiddenPlaylistIds.map(normalizeItemId)));

  dismissedCount = $derived(this.dismissedIds.length);

  isDismissed(itemId: string): boolean {
    const key = normalizeItemId(itemId);
    return Boolean(key && this.dismissedKeySet.has(key));
  }

  isPlaylistHidden(playlistId: string): boolean {
    const key = normalizeItemId(playlistId);
    return Boolean(key && this.hiddenPlaylistKeySet.has(key));
  }

  newRadarCount = $derived.by(() => {
    if (!this.feed) return 0;
    let count = 0;
    for (const rel of this.feed.radar_releases) {
      if (!rel.in_library && !this.isDismissed(rel.id)) count += 1;
    }
    return count;
  });

  visibleRadarReleases = $derived.by(() => {
    if (!this.feed) return [];
    if (!this.radarOnlyNew) return this.feed.radar_releases;
    return this.feed.radar_releases.filter((rel) => !rel.in_library && !this.isDismissed(rel.id));
  });

  hiddenRadarCount = $derived.by(() => {
    if (!this.feed) return 0;
    return Math.max(0, this.feed.radar_releases.length - this.visibleRadarReleases.length);
  });

  visibleFamousPlaylists = $derived.by(() => {
    if (!this.feed) return [];
    return this.feed.famous_playlists.filter((pl) => !this.isPlaylistHidden(pl.id));
  });

  hiddenPlaylistsCount = $derived.by(() => {
    if (!this.feed) return 0;
    return Math.max(0, this.feed.famous_playlists.length - this.visibleFamousPlaylists.length);
  });

  isWatchlistSyncing(id: string): boolean {
    return this.syncingWatchlistIds.includes(id);
  }

  isWatchlistToggling(id: string): boolean {
    return this.togglingWatchlistIds.includes(id);
  }

  isWatchlistRemoving(id: string): boolean {
    return this.removingWatchlistIds.includes(id);
  }

  private shouldTryRemote(): boolean {
    if (!settings.hasRemoteConfig) return false;
    return isAndroidDevice() || settings.downloadTarget === "remote";
  }

  async init(): Promise<void> {
    if (this.initialized) return;
    this.initialized = true;

    const savedLocal = readStorage(COUNTRY_KEY);
    const serverCountry = settings.serverConfig?.discover_country;
    if (!savedLocal && isCountryCode(serverCountry)) {
      this.country = serverCountry.toLowerCase() as DiscoverCountryCode;
    }
    if (
      this.dismissedIds.length === 0 &&
      Array.isArray(settings.serverConfig?.dismissed_discover_ids)
    ) {
      this.dismissedIds = [...settings.serverConfig.dismissed_discover_ids];
    }

    await Promise.allSettled([
      this.loadFeed(false, true),
      !isAndroidDevice() ? this.loadWatchlist(true) : Promise.resolve()
    ]);
  }

  async ensureLoaded(): Promise<void> {
    if (!this.feed && !this.isLoadingFeed) {
      await this.loadFeed(false);
    }
    if (!isAndroidDevice() && this.watchlist.length === 0 && !this.isLoadingWatchlist) {
      void this.loadWatchlist(true);
    }
  }

  async loadFeed(forceRefresh = false, silent = false): Promise<void> {
    const reqId = ++this.feedSeq;
    this.isLoadingFeed = true;
    this.feedError = "";

    try {
      let data: DiscoverFeed | null = null;
      let usedRemote = false;

      if (this.shouldTryRemote()) {
        try {
          const host = await settings.resolveActiveRemoteHost();
          if (host) {
            const token = settings.remoteToken.trim() || undefined;
            data = await remoteGetDiscoverFeed(host, {
              token,
              country: this.country,
              forceRefresh,
              playlistPage: this.playlistPage,
              playlistCategory: this.playlistCategory
            });
            usedRemote = true;
          }
        } catch {
          // Smooth fallback to local feed if remote PC is offline or unreachable
          data = null;
          usedRemote = false;
        }
      }

      if (!data) {
        data = await getDiscoverFeed({
          country: this.country,
          forceRefresh,
          playlistPage: this.playlistPage,
          playlistCategory: this.playlistCategory
        });
        usedRemote = false;
      }

      if (reqId !== this.feedSeq) return;
      this.feed = data;
      this.usingRemoteFeed = usedRemote;
      if (Array.isArray(data.dismissed_ids)) {
        this.dismissedIds = data.dismissed_ids;
        if (settings.serverConfig) {
          settings.serverConfig = {
            ...settings.serverConfig,
            dismissed_discover_ids: data.dismissed_ids
          };
        }
      }
      if (typeof data.playlist_page === "number" && Number.isFinite(data.playlist_page)) {
        this.playlistPage = ((Math.floor(data.playlist_page) % DISCOVER_PLAYLIST_PAGE_COUNT) + DISCOVER_PLAYLIST_PAGE_COUNT) % DISCOVER_PLAYLIST_PAGE_COUNT;
      }
      if (isPlaylistCategory(data.playlist_category)) {
        this.playlistCategory = data.playlist_category.toLowerCase() as DiscoverPlaylistCategory;
      }
      if (forceRefresh && !silent) {
        toast.success("Descubrir actualizado");
      }
    } catch (err: unknown) {
      if (reqId !== this.feedSeq) return;
      const msg = extractErrorMessage(err);
      this.feedError = msg;
      if (!silent) {
        toast.error(`No se pudo cargar Descubrir: ${msg}`);
      }
    } finally {
      if (reqId === this.feedSeq) {
        this.isLoadingFeed = false;
      }
    }
  }

  async setCountry(next: string): Promise<void> {
    if (!isCountryCode(next)) return;
    const normalized = next.toLowerCase() as DiscoverCountryCode;
    if (normalized === this.country && this.feed) return;

    this.country = normalized;
    writeStorage(COUNTRY_KEY, normalized);

    if (!isAndroidDevice()) {
      void saveServerConfig({ discoverCountry: normalized })
        .then((updated) => {
          settings.serverConfig = updated;
        })
        .catch(() => {
          // Best-effort backend sync; local preference still applies
        });
    }

    await this.loadFeed(false);
  }

  async setPlaylistCategory(next: DiscoverPlaylistCategory): Promise<void> {
    if (!isPlaylistCategory(next)) return;
    if (next === this.playlistCategory && this.playlistPage === 0 && this.feed) return;
    this.playlistCategory = next;
    this.playlistPage = 0;
    await this.loadFeed(false, true);
  }

  async nextPlaylistPage(forceRefresh = false): Promise<void> {
    this.playlistPage = (this.playlistPage + 1) % DISCOVER_PLAYLIST_PAGE_COUNT;
    await this.loadFeed(forceRefresh, true);
    if (!this.feedError) {
      toast.info(
        `Playlists (${this.selectedPlaylistCategoryOption.label}): Tanda ${this.playlistPage + 1}/${DISCOVER_PLAYLIST_PAGE_COUNT}`
      );
    }
  }

  setDiscoverContext(itemId: string | null): void {
    const clean = itemId?.trim();
    this.discoverContextItemId = clean || null;
  }

  clearDiscoverContext(): void {
    this.discoverContextItemId = null;
  }

  async dismissActiveContext(): Promise<void> {
    const ctxId = this.discoverContextItemId;
    if (!ctxId) return;
    this.discoverContextItemId = null;
    await this.dismissItem(ctxId, { silent: true });
  }

  private saveHiddenPlaylists(): void {
    writeStorageJson(HIDDEN_PLAYLISTS_KEY, this.hiddenPlaylistIds);
  }

  private syncDismissedState(nextIds: string[]): void {
    this.dismissedIds = nextIds;
    if (this.feed) {
      this.feed = {
        ...this.feed,
        dismissed_ids: nextIds
      };
    }
    if (settings.serverConfig) {
      settings.serverConfig = {
        ...settings.serverConfig,
        dismissed_discover_ids: nextIds
      };
    }
  }

  private patchFeedInLibraryByIds(targetKeys: ReadonlySet<string>, inLibrary: boolean): void {
    if (!this.feed || targetKeys.size === 0) return;
    this.feed = {
      ...this.feed,
      radar_releases: this.feed.radar_releases.map((r) =>
        targetKeys.has(normalizeItemId(r.id)) ? { ...r, in_library: inLibrary } : r
      ),
      country_albums: this.feed.country_albums.map((a) =>
        targetKeys.has(normalizeItemId(a.id)) ? { ...a, in_library: inLibrary } : a
      ),
      global_albums: this.feed.global_albums.map((a) =>
        targetKeys.has(normalizeItemId(a.id)) ? { ...a, in_library: inLibrary } : a
      ),
      country_songs: this.feed.country_songs.map((t) =>
        targetKeys.has(normalizeItemId(t.id)) ? { ...t, in_library: inLibrary } : t
      ),
      global_songs: this.feed.global_songs.map((t) =>
        targetKeys.has(normalizeItemId(t.id)) ? { ...t, in_library: inLibrary } : t
      ),
      famous_playlists: this.feed.famous_playlists.map((p) =>
        targetKeys.has(normalizeItemId(p.id)) ? { ...p, in_library: inLibrary } : p
      )
    };
  }

  private async sendDismissAction(action: DiscoverDismissAction, itemId: string): Promise<string[]> {
    if ((this.usingRemoteFeed || this.shouldTryRemote()) && settings.hasRemoteConfig) {
      try {
        const host = await settings.resolveActiveRemoteHost();
        if (host) {
          const token = settings.remoteToken.trim() || undefined;
          return await remoteUpdateDiscoverDismiss(host, action, itemId, token);
        }
      } catch {
        // Fallback to local IPC if remote PC is unreachable
      }
    }
    return await updateDiscoverDismiss(action, itemId);
  }

  async dismissItem(
    itemId: string,
    options?: { silent?: boolean; hidePlaylist?: boolean; label?: string }
  ): Promise<boolean> {
    const trimmed = itemId.trim();
    if (!trimmed) return false;
    const key = normalizeItemId(trimmed);

    // Optimistic local update for instant UI response
    if (!this.dismissedKeySet.has(key)) {
      this.syncDismissedState([...this.dismissedIds, trimmed]);
    }
    this.patchFeedInLibraryByIds(new Set([key]), true);

    if (options?.hidePlaylist && !this.hiddenPlaylistKeySet.has(key)) {
      this.hiddenPlaylistIds = [...this.hiddenPlaylistIds, trimmed];
      this.saveHiddenPlaylists();
    }

    if (!options?.silent) {
      toast.info(options?.label ? `Oculto: ${options.label}` : "Recomendación ocultada");
    }

    const reqId = ++this.dismissSeq;
    this.isUpdatingDismiss = true;
    try {
      const updated = await this.sendDismissAction("dismiss", trimmed);
      if (reqId === this.dismissSeq) {
        this.syncDismissedState(updated);
      }
      return true;
    } catch {
      // Keep optimistic state locally even if remote sync temporarily fails
      return false;
    } finally {
      if (reqId === this.dismissSeq) {
        this.isUpdatingDismiss = false;
      }
    }
  }

  async undismissItem(itemId: string, options?: { silent?: boolean }): Promise<boolean> {
    const trimmed = itemId.trim();
    if (!trimmed) return false;
    const key = normalizeItemId(trimmed);

    const remaining = this.dismissedIds.filter((id) => normalizeItemId(id) !== key);
    this.syncDismissedState(remaining);
    this.patchFeedInLibraryByIds(new Set([key]), false);

    if (this.hiddenPlaylistKeySet.has(key)) {
      this.hiddenPlaylistIds = this.hiddenPlaylistIds.filter((id) => normalizeItemId(id) !== key);
      this.saveHiddenPlaylists();
    }

    const reqId = ++this.dismissSeq;
    this.isUpdatingDismiss = true;
    try {
      const updated = await this.sendDismissAction("undismiss", trimmed);
      if (reqId === this.dismissSeq) {
        this.syncDismissedState(updated);
      }
      if (!options?.silent) {
        toast.success("Recomendación restaurada");
      }
      void this.loadFeed(false, true);
      return true;
    } catch (err: unknown) {
      if (!options?.silent) {
        toast.error(`No se pudo restaurar: ${extractErrorMessage(err)}`);
      }
      return false;
    } finally {
      if (reqId === this.dismissSeq) {
        this.isUpdatingDismiss = false;
      }
    }
  }

  async clearDismissed(): Promise<boolean> {
    const previousKeys = new Set([
      ...this.dismissedIds.map(normalizeItemId),
      ...this.hiddenPlaylistIds.map(normalizeItemId)
    ]);

    this.syncDismissedState([]);
    this.patchFeedInLibraryByIds(previousKeys, false);
    if (this.hiddenPlaylistIds.length > 0) {
      this.hiddenPlaylistIds = [];
      this.saveHiddenPlaylists();
    }

    const reqId = ++this.dismissSeq;
    this.isUpdatingDismiss = true;
    try {
      const updated = await this.sendDismissAction("clear", "");
      if (reqId === this.dismissSeq) {
        this.syncDismissedState(updated);
      }
      toast.success("Elementos ocultos restaurados");
      void this.loadFeed(false, true);
      return true;
    } catch (err: unknown) {
      toast.error(`No se pudieron restaurar ocultos: ${extractErrorMessage(err)}`);
      return false;
    } finally {
      if (reqId === this.dismissSeq) {
        this.isUpdatingDismiss = false;
      }
    }
  }

  restoreHiddenPlaylists(): void {
    if (this.hiddenPlaylistIds.length === 0) return;
    this.hiddenPlaylistIds = [];
    this.saveHiddenPlaylists();
    toast.info("Playlists ocultas visibles de nuevo");
  }

  private async runArtistUpdate(action: DiscoverArtistAction, artist: string): Promise<boolean> {
    const trimmed = artist.trim();
    if (!trimmed || this.isUpdatingArtist) return false;
    this.isUpdatingArtist = true;

    try {
      let updatedArtists = null;

      if (this.usingRemoteFeed && settings.hasRemoteConfig) {
        try {
          const host = await settings.resolveActiveRemoteHost();
          if (host) {
            const token = settings.remoteToken.trim() || undefined;
            updatedArtists = await remoteUpdateDiscoverArtists(host, action, trimmed, token);
          }
        } catch {
          updatedArtists = null;
        }
      }

      if (!updatedArtists) {
        updatedArtists = await updateDiscoverArtists(action, trimmed);
      }

      if (this.feed) {
        this.feed = {
          ...this.feed,
          artists: updatedArtists
        };
      }

      if (settings.serverConfig) {
        settings.serverConfig = {
          ...settings.serverConfig,
          followed_artists: updatedArtists.followed_artists,
          muted_artists: updatedArtists.muted_artists
        };
      }

      const labels: Record<DiscoverArtistAction, string> = {
        follow: `Siguiendo a ${trimmed}`,
        unfollow: `Dejaste de seguir a ${trimmed}`,
        mute: `Artista silenciado: ${trimmed}`,
        unmute: `Artista restaurado: ${trimmed}`
      };
      toast.success(labels[action]);

      void this.loadFeed(true, true);
      return true;
    } catch (err: unknown) {
      toast.error(`No se pudo actualizar artista: ${extractErrorMessage(err)}`);
      return false;
    } finally {
      this.isUpdatingArtist = false;
    }
  }

  followArtist(artist: string): Promise<boolean> {
    return this.runArtistUpdate("follow", artist);
  }

  unfollowArtist(artist: string): Promise<boolean> {
    return this.runArtistUpdate("unfollow", artist);
  }

  muteArtist(artist: string): Promise<boolean> {
    return this.runArtistUpdate("mute", artist);
  }

  unmuteArtist(artist: string): Promise<boolean> {
    return this.runArtistUpdate("unmute", artist);
  }

  async openPlaylist(playlist: DiscoverPlaylist, onOpened?: () => void): Promise<void> {
    if (this.openingPlaylistId) return;
    this.openingPlaylistId = playlist.id;

    try {
      let metadata: MediaMetadata | null = null;

      if (this.shouldTryRemote()) {
        try {
          const host = await settings.resolveActiveRemoteHost();
          if (host) {
            const token = settings.remoteToken.trim() || undefined;
            metadata = await remoteGetDiscoverPlaylist(host, {
              playlistId: playlist.id,
              title: playlist.title,
              thumbnail: playlist.thumbnail ?? undefined,
              token
            });
          }
        } catch {
          metadata = null;
        }
      }

      if (!metadata) {
        metadata = await getDiscoverPlaylist({
          playlistId: playlist.id,
          title: playlist.title,
          thumbnail: playlist.thumbnail ?? undefined
        });
      }

      this.setDiscoverContext(playlist.id);
      media.loadExternalPlaylist(metadata, `https://www.deezer.com/playlist/${playlist.id}`, {
        preserveDiscoverContext: true
      });
      onOpened?.();
    } catch (err: unknown) {
      toast.error(`No se pudo abrir la playlist: ${extractErrorMessage(err)}`);
    } finally {
      this.openingPlaylistId = null;
    }
  }

  async openAlbum(albumUrl: string, onOpened?: () => void, itemId?: string): Promise<void> {
    const clean = albumUrl.trim();
    if (!clean) return;
    this.setDiscoverContext(itemId ?? null);
    onOpened?.();
    await media.inspectUrl(clean, { openDrawer: true, preserveDiscoverContext: true });
  }

  async downloadTrack(
    params: {
      url: string;
      title: string;
      artist?: string;
      thumbnail: string | null;
      itemId?: string;
    },
    onNeedsRemoteConfig: () => void
  ): Promise<void> {
    const displayTitle = params.artist ? `${params.artist} - ${params.title}` : params.title;
    const res = await downloads.enqueueDownload({
      url: params.url,
      title: displayTitle,
      thumbnail: params.thumbnail,
      mode: "audio",
      quality: media.preferredAudioFormat
    });
    if (res.needsConfig) {
      onNeedsRemoteConfig();
      return;
    }
    if ((res.ok || res.queuedOffline) && params.itemId) {
      void this.dismissItem(params.itemId, { silent: true });
    }
  }

  markDownloadedByUrl(url: string): void {
    if (!url || !this.feed) return;
    let changed = false;
    const autoDismissIds: string[] = [];

    const countrySongs = this.feed.country_songs.map((t) => {
      if (t.download_url === url && !t.in_library) {
        changed = true;
        return { ...t, in_library: true };
      }
      return t;
    });

    const globalSongs = this.feed.global_songs.map((t) => {
      if (t.download_url === url && !t.in_library) {
        changed = true;
        return { ...t, in_library: true };
      }
      return t;
    });

    const radarReleases = this.feed.radar_releases.map((r) => {
      if (r.download_url === url || r.album_url === url) {
        if (!this.isDismissed(r.id)) {
          autoDismissIds.push(r.id);
        }
        if (!r.in_library) {
          changed = true;
          return { ...r, in_library: true };
        }
      }
      return r;
    });

    if (changed) {
      this.feed = {
        ...this.feed,
        country_songs: countrySongs,
        global_songs: globalSongs,
        radar_releases: radarReleases
      };
    }

    for (const id of autoDismissIds) {
      void this.dismissItem(id, { silent: true });
    }
  }

  async loadWatchlist(silent = false): Promise<void> {
    if (isAndroidDevice()) return;
    this.isLoadingWatchlist = true;
    this.watchlistError = "";
    try {
      this.watchlist = await listWatchlist();
    } catch (err: unknown) {
      const msg = extractErrorMessage(err);
      this.watchlistError = msg;
      if (!silent) {
        toast.error(`Error cargando Watchlist: ${msg}`);
      }
    } finally {
      this.isLoadingWatchlist = false;
    }
  }

  async addWatchlist(args: {
    url: string;
    title?: string;
    format?: string;
    intervalHours?: number;
  }): Promise<boolean> {
    if (this.isAddingWatchlist) return false;
    const cleanUrl = args.url.trim();
    if (!cleanUrl) {
      toast.warning("Ingresa la URL de una playlist válida");
      return false;
    }

    this.isAddingWatchlist = true;
    try {
      const created = await addWatchlistItem({
        url: cleanUrl,
        title: args.title?.trim() || undefined,
        format: args.format || media.preferredAudioFormat,
        intervalHours: args.intervalHours ?? 24
      });
      this.watchlist = [created, ...this.watchlist.filter((item) => item.id !== created.id)];
      toast.success(`Añadida a Watchlist: ${created.title}`);
      return true;
    } catch (err: unknown) {
      toast.error(`No se pudo añadir a Watchlist: ${extractErrorMessage(err)}`);
      return false;
    } finally {
      this.isAddingWatchlist = false;
    }
  }

  async toggleWatchlist(id: string, enabled: boolean): Promise<void> {
    if (this.isWatchlistToggling(id)) return;
    this.togglingWatchlistIds = [...this.togglingWatchlistIds, id];
    try {
      const updated = await toggleWatchlistItem(id, enabled);
      this.watchlist = this.watchlist.map((item) => (item.id === id ? updated : item));
      toast.info(enabled ? `Watchlist activada: ${updated.title}` : `Watchlist pausada: ${updated.title}`);
    } catch (err: unknown) {
      toast.error(`No se pudo cambiar estado: ${extractErrorMessage(err)}`);
    } finally {
      this.togglingWatchlistIds = this.togglingWatchlistIds.filter((x) => x !== id);
    }
  }

  async syncWatchlist(id: string): Promise<void> {
    if (this.isWatchlistSyncing(id)) return;
    this.syncingWatchlistIds = [...this.syncingWatchlistIds, id];
    try {
      const res = await syncWatchlistItem(id);
      this.watchlist = this.watchlist.map((item) => (item.id === id ? res.item : item));
      if (res.added_count > 0) {
        toast.success(
          `Watchlist sincronizada: ${res.added_count} nueva(s) en cola (${res.skipped_count} ya vistas)`
        );
      } else {
        toast.info(`Sin novedades en "${res.item.title}" (${res.skipped_count} revisadas)`);
      }
    } catch (err: unknown) {
      toast.error(`Error sincronizando Watchlist: ${extractErrorMessage(err)}`);
    } finally {
      this.syncingWatchlistIds = this.syncingWatchlistIds.filter((x) => x !== id);
    }
  }

  async removeWatchlist(id: string): Promise<void> {
    if (this.isWatchlistRemoving(id)) return;
    this.removingWatchlistIds = [...this.removingWatchlistIds, id];
    try {
      const removed = await removeWatchlistItem(id);
      if (removed) {
        this.watchlist = this.watchlist.filter((item) => item.id !== id);
        toast.info("Playlist eliminada de Watchlist");
      }
    } catch (err: unknown) {
      toast.error(`No se pudo eliminar: ${extractErrorMessage(err)}`);
    } finally {
      this.removingWatchlistIds = this.removingWatchlistIds.filter((x) => x !== id);
    }
  }
}

export const discover = new DiscoverStore();
