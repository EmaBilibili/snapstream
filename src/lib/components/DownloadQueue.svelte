<script lang="ts">
  import {
    CheckCheck,
    CloudOff,
    ListChecks,
    Loader2,
    RefreshCw,
    RotateCcw,
    Trash2
  } from "lucide-svelte";
  import { downloads } from "$lib/state/downloads.svelte";
  import type { QueueFilter } from "$lib/types";
  import DownloadItemCard from "./DownloadItemCard.svelte";
  import Modal from "./ui/Modal.svelte";

  interface Props {
    onsearchalternative: (title: string) => void;
    ongotourl: () => void;
  }

  let { onsearchalternative, ongotourl }: Props = $props();
  let confirmClearAll = $state(false);

  const tabs: { id: QueueFilter; label: string }[] = [
    { id: "all", label: "Todas" },
    { id: "active", label: "Activas" },
    { id: "completed", label: "Completadas" },
    { id: "errors", label: "Errores" }
  ];

  function countFor(id: QueueFilter): number {
    switch (id) {
      case "active":
        return downloads.activeCount + downloads.pendingSyncCount;
      case "completed":
        return downloads.completedCount;
      case "errors":
        return downloads.errorCount;
      default:
        return downloads.items.length;
    }
  }

  let clearConfirmSubtitle = $derived.by(() => {
    const active = downloads.activeCount;
    const pending = downloads.pendingSyncCount;
    if (active > 0 && pending > 0) {
      return `Hay ${active} descarga(s) activa(s) y ${pending} pendiente(s) de sincronizar. Se cancelarán las activas y se vaciará la cola.`;
    }
    if (active > 0) {
      return `Hay ${active} descarga(s) activa(s). Se cancelarán y se eliminará todo el registro de la cola.`;
    }
    if (pending > 0) {
      return `Hay ${pending} descarga(s) pendiente(s) de sincronizar. Se eliminarán de la cola pendiente.`;
    }
    return "Se eliminará todo el registro visual de la cola.";
  });

  function handleClearClick() {
    if (downloads.activeCount > 0 || downloads.pendingSyncCount > 0) {
      confirmClearAll = true;
    } else {
      downloads.clearCompleted();
    }
  }
</script>

