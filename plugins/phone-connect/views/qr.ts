// A QR code made here, offline: byte mode, error correction level L, versions 1 to 10 (up to 271
// bytes), the mask with the lowest penalty. `qrSvg` draws it as SVG text for `ui-svg`. No
// dependency, no network: the text never leaves the view.

/** The most bytes a code holds (version 10, level L). */
export const QR_MAX_BYTES = 271;

/** Per version 1 to 10 at level L: total codewords, error-correction codewords per block, blocks. */
const VERSIONS: readonly (readonly [number, number, number])[] = [
  [26, 7, 1], [44, 10, 1], [70, 15, 1], [100, 20, 1], [134, 26, 1],
  [172, 18, 2], [196, 20, 2], [242, 24, 2], [292, 30, 2], [346, 18, 4],
];
/** The alignment patterns' row and column centres, per version 1 to 10. */
const ALIGNMENT: readonly (readonly number[])[] = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];
const LEVEL_L_BITS = 1;

/** Data codewords of a version: what is left after the error-correction ones. */
function dataCodewords(version: number): number {
  const [total, ecc, blocks] = VERSIONS[version - 1] ?? [0, 0, 1];
  return total - ecc * blocks;
}

/** How many bytes version `version` holds in byte mode (4 bits of mode, 8 or 16 of count). */
function capacity(version: number): number {
  const countBits = version <= 9 ? 8 : 16;
  return Math.floor((dataCodewords(version) * 8 - 4 - countBits) / 8);
}

// --- Reed-Solomon over GF(256), polynomial 0x11D -------------------------------------------------

function multiply(x: number, y: number): number {
  let z = 0;
  for (let i = 7; i >= 0; i -= 1) {
    z = (z << 1) ^ ((z >>> 7) * 0x11d);
    z ^= ((y >>> i) & 1) * x;
  }
  return z;
}

/** The generator polynomial of `degree` error-correction codewords, without its leading 1. */
export function rsDivisor(degree: number): number[] {
  const result = new Array<number>(degree).fill(0);
  result[degree - 1] = 1;
  let root = 1;
  for (let i = 0; i < degree; i += 1) {
    for (let j = 0; j < degree; j += 1) {
      result[j] = multiply(result[j] ?? 0, root);
      if (j + 1 < degree) result[j] = (result[j] ?? 0) ^ (result[j + 1] ?? 0);
    }
    root = multiply(root, 2);
  }
  return result;
}

/** The `divisor.length` error-correction codewords of `data`. */
export function rsRemainder(data: readonly number[], divisor: readonly number[]): number[] {
  const result = new Array<number>(divisor.length).fill(0);
  for (const b of data) {
    const factor = b ^ (result.shift() ?? 0);
    result.push(0);
    divisor.forEach((c, i) => {
      result[i] = (result[i] ?? 0) ^ multiply(c, factor);
    });
  }
  return result;
}

// --- The bit stream and its blocks ---------------------------------------------------------------

function pushBits(bits: number[], value: number, count: number): void {
  for (let i = count - 1; i >= 0; i -= 1) bits.push((value >>> i) & 1);
}

/** The codewords (data, then error correction, interleaved) that fill a code of `version`. */
function codewords(bytes: Uint8Array, version: number): number[] {
  const bits: number[] = [];
  pushBits(bits, 0b0100, 4);
  pushBits(bits, bytes.length, version <= 9 ? 8 : 16);
  for (const b of bytes) pushBits(bits, b, 8);
  const limit = dataCodewords(version) * 8;
  pushBits(bits, 0, Math.min(4, limit - bits.length));
  while (bits.length % 8 !== 0) bits.push(0);
  const data: number[] = [];
  for (let i = 0; i < bits.length; i += 8) data.push(parseInt(bits.slice(i, i + 8).join(""), 2));
  for (let pad = 0xec; data.length < dataCodewords(version); pad ^= 0xec ^ 0x11) data.push(pad);

  const [total, ecc, blocks] = VERSIONS[version - 1] ?? [0, 0, 1];
  const shortBlocks = blocks - (total % blocks);
  const shortLen = Math.floor(total / blocks);
  const divisor = rsDivisor(ecc);
  const made: number[][] = [];
  for (let i = 0, k = 0; i < blocks; i += 1) {
    const length = shortLen - ecc + (i < shortBlocks ? 0 : 1);
    const part = data.slice(k, k + length);
    k += length;
    const check = rsRemainder(part, divisor);
    if (i < shortBlocks) part.push(0);
    made.push([...part, ...check]);
  }
  const out: number[] = [];
  for (let i = 0; i < (made[0]?.length ?? 0); i += 1) {
    made.forEach((block, j) => {
      // A short block's padding (after its data, before its check) is not a codeword.
      if (i !== shortLen - ecc || j >= shortBlocks) out.push(block[i] ?? 0);
    });
  }
  return out;
}

