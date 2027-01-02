// The follow of a plan quota still being read (views/pending.ts), on fake timers: it asks again
// about a second after a pending answer for a reading's first asks, then backs off to a few
// seconds, one ask at a time, counts anew for each reading, passes a late answer on, gives up after
// about a minute (as a failure when no plan is known, as the plan known drawn and no longer pending
// otherwise), turns a reading that ended with no plan into a failure, and stops when hidden or
// gone.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ASK_AGAIN_MS, GIVE_UP_MS, QUICK_ASK_MS, QUICK_ASKS, askDelay, quotaFollow, type Quota } from "../views/pending.ts";
import type { Source } from "@papote/plugin/provider";

const PLAN = { status: "allowed", reportedAt: 1, fiveHour: { utilization: 0.5, resetsAt: null } } as unknown as Quota["plan"];
const ok = (plan: Quota["plan"], pending = false): Source<Quota> => ({ state: "ok", value: { plan, pending } });
/** A bound for the loops that wait for the give-up, so a regression fails instead of hanging. */
const MAX_ROUNDS = QUICK_ASKS + GIVE_UP_MS / ASK_AGAIN_MS + 5;
const REASONS = { slow: "too slow", empty: "none" };

let shown = true;
let asks = 0;
const make = () => quotaFollow({ ask: () => { asks += 1; }, visible: () => shown, reasons: () => REASONS });

/** Answers pending, then checks the next ask comes after `ms` and not before. */
function asksAfter(follow: ReturnType<typeof make>, ms: number) {
  const before = asks;
  follow.seen(ok(PLAN, true));
  vi.advanceTimersByTime(ms - 1);
  expect(asks).toBe(before);
  vi.advanceTimersByTime(1);
  expect(asks).toBe(before + 1);
}

beforeEach(() => {
  vi.useFakeTimers();
  shown = true;
  asks = 0;
});
afterEach(() => { vi.useRealTimers(); });

describe("a pending quota", () => {
  it("is asked again about a second after a pending answer, once, and a late answer is passed on", () => {
    const follow = make();
    const pending = ok(null, true);
    expect(follow.seen(pending)).toBe(pending);
    vi.advanceTimersByTime(QUICK_ASK_MS - 1);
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

  it("asks quickly for a reading's first asks, then backs off for a slow one", () => {
    expect(QUICK_ASK_MS).toBeLessThan(ASK_AGAIN_MS);
    const follow = make();
    for (let i = 0; i < QUICK_ASKS; i += 1) asksAfter(follow, QUICK_ASK_MS);
    asksAfter(follow, ASK_AGAIN_MS);
    asksAfter(follow, ASK_AGAIN_MS);
    expect(askDelay(0)).toBe(QUICK_ASK_MS);
    expect(askDelay(QUICK_ASKS - 1)).toBe(QUICK_ASK_MS);
    expect(askDelay(QUICK_ASKS)).toBe(ASK_AGAIN_MS);
  });

  it("counts the asks anew for each reading followed", () => {
    const follow = make();
    for (let i = 0; i < QUICK_ASKS; i += 1) asksAfter(follow, QUICK_ASK_MS);
    // The reading ends; the next pending answer is a new reading, asked quickly again.
    follow.seen(ok(PLAN));
    asksAfter(follow, QUICK_ASK_MS);
    // A failed read ends the follow too.
    for (let i = 1; i < QUICK_ASKS; i += 1) asksAfter(follow, QUICK_ASK_MS);
    follow.seen({ state: "failed", reason: "stopping" });
    asksAfter(follow, QUICK_ASK_MS);
    // So does being hidden.
    for (let i = 1; i < QUICK_ASKS; i += 1) asksAfter(follow, QUICK_ASK_MS);
    follow.setVisible(false);
    follow.setVisible(true);
    asksAfter(follow, QUICK_ASK_MS);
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
    let last: Source<Quota> = follow.seen(ok(null, true));
    for (let i = 0; i < MAX_ROUNDS && last.state === "ok"; i += 1) {
      vi.advanceTimersByTime(askDelay(asks));
      last = follow.seen(ok(null, true));
    }
    expect(last).toEqual({ state: "failed", reason: "too slow" });
    expect(Date.now() - start).toBeGreaterThanOrEqual(GIVE_UP_MS);
    expect(Date.now() - start).toBeLessThan(GIVE_UP_MS + ASK_AGAIN_MS);
    const asked = asks;
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(asked);
    // A later pending answer (Retry, the refresher) is followed anew, quickly.
    expect(follow.seen(ok(null, true)).state).toBe("ok");
    vi.advanceTimersByTime(QUICK_ASK_MS);
    expect(asks).toBe(asked + 1);
  });

  it("keeps a known plan drawn, no longer pending, when it gives up", () => {
    const follow = make();
    const start = Date.now();
    let last: Source<Quota> = follow.seen(ok(PLAN, true));
    for (let i = 0; i < MAX_ROUNDS && last.state === "ok" && last.value.pending; i += 1) {
      vi.advanceTimersByTime(askDelay(asks));
      last = follow.seen(ok(PLAN, true));
    }
    expect(last).toEqual({ state: "ok", value: { plan: PLAN, pending: false } });
    expect(Date.now() - start).toBeGreaterThanOrEqual(GIVE_UP_MS);
    expect(Date.now() - start).toBeLessThan(GIVE_UP_MS + ASK_AGAIN_MS);
    const asked = asks;
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(asked);
    // A later pending answer is followed anew, quickly.
    expect(follow.seen(ok(PLAN, true))).toEqual(ok(PLAN, true));
    vi.advanceTimersByTime(QUICK_ASK_MS);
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
    vi.advanceTimersByTime(QUICK_ASK_MS);
    expect(asks).toBe(1);
  });

  it("cancels the quick ask set when hidden before its time", () => {
    const follow = make();
    follow.seen(ok(PLAN, true));
    vi.advanceTimersByTime(QUICK_ASK_MS - 1);
    shown = false;
    follow.setVisible(false);
    vi.advanceTimersByTime(GIVE_UP_MS);
    expect(asks).toBe(0);
  });

  it("asks nothing when the view was hidden as the time came, or is gone", () => {
    const follow = make();
    follow.seen(ok(null, true));
    shown = false;
    vi.advanceTimersByTime(QUICK_ASK_MS);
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
