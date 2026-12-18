import { describe, expect, it } from "vitest";
import { FAST_MS, SLOW_MS, nextRefreshDelay } from "./refresh";

describe("nextRefreshDelay", () => {
  it("searches often right after waking", () => {
    expect(nextRefreshDelay(0)).toBe(FAST_MS);
    expect(nextRefreshDelay(19_999)).toBe(FAST_MS);
  });
  it("slows down afterwards", () => {
    expect(nextRefreshDelay(20_000)).toBe(SLOW_MS);
    expect(nextRefreshDelay(600_000)).toBe(SLOW_MS);
  });
});
