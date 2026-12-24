<script lang="ts">
  import {
    Check,
    ChevronDown,
    Clock,
    Image as ImageIcon,
    ListMusic,
    Music,
    RotateCcw,
    Tag,
    User,
    Video
  } from "lucide-svelte";
  import { media } from "$lib/state/media.svelte";
  import type { MediaMetadata } from "$lib/types";
  import { formatDuration } from "$lib/utils/format";
  import PlaylistDrawer from "./PlaylistDrawer.svelte";

  interface Props {
    preview: MediaMetadata;
    onopenremote?: () => void;
  }

  let { preview, onopenremote }: Props = $props();
  let imgFailed = $state(false);
  let showMetadataEditor = $state(false);

  $effect(() => {
    void preview.thumbnail;
    void preview.title;
    void preview.uploader;
    imgFailed = false;
    showMetadataEditor = false;
  });

  let isSingleAudio = $derived(
    !preview.is_playlist && !preview.is_direct_image && media.selectedMode === "audio"
  );

  let totalItems = $derived(preview.entries.length);
  let existingCount = $derived(media.playlistExistingCount);
  let pendingCount = $derived(media.playlistPendingEntries.length);
  let durationText = $derived(formatDuration(preview.duration, preview.duration_string));
</script>

<section class="studio-elevated p-4 space-y-3">
  <div class="flex flex-col sm:flex-row gap-4 items-start">
    <div class="relative w-full sm:w-44 h-40 sm:h-28 shrink-0 overflow-hidden rounded-xl border border-white/10 bg-[#090b11]">
      {#if preview.thumbnail && !imgFailed}
        <img
          src={preview.thumbnail}
          alt={preview.title}
          referrerpolicy="no-referrer"
          loading="lazy"
          onerror={() => (imgFailed = true)}
          class="h-full w-full object-cover"
        />
      {:else}
        <div class="flex h-full w-full items-center justify-center bg-gradient-to-br from-indigo-950/60 to-violet-950/50 text-indigo-300/70">
          {#if preview.is_playlist}
            <ListMusic class="w-8 h-8" />
          {:else if preview.is_direct_image}
            <ImageIcon class="w-8 h-8" />
          {:else if media.selectedMode === "audio"}
            <Music class="w-8 h-8" />
          {:else}
            <Video class="w-8 h-8" />
          {/if}
        </div>
      {/if}

      {#if durationText && !preview.is_playlist}
        <span class="absolute bottom-2 right-2 inline-flex items-center gap-1 rounded-md bg-black/80 px-1.5 py-0.5 font-tech text-[11px] font-medium text-white backdrop-blur-xs">
          <Clock class="w-3 h-3" />
          {durationText}
        </span>
      {/if}

      {#if preview.is_playlist}
        <span class="absolute bottom-2 right-2 inline-flex items-center gap-1 rounded-md bg-indigo-600/90 px-2 py-0.5 font-tech text-[11px] font-semibold text-white">
          <ListMusic class="w-3 h-3" />
          {totalItems}
        </span>
      {/if}
    </div>

    <div class="min-w-0 flex-1 space-y-2.5 w-full">
      <div class="space-y-1">
        <h3 class="text-sm sm:text-base font-semibold text-[#f4f4f5] leading-snug line-clamp-2" title={preview.title}>
          {preview.title}
        </h3>
        <div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-[#a1a1aa]">
          {#if preview.uploader}
            <span class="inline-flex items-center gap-1 truncate max-w-[260px]">
              <User class="w-3.5 h-3.5 shrink-0 text-[#94a3b8]" />
              <span class="truncate">{preview.uploader}</span>
            </span>
          {/if}
          {#if preview.extractor}
            <span class="rounded-md border border-white/10 bg-white/5 px-1.5 py-0.5 font-tech text-[11px] text-[#e4e4e7]">
              {preview.extractor}
            </span>
          {/if}
          {#if preview.is_direct_image}
            <span class="rounded-md border border-violet-500/35 bg-violet-500/15 px-2 py-0.5 text-[11px] font-medium text-violet-200">
              Imagen directa
            </span>
          {/if}
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-2">
        {#if preview.is_playlist}
          <span class="inline-flex items-center gap-1 rounded-full border border-indigo-400/30 bg-indigo-500/15 px-2.5 py-1 text-[11px] font-medium text-indigo-200">
            <ListMusic class="w-3 h-3" />
            <span>Playlist: {totalItems} pistas</span>
          </span>

          {#if existingCount > 0}
            <span class="inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-2.5 py-1 text-[11px] font-medium text-emerald-300">
              <Check class="w-3 h-3 stroke-[2.5]" />
              <span>{existingCount} en biblioteca</span>
            </span>
          {/if}

          <span class="inline-flex items-center gap-1 rounded-full border border-white/12 bg-white/5 px-2.5 py-1 font-tech text-[11px] text-[#e4e4e7]">
            {pendingCount} pendientes
          </span>

          {#if totalItems > 0}
            <button
              type="button"
              onclick={() => (media.showPlaylistDrawer = !media.showPlaylistDrawer)}
              class="inline-flex items-center gap-1 rounded-full border border-white/12 bg-white/6 hover:bg-white/12 px-2.5 py-1 text-[11px] font-medium text-[#f4f4f5] transition-colors cursor-pointer"
            >
              <span>{media.showPlaylistDrawer ? "Ocultar pistas" : "Ver pistas"}</span>
              <ChevronDown
                class={`w-3.5 h-3.5 transition-transform ${media.showPlaylistDrawer ? "rotate-180" : ""}`}
              />
            </button>
          {/if}
        {:else if media.isSingleInLibrary}
          <span class="inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-2.5 py-1 text-[11px] font-medium text-emerald-300">
            <Check class="w-3 h-3 stroke-[2.5]" />
            <span>Ya en tu biblioteca</span>
          </span>
        {/if}

        {#if media.isCheckingLibrary}
          <span class="text-[11px] text-[#a1a1aa]">Comprobando biblioteca…</span>
        {/if}

        {#if isSingleAudio}
          <button
            type="button"
            onclick={() => (showMetadataEditor = !showMetadataEditor)}
            aria-expanded={showMetadataEditor}
            class={`inline-flex items-center gap-1 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer ${
              media.hasCustomMetadataChanges
                ? "border-indigo-400/40 bg-indigo-500/18 text-indigo-100 hover:bg-indigo-500/28"
                : "border-white/12 bg-white/6 hover:bg-white/12 text-[#e4e4e7]"
            }`}
          >
            <Tag class="w-3 h-3 text-indigo-300" />
            <span>Editar metadatos</span>
            {#if media.hasCustomMetadataChanges}
              <span class="h-1.5 w-1.5 rounded-full bg-indigo-300"></span>
            {/if}
            <ChevronDown
              class={`w-3.5 h-3.5 transition-transform ${showMetadataEditor ? "rotate-180" : ""}`}
            />
          </button>
        {/if}
      </div>
    </div>
  </div>

  {#if isSingleAudio && showMetadataEditor}
    <div class="border-t border-white/8 pt-3 space-y-2.5">
      <div class="flex items-center justify-between gap-2">
        <span class="text-[11px] font-medium text-[#e4e4e7]">
          Etiquetas personalizadas (ID3 / Vorbis)
        </span>
        {#if media.hasCustomMetadataChanges}
          <button
            type="button"
            onclick={() => media.resetCustomMetadata(preview)}
            class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] text-[#a1a1aa] hover:bg-white/8 hover:text-white transition-colors cursor-pointer"
          >
            <RotateCcw class="w-3 h-3" />
            <span>Restablecer</span>
          </button>
        {/if}
      </div>

      <div class="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
        <div class="space-y-1">
          <label for="meta-artist" class="block text-[11px] text-[#a1a1aa]">Artista</label>
          <input
            id="meta-artist"
            type="text"
            bind:value={media.customArtist}
            placeholder={preview.uploader || "Artista"}
            class="w-full rounded-lg border border-white/10 bg-[#0d1018] px-2.5 py-1.5 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none transition-colors"
          />
        </div>
        <div class="space-y-1">
          <label for="meta-title" class="block text-[11px] text-[#a1a1aa]">Título</label>
          <input
            id="meta-title"
            type="text"
            bind:value={media.customTitle}
            placeholder={preview.title || "Título de la pista"}
            class="w-full rounded-lg border border-white/10 bg-[#0d1018] px-2.5 py-1.5 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none transition-colors"
          />
        </div>
        <div class="space-y-1">
          <label for="meta-album" class="block text-[11px] text-[#a1a1aa]">Álbum</label>
          <input
            id="meta-album"
            type="text"
            bind:value={media.customAlbum}
            placeholder="Álbum (opcional)"
            class="w-full rounded-lg border border-white/10 bg-[#0d1018] px-2.5 py-1.5 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none transition-colors"
          />
        </div>
      </div>
    </div>
  {/if}

  <PlaylistDrawer {onopenremote} />
</section>
