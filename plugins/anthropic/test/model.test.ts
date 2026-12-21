// The views' model: the rate-limit meters, the status mapping, the state marks, and the checks of
// the backend's answers (a key's value is never a field they accept or draw).

import { describe, expect, it } from "vitest";
import { isApiRead, isStatusRead } from "../shared/types.ts";
import { apiStatus, columnsOf, httpsOnly, isoMs, keyAccepted, keyLook, limitMeters, overallLook, serviceLook, stateLook } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const READ = {
  apiKey: "stored", state: "configured", httpStatus: 200, problem: null,
  models: [{ id: "claude-opus-5-5", name: "Claude Opus 5.5", createdAt: null }], modelsMore: false,
  limits: [{ kind: "requests", limit: 4000, remaining: 3999, reset: "2026-12-17T10:00:12Z" }], readAt: 1,
};

describe("the rate-limit meters", () => {
  it("give the share left, its tone and the reset time", () => {
    const [ok, low, spent, unsaid, noLimit] = limitMeters([
      { kind: "requests", limit: 4000, remaining: 3000, reset: "2026-12-17T10:00:12Z" },
      { kind: "tokens", limit: 1000, remaining: 200, reset: null },
      { kind: "input-tokens", limit: 1000, remaining: 50, reset: "not a time" },
      { kind: "output-tokens", limit: null, remaining: null, reset: null },
      { kind: "tokens", limit: 0, remaining: 0, reset: null },
    ]);
    expect(ok).toMatchObject({ left: 0.75, tone: "neutral", resetAt: Date.parse("2026-12-17T10:00:12Z") });
    expect(low).toMatchObject({ left: 0.2, tone: "warning", resetAt: null });
    expect(spent).toMatchObject({ left: 0.05, tone: "danger", resetAt: null });
    expect(unsaid).toMatchObject({ left: null, tone: "neutral" });
    expect(noLimit?.left).toBeNull();
  });

  it("keeps a remainder above its limit at full", () => {
    expect(limitMeters([{ kind: "requests", limit: 10, remaining: 12, reset: null }])[0]?.left).toBe(1);
  });
});

describe("the status mapping", () => {
  it("takes the API service's worst state, else the overall indicator", () => {
    expect(apiStatus([{ name: "Claude API", status: "operational" }, { name: "API EU", status: "partial_outage" }], "none")).toBe("partial_outage");
    expect(apiStatus([], "none")).toBe("operational");
    expect(apiStatus([], "minor")).toBe("degraded_performance");
    expect(apiStatus([], "major")).toBe("partial_outage");
    expect(apiStatus([], "critical")).toBe("major_outage");
    expect(apiStatus([], "maintenance")).toBe("under_maintenance");
  });

  it("marks services, the indicator, the state and the key", () => {
    expect(serviceLook("operational").state).toBe("succeeded");
    expect(serviceLook("degraded_performance").state).toBe("warning");
    expect(serviceLook("under_maintenance")).toEqual({ state: "idle", icon: "wrench" });
    expect(serviceLook("major_outage").state).toBe("error");
    expect(overallLook("none").state).toBe("succeeded");
    expect(overallLook("critical").state).toBe("error");
    expect(stateLook("configured").state).toBe("succeeded");
    expect(stateLook("rejected").state).toBe("failed");
    // A warning, as the key-based providers (Mammouth, Mistral, OpenAI) draw the same state.
    expect(stateLook("notConfigured")).toEqual({ state: "warning" });
    expect(stateLook("locked")).toEqual({ state: "warning", icon: "lock" });
    expect(stateLook("environment")).toEqual({ state: "succeeded", icon: "terminal" });
    expect(keyLook("stored")).toEqual({ state: "succeeded", icon: "key-round" });
    expect(keyLook("env")).toEqual({ state: "succeeded", icon: "terminal" });
    expect(keyLook("locked")).toEqual({ state: "warning", icon: "lock" });
    expect(keyLook("missing").state).toBe("idle");
    expect(keyLook("unknown").state).toBe("warning");
  });

  it("falls back to warning for an unknown state, and rates the worst of unknown services", () => {
    expect(stateLook("somethingNew" as never)).toEqual({ state: "warning" });
    expect(apiStatus([{ name: "a", status: "operational" }], "critical")).toBe("operational");
    expect(apiStatus([{ name: "a", status: "major_outage" }, { name: "b", status: "weird" }], "none")).toBe("weird");
  });

  it("keeps only https addresses and valid ISO times", () => {
    expect(httpsOnly("https://status.claude.com")).toBe("https://status.claude.com");
    expect(httpsOnly("http://x")).toBeNull();
    expect(httpsOnly("javascript:alert(1)")).toBeNull();
    expect(httpsOnly(null)).toBeNull();
    expect(httpsOnly(undefined)).toBeNull();
    expect(isoMs("2026-12-17T10:00:12Z")).toBe(Date.parse("2026-12-17T10:00:12Z"));
    expect(isoMs("nope")).toBeNull();
    expect(isoMs(null)).toBeNull();
    expect(isoMs("")).toBeNull();
  });

  it("accepts a key only when the state is configured", () => {
    expect(keyAccepted({ ...READ, state: "configured" } as never)).toBe(true);
    expect(keyAccepted({ ...READ, state: "rejected" } as never)).toBe(false);
  });

  it("reads the Dashboard's columns", () => {
    expect(columnsOf({ columns: 1.5 })).toBe(1);
    expect(columnsOf({ columns: 0 })).toBe(1);
    expect(columnsOf({ columns: "2" })).toBe(1);
    expect(columnsOf(undefined)).toBe(1);
    expect(columnsOf({ columns: 3 })).toBe(3);
    expect(columnsOf({ columns: 9 })).toBe(1);
    expect(columnsOf(null)).toBe(1);
  });
});

describe("the checks of the answers", () => {
  it("accept an API read and refuse one from another shape", () => {
    expect(isApiRead(READ)).toBe(true);
    expect(isApiRead({ ...READ, apiKey: "sk-ant-x" })).toBe(false);
    expect(isApiRead({ ...READ, state: "great" })).toBe(false);
    expect(isApiRead({ ...READ, limits: [{ kind: "requests", limit: -1, remaining: 0, reset: null }] })).toBe(false);
    for (const [apiKey, state] of [["missing", "notConfigured"], ["env", "environment"], ["locked", "locked"], ["unknown", "notConfigured"]]) {
      expect(isApiRead({ ...READ, models: null, limits: [], apiKey, state })).toBe(true);
    }
    // An older backend's answer (`key: { secret, environment }`, no `apiKey`) is another shape.
    expect(isApiRead({ ...READ, apiKey: undefined, key: { secret: "stored", environment: "unknown" } })).toBe(false);
  });

  it("accept a status read with the API's part only", () => {
    const st = { indicator: "none", description: "", url: "https://status.claude.com", updatedAt: null, api: [], incidents: [] };
    expect(isStatusRead({ status: st, readAt: 1 })).toBe(true);
    expect(isStatusRead({ status: { ...st, api: [{ name: 1 }] }, readAt: 1 })).toBe(false);
  });

  it("have a word for every state and key place", () => {
    const s = strings("en");
    for (const state of ["configured", "rejected", "environment", "notConfigured", "locked", "unknown"]) expect(s.word("state", state)).not.toBe(state);
    for (const where of ["stored", "env", "missing", "locked", "unknown"]) expect(s.word("found", where)).not.toBe(where);
    for (const kind of ["requests", "tokens", "input-tokens", "output-tokens"]) expect(s.word("kind", kind)).toMatch(/per minute/);
  });
});
