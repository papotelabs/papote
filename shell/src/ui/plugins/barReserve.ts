// A top-bar view item keeps its room while it loads: its width once drawn is kept on this machine
// (state/layout.ts) and reserved on its box while its view is pending at the next load, so the tabs
// beside it do not jump sideways when it draws. Only while pending: a drawn, failed or empty view
// takes its own width, and a phone-wide bar reserves nothing (the view draws smaller there).

import { barItemWidth, keepBarItemWidth } from "../../state/layout";
import { BREAKPOINTS } from "../../styles/breakpoints";

/** Where `regular:` starts: a phone-wide window neither reserves nor keeps a width. */
const REGULAR_UP = `(min-width: ${BREAKPOINTS.regular}rem)`;
const phoneWide = (): boolean => typeof matchMedia === "function" && !matchMedia(REGULAR_UP).matches;

/**
 * The item's box: its kept width (`--bar-reserve`) as its least width while it holds its pending
 * element (`data-bar-pending`), at regular width and wider.
 */
export const BAR_RESERVE = "regular:has-[[data-bar-pending]]:[min-inline-size:var(--bar-reserve)]";

/**
 * The box's style: the kept width as `--bar-reserve`; none when nothing is kept. Reactive: it follows
 * each new measurement (a view reloaded in a box that stays mounted). No layout loop: the width is
 * measured only once drawn, and reserved only while pending.
 */
export function barReserveStyle(key: string): Record<string, string> {
  const width = barItemWidth(key);
  return width ? { "--bar-reserve": `${width}px` } : {};
}

/**
 * Keeps `box`'s width under `key` each time it changes while its view is drawn (never while it
 * loads, nor while the bar is hidden or phone-wide). Only a ResizeObserver reads it: no layout loop. Returns the stop.
 */
export function keepDrawnWidth(box: HTMLElement, key: string): () => void {
  if (typeof ResizeObserver !== "function") return () => undefined;
  const observer = new ResizeObserver((entries) => {
    const entry = entries.at(-1);
    if (!entry || box.getClientRects().length === 0 || phoneWide()) return;
    if (!box.querySelector('.remote-view[data-view-state="drawn"]')) return;
    keepBarItemWidth(key, entry.borderBoxSize[0]?.inlineSize ?? entry.contentRect.width);
  });
  observer.observe(box);
  return () => { observer.disconnect(); };
}
