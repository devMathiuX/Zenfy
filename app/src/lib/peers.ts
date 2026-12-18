// The device list's order. Devices are kept sorted by ID, the same order the
// core uses, so each device keeps its place on screen when it is seen again,
// renamed, or another device comes and goes.

import type { Peer } from "./api";

export function sortPeers(peers: Peer[]): Peer[] {
  return [...peers].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

/** Adds a device, or updates it in place. */
export function upsertPeer(peers: Peer[], peer: Peer): Peer[] {
  return sortPeers([...peers.filter((p) => p.id !== peer.id), peer]);
}
