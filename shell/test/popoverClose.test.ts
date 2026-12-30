// @vitest-environment jsdom
// A popover's own Close (ui/lib/Menu.tsx's Popover, popoverLook.ts): a way out by touch on a phone,
// or wherever the panel leaves no room to press outside it; focus still starts on its content.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { CloseReason } from "../src/ui/lib/Menu";
import { Popover } from "../src/ui/lib/Menu";
import { TOUCH_ROOM, leavesNoRoom, popoverCloseBarShow } from "../src/ui/lib/popoverLook";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
const size = { width: window.innerWidth, height: window.innerHeight };
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setWindow(size.width, size.height);
});

function setWindow(width: number, height: number): void {
  Object.defineProperty(window, "innerWidth", { value: width, configurable: true });
  Object.defineProperty(window, "innerHeight", { value: height, configurable: true });
}

describe("leavesNoRoom", () => {
  const phone = { width: 390, height: 844 };
  it("is true when every side leaves less than a touch target", () => {
    expect(leavesNoRoom({ left: 8, top: 8, width: 374, height: 828 }, phone)).toBe(true);
    expect(leavesNoRoom({ left: 8, top: 8, width: 374, height: 844 - 8 - TOUCH_ROOM + 1 }, phone)).toBe(true);
  });

  it("is false when one side leaves a touch target", () => {
    expect(leavesNoRoom({ left: 8, top: 8, width: 374, height: 844 - 8 - TOUCH_ROOM }, phone)).toBe(false);
    expect(leavesNoRoom({ left: 8, top: 60, width: 374, height: 776 }, phone)).toBe(false);
    expect(leavesNoRoom({ left: 8, top: 8, width: 300, height: 828 }, phone)).toBe(false);
    expect(leavesNoRoom({ left: 100, top: 40, width: 300, height: 300 }, { width: 1280, height: 800 })).toBe(false);
  });
});

describe("popoverCloseBarShow", () => {
  it("shows the bar on a phone only, unless the panel is cramped", () => {
    expect(popoverCloseBarShow(false).split(" ")).toEqual(["hidden", "max-regular:flex"]);
    expect(popoverCloseBarShow(true)).toBe("flex");
  });
});

describe("the popover's Close", () => {
  const draw = () => {
    const closed: CloseReason[] = [];
    const [open, setOpen] = createSignal(true);
    const anchor = document.createElement("button");
    document.body.append(anchor);
    dispose = render(
      () => createComponent(Popover, {
        get open() { return open(); },
        anchor,
        label: "Choices",
        onClose: (r: CloseReason) => { closed.push(r); setOpen(false); },
        get children() {
          const field = document.createElement("input");
          field.id = "filter";
          return field;
        },
      }),
      document.body,
    );
    const close = document.querySelector<HTMLButtonElement>("[data-overlay-close]");
    if (!close) throw new Error("no Close");
    return { closed, close, bar: close.parentElement as HTMLElement };
  };

  it("is labelled, closes with the button reason, and does not take the first focus", async () => {
    const { closed, close } = draw();
    expect(close.getAttribute("aria-label")).toBe("Close");
    await vi.waitFor(() => { expect(document.activeElement?.id).toBe("filter"); });
    close.click();
    expect(closed).toEqual(["button"]);
    expect(document.querySelector("[data-overlay=popover]")).toBeNull();
  });

  it("shows on a phone only while the panel leaves room outside it", async () => {
    const { bar } = draw();
    await vi.waitFor(() => { expect((bar.closest("[data-overlay]") as HTMLElement).style.opacity).toBe("1"); });
    expect(bar.hasAttribute("data-cramped")).toBe(false);
    expect(bar.className).toContain("max-regular:flex");
  });

  it("shows at every size once the panel leaves no room outside it", async () => {
    setWindow(20, 20);
    const { bar } = draw();
    await vi.waitFor(() => { expect(bar.hasAttribute("data-cramped")).toBe(true); });
    expect(bar.className.split(" ")).toContain("flex");
    expect(bar.className).not.toContain("hidden");
  });
});
