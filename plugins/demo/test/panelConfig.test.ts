// The Dashboard panel's reading of its context and settings, which come from a file that may come
// from git: anything unexpected falls back to the defaults.

import { describe, expect, it } from "vitest";
import { isHistory, isProbe } from "../views/checks.ts";
import { DEFAULT_DICE, diceArgs, readConfig, readContext, saveFailure } from "../views/panelConfig.ts";

describe("readConfig", () => {
  it("keeps a known choice", () => {
    expect(readConfig({ dice: "1d20" })).toEqual({ dice: "1d20" });
  });

  it.each([undefined, null, [], "2d6", { dice: "9d9" }, { dice: 6 }, { other: "1d6" }])("falls back on the default for %j", (config) => {
    expect(readConfig(config)).toEqual({ dice: DEFAULT_DICE });
  });

  it("drops keys it does not know", () => {
    expect(readConfig({ dice: "3d6", extra: { deep: true } })).toEqual({ dice: "3d6" });
  });
});

describe("readContext", () => {
  it("reads the dashboard's context", () => {
    expect(readContext({ instance: "p_1", dashboard: "d_1", columns: 2, rows: "fit", config: { dice: "1d6" } }))
      .toEqual({ config: { dice: "1d6" } });
  });

  it("survives a context of another shape", () => {
    expect(readContext({ instance: 4, columns: 9, config: "x" })).toEqual({ config: { dice: DEFAULT_DICE } });
    expect(readContext(null)).toEqual({ config: { dice: DEFAULT_DICE } });
  });
});

describe("diceArgs", () => {
  it("turns a choice into the roll handler's arguments", () => {
    expect(diceArgs("2d6")).toEqual({ count: 2, sides: 6 });
    expect(diceArgs("1d20")).toEqual({ count: 1, sides: 20 });
  });
});

describe("saveFailure", () => {
  const err = (code: string, message: string) => Object.assign(new Error(message), { code });

  it("names each way saveConfig rejects", () => {
    expect(saveFailure(err("refused", "Too large: at most 16 KB."))).toEqual({ key: "saveRefused", reason: "Too large: at most 16 KB." });
    expect(saveFailure(err("no-host", "x")).key).toBe("saveNoHost");
    expect(saveFailure(err("timeout", "x")).key).toBe("saveTimeout");
    expect(saveFailure(err("disposed", "gone")).key).toBe("saveFailed");
    expect(saveFailure("odd")).toEqual({ key: "saveFailed", reason: "odd" });
  });
});

describe("isProbe", () => {
  it("accepts the backend's probe and refuses another shape", () => {
    expect(isProbe({ what: "read-workspace", path: "/workspace", allowed: true, message: "x" })).toBe(true);
    expect(isProbe({ what: "leave-sandbox", path: "/data/../f", allowed: false })).toBe(true);
    expect(isProbe({ what: "other", path: "/x", allowed: true })).toBe(false);
    expect(isProbe({ what: "read-workspace", allowed: true })).toBe(false);
    expect(isProbe({ what: "read-workspace", path: "/x", allowed: "yes" })).toBe(false);
    expect(isProbe(null)).toBe(false);
  });
});

describe("isHistory", () => {
  it("accepts the backend's history and refuses another shape", () => {
    expect(isHistory({ count: 1, recent: [{ count: 2, sides: 6, rolls: [1, 2], total: 3 }] })).toBe(true);
    expect(isHistory({ count: 0, recent: [] })).toBe(true);
    expect(isHistory({ count: 1, recent: [{ rolls: [1], total: 1 }] })).toBe(false);
    expect(isHistory({ count: "1", recent: [] })).toBe(false);
    expect(isHistory(null)).toBe(false);
  });
});
