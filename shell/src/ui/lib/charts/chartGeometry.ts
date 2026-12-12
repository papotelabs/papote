// Where a chart's marks go (wiki: UI lib gaps › Charts): the plot's frame inside the box, the scales,
// the paths of lines and areas, the rectangles of bars and heat cells, the arcs of a donut, and which
// point, bar, slice or cell a pointer is over. Pure functions of a `ChartModel` and a width, so the
// drawing (Chart.tsx) only places what is made here.

import type { ChartModel } from "./chartModel";

/** The plot's place in the box: the margins around it hold the axes. */
export interface Frame {
  width: number;
  height: number;
  left: number;
  top: number;
  right: number;
  bottom: number;
  /** The plot's width and height. */
  pw: number;
  ph: number;
}

/** About how wide a character of an axis label is, in pixels (10 px text). */
const CHAR = 6;

/** A number for markup: finite, one decimal. */
export const n1 = (v: number): string => (Number.isFinite(v) ? String(Math.round(v * 10) / 10) : "0");

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/**
 * The frame of `m` in a box `width` wide. `tickLabel` writes a tick of the value axis, so the left margin
 * fits the widest. A sparkline and a donut have no margin to speak of.
 */
export function frameOf(m: ChartModel, width: number, tickLabel: (v: number) => string): Frame {
  const w = Math.max(1, width);
  const h = m.height;
  let left = 2;
  let right = 4;
  let top = m.kind === "sparkline" ? 3 : 6;
  let bottom = m.kind === "sparkline" ? 3 : 4;
  if (m.kind === "donut") {
    left = right = top = bottom = 0;
  } else if (m.kind === "heatmap") {
    left = m.rows.length > 0 ? Math.min(w / 3, 6 + CHAR * Math.max(...m.rows.map((r) => r.length))) : 0;
    bottom = m.categories.length > 0 ? 16 : 0;
    top = right = 0;
  } else if (m.kind === "bar" && !m.axis && m.horizontal) {
    // A meter: the bar fills its box.
    left = right = top = bottom = 0;
  } else if (m.axis && m.horizontal) {
    left = m.categories.length > 0 ? Math.min(w / 3, 8 + CHAR * Math.max(...m.categories.map((c) => c.length))) : 4;
    bottom = 18;
  } else if (m.axis) {
    left = Math.min(w / 3, 10 + CHAR * Math.max(...m.ticks.map((t) => tickLabel(t).length), 1));
    bottom = 18;
    right = 10;
  }
  const pw = Math.max(1, w - left - right);
  const ph = Math.max(1, h - top - bottom);
  return { width: w, height: h, left, top, right, bottom, pw, ph };
}

/** The y (or, for a horizontal bar, the x) of a value on the main axis. */
export function valuePos(m: ChartModel, f: Frame, v: number): number {
  const t = (clamp(v, m.min, m.max) - m.min) / (m.max - m.min);
  return m.horizontal ? f.left + t * f.pw : f.top + f.ph - t * f.ph;
}

/** The x of `v` on the x axis of a line or area. */
export function xPos(m: ChartModel, f: Frame, v: number): number {
  return f.left + ((clamp(v, m.from, m.to) - m.from) / (m.to - m.from)) * f.pw;
}

/** A pixel of the plot. */
export interface Point {
  x: number;
  y: number;
}

/** The marks of one series of a line or an area, `line` along its top and `area` closed to the one below. */
export interface SeriesPath {
  /** One stroke per run of samples: the line breaks at a missing one (`null`), never crossing it. */
  line: string;
  /** One closed shape per run of samples. */
  area: string;
  /** The top of the series at each point, as pixels; `null` where its sample is missing. */
  tops: (Point | null)[];
  /** The samples with a missing one on each side (or the only point): no line shows them, so a dot does. */
  dots: Point[];
}

/** The `[start, end)` index ranges of `tops` with no missing sample. */
function runsOf(tops: readonly (Point | null)[]): [number, number][] {
  const runs: [number, number][] = [];
  let start = -1;
  tops.forEach((p, i) => {
    if (p !== null && start < 0) start = i;
    if (p === null && start >= 0) { runs.push([start, i]); start = -1; }
  });
  if (start >= 0) runs.push([start, tops.length]);
  return runs;
}

