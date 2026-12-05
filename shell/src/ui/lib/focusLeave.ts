// F6 and Shift F6 out of a surface that takes every other key (the browser's page, a terminal):
// the focus moves to the next (or the previous) tabbable element of the document, so a keyboard
// is never trapped in it.

const TABBABLE = "a[href], button, input, select, textarea, [tabindex]:not([tabindex='-1']), [contenteditable='true']";

/** The tabbable elements of the document, in order, that are drawn and enabled and pass `isStop`. */
function tabbables(isStop: (el: HTMLElement) => boolean): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>(TABBABLE)].filter(
    (el) => !el.hasAttribute("disabled") && el.getClientRects().length > 0 && isStop(el),
  );
}

/** Moves the focus from `from` to the next tabbable element (the previous one with `back`); blurs `from` when there is none. */
export function leaveFocus(from: HTMLElement, back: boolean, isStop: (el: HTMLElement) => boolean = () => true): void {
  const list = tabbables(isStop);
  const at = list.indexOf(from);
  const next = at < 0 ? undefined : list[at + (back ? -1 : 1)];
  if (next) next.focus();
  else from.blur();
}
