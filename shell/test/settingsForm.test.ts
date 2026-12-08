// Settings › This workspace: the per-turn cap's fields, checked and saved through `settings.set`,
// and the Settings addresses.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { describe, expect, it } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { parseRoute, settingsHref } from "../src/state/routes";
import {
  checkCaps,
  checkRetention,
  costText,
  parseCost,
  parseKeepDays,
  parseMaxEntries,
  parseSteps,
  saveCaps,
  saveRetention,
} from "../src/state/settingsForm";
import { hasContent } from "../src/ui/settings/Advanced";
import { DEFAULT_CATEGORY, SETTINGS_CATEGORY_IDS, findCategory } from "../src/state/settingsCategories";

/** The build's categories, as ui/settings/categories.ts lists them. */
const LIST = SETTINGS_CATEGORY_IDS.map((id) => ({ id }));
const categoryOf = (id: string | null) => findCategory(LIST, id);

const saved: WorkspaceSettings = { maxStepsPerTurn: 100, maxCostPerTurn: 5, activityKeepDays: 30, activityMaxEntries: 10000, pluginIdleMinutes: 10, instructionsMaxBytes: 8192, readPageMaxBytes: 30000, ownWorkingFolderByDefault: true, commandTimeoutSeconds: 120, commandMaxOutputKib: 4096, commandResultLines: 200, commandResultChars: 30000, commandHeadLines: 60, commandReadLines: 400, commandTrimLines: 100, commandOutputsKeepDays: 30, commandOutputsMaxMib: 200, claudeStartSeconds: 60, claudeIdleMinutes: 10, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096 };

/** A `settings.set` that records what it was sent. */
function recorder() {
  const sent: { workspace: string; patch: SettingsPatch }[] = [];
  const request = (workspace: string, patch: SettingsPatch) => {
    sent.push({ workspace, patch });
    return Promise.resolve(null);
  };
  return { sent, request };
}

describe("parseSteps", () => {
  it("accepts whole numbers from 1", () => {
    expect(parseSteps("1")).toEqual({ ok: true, value: 1 });
    expect(parseSteps(" 250 ")).toEqual({ ok: true, value: 250 });
    expect(parseSteps("4294967295")).toEqual({ ok: true, value: 4_294_967_295 });
  });

  it("refuses empty, zero and fractions", () => {
    expect(parseSteps("").ok).toBe(false);
    expect(parseSteps("0")).toEqual({ ok: false, error: "Enter at least 1 step." });
    expect(parseSteps("1.5").ok).toBe(false);
    expect(parseSteps("-3")).toEqual({ ok: false, error: "Enter at least 1 step." });
  });
});

describe("parseCost", () => {
  it("accepts amounts above 0, with or without a dollar sign", () => {
    expect(parseCost("5")).toEqual({ ok: true, value: 5 });
    expect(parseCost("2.50")).toEqual({ ok: true, value: 2.5 });
    expect(parseCost(".5")).toEqual({ ok: true, value: 0.5 });
    expect(parseCost("$ 7")).toEqual({ ok: true, value: 7 });
    expect(parseCost("0.000001")).toEqual({ ok: true, value: 0.000001 });
  });

  it("refuses 0 and empty", () => {
    expect(parseCost("0")).toEqual({ ok: false, error: "Enter an amount above $0." });
    expect(parseCost("0.00").ok).toBe(false);
    expect(parseCost("  ").ok).toBe(false);
  });
});

describe("costText", () => {
  it("shows cents, or the amount as saved when it is finer", () => {
    expect(costText(5)).toBe("5.00");
    expect(costText(0.25)).toBe("0.25");
    expect(costText(0.1 + 0.2)).toBe("0.30");
    expect(costText(0.004)).toBe("0.004");
  });
});

