// The tab's chart primitive: SVG markup for a `ui-svg` node (wiki: Diagrams plugin › The widget:
// `ui-svg`), the one way a remote view draws a picture. Pure functions of numbers: no text is
// ever put in the markup (labels and figures are `ui-text` beside the chart, so they are
// translated and read by assistive software), and colours must be `#rgb`/`#rrggbb` from
// `palette.ts`, so nothing a backend sends reaches the markup as is.
//
// Put the markup in `el("ui-svg", { svg, label, zoom: false })`: the shell fits it to the column's
// width (never wider than drawn, keeping its proportions), so draw it at the largest size it
// will be shown, with `CHART_WIDTH`. Update it with `setProp(node, "svg", markup)`; keep the same
// width and height between updates of one node.

/** The width charts are drawn at: the shell scales them down to the column. */
export const CHART_WIDTH = 720;

export interface Series {
  /** `#rgb` or `#rrggbb`; anything else is drawn grey. */
  color: string;
  /** One value per time of `AreaChart.times`; a missing one counts 0. */
  values: readonly number[];
}

export interface AreaChart {
  width: number;
  height: number;
  /** The time of each value, any unit (Unix seconds), ascending. */
  times: readonly number[];
  /** The span of the x axis, in the unit of `times`: the range shown. */
  from: number;
  to: number;
  /** Drawn stacked, the first at the bottom; one series is a sparkline. */
  series: readonly Series[];
  /** The value at the top edge (see `niceMax`). */
  max: number;
  /** A dashed line at this value (an alert's threshold); left out when above `max`. */
  threshold?: number;
  /** A dot on the top of the stack at this time and value (the peak). */
  peak?: { time: number; value: number };
}

export interface Meter {
  width: number;
  height: number;
  /** The whole bar's value (the computer's memory, the drive's size). */
  total: number;
  /** Drawn from the start, one after another. */
  segments: readonly { value: number; color: string }[];
  /** A tick across the bar at this value (an alert's threshold). */
  threshold?: number;
}

const GREY = "#a39b8e";
const THRESHOLD = "#d39a22";
const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;

/** `color` when it is a hex colour, else grey: only colours reach the markup. */
export function safeColor(color: string): string {
  return HEX.test(color) ? color : GREY;
}

/** A number for the markup: finite, one decimal. */
function n(v: number): string {
  return Number.isFinite(v) ? String(Math.round(v * 10) / 10) : "0";
}

function open(width: number, height: number): string {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${n(width)} ${n(height)}" width="${n(width)}" height="${n(height)}">`;
}

/** A round top for a chart's scale: the first of 1, 2, 2.5, 5 × 10ⁿ at or above `value` (1 for 0 or less). */
export function niceMax(value: number): number {
  if (!(value > 0) || !Number.isFinite(value)) return 1;
  const step = 10 ** Math.floor(Math.log10(value));
  for (const m of [1, 2, 2.5, 5, 10]) if (m * step >= value) return m * step;
  return 10 * step;
}

/** Stacked areas over time, each with its top line; an empty chart when there are no times. */
export function areaChart(c: AreaChart): string {
  const pad = 3;
  const span = c.to - c.from || 1;
  const max = c.max > 0 ? c.max : 1;
  const x = (t: number) => ((Math.min(Math.max(t, c.from), c.to) - c.from) / span) * c.width;
  const y = (v: number) => c.height - pad - (Math.min(Math.max(v, 0), max) / max) * (c.height - 2 * pad);
  const parts: string[] = [open(c.width, c.height)];
  if (c.times.length > 0) {
    const below = c.times.map(() => 0);
    for (const s of c.series) {
      const color = safeColor(s.color);
      const top = c.times.map((_, i) => (below[i] ?? 0) + Math.max(0, s.values[i] ?? 0));
      const upper = c.times.map((t, i) => `${n(x(t))},${n(y(top[i] ?? 0))}`);
      const lower = c.times.map((t, i) => `${n(x(t))},${n(y(below[i] ?? 0))}`).reverse();
      parts.push(`<polygon fill="${color}" fill-opacity="0.16" stroke="none" points="${[...upper, ...lower].join(" ")}"/>`);
      parts.push(`<polyline fill="none" stroke="${color}" stroke-width="3" stroke-linejoin="round" stroke-linecap="round" points="${upper.join(" ")}"/>`);
      top.forEach((v, i) => { below[i] = v; });
    }
    if (c.peak) {
      const last = c.series.at(-1);
      parts.push(`<circle cx="${n(x(c.peak.time))}" cy="${n(y(c.peak.value))}" r="5" fill="${safeColor(last?.color ?? GREY)}"/>`);
    }
  }
  if (c.threshold !== undefined && c.threshold <= max) {
    const ty = n(y(c.threshold));
    parts.push(`<line x1="0" x2="${n(c.width)}" y1="${ty}" y2="${ty}" stroke="${THRESHOLD}" stroke-width="2" stroke-dasharray="8 6"/>`);
  }
  parts.push("</svg>");
  return parts.join("");
}

/** A bar of segments over a grey track, with an optional threshold tick. */
export function meter(m: Meter): string {
  const total = m.total > 0 ? m.total : 1;
  // No clip path: an id inside a `ui-svg` is an id of the whole page, shared by every chart.
  const parts: string[] = [open(m.width, m.height)];
  parts.push(`<rect x="0" y="0" width="${n(m.width)}" height="${n(m.height)}" fill="${GREY}" fill-opacity="0.25"/>`);
  let at = 0;
  for (const s of m.segments) {
    const w = (Math.max(0, s.value) / total) * m.width;
    const width = Math.min(w, m.width - at);
    if (width > 0) parts.push(`<rect x="${n(at)}" y="0" width="${n(width)}" height="${n(m.height)}" fill="${safeColor(s.color)}"/>`);
    at += Math.max(0, width);
  }
  if (m.threshold !== undefined && m.threshold <= total) {
    const tx = n((m.threshold / total) * m.width);
    parts.push(`<rect x="${tx}" y="0" width="3" height="${n(m.height)}" fill="${THRESHOLD}"/>`);
  }
  parts.push("</svg>");
  return parts.join("");
}
