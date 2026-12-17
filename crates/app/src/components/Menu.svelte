<script lang="ts" module>
  export type MenuItem =
    | { separator: true }
    | { heading: string; separator?: false; label?: undefined }
    | {
        separator?: false;
        label: string;
        onselect: () => void;
        checked?: boolean;
        danger?: boolean;
        disabled?: boolean;
        /** Leave the menu open after selecting (multi-select filters). */
        keep?: boolean;
      };
</script>

<script lang="ts">
  // Glass popover menu at a fixed point (context menu or under a toolbar button).
  // Arrow keys move, Enter/Space activate, Escape or an outside click closes.
  import { onMount } from "svelte";
  import Check from "@lucide/svelte/icons/check";

  let {
    x,
    y,
    items,
    label,
    onclose,
  }: { x: number; y: number; items: MenuItem[]; label: string; onclose: () => void } = $props();

  let el: HTMLDivElement;
  let left = $state(0);
  let top = $state(0);
  const checkable = $derived(items.some((i) => !i.separator && i.label !== undefined && i.checked !== undefined));

  const buttons = () => [...el.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];

  onMount(() => {
    // Keep the menu inside the window.
    const r = el.getBoundingClientRect();
    left = Math.max(8, Math.min(x, innerWidth - r.width - 8));
    top = Math.max(8, Math.min(y, innerHeight - r.height - 8));
    const opener = document.activeElement as HTMLElement | null;
    buttons()[0]?.focus();
    const away = (e: Event) => !el.contains(e.target as Node) && onclose();
    addEventListener("pointerdown", away, true);
    addEventListener("blur", onclose);
    addEventListener("resize", onclose);
    return () => {
      removeEventListener("pointerdown", away, true);
      removeEventListener("blur", onclose);
      removeEventListener("resize", onclose);
      opener?.focus?.();
    };
  });

  function keydown(e: KeyboardEvent) {
    const bs = buttons();
    const i = bs.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      onclose();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      bs[(i + (e.key === "ArrowDown" ? 1 : bs.length - 1)) % bs.length]?.focus();
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      bs[e.key === "Home" ? 0 : bs.length - 1]?.focus();
    }
  }
</script>

<div
  bind:this={el}
  class="menu glass"
  role="menu"
  aria-label={label}
  tabindex="-1"
  style:left="{left}px"
  style:top="{top}px"
  onkeydown={keydown}
  oncontextmenu={(e) => e.preventDefault()}
>
  {#each items as item}
    {#if item.separator}
      <div class="sep" role="separator"></div>
    {:else if item.label === undefined}
      <div class="heading" role="presentation">{item.heading}</div>
    {:else}
      <button
        role={item.checked === undefined ? "menuitem" : "menuitemcheckbox"}
        aria-checked={item.checked}
        class:danger-text={item.danger}
        disabled={item.disabled}
        onclick={() => {
          if (!item.keep) onclose();
          item.onselect();
        }}
      >
        {#if checkable}<span class="check">{#if item.checked}<Check size={13} strokeWidth={2.25} />{/if}</span>{/if}
        {item.label}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 100;
    min-width: 200px;
    padding: 5px;
    border-radius: 12px;
    background: var(--glass-bg-strong);
    animation: pop var(--t-fast) var(--ease);
    outline: none;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
  }
  .heading {
    padding: 4px 10px 2px 8px;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-secondary);
  }
  button {
    display: flex;
    justify-content: flex-start;
    gap: 6px;
    width: 100%;
    height: 24px;
    padding: 0 10px 0 8px;
    border-radius: 6px;
    background: transparent;
    box-shadow: none;
    font-weight: 400;
  }
  button:hover:not(:disabled),
  button:focus {
    background: var(--accent-fill);
    color: #fff;
    outline: none;
  }
  button:active:not(:disabled) {
    transform: none;
  }
  .danger-text {
    color: var(--danger);
  }
  .check {
    display: grid;
    place-items: center;
    width: 14px;
  }
  .sep {
    height: 0.5px;
    margin: 5px 8px;
    background: var(--separator-strong);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
</style>
