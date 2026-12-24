<script lang="ts">
  import {
    AlertTriangle,
    Check,
    Clipboard,
    Download,
    ExternalLink,
    FolderOpen,
    Image as ImageIcon,
    Link2,
    Loader2,
    Monitor,
    Music,
    Search,
    Square,
    Video,
    X
  } from "lucide-svelte";
  import { openPathInFileManager } from "$lib/ipc/client";
  import { media } from "$lib/state/media.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import type { DownloadMode } from "$lib/types";
  import { readFromClipboard } from "$lib/utils/clipboard";
  import { extractErrorMessage, isHttpUrl } from "$lib/utils/format";
  import MediaPreviewCard from "./MediaPreviewCard.svelte";
  import Select, { type SelectOption } from "./ui/Select.svelte";

  interface Props {
    onpickfolder: () => void;
    onopenremote: () => void;
    onredirectsearch: () => void;
  }

  let { onpickfolder, onopenremote, onredirectsearch }: Props = $props();

  const audioOptions: SelectOption[] = [
    { value: "opus", label: "OPUS (Rápido · Ideal Symfonium)", hint: "Mejor relación calidad / tamaño" },
    { value: "m4a", label: "M4A (AAC · Remux rápido)", hint: "Alta eficiencia para móvil y Apple" },
    { value: "mp3", label: "MP3 320 kbps", hint: "Universal + etiquetas ID3 y carátula" },
    { value: "flac", label: "FLAC Lossless", hint: "Sin pérdida de calidad" },
    { value: "wav", label: "WAV", hint: "PCM sin comprimir" }
  ];

  const videoOptions: SelectOption[] = [
    { value: "best", label: "Máxima disponible", hint: "Mejor stream de video + audio" },
    { value: "2160p", label: "4K (2160p)", hint: "Ultra HD" },
    { value: "1440p", label: "2K (1440p)", hint: "Quad HD" },
    { value: "1080p", label: "1080p Full HD", hint: "Recomendado" },
    { value: "720p", label: "720p HD", hint: "Equilibrado" },
    { value: "480p", label: "480p SD", hint: "Ligero" }
  ];

  const imageOptions: SelectOption[] = [
    { value: "original", label: "Resolución original", hint: "Sin recompresión" }
  ];

  let qualityOptions = $derived(
    media.selectedMode === "audio"
      ? audioOptions
      : media.selectedMode === "image"
        ? imageOptions
        : videoOptions
  );

  let modeTabs: { id: DownloadMode; label: string; icon: typeof Video }[] = [
    { id: "audio", label: "Audio", icon: Music },
    { id: "video", label: "Video", icon: Video },
    { id: "image", label: "Imagen", icon: ImageIcon }
  ];

  let inputLooksSearch = $derived(
    media.urlInput.trim().length > 0 && !isHttpUrl(media.urlInput.trim())
  );

  let isPlaylist = $derived(Boolean(media.currentPreview?.is_playlist));
  let pendingCount = $derived(media.playlistPendingEntries.length);
  let playlistComplete = $derived(
    Boolean(isPlaylist && media.currentPreview?.entries.length && pendingCount === 0)
  );
  let alreadyExists = $derived(playlistComplete || media.isSingleInLibrary);

  let primaryLabel = $derived.by(() => {
    const isRemote = settings.downloadTarget === "remote";
    if (media.isBatchDispatching) {
      return `Encolando ${media.batchSent} de ${media.batchTotal}…`;
    }
    if (isPlaylist) {
      if (playlistComplete) {
        return isRemote ? "Playlist completa en PC" : "Playlist ya en biblioteca";
      }
      return isRemote
        ? `Enviar ${pendingCount} nuevas a PC`
        : `Descargar ${pendingCount} nuevas`;
    }
    if (isRemote) {
      return alreadyExists ? "Re-enviar a PC remota" : "Enviar a PC remota";
    }
    return alreadyExists ? "Descargar de nuevo" : "Descargar ahora";
  });

  async function handlePaste() {
    const text = await readFromClipboard();
    if (!text) {
      toast.warning("No se pudo leer el portapapeles o está vacío");
      return;
    }
    media.urlInput = text;
    if (isHttpUrl(text)) {
      const outcome = await media.inspectUrl(text);
      if (outcome === "redirect-search") onredirectsearch();
    } else {
      toast.info("Texto pegado. Pulsa Buscar para encontrar pistas");
    }
  }

  async function handleInspect() {
    const outcome = await media.inspectUrl();
    if (outcome === "redirect-search") {
      onredirectsearch();
    }
  }

  function handleInputChange(e: Event) {
    const val = (e.currentTarget as HTMLInputElement).value;
    if (!val.trim()) {
      media.clearUrl();
    } else {
      media.urlInput = val;
    }
  }

  async function handleOpenFolder() {
    const dir = settings.downloadDir.trim();
    if (!dir) {
      toast.warning("Selecciona una carpeta de descargas primero");
      return;
    }
    try {
      await openPathInFileManager(dir);
    } catch (err: unknown) {
      toast.error(`No se pudo abrir la carpeta: ${extractErrorMessage(err)}`);
    }
  }
