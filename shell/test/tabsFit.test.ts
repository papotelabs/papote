// @vitest-environment jsdom
// `ui-tabs` (ui/lib/Tabs.tsx) when its tabs do not fit, in the default look: the edges with more
// tabs fade (`data-more`), read again on a scroll, a new size of the strip or of a tab, and a tab
// removed; a vertical wheel scrolls it sideways (ui/lib/stripScroll.ts). The browser look keeps
// neither. A label carries its widths (`data-label`) once in the text; a mark of an icon alone is
// a compact pill, one with a text keeps its own. jsdom lays nothing out: `lay` gives the strip its size.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";

const TAB_PX = 100;
const observed = new Set<Element>();
let resized: (() => void) | undefined;

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class {
    constructor(changed: () => void) { resized = changed; }
    observe(el: Element): void { observed.add(el); }
    unobserve(el: Element): void { observed.delete(el); }
    disconnect(): void { observed.clear(); }
  });
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

/** The strip `width` wide, its tabs TAB_PX each; its scroll stops at its ends and says so. */
function lay(strip: HTMLElement, width: number): void {
  const content = () => strip.querySelectorAll("[data-key]").length * TAB_PX;
  let at = 0;
  Object.defineProperty(strip, "scrollWidth", { configurable: true, get: content });
  Object.defineProperty(strip, "clientWidth", { configurable: true, get: () => width });
  Object.defineProperty(strip, "scrollLeft", {
    configurable: true,
    get: () => at,
    set: (to: number) => {
      at = Math.max(0, Math.min(content() - width, to));
      strip.dispatchEvent(new Event("scroll"));
    },
  });
}

const tabsOf = (n: number, over: Partial<TabItem> = {}): TabItem[] =>
  Array.from({ length: n }, (_, i) => ({ key: `t${String(i)}`, label: `Session ${String(i)}`, icon: "terminal", closable: true, ...over }));

function mount(first: TabItem[], look?: "browser") {
  const [tabs, setTabs] = createSignal(first);
  dispose = render(() => createComponent(Tabs, { label: "Sessions", look, get tabs() { return tabs(); } }), document.body);
  const strip = document.querySelector<HTMLElement>('[role="tablist"]');
  if (!strip) throw new Error("no strip was drawn");
  return { strip, setTabs };
}

describe("a default strip fuller than its width", () => {
  it("fades the sides with more tabs, following its scroll", () => {
    const { strip } = mount(tabsOf(10));
    lay(strip, 300);
    resized?.();
    expect(strip.dataset.more).toBe("end");
    strip.scrollLeft = 200;
    expect(strip.dataset.more).toBe("both");
    strip.scrollLeft = 9999;
    expect(strip.dataset.more).toBe("start");
  });

  it("follows its own size and its tabs': each tab drawn is watched, a removed one no longer", async () => {
    const { strip, setTabs } = mount(tabsOf(4));
    lay(strip, 300);
    expect(observed.has(strip)).toBe(true);
    const tabs = [...strip.querySelectorAll("[data-key]")];
    expect(tabs.every((t) => observed.has(t))).toBe(true);
    resized?.();
    expect(strip.dataset.more).toBe("end");
    // The window widens: everything fits, no fade.
    lay(strip, 2000);
    resized?.();
    expect(strip.dataset.more).toBeUndefined();
    // Narrow again, then tabs close until the rest fit: read once they are gone.
    lay(strip, 300);
    resized?.();
    expect(strip.dataset.more).toBe("end");
    setTabs(tabsOf(2));
    expect(observed.has(tabs[3] as Element)).toBe(false);
    await Promise.resolve();
    expect(strip.dataset.more).toBeUndefined();
  });

  it("scrolls sideways on a vertical wheel, and keeps the page from taking it", () => {
    const { strip } = mount(tabsOf(10));
    lay(strip, 300);
    const e = new WheelEvent("wheel", { deltaY: 100, bubbles: true, cancelable: true });
    strip.dispatchEvent(e);
    expect(strip.scrollLeft).toBe(100);
    expect(e.defaultPrevented).toBe(true);
    expect(strip.dataset.more).toBe("both");
  });

  it("is left alone in the browser look: no fade, the wheel the browser's", () => {
    const { strip } = mount(tabsOf(10), "browser");
    lay(strip, 300);
    resized?.();
    strip.scrollLeft = 200;
    expect(strip.dataset.more).toBeUndefined();
    const e = new WheelEvent("wheel", { deltaY: 100, bubbles: true, cancelable: true });
    strip.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(false);
    expect(strip.querySelector("[data-label]")).toBeNull();
  });
});

describe("a tab's label and mark", () => {
  it("holds the label once as text, its widths in data-label", () => {
    const { strip } = mount([{ key: "a", label: "Windows PowerShell", current: true }]);
    const label = strip.querySelector<HTMLElement>(".ui-tab-label");
    expect(label?.dataset.label).toBe("Windows PowerShell");
    expect(strip.querySelector('[role="tab"]')?.textContent).toBe("Windows PowerShell");
  });

  it("draws an icon alone as a compact pill, as wide on both sides", () => {
    const { strip } = mount([{ key: "a", label: "cmd", mark: { icon: "bot", label: "opened by an agent" } }]);
    const pill = strip.querySelector(".ui-tab-mark");
    expect(pill?.classList.contains("px-[0.3rem]")).toBe(true);
    expect(pill?.classList.contains("pe-[0.4rem]")).toBe(false);
    expect(pill?.querySelector(".ui-tab-mark-text")).toBeNull();
  });

  it("keeps a mark's text, with room after it", () => {
    const { strip } = mount([{ key: "a", label: "cmd", mark: { icon: "bot", text: "Fix the build", label: "opened by an agent" } }]);
    const pill = strip.querySelector(".ui-tab-mark");
    expect(pill?.classList.contains("pe-[0.4rem]")).toBe(true);
    expect(pill?.querySelector(".ui-tab-mark-text")?.textContent).toBe("Fix the build");
  });
});
