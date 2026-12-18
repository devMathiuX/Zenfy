<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount } from "svelte";
  import { api, type Peer, type Shared } from "./lib/api";
  import { nextRefreshDelay } from "./lib/refresh";
  import { app, type View } from "./lib/state.svelte";
  import History from "./lib/components/History.svelte";
  import Nearby from "./lib/components/Nearby.svelte";
  import Settings from "./lib/components/Settings.svelte";
  import OfferDialog from "./lib/components/OfferDialog.svelte";
  import PairingDialog from "./lib/components/PairingDialog.svelte";
  import SendDialog from "./lib/components/SendDialog.svelte";
  import TextDialog from "./lib/components/TextDialog.svelte";
  import Transfers from "./lib/components/Transfers.svelte";
  import UpdateDialog from "./lib/components/UpdateDialog.svelte";

  let picked = $state<Peer | null>(null);
  let hover = $state<string | null>(null);
  // Files or text shared from another app, waiting for a device to be picked.
  let shared = $state<Shared | null>(null);

  async function checkShared() {
    try {
      const s = await api.takeShared();
      if (s.paths.length > 0 || s.text) {
        shared = s;
        app.view = "nearby";
      }
    } catch {
      app.showToast(app.t("fail.other"));
    }
  }

  async function pickPeer(peer: Peer) {
    const s = shared;
    if (!s) {
      picked = peer;
      return;
    }
    shared = null;
    try {
      const session = s.paths.length > 0 ? await api.sendPaths(peer.id, s.paths) : await api.sendText(peer.id, s.text ?? "");
      app.noteSend(session, peer);
    } catch {
      app.showToast(app.t("fail.other"));
    }
  }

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
    // A share opens or resumes the app; look for it on start and on return.
    checkShared();
    // Look for new devices while Zenfy is on screen: every 2 s for the first
    // 20 s after it opens or comes back (when the user is waiting to see a
    // device), then every 10 s. Nothing runs while it is hidden.
    let wokeAt = Date.now();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const schedule = () => {
      clearTimeout(timer);
      if (document.visibilityState !== "visible") return;
      timer = setTimeout(() => {
        api.refreshPeers().catch(() => {});
        schedule();
      }, nextRefreshDelay(Date.now() - wokeAt));
    };
    const wake = () => {
      if (document.visibilityState !== "visible") return;
      wokeAt = Date.now();
      api.refreshPeers().catch(() => {});
      schedule();
    };
    schedule();
    const onVisible = () => {
      if (document.visibilityState === "visible") {
        checkShared();
        wake();
      } else {
        clearTimeout(timer);
      }
    };
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("focus", wake);
    // Drop files only on the Nearby screen.
    const off = getCurrentWebview().onDragDropEvent(async (e) => {
      const p = e.payload;
      if (app.view !== "nearby") return;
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
      clearTimeout(timer);
      window.removeEventListener("focus", wake);
      document.removeEventListener("visibilitychange", onVisible);
      off.then((f) => f());
    };
  });

  const offer = $derived(app.transfers.offers[0]);
  const pairing = $derived(app.transfers.pairing[0]);
  const text = $derived(app.transfers.texts[0]);
</script>

<nav aria-label="Zenfy">
  {#each ["nearby", "history", "settings"] as const as v (v)}
    <button class:active={app.view === v} aria-current={app.view === v ? "page" : undefined} onclick={() => (app.view = v as View)}>
      {app.t(v)}
    </button>
  {/each}
</nav>

<main>
  <div class="home">
    {#if app.view === "nearby"}
      {#if shared}
        <div class="share" role="status">
          <span>{shared.paths.length > 0 ? app.t("shareFiles", { count: shared.paths.length }) : app.t("shareText")}</span>
          <button onclick={() => (shared = null)}>{app.t("cancel")}</button>
        </div>
      {/if}
      <Nearby {hover} onpick={pickPeer} />
    {:else if app.view === "history"}
      <History />
    {:else}
      <Settings />
    {/if}
  </div>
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
{:else if app.update}
  <UpdateDialog update={app.update} />
{/if}

{#if app.toast}
  <div class="toast" role="status">{app.toast}</div>
{/if}

<style>
  nav {
    display: flex;
    justify-content: center;
    gap: 0.25rem;
    padding: 0.6rem;
    border-bottom: 1px solid var(--border);
  }
  nav button {
    border: 0;
    background: none;
    padding: 0.35rem 0.9rem;
    color: var(--muted);
  }
  nav button.active {
    background: color-mix(in srgb, var(--zen-jade) 16%, transparent);
    color: var(--text);
    font-weight: 600;
  }
  main {
    display: grid;
    grid-template-columns: 1fr;
    flex: 1;
    min-height: 0;
  }
  .home {
    overflow: auto;
  }
  aside {
    overflow: auto;
  }
  /* Wide windows: transfers in a side column. */
  @media (min-width: 721px) {
    main:has(aside) {
      grid-template-columns: 1fr minmax(260px, 340px);
    }
    aside {
      border-left: 1px solid var(--border);
    }
  }
  /* Phones and narrow windows: transfers in a short strip under the screen. */
  @media (max-width: 720px) {
    main:has(aside) {
      grid-template-rows: 1fr auto;
    }
    aside {
      border-top: 1px solid var(--border);
      max-height: 35vh;
    }
  }
  .share {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    margin: 1rem 1rem 0;
    padding: 0.6rem 0.9rem;
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--zen-jade) 14%, transparent);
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
