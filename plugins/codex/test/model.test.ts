// The views' model (views/model.ts) and the answers' checks (shared/types.ts), without drawing.

import { describe, expect, it } from "vitest";
import { cliOf, isStatusRead, refreshMinutesOf } from "../shared/types.ts";
import { cliState, columnsOf, httpsOnly, isoMs, overallLook, overallText, serviceLook, troubled } from "../views/model.ts";
import { strings } from "../views/strings.ts";

const s = strings("en");

describe("the CLI's answer", () => {
  it("takes today's backend answer, the sign-in left unknown", () => {
    expect(cliOf({ found: true, version: "0.98.0", problem: null, detectedAt: 5 })).toEqual({
      found: true, version: "0.98.0", problem: null, detectedAt: 5, path: null, signedIn: null, signInMethod: null,
    });
  });

  it("takes a sign-in when a backend says it", () => {
    const c = cliOf({ found: true, version: "1.0.0", problem: null, path: "C:\\x\\codex.exe", signedIn: true, signInMethod: "ChatGPT" });
    expect(c).toMatchObject({ signedIn: true, signInMethod: "ChatGPT", path: "C:\\x\\codex.exe" });
  });

  it("refuses what is not one", () => {
    expect(cliOf(null)).toBeUndefined();
    expect(cliOf({ version: "1" })).toBeUndefined();
    expect(cliOf({ found: true, version: 3 })).toBeUndefined();
    expect(cliOf({ found: true, signedIn: "yes" })).toBeUndefined();
    expect(cliOf({ found: true, detectedAt: "now" })).toBeUndefined();
  });

  it("says where the CLI stands", () => {
    const base = { found: true, version: "1", problem: null, signedIn: null };
    expect(cliState({ ...base, found: false, state: "missing" })).toBe("missing");
    // Not granted is the usual one: an older backend's "not found", which names no state, is taken for it.
    expect(cliState({ ...base, found: false, state: "notGranted" })).toBe("notGranted");
    expect(cliState({ ...base, found: false })).toBe("notGranted");
    expect(cliOf({ found: false, state: "missing" })?.state).toBe("missing");
    expect(cliOf({ found: false, state: "elsewhere" })).not.toHaveProperty("state");
    expect(cliState({ ...base, problem: "boom" })).toBe("problem");
    expect(cliState({ ...base, signedIn: false })).toBe("signedOut");
    expect(cliState(base)).toBe("ready");
    expect(cliState({ ...base, signedIn: true })).toBe("ready");
  });
});

describe("the status page", () => {
  it("checks a read", () => {
    const status = { indicator: "none", description: "", url: "https://status.openai.com/", updatedAt: null, components: [], incidents: [] };
    expect(isStatusRead({ readAt: 1, status })).toBe(true);
    expect(isStatusRead({ readAt: 1, status: { ...status, components: [{ name: 1 }] } })).toBe(false);
    expect(isStatusRead({ status })).toBe(false);
  });

  it("keeps the services that are not operational", () => {
    expect(troubled([{ name: "a", status: "operational" }, { name: "b", status: "partial_outage" }])).toEqual([{ name: "b", status: "partial_outage" }]);
  });

  it("puts states on the shared vocabulary", () => {
    expect(serviceLook("operational").state).toBe("succeeded");
    expect(serviceLook("degraded_performance").state).toBe("warning");
    expect(serviceLook("under_maintenance")).toEqual({ state: "idle", icon: "wrench" });
    expect(serviceLook("major_outage").state).toBe("error");
    expect(overallLook("none").state).toBe("succeeded");
    expect(overallLook("minor").state).toBe("warning");
    expect(overallLook("maintenance").icon).toBe("wrench");
    expect(overallLook("critical").state).toBe("error");
    expect(overallText("none", "All Systems Operational", s)).toBe("All systems operational");
    expect(overallText("major", "", s)).toBe("major");
  });

  it("makes links of https addresses only, and reads times", () => {
    expect(httpsOnly("https://x")).toBe("https://x");
    expect(httpsOnly("javascript:x")).toBeNull();
    expect(httpsOnly(undefined)).toBeNull();
    expect(isoMs("2026-12-10T17:49:04Z")).toBe(Date.UTC(2026, 11, 10, 17, 49, 4));
    expect(isoMs("nope")).toBeNull();
    expect(isoMs(null)).toBeNull();
  });
});

describe("the context and the settings", () => {
  it("reads the Dashboard's columns", () => {
    expect(columnsOf({ columns: 1 })).toBe(1);
    expect(columnsOf({ columns: 9 })).toBe(2);
    expect(columnsOf(null)).toBe(2);
  });

  it("reads an interval in range only", () => {
    expect(refreshMinutesOf({ refreshMinutes: 10 })).toBe(10);
    expect(refreshMinutesOf({ refreshMinutes: 0 })).toBeNull();
    expect(refreshMinutesOf({ refreshMinutes: 1.5 })).toBeNull();
    expect(refreshMinutesOf("5")).toBeNull();
  });
});
