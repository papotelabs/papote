// An editable grid's gestures (wiki: Dashboard plugin, "Dragging: a shell widget"): a cell is
// moved by its handle and resized by its grip, with the pointer or the keyboard. The shell owns
// the hit-testing and draws an outline only; nothing else moves while the gesture lasts, and the
// owner hears once, at the drop (`onMove`, `onResize`), never for a cancel or a drop that changes
// nothing or does not fit. Pointer events rather than HTML drag and drop: the desktop app's
// webview takes native drags for files. A finger starts a drag by holding still, so a swipe scrolls.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { cellAt, changed, fits, grabOf, movedTo, resizedTo, stepMove, stepResize, tracksOf, type GridMetrics, type Spot } from "./gridGeometry";
import { gridSay, spotWords } from "./gridEditText";
import { focusTarget, watchFocusBack } from "./gridFocus";

/** Pixels a mouse or pen travels before a press becomes a drag (a click stays a click). */
const DRAG_START_PX = 4;
/** How long a finger holds still to pick a cell up, and how far it may wander meanwhile. */
export const HOLD_MS = 450;
const HOLD_SLOP_PX = 8;

export type GestureMode = "move" | "resize";

/** A gesture under way: which cell, how, where it started and where it would go now. */
export interface Gesture {
  key: string;
  mode: GestureMode;
  via: "pointer" | "key";
  origin: Spot;
  spot: Spot;
  fits: boolean;
}

export interface GridEditOptions {
  grid: () => HTMLElement | undefined;
  columns: () => number;
  maxRows: () => number;
  /** Editable now: the mode on, and the grid not in its one-column layout. */
  enabled: () => boolean;
  /** A keyed cell's place and name; null when it has none to move. */
  cell: (key: string) => { spot: Spot; label: string } | null;
  locale: () => string;
  onMove: (key: string, column: number, row: number) => void;
  onResize: (key: string, columns: number, rows: number | "fit") => void;
}

/** What the handle and the grip of one cell listen to. */
export interface GestureHandlers {
  onPointerDown: (e: PointerEvent) => void;
  onKeyDown: (e: KeyboardEvent) => void;
  onBlur: () => void;
  /** For a finger that holds: keeps the page from scrolling once the drag started. */
  onTouchMove: (e: TouchEvent) => void;
}

export interface GridEdit {
  gesture: Accessor<Gesture | null>;
  /** The live region's text: each step and the result. */
  live: Accessor<string>;
  handlers: (key: string, mode: GestureMode) => GestureHandlers;
}

function measure(grid: HTMLElement): GridMetrics {
  const cs = getComputedStyle(grid);
  const rows = tracksOf(cs.gridTemplateRows);
  const gap = (v: string) => { const n = Number.parseFloat(v); return Number.isFinite(n) ? n : 0; };
  return { columns: tracksOf(cs.gridTemplateColumns), rows, columnGap: gap(cs.columnGap), rowGap: gap(cs.rowGap), rowUnit: rows.length > 0 ? Math.min(...rows) : 96 };
}

/** A point of the window from the grid's start corner (its right edge in a right-to-left page). */
function fromStart(grid: HTMLElement, x: number, y: number): { x: number; y: number } {
  const r = grid.getBoundingClientRect();
  const rtl = getComputedStyle(grid).direction === "rtl";
  return { x: rtl ? r.right - x : x - r.left, y: y - r.top };
}

