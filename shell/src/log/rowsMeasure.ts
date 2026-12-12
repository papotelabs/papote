// Measures for a log's rows (wiki: Log widget, "Wrapping" and "Find and filter"): a wrapped row's
// estimated height from its cells over the columns its text has, the drawn rows' real heights,
// and where find's matches sit down the scroll bar (at most 1,000 marks).

import { thinned } from "../editor/find";
import { plainOf } from "./ansi";
import type { LogBuffer } from "./buffer";
import { cellWidth } from "./cells";
import type { LogFinder } from "./finder";
import { estimateHeight, type RowLayout } from "./layout";

export interface WrapEstimate {
  /** Line `n`'s estimated height wrapped. */
  estimate: (n: number) => number;
  /** Reads the columns the text has: the scroller's width less the gutter, over a character's width. */
  measureColumns: (scroller: HTMLElement, probe: HTMLElement) => void;
}

export function createWrapEstimate(buffer: () => LogBuffer, rowH: () => number): WrapEstimate {
  const cellsOf = new WeakMap<object, number>();
  let columns = 80;
  return {
    estimate(n) {
      const line = buffer().line(n);
      if (!line) return rowH();
      let cells = cellsOf.get(line);
      if (cells === undefined) {
        cells = cellWidth(plainOf(line.text));
        cellsOf.set(line, cells);
      }
      return estimateHeight(cells, columns, rowH());
    },
    measureColumns(scroller, probe) {
      const ch = probe.getBoundingClientRect().width / 10 || 7;
      const gutter = scroller.querySelector(".log-gut")?.getBoundingClientRect().width ?? ch * 8;
      columns = Math.max(10, Math.floor((scroller.clientWidth - gutter - ch * 3) / ch));
    },
  };
}

/** The wrapped rows drawn in `box`, measured into `layout`; answers whether a height changed. */
export function measureDrawnRows(layout: RowLayout, box: HTMLElement): boolean {
  let changed = false;
  for (const el of box.querySelectorAll<HTMLElement>(":scope > [data-line]")) {
    if (layout.measure(Number(el.dataset.line), el.offsetHeight)) changed = true;
  }
  return changed;
}

/** Find's marks: each match's place as a fraction of the rows' height (`placeOf` a line's top), the current one apart. */
export function findMarks(finder: LogFinder, placeOf: (line: number) => number, full: number): { marks: number[]; current: number | null } {
  if (finder.total === 0) return { marks: [], current: null };
  const step = Math.max(1, Math.ceil(finder.total / 1000));
  const places: number[] = [];
  for (let i = 0; i < finder.total; i += step) {
    const m = finder.at(i);
    if (m) places.push(placeOf(m.line) / full);
  }
  const cur = finder.current;
  return { marks: thinned(places), current: cur ? placeOf(cur.line) / full : null };
}
