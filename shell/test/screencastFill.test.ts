// @vitest-environment jsdom
// An agent's page in the Browser tab (ui/lib/Screencast.tsx with `fill: "width"`): drawn to the
// box's width (centred when narrower), scrolled down to the rest, streamed at the drawn size with
// one restart once the page's size is known and none after, pointer and wheel mapped through the
// same placement, reset when another conversation's page is shown. The person's tab stays as it was.

import type { BrowserFrameMeta } from "@bindings/BrowserFrameMeta";
import type { BrowserPageOwner } from "@bindings/BrowserPageOwner";
import type { ScreencastFrameParams } from "@bindings/ScreencastFrameParams";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { RESIZE_SETTLE_MS, type ScreencastPort } from "../src/state/screencast";
import type { PictureFill } from "../src/state/screencastLayout";
import { Screencast } from "../src/ui/lib/Screencast";
import { settle } from "./fakes";

/** The box, and the scroller's client area less a 15 px scrollbar gutter. */
const W = 1200;
const H = 800;
const GUTTER = 15;
const meta = (deviceWidth: number, deviceHeight: number, scrollOffsetY = 0): BrowserFrameMeta => ({ offsetTop: 0, pageScaleFactor: 1, deviceWidth, deviceHeight, scrollOffsetX: 0, scrollOffsetY });

let dispose: (() => void) | undefined;
let drawn: number[][] = [];

const isScroller = (el: HTMLElement) => el.dataset.part === "screencast-scroller";

beforeEach(() => {
  drawn = [];
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // Frames decode to a 640 × 400 picture whichever way the engine decodes.
  vi.stubGlobal("createImageBitmap", () => Promise.resolve({ width: 640, height: 400, close: () => undefined }));
  vi.stubGlobal("Image", class { naturalWidth = 640; naturalHeight = 400; src = ""; decode() { return Promise.resolve(); } });
  const ctx = { clearRect: () => undefined, drawImage: (_image: unknown, x: number, y: number, w: number, h: number) => { drawn.push([x, y, w, h]); } };
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation((() => ctx) as never);
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockReturnValue(DOMRect.fromRect({ x: 0, y: 0, width: W, height: H }));
  vi.spyOn(HTMLElement.prototype, "clientWidth", "get").mockImplementation(function (this: HTMLElement) { return isScroller(this) ? W - GUTTER : 0; });
  vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockImplementation(function (this: HTMLElement) { return isScroller(this) ? H : 0; });
  vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockImplementation(function (this: HTMLElement) {
    return Number.parseFloat(this.querySelector("canvas")?.style.blockSize || String(H));
  });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

interface Options {
  page?: () => BrowserPageOwner;
  fill?: () => PictureFill | undefined;
  interactive?: boolean;
}

function mount(o: Options = {}) {
  const calls: { method: string; params: Record<string, unknown> }[] = [];
  let next = 7;
  let onFrame: ((frame: ScreencastFrameParams) => void) | null = null;
  const port = {
    isReady: () => true,
    request: (method: string, params: Record<string, unknown>) => {
      calls.push({ method, params });
      return Promise.resolve(method === "screencast.start" ? { stream: next++, live: true } : {});
    },
    onScreencastFrame: (handler: (frame: ScreencastFrameParams) => void) => { onFrame = handler; return () => { onFrame = null; }; },
    onScreencastLive: () => () => undefined,
  } as unknown as ScreencastPort;
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Screencast, {
    port, workspace: "dev", plugin: "browser", view: "shell.tab:browser",
    get page() { return o.page?.() ?? { conversation: "c_1" }; },
    get fill() { return o.fill ? o.fill() : "width"; },
    interactive: o.interactive,
  }), host);
  const el = (selector: string): HTMLElement => {
    const found = host.querySelector(selector);
    if (!(found instanceof HTMLElement)) throw new Error(`no ${selector}`);
    return found;
  };
  const scroller = el("[data-part=screencast-scroller]");
  const canvas = el("canvas");
  if (!(canvas instanceof HTMLCanvasElement)) throw new Error("no canvas");
  // jsdom scrolls nothing: the scroll position is the test's.
  let top = 0;
  Object.defineProperty(scroller, "scrollTop", { configurable: true, get: () => top, set: (v: number) => { top = v; } });
  return {
    calls,
    box: el("[data-screencast]"),
    scroller,
    canvas,
    starts: () => calls.filter((c) => c.method === "screencast.start").map((c) => [c.params.maxWidth, c.params.maxHeight]),
    acks: (stream: number) => calls.filter((c) => c.method === "screencast.ack" && c.params.stream === stream).length,
    sent: (method: string) => calls.filter((c) => c.method === method).map((c) => c.params),
    frame: (stream: number, frame: number, m: BrowserFrameMeta) => { onFrame?.({ stream, frame, mime: "image/jpeg", data: "AAAA", meta: m }); },
  };
}

