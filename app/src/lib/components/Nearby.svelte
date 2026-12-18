<script lang="ts">
  import { app } from "../state.svelte";
  import type { Peer } from "../api";
  import Avatar from "./Avatar.svelte";

  let { hover, onpick }: { hover: string | null; onpick: (p: Peer) => void } = $props();
  let showAddress = $state(false);

  // Half a device card's width and height: centers stay this far from the
  // edges, so cards are never cut off on short screens such as phones.
  const HALF_W = 75;
  const HALF_H = 56;

  // Spread devices evenly on a circle around this device. Percentages of the
  // area left once the card margins are taken off.
  function position(i: number, n: number) {
    const angle = -Math.PI / 2 + (2 * Math.PI * i) / Math.max(n, 1);
    const r = n === 1 ? 34 : 38;
    const left = 50 + r * Math.cos(angle);
    const top = 50 + r * Math.sin(angle);
    return {
      left: `calc(${HALF_W}px + (100% - ${2 * HALF_W}px) * ${left / 100})`,
      top: `calc(${HALF_H}px + (100% - ${2 * HALF_H}px) * ${top / 100})`,
    };
  }
</script>

<section class="nearby" aria-label="Nearby">
  <div class="field">
    <div class="ripple" aria-hidden="true"><span></span><span></span><span></span></div>

    {#if app.me}
      <div class="me">
        <Avatar id={app.me.id} type={app.me.mobile ? "phone" : "desktop"} size={76} />
        <strong>{app.me.name}</strong>
        <span class="status"><i></i>{app.t("ready")}</span>
      </div>
    {/if}

    {#each app.peers as peer, i (peer.id)}
      {@const pos = position(i, app.peers.length)}
      <button
        class="peer"
        class:hover={hover === peer.id}
        data-peer={peer.id}
        style:left={pos.left}
        style:top={pos.top}
        onclick={() => onpick(peer)}
        aria-label={app.t("sendTo", { name: peer.name })}
      >
        <span class="avatar">
          <Avatar id={peer.id} type={peer.deviceType} size={60} />
          {#if app.trusted.has(peer.id)}
            <span class="badge" title={app.t("trustedBadge")}>
              <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>
            </span>
          {/if}
        </span>
        <span class="name">{peer.name}</span>
        {#if app.trusted.has(peer.id)}<span class="sr-only">{app.t("trustedBadge")}</span>{/if}
      </button>
    {/each}
  </div>

  <footer>
    {#if app.peers.length === 0}
      <p><strong>{app.t("lookingTitle")}</strong> {app.t("lookingBody")}</p>
    {:else}
      <p class="muted">{app.t(app.me?.mobile ? "tapToSendMobile" : "tapToSend")}</p>
    {/if}
    <button class="link" onclick={() => (showAddress = !showAddress)} aria-expanded={showAddress}>
      {showAddress ? app.t("hideAddress") : app.t("showAddress")}
    </button>
    {#if showAddress && app.me}
      <p class="address">
        {app.t("myAddress")}
        {#each app.me.ips as ip (ip)}
          <code class="mono">{ip.includes(":") ? `[${ip}]` : ip}:{app.me.port}</code>
        {/each}
      </p>
    {/if}
  </footer>
</section>

<style>
  .nearby {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .field {
    position: relative;
    flex: 1;
    /* Room for a device above and below this one without overlapping; on
       short screens (a phone with transfers open) the page scrolls. */
    min-height: 440px;
  }
  .ripple {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }
  .ripple span {
    position: absolute;
    width: min(70vmin, 520px);
    aspect-ratio: 1;
    border-radius: 50%;
    border: 1px solid var(--zen-jade);
    opacity: 0;
    animation: breathe 4s var(--ease) infinite;
  }
  .ripple span:nth-child(2) {
    animation-delay: 1.33s;
  }
  .ripple span:nth-child(3) {
    animation-delay: 2.66s;
  }
  @keyframes breathe {
    0% {
      transform: scale(0.25);
      opacity: 0.35;
    }
    100% {
      transform: scale(1);
      opacity: 0;
    }
  }
  .me {
    position: absolute;
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.35rem;
    text-align: center;
  }
  .status {
    font-size: 0.85rem;
    color: var(--muted);
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }
  .status i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--zen-jade);
  }
  .peer {
    position: absolute;
    transform: translate(-50%, -50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4rem;
    border: 0;
    background: transparent;
    padding: 0.6rem;
    border-radius: var(--radius);
    max-width: 150px;
    transition: transform 200ms var(--ease), background 200ms var(--ease);
  }
  .peer:hover,
  .peer.hover {
    background: color-mix(in srgb, var(--zen-jade) 14%, transparent);
    transform: translate(-50%, -50%) scale(1.06);
  }
  .avatar {
    position: relative;
    display: inline-grid;
  }
  .badge {
    position: absolute;
    right: -4px;
    bottom: -4px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--zen-jade);
    color: #fff;
    box-shadow: 0 0 0 2px var(--bg);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  footer {
    text-align: center;
    padding: 0.5rem 1.5rem 1.5rem;
  }
  footer p {
    margin: 0.25rem 0;
  }
  .link {
    border: 0;
    background: none;
    color: var(--accent-text);
    text-decoration: underline;
    padding: 0.25rem;
  }
  .address code {
    margin-left: 0.4rem;
    padding: 0.1rem 0.4rem;
    border-radius: 6px;
    background: var(--surface);
    border: 1px solid var(--border);
  }
</style>
