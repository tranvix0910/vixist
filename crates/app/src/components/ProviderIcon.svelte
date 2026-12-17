<script lang="ts">
  // macOS Settings-style badge: tinted rounded square with a white glyph.
  import { providerStyle } from "../lib/providers";

  let { provider, size = 20 }: { provider: string; size?: number } = $props();
  const s = $derived(providerStyle(provider));
  const Icon = $derived(s.icon);
</script>

<span
  class="badge"
  style:--c={s.color}
  style:width="{size}px"
  style:height="{size}px"
  style:border-radius="{Math.round(size * 0.28)}px"
  aria-hidden="true"
>
  <Icon size={Math.round(size * 0.62)} strokeWidth={2} />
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
