// The end of a list drawn first, the older items after in chunks (ui/dock/progressiveTail.ts).

import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";
import { createProgressiveTail } from "../src/ui/dock/progressiveTail";

const numbers = (n: number): number[] => Array.from({ length: n }, (_, i) => i);

/** A schedule stepped by hand: `pending` is the step waiting, `cancelled` counts the cancels. */
function manualSchedule() {
  const state = { pending: undefined as (() => void) | undefined, cancelled: 0, scheduled: 0 };
  const schedule = (run: () => void) => {
    state.pending = run;
    state.scheduled += 1;
    return () => { state.pending = undefined; state.cancelled += 1; };
  };
  const step = () => {
    const run = state.pending;
    state.pending = undefined;
    run?.();
  };
  return { state, schedule, step };
}

describe("createProgressiveTail", () => {
  it("draws the newest `first` items, then `chunk` older ones per step", () => {
    const { state, schedule, step } = manualSchedule();
    createRoot((dispose) => {
      const tail = createProgressiveTail(() => numbers(30), { first: 12, chunk: 10, schedule });
      expect(tail.shown()).toEqual(numbers(30).slice(18));
      step();
      expect(tail.shown()).toEqual(numbers(30).slice(8));
      step();
      expect(tail.shown()).toEqual(numbers(30).slice(0));
      expect(state.pending).toBeUndefined();
      dispose();
    });
  });

  it("showAll draws everything and cancels the pending step", () => {
    const { state, schedule } = manualSchedule();
    createRoot((dispose) => {
      const tail = createProgressiveTail(() => numbers(30), { first: 12, chunk: 10, schedule });
      expect(state.pending).toBeDefined();
      tail.showAll();
      expect(tail.shown()).toEqual(numbers(30));
      expect(state.pending).toBeUndefined();
      expect(state.cancelled).toBe(1);
      dispose();
    });
  });

  it("draws an item appended later at once", () => {
    const { schedule, step } = manualSchedule();
    createRoot((dispose) => {
      const [items, setItems] = createSignal(numbers(30));
      const tail = createProgressiveTail(items, { first: 12, chunk: 10, schedule });
      setItems([...items(), 30]);
      expect(tail.shown()).toEqual(numbers(31).slice(18));
      step();
      expect(tail.shown()).toEqual(numbers(31).slice(8));
      dispose();
    });
  });

  it("keeps the newest `first` items drawn when the list shrinks below what is held back", () => {
    const { schedule } = manualSchedule();
    createRoot((dispose) => {
      const [items, setItems] = createSignal(numbers(60));
      const tail = createProgressiveTail(items, { first: 12, chunk: 10, schedule });
      setItems(numbers(20));
      expect(tail.shown()).toEqual(numbers(20).slice(8));
      setItems(numbers(5));
      expect(tail.shown()).toEqual(numbers(5));
      dispose();
    });
  });

  it("draws all and schedules nothing when there are no more than `first` items", () => {
    const { state, schedule } = manualSchedule();
    createRoot((dispose) => {
      const tail = createProgressiveTail(() => numbers(5), { first: 12, chunk: 10, schedule });
      expect(tail.shown()).toEqual(numbers(5));
      expect(state.scheduled).toBe(0);
      dispose();
    });
  });

  it("cancels the pending step when its owner is cleaned up", () => {
    const { state, schedule } = manualSchedule();
    createRoot((dispose) => {
      createProgressiveTail(() => numbers(30), { first: 12, chunk: 10, schedule });
      expect(state.pending).toBeDefined();
      dispose();
    });
    expect(state.pending).toBeUndefined();
    expect(state.cancelled).toBe(1);
  });
});
