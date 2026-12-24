<script lang="ts">
  import { onMount } from "svelte";
  import jsQR from "jsqr";
  import { AlertTriangle, Camera, ImagePlus, Loader2, RefreshCw, X } from "lucide-svelte";
  import { parsePairingUri } from "$lib/utils/pairing";

  interface Props {
    ondecoded: (uri: string) => void;
    onclose: () => void;
  }

  let { ondecoded, onclose }: Props = $props();

  let videoEl = $state<HTMLVideoElement | null>(null);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let cameraState = $state<"starting" | "active" | "error">("starting");
  let statusError = $state("");
  let nonPairingHint = $state("");
  let isProcessingPhoto = $state(false);

  let mediaStream: MediaStream | null = null;
  let rafId: number | null = null;
  let offscreenCanvas: HTMLCanvasElement | null = null;
  let destroyed = false;
  let lastScanMs = 0;

  const LIVE_MAX_DIM = 720;
  const PHOTO_MAX_DIM = 1600;
  const SCAN_INTERVAL_MS = 140;

  function stopCamera(): void {
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
    if (mediaStream) {
      for (const track of mediaStream.getTracks()) {
        try {
          track.stop();
        } catch {
          // Ignore track stop errors during cleanup
        }
      }
      mediaStream = null;
    }
    if (videoEl) {
      videoEl.srcObject = null;
    }
  }

  function getCanvasContext(width: number, height: number): CanvasRenderingContext2D | null {
    if (typeof document === "undefined") return null;
    if (!offscreenCanvas) {
      offscreenCanvas = document.createElement("canvas");
    }
    offscreenCanvas.width = width;
    offscreenCanvas.height = height;
    return offscreenCanvas.getContext("2d", { willReadFrequently: true });
  }

  function handleDecodedText(rawText: string): boolean {
    const trimmed = rawText.trim();
    if (parsePairingUri(trimmed)) {
      stopCamera();
      ondecoded(trimmed);
      return true;
    }
    nonPairingHint = "QR detectado, pero no corresponde a un enlace snapstream://pair.";
    return false;
  }

  function scanLiveFrame(timestamp: number): void {
    if (destroyed || !mediaStream || !videoEl) return;

    if (timestamp - lastScanMs >= SCAN_INTERVAL_MS) {
      lastScanMs = timestamp;
      if (
        videoEl.readyState >= HTMLMediaElement.HAVE_ENOUGH_DATA &&
        videoEl.videoWidth > 0 &&
        videoEl.videoHeight > 0
      ) {
        const scale = Math.min(
          1,
          LIVE_MAX_DIM / Math.max(videoEl.videoWidth, videoEl.videoHeight)
        );
        const w = Math.max(1, Math.round(videoEl.videoWidth * scale));
        const h = Math.max(1, Math.round(videoEl.videoHeight * scale));
        const ctx = getCanvasContext(w, h);
        if (ctx) {
          ctx.drawImage(videoEl, 0, 0, w, h);
          const imageData = ctx.getImageData(0, 0, w, h);
          const code = jsQR(imageData.data, imageData.width, imageData.height, {
            inversionAttempts: "dontInvert"
          });
          if (code?.data && handleDecodedText(code.data)) {
            return;
          }
        }
      }
    }

    rafId = requestAnimationFrame(scanLiveFrame);
  }

  async function startCamera(): Promise<void> {
    stopCamera();
    statusError = "";
    nonPairingHint = "";
    cameraState = "starting";

    if (
      typeof navigator === "undefined" ||
      !navigator.mediaDevices ||
      typeof navigator.mediaDevices.getUserMedia !== "function"
    ) {
      cameraState = "error";
      statusError =
        "La cámara en vivo no está disponible en este WebView. Usa el botón de foto/imagen abajo.";
      return;
    }

    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        video: { facingMode: { ideal: "environment" } },
        audio: false
      });

      if (destroyed) {
        for (const track of stream.getTracks()) {
          track.stop();
        }
        return;
      }

      mediaStream = stream;
      if (videoEl) {
        videoEl.srcObject = stream;
        await videoEl.play();
      }
      if (destroyed) {
        stopCamera();
        return;
      }
      cameraState = "active";
      lastScanMs = 0;
      rafId = requestAnimationFrame(scanLiveFrame);
    } catch {
      if (destroyed) return;
      stopCamera();
      cameraState = "error";
      statusError =
        "No se pudo abrir la cámara en vivo (permiso denegado o bloqueado). Puedes capturar una foto con el botón inferior.";
    }
  }

  async function decodeImageFile(file: File): Promise<string | null> {
    if (typeof createImageBitmap === "function") {
      const bitmap = await createImageBitmap(file);
      try {
        const scale = Math.min(1, PHOTO_MAX_DIM / Math.max(bitmap.width, bitmap.height));
        const w = Math.max(1, Math.round(bitmap.width * scale));
        const h = Math.max(1, Math.round(bitmap.height * scale));
        const ctx = getCanvasContext(w, h);
        if (!ctx) return null;
        ctx.drawImage(bitmap, 0, 0, w, h);
        const imgData = ctx.getImageData(0, 0, w, h);
        const code = jsQR(imgData.data, imgData.width, imgData.height, {
          inversionAttempts: "attemptBoth"
        });
        return code?.data ?? null;
      } finally {
        bitmap.close();
      }
    }

    const objectUrl = URL.createObjectURL(file);
    try {
      const img = await new Promise<HTMLImageElement>((resolve, reject) => {
        const el = new Image();
        el.onload = () => resolve(el);
        el.onerror = () => reject(new Error("No se pudo leer la imagen"));
        el.src = objectUrl;
      });
      const scale = Math.min(
        1,
        PHOTO_MAX_DIM / Math.max(img.naturalWidth || 1, img.naturalHeight || 1)
      );
      const w = Math.max(1, Math.round((img.naturalWidth || 1) * scale));
      const h = Math.max(1, Math.round((img.naturalHeight || 1) * scale));
      const ctx = getCanvasContext(w, h);
      if (!ctx) return null;
      ctx.drawImage(img, 0, 0, w, h);
      const imgData = ctx.getImageData(0, 0, w, h);
      const code = jsQR(imgData.data, imgData.width, imgData.height, {
        inversionAttempts: "attemptBoth"
      });
      return code?.data ?? null;
    } finally {
      URL.revokeObjectURL(objectUrl);
    }
  }

  async function handleFileChange(e: Event): Promise<void> {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;

    isProcessingPhoto = true;
    statusError = "";
    nonPairingHint = "";
    try {
      const decoded = await decodeImageFile(file);
      if (!decoded) {
        statusError = "No se encontró ningún código QR legible en la imagen seleccionada.";
        return;
      }
      if (!handleDecodedText(decoded)) {
        statusError = "El código QR de la imagen no es un enlace de emparejamiento de SnapStream.";
      }
    } catch {
      statusError = "No se pudo procesar la imagen seleccionada.";
    } finally {
      isProcessingPhoto = false;
    }
  }

  function handleClose(): void {
    stopCamera();
    onclose();
  }

  onMount(() => {
    destroyed = false;
    void startCamera();
    return () => {
      destroyed = true;
      stopCamera();
    };
  });
