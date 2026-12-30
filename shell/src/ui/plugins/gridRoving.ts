// A `ui-grid` whose buttons are one tab stop (`roving`): the buttons drawn for the `ui-button` and
// `ui-icon-button` nodes in its cells. One has tabindex 0, the others -1: the one last focused in
// the grid, else the first of the cell `rovingKey` names, else the grid's first. The arrows, Home
// and End move focus among them (ui/lib/roving.ts's gridMoveIndex). It reads the DOM, so it holds
// whatever a cell is made of, and follows a view that redraws its cells.
//
// A view that redraws the grid on a press removes the focused button: a keyed cell that goes with
// focus in it leaves a note, and the cell of the same key drawn by the same message takes it.
//
// Page Up and Page Down (Shift too) on a button send the view `page` with the cell's key, when it
// listens. Its answer, a redraw with a new `rovingKey` (maybe after a read), gets the focus on the
// cell that key names, not on the same key (the next month still shows the 28th of this one). A
// redraw that keeps `rovingKey` first is not the answer; a focus the person moves ends the wait.

import { gridMoveIndex } from "../lib/roving";
import { focusForRedraw, pageAnswered, waitForPage } from "./gridRovingPage";

const BUTTONS = "button[data-node]:is(.ui-button, .ui-icon-button)";
/** A menu or a dialog drawn inside a cell moves focus its own way. */
const OVERLAYS = '[role="menu"], [role="listbox"], [role="dialog"]';

/**
 * Whether `button`, inside `scope` (a grid or one of its cells, attached or not), is the grid's: no
 * grid or overlay inside `scope` holds it.
 */
function owns(scope: Element, button: Element): boolean {
  const inner = button.closest(`.ui-grid, ${OVERLAYS}`);
  return inner === null || inner === scope || !scope.contains(inner);
}

/** A cell's buttons focus can move to, in reading order. */
function cellButtons(cell: Element): HTMLButtonElement[] {
  return [...cell.querySelectorAll<HTMLButtonElement>(BUTTONS)].filter((b) => !b.disabled && owns(cell, b));
}

/** The grid's buttons in reading order, the disabled ones too. */
function allButtons(grid: HTMLElement): HTMLButtonElement[] {
  return [...grid.querySelectorAll<HTMLButtonElement>(BUTTONS)].filter((b) => owns(grid, b));
}

/** The buttons focus can move to. */
export function rovingButtons(grid: HTMLElement): HTMLButtonElement[] {
  return allButtons(grid).filter((b) => !b.disabled);
}

/** The grid's cells, in the order drawn. */
function cellsOf(grid: HTMLElement): Element[] {
  return [...grid.children].filter((c) => c.classList.contains("ui-grid-cell"));
}

/** The button that is the tab stop: `last` while it is there, else the first of the cell `key`, else the first. */
export function rovingStop(grid: HTMLElement, last: HTMLButtonElement | null, key: string): HTMLButtonElement | null {
  const list = rovingButtons(grid);
  if (last && list.includes(last)) return last;
  const cell = key === "" ? undefined : cellsOf(grid).find((c) => c.getAttribute("data-grid-key") === key);
  return (cell && list.find((b) => cell.contains(b))) ?? list[0] ?? null;
}

export interface GridRovingOptions {
  /** The view (its runtime) the grid is drawn for: a focus its redraw loses comes back to its grids. */
  view: object;
  /** The columns as drawn: 1 in the one-column layout. */
  columns: () => number;
  /** The key of the cell that holds the stop until a button is focused; "" for none. */
  key: () => string;
  /** Page Up or Down on a button of the cell `key`: sends `page` if the view listens, and answers whether it did. */
  page?: (p: GridPage) => boolean;
}

/** The `page` event's payload: the focused button's cell, back (-1) or on (1), and whether Shift was held. */
export interface GridPage {
  key: string;
  step: -1 | 1;
  shift: boolean;
}

export interface GridRoving {
  /** `rovingKey` changed: the stop is its cell's again, unless focus is in the grid. */
  rekey: () => void;
  /** Ends it: every button is a tab stop again. */
  stop: () => void;
}

