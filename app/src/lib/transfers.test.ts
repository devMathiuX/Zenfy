import { describe, expect, it } from "vitest";
import type { Peer } from "./api";
import { applyEvent, bytesDone, emptyTransfers, totalBytes } from "./transfers";

const peer: Peer = { id: "abc", name: "Still River", deviceType: "laptop" };

describe("transfers reducer", () => {
  it("tracks a send from start to done", () => {
    let t = emptyTransfers();
    t = applyEvent(t, { type: "localSend", session: 1, peer }, 0);
    t = applyEvent(t, { type: "sessionStarted", session: 1, role: "sender" }, 0);
    expect(t.sessions[1]?.status).toBe("waiting");
    t = applyEvent(t, { type: "progress", session: 1, items: [{ itemId: 0, done: 500, total: 1000 }] }, 1000);
    t = applyEvent(t, { type: "progress", session: 1, items: [{ itemId: 0, done: 1000, total: 1000 }] }, 2000);
    const s = t.sessions[1]!;
    expect(s.status).toBe("running");
    expect(bytesDone(s)).toBe(1000);
    expect(totalBytes(s)).toBe(1000);
    expect(s.speed).toBeCloseTo(500);
    t = applyEvent(t, { type: "sessionDone", session: 1, role: "sender", peer, completed: 1, failed: 0, bytes: 1000 }, 2100);
    expect(t.sessions[1]?.status).toBe("done");
    expect(t.sessions[1]?.peer?.name).toBe("Still River");
  });

  it("clears an offer once the transfer fails", () => {
    let t = emptyTransfers();
    t = applyEvent(t, {
      type: "incomingOffer",
      session: 2,
      peer,
      verified: false,
      total: 10,
      items: [{ id: 0, path: "a.txt", kind: "file", size: 10, text: null, ok: true }],
    }, 0);
    expect(t.offers).toHaveLength(1);
    expect(totalBytes(t.sessions[2]!)).toBe(10);
    t = applyEvent(t, { type: "sessionFailed", session: 2, role: "receiver", kind: "cancelled" }, 1);
    expect(t.offers).toHaveLength(0);
    expect(t.sessions[2]?.failure).toBe("cancelled");
  });

  it("names the device as soon as the pairing code arrives", () => {
    let t = emptyTransfers();
    t = applyEvent(t, { type: "sessionStarted", session: 4, role: "receiver" }, 0);
    t = applyEvent(t, { type: "pairingCode", session: 4, peer, digits: "123456", emoji: [], changed: false }, 1);
    expect(t.sessions[4]?.peer?.name).toBe("Still River");
    expect(t.pairing).toHaveLength(1);
  });

  it("keeps received text with the sender's name", () => {
    let t = emptyTransfers();
    t = applyEvent(t, { type: "incomingOffer", session: 3, peer, verified: true, total: 0, items: [] }, 0);
    t = applyEvent(t, { type: "textReceived", session: 3, text: "hola" }, 1);
    expect(t.texts[0]).toEqual({ session: 3, peer, text: "hola" });
    t = applyEvent(t, { type: "dismissText", index: 0 }, 2);
    expect(t.texts).toHaveLength(0);
  });
});
