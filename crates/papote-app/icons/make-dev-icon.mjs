// Writes icon-dev.ico (and icon-dev.png, its 256 px frame): the dev build's icon, variant B
// "Corner badge" of the mockup .aide/mockups/dev-build-marker. Each frame is icon.ico's own
// frame of that size, untouched, with the badge of icon-dev.svg (its group "dev-badge": a dark
// disc ringed in cream, a yellow chevron) drawn over it at that size, not one image scaled down.
//
// No dependency: the PNG frames are read and written by hand (node:zlib), the badge drawn by a
// supersampling rasterizer. Run from anywhere: node crates/papote-app/icons/make-dev-icon.mjs
// After a change of icon.ico (shell/scripts/brand-icons.mjs), run it again.

import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync, inflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
/**
 * The sizes Windows asks for: title bar 16-24, Explorer 32-256, and the taskbar 24, 30, 36 and
 * 48 px at 100, 125, 150 and 200 % (window_icon.rs loads that size): the frames of icon.ico.
 */
const SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 64, 256];
/** The SVG's viewBox side: its coordinates are in eighths of the icon. */
const VIEW = 8;
/**
 * The thinnest the cream ring and the chevron's stroke are drawn, in px. At 16 px the SVG's
 * ring is 0.7 px, which anti-aliasing turns into a grey smear that lets the dark disc run into
 * the icon's dark lines; one whole pixel keeps the dot apart.
 */
const MIN_RING_PX = 1;
const MIN_CHEVRON_PX = 1.25;

// ---------- the badge, read from the SVG ----------

/** @param {string} hex @returns {[number, number, number]} */
function rgb(hex) {
  const n = Number.parseInt(hex.replace("#", ""), 16);
  return [(n >> 16) & 0xff, (n >> 8) & 0xff, n & 0xff];
}

/** @param {string} tag @param {string} name */
function attr(tag, name) {
  const m = new RegExp(String.raw`\s${name}="([^"]*)"`).exec(tag);
  if (!m?.[1]) throw new Error(`icon-dev.svg: no ${name} on ${tag}`);
  return m[1];
}

function readBadge() {
  const svg = readFileSync(join(here, "icon-dev.svg"), "utf8");
  const group = /<g id="dev-badge">([\s\S]*?)<\/g>/.exec(svg)?.[1];
  if (!group) throw new Error("icon-dev.svg: no <g id=\"dev-badge\">");
  const circle = /<circle[^>]*>/.exec(group)?.[0];
  const path = /<path[^>]*>/.exec(group)?.[0];
  if (!circle || !path) throw new Error("icon-dev.svg: the badge needs a <circle> and a <path>");
  const points = [...attr(path, "d").matchAll(/[ML]\s*([\d.]+)[ ,]([\d.]+)/g)].map((m) => [Number(m[1]), Number(m[2])]);
  if (points.length < 2) throw new Error("icon-dev.svg: the chevron needs M and L points");
  return {
    cx: Number(attr(circle, "cx")),
    cy: Number(attr(circle, "cy")),
    r: Number(attr(circle, "r")),
    disc: rgb(attr(circle, "fill")),
    ring: rgb(attr(circle, "stroke")),
    ringWidth: Number(attr(circle, "stroke-width")),
    chevron: points,
    chevronColour: rgb(attr(path, "stroke")),
    chevronWidth: Number(attr(path, "stroke-width")),
  };
}

/** The distance from (x, y) to the polyline `pts`. @param {number[][]} pts @param {number} x @param {number} y */
function distanceToPolyline(pts, x, y) {
  let best = Infinity;
  for (let i = 1; i < pts.length; i++) {
    const [ax = 0, ay = 0] = pts[i - 1] ?? [];
    const [bx = 0, by = 0] = pts[i] ?? [];
    const dx = bx - ax;
    const dy = by - ay;
    const t = Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)));
    best = Math.min(best, Math.hypot(x - ax - t * dx, y - ay - t * dy));
  }
  return best;
}

/** The badge's colour at the point (x, y) of the icon, or null where the badge is not. */
function badgeColourAt(x, y, geometry) {
  const { cx, cy, inner, outer, stroke, chevron, badge } = geometry;
  const d = Math.hypot(x - cx, y - cy);
  if (d > outer) return null;
  if (distanceToPolyline(chevron, x, y) <= stroke) return badge.chevronColour;
  return d <= inner ? badge.disc : badge.ring;
}

/** The average of the samples² points of pixel (px, py): the badge's colour where it is, the base pixel's elsewhere. */
function samplePixel(px, py, samples, geometry, baseRgb, baseA) {
  let r = 0, g = 0, b = 0, a = 0;
  for (let sy = 0; sy < samples; sy++) {
    for (let sx = 0; sx < samples; sx++) {
      const colour = badgeColourAt(px + (sx + 0.5) / samples, py + (sy + 0.5) / samples, geometry);
      if (colour) {
        r += colour[0]; g += colour[1]; b += colour[2]; a += 1;
      } else {
        r += baseRgb[0] ?? 0; g += baseRgb[1] ?? 0; b += baseRgb[2] ?? 0; a += baseA;
      }
    }
  }
  return { r, g, b, a };
}