// --- The matrix ----------------------------------------------------------------------------------

type Grid = boolean[][];

function grid(size: number): Grid {
  return Array.from({ length: size }, () => new Array<boolean>(size).fill(false));
}

/** The masks' conditions, by their number (ISO/IEC 18004). */
function masked(mask: number, x: number, y: number): boolean {
  switch (mask) {
    case 0: return (x + y) % 2 === 0;
    case 1: return y % 2 === 0;
    case 2: return x % 3 === 0;
    case 3: return (x + y) % 3 === 0;
    case 4: return (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0;
    case 5: return ((x * y) % 2) + ((x * y) % 3) === 0;
    case 6: return ((((x * y) % 2) + ((x * y) % 3)) % 2) === 0;
    default: return ((((x + y) % 2) + ((x * y) % 3)) % 2) === 0;
  }
}

/** The 15 format bits for level L and `mask`, as the code carries them. */
export function formatBits(mask: number): number {
  const data = (LEVEL_L_BITS << 3) | mask;
  let rem = data;
  for (let i = 0; i < 10; i += 1) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
  return ((data << 10) | rem) ^ 0x5412;
}

/** A QR code's modules, `true` dark, row by row. */
export interface QrCode {
  /** The version, 1 to 10. */
  version: number;
  /** The mask chosen, 0 to 7. */
  mask: number;
  /** The modules: `modules[y][x]`. */
  modules: readonly (readonly boolean[])[];
}

class Builder {
  readonly size: number;
  readonly modules: Grid;
  private readonly fixed: Grid;
  readonly version: number;

  constructor(version: number) {
    this.version = version;
    this.size = 17 + 4 * version;
    this.modules = grid(this.size);
    this.fixed = grid(this.size);
    this.drawFunctions();
  }

  private set(x: number, y: number, dark: boolean): void {
    if (x < 0 || y < 0 || x >= this.size || y >= this.size) return;
    (this.modules[y] as boolean[])[x] = dark;
    (this.fixed[y] as boolean[])[x] = true;
  }

  private drawFunctions(): void {
    for (let i = 0; i < this.size; i += 1) {
      this.set(6, i, i % 2 === 0);
      this.set(i, 6, i % 2 === 0);
    }
    for (const [cx, cy] of [[3, 3], [this.size - 4, 3], [3, this.size - 4]] as const) {
      for (let dy = -4; dy <= 4; dy += 1) {
        for (let dx = -4; dx <= 4; dx += 1) {
          const dist = Math.max(Math.abs(dx), Math.abs(dy));
          this.set(cx + dx, cy + dy, dist !== 2 && dist !== 4);
        }
      }
    }
    const centres = ALIGNMENT[this.version - 1] ?? [];
    const last = centres.length - 1;
    centres.forEach((cy, i) => {
      centres.forEach((cx, j) => {
        if ((i === 0 && j === 0) || (i === 0 && j === last) || (i === last && j === 0)) return;
        for (let dy = -2; dy <= 2; dy += 1) {
          for (let dx = -2; dx <= 2; dx += 1) this.set(cx + dx, cy + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1);
        }
      });
    });
    this.drawFormat(0);
    this.drawVersion();
  }

  /** Draws the two copies of the format bits for `mask`, and the always-dark module. */
  drawFormat(mask: number): void {
    const bits = formatBits(mask);
    const bit = (i: number): boolean => ((bits >>> i) & 1) !== 0;
    for (let i = 0; i <= 5; i += 1) this.set(8, i, bit(i));
    this.set(8, 7, bit(6));
    this.set(8, 8, bit(7));
    this.set(7, 8, bit(8));
    for (let i = 9; i < 15; i += 1) this.set(14 - i, 8, bit(i));
    for (let i = 0; i < 8; i += 1) this.set(this.size - 1 - i, 8, bit(i));
    for (let i = 8; i < 15; i += 1) this.set(8, this.size - 15 + i, bit(i));
    this.set(8, this.size - 8, true);
  }

  private drawVersion(): void {
    if (this.version < 7) return;
    let rem = this.version;
    for (let i = 0; i < 12; i += 1) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
    const bits = (this.version << 12) | rem;
    for (let i = 0; i < 18; i += 1) {
      const dark = ((bits >>> i) & 1) !== 0;
      const a = this.size - 11 + (i % 3);
      const b = Math.floor(i / 3);
      this.set(a, b, dark);
      this.set(b, a, dark);
    }
  }

  /** Puts the codewords in the free modules, two columns at a time, from the bottom right. */
  place(words: readonly number[]): void {
    let i = 0;
    for (let right = this.size - 1; right >= 1; right -= 2) {
      if (right === 6) right = 5;
      for (let vert = 0; vert < this.size; vert += 1) {
        for (let j = 0; j < 2; j += 1) {
          const x = right - j;
          const upward = ((right + 1) & 2) === 0;
          const y = upward ? this.size - 1 - vert : vert;
          if (this.fixed[y]?.[x] === true || i >= words.length * 8) continue;
          (this.modules[y] as boolean[])[x] = (((words[i >>> 3] ?? 0) >>> (7 - (i & 7))) & 1) !== 0;
          i += 1;
        }
      }
    }
  }

  /** Flips the modules of `mask` that are not function patterns; its own inverse. */
  applyMask(mask: number): void {
    for (let y = 0; y < this.size; y += 1) {
      for (let x = 0; x < this.size; x += 1) {
        if (this.fixed[y]?.[x] !== true && masked(mask, x, y)) (this.modules[y] as boolean[])[x] = this.modules[y]?.[x] !== true;
      }
    }
  }
}

const FINDER_A = [true, false, true, true, true, false, true, false, false, false, false];
const FINDER_B = [false, false, false, false, true, false, true, true, true, false, true];

function lineScore(line: readonly boolean[]): number {
  let score = 0;
  let run = 1;
  for (let i = 1; i <= line.length; i += 1) {
    if (i < line.length && line[i] === line[i - 1]) {
      run += 1;
      continue;
    }
    if (run >= 5) score += 3 + (run - 5);
    run = 1;
  }
  for (let i = 0; i + 11 <= line.length; i += 1) {
    const part = line.slice(i, i + 11);
    if (part.every((v, k) => v === FINDER_A[k]) || part.every((v, k) => v === FINDER_B[k])) score += 40;
  }
  return score;
}

/** The mask penalty of a matrix: runs, 2 by 2 blocks, finder-like patterns, dark balance. */
function penalty(modules: Grid): number {
  const size = modules.length;
  let score = 0;
  let dark = 0;
  for (let y = 0; y < size; y += 1) {
    const row = modules[y] as boolean[];
    score += lineScore(row);
    score += lineScore(modules.map((r) => r[y] === true));
    for (let x = 0; x < size; x += 1) {
      if (row[x] === true) dark += 1;
      if (x + 1 < size && y + 1 < size && row[x] === row[x + 1] && row[x] === modules[y + 1]?.[x] && row[x] === modules[y + 1]?.[x + 1]) score += 3;
    }
  }
  const total = size * size;
  return score + (Math.ceil(Math.abs(dark * 20 - total * 10) / total) - 1) * 10;
}

/**
 * Encodes `text` (UTF-8) as a QR code. Throws a `RangeError` when it is longer than
 * {@link QR_MAX_BYTES} bytes.
 */
export function qrEncode(text: string): QrCode {
  const bytes = new TextEncoder().encode(text);
  let version = 1;
  while (version <= VERSIONS.length && capacity(version) < bytes.length) version += 1;
  if (version > VERSIONS.length) throw new RangeError(`The text is ${bytes.length} bytes; a code holds at most ${QR_MAX_BYTES}.`);
  const builder = new Builder(version);
  builder.place(codewords(bytes, version));
  let best = 0;
  let lowest = Infinity;
  for (let mask = 0; mask < 8; mask += 1) {
    builder.applyMask(mask);
    builder.drawFormat(mask);
    const score = penalty(builder.modules);
    if (score < lowest) {
      lowest = score;
      best = mask;
    }
    builder.applyMask(mask);
  }
  builder.applyMask(best);
  builder.drawFormat(best);
  return { version, mask: best, modules: builder.modules };
}

/**
 * The SVG of a code for `text`: dark modules on a white ground with a 4-module quiet zone, so it
 * scans in a dark theme too. It is at most `target` px wide (default 240), a whole number of px a
 * module. Throws as {@link qrEncode} does.
 */
export function qrSvg(text: string, target = 240): string {
  const { modules } = qrEncode(text);
  const count = modules.length + 8;
  // A whole number of px a module, as many as fit in `target`: crisp modules. The shell takes a
  // drawing's natural size from its viewBox, so the viewBox is in px, and a view that fits it to
  // its column never draws it larger than this.
  const m = Math.max(1, Math.floor(target / count));
  const px = count * m;
  const path: string[] = [];
  modules.forEach((row, y) => {
    for (let x = 0; x < row.length; x += 1) {
      if (row[x] !== true) continue;
      let end = x;
      while (row[end + 1] === true) end += 1;
      const w = (end - x + 1) * m;
      path.push(`M${(x + 4) * m} ${(y + 4) * m}h${w}v${m}h-${w}z`);
      x = end;
    }
  });
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${px}" height="${px}" viewBox="0 0 ${px} ${px}" shape-rendering="crispEdges"><rect width="${px}" height="${px}" fill="#fff"/><path d="${path.join("")}" fill="#000"/></svg>`;
}
