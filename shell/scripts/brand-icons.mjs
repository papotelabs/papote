// Writes Papote's icons from the tangram data module (src/ui/brand/tangramFigures.ts):
//   - public/favicon.svg: the mark of the logo mockup (.papote/design/papote-logo, card 3c), plum
//     pair, cream instead of plum on a dark browser theme;
//   - ../crates/papote-app/icons/icon.png (256 px) and icon.ico (ten sizes, 16 to 256 px): the app icon,
//     the favicon's dark-theme colouring (cream pair, tangerine pieces) filling a dark tile, with
//     gaps of the tile's colour that stay visible down to 16 px;
//   - public/icons/: the web app's icons (192, 512, a maskable 512 and Apple's 180 touch icon).
// No dependency: a small supersampling rasterizer for polygons and a rounded rectangle, and PNG
// and ICO written by hand (node:zlib deflates). Run from shell/: pnpm icons
// (node --experimental-strip-types scripts/brand-icons.mjs).

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";
import { LOGO_SQUARE, PIECES, SHAPES, COLOURINGS } from "../src/ui/brand/tangramFigures.ts";
/** @typedef {import("../src/ui/brand/tangramFigures.ts").PieceId} PieceId */

const here = dirname(fileURLToPath(import.meta.url));
/** @typedef {readonly [number, number, number]} Rgb */
/** @typedef {readonly (readonly [number, number])[]} Points */
/** @type {Rgb} */
const DARK = [0x21, 0x1f, 0x1c];
/** @type {Rgb} */
const CREAM = [0xff, 0xf8, 0xf1];
/** @type {Rgb} */
const TANGERINE = [0xff, 0x70, 0x43];

/** @param {PieceId} id */
const inked = (id) => COLOURINGS.plumPair.has(id);
/** @param {number} n */
const round = (n) => Math.round(n * 10_000) / 10_000;

/** Each piece as a polygon in the 8×8 square's units, with whether it wears the ink. */
const pieces = PIECES.map((piece, i) => {
  const [tx, ty, deg] = LOGO_SQUARE[i] ?? [0, 0, 0];
  const r = (deg * Math.PI) / 180;
  const c = Math.cos(r);
  const s = Math.sin(r);
  return {
    id: piece.id,
    ink: inked(piece.id),
    /** @type {Points} */
    points: SHAPES[piece.shape].map(([x, y]) => /** @type {const} */ ([tx + x * c - y * s, ty + x * s + y * c])),
    shape: piece.shape,
    place: [tx, ty, deg],
  };
});

// ---------- favicon.svg ----------

function faviconSvg() {
  const polys = pieces
    .map((p) => `<polygon class="${p.ink ? "i" : "a"}" points="${p.points.map(([x, y]) => `${round(x)},${round(y)}`).join(" ")}"/>`)
    .join("");
  return [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8">`,
    `<style>.i{fill:#2a2238}.a{fill:#ff7043}@media (prefers-color-scheme:dark){.i{fill:#fff8f1}}</style>`,
    polys,
    `</svg>`,
    ``,
  ].join("\n");
}

// ---------- rasterizer ----------

/** @param {Points} pts @param {number} x @param {number} y */
function insidePolygon(pts, x, y) {
  let inside = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, yi] = pts[i] ?? [0, 0];
    const [xj, yj] = pts[j] ?? [0, 0];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/** @param {number} v */
const onSquareSide = (v) => Math.abs(v) < 1e-3 || Math.abs(v - 8) < 1e-3;

/**
 * The edges between pieces, as segments in square units: every piece edge but those on the 8×8
 * square's outline, whose dark band is the tile's margin, drawn by the clip in renderTile.
 * @type {(readonly [number, number, number, number])[]}
 */
const innerEdges = pieces.flatMap((p) =>
  p.points.flatMap(([ax, ay], i) => {
    const [bx, by] = p.points[(i + 1) % p.points.length] ?? [ax, ay];
    const onOutline = (onSquareSide(ax) && onSquareSide(bx) && Math.abs(ax - bx) < 1e-3)
      || (onSquareSide(ay) && onSquareSide(by) && Math.abs(ay - by) < 1e-3);
    return onOutline ? [] : [/** @type {const} */ ([ax, ay, bx, by])];
  }),
);

/** The distance from (x, y) to the nearest edge between pieces. @param {number} x @param {number} y */
function distanceToInnerEdge(x, y) {
  let best = Infinity;
  for (const [ax, ay, bx, by] of innerEdges) {
    const dx = bx - ax;
    const dy = by - ay;
    const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)));
    best = Math.min(best, Math.hypot(x - ax - t * dx, y - ay - t * dy));
  }
  return best;
}

/** @param {number} x @param {number} y @param {number} w @param {number} h @param {number} r */
function insideRoundedRect(x, y, w, h, r) {
  if (x < 0 || y < 0 || x > w || y > h) return false;
  const cx = Math.min(Math.max(x, r), w - r);
  const cy = Math.min(Math.max(y, r), h - r);
  return Math.hypot(x - cx, y - cy) <= r;
}