</script>

<div class="space-y-5">
  <!-- Header -->
  <div class="flex flex-col gap-1">
    <h1 class="text-xl sm:text-2xl font-semibold tracking-tight text-[#f4f4f5]">
      Descargar desde enlace
    </h1>
    <p class="text-xs sm:text-sm text-[#a1a1aa]">
      Pega una URL de YouTube, YouTube Music, Instagram, TikTok, Facebook o imagen directa.
    </p>
  </div>

  <!-- Main Studio Panel -->
  <div class="studio-card p-4 sm:p-5 space-y-4">
    <!-- URL Input Row -->
    <div class="flex flex-col sm:flex-row gap-2.5">
      <div class="relative flex-1 flex items-center">
        <Link2 class="pointer-events-none absolute left-3.5 w-4 h-4 text-[#94a3b8]" />
        <input
          type="text"
          value={media.urlInput}
          oninput={handleInputChange}
          onkeydown={(e) => e.key === "Enter" && handleInspect()}
          placeholder="https://… o escribe canción / artista"
          aria-label="Enlace multimedia o búsqueda"
          class="w-full rounded-xl border border-white/10 bg-[#0d1018] pl-10 pr-24 py-3 text-sm text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none transition-colors"
        />
        <div class="absolute right-2 flex items-center gap-1">
          {#if media.urlInput}
            <button
              type="button"
              onclick={() => media.clearUrl()}
              aria-label="Limpiar enlace"
              class="rounded-lg p-1.5 text-[#a1a1aa] hover:bg-white/8 hover:text-white transition-colors cursor-pointer"
            >
              <X class="w-4 h-4" />
            </button>
          {/if}
          <button
            type="button"
            onclick={handlePaste}
            class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/6 hover:bg-white/12 px-2.5 py-1.5 text-xs font-medium text-[#e4e4e7] transition-colors cursor-pointer"
            title="Pegar desde el portapapeles"
          >
            <Clipboard class="w-3.5 h-3.5" />
            <span>Pegar</span>
          </button>
        </div>
      </div>

      <button
        type="button"
        onclick={handleInspect}
        disabled={media.isLoadingInfo || !media.urlInput.trim()}
        class="inline-flex items-center justify-center gap-2 rounded-xl border border-white/12 bg-[#171b28] hover:bg-[#1e2334] px-5 py-3 text-sm font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed shrink-0"
      >
        {#if media.isLoadingInfo}
          <Loader2 class="w-4 h-4 animate-spin text-indigo-300" />
          <span>Analizando…</span>
        {:else if inputLooksSearch}
          <Search class="w-4 h-4 text-indigo-300" />
          <span>Buscar</span>
        {:else}
          <span>Inspeccionar</span>
        {/if}
      </button>
    </div>

    <!-- Error Notice -->
    {#if media.inspectError}
      <div
        role="alert"
        class="flex items-start gap-2.5 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200"
      >
        <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        <span class="select-text break-words">{media.inspectError}</span>
      </div>
    {/if}

    <!-- Preview Card -->
    {#if media.currentPreview}
      <MediaPreviewCard preview={media.currentPreview} />
    {/if}

    <!-- Mode, Quality & Destination Controls -->
    <div class="grid grid-cols-1 sm:grid-cols-3 gap-3 pt-1">
      <!-- Mode Tablist -->
      <div
        role="tablist"
        aria-label="Formato de descarga"
        class="grid grid-cols-3 gap-1 rounded-xl border border-white/8 bg-[#090b11] p-1"
      >
        {#each modeTabs as tab (tab.id)}
          {@const Icon = tab.icon}
          {@const active = media.selectedMode === tab.id}
          <button
            type="button"
            role="tab"
            aria-selected={active}
            onclick={() => media.setMode(tab.id)}
            class={`flex items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition-all cursor-pointer ${
              active
                ? "bg-indigo-500/20 text-white border border-indigo-400/35"
                : "text-[#a1a1aa] border border-transparent hover:text-white"
            }`}
          >
            <Icon class={`w-3.5 h-3.5 ${active ? "text-indigo-300" : ""}`} />
            <span>{tab.label}</span>
          </button>
        {/each}
      </div>

      <!-- Accessible Custom Select -->
      <Select
        value={media.selectedQuality}
        options={qualityOptions}
        ariaLabel="Calidad de descarga"
        onchange={(val) => media.setQuality(val)}
      />

      <!-- Destination Folder / Remote Host Button -->
      {#if settings.downloadTarget === "remote"}
        <button
          type="button"
          onclick={onopenremote}
          class="flex items-center justify-between gap-2 rounded-xl border border-white/10 bg-[#0d1018] hover:border-white/20 px-3.5 py-2.5 text-xs text-[#e4e4e7] transition-colors cursor-pointer min-w-0"
        >
          <span class="flex items-center gap-2 min-w-0">
            <Monitor class="w-4 h-4 shrink-0 text-indigo-300" />
            <span class="font-tech truncate">
              {settings.remotePcIp || "Configurar PC remota"}
            </span>
          </span>
          <span class="text-[11px] text-indigo-300 shrink-0">PC</span>
        </button>
      {:else}
        <div class="flex items-stretch gap-1.5 min-w-0">
          <button
            type="button"
            onclick={onpickfolder}
            title={settings.downloadDir || "Seleccionar carpeta de destino"}
            class="flex-1 flex items-center justify-between gap-2 rounded-xl border border-white/10 bg-[#0d1018] hover:border-white/20 px-3.5 py-2.5 text-xs text-[#e4e4e7] transition-colors cursor-pointer min-w-0"
          >
            <span class="flex items-center gap-2 min-w-0">
              <FolderOpen class="w-4 h-4 shrink-0 text-indigo-300" />
              <span class="font-tech truncate">
                {settings.downloadDir || "Elegir carpeta…"}
              </span>
            </span>
            <span class="text-[11px] text-[#a1a1aa] shrink-0">Cambiar</span>
          </button>
          <button
            type="button"
            onclick={handleOpenFolder}
            disabled={!settings.downloadDir.trim()}
            aria-label="Abrir carpeta de descargas en el explorador"
            title="Abrir carpeta en el explorador"
            class="inline-flex items-center justify-center rounded-xl border border-white/10 bg-[#0d1018] hover:border-white/20 hover:text-white px-2.5 text-[#a1a1aa] transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed shrink-0"
          >
            <ExternalLink class="w-3.5 h-3.5" />
          </button>
        </div>
      {/if}
    </div>

    <!-- Primary Dispatch Row -->
    <div class="flex flex-col sm:flex-row items-stretch sm:items-center gap-2.5 pt-1">
      <button
        type="button"
        onclick={() => media.dispatchCurrent(onopenremote)}
        disabled={!media.urlInput.trim() || media.isBatchDispatching}
        class={`flex-1 flex items-center justify-center gap-2 rounded-xl px-5 py-3 text-sm font-semibold cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed ${
          alreadyExists && !media.isBatchDispatching
            ? "border border-emerald-500/40 bg-emerald-500/15 text-emerald-200 hover:bg-emerald-500/22 transition-colors"
            : "studio-btn-primary"
        }`}
      >
        {#if media.isBatchDispatching}
          <Loader2 class="w-4 h-4 animate-spin" />
        {:else if settings.downloadTarget === "remote"}
          <Monitor class="w-4 h-4" />
        {:else if alreadyExists}
          <Check class="w-4 h-4 stroke-[2.5]" />
        {:else}
          <Download class="w-4 h-4 stroke-[2.3]" />
        {/if}
        <span>{primaryLabel}</span>
      </button>

      {#if media.isBatchDispatching}
        <button
          type="button"
          onclick={() => media.cancelBatch()}
          class="inline-flex items-center justify-center gap-2 rounded-xl border border-rose-500/40 bg-rose-500/15 hover:bg-rose-500/25 px-4 py-3 text-xs font-semibold text-rose-200 transition-colors cursor-pointer shrink-0"
        >
          <Square class="w-3.5 h-3.5 fill-current" />
          <span>Detener lote</span>
        </button>
      {/if}
    </div>

    {#if media.isBatchDispatching && media.batchTotal > 0}
      <div class="h-1.5 w-full overflow-hidden rounded-full bg-white/8">
        <div
          class="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-200"
          style={`width: ${Math.round((media.batchSent / media.batchTotal) * 100)}%`}
        ></div>
      </div>
    {/if}
  </div>
</div>
