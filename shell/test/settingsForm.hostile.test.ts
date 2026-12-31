// Settings › This workspace with hostile input: what a person can type or paste into the cap's
// fields, and addresses built to slip past the Settings route. Nothing reaches `settings.set`
// that the backend would refuse, and nothing throws.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { describe, expect, it } from "vitest";
import { parseRoute, redirectTarget, settingsHref, settingsRouteHref } from "../src/state/routes";
import { MAX_COST_LIMIT, MAX_STEPS_LIMIT, checkCaps, parseCost, parseKeepDays, parseMaxEntries, parseSteps, saveCaps, saveRetention } from "../src/state/settingsForm";
import { isCategory, movedPage, pageIdOf } from "../src/state/settingsCategories";

const saved: WorkspaceSettings = { maxStepsPerTurn: 100, maxCostPerTurn: 5, activityKeepDays: 30, activityMaxEntries: 10000, pluginIdleMinutes: 10, instructionsMaxBytes: 8192, readPageMaxBytes: 30000, ownWorkingFolderByDefault: true, commandTimeoutSeconds: 120, commandMaxOutputKib: 4096, commandResultLines: 200, commandResultChars: 30000, commandHeadLines: 60, commandReadLines: 400, commandTrimLines: 100, commandOutputsKeepDays: 30, commandOutputsMaxMib: 200, claudeStartSeconds: 60, claudeIdleMinutes: 10, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096, messageWaitMinutes: 10 };

const HOSTILE_STEPS = [
  "-1", "-0", "+5", "1e3", "1E3", "0x10", "0b11", "0o7", "1_000", "1,000", "1 000", "١٢", "５",
  "Infinity", "NaN", "null", "undefined", "true", "[]", "{}", "1.0", "1.", ".5", "100abc", "abc100",
  "\u0000", "1\u0000", "\u202E1", "4294967296", "99999999999999999999", "9".repeat(400),
  "<img src=x onerror=alert(1)>", "${1}", "__proto__", "constructor",
];

// "0" and "0.0" are no longer here: 0 is no cap.
const HOSTILE_COSTS = [
  "-1", "-0", "-0.01", "+5", "1e3", "5e-1", "0x10", "1_000", "1,50", "1.000,50", "1 000", "５", "Infinity",
  "-Infinity", "NaN", "null", "true", "[]", "{}", "..5", "5..", "5.5.5", "$$5", "5$", "€5", "US$5",
  "0.0000004", "\u0000", "5\u0000", "\u202E5", "9".repeat(400), "1" + "0".repeat(309),
  "<script>", "__proto__",
];

describe("parseSteps: hostile input", () => {
  it("refuses every one without throwing", () => {
    for (const text of HOSTILE_STEPS) {
      const r = parseSteps(text);
      expect(r.ok, JSON.stringify(text)).toBe(false);
    }
  });

  it("only ever answers a whole number the backend's u32 holds", () => {
    for (const text of [...HOSTILE_STEPS, "0", "1", "007", String(MAX_STEPS_LIMIT)]) {
      const r = parseSteps(text);
      if (r.ok) {
        expect(Number.isInteger(r.value)).toBe(true);
        expect(r.value).toBeGreaterThanOrEqual(0);
        expect(r.value).toBeLessThanOrEqual(MAX_STEPS_LIMIT);
      }
    }
  });
});

describe("parseCost: hostile input", () => {
  it("refuses every one without throwing", () => {
    for (const text of HOSTILE_COSTS) {
      expect(parseCost(text).ok, JSON.stringify(text)).toBe(false);
    }
  });

  it("only ever answers 0 (no cap) or a finite amount that is at least a millionth of a dollar", () => {
    for (const text of [...HOSTILE_COSTS, "0", "0.0", "0.0000005", "0.000001", "5", "1" + "0".repeat(300)]) {
      const r = parseCost(text);
      if (r.ok) {
        expect(Number.isFinite(r.value)).toBe(true);
        if (r.value !== 0) expect(Math.round(r.value * 1_000_000)).toBeGreaterThanOrEqual(1);
      }
    }
  });
});

describe("saveCaps: hostile input", () => {
  it("never sends a hostile field, and sends nothing when either is refused", async () => {
    const sent: SettingsPatch[] = [];
    const request = (_ws: string, patch: SettingsPatch) => { sent.push(patch); return Promise.resolve(null); };
    for (const steps of HOSTILE_STEPS) {
      const outcome = await saveCaps("dev", { steps, cost: "2" }, saved, request);
      expect(outcome.kind, JSON.stringify(steps)).toBe("invalid");
    }
    for (const cost of HOSTILE_COSTS) {
      const outcome = await saveCaps("dev", { steps: "40", cost }, saved, request);
      expect(outcome.kind, JSON.stringify(cost)).toBe("invalid");
    }
    expect(sent).toEqual([]);
  });

  it("turns a request that throws synchronously, or rejects with a non-Error, into a failure", async () => {
    const throws = () => { throw new TypeError("socket gone"); };
    expect((await saveCaps("dev", { steps: "40", cost: null }, saved, throws)).kind).toBe("failed");
    // eslint-disable-next-line @typescript-eslint/prefer-promise-reject-errors
    const rejectsText = () => Promise.reject("nope");
    expect(await saveCaps("dev", { steps: "40", cost: null }, saved, rejectsText)).toEqual({ kind: "failed", error: "nope" });
  });

  it("sends the patch with only the two known fields, whatever the saved object holds", async () => {
    const sent: SettingsPatch[] = [];
    const polluted = JSON.parse('{"maxStepsPerTurn":100,"maxCostPerTurn":5,"__proto__":{"colour":"red"},"colour":"red"}') as WorkspaceSettings;
    await saveCaps("dev", { steps: "40", cost: "3" }, polluted, (_ws, patch) => { sent.push(patch); return Promise.resolve(null); });
    expect(sent).toEqual([{ maxStepsPerTurn: 40, maxCostPerTurn: 3 }]);
    expect(Object.keys(sent[0] ?? {})).toEqual(["maxStepsPerTurn", "maxCostPerTurn"]);
  });
});

