<script lang="ts">
  // macOS only: without Full Disk Access, scans silently skip protected folders. Explain and link.
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { checkFullDiskAccess, isTauri } from "../lib/api";

  const SETTINGS_URL = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";
  const mac = navigator.userAgent.includes("Mac");
  const DISMISSED = "vixist.fdaDismissed";
  let missing = $state(false);
  let dismissed = $state(localStorage.getItem(DISMISSED) === "1");

  const check = async () => (missing = mac && !(await checkFullDiskAccess().catch(() => true)));
  function dismiss() {
    dismissed = true;
    localStorage.setItem(DISMISSED, "1");
  }
  onMount(() => {
    check();
    // Re-check when the user comes back from System Settings.
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  });
</script>

{#if missing && !dismissed}
  <div class="banner" role="region" aria-label="Full Disk Access">
    <strong>Vixist does not have Full Disk Access.</strong>
    <p>Some folders (Library, Mail, other apps' containers) are skipped, so sizes may be incomplete.</p>
    <ol>
      <li>Open System Settings, Privacy &amp; Security, Full Disk Access.</li>
      <li>Turn on Vixist (use + to add it if it is not listed).</li>
      <li>Quit and reopen Vixist, then scan again.</li>
    </ol>
    <div class="actions">
      <button
        class="primary"
        onclick={() => (isTauri ? openUrl(SETTINGS_URL) : console.info("[mock] open", SETTINGS_URL))}
      >
        Open System Settings
      </button>
      <button onclick={dismiss}>Dismiss</button>
    </div>
  </div>
{/if}

<style>
  .banner {
    margin-bottom: 16px;
    padding: 12px 14px;
    border: 1px solid color-mix(in srgb, var(--accent) 50%, var(--border));
    border-left: 3px solid var(--accent);
    border-radius: var(--radius);
    background: var(--accent-soft);
  }
  p,
  ol {
    margin: 4px 0;
  }
  ol {
    padding-left: 20px;
  }
  .actions {
    display: flex;
    gap: 8px;
    margin-top: 8px;
  }
</style>
