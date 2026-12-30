import type { UpdateState } from "@bindings/UpdateState";
import { describe, expect, it } from "vitest";
import {
  asUpdateStatus,
  errorText,
  gearUpdate,
  installWaitText,
  megabytes,
  preflight,
  relativeTime,
  sizeText,
  updateSettingsHint,
  updateView,
  versionLine,
  waitLine,
  type WorkspaceConversations,
} from "../src/state/updates";
import { NOW, checkedStatus } from "./updateFakes";

const MIN = 60_000;

describe("updateView", () => {
  it("says up to date with the time of the last check, or not checked yet", () => {
    expect(updateView(checkedStatus({ kind: "idle" }, NOW - 10 * MIN), NOW)).toEqual({ kind: "up-to-date", checked: "10 minutes ago" });
    expect(updateView(checkedStatus({ kind: "idle" }), NOW)).toEqual({ kind: "not-checked" });
  });

  it("passes the offered version and its notes, blank notes as none", () => {
    expect(updateView(checkedStatus({ kind: "available", version: "0.3.0", notes: "- Faster", date: null }), NOW)).toEqual({
      kind: "available", version: "0.3.0", notes: "- Faster",
    });
    expect(updateView(checkedStatus({ kind: "ready", version: "0.3.0", notes: "  \n" }), NOW)).toEqual({ kind: "ready", version: "0.3.0", notes: null });
  });

  it("draws download progress, indeterminate without a total", () => {
    expect(updateView(checkedStatus({ kind: "downloading", version: "0.3.0", done: 38 * 2 ** 20, total: 92 * 2 ** 20 }), NOW)).toEqual({
      kind: "downloading", version: "0.3.0", size: "38 of 92 MB", done: 38 * 2 ** 20, total: 92 * 2 ** 20, percent: 41,
    });
    const v = updateView(checkedStatus({ kind: "downloading", version: "0.3.0", done: 1.5 * 2 ** 20, total: null }), NOW);
    expect(v).toMatchObject({ percent: null, size: "1.5 MB", total: null });
    // A zero total is unknown, not a division by zero; more than the total stops at 100.
    expect(updateView(checkedStatus({ kind: "downloading", version: "1", done: 5, total: 0 }), NOW)).toMatchObject({ percent: null });
    expect(updateView(checkedStatus({ kind: "downloading", version: "1", done: 200, total: 100 }), NOW)).toMatchObject({ percent: 100 });
  });

  it("keeps the app's messages, with a sentence when one is blank", () => {
    expect(updateView(checkedStatus({ kind: "error", message: "The feed could not be reached." }), NOW)).toEqual({ kind: "error", message: "The feed could not be reached." });
    expect(updateView(checkedStatus({ kind: "error", message: " " }), NOW)).toEqual({ kind: "error", message: "The update failed." });
    expect(updateView(checkedStatus({ kind: "not-configured", message: "No update key in this build." }), NOW)).toMatchObject({ kind: "not-configured" });
    expect(updateView(checkedStatus({ kind: "checking" }), NOW)).toEqual({ kind: "checking" });
  });

  it("writes the version line", () => {
    expect(versionLine({ ...checkedStatus({ kind: "idle" }), channel: "beta" })).toBe("Version 0.2.0 · beta channel");
  });
});

describe("relativeTime", () => {
  it("counts minutes, hours and days, then gives a date", () => {
    expect(relativeTime(NOW - 5_000, NOW)).toBe("just now");
    expect(relativeTime(NOW + 60_000, NOW)).toBe("just now");
    expect(relativeTime(NOW - MIN, NOW)).toBe("1 minute ago");
    expect(relativeTime(NOW - 59 * MIN, NOW)).toBe("59 minutes ago");
    expect(relativeTime(NOW - 60 * MIN, NOW)).toBe("1 hour ago");
    expect(relativeTime(NOW - 5 * 60 * MIN, NOW)).toBe("5 hours ago");
    expect(relativeTime(NOW - 25 * 60 * MIN, NOW)).toBe("yesterday");
    expect(relativeTime(NOW - 3 * 24 * 60 * MIN, NOW)).toBe("3 days ago");
    expect(relativeTime(NOW - 30 * 24 * 60 * MIN, NOW)).toMatch(/^on /);
  });
});

describe("megabytes and sizeText", () => {
  it("gives one decimal under 10 MB and whole megabytes above", () => {
    // 1 MB = 1024 × 1024 bytes, as every size the shell writes.
    const MB = 1024 * 1024;
    expect(megabytes(0)).toBe("0.0");
    expect(megabytes(0.4 * MB)).toBe("0.4");
    expect(megabytes(9.5 * MB)).toBe("9.5");
    expect(megabytes(38.4 * MB)).toBe("38");
    expect(megabytes(1_000_000)).toBe("1.0");
    expect(megabytes(-5)).toBe("0.0");
    expect(sizeText(38 * MB, 92 * MB)).toBe("38 of 92 MB");
    expect(sizeText(38 * MB, null)).toBe("38 MB");
  });
});

describe("gearUpdate", () => {
  it("is about a version that can be downloaded or installed, and nothing else", () => {
    expect(gearUpdate({ kind: "ready", version: "0.3.0", notes: null }, null)).toEqual({ version: "0.3.0", ready: true });
    expect(gearUpdate({ kind: "available", version: "0.3.0", notes: null, date: null }, null)).toEqual({ version: "0.3.0", ready: false });
    for (const s of [{ kind: "idle" }, { kind: "checking" }, { kind: "error", message: "x" }] as UpdateState[]) expect(gearUpdate(s, null)).toBeNull();
    expect(gearUpdate(undefined, null)).toBeNull();
  });

  it("stays off for the version the person said Later to, and comes back for a newer one", () => {
    const ready: UpdateState = { kind: "ready", version: "0.3.0", notes: null };
    expect(gearUpdate(ready, "0.3.0")).toBeNull();
    expect(gearUpdate({ kind: "available", version: "0.3.0", notes: null, date: null }, "0.3.0")).toBeNull();
    expect(gearUpdate({ kind: "ready", version: "0.4.0", notes: null }, "0.3.0")).toEqual({ version: "0.4.0", ready: true });
    expect(gearUpdate(ready, null)).toEqual({ version: "0.3.0", ready: true });
  });
});

