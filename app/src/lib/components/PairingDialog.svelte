<script lang="ts">
  import { api } from "../api";
  import { app } from "../state.svelte";
  import type { Pairing } from "../transfers";
  import Dialog from "./Dialog.svelte";

  let { pairing }: { pairing: Pairing } = $props();

  async function answer(matches: boolean) {
    try {
      await api.confirmPairing(pairing.session, matches);
    } finally {
      app.transfers = { ...app.transfers, pairing: app.transfers.pairing.filter((p) => p !== pairing) };
    }
  }
</script>

<Dialog title={app.t("pairTitle")} onclose={() => answer(false)}>
  {#if pairing.changed}
    <p class="danger" role="alert">{app.t("pairChanged", { name: pairing.peer.name })}</p>
  {:else}
    <p>{app.t("pairBody", { name: pairing.peer.name })}</p>
  {/if}
  <p class="code mono" aria-label={pairing.digits.split("").join(" ")}>
    {pairing.digits.slice(0, 3)}&thinsp;{pairing.digits.slice(3)}
  </p>
  <p class="emoji" aria-hidden="true">{pairing.emoji.join(" ")}</p>
  <div class="actions">
    <button class="danger" onclick={() => answer(false)}>{app.t("noMatch")}</button>
    <button class="primary" onclick={() => answer(true)}>{app.t("match")}</button>
  </div>
</Dialog>

<style>
  .code {
    font-size: 2.4rem;
    letter-spacing: 0.12em;
    text-align: center;
    margin: 0.5rem 0 0;
  }
  .emoji {
    font-size: 1.6rem;
    text-align: center;
    margin: 0.25rem 0 1rem;
  }
  .danger {
    color: var(--error);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
