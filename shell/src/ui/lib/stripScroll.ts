// A strip of tabs that scrolls sideways without a bar, shared by the top bar's strip
// (frame/tabStrip.ts) and `ui-tabs` (Tabs.tsx): the side(s) with more tabs out of view fade
// (`STRIP_FADE`, set by `data-more`), a tab brought into view stops clear of that fade, and a
// vertical wheel over the strip scrolls it sideways.

import { scrollEdges } from "./scrollEdges";

/** The fade's width at an edge with more tabs, in px (the mask's 1.5rem): a tab brought into view stops clear of it. */
export const FADE_PX = 24;
/** A wheel's line, in px, for a mouse that counts in lines. */
const LINE_PX = 16;

/** The side(s) of a strip with tabs out of view. */
export type MoreSide = "start" | "end" | "both" | null;

/**
 * The fade of a strip's edges, by its `data-more` (`moreAt`), over 1.5rem, so a label cut there
 * reads as "more this way". On the element that scrolls: what it masks fades with it, so a
 * border or a background meant to stay whole belongs to a box around it.
 */
export const STRIP_FADE = [
  "[--fade-to:to_right] rtl:[--fade-to:to_left]",
  "data-[more=start]:[mask-image:linear-gradient(var(--fade-to),transparent,#000_1.5rem)]",
  "data-[more=end]:[mask-image:linear-gradient(var(--fade-to),#000_calc(100%_-_1.5rem),transparent)]",
  "data-[more=both]:[mask-image:linear-gradient(var(--fade-to),transparent,#000_1.5rem,#000_calc(100%_-_1.5rem),transparent)]",
].join(" ");

const rtlOf = (el: Element): boolean => getComputedStyle(el).direction === "rtl";

/** The side(s) of the strip with tabs scrolled out of view (right to left, the start is the right). */
export function moreAt(strip: HTMLElement): MoreSide {
  const { start, end } = scrollEdges(strip.scrollLeft, strip.scrollWidth, strip.clientWidth);
  if (start && end) return "both";
  if (start) return "start";
  return end ? "end" : null;
}

/** How far from the strip's edges `reveal` keeps `tab`: the fade's width, or half the room a wide tab leaves. */
export function clearOf(strip: HTMLElement, tab: HTMLElement): number {
  const room = strip.getBoundingClientRect().width - tab.getBoundingClientRect().width;
  return Math.min(FADE_PX, Math.max(0, room / 2));
}

/**
 * Scrolls the strip, and nothing else (not the page), at once, so `tab` is whole in its view and
 * clear of the fades, as far as the room around it allows: a tab that fits is always whole. A tab
 * wider than the strip shows its start (its right in right to left).
 */
export function reveal(strip: HTMLElement, tab: HTMLElement): void {
  const s = strip.getBoundingClientRect();
  const t = tab.getBoundingClientRect();
  const clear = clearOf(strip, tab);
  const toStart = t.left - (s.left + clear);
  const toEnd = t.right - (s.right - clear);
  if (t.width > s.width) strip.scrollLeft += rtlOf(strip) ? toEnd : toStart;
  else if (toStart < 0) strip.scrollLeft += toStart;
  else if (toEnd > 0) strip.scrollLeft += toEnd;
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

/**
 * Follows `strip`: tells `tell` its sides to fade now, at each scroll, when it or one of its tabs
 * changes size (a tab selected turns bold), when its tabs change (added, removed, renamed) and when
 * a tab's `data-current` or `aria-selected` does; a vertical wheel scrolls it sideways. Answers
 * what stops it. Where the webview has no ResizeObserver, the rest is still followed. The strip's
 * own attributes (its `data-more`) are not watched, so telling never loops.
 */
export function watchStrip(strip: HTMLElement, tell: (more: MoreSide) => void): () => void {
  let last: MoreSide | undefined;
  const read = () => {
    const now = moreAt(strip);
    if (now !== last) tell(now);
    last = now;
  };
  const wheel = (e: WheelEvent) => { wheelSideways(strip, e); };
  strip.addEventListener("scroll", read, { passive: true });
  // Not passive: it keeps the page from taking the wheel it used.
  strip.addEventListener("wheel", wheel, { passive: false });
  const sizes = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(read);
  /** The strip and each tab it holds now; a tab gone is let go with the rest. */
  const observeSizes = () => {
    if (!sizes) return;
    sizes.disconnect();
    sizes.observe(strip);
    for (const tab of strip.children) sizes.observe(tab);
  };
  observeSizes();
  const tabs = new MutationObserver((records) => {
    if (records.some((r) => r.type === "childList" && r.target === strip)) observeSizes();
    read();
  });
  // `attributeFilter` leaves out the strip's `data-more`, which `tell` sets.
  tabs.observe(strip, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["data-current", "aria-selected"] });
  read();
  return () => {
    strip.removeEventListener("scroll", read);
    strip.removeEventListener("wheel", wheel);
    sizes?.disconnect();
    tabs.disconnect();
  };
}
