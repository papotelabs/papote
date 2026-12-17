// What the views work out before drawing: where the provider stands, where its key comes from, the
// panel's service filter, the status page's looks, and the checks of what the backend answers.

import { describe, expect, it } from "vitest";
import { isStatusRead, providerReadOf, refreshMinutesOf, type ProviderRow } from "../shared/types.ts";
import { columnsOf, httpsOnly, isoMs, keyFrom, overallLook, overallText, providerLook, providerState, serviceLook, troubled } from "../views/model.ts";

const ROW: ProviderRow = {
  id: "openai", label: "OpenAI", state: "available", detail: "Key from OPENAI_API_KEY", problem: null,
  models: [{ id: "gpt-5.2", label: "GPT-5.2" }], key: { variable: "OPENAI_API_KEY", variableSet: true, saved: null },
};
const served = (over: Partial<ProviderRow> = {}) => ({ provider: { ...ROW, ...over } });

describe("the provider's state", () => {
  it("is absent when Papote lists no OpenAI provider", () => {
    expect(providerState({ provider: null })).toBe("absent");
    expect(providerLook("absent")).toEqual({ state: "idle" });
  });

  it("follows the row's state and problem", () => {
    expect(providerState(served())).toBe("available");
    expect(providerState(served({ state: "not-configured", problem: "no-key" }))).toBe("noKey");
    expect(providerState(served({ state: "not-configured", problem: "key-locked" }))).toBe("keyLocked");
    expect(providerState(served({ state: "not-configured", problem: "check-failed" }))).toBe("problem");
    expect(providerState(served({ state: "not-supported-yet" }))).toBe("unsupported");
    expect(providerLook("available").state).toBe("succeeded");
    expect(providerLook("noKey").state).toBe("failed");
    expect(providerLook("keyLocked")).toEqual({ state: "warning", icon: "lock" });
  });
});

describe("the key's source", () => {
  it("is the variable first, then the secret store, never the key", () => {
    const key = { variable: "OPENAI_API_KEY", variableSet: true, saved: true };
    expect(keyFrom(key)).toBe("variable");
    expect(keyFrom({ ...key, variableSet: false })).toBe("saved");
    expect(keyFrom({ ...key, variableSet: false, saved: null })).toBe("locked");
    expect(keyFrom({ ...key, variableSet: false, saved: false })).toBe("none");
  });
});

describe("the checks of the backend's answers", () => {
  it("takes a provider read, a row or null, and refuses anything else", () => {
    expect(providerReadOf({ provider: null })).toEqual({ provider: null });
    expect(providerReadOf(served())).toEqual(served());
    expect(providerReadOf({ provider: { ...ROW, models: [{ id: 1 }] } })).toBeUndefined();
    expect(providerReadOf({ provider: { ...ROW, key: { variable: "X" } } })).toBeUndefined();
    expect(providerReadOf({ provider: "yes" })).toBeUndefined();
    expect(providerReadOf({})).toBeUndefined();
    expect(providerReadOf(null)).toBeUndefined();
  });

  it("takes a status read and the refresh interval", () => {
    const status = { indicator: "none", description: "", url: "https://status.openai.com", updatedAt: null, components: [], incidents: [] };
    expect(isStatusRead({ readAt: 1, status })).toBe(true);
    expect(isStatusRead({ readAt: "1", status })).toBe(false);
    expect(isStatusRead({ readAt: 1, status: { ...status, components: [{ name: "APIs" }] } })).toBe(false);
    expect(refreshMinutesOf({ refreshMinutes: 10 })).toBe(10);
    expect(refreshMinutesOf({ refreshMinutes: 0 })).toBeNull();
    expect(refreshMinutesOf({ refreshMinutes: 2.5 })).toBeNull();
  });
});

describe("the status page", () => {
  it("lists only the services that are not operational for the panel", () => {
    const list = [{ name: "APIs", status: "operational" }, { name: "ChatGPT", status: "partial_outage" }];
    expect(troubled(list)).toEqual([{ name: "ChatGPT", status: "partial_outage" }]);
  });

  it("gives each state and indicator its look, and words", () => {
    expect(serviceLook("operational").state).toBe("succeeded");
    expect(serviceLook("degraded_performance").state).toBe("warning");
    expect(serviceLook("under_maintenance")).toEqual({ state: "idle", icon: "wrench" });
    expect(serviceLook("major_outage").state).toBe("error");
    expect(overallLook("none").state).toBe("succeeded");
    expect(overallLook("critical").state).toBe("error");
    expect(overallText("none", "All Systems Operational", "All systems operational")).toBe("All systems operational");
    expect(overallText("minor", "", "x")).toBe("minor");
  });

  it("keeps only https links, reads ISO times and the dashboard's columns", () => {
    expect(httpsOnly("javascript:alert(1)")).toBeNull();
    expect(httpsOnly("https://status.openai.com")).toBe("https://status.openai.com");
    expect(isoMs("nope")).toBeNull();
    expect(isoMs("2026-12-17T10:00:00Z")).toBe(Date.UTC(2026, 11, 17, 10));
    expect(columnsOf({ columns: 3 })).toBe(3);
    expect(columnsOf({ columns: 9 })).toBe(2);
    expect(columnsOf(null)).toBe(2);
  });
});
