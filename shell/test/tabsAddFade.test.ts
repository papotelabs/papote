// @vitest-environment jsdom
// `ui-tabs` (ui/lib/Tabs.tsx) fuller than its width: its list fades at the edge(s) with more tabs
// and a vertical wheel scrolls it sideways (ui/lib/stripScroll.ts, shared with the top bar's
// strip); with `onAdd`, on any look, a "+" stands in the strip's box after the list, which holds
// only tabs.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";
import { FADE_PX, moreAt, reveal, STRIP_FADE, watchStrip, type MoreSide } from "../src/ui/lib/stripScroll";
import headerTabsSource from "../src/ui/frame/HeaderTabs.tsx?raw";

/** A strip `client` wide showing `scroll` of content, scrolled to `left`. */
function sized(el: HTMLElement, client: number, scroll: number, left = 0): HTMLElement {
  Object.defineProperty(el, "clientWidth", { configurable: true, get: () => client });
  Object.defineProperty(el, "scrollWidth", { configurable: true, get: () => scroll });
  el.scrollLeft = left;
  return el;
}

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const tabs = (n: number): TabItem[] => Array.from({ length: n }, (_, i) => ({ key: `t${i}`, label: `Tab ${i}`, current: i === 0 }));

function mount(props: { look?: "browser"; onAdd?: () => void; addLabel?: string }) {
  const [list, setList] = createSignal(tabs(3));
  dispose = render(() => createComponent(Tabs, { label: "Dashboards", ...props, get tabs() { return list(); } }), document.body);
  const box = document.querySelector<HTMLElement>(".ui-tabs");
  const strip = document.querySelector<HTMLElement>('[role="tablist"]');
  if (!box || !strip) throw new Error("no strip was drawn");
  return { box, strip, setList };
}

