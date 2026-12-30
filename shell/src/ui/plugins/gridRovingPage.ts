// A `page` a roving grid sent (gridRoving.ts), waited on by view until the view answers it: a redraw
// whose grid names a `rovingKey` other than the one the key was pressed on. Kept by view, not by
// grid, since the answer may be a new grid (Calendar redraws its whole body). The person moving the
// focus ends the wait; a focus a redraw moves (`focusForRedraw`) does not.

interface Page {
  /** The `rovingKey` the answer moves away from. */
  from: string;
  /** Pages sent and not answered yet: a held key sends several before the first answer. */
  left: number;
  /** Stops watching the person's focus. */
  end: () => void;
}

const pages = new WeakMap<object, Page>();

/** True while a redraw moves the focus: no `focusin` then is the person's. */
let redrawing = false;

/** Focuses `button` for a redraw, not as a move of the person's, so a page waited on still waits. */
export function focusForRedraw(button: HTMLElement): void {
  redrawing = true;
  try {
    button.focus();
  } finally {
    redrawing = false;
  }
}

function endPage(view: object): void {
  const page = pages.get(view);
  if (!page) return;
  pages.delete(view);
  page.end();
}

/** The view was sent a `page` from a grid whose `rovingKey` is `from`: its answer is waited on. */
export function waitForPage(view: object, from: string): void {
  const page = pages.get(view);
  if (page) {
    page.left += 1;
    return;
  }
  const moved = () => { if (!redrawing) endPage(view); };
  document.addEventListener("focusin", moved, true);
  pages.set(view, { from, left: 1, end: () => { document.removeEventListener("focusin", moved, true); } });
}

/** A grid of the view is drawn naming `key`: whether that answers a page waited on, then taken as answered. */
export function pageAnswered(view: object, key: string): boolean {
  const page = pages.get(view);
  if (!page || key === "" || key === page.from) return false;
  page.from = key;
  page.left -= 1;
  if (page.left <= 0) endPage(view);
  return true;
}
