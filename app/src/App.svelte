<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import { api, type Peer } from "./lib/api";
  import { app } from "./lib/state.svelte";
  import Nearby from "./lib/components/Nearby.svelte";
  import OfferDialog from "./lib/components/OfferDialog.svelte";
  import PairingDialog from "./lib/components/PairingDialog.svelte";
  import SendDialog from "./lib/components/SendDialog.svelte";
  import TextDialog from "./lib/components/TextDialog.svelte";
  import Transfers from "./lib/components/Transfers.svelte";

  let picked = $state<Peer | null>(null);
  let hover = $state<string | null>(null);

  // Which device card is under a drop point (physical pixels from Tauri).
  function peerAt(x: number, y: number): Peer | null {
    const el = document.elementFromPoint(x / devicePixelRatio, y / devicePixelRatio);
    const id = el?.closest<HTMLElement>("[data-peer]")?.dataset.peer;
    if (id) return app.peers.find((p) => p.id === id) ?? null;
    // With a single device around, anywhere in the window is fine.
    return app.peers.length === 1 ? (app.peers[0] ?? null) : null;
  }

  onMount(() => {
    app.init();
    document.documentElement.lang = app.lang;
    const off = getCurrentWebview().onDragDropEvent(async (e) => {
      const p = e.payload;
      if (p.type === "over") {
        hover = peerAt(p.position.x, p.position.y)?.id ?? null;
      } else if (p.type === "drop") {
        const peer = peerAt(p.position.x, p.position.y);
        hover = null;
        if (peer && p.paths.length > 0) {
          const session = await api.sendPaths(peer.id, p.paths);
          app.noteSend(session, peer);
        }
      } else {
        hover = null;
      }
    });
    return () => {
      off.then((f) => f());
    };
  });

  const offer = $derived(app.transfers.offers[0]);
  const pairing = $derived(app.transfers.pairing[0]);
  const text = $derived(app.transfers.texts[0]);
</script>

<main>
  <div class="home"><Nearby {hover} onpick={(p) => (picked = p)} /></div>
  {#if Object.keys(app.transfers.sessions).length > 0}
    <aside><Transfers /></aside>
  {/if}
</main>

{#if pairing}
  {#key pairing.session}<PairingDialog {pairing} />{/key}
{:else if offer}
  {#key offer.session}<OfferDialog {offer} />{/key}
{:else if text}
  <TextDialog entry={text} index={0} />
{:else if picked}
  <SendDialog peer={picked} onclose={() => (picked = null)} />
{/if}

{#if app.toast}
  <div class="toast" role="status">{app.toast}</div>
{/if}

<style>
  main {
    display: grid;
    grid-template-columns: 1fr;
    height: 100%;
  }
  main:has(aside) {
    grid-template-columns: 1fr minmax(260px, 340px);
  }
  aside {
    border-left: 1px solid var(--border);
    overflow: auto;
  }
  @media (max-width: 720px) {
    main {
      grid-template-columns: 1fr;
      grid-template-rows: 1fr auto;
    }
    aside {
      border-left: 0;
      border-top: 1px solid var(--border);
      max-height: 45vh;
    }
  }
  .toast {
    position: fixed;
    bottom: 1.25rem;
    left: 50%;
    transform: translateX(-50%);
    background: var(--zen-ink);
    color: var(--zen-paper);
    padding: 0.6rem 1.1rem;
    border-radius: 999px;
    box-shadow: var(--shadow);
  }
</style>
