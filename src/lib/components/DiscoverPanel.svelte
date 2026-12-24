<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    AlertTriangle,
    Check,
    ChevronDown,
    Clock,
    Compass,
    Disc3,
    Download,
    ExternalLink,
    EyeOff,
    Flame,
    Globe,
    ListMusic,
    Loader2,
    Monitor,
    Music,
    Plus,
    Radio,
    RefreshCw,
    RotateCcw,
    Shuffle,
    Sparkles,
    Square,
    Trash2,
    Users,
    X
  } from "lucide-svelte";
  import {
    DISCOVER_COUNTRIES,
    DISCOVER_PLAYLIST_CATEGORIES,
    DISCOVER_PLAYLIST_PAGE_COUNT,
    discover,
    type DiscoverSubTab
  } from "$lib/state/discover.svelte";
  import { downloads, isActiveStatus } from "$lib/state/downloads.svelte";
  import { media } from "$lib/state/media.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import type { DiscoverAlbum, DiscoverTrack, RadarRelease } from "$lib/types";
  import {
    formatDuration,
    formatReleaseDate,
    formatTimestampRelative
  } from "$lib/utils/format";
  import Select, { type SelectOption } from "./ui/Select.svelte";

  interface Props {
    onopenurl: () => void;
    onopenremote: () => void;
  }

  let { onopenurl, onopenremote }: Props = $props();

  let showArtistsDrawer = $state(false);
  let newArtistInput = $state("");

  // Watchlist add form state
  let wlUrl = $state("");
  let wlTitle = $state("");
  let wlFormat = $state("opus");
  let wlInterval = $state("24");

  const countryOptions: SelectOption[] = DISCOVER_COUNTRIES.map((c) => ({
    value: c.code,
    label: c.label
  }));

  const watchlistFormatOptions: SelectOption[] = [
    { value: "opus", label: "OPUS (Recomendado)" },
    { value: "m4a", label: "M4A (AAC)" },
    { value: "mp3", label: "MP3 320 kbps" },
    { value: "flac", label: "FLAC Lossless" }
  ];

  const watchlistIntervalOptions: SelectOption[] = [
    { value: "6", label: "Cada 6 horas" },
    { value: "12", label: "Cada 12 horas" },
    { value: "24", label: "Cada 24 horas" },
    { value: "48", label: "Cada 48 horas" },
    { value: "168", label: "Semanal (168 h)" }
  ];

  const subTabs: { id: DiscoverSubTab; label: string; icon: typeof Sparkles }[] = [
    { id: "radar", label: "Para vos (Radar)", icon: Sparkles },
    { id: "trends", label: "Tendencias", icon: Flame },
    { id: "playlists", label: "Playlists famosas", icon: ListMusic },
    { id: "watchlist", label: "Watchlist", icon: Radio }
  ];

  let isAndroid = $derived(settings.environment?.os === "android");
  let isRemoteTarget = $derived(settings.downloadTarget === "remote");
  let audioFormatLabel = $derived(media.preferredAudioFormat.toUpperCase());
  let feed = $derived(discover.feed);
  let artists = $derived(
    feed?.artists ?? {
      followed_artists: [],
      muted_artists: [],
      detected_artists: []
    }
  );
  let lastUpdatedText = $derived(formatTimestampRelative(feed?.fetched_at));

  $effect(() => {
    void discover.ensureLoaded();
  });

  async function openExternalLink(url: string) {
    if (!url) return;
    try {
      await openUrl(url);
    } catch {
      const opened = window.open(url, "_blank", "noopener,noreferrer");
      if (!opened) {
        toast.warning("No se pudo abrir el enlace externo");
      }
    }
  }

  function ytMusicSearchUrl(artist: string, title: string): string {
    const query = `${artist} ${title}`.trim();
    return `https://music.youtube.com/search?q=${encodeURIComponent(query)}`;
  }

  async function handleAddArtist() {
    const name = newArtistInput.trim();
    if (!name) return;
    const ok = await discover.followArtist(name);
    if (ok) {
      newArtistInput = "";
    }
  }

  async function handleAddWatchlist() {
    const ok = await discover.addWatchlist({
      url: wlUrl,
      title: wlTitle,
      format: wlFormat,
      intervalHours: Number(wlInterval) || 24
    });
    if (ok) {
      wlUrl = "";
      wlTitle = "";
    }
  }

  function isFreshRelease(iso?: string | null): boolean {
    if (!iso) return false;
    const ts = Date.parse(iso);
    if (!Number.isFinite(ts)) return false;
    const ageDays = (Date.now() - ts) / 86_400_000;
    return ageDays <= 30;
  }

  function handleTopRefresh() {
    if (discover.activeSubTab === "playlists") {
      void discover.nextPlaylistPage(true);
    } else {
      void discover.loadFeed(true);
    }
  }

  function handleDownloadDiscoverTrack(track: DiscoverTrack) {
    void discover.downloadTrack(
      {
        url: track.download_url,
        title: track.title,
        artist: track.artist,
        thumbnail: track.thumbnail,
        itemId: track.id
      },
      onopenremote
    );
  }

  function handleDownloadRadarSingle(rel: RadarRelease) {
    void discover.downloadTrack(
      {
        url: rel.download_url,
        title: rel.title,
        artist: rel.artist,
        thumbnail: rel.thumbnail,
        itemId: rel.id
      },
      onopenremote
    );
  }

  function handleOpenAlbum(album: DiscoverAlbum) {
    void discover.openAlbum(album.url, onopenurl, album.id);
  }
</script>

