<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, type Peer } from "../api";
  import { app } from "../state.svelte";
  import Dialog from "./Dialog.svelte";

  let { peer, onclose }: { peer: Peer; onclose: () => void } = $props();
  let mode = $state<"menu" | "text">("menu");
  let text = $state("");
  let error = $state<string | null>(null);
  let detail = $state<string | null>(null);
  /** Picked files are being copied in and listed; big videos take a moment. */
  let busy = $state(false);

  async function sendPaths(paths: string[]) {
    busy = true;
    error = detail = null;
    try {
      const session = await api.sendPaths(peer.id, paths);
      app.noteSend(session, peer);
      onclose();
    } catch (e) {
      error = app.t("fail.other");
      // The reason, so a failure on a phone can be reported, not guessed.
      detail = String(e);
    } finally {
      busy = false;
    }
  }

  async function pick(kind: "files" | "folder" | "media") {
    const picked = await open({
      multiple: kind !== "folder",
      directory: kind === "folder",
      // The photo library on iPhone, the gallery on Android.
      ...(kind === "media" ? { pickerMode: "media" as const } : {}),
    });
    if (!picked) return;
    await sendPaths(Array.isArray(picked) ? picked : [picked]);
  }

  async function sendText() {
    if (!text.trim()) return;
    try {
      const session = await api.sendText(peer.id, text);
      app.noteSend(session, peer);
      onclose();
    } catch {
      error = app.t("fail.other");
    }
  }
</script>

<Dialog title={app.t("sendTo", { name: peer.name })} {onclose}>
  {#if mode === "menu"}
    <div class="choices">
      {#if app.me?.mobile}
        <button onclick={() => pick("media")} disabled={busy}>{app.t("photos")}</button>
      {/if}
      <button onclick={() => pick("files")} disabled={busy}>{app.t("files")}</button>
      {#if !app.me?.mobile}
        <button onclick={() => pick("folder")} disabled={busy}>{app.t("folder")}</button>
      {/if}
      <button onclick={() => (mode = "text")} disabled={busy}>{app.t("text")}</button>
    </div>
    {#if busy}<p class="muted" role="status">{app.t("preparing")}</p>{/if}
  {:else}
    <!-- svelte-ignore a11y_autofocus -->
    <textarea bind:value={text} rows="6" placeholder={app.t("textPlaceholder")} autofocus></textarea>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
    {#if detail}<p class="detail mono">{detail}</p>{/if}
  {/if}
  <div class="actions">
    <button onclick={onclose}>{app.t("close")}</button>
    {#if mode === "text"}
      <button class="primary" onclick={sendText} disabled={!text.trim()}>{app.t("send")}</button>
    {/if}
  </div>
</Dialog>

<style>
  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(6rem, 1fr));
    gap: 0.6rem;
  }
  .choices button {
    border-radius: var(--radius);
    padding: 1rem 0.5rem;
  }
  textarea {
    width: 100%;
    font: inherit;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0.6rem;
    resize: vertical;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1rem;
  }
  .error {
    color: var(--error);
  }
  .detail {
    font-size: 0.75rem;
    color: var(--muted);
    word-break: break-word;
  }
</style>
