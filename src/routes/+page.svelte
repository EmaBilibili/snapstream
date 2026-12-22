<script lang="ts">
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import ActiveStrip from "$lib/components/ActiveStrip.svelte";
  import DownloadQueue from "$lib/components/DownloadQueue.svelte";
  import SearchPanel from "$lib/components/SearchPanel.svelte";
  import Sidebar, { type NavTab } from "$lib/components/Sidebar.svelte";
  import Toast from "$lib/components/Toast.svelte";
  import UrlInspector from "$lib/components/UrlInspector.svelte";
  import RemoteConfigModal from "$lib/components/modals/RemoteConfigModal.svelte";
  import ServerInfoModal from "$lib/components/modals/ServerInfoModal.svelte";
  import UpdateModal from "$lib/components/modals/UpdateModal.svelte";
  import { downloads } from "$lib/state/downloads.svelte";
  import { media } from "$lib/state/media.svelte";
  import { settings } from "$lib/state/settings.svelte";
  import { toast } from "$lib/state/toast.svelte";
  import { updater } from "$lib/state/updater.svelte";

  let activeTab = $state<NavTab>("url");
  let showRemoteModal = $state(false);
  let showServerModal = $state(false);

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

  onMount(() => {
    downloads.setOnTrackFinished((url, matchedFile) => {
      media.markFinishedByUrl(url, matchedFile);
    });

    void Promise.allSettled([settings.init(), downloads.init(), updater.init()]).then(() => {
      void updater.check(false, settings.environment?.os);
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
      }
    };

    window.addEventListener("keydown", handleKeydown);

    return () => {
      window.removeEventListener("keydown", handleKeydown);
      downloads.destroy();
      toast.destroy();
    };
  });
</script>

<div class="flex min-h-screen flex-col min-[860px]:flex-row bg-[#090b11] text-[#e4e4e7]">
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
</div>

<ServerInfoModal open={showServerModal} onclose={() => (showServerModal = false)} />

<RemoteConfigModal
  open={showRemoteModal}
  onclose={() => (showRemoteModal = false)}
  onsaved={() => void media.recheckCurrentLibrary()}
/>

<UpdateModal />

<Toast />
