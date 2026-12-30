// The tab and the panel while the core's reading of the plan still runs (`planPending`), on fake
// timers that also move with real time (the stand-in shell settles on zero-delay timers): the
// quota is asked again by itself, a late answer draws itself, the views give up after about a
// minute into the usual "not loaded" with Retry, and a hidden view stops asking.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASK_AGAIN_MS, GIVE_UP_MS } from "../views/pending.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";

const NOW = Date.now();
const CLI = { found: true, path: "C:\\c\\claude.exe", version: "2.1.319", signedIn: true, signInMethod: "claude.ai", subscription: "max",
  email: "a@b.c", orgName: null, problem: null, configDir: null, detectedAt: NOW };
const PLAN = { status: "allowed", limitType: null, resetsAt: null, usingOverage: false, reportedAt: NOW - 180_000,
  fiveHour: { utilization: 0.34, resetsAt: null }, sevenDay: { utilization: 0.41, resetsAt: null } };
const STATUS = { readAt: NOW, status: { indicator: "none", description: "All Systems Operational", url: "https://status.claude.com", updatedAt: null,
  components: [{ name: "Claude API", status: "operational" }], incidents: [] } };
const SLOW = "Claude Code is slow to answer: the plan quota is still being read…";

let shell: FakeShell;
/** The answers of `quota.read`, one per call, the last one repeated. */
let answers: unknown[];
const quotaCalls = () => shell.calls.filter((c) => c.handler === "quota.read").length;
const dangerToasts = () => shell.sent("toast").filter((m) => m.tone === "danger").map((m) => String(m.text));

async function start(view: "claude" | "panel", quota: unknown[]) {
  answers = quota;
  const handlers: Record<string, Handler> = {
    "cli.inspect": () => ({ cli: CLI }),
    "quota.read": () => (answers.length > 1 ? answers.shift() : answers[0]),
    "status.read": () => STATUS,
    "settings.read": () => ({ refreshMinutes: 5 }),
  };
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import(`../views/${view}.ts`);
  shell.init(view === "panel" ? "dashboard.panel" : "shell.tab", view === "panel" ? { columns: 2 } : {});
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Lets `ms` pass, then waits for what it started. */
async function pass(ms: number) {
  await vi.advanceTimersByTimeAsync(ms);
  await shell.settle();
}

beforeEach(() => { vi.useFakeTimers({ shouldAdvanceTime: true }); });
afterEach(() => {
  vi.clearAllTimers();
  vi.useRealTimers();
});

describe.each(["claude", "panel"] as const)("the %s view, while the plan is still read", (view) => {
  it("says plainly that Claude Code is slow, then draws the late answer by itself", async () => {
    await start(view, [{ plan: null, planPending: true }, { plan: PLAN }]);
    expect(shell.all("ui-spinner").map((n) => n.props.label)).toContain(SLOW);
    expect(shell.text()).not.toMatch(/not loaded/i);
    expect(dangerToasts()).toEqual([]);
    expect(quotaCalls()).toBe(1);
    await pass(ASK_AGAIN_MS);
    expect(quotaCalls()).toBe(2);
    expect(shell.one("ui-meter", { label: "Five hours" }).props.text).toBe("34% used");
    expect(shell.all("ui-spinner").map((n) => n.props.label)).not.toContain(SLOW);
    // Read: nothing more is asked.
    await pass(ASK_AGAIN_MS * 3);
    expect(quotaCalls()).toBe(2);
  });

  it("keeps the plan known on screen, quietly saying it is being updated", async () => {
    await start(view, [{ plan: PLAN, planPending: true }, { plan: PLAN }]);
    expect(shell.one("ui-meter", { label: "Five hours" }).props.text).toBe("34% used");
    expect(shell.byText("ui-text", "Being updated: Claude Code is reading the quota again.").props).toEqual({ size: "small", emphasis: "low" });
    await pass(ASK_AGAIN_MS);
    expect(shell.text()).not.toContain("Being updated");
  });

  it("gives up after about a minute: the plan quota not loaded, with Retry", async () => {
    await start(view, [{ plan: null, planPending: true }]);
    for (let waited = 0; waited <= GIVE_UP_MS; waited += ASK_AGAIN_MS) await pass(ASK_AGAIN_MS);
    const asked = quotaCalls();
    expect(asked).toBeGreaterThan(5);
    expect(asked).toBeLessThanOrEqual(GIVE_UP_MS / ASK_AGAIN_MS + 2);
    expect(dangerToasts()).toEqual(["Could not read the plan quota: Claude Code did not answer within a minute."]);
    expect(shell.text()).toContain("Plan quota not loaded");
    await pass(GIVE_UP_MS);
    expect(quotaCalls()).toBe(asked);
    // Retry reads it again, and a reading now done draws its plan.
    answers = [{ plan: PLAN }];
    shell.event(shell.byText("ui-button", "Retry"), "press");
    await shell.settle();
    expect(shell.one("ui-meter", { label: "Five hours" }).props.text).toBe("34% used");
  });

  it("says the quota was not loaded when the reading ends with no plan", async () => {
    await start(view, [{ plan: null, planPending: true }, { plan: null }]);
    await pass(ASK_AGAIN_MS);
    expect(dangerToasts()).toEqual(["Could not read the plan quota: Claude Code gave no plan quota."]);
    expect(shell.text()).toContain("Plan quota not loaded");
    expect(shell.text()).not.toContain("No Claude Code turn yet");
  });

  it("stops asking while hidden, and follows again once shown", async () => {
    await start(view, [{ plan: null, planPending: true }]);
    shell.post({ t: "hidden" });
    await shell.settle();
    await pass(GIVE_UP_MS);
    expect(quotaCalls()).toBe(1);
    // Shown again, the views read everything at once, and follow the reading anew.
    shell.post({ t: "visible" });
    await shell.settle();
    expect(quotaCalls()).toBe(2);
    await pass(ASK_AGAIN_MS);
    expect(quotaCalls()).toBe(3);
    expect(dangerToasts()).toEqual([]);
  });

  it("asks nothing more once gone", async () => {
    await start(view, [{ plan: null, planPending: true }]);
    shell.post({ t: "dispose" });
    await shell.settle();
    await pass(GIVE_UP_MS);
    expect(quotaCalls()).toBe(1);
  });
});
