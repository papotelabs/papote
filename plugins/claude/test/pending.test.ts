// The follow of a plan quota still being read (views/pending.ts), on fake timers: it asks again a
// few seconds after a pending answer, one ask at a time, passes a late answer on, gives up after
// about a minute, turns a reading that ended with no plan into a failure, and stops when hidden
// or gone.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASK_AGAIN_MS, GIVE_UP_MS, quotaFollow, type Quota } from "../views/pending.ts";
import type { Source } from "@papote/plugin/provider";

const PLAN = { status: "allowed", reportedAt: 1, fiveHour: { utilization: 0.5, resetsAt: null } } as unknown as Quota["plan"];
const ok = (plan: Quota["plan"], pending = false): Source<Quota> => ({ state: "ok", value: { plan, pending } });
const REASONS = { slow: "too slow", empty: "none" };

let shown = true;
let asks = 0;
const make = () => quotaFollow({ ask: () => { asks += 1; }, visible: () => shown, reasons: () => REASONS });

beforeEach(() => {
  vi.useFakeTimers();
  shown = true;
  asks = 0;
});
afterEach(() => { vi.useRealTimers(); });

describe("a pending quota", () => {
  it("is asked again a few seconds after each pending answer, once, and a late answer is passed on", () => {
    const follow = make();
    const pending = ok(null, true);
    expect(follow.seen(pending)).toBe(pending);
    vi.advanceTimersByTime(ASK_AGAIN_MS - 1);
    expect(asks).toBe(0);
    vi.advanceTimersByTime(1);
    expect(asks).toBe(1);
    // No answer yet: no second ask while the first one runs.
    vi.advanceTimersByTime(ASK_AGAIN_MS * 3);
    expect(asks).toBe(1);
    const late = ok(PLAN);
    expect(follow.seen(late)).toBe(late);
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(1);
  });

  it("keeps one ask set when two answers come together", () => {
    const follow = make();
    follow.seen(ok(PLAN, true));
    follow.seen(ok(PLAN, true));
    vi.advanceTimersByTime(ASK_AGAIN_MS);
    expect(asks).toBe(1);
  });

  it("gives up about a minute after its first pending answer, as a failure in the slow words", () => {
    const follow = make();
    const start = Date.now();
    let last: Source<Quota> = follow.seen(ok(PLAN, true));
    while (last.state === "ok") {
      vi.advanceTimersByTime(ASK_AGAIN_MS);
      last = follow.seen(ok(PLAN, true));
    }
    expect(last).toEqual({ state: "failed", reason: "too slow" });
    expect(Date.now() - start).toBe(GIVE_UP_MS);
    const asked = asks;
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(asked);
    // A later pending answer (Retry, the refresher) is followed anew.
    expect(follow.seen(ok(null, true)).state).toBe("ok");
    vi.advanceTimersByTime(ASK_AGAIN_MS);
    expect(asks).toBe(asked + 1);
  });

  it("fails in the empty words when the reading it followed ends with no plan, and only then", () => {
    const follow = make();
    const none = ok(null);
    expect(follow.seen(none)).toBe(none);
    follow.seen(ok(null, true));
    expect(follow.seen(ok(null))).toEqual({ state: "failed", reason: "none" });
    // A failed read ends the follow too.
    follow.seen(ok(null, true));
    const failed: Source<Quota> = { state: "failed", reason: "stopping" };
    expect(follow.seen(failed)).toBe(failed);
    expect(follow.seen(none)).toBe(none);
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(0);
  });

  it("stops asking while the view is hidden, and is followed anew once shown", () => {
    const follow = make();
    follow.seen(ok(null, true));
    shown = false;
    follow.setVisible(false);
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(0);
    // An answer that comes while hidden is drawn, not followed.
    follow.seen(ok(null, true));
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(0);
    shown = true;
    follow.setVisible(true);
    expect(follow.seen(ok(null, true)).state).toBe("ok");
    vi.advanceTimersByTime(ASK_AGAIN_MS);
    expect(asks).toBe(1);
  });

  it("asks nothing when the view was hidden as the time came, or is gone", () => {
    const follow = make();
    follow.seen(ok(null, true));
    shown = false;
    vi.advanceTimersByTime(ASK_AGAIN_MS);
    expect(asks).toBe(0);
    shown = true;
    follow.seen(ok(null, true));
    follow.dispose();
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(follow.seen(ok(null, true)).state).toBe("ok");
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(0);
  });
});
