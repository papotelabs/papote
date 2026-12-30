// The workspace's tabs as a scroller: the tabs rail's list (TabsRail.tsx, `axis: "y"`) and, at
// compact width, the top bar's strip (HeaderTabs.tsx, `axis: "x"`). The open tab is brought into
// view when the address moves, when the tabs load or change order and when the list changes size,
// by scrolling the list alone, at once; never on the person's own scroll. While they have scrolled
// it out of view, `away` says so (the "All tabs" button then stands for it), and `outOfView`
// counts the tabs not in view (the rail's All tabs shows it). The edges fade on the sides with
// more tabs, a vertical wheel scrolls the strip sideways, and the list is one Tab stop: the arrows
// along it, Home and End move the focus among its tabs (ui/lib/roving.ts), each brought into view.

import { createEffect, createMemo, createSignal, on, onCleanup, onMount, type Accessor } from "solid-js";
import { moveIndex } from "../lib/roving";
import { scrollEdges } from "../lib/scrollEdges";
import { FADE_PX, moreAt, reveal, wheelSideways, type MoreSide } from "../lib/stripScroll";

// The fade, `reveal` and the wheel are ui/lib/stripScroll.ts's, shared with `ui-tabs`.
export { FADE_PX, moreAt, reveal, wheelSideways, type MoreSide } from "../lib/stripScroll";

/** The list's direction: `x` the top bar's strip, `y` the rail's column. */
export type StripAxis = "x" | "y";

const rtlOf = (el: Element): boolean => getComputedStyle(el).direction === "rtl";

/** Whether `tab`'s middle is inside the list's box along `axis`: it shows there, cut or not. */
export function inView(strip: HTMLElement, tab: HTMLElement, axis: StripAxis = "x"): boolean {
  const s = strip.getBoundingClientRect();
  const t = tab.getBoundingClientRect();
  if (axis === "y") {
    const middle = t.top + t.height / 2;
    return middle >= s.top && middle <= s.bottom;
  }
  const middle = t.left + t.width / 2;
  return middle >= s.left && middle <= s.right;
}

/** The side(s) of a column with tabs scrolled out of view: `start` above, `end` below. */
export function moreAtY(list: HTMLElement): MoreSide {
  const { start, end } = scrollEdges(list.scrollTop, list.scrollHeight, list.clientHeight);
  if (start && end) return "both";
  if (start) return "start";
  return end ? "end" : null;
}

/** `reveal` down a column: scrolls it alone so `tab` is whole in view and clear of the fades, as far as the room allows. */
export function revealY(list: HTMLElement, tab: HTMLElement): void {
  const s = list.getBoundingClientRect();
  const t = tab.getBoundingClientRect();
  const clear = Math.min(FADE_PX, Math.max(0, (s.height - t.height) / 2));
  const toTop = t.top - (s.top + clear);
  const toBottom = t.bottom - (s.bottom - clear);
  if (toTop < 0 || t.height > s.height) list.scrollTop += toTop;
  else if (toBottom > 0) list.scrollTop += toBottom;
}

/** The tab an arrow along the list, Home or End moves the focus to, around the ends; null for another key, or with a modifier held (Alt+Shift+arrows move the tab). */
export function keyTarget(strip: HTMLElement, e: KeyboardEvent, axis: StripAxis = "x"): HTMLElement | null {
  if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return null;
  const tabs = [...strip.querySelectorAll<HTMLElement>("[data-key]")];
  const to = moveIndex(tabs.length, tabs.indexOf(document.activeElement as HTMLElement), e.key, axis === "y" ? "vertical" : "horizontal", () => true, rtlOf(strip));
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
  /** Takes the list's element. */
  ref: (el: HTMLElement) => void;
  /** The side(s) to fade. */
  more: Accessor<MoreSide>;
  /** The open tab is in the list, scrolled out of its view. */
  away: Accessor<boolean>;
  /** How many of the list's tabs are out of its view. */
  outOfView: Accessor<number>;
  /** The list's one Tab stop: the focused tab, else the open one, else the last focused, else the first. */
  tabStop: Accessor<string | null>;
  handlers: {
    onFocusIn: (e: FocusEvent) => void;
    onFocusOut: (e: FocusEvent) => void;
    onKeyDown: (e: KeyboardEvent) => void;
    onScroll: () => void;
  };
}

/** The list's state, for the open tab `current` and the shown tabs' segments `order` (each tab an element with its segment in `data-key`). */
export function createStripView(current: Accessor<string | null>, order: Accessor<readonly string[]>, axis: StripAxis = "x"): StripView {
  let strip: HTMLElement | undefined;
  const [more, setMore] = createSignal<MoreSide>(null);
  const [away, setAway] = createSignal(false);
  const [outOfView, setOutOfView] = createSignal(0);
  const [focused, setFocused] = createSignal<string | null>(null);
  const [last, setLast] = createSignal<string | null>(null);
  const tabsOf = () => (strip ? [...strip.querySelectorAll<HTMLElement>("[data-key]")] : []);
  const tabOf = (segment: string | null) => (segment === null ? null : tabsOf().find((t) => t.dataset.key === segment) ?? null);
  const position = () => (axis === "y" ? strip?.scrollTop : strip?.scrollLeft);
  /** Reads where the list is: the sides to fade, whether the open tab is out of view, and how many are. */
  const measure = () => {
    const el = strip;
    if (!el) return;
    setMore(axis === "y" ? moreAtY(el) : moreAt(el));
    const open = tabOf(current());
    setAway(open !== null && !inView(el, open, axis));
    setOutOfView(tabsOf().filter((t) => !inView(el, t, axis)).length);
  };
  const show = (tab: HTMLElement | null) => {
    if (strip && tab) {
      if (axis === "y") revealY(strip, tab);
      else reveal(strip, tab);
    }
    measure();
  };
  /** Where `bring` left the list: a scroll that ends elsewhere is the person's (the wheel, a drag, the arrows). */
  let brought: number | undefined;
  /** The person scrolled the open tab out of view: a new size does not bring it back. */
  let left = false;
  /** Brings the open tab into view, by the list itself: whatever it measures then (a list too small to show the tab) is not the person's doing. */
  const bring = () => {
    show(tabOf(current()));
    brought = position();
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
    // Not passive: it keeps the page from taking the wheel it used. A column scrolls by itself.
    if (axis === "x") el.addEventListener("wheel", wheel, { passive: false });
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
    outOfView,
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
        const to = strip ? keyTarget(strip, e, axis) : null;
        if (!to) return;
        e.preventDefault();
        to.focus({ preventScroll: true });
        show(to);
      },
      onScroll: () => {
        measure();
        if (strip && position() !== brought) left = away();
      },
    },
  };
}