/** Makes `grid`'s buttons one tab stop and gives it the keys, until `stop`. */
export function watchGridRoving(grid: HTMLElement, opts: GridRovingOptions): GridRoving {
  /** The grid's button that has the focus, if one has. */
  const focusedButton = (): HTMLButtonElement | null => {
    const active = document.activeElement;
    return active instanceof HTMLButtonElement && rovingButtons(grid).includes(active) ? active : null;
  };
  // A button focused when `roving` comes on stays the tab stop.
  let last = focusedButton();
  const sync = () => {
    const stop = rovingStop(grid, last, opts.key());
    for (const b of allButtons(grid)) {
      const want = b === stop ? 0 : -1;
      if (b.tabIndex !== want || !b.hasAttribute("tabindex")) b.tabIndex = want;
    }
  };
  const onFocusIn = (e: FocusEvent) => {
    if (!(e.target instanceof HTMLButtonElement) || !rovingButtons(grid).includes(e.target)) return;
    last = e.target;
    sync();
  };
  /** Page Up or Down on a button of a keyed cell: `page`, when the view listens; its answer is waited on. */
  const onPage = (e: KeyboardEvent) => {
    if (e.defaultPrevented || e.altKey || e.metaKey || e.ctrlKey || !opts.page) return;
    const target = e.target;
    if (!(target instanceof HTMLButtonElement) || !rovingButtons(grid).includes(target)) return;
    const key = cellsOf(grid).find((c) => c.contains(target))?.getAttribute("data-grid-key") ?? "";
    if (key === "") return;
    const from = opts.key();
    if (!opts.page({ key, step: e.key === "PageUp" ? -1 : 1, shift: e.shiftKey })) return;
    e.preventDefault();
    waitForPage(opts.view, from);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "PageUp" || e.key === "PageDown") { onPage(e); return; }
    if (e.defaultPrevented || e.altKey || e.metaKey || e.shiftKey) return;
    if (e.ctrlKey && e.key !== "Home" && e.key !== "End") return;
    const list = rovingButtons(grid);
    const from = list.indexOf(e.target as HTMLButtonElement);
    if (from < 0) return;
    const cells = cellsOf(grid);
    const at = list.map((b) => cells.findIndex((c) => c.contains(b)));
    const to = gridMoveIndex(at, from, e.key, opts.columns(), e.ctrlKey, getComputedStyle(grid).direction === "rtl");
    if (to === null) return;
    e.preventDefault();
    list[to]?.focus();
  };
  /** Drawn naming a new `rovingKey` while a page is waited on: the answer, its cell takes the focus. */
  const land = () => {
    if (!grid.isConnected || !pageAnswered(opts.view, opts.key())) return;
    const to = rovingStop(grid, null, opts.key());
    if (!to) return;
    focusForRedraw(to);
    last = to;
    sync();
  };
  // Buttons come and go, and are disabled, and cells change keys, as the view redraws.
  const observer = new MutationObserver(sync);
  observer.observe(grid, { childList: true, subtree: true, attributes: true, attributeFilter: ["disabled", "data-grid-key"] });
  grid.addEventListener("focusin", onFocusIn);
  grid.addEventListener("keydown", onKeyDown);
  sync();
  // A focus a redraw lost and no cell of its key took comes to the stop (`noteFocusLeaving`).
  const refocus = (): boolean => {
    const to = grid.isConnected ? rovingStop(grid, last, opts.key()) : null;
    if (to) focusForRedraw(to);
    return to !== null;
  };
  const mine = grids.get(opts.view) ?? new Map<HTMLElement, () => boolean>();
  grids.set(opts.view, mine);
  mine.set(grid, refocus);
  land();
  return {
    rekey: () => {
      last = focusedButton();
      sync();
      land();
    },
    stop: () => {
      if (mine.get(grid) === refocus) mine.delete(grid);
      observer.disconnect();
      grid.removeEventListener("focusin", onFocusIn);
      grid.removeEventListener("keydown", onKeyDown);
      for (const b of allButtons(grid)) b.removeAttribute("tabindex");
    },
  };
}

/** By view (its runtime): its roving grids' `refocus`, by grid, the latest drawn last. */
const grids = new WeakMap<object, Map<HTMLElement, () => boolean>>();

/** Focus was on the `rank`th enabled button of the cell `key` when a redraw removed it. */
interface Left { key: string; rank: number }

/** By view (its runtime): the note of the cell that went, until the message that removed it is drawn. */
const left = new WeakMap<object, Left>();

/** Whether the focus is nowhere: on the page's body, or on an element no longer drawn. */
function focusLost(): boolean {
  const active = document.activeElement;
  return active === null || active === document.body || !active.isConnected;
}

/**
 * A cell of the roving `grid` goes: notes the focus one of its own buttons holds, for the cell of
 * the same key that replaces it. Once the message is drawn, a focus no cell took (the key is gone: a
 * month changed; a cell with no key) goes to `grid`'s stop while it is drawn, else to the stop of the
 * view's latest roving grid still drawn, rather than to the page's body.
 */
export function noteFocusLeaving(view: object, grid: HTMLElement, cell: HTMLElement, key: string): void {
  const active = document.activeElement;
  if (!(active instanceof HTMLButtonElement) || !cell.contains(active) || !owns(cell, active)) return;
  const note: Left = { key, rank: Math.max(0, cellButtons(cell).indexOf(active)) };
  left.set(view, note);
  // A message is drawn at once: what no cell took by then is dropped.
  queueMicrotask(() => {
    if (left.get(view) !== note) return;
    left.delete(view);
    if (!focusLost()) return;
    const mine = grids.get(view);
    if (!mine) return;
    for (const refocus of [mine.get(grid), ...[...mine.values()].reverse()]) if (refocus?.()) return;
  });
}

/** A keyed cell of a roving grid is drawn: takes the focus the cell of its key lost, if nothing else has it. */
export function takeFocusLeft(view: object, cell: HTMLElement, key: string): void {
  const note = left.get(view);
  if (key === "" || note?.key !== key) return;
  if (!focusLost()) { left.delete(view); return; }
  const buttons = cellButtons(cell);
  const to = buttons[note.rank] ?? buttons[0];
  if (!to) return;
  left.delete(view);
  focusForRedraw(to);
}
