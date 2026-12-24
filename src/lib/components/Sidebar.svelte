<script lang="ts">
  import {
    CheckCircle2,
    Compass,
    Download,
    FolderOpen,
    Globe,
    Link2,
    ListChecks,
    Loader2,
    Monitor,
    Radio,
    RefreshCw,
    Search,
    Server,
    SlidersHorizontal,
    Smartphone,
    Sparkles,
    Terminal,
    Wifi
  } from "lucide-svelte";
  import { discover } from "$lib/state/discover.svelte";
  import { downloads } from "$lib/state/downloads.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { updater } from "$lib/state/updater.svelte";

  export type NavTab = "url" | "search" | "queue" | "discover";

  interface Props {
    activeTab: NavTab;
    ontabchange: (tab: NavTab) => void;
    onpickfolder: () => void;
    onopenremote: () => void;
    onopenserver: () => void;
    oncheckupdate: () => void;
  }

  let {
    activeTab,
    ontabchange,
    onpickfolder,
    onopenremote,
    onopenserver,
    oncheckupdate
  }: Props = $props();

  let folderLeaf = $derived.by(() => {
    const raw = settings.downloadDir.trim();
    if (!raw) return "Elegir carpeta";
    const parts = raw.split(/[\\/]/).filter(Boolean);
    return parts[parts.length - 1] ?? raw;
  });

  let envHealthy = $derived(
    Boolean(settings.environment?.ytdlp_found && settings.environment?.ffmpeg_found)
  );
  let ytdlpOk = $derived(Boolean(settings.environment?.ytdlp_found));
  let ffmpegOk = $derived(Boolean(settings.environment?.ffmpeg_found));
  let isMobileOs = $derived(settings.environment?.os === "android");
  let isMacOs = $derived(settings.environment?.os === "macos");
  let shortcutPrefix = $derived(isMacOs ? "⌘" : "Ctrl+");
  let serverActive = $derived(
    Boolean(settings.serverInfo?.running || settings.environment?.server_running)
  );
</script>

<!-- Desktop Rail (>= 860px) -->
<aside
  aria-label="Navegación principal"
  class="hidden min-[860px]:flex w-[264px] shrink-0 flex-col border-r border-white/8 bg-[#0c0f17]/90 px-4 py-5 select-none sticky top-0 h-screen overflow-y-auto"
