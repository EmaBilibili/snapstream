<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import {
    AlertTriangle,
    Check,
    Download,
    ExternalLink,
    Loader2,
    Sparkles
  } from "lucide-svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import { updater } from "$lib/state/updater.svelte";
  import { formatReleaseDate } from "$lib/utils/format";
  import { isNewerVersion } from "$lib/utils/semver";
  import Modal from "../ui/Modal.svelte";

  async function openExternal(url: string) {
    try {
      await openUrl(url);
    } catch (err: unknown) {
      const opened = window.open(url, "_blank", "noopener,noreferrer");
      if (!opened) {
        const detail = err instanceof Error ? err.message : String(err);
        toast.warning(`No se pudo abrir el enlace externo: ${detail}`);
      }
    }
  }

  let release = $derived(updater.latestRelease);
  let releaseIsNewer = $derived(
    release ? isNewerVersion(release.tag_name, updater.currentVersion) : false
  );
  let releaseReady = $derived(
    release ? updater.isReleaseReadyForOs(settings.environment?.os, release) : false
  );
  let releaseIsNewerAndReady = $derived(releaseIsNewer && releaseReady);
  let primaryAsset = $derived(
    release ? updater.getRecommendedAsset(settings.environment?.os, release) : null
  );
  let secondaryAssets = $derived(
    release && primaryAsset ? updater.getSecondaryAssets(release, primaryAsset.url) : []
  );
  let displayVersion = $derived(
    updater.nativeState.version ?? release?.tag_name ?? updater.currentVersion
  );
</script>

<Modal
  open={updater.showModal}
  title="Actualizaciones de SnapStream"
  subtitle={`Versión instalada: v${updater.currentVersion}`}
  maxWidthClass="max-w-lg"
  onclose={() => updater.closeModal()}
