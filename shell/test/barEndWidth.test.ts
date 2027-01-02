// @vitest-environment jsdom
// The top bar's end, measured (ui/frame/barEndWidth.ts): its width is `--bar-end-w` on the bar,
// which caps the start (topbarLook.ts's BAR_START), and follows it when a plugin's header item
// comes or goes; under regular width, where the end has no box, nothing is set.

import { createRoot } from "solid-js";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createEndWidth } from "../src/ui/frame/barEndWidth";

let width = 144;
const observers: (() => void)[] = [];
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    private readonly cb: () => void;
    constructor(cb: () => void) { this.cb = cb; }
    observe(): void { observers.push(this.cb); }
    disconnect(): void { /* none */ }
  });
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(() => (
    { width, height: 0, x: 0, y: 0, top: 0, left: 0, right: width, bottom: 0, toJSON: () => ({}) }
  ));
});
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; observers.length = 0; width = 144; });

const resize = (w: number) => { width = w; for (const cb of observers) cb(); };

describe("the top bar's end width", () => {
  it("is the bar's --bar-end-w as measured, following the end, none while it has no box", () => {
    const end = createRoot((d) => { dispose = d; const e = createEndWidth(); e.ref(document.createElement("span")); return e; });
    expect(end.style()).toEqual({ "--bar-end-w": "144px" });
    resize(180.4);
    expect(end.style()).toEqual({ "--bar-end-w": "181px" });
    resize(0);
    expect(end.style()).toBeUndefined();
  });
});
