// Test doubles of the background tray: an activity, a clock whose timers the test fires, and the
// server's three methods as a tracker's ports.

import type { BackgroundActivity } from "@bindings/BackgroundActivity";
import type { BackgroundPorts } from "../src/api/backgroundTracker";

/** An activity `id` of Papote's server, begun at 0 in no workspace unless `over` says otherwise. */
export function activity(id: string, over: Partial<BackgroundActivity> = {}): BackgroundActivity {
  return { id, source: { kind: "papote", part: "server" }, workspace: null, label: `Work ${id}`, startedAt: 0, ...over };
}

/** A clock at `start` whose timers fire when the test moves it on. */
export function fakeClock(start = 10_000) {
  let now = start;
  let made = 0;
  const timers: { id: number; at: number; fn: () => void }[] = [];
  return {
    deps: {
      now: () => now,
      setTimer: (fn: () => void, ms: number): unknown => {
        made += 1;
        timers.push({ id: made, at: now + ms, fn });
        return made;
      },
      clearTimer: (handle: unknown): void => {
        const at = timers.findIndex((t) => t.id === handle);
        if (at >= 0) timers.splice(at, 1);
      },
    },
    /** Moves the clock on by `ms`, firing the timers that come due, the earliest first. */
    advance(ms: number): void {
      now += ms;
      for (;;) {
        const due = timers.filter((t) => t.at <= now).sort((a, b) => a.at - b.at)[0];
        if (due === undefined) return;
        timers.splice(timers.indexOf(due), 1);
        due.fn();
      }
    },
    /** How many timers wait. */
    waiting: () => timers.length,
  };
}

interface Sent {
  method: "begin" | "update" | "end";
  params: Record<string, unknown>;
  resolve: (value: unknown) => void;
  reject: (error: unknown) => void;
}

/** The server's methods: each call is kept until the test answers it. */
export function fakePorts() {
  const sent: Sent[] = [];
  const call = (method: Sent["method"]) => (params: object) =>
    new Promise<never>((resolve, reject) => {
      sent.push({ method, params: { ...params }, resolve: resolve as (value: unknown) => void, reject });
    });
  const ports: BackgroundPorts = { begin: call("begin"), update: call("update"), end: call("end") };
  return {
    ports,
    sent,
    of: (method: Sent["method"]) => sent.filter((s) => s.method === method),
  };
}
