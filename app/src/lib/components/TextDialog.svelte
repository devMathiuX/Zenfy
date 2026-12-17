<script lang="ts">
  import { app } from "../state.svelte";
  import Dialog from "./Dialog.svelte";

  let { entry, index }: { entry: { peer: { name: string } | null; text: string }; index: number } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(entry.text);
    copied = true;
  }
  function close() {
    app.transfers = { ...app.transfers, texts: app.transfers.texts.filter((_, i) => i !== index) };
  }
</script>

<Dialog title={app.t("textFrom", { name: entry.peer?.name ?? app.t("someone") })} onclose={close}>
  <pre>{entry.text}</pre>
  <div class="actions">
    <button onclick={close}>{app.t("close")}</button>
    <button class="primary" onclick={copy}>{copied ? app.t("copied") : app.t("copy")}</button>
  </div>
</Dialog>

<style>
  pre {
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--font);
    background: var(--bg);
    border-radius: 10px;
    padding: 0.75rem;
    max-height: 300px;
    overflow: auto;
    user-select: text;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