/**
 * Draws the badge over `base` (RGBA, `size` px): each pixel the average of samples² points, a
 * point on the badge taking its colour, a point off it the base pixel's (premultiplied, so the
 * ring may reach past the tile's transparent edge as in the SVG).
 * @param {Buffer} base @param {number} size @param {ReturnType<typeof readBadge>} badge
 */
function drawBadge(base, size, badge) {
  const k = size / VIEW;
  const cx = badge.cx * k;
  const cy = badge.cy * k;
  const ringHalf = Math.max(badge.ringWidth * k, MIN_RING_PX) / 2;
  const outer = badge.r * k + ringHalf;
  const geometry = {
    cx,
    cy,
    outer,
    inner: badge.r * k - ringHalf,
    stroke: Math.max(badge.chevronWidth * k, MIN_CHEVRON_PX) / 2,
    chevron: badge.chevron.map(([x = 0, y = 0]) => [x * k, y * k]),
    badge,
  };
  const samples = size <= 64 ? 16 : 6;
  const out = Buffer.from(base);
  for (let py = Math.max(0, Math.floor(cy - outer)); py < Math.ceil(cy + outer) && py < size; py++) {
    for (let px = Math.max(0, Math.floor(cx - outer)); px < Math.ceil(cx + outer) && px < size; px++) {
      const i = (py * size + px) * 4;
      const baseA = (base[i + 3] ?? 0) / 255;
      const baseRgb = [0, 1, 2].map((c) => (base[i + c] ?? 0) * baseA);
      const { r, g, b, a } = samplePixel(px, py, samples, geometry, baseRgb, baseA);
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

/** The frames of an ICO whose images are PNGs (as brand-icons.mjs writes icon.ico). @param {Buffer} file */
function readIco(file) {
  const frames = new Map();
  for (let n = 0; n < file.readUInt16LE(4); n++) {
    const e = 6 + 16 * n;
    const size = file[e] || 256;
    const start = file.readUInt32LE(e + 12);
    frames.set(size, file.subarray(start, start + file.readUInt32LE(e + 8)));
  }
  return frames;
}

/** The PNG's size and its concatenated IDAT data. @param {Buffer} data */
function readPngChunks(data) {
  let at = 8;
  let width = 0, height = 0;
  const idat = [];
  while (at < data.length) {
    const len = data.readUInt32BE(at);
    const type = data.toString("ascii", at + 4, at + 8);
    const body = data.subarray(at + 8, at + 8 + len);
    if (type === "IHDR") {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      if (body[8] !== 8 || body[9] !== 6 || body[12] !== 0) throw new Error("only 8-bit RGBA, non-interlaced PNGs");
    } else if (type === "IDAT") idat.push(body);
    at += 12 + len;
  }
  return { width, height, idat: Buffer.concat(idat) };
}

/** The Paeth predictor of PNG filter 4. */
function paeth(left, up, ul) {
  const p = left + up - ul;
  const [pa, pb, pc] = [Math.abs(p - left), Math.abs(p - up), Math.abs(p - ul)];
  if (pa <= pb && pa <= pc) return left;
  return pb <= pc ? up : ul;
}

/** What PNG filter type `filter` predicts from the pixel's left, up and up-left bytes. */
function predict(filter, left, up, ul) {
  switch (filter) {
    case 1: return left;
    case 2: return up;
    case 3: return (left + up) >> 1;
    case 4: return paeth(left, up, ul);
    default: return 0;
  }
}

/** RGBA pixels of an 8-bit RGBA, non-interlaced PNG. @param {Buffer} data */
function readPng(data) {
  const { width, height, idat } = readPngChunks(data);
  const raw = inflateSync(idat);
  const stride = width * 4;
  const out = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    for (let x = 0; x < stride; x++) {
      const v = raw[y * (stride + 1) + 1 + x] ?? 0;
      const left = x >= 4 ? (out[y * stride + x - 4] ?? 0) : 0;
      const up = y > 0 ? (out[(y - 1) * stride + x] ?? 0) : 0;
      const ul = x >= 4 && y > 0 ? (out[(y - 1) * stride + x - 4] ?? 0) : 0;
      out[y * stride + x] = (v + predict(filter, left, up, ul)) & 0xff;
    }
  }
  return { width, height, rgba: out };
}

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
function writePng(rgba, size) {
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
function writeIco(images) {
  const header = Buffer.alloc(6);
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

const badge = readBadge();
const installed = readIco(readFileSync(join(here, "icon.ico")));
const images = SIZES.map((size) => {
  const frame = installed.get(size);
  if (!frame) throw new Error(`icon.ico has no ${size} px frame`);
  const { width, rgba } = readPng(frame);
  if (width !== size) throw new Error(`icon.ico's ${size} px frame is ${width} px wide`);
  return { size, data: writePng(drawBadge(rgba, size, badge), size) };
});
const largest = images.at(-1);
if (largest?.size !== 256) throw new Error("no 256 px image");
writeFileSync(join(here, "icon-dev.png"), largest.data);
writeFileSync(join(here, "icon-dev.ico"), writeIco(images));
console.log(`wrote icon-dev.png (256) and icon-dev.ico (${SIZES.join(", ")}) in ${here}`);
