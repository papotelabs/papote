// @vitest-environment jsdom
// The toast stack stays clear of the composer under it: what that composer takes from the window's
// bottom goes to the stack's `--toast-floor` while it is on the page, and the variable goes when
// it does. From regular width the stack stands in the chosen corner: under the shown pane's head
// on the panes' side, or under the bars, clear of the navigation on its edge (toastAnchor.ts).

import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";
import { setCollapsed } from "../src/state/layout";
import { updatePrefs } from "../src/state/notificationPrefs";
import { anchorToasts, placeToasts, toastsBelow, toastsBeside } from "../src/ui/frame/toastAnchor";
import { clearOfToasts } from "../src/ui/frame/toastFloor";

afterEach(() => {
  vi.unstubAllGlobals();
  updatePrefs((p) => { p.toastPosition = "bottom-left"; });
  document.body.innerHTML = "";
});

const box = (left: number, top: number, width: number, height: number) => ({ left, top, right: left + width, bottom: top + height });
const rect = (el: HTMLElement, b: () => ReturnType<typeof box>) => {
  el.getBoundingClientRect = () => { const r = b(); return { ...r, width: r.right - r.left, height: r.bottom - r.top } as DOMRect; };
};
/** A ResizeObserver that records its callbacks, for the test to call as a resize would. */
function observeByHand(): (() => void)[] {
  const observed: (() => void)[] = [];
  vi.stubGlobal("ResizeObserver", class {
    constructor(fn: () => void) { observed.push(fn); }
    observe(): void { /* none */ }
    disconnect(): void { /* none */ }
  });
  return observed;
}

describe("the toast stack's floor", () => {
  it("clears a composer under the stack while it is shown, not one beside it, and resets when it goes", () => {
    const observed = observeByHand();
    const resized = () => { for (const fn of observed) fn(); };
    const stack = document.createElement("section");
    document.body.append(stack);
    let stackWidth = 400;
    rect(stack, () => box(0, 100, stackWidth, 300));
    const floor = () => stack.style.getPropertyValue("--toast-floor");
    const disposeStack = createRoot((d) => { placeToasts(stack); return d; });
    const under = document.createElement("div");
    let height = 100;
    rect(under, () => box(0, window.innerHeight - height, 300, height));
    const beside = document.createElement("div");
    rect(beside, () => box(600, window.innerHeight - 300, 300, 300));
    const disposeBeside = createRoot((d) => { clearOfToasts(beside); return d; });
    resized();
    expect(floor()).toBe("");
    const disposeUnder = createRoot((d) => { clearOfToasts(under); return d; });
    resized();
    expect(floor()).toBe("108px");
    height = 0; // its pane is hidden
    resized();
    expect(floor()).toBe("");
    height = 240;
    resized();
    expect(floor()).toBe("248px");
    // Hidden under the bell, the stack has no span: every composer counts until it shows again.
    stackWidth = 0;
    resized();
    expect(floor()).toBe("308px");
    stackWidth = 400;
    disposeBeside();
    expect(floor()).toBe("248px");
    disposeUnder();
    expect(floor()).toBe("");
    disposeStack();
  });

  it("measures nothing where the browser has no ResizeObserver", () => {
    vi.stubGlobal("ResizeObserver", undefined);
    const stack = document.createElement("section");
    createRoot((d) => { placeToasts(stack); clearOfToasts(document.createElement("div")); d(); });
    expect(stack.style.getPropertyValue("--toast-floor")).toBe("");
  });
});

describe("the toast stack's place from regular width", () => {
  it("follows the heads, bars and navigation on the page, the panel collapsing and the chosen corner, and forgets them when they go", async () => {
    updatePrefs((p) => { p.toastPosition = "top-right"; });
    const observed = observeByHand();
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
    const vars = () => ["--toast-top", "--toast-x", "--toast-room"].map((n) => stack.style.getPropertyValue(n));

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
    // The left side, at once: under the bars, at the window's edge, short of the pane across.
    updatePrefs((p) => { p.toastPosition = "bottom-left"; });
    expect(vars()).toEqual(["78px", "12px", `${String(width - 492)}px`]);
    // Settings' list on the left edge: the stack keeps clear of it.
    const list = document.createElement("nav");
    document.body.append(list);
    rect(list, () => box(16, 70, 224, 600));
    const disposeList = createRoot((d) => { toastsBeside(list); return d; });
    await vi.waitFor(() => { expect(vars()[1]).toBe("252px"); });
    // Laid as a row above a narrow page (its look says so): one that stays counts as a bar, one that scrolls away not at all.
    rect(list, () => box(0, 70, 600, 48));
    list.style.setProperty("--toast-nav", "above");
    window.dispatchEvent(new Event("resize"));
    expect(vars().slice(0, 2)).toEqual(["126px", "12px"]);
    list.style.setProperty("--toast-nav", "none");
    window.dispatchEvent(new Event("resize"));
    expect(vars().slice(0, 2)).toEqual(["78px", "12px"]);
    // Back to the right: the head's place again, nothing kept from the left.
    updatePrefs((p) => { p.toastPosition = "top-right"; });
    expect(vars()).toEqual(["148px", "64px", "392px"]);
    // A head outside the frame's grid (a page's own) is no anchor; the pane's head gone, neither.
    disposeList();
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
  });
});
