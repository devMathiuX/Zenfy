// App state driven by core events. Pure reducer logic lives in transfers.ts.

import { api, type Peer, type SelfInfo, type ZenfyEvent } from "./api";
import { detectLang, translate, type Key, type Lang } from "./i18n";
import { applyEvent, emptyTransfers, type Transfers } from "./transfers";

class AppState {
  lang = $state<Lang>(detectLang(navigator.languages));
  me = $state<SelfInfo | null>(null);
  peers = $state<Peer[]>([]);
  transfers = $state<Transfers>(emptyTransfers());
  toast = $state<string | null>(null);

  t = (key: Key, vars: Record<string, string | number> = {}) => translate(this.lang, key, vars);

  async init() {
    await api.onEvent((e) => this.handle(e));
    this.me = await api.selfInfo();
    this.peers = await api.peers();
  }

  handle(e: ZenfyEvent) {
    if (e.type === "peerFound") {
      this.peers = [...this.peers.filter((p) => p.id !== e.peer.id), e.peer];
    } else if (e.type === "peerLost") {
      this.peers = this.peers.filter((p) => p.id !== e.id);
    } else if (e.type === "paired") {
      this.showToast(this.t("paired", { name: e.peer.name }));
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
