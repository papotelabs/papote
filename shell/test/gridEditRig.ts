// A stand-in grid for the gesture tests (gridEdit.test.ts, gridEditKeys.test.ts): three columns of
// 100px and two rows of 50px, its box at the window's corner. jsdom has no layout, so the grid's
// computed style and its box are stood in for.

import { createRoot } from "solid-js";
import { afterEach, beforeEach, vi } from "vitest";
import { createGridEdit, type GridEdit, type GridEditOptions } from "../src/ui/lib/gridEdit";
import type { Spot } from "../src/ui/lib/gridGeometry";

export const env = { rows: "50px 50px" };
const rigs: Rig[] = [];

/** Registers the stand-ins before each test and ends every rig after it, so no listener leaks into the next test. */
export function useGridEnv(): void {
  beforeEach(() => {
    env.rows = "50px 50px";
    vi.stubGlobal("CSS", { escape: (s: string) => s });
    vi.stubGlobal("getComputedStyle", (el: Element) => ({
      gridTemplateColumns: "100px 100px 100px", gridTemplateRows: env.rows, columnGap: "normal", rowGap: "0px", direction: el.closest("[dir=rtl]") ? "rtl" : "ltr",
    }));
  });
  afterEach(() => {
    for (const r of rigs.splice(0)) r.dispose();
    vi.unstubAllGlobals();
    vi.useRealTimers();
    document.body.innerHTML = "";
  });
}

export interface Rig {
  edit: GridEdit;
  grid: HTMLElement;
  handle: HTMLButtonElement;
  moves: [string, number, number][];
  resizes: [string, number, number | "fit"][];
  dispose: () => void;
}

/** A grid with one cell, `a` ("Alpha"), whose handle (or grip) takes the gesture's events as a cell's would. */
export function rig(over: Partial<GridEditOptions> = {}, spot: Spot = { column: 2, row: 1, columns: 1, rows: 1 }, mode: "move" | "resize" = "move", dir = "ltr"): Rig {
  const grid = document.createElement("div");
  grid.setAttribute("dir", dir);
  grid.getBoundingClientRect = () => ({ left: 0, top: 0, right: 300, bottom: 100, width: 300, height: 100, x: 0, y: 0, toJSON: () => ({}) });
  const cell = document.createElement("div");
  cell.setAttribute("data-grid-key", "a");
  const handle = document.createElement("button");
  handle.setAttribute(mode === "move" ? "data-grid-handle" : "data-grid-grip", "");
  cell.append(handle);
  grid.append(cell);
  document.body.append(grid);
  const moves: Rig["moves"] = [];
  const resizes: Rig["resizes"] = [];
  const opts: GridEditOptions = {
    grid: () => grid, columns: () => 3, maxRows: () => 4, enabled: () => true, locale: () => "en",
    cell: (key) => (key === "a" ? { spot, label: "Alpha" } : null),
    onMove: (...a) => { moves.push(a); }, onResize: (...a) => { resizes.push(a); }, ...over,
  };
  let dispose: () => void = () => undefined;
  const edit = createRoot((d) => { dispose = d; return createGridEdit(opts); });
  const h = edit.handlers("a", mode);
  handle.addEventListener("pointerdown", (e) => { h.onPointerDown(e); });
  handle.addEventListener("keydown", (e) => { h.onKeyDown(e); });
  handle.addEventListener("blur", () => { h.onBlur(); });
  handle.addEventListener("touchmove", (e) => { h.onTouchMove(e); });
  const made: Rig = { edit, grid, handle, moves, resizes, dispose };
  rigs.push(made);
  return made;
}

export interface PointerInit { x?: number; y?: number; id?: number; button?: number; touch?: boolean }

export function pointer(type: string, { x = 0, y = 0, id = 1, button = 0, touch = false }: PointerInit = {}): Event {
  const e = new MouseEvent(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button });
  Object.defineProperties(e, { pointerId: { value: id }, pointerType: { value: touch ? "touch" : "mouse" } });
  return e;
}

export const down = (r: Rig, init: PointerInit): void => { r.handle.dispatchEvent(pointer("pointerdown", init)); };
export const over = (type: "pointermove" | "pointerup" | "pointercancel", init: PointerInit): void => { window.dispatchEvent(pointer(type, init)); };

export function key(el: Element, k: string, init: KeyboardEventInit = {}): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...init });
  el.dispatchEvent(e);
  return e;
}

/** A point in the middle of the cell at column `c`, row `r` (100px by 50px). */
export const at = (c: number, r: number): { x: number; y: number } => ({ x: c * 100 - 50, y: r * 50 - 25 });
