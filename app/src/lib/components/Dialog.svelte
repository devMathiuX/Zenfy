<script lang="ts">
  import type { Snippet } from "svelte";

  let {
    title,
    onclose,
    children,
    accent = false,
  }: { title: string; onclose?: () => void; children: Snippet; accent?: boolean } = $props();
  let dialog: HTMLDialogElement;

  $effect(() => {
    dialog.showModal();
    return () => dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  class:accent
  aria-label={title}
  oncancel={(e) => {
    e.preventDefault();
    onclose?.();
  }}
>
  <h2>{title}</h2>
  {@render children()}
</dialog>

<style>
  dialog {
    border: 1px solid var(--border);
    border-radius: 20px;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
    padding: 1.5rem;
    width: min(440px, calc(100vw - 2rem));
    animation: rise 220ms var(--ease);
  }
  dialog.accent {
    border-top: 4px solid var(--zen-ember);
  }
  dialog::backdrop {
    background: rgb(15 26 28 / 40%);
  }
  h2 {
    margin: 0 0 0.75rem;
    font-size: 1.15rem;
  }
  @keyframes rise {
    from {
      transform: translateY(8px);
      opacity: 0;
    }
  }
</style>
