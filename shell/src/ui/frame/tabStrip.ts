// The header's tab strip as a scroller (HeaderTabs.tsx). The open tab is brought into view when
// the address moves, when the tabs load or change order and when the strip changes size, by
// scrolling the strip alone, at once; never on the person's own scroll. While they have scrolled
// it out of view, `away` says so (the "All tabs" button then stands for it). The edges fade on
// the sides with more tabs, a vertical wheel scrolls sideways, and the strip is one Tab stop:
// ← → Home End move the focus among its tabs (ui/lib/roving.ts), each brought into view.

import { createEffect, createMemo, createSignal, on, onCleanup, onMount, type Accessor } from "solid-js";
import { moveIndex } from "../lib/roving";

/** The fade's width at an edge with more tabs, in px (the strip's mask, 1.5rem): a tab brought into view stops clear of it. */
export const FADE_PX = 24;
/** A wheel's line, in px, for a mouse that counts in lines. */
const LINE_PX = 16;

/** The side(s) of a strip with tabs out of view. */
export type MoreSide = "start" | "end" | "both" | null;

const rtlOf = (el: Element): boolean => getComputedStyle(el).direction === "rtl";

/** The side(s) of the strip with tabs scrolled out of view (right to left, the start is the right). */
export function moreAt(strip: HTMLElement): MoreSide {
  const at = Math.abs(strip.scrollLeft);
  const start = at > 1;
  const end = strip.scrollWidth - strip.clientWidth - at > 1;
  if (start && end) return "both";
  if (start) return "start";
  return end ? "end" : null;
}

/** Whether `tab`'s middle is inside the strip's box: it shows there, cut or not. */
export function inView(strip: HTMLElement, tab: HTMLElement): boolean {
  const s = strip.getBoundingClientRect();
  const t = tab.getBoundingClientRect();
  const middle = t.left + t.width / 2;
  return middle >= s.left && middle <= s.right;
}

/** Scrolls the strip, and nothing else (not the page), at once, so `tab` is whole in its view and clear of the fades. */
export function reveal(strip: HTMLElement, tab: HTMLElement): void {
  const s = strip.getBoundingClientRect();
  const t = tab.getBoundingClientRect();
  if (t.left < s.left + FADE_PX) strip.scrollLeft += t.left - (s.left + FADE_PX);
  else if (t.right > s.right - FADE_PX) strip.scrollLeft += t.right - (s.right - FADE_PX);
}

/**
 * A vertical wheel over the strip scrolls it sideways, toward its end for a wheel down. Left to
 * the browser: Ctrl+wheel (zoom), a sideways wheel, and a wheel that moves nothing (no more tabs
 * that way), whose default is then kept.
 */
export function wheelSideways(strip: HTMLElement, e: WheelEvent): void {
  if (e.ctrlKey || e.deltaY === 0 || Math.abs(e.deltaX) >= Math.abs(e.deltaY)) return;
  const unit = e.deltaMode === 0 ? 1 : e.deltaMode === 1 ? LINE_PX : strip.clientWidth;
  const before = strip.scrollLeft;
  strip.scrollLeft = before + e.deltaY * unit * (rtlOf(strip) ? -1 : 1);
  if (strip.scrollLeft !== before) e.preventDefault();
}

/** The tab an arrow, Home or End moves the focus to, around the ends; null for another key, or with a modifier held (Alt+Shift+arrows move the tab). */
export function keyTarget(strip: HTMLElement, e: KeyboardEvent): HTMLElement | null {
  if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return null;
  const tabs = [...strip.querySelectorAll<HTMLElement>("[data-key]")];
  const to = moveIndex(tabs.length, tabs.indexOf(document.activeElement as HTMLElement), e.key, "horizontal", () => true, rtlOf(strip));
  return to === null ? null : tabs[to] ?? null;
}

/** Whether `el` has the keyboard's focus; a pointer's press focuses a tab too, and must not scroll the strip under it. */
function keyboardFocused(el: Element): boolean {
  try {
    return el.matches(":focus-visible");
  } catch {
    return true;
  }
}

