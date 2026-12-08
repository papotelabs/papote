// F6 and Shift F6 out of a surface that takes every other key (the browser's page, a terminal):
// the focus moves to the next (or the previous) tabbable element of the document, so a keyboard
// is never trapped in it.

const TABBABLE = "a[href], button, input, select, textarea, [tabindex], [contenteditable='true']";

/** Whether Tab could land on `el`: in the tab order, enabled, not inert, and drawn and visible. */
function isTabStop(el: HTMLElement): boolean {
  // A roving item (`tabindex="-1"`) is reached with the arrows, not with Tab.
  if (el.tabIndex < 0 || el.hasAttribute("disabled")) return false;
  // Inside an `inert` part (the fitting probes of Toolbar and Breadcrumb) nothing takes focus.
  if (el.closest("[inert]") !== null) return false;
  // `visibility: hidden` keeps its boxes, so the client rects alone do not tell it.
  if (typeof el.checkVisibility === "function") return el.checkVisibility({ visibilityProperty: true });
  return el.getClientRects().length > 0;
}

/** The tabbable elements of the document, in order, that are drawn and enabled and pass `isStop`. */
function tabbables(isStop: (el: HTMLElement) => boolean): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>(TABBABLE)].filter((el) => isTabStop(el) && isStop(el));
}

/** Moves the focus from `from` to the next tabbable element (the previous one with `back`); blurs `from` when there is none. */
export function leaveFocus(from: HTMLElement, back: boolean, isStop: (el: HTMLElement) => boolean = () => true): void {
  const list = tabbables(isStop);
  // `from` itself may be no tab stop (a terminal's hidden text area): it is found among all of them.
  const all = [...document.querySelectorAll<HTMLElement>(TABBABLE)];
  const at = all.indexOf(from);
  const step = back ? -1 : 1;
  const next = at < 0 ? undefined : nearest(all, at, step, new Set(list));
  if (next) next.focus();
  else from.blur();
}

/** The first of `stops` from `all[at]` going `step`, `all[at]` left out. */
function nearest(all: readonly HTMLElement[], at: number, step: number, stops: ReadonlySet<HTMLElement>): HTMLElement | undefined {
  for (let i = at + step; i >= 0 && i < all.length; i += step) {
    const el = all[i];
    if (el && stops.has(el)) return el;
  }
  return undefined;
}
