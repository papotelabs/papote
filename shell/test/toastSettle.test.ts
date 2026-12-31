// A toast that just moved in the stack (one arrived above it, or one above it closed) takes no
// pointer's press for a moment; the keyboard's goes through (toastSettle.ts).

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { SETTLE_MS, createSettleGuard, movedIds } from "../src/ui/frame/toastSettle";

/** A click as the guard reads it: `detail` 0 for the keyboard's, the press count for a pointer's. */
const press = (detail: number) => ({ detail }) as MouseEvent;

describe("a toast that just moved", () => {
  it("is told by its place changing, not by being new", () => {
    expect(movedIds([], [1])).toEqual([]);
    expect(movedIds([1], [2, 1])).toEqual([1]);
    expect(movedIds([3, 2, 1], [2, 1])).toEqual([2, 1]);
    expect(movedIds([2, 1], [2])).toEqual([]);
  });

  it("drops a pointer's press on it for a moment, never the keyboard's nor one on a toast that stayed", () => {
    let now = 1_000;
    const [order, setOrder] = createSignal<number[]>([1]);
    const { guard, dispose } = createRoot((d) => ({ guard: createSettleGuard(order, () => "top-right", () => now), dispose: d }));
    expect(guard(1, press(1))).toBe(false);
    setOrder([2, 1]);
    expect(guard(1, press(1))).toBe(true);
    expect(guard(1, press(0))).toBe(false);
    expect(guard(2, press(1))).toBe(false);
    now += SETTLE_MS;
    expect(guard(1, press(1))).toBe(false);
    // Gone, then back at another place: its old move is forgotten with it.
    setOrder([2]);
    setOrder([1, 2]);
    expect(guard(1, press(1))).toBe(false);
    expect(guard(2, press(1))).toBe(true);
    dispose();
  });

  it("counts every toast as moved when the stack stands elsewhere, its order from the corner the same", () => {
    let now = 1_000;
    const [place, setPlace] = createSignal("top-right");
    const { guard, dispose } = createRoot((d) => ({ guard: createSettleGuard(() => [2, 1], place, () => now), dispose: d }));
    expect([guard(1, press(1)), guard(2, press(1))]).toEqual([false, false]);
    setPlace("phone");
    expect([guard(1, press(1)), guard(2, press(1))]).toEqual([true, true]);
    expect(guard(1, press(0))).toBe(false);
    now += SETTLE_MS;
    expect([guard(1, press(1)), guard(2, press(1))]).toEqual([false, false]);
    dispose();
  });
});
