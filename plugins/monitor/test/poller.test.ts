// The polling store against a fake backend and a hand-driven clock.

import { describe, expect, it } from "vitest";
import { ALERTS_MS, MAX_PROCESSES_MS, Poller, every } from "../views/shared/poller.ts";
import { ADDRESSES, ALERTS, DISK, historyAnswer, processesAnswer } from "./fixtures.ts";

interface Timer { fn: () => void; ms: number }

function harness(answers: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  const calls: { handler: string; args: Record<string, unknown> }[] = [];
  const timers = new Set<Timer>();
  const held: { handler: string; resolve: (v: unknown) => void }[] = [];
  let hold = false;
  const table: Record<string, (args: Record<string, unknown>) => unknown> = {
    processes: (a) => processesAnswer(String(a.range)),
    history: (a) => historyAnswer(String(a.range)),
    disk: () => DISK,
    addresses: () => ADDRESSES,
    alerts: () => ALERTS,
    ...answers,
  };
  let changes = 0;
  const poller = new Poller({
    call: (handler, args) => {
      calls.push({ handler, args });
      if (hold) return new Promise((resolve) => { held.push({ handler, resolve }); });
      try {
        return Promise.resolve(table[handler]?.(args));
      } catch (e) {
        return Promise.reject(e as Error);
      }
    },
    setTimer: (fn, ms) => { const t = { fn, ms }; timers.add(t); return t; },
    clearTimer: (t) => { timers.delete(t as Timer); },
  }, "10m", () => { changes += 1; });
  const flush = async () => { for (let i = 0; i < 5; i += 1) await Promise.resolve(); };
  const fire = async (handler?: string) => {
    for (const t of [...timers]) {
      timers.delete(t);
      t.fn();
    }
    await flush();
    return handler;
  };
  return { poller, calls, timers, held, flush, fire, setHold: (h: boolean) => { hold = h; }, changes: () => changes };
}

