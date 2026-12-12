// The demo's words (views/strings.ts): placeholders, plurals, numbers and the fallback to English.

import { describe, expect, it } from "vitest";
import { strings } from "../views/strings.ts";

describe("strings", () => {
  it("fills named placeholders and leaves an unknown one as it is", () => {
    const s = strings("en");
    expect(s.t("dice", { count: 2, sides: 6 })).toBe("2d6");
    expect(s.t("intro", { tool: "demo.roll_dice" })).toContain("with the demo.roll_dice tool");
    expect(s.t("rollFailed")).toBe("The roll failed: {reason}");
  });

  it("chooses the plural form by count", () => {
    const s = strings("en");
    expect(s.plural("rollsSoFar", 1)).toBe("1 roll so far");
    expect(s.plural("rollsSoFar", 0)).toBe("0 rolls so far");
    expect(s.plural("rollsSoFar", 1200)).toBe("1,200 rolls so far");
  });

  it("formats numbers in the locale", () => {
    expect(strings("en").count(1234567)).toBe("1,234,567");
    expect(strings("de").count(1234567)).toBe("1.234.567");
  });

  it("falls back to English for a locale it has no words for, or does not know", () => {
    expect(strings("fr").t("title")).toBe("Dice");
    expect(strings("fr").locale).toBe("fr");
    expect(strings("not a locale").locale).toBe("en");
    expect(strings("not a locale").t("title")).toBe("Dice");
  });
});

describe("hostile variables", () => {
  it("does not read a variable from the prototype chain", () => {
    const s = strings("en");
    // "constructor" and "__proto__" are not own keys of the variables: the placeholder stays.
    expect(s.t("linkOpened", {})).not.toContain("function");
    expect(s.t("backendFailed", {})).toContain("{reason}");
    expect(s.t("backendFailed", JSON.parse('{"__proto__":"x"}') as Record<string, string>)).toContain("{reason}");
  });
});
