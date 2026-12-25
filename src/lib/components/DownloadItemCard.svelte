<script lang="ts">
  import {
    AlertTriangle,
    Ban,
    Check,
    CloudOff,
    FolderOpen,
    Image as ImageIcon,
    Loader2,
    Monitor,
    Music,
    RotateCcw,
    Search,
    Smartphone,
    Square,
    Trash2,
    Video
  } from "lucide-svelte";
  import { downloads, isActiveStatus } from "$lib/state/downloads.svelte";
  import { media } from "$lib/state/media.svelte";
  import type { DownloadItem } from "$lib/types";
  import { deriveProcessingStageLabel } from "$lib/utils/format";

  interface Props {
    item: DownloadItem;
    onsearchalternative: (title: string) => void;
  }

  let { item, onsearchalternative }: Props = $props();
  let isActive = $derived(isActiveStatus(item.status));
  let isPendingSync = $derived(item.status === "pending_sync");
  let isPlaylistSpeed = $derived(item.speed.includes("Pista "));
  let isPlaylistProcessing = $derived(
    item.status === "processing" && (isPlaylistSpeed || (item.percent > 0 && item.percent < 95))
  );

  let statusLabel = $derived.by(() => {
    switch (item.status) {
      case "queued":
        return "En cola";
      case "downloading":
        return `${Math.round(item.percent)}%`;
      case "processing":
        if (isPlaylistProcessing) {
          return `${Math.round(item.percent)}%`;
        }
        return deriveProcessingStageLabel(item.speed);
      case "pending_sync":
        return "Esperando red";
      case "finished":
        return "Completada";
      case "skipped":
        return "Omitida";
      case "cancelled":
        return "Cancelada";
      case "error":
        return "Error";
    }
  });

  let subtitleSpeed = $derived.by(() => {
    const trimmed = item.speed.trim();
    if (!trimmed) return "";
    if (item.status === "processing" && !isPlaylistProcessing) {
      return "";
    }
    return trimmed;
  });

  let progressWidth = $derived(
    item.percent > 0
      ? Math.min(100, item.percent)
      : item.status === "processing" && !isPlaylistSpeed
        ? 96
        : 6
  );
</script>

<article
  class={`studio-elevated p-3.5 sm:p-4 space-y-3 transition-colors ${
    isActive
      ? "border-indigo-400/35 bg-[#15192a]"
      : isPendingSync
        ? "border-amber-500/35 bg-[#1a1610]"
        : item.status === "error"
          ? "border-rose-500/30"
          : "hover:border-white/14"
  }`}
