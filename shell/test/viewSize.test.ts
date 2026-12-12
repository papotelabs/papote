import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { observeSizeClass, SIZE_DEBOUNCE_MS, sizeTargetOf } from "../src/ui/plugins/viewSize";
import type { SizeClass } from "../src/styles/breakpoints";

type Callback = (entries: { contentBoxSize: { inlineSize: number }[]; contentRect: { width: number } }[]) => void;
let callback: Callback = () => undefined;

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("ResizeObserver", class { constructor(cb: Callback) { callback = cb; } observe() { /* test */ } disconnect() { /* test */ } });
  vi.stubGlobal("document", { documentElement: {} });
  vi.stubGlobal("getComputedStyle", () => ({ fontSize: "16px" }));
});
afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); });

const entry = (w: number) => [{ contentBoxSize: [{ inlineSize: w }], contentRect: { width: w } }];

describe("observeSizeClass", () => {
  it("tells the settled width even when the observer says nothing after an early narrow measure", () => {
    let now = 300;
    const told: SizeClass[] = [];
    observeSizeClass({ getBoundingClientRect: () => ({ width: now }) } as unknown as Element, (s) => told.push(s));
    callback(entry(300));
    expect(told).toEqual(["compact"]);
    now = 1000; // the layout settles; no further callback arrives
    vi.advanceTimersByTime(SIZE_DEBOUNCE_MS + 1);
    expect(told).toEqual(["compact", "regular"]);
  });

  it("ignores a hidden slot and does not repeat a class", () => {
    const told: SizeClass[] = [];
    observeSizeClass({ getBoundingClientRect: () => ({ width: 1000 }) } as unknown as Element, (s) => told.push(s));
    callback(entry(0));
    expect(told).toEqual([]);
    callback(entry(1000));
    callback(entry(1010));
    vi.advanceTimersByTime(SIZE_DEBOUNCE_MS + 1);
    expect(told).toEqual(["regular"]);
  });
});

describe("sizeTargetOf", () => {
  const frame = { name: "frame" };
  const bar = { name: "bar" } as unknown as Element;

  it("measures the slot itself by default", () => {
    expect(sizeTargetOf(frame, false)).toBe(frame);
  });

  it("measures nothing in the status bar: its class is always compact", () => {
    expect(sizeTargetOf(frame, true)).toBeNull();
  });

  it("measures the element sizeFrom finds, a top-bar item's bar, compact or not", () => {
    expect(sizeTargetOf(frame, true, () => bar)).toBe(bar);
    expect(sizeTargetOf(frame, false, () => bar)).toBe(bar);
  });

  it("falls back to the slot when sizeFrom finds none", () => {
    expect(sizeTargetOf(frame, true, () => null)).toBe(frame);
  });
});
