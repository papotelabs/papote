// @vitest-environment jsdom
// `ui-tabs` (ui/lib/Tabs.tsx) fuller than its width, as Files' open tabs after a reload: the strip
// is the containing block of its tabs' screen-reader words (else those of a tab out of view widen
// the page around it, which slides), and the current tab is brought into view by the strip's own
// scroll when the strip is first drawn and when another tab becomes the current one; never on
// another update, so the person's own scroll is kept.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Tabs, type TabItem } from "../src/ui/lib/Tabs";
import { FADE_PX } from "../src/ui/lib/stripScroll";

const TAB_PX = 100;
const STRIP_PX = 250;
/** What a tab's unsaved dot, lock or mark adds to its width. */
const MARK_PX = 11;

/** The tabs' width without marks: less once they share a fuller strip. */
let tabPx = TAB_PX;
/** The tab labelled wide.md leaves less room in the strip than its two fades. */
const WIDE_PX = 210;

/** A tab's width: `tabPx` (WIDE_PX for wide.md), and MARK_PX for each of its dot, lock and mark. */
const widthOf = (tab: Element): number =>
  (tab.textContent.includes("wide.md") ? WIDE_PX : tabPx) + MARK_PX * tab.querySelectorAll(".ui-tab-dot, .ui-tab-lock, .ui-tab-mark").length;