export interface StripView {
  /** Takes the strip's element. */
  ref: (el: HTMLElement) => void;
  /** The side(s) to fade. */
  more: Accessor<MoreSide>;
  /** The open tab is in the strip, scrolled out of its view. */
  away: Accessor<boolean>;
  /** The strip's one Tab stop: the focused tab, else the open one, else the last focused, else the first. */
  tabStop: Accessor<string | null>;
  handlers: {
    onFocusIn: (e: FocusEvent) => void;
    onFocusOut: (e: FocusEvent) => void;
    onKeyDown: (e: KeyboardEvent) => void;
    onScroll: () => void;
  };
}

/** The strip's state, for the open tab `current` and the shown tabs' segments `order` (each tab an element with its segment in `data-key`). */
export function createStripView(current: Accessor<string | null>, order: Accessor<readonly string[]>): StripView {
  let strip: HTMLElement | undefined;
  const [more, setMore] = createSignal<MoreSide>(null);
  const [away, setAway] = createSignal(false);
  const [focused, setFocused] = createSignal<string | null>(null);
  const [last, setLast] = createSignal<string | null>(null);
  const tabOf = (segment: string | null) => (segment === null || !strip ? null : [...strip.querySelectorAll<HTMLElement>("[data-key]")].find((t) => t.dataset.key === segment) ?? null);
  /** Reads where the strip is: the sides to fade, and whether the open tab is out of view. */
  const measure = () => {
    if (!strip) return;
    setMore(moreAt(strip));
    const open = tabOf(current());
    setAway(open !== null && !inView(strip, open));
  };
  const show = (tab: HTMLElement | null) => {
    if (strip && tab) reveal(strip, tab);
    measure();
  };
  /** Where `bring` left the strip: a scroll that ends elsewhere is the person's (the wheel, a drag, the arrows). */
  let brought: number | undefined;
  /** The person scrolled the open tab out of view: a new size does not bring it back. */
  let left = false;
  /** Brings the open tab into view, by the strip itself: whatever it measures then (a strip too narrow to show the tab) is not the person's doing. */
  const bring = () => {
    show(tabOf(current()));
    brought = strip?.scrollLeft;
    left = false;
  };
  // The address moved, or the tabs came or changed order: the open tab comes into view. The
  // sequence is a memo, so a new list of the same tabs (the plugins' snapshot changing for
  // anything else) does not run `bring`, nor undo the person's scroll.
  const sequence = createMemo(() => order().join("\n"));
  createEffect(on([current, sequence], bring));
  onMount(() => {
    const el = strip;
    if (!el) return;
    const wheel = (e: WheelEvent) => { wheelSideways(el, e); };
    // Not passive: it keeps the page from taking the wheel it used.
    el.addEventListener("wheel", wheel, { passive: false });
    // A new size (the window's, the bar's other items): the open tab stays in view, unless the person scrolled it away.
    const resized = new ResizeObserver(() => {
      if (left) measure();
      else bring();
    });
    resized.observe(el);
    onCleanup(() => {
      el.removeEventListener("wheel", wheel);
      resized.disconnect();
    });
  });
  const known = (segment: string | null) => (segment !== null && order().includes(segment) ? segment : null);
  return {
    ref: (el) => { strip = el; },
    more,
    away,
    tabStop: () => known(focused()) ?? known(current()) ?? known(last()) ?? order()[0] ?? null,
    handlers: {
      onFocusIn: (e) => {
        const tab = e.target instanceof Element ? e.target.closest<HTMLElement>("[data-key]") : null;
        const segment = tab?.dataset.key;
        if (!tab || segment === undefined) return;
        setFocused(segment);
        setLast(segment);
        if (keyboardFocused(tab)) show(tab);
      },
      onFocusOut: (e) => {
        if (!(e.relatedTarget instanceof Node && strip?.contains(e.relatedTarget))) setFocused(null);
      },
      onKeyDown: (e) => {
        const to = strip ? keyTarget(strip, e) : null;
        if (!to) return;
        e.preventDefault();
        to.focus({ preventScroll: true });
        show(to);
      },
      onScroll: () => {
        measure();
        if (strip && strip.scrollLeft !== brought) left = away();
      },
    },
  };
}
