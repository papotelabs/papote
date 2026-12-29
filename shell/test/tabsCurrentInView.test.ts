// @vitest-environment jsdom
// `ui-tabs` (ui/lib/Tabs.tsx) fuller than its width, as Files' open tabs after a reload: the strip
// is the containing block of its tabs' screen-reader words (else those of a tab out of view widen
// the page around it, which slides), and the current tab is brought into view by the strip's own
// scroll, clear of the edge's fade, when the strip is first drawn and when another tab becomes the
// current one; never on another update, so the person's own scroll is kept.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FADE_PX } from "../src/ui/lib/stripScroll";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";

const TAB_PX = 100;
const STRIP_PX = 250;

/** jsdom lays nothing out: a strip STRIP_PX wide whose tabs are TAB_PX each, placed by the strip's scroll. */
function laidOut(): void {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function box(this: Element) {
    const strip = this.closest('[role="tablist"]');
    if (!strip) return new DOMRect(0, 0, 0, 0);
    if (this === strip) return new DOMRect(0, 0, STRIP_PX, 30);
    const at = [...strip.querySelectorAll("[data-key]")].indexOf(this);
    return at < 0 ? new DOMRect(0, 0, 0, 0) : new DOMRect(at * TAB_PX - strip.scrollLeft, 0, TAB_PX, 30);
  });
}

/** The tabs a to e, `current` the current one (none for ""), each changed by `over`. */
const tabsOf = (current: string, over: Record<string, Partial<TabItem>> = {}): TabItem[] =>
  ["a", "b", "c", "d", "e"].map((key) => ({ key, label: `${key}.md`, closable: true, current: key === current, ...over[key] }));

let dispose: (() => void) | undefined;
beforeEach(laidOut);
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.restoreAllMocks();
});

/** Draws the strip, in place of the one drawn before. */
function mount(first: TabItem[], look?: "browser") {
  dispose?.();
  const [tabs, setTabs] = createSignal(first);
  dispose = render(() => createComponent(Tabs, { label: "Open files", look, get tabs() { return tabs(); } }), document.body);
  const strip = document.querySelector<HTMLElement>('[role="tablist"]');
  if (!strip) throw new Error("no strip was drawn");
  return { strip, setTabs };
}

describe("a strip fuller than its width", () => {
  it("is the containing block of its tabs' hidden words, in both looks", () => {
    for (const look of [undefined, "browser"] as const) {
      const { strip } = mount(tabsOf("a", { e: { dot: true } }), look);
      expect(strip.querySelector('[data-key="e"] .sr-only')).not.toBeNull();
      expect(strip.classList.contains("relative")).toBe(true);
    }
  });

  it("shows the current tab when first drawn, by its own scroll and just enough to clear the fade", () => {
    // The last tab ends at 500: the strip's end comes past it by the fade's width (a browser stops at the end).
    expect(mount(tabsOf("e")).strip.scrollLeft).toBe(500 - STRIP_PX + FADE_PX);
    // A tab cut by the strip's end (200 to 300) comes whole into view, clear of the fade.
    expect(mount(tabsOf("c")).strip.scrollLeft).toBe(300 - STRIP_PX + FADE_PX);
    // In view already, or no current tab: nothing moves.
    expect(mount(tabsOf("b")).strip.scrollLeft).toBe(0);
    expect(mount(tabsOf("")).strip.scrollLeft).toBe(0);
  });

  it("follows the current tab when another becomes it, toward either end, and keeps the person's own scroll on any other update", () => {
    const { strip, setTabs } = mount(tabsOf("a"));
    setTabs(tabsOf("d"));
    expect(strip.scrollLeft).toBe(400 - STRIP_PX + FADE_PX);
    // The person scrolls the strip; the current tab is edited, another renamed, another closed: it stays where it was put.
    strip.scrollLeft = 0;
    setTabs(tabsOf("d", { d: { dot: true }, a: { label: "renamed.md" } }));
    setTabs(tabsOf("d").filter((t) => t.key !== "b"));
    expect(strip.scrollLeft).toBe(0);
    // A file opens: its new tab, the current one, is past the end.
    setTabs([...tabsOf(""), { key: "f", label: "f.md", current: true }]);
    expect(strip.scrollLeft).toBe(600 - STRIP_PX + FADE_PX);
    // A tab before the strip's start: the strip's start comes the fade's width before the tab's.
    setTabs(tabsOf("b"));
    expect(strip.scrollLeft).toBe(100 - FADE_PX);
  });
});
