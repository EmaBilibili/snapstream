<script lang="ts">
  import { ArrowRight, CloudOff, Loader2, RefreshCw, Square } from "lucide-svelte";
  import { downloads } from "$lib/state/downloads.svelte";

  interface Props {
    onopenqueue: () => void;
  }

  let { onopenqueue }: Props = $props();

  let leadItem = $derived(downloads.activeItems[0] ?? downloads.pendingSyncItems[0] ?? null);
  let totalVisible = $derived(downloads.activeCount + downloads.pendingSyncCount);
  let extraCount = $derived(Math.max(0, totalVisible - 1));
  let isLeadPending = $derived(leadItem?.status === "pending_sync");
  let leadIsPlaylist = $derived(Boolean(leadItem?.speed.includes("Pista ")));

  let leadProgressWidth = $derived.by(() => {
    if (!leadItem) return 0;
    if (leadItem.percent > 0) return Math.min(100, leadItem.percent);
    if (leadItem.status === "processing" && !leadIsPlaylist) return 96;
    return 6;
  });

  let leadStatusSummary = $derived.by(() => {
    if (!leadItem) return "";
    const speed = leadItem.speed.trim();
    if (leadItem.status === "pending_sync") return "Esperando red";
    if (leadItem.status === "queued") return speed ? `En cola… · ${speed}` : "En cola…";
    if (leadItem.status === "processing") {
      const pct = Math.round(leadItem.percent);
      if (leadIsPlaylist || (leadItem.percent > 0 && leadItem.percent < 95)) {
        return speed ? `${pct}% · ${speed}` : `${pct}% · Procesando…`;
      }
      if (speed) {
        return leadItem.percent > 0 ? `${pct}% · ${speed}` : speed;
      }
      return "Procesando…";
    }
    const pct = `${Math.round(leadItem.percent)}%`;
    return speed ? `${pct} · ${speed}` : pct;
  });
</script>

{#if leadItem}
  <div
    class={`studio-card p-3 flex flex-col gap-2 ${
      isLeadPending
        ? "border-amber-500/35 bg-[#1b1710]/95"
        : "border-indigo-400/30 bg-[#121627]/95"
    }`}
  >
    <div class="flex items-center justify-between gap-3">
      <div class="flex items-center gap-2.5 min-w-0 flex-1">
        {#if isLeadPending}
          <CloudOff class="w-4 h-4 shrink-0 text-amber-300" />
        {:else}
          <Loader2 class="w-4 h-4 shrink-0 animate-spin text-indigo-300" />
        {/if}
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2 min-w-0">
            <span class="text-xs font-medium text-[#f4f4f5] truncate">{leadItem.title}</span>
            {#if extraCount > 0}
              <span
                class={`rounded-full px-1.5 py-0.5 font-tech text-[11px] shrink-0 ${
                  isLeadPending
                    ? "bg-amber-500/25 text-amber-200"
                    : "bg-indigo-500/25 text-indigo-200"
                }`}
              >
                +{extraCount}
              </span>
            {/if}
          </div>
          <div
            class={`font-tech text-[11px] truncate ${
              isLeadPending
                ? "text-amber-300"
                : leadIsPlaylist
                  ? "text-indigo-200"
                  : "text-[#a1a1aa]"
            }`}
            title={leadStatusSummary}
          >
            {leadStatusSummary}
          </div>
        </div>
      </div>

      <div class="flex items-center gap-1.5 shrink-0">
        {#if downloads.pendingSyncCount > 0}
          <button
            type="button"
            onclick={() => downloads.flushOutboxNow(true)}
            disabled={downloads.isFlushingOutbox}
            aria-label="Sincronizar cola pendiente"
            title="Sincronizar cola"
            class="inline-flex items-center gap-1 rounded-lg border border-amber-500/35 bg-amber-500/15 hover:bg-amber-500/25 px-2.5 py-1.5 text-xs font-medium text-amber-100 transition-colors cursor-pointer disabled:opacity-50"
          >
            <RefreshCw class={`w-3 h-3 ${downloads.isFlushingOutbox ? "animate-spin" : ""}`} />
            <span class="hidden sm:inline">Sincronizar</span>
          </button>
        {/if}

        <button
          type="button"
          onclick={() => downloads.cancel(leadItem.id)}
          aria-label="Cancelar descarga actual"
          title="Cancelar"
          class="rounded-lg border border-rose-500/35 bg-rose-500/12 hover:bg-rose-500/25 p-1.5 text-rose-200 transition-colors cursor-pointer"
        >
          <Square class="w-3 h-3 fill-current" />
        </button>
        <button
          type="button"
          onclick={onopenqueue}
          class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/8 hover:bg-white/14 px-2.5 py-1.5 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer"
        >
          <span>Cola ({totalVisible})</span>
          <ArrowRight class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    {#if !isLeadPending}
      <div class="h-1 w-full overflow-hidden rounded-full bg-white/8">
        <div
          class="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-300"
          style={`width: ${leadProgressWidth}%`}
        ></div>
      </div>
    {/if}
  </div>
{/if}
