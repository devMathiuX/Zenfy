<script lang="ts">
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "../api";
  import { formatBytes, formatDuration, formatSpeed } from "../format";
  import { app } from "../state.svelte";
  import { bytesDone, totalBytes, type Session } from "../transfers";

  const sessions = $derived(Object.values(app.transfers.sessions).sort((a, b) => b.id - a.id));
  const finished = $derived(sessions.filter((s) => s.status === "done" || s.status === "failed"));

  function clearFinished() {
    for (const s of finished) app.dismiss(s.id);
  }

  function pct(s: Session) {
    const total = totalBytes(s);
    if (s.status === "done") return 100;
    return total > 0 ? Math.min(100, (bytesDone(s) / total) * 100) : 0;
  }

  function line(s: Session) {
    const name = s.peer?.name || app.t("someone");
    if (s.status === "failed") return app.t(`fail.${s.failure ?? "other"}`, { name });
    if (s.status === "done") {
      const base = s.role === "sender" ? app.t("sent") : app.t("received");
      return s.failed > 0 ? `${base} ${app.t("someFailed", { count: s.failed })}` : base;
    }
    if (s.status === "waiting") return app.t("waiting", { name });
    const left = s.speed > 0 ? (totalBytes(s) - bytesDone(s)) / s.speed : Infinity;
    const parts = [`${formatBytes(bytesDone(s), app.lang)} / ${formatBytes(totalBytes(s), app.lang)}`];
    if (s.speed > 0) parts.push(formatSpeed(s.speed, app.lang));
    const time = formatDuration(left);
    if (time) parts.push(app.t("left", { time }));
    return parts.join(" · ");
  }
</script>

{#if sessions.length > 0}
  <section class="transfers" aria-label={app.t("transfers")}>
    <header>
      <h2>{app.t("transfers")}</h2>
      {#if finished.length > 1}
        <button class="small" onclick={clearFinished}>{app.t("clearDone")}</button>
      {/if}
    </header>
    <ul>
      {#each sessions as s (s.id)}
        <li class={s.status}>
          <div class="top">
            <strong>{app.t(s.role === "sender" ? "sendingTo" : "receivingFrom", { name: s.peer?.name || app.t("someone") })}</strong>
            {#if s.status === "running" || s.status === "waiting"}
              <button class="small" onclick={() => api.cancel(s.id)}>{app.t("cancel")}</button>
            {:else}
              {#if s.lastPath}
                {#if !app.me?.mobile}
                  <button class="small" onclick={() => s.lastPath && revealItemInDir(s.lastPath)}>{app.t("openFolder")}</button>
                {/if}
              {/if}
              <button class="small" onclick={() => app.dismiss(s.id)} aria-label={app.t("dismiss")}>✕</button>
            {/if}
          </div>
          <div
            class="bar"
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow={Math.round(pct(s))}
          >
            <span style:width="{pct(s)}%"></span>
          </div>
          <p class="muted" aria-live="polite">{line(s)}</p>
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  .transfers {
    padding: 1rem;
    overflow: auto;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    margin: 0 0 0.5rem;
  }
  h2 {
    font-size: 0.95rem;
    margin: 0;
    color: var(--muted);
    font-weight: 600;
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
    align-items: center;
    gap: 0.4rem;
  }
  .top strong {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .small {
    padding: 0.2rem 0.7rem;
    font-size: 0.85rem;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--border);
    margin: 0.6rem 0 0.4rem;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--zen-jade);
    transition: width 120ms linear;
  }
  li.failed .bar span {
    background: var(--error);
  }
  li.done .bar span {
    animation: ring 600ms var(--ease);
  }
  @keyframes ring {
    from {
      filter: brightness(1.4);
    }
  }
  p {
    margin: 0;
    font-size: 0.85rem;
  }
</style>
