// App state driven by core events. Pure reducer logic lives in transfers.ts.

import { api, type Peer, type SelfInfo, type ZenfyEvent } from "./api";
import { detectLang, translate, type Key, type Lang } from "./i18n";
import { applyTheme, loadPrefs, savePrefs, type Prefs } from "./prefs";
import { applyEvent, emptyTransfers, type Transfers } from "./transfers";
import { sortPeers, upsertPeer } from "./peers";
import { findUpdate, type UpdateInfo } from "./update";

export type View = "nearby" | "history" | "settings";

class AppState {
  prefs = $state<Prefs>(loadPrefs());
  /** OS languages from the app, where the web view doesn't report them (iOS). */
  systemLangs = $state<string[]>([]);
  lang = $derived<Lang>(
    this.prefs.lang === "system"
      ? detectLang([...this.systemLangs, ...navigator.languages])
      : this.prefs.lang,
  );
  view = $state<View>("nearby");
  me = $state<SelfInfo | null>(null);
  peers = $state<Peer[]>([]);
  /** IDs of trusted (paired) devices, for the badge on the device list. */
  trusted = $state<Set<string>>(new Set());
  transfers = $state<Transfers>(emptyTransfers());
  toast = $state<string | null>(null);
  /** A newer version, shown in the update pop-up until dismissed. */
  update = $state<UpdateInfo | null>(null);

  t = (key: Key, vars: Record<string, string | number> = {}) => translate(this.lang, key, vars);

  setPrefs(p: Prefs) {
    this.prefs = p;
    savePrefs(p);
    applyTheme(p.theme);
    document.documentElement.lang = this.lang;
  }

  async init() {
    applyTheme(this.prefs.theme);
    await api.onEvent((e) => this.handle(e));
    try {
      this.systemLangs = await api.systemLanguages();
      document.documentElement.lang = this.lang;
    } catch {
      // Keep the web view's languages.
    }
    this.me = await api.selfInfo();
    this.peers = sortPeers(await api.peers());
    void this.refreshTrusted();
    // Look for a new version shortly after start, without slowing it down.
    setTimeout(() => void this.checkUpdate(false), 5000);
  }

  /** Looks for a new version. `manual`: the user asked, so say when there is none. */
  async checkUpdate(manual: boolean) {
    if (!this.me) return;
    try {
      const u = await findUpdate(this.me.version, this.me.mobile);
      if (u) this.update = u;
      else if (manual) this.showToast(this.t("upToDate"));
    } catch {
      if (manual) this.showToast(this.t("updateCheckFailed"));
    }
  }

  /** Reloads which devices are trusted; call after pairing or untrusting. */
  async refreshTrusted() {
    try {
      const s = await api.settings();
      this.trusted = new Set(s.trusted.map((t) => t.id));
    } catch {
      // Keep the last known list.
    }
  }

  handle(e: ZenfyEvent) {
    if (e.type === "peerFound") {
      this.peers = upsertPeer(this.peers, e.peer);
    } else if (e.type === "peerLost") {
      this.peers = this.peers.filter((p) => p.id !== e.id);
    } else if (e.type === "paired") {
      this.showToast(this.t("paired", { name: e.peer.name }));
      void this.refreshTrusted();
    }
    this.transfers = applyEvent(this.transfers, e, performance.now());
  }

  /** Records which device a send is going to, so the card can name it. */
  noteSend(session: number, peer: Peer) {
    this.transfers = applyEvent(
      this.transfers,
      { type: "localSend", session, peer },
      performance.now(),
    );
  }

  dismiss(session: number) {
    this.transfers = applyEvent(this.transfers, { type: "dismiss", session }, performance.now());
  }

  showToast(text: string) {
    this.toast = text;
    setTimeout(() => {
      if (this.toast === text) this.toast = null;
    }, 4000);
  }
}

export const app = new AppState();