const pathOf = (points: readonly Point[], first: "M" | "L"): string => points.map((p, i) => `${i === 0 ? first : "L"}${n1(p.x)} ${n1(p.y)}`).join("");

/**
 * The paths of every series of a line, area or sparkline; stacked, each rests on the one before.
 * A missing sample breaks its series' line and area there, and adds nothing to the stack above.
 */
export function seriesPaths(m: ChartModel, f: Frame): SeriesPath[] {
  const below = m.x.map(() => 0);
  return m.series.map((s) => {
    const base = [...below];
    const tops = m.x.map((at, i): Point | null => {
      const raw = s.values[i] ?? null;
      if (raw === null) return null;
      const top = m.stacked ? (base[i] ?? 0) + Math.max(0, raw) : raw;
      if (m.stacked) below[i] = top;
      return { x: xPos(m, f, at), y: valuePos(m, f, top) };
    });
    const bottoms = m.x.map((at, i): Point => ({ x: xPos(m, f, at), y: valuePos(m, f, m.stacked ? (base[i] ?? 0) : 0) }));
    const lines: string[] = [];
    const areas: string[] = [];
    const dots: Point[] = [];
    for (const [from, to] of runsOf(tops)) {
      const run = tops.slice(from, to).filter((p): p is Point => p !== null);
      if (run.length === 1 && run[0] !== undefined) dots.push(run[0]);
      const line = pathOf(run, "M");
      lines.push(line);
      areas.push(`${line}${pathOf(bottoms.slice(from, to).reverse(), "L")}Z`);
    }
    return { line: lines.join(""), area: areas.join(""), tops, dots };
  });
}

/** A bar: its place, the series and the category it belongs to. */
export interface BarRect {
  x: number;
  y: number;
  w: number;
  h: number;
  series: number;
  category: number;
}

/** The bars of a bar chart, side by side or stacked, upright or lying along the width. */
export function barRects(m: ChartModel, f: Frame): BarRect[] {
  const count = Math.max(1, m.points);
  const bands = m.horizontal ? f.ph / count : f.pw / count;
  const zero = valuePos(m, f, 0);
  const groups = m.stacked ? 1 : Math.max(1, m.series.length);
  const out: BarRect[] = [];
  for (let c = 0; c < m.points; c += 1) {
    const start = (m.horizontal ? f.top : f.left) + c * bands;
    const used = bands * (m.stacked || groups === 1 ? 0.7 : 0.8);
    const each = used / groups;
    let stack = 0;
    m.series.forEach((s, k) => {
      const v = s.values[c] ?? 0;
      const slot = start + (bands - used) / 2 + (m.stacked ? 0 : k * each);
      const from = m.stacked ? valuePos(m, f, stack) : zero;
      if (m.stacked) stack += Math.max(0, v);
      const to = valuePos(m, f, m.stacked ? stack : v);
      const lo = Math.min(from, to);
      const span = Math.abs(to - from);
      if (!(span > 0)) return;
      const gap = groups > 1 ? Math.min(1, each / 4) : 0;
      out.push(m.horizontal ? { x: lo, y: slot, w: span, h: Math.max(0, each - gap), series: k, category: c } : { x: slot, y: lo, w: Math.max(0, each - gap), h: span, series: k, category: c });
    });
  }
  return out;
}

/** A donut's slice as a closed path of two arcs, with the angles it covers. */
export interface Arc {
  path: string;
  series: number;
  from: number;
  to: number;
}

/** The donut's centre and radii in a box. */
export function donutBox(width: number, height: number): { cx: number; cy: number; outer: number; inner: number } {
  const outer = Math.max(4, Math.min(width, height) / 2 - 2);
  return { cx: width / 2, cy: height / 2, outer, inner: outer * 0.62 };
}

const TAU = Math.PI * 2;

