<script lang="ts">
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { renderSVG } from "uqr";
  import {
    Bell,
    Check,
    Cookie,
    Copy,
    Disc3,
    Eye,
    EyeOff,
    FileText,
    FolderOpen,
    FolderTree,
    Gauge,
    Globe,
    Layers,
    Link2,
    Loader2,
    Power,
    QrCode,
    RefreshCw,
    Save,
    Server,
    ShieldCheck,
    Sparkles,
    Volume2
  } from "lucide-svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import { copyToClipboard } from "$lib/utils/clipboard";
  import { buildPairingUri } from "$lib/utils/pairing";
  import Modal from "../ui/Modal.svelte";
  import LibraryCleanerModal from "./LibraryCleanerModal.svelte";

  interface Props {
    open: boolean;
    onclose: () => void;
  }

  let { open, onclose }: Props = $props();

  let copiedKey = $state<string | null>(null);
  let showToken = $state(false);
  let showQr = $state(false);
  let confirmRotate = $state(false);

  // Isolated draft state for server & Navidrome config
  let draftRemoteDir = $state("");
  let draftRemoteVideoDir = $state("");
  let draftPublicUrl = $state("");
  let draftNavidromeUrl = $state("");
  let draftNavidromeUser = $state("");
  let draftNavidromePassword = $state("");
  let draftSponsorblock = $state(false);
  let draftFetchLyrics = $state(true);
  let draftDesktopNotifications = $state(true);
  let draftMaxConcurrent = $state(3);
  let draftRateLimit = $state("");
  let draftOrganizeByArtistAlbum = $state(false);
  let draftApplyReplaygain = $state(false);
  let draftCookiesBrowser = $state("auto");
  let showCleanerModal = $state(false);
  let showNavPassword = $state(false);
  let seededForOpen = false;

  const RATE_LIMIT_RE = /^[0-9]{1,5}[KMGkmg]?$/;
  const COOKIES_BROWSER_OPTIONS = [
    { value: "auto", label: "Automático (solo playlists privadas)" },
    { value: "none", label: "Desactivado" },
    { value: "brave", label: "Brave" },
    { value: "chrome", label: "Google Chrome" },
    { value: "firefox", label: "Firefox" },
    { value: "chromium", label: "Chromium" },
    { value: "edge", label: "Microsoft Edge" },
    { value: "vivaldi", label: "Vivaldi" },
    { value: "opera", label: "Opera" }
  ] as const;
  const ALLOWED_COOKIES_BROWSERS: ReadonlySet<string> = new Set(
    COOKIES_BROWSER_OPTIONS.map((opt) => opt.value)
  );

  function syncDraftFromConfig() {
    const cfg = settings.serverConfig;
    draftRemoteDir = cfg?.remote_download_dir ?? settings.serverInfo?.default_remote_dir ?? "";
    draftRemoteVideoDir = cfg?.remote_video_dir ?? "";
    draftPublicUrl = cfg?.public_url ?? "";
    draftNavidromeUrl = cfg?.navidrome_url ?? "";
    draftNavidromeUser = cfg?.navidrome_user ?? "";
    draftNavidromePassword = "";
    draftSponsorblock = Boolean(cfg?.sponsorblock_enabled);
    draftFetchLyrics = cfg?.fetch_lyrics ?? true;
    draftDesktopNotifications = cfg?.desktop_notifications ?? true;
    draftMaxConcurrent = Math.min(5, Math.max(1, cfg?.max_concurrent_downloads ?? 3));
    draftRateLimit = cfg?.rate_limit ?? "";
    draftOrganizeByArtistAlbum = Boolean(cfg?.organize_by_artist_album);
    draftApplyReplaygain = Boolean(cfg?.apply_replaygain);
    const rawCookiesBrowser = (cfg?.cookies_browser ?? "").trim().toLowerCase();
    draftCookiesBrowser =
      rawCookiesBrowser && ALLOWED_COOKIES_BROWSERS.has(rawCookiesBrowser)
        ? rawCookiesBrowser
        : "auto";
  }

  $effect(() => {
    if (open) {
      if (!seededForOpen) {
        seededForOpen = true;
        showNavPassword = false;
        showQr = false;
        confirmRotate = false;
        syncDraftFromConfig();
        void Promise.allSettled([
          settings.refreshServerInfo(),
          settings.refreshServerConfig(),
          settings.refreshAutostart()
        ]).then(() => {
          if (open) {
            syncDraftFromConfig();
          }
        });
      }
    } else {
      seededForOpen = false;
    }
  });

  async function copyValue(key: string, value: string, label: string) {
    const ok = await copyToClipboard(value);
    if (ok) {
      copiedKey = key;
      toast.success(`${label} copiado al portapapeles`);
      setTimeout(() => {
        if (copiedKey === key) copiedKey = null;
      }, 2000);
    } else {
      toast.warning("No se pudo copiar al portapapeles");
    }
  }

  async function handleRegenerate() {
    await settings.rotateServerToken();
    confirmRotate = false;
  }

  async function pickRemoteFolder() {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: "Seleccionar carpeta remota de audio"
      });
      if (typeof selected === "string" && selected.trim()) {
        draftRemoteDir = selected.trim();
      }
    } catch {
      toast.warning("No se pudo abrir el selector de carpetas");
    }
  }

  async function pickRemoteVideoFolder() {
    try {
      const selected = await openDialog({
        directory: true,
        multiple: false,
        title: "Seleccionar carpeta remota de video/imagen"
      });
      if (typeof selected === "string" && selected.trim()) {
        draftRemoteVideoDir = selected.trim();
      }
    } catch {
      toast.warning("No se pudo abrir el selector de carpetas");
    }
  }

  async function handleSaveServerConfig() {
    const trimmedRateLimit = draftRateLimit.trim();
    if (trimmedRateLimit && !RATE_LIMIT_RE.test(trimmedRateLimit)) {
      toast.warning("Límite de velocidad inválido. Usa un formato como 5M o 500K.");
      return;
    }

    const ok = await settings.saveServerConfig({
      remoteDownloadDir: draftRemoteDir.trim(),
      remoteVideoDir: draftRemoteVideoDir.trim(),
      publicUrl: draftPublicUrl.trim(),
      navidromeUrl: draftNavidromeUrl.trim(),
      navidromeUser: draftNavidromeUser.trim(),
      navidromePassword: draftNavidromePassword.length > 0 ? draftNavidromePassword : null,
      sponsorblockEnabled: draftSponsorblock,
      fetchLyrics: draftFetchLyrics,
      desktopNotifications: draftDesktopNotifications,
      maxConcurrentDownloads: Math.min(5, Math.max(1, Math.round(draftMaxConcurrent))),
      rateLimit: trimmedRateLimit,
      organizeByArtistAlbum: draftOrganizeByArtistAlbum,
      applyReplaygain: draftApplyReplaygain,
      cookiesBrowser: draftCookiesBrowser
    });
    if (ok) {
      syncDraftFromConfig();
    }
  }

  let interfaces = $derived(settings.serverInfo?.ips ?? []);
  let serverRunning = $derived(Boolean(settings.serverInfo?.running));
  let isDesktop = $derived(settings.environment?.os !== "android");
  let hasSavedNavPassword = $derived(Boolean(settings.serverConfig?.has_navidrome_password));
  let navidromeConfigured = $derived(Boolean(settings.serverConfig?.navidrome_configured));

  let primaryLanIp = $derived.by(() => {
    const lanIface = interfaces.find((iface) => iface.kind === "lan");
    if (lanIface?.ip) return lanIface.ip;
    const fallback = settings.serverInfo?.ip ?? "";
    const tsIface = interfaces.find((iface) => iface.kind === "tailscale");
    if (fallback && fallback !== tsIface?.ip) return fallback;
    return "";
  });

  let primaryTailscaleIp = $derived(
    interfaces.find((iface) => iface.kind === "tailscale")?.ip ?? ""
  );

  let pairingUri = $derived.by(() => {
    const token = settings.serverInfo?.token ?? "";
    if (!token) return "";
    return buildPairingUri({
      lan: primaryLanIp,
      pub: draftPublicUrl.trim() || settings.serverConfig?.public_url || "",
      ts: primaryTailscaleIp,
      token
    });
  });

  let qrSvg = $derived.by(() => {
    if (!showQr || !pairingUri) return "";
    return renderSVG(pairingUri, {
      ecc: "M",
      border: 2,
      pixelSize: 6,
      whiteColor: "#ffffff",
      blackColor: "#090b11"
    });
  });