describe("the sides a strip fades", () => {
  it("are the ones with tabs out of view", () => {
    const el = document.createElement("div");
    expect(moreAt(sized(el, 200, 200))).toBeNull();
    expect(moreAt(sized(el, 200, 500))).toBe("end");
    expect(moreAt(sized(el, 200, 500, 150))).toBe("both");
    expect(moreAt(sized(el, 200, 500, 300))).toBe("start");
  });

  it("are followed as the strip scrolls and its tabs change, and a vertical wheel scrolls it sideways", async () => {
    const el = sized(document.createElement("div"), 200, 500);
    document.body.append(el);
    const told: MoreSide[] = [];
    const stop = watchStrip(el, (more) => { told.push(more); });
    expect(told).toEqual(["end"]);
    const wheel = new WheelEvent("wheel", { deltaY: 100, cancelable: true });
    el.dispatchEvent(wheel);
    expect(el.scrollLeft).toBe(100);
    expect(wheel.defaultPrevented).toBe(true);
    el.dispatchEvent(new Event("scroll"));
    expect(told.at(-1)).toBe("both");
    // A tab closes: the strip now fits.
    sized(el, 200, 200, 0);
    el.append(document.createElement("span"));
    await vi.waitFor(() => { expect(told.at(-1)).toBeNull(); });
    stop();
    el.dispatchEvent(new Event("scroll"));
    expect(told).toHaveLength(3);
  });

  it("follow a tab that widens when selected, never the strip's own data-more", async () => {
    const el = sized(document.createElement("div"), 200, 200);
    const tab = document.createElement("div");
    el.append(tab);
    document.body.append(el);
    const told: MoreSide[] = [];
    const stop = watchStrip(el, (more) => { told.push(more); el.dataset.more = more ?? ""; });
    expect(told).toEqual([null]);
    // Selected, the tab turns bold: wider, with no scroll, resize of the strip nor new tab.
    sized(el, 200, 230);
    tab.setAttribute("data-current", "");
    await vi.waitFor(() => { expect(told).toEqual([null, "end"]); });
    sized(el, 200, 200);
    tab.setAttribute("aria-selected", "false");
    await vi.waitFor(() => { expect(told).toEqual([null, "end", null]); });
    // The strip's own attribute is not followed: no read, though the content changed meanwhile.
    sized(el, 200, 260);
    el.dataset.more = "x";
    await new Promise<void>((done) => { queueMicrotask(done); });
    expect(told).toEqual([null, "end", null]);
    stop();
    tab.removeAttribute("data-current");
    await new Promise<void>((done) => { queueMicrotask(done); });
    expect(told).toHaveLength(3);
  });

  it("follow each tab's size, the tabs added later too, and let them all go on stop", async () => {
    const watched = new Set<Element>();
    let fire: (() => void) | undefined;
    let disconnected = 0;
    vi.stubGlobal("ResizeObserver", class {
      constructor(cb: () => void) { fire = cb; }
      observe(target: Element) { watched.add(target); }
      unobserve(target: Element) { watched.delete(target); }
      disconnect() { watched.clear(); disconnected += 1; }
    });
    try {
      const el = sized(document.createElement("div"), 200, 200);
      const first = document.createElement("div");
      el.append(first);
      document.body.append(el);
      const told: MoreSide[] = [];
      const stop = watchStrip(el, (more) => { told.push(more); });
      expect([...watched]).toEqual([el, first]);
      const second = document.createElement("div");
      el.append(second);
      await vi.waitFor(() => { expect([...watched]).toEqual([el, first, second]); });
      first.remove();
      await vi.waitFor(() => { expect([...watched]).toEqual([el, second]); });
      // A tab grows (bold): its observer reads the strip again.
      sized(el, 200, 240);
      fire?.();
      expect(told.at(-1)).toBe("end");
      const before = disconnected;
      stop();
      expect(disconnected).toBe(before + 1);
      expect(watched.size).toBe(0);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("is one fade, the top bar's strip's too", () => {
    expect(STRIP_FADE).toContain("data-[more=both]:[mask-image:");
    expect(headerTabsSource).toContain("STRIP_FADE");
    expect(headerTabsSource).not.toContain("mask-image");
  });
});

describe("a tab brought into view", () => {
  /** A strip `width` wide and a tab `tabWidth` wide at `at` in its content, the strip scrolled to `left`. */
  function strip(width: number, tabWidth: number, at: number, left: number, rtl = false) {
    const el = document.createElement("div");
    const tab = document.createElement("div");
    if (rtl) el.style.direction = "rtl";
    el.append(tab);
    document.body.append(el);
    el.scrollLeft = left;
    el.getBoundingClientRect = () => new DOMRect(0, 0, width, 30);
    tab.getBoundingClientRect = () => new DOMRect(at - el.scrollLeft, 0, tabWidth, 30);
    reveal(el, tab);
    return el.scrollLeft;
  }

  it("stops clear of the fade when there is room for it", () => {
    expect(strip(250, 100, 100, 100)).toBe(100 - FADE_PX);
    expect(strip(250, 100, 300, 0)).toBe(400 - 250 + FADE_PX);
  });

  it("is whole when it fits the strip but not between two fades", () => {
    // 10px on each side is all the room the 230px tab leaves in 250px.
    expect(strip(250, 230, 100, 100)).toBe(90);
    expect(strip(250, 230, 400, 0)).toBe(630 - 250 + 10);
    expect(strip(250, 250, 100, 0)).toBe(100);
  });

  it("shows its start when wider than the strip, at the right in right to left", () => {
    expect(strip(100, 300, 50, 0)).toBe(50);
    expect(strip(100, 300, 50, 0, true)).toBe(250);
  });
});

describe("ui-tabs' box and list", () => {
  it("fades the list, never the box that holds the line and the background", () => {
    const { box, strip } = mount({});
    expect(box.getAttribute("role")).toBeNull();
    expect(box.classList.contains("border-be")).toBe(true);
    expect(strip.className).toContain("data-[more=end]:");
    expect(strip.getAttribute("aria-label")).toBe("Dashboards");
  });

  it("draws a + after the list on every look, named by addLabel, the list holding only tabs", () => {
    for (const look of [undefined, "browser"] as const) {
      const onAdd = vi.fn();
      const { box, strip } = mount({ look, onAdd, addLabel: "New dashboard" });
      const add = box.querySelector<HTMLButtonElement>('[data-action="add-tab"]');
      expect(add?.getAttribute("aria-label")).toBe("New dashboard");
      expect(strip.contains(add)).toBe(false);
      expect(add?.previousElementSibling).toBe(strip);
      for (const child of strip.children) expect(child.getAttribute("role")).toBe("presentation");
      add?.click();
      expect(onAdd).toHaveBeenCalledTimes(1);
      dispose?.();
      dispose = undefined;
    }
  });

  it("names a + its view left unnamed, and draws none without onAdd", () => {
    expect(mount({ onAdd: () => undefined }).box.querySelector('[data-action="add-tab"]')?.getAttribute("aria-label")).toBe("New tab");
    dispose?.();
    expect(mount({}).box.querySelector('[data-action="add-tab"]')).toBeNull();
  });

  it("brings a tab the arrows focus clear of the fade", () => {
    const { strip } = mount({});
    vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function box(this: Element) {
      if (this === strip) return new DOMRect(0, 0, 150, 30);
      const at = [...strip.querySelectorAll("[data-key]")].indexOf(this);
      return at < 0 ? new DOMRect(0, 0, 0, 0) : new DOMRect(at * 100 - strip.scrollLeft, 0, 100, 30);
    });
    const first = strip.querySelector<HTMLElement>('[role="tab"]');
    first?.focus();
    first?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    expect(document.activeElement?.closest("[data-key]")?.getAttribute("data-key")).toBe("t1");
    // Tab 1 ends at 200: the strip's end (150) comes past it by the fade.
    expect(strip.scrollLeft).toBe(200 - 150 + 24);
    vi.restoreAllMocks();
  });
});
