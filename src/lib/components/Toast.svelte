<script lang="ts">
  import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-svelte";
  import { toast } from "$lib/state/toast.svelte";
</script>

{#if toast.items.length > 0}
  <div
    role="status"
    aria-live="polite"
    aria-atomic="false"
    class="pointer-events-none fixed bottom-5 left-4 right-4 z-50 flex flex-col items-end gap-2 sm:left-auto sm:right-5 sm:max-w-sm"
  >
    {#each toast.items as item (item.id)}
      {@const palette =
        item.kind === "success"
          ? "border-emerald-500/35 bg-[#101c1a]/95 text-emerald-100"
          : item.kind === "error"
            ? "border-rose-500/40 bg-[#1f1218]/95 text-rose-100"
            : item.kind === "warning"
              ? "border-amber-500/35 bg-[#1f1910]/95 text-amber-100"
              : "border-white/14 bg-[#171b28]/95 text-[#f4f4f5]"}
      <div
        class={`pointer-events-auto flex w-full items-start gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs shadow-2xl shadow-black/60 backdrop-blur-md ${palette}`}
      >
        {#if item.kind === "success"}
          <CheckCircle2 class="w-4 h-4 shrink-0 text-emerald-400 mt-0.5" />
        {:else if item.kind === "error"}
          <XCircle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        {:else if item.kind === "warning"}
          <AlertTriangle class="w-4 h-4 shrink-0 text-amber-400 mt-0.5" />
        {:else}
          <Info class="w-4 h-4 shrink-0 text-indigo-300 mt-0.5" />
        {/if}
        <span class="flex-1 leading-relaxed break-words">{item.message}</span>
        <button
          type="button"
          onclick={() => toast.dismiss(item.id)}
          aria-label="Descartar notificación"
          class="rounded p-0.5 text-[#a1a1aa] hover:bg-white/10 hover:text-white cursor-pointer shrink-0"
        >
          <X class="w-3.5 h-3.5" />
        </button>
      </div>
    {/each}
  </div>
{/if}
