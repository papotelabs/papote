// @vitest-environment jsdom
// `ui-tabs` (ui/lib/Tabs.tsx) fuller than its width: its list fades at the edge(s) with more tabs
// and a vertical wheel scrolls it sideways (ui/lib/stripScroll.ts, shared with the top bar's
// strip); with `onAdd`, on any look, a "+" stands in the strip's box after the list, which holds
// only tabs.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";
import { moreAt, STRIP_FADE, watchStrip, type MoreSide } from "../src/ui/lib/stripScroll";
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

  it("is one fade, the top bar's strip's too", () => {
    expect(STRIP_FADE).toContain("data-[more=both]:[mask-image:");
    expect(headerTabsSource).toContain("STRIP_FADE");
    expect(headerTabsSource).not.toContain("mask-image");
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
