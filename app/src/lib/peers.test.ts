import { describe, expect, it } from "vitest";
import type { Peer } from "./api";
import { upsertPeer } from "./peers";

const peer = (id: string, name = id): Peer => ({ id, name, deviceType: "phone" });

describe("upsertPeer", () => {
  it("keeps a device in its place when it is seen again or renamed", () => {
    let list = [peer("a"), peer("b"), peer("c")];
    list = upsertPeer(list, peer("a", "Renamed"));
    expect(list.map((p) => p.id)).toEqual(["a", "b", "c"]);
    expect(list[0]?.name).toBe("Renamed");
  });

  it("inserts new devices in order", () => {
    expect(upsertPeer([peer("a"), peer("c")], peer("b")).map((p) => p.id)).toEqual([
      "a",
      "b",
      "c",
    ]);
  });
});
