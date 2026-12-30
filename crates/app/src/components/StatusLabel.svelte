<script lang="ts">
  // Safety level or Stale capsule with its pixel icon.
  import type { Safety } from "../lib/api";
  import type { IconName } from "../lib/pixel-icons";
  import PixelIcon from "./PixelIcon.svelte";

  let { level, title }: { level: Safety | "stale"; title?: string } = $props();

  const LABEL: Record<Safety | "stale", [string, IconName]> = {
    safe: ["Safe", "shield"],
    review: ["Review", "warning"],
    keep: ["Keep", "lock"],
    stale: ["Stale", "clock"],
  };
  const [text, icon] = $derived(LABEL[level]);
</script>

<span class="capsule {level}" {title} {...{ "aria-description": title }}><PixelIcon name={icon} size={12} />{text}</span>
