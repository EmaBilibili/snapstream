<script lang="ts">
  import type { Snippet } from "svelte";
  import { X } from "lucide-svelte";

  interface Props {
    open: boolean;
    title: string;
    subtitle?: string;
    maxWidthClass?: string;
    onclose: () => void;
    icon?: Snippet;
    children: Snippet;
    footer?: Snippet;
  }

  let {
    open,
    title,
    subtitle,
    maxWidthClass = "max-w-lg",
    onclose,
    icon,
    children,
    footer
  }: Props = $props();

  const uid = Math.random().toString(36).slice(2, 8);
  const titleId = `modal-title-${uid}`;
  const descId = `modal-desc-${uid}`;

  let dialogEl = $state<HTMLDivElement | null>(null);
  let previouslyFocused: HTMLElement | null = null;
  let pointerStartedOnBackdrop = false;

  $effect(() => {
    if (!open) return;

    previouslyFocused =
      typeof document !== "undefined" && document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;

    const handleKeydown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        onclose();
        return;
      }
      if (e.key === "Tab" && dialogEl) {
        const focusable = Array.from(
          dialogEl.querySelectorAll<HTMLElement>(
            'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
          )
        );
        if (focusable.length === 0) return;
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        if (e.shiftKey && document.activeElement === first) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && document.activeElement === last) {
          e.preventDefault();
          first.focus();
        }
      }
    };

    window.addEventListener("keydown", handleKeydown);
    queueMicrotask(() => {
      const firstInput = dialogEl?.querySelector<HTMLElement>(
        "input:not([disabled]), button:not([data-modal-close]):not([disabled])"
      );
      (firstInput ?? dialogEl)?.focus();
    });

    return () => {
      window.removeEventListener("keydown", handleKeydown);
      if (previouslyFocused && typeof previouslyFocused.focus === "function") {
        previouslyFocused.focus();
      }
    };
  });
</script>

{#if open}
  <div
    role="presentation"
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4 backdrop-blur-sm"
    onmousedown={(e) => {
      pointerStartedOnBackdrop = e.target === e.currentTarget;
    }}
    onclick={(e) => {
      if (pointerStartedOnBackdrop && e.target === e.currentTarget) {
        onclose();
      }
      pointerStartedOnBackdrop = false;
    }}
  >
    <div
      bind:this={dialogEl}
      role="dialog"
      aria-modal="true"
      aria-labelledby={titleId}
      aria-describedby={subtitle ? descId : undefined}
      tabindex="-1"
      class={`relative w-full ${maxWidthClass} rounded-2xl border border-white/12 bg-[#11141e] shadow-2xl shadow-black/70 outline-none flex flex-col max-h-[90vh] overflow-hidden`}
    >
      <div class="flex items-start justify-between gap-3 border-b border-white/8 px-5 py-4">
        <div class="flex items-center gap-3 min-w-0">
          {#if icon}
            {@render icon()}
          {/if}
          <div class="min-w-0">
            <h2 id={titleId} class="text-sm font-semibold text-[#f4f4f5] leading-snug">
              {title}
            </h2>
            {#if subtitle}
              <p id={descId} class="text-xs text-[#a1a1aa] mt-0.5 leading-snug">
                {subtitle}
              </p>
            {/if}
          </div>
        </div>
        <button
          type="button"
          data-modal-close
          onclick={onclose}
          aria-label="Cerrar diálogo"
          class="rounded-lg p-1.5 text-[#a1a1aa] hover:bg-white/8 hover:text-white transition-colors cursor-pointer shrink-0"
        >
          <X class="w-4 h-4" />
        </button>
      </div>

      <div class="flex-1 overflow-y-auto px-5 py-4 space-y-4">
        {@render children()}
      </div>

      {#if footer}
        <div class="flex items-center justify-end gap-2 border-t border-white/8 bg-[#0c0f17]/70 px-5 py-3.5">
          {@render footer()}
        </div>
      {/if}
    </div>
  </div>
{/if}
