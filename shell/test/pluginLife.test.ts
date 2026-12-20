// The plugin host's shell rules: views counted for the idle stop (and told again after a
// reconnect), the notice actions (Unlock…, Detect again), the idle minutes field, the usage tiles
// and the programs' looks.

import { describe, expect, it } from "vitest";
import { createOpenViews } from "../src/state/openViews";
import { optionalPrograms, programLook, programName } from "../src/state/programs";
import { checkIdle } from "../src/state/settingsForm";
import { anyUsage, emptyUsage, formatBytes, usageTiles } from "../src/state/usage";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";

function tellers() {
  const calls: string[] = [];
  let ready = true;
  return {
    calls,
    setReady: (r: boolean) => { ready = r; },
    tell: {
      opened: (w: string, p: string) => { calls.push(`open ${w}/${p}`); return Promise.resolve({}); },
      closed: (w: string, p: string) => { calls.push(`close ${w}/${p}`); return Promise.resolve({}); },
      ready: () => ready,
    },
  };
}

describe("createOpenViews", () => {
  it("tells the first open and the last close of a plugin's views, once each", () => {
    const t = tellers();
    const views = createOpenViews(t.tell);
    const a = views.open("dev", "files");
    const b = views.open("dev", "files");
    const c = views.open("dev", "demo");
    expect(t.calls).toEqual(["open dev/files", "open dev/demo"]);
    a();
    a(); // a second call of the same release counts once
    expect(t.calls).toEqual(["open dev/files", "open dev/demo"]);
    b();
    c();
    expect(t.calls).toEqual(["open dev/files", "open dev/demo", "close dev/files", "close dev/demo"]);
    expect(views.keys()).toEqual([]);
  });

  it("tells nothing while disconnected, and every open view on reconnect", () => {
    const t = tellers();
    t.setReady(false);
    const views = createOpenViews(t.tell);
    views.open("dev", "files");
    const gone = views.open("ops", "demo");
    gone();
    expect(t.calls).toEqual([]);
    t.setReady(true);
    views.reconnected();
    expect(t.calls).toEqual(["open dev/files"]);
    // A reconnect while views stay open tells them again (the server closed them with the old connection).
    views.reconnected();
    expect(t.calls).toEqual(["open dev/files", "open dev/files"]);
  });

  it("says when the last open was answered, a reconnect's included, refused or not", async () => {
    const answers: (() => void)[] = [];
    const views = createOpenViews({
      opened: () => new Promise((resolve, reject) => { answers.push(answers.length === 0 ? () => { resolve({}); } : () => { reject(new Error("no")); }); }),
      closed: () => Promise.resolve({}),
      ready: () => true,
    });
    let told = 0;
    await views.told("dev", "term");
    views.open("dev", "term");
    void views.told("dev", "term").then(() => { told += 1; });
    await Promise.resolve();
    expect(told).toBe(0);
    answers[0]?.();
    await new Promise((r) => setTimeout(r, 0));
    expect(told).toBe(1);
    views.reconnected();
    void views.told("dev", "term").then(() => { told += 1; });
    await new Promise((r) => setTimeout(r, 0));
    expect(told).toBe(1);
    answers[1]?.();
    await new Promise((r) => setTimeout(r, 0));
    expect(told).toBe(2);
  });

  it("keeps a workspace and a plugin with odd characters apart", () => {
    const t = tellers();
    const views = createOpenViews(t.tell);
    views.open("a-b", "c.d");
    t.calls.length = 0;
    views.reconnected();
    expect(t.calls).toEqual(["open a-b/c.d"]);
  });
});

