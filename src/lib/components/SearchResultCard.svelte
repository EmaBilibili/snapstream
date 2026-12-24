<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    AlertTriangle,
    Check,
    ExternalLink,
    FolderOpen,
    Loader2,
    Monitor,
    Music,
    RotateCcw,
    SlidersHorizontal,
    Square,
    Video
  } from "lucide-svelte";
  import { downloads, isActiveStatus } from "$lib/state/downloads.svelte";
  import { media } from "$lib/state/media.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import type { DownloadItem, SearchResult } from "$lib/types";
  import { formatDuration } from "$lib/utils/format";

  interface Props {
    item: SearchResult;
    onopenremote: () => void;
    oninspect: (url: string) => void;
  }

  let { item, onopenremote, oninspect }: Props = $props();
  let imgFailed = $state(false);

  $effect(() => {
    void item.thumbnail;
    imgFailed = false;
  });

  let libEntry = $derived(media.isSearchItemInLibrary(item));
  let isInLib = $derived(Boolean(libEntry?.exists));
  let dlAudio = $derived(downloads.getLatestForUrl(item.url, "audio"));
  let dlVideo = $derived(downloads.getLatestForUrl(item.url, "video"));
  let activeDl = $derived<DownloadItem | null>(
    dlAudio && isActiveStatus(dlAudio.status)
      ? dlAudio
      : dlVideo && isActiveStatus(dlVideo.status)
        ? dlVideo
        : null
  );
  let durationText = $derived(formatDuration(item.duration, item.duration_string));
  let isRemoteMode = $derived(settings.downloadTarget === "remote");
  let audioFormatLabel = $derived(media.preferredAudioFormat.toUpperCase());
  let previewUrl = $derived(
    item.id && /^[A-Za-z0-9_-]{11}$/.test(item.id)
      ? `https://music.youtube.com/watch?v=${item.id}`
      : item.url
  );

  async function openExternalPreview() {
    if (!previewUrl) return;
    try {
      await openUrl(previewUrl);
    } catch {
      const opened = window.open(previewUrl, "_blank", "noopener,noreferrer");
      if (!opened) {
        toast.warning("No se pudo abrir la vista previa externa");
      }
    }
  }
</script>

<article
  class={`studio-elevated p-3.5 flex flex-col gap-3 transition-colors ${
    activeDl ? "border-indigo-400/40 bg-[#15192a]" : "hover:border-white/16 hover:bg-[#1a1f2e]"
  }`}
