<script lang="ts">
  import {
    AlertTriangle,
    Check,
    Eye,
    EyeOff,
    KeyRound,
    Loader2,
    Monitor,
    Radio,
    Wifi
  } from "lucide-svelte";
  import { settings } from "$lib/state/settings.svelte";
  import type { NetworkPreset } from "$lib/types";
  import Modal from "../ui/Modal.svelte";

  interface Props {
    open: boolean;
    onclose: () => void;
    onsaved: () => void;
  }

  let { open, onclose, onsaved }: Props = $props();

  // Isolated draft state so Cancel / X / Escape truly discards unsaved edits
  let draftLocalIp = $state("");
  let draftTailscaleIp = $state("");
  let draftPreset = $state<NetworkPreset>("local");
  let draftToken = $state("");
  let showToken = $state(false);
  let testStatus = $state<{
    kind: "idle" | "testing" | "ok" | "auth-error" | "error";
    message: string;
  }>({ kind: "idle", message: "" });

  $effect(() => {
    if (open) {
      draftLocalIp = settings.remoteLocalIp;
      draftTailscaleIp = settings.remoteTailscaleIp;
      draftPreset = settings.remoteNetworkPreset;
      draftToken = settings.remoteToken;
      showToken = false;
      testStatus = { kind: "idle", message: "" };
    }
  });

  let activeDraftIp = $derived(
    (draftPreset === "tailscale" ? draftTailscaleIp : draftLocalIp).trim()
  );

  async function runTest(ip?: string) {
    const target = (ip ?? activeDraftIp).trim();
    if (!target) {
      testStatus = { kind: "error", message: "Ingresa una dirección IP o host primero." };
      return;
    }
    testStatus = { kind: "testing", message: `Probando conexión con ${target}…` };
    const result = await settings.testRemoteConnection(target, draftToken, true);
    if (!result.ok) {
      testStatus = {
        kind: "error",
        message: result.error || `No se pudo conectar con ${target}.`
      };
    } else if (result.authRequired && !result.authenticated) {
      testStatus = {
        kind: "auth-error",
        message: `Servidor accesible (v${result.version ?? "?"}), pero el token Bearer falta o es inválido.`
      };
    } else {
      testStatus = {
        kind: "ok",
        message: `Conectado y autenticado (SnapStream v${result.version ?? "?"}).`
      };
    }
  }

  function handleSave() {
    settings.saveRemoteConfig({
      localIp: draftLocalIp,
      tailscaleIp: draftTailscaleIp,
      preset: draftPreset,
      token: draftToken
    });
    onsaved();
    onclose();
  }
</script>

<Modal
  {open}
  title="Configurar PC remota"
  subtitle="Envía descargas directamente a otro equipo con SnapStream activo."
  maxWidthClass="max-w-lg"
  {onclose}
