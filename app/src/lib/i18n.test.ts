import { describe, expect, it } from "vitest";
import { detectLang, dictionaries, itemsLabel, translate } from "./i18n";

describe("i18n", () => {
  it("has the same keys and placeholders in every language", () => {
    const placeholders = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort();
    for (const key of Object.keys(dictionaries.en) as (keyof typeof dictionaries.en)[]) {
      expect(dictionaries.es[key], key).toBeTruthy();
      expect(placeholders(dictionaries.es[key]), key).toEqual(placeholders(dictionaries.en[key]));
    }
    expect(Object.keys(dictionaries.es).length).toBe(Object.keys(dictionaries.en).length);
  });

  it("fills placeholders", () => {
    expect(translate("en", "sendTo", { name: "Still River" })).toBe("Send to Still River");
    expect(translate("es", "sendTo", { name: "Río Quieto" })).toBe("Enviar a Río Quieto");
  });

  it("picks the language from the browser list", () => {
    expect(detectLang(["es-UY", "en"])).toBe("es");
    expect(detectLang(["fr", "en-GB"])).toBe("en");
    expect(detectLang([])).toBe("en");
  });

  it("pluralizes item counts", () => {
    expect(itemsLabel("en", 1)).toBe("1 item");
    expect(itemsLabel("es", 3)).toBe("3 elementos");
  });
});
