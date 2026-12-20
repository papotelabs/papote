// The views' model and the check of the backend's answer, without drawing.

import { describe, expect, it } from "vitest";
import { chosenBy, columnsOf, defaultModel, hasKey, keyLook, keyRefused, modelLabel, priceOf, stateLook, statusOf as checked, strings as words } from "@papote/plugin-common/keyed";
import { PLUGIN } from "../views/plugin.ts";

const statusOf = (v: unknown) => checked(v, PLUGIN);
const strings = (locale: string) => words(PLUGIN, locale);

const RAW = {
  provider: "mistral", label: "Mistral", state: "available", detail: "Key from MISTRAL_API_KEY", problem: null, isDefault: true,
  key: { found: "env", variable: "MISTRAL_API_KEY", secret: "apiKey" },
  models: [{ id: "mistral-large-latest", label: "Mistral Large", price: { input: 2, output: 6 } }, { id: "ministral-8b-latest", label: "", price: null }],
  modelsFrom: "api", listFailed: null,
  tiers: [
    { tier: "best", model: "mistral-large-latest", saved: null, suggested: "mistral-large-latest", standsIn: null },
    { tier: "fast", model: null, saved: null, suggested: null, standsIn: "balanced" },
    { tier: "balanced", model: "mistral-medium-latest", saved: "mistral-medium-latest", suggested: "mistral-medium-latest", standsIn: null },
  ],
  detectedAt: 1_765_000_000_000,
};

describe("statusOf", () => {
  it("reads the core's answer, tiers in their order, prices kept", () => {
    const st = statusOf(RAW)!;
    expect(st.tiers.map((t) => t.tier)).toEqual(["fast", "balanced", "best"]);
    expect(st.models.map((m) => [m.label, m.price])).toEqual([["Mistral Large", { input: 2, output: 6 }], ["ministral-8b-latest", null]]);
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
    expect(st.key).toEqual({ found: "none", variable: "MISTRAL_API_KEY", secret: "apiKey" });
    expect(statusOf({ ...RAW, modelsFrom: "elsewhere" })!.modelsFrom).toBe("built-in");
  });

  it("keeps the bad-key problem and a failed list's reason", () => {
    const st = statusOf({ ...RAW, state: "not-configured", problem: "bad-key", modelsFrom: "built-in", listFailed: "timed out" })!;
    expect(st.problem).toBe("bad-key");
    expect(st.modelsFrom).toBe("built-in");
    expect(st.listFailed).toBe("timed out");
  });
});

describe("priceOf", () => {
  it("keeps a price of two amounts, and nothing else", () => {
    expect(priceOf({ input: 0.1, output: 0.3 })).toEqual({ input: 0.1, output: 0.3 });
    expect(priceOf({ input: 0, output: 0, extra: 1 })).toEqual({ input: 0, output: 0 });
    expect(priceOf(null)).toBeNull();
    expect(priceOf({ input: 1 })).toBeNull();
    expect(priceOf({ input: "1", output: 2 })).toBeNull();
    expect(priceOf({ input: -1, output: 2 })).toBeNull();
    expect(priceOf({ input: Number.NaN, output: 2 })).toBeNull();
  });

  it("is written in US dollars in the locale's way", () => {
    expect(strings("en").usd(2)).toBe("$2.00");
    expect(strings("en").usd(0.04)).toBe("$0.04");
    expect(strings("en").usd(0.075)).toBe("$0.075");
    expect(strings("fr-FR").usd(1.5)).toMatch(/^1,50\s\$US$/);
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

  it("says whether a key was found, and whether Mistral refused it", () => {
    expect(keyRefused(st)).toBe(false);
    expect(keyRefused({ ...st, problem: "bad-key" })).toBe(true);
    expect(keyRefused({ ...st, problem: "no-key" })).toBe(false);
    expect(hasKey(st)).toBe(true);
    expect(hasKey({ ...st, key: { ...st.key, found: "secret" } })).toBe(true);
    expect(hasKey({ ...st, key: { ...st.key, found: "locked" } })).toBe(false);
    expect(hasKey({ ...st, key: { ...st.key, found: "none" } })).toBe(false);
  });

  it("takes the balanced tier's model as the default, and names models by label", () => {
    expect(defaultModel(st)).toBe("mistral-medium-latest");
    expect(defaultModel({ ...st, tiers: [] })).toBeNull();
    expect(modelLabel(st, "mistral-large-latest")).toBe("Mistral Large");
    expect(modelLabel(st, "mistral-medium-latest")).toBe("mistral-medium-latest");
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