describe("Settings route: hostile addresses", () => {
  it("does not read extra parts, odd categories or escapes as a Settings page", () => {
    // An unknown category and a page under it: Settings' own not-found, its side list kept, never a page.
    for (const path of ["/settings/this-workspace/extra", "/settings/constructor/folder"]) {
      const route = parseRoute(path);
      expect(route.name, path).toBe("settings");
      if (route.name === "settings") expect(pageIdOf(route.category ?? "", route.page), path).toBeNull();
    }
    for (const path of [
      "/settings/this-workspace/extra/more",
      "/settings/workspace/folder/extra",
      "/settings/workspace/Folder",
      "/settings/This-Workspace",
      "/settings/..",
      "/settings/%2E%2E",
      "/settings/workspace/..",
      "/settings/this-workspace%2Fx",
      "/settings/workspace%2Ffolder",
      "/settings/-x",
      "/settings/__proto__",
      "/settings/__proto__/folder",
      "/settings/%E0%A4%A",
      "/settingsx",
    ]) {
      expect(() => parseRoute(path), path).not.toThrow();
      expect(parseRoute(path).name, path).toBe("not-found");
    }
  });

  it("finds no page for an unknown or prototype-named category or page", () => {
    for (const id of ["constructor", "toString", "hasOwnProperty", "providers", ""]) {
      expect(pageIdOf(id, "folder"), id).toBeNull();
      expect(pageIdOf("workspace", id), id).toBeNull();
      expect(isCategory(id), id).toBe(false);
    }
    // `providers` was a page of the earlier flat list; the prototype names never were.
    for (const id of ["constructor", "toString", "hasOwnProperty", "__proto__", ""]) expect(movedPage(id, "tiers"), id).toBeNull();
    expect(movedPage("providers", "__proto__")).toBe("agents/providers");
    // A name the tree lacks is still a Settings address: the frame says there is no such page.
    expect(parseRoute("/settings/constructor")).toEqual({ name: "settings", category: "constructor", page: null, plugin: null });
    expect(parseRoute("/settings/workspace/constructor")).toEqual({ name: "settings", category: "workspace", page: "constructor", plugin: null });
  });

  it("takes a fragment only as a name to look up, never as a path", () => {
    const old = parseRoute("/settings/agents");
    if (old.name !== "redirect") throw new Error("not a redirect");
    for (const hash of ["#constructor", "#__proto__", "#toString", "#/../../w/dev", "#%E0%A4%A", "#"]) {
      expect(redirectTarget(old, "?ws=dev", hash), hash).toBe(`/settings/agents/agent-defaults?ws=dev${hash}`);
    }
  });

  it("escapes what it writes into the address", () => {
    expect(settingsHref("workspace/folder", "a&ws=b")).toBe("/settings/workspace/folder?ws=a%26ws%3Db");
    expect(settingsRouteHref({ category: "x/../y", page: "a?b", plugin: null }, "workspace/folder", null)).toBe("/settings/x%2F..%2Fy/a%3Fb");
  });
});

describe("Activity retention with hostile input", () => {
  it("never accepts what is not a whole number in range, and sends nothing for it", async () => {
    const sent: SettingsPatch[] = [];
    const request = (_ws: string, patch: SettingsPatch) => { sent.push(patch); return Promise.resolve(null); };
    for (const text of [...HOSTILE_STEPS, "0", "3651", "999", "1000001"]) {
      const days = parseKeepDays(text);
      const entries = parseMaxEntries(text);
      if (days.ok) expect(days.value >= 1 && days.value <= 3650 && Number.isInteger(days.value)).toBe(true);
      if (entries.ok) expect(entries.value >= 1000 && entries.value <= 1_000_000 && Number.isInteger(entries.value)).toBe(true);
      const outcome = await saveRetention("dev", { days: text, entries: text }, saved, request);
      if (outcome.kind === "saved") {
        expect(days.ok && entries.ok).toBe(true);
      }
    }
    expect(sent).toEqual([]);
  });
});

describe("the cost cap's ceiling", () => {
  const TOO_LARGE = "Enter an amount of at most $10,000.00 (0 for no cap).";

  it("takes the ceiling itself, however it is typed", () => {
    expect(MAX_COST_LIMIT).toBe(10_000);
    for (const text of ["10000", "10000.00", "$10000"]) {
      expect(parseCost(text), text).toEqual({ ok: true, value: 10_000 });
    }
  });

  it("refuses anything above it, or not finite, with the same message", () => {
    for (const text of ["10000.01", "99999999999999999999", "9".repeat(400)]) {
      expect(parseCost(text), text.slice(0, 30)).toEqual({ ok: false, error: TOO_LARGE });
    }
  });

  it("checkCaps reports the cost error and no patch", () => {
    expect(checkCaps({ steps: null, cost: "99999999999999999999" }, saved)).toEqual({
      ok: false,
      errors: { steps: null, cost: TOO_LARGE },
    });
  });

  it("saveCaps never calls the request for it", async () => {
    const sent: SettingsPatch[] = [];
    const request = (_ws: string, patch: SettingsPatch) => { sent.push(patch); return Promise.resolve(null); };
    const outcome = await saveCaps("dev", { steps: null, cost: "99999999999999999999" }, saved, request);
    expect(outcome.kind).toBe("invalid");
    expect(sent).toEqual([]);
  });
});
