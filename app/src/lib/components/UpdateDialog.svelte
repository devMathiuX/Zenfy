<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { app } from "../state.svelte";
  import type { UpdateInfo } from "../update";
  import Dialog from "./Dialog.svelte";

  let { update }: { update: UpdateInfo } = $props();
  let busy = $state(false);
  // Download progress from 0 to 1; null while the size is unknown.
  let progress = $state<number | null>(null);
  const current = $derived(app.me?.version ?? "");

  function later() {
    if (!busy) app.update = null;
  }

  async function go() {
    if (update.url) {
      app.update = null;
      await openUrl(update.url);
      return;
    }
    if (!update.install) return;
    busy = true;
    try {
      await update.install((p) => (progress = p));
    } catch {
      busy = false;
      app.update = null;
      app.showToast(app.t("updateFailed"));
    }
  }
</script>

<Dialog title={app.t("updateTitle", { version: update.version })} onclose={later}>
  <p class="muted">
    {app.t(update.url ? "updateBodyMobile" : "updateBody", { current })}
  </p>
  {#if update.notes}
    <pre class="notes">{update.notes.slice(0, 1200)}</pre>
  {/if}
  {#if busy}
    <p class="muted" role="status">{app.t("updating")}</p>
    <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={progress === null ? undefined : Math.round(progress * 100)}>
      <span class:unknown={progress === null} style:width={progress === null ? "30%" : `${progress * 100}%`}></span>
    </div>
  {/if}
  <div class="actions">
    <button disabled={busy} onclick={later}>{app.t("updateLater")}</button>
    <button class="primary" disabled={busy} onclick={go}>
      {app.t(update.url ? "updateDownload" : "updateNow")}
    </button>
  </div>
</Dialog>

<style>
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1rem;
  }
  .notes {
    font: inherit;
    font-size: 0.9rem;
    white-space: pre-wrap;
    max-height: 180px;
    overflow: auto;
    background: color-mix(in srgb, var(--zen-mist) 25%, transparent);
    border-radius: 10px;
    padding: 0.6rem 0.75rem;
    margin: 0.75rem 0;
  }
  .bar {
    height: 6px;
    border-radius: 999px;
    background: var(--border);
    overflow: hidden;
    margin: 0.5rem 0 0.25rem;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--zen-jade);
    transition: width 200ms var(--ease);
  }
  .bar span.unknown {
    animation: slide 1.4s var(--ease) infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span.unknown {
      animation: none;
    }
  }
</style>
