// @vitest-environment jsdom
// Which ends of a box that scrolls sideways hide more of its content (ui/lib/scrollEdges.ts): the
// measure and the watcher. jsdom does not scroll: the sizes are given by hand, as the box would report them.

import { afterEach, describe, expect, it, vi } from "vitest";
import { scrollEdges, watchScrollEdges, type ScrollEdges } from "../src/ui/lib/scrollEdges";

describe("scrollEdges", () => {
  it("says nothing is hidden in a box its content fits, to the pixel", () => {
    expect(scrollEdges(0, 300, 300)).toEqual({ start: false, end: false });
    expect(scrollEdges(0, 300.6, 300)).toEqual({ start: false, end: false });
    expect(scrollEdges(0, 200, 300)).toEqual({ start: false, end: false });
    expect(scrollEdges(0, Number.NaN, 300)).toEqual({ start: false, end: false });
  });

  it("says the end is hidden at the start, both in the middle, the start at the end", () => {
    expect(scrollEdges(0, 900, 300)).toEqual({ start: false, end: true });
    expect(scrollEdges(250, 900, 300)).toEqual({ start: true, end: true });
    expect(scrollEdges(600, 900, 300)).toEqual({ start: true, end: false });
    // A zoomed page leaves the offset a fraction short of the end.
    expect(scrollEdges(599.4, 900, 300)).toEqual({ start: true, end: false });
    expect(scrollEdges(0.5, 900, 300)).toEqual({ start: false, end: true });
    // An offset past the end is never more to come.
    expect(scrollEdges(5000, 900, 300)).toEqual({ start: true, end: false });
  });

  it("reads a right-to-left box, whose offset counts down from 0", () => {
    expect(scrollEdges(-250, 900, 300)).toEqual({ start: true, end: true });
    expect(scrollEdges(-600, 900, 300)).toEqual({ start: true, end: false });
  });
});

describe("watchScrollEdges", () => {
  afterEach(() => { vi.unstubAllGlobals(); });

  /** A box whose sizes are set by hand. */
  function box(sizes: { scrollLeft: number; scrollWidth: number; clientWidth: number }): HTMLElement {
    const el = document.createElement("div");
    for (const name of ["scrollLeft", "scrollWidth", "clientWidth"] as const) {
      Object.defineProperty(el, name, { get: () => sizes[name], configurable: true });
    }
    return el;
  }

  it("tells the ends at once, then at a scroll, only when they change, until stopped", () => {
    const sizes = { scrollLeft: 0, scrollWidth: 900, clientWidth: 300 };
    const el = box(sizes);
    const told: ScrollEdges[] = [];
    const stop = watchScrollEdges(el, null, (edges) => { told.push(edges); });
    expect(told).toEqual([{ start: false, end: true }]);
    sizes.scrollLeft = 100;
    el.dispatchEvent(new Event("scroll"));
    sizes.scrollLeft = 200;
    el.dispatchEvent(new Event("scroll"));
    expect(told).toEqual([{ start: false, end: true }, { start: true, end: true }]);
    sizes.scrollLeft = 600;
    el.dispatchEvent(new Event("scroll"));
    expect(told.at(-1)).toEqual({ start: true, end: false });
    stop();
    sizes.scrollLeft = 0;
    el.dispatchEvent(new Event("scroll"));
    expect(told).toHaveLength(3);
  });

  it("tells nothing for a box that hides nothing, measures again when it or its content is resized, and stops observing when stopped", () => {
    const observed: Element[] = [];
    let resized: (() => void) | undefined;
    const disconnect = vi.fn();
    vi.stubGlobal("ResizeObserver", class {
      constructor(run: () => void) { resized = run; }
      observe(el: Element): void { observed.push(el); }
      disconnect(): void { disconnect(); }
    });
    const sizes = { scrollLeft: 0, scrollWidth: 300, clientWidth: 300 };
    const el = box(sizes);
    const content = document.createElement("table");
    const told: ScrollEdges[] = [];
    const stop = watchScrollEdges(el, content, (edges) => { told.push(edges); });
    expect(observed).toEqual([el, content]);
    expect(told).toEqual([]);
    // The pane got narrower: the table no longer fits.
    sizes.clientWidth = 200;
    resized?.();
    expect(told).toEqual([{ start: false, end: true }]);
    stop();
    expect(disconnect).toHaveBeenCalledTimes(1);
  });
});
