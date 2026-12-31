/**
 * Makes a scrollable box reachable by keyboard (axe's `scrollable-region-focusable`): spread it on a
 * box that has an accessible name (`role="region"` or `"group"` with an `aria-label`), as
 * `<pre {...SCROLL_FOCUS}>`. A scroll area is not an interactive widget, so the linters that check
 * `tabindex` on a literal element do not apply: the focus is there to scroll with the arrow keys.
 */
export const SCROLL_FOCUS = { tabindex: 0 } as const;

/** {@link SCROLL_FOCUS} while `on` (the box overflows), nothing otherwise: `<div {...scrollFocus(scrolls())}>`. */
export function scrollFocus(on: boolean): { tabindex?: 0 } {
  return on ? SCROLL_FOCUS : {};
}
