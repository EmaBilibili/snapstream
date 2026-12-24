<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { Link2 } from "lucide-svelte";
  import ActiveStrip from "$lib/components/ActiveStrip.svelte";
  import DiscoverPanel from "$lib/components/DiscoverPanel.svelte";
  import DownloadQueue from "$lib/components/DownloadQueue.svelte";
  import SearchPanel from "$lib/components/SearchPanel.svelte";
  import Sidebar, { type NavTab } from "$lib/components/Sidebar.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import UrlInspector from "$lib/components/UrlInspector.svelte";
  import RemoteConfigModal from "$lib/components/modals/RemoteConfigModal.svelte";
  import ServerInfoModal from "$lib/components/modals/ServerInfoModal.svelte";
  import ShareTargetModal from "$lib/components/modals/ShareTargetModal.svelte";
  import UpdateModal from "$lib/components/modals/UpdateModal.svelte";
  import { discover } from "$lib/state/discover.svelte";
  import { downloads } from "$lib/state/downloads.svelte";
  import { media } from "$lib/state/media.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import { updater } from "$lib/state/updater.svelte";
  import type { AndroidSharePayload } from "$lib/types";
  import {
    consumePendingAndroidPairingUri,
    consumePendingAndroidShare,
    deriveSharedTitle,
    parseAndroidPairingInput,
    parseAndroidShareInput
  } from "$lib/utils/androidBridge";
  import { isHttpUrl } from "$lib/utils/format";

  let activeTab = $state<NavTab>("url");
  let showRemoteModal = $state(false);
  let showServerModal = $state(false);
  let pendingShare = $state<AndroidSharePayload | null>(null);
  let incomingPairingUri = $state<string | null>(null);
  let isDraggingUrl = $state(false);
  let dragDepth = 0;

  function extractDroppedUrl(dt: DataTransfer | null): string | null {
    if (!dt) return null;
    const uriList = dt.getData("text/uri-list");
    if (uriList) {
      for (const rawLine of uriList.split(/\r?\n/)) {
        const line = rawLine.trim();
        if (!line || line.startsWith("#")) continue;
        if (isHttpUrl(line)) return line;
      }
    }
    const plain = dt.getData("text/plain").trim();
    if (plain) {
      if (isHttpUrl(plain)) return plain;
      const match = /https?:\/\/[^\s"'<>]+/i.exec(plain);
      if (match && isHttpUrl(match[0])) return match[0];
    }
    return null;
  }

  function handleDragEnter(e: DragEvent) {
    e.preventDefault();
    dragDepth += 1;
    isDraggingUrl = true;
  }

  function handleDragOver(e: DragEvent) {
    e.preventDefault();
    if (e.dataTransfer) {
      e.dataTransfer.dropEffect = "copy";
    }
    isDraggingUrl = true;
  }

  function handleDragLeave(e: DragEvent) {
    e.preventDefault();
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) {
      isDraggingUrl = false;
    }
  }

  function handleDrop(e: DragEvent) {
    e.preventDefault();
    dragDepth = 0;
    isDraggingUrl = false;
    const droppedUrl = extractDroppedUrl(e.dataTransfer);
    if (droppedUrl) {
      activeTab = "url";
      void media.inspectUrl(droppedUrl);
    } else if (e.dataTransfer && (e.dataTransfer.getData("text/plain") || e.dataTransfer.getData("text/uri-list"))) {
      toast.warning("Suelta un enlace http(s) válido para inspeccionar");
    }
  }

  async function pickFolder() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Seleccionar carpeta de descargas"
      });
      if (typeof selected === "string" && selected.trim()) {
        settings.setDownloadDir(selected);
        void media.recheckCurrentLibrary();
      }
    } catch {
      toast.warning("No se pudo abrir el selector de carpetas");
    }
  }

  function handleInspectFromSearch(url: string) {
    activeTab = "url";
    void media.inspectUrl(url);
  }

  function handleSearchAlternative(title: string) {
    const clean = title.replace(/^\[.*?\]\s*/, "").trim();
    activeTab = "search";
    void media.search(clean);
  }

  async function enqueueSharedAudioToPc(payload: AndroidSharePayload): Promise<void> {
    const res = await downloads.enqueueDownload({
      url: payload.url,
      title: deriveSharedTitle(payload),
      thumbnail: null,
      mode: "audio",
      quality: media.preferredAudioFormat,
      target: "remote"
    });
    pendingShare = null;
    if (res.needsConfig) {
      showRemoteModal = true;
    }
  }

  function handleIncomingAndroidShare(payload: AndroidSharePayload): void {
    if (settings.autoSendSharedUrl && settings.hasRemoteConfig) {
      void enqueueSharedAudioToPc(payload);
      return;
    }
    pendingShare = payload;
  }

  function handleInspectSharedPayload(payload: AndroidSharePayload): void {
    pendingShare = null;
    activeTab = "url";
    media.urlInput = payload.url;
    void media.inspectUrl(payload.url);
  }

  function handleIncomingAndroidPairing(uri: string): void {
    incomingPairingUri = uri;
    showRemoteModal = true;
  }

  onMount(() => {
    downloads.setOnTrackFinished((url, matchedFile) => {
      media.markFinishedByUrl(url, matchedFile);
      discover.markDownloadedByUrl(url);
    });

    media.setOnPlaylistDispatched(() => {
      void discover.dismissActiveContext();
    });

    media.setOnContextCleared(() => {
      discover.clearDiscoverContext();
    });

    const handleAndroidShareEvent = (e: Event) => {
      const detail = e instanceof CustomEvent ? (e.detail as unknown) : null;
      const parsed = parseAndroidShareInput(detail);
      if (parsed) {
        handleIncomingAndroidShare(parsed);
      }
    };

    const handleAndroidPairEvent = (e: Event) => {
      const detail = e instanceof CustomEvent ? (e.detail as unknown) : null;
      const uri = parseAndroidPairingInput(detail);
      if (uri) {
        handleIncomingAndroidPairing(uri);
      }
    };

    window.addEventListener("snapstream-android-share", handleAndroidShareEvent);
    window.addEventListener("snapstream-android-pair", handleAndroidPairEvent);

    void Promise.allSettled([settings.init(), downloads.init(), updater.init()]).then(() => {
      const pendingPair = consumePendingAndroidPairingUri();
      if (pendingPair) {
        handleIncomingAndroidPairing(pendingPair);
      }
      const initialShare = consumePendingAndroidShare();
      if (initialShare) {
        handleIncomingAndroidShare(initialShare);
      }
      void updater.check(false, settings.environment?.os);
      void discover.init();
    });

    const handleKeydown = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      if (e.key === "1") {
        e.preventDefault();
        activeTab = "url";
      } else if (e.key === "2") {
        e.preventDefault();
        activeTab = "search";
      } else if (e.key === "3") {
        e.preventDefault();
        activeTab = "queue";
      } else if (e.key === "4") {
        e.preventDefault();
        activeTab = "discover";
      }
    };

    window.addEventListener("keydown", handleKeydown);

    return () => {
      window.removeEventListener("keydown", handleKeydown);
      window.removeEventListener("snapstream-android-share", handleAndroidShareEvent);
      window.removeEventListener("snapstream-android-pair", handleAndroidPairEvent);
      downloads.destroy();
      toast.destroy();
    };
  });
