// Settings › This workspace › Claude Code: the three limits checked as `settings.set` will and
// saved once, only when something changed.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { describe, expect, it } from "vitest";
import { CLAUDE_FIELDS, checkClaude, claudeField, isClaudeDefault, saveClaude } from "../src/state/claudeSettings";
import { cls } from "../src/ui/settings/claudeSettingsStrings";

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

function recorder() {
  const sent: { workspace: string; patch: SettingsPatch }[] = [];
  const request = (workspace: string, patch: SettingsPatch) => {
    sent.push({ workspace, patch });
    return Promise.resolve(null);
  };
  return { sent, request };
}

describe("the Claude Code fields", () => {
  it("default to what the server saves, within their own range", () => {
    for (const f of CLAUDE_FIELDS) {
      expect(f.default).toBe(saved[f.key]);
      expect(f.default).toBeGreaterThanOrEqual(f.min);
      expect(f.default).toBeLessThanOrEqual(f.max);
    }
  });
  it("have the server's bounds", () => {
    expect(CLAUDE_FIELDS.map((f) => [f.key, f.min, f.max])).toEqual([
      ["claudeStartSeconds", 5, 600],
      ["claudeIdleMinutes", 1, 240],
      ["claudeMaxProcesses", 1, 16],
      ["claudeMaxMemoryMb", 512, 32768],
    ]);
  });
  it("have a label and a hint in the catalogue", () => {
    for (const f of CLAUDE_FIELDS) {
      expect(cls(`${f.key}.label`)).not.toBe("");
      expect(cls(`${f.key}.hint`)).not.toBe("");
    }
  });
  it("find a field by key", () => { expect(claudeField("claudeMaxProcesses").default).toBe(4); });
});

describe("isClaudeDefault", () => {
  it("is true for the default as typed, spaces apart", () => {
    const f = claudeField("claudeStartSeconds");
    expect(isClaudeDefault(f, "60")).toBe(true);
    expect(isClaudeDefault(f, " 60 ")).toBe(true);
    expect(isClaudeDefault(f, "61")).toBe(false);
  });
});

describe("checkClaude", () => {
  it("sends nothing for no draft", () => { expect(checkClaude({}, saved)).toEqual({ ok: true, patch: {} }); });
  it("sends only what differs from what is saved", () => {
    expect(checkClaude({ claudeStartSeconds: "60", claudeIdleMinutes: "30", claudeMaxProcesses: null }, saved)).toEqual({
      ok: true,
      patch: { claudeIdleMinutes: 30 },
    });
  });
  it("takes the bounds", () => {
    expect(checkClaude({ claudeStartSeconds: "5", claudeIdleMinutes: "240", claudeMaxProcesses: "16", claudeMaxMemoryMb: "32768" }, saved)).toEqual({
      ok: true,
      patch: { claudeStartSeconds: 5, claudeIdleMinutes: 240, claudeMaxProcesses: 16, claudeMaxMemoryMb: 32768 },
    });
  });
  it("refuses a value outside its bounds, with the unit", () => {
    const r = checkClaude({ claudeStartSeconds: "4", claudeIdleMinutes: "241", claudeMaxProcesses: "0", claudeMaxMemoryMb: "511" }, saved);
    expect(r.ok).toBe(false);
    if (r.ok) return;
    expect(r.errors.claudeStartSeconds).toContain("5 seconds");
    expect(r.errors.claudeIdleMinutes).toContain("240 minutes");
    expect(r.errors.claudeMaxProcesses).toContain("1 process");
    expect(r.errors.claudeMaxMemoryMb).toContain("512 MB");
  });
  it("refuses what is not a whole number, and an empty field", () => {
    for (const text of ["", "1.5", "1e2", "-3", "abc"]) {
      expect(checkClaude({ claudeMaxProcesses: text }, saved).ok).toBe(false);
    }
  });
  it("sends nothing when one field is wrong", () => {
    expect(checkClaude({ claudeStartSeconds: "90", claudeMaxProcesses: "99" }, saved).ok).toBe(false);
  });
});

describe("saveClaude", () => {
  it("sends one settings.set with the changed fields", async () => {
    const { sent, request } = recorder();
    const outcome = await saveClaude("dev", { claudeStartSeconds: "90", claudeMaxProcesses: "2" }, saved, request);
    expect(outcome).toEqual({ kind: "saved", patch: { claudeStartSeconds: 90, claudeMaxProcesses: 2 } });
    expect(sent).toEqual([{ workspace: "dev", patch: { claudeStartSeconds: 90, claudeMaxProcesses: 2 } }]);
  });
  it("does not send when nothing changed", async () => {
    const { sent, request } = recorder();
    expect(await saveClaude("dev", { claudeStartSeconds: "60" }, saved, request)).toEqual({ kind: "unchanged" });
    expect(sent).toEqual([]);
  });
  it("does not send an invalid draft", async () => {
    const { sent, request } = recorder();
    expect((await saveClaude("dev", { claudeIdleMinutes: "0" }, saved, request)).kind).toBe("invalid");
    expect(sent).toEqual([]);
  });
  it("reports a failed request", async () => {
    const boom = new Error("down");
    const outcome = await saveClaude("dev", { claudeIdleMinutes: "20" }, saved, () => Promise.reject(boom));
    expect(outcome).toEqual({ kind: "failed", error: boom });
  });
});
