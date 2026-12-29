// Settings › This workspace › Commands: the command limits checked as `settings.set` will and
// saved once, only when something changed.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { describe, expect, it } from "vitest";
import { COMMAND_FIELDS, checkCommands, commandField, isDefault, saveCommands, type CommandKey } from "../src/state/commandSettings";
import { cs } from "../src/ui/settings/commandSettingsStrings";

const saved: WorkspaceSettings = {
  maxStepsPerTurn: 100,
  maxCostPerTurn: 5,
  activityKeepDays: 30,
  activityMaxEntries: 10000,
  pluginIdleMinutes: 10,
  instructionsMaxBytes: 8192,
  readPageMaxBytes: 30000,
  ownWorkingFolderByDefault: true,
  commandTimeoutSeconds: 120,
  commandMaxOutputKib: 4096,
  commandResultLines: 200,
  commandResultChars: 30000,
  commandHeadLines: 60,
  commandReadLines: 400,
  commandTrimLines: 100,
  commandOutputsKeepDays: 30,
  commandOutputsMaxMib: 200,
  claudeStartSeconds: 60,
  claudeIdleMinutes: 10,
  claudeMaxProcesses: 4,
  claudeMaxMemoryMb: 4096,
  messageWaitMinutes: 10,
};

const ALL = COMMAND_FIELDS.map((f) => f.key);

function recorder() {
  const sent: { workspace: string; patch: SettingsPatch }[] = [];
  const request = (workspace: string, patch: SettingsPatch) => {
    sent.push({ workspace, patch });
    return Promise.resolve(null);
  };
  return { sent, request };
}

describe("the command fields", () => {
  it("default to what the server saves, within their own range", () => {
    for (const f of COMMAND_FIELDS) {
      expect(f.default).toBe(saved[f.key]);
      expect(f.default).toBeGreaterThanOrEqual(f.min);
      expect(f.default).toBeLessThanOrEqual(f.max);
    }
  });
  it("have a label and a hint in the catalogue", () => {
    for (const f of COMMAND_FIELDS) {
      expect(cs(`${f.key}.label`)).not.toBe("");
      expect(cs(`${f.key}.hint`)).not.toBe("");
    }
  });
  it("keep the long tail in the advanced group", () => {
    expect(COMMAND_FIELDS.filter((f) => f.group === "main").map((f) => f.key)).toEqual([
      "commandTimeoutSeconds",
      "commandOutputsKeepDays",
      "commandOutputsMaxMib",
    ]);
  });
  it("tell a default from another value", () => {
    expect(isDefault(commandField("commandTimeoutSeconds"), " 120 ")).toBe(true);
    expect(isDefault(commandField("commandTimeoutSeconds"), "121")).toBe(false);
  });
});

describe("checkCommands", () => {
  it("sends nothing for untouched fields or the saved values", () => {
    expect(checkCommands(ALL, {}, saved)).toEqual({ ok: true, patch: {} });
    expect(checkCommands(ALL, { commandTimeoutSeconds: "120", commandReadLines: null }, saved)).toEqual({ ok: true, patch: {} });
  });
  it("patches only what changed", () => {
    expect(checkCommands(ALL, { commandTimeoutSeconds: "300", commandTrimLines: "100" }, saved)).toEqual({
      ok: true,
      patch: { commandTimeoutSeconds: 300 },
    });
  });
  it("enforces each bound, at the edge and one past it", () => {
    for (const f of COMMAND_FIELDS) {
      const at = (n: number) => checkCommands([f.key], { [f.key]: String(n) }, { ...saved, commandResultLines: 2000, commandHeadLines: 1 });
      expect(at(f.min).ok).toBe(true);
      expect(at(f.max).ok).toBe(true);
      expect(at(f.min - 1).ok).toBe(false);
      expect(at(f.max + 1).ok).toBe(false);
    }
  });
  it("refuses text that is not a whole number", () => {
    for (const text of ["", "abc", "1.5", "1e3", "-5"]) {
      const check = checkCommands(["commandTimeoutSeconds"], { commandTimeoutSeconds: text }, saved);
      expect(check.ok).toBe(false);
    }
  });
  it("names the unit in the message", () => {
    const check = checkCommands(["commandTimeoutSeconds"], { commandTimeoutSeconds: "4" }, saved);
    expect(check).toEqual({ ok: false, errors: { commandTimeoutSeconds: "Enter at least 5 seconds." } });
  });
  it("keeps the head below the result lines", () => {
    const head = checkCommands(ALL, { commandHeadLines: "200" }, saved);
    expect(head.ok).toBe(false);
    const lines = checkCommands(ALL, { commandResultLines: "60" }, saved);
    expect(lines.ok).toBe(false);
    if (!lines.ok) expect(Object.keys(lines.errors)).toEqual(["commandResultLines"]);
    expect(checkCommands(ALL, { commandResultLines: "61" }, saved).ok).toBe(true);
    expect(checkCommands(ALL, { commandResultLines: "30", commandHeadLines: "29" }, saved).ok).toBe(true);
  });
  it("ignores drafts of fields it was not asked about", () => {
    const keys: CommandKey[] = ["commandOutputsKeepDays"];
    expect(checkCommands(keys, { commandTimeoutSeconds: "0", commandOutputsKeepDays: "7" }, saved)).toEqual({
      ok: true,
      patch: { commandOutputsKeepDays: 7 },
    });
  });
});

describe("saveCommands", () => {
  it("sends one patch for what changed", async () => {
    const { sent, request } = recorder();
    const outcome = await saveCommands("dev", ALL, { commandOutputsMaxMib: "500" }, saved, request);
    expect(outcome).toEqual({ kind: "saved", patch: { commandOutputsMaxMib: 500 } });
    expect(sent).toEqual([{ workspace: "dev", patch: { commandOutputsMaxMib: 500 } }]);
  });
  it("sends nothing when invalid or unchanged", async () => {
    const { sent, request } = recorder();
    expect((await saveCommands("dev", ALL, { commandReadLines: "5" }, saved, request)).kind).toBe("invalid");
    expect((await saveCommands("dev", ALL, { commandReadLines: "400" }, saved, request)).kind).toBe("unchanged");
    expect(sent).toEqual([]);
  });
  it("reports a refused request", async () => {
    const failure = new Error("refused");
    const outcome = await saveCommands("dev", ALL, { commandReadLines: "50" }, saved, () => Promise.reject(failure));
    expect(outcome).toEqual({ kind: "failed", error: failure });
  });
});
