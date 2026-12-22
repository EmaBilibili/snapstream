<script lang="ts">
  import type { Snippet } from "svelte";
  import "../app.css";

  interface Props {
    children: Snippet;
  }

  let { children }: Props = $props();
</script>

<div class="min-h-screen bg-[#090b11] text-[#e4e4e7] flex flex-col antialiased selection:bg-indigo-500/40 selection:text-white">
  {@render children()}
</div>
