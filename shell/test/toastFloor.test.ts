// @vitest-environment jsdom
// The toast stack stays clear of the composer: what the composer takes from the window's bottom
// goes to `--toast-floor` while it is on the page, and the variable goes when it does.

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { clearOfToasts, floorOf } from "../src/ui/frame/toastFloor";

afterEach(() => { vi.unstubAllGlobals(); });
const floor = () => document.documentElement.style.getPropertyValue("--toast-floor");

describe("the toast stack's floor", () => {
  it("clears the tallest composer shown, and ignores a hidden one", () => {
    expect(floorOf([], 800)).toBe(0);
    expect(floorOf([{ top: 700, height: 80 }, { top: 650, height: 120 }, { top: 0, height: 0 }], 800)).toBe(158);
  });

  it("follows a composer's size while it is on the page, and resets when it goes", () => {
    let resized = (): void => undefined;
    vi.stubGlobal("ResizeObserver", class { constructor(fn: () => void) { resized = fn; } observe(): void { /* none */ } disconnect(): void { /* none */ } });
    const el = document.createElement("div");
    let height = 100;
    el.getBoundingClientRect = () => ({ top: window.innerHeight - height, height }) as DOMRect;
    const dispose = createRoot((d) => { clearOfToasts(el); return d; });
    resized();
    expect(floor()).toBe("108px");
    height = 0; // its pane is hidden
    resized();
    expect(floor()).toBe("");
    height = 240;
    resized();
    expect(floor()).toBe("248px");
    dispose();
    expect(floor()).toBe("");
  });

  it("measures nothing where the browser has no ResizeObserver", () => {
    vi.stubGlobal("ResizeObserver", undefined);
    createRoot((d) => { clearOfToasts(document.createElement("div")); d(); });
    expect(floor()).toBe("");
  });
});
