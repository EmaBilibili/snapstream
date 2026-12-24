<script lang="ts">
  import {
    AlertTriangle,
    Camera,
    Check,
    Clipboard,
    Eye,
    EyeOff,
    Globe,
    KeyRound,
    Link2,
    Loader2,
    Monitor,
    Radio,
    Sparkles,
    Wifi
  } from "lucide-svelte";
  import { pingRemoteServer } from "$lib/ipc/client";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import type { NetworkPreset } from "$lib/types";
  import { readFromClipboard } from "$lib/utils/clipboard";
  import { extractErrorMessage } from "$lib/utils/format";
  import { parsePairingUri } from "$lib/utils/pairing";
  import Modal from "../ui/Modal.svelte";
  import QrScannerPanel from "./QrScannerPanel.svelte";

  interface Props {
    open: boolean;
    incomingPairingUri?: string | null;
    onpairingconsumed?: () => void;
    onclose: () => void;
    onsaved: () => void;
  }

  let {
    open,
    incomingPairingUri = null,
    onpairingconsumed,
    onclose,
    onsaved
  }: Props = $props();

  // Isolated draft state so Cancel / X / Escape truly discards unsaved edits
  let draftLocalIp = $state("");
  let draftPublicUrl = $state("");
  let draftTailscaleIp = $state("");
  let draftPreset = $state<NetworkPreset>("auto");
  let draftToken = $state("");
  let showToken = $state(false);
  let showManualPairInput = $state(false);
  let showQrScanner = $state(false);
  let manualPairInput = $state("");
  let wasOpen = false;
  let testStatus = $state<{
    kind: "idle" | "testing" | "ok" | "auth-error" | "error";
    message: string;
  }>({ kind: "idle", message: "" });

  $effect(() => {
    if (open) {
      if (!wasOpen) {
        wasOpen = true;
        draftLocalIp = settings.remoteLocalIp;
        draftPublicUrl = settings.remotePublicUrl;
        draftTailscaleIp = settings.remoteTailscaleIp;
        draftPreset = settings.remoteNetworkPreset;
        draftToken = settings.remoteToken;
        showToken = false;
        showManualPairInput = false;
        showQrScanner = false;
        manualPairInput = "";
        testStatus = { kind: "idle", message: "" };
      }
      if (incomingPairingUri) {
        const uri = incomingPairingUri;
        onpairingconsumed?.();
        applyPairingUri(uri);
      }
    } else {
      wasOpen = false;
      showQrScanner = false;
    }
  });

  function applyPairingUri(raw: string): boolean {
    const parsed = parsePairingUri(raw);
    if (!parsed) {
      testStatus = {
        kind: "error",
        message: "Enlace de emparejamiento inválido. Debe comenzar con snapstream://pair?..."
      };
      return false;
    }
    draftLocalIp = parsed.localIp;
    draftPublicUrl = parsed.publicUrl;
    draftTailscaleIp = parsed.tailscaleIp;
    draftToken = parsed.token;
    draftPreset = "auto";
    showManualPairInput = false;
    showQrScanner = false;
    manualPairInput = "";
    toast.success("Enlace de emparejamiento aplicado. Probando conexión…");
    void runPresetTest();
    return true;
  }

  function handleQrDecoded(uri: string): void {
    showQrScanner = false;
    applyPairingUri(uri);
  }

  async function handlePastePairingLink() {
    const text = await readFromClipboard();
    if (!text) {
      showManualPairInput = true;
      toast.info("No se pudo leer el portapapeles. Pega el enlace manualmente abajo.");
      return;
    }
    if (!applyPairingUri(text)) {
      showManualPairInput = true;
    }
  }

  let hasAnyDraftEndpoint = $derived(
    Boolean(draftLocalIp.trim() || draftPublicUrl.trim() || draftTailscaleIp.trim())
  );

  let activeDraftIp = $derived.by(() => {
    if (draftPreset === "public") return draftPublicUrl.trim();
    if (draftPreset === "tailscale") return draftTailscaleIp.trim();
    if (draftPreset === "local") return draftLocalIp.trim();
    return draftLocalIp.trim() || draftPublicUrl.trim() || draftTailscaleIp.trim();
  });

  function normalizeTarget(raw: string): string {
    return raw.trim().replace(/\/+$/, "");
  }

  async function runSingleTest(ip: string, label?: string, timeoutMs?: number) {
    const target = normalizeTarget(ip);
    if (!target) {
      testStatus = { kind: "error", message: "Ingresa una dirección IP o dominio primero." };
      return;
    }
    const token = draftToken.trim() || undefined;
    testStatus = {
      kind: "testing",
      message: label ? `Probando ${label} (${target})…` : `Probando conexión con ${target}…`
    };
    try {
      const res = await pingRemoteServer(target, token, timeoutMs);
      if (res.auth_required && !res.authenticated) {
        testStatus = {
          kind: "auth-error",
          message: `${label ? `${label} accesible` : "Servidor accesible"} (v${res.version}), pero el token Bearer falta o es inválido.`
        };
      } else {
        testStatus = {
          kind: "ok",
          message: `Conectado${label ? ` vía ${label}` : ""} y autenticado (SnapStream v${res.version}).`
        };
      }
    } catch (err: unknown) {
      testStatus = {
        kind: "error",
        message: extractErrorMessage(err) || `No se pudo conectar con ${target}.`
      };
    }
  }

  async function runPresetTest() {
    if (draftPreset !== "auto") {
      const label =
        draftPreset === "public"
          ? "HTTPS"
          : draftPreset === "tailscale"
            ? "Tailscale"
            : "LAN";
      await runSingleTest(activeDraftIp, label);
      return;
    }

    const candidates: { label: string; host: string; timeoutMs: number }[] = [];
    if (draftLocalIp.trim()) {
      candidates.push({ label: "LAN", host: normalizeTarget(draftLocalIp), timeoutMs: 800 });
    }
    if (draftPublicUrl.trim()) {
      candidates.push({
        label: "HTTPS",
        host: normalizeTarget(draftPublicUrl),
        timeoutMs: 3500
      });
    }
    if (draftTailscaleIp.trim()) {
      candidates.push({
        label: "Tailscale",
        host: normalizeTarget(draftTailscaleIp),
        timeoutMs: 4000
      });
    }

    if (candidates.length === 0) {
      testStatus = { kind: "error", message: "Configura al menos una dirección primero." };
      return;
    }

    const token = draftToken.trim() || undefined;
    const failed: string[] = [];

    for (const candidate of candidates) {
      testStatus = {
        kind: "testing",
        message: `Probando ${candidate.label} (${candidate.host})…`
      };
      try {
        const res = await pingRemoteServer(candidate.host, token, candidate.timeoutMs);
        if (res.auth_required && !res.authenticated) {
          testStatus = {
            kind: "auth-error",
            message: `Conectado vía ${candidate.label} (v${res.version}), pero el token Bearer falta o es inválido.`
          };
        } else {
          testStatus = {
            kind: "ok",
            message: `Ruta activa: ${candidate.label} (${candidate.host}) · SnapStream v${res.version}.`
          };
        }
        return;
      } catch {
        failed.push(candidate.label);
      }
    }

    testStatus = {
      kind: "error",
      message: `No respondió ninguna ruta (${failed.join(" → ")}).`
    };
  }

  function handleSave() {
    settings.saveRemoteConfig({
      localIp: draftLocalIp,
      publicUrl: draftPublicUrl,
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
    <!-- Quick Pairing Link & QR Scanner Import -->
    <div class="space-y-2.5 rounded-xl border border-indigo-400/25 bg-indigo-500/8 p-3">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2 min-w-0">
          <Link2 class="w-4 h-4 shrink-0 text-indigo-300" />
          <span class="text-xs font-medium text-indigo-100">
            Emparejamiento en 1 toque
          </span>
        </div>
        <div class="flex flex-wrap items-center gap-1.5 shrink-0">
          <button
            type="button"
            onclick={() => (showQrScanner = !showQrScanner)}
            class={`inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[11px] font-semibold transition-colors cursor-pointer shrink-0 ${
              showQrScanner
                ? "border-indigo-400/60 bg-indigo-500/35 text-white"
                : "border-white/15 bg-white/8 hover:bg-white/14 text-[#f4f4f5]"
            }`}
          >
            <Camera class="w-3.5 h-3.5 text-indigo-300" />
            <span>{showQrScanner ? "Cerrar escáner" : "Escanear QR"}</span>
          </button>
          <button
            type="button"
            onclick={handlePastePairingLink}
            class="inline-flex items-center gap-1.5 rounded-lg border border-indigo-400/40 bg-indigo-500/20 hover:bg-indigo-500/30 px-2.5 py-1.5 text-[11px] font-semibold text-indigo-100 transition-colors cursor-pointer shrink-0"
          >
            <Clipboard class="w-3.5 h-3.5" />
            <span>Pegar enlace de emparejamiento</span>
          </button>
        </div>
      </div>

      {#if open && showQrScanner}
        <QrScannerPanel
          ondecoded={handleQrDecoded}
          onclose={() => (showQrScanner = false)}
        />
      {/if}

      {#if showManualPairInput}
        <div class="flex gap-2 pt-0.5">
          <input
            type="text"
            bind:value={manualPairInput}
            placeholder="snapstream://pair?lan=...&t=..."
            aria-label="Enlace de emparejamiento"
            onkeydown={(e) => e.key === "Enter" && applyPairingUri(manualPairInput)}
            class="flex-1 rounded-lg border border-white/12 bg-[#090b11] px-2.5 py-1.5 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none min-w-0"
          />
          <button
            type="button"
            onclick={() => applyPairingUri(manualPairInput)}
            disabled={!manualPairInput.trim()}
            class="rounded-lg border border-indigo-400/40 bg-indigo-500/20 hover:bg-indigo-500/30 px-3 py-1.5 text-xs font-semibold text-indigo-100 transition-colors cursor-pointer disabled:opacity-40 shrink-0"
          >
            Aplicar
          </button>
        </div>
      {/if}
    </div>

    <!-- Active preset switcher -->
    <div class="space-y-1.5">
      <span class="block text-xs font-medium text-[#e4e4e7]">Perfil activo</span>

      <button
        type="button"
        onclick={() => (draftPreset = "auto")}
        class={`flex w-full items-center justify-between gap-2 rounded-xl border px-3 py-2.5 text-xs font-medium transition-colors cursor-pointer ${
          draftPreset === "auto"
            ? "border-indigo-400/45 bg-indigo-500/18 text-indigo-100"
            : "border-white/8 bg-[#090b11] text-[#a1a1aa] hover:border-white/16 hover:text-white"
        }`}
      >
        <span class="inline-flex items-center gap-2 min-w-0">
          <Sparkles class={`w-3.5 h-3.5 shrink-0 ${draftPreset === "auto" ? "text-indigo-300" : ""}`} />
          <span class="truncate">Automático (LAN → HTTPS → Tailscale)</span>
        </span>
        <span class={`rounded px-1.5 py-0.5 text-[10px] font-semibold uppercase shrink-0 ${
          draftPreset === "auto" ? "bg-indigo-400/25 text-indigo-100" : "bg-white/8 text-[#94a3b8]"
        }`}>
          Recomendado
        </span>
      </button>

      <div class="grid grid-cols-3 gap-1.5 rounded-xl border border-white/8 bg-[#090b11] p-1">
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
          <span>LAN</span>
        </button>
        <button
          type="button"
          onclick={() => (draftPreset = "public")}
          class={`flex items-center justify-center gap-1.5 rounded-lg py-2 text-xs font-medium transition-colors cursor-pointer ${
            draftPreset === "public"
              ? "bg-indigo-500/18 text-indigo-200 border border-indigo-400/35"
              : "text-[#a1a1aa] border border-transparent hover:text-white"
          }`}
        >
          <Globe class="w-3.5 h-3.5" />
          <span>HTTPS</span>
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
          <span>Tailscale</span>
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
        {:else if draftPreset === "auto"}
          <span class="text-[11px] text-[#94a3b8]">Prioridad 1 · 800 ms</span>
        {/if}
      </label>
      <div class="flex gap-2">
        <input
          id="remote-lan-ip"
          type="text"
          bind:value={draftLocalIp}
          placeholder="Ej. 192.168.1.50"
          onkeydown={(e) => e.key === "Enter" && runSingleTest(draftLocalIp, "LAN", 2500)}
          class="flex-1 rounded-xl border border-white/10 bg-[#0d1018] px-3 py-2 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
        />
        <button
          type="button"
          onclick={() => runSingleTest(draftLocalIp, "LAN", 2500)}
          disabled={testStatus.kind === "testing" || !draftLocalIp.trim()}
          class="rounded-xl border border-white/12 bg-white/6 hover:bg-white/12 px-3 py-2 text-xs font-medium text-[#f4f4f5] transition-colors cursor-pointer disabled:opacity-40 shrink-0"
        >
          Probar
        </button>
      </div>
    </div>

    <!-- Public HTTPS URL -->
    <div class="space-y-1.5">
      <label for="remote-public-url" class="flex items-center justify-between text-xs font-medium text-[#e4e4e7]">
        <span class="inline-flex items-center gap-1.5">
          <Globe class="w-3.5 h-3.5 text-indigo-300" />
          Dominio HTTPS público
        </span>
        {#if draftPreset === "public"}
          <span class="text-[11px] text-indigo-300">Activo</span>
        {:else if draftPreset === "auto"}
          <span class="text-[11px] text-[#94a3b8]">Prioridad 2 · 3.5 s</span>
        {/if}
      </label>
      <div class="flex gap-2">
        <input
          id="remote-public-url"
          type="url"
          bind:value={draftPublicUrl}
          placeholder="https://snap.tu-dominio.duckdns.org"
          onkeydown={(e) => e.key === "Enter" && runSingleTest(draftPublicUrl, "HTTPS", 4500)}
          class="flex-1 rounded-xl border border-white/10 bg-[#0d1018] px-3 py-2 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
        />
        <button
          type="button"
          onclick={() => runSingleTest(draftPublicUrl, "HTTPS", 4500)}
          disabled={testStatus.kind === "testing" || !draftPublicUrl.trim()}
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
        {:else if draftPreset === "auto"}
          <span class="text-[11px] text-[#94a3b8]">Prioridad 3 · 4 s</span>
        {/if}
      </label>
      <div class="flex gap-2">
        <input
          id="remote-ts-ip"
          type="text"
          bind:value={draftTailscaleIp}
          placeholder="Ej. 100.64.0.10 o mi-pc.ts.net"
          onkeydown={(e) => e.key === "Enter" && runSingleTest(draftTailscaleIp, "Tailscale", 4500)}
          class="flex-1 rounded-xl border border-white/10 bg-[#0d1018] px-3 py-2 font-tech text-xs text-[#f4f4f5] placeholder-[#94a3b8] focus:border-indigo-400/70 focus:outline-none"
        />
        <button
          type="button"
          onclick={() => runSingleTest(draftTailscaleIp, "Tailscale", 4500)}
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
      onclick={() => runPresetTest()}
      disabled={testStatus.kind === "testing" || (draftPreset === "auto" ? !hasAnyDraftEndpoint : !activeDraftIp)}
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