<div class="space-y-5">
  <div class="flex flex-col sm:flex-row sm:items-end justify-between gap-3">
    <div class="space-y-1">
      <h1 class="text-xl sm:text-2xl font-semibold tracking-tight text-[#f4f4f5]">
        Cola de descargas
      </h1>
      <p class="text-xs sm:text-sm text-[#a1a1aa]">
        Gestiona transferencias locales y remotas en tiempo real.
      </p>
    </div>

    {#if downloads.items.length > 0}
      <div class="flex flex-wrap items-center gap-2 shrink-0">
        {#if downloads.pendingSyncCount > 0}
          <button
            type="button"
            onclick={() => downloads.flushOutboxNow(true)}
            disabled={downloads.isFlushingOutbox}
            class="inline-flex items-center gap-1.5 rounded-xl border border-amber-500/40 bg-amber-500/15 hover:bg-amber-500/25 px-3 py-2 text-xs font-semibold text-amber-100 transition-colors cursor-pointer disabled:opacity-50"
          >
            {#if downloads.isFlushingOutbox}
              <Loader2 class="w-3.5 h-3.5 animate-spin" />
              <span>Sincronizando…</span>
            {:else}
              <RefreshCw class="w-3.5 h-3.5" />
              <span>Sincronizar cola ({downloads.pendingSyncCount})</span>
            {/if}
          </button>
        {/if}

        {#if downloads.failedCount > 0}
          <button
            type="button"
            onclick={() => downloads.retryAllFailed()}
            disabled={downloads.isRetryingFailed}
            class="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/15 hover:bg-rose-500/25 px-3 py-2 text-xs font-semibold text-rose-100 transition-colors cursor-pointer disabled:opacity-50"
          >
            {#if downloads.isRetryingFailed}
              <Loader2 class="w-3.5 h-3.5 animate-spin" />
              <span>Reintentando…</span>
            {:else}
              <RotateCcw class="w-3.5 h-3.5" />
              <span>Reintentar errores ({downloads.failedCount})</span>
            {/if}
          </button>
        {/if}

        {#if downloads.completedCount > 0}
          <button
            type="button"
            onclick={() => downloads.clearCompleted()}
            class="inline-flex items-center gap-1.5 rounded-xl border border-white/10 bg-white/5 hover:bg-white/10 px-3 py-2 text-xs font-medium text-[#e4e4e7] transition-colors cursor-pointer"
          >
            <CheckCheck class="w-3.5 h-3.5" />
            <span>Limpiar completadas</span>
          </button>
        {/if}

        <button
          type="button"
          onclick={handleClearClick}
          class="inline-flex items-center gap-1.5 rounded-xl border border-white/10 bg-white/4 hover:border-rose-500/40 hover:bg-rose-500/12 px-3 py-2 text-xs font-medium text-[#a1a1aa] hover:text-rose-200 transition-colors cursor-pointer"
        >
          <Trash2 class="w-3.5 h-3.5" />
          <span>Vaciar</span>
        </button>
      </div>
    {/if}
  </div>

  <!-- Outbox pending notice -->
  {#if downloads.pendingSyncCount > 0}
    <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-2.5 rounded-xl border border-amber-500/30 bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-100">
      <div class="flex items-center gap-2 min-w-0">
        <CloudOff class="w-4 h-4 shrink-0 text-amber-300" />
        <span>
          {downloads.pendingSyncCount === 1
            ? "1 descarga esperando red para enviarse a tu PC remota."
            : `${downloads.pendingSyncCount} descargas esperando red para enviarse a tu PC remota.`}
        </span>
      </div>
      <button
        type="button"
        onclick={() => downloads.flushOutboxNow(true)}
        disabled={downloads.isFlushingOutbox}
        class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-amber-400/40 bg-amber-500/20 hover:bg-amber-500/30 px-2.5 py-1.5 text-[11px] font-semibold text-amber-100 transition-colors cursor-pointer shrink-0 disabled:opacity-50"
      >
        {#if downloads.isFlushingOutbox}
          <Loader2 class="w-3 h-3 animate-spin" />
        {:else}
          <RefreshCw class="w-3 h-3" />
        {/if}
        <span>Reintentar ahora</span>
      </button>
    </div>
  {/if}

  <!-- Filter Tabs -->
  <div
    role="tablist"
    aria-label="Filtrar cola de descargas"
    class="inline-flex flex-wrap gap-1 rounded-xl border border-white/8 bg-[#0c0f17] p-1"
  >
    {#each tabs as tab (tab.id)}
      {@const active = downloads.filter === tab.id}
      {@const count = countFor(tab.id)}
      <button
        type="button"
        role="tab"
        aria-selected={active}
        onclick={() => (downloads.filter = tab.id)}
        class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
          active
            ? "bg-indigo-500/20 text-white border border-indigo-400/30"
            : "text-[#a1a1aa] border border-transparent hover:text-white"
        }`}
      >
        <span>{tab.label}</span>
        <span class={`font-tech text-[11px] ${active ? "text-indigo-200" : "text-[#94a3b8]"}`}>
          {count}
        </span>
      </button>
    {/each}
  </div>

  <!-- Queue List -->
  {#if downloads.filteredItems.length === 0}
    <div class="studio-card border-dashed py-14 px-6 flex flex-col items-center justify-center text-center space-y-3">
      <div class="flex h-12 w-12 items-center justify-center rounded-2xl border border-white/10 bg-white/4 text-[#a1a1aa]">
        <ListChecks class="w-6 h-6" />
      </div>
      <div class="space-y-1">
        <p class="text-sm font-medium text-[#f4f4f5]">
          {downloads.items.length === 0
            ? "Tu cola está vacía"
            : "No hay elementos en este filtro"}
        </p>
        <p class="text-xs text-[#a1a1aa] max-w-sm">
          {downloads.items.length === 0
            ? "Pega un enlace o busca música para iniciar tu primera descarga."
            : "Prueba cambiando de pestaña para ver el resto de tareas."}
        </p>
      </div>
      {#if downloads.items.length === 0}
        <button
          type="button"
          onclick={ongotourl}
          class="studio-btn-primary rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer mt-1"
        >
          Ir a Descargar URL
        </button>
      {/if}
    </div>
  {:else}
    <div class="space-y-2.5">
      {#each downloads.filteredItems as item (item.id)}
        <DownloadItemCard {item} {onsearchalternative} />
      {/each}
    </div>
  {/if}
</div>

<Modal
  open={confirmClearAll}
  title="¿Vaciar toda la cola?"
  subtitle={clearConfirmSubtitle}
  maxWidthClass="max-w-md"
  onclose={() => (confirmClearAll = false)}
>
  <p class="text-xs text-[#a1a1aa] leading-relaxed">
    Si solo quieres borrar el historial terminado sin perder el seguimiento de las tareas en curso, elige <strong class="text-[#f4f4f5]">Solo completadas</strong>.
  </p>

  {#snippet footer()}
    <button
      type="button"
      onclick={() => (confirmClearAll = false)}
      class="rounded-xl px-3.5 py-2 text-xs font-medium text-[#a1a1aa] hover:text-white cursor-pointer"
    >
      Cancelar
    </button>
    <button
      type="button"
      onclick={() => {
        downloads.clearCompleted();
        confirmClearAll = false;
      }}
      class="rounded-xl border border-white/12 bg-white/8 hover:bg-white/14 px-3.5 py-2 text-xs font-medium text-[#f4f4f5] cursor-pointer"
    >
      Solo completadas
    </button>
    <button
      type="button"
      onclick={() => {
        downloads.clearAll();
        confirmClearAll = false;
      }}
      class="rounded-xl border border-rose-500/40 bg-rose-500/20 hover:bg-rose-500/30 px-3.5 py-2 text-xs font-semibold text-rose-100 cursor-pointer"
    >
      Vaciar todo
    </button>
  {/snippet}
</Modal>
