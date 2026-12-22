<script lang="ts">
  import { Check, Copy, Eye, EyeOff, Loader2, RefreshCw, Server, ShieldCheck } from "lucide-svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import { copyToClipboard } from "$lib/utils/clipboard";
  import Modal from "../ui/Modal.svelte";

  interface Props {
    open: boolean;
    onclose: () => void;
  }

  let { open, onclose }: Props = $props();

  let copiedKey = $state<string | null>(null);
  let showToken = $state(false);
  let confirmRotate = $state(false);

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

  let interfaces = $derived(settings.serverInfo?.ips ?? []);
</script>

<Modal
  {open}
  title="Servidor LAN y Tailscale"
  subtitle="Recibe descargas remotas desde otros dispositivos autenticados con tu token."
  maxWidthClass="max-w-lg"
  {onclose}
>
  {#snippet icon()}
    <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-emerald-500/30 bg-emerald-500/12 text-emerald-300">
      <Server class="w-5 h-5" />
    </div>
  {/snippet}

  {#if settings.serverInfo}
    <div class="space-y-4">
      <!-- Status Row -->
      <div class="grid grid-cols-2 gap-2.5">
        <div class="studio-elevated px-3.5 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Estado</div>
          <div class="mt-1 flex items-center gap-1.5 text-xs font-semibold text-emerald-300">
            <span class="h-2 w-2 rounded-full bg-emerald-400 animate-pulse"></span>
            <span>{settings.serverInfo.running ? "Escuchando" : "Detenido"}</span>
          </div>
        </div>
        <div class="studio-elevated px-3.5 py-2.5">
          <div class="text-[11px] text-[#a1a1aa]">Puerto</div>
          <div class="mt-1 font-tech text-xs font-semibold text-[#f4f4f5]">
            {settings.serverInfo.port}
          </div>
        </div>
      </div>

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

      <!-- Default remote destination -->
      {#if settings.serverInfo.default_remote_dir}
        <div class="flex items-center justify-between gap-3 rounded-xl border border-white/8 bg-[#0d1018] px-3.5 py-2.5 text-xs">
          <span class="text-[#a1a1aa] shrink-0">Carpeta destino</span>
          <span class="font-tech text-[#f4f4f5] truncate select-text" title={settings.serverInfo.default_remote_dir}>
            {settings.serverInfo.default_remote_dir}
          </span>
        </div>
      {/if}

      <p class="text-xs text-[#a1a1aa] leading-relaxed">
        En tu móvil u otro equipo, abre SnapStream → <strong class="text-[#f4f4f5]">Destino Remoto</strong>, introduce una de las IPs anteriores y pega el token Bearer para emparejar ambos dispositivos.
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
