// Typed wrappers around the Tauri commands and the event channel.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type DeviceType = "phone" | "tablet" | "desktop" | "laptop" | "unknown";

export interface Peer {
  id: string;
  name: string;
  deviceType: DeviceType;
}

export interface SelfInfo {
  id: string;
  name: string;
  port: number;
  ips: string[];
  downloadDir: string;
  version: string;
  /** Phone or tablet: no folder picker, drag and drop or "show in folder". */
  mobile: boolean;
}

/** Files or text shared to Zenfy from another app (Android). */
export interface Shared {
  paths: string[];
  text: string | null;
}

export interface OfferItem {
  id: number;
  path: string;
  kind: "file" | "dir" | "text";
  size: number;
  text: string | null;
  ok: boolean;
}

export interface ItemProgress {
  itemId: number;
  done: number;
  total: number;
}

export type Role = "sender" | "receiver";

export type FailureKind =
  | "declined"
  | "cancelled"
  | "pairingFailed"
  | "unreachable"
  | "identityMismatch"
  | "incompatible"
  | "other";

export interface HistoryItem {
  name: string;
  size: number;
  path: string | null;
}

export interface HistoryEntry {
  time: number;
  direction: "sent" | "received";
  peerId: string | null;
  peerName: string;
  items: HistoryItem[];
  itemCount: number;
  completed: number;
  failed: number;
  bytes: number;
  failure: FailureKind | null;
  roots: string[];
}

export interface TrustedDevice {
  id: string;
  name: string;
  trustedAt: number;
  autoAccept: boolean;
}

export interface Settings {
  name: string;
  downloadDir: string;
  autoAcceptTrusted: boolean;
  trusted: TrustedDevice[];
}

export type ZenfyEvent =
  | { type: "peerFound"; peer: Peer }
  | { type: "peerLost"; id: string }
  | {
      type: "pairingCode";
      session: number;
      peer: Peer;
      digits: string;
      emoji: string[];
      changed: boolean;
    }
  | { type: "paired"; peer: Peer }
  | {
      type: "incomingOffer";
      session: number;
      peer: Peer;
      items: OfferItem[];
      verified: boolean;
      total: number;
    }
  | { type: "progress"; session: number; items: ItemProgress[] }
  | { type: "itemCompleted"; session: number; itemId: number; path: string | null }
  | { type: "itemFailed"; session: number; itemId: number; reason: number }
  | { type: "textReceived"; session: number; text: string }
  | { type: "sessionStarted"; session: number; role: Role }
  | {
      type: "sessionDone";
      session: number;
      role: Role;
      peer: Peer;
      completed: number;
      failed: number;
      bytes: number;
    }
  | { type: "sessionFailed"; session: number; role: Role; kind: FailureKind };

export const api = {
  selfInfo: () => invoke<SelfInfo>("self_info"),
  peers: () => invoke<Peer[]>("peers"),
  refreshPeers: () => invoke<void>("refresh_peers"),
  announceStatus: () => invoke<string | null>("announce_status"),
  systemLanguages: () => invoke<string[]>("system_languages"),
  sendPaths: (peer: string, paths: string[]) => invoke<number>("send_paths", { peer, paths }),
  sendText: (peer: string, text: string) => invoke<number>("send_text", { peer, text }),
  takeShared: () => invoke<Shared>("take_shared"),
  accept: (session: number) => invoke<void>("accept", { session }),
  decline: (session: number) => invoke<void>("decline", { session }),
  confirmPairing: (session: number, matches: boolean) =>
    invoke<void>("confirm_pairing", { session, matches }),
  cancel: (session: number) => invoke<void>("cancel", { session }),
  history: () => invoke<HistoryEntry[]>("history"),
  clearHistory: () => invoke<void>("clear_history"),
  settings: () => invoke<Settings>("settings"),
  setName: (name: string) => invoke<void>("set_name", { name }),
  setDownloadDir: (dir: string) => invoke<void>("set_download_dir", { dir }),
  setAutoAcceptTrusted: (on: boolean) => invoke<void>("set_auto_accept_trusted", { on }),
  setPeerAutoAccept: (id: string, on: boolean) => invoke<void>("set_peer_auto_accept", { id, on }),
  untrust: (id: string) => invoke<void>("untrust", { id }),
  onEvent: (cb: (e: ZenfyEvent) => void): Promise<UnlistenFn> =>
    listen<ZenfyEvent>("zenfy://event", (e) => cb(e.payload)),
};
