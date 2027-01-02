// @vitest-environment jsdom
// `ui-tabs` (ui/lib/Tabs.tsx, stripKeep.ts) whose strip changes width after the current tab was
// shown: its first layout settling, a window or pane narrowed, a header's meta giving way. The
// current tab, whole in view before the change, is brought clear of the fade again; one the person
// scrolled out of view is left where they put it.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";
import { FADE_PX } from "../src/ui/lib/stripScroll";

const TAB_PX = 100;
/** The strip's width now: changed by a test, then told through `resize`. */
let stripPx = 600;

/** jsdom lays nothing out: a strip `stripPx` wide whose tabs are TAB_PX each, side by side, placed by its scroll. */
function laidOut(): void {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function box(this: Element) {
    const strip = this.closest('[role="tablist"]');
    if (!strip) return new DOMRect(0, 0, 0, 0);
    if (this === strip) return new DOMRect(0, 0, stripPx, 30);
    const at = [...strip.querySelectorAll("[data-key]")].indexOf(this);
    return at < 0 ? new DOMRect(0, 0, 0, 0) : new DOMRect(at * TAB_PX - strip.scrollLeft, 0, TAB_PX, 30);
  });
}

/** A ResizeObserver whose callbacks a test calls: `resize(el)` tells every observer of `el`. */
const observers = new Set<{ cb: ResizeObserverCallback; els: Set<Element> }>();
class FakeResizeObserver {
  private readonly entry: { cb: ResizeObserverCallback; els: Set<Element> };
  constructor(cb: ResizeObserverCallback) { this.entry = { cb, els: new Set() }; observers.add(this.entry); }
  observe(el: Element): void { this.entry.els.add(el); }
  unobserve(el: Element): void { this.entry.els.delete(el); }
  disconnect(): void { this.entry.els.clear(); }
}
const resize = (el: Element) => {
  for (const o of [...observers]) if (o.els.has(el)) o.cb([], o as unknown as ResizeObserver);
};

const tabsOf = (current: string, keys = ["a", "b", "c", "d", "e"]): TabItem[] =>
  keys.map((key) => ({ key, label: `${key}.md`, current: key === current }));

let dispose: (() => void) | undefined;
beforeEach(() => {
  laidOut();
  vi.stubGlobal("ResizeObserver", FakeResizeObserver);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  stripPx = 600;
  observers.clear();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function mount(first: TabItem[]) {
  const [tabs, setTabs] = createSignal(first);
  dispose = render(() => createComponent(Tabs, { label: "Dashboards", get tabs() { return tabs(); } }), document.body);
  const strip = document.querySelector<HTMLElement>('[role="tablist"]');
  if (!strip) throw new Error("no strip was drawn");
  /** The strip takes `px`, as the layout would, and its observers are told. */
  const narrow = (px: number) => { stripPx = px; resize(strip); };
  /** The person scrolls the strip to `x`. */
  const scrollTo = (x: number) => { strip.scrollLeft = x; strip.dispatchEvent(new Event("scroll")); };
  return { strip, setTabs, narrow, scrollTo };
}

describe("a strip whose width changes after its current tab was shown", () => {
  it("brings the current tab clear of the fade when the strip settles narrower than at its first draw", () => {
    // Drawn 600 wide, d (300 to 400) is in view: nothing moves; then the strip gets 250.
    const { strip, narrow } = mount(tabsOf("d"));
    expect(strip.scrollLeft).toBe(0);
    narrow(250);
    expect(strip.scrollLeft).toBe(400 - 250 + FADE_PX);
  });

  it("follows each narrowing while the person leaves the strip alone, and moves nothing when it widens", () => {
    const { strip, narrow } = mount(tabsOf("e"));
    narrow(400);
    expect(strip.scrollLeft).toBe(500 - 400 + FADE_PX);
    narrow(300);
    expect(strip.scrollLeft).toBe(500 - 300 + FADE_PX);
    narrow(500);
    expect(strip.scrollLeft).toBe(500 - 300 + FADE_PX);
  });

  it("keeps a tab just added and made current clear when the strip then narrows", () => {
    const { strip, setTabs, narrow } = mount(tabsOf("a"));
    narrow(320);
    setTabs(tabsOf("f", ["a", "b", "c", "d", "e", "f"]));
    expect(strip.scrollLeft).toBe(600 - 320 + FADE_PX);
    // The "+" goes (the limit reached) or the meta comes back: the strip loses a little more.
    narrow(280);
    expect(strip.scrollLeft).toBe(600 - 280 + FADE_PX);
  });

  it("leaves a current tab the person scrolled out of view, until they bring it back themselves", () => {
    const { strip, narrow, scrollTo } = mount(tabsOf("e"));
    narrow(300);
    scrollTo(0);
    narrow(250);
    expect(strip.scrollLeft).toBe(0);
    // Scrolled back so e is whole: kept in view again.
    scrollTo(500 - 250);
    narrow(200);
    expect(strip.scrollLeft).toBe(500 - 200 + FADE_PX);
  });

  it("moves nothing when only the strip's height changes, nor with no current tab", () => {
    const first = mount(tabsOf("e"));
    first.narrow(300);
    // The person puts e (400 to 500) flush with the end, whole but under the fade; the strip's height changes.
    first.scrollTo(200);
    first.narrow(300);
    expect(first.strip.scrollLeft).toBe(200);
    dispose?.();
    const none = mount(tabsOf(""));
    none.narrow(250);
    expect(none.strip.scrollLeft).toBe(0);
  });
});
