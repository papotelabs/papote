// Colours a program asks for by number (256 colours) or by value (true colour), made readable on
// the log's ground (wiki: Log widget, "ANSI colours"): moved in lightness, hue and saturation
// kept, until the text is at 4.5:1 against the ground. A program cannot make text unreadable.
// Pure arithmetic (WCAG relative luminance), so it is tested alone.

export type Rgb = readonly [number, number, number];

/** WCAG's AA ratio for text. */
export const MIN_CONTRAST = 4.5;

/** `#rgb`, `#rrggbb`, `rgb(r g b)` or `rgb(r, g, b)` as red, green, blue; null for anything else. */
export function parseColor(value: string): Rgb | null {
  const v = value.trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(v)?.[1];
  if (hex) {
    const full = hex.length === 3 ? hex.replace(/./g, (c) => c + c) : hex;
    return [0, 2, 4].map((i) => Number.parseInt(full.slice(i, i + 2), 16)) as unknown as Rgb;
  }
  const rgb = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)/i.exec(v);
  if (rgb) return [Number(rgb[1]), Number(rgb[2]), Number(rgb[3])];
  return null;
}

function channel(v: number): number {
  const s = v / 255;
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
}

export function luminance(c: Rgb): number {
  return 0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2]);
}

export function contrast(a: Rgb, b: Rgb): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function toHsl(c: Rgb): [number, number, number] {
  const [r, g, b] = c.map((v) => v / 255) as [number, number, number];
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  return [hueOf(r, g, b, max, d) / 6, s, l];
}

/** The hue, in sixths of a turn, of a colour whose largest channel is `max` and whose spread is `d`. */
function hueOf(r: number, g: number, b: number, max: number, d: number): number {
  if (max === r) return (g - b) / d + (g < b ? 6 : 0);
  if (max === g) return (b - r) / d + 2;
  return (r - g) / d + 4;
}

function fromHsl(h: number, s: number, l: number): Rgb {
  if (s === 0) {
    const v = Math.round(l * 255);
    return [v, v, v];
  }
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue = (t0: number) => {
    let t = t0;
    if (t < 0) t += 1;
    if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  return [Math.round(hue(h + 1 / 3) * 255), Math.round(hue(h) * 255), Math.round(hue(h - 1 / 3) * 255)];
}

/**
 * `color` at {@link MIN_CONTRAST} or more against `ground`: as it is when it already is, else
 * lighter on a dark ground and darker on a light one, by the least change of lightness that reaches it.
 */
export function readableOn(color: Rgb, ground: Rgb): Rgb {
  if (contrast(color, ground) >= MIN_CONTRAST) return color;
  const [h, s, l] = toHsl(color);
  const lighter = luminance(ground) < 0.18;
  let lo = l;
  let hi = lighter ? 1 : 0;
  // Binary search on lightness between the colour's and white (or black), which always reaches it.
  for (let n = 0; n < 16; n += 1) {
    const mid = (lo + hi) / 2;
    if (contrast(fromHsl(h, s, mid), ground) >= MIN_CONTRAST) hi = mid;
    else lo = mid;
  }
  return fromHsl(h, s, hi);
}

export function cssRgb(c: Rgb): string {
  return `rgb(${c[0]} ${c[1]} ${c[2]})`;
}
