<script lang="ts">
  import { ListMusic, Loader2, Monitor, Search, Share2, Sparkles } from "lucide-svelte";
  import { media } from "$lib/state/media.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import type { AndroidSharePayload } from "$lib/types";
  import { deriveSharedTitle } from "$lib/utils/androidBridge";
  import { isExplicitPlaylistUrl } from "$lib/utils/format";
  import Modal from "../ui/Modal.svelte";

  interface Props {
    open: boolean;
    share: AndroidSharePayload | null;
    onclose: () => void;
    onsendtopc: (payload: AndroidSharePayload) => Promise<void> | void;
    oninspect: (payload: AndroidSharePayload) => void;
  }

  let { open, share, onclose, onsendtopc, oninspect }: Props = $props();
  let isSending = $state(false);

  let audioFormatLabel = $derived(media.preferredAudioFormat.toUpperCase());

  let snippet = $derived.by(() => {
    if (!share) return "";
    const cleaned = share.text.replace(share.url, "").trim();
    if (cleaned.length >= 2) return cleaned;
    return "";
  });

  let displayTitle = $derived(share ? deriveSharedTitle(share) : "");
  let isPlaylistUrl = $derived(share ? isExplicitPlaylistUrl(share.url) : false);

  async function handleSendToPc() {
    if (!share || isSending) return;
    isSending = true;
    try {
      await onsendtopc(share);
    } finally {
      isSending = false;
    }
  }

  function handleInspect() {
    if (!share) return;
    oninspect(share);
  }
</script>

<Modal
  {open}
  title="Enlace compartido"
  subtitle="Envíalo al instante a tu PC remota o inspecciónalo primero."
  maxWidthClass="max-w-md"
  {onclose}
>
  {#snippet icon()}
    <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-indigo-400/35 bg-indigo-500/18 text-indigo-200">
      <Share2 class="w-5 h-5" />
    </div>
  {/snippet}

  {#if share}
    <div class="space-y-4">
      <!-- Shared payload card -->
      <div class="rounded-xl border border-white/10 bg-[#090b11] p-3 space-y-1.5">
        {#if snippet}
          <p class="text-xs font-medium text-[#f4f4f5] leading-snug line-clamp-2">
            {snippet}
          </p>
        {:else if displayTitle}
          <p class="text-xs font-medium text-[#f4f4f5] leading-snug truncate">
            {displayTitle}
          </p>
        {/if}
        <p class="font-tech text-[11px] text-indigo-200/90 break-all select-text">
          {share.url}
        </p>
      </div>

      <!-- Playlist recommendation tip -->
      {#if isPlaylistUrl}
        <div class="flex items-start gap-2.5 rounded-xl border border-indigo-400/25 bg-indigo-500/10 px-3 py-2.5 text-[11px] leading-relaxed text-indigo-100/90">
          <ListMusic class="w-4 h-4 shrink-0 text-indigo-300 mt-0.5" />
          <p class="m-0">
            <strong class="font-semibold text-white">Playlist detectada:</strong>
            te recomendamos usar <strong class="font-semibold text-indigo-200">Inspeccionar en SnapStream</strong> para elegir pistas y descargarlas en paralelo más rápido (también puedes enviarla directa con 1 toque).
          </p>
        </div>
      {/if}

      <!-- Primary 1-tap & Secondary actions -->
      <div class="space-y-2">
        <button
          type="button"
          onclick={handleSendToPc}
          disabled={isSending}
          class="studio-btn-primary flex w-full items-center justify-center gap-2 rounded-xl px-4 py-3 text-sm font-semibold cursor-pointer disabled:opacity-50"
        >
          {#if isSending}
            <Loader2 class="w-4 h-4 animate-spin" />
            <span>Enviando a PC…</span>
          {:else}
            <Monitor class="w-4 h-4" />
            <span>Enviar audio a PC ({audioFormatLabel})</span>
          {/if}
        </button>

        <button
          type="button"
          onclick={handleInspect}
          disabled={isSending}
          class={`flex w-full items-center justify-center gap-2 rounded-xl border px-4 py-2.5 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-50 ${
            isPlaylistUrl
              ? "border-indigo-400/40 bg-indigo-500/18 hover:bg-indigo-500/28 text-indigo-100"
              : "border-white/12 bg-white/6 hover:bg-white/12"
          }`}
        >
          <Search class="w-3.5 h-3.5 text-indigo-300" />
          <span>Inspeccionar en SnapStream</span>
        </button>
      </div>

      <!-- Auto-send toggle -->
      <div class="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-[#0d1018] px-3 py-2.5">
        <div class="min-w-0">
          <div class="inline-flex items-center gap-1.5 text-xs font-medium text-[#e4e4e7]">
            <Sparkles class="w-3.5 h-3.5 text-indigo-300 shrink-0" />
            <span>Enviar automáticamente a PC al compartir</span>
          </div>
          <p class="text-[11px] text-[#94a3b8] mt-0.5 leading-snug">
            Omite este diálogo y encola el audio directo en tu PC (con respaldo offline).
          </p>
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={settings.autoSendSharedUrl}
          aria-label="Enviar automáticamente a PC al compartir"
          onclick={() => (settings.autoSendSharedUrl = !settings.autoSendSharedUrl)}
          class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
            settings.autoSendSharedUrl
              ? "border-indigo-400/60 bg-indigo-500/80"
              : "border-white/15 bg-white/10"
          }`}
        >
          <span
            class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
              settings.autoSendSharedUrl ? "translate-x-4" : "translate-x-0.5"
            }`}
          ></span>
        </button>
      </div>
    </div>
  {/if}
</Modal>