/** The slices of a donut, from the top, clockwise; a slice of nothing is left out. */
export function donutArcs(m: ChartModel, width: number): Arc[] {
  const { cx, cy, outer, inner } = donutBox(width, m.height);
  const total = m.series.reduce((sum, s) => sum + Math.max(0, s.values[0] ?? 0), 0);
  if (!(total > 0)) return [];
  const point = (r: number, a: number) => `${n1(cx + r * Math.sin(a))} ${n1(cy - r * Math.cos(a))}`;
  const arcs: Arc[] = [];
  let at = 0;
  m.series.forEach((s, k) => {
    const v = Math.max(0, s.values[0] ?? 0);
    if (v <= 0) return;
    const from = at;
    // A whole circle is two half arcs in one path: a single arc from a point to itself draws nothing.
    const to = Math.min(at + (v / total) * TAU, TAU - 1e-4);
    at += (v / total) * TAU;
    const large = to - from > Math.PI ? 1 : 0;
    arcs.push({
      path: `M${point(outer, from)}A${n1(outer)} ${n1(outer)} 0 ${String(large)} 1 ${point(outer, to)}L${point(inner, to)}A${n1(inner)} ${n1(inner)} 0 ${String(large)} 0 ${point(inner, from)}Z`,
      series: k, from, to,
    });
  });
  return arcs;
}

/** A heatmap cell, its place, its position in the grid and its shade (0, or 1 to `levels`). */
export interface HeatCell {
  x: number;
  y: number;
  w: number;
  h: number;
  row: number;
  col: number;
  level: number;
}

function tickAnchor(i: number, count: number): Tick["anchor"] {
  if (i === 0) return "start";
  return i === count ? "end" : "middle";
}

/** The shade of `value` among `levels` steps up to `max`: 0 for nothing, else 1 to `levels`. */
export function levelOf(value: number, max: number, levels: number): number {
  if (!(value > 0) || !(max > 0)) return 0;
  return clamp(Math.ceil((value / max) * levels), 1, levels);
}

/** The cells of a heatmap in the plot, a pixel apart. */
export function heatCells(m: ChartModel, f: Frame): HeatCell[] {
  const cols = Math.max(0, ...m.grid.map((r) => r.length));
  if (cols === 0) return [];
  const cw = f.pw / cols;
  const ch = f.ph / m.grid.length;
  const out: HeatCell[] = [];
  m.grid.forEach((row, r) => {
    row.forEach((v, c) => {
      out.push({ x: f.left + c * cw, y: f.top + r * ch, w: Math.max(0, cw - 1), h: Math.max(0, ch - 1), row: r, col: c, level: levelOf(v, m.max, m.levels) });
    });
  });
  return out;
}

/**
 * The index a pointer at (`px`, `py`) in the box is over: the nearest point of a line or area, the
 * category of a bar, the slice of a donut, the cell (`row × columns + column`) of a heatmap; none
 * outside the plot.
 */
export function hitTest(m: ChartModel, f: Frame, px: number, py: number): number | null {
  if (m.kind === "donut") {
    const { cx, cy, outer, inner } = donutBox(f.width, f.height);
    const r = Math.hypot(px - cx, py - cy);
    if (r < inner || r > outer) return null;
    const angle = (Math.atan2(px - cx, -(py - cy)) + TAU) % TAU;
    const arc = donutArcs(m, f.width).find((a) => angle >= a.from && angle <= a.to + 1e-4);
    return arc ? arc.series : null;
  }
  if (px < f.left || px > f.left + f.pw || py < f.top || py > f.top + f.ph) return null;
  if (m.kind === "heatmap") {
    const cols = Math.max(0, ...m.grid.map((r) => r.length));
    if (cols === 0) return null;
    const c = Math.min(cols - 1, Math.floor(((px - f.left) / f.pw) * cols));
    const r = Math.min(m.grid.length - 1, Math.floor(((py - f.top) / f.ph) * m.grid.length));
    return m.grid[r]?.[c] === undefined ? null : r * cols + c;
  }
  if (m.points === 0) return null;
  if (m.kind === "bar") {
    const t = m.horizontal ? (py - f.top) / f.ph : (px - f.left) / f.pw;
    return Math.min(m.points - 1, Math.floor(t * m.points));
  }
  let best = 0;
  let distance = Infinity;
  m.x.forEach((at, i) => {
    const d = Math.abs(xPos(m, f, at) - px);
    if (d < distance) { distance = d; best = i; }
  });
  return best;
}

