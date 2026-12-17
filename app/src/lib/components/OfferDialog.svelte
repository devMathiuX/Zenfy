<script lang="ts">
  import { api } from "../api";
  import { formatBytes } from "../format";
  import { itemsLabel } from "../i18n";
  import { app } from "../state.svelte";
  import type { Offer } from "../transfers";
  import Avatar from "./Avatar.svelte";
  import Dialog from "./Dialog.svelte";

  let { offer }: { offer: Offer } = $props();
  let busy = $state(false);
  const shown = $derived(offer.items.slice(0, 8));

  async function answer(accept: boolean) {
    busy = true;
    try {
      await (accept ? api.accept(offer.session) : api.decline(offer.session));
    } finally {
      app.transfers = { ...app.transfers, offers: app.transfers.offers.filter((o) => o !== offer) };
    }
  }
</script>

<Dialog
  accent
  title={app.t("offerTitle", { name: offer.peer.name, items: itemsLabel(app.lang, offer.items.length) })}
  onclose={() => answer(false)}
>
  <div class="who">
    <Avatar id={offer.peer.id} type={offer.peer.deviceType} size={44} />
    <span class="muted">{app.t("offerTotal", { size: formatBytes(offer.total, app.lang) })}</span>
  </div>
  {#if !offer.verified}
    <p class="warn">{app.t("unverified")}</p>
  {/if}
  <ul>
    {#each shown as item (item.id)}
      <li class:bad={!item.ok}>
        <span class="path">{item.kind === "text" ? `“${(item.text ?? "").slice(0, 60)}”` : item.path}</span>
        <span class="muted">{item.ok ? (item.kind === "file" ? formatBytes(item.size, app.lang) : "") : app.t("refusedPath")}</span>
      </li>
    {/each}
    {#if offer.items.length > shown.length}
      <li class="muted">+ {itemsLabel(app.lang, offer.items.length - shown.length)}</li>
    {/if}
  </ul>
  <div class="actions">
    <button disabled={busy} onclick={() => answer(false)}>{app.t("decline")}</button>
    <button class="primary" disabled={busy} onclick={() => answer(true)}>{app.t("accept")}</button>
  </div>
</Dialog>

<style>
  .who {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }
  .warn {
    background: color-mix(in srgb, var(--zen-ember) 14%, transparent);
    border-radius: 10px;
    padding: 0.5rem 0.75rem;
    font-size: 0.9rem;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0.75rem 0;
    max-height: 220px;
    overflow: auto;
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.3rem 0;
    border-bottom: 1px solid var(--border);
    font-size: 0.9rem;
  }
  li.bad .path {
    text-decoration: line-through;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
