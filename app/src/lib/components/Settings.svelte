<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";
  import { api, type Settings } from "../api";
  import { app } from "../state.svelte";
  import type { LangPref, Theme } from "../prefs";

  let s = $state<Settings | null>(null);
  let name = $state("");
  let nameError = $state<string | null>(null);
  // iOS only: whether Bonjour is announcing this device (ADR 0018).
  let announce = $state<string | null>(null);

  async function load() {
    s = await api.settings();
    name = s.name;
    announce = await api.announceStatus().catch(() => null);
  }
  onMount(load);

  async function saveName() {
    const n = name.trim();
    if (n.length < 1 || n.length > 64) {
      nameError = app.t("invalidName");
      return;
    }
    nameError = null;
    await api.setName(n);
    app.me = await api.selfInfo();
    await load();
    app.showToast(app.t("saved"));
  }

  async function pickFolder() {
    const dir = await open({ directory: true, defaultPath: s?.downloadDir });
    if (typeof dir !== "string") return;
    await api.setDownloadDir(dir);
    await load();
  }

  async function setAuto(on: boolean) {
    await api.setAutoAcceptTrusted(on);
    await load();
  }

  async function setPeerAuto(id: string, on: boolean) {
    await api.setPeerAutoAccept(id, on);
    await load();
  }

  async function forget(id: string) {
    await api.untrust(id);
    await load();
    void app.refreshTrusted();
  }
</script>

<section class="settings">
  {#if s}
    <form
      class="group"
      onsubmit={(e) => {
        e.preventDefault();
        saveName();
      }}
    >
      <label for="name">{app.t("deviceName")}</label>
      <div class="row">
        <input id="name" bind:value={name} maxlength="64" aria-describedby="name-help" />
        <button type="submit" class="primary" disabled={name.trim() === s.name}>{app.t("save")}</button>
      </div>
      <p id="name-help" class="muted">{nameError ?? app.t("deviceNameHelp")}</p>
    </form>

    <div class="group">
      <span class="label">{app.t("saveFolder")}</span>
      {#if app.me?.mobile}
        <p class="muted">{app.t("saveFolderMobile")}</p>
      {:else}
        <div class="row">
          <code class="mono path">{s.downloadDir}</code>
          <button onclick={pickFolder}>{app.t("change")}</button>
        </div>
      {/if}
    </div>

    <div class="group">
      <span class="label">{app.t("trustedDevices")}</span>
      <label class="check">
        <input type="checkbox" checked={s.autoAcceptTrusted} onchange={(e) => setAuto(e.currentTarget.checked)} />
        {app.t("autoAccept")}
      </label>
      {#if s.trusted.length === 0}
        <p class="muted">{app.t("trustedEmpty")}</p>
      {:else}
        <ul>
          {#each s.trusted as t (t.id)}
            <li>
              <span class="tname">{t.name}</span>
              <label class="check small">
                <input
                  type="checkbox"
                  checked={t.autoAccept}
                  disabled={!s.autoAcceptTrusted}
                  onchange={(e) => setPeerAuto(t.id, e.currentTarget.checked)}
                />
                {app.t("autoAcceptThis")}
              </label>
              <button class="small danger" onclick={() => forget(t.id)}>{app.t("forget")}</button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="group two">
      <label>
        <span class="label">{app.t("theme")}</span>
        <select
          value={app.prefs.theme}
          onchange={(e) => app.setPrefs({ ...app.prefs, theme: e.currentTarget.value as Theme })}
        >
          <option value="system">{app.t("themeSystem")}</option>
          <option value="light">{app.t("themeLight")}</option>
          <option value="dark">{app.t("themeDark")}</option>
        </select>
      </label>
      <label>
        <span class="label">{app.t("language")}</span>
        <select
          value={app.prefs.lang}
          onchange={(e) => app.setPrefs({ ...app.prefs, lang: e.currentTarget.value as LangPref })}
        >
          <option value="system">{app.t("languageSystem")}</option>
          <option value="en">English</option>
          <option value="es">Español</option>
        </select>
      </label>
    </div>

    {#if app.me}
      <div class="group">
        <span class="label">{app.t("about")}</span>
        <p class="muted">
          Zenfy · {app.t("version", { version: app.me.version })} · {app.t("port", { port: app.me.port })}
        </p>
        <p class="muted mono id">{app.me.id}</p>
        {#if announce}
          <p class="muted mono id">Bonjour: {announce}</p>
        {/if}
        {#if !app.me.mobile || /android/i.test(navigator.userAgent)}
          <button class="update" onclick={() => app.checkUpdate(true)}>{app.t("checkUpdates")}</button>
        {/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  .update {
    margin-top: 0.5rem;
  }
  .settings {
    padding: 1rem 1.5rem 2rem;
    max-width: 640px;
    margin: 0 auto;
    width: 100%;
  }
  .group {
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: 0.9rem 1rem;
    margin-bottom: 0.75rem;
  }
  .group.two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1rem;
  }
  label,
  .label {
    display: block;
    font-weight: 600;
    margin-bottom: 0.4rem;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    align-items: center;
  }
  input:not([type="checkbox"]),
  select {
    flex: 1;
    width: 100%;
    font: inherit;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0.45rem 0.7rem;
  }
  .path {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.85rem;
  }
  .check {
    display: flex;
    gap: 0.5rem;
    align-items: center;
    font-weight: 400;
  }
  .check.small {
    margin: 0;
    font-size: 0.85rem;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0.5rem 0 0;
  }
  li {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.4rem 0;
    border-top: 1px solid var(--border);
  }
  .tname {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .small {
    padding: 0.2rem 0.7rem;
    font-size: 0.85rem;
  }
  .danger {
    color: var(--error);
  }
  p {
    margin: 0.3rem 0 0;
    font-size: 0.85rem;
  }
  .id {
    font-size: 0.75rem;
    word-break: break-all;
  }
</style>