/** The pixel a tooltip for `index` points at: a point's x, a bar group's middle, a slice's or a cell's centre. */
export function anchorOf(m: ChartModel, f: Frame, index: number): { x: number; y: number } {
  if (m.kind === "donut") {
    const { cx, cy, outer, inner } = donutBox(f.width, f.height);
    const arc = donutArcs(m, f.width).find((a) => a.series === index);
    const mid = arc ? (arc.from + arc.to) / 2 : 0;
    const r = (outer + inner) / 2;
    return { x: cx + r * Math.sin(mid), y: cy - r * Math.cos(mid) };
  }
  if (m.kind === "heatmap") {
    const cols = Math.max(1, ...m.grid.map((r) => r.length));
    const c = index % cols;
    const r = Math.floor(index / cols);
    return { x: f.left + ((c + 0.5) / cols) * f.pw, y: f.top + ((r + 0.5) / Math.max(1, m.grid.length)) * f.ph };
  }
  if (m.kind === "bar") {
    const t = (index + 0.5) / Math.max(1, m.points);
    return m.horizontal ? { x: f.left + f.pw / 2, y: f.top + t * f.ph } : { x: f.left + t * f.pw, y: f.top };
  }
  return { x: xPos(m, f, m.x[index] ?? 0), y: f.top };
}

/** An x-axis tick: where and what. */
export interface Tick {
  at: number;
  label: string;
  anchor: "start" | "middle" | "end";
}

/** The ticks of the x axis (or, for a bar, its category labels, thinned to fit; a heatmap's column labels). */
export function xTicks(m: ChartModel, f: Frame, label: (at: number) => string): Tick[] {
  if (m.kind === "bar" && !m.horizontal) return bandTicks(m.categories, f.pw, f.left, m.points);
  if (m.kind === "heatmap") return bandTicks(m.categories, f.pw, f.left, Math.max(0, ...m.grid.map((r) => r.length)));
  if (m.kind === "bar") return [];
  const count = clamp(Math.floor(f.pw / 90), 1, 6);
  const out: Tick[] = [];
  for (let i = 0; i <= count; i += 1) {
    const v = m.from + ((m.to - m.from) * i) / count;
    out.push({ at: xPos(m, f, v), label: label(v), anchor: tickAnchor(i, count) });
  }
  return out;
}

/** Labels for `count` bands across `length` pixels from `start`, centred, one in every few when they would touch. */
function bandTicks(labels: readonly string[], length: number, start: number, count: number): Tick[] {
  if (count === 0 || labels.length === 0) return [];
  const longest = Math.max(1, ...labels.map((l) => l.length)) * CHAR + 8;
  const every = Math.max(1, Math.ceil(longest / Math.max(1, length / count)));
  const band = length / count;
  const out: Tick[] = [];
  for (let i = 0; i < count; i += every) {
    const text = labels[i];
    if (text === undefined || text === "") continue;
    out.push({ at: start + (i + 0.5) * band, label: text, anchor: "middle" });
  }
  return out;
}

/** The category labels of a horizontal bar chart or the row labels of a heatmap, down the left edge. */
export function yBandTicks(m: ChartModel, f: Frame): Tick[] {
  const labels = m.kind === "heatmap" ? m.rows : m.categories;
  const count = m.kind === "heatmap" ? m.grid.length : m.points;
  if (count === 0 || labels.length === 0) return [];
  const band = f.ph / count;
  const every = Math.max(1, Math.ceil(14 / Math.max(1, band)));
  const out: Tick[] = [];
  for (let i = 0; i < count; i += every) {
    const text = labels[i];
    if (text === undefined || text === "") continue;
    out.push({ at: f.top + (i + 0.5) * band, label: text, anchor: "end" });
  }
  return out;
}
