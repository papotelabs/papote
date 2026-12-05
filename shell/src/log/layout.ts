// Where each row of a log sits (wiki: Log widget, "Wrapping" and "Very long output"): the rows are
// the lines shown (all held lines, or the filter's), in order. Wrap off, every row is one density
// height and a place is arithmetic. Wrap on, a row's height is estimated (cells ÷ columns) until it
// is drawn and measured; the tops are a prefix sum built again when something changed, and the
// widget keeps the first line on screen where it was across the change. Pure: no DOM.

export interface RowSource {
  /** Rows shown. */
  count: number;
  /** The `i`th row's line number. */
  lineAt(i: number): number;
  /** Wrap on: a row's estimated height in pixels, before it is measured. */
  estimate(line: number): number;
}

/** Measured heights kept at most (the rows drawn lately). */
const MEASURED_MAX = 4000;

export class RowLayout {
  private src: RowSource = { count: 0, lineAt: () => 0, estimate: () => 0 };
  private rowH = 22;
  private wrap = false;
  private tops = new Float64Array(1);
  private dirty = true;
  private readonly measured = new Map<number, number>();

  /** New rows, height or wrap: the tops are built again when next read. */
  configure(src: RowSource, rowH: number, wrap: boolean): void {
    this.src = src;
    this.rowH = rowH;
    if (wrap !== this.wrap) this.measured.clear();
    this.wrap = wrap;
    this.dirty = true;
  }

  /** The width changed: every wrapped height is estimated again. */
  forgetMeasured(): void {
    if (this.measured.size === 0) return;
    this.measured.clear();
    this.dirty = true;
  }

  /** A drawn row's measured height; answers whether it differed from what was used. */
  measure(line: number, height: number): boolean {
    if (!this.wrap || height <= 0) return false;
    const h = Math.max(this.rowH, Math.round(height));
    const was = this.measured.get(line);
    if (was === h) return false;
    if (was === undefined && h === Math.max(this.rowH, Math.round(this.src.estimate(line)))) {
      this.remember(line, h);
      return false;
    }
    this.remember(line, h);
    this.dirty = true;
    return true;
  }

  get count(): number { return this.src.count; }

  /** The rows' total height. */
  get height(): number {
    if (!this.wrap) return this.src.count * this.rowH;
    this.build();
    return this.tops[this.src.count] ?? 0;
  }

  /** Row `i`'s top. */
  top(i: number): number {
    if (!this.wrap) return i * this.rowH;
    this.build();
    return this.tops[Math.max(0, Math.min(this.src.count, i))] ?? 0;
  }

  /** Row `i`'s height. */
  heightOf(i: number): number {
    return this.wrap ? this.top(i + 1) - this.top(i) : this.rowH;
  }

  /** The row at `y` (clamped to the rows). */
  indexAt(y: number): number {
    const n = this.src.count;
    if (n === 0) return 0;
    if (!this.wrap) return Math.max(0, Math.min(n - 1, Math.floor(y / this.rowH)));
    this.build();
    let lo = 0;
    let hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if ((this.tops[mid] ?? 0) <= y) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  private heightOfLine(line: number): number {
    return this.measured.get(line) ?? Math.max(this.rowH, Math.round(this.src.estimate(line)));
  }

  private build(): void {
    if (!this.dirty) return;
    const n = this.src.count;
    if (this.tops.length < n + 1) this.tops = new Float64Array(Math.max(n + 1, this.tops.length * 2));
    let y = 0;
    this.tops[0] = 0;
    for (let i = 0; i < n; i += 1) {
      y += this.heightOfLine(this.src.lineAt(i));
      this.tops[i + 1] = y;
    }
    this.dirty = false;
  }

  private remember(line: number, h: number): void {
    this.measured.delete(line);
    this.measured.set(line, h);
    if (this.measured.size > MEASURED_MAX) {
      const oldest = this.measured.keys().next().value;
      if (oldest !== undefined) this.measured.delete(oldest);
    }
  }
}

/** A wrapped line's estimated height: its cells over the columns that fit, at least one row. */
export function estimateHeight(cells: number, columns: number, rowH: number): number {
  return Math.max(1, Math.ceil(cells / Math.max(1, columns))) * rowH;
}