>
  <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3">
    <div class="flex items-start gap-3 min-w-0 flex-1">
      <div
        class={`flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border ${
          item.status === "error"
            ? "border-rose-500/35 bg-rose-500/12 text-rose-300"
            : isPendingSync
              ? "border-amber-500/35 bg-amber-500/12 text-amber-300"
              : item.status === "finished" || item.status === "skipped"
                ? "border-emerald-500/30 bg-emerald-500/12 text-emerald-300"
                : isActive
                  ? "border-indigo-400/35 bg-indigo-500/15 text-indigo-200"
                  : "border-white/10 bg-white/5 text-[#a1a1aa]"
        }`}
      >
        {#if isPendingSync}
          <CloudOff class="w-4.5 h-4.5" />
        {:else if item.mode === "audio"}
          <Music class="w-4.5 h-4.5" />
        {:else if item.mode === "image"}
          <ImageIcon class="w-4.5 h-4.5" />
        {:else}
          <Video class="w-4.5 h-4.5" />
        {/if}
      </div>

      <div class="min-w-0 flex-1 space-y-1">
        <div class="flex flex-wrap items-center gap-2">
          <h3 class="text-xs sm:text-sm font-semibold text-[#f4f4f5] truncate max-w-full" title={item.title}>
            {item.title}
          </h3>
          {#if item.isRemote}
            <span class="inline-flex items-center gap-1 rounded-md border border-cyan-500/30 bg-cyan-500/10 px-1.5 py-0.5 font-tech text-[11px] text-cyan-200 shrink-0">
              <Monitor class="w-3 h-3" />
              <span>{item.remoteHost || "PC"}</span>
            </span>
          {:else if item.fromRemoteClient}
            <span
              title="Descarga recibida desde un cliente remoto"
              class="inline-flex items-center gap-1 rounded-md border border-indigo-400/30 bg-indigo-500/12 px-1.5 py-0.5 text-[11px] font-medium text-indigo-200 shrink-0"
            >
              <Smartphone class="w-3 h-3" />
              <span>Remota</span>
            </span>
          {/if}
        </div>

        <div class="flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-[#a1a1aa]">
          <span class="uppercase font-medium text-[#e4e4e7]">{item.mode}</span>
          <span class="font-tech">
            {item.mode === "audio"
              ? (item.quality || media.preferredAudioFormat).toUpperCase()
              : item.quality}
          </span>
          {#if subtitleSpeed}
            <span
              class={`font-tech ${
                isPendingSync
                  ? "text-amber-300"
                  : isPlaylistSpeed && isActive
                    ? "text-indigo-200 font-medium"
                    : ""
              }`}
            >
              · {subtitleSpeed}
            </span>
          {/if}
          {#if item.eta && isActive}
            <span class="font-tech">· ETA {item.eta}</span>
          {/if}
          {#if item.status === "skipped" && item.skippedReason}
            <span class="text-emerald-300">· {item.skippedReason}</span>
          {/if}
          {#if item.status === "finished" && item.filename && item.filename.includes("pistas descargadas")}
            <span class="font-tech text-emerald-300">· {item.filename}</span>
          {/if}
        </div>
      </div>
    </div>

    <!-- Per-item Controls -->
    <div class="flex flex-wrap items-center gap-1.5 shrink-0 self-end sm:self-center">
      {#if isActive}
        <span class="inline-flex items-center gap-1.5 rounded-lg border border-indigo-400/30 bg-indigo-500/15 px-2.5 py-1.5 font-tech text-xs font-medium text-indigo-100">
          <Loader2 class="w-3.5 h-3.5 animate-spin" />
          <span>{statusLabel}</span>
        </span>
        <button
          type="button"
          onclick={() => downloads.cancel(item.id)}
          aria-label={`Cancelar ${item.title}`}
          title="Cancelar descarga"
          class="inline-flex items-center gap-1 rounded-lg border border-rose-500/35 bg-rose-500/12 hover:bg-rose-500/25 px-2.5 py-1.5 text-xs font-medium text-rose-200 transition-colors cursor-pointer"
        >
          <Square class="w-3 h-3 fill-current" />
          <span>Cancelar</span>
        </button>
      {:else if isPendingSync}
        <span class="inline-flex items-center gap-1.5 rounded-lg border border-amber-500/35 bg-amber-500/15 px-2.5 py-1 text-[11px] font-medium text-amber-200">
          <CloudOff class="w-3 h-3" />
          <span>{statusLabel}</span>
        </span>
        <button
          type="button"
          onclick={() => downloads.retry(item)}
          title="Reintentar envío ahora"
          class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/40 bg-indigo-500/20 hover:bg-indigo-500/30 px-2.5 py-1.5 text-xs font-medium text-indigo-100 transition-colors cursor-pointer"
        >
          <RotateCcw class="w-3.5 h-3.5" />
          <span>Reintentar ahora</span>
        </button>
        <button
          type="button"
          onclick={() => downloads.cancel(item.id)}
          aria-label={`Cancelar ${item.title}`}
          title="Cancelar envío pendiente"
          class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/5 hover:bg-rose-500/20 hover:border-rose-500/35 px-2 py-1.5 text-xs font-medium text-[#e4e4e7] hover:text-rose-200 transition-colors cursor-pointer"
        >
          <Square class="w-3 h-3 fill-current" />
        </button>
      {:else if item.status === "finished" || item.status === "skipped"}
        <span class="inline-flex items-center gap-1 rounded-lg border border-emerald-500/25 bg-emerald-500/10 px-2 py-1 text-[11px] font-medium text-emerald-300">
          <Check class="w-3.5 h-3.5 stroke-[2.5]" />
          <span>{statusLabel}</span>
        </span>
        {#if !item.isRemote}
          <button
            type="button"
            onclick={() => downloads.openItem(item)}
            title="Abrir en el explorador de archivos"
            class="inline-flex items-center gap-1.5 rounded-lg border border-white/12 bg-white/5 hover:bg-white/12 px-2.5 py-1.5 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer"
          >
            <FolderOpen class="w-3.5 h-3.5" />
            <span>Abrir</span>
          </button>
        {/if}
      {:else if item.status === "cancelled"}
        <span class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/5 px-2 py-1 text-[11px] text-[#a1a1aa]">
          <Ban class="w-3 h-3" />
          <span>Cancelada</span>
        </span>
        <button
          type="button"
          onclick={() => downloads.retry(item)}
          class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/5 hover:bg-white/12 px-2.5 py-1.5 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer"
        >
          <RotateCcw class="w-3.5 h-3.5" />
          <span>Reintentar</span>
        </button>
      {:else if item.status === "error"}
        <button
          type="button"
          onclick={() => onsearchalternative(item.title)}
          title="Buscar versión alternativa"
          class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/5 hover:bg-white/12 px-2.5 py-1.5 text-xs font-medium text-[#e4e4e7] transition-colors cursor-pointer"
        >
          <Search class="w-3.5 h-3.5 text-indigo-300" />
          <span class="hidden sm:inline">Alternativa</span>
        </button>
        <button
          type="button"
          onclick={() => downloads.retry(item)}
          title="Reintentar descarga"
          class="inline-flex items-center gap-1 rounded-lg border border-rose-500/35 bg-rose-500/15 hover:bg-rose-500/25 px-2.5 py-1.5 text-xs font-medium text-rose-200 transition-colors cursor-pointer"
        >
          <RotateCcw class="w-3.5 h-3.5" />
          <span>Reintentar</span>
        </button>
      {/if}

      <button
        type="button"
        onclick={() => downloads.remove(item.id)}
        aria-label={`Eliminar ${item.title} de la cola`}
        title="Eliminar de la lista"
        class="rounded-lg p-1.5 text-[#a1a1aa] hover:bg-white/8 hover:text-rose-300 transition-colors cursor-pointer"
      >
        <Trash2 class="w-3.5 h-3.5" />
      </button>
    </div>
  </div>

  <!-- Progress Bar -->
  {#if isActive}
    <div class="h-1.5 w-full overflow-hidden rounded-full bg-white/8">
      <div
        class="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-300"
        style={`width: ${progressWidth}%`}
      ></div>
    </div>
  {/if}

  <!-- Selectable Error Diagnostic Box -->
  {#if item.status === "error" && item.errorMsg}
    <div class="flex items-start gap-2 rounded-xl border border-rose-500/25 bg-rose-950/35 px-3 py-2 text-xs text-rose-200">
      <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-rose-400 mt-0.5" />
      <pre class="font-tech text-[11px] whitespace-pre-wrap break-all select-text flex-1 m-0 leading-relaxed">{item.errorMsg}</pre>
    </div>
  {/if}
</article>
