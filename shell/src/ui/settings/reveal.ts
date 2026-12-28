// Bringing an entry into view inside its own scroll box and no other: `scrollIntoView` would also
// scroll the page around the box, which a change of the side list's entry must not do.

/**
 * How far to move a box showing [from, to] so that [start, end] shows, as `block: "nearest"`:
 * 0 when it already does; when it is longer than the box, its start shows.
 */
export function nearest(start: number, end: number, from: number, to: number): number {
  if (start < from) return start - from;
  if (end > to) return Math.min(end - to, start - from);
  return 0;
}

/**
 * Scrolls `box` alone, the least that shows `el` whole (its border, and the box's padding beside
 * it, which holds the focus ring), both ways. A box that does not scroll stays.
 */
export function revealIn(box: Element, el: Element): void {
  const b = box.getBoundingClientRect();
  const r = el.getBoundingClientRect();
  const s = getComputedStyle(box);
  const pad = (v: string) => Number.parseFloat(v) || 0;
  box.scrollTop += nearest(r.top - pad(s.paddingTop), r.bottom + pad(s.paddingBottom), b.top, b.bottom);
  box.scrollLeft += nearest(r.left - pad(s.paddingLeft), r.right + pad(s.paddingRight), b.left, b.right);
}

/** The nearest box around `el` that scrolls up and down (the page's column), or null. */
export function scrollerOf(el: Element): HTMLElement | null {
  for (let at = el.parentElement; at !== null; at = at.parentElement) {
    const y = getComputedStyle(at).overflowY;
    if (y === "auto" || y === "scroll") return at;
  }
  return null;
}

/** Shows each marked entry of `nav` (`aria-current`) in the row that holds it, then in `nav`. */
export function revealCurrent(nav: HTMLElement): void {
  for (const el of nav.querySelectorAll("a[aria-current]")) {
    const row = el.parentElement;
    if (row !== null && row !== nav) revealIn(row, el);
    revealIn(nav, el);
  }
}
