<script lang="ts">
  import {
    AlertTriangle,
    CheckCircle2,
    Copy,
    FileWarning,
    Loader2,
    RefreshCw,
    ShieldCheck,
    Sparkles,
    Trash2
  } from "lucide-svelte";
  import { cleanLibraryItems, scanLibraryHygiene } from "$lib/ipc/client";
  import { toast } from "$lib/state/toast.svelte";
  import type { LibraryHygieneReport } from "$lib/types";
  import { extractErrorMessage, formatBytes } from "$lib/utils/format";
  import Modal from "../ui/Modal.svelte";

  interface Props {
    open: boolean;
    onclose: () => void;
    targetDir?: string;
  }

  let { open, onclose, targetDir }: Props = $props();

  type CleanerTab = "artifacts" | "duplicates";

  let activeTab = $state<CleanerTab>("artifacts");
  let report = $state<LibraryHygieneReport | null>(null);
  let isScanning = $state(false);
  let isCleaning = $state(false);
  let scanError = $state("");
  let selectedPaths = $state<string[]>([]);
  let seededForOpen = false;

  let selectedSet = $derived(new Set(selectedPaths));

  let selectedSizeBytes = $derived.by(() => {
    if (!report || selectedPaths.length === 0) return 0;
    let total = 0;
    for (const art of report.artifacts) {
      if (selectedSet.has(art.path)) total += art.size_bytes;
    }
    for (const dup of report.duplicates) {
      if (selectedSet.has(dup.remove_path)) total += dup.size_bytes;
    }
    return total;
  });

  let artifactCount = $derived(report?.artifacts.length ?? 0);
  let duplicateCount = $derived(report?.duplicates.length ?? 0);
  let totalCandidates = $derived(artifactCount + duplicateCount);

  async function runScan() {
    if (isScanning) return;
    isScanning = true;
    scanError = "";
    try {
      const res = await scanLibraryHygiene(targetDir);
      report = res;
      // Pre-select leftover artifacts by default; duplicates remain opt-in or selectable
      selectedPaths = res.artifacts.map((a) => a.path);
      if (res.artifacts.length === 0 && res.duplicates.length > 0) {
        activeTab = "duplicates";
      } else {
        activeTab = "artifacts";
      }
    } catch (err: unknown) {
      scanError = extractErrorMessage(err);
    } finally {
      isScanning = false;
    }
  }

  $effect(() => {
    if (open) {
      if (!seededForOpen) {
        seededForOpen = true;
        void runScan();
      }
    } else {
      seededForOpen = false;
    }
  });

  function togglePath(path: string) {
    if (selectedSet.has(path)) {
      selectedPaths = selectedPaths.filter((p) => p !== path);
    } else {
      selectedPaths = [...selectedPaths, path];
    }
  }

  function selectAllCurrentTab() {
    if (!report) return;
    const next = new Set(selectedPaths);
    if (activeTab === "artifacts") {
      for (const a of report.artifacts) next.add(a.path);
    } else {
      for (const d of report.duplicates) next.add(d.remove_path);
    }
    selectedPaths = Array.from(next);
  }

  function clearCurrentTabSelection() {
    if (!report) return;
    const toRemove = new Set(
      activeTab === "artifacts"
        ? report.artifacts.map((a) => a.path)
        : report.duplicates.map((d) => d.remove_path)
    );
    selectedPaths = selectedPaths.filter((p) => !toRemove.has(p));
  }

  async function handleClean() {
    if (isCleaning || selectedPaths.length === 0) return;
    isCleaning = true;
    try {
      const res = await cleanLibraryItems(selectedPaths, targetDir);
      if (res.deleted_count > 0) {
        toast.success(
          `Limpieza completada: ${res.deleted_count} archivo(s) eliminados (${formatBytes(res.freed_bytes)} liberados)`
        );
      } else {
        toast.info("No se eliminaron archivos");
      }
      if (res.skipped.length > 0) {
        toast.warning(`${res.skipped.length} elemento(s) omitidos por seguridad`);
      }
      selectedPaths = [];
      await runScan();
    } catch (err: unknown) {
      toast.error(`Error durante la limpieza: ${extractErrorMessage(err)}`);
    } finally {
      isCleaning = false;
    }
  }

  function artifactKindLabel(kind: "part" | "ytdl" | "temp_format" | "webp"): string {
    switch (kind) {
      case "part":
        return ".part";
      case "ytdl":
        return ".ytdl";
      case "webp":
        return ".webp";
      default:
        return "temporal";
    }
  }
