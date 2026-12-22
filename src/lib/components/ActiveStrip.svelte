<script lang="ts">
  import { ArrowRight, Loader2, Square } from "lucide-svelte";
  import { downloads } from "$lib/state/downloads.svelte";

  interface Props {
    onopenqueue: () => void;
  }

  let { onopenqueue }: Props = $props();

  let leadItem = $derived(downloads.activeItems[0] ?? null);
  let extraCount = $derived(Math.max(0, downloads.activeCount - 1));
</script>

{#if leadItem}
  <div class="studio-card border-indigo-400/30 bg-[#121627]/95 p-3 flex flex-col gap-2">
    <div class="flex items-center justify-between gap-3">
      <div class="flex items-center gap-2.5 min-w-0 flex-1">
        <Loader2 class="w-4 h-4 shrink-0 animate-spin text-indigo-300" />
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-2 min-w-0">
            <span class="text-xs font-medium text-[#f4f4f5] truncate">{leadItem.title}</span>
            {#if extraCount > 0}
              <span class="rounded-full bg-indigo-500/25 px-1.5 py-0.5 font-tech text-[11px] text-indigo-200 shrink-0">
                +{extraCount}
              </span>
            {/if}
          </div>
          <div class="font-tech text-[11px] text-[#a1a1aa]">
            {leadItem.status === "processing"
              ? "Procesando…"
              : leadItem.status === "queued"
                ? "En cola…"
                : `${Math.round(leadItem.percent)}%`}
            {#if leadItem.speed}
              · {leadItem.speed}
            {/if}
          </div>
        </div>
      </div>

      <div class="flex items-center gap-1.5 shrink-0">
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
          <span>Cola ({downloads.activeCount})</span>
          <ArrowRight class="w-3.5 h-3.5" />
        </button>
      </div>
    </div>

    <div class="h-1 w-full overflow-hidden rounded-full bg-white/8">
      <div
        class="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-300"
        style={`width: ${leadItem.status === "processing" ? 96 : Math.max(leadItem.status === "queued" ? 8 : 0, Math.min(100, leadItem.percent))}%`}
      ></div>
    </div>
  </div>
{/if}