describe("checkIdle", () => {
  const saved: WorkspaceSettings = { maxStepsPerTurn: 100, maxCostPerTurn: 5, activityKeepDays: 30, activityMaxEntries: 10000, pluginIdleMinutes: 10, instructionsMaxBytes: 8192, readPageMaxBytes: 30000, ownWorkingFolderByDefault: true, commandTimeoutSeconds: 120, commandMaxOutputKib: 4096, commandResultLines: 200, commandResultChars: 30000, commandHeadLines: 60, commandReadLines: 400, commandTrimLines: 100, commandOutputsKeepDays: 30, commandOutputsMaxMib: 200, claudeStartSeconds: 60, claudeIdleMinutes: 10, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096, messageWaitMinutes: 10 };

  it("sends only a change, Never as 0", () => {
    expect(checkIdle({ minutes: null, never: null }, saved)).toEqual({ ok: true, patch: {} });
    expect(checkIdle({ minutes: "25", never: null }, saved)).toEqual({ ok: true, patch: { pluginIdleMinutes: 25 } });
    expect(checkIdle({ minutes: "abc", never: true }, saved)).toEqual({ ok: true, patch: { pluginIdleMinutes: 0 } });
    expect(checkIdle({ minutes: null, never: false }, { ...saved, pluginIdleMinutes: 0 })).toEqual({ ok: true, patch: { pluginIdleMinutes: 10 } });
  });

  it("refuses what the server would", () => {
    for (const bad of ["", "0", "1441", "2.5", "-3", "1e3"]) {
      const c = checkIdle({ minutes: bad, never: false }, saved);
      expect(c.ok, bad).toBe(false);
    }
    expect(checkIdle({ minutes: "1440", never: false }, saved)).toEqual({ ok: true, patch: { pluginIdleMinutes: 1440 } });
  });
});

describe("usage tiles", () => {
  it("formats bytes in binary units, one decimal under 10", () => {
    expect(formatBytes(0, "en-US")).toBe("0 byte");
    expect(formatBytes(1536, "en-US")).toBe("1.5 kB");
    expect(formatBytes(12 * 1024 * 1024, "en-US")).toBe("12 MB");
  });

  it("draws every count, refusals and failures on the error colour only when any", () => {
    const usage = { ...emptyUsage("files"), network: { count: 3, bytes: 2048 }, refusals: { count: 1, bytes: 0 } };
    const tiles = usageTiles(usage, "en-US");
    expect(tiles.map((t) => t.key)).toEqual(["network", "proxy", "programs", "secrets", "files", "refusals", "failures"]);
    expect(tiles.find((t) => t.key === "network")).toMatchObject({ count: 3, bytes: "2 kB", bad: false });
    expect(tiles.find((t) => t.key === "refusals")?.bad).toBe(true);
    expect(tiles.find((t) => t.key === "failures")?.bad).toBe(false);
    expect(anyUsage(usage)).toBe(true);
    expect(anyUsage(emptyUsage("files"))).toBe(false);
  });
});

describe("programLook", () => {
  it("frames a missing program bad and a wrong version as a warning", () => {
    expect(programLook("found")).toMatchObject({ tone: "success", frame: null, note: null });
    expect(programLook("missing")).toMatchObject({ tone: "danger", frame: "bad" });
    expect(programLook("too-old").frame).toBe("warn");
    expect(programLook("too-new").frame).toBe("warn");
    expect(programLook("unknown-version").frame).toBeNull();
  });

  it("shows a missing optional program as neutral, unframed, and keeps other states", () => {
    expect(programLook("missing", true)).toEqual({
      badge: "not installed",
      tone: "neutral",
      frame: null,
      note: "Optional: the plugin works without it, or runs it another way. Install it, then detect again, to use it.",
    });
    expect(programLook("missing", false)).toMatchObject({ tone: "danger", frame: "bad" });
    expect(programLook("too-old", true).frame).toBe("warn");
  });
});

describe("optionalPrograms", () => {
  it("names entries before any version operator", () => {
    expect(["git>=2.38", "a<2", "b=1", "c^1", "d~1", "e"].map(programName)).toEqual(["git", "a", "b", "c", "d", "e"]);
  });

  it("is detect without always, and empty when programs is absent", () => {
    expect(optionalPrograms({ always: ["git>=2.38"], detect: ["git", "semgrep>=1.0", "docker"] })).toEqual(["semgrep", "docker"]);
    expect(optionalPrograms(undefined)).toEqual([]);
  });
});
