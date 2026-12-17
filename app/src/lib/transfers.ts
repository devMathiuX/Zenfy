// Transfer bookkeeping as a pure reducer, so it can be unit tested.

import type { FailureKind, OfferItem, Peer, Role, ZenfyEvent } from "./api";

export interface Session {
  id: number;
  role: Role;
  peer: Peer | null;
  status: "waiting" | "running" | "done" | "failed";
  failure: FailureKind | null;
  /** bytes done per item */
  done: Record<number, number>;
  /** size per item, when known */
  sizes: Record<number, number>;
  total: number;
  completed: number;
  failed: number;
  /** last saved path on the receiver, for "Show in folder" */
  lastPath: string | null;
  /** smoothed bytes per second */
  speed: number;
  lastBytes: number;
  lastTime: number;
}

export interface Offer {
  session: number;
  peer: Peer;
  items: OfferItem[];
  verified: boolean;
  total: number;
}

export interface Pairing {
  session: number;
  peer: Peer;
  digits: string;
  emoji: string[];
  changed: boolean;
}

export interface Transfers {
  sessions: Record<number, Session>;
  offers: Offer[];
  pairing: Pairing[];
  texts: { session: number; peer: Peer | null; text: string }[];
}

export type LocalEvent =
  | { type: "localSend"; session: number; peer: Peer }
  | { type: "dismiss"; session: number }
  | { type: "dismissText"; index: number };

export function emptyTransfers(): Transfers {
  return { sessions: {}, offers: [], pairing: [], texts: [] };
}

function session(id: number, role: Role): Session {
  return {
    id,
    role,
    peer: null,
    status: role === "sender" ? "waiting" : "running",
    failure: null,
    done: {},
    sizes: {},
    total: 0,
    completed: 0,
    failed: 0,
    lastPath: null,
    speed: 0,
    lastBytes: 0,
    lastTime: 0,
  };
}

export function bytesDone(s: Session): number {
  return Object.values(s.done).reduce((a, b) => a + b, 0);
}

export function totalBytes(s: Session): number {
  if (s.total > 0) return s.total;
  return Object.values(s.sizes).reduce((a, b) => a + b, 0);
}

export function applyEvent(t: Transfers, e: ZenfyEvent | LocalEvent, now: number): Transfers {
  const sessions = { ...t.sessions };
  const get = (id: number, role: Role = "sender") => {
    const s = { ...(sessions[id] ?? session(id, role)) };
    sessions[id] = s;
    return s;
  };
  switch (e.type) {
    case "localSend": {
      const s = get(e.session, "sender");
      s.peer = e.peer;
      return { ...t, sessions };
    }
    case "sessionStarted": {
      const s = get(e.session, e.role);
      s.role = e.role;
      return { ...t, sessions };
    }
    case "incomingOffer": {
      const s = get(e.session, "receiver");
      s.peer = e.peer;
      s.total = e.items.filter((i) => i.ok).reduce((a, i) => a + i.size, 0);
      return {
        ...t,
        sessions,
        offers: [...t.offers, { session: e.session, peer: e.peer, items: e.items, verified: e.verified, total: e.total }],
      };
    }
    case "pairingCode": {
      const s = get(e.session, sessions[e.session]?.role ?? "receiver");
      s.peer = s.peer ?? e.peer;
      return {
        ...t,
        sessions,
        pairing: [...t.pairing.filter((p) => p.session !== e.session), { ...e }],
      };
    }
    case "progress": {
      const s = get(e.session);
      s.status = "running";
      s.done = { ...s.done };
      s.sizes = { ...s.sizes };
      for (const p of e.items) {
        s.done[p.itemId] = p.done;
        s.sizes[p.itemId] = p.total;
      }
      const bytes = bytesDone(s);
      if (s.lastTime > 0 && now > s.lastTime) {
        const instant = ((bytes - s.lastBytes) * 1000) / (now - s.lastTime);
        s.speed = s.speed === 0 ? instant : s.speed * 0.7 + instant * 0.3;
      }
      s.lastBytes = bytes;
      s.lastTime = now;
      return { ...t, sessions, offers: t.offers.filter((o) => o.session !== e.session), pairing: t.pairing.filter((p) => p.session !== e.session) };
    }
    case "itemCompleted": {
      const s = get(e.session);
      s.completed += 1;
      if (e.path) s.lastPath = e.path;
      return { ...t, sessions };
    }
    case "itemFailed": {
      const s = get(e.session);
      s.failed += 1;
      return { ...t, sessions };
    }
    case "textReceived":
      return {
        ...t,
        texts: [...t.texts, { session: e.session, peer: sessions[e.session]?.peer ?? null, text: e.text }],
      };
    case "sessionDone": {
      const s = get(e.session, e.role);
      s.status = "done";
      s.peer = s.peer ?? e.peer;
      s.completed = e.completed;
      s.failed = e.failed;
      return { ...t, sessions, offers: t.offers.filter((o) => o.session !== e.session), pairing: t.pairing.filter((p) => p.session !== e.session) };
    }
    case "sessionFailed": {
      const s = get(e.session, e.role);
      s.status = "failed";
      s.failure = e.kind;
      return { ...t, sessions, offers: t.offers.filter((o) => o.session !== e.session), pairing: t.pairing.filter((p) => p.session !== e.session) };
    }
    case "dismiss": {
      delete sessions[e.session];
      return { ...t, sessions };
    }
    case "dismissText":
      return { ...t, texts: t.texts.filter((_, i) => i !== e.index) };
    default:
      return t;
  }
}