>
  {#snippet icon()}
    <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-indigo-400/30 bg-indigo-500/15 text-indigo-200">
      <Monitor class="w-5 h-5" />
    </div>
  {/snippet}

  <div class="space-y-4">
    <!-- Active preset switcher -->
    <div class="space-y-1.5">
      <span class="block text-xs font-medium text-[#e4e4e7]">Perfil activo</span>
      <div class="grid grid-cols-2 gap-1.5 rounded-xl border border-white/8 bg-[#090b11] p-1">
        <button
          type="button"
          onclick={() => (draftPreset = "local")}
          class={`flex items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition-colors cursor-pointer ${
            draftPreset === "local"
              ? "bg-emerald-500/18 text-emerald-200 border border-emerald-500/35"
              : "text-[#a1a1aa] border border-transparent hover:text-white"
          }`}
        >
          <Wifi class="w-3.5 h-3.5" />
          <span>Red local (LAN)</span>
        </button>
        <button
          type="button"
          onclick={() => (draftPreset = "tailscale")}
          class={`flex items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition-colors cursor-pointer ${
            draftPreset === "tailscale"
              ? "bg-cyan-500/18 text-cyan-200 border border-cyan-500/35"
              : "text-[#a1a1aa] border border-transparent hover:text-white"
          }`}
        >
          <Radio class="w-3.5 h-3.5" />
          <span>Tailscale VPN</span>
        </button>
      </div>
    </div>

    <!-- LAN IP -->
    <div class="space-y-1.5">
      <label for="remote-lan-ip" class="flex items-center justify-between text-xs font-medium text-[#e4e4e7]">
        <span class="inline-flex items-center gap-1.5">
          <Wifi class="w-3.5 h-3.5 text-emerald-400" />
          IP de red local
        </span>
        {#if draftPreset === "local"}
          <span class="text-[11px] text-emerald-300">Activo</span>
        {/if}
      </label>
      <div class="flex gap-2">
        <input
          id="remote-lan-ip"
          type="text"
          bind:value={draftLocalIp}
          placeholder="Ej. 192.168.1.50"
          onkeydown={(e) => e.key === "Enter" && runTest(draftLocalIp)}
          class="flex-1 rounded-xl border border-white/10 bg-[#0d1018] px-3 py-2 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
        />
        <button
          type="button"
          onclick={() => runTest(draftLocalIp)}
          disabled={testStatus.kind === "testing" || !draftLocalIp.trim()}
          class="rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-3 py-2 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-40 shrink-0"
        >
          Probar
        </button>
      </div>
    </div>

    <!-- Tailscale IP -->
    <div class="space-y-1.5">
      <label for="remote-ts-ip" class="flex items-center justify-between text-xs font-medium text-[#e4e4e7]">
        <span class="inline-flex items-center gap-1.5">
          <Radio class="w-3.5 h-3.5 text-cyan-400" />
          IP o dominio de Tailscale
        </span>
        {#if draftPreset === "tailscale"}
          <span class="text-[11px] text-cyan-300">Activo</span>
        {/if}
      </label>
      <div class="flex gap-2">
        <input
          id="remote-ts-ip"
          type="text"
          bind:value={draftTailscaleIp}
          placeholder="Ej. 100.64.0.10 o mi-pc.ts.net"
          onkeydown={(e) => e.key === "Enter" && runTest(draftTailscaleIp)}
          class="flex-1 rounded-xl border border-white/10 bg-[#0d1018] px-3 py-2 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
        />
        <button
          type="button"
          onclick={() => runTest(draftTailscaleIp)}
          disabled={testStatus.kind === "testing" || !draftTailscaleIp.trim()}
          class="rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-3 py-2 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-40 shrink-0"
        >
          Probar
        </button>
      </div>
    </div>

    <!-- Bearer Token -->
    <div class="space-y-1.5">
      <label for="remote-bearer-token" class="flex items-center gap-1.5 text-xs font-medium text-[#e4e4e7]">
        <KeyRound class="w-3.5 h-3.5 text-indigo-300" />
        <span>Token Bearer</span>
      </label>
      <div class="relative flex items-center">
        <input
          id="remote-bearer-token"
          type={showToken ? "text" : "password"}
          bind:value={draftToken}
          placeholder="Copia el token desde Servidor LAN en tu PC"
          class="w-full rounded-xl border border-white/10 bg-[#0d1018] pl-3 pr-10 py-2 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
        />
        <button
          type="button"
          onclick={() => (showToken = !showToken)}
          aria-label={showToken ? "Ocultar token" : "Mostrar token"}
          class="absolute right-2 rounded-lg p-1 text-[#a1a1aa] hover:bg-white/10 hover:text-white cursor-pointer"
        >
          {#if showToken}
            <EyeOff class="w-3.5 h-3.5" />
          {:else}
            <Eye class="w-3.5 h-3.5" />
          {/if}
        </button>
      </div>
    </div>

    <!-- Test status feedback -->
    {#if testStatus.kind === "testing"}
      <div class="flex items-center gap-2 rounded-xl border border-indigo-400/25 bg-indigo-500/10 px-3 py-2.5 text-xs text-indigo-200">
        <Loader2 class="w-4 h-4 shrink-0 animate-spin" />
        <span>{testStatus.message}</span>
      </div>
    {:else if testStatus.kind === "ok"}
      <div class="flex items-center gap-2 rounded-xl border border-emerald-500/30 bg-emerald-500/12 px-3 py-2.5 text-xs text-emerald-200">
        <Check class="w-4 h-4 shrink-0 text-emerald-400 stroke-[2.5]" />
        <span>{testStatus.message}</span>
      </div>
    {:else if testStatus.kind === "auth-error"}
      <div class="flex items-start gap-2 rounded-xl border border-amber-500/35 bg-amber-500/12 px-3 py-2.5 text-xs text-amber-200">
        <AlertTriangle class="w-4 h-4 shrink-0 text-amber-400 mt-0.5" />
        <span>{testStatus.message}</span>
      </div>
    {:else if testStatus.kind === "error"}
      <div class="flex items-start gap-2 rounded-xl border border-rose-500/35 bg-rose-500/12 px-3 py-2.5 text-xs text-rose-200">
        <AlertTriangle class="w-4 h-4 shrink-0 text-rose-400 mt-0.5" />
        <span>{testStatus.message}</span>
      </div>
    {/if}
  </div>

  {#snippet footer()}
    <button
      type="button"
      onclick={onclose}
      class="rounded-xl px-3.5 py-2 text-xs font-medium text-[#a1a1aa] hover:text-white transition-colors cursor-pointer"
    >
      Cancelar
    </button>
    <button
      type="button"
      onclick={() => runTest()}
      disabled={testStatus.kind === "testing" || !activeDraftIp}
      class="rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-3.5 py-2 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-40"
    >
      Probar conexión
    </button>
    <button
      type="button"
      onclick={handleSave}
      class="studio-btn-primary rounded-xl px-4 py-2 text-xs font-semibold cursor-pointer"
    >
      Guardar
    </button>
  {/snippet}
</Modal>