describe("checkCaps", () => {
  it("sends only what changed", () => {
    expect(checkCaps({ steps: "40", cost: null }, saved)).toEqual({ ok: true, patch: { maxStepsPerTurn: 40 } });
    expect(checkCaps({ steps: "100", cost: "2" }, saved)).toEqual({ ok: true, patch: { maxCostPerTurn: 2 } });
    expect(checkCaps({ steps: null, cost: "5.00" }, saved)).toEqual({ ok: true, patch: {} });
  });

  it("reports both fields' errors at once", () => {
    expect(checkCaps({ steps: "0", cost: "-1" }, saved)).toEqual({
      ok: false,
      errors: { steps: "Enter at least 1 step.", cost: "Enter an amount above $0." },
    });
  });
});

describe("saveCaps", () => {
  it("sends both changes in one settings.set", async () => {
    const { sent, request } = recorder();
    const outcome = await saveCaps("dev", { steps: "40", cost: "2.50" }, saved, request);
    expect(outcome).toEqual({ kind: "saved", patch: { maxStepsPerTurn: 40, maxCostPerTurn: 2.5 } });
    expect(sent).toEqual([{ workspace: "dev", patch: { maxStepsPerTurn: 40, maxCostPerTurn: 2.5 } }]);
  });

  it("sends nothing when invalid or unchanged", async () => {
    const { sent, request } = recorder();
    expect((await saveCaps("dev", { steps: "x", cost: null }, saved, request)).kind).toBe("invalid");
    expect(await saveCaps("dev", { steps: "100", cost: "5" }, saved, request)).toEqual({ kind: "unchanged" });
    expect(await saveCaps("dev", { steps: null, cost: null }, saved, request)).toEqual({ kind: "unchanged" });
    expect(sent).toEqual([]);
  });

  it("hands the backend's refusal back for the view to show", async () => {
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "maxCostPerTurn must be above 0" });
    const outcome = await saveCaps("dev", { steps: null, cost: "3" }, saved, () => Promise.reject(refusal));
    expect(outcome).toEqual({ kind: "failed", error: refusal });
  });
});

describe("Settings addresses and categories", () => {
  it("reads /settings and /settings/<category>", () => {
    expect(parseRoute("/settings")).toEqual({ name: "settings", category: null, plugin: null });
    expect(parseRoute("/settings/")).toEqual({ name: "settings", category: null, plugin: null });
    expect(parseRoute("/settings/this-workspace")).toEqual({ name: "settings", category: "this-workspace", plugin: null });
  });

  it("writes the workspace as ?ws=", () => {
    expect(settingsHref("this-workspace", "dev")).toBe("/settings/this-workspace?ws=dev");
    expect(settingsHref("this-workspace")).toBe("/settings/this-workspace");
  });

  it("opens This workspace by default; an unknown category finds no page", () => {
    expect(categoryOf(null)?.id).toBe(DEFAULT_CATEGORY);
    expect(categoryOf("this-workspace")?.id).toBe("this-workspace");
    expect(categoryOf("providers")?.id).toBe("providers");
    expect(categoryOf("usage")).toBeUndefined();
  });

  it("resolves /settings/general first in the list, while /settings alone stays This workspace", () => {
    const route = parseRoute("/settings/general");
    expect(route).toEqual({ name: "settings", category: "general", plugin: null });
    expect(route.name === "settings" ? categoryOf(route.category)?.id : null).toBe("general");
    expect(settingsHref("general", "dev")).toBe("/settings/general?ws=dev");
    expect(categoryOf(null)?.id).toBe("this-workspace");
  });

  it("resolves /settings/agents, after This workspace", () => {
    const route = parseRoute("/settings/agents");
    expect(route).toEqual({ name: "settings", category: "agents", plugin: null });
    expect(route.name === "settings" ? categoryOf(route.category)?.id : null).toBe("agents");
    expect(settingsHref("agents", "dev")).toBe("/settings/agents?ws=dev");
  });

  it("resolves /settings/marketplace, after Agents", () => {
    const route = parseRoute("/settings/marketplace");
    expect(route).toEqual({ name: "settings", category: "marketplace", plugin: null });
    expect(route.name === "settings" ? categoryOf(route.category)?.id : null).toBe("marketplace");
    expect(settingsHref("marketplace", "dev")).toBe("/settings/marketplace?ws=dev");
    expect(SETTINGS_CATEGORY_IDS).toEqual(["marketplace", "mcp", "general", "this-workspace", "providers", "agents", "secrets", "notifications", "appearance", "keyboard-shortcuts", "prepared-conversations", "experimental"]);
    expect(DEFAULT_CATEGORY).toBe("this-workspace");
  });
});