</script>

<div
  role="application"
  aria-label="SnapStream"
  ondragenter={handleDragEnter}
  ondragover={handleDragOver}
  ondragleave={handleDragLeave}
  ondrop={handleDrop}
  class="relative flex min-h-screen flex-col min-[860px]:flex-row bg-[#090b11] text-[#e4e4e7]"
>
  <Sidebar
    {activeTab}
    ontabchange={(tab) => (activeTab = tab)}
    onpickfolder={pickFolder}
    onopenremote={() => (showRemoteModal = true)}
    onopenserver={() => (showServerModal = true)}
    oncheckupdate={() => updater.check(true, settings.environment?.os)}
  />

  <main class="flex-1 min-w-0 flex flex-col">
    <div class="flex-1 w-full max-w-5xl mx-auto px-4 sm:px-6 lg:px-8 py-5 sm:py-7 space-y-5">
      {#if activeTab === "url"}
        <UrlInspector
          onpickfolder={pickFolder}
          onopenremote={() => (showRemoteModal = true)}
          onredirectsearch={() => (activeTab = "search")}
        />
      {:else if activeTab === "search"}
        <SearchPanel
          onopenremote={() => (showRemoteModal = true)}
          oninspect={handleInspectFromSearch}
        />
      {:else if activeTab === "discover"}
        <DiscoverPanel
          onopenurl={() => (activeTab = "url")}
          onopenremote={() => (showRemoteModal = true)}
        />
      {:else}
        <DownloadQueue
          onsearchalternative={handleSearchAlternative}
          ongotourl={() => (activeTab = "url")}
        />
      {/if}

      {#if activeTab !== "queue"}
        <ActiveStrip onopenqueue={() => (activeTab = "queue")} />
      {/if}
    </div>
  </main>

  {#if isDraggingUrl}
    <div
      class="pointer-events-none fixed inset-0 z-50 flex items-center justify-center bg-[#090b11]/82 backdrop-blur-sm p-6"
      aria-hidden="true"
    >
      <div class="flex flex-col items-center gap-3 rounded-2xl border-2 border-dashed border-indigo-400/60 bg-[#111524]/95 px-8 py-7 text-center shadow-2xl shadow-indigo-950/60">
        <div class="flex h-12 w-12 items-center justify-center rounded-2xl border border-indigo-400/35 bg-indigo-500/20 text-indigo-200">
          <Link2 class="w-6 h-6" />
        </div>
        <div class="space-y-1">
          <div class="text-sm font-semibold text-[#f4f4f5]">
            Suelta el enlace para inspeccionar
          </div>
          <div class="text-xs text-[#a1a1aa]">
            YouTube, YouTube Music, Spotify, Apple Music, Instagram, TikTok, X o imagen directa
          </div>
        </div>
      </div>
    </div>
  {/if}
</div>

<ServerInfoModal open={showServerModal} onclose={() => (showServerModal = false)} />

<RemoteConfigModal
  open={showRemoteModal}
  {incomingPairingUri}
  onpairingconsumed={() => (incomingPairingUri = null)}
  onclose={() => {
    showRemoteModal = false;
    incomingPairingUri = null;
  }}
  onsaved={() => void media.recheckCurrentLibrary()}
/>

<ShareTargetModal
  open={pendingShare !== null}
  share={pendingShare}
  onclose={() => (pendingShare = null)}
  onsendtopc={enqueueSharedAudioToPc}
  oninspect={handleInspectSharedPayload}
/>

<UpdateModal />

<Toast />
