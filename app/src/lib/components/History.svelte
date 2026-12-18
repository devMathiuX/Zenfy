<script lang="ts">
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api, type HistoryEntry } from "../api";
  import { formatBytes } from "../format";
  import { itemsLabel } from "../i18n";
  import { app } from "../state.svelte";

  let entries = $state<HistoryEntry[]>([]);
  let query = $state("");

  async function load() {
    entries = await api.history();
  }

  // Reload whenever a transfer finishes.
  $effect(() => {
    void Object.values(app.transfers.sessions).filter((s) => s.status === "done" || s.status === "failed").length;
    load();
  });

  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return entries;
    return entries.filter(
      (e) => e.peerName.toLowerCase().includes(q) || e.items.some((i) => i.name.toLowerCase().includes(q)),
    );
  });

  function when(e: HistoryEntry) {
    return new Date(e.time * 1000).toLocaleString(app.lang, { dateStyle: "medium", timeStyle: "short" });
  }

  async function again(e: HistoryEntry) {
    const peer = app.peers.find((p) => p.id === e.peerId);
    if (!peer) {
      app.showToast(app.t("notNearby", { name: e.peerName }));
      return;
    }
    try {
      const session = await api.sendPaths(peer.id, e.roots);
      app.noteSend(session, peer);
      app.view = "nearby";
    } catch {
      app.showToast(app.t("fail.other"));
    }
  }

  async function clear() {
    await api.clearHistory();
    await load();
  }
</script>

<section class="history">
  <div class="bar">
    <input type="search" placeholder={app.t("search")} aria-label={app.t("search")} bind:value={query} />
    {#if entries.length > 0}
      <button onclick={clear}>{app.t("clearHistory")}</button>
    {/if}
  </div>
  {#if shown.length === 0}
    <p class="muted empty">{app.t("historyEmpty")}</p>
  {:else}
    <ul>
      {#each shown as e, i (i)}
        <li>
          <div class="top">
            <strong>{app.t(e.direction === "sent" ? "sentTo" : "receivedFrom", { name: e.peerName || app.t("someone") })}</strong>
            <span class="muted">{when(e)}</span>
          </div>
          <p class="items">
            {e.items.slice(0, 3).map((i) => i.name.split("/").pop()).join(", ")}{e.itemCount > 3 ? "…" : ""}
          </p>
          <p class="muted">
            {itemsLabel(app.lang, e.itemCount)} · {formatBytes(e.bytes, app.lang)}
            {#if e.failure}
              · <span class="err">{app.t(`fail.${e.failure}`, { name: e.peerName || app.t("someone") })}</span>
            {:else if e.failed > 0}
              · <span class="err">{app.t("someFailed", { count: e.failed })}</span>
            {/if}
          </p>
          <div class="actions">
            {#if e.direction === "sent" && e.roots.length > 0}
              <button class="small" onclick={() => again(e)}>{app.t("sendAgain")}</button>
            {/if}
            {#if e.direction === "received" && e.items.find((i) => i.path)}
              {@const path = e.items.find((i) => i.path)?.path}
              {#if !app.me?.mobile}
                <button class="small" onclick={() => path && revealItemInDir(path)}>{app.t("openFolder")}</button>
              {/if}
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  .history {
    padding: 1rem 1.5rem;
    max-width: 760px;
    margin: 0 auto;
    width: 100%;
  }
  .bar {
    display: flex;
    gap: 0.5rem;
    margin-bottom: 1rem;
  }
  input {
    flex: 1;
    font: inherit;
    color: inherit;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 0.5rem 1rem;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.6rem;
  }
  li {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.75rem 0.9rem;
  }
  .top {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    font-size: 0.95rem;
  }
  .top span {
    font-size: 0.85rem;
    white-space: nowrap;
  }
  p {
    margin: 0.2rem 0;
    font-size: 0.88rem;
  }
  .items {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .err {
    color: var(--error);
  }
  .actions {
    display: flex;
    gap: 0.4rem;
    margin-top: 0.4rem;
  }
  .actions:empty {
    display: none;
  }
  .small {
    padding: 0.2rem 0.7rem;
    font-size: 0.85rem;
  }
  .empty {
    text-align: center;
    margin-top: 3rem;
  }
</style>
