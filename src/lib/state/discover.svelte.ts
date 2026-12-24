import {
  addWatchlistItem,
  getDiscoverFeed,
  getDiscoverPlaylist,
  listWatchlist,
  remoteGetDiscoverFeed,
  remoteGetDiscoverPlaylist,
  remoteUpdateDiscoverArtists,
  removeWatchlistItem,
  saveServerConfig,
  syncWatchlistItem,
  toggleWatchlistItem,
  updateDiscoverArtists
} from "$lib/ipc/client";
import type {
  DiscoverArtistAction,
  DiscoverCountryCode,
  DiscoverFeed,
  DiscoverPlaylist,
  MediaMetadata,
  WatchlistItem
} from "$lib/types";
import { extractErrorMessage } from "$lib/utils/format";
import { readStorage, writeStorage } from "$lib/utils/storage";
import { downloads } from "./downloads.svelte";
import { media } from "./media.svelte";
import { settings } from "./settings.svelte";
import { toast } from "./toast.svelte";

const COUNTRY_KEY = "snapstream_discover_country_v1";

export type DiscoverSubTab = "radar" | "trends" | "playlists" | "watchlist";

export interface DiscoverCountryOption {
  code: DiscoverCountryCode;
  name: string;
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

const VALID_COUNTRIES: ReadonlySet<string> = new Set(DISCOVER_COUNTRIES.map((c) => c.code));

function isCountryCode(value: string | null | undefined): value is DiscoverCountryCode {
  return Boolean(value && VALID_COUNTRIES.has(value.toLowerCase()));
}

function readInitialCountry(): DiscoverCountryCode {
  const saved = readStorage(COUNTRY_KEY);
  if (isCountryCode(saved)) return saved.toLowerCase() as DiscoverCountryCode;
  return "ar";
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

  watchlist = $state<WatchlistItem[]>([]);
  isLoadingWatchlist = $state(false);
  watchlistError = $state("");
  isAddingWatchlist = $state(false);
  syncingWatchlistIds = $state<string[]>([]);
  togglingWatchlistIds = $state<string[]>([]);
  removingWatchlistIds = $state<string[]>([]);

  private feedSeq = 0;
  private initialized = false;

  selectedCountryOption = $derived(
    DISCOVER_COUNTRIES.find((c) => c.code === this.country) ?? DISCOVER_COUNTRIES[0]
  );

  newRadarCount = $derived.by(() => {
    if (!this.feed) return 0;
    let count = 0;
    for (const rel of this.feed.radar_releases) {
      if (!rel.in_library) count += 1;
    }
    return count;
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
              forceRefresh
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
          forceRefresh
        });
        usedRemote = false;
      }

      if (reqId !== this.feedSeq) return;
      this.feed = data;
      this.usingRemoteFeed = usedRemote;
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

      media.loadExternalPlaylist(metadata, `https://www.deezer.com/playlist/${playlist.id}`);
      onOpened?.();
    } catch (err: unknown) {
      toast.error(`No se pudo abrir la playlist: ${extractErrorMessage(err)}`);
    } finally {
      this.openingPlaylistId = null;
    }
  }

  async openAlbum(albumUrl: string, onOpened?: () => void): Promise<void> {
    const clean = albumUrl.trim();
    if (!clean) return;
    onOpened?.();
    await media.inspectUrl(clean, { openDrawer: true });
  }

  async downloadTrack(
    params: {
      url: string;
      title: string;
      artist?: string;
      thumbnail: string | null;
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
    }
  }

  markDownloadedByUrl(url: string): void {
    if (!url || !this.feed) return;
    let changed = false;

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
      if ((r.download_url === url || r.album_url === url) && !r.in_library) {
        changed = true;
        return { ...r, in_library: true };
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
