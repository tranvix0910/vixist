<script lang="ts">
  // macOS only: without Full Disk Access, scans silently skip protected folders. Explain and link.
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import ShieldAlert from "@lucide/svelte/icons/shield-exclamation-point";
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
  <div class="banner card" role="region" aria-label="Full Disk Access">
    <span class="icon"><ShieldAlert size={20} /></span>
    <div class="body">
      <strong>Vixist does not have Full Disk Access</strong>
      <p class="muted">Some folders (Library, Mail, other apps' containers) are skipped, so sizes may be incomplete.</p>
      <ol class="muted">
        <li>Open System Settings, Privacy &amp; Security, Full Disk Access.</li>
        <li>Turn on Vixist (use + to add it if it is not listed).</li>
        <li>Quit and reopen Vixist, then scan again.</li>
      </ol>
    </div>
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
    display: flex;
    gap: 12px;
    align-items: flex-start;
    flex: none;
    margin-bottom: 16px;
    padding: 14px 16px;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    flex: none;
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  p {
    margin: 2px 0 4px;
  }
  ol {
    margin: 0;
    padding-left: 18px;
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
</style>