<div class="space-y-5">
  <!-- Header -->
  <div class="flex flex-col gap-3 sm:flex-row sm:items-end sm:justify-between">
    <div class="space-y-1 min-w-0">
      <div class="flex flex-wrap items-center gap-2">
        <h1 class="text-xl sm:text-2xl font-semibold tracking-tight text-[#f4f4f5]">
          Descubrir
        </h1>
        {#if discover.usingRemoteFeed}
          <span class="inline-flex items-center gap-1 rounded-full border border-indigo-400/35 bg-indigo-500/15 px-2 py-0.5 text-[11px] font-medium text-indigo-200">
            <Monitor class="w-3 h-3" />
            <span>Radar de tu PC</span>
          </span>
        {/if}
      </div>
      <p class="text-xs sm:text-sm text-[#a1a1aa]">
        Lanzamientos de tus artistas, éxitos de {discover.selectedCountryOption.name} y globales, playlists curadas y Watchlist.
      </p>
    </div>

    <!-- Country Selector + Refresh -->
    <div class="flex flex-wrap items-center gap-2 shrink-0">
      <div class="w-48">
        <Select
          value={discover.country}
          options={countryOptions}
          ariaLabel="País para tendencias musicales"
          onchange={(val) => void discover.setCountry(val)}
        />
      </div>

      <button
        type="button"
        onclick={handleTopRefresh}
        disabled={discover.isLoadingFeed}
        class="inline-flex items-center gap-1.5 rounded-xl border border-white/12 bg-[#171b28] hover:bg-[#1e2334] px-3.5 py-2.5 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-50"
        title={discover.activeSubTab === "playlists"
          ? "Cargar siguiente tanda de playlists (omitir caché)"
          : "Actualizar feed (omitir caché)"}
      >
        <RefreshCw class={`w-3.5 h-3.5 text-indigo-300 ${discover.isLoadingFeed ? "animate-spin" : ""}`} />
        <span>Actualizar</span>
      </button>
    </div>
  </div>

  <!-- Sub-pills + Cache Timestamp -->
  <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5">
    <div
      role="tablist"
      aria-label="Secciones de Descubrir"
      class="inline-flex flex-wrap gap-1 rounded-xl border border-white/8 bg-[#0c0f17] p-1"
    >
      {#each subTabs as tab (tab.id)}
        {@const Icon = tab.icon}
        {@const active = discover.activeSubTab === tab.id}
        <button
          type="button"
          role="tab"
          aria-selected={active}
          onclick={() => (discover.activeSubTab = tab.id)}
          class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
            active
              ? "bg-indigo-500/20 text-white border border-indigo-400/30"
              : "text-[#a1a1aa] border border-transparent hover:text-white"
          }`}
        >
          <Icon class={`w-3.5 h-3.5 ${active ? "text-indigo-300" : ""}`} />
          <span>{tab.label}</span>
          {#if tab.id === "radar" && discover.newRadarCount > 0}
            <span class="rounded-full bg-indigo-500/85 px-1.5 py-0.5 font-tech text-[10px] font-semibold leading-none text-white">
              {discover.newRadarCount}
            </span>
          {:else if tab.id === "watchlist" && discover.watchlist.length > 0}
            <span class="font-tech text-[11px] text-[#94a3b8]">{discover.watchlist.length}</span>
          {/if}
        </button>
      {/each}
    </div>

    {#if lastUpdatedText}
      <div class="inline-flex items-center gap-1.5 text-[11px] text-[#94a3b8] px-1">
        <Clock class="w-3 h-3" />
        <span>Actualizado {lastUpdatedText}</span>
        {#if feed?.from_cache}
          <span class="rounded border border-white/10 bg-white/4 px-1.5 py-0.5 font-tech text-[10px] text-[#a1a1aa]">
            caché
          </span>
        {/if}
      </div>
    {/if}
  </div>

  <!-- Warnings / Errors -->
  {#if discover.feedError && discover.activeSubTab !== "watchlist"}
    <div
      role="alert"
      class="flex items-start gap-2.5 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200"
    >
      <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
      <span class="select-text break-words">{discover.feedError}</span>
    </div>
  {/if}

  {#if feed && feed.warnings.length > 0 && discover.activeSubTab !== "watchlist"}
    <div class="flex items-start gap-2.5 rounded-xl border border-amber-500/30 bg-amber-500/8 px-3.5 py-2.5 text-xs text-amber-200">
      <AlertTriangle class="w-4 h-4 shrink-0 text-amber-400 mt-0.5" />
      <div class="space-y-0.5">
        {#each feed.warnings as warn, idx (`${idx}_${warn}`)}
          <div>{warn}</div>
        {/each}
      </div>
    </div>
  {/if}

  <!-- SUB-TAB 1: PARA VOS (RADAR) -->
  {#if discover.activeSubTab === "radar"}
    <div class="space-y-4">
      <!-- Collapsible "Mis artistas" Drawer -->
      <div class="studio-card p-3.5 sm:p-4 space-y-3">
        <button
          type="button"
          onclick={() => (showArtistsDrawer = !showArtistsDrawer)}
          aria-expanded={showArtistsDrawer}
          class="flex w-full items-center justify-between gap-3 text-left cursor-pointer"
        >
          <div class="flex items-center gap-2.5 min-w-0">
            <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-indigo-400/25 bg-indigo-500/12 text-indigo-300">
              <Users class="w-4 h-4" />
            </div>
            <div class="min-w-0">
              <div class="text-xs font-semibold text-[#f4f4f5]">Mis artistas</div>
              <div class="text-[11px] text-[#a1a1aa] truncate">
                <span class="font-tech text-[#e4e4e7]">{artists.followed_artists.length}</span> seguidos ·
                <span class="font-tech text-[#e4e4e7]">{artists.detected_artists.length}</span> detectados en biblioteca
                {#if artists.muted_artists.length > 0}
                  · <span class="font-tech text-[#a1a1aa]">{artists.muted_artists.length}</span> silenciados
                {/if}
              </div>
            </div>
          </div>
          <span class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-[11px] font-medium text-[#e4e4e7] shrink-0">
            <span>{showArtistsDrawer ? "Ocultar" : "Gestionar"}</span>
            <ChevronDown class={`w-3.5 h-3.5 transition-transform ${showArtistsDrawer ? "rotate-180" : ""}`} />
          </span>
        </button>

        {#if showArtistsDrawer}
          <div class="border-t border-white/8 pt-3 space-y-3.5">
            <!-- Manual Follow Input -->
            <div class="flex flex-col sm:flex-row gap-2">
              <input
                type="text"
                bind:value={newArtistInput}
                onkeydown={(e) => e.key === "Enter" && void handleAddArtist()}
                placeholder="Añadir artista al Radar (ej. Gustavo Cerati, Duki, Radiohead)…"
                aria-label="Nombre de artista para seguir"
                class="flex-1 rounded-xl border border-white/10 bg-[#0d1018] px-3 py-2 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
              />
              <button
                type="button"
                onclick={handleAddArtist}
                disabled={discover.isUpdatingArtist || !newArtistInput.trim()}
                class="studio-btn-primary inline-flex items-center justify-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer disabled:opacity-45 shrink-0"
              >
                {#if discover.isUpdatingArtist}
                  <Loader2 class="w-3.5 h-3.5 animate-spin" />
                {:else}
                  <Plus class="w-3.5 h-3.5" />
                {/if}
                <span>Seguir artista</span>
              </button>
            </div>

            <!-- Followed Artists -->
            <div class="space-y-1.5">
              <div class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                Seguidos manualmente ({artists.followed_artists.length})
              </div>
              {#if artists.followed_artists.length === 0}
                <p class="text-xs text-[#a1a1aa]">
                  Aún no sigues artistas manualmente. Añade tus favoritos arriba para priorizarlos en el Radar.
                </p>
              {:else}
                <div class="flex flex-wrap gap-1.5">
                  {#each artists.followed_artists as name (name)}
                    <span class="inline-flex items-center gap-1.5 rounded-full border border-indigo-400/35 bg-indigo-500/15 pl-2.5 pr-1.5 py-1 text-[11px] font-medium text-indigo-100">
                      <span>{name}</span>
                      <button
                        type="button"
                        onclick={() => void discover.unfollowArtist(name)}
                        disabled={discover.isUpdatingArtist}
                        aria-label={`Dejar de seguir a ${name}`}
                        title="Dejar de seguir"
                        class="rounded-full p-0.5 text-indigo-200 hover:bg-white/15 hover:text-white cursor-pointer"
                      >
                        <X class="w-3 h-3" />
                      </button>
                    </span>
                  {/each}
                </div>
              {/if}
            </div>

            <!-- Auto-detected Artists -->
            {#if artists.detected_artists.length > 0}
              <div class="space-y-1.5">
                <div class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                  Detectados en tu biblioteca ({artists.detected_artists.length})
                </div>
                <div class="flex flex-wrap gap-1.5 max-h-36 overflow-y-auto pr-1">
                  {#each artists.detected_artists as name (name)}
                    <span class="inline-flex items-center gap-1.5 rounded-full border border-white/10 bg-white/5 pl-2.5 pr-1.5 py-1 text-[11px] text-[#e4e4e7]">
                      <span>{name}</span>
                      <button
                        type="button"
                        onclick={() => void discover.muteArtist(name)}
                        disabled={discover.isUpdatingArtist}
                        aria-label={`Silenciar artista ${name}`}
                        title="Silenciar del Radar"
                        class="rounded-full p-0.5 text-[#a1a1aa] hover:bg-rose-500/20 hover:text-rose-200 cursor-pointer"
                      >
                        <EyeOff class="w-3 h-3" />
                      </button>
                    </span>
                  {/each}
                </div>
              </div>
            {/if}

            <!-- Muted Artists -->
            {#if artists.muted_artists.length > 0}
              <div class="space-y-1.5">
                <div class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                  Silenciados ({artists.muted_artists.length})
                </div>
                <div class="flex flex-wrap gap-1.5">
                  {#each artists.muted_artists as name (name)}
                    <span class="inline-flex items-center gap-1.5 rounded-full border border-white/8 bg-[#090b11] pl-2.5 pr-1.5 py-1 text-[11px] text-[#94a3b8]">
                      <span class="line-through">{name}</span>
                      <button
                        type="button"
                        onclick={() => void discover.unmuteArtist(name)}
                        disabled={discover.isUpdatingArtist}
                        aria-label={`Restaurar artista ${name}`}
                        title="Restaurar en Radar"
                        class="rounded-full p-0.5 text-[#a1a1aa] hover:bg-emerald-500/20 hover:text-emerald-200 cursor-pointer"
                      >
                        <RotateCcw class="w-3 h-3" />
                      </button>
                    </span>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {/if}
      </div>

      <!-- Radar Filter & Restore Bar -->
      {#if feed}
        <div class="flex flex-wrap items-center justify-between gap-2.5">
          <div
            role="group"
            aria-label="Filtrar lanzamientos del Radar"
            class="inline-flex flex-wrap items-center gap-1 rounded-xl border border-white/8 bg-[#0c0f17] p-1"
          >
            <button
              type="button"
              onclick={() => (discover.radarOnlyNew = true)}
              aria-pressed={discover.radarOnlyNew}
              class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                discover.radarOnlyNew
                  ? "bg-indigo-500/20 text-white border border-indigo-400/35"
                  : "text-[#a1a1aa] border border-transparent hover:text-white"
              }`}
            >
              <Sparkles class={`w-3 h-3 ${discover.radarOnlyNew ? "text-indigo-300" : ""}`} />
              <span>Solo nuevos</span>
              <span class="font-tech text-[10px] opacity-80">{discover.newRadarCount}</span>
            </button>
            <button
              type="button"
              onclick={() => (discover.radarOnlyNew = false)}
              aria-pressed={!discover.radarOnlyNew}
              class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                !discover.radarOnlyNew
                  ? "bg-indigo-500/20 text-white border border-indigo-400/35"
                  : "text-[#a1a1aa] border border-transparent hover:text-white"
              }`}
            >
              <span>Ver todos (incl. descargados/ocultos)</span>
              <span class="font-tech text-[10px] opacity-80">{feed.radar_releases.length}</span>
            </button>
          </div>

          {#if discover.dismissedCount > 0}
            <button
              type="button"
              onclick={() => void discover.clearDismissed()}
              disabled={discover.isUpdatingDismiss}
              class="inline-flex items-center gap-1.5 rounded-xl border border-white/10 bg-white/4 hover:bg-white/10 px-3 py-1.5 text-[11px] font-medium text-[#e4e4e7] transition-colors cursor-pointer disabled:opacity-45"
              title="Volver a mostrar todos los elementos ocultados"
            >
              <RotateCcw class="w-3 h-3 text-indigo-300" />
              <span>Restaurar ocultos ({discover.dismissedCount})</span>
            </button>
          {/if}
        </div>
      {/if}

      <!-- Radar Releases List -->
      {#if discover.isLoadingFeed && !feed}
        <div class="studio-card py-14 flex flex-col items-center justify-center gap-3 text-xs text-[#a1a1aa]">
          <Loader2 class="w-6 h-6 animate-spin text-indigo-400" />
          <span>Analizando lanzamientos recientes de tus artistas…</span>
        </div>
      {:else if !feed || feed.radar_releases.length === 0}
        <div class="studio-card border-dashed py-12 px-6 flex flex-col items-center justify-center text-center space-y-3">
          <div class="flex h-12 w-12 items-center justify-center rounded-2xl border border-indigo-400/25 bg-indigo-500/12 text-indigo-300">
            <Compass class="w-6 h-6" />
          </div>
          <div class="space-y-1 max-w-md">
            <p class="text-sm font-semibold text-[#f4f4f5]">Tu Radar está listo para despegar</p>
            <p class="text-xs text-[#a1a1aa]">
              Sigue tus artistas favoritos en <strong class="text-[#e4e4e7]">Mis artistas</strong> o explora los éxitos de {discover.selectedCountryOption.name} y globales.
            </p>
          </div>
          <div class="flex flex-wrap items-center justify-center gap-2 pt-1">
            <button
              type="button"
              onclick={() => (showArtistsDrawer = true)}
              class="studio-btn-primary inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer"
            >
              <Plus class="w-3.5 h-3.5" />
              <span>Añadir artistas</span>
            </button>
            <button
              type="button"
              onclick={() => (discover.activeSubTab = "trends")}
              class="inline-flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-4 py-2 text-xs font-medium text-[#f4f4f5] cursor-pointer"
            >
              <Flame class="w-3.5 h-3.5 text-amber-300" />
              <span>Ver Tendencias</span>
            </button>
          </div>
        </div>
      {:else if discover.visibleRadarReleases.length === 0}
        <div class="studio-card border-dashed py-12 px-6 flex flex-col items-center justify-center text-center space-y-3">
          <div class="flex h-12 w-12 items-center justify-center rounded-2xl border border-emerald-500/30 bg-emerald-500/12 text-emerald-300">
            <Check class="w-6 h-6 stroke-[2.5]" />
          </div>
          <div class="space-y-1 max-w-md">
            <p class="text-sm font-semibold text-[#f4f4f5]">¡Estás al día con tu Radar!</p>
            <p class="text-xs text-[#a1a1aa]">
              Ya descargaste u ocultaste los <strong class="text-[#e4e4e7] font-tech">{feed.radar_releases.length}</strong> lanzamientos recientes detectados.
            </p>
          </div>
          <div class="flex flex-wrap items-center justify-center gap-2 pt-1">
            <button
              type="button"
              onclick={() => (discover.radarOnlyNew = false)}
              class="inline-flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-4 py-2 text-xs font-medium text-[#f4f4f5] cursor-pointer"
            >
              <span>Ver todos ({feed.radar_releases.length})</span>
            </button>
            {#if discover.dismissedCount > 0}
              <button
                type="button"
                onclick={() => void discover.clearDismissed()}
                class="inline-flex items-center gap-1.5 rounded-xl border border-indigo-400/35 bg-indigo-500/15 hover:bg-indigo-500/25 px-4 py-2 text-xs font-medium text-indigo-100 cursor-pointer"
              >
                <RotateCcw class="w-3.5 h-3.5" />
                <span>Restaurar ocultos</span>
              </button>
            {/if}
          </div>
        </div>
      {:else}
        <div class="grid grid-cols-1 lg:grid-cols-2 gap-3">
          {#each discover.visibleRadarReleases as rel (rel.id)}
            {@const dl = downloads.getLatestForUrl(rel.download_url, "audio")}
            {@const isDownloading = Boolean(dl && isActiveStatus(dl.status))}
            {@const relDate = formatReleaseDate(rel.release_date)}
            {@const dismissed = discover.isDismissed(rel.id)}
            {@const fresh = isFreshRelease(rel.release_date)}
            {@const dimmed = dismissed || rel.in_library}
            <article
              class={`studio-elevated p-3.5 flex flex-col gap-3 hover:border-white/16 hover:bg-[#1a1f2e] transition-all ${
                dimmed ? "opacity-70 hover:opacity-100" : ""
              }`}
            >
              <div class="flex items-start gap-3">
                <div class="relative h-16 w-16 shrink-0 overflow-hidden rounded-xl border border-white/10 bg-[#090b11]">
                  {#if rel.thumbnail}
                    <img
                      src={rel.thumbnail}
                      alt={rel.title}
                      referrerpolicy="no-referrer"
                      loading="lazy"
                      class="h-full w-full object-cover"
                    />
                  {:else}
                    <div class="flex h-full w-full items-center justify-center bg-gradient-to-br from-indigo-950/60 to-violet-950/50 text-indigo-300/70">
                      <Disc3 class="w-6 h-6" />
                    </div>
                  {/if}
                </div>

                <div class="min-w-0 flex-1 space-y-1.5">
                  <div class="flex flex-wrap items-center gap-1.5">
                    {#if dismissed}
                      <span class="inline-flex items-center gap-1 rounded-full border border-white/15 bg-white/8 px-2 py-0.5 text-[10px] font-semibold text-[#d4d4d8]">
                        <EyeOff class="w-2.5 h-2.5" />
                        <span>Oculto / Descargado</span>
                      </span>
                    {:else if rel.in_library}
                      <span class="inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-2 py-0.5 text-[10px] font-semibold text-emerald-300">
                        <Check class="w-2.5 h-2.5 stroke-[3]" />
                        <span>En tu PC</span>
                      </span>
                    {:else if rel.is_related_artist}
                      <span class="inline-flex items-center gap-1 rounded-full border border-cyan-400/35 bg-cyan-500/15 px-2 py-0.5 text-[10px] font-semibold text-cyan-200 max-w-full">
                        <Sparkles class="w-2.5 h-2.5 shrink-0" />
                        <span class="truncate">
                          {rel.related_to ? `Similar a ${rel.related_to}` : "Artista similar"}
                        </span>
                      </span>
                    {:else if fresh}
                      <span class="inline-flex items-center gap-1 rounded-full border border-indigo-400/40 bg-indigo-500/20 px-2 py-0.5 text-[10px] font-semibold text-indigo-100">
                        <Sparkles class="w-2.5 h-2.5" />
                        <span>Estreno</span>
                      </span>
                    {:else}
                      <span class="inline-flex items-center gap-1 rounded-full border border-sky-400/30 bg-sky-500/12 px-2 py-0.5 text-[10px] font-semibold text-sky-200">
                        <Clock class="w-2.5 h-2.5" />
                        <span>Reciente</span>
                      </span>
                    {/if}

                    {#if rel.is_related_artist && rel.related_to && dimmed}
                      <span class="rounded-md border border-cyan-400/25 bg-cyan-500/10 px-1.5 py-0.5 text-[10px] font-medium text-cyan-200/90 truncate max-w-[160px]">
                        Similar a {rel.related_to}
                      </span>
                    {/if}

                    <span class="rounded-md border border-white/10 bg-white/5 px-1.5 py-0.5 text-[10px] font-medium text-[#e4e4e7]">
                      {rel.kind === "album" ? `Álbum · ${rel.track_count} pistas` : "Single"}
                    </span>

                    {#if rel.from_followed && !rel.is_related_artist}
                      <span class="rounded-md border border-violet-400/25 bg-violet-500/12 px-1.5 py-0.5 text-[10px] font-medium text-violet-200">
                        Seguido
                      </span>
                    {/if}
                  </div>

                  <h3 class="text-xs sm:text-[13px] font-semibold text-[#f4f4f5] leading-snug line-clamp-1" title={rel.title}>
                    {rel.title}
                  </h3>
                  <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-[#a1a1aa]">
                    <span class="truncate max-w-[180px] text-[#d4d4d8]">{rel.artist}</span>
                    {#if relDate}
                      <span class="font-tech shrink-0">{relDate}</span>
                    {/if}
                  </div>
                </div>
              </div>

              <div class="flex items-center justify-between gap-2 pt-0.5">
                <div>
                  {#if dismissed}
                    <button
                      type="button"
                      onclick={() => void discover.undismissItem(rel.id)}
                      title="Restaurar en Radar"
                      aria-label={`Restaurar ${rel.title} en Radar`}
                      class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/4 hover:bg-emerald-500/15 hover:border-emerald-500/35 px-2 py-1.5 text-[11px] font-medium text-[#a1a1aa] hover:text-emerald-200 transition-colors cursor-pointer"
                    >
                      <RotateCcw class="w-3.5 h-3.5" />
                      <span>Restaurar</span>
                    </button>
                  {:else}
                    <button
                      type="button"
                      onclick={() => void discover.dismissItem(rel.id, { label: rel.title })}
                      title="Ocultar / Ya lo tengo"
                      aria-label={`Ocultar ${rel.title} (ya lo tengo)`}
                      class="inline-flex items-center justify-center rounded-lg border border-white/8 bg-white/4 hover:border-white/20 hover:bg-white/10 p-1.5 text-[#a1a1aa] hover:text-white transition-colors cursor-pointer"
                    >
                      <EyeOff class="w-3.5 h-3.5" />
                    </button>
                  {/if}
                </div>

                <div class="flex items-center gap-2">
                  <button
                    type="button"
                    onclick={() => void openExternalLink(ytMusicSearchUrl(rel.artist, rel.title))}
                    title="Escuchar en YouTube Music"
                    class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/4 hover:bg-white/10 px-2.5 py-1.5 text-[11px] font-medium text-[#a1a1aa] hover:text-white transition-colors cursor-pointer"
                  >
                    <ExternalLink class="w-3.5 h-3.5" />
                    <span>YT Music</span>
                  </button>

                  {#if rel.kind === "album"}
                    <button
                      type="button"
                      onclick={() => void discover.openAlbum(rel.album_url, onopenurl, rel.id)}
                      class="studio-btn-primary inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold cursor-pointer"
                    >
                      <ListMusic class="w-3.5 h-3.5" />
                      <span>Ver pistas</span>
                    </button>
                  {:else if isDownloading && dl}
                    <div class="inline-flex items-center gap-1.5 rounded-lg border border-indigo-400/35 bg-indigo-500/20 px-2.5 py-1.5 font-tech text-[11px] text-indigo-100">
                      <Loader2 class="w-3 h-3 animate-spin" />
                      <span>{dl.status === "queued" ? "En cola" : `${Math.round(dl.percent)}%`}</span>
                      <button
                        type="button"
                        onclick={() => downloads.cancel(dl.id)}
                        aria-label="Cancelar descarga"
                        class="ml-0.5 rounded p-0.5 text-rose-300 hover:bg-rose-500/25 cursor-pointer"
                      >
                        <Square class="w-2.5 h-2.5 fill-current" />
                      </button>
                    </div>
                  {:else}
                    <button
                      type="button"
                      onclick={() => handleDownloadRadarSingle(rel)}
                      class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold cursor-pointer transition-colors ${
                        rel.in_library
                          ? "border border-emerald-500/35 bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/22"
                          : "studio-btn-primary"
                      }`}
                    >
                      {#if isRemoteTarget}
                        <Monitor class="w-3.5 h-3.5" />
                      {:else}
                        <Download class="w-3.5 h-3.5" />
                      {/if}
                      <span>{rel.in_library ? `Re-descargar ${audioFormatLabel}` : `Descargar ${audioFormatLabel}`}</span>
                    </button>
                  {/if}
                </div>
              </div>
            </article>
          {/each}
        </div>
      {/if}
    </div>

  <!-- SUB-TAB 2: TENDENCIAS (COUNTRY + GLOBAL TOGETHER) -->
  {:else if discover.activeSubTab === "trends"}
    {#if discover.isLoadingFeed && !feed}
      <div class="studio-card py-14 flex flex-col items-center justify-center gap-3 text-xs text-[#a1a1aa]">
        <Loader2 class="w-6 h-6 animate-spin text-indigo-400" />
        <span>Cargando éxitos de {discover.selectedCountryOption.name} y globales…</span>
      </div>
    {:else if feed}
      <div class="space-y-6">
        <!-- Section A: Top Selected Country (Argentina by default) -->
        <section class="studio-card p-4 sm:p-5 space-y-4">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <div class="flex h-8 w-8 items-center justify-center rounded-lg border border-indigo-400/30 bg-indigo-500/15 text-indigo-300">
                <Flame class="w-4 h-4" />
              </div>
              <div>
                <h2 class="text-sm font-semibold text-[#f4f4f5]">
                  Top {discover.selectedCountryOption.name}
                </h2>
                <p class="text-[11px] text-[#a1a1aa]">
                  Canciones y álbumes más escuchados en {discover.selectedCountryOption.name} ahora.
                </p>
              </div>
            </div>
            <span class="rounded-full border border-white/10 bg-white/5 px-2.5 py-0.5 font-tech text-[11px] text-[#e4e4e7]">
              {discover.country.toUpperCase()}
            </span>
          </div>

          <!-- Country Top Songs -->
          {#if feed.country_songs.length > 0}
            <div class="space-y-2">
              <h3 class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                Top Canciones ({feed.country_songs.length})
              </h3>
              <div class="grid grid-cols-1 xl:grid-cols-2 gap-2.5">
                {#each feed.country_songs as track (track.id)}
                  {@const dl = downloads.getLatestForUrl(track.download_url, "audio")}
                  {@const isDownloading = Boolean(dl && isActiveStatus(dl.status))}
                  {@const dur = formatDuration(track.duration, track.duration_string)}
                  <div class="flex items-center gap-3 rounded-xl border border-white/8 bg-[#0d1018] hover:border-white/16 px-3 py-2.5 transition-colors">
                    <span class="font-tech text-xs font-semibold text-[#94a3b8] w-5 text-right shrink-0">
                      #{track.rank}
                    </span>
                    <div class="h-11 w-11 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-[#090b11]">
                      {#if track.thumbnail}
                        <img
                          src={track.thumbnail}
                          alt={track.title}
                          referrerpolicy="no-referrer"
                          loading="lazy"
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <div class="flex h-full w-full items-center justify-center text-indigo-300/70">
                          <Music class="w-4 h-4" />
                        </div>
                      {/if}
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-xs font-semibold text-[#f4f4f5]" title={track.title}>
                        {track.title}
                      </div>
                      <div class="flex items-center gap-1.5 text-[11px] text-[#a1a1aa] mt-0.5">
                        <span class="truncate">{track.artist}</span>
                        {#if dur}
                          <span class="font-tech shrink-0">· {dur}</span>
                        {/if}
                        {#if track.in_library}
                          <span class="inline-flex items-center gap-0.5 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-1.5 py-0.2 text-[10px] font-medium text-emerald-300 shrink-0">
                            <Check class="w-2.5 h-2.5 stroke-[3]" />
                            <span>En PC</span>
                          </span>
                        {/if}
                      </div>
                    </div>
                    <div class="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        onclick={() =>
                          void openExternalLink(
                            track.external_url || ytMusicSearchUrl(track.artist, track.title)
                          )}
                        aria-label={`Escuchar ${track.title}`}
                        title="Abrir vista previa"
                        class="rounded-lg border border-white/8 bg-white/4 p-1.5 text-[#a1a1aa] hover:bg-white/10 hover:text-white cursor-pointer"
                      >
                        <ExternalLink class="w-3.5 h-3.5" />
                      </button>
                      {#if isDownloading && dl}
                        <span class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/35 bg-indigo-500/20 px-2 py-1.5 font-tech text-[11px] text-indigo-100">
                          <Loader2 class="w-3 h-3 animate-spin" />
                          <span>{Math.round(dl.percent)}%</span>
                        </span>
                      {:else}
                        <button
                          type="button"
                          onclick={() => handleDownloadDiscoverTrack(track)}
                          aria-label={`Descargar ${track.title}`}
                          title={isRemoteTarget ? `Enviar ${audioFormatLabel} a PC` : `Descargar ${audioFormatLabel}`}
                          class={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11px] font-semibold cursor-pointer transition-colors ${
                            track.in_library
                              ? "border border-emerald-500/35 bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/22"
                              : "studio-btn-primary"
                          }`}
                        >
                          <Download class="w-3 h-3" />
                          <span>{audioFormatLabel}</span>
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          <!-- Country Top Albums -->
          {#if feed.country_albums.length > 0}
            <div class="space-y-2 pt-1">
              <h3 class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                Top Álbumes ({feed.country_albums.length})
              </h3>
              <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                {#each feed.country_albums as album (album.id)}
                  {@const albumDismissed = discover.isDismissed(album.id)}
                  {@const albumDimmed = album.in_library || albumDismissed}
                  <article
                    class={`rounded-xl border border-white/8 bg-[#0d1018] hover:border-white/16 p-3 flex items-center gap-3 transition-all ${
                      albumDimmed ? "opacity-70 hover:opacity-100" : ""
                    }`}
                  >
                    <div class="relative h-14 w-14 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-[#090b11]">
                      {#if album.thumbnail}
                        <img
                          src={album.thumbnail}
                          alt={album.title}
                          referrerpolicy="no-referrer"
                          loading="lazy"
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <div class="flex h-full w-full items-center justify-center text-indigo-300/70">
                          <Disc3 class="w-5 h-5" />
                        </div>
                      {/if}
                      <span class="absolute top-1 left-1 rounded bg-black/75 px-1 py-0.2 font-tech text-[10px] font-semibold text-white">
                        #{album.rank}
                      </span>
                    </div>
                    <div class="min-w-0 flex-1 space-y-1">
                      <div class="truncate text-xs font-semibold text-[#f4f4f5]" title={album.title}>
                        {album.title}
                      </div>
                      <div class="truncate text-[11px] text-[#a1a1aa]">{album.artist}</div>
                      <div class="flex items-center gap-1.5 pt-0.5">
                        {#if album.in_library || albumDismissed}
                          <span class="inline-flex items-center gap-0.5 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-1.5 py-0.2 text-[10px] font-medium text-emerald-300">
                            <Check class="w-2.5 h-2.5 stroke-[3]" />
                            <span>En PC</span>
                          </span>
                        {/if}
                        <button
                          type="button"
                          onclick={() => handleOpenAlbum(album)}
                          class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/30 bg-indigo-500/15 hover:bg-indigo-500/25 px-2 py-1 text-[11px] font-medium text-indigo-100 transition-colors cursor-pointer"
                        >
                          <ListMusic class="w-3 h-3" />
                          <span>Ver pistas</span>
                        </button>
                        {#if albumDismissed}
                          <button
                            type="button"
                            onclick={() => void discover.undismissItem(album.id)}
                            title="Restaurar álbum"
                            aria-label={`Restaurar ${album.title}`}
                            class="rounded-lg border border-white/8 bg-white/4 p-1 text-[#a1a1aa] hover:bg-emerald-500/15 hover:text-emerald-200 transition-colors cursor-pointer"
                          >
                            <RotateCcw class="w-3 h-3" />
                          </button>
                        {:else}
                          <button
                            type="button"
                            onclick={() => void discover.dismissItem(album.id, { label: album.title })}
                            title="Ocultar / Ya lo tengo"
                            aria-label={`Marcar ${album.title} como ya descargado`}
                            class="rounded-lg border border-white/8 bg-white/4 p-1 text-[#a1a1aa] hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
                          >
                            <EyeOff class="w-3 h-3" />
                          </button>
                        {/if}
                      </div>
                    </div>
                  </article>
                {/each}
              </div>
            </div>
          {/if}
        </section>

        <!-- Section B: Global Hits (ALWAYS shown alongside Country!) -->
        <section class="studio-card p-4 sm:p-5 space-y-4">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <div class="flex h-8 w-8 items-center justify-center rounded-lg border border-violet-400/30 bg-violet-500/15 text-violet-300">
                <Globe class="w-4 h-4" />
              </div>
              <div>
                <h2 class="text-sm font-semibold text-[#f4f4f5]">Éxitos Globales</h2>
                <p class="text-[11px] text-[#a1a1aa]">
                  Lo más escuchado en el mundo, siempre disponible junto a tu país.
                </p>
              </div>
            </div>
            <span class="rounded-full border border-violet-400/30 bg-violet-500/12 px-2.5 py-0.5 font-tech text-[11px] text-violet-200">
              GLOBAL
            </span>
          </div>

          <!-- Global Top Songs -->
          {#if feed.global_songs.length > 0}
            <div class="space-y-2">
              <h3 class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                Canciones Globales ({feed.global_songs.length})
              </h3>
              <div class="grid grid-cols-1 xl:grid-cols-2 gap-2.5">
                {#each feed.global_songs as track (track.id)}
                  {@const dl = downloads.getLatestForUrl(track.download_url, "audio")}
                  {@const isDownloading = Boolean(dl && isActiveStatus(dl.status))}
                  {@const dur = formatDuration(track.duration, track.duration_string)}
                  <div class="flex items-center gap-3 rounded-xl border border-white/8 bg-[#0d1018] hover:border-white/16 px-3 py-2.5 transition-colors">
                    <span class="font-tech text-xs font-semibold text-[#94a3b8] w-5 text-right shrink-0">
                      #{track.rank}
                    </span>
                    <div class="h-11 w-11 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-[#090b11]">
                      {#if track.thumbnail}
                        <img
                          src={track.thumbnail}
                          alt={track.title}
                          referrerpolicy="no-referrer"
                          loading="lazy"
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <div class="flex h-full w-full items-center justify-center text-violet-300/70">
                          <Music class="w-4 h-4" />
                        </div>
                      {/if}
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="truncate text-xs font-semibold text-[#f4f4f5]" title={track.title}>
                        {track.title}
                      </div>
                      <div class="flex items-center gap-1.5 text-[11px] text-[#a1a1aa] mt-0.5">
                        <span class="truncate">{track.artist}</span>
                        {#if dur}
                          <span class="font-tech shrink-0">· {dur}</span>
                        {/if}
                        {#if track.in_library}
                          <span class="inline-flex items-center gap-0.5 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-1.5 py-0.2 text-[10px] font-medium text-emerald-300 shrink-0">
                            <Check class="w-2.5 h-2.5 stroke-[3]" />
                            <span>En PC</span>
                          </span>
                        {/if}
                      </div>
                    </div>
                    <div class="flex items-center gap-1.5 shrink-0">
                      <button
                        type="button"
                        onclick={() =>
                          void openExternalLink(
                            track.external_url || ytMusicSearchUrl(track.artist, track.title)
                          )}
                        aria-label={`Escuchar ${track.title}`}
                        title="Abrir vista previa"
                        class="rounded-lg border border-white/8 bg-white/4 p-1.5 text-[#a1a1aa] hover:bg-white/10 hover:text-white cursor-pointer"
                      >
                        <ExternalLink class="w-3.5 h-3.5" />
                      </button>
                      {#if isDownloading && dl}
                        <span class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/35 bg-indigo-500/20 px-2 py-1.5 font-tech text-[11px] text-indigo-100">
                          <Loader2 class="w-3 h-3 animate-spin" />
                          <span>{Math.round(dl.percent)}%</span>
                        </span>
                      {:else}
                        <button
                          type="button"
                          onclick={() => handleDownloadDiscoverTrack(track)}
                          aria-label={`Descargar ${track.title}`}
                          title={isRemoteTarget ? `Enviar ${audioFormatLabel} a PC` : `Descargar ${audioFormatLabel}`}
                          class={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1.5 text-[11px] font-semibold cursor-pointer transition-colors ${
                            track.in_library
                              ? "border border-emerald-500/35 bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/22"
                              : "studio-btn-primary"
                          }`}
                        >
                          <Download class="w-3 h-3" />
                          <span>{audioFormatLabel}</span>
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            </div>
          {/if}

          <!-- Global Top Albums -->
          {#if feed.global_albums.length > 0}
            <div class="space-y-2 pt-1">
              <h3 class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
                Álbumes Globales ({feed.global_albums.length})
              </h3>
              <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                {#each feed.global_albums as album (album.id)}
                  {@const albumDismissed = discover.isDismissed(album.id)}
                  {@const albumDimmed = album.in_library || albumDismissed}
                  <article
                    class={`rounded-xl border border-white/8 bg-[#0d1018] hover:border-white/16 p-3 flex items-center gap-3 transition-all ${
                      albumDimmed ? "opacity-70 hover:opacity-100" : ""
                    }`}
                  >
                    <div class="relative h-14 w-14 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-[#090b11]">
                      {#if album.thumbnail}
                        <img
                          src={album.thumbnail}
                          alt={album.title}
                          referrerpolicy="no-referrer"
                          loading="lazy"
                          class="h-full w-full object-cover"
                        />
                      {:else}
                        <div class="flex h-full w-full items-center justify-center text-violet-300/70">
                          <Disc3 class="w-5 h-5" />
                        </div>
                      {/if}
                      <span class="absolute top-1 left-1 rounded bg-black/75 px-1 py-0.2 font-tech text-[10px] font-semibold text-white">
                        #{album.rank}
                      </span>
                    </div>
                    <div class="min-w-0 flex-1 space-y-1">
                      <div class="truncate text-xs font-semibold text-[#f4f4f5]" title={album.title}>
                        {album.title}
                      </div>
                      <div class="truncate text-[11px] text-[#a1a1aa]">{album.artist}</div>
                      <div class="flex items-center gap-1.5 pt-0.5">
                        {#if album.in_library || albumDismissed}
                          <span class="inline-flex items-center gap-0.5 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-1.5 py-0.2 text-[10px] font-medium text-emerald-300">
                            <Check class="w-2.5 h-2.5 stroke-[3]" />
                            <span>En PC</span>
                          </span>
                        {/if}
                        <button
                          type="button"
                          onclick={() => handleOpenAlbum(album)}
                          class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/30 bg-indigo-500/15 hover:bg-indigo-500/25 px-2 py-1 text-[11px] font-medium text-indigo-100 transition-colors cursor-pointer"
                        >
                          <ListMusic class="w-3 h-3" />
                          <span>Ver pistas</span>
                        </button>
                        {#if albumDismissed}
                          <button
                            type="button"
                            onclick={() => void discover.undismissItem(album.id)}
                            title="Restaurar álbum"
                            aria-label={`Restaurar ${album.title}`}
                            class="rounded-lg border border-white/8 bg-white/4 p-1 text-[#a1a1aa] hover:bg-emerald-500/15 hover:text-emerald-200 transition-colors cursor-pointer"
                          >
                            <RotateCcw class="w-3 h-3" />
                          </button>
                        {:else}
                          <button
                            type="button"
                            onclick={() => void discover.dismissItem(album.id, { label: album.title })}
                            title="Ocultar / Ya lo tengo"
                            aria-label={`Marcar ${album.title} como ya descargado`}
                            class="rounded-lg border border-white/8 bg-white/4 p-1 text-[#a1a1aa] hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
                          >
                            <EyeOff class="w-3 h-3" />
                          </button>
                        {/if}
                      </div>
                    </div>
                  </article>
                {/each}
              </div>
            </div>
          {/if}
        </section>
      </div>
    {/if}

  <!-- SUB-TAB 3: PLAYLISTS FAMOSAS -->
  {:else if discover.activeSubTab === "playlists"}
    <div class="space-y-4">
      <!-- Category Pills + Rotating Batch Header -->
      <div class="studio-card p-3.5 sm:p-4 space-y-3">
        <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5">
          <div class="space-y-0.5">
            <h2 class="text-sm font-semibold text-[#f4f4f5]">
              Playlists curadas · {discover.selectedPlaylistCategoryOption.label}
            </h2>
            <p class="text-[11px] text-[#a1a1aa]">
              Filtra por género o rota entre tandas para descubrir nuevas selecciones.
            </p>
          </div>

          <div class="flex flex-wrap items-center gap-2 shrink-0">
            {#if discover.hiddenPlaylistsCount > 0}
              <button
                type="button"
                onclick={() => discover.restoreHiddenPlaylists()}
                class="inline-flex items-center gap-1.5 rounded-xl border border-white/10 bg-white/4 hover:bg-white/10 px-3 py-2 text-[11px] font-medium text-[#e4e4e7] transition-colors cursor-pointer"
              >
                <RotateCcw class="w-3.5 h-3.5 text-indigo-300" />
                <span>Mostrar ocultas ({discover.hiddenPlaylistsCount})</span>
              </button>
            {/if}

            <button
              type="button"
              onclick={() => void discover.nextPlaylistPage(false)}
              disabled={discover.isLoadingFeed}
              class="inline-flex items-center gap-1.5 rounded-xl border border-indigo-400/35 bg-indigo-500/15 hover:bg-indigo-500/25 px-3.5 py-2 text-xs font-semibold text-indigo-100 transition-colors cursor-pointer disabled:opacity-50"
              title="Cargar la siguiente tanda de playlists de esta categoría"
            >
              {#if discover.isLoadingFeed}
                <Loader2 class="w-3.5 h-3.5 animate-spin" />
              {:else}
                <Shuffle class="w-3.5 h-3.5" />
              {/if}
              <span>
                Ver otras playlists (Tanda {discover.playlistPage + 1}/{DISCOVER_PLAYLIST_PAGE_COUNT})
              </span>
            </button>
          </div>
        </div>

        <div
          role="group"
          aria-label="Categorías de playlists"
          class="flex flex-wrap gap-1.5 pt-0.5"
        >
          {#each DISCOVER_PLAYLIST_CATEGORIES as cat (cat.id)}
            {@const active = discover.playlistCategory === cat.id}
            <button
              type="button"
              onclick={() => void discover.setPlaylistCategory(cat.id)}
              disabled={discover.isLoadingFeed}
              aria-pressed={active}
              class={`rounded-full px-3 py-1 text-xs font-medium transition-colors cursor-pointer disabled:opacity-60 ${
                active
                  ? "border border-indigo-400/45 bg-indigo-500/22 text-white"
                  : "border border-white/10 bg-[#0d1018] text-[#a1a1aa] hover:border-white/20 hover:text-[#f4f4f5]"
              }`}
            >
              {cat.label}
            </button>
          {/each}
        </div>
      </div>

      {#if discover.isLoadingFeed && !feed}
        <div class="studio-card py-14 flex flex-col items-center justify-center gap-3 text-xs text-[#a1a1aa]">
          <Loader2 class="w-6 h-6 animate-spin text-indigo-400" />
          <span>Cargando playlists populares…</span>
        </div>
      {:else if !feed || discover.visibleFamousPlaylists.length === 0}
        <div class="studio-card border-dashed py-12 px-6 text-center space-y-3">
          <ListMusic class="w-7 h-7 text-[#94a3b8] mx-auto" />
          <div class="space-y-1">
            <p class="text-sm font-medium text-[#f4f4f5]">
              {discover.hiddenPlaylistsCount > 0
                ? "Ocultaste todas las playlists de esta tanda"
                : "No hay playlists disponibles en esta tanda"}
            </p>
            <p class="text-xs text-[#a1a1aa]">
              Prueba cambiar de tanda o elegir otra categoría para explorar más playlists.
            </p>
          </div>
          <div class="flex flex-wrap items-center justify-center gap-2 pt-1">
            <button
              type="button"
              onclick={() => void discover.nextPlaylistPage(false)}
              disabled={discover.isLoadingFeed}
              class="studio-btn-primary inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer disabled:opacity-50"
            >
              <Shuffle class="w-3.5 h-3.5" />
              <span>Ver otras playlists</span>
            </button>
            {#if discover.hiddenPlaylistsCount > 0}
              <button
                type="button"
                onclick={() => discover.restoreHiddenPlaylists()}
                class="inline-flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-4 py-2 text-xs font-medium text-[#f4f4f5] cursor-pointer"
              >
                <RotateCcw class="w-3.5 h-3.5" />
                <span>Mostrar ocultas</span>
              </button>
            {/if}
          </div>
        </div>
      {:else}
        <div
          class={`grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3.5 transition-opacity ${
            discover.isLoadingFeed ? "opacity-60 pointer-events-none" : ""
          }`}
        >
          {#each discover.visibleFamousPlaylists as pl (pl.id)}
            {@const isOpening = discover.openingPlaylistId === pl.id}
            {@const plDownloaded = Boolean(pl.in_library || discover.isDismissed(pl.id))}
            <article
              class={`studio-elevated overflow-hidden flex flex-col hover:border-white/16 transition-all ${
                plDownloaded ? "opacity-70 hover:opacity-100" : ""
              }`}
            >
              <div class="relative h-36 w-full bg-[#090b11] overflow-hidden">
                {#if pl.thumbnail}
                  <img
                    src={pl.thumbnail}
                    alt={pl.title}
                    referrerpolicy="no-referrer"
                    loading="lazy"
                    class="h-full w-full object-cover"
                  />
                {:else}
                  <div class="flex h-full w-full items-center justify-center bg-gradient-to-br from-indigo-950/70 to-violet-950/60 text-indigo-300/70">
                    <ListMusic class="w-10 h-10" />
                  </div>
                {/if}

                {#if plDownloaded}
                  <span class="absolute top-2 left-2 inline-flex items-center gap-1 rounded-full border border-emerald-500/45 bg-black/75 px-2 py-0.5 text-[10px] font-semibold text-emerald-300 backdrop-blur-xs">
                    <Check class="w-2.5 h-2.5 stroke-[3]" />
                    <span>Descargada</span>
                  </span>
                {/if}

                <button
                  type="button"
                  onclick={() =>
                    void discover.dismissItem(pl.id, {
                      hidePlaylist: true,
                      label: pl.title
                    })}
                  title="Ocultar / Ya la tengo"
                  aria-label={`Ocultar playlist ${pl.title}`}
                  class="absolute top-2 right-2 rounded-lg border border-white/15 bg-black/65 hover:bg-black/85 p-1.5 text-[#d4d4d8] hover:text-white backdrop-blur-xs transition-colors cursor-pointer"
                >
                  <EyeOff class="w-3.5 h-3.5" />
                </button>

                <span class="absolute bottom-2 right-2 inline-flex items-center gap-1 rounded-md bg-black/80 px-2 py-0.5 font-tech text-[11px] font-semibold text-white backdrop-blur-xs">
                  <Music class="w-3 h-3 text-indigo-300" />
                  <span>{pl.track_count} pistas</span>
                </span>
              </div>

              <div class="p-3.5 flex flex-1 flex-col justify-between gap-3">
                <div class="space-y-1 min-w-0">
                  <h3 class="text-sm font-semibold text-[#f4f4f5] leading-snug line-clamp-2" title={pl.title}>
                    {pl.title}
                  </h3>
                  {#if pl.creator}
                    <p class="text-[11px] text-[#a1a1aa] truncate">Por {pl.creator}</p>
                  {/if}
                </div>

                <button
                  type="button"
                  onclick={() => void discover.openPlaylist(pl, onopenurl)}
                  disabled={discover.openingPlaylistId !== null}
                  class={`inline-flex w-full items-center justify-center gap-1.5 rounded-xl px-3.5 py-2 text-xs font-semibold cursor-pointer disabled:opacity-50 transition-colors ${
                    plDownloaded
                      ? "border border-emerald-500/35 bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/22"
                      : "studio-btn-primary"
                  }`}
                >
                  {#if isOpening}
                    <Loader2 class="w-3.5 h-3.5 animate-spin" />
                    <span>Cargando pistas…</span>
                  {:else}
                    <ListMusic class="w-3.5 h-3.5" />
                    <span>{plDownloaded ? "Ver pistas de nuevo" : "Ver pistas"}</span>
                  {/if}
                </button>
              </div>
            </article>
          {/each}
        </div>
      {/if}
    </div>

  <!-- SUB-TAB 4: WATCHLIST -->
  {:else}
    {#if isAndroid}
      <div class="studio-card border-dashed py-12 px-6 text-center space-y-2.5">
        <div class="flex h-11 w-11 items-center justify-center rounded-2xl border border-indigo-400/25 bg-indigo-500/12 text-indigo-300 mx-auto">
          <Radio class="w-5 h-5" />
        </div>
        <h2 class="text-sm font-semibold text-[#f4f4f5]">Watchlist en tu PC</h2>
        <p class="text-xs text-[#a1a1aa] max-w-md mx-auto leading-relaxed">
          La sincronización automática de playlists se gestiona desde SnapStream en tu escritorio para descargar nuevas pistas directamente en tu biblioteca de música.
        </p>
      </div>
    {:else}
      <div class="space-y-4">
        <!-- Add Watchlist Form -->
        <div class="studio-card p-4 space-y-3">
          <div class="space-y-0.5">
            <h2 class="text-sm font-semibold text-[#f4f4f5]">Monitorizar nueva playlist</h2>
            <p class="text-xs text-[#a1a1aa]">
              SnapStream comprobará periódicamente si se añadieron pistas nuevas y las descargará automáticamente sin duplicar.
            </p>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
            <div class="sm:col-span-2">
              <input
                type="url"
                bind:value={wlUrl}
                onkeydown={(e) => e.key === "Enter" && void handleAddWatchlist()}
                placeholder="https://… (URL de playlist de YouTube, YouTube Music, Spotify, Apple Music o Deezer)"
                aria-label="URL de playlist para Watchlist"
                class="w-full rounded-xl border border-white/10 bg-[#0d1018] px-3.5 py-2.5 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
              />
            </div>

            <input
              type="text"
              bind:value={wlTitle}
              placeholder="Nombre personalizado (opcional)"
              aria-label="Título de playlist en Watchlist"
              class="rounded-xl border border-white/10 bg-[#0d1018] px-3.5 py-2.5 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
            />

            <div class="grid grid-cols-2 gap-2">
              <Select
                value={wlFormat}
                options={watchlistFormatOptions}
                ariaLabel="Formato de audio para Watchlist"
                onchange={(v) => (wlFormat = v)}
              />
              <Select
                value={wlInterval}
                options={watchlistIntervalOptions}
                ariaLabel="Intervalo de revisión"
                onchange={(v) => (wlInterval = v)}
              />
            </div>
          </div>

          <div class="flex justify-end">
            <button
              type="button"
              onclick={handleAddWatchlist}
              disabled={discover.isAddingWatchlist || !wlUrl.trim()}
              class="studio-btn-primary inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer disabled:opacity-45"
            >
              {#if discover.isAddingWatchlist}
                <Loader2 class="w-3.5 h-3.5 animate-spin" />
                <span>Añadiendo…</span>
              {:else}
                <Plus class="w-3.5 h-3.5" />
                <span>Añadir a Watchlist</span>
              {/if}
            </button>
          </div>
        </div>

        {#if discover.watchlistError}
          <div
            role="alert"
            class="flex items-start gap-2.5 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200"
          >
            <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
            <span>{discover.watchlistError}</span>
          </div>
        {/if}

        <!-- Watchlist Items -->
        {#if discover.isLoadingWatchlist && discover.watchlist.length === 0}
          <div class="studio-card py-10 flex items-center justify-center gap-2 text-xs text-[#a1a1aa]">
            <Loader2 class="w-4 h-4 animate-spin text-indigo-400" />
            <span>Cargando Watchlist…</span>
          </div>
        {:else if discover.watchlist.length === 0}
          <div class="studio-card border-dashed py-12 px-6 text-center space-y-2">
            <Radio class="w-7 h-7 text-[#94a3b8] mx-auto" />
            <p class="text-sm font-medium text-[#f4f4f5]">No tienes playlists en Watchlist</p>
            <p class="text-xs text-[#a1a1aa]">
              Pega arriba cualquier playlist viva para recibir nuevas pistas automáticamente en tu biblioteca.
            </p>
          </div>
        {:else}
          <div class="space-y-2.5">
            {#each discover.watchlist as item (item.id)}
              {@const syncing = discover.isWatchlistSyncing(item.id)}
              {@const toggling = discover.isWatchlistToggling(item.id)}
              {@const removing = discover.isWatchlistRemoving(item.id)}
              {@const checkedText = formatTimestampRelative(item.last_checked_at)}
              <article
                class={`studio-elevated p-3.5 flex flex-col sm:flex-row sm:items-center justify-between gap-3 transition-opacity ${
                  item.enabled ? "" : "opacity-65"
                }`}
              >
                <div class="min-w-0 flex-1 space-y-1">
                  <div class="flex flex-wrap items-center gap-2">
                    <h3 class="text-sm font-semibold text-[#f4f4f5] truncate">{item.title}</h3>
                    <span class="rounded bg-indigo-500/15 border border-indigo-400/30 px-1.5 py-0.5 font-tech text-[10px] font-semibold uppercase text-indigo-200">
                      {item.format}
                    </span>
                    <span class="rounded bg-white/5 border border-white/10 px-1.5 py-0.5 font-tech text-[10px] text-[#e4e4e7]">
                      Cada {item.interval_hours} h
                    </span>
                    {#if item.last_added_count > 0}
                      <span class="rounded bg-emerald-500/15 border border-emerald-500/30 px-1.5 py-0.5 font-tech text-[10px] font-semibold text-emerald-300">
                        +{item.last_added_count} nuevas
                      </span>
                    {/if}
                  </div>
                  <div class="font-tech text-[11px] text-[#94a3b8] truncate" title={item.url}>
                    {item.url}
                  </div>
                  <div class="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[11px] text-[#a1a1aa]">
                    <span>
                      {checkedText ? `Última revisión: ${checkedText}` : "Sin revisar aún"}
                    </span>
                    <span class="font-tech">{item.seen_track_ids.length} pistas vistas</span>
                  </div>
                </div>

                <div class="flex items-center gap-2 shrink-0">
                  <button
                    type="button"
                    role="switch"
                    aria-checked={item.enabled}
                    aria-label={item.enabled ? `Pausar ${item.title}` : `Activar ${item.title}`}
                    disabled={toggling}
                    onclick={() => void discover.toggleWatchlist(item.id, !item.enabled)}
                    class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer disabled:opacity-50 ${
                      item.enabled
                        ? "border-indigo-400/60 bg-indigo-500/80"
                        : "border-white/15 bg-white/10"
                    }`}
                  >
                    <span
                      class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                        item.enabled ? "translate-x-4" : "translate-x-0.5"
                      }`}
                    ></span>
                  </button>

                  <button
                    type="button"
                    onclick={() => void discover.syncWatchlist(item.id)}
                    disabled={syncing}
                    class="inline-flex items-center gap-1.5 rounded-lg border border-indigo-400/35 bg-indigo-500/15 hover:bg-indigo-500/25 px-2.5 py-1.5 text-[11px] font-semibold text-indigo-100 transition-colors cursor-pointer disabled:opacity-50"
                  >
                    {#if syncing}
                      <Loader2 class="w-3.5 h-3.5 animate-spin" />
                      <span>Sincronizando…</span>
                    {:else}
                      <RefreshCw class="w-3.5 h-3.5" />
                      <span>Sincronizar ahora</span>
                    {/if}
                  </button>

                  <button
                    type="button"
                    onclick={() => void discover.removeWatchlist(item.id)}
                    disabled={removing}
                    aria-label={`Eliminar ${item.title} de Watchlist`}
                    title="Eliminar de Watchlist"
                    class="rounded-lg border border-white/10 bg-white/4 hover:border-rose-500/40 hover:bg-rose-500/15 p-1.5 text-[#a1a1aa] hover:text-rose-200 transition-colors cursor-pointer disabled:opacity-45"
                  >
                    <Trash2 class="w-3.5 h-3.5" />
                  </button>
                </div>
              </article>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  {/if}
</div>