/** The largest size drawn on the pixel grid; larger ones are drawn unsnapped. */
const SNAP_MAX = 64;
/** Above SNAP_MAX: the dark band around the mark, as a share of the tile, and the gap in square units. */
const BAND_SHARE = 0.035;
const LARGE_GAP = 0.24;
/** The tile's corner radius, as a share of its width, unless the mark's corner needs a smaller one. */
const CORNER_SHARE = 0.09;
/** The least band left between the mark's corner and the tile's rounded corner, as a share of the side band. */
const CORNER_BAND = 0.5;

/**
 * The radius of the tile's corners: 9% of the width, made smaller where the mark's corner, `band`
 * px in from both edges, would come nearer the arc than CORNER_BAND of the band. The distance from
 * that corner to an arc of radius r is r − (r − band)·√2.
 * @param {number} size @param {number} band
 */
function cornerRadius(size, band) {
  const fits = (band * (Math.SQRT2 - CORNER_BAND)) / (Math.SQRT2 - 1);
  return Math.min(CORNER_SHARE * size, fits);
}

/**
 * Where the 8×8 square goes in an icon of `size` px, in pixels from the tile's corner: its
 * top-left corner `origin` and the pixels per square unit `unit`; the gap between pieces `gap` and
 * the `inset` of the visible mark from the square's outline, both in square units; the dark `band`
 * between the mark and the tile's edge, in px, the same on all four sides; the corner `radius`.
 * Each piece is filled, the edges between pieces stroked in the tile's colour for the gaps, and
 * the mark clipped to the square inset by `inset`. The square is centred in the tile at every size.
 *
 * Above SNAP_MAX: a band of BAND_SHARE of the tile, gaps and inset as the logo's drawing (0.24 and
 * 0.12 units), unsnapped.
 *
 * Up to SNAP_MAX, the mark is fitted to the pixel grid so that its edges are sharp: gaps of `gap`
 * whole pixels (1 px, 2 px at 64) and a band of as many pixels. The tangram's lines are the
 * square's outline, one horizontal (y = 6) and diagonals x − y ∈ {0, −4}, x + y ∈ {4, 8}. The
 * square's span and the outline's inset (0, half a gap or a gap, in px) are chosen so that the
 * visible mark's outline is on pixel boundaries, the horizontal gap covers whole pixel rows, and
 * every diagonal runs through pixel centres and corners (x ± y an integer in px), with the band
 * the same on both sides of each axis: the smallest band from `gap` px up that allows it, and of
 * those the smallest inset, so that the outer pieces keep their shape.
 * @param {number} size
 */
function layout(size) {
  if (size > SNAP_MAX) {
    const band = BAND_SHARE * size;
    const unit = (size - 2 * band) / (8 - LARGE_GAP);
    const origin = band - (LARGE_GAP / 2) * unit;
    return { origin, unit, gap: LARGE_GAP, inset: LARGE_GAP / 2, band, radius: cornerRadius(size, band) };
  }
  const gapPx = size >= 64 ? 2 : 1;
  const whole = (/** @type {number} */ n) => Math.abs(n - Math.round(n)) < 1e-9;
  for (let band = gapPx; band < size / 4; band++) {
    for (const insetPx of [0, gapPx / 2, gapPx]) {
      const span = size - 2 * band + 2 * insetPx;
      const origin = (size - span) / 2;
      const sharp = whole(span / 2) // x − y = −4
        && whole(2 * origin + span / 2) && whole(2 * origin + span) // x + y = 4 and 8
        && whole(origin + (3 * span) / 4 - gapPx / 2); // the gap along y = 6
      if (!sharp) continue;
      const unit = span / 8;
      return { origin, unit, gap: gapPx / unit, inset: insetPx / unit, band, radius: cornerRadius(size, band) };
    }
  }
  throw new Error(`no grid-fitted layout for ${size} px`);
}

/**
 * A square filled to its edges, with no rounded corners, for a system that crops the icon itself:
 * the mark centred with a dark band of `bandShare` of the side all round (an unsnapped layout).
 * @param {number} size @param {number} bandShare
 */
function fullBleed(size, bandShare) {
  const band = bandShare * size;
  const unit = (size - 2 * band) / (8 - LARGE_GAP);
  return { origin: band - (LARGE_GAP / 2) * unit, unit, gap: LARGE_GAP, inset: LARGE_GAP / 2, band, radius: 0 };
}

/**
 * The app icon at `size` px, as RGBA (`place`: where the mark goes, layout() by default): a dark tile (#211f1c) with rounded corners, the ink pair
 * cream and the other pieces tangerine, placed by layout(), each pixel the average of samples²
 * points (anti-aliased, no thresholding). A gap is the tile's colour within gap/2 of an edge
 * between pieces, measured across the edge. Grid-fitted, a 45° gap of 1 px runs through pixel
 * centres: one pixel per row nearly all dark (96%), its two neighbours a quarter dark, a smooth
 * diagonal where forcing pixels to all-gap or all-piece made a one-pixel staircase.
 * @param {number} size
 * @param {ReturnType<typeof layout>} [place]
 */