export function createGridEdit(opts: GridEditOptions): GridEdit {
  const [gesture, setGesture] = createSignal<Gesture | null>(null);
  const [live, setLive] = createSignal("");
  /** Ends the pointer gesture's listeners and timers. */
  let release: (() => void) | null = null;
  /** Ends the watch that gives focus back after a keyboard drop (gridFocus.ts). */
  let focusWatch: (() => void) | null = null;

  const labelOf = (key: string) => opts.cell(key)?.label ?? key;
  const words = (g: Gesture) => spotWords(labelOf(g.key), g.spot, opts.locale());

  const show = (g: Gesture, spot: Spot) => {
    const next = { ...g, spot, fits: fits(spot, opts.columns(), opts.maxRows()) };
    setGesture(next);
    const w = words(next);
    if (next.mode === "move") setLive(gridSay(next.fits ? "moveAt" : "moveRefused", w));
    else setLive(gridSay(next.fits ? "resizeAt" : "resizeRefused", w));
  };

  const start = (key: string, mode: GestureMode, via: Gesture["via"]): Gesture | null => {
    const c = opts.cell(key);
    if (!c || !opts.enabled()) return null;
    const g: Gesture = { key, mode, via, origin: c.spot, spot: c.spot, fits: true };
    setGesture(g);
    setLive(gridSay(mode === "move" ? "movePicked" : "resizePicked", words(g)));
    return g;
  };

  const end = (drop: boolean) => {
    release?.();
    release = null;
    const g = gesture();
    setGesture(null);
    if (!g) return;
    const w = spotWords(labelOf(g.key), drop && g.fits ? g.spot : g.origin, opts.locale());
    if (!drop || !g.fits || !changed(g.origin, g.spot)) {
      setLive(gridSay(g.mode === "move" ? "moveCancelled" : "resizeCancelled", w));
      return;
    }
    setLive(gridSay(g.mode === "move" ? "moveDropped" : "resizeDropped", w));
    // The keyboard's focus stays on the grip or handle while the view redraws the cell.
    const grid = opts.grid();
    if (g.via === "key" && grid) {
      focusWatch?.();
      focusWatch = watchFocusBack(grid, () => focusTarget(grid, g.key, g.mode));
    }
    if (g.mode === "move") opts.onMove(g.key, g.spot.column, g.spot.row);
    else opts.onResize(g.key, g.spot.columns, g.spot.fit ? "fit" : g.spot.rows);
  };

  onCleanup(() => {
    release?.();
    focusWatch?.();
  });

  const pointerDown = (key: string, mode: GestureMode, e: PointerEvent) => {
    if (!opts.enabled() || e.button !== 0 || gesture() || release) return;
    const grid = opts.grid();
    const target = e.currentTarget instanceof HTMLElement ? e.currentTarget : null;
    if (!grid || !target) return;
    const press = { x: e.clientX, y: e.clientY, id: e.pointerId };
    const touch = e.pointerType === "touch";
    let metrics: GridMetrics | null = null;
    let grab = { column: 0, row: 0 };
    let holdTimer: ReturnType<typeof setTimeout> | undefined;

    const begin = (x: number, y: number) => {
      const g = start(key, mode, "pointer");
      if (!g) return;
      metrics = measure(grid);
      const p = fromStart(grid, x, y);
      grab = grabOf(g.origin, cellAt(metrics, p.x, p.y));
      try { target.setPointerCapture(press.id); } catch { /* the pointer is gone: the up ends it */ }
    };
    const track = (x: number, y: number) => {
      const g = gesture();
      if (!g || !metrics) return;
      const p = fromStart(grid, x, y);
      const at = cellAt(metrics, p.x, p.y);
      const spot = g.mode === "move" ? movedTo(g.origin, at, grab) : resizedTo(g.origin, at);
      if (changed(g.spot, spot)) show(g, spot);
    };
    const onMove = (ev: PointerEvent) => {
      if (ev.pointerId !== press.id) return;
      const far = Math.hypot(ev.clientX - press.x, ev.clientY - press.y);
      if (!gesture()) {
        if (touch) {
          if (far > HOLD_SLOP_PX) end(false);
          return;
        }
        if (far < DRAG_START_PX) return;
        begin(press.x, press.y);
      }
      track(ev.clientX, ev.clientY);
    };
    const onUp = (ev: PointerEvent) => { if (ev.pointerId === press.id) end(true); };
    const onCancel = (ev: PointerEvent) => { if (ev.pointerId === press.id) end(false); };
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape" || !gesture()) return;
      ev.preventDefault();
      ev.stopPropagation();
      end(false);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    window.addEventListener("keydown", onKey, true);
    if (touch) holdTimer = setTimeout(() => { begin(press.x, press.y); }, HOLD_MS);
    // eslint-disable-next-line solid/reactivity -- the gesture's own teardown, run from its listeners, as an onClick is
    release = () => {
      clearTimeout(holdTimer);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
      window.removeEventListener("keydown", onKey, true);
      try { target.releasePointerCapture(press.id); } catch { /* not captured */ }
    };
  };

  const keyDown = (key: string, mode: GestureMode, e: KeyboardEvent) => {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    const g = gesture();
    const pick = e.key === " " || e.key === "Enter";
    const take = () => { e.preventDefault(); e.stopPropagation(); };
    if (!g) {
      if (pick && start(key, mode, "key")) take();
      return;
    }
    if (g.key !== key || g.mode !== mode || g.via !== "key") return;
    if (pick) { take(); end(true); return; }
    if (e.key === "Escape") { take(); end(false); return; }
    const rtl = e.currentTarget instanceof HTMLElement && getComputedStyle(e.currentTarget).direction === "rtl";
    const step = arrowStep(e.key, rtl);
    if (!step) return;
    take();
    const spot = g.mode === "move"
      ? stepMove(g.spot, step.x, step.y, opts.columns())
      : stepResize(g.spot, step.x, step.y, opts.columns(), opts.maxRows(), g.origin);
    show(g, spot);
  };

  return {
    gesture,
    live,
    handlers: (key, mode) => ({
      onPointerDown: (e) => { pointerDown(key, mode, e); },
      onKeyDown: (e) => { keyDown(key, mode, e); },
      onBlur: () => {
        const g = gesture();
        if (g?.via === "key" && g.key === key && g.mode === mode) end(false);
      },
      onTouchMove: (e) => { if (gesture()?.via === "pointer") e.preventDefault(); },
    }),
  };
}

/** An arrow key as a step of one cell; ← and → swap in a right-to-left page. */
function arrowStep(key: string, rtl: boolean): { x: number; y: number } | null {
  const ahead = rtl ? -1 : 1;
  switch (key) {
    case "ArrowLeft": return { x: -ahead, y: 0 };
    case "ArrowRight": return { x: ahead, y: 0 };
    case "ArrowUp": return { x: 0, y: -1 };
    case "ArrowDown": return { x: 0, y: 1 };
    default: return null;
  }
}