describe("updateSettingsHint", () => {
  it("says what Advanced holds", () => {
    expect(updateSettingsHint({ channel: "stable", check: "start-and-daily", install: "ask" })).toBe(
      "stable channel, checks at start and daily, asks before installing",
    );
    expect(updateSettingsHint({ channel: "beta", check: "manual", install: "on-quit" })).toBe("beta channel, checks only when you ask, installs when you quit");
  });
});

describe("errorText", () => {
  it("takes the app's string or an Error's message, single-spaced and cut", () => {
    expect(errorText("No update is ready.")).toBe("No update is ready.");
    expect(errorText(new Error("a\n  b"))).toBe("a b");
    expect(errorText({ weird: true })).toBe("Papote could not do that.");
    expect(errorText("")).toBe("Papote could not do that.");
    expect(errorText("x".repeat(400))).toHaveLength(300);
  });
});

function ws(slug: string, statusOf: WorkspaceConversations["status"], states: ("working" | "your-turn" | "needs-you")[] = []): WorkspaceConversations {
  return {
    slug,
    name: slug.toUpperCase(),
    status: statusOf,
    conversations: states.map((state, i) => ({ id: `c_${slug}${i}`, title: `T${i}`, state, updatedAt: i })),
  };
}

describe("preflight", () => {
  it("is clear when no turn runs, a waiting question included", () => {
    expect(preflight([ws("dev", "ready", ["your-turn", "needs-you"]), ws("diet", "ready")])).toEqual({ kind: "clear" });
    expect(preflight([])).toEqual({ kind: "clear" });
  });

  it("lists the running conversations across workspaces, latest first", () => {
    const pf = preflight([ws("dev", "ready", ["working", "your-turn", "working"]), ws("diet", "ready", ["working"])]);
    expect(pf.kind).toBe("running");
    if (pf.kind !== "running") return;
    expect(pf.conversations.map((c) => c.id)).toEqual(["c_dev2", "c_dev0", "c_diet0"]);
    expect(pf.conversations[2]).toMatchObject({ workspace: "diet", workspaceName: "DIET" });
  });

  it("waits while a workspace loads, unless one already runs", () => {
    expect(preflight([ws("dev", "ready"), ws("diet", "loading")])).toEqual({ kind: "loading" });
    expect(preflight([ws("dev", "ready", ["working"]), ws("diet", "loading")]).kind).toBe("running");
  });

  it("never says clear when a workspace could not be read", () => {
    expect(preflight([ws("dev", "ready"), ws("diet", "error")])).toEqual({ kind: "unknown", workspaces: ["DIET"] });
  });
});

describe("installWaitText", () => {
  it("counts the conversations the install waits for", () => {
    expect(installWaitText(2)).toBe("Installs when 2 conversations finish");
    expect(installWaitText(1)).toBe("Installs when 1 conversation finishes");
    expect(installWaitText(0)).toBe("Installing…");
  });
});

describe("waitLine", () => {
  it("says what the install waits for, by the pre-flight's answer", () => {
    const running = preflight([ws("dev", "ready", ["working", "working"])]);
    expect(waitLine(running)).toBe("Installs when 2 conversations finish");
    expect(waitLine({ kind: "unknown", workspaces: ["Dev", "Diet"] })).toBe("Waits: Papote cannot read the conversations of Dev, Diet");
    expect(waitLine({ kind: "loading" })).toBe("Installs when the running conversations finish");
    expect(waitLine({ kind: "clear" })).toBe("Installs when the running conversations finish");
  });
});

describe("asUpdateStatus", () => {
  it("accepts every state the app sends", () => {
    const states: UpdateState[] = [
      { kind: "idle" },
      { kind: "checking" },
      { kind: "available", version: "1", notes: null, date: "2026-11-01T00:00:00Z" },
      { kind: "downloading", version: "1", done: 0, total: null },
      { kind: "ready", version: "1", notes: "x" },
      { kind: "error", message: "m" },
      { kind: "not-configured", message: "m" },
    ];
    for (const s of states) expect(asUpdateStatus(checkedStatus(s, 5))).not.toBeNull();
  });

  it("drops what the card could not draw", () => {
    const bad: unknown[] = [
      null,
      "ready",
      { seq: 1, version: 1, channel: "stable", lastChecked: null, state: { kind: "idle" } },
      { seq: 1, version: "1", channel: "nightly", lastChecked: null, state: { kind: "idle" } },
      { seq: 1, version: "1", channel: "stable", lastChecked: "yesterday", state: { kind: "idle" } },
      { seq: 1, version: "1", channel: "stable", lastChecked: null, state: { kind: "exploded" } },
      { seq: 1, version: "1", channel: "stable", lastChecked: null, state: { kind: "ready" } },
      { seq: 1, version: "1", channel: "stable", lastChecked: null, state: { kind: "downloading", version: "1", done: "1", total: null } },
      { seq: 1, version: "1", channel: "stable", lastChecked: null, state: { kind: "error" } },
      { seq: 1, version: "1", channel: "stable", lastChecked: null, state: null },
    ];
    for (const b of bad) expect(asUpdateStatus(b), JSON.stringify(b)).toBeNull();
  });
});