</script>

<Modal
  {open}
  title="Servidor LAN y Tailscale"
  subtitle="Recibe descargas remotas desde otros dispositivos autenticados con tu token."
  maxWidthClass="max-w-lg"
  {onclose}
>
  {#snippet icon()}
    <div
      class={`flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border ${
        serverRunning
          ? "border-emerald-500/30 bg-emerald-500/12 text-emerald-300"
          : "border-rose-500/30 bg-rose-500/12 text-rose-300"
      }`}
    >
      <Server class="w-5 h-5" />
    </div>
  {/snippet}

  {#if settings.serverInfo}
    <div class="space-y-4">
      <!-- Status Row -->
      <div class="grid grid-cols-2 gap-2.5">
        <div class="studio-elevated px-3.5 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Estado</div>
          <div
            class={`mt-1 flex items-center gap-1.5 text-xs font-semibold ${
              serverRunning ? "text-emerald-300" : "text-rose-300"
            }`}
          >
            <span
              class={`h-2 w-2 rounded-full ${
                serverRunning ? "bg-emerald-400 animate-pulse" : "bg-rose-400"
              }`}
            ></span>
            <span>{serverRunning ? "Escuchando" : "Detenido"}</span>
          </div>
        </div>
        <div class="studio-elevated px-3.5 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Puerto</div>
          <div class="mt-1 font-tech text-xs font-semibold text-[#f4f4f5]">
            {settings.serverInfo.port}
          </div>
        </div>
      </div>

      <!-- Quick Pairing (QR + Single URI) -->
      {#if pairingUri}
        <div class="space-y-2.5 rounded-xl border border-indigo-400/25 bg-[#0d1018]/95 p-3.5">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="min-w-0">
              <div class="inline-flex items-center gap-1.5 text-xs font-semibold text-[#f4f4f5]">
                <QrCode class="w-4 h-4 text-indigo-300" />
                <span>Emparejamiento rápido</span>
              </div>
              <p class="text-[11px] text-[#a1a1aa] mt-0.5">
                Incluye LAN{draftPublicUrl.trim() || settings.serverConfig?.public_url ? ", HTTPS" : ""}{primaryTailscaleIp ? ", Tailscale" : ""} y tu token en un solo enlace.
              </p>
            </div>
            <div class="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onclick={() => (showQr = !showQr)}
                class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/6 hover:bg-white/12 px-2.5 py-1.5 text-[11px] font-medium text-[#f4f4f5] transition-colors cursor-pointer"
              >
                {#if showQr}
                  <EyeOff class="w-3.5 h-3.5" />
                  <span>Ocultar QR</span>
                {:else}
                  <QrCode class="w-3.5 h-3.5 text-indigo-300" />
                  <span>Mostrar QR</span>
                {/if}
              </button>
              <button
                type="button"
                onclick={() => copyValue("pairing", pairingUri, "Enlace de emparejamiento")}
                class="inline-flex items-center gap-1 rounded-lg border border-indigo-400/40 bg-indigo-500/20 hover:bg-indigo-500/30 px-2.5 py-1.5 text-[11px] font-semibold text-indigo-100 transition-colors cursor-pointer"
              >
                {#if copiedKey === "pairing"}
                  <Check class="w-3.5 h-3.5 text-emerald-300" />
                  <span>Copiado</span>
                {:else}
                  <Link2 class="w-3.5 h-3.5" />
                  <span>Copiar enlace de emparejamiento</span>
                {/if}
              </button>
            </div>
          </div>

          {#if showQr && qrSvg}
            <div class="flex flex-col items-center gap-2 rounded-xl border border-white/10 bg-[#090b11] p-3.5">
              <div
                class="rounded-xl bg-white p-2 shadow-lg [&>svg]:block [&>svg]:h-44 [&>svg]:w-44"
                aria-label="Código QR de emparejamiento de SnapStream"
              >
                {@html qrSvg}
              </div>
              <span class="text-[11px] text-amber-200/90 text-center">
                Este QR contiene tu token de acceso. Escanea o copia el enlace en tu móvil.
              </span>
            </div>
          {/if}
        </div>
      {/if}

      <!-- Interfaces -->
      <div class="space-y-2">
        <div class="text-xs font-medium text-[#e4e4e7]">Direcciones disponibles</div>
        {#if interfaces.length > 0}
          <div class="space-y-1.5">
            {#each interfaces as iface (`${iface.name}_${iface.ip}`)}
              {@const addr = `${iface.ip}`}
              <div class="flex items-center justify-between gap-2 rounded-xl border border-white/8 bg-[#0d1018] px-3 py-2">
                <div class="flex items-center gap-2 min-w-0">
                  <span
                    class={`rounded px-1.5 py-0.5 text-[11px] font-medium uppercase shrink-0 ${
                      iface.kind === "tailscale"
                        ? "bg-cyan-500/15 text-cyan-300"
                        : iface.kind === "lan"
                          ? "bg-emerald-500/15 text-emerald-300"
                          : "bg-white/8 text-[#a1a1aa]"
                    }`}
                  >
                    {iface.kind === "tailscale" ? "Tailscale" : iface.kind === "lan" ? "LAN" : "Red"}
                  </span>
                  <span class="font-tech text-xs text-[#f4f4f5] truncate">{addr}</span>
                  <span class="text-[11px] text-[#a1a1aa] truncate hidden sm:inline">{iface.name}</span>
                </div>
                <button
                  type="button"
                  onclick={() => copyValue(addr, addr, "IP")}
                  class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 hover:bg-white/12 px-2 py-1 text-[11px] font-medium text-[#f4f4f5] transition-colors cursor-pointer shrink-0"
                >
                  {#if copiedKey === addr}
                    <Check class="w-3 h-3 text-emerald-400" />
                    <span>Copiada</span>
                  {:else}
                    <Copy class="w-3 h-3" />
                    <span>Copiar</span>
                  {/if}
                </button>
              </div>
            {/each}
          </div>
        {:else}
          <div class="flex items-center justify-between gap-2 rounded-xl border border-white/8 bg-[#0d1018] px-3 py-2">
            <span class="font-tech text-xs text-[#f4f4f5]">{settings.serverInfo.ip}</span>
            <button
              type="button"
              onclick={() => copyValue("primary", settings.serverInfo?.ip ?? "", "IP")}
              class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 hover:bg-white/12 px-2 py-1 text-[11px] text-[#f4f4f5] cursor-pointer"
            >
              <Copy class="w-3 h-3" />
              <span>Copiar</span>
            </button>
          </div>
        {/if}
      </div>

      <!-- Bearer Token -->
      <div class="space-y-2 rounded-xl border border-indigo-400/20 bg-indigo-500/6 p-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="inline-flex items-center gap-1.5 text-xs font-medium text-indigo-200">
            <ShieldCheck class="w-4 h-4" />
            <span>Token de acceso (Bearer)</span>
          </span>
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              onclick={() => (showToken = !showToken)}
              aria-label={showToken ? "Ocultar token" : "Mostrar token"}
              class="rounded-lg p-1 text-[#a1a1aa] hover:bg-white/10 hover:text-white cursor-pointer"
            >
              {#if showToken}
                <EyeOff class="w-3.5 h-3.5" />
              {:else}
                <Eye class="w-3.5 h-3.5" />
              {/if}
            </button>
            <button
              type="button"
              onclick={() => copyValue("token", settings.serverInfo?.token ?? "", "Token")}
              class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/8 hover:bg-white/14 px-2 py-1 text-[11px] font-medium text-white cursor-pointer"
            >
              {#if copiedKey === "token"}
                <Check class="w-3 h-3 text-emerald-400" />
                <span>Copiado</span>
              {:else}
                <Copy class="w-3 h-3" />
                <span>Copiar</span>
              {/if}
            </button>
          </div>
        </div>

        <div class="rounded-lg border border-white/10 bg-[#090b11] px-3 py-2 font-tech text-xs text-[#f4f4f5] break-all select-text">
          {#if showToken}
            {settings.serverInfo.token}
          {:else}
            {"•".repeat(Math.min(32, Math.max(12, settings.serverInfo.token.length)))}
          {/if}
        </div>

        <div class="flex items-center justify-between gap-2 pt-0.5">
          {#if confirmRotate}
            <span class="text-[11px] text-amber-200">
              Los clientes anteriores deberán actualizar su token.
            </span>
            <div class="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onclick={() => (confirmRotate = false)}
                class="rounded-lg px-2 py-1 text-[11px] text-[#a1a1aa] hover:text-white cursor-pointer"
              >
                Cancelar
              </button>
              <button
                type="button"
                onclick={handleRegenerate}
                disabled={settings.isRegeneratingToken}
                class="inline-flex items-center gap-1 rounded-lg border border-amber-500/40 bg-amber-500/20 px-2.5 py-1 text-[11px] font-semibold text-amber-100 cursor-pointer disabled:opacity-50"
              >
                {#if settings.isRegeneratingToken}
                  <Loader2 class="w-3 h-3 animate-spin" />
                {/if}
                <span>Confirmar</span>
              </button>
            </div>
          {:else}
            <span class="text-[11px] text-[#a1a1aa]">
              Requerido en cada petición remota.
            </span>
            <button
              type="button"
              onclick={() => (confirmRotate = true)}
              class="inline-flex items-center gap-1 rounded-lg border border-white/10 bg-white/5 hover:bg-white/12 px-2.5 py-1 text-[11px] font-medium text-[#e4e4e7] cursor-pointer shrink-0"
            >
              <RefreshCw class="w-3 h-3" />
              <span>Regenerar</span>
            </button>
          {/if}
        </div>
      </div>

      <!-- Destino remoto y Navidrome (Auto-Sync) -->
      <div class="space-y-3 rounded-xl border border-white/10 bg-[#0d1018]/90 p-3.5">
        <div class="flex items-center justify-between gap-2">
          <span class="inline-flex items-center gap-1.5 text-xs font-semibold text-[#f4f4f5]">
            <Disc3 class="w-4 h-4 text-indigo-300" />
            <span>Destino remoto y Navidrome (Auto-Sync)</span>
          </span>
          {#if navidromeConfigured}
            <span class="rounded-md bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-semibold text-emerald-300">
              Activo
            </span>
          {/if}
        </div>

        <!-- Remote audio download folder -->
        <div class="space-y-1">
          <label for="server-remote-dir" class="block text-[11px] font-medium text-[#e4e4e7]">
            Carpeta remota de audio / música
          </label>
          <div class="flex gap-2">
            <input
              id="server-remote-dir"
              type="text"
              bind:value={draftRemoteDir}
              placeholder={settings.serverConfig?.effective_remote_dir || settings.serverInfo.default_remote_dir}
              class="flex-1 rounded-lg border border-white/10 bg-[#090b11] px-3 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none min-w-0"
            />
            <button
              type="button"
              onclick={pickRemoteFolder}
              class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/6 hover:bg-white/12 px-2.5 py-1.5 text-[11px] font-medium text-[#f4f4f5] transition-colors cursor-pointer shrink-0"
              title="Elegir carpeta"
            >
              <FolderOpen class="w-3.5 h-3.5" />
              <span>Elegir</span>
            </button>
          </div>
        </div>

        <!-- Remote video/image download folder -->
        <div class="space-y-1">
          <label for="server-remote-video-dir" class="block text-[11px] font-medium text-[#e4e4e7]">
            Carpeta remota de video/imagen
          </label>
          <div class="flex gap-2">
            <input
              id="server-remote-video-dir"
              type="text"
              bind:value={draftRemoteVideoDir}
              placeholder={settings.serverConfig?.effective_remote_video_dir || settings.serverInfo.default_remote_dir}
              class="flex-1 rounded-lg border border-white/10 bg-[#090b11] px-3 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none min-w-0"
            />
            <button
              type="button"
              onclick={pickRemoteVideoFolder}
              class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/6 hover:bg-white/12 px-2.5 py-1.5 text-[11px] font-medium text-[#f4f4f5] transition-colors cursor-pointer shrink-0"
              title="Elegir carpeta de video/imagen"
            >
              <FolderOpen class="w-3.5 h-3.5" />
              <span>Elegir</span>
            </button>
          </div>
        </div>

        <!-- Public HTTPS URL (for QR) -->
        <div class="space-y-1">
          <label for="server-public-url" class="flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
            <Globe class="w-3.5 h-3.5 text-indigo-300" />
            <span>Dominio HTTPS público (para QR)</span>
          </label>
          <input
            id="server-public-url"
            type="url"
            bind:value={draftPublicUrl}
            placeholder="https://snap.tu-dominio.duckdns.org"
            class="w-full rounded-lg border border-white/10 bg-[#090b11] px-3 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
          />
        </div>

        <!-- Navidrome URL -->
        <div class="space-y-1">
          <label for="navidrome-url" class="block text-[11px] font-medium text-[#e4e4e7]">
            URL de Navidrome
          </label>
          <input
            id="navidrome-url"
            type="url"
            bind:value={draftNavidromeUrl}
            placeholder="http://127.0.0.1:4533"
            class="w-full rounded-lg border border-white/10 bg-[#090b11] px-3 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
          />
        </div>

        <!-- User + Password -->
        <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          <div class="space-y-1">
            <label for="navidrome-user" class="block text-[11px] font-medium text-[#e4e4e7]">
              Usuario admin
            </label>
            <input
              id="navidrome-user"
              type="text"
              bind:value={draftNavidromeUser}
              placeholder="admin"
              class="w-full rounded-lg border border-white/10 bg-[#090b11] px-3 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
            />
          </div>
          <div class="space-y-1">
            <label for="navidrome-password" class="block text-[11px] font-medium text-[#e4e4e7]">
              Contraseña
            </label>
            <div class="relative flex items-center">
              <input
                id="navidrome-password"
                type={showNavPassword ? "text" : "password"}
                bind:value={draftNavidromePassword}
                placeholder={hasSavedNavPassword ? "Guardada (dejar vacío para conservar)" : "Contraseña de admin"}
                class="w-full rounded-lg border border-white/10 bg-[#090b11] pl-3 pr-9 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
              />
              <button
                type="button"
                onclick={() => (showNavPassword = !showNavPassword)}
                aria-label={showNavPassword ? "Ocultar contraseña" : "Mostrar contraseña"}
                class="absolute right-1.5 rounded p-1 text-[#a1a1aa] hover:bg-white/10 hover:text-white cursor-pointer"
              >
                {#if showNavPassword}
                  <EyeOff class="w-3.5 h-3.5" />
                {:else}
                  <Eye class="w-3.5 h-3.5" />
                {/if}
              </button>
            </div>
          </div>
        </div>

        <!-- SponsorBlock toggle -->
        <div class="flex items-center justify-between gap-3 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2">
          <div class="min-w-0">
            <div class="text-[11px] font-medium text-[#e4e4e7]">SponsorBlock</div>
            <div class="text-[10px] text-[#94a3b8]">
              Omite intros y patrocinios al descargar música/video en servidor.
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={draftSponsorblock}
            aria-label="Activar SponsorBlock"
            onclick={() => (draftSponsorblock = !draftSponsorblock)}
            class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
              draftSponsorblock
                ? "border-indigo-400/60 bg-indigo-500/80"
                : "border-white/15 bg-white/10"
            }`}
          >
            <span
              class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                draftSponsorblock ? "translate-x-4" : "translate-x-0.5"
              }`}
            ></span>
          </button>
        </div>

        <!-- LRCLIB Synced Lyrics toggle -->
        <div class="flex items-center justify-between gap-3 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2">
          <div class="min-w-0">
            <div class="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
              <FileText class="w-3.5 h-3.5 text-indigo-300" />
              <span>Letras sincronizadas (.lrc vía LRCLIB)</span>
            </div>
            <div class="text-[10px] text-[#94a3b8]">
              Descarga automáticamente archivos .lrc junto a cada pista de audio para Navidrome y Symfonium.
            </div>
          </div>
          <button
            type="button"
            role="switch"
            aria-checked={draftFetchLyrics}
            aria-label="Activar letras sincronizadas (.lrc vía LRCLIB)"
            onclick={() => (draftFetchLyrics = !draftFetchLyrics)}
            class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
              draftFetchLyrics
                ? "border-indigo-400/60 bg-indigo-500/80"
                : "border-white/15 bg-white/10"
            }`}
          >
            <span
              class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                draftFetchLyrics ? "translate-x-4" : "translate-x-0.5"
              }`}
            ></span>
          </button>
        </div>

        <!-- Desktop Notifications toggle -->
        {#if isDesktop}
          <div class="flex items-center justify-between gap-3 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2">
            <div class="min-w-0">
              <div class="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
                <Bell class="w-3.5 h-3.5 text-indigo-300" />
                <span>Notificaciones al minimizar</span>
              </div>
              <div class="text-[10px] text-[#94a3b8]">
                Muestra avisos nativos del sistema al terminar o fallar una descarga con la ventana oculta.
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={draftDesktopNotifications}
              aria-label="Activar notificaciones al minimizar"
              onclick={() => (draftDesktopNotifications = !draftDesktopNotifications)}
              class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
                draftDesktopNotifications
                  ? "border-indigo-400/60 bg-indigo-500/80"
                  : "border-white/15 bg-white/10"
              }`}
            >
              <span
                class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                  draftDesktopNotifications ? "translate-x-4" : "translate-x-0.5"
                }`}
              ></span>
            </button>
          </div>
        {/if}

        <!-- Desktop Autostart toggle -->
        {#if isDesktop}
          <div class="flex items-center justify-between gap-3 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2">
            <div class="min-w-0">
              <div class="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
                <Power class="w-3.5 h-3.5 text-indigo-300" />
                <span>Inicio automático minimizado en bandeja</span>
              </div>
              <div class="text-[10px] text-[#94a3b8]">
                Lanza SnapStream en segundo plano al iniciar sesión para recibir descargas al instante.
              </div>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={settings.autostartEnabled}
              aria-label="Activar inicio automático minimizado en bandeja"
              disabled={settings.isTogglingAutostart}
              onclick={() => void settings.toggleAutostart()}
              class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer disabled:opacity-50 ${
                settings.autostartEnabled
                  ? "border-indigo-400/60 bg-indigo-500/80"
                  : "border-white/15 bg-white/10"
              }`}
            >
              <span
                class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                  settings.autostartEnabled ? "translate-x-4" : "translate-x-0.5"
                }`}
              ></span>
            </button>
          </div>
        {/if}

        <!-- Tier 3: Advanced Downloads & Library Hygiene -->
        {#if isDesktop}
          <div class="border-t border-white/8 pt-3 space-y-2.5">
            <div class="inline-flex items-center gap-1.5 text-xs font-semibold text-[#f4f4f5]">
              <Layers class="w-3.5 h-3.5 text-indigo-300" />
              <span>Descargas avanzadas y biblioteca</span>
            </div>

            <!-- Concurrent Downloads + Rate Limit -->
            <div class="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
              <div class="space-y-1">
                <span class="block text-[11px] font-medium text-[#e4e4e7]">
                  Descargas simultáneas
                </span>
                <div class="grid grid-cols-5 gap-1 rounded-lg border border-white/10 bg-[#090b11] p-1">
                  {#each [1, 2, 3, 4, 5] as count (count)}
                    <button
                      type="button"
                      onclick={() => (draftMaxConcurrent = count)}
                      aria-pressed={draftMaxConcurrent === count}
                      class={`rounded-md py-1 font-tech text-xs font-semibold transition-colors cursor-pointer ${
                        draftMaxConcurrent === count
                          ? "bg-indigo-500/25 text-indigo-100 border border-indigo-400/40"
                          : "text-[#a1a1aa] border border-transparent hover:text-white"
                      }`}
                    >
                      {count}
                    </button>
                  {/each}
                </div>
              </div>

              <div class="space-y-1">
                <label for="server-rate-limit" class="inline-flex items-center gap-1 text-[11px] font-medium text-[#e4e4e7]">
                  <Gauge class="w-3 h-3 text-indigo-300" />
                  <span>Límite de velocidad</span>
                </label>
                <input
                  id="server-rate-limit"
                  type="text"
                  bind:value={draftRateLimit}
                  placeholder="Ej. 5M, 500K (vacío = sin límite)"
                  class="w-full rounded-lg border border-white/10 bg-[#090b11] px-3 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
                />
              </div>
            </div>

            <!-- Browser Cookies Selector -->
            <div class="space-y-1.5 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2.5">
              <label
                for="server-cookies-browser"
                class="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]"
              >
                <Cookie class="w-3.5 h-3.5 text-indigo-300" />
                <span>Cookies del navegador (playlists privadas / +18)</span>
              </label>
              <select
                id="server-cookies-browser"
                bind:value={draftCookiesBrowser}
                class="w-full rounded-lg border border-white/10 bg-[#11141e] px-3 py-1.5 text-xs text-[#f4f4f5] focus:border-indigo-400/70 focus:outline-none cursor-pointer"
              >
                {#each COOKIES_BROWSER_OPTIONS as opt (opt.value)}
                  <option value={opt.value} class="bg-[#11141e] text-[#f4f4f5]">
                    {opt.label}
                  </option>
                {/each}
              </select>
              <div class="text-[10px] text-[#94a3b8]">
                Usa la sesión de tu navegador para acceder a playlists privadas, videos +18 o evitar bloqueos anti-bot.
              </div>
            </div>

            <!-- Organize by Artist/Album toggle -->
            <div class="flex items-center justify-between gap-3 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2">
              <div class="min-w-0">
                <div class="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
                  <FolderTree class="w-3.5 h-3.5 text-indigo-300" />
                  <span>Organizar en subcarpetas Artista/Álbum</span>
                </div>
                <div class="text-[10px] text-[#94a3b8]">
                  Opcional. Déjalo desactivado para conservar carpetas planas compatibles con tus playlists .m3u8.
                </div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draftOrganizeByArtistAlbum}
                aria-label="Organizar en subcarpetas Artista/Álbum"
                onclick={() => (draftOrganizeByArtistAlbum = !draftOrganizeByArtistAlbum)}
                class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
                  draftOrganizeByArtistAlbum
                    ? "border-indigo-400/60 bg-indigo-500/80"
                    : "border-white/15 bg-white/10"
                }`}
              >
                <span
                  class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                    draftOrganizeByArtistAlbum ? "translate-x-4" : "translate-x-0.5"
                  }`}
                ></span>
              </button>
            </div>

            <!-- ReplayGain toggle -->
            <div class="flex items-center justify-between gap-3 rounded-lg border border-white/8 bg-[#090b11] px-3 py-2">
              <div class="min-w-0">
                <div class="inline-flex items-center gap-1.5 text-[11px] font-medium text-[#e4e4e7]">
                  <Volume2 class="w-3.5 h-3.5 text-indigo-300" />
                  <span>ReplayGain sin pérdida (rsgain)</span>
                </div>
                <div class="text-[10px] text-[#94a3b8]">
                  Etiqueta el volumen normalizado tras cada descarga sin recodificar el audio (requiere rsgain instalado).
                </div>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draftApplyReplaygain}
                aria-label="Activar ReplayGain sin pérdida (rsgain)"
                onclick={() => (draftApplyReplaygain = !draftApplyReplaygain)}
                class={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
                  draftApplyReplaygain
                    ? "border-indigo-400/60 bg-indigo-500/80"
                    : "border-white/15 bg-white/10"
                }`}
              >
                <span
                  class={`inline-block h-3.5 w-3.5 rounded-full bg-white transition-transform ${
                    draftApplyReplaygain ? "translate-x-4" : "translate-x-0.5"
                  }`}
                ></span>
              </button>
            </div>

            <!-- Library Cleaner Button -->
            <button
              type="button"
              onclick={() => (showCleanerModal = true)}
              class="flex w-full items-center justify-between gap-2 rounded-lg border border-emerald-500/30 bg-emerald-500/8 hover:bg-emerald-500/15 px-3 py-2 text-left transition-colors cursor-pointer"
            >
              <span class="flex items-center gap-2 min-w-0">
                <Sparkles class="w-3.5 h-3.5 shrink-0 text-emerald-300" />
                <span class="text-[11px] font-medium text-emerald-100">
                  Inspeccionar y limpiar biblioteca
                </span>
              </span>
              <span class="text-[10px] font-tech text-emerald-300/90 shrink-0">.m3u8 seguras</span>
            </button>
          </div>
        {/if}

        <!-- Action buttons -->
        <div class="flex flex-wrap items-center justify-end gap-2 pt-0.5">
          {#if navidromeConfigured}
            <button
              type="button"
              onclick={() => settings.runNavidromeScan()}
              disabled={settings.isScanningNavidrome}
              class="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/35 bg-emerald-500/12 hover:bg-emerald-500/20 px-3 py-1.5 text-[11px] font-medium text-emerald-200 transition-colors cursor-pointer disabled:opacity-50"
            >
              {#if settings.isScanningNavidrome}
                <Loader2 class="w-3.5 h-3.5 animate-spin" />
                <span>Escaneando…</span>
              {:else}
                <RefreshCw class="w-3.5 h-3.5" />
                <span>Escanear Navidrome ahora</span>
              {/if}
            </button>
          {/if}

          <button
            type="button"
            onclick={handleSaveServerConfig}
            disabled={settings.isSavingServerConfig}
            class="inline-flex items-center gap-1.5 rounded-lg border border-indigo-400/40 bg-indigo-500/20 hover:bg-indigo-500/30 px-3 py-1.5 text-[11px] font-semibold text-indigo-100 transition-colors cursor-pointer disabled:opacity-50"
          >
            {#if settings.isSavingServerConfig}
              <Loader2 class="w-3.5 h-3.5 animate-spin" />
              <span>Guardando…</span>
            {:else}
              <Save class="w-3.5 h-3.5" />
              <span>Guardar configuración</span>
            {/if}
          </button>
        </div>
      </div>

      <p class="text-xs text-[#a1a1aa] leading-relaxed">
        En tu móvil u otro equipo, abre SnapStream → <strong class="text-[#f4f4f5]">Destino Remoto</strong>, introduce una de las IPs anteriores (o tu dominio HTTPS público) y pega el token Bearer para emparejar ambos dispositivos.
      </p>
    </div>
  {:else}
    <p class="text-xs text-[#a1a1aa]">
      La información del servidor no está disponible en este entorno.
    </p>
  {/if}

  {#snippet footer()}
    <button
      type="button"
      onclick={onclose}
      class="studio-btn-primary rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer"
    >
      Entendido
    </button>
  {/snippet}
</Modal>

<LibraryCleanerModal
  open={showCleanerModal}
  targetDir={draftRemoteDir.trim() || settings.serverConfig?.effective_remote_dir || settings.downloadDir || undefined}
  onclose={() => (showCleanerModal = false)}
/>