describe("Advanced", () => {
  it("has content only when a child draws something", () => {
    expect(hasContent([])).toBe(false);
    expect(hasContent([null, undefined, false, true, ""])).toBe(false);
    expect(hasContent(["text"])).toBe(true);
    expect(hasContent([0])).toBe(true);
  });
});

describe("Activity retention", () => {
  it("accepts whole numbers in the server's ranges", () => {
    expect(parseKeepDays("1")).toEqual({ ok: true, value: 1 });
    expect(parseKeepDays(" 3650 ")).toEqual({ ok: true, value: 3650 });
    expect(parseMaxEntries("1000")).toEqual({ ok: true, value: 1000 });
    expect(parseMaxEntries("1000000")).toEqual({ ok: true, value: 1_000_000 });
  });

  it("refuses what the server would refuse with -32602, saying the range", () => {
    expect(parseKeepDays("0")).toEqual({ ok: false, error: "Enter at least 1 day." });
    expect(parseKeepDays("3651")).toEqual({ ok: false, error: "Enter at most 3,650 days." });
    expect(parseKeepDays("")).toEqual({ ok: false, error: "Enter a number of days, 1 to 3,650." });
    expect(parseKeepDays("7.5")).toEqual({ ok: false, error: "Enter a whole number of days, 1 to 3,650." });
    expect(parseMaxEntries("999")).toEqual({ ok: false, error: "Enter at least 1,000 entries." });
    expect(parseMaxEntries("1000001")).toEqual({ ok: false, error: "Enter at most 1,000,000 entries." });
    for (const bad of ["-5", "1e4", "10,000", "9".repeat(400), "NaN"]) expect(parseMaxEntries(bad).ok).toBe(false);
  });

  it("answers a negative number with the lower bound, not the whole-number wording", () => {
    for (const negative of ["-5", "- 5", " -0 "]) {
      expect(parseKeepDays(negative)).toEqual({ ok: false, error: "Enter at least 1 day." });
      expect(parseMaxEntries(negative)).toEqual({ ok: false, error: "Enter at least 1,000 entries." });
    }
    // A sign before something that is no number keeps the whole-number wording.
    expect(parseKeepDays("-s")).toEqual({ ok: false, error: "Enter a whole number of days, 1 to 3,650." });
  });

  it("checks both fields and patches only what changed", () => {
    expect(checkRetention({ days: null, entries: null }, saved)).toEqual({ ok: true, patch: {} });
    expect(checkRetention({ days: "30", entries: "20000" }, saved)).toEqual({ ok: true, patch: { activityMaxEntries: 20_000 } });
    expect(checkRetention({ days: "0", entries: "5" }, saved)).toEqual({
      ok: false,
      errors: { days: "Enter at least 1 day.", entries: "Enter at least 1,000 entries." },
    });
  });

  it("sends one settings.set with the change, none when invalid or unchanged", async () => {
    const { sent, request } = recorder();
    expect((await saveRetention("dev", { days: "7", entries: null }, saved, request)).kind).toBe("saved");
    expect(sent).toEqual([{ workspace: "dev", patch: { activityKeepDays: 7 } }]);
    expect((await saveRetention("dev", { days: "0", entries: null }, saved, request)).kind).toBe("invalid");
    expect((await saveRetention("dev", { days: "30", entries: "10000" }, saved, request)).kind).toBe("unchanged");
    expect(sent).toHaveLength(1);
  });

  it("reports the server's refusal", async () => {
    const failure = new RpcFailure({ code: codes.invalidParams, message: "activityKeepDays out of range" });
    const outcome = await saveRetention("dev", { days: "9", entries: null }, saved, () => Promise.reject(failure));
    expect(outcome).toEqual({ kind: "failed", error: failure });
  });
});
