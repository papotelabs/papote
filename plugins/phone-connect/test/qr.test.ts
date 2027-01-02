// The QR encoder (views/qr.ts): its Reed-Solomon codewords against known values, its format bits,
// and whole codes read back the way a scanner reads them (unmasked, de-interleaved, checked).

import { describe, expect, it } from "vitest";
import { QR_MAX_BYTES, formatBits, qrEncode, qrSvg, rsDivisor, rsRemainder, type QrCode } from "../views/qr.ts";

const SPEC: Record<number, [total: number, ecc: number, blocks: number]> = {
  1: [26, 7, 1], 2: [44, 10, 1], 3: [70, 15, 1], 4: [100, 20, 1], 5: [134, 26, 1],
  6: [172, 18, 2], 7: [196, 20, 2], 8: [242, 24, 2], 9: [292, 30, 2], 10: [346, 18, 4],
};

/** Reads a code back: the format's mask, then the codewords in the zigzag, then the payload. */
function read(code: QrCode): { mask: number; text: string; checked: boolean } {
  const { modules, version } = code;
  const size = modules.length;
  const at = (x: number, y: number): boolean => modules[y]?.[x] === true;
  // The first copy of the format bits, as a scanner reads it.
  let bits = 0;
  const order: [number, number][] = [[8, 0], [8, 1], [8, 2], [8, 3], [8, 4], [8, 5], [8, 7], [8, 8], [7, 8], [5, 8], [4, 8], [3, 8], [2, 8], [1, 8], [0, 8]];
  order.forEach(([x, y], i) => { if (at(x, y)) bits |= 1 << i; });
  const mask = ((bits ^ 0x5412) >>> 10) & 7;
  const fn = (x: number, y: number): boolean => {
    // Function patterns, recomputed: finders with separators and format, timing, alignment, version.
    if ((x < 9 && y < 9) || (x >= size - 8 && y < 9) || (x < 9 && y >= size - 8)) return true;
    if (x === 6 || y === 6) return true;
    if (version >= 7 && ((x >= size - 11 && y < 6) || (y >= size - 11 && x < 6))) return true;
    const centres = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]][version - 1] ?? [];
    for (const cy of centres) for (const cx of centres) {
      const corner = (cx === 6 && cy === 6) || (cx === 6 && cy === centres.at(-1)) || (cx === centres.at(-1) && cy === 6);
      if (!corner && Math.abs(x - cx) <= 2 && Math.abs(y - cy) <= 2) return true;
    }
    return false;
  };
  const masks = [
    (x: number, y: number) => (x + y) % 2 === 0, (_x: number, y: number) => y % 2 === 0, (x: number) => x % 3 === 0, (x: number, y: number) => (x + y) % 3 === 0,
    (x: number, y: number) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0, (x: number, y: number) => ((x * y) % 2) + ((x * y) % 3) === 0,
    (x: number, y: number) => ((((x * y) % 2) + ((x * y) % 3)) % 2) === 0, (x: number, y: number) => ((((x + y) % 2) + ((x * y) % 3)) % 2) === 0,
  ];
  const condition = masks[mask] as (x: number, y: number) => boolean;
  const stream: number[] = [];
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vert = 0; vert < size; vert += 1) {
      for (let j = 0; j < 2; j += 1) {
        const x = right - j;
        const y = ((right + 1) & 2) === 0 ? size - 1 - vert : vert;
        if (fn(x, y)) continue;
        stream.push(at(x, y) !== condition(x, y) ? 1 : 0);
      }
    }
  }
  const [total, ecc, blocks] = SPEC[version] as [number, number, number];
  const words: number[] = [];
  for (let i = 0; i < total; i += 1) words.push(parseInt(stream.slice(i * 8, i * 8 + 8).join(""), 2));
  // De-interleave: data codewords first (block by block, the long blocks' extra last), then check.
  const shortBlocks = blocks - (total % blocks);
  const lengths = Array.from({ length: blocks }, (_, i) => Math.floor(total / blocks) - ecc + (i < shortBlocks ? 0 : 1));
  const data: number[][] = lengths.map(() => []);
  let k = 0;
  for (let i = 0; i < Math.max(...lengths); i += 1) for (let b = 0; b < blocks; b += 1) if (i < (lengths[b] ?? 0)) data[b]?.push(words[k++] ?? 0);
  const check: number[][] = lengths.map(() => []);
  for (let i = 0; i < ecc; i += 1) for (let b = 0; b < blocks; b += 1) check[b]?.push(words[k++] ?? 0);
  const divisor = rsDivisor(ecc);
  const checked = data.every((d, b) => rsRemainder(d, divisor).join() === check[b]?.join());
  // The payload: 4 bits of mode, the count, the bytes.
  const flat = data.flat().map((w) => w.toString(2).padStart(8, "0")).join("");
  const countBits = version <= 9 ? 8 : 16;
  expect(flat.slice(0, 4)).toBe("0100");
  const count = parseInt(flat.slice(4, 4 + countBits), 2);
  const bytes = Array.from({ length: count }, (_, i) => parseInt(flat.slice(4 + countBits + i * 8, 12 + countBits + i * 8), 2));
  return { mask, text: new TextDecoder().decode(Uint8Array.from(bytes)), checked };
}

