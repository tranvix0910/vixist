<script lang="ts">
  // macOS Settings-style badge: a tinted rounded square with a white glyph. The glyph is
  // the tool's own mark when we have one, otherwise a neutral Lucide icon.
  import { providerStyle } from "../lib/providers";
  import { BRAND_PATHS } from "../lib/brand-icons";

  let { provider, size = 20 }: { provider: string; size?: number } = $props();
  const s = $derived(providerStyle(provider));
  const Icon = $derived(s.icon);
  const brand = $derived(BRAND_PATHS[provider]);
  // Brand marks are filled 24x24 glyphs that run edge to edge; draw them a little smaller
  // than the stroked Lucide icons so both read at the same optical size.
  const glyph = $derived(Math.round(size * (brand ? 0.56 : 0.62)));
</script>

<span
  class="badge"
  style:--c={s.color}
  style:width="{size}px"
  style:height="{size}px"
  style:border-radius="{Math.round(size * 0.28)}px"
  aria-hidden="true"
>
  {#if brand}
    <svg viewBox="0 0 24 24" width={glyph} height={glyph} fill="currentColor"><path d={brand} /></svg>
  {:else}
    <Icon size={glyph} strokeWidth={2} />
  {/if}
</span>

<style>
  .badge {
    display: inline-grid;
    place-items: center;
    flex: none;
    color: #fff;
    background: linear-gradient(180deg, color-mix(in srgb, var(--c) 82%, #fff), var(--c));
    box-shadow:
      inset 0 0 0 0.5px rgb(0 0 0 / 12%),
      0 0.5px 1px rgb(0 0 0 / 12%);
  }
</style>