</script>

<Modal
  {open}
  title="Higiene y limpieza de biblioteca"
  subtitle="Detecta residuos de descargas incompletas y duplicados de formato para recuperar espacio."
  maxWidthClass="max-w-2xl"
  {onclose}
>
  {#snippet icon()}
    <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-emerald-500/30 bg-emerald-500/12 text-emerald-300">
      <Sparkles class="w-5 h-5" />
    </div>
  {/snippet}

  <div class="space-y-4">
    <!-- Emerald M3U8 Protection Banner -->
    <div class="flex items-start gap-2.5 rounded-xl border border-emerald-500/30 bg-emerald-500/10 px-3.5 py-2.5 text-xs text-emerald-200">
      <ShieldCheck class="w-4 h-4 shrink-0 text-emerald-400 mt-0.5" />
      <div class="min-w-0 space-y-0.5">
        <div class="font-semibold text-emerald-100">
          Tus playlists <span class="font-tech">.m3u8</span> están protegidas y nunca se modifican
        </div>
        {#if report}
          <div class="text-[11px] text-emerald-200/80 break-all">
            Carpeta: <span class="font-tech">{report.scanned_dir}</span> ·
            <span class="font-tech">{report.total_audio_files}</span> pistas de audio
            {#if report.protected_playlists > 0}
              · <span class="font-tech">{report.protected_playlists}</span> playlists protegidas
            {/if}
          </div>
        {/if}
      </div>
    </div>

    {#if scanError}
      <div
        role="alert"
        class="flex items-start gap-2.5 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200"
      >
        <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        <span class="select-text break-words">{scanError}</span>
      </div>
    {/if}

    {#if isScanning && !report}
      <div class="flex flex-col items-center justify-center gap-3 py-12 text-xs text-[#a1a1aa]">
        <Loader2 class="w-6 h-6 animate-spin text-indigo-400" />
        <span>Escaneando biblioteca de música…</span>
      </div>
    {:else if report}
      <!-- Metrics Summary -->
      <div class="grid grid-cols-3 gap-2.5">
        <div class="studio-elevated px-3 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Residuos</div>
          <div class="mt-0.5 font-tech text-sm font-semibold text-[#f4f4f5]">{artifactCount}</div>
        </div>
        <div class="studio-elevated px-3 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Duplicados</div>
          <div class="mt-0.5 font-tech text-sm font-semibold text-[#f4f4f5]">{duplicateCount}</div>
        </div>
        <div class="studio-elevated px-3 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Espacio recuperable</div>
          <div class="mt-0.5 font-tech text-sm font-semibold text-emerald-300">
            {formatBytes(report.total_reclaimable_bytes)}
          </div>
        </div>
      </div>

      {#if totalCandidates === 0}
        <div class="rounded-xl border border-dashed border-emerald-500/25 bg-emerald-500/6 py-10 px-4 text-center space-y-2">
          <CheckCircle2 class="w-8 h-8 text-emerald-400 mx-auto" />
          <div class="text-sm font-semibold text-[#f4f4f5]">Tu biblioteca está impecable</div>
          <p class="text-xs text-[#a1a1aa]">
            No se encontraron archivos temporales (`.webp`, `.part`, `.ytdl`) ni duplicados de formato.
          </p>
        </div>
      {:else}
        <!-- Section Switcher + Bulk Select -->
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div
            role="tablist"
            aria-label="Categorías de higiene"
            class="inline-flex gap-1 rounded-xl border border-white/8 bg-[#090b11] p-1"
          >
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "artifacts"}
              onclick={() => (activeTab = "artifacts")}
              class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                activeTab === "artifacts"
                  ? "bg-indigo-500/20 text-white border border-indigo-400/30"
                  : "text-[#a1a1aa] border border-transparent hover:text-white"
              }`}
            >
              <FileWarning class="w-3.5 h-3.5" />
              <span>Residuos</span>
              <span class="font-tech text-[11px] opacity-80">{artifactCount}</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "duplicates"}
              onclick={() => (activeTab = "duplicates")}
              class={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
                activeTab === "duplicates"
                  ? "bg-indigo-500/20 text-white border border-indigo-400/30"
                  : "text-[#a1a1aa] border border-transparent hover:text-white"
              }`}
            >
              <Copy class="w-3.5 h-3.5" />
              <span>Duplicados (.mp3 vs .opus)</span>
              <span class="font-tech text-[11px] opacity-80">{duplicateCount}</span>
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            <button
              type="button"
              onclick={selectAllCurrentTab}
              class="rounded-lg border border-white/10 bg-white/5 hover:bg-white/12 px-2.5 py-1 text-[11px] font-medium text-[#e4e4e7] transition-colors cursor-pointer"
            >
              Seleccionar todos
            </button>
            <button
              type="button"
              onclick={clearCurrentTabSelection}
              class="rounded-lg border border-white/10 bg-white/5 hover:bg-white/12 px-2.5 py-1 text-[11px] font-medium text-[#a1a1aa] hover:text-white transition-colors cursor-pointer"
            >
              Ninguno
            </button>
          </div>
        </div>

        <!-- Artifacts List -->
        {#if activeTab === "artifacts"}
          {#if report.artifacts.length === 0}
            <div class="rounded-xl border border-dashed border-white/10 bg-[#0d1018]/60 py-8 text-center text-xs text-[#a1a1aa]">
              No se detectaron archivos residuales (`.webp`, `.part`, `.ytdl`).
            </div>
          {:else}
            <ul class="max-h-64 overflow-y-auto space-y-1.5 pr-1">
              {#each report.artifacts as art (art.path)}
                {@const checked = selectedSet.has(art.path)}
                <li
                  class={`flex items-center justify-between gap-3 rounded-xl border px-3 py-2 text-xs transition-colors ${
                    checked
                      ? "border-indigo-400/30 bg-[#0d1018]"
                      : "border-white/6 bg-[#090b11]/60 opacity-75"
                  }`}
                >
                  <label class="flex items-center gap-2.5 min-w-0 flex-1 cursor-pointer select-none">
                    <input
                      type="checkbox"
                      {checked}
                      onchange={() => togglePath(art.path)}
                      class="h-4 w-4 shrink-0 rounded border-white/20 bg-[#090b11] accent-indigo-500 cursor-pointer"
                    />
                    <span class="rounded bg-amber-500/15 border border-amber-500/25 px-1.5 py-0.5 font-tech text-[10px] font-semibold text-amber-200 shrink-0">
                      {artifactKindLabel(art.kind)}
                    </span>
                    <span class="truncate text-[#f4f4f5] font-tech text-[11px]" title={art.path}>
                      {art.filename}
                    </span>
                  </label>
                  <span class="font-tech text-[11px] text-[#a1a1aa] shrink-0">
                    {formatBytes(art.size_bytes)}
                  </span>
                </li>
              {/each}
            </ul>
          {/if}
        {:else}
          <!-- Duplicates List -->
          {#if report.duplicates.length === 0}
            <div class="rounded-xl border border-dashed border-white/10 bg-[#0d1018]/60 py-8 text-center text-xs text-[#a1a1aa]">
              No se detectaron pistas duplicadas en distintos formatos.
            </div>
          {:else}
            <ul class="max-h-64 overflow-y-auto space-y-1.5 pr-1">
              {#each report.duplicates as dup (dup.remove_path)}
                {@const checked = selectedSet.has(dup.remove_path)}
                <li
                  class={`flex items-center justify-between gap-3 rounded-xl border px-3 py-2.5 text-xs transition-colors ${
                    checked
                      ? "border-indigo-400/30 bg-[#0d1018]"
                      : "border-white/6 bg-[#090b11]/60 opacity-80"
                  }`}
                >
                  <label class="flex items-start gap-2.5 min-w-0 flex-1 cursor-pointer select-none">
                    <input
                      type="checkbox"
                      {checked}
                      onchange={() => togglePath(dup.remove_path)}
                      class="mt-0.5 h-4 w-4 shrink-0 rounded border-white/20 bg-[#090b11] accent-indigo-500 cursor-pointer"
                    />
                    <div class="min-w-0 flex-1 space-y-1">
                      <div class="flex items-center gap-1.5 min-w-0">
                        <span class="rounded bg-rose-500/15 border border-rose-500/30 px-1.5 py-0.5 font-tech text-[10px] uppercase font-semibold text-rose-200 shrink-0">
                          Eliminar .{dup.remove_ext}
                        </span>
                        <span class="truncate font-tech text-[11px] text-[#f4f4f5]" title={dup.remove_path}>
                          {dup.remove_filename}
                        </span>
                      </div>
                      <div class="flex items-center gap-1.5 min-w-0 text-[11px] text-[#a1a1aa]">
                        <span class="rounded bg-emerald-500/12 border border-emerald-500/25 px-1.5 py-0.5 font-tech text-[10px] uppercase font-semibold text-emerald-300 shrink-0">
                          Conservar .{dup.keep_ext}
                        </span>
                        <span class="truncate font-tech" title={dup.keep_path}>
                          {dup.keep_filename}
                        </span>
                      </div>
                    </div>
                  </label>
                  <span class="font-tech text-[11px] text-[#a1a1aa] shrink-0">
                    {formatBytes(dup.size_bytes)}
                  </span>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      {/if}
    {/if}
  </div>

  {#snippet footer()}
    <button
      type="button"
      onclick={runScan}
      disabled={isScanning || isCleaning}
      class="inline-flex items-center gap-1.5 rounded-xl border border-white/10 bg-white/5 hover:bg-white/10 px-3 py-2 text-xs font-medium text-[#e4e4e7] transition-colors cursor-pointer disabled:opacity-45"
    >
      <RefreshCw class={`w-3.5 h-3.5 ${isScanning ? "animate-spin" : ""}`} />
      <span>Re-escanear</span>
    </button>

    <button
      type="button"
      onclick={onclose}
      disabled={isCleaning}
      class="rounded-xl px-3.5 py-2 text-xs font-medium text-[#a1a1aa] hover:text-white cursor-pointer disabled:opacity-45"
    >
      Cerrar
    </button>

    <button
      type="button"
      onclick={handleClean}
      disabled={isCleaning || isScanning || selectedPaths.length === 0}
      class="inline-flex items-center gap-1.5 rounded-xl border border-rose-500/40 bg-rose-500/20 hover:bg-rose-500/30 px-4 py-2 text-xs font-semibold text-rose-100 transition-colors cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
    >
      {#if isCleaning}
        <Loader2 class="w-3.5 h-3.5 animate-spin" />
        <span>Limpiando…</span>
      {:else}
        <Trash2 class="w-3.5 h-3.5" />
        <span>
          Limpiar {selectedPaths.length} archivo{selectedPaths.length === 1 ? "" : "s"} ({formatBytes(selectedSizeBytes)})
        </span>
      {/if}
    </button>
  {/snippet}
</Modal>