function renderTile(size, place = layout(size)) {
  const samples = size <= SNAP_MAX ? 8 : 4;
  const { origin, unit, gap, inset, radius } = place;
  const out = Buffer.alloc(size * size * 4);
  for (let py = 0; py < size; py++) {
    for (let px = 0; px < size; px++) {
      let r = 0, g = 0, b = 0, a = 0;
      for (let sy = 0; sy < samples; sy++) {
        for (let sx = 0; sx < samples; sx++) {
          const x = px + (sx + 0.5) / samples;
          const y = py + (sy + 0.5) / samples;
          if (!insideRoundedRect(x, y, size, size, radius)) continue;
          const ux = (x - origin) / unit;
          const uy = (y - origin) / unit;
          let colour = DARK;
          const inMark = ux > inset && ux < 8 - inset && uy > inset && uy < 8 - inset;
          if (inMark && distanceToInnerEdge(ux, uy) > gap / 2) {
            for (const p of pieces) {
              if (insidePolygon(p.points, ux, uy)) colour = p.ink ? CREAM : TANGERINE;
            }
          }
          r += colour[0]; g += colour[1]; b += colour[2]; a += 1;
        }
      }
      const i = (py * size + px) * 4;
      if (a > 0) {
        out[i] = Math.round(r / a);
        out[i + 1] = Math.round(g / a);
        out[i + 2] = Math.round(b / a);
      }
      out[i + 3] = Math.round((a / (samples * samples)) * 255);
    }
  }
  return out;
}

// ---------- PNG and ICO ----------

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
/** @param {Buffer} buf */
function crc32(buf) {
  let c = 0xffffffff;
  for (const byte of buf) c = (CRC_TABLE[(c ^ byte) & 0xff] ?? 0) ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
/** @param {string} type @param {Buffer} data */
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}
/** @param {Buffer} rgba @param {number} size */
function png(rgba, size) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  const raw = Buffer.alloc((size * 4 + 1) * size);
  for (let y = 0; y < size; y++) rgba.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
/** An ICO holding one PNG per size, as Windows reads since Vista. @param {{ size: number, data: Buffer }[]} images */
function ico(images) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(images.length, 4);
  let offset = 6 + 16 * images.length;
  const entries = images.map(({ size, data }) => {
    const e = Buffer.alloc(16);
    e[0] = size >= 256 ? 0 : size;
    e[1] = size >= 256 ? 0 : size;
    e.writeUInt16LE(1, 4); // planes
    e.writeUInt16LE(32, 6); // bits per pixel
    e.writeUInt32LE(data.length, 8);
    e.writeUInt32LE(offset, 12);
    offset += data.length;
    return e;
  });
  return Buffer.concat([header, ...entries, ...images.map((i) => i.data)]);
}

// ---------- write ----------

const favicon = join(here, "..", "public", "favicon.svg");
writeFileSync(favicon, faviconSvg());
const icons = join(here, "..", "..", "crates", "papote-app", "icons");
// Windows picks the nearest size for the scaling at hand (the taskbar is 24, 30, 36 and 48 px at
// 100, 125, 150 and 200%), so each common one is drawn rather than scaled down.
const sizes = [16, 20, 24, 30, 32, 36, 40, 48, 64, 256];
const images = sizes.map((size) => ({ size, data: png(renderTile(size), size) }));
const largest = images.find((i) => i.size === 256);
if (!largest) throw new Error("no 256 px image");
writeFileSync(join(icons, "icon.png"), largest.data);
writeFileSync(join(icons, "icon.ico"), ico(images));
console.log(`wrote ${favicon}, and icon.png (256) and icon.ico (${sizes.join(", ")}) in ${icons}`);

// The web app's icons (public/manifest.webmanifest, index.html), for a phone's Home Screen and a
// pushed notification: the app tile at 192 and 512 px; a maskable one, whose mark stays inside the
// safe circle (80% of the side) whatever shape the system crops it to; and Apple's touch icon, a
// full square that iOS rounds itself (a transparent corner would show black).
const web = join(here, "..", "public", "icons");
mkdirSync(web, { recursive: true });
/** The maskable icon's band: the mark's square (its diagonal) fits in the circle of 40% radius. */
const MASKABLE_BAND = 0.22;
/** The touch icon's band. */
const TOUCH_BAND = 0.12;
const webIcons = [
  { file: "icon-192.png", size: 192, place: layout(192) },
  { file: "icon-512.png", size: 512, place: layout(512) },
  { file: "maskable-512.png", size: 512, place: fullBleed(512, MASKABLE_BAND) },
  { file: "apple-touch-icon.png", size: 180, place: fullBleed(180, TOUCH_BAND) },
];
for (const { file, size, place } of webIcons) writeFileSync(join(web, file), png(renderTile(size, place), size));
console.log(`wrote ${webIcons.map((i) => i.file).join(", ")} in ${web}`);
