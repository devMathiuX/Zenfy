<script lang="ts">
  import { avatarFor } from "../avatar";
  import type { DeviceType } from "../api";

  let { id, type, size = 64 }: { id: string; type: DeviceType; size?: number } = $props();
  const a = $derived(avatarFor(id));
</script>

<span
  class="blob"
  style:width="{size}px"
  style:height="{size}px"
  style:background="linear-gradient({a.angle}deg, {a.from}, {a.to})"
  style:border-radius={a.shape}
  aria-hidden="true"
>
  <svg viewBox="0 0 24 24" width={size * 0.4} height={size * 0.4} fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
    {#if type === "phone"}
      <rect x="7" y="2.5" width="10" height="19" rx="2" /><path d="M11 18.5h2" />
    {:else if type === "tablet"}
      <rect x="4.5" y="2.5" width="15" height="19" rx="2" /><path d="M11 18.5h2" />
    {:else if type === "laptop"}
      <rect x="5" y="5" width="14" height="10" rx="1.5" /><path d="M2.5 19h19" />
    {:else}
      <rect x="3" y="4" width="18" height="12" rx="1.5" /><path d="M9 20h6M12 16v4" />
    {/if}
  </svg>
</span>

<style>
  .blob {
    display: inline-grid;
    place-items: center;
    color: rgb(255 255 255 / 92%);
    flex: none;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 18%);
  }
</style>
