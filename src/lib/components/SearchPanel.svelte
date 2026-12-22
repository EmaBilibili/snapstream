<script lang="ts">
  import { AlertTriangle, Loader2, Search, X } from "lucide-svelte";
  import { media } from "$lib/state/media.svelte";
  import { isHttpUrl } from "$lib/utils/format";
  import SearchResultCard from "./SearchResultCard.svelte";

  interface Props {
    onopenremote: () => void;
    oninspect: (url: string) => void;
  }

  let { onopenremote, oninspect }: Props = $props();

  const exampleQueries = [
    { label: "Lofi hip hop", query: "lofi hip hop study beats" },
    { label: "Synthwave mix", query: "synthwave instrumental mix" },
    { label: "Ambient piano", query: "ambient piano relaxing" },
    { label: "Acoustic jazz", query: "acoustic jazz trio" }
  ];

  function handleKeydown(e: KeyboardEvent) {
    if (e.key !== "Enter") return;
    const raw = media.searchQuery.trim();
    if (!raw) return;
    if (isHttpUrl(raw)) {
      oninspect(raw);
    } else {
      void media.search(raw);
    }
  }
</script>

<div class="space-y-5">
  <div class="flex flex-col gap-1">
    <h1 class="text-xl sm:text-2xl font-semibold tracking-tight text-[#f4f4f5]">
      Buscar música
    </h1>
    <p class="text-xs sm:text-sm text-[#a1a1aa]">
      Encuentra pistas en YouTube Music y descárgalas en 1 clic con carátula y etiquetas ID3.
    </p>
  </div>

  <div class="studio-card p-4 sm:p-5 space-y-4">
    <div class="flex flex-col sm:flex-row gap-2.5">
      <div class="relative flex-1 flex items-center">
        <Search class="pointer-events-none absolute left-3.5 w-4 h-4 text-[#94a3b8]" />
        <input
          type="text"
          bind:value={media.searchQuery}
          onkeydown={handleKeydown}
          placeholder="Canción, artista o álbum…"
          aria-label="Buscar música"
          class="w-full rounded-xl border border-white/10 bg-[#0d1018] pl-10 pr-10 py-3 text-sm text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none transition-colors"
        />
        {#if media.searchQuery}
          <button
            type="button"
            onclick={() => media.clearSearch()}
            aria-label="Limpiar búsqueda"
            class="absolute right-2.5 rounded-lg p-1 text-[#a1a1aa] hover:bg-white/8 hover:text-white transition-colors cursor-pointer"
          >
            <X class="w-4 h-4" />
          </button>
        {/if}
      </div>

      <button
        type="button"
        onclick={() => media.search()}
        disabled={media.isSearching || !media.searchQuery.trim()}
        class="studio-btn-primary inline-flex items-center justify-center gap-2 rounded-xl px-6 py-3 text-sm font-semibold cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed shrink-0"
      >
        {#if media.isSearching}
          <Loader2 class="w-4 h-4 animate-spin" />
          <span>Buscando…</span>
        {:else}
          <Search class="w-4 h-4 stroke-[2.4]" />
          <span>Buscar</span>
        {/if}
      </button>
    </div>

    {#if media.searchResults.length === 0 && !media.isSearching && !media.searchError}
      <div class="flex flex-wrap items-center gap-2 pt-0.5">
        <span class="text-xs text-[#a1a1aa]">Sugerencias:</span>
        {#each exampleQueries as ex (ex.query)}
          <button
            type="button"
            onclick={() => media.search(ex.query)}
            class="rounded-full border border-white/10 bg-white/4 hover:bg-white/10 hover:border-white/20 px-3 py-1 text-xs text-[#e4e4e7] transition-colors cursor-pointer"
          >
            {ex.label}
          </button>
        {/each}
      </div>
    {/if}

    {#if media.searchError}
      <div
        role="alert"
        class="flex items-start gap-2.5 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200"
      >
        <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        <span class="select-text">{media.searchError}</span>
      </div>
    {/if}
  </div>

  {#if media.searchResults.length > 0}
    <section class="space-y-3">
      <div class="flex items-center justify-between gap-2 px-1">
        <span class="text-xs font-medium text-[#a1a1aa]">
          <strong class="font-tech text-[#f4f4f5]">{media.searchResults.length}</strong> resultados
          {#if media.isCheckingLibrary}
            · comprobando biblioteca…
          {/if}
        </span>
        <button
          type="button"
          onclick={() => (media.searchResults = [])}
          class="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-xs text-[#a1a1aa] hover:bg-white/8 hover:text-white transition-colors cursor-pointer"
        >
          <X class="w-3.5 h-3.5" />
          <span>Limpiar lista</span>
        </button>
      </div>

      <div class="grid grid-cols-1 xl:grid-cols-2 gap-3">
        {#each media.searchResults as item (item.id)}
          <SearchResultCard {item} {onopenremote} {oninspect} />
        {/each}
      </div>
    </section>
  {/if}
</div>
