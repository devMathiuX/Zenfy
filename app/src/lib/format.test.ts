import { describe, expect, it } from "vitest";
import { formatBytes, formatDuration, formatSpeed } from "./format";

describe("format", () => {
  it("formats sizes in decimal units", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(999)).toBe("999 B");
    expect(formatBytes(1500)).toBe("1.5 KB");
    expect(formatBytes(41_940_000)).toBe("41.9 MB");
    expect(formatBytes(2_147_483_648)).toBe("2.15 GB");
    expect(formatBytes(1500, "es")).toBe("1,5 KB");
  });

  it("formats speed and time left", () => {
    expect(formatSpeed(12_500_000)).toBe("12.5 MB/s");
    expect(formatDuration(4.2)).toBe("5 s");
    expect(formatDuration(125)).toBe("2 min 5 s");
    expect(formatDuration(3700)).toBe("1 h 1 min");
    expect(formatDuration(Infinity)).toBe("");
  });
});
