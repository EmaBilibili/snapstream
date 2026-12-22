<script lang="ts">
  import { Check, Music, Search, X } from "lucide-svelte";
  import { media } from "$lib/state/media.svelte";
  import { formatDuration } from "$lib/utils/format";

  let totalCount = $derived(media.currentPreview?.entries.length ?? 0);
  let filtered = $derived(media.filteredPlaylistEntries);
</script>

{#if media.currentPreview?.is_playlist && media.showPlaylistDrawer}
  <div class="border-t border-white/8 pt-3.5 space-y-3">
    <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
      <div class="flex items-center gap-2 text-xs text-[#a1a1aa]">
        <span>
          Mostrando <strong class="text-[#f4f4f5] font-tech">{filtered.length}</strong> de
          <strong class="text-[#f4f4f5] font-tech">{totalCount}</strong> pistas
        </span>
      </div>

      <div class="relative w-full sm:w-64">
        <Search class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-[#a1a1aa]" />
        <input
          type="text"
          bind:value={media.playlistFilter}
          placeholder="Filtrar pistas…"
          aria-label="Filtrar pistas de la playlist"
          class="w-full rounded-lg border border-white/10 bg-[#0d1018] pl-8 pr-8 py-1.5 text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none transition-colors"
        />
        {#if media.playlistFilter}
          <button
            type="button"
            onclick={() => (media.playlistFilter = "")}
            aria-label="Limpiar filtro"
            class="absolute right-2 top-1/2 -translate-y-1/2 text-[#a1a1aa] hover:text-white cursor-pointer"
          >
            <X class="w-3.5 h-3.5" />
          </button>
        {/if}
      </div>
    </div>

    {#if filtered.length === 0}
      <div class="rounded-xl border border-dashed border-white/10 bg-[#0d1018]/60 py-6 text-center text-xs text-[#a1a1aa]">
        Ninguna pista coincide con "{media.playlistFilter}".
      </div>
    {:else}
      <ul class="max-h-72 overflow-y-auto space-y-1.5 pr-1">
        {#each filtered as entry, idx (entry.url || entry.id || `${idx}_${entry.title}`)}
          {@const libState = media.isEntryInLibrary(entry)}
          {@const duration = formatDuration(entry.duration, entry.duration_string)}
          <li
            class="flex items-center justify-between gap-3 rounded-xl border border-white/6 bg-[#0d1018]/80 px-3 py-2 text-xs hover:border-white/14 hover:bg-[#171b28]/70 transition-colors"
          >
            <div class="flex items-center gap-2.5 min-w-0 flex-1">
              <span class="font-tech text-[11px] text-[#94a3b8] w-6 shrink-0 text-right">
                {idx + 1}
              </span>
              <div class="min-w-0 flex-1">
                <div class="truncate font-medium text-[#f4f4f5]" title={entry.title}>
                  {entry.title}
                </div>
                {#if entry.uploader || duration}
                  <div class="flex items-center gap-2 text-[11px] text-[#a1a1aa] mt-0.5 truncate">
                    {#if entry.uploader}
                      <span class="truncate">{entry.uploader}</span>
                    {/if}
                    {#if duration}
                      <span class="font-tech shrink-0">{duration}</span>
                    {/if}
                  </div>
                {/if}
              </div>
            </div>

            {#if libState?.exists}
              <span
                title={libState.matched_file ? `En biblioteca: ${libState.matched_file}` : "Ya está en tu biblioteca"}
                class="inline-flex items-center gap-1 rounded-full border border-emerald-500/30 bg-emerald-500/12 px-2 py-0.5 text-[11px] font-medium text-emerald-300 shrink-0"
              >
                <Check class="w-3 h-3 stroke-[2.5]" />
                <span>En biblioteca</span>
              </span>
            {:else}
              <span class="inline-flex items-center gap-1 rounded-full border border-white/10 bg-white/5 px-2 py-0.5 text-[11px] text-[#a1a1aa] shrink-0">
                <Music class="w-3 h-3" />
                <span>Pendiente</span>
              </span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
{/if}
