// @vitest-environment jsdom
// The toast stack stays clear of the composer: what the composer takes from the window's bottom
// goes to `--toast-floor` while it is on the page, and the variable goes when it does. From regular
// width it hangs under the shown pane's head, or under the bars with none (toastAnchor.ts).

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setCollapsed } from "../src/state/layout";
import { anchorToasts, placeOf, placeToasts, toastsBelow } from "../src/ui/frame/toastAnchor";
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

const box = (left: number, top: number, width: number, height: number) => ({ left, top, right: left + width, bottom: top + height });

describe("the toast stack's place from regular width", () => {
  it("hangs under the shown pane's head, inside its end edge, as wide as the pane leaves room", () => {
    const head = box(864, 40, 416, 50);
    expect(placeOf({ head, bars: [], rail: box(1228, 40, 52, 760), width: 1280, rtl: false })).toEqual({ top: 98, end: 64, room: 392 });
    // A pane still sliding in from under the pane bar: the end keeps clear of the bar, the room the pane's.
    expect(placeOf({ head: box(1100, 40, 416, 50), bars: [], rail: box(1228, 40, 52, 760), width: 1280, rtl: false })).toEqual({ top: 98, end: 64, room: 392 });
    // Right to left, the pane and the bar are on the left: the end is measured from there.
    expect(placeOf({ head: box(52, 40, 416, 50), bars: [], rail: box(0, 40, 52, 760), width: 1280, rtl: true })).toEqual({ top: 98, end: 64, room: 392 });
    // A pane narrower than a toast: the room shrinks with it, never below nothing.
    expect(placeOf({ head: box(0, 0, 20, 50), bars: [], rail: null, width: 1280, rtl: false })?.room).toBe(0);
  });

  it("with no pane shown, stands under the lowest bar and clear of the pane bar; with neither, keeps its defaults", () => {
    const bars = [box(0, 0, 1280, 40), box(0, 40, 1280, 30)];
    expect(placeOf({ head: null, bars, rail: box(1228, 70, 52, 730), width: 1280, rtl: false })).toEqual({ top: 78, end: 64, room: 1204 });
    expect(placeOf({ head: null, bars, rail: null, width: 1280, rtl: true })).toEqual({ top: 78, end: 12, room: 1256 });
    expect(placeOf({ head: null, bars: [], rail: null, width: 1280, rtl: false })).toBeNull();
  });

  it("follows the heads and bars on the page, the panel collapsing, and forgets them when they go", async () => {
    const observed: (() => void)[] = [];
    vi.stubGlobal("ResizeObserver", class {
      constructor(fn: () => void) { observed.push(fn); }
      observe(): void { /* none */ }
      disconnect(): void { /* none */ }
    });
    const rect = (el: HTMLElement, b: () => ReturnType<typeof box>) => {
      el.getBoundingClientRect = () => { const r = b(); return { ...r, width: r.right - r.left, height: r.bottom - r.top } as DOMRect; };
    };
    const width = window.innerWidth;
    const frame = document.createElement("div");
    frame.dataset.frameShell = "";
    const pane = document.createElement("aside");
    const head = document.createElement("div");
    const rail = document.createElement("nav");
    rail.dataset.rail = "right";
    pane.append(head);
    frame.append(pane, rail);
    const topbar = document.createElement("header");
    const stack = document.createElement("section");
    document.body.append(topbar, frame, stack);
    let headTop = 40;
    rect(head, () => box(width - 468, headTop, 416, 50));
    rect(rail, () => box(width - 52, 40, 52, 700));
    rect(topbar, () => box(0, 0, width, 40));
    const vars = () => ["--toast-top", "--toast-end", "--toast-room"].map((n) => stack.style.getPropertyValue(n));

    const disposeStack = createRoot((d) => { placeToasts(stack); return d; });
    const disposeBar = createRoot((d) => { toastsBelow(topbar); return d; });
    await vi.waitFor(() => { expect(vars()).toEqual(["48px", "64px", `${String(width - 76)}px`]); });
    const disposeHead = createRoot((d) => { anchorToasts(head); return d; });
    await vi.waitFor(() => { expect(vars()).toEqual(["98px", "64px", "392px"]); });
    // A strip appears above: the head moves down, its size the same; the strip's coming measures again.
    headTop = 70;
    const strip = document.createElement("div");
    document.body.prepend(strip);
    rect(strip, () => box(0, 40, width, 30));
    const disposeStrip = createRoot((d) => { toastsBelow(strip); return d; });
    await vi.waitFor(() => { expect(vars()[0]).toBe("128px"); });
    // The window or the head resizing: measured at once.
    headTop = 80;
    for (const fn of observed) fn();
    expect(vars()[0]).toBe("138px");
    headTop = 90;
    window.dispatchEvent(new Event("resize"));
    expect(vars()[0]).toBe("148px");
    // The panel collapsed: under the bars at once, the pane's place forgotten.
    setCollapsed(true);
    expect(vars()).toEqual(["78px", "64px", `${String(width - 76)}px`]);
    setCollapsed(false);
    expect(vars()[0]).toBe("148px");
    // A head outside the frame's grid (a page's own) is no anchor; the pane's head gone, neither.
    disposeHead();
    const pageHead = document.createElement("div");
    document.body.append(pageHead);
    rect(pageHead, () => box(0, 40, 600, 50));
    const disposePage = createRoot((d) => { anchorToasts(pageHead); return d; });
    await vi.waitFor(() => { expect(vars()[0]).toBe("78px"); });
    disposePage();
    disposeStrip();
    disposeBar();
    await vi.waitFor(() => { expect(vars()).toEqual(["", "", ""]); });
    disposeStack();
    window.dispatchEvent(new Event("resize"));
    document.body.innerHTML = "";
  });
});
