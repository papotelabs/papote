// The views' model (views/model.ts) and the answers' checks (shared/types.ts), without drawing. The
// provider helpers they share with the other plugins are tested in packages/plugin.

import { describe, expect, it } from "vitest";
import { cliOf, isStatusRead } from "../shared/types.ts";
import { cliState, isAbsence } from "../views/model.ts";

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
    expect(cliState({ ...base, found: false, state: "ready" })).toBe("notGranted");
    expect(cliState({ ...base, found: false, state: "blocked" })).toBe("blocked");
    expect(cliOf({ found: false, state: "missing" })?.state).toBe("missing");
    expect(cliOf({ found: false, state: "blocked" })?.state).toBe("blocked");
    expect([isAbsence("blocked"), isAbsence("missing"), isAbsence("notGranted"), isAbsence("problem"), isAbsence("ready")]).toEqual([true, true, true, false, false]);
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
    expect(isStatusRead({ readAt: 1, status: { ...status, description: 1 } })).toBe(false);
    expect(isStatusRead({ status })).toBe(false);
  });
});
