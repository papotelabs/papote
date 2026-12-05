// A Salt wireframe (salt.ts) drawn as SVG text: a grid per group, the columns lined up as Salt
// does, framed groups boxed, `{#` groups with lines between cells. Pure: text is measured by an
// estimate of its width (no DOM), so it is tested in Node and drawn the same everywhere. Every
// text is escaped; nothing of the source reaches the markup unescaped.

import { saltColumns, type SaltCell, type SaltGroup, type SaltWidget } from "./salt.ts";

export interface SaltTheme {
  font: string;
  surface: string;
  surface2: string;
  text: string;
  muted: string;
  border: string;
  accent: string;
  accentSoft: string;
}

const FONT_SIZE = 13;
const CHAR = FONT_SIZE * 0.58;
const ROW = 24;
const GAP = 6;
const PAD = 8;

/** An estimate of one character's width. */
function charWidth(ch: string): number {
  if (/[\u1100-\u115F\u2E80-\uFAFF\uFF00-\uFF60]/.test(ch)) return FONT_SIZE;
  if (/[il.,:;|'!]/.test(ch)) return CHAR * 0.5;
  return CHAR;
}

/** An estimate of `text`'s width at the wireframe's font size. */
export function textWidth(text: string): number {
  let w = 0;
  for (const ch of text) w += charWidth(ch);
  return Math.ceil(w);
}

export function escapeXml(text: string): string {
  return text.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] ?? c);
}

interface Box { w: number; h: number }

function widgetBox(w: SaltWidget): Box {
  switch (w.t) {
    case "text": return { w: textWidth(w.text), h: ROW };
    case "button": return { w: textWidth(w.text) + 24, h: ROW };
    case "field": return { w: Math.max(textWidth(w.text) + 16, 96), h: ROW };
    case "dropdown": return { w: Math.max(textWidth(w.text) + 34, 72), h: ROW };
    case "check": case "radio": return { w: 20 + textWidth(w.text), h: ROW };
    case "separator": return { w: 16, h: 10 };
    case "empty": return { w: 8, h: ROW };
  }
}

/** A row of one separator runs across the whole group. */
const spansRow = (row: SaltCell[]) => row.length === 1 && row[0]?.t === "separator";

interface Layout { box: Box; cols: number[]; rows: number[] }

const layouts = new WeakMap<SaltGroup, Layout>();

function cellBox(c: SaltCell): Box {
  return c.t === "group" ? measure(c).box : widgetBox(c);
}

function measure(g: SaltGroup): Layout {
  const known = layouts.get(g);
  if (known) return known;
  const n = saltColumns(g);
  const cols = new Array<number>(n).fill(0);
  const rows = g.rows.map((row) => {
    let h = 0;
    row.forEach((cell, i) => {
      const b = cellBox(cell);
      if (!spansRow(row)) cols[i] = Math.max(cols[i] ?? 0, b.w);
      h = Math.max(h, b.h);
    });
    return h;
  });
  const inner = PAD * (g.framed ? 2 : 0);
  const w = cols.reduce((a, b) => a + b, 0) + GAP * Math.max(0, n - 1) + inner;
  const h = rows.reduce((a, b) => a + b, 0) + GAP * Math.max(0, rows.length - 1) + inner;
  const layout = { box: { w: Math.max(w, 16), h: Math.max(h, 16) }, cols, rows };
  layouts.set(g, layout);
  return layout;
}

function drawWidget(w: SaltWidget, x: number, y: number, cw: number, rh: number, t: SaltTheme): string {
  const mid = y + rh / 2;
  const text = (s: string, tx: number, fill = t.text) => `<text x="${tx}" y="${mid}" dominant-baseline="central" fill="${fill}">${escapeXml(s)}</text>`;
  const b = widgetBox(w);
  const top = mid - b.h / 2;
  switch (w.t) {
    case "text": return text(w.text, x);
    case "button":
      return `<rect x="${x}" y="${top}" width="${b.w}" height="${b.h}" rx="4" fill="${t.accentSoft}" stroke="${t.accent}"/>` +
        `<text x="${x + b.w / 2}" y="${mid}" dominant-baseline="central" text-anchor="middle" fill="${t.text}">${escapeXml(w.text)}</text>`;
    case "field":
      return `<rect x="${x}" y="${top}" width="${cw}" height="${b.h}" rx="2" fill="${t.surface}" stroke="${t.border}"/>` + text(w.text, x + 8, t.muted);
    case "dropdown":
      return `<rect x="${x}" y="${top}" width="${cw}" height="${b.h}" rx="2" fill="${t.surface}" stroke="${t.border}"/>` + text(w.text, x + 8) +
        `<path d="M${x + cw - 16} ${mid - 2}l4 4 4-4" fill="none" stroke="${t.muted}" stroke-width="1.5"/>`;
    case "check":
      return `<rect x="${x}" y="${mid - 7}" width="14" height="14" rx="2" fill="${t.surface}" stroke="${t.border}"/>` +
        (w.checked ? `<path d="M${x + 3} ${mid}l3 3 5-6" fill="none" stroke="${t.accent}" stroke-width="2"/>` : "") + text(w.text, x + 20);
    case "radio":
      return `<circle cx="${x + 7}" cy="${mid}" r="7" fill="${t.surface}" stroke="${t.border}"/>` +
        (w.checked ? `<circle cx="${x + 7}" cy="${mid}" r="3.5" fill="${t.accent}"/>` : "") + text(w.text, x + 20);
    case "separator": return `<line x1="${x}" y1="${mid}" x2="${x + cw}" y2="${mid}" stroke="${t.border}"/>`;
    case "empty": return "";
  }
}

function drawGroup(g: SaltGroup, x: number, y: number, t: SaltTheme): string {
  const { box, cols, rows } = measure(g);
  const inner = g.framed ? PAD : 0;
  let out = g.framed ? `<rect x="${x + 0.5}" y="${y + 0.5}" width="${box.w - 1}" height="${box.h - 1}" rx="4" fill="${t.surface2}" stroke="${t.border}"/>` : "";
  const width = box.w - 2 * inner;
  let cy = y + inner;
  g.rows.forEach((row, r) => {
    const rh = rows[r] ?? ROW;
    let cx = x + inner;
    if (spansRow(row)) {
      out += drawWidget({ t: "separator" }, cx, cy, width, rh, t);
    } else {
      row.forEach((cell, i) => {
        const cw = cols[i] ?? 0;
        out += cell.t === "group" ? drawGroup(cell, cx, cy, t) : drawWidget(cell, cx, cy, cw, rh, t);
        if (g.lines && i < row.length - 1) out += `<line x1="${cx + cw + GAP / 2}" y1="${cy}" x2="${cx + cw + GAP / 2}" y2="${cy + rh}" stroke="${t.border}"/>`;
        cx += cw + GAP;
      });
    }
    cy += rh;
    if (g.lines && r < g.rows.length - 1) out += `<line x1="${x + inner}" y1="${cy + GAP / 2}" x2="${x + box.w - inner}" y2="${cy + GAP / 2}" stroke="${t.border}"/>`;
    cy += GAP;
  });
  return out;
}

/** The wireframe as SVG text, in the theme's colours and font. */
export function saltSvg(root: SaltGroup, theme: SaltTheme): string {
  const { box } = measure(root);
  const w = box.w + 2;
  const h = box.h + 2;
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" role="img" aria-label="Wireframe" ` +
    `font-family="${escapeXml(theme.font)}" font-size="${FONT_SIZE}">${drawGroup(root, 1, 1, theme)}</svg>`;
}
