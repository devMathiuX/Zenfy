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
  sendPaths: (peer: string, paths: string[]) => invoke<number>("send_paths", { peer, paths }),
  sendText: (peer: string, text: string) => invoke<number>("send_text", { peer, text }),
  accept: (session: number) => invoke<void>("accept", { session }),
  decline: (session: number) => invoke<void>("decline", { session }),
  confirmPairing: (session: number, matches: boolean) =>
    invoke<void>("confirm_pairing", { session, matches }),
  cancel: (session: number) => invoke<void>("cancel", { session }),
  onEvent: (cb: (e: ZenfyEvent) => void): Promise<UnlistenFn> =>
    listen<ZenfyEvent>("zenfy://event", (e) => cb(e.payload)),
};