/** jsdom lays nothing out: a strip STRIP_PX wide whose tabs are side by side (widthOf), placed by the strip's scroll. */
function laidOut(): void {
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function box(this: Element) {
    const strip = this.closest('[role="tablist"]');
    if (!strip) return new DOMRect(0, 0, 0, 0);
    if (this === strip) return new DOMRect(0, 0, STRIP_PX, 30);
    const tabs = [...strip.querySelectorAll("[data-key]")];
    const at = tabs.indexOf(this);
    if (at < 0) return new DOMRect(0, 0, 0, 0);
    const left = tabs.slice(0, at).reduce((sum, t) => sum + widthOf(t), 0);
    return new DOMRect(left - strip.scrollLeft, 0, widthOf(this), 30);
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
  tabPx = TAB_PX;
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
    // The last tab ends at 500: the strip's end comes past it by the fade (a browser stops at the end).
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
    // A tab before the strip's start: its start comes to the tab's, less the fade.
    setTabs(tabsOf("b"));
    expect(strip.scrollLeft).toBe(100 - FADE_PX);
  });

  it("keeps the current tab whole in view, clear of the fade, when it grows at the strip's end", () => {
    // e (400 to 500) is shown clear of the fade; its unsaved dot widens it into it.
    const { strip, setTabs } = mount(tabsOf("e"));
    expect(strip.scrollLeft).toBe(500 - STRIP_PX + FADE_PX);
    setTabs(tabsOf("e", { e: { dot: true } }));
    expect(strip.scrollLeft).toBe(500 + MARK_PX - STRIP_PX + FADE_PX);
    // A lock and a mark too, drawn anew each time; the dot going shrinks it: nothing moves back.
    setTabs(tabsOf("e", { e: { dot: true, lock: true } }));
    expect(strip.scrollLeft).toBe(500 + 2 * MARK_PX - STRIP_PX + FADE_PX);
    setTabs(tabsOf("e", { e: { dot: true, lock: true, mark: { icon: "bot", text: "Claude", label: "Claude's session" } } }));
    expect(strip.scrollLeft).toBe(500 + 3 * MARK_PX - STRIP_PX + FADE_PX);
    setTabs(tabsOf("e", { e: { lock: true } }));
    expect(strip.scrollLeft).toBe(500 + 3 * MARK_PX - STRIP_PX + FADE_PX);
    // Flush with the strip's end (as a browser leaves the last tab), give or take a fraction of a
    // pixel (the strip's scroll is whole pixels): still kept in view.
    strip.scrollLeft = 500 + MARK_PX - STRIP_PX - 0.5;
    setTabs(tabsOf("e", { e: { lock: true, dot: true } }));
    expect(strip.scrollLeft).toBe(500 + 2 * MARK_PX - STRIP_PX + FADE_PX);
  });

  it("leaves the start of the current tab where the person put it when the tab grows and its end still fits", () => {
    // b's start (100) is cut by 5 at the strip's start; a tab before it grows, alone then with b.
    for (const label of ["b.md", "wide.md"]) {
      for (const together of [false, true]) {
        const { strip, setTabs } = mount(tabsOf("b", { b: { label } }));
        strip.scrollLeft = 105;
        if (!together) setTabs(tabsOf("b", { a: { dot: true }, b: { label } }));
        setTabs(tabsOf("b", { a: { dot: true }, b: { label, dot: true } }));
        expect(strip.scrollLeft).toBe(105);
      }
    }
  });

  it("keeps the current tab whole when it grows after the tabs shrank to share the strip", () => {
    const { strip, setTabs } = mount(tabsOf("e"));
    // Narrower tabs, none of them changed: e is now 320 to 400, flush with the strip's end.
    tabPx = 80;
    strip.scrollLeft = 400 - STRIP_PX;
    setTabs(tabsOf("e", { e: { dot: true } }));
    expect(strip.scrollLeft).toBe(400 + MARK_PX - STRIP_PX + FADE_PX);
  });

  // QA f_01MB9SWZMPNHA24DRSQQK2DDEE: the Browser view draws every tab anew at each change; closing
  // another tab left the strip at its start, the current tab out of view. Here the strip loses its
  // scroll once none of the tabs it was scrolled over is drawn any more, as the browser showed.
  it("keeps the current tab in view when the tabs are drawn anew, unless the person had scrolled it away", () => {
    const { strip, setTabs } = mount(tabsOf("e"), "browser");
    let value = strip.scrollLeft;
    let over = new Set(strip.querySelectorAll("[data-key]"));
    Object.defineProperty(strip, "scrollLeft", {
      configurable: true,
      get: () => {
        if (![...strip.querySelectorAll("[data-key]")].some((t) => over.has(t))) value = 0;
        return value;
      },
      set: (v: number) => { value = v; over = new Set(strip.querySelectorAll("[data-key]")); },
    });
    // b closes: every tab is new, e now ends at 400.
    setTabs(tabsOf("e").filter((t) => t.key !== "b").map((t) => ({ ...t })));
    expect(strip.scrollLeft).toBe(400 - STRIP_PX + FADE_PX);
    // The person scrolls e away; a redraw leaves it where it was put.
    strip.scrollLeft = 0;
    setTabs(tabsOf("e").filter((t) => t.key !== "b").map((t) => ({ ...t, label: `${t.key}.txt` })));
    expect(strip.scrollLeft).toBe(0);
  });

  it("does not move when the current tab grows and still fits, nor when the person had scrolled it away", () => {
    // b (100 to 200) grows to 211, still whole in view and clear of the fade.
    const first = mount(tabsOf("b"));
    first.setTabs(tabsOf("b", { b: { dot: true } }));
    expect(first.strip.scrollLeft).toBe(0);
    // e scrolled out of view, then cut at the strip's end: its dot pulls it back neither time.
    const { strip, setTabs } = mount(tabsOf("e"));
    strip.scrollLeft = 0;
    setTabs(tabsOf("e", { e: { dot: true } }));
    expect(strip.scrollLeft).toBe(0);
    strip.scrollLeft = 200;
    setTabs(tabsOf("e", { e: { dot: true, lock: true } }));
    expect(strip.scrollLeft).toBe(200);
    // Another tab becoming the current one is still brought into view, as before.
    setTabs(tabsOf("b", { e: { dot: true, lock: true } }));
    expect(strip.scrollLeft).toBe(100 - FADE_PX);
    setTabs(tabsOf("e", { e: { dot: true, lock: true } }));
    expect(strip.scrollLeft).toBe(500 + 2 * MARK_PX - STRIP_PX + FADE_PX);
  });
});
