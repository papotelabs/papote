// The views' model and the check of the backend's answer, without drawing.

import { describe, expect, it } from "vitest";
import { chosenBy, columnsOf, defaultModel, hasKey, keyLook, keyRefused, modelLabel, pricedCount, priceOf, stateLook, statusOf as checked, strings as words } from "@papote/plugin-common/keyed";
import { PLUGIN } from "../views/plugin.ts";

const statusOf = (v: unknown) => checked(v, PLUGIN);
const strings = (locale: string) => words(PLUGIN, locale);

const RAW = {
  provider: "mammouth", label: "Mammouth", state: "available", detail: "Key from MAMMOUTH_API_KEY", problem: null, isDefault: true,
  key: { found: "env", variable: "MAMMOUTH_API_KEY", secret: "apiKey" },
  models: [
    { id: "claude-opus-5-5", label: "Claude Opus 5.5", price: { input: 4, output: 20 } },
    { id: "mammouth-recommended", label: "", price: null },
  ],
  modelsFrom: "api", listFailed: null,
  tiers: [
    { tier: "best", model: "claude-opus-5-5", saved: null, suggested: "claude-opus-5-5", standsIn: null },
    { tier: "fast", model: null, saved: null, suggested: null, standsIn: "balanced" },
    { tier: "balanced", model: "claude-sonnet-5-5", saved: "claude-sonnet-5-5", suggested: "claude-sonnet-5-5", standsIn: null },
  ],
  detectedAt: 1_765_000_000_000,
};

describe("statusOf", () => {
  it("reads the core's answer, tiers in their order, prices kept", () => {
    const st = statusOf(RAW)!;
    expect(st.tiers.map((t) => t.tier)).toEqual(["fast", "balanced", "best"]);
    expect(st.models.map((m) => [m.label, m.price])).toEqual([["Claude Opus 5.5", { input: 4, output: 20 }], ["mammouth-recommended", null]]);
    expect(st.isDefault).toBe(true);
    expect(st.detectedAt).toBe(1_765_000_000_000);
  });

  it("refuses what is not a status, and drops rows that do not read", () => {
    expect(statusOf(null)).toBeUndefined();
    expect(statusOf({ ...RAW, state: "on" })).toBeUndefined();
    expect(statusOf({ ...RAW, key: { found: "disk" } })).toBeUndefined();
    expect(statusOf({ ...RAW, models: null })).toBeUndefined();
    const st = statusOf({ ...RAW, models: [{ id: "" }, 3, { id: "a" }], tiers: [{ tier: "slow" }, { tier: "best", standsIn: "x" }], detectedAt: "now" })!;
    expect(st.models).toEqual([{ id: "a", label: "a", price: null }]);
    expect(st.tiers).toEqual([{ tier: "best", model: null, saved: null, suggested: null, standsIn: null }]);
    expect(st.detectedAt).toBeNull();
  });

  it("fills the key's names when an older core leaves them out", () => {
    const st = statusOf({ ...RAW, key: { found: "none" } })!;
    expect(st.key).toEqual({ found: "none", variable: "MAMMOUTH_API_KEY", secret: "apiKey" });
    expect(statusOf({ ...RAW, modelsFrom: "elsewhere" })!.modelsFrom).toBe("built-in");
  });
});

describe("priceOf", () => {
  it("keeps a price of two amounts, and nothing else", () => {
    expect(priceOf({ input: 0.1, output: 0.5 })).toEqual({ input: 0.1, output: 0.5 });
    expect(priceOf({ input: 0, output: 0, extra: 1 })).toEqual({ input: 0, output: 0 });
    expect(priceOf(null)).toBeNull();
    expect(priceOf({ input: 1 })).toBeNull();
    expect(priceOf({ input: "1", output: 2 })).toBeNull();
    expect(priceOf({ input: -1, output: 2 })).toBeNull();
    expect(priceOf({ input: Number.NaN, output: 2 })).toBeNull();
  });

  it("is written in US dollars in the locale's way", () => {
    expect(strings("en").usd(4)).toBe("$4.00");
    expect(strings("en").usd(1.36)).toBe("$1.36");
    expect(strings("en").usd(0.075)).toBe("$0.075");
    expect(strings("fr-FR").usd(1.36)).toMatch(/^1,36\s\$US$/);
  });
});

describe("the model", () => {
  const st = statusOf(RAW)!;

  it("gives the states and the key their looks", () => {
    expect(stateLook("available").state).toBe("succeeded");
    expect(stateLook("not-configured").state).toBe("warning");
    expect(stateLook("not-supported-yet").state).toBe("idle");
    expect(keyLook("env").state).toBe("succeeded");
    expect(keyLook("secret").state).toBe("succeeded");
    expect(keyLook("locked")).toEqual({ state: "warning", icon: "lock" });
    expect(keyLook("none").state).toBe("failed");
    expect(keyLook("env", true)).toEqual({ state: "failed", icon: "key-round" });
    expect(keyLook("secret", true)).toEqual({ state: "failed", icon: "key-round" });
  });

  it("says whether a key was found, and whether Mammouth refused it", () => {
    expect(keyRefused(st)).toBe(false);
    expect(keyRefused({ ...st, problem: "bad-key" })).toBe(true);
    expect(keyRefused({ ...st, problem: "no-key" })).toBe(false);
    expect(hasKey(st)).toBe(true);
    expect(hasKey({ ...st, key: { ...st.key, found: "secret" } })).toBe(true);
    expect(hasKey({ ...st, key: { ...st.key, found: "locked" } })).toBe(false);
    expect(hasKey({ ...st, key: { ...st.key, found: "none" } })).toBe(false);
  });

  it("takes the balanced tier's model as the default, and names models by label", () => {
    expect(defaultModel(st)).toBe("claude-sonnet-5-5");
    expect(defaultModel({ ...st, tiers: [] })).toBeNull();
    expect(modelLabel(st, "claude-opus-5-5")).toBe("Claude Opus 5.5");
    expect(modelLabel(st, "claude-sonnet-5-5")).toBe("claude-sonnet-5-5");
  });

  it("counts the models with a price", () => {
    expect(pricedCount(st)).toBe(1);
    expect(pricedCount({ ...st, models: [] })).toBe(0);
  });

  it("says who chose a tier's model", () => {
    const row = { tier: "best" as const, model: "a", saved: null, suggested: "a", standsIn: null };
    expect(chosenBy(row)).toBe("papote");
    expect(chosenBy({ ...row, saved: "a" })).toBe("you");
    expect(chosenBy({ ...row, saved: "gone" })).toBe("gone");
  });

  it("reads the Dashboard's columns", () => {
    expect(columnsOf({ columns: 3 })).toBe(3);
    expect(columnsOf({ columns: 9 })).toBe(1);
    expect(columnsOf(null)).toBe(1);
  });
});
