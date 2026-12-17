import { describe, expect, it } from "vitest";
import { parsePrefs } from "./prefs";

describe("parsePrefs", () => {
  it("falls back to system for missing or bad values", () => {
    expect(parsePrefs(null)).toEqual({ theme: "system", lang: "system" });
    expect(parsePrefs("{not json")).toEqual({ theme: "system", lang: "system" });
    expect(parsePrefs('{"theme":"neon","lang":"fr"}')).toEqual({ theme: "system", lang: "system" });
    expect(parsePrefs('{"theme":"dark","lang":"es"}')).toEqual({ theme: "dark", lang: "es" });
  });
});