>
  {#snippet icon()}
    <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-indigo-400/30 bg-indigo-500/15 text-indigo-200">
      <Sparkles class="w-5 h-5" />
    </div>
  {/snippet}

  <div class="space-y-4">
    {#if updater.updateError && !release && !updater.nativeState.available}
      <div class="flex items-start gap-2.5 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200">
        <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        <span>{updater.updateError}</span>
      </div>
    {:else if updater.nativeState.available || releaseIsNewerAndReady}
      <div class="flex items-center gap-2.5 rounded-xl border border-emerald-500/30 bg-emerald-500/12 p-3 text-xs text-emerald-200">
        <Check class="w-4 h-4 shrink-0 text-emerald-400 stroke-[2.5]" />
        <span>
          Nueva versión disponible: <strong class="font-tech text-white">{displayVersion}</strong>
        </span>
      </div>
    {:else if release && releaseIsNewer && !releaseReady}
      <div class="flex items-start gap-2.5 rounded-xl border border-white/10 bg-white/5 p-3 text-xs text-[#e4e4e7]">
        <Check class="w-4 h-4 shrink-0 text-emerald-400 mt-0.5" />
        <div class="space-y-1">
          <div>Tienes instalada la última versión disponible para este dispositivo.</div>
          <div class="text-[11px] text-[#a1a1aa]">
            La versión <strong class="font-tech text-[#e4e4e7]">{release.tag_name}</strong> aún se está compilando en GitHub Actions; volvé a probar en unos minutos.
          </div>
        </div>
      </div>
    {:else if release}
      <div class="flex items-center gap-2.5 rounded-xl border border-white/10 bg-white/5 p-3 text-xs text-[#e4e4e7]">
        <Check class="w-4 h-4 shrink-0 text-emerald-400" />
        <span>Tienes instalada la última versión disponible (<strong class="font-tech">{release.tag_name}</strong>).</span>
      </div>
    {/if}

    {#if release}
      <div class="studio-elevated px-3.5 py-2.5 space-y-1.5 text-xs">
        <div class="flex items-center justify-between gap-2">
          <span class="text-[#a1a1aa]">Último lanzamiento</span>
          <span class="font-tech font-semibold text-[#f4f4f5]">{release.tag_name}</span>
        </div>
        {#if release.published_at}
          <div class="flex items-center justify-between gap-2">
            <span class="text-[#a1a1aa]">Publicado</span>
            <span class="font-tech text-[#e4e4e7]">{formatReleaseDate(release.published_at)}</span>
          </div>
        {/if}
      </div>
    {/if}

    {#if updater.nativeState.body || release?.body}
      <div class="space-y-1.5">
        <div class="text-xs font-medium text-[#e4e4e7]">Notas de la versión</div>
        <div class="max-h-40 overflow-y-auto rounded-xl border border-white/8 bg-[#0d1018] p-3 font-tech text-[11px] text-[#e4e4e7] whitespace-pre-wrap leading-relaxed select-text">
          {updater.nativeState.body || release?.body}
        </div>
      </div>
    {/if}

    {#if updater.nativeState.error}
      <div class="flex items-start gap-2 rounded-xl border border-rose-500/35 bg-rose-500/10 p-3 text-xs text-rose-200">
        <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        <span>{updater.nativeState.error}</span>
      </div>
    {/if}

    {#if updater.nativeState.downloading || updater.nativeState.installing}
      <div class="space-y-1.5">
        <div class="flex items-center justify-between text-xs text-[#e4e4e7]">
          <span>
            {updater.nativeState.installing ? "Instalando y reiniciando…" : "Descargando actualización…"}
          </span>
          <span class="font-tech">{updater.nativeState.progress}%</span>
        </div>
        <div class="h-1.5 w-full overflow-hidden rounded-full bg-white/8">
          <div
            class="h-full bg-gradient-to-r from-indigo-500 to-violet-500 transition-all duration-200"
            style={`width: ${updater.nativeState.progress}%`}
          ></div>
        </div>
      </div>
    {/if}

    <!-- Action Buttons -->
    <div class="space-y-2 pt-1">
      {#if updater.nativeState.available}
        <button
          type="button"
          onclick={() => updater.installNativeUpdate()}
          disabled={updater.nativeState.downloading || updater.nativeState.installing}
          class="studio-btn-primary w-full flex items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-xs font-semibold cursor-pointer disabled:opacity-50"
        >
          {#if updater.nativeState.downloading || updater.nativeState.installing}
            <Loader2 class="w-4 h-4 animate-spin" />
            <span>Actualizando…</span>
          {:else}
            <Download class="w-4 h-4" />
            <span>Actualizar ahora a v{updater.nativeState.version}</span>
          {/if}
        </button>
      {:else if primaryAsset && (!releaseIsNewer || releaseReady)}
        <button
          type="button"
          onclick={() => openExternal(primaryAsset.url)}
          class="studio-btn-primary w-full flex items-center justify-center gap-2 rounded-xl px-4 py-2.5 text-xs font-semibold cursor-pointer"
        >
          <Download class="w-4 h-4" />
          <span>{primaryAsset.label}</span>
        </button>
        {#if primaryAsset.kind === "apk"}
          <p class="text-[11px] leading-relaxed text-[#a1a1aa] px-1">
            Se descargará el nuevo APK; al abrirlo se instalará sobre esta versión conservando tu configuración.
          </p>
        {/if}
      {/if}

      {#if secondaryAssets.length > 0 || release}
        <div class="grid grid-cols-2 gap-2">
          {#each secondaryAssets as asset (asset.url)}
            <button
              type="button"
              onclick={() => openExternal(asset.url)}
              class="flex items-center justify-center gap-1.5 rounded-xl border border-white/10 bg-white/5 hover:bg-white/12 px-3 py-2 text-xs font-medium text-[#e4e4e7] transition-colors cursor-pointer"
            >
              <Download class="w-3.5 h-3.5" />
              <span class="truncate">{asset.label}</span>
            </button>
          {/each}

          {#if release}
            <button
              type="button"
              onclick={() => openExternal(release.html_url)}
              class={`flex items-center justify-center gap-1.5 rounded-xl border border-white/10 bg-white/5 hover:bg-white/12 px-3 py-2 text-xs font-medium text-[#e4e4e7] transition-colors cursor-pointer ${
                secondaryAssets.length % 2 === 0 ? "col-span-2" : ""
              }`}
            >
              <ExternalLink class="w-3.5 h-3.5" />
              <span>Ver en GitHub</span>
            </button>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  {#snippet footer()}
    <button
      type="button"
      onclick={() => updater.closeModal()}
      class="rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-4 py-2 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer"
    >
      Cerrar
    </button>
  {/snippet}
</Modal>