</script>

<div class="rounded-xl border border-indigo-400/35 bg-[#090b11] p-3 space-y-3">
  <div class="flex items-center justify-between gap-2">
    <div class="inline-flex items-center gap-1.5 text-xs font-semibold text-indigo-100">
      <Camera class="w-4 h-4 text-indigo-300" />
      <span>Escanear código QR</span>
    </div>
    <button
      type="button"
      onclick={handleClose}
      aria-label="Cerrar escáner QR"
      class="rounded-lg p-1 text-[#a1a1aa] hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
    >
      <X class="w-4 h-4" />
    </button>
  </div>

  <!-- Live camera viewfinder -->
  <div class="relative aspect-video w-full overflow-hidden rounded-xl border border-white/10 bg-[#06080d]">
    <video
      bind:this={videoEl}
      playsinline
      muted
      autoplay
      class={`h-full w-full object-cover transition-opacity ${
        cameraState === "active" ? "opacity-100" : "opacity-0"
      }`}
    ></video>

    {#if cameraState === "active"}
      <!-- Obsidian Viewfinder Frame -->
      <div class="pointer-events-none absolute inset-0 flex items-center justify-center">
        <div class="relative h-36 w-36 sm:h-40 sm:w-40">
          <span class="absolute left-0 top-0 h-5 w-5 rounded-tl-lg border-l-2 border-t-2 border-indigo-400"></span>
          <span class="absolute right-0 top-0 h-5 w-5 rounded-tr-lg border-r-2 border-t-2 border-indigo-400"></span>
          <span class="absolute bottom-0 left-0 h-5 w-5 rounded-bl-lg border-b-2 border-l-2 border-indigo-400"></span>
          <span class="absolute bottom-0 right-0 h-5 w-5 rounded-br-lg border-b-2 border-r-2 border-indigo-400"></span>
        </div>
      </div>
      <div class="pointer-events-none absolute bottom-2 left-1/2 -translate-x-1/2 rounded-full border border-white/10 bg-[#090b11]/85 px-2.5 py-0.5 text-[11px] text-[#e4e4e7] backdrop-blur-xs whitespace-nowrap">
        Apunta al QR de Servidor LAN en tu PC
      </div>
    {:else if cameraState === "starting"}
      <div class="absolute inset-0 flex flex-col items-center justify-center gap-2 text-xs text-[#a1a1aa]">
        <Loader2 class="w-5 h-5 animate-spin text-indigo-300" />
        <span>Iniciando cámara…</span>
      </div>
    {:else}
      <div class="absolute inset-0 flex flex-col items-center justify-center gap-2 px-4 text-center">
        <Camera class="w-6 h-6 text-[#94a3b8]" />
        <p class="text-[11px] text-[#a1a1aa] leading-snug max-w-xs">
          Cámara en vivo no disponible. Usa la captura nativa o elige una imagen con el QR.
        </p>
        <button
          type="button"
          onclick={() => void startCamera()}
          class="inline-flex items-center gap-1 rounded-lg border border-white/12 bg-white/6 hover:bg-white/12 px-2.5 py-1 text-[11px] font-medium text-[#e4e4e7] transition-colors cursor-pointer"
        >
          <RefreshCw class="w-3 h-3" />
          <span>Reintentar cámara</span>
        </button>
      </div>
    {/if}
  </div>

  {#if statusError}
    <div class="flex items-start gap-2 rounded-lg border border-rose-500/35 bg-rose-500/10 px-2.5 py-2 text-[11px] text-rose-200">
      <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-rose-400 mt-0.5" />
      <span>{statusError}</span>
    </div>
  {:else if nonPairingHint}
    <div class="flex items-start gap-2 rounded-lg border border-amber-500/35 bg-amber-500/10 px-2.5 py-2 text-[11px] text-amber-200">
      <AlertTriangle class="w-3.5 h-3.5 shrink-0 text-amber-400 mt-0.5" />
      <span>{nonPairingHint}</span>
    </div>
  {/if}

  <!-- Native camera / photo fallback (always reliable on Android WebView) -->
  <div class="flex flex-wrap items-center justify-between gap-2">
    <input
      bind:this={fileInputEl}
      type="file"
      accept="image/*"
      capture="environment"
      onchange={handleFileChange}
      class="sr-only"
      aria-label="Seleccionar o capturar foto de código QR"
    />
    <button
      type="button"
      onclick={() => fileInputEl?.click()}
      disabled={isProcessingPhoto}
      class="flex-1 inline-flex items-center justify-center gap-1.5 rounded-lg border border-indigo-400/35 bg-indigo-500/15 hover:bg-indigo-500/25 px-3 py-2 text-xs font-medium text-indigo-100 transition-colors cursor-pointer disabled:opacity-50"
    >
      {#if isProcessingPhoto}
        <Loader2 class="w-3.5 h-3.5 animate-spin" />
        <span>Analizando imagen…</span>
      {:else}
        <ImagePlus class="w-3.5 h-3.5" />
        <span>Usar cámara nativa / imagen</span>
      {/if}
    </button>
  </div>
</div>
