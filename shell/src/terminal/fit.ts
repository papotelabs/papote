// Sizing a terminal to whole cells (wiki: Terminal widget, "Size"): the widget's own fit, not
// xterm's add-on, so a hidden or zero-sized box never produces a size. The cell is read from
// xterm's own drawing (its screen element is `cols × rows` cells), and a resize goes out once the
// size has held still for 50 ms.

import { TERMINAL_MIN_SIZE } from "@papote/plugin";

export interface Cells {
  cols: number;
  rows: number;
}

export interface Box {
  width: number;
  height: number;
}

/** The room xterm's vertical scroll bar takes (its default width), kept free when there is scrollback. */
export const SCROLLBAR_PX = 14;
/** How long a size must hold still before it is sent. */
export const RESIZE_SETTLE_MS = 50;

/**
 * The whole cells of `cell` that fit in `box` less the scroll bar, at least 20 × 5; null when the
 * box or the cell has no size (hidden, not laid out yet).
 */
export function fitCells(box: Box, cell: Box, scrollbar = SCROLLBAR_PX): Cells | null {
  if (!(box.width > 0 && box.height > 0 && cell.width > 0 && cell.height > 0)) return null;
  return {
    cols: Math.max(TERMINAL_MIN_SIZE.cols, Math.floor((box.width - scrollbar) / cell.width)),
    rows: Math.max(TERMINAL_MIN_SIZE.rows, Math.floor(box.height / cell.height)),
  };
}

/** One cell's size, from xterm's screen element drawn at `cells`; null before it is drawn. */
export function cellOf(screen: Element | null, cells: Cells): Box | null {
  if (!screen || cells.cols <= 0 || cells.rows <= 0) return null;
  const r = screen.getBoundingClientRect();
  if (r.width <= 0 || r.height <= 0) return null;
  return { width: r.width / cells.cols, height: r.height / cells.rows };
}

export interface SettleTimers {
  later: (fn: () => void, ms: number) => unknown;
  cancel: (handle: unknown) => void;
}

const browserTimers: SettleTimers = {
  later: (fn, ms) => setTimeout(fn, ms),
  cancel: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
};

/**
 * Hands `send` a size once it has held still `RESIZE_SETTLE_MS`, and only when it differs from
 * the last one sent: a drag of a splitter sends one resize, not one per frame.
 */
export function createResizeSettler(send: (cells: Cells) => void, timers: SettleTimers = browserTimers) {
  let sent: Cells | null = null;
  let pending: unknown = null;
  const cancel = () => {
    if (pending !== null) timers.cancel(pending);
    pending = null;
  };
  return {
    update(cells: Cells): void {
      cancel();
      pending = timers.later(() => {
        pending = null;
        if (sent && sent.cols === cells.cols && sent.rows === cells.rows) return;
        sent = { ...cells };
        send(cells);
      }, RESIZE_SETTLE_MS);
    },
    /** The size the core has, as far as this widget knows (an attach sends one itself). */
    known(cells: Cells): void { sent = { ...cells }; },
    dispose: cancel,
  };
}