>
  <div class="flex items-start gap-3">
    <div class="relative h-14 w-14 shrink-0 overflow-hidden rounded-xl border border-white/10 bg-[#090b11]">
      {#if item.thumbnail && !imgFailed}
        <img
          src={item.thumbnail}
          alt={item.title}
          referrerpolicy="no-referrer"
          loading="lazy"
          onerror={() => (imgFailed = true)}
          class="h-full w-full object-cover"
        />
      {:else}
        <div class="flex h-full w-full items-center justify-center bg-gradient-to-br from-indigo-950/60 to-violet-950/50 text-indigo-300/70">
          <Music class="w-5 h-5" />
        </div>
      {/if}
    </div>

    <div class="min-w-0 flex-1 space-y-1">
      <h3 class="text-xs sm:text-[13px] font-semibold text-[#f4f4f5] leading-snug line-clamp-2" title={item.title}>
        {item.title}
      </h3>
      <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-[11px] text-[#a1a1aa]">
        {#if item.uploader}
          <span class="truncate max-w-[180px]">{item.uploader}</span>
        {/if}
        {#if durationText}
          <span class="font-tech shrink-0">{durationText}</span>
        {/if}
        {#if isInLib}
          <span
            title={libEntry?.matched_file ? `En biblioteca: ${libEntry.matched_file}` : "Ya está en tu biblioteca"}
            class="inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-1.5 py-0.5 text-[11px] font-medium text-emerald-300"
          >
            <Check class="w-2.5 h-2.5 stroke-[3]" />
            <span>En biblioteca</span>
          </span>
        {/if}
      </div>
    </div>

    <div class="flex items-center gap-1 shrink-0">
      <button
        type="button"
        onclick={openExternalPreview}
        aria-label={`Abrir ${item.title} en YouTube Music`}
        title="Abrir vista previa en YouTube Music"
        class="rounded-lg border border-white/8 bg-white/4 p-1.5 text-[#a1a1aa] hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
      >
        <ExternalLink class="w-3.5 h-3.5" />
      </button>
      <button
        type="button"
        onclick={() => oninspect(item.url)}
        aria-label={`Inspeccionar ${item.title}`}
        title="Inspeccionar en pestaña URL"
        class="rounded-lg border border-white/8 bg-white/4 p-1.5 text-[#a1a1aa] hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
      >
        <SlidersHorizontal class="w-3.5 h-3.5" />
      </button>
    </div>
  </div>

  <!-- Action Row -->
  <div class="flex flex-wrap items-center justify-end gap-2 pt-0.5">
    <!-- Audio Action -->
    {#if dlAudio && isActiveStatus(dlAudio.status)}
      <div class="inline-flex items-center gap-1.5 rounded-lg border border-indigo-400/35 bg-indigo-500/20 px-2.5 py-1.5 font-tech text-[11px] font-medium text-indigo-100">
        <Loader2 class="w-3 h-3 animate-spin" />
        <span>
          {dlAudio.status === "processing"
            ? "Metadatos"
            : dlAudio.status === "queued"
              ? "En cola"
              : `${Math.round(dlAudio.percent)}%`}
        </span>
        <button
          type="button"
          onclick={() => downloads.cancel(dlAudio.id)}
          aria-label="Cancelar descarga de audio"
          title="Cancelar"
          class="ml-1 rounded p-0.5 text-rose-300 hover:bg-rose-500/25 cursor-pointer"
        >
          <Square class="w-2.5 h-2.5 fill-current" />
        </button>
      </div>
    {:else if dlAudio && (dlAudio.status === "finished" || dlAudio.status === "skipped")}
      {#if dlAudio.isRemote}
        <span
          class="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/12 px-2.5 py-1.5 text-xs font-medium text-emerald-300"
          title="Descargado en tu PC remota"
        >
          <Monitor class="w-3.5 h-3.5" />
          <span>En PC</span>
        </span>
      {:else}
        <button
          type="button"
          onclick={() => downloads.openItem(dlAudio)}
          class="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/35 bg-emerald-500/15 hover:bg-emerald-500/25 px-2.5 py-1.5 text-xs font-medium text-emerald-200 transition-colors cursor-pointer"
          title="Abrir en carpeta"
        >
          <FolderOpen class="w-3.5 h-3.5" />
          <span>Abrir {(dlAudio.quality || media.preferredAudioFormat).toUpperCase()}</span>
        </button>
      {/if}
    {:else if dlAudio && (dlAudio.status === "error" || dlAudio.status === "cancelled")}
      <button
        type="button"
        onclick={() => downloads.retry(dlAudio)}
        title={dlAudio.errorMsg || "Reintentar descarga de audio"}
        class="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/35 bg-rose-500/15 hover:bg-rose-500/25 px-2.5 py-1.5 text-xs font-medium text-rose-200 transition-colors cursor-pointer"
      >
        <RotateCcw class="w-3.5 h-3.5" />
        <span>Reintentar {audioFormatLabel}</span>
      </button>
    {:else}
      <button
        type="button"
        onclick={() => media.downloadSearchItem(item, "audio", onopenremote)}
        class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold cursor-pointer transition-all ${
          isInLib
            ? "border border-emerald-500/35 bg-emerald-500/12 text-emerald-200 hover:bg-emerald-500/22"
            : "studio-btn-primary"
        }`}
        title={isRemoteMode ? `Enviar ${audioFormatLabel} a PC remota` : `Descargar ${audioFormatLabel} con metadatos y carátula`}
      >
        {#if isInLib}
          <Check class="w-3.5 h-3.5 stroke-[2.5]" />
          <span>{isRemoteMode ? `Re-enviar ${audioFormatLabel}` : audioFormatLabel}</span>
        {:else if isRemoteMode}
          <Monitor class="w-3.5 h-3.5" />
          <span>{audioFormatLabel}</span>
        {:else}
          <Music class="w-3.5 h-3.5" />
          <span>{audioFormatLabel}</span>
        {/if}
      </button>
    {/if}

    <!-- Video Action -->
    {#if dlVideo && isActiveStatus(dlVideo.status)}
      <div class="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/8 px-2.5 py-1.5 font-tech text-[11px] text-[#f4f4f5]">
        <Loader2 class="w-3 h-3 animate-spin" />
        <span>
          {dlVideo.status === "processing"
            ? "Remux"
            : dlVideo.status === "queued"
              ? "En cola"
              : `${Math.round(dlVideo.percent)}%`}
        </span>
        <button
          type="button"
          onclick={() => downloads.cancel(dlVideo.id)}
          aria-label="Cancelar descarga de video"
          title="Cancelar"
          class="ml-1 rounded p-0.5 text-rose-300 hover:bg-rose-500/25 cursor-pointer"
        >
          <Square class="w-2.5 h-2.5 fill-current" />
        </button>
      </div>
    {:else if dlVideo && (dlVideo.status === "finished" || dlVideo.status === "skipped")}
      {#if dlVideo.isRemote}
        <span class="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/12 px-2.5 py-1.5 text-xs font-medium text-emerald-300">
          <Monitor class="w-3.5 h-3.5" />
          <span>Video en PC</span>
        </span>
      {:else}
        <button
          type="button"
          onclick={() => downloads.openItem(dlVideo)}
          class="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/8 hover:bg-white/14 px-2.5 py-1.5 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer"
        >
          <FolderOpen class="w-3.5 h-3.5" />
          <span>Abrir Video</span>
        </button>
      {/if}
    {:else if dlVideo && (dlVideo.status === "error" || dlVideo.status === "cancelled")}
      <button
        type="button"
        onclick={() => downloads.retry(dlVideo)}
        title={dlVideo.errorMsg || "Reintentar descarga de video"}
        class="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/35 bg-rose-500/15 hover:bg-rose-500/25 px-2.5 py-1.5 text-xs font-medium text-rose-200 transition-colors cursor-pointer"
      >
        <AlertTriangle class="w-3.5 h-3.5" />
        <span>Reintentar</span>
      </button>
    {:else}
      <button
        type="button"
        onclick={() => media.downloadSearchItem(item, "video", onopenremote)}
        class="inline-flex items-center gap-1.5 rounded-lg border border-white/12 bg-white/5 hover:bg-white/12 px-3 py-1.5 text-xs font-medium text-[#e4e4e7] hover:text-white transition-colors cursor-pointer"
        title={isRemoteMode ? "Enviar video a PC remota" : "Descargar video MP4"}
      >
        <Video class="w-3.5 h-3.5" />
        <span>Video</span>
      </button>
    {/if}
  </div>

  <!-- Inline Progress Bar -->
  {#if activeDl}
    <div class="space-y-1.5 border-t border-white/6 pt-2.5">
      <div class="flex items-center justify-between text-[11px] text-[#a1a1aa]">
        <span class="truncate">
          {#if activeDl.status === "processing"}
            {activeDl.mode === "audio" ? "Incrustando carátula y metadatos…" : "Procesando video…"}
          {:else if activeDl.status === "queued"}
            {activeDl.isRemote ? "En cola en PC remota…" : "En cola…"}
          {:else}
            Descargando · <strong class="font-tech text-[#f4f4f5]">{Math.round(activeDl.percent)}%</strong>
          {/if}
        </span>
        <span class="font-tech shrink-0 ml-2">
          {activeDl.speed ? activeDl.speed : ""}{activeDl.eta ? ` · ${activeDl.eta}` : ""}
        </span>
      </div>
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-white/8">
        <div
          class="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-300"
          style={`width: ${activeDl.status === "processing" ? 96 : Math.max(activeDl.status === "queued" ? 6 : 0, Math.min(100, activeDl.percent))}%`}
        ></div>
      </div>
    </div>
  {/if}
</article>