describe("Reed-Solomon", () => {
  it("makes the generator polynomial of degree 7 the standard gives", () => {
    expect(rsDivisor(7)).toEqual([127, 122, 154, 164, 11, 68, 117]);
  });

  it("gives the check codewords of the classic HELLO WORLD code (1-M)", () => {
    const data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
    expect(rsRemainder(data, rsDivisor(10))).toEqual([196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
  });
});

describe("the format bits", () => {
  it("are the standard's for level L with mask 0, and stay 15 bits for every mask", () => {
    expect(formatBits(0)).toBe(0b111011111000100);
    for (let mask = 0; mask < 8; mask += 1) expect(formatBits(mask)).toBeLessThan(1 << 15);
  });
});

describe("a code", () => {
  const url = `https://192.168.1.20:8443/#key=${"0123456789abcdef".repeat(4)}`;

  it("holds the text, with check codewords that agree, in the smallest version that fits", () => {
    const code = qrEncode(url);
    expect(code.version).toBe(5);
    const back = read(code);
    expect(back.text).toBe(url);
    expect(back.checked).toBe(true);
    expect(back.mask).toBe(code.mask);
  });

  it("has the finder patterns, the timing lines and the dark module", () => {
    const { modules } = qrEncode("A");
    const size = modules.length;
    expect(size).toBe(21);
    for (const [x, y] of [[0, 0], [size - 7, 0], [0, size - 7]] as const) {
      expect(modules[y]?.[x]).toBe(true);
      expect(modules[y + 3]?.[x + 3]).toBe(true);
      expect(modules[y + 1]?.[x + 1]).toBe(false);
    }
    for (let i = 8; i < size - 8; i += 1) expect(modules[6]?.[i]).toBe(i % 2 === 0);
    expect(modules[size - 8]?.[8]).toBe(true);
  });

  it("reads back at every version's edge, with the version's blocks and its version bits", () => {
    for (const bytes of [17, 18, 32, 53, 78, 106, 134, 154, 192, 230, 231, QR_MAX_BYTES]) {
      const text = "k".repeat(bytes - 1) + "7";
      const code = qrEncode(text);
      const back = read(code);
      expect(back.text).toBe(text);
      expect(back.checked).toBe(true);
    }
    expect(qrEncode("x".repeat(154)).version).toBe(7);
    expect(qrEncode("x".repeat(155)).version).toBe(8);
    expect(qrEncode("x".repeat(QR_MAX_BYTES)).version).toBe(10);
  });

  it("holds UTF-8 by its bytes", () => {
    expect(read(qrEncode("héllo ✓")).text).toBe("héllo ✓");
  });

  it("refuses a text over its capacity", () => {
    expect(() => qrEncode("x".repeat(QR_MAX_BYTES + 1))).toThrow(RangeError);
  });
});

describe("the picture", () => {
  it("is an SVG on a white ground with a quiet zone, about 240 px wide in whole px a module", () => {
    const svg = qrSvg("A");
    // 29 modules with the quiet zone: 8 px each is 232 px, and the viewBox is in px.
    expect(svg.startsWith('<svg xmlns="http://www.w3.org/2000/svg" width="232" height="232" viewBox="0 0 232 232"')).toBe(true);
    expect(svg).toContain('<rect width="232" height="232" fill="#fff"/>');
    // The first dark module of the top finder's row: 7 wide, after the 4-module quiet zone.
    expect(svg).toContain("M32 32h56v8h-56z");
    expect(svg).toContain("crispEdges");
    expect(svg).not.toMatch(/script|href|<image/);
  });

  it("takes another target width, and never goes under 1 px a module", () => {
    expect(qrSvg("A", 480)).toContain('width="464" height="464" viewBox="0 0 464 464"');
    expect(qrSvg("A", 10)).toContain('width="29" height="29" viewBox="0 0 29 29"');
  });
});
