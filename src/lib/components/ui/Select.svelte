<script lang="ts">
  import { Check, ChevronDown } from "lucide-svelte";

  export interface SelectOption {
    value: string;
    label: string;
    hint?: string;
  }

  interface Props {
    value: string;
    options: SelectOption[];
    ariaLabel: string;
    disabled?: boolean;
    onchange: (value: string) => void;
  }

  let { value, options, ariaLabel, disabled = false, onchange }: Props = $props();

  const uid = Math.random().toString(36).slice(2, 8);
  const listboxId = `select-listbox-${uid}`;

  let open = $state(false);
  let activeIndex = $state(0);
  let rootEl = $state<HTMLDivElement | null>(null);
  let buttonEl = $state<HTMLButtonElement | null>(null);

  let selectedOption = $derived(options.find((opt) => opt.value === value) ?? options[0]);

  function openMenu() {
    if (disabled) return;
    const idx = options.findIndex((opt) => opt.value === value);
    activeIndex = idx >= 0 ? idx : 0;
    open = true;
  }

  function closeMenu(returnFocus = false) {
    open = false;
    if (returnFocus) buttonEl?.focus();
  }

  function selectIndex(idx: number) {
    const opt = options[idx];
    if (!opt) return;
    onchange(opt.value);
    closeMenu(true);
  }

  function handleTriggerKeydown(e: KeyboardEvent) {
    if (disabled) return;
    if (!open) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        openMenu();
      }
      return;
    }

    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        activeIndex = (activeIndex + 1) % options.length;
        break;
      case "ArrowUp":
        e.preventDefault();
        activeIndex = (activeIndex - 1 + options.length) % options.length;
        break;
      case "Home":
        e.preventDefault();
        activeIndex = 0;
        break;
      case "End":
        e.preventDefault();
        activeIndex = options.length - 1;
        break;
      case "Enter":
      case " ":
        e.preventDefault();
        selectIndex(activeIndex);
        break;
      case "Escape":
      case "Tab":
        e.preventDefault();
        closeMenu(e.key === "Escape");
        break;
    }
  }

  $effect(() => {
    if (!open) return;
    const onPointerDown = (e: PointerEvent) => {
      if (rootEl && !rootEl.contains(e.target as Node)) {
        closeMenu(false);
      }
    };
    window.addEventListener("pointerdown", onPointerDown);
    return () => window.removeEventListener("pointerdown", onPointerDown);
  });
</script>

<div bind:this={rootEl} class="relative w-full">
  <button
    bind:this={buttonEl}
    type="button"
    {disabled}
    role="combobox"
    aria-label={ariaLabel}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-controls={listboxId}
    aria-activedescendant={open ? `${listboxId}-opt-${activeIndex}` : undefined}
    onclick={() => (open ? closeMenu(false) : openMenu())}
    onkeydown={handleTriggerKeydown}
    class="flex w-full items-center justify-between gap-2 rounded-xl border border-white/10 bg-[#0d1018] px-3.5 py-2.5 text-left text-xs font-medium text-[#f4f4f5] hover:border-white/20 hover:bg-[#141824] focus-visible:border-indigo-400/70 transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed"
  >
    <span class="truncate">{selectedOption?.label ?? value}</span>
    <ChevronDown
      class={`w-4 h-4 shrink-0 text-[#a1a1aa] transition-transform duration-150 ${open ? "rotate-180 text-indigo-300" : ""}`}
    />
  </button>

  {#if open}
    <ul
      id={listboxId}
      role="listbox"
      aria-label={ariaLabel}
      class="absolute left-0 right-0 top-[calc(100%+6px)] z-40 max-h-60 overflow-y-auto rounded-xl border border-white/12 bg-[#171b28] p-1.5 shadow-2xl shadow-black/70"
    >
      {#each options as opt, idx (opt.value)}
        {@const isSelected = opt.value === value}
        {@const isActive = idx === activeIndex}
        <li
          id={`${listboxId}-opt-${idx}`}
          role="option"
          aria-selected={isSelected}
          onmouseenter={() => (activeIndex = idx)}
          onmousedown={(e) => {
            e.preventDefault();
            selectIndex(idx);
          }}
          class={`flex items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-xs cursor-pointer transition-colors ${
            isSelected
              ? "bg-indigo-500/20 text-indigo-200 font-semibold"
              : isActive
                ? "bg-white/8 text-white"
                : "text-[#e4e4e7]"
          }`}
        >
          <div class="min-w-0">
            <div class="truncate">{opt.label}</div>
            {#if opt.hint}
              <div class="text-[11px] text-[#a1a1aa] truncate mt-0.5 font-tech">{opt.hint}</div>
            {/if}
          </div>
          {#if isSelected}
            <Check class="w-3.5 h-3.5 shrink-0 text-indigo-300" />
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>