describe("the polling store", () => {
  it("reads what is wanted at once, then on timers within the backend's 30 s", async () => {
    const h = harness();
    h.poller.want(["processes", "addresses"]);
    await h.flush();
    expect(h.calls.map((c) => c.handler)).toEqual(["processes", "addresses"]);
    expect(h.calls[0]?.args).toEqual({ range: "10m" });
    expect(h.poller.state.processes?.machine.cpus).toBe(16);
    const waits = [...h.timers].map((t) => t.ms).sort((a, b) => a - b);
    expect(waits).toEqual([2000, 60000]);
    expect(Math.max(...[...h.timers].filter((t) => t.ms <= MAX_PROCESSES_MS).map((t) => t.ms))).toBeLessThan(30_000);
    await h.fire();
    expect(h.calls.filter((c) => c.handler === "processes")).toHaveLength(2);
  });

  it("passes all: true to processes only after setAll(true), and drops the others when it goes off", async () => {
    const h = harness({ processes: (a) => processesAnswer(String(a.range), a.all === true) });
    h.poller.want(["processes", "alerts"]);
    await h.flush();
    expect(h.calls[0]?.args).toEqual({ range: "10m" });
    h.poller.setAll(true);
    await h.flush();
    expect(h.calls.at(-1)).toEqual({ handler: "processes", args: { range: "10m", all: true } });
    expect(h.poller.state.processes?.others).toHaveLength(3);
    expect(h.calls.filter((c) => c.handler === "alerts").every((c) => !("all" in c.args))).toBe(true);
    // Every 2 s, the others only every 10 s: four reads without, the last list kept.
    for (let i = 0; i < 4; i += 1) {
      await h.fire();
      expect(h.calls.filter((c) => c.handler === "processes").at(-1)?.args).toEqual({ range: "10m" });
      expect(h.poller.state.processes?.others).toHaveLength(3);
    }
    await h.fire();
    expect(h.calls.filter((c) => c.handler === "processes").at(-1)?.args).toEqual({ range: "10m", all: true });
    h.poller.setAll(false);
    expect(h.poller.state.processes?.others).toBeUndefined();
    await h.flush();
    expect(h.calls.at(-1)).toEqual({ handler: "processes", args: { range: "10m" } });
    const before = h.calls.length;
    h.poller.setAll(false);
    await h.flush();
    expect(h.calls).toHaveLength(before);
  });

  it("keeps processes under 10 s even when the backend samples every 10 s, and waits for disk while it measures", () => {
    const h = harness();
    const s = h.poller.state;
    expect(every("processes", { ...s, processes: { ...processesAnswerChecked(), intervalSeconds: 60 } })).toBe(MAX_PROCESSES_MS);
    expect(every("disk", { ...s, disk: { measuring: true, measuredAt: null } })).toBe(5000);
    expect(every("history", { ...s, range: "24h" })).toBe(60_000);
  });

  it("reads the history's whole window every 10 s on 10 min, not at the 2 s sample pace", () => {
    const h = harness();
    const s = h.poller.state;
    expect(every("history", { ...s, range: "10m", processes: processesAnswerChecked() })).toBe(10_000);
    expect(every("history", { ...s, range: "1h" })).toBe(10_000);
  });

  it("stops what is no longer wanted, and nothing runs while paused", async () => {
    const h = harness();
    h.poller.want(["processes", "disk"]);
    await h.flush();
    h.poller.want(["processes"]);
    expect(h.timers.size).toBe(1);
    h.poller.pause();
    expect(h.timers.size).toBe(0);
    h.poller.refresh();
    expect(h.calls).toHaveLength(2);
    h.poller.resume();
    await h.flush();
    expect(h.calls.map((c) => c.handler)).toEqual(["processes", "disk", "processes"]);
  });

  it("reads the range-bound sources again on a new range and drops an answer for the old one", async () => {
    const h = harness();
    h.setHold(true);
    h.poller.want(["processes", "history"]);
    h.poller.setRange("24h");
    expect(h.calls.map((c) => [c.handler, c.args.range])).toEqual([["processes", "10m"], ["history", "10m"], ["processes", "24h"], ["history", "24h"]]);
    // The old range's answers arrive last: dropped.
    h.held[2]?.resolve(processesAnswer("24h"));
    h.held[0]?.resolve(processesAnswer("10m"));
    await h.flush();
    expect(h.poller.state.processes?.range).toBe("24h");
  });

  it("keeps the last good answer when a read fails, and says why until one succeeds", async () => {
    let fail = false;
    const h = harness({ addresses: () => { if (fail) throw new Error("gone"); return ADDRESSES; } });
    h.poller.want(["addresses"]);
    await h.flush();
    fail = true;
    await h.fire();
    expect(h.poller.state.addresses?.lan?.address).toBe("192.168.1.23");
    expect(h.poller.state.errors.addresses).toEqual({ message: "gone" });
    fail = false;
    await h.fire();
    expect(h.poller.state.errors.addresses).toBeUndefined();
  });

  it("says an answer of another shape is one", async () => {
    const h = harness({ disk: () => ({ nonsense: true }) });
    h.poller.want(["disk"]);
    await h.flush();
    expect(h.poller.state.errors.disk).toEqual({ message: null });
    expect(h.poller.state.disk).toBeNull();
  });

  it("reads alerts every 10 s and keeps them checked", async () => {
    const h = harness();
    h.poller.want(["alerts"]);
    await h.flush();
    expect(h.calls).toEqual([{ handler: "alerts", args: {} }]);
    expect(h.poller.state.alerts?.active[0]?.id).toBe("memory");
    expect([...h.timers].map((t) => t.ms)).toEqual([ALERTS_MS]);
    expect(every("alerts", h.poller.state)).toBe(10_000);
  });
});

function processesAnswerChecked() {
  return { sampledAt: 1, intervalSeconds: 2, range: "10m" as const, server: null, machine: { cpus: 1, memoryBytes: 1 }, totals: { processes: 0, cpuPercent: 0, rssBytes: 0, byKind: {} }, processes: [], byConversation: [], workspace: null };
}