type Mounted = ReturnType<typeof mount>;

/** Shows one frame of `m` and waits for the stream to restart at `size` and run. */
async function restartsAt(t: Mounted, m: BrowserFrameMeta, size: [number, number]): Promise<void> {
  await vi.waitFor(() => { expect(t.starts()).toHaveLength(1); });
  t.frame(7, 1, m);
  await vi.waitFor(() => { expect(t.acks(7)).toBe(1); });
  await vi.waitFor(() => { expect(t.starts()).toEqual([[W - GUTTER, H], size]); });
  await settle();
}

describe("an agent's page", () => {
  it("takes the box's width, scrolls down, and restarts its stream once at the drawn size", async () => {
    const t = mount();
    // 1280 × 2000 drawn 1185 wide: 1852 high, a canvas to scroll.
    await restartsAt(t, meta(1280, 2000), [1185, 1852]);
    expect(t.calls.some((c) => c.method === "screencast.stop" && c.params.stream === 7)).toBe(true);
    expect(t.canvas.style.blockSize).toBe("1852px");
    expect([t.canvas.width, t.canvas.height]).toEqual([1185, 1852]);
    expect(drawn.at(-1)).toEqual([0, 0, 1185, 1852]);
    expect(t.box.dataset.fill).toBe("width");

    // Frames of the same page, scrolled or not, never restart it again.
    t.frame(8, 1, meta(1280, 2000));
    t.frame(8, 2, meta(1280, 2000, 300));
    await vi.waitFor(() => { expect(t.acks(8)).toBe(2); });
    vi.advanceTimersByTime(RESIZE_SETTLE_MS * 4);
    await settle();
    expect(t.starts()).toHaveLength(2);

    // The agent resizes its page: one restart at the new size.
    t.frame(8, 3, meta(1280, 1000));
    await vi.waitFor(() => { expect(t.starts().at(-1)).toEqual([1185, 926]); });
    expect(t.canvas.style.blockSize).toBe("926px");
  });

  it("centres a page narrower than the box at its own size, with nothing to scroll", async () => {
    const t = mount();
    await restartsAt(t, meta(800, 600), [800, 600]);
    expect(drawn.at(-1)).toEqual([193, 0, 800, 600]);
    expect(t.canvas.style.blockSize).toBe(`${String(H)}px`);
  });

  it("fills the width of a wide page, top-aligned", async () => {
    const t = mount();
    await restartsAt(t, meta(1920, 1080), [1185, 667]);
    expect(drawn.at(-1)).toEqual([0, 0, 1185, 667]);
    expect(t.canvas.style.blockSize).toBe(`${String(H)}px`);
  });

  it("is a named scroll area the keyboard reaches when watched, and none when held", () => {
    const watched = mount();
    expect([watched.scroller.tabIndex, watched.scroller.getAttribute("role")]).toEqual([0, "region"]);
    expect(watched.scroller.getAttribute("aria-label")).toBeTruthy();
    expect(watched.canvas.getAttribute("role")).toBe("img");
    dispose?.();
    const held = mount({ interactive: true });
    expect([held.scroller.tabIndex, held.scroller.getAttribute("role")]).toEqual([-1, null]);
  });

  it("maps the pointer through the centring and the scroll, and leaves the scrollbar alone", async () => {
    const t = mount({ interactive: true });
    await restartsAt(t, meta(800, 2000), [800, 2000]);
    t.scroller.scrollTop = 500;
    const down = (clientX: number) => {
      const e = new MouseEvent("mousedown", { clientX, clientY: 100, button: 0, buttons: 1, bubbles: true, cancelable: true });
      t.canvas.dispatchEvent(e);
      return e;
    };
    down(593);
    expect(t.sent("screencast.mouse").at(-1)).toMatchObject({ kind: "down", x: 400.5, y: 600 });
    const onBar = down(W - 5);
    expect(onBar.defaultPrevented).toBe(false);
    expect(t.sent("screencast.mouse")).toHaveLength(1);
  });

  it("scrolls the box with the wheel until its edge, then gives the wheel to the page", async () => {
    const t = mount({ interactive: true });
    await restartsAt(t, meta(800, 2000), [800, 2000]);
    const wheel = (deltaY: number) => {
      const e = new WheelEvent("wheel", { deltaY, clientX: 593, clientY: 100, bubbles: true, cancelable: true });
      t.canvas.dispatchEvent(e);
      return e;
    };
    t.scroller.scrollTop = 500;
    expect(wheel(100).defaultPrevented).toBe(false);
    expect(t.sent("screencast.mouse")).toHaveLength(0);
    t.scroller.scrollTop = 2000 - H;
    expect(wheel(100).defaultPrevented).toBe(true);
    expect(t.sent("screencast.mouse").at(-1)).toMatchObject({ kind: "wheel", deltaY: 100, x: 400.5, y: 1300 });
    // At the bottom, scrolling up moves the box again.
    expect(wheel(-100).defaultPrevented).toBe(false);
  });

  it("starts from the top at the box's size when another conversation's page is shown", async () => {
    const [page, setPage] = createSignal<BrowserPageOwner>({ conversation: "c_1" });
    const t = mount({ page });
    await restartsAt(t, meta(800, 2000), [800, 2000]);
    t.scroller.scrollTop = 500;
    setPage({ conversation: "c_2" });
    await settle();
    expect(t.scroller.scrollTop).toBe(0);
    expect(t.canvas.style.blockSize).toBe(`${String(H)}px`);
    // Straight at the box's size, never at the last page's own.
    expect(t.starts()).toEqual([[W - GUTTER, H], [800, 2000], [W - GUTTER, H]]);
    expect(t.calls.filter((c) => c.method === "screencast.start").at(-1)?.params.page).toEqual({ conversation: "c_2" });
    vi.advanceTimersByTime(RESIZE_SETTLE_MS * 4);
    await settle();
    expect(t.starts()).toHaveLength(3);
  });
});