>
  <!-- Brand -->
  <div class="flex items-center justify-between gap-2 pb-5">
    <div class="flex items-center gap-2.5 min-w-0">
      <div
        class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-indigo-500 to-violet-600 text-white shadow-lg shadow-indigo-950/70"
      >
        <Download class="h-4.5 w-4.5 stroke-[2.4]" />
      </div>
      <div class="min-w-0">
        <div class="text-sm font-semibold tracking-tight text-[#f4f4f5] leading-none">
          SnapStream
        </div>
        <div class="mt-1 flex items-center gap-1.5">
          <span class="font-tech text-[11px] text-[#a1a1aa]">v{updater.currentVersion}</span>
        </div>
      </div>
    </div>

    <button
      type="button"
      onclick={oncheckupdate}
      disabled={updater.isChecking}
      aria-label="Comprobar actualizaciones"
      title={updater.hasUpdate ? "Nueva actualización disponible" : "Buscar actualizaciones"}
      class={`flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium transition-colors cursor-pointer shrink-0 ${
        updater.hasUpdate
          ? "border-indigo-400/50 bg-indigo-500/20 text-indigo-200 hover:bg-indigo-500/30"
          : "border-white/10 bg-white/4 text-[#a1a1aa] hover:bg-white/8 hover:text-white"
      }`}
    >
      {#if updater.isChecking}
        <Loader2 class="w-3.5 h-3.5 animate-spin" />
      {:else if updater.hasUpdate}
        <Sparkles class="w-3.5 h-3.5" />
        <span>Nueva</span>
      {:else}
        <RefreshCw class="w-3.5 h-3.5" />
      {/if}
    </button>
  </div>

  <!-- Navigation Tabs -->
  <nav class="space-y-1">
    <div class="px-2 pb-1.5 text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">
      Estudio
    </div>

    <button
      type="button"
      onclick={() => ontabchange("url")}
      aria-current={activeTab === "url" ? "page" : undefined}
      class={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 text-xs font-medium transition-all cursor-pointer ${
        activeTab === "url"
          ? "bg-indigo-500/16 text-white border border-indigo-400/30 shadow-sm"
          : "text-[#a1a1aa] border border-transparent hover:bg-white/5 hover:text-[#f4f4f5]"
      }`}
    >
      <span class="flex items-center gap-2.5 min-w-0">
        <Link2 class={`w-4 h-4 shrink-0 ${activeTab === "url" ? "text-indigo-300" : ""}`} />
        <span class="truncate">Descargar URL</span>
      </span>
      <kbd class="font-tech text-[11px] text-[#94a3b8] opacity-75">{shortcutPrefix}1</kbd>
    </button>

    <button
      type="button"
      onclick={() => ontabchange("search")}
      aria-current={activeTab === "search" ? "page" : undefined}
      class={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 text-xs font-medium transition-all cursor-pointer ${
        activeTab === "search"
          ? "bg-indigo-500/16 text-white border border-indigo-400/30 shadow-sm"
          : "text-[#a1a1aa] border border-transparent hover:bg-white/5 hover:text-[#f4f4f5]"
      }`}
    >
      <span class="flex items-center gap-2.5 min-w-0">
        <Search class={`w-4 h-4 shrink-0 ${activeTab === "search" ? "text-indigo-300" : ""}`} />
        <span class="truncate">Buscar Música</span>
      </span>
      <kbd class="font-tech text-[11px] text-[#94a3b8] opacity-75">{shortcutPrefix}2</kbd>
    </button>

    <button
      type="button"
      onclick={() => ontabchange("queue")}
      aria-current={activeTab === "queue" ? "page" : undefined}
      class={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 text-xs font-medium transition-all cursor-pointer ${
        activeTab === "queue"
          ? "bg-indigo-500/16 text-white border border-indigo-400/30 shadow-sm"
          : "text-[#a1a1aa] border border-transparent hover:bg-white/5 hover:text-[#f4f4f5]"
      }`}
    >
      <span class="flex items-center gap-2.5 min-w-0">
        <ListChecks class={`w-4 h-4 shrink-0 ${activeTab === "queue" ? "text-indigo-300" : ""}`} />
        <span class="truncate">Cola</span>
      </span>
      <span class="flex items-center gap-1.5">
        {#if downloads.activeCount > 0}
          <span class="rounded-full bg-indigo-500 px-1.5 py-0.5 font-tech text-[11px] font-semibold leading-none text-white">
            {downloads.activeCount}
          </span>
        {/if}
        {#if downloads.pendingSyncCount > 0}
          <span
            class="rounded-full bg-amber-500/85 px-1.5 py-0.5 font-tech text-[11px] font-semibold leading-none text-[#1b1202]"
            title="Descargas esperando red"
          >
            {downloads.pendingSyncCount}
          </span>
        {/if}
        {#if downloads.activeCount === 0 && downloads.pendingSyncCount === 0}
          {#if downloads.items.length > 0}
            <span class="font-tech text-[11px] text-[#a1a1aa]">{downloads.items.length}</span>
          {:else}
            <kbd class="font-tech text-[11px] text-[#94a3b8] opacity-75">{shortcutPrefix}3</kbd>
          {/if}
        {/if}
      </span>
    </button>

    <button
      type="button"
      onclick={() => ontabchange("discover")}
      aria-current={activeTab === "discover" ? "page" : undefined}
      class={`flex w-full items-center justify-between gap-2.5 rounded-xl px-3 py-2.5 text-xs font-medium transition-all cursor-pointer ${
        activeTab === "discover"
          ? "bg-indigo-500/16 text-white border border-indigo-400/30 shadow-sm"
          : "text-[#a1a1aa] border border-transparent hover:bg-white/5 hover:text-[#f4f4f5]"
      }`}
    >
      <span class="flex items-center gap-2.5 min-w-0">
        <Compass class={`w-4 h-4 shrink-0 ${activeTab === "discover" ? "text-indigo-300" : ""}`} />
        <span class="truncate">Descubrir</span>
      </span>
      <span class="flex items-center gap-1.5">
        {#if discover.newRadarCount > 0}
          <span
            class="rounded-full bg-indigo-500/90 px-1.5 py-0.5 font-tech text-[11px] font-semibold leading-none text-white"
            title={`${discover.newRadarCount} lanzamientos nuevos en tu Radar`}
          >
            {discover.newRadarCount}
          </span>
        {:else}
          <kbd class="font-tech text-[11px] text-[#94a3b8] opacity-75">{shortcutPrefix}4</kbd>
        {/if}
      </span>
    </button>
  </nav>

  <!-- Destination Target Switcher -->
  <div class="mt-6 space-y-2 border-t border-white/8 pt-5">
    <div class="flex items-center justify-between px-1">
      <span class="text-[11px] font-medium uppercase tracking-wider text-[#94a3b8]">Destino</span>
      <button
        type="button"
        onclick={onopenremote}
        aria-label="Configurar destino remoto"
        class="rounded-md p-1 text-[#a1a1aa] hover:bg-white/8 hover:text-white transition-colors cursor-pointer"
        title="Configurar PC remota"
      >
        <SlidersHorizontal class="w-3.5 h-3.5" />
      </button>
    </div>

    <div class="grid grid-cols-2 gap-1 rounded-xl border border-white/8 bg-[#090b11] p-1">
      <button
        type="button"
        onclick={() => settings.setTarget("local")}
        class={`flex items-center justify-center gap-1.5 rounded-lg px-2 py-2 text-xs font-medium transition-colors cursor-pointer ${
          settings.downloadTarget === "local"
            ? "bg-[#171b28] text-white border border-white/10"
            : "text-[#a1a1aa] hover:text-white border border-transparent"
        }`}
      >
        {#if isMobileOs}
          <Smartphone class="w-3.5 h-3.5 shrink-0" />
        {:else}
          <FolderOpen class="w-3.5 h-3.5 shrink-0" />
        {/if}
        <span>Local</span>
      </button>
      <button
        type="button"
        onclick={() => {
          const needsCfg = settings.setTarget("remote");
          if (needsCfg) onopenremote();
        }}
        class={`flex items-center justify-center gap-1.5 rounded-lg px-2 py-2 text-xs font-medium transition-colors cursor-pointer ${
          settings.downloadTarget === "remote"
            ? "bg-[#171b28] text-white border border-white/10"
            : "text-[#a1a1aa] hover:text-white border border-transparent"
        }`}
      >
        <Monitor class="w-3.5 h-3.5 shrink-0" />
        <span>Remoto</span>
        <span
          class={`w-1.5 h-1.5 rounded-full shrink-0 ${
            settings.remoteConnected === true
              ? "bg-emerald-400"
              : settings.remoteConnected === false
                ? "bg-rose-400"
                : "bg-slate-500"
          }`}
        ></span>
      </button>
    </div>

    {#if settings.downloadTarget === "remote"}
      <button
        type="button"
        onclick={onopenremote}
        class="flex w-full items-center justify-between gap-2 rounded-xl border border-white/8 bg-[#11141e] px-3 py-2 text-left hover:border-white/16 transition-colors cursor-pointer"
      >
        <div class="min-w-0">
          <div class="flex flex-wrap items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
            {#if settings.activeRouteKind === "public" || settings.remoteNetworkPreset === "public"}
              <Globe class="w-3 h-3 shrink-0 text-indigo-300" />
            {:else if settings.activeRouteKind === "tailscale" || settings.remoteNetworkPreset === "tailscale"}
              <Radio class="w-3 h-3 shrink-0 text-cyan-400" />
            {:else}
              <Wifi class="w-3 h-3 shrink-0 text-emerald-400" />
            {/if}
            <span>{settings.activePresetLabel}</span>
            {#if settings.activeRouteBadgeLabel}
              <span
                class={`rounded px-1.5 py-0.5 font-tech text-[10px] font-semibold uppercase leading-none ${
                  settings.activeRouteBadgeLabel === "HTTPS"
                    ? "bg-indigo-500/20 text-indigo-200 border border-indigo-400/30"
                    : settings.activeRouteBadgeLabel === "Tailscale"
                      ? "bg-cyan-500/20 text-cyan-200 border border-cyan-400/30"
                      : "bg-emerald-500/20 text-emerald-200 border border-emerald-400/30"
                }`}
              >
                {settings.activeRouteBadgeLabel}
              </span>
            {/if}
          </div>
          <div class="font-tech text-[11px] text-[#a1a1aa] truncate mt-0.5">
            {settings.remotePcIp || "Sin configurar"}
          </div>
        </div>
        <span class="text-[11px] text-indigo-300 shrink-0">Editar</span>
      </button>
    {:else}
      <button
        type="button"
        onclick={onpickfolder}
        title={settings.downloadDir || "Seleccionar carpeta de descargas"}
        class="flex w-full items-center justify-between gap-2 rounded-xl border border-white/8 bg-[#11141e] px-3 py-2 text-left hover:border-white/16 transition-colors cursor-pointer"
      >
        <div class="flex items-center gap-2 min-w-0">
          <FolderOpen class="w-3.5 h-3.5 shrink-0 text-indigo-300" />
          <span class="font-tech text-[11px] text-[#e4e4e7] truncate">{folderLeaf}</span>
        </div>
        <span class="text-[11px] text-[#a1a1aa] shrink-0">Cambiar</span>
      </button>
    {/if}
  </div>

  <div class="flex-1"></div>

  <!-- Footer Status Pills -->
  <div class="mt-5 space-y-2 border-t border-white/8 pt-4">
    {#if !isMobileOs}
      <button
        type="button"
        onclick={onopenserver}
        class={`flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2 text-left transition-colors cursor-pointer ${
          serverActive
            ? "border-emerald-500/25 bg-emerald-500/8 hover:bg-emerald-500/14"
            : "border-rose-500/25 bg-rose-500/8 hover:bg-rose-500/14"
        }`}
      >
        <span class="flex items-center gap-2 min-w-0">
          <Server
            class={`w-3.5 h-3.5 shrink-0 ${serverActive ? "text-emerald-400" : "text-rose-400"}`}
          />
          <span class="min-w-0">
            <span
              class={`block text-[11px] font-medium leading-tight ${
                serverActive ? "text-emerald-200" : "text-rose-200"
              }`}
            >
              {serverActive ? "Servidor LAN" : "Servidor detenido"}
            </span>
            <span class="block font-tech text-[11px] text-[#a1a1aa] truncate">
              {#if serverActive}
                {settings.serverInfo?.ip ?? "activo"}:{settings.serverInfo?.port ?? settings.environment?.server_port ?? ""}
              {:else}
                Abrir configuración
              {/if}
            </span>
          </span>
        </span>
        <span
          class={`h-2 w-2 rounded-full shrink-0 ${
            serverActive ? "bg-emerald-400 animate-pulse" : "bg-rose-400"
          }`}
        ></span>
      </button>
    {/if}

    {#if settings.environment}
      <div class="rounded-xl border border-white/8 bg-[#11141e] p-2.5 space-y-2">
        <div class="flex items-center justify-between gap-2">
          <span class="flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
            <Terminal class={`w-3.5 h-3.5 ${envHealthy ? "text-emerald-400" : "text-amber-400"}`} />
            <span>Motor</span>
          </span>
          <div class="flex items-center gap-1.5 font-tech text-[11px]">
            <span
              class={`rounded px-1.5 py-0.5 ${ytdlpOk ? "bg-emerald-500/15 text-emerald-300" : "bg-rose-500/15 text-rose-300"}`}
              title={settings.environment.ytdlp_version ?? (ytdlpOk ? "yt-dlp disponible" : "yt-dlp no encontrado")}
            >
              yt-dlp
            </span>
            <span
              class={`rounded px-1.5 py-0.5 ${ffmpegOk ? "bg-emerald-500/15 text-emerald-300" : "bg-amber-500/15 text-amber-300"}`}
              title={ffmpegOk ? "ffmpeg disponible" : "ffmpeg no encontrado"}
            >
              ffmpeg
            </span>
          </div>
        </div>

        <button
          type="button"
          onclick={() => settings.runYtdlpUpdate()}
          disabled={settings.isUpdatingYtdlp}
          class="flex w-full items-center justify-center gap-1.5 rounded-lg border border-white/10 bg-white/4 px-2.5 py-1.5 text-[11px] font-medium text-[#e4e4e7] hover:bg-white/10 transition-colors cursor-pointer disabled:opacity-50"
        >
          {#if settings.isUpdatingYtdlp}
            <Loader2 class="w-3 h-3 animate-spin" />
            <span>Actualizando yt-dlp…</span>
          {:else if envHealthy}
            <CheckCircle2 class="w-3 h-3 text-emerald-400" />
            <span>Actualizar yt-dlp</span>
          {:else}
            <Download class="w-3 h-3 text-amber-400" />
            <span>{ytdlpOk ? "Actualizar yt-dlp" : "Instalar yt-dlp"}</span>
          {/if}
        </button>

        {#if !isMobileOs && !ffmpegOk}
          <button
            type="button"
            onclick={() => settings.runFfmpegInstall()}
            disabled={settings.isInstallingFfmpeg}
            class="flex w-full items-center justify-center gap-1.5 rounded-lg border border-amber-500/35 bg-amber-500/12 px-2.5 py-1.5 text-[11px] font-medium text-amber-200 hover:bg-amber-500/20 transition-colors cursor-pointer disabled:opacity-50"
          >
            {#if settings.isInstallingFfmpeg}
              <Loader2 class="w-3 h-3 animate-spin" />
              <span>Instalando FFmpeg…</span>
            {:else}
              <Download class="w-3 h-3 text-amber-300" />
              <span>Instalar FFmpeg</span>
            {/if}
          </button>
        {/if}
      </div>
    {/if}
  </div>
</aside>

<!-- Mobile/Compact Header + Tab Bar (< 860px) -->
<header
  class="min-[860px]:hidden sticky top-0 z-30 border-b border-white/8 bg-[#0c0f17]/95 backdrop-blur-md px-3.5 py-3 space-y-2.5"
>
  <div class="flex items-center justify-between gap-2">
    <div class="flex items-center gap-2 min-w-0">
      <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-gradient-to-br from-indigo-500 to-violet-600 text-white">
        <Download class="h-4 w-4 stroke-[2.4]" />
      </div>
      <div class="flex items-center gap-2 min-w-0">
        <span class="text-sm font-semibold text-[#f4f4f5] truncate">SnapStream</span>
        <span class="font-tech text-[11px] text-[#a1a1aa] rounded bg-white/6 px-1.5 py-0.5">
          v{updater.currentVersion}
        </span>
      </div>
    </div>

    <div class="flex items-center gap-1.5 shrink-0">
      {#if !isMobileOs}
        <button
          type="button"
          onclick={onopenserver}
          aria-label={serverActive ? "Información del servidor LAN" : "Servidor detenido · Abrir configuración"}
          title={serverActive ? "Servidor LAN activo" : "Servidor detenido"}
          class={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs cursor-pointer ${
            serverActive
              ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-200"
              : "border-rose-500/30 bg-rose-500/10 text-rose-200"
          }`}
        >
          <span
            class={`h-1.5 w-1.5 rounded-full ${
              serverActive ? "bg-emerald-400 animate-pulse" : "bg-rose-400"
            }`}
          ></span>
          <Server class="w-3.5 h-3.5" />
        </button>
      {/if}

      <button
        type="button"
        onclick={onopenremote}
        aria-label="Configurar destino de descarga"
        class={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs cursor-pointer ${
          settings.downloadTarget === "remote"
            ? "border-indigo-400/40 bg-indigo-500/15 text-indigo-100"
            : "border-white/10 bg-white/4 text-[#e4e4e7]"
        }`}
      >
        {#if settings.downloadTarget === "remote"}
          <Monitor class="w-3.5 h-3.5" />
          {#if settings.activeRouteBadgeLabel}
            <span class="font-tech text-[10px] font-semibold uppercase">
              {settings.activeRouteBadgeLabel === "Tailscale" ? "TS" : settings.activeRouteBadgeLabel}
            </span>
          {/if}
          <span class={`h-1.5 w-1.5 rounded-full ${settings.remoteConnected ? "bg-emerald-400" : "bg-rose-400"}`}></span>
        {:else}
          <FolderOpen class="w-3.5 h-3.5" />
        {/if}
      </button>

      <button
        type="button"
        onclick={oncheckupdate}
        disabled={updater.isChecking}
        aria-label="Comprobar actualizaciones"
        class={`rounded-lg border p-1.5 cursor-pointer ${
          updater.hasUpdate
            ? "border-indigo-400/50 bg-indigo-500/20 text-indigo-200"
            : "border-white/10 bg-white/4 text-[#a1a1aa]"
        }`}
      >
        {#if updater.isChecking}
          <Loader2 class="w-3.5 h-3.5 animate-spin" />
        {:else if updater.hasUpdate}
          <Sparkles class="w-3.5 h-3.5" />
        {:else}
          <RefreshCw class="w-3.5 h-3.5" />
        {/if}
      </button>
    </div>
  </div>

  <nav
    aria-label="Secciones"
    class="grid grid-cols-4 gap-1 rounded-xl border border-white/8 bg-[#090b11] p-1"
  >
    <button
      type="button"
      onclick={() => ontabchange("url")}
      class={`flex items-center justify-center gap-1 rounded-lg py-2 px-1 text-[11px] font-medium cursor-pointer transition-colors ${
        activeTab === "url" ? "bg-[#171b28] text-white border border-white/10" : "text-[#a1a1aa]"
      }`}
    >
      <Link2 class="w-3.5 h-3.5 shrink-0" />
      <span class="truncate">URL</span>
    </button>
    <button
      type="button"
      onclick={() => ontabchange("search")}
      class={`flex items-center justify-center gap-1 rounded-lg py-2 px-1 text-[11px] font-medium cursor-pointer transition-colors ${
        activeTab === "search" ? "bg-[#171b28] text-white border border-white/10" : "text-[#a1a1aa]"
      }`}
    >
      <Search class="w-3.5 h-3.5 shrink-0" />
      <span class="truncate">Buscar</span>
    </button>
    <button
      type="button"
      onclick={() => ontabchange("queue")}
      class={`flex items-center justify-center gap-1 rounded-lg py-2 px-1 text-[11px] font-medium cursor-pointer transition-colors ${
        activeTab === "queue" ? "bg-[#171b28] text-white border border-white/10" : "text-[#a1a1aa]"
      }`}
    >
      <ListChecks class="w-3.5 h-3.5 shrink-0" />
      <span class="truncate">Cola</span>
      {#if downloads.activeCount > 0}
        <span class="rounded-full bg-indigo-500 px-1.5 py-0.5 font-tech text-[10px] leading-none text-white shrink-0">
          {downloads.activeCount}
        </span>
      {/if}
      {#if downloads.pendingSyncCount > 0}
        <span class="rounded-full bg-amber-500/85 px-1.5 py-0.5 font-tech text-[10px] font-semibold leading-none text-[#1b1202] shrink-0">
          {downloads.pendingSyncCount}
        </span>
      {/if}
    </button>
    <button
      type="button"
      onclick={() => ontabchange("discover")}
      class={`flex items-center justify-center gap-1 rounded-lg py-2 px-1 text-[11px] font-medium cursor-pointer transition-colors ${
        activeTab === "discover" ? "bg-[#171b28] text-white border border-white/10" : "text-[#a1a1aa]"
      }`}
    >
      <Compass class="w-3.5 h-3.5 shrink-0" />
      <span class="truncate">Descubrir</span>
      {#if discover.newRadarCount > 0}
        <span class="rounded-full bg-indigo-500/90 px-1.5 py-0.5 font-tech text-[10px] font-semibold leading-none text-white shrink-0">
          {discover.newRadarCount}
        </span>
      {/if}
    </button>
  </nav>
</header>