describe("a view that changes its page's kind", () => {
  it("measures the scroller again once the fill turns to the width", async () => {
    const [fill, setFill] = createSignal<PictureFill>("fit");
    const t = mount({ fill });
    await vi.waitFor(() => { expect(t.starts()).toEqual([[W, H]]); });
    setFill("width");
    await vi.waitFor(() => { expect(t.starts()).toEqual([[W, H], [W - GUTTER, H]]); });
    expect(t.scroller.tabIndex).toBe(0);
  });
});

describe("the person's own tab", () => {
  it("keeps the whole picture from the top-left corner, streamed at the box's size", async () => {
    const t = mount({ page: () => "person", fill: () => undefined, interactive: true });
    await vi.waitFor(() => { expect(t.starts()).toEqual([[W, H]]); });
    expect(t.box.dataset.fill).toBe("fit");
    expect(t.scroller.getAttribute("tabindex")).toBeNull();
    expect(t.canvas.style.blockSize).toBe("");
    t.frame(7, 1, meta(1280, 2000));
    await vi.waitFor(() => { expect(t.acks(7)).toBe(1); });
    // The frame's own 640 × 400 pixels fitted in the 1200 × 800 canvas.
    expect(drawn.at(-1)).toEqual([0, 0, 1200, 750]);
    vi.advanceTimersByTime(RESIZE_SETTLE_MS * 4);
    await settle();
    expect(t.starts()).toHaveLength(1);
    t.canvas.dispatchEvent(new MouseEvent("mousedown", { clientX: 100, clientY: 50, button: 0, buttons: 1, bubbles: true, cancelable: true }));
    expect(t.sent("screencast.mouse").at(-1)).toMatchObject({ x: 250, y: 125 });
  });
});
